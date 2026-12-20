// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! 'port' runs Agda and then writes modules, whose 'use' paths begin with the name that antt-project.json gives
//! the library. This runs the built program, since the order of the two is `main`'s.

use std::process::Command;

/// With no project file beside the output folder, 'port' says so and Agda is never started: a dump of a large
/// library takes long, and its end is no time to learn that a file was missing from the start.
#[test]
fn port_asks_for_the_project_file_before_it_runs_agda() {
    let dir = std::env::temp_dir().join(format!("agda2antt-first-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("l.agda-lib"), "name: l\ninclude: .\n").unwrap();
    std::fs::write(dir.join("M.agda"), "").unwrap();
    // a stand-in for Agda, which leaves a mark when it is started: a shell script, and on Windows, which has no `sh`,
    // a batch file
    let (agda, mark) = (
        dir.join(if cfg!(windows) { "agda.bat" } else { "agda" }),
        dir.join("agda-was-started"),
    );
    let script = match cfg!(windows) {
        true => format!(
            "@echo off\r\ntype nul > \"{}\"\r\nexit /b 1\r\n",
            mark.display()
        ),
        false => format!("#!/bin/sh\ntouch '{}'\nexit 1\n", mark.display()),
    };
    std::fs::write(&agda, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&agda, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let port = || {
        let out = Command::new(env!("CARGO_BIN_EXE_agda2antt"))
            .arg("port")
            .arg("--agda")
            .arg(&agda)
            .arg("--library")
            .arg(dir.join("l.agda-lib"))
            .arg("--work")
            .arg(dir.join("work"))
            .arg("--out")
            .arg(dir.join("src"))
            .arg("M")
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let (ok, said) = port();
    assert!(!ok && said.contains("antt-project.json"), "{said}");
    assert!(!mark.exists(), "Agda was started: {said}");
    // (the control: with the file there the stand-in is started, so the mark would have shown it)
    let project = r#"{"name": "l"}"#;
    std::fs::write(dir.join("antt-project.json"), project).unwrap();
    let (ok, said) = port();
    assert!(!ok && mark.exists(), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}
