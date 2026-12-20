// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! Files below the cache that the host keeps in an archive ([`Below::archive`]).

use super::*;
use crate::session::{Archive, FileBelow};
use std::io::ErrorKind;
use std::sync::{Arc, Mutex};

/// The files of a directory as they were when this was made, by their places in it. `None`: a folder, or a file that could not be read.
#[derive(Debug)]
struct Packed {
    files: Map<PathBuf, Option<Vec<u8>>>,
    parts: Vec<String>,
    /// from the second opening of a file on, these bytes in place of its own
    later: Map<PathBuf, Vec<u8>>,
    /// the length that it states of every file, if not the true one
    says: Option<u64>,
    /// its readers fail where the file ends
    fails: bool,
    anywhere: bool,
    /// no cluster of a part can be read by itself
    fails_late: bool,
    opened: Mutex<Vec<PathBuf>>,
}

struct Fails;

impl std::io::Read for Fails {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(ErrorKind::TimedOut.into())
    }
}

impl Packed {
    fn of(dir: &Path) -> Packed {
        let files = holds(dir).into_iter().map(|(path, ..)| {
            let place = path.strip_prefix(dir).expect("in the directory");
            (place.to_path_buf(), std::fs::read(&path).ok())
        });
        let plain = Below {
            dir: dir.to_path_buf(),
            modules: Default::default(),
            under: Vec::new(),
            archive: None,
        };
        Packed {
            files: files.collect(),
            parts: (crate::session::part_names(&crate::session::Lower::of(&[plain])).into_iter())
                .map(|it| it.0.into())
                .collect(),
            later: Map::default(),
            says: None,
            fails: false,
            anywhere: ANYWHERE.get(),
            fails_late: FAILS_LATE.get(),
            opened: Mutex::default(),
        }
    }
}

impl Archive for Packed {
    fn open(&self, file: FileBelow<'_>) -> std::io::Result<(u64, Box<dyn std::io::Read + '_>)> {
        let place = file.place_in(Path::new(""));
        let held = self.files.get(&place).ok_or(ErrorKind::NotFound)?;
        let mut bytes = held.as_ref().ok_or(ErrorKind::IsADirectory)?;
        let mut opened = self.opened.lock().expect("no panic under the lock");
        if opened.contains(&place) {
            bytes = self.later.get(&place).unwrap_or(bytes);
        }
        opened.push(place);
        let length = self.says.unwrap_or(bytes.len() as u64);
        match self.fails {
            true => Ok((length, Box::new(std::io::Read::chain(&bytes[..], Fails)))),
            false => Ok((length, Box::new(&bytes[..]))),
        }
    }

    fn open_from(
        &self,
        file: FileBelow<'_>,
        from: u64,
    ) -> std::io::Result<Box<dyn std::io::Read + '_>> {
        let mut all = Vec::new();
        self.open(file)?.1.read_to_end(&mut all)?;
        let late = crate::artifact::Header::parse(&all).is_ok_and(|it| {
            (from as usize).wrapping_sub(it.body_start) < it.kernel_items(&all).len()
        });
        match self.fails_late && late {
            true => Err(ErrorKind::TimedOut.into()),
            false => Ok(Box::new(std::io::Cursor::new(
                all.split_off(all.len().min(from as usize)),
            ))),
        }
    }

    fn begins_anywhere(&self) -> bool {
        self.anywhere
    }

    fn parts(&self) -> Vec<String> {
        self.parts.clone()
    }

    fn has_rests(&self) -> bool {
        (self.files.sorted()).any(|(place, _)| place.extension().is_some_and(|it| it == "rests"))
    }
}

thread_local! {
    /// `Some`: this thread's tests run over archives, and these have been made so far.
    static MADE: std::cell::RefCell<Option<Vec<Arc<Packed>>>> = const { std::cell::RefCell::new(None) };
    static ANYWHERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub(in crate::tests) static FAILS_LATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// For the name of a test's folder: the same test may be running without archives on another thread.
pub(in crate::tests) fn tag() -> &'static str {
    MADE.with_borrow(|made| if made.is_some() { "-archived" } else { "" })
}

