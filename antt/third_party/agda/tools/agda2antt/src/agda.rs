// Modified by Anthropic, 2026-12-15

//! Driving Agda: list a module's exported names through the --interaction-json protocol,
//! generate the Dump module that quotes them, run it, and keep the record stream.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The Agda side (agda/Agda2Antt.agda), written into the work directory on every run, beside the
/// Dump module that imports it, so that both get the flags given with --agda-flags.
const AGDA_SIDE: &str = include_str!("../agda/Agda2Antt.agda");

/// The driver writes its own modules (Probe, Dump, and Quote, the copy of agda/Agda2Antt.agda)
/// into the work directory, which is on Agda's include path, under this prefix: a name that no
/// library is expected to use.
const WORK_NS: &str = "Agda2anttWork";

/// The flags the generated Agda modules are checked under when --agda-flags is not given: what
/// a module that imports the cubical library needs.
pub const CUBICAL_FLAGS: &str = "--cubical --guardedness -WnoUnsupportedIndexedMatch";

/// Given on Agda's command line in every run: Agda decides which constructor arguments are
/// forced where a data type is CHECKED, so the flag must reach the library's own modules, which a
/// flags line or an OPTIONS pragma of the generated modules does not. The library must then lie
/// where Agda can write its interface files. Why, and what it costs: README.md, "Commands".
const NO_FORCING: &str = "--no-forcing";

pub struct Agda {
    /// the agda executable
    pub agda: PathBuf,
    /// every library that a root module, or anything it imports, belongs to (Agda's built-in
    /// library aside)
    pub libraries: Vec<AgdaLib>,
    /// the flags the driver's own modules are checked under (README.md, "Commands")
    pub flags: String,
    /// scratch directory for generated modules, library files and Agda's _build
    pub work: PathBuf,
    /// 'dump --own': a dump holds the root file's own definitions only (Agda2Antt.agda 'goOwn')
    pub own: bool,
}

/// A library's .agda-lib file and what the driver reads from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgdaLib {
    pub file: PathBuf,
    pub name: String,
    /// the directories its modules are found under, resolved against the file's own directory
    pub include: Vec<PathBuf>,
}

/// The flags under which Agda takes a mark on a binder that its reflection does not show, so that
/// no dump has it: cohesion ('@♭'; --flat-split turns --cohesion on), polarity ('@++') and the
/// ticks of guarded type theory ('@tick'). Agda wants each of them set by every module that imports
/// a module that sets it, so a library that uses one can be dumped only with it in --agda-flags.
const HIDES_MARKS: [&str; 4] = ["--cohesion", "--flat-split", "--polarity", "--guarded"];

/// The first of HIDES_MARKS among the words of 'flags'. (Agda 2.8.0 takes no flag cut short.)
pub fn hides_marks(flags: &str) -> Option<&'static str> {
    (flags.split_whitespace()).find_map(|word| HIDES_MARKS.iter().find(|f| **f == word).copied())
}

/// GHC's isSpace, which Agda's reader of .agda-lib files uses (Rust's char::is_whitespace
/// differs on U+0085, U+2028 and U+2029, which never get here: they have ended a line).
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t'..='\r' | '\u{a0}')
        || (c > '\u{ff}' && c.is_whitespace() && !matches!(c, '\u{2028}' | '\u{2029}'))
}

impl AgdaLib {
    pub fn read(path: &Path) -> R<AgdaLib> {
        let text = fs::read_to_string(path).map_err(|e| {
            AgdaError(format!(
                "cannot read the library file {}: {e}",
                path.display()
            ))
        })?;
        Self::parse(&text, path).map_err(|e| {
            Box::new(AgdaError(format!("{}: {e}", path.display()))) as Box<dyn std::error::Error>
        })
    }

    /// Reads 'name:' and 'include:' from the text of the .agda-lib file 'file' as Agda 2.8.0
    /// does (Agda.Utils.IO.UTF8.readTextFile, then Agda.Interaction.Library.Parse) and refuses
    /// what Agda refuses. Unlike Agda it requires 'name:', which the generated library's
    /// 'depend:' line needs.
    fn parse(text: &str, file: &Path) -> Result<AgdaLib, String> {
        let dir = file.parent().unwrap_or(Path::new("."));
        // what Agda does to a text file before any parser sees it: one byte-order mark at the
        // start goes, and each of these ends a line
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let text = text
            .replace("\r\n", "\n")
            .replace(['\r', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'], "\n");
        // (field, its content lines, each trimmed)
        let mut fields: Vec<(String, Vec<String>)> = Vec::new();
        for (k, raw) in text.split('\n').enumerate() {
            let chars: Vec<char> = raw.chars().collect();
            let comment = (0..chars.len()).find(|&i| {
                chars[i] == '-'
                    && chars.get(i + 1) == Some(&'-')
                    && chars.get(i + 2).is_some_and(|c| is_space(*c))
            });
            let line: String = chars[..comment.unwrap_or(chars.len())].iter().collect();
            let line = line.trim_end_matches(is_space);
            let Some(first) = line.chars().next() else {
                continue;
            };
            if is_space(first) {
                let Some((_, content)) = fields.last_mut() else {
                    return Err(format!("line {}: an indented line before any field", k + 1));
                };
                content.push(line.trim_start_matches(is_space).to_string());
                continue;
            }
            let Some((header, rest)) = line.split_once(':') else {
                return Err(format!("line {}: expected 'field:', found {line:?}", k + 1));
            };
            let mut words = header.split(is_space).filter(|w| !w.is_empty());
            let (Some(field), None) = (words.next(), words.next()) else {
                return Err(format!(
                    "line {}: a field's name is one word before ':', found {header:?}",
                    k + 1
                ));
            };
            if fields.iter().any(|(f, _)| f == field) {
                return Err(format!(
                    "line {}: the field '{field}' is given twice",
                    k + 1
                ));
            }
            let rest = rest.trim_start_matches(is_space);
            let content = if rest.is_empty() {
                Vec::new()
            } else {
                vec![rest.to_string()]
            };
            fields.push((field.to_string(), content));
        }
        let content = |field: &str| {
            fields
                .iter()
                .find(|(f, _)| f == field)
                .map(|(_, c)| c.as_slice())
        };
        let name = match content("name") {
            Some([line]) => {
                let mut words = line.split(is_space).filter(|w| !w.is_empty());
                match (words.next(), words.next()) {
                    (Some(name), None) => name.to_string(),
                    _ => return Err(format!("its 'name:' field is not one name: {line:?}")),
                }
            }
            Some(_) => return Err("its 'name:' field is not one name on one line".into()),
            None => {
                return Err(
                    "it has no 'name:' field, which agda2antt needs for the generated library's 'depend:' line"
                        .into(),
                );
            }
        };
        let include = content("include")
            .unwrap_or_default()
            .iter()
            .flat_map(|line| include_paths(line))
            .map(|p| dir.join(p))
            .collect();
        Ok(AgdaLib {
            file: file.to_path_buf(),
            name,
            include,
        })
    }
}

/// The paths of one 'include:' line: split at spaces; backslash-space is a space inside a path
/// and two backslashes are one (Agda's parsePaths).
fn include_paths(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut path = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some(' ')) | ('\\', Some('\\')) => path.push(chars.next().unwrap()),
            (' ', _) => {
                if !path.is_empty() {
                    out.push(std::mem::take(&mut path));
                }
            }
            (c, _) => path.push(c),
        }
    }
    if !path.is_empty() {
        out.push(path);
    }
    out
}

