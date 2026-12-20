// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! [`NameTable`]: the names another front end hands antt (src/names.rs).

use super::nm;
use crate::names::NameTable;
use crate::span::Span;

/// The span of the first `what` in `src`.
fn at(src: &str, what: &str) -> Span {
    let s = src
        .find(what)
        .unwrap_or_else(|| panic!("`{what}` is in the source"));
    Span::new(s, s + what.len())
}

/// A name is minted at its own place in the front end's text, and read back from that text: its
/// text, its span, and the token the scoped tree stores, which the session's view of the table
/// reads the same.
#[test]
fn a_name_is_minted_at_its_place_and_read_back_from_the_source() {
    let src = "fn idℕ (x : ℕ) = x\n  where _ = x";
    let mut names = NameTable::unbranded(src);
    let id = names
        .name(&nm("idℕ"), at(src, "idℕ"))
        .expect("a name with a non-ASCII letter");
    let x = names.name(&nm("x"), at(src, "x")).expect("x");
    let blank = names.underscore(at(src, "_")).expect("a written _");
    assert_eq!((names.text(id), names.span(id)), ("idℕ", at(src, "idℕ")));
    assert_eq!(names.text(x), "x");
    assert!(blank.is_underscore() && !x.is_underscore());
    assert_eq!(
        names.text(blank),
        "_",
        "the elaborator knows an unnamed binder by this text"
    );
    assert_ne!(id.tok(), x.tok(), "one token per occurrence");
    let toks = names.toks();
    assert_eq!(
        (toks.text(x.tok()), toks.span(x.tok())),
        ("x", at(src, "x"))
    );
    // line and column as the lexer counts them (0-based; columns in code points, not bytes: `x`
    // stands after `fn idℕ (`, eight characters and ten bytes)
    let t = toks.tokens().get(x.tok());
    assert_eq!((t.line, t.col), (0, 8), "{t:?}");
    let t = toks.tokens().get(blank.tok());
    assert_eq!((t.line, t.col), (1, 8), "{t:?}");
    // operator names, primes and subscripts are names
    let ops = "◌+◌ if◌then◌else◌ ∷◌ x' x₁";
    let mut names = NameTable::unbranded(ops);
    for w in ops.split(' ') {
        names
            .name(&nm(w), at(ops, w))
            .unwrap_or_else(|e| panic!("{w}: {e}"));
    }
}

/// What is refused, each with the place and words that say what to do: a place that is not in
/// the text or splits a character, a place whose text is not the name, and a spelling antt's
/// lexer does not read as one name, bare or escaped (a hole, two tokens).
#[test]
fn a_name_antt_could_not_read_back_is_refused_with_its_place() {
    let src = "let λx = 12 in ?h a b ℕ";
    let mut names = NameTable::unbranded(src);
    let why = |r: Result<_, crate::names::NameRefused>| r.expect_err("refused").to_string();
    // (what is no name is refused where the name is made, with the place that its maker's caller gives; the rest at the door)
    fn mint<'t>(
        names: &mut NameTable<'_, 't>,
        text: &str,
        place: Span,
    ) -> Result<crate::names::NameRef<'t>, crate::names::NameRefused> {
        use crate::names::Name;
        let name = Name::read(text).or_else(|_| Name::atom(text));
        names.name(&name.map_err(|e| e.at(place))?, place)
    }
    // each refusal carries the place it was given
    assert_eq!(
        mint(&mut names, "?h", at(src, "?h"))
            .expect_err("refused")
            .at,
        at(src, "?h")
    );
    let past = Span::new(src.len(), src.len() + 1);
    assert!(
        why(mint(&mut names, "x", past)).contains("not a piece of the source text"),
        "past the end"
    );
    let n = src.find('ℕ').unwrap();
    let inside = Span::new(n + 1, n + 2);
    assert!(
        why(mint(&mut names, "x", inside)).contains("between characters"),
        "inside ℕ"
    );
    assert!(
        why(mint(&mut names, "y", at(src, "a"))).contains("reads `a`"),
        "the text there is another name"
    );
    assert!(
        why(mint(&mut names, "?h", at(src, "?h"))).contains("cannot be a name in antt"),
        "a hole"
    );
    assert!(
        why(mint(&mut names, "a b", at(src, "a b"))).contains("more than one word"),
        "two names"
    );
    assert!(
        why(mint(&mut names, "a ", at(src, "a "))).contains("a space or a comment around"),
        "a space after it"
    );
    assert!(
        why(mint(&mut names, "", Span::new(0, 0))).contains("cannot be empty"),
        "nothing"
    );
    assert!(
        why(mint(&mut names, "_", at(src, "a"))).contains("`_` is not a name in antt"),
        "no name"
    );
    assert!(
        why(names.underscore(at(src, "a"))).contains("reads `a`"),
        "no _ there"
    );
    // nothing refused left a token behind
    assert_eq!(names.toks().tokens().len(), 0);
}