/// `below`; or under [`over_archives`] an archive of its directory as that is now, at a place in the directory where nothing lies.
pub(in crate::tests) fn as_this_test_has_it(below: Below) -> Below {
    MADE.with_borrow_mut(|made| match made {
        None => below,
        Some(made) => {
            made.push(Arc::new(Packed::of(&below.dir)));
            Below {
                dir: below.dir.join("archive"),
                archive: made.last().map(|last| Arc::clone(last) as Arc<dyn Archive>),
                ..below
            }
        }
    })
}

/// Runs `tests` with every directory below in an archive, and again in one that begins anywhere. Each has to open a file in one. Returns the places of all files that were opened.
pub(in crate::tests) fn over_archives(tests: &[fn()]) -> Vec<PathBuf> {
    let mut opened = Vec::new();
    let twice = |it| [(it, false), (it, true)];
    for ((k, test), anywhere) in tests.iter().enumerate().flat_map(twice) {
        MADE.set(Some(Vec::new()));
        ANYWHERE.set(anywhere);
        test();
        ANYWHERE.set(false);
        let before = opened.len();
        for packed in MADE.take().expect("set above") {
            opened.append(&mut packed.opened.lock().expect("no panic under the lock"));
        }
        assert!(opened.len() > before, "test {k} opened nothing");
    }
    opened
}

#[test]
fn what_holds_of_a_directory_holds_of_an_archive() {
    over_archives(&[
        a_file_below_is_taken_where_it_lies_and_nothing_is_written,
        a_module_is_taken_only_from_a_directory_that_holds_its_name,
        of_two_files_the_first_that_is_met_is_the_modules,
        a_stale_file_below_is_not_believed,
        what_a_file_below_shows_is_read_again_for_a_later_reader,
        a_file_below_that_still_holds_is_taken_where_it_lies,
        the_refreshed_copy_of_a_file_below_goes_into_the_caches_own_directory,
        a_foreign_file_below_is_not_believed,
        a_file_below_that_was_made_under_a_larger_step_limit_is_passed_over,
        a_bad_file_below_is_hidden_by_a_marker_in_the_caches_own_directory,
        no_cache_no_reading_below_and_a_long_name_is_found,
        every_road_into_a_session_reads_below,
        a_checked_file_in_part_is_not_taken_from_below,
    ]);
}

#[test]
fn an_archive_is_asked_only_for_the_parts_that_it_lists() {
    let room = Room::new("archive-lists");
    let holding = |tag: &str, lists: &[&str]| {
        let mut packed = Packed::of(&room.dir("nothing"));
        let place = FileBelow::Part("M.a").place_in(Path::new(""));
        packed.files.insert(place, Some(tag.into()));
        packed.parts = lists.iter().map(|name| name.to_string()).collect();
        archived(room.dir(tag), packed)
    };
    let below = [
        holding("x", &["M.a", "M.b"]),
        holding("y", &["M", "M.ab"]),
        holding("z", &["M.a"]),
    ];
    let below = crate::session::Lower::of(&below);
    let names = crate::session::part_names(&below);
    assert_eq!(
        crate::session::parts_of(&below, &names, "M.a"),
        [(b"x".to_vec().into(), 0), (b"z".to_vec().into(), 2)]
    );
}

/// A folder is listed once, its `long` folder too. One that cannot be listed is asked for each file.
#[test]
#[cfg_attr(
    windows,
    ignore = "a path through a file gives NotFound on Windows, NotADirectory elsewhere, and session/below.rs counts NotFound as absent, not as damage"
)]
fn a_folder_of_parts_is_asked_only_for_what_it_lists() {
    let room = Room::new("folder-lists");
    let long = format!("M.{}", "l".repeat(200));
    let put = |tag: &str, name: &str| {
        let part = FileBelow::Part(name).place_in(&room.dir(tag));
        std::fs::create_dir_all(part.parent().expect("a folder")).expect("made");
        std::fs::write(part, tag).expect("written");
    };
    (["x", "y", "z"].iter()).for_each(|tag| put(tag, "M.a"));
    put("y", &long);
    std::fs::write(room.dir("z").join("carried/long"), "no folder").expect("written");
    let below = crate::session::Lower::of(&["x", "y", "z"].map(|tag| all_of(room.dir(tag))));
    let places = |name: &str| {
        let met = crate::session::parts_of(&below, &Vec::new(), name);
        Vec::from_iter(met.into_iter().map(|it| it.1))
    };
    assert_eq!((places("M.a"), places("M")), (vec![0, 1, 2], vec![]));
    assert_eq!(places(&long), [1, 2]);
    (["x", "z"].iter()).for_each(|tag| put(tag, "M.b"));
    assert_eq!(places("M.b"), [2]);
}

