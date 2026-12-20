//! The `rattle-win` command line: builds unproved Rattle programs into native Windows executables.
//!
//! The upstream compiler (`rattle.exe`) does the compiling and writes an intermediate x86-64 file
//! into a private folder beside the output. `crate::link_windows` turns that into the PE file, which
//! is then moved to the requested name.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const USAGE: &str = "\
rattle-win builds Rattle programs into native Windows x64 executables. It checks NO proofs,
so every mode requires --unproved.

usage:
  rattle-win compile --unproved FILE.rt -o OUTPUT.exe [--library DIR] [--crate-name NAME] [OPTION]...
      compile one program together with the standard library
  rattle-win build --unproved --crate-name NAME --output OUTPUT.exe [OPTION]... NAME=ROOT[,DEPENDENCY]...
      like `rattle build`: compile the listed crates and link them
  rattle-win link --unproved --crate-name NAME --output OUTPUT.exe [OPTION]... OBJECT...
      like `rattle link`: link objects that are already compiled

options of every mode:
  -o, --output OUTPUT.exe  the executable to write; its folder has to exist
  --compiler PATH          the compiler (default: rattle.exe beside rattle-win.exe)
  --force                  replace OUTPUT.exe if it exists; it is left alone if the build fails
  --threads COUNT          passed to the compiler
  -h, --help               print this text

options of compile and build:
  -O3                      optimized build (the default is a quick dev build)
  --baseline               use only the baseline code generator
  -O0, -O1 and -O2 don't exist: the upstream compiler has only the dev build and -O3.

option of compile only:
  --library DIR            the folder with {core,os,access,global,alloc,heap,std}/src/lib.rt
                           (default: library beside rattle-win.exe, else library in this folder)

build and link also take the upstream options of those steps that don't need proofs or an image.
Not supported: proofs and verdicts, --incremental, --watch, --image (foreign code), --tests.
Paths can't have a comma where the compiler's NAME=ROOT,DEPENDENCY syntax would split them.";

