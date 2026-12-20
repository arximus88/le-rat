// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! What the session does when an invariant of antt's own breaks while a declaration is being
//! elaborated (`session/words/runs.rs`, `TaskCx::task_or_bug`): that declaration is rejected, with an
//! `Internal` error, and the file goes on,
//! wherever in its elaboration the break happens.
//!
//! The breaks are made by `check_with_fault`, which exists only in this crate's test build.
//! A break in the core's run is raised by the session's host, at a look or at the kernel's door.

use crate::elab::error::ElabErrorKind as EK;
use crate::hash::Map;
use crate::session::{
    Cache, CheckOptions, Checked, Fault, FaultAt, MemoryModules, ModuleText, Modules, NoModules,
    Status, Verdict, check_file_with, check_file_with_fault, check_with, check_with_fault,
    with_planted_fault,
};

pub(super) const SRC: &str = "\
pub data Bool : Type 0 where
  true : Bool
  false : Bool

abbrev pub same : Bool → Bool
same b = b

abbrev not : Bool → Bool
not true = false
not false = true

record Pair : Type 0 where
  fst : Bool
  snd : Bool

data Three : Type 0 where
  one : Three
  two : Three
  three : Three

mutual
  data E : Type 0 where
    e0 : E
    e1 : F → E
  data F : Type 0 where
    f0 : F
    f1 : E → F
abbrev mutual
  evenE : E → Bool
  evenE e0 = true
  evenE (e1 y) = oddF y
  oddF : F → Bool
  oddF f0 = false
  oddF (f1 x) = evenE x

abbrev uses : Bool
uses = same true

abbrev mk : Pair
mk = record { fst = true ; snd = false }

abbrev viaField : Pair → Bool
viaField p = p.fst

abbrev viaName : Pair → Bool
viaName p = Pair.snd p

open mk use fst

abbrev last : Bool
last = not (viaField mk)
";

fn run(fault: Option<(&str, FaultAt)>, record_info: bool) -> Checked {
    run_src(SRC, fault, record_info)
}

fn run_src(src: &'static str, fault: Option<(&str, FaultAt)>, record_info: bool) -> Checked {
    let fault = fault.map(|(declaration, at)| Fault {
        declaration: declaration.to_string(),
        at,
    });
    antt_terms::with_large_stack(move |stack| {
        let opts = CheckOptions {
            record_info,
            for_a_report: true,
            ..CheckOptions::on(stack)
        };
        match fault {
            Some(f) => check_file_with_fault(src, opts, f),
            None => check_file_with(src, opts),
        }
    })
}

/// Declarations as (name, status, error kinds).
type Seen = Vec<(String, Status, Vec<String>)>;

/// Every declaration that is not admitted.
fn unadmitted(c: &Checked) -> Seen {
    (c.decls.iter())
        .filter(|d| d.status != Status::Admitted)
        .map(|d| {
            let kinds = d.errors.iter().map(|e| e.kind.name()).collect();
            (d.name.clone(), d.status, kinds)
        })
        .collect()
}

/// Every declaration's name, status and step counts, in file order.
fn figures(c: &Checked) -> Vec<(String, Status, String)> {
    (c.decls.iter())
        .map(|d| (d.name.clone(), d.status, format!("{:?}", d.steps)))
        .collect()
}

fn internal() -> Vec<String> {
    vec!["Internal".to_string()]
}

fn waits() -> Vec<String> {
    vec!["DependsOnUnadmitted".to_string()]
}

#[test]
fn without_a_fault_the_file_is_accepted() {
    let c = run(None, false);
    assert_eq!(unadmitted(&c), Vec::new());
    assert_eq!(c.verdict(), Verdict::Accepted);
    assert_eq!(
        super::internal::in_checked("the text", &c),
        Vec::<String>::new()
    );
}

/// A break in a declaration of an IMPORTED module, where the file does not use that declaration:
/// it is rejected there with an `Internal` error, the file's own declarations are admitted, and the
/// file's verdict is `rejected:elaborator-bug`. Alike for a module of the file's own library and
/// for a dependency's.
#[test]
fn a_break_in_an_imported_module_rejects_the_file() {
    /// `MemoryModules`, with every module marked as the library `dep`'s when `.1` says so.
    struct Marked(MemoryModules, bool);
    impl Modules for Marked {
        fn read(&mut self, name: &str) -> Result<ModuleText, String> {
            let library = self.1.then(|| "dep".to_string());
            let text = self.0.read(name)?;
            Ok(ModuleText { library, ..text })
        }
        fn children_given(&mut self, name: &str) -> Option<Vec<crate::session::Child>> {
            self.0.children_given(name)
        }
    }
    const FILE: &str = "from M use Bool, same\n\nabbrev pub own : Bool → Bool\nown b = same b\n";
    for of_a_dependency in [false, true] {
        let c = antt_terms::with_large_stack(move |stack| {
            let files = Map::from_iter([("M".to_string(), SRC.to_string())]);
            let opts = CheckOptions::on(stack);
            let fault = Fault {
                declaration: "not".to_string(),
                at: FaultAt::Body,
            };
            let mut resolve = Marked(MemoryModules(files), of_a_dependency);
            check_with_fault(FILE, crate::session::TEXT_MODULE, &mut resolve, opts, fault)
        });
        assert_eq!(unadmitted(&c), Vec::new(), "{of_a_dependency}");
        let [m] = &c.modules[..] else {
            panic!("{of_a_dependency}: one module, not {}", c.modules.len())
        };
        assert_eq!(m.library.is_some(), of_a_dependency);
        let broken: Vec<_> = (m.decls.iter())
            .filter(|d| d.status == Status::Rejected)
            .map(|d| (d.name.as_str(), d.antt_bug()))
            .collect();
        assert_eq!(broken, [("not", true)], "{of_a_dependency}");
        assert_eq!(
            c.verdict(),
            Verdict::RejectedElaboratorBug,
            "{of_a_dependency}"
        );
    }
}

/// A break at each place of a definition's elaboration, of a record's, a
/// mutual block's and an `open`'s: the declaration it happens in is rejected with one `Internal` error saying
/// so, its users are skipped, and every other declaration is admitted with exactly the steps it
/// takes when nothing breaks (nothing of the stopped task reaches a later one).
#[test]
fn a_break_rejects_its_declaration_and_the_file_goes_on() {
    let users_of_same = || {
        vec![
            ("same".to_string(), Status::Rejected, internal()),
            ("uses".to_string(), Status::Skipped, waits()),
        ]
    };
    let cases: Vec<(&str, FaultAt, Seen)> = vec![
        ("same", FaultAt::Signature, users_of_same()),
        ("same", FaultAt::Body, users_of_same()),
        (
            "not",
            FaultAt::Body,
            vec![
                ("not".into(), Status::Rejected, internal()),
                ("last".into(), Status::Skipped, waits()),
            ],
        ),
        (
            "Pair",
            FaultAt::Record,
            vec![
                ("Pair".into(), Status::Rejected, internal()),
                ("mk".into(), Status::Skipped, waits()),
                ("viaField".into(), Status::Skipped, waits()),
                ("viaName".into(), Status::Skipped, waits()),
                ("fst".into(), Status::Skipped, waits()),
                ("last".into(), Status::Skipped, waits()),
            ],
        ),
        // (a block's task is one: its error is reported on the block's first member)
        (
            "oddF",
            FaultAt::Signature,
            vec![
                ("evenE".into(), Status::Rejected, internal()),
                ("oddF".into(), Status::Rejected, Vec::new()),
            ],
        ),
        // (late in a block's task, when the members' shared context holds live values)
        (
            "evenE",
            FaultAt::Body,
            vec![
                ("evenE".into(), Status::Rejected, internal()),
                ("oddF".into(), Status::Rejected, Vec::new()),
            ],
        ),
        // (an `open` is reported under its first opened name; nothing is admitted by one)
        (
            "fst",
            FaultAt::Open,
            vec![("fst".into(), Status::Rejected, internal())],
        ),
    ];
    let clean = figures(&run(None, false));
    let mut told_where = 0;
    for (declaration, at, expected) in cases {
        let c = run(Some((declaration, at)), false);
        assert_eq!(unadmitted(&c), expected, "{declaration} at {at:?}");
        assert_eq!(
            c.verdict(),
            Verdict::RejectedElaboratorBug,
            "{declaration} at {at:?}"
        );
        let hit = c.decls.iter().find(|d| !d.errors.is_empty()).unwrap();
        let message = &hit.errors[0].message.finding();
        assert!(
            message.contains("internal error in antt")
                && message.contains("a test's fault")
                && message.contains("not the file"),
            "{declaration} at {at:?}: {message}"
        );
        assert_eq!(hit.errors[0].kind, EK::Internal);
        // where the elaborator was is a part of the message, for a host to write in its own way
        if message.contains("it was elaborating the text at ") {
            told_where += 1;
            let placed = hit.errors[0].words_placing(&|_| "HERE".into());
            assert!(
                placed.contains("(it was elaborating the text at HERE–HERE)"),
                "{declaration} at {at:?}: {placed}"
            );
        }
        for (now, then) in figures(&c).iter().zip(&clean) {
            if now.1 == Status::Admitted {
                assert_eq!(now, then, "{declaration} at {at:?}");
            }
        }
    }
    assert!(told_where > 0, "no case says where the elaborator was");
}

/// Who is to blame for each declaration that was not admitted (`DeclReport::blame`), after a break
/// and after a mistake in the file.
#[test]
fn blame_tells_antts_bug_from_what_waits_for_it_and_from_the_users_mistake() {
    use crate::session::Blame;
    let blamed = |c: &Checked| -> Vec<(String, Blame)> {
        (c.decls.iter())
            .filter(|d| d.blame() != Blame::Nobody)
            .map(|d| (d.name.clone(), d.blame()))
            .collect()
    };
    let c = run(Some(("same", FaultAt::Body)), false);
    assert_eq!(
        blamed(&c),
        [("same".into(), Blame::Antt), ("uses".into(), Blame::Others)]
    );
    // a block is refused whole: the member with no error of its own waits for the other
    let c = run(Some(("evenE", FaultAt::Body)), false);
    assert_eq!(
        blamed(&c),
        [
            ("evenE".into(), Blame::Antt),
            ("oddF".into(), Blame::Others)
        ]
    );
    const MISTAKE: &str = "\
data Bool : Type 0 where
  true : Bool
  false : Bool

abbrev bad : Bool
bad = Bool

abbrev user : Bool
user = bad
";
    let c = run_src(MISTAKE, None, false);
    assert_eq!(
        blamed(&c),
        [("bad".into(), Blame::User), ("user".into(), Blame::Others)]
    );
}

/// A data declaration's break: the declaration alone is rejected.
#[test]
fn a_break_in_a_data_declaration() {
    let c = run(Some(("Three", FaultAt::Data)), false);
    assert_eq!(
        unadmitted(&c),
        vec![("Three".to_string(), Status::Rejected, internal())]
    );
    assert_eq!(c.verdict(), Verdict::RejectedElaboratorBug);
}

/// A break while a hole's normal form is computed for display moves no verdict: the goal is shown, with a note in place of its normal form,
/// and the declaration has an internal note.
#[test]
fn a_break_in_a_goals_normal_form_is_noted() {
    const HOLED: &str = "\
data Bool : Type 0 where
  true : Bool
  false : Bool

abbrev T : Type 0
T = Bool

abbrev h : T
h = ?

abbrev other : Bool
other = ?

abbrev last : Bool
last = false
";
    for record_info in [false, true] {
        let base = run_src(HOLED, None, record_info);
        let hit = run_src(HOLED, Some(("h", FaultAt::NormalForm)), record_info);
        let h = hit.decls.iter().find(|d| d.name == "h").unwrap();
        assert_eq!(h.status, Status::HasHoles, "record_info={record_info}");
        assert_eq!(normal_form_notes(h), vec![h.span], "{:?}", h.notes);
        assert!(
            h.notes
                .iter()
                .any(|n| n.1.contains("for the hole at 9:5 was computed"))
        );
        assert_eq!(hit.caught.len(), 1);
        assert_eq!(h.goals.len(), 1, "its goal is still shown");
        let note = h.goals[0].normal_note.as_deref().unwrap_or("");
        assert!(note.contains("internal error of its own"), "{note}");
        // every other declaration is reported as without the break
        for (now, then) in hit.decls.iter().zip(&base.decls) {
            if now.name != "h" {
                assert_eq!(
                    (now.status, now.goals.len()),
                    (then.status, then.goals.len())
                );
            }
        }
        assert_eq!(hit.verdict(), Verdict::RejectedUser);
    }
    fn holes_allowed(stack: antt_terms::StackBudget) -> CheckOptions {
        CheckOptions {
            allow_holes: true,
            ..CheckOptions::on(stack)
        }
    }
    let base = antt_terms::with_large_stack(|stack| check_file_with(HOLED, holes_allowed(stack)));
    assert!(base.verdict().builds(), "{}", base.verdict().name());
    let hit = antt_terms::with_large_stack(|stack| {
        let fault = Fault {
            declaration: "h".to_string(),
            at: FaultAt::NormalForm,
        };
        check_file_with_fault(HOLED, holes_allowed(stack), fault)
    });
    assert_eq!((hit.verdict(), hit.caught.len()), (base.verdict(), 1));
}

/// A break that unwinds the task of a declaration with a hole is antt's, as it is with no hole: the hole that was met before it does not make
/// it the user's. With the flag and without it. (So it was before goals were kept at a stop, and no goal is reported here: this one is a guard.)
#[test]
fn a_break_that_unwinds_the_task_is_antts_with_a_hole_too() {
    const HOLED: &str = "\
data Bool : Type 0 where
  true : Bool
  false : Bool

abbrev breaks : Bool
breaks = true

abbrev h : Bool
h = let x : Bool = ? in breaks
";
    for allow_holes in [false, true] {
        let fault = Some(("h", FaultAt::ALook));
        let hit = run_holes(HOLED, fault, false, allow_holes);
        let h = hit.decls.iter().find(|d| d.name == "h").unwrap();
        assert_eq!(h.status, Status::Rejected, "allow_holes={allow_holes}");
        let kinds: Vec<String> = h.errors.iter().map(|e| e.kind.name()).collect();
        assert_eq!(kinds, internal(), "allow_holes={allow_holes}");
        assert!(h.antt_bug(), "allow_holes={allow_holes}: {h:#?}");
        assert_eq!(
            hit.verdict(),
            Verdict::RejectedElaboratorBug,
            "allow_holes={allow_holes}"
        );
    }
}

/// A declaration that already has an error of the user's keeps it when a hole's normal form
/// breaks beside it, and gets a note that begins `internal:`; the verdict stays the user's.
#[test]
fn a_broken_normal_form_does_not_replace_a_users_own_error() {
    const BOTH: &str = "\
data Bool : Type 0 where
  true : Bool
  false : Bool

abbrev T : Type 0
T = Bool

abbrev pick : T → Bool → Bool
pick x y = y

abbrev h : Bool
h = pick ? T
";
    let base = run_src(BOTH, None, false);
    let hit = run_src(BOTH, Some(("h", FaultAt::NormalForm)), false);
    let of = |c: &Checked| -> (Status, Vec<String>) {
        let d = c.decls.iter().find(|d| d.name == "h").unwrap();
        (d.status, d.errors.iter().map(|e| e.kind.name()).collect())
    };
    assert_eq!(of(&base), of(&hit), "the user's error stands");
    assert!(!of(&hit).1.iter().any(|k| k == "Internal"));
    let h = hit.decls.iter().find(|d| d.name == "h").unwrap();
    let noted = |n: &(crate::span::Span, String)| {
        crate::report::note_kind(&n.1) == Some("internal") && n.1.contains("normal form")
    };
    assert!(h.notes.iter().any(noted), "{:?}", h.notes);
    assert_eq!(hit.verdict(), Verdict::RejectedUser);
}

/// An internal error while a refusal's two sides are computed changes only that clause's words: no
/// note is added, and the rest of the report is the same.
#[test]
fn a_break_while_a_refusals_sides_are_computed_changes_its_words_alone() {
    const REFUSED: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data Eq (A : Type 0) (x : A) : A → Type 0 where
  refl : Eq A x x

abbrev plus : ℕ → ℕ → ℕ
plus zero m = m
plus (suc n) m = suc (plus n m)

abbrev h : (n : ℕ) → Eq ℕ (plus n zero) n
h n = refl
";
    let of = |c: &Checked| c.decls.iter().find(|d| d.name == "h").unwrap().clone();
    let base = of(&run_src(REFUSED, None, false));
    let mut hit = of(&run_src(REFUSED, Some(("h", FaultAt::NormalForm)), false));
    let own = "this `refl` lands at index `plus n 0` (position 1) but";
    assert!(
        base.errors[0]
            .message
            .finding()
            .starts_with("computed as far as they go, the two indices are `plus n 0`"),
        "{}",
        base.errors[0].message.finding()
    );
    assert!(
        hit.errors[0].message.finding().starts_with(&format!(
            "what the two indices compute to is not shown, because one could not be computed (the constructor's: antt met an internal error of its own computing it): {own}"
        )),
        "{}",
        hit.errors[0].message.finding()
    );
    hit.errors[0].message = base.errors[0].message.clone();
    // (wall time is each run's own)
    hit.counters.elab_micros = base.counters.elab_micros;
    hit.counters.kernel_micros = base.counters.kernel_micros;
    assert_eq!(format!("{hit:?}"), format!("{base:?}"));
}

/// [`run_src`] with `--allow-holes` on or off.
fn run_holes(
    src: &'static str,
    fault: Option<(&str, FaultAt)>,
    record_info: bool,
    allow_holes: bool,
) -> Checked {
    let fault = fault.map(|(declaration, at)| Fault {
        declaration: declaration.to_string(),
        at,
    });
    antt_terms::with_large_stack(move |stack| {
        let opts = CheckOptions {
            record_info,
            allow_holes,
            ..CheckOptions::on(stack)
        };
        match fault {
            Some(f) => check_file_with_fault(src, opts, f),
            None => check_file_with(src, opts),
        }
    })
}

/// The notes of a declaration's report that begin `internal:` and speak of a normal form.
fn normal_form_notes(d: &crate::session::DeclReport) -> Vec<crate::span::Span> {
    (d.notes.iter())
        .filter(|n| {
            crate::report::note_kind(&n.1) == Some("internal") && n.1.contains("normal form")
        })
        .map(|n| n.0)
        .collect()
}

