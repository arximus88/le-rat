// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! What an error says is a list of typed parts, and `antt_syntax` spells it as
//! antt's own front ends print it.

use crate::message::{Message, Part, Place, antt_syntax, words};

#[test]
fn a_string_is_one_unsorted_part() {
    let literal = Message::from("a tuple needs a type here");
    let made = Message::from(String::from("a tuple needs a type here"));
    assert_eq!(literal, made);
    assert_eq!(
        literal.found(),
        [Part::Unsorted("a tuple needs a type here".into())]
    );
    assert_eq!(literal.advice(), None);
}

/// A place is a part of a message among the strings around it. antt's own words have its line and column, and another front end
/// writes the place its own way. A range is two places.
#[test]
fn a_place_is_a_part_among_the_words_around_it() {
    let src = "a\nbc d";
    let lines = crate::span::LineMap::new(src);
    let span = |start: u32, end: u32| crate::span::Span { start, end };
    let d = Place::new(src, &lines, span(5, 6));
    let said = Message::from(crate::m!["the hole at ", d, ", and so on"]);
    assert_eq!(said.to_string(), "the hole at 2:4, and so on");
    let theirs = antt_syntax::message_placing(&said, &|p| format!("byte {}", p.at().start));
    assert_eq!(theirs, "the hole at byte 5, and so on");
    // a range: the first place has all of it, and the second is empty, at its end; in the advice too
    let range = Place::range(src, &lines, span(2, 6));
    let [Part::Place(from), Part::Unsorted(dash), Part::Place(to)] = range.as_slice() else {
        panic!("{range:?}")
    };
    assert_eq!(
        (from.at(), dash.as_str(), to.at()),
        (span(2, 6), "–", span(6, 6))
    );
    let mut ranged = Message::from(range.clone());
    ranged.advise(crate::m!["look at ", d]);
    assert_eq!(ranged.to_string(), "2:1–2:5; look at 2:4");
    let theirs = antt_syntax::message_placing(&ranged, &|p| p.at().start.to_string());
    assert_eq!(theirs, "2–6; look at 5");
}

/// What `join`, `strip_prefix` and `is_empty` are for strings, for runs of parts.
#[test]
fn runs_of_parts_are_joined_stripped_and_asked_whether_they_are_empty() {
    use crate::message::Parts;
    let src = "ab";
    let place = Place::new(
        src,
        &crate::span::LineMap::new(src),
        crate::span::Span::new(1, 2),
    );
    let words = |parts: &Parts| antt_syntax::parts(parts.as_slice());
    let items = || {
        [
            crate::m!["x at ", place],
            Parts::from("y"),
            Parts::default(),
        ]
    };
    assert_eq!(words(&Parts::joined(items(), ", ")), "x at 1:2, y, ");
    assert_eq!(Parts::joined([], ", "), Parts::default());
    let clause = crate::m![" — here ", place];
    assert_eq!(
        clause.strip_prefix(" — ").as_ref().map(words).as_deref(),
        Some("here 1:2")
    );
    assert_eq!(clause.strip_prefix("; "), None);
    assert_eq!(Parts::from(place).strip_prefix(""), None);
    assert_eq!(Parts::default().strip_prefix(""), None);
    assert!(Parts::default().is_empty() && crate::m!["", String::new()].is_empty());
    assert!(!Parts::from(place).is_empty() && !Parts::from(" ").is_empty());
}

/// The places that a refusal's legend names ("introduced at 13:9") are parts of its message, with the ranges that the error's `related`
/// has. So a host that made the text from a file of its user's can print the refusal with places of that file
/// (`ElabError::words_placing`).
#[test]
fn a_place_that_a_legend_names_is_a_part_of_the_message() {
    use crate::elab::error::Related;
    const SRC: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data Box (A : Type 0) : Type 0 where
  box : A → Box A

abbrev wantsBox : {A : Type 0} → Box A → ℕ
wantsBox b = zero

abbrev wrong : ℕ
wrong = wantsBox zero
";
    let e = super::with_large_stack(move |_| {
        let checked = crate::session::check_file(SRC, antt_terms::StackBudget::UNLIMITED);
        let wrong = (checked.decls.iter().find(|d| d.name == "wrong")).expect("declared");
        wrong.errors[0].clone()
    });
    let named: Vec<_> = (e.message.found().iter())
        .filter_map(|part| match part {
            Part::Place(place) => Some(place.at()),
            _ => None,
        })
        .collect();
    let related: Vec<_> = (e.related.iter())
        .filter_map(|r| match r {
            Related::Introduced { at, .. } => Some(*at),
            _ => None,
        })
        .collect();
    let [at] = named[..] else {
        panic!("{:?}", e.message)
    };
    assert_eq!(named, related, "{:?}", e.message);
    let (line, column) = crate::span::LineMap::new(SRC).line_col(SRC, at.start);
    let whose = "here `?0` is the implicit argument {A} of `wantsBox` (introduced at";
    let ours = format!("{whose} {line}:{column})");
    assert!(e.words().contains(&ours), "{}", e.words());
    let theirs = e.words_placing(&|place| format!("user.rs, byte {}", place.at().start));
    assert!(
        theirs.contains(&format!("{whose} user.rs, byte {})", at.start)),
        "{theirs}"
    );
    assert_eq!(
        theirs.replace(
            &format!("user.rs, byte {}", at.start),
            &format!("{line}:{column}")
        ),
        e.words()
    );
}

/// A refusal at a resource limit says where the elaborator was, in words such as "it was elaborating the text at 1:12–1:18". The two ends of that range
/// are parts of the message: the first has the whole range, and the second is empty and stands at its end.
#[test]
fn the_place_where_a_limit_was_met_is_a_part_of_the_message() {
    // (the λ needs the head form of its type, which needs all of `big 30`)
    let src = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev twofold : ℕ → ℕ\ntwofold zero = zero\ntwofold (suc n) = suc (suc (twofold n))\n\n\
               abbrev big : ℕ → ℕ\nbig zero = suc zero\nbig (suc n) = twofold (big n)\n\n\
               abbrev T : ℕ → Type 0\nT zero = ℕ → ℕ\nT (suc n) = T n\n\nf : ℕ\nf = let g : T (big 30) = λ x. x in zero\n";
    let limits = antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED);
    let options = crate::session::CheckOptions::under(limits.with_max_steps(50_000));
    let checked = crate::session::check_file_with(src, options);
    let e = &(checked.decls.iter().find(|d| d.name == "f"))
        .expect("f")
        .errors[0];
    let first = (e.message.found().iter()).position(|part| matches!(part, Part::Place(_)));
    let (before, from_there) = e.message.found().split_at(first.expect("a place"));
    let [Part::Place(from), Part::Unsorted(dash), Part::Place(to), ..] = from_there else {
        panic!("{:?}", e.message)
    };
    assert_eq!(
        (antt_syntax::parts(before).as_str(), dash.as_str()),
        ("in its elaboration (it was elaborating the text at ", "–")
    );
    let (whole, end) = (from.at(), to.at());
    assert!(whole.start < whole.end, "{whole:?}");
    assert_eq!((end.start, end.end), (whole.end, whole.end));
    let theirs = e.words_placing(&|place| format!("byte {}", place.at().start));
    let said = format!("the text at byte {}–byte {}", whole.start, whole.end);
    assert!(theirs.contains(&said), "{theirs}");
}

#[test]
fn words_put_around_what_was_found_leave_the_advice_last() {
    let mut said = Message::from("a tuple needs a type here");
    said.advise("use a typed `let`");
    said.prepend("in the proof given: ");
    said.append(" (checked late)");
    assert_eq!(
        said.finding(),
        "in the proof given: a tuple needs a type here (checked late)"
    );
    assert_eq!(
        said.to_string(),
        "in the proof given: a tuple needs a type here (checked late); use a typed `let`"
    );
}

#[test]
fn as_one_string_a_message_is_what_was_found_and_then_the_advice() {
    let mut said = Message::from("a tuple needs a type here");
    said.advise("use a typed `let`");
    let whole = "a tuple needs a type here; use a typed `let`";
    assert_eq!(said.to_string(), whole);
    assert_eq!(format!("{said}"), whole);
    assert_eq!(format!("{said:.7}"), "a tuple");
    assert_eq!(String::from(said), whole);
}

/// Which limits a message speaks of raising stands beside its words, not in them, whether it is noted before the advice or after.
#[test]
fn the_limits_that_a_message_speaks_of_raising_are_no_part_of_its_words() {
    use crate::message::{RunLimit, antt_syntax};
    let mut said = Message::from("stopped at the step limit");
    assert_eq!(said.raising().count(), 0);
    assert_eq!(antt_syntax::the_commands_flags(&said), "");
    said.speaks_of_raising(RunLimit::Memory);
    said.advise("split the proof");
    said.speaks_of_raising(RunLimit::Steps);
    said.speaks_of_raising(RunLimit::Steps);
    assert_eq!(
        said.to_string(),
        "stopped at the step limit; split the proof"
    );
    assert_eq!(
        said.raising().collect::<Vec<_>>(),
        [RunLimit::Steps, RunLimit::Memory]
    );
    assert_eq!(
        antt_syntax::the_commands_flags(&said),
        "; `--step-limit N` sets the step limit; `--memory-limit SIZE` sets the memory limit"
    );
}

#[test]
fn a_second_clause_about_the_print_follows_the_first() {
    let first = "as printed, the two types differ only where …: ";
    // the message begins with the first clause
    let mut begun = Message::from("expected type `A`");
    begun.prepend(Part::AsPrinted(first.into()));
    begun.add_as_printed(first, "unfolded, the two types are …");
    assert_eq!(
        begun.found(),
        [
            Part::AsPrinted("as printed, the two types differ only where …; ".into()),
            Part::AsPrinted("unfolded, the two types are …: ".into()),
            Part::Unsorted("expected type `A`".into()),
        ]
    );
    // no first clause in the message, `first` empty or not
    for first in ["", first] {
        let mut bare = Message::from("expected type `A`");
        bare.add_as_printed(first, "unfolded, the two types are …");
        assert_eq!(
            bare.finding(),
            "unfolded, the two types are …: expected type `A`"
        );
    }
    // words stand before the first clause
    let mut wrapped = Message::from("expected type `A`");
    wrapped.prepend(Part::AsPrinted(first.into()));
    wrapped.prepend("in the proof given: ");
    wrapped.add_as_printed(first, "unfolded, the two types are …");
    assert_eq!(
        wrapped.finding(),
        format!("unfolded, the two types are …: in the proof given: {first}expected type `A`")
    );
}

#[test]
fn a_front_ends_own_words_are_words() {
    let own = Message::from(words(String::from("no such field")));
    assert_eq!(own.found(), [Part::Words("no such field".into())]);
    assert_eq!(own.to_string(), "no such field");
}

