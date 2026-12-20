// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! Checked files that a check reads where they lie and never writes ([`crate::session::CheckOptions::cache_below`]):
//! what is taken from below and what is not, which of two files is a module's, that a stale, a
//! foreign or a bad file below is not believed, and that no run changes a byte, a name or a date below.

use crate::hash::Map;
use crate::session::{
    Below, Cache, CheckOptions, CheckedFile, LibraryChecked, MemoryModules, ModuleOrigin,
    ModuleReport, SessionRefused, Status, check_modules,
};
use std::path::{Path, PathBuf};

pub(super) mod archive;
mod both;
mod lent;

const A: &str = "pub data N : Type 0 where\n  z : N\n  s : N → N\n\nabbrev pub x : N\nx = z\n";
const B: &str = "from A use N, x\n\nabbrev pub y : N\ny = x\n";

/// A folder for one test's directories, removed at the end.
struct Room(PathBuf);

impl Room {
    fn new(tag: &str) -> Room {
        let root = std::env::temp_dir().join(format!(
            "antt-below-{tag}{}-{}",
            archive::tag(),
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("a folder");
        Room(root)
    }
    fn dir(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `dir`, holding every module.
pub(super) fn all_of(dir: PathBuf) -> Below {
    holding(dir, &[""])
}

/// `dir`, holding what `entries` say: one that is empty or ends in a dot is the beginning of names, any other a module's name.
fn holding(dir: PathBuf, entries: &[&str]) -> Below {
    let (under, modules): (Vec<&str>, Vec<&str>) =
        (entries.iter()).partition(|e| e.is_empty() || e.ends_with('.'));
    archive::as_this_test_has_it(Below {
        dir,
        modules: modules.into_iter().map(str::to_string).collect(),
        under: under.into_iter().map(str::to_string).collect(),
        archive: None,
    })
}

/// Check the module `B` of `texts` over the cache directory `own` and the directories `below`.
fn check(texts: &[(&str, &str)], own: Option<PathBuf>, below: Vec<Below>) -> LibraryChecked {
    check_under(texts, own, below, |o| o)
}

fn check_under(
    texts: &[(&str, &str)],
    own: Option<PathBuf>,
    below: Vec<Below>,
    under: impl FnOnce(CheckOptions) -> CheckOptions + Send + 'static,
) -> LibraryChecked {
    try_check(texts, own, below, under).expect("the session opens")
}

fn try_check(
    texts: &[(&str, &str)],
    own: Option<PathBuf>,
    below: Vec<Below>,
    under: impl FnOnce(CheckOptions) -> CheckOptions + Send + 'static,
) -> Result<LibraryChecked, SessionRefused> {
    let map: Map<String, String> = (texts.iter())
        .map(|(n, s)| (n.to_string(), s.to_string()))
        .collect();
    let root = texts.last().expect("a module").0.to_string();
    antt_terms::with_large_stack(move |stack| {
        let opts = under(CheckOptions {
            cache: own.map(|dir| Cache { dir, threads: 0 }),
            cache_below: below,
            ..CheckOptions::on(stack)
        });
        check_modules(&[root], &mut MemoryModules(map), opts)
    })
}

fn of<'a>(c: &'a LibraryChecked, m: &str) -> &'a ModuleReport {
    (c.modules.iter().find(|r| r.name == m)).unwrap_or_else(|| panic!("{m} is not reported"))
}

fn loaded(r: &ModuleReport) -> bool {
    matches!(r.origin, ModuleOrigin::Artifact { .. })
}

/// Whether `r`'s checked file was read in `dir`.
fn read_in(r: &ModuleReport, dir: &Path) -> bool {
    r.checked_file_at
        .as_ref()
        .is_some_and(|at| at.starts_with(dir))
}

fn all_admitted(c: &LibraryChecked) -> bool {
    (c.modules.iter())
        .all(|r| r.stopped.is_none() && r.decls.iter().all(|d| d.status == Status::Admitted))
}

/// All that lies in `dir`: each file's and folder's path, bytes and date of last change (a folder's, not on Windows); of a link, where it points. (A
/// directory that is not there holds nothing.)
pub(super) fn holds(dir: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let (mut all, mut folders) = (Vec::new(), vec![dir.to_path_buf()]);
    while let Some(folder) = folders.pop() {
        for e in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (path, meta) = (e.path(), e.metadata().expect("metadata"));
            let bytes = if meta.is_dir() {
                folders.push(path.clone());
                Vec::new()
            } else if meta.is_symlink() {
                let to = std::fs::read_link(&path).expect("a link");
                to.as_os_str().as_encoded_bytes().to_vec()
            } else {
                std::fs::read(&path).expect("read")
            };
            // (NTFS brings a folder's date up to date late, some time after a file is made in it: on Windows only the entries tell that something was written into a folder)
            let date = match cfg!(windows) && meta.is_dir() {
                true => std::time::UNIX_EPOCH,
                false => meta.modified().expect("a date"),
            };
            all.push((path, bytes, date));
        }
    }
    all.sort();
    all
}

/// A directory filled by a check of `texts` of its own.
fn filled(room: &Room, name: &str, texts: &[(&str, &str)]) -> PathBuf {
    let dir = room.dir(name);
    assert!(all_admitted(&check(texts, Some(dir.clone()), Vec::new())));
    assert!(!holds(&dir).is_empty());
    dir
}

/// Files below are taken where they lie: the modules are loaded from them, the report says where each was read,
/// nothing is written into the cache's own directory (there is nothing to save), and nothing below changes. So too where
/// the caller wants no session, and the modules are left unopened on the word of their files' heads.
#[test]
fn a_file_below_is_taken_where_it_lies_and_nothing_is_written() {
    let room = Room::new("taken");
    let texts = [("A", A), ("B", B)];
    let x = filled(&room, "x", &texts);
    let before = holds(&x);
    for session_wanted in [true, false] {
        let own = room.dir(&format!("own-{session_wanted}"));
        let c = check_under(
            &texts,
            Some(own.clone()),
            vec![all_of(x.clone())],
            move |o| CheckOptions {
                session_wanted,
                ..o
            },
        );
        for m in ["A", "B"] {
            let r = of(&c, m);
            assert!(
                loaded(r) && read_in(r, &x),
                "{m}: {:?} {:?}",
                r.origin,
                r.checked_file_at
            );
            assert!(
                matches!(r.checked_file, CheckedFile::Held(_)),
                "{m}: {:?}",
                r.checked_file
            );
        }
        assert_eq!(holds(&own), Vec::new());
        assert_eq!(holds(&x), before);
    }
}

/// A directory is looked into only for the modules whose names it holds. What it does not hold is elaborated from
/// source, as if the file were not there, and saved in the cache's own directory.
#[test]
fn a_module_is_taken_only_from_a_directory_that_holds_its_name() {
    let room = Room::new("scope");
    let texts = [("A", A), ("B", B)];
    let x = filled(&room, "x", &texts);
    let before = holds(&x);
    for (tag, scope, from_below) in [
        ("b", &["B"][..], &["B"][..]),
        ("none", &[], &[]),
        ("other", &["C", "AA", "a"], &[]),
        ("both", &["C", "B", "A"], &["A", "B"]),
    ] {
        let own = room.dir(tag);
        let c = check(&texts, Some(own.clone()), vec![holding(x.clone(), scope)]);
        assert!(all_admitted(&c), "{tag}");
        for m in ["A", "B"] {
            let r = of(&c, m);
            match from_below.contains(&m) {
                true => assert!(loaded(r) && read_in(r, &x), "{tag}, {m}: {:?}", r.origin),
                false => {
                    assert_eq!(r.origin, ModuleOrigin::SourceCached, "{tag}, {m}");
                    assert_eq!(r.checked_file_at, None, "{tag}, {m}");
                    assert!(
                        Cache {
                            dir: own.clone(),
                            threads: 0
                        }
                        .path_of(m)
                        .is_file(),
                        "{tag}, {m}"
                    );
                }
            }
        }
        assert_eq!(holds(&x), before, "{tag}");
    }
}

/// The built-in modules are loaded from the first directory that may hold `Prim` and has their file. A damaged file costs only its time, and none is written.
#[test]
#[cfg_attr(
    windows,
    ignore = "a test program is linked without /Brepro there, so it has no build id and no cache keeps the built-in modules"
)]
fn a_directory_that_may_hold_prim_lends_the_built_in_modules() {
    let room = Room::new("built-in");
    let texts = [("A", A), ("B", B)];
    let (x, bare) = (filled(&room, "x", &texts), room.dir("bare"));
    let run = |tag: &str, scope: &[&str]| {
        let (own, before) = (room.dir(tag), holds(&x));
        let below = vec![all_of(bare.clone()), holding(x.clone(), scope)];
        let c = check(&texts, Some(own.clone()), below);
        assert!(all_admitted(&c) && holds(&own).is_empty() && holds(&x) == before);
        c.elaboration_from_cache().join(" ")
    };
    assert_eq!(run("not-named", &["A", "B"]), "A B");
    assert_eq!(run("named", &["A", "B", "Prim"]), "Prim.Derive A B");
    let file = x.join(crate::artifact::BuiltIn::FILE);
    let whole = std::fs::read(&file).expect("written");
    std::fs::write(&file, &whole[..whole.len() / 2]).expect("damaged");
    assert_eq!(run("damaged", &["A", "B", "Prim"]), "A B");
}