/// A declaration with a hole AND implicit arguments left undetermined keeps those obligations
/// when the hole's normal form breaks: it passes under no flag, so it answers for the break
/// as it stands, and gets a note that begins `internal:`.
#[test]
fn a_broken_normal_form_keeps_a_declarations_undetermined_implicits() {
    const OPEN: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data IsZero : ℕ → Type 0 where
  isZero : IsZero zero

data Tagged : Type 0 where
  tag : {n : ℕ} → IsZero n → Tagged

abbrev T : Type 0
T = ℕ

abbrev both : T → Tagged → ℕ
both x y = x

abbrev h : ℕ
h = both ? (tag _)

abbrev last : ℕ
last = zero
";
    for allow_holes in [false, true] {
        let base = run_holes(OPEN, None, false, allow_holes);
        let hit = run_holes(OPEN, Some(("h", FaultAt::NormalForm)), false, allow_holes);
        let of = |c: &Checked| {
            let d = c.decls.iter().find(|d| d.name == "h").unwrap();
            let kinds: Vec<String> = d.errors.iter().map(|e| e.kind.name()).collect();
            (
                d.status,
                d.obligations.len(),
                d.goals.len(),
                kinds,
                d.assumed,
            )
        };
        assert!(
            of(&base).1 > 0,
            "the program leaves an undetermined implicit on h"
        );
        assert_eq!(of(&hit), of(&base), "allow_holes={allow_holes}");
        assert_eq!(of(&hit).4, allow_holes);
        let h = hit.decls.iter().find(|d| d.name == "h").unwrap();
        assert_eq!(normal_form_notes(h).len(), 1, "{:?}", h.notes);
        assert_eq!(
            hit.verdict(),
            Verdict::RejectedUser,
            "allow_holes={allow_holes}"
        );
    }
}

/// In a `mutual` block the note on the break of a hole's normal form is listed with the member the hole lies in. When that member already has
/// an error of the user's, the note is listed in its report; beside
/// undetermined implicits nothing is replaced and the note goes to the first member with something open.
#[test]
fn a_broken_normal_form_in_a_mutual_block_stands_at_the_member_the_hole_lies_in() {
    const BLOCK: &str = "\
data Bool : Type 0 where
  true : Bool
  false : Bool

abbrev T : Type 0
T = Bool

abbrev pick : T → Bool → Bool
pick x y = y

mutual
  data E : Type 0 where
    e0 : E
    e1 : F → E
  data F : Type 0 where
    f0 : F
    f1 : E → F
abbrev mutual
  evenE : E → Bool
  evenE e0 = true
  evenE (e1 y) = oddF y
  oddF : F → T
  oddF f0 = ?
  oddF (f1 x) = evenE x

abbrev after : Bool
after = evenE e0

abbrev last : Bool
last = false
";
    let decl = |c: &Checked, name: &str| -> crate::session::DeclReport {
        c.decls.iter().find(|d| d.name == name).unwrap().clone()
    };
    for (record_info, allow_holes) in [(false, false), (true, false), (false, true)] {
        let tag = format!("record_info={record_info} allow_holes={allow_holes}");
        // (the block's small tasks are named by its first member)
        let hit = run_holes(
            BLOCK,
            Some(("evenE", FaultAt::NormalForm)),
            record_info,
            allow_holes,
        );
        let (even, odd) = (decl(&hit, "evenE"), decl(&hit, "oddF"));
        assert_eq!(normal_form_notes(&odd).len(), 1, "{tag}: {:?}", odd.notes);
        assert!(normal_form_notes(&even).is_empty(), "{tag}");
        let base = run_holes(BLOCK, None, record_info, allow_holes);
        let of = |c: &Checked| {
            Vec::from_iter(c.decls.iter().map(|d| (d.status, d.assumed, d.goals.len())))
        };
        assert_eq!(
            (of(&hit), hit.verdict()),
            (of(&base), base.verdict()),
            "{tag}"
        );
    }
    // a user's own error in the member the hole lies in: kept, with the note in that report
    const BLOCK_WITH_AN_ERROR: &str = "\
data Bool : Type 0 where
  true : Bool
  false : Bool

abbrev T : Type 0
T = Bool

abbrev pick : T → Bool → Bool
pick x y = y

mutual
  data E : Type 0 where
    e0 : E
    e1 : F → E
  data F : Type 0 where
    f0 : F
    f1 : E → F
abbrev mutual
  evenE : E → Bool
  evenE e0 = true
  evenE (e1 y) = oddF y
  oddF : F → Bool
  oddF f0 = pick ? T
  oddF (f1 x) = evenE x
";
    let base = run_holes(BLOCK_WITH_AN_ERROR, None, false, false);
    let hit = run_holes(
        BLOCK_WITH_AN_ERROR,
        Some(("evenE", FaultAt::NormalForm)),
        false,
        false,
    );
    for name in ["evenE", "oddF"] {
        let of = |c: &Checked| {
            let d = decl(c, name);
            let kinds: Vec<String> = d.errors.iter().map(|e| e.kind.name()).collect();
            (d.status, kinds)
        };
        assert_eq!(of(&hit), of(&base), "{name}: the user's error stands");
    }
    let (even, odd) = (decl(&hit, "evenE"), decl(&hit, "oddF"));
    assert!(normal_form_notes(&even).is_empty(), "{:?}", even.notes);
    assert_eq!(normal_form_notes(&odd).len(), 1, "{:?}", odd.notes);
    assert_eq!(hit.verdict(), Verdict::RejectedUser);
    // undetermined implicits in the first member, the hole in the second: nothing is replaced, and
    // the note is listed with the first member that has a goal or an obligation
    const BLOCK_WITH_AN_OBLIGATION: &str = "\
data Bool : Type 0 where
  true : Bool
  false : Bool

data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data IsZero : ℕ → Type 0 where
  isZero : IsZero zero

data Tagged : Type 0 where
  tag : {n : ℕ} → IsZero n → Tagged

abbrev T : Type 0
T = Bool

abbrev drop : Tagged → Bool → Bool
drop t b = b

mutual
  data E : Type 0 where
    e0 : E
    e1 : F → E
  data F : Type 0 where
    f0 : F
    f1 : E → F
abbrev mutual
  evenE : E → Bool
  evenE e0 = drop (tag _) true
  evenE (e1 y) = oddF y
  oddF : F → T
  oddF f0 = ?
  oddF (f1 x) = evenE x
";
    for allow_holes in [false, true] {
        let base = run_holes(BLOCK_WITH_AN_OBLIGATION, None, false, allow_holes);
        let fault = Some(("evenE", FaultAt::NormalForm));
        let hit = run_holes(BLOCK_WITH_AN_OBLIGATION, fault, false, allow_holes);
        assert!(
            !decl(&base, "evenE").obligations.is_empty(),
            "the program leaves them on evenE"
        );
        assert_eq!(decl(&base, "oddF").goals.len(), 1, "and the hole on oddF");
        for name in ["evenE", "oddF"] {
            let of = |c: &Checked| {
                let d = decl(c, name);
                let kinds: Vec<String> = d.errors.iter().map(|e| e.kind.name()).collect();
                (
                    d.status,
                    d.obligations.len(),
                    d.goals.len(),
                    kinds,
                    d.assumed,
                )
            };
            assert_eq!(of(&hit), of(&base), "{name} allow_holes={allow_holes}");
        }
        let (even, odd) = (decl(&hit, "evenE"), decl(&hit, "oddF"));
        assert_eq!(
            normal_form_notes(&even),
            vec![even.span],
            "{:?}",
            even.notes
        );
        assert!(normal_form_notes(&odd).is_empty(), "{:?}", odd.notes);
        assert_eq!(
            hit.verdict(),
            Verdict::RejectedUser,
            "allow_holes={allow_holes}"
        );
    }
}

/// A break only the editor's recording run meets does not decide the verdict: the declaration
/// (a single one, or a mutual block) is elaborated again without recording, admitted, and
/// carries a note saying why it shows no types. The same place leaves a plain check untouched.
#[test]
fn a_break_in_the_recording_run_is_retried_without_recording() {
    for declaration in ["same", "evenE"] {
        let c = run(Some((declaration, FaultAt::Recording)), true);
        assert_eq!(unadmitted(&c), Vec::new(), "{declaration}");
        assert_eq!(c.verdict(), Verdict::Accepted, "{declaration}");
        let d = c.decls.iter().find(|d| d.name == declaration).unwrap();
        let noted = |n: &(crate::span::Span, String)| {
            crate::report::note_kind(&n.1) == Some("internal")
                && n.1
                    .contains("stopped on an internal invariant of its own while recording them")
        };
        assert!(d.notes.iter().any(noted), "{declaration}: {:?}", d.notes);
        // (one line for the caught panic, one for its note)
        assert_eq!(super::internal::in_checked("the text", &c).len(), 2);
        let plain = run(None, false);
        let p = plain.decls.iter().find(|d| d.name == declaration).unwrap();
        assert_eq!(
            d.steps, p.steps,
            "{declaration}: the retry is the plain check's run"
        );
        let c = run(Some((declaration, FaultAt::Recording)), false);
        assert_eq!(unadmitted(&c), Vec::new(), "{declaration}");
    }
}

/// Every panic that the session caught is on its list, whatever became of the declaration: so a test can fail on "the list is not
/// empty" where the report shows nothing, or nothing that it looks at.
#[test]
fn what_was_caught_is_listed_whatever_became_of_the_declaration() {
    use crate::report::CaughtDuring as During;
    let listed = |c: &Checked| -> Vec<(String, During)> {
        (c.caught.iter().map(|x| (x.declaration.clone(), x.during))).collect()
    };
    for record_info in [false, true] {
        assert_eq!(
            listed(&run(None, record_info)),
            [],
            "record_info={record_info}"
        );
    }
    let admitted_all = |c: &Checked| unadmitted(c).is_empty() && c.verdict() == Verdict::Accepted;
    for (fault, record_info, accepted, expected) in [
        // the declaration's own run: it is refused
        (
            ("same", FaultAt::Body),
            false,
            false,
            vec![("same", During::ItsOwnRun)],
        ),
        // under the editor too
        (
            ("same", FaultAt::Body),
            true,
            false,
            vec![("same", During::ItsOwnRun)],
        ),
        // the recording run alone: the declaration is admitted, with a note
        (
            ("same", FaultAt::Recording),
            true,
            true,
            vec![("same", During::Recording)],
        ),
        (
            ("evenE", FaultAt::Recording),
            true,
            true,
            vec![("(mutual)", During::Recording)],
        ),
        // … and an `open` that is accepted has no report, so no note either: the list is all that tells of it
        (
            ("fst", FaultAt::Recording),
            true,
            true,
            vec![("fst", During::Recording)],
        ),
        (
            ("fst", FaultAt::Open),
            false,
            false,
            vec![("fst", During::ItsOwnRun)],
        ),
    ] {
        let c = run(Some(fault), record_info);
        let expected: Vec<(String, During)> = expected
            .into_iter()
            .map(|(n, d)| (n.to_string(), d))
            .collect();
        assert_eq!(listed(&c), expected, "{fault:?} record_info={record_info}");
        assert_eq!(
            admitted_all(&c),
            accepted,
            "{fault:?} record_info={record_info}: {:?}",
            unadmitted(&c)
        );
        assert!(
            c.caught
                .iter()
                .all(|x| x.what.contains("a test's fault at")),
            "{fault:?}: {:?}",
            c.caught
        );
    }
    // (of the accepted `open` the report says nothing at all: no `Internal` error, and no note that speaks of an internal error)
    let c = run(Some(("fst", FaultAt::Recording)), true);
    assert!(
        !c.decls.iter().any(|d| {
            d.errors.iter().any(|e| e.kind == EK::Internal)
                || d.notes.iter().any(|(_, n)| n.contains("internal"))
        }),
        "{:?}",
        c.decls
    );
    // (`in_checked` finds this firing by the list alone)
    assert_eq!(super::internal::in_checked("the text", &c).len(), 1);
}

/// [`what_was_caught_is_listed_whatever_became_of_the_declaration`], for the runs beside a declaration's own. But for a hole's
/// normal form and a trial run of the unfolding help they leave no note that begins `internal:` and no `Internal` error.
#[test]
fn what_was_caught_beside_a_declarations_own_run_is_listed() {
    use crate::report::CaughtDuring as During;
    let listed = |c: &Checked| -> Vec<(String, During)> {
        (c.caught.iter().map(|x| (x.declaration.clone(), x.during))).collect()
    };
    let of = |n: &str, d: During| (n.to_string(), d);
    let kinds = |c: &Checked, name: &str| -> Vec<String> {
        let d = c.decls.iter().find(|d| d.name == name).expect("reported");
        d.errors.iter().map(|e| e.kind.name()).collect()
    };
    // what a net that reads reports looks for: an `Internal` error, or a note that is marked `internal:`
    let unheard = |c: &Checked| {
        !c.decls.iter().any(|d| {
            d.errors.iter().any(|e| e.kind == EK::Internal)
                || (d.notes.iter()).any(|(_, n)| crate::report::note_kind(n) == Some("internal"))
        })
    };
    // what a side of a refused comparison comes to: the refusal keeps its kind, and only its words change
    const SIDES: &str = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata Eq (A : Type 0) (x : A) : A → Type 0 where\n  refl : Eq A x x\n\nabbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\nabbrev h : (n : ℕ) → Eq ℕ (plus n zero) n\nh n = refl\n";
    let (base, hit) = (
        run_src(SIDES, None, false),
        run_src(SIDES, Some(("h", FaultAt::NormalForm)), false),
    );
    assert_eq!(listed(&base), []);
    assert_eq!(kinds(&hit, "h"), kinds(&base, "h"));
    assert!(unheard(&hit), "{:?}", hit.decls);
    assert!(
        !listed(&hit).is_empty()
            && listed(&hit)
                .iter()
                .all(|x| *x == of("h", During::ASidesNormalForm)),
        "{:?}",
        hit.caught
    );
    // a hole's normal form
    const HOLE: &str = "data Bool : Type 0 where\n  true : Bool\n  false : Bool\n\nabbrev T : Type 0\nT = Bool\n\nabbrev h : T\nh = ?\n";
    assert_eq!(
        listed(&run_src(HOLE, Some(("h", FaultAt::NormalForm)), false)),
        [of("h", During::AHolesNormalForm)]
    );
    // (and its computed form, which is made first)
    assert_eq!(
        listed(&run_src(HOLE, Some(("h", FaultAt::ComputedForm)), false)),
        [of("h", During::AHolesNormalForm)]
    );
    // a trial run of the unfolding help: the declaration is refused as it would be; the help's outcome tells of the panic, and a note with
    // the mark
    const SEALED: &str = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata Eq (A : Type 0) (x : A) : A → Type 0 where\n  refl : Eq A x x\n\none : ℕ\none = suc zero\n\nt : Eq ℕ one (suc zero)\nt = refl\n";
    let (base, hit) = (
        run_src(SEALED, None, false),
        run_src(SEALED, Some(("t", FaultAt::Trial)), false),
    );
    let help = |c: &Checked| {
        let t = c.decls.iter().find(|d| d.name == "t").expect("reported");
        t.unfolding_help.as_deref().map(|h| h.outcome.name())
    };
    assert_eq!((help(&base), listed(&base)), (Some("admitted"), Vec::new()));
    assert_eq!(kinds(&hit, "t"), kinds(&base, "t"));
    assert!(unheard(&base) && !unheard(&hit), "{:?}", hit.decls);
    assert_eq!(
        (help(&hit), listed(&hit)),
        (
            Some("not-known"),
            vec![of("t", During::ATrialOfTheUnfoldingHelp)]
        )
    );
    // (when the trial runs are over, what follows is no trial: a fault that fires in a trial alone does not fire in a later declaration)
    const THEN: &str = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata Eq (A : Type 0) (x : A) : A → Type 0 where\n  refl : Eq A x x\n\none : ℕ\none = suc zero\n\nt : Eq ℕ one (suc zero)\nt = refl\n\nu : ℕ\nu = zero\n";
    let hit = run_src(THEN, Some(("u", FaultAt::Trial)), false);
    assert_eq!((help(&hit), listed(&hit)), (Some("admitted"), Vec::new()));
}

/// The editor's road, on which types are recorded, hands the list out ([`antt_ide::Analysis::caught`]): so a panic in the run that
/// records is heard there, also of an `open` that is then accepted, of which the analysis says nothing else.
#[test]
fn what_was_caught_is_handed_out_on_the_editors_road() {
    use antt_ide::Analysis;
    let analyzed = |fault: Option<(&str, FaultAt)>| {
        let fault = fault.map(|(declaration, at)| Fault {
            declaration: declaration.to_string(),
            at,
        });
        super::with_large_stack(move |_| {
            let unlimited = antt_terms::StackBudget::UNLIMITED;
            let run = || crate::ide::analyze_path(super::scratch_path(), SRC, unlimited, None);
            match fault {
                None => run(),
                Some(fault) => with_planted_fault(fault, run),
            }
        })
    };
    let listed = |a: &crate::ide::SurfaceAnalysis| -> Vec<(String, String)> {
        (a.caught().into_iter().map(|c| (c.declaration, c.during))).collect()
    };
    let of = |d: &str, during: &str| vec![(d.to_string(), during.to_string())];
    let clean = analyzed(None);
    assert_eq!(listed(&clean), Vec::new());
    assert_eq!(
        listed(&analyzed(Some(("same", FaultAt::Recording)))),
        of("same", "recording")
    );
    let open = analyzed(Some(("fst", FaultAt::Recording)));
    assert_eq!(listed(&open), of("fst", "recording"));
    assert_eq!(open.diagnostics(), clean.diagnostics());
    // (each entry says in which module, and has the panic's words)
    let [entry] = &open.caught()[..] else {
        panic!("{:?}", open.caught())
    };
    assert!(
        !entry.module.is_empty() && entry.what.contains("a test's fault at Recording"),
        "{entry:?}"
    );
    let own = analyzed(Some(("same", FaultAt::Body)));
    assert_eq!(listed(&own), of("same", "its-own-run"));
}