/// Agda's message in an Error display of the --interaction-json protocol:
/// {"kind":"Error","error":{"message":…}} in Agda 2.8.0; older versions put the message directly
/// under the display's "info".
fn error_message(info: &serde_json::Value) -> String {
    let msg = info["error"]["message"]
        .as_str()
        .or_else(|| info["message"].as_str())
        .unwrap_or("(Agda reported an error without a message)");
    if msg.contains("[LibraryError]") && msg.contains("not found") {
        // Agda's advice for this one is to edit the libraries file, which is written anew on
        // every run
        format!("{msg}\n(for agda2antt: name that library's .agda-lib file with another --library)")
    } else if (msg.contains(".agdai") || msg.contains("_build"))
        && (msg.to_lowercase().contains("permission denied")
            || msg.contains("Read-only file system"))
    {
        // a library Agda cannot write into: an interface file it would replace, or the _build
        // directory it would make
        format!(
            "{msg}\n(agda2antt runs Agda with --no-forcing, so Agda checks the library again and writes interface files beside it: give --library a writable copy of the library's sources)"
        )
    } else {
        msg.to_string()
    }
}

/// The Dump module for 'module', quoting 'names', and the line its first seed stands on: an
/// Agda error located at a seed's line names the seed to drop.
fn dump_module(module: &str, names: &[String]) -> (String, usize) {
    let mut src = format!(
        "module {WORK_NS}.Dump where\nopen import {WORK_NS}.Quote\nopen import Agda.Builtin.Unit\nopen import Agda.Builtin.List\nopen import Agda.Builtin.Reflection using (Name)\nimport {module} as M\n\nseeds : List Name\nseeds =\n"
    );
    let first_seed_line = src.lines().count() + 1;
    // (each seed in parentheses: without them Agda cannot parse a list that has operator names
    // in it, 'quote M._+_ ∷ quote M._-_ ∷ …' is AmbiguousParseForApplication to it, and it
    // reports that at the list's first line, not at the operator's)
    for n in names {
        let _ = writeln!(src, "  (quote M.{n}) ∷");
    }
    src.push_str("  []\n");
    (src, first_seed_line)
}

/// The line for 'path' in the libraries file Agda is handed. Agda expands an environment variable
/// at a dollar sign there and reads a doubled one as a dollar sign.
fn libraries_entry(path: &Path) -> String {
    format!("{}\n", path.display().to_string().replace('$', "$$"))
}

#[derive(Debug)]
pub struct AgdaError(pub String);
impl std::fmt::Display for AgdaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for AgdaError {}

type R<T> = Result<T, Box<dyn std::error::Error>>;

/// Is 'text' what an older agda2antt wrote into the work directory under the name 'file'? Probe:
/// its header and one import, nothing else; Dump: its header and the import of the driver's Agda
/// side; Agda2Antt: the Agda side's own first line. Probe and Dump may follow a one-line OPTIONS
/// pragma, which the driver wrote before the flags moved to the library file.
fn former_driver_file(file: &str, text: &str) -> bool {
    let text = if file != "Agda2Antt.agda" && text.starts_with("{-# OPTIONS ") {
        match text.split_once('\n') {
            Some((first, after)) if first.ends_with("#-}") => after,
            _ => return false,
        }
    } else {
        text
    };
    match file {
        "Probe.agda" => text
            .strip_prefix("module Probe where\nimport ")
            .and_then(|rest| rest.strip_suffix('\n'))
            .is_some_and(|module| !module.is_empty() && !module.contains(char::is_whitespace)),
        "Dump.agda" => text.starts_with("module Dump where\nopen import Agda2Antt\n"),
        "Agda2Antt.agda" => text.starts_with("-- agda2antt, Agda side: "),
        _ => false,
    }
}

