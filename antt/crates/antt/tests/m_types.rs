// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! `std.M`, the M-type of a container, seen from another library: through the built binary, over the real
//! `lib`. A client has its operations and lemmas, and cannot unfold the construction. The texts are the files of
//! `tests/m_types/`. (They are no fixture library: the oracles that run over `fixtures/surface/libraries/` copy each tree by itself.)

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A module of the scratch library, and what `antt report` is to say of it.
struct Module {
    name: &'static str,
    text: &'static str,
    /// the kind of the refusal that ends the file before any declaration is read, if one does
    stopped: Option<&'static str>,
    declarations: usize,
    /// each declaration that is not admitted, with its first error's kind
    not_admitted: &'static [(&'static str, &'static str)],
}

/// Three clients that are admitted by the interface alone, then seven texts that are refused; each file's first lines say what it shows.
const MODULES: [Module; 10] = [
    Module {
        name: "Stream",
        text: include_str!("m_types/Stream.antt"),
        stopped: None,
        declarations: 19,
        not_admitted: &[],
    },
    Module {
        name: "Held",
        text: include_str!("m_types/Held.antt"),
        stopped: None,
        declarations: 39,
        not_admitted: &[],
    },
    Module {
        name: "Indexed",
        text: include_str!("m_types/Indexed.antt"),
        stopped: None,
        declarations: 15,
        not_admitted: &[],
    },
    Module {
        name: "OutHoldIsNoRefl",
        text: include_str!("m_types/OutHoldIsNoRefl.antt"),
        stopped: None,
        declarations: 1,
        not_admitted: &[("out-hold-refl", "TypeMismatch")],
    },
    Module {
        name: "LooksInside",
        text: include_str!("m_types/LooksInside.antt"),
        stopped: None,
        declarations: 2,
        not_admitted: &[("unfolds", "Scope"), ("reads", "ExpectedRecord")],
    },
    Module {
        name: "NamesTheConstruction",
        text: include_str!("m_types/NamesTheConstruction.antt"),
        stopped: Some("Scope"),
        declarations: 0,
        not_admitted: &[],
    },
    Module {
        name: "WrongStop",
        text: include_str!("m_types/WrongStop.antt"),
        stopped: None,
        declarations: 2,
        not_admitted: &[("wrong", "TypeMismatch")],
    },
    Module {
        name: "WrongSystem",
        text: include_str!("m_types/WrongSystem.antt"),
        stopped: None,
        declarations: 2,
        not_admitted: &[("wrong", "TypeMismatch")],
    },
    Module {
        name: "OneSquareTwice",
        text: include_str!("m_types/OneSquareTwice.antt"),
        stopped: None,
        declarations: 1,
        not_admitted: &[("one-sided", "TypeMismatch")],
    },
    Module {
        name: "WrongChild",
        text: include_str!("m_types/WrongChild.antt"),
        stopped: None,
        declarations: 1,
        not_admitted: &[("wrong-child", "TypeMismatch")],
    },
];

#[test]
fn clients_go_by_the_interface_alone_and_the_controls_are_refused() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    // a project of its own beside the library
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("m-types-{}", std::process::id()));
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
        let not_admitted: Vec<(&str, &str)> = (declarations.iter())
            .filter(|d| d["status"] != "admitted")
            .map(|d| {
                let whole = d["name"].as_str().expect("a name");
                let kind = d["errors"][0]["kind"].as_str().unwrap_or("no error");
                (whole.rsplit('.').next().unwrap(), kind)
            })
            .collect();
        assert_eq!(
            (
                report["stopped"]["kind"].as_str(),
                declarations.len(),
                &not_admitted[..]
            ),
            (m.stopped, m.declarations, m.not_admitted),
            "{}",
            m.name
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