/// An answer on fillings elaborates the file, and edited texts of it, several times. It hands out what all those runs caught.
#[test]
fn what_was_caught_is_handed_out_with_an_answer_on_fillings() {
    // (an omitted implicit argument, so that there is a blank to settle: for that, edited texts are elaborated)
    const TEXT: &str = "data Bool : Type 0 where\n  true : Bool\n  false : Bool\n\nabbrev same : Bool → Bool\nsame b = b\n\nabbrev idf : {A : Type 0} → A → A\nidf x = x\n\nabbrev uses : Bool\nuses = idf true\n";
    let asked = |fault: Option<Fault>| {
        antt_terms::with_large_stack(move |stack| {
            let run = || {
                crate::fillings::answer(&crate::fillings::Request {
                    path: super::scratch_path(),
                    text: TEXT,
                    at: None,
                    limits: antt_terms::store::Limits::on(stack),
                    natives: Default::default(),
                    cache: None,
                    rounds: crate::fillings::ROUNDS,
                })
            };
            match fault {
                None => run(),
                Some(fault) => with_planted_fault(fault, run),
            }
        })
    };
    let clean = asked(None);
    assert_eq!(clean.caught, Vec::new());
    assert!(
        clean.elaborations >= 2 && !clean.fillings.is_empty(),
        "{clean:?}"
    );
    let a = asked(Some(Fault {
        declaration: "same".to_string(),
        at: FaultAt::Body,
    }));
    assert!(a.elaborations >= 2, "{a:?}");
    assert_eq!(
        a.caught.len() as u32,
        a.elaborations,
        "one in each elaboration: {:?}",
        a.caught
    );
    assert!(
        a.caught
            .iter()
            .all(|(module, c)| !module.is_empty() && c.declaration == "same"),
        "{:?}",
        a.caught
    );
}

/// The built-in modules are elaborated in every run, and have no report that could hand a list out. So a break there refuses the session.
#[test]
fn what_was_caught_in_the_built_ins_refuses_the_session() {
    for name in ["PathP", "subst"] {
        let c = antt_terms::with_large_stack(move |stack| {
            let once = Fault {
                declaration: name.to_string(),
                at: FaultAt::Body,
            };
            let text = "data One : Type 0 where\n  one : One\n";
            with_planted_fault(once, || check_file_with(text, CheckOptions::on(stack)))
        });
        let stopped = c
            .stopped
            .as_ref()
            .unwrap_or_else(|| panic!("{name}: the session went on"));
        assert_eq!(stopped.kind, EK::Internal, "{name}");
        let said = stopped.message.finding();
        let wanted = format!("`{name}`: internal error in antt");
        assert!(said.contains(&wanted), "{name}: {said}");
        // (as data: the clause that says why is no data yet, and is what the words quote in brackets)
        let Some(crate::matter::Matter::Internal(finding)) = stopped.message.matter() else {
            panic!("{name}: {said}")
        };
        let crate::matter::internal::Finding::PreludeFailedToElaborate { why } = &**finding else {
            panic!("{name}: {finding:?}")
        };
        assert_eq!(why.what(), crate::matter::Outstanding::WhyThePreludeFailed);
        let [crate::message::Part::Unsorted(why)] = why.parts() else {
            panic!("{name}: {why:?}")
        };
        assert!(why.contains(&wanted), "{name}: {why}");
        assert_eq!(
            said,
            format!(
                "internal error: the built-in prelude failed to elaborate ({why}); please report this"
            ),
            "{name}"
        );
        assert!(c.decls.is_empty(), "{name}");
    }
}

/// An imported module's list is in its report, and [`Checked::all_caught`] has every module's, each with the module's name.
#[test]
fn what_was_caught_in_an_imported_module_is_in_its_report() {
    use crate::report::CaughtDuring as During;
    let modules: Map<String, String> = [
        ("L", "pub mod A\n"),
        ("L.A", "pub data Bool : Type 0 where\n  true : Bool\n  false : Bool\n\nabbrev pub same : Bool → Bool\nsame b = b\n\nabbrev pub other : Bool\nother = true\n"),
    ]
    .into_iter()
    .map(|(n, s)| (n.to_string(), s.to_string()))
    .collect();
    let c = antt_terms::with_large_stack(move |stack| {
        check_with_fault(
            "from L.A use Bool, other\n\nabbrev mine : Bool\nmine = other\n",
            "M",
            &mut MemoryModules(modules),
            CheckOptions::on(stack),
            Fault {
                declaration: "same".to_string(),
                at: FaultAt::Body,
            },
        )
    });
    assert_eq!(c.caught, []);
    let a = c
        .modules
        .iter()
        .find(|m| m.name == "L.A")
        .expect("reported");
    assert_eq!(a.caught.len(), 1, "{:?}", a.caught);
    let all: Vec<(&str, &str, During)> = (c.all_caught().into_iter())
        .map(|(module, x)| (module, x.declaration.as_str(), x.during))
        .collect();
    assert_eq!(all, [("L.A", "same", During::ItsOwnRun)]);
}

/// `antt report` tells the places apart at which a panic is caught.
#[test]
fn each_place_of_a_catch_has_a_name_of_its_own() {
    use crate::report::CaughtDuring;
    let names: std::collections::BTreeSet<&str> =
        CaughtDuring::ALL.iter().map(|d| d.name()).collect();
    assert_eq!(names.len(), CaughtDuring::ALL.len());
}

/// Whoever catches a panic and goes on puts it on the session's list (`TaskCx::caught`). These are the places in this crate's sources,
/// the folder of tests apart, where one is caught, counted by file. In `session/refining.rs`, `session/words/runs.rs` and `session/words/shown.rs` all go on, and push
/// (round a run, and round its telling; `TaskCx::task_or_bug`; `Caught::reads`; `TaskCx::normal_forms` twice, for a goal's computed form and for a normal form; `TaskCx::normal_form_asked`; `TaskCx::for_a_list`, through its callers); two say what to do about the cache and raise the panic again, which ends the run
/// (the loading of a checked file in `session/files.rs`, the installing of a record in `session/groups.rs`); two stand in the tests of `session/rests.rs`. Those of `session/entry.rs` go on, and
/// push (`Entry::printing`; `Entry::print_what_was_kept`, round the scope checker's reading of the print). Those of `by_need.rs` and `artifact.rs` are of the second kind: they stand round
/// the loading of some items of a checked file, or of a part, and round the entering of its rows, say what the loading of a whole one says, and raise the panic again. The first of `carried.rs` leaves it to be met again in `by_need.rs`; the second
/// raises it again when the value is asked for; before that only a refusal ends the writing of parts. That of `session/fetched.rs` raises it again when the value is taken. Those of `values` hand it to whoever asked for the task. That of `session/kernel.rs` leaves a core text's refusal without words, and nothing is cached there; that of `long.rs` leaves a print without `let`s. Those of the other three files stand in their own tests. Those of `session/walks.rs` carry a job's panic to the loop, which raises it again at the module's turn. That of `session/held.rs` carries it to the caller, which raises it again, or for a later text opens a new session. A NEW CATCH fails this test: say here which kind it is, and if it goes on, have it push.
#[test]
fn every_catch_of_a_panic_in_this_crate_is_known() {
    fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a source folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                // (the tests catch what they like)
                if path.file_name().is_some_and(|n| n != "tests") {
                    sources(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    files.sort();
    let catches: Vec<(String, usize)> = (files.iter())
        .filter_map(|f| {
            let n = (std::fs::read_to_string(f).expect("a source file"))
                .matches("catch_unwind(")
                .count();
            let name = f
                .strip_prefix(&src)
                .expect("under src")
                .display()
                .to_string();
            let name = crate::tests::slashed(&name);
            (n > 0).then_some((name, n))
        })
        .collect();
    let known = [
        ("artifact.rs", 1),
        ("by_need.rs", 4),
        ("carried.rs", 2),
        ("evacuate.rs", 3),
        ("long.rs", 1),
        ("project.rs", 1),
        ("session/ahead.rs", 2),
        ("session/entry.rs", 2),
        ("session/fetched.rs", 1),
        ("session/files.rs", 1),
        ("session/groups.rs", 1),
        ("session/held.rs", 1),
        ("session/kernel.rs", 1),
        ("session/refining.rs", 2),
        ("session/rests.rs", 2),
        ("session/walks.rs", 1),
        ("session/words/runs.rs", 1),
        ("session/words/shown.rs", 5),
        ("values/heads.rs", 1),
        ("values.rs", 1),
    ];
    assert_eq!(catches, known.map(|(file, n)| (file.to_string(), n)));
}

/// No verdict depends on whether an editor is watching: every break gives the same declarations
/// unadmitted, with the same error kinds and the same verdict, with and without recording.
#[test]
fn a_break_reads_the_same_under_the_editor() {
    for fault in [
        ("same", FaultAt::Signature),
        ("same", FaultAt::Body),
        ("not", FaultAt::Body),
        ("Pair", FaultAt::Record),
        ("Three", FaultAt::Data),
        ("E", FaultAt::Data),
        ("oddF", FaultAt::Signature),
        ("evenE", FaultAt::Body),
        ("fst", FaultAt::Open),
    ] {
        let (plain, editor) = (run(Some(fault), false), run(Some(fault), true));
        assert_eq!(unadmitted(&plain), unadmitted(&editor), "{fault:?}");
        assert_eq!(plain.verdict(), editor.verdict(), "{fault:?}");
        // (and `in_checked`, which the tests over many texts call, reports the break)
        for c in [&plain, &editor] {
            assert!(
                !super::internal::in_checked("the text", c).is_empty(),
                "{fault:?}"
            );
        }
    }
}

/// A mutual block reads the same under the editor at every step limit: recording takes none of its steps.
#[test]
fn a_mutual_block_reads_the_same_under_the_editor_at_every_step_limit() {
    antt_terms::with_large_stack(|stack| {
        let numeral = format!("{}zero{}", "suc (".repeat(400), ")".repeat(400));
        for body in [format!("let h : ℕ = ? in {numeral}"), numeral.clone()] {
            let src = format!(
                "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\nmutual\n  data E : Type 0 where\n    e0 : E\n    e1 : F → E\n  data F : Type 0 where\n    f0 : F\n    f1 : E → F\nabbrev mutual\n  g : E → ℕ\n  g e0 = {body}\n  g (e1 y) = h y\n  h : F → ℕ\n  h f0 = zero\n  h (f1 x) = g x\nabbrev after : ℕ\nafter = zero\n"
            );
            let check = |record_info: bool, max_steps: u64| {
                check_file_with(
                    &src,
                    CheckOptions {
                        record_info,
                        ..CheckOptions::under(
                            antt_terms::store::Limits::on(stack).with_max_steps(max_steps),
                        )
                    },
                )
            };
            let of = |c: &Checked| {
                let d = c.decls.iter().find(|d| d.name == "g").expect("g");
                (d.status, d.steps.elaboration)
            };
            let seen = |c: &Checked| -> Seen {
                (c.decls.iter())
                    .map(|d| {
                        let kinds = d.errors.iter().map(|e| e.kind.name()).collect();
                        (d.name.clone(), d.status, kinds)
                    })
                    .collect()
            };
            let (s0, plain) = of(&check(false, u64::MAX));
            let (s1, recorded) = of(&check(true, u64::MAX));
            assert_eq!(s0, s1);
            assert_eq!(recorded, plain);
            for limit in [plain / 2, plain - 1, plain, plain + 1] {
                let (p, e) = (check(false, limit), check(true, limit));
                assert_eq!(seen(&p), seen(&e), "limit {limit}");
                assert_eq!(p.verdict(), e.verdict(), "limit {limit}");
            }
        }
    })
}

/// With a cache directory and the file a named module, so that its record pack is written: a
/// run with a break writes nothing for the stopped group, and a second run over the same cache,
/// with no break, elaborates that group afresh, is accepted, and agrees with a run over a fresh
/// cache in every status and step count.
#[test]
fn a_second_run_over_the_cache_of_a_run_with_a_break() {
    let root = std::env::temp_dir().join(format!("antt-faults-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let run_at = |cache: &str, fault: Option<(&str, FaultAt)>| -> Checked {
        let dir = root.join(cache);
        let fault = fault.map(|(declaration, at)| Fault {
            declaration: declaration.to_string(),
            at,
        });
        antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                cache: Some(Cache { dir, threads: 0 }),
                ..CheckOptions::on(stack)
            };
            let module = "M";
            match fault {
                Some(f) => check_with_fault(SRC, module, &mut NoModules, opts, f),
                None => check_with(SRC, module, &mut NoModules, opts),
            }
        })
    };
    let reference = run_at("fresh", None);
    assert_eq!(reference.verdict(), Verdict::Accepted);
    let faults = [
        ("not", FaultAt::Body),
        ("Pair", FaultAt::Record),
        ("Three", FaultAt::Data),
        ("oddF", FaultAt::Signature),
    ];
    for (k, fault) in faults.into_iter().enumerate() {
        let cache = format!("c{k}");
        let first = run_at(&cache, Some(fault));
        assert_eq!(first.verdict(), Verdict::RejectedElaboratorBug, "{fault:?}");
        let second = run_at(&cache, None);
        assert_eq!(second.verdict(), Verdict::Accepted, "{fault:?}");
        assert_eq!(figures(&second), figures(&reference), "{fault:?}");
        for d in &second.decls {
            let before = first.decls.iter().find(|b| b.name == d.name);
            assert!(
                before.is_some_and(|b| b.status == Status::Admitted) || !d.reused,
                "{fault:?}: {} was not admitted in the first run and is reused in the second",
                d.name
            );
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// After [`SRC`].
const IN_A_BLOCK: &str = "\nabbrev breaks : Type 0\nbreaks = Bool\n\nmod _ (b : breaks) where\n  abbrev within : Bool\n  within = b\n";

/// A panic in the header of a block refuses the declaration, and the list tells of it.
#[test]
fn a_break_in_a_header_refuses_the_declaration() {
    use crate::report::CaughtDuring as During;
    let c = antt_terms::with_large_stack(|stack| {
        let once = Fault {
            declaration: "within".to_string(),
            at: FaultAt::Once,
        };
        with_planted_fault(once, || {
            check_file_with(&format!("{SRC}{IN_A_BLOCK}"), CheckOptions::on(stack))
        })
    });
    assert_eq!(c.verdict(), Verdict::RejectedElaboratorBug);
    let listed: Vec<(&str, During)> =
        (c.caught.iter().map(|x| (x.declaration.as_str(), x.during))).collect();
    assert_eq!(listed, [("within", During::ItsOwnRun)]);
}

/// A module in which a bug was caught gets no records and no checked file.
/// Nor one that is admitted after a stop at a limit that no file states.
#[test]
fn what_is_admitted_after_a_dropped_run_is_not_cached() {
    use crate::elab::error::Limit;
    use crate::session::ModuleOrigin;
    let root = std::env::temp_dir().join(format!("antt-dropped-run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // how `L.A` came in, and which of its declarations were elaborated
    let run = |cache: &str, stops: &'static str, at: FaultAt| {
        let dir = root.join(cache);
        antt_terms::with_large_stack(move |stack| {
            let a = format!(
                "{SRC}{IN_A_BLOCK}\nshut : Bool → Bool\nshut b = let x : breaks = b in x\n"
            );
            let modules = [("L", "pub mod A\n"), ("L.A", &*a)];
            let modules = modules.map(|(name, text)| (name.to_string(), text.to_string()));
            let opts = CheckOptions {
                cache: Some(Cache { dir, threads: 0 }),
                ..CheckOptions::on(stack)
            };
            crate::session::ahead::HELPERS.set((stops == "shut").then_some(0));
            let limit = (stops == "shut" && at == FaultAt::Recording).then_some(Limit::Stack);
            crate::session::ahead::STOPPED_ONCE.set(limit);
            let once = Fault {
                declaration: stops.to_string(),
                at,
            };
            let c = with_planted_fault(once, || {
                let text = "from L.A use Bool\n\nabbrev mine : Type 0\nmine = Bool\n";
                let mut modules = MemoryModules(modules.into_iter().collect());
                check_with(text, "M", &mut modules, opts)
            });
            let breaks = matches!(
                (stops, at),
                ("within", FaultAt::Once) | ("shut", FaultAt::ALook)
            );
            assert_eq!(c.verdict() == Verdict::Accepted, !breaks);
            let a = (c.modules.iter().find(|m| m.name == "L.A")).expect("its report");
            assert!(a.caught.iter().all(|it| it.declaration == stops));
            if (stops, at) == ("within", FaultAt::Holding) {
                assert_eq!(a.caught[0].during.name(), "holding-what-was-filled-in");
            }
            let made = a.decls.iter().filter(|d| !d.reused).map(|d| d.name.clone());
            (a.origin.clone(), a.caught.len(), made.collect::<Vec<_>>())
        })
    };
    let (origin, caught, _) = run("whole", "nothing", FaultAt::Once);
    assert_eq!((origin, caught), (ModuleOrigin::SourceCached, 0));
    for (cache, stops, at, bugs) in [
        // (a body that broke on another thread is checked again in place)
        ("promised", "shut", FaultAt::Once, 1),
        ("within", "within", FaultAt::Holding, 1),
        ("shut", "shut", FaultAt::Holding, 1),
        ("a-bug", "within", FaultAt::Once, 1),
        ("there-too", "shut", FaultAt::ALook, 1),
        // (nothing is recorded, so nothing breaks)
        ("a-limit", "shut", FaultAt::Recording, 0),
    ] {
        let (origin, caught, _) = run(cache, stops, at);
        assert!(matches!(origin, ModuleOrigin::SourceOnly(_)), "{origin:?}");
        assert_eq!(caught, bugs);
        let (origin, caught, made) = run(cache, "nothing", at);
        assert_eq!((origin, caught), (ModuleOrigin::SourceCached, 0));
        assert!(made.contains(&stops.to_string()), "{made:?}");
        assert_eq!(made.contains(&"not".to_string()), bugs > 0, "{made:?}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// After a stop on steps it is cached. The second run of `t` guesses and passes its ceiling, in the declaration's task or in a call's; the third admits it.
#[test]
fn what_is_admitted_after_a_stop_on_steps_is_cached() {
    use crate::session::ModuleOrigin;
    const TEXT: &str = "data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Bool : Type 0 where
  true false : Bool
data List : Type 0 where
  nil : List
  cons : ℕ → List → List
data Tag (A : Type 0) (a : A) : Type 0 where
  tag : Tag A a
abbrev length : List → ℕ
length nil = zero
length (cons x xs) = suc (length xs)
abbrev and : Bool → Bool → Bool
and true b = b
and false b = false
abbrev not : Bool → Bool
not true = false
not false = true
abbrev even : ℕ → Bool
even zero = true
even (suc n) = not (even n)
abbrev dbl : ℕ → ℕ
dbl zero = zero
dbl (suc n) = suc (suc (dbl n))
abbrev big : ℕ
big = dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (suc zero)))))))))))))))

same : (l : List) → Tag ℕ (length l) → ℕ
same l t = zero
left : (a b : Bool) → Tag Bool (and a b) → ℕ
left a b t = zero
dear : Tag Bool true → ℕ
dear t = zero

data Box (A : Type 0) : Type 0 where
  box : A → Box A

pick : (a : Bool) → Box (Tag Bool a) → ℕ
pick a k = zero

