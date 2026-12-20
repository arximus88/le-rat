// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! The warning of a pattern's variable that is spelled like a constructor of its type, through the command line: its label, the
//! exit status, the kind in `antt report`'s JSON, and, above all, that a run over the cache says it again: from a checked file that is loaded
//! whole, and from a declaration's record where the file has been edited elsewhere.

mod common;

use std::process::Command;

const NAT: &str = "pub data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n";
/// `zero` is imported as `z0` alone, so the nested `zero` binds a variable.
const APP: &str = "from l.Nat use ℕ, suc\nfrom l.Nat use zero as z0\n\nabbrev pub p : ℕ → ℕ\np = elim [ z0 ↦ z0 | suc zero ↦ z0 ]\n";
/// What follows the place.
const SAYS: &str = ": warning: this pattern binds a variable spelled like a constructor: `zero` matches every `ℕ` here";

/// A project in a folder of its own, removed on drop.
struct Project(std::path::PathBuf);

impl Project {
    fn new(tag: &str) -> Project {
        let dir = option_env!("CARGO_TARGET_TMPDIR")
            .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
            .join(format!(
                "antt-like-a-constructor-{tag}-{}",
                std::process::id()
            ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).expect("a directory");
        let project = r#"{"name": "l"}"#;
        common::write(dir.join("antt-project.json"), project).expect("a file");
        common::write(dir.join("src/Nat.antt"), NAT).expect("a file");
        common::write(dir.join("src/App.antt"), APP).expect("a file");
        Project(dir)
    }

    /// The exit status, standard output, and both streams.
    fn antt(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let out = Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", self.0.join("cache"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .expect("antt runs");
        let stdout = common::said(&out.stdout);
        let all = stdout.clone() + &common::said(&out.stderr);
        (out.status.code(), stdout, all)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The places at which the warning is printed. (A check of a folder writes a file's path with `./` before it.)
fn places(all: &str) -> Vec<&str> {
    all.lines()
        .filter_map(|line| line.trim_start_matches("./").split_once(SAYS))
        .map(|(place, _)| place)
        .collect()
}

/// The nested `zero` of [`APP`].
const AT: &str = "src/App.antt:5:26";

#[test]
fn it_is_labeled_a_warning_and_the_text_is_accepted() {
    let p = Project::new("label");
    for args in [
        &["check", "--no-cache", "-j", "1", "."][..],
        &["check", "--no-cache", "src/App.antt"][..],
    ] {
        let (code, _, all) = p.antt(args);
        assert_eq!(code, Some(0), "{args:?}:\n{all}");
        assert_eq!(places(&all), [AT], "{args:?}:\n{all}");
        assert!(
            !all.contains(": note: this pattern binds"),
            "{args:?}:\n{all}"
        );
    }
}

#[test]
fn the_report_gives_it_a_kind() {
    let p = Project::new("json");
    let (code, stdout, all) = p.antt(&["report", "--no-cache", "src/App.antt"]);
    assert_eq!(code, Some(0), "{all}");
    let doc: serde_json::Value = serde_json::from_str(&stdout).expect("JSON");
    assert_eq!(doc["verdict"], "accepted", "{stdout}");
    let notes: Vec<&serde_json::Value> = (doc["declarations"].as_array().expect("a list").iter())
        .flat_map(|d| d["notes"].as_array().expect("a list"))
        .collect();
    assert_eq!(notes.len(), 1, "{stdout}");
    assert_eq!(notes[0]["kind"], "variable-like-a-constructor", "{stdout}");
}

#[test]
fn a_type_that_takes_too_long_is_told_over_the_cache_too() {
    let p = Project::new("dear");
    let app = "from l.Nat use ℕ, zero, suc\n\ndata Side : Type 0 where\n  up : Side\n\nabbrev Slow : ℕ → Type 0\nSlow zero = Side\nSlow (suc n) = Slow n\n\ndata Holder : Type 0 where\n  none : Holder\n  holding : Slow 200000 → Holder\n\nabbrev p : Holder → ℕ\np none = zero\np (holding op) = zero\n";
    let says =
        "warning: this pattern binds a variable at a type that takes too long to compute: `op`";
    let before = "abbrev p : Holder → ℕ\n";
    let edited = app.replace(before, &format!("abbrev q : ℕ\nq = zero\n\n{before}"));
    for (text, at) in [(app, "16:12"), (app, "16:12"), (&edited, "19:12")] {
        common::write(p.0.join("src/App.antt"), text).expect("a file");
        let (code, _, all) = p.antt(&["check", "-j", "1", "."]);
        let told = all.contains(&format!("src/App.antt:{at}: {says}"));
        assert!(code == Some(0) && told, "{all}");
    }
}

#[test]
fn a_run_over_the_cache_says_it_again() {
    let p = Project::new("cache");
    let over_the_cache = &["check", "-j", "1", "."];
    let (code, _, cold) = p.antt(over_the_cache);
    assert_eq!((code, places(&cold)), (Some(0), vec![AT]), "{cold}");
    // the checked file is loaded whole
    let (code, _, warm) = p.antt(over_the_cache);
    assert_eq!((code, places(&warm)), (Some(0), vec![AT]), "{warm}");
    assert!(
        warm.contains(
            "src/App.antt: 1 declaration(s) admitted (unchanged since it was last checked"
        ),
        "PREMISE: App came from the cache:\n{warm}"
    );
    // a declaration is put in BEFORE `p`, which is installed from its record: the warning's place moves with the text, three lines down
    let before = "abbrev pub p : ℕ → ℕ\n";
    let edited = APP.replace(before, &format!("abbrev pub q : ℕ\nq = z0\n\n{before}"));
    common::write(p.0.join("src/App.antt"), edited).expect("a file");
    let (code, _, replayed) = p.antt(over_the_cache);
    assert_eq!(
        (code, places(&replayed)),
        (Some(0), vec!["src/App.antt:8:26"]),
        "{replayed}"
    );
    assert!(
        replayed.contains("installed from"),
        "PREMISE: p was installed from its record:\n{replayed}"
    );
}
