// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! What a check tells while it runs ([`Progress`], [`Event`]): which events, in which order, on which thread; that what is told
//! of a module is what the check's answer says of it; and that a check says and writes the same with a listener and without. Then what a check
//! that started over says of the file that made it ([`crate::session::FirstAttempt`]). (On threads, and over every fixture:
//! crates/antt/tests/walks_oracle.rs.)

use super::axioms::{Room, over, run_over};
use crate::artifact::{Refused, Validity};
use crate::hash::Map;
use crate::session::entry::{Entry, ImportLine};
use crate::session::{
    Cache, CheckOptions, CheckedFile, Event, LibraryChecked, MemoryModules, ModuleOrigin,
    ModuleReport, Progress, Verdict, check_modules, check_with, print_modules,
};
use std::sync::{Arc, Mutex};

/// What was told of a module at its `Done`.
#[derive(Debug, PartialEq)]
pub(super) struct Told {
    module: String,
    library: Option<String>,
    origin: ModuleOrigin,
    verdict: Verdict,
}

impl Told {
    /// What is to have been told of the module whose report this is.
    fn by(m: &ModuleReport) -> Told {
        Told {
            module: m.name.clone(),
            library: m.library.clone(),
            origin: m.origin.clone(),
            verdict: m.verdict(),
        }
    }
}

/// What a listener heard.
#[derive(Default)]
pub(super) struct Heard {
    /// each event, in a line
    pub(super) lines: Vec<String>,
    pub(super) told: Vec<Told>,
    /// what each `Done` said was to come
    to_come: Vec<usize>,
    /// the thread of each call
    threads: Vec<std::thread::ThreadId>,
}

/// An origin in a word or two.
fn came(origin: &ModuleOrigin) -> &'static str {
    match origin {
        ModuleOrigin::Artifact { .. } => "from its file",
        ModuleOrigin::ArtifactInPart { .. } => "from its file, which is in part",
        ModuleOrigin::Source => "checked",
        ModuleOrigin::SourceCached => "checked, file written",
        ModuleOrigin::SourceCachedInPart => "checked, file written in part",
        ModuleOrigin::SourceOnly(_) | ModuleOrigin::SourceUnwritten(_) => "checked, no file",
    }
}

/// A listener that writes down all that it hears.
pub(super) fn listener() -> (Progress, Arc<Mutex<Heard>>) {
    let heard = Arc::new(Mutex::new(Heard::default()));
    let theirs = Arc::clone(&heard);
    let progress = Progress::to(move |event| {
        let mut heard = theirs.lock().expect("no call has panicked");
        heard.threads.push(std::thread::current().id());
        let line = match event {
            Event::Begun { module } => format!("begun {module}"),
            Event::Done {
                module,
                library,
                origin,
                verdict,
                to_come,
            } => {
                heard.to_come.push(to_come);
                heard.told.push(Told {
                    module: module.to_string(),
                    library: library.map(str::to_string),
                    origin: origin.clone(),
                    verdict,
                });
                format!("done {module}: {}, {verdict:?}", came(origin))
            }
            Event::StartsOver => "starts over".to_string(),
        };
        heard.lines.push(line);
    });
    (progress, heard)
}

/// `run` on a large stack, with a listener in the options that it is handed, and with what the listener writes to. Every call came on
/// the thread that ran it.
fn listening<R: Send + 'static>(
    run: impl FnOnce(CheckOptions, Arc<Mutex<Heard>>) -> R + Send + 'static,
) -> (R, Heard) {
    let (progress, heard) = listener();
    let theirs = Arc::clone(&heard);
    let (ran, caller) = antt_terms::with_large_stack(move |stack| {
        let opts = CheckOptions {
            progress: Some(progress),
            ..CheckOptions::on(stack)
        };
        (run(opts, theirs), std::thread::current().id())
    });
    let heard = std::mem::take(&mut *heard.lock().expect("no call has panicked"));
    assert!(heard.threads.iter().all(|thread| *thread == caller));
    // (and that is another thread than this one, so the comparison can fail)
    assert_ne!(caller, std::thread::current().id());
    (ran, heard)
}