/// On one thread as on several. A false length changes nothing, unless it is too large to reserve.
#[test]
fn equal_copies_of_a_part_are_folded() {
    let room = Room::new("archive-copies");
    let long = |last: u8| [vec![7; 3 << 20], vec![last]].concat();
    let holding = |at: usize| {
        let mut packed = Packed::of(&room.dir("nothing"));
        let bytes = match at {
            200 | 350 => long(0),
            300 => long(1),
            _ => vec![(at % 3) as u8; 1 + at % 3],
        };
        (packed.files).insert(FileBelow::Part("M.a").place_in(Path::new("")), Some(bytes));
        packed.parts = vec!["M.a".to_string()];
        packed.says = [(10, 0), (11, 99), (350, 1), (20, u64::MAX)]
            .into_iter()
            .find_map(|(it, says)| (it == at).then_some(says));
        packed.fails = at == 330;
        if at == 397 {
            let folder = room.dir("folder");
            let part = FileBelow::Part("M.a").place_in(&folder);
            std::fs::create_dir_all(part.parent().expect("a folder")).expect("made");
            std::fs::write(part, [1; 2]).expect("written");
            return all_of(folder);
        }
        archived(room.dir(&at.to_string()), packed)
    };
    let below = Vec::from_iter((0..400).map(holding));
    let equal = crate::session::Lower::of(&[0, 3, 6].map(holding));
    let names = crate::session::part_names(&equal);
    let met = crate::session::parts_of(&equal, &names, "M.a");
    assert_eq!(met, [(vec![0].into(), 2), (vec![0].into(), 2)]);
    for helpers in [0, 3] {
        let mut below = crate::session::Lower::of(&below);
        below.helpers = helpers;
        let names = crate::session::part_names(&below);
        let met = crate::session::parts_of(&below, &names, "M.a");
        let expected = [
            (vec![0], 399),
            (vec![1; 2], 397),
            (vec![2; 3], 398),
            (vec![], 330),
            (long(0), 350),
            (long(1), 300),
        ];
        assert!(met == expected.map(|(it, at)| (it.into(), at)), "{helpers}");
        assert!(below.unread().is_some_and(|it| it.contains("memory")));
    }
}

/// An archive of `dir` that begins anywhere. `later`: [`Packed::later`].
pub(in crate::tests) fn anywhere(
    dir: &Path,
    later: Option<(PathBuf, Vec<u8>)>,
) -> Arc<dyn Archive> {
    let mut packed = Packed::of(dir);
    packed.anywhere = true;
    packed.later.extend(later);
    Arc::new(packed)
}

/// All of `packed`, with a plain file at the place that is named for it.
fn archived(at: PathBuf, packed: impl Into<Arc<Packed>>) -> Below {
    std::fs::write(&at, b"the host's own bytes").expect("written");
    Below {
        archive: Some(packed.into()),
        ..all_of(at)
    }
}