t : (xs : List) (x y w c : Bool) → Path Bool x w → Tag ℕ (length xs) → Tag Bool (and x y) → Tag Bool w → Tag Bool (even big) → ℕ
t xs x y w c e tl h tw d =
  let a : Bool = _ in
  let b : Bool = _ in
  let u : ℕ = same _ tl in
  let s : ℕ = left a b h in
  let v : ℕ = pick a (elim c [ true ↦ box (rw e tw) | false ↦ box (rw e tw) ]) in
  let e1 : Id Bool a x = refl in
  let e2 : Id Bool b y = refl in
";
    let root = std::env::temp_dir().join(format!("antt-stop-on-steps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let origin = |cache: &str, last: &str| {
        let (dir, text) = (root.join(cache), format!("{TEXT}  {last}\n"));
        antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                cache: Some(Cache { dir, threads: 0 }),
                ..CheckOptions::on(stack)
            };
            let modules = [("L".into(), "pub mod A\n".into()), ("L.A".into(), text)];
            let mut modules = MemoryModules(modules.into_iter().collect());
            let c = check_with("from L.A use Bool\n", "M", &mut modules, opts);
            assert_eq!(c.verdict(), Verdict::Accepted);
            let a = (c.modules.iter().find(|m| m.name == "L.A")).expect("its report");
            a.origin.clone()
        })
    };
    for (cache, last) in [
        ("here", "let z : ℕ = dear d in suc z"),
        ("call", "let z : Tag Bool true = search in zero"),
    ] {
        assert_eq!(origin(cache, last), ModuleOrigin::SourceCached);
        let then = origin(cache, last);
        assert!(matches!(then, ModuleOrigin::Artifact { .. }), "{then:?}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// An auxiliary definition's line that is too deep to print costs the report that line alone. What the
/// line says is in no record: the next run over the same cache installs the group and prints the line whole.
/// (No text is known that is admitted and then too deep to print on the same budget, so a fault makes the budget small for these lines alone.)
#[test]
fn a_group_with_a_line_too_deep_to_print_is_admitted_and_recorded() {
    // (`N` has a third constructor, without which `g`'s body would be shown in digits)
    // (and a term of more than 4,096 nodes is not printed)
    const LEVELS: usize = 4_000;
    let deep = format!(
        "data N : Type 0 where\n  z : N\n  s : N → N\n  other : N\n\n\
         abbrev f : N\nf = g\n  where\n    g : N\n    g = {}z{}\n\nabbrev plain : N\nplain = z\n",
        "s (".repeat(LEVELS),
        ")".repeat(LEVELS)
    );
    let root = std::env::temp_dir().join(format!("antt-deep-line-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // of `N`, `f` and `plain`: whether it came from a record; then the lines of `f`'s one auxiliary
    let run = |faulted: bool| {
        let (dir, deep) = (root.clone(), deep.clone());
        antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                cache: Some(Cache { dir, threads: 0 }),
                for_a_report: true,
                ..CheckOptions::on(stack)
            };
            let fault = Fault {
                declaration: (if faulted { "M.f.@where.g" } else { "nothing" }).to_string(),
                at: FaultAt::AuxiliaryLines,
            };
            let c = check_with_fault(&deep, "M", &mut NoModules, opts, fault);
            assert_eq!(c.verdict(), Verdict::Accepted);
            let [_, f, _] = c.decls.as_slice() else {
                panic!("three declarations")
            };
            let [g] = f.auxiliary.as_slice() else {
                panic!("one auxiliary definition: {:?}", f.auxiliary)
            };
            let felt: Vec<bool> = c.group_records.iter().map(|g| g.felt_the_limit).collect();
            let reused: Vec<bool> = c.decls.iter().map(|d| d.reused).collect();
            (reused, felt, g.ty.clone(), g.body.clone())
        })
    };
    let (reused, felt, ty, body) = run(true);
    assert_eq!((reused, felt), (vec![false; 3], vec![false; 3]));
    assert_eq!((&*ty, &*body), ("N", antt_text::session::TOO_DEEP));
    let (reused, felt, ty, body) = run(false);
    assert_eq!((reused, felt), (vec![true; 3], vec![false; 3]));
    assert!(ty == "N" && body.len() > LEVELS * 3, "{ty}");
    let _ = std::fs::remove_dir_all(&root);
}

/// The report could show only the beginning of a large auxiliary definition, so it is not printed.
#[test]
fn a_large_auxiliary_definition_is_not_printed() {
    let text = format!(
        "data N : Type 0 where\n  z : N\n  s : N → N\n  other : N\n\n\
         abbrev f : N\nf = g\n  where\n    g : N\n    g = {}z{}\n",
        "s (".repeat(20_000),
        ")".repeat(20_000)
    );
    antt_terms::with_large_stack(move |stack| {
        let c = crate::session::check_file(&text, stack);
        let body = &c.decls.last().expect("declared").auxiliary[0].body;
        assert!(body.starts_with("(not printed: it has more than"), "{body}");
    });
}

/// A panic while a record's items are loaded ends the run. The module's pack file is deleted
/// first, so the next run over the same cache installs nothing, elaborates every group and agrees
/// with a run over a fresh cache.
#[test]
fn a_panic_while_a_record_is_installed_takes_the_pack_file_with_it() {
    let root = std::env::temp_dir().join(format!("antt-faults-install-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let run = |fault: Option<Fault>| -> Checked {
        let dir = root.join("cache");
        antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                cache: Some(Cache { dir, threads: 0 }),
                ..CheckOptions::on(stack)
            };
            let module = "M";
            match fault {
                Some(f) => check_with_fault(SRC, module, &mut NoModules, opts, f),
                None => check_with(SRC, module, &mut NoModules, opts),
            }
        })
    };
    let packs = || -> usize {
        (std::fs::read_dir(root.join("cache/records"))
            .expect("the packs")
            .flatten())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".decls.oantt"))
        .count()
    };
    let first = run(None);
    assert_eq!(first.verdict(), Verdict::Accepted);
    assert_eq!(packs(), 1);
    let fault = Fault {
        declaration: "not".to_string(),
        at: FaultAt::Install,
    };
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(Some(fault))));
    assert!(ended.is_err(), "the panic ends the run");
    assert_eq!(packs(), 0);
    let next = run(None);
    assert_eq!(next.verdict(), Verdict::Accepted);
    assert!(next.decls.iter().all(|d| !d.reused));
    assert_eq!(figures(&next), figures(&first));
    let _ = std::fs::remove_dir_all(&root);
}

/// Where the cache's writer and reader disagree about a declaration's record, the declaration is admitted as ever and nothing of it is
/// cached. That is a bug of antt's, so it stands on the list of what the session caught, under a kind of its own. (It was told on
/// standard error alone, which a test that reads reports does not hear.)
#[test]
fn a_record_that_is_not_read_back_is_on_the_list_of_what_was_caught() {
    use crate::report::{Caught, CaughtDuring};
    const SRC: &str =
        "data B : Type 0 where\n  t f : B\n\nabbrev not : B → B\nnot t = f\nnot f = t\n";
    let root = std::env::temp_dir().join(format!("antt-not-read-back-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let run = |fault: Option<Fault>| {
        let dir = root.join("cache");
        antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                cache: Some(Cache { dir, threads: 0 }),
                ..CheckOptions::on(stack)
            };
            match fault {
                Some(f) => check_with_fault(SRC, "M", &mut NoModules, opts, f),
                None => check_with(SRC, "M", &mut NoModules, opts),
            }
        })
    };
    let faulted = run(Some(Fault {
        declaration: "not".to_string(),
        at: FaultAt::RecordNotReadBack,
    }));
    assert_eq!(faulted.verdict(), Verdict::Accepted);
    assert_eq!(
        faulted.caught,
        [Caught {
            declaration: "not".to_string(),
            during: CaughtDuring::ReadingBackWhatTheCacheWrote,
            what: "a test's fault".to_string(),
        }]
    );
    // the next run has the other declaration's record, and elaborates this one again; nothing is caught
    let next = run(None);
    assert_eq!(next.verdict(), Verdict::Accepted);
    let reused = |name: &str| {
        (next.decls.iter().find(|d| d.name == name))
            .expect(name)
            .reused
    };
    assert_eq!((reused("B"), reused("not")), (true, false));
    assert!(next.caught.is_empty(), "{:?}", next.caught);
    let _ = std::fs::remove_dir_all(&root);
}

/// A module that a bug in antt stops is not the user's to mend, and neither is what stops for want of it: the module that imports it, and
/// the file that imports that one, each stop at their `use` line with an error of the kind `Internal`, and the verdict blames antt. So a
/// gate that goes by the verdict or the exit status hears of the bug. Where another line of the file leads to no module at all, that is
/// the user's to mend, and outranks it.
#[test]
fn a_stop_on_a_bug_of_antts_is_not_the_users() {
    let run = |entry: &'static str| {
        antt_terms::with_large_stack(move |stack| {
            let low = "pub data B : Type 0 where\n  t f : B\n".to_string();
            let mid = "from Low use B, t\n\nabbrev pub a : B\na = t\n".to_string();
            let texts = [("Low".to_string(), low), ("Mid".to_string(), mid)];
            let mut modules = MemoryModules(Map::from_iter(texts));
            crate::session::HEADER_TAKEN_FOR_ANOTHER.set(Some("Low".to_string()));
            let c = check_with(entry, "M", &mut modules, CheckOptions::on(stack));
            crate::session::HEADER_TAKEN_FOR_ANOTHER.set(None);
            c
        })
    };
    let c = run("from Mid use a\n\nabbrev b : Type 0\nb = Type 0\n");
    let stop_of = |name: &str| {
        let m = c.modules.iter().find(|m| m.name == name).expect(name);
        m.stopped.clone().expect("stopped")
    };
    assert_eq!(stop_of("Low").kind, EK::Internal);
    assert_eq!(
        super::matter_session::matter_of(&stop_of("Low")),
        r#"{"code":"header-read-before-parsing-is-not-that-of-the-parsed-text","module":{"spelled":"Low","whole":"Low"}}"#
    );
    let mid = stop_of("Mid");
    assert_eq!(mid.kind, EK::Internal);
    assert!(
        (mid.words()).contains("module `Low`: could not be checked, because of a bug in antt ("),
        "{}",
        mid.words()
    );
    let own = c.stopped.as_ref().expect("stopped");
    assert_eq!(own.kind, EK::Internal);
    let rests = "module `Mid`: rests on module `Low`, which could not be checked, because of a bug in antt (";
    assert!(own.words().contains(rests), "{}", own.words());
    // (Each quotes what stopped the module at the bottom, once, and holds it as data: by either a host tells which stops only follow from another.)
    for follows in [&mid, own] {
        let low = stop_of("Low");
        assert!(
            follows.words().contains(&*low.words()),
            "{}",
            follows.words()
        );
        let [crate::message::Part::ImportRefused(refused)] = follows.message.found() else {
            panic!("one part: {:?}", follows.message)
        };
        let crate::message::WhyNot::Stopped { bottom, .. } = &refused.why else {
            panic!("a stopped import: {refused:?}")
        };
        assert_eq!((bottom.module(), &bottom.error().kind), ("Low", &low.kind));
    }
    assert_eq!(c.verdict(), Verdict::RejectedElaboratorBug);
    // another line that leads nowhere
    let c = run("from Mid use a\nfrom Nowhere use x\n");
    let own = c.stopped.as_ref().expect("stopped");
    assert_ne!(own.kind, EK::Internal, "{}", own.words());
    assert_eq!(c.verdict(), Verdict::RejectedUser);
}

/// A module hands up where a stop began only if it stopped for want of that import alone. A bug in antt stops `Low`. `Mid` imports it, and has another line that
/// leads nowhere, which is the user's to mend and outranks the bug. So it begins anew in `Mid`: the modules above name `Mid` and quote its error, with the line that leads nowhere in it. They
/// do not say of `Low` that it has errors.
#[test]
fn a_stop_with_a_cause_of_its_own_is_where_it_begins() {
    let c = antt_terms::with_large_stack(move |stack| {
        let texts = [
            ("Low", "pub data B : Type 0 where\n  t f : B\n"),
            (
                "Mid",
                "from Low use B, t\nfrom Nowhere use x\n\nabbrev pub a : B\na = t\n",
            ),
            ("Top", "from Mid use a\n"),
        ]
        .map(|(name, text)| (name.to_string(), text.to_string()));
        let mut modules = MemoryModules(Map::from_iter(texts));
        crate::session::HEADER_TAKEN_FOR_ANOTHER.set(Some("Low".to_string()));
        let c = check_with(
            "from Top use a\n",
            "M",
            &mut modules,
            CheckOptions::on(stack),
        );
        crate::session::HEADER_TAKEN_FOR_ANOTHER.set(None);
        c
    });
    let stop_of = |name: &str| {
        let m = c.modules.iter().find(|m| m.name == name).expect(name);
        m.stopped.clone().expect("stopped")
    };
    let (low, mid) = (stop_of("Low"), stop_of("Mid"));
    assert_eq!((&low.kind, &mid.kind), (&EK::Internal, &EK::Scope));
    let of_low = format!(
        "module `Low`: could not be checked, because of a bug in antt ({})",
        low.words()
    );
    assert!(mid.words().starts_with(&of_low), "{}", mid.words());
    let its_own = "; mend another `use` line of this file, which is refused whatever becomes of this one (module `Nowhere.x`: ";
    assert!(mid.words().contains(its_own), "{}", mid.words());
    assert_eq!(
        stop_of("Top").words(),
        format!("module `Mid`: has errors ({})", mid.words())
    );
    let own = c.stopped.as_ref().expect("stopped");
    assert_eq!(
        own.words(),
        format!(
            "module `Top`: rests on module `Mid`, which has errors ({})",
            mid.words()
        )
    );
    let [crate::message::Part::ImportRefused(refused)] = own.message.found() else {
        panic!("one part: {:?}", own.message)
    };
    let crate::message::WhyNot::Stopped { by, bottom, .. } = &refused.why else {
        panic!("a stopped import: {refused:?}")
    };
    assert_eq!(
        (*by, bottom.module()),
        (crate::message::StoppedBy::Errors, "Mid")
    );
    // (`Mid`'s error holds the refusal of `Low`, a stopped import. What is held of it here reads the same, and holds that refusal in words: [`crate::message::Bottom::new`])
    let held = bottom.error();
    assert_eq!(
        (&held.kind, held.span, held.words()),
        (&mid.kind, mid.span, mid.words())
    );
    assert!(matches!(
        mid.message.found(),
        [crate::message::Part::ImportRefused(_)]
    ));
    assert!(!matches!(
        held.message.found(),
        [crate::message::Part::ImportRefused(_)]
    ));
    assert_eq!(c.verdict(), Verdict::RejectedUser);
}

/// Likewise where a TERM names, by a path, a module that a bug in antt stopped: the declaration's error is of the kind `Internal`, in the words that it had, and the verdict blames antt.
#[test]
fn a_path_in_a_term_to_a_module_that_a_bug_stopped_is_not_the_users() {
    let c = antt_terms::with_large_stack(move |stack| {
        let texts = [
            ("L", "pub mod Low\n"),
            ("L.Low", "pub data B : Type 0 where\n  t f : B\n"),
        ]
        .map(|(name, text)| (name.to_string(), text.to_string()));
        let mut modules = MemoryModules(Map::from_iter(texts));
        crate::session::HEADER_TAKEN_FOR_ANOTHER.set(Some("L.Low".to_string()));
        let entry = "abbrev pub y : Type 0\ny = L.Low.B\n";
        let c = check_with(entry, "M", &mut modules, CheckOptions::on(stack));
        crate::session::HEADER_TAKEN_FOR_ANOTHER.set(None);
        c
    });
    let errors: Vec<_> = c.decls.iter().flat_map(|d| &d.errors).collect();
    let [e] = &errors[..] else {
        panic!("one error: {errors:?}")
    };
    let words = e.words();
    let said = "the module `L.Low` cannot be had: could not be checked, because of a bug in antt (";
    assert!(words.contains(said), "{words}");
    assert_eq!(e.kind, EK::Internal);
    assert_eq!(c.verdict(), Verdict::RejectedElaboratorBug);
}