/// [`run_over`] with a listener.
fn heard_over(
    texts: &[(&str, &str)],
    roots: &[&str],
    under: impl FnOnce(CheckOptions) -> CheckOptions + Send + 'static,
) -> (LibraryChecked, Heard) {
    let map = memory(texts);
    let roots: Vec<String> = roots.iter().map(|r| r.to_string()).collect();
    listening(move |opts, _| {
        check_modules(&roots, &mut MemoryModules(map), under(opts)).expect("the session opens")
    })
}

fn memory(texts: &[(&str, &str)]) -> Map<String, String> {
    (texts.iter())
        .map(|(n, s)| (n.to_string(), s.to_string()))
        .collect()
}

/// Holds what was told to the two lists that were handed back. The modules that were told are those of the two lists together, each
/// once; each list has its modules in the order in which they were told; and what was told of a module is what its report says.
pub(super) fn held_to(told: &[Told], lists: [&[ModuleReport]; 2]) {
    assert_eq!(told.len(), lists[0].len() + lists[1].len());
    for list in lists {
        let of_the_list = |t: &&Told| list.iter().any(|m| m.name == t.module);
        let told: Vec<&Told> = told.iter().filter(of_the_list).collect();
        let handed_back: Vec<Told> = list.iter().map(Told::by).collect();
        assert_eq!(told, handed_back.iter().collect::<Vec<_>>());
    }
}

fn held_to_the_answer(heard: &Heard, c: &LibraryChecked) {
    held_to(&heard.told, [&c.modules, &c.opened_for_nothing]);
    assert_eq!(heard.to_come.last(), Some(&0));
}

const LOW: &str = "pub data Two : Type 0 where\n  ff : Two\n  tt : Two\n";
const MID: &str = "from Low use Two, tt\n\npub m : Two\nm = tt\n";
const TOP: &str = "from Mid use m\nfrom Low use Two\n\npub t : Two\nt = m\n";
const SIDE: &str = "pub s : Type 1\ns = Type 0\n";
const FOUR: [&str; 4] = ["Low", "Mid", "Side", "Top"];

fn four<'t>(mid: &'t str, top: &'t str) -> [(&'static str, &'t str); 4] {
    [("Low", LOW), ("Mid", mid), ("Side", SIDE), ("Top", top)]
}

/// With no cache. A module that is checked from source has begun and is then done. One whose text does not parse has not begun. One in which a
/// declaration is refused, and one that stops at a `use` line, have. A root that cannot be loaded is told after all the others.
#[test]
fn each_module_is_told_once_in_the_order_of_the_reports() {
    let texts = [
        ("Low", LOW),
        ("Mid", MID),
        ("Unparsed", "pub x : (\n"),
        ("Wrong", "from Low use Two\n\npub w : Two\nw = Two\n"),
        (
            "AtAUse",
            "from Nowhere use x\n\npub y : Type 1\ny = Type 0\n",
        ),
    ];
    let roots = ["Gone", "Low", "Mid", "Unparsed", "Wrong", "AtAUse"];
    let (c, heard) = heard_over(&texts, &roots, |opts| opts);
    assert_eq!(
        heard.lines,
        [
            "begun Low",
            "done Low: checked, Accepted",
            "begun Mid",
            "done Mid: checked, Accepted",
            "done Unparsed: checked, RejectedUser",
            "begun Wrong",
            "done Wrong: checked, RejectedUser",
            "begun AtAUse",
            "done AtAUse: checked, RejectedUser",
            "done Gone: checked, RejectedUser",
        ]
    );
    held_to_the_answer(&heard, &c);
    assert!(c.opened_for_nothing.is_empty() && c.first_attempt.is_none());
}

