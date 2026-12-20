// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! What both test programs use.

use std::path::PathBuf;

/// An empty folder that goes when this is dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Scratch {
        let at = std::env::temp_dir().join(format!("antt-core-{tag}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).expect("a folder");
        Scratch(at)
    }

    /// Writes `bytes` at `path` in the folder. The result is the whole path.
    pub fn put(&self, path: &str, bytes: impl AsRef<[u8]>) -> String {
        let at = self.0.join(path);
        std::fs::create_dir_all(at.parent().expect("a folder")).expect("a folder");
        std::fs::write(&at, bytes).expect("a file");
        self.at(path)
    }

    pub fn at(&self, path: &str) -> String {
        self.0.join(path).to_str().expect("text").into()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The exit status, and what was printed: standard output, then standard error.
pub fn core(args: &[&str]) -> (i32, String) {
    let program = env!("CARGO_BIN_EXE_antt-core");
    // (the `timeout` of Windows is another program)
    let line = ["timeout", "300", program];
    let line = &line[if cfg!(windows) { 2 } else { 0 }..];
    let run = std::process::Command::new(line[0])
        .args(&line[1..])
        .args(args)
        .output()
        .expect("it runs");
    let said = String::from_utf8([run.stdout, run.stderr].concat()).expect("text");
    (run.status.code().expect("an exit status"), said)
}

/// The kernels a test runs each check under: the proved one too where it
/// runs, the new one alone where it does not.
#[allow(dead_code)] // (the with_elab tests run it all under the judge kernel)
pub fn kernels() -> &'static [&'static str] {
    if antt_core::PROVED_KERNEL_RUNS_HERE {
        &["proved", "new"]
    } else {
        &["new"]
    }
}

/// On one thread, and in the same words on several.
#[track_caller]
pub fn ends(args: &[&str], status: i32, words: &[&str]) {
    let (got, said) = core(args);
    assert_eq!(got, status, "{args:?}:\n{said}");
    if !args.contains(&"-j") {
        let (got, again) = core(&[&["-j", "4"], args].concat());
        assert!(
            got == status && (got == 3 || again == said),
            "{args:?}:\n{again}"
        );
    }
    for it in words {
        assert!(said.contains(it), "{args:?}: no `{it}` in\n{said}");
    }
}