/// Likewise a module's checked file: the entry stands on the module's own list, under "(module)".
#[test]
fn a_checked_file_that_is_not_read_back_is_on_the_modules_list() {
    use crate::report::{Caught, CaughtDuring};
    use crate::session::ModuleOrigin;
    let root = std::env::temp_dir().join(format!("antt-file-not-read-back-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("cache");
    let c = antt_terms::with_large_stack(move |stack| {
        let opts = CheckOptions {
            cache: Some(Cache { dir, threads: 0 }),
            ..CheckOptions::on(stack)
        };
        let lib = "pub data B : Type 0 where\n  t f : B\n".to_string();
        let mut modules = MemoryModules(Map::from_iter([("Lib".to_string(), lib)]));
        let fault = Fault {
            declaration: "Lib".to_string(),
            at: FaultAt::FileNotReadBack,
        };
        let entry = "from Lib use B, t\n\nabbrev a : B\na = t\n";
        check_with_fault(entry, "M", &mut modules, opts, fault)
    });
    assert_eq!(c.verdict(), Verdict::Accepted);
    let [lib] = c.modules.as_slice() else {
        panic!("one module: {:?}", c.modules.len())
    };
    assert!(matches!(lib.origin, ModuleOrigin::SourceOnly(_)));
    assert_eq!(
        lib.caught,
        [Caught {
            declaration: "(module)".to_string(),
            during: CaughtDuring::ReadingBackWhatTheCacheWrote,
            what: "a test's fault".to_string(),
        }]
    );
    assert!(c.caught.is_empty(), "{:?}", c.caught);
    let _ = std::fs::remove_dir_all(&root);
}

/// Likewise the file that holds all of a module's records, and the one that holds the checked file's own: the entry stands under "(module)", on the list
/// of the module or of the file. A module's records may be saved on another thread, where the save may end after the module's report is
/// made: so with no extra thread, and with one. (It was told on standard error alone.)
#[test]
fn a_file_of_records_that_is_not_read_back_is_on_the_list_of_what_was_caught() {
    use crate::report::{Caught, CaughtDuring};
    let root = std::env::temp_dir().join(format!("antt-pack-not-read-back-{}", std::process::id()));
    // what was caught in the module `Lib`, and in the file `M` that imports it
    let run = |threads: usize, whose: Option<&'static str>| {
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("cache");
        let c = antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                cache: Some(Cache { dir, threads }),
                ..CheckOptions::on(stack)
            };
            let lib = "pub data B : Type 0 where\n  t f : B\n".to_string();
            let mut modules = MemoryModules(Map::from_iter([("Lib".to_string(), lib)]));
            let entry = "from Lib use B, t\n\nabbrev a : B\na = t\n";
            match whose {
                None => check_with(entry, "M", &mut modules, opts),
                Some(whose) => {
                    let fault = Fault {
                        declaration: whose.to_string(),
                        at: FaultAt::PackNotReadBack,
                    };
                    check_with_fault(entry, "M", &mut modules, opts, fault)
                }
            }
        });
        assert_eq!(c.verdict(), Verdict::Accepted);
        let [lib] = c.modules.as_slice() else {
            panic!("one module: {:?}", c.modules.len())
        };
        (lib.caught.clone(), c.caught.clone())
    };
    let told = [Caught {
        declaration: "(module)".to_string(),
        during: CaughtDuring::ReadingBackWhatTheCacheWrote,
        what: "a test's fault".to_string(),
    }];
    for threads in [0, 1] {
        assert_eq!(run(threads, None), (vec![], vec![]), "{threads}");
        assert_eq!(
            run(threads, Some("Lib")),
            (told.to_vec(), vec![]),
            "{threads}"
        );
        assert_eq!(
            run(threads, Some("M")),
            (vec![], told.to_vec()),
            "{threads}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// A note is of kind `internal` by its first word alone (what `antt report` puts on it).
#[test]
fn a_note_is_of_kind_internal_by_its_first_word() {
    use crate::report::{INTERNAL_NOTE, note_kind};
    assert_eq!(
        note_kind(&format!("{INTERNAL_NOTE} something")),
        Some("internal")
    );
    assert_eq!(note_kind("a remark: internal: something"), None);
    assert_eq!(note_kind("the editor shows no types"), None);
}

/// What blames antt by its words alone is found too (`tests/common/internal.rs`): an error of another kind than
/// `Internal`, and a note that does not begin `internal:`. `in_printed` finds an `Internal` error as it is rendered and an
/// `internal:` note as `antt check` prints it.
#[test]
fn what_blames_antt_by_its_words_alone_is_found() {
    use super::internal::{in_checked, in_printed};
    use crate::elab::error::ElabError;
    let span = crate::span::Span::default();
    let found_after = |doctor: &dyn Fn(&mut crate::session::DeclReport)| {
        let mut c = run(None, false);
        doctor(&mut c.decls[0]);
        in_checked("the text", &c).len()
    };
    let error = |kind, words: &str| ElabError::new(kind, span, words.to_string());
    assert_eq!(
        found_after(&|d| d.errors.push(error(EK::Scope, "internal error: a fault"))),
        1
    );
    assert_eq!(
        found_after(&|d| d.errors.push(error(EK::Scope, "not in scope"))),
        0
    );
    use crate::report::{Note, NoteKind};
    let note = |kind, words: &str| Note::new(span, kind, words);
    assert_eq!(
        found_after(&|d| d.note(note(NoteKind::Tactic, "this is a bug in antt"))),
        1
    );
    assert_eq!(
        found_after(&|d| d.note(note(NoteKind::Tactic, "a note"))),
        0
    );
    assert_eq!(
        found_after(&|d| d.note(note(NoteKind::Internal, "internal: a fault"))),
        1
    );
    // and so is a report whose notes are not told alike in their two forms: as strings alone, as data alone, and under a kind that the words belie
    assert_eq!(
        found_after(&|d| d.notes.push((span, "a note".to_string()))),
        1
    );
    assert_eq!(
        found_after(&|d| d.noted.push(note(NoteKind::Tactic, "a note"))),
        1
    );
    assert_eq!(
        found_after(&|d| d.note(note(NoteKind::Tactic, "internal: a fault"))),
        1
    );
    assert_eq!(
        found_after(&|d| d.note(note(NoteKind::ProbeNotJudged, "a note"))),
        1
    );
    assert_eq!(
        in_printed(&error(EK::Internal, "a fault").render(SRC)).len(),
        1
    );
    assert_eq!(
        in_printed(&error(EK::Scope, "not in scope").render(SRC)).len(),
        0
    );
    let note = format!(
        "T.antt:5:12: note: {} a fault (in `same`)",
        crate::report::INTERNAL_NOTE
    );
    assert_eq!(in_printed(&note), vec![note.clone()]);
}

/// For a reader who wants the reports as data: every break, one line each and its messages
/// (`cargo test -p antt-elab --lib print_the_reports -- --nocapture`).
#[test]
fn print_the_reports_of_every_break() {
    for (declaration, at) in [
        ("same", FaultAt::Signature),
        ("same", FaultAt::Body),
        ("not", FaultAt::Body),
        ("Pair", FaultAt::Record),
        ("Three", FaultAt::Data),
        ("oddF", FaultAt::Signature),
        ("fst", FaultAt::Open),
    ] {
        let c = run(Some((declaration, at)), false);
        println!(
            "FAULT {declaration} {at:?}: verdict {} | {:?}",
            c.verdict().name(),
            unadmitted(&c)
        );
        for d in c.decls.iter().filter(|d| !d.errors.is_empty()) {
            for e in &d.errors {
                println!("  {}: {}: {}", d.name, e.kind.name(), e.message.finding());
            }
        }
    }
}

/// The rows of the names WRITTEN in the checked text `src`, by id: name (a field's without its
/// record's) and kind. Left out: the prelude's rows.
fn written_rows(src: &str, c: &Checked) -> Vec<(String, &'static str)> {
    use crate::scope::GlobalKind as K;
    let own = (c.table.rows())
        .find(|(_, r)| r.name == "Bool")
        .map(|(_, r)| r.site.file)
        .expect("the text declares Bool");
    (c.table.rows())
        .filter(|(_, r)| r.site.file == own)
        .filter_map(|(_, r)| {
            let kind = match r.kind {
                K::Def => "definition",
                K::Sort => "sort",
                K::Con { .. } => "constructor",
                K::Record => "record",
                K::Field { .. } => "field",
                _ => "other",
            };
            let name = r.name.rsplit('.').next().expect("a name").to_string();
            let written = &src[r.site.span.start as usize..r.site.span.end as usize];
            (written == name).then_some((name, kind))
        })
        .collect()
}

/// Which names a group declares, their kinds and their order are read off its syntax: the same
/// rows in the same order whether the group is admitted or breaks anywhere in its elaboration.
/// (The ids are given before the group is elaborated: `declare_rows` in session/groups.rs.)
///
/// ONE ROW DOES HANG ON A VERDICT. An `open` declares no name. Where the session refuses it for an error that may be the user's, one
/// row is entered, for the names it would have brought to hang on, so that their users are skipped
/// (`Scoper::opened_came_to_nothing`; an `open` that the scope checker refuses gets such a row too). Not where its check breaks (the
/// last fault of the list) or meets a limit. No id is given ahead of that row: an `open` is admitted at once, when no group is kept.
#[test]
fn a_groups_names_have_the_same_rows_in_the_same_order_admitted_or_not() {
    let expected: Vec<(String, &'static str)> = [
        ("Bool", "sort"),
        ("true", "constructor"),
        ("false", "constructor"),
        ("same", "definition"),
        ("not", "definition"),
        ("Pair", "record"),
        ("fst", "field"),
        ("snd", "field"),
        ("Three", "sort"),
        ("one", "constructor"),
        ("two", "constructor"),
        ("three", "constructor"),
        ("E", "sort"),
        ("e0", "constructor"),
        ("e1", "constructor"),
        ("F", "sort"),
        ("f0", "constructor"),
        ("f1", "constructor"),
        ("evenE", "definition"),
        ("oddF", "definition"),
        ("uses", "definition"),
        ("mk", "definition"),
        ("viaField", "definition"),
        ("viaName", "definition"),
        ("last", "definition"),
    ]
    .map(|(n, k)| (n.to_string(), k))
    .to_vec();
    assert_eq!(written_rows(SRC, &run(None, false)), expected, "admitted");
    for fault in [
        ("same", FaultAt::Signature),
        ("not", FaultAt::Body),
        ("Pair", FaultAt::Record),
        ("Three", FaultAt::Data),
        ("E", FaultAt::Data),
        ("oddF", FaultAt::Signature),
        ("evenE", FaultAt::Body),
        ("fst", FaultAt::Open),
    ] {
        assert_eq!(
            written_rows(SRC, &run(Some(fault), false)),
            expected,
            "{fault:?}"
        );
    }
    // the one row: where the `open` stands, under the first name of its list. (`uses` is a `Bool`, and no `Pair`.)
    let wrong = SRC.replace("open mk use fst", "open uses use fst");
    assert_ne!(wrong, SRC);
    let wrong: &'static str = Box::leak(wrong.into_boxed_str());
    let mut with_the_opens_row = expected;
    let last = (with_the_opens_row.iter().position(|(n, _)| n == "last")).expect("last");
    with_the_opens_row.insert(last, ("fst".to_string(), "definition"));
    assert_eq!(
        written_rows(wrong, &run_src(wrong, None, false)),
        with_the_opens_row
    );
}

/// A function whose own definition the kernel refuses, its auxiliary definitions admitted: it is
/// reported rejected with the kernel's error, and the auxiliaries are listed all the same. They
/// leave the kernel with it. Its name is entered unadmitted, so that a user of it
/// is skipped.
#[test]
fn a_function_refused_at_the_kernels_door_lists_its_auxiliaries_and_leaves_none() {
    const CHAIN: &str = "\
data Unit : Type 0 where
  tt : Unit
abbrev Pair {ℓ} : Type ℓ → Type ℓ → Type (ℓ + 1)
Pair A B = (P : Type ℓ) → (A → B → P) → P
abbrev dup {ℓ} : {A : Type ℓ} → A → Pair A A
dup a = λ P p. p a a
abbrev t4 : Unit
t4 = one
  where
    one : Unit
    one = tt
    Two : Type 1
    Two = Pair Unit Unit
abbrev uses : Unit
uses = t4
";
    let of = |c: &Checked, name: &str| c.decls.iter().find(|d| d.name == name).unwrap().clone();
    let admitted = of(&run_src(CHAIN, None, false), "t4");
    assert_eq!(admitted.status, Status::Admitted, "{admitted:#?}");
    assert!(!admitted.auxiliary.is_empty());
    let c = run_src(CHAIN, Some(("t4", FaultAt::Door)), false);
    let refused = of(&c, "t4");
    assert_eq!(refused.status, Status::Rejected);
    assert_eq!(refused.errors.len(), 1, "{:?}", refused.errors);
    assert!(
        refused.errors[0]
            .message
            .finding()
            .contains("a test's refusal")
    );
    let names = |d: &crate::session::DeclReport| -> Vec<String> {
        d.auxiliary.iter().map(|a| a.name.to_string()).collect()
    };
    let lines = |d: &crate::session::DeclReport| format!("{:?}", d.auxiliary);
    assert_eq!(lines(&refused), lines(&admitted));
    assert!(refused.auxiliary[1].body.starts_with("Pair "));
    assert_eq!(of(&c, "uses").status, Status::Skipped);
    let held = |c: &Checked| -> Vec<String> {
        let held = |name: &String| c.globals.lookup(name).is_some();
        names(&admitted).into_iter().filter(held).collect()
    };
    assert_eq!(held(&run_src(CHAIN, None, false)), names(&admitted));
    assert_eq!(held(&c), Vec::<String>::new());
}

/// The same in a file with a hole, under `--allow-holes`: what rests on a hole is worked out for every
/// report from what the kernel holds, and of the refused function it holds nothing.
#[test]
fn what_rests_on_a_hole_is_worked_out_past_a_function_whose_auxiliaries_left() {
    const SRC: &str = "\
data Unit : Type 0 where
  tt : Unit
abbrev Pair {ℓ} : Type ℓ → Type ℓ → Type (ℓ + 1)
Pair A B = (P : Type ℓ) → (A → B → P) → P
abbrev dup {ℓ} : {A : Type ℓ} → A → Pair A A
dup a = λ P p. p a a
abbrev h : Unit
h = ?
abbrev t4 : Unit
t4 = one
  where
    one : Unit
    one = h
abbrev last : Unit
last = h
";
    let c = antt_terms::with_large_stack(move |stack| {
        let opts = CheckOptions {
            allow_holes: true,
            ..CheckOptions::on(stack)
        };
        let fault = Fault {
            declaration: "t4".to_string(),
            at: FaultAt::Door,
        };
        check_file_with_fault(SRC, opts, fault)
    });
    let of = |name: &str| c.decls.iter().find(|d| d.name == name).unwrap();
    assert_eq!(of("t4").status, Status::Rejected);
    assert!(!of("t4").auxiliary.is_empty(), "{:#?}", of("t4"));
    assert!(of("t4").depends_on_holes.is_empty());
    assert_eq!(of("last").depends_on_holes, ["h"]);
}

/// A block that the kernel refuses is elaborated once more, for the refusal's words. That run lifts the block's `unfold … in` under the names of the first run, which have to be free again.
#[test]
fn a_refused_block_lifts_its_forms_again() {
    const SRC: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

k : ℕ
k = zero

mutual
  f : ℕ → ℕ
  f zero = unfold k in suc k
  f (suc n) = g n
  g : ℕ → ℕ
  g zero = zero
  g (suc n) = f n
";
    let c = run_src(SRC, Some(("g", FaultAt::Door)), false);
    let said: Vec<String> = (c.decls.iter().flat_map(|d| &d.errors))
        .map(|e| e.message.finding())
        .collect();
    assert!(
        matches!(&said[..], [one] if one.contains("a test's refusal")),
        "{said:?}"
    );
    assert!(c.globals.lookup(&super::own("f.@unfold-1")).is_none());
}

/// The hover information of a function whose recursion is not on its first argument, and whose calls write something else there, has each
/// entry once. Likewise for such a function under a member of a `mutual` block.
#[test]
fn hover_information_of_a_function_by_clauses_has_each_entry_once() {
    const TWICE: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

abbrev g : ℕ → ℕ
g n = n

abbrev wins : ℕ → ℕ → ℕ
wins zero zero = zero
wins zero (suc m) = suc (wins (suc zero) m)
wins (suc n) zero = zero
wins (suc n) (suc m) = wins (g n) m

mutual
  data A : Type 0 where
    a0 : A
    a1 : B → A
  data B : Type 0 where
    b1 : A → B

abbrev mutual
  block-wins : A → ℕ
  block-wins a0 = zero
  block-wins (a1 b) = go zero (its-sibling b)
    where
      go : ℕ → ℕ → ℕ
      go zero zero = zero
      go zero (suc m) = suc (go (suc zero) m)
      go (suc n) zero = zero
      go (suc n) (suc m) = go (g n) m
  its-sibling : B → ℕ
  its-sibling (b1 a) = block-wins a
";
    // the entries that lie inside the declaration `name`, as text, in order
    let inside = |c: &Checked, name: &str| -> Vec<String> {
        let d = c.decls.iter().find(|d| d.name == name).unwrap();
        let from = d.span.start;
        let to = (c.decls.iter().map(|d| d.span.start))
            .filter(|s| *s > from)
            .min()
            .unwrap_or(u32::MAX);
        (c.info.iter())
            .filter(|i| from <= i.span.start && i.span.start < to)
            .map(|i| format!("{i:?}"))
            .collect()
    };
    let c = run_src(TWICE, None, true);
    let status = |name: &str| c.decls.iter().find(|d| d.name == name).unwrap().status;
    for name in ["wins", "block-wins"] {
        assert_eq!(status(name), Status::Admitted);
        let entries = inside(&c, name);
        assert!(!entries.is_empty());
        let mut once = entries.clone();
        once.sort();
        once.dedup();
        assert_eq!(once.len(), entries.len(), "{entries:#?}");
    }
}

/// An install that stops at a limit, its items in the kernel, is declined: the kernel withdraws the
/// items and the group is elaborated. Each report of the group says so. The run ends as the first
/// did: the same rows, and each item in the kernel once, those of the group checked. The run after installs every
/// group.
#[test]
fn an_install_that_stops_at_a_limit_is_declined_and_the_group_is_elaborated() {
    use crate::session::{NotUsed, RecordFrom, RecordUse};
    const TEXT: &str = "\
data Bool : Type 0 where
  true : Bool
  false : Bool

mutual
  data E : Type 0 where
    e0 : E
    e1 : F → E
  data F : Type 0 where
    f0 : F
    f1 : E → F

record Pair : Type 0 where
  fst : Bool
  snd : Bool

abbrev uses : Pair → Bool
uses = Pair.snd
";
    let root = std::env::temp_dir().join(format!("antt-faults-limit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let run = |fault: Option<(&str, FaultAt)>| -> Checked {
        let dir = root.join("cache");
        let fault = fault.map(|(declaration, at)| Fault {
            declaration: declaration.to_string(),
            at,
        });
        antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                cache: Some(Cache { dir, threads: 0 }),
                ..CheckOptions::on(stack)
            };
            let module = "M";
            match fault {
                Some(f) => check_with_fault(TEXT, module, &mut NoModules, opts, f),
                None => check_with(TEXT, module, &mut NoModules, opts),
            }
        })
    };
    // the written names' rows by id, each with whether the kernel admitted it
    let rows = |c: &Checked| -> Vec<(String, bool)> {
        let admitted = |name: &str| {
            (c.table.rows()).any(|(_, r)| {
                r.name.rsplit('.').next() == Some(name)
                    && r.kernel != crate::elab::KernelRef::Unadmitted
            })
        };
        (written_rows(TEXT, c).into_iter())
            .map(|(n, _)| (n.clone(), admitted(&n)))
            .collect()
    };
    let names = |c: &Checked| -> Vec<String> { rows(c).into_iter().map(|(n, _)| n).collect() };
    // the name of each item that the kernel holds, as often as it holds one of the name
    let items = |c: &Checked| -> Vec<String> {
        let g = &c.globals;
        (g.defs().iter().flatten().map(|d| d.name.to_string()))
            .chain((g.datas().iter().flatten()).map(|d| d.sorts[0].name.to_string()))
            .chain((g.records().iter().flatten()).map(|r| r.name.to_string()))
            .collect()
    };
    let first = run(None);
    assert_eq!(first.verdict(), Verdict::Accepted);
    let whole = [
        "Bool", "true", "false", "E", "e0", "e1", "F", "f0", "f1", "Pair", "fst", "snd", "uses",
    ];
    assert_eq!(names(&first), whole);
    assert!(rows(&first).iter().all(|(_, admitted)| *admitted));
    let declined = RecordUse::NotInstalled {
        from: RecordFrom::CacheDirectory,
        why: NotUsed::Declined("a test's limit".to_string()),
    };
    // the mutual block, whose clauses have reports of their own, and the record, of which a field is
    // used by name further down: each with its reports, and what its items' names begin with
    let groups: [(&str, &[&str], &[&str]); 2] = [
        ("(mutual)", &["E", "F"], &["M.E", "M.F"]),
        ("Pair", &["Pair"], &["M.Pair"]),
    ];
    for (group, reports, begin) in groups {
        let stopped = run(Some((group, FaultAt::InstallLimit)));
        assert_eq!(stopped.verdict(), Verdict::Accepted, "{group}");
        for d in &stopped.decls {
            assert_eq!(d.status, Status::Admitted, "{group}: {}", d.name);
            if reports.contains(&d.name.as_str()) {
                assert_eq!((d.reused, &d.record), (false, &declined), "{}", d.name);
            } else {
                assert!(d.reused, "{group}: {} was not installed", d.name);
            }
        }
        assert_eq!(rows(&stopped), rows(&first), "{group}");
        assert_eq!(items(&stopped), items(&first), "{group}");
        let on_trust = stopped.globals.trust_report().on_trust;
        let of_the_group = |n: &&std::sync::Arc<str>| begin.iter().any(|b| n.starts_with(b));
        assert_eq!(
            on_trust.iter().filter(of_the_group).collect::<Vec<_>>(),
            Vec::<&std::sync::Arc<str>>::new(),
            "{group}"
        );
        assert!(
            !on_trust.is_empty(),
            "{group}: the other groups are on trust"
        );
        // (told by module, the list is the kernel's: what came in from the declined record and was withdrawn is not in it)
        let told = super::on_trust::by_module(&stopped.globals, &stopped.table);
        assert!(told.iter().all(|(module, _)| module == "M"), "{told:?}");
        let next = run(None);
        assert!(next.decls.iter().all(|d| d.reused), "{group}");
        assert_eq!(rows(&next), rows(&first), "{group}");
        assert_eq!(items(&next), items(&first), "{group}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// The scope checker runs ahead of admission: a group whose names are read off its syntax is kept,
/// its names bound, and the next group scoped, until a group comes that has to be admitted at once
/// (here an `open`) or the file ends. What the file's check
/// reports is what it reported when each group was admitted as it came.
#[test]
fn groups_are_kept_until_one_has_to_be_admitted_at_once() {
    // (the hook is read on the checking thread)
    let kept = antt_terms::with_large_stack(|stack| {
        crate::session::KEPT_AT_ONCE.take();
        let opts = CheckOptions::on(stack);
        let c = check_file_with(SRC, opts);
        assert_eq!(c.verdict(), Verdict::Accepted);
        crate::session::KEPT_AT_ONCE.take()
    });
    // (the prelude's texts come first.) Bool, same, not, Pair, Three, the two mutual
    // blocks, uses, mk, viaField, viaName; [the open]; last
    assert!(
        kept.ends_with(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 1]),
        "{kept:?}"
    );
}

/// A group that is kept is admitted all the same when the file stops further down. (What stops a file below a
/// declaration is the scope checker's running out of stack at a block nested too deep. A `use` or a `mod` line, whose
/// refusal stops a file too, stands above every declaration.)
#[test]
fn what_was_kept_is_admitted_though_the_file_stops_further_down() {
    const STACK: usize = 16 << 20;
    // why the file stopped, if it did, and what was admitted
    let run = |blocks: usize| -> (Option<String>, Vec<String>) {
        let text = format!(
            "data Bool : Type 0 where\n  true : Bool\n  false : Bool\n\nsame : Bool → Bool\nsame b = b\n\n{}f : Bool\n",
            "mod _ where ".repeat(blocks)
        );
        let on_a_small_stack = std::thread::Builder::new().stack_size(STACK);
        let checked = on_a_small_stack.spawn(move || {
            let stack = antt_terms::StackBudget::at_thread_entry(STACK);
            let opts = CheckOptions::on(stack);
            let c = check_file_with(&text, opts);
            let admitted = (c.decls.iter())
                .filter(|d| d.status == Status::Admitted)
                .map(|d| d.name.clone())
                .collect();
            (c.stopped.map(|e| e.message.finding()), admitted)
        });
        checked.expect("a thread").join().expect("no panic")
    };
    // (the fewest blocks, by doubling, at which the file stops: the text is still read, and its names are not resolved)
    let (why, admitted) = ((0..10).map(|k| run(500 << k)))
        .find(|(why, _)| why.is_some())
        .expect("256,000 blocks in one another stop the file");
    let why = why.expect("found so");
    assert!(
        why.contains("resolving the names in this needs more than"),
        "{why}"
    );
    assert_eq!(admitted, ["Bool", "same"]);
}

/// A group that fails scoping is entered and reported at once, while earlier groups are still
/// kept. The reports, their order and the rows' ids are those of the text all the same, and what
/// depends on the failed group is skipped.
#[test]
fn a_scope_error_below_kept_groups_changes_nothing_that_is_reported() {
    const TEXT: &str = "\
data Bool : Type 0 where
  true : Bool
  false : Bool

abbrev a : Bool
a = true

abbrev b : Bool
b = nowhere

abbrev c : Bool
c = b

mod _ (x : Bool) where
  abbrev d : Bool
  d = a

  data Three : Type 0 where
    one two three : Three

  abbrev e : Bool
  e = d

abbrev f : Bool
f = e true
";
    let (c, kept) = antt_terms::with_large_stack(|stack| {
        crate::session::KEPT_AT_ONCE.take();
        let opts = CheckOptions::on(stack);
        let c = check_file_with(TEXT, opts);
        (c, crate::session::KEPT_AT_ONCE.take())
    });
    // Bool, a, [b fails scoping: neither kept nor a reason to admit what is], c, d, Three, e, f
    assert!(kept.ends_with(&[1, 2, 3, 4, 5, 6, 7]), "{kept:?}");
    let reported: Vec<(&str, Status)> = (c.decls.iter())
        .map(|d| (d.name.as_str(), d.status))
        .collect();
    use Status::{Admitted, Rejected, Skipped};
    assert_eq!(
        reported,
        [
            ("Bool", Admitted),
            ("a", Admitted),
            ("b", Rejected),
            ("c", Skipped),
            ("d", Admitted),
            ("Three", Admitted),
            ("e", Admitted),
            ("f", Admitted),
        ]
    );
    let names: Vec<String> = (written_rows(TEXT, &c).into_iter())
        .map(|(n, _)| n)
        .collect();
    assert_eq!(
        names,
        [
            "Bool", "true", "false", "a", "b", "c", "d", "Three", "one", "two", "three", "e", "f"
        ]
    );
}

/// One file, `M`, checked again and again over one cache directory: for the tests of when its record
/// pack is written.
struct OverOneCache {
    root: std::path::PathBuf,
}

impl OverOneCache {
    fn new(name: &str) -> OverOneCache {
        let root = std::env::temp_dir().join(format!("antt-faults-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        OverOneCache { root }
    }

    fn run(&self, src: &str) -> Checked {
        let dir = self.root.join("cache");
        let src = src.to_string();
        let c = antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                cache: Some(Cache { dir, threads: 0 }),
                ..CheckOptions::on(stack)
            };
            check_with(&src, "M", &mut NoModules, opts)
        });
        assert_eq!(c.verdict(), Verdict::Accepted);
        c
    }

    /// the bytes of the file's pack
    fn pack(&self) -> Vec<u8> {
        let mut files: Vec<std::path::PathBuf> =
            (std::fs::read_dir(self.root.join("cache/records"))
                .expect("the packs")
                .flatten())
            .map(|e| e.path())
            .filter(|p| p.to_string_lossy().ends_with(".decls.oantt"))
            .collect();
        assert_eq!(files.len(), 1, "{files:?}");
        std::fs::read(files.pop().expect("one")).expect("reads")
    }

    /// a number from the pack's header
    fn header(&self, line: &str) -> u32 {
        let start = format!("--@ {line} ");
        (String::from_utf8_lossy(&self.pack()).lines())
            .find_map(|l| l.strip_prefix(&start).map(str::to_string))
            .expect("the line")
            .parse()
            .expect("a number")
    }
}

impl Drop for OverOneCache {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

const BOOL: &str = "\
data Bool : Type 0 where
  true : Bool
  false : Bool
";

/// A run that only reuses a file's records leaves its pack file as it is, byte for byte. A run that
/// makes a record writes it again.
#[test]
fn a_run_that_only_reuses_records_does_not_rewrite_the_pack() {
    let over = OverOneCache::new("reuse");
    let one = format!("{BOOL}\nabbrev a : Bool\na = true\n");
    let first = over.run(&one);
    assert!(first.decls.iter().all(|d| !d.reused));
    let written = over.pack();
    assert_eq!(over.header("generation"), 1);
    for _ in 0..3 {
        let again = over.run(&one);
        assert!(
            again.decls.iter().all(|d| d.reused),
            "all from their records"
        );
        assert!(over.pack() == written, "the file is as it was");
    }
    let more = over.run(&format!("{one}\nabbrev b : Bool\nb = a\n"));
    let reused: Vec<bool> = more.decls.iter().map(|d| d.reused).collect();
    assert_eq!(reused, [true, true, false]);
    assert_eq!(over.header("generation"), 2);
}

/// A record made ABOVE reused ones is saved: the installs that follow it do not take the pack's need
/// to be written away.
#[test]
fn a_record_made_above_reused_ones_is_saved() {
    let over = OverOneCache::new("above");
    over.run(&format!("{BOOL}\nabbrev a : Bool\na = true\n"));
    let two = format!("{BOOL}\nabbrev z : Bool\nz = false\n\nabbrev a : Bool\na = true\n");
    let reused: Vec<bool> = over.run(&two).decls.iter().map(|d| d.reused).collect();
    assert_eq!(reused, [true, false, true]);
    assert_eq!(over.header("generation"), 2);
    assert!(
        over.run(&two).decls.iter().all(|d| d.reused),
        "z's record is there"
    );
}

/// A run that only reuses records does rewrite the pack when one of them has a mark more than
/// `REFRESH_AFTER` generations old, so that the reuse is written down before the record is dropped.
/// (Thirty declarations that every run reuses keep the pack from being `overgrown`, which would have
/// it rewritten for another reason.)
#[test]
fn a_reuse_of_a_record_with_an_old_mark_has_the_pack_rewritten() {
    use crate::records::REFRESH_AFTER;
    let over = OverOneCache::new("old-mark");
    let stable: String = (1..=30)
        .map(|i| format!("\nabbrev f{i} : Bool\nf{i} = true\n"))
        .collect();
    let with_a = format!("{BOOL}{stable}\nabbrev a : Bool\na = true\n");
    over.run(&with_a);
    assert_eq!(over.header("generation"), 1);
    // a run that makes a record and does not use `a`'s: the pack ages, the mark of `a`'s stays 0
    let age_to = |g: u32| {
        over.run(&format!(
            "{BOOL}{stable}\nabbrev c{g} : Bool\nc{g} = false\n"
        ));
        assert_eq!(over.header("generation"), g);
    };
    (2..=REFRESH_AFTER).for_each(age_to);
    let before = over.pack();
    let again = over.run(&with_a);
    assert!(
        again.decls.iter().all(|d| d.reused),
        "all from their records"
    );
    assert!(
        over.pack() == before,
        "{REFRESH_AFTER} generations old: not due"
    );
    age_to(REFRESH_AFTER + 1);
    let again = over.run(&with_a);
    assert!(
        again.decls.iter().all(|d| d.reused),
        "all from their records"
    );
    assert_eq!(
        over.header("generation"),
        REFRESH_AFTER + 2,
        "due: rewritten"
    );
}

/// A pack that holds more than twice the records a run uses is rewritten by that run, though it only
/// reuses records and their marks are fresh. So the records that nobody uses grow old and are
/// dropped, and then the pack is left alone.
#[test]
fn a_pack_that_is_mostly_dead_weight_is_rewritten_until_it_is_not() {
    use crate::records::KEEP_GENERATIONS;
    let over = OverOneCache::new("overgrown");
    let with_a = format!("{BOOL}\nabbrev a : Bool\na = true\n");
    over.run(&with_a);
    for i in 0..3 {
        over.run(&format!("{BOOL}\nabbrev c{i} : Bool\nc{i} = false\n"));
    }
    // the records of Bool, a, c0, c1, c2; a run of `with_a` uses two
    assert_eq!((over.header("generation"), over.header("records")), (4, 5));
    let mut rewrites = 0;
    loop {
        let before = over.header("generation");
        let again = over.run(&with_a);
        assert!(
            again.decls.iter().all(|d| d.reused),
            "all from their records"
        );
        if over.header("generation") == before {
            break;
        }
        rewrites += 1;
        assert!(rewrites <= KEEP_GENERATIONS, "it goes on for ever");
    }
    // (c0, marked 1, goes in the eighteenth rewrite, the one to generation 22. The four that are
    // left are not MORE than twice the two in use, so c1 and c2 stay)
    assert_eq!(rewrites, 18);
    assert_eq!((over.header("generation"), over.header("records")), (22, 4));
    let settled = over.pack();
    over.run(&with_a);
    assert!(over.pack() == settled, "and is then left alone");
}

/// A run that installs a file's groups from their records works out a row's interface hash once,
/// however many groups read the row: validating a record's reads asks the row's memo. (That the
/// reads ARE validated is not this test's to show: `crates/antt/tests/incremental_oracle.rs` holds
/// cached equal to fresh.)
#[test]
fn validating_recorded_reads_hashes_a_row_once() {
    let root = std::env::temp_dir().join(format!("antt-faults-rhash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    const TEXT: &str = "\
data Bool : Type 0 where
  true : Bool
  false : Bool

abbrev a : Bool
a = true

abbrev b : Bool
b = true

abbrev c : Bool
c = true

abbrev d : Bool
d = true

abbrev e : Bool
e = true

abbrev f : Bool
f = true
";
    // (on one thread, the counter's: the check runs on the thread that asks for it)
    let dir = root.join("cache");
    let (hashed, reused) = antt_terms::with_large_stack(move |stack| {
        let opts = || CheckOptions {
            cache: Some(Cache {
                dir: dir.clone(),
                threads: 0,
            }),
            ..CheckOptions::on(stack)
        };
        let first = check_with(TEXT, "M", &mut NoModules, opts());
        assert_eq!(first.verdict(), Verdict::Accepted);
        crate::incr::key::RHASHES.set(0);
        let again = check_with(TEXT, "M", &mut NoModules, opts());
        assert_eq!(again.verdict(), Verdict::Accepted);
        (
            crate::incr::key::RHASHES.get(),
            again.decls.iter().filter(|d| d.reused).count(),
        )
    });
    assert_eq!(reused, 7, "all from their records");
    // Six groups mention `Bool` and `true`: two rows, each hashed once. (With `key::rhash` called
    // directly in validation the count is fourteen: these two, and two for each of the six.)
    assert_eq!(hashed, 2, "hashes worked out in the second check");
    let _ = std::fs::remove_dir_all(&root);
}

/// Text for the tests of a break while comparisons wait: `F` computes a type from a number, so
/// `F n` against any type waits while `n` is not known. No `n` makes `F n` both `ℕ` and `ℕ → ℕ`. From
/// `blank` to `normal`, but in `first` and `app`, `suc zero` would be applied to `zero` if it were handed on
/// as it is ([`a_term_that_waits_is_not_computed_with`]).
const WAITS: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data Vec (A : Type 0) : ℕ → Type 0 where
  nil : Vec A zero
  cons : {n : ℕ} → A → Vec A n → Vec A (suc n)

abbrev F : ℕ → Type 0
F zero = ℕ → ℕ
F (suc n) = ℕ

data Box (n : ℕ) : Type 0 where
  box : F n → Box n

abbrev un : {n : ℕ} → Box n → F n
un (box x) = x

abbrev blank : ℕ
blank = let n : ℕ = _ in let z : F n = suc zero in let b : ℕ → ℕ = z in let v : Vec ℕ (b zero) = nil in zero

abbrev hole : ℕ
hole = let n : ℕ = ? in let z : F n = suc zero in let b : ℕ → ℕ = z in let v : Vec ℕ (b zero) = nil in zero

abbrev implicit : ℕ
implicit = let b : ℕ → ℕ = un (box (suc zero)) in let v : Vec ℕ (b zero) = nil in zero

abbrev line : (i : 𝕀) → ℕ [ i = 0 ↦ zero ]
line i = let n : ℕ = ? in let z : F n = suc zero in let b : ℕ → ℕ = z in b zero

abbrev clause : ℕ → ℕ
clause zero = zero
clause (suc k) = let n : ℕ = _ in let z : F n = suc zero in let b : ℕ → ℕ = z in let v : Vec ℕ (b zero) = nil in zero

mutual
  data Tree : Type 0 where
    node : Forest → Tree
  data Forest : Type 0 where
    fnil : Forest
    fcons : Tree → Forest → Forest

abbrev mutual
  first : Tree → ℕ
  first (node f) = suc (second f)

  second : Forest → ℕ
  second fnil = let n : ℕ = _ in let z : F n = suc zero in let b : ℕ → ℕ = z in let v : Vec ℕ (b zero) = nil in zero
  second (fcons t f) = first t

abbrev kept : ℕ → (i : 𝕀) → ℕ
kept zero = λ i. zero
kept (suc k) = λ i. let n : ℕ = _ in let z : F n = suc zero in let b : ℕ → ℕ = z in let v : Vec ℕ (b zero) = nil in zero

abbrev failed : ℕ
failed = let m : ℕ = ? in let y : F m = zero in let n : ℕ = _ in let z : F n = suc zero in let e : (i : 𝕀) → ℕ [ i = 0 ↦ n ] = λ i. zero in let b : ℕ → ℕ = z in let v : Vec ℕ (b zero) = nil in zero

abbrev app : (ℕ → ℕ) → ℕ → ℕ
app g x = g x

abbrev normal : ℕ
normal = let n : ℕ = ? in let z : F n = suc zero in let b : ℕ → ℕ = z in let v : Vec ℕ (app b zero) = ? in zero

abbrev right : ℕ
right = let n : ℕ = ? in let z : F n = suc zero in zero

abbrev after : ℕ
after = zero
";

/// A term whose type check waits is stood for until the check has held (spec §5.3), so nothing computes with `suc zero` at `ℕ → ℕ`:
/// no text of `WAITS` breaks. What is left open is asked for, a hole stays a goal, and a comparison that has failed is told as such.
#[test]
fn a_term_that_waits_is_not_computed_with() {
    let c = run_holes(WAITS, None, false, true);
    let internal =
        |n: &(crate::span::Span, String)| crate::report::note_kind(&n.1) == Some("internal");
    for (name, status) in [
        ("blank", Status::Unsolved),
        ("hole", Status::HasHoles),
        ("implicit", Status::Unsolved),
        ("line", Status::HasHoles),
        ("clause", Status::Unsolved),
        ("second", Status::Unsolved),
        ("kept", Status::Unsolved),
        ("normal", Status::HasHoles),
        ("right", Status::HasHoles),
        ("after", Status::Admitted),
    ] {
        let d = c.decls.iter().find(|d| d.name == name).unwrap();
        assert_eq!(d.status, status, "{name}: {:?}", d.errors);
        assert!(d.errors.is_empty(), "{name}: {:?}", d.errors);
        assert!(!d.notes.iter().any(internal), "{name}: {:?}", d.notes);
    }
    let failed = c.decls.iter().find(|d| d.name == "failed").unwrap();
    let [e] = &failed.errors[..] else {
        panic!("{:?}", failed.errors)
    };
    assert_eq!(e.kind, EK::TypeMismatch, "{}", e.message.finding());
    assert!(
        e.message.finding().contains("does not hold"),
        "{}",
        e.message.finding()
    );
    assert!(!failed.notes.iter().any(internal), "{:?}", failed.notes);
}

/// A comparison that is being run again when the break comes is on the list too. `e` decides `n`,
/// which wakes `t` against `W m (ℕ → ℕ)`. Its re-run decides `m` before it gets to `ℕ` against
/// `ℕ → ℕ`, and that wakes the comparison of `v`'s index, which computes and breaks. `zero` against
/// `F q` waits for ever, and may well hold.
#[test]
fn a_comparison_that_is_being_run_again_is_blamed_before_one_that_waits() {
    const SRC: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data Vec (A : Type 0) : ℕ → Type 0 where
  nil : Vec A zero
  cons : {n : ℕ} → A → Vec A n → Vec A (suc n)

abbrev F : ℕ → Type 0
F zero = ℕ → ℕ
F (suc n) = ℕ

abbrev pick : ℕ → (ℕ → ℕ) → ℕ
pick zero f = zero
pick (suc k) f = f zero

data W (k : ℕ) (A : Type 0) : Type 0 where
  w : A → W k A

abbrev mkw : (k : ℕ) → (A : Type 0) → A → W k A
mkw k A a = w a

abbrev unw : (k : ℕ) → (A : Type 0) → W k A → A
unw k A (w a) = a

abbrev H : ℕ → Type 0
H zero = W (suc zero) ℕ
H (suc k) = ℕ

abbrev f : ℕ
f = let q : ℕ = ? in let y : F q = zero in let n : ℕ = _ in let m : ℕ = _ in let t : H n = mkw (suc zero) ℕ (suc zero) in let b : W m (ℕ → ℕ) = t in let v : Vec ℕ (pick m (unw m (ℕ → ℕ) b)) = nil in let e : (i : 𝕀) → ℕ [ i = 0 ↦ n ] = λ i. zero in zero
";
    let c = run_holes(SRC, None, false, true);
    let d = c.decls.iter().find(|d| d.name == "f").unwrap();
    let [e] = &d.errors[..] else {
        panic!("{:?}", d.errors)
    };
    assert_eq!(e.kind, EK::TypeMismatch);
    assert_eq!(
        &SRC[e.span.start as usize..e.span.end as usize],
        "t",
        "{}",
        e.message.finding()
    );
}

/// The value of an `open` that is admitted as a definition goes through the kernel's door like a function. Where the
/// kernel refuses it there and the value has stated something (here what its nested `elim` was compiled to), it is elaborated once more
/// for the refusal's words. A test's fault refuses it: one report, rejected, in the kernel's words; one row; nothing of it in the kernel;
/// what uses the opened name is skipped.
#[test]
fn an_opened_value_that_the_kernel_refuses_is_elaborated_once_more_for_the_words() {
    const TEXT: &str = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nrecord Ops : Type 0 where\n  op : ℕ → ℕ → ℕ\n\nabbrev mk : (ℕ → ℕ → ℕ) → Ops\nmk f = record { op = f }\n\nmod _ (k : ℕ) where\n  open mk (λ (x : ℕ) (y : ℕ). elim k [ zero ↦ x | suc zero ↦ y | suc (suc n) ↦ zero ]) use op as ◌⋆◌\n\n  abbrev t : ℕ → ℕ\n  t a = ◌⋆◌ a a\n";
    const VALUE: &str = "◌⋆◌.@generated";
    let of = |c: &Checked, name: &str| -> Vec<crate::session::DeclReport> {
        (c.decls.iter().filter(|d| d.name == name).cloned()).collect()
    };
    let c = run_src(TEXT, None, false);
    assert_eq!(unadmitted(&c), Vec::new());
    assert!(c.globals.lookup(&super::own(VALUE)).is_some());
    let c = run_src(TEXT, Some((VALUE, FaultAt::Door)), false);
    let value = of(&c, VALUE);
    assert_eq!(value.len(), 1, "{value:#?}");
    assert_eq!(value[0].status, Status::Rejected);
    assert_eq!(value[0].errors.len(), 1, "{:?}", value[0].errors);
    let words = value[0].errors[0].message.finding();
    assert!(words.contains("a test's refusal"), "{words}");
    assert_eq!(c.table.rows().filter(|(_, r)| r.name == VALUE).count(), 1);
    assert!(c.globals.lookup(&super::own(VALUE)).is_none());
    assert_eq!(of(&c, "t")[0].status, Status::Skipped);
}

/// A probe's own run goes through the kernel's door, and where the kernel refuses it there the run is elaborated once more for the refusal's
/// words, as any declaration is (spec §4.7). Here a test's fault refuses the filled run of `f` at the door: the probe does not
/// fit, and says the kernel's words. The declaration keeps its hole, the file goes on, and the kernel holds nothing of `f`. (The kept run
/// has a hole, is not sent to the door, and so does not meet the fault.)
#[test]
fn a_probes_run_that_the_kernel_refuses_is_elaborated_once_more_for_the_words() {
    const TEXT: &str = "data B : Type 0 where\n  t : B\n  u : B\n\nf : B → B\nf t = {! u !}\nf u = t\n\nafter : B\nafter = t\n";
    for (fault, fits) in [(None, true), (Some(("f", FaultAt::Door)), false)] {
        let c = run_src(TEXT, fault, false);
        assert_eq!(
            unadmitted(&c),
            [("f".to_string(), Status::HasHoles, Vec::new())]
        );
        let f = c.decls.iter().find(|d| d.name == "f").expect("f");
        let probe = f.goals[0].probe.as_ref().expect("a probe");
        assert_eq!(probe.fits, fits, "{probe:#?}");
        let words = probe.error.as_deref().unwrap_or_default();
        assert_eq!(words.contains("a test's refusal"), !fits, "{probe:#?}");
        assert!(c.globals.lookup(&super::own("f")).is_none());
    }
}

const A_BLOCK_WITH_A_PROBE: &str = "data B : Type 0 where\n  t : B\n\nmutual\n  data E : Type 0 where\n    ez : E\n    es : O → E\n  data O : Type 0 where\n    os : E → O\n    ob : B → O\n\nmutual\n  evenE : E → B\n  evenE ez = t\n  evenE (es y) = {! oddO y !}\n  oddO : O → B\n  oddO (os x) = evenE x\n  oddO (ob b) = b\n\nafter : B\nafter = t\n";

/// The run of a `mutual` function block with a probe's contents in place goes through the kernel's door too, and leaves nothing:
/// one report and one row a member, and no item of the block in the kernel.
#[test]
fn a_blocks_probe_run_goes_through_the_door_and_leaves_nothing() {
    let c = run_src(A_BLOCK_WITH_A_PROBE, None, false);
    let of = |name: &str| {
        c.decls
            .iter()
            .filter(|d| d.name == name)
            .collect::<Vec<_>>()
    };
    let (even, odd) = (of("evenE"), of("oddO"));
    assert_eq!((even.len(), odd.len()), (1, 1), "{:#?}", c.decls);
    assert_eq!(
        (even[0].status, odd[0].status),
        (Status::HasHoles, Status::HasHoles)
    );
    let probe = even[0].goals[0].probe.as_ref().expect("a probe");
    assert!(probe.fits, "{probe:#?}");
    let members = |n: &str| n == "evenE" || n == "oddO";
    assert_eq!(c.table.rows().filter(|(_, r)| members(&r.name)).count(), 2);
    let held = |n: &str| c.globals.lookup(&super::own(n)).is_some();
    assert!(!held("evenE") && !held("oddO"));
    // (the run's kernel steps are the declaration's: the kept run, which has a hole, takes none)
    assert!(even[0].steps.kernel > 0, "{:?}", even[0].steps);
}

/// That run is refused at the door by a test's fault: once more for the words, as for a single function above.
#[test]
fn a_blocks_probe_run_that_the_kernel_refuses_is_elaborated_once_more_for_the_words() {
    let c = run_src(A_BLOCK_WITH_A_PROBE, Some(("oddO", FaultAt::Door)), false);
    let seen = unadmitted(&c);
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(seen.iter().all(|s| s.1 == Status::HasHoles), "{seen:?}");
    let even = c.decls.iter().find(|d| d.name == "evenE").expect("evenE");
    let probe = even.goals[0].probe.as_ref().expect("a probe");
    let words = probe.error.as_deref().unwrap_or_default();
    assert!(
        !probe.fits && words.contains("a test's refusal"),
        "{probe:#?}"
    );
    let members = |n: &str| n == "evenE" || n == "oddO";
    let held = |n: &str| c.globals.lookup(&super::own(n)).is_some();
    assert!(!held("evenE") && !held("oddO"));
    assert_eq!(c.decls.iter().filter(|d| members(&d.name)).count(), 2);
}

/// A `mutual` block of functions whose second member the kernel refuses after it took the first: the first
/// member's report, which said admitted, is a rejection that points at the second, its row is
/// unadmitted, and the kernel holds nothing of either.
#[test]
fn a_mutual_member_that_went_in_goes_with_the_member_that_is_refused() {
    const TEXT: &str = "data B : Type 0 where\n  t : B\n\nmutual\n  data E : Type 0 where\n    ez : E\n    es : O → E\n  data O : Type 0 where\n    os : E → O\n    ob : B → O\n\nabbrev mutual\n  evenE : E → B\n  evenE ez = t\n  evenE (es y) = oddO y\n  oddO : O → B\n  oddO (os x) = evenE x\n  oddO (ob b) = b\n\nabbrev uses : B\nuses = evenE ez\n";
    let clean = run_src(TEXT, None, false);
    assert_eq!(clean.verdict(), Verdict::Accepted);
    let c = run_src(TEXT, Some(("oddO", FaultAt::Door)), false);
    let held: Vec<String> = (c.globals.defs().iter().flatten())
        .map(|d| d.name.to_string())
        .filter(|n| n.contains("evenE") || n.contains("oddO"))
        .collect();
    let rows: Vec<(String, String)> = (c.table.rows())
        .filter(|(_, r)| r.name == "evenE" || r.name == "oddO")
        .map(|(_, r)| (r.name.clone(), format!("{:?}", r.kernel)))
        .collect();
    let even = c.decls.iter().find(|d| d.name == "evenE").expect("evenE");
    assert_eq!(even.status, Status::Rejected, "{even:#?}");
    assert!(
        even.notes
            .iter()
            .any(|n| n.1.contains("refused with its `mutual` block: see `oddO`")),
        "{:?}",
        even.notes
    );
    assert_eq!(held, Vec::<String>::new());
    assert!(rows.iter().all(|(_, k)| k == "Unadmitted"), "{rows:?}");
    let uses = c.decls.iter().find(|d| d.name == "uses").expect("uses");
    assert_eq!(uses.status, Status::Skipped);
}

/// A right text is never blamed at a limit. Each `elim` is first refused, for it waits on `{A}`, and its check is put off until the next argument has decided that.
#[test]
fn a_refusal_that_would_be_put_off_is_not_given_out_at_a_limit() {
    let src = "data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data Bool : Type 0 where
  true false : Bool

abbrev first : {A B : Type 0} → A → B → A
first a b = a

abbrev ap : {A : Type 0} → (A → ℕ) → A → ℕ
ap g x = g x

in-a-case : Bool → ℕ
in-a-case c = ap (λ x. elim c [ true ↦ first zero x | false ↦ zero ]) zero

at-the-match : ℕ
at-the-match = ap (λ x. elim x [ true ↦ zero | false ↦ zero ]) true
";
    antt_terms::with_large_stack(|stack| {
        for max_steps in 1..600 {
            let limits = antt_terms::store::Limits::on(stack).with_max_steps(max_steps);
            let c = check_file_with(src, CheckOptions::under(limits));
            for e in c.decls.iter().flat_map(|d| &d.errors) {
                let kind = e.kind.name();
                assert!(
                    matches!(&*kind, "ResourceLimit" | "DependsOnUnadmitted"),
                    "at {max_steps}: {e:?}"
                );
            }
        }
    });
}

/// Under a dimension that stands after the matched argument the solutions stay shared. Written out, elaboration tripled with each call of the nest, and a `where`
/// function there was an internal error.
#[test]
fn a_nest_under_a_dimension_that_a_match_binds_is_elaborated_in_its_size() {
    let src = |depth: usize| {
        format!(
            "data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data Tag : ℕ → Type 0 where
  tag : (n : ℕ) → Tag n

data Way : (n : ℕ) → Tag n → Type 0 where
  base : Way zero (tag zero)
  more : (n : ℕ) (t : Tag n) → Way n t → (k : ℕ) (u : Tag k) → Way k u

done : {{n : ℕ}} {{t : Tag n}} → Way n t → ℕ
done _ = zero

mod _ {{n : ℕ}} {{t : Tag n}} (w : Way n t) where
  up : ℕ
  up = suc n
  upt : Tag up
  upt = tag up
  step : Way up upt
  step = more n t w up upt

at : (i : 𝕀) → Way zero (tag zero)
at _ = base

f : ℕ → (i : 𝕀) → ℕ
f zero i = done {}(at i){}
f (suc k) i = zero

g : ℕ → (i : 𝕀) → ℕ
g zero i = zero
g (suc k) i = w i
  where
    w : 𝕀 → ℕ
    w = λ m. done (step (step (at m)))
",
            "(step ".repeat(depth),
            ")".repeat(depth)
        )
    };
    antt_terms::with_large_stack(move |stack| {
        let steps = |depth: usize| {
            let c = check_file_with(&src(depth), CheckOptions::on(stack));
            for d in &c.decls {
                assert_eq!(d.status, Status::Admitted, "{}: {:?}", d.name, d.errors);
            }
            let f = c.decls.iter().find(|d| d.name == "f").expect("f");
            f.steps.elaboration
        };
        let (four, eight) = (steps(4), steps(8));
        assert!(eight < 4 * four, "{four} at depth 4, {eight} at depth 8");
    });
}

/// A leaf's end runs what the leaf has made, and not all that waits around it; and it does not go through the leaves inside it again. The steps grew as the cube of the
/// nest's depth. (A metavariable's telescope is as long as the nest is deep, so the square stays.)
#[test]
fn a_nest_of_local_elims_is_not_gone_through_at_every_leaf() {
    const PRE: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data P : ℕ → Type 0 where
  p : (n : ℕ) → P n

k : {n : ℕ} → (ℕ → ℕ) → P n → ℕ
k f q = zero

index : {n : ℕ} → P n → ℕ
index {n = n} q = n
";
    let open_around = |depth: usize| {
        let layer = "k (λ a. elim a [ zero ↦ zero | suc b ↦ ";
        let nest = layer.repeat(depth) + "zero" + &" ]) (p zero)".repeat(depth);
        format!("{PRE}f : ℕ → ℕ\nf a = {nest}\n")
    };
    let under_a_dimension = |end: &'static str| {
        move |depth: usize| {
            let layer = "elim (index (p a)) [ zero ↦ zero | suc a ↦ ";
            let nest = layer.repeat(depth) + end + &" ]".repeat(depth);
            format!("{PRE}f : ℕ → (i : 𝕀) → ℕ\nf zero i = zero\nf (suc a) i = {nest}\n")
        }
    };
    antt_terms::with_large_stack(move |stack| {
        let steps = |src: String| {
            let c = check_file_with(&src, CheckOptions::on(stack));
            let f = c.decls.iter().find(|d| d.name == "f").expect("f");
            assert!(f.errors.is_empty(), "{:?}", f.errors);
            f.steps.elaboration
        };
        let grows = |src: &dyn Fn(usize) -> String, at_most: u64| {
            let (one, two) = (steps(src(40)), steps(src(80)));
            assert!(two < at_most * one, "{one} steps, then {two}");
        };
        grows(&open_around, 3);
        grows(&under_a_dimension("zero"), 4);
        grows(&under_a_dimension("?"), 4);
    });
}

/// What a leaf leaves open may be decided by what waits outside it: here the blank's one element. Where a V type's level wants such an element, it is
/// given there, and not by the end of some other leaf.
#[test]
fn a_leaf_that_is_open_runs_what_waits_around_it() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

record Unit : Type 0 where

f : ℕ → Unit
f a = let u : Unit = _ in elim a [ zero ↦ u | suc b ↦ u ]

G : Unit → Type 0
G u = ℕ

k : (i : 𝕀) (e : (x : Unit) → Prim.Equiv (G x) (G x)) → {u : Unit} → (V i (G u) (G u) (e u) → G u) → ℕ
k = λ i e h. zero

g : (i : 𝕀) (e : (x : Unit) → Prim.Equiv (G x) (G x)) → ℕ
g i e = k i e (λ v. vproj i v (e _))
";
    antt_terms::with_large_stack(move |stack| {
        let c = check_file_with(src, CheckOptions::on(stack));
        for d in &c.decls {
            assert_eq!(d.status, Status::Admitted, "{}: {:?}", d.name, d.errors);
        }
    });
}

#[test]
fn a_stop_before_the_words_admits_nothing() {
    const TEXT: &str = "\
data Unit : Type 0 where
  tt : Unit
abbrev any {ℓ} : {A : Type ℓ} → (A → Unit) → Unit
any f = tt
blank : Unit
blank = let x : Unit → Unit = _ in tt
level : Unit
level = any {_} {A = (B : Type _) → B} (λ x. tt)
hole : Unit
hole = ?
wrong : Unit
wrong = Unit
";
    for name in ["blank", "level", "hole", "wrong"] {
        let [told, stopped] = [None, Some((name, FaultAt::Telling))].map(|fault| {
            let c = run_src(TEXT, fault, false);
            c.decls.iter().find(|d| d.name == name).unwrap().status
        });
        assert_ne!(told, Status::Admitted, "{name}");
        assert_ne!(stopped, Status::Admitted, "{name}");
    }
}

#[test]
fn a_stop_before_the_words_drops_no_note_and_no_goal() {
    use crate::report::NoteKind;
    const TEXT: &str = "\
data N : Type 0 where
  z : N
  s : N → N
chosen : N → N
chosen n = assumption
abbrev read : N → N
read n = search z
unfoldable may_be_read : N → N
may_be_read n = search z
beside_a_hole : N → N × N
beside_a_hole n = (assumption, ?)
beside_a_refusal : N → N × N
beside_a_refusal n = (assumption, N)
dead : [ 0 = 1 ] → N
dead = z
data C : Type 0 where
  Red Blue : C
like : C → N
like Green = z
";
    let names = "chosen read may_be_read beside_a_hole beside_a_refusal dead like";
    for name in names.split(' ') {
        let told = |fault| {
            let c = run_src(TEXT, fault, false);
            let d = c.decls.iter().find(|d| d.name == name).unwrap();
            let by_its_words =
                |it: &crate::report::Note| crate::report::note_kind(&it.words()) == it.kind.name();
            assert!(d.noted.iter().all(by_its_words), "{:?}", d.notes);
            let mut notes = Vec::from_iter(d.noted.iter().map(|it| (it.kind.key(), it.at.start)));
            notes.sort();
            (d.status, d.goals.len(), notes)
        };
        let whole = told(None);
        assert!(!whole.2.is_empty(), "PREMISE: {name}");
        let mut stopped = told(Some((name, FaultAt::TellingAtALimit)));
        let had = stopped.2.len();
        stopped
            .2
            .retain(|it| it.0 != NoteKind::WhichRunIsTold.key());
        assert!(had > stopped.2.len(), "{name}");
        assert_eq!(stopped, whole, "{name}");
    }
}

/// A panic at a door of the core, before the verdict, refuses that group alone, as a fault of antt's. After the verdict it moves nothing but words. An editor that watches moves no verdict.
#[test]
fn a_panic_at_a_door_refuses_its_group_and_the_run_goes_on() {
    use antt_tree::looks::Door::*;
    const TEXT: &str = "\
data N : Type 0 where
  z : N
  s : N → N
plain : N → N
plain n = s n
chosen : N → N
chosen n = assumption
refused : N → N
refused n = N
holed : N → N
holed n = ?
open_blank : N
open_blank = let x : N → N = _ in z
data D : Type 0 where
  d : N → D
record R : Type 0 where
  f : N
mutual
  ev : N → N
  ev z = z
  ev (s n) = od n
  od : N → N
  od z = z
  od (s n) = ev n
mod _ (r : R) where
  within : N
  within = r.f
abbrev helped : N → N
helped n = go n
  where
    go : N → N
    go m = assumption
last : N → N
last n = chosen (assumption)
no_field : R → N
no_field r = r.g
over : N
over = refused (holed (no_field (record { f = open_blank })))
mutual
  one : N → N
  one z = let x : N → N = _ in z
  one (s n) = two n
  two : N → N
  two z = z
  two (s n) = one n
data Bad : Type 0 where
  bad : N N → Bad
record Two : Type 0 where
  a : N
  b : N
both : Two
both = record { a = refused z; b = N }
data C : Type 0 where
  Red Blue : C
like : C → N
like Red = z
like Green = z
";
    let doors = [Task, Out].map(FaultAt::At);
    let doors = (doors.into_iter()).chain([FaultAt::Lowering, FaultAt::Decoding]);
    let names = "plain chosen refused holed open_blank D R ev within helped last no_field one Bad both like";
    let status = |c: &Checked| Vec::from_iter(c.decls.iter().map(|d| (d.name.clone(), d.status)));
    let verdicts = |c: &Checked| {
        let kinds =
            |d: &crate::session::DeclReport| Vec::from_iter(d.errors.iter().map(|e| e.kind.name()));
        // (the notes by which a host's verdict may go)
        let told = |d: &crate::session::DeclReport| {
            use crate::report::NoteKind::{TacticChoseData, VariableLikeAConstructor};
            let counts = |it: &&crate::report::Note| {
                matches!(it.kind, TacticChoseData | VariableLikeAConstructor)
                    && crate::report::note_kind(&it.words()) == it.kind.name()
            };
            // (where the look at a pattern's type breaks in a group that is not admitted, its variable is warned of)
            if d.status == Status::Unsolved {
                0
            } else {
                d.noted.iter().filter(counts).count()
            }
        };
        let of = |d: &crate::session::DeclReport| {
            (
                d.name.clone(),
                d.status,
                d.signature,
                d.assumed,
                kinds(d),
                d.goals.len(),
                told(d),
            )
        };
        Vec::from_iter(c.decls.iter().map(of))
    };
    for (record_info, allow_holes) in [(false, false), (false, true), (true, false), (true, true)] {
        let run = |fault: Option<Fault>| {
            antt_terms::with_large_stack(move |stack| {
                let opts = CheckOptions {
                    record_info,
                    allow_holes,
                    for_a_report: true,
                    ..CheckOptions::on(stack)
                };
                match fault {
                    Some(f) => check_file_with_fault(TEXT, opts, f),
                    None => check_file_with(TEXT, opts),
                }
            })
        };
        let clean = verdicts(&run(None));
        for at in [
            FaultAt::At(Telling),
            FaultAt::At(Showing),
            FaultAt::Wording,
            FaultAt::Worded,
        ] {
            let mut met = 0;
            for name in names.split(' ') {
                let c = run(Some(Fault {
                    declaration: name.into(),
                    at,
                }));
                // (the look at a pattern's type comes before the verdict)
                let d = c.decls.iter().find(|d| d.name == name).expect("reported");
                if at == FaultAt::At(Showing) && d.errors.iter().any(|e| e.blames_antt()) {
                    continue;
                }
                assert_eq!(
                    verdicts(&c),
                    clean,
                    "{name} {at:?} {record_info} {allow_holes}"
                );
                let marked = |d: &&crate::session::DeclReport| {
                    d.noted
                        .iter()
                        .any(|it| it.kind == crate::report::NoteKind::Internal)
                };
                let marked = c.decls.iter().filter(marked).count();
                assert_eq!(
                    marked > 0,
                    !c.caught.is_empty(),
                    "{name} {at:?} {:?}",
                    c.caught
                );
                met += marked;
            }
            assert!(met > 0, "PREMISE: {at:?}");
        }
    }
    for editor in [false, true] {
        let clean = status(&run_src(TEXT, None, editor));
        for at in doors.clone() {
            let mut met = 0;
            for name in names.split(' ') {
                let c = run_src(TEXT, Some((name, at)), editor);
                assert!(c.stopped.is_none(), "{name} {at:?}");
                let own = |it: &&crate::report::Caught| {
                    it.during == crate::report::CaughtDuring::ItsOwnRun
                };
                let Some(caught) = c.caught.iter().find(own) else {
                    assert_eq!(status(&c), clean, "{name} {at:?}");
                    continue;
                };
                met += 1;
                let d = c.decls.iter().find(|d| d.name == name).expect("reported");
                let blames = d.errors.iter().any(|e| e.blames_antt());
                assert!(
                    blames && d.status == Status::Rejected,
                    "{name} {at:?} {caught:?} {d:?}"
                );
                let rests = |it: &str| match name {
                    "ev" => it == "od",
                    "R" => it == "within" || it == "no_field",
                    "chosen" => it == "last",
                    "one" => it == "two",
                    "refused" => it == "both",
                    _ => false,
                };
                let others = |all: Vec<(String, Status)>| {
                    Vec::from_iter(all.into_iter().filter(|it| it.0 != name && !rests(&it.0)))
                };
                assert_eq!(others(status(&c)), others(clean.clone()), "{name} {at:?}");
            }
            assert!(met > 0, "PREMISE: {at:?}");
        }
    }
}

/// A print that breaks where it is read back goes on without that.
#[test]
fn a_panic_where_a_print_is_read_back_loses_no_run() {
    const TEXT: &str = "\
data N : Type 0 where
  z : N
data P {A : Type 0} (a : A) : Type 0 where
  p : P a
abbrev any : {A : Type 0} → N
any = z
holed : P (any {A = N})
holed = ?
after : N
after = z
";
    let c = antt_terms::with_large_stack(|stack| {
        let at = FaultAt::At(antt_tree::looks::Door::Reread);
        let fault = Fault {
            declaration: String::new(),
            at,
        };
        crate::session::with_planted_fault(fault, || check_file_with(TEXT, CheckOptions::on(stack)))
    });
    assert!(
        c.stopped.is_none() && !c.caught.is_empty(),
        "{:?}",
        c.caught
    );
    let of = |name: &str| c.decls.iter().find(|d| d.name == name).expect("reported");
    assert_eq!(of("holed").status, Status::HasHoles, "{:?}", of("holed"));
    assert_eq!(of("after").status, Status::Admitted);
}

/// What is nested deeper than the stack can follow, as text or as a value, ends in a report at each door; what stands after it is admitted.
#[test]
fn the_end_of_the_stack_loses_no_run() {
    const HEAD: &str = "\
data N : Type 0 where
  z : N
  s : N → N
data P : N → Type 0 where
  p : (n : N) → P n
abbrev dbl : N → N
dbl z = z
dbl (s n) = s (s (dbl n))
abbrev big : N
big = dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (s z))))))))))))))))
abbrev T : N → Type 0
T z = N
T (s n) = N × T n
abbrev F : N → Type 0
F z = N
F (s n) = N → F n
abbrev E : N → N → Type 0
E a b = (i : 𝕀) → N [ i = 0 ↦ a | i = 1 ↦ b ]
";
    let nest = |open: &str, core: &str, close: &str, n| {
        format!("{}{core}{}", open.repeat(n), close.repeat(n))
    };
    let of_text = |n: usize| {
        let deep = nest("(s ", "z", ")", n);
        vec![
            format!("x : N\nx = {deep}"),
            format!("x : P {deep}\nx = ?"),
            format!("x : P {deep}\nx = p z"),
            format!("x : P {deep}\nx = p _"),
            format!(
                "x : N → N\nx {} = z\nx n = n",
                nest("(s ", "k", ")", n / 32)
            ),
            format!("x : {}N\nx = {}?", "N → ".repeat(n), "λ a. ".repeat(n)),
            format!("x : N\nx = {}a", "let a : N = z in ".repeat(n)),
            format!(
                "x : N → N\nx n = {}",
                nest("elim n [ z ↦ z | s k ↦ s (let n = k in ", "?", ") ]", n / 8)
            ),
            format!(
                "x : {}\nx = {}",
                nest("(N × ", "N", ")", n),
                nest("(z, ", "?", ")", n)
            ),
            format!("x : E {deep} {deep} → E {deep} {deep}\nx e = simp e ?"),
            format!("data X : Type 0 where\n  c : P {deep} → X"),
            format!("record X : Type 0 where\n  f : P {deep}"),
        ]
    };
    let of_values = [
        "x : P big\nx = p (s big)",
        "x : P (dbl big)\nx = ?",
        "x : T big\nx = ?",
        "x : T big\nx = z",
        "x : F big\nx = λ a. ?",
        "x : T big → T (s big)\nx t = t",
        "x : E big (s big)\nx = λ i. big",
        "x : E big big\nx = cc",
        "x : E (dbl big) big → E big (dbl big)\nx e = rw e ?",
        "x : T big → T big\nx t = search",
        "x : P big → N\nx (p n) = ?",
        "x : {n : N} → P (dbl n) → N\nx q = z\ny : N\ny = x (p big)",
    ];
    for mib in [4, 24] {
        let texts = [200, 1_600, 6_400].into_iter().flat_map(of_text);
        for text in texts.chain(of_values.map(String::from)) {
            for record_info in [false, true] {
                let src = format!("{HEAD}{text}\nlast : N\nlast = z\n");
                let run = move || {
                    let stack = antt_terms::StackBudget::at_thread_entry(mib << 20);
                    let limits = antt_terms::store::Limits::on(stack).with_max_steps(2_000_000);
                    let (for_a_report, under) = (true, CheckOptions::under(limits));
                    let c = check_file_with(
                        &src,
                        CheckOptions {
                            record_info,
                            for_a_report,
                            ..under
                        },
                    );
                    let last = c.decls.iter().find(|d| d.name == "last");
                    (
                        c.stopped.is_some() || last.is_some_and(|d| d.status == Status::Admitted),
                        c.caught,
                    )
                };
                let thread = std::thread::Builder::new().stack_size(mib << 20).spawn(run);
                let (went_on, caught) = thread.expect("a thread").join().expect("no unwinding");
                assert!(
                    went_on && caught.is_empty(),
                    "{mib} MiB: {text:.80}: {caught:?}"
                );
            }
        }
    }
}