/// Over a cache. A module that is taken from its checked file has not begun, whether it is loaded or left unopened, and also where it is
/// left unopened at its turn and opened later, for a module above it that is checked from source.
#[test]
fn a_module_that_is_taken_from_its_file_has_not_begun() {
    let room = Room::new("progress-files");
    let dir = || room.0.join("c");
    let (c, cold) = heard_over(&four(MID, TOP), &FOUR, over(dir(), false));
    assert_eq!(
        cold.lines,
        [
            "begun Low",
            "done Low: checked, file written, Accepted",
            "begun Mid",
            "done Mid: checked, file written, Accepted",
            "begun Side",
            "done Side: checked, file written, Accepted",
            "begun Top",
            "done Top: checked, file written, Accepted",
        ]
    );
    held_to_the_answer(&cold, &c);
    let from_files = [
        "done Low: from its file, Accepted",
        "done Mid: from its file, Accepted",
        "done Side: from its file, Accepted",
        "done Top: from its file, Accepted",
    ];
    let unopened = |c: &LibraryChecked| -> Vec<bool> {
        let left =
            |m: &ModuleReport| matches!(m.checked_file, CheckedFile::Held(how) if how.unopened());
        c.modules.iter().map(left).collect()
    };
    for session_wanted in [false, true] {
        // (without the record of what was judged, by which no file would be looked at)
        super::without_the_record(&dir());
        let (c, warm) = heard_over(&four(MID, TOP), &FOUR, over(dir(), session_wanted));
        assert_eq!(warm.lines, from_files, "{session_wanted}");
        held_to_the_answer(&warm, &c);
        assert_eq!(unopened(&c), [!session_wanted; 4], "PREMISE");
    }
    let edited = format!("{TOP}-- edited\n");
    // (Without the record of what was judged: by it `Side` would not be visited, and would be told last. `tests/standing.rs` holds what is told of a root that stands.)
    super::without_the_record(&dir());
    let (c, heard) = heard_over(&four(MID, &edited), &FOUR, over(dir(), false));
    assert_eq!(
        heard.lines,
        [
            "done Low: from its file, Accepted",
            "done Mid: from its file, Accepted",
            "done Side: from its file, Accepted",
            "begun Top",
            "done Top: checked, file written, Accepted",
        ]
    );
    held_to_the_answer(&heard, &c);
    // (Low and Mid were left unopened when they were told, and opened at Top's turn)
    assert_eq!(unopened(&c), [false, false, true, false], "PREMISE");
    let loaded =
        |m: &ModuleReport| matches!(m.checked_file, CheckedFile::Held(Validity::Loaded { .. }));
    assert!(loaded(&c.modules[0]) && loaded(&c.modules[1]), "PREMISE");
}

/// A check that starts over says so, once, and then tells every module again. What was told before is the first attempt's reports, and what was
/// told after is the reports. And the answer says on account of which module's file the first attempt gave up, and why. (The texts, and
/// the file that cannot be loaded: `tests::modules`, `a_check_that_started_over_hands_out_its_first_attempts_reports`.)
#[test]
fn a_check_that_starts_over_says_so_and_tells_every_module_again() {
    let a = "pub data N : Type 0 where\n  z : N\n  s : N → N\n\nabbrev pub x : N\nx = z\n";
    let k = "pub data W : Type 0 where\n  w : W\n";
    let m = "from K use W, w\n\nabbrev pub v : W\nv = w\n";
    let b = "from A use N, x\n\nabbrev pub y : N\ny = x\n";
    let room = Room::new("progress-starts-over");
    let dir = || room.0.join("c");
    let roots = ["A", "K", "M", "B"];
    let cold = run_over(
        &[("A", a), ("K", k), ("M", m), ("B", b)],
        &roots,
        over(dir(), false),
    );
    assert!(cold.accepted(), "PREMISE");
    let path = (Cache {
        dir: dir(),
        threads: 0,
    })
    .path_of("A");
    let mut bytes = std::fs::read(&path).expect("A's cached file");
    let items = (crate::artifact::Header::parse(&bytes).expect("a header")).body_start;
    bytes[items] ^= 1;
    let bytes = crate::artifact::resealed(&bytes).expect("a body line");
    std::fs::write(&path, &bytes).expect("written");
    let (grown, edited) = (
        format!("{m}\nabbrev pub fresh : W\nfresh = w\n"),
        format!("{b}-- edited\n"),
    );
    let texts = [("A", a), ("K", k), ("M", &*grown), ("B", &*edited)];
    // (Without the record of what was judged: by it the first attempt would be asked for the two edited roots alone, and would come to the four modules in another order.)
    super::without_the_record(&dir());
    let (c, heard) = heard_over(&texts, &roots, over(dir(), false));
    assert_eq!(
        heard.lines,
        [
            "done A: from its file, Accepted",
            "done K: from its file, Accepted",
            "begun M",
            "done M: checked, file written, Accepted",
            "starts over",
            "begun A",
            "done A: checked, no file, Accepted",
            "done K: from its file, Accepted",
            "begun M",
            "done M: checked, file written, Accepted",
            "begun B",
            "done B: checked, no file, Accepted",
        ]
    );
    let (first, second) = heard.told.split_at(3);
    let given_up = c.first_attempt.as_deref().expect("it started over");
    held_to(first, [&given_up.modules, &[]]);
    held_to(second, [&c.modules, &c.opened_for_nothing]);
    assert_eq!(given_up.module, "A");
    assert!(
        matches!(&given_up.why, Refused::NothingAdmitted(_)),
        "{:?}",
        given_up.why
    );
}