/// A spelling is a name here if antt's lexer reads it as one name, bare or escaped: what antt's own
/// text writes `«in»` a front end hands over as `in`. The name is the spelling itself; the escape is
/// how it is WRITTEN ([`crate::names::written`]).
#[test]
fn what_antts_text_writes_escaped_is_a_front_ends_name() {
    let src = "in λ → : = -- --x abbrev unfolding where 0x10 0b6a 1_000 42 007";
    let mut names = NameTable::unbranded(src);
    for w in src.split(' ') {
        let n = names
            .name(&nm(w), at(src, w))
            .unwrap_or_else(|e| panic!("{w}: {e}"));
        assert_eq!(names.text(n), w);
        assert_eq!(crate::names::written(w), format!("«{w}»"));
    }
    // what no escape may hold is no name: a dot, a parenthesis, a delimiter of the escape itself; and
    // nothing that begins with `?`; nor `deriving`
    for w in "a.b a(b a,b a«b a»b «a» ?b ? deriving".split(' ') {
        assert!(crate::names::Name::atom(w).is_err(), "{w}");
    }
}

/// No name that a text or a host gives is read as a segment that antt made, or as more than one segment: it holds no `@`, no dot and no brace.
#[test]
fn a_users_name_is_one_segment_and_none_that_antt_makes() {
    for held in ["@", ".", "{", "}", ","] {
        for name in [held.to_string(), format!("{held}a"), format!("a{held}b")] {
            assert!(crate::names::Name::atom(&name).is_err(), "{name}");
            assert!(crate::names::Name::read(&format!("«{name}»")).is_err());
            assert!(crate::project::check_module_segment(&name).is_err());
        }
    }
}

/// A front end may hand over `unfolding` as a name by every route, though antt's own text reserves it: it
/// is an ordinary word in its users' text. (`opaque` is a name like any other in both.)
#[test]
fn a_front_end_hands_over_a_word_that_antts_text_reserves() {
    use crate::build::Var;
    let src = "opaque unfolding";
    let mut names = NameTable::unbranded(src);
    for w in src.split(' ') {
        let here = at(src, w);
        let given = names.given(&nm(w), "a front end", here);
        assert_eq!(names.text(given.unwrap_or_else(|e| panic!("{w}: {e}"))), w);
        assert!(names.generated(&nm(w), "a front end", here).is_ok(), "{w}");
        assert!(Var::named(&mut names, &nm(w), here).is_ok(), "{w}");
        assert!(
            Var::given(&mut names, &nm(w), "a front end", here).is_ok(),
            "{w}"
        );
        assert!(
            Var::generated(&mut names, &nm(w), "a front end", here).is_ok(),
            "{w}"
        );
    }
}

/// The shortcut for plain words answers as the lexer does, bare and escaped.
#[test]
fn a_plain_word_is_a_name_where_the_lexer_reads_one() {
    let one = |text: &str| {
        crate::token::lex(text).is_ok_and(|ts| {
            matches!(&ts.toks[..], [it, _] if it.kind == crate::token::TokKind::Name && it.span == Span::new(0, text.len()))
        })
    };
    let reserved = crate::token::RESERVED.iter().map(|it| it.0);
    let others = [
        "x", "x'", "b", "b'", "b'a'", "b'a'x", "a--b", "a-", "a!", "a?", "x_1", "A0x1", "a#b",
        "a:b", "a.b", "a b", "a@1",
    ];
    for word in reserved.chain(others) {
        assert_eq!(crate::names::Name::read(word).is_ok(), one(word), "{word}");
        let atom = crate::names::Name::atom(word).is_ok();
        assert_eq!(atom, one(&format!("«{word}»")), "{word}");
    }
}

