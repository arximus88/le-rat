// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! Cost guards: what the check of the written clauses (docs/elaborator/s6-what-the-kernel-is-asked.md) costs a `mutual` function block. The members' eliminators
//! are bound outside their arguments, so that two unfoldings of a member share their cases, and the members name one definition for each motive and case.

/// The elaboration and the kernel steps of a block, all of whose `members` are admitted. Each member is reported with its own admission's
/// steps and its auxiliary definitions', and the first with the block's elaboration and every clause's question: so they are summed.
fn steps_of_the_block(checked: &antt_elab::session::Checked, members: &[&str]) -> (u64, u64) {
    members.iter().fold((0, 0), |(e, k), m| {
        let d = (checked.decls.iter())
            .find(|d| d.name == *m)
            .unwrap_or_else(|| panic!("no declaration {m}: {:?}", checked.decls));
        assert_eq!(d.status, antt_elab::session::Status::Admitted, "{d:?}");
        (e + d.steps.elaboration, k + d.steps.kernel)
    })
}

/// Three sorts of `n` constructors each and a block of three functions over them. `siblings`: each clause calls all three members;
/// else each calls its own member three times, but for the first constructor of a sort: its first field is of the next sort (A, B, C, A),
/// and its clause calls that sort's member there. A block is cut by the calls that join its members (matches 11.9), so those three calls
/// join the members in a ring, and the block stays whole on both sides: what the two sides are to be compared by is the calls alone.
fn three_sorts(n: usize, siblings: bool) -> String {
    use std::fmt::Write;
    let sorts = [("A", "a"), ("B", "b"), ("C", "c")];
    let next = |s: &str| match s {
        "A" => "B",
        "B" => "C",
        _ => "A",
    };
    let mut t = String::from(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\ninfixl 6 ◌+◌\n◌+◌ : ℕ → ℕ → ℕ\nzero + m = m\nsuc k + m = suc (k + m)\nmutual\n",
    );
    for (s, c) in sorts {
        write!(t, "  data {s} : Type 0 where\n    {c}0 : ℕ → {s}\n").unwrap();
        for k in 1..n {
            match (siblings, k) {
                (true, _) => writeln!(t, "    {c}{k} : A → B → C → ℕ → {s}").unwrap(),
                (false, 1) => {
                    writeln!(t, "    {c}{k} : {} → {s} → {s} → ℕ → {s}", next(s)).unwrap()
                }
                (false, _) => writeln!(t, "    {c}{k} : {s} → {s} → {s} → ℕ → {s}").unwrap(),
            }
        }
    }
    t.push_str("mutual\n");
    for (s, c) in sorts {
        write!(t, "  size{s} : {s} → ℕ\n  size{s} ({c}0 x0) = suc x0\n").unwrap();
        for k in 1..n {
            let (f, g, h) = match (siblings, k) {
                (true, _) => ("A", "B", "C"),
                (false, 1) => (next(s), s, s),
                (false, _) => (s, s, s),
            };
            writeln!(
                t,
                "  size{s} ({c}{k} x0 x1 x2 x3) = suc (size{f} x0 + size{g} x1 + size{h} x2 + x3)"
            )
            .unwrap();
        }
    }
    t
}

fn checked(text: String) -> antt_elab::session::Checked {
    antt_terms::with_large_stack(move |stack| antt_elab::session::check_file(&text, stack))
}

/// A call of a sibling costs the kernel less than twice what a call of the member itself costs.
#[test]
fn sibling_calls_cost_the_kernel_about_what_a_members_own_calls_cost() {
    let [with, without] = [true, false].map(|siblings| {
        steps_of_the_block(
            &checked(three_sorts(16, siblings)),
            &["sizeA", "sizeB", "sizeC"],
        )
        .1
    });
    assert!(
        with * 10 <= without * 18,
        "{with} kernel steps with sibling calls, {without} without: over 1.8 times"
    );
}

/// The block, with `abbrev`, and for each constructor a lemma: `lemma` of the sort, the constructor and the sum of the recursive calls.
fn with_lemmas(n: usize, lemma: impl Fn(&str, String, &str) -> String) -> String {
    let text = three_sorts(n, true)
        .replace("mutual\n  sizeA", "abbrev mutual\n  sizeA")
        .replace("\n◌+◌ :", "\nabbrev ◌+◌ :");
    let each = [("A", "a"), ("B", "b"), ("C", "c")]
        .into_iter()
        .flat_map(|it| (1..n).map(move |k| (it, k)));
    let sum = "suc (sizeA x0 + sizeB x1 + sizeC x2 + x3)";
    let lemmas: String = each
        .map(|((s, c), k)| lemma(s, format!("{c}{k}"), sum))
        .collect();
    format!("{text}data Eq' (a : ℕ) : ℕ → Type 0 where\n  rfl' : Eq' a a\n{lemmas}")
}

/// A lemma that holds by `rfl'`, after ι on one side and an unfolding for each recursive call on the other, meets the cases by identity: it pays
/// no more than a step or so for each (fixture MutualUnfoldingsShareTheirCases).
#[test]
fn two_unfoldings_of_a_mutual_function_share_their_cases() {
    let lemma = |s: &str, c: String, sum: &str| {
        format!(
            "abbrev unf_{c} : (x0 : A) (x1 : B) (x2 : C) (x3 : ℕ) → Eq' (size{s} ({c} x0 x1 x2 x3)) ({sum})\nunf_{c} x0 x1 x2 x3 = rfl'\n"
        )
    };
    let [small, large] = [8, 32].map(|n| {
        steps_of_the_block(
            &checked(with_lemmas(n, lemma)),
            &["unf_a1", "unf_b2", "unf_c3"],
        )
    });
    assert!(
        large.0 <= 2 * small.0 && large.1 <= 3 * small.1,
        "{small:?} steps at 8 constructors a sort, {large:?} at 32"
    );
}

/// A block of proofs about the block, each clause of which calls all three members (fixture MutualProofBlockSiblingCalls), grows with its clauses.
#[test]
fn a_mutual_proof_block_with_sibling_calls_grows_with_its_clauses() {
    let same = |s: &str, x: &str| format!("Eq' (size{s} {x}) (size{s} {x})");
    let lemma = |s: &str, c: String, _: &str| {
        let (a, b, of_c, goal) = (
            same("A", "x0"),
            same("B", "x1"),
            same("C", "x2"),
            same(s, &format!("({c} x0 x1 x2 x3)")),
        );
        format!(
            "abbrev lem_{c} : (x0 : A) (x1 : B) (x2 : C) (x3 : ℕ) → {a} → {b} → {of_c} → {goal}\nlem_{c} x0 x1 x2 x3 h0 h1 h2 = rfl'\n"
        )
    };
    let [small, large] = [16, 32].map(|n| {
        let member = |(s, c): (&str, &str)| {
            let clause = |k| format!("  ok{s} ({c}{k} x0 x1 x2 x3) = lem_{c}{k} x0 x1 x2 x3 (okA x0) (okB x1) (okC x2)\n");
            format!("  ok{s} : (t : {s}) → {}\n  ok{s} ({c}0 x0) = rfl'\n{}", same(s, "t"), (1..n).map(clause).collect::<String>())
        };
        let block: String = [("A", "a"), ("B", "b"), ("C", "c")].map(member).concat();
        let (e, k) = steps_of_the_block(&checked(format!("{}abbrev mutual\n{block}", with_lemmas(n, lemma))), &["okA", "okB", "okC"]);
        e + k
    });
    assert!(
        2 * large <= 5 * small,
        "{small} steps at 16 constructors a sort, {large} at 32"
    );
}
