// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! `--allow-native-ext` through the built
//! binary:
//! `--help` lists the compiled-in extensions under the flag; a well-formed list is accepted by
//! check (surface file, core file, project), print, type, nf and report and, for a file that
//! imports no extension's module, changes neither verdict nor output (but for `antt report`'s
//! `trust` and a surface file's or a library's summary line, which name the extensions enabled, and
//! the note of `nf` and `type`, which counts them); an unknown name, a missing
//! requirement, a missing list and a repeated flag are usage errors that say why; `nat`'s module
//! is importable under the flag and refused, naming the flag, without it. The registry's
//! own rules are unit-tested in `antt_terms::native`; this pins the command line's wiring.

mod common;

use std::path::PathBuf;
use std::process::{Command, Output};

fn antt(args: &[&str]) -> Output {
    Command::new(common::antt_program())
        .env(
            "ANTT_CACHE_DIR",
            // (a fresh, private artifact cache per command, under cargo's target tmp dir: the
            // test neither reads another build's artifacts nor depends on which test ran first)
            option_env!("CARGO_TARGET_TMPDIR")
                .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
                .join(format!("antt-test-cache-{}", common::unique())),
        )
        .args(args)
        .output()
        .expect("antt runs")
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn text(o: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// stdout without the report's wall-clock counters (`elab_micros`, `kernel_micros`), the one
/// thing in it that differs between two runs of one file
fn deterministic(o: &Output) -> String {
    text(o)
        .0
        .lines()
        .filter(|l| !l.contains("_micros\""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `antt report`'s document without its wall-clock counters and without its `trust` object (which
/// names the native extensions a run enabled: the one thing the flag is MEANT to change there).
fn report_without_trust(o: &Output) -> serde_json::Value {
    fn scrub(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(m) => {
                m.retain(|k, _| !k.ends_with("_micros"));
                m.values_mut().for_each(scrub);
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(scrub),
            _ => {}
        }
    }
    let mut doc: serde_json::Value = serde_json::from_slice(&o.stdout).expect("one JSON document");
    doc.as_object_mut().expect("an object").remove("trust");
    scrub(&mut doc);
    doc
}

/// The `trust` object of `antt report`'s document.
fn trust_of(o: &Output) -> serde_json::Value {
    let doc: serde_json::Value = serde_json::from_slice(&o.stdout).expect("one JSON document");
    doc["trust"].clone()
}

#[test]
fn help_lists_every_extension_under_the_flag() {
    let out = antt(&["--help"]);
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(stdout.contains("--allow-native-ext EXT,…"), "{stdout}");
    assert!(
        stdout.contains("native extensions, for --allow-native-ext"),
        "{stdout}"
    );
    // one line per extension antt-native ships, in its order, requirements stated
    assert!(stdout.contains("\n  nat "), "{stdout}");
    assert!(
        stdout.contains("\n  list ") && stdout.contains("(requires nat)"),
        "{stdout}"
    );
    // called with nothing, antt prints the same text on stderr with exit 2
    let out = antt(&[]);
    let (_, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr.contains("\n  nat "), "{stderr}");
    // a command's own help names them all on the flag's line
    for cmd in ["check", "print", "nf", "type", "info", "tokens", "report"] {
        let out = antt(&[cmd, "--help"]);
        let (stdout, _) = text(&out);
        let line = (stdout.lines())
            .find(|l| l.starts_with("  --allow-native-ext EXT,…: "))
            .unwrap_or_else(|| panic!("{cmd}: {stdout}"));
        let names = line.rsplit_once("This build has: ").expect("the names").1;
        let names: Vec<&str> = names.split(", ").collect();
        assert!(
            names.contains(&"nat") && names.contains(&"list"),
            "{cmd}: {line}"
        );
    }
}

/// What lets one cached file serve runs with the flag and without:
/// a file that imports no extension's
/// module gets the same report, step counts included, whatever is enabled. Two library modules
/// whose counts once moved, and the nest of two-argument calls that was once quadratic under the flag.
#[test]
fn enabling_an_extension_moves_no_step_of_a_file_that_imports_nothing() {
    let lib = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../lib/src");
    let dir = std::env::temp_dir().join(format!("antt-native-steps-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    common::scratch_project(&dir);
    let nest = dir.join("Nest.antt");
    let calls = (0..256).fold("true".to_string(), |t, _| format!("(not2 {t} true)"));
    common::write(
        &nest,
        format!(
            "data Bool : Type 0 where\n  true false : Bool\n\nabbrev not2 : Bool → Bool → Bool\nnot2 true _ = false\nnot2 false _ = true\n\nabbrev p : Id Bool {calls} true\np = refl\n"
        ),
    )
    .unwrap();
    for file in [lib.join("Path.antt"), lib.join("Circle/Winding.antt"), nest] {
        let f = file.to_str().unwrap();
        let plain = antt(&["report", "--no-cache", f]);
        let flagged = antt(&["report", "--no-cache", "--allow-native-ext", "nat", f]);
        assert_eq!(plain.status.code(), Some(0), "{f}: {}", text(&plain).1);
        assert_eq!(
            report_without_trust(&plain),
            report_without_trust(&flagged),
            "{f}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A call of `omega`, `grind` or `grind_qf` imports the extension, so one cache serves runs with the flag and without.
#[test]
fn a_call_of_a_tactic_of_arithmetic_imports_the_extension() {
    for (name, call) in [
        ("Omega", "first_of (omega, assumption)"),
        ("Grind", "grind"),
        ("GrindQf", "first_of (grind_qf, assumption)"),
    ] {
        let dir = std::env::temp_dir().join(format!("antt-call-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        common::scratch_project(&dir);
        let below = format!("pub t : (A : Type 0) → A → A\nt A x = {call}\n");
        common::write(dir.join("Below.antt"), below).unwrap();
        common::write(dir.join("Lib.antt"), "pub mod Below\n").unwrap();
        let run = |on: bool| {
            let flag = on.then_some(["--allow-native-ext", "nat"]);
            let out = Command::new(env!("CARGO_BIN_EXE_antt"))
                .env("ANTT_CACHE_DIR", dir.join("cache"))
                .arg("check")
                .args(flag.iter().flatten())
                .arg(&dir)
                .output();
            out.expect("antt runs").status.code()
        };
        let seen = [false, true, false, true].map(run);
        assert_eq!(seen, [1, 0, 1, 0].map(Some), "{name}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_well_formed_list_is_accepted_everywhere_and_changes_no_verdict() {
    let surface = fixtures().join("surface/accept/core/Naturals.antt");
    let core = fixtures().join("accept/core/Church.core.antt");
    // (a library whose fixtures include must-reject modules: exit 1 with or without the flag)
    let project = fixtures().join("surface/libraries/basic");
    for (args, status) in [
        (vec!["check", surface.to_str().unwrap()], 0),
        (vec!["check", core.to_str().unwrap()], 0),
        (vec!["print", core.to_str().unwrap()], 0),
        (vec!["type", surface.to_str().unwrap(), "two"], 0),
        (vec!["check", project.to_str().unwrap()], 1),
        (vec!["report", surface.to_str().unwrap()], 0),
    ] {
        let plain = antt(&args);
        let mut flagged_args = args.clone();
        // after FILE, as scripts write it; names in any order, blanks allowed
        flagged_args.extend(["--allow-native-ext", "list, nat"]);
        let flagged = antt(&flagged_args);
        assert_eq!(
            plain.status.code(),
            Some(status),
            "{args:?}: {}",
            text(&plain).1
        );
        assert_eq!(
            flagged.status.code(),
            Some(status),
            "{flagged_args:?}: {}",
            text(&flagged).1
        );
        // what is printed is a function of the file and of nothing the flag changes yet (stdout;
        // the project summary's wall-clock tail is on stderr) — but for one thing: `antt report`
        // says in its `trust` object which extensions the run enabled, in registration order
        if args[0] == "report" {
            assert_eq!(trust_of(&plain)["native_extensions"], serde_json::json!([]));
            assert_eq!(trust_of(&plain)["clean"], true);
            assert_eq!(
                trust_of(&flagged)["native_extensions"],
                serde_json::json!(["nat", "list"])
            );
            assert_eq!(trust_of(&flagged)["clean"], false);
            assert!(trust_of(&plain).get("native_operations").is_none());
            assert_eq!(
                report_without_trust(&plain),
                report_without_trust(&flagged),
                "{args:?}"
            );
        } else {
            assert_eq!(deterministic(&plain), deterministic(&flagged), "{args:?}");
        }
    }
    // before FILE too, and for nf
    let out = antt(&[
        "nf",
        "--allow-native-ext",
        "nat",
        surface.to_str().unwrap(),
        "two",
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out).1);
}

#[test]
fn the_nat_module_is_imported_under_the_flag_and_refused_without_it() {
    let file = fixtures().join("native/accept/Arithmetic.antt");
    let f = file.to_str().unwrap();
    let plain = antt(&["check", f]);
    assert_eq!(plain.status.code(), Some(1), "{}", text(&plain).1);
    let said = format!("{}{}", text(&plain).0, text(&plain).1);
    assert!(
        said.contains("module `Prim.Native.Nat`: it belongs to the native extension `nat`, which this run has not enabled; ")
            && said.contains("pass `--allow-native-ext nat`"),
        "{said}"
    );
    let flagged = antt(&["check", "--allow-native-ext", "nat", f]);
    assert_eq!(flagged.status.code(), Some(0), "{}", text(&flagged).1);
    // the extensions that ship draw no warning (docs/native-extensions.md, "The warning")
    for enabled in ["nat", "nat,char,string"] {
        let checked = antt(&["check", "--allow-native-ext", enabled, f]);
        let said = format!("{}{}", text(&checked).0, text(&checked).1);
        assert!(!said.contains("warning"), "{enabled}: {said}");
        let report = antt(&["report", "--allow-native-ext", enabled, f]);
        assert_eq!(
            trust_of(&report)["native_warnings"],
            serde_json::json!([]),
            "{enabled}"
        );
    }
    // (the key is said only of a run that enabled an extension)
    let trust = trust_of(&antt(&["report", f]));
    assert!(trust.get("native_warnings").is_none(), "{trust}");
    let nf = antt(&["nf", "--allow-native-ext", "nat", f, "answer"]);
    assert_eq!(text(&nf).0.trim(), "774706380", "{}", text(&nf).1);
    // the report says which definitions take the extension's word
    let report = antt(&["report", "--allow-native-ext", "nat", f]);
    assert_eq!(
        trust_of(&report)["native_operations"],
        serde_json::json!(antt_native::nat::OPS)
    );
    // and in which kernel items' own checks it answered: operations for `sum` and `both`, only
    // literals for `suc-folds`
    let answers = trust_of(&report)["native_answers"].clone();
    // (an item is named as the kernel names it: under the fixture's module)
    let asked = |decl: &str| {
        (answers.as_array().expect("a list").iter())
            .find(|a| a["item"] == format!("accept.Arithmetic.{decl}"))
            .map(|a| (a["operations"].clone(), a["literals"].clone()))
    };
    let nat = serde_json::json!([antt_native::nat::SORT]);
    let op = |name: &str| format!("{}.{name}", antt_native::nat::MODULE_NAME);
    for (decl, ops) in [
        ("sum", vec![op("◌+◌")]),
        ("both", vec![op("◌%◌"), op("◌/◌")]),
        ("suc-folds", vec![]),
    ] {
        let want = Some((serde_json::json!(ops), nat.clone()));
        assert_eq!(asked(decl), want, "{decl}: {answers}");
    }
    // under the flag, a name of the module used without the import is told which import brings it
    let dir = std::env::temp_dir().join(format!("antt-native-flag-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    common::scratch_project(&dir);
    let bare = dir.join("Bare.antt");
    common::write(&bare, "abbrev x : ℕ\nx = 5\n").unwrap();
    let out = antt(&["check", "--allow-native-ext", "nat", bare.to_str().unwrap()]);
    let said = format!("{}{}", text(&out).0, text(&out).1);
    assert!(
        said.contains("add `from Prim.Native.Nat use ℕ` at the top of the file"),
        "{said}"
    );
    // a normal form that no limit serves says so
    let wide = "from Prim.Native.Nat use ℕ, ◌^◌\n\nx : ℕ\nx = 2 ^ (2 ^ 31)\n";
    common::write(&bare, wide).unwrap();
    let out = antt(&[
        "nf",
        "--allow-native-ext",
        "nat",
        bare.to_str().unwrap(),
        "x",
    ]);
    let said = text(&out).1;
    assert!(said.contains("one operation alone was charged"), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
    // the module is no file, so it is not among the modules that the report lists
    let doc: serde_json::Value = serde_json::from_slice(&report.stdout).expect("one JSON document");
    let modules = doc["modules"].as_array().expect("a list");
    assert!(
        (modules.iter()).all(|m| m["name"] != antt_native::nat::MODULE_NAME),
        "{doc}"
    );
}

/// `antt check`'s summary line for a surface file or a library shows a sign whenever `antt report`
/// would say `trust.clean: false` for an extension: which were enabled, and in how many admitted
/// kernel items' checks native code answered (the report's own count). Without the flag it says
/// nothing of them.
#[test]
fn the_summary_line_says_what_rests_on_native_code() {
    let summary = |status: i32, args: &[&str]| {
        let out = antt(args);
        assert_eq!(
            out.status.code(),
            Some(status),
            "{args:?}: {}",
            text(&out).1
        );
        text(&out).1
    };
    let file = |f: &str| fixtures().join(f).to_str().unwrap().to_owned();
    let none = "it answered in none of the checks by which this session admitted an item";

    let uses = file("native/accept/Arithmetic.antt");
    let report = antt(&["report", "--allow-native-ext", "nat", &uses]);
    let answers = trust_of(&report)["native_answers"].clone();
    let answered = answers.as_array().expect("a list").len();
    assert!(answered > 0);
    let said = summary(0, &["check", "--allow-native-ext", "nat", &uses]);
    let want = format!(
        "; native code enabled (nat: --allow-native-ext): it answered in the checks of {answered} \
         of the kernel item(s) this session admitted\n"
    );
    assert!(said.contains(&want), "{said}");

    let plain = file("surface/accept/core/Naturals.antt");
    let said = summary(0, &["check", "--allow-native-ext", "list,nat", &plain]);
    let want = format!("; native code enabled (nat, list: --allow-native-ext): {none}\n");
    assert!(said.contains(&want), "{said}");
    assert!(!summary(0, &["check", &plain]).contains("native code"));

    // nothing is admitted here, whatever native code was asked on the way to the refusal
    let wrong = file("native/reject/WrongSum.antt");
    let said = summary(1, &["check", "--allow-native-ext", "nat", &wrong]);
    assert!(
        said.contains("0 declaration(s) admitted, 1 rejected"),
        "{said}"
    );
    assert!(said.contains(none), "{said}");

    // a project: one line per library, each of its own items and of what it reaches, though one session holds both
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../lib/native");
    let project = project.to_str().unwrap();
    let said = summary(0, &["check", "--allow-native-ext", "nat", project]);
    let line = |library: &str| {
        let name = format!("library `{library}`");
        (said.lines().find(|l| l.contains(&name))).unwrap_or_else(|| panic!("{name}: {said}"))
    };
    assert!(line("std").contains(none), "{said}");
    assert!(
        line("native").contains("it answered in the checks of "),
        "{said}"
    );
}

/// On a library's line the count is of the items of the modules that are reported for it. `app` imports `base`'s root
/// module and nothing else of `base`. The root goes by the library's name alone, which every name in `base` begins with:
/// the item of `base.Sums` in whose check native code answered is still none of `app`'s.
#[test]
fn a_librarys_line_counts_no_native_answer_in_a_module_that_it_does_not_reach() {
    let dir = std::env::temp_dir().join(format!("antt-native-reach-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (file, text) in [
        (
            "antt-project.json",
            r#"{"name": "app", "src": "app", "mounts": {"base": "base"}}"#,
        ),
        ("base/antt-project.json", r#"{"name": "base", "src": "."}"#),
        (
            "base/Lib.antt",
            "pub mod Sums\n\nabbrev pub r : Type 1\nr = Type 0\n",
        ),
        (
            "base/Sums.antt",
            "from Prim.Native.Nat use ℕ as ℕᴺ, ◌+◌ as ◌+ᴺ◌\n\nabbrev sum : Id ℕᴺ (2 +ᴺ 3) 5\nsum = refl\n",
        ),
        (
            "app/Lib.antt",
            "from base use r\n\nabbrev pub a : Type 1\na = r\n",
        ),
    ] {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
        std::fs::write(path, text).expect("written");
    }
    let out = antt(&["check", "--allow-native-ext", "nat", dir.to_str().unwrap()]);
    let said = text(&out).1;
    assert_eq!(out.status.code(), Some(0), "{said}");
    let line = |library: &str| {
        let name = format!("library `{library}`");
        (said.lines().find(|l| l.contains(&name))).unwrap_or_else(|| panic!("{name}: {said}"))
    };
    let of_these = "of this library or of what it reaches";
    assert!(
        line("base").contains(&format!(
            "it answered in the checks of 1 kernel item(s) {of_these}"
        )),
        "{said}"
    );
    // (app's line counts one module of its dependencies, the root)
    assert!(
        line("app").contains("with 1 module(s) of its dependencies"),
        "{said}"
    );
    assert!(
        line("app").contains(&format!(
            "it answered in none of the checks by which this session admitted an item {of_these}"
        )),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A project on disk: library `p`, whose one module beside its root takes an answer of `nat`'s; `key` stands at the top of its
/// project file.
fn project_with(tag: &str, key: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("antt-native-key-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (file, text) in [
        ("antt-project.json", project_file_with(key)),
        ("src/Lib.antt", "pub mod Sums\n".to_string()),
        (
            "src/Sums.antt",
            "from Prim.Native.Nat use ℕ as ℕᴺ, ◌+◌ as ◌+ᴺ◌\n\nabbrev pub sum : Id ℕᴺ (2 +ᴺ 3) 5\nsum = refl\n"
                .to_string(),
        ),
    ] {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
        std::fs::write(path, text).expect("written");
    }
    dir
}

/// The text of [`project_with`]'s project file.
fn project_file_with(key: &str) -> String {
    format!(r#"{{"name":"p"{key}}}"#)
}

const NAT_KEY: &str = r#","native-extensions":["nat"]"#;

/// A program that embeds antt may have no flag `--allow-native-ext`, and its project may stand in no file. Under a resolver of the host's
/// own, the editor's note on native code names neither, for an extension of the host's set and for one that the project names; and
/// a host can have it say words of its own (`Surface::with_enablers`).
#[test]
fn a_hosts_user_is_told_who_enabled_native_code_in_words_that_fit_the_host() {
    use antt_elab::session::Enablers;
    use antt_ide::FrontEnd as _;
    let own = Enablers {
        project: "Host.toml".to_string(),
        host: "the host's build".to_string(),
    };
    for (tag, key, selected, by, said) in [
        (
            "host-set",
            "",
            "nat",
            None,
            "nat: by the program that runs antt",
        ),
        (
            "host-project",
            NAT_KEY,
            "",
            None,
            r#"nat: by the project's "native-extensions""#,
        ),
        (
            "host-set-own",
            "",
            "nat",
            Some(own.clone()),
            "nat: the host's build",
        ),
        ("host-project-own", NAT_KEY, "", Some(own), "nat: Host.toml"),
    ] {
        let dir = project_with(tag, key);
        let file = dir.join("src/Sums.antt");
        let source = std::fs::read_to_string(&file).unwrap();
        let messages = antt_terms::with_large_stack(move |stack| {
            let project = antt_elab::project::Project::read(&dir.join("antt-project.json"));
            let project = project.expect("a project");
            let registry = antt_terms::native::NativeRegistry::new(antt_native::ALL);
            let surface = antt_elab::ide::Surface::on_stack(stack)
                .with_natives(match selected {
                    "" => antt_terms::native::NativeSet::none_of(registry),
                    names => registry.select(names).expect("a set"),
                })
                .with_resolver(Box::new(move |_, _| {
                    let modules = antt_elab::session::ProjectModules::new(project.clone(), 0);
                    Ok(("p.Sums".to_string(), Box::new(modules)))
                }));
            let surface = match by {
                Some(by) => surface.with_enablers(by),
                None => surface,
            };
            let analysis = surface.analyze(file.to_str().unwrap(), &source);
            let of = |d: &antt_ide::Diagnostic| format!("{}: {}", d.kind, d.message);
            analysis.diagnostics().iter().map(of).collect::<Vec<_>>()
        });
        let want = format!(
            "NativeCode: native code enabled ({said}): what it computes is trusted, not checked"
        );
        assert_eq!(messages, [want], "{tag}");
    }
}

/// `"native-extensions": ["nat"]` in the project file enables the extension for every command on the project, with no
/// flag. What is printed says that native code answered, as under the flag, and what enabled it.
#[test]
fn the_project_files_key_enables_an_extension_and_the_run_says_so() {
    let dir = project_with("on", NAT_KEY);
    let (dir_arg, file) = (dir.to_str().unwrap(), dir.join("src/Sums.antt"));
    let file = file.to_str().unwrap();
    let by_file = r#"; native code enabled (nat: "native-extensions" in the project file): it answered in the checks of 1 "#;
    for args in [&["check", dir_arg][..], &["check", file][..]] {
        let out = antt(args);
        let said = text(&out).1;
        assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
        assert!(said.contains(by_file), "{args:?}: {said}");
    }
    // under the flag as well, the flag is named: it would have sufficed
    let said = text(&antt(&["check", "--allow-native-ext", "nat", file])).1;
    assert!(
        said.contains("; native code enabled (nat: --allow-native-ext): "),
        "{said}"
    );
    let said = text(&antt(&["check", "--allow-native-ext", "nat,list", file])).1;
    assert!(said.contains("(nat, list: --allow-native-ext)"), "{said}");
    // the report: not clean, and who enabled what
    let report = antt(&["report", file]);
    let trust = trust_of(&report);
    assert_eq!(trust["clean"], false, "{trust}");
    assert_eq!(
        trust["native_extensions"],
        serde_json::json!(["nat"]),
        "{trust}"
    );
    assert_eq!(
        trust["native_extensions_by_the_project_file"],
        serde_json::json!(["nat"]),
        "{trust}"
    );
    let trust = trust_of(&antt(&["report", "--allow-native-ext", "nat", file]));
    assert_eq!(
        trust["native_extensions_by_the_project_file"],
        serde_json::json!([]),
        "{trust}"
    );
    // nf's note; the commands of an editor
    let out = antt(&["type", file, "sum"]);
    assert_eq!(out.status.code(), Some(0), "{:?}", text(&out));
    assert!(
        text(&out)
            .1
            .contains("1 native extension(s) enabled (--allow-native-ext, or the project file)"),
        "{:?}",
        text(&out)
    );
    // the commands of an editor print no summary: a note says what no flag shows, and under the flag nothing is added
    let note =
        r#"Sums.antt: note: native code enabled (nat: "native-extensions" in the project file)"#;
    let at = format!("{file}:3:12");
    for args in [
        &["tokens", file][..],
        &["info", file][..],
        &["info", &at][..],
    ] {
        let out = antt(args);
        let (stdout, stderr) = text(&out);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {stdout}{stderr}");
        assert_eq!(stderr.matches(note).count(), 1, "{args:?}: {stderr}");
        assert!(!stdout.contains("has not enabled"), "{args:?}: {stdout}");
        let flagged = [&[args[0], "--allow-native-ext", "nat"][..], &args[1..]].concat();
        assert!(
            !text(&antt(&flagged)).1.contains("native code enabled"),
            "{flagged:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
    // each extension by what enabled it
    let dir = project_with("both", r#","native-extensions":["nat","list"]"#);
    let said = text(&antt(&[
        "check",
        "--allow-native-ext",
        "nat",
        dir.to_str().unwrap(),
    ]))
    .1;
    assert!(
        said.contains(
            r#"(list: "native-extensions" in the project file; nat: --allow-native-ext)"#
        ),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The printer computes a type's head as the kernel does, through a native literal too: `F 0` is the case of `zero`, and `F 2` that of `suc`, at `1`. So a record
/// literal that is held against such a type has its implicit binder in braces, and the print reads back. Of the two records one binds `A` implicitly and one explicitly, under
/// one field's name: a wrong case would show a brace that antt refuses. A literal is opened only where each field of its constructor is again a literal of the same extension:
/// the empty string is, and `"a"`, whose first field is a character, is not, so there the print stays plain, and is not pasted.
#[test]
fn a_type_that_is_computed_from_a_native_literal_tells_a_literals_record() {
    let dir = project_with(
        "a-types-head",
        r#","native-extensions":["nat","char","string"]"#,
    );
    let file = dir.join("src/Sums.antt");
    const ABOVE: &str = "from Prim.Native.Nat use ℕ, zero, suc\nfrom Prim.Native.String use String, [], ◌∷◌\n\n\
        record R1 : Type 1 where\n  k : {A : Type 0} → A → A\n\nrecord R2 : Type 1 where\n  k : (A : Type 0) → A → A\n\n\
        abbrev Same : {A : Type 1} → A → Type 1\nSame {A = A} a = A\n\n\
        abbrev F : ℕ → Type 1\nF zero = R1\nF (suc zero) = R2\nF (suc (suc n)) = R1\n\n\
        abbrev Fs : String → Type 1\nFs [] = R1\nFs (c ∷ s) = R1\n\n";
    for (at, record, written, shown) in [
        ("F 0", "R1", "λ a. a", "λ {A} a. a"),
        ("F 1", "R2", "λ A a. a", "λ A a. a"),
        ("F 2", "R1", "λ a. a", "λ {A} a. a"),
        ("Fs \"\"", "R1", "λ a. a", "λ {A} a. a"),
        ("Fs \"a\"", "R1", "λ a. a", "λ A a. a"),
    ] {
        let t = |name: &str, ty: &str| format!("abbrev {name} : {ty}\n{name} u = zero\n");
        let ty =
            format!("Same {{A = {record}}} (let x : {at} = record {{ k = {written} }} in x) → ℕ");
        std::fs::write(&file, format!("{ABOVE}{}", t("t", &ty))).expect("written");
        let out = antt(&["type", file.to_str().unwrap(), "t"]);
        let printed = text(&out).0;
        assert_eq!(out.status.code(), Some(0), "{:?}", text(&out));
        assert!(
            printed.contains(&format!("let x : {at} = record {{k = {shown}}} in x")),
            "{printed}"
        );
        // (pasted as a signature, the print is admitted)
        if at != "Fs \"a\"" {
            let pasted = format!("{ABOVE}{}", t("again", printed.trim()));
            std::fs::write(&file, pasted).expect("written");
            let out = antt(&["check", "--no-cache", file.to_str().unwrap()]);
            assert_eq!(out.status.code(), Some(0), "{printed}: {:?}", text(&out));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A native extension's module is named by its whole path, with no `use` line. antt prints its items so where the file has
/// no shorter name for them, and what it prints is read back. The run and the report say that native code is enabled, as with a
/// `use` line. Where the extension is not enabled the path is refused: with no cache, and over the cache that the run with the key left.
/// `Prim.Axiom` is not named so.
#[test]
fn a_native_module_is_named_by_its_path_with_no_use_line() {
    let dir = project_with("by-a-path", NAT_KEY);
    let file = dir.join("src/Sums.antt");
    // (a module above it, which names nothing of the extension)
    std::fs::write(dir.join("src/Lib.antt"), "pub mod Sums\npub mod Over\n").expect("written");
    std::fs::write(
        dir.join("src/Over.antt"),
        "from p.Sums use sum\n\nabbrev pub again : Id _ sum sum\nagain = refl\n",
    )
    .expect("written");
    let write = |body: &str| {
        let text = format!(
            "abbrev pub sum : Id Prim.Native.Nat.ℕ (Prim.Native.Nat.◌+◌ 2 3) 5\nsum = {body}\n"
        );
        std::fs::write(&file, text).expect("written");
    };
    let key = |key: &str| {
        std::fs::write(dir.join("antt-project.json"), project_file_with(key)).expect("written")
    };
    let cache = dir.join("cache");
    let check = |args: &[&str]| {
        Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", &cache)
            .args(args)
            .arg(&dir)
            .output()
            .expect("antt runs")
    };
    write("refl");
    for _ in 0..2 {
        let out = check(&["check"]);
        assert_eq!(out.status.code(), Some(0), "{:?}", text(&out));
        assert!(
            text(&out).1.contains("native code enabled (nat:"),
            "{:?}",
            text(&out)
        );
    }
    let trust = trust_of(&antt(&["report", file.to_str().unwrap()]));
    assert_eq!(trust["clean"], false, "{trust}");
    assert_eq!(
        trust["native_extensions"],
        serde_json::json!(["nat"]),
        "{trust}"
    );
    // not enabled: the kept file is not taken, and the text is refused, in the words that a `use` line gets
    key("");
    for args in [&["check"][..], &["check", "--no-cache"]] {
        let out = check(args);
        let said = format!("{}{}", text(&out).0, text(&out).1);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {said}");
        assert!(
            said.contains("--allow-native-ext") && said.contains("native-extensions"),
            "{args:?}: {said}"
        );
    }
    key(NAT_KEY);
    // the path that a goal's line shows, and the same written out
    write("?h");
    let out = antt(&["check", "--allow-holes", file.to_str().unwrap()]);
    let said = format!("{}{}", text(&out).0, text(&out).1);
    let shown = "Id Prim.Native.Nat.ℕ (Prim.Native.Nat.◌+◌ 2 3) 5";
    assert!(said.contains("from Prim.Native.Nat use ℕ, ◌+◌"), "{said}");
    write(&format!("let h : {shown} = refl in h"));
    assert_eq!(check(&["check"]).status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

/// No run without the extension takes a checked file that leans on it, however the text names the module. The loader looks for such paths by
/// characters, before anything is parsed, and the reader of names goes down one only if the loader has told of its module. So where the
/// loader's look misses a path, the path is refused, with the key too. If the reader did not ask,
/// each of these texts that the look misses would leave a file with no `natives` line,
/// and a run without the key would take that file. (The look reads a path with an
/// escape in it too.)
#[test]
fn no_run_without_the_extension_takes_a_file_that_leans_on_it() {
    const K: &str = "pub k : Prim.Native.Nat.ℕ\nk = Prim.Native.Nat.◌+◌ 2 3\n";
    let item = [("A", "abbrev pub x : Type 0\nx = Unit\n")];
    let data = [("A", "pub data Prim : Type 0 where\n  c : Prim\n")];
    let keyword = [("A", "abbrev pub «data» : Type 0 → Type 0\n«data» x = x\n")];
    let deep = [
        ("A", "pub mod Prim\n"),
        ("A/Prim", "pub mod Native\n"),
        ("A/Prim/Native", "pub mod Nat\n"),
        (
            "A/Prim/Native/Nat",
            "abbrev pub zero : Type 0\nzero = Unit\n",
        ),
    ];
    // (what it is, the other modules, the text, and whether it is read where the extension is enabled)
    type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], String, bool);
    let cases: [Case<'_>; 11] = [
        ("a plain path", &[], K.to_string(), true),
        ("beside use Prim", &[], format!("use Prim\n\n{K}"), true),
        ("beside a group line for the module", &[], format!("from Prim.Native.Nat use zero\n\n{K}"), true),
        ("an item brought as Prim", &item, format!("from p.A use x as Prim\n\n{K}"), false),
        ("a data type Prim brought", &data, format!("from p.A use Prim\n\n{K}"), false),
        ("an item of Prim brought as Prim", &[], format!("from Prim use Unit as Prim\n\n{K}"), false),
        ("the last segment escaped", &[], K.replace("Native.Nat", "Native.«Nat»"), true),
        ("the middle segment escaped", &[], K.replace("Native.Nat", "«Native».Nat"), true),
        ("the first segment escaped", &[], K.replace("Prim.Native", "«Prim».Native"), true),
        (
            "after a name that ends in the word data",
            &keyword,
            "use p.A\n\npub k : Type 0\nk = A.data Prim.Native.Nat.ℕ\n".to_string(),
            true,
        ),
        (
            "a spelling that stands in the header too",
            &deep,
            "from p.A use Prim.Native.Nat.zero as z\n\nabbrev pub k : Id _ Prim.Native.Nat.zero Prim.Native.Nat.zero\nk = refl\n".to_string(),
            true,
        ),
    ];
    for (n, (what, others, text_of_d, read)) in cases.iter().enumerate() {
        let dir =
            std::env::temp_dir().join(format!("antt-native-leans-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let write = |file: &str, text: &str| {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
            std::fs::write(path, text).expect("written");
        };
        let tops = others.iter().filter(|(name, _)| !name.contains('/'));
        let lib: String = (tops.map(|(name, _)| format!("pub mod {name}\n"))).collect();
        write("src/Lib.antt", &format!("{lib}pub mod D\npub mod E\n"));
        for (name, text) in others.iter() {
            write(&format!("src/{name}.antt"), text);
        }
        write("src/D.antt", text_of_d);
        write(
            "src/E.antt",
            "from p.D use k\n\nabbrev pub e : Id _ k k\ne = refl\n",
        );
        let cache = dir.join("cache");
        let check = |args: &[&str]| {
            let out = Command::new(common::antt_program())
                .env("ANTT_CACHE_DIR", &cache)
                .args(args)
                .current_dir(&dir)
                .output()
                .expect("antt runs");
            (
                out.status.code(),
                format!("{}{}", text(&out).0, text(&out).1),
            )
        };
        write("antt-project.json", &project_file_with(NAT_KEY));
        let wanted = if *read { Some(0) } else { Some(1) };
        let (cold, said) = check(&["check", "."]);
        assert_eq!(cold, wanted, "{what}, with the key: {said}");
        let (warm, said) = check(&["check", "."]);
        assert_eq!(warm, wanted, "{what}, with the key, over the cache: {said}");
        // (the closing line tells of a file that was taken from the cache and leans on an extension)
        assert_eq!(
            said.contains("taken from the cache import an extension's module"),
            *read,
            "{what}: {said}"
        );
        write("antt-project.json", &project_file_with(""));
        for args in [
            &["check", "."][..],
            &["check", "-j", "2", "."],
            &["check", "src/E.antt"],
            &["report", "src/E.antt"],
            &["check", "--no-cache", "."],
        ] {
            let (code, said) = check(args);
            assert_eq!(code, Some(1), "{what}, without the key, {args:?}: {said}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Without key or flag the extension's module is refused, and the refusal names both remedies.
#[test]
fn without_key_or_flag_the_refusal_names_both() {
    let dir = project_with("off", "");
    let out = antt(&["check", dir.to_str().unwrap()]);
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(1), "{stdout}{stderr}");
    let flag = "pass `--allow-native-ext nat` to an `antt` command";
    let key = r#""native-extensions": ["nat"]"#;
    assert!(
        stdout.contains(&format!(
            "which this run has not enabled; to enable it, add {key} at the top level of "
        )) && stdout.contains(&format!("antt-project.json, or {flag}")),
        "{stdout}{stderr}"
    );
    // (an editor's command is told the same among the file's diagnostics, and no note says that native code is enabled)
    let at = format!("{}:1:1", dir.join("src/Sums.antt").display());
    let (stdout, stderr) = text(&antt(&["info", "--json", &at]));
    assert!(
        stdout.contains("which this run has not enabled"),
        "{stdout}{stderr}"
    );
    assert!(!stderr.contains("native code enabled"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
    // (and in a session over no project)
    let said = |src: &'static str| {
        antt_terms::with_large_stack(move |stack| {
            let registry = antt_terms::native::NativeRegistry::new(antt_native::ALL);
            let opts = antt_elab::session::CheckOptions {
                natives: antt_terms::native::NativeSet::none_of(registry),
                ..antt_elab::session::CheckOptions::on(stack)
            };
            let checked = antt_elab::session::check_file_with(src, opts);
            let errors =
                (checked.stopped.iter()).chain(checked.decls.iter().flat_map(|d| &d.errors));
            errors.map(|e| e.render(src)).collect::<Vec<_>>().join("\n")
        })
    };
    let nat = said("from Prim.Native.Nat use ℕ\n");
    assert!(
        nat.contains(&format!(
            "which this run has not enabled; to enable it, {flag}, or check this file inside a project whose antt-project.json has {key} at its top level"
        )),
        "{nat}"
    );
    // (with the extensions that it requires)
    let string = said("from Prim.Native.String use String\n");
    assert!(
        string.contains("`--allow-native-ext nat,char,string`")
            && string.contains(r#"["nat", "char", "string"]"#),
        "{string}"
    );
}

/// A list that cannot be had is a usage error, said once, and nothing is checked.
#[test]
fn a_key_that_cannot_be_had_is_a_usage_error() {
    for (key, why) in [
        (
            r#","native-extensions":["int"]"#,
            r#""native-extensions" names "int", and there is no native extension of that name; the available ones are nat, list"#,
        ),
        (
            r#","native-extensions":["list"]"#,
            r#""native-extensions" names "list", which requires "nat"; name it too"#,
        ),
        (
            r#","native-extensions":["nat","nat"]"#,
            r#""native-extensions" names "nat" twice"#,
        ),
    ] {
        let dir = project_with("bad", key);
        let file = dir.join("src/Sums.antt");
        for args in [
            &["check", dir.to_str().unwrap()][..],
            &["check", file.to_str().unwrap()][..],
            &["report", file.to_str().unwrap()][..],
            &["type", file.to_str().unwrap(), "sum"][..],
            &["tokens", file.to_str().unwrap()][..],
            &["info", file.to_str().unwrap()][..],
        ] {
            let out = antt(args);
            let (stdout, stderr) = text(&out);
            assert_eq!(
                out.status.code(),
                Some(2),
                "{key} {args:?}: {stdout}{stderr}"
            );
            assert_eq!(
                stderr.matches(why).count(),
                1,
                "{key} {args:?}: {stdout}{stderr}"
            );
            assert!(
                !stderr.contains("declaration(s) admitted"),
                "{key} {args:?}: {stderr}"
            );
        }
        // (a core file is no module of the project: the list is not asked for it)
        let core = dir.join("src/Plain.core.antt");
        std::fs::write(&core, "").expect("written");
        let out = antt(&["check", core.to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(0), "{key}: {:?}", text(&out));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A key of another form than a list of names makes the project file unreadable, which every command reports in its own
/// way, with exit 2.
#[test]
fn a_key_of_another_form_makes_the_project_file_unreadable() {
    let dir = project_with("form", r#","native-extensions":"nat""#);
    let file = dir.join("src/Sums.antt");
    for args in [
        &["check", dir.to_str().unwrap()][..],
        &["check", file.to_str().unwrap()][..],
    ] {
        let out = antt(args);
        let (stdout, stderr) = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {stdout}{stderr}");
        assert!(
            format!("{stdout}{stderr}")
                .contains(r#"expected "native-extensions": [ extension names … ]"#),
            "{args:?}: {stdout}{stderr}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The key is the checked project's own. `app` lists the library `p`, whose own project file names `nat`, and names nothing
/// itself: `p`'s module is refused in `app`'s check, and accepted once `app`'s file names the extension too.
#[test]
fn a_dependencys_key_is_not_inherited() {
    let dep = project_with("dep", NAT_KEY);
    let app = dep.join("app");
    let write = |key: &str| {
        std::fs::create_dir_all(app.join("src")).expect("folders");
        let file = format!(r#"{{"name":"app","mounts":{{"p":".."}}{key}}}"#);
        std::fs::write(app.join("antt-project.json"), file).expect("written");
        let text = "use p.Sums\n\nabbrev pub a : Type 1\na = Type 0\n";
        std::fs::write(app.join("src/Lib.antt"), text).expect("written");
    };
    write("");
    let out = antt(&["check", app.to_str().unwrap()]);
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(1), "{stdout}{stderr}");
    assert!(
        stdout.contains("which this run has not enabled"),
        "{stdout}{stderr}"
    );
    write(NAT_KEY);
    let out = antt(&["check", app.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{:?}", text(&out));
    let _ = std::fs::remove_dir_all(&dep);
}

/// The language server takes no flag. A document of a project whose file names the extension is analyzed with it; one
/// of a project that does not is told both remedies.
#[test]
fn the_language_server_goes_by_the_project_file() {
    use std::io::Write;
    // (what the one document's diagnostics hold: that native code is enabled and by what, and nothing else; the refusal of the
    // import; the list that cannot be had)
    for (key, said_of_it) in [
        (
            NAT_KEY,
            r#""message":"native code enabled (nat: \"native-extensions\" in the project file): what it computes is trusted, not checked""#,
        ),
        ("", "--allow-native-ext nat"),
        (
            r#","native-extensions":["int"]"#,
            "there is no native extension of that name",
        ),
    ] {
        let dir = project_with("lsp", key);
        let file = dir.join("src/Sums.antt");
        let uri = common::file_uri(&file);
        let source = serde_json::to_string(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let messages = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#
                .to_string(),
            r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#.to_string(),
            format!(
                r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"antt","version":1,"text":{source}}}}}}}"#
            ),
            r#"{"jsonrpc":"2.0","id":2,"method":"shutdown"}"#.to_string(),
            r#"{"jsonrpc":"2.0","method":"exit"}"#.to_string(),
        ];
        let input: String = (messages.iter())
            .map(|m| format!("Content-Length: {}\r\n\r\n{m}", m.len()))
            .collect();
        let mut server = Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", dir.join("cache"))
            .arg("lsp")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("antt lsp starts");
        (server.stdin.take().expect("stdin"))
            .write_all(input.as_bytes())
            .expect("written");
        let out = server.wait_with_output().expect("antt lsp ends");
        let (said, err) = text(&out);
        assert_eq!(out.status.code(), Some(0), "{said}{err}");
        assert!(
            said.contains("textDocument/publishDiagnostics"),
            "{said}{err}"
        );
        assert!(said.contains(said_of_it), "{key}: {said}{err}");
        // (it is information, severity 3, and the only diagnostic of a document that is accepted; where no extension is
        // enabled it is not said)
        let enabled = said.matches("native code enabled").count();
        assert_eq!(enabled, usize::from(key == NAT_KEY), "{key}: {said}{err}");
        if key == NAT_KEY {
            assert!(said.contains(r#""severity":3"#), "{said}");
            assert_eq!(said.matches(r#""severity""#).count(), 1, "{said}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// An open document is told when its project file has changed since it was analyzed, and its next save goes by the
/// new words. Run in this process, on the server and the front end that `antt lsp` puts together, so that the file
/// is rewritten between two answers.
#[test]
fn an_open_document_is_told_that_its_project_file_has_changed() {
    use serde_json::{Value, json};
    let dir = project_with("lsp-open", "");
    let (project, file) = (dir.join("antt-project.json"), dir.join("src/Sums.antt"));
    let uri = common::file_uri(&file);
    let source = std::fs::read_to_string(&file).unwrap();
    let hover = json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/hover", "params": {
        "textDocument": {"uri": uri}, "position": {"line": 0, "character": 0}}});
    let save = json!({"jsonrpc": "2.0", "method": "textDocument/didSave", "params": {
        "textDocument": {"uri": uri}}});
    // the messages of the diagnostics that `out` publishes, each behind its code
    let published = |out: &[Value]| -> Vec<String> {
        (out.iter()
            .filter_map(|m| m["params"]["diagnostics"].as_array())
            .flatten())
        .map(|d| {
            format!(
                "{}: {}",
                d["code"].as_str().unwrap(),
                d["message"].as_str().unwrap()
            )
        })
        .collect()
    };
    antt_terms::with_large_stack(move |stack| {
        let registry = antt_terms::native::NativeRegistry::new(antt_native::ALL);
        let surface = antt_elab::ide::Surface::on_stack(stack)
            .with_natives(antt_terms::native::NativeSet::none_of(registry));
        let front_ends: [&dyn antt_ide::FrontEnd; 1] = [&surface];
        let mut server =
            antt_lsp::Server::new(&front_ends).looking_every(std::time::Duration::ZERO);
        server.handle(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}));
        let opened = published(&server.handle(
            json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
                "uri": uri, "languageId": "antt", "version": 1, "text": source}}}),
        ));
        let says = |said: &[String], what: &str| said.iter().any(|d| d.contains(what));
        assert!(says(&opened, "--allow-native-ext nat"), "{opened:?}");
        assert_eq!(server.handle(hover.clone()).len(), 1, "nothing has changed");
        // each text of the project file in turn, with how the note names the file, and what the document's
        // diagnostics say once it is saved
        let at = format!("the project file (now {}), or one", project.display());
        for (text, named, then) in [
            (
                project_file_with(NAT_KEY),
                &*at,
                "NativeCode: native code enabled (nat: ",
            ),
            (
                project_file_with(r#","native-extensions":["int"]"#),
                &*at,
                "there is no native extension of that name",
            ),
            (
                project_file_with(NAT_KEY),
                &*at,
                "NativeCode: native code enabled (nat: ",
            ),
            ("{".to_string(), &*at, "not valid JSON"),
            (
                "{}".to_string(),
                "the project file has changed",
                "expected one library",
            ),
        ] {
            let before = published(&server.handle(save.clone()));
            std::fs::write(&project, &text).unwrap();
            let told = published(&server.handle(hover.clone()));
            let (note, kept) = told.split_last().expect("diagnostics are published");
            assert!(
                note.starts_with(&format!("ProjectChanged: {named}")),
                "{text}: {told:?}"
            );
            assert_eq!(kept, before, "{text}: what was shown is still shown");
            let saved = published(&server.handle(save.clone()));
            assert!(says(&saved, then), "{text}: {saved:?}");
            assert!(!says(&saved, "ProjectChanged"), "{text}: {saved:?}");
        }
        // an edit is analyzed when it arrives. The save that follows it analyzes the text again only if a file has
        // changed since, and the project file is such a file
        let mut edit_then_save = |version: u32, key: &str| {
            let text = format!("{source}-- {version}\n");
            server.handle(json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
                "textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]}}));
            std::fs::write(&project, project_file_with(key)).unwrap();
            published(&server.handle(save.clone()))
        };
        std::fs::write(&project, project_file_with(NAT_KEY)).unwrap();
        assert_eq!(
            edit_then_save(2, NAT_KEY),
            Vec::<String>::new(),
            "the same key"
        );
        let without = edit_then_save(3, "");
        assert!(says(&without, "--allow-native-ext nat"), "{without:?}");
    });
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn malformed_lists_are_usage_errors_that_say_why() {
    let surface = fixtures().join("surface/accept/core/Naturals.antt");
    let f = surface.to_str().unwrap();
    for (args, expect) in [
        (
            vec!["check", "--allow-native-ext", "nat,int", f],
            r#"no native extension is named "int"; the available ones are nat, list"#,
        ),
        (
            vec!["check", "--allow-native-ext", "list", f],
            r#""list" requires "nat"; name it too (nat,list)"#,
        ),
        (
            vec!["check", "--allow-native-ext", "string", f],
            "name it too (nat,char,string)",
        ),
        (
            vec!["check", "--allow-native-ext", "nat,nat", f],
            r#""nat" is named twice"#,
        ),
        (
            vec!["check", "--allow-native-ext", "nat,", f],
            "has an empty one",
        ),
        (
            vec!["check", f, "--allow-native-ext"],
            "takes a comma-separated list of extension names (nat, list, char, string)",
        ),
        (
            // a forgotten list is not read from the next switch
            vec!["check", "--allow-native-ext", "--allow-holes", f],
            "takes a comma-separated list of extension names (nat, list, char, string)",
        ),
        (
            // report takes its flags anywhere too
            vec![
                "report",
                "--allow-native-ext",
                "nope",
                "--step-limit",
                "5",
                f,
            ],
            r#"no native extension is named "nope""#,
        ),
        (
            vec![
                "check",
                "--allow-native-ext",
                "nat",
                "--allow-native-ext",
                "list",
                f,
            ],
            "given twice",
        ),
        (
            vec!["report", "--allow-native-ext", "tsil", f],
            r#"no native extension is named "tsil""#,
        ),
    ] {
        let out = antt(&args);
        let (_, stderr) = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {stderr}");
        assert!(stderr.contains(expect), "{args:?}: {stderr}");
    }
}

/// `antt info` and `antt tokens` take the flag: under it a file that imports `nat`'s module is analyzed as
/// `antt check` checks it, and without it the import is refused there as it is by `antt check`.
#[test]
fn info_and_tokens_take_the_flag() {
    let file = fixtures().join("native/accept/Arithmetic.antt");
    let file = file.to_str().expect("a path in UTF-8");
    let src = std::fs::read_to_string(file).expect("the fixture");
    // the first declaration's name: behind its marks, on the first line that is neither a comment, a `use` line nor blank
    let (line, text_of_it) = (src.lines().enumerate())
        .find(|(_, l)| {
            !l.is_empty()
                && !l.starts_with("--")
                && !l.starts_with("use ")
                && !l.starts_with("from ")
        })
        .expect("a declaration");
    let marks = ["unfoldable ", "abbrev ", "pub "];
    let name = (marks.iter()).fold(text_of_it, |l, mark| l.strip_prefix(mark).unwrap_or(l));
    let column = text_of_it.len() - name.len() + 1;
    let at = format!("{file}:{}:{column}", line + 1);
    let with = antt(&["info", "--allow-native-ext", "nat", &at]);
    let (out, err) = text(&with);
    assert!(with.status.success(), "{out}{err}");
    assert!(
        out.contains("type:") && !out.contains("--allow-native-ext"),
        "{out}{err}"
    );
    let without = antt(&["info", &at]);
    let (out, err) = text(&without);
    assert!(
        format!("{out}{err}").contains("--allow-native-ext nat"),
        "the refusal names the flag: {out}{err}"
    );
    let with = antt(&["tokens", "--allow-native-ext", "nat", file]);
    let (out, err) = text(&with);
    assert!(with.status.success(), "{err}");
    let doc: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    // (nothing is wrong with the file: its one diagnostic is the information that native code is enabled, and by what)
    let diagnostics = doc["diagnostics"].as_array().expect("a list");
    assert_eq!(diagnostics.len(), 1, "{}", doc["diagnostics"]);
    assert_eq!(
        (
            &diagnostics[0]["kind"],
            &diagnostics[0]["severity"],
            &diagnostics[0]["message"]
        ),
        (
            &serde_json::json!("NativeCode"),
            &serde_json::json!("information"),
            &serde_json::json!(
                "native code enabled (nat: --allow-native-ext): what it computes is trusted, not checked"
            )
        ),
        "{}",
        doc["diagnostics"]
    );
    // a name of the extension's module, whose text is compiled in, is placed in that text, under the module's name
    let module = include_str!("../../antt-native/modules/Nat.antt");
    let nat = (doc["tokens"].as_array().expect("a list").iter())
        .rfind(|t| t["token"]["text"] == "ℕᴺ" && t["token"]["kind"] == "data-type")
        .expect("the file names ℕ, as ℕᴺ");
    let there = &nat["definitions"][0];
    assert_eq!(there["file"], "prelude:Prim.Native.Nat", "{nat}");
    let line = there["line"].as_u64().expect("a line") as usize;
    let declared = module.lines().nth(line - 1).expect("a line of the text");
    assert!(declared.contains("data ℕ"), "{declared}");
    // what the file's blanks were filled with is asked under the flag too
    let fillings = antt(&["info", "--allow-native-ext", "nat", file]);
    assert!(fillings.status.success(), "{:?}", text(&fillings));
    // an unknown name is the usage error that the other commands give
    let unknown = antt(&["info", "--allow-native-ext", "nope", &at]);
    assert_eq!(unknown.status.code(), Some(2), "{:?}", text(&unknown));
}

/// `simp` does not take a numeral of `nat` apart. It names an
/// equation that this kept out: in its refusal if it applied nothing, otherwise in the note on the equations that it never applied.
#[test]
fn simp_names_an_equation_that_a_numeral_kept_out() {
    let said = "`simp` did not apply `e` at a part where a numeral stands in the place of a constructor in `e`: it does not read a \
                numeral as a constructor applied to a smaller numeral (`5` as `suc 4`), since rewriting again and again would take \
                every numeral apart. `rw (e)` does read it so; or list an equation about that numeral";
    let declaration = |file: &str, name: &str| {
        let file = fixtures().join(file);
        let out = antt(&[
            "report",
            "--allow-native-ext",
            "nat",
            file.to_str().expect("a path in UTF-8"),
        ]);
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("a report");
        let declarations = report["declarations"].as_array().expect("a list").clone();
        (declarations.into_iter())
            .find(|d| d["name"] == name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let notes = |name: &str| -> Vec<String> {
        let d = declaration("native/accept/RewritingBesideNumerals.antt", name);
        assert_eq!(d["status"], "admitted", "{d}");
        (d["notes"].as_array().expect("a list").iter())
            .map(|n| n["message"].as_str().expect("a message").to_string())
            .collect()
    };
    let refused = declaration("native/reject/SimpDoesNotPeelANumeral.antt", "by-simp");
    let message = refused["errors"][0]["message"].as_str().expect("a message");
    assert!(message.contains(said), "{message}");
    let first = "use `rw (e)`, or list an equation about the numeral; write the argument";
    assert!(message.contains(first), "{message}");

    let told = notes("a-numeral-is-told");
    let whole = format!("`simp` made 1 round(s) on the goal and never applied `e`. {said}");
    assert!(told.contains(&whole), "{told:?}");
    // (`e` met the numeral here too, but it was applied elsewhere in the goal)
    let untold = notes("an-equation-that-was-applied-is-not-told");
    let whole = "`simp` made 1 round(s) on the goal and never applied `d`".to_string();
    assert!(untold.contains(&whole), "{untold:?}");
}

/// A stuck call of a native operation does not end the search for what a refusal waits on (spec §4.14, "What a refusal asked for"). No
/// module but its own may unfold `compare`, and it computes once its arguments are numerals: so the refusal asks for what keeps them from
/// being numerals, under a constructor and under another operation too, one definition for each trial run. That holds for a comparison
/// that failed and for a type that is wanted in head form. Where nothing keeps them but a variable, it asks for the operation, as before.
#[test]
fn the_unfolding_help_passes_over_a_native_operation() {
    let dir = std::env::temp_dir().join(format!("antt-native-help-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    common::scratch_project(&dir);
    let file = dir.join("Stuck.antt");
    common::write(
        &file,
        "from Prim.Native.Nat use ℕ, suc, ◌+◌, compare, Ordering\n\n\
         two' : ℕ\ntwo' = 2\n\nthree' : ℕ\nthree' = 3\n\n\
         abbrev Pick : Ordering → Type 0\nPick Ordering.lt = ℕ\nPick Ordering.eq = ℕ × ℕ\nPick Ordering.gt = ℕ\n\n\
         same : Id Ordering (compare (suc (two' + 1)) (three' + 1)) Ordering.eq\nsame = refl\n\n\
         pair : Pick (compare two' 2)\npair = (1 , 1)\n\n\
         free : (n : ℕ) → Id Ordering (compare n 3) Ordering.eq\nfree n = refl\n",
    )
    .unwrap();
    let out = antt(&[
        "report",
        "--no-cache",
        "--allow-native-ext",
        "nat",
        file.to_str().expect("a path in UTF-8"),
    ]);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("a report");
    let help = |name: &str| {
        let declarations = report["declarations"].as_array().expect("a list");
        let d = (declarations.iter().find(|d| d["name"] == name))
            .unwrap_or_else(|| panic!("no {name}"));
        assert_eq!(d["status"], "rejected", "{d}");
        d["unfolding_help"].clone()
    };
    for (name, runs, line) in [
        ("same", 2, "unfolding two' three'"),
        ("pair", 1, "unfolding two'"),
    ] {
        let h = help(name);
        assert_eq!(
            (&h["outcome"], &h["runs"], &h["line"]),
            (&"admitted".into(), &runs.into(), &line.into()),
            "{name}: {h}"
        );
    }
    let h = help("free");
    assert_eq!(
        (&h["outcome"], &h["runs"], &h["line"]),
        (
            &"may-not-unfold".into(),
            &0.into(),
            &serde_json::Value::Null
        ),
        "{h}"
    );
    assert_eq!(h["shut"][0]["definition"], "Prim.Native.Nat.compare", "{h}");
    // (and nobody is told to mark it `unfoldable`)
    let said = text(&out).0;
    assert!(
        said.contains(
            "what stands between them may be `compare` (`Prim.Native.Nat.compare`). Then: a native operation computes only at literals. Rewrite by its laws: the modules below `Prim.Native.Nat` state the clauses of the operations (`use Prim.Native.Nat.compare`, then `compare.suc-suc`; likewise `div` and `mod`; `bit_and-bitwise`, `shift_right-div` and their kin stand in `Prim.Native.Nat` itself)"
        ) && !said.contains("Mark it so")
            // (the rule set has no clause of `compare`)
            && !said.contains("unary_clauses"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where a refusal waits on native operations alone, the note under it says what to do, and the refusal's own hint is taken out of its words. The report says so as data: the
/// error's `matter` still holds the hint's clause, and an entry of `added` takes it back, with the reason.
#[test]
fn a_hint_that_the_note_makes_needless_is_taken_back_as_data() {
    let dir = std::env::temp_dir().join(format!("antt-native-taken-back-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    common::scratch_project(&dir);
    let file = dir.join("Sums.antt");
    common::write(
        &file,
        "from Prim.Native.Nat use ℕ, ◌+◌\n\ndata P : ℕ → Type 0 where\n  mk : (n : ℕ) → P n\n\n\
         q : (a : ℕ) → P (a + 2)\nq a = mk (a + 2)\n\nbad : (a : ℕ) → P (2 + a)\nbad a = q a\n",
    )
    .unwrap();
    let out = antt(&[
        "report",
        "--no-cache",
        "--allow-native-ext",
        "nat",
        file.to_str().expect("a path in UTF-8"),
    ]);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("a report");
    let declarations = report["declarations"].as_array().expect("a list");
    let bad = (declarations.iter().find(|d| d["name"] == "bad")).expect("declared");
    let matter = &bad["errors"][0]["matter"];
    assert_eq!(matter["code"], "type-of-a-term", "{bad}");
    let forms = |list: &serde_json::Value| -> Vec<String> {
        (list.as_array().into_iter().flatten())
            .map(|entry| entry["form"].as_str().unwrap_or_default().to_string())
            .collect()
    };
    assert!(
        forms(&matter["reason"]).contains(&"do-not-unfold".to_string()),
        "{matter}"
    );
    let taken_back = (matter["added"].as_array().into_iter().flatten())
        .find(|entry| entry["form"] == "hints-on-unfolding-dropped")
        .unwrap_or_else(|| panic!("{matter}"));
    assert_eq!(
        taken_back["why"]["form"], "the-note-says-what-to-do",
        "{matter}"
    );
    let message = bad["errors"][0]["message"].as_str().expect("words");
    assert!(!message.contains("computes only at literals"), "{message}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The advice on a native operation that does not unfold stands only where it can bear on the refusal, and once.
/// Two sides that compute to different closed values differ for good: `2 + 3` is not `6`, whatever is rewritten, so nothing is advised. Two sides in
/// which an operation is still stuck may be equal by its laws, or not, and antt cannot tell: the note says that first, and then what to do. At a fact about numbers the refusal names `omega` instead.
#[test]
fn the_advice_on_a_native_operation_is_not_given_where_nothing_waits() {
    let dir = std::env::temp_dir().join(format!("antt-native-settled-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    common::scratch_project(&dir);
    let head = "from Prim.Native.Nat use ℕ, suc, ◌+◌, ◌-◌, ◌<◌\n\ninfix 4 ◌≡◌\n\
                abbrev ◌≡◌ : {A : Type 0} → A → A → Type 0\n◌≡◌ {A = A} a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\n\
                abbrev refl : {A : Type 0} {a : A} → a ≡ a\nrefl {a = a} = λ _. a\n\n";
    for (name, declaration, first_line, advised) in [
        (
            "Closed",
            "c : 2 + 3 ≡ 6\nc = refl\n",
            "`Path ℕ 5 6` (expected) and `Path ℕ 5 5` (found)",
            false,
        ),
        // (the rule is not for native operations alone: `g` is abstract, and `k` drops its call)
        (
            "Dropped",
            "g : ℕ → ℕ\ng n = n\n\nabbrev k : ℕ → ℕ → ℕ\nk a b = a\n\nc : k 5 (g 1) ≡ 6\nc = refl\n",
            "`Path ℕ 5 6` (expected) and `Path ℕ 5 5` (found)",
            false,
        ),
        (
            "Bound",
            "c : ◌≡◌ {A = ℕ → ℕ → ℕ} (λ x y. x + 0) (λ x y. y)\nc = refl\n",
            "TypeMismatch",
            true,
        ),
        (
            "False",
            "t : ((n i : ℕ) → i < n → (n - (i + 1)) < (n - i)) → (n i : ℕ) → i < n → n < n\nt falls n i more = falls n i more\n",
            "`omega` may prove what is wanted",
            false,
        ),
        (
            "Stuck",
            "t : (a n : ℕ) → a + suc n ≡ suc (a + n)\nt a n = refl\n",
            "`omega h` also reads a term `h`",
            false,
        ),
        (
            "Inside",
            "t : (f : ℕ → ℕ) (a n : ℕ) → f (a + suc n) ≡ f (suc (a + n))\nt f a n = refl\n",
            "a + suc n",
            true,
        ),
        // (the types do not show the operation)
        (
            "Under",
            "abbrev next : ℕ → ℕ\nnext n = n + 1\n\nt : (P : ℕ → Type 0) (n : ℕ) → P n → P (next n)\nt P n p = p\n",
            "`P (n + 1)` (expected) and `P n` (found)",
            true,
        ),
    ] {
        let file = dir.join(format!("{name}.antt"));
        common::write(&file, format!("{head}{declaration}")).unwrap();
        let out = antt(&[
            "check",
            "--no-cache",
            "--allow-native-ext",
            "nat",
            file.to_str().expect("a path in UTF-8"),
        ]);
        let said = text(&out).0;
        assert!(
            said.contains("TypeMismatch") && said.contains(first_line),
            "{name}: {said}"
        );
        assert_eq!(
            said.matches("unary_clauses at h").count(),
            usize::from(advised),
            "{name}: {said}"
        );
        assert!(!said.contains("not unfold"), "{name}: {said}");
        assert_eq!(
            said.contains("look first"),
            name == "Under",
            "{name}: {said}"
        );
        assert_eq!(
            said.contains("note: the two sides may simply be different."),
            advised,
            "{name}: {said}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A test of two numerals that is false is told as the empty type that it computes to. The comparison has to wait for `lit`'s implicit arguments.
#[test]
fn a_false_test_of_two_numerals_is_told_as_the_empty_type() {
    let dir = std::env::temp_dir().join(format!("antt-native-false-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    common::scratch_project(&dir);
    let file = dir.join("False.antt");
    common::write(
        &file,
        "from Prim.Native.Nat use ℕ, ◌^◌, Ordering\n\n\
         data Bool : Type 0 where\n  false true : Bool\n\ndata Empty : Type 0 where\n\n\
         abbrev leb : ℕ → ℕ → Bool\n\
         leb a b = elim (Prim.Native.Nat.compare a b) [ Ordering.lt ↦ true | Ordering.eq ↦ true | Ordering.gt ↦ false ]\n\n\
         abbrev T : Bool → Type 0\nT true = Prim.Unit\nT false = Empty\n\n\
         data Fits : ℕ → ℕ → Type 0 where\n  lit : {a b : ℕ} → T (leb a b) → Fits a b\n\n\
         x : Fits 6000000000 (2 ^ 32)\nx = lit tt\n",
    )
    .unwrap();
    let out = antt(&[
        "check",
        "--no-cache",
        "--allow-native-ext",
        "nat",
        file.to_str().expect("a path in UTF-8"),
    ]);
    let said = text(&out).0;
    assert!(
        said.contains("`Empty`") && said.contains("`Unit {0}`"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A type that is stuck on a native operation: the note under the refusal that wanted it in head form names the operation and the line to write, and
/// that is said once.
#[test]
fn a_type_that_is_stuck_on_a_native_operation_is_told_the_line_to_write() {
    let dir = std::env::temp_dir().join(format!("antt-native-stuck-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    common::scratch_project(&dir);
    let file = dir.join("Stuck.antt");
    common::write(
        &file,
        "from Prim.Native.Nat use ℕ, zero, suc, ◌+◌\n\n\
         abbrev Pick : ℕ → Type 0\nPick zero = ℕ\nPick (suc n) = ℕ → ℕ\n\n\
         abbrev Q : ℕ → Type 0\nQ n = Pick (n + 1)\n\n\
         bad : (n : ℕ) → Q n → ℕ\nbad n q = q 3\n",
    )
    .unwrap();
    let out = antt(&[
        "check",
        "--no-cache",
        "--allow-native-ext",
        "nat",
        file.to_str().expect("a path in UTF-8"),
    ]);
    let said = text(&out).0;
    assert!(
        said.contains(
            "What this refusal may wait on and no module but its own may unfold: `◌+◌` (`Prim.Native.Nat.◌+◌`)."
        ),
        "{said}"
    );
    let line = "write `simp unary_clauses at h` to rewrite the type of a term `h`";
    assert_eq!(said.matches(line).count(), 1, "{said}");
    // (this refusal compares nothing, so its note does not speak of two sides)
    assert!(
        !said.contains("the two sides may simply be different"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A native operation that a mismatch may wait on is told as one, with the line to write, also where something of the file's is spelled like `Prim`. Its
/// module is then stated behind `package.`. What is asked of the module's name, whether it is a native extension's, is asked of the
/// name as it is, and not as it is stated: else the refusal would say "not marked `unfoldable`", which nobody can mend.
#[test]
fn a_native_operation_is_told_as_one_where_something_hides_prim() {
    let dir = std::env::temp_dir().join(format!("antt-native-hidden-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    common::scratch_project(&dir);
    let file = dir.join("Hidden.antt");
    for (own, module) in [
        ("", "Prim.Native.Nat"),
        (
            "data Prim : Type 0 where\n  p0 : Prim\n\n",
            "package.Prim.Native.Nat",
        ),
    ] {
        let src = format!(
            "from Prim.Native.Nat use ℕ, zero, suc, ◌+◌\n\n{own}\
             data P : ℕ → Type 0 where\n  mk : (n : ℕ) → P n\n\nk : ℕ\nk = 3\n\n\
             q : (a : ℕ) → P (k + a)\nq a = mk (k + a)\n\n\
             bad : (a : ℕ) → P (a + k)\nbad a = q a\n"
        );
        common::write(&file, &src).unwrap();
        let path = file.clone();
        // (The error's own words. The two sides wait on `k` too: where they wait on native operations alone, a note says what to do and this hint is
        // taken out.)
        let said = antt_terms::with_large_stack(move |stack| {
            let opts = antt_elab::session::CheckOptions {
                natives: antt_terms::native::NativeRegistry::new(antt_native::ALL)
                    .select("nat")
                    .expect("nat is offered"),
                ..antt_elab::session::CheckOptions::on(stack)
            };
            let c = antt_elab::session::check_path(&path, &src, opts);
            assert!(c.stopped.is_none(), "{:?}", c.stopped);
            let bad = c.decls.iter().find(|d| d.name == "bad").expect("bad");
            bad.errors[0].words().into_owned()
        });
        assert!(
            said.contains(&format!(
                "`◌+◌` (of `{module}`) does not unfold here: write `simp unary_clauses"
            )),
            "{module}: {said}"
        );
        assert!(
            !said.contains("not marked `unfoldable`"),
            "{module}: {said}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// To the compiler of matches a numeral is so many `suc`s. It tells two numerals apart by taking a `suc` off each until one of them is `zero`, so a
/// numeral of 44,000 digits against a short one costs what the short one costs, and no operation of `nat`'s is tried at the long one. A numeral
/// that the index COMPUTES, `3 ^ 49000`, is computed a few times at most. Two LONG numerals are not told apart: the steps would go with the
/// square of the smaller. The run ends at the step limit, which is "could not tell" and no refusal of the text.
#[test]
fn a_long_numeral_against_a_short_one_is_told_apart_without_its_square() {
    let dir = std::env::temp_dir().join(format!("antt-native-apart-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    common::scratch_project(&dir);
    let file = dir.join("Long.antt");
    let long = format!("1{}", "0".repeat(43_999));
    common::write(
        &file,
        format!(
            "from Prim.Native.Nat use ℕ, zero, suc, ◌^◌\n\n\
             data PF (k : ℕ) : ℕ → Type 0 where\n  pf : PF k k\n  other : {{n : ℕ}} → PF k n\n\n\
             abbrev above : PF {long} 7 → ℕ\nabove other = 1\n\n\
             abbrev below : PF 7 {long} → ℕ\nbelow other = 1\n\n\
             abbrev beside : PF {long} {long}1 → ℕ\nbeside other = 1\n\n\
             abbrev computed : PF 1 (3 ^ 49000) → ℕ\ncomputed other = 1\n"
        ),
    )
    .unwrap();
    let out = antt(&[
        "report",
        "--no-cache",
        "--allow-native-ext",
        "nat",
        // (so that `beside` is soon at its limit)
        "--step-limit",
        "6000000",
        file.to_str().expect("a path in UTF-8"),
    ]);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("a report");
    let declarations = report["declarations"].as_array().expect("a list");
    let declared = |name: &str| {
        (declarations.iter().find(|d| d["name"] == name)).unwrap_or_else(|| panic!("no {name}"))
    };
    // (`3 ^ 49000` is charged some 780,000 steps each time that it is computed. `2 ^ 49000` would not do: it is
    // a shift of some 770 steps.)
    for (name, most) in [
        ("above", 500_000),
        ("below", 500_000),
        ("computed", 6_000_000),
    ] {
        let d = declared(name);
        assert_eq!(d["status"], "admitted", "{name}: {}", d["errors"]);
        let steps = d["steps"]["elaboration"].as_u64().expect("a count");
        assert!(steps < most, "{name}: {steps} elaboration steps");
        let rests_on = d["depends_on"].as_array().expect("a list");
        assert!(
            rests_on.contains(&"Prim.Native.Nat.ℕ.no_confusion".into())
                && !rests_on.contains(&"Prim.Native.Nat.◌*◌".into()),
            "{name}: {rests_on:?}"
        );
    }
    let beside = declared("beside");
    assert_eq!(
        (&beside["status"], &beside["errors"][0]["kind"]),
        (&"rejected".into(), &"ResourceLimit".into()),
        "{}",
        beside["errors"]
    );
    assert_eq!(report["verdict"], "step-limit");
    assert_eq!(out.status.code(), Some(3));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A task that meets the limit by one charge counts all of it. Under the largest limit that can be written such counts are still added up, and the limit that is told is the one that holds.
#[test]
fn counts_at_the_largest_step_limit_are_summed() {
    let dir = std::env::temp_dir().join(format!("antt-native-sums-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    common::scratch_project(&dir);
    let file = dir.join("Sums.antt");
    let claims = (1..=12).map(|k| format!("\nt{k} : Id ℕ big (big + {k})\nt{k} = refl\n"));
    let big = "from Prim.Native.Nat use ℕ, ◌+◌, ◌^◌\n\nabbrev big : ℕ\nbig = 2 ^ 2 ^ 40\n";
    common::write(&file, format!("{big}{}", String::from_iter(claims))).unwrap();
    let most = u64::MAX.to_string();
    for of in [&file, &dir] {
        let of = of.to_str().expect("a path in UTF-8");
        let flags = ["--allow-native-ext", "nat", "--step-limit", &most, of];
        let out = antt(&[&["report", "--no-cache"], &flags[..]].concat());
        assert_eq!(out.status.code(), Some(3), "{}", text(&out).1);
        assert!(text(&out).0.contains("(10000000000000000 steps a task"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A numeral that is too long for the display that would show it is not written out in decimal to be cut: a mark stands for it, which says how large it is.
/// One that fits is written whole. A print that has no bound, `antt nf`'s, writes every digit.
#[test]
fn a_numeral_too_long_for_its_display_is_shown_as_a_mark() {
    let dir = std::env::temp_dir().join(format!("antt-native-mark-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    common::scratch_project(&dir);
    let file = dir.join("Marks.antt");
    common::write(
        &file,
        "from Prim.Native.Nat use ℕ, suc, ◌^◌\n\n\
         mistaken : Id ℕ (suc (2 ^ 8388608)) 7\nmistaken = refl\n\n\
         fits : Id ℕ (2 ^ 100000) 7\nfits = ?a\n\n\
         too-long : Id ℕ (2 ^ 300000) 7\ntoo-long = ?b\n",
    )
    .unwrap();
    let path = file.to_str().expect("a path in UTF-8");
    let flags = ["--no-cache", "--allow-holes", "--allow-native-ext", "nat"];
    let run = |command: &str, more: &[&str]| {
        let args: Vec<&str> = [command]
            .into_iter()
            .chain(flags)
            .chain([path])
            .chain(more.iter().copied())
            .collect();
        antt(&args)
    };
    // the longest run of digits in a text
    let digits = |text: &str| {
        (text
            .split(|c: char| !c.is_ascii_digit())
            .map(str::len)
            .max())
        .unwrap_or(0)
    };
    let (said, _) = text(&run("check", &[]));
    // (2 ^ 8388608 + 1 has 8,388,609 bits: a megabyte and a byte)
    let refusal = said
        .lines()
        .find(|l| l.contains("in `mistaken`"))
        .expect(&said);
    assert!(
        refusal.contains("`‹nat literal of 1048577 bytes› …[cut: "),
        "{refusal}"
    );
    assert!(digits(refusal) < 10, "{refusal}");
    let report: serde_json::Value =
        serde_json::from_slice(&run("report", &[]).stdout).expect("a report");
    let computed = |name: &str| {
        let declarations = report["declarations"].as_array().expect("a list");
        let d = declarations.iter().find(|d| d["name"] == name).expect(name);
        d["goals"][0]["computed"].as_str().expect(name).to_string()
    };
    // (2 ^ 100000 has 30,103 digits, which a goal's 65,536 bytes hold; 2 ^ 300000 has 90,309)
    assert_eq!(digits(&computed("fits")), 30_103);
    // (the text ends with the mark, and says that it is cut there; a text that is cut has its levels written, as ever)
    assert!(
        computed("too-long").starts_with("Id {0} ℕ ‹nat literal of 37501 bytes› …[cut: "),
        "{}",
        computed("too-long")
    );
    // (in a file of its own: `antt nf` wants every declaration of its file admitted)
    let whole = dir.join("Whole.antt");
    common::write(
        &whole,
        "from Prim.Native.Nat use ℕ, ◌^◌\n\nabbrev large : ℕ\nlarge = 2 ^ 300000\n",
    )
    .unwrap();
    let whole = whole.to_str().expect("a path in UTF-8");
    let (nf, said) = text(&antt(&["nf", "--allow-native-ext", "nat", whole, "large"]));
    assert_eq!(digits(&nf), 90_309, "{} bytes; {said}", nf.len());
    // Hovers have a smaller cap than goals, and a program's a larger one. A build with debug assertions prints each hover a second time with no cap and holds
    // the two equal, so a literal reads alike under every cap: one of 5,001 digits or of 30,103 is written or left out, one of 90,309 is the mark.
    let hovers = dir.join("Hovers.antt");
    common::write(
        &hovers,
        "from Prim.Native.Nat use ℕ, suc, ◌^◌\n\n\
         a : Id ℕ (suc (2 ^ 16610)) (suc (2 ^ 16610))\na = refl\n\n\
         b : Id ℕ (suc (2 ^ 100000)) (suc (2 ^ 100000))\nb = refl\n\n\
         c : Id ℕ (suc (2 ^ 300000)) (suc (2 ^ 300000))\nc = refl\n",
    )
    .unwrap();
    let hovers = hovers.to_str().expect("a path in UTF-8");
    // (`refl` stands in column 5 of lines 4, 7 and 10)
    let at = |line: u32| format!("{hovers}:{line}:5");
    let (first, second, third) = (at(4), at(7), at(10));
    for (command, place, mark) in [
        ("info", &*first, "‹nat literal of 2077 bytes›"),
        ("info", &*second, "‹nat literal of 12501 bytes›"),
        ("info", &*third, "‹nat literal of 37501 bytes›"),
        ("tokens", hovers, "‹nat literal of 37501 bytes›"),
    ] {
        let out = antt(&[command, "--allow-native-ext", "nat", place]);
        let (shown, said) = text(&out);
        assert!(out.status.success(), "{command} {place}: {said}");
        assert!(
            !said.contains("internal error") && !said.contains("panicked"),
            "{command} {place}: {said}"
        );
        assert!(
            shown.contains(mark),
            "{command} {place}: {}",
            shown.chars().take(600).collect::<String>()
        );
        assert!(digits(&shown) < 90_309, "{command} {place}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A case of a function that is a closed constructor form of a native type, `len nil = zero`, is held by a value as a literal, `0`. The function's stuck
/// call is known again all the same, and a numeral of two constructors too.
#[test]
fn a_stuck_call_is_shown_though_a_case_of_its_function_is_read_back_as_a_literal() {
    let dir = option_env!("CARGO_TARGET_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(format!("antt-native-shown-call-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).expect("mkdir");
    std::fs::write(dir.join("antt-project.json"), r#"{"name":"s"}"#).expect("written");
    let file = dir.join("src/Lib.antt");
    std::fs::write(
        &file,
        "from Prim.Native.Nat use ℕ, zero, suc

data L (A : Type 0) : Type 0 where
  nil : L A
  cons : A → L A → L A

mod _ {A : Type 0} where
  abbrev len : L A → ℕ
  len nil = zero
  len (cons x xs) = suc (len xs)

  abbrev len2 : L A → ℕ
  len2 nil = suc (suc zero)
  len2 (cons x xs) = suc (len2 xs)

g : (P : ℕ → Type 0) (x : ℕ) (xs : L ℕ) → P (len (cons x xs))
g P x xs = ?

abbrev le : ℕ → ℕ → ℕ
le zero m = zero
le (suc n) zero = suc zero
le (suc n) (suc m) = le n m

k : (P : ℕ → Type 0) (m : ℕ) → P (le (suc (suc (suc zero))) (suc m))
k P m = ?

h : (P : ℕ → Type 0) (x : ℕ) (xs : L ℕ) → P (len2 (cons x xs))
h P x xs = ?
",
    )
    .expect("written");
    let out = antt(&[
        "check",
        "--allow-holes",
        "--allow-native-ext",
        "nat",
        file.to_str().unwrap(),
    ]);
    let said = format!("{}{}", text(&out).0, text(&out).1);
    assert!(said.contains("(computed: P (suc (len xs)))"), "{said}");
    assert!(said.contains("(computed: P (suc (len2 xs)))"), "{said}");
    // (a constructor that a shown call is built with is folded as any other is: not `le (suc 1) m`)
    assert!(said.contains("(computed: P (le 2 m))"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A literal that a native extension's type does not read: a Rust caller gets the extension by its name, and the literal as it is written. No word of the
/// second sentence says which extension it was.
#[test]
fn a_literal_that_an_extension_does_not_read_names_the_extension_as_data() {
    use antt_elab::matter::Matter;
    use antt_elab::matter::type_mismatch::Finding;
    let found = |src: &'static str| {
        antt_terms::with_large_stack(move |stack| {
            let registry = antt_terms::native::NativeRegistry::new(antt_native::ALL);
            let opts = antt_elab::session::CheckOptions {
                natives: registry.select("nat,char,string").expect("a set"),
                ..antt_elab::session::CheckOptions::on(stack)
            };
            let checked = antt_elab::session::check_file_with(src, opts);
            let claim = (checked.decls.iter().find(|d| d.name == "claim")).expect("declared");
            match claim.errors[0].message.matter() {
                Some(Matter::TypeMismatch(finding)) => (**finding).clone(),
                _ => panic!("{}", claim.errors[0].words()),
            }
        })
    };
    match found("from Prim.Native.String use String\n\nclaim : String\nclaim = 12\n") {
        Finding::NotALiteralOfTheExtension { extension, digits } => {
            assert_eq!(
                (extension.spelled(), extension.whole(), digits.text()),
                ("string", None, Some("12"))
            );
        }
        other => panic!("{other:?}"),
    }
    match found("from Prim.Native.Char use Char\n\nclaim : Char\nclaim = \"ab\"\n") {
        Finding::QuotedTextHasNoMeaning {
            written,
            not_read_by,
            ..
        } => {
            let by = not_read_by.expect("the type is bound to an extension");
            assert_eq!((written.text(), by.spelled()), (Some("\"ab\""), "char"));
        }
        other => panic!("{other:?}"),
    }
}

/// A call at constructors of the native numbers is shown with literals: on terms, and off a closure at an indexed family.
#[test]
fn a_call_at_an_inner_split_is_shown_at_native_numbers() {
    let dir = option_env!("CARGO_TARGET_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(format!("antt-inner-split-{}", common::unique()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let project = r#"{"name": "scratch", "src": "."}"#;
    std::fs::write(dir.join("antt-project.json"), project).expect("the project file");
    let source = "from Prim.Native.Nat use ℕ, zero, suc

infix 4 ◌≡◌
abbrev ◌≡◌ : ℕ → ℕ → Type 0
◌≡◌ a b = (i : 𝕀) → ℕ [ i = 0 ↦ a | i = 1 ↦ b ]

abbrev ap : (f : ℕ → ℕ) {a b : ℕ} → a ≡ b → f a ≡ f b
ap f p = λ i. f (p i)

data Vec : ℕ → Type 0 where
  vnil : Vec zero
  vcons : {n : ℕ} → ℕ → Vec n → Vec (suc n)

abbrev one : ℕ → ℕ → ℕ
one zero zero = zero
one zero (suc m) = m
one (suc n) m = suc (one n m)

a : (m : ℕ) → one 1 m ≡ 7
a m = ap suc ?

abbrev dot : {n : ℕ} → Vec n → Vec n → ℕ
dot vnil vnil = zero
dot (vcons x v) (vcons y w) = suc (dot v w)

b : (P : ℕ → Type 0) (x : ℕ) (w : Vec 1) → P (dot (vcons 1 (vcons 2 vnil)) (vcons x w))
b P x w = ?
";
    let file = dir.join("Lib.antt");
    std::fs::write(&file, source).expect("the text");
    let file = file.to_str().expect("a path");
    let checked = antt(&["check", "--allow-holes", "--allow-native-ext", "nat", file]);
    let (out, err) = text(&checked);
    let said = format!("{out}{err}");
    assert!(said.contains("⊢ one 0 m ≡ 6"), "{said}");
    assert!(said.contains("P (suc (dot (vcons 2 vnil) w))"), "{said}");
}

/// Native numbers under an eliminator: a native call as what is taken apart (`a`), as a case (`b`), and round a field that is not known (`c`, where
/// `suc 3` fits, so that the blank must stay open and the text must not be refused with a mismatch).
#[test]
fn a_blank_is_found_under_an_eliminator_at_native_numbers() {
    let dir = option_env!("CARGO_TARGET_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(format!("antt-inverted-{}", common::unique()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let project = r#"{"name": "scratch", "src": "."}"#;
    std::fs::write(dir.join("antt-project.json"), project).expect("the project file");
    let source = "from Prim.Native.Nat use ℕ, zero, suc, ◌+◌, ◌*◌

data Tag (n : ℕ) : Type 0 where
  tag : Tag n

abbrev sign : ℕ → ℕ
sign zero = 0
sign (suc n) = 1
abbrev twice : ℕ → ℕ
twice zero = 0
twice (suc n) = n * 2 + 2
abbrev step : (ℕ → ℕ) → ℕ → ℕ
step g zero = 0
step g (suc n) = sign (g (n + 1))

of-a-sum : (m n : ℕ) → Tag (sign (m + n)) → ℕ
of-a-sum m n t = m
of-twice : (n : ℕ) → Tag (twice n) → ℕ
of-twice n t = n
of-a-step : (g : ℕ → ℕ) (n : ℕ) → Tag (step g n) → ℕ
of-a-step g n t = n

a : (x y : ℕ) → Tag (sign (x + y)) → ℕ
a x y t = of-a-sum _ _ t
b : (x : ℕ) → Tag (twice x) → ℕ
b x t = of-twice _ t
c : (g : ℕ → ℕ) → Tag (sign (g 4)) → ℕ
c g t = of-a-step g _ t
";
    let file = dir.join("Lib.antt");
    std::fs::write(&file, source).expect("the text");
    let file = file.to_str().expect("a path");
    let checked = antt(&["check", "--allow-native-ext", "nat", file]);
    let (out, err) = text(&checked);
    let said = format!("{out}{err}");
    assert!(said.contains("unsolved ?0 in `c`"), "{said}");
    assert!(
        said.contains("9 declaration(s) admitted, 0 rejected, 0 with holes, 1 with undetermined"),
        "{said}"
    );
}

/// `antt nf` leaves a proof as the calls that give it, and the print reads back. What takes a proof apart still computes. A call is opened if the file cannot
/// write it, or if the print would not check with it.
#[test]
fn a_normal_form_leaves_a_proof_as_its_calls() {
    let dir = project_with("proofs", NAT_KEY);
    let below = "mod Inner
pub from Inner use passed, passed_is_small
unfoldable pub from Inner use handed
pub from Inner use handed_is_small
from Prim.Native.Nat use Ordering, gt, lt, suc, suc-le-suc, zero, zero-le, ℕ, ◌*◌, ◌≤◌

pub product : ℕ
product = 4 * 1024

pub product_fits : product ≤ 100000000
unfolding product
product_fits = omega

same : (n : ℕ) → n ≤ n
same zero = zero-le
same (suc n) = suc-le-suc (same n)

pub privately : (n : ℕ) × (n ≤ n)
privately = (1, same 1)

pub one : ℕ
one = 1

pub below_one : one ≤ 1
unfolding one
below_one = suc-le-suc zero-le

pub open_same : (n : ℕ) → n ≤ n
open_same n = same n

abbrev pub steps : {m n : ℕ} → m ≤ n → ℕ
steps zero-le = zero
steps (suc-le-suc h) = suc (steps h)

pub data At : ℕ → Type 0 where
  at : (n : ℕ) → Ordering → At n

pub on_a_line : (p : 1 ≤ 1) × Path ℕ (steps p) 1
unfolding open_same same
on_a_line = (open_same 1, λ i. 1)

pub at_steps : {m n : ℕ} (p : m ≤ n) → At (steps p)
at_steps zero-le = at 0 lt
at_steps (suc-le-suc h) = at (suc (steps h)) gt

data Secret : Type 0 where
  secret : Secret

pub given : (A : Type 0) → A → 0 ≤ 0
given A a = zero-le

pub with_a_secret : 0 ≤ 0
with_a_secret = given Secret secret

pub Bounded : Type 0
Bounded = (n : ℕ) × (n ≤ n)

pub bounded : Bounded
unfolding Bounded
bounded = (1, open_same 1)

pub Tagged : Type 0
Tagged = ℕ × (0 ≤ 0)

pub tagged : Tagged
unfolding Tagged
tagged = (5, given Secret secret)

pub the_long_way : ℕ → 0 ≤ 0
the_long_way zero = zero-le
the_long_way (suc n) = the_long_way n

pub near : Tagged
unfolding Tagged
near = (5, the_long_way 10)

pub far : Tagged
unfolding Tagged
far = (5, the_long_way 300000)
";
    let inner = "from Prim.Native.Nat use suc-le-suc, zero-le, ℕ, ◌≤◌

unfoldable pub passed : ℕ
passed = 1

unfoldable pub handed : ℕ
handed = 1

pub handed_is_small : handed ≤ 1
unfolding handed
handed_is_small = suc-le-suc zero-le

pub passed_is_small : passed ≤ 1
unfolding passed
passed_is_small = suc-le-suc zero-le
";
    let source = "from Prim.Native.Nat use max, suc, suc-le-suc, zero, zero-le, ℕ, ◌+◌, ◌<◌, ◌≤◌
from p.Sums use At, at_steps, below_one, on_a_line, one, open_same, privately, steps
from p.Sums use handed, handed_is_small, passed, passed_is_small, product, product_fits

record Account : Type 0 where
  balance : ℕ
  within : balance ≤ 10000000

huge : Account
huge = record { balance = 5000000; within = omega }

max_assoc : (a b c : ℕ) → Path ℕ (max (max a b) c) (max a (max b c))
max_assoc = omega

more : ℕ → ℕ
more n = n + 4

bound : (n : ℕ) → n ≤ more n
unfolding more
bound n = omega

own : (n : ℕ) × (1 ≤ n)
own = (more 1, bound 1)

depth : {m n : ℕ} → m ≤ n → ℕ
depth zero-le = zero
depth (suc-le-suc h) = suc (depth h)

through : ℕ
through = depth (bound 3)

waits : ℕ → ℕ
waits n = elim (bound n) as (λ _ _ _. ℕ) [ zero-le ↦ 0 | suc-le-suc h ↦ 1 ]

never : (n : ℕ) → n < 0 → ⊥
never n h = omega

impossible : (n : ℕ) → n < 0 → ℕ
impossible n h = absurd (never n h)

cases : ℕ
cases = Prim.Native.Nat.Arith.max_cases 3 4 ℕ (λ _ _. 1) (λ _ _. 2)

hidden : (n : ℕ) × (n ≤ n)
hidden = privately

shut : (n : ℕ) × (n ≤ 1)
shut = (one, below_one)

unfolded : ℕ × (p : 1 ≤ 1) × Path ℕ (steps p) 1
unfolded = (0, on_a_line.0, on_a_line.1)

computed : (p : 1 ≤ 1) × At (steps p)
computed = (open_same 1, at_steps (open_same 1))

passed_on : (n : ℕ) × (n ≤ 1)
passed_on = (passed, passed_is_small)

handed_on : (n : ℕ) × (n ≤ 1)
handed_on = (handed, handed_is_small)

multiplied : (n : ℕ) × (n ≤ 100000000)
multiplied = (product, product_fits)

as_written : product + 1 ≤ product + 1
as_written = open_same (product + 1)

record Counter : Type 0 where
  at : ℕ

tick : Counter → Counter
tick c = record { at = c.at + 1 }

keeps : (c : Counter) → 0 ≤ c.at → 0 ≤ (tick c).at
keeps c h = zero-le

run : ℕ → (c : Counter) × (0 ≤ c.at)
run zero = (record { at = 0 }, zero-le)
run (suc k) = (tick (run k).0, keeps (run k).0 (run k).1)

ran : (c : Counter) × (0 ≤ c.at)
ran = run 200

at_least_zero : (n : ℕ) → 0 ≤ n
at_least_zero n = zero-le

twice : ℕ → (n : ℕ) × (0 ≤ n)
twice zero = (1, zero-le)
twice (suc k) = ((twice k).0 + (twice k).0, at_least_zero ((twice k).0 + (twice k).0))

doubled : (n : ℕ) × (0 ≤ n)
doubled = twice 24
";
    std::fs::write(dir.join("src/Sums.antt"), below).expect("written");
    std::fs::create_dir_all(dir.join("src/Sums")).expect("made");
    std::fs::write(dir.join("src/Sums/Inner.antt"), inner).expect("written");
    let file = dir.join("src/Lib.antt");
    let (whole, path) = (format!("pub mod Sums\n{source}"), file.to_str().unwrap());
    let one_step = "suc-le-suc (zero-le {n = 0}))";
    for (name, ends, kept) in [
        ("max_assoc", ")", true),
        ("own", "(5, bound 1)", true),
        ("waits", "↦ 1 ]", true),
        ("impossible", "elim (never n h) as (λ x. ℕ) [ ]", true),
        ("through", "3", false),
        ("cases", "1", false),
        ("hidden", one_step, false),
        ("shut", one_step, false),
        ("unfolded", "on_a_line.1)", true),
        ("p.Sums.on_a_line", "λ i. 1)", false),
        ("computed", "at 1 Prim.Native.Nat.gt)", false),
        ("p.Sums.with_a_secret", "zero-le {n = 0}", false),
        ("passed_on", one_step, false),
        ("handed_on", "(1, handed_is_small)", true),
        ("ran", "zero-le {n = 200})", false),
        ("as_written", "open_same (product + 1)", true),
    ] {
        std::fs::write(&file, &whole).expect("written");
        let (nf, said) = text(&antt(&["nf", path, name]));
        assert!(
            nf.trim().ends_with(ends) && nf.len() < 40_000,
            "{name}: {nf}{said}"
        );
        assert_eq!(
            said.trim().ends_with("`--proofs` computes them"),
            kept,
            "{name}: {said}"
        );
        let ty = text(&antt(&["type", path, name])).0;
        let again = format!("again : {ty}unfolding more handed\nagain = {nf}");
        std::fs::write(&file, format!("{whole}\n{again}")).expect("written");
        let out = antt(&["check", path]);
        assert_eq!(out.status.code(), Some(0), "{again}: {:?}", text(&out));
    }
    let (nf, said) = text(&antt(&["nf", "--proofs", path, "own"]));
    assert_eq!(nf, "(5, suc-le-suc (zero-le {n = 4}))\n");
    assert!(!said.contains("--proofs"), "{said}");
    let doubled = text(&antt(&["nf", "--whole", path, "doubled"])).0;
    assert_eq!(doubled, "(16777216, zero-le {n = 16777216})\n");
    // (no print checks at a type that is shut for the file)
    let (nf, said) = text(&antt(&["nf", path, "p.Sums.bounded"]));
    assert_eq!(nf, "(1, open_same 1)\n");
    assert!(said.contains("so it may not read back"), "{said}");
    let tagged = text(&antt(&["nf", path, "p.Sums.tagged"])).0;
    assert_eq!(tagged, "(5, zero-le {n = 0})\n");
    // (beside such a print the proofs have a share of the limit)
    for (name, limit, nf) in [
        ("p.Sums.near", "1000000", tagged.as_str()),
        ("p.Sums.far", "1000000", "(5, p.Sums.the_long_way 300000)\n"),
        ("p.Sums.far", "64000000", tagged.as_str()),
    ] {
        let it = text(&antt(&["nf", "--step-limit", limit, path, name])).0;
        assert_eq!(it, nf, "{name} {limit}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each text in the folder of an extension's module is a child that the extension lists: the second opinion goes by the folder.
#[test]
fn the_children_that_ship_are_the_texts_in_the_modules_folders() {
    let modules = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../antt-native/modules");
    for extension in antt_native::ALL {
        let Some(module) = extension.module() else {
            continue;
        };
        let folder = modules.join(module.name.rsplit('.').next().expect("a name"));
        let named = |entry: std::io::Result<std::fs::DirEntry>| {
            let path = entry.expect("an entry").path();
            let stem = path.file_stem().expect("a file").to_string_lossy();
            format!("{}.{stem}", module.name)
        };
        let texts = std::fs::read_dir(folder).into_iter().flatten();
        let mut on_disk: Vec<String> = texts.map(named).collect();
        let mut listed: Vec<&str> = extension.children().iter().map(|c| c.name).collect();
        on_disk.sort();
        listed.sort();
        assert_eq!(on_disk, listed);
    }
}
