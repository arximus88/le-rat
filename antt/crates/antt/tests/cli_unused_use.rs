// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! The warnings on a header's `use` lines, through the program `antt`: of a leaf that nothing uses, and of a name that a member covers.
//! Their words and places, for whom they are printed, that a check over the cache repeats them, and that they move no exit status.

mod common;

use std::path::PathBuf;
use std::process::Command;

/// A project's folder, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str, files: &[(&str, &str)]) -> Dir {
        let dir = std::env::temp_dir().join(format!("antt-unused-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, text) in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
            std::fs::write(path, text).expect("written");
        }
        Dir(dir)
    }

    /// `antt` run in the folder over a cache in it: the exit code, and the lines that it printed which hold `warning`.
    fn warnings(&self, args: &[&str]) -> (Option<i32>, Vec<String>) {
        let out = Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", self.0.join("cache"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("antt runs");
        let printed = [&out.stdout, &out.stderr]
            .map(|bytes| common::said(bytes))
            .concat();
        let warnings = (printed.lines().filter(|line| line.contains("warning")))
            .map(|line| line.trim_start_matches("./").to_string())
            .collect();
        (out.status.code(), warnings)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const SAID: &str =
    "is brought in here and nothing in this file uses it: take it off the `use` line";

#[test]
fn an_unused_leaf_is_warned_of_and_refuses_nothing() {
    let dir = Dir::new(
        "leaf",
        &[
            ("antt-project.json", r#"{"name": "lib", "src": "."}"#),
            (
                "Lib.antt",
                "pub mod Low\npub mod Mid\npub mod App\npub mod Many\n",
            ),
            (
                "Low.antt",
                "pub a : Type 1\na = Type 0\n\npub b : Type 1\nb = Type 0\n",
            ),
            (
                "Mid.antt",
                "from lib.Low use a, b\n\npub m : Type 1\nm = a\n",
            ),
            (
                "Many.antt",
                "from lib.Low use a, b\nuse lib.Mid\nfrom lib.Mid use m as n\nuse lib.Low as L\n\npub y : Type 1\ny = Type 0\n",
            ),
            (
                "App.antt",
                "from lib.Mid use m\nfrom lib.Low use a as other\n\npub t : Type 1\nt = m\n",
            ),
        ],
    );
    let of_mid = format!("Mid.antt:1:21: warning: `b` {SAID}");
    let of_app = format!("App.antt:2:18: warning: `a as other` {SAID}");
    // (a file with more than one gets one line in a folder's check, at the first)
    let of_many = "Many.antt:1:18: warning: 5 names that this file's `use` lines bring in are used by nothing in it: `a`, `b`, `lib.Mid` and 2 more: take them off those lines (`antt check Many.antt` says where)".to_string();
    // the folder: each module's, from nothing and then out of the checked files
    for run in ["from nothing", "over the cache"] {
        let (exit, mut warnings) = dir.warnings(&["check", "."]);
        warnings.sort();
        assert_eq!(
            (exit, warnings),
            (
                Some(0),
                vec![of_app.clone(), of_many.clone(), of_mid.clone()]
            ),
            "{run}"
        );
    }
    // a file: its own, and not those of what it imports
    for args in [
        &["check", "App.antt"][..],
        &["check", "--no-cache", "App.antt"],
    ] {
        assert_eq!(
            dir.warnings(args),
            (Some(0), vec![of_app.clone()]),
            "{args:?}"
        );
    }
    // (and a line for each leaf)
    let (exit, warnings) = dir.warnings(&["check", "Many.antt"]);
    let leaves: Vec<&str> = (warnings.iter())
        .filter_map(|line| line.split('`').nth(1))
        .collect();
    assert_eq!(
        (exit, leaves),
        (Some(0), vec!["a", "b", "lib.Mid", "m as n", "lib.Low as L"]),
        "{warnings:?}"
    );
}

/// Past five leaves a file is told by lines, and past ten lines by a count.
#[test]
fn many_unused_leaves_are_told_by_lines() {
    let low = "pub a : Type 1\na = Type 0\n\npub b : Type 1\nb = Type 0\n";
    let lines =
        String::from_iter((0..12).map(|k| format!("from lib.Low use a as a{k}, b as b{k}\n")));
    let files = [
        ("antt-project.json", r#"{"name": "lib", "src": "."}"#),
        ("Lib.antt", "pub mod Low\npub mod App\n"),
        ("Low.antt", low),
        ("App.antt", &(lines + "\nx : Type 1\nx = b0\n")),
    ];
    let (exit, warnings) = Dir::new("lines", &files).warnings(&["check", "App.antt"]);
    assert_eq!((exit, warnings.len()), (Some(0), 11), "{warnings:?}");
    assert!(warnings[0].ends_with(&format!("`a as a0` {SAID}")));
    assert!(
        warnings[1]
            .contains(":2:18: warning: nothing in this file uses `a as a1`, `b as b1`: take")
    );
    assert!(warnings[10].contains(":11:18: warning: nothing in this file uses 4 more"));
}

/// The warning of a name that a member covers: its words and place, from nothing and out of the checked file, for a folder and for a file; it moves
/// no exit status, and `antt report` has it as data.
#[test]
fn a_covered_name_is_warned_of_and_refuses_nothing() {
    let dir = Dir::new(
        "covered",
        &[
            ("antt-project.json", r#"{"name": "lib", "src": "."}"#),
            ("Lib.antt", "pub mod R\npub mod App\n"),
            (
                "R.antt",
                "pub data U : Type 0 where\n  u : U\n\npub record R : Type 0 where\n  pub f : U\n\npub f : Type 1\nf = Type 0\n",
            ),
            (
                "App.antt",
                "use lib.R\nfrom lib.R use R\n\npub t : R → R.U\nt = R.f\n",
            ),
        ],
    );
    let of_app = "App.antt:2:16: warning: `R.f` means the member of `R`, not the name of the module `lib.R`, which is brought in as `R` too: for that, write `package.lib.R.f`, or bring the module in `as` another name";
    for args in [
        &["check", "."][..],
        &["check", "."],
        &["check", "App.antt"],
        &["check", "--no-cache", "App.antt"],
    ] {
        assert_eq!(
            dir.warnings(args),
            (Some(0), vec![of_app.to_string()]),
            "{args:?}"
        );
    }
    let out = Command::new(common::antt_program())
        .args(["report", "--no-cache", "App.antt"])
        .current_dir(&dir.0)
        .output()
        .expect("antt runs");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("a report");
    let covered = &report["header_warnings"][0];
    assert_eq!(
        (
            &covered["kind"],
            &covered["spelling"],
            &covered["module"],
            &covered["names"]
        ),
        (
            &serde_json::json!("CoveredName"),
            &serde_json::json!("R"),
            &serde_json::json!("lib.R"),
            &serde_json::json!(["f"])
        ),
        "{report}"
    );
}

/// Where many names are covered, the printed line shows three and counts the others, cold and out of the checked file. `antt report` has every name, for the file
/// and for a module that it imports.
#[test]
fn a_long_list_of_covered_names_is_cut_in_the_line_and_whole_in_the_report() {
    let names: Vec<String> = (10..50).map(|k| format!("f{k}")).collect();
    let fields: String = names.iter().map(|f| format!("  pub {f} : U\n")).collect();
    let definitions: String = (names.iter())
        .map(|f| format!("\npub {f} : Type 1\n{f} = Type 0\n"))
        .collect();
    let dir = Dir::new(
        "covered-many",
        &[
            ("antt-project.json", r#"{"name": "lib", "src": "."}"#),
            ("Lib.antt", "pub mod R\npub mod App\npub mod Above\n"),
            (
                "R.antt",
                &format!(
                    "pub data U : Type 0 where\n  u : U\n\npub record R : Type 0 where\n{fields}{definitions}"
                ),
            ),
            (
                "App.antt",
                "use lib.R\nfrom lib.R use R\n\npub t : R → R.U\nt = R.f10\n",
            ),
            (
                "Above.antt",
                "from lib.App use t\n\npub s : Type 1\ns = Type 0\n",
            ),
        ],
    );
    let begins = "App.antt:2:16: warning: `R.f10`, `R.f11`, `R.f12` and 37 more (";
    for run in ["from nothing", "over the cache"] {
        let (exit, warnings) = dir.warnings(&["check", "App.antt"]);
        let [line] = &warnings[..] else {
            panic!("{run}: {warnings:?}")
        };
        assert_eq!(exit, Some(0), "{run}");
        assert!(
            line.starts_with(begins) && !line.contains("f13") && line.len() < 500,
            "{run}: {line}"
        );
    }
    let report = |file: &str| -> serde_json::Value {
        let out = Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", dir.0.join("cache"))
            .args(["report", file])
            .current_dir(&dir.0)
            .output()
            .expect("antt runs");
        serde_json::from_slice(&out.stdout).expect("a report")
    };
    assert_eq!(
        report("App.antt")["header_warnings"][0]["names"],
        serde_json::json!(names)
    );
    let above = report("Above.antt");
    let app = (above["modules"].as_array().expect("modules").iter())
        .find(|m| m["name"] == "lib.App")
        .unwrap_or_else(|| panic!("{above}"));
    assert_eq!(
        app["header_warnings"][0]["names"],
        serde_json::json!(names),
        "{app}"
    );
}
