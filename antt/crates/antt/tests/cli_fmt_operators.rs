// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! `antt fmt` breaks a long line at its loosest operator, and reads the fixities off the modules that the file's `use` lines name.

mod common;

use antt_elab::session::operators::Operator;
use antt_terms::native::{NativeExtension, NativeModule, NativeRegistry, NativeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const OPS: &str = "infixl 6 ◌+◌\npub ◌+◌ : A\n\ninfixl 7 ◌*◌\npub ◌*◌ : A\n\npub data L : Type 0 where\n  infixr 5 ◌∷◌\n  ◌∷◌ : A\n\npub record R : Type 0 where\n  infixr 1 ◌∗◌\n  pub ◌∗◌ : A\n";

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = option_env!("CARGO_TARGET_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(format!("antt-fmt-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (file, text) in files {
        let file = dir.join(file);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        std::fs::write(file, text).expect("a file");
    }
    dir
}

/// The signs that lead lines in the layout of a long term `a first b second c` under `header`, written to `file`; or what antt says.
fn leading(
    dir: &Path,
    file: &str,
    header: &str,
    first: &str,
    second: &str,
) -> Result<String, String> {
    let [a, b, c] = ["a", "b", "c"].map(|name| name.repeat(40));
    let text = format!("{header}\nx = {a} {first} {b} {second} {c}\n");
    std::fs::write(dir.join(file), &text).expect("a file");
    let out = Command::new(common::antt_program())
        .args(["fmt", "--stdout"])
        .arg(dir.join(file))
        .output()
        .expect("antt runs");
    let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if !out.status.success() {
        assert_eq!(out.status.code(), Some(1));
        return Err(said(&out.stderr));
    }
    let laid_out = said(&out.stdout);
    let heads = (laid_out.lines()).filter_map(|line| line.split_whitespace().next());
    Ok(heads
        .filter(|head| [first, second].contains(head))
        .collect())
}

#[test]
fn fixities_are_read_off_the_modules_that_the_header_names() {
    let dir = project(
        "operators",
        &[
            ("antt-project.json", r#"{"name": "l"}"#),
            (
                "src/Lib.antt",
                "pub mod Ops\npub mod Pass\npub mod Round\npub mod Other\npub mod Set\npub mod Named\npub mod Shares\nmod Use\n",
            ),
            ("src/Other.antt", "infixl 9 ◌+◌\npub ◌+◌ : A\n"),
            (
                "src/Set.antt",
                "mod Broken\nmod Ops\npub from Broken use *\npub from Ops use *\n",
            ),
            ("src/Set/Broken.antt", "x = (\n"),
            ("src/Set/Ops.antt", OPS),
            ("src/Ops.antt", OPS),
            ("src/Pass.antt", "pub from l.Ops use ◌+◌ as ◌⊕◌, ◌*◌\n"),
            ("src/Round.antt", "pub from l.Round use *\n\npub ◌⊙◌ : A\n"),
            (
                "src/Named.antt",
                "pub from l.Ops A use sep as ◌⋆◌\n\ninfixr 0 ◌⋆◌\n",
            ),
            (
                "src/Shares.antt",
                "from l.Ops use ◌∷◌\n\npub data V : Type 0 where\n  ◌∷◌ : A\n",
            ),
            ("beside/keep", ""),
        ],
    );
    let both = "from l.Ops use ◌+◌, ◌*◌";
    for (file, header, first, second, lead) in [
        ("src/Use.antt", both, "+", "*", "+"),
        ("src/Use.antt", both, "*", "+", "+"),
        ("src/Use.antt", "from l.Pass use ◌⊕◌, ◌*◌", "*", "⊕", "⊕"),
        (
            "src/Use.antt",
            "from l.Pass use ◌⊕◌ as ◌&◌, ◌*◌",
            "*",
            "&",
            "&",
        ),
        ("src/Use.antt", "from l.Ops use ◌+◌, L.◌∷◌", "+", "∷", "∷"),
        ("src/Use.antt", "from l.Ops use ◌+◌, R.◌∗◌", "+", "∗", "∗"),
        (
            "src/Lib.antt",
            "from l.Ops use *\npub mod Ops",
            "*",
            "+",
            "+",
        ),
        // (a leaf covers what a glob brings; a module that cannot be read does not hide what the one beside it declares)
        (
            "src/Lib.antt",
            "from Other use *\nfrom Ops use ◌+◌, ◌*◌\nmod Other\nmod Ops",
            "*",
            "+",
            "+",
        ),
        ("src/Use.antt", "from l.Set use ◌+◌, ◌*◌", "*", "+", "+"),
        // (a constructor that shares its name with one that its module's header brings has that one's fixity)
        (
            "src/Use.antt",
            "from l.Shares use V.◌∷◌\nfrom l.Ops use ◌+◌",
            "+",
            "∷",
            "∷",
        ),
        (
            "src/Lib.antt",
            "from Shares use *\nfrom Ops use ◌+◌\nmod Shares\nmod Ops",
            "+",
            "∷",
            "∷",
        ),
        // (a module states the fixity of what it passes on as an operator)
        (
            "src/Use.antt",
            "from l.Named use ◌⋆◌\nfrom l.Ops use ◌+◌",
            "+",
            "⋆",
            "⋆",
        ),
        (
            "src/Lib.antt",
            "from Named use *\nfrom Ops use ◌+◌\nmod Named\nmod Ops",
            "+",
            "⋆",
            "⋆",
        ),
        (
            "src/Use.antt",
            "from Prim.Native.Nat use ◌+◌, ◌*◌",
            "*",
            "+",
            "+",
        ),
        (
            "src/Use.antt",
            "use Prim.Native.Nat as N\nfrom N use ◌+◌, ◌*◌",
            "*",
            "+",
            "+",
        ),
        // (one with no fixity is broken last; what no line brings is an argument)
        (
            "src/Use.antt",
            "from l.Ops use ◌*◌\nfrom l.Round use ◌⊙◌",
            "⊙",
            "*",
            "*",
        ),
        (
            "src/Use.antt",
            "from l.Ops use ◌*◌\nfrom l.Round use *",
            "+",
            "*",
            "*",
        ),
        // (no `mod` line leads to the file; it lies outside the sources)
        ("src/New.antt", both, "*", "+", "+"),
        ("beside/Part.antt", both, "*", "+", "+"),
    ] {
        let lib = std::fs::read(dir.join("src/Lib.antt")).expect("the root");
        let found = leading(&dir, file, header, first, second);
        assert_eq!(found.as_deref(), Ok(lead), "{file}: {header}");
        std::fs::write(dir.join("src/Lib.antt"), lib).expect("the root");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_line_may_begin_at_a_name_that_another_line_brings() {
    let dir = project(
        "through",
        &[
            ("antt-project.json", r#"{"name": "l"}"#),
            (
                "src/Lib.antt",
                "pub mod Ops\npub mod R\npub mod Row\npub mod Pass\npub mod Both\npub mod Top\npub mod Anew\nmod Use\n",
            ),
            ("src/Ops.antt", OPS),
            (
                "src/R.antt",
                "infixl 9 ◌∗◌\npub ◌∗◌ : A\n\ninfixl 2 ◌⊙◌\npub ◌⊙◌ : A\n",
            ),
            ("src/Row.antt", "pub use l.Ops as O\n"),
            ("src/Pass.antt", "from l.Ops use R\npub from R use ◌∗◌\n"),
            ("src/Both.antt", "pub use l.R\npub from l.Ops use R\n"),
            ("src/Anew.antt", "pub from l.Ops use L, L.◌∷◌ as ◌*◌\n"),
            (
                "src/Top.antt",
                "infixl 9 ◌⊙◌\npub ◌⊙◌ : A\n\npub record R : Type 0 where\n  pub x : A\n",
            ),
        ],
    );
    for (header, sign) in [
        ("from l.Ops use ◌+◌, R\nfrom R use ◌∗◌", "∗"),
        ("from l.Ops use ◌+◌, R as Q\nfrom Q use ◌∗◌ as ◌&◌", "&"),
        ("from l.Ops use ◌+◌, L\nfrom L use ◌∷◌", "∷"),
        ("from l.Ops use ◌+◌\nfrom l.Anew use L\nfrom L use ◌*◌", "*"),
        ("from l.Ops use ◌+◌\nfrom l.Pass use ◌∗◌", "∗"),
        ("use l.Row.O\nfrom O use ◌+◌, R.◌∗◌", "∗"),
        // (a record and a module under one name: the record's field comes first, and what the record lacks is the module's)
        ("use l.R\nfrom l.Ops use ◌+◌, R\nfrom R use ◌∗◌", "∗"),
        ("from l.Ops use ◌+◌\nfrom l.Both use R\nfrom R use ◌∗◌", "∗"),
        ("from l.Ops use ◌+◌\nfrom l.Both use R\nfrom R use ◌⊙◌", "⊙"),
        (
            "use l.R\nfrom l.Ops use ◌+◌\nfrom l.Top use R\nfrom R use ◌⊙◌",
            "⊙",
        ),
    ] {
        let found = leading(&dir, "src/Use.antt", header, "+", sign);
        assert_eq!(found.as_deref(), Ok(sign), "{header}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_is_refused_where_an_operators_module_cannot_be_read() {
    let dir = project(
        "unread",
        &[
            ("p/antt-project.json", r#"{"name": "l"}"#),
            (
                "p/src/Lib.antt",
                "pub mod Gone\npub mod Broken\npub mod Far\npub mod Odd\npub mod Above\n",
            ),
            ("p/src/Odd.antt", "from a/b use syntax ⟦◌⟧, ◌+◌\n"),
            ("p/src/Above/Broken.antt", "x = (\n"),
            ("p/src/Above/Passes.antt", "pub from l.Broken use ◌+◌\n"),
            ("p/src/Broken.antt", "x = (\n"),
            (
                "p/src/Far.antt",
                "pub from l.Nowhere use ◌+◌\npub from l.Far use ◌⊙◌\n",
            ),
            ("alone/keep", ""),
        ],
    );
    for (file, header, names) in [
        ("p/src/Use.antt", "from l.Gone use ◌+◌", "Gone"),
        ("p/src/Use.antt", "from l.Broken use ◌+◌", "l.Broken:"),
        (
            "p/src/Use.antt",
            "from l.Far use ◌+◌",
            "ends at `Nowhere.◌+◌` in `l`",
        ),
        (
            "p/src/Use.antt",
            "from l.Far use ◌⊙◌ as ◌+◌",
            "`l.Far` declares no `◌⊙◌`",
        ),
        ("p/src/Use.antt", "from other.M use ◌+◌", "other"),
        ("alone/Use.antt", "from l.Ops use ◌+◌", "antt-project.json"),
        ("p/src/Use.antt", "from l.Odd use ◌+◌", "module `a/b`"),
        (
            "p/src/Use.antt",
            "from Prim.Derive use ◌+◌",
            "`Prim.Derive` declares no `◌+◌`",
        ),
        (
            "p/src/Use.antt",
            "from Prim.Native.Nope use ◌+◌",
            "ships a module `Prim.Native.Nope`",
        ),
        (
            "p/src/Use.antt",
            "from Prim.Native use ◌+◌",
            "`Prim.Native.◌+◌` (line 1): that is a module's path",
        ),
        // (a glob does not show what it brings)
        (
            "p/src/Above.antt",
            "mod Broken\nfrom Broken use *",
            "the glob of `Broken` (line 2): l.Above.Broken:",
        ),
        (
            "p/src/Above.antt",
            "mod Gone\nfrom Gone use *",
            "the glob of `Gone`",
        ),
        (
            "p/src/Above.antt",
            "mod Passes\nfrom Passes use *",
            "the glob of `Passes` (line 2): l.Broken:",
        ),
    ] {
        let said = leading(&dir, file, header, "+", "*").expect_err(header);
        assert!(
            said.contains("not formatted") && said.contains(names),
            "{said}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_module_is_not_needed_where_the_text_can_use_no_operator_from_there() {
    let dir = project(
        "not-needed",
        &[
            ("p/antt-project.json", r#"{"name": "l"}"#),
            ("p/src/Lib.antt", "pub mod Broken\npub mod Above\n"),
            ("p/src/Broken.antt", "x = (\n"),
            ("p/src/Above/Broken.antt", "x = (\n"),
            ("p/src/Above/Passes.antt", "pub from l.Broken use ◌⊙◌\n"),
            ("alone/keep", ""),
        ],
    );
    for (file, header) in [
        ("alone/Use.antt", "from l.Ops use f"),
        ("alone/Use.antt", "from l.Ops use ◌⊙◌"),
        ("p/src/Use.antt", "from l.Broken use ◌⊙◌, ◌+◌ as ◌⊕◌"),
        ("p/src/Above.antt", "mod Passes\nfrom Passes use *"),
        // (a glob of a module that is not below the file's own brings nothing)
        ("alone/Use.antt", "from l use *"),
        ("p/src/Use.antt", "from l.Broken use *"),
        ("p/src/Above.antt", "mod Broken\nfrom l.Broken use *"),
        ("p/src/Use.antt", "from Prim.Derive use *"),
        ("p/src/Use.antt", "from Prim.Native use *"),
        ("p/src/Use.antt", "from Prim.Native.Nat use *"),
        ("p/src/Use.antt", "from Prim.Native.Nope use *"),
    ] {
        let found = leading(&dir, file, header, "+", "*");
        assert_eq!(found.as_deref(), Ok(""), "{header}");
    }
    // (a line below the header that cannot be followed)
    let late = "mod _ where\n  from l.Broken use ◌+◌\n  y : A\n";
    let found = leading(&dir, "p/src/Use.antt", late, "+", "*");
    assert_eq!(found.as_deref(), Ok("+"));
    let above = dir.join("p/src/Above.antt");
    std::fs::write(&above, "mod  Broken\npub from Broken use *\n").expect("a file");
    let status = (Command::new(common::antt_program()).arg("fmt"))
        .arg(&above)
        .status();
    assert!(status.expect("antt runs").success());
    let laid_out = std::fs::read_to_string(above).expect("a file");
    assert_eq!(laid_out, "mod Broken\npub from Broken use *\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_of_another_edition_is_refused_though_it_needs_no_module() {
    let mounts = r#"{"name": "m", "mounts": {"l": "../l"}}"#;
    let dir = project(
        "edition",
        &[
            ("l/antt-project.json", r#"{"name": "l", "edition": "2"}"#),
            ("m/antt-project.json", mounts),
            ("comment/antt-project.json", "// a later form\n{}"),
        ],
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink("../l/Use.antt", dir.join("m/Link.antt")).expect("a link");
    for (file, why) in [
        ("l/Use.antt", "edition \"2\""),
        #[cfg(unix)]
        ("m/Link.antt", "edition \"2\""),
        ("comment/Use.antt", "not valid JSON"),
    ] {
        let said = leading(&dir, file, "", "+", "*").expect_err(file);
        assert!(
            said.contains("not formatted") && said.contains(why),
            "{said}"
        );
    }
    assert_eq!(leading(&dir, "m/Use.antt", "", "+", "*").as_deref(), Ok(""));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_operator_behind_its_module_is_known_by_its_first_part() {
    let dir = project(
        "behind",
        &[
            ("antt-project.json", r#"{"name": "l"}"#),
            ("src/Lib.antt", "pub mod Ops\npub mod Broken\npub mod Re\n"),
            (
                "src/Re.antt",
                "pub use l.Ops as Z\n\nbig : A\n\ninfix 1 big◌\npub big◌ : A\n",
            ),
            ("src/Ops.antt", OPS),
            ("src/Broken.antt", "x = (\n"),
        ],
    );
    let found = leading(&dir, "src/Use.antt", "use l.Ops", "Ops.*", "Ops.+");
    assert_eq!(found.as_deref(), Ok("Ops.+"));
    let header = "use l.Broken\nuse l.Ops\nuse l.Re\n\ndata L : Type 0 where\n  infixr 5 ◌∷◌\n  [] : L\n  ◌∷◌ : A\n\n";
    for (term, laid_out) in [
        ("a Ops.+ b ∷ []", "a Ops.+ b ∷ []"),
        ("a Broken.x b ∷ []", "a Broken.x b ∷ []"),
        ("Ops.f Broken.x ∷ []", "Ops.f Broken.x ∷ []"),
        ("Broken.x ∷ Ops.f a ∷ []", "[ Broken.x, Ops.f a ]"),
        ("a Re.Z.+ b ∷ []", "a Re.Z.+ b ∷ []"),
        ("Re.big a ∷ []", "Re.big a ∷ []"),
        ("a Ops.+ (b)", "a Ops.+ (b)"),
        ("Ops.f (b)", "Ops.f b"),
        // (a field of a value, and a path that leads nowhere for now)
        ("r.f r ∷ []", "[ r.f r ]"),
        ("gone.f r ∷ []", "gone.f r ∷ []"),
    ] {
        let file = dir.join("src/Use.antt");
        std::fs::write(&file, format!("{header}x = {term}\n")).expect("a file");
        let out = (Command::new(common::antt_program()).args(["fmt", "--stdout"]))
            .arg(&file)
            .output()
            .expect("antt runs");
        let out = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(out, format!("{header}x = {laid_out}\n"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Below the section the name is the library's again.
#[test]
fn a_name_that_a_section_brings_may_be_a_librarys_too() {
    let root = "pub mod A\npub mod M\n\ninfixr 2 neg◌\npub neg◌ : A\n";
    let list = "data L : Type 0 where\n  infixr 5 ◌∷◌\n  [] : L\n  ◌∷◌ : A\n\n";
    for (name, laid) in [("l", "l.neg [] ∷ []"), ("q", "[ q.neg [] ]")] {
        let text = format!(
            "{list}mod _ where\n  use l.A tt as {name}\n\n  z : A\n\ny = {name}.neg [] ∷ []\n"
        );
        let files = [
            ("antt-project.json", r#"{"name": "l"}"#),
            ("src/Lib.antt", root),
            ("src/A.antt", "mod A (u : A) where\n\npub v : A\n"),
            ("src/M.antt", &text),
        ];
        let dir = project("section", &files);
        let mut fmt = Command::new(common::antt_program());
        let out = (fmt.args(["fmt", "--stdout"]).arg(dir.join("src/M.antt"))).output();
        let out = String::from_utf8(out.expect("antt runs").stdout).expect("text");
        assert!(out.ends_with(&format!("y = {laid}\n")), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// It may be the text of any module, through a link.
#[test]
fn nothing_is_sure_for_a_file_outside_the_sources() {
    let list = "pub data L : Type 0 where\n  infixr 5 ◌∷◌\n  [] : L\n  ◌∷◌ : A\n";
    for (header, term, laid) in [
        ("mod X\nfrom X use [], ◌∷◌\n", "[] ∷ [] ∷ []", "[ [], [] ]"),
        (&format!("mod X\n\n{list}"), "X.neg [] ∷ []", "[ X.neg [] ]"),
    ] {
        let text = format!("{header}\ny = {term}\n");
        let files = [
            ("antt-project.json", r#"{"name": "l"}"#),
            ("src/Lib.antt", &text),
            ("src/X.antt", list),
            ("beside/M.antt", &text),
        ];
        let dir = project("astray", &files);
        for (file, laid) in [("src/Lib.antt", laid), ("beside/M.antt", term)] {
            let mut fmt = Command::new(common::antt_program());
            let out = (fmt.args(["fmt", "--stdout"]).arg(dir.join(file))).output();
            let out = String::from_utf8(out.expect("antt runs").stdout).expect("text");
            assert!(out.ends_with(&format!("y = {laid}\n")), "{file}: {out}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn the_editor_formats_as_antt_fmt_does_and_says_why_it_does_not() {
    use antt_ide::FrontEnd;
    let dir = project(
        "editor",
        &[
            ("antt-project.json", r#"{"name": "l"}"#),
            ("src/Lib.antt", "pub mod Broken\n"),
            ("src/Broken.antt", "x = (\n"),
        ],
    );
    let path = dir.join("src/Use.antt").display().to_string();
    let [a, b, c] = ["a", "b", "c"].map(|name| name.repeat(40));
    antt_terms::with_large_stack(move |stack| {
        let registry = NativeRegistry::new(antt_native::ALL);
        let surface =
            antt_elab::ide::Surface::on_stack(stack).with_natives(NativeSet::none_of(registry));
        let under =
            |header: &str| surface.format(&path, &format!("{header}\nx = {a} * {b} + {c}\n"));
        let header = "from Prim.Native.Nat use ◌*◌, ◌+◌";
        let laid_out = format!("{header}\n\nx =\n    {a} * {b}\n    + {c}\n");
        assert_eq!(under(header), Ok(Some(laid_out)));
        let why = under("from l.Broken use ◌+◌").expect_err("it cannot be read");
        assert!(why.contains("`l.Broken.◌+◌` (line 1): l.Broken:"), "{why}");
        assert_eq!(under("y = ("), Ok(None));
    });
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_editor_formats_a_text_by_its_own_lines_and_not_by_those_on_disk() {
    use antt_elab::ide::Surface;
    use antt_ide::FrontEnd;
    let list = |how: &str| {
        format!("pub data L : Type 0 where\n  {how} 5 ◌∷◌\n  [] : L\n  ◌∷◌ : L → L → L\n")
    };
    let (chain, listed) = ("y = [] ∷ [] ∷ []\n", "y = [ [], [] ]\n");
    let child = "pub mod W\npub mod X\nfrom X use [], ◌∷◌\n\n";
    // (`Via` goes through a row of the text's)
    let row = "mod Via\npub use l.F.X as R\nfrom Via use [], ◌∷◌\npub mod W\npub mod X\n\n";
    let other_row = row.replace("F.X", "F.W");
    for (header, on_disk) in [
        (child, Some("pub mod W\npub use l.F.W as X\n")),
        (child, Some("pub mod W\n")),
        (child, None),
        (row, Some(&*other_row)),
    ] {
        for (w, x, laid) in [("infixr", "infixl", chain), ("infixl", "infixr", listed)] {
            let files = [
                ("antt-project.json", r#"{"name": "l"}"#),
                ("src/Lib.antt", "pub mod F\n"),
                ("src/F/W.antt", &list(w)),
                ("src/F/X.antt", &list(x)),
                ("src/F/Via.antt", "pub from l.F.R use [], ◌∷◌\n"),
            ];
            let dir = project("unsaved", &files);
            let path = dir.join("src/F.antt");
            (on_disk.iter()).for_each(|it| std::fs::write(&path, it).expect("a file"));
            let (path, text) = (path.display().to_string(), format!("{header}{chain}"));
            let all = antt_terms::with_large_stack(move |stack| {
                let hosts = Box::new(antt_elab::session::resolver_for);
                let both = [
                    Surface::on_stack(stack),
                    Surface::on_stack(stack).with_resolver(hosts),
                ];
                both.map(|it| it.format(&path, &text))
            });
            let is_laid =
                |it: &Result<Option<String>, _>| matches!(it, Ok(Some(it)) if it.ends_with(laid));
            assert!(all.iter().all(is_laid), "{on_disk:?}: {all:?}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

#[test]
fn a_child_of_a_native_extensions_module_declares_operators_too() {
    #[derive(Debug)]
    struct Ships;
    impl NativeExtension for Ships {
        fn name(&self) -> &'static str {
            "ships"
        }
        fn summary(&self) -> &'static str {
            "binds nothing"
        }
        fn module(&self) -> Option<NativeModule> {
            Some(NativeModule {
                name: "Prim.Native.Ships",
                source: "",
            })
        }
        fn children(&self) -> &'static [NativeModule] {
            &[NativeModule {
                name: "Prim.Native.Ships.ops",
                source: OPS,
            }]
        }
    }
    let brought = antt_elab::session::operators::brought(
        "Main",
        "from Prim.Native.Ships.ops use ◌*◌\n\nx = a * b\n",
        &mut antt_elab::session::NoModules,
        NativeSet::none_of(NativeRegistry::new(&[&Ships])),
        antt_terms::StackBudget::UNLIMITED,
    );
    let (name, fixity) = brought.expect("it is read").swap_remove(0);
    assert_eq!((&*name, fixity.map(|f| f.level)), ("◌*◌", Some(7)));
}

#[test]
fn a_hosts_use_trees_bring_operators_too() {
    let dir = project(
        "leaves",
        &[
            ("antt-project.json", r#"{"name": "l"}"#),
            ("src/Lib.antt", "pub mod Ops\n"),
            ("src/Ops.antt", OPS),
        ],
    );
    let stack = antt_terms::StackBudget::UNLIMITED;
    let src = "ghost use l.Ops.{◌+◌ as ◌⊕◌, R.◌∗◌, L};";
    let at = antt_elab::span::Span::new(10, src.len() - 1);
    let leaves = antt_elab::plugin::use_tree_at(src, at, stack).expect("a tree");
    let (root, mut resolve) =
        antt_elab::session::resolver_for(&dir.join("src/Lib.antt"), stack).expect("a module");
    let brought = antt_elab::session::operators::brought_by_leaves(
        &root,
        &leaves,
        &mut *resolve,
        Default::default(),
        stack,
    );
    let levels = |(name, fixity): &Operator| (name.clone(), fixity.map(|f| f.level));
    let brought: Vec<_> = brought.expect("all are read").iter().map(levels).collect();
    assert_eq!(
        brought[..2],
        [("◌⊕◌".to_string(), Some(6)), ("◌∗◌".to_string(), Some(1))]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A flag counts wherever it stands, and one that `antt fmt` does not know stops it before a file is written.
#[test]
fn a_flag_behind_the_file_leaves_the_file_alone() {
    let text = "x  =  y\n";
    let dir = project("flags", &[("A.antt", text)]);
    for (flags, status) in [(&["--check"][..], 1), (&["--stdout"], 0), (&["-j", "2"], 2)] {
        let out = Command::new(common::antt_program())
            .arg("fmt")
            .arg(dir.join("A.antt"))
            .args(flags)
            .output()
            .expect("antt runs");
        assert_eq!(out.status.code(), Some(status), "{flags:?}");
        let left = std::fs::read_to_string(dir.join("A.antt")).expect("readable");
        assert_eq!(left, text, "{flags:?}");
    }
}

/// A core file has another lexer, so the layout of surface text could turn its code into comment.
#[test]
fn a_core_file_is_left_alone() {
    let text = "f : (A : Type 0) → A →-- c\n  A\nf = λ A x. x\n";
    let dir = project("core", &[("A.core.antt", text)]);
    let out = Command::new(common::antt_program())
        .arg("fmt")
        .arg(dir.join("A.core.antt"))
        .output()
        .expect("antt runs");
    assert_eq!(out.status.code(), Some(1));
    let left = std::fs::read_to_string(dir.join("A.core.antt")).expect("readable");
    assert_eq!(left, text);
}

#[test]
fn a_plain_name_that_a_line_renames_to_an_operator_has_no_fixity() {
    let files = [
        ("antt-project.json", r#"{"name": "l"}"#),
        ("src/Lib.antt", "mod Ops\n"),
        ("src/Ops.antt", "infixl 6 ◌+◌\npub ◌+◌ : A\n\npub s : A\n"),
        ("src/Mid.antt", "pub from l.Ops use ◌+◌ as plus\n"),
        ("src/Tight.antt", "infixl 7 ◌*◌\npub ◌*◌ : A\n"),
    ];
    let dir = project("renamed", &files);
    let header = "from Ops use ◌+◌, s as ◌⊕◌\nmod Ops";
    let leads = leading(&dir, "src/Lib.antt", header, "⊕", "+");
    assert_eq!(leads.as_deref(), Ok("+"));
    // (an operator keeps its fixity through a plain name)
    let header = "from Mid use plus as ◌⊕◌\nfrom Tight use ◌*◌\npub mod Ops\nmod Mid\nmod Tight";
    let leads = leading(&dir, "src/Lib.antt", header, "*", "⊕");
    assert_eq!(leads.as_deref(), Ok("⊕"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_chain_is_a_list_only_if_its_operator_is_sure_to_associate_to_the_right() {
    const FIELD: &str = "record S : Type 0 where\n  infixr 5 ◌∷◌\n  ◌∷◌ : A\n";
    const DATA: &str = "data T : Type 0 where\n  [] : T\n  ◌∷◌ ◌++◌ : T → T → T\n";
    let passes = "pub from l.Tree use T, [], ◌∷◌\n";
    let (items, members) = ("from Mid use [], ◌∷◌\n", "from Mid use T.[], T.◌∷◌\n");
    // the lines of `Tree` that give the list, and those that leave the chain
    let plain = ["infixr 5 ◌∷◌\n", "infixl 5 ◌∷◌\n"];
    let marked = [plain[0], "infixl 5 ◌«∷»◌\n"].map(|it| format!("{it}{FIELD}"));
    let beside = plain.map(|it| format!("{it}{FIELD}"));
    let renamed = ["infixr 5 ◌∷◌ ◌++◌\n", "infixr 5 ◌∷◌\ninfixl 5 ◌++◌\n"];
    let section = "mod _ (◌∷◌ : A) where\n  infixr 5 ◌∷◌\n  y : A\n";
    let layout = |header: &str, mid: &str, lines: &str| {
        let root = format!("mod Mid\npub mod Tree\n{header}x = [] ∷ [] ∷ []\n");
        let files = [
            ("antt-project.json", r#"{"name": "l"}"#),
            ("src/Lib.antt", &root),
            ("src/Mid.antt", mid),
            ("src/Mid/Hidden.antt", &format!("{}{DATA}", plain[0])),
            ("src/Mid/Kid.antt", passes),
            ("src/Tree.antt", &format!("{lines}pub {DATA}")),
        ];
        let dir = project("chain", &files);
        let mut fmt = Command::new(common::antt_program());
        let out = (fmt.args(["fmt", "--stdout"]).arg(dir.join("src/Lib.antt"))).output();
        let _ = std::fs::remove_dir_all(&dir);
        String::from_utf8(out.expect("antt runs").stdout).expect("text")
    };
    let (list, chain) = ("x = [ [], [] ]\n", "x = [] ∷ [] ∷ []\n");
    for (header, mid, lines) in [
        (items, passes.to_string(), plain),
        (items, passes.to_string(), beside.each_ref().map(|it| &**it)),
        (items, passes.to_string(), marked.each_ref().map(|it| &**it)),
        (items, format!("{passes}{FIELD}"), plain),
        (items, format!("{passes}{section}"), plain),
        (&format!("{items}{FIELD}"), passes.to_string(), plain),
        // (its own constructors share their names with those that it brings)
        (
            items,
            format!("from l.Tree use [], ◌∷◌\npub {DATA}{FIELD}"),
            plain,
        ),
        (members, passes.replace("◌∷◌", "◌++◌ as ◌∷◌"), renamed),
        // (a module and an item under one name)
        (
            "from Mid.T.T use [], ◌∷◌\n",
            "pub use l.Tree as T\npub from l.Tree use T\n".to_string(),
            plain,
        ),
        // (`Hidden` declares a private one)
        (
            items,
            "mod Hidden\nmod Kid\npub from Hidden use *\npub from Kid use *\n".to_string(),
            plain,
        ),
    ] {
        for (lines, laid) in lines.iter().zip([list, chain]) {
            let out = layout(header, &mid, lines);
            assert!(out.ends_with(laid), "{mid}{lines}{out}");
        }
    }
    // (a host may fill a module whose text is empty)
    assert!(layout(&format!("{items}{FIELD}"), "", plain[0]).ends_with(chain));
}

#[test]
fn a_line_of_the_header_begins_at_a_module_whatever_the_text_declares() {
    let list = |how: &str| {
        format!("pub data L : Type 0 where\n  {how} 5 ◌∷◌\n  [] : L\n  ◌∷◌ : L → L → L\n")
    };
    let term = "y = [] ∷ [] ∷ []\n";
    let passes = |from: &str, name: &str| {
        format!("mod X\nmod W\nfrom W use *\npub from {from} use [], ◌∷◌\n\n{name} : A\n")
    };
    // (a child, a library, a module that another line brings)
    let beside = [
        passes("X", "X"),
        passes("l.F.X", "l"),
        format!("use l.F.X as Q\n{}", passes("Q", "Q")),
    ];
    for (how, laid) in [("infixl", term), ("infixr", "y = [ [], [] ]\n")] {
        for f in &beside {
            let files = [
                ("antt-project.json", r#"{"name": "l"}"#),
                ("src/Lib.antt", "pub mod F\npub mod M\n"),
                ("src/F/X.antt", &list(how)),
                ("src/F/W.antt", &list("infixr")),
                ("src/M.antt", &format!("from l.F use [], ◌∷◌\n\n{term}")),
            ];
            let dir = project("beside", &files);
            // (a text with a glob gets no list)
            let alone = format!("{}\n{term}", f.replace("from W use *\n", ""));
            for (text, file) in [(f.clone(), "M"), (alone, "F")] {
                std::fs::write(dir.join("src/F.antt"), text).expect("a file");
                let mut fmt = Command::new(common::antt_program());
                let file = dir.join(format!("src/{file}.antt"));
                let out = (fmt.args(["fmt", "--stdout"]).arg(file)).output();
                let out = String::from_utf8(out.expect("antt runs").stdout).expect("text");
                assert!(out.ends_with(laid), "{f}{out}");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// A file is replaced in one step: whoever has it open reads the old text whole. A symlink stays one, the mode is kept, and nothing is left beside the file.
#[test]
#[cfg(unix)]
fn a_file_is_replaced_in_one_step() {
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    let dir = project("replaced", &[("A.antt", "x  =  y\n")]);
    let (file, link) = (dir.join("A.antt"), dir.join("B.antt"));
    std::fs::set_permissions(&file, PermissionsExt::from_mode(0o640)).expect("a mode");
    std::os::unix::fs::symlink(&file, &link).expect("a link");
    let mut open = std::fs::File::open(&file).expect("readable");
    let ran = (Command::new(common::antt_program()).arg("fmt").arg(&link)).status();
    assert!(ran.expect("antt runs").success());
    let mut old = String::new();
    open.read_to_string(&mut old).expect("readable");
    let new = std::fs::read_to_string(&file).expect("readable");
    assert_eq!((&*old, &*new), ("x  =  y\n", "x = y\n"));
    let mode = file.metadata().expect("there").permissions().mode();
    assert!(link.is_symlink() && mode & 0o777 == 0o640);
    assert_eq!(std::fs::read_dir(&dir).expect("a folder").count(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}