impl Agda {
    /// Writes the work directory's library file, the driver's Agda side and the libraries file
    /// Agda is given; and clears the work directory of an older agda2antt's own modules.
    fn libraries_file(&self) -> R<PathBuf> {
        fs::create_dir_all(&self.work)?;
        // the driver's modules all live in the work directory and so belong to this library: its
        // 'flags:' line is the one place their flags are written
        let dump_lib = self.work.join("agda2antt-dump.agda-lib");
        fs::write(
            &dump_lib,
            format!(
                "name: agda2antt-dump\ninclude: .\ndepend: {}\nflags: {}\n",
                self.libraries
                    .iter()
                    .map(|lib| lib.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                self.flags
            ),
        )?;
        fs::create_dir_all(self.work.join(WORK_NS))?;
        fs::write(self.work.join(WORK_NS).join("Quote.agda"), AGDA_SIDE)?;
        // A work directory last used by an older agda2antt still has the driver's modules under
        // their former top-level names, which clash with a library's own Probe or Dump once
        // Agda looks the name up. Remove them if their text is what the driver wrote; any other
        // file of those names is the user's and stays.
        for former in ["Probe.agda", "Dump.agda", "Agda2Antt.agda"] {
            let path = self.work.join(former);
            if fs::read_to_string(&path).is_ok_and(|text| former_driver_file(former, &text)) {
                fs::remove_file(&path).map_err(|e| {
                    format!(
                        "cannot remove {}, which an older agda2antt left in the work directory and which would clash with a library's module of that name: {e}",
                        path.display()
                    )
                })?;
                eprintln!(
                    "agda2antt: removed {} (written by an older agda2antt; agda2antt now writes its own modules under {WORK_NS}/)",
                    path.display()
                );
            }
        }
        // the one libraries file Agda reads (it replaces the user's own): a library that the
        // translated one depends on must be named with --library too
        let libs = self.work.join("libraries");
        let mut registered: String = self
            .libraries
            .iter()
            .map(|lib| libraries_entry(&lib.file))
            .collect();
        registered.push_str(&libraries_entry(&dump_lib));
        fs::write(&libs, registered)?;
        Ok(libs)
    }

    /// The names a module exports, as Agda's scope sees them (re-exports included), with the
    /// contents of its named submodules (record modules, 'module M where') qualified by the
    /// submodule path. Anonymous-module and where-block definitions are not listed; the walk
    /// reaches them through the bodies that use them.
    pub fn module_contents(&self, module: &str) -> R<Vec<String>> {
        // Agda refuses two modules of one name (AmbiguousTopLevelModuleName), whichever module
        // agda2antt is asked to dump; the driver's own are named so that no library should have
        // them, but one that has is told so before Agda runs.
        for lib in &self.libraries {
            for dir in &lib.include {
                for own in ["Probe", "Dump", "Quote"] {
                    for ext in [
                        "agda",
                        "lagda",
                        "lagda.md",
                        "lagda.rst",
                        "lagda.tex",
                        "lagda.org",
                        "lagda.typ",
                        "lagda.tree",
                    ] {
                        let file = dir.join(WORK_NS).join(format!("{own}.{ext}"));
                        if file.exists() {
                            return Err(format!(
                                "the library has a module named {WORK_NS}.{own} ({}): agda2antt writes a module of its own under that name into the work directory, and Agda refuses two modules of one name, whichever module you ask agda2antt to dump. Rename that module",
                                file.display()
                            )
                            .into());
                        }
                    }
                }
            }
        }
        let libs = self.libraries_file()?;
        let probe = self.work.join(WORK_NS).join("Probe.agda");
        fs::write(
            &probe,
            format!("module {WORK_NS}.Probe where\nimport {module}\n"),
        )?;
        // ONE Agda for the module and all its submodules: each start loads everything the module imports,
        // which for a module with hundreds of files below it takes far longer than the answers. The
        // first load also type-checks what has no interface file yet, hence the long limit.
        let cap = std::time::Duration::from_secs(3600);
        let to = format!("show the contents of {module}");
        let mut session = Session::start(self, &libs, &probe, &to, cap)?;
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let mut pending = vec![String::new()];
        while let Some(prefix) = pending.pop() {
            let full = if prefix.is_empty() {
                module.to_string()
            } else {
                format!("{module}.{prefix}")
            };
            if !seen.insert(full.clone()) {
                continue;
            }
            let qualified = |n: String| {
                if prefix.is_empty() {
                    n
                } else {
                    format!("{prefix}.{n}")
                }
            };
            let ask = format!(
                "Cmd_show_module_contents_toplevel AsIs \"{}\"",
                haskell_string(&full)
            );
            let answer = if session.send(&ask, &probe).is_err() {
                Err(format!("before it was asked, {}", session.ended()))
            } else {
                loop {
                    match session.hear(cap) {
                        Heard::Contents { names, modules } => break Ok((names, modules)),
                        Heard::Done(_) | Heard::Record(_) => {}
                        Heard::Failed(why) => break Err(why),
                        Heard::Silence => break Err(silent_for(cap)),
                        Heard::Ended => break Err(session.ended()),
                    }
                }
            };
            match answer {
                Ok((names, modules)) => {
                    out.extend(names.into_iter().map(qualified));
                    pending.extend(modules.into_iter().map(qualified));
                }
                Err(why) => {
                    return Err(Box::new(AgdaError(format!(
                        "agda could not show the contents of {full}: {why}"
                    ))));
                }
            }
        }
        Ok(out)
    }

    /// Generate Dump.agda quoting 'names' of 'module' and run it; returns the record stream
    /// (the '(entry ...)' lines, '(begin)' and '(end N)'). Names Agda cannot resolve in the
    /// dump module's scope (e.g. not actually exported) are dropped and the run retried.
    pub fn dump(&self, module: &str, names: &[String]) -> R<String> {
        let libs = self.libraries_file()?;
        // A name listed twice is one that two data types (or records) of the module export, a
        // shared constructor name: 'quote M.c' is then ambiguous to Agda, every copy of it alike.
        // Such a name is no seed; its data types are, and the walk reaches it through them.
        let mut names: Vec<String> = names.to_vec();
        let mut count: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for n in &names {
            *count.entry(n.clone()).or_default() += 1;
        }
        let shared: Vec<String> = count
            .iter()
            .filter(|(_, k)| **k > 1)
            .map(|(n, _)| n.clone())
            .collect();
        if !shared.is_empty() {
            eprintln!(
                "agda2antt: {module}: {} name(s) that two of its data types export are no seeds (they are reached through their types): {}",
                shared.len(),
                crate::preview_line(&shared.join(" "), 400)
            );
        }
        names.retain(|n| count[n] == 1);
        // (each seed that Agda will not take costs one more run of Agda; the limit is there so that
        // a run cannot go on for ever, not because so many are expected)
        const ATTEMPTS: usize = 24;
        for attempt in 0..ATTEMPTS {
            let (src, first_seed_line) = dump_module(module, &names);
            fs::write(self.work.join(WORK_NS).join("Dump.agda"), src)?;
            // The macro runs through the interaction protocol's Cmd_compute_toplevel under
            // IgnoreAbstract (Emacs's C-u C-c C-n), not by checking a 'run = go seeds'
            // declaration: reflection's getDefinition answers 'postulate' for any definition
            // Agda's isAccessibleDef hides — the library's 'abstract' blocks (Homotopy.Hopf's
            // 'help') and 'opaque' definitions (Foundations.Structure's where-bound a') — unless
            // the type checker is in ignoreAbstractMode, which no reflection primitive can enter
            // but this interaction command does (Agda 2.8.0 Interaction/BasicOps.hs
            // computeIgnoreAbstract; TypeChecking/Opacity.hs isAccessibleDef). The bodies are in
            // the library's interface files (written under --no-forcing by the run that listed
            // the module's names, if they were not already), so this run checks Dump alone.
            // The records (debugPrint at -v agda2antt:10) arrive as RunningInfo messages in the
            // JSON stream; errors as an Error display.
            let dump = self.work.join(WORK_NS).join("Dump.agda");
            let walk = if self.own {
                // (an Agda string inside the command's Haskell string: a module name has neither a
                // quote nor a backslash in it)
                format!("goOwn \\\"{module}.\\\" seeds")
            } else {
                "go seeds".to_string()
            };
            let script = format!(
                "IOTCM \"{p}\" None Direct (Cmd_load \"{p}\" [])\nIOTCM \"{p}\" None Direct (Cmd_compute_toplevel IgnoreAbstract \"{walk}\")\n",
                p = dump.display()
            );
            let mut child = Command::new(&self.agda)
                .arg(format!("--library-file={}", libs.display()))
                .arg("-v")
                .arg("agda2antt:10")
                .arg(NO_FORCING)
                .arg("--interaction-json")
                .current_dir(&self.work)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?;
            child.stdin.take().unwrap().write_all(script.as_bytes())?;
            let output = child.wait_with_output()?;
            let raw = String::from_utf8_lossy(&output.stdout);
            let mut text = String::new();
            let mut errors = String::new();
            for line in raw.lines() {
                let line = line.trim_start_matches("JSON> ");
                if !line.starts_with('{') {
                    continue;
                }
                let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
                    continue;
                };
                if v["kind"] == "RunningInfo"
                    && let Some(msg) = v["message"].as_str()
                {
                    text.push_str(msg);
                    if !msg.ends_with('\n') {
                        text.push('\n');
                    }
                } else if v["kind"] == "DisplayInfo" && v["info"]["kind"] == "Error" {
                    errors.push_str(&error_message(&v["info"]));
                    errors.push('\n');
                }
            }
            if errors.is_empty() && output.status.success() && text.contains("(end ") {
                // the macro's own count in '(end N)' must match the records that arrived: the
                // JSON hop is one more place a record could vanish (a malformed line is skipped)
                let entries = text.lines().filter(|l| l.starts_with("(entry ")).count();
                let declared = text.lines().find_map(|l| {
                    l.strip_prefix("(end ")?
                        .strip_suffix(')')?
                        .parse::<usize>()
                        .ok()
                });
                if declared != Some(entries) {
                    return Err(Box::new(AgdaError(format!(
                        "the dump of {module} has {entries} records but the macro counted {declared:?}"
                    ))));
                }
                // (what an earlier, failed dump of this module left behind no longer says anything)
                let _ = fs::remove_file(self.work.join("dumps").join(format!("{module}.partial")));
                return Ok(text);
            }
            // Scope errors name the offending identifier: "Not in scope:\n  M.foo at ..." —
            // drop it and retry. Anything else is fatal. Only the error displays and stderr
            // are searched: the record stream also carries warning locations in Dump.agda
            // (a deprecated-but-valid seed), which must not be mistaken for the failing line.
            let all = format!("{errors}\n{}", String::from_utf8_lossy(&output.stderr));
            let mut dropped = false;
            if let Some(i) = all.find("Not in scope:") {
                let after = &all[i + "Not in scope:".len()..];
                if let Some(tok) = after.split_whitespace().next() {
                    let tok = tok.trim_start_matches("M.");
                    let before = names.len();
                    names.retain(|n| n != tok);
                    dropped = names.len() < before;
                    if dropped {
                        eprintln!(
                            "agda2antt: dropping seed {tok} (not in scope from an importer); retry {}",
                            attempt + 1
                        );
                    }
                }
            }
            // Any other error located at a line of the generated Dump module's seed list (an
            // ambiguous name, a name that cannot be quoted): drop the seed on that line. (The
            // library may have a Dump.agda of its own: the prefix tells them apart.)
            let anchor = format!("/{WORK_NS}/Dump.agda:");
            if !dropped
                && let Some(pos) = all.find(&anchor)
                && let Some(line) = all[pos + anchor.len()..]
                    .split(|c: char| !c.is_ascii_digit())
                    .next()
                    .and_then(|s| s.parse::<usize>().ok())
                && line >= first_seed_line
                && line - first_seed_line < names.len()
            {
                let tok = names.remove(line - first_seed_line);
                dropped = true;
                // (what Agda said, in one line: which kind of name cannot be a seed is worth knowing,
                // above all for 'dump --own', where a dropped seed's definition is in the dump only
                // if another definition of its file mentions it)
                let said: String = all[pos..]
                    .lines()
                    .take(3)
                    .map(str::trim)
                    .collect::<Vec<_>>()
                    .join(" ");
                eprintln!(
                    "agda2antt: dropping seed {tok} (Agda error at its line of the generated module {WORK_NS}.Dump: {}); retry {}",
                    crate::preview_line(&said, 300),
                    attempt + 1
                );
            }
            if !dropped {
                // How Agda ended, its own last words (its error displays and what it wrote to
                // stderr: a heap that ran out says so there), and the last record that arrived.
                // The walk prints a record when it has rendered it whole, so Agda was on what
                // the walk does next: usually the first name that record mentions that is of
                // this file and has no record yet (the walk is depth-first). A heap that ran
                // out, a signal from the system and a type error look alike without these.
                // (Under --interaction-json Agda exits with status 0 after an error display.)
                let ended = match output.status.code() {
                    Some(c) => format!("exit status {c}"),
                    None => format!("ended by the system ({})", output.status),
                };
                let words: String = all
                    .chars()
                    .rev()
                    .take(3000)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                let said = if !words.trim().is_empty() {
                    words.trim().to_string()
                } else if output.status.code().is_none() {
                    "Agda printed nothing: a process that the system ends, for its memory or by a signal, says nothing".to_string()
                } else {
                    "Agda showed no error and wrote nothing to stderr".to_string()
                };
                let records = text.lines().filter(|l| l.starts_with("(entry ")).count();
                // (the records that did arrive are kept beside the dumps, for whoever looks for
                // the definition that was too much)
                let partial = self.work.join("dumps").join(format!("{module}.partial"));
                let kept = records > 0
                    && fs::create_dir_all(self.work.join("dumps")).is_ok()
                    && fs::write(&partial, &text).is_ok();
                let last = text
                    .lines()
                    .rev()
                    .find(|l| l.starts_with("(entry "))
                    .and_then(|l| l.split('"').nth(1))
                    .map(|n| {
                        format!(
                            "after {records} record(s), the last for {n}{}",
                            if kept {
                                format!(" (kept in {})", partial.display())
                            } else {
                                String::new()
                            }
                        )
                    })
                    .unwrap_or_else(|| "before any record".to_string());
                // (one line first: the list of failed files at a run's end shows only that)
                let first = said.lines().next().unwrap_or("").to_string();
                return Err(Box::new(AgdaError(format!(
                    "{module}: Agda ended with {ended} {last}: {first}\n(the generated module {WORK_NS}.Dump; all that Agda said:)\n{said}"
                ))));
            }
        }
        Err(Box::new(AgdaError(format!(
            "{module}: Agda would not take {ATTEMPTS} of its exported names as seeds, one after another (the lines 'dropping seed' above say which and why): the dump of this module is given up"
        ))))
    }
}

