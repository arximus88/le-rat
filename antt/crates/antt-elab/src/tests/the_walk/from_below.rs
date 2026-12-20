// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! What a file sees through a row of a module that it stands below, in a declaration and on a `use` line, and a step to a child before an item of its
//! spelling.

use super::*;

/// Who may see a name goes by where the reader stands, whatever the path. Through `DD`, after `pub use lib.D as DD`, a file below `lib.D` names what is private to
/// `lib.D`, as it does by `lib.D`'s own path; a file that stands elsewhere does not. Neither verdict hangs on whether another declaration names `lib.D` by its own path.
/// So it is in a term and on an `unfolding` line; by a whole path, behind a qualifier, and behind a qualifier for the row itself; from nothing, filling a cache and over it.
#[test]
fn through_a_passed_on_modules_name_a_file_sees_what_it_sees_by_the_modules_own_path() {
    for (n, (header, dd)) in [
        ("", "lib.X.DD"),
        ("use lib.X\n\n", "X.DD"),
        ("use lib.X.DD as Q\n\n", "Q"),
    ]
    .into_iter()
    .enumerate()
    {
        let alone = format!(
            "{header}abbrev pub g : Type 1\ng = {dd}.p\n\npub h : Type 1\nunfolding {dd}.p\nh = Type 0\n"
        );
        let beside = format!("{alone}\nabbrev pub other : Type 1\nother = lib.D.y\n");
        let outside = [alone, beside].map(|text| {
            let tree = a_private_name_behind_a_row(&format!("private-behind-a-row-{n}"), &text);
            for cache in [false, true, true] {
                assert_eq!(
                    refused_in(&tree, &["D.K"], cache),
                    [],
                    "{text}cache: {cache}"
                );
            }
            let said = [false, true, true].map(|cache| refused_in(&tree, &["Out"], cache));
            assert!(said[0] == said[1] && said[0] == said[2], "{text}{said:?}");
            said[0].clone()
        });
        assert_eq!(outside[0], outside[1], "{dd}");
        let names: Vec<&str> = outside[0].iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["lib.Out.g", "lib.Out.h"], "{dd}");
        for (_, why) in &outside[0] {
            assert!(
                why.contains("it is private to `lib.D` and the modules below it"),
                "{dd}: {why}"
            );
        }
    }
}

/// The readings of a text settle where its own view of a module shows more than the row through which it comes there. `lib.p.K` comes to `lib.p` through `PP`, and
/// `lib.n.K` to `lib.n` through `PP` and then `NX`. What follows is private to that module: a row `W` that denotes `lib.q`, behind which a child is fetched; a record; a definition. A
/// first form went by the row's view until something had the module fetched, and by the file's own from then on. The two asked for different modules, an edge came and went, and the
/// module's turn began again until antt gave up with a panic; beside a declaration that named the module by its own path the same text was admitted.
#[test]
fn the_readings_settle_where_the_files_own_view_shows_more_than_the_row() {
    const PRIVATE: &str = "pub mod K\nuse lib.q as W\n\nrecord S : Type 1 where\n  fld : Type 0\n\nsecret : Type 1\nsecret = Type 0\n\n\
                           abbrev pub y : Type 1\ny = Type 0\n";
    for (n, (reader, header, pp)) in [
        ("p", "", "lib.m.PP"),
        ("p", "", "package.lib.m.PP"),
        ("p", "use lib.m\n\n", "m.PP"),
        ("p", "use lib.m.PP as Q2\n\n", "Q2"),
        ("n", "", "lib.m.PP.NX"),
        ("n", "use lib.m.PP as Q2\n\n", "Q2.NX"),
    ]
    .into_iter()
    .enumerate()
    {
        let alone = format!(
            "{header}abbrev pub t : Type 1\nt = {pp}.W.B.x\n\npub u : Type 1\nunfolding {pp}.W.B.x\nu = Type 0\n\n\
             pub f : {pp}.S → Type 0\nf = {pp}.S.fld\n\npub no : Type 1\nno = {pp}.secret.z\n"
        );
        let beside = format!("{alone}\nabbrev pub other : Type 1\nother = lib.{reader}.y\n");
        let said = [alone, beside].map(|text| {
            let (p, n_) = (
                format!("pub use lib.n as NX\n{PRIVATE}"),
                PRIVATE.to_string(),
            );
            let tree = Tree::new(
                &format!("own-view-behind-a-row-{n}"),
                &[
                    LIB,
                    ("src/m.antt", "pub use lib.p as PP\n"),
                    ("src/p.antt", &p),
                    ("src/n.antt", &n_),
                    (&format!("src/{reader}/K.antt"), &text),
                    ("src/q.antt", "pub mod B\n"),
                    ("src/q/B.antt", "unfoldable pub x : Type 1\nx = Type 0\n"),
                ],
            );
            let root = format!("{reader}.K");
            let said = [false, true, true].map(|cache| refused_in(&tree, &[&root], cache));
            assert!(said[0] == said[1] && said[0] == said[2], "{text}{said:?}");
            said[0].clone()
        });
        assert_eq!(said[0], said[1], "{pp}");
        let refused: Vec<&str> = said[0].iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            refused,
            [format!("lib.{reader}.K.no")],
            "{pp}: {:?}",
            said[0]
        );
    }
}

/// From below the row's module a path goes down to that module's children too, `pub` or not, with nothing else in the file that names them: as by the module's own path, the
/// module itself is only passed. So through a row for the library's root, below which every file of the library stands.
#[test]
fn from_below_the_rows_module_a_path_goes_down_to_its_children() {
    for (header, path) in [
        ("", "lib.m.PP.B.x"),
        ("", "lib.m.PP.Hid.x"),
        ("use lib.m.PP as Q2\n\n", "Q2.B.x"),
        ("use lib.m.PP as Q2\n\n", "Q2.Hid.x"),
        ("", "lib.m.Root.p.B.x"),
        ("use lib.m.Root as L\n\n", "L.p.B.x"),
    ] {
        let text = format!("{header}abbrev pub t : Type 1\nt = {path}\n");
        let tree = Tree::new(
            "children-from-below",
            &[
                LIB,
                ("src/m.antt", "pub use lib.p as PP\npub use lib as Root\n"),
                ("src/p.antt", "pub mod K\npub mod B\nmod Hid\n"),
                ("src/p/K.antt", &text),
                ("src/p/B.antt", X),
                ("src/p/Hid.antt", X),
            ],
        );
        for cache in [false, true, true] {
            assert_eq!(
                refused_in(&tree, &["p.K"], cache),
                [],
                "{text}cache: {cache}"
            );
        }
    }
}