/// The error that `wrong = g f` raises: a mismatch of two function types.
fn a_mismatch() -> crate::elab::error::ElabError {
    const SRC: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data Bit : Type 0 where
  b0 : Bit
  b1 : Bit

abbrev f : ℕ → Bit
f n = b0

abbrev g : (ℕ → ℕ) → ℕ
g h = zero

abbrev wrong : ℕ
wrong = g f
";
    super::with_large_stack(move |_| {
        let checked = crate::session::check_file(SRC, antt_terms::StackBudget::UNLIMITED);
        let wrong = (checked.decls.iter().find(|d| d.name == "wrong")).expect("declared");
        wrong.errors[0].clone()
    })
}

#[test]
fn a_mismatch_holds_its_two_types_as_terms() {
    let e = a_mismatch();
    let [before, expected, between, actual, ..] = e.message.found() else {
        panic!("{:?}", e.message)
    };
    assert_eq!(
        (before, between),
        (
            &Part::Unsorted("expected type `".into()),
            &Part::Unsorted("`, but this has type `".into())
        )
    );
    assert!(matches!(expected, Part::Term(_)) && matches!(actual, Part::Term(_)));
    assert_eq!(
        (expected.print().into_text(), actual.print().into_text()),
        ("ℕ → ℕ".to_string(), "ℕ → Bit".to_string())
    );
    assert!(
        (e.words()).starts_with("expected type `ℕ → ℕ`, but this has type `ℕ → Bit`"),
        "{}",
        e.words()
    );
}

#[test]
fn another_front_end_can_spell_the_terms_its_own_way() {
    use antt_text::show::{Node, NodeId, Term};
    // (enough of a printer for these two types: `->` for antt's `→`)
    fn spell(t: &Term, n: NodeId) -> String {
        match t.node(n) {
            Node::Pi(None, a, b) => format!("{} -> {}", spell(t, *a), spell(t, *b)),
            Node::DataTy(sort, _) => sort.name.to_string(),
            other => panic!("{other:?}"),
        }
    }
    let said: String = (a_mismatch().message.found().iter())
        .map(|part| match part {
            Part::Term(t) => spell(t, t.root()),
            other => other.print().into_text(),
        })
        .collect();
    // (a name in the data is the kernel's, whole: how much of it to write is the front end's choice too)
    let (n, bit) = (super::own("ℕ"), super::own("Bit"));
    let expected = format!("expected type `{n} -> {n}`, but this has type `{n} -> {bit}`");
    assert!(said.starts_with(&expected), "{said}");
}

/// The kernel refuses a data declaration at the admitting call, and nothing holds the declaration afterward. Its
/// refusal names the declaration's own constructors all the same: it brings them along
/// (`antt_terms::published::Showing::of`). This is the elaborator's road, a copy over `Globals::showing` after `add_data`;
/// antt-text's test of the same sentence goes over a pool worker's `last_check`.
#[test]
fn a_refused_data_declarations_own_constructors_are_named() {
    let src =
        "data T : Type 0 where\n  a : T\n  b : T\n  sq : (i j : 𝕀) → T [ i = 0 ↦ a | j = 0 ↦ b ]\n";
    let said = antt_terms::with_large_stack(move |_| {
        let checked = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
        let refused = checked.decls.iter().find(|d| d.name == "T").expect("T");
        assert_eq!(refused.status, crate::session::Status::Rejected);
        refused.errors[0].words().into_owned()
    });
    // (each as it is written in its module, where its whole name cannot be written)
    assert!(said.contains("`a` versus `b` there"), "{said}");
}

/// Two faces that differ only in an implicit argument which no text can write are told apart all the same: what is left out elsewhere is written here, though it does not paste. (A
/// path's end computes to a parameter that a field hides.) And a field that the text leaves unnamed takes no name from a parameter: `c x`, not `c x'`.
#[test]
fn two_faces_are_told_apart_and_an_unnamed_field_hides_nothing() {
    let said = |text: &str| {
        let src = format!(
            "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata Is : ℕ → Type 0 where\n  is : (m : ℕ) → Is m\n\n\
             pk : {{k : ℕ}} → Is k\npk {{k}} = is k\n\nwi : {{k : ℕ}} → Is k → ℕ\nwi z = zero\n\n{text}"
        );
        antt_terms::with_large_stack(move |_| {
            let checked = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let refused = checked.decls.iter().find(|d| d.name == "U").expect("U");
            refused.errors[0].words().into_owned()
        })
    };
    let apart = said(
        "data U {n : ℕ} (x : Is n) {m : ℕ} (x2 : Is m) : Type 0 where\n  e : U x x2\n  c : ℕ → U x x2\n  \
         sq : (y : Path ℕ n m) → (n m : ℕ) → (i j : 𝕀) → U x x2 [ i = 0 ↦ c (wi (pk {k = y 0})) | j = 0 ↦ c (wi (pk {k = y 1})) ]\n",
    );
    assert!(
        apart.contains("`c (wi {k = n'} (pk {k = n'}))` versus `c (wi {k = m'} (pk {k = m'}))`"),
        "{apart}"
    );
    // (so too where the two read unlike for another reason, here a bound name)
    let under_binders = said(
        "data U {n : ℕ} (x : Is n) {m : ℕ} (x2 : Is m) : Type 0 where\n  e : U x x2\n  c2 : (ℕ → ℕ) → U x x2\n  \
         sq : (y : Path ℕ n m) → (n m : ℕ) → (i j : 𝕀) → U x x2 [ i = 0 ↦ c2 (λ a. wi (pk {k = y 0})) | j = 0 ↦ c2 (λ b. wi (pk {k = y 1})) ]\n",
    );
    assert!(
        under_binders.contains("{k = n'}") && under_binders.contains("{k = m'}"),
        "{under_binders}"
    );
    let unnamed = said(
        "data U (x : ℕ) : Type 0 where\n  e : U x\n  c : ℕ → U x\n  sq : ℕ → (i j : 𝕀) → U x [ i = 0 ↦ c x | j = 0 ↦ e ]\n",
    );
    assert!(unnamed.contains("`c x` versus `e`"), "{unnamed}");
}

/// A boundary's refusal names its face by the dimensions that the text binds. Where the text binds one as `_`, the face shows a name that nothing binds, `x = 0`, and the refusal
/// says so, in words and as data. The face's variables are named as the two terms' are, which may stand beneath further
/// binders: in `λ _ x. suc x` the dimension gives way to the text's `x`. Of a dimension that the text names nothing is said.
#[test]
fn a_boundarys_refusal_says_that_its_face_shows_a_dimension_that_the_text_leaves_unnamed() {
    // the refusal's words, and the names that its data list as not in scope
    let said = |text: &str| {
        let src = format!(
            "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata S¹ : Type 0 where\n  base : S¹\n  \
             loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]\n\n{text}"
        );
        antt_terms::with_large_stack(move |_| {
            let checked = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let refused = checked.decls.iter().find(|d| d.name == "p").expect("p");
            let listed: Vec<String> = (refused.errors[0].related.iter())
                .filter_map(|related| match related {
                    crate::elab::error::Related::NotInScope { name, .. } => Some(name.clone()),
                    _ => None,
                })
                .collect();
            (refused.errors[0].words().into_owned(), listed)
        })
    };
    for (text, shown, told) in [
        // a λ at a path; beside a variable `x` of the text's; the first of two dimensions; a clause's own pattern
        (
            "p : Path ℕ zero (suc zero)\np = λ _. suc zero\n",
            "on the face `x = 0` this λ's body is `1`",
            &["x"][..],
        ),
        (
            "p : (x : ℕ) → Path ℕ x (suc x)\np x = λ _. suc x\n",
            "on the face `x' = 0` this λ's body is `suc x`",
            &["x'"],
        ),
        (
            "p : (i j : 𝕀) → ℕ [ i = 0 ↦ zero | j = 0 ↦ zero ]\np = λ _ j. suc zero\n",
            "on the face `x = 0`",
            &["x"],
        ),
        (
            "p : (i : 𝕀) → ℕ [ i = 0 ↦ zero ]\np _ = suc zero\n",
            "on the face `x = 0` this clause's body is `1`",
            &["x"],
        ),
        // beneath further binders: one that the text names `x`; two dimensions and a face between them; a second `_`
        (
            "p : Path (ℕ → ℕ) (λ n. n) (λ n. suc n)\np = λ _ x. suc x\n",
            "on the face `x' = 0` this λ's body is `suc x`, but the extension (path) type requires `x`",
            &["x'"],
        ),
        (
            "p : (f : 𝕀 → ℕ → ℕ) (i j : 𝕀) → (ℕ → ℕ) [ i = j ↦ f j ]\np f = λ _ _ x. suc x\n",
            "on the face `x' = x''` this λ's body is `suc x`, but the extension (path) type requires `f x' x`",
            &["x'", "x''"],
        ),
        (
            "p : Path ((x : ℕ) → ℕ) (λ n. n) (λ n. suc n)\np = λ _ _. suc zero\n",
            "on the face `x' = 0` this λ's body is `1`, but the extension (path) type requires `x`",
            &["x'", "x"],
        ),
        // a path constructor's case whose sides are moved to the clause's body, beside an argument that the clause names `i`
        (
            "p : S¹ → ℕ → ℕ\np base n = n\np (loop _) i = suc i\n",
            "on the face `i' = 0` the case `p (loop i') i` gives `suc i`",
            &["i'"],
        ),
        // a term against a subtype's face; a part of a system against an earlier part
        (
            "p : (i : 𝕀) → (ℕ [ i = 0 ↦ zero ])\np _ = suc zero\n",
            "on the face `i = 0` this term is `1`",
            &["i"],
        ),
        (
            "p : (i j : 𝕀) → [ i = 0 ∨ j = 0 ] → ℕ\np _ j = [ 0 = 0 ↦ zero | 0 = 0 ↦ suc zero ]\n",
            "where `i = 0` this face is `1`",
            &["i"],
        ),
        // named
        (
            "p : Path ℕ zero (suc zero)\np = λ i. suc zero\n",
            "on the face `i = 0`",
            &[],
        ),
        // a path constructor's case whose sides name no dimension: the face and the case's label do
        (
            "p : S¹ → ℕ\np base = zero\np (loop _) = suc zero\n",
            "on the face `i = 0` the case `p (loop i)` gives `1`",
            &["i"],
        ),
    ] {
        let (words, listed) = said(text);
        assert!(words.contains(shown), "{words}");
        assert_eq!(listed, told, "{words}");
        let names: Vec<String> = told.iter().map(|name| format!("`{name}`")).collect();
        let sentence = match told.len() {
            0 => "not in scope here".to_string(),
            1 => format!("{} is not in scope here", names[0]),
            _ => format!("{} are not in scope here", names.join(", ")),
        };
        assert_eq!(
            words.matches(&sentence).count(),
            told.len().min(1),
            "{words}"
        );
    }
    // What to do about it fits a binder that is written `_`: a dimension is never implicit, and `{name = …}` is refused for one. (The text starts at line 9.)
    let (one, _) = said("p : Path ℕ zero (suc zero)\np = λ _. suc zero\n");
    assert!(
        one.contains("does not paste back as it stands: the text binds it as `_`, at 10:7; write a name there first"),
        "{one}"
    );
    let (two, _) = said("p : Path ((x : ℕ) → ℕ) (λ n. n) (λ n. suc n)\np = λ _ _. suc zero\n");
    assert!(
        two.contains("the text binds them as `_`, at 10:7 and 10:9; write names there first"),
        "{two}"
    );
    for words in [one, two] {
        assert!(!words.contains("{name = …}"), "{words}");
    }
}