/// The standard library's crates with what each depends on, in the order the compiler needs.
const LIBRARIES: [(&str, &str); 7] = [
    ("core", ""),
    ("os", ",core"),
    ("access", ",core,os"),
    ("global", ",core"),
    ("alloc", ",core,global"),
    ("heap", ",core,access,os"),
    ("std", ",core,access,alloc,global,heap,os"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Compile,
    Build,
    Link,
}

#[derive(Debug)]
struct Request {
    mode: Mode,
    output: PathBuf,
    compiler: Option<PathBuf>,
    library: Option<PathBuf>,
    crate_name: Option<String>,
    force: bool,
    /// Options that go to the compiler as they are.
    options: Vec<String>,
    /// FILE.rt, NAME=ROOT[,DEPENDENCY] words, or objects.
    inputs: Vec<OsString>,
}

pub fn run() -> Result<i32, String> {
    execute(std::env::args_os().skip(1).collect())
}

fn execute(words: Vec<OsString>) -> Result<i32, String> {
    match parse(words)? {
        Some(request) => perform(&request),
        None => {
            writeln!(io::stdout(), "{USAGE}").map_err(|e| format!("can't print the help: {e}"))?;
            Ok(0)
        }
    }
}

/// Gives `None` if help was asked for.
fn parse(words: Vec<OsString>) -> Result<Option<Request>, String> {
    let mut words = words.into_iter();
    let Some(verb) = words.next() else {
        return Ok(None);
    };
    let mode = match verb.to_str() {
        Some("compile") => Mode::Compile,
        Some("build") => Mode::Build,
        Some("link") => Mode::Link,
        Some("help" | "--help" | "-h") => return Ok(None),
        _ => {
            return Err(format!(
                "unknown command `{}`; expected compile, build or link (see rattle-win --help)",
                verb.to_string_lossy()
            ));
        }
    };

    let (mut output, mut compiler, mut library, mut crate_name) = (None, None, None, None);
    let (mut unproved, mut force, mut level) = (false, false, false);
    let (mut options, mut inputs) = (Vec::new(), Vec::new());
    while let Some(word) = words.next() {
        let Some(text) = word.to_str() else {
            inputs.push(word);
            continue;
        };
        match text {
            "-h" | "--help" => return Ok(None),
            "--unproved" => unproved = true,
            "--force" => force = true,
            "-o" | "--output" => {
                set_once(&mut output, PathBuf::from(value(&mut words, text)?), text)?
            }
            "--compiler" => set_once(&mut compiler, PathBuf::from(value(&mut words, text)?), text)?,
            "--library" if mode == Mode::Compile => {
                set_once(&mut library, PathBuf::from(value(&mut words, text)?), text)?
            }
            "--crate-name" => {
                set_once(&mut crate_name, utf8(value(&mut words, text)?, text)?, text)?
            }
            "-O3" | "--baseline" if mode != Mode::Link => {
                if level {
                    return Err("only one of -O3 and --baseline can be given".into());
                }
                level = true;
                options.push(text.to_string());
            }
            _ if text.starts_with("-O") && mode != Mode::Link => {
                return Err(format!(
                    "`{text}` isn't supported: the upstream compiler has only the dev build (no option) and -O3"
                ));
            }
            "--threads" => {
                let count = utf8(value(&mut words, text)?, text)?;
                if !count.parse::<usize>().is_ok_and(|it| it > 0) {
                    return Err(format!(
                        "`--threads` needs a positive number, not `{count}`"
                    ));
                }
                options.extend([text.to_string(), count]);
            }
            "--whole-program" | "--notes" | "--no-fallback" if mode == Mode::Build => {
                options.push(text.to_string());
            }
            "--max-type-depth" | "--stack-size" | "--table-space" if mode != Mode::Compile => {
                options.extend([text.to_string(), utf8(value(&mut words, text)?, text)?]);
            }
            "--library-crates"
            | "--feature"
            | "--no-debug-assertions"
            | "--edition"
            | "--env"
            | "--fuel"
            | "--search-depth"
            | "--max-macro-depth"
            | "--max-macro-steps"
            | "--max-expanded-bytes"
            | "--max-implied-bounds"
            | "--max-nested-solvers"
            | "--max-nested-screenings"
            | "--max-guarded-alternatives"
            | "--max-foreign-types"
            | "--max-copied-static-bytes"
            | "--max-constant-steps"
                if mode == Mode::Build =>
            {
                options.extend([text.to_string(), utf8(value(&mut words, text)?, text)?]);
            }
            "--profile" if mode == Mode::Build => {
                let path = slashed(&utf8(value(&mut words, text)?, text)?)?;
                options.extend([text.to_string(), path]);
            }
            _ if text.starts_with('-') && text.len() > 1 => {
                return Err(format!(
                    "`{text}` isn't supported by `rattle-win {}` (see rattle-win --help)",
                    verb.to_string_lossy()
                ));
            }
            _ => inputs.push(word),
        }
    }

    if !unproved {
        return Err("rattle-win checks no proofs, so it needs `--unproved`".into());
    }
    let output = output.ok_or("`--output NAME.exe` (or `-o`) is required")?;
    if inputs.is_empty() {
        return Err("no input was given".into());
    }
    if mode == Mode::Compile && inputs.len() != 1 {
        return Err("`compile` takes exactly one FILE.rt".into());
    }
    if mode != Mode::Compile && crate_name.is_none() {
        return Err("`--crate-name NAME` is required".into());
    }
    Ok(Some(Request {
        mode,
        output,
        compiler,
        library,
        crate_name,
        force,
        options,
        inputs,
    }))
}

fn value(words: &mut impl Iterator<Item = OsString>, option: &str) -> Result<OsString, String> {
    words
        .next()
        .ok_or_else(|| format!("`{option}` needs a value"))
}

fn set_once<T>(slot: &mut Option<T>, it: T, option: &str) -> Result<(), String> {
    match slot.replace(it) {
        Some(_) => Err(format!("`{option}` was given twice")),
        None => Ok(()),
    }
}

/// The compiler reads its arguments as UTF-8.
fn utf8(word: OsString, what: &str) -> Result<String, String> {
    word.into_string()
        .map_err(|word| format!("{what}: `{}` isn't valid Unicode", word.to_string_lossy()))
}

/// The compiler splits paths at `/` only, and its runtime can't take `\\?\` paths.
fn slashed(path: &str) -> Result<String, String> {
    let plain = if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        let mut chars = rest.chars();
        if !(chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.next() == Some(':')) {
            return Err(format!("unsupported device or volume path: {path}"));
        }
        rest.to_string()
    } else if path.starts_with(r"\\.\") || path.starts_with("//./") || path.starts_with("//?/") {
        return Err(format!("unsupported device or volume path: {path}"));
    } else {
        path.to_string()
    };
    Ok(plain.replace('\\', "/"))
}

