// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! A record's `open` line and the cache: it comes back with a module's cached file, and whoever looked through a parent is looked at again
//! when it comes, moves, turns private or goes. One cache goes through a row of such edits, and after each what is said with the cache is held to what is said without.

mod common;

use std::path::Path;
use std::process::Command;

/// The module `A`: `R` has two fields, each of a record with a field `x`, and `r` is its body.
fn a(r: &str) -> String {
    format!(
        "pub data N : Type 0 where\n  z : N\n\npub data M : Type 0 where\n  y : M\n\npub record S : Type 0 where\n  pub x : N\n\n\
         pub record T : Type 0 where\n  pub x : M\n\npub record R : Type 0 where\n  {r}\n"
    )
}

const B: &str = "from p.A use N, R\n\npub record Q : Type 0 where\n  pub r : R\n  pub open r use *\n\npub near : R → N\nnear c = c.x\n\n\
                 pub data Of (n : N) : Type 0 where\n\npub record Bare : Type 0 where\n  pub r : R\n  pub open r use *\n  pub bare : Of x\n  pub dotted : Of s.x\n";
const C: &str = "from p.A use N\nfrom p.B use Q\n\ndata At (n : N) : Type 0 where\n\nfar : Q → N\nfar c = c.x\n\nshown : (c : Q) → At c.r.s.x\nshown c = ?\n";

fn all_that_is_said(dir: &Path, file: &str, with_the_cache: bool) -> String {
    let mut antt = Command::new(common::antt_program());
    antt.env("ANTT_CACHE_DIR", dir.join("cache"));
    antt.args(["check", "--allow-holes"]);
    if !with_the_cache {
        antt.arg("--no-cache");
    }
    let out = antt.arg(file).current_dir(dir).output().expect("it runs");
    common::said(&out.stdout) + &common::said(&out.stderr)
}

/// The goals and the refusals.
fn said(dir: &Path, file: &str, with_the_cache: bool) -> String {
    let all = all_that_is_said(dir, file, with_the_cache);
    assert!(!all.contains("panicked"), "{all}");
    let kept = |l: &&str| l.contains('⊢') || l.contains("Mismatch") || l.contains("Scope");
    all.lines().filter(kept).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_parent_comes_moves_and_goes_under_one_cache() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("opened-field-cache");
    _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).expect("a folder");
    let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).expect("written");
    write("antt-project.json", r#"{"name":"p"}"#);
    write("src/Lib.antt", "pub mod A\npub mod B\npub mod C\n");
    write("src/B.antt", B);
    write("src/C.antt", C);
    let s = "pub s : S\n  pub open s use *\n  pub t : T";
    for (r, goal) in [
        (s, Some("⊢ At c.x")),
        ("pub t : T\n  pub open t use *\n  pub s : S", None),
        (
            "pub s : S\n  pub open s use x\n  pub t : T",
            Some("⊢ At c.x"),
        ),
        ("pub s : S\n  open s use *\n  pub t : T", None),
        ("pub s : S\n  pub t : T", None),
        (s, Some("⊢ At c.x")),
    ] {
        write("src/A.antt", &a(r));
        // (`A` first, so that the others take it from the cache)
        for file in [
            "src/A.antt",
            "src/B.antt",
            "src/C.antt",
            "src/C.antt",
            "src",
        ] {
            let (with, without) = (said(&dir, file, true), said(&dir, file, false));
            assert_eq!(with, without, "{r:?} {file}");
            match (file, goal) {
                ("src/C.antt", Some(goal)) => assert_eq!(with.trim(), goal, "{r:?}"),
                ("src/B.antt", None) => {
                    let both = with.contains("Mismatch") && with.contains("`Bare`");
                    assert!(both, "{r:?}: {with}");
                }
                ("src/B.antt", Some(_)) => assert!(with.is_empty(), "{r:?}: {with}"),
                _ => {}
            }
        }
    }
    // (`s.x` might have been a path, and its module has a cached file all the same)
    let all = all_that_is_said(&dir, "src", true);
    let b = all.lines().find(|l| l.starts_with("src/B.antt"));
    assert!(b.is_some_and(|b| b.contains("unchanged")), "{all}");
}