/// Which variables a refusal tells of as bound by a `_` of the text's, and where: a clause's, and a field's in a
/// constructor's pattern, however deep, and in a case of `elim e as … [ … ]`. An implicit argument that the clause passes over keeps the sentence whose advice fits it, after the other.
#[test]
fn a_refusal_tells_where_the_text_binds_as_a_blank_what_it_shows() {
    let said = |text: &str| {
        let src = format!(
            "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata P : ℕ → Type 0 where\n  mk : (n : ℕ) → P n\n\n\
             abbrev idP : (n : ℕ) → P n\nidP n = mk n\n\n{text}"
        );
        antt_terms::with_large_stack(move |_| {
            let checked = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let refused = checked.decls.iter().find(|d| d.name == "t").expect("t");
            refused.errors[0].words().into_owned()
        })
    };
    // (the text starts at line 11)
    let new = |at: &str| format!("the text binds it as `_`, at {at}; write a name there first");
    let old = "name it there first: `{name = …}`";
    for (text, at) in [
        ("t : (n : ℕ) → P (suc n)\nt _ = idP zero\n", "12:3"),
        (
            "t : (n : ℕ) → P n\nt zero = idP zero\nt (suc _) = idP zero\n",
            "13:8",
        ),
        (
            "t : (n : ℕ) → P n\nt zero = idP zero\nt (suc zero) = idP (suc zero)\nt (suc (suc _)) = idP zero\n",
            "14:13",
        ),
        (
            "t : (n : ℕ) → P n\nt n = elim n as (λ k. P k) [ zero ↦ idP zero | suc _ ↦ idP zero ]\n",
            "12:52",
        ),
    ] {
        let words = said(text);
        assert!(words.contains(&new(at)), "{words}");
        assert!(!words.contains(old), "{words}");
    }
    let words = said("t : {n : ℕ} → P (suc n)\nt = idP zero\n");
    assert!(
        words.contains(old) && !words.contains("binds it as"),
        "{words}"
    );
    let both = said(
        "data Q : ℕ → ℕ → Type 0 where\n  q : (a b : ℕ) → Q a b\n\nabbrev idQ : (a b : ℕ) → Q a b\nidQ a b = q a b\n\nt : {n : ℕ} → (m : ℕ) → Q n m\nt _ = idQ zero zero\n",
    );
    let (first, second) = (both.find(&new("18:3")), both.find(old));
    assert!(first.is_some() && first < second, "{both}");
}

/// A refusal of the kernel's that shows a variable which the declaration's own text hides says so: no text names it where the refusal stands, so what is shown does not paste
/// back. It says nothing of a variable that the print leaves out, or that the text can write.
#[test]
fn a_refusal_of_the_kernels_says_which_variables_the_text_hides() {
    let said = |text: &str| {
        let src = format!(
            "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata P : ℕ → Type 0 where\n  p : (n : ℕ) → P n\n\n\
             pick : {{k : ℕ}} → P k → ℕ\npick z = zero\n\n{text}"
        );
        antt_terms::with_large_stack(move |_| {
            let checked = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let refused = checked.decls.iter().find(|d| d.name == "U").expect("U");
            refused.errors[0].words().into_owned()
        })
    };
    // two parameters that two fields hide, reached through a path's ends
    let both = said(
        "data U {n : ℕ} (x : P n) {m : ℕ} (x2 : P m) : Type 0 where\n  e : U x x2\n  c : ℕ → U x x2\n  \
         sq : (y : Path ℕ n m) → (n m : ℕ) → (i j : 𝕀) → U x x2 [ i = 0 ↦ c (pick (p (y 0))) | j = 0 ↦ c (pick (p (y 1))) ]\n",
    );
    assert!(both.contains("(p n'))` versus"), "{both}");
    for name in ["n", "m"] {
        let sentence = format!(
            "`{name}'` is the `{name}` that is bound further out, which a nearer `{name}` hides here, so what is shown does not paste back as it stands"
        );
        assert_eq!(both.matches(&sentence).count(), 1, "{both}");
    }
    // one variable in both faces is told of once
    let twice = said(
        "data U {n : ℕ} (x : P n) : Type 0 where\n  e : U x\n  c : ℕ → U x\n  \
         sq : (y : Path ℕ n n) → (n : ℕ) → (i j : 𝕀) → U x [ i = 0 ↦ c (pick (p (y 0))) | j = 0 ↦ c (suc (pick (p (y 1)))) ]\n",
    );
    assert_eq!(
        twice
            .matches("`n'` is the `n` that is bound further out")
            .count(),
        1,
        "{twice}"
    );
    // A face wants an implicit field of the declaration's own constructor given. So the field is written, and the hidden variable in it is told of, for a path constructor as for a
    // point constructor: left out, what is shown would draw `ImplicitRequired` when pasted, even after the advice is taken.
    for (constructor, first, second, shown) in [
        (
            "pc : {k : ℕ} → P k → (i : 𝕀) → U x [ i = 0 ↦ e | i = 1 ↦ e ]",
            "pc {k = y 0} x l",
            "pc {k = zero} (p zero) l",
            "`pc {k = n'} x l` versus",
        ),
        (
            "cc : {k : ℕ} → P k → U x",
            "cc {k = y 0} x",
            "cc {k = zero} (p zero)",
            "`cc {k = n'} x` versus",
        ),
    ] {
        let field = said(&format!(
            "data U {{n : ℕ}} (x : P n) : Type 0 where\n  e : U x\n  {constructor}\n  \
             sq : (y : Path ℕ n n) → (n : ℕ) → (i j l : 𝕀) → U x [ i = 0 ↦ {first} | j = 0 ↦ {second} ]\n",
        ));
        assert!(field.contains(shown), "{field}");
        assert_eq!(
            field
                .matches("`n'` is the `n` that is bound further out")
                .count(),
            1,
            "{field}"
        );
    }
    // a path constructor of an EARLIER data type may leave its field out in a face, so there it is still left out, and nothing is said
    let earlier = said(
        "data W {n : ℕ} (x : P n) : Type 0 where\n  ev : W x\n  pv : {k : ℕ} → P k → (i : 𝕀) → W x [ i = 0 ↦ ev | i = 1 ↦ ev ]\n\n\
         data U {n : ℕ} (x : P n) : Type 0 where\n  e : U x\n  cv : W x → U x\n  \
         sq : (y : Path ℕ n n) → (n : ℕ) → (i j l : 𝕀) → U x [ i = 0 ↦ cv (pv {k = y 0} x l) | j = 0 ↦ cv (pv {k = zero} (p zero) l) ]\n",
    );
    assert!(earlier.contains("`cv (pv x l)` versus"), "{earlier}");
    assert!(!earlier.contains("does not paste back"), "{earlier}");
    // a parameter `n'` that nothing hides keeps its name beside two fields `n`, and nothing is said of it
    let primed = said(
        "data U {n' : ℕ} (x : P n') : Type 0 where\n  e : U x\n  c : ℕ → U x\n  \
         sq : (y : Path ℕ n' n') → (n : ℕ) → (n : ℕ) → (i j : 𝕀) → U x [ i = 0 ↦ c (pick (p (y 0))) | j = 0 ↦ e ]\n",
    );
    assert!(primed.contains("(p n'))` versus `e`"), "{primed}");
    assert!(!primed.contains("does not paste back"), "{primed}");
    // the hidden parameter stands only where the print leaves it out; and nothing is hidden, beside a field that the text leaves unnamed
    for text in [
        "data U {n : ℕ} (x : P n) : Type 0 where\n  e : U x\n  c : ℕ → U x\n  \
         sq : (n : ℕ) → (i j : 𝕀) → U x [ i = 0 ↦ c (pick x) | j = 0 ↦ e ]\n",
        "data U (x : ℕ) : Type 0 where\n  e : U x\n  c : ℕ → U x\n  sq : ℕ → (i j : 𝕀) → U x [ i = 0 ↦ c x | j = 0 ↦ e ]\n",
    ] {
        let words = said(text);
        assert!(words.contains("versus `e`"), "{words}");
        assert!(!words.contains("does not paste back"), "{words}");
    }
}