/// The full form of a path, without resolving links.
fn absolute(path: &Path) -> Result<PathBuf, String> {
    let full =
        std::path::absolute(path).map_err(|e| format!("bad path `{}`: {e}", path.display()))?;
    let text = full
        .to_str()
        .ok_or_else(|| format!("path isn't valid Unicode: {}", full.display()))?;
    Ok(PathBuf::from(slashed(text)?))
}

fn text_of(path: &Path) -> Result<String, String> {
    let text = path
        .to_str()
        .ok_or_else(|| format!("path isn't valid Unicode: {}", path.display()))?;
    slashed(text)
}

/// The path to `to` from the folder `from`, if both are on one drive or share. Both are absolute.
fn relative(from: &Path, to: &Path) -> Option<String> {
    let same = |a: &Component<'_>, b: &Component<'_>| {
        a.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
    };
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = to.components().collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| same(a, b)).count();

    // A drive is a prefix and a root; without both in common, there is no relative path.
    let needed = if matches!(from.first(), Some(Component::Prefix(_))) {
        2
    } else {
        1
    };
    if shared < needed {
        return None;
    }
    let mut parts = vec![String::from(".."); from.len() - shared];
    for part in &to[shared..] {
        parts.push(part.as_os_str().to_str()?.to_string());
    }
    Some(parts.join("/"))
}

fn library_root(library: &Path, name: &str) -> PathBuf {
    library.join(name).join("src").join("lib.rt")
}

fn missing_library(library: &Path) -> Option<PathBuf> {
    LIBRARIES
        .iter()
        .map(|(name, _)| library_root(library, name))
        .find(|root| !root.is_file())
}

fn find_library(given: Option<&Path>, own_folder: &Path) -> Result<PathBuf, String> {
    if let Some(given) = given {
        let library = absolute(given)?;
        return match missing_library(&library) {
            None => Ok(library),
            Some(root) => Err(format!(
                "the library is incomplete: {} is missing",
                root.display()
            )),
        };
    }
    let beside = own_folder.join("library");
    let here = absolute(Path::new("library"))?;
    [&beside, &here]
        .into_iter()
        .find(|library| missing_library(library).is_none())
        .map(|library| absolute(library))
        .unwrap_or_else(|| {
            Err(format!(
                "no complete standard library in {} or {}; give --library DIR",
                beside.display(),
                here.display()
            ))
        })
}

/// The compiler's current folder, and a `NAME=ROOT,DEPENDENCY` word for each crate. The roots are
/// written so that no folder's comma gets into a word, which the compiler would split there.
fn plan_crates(library: &Path, app: &Path, name: &str) -> Result<(PathBuf, Vec<String>), String> {
    let app_folder = app.parent().ok_or("the input has no folder")?;
    let words = |folder: &Path| -> Option<Vec<String>> {
        let mut words = Vec::new();
        for (krate, dependencies) in LIBRARIES {
            let root = relative(folder, &library_root(library, krate))?;
            if root.contains(',') {
                return None;
            }
            words.push(format!("{krate}={root}{dependencies}"));
        }
        let absolute = text_of(app).ok()?;
        let root = if absolute.contains(',') {
            relative(folder, app)?
        } else {
            absolute
        };
        if root.contains(',') {
            return None;
        }
        let all: String = LIBRARIES
            .iter()
            .map(|(krate, _)| format!(",{krate}"))
            .collect();
        words.push(format!("{name}={root}{all}"));
        Some(words)
    };
    [library, app_folder]
        .into_iter()
        .find_map(|folder| words(folder).map(|words| (folder.to_path_buf(), words)))
        .ok_or_else(|| {
            format!(
                "can't name {} and the library {} without a comma, which the compiler takes to separate dependencies; rename the folder or file",
                app.display(),
                library.display()
            )
        })
}

