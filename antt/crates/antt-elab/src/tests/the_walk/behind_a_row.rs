// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! Down from a module that another passes on: a child behind a row, by whatever else the file names.

use super::*;

/// A module that is passed on is walked like the module itself: from `PP`, after `pub use lib.p as PP`, a path goes down to `lib.p`'s child by its `mod` line, and
/// the child is fetched for it. Whether the path is admitted does not hang on what else the file names. So it is in a term, on an `unfolding` line, in a
/// pattern and for the record of an `open`; from nothing, filling a cache and over it.
#[test]
fn a_path_goes_down_from_a_module_that_is_passed_on_whatever_else_the_file_names() {
    const CHILD: &str = "unfoldable pub x : Type 1\nx = Type 0\n\npub data Two : Type 0 where\n  ff tt : Two\n\n\
                         pub record Pair : Type 1 where\n  pub fst : Type 0\n";
    let mut refused = Vec::new();
    for (n, (header, pp)) in THROUGH_A_ROW.into_iter().enumerate() {
        let text = format!(
            "{header}abbrev pub t : Type 1\nt = {pp}.B.x\n\n\
             pub u : Type 1\nunfolding {pp}.B.x\nu = Type 0\n\n\
             pub flip : {pp}.B.Two → {pp}.B.Two\nflip {pp}.B.ff = {pp}.B.tt\nflip {pp}.B.tt = {pp}.B.ff\n\n\
             mod _ (r : {pp}.B.Pair) where\n  open r use fst\n\n  pub first : Type 0\n  first = fst\n"
        );
        for (k, reader) in beside_other_mentions(&text, "x").iter().enumerate() {
            let tree = passed_on_with_a_child(&format!("below-a-row-{n}-{k}"), CHILD, reader);
            for cache in [false, true, true] {
                refused.extend(
                    (refused_in(&tree, &["R"], cache).into_iter()).map(|r| (pp, k, cache, r)),
                );
            }
            let (_, modules) = roots_checked(&tree, &["R"], true);
            let taken = ["lib.R", "lib.m", "lib.p", "lib.p.B"].map(|m| (m.to_string(), true));
            assert_eq!(
                modules, taken,
                "{pp} {k}: each is taken from its checked file"
            );
            // (as the file that is checked by name, whose text is read at the end of the order)
            let file = check_file(&tree, "src/R.antt");
            assert!(file.accepted(), "{pp} {k}: {:?}", file.stopped);
        }
    }
    assert_eq!(refused, []);
}

/// What the checked file of a reader states of such a path: the name as it is written; or, if it begins at a qualifier that came through a row, with the line's path in the
/// qualifier's place, behind `package`. A later run asks the loader where that leads, and so has the child at load.
#[test]
fn a_checked_file_states_what_a_path_stands_for_behind_a_row() {
    let lines = |tag: &str, reader: &str| {
        let tree = passed_on_with_a_child(tag, X, reader);
        assert_eq!(refused_in(&tree, &["R"], true), [], "{reader}");
        header_lines(&tree, "lib.R", &["paths", "imports-written"])
    };
    assert_eq!(
        lines(
            "stated-q",
            "use lib.m.PP as Q2\n\nabbrev pub t : Type 1\nt = Q2.B.x\n"
        ),
        [
            "imports-written lib.m lib.m.PP.B..lib.p.B",
            "paths lib.m.PP.B.x 46 52 p"
        ]
    );
    assert_eq!(
        lines("stated-whole", "abbrev pub t : Type 1\nt = lib.m.PP.B.x\n"),
        [
            "imports-written lib.m lib.m.PP.B..lib.p.B",
            "paths lib.m.PP.B.x 26 38 w"
        ]
    );
    // (from a qualifier whose line names its module by `mod` lines the tree can follow the name as it is written)
    assert_eq!(
        lines(
            "stated-plain",
            "use lib.p as Q\n\nabbrev pub t : Type 1\nt = Q.B.x\n"
        ),
        ["imports-written lib.p lib.p.B", "paths Q.B.x 42 47 w"]
    );
    assert_eq!(
        lines(
            "stated-beside",
            "abbrev pub t : Type 1\nt = lib.m.PP.B.x\n\nabbrev pub u : Type 1\nu = lib.p.B.x\n"
        ),
        [
            "imports-written lib.m lib.m.PP.B..lib.p.B lib.p.B",
            "paths lib.m.PP.B.x 26 38 w lib.p.B.x 66 75 w"
        ]
    );
}

