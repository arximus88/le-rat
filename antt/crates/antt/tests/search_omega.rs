// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! `search L` tries `omega` where `L` holds its kit (spec §4.13, "Arithmetic"), through the built binary, over the real libraries.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const HEAD: &str = "\
from Prim.Native.Nat use ℕ, zero, suc, ◌+◌, ◌*◌, ◌-◌, ◌^◌, ◌≤◌, ◌<◌
from std.Path use ◌≡◌
from Prim.Native.Nat.Arith use arith

axiom P : ℕ → Type 0
axiom p0 : P 0
axiom step : (n : ℕ) → P n → P (n + 1)

ruleset plain = (p0, step)
ruleset mine = (p0, step, arith)
ruleset outer = (mine)

";

/// A project of its own beside the libraries, whose one file is `text`: its folder, and the cache.
fn project(tag: &str, text: &str) -> (PathBuf, PathBuf) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("search-omega-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // (slashes: a backslash is no letter of a JSON string)
    let at = |p: &str| root.join(p).display().to_string().replace('\\', "/");
    let project = format!(
        r#"{{ "name": "scratch", "src": ".", "native-extensions": ["nat"],
  "mounts": {{ "native": "{}", "std": "{}" }} }}"#,
        at("lib/native"),
        at("lib"),
    );
    std::fs::write(dir.join("antt-project.json"), project).unwrap();
    std::fs::write(dir.join("Lib.antt"), text).unwrap();
    // (one cache for the whole test program: the libraries are elaborated once)
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("search-omega-cache-{}", std::process::id()));
    (dir, cache)
}

/// `antt report` of a file with `HEAD` and `text`: the report.
fn report(tag: &str, text: &str) -> serde_json::Value {
    let (dir, cache) = project(tag, &format!("{HEAD}{text}"));
    let out = Command::new(common::antt_program())
        .env("ANTT_CACHE_DIR", cache)
        .arg("report")
        .arg(dir.join("Lib.antt"))
        .output()
        .expect("antt runs");
    let _ = std::fs::remove_dir_all(&dir);
    serde_json::from_slice(&out.stdout).expect("a report")
}

/// Of the declaration `t`: its status, and all that is said of it, errors and notes, in one line.
fn of_t(tag: &str, text: &str) -> (String, String) {
    let (status, said, _) = all_of_t(tag, text);
    (status, said)
}

/// [`of_t`], and the steps that `t` took: to elaborate, and the kernel's.
fn all_of_t(tag: &str, text: &str) -> (String, String, (u64, u64)) {
    let report = report(tag, text);
    let t = (report["declarations"].as_array().unwrap().iter())
        .find(|d| d["name"] == "t")
        .expect("t is reported");
    let steps = |which: &str| t["steps"][which].as_u64().unwrap();
    let said: Vec<String> = (t["errors"].as_array().into_iter().flatten())
        .chain(t["notes"].as_array().into_iter().flatten())
        .map(|e| {
            format!(
                "{} {}",
                e["message"].as_str().unwrap_or(""),
                e["advice"].as_str().unwrap_or("")
            )
        })
        .collect();
    let said = said.join(" ");
    (
        t["status"].as_str().unwrap().to_string(),
        said.split_whitespace().collect::<Vec<_>>().join(" "),
        (steps("elaboration"), steps("kernel")),
    )
}

const GROWS: &str = "t : (i n : ℕ) → i < n → i + i + 2 ≤ n + n\nt i n h = ";

#[test]
fn a_goal_of_arithmetic_is_proved_where_the_list_holds_the_kit() {
    for (tag, call) in [
        ("set", "search mine"),
        // (inside a set that is itself an entry, at any depth, and beside other entries)
        ("nested", "search outer"),
        ("beside", "search (outer, p0)"),
        ("written", "search (p0, arith)"),
        ("alone", "search arith"),
    ] {
        let (status, said) = of_t(tag, &format!("{GROWS}{call}\n"));
        assert_eq!(status, "admitted", "{call}: {said}");
        // (the lemmas of the list lay idle, and the kit is no lemma: nothing is said of either)
        assert_eq!(said, "", "{call}");
    }
}

#[test]
fn without_the_kit_nothing_is_tried_and_nothing_is_said() {
    let (status, said) = of_t("plain", &format!("{GROWS}search plain\n"));
    assert_eq!(status, "rejected");
    assert!(!said.contains("omega"), "{said}");
    // (a list as long as the kit, with nothing of the kit in it)
    let long = format!("search ({})", ["p0"; 46].join(", "));
    let (status, said) = of_t("long", &format!("{GROWS}{long}\n"));
    assert_eq!(status, "rejected");
    assert!(!said.contains("omega"), "{said}");
    // (one name of the kit in a short list: a lemma like any other)
    let (status, said) = of_t("part", &format!("{GROWS}search (p0, ◌+◌)\n"));
    assert_eq!(status, "rejected");
    assert!(!said.contains("`omega` was tried too"), "{said}");
}

#[test]
fn what_the_search_proves_it_still_proves() {
    // (What the first two searches prove keeps its proof and its steps, at a goal of arithmetic too: here by a hypothesis, and by a lemma.)
    for (tag, goal, args) in [
        ("hypothesis", "(a b : ℕ) → a ≤ b → a ≤ b", "a b h"),
        ("by-a-lemma", "(a : ℕ) → a ≤ a + 1", "a"),
    ] {
        let text = |set: &str| {
            format!("axiom up : (a : ℕ) → a ≤ a + 1\nt : {goal}\nt {args} = search ({set}, up)\n")
        };
        let with = all_of_t(&format!("{tag}-kit"), &text("mine"));
        assert_eq!(with.0, "admitted", "{}", with.1);
        assert_eq!(with, all_of_t(&format!("{tag}-plain"), &text("plain")));
    }
    // (no statement of arithmetic in the goal: `omega` is not tried)
    let (status, said) = of_t("lemma", "t : P (0 + 1)\nt = search mine\n");
    assert_eq!(status, "admitted", "{said}");
    // (the kit's theorems are no lemmas of the search's: `from_false : (G : Type 0) → ⊥ → G` would fit this goal)
    let (status, said) = of_t("no-lemma", "axiom Q : Type 0\nt : Q\nt = search mine\n");
    assert_eq!(status, "rejected");
    assert!(
        !said.contains("from_false") && !said.contains("`omega` was tried too"),
        "{said}"
    );
}