fn check_output_name(output: &Path) -> Result<(), String> {
    let name = output
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("the output needs a file name: {}", output.display()))?;
    let is_exe = output
        .extension()
        .is_some_and(|it| it.eq_ignore_ascii_case("exe"));
    if !is_exe || name.len() <= ".exe".len() {
        return Err(format!("the output has to be named NAME.exe, not `{name}`"));
    }
    // A colon would write a hidden stream of another file.
    if name
        .chars()
        .any(|c| c.is_control() || r#"<>:"|?*"#.contains(c))
    {
        return Err(format!(
            "the output name `{name}` has a character that Windows forbids"
        ));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let is_port = (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.len() == 4
        && stem.ends_with(|c: char| c.is_ascii_digit());
    if is_port || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return Err(format!("`{name}` is a Windows device name"));
    }
    Ok(())
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

/// Refuses an output that is something else than an executable that the user agreed to replace.
fn check_output(output: &Path, force: bool, keep: &[PathBuf]) -> Result<(), String> {
    let folder = output.parent().ok_or("the output has no folder")?;
    if !folder.is_dir() {
        return Err(format!(
            "the output's folder doesn't exist: {}",
            folder.display()
        ));
    }
    let found = match fs::symlink_metadata(output) {
        Ok(found) => found,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("can't inspect {}: {e}", output.display())),
    };
    if !found.is_file() {
        return Err(format!(
            "{} is a link or a folder, so it won't be replaced",
            output.display()
        ));
    }
    if keep.iter().any(|path| is_same_file(path, output)) {
        return Err(format!(
            "writing {} would overwrite an input or a tool",
            output.display()
        ));
    }
    if !force {
        return Err(format!(
            "{} already exists; give --force to replace it",
            output.display()
        ));
    }
    Ok(())
}

/// A folder that this process made, and removes with what is in it.
struct Scratch(PathBuf);

impl Scratch {
    fn new(beside: &Path) -> Result<Self, String> {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |it| it.as_nanos());
        for attempt in 0..100u32 {
            let path = beside.join(format!(
                ".rattle-win-{}-{time:x}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Scratch(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("can't create {}: {e}", path.display())),
            }
        }
        Err(format!(
            "can't create a temporary folder in {}",
            beside.display()
        ))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.0) {
            eprintln!(
                "rattle-win: warning: can't remove {}: {e}",
                self.0.display()
            );
        }
    }
}

/// Gives the linked file its name. Without `force`, a file that appeared meanwhile stays.
fn publish(linked: &Path, output: &Path, force: bool) -> Result<(), String> {
    let cannot = |e: io::Error| format!("can't write {}: {e}", output.display());
    if force {
        return fs::rename(linked, output).map_err(cannot);
    }
    match fs::hard_link(linked, output) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(cannot(e)),
        // Some file systems have no hard links.
        Err(_) => {
            let mut from = fs::File::open(linked).map_err(cannot)?;
            let mut to = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(output)
                .map_err(cannot)?;
            io::copy(&mut from, &mut to).map(|_| ()).map_err(|e| {
                drop(to);
                let _ = fs::remove_file(output);
                cannot(e)
            })
        }
    }
}

/// The compiler's current folder, unless it is the caller's, and its step with what follows it.
struct Step {
    folder: Option<PathBuf>,
    words: Vec<String>,
    /// Files that the output must not replace.
    inputs: Vec<PathBuf>,
}

fn prepare(request: &Request, own_folder: &Path) -> Result<Step, String> {
    let step = if request.mode == Mode::Link {
        "link"
    } else {
        "build"
    };
    let name = request.crate_name.as_deref().unwrap_or("app");
    let mut words: Vec<String> = [step, "--unproved", "--crate-name", name]
        .map(String::from)
        .into();
    let (mut folder, mut inputs) = (None, Vec::new());
    words.extend(request.options.iter().cloned());

    match request.mode {
        Mode::Compile => {
            let given = Path::new(&request.inputs[0]);
            let is_source = given.extension().is_some_and(|it| it == "rt" || it == "rs");
            if !is_source || !given.is_file() {
                return Err(format!(
                    "the input has to be an existing FILE.rt: {}",
                    given.display()
                ));
            }
            let app = absolute(given)?;
            let library = find_library(request.library.as_deref(), own_folder)?;
            let (current, crates) = plan_crates(&library, &app, name)?;
            let libraries: Vec<&str> = LIBRARIES.iter().map(|(krate, _)| *krate).collect();
            words.extend(["--library-crates".to_string(), libraries.join(",")]);
            words.extend(crates);
            folder = Some(current);
            inputs.push(app);
        }
        Mode::Build => {
            for word in &request.inputs {
                let word = utf8(word.clone(), "input")?;
                let Some((name, rest)) = word.split_once('=') else {
                    return Err(format!(
                        "expected NAME=ROOT[,DEPENDENCY]..., and found `{word}`"
                    ));
                };
                let (root, dependencies) = rest.split_at(rest.find(',').unwrap_or(rest.len()));
                if !Path::new(root).is_file() {
                    return Err(format!(
                        "`{name}`: there is no file {root} (a root's path can't have a comma, which starts the dependencies)"
                    ));
                }
                inputs.push(PathBuf::from(root));
                words.push(format!("{name}={}{dependencies}", slashed(root)?));
            }
        }
        Mode::Link => {
            for word in &request.inputs {
                let mut object = slashed(&utf8(word.clone(), "input")?)?;
                if !Path::new(&object).is_file() {
                    return Err(format!("there is no object file {object}"));
                }
                inputs.push(PathBuf::from(&object));
                if object.starts_with('-') {
                    object.insert_str(0, "./");
                }
                words.push(object);
            }
        }
    }
    Ok(Step {
        folder,
        words,
        inputs,
    })
}