/// What the kernel shows of two faces that disagree can be written in a face. antt reads a face by a grammar of its own: a composition stands there without its
/// type, which elsewhere a full print writes in a `let`. A field that is spelled like a parameter keeps its name, by which the face
/// writes it, and an implicit argument that would show the parameter is left out. Each text is checked again with what was shown for its first face in that face's place, and says
/// the same.
#[test]
fn what_is_shown_of_a_refused_face_is_read_in_a_face() {
    let said = |text: String| {
        let src = format!(
            "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata P : ℕ → Type 0 where\n  p : (n : ℕ) → P n\n\n{text}"
        );
        antt_terms::with_large_stack(move |_| {
            let checked = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let refused = checked.decls.iter().find(|d| d.name == "U").expect("U");
            refused.errors[0].words().into_owned()
        })
    };
    // the declaration, with `#` for its first face; that face as written; the two faces as shown
    for (declared, written, shown) in [
        (
            "data U {n : ℕ} (x : P n) : Type 0 where\n  e : U x\n  f : U x\n  sq : (i j : 𝕀) → U x [ i = 0 ↦ # | j = 0 ↦ f ]\n",
            "hcom 0 1 e [ ]",
            "`hcom 0 1 e [ ]` versus `f` there",
        ),
        (
            "data U {n : ℕ} (x : P n) : Type 0 where\n  e : U x\n  f : U x\n  c : {m : ℕ} → P m → U x\n  \
             sq : (i j : 𝕀) → U x [ i = 0 ↦ # | j = 0 ↦ f ]\n",
            "hcom 0 1 (hcom 1 0 (c {m = n} x) [ ]) [ ]",
            "`hcom 0 1 (hcom 1 0 (c {m = n} x) [ ]) [ ]` versus `f` there",
        ),
        (
            "data U {n : ℕ} (x : P n) : Type 0 where\n  e : U x\n  f : ℕ → U x\n  sq : (n : ℕ) → (i j : 𝕀) → U x [ i = 0 ↦ # | j = 0 ↦ e ]\n",
            "hcom 0 1 (f n) [ ]",
            "`hcom 0 1 (f n) [ ]` versus `e` there",
        ),
        // (a block's variable is hidden by the field likewise)
        (
            "mod _ {n : ℕ} (w : P n) where\n  data U {m : ℕ} (x : P m) : Type 0 where\n    e : U x\n    f : ℕ → U x\n    \
             sq : (n : ℕ) → (i j : 𝕀) → U x [ i = 0 ↦ # | j = 0 ↦ e ]\n",
            "hcom 0 1 (f n) [ ]",
            "`hcom 0 1 (f n) [ ]` versus `e` there",
        ),
        // (An implicit parameter of the declaration's own type is written as one, though no row tells of it yet. Inside a block the type is written without the block's
        // variables, and the positions are counted past them.)
        (
            "data U {n : ℕ} (x : P n) : ℕ → Type 0 where\n  e : U x zero\n  f : U x zero\n  \
             sq : (i j : 𝕀) → U x zero [ i = 0 ↦ # | j = 0 ↦ f ]\n",
            "fcoe 0 1 (z. U x zero) e",
            "`fcoe 0 1 (z. U {n = n} x 0) e` versus `f` there",
        ),
        (
            "mod _ {k : ℕ} (w : P k) where\n  data U {n : ℕ} (x : P n) : ℕ → Type 0 where\n    e : U x zero\n    f : U x zero\n    \
             sq : (i j : 𝕀) → U x zero [ i = 0 ↦ # | j = 0 ↦ f ]\n",
            "fcoe 0 1 (z. U x zero) e",
            "`fcoe 0 1 (z. U {n = n} x 0) e` versus `f` there",
        ),
        // (An implicit parameter that a field hides has no name in the face. So it is left out, though the print is a full one, and antt fills it in.)
        (
            "data U {n : ℕ} (x : P n) : ℕ → Type 0 where\n  e : U x zero\n  f : ℕ → U x zero\n  \
             sq : (n : ℕ) → (i j : 𝕀) → U x zero [ i = 0 ↦ # | j = 0 ↦ e ]\n",
            "fcoe 0 1 (z. U x zero) (f n)",
            "`fcoe 0 1 (z. U x 0) (f n)` versus `e` there",
        ),
        (
            "data U {n : ℕ} (x : P n) {m : ℕ} (y : P m) : ℕ → Type 0 where\n  e : U x y zero\n  f : ℕ → U x y zero\n  \
             sq : (n : ℕ) → (i j : 𝕀) → U x y zero [ i = 0 ↦ # | j = 0 ↦ e ]\n",
            "fcoe 0 1 (z. U x y zero) (f n)",
            "`fcoe 0 1 (z. U x {m = m} y 0) (f n)` versus `e` there",
        ),
        // (so too one that the argument after it tells, here a call, which a print that is not full leaves out for that reason)
        (
            "abbrev same : {k : ℕ} → P k → P k\nsame z = z\n\npick : {k : ℕ} → P k → ℕ\npick z = zero\n\n\
             data U {n : ℕ} (x : P n) : Type 0 where\n  e : U x\n  c : ℕ → U x\n  sq : (n : ℕ) → (i j : 𝕀) → U x [ i = 0 ↦ # | j = 0 ↦ e ]\n",
            "c (pick (same x))",
            "`c (pick (same x))` versus `e` there",
        ),
        // (What stands in a field of another type is a term like any other: there `coe` is read, and is shown as what it computes to.)
        (
            "data U (q : Path ℕ zero (suc zero)) (a : P zero) : Type 0 where\n  e : U q a\n  c : P (suc zero) → U q a\n  \
             sq : (i j : 𝕀) → U q a [ i = 0 ↦ # | j = 0 ↦ e ]\n",
            "c (coe 0 1 (k. P (q k)) a)",
            "`c (fcoe 0 1 (k. P (q k)) ",
        ),
    ] {
        let first = said(declared.replace('#', written));
        assert!(first.contains(shown), "{first}");
        let face = first[first.find(shown).expect("just seen") + 1..]
            .split('`')
            .next()
            .expect("the first face");
        assert_eq!(said(declared.replace('#', face)), first, "{face}");
    }
}

/// A refusal of the kernel's inside a task shows what a solved metavariable stands for, as every other message does. A `where` function is such a metavariable while its declaration
/// is elaborated: `cc`'s refusal read `P (?0 k) i` for `P (w k) i`, and antt reads `?0 k` as a blank. It now reads as with no `where` function.
#[test]
fn a_refusal_of_the_kernels_inside_a_task_shows_no_solved_metavariable() {
    let said = |argument: &str, below: &str| {
        let src = format!(
            "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata Two (A : Type 0) : Type 0 where\n  l r : Two A\n\n\
             data Tree : Type 0 where\n  leaf : ℕ → Tree\n  node : Tree → Tree → Tree\n\nsize : Tree → ℕ\nsize t = zero\n\n\
             ua : (e : Path (Type 0) (Two ℕ) (Two (Two ℕ))) (P : ℕ → Path (Two ℕ) l r) (k : ℕ) → Path (Two (Two ℕ)) l r\n\
             ua e P k = cc (e, P ({argument}))\n{below}"
        );
        antt_terms::with_large_stack(move |_| {
            let checked = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let refused = checked.decls.iter().find(|d| d.name == "ua").expect("ua");
            refused.errors[0].words().into_owned()
        })
    };
    let shown = "`P (suc k) i` has type `Two ℕ`";
    let plain = said("suc k", "");
    assert!(plain.contains(shown), "{plain}");
    let under_a_where = said("w k", "  where\n    w : ℕ → ℕ\n    w x = suc x\n");
    assert!(
        under_a_where.contains(shown) && !under_a_where.contains("?0"),
        "{under_a_where}"
    );
    // (Where the functions written out would be too large, no term is shown, and the refusal is still told: each of these functions calls the one before twice, at two
    // arguments, so the last one written out is a tree of 2⁴⁰ leaves.)
    let mut chain = String::from("  where\n    w0 : ℕ → Tree\n    w0 x = leaf x\n");
    for n in 1..=40 {
        let m = n - 1;
        chain += &format!(
            "    w{n} : ℕ → Tree\n    w{n} x = node (w{m} (suc x)) (w{m} (suc (suc x)))\n"
        );
    }
    let large = said("size (w40 k)", &chain);
    assert!(
        large.contains("the proof that is read off is not well typed") && !large.contains('?'),
        "{large}"
    );
}

/// In such a refusal an implicit argument of an admitted item is written as one, so that what is shown reads as text of the module.
#[test]
fn a_refusal_at_an_admitting_call_writes_an_implicit_argument_as_one() {
    let src = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\
         data Vec (A : Type 0) : ℕ → Type 0 where\n  nil : Vec A zero\n  cons : {n : ℕ} → A → Vec A n → Vec A (suc n)\n\
         data T : Type 0 where\n  d : Vec ℕ (suc zero) → T\n  sq : (i j : 𝕀) → T [ i = 0 ↦ d (cons zero nil) | j = 0 ↦ d (cons (suc zero) nil) ]\n";
    let said = antt_terms::with_large_stack(move |_| {
        let checked = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
        let refused = checked.decls.iter().find(|d| d.name == "T").expect("T");
        refused.errors[0].words().into_owned()
    });
    assert!(
        said.contains("`d (cons {n = 0} 0 nil)` versus `d (cons {n = 0} 1 nil)` there"),
        "{said}"
    );
}

/// So is an implicit field of the refused declaration's own constructor, of which no row tells yet.
#[test]
fn a_refusal_at_an_admitting_call_writes_an_implicit_field_of_the_declarations_own_constructor_as_one()
 {
    let src = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\
         data P : ℕ → Type 0 where\n  p : (n : ℕ) → P n\n\
         data U : Type 0 where\n  c : {n : ℕ} → P n → U\n  d : U\n  sq : (i j : 𝕀) → U [ i = 0 ↦ c {n = suc zero} (p (suc zero)) | j = 0 ↦ d ]\n";
    let said = antt_terms::with_large_stack(move |_| {
        let checked = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
        let refused = checked.decls.iter().find(|d| d.name == "U").expect("U");
        refused.errors[0].words().into_owned()
    });
    assert!(
        said.contains("`c {n = 1} (p 1)` versus `d` there"),
        "{said}"
    );
    // (the positions are counted from the constructor's first field, whatever parameters the type has)
    let src = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\
         data P : ℕ → Type 0 where\n  p : (n : ℕ) → P n\n\
         data U (A : Type 0) : Type 0 where\n  c : A → {n : ℕ} → P n → U A\n  d : U A\n  sq : (a : A) → (i j : 𝕀) → U A [ i = 0 ↦ c a {n = suc zero} (p (suc zero)) | j = 0 ↦ d ]\n";
    let said = antt_terms::with_large_stack(move |_| {
        let checked = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
        let refused = checked.decls.iter().find(|d| d.name == "U").expect("U");
        refused.errors[0].words().into_owned()
    });
    assert!(
        said.contains("`c a {n = 1} (p 1)` versus `d` there"),
        "{said}"
    );
}