/// How a name is written in antt's own text, so that it reads back as that one name.
#[test]
fn a_name_is_written_escaped_only_where_it_must_be() {
    use crate::names::written;
    // bare: ordinary names, operators and sections of the notation, what antt itself generates
    for name in [
        "x",
        "ℕ",
        "+",
        "⊔",
        "+-comm",
        "even?",
        "a--b",
        "◌+◌",
        "if◌then◌else◌",
        "[[◌]]",
        "count◌plus",
        "_",
        "x'",
        "‹hidden›",
        "*",
        "M.f",
        "Data.Nat.◌+◌",
        "f.@where.g.@again-2",
        "M.where.g",
        "M.in",
        // a `_` in a word is a character like another
        "max_len",
        "count_0",
        "a__b",
        "◌_+_◌",
        "M.max_len",
    ] {
        assert_eq!(written(name), name);
        assert_eq!(crate::names::spelled(name), name);
    }
    // (a name that antt derives is kept by its characters, and is found by them: `Scoper::derived_named`)
    assert_eq!(written("Sg.tail_pair_0"), "Sg.tail_pair_0");
    for (name, is) in [
        ("in", "«in»"),
        ("--x", "«--x»"),
        // a qualified name's segments are held to what the lexer asks of a segment, no more
        ("M.--x.f", "M.«--x».f"),
        ("0x1.0b6a.1_0.0", "«0x1».«0b6a».«1_0».0"),
        ("0", "«0»"),
        ("0.a.07.4294967296", "«0».a.«07».«4294967296»"),
    ] {
        assert_eq!(written(name), is);
        // and it reads back as one name that spells `name`
        let toks =
            crate::token::lex(is).unwrap_or_else(|e| panic!("{is}: {}", e.message.finding()));
        assert_eq!(toks.len(), 2, "{is}");
        assert_eq!(toks.text(is, crate::token::TokIx(0)), name);
        assert_eq!(crate::names::spelled(is), name);
    }
    // a hole's and a metavariable's notation is left alone (no name begins with `?`), and a
    // number behind a dot, and what has no written form
    for name in [
        "?",
        "?3",
        "?ℓ3",
        "?goal",
        "v.344",
        "a b",
        "a(b",
        "a»b",
        "count◌0",
    ] {
        assert_eq!(written(name), name);
    }
}

/// A file antt's own lexer read is a table already: each token is the occurrence it is.
#[test]
fn a_lexed_file_is_a_name_table() {
    let src = "f : ℕ → ℕ\nf _ = zero\n";
    let toks = crate::token::lex(src).expect("lexes");
    let names = NameTable::from_toks(crate::scope::Toks::new(src, &toks));
    let f = names.of_token(crate::token::TokIx(0));
    assert_eq!((names.text(f), f.is_underscore()), ("f", false));
    let blank = (0..toks.len() as u32)
        .map(|k| names.of_token(crate::token::TokIx(k)))
        .find(|n| names.text(*n) == "_")
        .expect("the _ of the clause");
    assert!(blank.is_underscore());
}

/// By its type a `NameRef` is no generated name's. The session holds a group to that all the same. Here
/// two tables have one `'t`, which only the crate's tests can bring about, and a written name of the one
/// has the number that a generated name has in the other.
#[test]
fn the_session_refuses_a_generated_name_that_stands_as_a_label() {
    use crate::build::{Group, Level, Lhs, Node, Var};
    use crate::session::entry::Entry;
    use crate::session::{CheckOptions, NoModules};
    const SRC: &str = "f = [..]";
    let (anchor, whole) = (at(SRC, "[..]"), Span::new(0, SRC.len()));
    let mut other = NameTable::unbranded(SRC);
    let foreign = other.name(&nm("f"), at(SRC, "f")).expect("f");
    let submit = |body: &dyn Fn(&mut Group<'static>) -> Node, declared_by_foreign: bool| {
        let mut entry = Entry::open(
            "M",
            &[],
            &mut NoModules,
            CheckOptions::on(antt_terms::StackBudget::UNLIMITED),
        )
        .expect("opens");
        let mut names = NameTable::unbranded(SRC);
        // (the first name of each table: `foreign` has this one's number)
        Var::generated(&mut names, &nm("x"), "this test", anchor).expect("x");
        let f = names.name(&nm("f"), at(SRC, "f")).expect("f");
        let mut builder = entry.builder();
        let mut g = builder.group(&[], &[]);
        let ty = g.universe(Level::num(1), whole);
        let body = body(&mut g);
        g.clause(Lhs::Alias, body, Vec::new(), whole);
        let name = if declared_by_foreign { foreign } else { f };
        let out = entry.submit(&names, &g.function(name, ty).expect("well shaped"));
        out.refused.expect("refused").message.finding()
    };
    let why = submit(&|g| g.hole(Some(foreign), None, anchor), false);
    assert!(why.contains("`x` stands as a hole's name"), "{why}");
    let why = submit(&|g| g.universe(Level::num(0), whole), true);
    assert!(
        why.contains("generated for a binder, declares a function"),
        "{why}"
    );
}