/// Where a module's file lies in two places, the first is the module's: the cache's own directory before any below,
/// and those below in the list's order. Whatever is met first counts, usable or not: no later place is looked at.
#[test]
fn of_two_files_the_first_that_is_met_is_the_modules() {
    let room = Room::new("order");
    let texts = [("A", A), ("B", B)];
    let (x1, x2) = (filled(&room, "x1", &texts), filled(&room, "x2", &texts));
    let own = filled(&room, "own", &texts);
    let (before1, before2) = (holds(&x1), holds(&x2));
    let both =
        |first: &PathBuf, second: &PathBuf| vec![all_of(first.clone()), all_of(second.clone())];
    // the cache's own
    let c = check(&texts, Some(own.clone()), both(&x1, &x2));
    assert!(loaded(of(&c, "A")) && read_in(of(&c, "A"), &own));
    // the list's order
    for (first, second) in [(&x1, &x2), (&x2, &x1)] {
        let c = check(&texts, Some(room.dir("empty")), both(first, second));
        assert!(loaded(of(&c, "A")) && read_in(of(&c, "A"), first));
    }
    // a file that is no checked file, met first, hides a good one
    let junk = room.dir("junk");
    std::fs::create_dir_all(&junk).expect("a folder");
    std::fs::write(junk.join("A.oantt"), b"no checked file").expect("written");
    let over = room.dir("over-junk");
    let c = check(&texts, Some(over.clone()), both(&junk, &x1));
    let a = of(&c, "A");
    assert!(
        !loaded(a) && read_in(a, &junk) && all_admitted(&c),
        "{:?}",
        a.origin
    );
    assert!(
        matches!(a.checked_file, CheckedFile::PassedOver(_)),
        "{:?}",
        a.checked_file
    );
    assert_eq!(
        std::fs::read(junk.join("A.oantt")).expect("read"),
        b"no checked file"
    );
    // (and what that run saved in the cache's own directory is met first from now on)
    let c = check(&texts, Some(over.clone()), both(&junk, &x1));
    assert!(loaded(of(&c, "A")) && read_in(of(&c, "A"), &over));
    assert_eq!((holds(&x1), holds(&x2)), (before1, before2));
}