#[test]
fn it_has_the_hypotheses_their_fields_and_the_listed_statements() {
    for (tag, text) in [
        (
            "field",
            "t : (a b c : ℕ) → (a ≤ b) × (b ≤ c) → a ≤ c\nt a b c h = search mine\n",
        ),
        // (a listed name; a listed term; one with the mark, which counts for the rewriting alone; a listed record's field)
        (
            "listed",
            "axiom k : ℕ\naxiom small : k ≤ 3\nt : k ≤ 5\nt = search (mine, small)\n",
        ),
        (
            "term",
            "axiom k : ℕ\naxiom small : (n : ℕ) → k ≤ n + 3\nt : k ≤ 5\nt = search (mine, small 0)\n",
        ),
        (
            "marked",
            "axiom k : ℕ\naxiom three : k ≡ 3\nt : k ≤ 5\nt = search (mine, ← three)\n",
        ),
        (
            "record",
            "axiom k : ℕ\naxiom known : ℕ → (k ≤ 3) × Unit {0}\nt : k ≤ 5\nt = search (mine, known 0)\n",
        ),
        (
            "parts",
            "t : (a : ℕ) → (a ≤ a) × (a ≤ a + 2)\nt a = search mine\n",
        ),
        // (a lemma with a level, at calls that compute the level away)
        (
            "level",
            "data Two {ℓ} : Type (ℓ + 1) where
  nil : Two
  any : Type ℓ → Two

abbrev twice : ℕ → ℕ
twice zero = 1
twice (suc n) = twice n * twice n

abbrev size {ℓ} : Two {ℓ} → ℕ → ℕ
size nil n = twice n
size (any _) n = 1

axiom small {ℓ} : (o : Two {ℓ}) (n : ℕ) → size o n ≤ 1

t {κ} : (n : ℕ) → size {κ} nil n + size {κ} nil (n + 3) < 5
t n = search (mine, small)
",
        ),
    ] {
        let (status, said) = of_t(tag, text);
        assert_eq!(status, "admitted", "{tag}: {said}");
    }
}

#[test]
fn a_refusal_gives_omegas_own_words() {
    let (status, said) = of_t(
        "refused",
        "t : (a b : ℕ) → a ≤ b → b ≤ a\nt a b h = search mine\n",
    );
    assert_eq!(status, "rejected");
    for words in [
        "`search`: no proof of `b ≤ a` was found",
        "`omega` was tried too, since the list holds its set, and it found no proof. In its own words: `omega`: the goal does not follow from what it read",
        "`b` = 1, `a` = 0",
        "It read 1 hypothesis about numbers.",
        "At a goal of arithmetic `omega` is tried too, since the list holds its set",
    ] {
        assert!(said.contains(words), "{words}: {said}");
    }
}

/// What `omega` came to is data of `search`'s refusal: the pass `omega` among its `passes`, as `antt report` writes it.
#[test]
fn what_omega_came_to_is_data() {
    use serde_json::{Value, json};
    let passes = |tag: &str, text: &str| -> Vec<Value> {
        let report = report(tag, text);
        let t = (report["declarations"].as_array().unwrap().iter())
            .find(|d| d["name"] == "t")
            .expect("t is reported");
        let matter = &t["errors"][0]["matter"];
        assert_eq!(matter["tactic"]["spelled"], "search", "{matter}");
        let passes = &matter["found"]["searched"]["passes"];
        passes
            .as_array()
            .unwrap_or_else(|| panic!("{matter}"))
            .clone()
    };
    let asked = |tag: &str, text: &str| -> Option<Value> {
        let omega = passes(tag, text)
            .into_iter()
            .find(|pass| pass["form"] == "omega");
        omega.map(|pass| pass["came_to"].clone())
    };
    // (no word says that it was asked at a goal that it does not read)
    let not_read = "axiom Q : Type 0\nt : Q\nt = search mine\n";
    assert_eq!(
        asked("d-not-read", not_read),
        Some(json!({ "form": "goal-is-not-read" }))
    );
    // (without the kit it is not asked)
    assert_eq!(
        asked("d-plain", "axiom Q : Type 0\nt : Q\nt = search plain\n"),
        None
    );
    // Its refusal is held whole, with its own matter: the counterexample is there as data.
    let refused = asked(
        "d-refused",
        "t : (a b : ℕ) → a ≤ b → b ≤ a\nt a b h = search mine\n",
    )
    .expect("it was asked");
    assert_eq!(
        (&refused["form"], &refused["refusal"]["kind"]),
        (&json!("refused"), &json!("TacticRefused")),
        "{refused}"
    );
    let held = &refused["refusal"]["matter"];
    assert_eq!(
        (&held["code"], &held["class"]),
        (
            &json!("omega-goal-does-not-follow"),
            &json!("nothing-found")
        ),
        "{held}"
    );
    assert_eq!(
        (&held["found"]["atoms"], &held["found"]["at_zero"]),
        (&json!(2), &json!(1)),
        "{held}"
    );
    let values: Vec<&Value> = (held["found"]["fails_at"].as_array().unwrap().iter())
        .map(|at| &at["value"])
        .collect();
    assert_eq!(values, [&json!("1"), &json!("0")], "{held}");
}

/// `rw` and `cc` say that a native `n + 1` is no successor, and the law that they name serves.
#[test]
fn one_more_is_told_from_a_successor() {
    let before = "axiom f : ℕ → ℕ\naxiom g : ℕ → ℕ → ℕ → ℕ\naxiom e : (n : ℕ) → f (suc n) ≡ n\n\n";
    let of = |goal: &str, by: &str| {
        let by = by.replace("LAW", "native.Numerals.add-one");
        of_t(
            "one-more",
            &format!("{before}t : (k : ℕ) → {goal}\nt k = {by}\n"),
        )
    };
    let told = "if `n + 1` is to meet `suc n`";
    for (goal, refused, mended) in [
        ("f (k + 1) ≡ k", "rw (e k)", "rw (LAW, e k)"),
        ("f (k + 1) ≡ k", "rw e", "rw (LAW, e)"),
        ("f (k + 1) ≡ f (suc k)", "cc", "cc (LAW _)"),
    ] {
        let (_, said) = of(goal, refused);
        assert!(said.contains(told), "{refused}: {said}");
        assert_eq!(of(goal, mended).0, "admitted", "{mended}");
    }
    for goal in ["f (k + 2) ≡ k", "f (g (k + 2) k 1) ≡ k"] {
        assert!(!of(goal, "rw e").1.contains(told), "{goal}");
    }
}