/// Where such a child cannot be had, here because it needs the reader, the path is told the loader's reason. The walk has ended at a module of which it has no table, and what the row
/// shows of that module answers for the words.
#[test]
fn from_below_the_rows_module_a_child_that_cannot_be_had_is_told_why() {
    for (header, path) in [
        ("", "lib.m.PP.B.x"),
        ("use lib.m\n\n", "m.PP.B.x"),
        ("use lib.m.PP as Q2\n\n", "Q2.B.x"),
    ] {
        let text = format!(
            "{header}abbrev pub base : Type 1\nbase = Type 0\n\nabbrev pub t : Type 1\nt = {path}\n"
        );
        let tree = Tree::new(
            "a-cycle-from-below",
            &[
                LIB,
                ("src/m.antt", "pub use lib.p as PP\n"),
                ("src/p.antt", "pub mod K\npub mod B\n"),
                ("src/p/K.antt", &text),
                (
                    "src/p/B.antt",
                    "from lib.p.K use base\n\nabbrev pub x : Type 1\nx = base\n",
                ),
            ],
        );
        let why = format!(
            "`{path}`: module `lib.m.PP.B`: import cycle: `lib.p.B` already needs this module, `lib.p.K`"
        );
        for cache in [false, true, true] {
            assert_eq!(
                refused_in(&tree, &["p.K"], cache),
                [("lib.p.K.t".to_string(), why.clone())],
                "cache: {cache}"
            );
        }
    }
}

/// No reading goes by what the row shows where the file's own view is still to come. `lib.p` has a private type `N` with a constructor `M`, and passes `lib.z` on under the same spelling;
/// `lib.z` has a child `M`. To `lib.p.K`, `PP.N.M` is the constructor. By the row's view it would be the module `lib.z.M`, which would be fetched and checked for nothing.
#[test]
fn nothing_is_fetched_by_a_rows_view_where_the_files_own_view_is_to_come() {
    let tree = Tree::new(
        "no-reading-by-the-rows-view",
        &[
            LIB,
            ("src/m.antt", "pub use lib.p as PP\n"),
            (
                "src/p.antt",
                "pub mod K\nfrom lib.w use N\npub use lib.z as N\n",
            ),
            ("src/p/K.antt", "pub t : lib.w.N\nt = lib.m.PP.N.M\n"),
            ("src/w.antt", "pub data N : Type 0 where\n  M : N\n"),
            ("src/z.antt", "pub mod M\n"),
            ("src/z/M.antt", X),
        ],
    );
    assert_eq!(refused_in(&tree, &["p.K"], false), []);
    let pf = tree.path("antt-project.json");
    let opened: Vec<String> = antt_terms::with_large_stack(move |stack| {
        let p = crate::project::Project::read(&pf).expect("project file");
        let mut resolve = crate::session::ProjectModules::new(p, 0);
        let checked = check_modules(&["p.K".to_string()], &mut resolve, opts(stack));
        let checked = checked.expect("the session opens");
        (checked.modules.iter().chain(&checked.opened_for_nothing))
            .map(|m| m.name.clone())
            .collect()
    });
    assert!(opened.iter().any(|m| m == "lib.z"), "{opened:?}");
    assert!(!opened.iter().any(|m| m == "lib.z.M"), "{opened:?}");
}