/// The report names a file of an archive by its place under the archive's path. A file that the archive lacks is looked for in the next place. One
/// that it has and cannot give hides the next place.
#[test]
fn a_file_that_is_lacking_and_one_that_cannot_be_read() {
    let room = Room::new("archive-lacks");
    let texts = [("A", A), ("B", B)];
    let x = filled(&room, "x", &texts);
    let a = FileBelow::Checked("A").place_in(Path::new(""));
    let run = |tag: &str, session_wanted: bool, edit: &dyn Fn(&mut Packed)| {
        let mut packed = Packed::of(&x);
        edit(&mut packed);
        let tag = format!("{tag}-{session_wanted}");
        let at = room.dir(&format!("{tag}.pack"));
        let below = vec![archived(at.clone(), packed), all_of(x.clone())];
        let c = check_under(&texts, Some(room.dir(&tag)), below, move |o| CheckOptions {
            session_wanted,
            ..o
        });
        assert!(all_admitted(&c), "{tag}");
        let a = of(&c, "A");
        (loaded(a), a.checked_file_at.clone(), at.join("A.oantt"))
    };
    for wanted in [true, false] {
        let (taken, at, in_the_archive) = run("whole", wanted, &|_| {});
        assert_eq!((taken, at), (true, Some(in_the_archive)));
        let (taken, at, in_the_archive) = run("short", wanted, &|p| p.says = Some(0));
        assert_eq!((taken, at), (true, Some(in_the_archive)));
        let (taken, at, _) = run("lacking", wanted, &|p| drop(p.files.remove(&a)));
        assert_eq!((taken, at), (true, Some(x.join("A.oantt"))));
        let (taken, at, _) = run("unreadable", wanted, &|p| {
            p.files.insert(a.clone(), None);
        });
        assert_eq!((taken, at), (false, None));
    }
    // (with the session wanted, each file is read to its end at once)
    let (taken, at, _) = run("failing", true, &|p| p.fails = true);
    assert_eq!((taken, at), (false, None));
    let (taken, at, _) = run("vast", true, &|p| p.says = Some(u64::MAX));
    assert_eq!((taken, at), (false, None));
}

/// Under `allow_holes` a root stands over a file of an archive, as over one in a directory below, while the file keeps its length.
#[test]
fn a_root_stands_over_a_file_of_an_archive() {
    let room = Room::new("archive-stands");
    let texts = [("A", A), ("B", B)];
    let x = filled(&room, "x", &texts);
    let stands = |says: Option<u64>| {
        let packed = Packed {
            says,
            ..Packed::of(&x)
        };
        let below = vec![archived(room.dir("pack"), packed)];
        let c = check_under(&texts, Some(room.dir("own")), below, |o| CheckOptions {
            session_wanted: false,
            allow_holes: true,
            ..o
        });
        use crate::{artifact::Validity::StandsAsJudged, session::CheckedFile::Held};
        matches!(of(&c, "B").checked_file, Held(StandsAsJudged))
    };
    assert_eq!([None, None, Some(1)].map(stands), [false, true, false]);
}

/// A check reads a file's head first and the rest later. If the archive then gives another file, neither is taken.
#[test]
fn a_file_that_changes_between_two_openings_is_not_believed() {
    let room = Room::new("archive-changes");
    let x = filled(&room, "x", &[("A", A)]);
    let other = A.replace("abbrev pub x : N\nx = z", "abbrev pub x : N\nx = s z");
    let y = filled(&room, "y", &[("A", &other)]);
    let mut packed = Packed::of(&x);
    let a = FileBelow::Checked("A").place_in(Path::new(""));
    let of_the_other_text = std::fs::read(y.join(&a)).expect("read");
    packed.later.insert(a.clone(), of_the_other_text);
    let packed = Arc::new(packed);
    let wrong = "from A use N, z, s, x\n\npub p : Id N x (s z)\np = refl\n";
    let c = check_under(
        &[("A", A), ("C", wrong)],
        Some(room.dir("own")),
        vec![archived(room.dir("x.pack"), Arc::clone(&packed))],
        |o| CheckOptions {
            session_wanted: false,
            ..o
        },
    );
    assert_eq!(*packed.opened.lock().expect("free"), [a.clone(), a]);
    assert!(!loaded(of(&c, "A")));
    assert_eq!(of(&c, "C").decls[0].status, Status::Rejected);
}

/// An archive whose path lies in the cache's own directory is refused, as a directory there is.
#[test]
fn an_archive_in_the_caches_own_directory_is_refused() {
    let room = Room::new("archive-inside");
    let texts = [("A", A), ("B", B)];
    let own = filled(&room, "own", &texts);
    let below = vec![archived(own.join("A.pack"), Packed::of(&own))];
    let refused = try_check(&texts, Some(own), below, |o| o);
    assert!(matches!(refused, Err(SessionRefused::NotApart(_))));
}