#[test]
fn in_a_signature_the_proof_is_told() {
    let (status, said) = of_t(
        "signature",
        "axiom F : (n : ℕ) → 1 ≤ n + 1 → Type 0\nt : (n : ℕ) → F n (search mine) → ℕ\nt n f = n\n",
    );
    assert_eq!(status, "admitted", "{said}");
    assert!(
        said.contains("`search` stands in a signature")
            && said.contains("`omega`, which found this proof"),
        "{said}"
    );
}

/// `omega`'s attempt has a share of steps of its own, so that it does not end the call before the searches that come after it. Here it has 63 records of twenty facts to read, all their atoms
/// calls of one function, each compared with every other. `search` gives the attempt up, and a search proves the goal by a field of the nearest hypothesis, with nothing said. Where no
/// search does, the refusal says that the attempt was given up.
#[test]
fn an_attempt_that_takes_long_is_given_up_and_the_searches_go_on() {
    let fields: String = (0..20)
        .map(|f| {
            format!(
                "  pub f{f} : v (slow 3000 (n + {})) ≤ v (slow 3000 (n + {}))\n",
                2 * f,
                2 * f + 1
            )
        })
        .collect();
    let binders: String = (0..63)
        .map(|h| format!("(h{h} : R {}) ", 100 + 40 * h))
        .collect();
    let names: String = (0..63).map(|h| format!("h{h} ")).collect();
    let text = |goal: &str| {
        format!(
            "axiom v : ℕ → ℕ\naxiom u : ℕ\n\nabbrev slow : ℕ → ℕ → ℕ\nslow zero m = m\nslow (suc n) m = slow n m\n\nrecord R (n : ℕ) : Type 0 where\n{fields}\nrecord Near : Type 0 where\n  pub near : u ≤ v 0\n\nt : {binders}(c : Near) → {goal}\nt {names}c = search arith\n"
        )
    };
    let (status, said) = of_t("share", &text("u ≤ v 0"));
    assert_eq!(status, "admitted", "{said}");
    assert_eq!(said, "");
    let (status, said) = of_t("share-told", &text("v 0 ≤ u"));
    assert_eq!(status, "rejected");
    assert!(
        said.contains("`search`: no proof of `v 0 ≤ u` was found")
            && !said.contains("A deeper search would find nothing either")
            && said.contains("`omega` was tried too, since the list holds its set, and was given up after 3000000 steps, which is what `search` gives it."),
        "{said}"
    );
    // (half of it at half the default `fits`)
    let half = text("v 0 ≤ u").replace("search arith", "search arith fits 500");
    let (_, said) = of_t("share-half", &half);
    assert!(said.contains("given up after 1500000 steps"), "{said}");
    // (the same as data)
    let report = report("share-data", &text("v 0 ≤ u"));
    let t = (report["declarations"].as_array().unwrap().iter())
        .find(|d| d["name"] == "t")
        .expect("t is reported");
    let passes = t["errors"][0]["matter"]["found"]["searched"]["passes"]
        .as_array()
        .expect("passes");
    let given_up = serde_json::json!({ "form": "omega", "came_to": { "form": "given-up", "after": 3_000_000 } });
    assert!(passes.contains(&given_up), "{passes:?}");
}

/// A read-back stops at the share too. The state after nine statements is a graph whose tree grows sixfold a statement: written out it does not fit in a call's ten million steps. A
/// hypothesis about it merely stands in reach. The goal is proved by a field, so by a search that comes after `omega`.
#[test]
fn a_read_back_stops_at_the_share() {
    let text = "\
infixr 5 ◌∷◌
data Lst (A : Type 0) : Type 0 where
  [] : Lst A
  ◌∷◌ : A → Lst A → Lst A

abbrev Cell : Type 0
Cell = ℕ × ℕ

abbrev St : Type 0
St = Lst Cell

abbrev hd : St → Cell
hd [] = (0, 0)
hd (x ∷ xs) = x

abbrev tl : St → St
tl [] = []
tl (x ∷ xs) = xs

abbrev rd : ℕ → St → Cell
rd zero u = hd u
rd (suc n) u = rd n (tl u)

abbrev wr : ℕ → Cell → St → St
wr zero c u = c ∷ tl u
wr (suc n) c u = hd u ∷ wr n c (tl u)

abbrev setV : ℕ → Cell → Cell
setV v c = (v, c.1)

data Stmt : Type 0 where
  op : ℕ → ℕ → Stmt

abbrev run : Lst Stmt → St → St
run [] u = u
run (op k d ∷ ss) u = run ss (wr 2 (setV ((rd 2 u).0 + (rd 1 u).0) (rd 2 u)) (wr d (setV ((rd 2 u).0 + k) (rd d u)) u))

abbrev body : Lst Stmt
body = op 0 3 ∷ op 1 4 ∷ op 2 5 ∷ op 3 6 ∷ op 4 7 ∷ op 0 8 ∷ op 1 3 ∷ op 2 4 ∷ op 3 5 ∷ []

abbrev X : (ℕ → ℕ) → ℕ → ℕ → ℕ
X f n m = (rd 2 (run body ((0, 0) ∷ (f n, 0) ∷ (m, 0) ∷ []))).0

t : (f : ℕ → ℕ) (n m z w : ℕ) (h : X f n m ≤ z) (c : (z ≤ w) × Unit {0}) → z ≤ w
t f n m z w h c = search mine
";
    let (status, said) = of_t("read-back", text);
    assert_eq!(status, "admitted", "{said}");
    assert_eq!(said, "");
}

/// The listed record's type is small, and its value holds a graph that `let`s have made, whose tree has 2²⁶ leaves. The goal is proved by a field of `c`.
#[test]
fn a_field_of_a_value_that_shares_costs_little() {
    let lets: String = (2..=26)
        .map(|i| format!("let a{i} = a{} + a{} in ", i - 1, i - 1))
        .collect();
    let text = format!(
        "axiom k0 : ℕ\naxiom known : ℕ → (k0 ≤ 3) × Unit {{0}}\n\nt : (n z w : ℕ) (c : (z ≤ w) × Unit {{0}}) → z ≤ w\nt n z w c = let a1 = n + n in {lets}search (mine, known a26)\n"
    );
    let (status, said, (steps, kernel)) = all_of_t("field-read-back", &text);
    assert_eq!(status, "admitted", "{said}");
    assert!(steps + kernel < 20_000, "{steps}, {kernel}");
}