/// A file below that was made for another text of its module is not believed, nor is the file of a module above it that
/// read what has changed: the check answers as one without any cache.
#[test]
fn a_stale_file_below_is_not_believed() {
    let room = Room::new("stale");
    let x = filled(&room, "x", &[("A", A), ("B", B)]);
    let before = holds(&x);
    // `x` is now of another type, at which `B`'s `y = x` is ill typed
    let edited = A.replace("abbrev pub x : N\nx = z", "abbrev pub x : N → N\nx = s");
    assert_ne!(edited, A);
    let texts = [("A", &edited[..]), ("B", B)];
    let own = room.dir("own");
    let c = check(&texts, Some(own), vec![all_of(x.clone())]);
    let fresh = check(&texts, None, Vec::new());
    for m in ["A", "B"] {
        assert!(!loaded(of(&c, m)) && read_in(of(&c, m), &x), "{m}");
        let verdicts = |c: &LibraryChecked| -> Vec<(String, Status)> {
            (of(c, m).decls.iter().map(|d| (d.name.clone(), d.status))).collect()
        };
        assert_eq!(verdicts(&c), verdicts(&fresh), "{m}");
    }
    assert!(
        of(&c, "B")
            .decls
            .iter()
            .any(|d| d.status != Status::Admitted)
    );
    assert_eq!(holds(&x), before);
}

/// `C` reads `A` through `B` alone, so what `A` shows has been let go by `C`'s turn. It is read again: `C`'s file is left unopened where it was
/// written over this `A`, and is not believed where it was written over another.
#[test]
fn what_a_file_below_shows_is_read_again_for_a_later_reader() {
    let room = Room::new("read-again");
    let (b, c) = ("pub from A use N, x\n", B.replace("from A ", "from B "));
    let other = A.replace("abbrev pub x : N\nx = z", "abbrev pub x : N → N\nx = s");
    let x = filled(&room, "x", &[("A", A), ("B", b), ("C", &c)]);
    let y = filled(&room, "y", &[("A", &other), ("B", b)]);
    for (a, lower, holds) in [(A, &x, true), (&other[..], &y, false)] {
        let below = vec![holding(lower.clone(), &["A", "B"]), all_of(x.clone())];
        let own = room.dir(&format!("own-{holds}"));
        let texts = [("A", a), ("B", b), ("C", &c)];
        let checked = check_under(&texts, Some(own), below, |o| CheckOptions {
            session_wanted: false,
            ..o
        });
        assert!(loaded(of(&checked, "A")) && loaded(of(&checked, "B")));
        assert_eq!(loaded(of(&checked, "C")), holds);
        assert_eq!(all_admitted(&checked), holds);
    }
}