/// Where the file is sound, and it is this run's stack that cannot follow it, the answer says that: a limit, and no fault of the file. (The
/// texts: `tests::modules`, `a_file_that_cannot_be_opened_later_starts_the_check_over`.)
#[test]
fn a_check_that_started_over_at_a_limit_says_so() {
    let a = "pub data N : Type 0 where\n  z : N\n  s : N → N\n\nabbrev pub P : N → Type 0\nP n = N\n\nabbrev pub x : N\nx = z\n\nabbrev pub deep : P 60000\ndeep = z\n";
    // (`B` names `deep`: of a cached module only what is asked for is loaded)
    let b = "from A use N, deep\n\nabbrev pub y : N\ny = deep\n";
    let room = Room::new("progress-limit");
    let cold = run_over(
        &[("A", a), ("B", b)],
        &["A", "B"],
        over(room.0.join("c"), false),
    );
    assert!(cold.accepted(), "PREMISE");
    let (dir, edited) = (room.0.join("c"), format!("{b}-- edited\n"));
    let map = memory(&[("A", a), ("B", &edited)]);
    let c = antt_terms::with_large_stack(move |_| {
        let small = antt_terms::StackBudget::at_thread_entry(2 << 20);
        let roots = ["A".to_string(), "B".to_string()];
        let opts = over(dir, false)(CheckOptions::on(small));
        check_modules(&roots, &mut MemoryModules(map), opts).expect("the session opens")
    });
    let given_up = c.first_attempt.as_deref().expect("it started over");
    assert_eq!(given_up.module, "A");
    assert!(
        matches!(&given_up.why, Refused::AtLimit(..)),
        "{:?}",
        given_up.why
    );
}

/// At a module's turn its file is judged by its head and what it shows, and the rest is read when the module is wanted. Here the listener, told that `A` is done, takes the
/// file away, or spoils a byte of it: so it fails before anything of it is decoded. The check starts over, and says on account of which module, and that nothing came in.
#[test]
fn a_file_that_is_spoiled_before_it_is_opened_is_named() {
    let a = "pub data N : Type 0 where\n  z : N\n  s : N → N\n\nabbrev pub x : N\nx = z\n";
    let b = "from A use N, x\n\nabbrev pub y : N\ny = x\n";
    for gone in [true, false] {
        let room = Room::new(&format!("progress-spoiled-{gone}"));
        let dir = room.0.join("c");
        let cold = run_over(&[("A", a), ("B", b)], &["A", "B"], over(dir.clone(), false));
        assert!(cold.accepted(), "PREMISE");
        let path = (Cache {
            dir: dir.clone(),
            threads: 0,
        })
        .path_of("A");
        let once = std::sync::atomic::AtomicBool::new(false);
        let spoils = Progress::to(move |event| {
            let first = matches!(event, Event::Done { module: "A", .. })
                && !once.swap(true, std::sync::atomic::Ordering::Relaxed);
            if first && gone {
                std::fs::remove_file(&path).expect("removed");
            } else if first {
                let mut bytes = std::fs::read(&path).expect("A's cached file");
                let header = crate::artifact::Header::parse(&bytes).expect("a header");
                bytes[header.body_start] ^= 1;
                std::fs::write(&path, &bytes).expect("written");
            }
        });
        let map = memory(&[("A", a), ("B", &format!("{b}-- edited\n"))]);
        let c = antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                progress: Some(spoils),
                ..over(dir, false)(CheckOptions::on(stack))
            };
            let roots = ["A".to_string(), "B".to_string()];
            check_modules(&roots, &mut MemoryModules(map), opts).expect("the session opens")
        });
        let given_up = c.first_attempt.as_deref().expect("it started over");
        assert_eq!(given_up.module, "A", "{gone}");
        assert!(
            matches!(&given_up.why, Refused::NothingAdmitted(_)),
            "{gone}: {:?}",
            given_up.why
        );
    }
}