/// 'text' as it stands inside a Haskell string literal, which is what the interaction protocol
/// reads its arguments as: a backslash and a double quote escaped, a line break as a space.
fn haskell_string(text: &str) -> String {
    text.chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect::<String>()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
}

/// A running 'agda --interaction-json' with one of the modules that the driver writes loaded (Probe,
/// Sample): commands go in one at a time, and the answers come back line by line from a thread that
/// reads its output.
struct Session {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    lines: std::sync::mpsc::Receiver<String>,
    /// where Agda's standard error goes: a heap that ran out says so there
    stderr: PathBuf,
    /// the last lines of Agda's output that were no JSON (an option that it refuses is told so)
    plain: std::collections::VecDeque<String>,
}

/// What the next line of interest in a session's output says.
enum Heard {
    /// a RunningInfo message (the driver's records arrive so)
    Record(String),
    /// a DisplayInfo ModuleContents: the names that the module exports, and its submodules
    Contents {
        names: Vec<String>,
        modules: Vec<String>,
    },
    /// a DisplayInfo of any kind but ModuleContents and Error: the kind's name (NormalForm,
    /// AllGoalsWarnings)
    Done(String),
    /// a DisplayInfo Error, with Agda's message
    Failed(String),
    /// not one line of interest within the time allowed
    Silence,
    /// Agda's output ended: the process is gone (out of memory, a crash)
    Ended,
}