const FOR_A_READER: &str = "\
data N : Type 0 where
  z : N
  s : N → N
infix 4 ◌≡◌
abbrev ◌≡◌ : N → N → Type 0
a ≡ b = (i : 𝕀) → N [ i = 0 ↦ a | i = 1 ↦ b ]
record R (n : N) : Type 0 where
  v : N
";

fn statuses_for_a_reader(
    text: String,
    (record_info, steps): (bool, u64),
    fault: Option<FaultAt>,
) -> Vec<(String, Status)> {
    antt_terms::with_large_stack(move |stack| {
        let limits = antt_terms::store::Limits::on(stack).with_max_steps(steps);
        let opts = CheckOptions {
            record_info,
            ..CheckOptions::under(limits)
        };
        let run = || check_file_with(&format!("{FOR_A_READER}{text}"), opts);
        let declaration = String::new();
        let c = match fault {
            Some(at) => crate::session::with_planted_fault(Fault { declaration, at }, run),
            None => run(),
        };
        assert!(c.caught.is_empty(), "{:?}", c.caught);
        Vec::from_iter(c.decls.iter().map(|d| (d.name.clone(), d.status)))
    })
}

/// The type of an opened value is written out for whoever reads the run. That may take longer than the limit, and the run does not need it.
#[test]
fn a_type_that_only_a_reader_wants_does_not_meet_the_runs_limit() {
    let tower = format!("{}s{}", "d (".repeat(16), ")".repeat(16));
    let ty = format!("(m : N) → R ((λ (d : (N → N) → N → N). {tower} m) (λ f x. f (f x))) → N");
    let one = |name: &str, body: &str| {
        format!(
            "{name} : {ty}\n{name} m r = one\n  where\n    one : N\n    one = {body}\n    open r use v\n"
        )
    };
    let text = one("written", "z") + &one("called", "search only z");
    for editor in [false, true] {
        let all = statuses_for_a_reader(text.clone(), (editor, 20_000), None);
        assert!(
            all.iter().all(|it| it.1 == Status::Admitted),
            "{editor} {all:?}"
        );
    }
}