/// A PART OF THE CALL'S OWN GOAL IS A GOAL OF THE CALL'S OWN. `omega` was asked at the whole goal and never at a part of a product, so a product with
/// one part for a listed term and one for `omega` was refused, though the same list closes each part by itself.
#[test]
fn omega_is_asked_at_each_part_of_a_goal_that_is_a_pair_or_a_record() {
    for (tag, text) in [
        (
            "short",
            "t : (A : Type 0) (a : A) (n i : ℕ) → n ≤ i → A × (n < i + 1)\nt A a n i h = search (arith, a)\n",
        ),
        (
            "field",
            "record R (A B : Type 0) : Type 0 where\n  pub f : A → B\n\nt : (A B : Type 0) (r : R A B) (n i : ℕ) → n ≤ i → (A → B) × (n < i + 1)\nt A B r n i h = search (arith, r.f)\n",
        ),
        // (each field of another kind: a listed term, arithmetic, a path by the closure, a hypothesis)
        (
            "four",
            "record Four (A : Type 0) (n i : ℕ) (x z : A) : Type 0 where\n  pub one : A\n  pub two : n < i + 1\n  pub three : x ≡ z\n  pub four : n ≤ i\n\nt : (A : Type 0) (a x y z : A) (n i : ℕ) → n ≤ i → x ≡ y → y ≡ z → Four A n i x z\nt A a x y z n i h p q = search (arith, a)\n",
        ),
        (
            "nested",
            "t : (A : Type 0) (a : A) (n i : ℕ) → n ≤ i → (A × (n < i + 1)) × (A × (n < i + 2))\nt A a n i h = search (arith, a)\n",
        ),
    ] {
        let (status, said) = of_t(&format!("parts-{tag}"), text);
        assert_eq!(status, "admitted", "{tag}: {said}");
        // (no entry is told as idle: each served some part, or `omega` proved one, of which that is not known)
        assert_eq!(said, "", "{tag}");
    }
}

/// Where a part is not proved, the goal's refusal goes on to say which, and what that part's own searches came to, `omega`'s words among it.
#[test]
fn of_a_part_that_is_not_proved_omegas_own_words_are_told() {
    let (status, said) = of_t(
        "parts-false",
        "t : (A : Type 0) (a : A) (n i : ℕ) → n ≤ i → A × (i < n)\nt A a n i h = search (arith, a)\n",
    );
    assert_eq!(status, "rejected");
    for words in [
        "`search`: no proof of `A × i < n` was found. ",
        "Searched for by itself, the first part that is left is `.1`, `i < n`. ",
        "`omega` was tried too, since the list holds its set, and it found no proof. In its own words: ",
    ] {
        assert!(said.contains(words), "{words}: {said}");
    }
    // (where `omega` has refused the whole goal too, its words are told once, of the part)
    let (status, said) = of_t(
        "parts-false-twice",
        "t : (n i : ℕ) → n ≤ i → (n ≤ i) × (i < n)\nt n i h = search arith\n",
    );
    assert_eq!(status, "rejected");
    assert_eq!(
        said.matches("In its own words: `omega`").count(),
        1,
        "{said}"
    );
    assert!(
        said.contains("is `.1`, `i < n`. `omega` was tried too"),
        "{said}"
    );
    // (after `grind`'s words, which are of another part here)
    let (_, said) = of_t(
        "parts-after-grind",
        "data L : Type 0 where\n  nil : L\n  cons : ℕ → L → L\n\nR : ℕ → Type 0\nR n = L\n\n\
         t : (a b n i : ℕ) (l : L) → R n → cons a l ≡ cons b l → (a ≤ b) × (i < n)\nt a b n i l r e = search arith\n",
    );
    let after = "`i` = `0`. At the first part that is left, `omega` was tried too";
    assert!(said.contains(after), "{said}");
}

/// Many splits, at the goal and at a part of it beside one that takes a lemma. A false goal is refused with values.
#[test]
fn many_splits_at_the_goal_and_at_a_part() {
    let seven = "(a - b) + (c - d) + (e - f) + (g - h) + (b - a) + (d - c) + (f - e)";
    let text = |goal: &str| {
        format!("t : (a b c d e f g h : ℕ) → {goal}\nt a b c d e f g h = search mine\n")
    };
    let holds = format!("{seven} ≤ a + b + c + d + e + f + g");
    for goal in [holds.clone(), format!("P 0 × ({holds})")] {
        let (status, said) = of_t("seven", &text(&goal));
        assert_eq!(status, "admitted", "{said}");
    }
    let (status, said) = of_t("seven-false", &text(&format!("{seven} ≤ a + b")));
    assert!(
        status == "rejected" && said.contains("the goal fails, at"),
        "{said}"
    );
}

/// A call that is admitted does not pay for the words of refusals that nobody hears. In one text the goal holds a long list sixteen times by a name that a print must unfold, since
/// a `where` block binds it, and in the other by a name that can be written. No step counts a print. Measured on release builds: 2.4 s against 0.15 s while `omega`'s first
/// look and the early turn of `grind` printed the goal whole, and under twice the second since.
// (unix: the shell's `times` measures the checker's processor time)
#[cfg(unix)]
#[test]
fn a_goal_that_prints_long_takes_about_as_long_to_prove() {
    let seconds = |tag: &str, hidden: bool| {
        let cells: String = (0..600).map(|k| format!("{} ∷ ", k % 97)).collect();
        let big =
            |lead: &str, mark: &str| format!("{lead}{mark}big : List ℕ\n{lead}big = {cells}[]\n\n");
        let (above, below) = match hidden {
            true => (String::new(), format!("  where\n{}", big("    ", ""))),
            false => (big("", "abbrev "), "\n".to_string()),
        };
        let (lists, blanks) = ("List ℕ → ".repeat(16), "_ ".repeat(17));
        let goal = format!("g {}n ≡ true", "big ".repeat(16));
        let calls: String = (0..30)
            .map(|k| format!("t{k} : Need {k}\nt{k} h = search arith\n\n"))
            .collect();
        let text = format!(
            "from Prim.Native.Nat use ℕ\nfrom std.Path use ◌≡◌\nfrom std.Bool use Bool, true\nfrom std.List use List, [], ◌∷◌\n\
             from Prim.Native.Nat.Arith use arith\n\ng : {lists}ℕ → Bool\ng {blanks}= true\n\nrecord Holds (P : Type 0) : Type 0 where\n  it : P\n\n\
             {above}abbrev Need : ℕ → Type 0\nNeed n = Holds ({goal}) → {goal}\n{below}{calls}"
        );
        let (dir, cache) = project(tag, &text);
        let run = format!(
            "'{}' check '{}' > /dev/null; echo $?; times",
            common::antt_program(),
            dir.join("Lib.antt").display()
        );
        let out = (Command::new("sh").args(["-c", &run]))
            .env("ANTT_CACHE_DIR", cache)
            .env("LC_ALL", "C")
            .output()
            .expect("sh runs");
        let _ = std::fs::remove_dir_all(&dir);
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(lines[0], "0", "{}", String::from_utf8_lossy(&out.stderr));
        // (the children's line, `0m1.23s 0m0.04s`: in user code, in the system)
        let of = |t: &str| {
            let (m, s) = (t.trim_end_matches('s').split_once('m')).expect("minutes and seconds");
            m.parse::<f64>().expect("minutes") * 60.0 + s.parse::<f64>().expect("seconds")
        };
        lines[2].split_whitespace().map(of).sum::<f64>()
    };
    // (the first run fills the cache with the libraries)
    seconds("libraries", false);
    let (named, hidden) = (seconds("named", false), seconds("hidden", true));
    assert!(hidden < 5.0 * named, "{hidden} s against {named} s");
}