impl Heard {
    /// What one line of Agda's output says, if it is of interest.
    fn in_line(line: &str) -> Option<Heard> {
        let line = line.trim_start_matches("JSON> ");
        // (so Agda answers a command that it cannot read, and goes on to the next)
        if line.starts_with("cannot read: ") || line.starts_with("not consumed: ") {
            return Some(Heard::Failed(line.to_string()));
        }
        let v = serde_json::from_str::<serde_json::Value>(line).ok()?;
        if v["kind"] == "RunningInfo" {
            return Some(Heard::Record(v["message"].as_str()?.to_string()));
        }
        if v["kind"] != "DisplayInfo" {
            return None;
        }
        let info = &v["info"];
        let strings = |of: &serde_json::Value, at: fn(&serde_json::Value) -> &serde_json::Value| {
            (of.as_array().into_iter().flatten())
                .filter_map(|v| at(v).as_str().map(str::to_string))
                .collect()
        };
        Some(if info["kind"] == "Error" {
            Heard::Failed(error_message(info))
        } else if info["kind"] == "ModuleContents" {
            Heard::Contents {
                names: strings(&info["contents"], |c| &c["name"]),
                modules: strings(&info["names"], |m| m),
            }
        } else {
            Heard::Done(info["kind"].as_str().unwrap_or_default().to_string())
        })
    }
}

impl Session {
    /// Starts Agda and loads 'file'. 'to' says in an error what the session was for: "agda could not
    /// {to}: …". The load is given up when Agda has printed nothing of interest for 'quiet': each
    /// "Checking …" line starts the time anew.
    fn start(
        agda: &Agda,
        libs: &Path,
        file: &Path,
        to: &str,
        quiet: std::time::Duration,
    ) -> R<Session> {
        // (beside the module, and named after it: whoever shares it shares the module too)
        let stderr = file.with_extension("stderr.txt");
        let mut child = Command::new(&agda.agda)
            .arg(format!("--library-file={}", libs.display()))
            .arg("-v")
            .arg("agda2antt:10")
            .arg(NO_FORCING)
            .arg("--interaction-json")
            .current_dir(&agda.work)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(fs::File::create(&stderr)?))
            .spawn()?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(stdout)
                .lines()
                .map_while(Result::ok)
            {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut session = Session {
            child,
            stdin,
            lines,
            stderr,
            plain: Default::default(),
        };
        let load = format!(
            "Cmd_load \"{}\" []",
            haskell_string(&file.display().to_string())
        );
        if session.send(&load, file).is_err() {
            let how = session.ended();
            return Err(Box::new(AgdaError(format!("agda could not {to}: {how}"))));
        }
        loop {
            match session.hear(quiet) {
                Heard::Done(kind) if kind == "AllGoalsWarnings" => return Ok(session),
                Heard::Done(_) | Heard::Record(_) | Heard::Contents { .. } => {}
                Heard::Failed(why) => {
                    return Err(Box::new(AgdaError(format!("agda could not {to}: {why}"))));
                }
                Heard::Silence => {
                    return Err(Box::new(AgdaError(format!(
                        "agda could not {to}: {} while it loaded what that needs",
                        silent_for(quiet)
                    ))));
                }
                Heard::Ended => {
                    let how = session.ended();
                    return Err(Box::new(AgdaError(format!(
                        "agda could not {to}: while it loaded what that needs, {how}"
                    ))));
                }
            }
        }
    }

    /// How Agda ended, once its output has: its exit status or the system's signal, and its last words
    /// (what it wrote to its standard error, or else its last plain line). A heap that ran out, a signal
    /// from the system and an option that Agda refuses look alike without these.
    fn ended(&mut self) -> String {
        let _ = self.child.kill();
        let how = match self.child.wait() {
            Ok(status) => match status.code() {
                Some(c) => format!("Agda ended with exit status {c}"),
                None => format!("Agda was ended by the system ({status})"),
            },
            Err(e) => format!("Agda ended, and how could not be learned ({e})"),
        };
        let written = fs::read_to_string(&self.stderr).unwrap_or_default();
        let plain = Vec::from(std::mem::take(&mut self.plain)).join("\n");
        let words = match (written.trim(), plain.trim()) {
            ("", "") => return format!("{how}, and said nothing"),
            ("", plain) => plain,
            (written, _) => written,
        };
        // (how it ended stands on the first line: the list of failed files at a run's end shows only that)
        let lines: Vec<&str> = words.lines().collect();
        let last = &lines[lines.len().saturating_sub(LAST_WORDS)..];
        format!("{how}: {}", last.join("\n"))
    }

    fn send(&mut self, command: &str, file: &Path) -> R<()> {
        writeln!(
            self.stdin,
            "IOTCM \"{}\" None Direct ({command})",
            haskell_string(&file.display().to_string())
        )?;
        self.stdin.flush()?;
        Ok(())
    }