/// A file below that still holds after an edit to a module that it looked at is taken where it lies, in every run. No copy
/// of it is made: it states nothing of that module but what it read.
#[test]
fn a_file_below_that_still_holds_is_taken_where_it_lies() {
    let room = Room::new("still-holds");
    let x = filled(&room, "x", &[("A", A), ("B", B)]);
    let before = holds(&x);
    // (a private definition more: `A`'s file is another, and nothing that `B` read has changed)
    let edited = format!("{A}\nhelper : N\nhelper = z\n");
    let texts = [("A", &edited[..]), ("B", B)];
    let own = room.dir("own");
    for run in 0..2 {
        let c = check(&texts, Some(own.clone()), vec![all_of(x.clone())]);
        assert!(all_admitted(&c) && loaded(of(&c, "A")) == (run == 1));
        assert!(
            loaded(of(&c, "B")) && read_in(of(&c, "B"), &x),
            "{:?}",
            of(&c, "B").checked_file
        );
        assert!(!own.join("B.oantt").exists());
        assert_eq!(holds(&x), before);
    }
}

/// A file below that holds, and says that its module reaches other libraries than it does, is taken where it lies. Its
/// copy with that line brought up to date goes into the cache's own directory, and is met first from then on.
#[test]
fn the_refreshed_copy_of_a_file_below_goes_into_the_caches_own_directory() {
    let room = Room::new("refreshed");
    let x = filled(&room, "x", &[("A", A), ("B", B)]);
    let file = std::fs::read(x.join("B.oantt")).expect("read");
    let line = b"--@ reaches ";
    let at = (file.windows(line.len()).position(|w| w == line)).expect("the line");
    let forged = [
        &file[..at + line.len()],
        b"Elsewhere ",
        &file[at + line.len()..],
    ]
    .concat();
    let forged = crate::artifact::resealed(&forged).expect("a body line");
    std::fs::write(x.join("B.oantt"), forged).expect("written");
    let before = holds(&x);
    let texts = [("A", A), ("B", B)];
    let own = room.dir("own");
    let c = check(&texts, Some(own.clone()), vec![all_of(x.clone())]);
    assert!(all_admitted(&c));
    assert!(
        loaded(of(&c, "B")) && read_in(of(&c, "B"), &x),
        "{:?}",
        of(&c, "B").checked_file
    );
    assert!(own.join("B.oantt").is_file());
    assert_ne!(
        std::fs::read(own.join("B.oantt")).expect("read"),
        std::fs::read(x.join("B.oantt")).expect("read")
    );
    // (the report tells of the copy, and of nothing for the module that was only read below)
    assert!(of(&c, "B").file_written && !of(&c, "A").file_written);
    assert_eq!(holds(&x), before);
    let c = check(&texts, Some(own.clone()), vec![all_of(x.clone())]);
    assert!(loaded(of(&c, "B")) && read_in(of(&c, "B"), &own));
    assert!(!of(&c, "B").file_written);
    assert_eq!(holds(&x), before);
}

/// A file that lies below under one module's name and is another module's is not believed: whose file it is goes by
/// what it says inside.
#[test]
fn a_foreign_file_below_is_not_believed() {
    let room = Room::new("foreign");
    // (`A2` has `A`'s text, so that nothing but the name tells the two files apart)
    let x = filled(&room, "x", &[("A", A), ("A2", A)]);
    let z = room.dir("z");
    std::fs::create_dir_all(&z).expect("a folder");
    std::fs::copy(x.join("A2.oantt"), z.join("A.oantt")).expect("copied");
    let before = holds(&z);
    let c = check(
        &[("A", A), ("B", B)],
        Some(room.dir("own")),
        vec![all_of(z.clone())],
    );
    let a = of(&c, "A");
    assert!(
        !loaded(a) && read_in(a, &z) && all_admitted(&c),
        "{:?}",
        a.origin
    );
    assert!(
        matches!(a.checked_file, CheckedFile::PassedOver(_)),
        "{:?}",
        a.checked_file
    );
    assert_eq!(holds(&z), before);
}

/// A file below is held to the options of the run that made it as a file of the cache's own directory is: one made
/// under a larger step limit is passed over by a run with a smaller.
#[test]
fn a_file_below_that_was_made_under_a_larger_step_limit_is_passed_over() {
    use antt_terms::store::Limits;
    let room = Room::new("limits");
    let texts = [("A", A), ("B", B)];
    let x = room.dir("x");
    let more = |o: CheckOptions| CheckOptions {
        limits: o.limits.with_max_steps(2 * Limits::DEFAULT_MAX_STEPS),
        ..o
    };
    assert!(all_admitted(&check_under(
        &texts,
        Some(x.clone()),
        Vec::new(),
        more
    )));
    let before = holds(&x);
    let c = check(&texts, Some(room.dir("own")), vec![all_of(x.clone())]);
    for m in ["A", "B"] {
        assert!(
            !loaded(of(&c, m)) && read_in(of(&c, m), &x),
            "{m}: {:?}",
            of(&c, m).origin
        );
    }
    // (and is taken by a run that has as much)
    let c = check_under(
        &texts,
        Some(room.dir("own-more")),
        vec![all_of(x.clone())],
        more,
    );
    assert!(loaded(of(&c, "A")) && loaded(of(&c, "B")));
    assert_eq!(holds(&x), before);
}