/// `omega`'s first look at a goal that it does not read costs no read-back of that goal. Here its head form is the eliminator of a function over `Mu`. Measured: 40,329 steps
/// while the look read it back.
#[test]
fn a_goal_that_omega_does_not_read_is_not_read_back() {
    let text = "from Prim.Native.Nat use ℕ
from std.Path use ◌≡◌
from std.List use ◌∷◌
from std.Sorted use Sig, Mu, sup, nil, cons
from Prim.Native.Nat.Arith use arith

data One : Type 0 where
  one : One

data Tag : Type 0 where
  end link : Tag

abbrev by-tag : Tag → Sig {0} One
by-tag end = record { Shape = Unit {0}; count = λ _ n. n }
by-tag link = record { Shape = ℕ; count = λ _ n. one ∷ n }

abbrev sigs : One → Sig {0} One
sigs _ = record { Shape = (t : Tag) × (by-tag t).Shape; count = λ a. (by-tag a.0).count a.1 }

pattern abbrev Nil : Mu One sigs one
Nil = sup (end, tt) nil

pattern abbrev Cons : ℕ → Mu One sigs one → Mu One sigs one
Cons x r = sup (link, x) (cons r nil)

abbrev Flat : Mu One sigs one → Type 0
Flat Nil = Unit {0}
Flat (Cons x r) = (x ≡ 0) × Flat r

record Holds (P : Type 0) : Type 0 where
  it : P

t : (l : Mu One sigs one) → Holds (Flat l) → Flat l
t l h = search arith
";
    let (dir, cache) = project("unread", text);
    let out = Command::new(common::antt_program())
        .env("ANTT_CACHE_DIR", cache)
        .arg("report")
        .arg(dir.join("Lib.antt"))
        .output()
        .expect("antt runs");
    let _ = std::fs::remove_dir_all(&dir);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("a report");
    let all = report["declarations"].as_array().expect("declarations");
    let t = all.last().expect("t");
    assert_eq!(t["status"], "admitted", "{t}");
    let steps = t["steps"]["elaboration"].as_u64().expect("steps");
    assert!(steps < 20_000, "{steps}");
}

/// One long computation inside `omega` does not end the `search` that asked it.
#[test]
fn a_search_goes_on_without_an_omega_that_computes_too_long() {
    let head = "\
data Z : Type 0 where
  cz : ℕ → Z

abbrev slow : ℕ → ℕ
slow zero = 0
slow (suc n) = slow n

abbrev less : ℕ → ℕ
less zero = 0
less (suc n) = n

abbrev deep : ℕ → ℕ
deep zero = 0
deep (suc n) = less (deep n)

axiom up : Z → ℕ
axiom hv : (n : ℕ) → up (cz n) ≤ slow n

";
    let text = |goal: &str| {
        format!(
            "{head}t : (x : Z) → x ≡ cz 50000000 → {goal}\nt x e = search (arith, hv) fits 100\n"
        )
    };
    let (status, said) = of_t("long-omega", &text("up x ≡ up (cz 50000000)"));
    assert_eq!(status, "admitted", "{said}");
    // (at the next parts it has few steps, which the last one needs)
    let parts = format!(
        "{head}data W : Type 0 where
  nil : W
  p : ℕ → W → W

data Good : (W → W) → Type 0 where
  base : Good (λ w. w)
  more : (n : ℕ) (f : W → W) → Good f → Good (λ w. p n (f w))

t : (a b : ℕ) (x y : Z) → x ≡ cz 50000000 → y ≡ cz 50000000 → a ≤ b → Good (λ w. p a w) × (up x ≡ up (cz 50000000)) × (up y ≡ up (cz 50000000)) × (a + 1 ≤ b + 3)
t a b x y e e' h = search (arith, hv, base, more) fits 100
"
    );
    let (status, said) = of_t("long-omega-parts", &parts);
    assert_eq!(status, "admitted", "{said}");
    // (so too where it meets the call's ceiling on nesting: the task computes on after that stop)
    let deep = text("up x ≡ up (cz 50000000)").replace("≤ slow n", "≤ deep n");
    let (status, said) = of_t("deep-omega", &deep.replace(" fits 100", ""));
    assert_eq!(status, "admitted", "{said}");
    let refused = text("slow 50000000 ≤ up x → up x ≡ 1").replace("t : (x", "abbrev t : (x");
    let (status, said) = of_t("long-omega-no", &refused);
    assert_eq!(status, "rejected", "{said}");
    assert!(said.contains("`search` went on without it"), "{said}");
}

#[test]
fn a_record_that_holds_no_type_is_entered_whatever_its_universe() {
    let text = "record Big (A : Type 0) : Type 1 where
  it : A

record Below (a b : ℕ) : Type 0 where
  at : (i : ℕ) → i < a → i < b

axiom then : (a b c : ℕ) → Below a b → Below b c → Below a c

record Call (a : ℕ) : Type 1 where
  new : ℕ
  fits : Big (new < 9)
  ensures : Below a new

record Calls (a : ℕ) : Type 1 where
  one : Call a
  two : Call one.new

t : (a : ℕ) (c : Calls a) → Below a c.two.new
t a c = search (then, arith)
";
    let (status, said) = of_t("lifted", text);
    assert_eq!(status, "admitted", "{said}");
}