fn perform(request: &Request) -> Result<i32, String> {
    let own =
        std::env::current_exe().map_err(|e| format!("can't find rattle-win's own path: {e}"))?;
    let own_folder = own.parent().ok_or("rattle-win's own path has no folder")?;

    let compiler = match &request.compiler {
        Some(given) => given.clone(),
        None => own_folder.join("rattle.exe"),
    };
    let compiler = std::path::absolute(&compiler)
        .map_err(|e| format!("bad compiler path `{}`: {e}", compiler.display()))?;
    // Windows would run a batch file through its shell.
    if !compiler
        .extension()
        .is_some_and(|it| it.eq_ignore_ascii_case("exe"))
        || !compiler.is_file()
    {
        return Err(format!(
            "there is no compiler at {}; give --compiler PATH\\rattle.exe",
            compiler.display()
        ));
    }

    check_output_name(&request.output)?;
    let output = absolute(&request.output)?;
    let step = prepare(request, own_folder)?;
    let mut keep = step.inputs.clone();
    keep.extend([own.clone(), compiler.clone()]);
    check_output(&output, request.force, &keep)?;

    let scratch = Scratch::new(output.parent().ok_or("the output has no folder")?)?;
    let intermediate = scratch.0.join("intermediate.rattle");
    let linked = scratch.0.join("linked.exe");

    let mut command = Command::new(&compiler);
    command
        .args(&step.words)
        .arg("--output")
        .arg(text_of(&intermediate)?);
    if let Some(folder) = &step.folder {
        command.current_dir(folder);
    }
    let status = command
        .status()
        .map_err(|e| format!("can't run {}: {e}", compiler.display()))?;
    if !status.success() {
        let code = status.code().unwrap_or(1);
        eprintln!(
            "rattle-win: the compiler failed ({status}); {} was not written",
            output.display()
        );
        return Ok(code);
    }
    if !intermediate.is_file() {
        return Err("the compiler succeeded but wrote no output".into());
    }

    crate::link_windows(&intermediate, &linked)?;
    if !linked.is_file() {
        return Err("the Windows linker wrote no output".into());
    }
    check_output(&output, request.force, &keep)?;
    publish(&linked, &output, request.force)?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(all: &[&str]) -> Vec<OsString> {
        all.iter().map(OsString::from).collect()
    }

    fn error(all: &[&str]) -> String {
        parse(words(all)).expect_err("should be refused")
    }

    fn folder(label: &str) -> Scratch {
        let base = std::env::temp_dir();
        let made = Scratch::new(&base).expect(label);
        assert!(made.0.starts_with(&base));
        made
    }

    #[test]
    fn help_is_found() {
        for all in [
            &[][..],
            &["--help"],
            &["help"],
            &["compile", "--help"],
            &["link", "-h"],
        ] {
            assert!(parse(words(all)).unwrap().is_none(), "{all:?}");
        }
    }

    #[test]
    fn compile_is_parsed() {
        let request = parse(words(&[
            "compile",
            "--unproved",
            "a b.rt",
            "-o",
            "out.exe",
            "--threads",
            "3",
            "-O3",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(request.mode, Mode::Compile);
        assert_eq!(request.options, ["--threads", "3", "-O3"]);
        assert_eq!(request.inputs, words(&["a b.rt"]));
    }

    #[test]
    fn what_is_unsupported_is_refused() {
        assert!(error(&["compile", "a.rt", "-o", "a.exe"]).contains("--unproved"));
        assert!(error(&["compile", "--unproved", "a.rt"]).contains("--output"));
        assert!(error(&["compile", "--unproved", "a.rt", "-o", "a.exe", "-O2"]).contains("-O3"));
        for option in ["--incremental", "--watch", "--image", "--tests", "--axiom"] {
            assert!(
                error(&["build", "--unproved", option]).contains("isn't supported"),
                "{option}"
            );
        }
        assert!(error(&["link", "--unproved", "-O3"]).contains("isn't supported"));
        assert!(error(&["verdict"]).contains("unknown command"));
    }

    #[test]
    fn only_new_or_forced_executables_are_written() {
        for name in [
            "a",
            "a.rt",
            ".exe",
            "a.exe:b.exe",
            "NUL.exe",
            "com1.x.exe",
            "a?.exe",
        ] {
            assert!(check_output_name(Path::new(name)).is_err(), "{name}");
        }
        check_output_name(Path::new("dir with space/Комп.EXE")).unwrap();

        let made = folder("output");
        let output = made.0.join("a.exe");
        check_output(&output, false, &[]).unwrap();
        fs::write(&output, "old").unwrap();
        assert!(
            check_output(&output, false, &[])
                .unwrap_err()
                .contains("--force")
        );
        check_output(&output, true, &[]).unwrap();
        assert!(check_output(&output, true, std::slice::from_ref(&output)).is_err());
        assert!(check_output(&made.0, true, &[]).is_err());

        let linked = made.0.join("linked.exe");
        fs::write(&linked, "new").unwrap();
        assert!(publish(&linked, &output, false).is_err());
        assert_eq!(fs::read_to_string(&output).unwrap(), "old");
        publish(&linked, &output, true).unwrap();
        assert_eq!(fs::read_to_string(&output).unwrap(), "new");
    }

    #[test]
    fn paths_take_the_compilers_form() {
        assert_eq!(slashed(r"C:\a b\c.rt").unwrap(), "C:/a b/c.rt");
        assert_eq!(slashed(r"\\?\C:\a").unwrap(), "C:/a");
        assert_eq!(
            slashed(r"\\?\UNC\server\share\a").unwrap(),
            "//server/share/a"
        );
        assert_eq!(slashed(r"\\server\share\a").unwrap(), "//server/share/a");
        assert!(slashed(r"\\.\pipe\a").is_err());
        assert!(slashed(r"\\?\Volume{1}\a").is_err());
        assert!(absolute(Path::new("a")).unwrap().is_absolute());
        assert_eq!(
            relative(Path::new("C:/a/b"), Path::new("c:/a/x/y")).unwrap(),
            "../x/y"
        );
        assert_eq!(relative(Path::new("C:/a"), Path::new("D:/a")), None);
        assert_eq!(
            relative(Path::new("//s/one/a"), Path::new("//s/two/a")),
            None
        );
    }

    #[test]
    fn commas_stay_out_of_crate_words() {
        let (cwd, crates) = plan_crates(
            Path::new("C:/r,x/library"),
            Path::new("C:/u v/main.rt"),
            "app",
        )
        .unwrap();
        assert_eq!(cwd, Path::new("C:/r,x/library"));
        assert_eq!(crates[0], "core=core/src/lib.rt");
        assert_eq!(crates[2], "access=access/src/lib.rt,core,os");
        assert_eq!(
            crates[7],
            "app=C:/u v/main.rt,core,os,access,global,alloc,heap,std"
        );

        let (_, crates) = plan_crates(
            Path::new("C:/p,q/library"),
            Path::new("C:/p,q/app/main.rt"),
            "app",
        )
        .unwrap();
        assert!(
            crates[7].starts_with("app=../app/main.rt,core"),
            "{}",
            crates[7]
        );

        assert!(plan_crates(Path::new("C:/library"), Path::new("C:/a/b,c.rt"), "app").is_err());
        assert!(plan_crates(Path::new("C:/library"), Path::new("D:/p,q/main.rt"), "app").is_err());
    }
}
