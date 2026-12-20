// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! `docs/callers-example` shows what the callers of a declaration see while its proof is a hole, and once it is filled.
//! The header of its `src/Callers.antt` has a table of what antt reports in three cases. This test runs each case on a
//! copy of the project and holds the table to what antt says.
//!
//! Why it is here: one declaration of the example has a hole on purpose, and one caller is wrong by its type on purpose,
//! so the project can never be admitted in full, which is what the project gate asks of a project (`project_gate.rs`).
//! The gate leaves it to this test.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

mod common;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("antt's folder")
}

/// A copy of `docs/callers-example` that the test may write to, with a cache of its own. It differs from the project as
/// shipped only in how its project file reaches the library.
struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    fn new() -> Scratch {
        let shipped = root().join("docs/callers-example");
        let dir = option_env!("CARGO_TARGET_TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join(format!("antt-callers-example-{}", common::unique()));
        std::fs::create_dir_all(dir.join("src")).expect("directories");
        // (copied as they are: the root module's `mod` line is part of what is shipped)
        for file in ["src/Lib.antt", "src/Callers.antt"] {
            std::fs::copy(shipped.join(file), dir.join(file)).expect("a source of the example");
        }
        let project = std::fs::read_to_string(shipped.join("antt-project.json")).expect("a file");
        let mut project: serde_json::Value = serde_json::from_str(&project).expect("JSON");
        assert_eq!(project["mounts"]["std"], "../../lib");
        project["mounts"]["std"] = serde_json::json!(root().join("lib"));
        std::fs::write(dir.join("antt-project.json"), project.to_string()).expect("a file");
        Scratch { dir }
    }

    /// `antt check` of the copy's `src/Callers.antt`, with `flags` before the file: (the exit status, all that it printed).
    fn check(&self, flags: &[&str]) -> (Option<i32>, String) {
        let out: Output = Command::new(common::antt_program())
            .current_dir(&self.dir)
            .env("ANTT_CACHE_DIR", self.dir.join("cache"))
            .arg("check")
            .args(flags)
            .arg("src/Callers.antt")
            .output()
            .expect("antt runs");
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code(), said)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// What antt says of `caller_at_a` whenever it gets as far as checking it: the caller asks for more than the signature gives.
const MISMATCH: &str = "TypeMismatch: expected type `a ⊓ u ≡ a`, but this has type `u ⊓ u ≡ u` (in `Callers.caller_at_a`)";

#[test]
fn the_callers_see_what_the_example_s_table_says() {
    let copy = Scratch::new();
    let header = std::fs::read_to_string(copy.dir.join("src/Callers.antt")).expect("the example");
    // the table's three rows, by the words that this test holds them to
    for row in [
        "| Leave ?rest (no --allow-holes) | both callers DependsOnUnadmitted",
        "| Leave ?rest (--allow-holes)    | caller_at_u admitted; caller_at_a TypeMismatch",
        "| Fill ?rest with hu u           | caller_at_u admitted; caller_at_a TypeMismatch",
    ] {
        assert!(
            header.contains(row),
            "the example's table lost a row: {row}"
        );
    }

    // row 1: the hole stops both callers, and neither is checked
    let (status, said) = copy.check(&[]);
    assert_eq!(status, Some(1), "{said}");
    assert!(
        said.contains("goal ?rest in `Callers.unit_right₂`"),
        "{said}"
    );
    assert!(
        said.contains(
            "DependsOnUnadmitted: 2 declarations that depend on `Callers.unit_right₂`, which has holes, were not checked: \
             Callers.caller_at_u, Callers.caller_at_a"
        ),
        "{said}"
    );
    assert!(!said.contains("TypeMismatch"), "{said}");
    assert!(
        said.contains(": 1 declaration(s) admitted, 2 rejected, 1 with holes"),
        "{said}"
    );

    // row 2: by its signature alone the holed declaration carries the caller that asks no more of it, and not the other
    let (status, said) = copy.check(&["--allow-holes"]);
    assert_eq!(status, Some(1), "{said}");
    assert!(
        said.contains("goal ?rest in `Callers.unit_right₂`"),
        "{said}"
    );
    assert!(said.contains(MISMATCH), "{said}");
    assert!(!said.contains("caller_at_u"), "{said}");
    assert!(
        said.contains(": 2 declaration(s) admitted, 1 rejected, 1 with holes"),
        "{said}"
    );

    // row 3: with the proof filled in, the same caller is refused in the same words
    assert_eq!(header.matches("hu = ?rest").count(), 1);
    let filled = header.replace("hu = ?rest", "hu = hu u");
    std::fs::write(copy.dir.join("src/Callers.antt"), filled).expect("a file");
    let (status, said) = copy.check(&[]);
    assert_eq!(status, Some(1), "{said}");
    assert!(!said.contains("?rest"), "{said}");
    assert!(said.contains(MISMATCH), "{said}");
    assert!(!said.contains("caller_at_u"), "{said}");
    assert!(
        said.contains(": 3 declaration(s) admitted, 1 rejected, 0 with holes"),
        "{said}"
    );
}