/// A fact that a lemma yields forward and that computes at length is left out, and the search goes on.
#[test]
fn a_look_at_a_fact_that_computes_at_length_is_broken_off() {
    let head = "\
data List : Type 0 where
  nil : List
  cons : ℕ → List → List

abbrev onto : ℕ → ℕ → List → List
onto a zero l = l
onto a (suc n) l = onto (a + 1) n (cons a l)

abbrev upto : ℕ → ℕ → List
upto a n = onto a n nil

abbrev len : List → ℕ
len nil = 0
len (cons x xs) = suc (len xs)

abbrev All : ℕ → Type 0
All zero = ℕ
All (suc n) = All n

axiom In : ℕ → List → Type 0
axiom member : (a b : ℕ) → a < b → In a (upto 0 b)
axiom again : (a b : ℕ) → a < b → In a (upto 1 b)
axiom all : (a b : ℕ) → a < b → All b
axiom empty : (a : ℕ) → In a nil → P a
axiom some : (a b : ℕ) (xs : List) → In a (cons b xs) → a < 2 ^ 63 → P a
axiom And : Type 0 → Type 0 → Type 0
axiom left : (A B : Type 0) → And A B → A
axiom right : (A B : Type 0) → And A B → B
axiom strict : (a b : ℕ) → a < b → P (suc (len (upto 0 b)))
axiom next : (a : ℕ) → P a → In a nil
axiom R : ℕ → ℕ → Type 0
axiom lt-R : (a b : ℕ) → a < b → R a b
axiom R-P : (a b : ℕ) → R a b → P a

";
    for (tag, fact, goal, list) in [
        ("a-goal", "In n xs", "In n xs", "member"),
        ("each-other", "P n", "P n", "member, again"),
        ("its-type", "P n", "P n", "all"),
        ("a-premise", "P n", "P n", "member, empty"),
        ("an-unknown", "In n (cons 3 xs)", "P n", "member, some"),
        ("an-argument", "In n xs", "In n xs", "strict, next"),
    ] {
        let text = format!(
            "{head}t : (n : ℕ) (xs : List) → n < 2 ^ 63 → And (And (And ({fact}) ℕ) ℕ) ℕ → {goal}\nt n xs h p = search ({list}, left)\n"
        );
        let (status, said, (steps, _)) = all_of_t(tag, &text);
        assert_eq!(status, "admitted", "{tag}: {said}");
        assert!(steps < 250_000, "{tag}: {steps} steps");
    }
    // (what lies behind two facts that are dear to tell apart is reached)
    let (one, other) = ("In 0 (upto 0 9000)", "In 0 (upto 0 9001)");
    let behind = format!(
        "{head}t : And ({one}) (And ({other}) (And (And (P 7) ℕ) ℕ)) → P 7\nt p = search (left, right)\n"
    );
    assert_eq!(of_t("behind", &behind).0, "admitted");
    // (nor do lemmas that go round spend the steps on such facts)
    let (a, b, c) = ("(upto 0 9000)", "(upto 0 9001)", "(upto 0 9002)");
    let round = format!(
        "{head}axiom T : List → List → List → Type 0\naxiom s1 : (a b c : List) → T a b c → T b a c\naxiom s2 : (a b c : List) → T a b c → T a c b\n\
         axiom end : T {a} {b} {c} → ℕ → P 7\n\nt : ℕ → And (And (And (T {a} {b} {c}) ℕ) ℕ) ℕ → P 7\nt n p = search (left, s1, s2, end)\n"
    );
    let (status, said, (steps, _)) = all_of_t("round", &round);
    assert_eq!(
        (status.as_str(), steps < 250_000),
        ("admitted", true),
        "{steps}: {said}"
    );
    // (a fact that only the look for an empty type leaves out is told of)
    let empty = format!(
        "{head}data Empty : Type 0 where\n\naxiom bad : In 0 nil → P 1 → Empty\n\n\
         t : P 1 → And (And (In 0 (upto 0 (2 ^ 63))) ℕ) ℕ → R 0 0\nt e p = search (left, bad)\n"
    );
    let (status, said) = of_t("empty", &empty);
    assert_eq!(status, "rejected");
    assert!(
        said.contains("Not every way was tried") && said.contains("A fact that `left` yields"),
        "{said}"
    );
    // (so in a clause, and in a case of an `elim`)
    let of = "(n : ℕ) (xs ys : List) → n < 2 ^ 63 → And (And (And (In n xs) ℕ) ℕ) ℕ → In n xs";
    let call = "search (member, left)";
    for (tag, clauses) in [
        (
            "clauses",
            format!("t n xs nil h p = {call}\nt n xs (cons a r) h p = {call}"),
        ),
        (
            "recursion",
            format!(
                "t n xs nil h p = {call}\nt n xs (cons a r) h p = search (member, left, t 0 xs r)"
            ),
        ),
        (
            "cases",
            format!(
                "t n xs ys h p = elim ys [ nil ↦ {call} | cons a nil ↦ {call} | cons a (cons b r) ↦ {call} ]"
            ),
        ),
    ] {
        let (status, said) = of_t(tag, &format!("{head}t : {of}\n{clauses}\n"));
        assert_eq!(status, "admitted", "{tag}: {said}");
    }
    // (and under `unfold … in`, and where a refusal is made again for its words)
    let unfolding =
        format!("{head}shut : ℕ\nshut = 0\n\nt : {of}\nt n xs ys h p = unfold shut in {call}\n");
    let (status, said, (steps, _)) = all_of_t("in-place", &unfolding);
    assert!(status == "admitted" && steps < 250_000, "{steps}: {said}");
    // (and so in a clause: beside an `unfold … in`, an `elim` in the list, a recursive call under a binder, an open type, a face)
    let fact = "And (And (And (In m nil) ℕ) ℕ) ℕ → In m nil";
    for (tag, body) in [
        ("clause-unfold", format!("unfold shut in {call}")),
        (
            "clause-elim",
            call.replace(
                "left",
                "left, (let k : ℕ = elim r [ nil ↦ 0 | cons b s ↦ b ] in k)",
            ),
        ),
        (
            "clause-binder",
            call.replace(
                "left",
                &format!("left, (let k : (m : ℕ) → m < 2 ^ 63 → {fact} = λ m. t m nil r in k)"),
            ),
        ),
        (
            "clause-open",
            format!("let y : P _ = step _ p0 in let x : In n xs = {call} in let z : P 1 = y in x"),
        ),
        (
            "clause-face",
            format!(
                "let k : (i : 𝕀) → [ i = 0 ] → In n xs = λ i. {call} in left _ _ (left _ _ (left _ _ p))"
            ),
        ),
    ] {
        let text = format!(
            "{head}shut : ℕ\nshut = 0\n\nt : {of}\nt n xs nil h p = left _ _ (left _ _ (left _ _ p))\nt n xs (cons a r) h p = {body}\n"
        );
        let (status, said, (steps, _)) = all_of_t(tag, &text);
        assert_eq!(status, "admitted", "{tag}: {said}");
        assert!(steps < 250_000, "{tag}: {steps}");
    }
    let again = format!(
        "{head}t : (n : ℕ) (xs : List) → n < 2 ^ 63 → In n nil → In n xs\nt n nil h p = p\nt n (cons a r) h p = let ih : In n r = t n r h p in {call}\n"
    );
    let (status, said) = of_t("again", &again);
    assert!(
        status == "rejected" && said.contains("A fact that `member` yields"),
        "{said}"
    );
    // (both readings of a clause have one term)
    let twice = format!(
        "{head}abbrev count : ℕ → ℕ\ncount zero = zero\ncount (suc n) = suc (count n)\n\n\
         axiom g1 : In 0 (cons 4000 (cons 4001 (cons 4002 (cons 4003 nil)))) → ℕ → R 0 0\naxiom g2 : P 1 → ℕ → R 0 0\naxiom g0 : R 0 0\n\n\
         t : ℕ → And (And (In 0 (cons (count 4000) (cons (count 4001) (cons (count 4002) (cons (count 4003) nil))))) (P 1)) ℕ → R 0 0\n\
         t zero p = search (left, right, g1, g2)\nt (suc n) p = g0\n"
    );
    let (status, said) = of_t("twice", &twice);
    assert_eq!(status, "admitted", "{said}");
    // (also where the call names a `where` function)
    let with_where = twice.replace("g1, g2)\n", "g1, g2, w)\n  where\n    w : ℕ\n    w = 3\n");
    let (status, said) = of_t("twice-where", &with_where);
    assert_eq!(status, "admitted", "{said}");
    // (and under `unfold … in`, with a look that is dear the first time alone)
    let in_place = (twice.replace("400", "3000"))
        .replace("\nt : ℕ", "\nshut : ℕ\nshut = 0\n\nt : ℕ")
        .replace("p = search", "p = unfold shut in search");
    let (status, said) = of_t("twice-in-place", &in_place);
    assert_eq!(status, "admitted", "{said}");
    // (a fact at such a numeral that computes nothing is used)
    let kept = "t : (n : ℕ) → n < 2 ^ 63 → P n\nt n h = search (lt-R, R-P)\n";
    assert_eq!(of_t("kept", &format!("{head}{kept}")).0, "admitted");
    let none = "t : (n : ℕ) (xs : List) → n < 2 ^ 63 → In n xs\nt n xs h = search (member)\n";
    let (status, said) = of_t("none", &format!("{head}{none}"));
    assert_eq!(status, "rejected");
    assert!(
        said.contains("Not every way was tried")
            && said.contains("A fact that `member` yields, and maybe others, was left out"),
        "{said}"
    );
}