/// What a name stands for behind a row begins at the libraries, whatever the file's own header brings under the library's name.
#[test]
fn what_a_path_stands_for_behind_a_row_begins_at_the_libraries() {
    let reader = "use lib.m as lib\n\nabbrev pub t : Type 1\nt = lib.PP.B.x\n";
    let tree = passed_on_with_a_child("below-a-row-covered", X, reader);
    for cache in [false, true, true] {
        assert_eq!(refused_in(&tree, &["R"], cache), [], "cache: {cache}");
    }
}

/// A path may go through one row after another, with a child behind each. The walk needs the table of each child, so each is fetched, and not the last alone.
#[test]
fn a_path_goes_down_behind_each_of_several_rows() {
    for (n, (header, pp)) in THROUGH_A_ROW.into_iter().enumerate() {
        let reader = format!("{header}abbrev pub t : Type 1\nt = {pp}.B.RR.D.SS.E.x\n");
        let tree = Tree::new(
            &format!("rows-in-a-chain-{n}"),
            &[
                LIB,
                ("src/m.antt", "pub use lib.p as PP\n"),
                ("src/p.antt", "pub mod B\n"),
                ("src/p/B.antt", "pub use lib.q as RR\n"),
                ("src/q.antt", "pub mod D\n"),
                ("src/q/D.antt", "pub use lib.w as SS\n"),
                // (`w`, not `r`: on a filesystem that ignores case `src/r.antt` is the reader's `src/R.antt`)
                ("src/w.antt", "pub mod E\n"),
                ("src/w/E.antt", X),
                ("src/R.antt", &reader),
            ],
        );
        for cache in [false, true, true] {
            assert_eq!(refused_in(&tree, &["R"], cache), [], "{pp}, cache: {cache}");
        }
        assert_eq!(
            header_lines(&tree, "lib.R", &["imports-written"]),
            [
                "imports-written lib.m lib.m.PP.B..lib.p.B lib.m.PP.B.RR.D..lib.q.D lib.m.PP.B.RR.D.SS.E..lib.w.E"
            ],
            "{pp}"
        );
    }
}

/// Where the child cannot be had, the path is refused for the loader's reason, in the same words whether or not another declaration names the child by its own path: a child that needs the
/// reader, and a child whose `mod` line is not `pub`. So it is from nothing, filling a cache and over it.
#[test]
fn a_child_behind_a_row_that_cannot_be_had_is_refused_alike_whatever_else_the_file_names() {
    let of_t = |tree: &Tree| -> Vec<String> {
        let said = [false, true, true].map(|cache| {
            let all = refused_in(tree, &["R"], cache).into_iter();
            let of_t: Vec<String> = (all.filter(|(name, _)| name == "lib.R.t"))
                .map(|(_, why)| why)
                .collect();
            of_t
        });
        assert!(said[0] == said[1] && said[0] == said[2], "{said:?}");
        said[0].clone()
    };
    for (n, (header, pp)) in THROUGH_A_ROW.into_iter().enumerate() {
        let text = format!(
            "{header}abbrev pub base : Type 1\nbase = Type 0\n\nabbrev pub t : Type 1\nt = {pp}.B.x\n"
        );
        let [alone, _, beside_a_path] = beside_other_mentions(&text, "x");
        let said = [alone, beside_a_path].map(|reader| {
            let needs_the_reader = "from lib.R use base\n\nabbrev pub x : Type 1\nx = base\n";
            let tree = passed_on_with_a_child(&format!("cycle-{n}"), needs_the_reader, &reader);
            let in_a_cycle = of_t(&tree);
            let tree = passed_on_with_a_child(&format!("private-{n}"), X, &reader);
            std::fs::write(tree.path("src/p.antt"), "mod B\n").unwrap();
            [in_a_cycle, of_t(&tree)]
        });
        assert_eq!(said[0], said[1], "{pp}");
        let [in_a_cycle, private] = &said[0];
        assert!(
            in_a_cycle.len() == 1
                && in_a_cycle[0].contains(
                    "module `lib.m.PP.B`: import cycle: `lib.p.B` already needs this module, `lib.R`"
                ),
            "{pp}: {in_a_cycle:?}"
        );
        assert!(
            private.len() == 1
                && private[0].contains(
                    "module `lib.p.B` is private to `lib.p` and the modules below it: to be named from `lib.R` it wants `pub mod B` in `lib.p`"
                ),
            "{pp}: {private:?}"
        );
    }
}