/// What such a refusal shows is printed in full, and still as one writes it where the surface language reads no other spelling, so that each side reads back:
/// a path's λ, an element of an extension type, an `elim`, another type's path constructor, and a constructor that
/// shares its spelling with another type's and with a definition that is derived for its own. Each print is
/// pasted as an end of a path whose other end is the text that it came from, so it converts with that.
#[test]
fn a_refusal_at_an_admitting_call_shows_no_form_that_the_surface_language_does_not_read() {
    const PRE: &str = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\n\
         data S {ℓ} (A : Type ℓ) : Type ℓ where\n  b : A → S A\n  lp : (a : A) (i : 𝕀) → S A [ i = 0 ↦ b a | i = 1 ↦ b a ]\n\n\
         data A1 : Type 0 where\n  no_confusion : A1\n\ndata A2 : Type 0 where\n  no_confusion : A2\n\n";
    let said_of = |text: String| {
        antt_terms::with_large_stack(move |_| {
            let checked = crate::session::check_file(&text, antt_terms::StackBudget::UNLIMITED);
            let t = checked.decls.iter().find(|d| d.name == "T").expect("T");
            t.errors[0].words().into_owned()
        })
    };
    // the type of `e`'s field; what `sq` binds; the type of `k`, if it binds one; the field as it is written; the field as it is shown
    let rows = [
        (
            "Path ℕ zero zero",
            "(i j : 𝕀)",
            None,
            "(λ l. zero)",
            "(λ l. 0)",
        ),
        (
            "(l : 𝕀) → ℕ [ l = 0 ↦ zero ]",
            "(i j : 𝕀)",
            None,
            "(λ l. zero)",
            "(λ l. 0)",
        ),
        (
            "ℕ",
            "(k : ℕ) → (i j : 𝕀)",
            Some("ℕ"),
            "(elim k as (λ _. ℕ) [ zero ↦ zero | suc m ↦ m ])",
            "(elim k as (λ x. ℕ) [ zero ↦ 0 | suc m ↦ m ])",
        ),
        ("S ℕ", "(i j k : 𝕀)", Some("𝕀"), "(lp zero k)", "(lp 0 k)"),
        ("A1", "(i j : 𝕀)", None, "no_confusion", "A1.no_confusion"),
    ];
    for (field, binders, k, written, shown) in rows {
        let data = format!("{PRE}data T : Type 0 where\n  e : ({field}) → T\n  f : T\n");
        let said = said_of(format!(
            "{data}  sq : {binders} → T [ i = 0 ↦ e {written} | j = 0 ↦ f ]\n"
        ));
        let sides = format!("`e {shown}` versus `f` there");
        assert!(said.contains(&sides), "{said}");
        let (bound, named) = match k {
            Some(k) => (format!("(k : {k}) → "), " k"),
            None => (String::new(), ""),
        };
        let back = format!(
            "{data}\nback : {bound}Path T (e {shown}) (e {written})\nback{named} = λ _. e {written}\n"
        );
        // (a text that does not parse has no declarations, so the paste itself is looked for)
        let pasted: Vec<(String, bool)> = antt_terms::with_large_stack(move |_| {
            let checked = crate::session::check_file(&back, antt_terms::StackBudget::UNLIMITED);
            (checked.decls.iter())
                .map(|d| (d.name.clone(), d.status == crate::session::Status::Admitted))
                .collect()
        });
        assert!(
            pasted.contains(&("back".to_string(), true)),
            "{shown}: {pasted:?}"
        );
        assert!(
            pasted.iter().all(|(_, admitted)| *admitted),
            "{shown}: {pasted:?}"
        );
    }
    // (so too in a long refusal that is cut)
    let mut list = "nl".to_string();
    for _ in 0..60 {
        list = format!(
            "c (λ l. zero) (lp zero k) (elim a as (λ _. ℕ) [ zero ↦ zero | suc m ↦ m ]) ({list})"
        );
    }
    let said = said_of(format!(
        "{PRE}data L : Type 0 where\n  nl : L\n  c : Path ℕ zero zero → S ℕ → ℕ → L → L\n\n\
         data T : Type 0 where\n  e : L → T\n  f : T\n  sq : (a : ℕ) (i j k : 𝕀) → T [ i = 0 ↦ e ({list}) | j = 0 ↦ f ]\n"
    ));
    assert!(said.contains("…[cut"), "{said}");
    for unread in ["⟨", "lp {", "elim ℕ"] {
        assert!(!said.contains(unread), "{unread}: {said}");
    }
}

/// Inside a `mod _` block such a refusal writes whatever takes the block's variables as the text there does, without them: an item of
/// the block, what antt derives for a data type of the block, and the refused declaration's own path constructor.
#[test]
fn a_refusal_at_an_admitting_call_leaves_out_the_variables_of_the_blocks_around_the_declaration() {
    let said = |text: &str| {
        let src = format!(
            "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nmod _ (x : ℕ) where\n{text}"
        );
        antt_terms::with_large_stack(move |_| {
            let checked = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let refused = checked.decls.iter().find(|d| d.name == "T").expect("T");
            refused.errors[0].words().into_owned()
        })
    };
    let item = said(
        "  f : ℕ → ℕ\n  f n = n\n\
         \x20 data T : Type 0 where\n    e : ℕ → T\n    sq : (i j : 𝕀) → T [ i = 0 ↦ e (f zero) | j = 0 ↦ e (f x) ]\n",
    );
    assert!(item.contains("`e (f 0)` versus `e (f x)` there"), "{item}");
    let derived = said(
        "  data U : Type 0 where\n    u0 : U\n    u1 : U → U\n\
         \x20 data T : Type 1 where\n    d : Type 0 → T\n    sq : (i j : 𝕀) → T [ i = 0 ↦ d (U.Below (λ _. ℕ) u0) | j = 0 ↦ d (U.Below (λ _. ℕ) (u1 u0)) ]\n",
    );
    assert!(derived.contains("`d (U.Below {0} (λ"), "{derived}");
    let own = said(
        "  data T : Type 0 where\n    d : ℕ → T\n    p : (i : 𝕀) → T [ i = 0 ↦ d zero | i = 1 ↦ d zero ]\n    sq : (i j k : 𝕀) → T [ i = 0 ↦ p k | j = 0 ↦ d (suc zero) ]\n",
    );
    assert!(own.contains("`p k` versus `d 1` there"), "{own}");
    // (nor its own parameters, which a constructor is written without in its own declaration)
    let with_a_parameter = said(
        "  data T (A : Type 0) : Type 0 where\n    d : A → T A\n    p : (a : A) → (i : 𝕀) → T A [ i = 0 ↦ d a | i = 1 ↦ d a ]\n    sq : (a b : A) → (i j k : 𝕀) → T A [ i = 0 ↦ p a k | j = 0 ↦ d b ]\n",
    );
    assert!(
        with_a_parameter.contains("`p a k` versus `d b` there"),
        "{with_a_parameter}"
    );
}

/// The net under the rules by which a print leaves something out: two sides of one message that read alike are
/// given again with nothing left out. By the rules no two such sides differ, so a telescope that lies stands in here for a hole in
/// them: it calls `f`'s first position implicit, and says that the second determines it.
#[test]
fn two_sides_that_read_alike_are_given_again_with_nothing_left_out() {
    antt_terms::with_large_stack(|_| {
        use antt_terms::syntax::{Ix, Tm};
        use antt_text::copy::{Copier, Position, Referent};
        let stack = antt_terms::StackBudget::UNLIMITED;
        let mut session = crate::session::kernel::core_session(stack);
        (session.load(
            "data N : Type 0 where\n  z : N\n\nf : N → N → N\nf = λ n x. x\n\ng {α} : Type α → Type α\ng = λ A. A\n",
        ))
        .expect("three items");
        let [
            antt_text::Item::Data(data),
            antt_text::Item::Def(f),
            antt_text::Item::Def(g),
        ] = *session.items()
        else {
            panic!("a data type and two definitions")
        };
        let ts = session.globals().terms();
        let telescope: std::sync::Arc<[Position]> = [
            Position::Implicit {
                name: "n".into(),
                told_by: antt_text::copy::Told::BY_NONE.and_by(1),
            },
            Position::Explicit,
        ]
        .into();
        let copier = Copier::of(session.globals(), stack).knowing_implicits(Box::new(
            move |item| match item {
                Referent::Def(d) if d == f => Some(telescope.clone()),
                _ => None,
            },
        ));
        // over the scope a b x: `f {n = a} x` and `f {n = b} x`
        let scope = ["a", "b", "x"].map(|n| ts.name(n));
        let call = |n: u32| {
            let head = ts.add(Tm::Def(f, ts.level_args(&[])));
            let first = ts.add(Tm::App(head, ts.add(Tm::Var(Ix(n)))));
            let t = ts.add(Tm::App(first, ts.add(Tm::Var(Ix(0)))));
            Part::Term(copier.term_of_a_context(&scope, &[true; 3], &[], t).into())
        };
        let alike = |one: &Part, other: &Part| one.print().into_text() == other.print().into_text();
        let told = |mut one: Part, mut other: Part| {
            Part::tell_apart(&mut one, &mut other, alike);
            [one.print().into_text(), other.print().into_text()]
        };
        assert_eq!(
            [call(2), call(1)].map(|p| p.print().into_text()),
            ["f x", "f x"]
        );
        assert_eq!(told(call(2), call(1)), ["f {n = a} x", "f {n = b} x"]);
        // (two that read alike with nothing left out too stay short)
        assert_eq!(told(call(2), call(2)), ["f x", "f x"]);
        // "nothing left out" brings the level arguments back as well
        let zero = ts.level_args(&[ts.level(antt_terms::level::Level::constant(0))]);
        let sort = antt_terms::syntax::SortRef { data, sort: 0 };
        let n = ts.add(Tm::DataTy(sort, ts.level_args(&[])));
        let t = ts.add(Tm::App(ts.add(Tm::Def(g, zero)), n));
        let short = Part::Term(copier.term_of_a_context(&scope, &[true; 3], &[], t).into());
        assert_eq!(short.print().into_text(), "g N");
        assert_eq!(
            short.with_every_implicit_written().print().into_text(),
            "g {0} N"
        );
    });
}

/// A variable to which the caller gives a telescope is a function that is being defined (`copy::Variables::telescope`). An argument at an implicit position of it is
/// written in braces, as the text writes it. A binder of the term's own has no telescope, whatever the caller's list says of its level. A copier that knows no implicit
/// positions writes every argument in an explicit place. The terms are built by hand, and nothing checks them.
#[test]
fn a_call_of_a_variable_with_a_telescope_shows_its_implicit_arguments_in_braces() {
    antt_terms::with_large_stack(|_| {
        use antt_terms::syntax::{Ix, Tm, TmId};
        use antt_text::copy::{ByLevel, Copier, Position};
        let stack = antt_terms::StackBudget::UNLIMITED;
        let session = antt_text::Session::on_stack(stack);
        let ts = session.globals().terms();
        let telescope: std::sync::Arc<[Position]> = [
            Position::Explicit,
            Position::Implicit {
                name: "n".into(),
                told_by: Default::default(),
            },
            Position::Explicit,
        ]
        .into();
        // (of the variable at level 1)
        let telescopes = [None, Some(telescope)];
        let known = ByLevel {
            telescopes: &telescopes,
            ..ByLevel::default()
        };
        let plain = Copier::of(session.globals(), stack);
        let knowing = Copier::of(session.globals(), stack).knowing_implicits(Box::new(|_| None));
        let text = |copier: &Copier<'_>, scope: &[&str], t: TmId| {
            let scope: Vec<_> = scope.iter().map(|n| ts.name(n)).collect();
            let term = copier.term_of_a_context_leaving_out(&scope, known, t);
            Part::Term(term.into()).print().into_text()
        };
        let var = |i: u32| ts.add(Tm::Var(Ix(i)));
        let applied =
            |head: TmId, args: &[TmId]| (args.iter()).fold(head, |f, u| ts.add(Tm::App(f, *u)));
        let (a, f) = (var(1), var(0));
        let af = ["a", "f"];
        assert_eq!(text(&knowing, &af, applied(f, &[a, a, a])), "f a {n = a} a");
        assert_eq!(text(&knowing, &af, applied(f, &[a, a])), "f a {n = a}");
        assert_eq!(text(&knowing, &af, applied(a, &[a, a, a])), "a a a a");
        assert_eq!(text(&plain, &af, applied(f, &[a, a, a])), "f a a a");
        let under = |x: &str, body: TmId| ts.add(Tm::Lam(ts.name(x), body));
        let y = var(0);
        assert_eq!(
            text(&knowing, &af, under("y", applied(var(1), &[y, y, y]))),
            "λ y. f y {n = y} y"
        );
        // (over `a` alone, `g` stands at level 1)
        assert_eq!(
            text(&knowing, &["a"], under("g", applied(var(0), &[a, a, a]))),
            "λ g. g a a a"
        );
        // (a term over the first variables of a longer scope: what is known of those goes with it)
        let afb = ["a", "f", "b"].map(|n| ts.name(n));
        let earlier = knowing.term_of_an_earlier_line(&afb, 2, known, applied(f, &[a, a, a]));
        assert_eq!(
            Part::Term(earlier.into()).print().into_text(),
            "f a {n = a} a"
        );
    });
}

