// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! The command line over a library (docs/packaging.md §2.2): `antt check` resolves a file's
//! imports through the project file ABOVE it — found from a relative path and a working directory
//! inside the library, not only from absolute paths — reports imported modules' own errors in
//! their files, and exits 1 when an import cycle passes through the file it was given. These go through the real file
//! system and the built binary, which the in-process tests (`antt-elab`'s `tests/modules.rs`) do not.

mod common;

use common::{LibSummary, lib_summary, own};
use std::path::PathBuf;
use std::process::Command;

fn basic() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/surface/libraries/basic")
}

#[test]
fn check_finds_the_project_file_from_inside_the_library() {
    // cwd = …/basic/src/App, argument relative: the project file is two directories UP from cwd
    let out = Command::new(common::antt_program())
        .env(
            "ANTT_CACHE_DIR",
            // (a fresh, private artifact cache per command, under cargo's target tmp dir: the
            // test neither reads another build's artifacts nor depends on which test ran first)
            option_env!("CARGO_TARGET_TMPDIR")
                .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
                .join(format!("antt-test-cache-{}", common::unique())),
        )
        .current_dir(basic().join("src/App"))
        .args(["check", "Main.antt"])
        .output()
        .expect("antt runs");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{err}\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(err.contains("1 declaration(s) admitted"), "{err}");
    // and from the library root with a relative path below it
    let out = Command::new(common::antt_program())
        .env(
            "ANTT_CACHE_DIR",
            // (a fresh, private artifact cache per command, under cargo's target tmp dir: the
            // test neither reads another build's artifacts nor depends on which test ran first)
            option_env!("CARGO_TARGET_TMPDIR")
                .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
                .join(format!("antt-test-cache-{}", common::unique())),
        )
        .current_dir(basic())
        .args(["check", "src/App/Hidden.antt"])
        .output()
        .expect("antt runs");
    assert_eq!(out.status.code(), Some(1));
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("has no `step` that can be named from here: it is private to"),
        "{said}"
    );
}

