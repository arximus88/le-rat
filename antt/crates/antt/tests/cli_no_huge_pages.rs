// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! A running `antt` has transparent huge pages turned off, however its allocator was built.

#![cfg(target_os = "linux")] // (`/proc`)

mod common;

use std::io::{Read, Write};
use std::process::{Command, Stdio};

#[test]
fn a_running_antt_gets_no_huge_pages() {
    let mut antt = Command::new(common::antt_program())
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("antt starts");
    let ask = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#;
    let mut to = antt.stdin.take().expect("a pipe");
    write!(to, "Content-Length: {}\r\n\r\n{ask}", ask.len()).expect("antt reads");
    // (once it answers, `main` has begun)
    let mut from = antt.stdout.take().expect("a pipe");
    from.read_exact(&mut [0]).expect("antt answers");
    let status = std::fs::read_to_string(format!("/proc/{}/status", antt.id()));
    drop(to);
    antt.wait().expect("antt ends");
    let status = status.expect("the process's status");
    assert!(status.contains("THP_enabled:\t0"), "{status}");
}