/// Where a scope's hints are the names of a text's own binders, the text has no name for a variable that a nearer binder of its spelling hides
/// (`Copier::whose_hints_are_the_names_of_a_texts_binders`). An implicit argument that would write it is left out, in a full print too. One that only holds such an
/// argument is written. So it is whether or not the next argument tells the implicit one, and with a cap on the copy or none. The terms are built by hand, and nothing checks them.
#[test]
fn an_implicit_argument_that_would_write_what_the_text_hides_is_left_out() {
    antt_terms::with_large_stack(|_| {
        use antt_terms::syntax::{Ix, Tm, TmId};
        use antt_text::copy::{Copier, Position, Referent, ShownArg, ShownCall};
        let stack = antt_terms::StackBudget::UNLIMITED;
        let mut session = crate::session::kernel::core_session(stack);
        (session.load("data N : Type 0 where\n  z : N\n\nf : N → N → N\nf = λ n x. x\n"))
            .expect("two items");
        let [antt_text::Item::Data(data), antt_text::Item::Def(f)] = *session.items() else {
            panic!("a data type and a definition")
        };
        let ts = session.globals().terms();
        let copier_with = |later: usize, cap: Option<usize>| {
            let telescope: std::sync::Arc<[Position]> = [
                Position::Implicit {
                    name: "n".into(),
                    told_by: antt_text::copy::Told::BY_NONE.and_by(later),
                },
                Position::Explicit,
            ]
            .into();
            let copier =
                Copier::of(session.globals(), stack).knowing_implicits(Box::new(move |item| {
                    match item {
                        Referent::Def(d) if d == f => Some(telescope.clone()),
                        _ => None,
                    }
                }));
            match cap {
                Some(bytes) => copier.with_output_cap(bytes),
                None => copier,
            }
        };
        let copier = || copier_with(0, None);
        let in_full = |term: antt_text::show::Term| {
            let part = Part::Term(term.into()).with_every_implicit_written();
            part.print().into_text()
        };
        let var = |i: u32| ts.add(Tm::Var(Ix(i)));
        let call = |n: TmId, x: TmId| {
            let head = ts.add(Tm::Def(f, ts.level_args(&[])));
            ts.add(Tm::App(ts.add(Tm::App(head, n)), x))
        };
        // a parameter `n`, a parameter `x`, a field `n`
        let scope = ["n", "x", "n"].map(|n| ts.name(n));
        let [outer, x, inner] = [2, 1, 0].map(var);
        for (later, cap) in [(0, None), (0, Some(400)), (1, None), (1, Some(400))] {
            let of_a_text = |t| {
                let copier = copier_with(later, cap);
                in_full((copier.whose_hints_are_the_names_of_a_texts_binders()).term(&scope, t))
            };
            assert_eq!(of_a_text(call(outer, x)), "f x");
            assert_eq!(of_a_text(call(inner, x)), "f {n = n} x");
            assert_eq!(of_a_text(call(inner, outer)), "f {n = n} n'");
            assert_eq!(of_a_text(call(call(outer, x), x)), "f {n = f x} x");
            // (a call tells what a variable of such a scope does not: the type of the argument that it is)
            assert_eq!(of_a_text(call(outer, call(inner, x))), "f (f {n = n} x)");
            assert_eq!(of_a_text(call(outer, call(outer, x))), "f (f x)");
            assert_eq!(of_a_text(call(inner, call(outer, x))), "f {n = n} (f x)");
        }
        // (so too in a call that is shown for a stuck eliminator)
        let sort = antt_terms::syntax::SortRef { data, sort: 0 };
        let stuck = ts.add(Tm::App(ts.add(Tm::Elim(sort, ts.level_args(&[]))), x));
        let shown_for_it = |n: TmId| {
            let args = move || [n, x].map(|arg| Some(ShownArg::new(arg, 0, Vec::new())));
            let copier = copier().showing_calls(Box::new(move |t, _| {
                (t == stuck).then(|| ShownCall::new(f, Vec::new(), args().into(), 1))
            }));
            let term = (copier.whose_hints_are_the_names_of_a_texts_binders()).term(&scope, stuck);
            // (as a message spells it: antt's own print of a part shows no such call)
            crate::message::antt_syntax::term(&term.with_every_implicit_written())
        };
        assert_eq!(shown_for_it(outer), "f x");
        assert_eq!(shown_for_it(inner), "f {n = n} x");
        // (of binders that nobody wrote the outer one keeps the name, and nothing is known to be hidden)
        assert_eq!(
            in_full(copier().term(&scope, call(outer, x))),
            "f {n = n} x"
        );
        assert_eq!(
            in_full(copier().term(&scope, call(inner, x))),
            "f {n = n'} x"
        );
        // (a binder of the term's own is never hidden so, whatever a caller says of its level)
        struct NothingCanBeWritten;
        impl antt_text::copy::Variables for NothingCanBeWritten {
            fn written(&self, _: usize, _: &str) -> bool {
                false
            }
            fn cannot_be_written(&self, _: usize) -> bool {
                true
            }
        }
        let mut taken = antt_text::print::Names::default();
        taken.push("x".into());
        let mut under = |t| {
            let copier = copier().whose_hints_are_the_names_of_a_texts_binders();
            in_full(copier.term_under(&mut taken, 0, &[], &NothingCanBeWritten, t))
        };
        assert_eq!(under(call(var(0), var(0))), "f x");
        let bound = ts.add(Tm::Lam(ts.name("y"), call(var(0), var(1))));
        assert_eq!(under(bound), "λ y. f {n = y} x");
        // (and where the names are not a text's own, a variable that cannot be written now may get a name: it is shown)
        let shown = copier().term_under(
            &mut taken,
            0,
            &[],
            &NothingCanBeWritten,
            call(var(0), var(0)),
        );
        assert_eq!(in_full(shown), "f {n = x} x");
    });
}

/// A system that does not start a run of terms stands in parentheses: bare, the surface language would read it as
/// a boundary of what stands before it. And a subtype is printed as one writes it only where its system's faces
/// cover its cofibration. No elaboration gives `f` of a system, and with nothing assumed none gives a subtype at another cofibration: the terms are built
/// by hand, and nothing checks them.
#[test]
fn a_system_that_is_an_argument_stands_in_parentheses() {
    antt_terms::with_large_stack(|_| {
        use antt_terms::syntax::{Ix, Tm};
        let stack = antt_terms::StackBudget::UNLIMITED;
        let mut session = crate::session::kernel::core_session(stack);
        (session.load("data N : Type 0 where\n  z : N\n\nf : N → N\nf = λ x. x\n"))
            .expect("two items");
        let [antt_text::Item::Data(data), antt_text::Item::Def(f)] = *session.items() else {
            panic!("a data type and a definition")
        };
        let ts = session.globals().terms();
        let copier = antt_text::copy::Copier::of(session.globals(), stack);
        let scope = ["i", "x"].map(|n| ts.name(n));
        let shown = |t| Part::Term(copier.term_of_a_context(&scope, &[true; 2], &[], t).into());
        let [i, x] = [1, 0].map(|n| ts.add(Tm::Var(Ix(n))));
        let at = |end| ts.add(Tm::CofEq(i, ts.add(end)));
        let system = ts.add(Tm::Sys(ts.args(&[at(Tm::I0), x])));
        let head = ts.add(Tm::Def(f, ts.level_args(&[])));
        let applied = shown(ts.add(Tm::App(head, system)));
        assert_eq!(applied.print().into_text(), "f ([ i = 0 ↦ x ])");
        let sort = antt_terms::syntax::SortRef { data, sort: 0 };
        let n = ts.add(Tm::DataTy(sort, ts.level_args(&[])));
        let subtype = |phi| shown(ts.add(Tm::SubTy(n, phi, system)));
        assert_eq!(subtype(at(Tm::I0)).print().into_text(), "N [ i = 0 ↦ x ]");
        // (in full too: the surface language reads no other spelling of it, and the faces say the cofibration again)
        assert_eq!(
            subtype(at(Tm::I0))
                .with_every_implicit_written()
                .print()
                .into_text(),
            "N [ i = 0 ↦ x ]"
        );
        assert_eq!(
            subtype(at(Tm::I1)).print().into_text(),
            "Sub N [i = 1 ↦ [ i = 0 ↦ x ]]"
        );
        // (a face that is wider than the cofibration is cut down to it; one that does not cover it cannot be written)
        let other = ts.add(Tm::CofEq(x, ts.add(Tm::I0)));
        assert_eq!(
            subtype(ts.add(Tm::CofAnd(at(Tm::I0), other)))
                .print()
                .into_text(),
            "N [ i = 0 ∧ x = 0 ↦ x ]"
        );
        // (two such in one term; and the core text keeps the faces as they are)
        let narrower = ts.add(Tm::SubTy(n, ts.add(Tm::CofAnd(at(Tm::I0), other)), system));
        let inner = ts.add(Tm::SubTy(
            narrower,
            ts.add(Tm::CofAnd(other, at(Tm::I0))),
            system,
        ));
        let Part::Term(both) = shown(inner) else {
            unreachable!("a term is shown")
        };
        assert_eq!(
            Part::Term(both.clone()).print().into_text(),
            "(N [ i = 0 ∧ x = 0 ↦ x ]) [ x = 0 ∧ i = 0 ↦ x ]"
        );
        assert_eq!(
            antt_text::show::layout(&both, None, None),
            "Sub (Sub N [i = 0 ∧ x = 0 ↦ [i = 0 ↦ x]]) [x = 0 ∧ i = 0 ↦ [i = 0 ↦ x]]"
        );
        assert_eq!(
            subtype(ts.add(Tm::CofOr(at(Tm::I0), other)))
                .print()
                .into_text(),
            "Sub N [i = 0 ∨ x = 0 ↦ [ i = 0 ↦ x ]]"
        );
    });
}