/// Whichever limit such work meets, and wherever, the verdicts are those of a run that nobody watches.
#[test]
fn a_limit_in_work_for_a_reader_moves_no_verdict() {
    use antt_values::Limit::{Bytes, Memory, Nesting, Stack, Steps};
    let text = "\
rewritten : (a b : N) → a ≡ b → s a ≡ s b
rewritten a b e = rw e (λ _. s b)
simplified : (a b : N) → a ≡ b → s a ≡ s b
simplified a b e = simp e (λ _. s b)
closed : (a b : N) → a ≡ b → s a ≡ s b
closed a b e = cc
f : N → N
f n = n
law : f z ≡ z
unfolding f
law = λ _. z
by_name : s (f z) ≡ s z
by_name = cc law
opened : R z → N
opened r = v
  where
    open r use v
all : (i : 𝕀) → ([ ∀ j. i = 0 ∨ j = 0 ] → N) → N
all i p = z
loops : N → N
loops n = loops n
";
    let door = antt_tree::looks::Door::ForAReader;
    let clean = statuses_for_a_reader(text.into(), (false, 1_000_000), None);
    let admitted = clean.iter().filter(|it| it.1 == Status::Admitted);
    assert_eq!(admitted.count(), clean.len() - 1, "PREMISE: {clean:?}");
    for met in [Steps, Bytes, Memory, Stack, Nesting] {
        for editor in [false, true] {
            let fault = Some(FaultAt::ALimitAt(door, met));
            let all = statuses_for_a_reader(text.into(), (editor, 1_000_000), fault);
            assert_eq!(all, clean, "{met:?} {editor}");
        }
    }
}

