// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! Where `antt check` keeps its cache when `ANTT_CACHE_DIR` does not say: `$XDG_CACHE_HOME/antt`,
//! else `$HOME/.cache/antt`, and on Windows `%LOCALAPPDATA%\antt\cache` before the last
//! (docs/packaging.md §4.3a "Where"). Each test runs the real binary with the variables set to
//! folders of its own and looks at which folder the cache files appear in.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// The end of a scratch folder's name that no other call in this process gets. (`tests/common` is
/// not used: parts of it do not build on Windows, and this test should run there.)
fn unique() -> String {
    static CALLS: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}",
        std::process::id(),
        CALLS.fetch_add(1, Ordering::Relaxed)
    )
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for e in std::fs::read_dir(from).expect("read_dir").flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_dir(&p, &q);
        } else {
            std::fs::copy(&p, &q).expect("copy");
        }
    }
}

/// A scratch folder holding a small library (`lib`) and the folders for the variables. Gone when dropped.
struct Place {
    base: PathBuf,
}

impl Place {
    fn new(tag: &str) -> Place {
        let base = std::env::temp_dir().join(format!("antt-default-cache-{tag}-{}", unique()));
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        copy_dir(
            &here.join("../../fixtures/surface/libraries/incr"),
            &base.join("lib"),
        );
        Place { base }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.base.join(name)
    }

    /// `antt check` of the library, with the variables that choose the cache folder set to `set` and no other of them set.
    fn check(&self, set: &[(&str, &Path)]) {
        let mut antt = Command::new(env!("CARGO_BIN_EXE_antt"));
        for var in ["ANTT_CACHE_DIR", "XDG_CACHE_HOME", "HOME", "LOCALAPPDATA"] {
            antt.env_remove(var);
        }
        let out = (antt.envs(set.iter().copied()))
            .env_remove("ANTT_CACHE_DEBUG")
            .env_remove("XDG_RUNTIME_DIR")
            .current_dir(self.at("lib"))
            .arg("check")
            .arg(".")
            .output()
            .expect("antt runs");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{err}");
    }

    /// Whether `folder` holds the files of a cache: the record packs that a check of a library writes.
    fn is_a_cache(&self, folder: &Path) -> bool {
        std::fs::read_dir(folder.join("records")).is_ok_and(|mut held| held.next().is_some())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// `ANTT_CACHE_DIR` wins over every other variable, on every system: only its folder gets a cache.
#[test]
fn the_cache_variable_beats_the_defaults() {
    let p = Place::new("variable");
    let (set, xdg, home, local) = (p.at("set"), p.at("xdg"), p.at("home"), p.at("local"));
    p.check(&[
        ("ANTT_CACHE_DIR", &set),
        ("XDG_CACHE_HOME", &xdg),
        ("HOME", &home),
        ("LOCALAPPDATA", &local),
    ]);
    assert!(p.is_a_cache(&set));
    for other in [&xdg, &home, &local] {
        assert!(!other.exists(), "{}", other.display());
    }
}

/// `XDG_CACHE_HOME` still comes before the default of the system, on Windows too.
#[test]
fn the_xdg_variable_beats_the_default() {
    let p = Place::new("xdg");
    let (xdg, home, local) = (p.at("xdg"), p.at("home"), p.at("local"));
    p.check(&[
        ("XDG_CACHE_HOME", &xdg),
        ("HOME", &home),
        ("LOCALAPPDATA", &local),
    ]);
    assert!(p.is_a_cache(&xdg.join("antt")));
    for other in [&home, &local] {
        assert!(!other.exists(), "{}", other.display());
    }
}

/// With no variable of antt's own, Windows uses `%LOCALAPPDATA%\antt\cache` even when `HOME` is set (Git Bash sets it), and leaves
/// a cache that an earlier antt made under `HOME` alone: not read, not moved, not deleted.
#[cfg(windows)]
#[test]
fn windows_defaults_to_local_app_data() {
    let p = Place::new("local");
    let (home, local) = (p.at("home"), p.at("local"));
    let old = home.join(".cache").join("antt");
    std::fs::create_dir_all(&old).expect("mkdir");
    std::fs::write(old.join("left-by-an-earlier-run.oantt"), "old").expect("write");
    p.check(&[("HOME", &home), ("LOCALAPPDATA", &local)]);
    assert!(p.is_a_cache(&local.join("antt").join("cache")));
    assert_eq!(std::fs::read_dir(&old).expect("kept").count(), 1);
    assert_eq!(
        std::fs::read(old.join("left-by-an-earlier-run.oantt")).expect("kept"),
        b"old"
    );
}

/// With `HOME` unset and `LOCALAPPDATA` set, Windows has a cache (it had none before); with
/// neither usable it falls back to `HOME` and, with nothing, runs with no cache and still passes.
#[cfg(windows)]
#[test]
fn windows_needs_no_home() {
    let p = Place::new("no-home");
    let local = p.at("local");
    p.check(&[("LOCALAPPDATA", &local)]);
    assert!(p.is_a_cache(&local.join("antt").join("cache")));
    let (home, empty) = (p.at("home"), PathBuf::new());
    p.check(&[("HOME", &home), ("LOCALAPPDATA", &empty)]);
    assert!(p.is_a_cache(&home.join(".cache").join("antt")));
    p.check(&[]);
}

/// Elsewhere the default is `$HOME/.cache/antt`, and `LOCALAPPDATA` means nothing.
#[cfg(not(windows))]
#[test]
fn elsewhere_defaults_to_home_dot_cache() {
    let p = Place::new("home");
    let (home, local) = (p.at("home"), p.at("local"));
    p.check(&[("HOME", &home), ("LOCALAPPDATA", &local)]);
    assert!(p.is_a_cache(&home.join(".cache").join("antt")));
    assert!(!local.exists(), "{}", local.display());
}