/// A proof that takes another module's private field of what a variable gives is not offered; it has the mark unless the variable's type has to be computed.
#[test]
fn a_proof_with_a_private_field_is_not_offered() {
    let other = "from Prim.Native.Nat use ℕ, ◌≤◌, ◌+◌

pub record R : Type 0 where
  shut : ℕ
  pub seen : ℕ

abbrev pub Up : R → Type 0
Up r = r.shut ≤ r.shut + 1

abbrev pub All : Type 0
All = (f : ℕ → R) → Up (f 0)
";
    let text = "mod Other
from Prim.Native.Nat use ℕ, zero, suc, ◌≤◌, ◌+◌
from Prim.Native.Nat.Arith use arith
from scratch.Other use R, Up, All

abbrev result : (f : ℕ → R) → Up (f 0)
result f = search arith

abbrev component : (p : R × R) → Up p.0
component p = search arith

abbrev first : (p : (ℕ → R) × ℕ) → Up (p.0 0)
first p = search arith

abbrev F : ℕ → Type 0
F zero = R
F (suc n) = F n

abbrev computed : (g : (n : ℕ) → F n) → Up (g 2)
computed g = search arith

abbrev seen : (g : (n : ℕ) → F n) → (g 2).seen ≤ (g 2).seen + 1
seen g = search arith

abbrev near : (g : (n : ℕ) → F n) → (g 2).seen ≤ (g 2).seen + 1
near g = search arith steps 5000

abbrev dear : (g : (n : ℕ) → F n) → (g 300000).seen ≤ (g 300000).seen + 1
dear g = search arith steps 5000

abbrev bound : All
bound = search arith

abbrev public : (f : ℕ → R) → (f 0).seen ≤ (f 0).seen + 1
public f = search arith
";
    let (dir, cache) = project("private", text);
    std::fs::write(dir.join("Other.antt"), other).unwrap();
    let out = Command::new(common::antt_program())
        .env("ANTT_CACHE_DIR", cache)
        .arg("check")
        .arg(dir.join("Lib.antt"))
        .output()
        .expect("antt runs");
    let _ = std::fs::remove_dir_all(&dir);
    let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    // (a note's first line ends in its declaration's name; the offer stands below it)
    let notes = said.split("`search` stands in").skip(1);
    let offered: Vec<bool> = notes.map(|it| it.contains("write that term")).collect();
    let names = "result component first computed seen near dear bound public".split(' ');
    let offered: Vec<&str> = names
        .zip(offered)
        .filter(|it| it.1)
        .map(|it| it.0)
        .collect();
    assert_eq!(offered, ["seen", "near", "public"], "{said}");
    let notes = said.split("`search` stands in").skip(1);
    let marked = notes.filter(|it| it.contains("‹private scratch.Other.R.shut›"));
    assert_eq!(marked.count(), 4);
}