/// A row that a glob brings is a row like any other: `lib.S` has `pub from lib.S.C use *`, and its child `C` passes `lib.p` on as `PP`. From `PP` a path goes down in a reader of `lib.S`, and in
/// `lib.S` itself, whose header does not show the name.
#[test]
fn a_path_goes_down_from_a_module_that_a_glob_passes_on() {
    for (n, (header, pp)) in [
        ("use lib.S.PP as Q2\n\n", "Q2"),
        ("use lib.S\n\n", "S.PP"),
        ("", "lib.S.PP"),
    ]
    .into_iter()
    .enumerate()
    {
        let text = format!("{header}abbrev pub t : Type 1\nt = {pp}.B.x\n");
        for (k, reader) in beside_other_mentions(&text, "x").iter().enumerate() {
            let tree = Tree::new(
                &format!("below-a-globs-row-{n}-{k}"),
                &[
                    LIB,
                    ("src/p.antt", "pub mod B\n"),
                    ("src/p/B.antt", X),
                    (
                        "src/S.antt",
                        "pub mod C\npub from lib.S.C use *\n\nabbrev pub s : Type 1\ns = PP.B.x\n",
                    ),
                    ("src/S/C.antt", "pub use lib.p as PP\n"),
                    ("src/R.antt", reader),
                ],
            );
            for cache in [false, true, true] {
                assert_eq!(
                    refused_in(&tree, &["R"], cache),
                    [],
                    "{reader}cache: {cache}"
                );
            }
        }
    }
}

/// A check over a cache says what a check from nothing says, after each edit that moves where such a path leads: the row comes to denote another module; the child's `mod` line loses its
/// `pub`, and gets it back; the child goes.
#[test]
fn a_path_behind_a_row_is_read_alike_over_a_cache_and_from_nothing_after_edits() {
    for (n, (header, pp)) in THROUGH_A_ROW.into_iter().enumerate() {
        let reader = format!("{header}abbrev pub t : Type 1\nt = {pp}.B.x\n");
        let tree = Tree::new(
            &format!("edits-below-a-row-{n}"),
            &[
                LIB,
                ("src/p.antt", "pub mod B\n"),
                ("src/p/B.antt", X),
                ("src/q.antt", "pub mod B\n"),
                ("src/q/B.antt", X),
                ("src/m.antt", "pub use lib.p as PP\n"),
                ("src/R.antt", &reader),
            ],
        );
        let both = |what: &str| {
            let warm = refused_in(&tree, &["R"], true);
            assert_eq!(warm, refused_in(&tree, &["R"], false), "{pp}: {what}");
            assert_eq!(
                warm,
                refused_in(&tree, &["R"], true),
                "{pp}: {what}, once more"
            );
            warm.len()
        };
        let needs = || header_lines(&tree, "lib.R", &["imports-written"]);
        assert_eq!(both("as laid"), 0);
        assert_eq!(
            needs(),
            ["imports-written lib.m lib.m.PP.B..lib.p.B"],
            "{pp}"
        );
        std::fs::write(tree.path("src/m.antt"), "pub use lib.q as PP\n").unwrap();
        assert_eq!(both("the row denotes another module"), 0);
        assert_eq!(
            needs(),
            ["imports-written lib.m lib.m.PP.B..lib.q.B"],
            "{pp}"
        );
        std::fs::write(tree.path("src/q.antt"), "mod B\n").unwrap();
        assert_eq!(both("the child is private"), 1);
        std::fs::write(tree.path("src/q.antt"), "pub mod B\n").unwrap();
        assert_eq!(both("the child is `pub` again"), 0);
        std::fs::write(tree.path("src/q.antt"), "").unwrap();
        std::fs::remove_file(tree.path("src/q/B.antt")).unwrap();
        assert_eq!(both("the child is gone"), 1);
    }
}

