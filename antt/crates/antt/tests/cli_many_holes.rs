// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! What `antt check FILE` prints for a file with many holes stays readable: a file of erased proofs has a
//! hundred declarations that stand as `name = ?`, and the one being worked on is seldom among them.

mod common;

use std::path::PathBuf;
use std::process::Command;

fn check(tag: &str, text: &str) -> String {
    antt(
        tag,
        text,
        &["check", "--allow-holes", "--no-cache", "src/F.antt"],
    )
}

fn antt(tag: &str, text: &str, args: &[&str]) -> String {
    antt_with_its_status(tag, text, args).1
}

fn antt_with_its_status(tag: &str, text: &str, args: &[&str]) -> (Option<i32>, String) {
    let dir = option_env!("CARGO_TARGET_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(format!("antt-many-holes-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).expect("mkdir");
    common::write(dir.join("antt-project.json"), r#"{"name":"t"}"#).expect("written");
    common::write(dir.join("src/F.antt"), text).expect("written");
    let out = Command::new(common::antt_program())
        .current_dir(&dir)
        .args(args)
        .output()
        .expect("antt runs");
    let _ = std::fs::remove_dir_all(&dir);
    // (the count line goes to stderr)
    let said = format!("{}{}", common::said(&out.stdout), common::said(&out.stderr));
    (out.status.code(), said)
}

const DATA: &str = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\n";

/// `antt info` goes past a hole: a user of a holed definition has its own goal.
#[test]
fn info_shows_the_goal_of_what_uses_a_hole() {
    let text = format!("{DATA}a : ℕ\na = ?\n\nb : ℕ → ℕ\nb n = suc a\n\nc : ℕ\nc = b ?k\n");
    let said = antt("past", &text, &["info", "--no-cache", "src/F.antt:12:7"]);
    assert!(said.contains("src/F.antt:12:7: Goal: ⊢ ℕ"), "{said}");
}

/// The operator of a `do` block has the place of its statement.
#[test]
fn a_statement_of_a_do_block_is_told_as_itself() {
    let block = |first: &str| {
        format!(
            "from Prim use assumption\n{DATA}data M (A : Type 0) : Type 0 where\n  ret : A → M A\n\n\
             ◌>>◌ : {{A B : Type 0}} → M A → M B → M B\n◌>>◌ a b = b\n\n\
             ◌>>=◌ : {{A B : Type 0}} → M A → (A → M B) → M B\n◌>>=◌ (ret a) k = k a\n\n\
             r : ℕ → M ℕ\nr n = do\n  m ← ret n\n  {first}\n  ?last\n"
        )
    };
    let said = check("do-hole", &block("?first"));
    assert!(said.contains(": goal ?first in `r`"), "{said}");
    let said = check("do-call", &block("assumption"));
    assert!(said.contains("RewriteUndetermined"), "{said}");
    assert!(!said.contains("is an argument here"), "{said}");
}

/// Beside a hole the refusal of a call leads with its own reason, and the note on the call says that it is refused.
#[test]
fn a_refused_call_beside_a_hole_is_told_as_refused() {
    let text = |body: &str| {
        format!(
            "from Prim use assumption\n{DATA}data P : ℕ → Type 0 where\n\nr : (n : ℕ) → P n\nr n = {body}\n"
        )
    };
    let said = check("type-hole", &text("let k : ? = n in assumption"));
    assert!(said.contains("nothing at hand has the type"), "{said}");
    assert!(!said.contains("universe level"), "{said}");
    let said = check("call-let", &text("let k : P n = assumption in ?"));
    assert!(
        said.contains("stands for `assumption`, which is refused"),
        "{said}"
    );
    let text = text("?").replace("r n = ?", "r zero = ?\nr (suc n) = search (r ?)");
    let said = check("call-hole", &text.replace("use assumption", "use search"));
    assert!(said.contains("fill the hole in that term first"), "{said}");
}

#[test]
fn bare_holes_get_no_block() {
    let bare = |k: usize| format!("abbrev e{k} : ℕ → ℕ\ne{k} = ?\n\n");
    // one
    let one = check("one", &format!("{DATA}{}", bare(1)));
    assert_eq!(one.matches(": goal ? in `e").count(), 0, "{one}");
    assert!(
        one.contains("src/F.antt: 1 declaration is a bare `name = ?` (line 6): no goal block"),
        "{one}"
    );
    // five, and holes that are being worked on: with binders, named, inside a term, over a `where`
    // block, and a record literal's field spelled like its declaration
    let many = check(
        "many",
        &format!(
            "{DATA}{}{}{}{}{}abbrev w1 : ℕ → ℕ\nw1 n = ?\n\nabbrev w2 : ℕ\nw2 = ?later\n\nabbrev w3 : ℕ\nw3 = suc ?\n\n\
             abbrev w4 : ℕ\nw4 = ?\n  where\n    go : ℕ\n    go = zero\n\n\
             record R : Type 0 where\n  w5 : ℕ\n\nabbrev w5 : R\nw5 = record {{\n  w5 = ?\n}}\n",
            bare(1),
            bare(2),
            bare(3),
            bare(4),
            bare(5)
        ),
    );
    assert_eq!(many.matches(": goal ? in `e").count(), 0, "{many}");
    for shown in [
        ": goal ? in `w1`",
        ": goal ?later in `w2`",
        ": goal ? in `w3`",
        ": goal ? in `w4`",
        ": goal ? in `w5`",
    ] {
        assert!(many.contains(shown), "{shown}: {many}");
    }
    assert!(
        many.contains(
            "src/F.antt: 5 declarations are a bare `name = ?` (the first at lines 6, 9, 12): no goal block (it would hold the signature again, its unfolded form, the section's variables). To see one: name the hole, `name = ?h`, or write the binders, `name x y = ?`. `antt report` has them all\n"
        ),
        "{many}"
    );
    // the count of holes is what it was
    assert!(many.contains("10 with holes"), "{many}");
}

/// A probe that was not judged has no record, as a bare hole has none. It is no stub: somebody is working on it, and its block is shown.
#[test]
fn a_probe_that_was_not_judged_is_no_bare_hole() {
    let said = check(
        "unjudged",
        &format!("{DATA}bad : ℕ ℕ\nbad = zero\n\nr : ℕ\nr = {{! bad !}}\n"),
    );
    assert!(said.contains(": goal ? in `r`"), "{said}");
    assert!(said.contains("probe not judged:"), "{said}");
    assert!(!said.contains("a bare `name = ?`"), "{said}");
}

#[test]
fn info_at_a_hole_shows_that_hole() {
    let bare = |k: usize| format!("abbrev e{k} : ℕ → ℕ\ne{k} = ?\n\n");
    let text = format!(
        "{DATA}{}{}{}{}{}",
        bare(1),
        bare(2),
        bare(3),
        bare(4),
        bare(5)
    );
    let said = antt("info", &text, &["info", "--no-cache", "src/F.antt:12:6"]);
    assert_eq!(said.matches(": Goal: ").count(), 1, "{said}");
    assert!(said.contains("src/F.antt:12:6: Goal: ⊢ "), "{said}");
    assert!(
        said.contains("  (elsewhere in the file: 0 more errors or warnings, 4 goals or notes; antt check --allow-holes src/F.antt lists the errors, antt report everything)\n"),
        "{said}"
    );
}

#[test]
fn many_imported_modules_with_holes_get_one_line() {
    let dir = option_env!("CARGO_TARGET_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(format!("antt-many-holes-imports-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).expect("mkdir");
    let write = |name: &str, text: &str| common::write(dir.join(name), text).expect("written");
    write("antt-project.json", r#"{"name":"t"}"#);
    for m in ["A", "B", "C", "D"] {
        write(&format!("src/{m}.antt"), "abbrev x : Type 1\nx = ?\n");
    }
    let run = |imports: &str| {
        write(
            "src/Top.antt",
            &format!("{imports}\nabbrev y : Type 1\ny = Type 0\n"),
        );
        let out = Command::new(common::antt_program())
            .current_dir(&dir)
            .args(["check", "--allow-holes", "--no-cache", "src/Top.antt"])
            .output()
            .expect("antt runs");
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let three = run("use t.A\nuse t.B\nuse t.C\n");
    assert_eq!(
        three
            .matches("(imported) has 1 hole in 1 declaration(s)")
            .count(),
        3,
        "{three}"
    );
    let four = run("use t.A\nuse t.B\nuse t.C\nuse t.D\n");
    // without the flag each is refused, and keeps its reason above its refusal
    let refused = Command::new(common::antt_program())
        .current_dir(&dir)
        .args(["check", "--no-cache", "src/Top.antt"])
        .output()
        .expect("antt runs");
    let refused = String::from_utf8_lossy(&refused.stderr).into_owned();
    // where only some of a module's holed declarations stand in, the counts are added up
    for m in ["A", "B", "C", "D"] {
        write(
            &format!("src/{m}.antt"),
            "abbrev x : Type 1\nx = ?\n\nabbrev k : {A : Type 1} → A → Type 1 → Type 1\nk a B = B\n\nabbrev z : Type 1\nz = k _ ?\n",
        );
    }
    let some = run("use t.A\nuse t.B\nuse t.C\nuse t.D\n");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        refused
            .matches("(imported) has 1 hole in 1 declaration(s);")
            .count(),
        4,
        "{refused}"
    );
    assert_eq!(
        refused.matches("(imported) has errors").count(),
        4,
        "{refused}"
    );
    assert!(
        !refused.contains("imported modules have holes"),
        "{refused}"
    );
    self::partly(&some);
    assert!(!four.contains("(imported) has"), "{four}");
    assert!(
        four.contains("src/Top.antt: 4 imported modules have holes, 4 holes in 4 declaration(s), admitted by their signatures (--allow-holes): t.A, t.B, t.C and 1 more; `antt check --allow-holes FILE` on a module's file shows its own\n"),
        "{four}"
    );
}

/// Each of the four modules has two holed declarations, of which one (its hole beside a `_` and an implicit that
/// hang on no hole, spec §5.7) does not stand in by its signature: such a module is refused, and keeps its own line.
fn partly(said: &str) {
    assert_eq!(
        said.matches("(imported) has 2 holes in 2 declaration(s), 1 of them admitted by their signatures (--allow-holes);").count(),
        4,
        "{said}"
    );
}

/// A hole is met, and then the check of a later argument meets the step limit. The goal is printed beside the refusal. antt still
/// says that it could not tell, with the flag and without it: the goal does not make the limit the user's fault. Without the flag no run accepts a text with a hole, however
/// much room it has, and the closing line says so.
#[test]
fn a_goal_beside_a_refusal_at_a_limit_leaves_the_exit_status_at_3() {
    let text = "data Id (A : Type 0) (a : A) : A → Type 0 where\n  refl : Id A a a\n\ndata Bool : Type 0 where\n  false true : Bool\n\n\
                data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev add : ℕ → ℕ → ℕ\nadd zero n = n\nadd (suc m) n = suc (add m n)\n\n\
                abbrev mul : ℕ → ℕ → ℕ\nmul zero n = zero\nmul (suc m) n = add n (mul m n)\n\nabbrev even : ℕ → Bool\neven zero = true\n\
                even (suc zero) = false\neven (suc (suc n)) = even n\n\nabbrev big : ℕ\nbig = mul 200 200\n\n\
                after : Bool → Id Bool (even big) true → Bool\nafter b p = b\n\nt : Bool\nt = after ?here refl\n";
    for flags in [&["--allow-holes"][..], &[]] {
        let mut args = vec!["check", "--no-cache", "--step-limit", "10000"];
        args.extend(flags);
        args.push("src/F.antt");
        let (code, said) = antt_with_its_status("limit", text, &args);
        assert_eq!(code, Some(3), "{flags:?}: {said}");
        assert!(
            said.contains("stopped at the step limit"),
            "{flags:?}: {said}"
        );
        assert!(said.contains(": goal ?here in `t`"), "{flags:?}: {said}");
        assert!(
            said.contains("antt stopped checking this declaration early"),
            "{flags:?}: {said}"
        );
        assert!(
            said.contains("nothing here was found wrong"),
            "{flags:?}: {said}"
        );
        let barred = said.contains("accepts a text with a hole only under --allow-holes");
        assert_eq!(barred, flags.is_empty(), "{flags:?}: {said}");
    }
}

/// That sentence speaks of the file that the line names. In the first pair the hole and the limit are the imported module's: the file has no hole, and the sentence is left out.
/// In the second the limit stops the imported `slow`, and the file's own `b` is skipped for it after a hole: the sentence is there. In a check of the whole first project the
/// sentence stands in the line of the module that has the hole, and nowhere else.
#[test]
fn the_closing_line_speaks_of_a_hole_of_the_file_itself() {
    let pre = "pub data Id (A : Type 0) (a : A) : A → Type 0 where\n  refl : Id A a a\n\npub data Bool : Type 0 where\n  false true : Bool\n\n\
               pub data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev pub add : ℕ → ℕ → ℕ\nadd zero n = n\nadd (suc m) n = suc (add m n)\n\n\
               abbrev pub mul : ℕ → ℕ → ℕ\nmul zero n = zero\nmul (suc m) n = add n (mul m n)\n\nabbrev pub even : ℕ → Bool\neven zero = true\n\
               even (suc zero) = false\neven (suc (suc n)) = even n\n\nabbrev pub big : ℕ\nbig = mul 200 200\n\n\
               abbrev pub after : Bool → Id Bool (even big) true → Bool\nafter b p = b\n\n";
    let theirs = (
        format!("{pre}pub t : Bool\nt = after ?here refl\n"),
        "from package.t.M use t, Bool\n\nu : Bool\nu = t\n",
    );
    let its_own = (
        format!("{pre}pub slow : ℕ\nslow = let p : Id Bool (even big) true = refl in zero\n"),
        "from t.M use slow, ℕ, add\n\nb : ℕ\nb = add ?h slow\n",
    );
    for (tag, (imported, file), barred) in [("theirs", theirs, false), ("own", its_own, true)] {
        let dir = option_env!("CARGO_TARGET_TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join(format!("antt-many-holes-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).expect("mkdir");
        let write = |name: &str, text: &str| common::write(dir.join(name), text).expect("written");
        write("antt-project.json", r#"{"name":"t"}"#);
        write("src/M.antt", &imported);
        write("src/F.antt", file);
        let check = |what: &str| {
            Command::new(common::antt_program())
                .current_dir(&dir)
                .args(["check", "--no-cache", "--step-limit", "10000", what])
                .output()
                .expect("antt runs")
        };
        let (out, whole) = (check("src/F.antt"), check("."));
        let _ = std::fs::remove_dir_all(&dir);
        let said = common::said(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{tag}: {said}");
        assert!(
            said.contains("src/F.antt: verdict step-limit: nothing here was found wrong"),
            "{tag}: {said}"
        );
        let says =
            |line: &str| line.contains("accepts a text with a hole only under --allow-holes");
        assert_eq!(says(&said), barred, "{tag}: {said}");
        if tag == "theirs" {
            let said = common::said(&whole.stderr);
            assert_eq!(whole.status.code(), Some(3), "{said}");
            let with_it: Vec<&str> = said.lines().filter(|line| says(line)).collect();
            assert_eq!(with_it.len(), 1, "{said}");
            assert!(
                with_it[0].starts_with("./src/M.antt: verdict step-limit:"),
                "{said}"
            );
        }
    }
}

#[test]
fn a_check_of_a_folder_shows_goals_if_asked() {
    let text = format!("{DATA}c : ℕ → ℕ\nc n = suc ?k\n");
    for (flag, shown) in [("--goals", true), ("--allow-holes", false)] {
        let said = antt("folder", &text, &["check", "--no-cache", flag, "src"]);
        assert_eq!(said.contains("goal ?k in `c`"), shown, "{said}");
    }
}