/// A space keeps a brace from a `-` or a `!` at either end of what it holds. A slot or an ellipsis right after the opening brace stands for what the
/// reader will write: there both braces get a space. Nothing else does ([`crate::names::braces`]).
#[test]
fn a_brace_is_kept_from_a_dash_or_a_bang_at_either_end() {
    for (inside, group) in [
        ("▢", "{ ▢ }"),
        ("▢, 0", "{ ▢, 0 }"),
        ("0, ▢", "{0, ▢}"),
        ("…", "{ … }"),
        ("…, c", "{ …, c }"),
        ("x = ▢", "{x = ▢}"),
        ("x = …", "{x = …}"),
        ("ℓ, ℓ'", "{ℓ, ℓ'}"),
        ("-ℓ", "{ -ℓ}"),
        ("!f : A", "{ !f : A}"),
        ("x = f-", "{x = f- }"),
        ("x = f!", "{x = f! }"),
        ("-A = -A", "{ -A = -A}"),
        ("!", "{ ! }"),
        ("a-b = c!d", "{a-b = c!d}"),
    ] {
        assert_eq!(crate::names::braces(inside), group);
    }
    // (the members of an unfolding symbol, as they are shown)
    assert_eq!(crate::names::written("M.@{-a,-b}"), "M.{ -a, -b}");
}