/// Where the type of an opened value was not written out, what stands below the line is told by projections.
#[test]
fn what_stands_below_an_open_line_is_told_without_its_type() {
    let text = "\
refused : R z → N
refused r = p 0
  where
    open r use v
    p : v ≡ z
    p = λ _. z
holed : R z → N
holed r = p 0
  where
    open r use v
    p : v ≡ s v
    p = ?
";
    let at = FaultAt::ALimitAt(
        antt_tree::looks::Door::ForAReader,
        antt_values::Limit::Steps,
    );
    for record_info in [false, true] {
        let (refusal, goal) = antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                record_info,
                ..CheckOptions::on(stack)
            };
            let run = || check_file_with(&format!("{FOR_A_READER}{text}"), opts);
            let declaration = String::new();
            let c = crate::session::with_planted_fault(Fault { declaration, at }, run);
            assert!(c.caught.is_empty(), "{:?}", c.caught);
            let [.., refused, holed] = &c.decls[..] else {
                unreachable!()
            };
            let goal = holed.goals[0].goal.clone().expect("a goal");
            (refused.errors[0].clone(), goal.glued)
        });
        assert_eq!(refusal.kind.name(), "BoundaryMismatch", "{refusal:?}");
        assert!(refusal.words().contains("`r.v`"), "{}", refusal.words());
        assert_eq!(goal, "r.v ≡ s r.v");
    }
}

/// Which bit marks a ticket is antt-bytes' `span.rs`'s own affair: no other file of that crate, of antt-formats or of this one names the constant, or takes bits out of a
/// span's start or end.
#[test]
fn the_bit_that_marks_a_ticket_is_named_in_one_file() {
    let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut dirs, mut elsewhere) = (
        vec![
            sources.join("../../antt-bytes/src"),
            sources.join("../../antt-formats/src"),
            sources,
        ],
        Vec::new(),
    );
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|x| x == "rs")
                && !path.ends_with("src/span.rs")
                && !path.ends_with("tests/faults.rs")
            {
                let text = std::fs::read_to_string(&path).expect("a text");
                let bits = [
                    ".start &",
                    ".end &",
                    ".start |",
                    ".end |",
                    ".start >>",
                    ".end >>",
                ];
                // (`&&` and `||` join conditions)
                let masked = |b: &&str| {
                    text.match_indices(*b).any(|(at, _)| {
                        let after = text[at + b.len()..].chars().next();
                        after != b.chars().last()
                    })
                };
                // (the constant's name as a whole word)
                let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
                let named = text.match_indices("TICKET").any(|(at, name)| {
                    !word(text[..at].chars().next_back())
                        && !word(text[at + name.len()..].chars().next())
                });
                if bits.iter().any(masked) || named {
                    elsewhere.push(path);
                }
            }
        }
    }
    assert_eq!(elsewhere, Vec::<std::path::PathBuf>::new());
}