/// A subtype is printed as one writes it where its faces mean its cofibration, however the two are spelled.
/// antt keeps the system as the clauses of the cofibration's normal form: a face that can never hold is dropped, an equation is turned, a
/// conjunction is spread over a disjunction. `A [ ]` has no face, and the kernel's `⊥`, printed `0 = 1`, for its cofibration. Each print converts with the
/// type as written: a function from the one is taken as a function from the other.
#[test]
fn a_subtype_is_printed_as_one_writes_it_where_its_faces_mean_its_cofibration() {
    // the type of `s` as it is written; as the goal's context shows it
    let rows = [
        ("ℕ [ ]", "ℕ [ ]"),
        ("ℕ [ 1 = 0 ↦ a ]", "ℕ [ ]"),
        ("ℕ [ i = 0 ∧ 1 = 0 ↦ a ]", "ℕ [ ]"),
        ("ℕ [ i = 0 ∧ i = 1 ↦ a ]", "ℕ [ ]"),
        ("ℕ [ i = 0 ↦ a | 1 = 0 ↦ suc a ]", "ℕ [ i = 0 ↦ a ]"),
        (
            "ℕ [ 0 = 1 ↦ a | i = 0 ↦ a | i = 1 ↦ a ]",
            "ℕ [ i = 0 ↦ a | i = 1 ↦ a ]",
        ),
        (
            "ℕ [ i = 0 ↦ a | 0 = 1 ∨ i = 1 ↦ a ]",
            "ℕ [ i = 0 ↦ a | i = 1 ↦ a ]",
        ),
        ("ℕ [ j = i ↦ a ]", "ℕ [ i = j ↦ a ]"),
        ("ℕ [ i = 0 ↦ a | i = 0 ↦ a ]", "ℕ [ i = 0 ↦ a ]"),
        ("ℕ [ i = 0 ↦ a | i = 0 ∧ j = 0 ↦ a ]", "ℕ [ i = 0 ↦ a ]"),
        ("ℕ [ i = 0 ∧ 1 = 1 ↦ a ]", "ℕ [ i = 0 ↦ a ]"),
        ("ℕ [ φ ∧ φ ↦ a ]", "ℕ [ φ ↦ a ]"),
        (
            "ℕ [ i = 0 ∧ (j = 0 ∨ k = 0) ↦ a ]",
            "ℕ [ i = 0 ∧ j = 0 ↦ a | i = 0 ∧ k = 0 ↦ a ]",
        ),
    ];
    let holds_under = |given: &str, dims: &str, written: &str, shown: &str| {
        let text = format!(
            "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\n\
             t : ({dims} : 𝕀) (φ : 𝔽) (a : ℕ) → {given}({written}) → ℕ\nt {dims} φ a s = ?\n\n\
             back : ({dims} : 𝕀) (φ : 𝔽) (a : ℕ) → {given}({written} → ℕ) → ({shown} → ℕ)\nback {dims} φ a f = f\n"
        );
        let (line, back) = antt_terms::with_large_stack(move |stack| {
            let options = crate::session::CheckOptions {
                allow_holes: true,
                ..crate::session::CheckOptions::on(stack)
            };
            let c = crate::session::check_file_with(&text, options);
            let of = |name: &str| c.decls.iter().find(|d| d.name == name).expect("declared");
            // (the type as the record has it: in the goal's text a wide one is filled over lines)
            let line = (of("t").goals[0].context.iter())
                .find(|e| e.name == "s")
                .and_then(|e| Some(e.ty.as_ref()?.glued.clone()));
            (line, of("back").status)
        });
        assert_eq!(line.as_deref(), Some(shown), "{written}");
        assert_eq!(back, crate::session::Status::Admitted, "{written}");
    };
    let holds = |dims: &str, written: &str, shown: &str| holds_under("", dims, written, shown);
    for (written, shown) in rows {
        holds("i j k", written, shown);
    }
    // (where `φ` is assumed the faces no longer name it)
    for (written, shown) in [
        ("ℕ [ φ ∧ i = 0 ↦ a ]", "ℕ [ i = 0 ↦ a ]"),
        (
            "ℕ [ φ ∧ (i = 0 ∨ j = 1) ↦ a ]",
            "ℕ [ i = 0 ↦ a | j = 1 ↦ a ]",
        ),
    ] {
        holds_under("[ φ ] → ", "i j k", written, shown);
    }
    // (many faces cost little: what bounds the comparison is the clauses of a normal form)
    let dims: Vec<String> = (0..=40).map(|n| format!("x{n}")).collect();
    let faces = |turned: bool| {
        let face = |n: usize| match turned {
            true => format!("x{} = x{n} ↦ a", n + 1),
            false => format!("x{n} = x{} ↦ a", n + 1),
        };
        let faces: Vec<String> = (0..40).map(face).collect();
        format!("ℕ [ {} ]", faces.join(" | "))
    };
    holds(&dims.join(" "), &faces(false), &faces(false));
    holds(&dims.join(" "), &faces(true), &faces(false));
}

/// A composition's type is left out, as one writes it. Where nothing is left out, the type stands in a `let`,
/// and not where the kernel's syntax has it, which antt does not read. As an argument the `let` stands in parentheses.
#[test]
fn a_composition_with_nothing_left_out_has_its_type_in_a_let() {
    antt_terms::with_large_stack(|_| {
        use antt_terms::syntax::{Ix, Tm};
        let stack = antt_terms::StackBudget::UNLIMITED;
        let mut session = crate::session::kernel::core_session(stack);
        (session.load("data N : Type 0 where\n  z : N\n\nf : N → N\nf = λ x. x\n"))
            .expect("two items");
        let [antt_text::Item::Data(data), antt_text::Item::Def(f)] = *session.items() else {
            panic!("a data type and a definition")
        };
        let ts = session.globals().terms();
        let copier = antt_text::copy::Copier::of(session.globals(), stack);
        let scope = ["i", "x"].map(|n| ts.name(n));
        let shown = |t| Part::Term(copier.term_of_a_context(&scope, &[true; 2], &[], t).into());
        let [i, x] = [1, 0].map(|n| ts.add(Tm::Var(Ix(n))));
        let sort = antt_terms::syntax::SortRef { data, sort: 0 };
        let n = ts.add(Tm::DataTy(sort, ts.level_args(&[])));
        // (under the tube's binder `x` is one further out)
        let tube = ts.add(Tm::Bind(ts.name("j"), ts.add(Tm::Var(Ix(1)))));
        let face = ts.add(Tm::CofEq(i, ts.add(Tm::I0)));
        let [zero, one] = [Tm::I0, Tm::I1].map(|end| ts.add(end));
        let composition = ts.add(Tm::HCom(ts.args(&[zero, one, n, x, face, tube])));
        assert_eq!(
            shown(composition).print().into_text(),
            "hcom 0 1 x [ i = 0 ↦ j. x ]"
        );
        assert_eq!(
            shown(composition)
                .with_every_implicit_written()
                .print()
                .into_text(),
            "let x' : N = hcom 0 1 x [ i = 0 ↦ j. x ] in x'"
        );
        let head = ts.add(Tm::Def(f, ts.level_args(&[])));
        let applied = shown(ts.add(Tm::App(head, composition)));
        assert_eq!(
            applied.print().into_text(),
            "f (hcom 0 1 x [ i = 0 ↦ j. x ])"
        );
        assert_eq!(
            applied.with_every_implicit_written().print().into_text(),
            "f (let x' : N = hcom 0 1 x [ i = 0 ↦ j. x ] in x')"
        );
    });
}