/// A check that comes to no module. The project's file names a native extension that the host has not: no session can be had, and every root is told, as
/// rejected. (A library's root module, `src/Lib.antt`, goes by the library's name.) Here is the one thing that is told otherwise than the answer has it: a root that was not loaded has no library when it is
/// told, and `check_project` fills that in.
#[test]
fn where_no_session_can_be_had_every_root_is_told() {
    let dir = super::native_key::on_disk("progress", super::native_key::KEY, "");
    let file = dir.join("app/antt-project.json");
    let (mut all, heard) = listening(move |opts, _| {
        let project = crate::project::Project::read(&file).expect("read");
        let order = project.check_order();
        crate::session::check_project(&project, &order, opts).expect("opens")
    });
    assert_eq!(
        heard.lines,
        [
            "done base: checked, RejectedUser",
            "done app: checked, RejectedUser"
        ]
    );
    let libraries: Vec<Option<String>> =
        (all.session.modules.iter_mut().map(|m| m.library.take())).collect();
    assert_eq!(
        libraries,
        [Some("base".to_string()), Some("app".to_string())]
    );
    held_to_the_answer(&heard, &all.session);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A module whose turn begins again has begun once. `lib.App` names `lib.Far` by a path, which is known once its text is read: its turn begins, the two
/// modules enter and have their turns, and its turn begins again. And a module that the run loaded and then did not need is told like any
/// other, and is handed back apart. (The texts: `tests::modules`, `a_module_that_was_opened_for_nothing_is_listed_apart`.)
#[test]
fn a_module_whose_turn_begins_again_has_begun_once() {
    let texts = [
        ("lib.Near", "pub data N : Type 0 where\n  z : N\n"),
        (
            "lib.Far",
            "from lib.Near use N, z\n\npub far : N\nfar = z\n",
        ),
        ("lib.App", "cited : no-such-name\ncited = lib.Far.far\n"),
    ];
    let (c, heard) = heard_over(&texts, &["lib.App"], |opts| opts);
    assert_eq!(
        heard.lines,
        [
            "begun lib.Near",
            "done lib.Near: checked, Accepted",
            "begun lib.Far",
            "done lib.Far: checked, Accepted",
            "begun lib.App",
            "done lib.App: checked, RejectedUser",
        ]
    );
    let names = |of: &[ModuleReport]| of.iter().map(|m| m.name.clone()).collect::<Vec<_>>();
    assert_eq!(
        (names(&c.modules), names(&c.opened_for_nothing)),
        (
            vec!["lib.App".to_string()],
            vec!["lib.Near".to_string(), "lib.Far".to_string()]
        )
    );
    held_to_the_answer(&heard, &c);
}

/// What is to come counts down. A root that waits for an edited module counts from the start, and one that stands as judged only after the last turn.
/// A module to which a path leads counts once the path is read.
#[test]
fn each_done_says_how_many_modules_are_expected() {
    let room = Room::new("progress-to-come");
    let dir = || room.0.join("c");
    let (_, cold) = heard_over(&four(MID, TOP), &FOUR, over(dir(), false));
    assert_eq!(cold.to_come, [3, 2, 1, 0]);
    let (edited, mut texts) = (format!("{LOW}-- edited\n"), four(MID, TOP));
    texts[0].1 = &edited;
    let (c, warm) = heard_over(&texts, &FOUR, over(dir(), false));
    assert_eq!(c.stood, ["Side", "Mid", "Top"], "PREMISE");
    assert_eq!(warm.to_come, [2, 2, 1, 0]);
    let texts = [
        ("lib.Side", SIDE),
        ("lib.Far", SIDE),
        ("lib.App", "a : Type 1\na = lib.Far.s\n"),
    ];
    let (_, heard) = heard_over(&texts, &["lib.Side", "lib.App"], |opts| opts);
    assert_eq!(heard.to_come, [1, 1, 0]);
}

/// Over a cache a file is checked as the last module of a session, also with a listener. It is neither told nor counted. Where it has to be checked a
/// second time, the check says that it starts over.
#[test]
fn a_file_over_a_cache_is_neither_told_nor_counted() {
    let dir = super::native_key::on_disk("progress-file", "", "");
    let heard = |text: &'static str| {
        let (file, cache) = (dir.join("app/src/Lib.antt"), dir.join("c"));
        let check = move |opts, _| {
            crate::session::check_path(&file, text, over(cache, false)(opts));
        };
        listening(check).1
    };
    let cold = heard("from base use b\n");
    assert_eq!(
        cold.lines,
        ["begun base", "done base: checked, file written, Accepted"]
    );
    assert_eq!(cold.to_come, [0]);
    let done = "done base: from its file, Accepted";
    let once = heard("cited : no-such-name\ncited = base.b\n");
    assert_eq!(once.lines, [done]);
    std::fs::write(dir.join("app/src/Kid.antt"), "from app use a\n").expect("written");
    let twice = heard("pub mod Kid\n\nuse app.Kid\nfrom base use b\n");
    let met = |line| twice.lines.iter().filter(|it| *it == line).count();
    assert_eq!((met(done), met("starts over")), (2, 1), "{:?}", twice.lines);
    // (the second check takes no file that the first one wrote)
    std::fs::remove_dir_all(dir.join("c")).expect("the cache");
    let twice = heard("pub mod Kid\n\nuse app.Kid\nfrom base use b\n");
    let made = twice.lines.iter().filter(|it| **it == cold.lines[1]);
    assert_eq!(made.count(), 2, "{:?}", twice.lines);
    // (records to which it has not added stay)
    let reused = || {
        let (file, cache) = (dir.join("app/src/Lib.antt"), dir.join("c"));
        let text = "pub mod Kid\n\nfrom base use b\n\nabbrev pub a : Type 1\na = b\n";
        let check =
            move |opts, _| crate::session::check_path(&file, text, over(cache, false)(opts));
        listening(check).0.decls[0].reused
    };
    assert_eq!([reused(), reused()], [false, true]);
    heard("pub mod Kid\n\nuse app.Kid\nfrom base use b\n");
    assert!(reused());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A plug-in whose module `G.Given` is filled with one axiom, and which writes down when it is asked to, where the listener writes.
struct Fills(Arc<Mutex<Heard>>);

impl crate::plugin::Plugin for Fills {
    fn root(&self) -> &str {
        "G"
    }
    fn describe(&self) -> String {
        "a plug-in that says when it is asked to fill its module".into()
    }
    fn children(&self, name: &str) -> Option<Vec<crate::session::Child>> {
        let given = crate::session::Child {
            name: "Given".into(),
            public: true,
        };
        Some(if name == "G" { vec![given] } else { Vec::new() })
    }
    fn module(&self, name: &str) -> Result<crate::plugin::PluginModule, String> {
        if name != "G.Given" {
            return Err(format!("no module `{name}`"));
        }
        let text = crate::plugin::Stretch::at_the_margin("given", crate::span::Handle(0));
        Ok(crate::plugin::PluginModule {
            built: Some(crate::plugin::BuiltModule {
                stretches: vec![text],
                uses: Vec::new(),
                imports: Vec::new(),
                ..crate::plugin::BuiltModule::default()
            }),
            syntax: Vec::new(),
            identity: String::new(),
            keeps_its_imports: false,
        })
    }
    fn build(
        &self,
        _: &crate::plugin::Bracket<'_>,
        _: &mut crate::plugin::Scope<'_, '_, '_>,
    ) -> Result<crate::build::Node, crate::plugin::Refusal> {
        unreachable!("no module has syntax")
    }
    fn format(
        &self,
        _: &crate::plugin::Bracket<'_>,
        _: &mut crate::fmt::FmtScope<'_>,
    ) -> Result<String, crate::plugin::Refusal> {
        unreachable!("no module has syntax")
    }
    fn fill<'t>(
        &self,
        module: &str,
        mut m: crate::plugin::Filling<'_, 't>,
        mut names: crate::names::NameTable<'_, 't>,
    ) -> Result<(), crate::plugin::Refusal> {
        let line = format!("the plug-in fills {module}");
        (self.0.lock().expect("no call has panicked").lines).push(line);
        let at = crate::span::Span::new(0, 5);
        let mut g = m.builder().group(&[], &[]);
        let ty = g.universe(crate::build::Level::num(1), at);
        let given = names.name(&super::nm(m.written(0)), at)?;
        m.submit(&names, &g.axiom(given, ty).expect("closes"));
        Ok(())
    }
}