/// An item's member is named through a row into a library that the reader's does not declare, and the reader is taken from its checked file.
#[test]
fn an_items_member_is_named_through_a_row_into_a_library_that_is_not_declared() {
    let tree = Tree::new(
        "a-member-behind-a-row-undeclared",
        &[
            (
                "antt-project.json",
                r#"{"name": "app", "src": "app", "mounts": {"facade": "facade"}}"#,
            ),
            (
                "facade/antt-project.json",
                r#"{"name": "facade", "src": ".", "mounts": {"deep": "../deep"}}"#,
            ),
            ("deep/antt-project.json", r#"{"name": "deep", "src": "."}"#),
            ("deep/p.antt", "pub data R : Type 0 where\n  f : R\n"),
            ("facade/m.antt", "pub use deep.p as PP\n"),
            (
                "app/R.antt",
                "use facade.m.PP as Q2\n\npub w : Q2.R\nw = Q2.R.f\n\npub v : facade.m.PP.R\nv = facade.m.PP.R.f\n",
            ),
        ],
    );
    for cache in [false, true, true] {
        assert_eq!(refused_in(&tree, &["R"], cache), [], "cache: {cache}");
    }
    let (_, modules) = roots_checked(&tree, &["R"], true);
    assert!(
        modules.contains(&("app.R".to_string(), true)),
        "{modules:?}"
    );
}

/// Where the module that has the row is refused, a line that goes down from the row is refused for want of it.
#[test]
fn a_line_down_from_a_row_of_a_module_with_errors_is_refused() {
    let tree = passed_on_with_a_child("a-holder-with-errors", X, "from lib.m.PP.B use x\n");
    let holder = "pub use lib.p as PP\npub from lib.p use gone\n";
    std::fs::write(tree.path("src/m.antt"), holder).unwrap();
    let stopped = check_file(&tree, "src/R.antt").stopped;
    let said = stopped.map(|e| e.message.finding()).unwrap_or_default();
    assert!(said.starts_with("module `lib.m`: has errors"), "{said}");
}

/// The unfolding help writes a definition by the way through a module that passes its module on, where the file cannot write the module's own path. The line that it gives is
/// admitted. It gives none for a definition that the file may not unfold.
#[test]
fn the_unfolding_help_writes_a_definition_by_the_way_through_a_row() {
    for (path, mark, block, line) in [
        ("std.Opt.f", "unfoldable ", "", Some("unfolding std.Opt.f")),
        (
            "std.Opt.Map.g",
            "unfoldable ",
            "",
            Some("unfolding std.Opt.Map.g"),
        ),
        (
            "package.std.Opt.Map.g",
            "unfoldable ",
            "abbrev std : Type 1\nstd = Type 0\n\n",
            Some("unfolding package.std.Opt.Map.g"),
        ),
        ("std.Opt.Map.g", "", "", None),
    ] {
        let reader =
            |on_the_line: &str| format!("{block}q : {path} → Type 0\n{on_the_line}q x = x\n");
        let def = |name: &str| format!("{mark}pub {name} : Type 1\n{name} = Type 0\n");
        let tree = Tree::new(
            "the-help-through-a-row",
            &[
                (
                    "antt-project.json",
                    r#"{"name": "app", "src": "app", "mounts": {"std": "std"}}"#,
                ),
                (
                    "std/antt-project.json",
                    r#"{"name": "std", "src": ".", "mounts": {"core": "../core"}}"#,
                ),
                ("core/antt-project.json", r#"{"name": "core", "src": "."}"#),
                ("core/Opt.antt", &format!("pub mod Map\n\n{}", def("f"))),
                ("core/Opt/Map.antt", &def("g")),
                ("std/Lib.antt", "pub use core.Opt\n"),
                ("app/R.antt", &reader("")),
            ],
        );
        let file = check_file(&tree, "app/R.antt");
        let help = (file.decls.iter()).find_map(|d| d.unfolding_help.as_deref());
        assert_eq!(help.and_then(|h| h.line.as_deref()), line, "{path}");
        if let Some(line) = line {
            std::fs::write(tree.path("app/R.antt"), reader(&format!("{line}\n"))).unwrap();
            assert!(check_file(&tree, "app/R.antt").accepted(), "{line}");
        }
    }
}

/// `std` passes on a module and a type under one name, and the type has a member `f`, so `std.Opt.f` is that member. Neither a print, nor the `use` line under it, nor the unfolding
/// help writes the module's `f` so. They do while the type has no such member; over a cache as from nothing.
#[test]
fn an_item_is_not_written_by_a_path_that_a_member_covers() {
    let tree = Tree::new(
        "covered-behind-a-row",
        &[
            (
                "antt-project.json",
                r#"{"name": "app", "src": "app", "mounts": {"std": "std"}}"#,
            ),
            (
                "std/antt-project.json",
                r#"{"name": "std", "src": ".", "mounts": {"core": "../core"}}"#,
            ),
            ("core/antt-project.json", r#"{"name": "core", "src": "."}"#),
            ("core/Rec.antt", ""),
            ("core/Opt.antt", "unfoldable pub f : Type 1\nf = Type 0\n"),
            (
                "core/Top.antt",
                "from core.Opt use f\n\nabbrev pub h : Type 1\nh = f\n",
            ),
            ("std/Lib.antt", ""),
            ("app/R.antt", "q : std.Top.h → Type 0\nq x = x\n"),
        ],
    );
    let std = "pub use core.Opt\npub from core.Rec use Opt\npub use core.Top\n";
    std::fs::write(tree.path("std/Lib.antt"), std).unwrap();
    for (member, written) in [
        ("g", Some("std.Opt.f")),
        ("f", None),
        ("g", Some("std.Opt.f")),
    ] {
        let rec = format!("pub data Opt : Type 0 where\n  {member} : Opt\n");
        std::fs::write(tree.path("core/Rec.antt"), rec).unwrap();
        let told = [true, false, true].map(|cache| refused_in(&tree, &["R"], cache));
        assert!(told[0] == told[1] && told[0] == told[2], "{told:?}");
        let file = check_file(&tree, "app/R.antt");
        let help = (file.decls.iter()).find_map(|d| d.unfolding_help.as_deref());
        let line = written.map(|path| format!("unfolding {path}"));
        assert_eq!(help.and_then(|h| h.line.clone()), line, "{member}");
        let words = format!("{:?}", told[0]);
        let line = words.contains("from std.Opt use f");
        assert_eq!(line, written.is_some(), "{words}");
        assert!(line || !words.contains("std.Opt.f"), "{words}");
    }
}

/// A text that writes its own `use` lines names such an item behind another name for the module.
#[test]
fn a_shared_normal_form_names_a_covered_item_behind_another_name_for_its_module() {
    const S: &str = "pub s : std.Top.h\ns = std.Top.v\n";
    let tree = Tree::new(
        "covered-and-shared",
        &[
            (
                "antt-project.json",
                r#"{"name": "app", "src": "app", "mounts": {"std": "std"}}"#,
            ),
            (
                "std/antt-project.json",
                r#"{"name": "std", "src": ".", "mounts": {"core": "../core"}}"#,
            ),
            ("core/antt-project.json", r#"{"name": "core", "src": "."}"#),
            ("core/Rec.antt", "pub data Opt : Type 0 where\n  f : Opt\n"),
            ("core/Opt.antt", "pub data f : Type 0 where\n  mkf : f\n"),
            (
                "core/Top.antt",
                "from core.Opt use f, mkf\n\nabbrev pub h : Type 0\nh = f\n\nabbrev pub v : f\nv = mkf\n",
            ),
            (
                "std/Lib.antt",
                "pub use core.Opt\npub from core.Rec use Opt\npub use core.Top\n",
            ),
            ("app/S.antt", S),
        ],
    );
    let path = tree.path("app/S.antt");
    let text = antt_terms::with_large_stack(move |stack| {
        let file = crate::session::check_path(&path, S, opts(stack));
        (file.normal_form_shared("s", S, stack).ok()).map(|shared| shared.text)
    });
    let text = text.expect("it is printed");
    assert!(text.contains("use std.Opt as Opt'\n"), "{text}");
    // (and the type that shares the module's name is written by that name)
    std::fs::write(tree.path("app/S.antt"), "t : std.Opt\nt = Type 0\n").unwrap();
    let said = format!("{:?}", refused_in(&tree, &["S"], false));
    assert!(
        said.contains("expected type `Opt`") && said.contains("add: from std use Opt)"),
        "{said}"
    );
    let pasted = "from std use Opt\n\nt : Opt → std.Opt\nt x = x\n";
    std::fs::write(tree.path("app/S.antt"), pasted).unwrap();
    assert_eq!(refused_in(&tree, &["S"], false), []);
}