#[test]
fn a_cycle_through_the_checked_file_is_located() {
    // a two-file cycle through the file given: B's import of A is the cycle, A's import of B then
    // says B has errors; A is not read a second time as its own dependency
    let dir = std::env::temp_dir().join(format!("antt-cycle-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    common::write(dir.join("antt-project.json"), r#"{"name":"c"}"#).unwrap();
    common::write(
        dir.join("src/A.antt"),
        "use c.B\nabbrev pub a : Type 1\na = Type 0\n",
    )
    .unwrap();
    common::write(
        dir.join("src/B.antt"),
        "use c.A\nabbrev pub b : Type 1\nb = Type 0\n",
    )
    .unwrap();
    let out = Command::new(common::antt_program())
        .env(
            "ANTT_CACHE_DIR",
            // (a fresh, private artifact cache per command, under cargo's target tmp dir: the
            // test neither reads another build's artifacts nor depends on which test ran first)
            option_env!("CARGO_TARGET_TMPDIR")
                .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
                .join(format!("antt-test-cache-{}", common::unique())),
        )
        .args(["check"])
        .arg(dir.join("src/A.antt"))
        .output()
        .expect("antt runs");
    assert_eq!(out.status.code(), Some(1));
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(
        stdout.contains("B.antt:1:5: Scope: module `c.A`: import cycle: c.A → c.B → c.A"),
        "{stdout}"
    );
    assert!(
        stdout.contains("A.antt:1:5: Scope: module `c.B`: has errors"),
        "{stdout}"
    );
    assert!(
        !stderr.contains("module `c.A` (imported)"),
        "A must not be its own import: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_library_file_named_prim_is_refused_as_a_module() {
    // `Prim` is the built-in prelude's name, open in every file: a library's `src/Prim.antt` (or
    // anything below `src/Prim/`) could never be imported — `use Prim.…` reads the prelude —
    // so it is refused at its top instead of checked silently, and an import that looked for a
    // user module of that name is told why it found the prelude
    let dir = std::env::temp_dir().join(format!("antt-prim-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src/Prim")).unwrap();
    common::write(dir.join("antt-project.json"), r#"{"name":"p"}"#).unwrap();
    common::write(
        dir.join("src/Prim.antt"),
        "pub data U : Type 0 where\n  u : U\n",
    )
    .unwrap();
    common::write(
        dir.join("src/Prim/Sub.antt"),
        "data W : Type 0 where\n  w : W\n",
    )
    .unwrap();
    common::write(
        dir.join("src/UseIt.antt"),
        "from Prim use U\nabbrev pub x : U\nx = u\n",
    )
    .unwrap();
    let run = |file: &str| {
        let out = Command::new(common::antt_program())
            .env(
                "ANTT_CACHE_DIR",
                // (a fresh, private artifact cache per command, under cargo's target tmp dir: the
                // test neither reads another build's artifacts nor depends on which test ran first)
                option_env!("CARGO_TARGET_TMPDIR")
                    .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
                    .join(format!("antt-test-cache-{}", common::unique())),
            )
            .args(["check"])
            .arg(dir.join(file))
            .output()
            .expect("antt runs");
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).to_string(),
        )
    };
    let (code, stdout) = run("src/Prim.antt");
    assert_eq!(code, Some(2), "{stdout}");
    assert!(
        stdout.contains("Prim.antt:1:1: NoModule: this file lies under library `p`'s `src/` as module `Prim`, which is not a usable module name"),
        "{stdout}"
    );
    let (code, stdout) = run("src/Prim/Sub.antt");
    assert_eq!(code, Some(2), "{stdout}");
    assert!(
        stdout.contains("as module `Prim.Sub`, which is not a usable module name"),
        "{stdout}"
    );
    let (code, stdout) = run("src/UseIt.antt");
    assert_eq!(code, Some(1), "{stdout}");
    assert!(
        stdout.contains(
            "module `Prim` has no `U` that can be named from here (`Prim` is the built-in prelude"
        ),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// One name, one thing, on the real file system. A module whose header says `mod T` cannot also
/// declare a data type `T`, and one whose header says `mod P` cannot declare a record `P`. So no
/// module stands under a data type's name, where the names that antt makes for the type stand (`K.T.ap_c`). The
/// verdict and the sentence are the same whichever file imports the two in whichever order, over an empty cache and
/// over the cache that the other order has filled. A folder named like the data type is no bar while no `mod` line
/// names it: here it holds other files and a core text (`x.core.antt` is no module of a library). The headers are
/// what is tested, so they are written by hand.
#[test]
fn a_type_named_like_a_child_module_has_one_verdict_whatever_the_order_and_the_cache() {
    let dir = std::env::temp_dir().join(format!("antt-one-name-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["src/K/T/∂", "src/M", "src/Free/T/empty"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let types = "data U : Type 0 where\n  u : U\ndata T : Type 0 where\n  c : (f : U) → T\n";
    let root =
        "pub mod K\npub mod K1\npub mod K2\npub mod M\npub mod M1\npub mod M2\npub mod Free\n";
    for (file, text) in [
        ("antt-project.json", r#"{"name":"p"}"#.to_string()),
        ("src/Lib.antt", root.to_string()),
        ("src/K.antt", format!("pub mod T\n{types}")),
        ("src/K/T.antt", "pub mod ∂\n".to_string()),
        ("src/K/T/∂.antt", "pub mod c\n".to_string()),
        (
            "src/K/T/∂/c.antt",
            "abbrev f : Type 1\nf = Type 0\n".to_string(),
        ),
        ("src/K1.antt", "use p.K\nuse p.K.T.∂.c\n".to_string()),
        ("src/K2.antt", "use p.K.T.∂.c\nuse p.K\n".to_string()),
        (
            "src/M.antt",
            "pub mod P\nrecord P : Type 1 where\n  encode : Type 0\n".to_string(),
        ),
        (
            "src/M/P.antt",
            "abbrev encode : Type 1\nencode = Type 0\n".to_string(),
        ),
        ("src/M1.antt", "use p.M\nuse p.M.P\n".to_string()),
        ("src/M2.antt", "use p.M.P\nuse p.M\n".to_string()),
        ("src/Free.antt", types.to_string()),
        ("src/Free/T/empty/notes.txt", "no module here\n".to_string()),
        (
            "src/Free/T/x.core.antt",
            "x : Type 1\nx = Type 0\n".to_string(),
        ),
    ] {
        std::fs::write(dir.join(file), text).unwrap();
    }
    let run = |cache: &str, file: &str| {
        let out = Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", dir.join(cache))
            .args(["check"])
            .arg(dir.join(file))
            .output()
            .expect("antt runs");
        let said = String::from_utf8_lossy(&out.stdout).to_string();
        (
            out.status.code(),
            said + &String::from_utf8_lossy(&out.stderr),
        )
    };
    // (`⋯`: what stands between the kind and the words depends on how long the line is)
    let k = "K.antt:4:6: Scope: ⋯`T` is already a name of this module (a `mod` line declares a child module of that name)";
    let m = "Scope: ⋯`P` is already a name of this module (a `mod` line declares a child module of that name)";
    for (says, files) in [
        (k, ["src/K.antt", "src/K1.antt", "src/K2.antt"]),
        (m, ["src/M.antt", "src/M1.antt", "src/M2.antt"]),
    ] {
        // each over a cache of its own; then all over one cache, forward and backward
        for (n, file) in files.iter().enumerate() {
            let (code, said) = run(&format!("cold-{n}-{}", files[0].len()), file);
            assert_eq!(code, Some(1), "{file}: {said}");
            assert!(
                says.split('⋯').all(|part| said.contains(part)),
                "{file}: {said}"
            );
            assert!(
                !said.contains("Internal") && !said.contains("part-way"),
                "{file}: {said}"
            );
        }
        for file in files.iter().chain(files.iter().rev()) {
            let (code, said) = run("shared", file);
            assert_eq!(code, Some(1), "{file}, warm: {said}");
            assert!(
                says.split('⋯').all(|part| said.contains(part)),
                "{file}, warm: {said}"
            );
            assert!(
                !said.contains("Internal") && !said.contains("part-way"),
                "{file}, warm: {said}"
            );
        }
    }
    // a link to a folder of modules, named like the data type, is no bar either: no `mod` line names it (a check of
    // the whole library refuses the link itself: the test below)
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        std::fs::create_dir_all(dir.join("src/Z")).unwrap();
        std::fs::create_dir_all(dir.join("src/L")).unwrap();
        std::fs::write(
            dir.join("src/Lib.antt"),
            format!("{root}pub mod Z\npub mod L\n"),
        )
        .unwrap();
        std::fs::write(dir.join("src/Z.antt"), "pub mod X\n").unwrap();
        std::fs::write(dir.join("src/Z/X.antt"), "abbrev x : Type 1\nx = Type 0\n").unwrap();
        std::fs::write(dir.join("src/L.antt"), types).unwrap();
        symlink("../Z", dir.join("src/L/T")).unwrap();
        let (code, said) = run("linked", "src/L.antt");
        assert_eq!(code, Some(0), "{said}");
        symlink("..", dir.join("src/Free/T/up")).unwrap();
        symlink("..", dir.join("src/Free/T/again")).unwrap();
        symlink(".", dir.join("src/Free/T/empty/here")).unwrap();
    }
    let (code, said) = run("free", "src/Free.antt");
    assert_eq!(code, Some(0), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// That rule takes nothing from the cache: a module that was checked, accepted and cached is refused by the next, warm,
/// run once its header declares a child module named like one of its data types, and accepted again once
/// the line is gone.
#[test]
fn a_child_module_declared_beside_a_cached_modules_data_type_is_seen_by_a_warm_run() {
    let dir = std::env::temp_dir().join(format!("antt-one-name-warm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src/C")).unwrap();
    let c = "data U : Type 0 where\n  u : U\ndata T : Type 0 where\n  c : (f : U) → T\n";
    for (file, text) in [
        ("antt-project.json", r#"{"name":"p"}"#),
        ("src/Lib.antt", "pub mod C\npub mod Top\n"),
        ("src/C.antt", c),
        ("src/Top.antt", "use p.C\n"),
    ] {
        std::fs::write(dir.join(file), text).unwrap();
    }
    let run = |what: &str| {
        let out = Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", dir.join("cache"))
            .args(["check"])
            .arg(dir.join(what))
            .output()
            .expect("antt runs");
        let said = String::from_utf8_lossy(&out.stdout).to_string();
        (
            out.status.code(),
            said + &String::from_utf8_lossy(&out.stderr),
        )
    };
    let accepted = |when: &str| {
        for what in ["", "src/Top.antt"] {
            let (code, said) = run(what);
            assert_eq!(code, Some(0), "{when}, {what}: {said}");
        }
    };
    let refused = |when: &str| {
        for what in ["", "src/Top.antt", ""] {
            let (code, said) = run(what);
            assert_eq!(code, Some(1), "{when}, {what}: {said}");
            assert!(
                said.contains("`T` is already a name of this module (a `mod` line declares a child module of that name)"),
                "{when}, {what}: {said}"
            );
        }
    };
    accepted("at first");
    for line in ["mod T\n", "pub mod T\n"] {
        std::fs::write(dir.join("src/C/T.antt"), "abbrev f : Type 1\nf = Type 0\n").unwrap();
        std::fs::write(dir.join("src/C.antt"), format!("{line}{c}")).unwrap();
        refused(line);
        std::fs::remove_file(dir.join("src/C/T.antt")).unwrap();
        std::fs::write(dir.join("src/C.antt"), c).unwrap();
        accepted(line);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A module's file stands at its real place under its source root (docs/packaging.md §2.2). What only
/// looks like part of the library is refused aloud, by a check of the library and by an import alike: a
/// symbolic link that leads to anything but a file, and whatever is named `Thm.antt` and is no file. So
/// a library is not reported accepted while a module that an import could name goes unchecked, no
/// file has any number of names, and nothing waits on a FIFO. A link to a regular file is the module
/// its own place names, for the library's check, for a check by its path and for an import. (The headers are
/// written by hand. Each import has every `mod` line that it could ask for, so that the link alone is in its way.)
#[cfg(unix)]
#[test]
fn what_only_looks_like_part_of_a_library_is_refused_aloud() {
    use std::os::unix::fs::symlink;
    let dir = std::env::temp_dir().join(format!("antt-links-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["p/src/Z", "p/src/L", "ext/LL"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let one = "abbrev pub x : Type 1\nx = Type 0\n";
    let data_t = "data T : Type 0 where\n  c : T\n";
    let plain_l = "l : Type 1\nl = Type 0\n";
    for (file, text) in [
        ("p/antt-project.json", r#"{"name":"p"}"#),
        ("p/src/Z.antt", "pub mod X\npub mod D\n"),
        ("p/src/Z/X.antt", one),
        ("p/src/Z/D.antt", data_t),
        ("p/src/L.antt", plain_l),
        ("p/src/Top.antt", ""),
        ("ext/Bad.antt", "abbrev bad : Type 0\nbad = Type 0\n"),
        (
            "ext/Good.antt",
            "use p.Z.X\nabbrev pub x : Type 1\nx = X.x\n",
        ),
        ("ext/Parent.antt", "pub mod T\n"),
        ("ext/LL/T.antt", one),
    ] {
        std::fs::write(dir.join(file), text).unwrap();
    }
    let src = dir.join("p/src");
    let fresh = std::cell::Cell::new(0);
    // (under a deadline: a run that waits for ever fails this test, and does not hang the gate)
    let antt = |cache: &str, args: &[&str], what: &str| {
        let mut child = Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", dir.join(cache))
            .current_dir(dir.join("p"))
            .args(args)
            .arg(what)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("antt runs");
        let started = std::time::Instant::now();
        while child.try_wait().expect("waited for").is_none() {
            if started.elapsed() > std::time::Duration::from_secs(120) {
                let _ = child.kill();
                panic!("antt {args:?} {what} had not ended after two minutes");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let out = child.wait_with_output().expect("its output");
        let said = String::from_utf8_lossy(&out.stdout).to_string();
        (
            out.status.code(),
            said + &String::from_utf8_lossy(&out.stderr),
        )
    };
    let run = |what: &str| {
        fresh.set(fresh.get() + 1);
        antt(&format!("cache-{}", fresh.get()), &["check"], what)
    };
    let module = |file: &str, text: &str| std::fs::write(src.join(file), text).unwrap();
    let top = |text: &str| module("Top.antt", text);
    // the root's header: `Z`, `L`, `Top`, and these
    let root_with = |more: &[&str]| {
        let lines = ["Z", "L", "Top"].iter().chain(more);
        let lines: Vec<String> = lines.map(|m| format!("pub mod {m}\n")).collect();
        module("Lib.antt", &lines.concat());
    };
    root_with(&[]);
    let not_read = "a source root that holds a symbolic link to anything but a file, or something named like a module that is no file, is not read";
    let through = "a symbolic link: no folder of modules is a link";
    assert_eq!(run(".").0, Some(0));
    // a link to a folder outside the root, with a module in it that is rejected
    symlink("../../ext", src.join("Out")).unwrap();
    let (code, said) = run(".");
    assert_eq!(code, Some(2), "{said}");
    assert!(
        said.contains(not_read) && said.contains("`Out` is a symbolic link to a folder"),
        "{said}"
    );
    root_with(&["Out"]);
    module("Out.antt", "pub mod Bad\n");
    top("use p.Out.Bad\n");
    let (code, said) = run("src/Top.antt");
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("module `p.Out.Bad`: its file would be reached through")
            && said.contains(through),
        "{said}"
    );
    std::fs::remove_file(src.join("Out")).unwrap();
    std::fs::remove_file(src.join("Out.antt")).unwrap();
    root_with(&[]);
    // a link to a folder of the library itself, below the top; one that leads back up
    for (link, to, beside, import, shown) in [
        (
            "L/T",
            "../Z",
            ("L/T.antt", "pub mod X\n"),
            "L.T.X",
            "in L: `T` is a symbolic link to a folder",
        ),
        (
            "L/up",
            "..",
            ("L/up.antt", "pub mod L\n"),
            "L.up.L.up.Z.X",
            "in L: `up` is a symbolic link to a folder",
        ),
    ] {
        symlink(to, src.join(link)).unwrap();
        let child = link.strip_prefix("L/").unwrap();
        module("L.antt", &format!("pub mod {child}\n{plain_l}"));
        module(beside.0, beside.1);
        top(&format!("use p.{import}\n"));
        let (code, said) = run("src/Top.antt");
        assert_eq!(code, Some(1), "{link}: {said}");
        assert!(said.contains(through), "{link}: {said}");
        // (by its real name it is imported as ever, link or no link beside it)
        top("use p.Z.X\nabbrev pub y : Type 1\ny = X.x\n");
        assert_eq!(run("src/Top.antt").0, Some(0), "{link}");
        let (code, said) = run(".");
        assert_eq!(code, Some(2), "{link}: {said}");
        assert!(said.contains(shown), "{link}: {said}");
        std::fs::remove_file(src.join(link)).unwrap();
        std::fs::remove_file(src.join(beside.0)).unwrap();
        module("L.antt", plain_l);
    }
    // the folder beside a module is itself the link: `L` has no `mod` line for what is behind it, so that is no bar
    // to a data type `T` of `L`, over the cache of a run before the link came and over an empty one
    std::fs::remove_dir(src.join("L")).unwrap();
    module("L.antt", data_t);
    top("use p.L\n");
    assert_eq!(antt("kept", &["check"], "src/Top.antt").0, Some(0));
    symlink("../../ext/LL", src.join("L")).unwrap();
    for (cache, what) in [
        ("kept", "src/Top.antt"),
        ("empty", "src/Top.antt"),
        ("empty-2", "src/L.antt"),
    ] {
        let (code, said) = antt(cache, &["check"], what);
        assert_eq!(code, Some(0), "{cache}, {what}: {said}");
    }
    // (and with the line no import reaches it)
    module("L.antt", "pub mod T\n");
    top("use p.L.T\n");
    let (code, said) = run("src/Top.antt");
    assert!(code == Some(1) && said.contains(through), "{said}");
    std::fs::remove_file(src.join("L")).unwrap();
    module("L.antt", plain_l);
    // what leads to no file, whatever its name; what is named like a module and is no file
    let fifo = |p: &std::path::Path| {
        let made = Command::new("mkfifo").arg(p).status().expect("mkfifo runs");
        assert!(made.success());
    };
    type Make<'a> = &'a dyn Fn(&std::path::Path);
    let dangling: Make = &|p| symlink("nowhere", p).unwrap();
    let to_itself: Make = &|p| symlink(p.file_name().unwrap(), p).unwrap();
    let folder: Make = &|p| std::fs::create_dir(p).unwrap();
    let no_file = "is a symbolic link that leads to no file";
    root_with(&["Thm"]);
    for (name, make, is) in [
        ("Thm.antt", dangling, no_file),
        ("Thm.antt", to_itself, no_file),
        ("notes", dangling, no_file),
        (
            "Thm.antt",
            &fifo as Make,
            "is no regular file (a FIFO, a socket or a device)",
        ),
        ("Thm.antt", folder, "is a folder"),
    ] {
        make(&src.join(name));
        top("use p.Thm\n");
        let (code, said) = run("src/Top.antt");
        assert_eq!(code, Some(1), "{name}: {said}");
        if name == "Thm.antt" {
            assert!(
                said.contains("module `p.Thm`: ") && said.contains(&format!("Thm.antt {is}")),
                "{said}"
            );
        }
        let (code, said) = run(".");
        assert_eq!(code, Some(2), "{name}: {said}");
        assert!(
            said.contains(not_read) && said.contains(&format!("`{name}` {is}")),
            "{said}"
        );
        let entry = src.join(name);
        std::fs::remove_file(&entry)
            .or_else(|_| std::fs::remove_dir(&entry))
            .unwrap();
    }
    // a link to a regular file is the module its place names, wherever it leads (its target imports
    // a module of this library, which only a module of this library can)
    root_with(&["A"]);
    symlink("../../ext/Good.antt", src.join("A.antt")).unwrap();
    top("use p.A\nabbrev pub y : Type 1\ny = A.x\n");
    assert_eq!(run("src/Top.antt").0, Some(0));
    assert_eq!(run("src/A.antt").0, Some(0));
    // (given by its bare name from inside the root, too)
    let bare = Command::new(common::antt_program())
        .env("ANTT_CACHE_DIR", dir.join("bare"))
        .current_dir(&src)
        .args(["check", "A.antt"])
        .output()
        .expect("antt runs");
    assert_eq!(bare.status.code(), Some(0), "{bare:?}");
    let (code, said) = run(".");
    assert_eq!(code, Some(0), "{said}");
    // (seven: the root, `Z` and its two, `L`, `Top`, `A`)
    assert!(
        said.contains("src/A.antt: 1 declaration(s) admitted") && said.contains("7 module(s)"),
        "{said}"
    );
    // (so the children that its `mod` lines declare stand under that place, not under its target's: for the library's
    // check as for an import)
    std::fs::remove_file(src.join("A.antt")).unwrap();
    symlink("../../ext/Parent.antt", src.join("A.antt")).unwrap();
    std::fs::create_dir(src.join("A")).unwrap();
    module("A/T.antt", one);
    top("use p.A.T\npub y : Type 1\ny = T.x\n");
    for what in ["src/Top.antt", "src/A.antt", "src/A/T.antt", "."] {
        let (code, said) = run(what);
        assert_eq!(code, Some(0), "{what}: {said}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// An import that a refusal advises is listed in the report with the module's whole path, as the session names it, whatever the file's own line writes: the whole path, or a path
/// that begins with the file's own child. antt's line is admitted where it is pasted.
#[test]
fn an_advised_import_names_the_module_whole() {
    let dir = std::env::temp_dir().join(format!("antt-advised-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src/A")).unwrap();
    let project = r#"{ "name": "lib" }"#;
    common::write(dir.join("antt-project.json"), project).unwrap();
    common::write(dir.join("src/Lib.antt"), "pub mod A\npub mod App\n").unwrap();
    common::write(dir.join("src/A.antt"), "pub mod B\n").unwrap();
    let b = "abbrev pub b1 : Type 1\nb1 = Type 0\nabbrev pub b2 : Type 1\nb2 = Type 0\n";
    common::write(dir.join("src/A/B.antt"), b).unwrap();
    let antt = |args: &[&str]| {
        Command::new(common::antt_program())
            .current_dir(&dir)
            .args(args)
            .output()
            .expect("antt runs")
    };
    const BELOW: &str = "abbrev pub t : Type 1\nt = b2\n";
    for (file, header) in [
        ("src/App.antt", "from lib.A.B use b1\n"),
        ("src/A.antt", "pub mod B\nfrom B use b1\n"),
    ] {
        common::write(dir.join(file), format!("{header}{BELOW}")).unwrap();
        let out = antt(&["report", "--no-cache", file]);
        let said = String::from_utf8_lossy(&out.stdout);
        let report: serde_json::Value = serde_json::from_str(&said).expect(&said);
        let t = (report["declarations"].as_array().unwrap().iter())
            .find(|d| d["name"].as_str().is_some_and(|name| name.ends_with('t')))
            .expect(&said);
        let [import] = &t["errors"][0]["imports"].as_array().expect(&said)[..] else {
            panic!("one import: {said}")
        };
        assert_eq!(import["module"], "lib.A.B", "{said}");
        assert_eq!(import["names"], serde_json::json!(["b2"]), "{said}");
        let line = import["line"].as_str().expect(&said);
        common::write(dir.join(file), format!("{header}{line}\n{BELOW}")).unwrap();
        let out = antt(&["check", "--no-cache", file]);
        let told = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{file}: {line}: {told}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A library whose source root is missing or empty makes `antt check` exit 2, even beside another library's refusal.
#[test]
fn a_library_that_cannot_be_checked_at_all_is_exit_2() {
    let dir = std::env::temp_dir().join(format!("antt-mislaid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("a")).unwrap();
    let project = r#"{ "name": "a", "src": "a", "mounts": { "b": "b" } }"#;
    common::lay_project(&dir, project);
    let b = r#"{ "name": "b" }"#;
    common::write(dir.join("b/antt-project.json"), b).unwrap();
    common::write(dir.join("a/Lib.antt"), "x : Type 0\nx = nowhere\n").unwrap();
    let check = || {
        let out = Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", dir.join("cache"))
            .current_dir(&dir)
            .args(["check", "."])
            .output()
            .expect("antt runs");
        let said = common::said(&out.stderr);
        (out.status.code(), said)
    };
    let (code, said) = check();
    assert_eq!(code, Some(2), "{said}");
    assert!(
        said.contains("library `b`: source root ./b/src does not exist"),
        "{said}"
    );
    assert!(said.contains("1 rejected"), "{said}");
    std::fs::create_dir_all(dir.join("b/src")).unwrap();
    let (code, said) = check();
    assert_eq!(code, Some(2), "{said}");
    assert!(
        said.contains("library `b`: no module under ./b/src"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `antt check FILE` and `antt report FILE` exit 1 when a module that the file imports has a
/// rejected declaration, although the file does not use that declaration. The module may be of
/// the file's own library or of a dependency, imported directly or through another module, and
/// the cache cold, warm or off. The closing line says so after the file's own counts. With the
/// declaration gone, both exit 0.
#[test]
fn an_import_with_errors_fails_the_file_whichever_library_it_is_of() {
    let dir = std::env::temp_dir().join(format!("antt-import-errors-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let write = |rel: &str, text: &str| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        common::write(p, text).unwrap();
    };
    let sound = "pub data Two : Type 0 where\n  ff tt : Two\n\nabbrev pub good : Two\ngood = tt\n";
    let broken = format!("{sound}\nabbrev bad : Two\nbad = Two\n");
    let user = |of: &str| format!("from {of} use Two, good\n\nabbrev pub x : Two\nx = good\n");
    write(
        "antt-project.json",
        r#"{"name": "app", "src": "app", "mounts": {"base": "base", "mid": "mid"}}"#,
    );
    write(
        "mid/antt-project.json",
        r#"{"name": "mid", "src": ".", "mounts": {"base": "../base"}}"#,
    );
    write("base/antt-project.json", r#"{"name": "base", "src": "."}"#);
    write("base/A.antt", &broken);
    write("mid/M.antt", &user("base.A"));
    write("app/Own.antt", &broken);
    write("app/Direct.antt", &user("base.A"));
    write(
        "app/Through.antt",
        "from mid.M use x\n\nabbrev pub y : Type 1\ny = Type 0\n",
    );
    write("app/Sibling.antt", &user("app.Own"));
    let antt = |args: &[&str], file: &str| {
        let out = Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", dir.join("cache").join(file))
            .args(args)
            .arg(dir.join(file))
            .output()
            .expect("antt runs");
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };
    let verdict = |file: &str| {
        let (code, stdout, stderr) = antt(&["report"], file);
        let report: serde_json::Value = serde_json::from_str(&stdout).expect(&stderr);
        (code, report["verdict"].as_str().map(str::to_string))
    };
    let files = ["app/Direct.antt", "app/Through.antt", "app/Sibling.antt"];
    for file in files {
        // (the first run fills the file's cache, the second reads it)
        for args in [
            &["check"][..],
            &["check"][..],
            &["check", "--no-cache"][..],
            &["check", "-j", "2"][..],
        ] {
            let (code, _, stderr) = antt(args, file);
            assert_eq!(code, Some(1), "{file} {args:?}: {stderr}");
            let last = stderr.lines().last().unwrap_or_default();
            assert!(
                last.contains(
                    ": 1 declaration(s) admitted, 0 rejected, 0 with holes; not accepted: 1 imported module has errors (named above)"
                ),
                "{file} {args:?}: {stderr}"
            );
        }
        assert_eq!(
            verdict(file),
            (Some(1), Some("rejected:user".to_string())),
            "{file}"
        );
    }
    write("base/A.antt", sound);
    write("app/Own.antt", sound);
    for file in files {
        let (code, _, stderr) = antt(&["check"], file);
        assert_eq!(code, Some(0), "{file}: {stderr}");
        assert!(!stderr.contains("not accepted"), "{file}: {stderr}");
        assert_eq!(
            verdict(file),
            (Some(0), Some("accepted".to_string())),
            "{file}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dotted name that looks like a module's path and is none. The library is spelled like a type of the prelude, `Id`, so
/// `App`'s `Id.refl` is that type's constructor, written behind its type's name; the module `Id.refl` has a declaration that is
/// refused. The file is accepted, and so is a file above it, and nothing is said of `Id.refl`: filling a cache, over it, without
/// one, and with the imports checked side by side.
#[test]
fn a_mention_that_is_none_says_nothing_against_the_file() {
    let dir = std::env::temp_dir().join(format!("antt-idle-mention-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, text) in [
        ("antt-project.json", r#"{"name":"Id"}"#),
        (
            "src/refl.antt",
            "abbrev pub wrong : Type 0\nwrong = Type 0\n",
        ),
        (
            "src/App.antt",
            "abbrev pub it : (A : Type 0) → (a : A) → Id A a a\nit A a = Id.refl\n",
        ),
        ("src/Side.antt", "abbrev pub side : Type 1\nside = Type 0\n"),
        (
            "src/Over.antt",
            "from Id.App use it\nfrom Id.Side use side\n\nabbrev pub over : (A : Type 0) → (a : A) → Id A a a\nover = it\n",
        ),
    ] {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        common::write(p, text).unwrap();
    }
    for file in ["src/App.antt", "src/Over.antt"] {
        for (cache, args) in [
            ("kept", &["check"][..]),
            ("kept", &["check"][..]),
            ("none", &["check", "--no-cache"][..]),
            ("copies", &["check", "-j", "2"][..]),
            ("copies", &["check", "-j", "2"][..]),
            ("none", &["check", "--no-cache", "-j", "2"][..]),
        ] {
            let out = Command::new(common::antt_program())
                .env("ANTT_CACHE_DIR", dir.join("cache").join(file).join(cache))
                .args(args)
                .arg(dir.join(file))
                .output()
                .expect("antt runs");
            let said = format!(
                "{file} {args:?}:\n{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(out.status.code(), Some(0), "{said}");
            assert!(
                !said.contains("wrong") && !said.contains("refl.antt"),
                "{said}"
            );
        }
    }
    // (the folder's check has every module for a root, and refuses that one)
    let out = Command::new(common::antt_program())
        .env("ANTT_CACHE_DIR", dir.join("cache/all"))
        .arg("check")
        .arg(&dir)
        .output()
        .expect("antt runs");
    assert_eq!(out.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A hole in a dependency's module that the file does not use. Without `--allow-holes` the module
/// has errors and the file is not accepted. With it `antt check` exits 0, and the closing line
/// speaks of the import's hole after the file's own "0 with holes".
#[test]
fn an_imports_hole_is_on_the_closing_line() {
    let dir = std::env::temp_dir().join(format!("antt-import-holes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, text) in [
        (
            "antt-project.json",
            r#"{"name": "app", "src": "app", "mounts": {"base": "base"}}"#,
        ),
        ("base/antt-project.json", r#"{"name": "base", "src": "."}"#),
        (
            "base/A.antt",
            "abbrev pub good : Type 1\ngood = Type 0\n\nabbrev later : Type 1\nlater = ?\n",
        ),
        (
            "app/Main.antt",
            "from base.A use good\n\nabbrev pub x : Type 1\nx = good\n",
        ),
    ] {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        common::write(p, text).unwrap();
    }
    let closing = |args: &[&str]| {
        let out = Command::new(common::antt_program())
            .args(args)
            .arg(dir.join("app/Main.antt"))
            .output()
            .expect("antt runs");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let last = stderr.lines().last().unwrap_or_default().to_string();
        (out.status.code(), last)
    };
    let counts = ": 1 declaration(s) admitted, 0 rejected, 0 with holes; ";
    let (code, last) = closing(&["check", "--no-cache"]);
    assert_eq!(code, Some(1), "{last}");
    assert!(
        last.ends_with(&format!(
            "{counts}not accepted: 1 imported module has errors (named above)"
        )),
        "{last}"
    );
    let (code, last) = closing(&["check", "--no-cache", "--allow-holes"]);
    assert_eq!(code, Some(0), "{last}");
    assert!(
        last.ends_with(&format!("{counts}1 imported module has holes (see above)")),
        "{last}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A library with a declared dependency on another (docs/packaging.md §2.2), through the binary:
/// `antt check` on the dependent's project directory checks both libraries the file lists, the
/// dependent's summary counting its own modules and saying how many of the dependency's it
/// elaborated; `antt check FILE` on the dependent's file resolves the prefixed import; and an
/// import of a project library the dependent does not declare is refused with the remedy.
#[test]
fn a_dependency_between_libraries_through_the_command_line() {
    let dir = std::env::temp_dir().join(format!("antt-deps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, text) in [
        (
            "base/antt-project.json",
            r#"{"name":"base","mounts":{"loose":"../loose"}}"#,
        ),
        ("loose/antt-project.json", r#"{"name":"loose"}"#),
        (
            "base/src/Data/Two.antt",
            "pub data Two : Type 0 where\n  ff tt : Two\n",
        ),
        (
            "base/src/Data/Flip.antt",
            "from base.Data.Two use Two, ff, tt\n\nabbrev pub flip : Two → Two\nflip ff = tt\nflip tt = ff\n",
        ),
        (
            "app/antt-project.json",
            r#"{"name":"app","mounts":{"base":"../base"}}"#,
        ),
        (
            "app/src/Main.antt",
            "from base.Data.Flip use flip\nfrom base.Data.Two use Two, tt\n\nabbrev pub x : Two\nx = flip tt\n",
        ),
        ("app/src/Bad.antt.off", "use loose.K\n"),
        ("loose/src/Lib.antt", "pub mod K\n"),
        ("loose/src/K.antt", "abbrev k : Type 1\nk = Type 0\n"),
    ] {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        common::write(p, text).unwrap();
    }
    let antt = |args: &[&str], path: std::path::PathBuf| {
        let out = Command::new(common::antt_program())
            .env(
                "ANTT_CACHE_DIR",
                // (a fresh, private artifact cache per command, under cargo's target tmp dir: the
                // test neither reads another build's artifacts nor depends on which test ran first)
                option_env!("CARGO_TARGET_TMPDIR")
                    .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
                    .join(format!("antt-test-cache-{}", common::unique())),
            )
            .args(args)
            .arg(path)
            .output()
            .expect("antt runs");
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };
    // the project, dependencies first: loose and base, then app (its root and 1 module, 1 declaration, over the 2
    // modules of base that it imports, which the run has elaborated once, for both libraries)
    let (code, stdout, stderr) = antt(&["check"], dir.join("app"));
    assert_eq!(code, Some(0), "{stdout}\n{stderr}");
    assert_eq!(
        lib_summary(&stderr, "app"),
        LibSummary {
            deps: 2,
            deps_loaded: 0,
            ..own(2, 0, 1)
        },
        "{stderr}"
    );
    let cold = |lib| {
        let s = lib_summary(&stderr, lib);
        (s.modules, s.loaded)
    };
    // (base: its root, `Data` and the two under it; loose: its root and `K`)
    assert_eq!((cold("base"), cold("loose")), ((4, 0), (2, 0)), "{stderr}");
    // the file
    let (code, stdout, stderr) = antt(&["check"], dir.join("app/src/Main.antt"));
    assert_eq!(code, Some(0), "{stdout}\n{stderr}");
    // `base` mounts `loose`, and `app` does not
    std::fs::rename(
        dir.join("app/src/Bad.antt.off"),
        dir.join("app/src/Bad.antt"),
    )
    .unwrap();
    common::lay_tree(&dir.join("app/src"));
    let (code, stdout, _) = antt(&["check"], dir.join("app/src/Bad.antt"));
    assert_eq!(code, Some(1));
    assert!(
        stdout.contains("add \"loose\", with its folder, to \"mounts\""),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A key of the project file that antt does not read (`"mount"` for `"mounts"`) is ignored, and a check of
/// the directory, and check, report, nf, type and info of a file, say so once on standard error. Exit status
/// and standard output are those of the same project file without such keys. A standard error that
/// cannot be written does not stop `report`.
#[test]
fn a_project_files_key_that_antt_does_not_read_is_ignored_aloud() {
    let dir = std::env::temp_dir().join(format!("antt-unread-key-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    common::write(dir.join("src/Main.antt"), "abbrev x : Type 1\nx = Type 0\n").unwrap();
    let run = |project: &str, args: &[&str], stderr: std::process::Stdio| {
        common::write(dir.join("antt-project.json"), project).unwrap();
        let out = Command::new(common::antt_program())
            .current_dir(&dir)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(stderr)
            .spawn()
            .and_then(|child| child.wait_with_output())
            .expect("antt runs");
        // (standard output without a report's wall-clock figures)
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stdout: Vec<_> = (stdout.lines().filter(|l| !l.contains("micros")))
            .map(str::to_string)
            .collect();
        (out.status.code(), stdout, common::said(&out.stderr))
    };
    let with = r#"{"comment":"x","name":"app","mount":{}}"#;
    let without = r#"{"name":"app"}"#;
    let note = ": note: antt ignores the key \"comment\", the key \"mount\" (mistyped?). It reads only \"name\", \"src\", \"mounts\", \"native-extensions\", \"axioms\", \"edition\"";
    for args in [
        &["check", "--no-cache", "."][..],
        &["check", "--no-cache", "src/Main.antt"],
        &["report", "--no-cache", "src/Main.antt"],
        &["nf", "--no-cache", "src/Main.antt", "x"],
        &["type", "--no-cache", "src/Main.antt", "x"],
        // (at `x`, after its mark)
        &["info", "--no-cache", "src/Main.antt:1:8"],
    ] {
        let piped = std::process::Stdio::piped;
        let (noted, plain) = (run(with, args, piped()), run(without, args, piped()));
        assert_eq!(plain.0, Some(0), "{args:?}: {}", plain.2);
        assert_eq!((noted.0, &noted.1), (plain.0, &plain.1), "{args:?}");
        // (one line of its own, with the file named from the working directory)
        let files: Vec<_> = (noted.2.lines().filter_map(|l| l.strip_suffix(note))).collect();
        assert!(
            matches!(files[..], ["antt-project.json" | "./antt-project.json"]),
            "{args:?}: {}",
            noted.2
        );
        assert!(!plain.2.contains("antt ignores"), "{args:?}: {}", plain.2);
    }
    let full = || std::fs::OpenOptions::new().write(true).open("/dev/full");
    if let (Ok(a), Ok(b)) = (full(), full()) {
        let args = &["report", "--no-cache", "src/Main.antt"][..];
        let (noted, plain) = (run(with, args, a.into()), run(without, args, b.into()));
        assert_eq!((noted.0, noted.1), (plain.0, plain.1));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Project files that each declare one library. `app` mounts `base` at `R.b`, so its texts write that path and cannot write `base`. A library with an empty root mounts both, for one run over them.
#[test]
fn a_project_file_mounts_another_project_at_a_path() {
    let dir = std::env::temp_dir().join(format!("antt-mounted-{}", common::unique()));
    for (rel, text) in [
        (
            "antt-project.json",
            r#"{"name": "all", "mounts": {"app": "app", "base": "base"}}"#,
        ),
        ("src/Lib.antt", ""),
        (
            "app/antt-project.json",
            r#"{"name": "app", "src": ".", "mounts": {"R.b": "../base"}}"#,
        ),
        ("base/antt-project.json", r#"{"name": "base"}"#),
        ("base/src/M.antt", "abbrev pub x : Type 1\nx = Type 0\n"),
        (
            "app/ByPath.antt",
            "from R.b.M use x\n\nabbrev y : Type 1\ny = x\n",
        ),
    ] {
        std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        common::write(dir.join(rel), text).unwrap();
    }
    let check = |what: &str| {
        let out = Command::new(common::antt_program())
            .args(["check", "--no-cache", what])
            .current_dir(&dir)
            .output()
            .expect("antt runs");
        let said = [out.stdout, out.stderr].concat();
        (
            out.status.code(),
            String::from_utf8_lossy(&said).into_owned(),
        )
    };
    for (what, words) in [
        (".", "3 libraries checked together"),
        ("app", "2 libraries checked together"),
        ("base/src", "1 library checked together"),
        ("app/ByPath.antt", "1 declaration(s) admitted"),
    ] {
        let (code, said) = check(what);
        assert!(code == Some(0) && said.contains(words), "{what}: {said}");
    }
    common::write(dir.join("app/ByName.antt"), "from base.M use x\n").unwrap();
    let (code, said) = check("app/ByName.antt");
    assert!(
        code == Some(1) && said.contains("mounted here, at `R.b`"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_named_files_lines_come_first() {
    let dir = std::env::temp_dir().join(format!("antt-first-{}", common::unique()));
    std::fs::create_dir_all(&dir).expect("a folder");
    common::scratch_project(&dir);
    let noted = "abbrev pub u : Type 1\nu = Type 0\n\npub v : Type 1\nunfolding u\nv = u\n\nbad : u\nbad = u\n\nabbrev open_level : Type _\nopen_level = ?\n";
    common::write(dir.join("A.antt"), noted).expect("a module");
    let text = "from scratch.A use v\n\nwrong : v\nwrong = v\n";
    common::write(dir.join("B.antt"), text).expect("a module");
    let out = (Command::new(common::antt_program()).args([
        "check",
        "--no-cache",
        "--allow-holes",
        "B.antt",
    ]))
    .current_dir(&dir)
    .output()
    .expect("antt runs");
    let [said, err] = [&out.stdout, &out.stderr].map(|it| String::from_utf8_lossy(it));
    let at = |place: &str| said.find(place).unwrap_or_else(|| panic!("{said}"));
    assert!(at("B.antt:3") < at("A.antt:9"), "{said}");
    assert!(!said.contains("A.antt:5"), "{said}");
    assert!(said.contains("(in `open_level`)"), "{said}");
    assert!(
        err.contains("B.antt: note: 1 note(s) or warning(s) in 1"),
        "{err}"
    );
    std::fs::remove_dir_all(dir).expect("removed");
}