/// A module that a plug-in fills has begun before the plug-in is asked to fill it: so the plug-in's own time lies between the two events.
#[test]
fn a_module_that_a_plug_in_fills_has_begun_before_the_plug_in_is_asked() {
    let (c, heard) = listening(|opts, heard| {
        let plugins =
            crate::plugin::Plugins::new(vec![std::sync::Arc::new(Fills(heard))]).expect("one");
        let inner = Box::new(MemoryModules(memory(&[(
            "User",
            "pub u : Type 1\nu = G.Given.given\n",
        )])));
        let mut resolve =
            crate::plugin::WithPlugins::new(inner, plugins).expect("each root is a library");
        check_modules(&["User".to_string()], &mut resolve, opts).expect("the session opens")
    });
    // (the check accepts no axiom, and `User`, which it was asked for, rests on one)
    assert_eq!(
        heard.lines,
        [
            "begun G.Given",
            "the plug-in fills G.Given",
            "done G.Given: checked, AcceptedWithAxioms",
            "begun User",
            "done User: checked, RejectedUser",
        ]
    );
    held_to_the_answer(&heard, &c);
}

/// The other roads that come to modules tell too: the imports of a front end's entry, a call for prints, and the imports of a file that is
/// checked by itself, of which itself nothing is told.
#[test]
fn an_entrys_imports_a_call_for_prints_and_a_files_imports_are_told() {
    let expected = [
        "begun Low",
        "done Low: checked, Accepted",
        "begun Mid",
        "done Mid: checked, Accepted",
    ];
    let ((), heard) = listening(|opts, _| {
        let line = ImportLine {
            module: "Mid".into(),
            at: crate::span::Span::new(0, 0),
        };
        let mut modules = MemoryModules(memory(&four(MID, TOP)));
        Entry::open("M", &[line], &mut modules, opts).expect("opens");
    });
    assert_eq!(heard.lines, expected);
    let (prints, heard) = listening(|opts, _| {
        let mut modules = MemoryModules(memory(&four(MID, TOP)));
        print_modules(&["Mid".to_string()], &mut modules, opts).expect("the session opens")
    });
    assert_eq!(heard.lines, expected);
    held_to_the_answer(&heard, &prints.checked);
    let (c, heard) = listening(|opts, _| {
        let mut modules = MemoryModules(memory(&four(MID, TOP)));
        check_with("from Mid use m\n", "M", &mut modules, opts)
    });
    assert_eq!(heard.lines, expected);
    held_to(&heard.told, [&c.modules, &c.opened_for_nothing]);
}

