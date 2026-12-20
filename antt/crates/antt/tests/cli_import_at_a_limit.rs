// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! What `antt check FILE` says of an imported module that only met a limit, and of one that only waits on such a module:
//! that, and not "has errors"; and it counts such modules apart from those with errors. And what `antt report` and a project's tally make of the
//! two.

mod common;

use std::process::Command;

const NAT: &str = "pub data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n";
/// (items at column 5, and then a line at column 3: refused where it is read, whatever the limits)
const LAYOUT_ERROR: &str = "pub data 𝔹 : Type 0 where\n    tt : 𝔹\n  ff : 𝔹\n";

/// A project of one library `l` with these modules, in a folder of its own; and both streams and the status of `antt check --no-cache ARGS` there.
fn check(tag: &str, modules: &[(&str, &str)], args: &[&str]) -> (Option<i32>, String) {
    let (code, out, err) = antt(tag, modules, "check", args);
    (code, out + &err)
}

/// Likewise the status of `antt report --no-cache ARGS`, and its document.
fn report(tag: &str, modules: &[(&str, &str)], args: &[&str]) -> (Option<i32>, serde_json::Value) {
    let (code, out, err) = antt(tag, modules, "report", args);
    let doc = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}{err}"));
    (code, doc)
}

/// The status and the two streams of `antt COMMAND --no-cache ARGS` in such a project.
fn antt(
    tag: &str,
    modules: &[(&str, &str)],
    command: &str,
    args: &[&str],
) -> (Option<i32>, String, String) {
    let dir = std::env::temp_dir().join(format!(
        "antt-import-at-a-limit-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).expect("a folder");
    common::write(dir.join("antt-project.json"), r#"{"name": "l"}"#).expect("written");
    for (module, text) in modules {
        common::write(dir.join(format!("src/{module}.antt")), text).expect("written");
    }
    let out = (Command::new(common::antt_program())
        .current_dir(&dir)
        .args([command, "--no-cache"])
        .args(args)
        .output())
    .expect("antt runs");
    let _ = std::fs::remove_dir_all(&dir);
    (
        out.status.code(),
        common::said(&out.stdout),
        common::said(&out.stderr),
    )
}

/// An import that met the step limit: its line says so and names the limit, the summary counts it so, and "errors" is said of no import. The verdict's line, which says that
/// nothing was found wrong, is no longer contradicted from above.
#[test]
fn an_import_that_met_a_limit_is_said_to_have_met_it() {
    let uses = "from l.A use ℕ, zero\n\nabbrev pub z : ℕ\nz = zero\n";
    let (code, said) = check(
        "alone",
        &[("A", NAT), ("B", uses)],
        &["--step-limit", "1", "src/B.antt"],
    );
    assert_eq!(code, Some(3), "{said}");
    assert!(
        said.contains("src/A.antt: module `l.A` (imported) met a limit (step-limit)\n"),
        "{said}"
    );
    assert!(
        said.contains("; not accepted: 1 imported module met a limit (named above)"),
        "{said}"
    );
    assert!(
        !said.contains("has errors") && !said.contains("have errors"),
        "{said}"
    );
    assert!(
        said.contains("verdict step-limit: nothing here was found wrong"),
        "{said}"
    );
    // (PREMISE: with room the same texts are accepted)
    let (code, said) = check("room", &[("A", NAT), ("B", uses)], &["src/B.antt"]);
    assert_eq!(code, Some(0), "{said}");
}

/// Beside an import with an error of its own, each is said as it is and counted apart.
#[test]
fn imports_with_errors_and_imports_at_a_limit_are_counted_apart() {
    let uses =
        "from l.A use ℕ, zero\nfrom l.C use ℕ as N\nfrom l.W use 𝔹\n\nabbrev pub z : ℕ\nz = zero\n";
    let modules = [("A", NAT), ("C", NAT), ("W", LAYOUT_ERROR), ("B", uses)];
    let (code, said) = check("mixed", &modules, &["--step-limit", "1", "src/B.antt"]);
    assert_eq!(code, Some(1), "{said}");
    for line in [
        "src/A.antt: module `l.A` (imported) met a limit (step-limit)\n",
        "src/C.antt: module `l.C` (imported) met a limit (step-limit)\n",
        "src/W.antt: module `l.W` (imported) has errors\n",
        "; not accepted: 1 imported module has errors, 2 imported modules met a limit (named above)",
    ] {
        assert!(said.contains(line), "no {line:?} in: {said}");
    }
}

/// `big` outgrows a memory limit of 1MiB, and the rest of the module does not.
const HEAVY: &str = "pub data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\n\
    infixl 6 ◌+◌\nabbrev pub ◌+◌ : ℕ → ℕ → ℕ\nzero + n = n\nsuc m + n = suc (m + n)\n\n\
    abbrev pub double : ℕ → ℕ\ndouble zero = zero\ndouble (suc n) = suc (suc (double n))\n\n\
    abbrev pub ten : ℕ\nten = suc (suc (suc (suc (suc (suc (suc (suc (suc (suc zero)))))))))\n\n\
    abbrev pub x : ℕ\nx = double (double (double (double (double (double (double (double (double (double (double (double ten)))))))))))\n\n\
    abbrev pub T : Type 0\nT = Id {0} ℕ (double x) (x + x)\n\n\
    abbrev pub big : T\nbig = refl\n";

/// A heavy lemma with users, the ordinary shape: one module meets the limit, and those above it only wait on it: declarations of theirs were skipped, and that is
/// what is said of them. "errors" is said of no import, above a verdict's line which says that nothing was found wrong.
#[test]
fn an_import_that_only_waits_on_one_at_a_limit_is_said_to_wait() {
    let modules = [
        ("Hv", HEAVY),
        (
            "W",
            "from l.Hv use T, big\n\nabbrev pub uses : T\nuses = big\n",
        ),
        (
            "Mid",
            "from l.Hv use T\nfrom l.W use uses\n\nabbrev pub again : T\nagain = uses\n",
        ),
        (
            "Top",
            "from l.Mid use again\n\nabbrev pub t : Type 1\nt = Type 0\n",
        ),
    ];
    let (code, said) = check(
        "waits",
        &modules,
        &["--memory-limit", "1MiB", "src/Top.antt"],
    );
    assert_eq!(code, Some(3), "{said}");
    for line in [
        "src/Hv.antt: module `l.Hv` (imported) met a limit (memory-limit)\n",
        "src/W.antt: module `l.W` (imported) has declarations skipped because of other modules\n",
        "src/Mid.antt: module `l.Mid` (imported) has declarations skipped because of other modules\n",
        "; not accepted: 1 imported module met a limit, 2 imported modules have declarations skipped because of other modules (named above)",
        "verdict memory-limit: nothing here was found wrong",
    ] {
        assert!(said.contains(line), "no {line:?} in: {said}");
    }
    assert!(
        !said.contains("has errors") && !said.contains("have errors"),
        "{said}"
    );
    // (PREMISE: with room the same texts are accepted)
    let (code, said) = check("waits-room", &modules, &["src/Top.antt"]);
    assert_eq!(code, Some(0), "{said}");
}

/// So also where what it waits on has an error: the error is said of the module that has it.
#[test]
fn an_import_that_only_waits_on_one_with_an_error_is_said_to_wait() {
    let modules = [
        (
            "A",
            "pub data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev pub wrong : ℕ\nwrong = ℕ\n",
        ),
        (
            "W",
            "from l.A use ℕ, wrong\n\nabbrev pub uses : ℕ\nuses = wrong\n",
        ),
        (
            "Top",
            "from l.W use uses\n\nabbrev pub t : Type 1\nt = Type 0\n",
        ),
    ];
    let (code, said) = check("waits-on-an-error", &modules, &["src/Top.antt"]);
    assert_eq!(code, Some(1), "{said}");
    for line in [
        "src/A.antt: module `l.A` (imported) has errors\n",
        "src/W.antt: module `l.W` (imported) has declarations skipped because of other modules\n",
        "; not accepted: 1 imported module has errors, 1 imported module has declarations skipped because of other modules (named above)",
    ] {
        assert!(said.contains(line), "no {line:?} in: {said}");
    }
}

/// The heavy lemma's module, two that wait on it one above the other, and a module above them that uses nothing of theirs.
const WAITING_ON_A_LIMIT: [(&str, &str); 4] = [
    ("Hv", HEAVY),
    (
        "W",
        "from l.Hv use T, big\n\nabbrev pub uses : T\nuses = big\n",
    ),
    (
        "Mid",
        "from l.Hv use T\nfrom l.W use uses\n\nabbrev pub again : T\nagain = uses\n",
    ),
    (
        "Top",
        "from l.Mid use again\n\nabbrev pub t : Type 1\nt = Type 0\n",
    ),
];

/// The `"verdict"` of module `l.NAME`'s entry in a report's `"modules"`.
fn entry(doc: &serde_json::Value, name: &str) -> String {
    let modules = doc["modules"].as_array().expect("modules");
    let m = (modules.iter().find(|m| m["name"] == format!("l.{name}")))
        .unwrap_or_else(|| panic!("no entry for l.{name}"));
    m["verdict"].as_str().expect("a verdict").to_string()
}

/// A module that only waits has one verdict, whoever asks: as the file that `antt report` is asked about, in its entry in the report of a file above it, and in its entry in the project's
/// report. So where it waits on a limit; on an error; and on a limit while it also reaches a module with an error
/// that it does not use: the class is read over all that is below, as a file's is. The modules that it waits on, with nothing wrong below them, have one verdict too.
#[test]
fn a_module_that_only_waits_has_one_verdict_whoever_asks() {
    let wrong = "pub data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev pub fine : ℕ\nfine = zero\n\nabbrev pub wrong : ℕ\nwrong = ℕ\n";
    let on_an_error = [
        ("A", wrong),
        (
            "W",
            "from l.A use ℕ, wrong\n\nabbrev pub uses : ℕ\nuses = wrong\n",
        ),
        (
            "Top",
            "from l.W use uses\n\nabbrev pub t : Type 1\nt = Type 0\n",
        ),
    ];
    let on_both = [
        ("Hv", HEAVY),
        ("A", wrong),
        (
            "W",
            "from l.Hv use T, big\nfrom l.A use ℕ as N, fine\n\nabbrev pub uses : T\nuses = big\n\nabbrev pub f : N\nf = fine\n",
        ),
        (
            "Top",
            "from l.W use uses\n\nabbrev pub t : Type 1\nt = Type 0\n",
        ),
    ];
    let limit = &["--memory-limit", "1MiB"][..];
    for (tag, modules, expected) in [
        (
            "one-limit",
            &WAITING_ON_A_LIMIT[..],
            &[
                ("Hv", "memory-limit"),
                ("W", "memory-limit"),
                ("Mid", "memory-limit"),
            ][..],
        ),
        (
            "one-error",
            &on_an_error,
            &[("A", "rejected:user"), ("W", "rejected:user")],
        ),
        (
            "one-both",
            &on_both,
            &[
                ("Hv", "memory-limit"),
                ("A", "rejected:user"),
                ("W", "rejected:user"),
            ],
        ),
    ] {
        let asked = |what: &str| report(tag, modules, &[limit, &[what]].concat()).1;
        let (from_above, project) = (asked("src/Top.antt"), asked("."));
        for &(name, verdict) in expected {
            let itself = asked(&format!("src/{name}.antt"));
            assert_eq!(itself["verdict"], verdict, "{tag}: {name}");
            assert_eq!(entry(&from_above, name), verdict, "{tag}: {name}");
            assert_eq!(entry(&project, name), verdict, "{tag}: {name}");
        }
    }
}

/// Every other entry is of the module's own declarations alone, which is another rule than the file's: a file's verdict covers all that the file reaches. So the two differ, on purpose,
/// for a module that is accepted over a failing module which it does not use, and for a module that is itself at a limit over an error of the user's.
#[test]
fn an_entry_that_has_a_verdict_of_its_own_does_not_cover_what_is_below() {
    let heavy_over_an_error = format!("from l.A use fine\n\n{HEAVY}");
    let modules = [
        (
            "A",
            "pub data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev pub fine : ℕ\nfine = zero\n\nabbrev pub wrong : ℕ\nwrong = ℕ\n",
        ),
        ("Hv", &*heavy_over_an_error),
        // (one that waits on `Hv`, so that `Hv` is looked at from above: it keeps its own verdict all the same)
        (
            "W",
            "from l.Hv use T, big\n\nabbrev pub uses : T\nuses = big\n",
        ),
        (
            "Top",
            "from l.Hv use T\n\nabbrev pub t : Type 1\nt = Type 0\n",
        ),
    ];
    let asked = |what: &str| report("own", &modules, &["--memory-limit", "1MiB", what]).1;
    let project = asked(".");
    for (name, in_its_entry, as_the_file) in [
        ("Top", "accepted", "rejected:user"),
        ("Hv", "memory-limit", "rejected:user"),
    ] {
        assert_eq!(entry(&project, name), in_its_entry, "{name}");
        let itself = asked(&format!("src/{name}.antt"));
        assert_eq!(itself["verdict"], as_the_file, "{name}");
    }
    assert_eq!(entry(&project, "W"), "rejected:user");
}

/// A project's tally counts a module that itself met a limit apart from those with errors, in the words of `antt check DIR` and in the numbers of `antt report DIR`. The two counts
/// together are the modules that are not accepted. A module that only waits is counted with errors.
#[test]
fn a_projects_tally_counts_a_module_at_a_limit_apart() {
    let limit = &["--memory-limit", "1MiB", "-j", "1", "."][..];
    // (the library's root, `src/Lib.antt`, is a module too)
    let waiting =
        "of these 2 with no error of their own, only declarations skipped because of other modules";
    let (code, said) = check("tally", &WAITING_ON_A_LIMIT, limit);
    assert_eq!(code, Some(3), "{said}");
    for words in [
        &format!("library `l`: 5 module(s) (2 with errors, {waiting}; 1 at a limit), "),
        "checked together: 5 module(s), 2 with errors, 1 at a limit, ",
    ] {
        assert!(said.contains(words), "no {words:?} in: {said}");
    }
    // beside a module with an error of its own
    let mut with_an_error = WAITING_ON_A_LIMIT.to_vec();
    with_an_error.push(("Bad", "abbrev pub b : Type 1\nb = nowhere\n"));
    let (code, said) = check("tally-error", &with_an_error, limit);
    assert_eq!(code, Some(1), "{said}");
    for words in [
        &format!("library `l`: 6 module(s) (3 with errors, {waiting}; 1 at a limit), "),
        "checked together: 6 module(s), 3 with errors, 1 at a limit, ",
    ] {
        assert!(said.contains(words), "no {words:?} in: {said}");
    }
    let (code, doc) = report("tally-json", &with_an_error, limit);
    assert_eq!(code, Some(1));
    for sums in [&doc["sums"], &doc["libraries"][0]["sums"]] {
        assert_eq!(
            (&sums["modules_with_errors"], &sums["modules_at_a_limit"]),
            (&serde_json::json!(3), &serde_json::json!(1)),
            "{sums}"
        );
    }
    assert_eq!(doc["libraries"][0]["sums"]["modules_only_waiting"], 2);
    let accepted = |m: &&serde_json::Value| {
        m["verdict"]
            .as_str()
            .is_some_and(|v| v.starts_with("accepted"))
    };
    let modules = doc["modules"].as_array().expect("modules");
    assert_eq!(modules.iter().filter(|m| !accepted(m)).count(), 3 + 1);
}

/// A module that a limit STOPS is counted at a limit too, and among those that stopped; and one that stands in a dependency which is itself checked is counted once, as its library's own.
#[test]
fn a_module_that_a_limit_stops_is_counted_once_and_at_a_limit() {
    let dir = std::env::temp_dir().join(format!(
        "antt-import-at-a-limit-stopped-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    for folder in ["app", "base"] {
        std::fs::create_dir_all(dir.join(folder)).expect("a folder");
    }
    let project = r#"{"name": "app", "src": "app", "mounts": {"base": "base"}}"#;
    common::lay_project(&dir, project);
    // (nested deeper than the parser's stack can follow)
    let deep = format!(
        "abbrev pub n : Type 1\nn = {}Type 0{}\n",
        "(".repeat(3_000_000),
        ")".repeat(3_000_000)
    );
    common::write(dir.join("base/A.antt"), &deep).expect("written");
    let uses = "from base.A use n\n\nabbrev pub m : Type 1\nm = n\n";
    common::write(dir.join("app/Main.antt"), uses).expect("written");
    let antt = |command: &str| {
        (Command::new(common::antt_program()).current_dir(&dir))
            .args([command, "--no-cache", "-j", "1", "."])
            .output()
            .expect("antt runs")
    };
    let (check, report) = (antt("check"), antt("report"));
    let _ = std::fs::remove_dir_all(&dir);
    let said = String::from_utf8_lossy(&check.stderr);
    assert_eq!(check.status.code(), Some(3), "{said}");
    // (`app.Main` stops at its `use` line, for want of a module that a limit stopped)
    let last = ", 2 at a limit (2 stopped before the end, so the counts may fall short), ";
    assert!(said.contains(last), "{said}");
    assert!(
        !said.contains("with errors") && !said.contains("among the dependencies"),
        "{said}"
    );
    let doc: serde_json::Value = serde_json::from_slice(&report.stdout).expect("a document");
    let sums = &doc["sums"];
    for (key, n) in [
        ("modules_with_errors", 0),
        ("modules_at_a_limit", 2),
        ("modules_stopped_early", 2),
        ("modules_with_errors_among_dependencies", 0),
        ("modules_at_a_limit_among_dependencies", 0),
    ] {
        assert_eq!(sums[key], n, "{key}: {sums}");
    }
}