/// Under `×` and `→` too, the type of an argument may project from a bundle that has unfolded.
#[test]
fn a_bundle_that_unfolds_is_read_under_binders() {
    let text = "from std.Logic use ◌↔◌
from Prim.Native.Nat use ℕ, ◌+◌

record Alg : Type 1 where
  R : Type 0

abbrev nat_alg : Alg
nat_alg = record { R = ℕ }

mod _ (K : (A : Alg) → A.R → ℕ → Type 0) (e : ℕ) (h : K nat_alg e 3) where
  pair : ((A : Alg) (e : A.R) (a b : ℕ) → (K A e a × K A e b) ↔ K A e (a + b)) → K nat_alg e 1 × K nat_alg e 2
  pair l = simp l h

  arrow : ((A : Alg) (e : A.R) (a b : ℕ) → (K A e a → K A e b) ↔ K A e (a + b)) → K nat_alg e 1 → K nat_alg e 2
  arrow l = simp l h
";
    let (dir, cache) = project("bundle", text);
    let out = Command::new(common::antt_program())
        .env("ANTT_CACHE_DIR", cache)
        .arg("check")
        .arg(dir.join("Lib.antt"))
        .output()
        .expect("antt runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// The matcher that the tactics share reads a record value against a variable by η, either way round.
#[test]
fn a_record_value_fits_a_variable_by_its_fields() {
    let text = "record Box : Type 0 where
  low : ℕ
  high : ℕ
  more : ℕ

abbrev Fits : Box → Type 0
Fits b = b.low ≤ b.high

abbrev less : ℕ → ℕ → ℕ
less zero n = zero
less (suc m) zero = suc m
less (suc m) (suc n) = less m n

room : Box → ℕ
room b = b.high + b.more

enough : (b : Box) → Fits b → b.low ≤ room b
unfolding room
enough b h = omega arith

mod _ (b : Box) (h : Fits b) where
  solved_in_part : b.low ≤ room b + 1
  solved_in_part = omega (arith, enough _ h)

  searched : b.low ≤ room b
  searched = search (enough _ h)

mod _ (g : ℕ × ℕ → ℕ) (h : ℕ → ℕ × ℕ) (p : ℕ × ℕ) (a : ℕ) where
  by_simp : ((x y : ℕ) → g (x, y) ≡ x) → g p ≡ p.0
  by_simp at = simp at

  by_rw : ((x y : ℕ) → g (x, y) ≡ x) → g p ≡ p.0
  by_rw at = rw at (λ _. p.0)

  by_search : ((x y : ℕ) → P (g (x, y))) → P (g p)
  by_search at = search

  a_premise : (Q : ℕ × ℕ → Type 0) → ((x y : ℕ) → Q (x, y) → P x) → Q p → P p.0
  a_premise Q at q = search

  by_hlevel : (R : ℕ × ℕ → Type 0) → ((x y : ℕ) → IsProp (R (x, y))) → IsProp (R p)
  by_hlevel R at = hlevel

  told_later : (R : ℕ × ℕ → ℕ × ℕ → ℕ → Type 0) → ((c : ℕ × ℕ) (w : ℕ) → IsProp (R (c.0, w) c w)) → IsProp (R p (p.0, a) p.1)
  told_later R at = hlevel

  by_omega : ((x y : ℕ) → x ≤ g (x, y)) → p.0 ≤ g p + 1
  by_omega at = omega (arith, at)

  the_other_way : ((x : ℕ) → g (h x) ≡ x) → g ((h a).0, (h a).1) ≡ a
  the_other_way at = simp at

  the_long_way : ((x : ℕ) → g ((h x).0, (h x).1) ≡ x) → g (h a) ≡ a
  the_long_way at = simp at

  after_the_others : ((x y : ℕ) → g (x, y) ≡ x) → g p ≡ 5 → g p ≡ 5
  after_the_others at m = simp (at, m)

  projected : ((c : ℕ × ℕ) → g (c.0, c.1) ≡ c.0) → g p ≡ p.0
  projected at = simp at

  beside_a_late_fit : ((x y : ℕ) → g (x, y) ≡ x) → ((n : ℕ) → less n 0 ≡ n) → P (p.0 + a) → P (g p + less (suc a) 1)
  beside_a_late_fit at l q = search (at, l, q)

  at_a_unit : (k : ℕ × Unit {0} → ℕ) (c : Unit {0}) (q : ℕ × Unit {0}) → ((x : ℕ) → k (x, c) ≡ x) → k q ≡ q.0
  at_a_unit k c q at = simp at

  apart : ((x : ℕ) → g (x, x) ≡ x) → g p ≡ p.0
  apart at = simp at
";
    for d in report("eta", text)["declarations"].as_array().unwrap() {
        let proved = d["status"] == "admitted" || d["status"] == "axiom";
        assert_eq!(proved, d["name"] != "apart", "{d}");
    }
}

/// Two functions hold one node for equal cases or one each, by how they came into the session. No verdict turns on that.
#[test]
fn a_verdict_does_not_turn_on_which_nodes_are_shared() {
    let case = "P (elim y as M [ one ↦ w (w one) | two ↦ w (w two) ])";
    let rules = (1..8).map(|i| {
        let below = i - 1;
        format!("abbrev L{i} : (Two → Type 0) → Two → Type 0\nL{i} P y = ({case} → {case}) → L{below} P y\n\n")
    });
    let text = "data Two : Type 0 where
  one two : Two

abbrev M : Two → Type 0
M _ = Two

mod _ (h : Two → Two) where
  abbrev f : Two → Two
  f x = elim x as M [ one ↦ h one | two ↦ h two ]

  abbrev g : Two → Two
  g x = elim x as M [ one ↦ h one | two ↦ h two ]

late_NAME : (h : Two → Two) (Q : Two → Type 0) → ((x : Two) → Q (f h x)) → (y : Two) → Q (g h y)
late_NAME h Q at y = search at

w : Two → Two
w x = x

abbrev L0 : (Two → Type 0) → Two → Type 0
L0 P y = Two → CASE

RULESmodule _ (P : Two → Type 0) (y : Two) (A B C D : Type 0) (good : (x : Two) → A → P x) (a : B → A) (b : C → B) (c : D → C) (d : D) where
  handed_NAME : L7 P y
  handed_NAME r0 r1 r2 r3 r4 r5 r6 u = search
"
    .replace("CASE", case)
    .replace("RULES", &rules.collect::<String>());
    let (dir, _) = project("late-fit", "");
    for name in ["first", "renamed"] {
        std::fs::write(dir.join("Lib.antt"), text.replace("NAME", name)).unwrap();
        let out = Command::new(common::antt_program())
            .env("ANTT_CACHE_DIR", dir.join("cache"))
            .arg("check")
            .arg(dir.join("Lib.antt"))
            .output()
            .expect("antt runs");
        assert!(out.status.success(), "{name}: {out:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The last try, which reads numerals as successors, finds the argument of a function field, also after that type was met under a field that was left.
#[test]
fn a_function_field_gives_its_argument_after_fields_were_left() {
    let text = "data Fin : ℕ → Type 0 where
  fz : {n : ℕ} → Fin (suc n)
  fs : {n : ℕ} → Fin n → Fin (suc n)

record Walk : Type 0 where
  start : Fin 3
  stop : Fin 3
  next : Fin 3 → Fin 3

w : Walk
w = search fz

t : (x : Fin 3) → w.next x ≡ x
unfolding w
t x = λ i. x
";
    let (status, said) = of_t("left", text);
    assert_eq!(status, "admitted", "{said}");
}