/// A panic in the listener is not caught: it comes out of the check with what it was raised with. The files that the check had written by then are
/// whole, that of the module which was being told among them: the next check takes them.
#[test]
fn a_listeners_panic_comes_out_of_the_check_and_leaves_the_cache_whole() {
    let room = Room::new("progress-panic");
    let (dir, map) = (room.0.join("c"), memory(&four(MID, TOP)));
    let raised = antt_terms::with_large_stack(move |stack| {
        let hears = |event: Event<'_>| {
            if matches!(event, Event::Done { module: "Mid", .. }) {
                panic!("the listener's own");
            }
        };
        let opts = CheckOptions {
            progress: Some(Progress::to(hears)),
            ..over(dir, false)(CheckOptions::on(stack))
        };
        let roots = FOUR.map(str::to_string);
        let check = || check_modules(&roots, &mut MemoryModules(map), opts).map(|_| ());
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)).expect_err("it unwinds")
    });
    assert_eq!(
        raised.downcast_ref::<&str>().copied(),
        Some("the listener's own")
    );
    let (c, heard) = heard_over(&four(MID, TOP), &FOUR, over(room.0.join("c"), true));
    assert_eq!(
        heard.lines,
        [
            "done Low: from its file, Accepted",
            "done Mid: from its file, Accepted",
            "begun Side",
            "done Side: checked, file written, Accepted",
            "begun Top",
            "done Top: checked, file written, Accepted",
        ]
    );
    assert!(c.accepted());
}

/// Every file under `dir`, by its place there, with its bytes.
fn files(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(folder) = todo.pop() {
        for entry in std::fs::read_dir(&folder).expect("a folder").flatten() {
            let path = entry.path();
            match path.is_dir() {
                true => todo.push(path),
                false => {
                    let place = path.strip_prefix(dir).expect("under it").to_path_buf();
                    found.push((place, std::fs::read(&path).expect("read")));
                }
            }
        }
    }
    found.sort();
    found
}