    fn hear(&mut self, cap: std::time::Duration) -> Heard {
        let deadline = std::time::Instant::now() + cap;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let line = match self.lines.recv_timeout(left) {
                Ok(line) => line,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return Heard::Silence,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Heard::Ended,
            };
            match Heard::in_line(&line) {
                Some(heard) => return heard,
                None if !line.trim_start_matches("JSON> ").starts_with('{') => {
                    self.plain.push_back(line);
                    if self.plain.len() > LAST_WORDS {
                        self.plain.pop_front();
                    }
                }
                None => {}
            }
        }
    }

    fn end(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// (Rust neither ends nor awaits a child process that is dropped.)
impl Drop for Session {
    fn drop(&mut self) {
        self.end();
    }
}

/// How many lines of what Agda last said are shown when it has ended.
const LAST_WORDS: usize = 20;

/// What is said of a [`Heard::Silence`].
fn silent_for(quiet: std::time::Duration) -> String {
    format!("Agda printed nothing for {} s", quiet.as_secs())
}

impl Agda {
    /// What 'agda --version' prints first.
    pub fn version(&self) -> R<String> {
        let out = Command::new(&self.agda).arg("--version").output()?;
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_string())
    }

    /// The normal form of each of 'asks', by reflection's 'normalise' (the macro 'value' of the
    /// driver's Agda module), evaluated one at a time through the interaction protocol under
    /// IgnoreAbstract, as the dumps are made (Cmd_compute_toplevel, the command 'agda2antt dump'
    /// uses). A term that Agda refuses is an error of that term alone; but every term's imports
    /// are in one module, and where that module does not load, this term and every one after it
    /// is an error. A term that gets no answer within 'cap', during which Agda ends, or before
    /// which Agda had ended, is not evaluated: Agda is started again for the next one, since a
    /// command cannot be interrupted.
    pub fn sample(
        &self,
        asks: &[crate::sample::Ask],
        cap: std::time::Duration,
    ) -> R<Vec<crate::sample::Outcome>> {
        use crate::sample::Outcome;
        let libs = self.libraries_file()?;
        let imports: BTreeSet<&str> = asks
            .iter()
            .flat_map(|a| a.imports.iter().map(String::as_str))
            .collect();
        let mut src = format!("module {WORK_NS}.Sample where\nopen import {WORK_NS}.Quote\n");
        for m in &imports {
            let _ = writeln!(src, "import {m}");
        }
        let file = self.work.join(WORK_NS).join("Sample.agda");
        fs::write(&file, src)?;
        // (loading checks whatever the imports need checking: give it long)
        let load_cap = std::time::Duration::from_secs(3600);
        let mut session: Option<Session> = None;
        let mut out = Vec::new();
        for (k, ask) in asks.iter().enumerate() {
            if session.is_none() {
                let to = format!("load the sampler's module {}", file.display());
                match Session::start(self, &libs, &file, &to, load_cap) {
                    Ok(s) => session = Some(s),
                    // (all the terms' imports are in the one module: where it does not load,
                    // none of the terms left can be evaluated, and each is told why)
                    Err(why) => {
                        let why = format!(
                            "no term from this one on could be evaluated: Agda did not start, or the module that imports every term's modules did not load (one import that Agda cannot find or check is enough): {why}"
                        );
                        out.extend(asks[k..].iter().map(|_| Outcome::Error(why.clone())));
                        break;
                    }
                }
            }
            let s = session.as_mut().unwrap();
            let text = haskell_string(&ask.agda);
            // (Agda may have ended since its last answer: the write then fails, and that is this
            // term's outcome, not the run's)
            if s.send(
                &format!("Cmd_compute_toplevel IgnoreAbstract \"value {k} ({text})\""),
                &file,
            )
            .is_err()
            {
                s.end();
                session = None;
                out.push(Outcome::NotEvaluated(
                    "Agda had ended before this term was sent to it (out of memory, or a crash, after the term before); asking for this term again may give its value".into(),
                ));
                continue;
            }
            let mut value: Option<Result<String, String>> = None;
            let mut types = std::collections::HashMap::new();
            let outcome = loop {
                match s.hear(cap) {
                    Heard::Record(msg) => {
                        for line in msg.lines() {
                            if let Some((c, d)) = crate::sample::read_ctor_record(line) {
                                types.insert(c, d);
                            } else if let Some((n, v)) =
                                crate::sample::read_value_record(line, &types)
                                && n == k
                            {
                                value = Some(v);
                            }
                        }
                    }
                    Heard::Done(kind) if kind == "NormalForm" => {
                        break match value.take() {
                            Some(Ok(v)) => Outcome::Value(v),
                            Some(Err(why)) => Outcome::Error(why),
                            None => Outcome::Error(
                                "Agda answered, but the value record did not arrive".into(),
                            ),
                        };
                    }
                    Heard::Done(_) | Heard::Contents { .. } => {}
                    Heard::Failed(why) => break Outcome::Error(why),
                    Heard::Silence => {
                        s.end();
                        session = None;
                        break Outcome::NotEvaluated(format!(
                            "no answer from Agda within {} s",
                            cap.as_secs()
                        ));
                    }
                    Heard::Ended => {
                        s.end();
                        session = None;
                        break Outcome::NotEvaluated(
                            "Agda ended while it evaluated this term (out of memory, or a crash): more seconds will not help".into(),
                        );
                    }
                }
            };
            out.push(outcome);
        }
        if let Some(mut s) = session {
            s.end();
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<AgdaLib, String> {
        AgdaLib::parse(text, Path::new("/d/lib.agda-lib"))
    }
    fn paths(ps: &[&str]) -> Vec<PathBuf> {
        ps.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn reads_name_and_include_from_the_cubical_library_s_file() {
        let lib = parse(
            "name: cubical-0.9\ninclude: .\ndepend:\nflags: --safe --cubical --no-import-sorts -WnoUnsupportedIndexedMatch --guardedness\n",
        )
        .unwrap();
        assert_eq!(lib.name, "cubical-0.9");
        assert_eq!(lib.include, paths(&["/d/."]));
    }

    #[test]
    fn a_field_continues_on_indented_lines_and_an_absolute_path_stays() {
        let lib = parse("name:\n  dev\ninclude: src\n  gen /abs\n\t../base\n").unwrap();
        assert_eq!(lib.name, "dev");
        assert_eq!(
            lib.include,
            paths(&["/d/src", "/d/gen", "/abs", "/d/../base"])
        );
    }

    #[test]
    fn a_comment_is_two_dashes_followed_by_a_space_wherever_they_stand() {
        assert_eq!(
            parse("-- a development\nname: dev-- its name\n")
                .unwrap()
                .name,
            "dev"
        );
        assert_eq!(parse("name: a--b -- c\n").unwrap().name, "a--b");
        // no space after the dashes: not a comment, and so a second word
        assert!(parse("name: plain --x\n").is_err());
        assert!(parse("name: plain --\n").is_err());
        // flags are not read, and are not a comment either
        assert_eq!(parse("flags: --safe\nname: x\n").unwrap().name, "x");
    }

    #[test]
    fn include_paths_split_at_spaces_with_agda_s_two_escapes() {
        let lib = parse("name: x\ninclude: my\\ src a\\\\b\tc\n").unwrap();
        assert_eq!(lib.include, paths(&["/d/my src", "/d/a\\b\tc"]));
    }

    #[test]
    fn a_byte_order_mark_goes_and_agda_s_six_line_ends_end_lines() {
        let lib = parse("\u{feff}name: t\r\ninclude: src\r  gen\u{c}\tmore\u{2028}").unwrap();
        assert_eq!(lib.name, "t");
        assert_eq!(lib.include, paths(&["/d/src", "/d/gen", "/d/more"]));
        assert_eq!(
            parse("name: t\u{85}include: a\u{2029}").unwrap().include,
            paths(&["/d/a"])
        );
    }

    #[test]
    fn the_flags_that_hide_marks_are_known() {
        assert_eq!(
            hides_marks("--cubical --guardedness -WnoUnsupportedIndexedMatch"),
            None
        );
        assert_eq!(
            hides_marks("--without-K --erasure --prop --two-level"),
            None
        );
        for flag in HIDES_MARKS {
            assert_eq!(hides_marks(&format!("--without-K  {flag}")), Some(flag));
        }
    }

    #[test]
    fn no_include_field_means_no_directory_as_for_agda() {
        assert_eq!(parse("name: x\n").unwrap().include, paths(&[]));
    }

    #[test]
    fn what_agda_refuses_is_refused_and_a_missing_name_too() {
        for bad in [
            "include: .\n",   // no name: Agda allows it, the generated library cannot depend on it
            "name: a b\n",    // two words
            "name: a\n  b\n", // two lines
            "  src\n",        // an indented line before any field
            "name x\n",       // no colon
            "my name: x\n",   // a field's name is one word
            ": x\n",          // no field name
            "name: x\ninclude: a\ninclude: b\n", // a field given twice
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn agda_s_error_message_is_found_in_both_shapes_of_the_protocol() {
        let new: serde_json::Value = serde_json::from_str(
            r#"{"kind":"Error","error":{"message":"[InfectiveImport] Importing module A"},"warnings":[]}"#,
        )
        .unwrap();
        assert_eq!(error_message(&new), "[InfectiveImport] Importing module A");
        // Agda's advice for a library that is not registered cannot be followed here
        let missing: serde_json::Value = serde_json::from_str(
            r#"{"kind":"Error","error":{"message":"error: [LibraryError]\nLibrary 'base' not found."}}"#,
        )
        .unwrap();
        assert!(error_message(&missing).ends_with("with another --library)"));
        // a library Agda cannot write its interface files into
        let read_only: serde_json::Value = serde_json::from_str(
            r#"{"kind":"Error","error":{"message":"/w/Probe.agda:2.1-31\n/nix/store/x/_build/2.8.0/agda/Cubical/Core/Primitives.agdai:\nremoveLink: permission denied (Permission denied)"}}"#,
        )
        .unwrap();
        assert!(error_message(&read_only).ends_with("copy of the library's sources)"));
        // or make its _build directory (Agda 2.8.0's words on a read-only library without one)
        let no_build: serde_json::Value = serde_json::from_str(
            r#"{"kind":"Error","error":{"message":"/l/Forced.agda:6.1-17\n/l/_build: createDirectory:\npermission denied (Permission denied)"}}"#,
        )
        .unwrap();
        assert!(error_message(&no_build).ends_with("copy of the library's sources)"));
    }

    /// A stand-in for Agda: a shell script that notes each start in the file 'starts' beside it, and
    /// then runs 'body' with each line of its input in $line. Returns the driver over it.
    fn stand_in(test: &str, body: &str) -> Agda {
        let dir = std::env::temp_dir().join(format!("agda2antt-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("agda");
        let text = format!(
            "#!/bin/sh\necho started >> \"$(dirname \"$0\")/starts\"\nwhile IFS= read -r line; do\n{body}\ndone\n"
        );
        // A child process writes the script, so that this process never has it open for writing.
        // The tests run on several threads. If one of them started a process while another had its
        // script open, the new process would hold that script open too until it ran its own program,
        // and the system starts no file that is open for writing ("Text file busy").
        let mut writer = Command::new("sh")
            .args(["-c", r#"cat > "$0" && chmod 755 "$0""#])
            .arg(&script)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut to_writer = writer.stdin.take().unwrap();
        to_writer.write_all(text.as_bytes()).unwrap();
        drop(to_writer);
        assert!(writer.wait().unwrap().success());
        Agda {
            agda: script,
            libraries: vec![],
            flags: String::new(),
            work: dir.join("work"),
            own: false,
        }
    }

    /// The stand-in's answer to a load, and to a question about the module 'of'.
    const LOADS: &str = r#"case "$line" in *Cmd_load*)
  echo '{"kind":"RunningInfo","message":"Checking M"}'
  echo 'JSON> {"kind":"DisplayInfo","info":{"kind":"AllGoalsWarnings"}}'
  echo '{"kind":"InteractionPoints","interactionPoints":[]}';; esac"#;
    fn answers(of: &str, name: &str, modules: &str) -> String {
        format!(
            r#"case "$line" in *'AsIs "{of}")')
  echo 'JSON> {{"kind":"Status","status":{{}}}}'
  echo '{{"kind":"DisplayInfo","info":{{"kind":"ModuleContents","contents":[{{"name":"{name}","term":"T"}}],"names":[{modules}],"telescope":[]}}}}';; esac"#
        )
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "the stand-in for Agda is a shell script, and Windows has no `sh` to run it"
    )]
    fn agda_is_started_once_for_a_module_and_all_its_submodules() {
        let body = [
            LOADS.to_string(),
            answers("M", "x", r#""A","B""#),
            answers("M.A", "w", r#""C""#),
            answers("M.A.C", "v", ""),
            answers("M.B", "y", r#""A""#),
            answers("M.B.A", "z", ""),
        ]
        .join("\n");
        let agda = stand_in("once", &body);
        let names = agda.module_contents("M").unwrap();
        // (the last submodule named is asked first, and its own submodules before its sisters)
        assert_eq!(names, ["x", "B.y", "B.A.z", "A.w", "A.C.v"]);
        let starts = fs::read_to_string(agda.agda.with_file_name("starts")).unwrap();
        assert_eq!(starts.lines().count(), 1, "Agda's starts");
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "the stand-in for Agda is a shell script, and Windows has no `sh` to run it"
    )]
    fn a_submodule_that_agda_cannot_show_is_named_with_agda_s_words() {
        let refuses = r#"case "$line" in *'AsIs "M.B")')
  echo '{"kind":"DisplayInfo","info":{"kind":"Error","error":{"message":"no such module"}}}';; esac"#;
        let body = [LOADS, &answers("M", "x", r#""A","B""#), refuses].join("\n");
        let said = stand_in("refused", &body).module_contents("M").unwrap_err();
        assert_eq!(
            said.to_string(),
            "agda could not show the contents of M.B: no such module"
        );
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "the stand-in for Agda is a shell script, and Windows has no `sh` to run it"
    )]
    fn how_agda_ended_is_said_with_its_last_words() {
        let dies = "echo 'agda: Heap exhausted;' >&2; exit 251";
        let said = stand_in("dies-loading", dies)
            .module_contents("M")
            .unwrap_err();
        assert_eq!(
            said.to_string(),
            "agda could not show the contents of M: while it loaded what that needs, Agda ended with exit status 251: agda: Heap exhausted;"
        );
        let later = r#"case "$line" in *'AsIs "M")') echo 'Error: no such option'; exit 1;; esac"#;
        let body = [LOADS, later].join("\n");
        let said = stand_in("dies-asked", &body)
            .module_contents("M")
            .unwrap_err();
        assert_eq!(
            said.to_string(),
            "agda could not show the contents of M: Agda ended with exit status 1: Error: no such option"
        );
    }

    #[test]
    fn a_module_s_contents_are_heard_as_its_names_and_its_submodules() {
        let line = r#"JSON> {"kind":"DisplayInfo","info":{"kind":"ModuleContents","contents":[{"name":"f","term":"ℕ"},{"name":"_∙_","term":"ℕ → ℕ"}],"names":["R","M"],"telescope":[]}}"#;
        let Some(Heard::Contents { names, modules }) = Heard::in_line(line) else {
            panic!("not heard as a module's contents")
        };
        assert_eq!(names, ["f", "_∙_"]);
        assert_eq!(modules, ["R", "M"]);
        // another kind is named; what is no answer is passed over
        let done = r#"{"kind":"DisplayInfo","info":{"kind":"AllGoalsWarnings"}}"#;
        assert!(
            matches!(Heard::in_line(done), Some(Heard::Done(kind)) if kind == "AllGoalsWarnings")
        );
        let unread = "JSON> cannot read: IOTCM";
        assert!(
            matches!(Heard::in_line(unread), Some(Heard::Failed(why)) if why == "cannot read: IOTCM")
        );
        assert!(Heard::in_line(r#"{"kind":"Status","status":{}}"#).is_none());
        assert!(Heard::in_line("JSON> ").is_none());
    }

    #[test]
    fn a_dollar_sign_is_doubled_in_the_libraries_file() {
        assert_eq!(
            libraries_entry(Path::new("/t/lib$HOME/a$/x.agda-lib")),
            "/t/lib$$HOME/a$$/x.agda-lib\n"
        );
        let old: serde_json::Value =
            serde_json::from_str(r#"{"kind":"Error","message":"Not in scope: M.x"}"#).unwrap();
        assert_eq!(error_message(&old), "Not in scope: M.x");
        let neither: serde_json::Value = serde_json::from_str(r#"{"kind":"Error"}"#).unwrap();
        assert_eq!(
            error_message(&neither),
            "(Agda reported an error without a message)"
        );
    }

    #[test]
    fn the_first_seed_s_line_is_counted_from_the_generated_module() {
        let names = ["a".to_string(), "R.f".to_string()];
        let (src, first) = dump_module("Lib.M", &names);
        let lines: Vec<&str> = src.lines().collect();
        assert_eq!(lines[first - 1], "  (quote M.a) ∷");
        assert_eq!(lines[first], "  (quote M.R.f) ∷");
        assert_eq!(lines[first + 1], "  []");
        assert!(lines.contains(&"import Lib.M as M"));
    }
}

#[cfg(test)]
mod former_driver_file_tests {
    use super::former_driver_file;

    #[test]
    fn only_an_older_driver_s_own_files_are_recognized() {
        // as written since the flags moved to the library file, and with the OPTIONS line before
        assert!(former_driver_file(
            "Probe.agda",
            "module Probe where\nimport Cubical.Foundations.Prelude\n"
        ));
        assert!(former_driver_file(
            "Probe.agda",
            "{-# OPTIONS --cubical --guardedness -WnoUnsupportedIndexedMatch #-}\nmodule Probe where\nimport A\n"
        ));
        assert!(former_driver_file(
            "Dump.agda",
            "{-# OPTIONS --cubical #-}\nmodule Dump where\nopen import Agda2Antt\nopen import Agda.Builtin.Unit\n"
        ));
        assert!(former_driver_file(
            "Agda2Antt.agda",
            "-- agda2antt, Agda side: render reflected definitions as S-expressions\n"
        ));
        // Dump as written since the flags moved to the library file
        assert!(former_driver_file(
            "Dump.agda",
            "module Dump where\nopen import Agda2Antt\nopen import Agda.Builtin.Unit\n"
        ));
        // the Agda side was never written into the work directory behind an OPTIONS line
        assert!(!former_driver_file(
            "Agda2Antt.agda",
            "{-# OPTIONS --cubical #-}\n-- agda2antt, Agda side: render reflected definitions\n"
        ));
        // a user's own module of that name, even one that begins alike
        assert!(!former_driver_file(
            "Probe.agda",
            "module Probe where\nimport A\ndata T : Set where\n"
        ));
        assert!(!former_driver_file(
            "Probe.agda",
            "module Probe where\n-- mine\n"
        ));
        assert!(!former_driver_file(
            "Dump.agda",
            "module Dump where\nopen import Probe\n"
        ));
        // the driver's text under another file name
        assert!(!former_driver_file(
            "Notes.agda",
            "module Probe where\nimport A\n"
        ));
        // other line ends, no final newline, a pragma that is not closed on its line
        assert!(!former_driver_file(
            "Probe.agda",
            "module Probe where\r\nimport A\r\n"
        ));
        assert!(!former_driver_file(
            "Probe.agda",
            "module Probe where\nimport A"
        ));
        assert!(!former_driver_file(
            "Probe.agda",
            "{-# OPTIONS --cubical\n#-}\nmodule Probe where\nimport A\n"
        ));
    }
}