/// A format string that writes a brace and at once something interpolated, `{{{name}}}`, puts the brace right before whatever the
/// name begins with, and `{-` opens a comment, `{!` a probe. A reader may copy what a message shows into a file. So a brace group
/// that holds a name goes through [`crate::names::braces`], or `braced` and `braced_given` beside it. These are
/// the places in this crate's sources, the folder of tests apart, where a format string still has the three braces, counted by
/// file. These are no brace groups of the language: in `elab/shows/told/tactics/sentences.rs` the marks of a sentence's slots; in
/// `project.rs` an escape, `\u{…}`; in `report.rs` a value of the report's `stuck` key, `UnderFace{…}`.
/// ONE MORE OR FEWER fails this test: write a new one with `braces`, and set the count.
#[test]
fn a_format_string_puts_no_brace_right_before_a_name() {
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
    let three = "{".repeat(3);
    let found: Vec<(String, usize)> = (files.iter())
        .filter_map(|f| {
            let n = (std::fs::read_to_string(f).expect("a source file"))
                .matches(&three)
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
        ("elab/shows/told/tactics/sentences.rs", 2),
        ("project.rs", 1),
        ("report.rs", 1),
    ];
    assert_eq!(found, known.map(|(file, n)| (file.to_string(), n)));
    // Likewise a brace and at once an ellipsis or a slot, which the reader fills in: no format string has one.
    let to_fill: Vec<(String, usize)> = (files.iter())
        .filter_map(|f| {
            let text = std::fs::read_to_string(f).expect("a source file");
            let n = text.matches("{{…").count() + text.matches("{{▢").count();
            let name = f
                .strip_prefix(&src)
                .expect("under src")
                .display()
                .to_string();
            let name = crate::tests::slashed(&name);
            (n > 0).then_some((name, n))
        })
        .collect();
    assert_eq!(to_fill, Vec::new());
    // The sentences under `matter/` are no format strings, and spell the same with one brace. Two of the three that are known say where a binder's `{…}` stands in a signature; the
    // lexer's says what may follow a binder's dot, `x. {…}`.
    let to_fill: Vec<(String, usize)> = (files.iter())
        .filter_map(|f| {
            let name = f
                .strip_prefix(&src)
                .expect("under src")
                .display()
                .to_string();
            let name = crate::tests::slashed(&name);
            let text = std::fs::read_to_string(f).expect("a source file");
            let n = text.matches("{…").count() + text.matches("{▢").count();
            (name.starts_with("matter") && n > 0).then_some((name, n))
        })
        .collect();
    let known = [("matter/cannot_infer.rs", 2), ("matter/parse.rs", 1)];
    assert_eq!(to_fill, known.map(|(file, n)| (file.to_string(), n)));
}

/// A host makes a name from what it knows, and never handles a mark or the meaning of a `_`.
#[test]
fn a_name_is_made_from_an_atoms_characters_from_pieces_or_from_antts_own_notation() {
    use crate::names::{Name, Piece};
    use Piece::{Atom, Hole};
    // an atom: whatever its characters spell
    for (characters, canonical, written) in [
        ("x", "x", "x"),
        ("max_len", "max_len", "max_len"),
        ("count_0", "count_0", "count_0"),
        ("__y", "__y", "__y"),
        ("_+_", "_+_", "_+_"),
        ("in", "in", "«in»"),
        ("--x", "--x", "«--x»"),
        ("--", "--", "«--»"),
        ("[]", "[]", "[]"),
    ] {
        let name = Name::atom(characters).unwrap_or_else(|e| panic!("{characters}: {e}"));
        assert_eq!(name.canonical(), canonical);
        assert_eq!(
            (&*name.written(), name.to_string().as_str()),
            (written, written)
        );
        assert_eq!(name.characters(), Some(characters));
        assert_eq!(name.pieces().collect::<Vec<_>>(), [Atom(characters)]);
        assert_eq!(Name::read(written).as_ref(), Ok(&name), "{characters}");
    }
    for no_atom in [
        "", "_", " ", "a b", "(", ")", "{", "}", "⦃", "a⦄", "a.b", ";", ",", "@", "\"", "«x»", "«",
        "»", "?h", "deriving", "◌+◌",
    ] {
        assert!(Name::atom(no_atom).is_err(), "{no_atom}");
    }
    // an operator's name: from its pieces
    for (pieces, canonical) in [
        (&[Hole, Atom("+"), Hole][..], "◌+◌"),
        (
            &[Atom("if"), Hole, Atom("then"), Hole, Atom("else"), Hole][..],
            "if◌then◌else◌",
        ),
        (&[Atom("max"), Hole, Atom("len")][..], "max◌len"),
        (&[Hole, Atom("a_b"), Hole][..], "◌a_b◌"),
        (&[Hole, Atom("!")][..], "◌!"),
    ] {
        let name = Name::of(pieces.iter().copied()).unwrap_or_else(|e| panic!("{canonical}: {e}"));
        assert_eq!(name.canonical(), canonical);
        assert_eq!(name.pieces().collect::<Vec<_>>(), pieces);
        assert_eq!(name.characters(), None);
        assert_eq!(
            Name::read(&name.written()).as_ref(),
            Ok(&name),
            "{canonical}"
        );
    }
    for no_name in [
        &[][..],
        &[Hole][..],
        &[Atom("x")][..],
        &[Atom("a"), Atom("b")][..],
        &[Hole, Hole, Atom("a")][..],
        &[Hole, Atom("in"), Hole][..],
        &[Atom("count"), Hole, Atom("0")][..],
        &[Hole, Atom("a b"), Hole][..],
    ] {
        assert!(Name::of(no_name.iter().copied()).is_err(), "{no_name:?}");
    }
    // antt's own notation: here the marks are looked at
    let read = |text: &str| Name::read(text).unwrap_or_else(|e| panic!("{text}: {e}"));
    assert_eq!(
        read("max◌len"),
        Name::of([Atom("max"), Hole, Atom("len")]).unwrap()
    );
    assert_ne!(read("max◌len"), Name::atom("max_len").unwrap());
    assert_eq!(read("max_len"), Name::atom("max_len").unwrap());
    assert_eq!(read("«x»"), Name::atom("x").unwrap());
    assert_eq!(read("«in»"), Name::atom("in").unwrap());
    for word in ["copy◌in", "count◌0", "a◌◌b"] {
        assert!(Name::read(word).is_err() && Name::read_to_bind(word).is_err());
    }
    assert_eq!(Name::read_to_bind("◌+◌"), Ok(read("◌+◌")));
    for no_text in [
        "", "_", "in", "a.b", "a b", " x", "x ", "0", "(x)", "«a b»", "where",
    ] {
        assert!(Name::read(no_text).is_err(), "{no_text}");
    }
    // what antt's doors out give: the canonical spelling, in which an atom stands bare, whatever it spells
    for name in [
        Name::atom("in").unwrap(),
        Name::atom("--x").unwrap(),
        Name::atom("x").unwrap(),
        Name::atom("max_len").unwrap(),
        read("max◌len"),
        read("◌a_b◌"),
    ] {
        assert_eq!(Name::of_canonical(name.canonical()).as_ref(), Ok(&name));
    }
    for no_spelling in [
        "",
        "_",
        "copy◌in",
        "a◌◌b",
        "«x»",
        "◌in◌",
        "f.@where.g",
        "a b",
        "«a_b»",
    ] {
        assert!(Name::of_canonical(no_spelling).is_err(), "{no_spelling}");
    }
    let why = Name::read("in").expect_err("a reserved word").to_string();
    assert!(
        why.contains("`«in»`") && why.contains("Name::atom"),
        "{why}"
    );
}

/// Whatever text a maker is given, what it makes is a name: its canonical spelling is one, antt's text can write it, and what is written reads
/// back as that name. (The lexer takes any word that holds an escape for a name, so `read` has to hold what such a word spells.)
#[test]
fn whatever_a_maker_is_given_what_it_makes_is_a_name() {
    use crate::names::{Name, Piece};
    let hostile = [
        "",
        "_",
        "__",
        "___",
        "x",
        "in",
        "where",
        "where_x",
        "x_where",
        "package",
        "Prim",
        "--",
        "--x",
        "{-",
        "-}",
        "{!",
        "0",
        "12",
        "1_000",
        "0x_ab",
        "?",
        "?h",
        "?x_y",
        "?_x",
        "a_",
        "_a",
        "a_b",
        "a__b",
        "◌a◌",
        "◌in◌",
        "in_",
        "a.b",
        "a b",
        " a",
        "a ",
        "a\tb",
        "(",
        "[]",
        "a,b",
        "«",
        "»",
        "«»",
        "«x»",
        "«in»",
        "a_b",
        "«a_b",
        "a_b»",
        "a«b»",
        "«a»b",
        "«a»«b»",
        "«a»_«b»",
        "a»_«b",
        "_«x»_",
        "◌a_b◌",
        "_«in»_",
        "?_«x»",
        "0x_«ab»",
        "1_«_2»",
        "«_»",
        "__",
        "◌«_»◌",
        "«a.b»",
        "«a b»",
        "«?h»",
        "«0»",
        "«where»",
        "é",
        "e\u{301}",
        "\u{200b}",
        "ℕ",
        "◌≡◌",
    ];
    let holds = |name: &Name, from: &str| {
        let canonical = name.canonical();
        assert_eq!(&*crate::token::name_spelled(canonical), canonical, "{from}");
        assert_eq!(Name::of_canonical(canonical).as_ref(), Ok(name), "{from}");
        assert_eq!(
            Name::read(&name.written()).as_ref(),
            Ok(name),
            "{from}: {name}"
        );
        let again = match name.characters() {
            Some(characters) => Name::atom(characters),
            None => Name::of(name.pieces()),
        };
        assert_eq!(again.as_ref(), Ok(name), "{from}");
    };
    let mut made = 0;
    for text in hostile {
        let makers = [
            Name::atom,
            Name::read,
            Name::read_to_bind,
            Name::of_canonical,
        ];
        for name in makers.iter().filter_map(|maker| maker(text).ok()) {
            holds(&name, text);
            made += 1;
        }
        for other in hostile {
            use Piece::{Atom, Hole};
            for pieces in [
                &[Hole, Atom(text)][..],
                &[Atom(text), Hole, Atom(other)][..],
                &[Hole, Atom(text), Hole, Atom(other), Hole][..],
            ] {
                if let Ok(name) = Name::of(pieces.iter().copied()) {
                    holds(&name, &format!("{pieces:?}"));
                    assert_eq!(name.pieces().collect::<Vec<_>>(), pieces);
                    made += 1;
                }
            }
        }
    }
    // (the test is not empty)
    assert!(made > 1000, "{made}");
    for no_name in ["?_«x»", "0x_«ab»", "1_«_2»"] {
        assert!(Name::read(no_name).is_err(), "{no_name}");
    }
}

/// A name's place in a host's text holds the name's characters, as the host's language writes them or as antt's does. What the table then gives
/// for it is the name's canonical spelling, whatever stands there.
#[test]
fn a_names_place_holds_its_characters_with_or_without_marks() {
    use crate::names::Name;
    let src = "max_len max_len other «x» «in» in";
    let mut names = NameTable::unbranded(src);
    let atom = Name::atom("max_len").expect("an atom");
    for place in [Span::new(0, 7), at(src, "max_len")] {
        let n = names.name(&atom, place).expect("it stands there");
        assert_eq!(names.text(n), "max_len");
    }
    for (characters, place) in [
        ("x", at(src, "«x»")),
        ("in", at(src, "«in»")),
        ("in", Span::new(src.len() - 2, src.len())),
    ] {
        let name = Name::atom(characters).expect("an atom");
        let n = names.name(&name, place).expect("it stands there");
        assert_eq!(names.text(n), characters);
    }
    let why = names
        .name(&atom, at(src, "other"))
        .expect_err("another word")
        .to_string();
    assert!(why.contains("reads `other`"), "{why}");
}

/// Each place that refuses a name gives the right form with the right fields: every form but one, drawn by a call, as the report writes it. (`outside-the-use-in-hand` is drawn by a plug-in's
/// `build`: `tests/plugin.rs`. The words, whole, of every form: `matter::tests::why_a_name_is_refused_says_what_its_places_said`.)
#[test]
fn each_refusal_of_a_name_has_its_fields() {
    use crate::names::{Name, NameRefused, NotAName, Piece, WhyNoName};
    /// `why` as the report writes it, without the kinds of the messages that it holds.
    fn written(why: Box<WhyNoName>) -> serde_json::Value {
        fn without_kinds(v: &mut serde_json::Value) {
            match v {
                serde_json::Value::Object(o) => {
                    o.remove("kind");
                    o.values_mut().for_each(without_kinds);
                }
                serde_json::Value::Array(a) => a.iter_mut().for_each(without_kinds),
                _ => {}
            }
        }
        let mut o = serde_json::json!({});
        crate::report::matter_json(&mut o, &why.into(), &|at| {
            panic!("the report is handed {at:?} to look up")
        });
        let mut why = o["matter"]["why"].take();
        without_kinds(&mut why);
        why
    }
    let made = |r: Result<Name, NotAName>| r.expect_err("refused").why;
    fn minted<T>(r: Result<T, NameRefused>) -> Box<WhyNoName> {
        r.map(|_| ()).expect_err("refused").why
    }
    let src = "x yy λ";
    let mut names = NameTable::unbranded(src);
    let rows: Vec<(Box<WhyNoName>, &str)> = vec![
        (made(Name::read("")), r#"{"form":"empty"}"#),
        (made(Name::read("_")), r#"{"form":"underscore"}"#),
        (
            made(Name::of([Piece::Hole, Piece::Atom("in"), Piece::Hole])),
            r#"{"form":"atom-of-an-operator-is-no-name","atom":"in","operator":"◌in◌","read_alone_as":{"form":"reserved-word","word":"in"}}"#,
        ),
        (
            made(Name::of_canonical("count◌0")),
            r#"{"form":"canonical-spelling-would-hold-no-name","spelling":"count◌0","atom":"0","read_alone_as":{"form":"numeral"}}"#,
        ),
        (
            minted(crate::names::spells_a_name("«in»", Span::new(0, 0))),
            r#"{"form":"handed-over-escaped","text":"«in»"}"#,
        ),
        (
            made(Name::atom("a«b")),
            r#"{"form":"holds-a-mark-of-the-escape","characters":"a«b"}"#,
        ),
        (
            made(Name::read_to_bind("a◌◌b")),
            r#"{"form":"holes-and-parts-do-not-alternate","name":"a◌◌b"}"#,
        ),
        (
            made(Name::read_to_bind("count◌0")),
            r#"{"form":"part-is-no-name","name":"count◌0","part":"0","read_alone_as":{"form":"numeral"}}"#,
        ),
        (
            made(Name::read("a b")),
            r#"{"form":"more-than-one-word","text":"a b"}"#,
        ),
        // (the refusal of what the pieces would make is held with its matter)
        (
            made(Name::of_canonical("◌")),
            r#"{"form":"no-canonical-spelling","spelling":"◌","why":{"matter":{"code":"name-refused","why":{"form":"pieces-do-not-alternate","spelled":"◌"}}}}"#,
        ),
        // (in words alone where that refusal holds the lexer's: a message is held two levels deep and no more)
        (
            made(Name::of_canonical("\"a")),
            r#"{"form":"no-canonical-spelling","spelling":"\"a","why":{"matter":null}}"#,
        ),
        // (the lexer's refusal is held with its matter; in words alone where it names a place, which is a place of the string)
        (
            made(Name::read("«a")),
            r#"{"form":"not-lexed","text":"«a","refused":{"matter":{"code":"escape-not-closed"}}}"#,
        ),
        (
            made(Name::read("from M use syntax ⟦◌⟧\nfrom N use syntax ⟦◌⟧\n")),
            r#"{"form":"not-lexed","text":"from M use syntax ⟦◌⟧\nfrom N use syntax ⟦◌⟧\n","refused":{"matter":null}}"#,
        ),
        (
            made(Name::read("-- c")),
            r#"{"form":"nothing-but-space-or-a-comment","text":"-- c"}"#,
        ),
        (
            made(Name::of([Piece::Hole, Piece::Hole])),
            r#"{"form":"pieces-do-not-alternate","spelled":"◌◌"}"#,
        ),
        (
            minted(names.name(&nm("x"), Span::new(2, 4))),
            r#"{"form":"place-holds-other-text","name":"x","there":"yy"}"#,
        ),
        (
            minted(names.name(&nm("x"), Span::new(200, 201))),
            r#"{"form":"place-is-no-piece-of-the-text","name":"x","start":200,"end":201}"#,
        ),
        (
            made(Name::read("?h")),
            r#"{"form":"read-as","text":"?h","token":{"form":"hole","text":"?h"}}"#,
        ),
        (
            made(Name::read("deriving")),
            r#"{"form":"reserved-word","text":"deriving","word":"deriving"}"#,
        ),
        (
            made(Name::read(" a")),
            r#"{"form":"space-or-a-comment-around","text":" a"}"#,
        ),
        (
            made(Name::read("in")),
            r#"{"form":"written-otherwise-in-a-text","text":"in","written":"«in»"}"#,
        ),
        // (an anchor that is refused is no place: it is given in numbers)
        (
            minted(names.generated(&nm("h"), "by", Span::new(99, 100))),
            r#"{"form":"anchor-is-no-place","name":"h","anchor":{"form":"bytes","start":99,"end":100},"fault":{"form":"outside-the-text","bytes":7}}"#,
        ),
        (
            minted(names.generated(&nm("h"), "by", Span::new(6, 7))),
            r#"{"form":"anchor-is-no-place","name":"h","anchor":{"form":"bytes","start":6,"end":7},"fault":{"form":"not-between-characters"}}"#,
        ),
        (
            minted(names.generated(&nm("h"), "by", Span::ticket(7).expect("a ticket"))),
            r#"{"form":"anchor-is-no-place","name":"h","anchor":{"form":"ticket","number":7},"fault":{"form":"no-ticket-of-the-table"}}"#,
        ),
    ];
    // (The report does not write the words of what the lexer said there: so here they are, whole, with the kind that its error was of.)
    let unclosed = Name::read("«a").expect_err("the lexer refuses it");
    assert_eq!(
        unclosed.to_string(),
        "`«a` is not a name in antt: this `«` is not closed by a `»` on its line"
    );
    let WhyNoName::NotLexed { refused, .. } = &*unclosed.why else {
        panic!("another form: {unclosed:?}")
    };
    assert_eq!(
        (refused.kind(), refused.message().to_string()),
        (
            &crate::elab::error::ElabErrorKind::Parse,
            "this `«` is not closed by a `»` on its line".to_string()
        )
    );
    let mut wrong = Vec::new();
    for (k, (why, wanted)) in rows.into_iter().enumerate() {
        let wanted: serde_json::Value = serde_json::from_str(wanted).expect("it is JSON");
        let found = written(why);
        if found != wanted {
            wrong.push(format!("ROW {k} FOUND {found}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// What a word is read as by itself is said in the words of [`crate::token::Rw::described`], for every reserved word.
#[test]
fn a_reserved_word_read_alone_is_described_as_the_lexer_describes_it() {
    use crate::matter::names::ReadAlone;
    for (_, word) in crate::token::RESERVED {
        let said =
            crate::matter::Wording::of_a_clause_alone(&ReadAlone::ReservedWord { word: *word });
        assert_eq!(said, word.described());
    }
}
