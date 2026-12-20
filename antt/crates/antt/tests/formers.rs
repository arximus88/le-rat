// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! `std.Former`, `Mu` and `Sorted`, and what `std` lets a client unfold, seen from another library: through the built binary, over the real `lib`. The texts are the
//! files of `tests/formers/`.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A module of the scratch library, and what `antt report` is to say of it.
struct Module {
    name: &'static str,
    text: &'static str,
    declarations: usize,
    /// each error: its declaration, and the first word of the clause or record field in which it stands
    errors: &'static [(&'static str, &'static str)],
}

const MODULES: [Module; 6] = [
    Module {
        name: "Uses",
        text: include_str!("formers/Uses.antt"),
        declarations: 41,
        errors: &[],
    },
    Module {
        name: "Controls",
        text: include_str!("formers/Controls.antt"),
        declarations: 7,
        errors: &[
            ("at-an-option", "at-an-option"),
            ("at-a-list", "at-a-list"),
            ("loses", "get-put"),
            ("loses", "put-get"),
            ("doubles", "put-get"),
            ("forgets", "get-put"),
            ("swaps", "get-map"),
        ],
    },
    Module {
        name: "MuUses",
        text: include_str!("formers/MuUses.antt"),
        declarations: 31,
        errors: &[("at-a-variable", "at-a-variable")],
    },
    Module {
        name: "Sealed",
        text: include_str!("formers/Sealed.antt"),
        declarations: 12,
        errors: &[],
    },
    Module {
        name: "SortedUses",
        text: include_str!("formers/SortedUses.antt"),
        declarations: 34,
        errors: &[],
    },
    Module {
        name: "Opens",
        text: include_str!("formers/Opens.antt"),
        declarations: 11,
        errors: &[],
    },
];

#[test]
fn nested_types_are_built_on_formers_and_the_controls_are_refused() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    // a project of its own beside the library
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("formers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let project = format!(
        r#"{{ "name": "scratch", "mounts": {{ "std": "{}" }} }}"#,
        // (slashes: a backslash is no letter of a JSON string)
        root.join("lib").display().to_string().replace('\\', "/"),
    );
    std::fs::write(dir.join("antt-project.json"), project).unwrap();
    let mods: String = (MODULES.iter())
        .map(|m| format!("mod {}\n", m.name))
        .collect();
    std::fs::write(dir.join("src/Lib.antt"), mods).unwrap();
    for m in &MODULES {
        std::fs::write(dir.join(format!("src/{}.antt", m.name)), m.text).unwrap();
    }
    for m in &MODULES {
        // (one cache for them all: the library's modules are elaborated once)
        let out = Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", dir.join("cache"))
            .arg("report")
            .arg(dir.join(format!("src/{}.antt", m.name)))
            .output()
            .expect("antt runs");
        let report: serde_json::Value =
            serde_json::from_slice(&out.stdout).expect("a report is JSON");
        let declarations = report["declarations"].as_array().expect("declarations");
        let mut errors = Vec::new();
        for d in declarations {
            let its = d["errors"].as_array().expect("errors");
            assert_eq!(d["status"] == "admitted", its.is_empty(), "{d}");
            // (1.8 M steps where the type holds whole formers)
            if d["name"] == "two-spellings" {
                assert!(d["steps"]["kernel"].as_u64().unwrap() < 100_000, "{d}");
            }
            for e in its {
                let at = e["span"]["bytes"][0].as_u64().expect("a place") as usize;
                let clause = m.text[..at].rsplit(['\n', ';']).next().unwrap();
                let name = d["name"].as_str().expect("a name");
                errors.push((name, clause.split_whitespace().next().unwrap_or("")));
            }
        }
        assert_eq!(
            (declarations.len(), &errors[..]),
            (m.declarations, m.errors),
            "{}",
            m.name
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