/// A check says and writes the same with a listener and without: the reports, with their steps, but for the times and the cache's own place;
/// and every file of the cache, byte for byte. What a check with a listener wrote, a check without takes, and the other way round: the
/// listener is in no key. So cold, over a cache, and after an edit.
#[test]
fn a_check_says_and_writes_the_same_with_a_listener_and_without() {
    let room = Room::new("progress-same");
    let said = |mut c: LibraryChecked, dir: &std::path::Path| -> Vec<String> {
        for d in c.modules.iter_mut().flat_map(|m| &mut m.decls) {
            (d.counters.elab_micros, d.counters.kernel_micros) = (0, 0);
        }
        // (as `Debug` writes it)
        let dir = dir.display().to_string().escape_debug().to_string();
        let whole = |m: &ModuleReport| format!("{m:?}").replace(&dir, "DIR");
        c.modules.iter().map(whole).collect()
    };
    let (with, without) = (room.0.join("with"), room.0.join("without"));
    let edited = format!("{MID}\npub more : Two\nmore = m\n");
    let mut before = Vec::new();
    for (what, mid) in [("cold", MID), ("warm", MID), ("edited", &*edited)] {
        let (heard_of, heard) = heard_over(&four(mid, TOP), &FOUR, over(with.clone(), false));
        let unheard = run_over(&four(mid, TOP), &FOUR, over(without.clone(), false));
        assert!(!heard.lines.is_empty(), "PREMISE: {what}");
        let (a, b) = (said(heard_of, &with), said(unheard, &without));
        assert_eq!(a, b, "{what}");
        // (the comparison can fail: each of the three runs says something else)
        assert!(!before.contains(&a), "PREMISE: {what}");
        before.push(a);
        assert_eq!(files(&with), files(&without), "{what}");
        assert!(files(&with).len() >= 4, "PREMISE: {what}");
    }
    // each takes the other's files
    let (_, heard) = heard_over(&four(&edited, TOP), &FOUR, over(without, false));
    let unheard = run_over(&four(&edited, TOP), &FOUR, over(with, false));
    for (line, m) in heard.lines.iter().zip(&unheard.modules) {
        assert_eq!(*line, format!("done {}: from its file, Accepted", m.name));
        assert_eq!(came(&m.origin), "from its file", "{}", m.name);
    }
    assert_eq!((heard.lines.len(), unheard.modules.len()), (4, 4));
}

/// The options are what they were before they could hold a function: this test is that it compiles. And nobody listens unless the caller says so.
#[test]
fn the_options_keep_their_traits_and_nobody_listens_by_default() {
    fn held<T: Clone + std::fmt::Debug + Send + Sync>() {}
    held::<CheckOptions>();
    let opts = CheckOptions::on(antt_terms::StackBudget::UNLIMITED);
    assert!(opts.progress.is_none());
    let opts = CheckOptions {
        progress: Some(Progress::to(|_| ())),
        ..opts
    };
    assert!(format!("{opts:?}").contains("progress: Some(Progress)"));
}

/// A file that looked at a module which its own module reaches no longer is judged at its turn. One of another text is not judged, so the module need not wait.
#[test]
fn modules_whose_files_are_of_another_text_do_not_wait_for_their_turns() {
    let room = Room::new("progress-another-text");
    let check = |dir: &str, text: &str, places: Option<usize>| {
        let on = "pub from Low use Two, tt\n";
        let texts = [
            ("A", text),
            ("B", text),
            ("C", text),
            ("Low", LOW),
            ("On", on),
        ];
        // (the session is wanted, so that `Low` is in the graph)
        let cached = over(room.0.join(dir), true);
        let places = places.map(|n| Arc::new(crate::session::Drawn(n, 1)) as _);
        let roots = texts.map(|it| it.0);
        let (_, heard) = heard_over(&texts, &roots, move |opts| CheckOptions {
            places,
            ..cached(opts)
        });
        let until_one_is_done = heard.lines.iter().take_while(|l| !l.contains("checked"));
        let begun = until_one_is_done.filter(|l| l.starts_with("begun")).count();
        (begun, super::carried::files(&room.0.join(dir)))
    };
    let [alone, drawn] = [("alone", None), ("drawn", Some(4))].map(|(dir, places)| {
        check(dir, &MID.replace("Low", "On"), None);
        check(dir, SIDE, places)
    });
    assert_eq!((alone.0, drawn.0 > 1), (1, true));
    assert!(alone.1 == drawn.1);
}