/// Where names follow, a step goes to a child before an item of the child's spelling, with the module's table or without it. `lib.D` declares something spelled like its child: the declaration is
/// refused, and its name stands in the table all the same. The child passes `lib.D` on as `UP`. With no table of `lib.D` a path passes to the child, reaches `UP`, and has
/// `lib.D` fetched. If the item then stopped the walk, `UP` would not be reached, the edge would go, and so round. And what such a path means does not hang on whether another declaration names
/// `lib.D`: by the own path, through a row, behind a qualifier for the row and behind one for the module; from below and from beside.
#[test]
fn a_step_goes_to_a_child_before_an_item_of_its_spelling() {
    for (n, (line, child, file, beside_it)) in [
        (
            "pub mod",
            "a_b",
            "src/D/a_b.antt",
            "\na_b : Type 1\na_b = Type 0\n\n",
        ),
        (
            "pub mod",
            "K2",
            "src/D/K2.antt",
            "\nabbrev pub K2 : Type 1\nK2 = Type 0\n\n",
        ),
        (
            "pub mod",
            "K2",
            "src/D/K2.antt",
            "\npub data T : Type 0 where\n  K2 : T\n\n",
        ),
        (
            "pub mod",
            "K2",
            "src/D/K2.antt",
            "\nmod _ where\n  K2 : Type 1\n  K2 = Type 0\n\n",
        ),
        // (a row for the child too. The child then passes nothing on: `lib.D` needs it)
        (
            "pub mod",
            "a_b",
            "src/D/a_b.antt",
            "pub use lib.D.a_b\n\nabbrev pub a_b : Type 1\na_b = Type 0\n\n",
        ),
        // (a child that only `lib.D` and the modules below it may name)
        (
            "mod",
            "a_b",
            "src/D/a_b.antt",
            "\nabbrev pub a_b : Type 1\na_b = Type 0\n\n",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let d = format!("pub mod K\n{line} {child}\n{beside_it}{Y}");
        let has_a_row = beside_it.starts_with("pub use lib.D.");
        let below = ("src/D/K.antt", "D.K");
        let beside = ("src/Z.antt", "Z");
        for ((reader, root), header, d_written) in [
            (below, "", "lib.D"),
            (below, "", "lib.X.DD"),
            (below, "use lib.X.DD as Q\n\n", "Q"),
            (below, "use lib.D as Q\n\n", "Q"),
            (beside, "", "lib.D"),
            (beside, "", "lib.X.DD"),
            (beside, "use lib.X.DD as Q\n\n", "Q"),
            (beside, "use lib.D as Q\n\n", "Q"),
        ] {
            for (tail, admitted) in [("x", true), ("UP.y", true), ("UP.zz", false)] {
                if has_a_row && tail != "x" {
                    continue;
                }
                let admitted = admitted && (line == "pub mod" || root == below.1);
                let passes_on = match has_a_row {
                    true => "",
                    false => "pub use lib.D as UP\n\n",
                };
                let path = format!("{d_written}.{child}.{tail}");
                let alone = format!("{header}abbrev pub t : Type 1\nt = {path}\n");
                let with_a_mention =
                    format!("{alone}\nabbrev pub other : Type 1\nother = lib.D.y\n");
                let said = [alone, with_a_mention].map(|text| {
                    let tree = Tree::new(
                        &format!("a-child-and-an-item-{n}"),
                        &[
                            LIB,
                            ("src/D.antt", &d),
                            (file, &format!("{passes_on}{X}")),
                            ("src/X.antt", "pub use lib.D as DD\n"),
                            (reader, &text),
                        ],
                    );
                    let of_the_reader = |cache: bool| -> Vec<(String, String)> {
                        let all = refused_in(&tree, &[root], cache).into_iter();
                        all.filter(|(name, _)| name.starts_with(&format!("lib.{root}.")))
                            .collect()
                    };
                    let said = [false, true, true].map(of_the_reader);
                    assert!(said[0] == said[1] && said[0] == said[2], "{text}{said:?}");
                    said[0].clone()
                });
                assert_eq!(said[0], said[1], "{d}{header}{path}");
                assert_eq!(
                    said[0].is_empty(),
                    admitted,
                    "{d}{header}{path}: {:?}",
                    said[0]
                );
            }
        }
    }
    // What a path means where both have an `x`: the child's, of type `Type 1`, and not the constructor of the type that is spelled like the child.
    for (header, p_written) in [("", "lib.P"), ("use lib.P as Q\n\n", "Q")] {
        for more in ["", "\nabbrev pub other : Type 1\nother = lib.P.y\n"] {
            let text = format!("{header}abbrev pub t : Type 1\nt = {p_written}.a_b.x\n{more}");
            let p = format!("pub mod a_b\n\npub data a_b : Type 0 where\n  x : a_b\n\n{Y}");
            let tree = Tree::new(
                "a-child-and-a-type",
                &[
                    LIB,
                    ("src/P.antt", &p),
                    ("src/P/a_b.antt", X),
                    ("src/R.antt", &text),
                ],
            );
            let of_the_reader: Vec<_> = (refused_in(&tree, &["R"], false).into_iter())
                .filter(|(name, _)| name.starts_with("lib.R."))
                .collect();
            assert_eq!(of_the_reader, [], "{text}");
        }
    }
}

/// A module has nothing else under the spelling of a child of its own, escaped or plain, but for a definition. Each other way to come by the pair is refused where it is written: a line of the header
/// stops the module, and a declaration is rejected.
#[test]
fn each_way_to_have_a_child_and_another_thing_of_one_spelling_is_refused() {
    for (s, file) in [("a_b", "src/D/a_b.antt"), ("K2", "src/D/K2.antt")] {
        for (line, beside_it) in [
            ("pub mod", format!("pub from lib.i use {s}\n")),
            ("pub mod", format!("from lib.i use {s}\n")),
            ("mod", format!("pub from lib.i use {s}\n")),
            (
                "pub mod",
                format!("pub use lib.D.{s}\npub from lib.i use {s}\n"),
            ),
            (
                "pub mod",
                format!("\npub data {s} : Type 0 where\n  x : {s}\n"),
            ),
            (
                "pub mod",
                format!("\npub data T : Type 0 where\n  {s} : T\n"),
            ),
            (
                "pub mod",
                format!("\nmod _ where\n  record {s} : Type 0 where\n"),
            ),
        ] {
            let d = format!("{line} {s}\n{beside_it}");
            let tree = Tree::new(
                "the-pair-is-refused",
                &[
                    LIB,
                    ("src/i.antt", &format!("pub {s} : Type 1\n{s} = Type 0\n")),
                    ("src/D.antt", &d),
                    (file, X),
                ],
            );
            let told = told_with_holes(&tree, &["D"], false);
            let (_, stopped, decls) = (told.iter().find(|(m, ..)| m == "lib.D")).expect("reported");
            let rejected = decls.iter().any(|(_, status)| *status == Status::Rejected);
            match stopped {
                Some(why) => assert!(why.contains("is already a name of this module"), "{d}{why}"),
                None => assert!(rejected, "{d}{decls:?}"),
            }
        }
    }
}

/// One road has one answer. Through `DD`, after `pub use lib.D as DD`, a `use` line of a file below `lib.D` brings what is private to `lib.D`, as it does by
/// `lib.D`'s own path, and as a dotted name of a declaration names it. So one level below and two; under another name; a record and its field; through two rows; alone in
/// the header, and above and below a line that names `lib.D` by its own path. A file that stands elsewhere is refused as ever. From nothing, filling a cache and over it.
#[test]
fn a_use_line_sees_through_a_passed_on_modules_name_what_it_sees_by_the_modules_own_path() {
    const D: &str = "pub mod K\n\nunfoldable p : Type 1\np = Type 0\n\nrecord R : Type 1 where\n  f : Type 0\n\nabbrev pub y : Type 1\ny = Type 0\n";
    const G: &str = "abbrev pub g : Type 1\ng = ";
    for (n, (header, body, private)) in [
        ("from lib.X.DD use p\n", format!("{G}p\n"), "p"),
        ("from lib.X.DD use p as r\n", format!("{G}r\n"), "p"),
        ("from lib.X.DD use y, p\n", format!("{G}p\n"), "p"),
        ("from lib.Y.EE use p\n", format!("{G}p\n"), "p"),
        (
            "from lib.X.DD use p\nfrom lib.D use p\n",
            format!("{G}p\n"),
            "p",
        ),
        (
            "from lib.D use y\nfrom lib.X.DD use p\n",
            format!("{G}p\n"),
            "p",
        ),
        (
            "from lib.X.DD use R, R.f\n",
            "abbrev pub g : R → Type 0\ng = f\n".to_string(),
            "R",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let text = format!("{header}\n{body}");
        let tree = Tree::new(
            &format!("a-use-line-from-below-{n}"),
            &[
                LIB,
                ("src/D.antt", D),
                ("src/X.antt", "pub use lib.D as DD\n"),
                ("src/Y.antt", "pub use lib.X.DD as EE\n"),
                ("src/D/K.antt", &format!("pub mod L\n{text}")),
                ("src/D/K/L.antt", &text),
                ("src/Out.antt", &text),
            ],
        );
        for cache in [false, true, true] {
            assert_eq!(
                refused_in(&tree, &["D.K", "D.K.L"], cache),
                [],
                "{text}cache: {cache}"
            );
        }
        let outside = [false, true, true].map(|cache| {
            let mut told = told_with_holes(&tree, &["Out"], cache).into_iter();
            let out = told.find(|(name, ..)| name == "lib.Out");
            out.and_then(|(_, stopped, _)| stopped).unwrap_or_default()
        });
        assert!(
            outside[0] == outside[1] && outside[0] == outside[2],
            "{text}{outside:?}"
        );
        let path = match header.contains("lib.Y.EE") {
            true => "lib.Y.EE",
            false => "lib.X.DD",
        };
        let begins = format!(
            "module `{path}` has no `{private}` that can be named from here: it is private to `lib.D` and the modules below it"
        );
        assert!(outside[0].starts_with(&begins), "{text}{}", outside[0]);
    }
}

/// What such a line may not do by the module's own path it may not do through the row, and is told in the same words: pass a private name on, and pass on a right to unfold that the module
/// does not give.
#[test]
fn a_use_line_from_below_is_refused_through_a_row_as_by_the_modules_own_path() {
    const D: &str = "pub mod K\n\nabbrev p : Type 1\np = Type 0\n\nq : Type 1\nq = Type 0\n";
    for (n, (marks, name, says)) in [
        (
            "pub",
            "p",
            "`p` is private to `lib.D` and the modules below it, so `pub use` cannot pass it on",
        ),
        (
            "unfoldable",
            "q",
            "`q`: remove `unfoldable` from this line, or mark it `unfoldable` in module `lib.D`",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let said = ["lib.D", "lib.X.DD"].map(|d| {
            let tree = Tree::new(
                &format!("refused-from-below-{n}"),
                &[
                    LIB,
                    ("src/D.antt", D),
                    ("src/X.antt", "pub use lib.D as DD\n"),
                    ("src/D/K.antt", &format!("{marks} from {d} use {name}\n")),
                ],
            );
            let stopped = check_file(&tree, "src/D/K.antt").stopped;
            stopped
                .map(|e| e.message.finding().to_string())
                .unwrap_or_default()
        });
        assert_eq!(said[0], said[1], "{marks}");
        assert!(said[0].starts_with(says), "{}", said[0]);
    }
}

/// The readings settle on a `use` line whose every step is shown by the file's own view alone. `lib.a`, `lib.a.b` and `lib.a.b.c` each bring the next under a private name, and the reader stands
/// below all three. Each reading has one table more at hand, goes one step further, and lists one path more. A reader that stands
/// below the first alone is refused at the second step.
#[test]
fn the_readings_settle_on_a_use_line_through_rows_that_only_the_files_own_view_shows() {
    let reader = "from lib.m.A1.B1.C1 use p\n\nabbrev pub g : Type 1\ng = p\n";
    let tree = Tree::new(
        "a-use-line-through-private-rows",
        &[
            LIB,
            ("src/m.antt", "pub use lib.a as A1\n"),
            ("src/a.antt", "pub mod b\npub mod Side\nuse lib.a.b as B1\n"),
            ("src/a/b.antt", "pub mod c\nuse lib.a.b.c as C1\n"),
            (
                "src/a/b/c.antt",
                "pub mod K\n\nabbrev p : Type 1\np = Type 0\n",
            ),
            ("src/a/b/c/K.antt", reader),
            ("src/a/Side.antt", reader),
        ],
    );
    for cache in [false, true, true] {
        assert_eq!(refused_in(&tree, &["a.b.c.K"], cache), [], "cache: {cache}");
    }
    let side = check_file(&tree, "src/a/Side.antt").stopped;
    let side = side
        .map(|e| e.message.finding().to_string())
        .unwrap_or_default();
    assert!(
        side.starts_with("module `lib.m.A1.B1` has no `C1` that can be named from here"),
        "{side}"
    );
}

/// `lib.D` passes on its own child `Open`, so its table has a row of the child's name. The reading with nothing elaborated and the check read such a line alike: a leaf that
/// nothing uses, a `pub` one, one that a pattern uses, and one that is refused.
#[test]
fn a_use_line_from_below_goes_on_through_a_row_for_the_modules_own_child() {
    const OPEN: &str = "pub data N : Type 0 where\n  z : N\n\nabbrev ho : Type 1\nho = Type 0\n";
    // (the reader; how its refusal begins, if it is refused; the leaves that are called unused)
    for (n, (reader, refused, unused)) in [
        ("from lib.X.DD.Open use z\n", "", vec!["z"]),
        ("pub from lib.X.DD.Open use z\n", "", vec![]),
        (
            "from lib.X.DD.Open use z\n\nabbrev pub f : lib.D.Open.N → lib.D.Open.N\nf z = z\n",
            "",
            vec![],
        ),
        (
            "pub from lib.X.DD.Open use ho\n",
            "module `lib.X.DD.Open` has no `ho` that can be named from here: it is private",
            vec![],
        ),
        // (a child that no row brings: the path goes down by the `mod` line)
        ("from lib.X.DD.Shut use z\n", "", vec!["z"]),
    ]
    .into_iter()
    .enumerate()
    {
        let tree = Tree::new(
            &format!("a-row-for-the-modules-own-child-{n}"),
            &[
                LIB,
                (
                    "src/D.antt",
                    "pub mod K\npub mod Open\npub mod Shut\npub use lib.D.Open\n",
                ),
                ("src/D/Open.antt", OPEN),
                ("src/D/Shut.antt", OPEN),
                ("src/X.antt", "pub use lib.D as DD\n"),
                ("src/D/K.antt", reader),
            ],
        );
        let told = |cache: bool| {
            let (pf, dir) = (tree.path("antt-project.json"), tree.path("cache"));
            antt_terms::with_large_stack(move |stack| {
                let p = crate::project::Project::read(&pf).expect("project file");
                let mut resolve = crate::session::ProjectModules::new(p, 0);
                let opts = CheckOptions {
                    cache: cache.then_some(crate::session::Cache { dir, threads: 0 }),
                    ..opts(stack)
                };
                let checked = check_modules(&["D.K".to_string()], &mut resolve, opts)
                    .expect("the session opens");
                let m = checked.module("lib.D.K").expect("reported");
                assert!(m.decls.iter().all(|d| d.errors.is_empty()), "{:?}", m.decls);
                let stopped = m.stopped.as_ref().map(|e| e.message.finding().to_string());
                let unused: Vec<String> =
                    (m.unused.iter().map(|at| at.text(&m.src).to_string())).collect();
                (stopped.unwrap_or_default(), unused)
            })
        };
        let said = [false, true, true].map(told);
        assert!(said[0] == said[1] && said[0] == said[2], "{reader}{said:?}");
        let (stopped, called_unused) = &said[0];
        assert!(
            stopped.starts_with(refused) && stopped.is_empty() == refused.is_empty(),
            "{reader}{stopped}"
        );
        assert_eq!(*called_unused, unused, "{reader}");
    }
}

/// What remains of "one road, one answer" where the file's own view of the module shows more under a spelling than the row does. From
/// below the module three texts are read alike: the `use` line through the row, the `use` line by the module's own path, and the dotted name through the row in a declaration.
/// - A `pub` constructor beside a private one of its spelling: the line brings both, so the bare name is no longer one constructor's, and `pub use` is refused for the private one.
/// - A private item beside a `pub` row for a module of its spelling: behind the spelling the item's member comes first, and the reader is warned.
#[test]
fn from_below_a_use_line_through_a_row_is_read_as_by_the_modules_own_path_and_as_a_term_is() {
    // (of the reader `lib.{root}`: what stopped it, or else its refused declarations by their bare names, each with the words)
    let said = |tree: &Tree, root: &str| -> Vec<(String, String)> {
        let stopped = check_file(tree, &format!("src/{}.antt", root.replace('.', "/"))).stopped;
        if let Some(stopped) = stopped {
            return vec![(String::new(), stopped.message.finding().to_string())];
        }
        let bare = |name: String| name.rsplit('.').next().unwrap_or_default().to_string();
        (refused_in(tree, &[root], false).into_iter())
            .map(|(name, why)| (bare(name), why))
            .collect()
    };
    const K: &str =
        "abbrev k : {T : Type 0} → T → Type 1\nk x = Type 0\n\nabbrev pub t : Type 1\nt = k ";
    let constructors = Tree::new(
        "a-private-constructor-beside-a-pub-one",
        &[
            LIB,
            (
                "src/D.antt",
                "pub mod PubRow\npub mod PubOwn\npub mod Row\npub mod Own\npub mod Term\n\npub data A : Type 0 where\n  zero : A\n\ndata B : Type 0 where\n  zero : B\n",
            ),
            ("src/X.antt", "pub use lib.D as DD\n"),
            ("src/D/PubRow.antt", "pub from lib.X.DD use zero\n"),
            ("src/D/PubOwn.antt", "pub from lib.D use zero\n"),
            (
                "src/D/Row.antt",
                &format!("from lib.X.DD use zero\n\n{K}zero\n"),
            ),
            (
                "src/D/Own.antt",
                &format!("from lib.D use zero\n\n{K}zero\n"),
            ),
            ("src/D/Term.antt", &format!("{K}lib.X.DD.zero\n")),
        ],
    );
    let passed_on = said(&constructors, "D.PubRow");
    assert_eq!(passed_on, said(&constructors, "D.PubOwn"));
    assert!(
        passed_on[0].1.starts_with(
            "`zero` is private to `lib.D` and the modules below it, so `pub use` cannot pass it on"
        ),
        "{passed_on:?}"
    );
    let bare = said(&constructors, "D.Row");
    assert_eq!(bare, said(&constructors, "D.Own"));
    // (the words show the name as each text writes it)
    let as_a_term: Vec<(String, String)> = (said(&constructors, "D.Term").into_iter())
        .map(|(name, why)| (name, why.replace("lib.X.DD.zero", "zero")))
        .collect();
    assert_eq!(bare, as_a_term);
    assert_eq!(bare.len(), 1, "{bare:?}");
    let an_item = Tree::new(
        "a-private-item-beside-a-pub-row",
        &[
            LIB,
            (
                "src/P.antt",
                "pub record T : Type 1 where\n  pub x : Type 0\n",
            ),
            ("src/M.antt", "abbrev pub x : Type 2\nx = Type 1\n"),
            (
                "src/R.antt",
                "pub mod Row\npub mod Own\npub mod Term\nfrom lib.P use T\npub use lib.M as T\n",
            ),
            ("src/Q.antt", "pub use lib.R as RR\n"),
            (
                "src/R/Row.antt",
                "from lib.Q.RR.T use x\n\nabbrev pub g : Type 2\ng = x\n",
            ),
            (
                "src/R/Own.antt",
                "from lib.R.T use x\n\nabbrev pub g : Type 2\ng = x\n",
            ),
            (
                "src/R/Term.antt",
                "abbrev pub g : Type 2\ng = lib.Q.RR.T.x\n",
            ),
        ],
    );
    let member = said(&an_item, "R.Row");
    assert_eq!(member, said(&an_item, "R.Own"));
    assert_eq!(member, said(&an_item, "R.Term"));
    assert!(
        member.len() == 1
            && (member[0].1).contains("this has type `T → Type 0`")
            && (member[0].1).ends_with("\n(to paste this, add: from lib.P use T)"),
        "{member:?}"
    );
    // The same with types that agree, so that every text is admitted and the meaning alone tells. `x` is the field: it is not the module's `x`, which `same` would need. And each reader is
    // warned of the name that the member covers: no meaning moves in silence.
    const SAME: &str = "\n\nabbrev pub g : lib.P.T → Type 0\ng = X\n\npub same : Id (lib.P.T → Type 0) X lib.M.x\nsame = refl\n";
    let agreeing = Tree::new(
        "a-private-item-beside-a-pub-row-types-agree",
        &[
            LIB,
            (
                "src/P.antt",
                "pub record T : Type 1 where\n  pub x : Type 0\n",
            ),
            (
                "src/M.antt",
                "from lib.P use T\n\nabbrev pub x : T → Type 0\nx _ = ⊥\n",
            ),
            (
                "src/R.antt",
                "pub mod Row\npub mod Own\npub mod Term\nfrom lib.P use T\npub use lib.M as T\n",
            ),
            ("src/Q.antt", "pub use lib.R as RR\n"),
            (
                "src/Z.antt",
                &format!("from lib.Q.RR.T use x{}", SAME.replace('X', "x")),
            ),
            (
                "src/R/Row.antt",
                &format!("from lib.Q.RR.T use x{}", SAME.replace('X', "x")),
            ),
            (
                "src/R/Own.antt",
                &format!("from lib.R.T use x{}", SAME.replace('X', "x")),
            ),
            (
                "src/R/Term.antt",
                SAME.replace('X', "lib.Q.RR.T.x").trim_start(),
            ),
        ],
    );
    let warned = |root: &str| -> Vec<String> {
        let pf = agreeing.path("antt-project.json");
        let root = root.to_string();
        antt_terms::with_large_stack(move |stack| {
            let p = crate::project::Project::read(&pf).expect("project file");
            let mut resolve = crate::session::ProjectModules::new(p, 0);
            let checked = check_modules(std::slice::from_ref(&root), &mut resolve, opts(stack))
                .expect("the session opens");
            let m = checked.module(&format!("lib.{root}")).expect("reported");
            // (each once: a path that is written twice is warned of at both places)
            let mut warned: Vec<String> = (m.header_warnings.iter())
                .map(|w| {
                    let crate::scope::HeaderWarning::Covered(c) = w;
                    format!("{} of {}", c.names.join(" "), c.module)
                })
                .collect();
            warned.dedup();
            warned
        })
    };
    for root in ["R.Row", "R.Own", "R.Term"] {
        let refused: Vec<String> = (said(&agreeing, root).into_iter())
            .map(|(name, _)| name)
            .collect();
        assert_eq!(refused, ["same"], "{root}");
        assert_eq!(warned(root), ["x of lib.M"], "{root}");
    }
    // (a reader that stands elsewhere sees the module's row alone: its `x` is the module's, and it is not warned)
    assert_eq!(said(&agreeing, "Z"), []);
    assert_eq!(warned("Z"), [""; 0]);
}

/// Every walk of a `use` path steps by one view. `T` means an item and a module here, and whether `from T use x` is read among the item's members is asked by a second walk, down the
/// path of the leaf that brought the item. That path goes through `RR` to `lib.R`, below which the reader stands, and on through `H`, a row that is private to `lib.R`. A first cure let a second
/// walk go by what the row shows: it found no `T`, so the line brought the module's `x`, while the same check warned that `T.x` means the member. Four texts are read alike: the line
/// and the term, each where the item came through the row and where it came by the module's own path.
#[test]
fn a_line_behind_a_shared_name_is_read_alike_however_the_item_came() {
    let mut said: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for (n, (item, x)) in [
        (
            "lib.Q.RR.H",
            "from T use x\n\nabbrev pub g : Type 2\ng = x\n",
        ),
        ("lib.R.H", "from T use x\n\nabbrev pub g : Type 2\ng = x\n"),
        ("lib.Q.RR.H", "\nabbrev pub g : Type 2\ng = T.x\n"),
        ("lib.R.H", "\nabbrev pub g : Type 2\ng = T.x\n"),
    ]
    .into_iter()
    .enumerate()
    {
        let reader = format!("from {item} use T\nuse lib.M as T\n{x}");
        let tree = Tree::new(
            &format!("a-shared-name-however-the-item-came-{n}"),
            &[
                LIB,
                (
                    "src/P.antt",
                    "pub record T : Type 1 where\n  pub x : Type 0\n",
                ),
                ("src/M.antt", "abbrev pub x : Type 2\nx = Type 1\n"),
                ("src/Hm.antt", "pub from lib.P use T\n"),
                ("src/R.antt", "pub mod K\nuse lib.Hm as H\n"),
                ("src/Q.antt", "pub use lib.R as RR\n"),
                ("src/R/K.antt", &reader),
            ],
        );
        let all = [false, true, true].map(|cache| refused_in(&tree, &["R.K"], cache));
        assert!(all[0] == all[1] && all[0] == all[2], "{reader}{all:?}");
        said.push((reader, all[0].clone()));
    }
    for (reader, refused) in &said {
        assert_eq!(*refused, said[0].1, "{reader}");
        assert!(
            refused.len() == 1 && refused[0].1.contains("this has type `T → Type 0`"),
            "{reader}{refused:?}"
        );
    }
}

/// A glob's own module stands below the file, but its path may go there through a module that the file stands below, and on through a row that is private to that module. The glob steps as a leaf
/// does, and as the dotted name does in a declaration. A file that stands elsewhere is refused at the private row.
#[test]
fn a_globs_path_goes_through_a_private_row_of_a_module_that_the_file_stands_below() {
    let tree = Tree::new(
        "a-glob-through-a-private-row",
        &[
            LIB,
            ("src/D.antt", "pub mod K\nuse lib.D.K.L as LL\n"),
            ("src/X.antt", "pub use lib.D as DD\n"),
            (
                "src/D/K.antt",
                "pub mod L\npub mod Term\nfrom lib.X.DD.LL use *\n\nabbrev pub g : Type 1\ng = x\n",
            ),
            ("src/D/K/L.antt", X),
            (
                "src/D/K/Term.antt",
                "abbrev pub g : Type 1\ng = lib.X.DD.LL.x\n",
            ),
            ("src/Out.antt", "pub mod L\nfrom lib.X.DD.LL use *\n"),
            ("src/Out/L.antt", X),
        ],
    );
    for cache in [false, true, true] {
        assert_eq!(
            refused_in(&tree, &["D.K", "D.K.Term"], cache),
            [],
            "cache: {cache}"
        );
    }
    let outside = check_file(&tree, "src/Out.antt").stopped;
    let outside = outside
        .map(|e| e.message.finding().to_string())
        .unwrap_or_default();
    assert!(
        outside.contains("module `lib.D` has no `LL` that can be named from here"),
        "{outside}"
    );
}

/// A name that a line gives a module stands for that module, on a line as in a term. `use … .T as TT` names the module `lib.M`, though `lib.R` has a
/// private item `T` beside the row. So `from TT use x` brings the module's `x`, which `TT.x` means. `TT` is not spelled back to the path that its line wrote: read again from
/// the top, that path comes to the item's member, which covers the module. Through the row and by the module's own path; with the line that gives the name above and below.
#[test]
fn a_name_for_a_module_stands_for_that_module_on_a_line_too() {
    for (n, t) in ["lib.Q.RR.T", "lib.R.T"].into_iter().enumerate() {
        for reader in [
            format!("use {t} as TT\n\nabbrev pub g : Type 2\ng = TT.x\n"),
            format!("use {t} as TT\nfrom TT use x\n\nabbrev pub g : Type 2\ng = x\n"),
            format!("from TT use x\nuse {t} as TT\n\nabbrev pub g : Type 2\ng = x\n"),
        ] {
            let tree = Tree::new(
                &format!("a-name-for-a-module-{n}"),
                &[
                    LIB,
                    (
                        "src/P.antt",
                        "pub record T : Type 1 where\n  pub x : Type 0\n",
                    ),
                    ("src/M.antt", "abbrev pub x : Type 2\nx = Type 1\n"),
                    (
                        "src/R.antt",
                        "pub mod K\nfrom lib.P use T\npub use lib.M as T\n",
                    ),
                    ("src/Q.antt", "pub use lib.R as RR\n"),
                    ("src/R/K.antt", &reader),
                ],
            );
            for cache in [false, true, true] {
                assert_eq!(
                    refused_in(&tree, &["R.K"], cache),
                    [],
                    "{reader}cache: {cache}"
                );
            }
        }
    }
}

/// Where a line further on is refused, the file is told of that line, and not of the first.
#[test]
fn a_use_line_from_below_is_not_blamed_for_a_refusal_further_on() {
    let tree = a_private_name_behind_a_row(
        "a-refusal-further-on",
        "from lib.X.DD use p\npub from lib.Nope use z\n\nabbrev pub g : Type 1\ng = p\n",
    );
    let stopped = check_file(&tree, "src/D/K.antt").stopped;
    let stopped = stopped
        .map(|e| e.message.finding().to_string())
        .unwrap_or_default();
    assert!(
        stopped.starts_with("module `lib` has no `Nope` that can be named from here"),
        "{stopped}"
    );
}

/// A glob whose own module is one that the file stands below is refused, through a row as by the module's own path: `.*` brings the names of a module below the file's own. Alone, and beside a line that names the module, in the same words.
#[test]
fn a_glob_of_a_module_that_the_file_stands_below_is_refused_through_a_row_too() {
    for (n, (glob, shown)) in [
        ("from lib.X.DD use *\n", "lib.X.DD"),
        ("pub from lib.X.DD use *\n", "lib.X.DD"),
        ("from lib.Y.EE use *\n", "lib.Y.EE"),
        ("use lib.X.DD as Z\nfrom Z use *\n", "Z"),
    ]
    .into_iter()
    .enumerate()
    {
        let said = ["", "from lib.D use y\n"].map(|beside| {
            let tree = Tree::new(
                &format!("a-glob-of-a-module-above-{n}"),
                &[
                    LIB,
                    ("src/D.antt", &format!("pub mod K\n\n{Y}")),
                    ("src/X.antt", "pub use lib.D as DD\n"),
                    ("src/Y.antt", "pub use lib.X.DD as EE\n"),
                    ("src/D/K.antt", &format!("{beside}{glob}")),
                ],
            );
            let stopped = check_file(&tree, "src/D/K.antt").stopped;
            stopped
                .map(|e| e.message.finding().to_string())
                .unwrap_or_default()
        });
        assert_eq!(said[0], said[1], "{glob}");
        assert!(
            said[0].contains("`*` brings every name of a module below the file's own, and `lib.D` does not stand below `lib.D.K`"),
            "{glob}{shown}: {}",
            said[0]
        );
    }
}

/// Whether a path goes into a module or stops at an item's member is asked by the file's own view too. `lib.Q` has the data type `T`
/// and a row `T` for `lib.R`, which brings `T`'s constructor `c` privately. So from below `lib.R` the module has that very thing under the name, the path goes into the module, and there `c` is
/// private: `pub use` is refused, in the words of the module's own path. The plain line brings the same constructor as before.
#[test]
fn a_path_goes_into_a_module_that_has_the_very_member_privately() {
    let said = |line: &str| {
        let tree = Tree::new(
            "the-very-member-privately",
            &[
                LIB,
                ("src/P.antt", "pub data T : Type 0 where\n  c : T\n"),
                ("src/R.antt", "pub mod K\nfrom lib.P use c\n"),
                (
                    "src/Q.antt",
                    "pub use lib.R as T\npub from lib.P use T, c\n",
                ),
                ("src/R/K.antt", line),
            ],
        );
        let stopped = check_file(&tree, "src/R/K.antt").stopped;
        stopped
            .map(|e| e.message.finding().to_string())
            .unwrap_or_default()
    };
    let through_the_row = said("pub from lib.Q.T use c\n");
    assert_eq!(through_the_row, said("pub from lib.R use c\n"));
    assert!(
        through_the_row.starts_with(
            "`c` is private to `lib.R` and the modules below it, so `pub use` cannot pass it on"
        ),
        "{through_the_row}"
    );
    assert_eq!(said("from lib.Q.T use c\n\npub t : lib.P.T\nt = c\n"), "");
}

/// An editor is led from each part of a `use` line that goes through a row: from the module that the path begins with to that module's file, and from the name in the list to where the item is
/// declared, in the file of the row's module.
#[test]
fn an_editor_is_led_from_each_part_of_a_use_line_that_goes_through_a_row() {
    use antt_ide::{Analysis, DefSite};
    let text = "from lib.X.DD use p\n\nabbrev pub g : Type 1\ng = p\n";
    let tree = a_private_name_behind_a_row("an-editor-on-a-use-line", text);
    let path = tree.path("src/D/K.antt");
    let a = antt_terms::with_large_stack(move |stack| {
        crate::ide::analyze_path(&path, text, stack, None)
    });
    assert!(a.diagnostics().is_empty(), "{:?}", a.diagnostics());
    let leads_to = |word: &str| {
        let at = text.find(word).expect("it is written") as u32;
        match a.definition(at).as_slice() {
            [DefSite::OtherFile { path, .. }] => path.to_string(),
            other => format!("{other:?}"),
        }
    };
    assert!(
        std::path::Path::new(&leads_to("lib.X")).ends_with("src/X.antt"),
        "{}",
        leads_to("lib.X")
    );
    assert!(
        std::path::Path::new(&leads_to("p\n")).ends_with("src/D.antt"),
        "{}",
        leads_to("p\n")
    );
}

/// A `use` line may stand above the `mod` line of the child that it names, by the child's whole path and by its bare name: the walk sees the header's `mod` lines wherever they stand. (The port of the
/// cubical library writes its headers so.)
#[test]
fn a_use_line_may_stand_above_the_mod_line_of_the_child_that_it_names() {
    for line in [
        "from lib.D.K use x",
        "from K use x",
        "use lib.D.K\nfrom K use x",
    ] {
        let tree = Tree::new(
            "a-use-line-above-the-mod-line",
            &[
                LIB,
                (
                    "src/D.antt",
                    &format!("{line}\npub mod K\n\nabbrev pub g : Type 1\ng = x\n"),
                ),
                ("src/D/K.antt", X),
            ],
        );
        for cache in [false, true, true] {
            assert_eq!(
                refused_in(&tree, &["D"], cache),
                [],
                "{line}, cache: {cache}"
            );
        }
    }
}

/// A module whose `mod` line is not `pub` is not passed on, by whatever road a line comes to it. `lib.D.K` may name `lib.D`'s private child `Open`, by its own path and down from the
/// row `DD`. But `pub use` of it is refused by both, in the same words.
#[test]
fn a_private_child_is_not_passed_on_through_a_row_either() {
    let laid = |line: &str| {
        Tree::new(
            "a-private-child-behind-a-row",
            &[
                LIB,
                ("src/D.antt", "pub mod K\nmod Open\n"),
                ("src/D/Open.antt", Y),
                ("src/X.antt", "pub use lib.D as DD\n"),
                ("src/D/K.antt", line),
                (
                    "src/Z.antt",
                    "from lib.D.K.Open use y\n\nabbrev pub g : Type 1\ng = y\n",
                ),
            ],
        )
    };
    let stopped = |tree: &Tree, file: &str| {
        let stopped = check_file(tree, file).stopped;
        stopped
            .map(|e| e.message.finding().to_string())
            .unwrap_or_default()
    };
    for rename in ["", " as Oo"] {
        let said = ["lib.X.DD.Open", "lib.D.Open"]
            .map(|open| stopped(&laid(&format!("pub use {open}{rename}\n")), "src/D/K.antt"));
        assert_eq!(said[0], said[1], "{rename}");
        assert!(
            said[0].contains(
                "is private to `lib.D` and the modules below it, so `pub use` cannot pass it on"
            ),
            "{}",
            said[0]
        );
    }
    // (behind a name for the row's module too)
    let by_a_name = stopped(
        &laid("use lib.X.DD as Zd\npub use Zd.Open\n"),
        "src/D/K.antt",
    );
    assert!(
        by_a_name.contains("so `pub use` cannot pass it on"),
        "{by_a_name}"
    );
    // (A `pub` child below a private one: the child's own `mod` line is what counts, by both roads: what is `pub` in a private module may be passed on by whoever can name it.)
    let deep = ["lib.X.DD.H.I", "lib.D.H.I"].map(|i| {
        let tree = Tree::new(
            "a-pub-child-below-a-private-one",
            &[
                LIB,
                ("src/D.antt", "pub mod K\nmod H\n"),
                ("src/D/H.antt", "pub mod I\n"),
                ("src/D/H/I.antt", Y),
                ("src/X.antt", "pub use lib.D as DD\n"),
                ("src/D/K.antt", &format!("pub use {i}\n")),
            ],
        );
        stopped(&tree, "src/D/K.antt")
    });
    assert_eq!(deep, ["", ""]);
    // (with no `pub` the line is admitted, and opens nothing to an outsider)
    let tree = laid("use lib.X.DD.Open\n\nabbrev pub g : Type 1\ng = Open.y\n");
    assert_eq!(refused_in(&tree, &["D.K"], false), []);
    assert_ne!(stopped(&tree, "src/Z.antt"), "");
}

/// A path that comes, behind a row, to a child which the file may not name is told what a dotted name of a declaration is told there, and so the truth. `lib.D.K` does not stand
/// below `lib.D.H`, whose child `I` is private.
#[test]
fn a_barred_child_behind_a_row_is_told_as_in_a_term() {
    let said = |reader: &str| {
        let tree = Tree::new(
            "a-barred-child-behind-a-row",
            &[
                LIB,
                ("src/D.antt", "pub mod K\npub mod H\n"),
                ("src/D/H.antt", "mod I\n"),
                ("src/D/H/I.antt", Y),
                ("src/X.antt", "pub use lib.D as DD\n"),
                ("src/D/K.antt", reader),
            ],
        );
        match check_file(&tree, "src/D/K.antt").stopped {
            Some(stopped) => stopped.message.finding().to_string(),
            None => (refused_in(&tree, &["D.K"], false).into_iter())
                .map(|(_, why)| why)
                .collect(),
        }
    };
    let term = said("abbrev pub g : Type 1\ng = lib.X.DD.H.I.y\n");
    assert!(
        term.contains("`lib.D.H.I`") && term.contains("private"),
        "{term}"
    );
    for line in [
        "use lib.X.DD.H.I\n",
        "pub use lib.X.DD.H.I\n",
        "from lib.X.DD.H.I use y\n",
    ] {
        let line = said(line);
        assert!(line.contains("it wants `pub mod I` in `lib.D.H`"), "{line}");
    }
}

/// A file that stands below the module to which the way leads sees its private names, on a line, behind a name for the module and in a term.
#[test]
fn from_below_the_way_down_from_a_row_shows_the_private_names() {
    for (header, name) in [
        ("from lib.m.PP.B use hid\n", "hid"),
        ("use lib.m.PP.B as Z\n", "Z.hid"),
        ("use lib.m.PP as Z\n", "Z.B.hid"),
        ("", "lib.m.PP.B.hid"),
    ] {
        let text = format!("{header}\nabbrev pub t : Type 1\nt = {name}\n");
        let tree = Tree::new(
            "down-from-a-row-from-below",
            &[
                LIB,
                ("src/p.antt", "pub mod B\n"),
                (
                    "src/p/B.antt",
                    "pub mod K\n\nabbrev hid : Type 1\nhid = Type 0\n",
                ),
                ("src/m.antt", "pub use lib.p as PP\n"),
                ("src/p/B/K.antt", &text),
            ],
        );
        for cache in [false, true, true] {
            assert_eq!(refused_in(&tree, &["p.B.K"], cache), [], "{text}");
        }
    }
}

/// So too where the line's first name is one that another line brings.
#[test]
fn from_below_a_line_behind_a_nearer_first_name_sees_the_private_names() {
    for header in [
        "use lib.X as Z\nfrom Z.DD use p\n",
        "use lib.X\nfrom X.DD use p\n",
        "use lib.X as Z\nuse Z.DD as W\nfrom W use p\n",
    ] {
        let text = format!("{header}\nabbrev pub g : Type 1\ng = p\n");
        let tree = a_private_name_behind_a_row("behind-a-nearer-first-name", &text);
        for cache in [false, true, true] {
            assert_eq!(refused_in(&tree, &["D.K"], cache), [], "{text}");
        }
        assert!(
            check_file(&tree, "src/Out.antt").stopped.is_some(),
            "{text}"
        );
    }
}