/// A file below that fails to load part-way stays as it is. The marker that takes a bad file's place is put in the cache's
/// own directory, where it hides the file below: the next run over that directory elaborates the module. The
/// message names the file that was read.
#[test]
fn a_bad_file_below_is_hidden_by_a_marker_in_the_caches_own_directory() {
    let room = Room::new("bad");
    let texts = [("A", A), ("B", B)];
    let x = filled(&room, "x", &texts);
    // every `"A.x"` of the file's interface line rewritten, its digest recomputed
    let a_below = x.join("A.oantt");
    let bytes = std::fs::read(&a_below).expect("read");
    let body_start = (crate::artifact::Header::parse(&bytes).expect("a header")).body_start;
    let header = std::str::from_utf8(&bytes[..body_start]).expect("a text header");
    let line =
        (header.lines().find(|l| l.starts_with("--@ interface "))).expect("an interface line");
    let edited = header.replace(line, &line.replace("\"A.x\"", "\"A.absent\""));
    assert_ne!(edited, header);
    let old = (edited.lines().find(|l| l.starts_with("--@ digest ")))
        .expect("a digest")
        .to_string();
    let with_body = |header: String| [header.as_bytes(), &bytes[body_start..]].concat();
    let digest = crate::artifact::digest_of(&with_body(edited.clone()));
    std::fs::write(
        &a_below,
        with_body(edited.replace(&old, &format!("--@ digest {digest}"))),
    )
    .expect("written");
    let before = holds(&x);
    let a_below = all_of(x.clone()).dir.join("A.oantt");
    // (where no marker can be put in the cache's own directory, here a plain file, that is said, and not "removed")
    let no_folder = room.dir("a-file");
    std::fs::write(&no_folder, b"").expect("written");
    let c = check(&texts, Some(no_folder), vec![all_of(x.clone())]);
    let said = (of(&c, "A").stopped.as_ref().expect("A in error"))
        .message
        .finding();
    assert!(
        said.contains(
            "it lies in a directory that this check only reads, and it could NOT be recorded"
        ),
        "{said}"
    );
    let as_data = |c: &LibraryChecked, retired: &str| {
        assert_eq!(
            super::matter_session::matter_of(of(c, "A").stopped.as_ref().expect("A in error")),
            format!(
                r#"{{"artifact":{},"code":"checked-artifact-failed-to-load-part-way","lies_below":true,"module":{{"spelled":"A","whole":"A"}},"retired":{retired},"why":{{"not_yet_data":"why-of-the-loader"}}}}"#,
                serde_json::json!(a_below.display().to_string())
            )
        );
    };
    as_data(
        &c,
        r#"{"form":"stays-below","on":{"not_yet_data":"what-the-system-said"}}"#,
    );
    assert_eq!(holds(&x), before);
    let own = room.dir("own");
    let c = check(&texts, Some(own.clone()), vec![all_of(x.clone())]);
    let said = (of(&c, "A").stopped.as_ref().expect("A in error this run"))
        .message
        .finding();
    assert!(
        said.contains("failed to load part-way") && said.contains(&a_below.display().to_string()),
        "{said}"
    );
    as_data(&c, r#"{"form":"marked"}"#);
    let marker = std::fs::read_to_string(own.join("A.oantt")).expect("a marker");
    assert!(
        marker.starts_with(crate::artifact::SOURCE_ONLY_MARK),
        "{marker}"
    );
    assert_eq!(holds(&x), before);
    let c = check(&texts, Some(own.clone()), vec![all_of(x.clone())]);
    assert!(all_admitted(&c) && !loaded(of(&c, "A")) && read_in(of(&c, "A"), &own));
    assert_eq!(holds(&x), before);
}

/// Without a cache nothing is read from below; and a long name's file lies under `long/` below as in a cache.
#[test]
fn no_cache_no_reading_below_and_a_long_name_is_found() {
    let room = Room::new("rest");
    let texts = [("A", A), ("B", B)];
    let x = filled(&room, "x", &texts);
    let before = holds(&x);
    let c = check(&texts, None, vec![all_of(x.clone())]);
    for m in ["A", "B"] {
        assert_eq!(
            (&of(&c, m).origin, &of(&c, m).checked_file_at),
            (&ModuleOrigin::Source, &None)
        );
    }
    // (a cache's own directory that is no directory holds no file, and hides none below)
    let file = room.dir("a-file");
    std::fs::write(&file, b"").expect("written");
    let c = check(&texts, Some(file), vec![all_of(x.clone())]);
    assert!(loaded(of(&c, "A")) && read_in(of(&c, "A"), &x));
    assert_eq!(holds(&x), before);
    let long = "L".repeat(Cache::LONGEST_NAME_SPELLED + 1);
    let texts = [(&long[..], A)];
    let y = filled(&room, "y", &texts);
    let before = holds(&y);
    let below = holding(y.clone(), &[&long]);
    let long_names = below.dir.join("long");
    let c = check(&texts, Some(room.dir("own")), vec![below]);
    assert!(loaded(of(&c, &long)) && read_in(of(&c, &long), &long_names));
    assert_eq!(holds(&y), before);
}

/// A directory below that is the cache's own, lies inside it or holds it, through whatever link or `..`: the session is refused before
/// it reads a checked file or writes anything, for it writes the one and must never write the other. It is the session's one refusal,
/// and no report comes of which a verdict could be made.
#[test]
fn a_directory_below_that_does_not_lie_apart_from_the_cache_is_refused() {
    let room = Room::new("apart");
    let texts = [("A", A), ("B", B)];
    let x = filled(&room, "x", &texts);
    let link = room.dir("link-to-x");
    // (where Windows will not make links, the cases that need one are left out, and the others run)
    let mut links = crate::tests::try_link(&x, &link);
    // (a cache whose folder `records` is a link to `x`; a directory whose folder `long` is one)
    let (linked, links_back) = (room.dir("linked"), room.dir("links-back"));
    for (dir, folder) in [(&linked, "records"), (&links_back, "long")] {
        std::fs::create_dir_all(dir).expect("a folder");
        links &= crate::tests::try_link(&x, dir.join(folder));
    }
    let before = holds(&room.0);
    // (`A` is edited, so that a session that went on would have something to save)
    let edited = format!("{A}\nhelper : N\nhelper = z\n");
    let texts = [("A", &edited[..]), ("B", B)];
    for (tag, own, below, needs_a_link) in [
        ("the same", x.clone(), x.clone(), false),
        ("by a link", x.clone(), link.clone(), true),
        ("the cache by a link", link.clone(), x.clone(), true),
        ("by dots", x.clone(), x.join("long").join(".."), false),
        ("inside", x.clone(), x.join("long"), false),
        (
            "inside, and not there yet",
            x.clone(),
            x.join("not").join("there"),
            false,
        ),
        (
            "a folder of the cache is a link",
            linked.clone(),
            x.clone(),
            true,
        ),
        (
            "a folder below is a link",
            x.clone(),
            links_back.clone(),
            true,
        ),
        (
            "by dots through what is not there",
            x.clone(),
            room.dir("no").join("..").join("x"),
            false,
        ),
        ("records", x.clone(), x.join("records"), false),
        ("holds it", x.join("own"), x.clone(), false),
        (
            "holds it, by a link",
            link.join("deep").join("own"),
            x.clone(),
            true,
        ),
    ] {
        if needs_a_link && !links {
            continue;
        }
        let list = vec![all_of(room.dir("elsewhere")), all_of(below)];
        match try_check(&texts, Some(own), list, |o| o) {
            Err(SessionRefused::NotApart(said)) => {
                assert!(
                    said.contains("list directories outside the cache directory"),
                    "{tag}: {said}"
                );
            }
            other => panic!("{tag}: {:?}", other.map(|c| c.modules.len())),
        }
        assert_eq!(holds(&room.0), before, "{tag}");
    }
    // a link that leads nowhere, on the path of a folder that is read or written: what the session made there would lie
    // where the link points, which may be the other's folder. It cannot be told, so that is refused too
    let (to_be, dangling) = (room.dir("to-be-made"), room.dir("dangling"));
    links &= crate::tests::try_link(&to_be, &dangling);
    let half = room.dir("half");
    std::fs::create_dir_all(&half).expect("a folder");
    links &= crate::tests::try_link(to_be.join("long"), half.join("long"));
    let before = holds(&room.0);
    for (tag, own, below) in [
        (
            "below leads to a cache that is not made yet",
            to_be.clone(),
            dangling.clone(),
        ),
        ("its long does", to_be.clone(), half.clone()),
        ("the cache leads nowhere", dangling.clone(), x.clone()),
        ("the cache's long does", half.clone(), x.clone()),
    ]
    .into_iter()
    .filter(|_| links)
    {
        match try_check(&texts, Some(own), vec![all_of(below)], |o| o) {
            Err(SessionRefused::NotApart(said)) => {
                assert!(said.contains("leads nowhere"), "{tag}: {said}");
            }
            other => panic!("{tag}: {:?}", other.map(|c| c.modules.len())),
        }
        assert_eq!(holds(&room.0), before, "{tag}");
    }
    // (side by side is apart, also where one name begins with the other's; and the empty path is the working directory)
    let c = check(
        &texts,
        Some(room.dir("xx")),
        vec![all_of(x.clone()), all_of(PathBuf::new())],
    );
    assert!(all_admitted(&c));
}

/// Every road into a session takes the list: a file check's imports, a front end's entry.
#[test]
fn every_road_into_a_session_reads_below() {
    use crate::session::entry::{Entry, ImportLine};
    let room = Room::new("roads");
    let texts = [("A", A), ("B", B)];
    let x = filled(&room, "x", &texts);
    let before = holds(&x);
    let modules = || -> MemoryModules {
        MemoryModules((texts.iter().map(|(n, s)| (n.to_string(), s.to_string()))).collect())
    };
    let over = |own: PathBuf, below: Below, stack| CheckOptions {
        cache: Some(Cache {
            dir: own,
            threads: 0,
        }),
        cache_below: vec![below],
        ..CheckOptions::on(stack)
    };
    // a file check
    let (own, below, mut lib) = (room.dir("file"), all_of(x.clone()), modules());
    let c = antt_terms::with_large_stack(move |stack| {
        crate::session::check_with("from B use y\n", "M", &mut lib, over(own, below, stack))
    });
    for m in ["A", "B"] {
        let r = (c.modules.iter().find(|r| r.name == m)).expect("reported");
        assert!(
            loaded(r) && read_in(r, &x),
            "a file check, {m}: {:?}",
            r.origin
        );
    }
    // a front end's entry: nothing had to be elaborated, so nothing is saved
    let (own, below, mut lib) = (room.dir("entry"), all_of(x.clone()), modules());
    let saved = own.clone();
    antt_terms::with_large_stack(move |stack| {
        let line = ImportLine {
            module: "B".into(),
            at: crate::span::Span::new(0, 0),
        };
        let entry = Entry::open("M", &[line], &mut lib, over(own, below, stack)).expect("opens");
        assert!(entry.imports().iter().all(|(_, found)| found.is_ok()));
    });
    assert_eq!(holds(&saved), Vec::new());
    assert_eq!(holds(&x), before);
    // (the control: with no directory below, the entry's imports are elaborated and saved)
    let (own, mut lib) = (room.dir("entry-alone"), modules());
    let saved = own.clone();
    antt_terms::with_large_stack(move |stack| {
        let line = ImportLine {
            module: "B".into(),
            at: crate::span::Span::new(0, 0),
        };
        let opts = CheckOptions {
            cache_below: Vec::new(),
            ..over(own, all_of(PathBuf::new()), stack)
        };
        Entry::open("M", &[line], &mut lib, opts).expect("opens");
    });
    assert!(saved.join("A.oantt").is_file() && saved.join("B.oantt").is_file());
    // (and it refuses directories that do not lie apart)
    let (own, mut lib) = (x.clone(), modules());
    antt_terms::with_large_stack(move |stack| {
        use crate::session::entry::OpenError;
        let refused = Entry::open("M", &[], &mut lib, over(own.clone(), all_of(own), stack)).err();
        assert!(
            matches!(
                refused,
                Some(OpenError::Refused(SessionRefused::NotApart(_)))
            ),
            "{:?}",
            refused.map(|e| e.to_string())
        );
    });
}

/// A CHECKED FILE IN PART that lies below is not taken: not for its module, which is made from its text though all that is amiss in it is a skip, and has its file in the
/// cache's own directory from then on; and so not for what reads the module either, which goes by that file. What lies below is for handing on, and nobody may take such a file for an admitted
/// module's. The run says what a run over no cache says, row by row, and nothing below changes. So too where the caller wants no session.
#[test]
fn a_checked_file_in_part_is_not_taken_from_below() {
    let fails =
        "abbrev pub good : Type 1\ngood = Type 0\n\nabbrev pub bad : Type 0\nbad = Type 0\n";
    let waits = "from A use good, bad\n\nabbrev pub fine : Type 1\nfine = good\n\nabbrev pub waits : Type 1\nwaits = bad\n";
    let top = "from A use good\nfrom S use fine\n\nabbrev pub b : Type 1\nb = fine\n";
    let texts = [("A", fails), ("S", waits), ("B", top)];
    let room = Room::new("in-part");
    let low = room.dir("low");
    check(&texts, Some(low.clone()), Vec::new());
    let head = |dir: &Path, module: &str| {
        let bytes = std::fs::read(dir.join(format!("{module}.oantt"))).expect("a file");
        crate::artifact::Header::parse(&bytes).expect("a head")
    };
    assert_eq!(head(&low, "A").refused, ["bad"], "PREMISE");
    assert!(
        head(&low, "S").skipped.is_some() && head(&low, "S").refused.is_empty(),
        "PREMISE"
    );
    assert!(
        !head(&low, "B").in_part() && !head(&low, "B").source_only,
        "PREMISE"
    );
    // (PREMISE: in the cache's own directory the skip's file is taken)
    let own_again = check(&texts, Some(low.clone()), Vec::new());
    assert!(matches!(
        of(&own_again, "S").origin,
        ModuleOrigin::ArtifactInPart { .. }
    ));
    let before = holds(&low);
    let rows = |c: &LibraryChecked| -> Vec<_> {
        (c.modules
            .iter()
            .flat_map(|m| m.decls.iter().map(|d| (m.name.clone(), d))))
        .filter(|(_, d)| d.status != Status::Admitted)
        .map(|(m, d)| {
            let words: Vec<_> = d.errors.iter().map(|e| e.words().into_owned()).collect();
            (m, d.name.clone(), d.status, words)
        })
        .collect()
    };
    let uncached = check(&texts, None, Vec::new());
    assert_eq!(rows(&uncached).len(), 2, "PREMISE");
    for session_wanted in [true, false] {
        let own = room.dir(&format!("own-{session_wanted}"));
        for run in 1..=2 {
            let c = check_under(
                &texts,
                Some(own.clone()),
                vec![all_of(low.clone())],
                move |o| CheckOptions {
                    session_wanted,
                    ..o
                },
            );
            assert_eq!(rows(&c), rows(&uncached), "run {run}");
            assert!(!c.accepted());
            for module in ["A", "S"] {
                assert!(
                    !read_in(of(&c, module), &low) || run == 1,
                    "{module}, run {run}"
                );
                assert!(head(&own, module).in_part(), "{module}, run {run}");
            }
            assert_eq!(
                of(&c, "A").origin,
                ModuleOrigin::SourceCachedInPart,
                "run {run}"
            );
            match run {
                1 => {
                    assert_eq!(of(&c, "S").origin, ModuleOrigin::SourceCachedInPart);
                    let CheckedFile::PassedOver(why) = &of(&c, "S").checked_file else {
                        panic!("{:?}", of(&c, "S").checked_file)
                    };
                    assert!(why.contains("lies in a directory below"), "{why}");
                }
                // (its own directory's file)
                _ => assert!(
                    matches!(of(&c, "S").origin, ModuleOrigin::ArtifactInPart { .. })
                        && read_in(of(&c, "S"), &own),
                    "{:?}",
                    of(&c, "S").origin
                ),
            }
            assert!(of(&c, "B").accepted(), "run {run}");
            assert_eq!(holds(&low), before, "run {run}");
        }
    }
}

/// The one door by which the place of a file that was read leaves `session/below.rs` as a path is `ReadFrom::told`, and
/// two lines call it, each for a report: of a module that was visited, and of a root that stands as judged. (What that file's head says of writes rests on this.)
#[test]
fn the_place_of_a_file_that_was_read_goes_out_to_the_report_alone() {
    let sources = [
        include_str!("../session.rs"),
        include_str!("../session/admit.rs"),
        include_str!("../session/checked.rs"),
        include_str!("../session/checking.rs"),
        include_str!("../session/checks.rs"),
        include_str!("../session/declarations.rs"),
        include_str!("../session/entry.rs"),
        include_str!("../session/fetched.rs"),
        include_str!("../session/files.rs"),
        include_str!("../session/functions.rs"),
        include_str!("../session/graph.rs"),
        include_str!("../session/groups.rs"),
        include_str!("../session/options.rs"),
        include_str!("../session/prelude.rs"),
        include_str!("../session/recorded.rs"),
        include_str!("../session/reports.rs"),
        include_str!("../session/rests.rs"),
        include_str!("../session/words/runs.rs"),
        include_str!("../session/words/shown.rs"),
        include_str!("../session/standing.rs"),
        include_str!("../session/words/stops.rs"),
        include_str!("../session/texts.rs"),
        include_str!("../session/standing/source.rs"),
        include_str!("../artifact.rs"),
        include_str!("../records.rs"),
    ];
    let calls: usize = (sources.iter())
        .map(|s| s.matches("ReadFrom::told").count() + s.matches(".told()").count())
        .sum();
    assert_eq!(calls, 2);
}

/// What is fetched ahead of a module's turn is held to the file's checksum, as what is read at the turn is: a file whose head holds and whose body does not is not taken.
#[test]
fn a_damaged_file_below_that_is_fetched_ahead_is_not_taken() {
    let room = Room::new("fetched-sum");
    let c_text = "from A use N\nfrom B use y\n\npub c : N\nc = y\n";
    let texts = [("A", A), ("B", B), ("C", c_text)];
    let x = filled(&room, "x", &texts);
    let file = x.join(crate::session::FileBelow::Checked("B").place_in(Path::new("")));
    let mut bytes = std::fs::read(&file).expect("read");
    let body = crate::artifact::Header::parse(&bytes)
        .expect("it parses")
        .body_start;
    bytes[body + 1] ^= 1;
    std::fs::write(&file, bytes).expect("written");
    let c = check_under(&texts, Some(room.dir("own")), vec![all_of(x)], |o| {
        CheckOptions {
            session_wanted: false,
            places: Some(std::sync::Arc::new(crate::session::Drawn(2, 1))),
            ..o
        }
    });
    assert!(all_admitted(&c));
    assert!(of(&c, "B").origin.taken_from_its_file().is_none());
}