/// Each kind of limit, met inside a kernel task, as [`crate::elab::ElabError::words`] gives it: the road by which antt's
/// own front ends, and a program that links antt-elab, show such a refusal. (The task puts its own steps, none here,
/// in place of the 7.)
#[test]
fn a_limit_met_in_a_task_comes_whole_out_of_an_errors_words() {
    use crate::message::RunLimit;
    use antt_terms::store::{Limits, Resource, ResourceLimitExceeded, TOIL_PER_STEP};
    use antt_terms::syntax::{ArenaFull, ArenaTable};
    let g = antt_terms::Globals::with_limits(Limits::on(antt_terms::StackBudget::UNLIMITED));
    let full = ArenaFull::Table {
        table: ArenaTable::Nodes,
        entries: 8,
    };
    let error = |resource, bytes, limit| {
        let met = ResourceLimitExceeded {
            resource,
            bytes,
            limit,
            steps: 7,
        };
        let refused = g
            .in_task(|_, _| -> () { std::panic::resume_unwind(Box::new(met)) })
            .expect_err("the task met a limit");
        let refused = antt_text::refusal::Refusal::of_words(refused);
        let at = crate::span::Span::new(0, 0);
        crate::elab::error::ElabError::of_kernel(&refused, at)
    };
    let said = |resource, bytes, limit| error(resource, bytes, limit).words().into_owned();
    // The words call the step limit and the memory limit by their names. Which of them they speak of raising is data, and the
    // `antt` command's flag is said apart.
    for (resource, raising, flags) in [
        (
            Resource::Steps,
            &[RunLimit::Steps][..],
            "; `--step-limit N` sets the step limit",
        ),
        (
            Resource::Toil,
            &[RunLimit::Steps],
            "; `--step-limit N` sets the step limit",
        ),
        (
            Resource::StoreBytes,
            &[RunLimit::Memory],
            "; `--memory-limit SIZE` sets the memory limit",
        ),
        (Resource::Stack, &[], ""),
        (Resource::Rows, &[], ""),
        (Resource::Memory, &[], ""),
    ] {
        let e = error(resource, 0, 1 << 20);
        let placed = e.words_placing(&|_| String::new());
        assert!(
            !e.words().contains("--") && !placed.contains("--"),
            "{resource:?}: {}",
            e.words()
        );
        assert_eq!(
            e.message.raising().collect::<Vec<_>>(),
            raising,
            "{resource:?}"
        );
        assert_eq!(
            crate::message::antt_syntax::the_commands_flags(&e.message),
            flags,
            "{resource:?}"
        );
    }
    assert_eq!(
        said(Resource::StoreBytes, 0, 300 << 20),
        "the task's values outgrew the memory limit (300MiB per task; the default is 8GiB): if the computation is genuinely this large, raise the limit; usually it unfolds much further than was meant"
    );
    assert_eq!(
        said(Resource::Stack, 0, 1 << 30),
        "deep recursion: checking this needs more than the 1024 MiB of stack the checker runs with — the terms or values involved are nested deeper than it can follow (a limit of this build of the checker, not a judgment about the input; inputs close to it may pass on one build and not another)"
    );
    assert_eq!(
        said(Resource::Steps, 0, 500),
        "stopped at the step limit (500 steps a task, where the default is 50000000): it had taken only 0 steps, and one operation alone was charged more than the 500 left. A higher limit helps only if it covers that charge; some charges pass every limit (antt's docs/slow-checks.md, \"One charge too large\")"
    );
    assert_eq!(
        said(Resource::Toil, 0, TOIL_PER_STEP * 500),
        "stopped after copying or re-reading 16000 parts of very large terms (the arguments and projections on one head, the dimensions or faces of one extension type, the definitions of one chain in which each unfolds to the next, the fields or parameters of one record or data type, the levels of one reference), work that steps do not count (an evaluation that never ends also stops here, and a larger limit will not help it). 32 are allowed for each step of the step limit (500 steps a task, where the default is 50000000)"
    );
    assert_eq!(
        said(Resource::Rows, 5 << 20, 1000),
        "checking this built more values than the checker can address (one of its value tables would pass 1000 rows — 5 MiB of values, after 0 steps): no memory budget admits a computation this large; it has to compute less"
    );
    assert_eq!(
        said(Resource::Ids, 0, 4294967295),
        "checking this made more things than the checker can tell apart (one of its lists would pass 4294967295 entries): no memory budget admits a computation this large; it has to compute less"
    );
    assert_eq!(
        said(Resource::TermArena(full), 0, 1 << 16),
        "the session's term arena is full: its table of term nodes has no room for more in the 8 entries reserved for it, so what was being elaborated or checked is refused — re-run with the `antt` command's `--arena-nodes N` set well above this session's N, 65536: the command sizes every table of the arena from N (N reserves address space, not memory). A library caller: a larger `ArenaCapacity` in `Limits::arena`, by `with_nodes(N)` or by the field that sizes this table"
    );
    assert_eq!(
        said(Resource::TermArena(ArenaFull::Commit), 0, 0),
        "the operating system would not commit more memory to the session's term arena (the system's commit limit under strict overcommit accounting, or a memory limit on the process), so what was being elaborated or checked is refused — free memory on the machine or raise the limit, then re-run"
    );
    assert_eq!(
        said(Resource::TermArena(ArenaFull::IdSpace), 0, 4294967295),
        "this session has built as many terms as the checker can address (4294967295 entries in one of its term tables), so what was being elaborated or checked is refused — split the library (its dependencies load into the same session) rather than retry"
    );
    assert_eq!(
        said(Resource::TermArena(ArenaFull::ScratchIds), 0, 1 << 31),
        "this run has built and dropped as many temporary terms as the checker can number (2147483648 in one session; a number is never used twice, and threads that work at once lose some), so this is refused, and so is whatever it elaborates or checks next — split the library (its dependencies load into the same session); a session that is kept for long (by a Rust caller) has to be started again"
    );
    assert_eq!(
        said(Resource::Memory, 3 << 20, 0),
        "the process could not allocate more memory (one of the checker's tables had grown to 3 MiB when its growth was refused): the process's address-space or memory limit is reached — raise that limit (ulimit -v, the container's memory cap); if none is set, the computation is too large for this machine"
    );
}

/// An error that blames antt should be of the kind `Internal`, and a note that does should begin `internal:`, so that a gate can go by
/// the kind and the mark and need not read words. So whoever words one goes through `ElabError::internal` or `report::internal_note`.
/// These are the lines of this crate's sources, the folders of tests apart, that hold "internal
/// error", "bug in antt" or "compiler defect", counted by file. Most are older errors that set the kind themselves, lines for
/// standard error, panics' words and comments. Two sorts travel as the reason why an import line failed. What an
/// importer is told of a module that a bug stopped (`session/checks.rs`, `not_importable`; worded in `message.rs`, `WhyNot::finding`) ends in an error whose kind is set where
/// the stop is carried over (`for_want_of_an_import`). So does what a lower step's module is told of an import that a bug left without a
/// checked file (`session/checking.rs`, `held_up`). Of the two "was neither loaded nor refused" in `session/entry.rs`, the one
/// for a module that a plug-in fills has its kind set where the reason becomes a refusal; the one for a host's own import lines
/// is an assertion's.
/// (Neither is said any more of a name `Prim.Native.X` that no extension ships: that is no bug of antt's.) `matter/internal.rs` has the words of the findings whose home is the kind
/// `Internal`, so that their errors are of that kind by the way they are made; `matter/tests.rs` pins those words.
/// A LINE MORE OR FEWER fails this test:
/// word a new one through a constructor, and set the count here.
#[test]
fn what_blames_antt_is_worded_in_known_places() {
    fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a source folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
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
    let blames = |line: &&str| {
        ["internal error", "bug in antt", "compiler defect"]
            .iter()
            .any(|words| line.contains(words))
    };
    let found: Vec<(String, usize)> = (files.iter())
        .filter_map(|f| {
            let text = std::fs::read_to_string(f).expect("a source file");
            let n = text.lines().filter(blames).count();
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
        ("artifact.rs", 3),
        ("build.rs", 1),
        ("directory.rs", 5),
        ("elab/error.rs", 2),
        ("elab/hand.rs", 3),
        ("elab/mod.rs", 11),
        ("elab/shows/mod.rs", 1),
        ("elab/shows/told/tactics.rs", 1),
        ("elab/surface.rs", 1),
        ("evacuate.rs", 4),
        ("incr/mod.rs", 1),
        ("incr/reuse.rs", 4),
        ("matter/internal.rs", 6),
        ("matter/tests.rs", 5),
        ("message.rs", 1),
        ("report.rs", 1),
        ("scope/decls.rs", 1),
        ("scope/layers.rs", 4),
        ("scope/open.rs", 1),
        ("scope/tables.rs", 1),
        ("session/admit.rs", 3),
        ("session/checked.rs", 1),
        ("session/checking.rs", 2),
        ("session/checks.rs", 1),
        ("session/entry.rs", 4),
        ("session/groups.rs", 4),
        ("session/recorded.rs", 10),
        ("session/refining.rs", 3),
        ("session/reports.rs", 4),
        ("session/texts.rs", 2),
        ("session/walks.rs", 1),
        ("session/words/shown.rs", 5),
        ("session/words/unfolding_help.rs", 1),
        ("session.rs", 3),
        ("values/denied.rs", 1),
    ];
    assert_eq!(found, known.map(|(file, n)| (file.to_string(), n)));
}

/// A host program passes antt's messages on to users who may not have antt's folder. So a message that points at a document says
/// whose it is: "antt's docs/packaging.md §2.2". This looks at every line of the
/// sources of the five crates whose messages a host can be handed, folders of tests apart, that does not begin with a comment: a
/// `docs/` there is taken to stand in a message. It does not see a pointer that is spelled without `docs/`.
#[test]
fn a_message_that_points_at_a_document_says_whose_it_is() {
    fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a source folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n != "tests") {
                    sources(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for name in [
        "antt-bytes",
        "antt-elab",
        "antt-formats",
        "antt-terms",
        "antt-text",
    ] {
        sources(&crates.join(name).join("src"), &mut files);
    }
    files.sort();
    let (mut pointers, mut bare) = (0, Vec::new());
    for f in &files {
        let text = std::fs::read_to_string(f).expect("a source file");
        for (n, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            let all = line.matches("docs/").count();
            pointers += all;
            if all != line.matches("antt's docs/").count() {
                bare.push(format!("{}:{}", f.display(), n + 1));
            }
        }
    }
    assert_eq!(
        bare,
        Vec::<String>::new(),
        "these lines name a file under docs/ and do not say that it is antt's"
    );
    assert!(
        pointers >= 10,
        "the search found {pointers} pointers, where there were 37 when it was written: does it still read the sources?"
    );
}

/// What the two constructors make.
#[test]
fn the_constructors_set_the_kind_and_the_mark() {
    let at = crate::span::Span { start: 0, end: 1 };
    let e = crate::elab::error::ElabError::internal(at, "a table has no row");
    assert_eq!(e.kind, crate::elab::error::ElabErrorKind::Internal);
    assert_eq!(
        e.words(),
        "internal error: a table has no row. This is a bug in antt, not in this file. Please report it, with the file"
    );
    let note = crate::report::internal_note("a run stopped");
    assert_eq!(note, "internal: a run stopped");
    assert_eq!(crate::report::note_kind(&note), Some("internal"));
}

/// Every `Err` of the elaborator holds an error, so each function that holds such a result has room for one in its frame, and how deep a text may nest
/// hangs on those frames. The size is held here so that a new field is weighed. (When it was eight bytes more a nest of calls
/// was admitted a notch less deep than before.)
#[cfg(target_pointer_width = "64")]
#[test]
fn an_error_stays_small() {
    use crate::elab::error::{ElabError, ElabErrorKind};
    // (a bound, and no exact figure: smaller is welcome)
    assert!(std::mem::size_of::<ElabError>() <= 112);
    // what is packed comes out as it went in
    let at = crate::span::Span::new(0, 1);
    let plain = ElabError::new(ElabErrorKind::TypeMismatch, at, "x");
    assert_eq!((plain.undetermined(), plain.made_in()), (None, None));
    for n in [0, 7, u32::MAX - 1] {
        let m = antt_terms::syntax::MetaId(n);
        let e = plain.clone().about(m).came_out_of(n);
        assert_eq!((e.undetermined(), e.made_in()), (Some(m), Some(n)));
        let p = antt_terms::level::LevelParam(n);
        assert_eq!(e.undetermined_level(), None);
        let e = e.about_a_level(p);
        assert_eq!((e.undetermined(), e.undetermined_level()), (None, Some(p)));
    }
}

/// Blame and verdicts go by the limit that an error names, so an error of a limit's kind that names none would blame the author. Whoever asks is stopped
/// (`ElabError::at_a_limit`).
#[test]
fn an_error_of_a_limits_kind_names_its_limit() {
    use crate::elab::error::{ElabError, ElabErrorKind as EK, Limit};
    let at = crate::span::Span::new(0, 1);
    for kind in [
        EK::ResourceLimit,
        EK::KernelRejected(antt_terms::ErrorKind::ResourceLimit),
    ] {
        let nameless = ElabError::new(kind.clone(), at, "too much");
        let asked = std::panic::AssertUnwindSafe(|| nameless.blames_the_text());
        assert!(std::panic::catch_unwind(asked).is_err(), "{kind:?}");
        let named = ElabError::new(kind, at, "too much").limited_by(Some(Limit::Steps));
        assert!(!named.blames_the_text());
    }
}
