// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! The clause compiler end to end (spec §6 through the kernel's front door): functions written
//! by clauses elaborate to eliminators, are admitted by the kernel, and compute.

use super::{
    HONEST_AND_LIAR, KERNEL_ONLY_FACE, KERNEL_ONLY_ID, KERNEL_ONLY_PRE, KERNELS_KIND, KERNELS_WORDS,
};
use crate::session::check_file;

fn nf(src: &str, name: &str) -> String {
    let (src, name) = (src.to_string(), name.to_string());
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        c.normal_form(&name).unwrap_or_else(|e| {
            panic!(
                "{name} not admitted ({e}): {:#?}",
                c.decls
                    .iter()
                    .filter(|d| !d.errors.is_empty())
                    .collect::<Vec<_>>()
            )
        })
    })
}

#[test]
fn where_blocks_are_lifted_at_the_leaf() {
    // spec §4.12: a `where`-bound function is elaborated at its clause's leaf and admitted ahead
    // of the declaration as `<decl>.@where.<name>`; a hole in its body lists the clause's pattern
    // variables; its own structural recursion is by the ordinary rule, an error located in the block
    let src = format!(
        "{NAT}{VEC}abbrev vlast : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → A\nvlast {{A}} (cons x xs) = go x xs where\n  go : {{k : ℕ}} → A → Vec A k → A\n  go x nil = x\n  go x (cons y ys) = go y ys\n\nabbrev two : ℕ\ntwo = vlast (cons zero (cons (suc zero) (cons (suc (suc zero)) nil)))\n"
    );
    assert_eq!(nf(&src, "two"), "suc (suc zero)");
    let (aux, status) = antt_terms::with_large_stack({
        let src = src.clone();
        move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == "vlast").expect("vlast");
            (
                d.auxiliary
                    .iter()
                    .map(|a| a.name.to_string())
                    .collect::<Vec<_>>(),
                format!("{:?}", d.status),
            )
        }
    });
    assert_eq!(status, "Admitted");
    assert_eq!(aux, vec![super::own("vlast.@where.go")]);
    // a hole in a where body: the clause's variables, then the helper's own
    let held = src.replace("  go x nil = x\n", "  go x nil = {! !}\n");
    assert_ne!(held, src);
    let ctx = antt_terms::with_large_stack(move |_| {
        let c = check_file(&held, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "vlast").expect("vlast");
        assert_eq!(d.errors.len(), 0, "{:?}", d.errors);
        d.goals[0].context_text()
    });
    assert!(
        ctx.contains("x' : A") && ctx.contains("\nxs : Vec A ") && ctx.ends_with("\nx : A"),
        "{ctx}"
    );
    // the helper's own recursion is structural by the ordinary rule; a call no split expresses
    // is refused at the call, inside the block
    let bad = src.replace(
        "  go x (cons y ys) = go y ys\n",
        "  go x (cons y ys) = go x (cons y ys)\n",
    );
    let (kind, _msg) = first_error(&bad, "vlast");
    assert_eq!(kind, "NotStructural");
    // two clauses each with a helper of the same name: the second is `<decl>.@where.<name>.@again-2`
    let src2 = format!(
        "{NAT}abbrev f : ℕ → ℕ\nf zero = h where\n  h : ℕ\n  h = zero\nf (suc n) = h where\n  h : ℕ\n  h = suc n\n"
    );
    let aux = antt_terms::with_large_stack(move |_| {
        let c = check_file(&src2, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "f").expect("f");
        assert_eq!(format!("{:?}", d.status), "Admitted", "{:?}", d.errors);
        d.auxiliary
            .iter()
            .map(|a| a.name.to_string())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        aux,
        vec![super::own("f.@where.h"), super::own("f.@where.h.@again-2")]
    );
}

/// The cases of an `elim [ … ]` with no scrutinee are read as clauses at the declaration's end, after every branch of the disjunction has lifted
/// the block's functions for itself. The other branch's function takes a proof of a face that does not hold where the case stands.
#[test]
fn a_case_of_a_bare_elim_calls_the_where_function_of_its_own_branch() {
    let computed = |faces: &str, call: &str, block: &str| {
        let src = format!(
            "{NAT}abbrev outer : (i j : 𝕀) → {faces}ℕ → ℕ\nouter i j n = {call}\n  where\n{block}\nabbrev at : ℕ\nat = outer 1 0 (suc zero)\n"
        );
        nf(&src, "at")
    };
    let sibling =
        "  h : ℕ → ℕ\n  h x = suc x\n  f : ℕ → ℕ\n  f = elim [ zero ↦ h n | suc m ↦ h m ]\n";
    let its_own = "  f : ℕ → ℕ → ℕ\n  f t = elim [ zero ↦ go zero | suc (m → h) ↦ h ]\n    where\n    go : ℕ → ℕ\n    go zero = t\n    go (suc k) = t\n";
    for faces in [
        "[ i = 1 ∨ j = 0 ] → ",
        "[ i = 0 ∨ i = 1 ] → [ j = 0 ∨ j = 1 ] → ",
    ] {
        assert_eq!(computed(faces, "f n", sibling), "suc zero", "{faces}");
        assert_eq!(computed(faces, "f n n", its_own), "suc zero", "{faces}");
    }
}

/// In a declaration that writes an `unfold … in`, here in its signature, the clauses of a function that matches are read at the declaration's end too.
#[test]
fn a_clause_that_is_read_after_every_branch_calls_the_where_function_of_its_own_branch() {
    let src = format!(
        "{NAT}g : ℕ\ng = zero\n\ndata Is : ℕ → Type 0 where\n  is : Is zero\n\n\
         abbrev outer : (i j : 𝕀) → (unfold g in Is g) → [ i = 1 ∨ j = 0 ] → ℕ → ℕ\nouter i j u n = f n\n  where\n  \
         h : ℕ → ℕ\n  h x = x\n  f : ℕ → ℕ\n  f zero = h zero\n  f (suc m) = zero\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "outer").expect("outer");
        assert_eq!(format!("{:?}", d.status), "Admitted", "{:?}", d.errors);
    });
}

#[test]
fn a_where_functions_type_names_earlier_siblings_as_its_body_does() {
    // spec §4.12 "where": the admitted TYPE of a lifted function keeps an
    // earlier function of its block as the reference `<decl>.@where.g …` — the spelling its body
    // and every use have — instead of that function's unfolding, so the kernel's same-head
    // comparison of the type with a use never has to normalize both (with the sibling inlined
    // in the type only, the translated cubical library's `Iso` records built from
    // four helpers pay ≈1 M conversion steps per proof field)
    let src = format!(
        "{NAT}abbrev Holds : (ℕ → ℕ) → Type 0\nHolds f = ℕ\n\nabbrev w : ℕ → ℕ\nw n = h where\n  g : ℕ → ℕ\n  g m = suc m\n  h : Holds g\n  h = g n\n\nabbrev one : ℕ\none = w zero\n"
    );
    assert_eq!(nf(&src, "one"), "suc zero");
    let (tys, bodies) = antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "w").expect("w");
        assert_eq!(format!("{:?}", d.status), "Admitted", "{:?}", d.errors);
        (
            d.auxiliary
                .iter()
                .map(|a| (a.name.to_string(), a.ty.to_string()))
                .collect::<Vec<_>>(),
            d.auxiliary
                .iter()
                .map(|a| a.body.to_string())
                .collect::<Vec<_>>(),
        )
    });
    assert_eq!(tys.len(), 2, "{tys:?}");
    assert_eq!(tys[0].0, super::own("w.@where.g"));
    assert_eq!(tys[1].0, super::own("w.@where.h"));
    // h's type and body both name g by its lifted definition, applied to the clause's variable
    assert!(
        tys[1].1.contains("w.@where.g") && !tys[1].1.contains("suc"),
        "h's admitted type: {}",
        tys[1].1
    );
    assert!(bodies[1].contains("w.@where.g"), "h's body: {}", bodies[1]);
}

#[test]
fn tuple_patterns_take_the_argument_apart_before_the_leaf() {
    // matches §8.1 as built: `swap (a , b)` takes the argument apart into component variables (the
    // `×` type's eliminator, by its η); a hole there lists the components and not the argument;
    // the confirmation reads the tuple back as the record of them
    let src = format!(
        "{NAT}abbrev swap : ℕ × ℕ → ℕ × ℕ\nswap (a , b) = (b , a)\nabbrev two : ℕ\ntwo = (swap (zero , suc (suc zero))).0\n"
    );
    assert_eq!(nf(&src, "two"), "suc (suc zero)");
    let held = src.replace("= (b , a)", "= {! !}");
    let ctx = antt_terms::with_large_stack(move |_| {
        let c = check_file(&held, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "swap").expect("swap");
        assert_eq!(d.errors.len(), 0, "{:?}", d.errors);
        d.goals[0].context_text()
    });
    assert_eq!(ctx, "a : ℕ\nb : ℕ");
    // a dependent elimination through the pair: the goal is restated over the components, so
    // each case is checked at its own tuple (`P (true , false)`), and the definition computes
    let dep = format!(
        "{NAT}abbrev P : Bool × Bool → Type 0\nP (true , _) = ℕ\nP (false , _) = Bool\nabbrev d : (p : Bool × Bool) → P p\nd (true , b) = zero\nd (false , b) = b\nabbrev x : ℕ\nx = d (true , false)\nabbrev y : Bool\ny = d (false , true)\n"
    );
    assert_eq!(nf(&dep, "x"), "zero");
    assert_eq!(nf(&dep, "y"), "true");
    // recursion through a component, its sibling varied (the components of an argument are
    // arguments: `f` on the pair is its curried self)
    let rec = format!(
        "{NAT}abbrev f : ℕ × ℕ → ℕ\nf (zero , n) = n\nf (suc m , n) = f (m , suc n)\nabbrev five : ℕ\nfive = f (suc (suc zero) , suc (suc (suc zero)))\n"
    );
    assert_eq!(nf(&rec, "five"), "suc (suc (suc (suc (suc zero))))");
    // arity is exact
    let bad = format!("{NAT}abbrev f : ℕ × ℕ → ℕ\nf (a , b , c) = a\n");
    let (kind, _msg) = first_error(&bad, "f");
    assert_eq!(kind, "TypeMismatch");
}

fn first_error(src: &str, name: &str) -> (String, String) {
    let (src, name) = (src.to_string(), name.to_string());
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c
            .decls
            .iter()
            .find(|d| d.name == name)
            .unwrap_or_else(|| panic!("no declaration {name}"));
        let e = d.errors.first().unwrap_or_else(|| {
            panic!(
                "{name} has no error: {:?}, {} goal(s), obligations {:?}",
                d.status,
                d.goals.len(),
                (d.obligations.iter().map(|o| &o.ty.glued)).collect::<Vec<_>>()
            )
        });
        (e.kind.name(), e.words().into_owned())
    })
}

/// `name` has no error and is not admitted: what it leaves open is told as obligations. Gives the edit that decides each: `g {n = ▢}` for an implicit argument that is
/// left out, `▢` for a `_`.
fn left_open(src: &str, name: &str) -> Vec<String> {
    let (src, name) = (src.to_string(), name.to_string());
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = (c.decls.iter().find(|d| d.name == name))
            .unwrap_or_else(|| panic!("no declaration {name}"));
        assert!(d.errors.is_empty(), "{name}: {:?}", d.errors);
        assert_eq!(d.status, crate::session::Status::Unsolved, "{name}");
        (d.obligations.iter())
            .map(|o| (o.decided_by.first()).map_or(String::new(), |e| e.edit.clone()))
            .collect()
    })
}

/// A refusal that shows a variable which the text does not name says so, as a goal's context does, in words and as data.
/// `all`: the signature's implicit `A`, which the clause passes over. With `A` bound on the left, as the words advise, the refusal says no such thing,
/// and its two types paste back: `pasted` is admitted. `quiet`: a variable that stands only in an implicit argument that the text leaves out is not
/// shown, and is not told of.
#[test]
fn a_refusal_says_which_of_the_variables_that_it_shows_the_text_does_not_name() {
    const PRE: &str = "data Bool : Type 0 where\n  true false : Bool\n\ninfixr 20 ◌∷◌\ndata List (A : Type 0) : Type 0 where\n  [] : List A\n  ◌∷◌ : A → List A → List A\n\n";
    const SIG: &str = "all : {A : Type 0} → (A → Bool) → List A → Bool\nall p [] = true\n";
    let refusal = |text: &str, name: &str| {
        let c = check_file(&format!("{PRE}{text}"), antt_terms::StackBudget::UNLIMITED);
        let d = (c.decls.iter().find(|d| d.name == name)).unwrap_or_else(|| panic!("no {name}"));
        let e = d
            .errors
            .first()
            .unwrap_or_else(|| panic!("{name} has no error"));
        let named: Vec<String> = (e.related.iter())
            .filter_map(|r| match r {
                crate::elab::error::Related::NotInScope { name } => Some(name.clone()),
                _ => None,
            })
            .collect();
        // (the same in the finding's reason, for a caller in Rust: `crate::matter::reason`)
        if let Some(crate::matter::Matter::TypeMismatch(found)) = e.message.matter() {
            use crate::matter::reason::{Clause, Unnamed};
            let crate::matter::type_mismatch::Finding::OfATerm { reason, .. } = &**found else {
                panic!("{found:?}")
            };
            let as_data: Vec<&str> = (reason.0.iter())
                .filter_map(|clause| match clause {
                    Clause::NotInScope { variables } => Some(variables),
                    _ => None,
                })
                .flatten()
                .map(|one| match one {
                    Unnamed::Variable { shown_as } => shown_as.spelled(),
                    other => panic!("{other:?}"),
                })
                .collect();
            assert_eq!(as_data, named);
        } else {
            // (the plain mismatch is converted: it must not pass here unlooked at)
            assert!(
                !e.words().contains("expected type `"),
                "no matter: {}",
                e.words()
            );
        }
        (e.words().into_owned(), named)
    };
    // (a recursive call is read as any application is, docs/elaborator/matches/ §13.6: its own `{A}` is still open where its first argument is read, and is shown so, and explained.)
    let (said, named) = refusal(&format!("{SIG}all p (a ∷ l) = all a l\n"), "all");
    assert!(
        said.contains("expected type `?0 a l p → Bool`, but this has type `A` — here `?0` is the implicit argument {A} of `all`"),
        "{said}"
    );
    assert!(
        said.contains("`A` is not in scope here, so what is shown does not paste back as it stands; if its clause passes it over on the left, as `_` or an implicit argument, name it there first: `{name = …}`"),
        "{said}"
    );
    assert_eq!(named, ["A"]);
    let (said, named) = refusal(&format!("{SIG}all {{A = A}} p (a ∷ l) = all a l\n"), "all");
    assert!(
        said.contains("expected type `?0 A a l p → Bool`, but this has type `A`"),
        "{said}"
    );
    assert!(!said.contains("not in scope"), "{said}");
    assert_eq!(named, [""; 0]);
    // (with the call's implicit written too, the two types are the text's own)
    let (said, named) = refusal(
        &format!("{SIG}all {{A = A}} p (a ∷ l) = all {{A = A}} a l\n"),
        "all",
    );
    assert!(
        said.contains("expected type `A → Bool`, but this has type `A`"),
        "{said}"
    );
    assert!(!said.contains("not in scope"), "{said}");
    assert_eq!(named, [""; 0]);
    nf(
        &format!(
            "{PRE}pasted : {{A : Type 0}} → (A → Bool) → List A → Bool\npasted p [] = true\npasted {{A = A}} p (a ∷ l) = let f : A → Bool = p in let x : A = a in f x\n"
        ),
        "pasted",
    );
    let (said, named) = refusal(
        "quiet : {A : Type 0} → List A → Bool → List Bool\nquiet l b = b\n",
        "quiet",
    );
    assert!(
        said.contains("expected type `List Bool`, but this has type `Bool`"),
        "{said}"
    );
    assert_eq!(named, [""; 0], "{said}");
    // (a refusal that prints one term says it too)
    let (said, named) = refusal("one : {A : Type 0} → A → Bool\none a = a true\n", "one");
    assert!(said.contains("`A` is not in scope here, "), "{said}");
    assert_eq!(named, ["A"]);
    // A path constructor's case at a fixed index is refused at a face, and the refusal shows the case by the clause's own names. The text does name those, so nothing is said, nor of a field that the clause leaves as `_`.
    const PATHS: &str = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata Vc : ℕ → Type 0 where\n  vc : (n : ℕ) → Vc n\n\n\
                         data T : ℕ → Type 0 where\n  ct : (n : ℕ) → T n\n  pt : (n : ℕ) (v : Vc n) (i : 𝕀) → T n [ i = 0 ↦ ct n | i = 1 ↦ ct n ]\n\n";
    let (said, named) = refusal(
        &format!(
            "{PATHS}abbrev written : T (suc zero) → ℕ\nwritten (ct n) = suc zero\nwritten (pt m u i) = zero\n"
        ),
        "written",
    );
    let shows = |said: &str, name: &str| {
        said.split(|c: char| !c.is_alphanumeric() && c != '\'')
            .any(|word| word == name)
    };
    assert!(shows(&said, "m") && shows(&said, "u"), "{said}");
    assert_eq!(named, [""; 0], "{said}");
    let (said, named) = refusal(
        &format!(
            "{PATHS}abbrev blank : T (suc zero) → ℕ\nblank (ct n) = suc zero\nblank (pt _ _ i) = zero\n"
        ),
        "blank",
    );
    assert_eq!(named, [""; 0], "{said}");
}

/// A clause or a case that does not hold by computation is told by its number and its two sides. (No text is known to draw the refusal: a hook says that the sides differ.)
#[test]
fn a_clause_that_does_not_hold_is_told_by_its_sides() {
    for u in [
        "u zero = Type 0 → Type 0\nu (suc n) = u n",
        "u n = elim n [ zero ↦ Type 0 → Type 0 | suc zero ↦ Type 0 | suc (suc k) ↦ Type 0 ]",
    ] {
        let src = format!("{NAT}abbrev u : ℕ → Type 1\n{u}\n");
        let words = antt_terms::with_large_stack(move |stack| {
            crate::session::hooks::SPOIL_THE_CLAUSES_OF.set(Some("u".to_string()));
            let c = check_file(&src, stack);
            crate::session::hooks::SPOIL_THE_CLAUSES_OF.set(None);
            let e = &c
                .decls
                .iter()
                .find(|d| d.name == "u")
                .expect("declared")
                .errors[0];
            assert_eq!(e.kind.name(), "ClauseNotConfirmed", "{}", e.words());
            e.words().into_owned()
        });
        assert!(
            words.contains("clause 1 does not hold by computation")
                && words.contains("`Type 0 → Type 0`"),
            "{words}"
        );
    }
}

/// A call of a sibling in a `mutual` block of functions names an implicit argument that comes after the positions that the clauses
/// introduce (for a function's call of itself: `accept/clauses/ARecursiveCallNamesAnImplicitPastTheClausesPatterns`).
///
/// This is no accept fixture, because the old kernel's omitted-arguments oracle test cannot take it: a block's motives and methods are
/// auxiliary definitions numbered by metavariable, deleting the two written arguments moves the numbers by two, and the oracle pairs
/// auxiliaries by number, so it sets a method against a motive. Part of what the oracle asks is asked here instead: with the written
/// arguments deleted the block is admitted too, and computes the same. (The oracle compares every definition's type and body.)
#[test]
fn a_sibling_call_names_an_implicit_past_the_clauses_patterns() {
    let src = format!(
        "{NAT}data Px : ℕ → Type 0 where\n  px : (n : ℕ) → Px n\n\
         mutual\n  data E : Type 0 where\n    e0 : E\n    es : O → E\n  data O : Type 0 where\n    os : E → O\n\
         abbrev mutual\n  fe : E → {{m : ℕ}} → {{k : ℕ}} → Px m → Px k → ℕ\n  fe e0 {{m = b}} = λ q r. b\n  \
         fe (es o) {{m = b}} = λ q r. suc (fo o {{k = zero}} q (px zero))\n  \
         fo : O → {{m : ℕ}} → {{k : ℕ}} → Px m → Px k → ℕ\n  fo (os e) {{m = b}} = λ q r. suc (fe e {{k = zero}} q (px zero))\n\
         abbrev t : ℕ\nt = fe (es (os e0)) (px (suc zero)) (px zero)\n"
    );
    assert_eq!(nf(&src, "t"), "suc (suc (suc zero))");
    let deleted = src.replace(" {k = zero}", "");
    assert_ne!(deleted, src);
    assert_eq!(nf(&deleted, "t"), "suc (suc (suc zero))");
    // a name that the sibling lacks is refused by the ordinary application
    let absent = src.replacen("{k = zero}", "{z = zero}", 1);
    assert_ne!(absent, src);
    let (kind, words) = first_error(&absent, "fe");
    assert_eq!(kind, "TypeMismatch");
    assert!(
        words.contains("no implicit argument `z` is expected here"),
        "{words}"
    );
    // an EXPLICIT argument of the sibling that bears the name is not meant
    let explicit = format!(
        "{NAT}mutual\n  data E : Type 0 where\n    e0 : E\n    es : O → E\n  data O : Type 0 where\n    os : E → O\n\
         abbrev mutual\n  fe : E → (k : ℕ) → ℕ\n  fe e0 k = k\n  fe (es o) k = suc (fo o {{k = k}})\n  \
         fo : O → (k : ℕ) → ℕ\n  fo (os e) k = suc (fe e k)\n"
    );
    let (kind, words) = first_error(&explicit, "fe");
    assert_eq!(kind, "TypeMismatch");
    assert!(
        words.contains("`{k = …}`: no implicit argument `k` is expected here"),
        "{words}"
    );
}

/// The message with which `name` is refused for an index equation that cannot be solved: a clause's, or a case's of an
/// `elim [ … ]` that stands for the function's next argument. (Any other `elim`'s case takes the equation, with a note.)
fn refusal_at_an_index_equation(c: &crate::session::Checked, name: &str) -> String {
    let d = c.decls.iter().find(|d| d.name == name).expect(name);
    assert_eq!(d.status, crate::session::Status::Rejected, "{name}");
    let e = d.errors.first().expect(name);
    assert_eq!(
        e.kind.name(),
        "IndexEquationNotSolved",
        "{name}: {}",
        e.message.finding()
    );
    e.message.finding()
}

const NAT: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data Bool : Type 0 where
  true false : Bool
";

#[test]
fn a_memo_functions_hypothesis_free_clauses_confirm_by_read_back() {
    // matches §13's read-back shortcut forces the left side through a memo node's `Y.rec_below` (matches §11.7),
    // so a hypothesis-free clause reads back as its case and matches its body instead of reading
    // back every method and falling to conversion: pinned under ×1.5 of the one-deep twin's steps
    fn src(deep: bool) -> String {
        let mut s = format!("{NAT}abbrev f : ℕ → ℕ → ℕ\nf zero acc = acc\n");
        let mut pat = String::from("zero");
        let mut rhs = String::from("acc");
        for _ in 1..6 {
            pat = format!("suc ({pat})");
            rhs = format!("suc ({rhs})");
            s += &format!("f ({pat}) acc = {rhs}\n");
        }
        // under `suc⁶ n`: the call on `n` is six constructors deep (the memo), the call on
        // `suc⁵ n` one deep (the ordinary hypothesis)
        let arg = if deep {
            "n"
        } else {
            "(suc (suc (suc (suc (suc n)))))"
        };
        s += &format!("f (suc (suc (suc (suc (suc (suc n)))))) acc = f {arg} (suc acc)\n");
        s += "abbrev seven : ℕ\nseven = suc (suc (suc (suc (suc (suc (suc zero))))))\nabbrev r : ℕ\nr = f seven zero\n";
        s
    }
    assert_eq!(nf(&src(true), "r"), "suc (suc zero)");
    assert_eq!(
        nf(&src(false), "r"),
        "suc (suc (suc (suc (suc (suc (suc zero))))))"
    );
    let steps = |deep: bool| {
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src(deep), antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == "f").expect("f");
            assert_eq!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
            d.steps.elaboration
        })
    };
    let (memo, hyp) = (steps(true), steps(false));
    assert!(
        memo * 10 < hyp * 27,
        "the memo function took {memo} elaboration steps, its one-deep twin {hyp}: past ×2.7 (its step is a definition of its own), matches §13's read-back shortcut has likely stopped matching the memo function's hypothesis-free clauses"
    );
}

#[test]
fn a_deep_call_may_write_a_sub_tuple_whole() {
    // where a pattern has a tuple, a recursive call may write a term for the whole of it (matches §8.1), also two deep at another
    // component, and where this clause has a constructor in the sub-tuple that is matched further down. A term that is ill typed there is
    // told as what it is
    for (deep, refused) in [
        (
            "tg ((a , b) , suc (suc n)) = tg ((_ 0) , n)",
            Some("CannotInfer"),
        ),
        (
            "tg ((a , b) , suc (suc n)) = tg ((a , b , a) , n)",
            Some("TypeMismatch"),
        ),
        (
            "tg ((zero , b) , suc (suc n)) = b\ntg ((suc a , b) , suc (suc n)) = tg (swap (a , b) , n)",
            None,
        ),
    ] {
        let src = format!(
            "{NAT}abbrev swap : ℕ × ℕ → ℕ × ℕ\nswap (a , b) = (b , a)\nabbrev tg : (ℕ × ℕ) × ℕ → ℕ\n\
             tg ((a , b) , zero) = a\ntg ((a , b) , suc zero) = b\n{deep}\n"
        );
        match refused {
            Some(kind) => assert_eq!(first_error(&src, "tg").0, kind, "{deep}"),
            None => {
                nf(&src, "tg");
            }
        }
    }
}

#[test]
fn clauses_whose_result_is_a_pretype_are_refused() {
    let refused = |goal: &str, binders: &str| {
        let src = format!(
            "{NAT}abbrev f : ℕ → ℕ → {goal}\nf zero = λ x {binders}. x\nf (suc n) = λ x {binders}. x\n"
        );
        first_error(&src, "f")
    };
    // with `x j` bound on the left the goal would be the subtype, which no match can have for its result
    let (kind, said) = refused("𝕀 → ℕ [ ]", "j");
    assert_eq!(kind, "ExpectedType", "{said}");
    assert!(
        said.contains("a match cannot have the result type `ℕ [ ]`: it is a pretype"),
        "{said}"
    );
}

#[test]
fn a_call_two_deep_repeats_a_tuple_that_the_matched_types_parameter_names() {
    // the call descends two deep on the last argument and repeats the first: h ((2 , 5) , 2) 2 = suc (h ((2 , 5) , 2) 0) = suc 2
    let src = |pair: &str, blank: &str| {
        format!(
            "{NAT}abbrev keep : ℕ × ℕ → ℕ × ℕ\nkeep (a , b) = (a , b)\n\
             data Box (k : ℕ) : Type 0 where\n  bz : Box k\n  bs : Box k → Box k\n\
             abbrev h : (t : (p : ℕ × ℕ) × Box p.0) → Box t.0.0 → ℕ\nh ((a , b) , bz) w = a\nh ((a , b) , bs bz) w = b\n\
             h ((a , b) , bs (bs x)) bz = a\nh ((a , b) , bs (bs x)) (bs bz) = b\n\
             h ((a , b) , bs (bs x)) (bs (bs w)) = suc (h ({pair} , bs {blank}) w)\n\
             abbrev r : ℕ\nr = h ((suc (suc zero) , suc (suc (suc (suc (suc zero))))) , bs (bs bz)) (bs (bs bz))\n"
        )
    };
    // `a` is the matched type's parameter, and the call writes at it a term that only converts with it: refused, whatever stands for the blank
    assert_eq!(
        first_error(&src("keep (a , b)", "_"), "h").0,
        "NotStructural"
    );
    assert_eq!(
        first_error(&src("keep (a , b)", "(bs x)"), "h").0,
        "NotStructural"
    );
    assert_eq!(nf(&src("(a , b)", "(bs x)"), "r"), "suc (suc (suc zero))");
}

#[test]
fn non_recursive_clauses_lower_to_an_eliminator_and_compute() {
    let src = format!(
        "{NAT}
abbrev not : Bool → Bool
not true = false
not false = true

abbrev pred : ℕ → ℕ
pred zero = zero
pred (suc n) = n

abbrev a : Bool
a = not (not true)

abbrev b : ℕ
b = pred (suc (suc zero))
"
    );
    assert_eq!(nf(&src, "a"), "true");
    assert_eq!(nf(&src, "b"), "suc zero");
}

#[test]
fn clause_errors_reach_the_session() {
    let src = format!("{NAT}\nabbrev pred : ℕ → ℕ\npred zero = zero\npred (m , n) = n\n");
    let (kind, _) = first_error(&src, "pred");
    assert_eq!(kind, "NotExactSplit");
}

#[test]
fn structural_recursion_computes() {
    let src = format!(
        "{NAT}
infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
zero + n = n
suc m + n = suc (m + n)

abbrev two : ℕ
two = suc (suc zero)

abbrev four : ℕ
four = two + two

infix 5 ◌≤?◌
abbrev ◌≤?◌ : ℕ → ℕ → Bool
zero ≤? n = true
suc m ≤? zero = false
suc m ≤? suc n = m ≤? n

abbrev yes : Bool
yes = two ≤? four

abbrev no : Bool
no = four ≤? two

-- the column-2-first example: f m n is the second argument's hypothesis with the first varied
abbrev f : ℕ → ℕ → ℕ
f x zero = x
f zero (suc n) = n
f (suc m) (suc n) = f m n

abbrev v : ℕ
v = f four two

-- the outer hypothesis reached through the inner split's refinement
abbrev deep : ℕ → ℕ
deep zero = zero
deep (suc zero) = suc zero
deep (suc (suc n)) = suc (deep (suc n))

abbrev d : ℕ
d = deep four
"
    );
    assert_eq!(nf(&src, "four"), "suc (suc (suc (suc zero)))");
    assert_eq!(nf(&src, "yes"), "true");
    assert_eq!(nf(&src, "no"), "false");
    assert_eq!(nf(&src, "v"), "suc (suc zero)");
    assert_eq!(nf(&src, "d"), "suc (suc (suc (suc zero)))");
}

/// The recursion goes by the argument on which every recursive call descends, wherever it stands (matches §11.3).
#[test]
fn the_argument_every_call_decreases_on_is_split_first() {
    // recursion on the second argument while the first, a recursive type's, varies by a function
    let src = format!(
        "{NAT}
data Fin : ℕ → Type 0 where
  fzero : {{n : ℕ}} → Fin (suc n)
  fsuc : {{n : ℕ}} → Fin n → Fin (suc n)
data Tl : ℕ → Type 0 where
  tnil : Tl zero
  tcons : {{n : ℕ}} → ℕ → Tl n → Tl (suc n)

abbrev bump : {{n : ℕ}} → Tl n → Tl n
bump tnil = tnil
bump (tcons t T) = tcons (suc t) (bump T)

abbrev proj : {{n : ℕ}} → Tl n → Fin n → ℕ
proj tnil j = elim j [ ]
proj (tcons t T) fzero = t
proj (tcons t T) (fsuc j) = proj (bump T) j

abbrev p : ℕ
p = proj (tcons zero (tcons zero (tcons zero tnil))) (fsuc (fsuc fzero))

-- the recursive clause still holds by computation
abbrev c2 : {{n : ℕ}} (t : ℕ) (T : Tl n) (j : Fin n) → Id ℕ (proj (tcons t T) (fsuc j)) (proj (bump T) j)
c2 t T j = refl

abbrev q : Id ℕ p p
q = c2 zero (tcons zero (tcons zero tnil)) (fsuc fzero)
"
    );
    assert_eq!(nf(&src, "p"), "suc (suc zero)");
    assert_eq!(nf(&src, "q"), "refl");
    // a hole in another clause does not send the user back to "not structural"
    let holed = src.replace("proj (tcons t T) fzero = t", "proj (tcons t T) fzero = ?");
    assert_ne!(holed, src);
    let errors_of_proj = antt_terms::with_large_stack(move |_| {
        let c = check_file(&holed, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "proj").expect("proj");
        d.errors.iter().map(|e| e.kind.name()).collect::<Vec<_>>()
    });
    assert!(errors_of_proj.is_empty(), "{errors_of_proj:?}");
    // a blank that nothing written decides, at the argument that varies: it is left open
    let src = format!(
        "{NAT}
abbrev g : ℕ → ℕ
g n = n
abbrev u : ℕ → ℕ → ℕ
u zero zero = zero
u zero (suc m) = suc (u _ m)
u (suc n) zero = zero
u (suc n) (suc m) = u (g n) m
"
    );
    assert_eq!(left_open(&src, "u"), ["▢"]);
    // no argument every call decreases on: still refused
    let src = format!(
        "{NAT}
abbrev bad : ℕ → ℕ → ℕ
bad zero zero = zero
bad zero (suc m) = bad (suc zero) m
bad (suc n) zero = bad n (suc zero)
bad (suc n) (suc m) = zero
"
    );
    let (kind, msg) = first_error(&src, "bad");
    assert_eq!(kind, "NotStructural", "{msg}");
}

/// A recursive call that is wrong at an argument whose pattern holds ANOTHER argument's field, which the match's index equations put
/// there (`y` is `suc j` in the case of `e1 j`), is the user's mistake, and the refusal says no more than that. (It went on: "the scan
/// misread this call, a compiler defect: please report this file". The scan had read the call rightly: it looks for a field at the
/// field's own argument, where this call writes `j` itself.)
#[test]
fn a_call_that_is_wrong_at_an_index_is_not_blamed_on_the_call_scan() {
    let src = format!(
        "{NAT}
data E : ℕ → Type 0 where
  e0 : E zero
  e1 : (j : ℕ) → E (suc j)

f : (y : ℕ) → E y → ℕ → ℕ
f y e0 m = zero
f y (e1 j) zero = j
f y (e1 j) (suc m) = f zero (e1 j) m
"
    );
    let (_, msg) = first_error(&src, "f");
    assert!(
        msg.contains("but the expected type `E 0` has `0` there"),
        "{msg}"
    );
    assert!(
        !msg.contains("compiler defect") && !msg.contains("misread"),
        "{msg}"
    );
}

/// An `elim` in a clause's right side that goes on splitting the function's arguments keeps the number of its clause among the function's, whatever the number of the case among its
/// own (`LeafInfo::clause`). By that number the run that reads names through knows which clause's calls go through a hypothesis
///. Here the call writes another name for the field, `h` for `g` and `k` for `m`, so that only such a run admits the function; and the two
/// numbers differ: the case's is lower than the clause's in two of the texts and higher in the other two. (With the case's number in the clause's place, each of the four ends in an internal error.)
#[test]
fn a_call_in_a_case_of_a_clauses_elim_is_read_through_by_the_clauses_number() {
    let types = format!(
        "{NAT}
data T : Type 0 where
  lf : T
  nd : (ℕ → T) → T

data D : T → Type 0 where
  dz : D lf
  dn : {{g : ℕ → T}} → ((k : ℕ) → D (g k)) → D (nd g)

data Vec (A : Type 0) : ℕ → Type 0 where
  nil : Vec A zero
  cons : {{n : ℕ}} → A → Vec A n → Vec A (suc n)

abbrev tree : T
tree = nd (λ k. nd (λ j. lf))

abbrev over-it : D tree
over-it = dn (λ k. dn (λ j. dz))
"
    );
    const ENDS_BY: &str = "elim [ zero ↦ zero | suc j ↦ j ]";
    // the signature; the clause that ends the recursion; the left side of the clause that calls, and its call; an application, and what it computes to
    for (ty, ends, lhs, call, applied, value) in [
        (
            "(t : T) → D t → ℕ → ℕ",
            "f lf dz",
            "f (nd g) (dn {g = h} d)",
            "f (h zero) (d zero) j",
            "f tree over-it (suc (suc (suc zero)))",
            "suc (suc zero)",
        ),
        (
            "(n : ℕ) → Vec ℕ n → ℕ → ℕ",
            "f zero nil",
            "f (suc m) (cons {n = k} x xs)",
            "f k xs j",
            "f (suc (suc zero)) (cons zero (cons zero nil)) (suc (suc (suc zero)))",
            "suc (suc zero)",
        ),
    ] {
        let (calls, stops) = (format!("suc j ↦ suc ({call})"), "zero ↦ zero");
        for clauses in [
            // (the second clause, its first case)
            format!("{ends} = {ENDS_BY}\n{lhs} = elim [ {calls} | {stops} ]"),
            // (the first clause, its second case)
            format!("{lhs} = elim [ {stops} | {calls} ]\n{ends} = {ENDS_BY}"),
        ] {
            let src =
                format!("{types}\nabbrev f : {ty}\n{clauses}\n\nabbrev it : ℕ\nit = {applied}\n");
            assert_eq!(nf(&src, "it"), value, "{clauses}");
        }
    }
}

#[test]
fn a_call_that_is_no_hypothesis_is_rejected_where_it_is_written() {
    let src = format!(
        "{NAT}\ninfixl 6 ◌+◌\nabbrev ◌+◌ : ℕ → ℕ → ℕ\nzero + n = n\nsuc m + n = suc (n + m)\n"
    );
    let (kind, msg) = first_error(&src, "◌+◌");
    assert_eq!(kind, "NotStructural", "{msg}");
    // a call UP the structure is never a hypothesis (nor the memo's: matches §11.7's course-of-values
    // memo reaches only descendants of the match)
    let src = format!("{NAT}\nabbrev up : ℕ → ℕ\nup zero = zero\nup (suc n) = up (suc (suc n))\n");
    let (kind, msg) = first_error(&src, "up");
    assert_eq!(kind, "NotStructural", "{msg}");
    // two constructors deep IS one, through the memo
    let src = format!(
        "{NAT}\nabbrev half : ℕ → ℕ\nhalf zero = zero\nhalf (suc zero) = zero\nhalf (suc (suc n)) = suc (half n)\nabbrev h : ℕ\nh = half (suc (suc (suc (suc zero))))\n"
    );
    assert_eq!(nf(&src, "h"), "suc (suc zero)");
}

const LIST: &str = "\
infixr 5 ◌∷◌ ◌++◌
data List (A : Type 0) : Type 0 where
  [] : List A
  ◌∷◌ : A → List A → List A
";

#[test]
fn parameterized_types_pin_their_parameters() {
    let src = format!(
        "{NAT}{LIST}
abbrev len : {{A : Type 0}} → List A → ℕ
len [] = zero
len (x ∷ xs) = suc (len xs)

abbrev ◌++◌ : {{A : Type 0}} → List A → List A → List A
[] ++ ys = ys
(x ∷ xs) ++ ys = x ∷ (xs ++ ys)

abbrev map : (A B : Type 0) → (A → B) → List A → List B
map A B g [] = []
map A B g (x ∷ xs) = g x ∷ map A B g xs

abbrev l1 : List ℕ
l1 = zero ∷ (suc zero ∷ [])

abbrev n : ℕ
n = len {{A = ℕ}} (◌++◌ {{A = ℕ}} l1 l1)

abbrev l2 : List ℕ
l2 = map ℕ ℕ suc l1
"
    );
    assert_eq!(nf(&src, "n"), "suc (suc (suc (suc zero)))");
    assert_eq!(nf(&src, "l2"), "suc zero ∷ suc (suc zero) ∷ []");
}

#[test]
fn recursive_calls_impossible_cases_and_mixed_sorts() {
    let src = format!(
        "{NAT}
data ⊥ : Type 0 where

-- a call on the field, at the argument its node generalized
infixl 6 ◌+'◌
abbrev ◌+'◌ : ℕ → ℕ → ℕ
zero +' n = n
suc m +' n = suc (m +' n)

-- an argument of an empty type: the case that has no body says so
abbrev never : ⊥ → ℕ → ℕ
never e zero = zero
never e (suc n) = elim e [ ]

-- Bool and ℕ columns; the second column is split first (it is the only all-constructor one)
abbrev pick : Bool → ℕ → ℕ → ℕ
pick b zero d = d
pick true (suc n) d = n
pick false (suc n) d = pick false n (suc d)

abbrev six : ℕ
six = suc (suc zero) +' suc (suc (suc (suc zero)))

abbrev p : ℕ
p = pick false (suc (suc (suc zero))) zero
"
    );
    assert_eq!(nf(&src, "six"), "suc (suc (suc (suc (suc (suc zero)))))");
    assert_eq!(nf(&src, "p"), "suc (suc (suc zero))");
    // never is admitted (its suc case is an absurd clause, on e : ⊥)
    nf(&src, "never");
}

/// A declaration may leave any number of level arguments to inference. This clause leaves 2,800: 700 uses of a name with four level
/// parameters. The check of its written clauses (matches §13) elaborates the body again in the same context, which makes as many more.
#[test]
fn a_declaration_may_leave_thousands_of_level_arguments_to_inference() {
    let body = (0..700).fold("zero".to_string(), |b, _| {
        format!("k4 ({b}) zero zero zero")
    });
    let src = format!(
        "{NAT}abbrev k4 {{a b c d}} : {{A : Type a}} → {{B : Type b}} → {{C : Type c}} → {{D : Type d}} → A → B → C → D → A\nk4 x y z w = x\n\n\
         abbrev f : ℕ → ℕ\nf zero = {body}\nf (suc n) = n\n\nabbrev z : ℕ\nz = f zero\n"
    );
    assert_eq!(nf(&src, "z"), "zero");
}

/// A clause names no induction hypothesis (matches §11.9): `(x → h)` among a clause's patterns is refused, at `h`, in a function,
/// in a `where`-bound function and in a member of a `mutual` block. A case of an `elim` may name one, as before.
#[test]
fn a_clause_that_names_an_induction_hypothesis_is_refused_and_a_case_of_an_elim_that_does_is_not() {
    // (the declaration the error is reported on; the program; the pattern; the name in it)
    let refused = [
        (
            "top",
            format!(
                "{NAT}abbrev top : ℕ → ℕ → ℕ\ntop zero n = n\ntop (suc (m → h)) n = suc (h n)\n"
            ),
            "(m → h)",
            "h",
        ),
        (
            "outer",
            format!(
                "{NAT}abbrev outer : ℕ → ℕ\nouter k = go k\n  where\n    go : ℕ → ℕ\n    go zero = k\n    go (suc (m → hm)) = suc hm\n"
            ),
            "(m → hm)",
            "hm",
        ),
        (
            "sF",
            format!(
                "{NAT}mutual\n  data Tr : Type 0 where\n    nd : Fo → Tr\n  data Fo : Type 0 where\n    fn : Fo\n    fc : Tr → Fo → Fo\n\
                 abbrev mutual\n  sT : Tr → ℕ\n  sT (nd f) = suc (sF f)\n  sF : Fo → ℕ\n  sF fn = zero\n  sF (fc t (f → hf)) = hf\n"
            ),
            "(f → hf)",
            "hf",
        ),
    ];
    for (decl, src, pattern, name) in refused {
        let at = src.find(pattern).expect("written once") + pattern.len() - ")".len() - name.len();
        let (status, kind, span, msg) = antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == decl).expect("declared");
            let e = d.errors.first().expect("refused");
            (d.status, e.kind.name(), e.span, e.message.finding())
        });
        assert_eq!(status, crate::session::Status::Rejected, "{decl}");
        assert_eq!(kind, "Scope", "{decl}: {msg}");
        assert_eq!(
            (span.start as usize, span.end as usize),
            (at, at + name.len()),
            "{decl}"
        );
        assert!(
            msg.starts_with("a clause of a function cannot name an induction hypothesis"),
            "{decl}: {msg}"
        );
    }
    // the same pattern in a case: of a bare `elim [ … ]` that is the function's body, of an `elim` on a scrutinee, and of
    // one in the body of a clause that matches; 2 + 1 = 3 by each of the first two, and c 1 2 = 2
    let src = format!(
        "{NAT}abbrev a : ℕ → ℕ → ℕ\na = elim [ zero ↦ λ n. n | suc (m → h) ↦ λ n. suc (h n) ]\n\
         abbrev b : ℕ → ℕ → ℕ\nb k n = elim k [ zero ↦ n | suc (m → h) ↦ suc h ]\n\
         abbrev c : ℕ → ℕ → ℕ\nc zero n = n\nc (suc k) n = elim n [ zero ↦ zero | suc (m → h) ↦ suc h ]\n\
         abbrev va : ℕ\nva = a (suc (suc zero)) (suc zero)\nabbrev vb : ℕ\nvb = b (suc (suc zero)) (suc zero)\n\
         abbrev vc : ℕ\nvc = c (suc zero) (suc (suc zero))\n"
    );
    assert_eq!(nf(&src, "va"), "suc (suc (suc zero))");
    assert_eq!(nf(&src, "vb"), "suc (suc (suc zero))");
    assert_eq!(nf(&src, "vc"), "suc (suc zero)");
}

/// The rule behind the test above, held on the sources of the core: its rules catch no unwind. Those that do are the driver of a group, what is told after the run, what is derived
/// from a data declaration, the audit, what is found of instances on a machine aside, and the host of a tactic's unifier, which raises it again.
#[test]
fn the_cores_rules_catch_no_unwind() {
    fn catching(dir: &std::path::Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).expect("a source folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                catching(&path, out);
            } else if std::fs::read_to_string(&path)
                .is_ok_and(|it| it.contains("catch(") || it.contains("catch_unwind("))
            {
                out.push(
                    crate::tests::slashed(&path.display().to_string())
                        .rsplit_once("src/")
                        .expect("under src")
                        .1
                        .to_string(),
                );
            }
        }
    }
    let mut all = Vec::new();
    catching(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../antt-refiner/src"),
        &mut all,
    );
    all.sort();
    assert_eq!(
        all,
        [
            "audit.rs",
            "derived/mod.rs",
            "drive.rs",
            "ends.rs",
            "solver.rs",
            "told.rs"
        ]
    );
}

/// An unwind inside matches §13's check of one declaration is that declaration's internal error, and the rest of
/// the file is still elaborated.
#[test]
fn a_panic_inside_the_clause_check_is_that_declarations_internal_error_and_the_file_goes_on() {
    let src = format!(
        "{NAT}\nabbrev not : Bool → Bool\nnot true = false\nnot false = true\n\nabbrev also : Bool → Bool\nalso true = true\nalso false = false\n"
    );
    let (kind, msg, also_ok) = antt_terms::with_large_stack(move |_| {
        crate::session::hooks::UNWIND_IN_THE_CLAUSE_CHECK.set(Some((
            "not".to_string(),
            crate::session::hooks::UnwindKind::Panic,
        )));
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        crate::session::hooks::UNWIND_IN_THE_CLAUSE_CHECK.set(None);
        let d = c.decls.iter().find(|d| d.name == "not").expect("not");
        let e = d.errors.first().expect("rejected").clone();
        let also = c.decls.iter().find(|d| d.name == "also").expect("also");
        (e.kind.name(), e.message.finding(), also.errors.is_empty())
    });
    assert_eq!(kind, "Internal", "{msg}");
    assert!(msg.contains("(test hook)"), "{msg}");
    assert!(
        also_ok,
        "the declaration after the one whose check unwound is still admitted"
    );
}

/// The file's verdict is `rejected:elaborator-bug` when an antt bug is the only error in it: the
/// declarations skipped for using the one antt failed on (directly, or through another skipped
/// one) and a mutual block's other members keep it; a type error anywhere makes it the user's.
#[test]
fn a_file_stopped_only_by_an_antt_bug_reads_rejected_elaborator_bug() {
    use crate::session::{Status, Verdict};
    let base = format!(
        "{NAT}\nabbrev not : Bool → Bool\nnot true = false\nnot false = true\n\nabbrev also : Bool → Bool\nalso true = true\nalso false = false\n"
    );
    let chain = format!(
        "{base}\nabbrev twice : Bool → Bool\ntwice b = not (not b)\n\nabbrev thrice : Bool → Bool\nthrice b = twice (also b)\n"
    );
    let with_user_error = format!("{chain}\nabbrev wrong : Bool\nwrong = zero\n");
    let block = format!(
        "{NAT}\nmutual\n  data E : Type 0 where\n    e0 : E\n    e1 : F → E\n  data F : Type 0 where\n    f0 : F\n    f1 : E → F\nabbrev mutual\n  not : E → Bool\n  not e0 = true\n  not (e1 y) = same y\n  same : F → Bool\n  same f0 = false\n  same (f1 x) = not x\n"
    );
    let run = |src: String| {
        antt_terms::with_large_stack(move |_| {
            crate::session::hooks::UNWIND_IN_THE_CLAUSE_CHECK.set(Some((
                "not".to_string(),
                crate::session::hooks::UnwindKind::Panic,
            )));
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            crate::session::hooks::UNWIND_IN_THE_CLAUSE_CHECK.set(None);
            let seen: Vec<_> = (c.decls.iter())
                .filter(|d| d.status != Status::Admitted)
                .map(|d| {
                    let kinds: Vec<String> = d.errors.iter().map(|e| e.kind.name()).collect();
                    (d.name.clone(), d.status, kinds)
                })
                .collect();
            (c.verdict(), seen)
        })
    };
    let (v, seen) = run(base);
    let kind = |k: &str| vec![k.to_string()];
    assert_eq!(
        seen,
        vec![("not".to_string(), Status::Rejected, kind("Internal"))]
    );
    assert_eq!(v, Verdict::RejectedElaboratorBug);
    assert_eq!(v.name(), "rejected:elaborator-bug");
    assert!(v.is_rejected() && !v.builds());
    let (v, seen) = run(chain);
    assert_eq!(
        seen[1..],
        [
            (
                "twice".to_string(),
                Status::Skipped,
                kind("DependsOnUnadmitted")
            ),
            (
                "thrice".to_string(),
                Status::Skipped,
                kind("DependsOnUnadmitted")
            )
        ]
    );
    assert_eq!(v, Verdict::RejectedElaboratorBug);
    let (v, _) = run(with_user_error);
    assert_eq!(v, Verdict::RejectedUser);
    let (v, seen) = run(block);
    assert!(
        seen.contains(&("same".to_string(), Status::Rejected, Vec::new())),
        "the block's other member is refused with it, with no error of its own: {seen:?}"
    );
    assert_eq!(v, Verdict::RejectedElaboratorBug, "{seen:?}");
}

/// The rule over reports built by hand, one row per case: which error kinds are antt's, what
/// counts for neither class, and what makes the verdict the user's.
#[test]
fn the_rejected_class_of_a_list_of_declaration_reports() {
    use crate::elab::error::{ElabError, ElabErrorKind as EK};
    use crate::session::{DeclReport, Status, Verdict};
    let span = crate::span::Span { start: 0, end: 0 };
    let decl = |status: Status, kinds: &[EK]| {
        let mut d = DeclReport::new(
            "d".to_string(),
            crate::report::DeclKind::Definition,
            span,
            status,
        );
        d.errors = (kinds.iter())
            .map(|k| ElabError::new(k.clone(), span, "x"))
            .collect();
        d
    };
    let bug = decl(Status::Rejected, &[EK::Internal]);
    let skipped = decl(Status::Skipped, &[EK::DependsOnUnadmitted]);
    let sibling = decl(Status::Rejected, &[]);
    let admitted = decl(Status::Admitted, &[]);
    let mut assumed = decl(Status::HasHoles, &[]);
    assumed.assumed = true;
    // a declaration with a goal, as elaboration leaves one
    let holed = antt_terms::with_large_stack(move |_| {
        let c = check_file(
            &format!("{NAT}\nabbrev h : Bool\nh = {{! !}}\n"),
            antt_terms::StackBudget::UNLIMITED,
        );
        c.decls.iter().find(|d| d.name == "h").expect("h").clone()
    });
    assert!(!holed.goals.is_empty());
    let mut bug_with_goal = holed.clone();
    bug_with_goal.status = Status::Rejected;
    bug_with_goal.errors = bug.errors.clone();
    let mut skipped_with_goal = holed.clone();
    skipped_with_goal.status = Status::Skipped;
    skipped_with_goal.errors = skipped.errors.clone();
    let bugs = Verdict::RejectedElaboratorBug;
    let users = Verdict::RejectedUser;
    let rows: Vec<(&str, Vec<DeclReport>, Verdict)> = vec![
        ("Internal", vec![admitted.clone(), bug.clone()], bugs),
        (
            "ClauseNotConfirmed",
            vec![decl(Status::Rejected, &[EK::ClauseNotConfirmed])],
            users,
        ),
        (
            "the kernel's Internal",
            vec![decl(
                Status::Rejected,
                &[EK::KernelRejected(antt_terms::ErrorKind::Internal)],
            )],
            bugs,
        ),
        (
            "another kernel refusal",
            vec![decl(
                Status::Rejected,
                &[EK::KernelRejected(antt_terms::ErrorKind::TypeMismatch)],
            )],
            users,
        ),
        (
            "with its dependents and a block's sibling",
            vec![bug.clone(), skipped.clone(), sibling.clone()],
            bugs,
        ),
        (
            "beside a hole admitted by its signature",
            vec![bug.clone(), assumed.clone()],
            bugs,
        ),
        (
            "beside a hole not admitted",
            vec![bug.clone(), holed.clone()],
            users,
        ),
        ("on a declaration with a goal", vec![bug_with_goal], users),
        // (the hole was met before the name at which the declaration's elaboration ended)
        (
            "beside a skipped declaration with a goal",
            vec![bug.clone(), skipped_with_goal],
            bugs,
        ),
        (
            "with a second error of another kind",
            vec![decl(Status::Rejected, &[EK::Internal, EK::MissingCases])],
            users,
        ),
        (
            "beside a user's error",
            vec![bug.clone(), decl(Status::Rejected, &[EK::MissingCases])],
            users,
        ),
        ("only skipped", vec![skipped.clone()], users),
        ("only a sibling", vec![sibling.clone()], users),
    ];
    for (what, decls, expected) in rows {
        assert_eq!(Verdict::of(&decls, None), expected, "{what}");
    }
    let stop = ElabError::new(EK::Parse, span, "x");
    assert_eq!(
        Verdict::of(&[bug], Some(&stop)),
        users,
        "a file that stopped"
    );
    assert_eq!(bugs.and(users), users);
    assert_eq!(Verdict::AcceptedWithHoles.and(bugs), bugs);
}

/// The four verdicts at a limit (spec §5.7): nothing is rejected for a reason of its own, and a limit was met: the
/// term arena's or the machine's memory, the stack, what a task may hold (bytes, rows, ids), the steps that it may
/// take (toil with them). (An error of a limit's kind says which limit it was: `message::an_error_of_a_limits_kind_names_its_limit`.)
#[test]
fn a_refusal_at_a_limit_is_no_rejection() {
    use crate::elab::error::{ElabError, ElabErrorKind as EK, Limit};
    use crate::report::DeclKind;
    use crate::session::{DeclReport, Status, Verdict};
    let at = crate::span::Span { start: 0, end: 1 };
    let limit = EK::KernelRejected(antt_terms::ErrorKind::ResourceLimit);
    let refused = |errors: Vec<ElabError>| {
        let mut d = DeclReport::new("d".into(), DeclKind::Definition, at, Status::Rejected);
        d.errors = errors;
        d
    };
    let by = |r| ElabError::new(limit.clone(), at, "x").limited_by(r);
    let (room, memory, users, bugs) = (
        Verdict::OutOfStack,
        Verdict::OutOfMemory,
        Verdict::RejectedUser,
        Verdict::RejectedElaboratorBug,
    );
    for (r, named) in [
        (Limit::Stack, room),
        (Limit::Arena, memory),
        (Limit::Memory, memory),
        (Limit::Bytes, Verdict::MemoryLimit),
        (Limit::Rows, Verdict::MemoryLimit),
        (Limit::Ids, Verdict::MemoryLimit),
        (Limit::Steps, Verdict::StepLimit),
        (Limit::Toil, Verdict::StepLimit),
    ] {
        assert_eq!(
            Verdict::of(&[refused(vec![by(Some(r))])], None),
            named,
            "{r:?}"
        );
        assert!(!named.builds() && !named.is_rejected(), "{r:?}");
    }
    // where several were met: the run's memory, its stack, what a task may hold, its steps, the first of these
    let order = [memory, room, Verdict::MemoryLimit, Verdict::StepLimit];
    for (i, &worse) in order.iter().enumerate() {
        for &other in &order[i..] {
            assert_eq!(worse.and(other), worse);
            assert_eq!(other.and(worse), worse);
        }
    }
    let stack = || by(Some(Limit::Stack));
    let no_room = refused(vec![stack()]);
    assert!(no_room.not_checked() && !room.builds() && !room.is_rejected());
    assert!(!memory.builds() && !memory.is_rejected());
    // both wanting, on one declaration, in one file or in two modules: memory is named
    let arena = || by(Some(Limit::Arena));
    assert_eq!(
        Verdict::of(&[refused(vec![stack(), arena()])], None),
        memory
    );
    assert_eq!(
        Verdict::of(&[no_room.clone(), refused(vec![arena()])], None),
        memory
    );
    assert_eq!(
        Verdict::of(std::slice::from_ref(&no_room), Some(&arena())),
        memory
    );
    assert_eq!(room.and(memory), memory);
    // beside another error, on the declaration or in the file, the other error decides
    let wrong = || ElabError::new(EK::TypeMismatch, at, "x");
    let both = refused(vec![stack(), wrong()]);
    assert_eq!(Verdict::of(&[both], None), users);
    assert_eq!(
        Verdict::of(&[no_room.clone(), refused(vec![wrong()])], None),
        users
    );
    let bug = refused(vec![ElabError::new(EK::Internal, at, "x")]);
    assert_eq!(Verdict::of(&[no_room.clone(), bug], None), bugs);
    // (the same where the two stand on one declaration)
    let bug_at_a_limit = refused(vec![ElabError::new(EK::Internal, at, "x"), stack()]);
    assert_eq!(Verdict::of(&[bug_at_a_limit], None), bugs);
    // what was skipped for it does not count, and a stop for want of room is none of the user's
    let mut skipped = DeclReport::new("s".into(), DeclKind::Definition, at, Status::Skipped);
    skipped.errors = vec![ElabError::new(EK::DependsOnUnadmitted, at, "x")];
    assert_eq!(Verdict::of(&[no_room, skipped], None), room);
    assert_eq!(Verdict::of(&[], Some(&stack())), room);
    assert_eq!(Verdict::of(&[], Some(&wrong())), users);
    assert_eq!(room.and(Verdict::AcceptedWithHoles), room);
    assert_eq!(room.and(bugs), bugs);
    assert_eq!(memory.and(bugs), bugs);
    assert_eq!(
        (room.name(), memory.name()),
        ("out-of-stack", "out-of-memory")
    );
    // With a goal on the declaration, a refusal at a limit is the user's, and so is an `Internal` error. A goal of a hole that had been met when a
    // limit stopped the run does not count: the declaration reads as it does with no goal.
    let goals = antt_terms::with_large_stack(move |_| {
        let c = check_file(
            &format!("{NAT}\nabbrev h : Bool\nh = ?\n"),
            antt_terms::StackBudget::UNLIMITED,
        );
        let h = c.decls.iter().find(|d| d.name == "h").expect("h");
        h.goals.clone()
    });
    assert!(!goals.is_empty());
    let bug = || ElabError::new(EK::Internal, at, "x");
    for (what, errors, with_no_goal) in [
        ("a limit", vec![stack()], room),
        ("a bug", vec![bug()], bugs),
        ("a bug and a limit", vec![bug(), stack()], bugs),
        ("a user's error and a limit", vec![wrong(), stack()], users),
    ] {
        let mut d = refused(errors);
        assert_eq!(
            Verdict::of(std::slice::from_ref(&d), None),
            with_no_goal,
            "{what}"
        );
        d.goals = goals.clone();
        assert_eq!(
            Verdict::of(std::slice::from_ref(&d), None),
            users,
            "{what}, with a goal"
        );
        for g in &mut d.goals {
            g.met_before_a_stop = true;
        }
        assert_eq!(
            Verdict::of(std::slice::from_ref(&d), None),
            with_no_goal,
            "{what}, with a goal that was met before a stop"
        );
        // (one goal that counts is enough)
        d.goals.extend(goals.clone());
        assert_eq!(
            Verdict::of(&[d], None),
            users,
            "{what}, with a goal of each sort"
        );
    }
}

/// A resource-limit unwind inside the same boundary is NOT caught there: it is the task's own, and
/// reaches the task's boundary as the declaration's resource-limit rejection, as from anywhere else.
#[test]
fn a_resource_limit_inside_the_clause_check_is_the_tasks_refusal() {
    let src = format!("{NAT}\nabbrev not : Bool → Bool\nnot true = false\nnot false = true\n");
    let (kind, msg) = antt_terms::with_large_stack(move |_| {
        crate::session::hooks::UNWIND_IN_THE_CLAUSE_CHECK.set(Some((
            "not".to_string(),
            crate::session::hooks::UnwindKind::Limit,
        )));
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        crate::session::hooks::UNWIND_IN_THE_CLAUSE_CHECK.set(None);
        let d = c.decls.iter().find(|d| d.name == "not").expect("not");
        let e = d.errors.first().expect("rejected").clone();
        (e.kind.name(), e.message.finding())
    });
    assert_eq!(kind, "ResourceLimit", "{msg}");
}

/// The plain sentence says the required value as a text that means the same written in the clause: where it names a global that a variable of the clause hides, by the global's whole path.
#[test]
fn the_plain_sentence_writes_a_global_that_the_clause_hides_by_its_whole_path() {
    let src = format!(
        "{NAT}
data D : Bool → Type 0 where
  dt : D true
  df : ℕ → D false
  dl : (n : ℕ) (i : 𝕀) → D false [ i = 0 ↦ df n | i = 1 ↦ df n ]

abbrev two : ℕ
two = suc (suc zero)

abbrev hides : D false → ℕ
hides (df n) = two
hides (dl two i) = zero

abbrev names : D false → ℕ
names (df n) = two
names (dl n i) = zero
"
    );
    let (hides, names) = antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let first = |n: &str| {
            let d = c.decls.iter().find(|d| d.name == n).expect("declared");
            let e = d.errors.first().expect("rejected").clone();
            (e.kind.name(), e.message.finding())
        };
        (first("hides"), first("names"))
    });
    assert_eq!(names.0, "BoundaryMismatch", "{}", names.1);
    assert!(
        names.1.contains("and there it must be `two` (both taken"),
        "{}",
        names.1
    );
    assert_eq!(hides.0, "BoundaryMismatch", "{}", hides.1);
    assert!(
        hides
            .1
            .contains("and there it must be `scratch.T.two` (both taken"),
        "{}",
        hides.1
    );
}

/// … and so where it names a global that a `where`-bound function of the clause hides: that function is no binder of the context, and nothing prints primed apart from it.
#[test]
fn the_plain_sentence_writes_a_global_that_a_where_function_hides_by_its_whole_path() {
    let src = format!(
        "{NAT}
data D : Bool → Type 0 where
  dt : D true
  df : ℕ → D false
  dl : (n : ℕ) (i : 𝕀) → D false [ i = 0 ↦ df n | i = 1 ↦ df n ]

abbrev two : ℕ
two = suc (suc zero)

abbrev hides : D false → ℕ
hides (df n) = two
hides (dl n i) = two where
  two : ℕ
  two = zero

abbrev names : D false → ℕ
names (df n) = two
names (dl n i) = zero

-- inside the helper's OWN clauses its name already means it, before its body is done: `a` reads
-- the global (the helper is not bound yet where `a` stands), and the helper's path case must be it
abbrev inside : D false → ℕ
inside d = two d where
  a : ℕ
  a = two
  two : D false → ℕ
  two (df n) = a
  two (dl n i) = zero
"
    );
    let (hides, names, inside) = antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let first = |n: &str| {
            let d = c.decls.iter().find(|d| d.name == n).expect("declared");
            let e = d.errors.first().expect("rejected").clone();
            (e.kind.name(), e.message.finding())
        };
        (first("hides"), first("names"), first("inside"))
    });
    assert_eq!(names.0, "BoundaryMismatch", "{}", names.1);
    assert!(
        names.1.contains("and there it must be `two` (both taken"),
        "{}",
        names.1
    );
    // (what is written IS `two`, the helper: the global is told by its whole path)
    assert_eq!(hides.0, "BoundaryMismatch", "{}", hides.1);
    assert!(
        hides
            .1
            .contains("computes to `0`, and there it must be `scratch.T.two` (both taken"),
        "{}",
        hides.1
    );
    assert_eq!(inside.0, "BoundaryMismatch", "{}", inside.1);
    assert!(
        inside
            .1
            .contains("and there it must be `scratch.T.two` (both taken"),
        "{}",
        inside.1
    );
}

/// … and where the value is an abstraction over a dimension, which `Elab::printed_unlike_source` does not vouch for, the sentence
/// says what the case must be there, and that the notation is antt's.
#[test]
fn the_plain_sentence_remarks_on_a_printed_abstraction_over_a_dimension() {
    let src = format!(
        "{NAT}
data S¹ : Type 0 where
  base : S¹
  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]
data D : Bool → Type 0 where
  dt : D true
  df : ℕ → D false
  dl : (n : ℕ) (i : 𝕀) → D false [ i = 0 ↦ df n | i = 1 ↦ df n ]

abbrev lp : ℕ → (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]
lp n = λ i. loop i

abbrev applied : D false → (y : 𝕀) → S¹ [ y = 0 ↦ base | y = 1 ↦ base ]
applied (df n) = λ y. lp n y
applied (dl n i) = λ y. base

abbrev plain : D false → ℕ
plain (df n) = suc n
plain (dl n i) = zero
"
    );
    let (applied, plain) = antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let first = |n: &str| {
            let d = c.decls.iter().find(|d| d.name == n).expect("declared");
            let e = d.errors.first().expect("rejected").clone();
            (e.kind.name(), e.message.finding())
        };
        (first("applied"), first("plain"))
    });
    assert_eq!(plain.0, "BoundaryMismatch", "{}", plain.1);
    assert!(
        plain.1.ends_with(
            "there it must be `suc n` (both taken with this match's index equations proved by `refl`)"
        ),
        "{}",
        plain.1
    );
    // (it must be `λ y. lp n y` there: said with the remark)
    assert_eq!(applied.0, "BoundaryMismatch", "{}", applied.1);
    assert!(
        applied.1.contains(
            "In plain terms: on that face what is written computes to `λ y. base`, and there it must be `λ y. lp n y` (both taken"
        ),
        "{}",
        applied.1
    );
    assert!(
        applied.1.ends_with(
            "the value is in the notation antt prints, which is not always source syntax)"
        ),
        "{}",
        applied.1
    );
}

/// The same remark goes with a value that prints an implicit argument bare in its position, or a projection
/// as `r.x`: the surface refuses both texts. Only a value whose every form is known to print as it is written is said without the remark.
#[test]
fn the_plain_sentence_remarks_on_what_the_surface_refuses_as_printed() {
    let src = format!(
        "{NAT}
data D : Bool → Type 0 where
  dt : D true
  df : ℕ → D false
  dl : (n : ℕ) (i : 𝕀) → D false [ i = 0 ↦ df n | i = 1 ↦ df n ]
record Pt : Type 0 where
  x : ℕ
  y : ℕ
abbrev idf : {{A : Type 0}} → A → A
idf a = a

abbrev implicit : D false → ℕ
implicit (df n) = idf (suc n)
implicit (dl n i) = n

abbrev as-printed : D false → ℕ
as-printed (df n) = idf (suc n)
as-printed (dl n i) = idf ℕ (suc n)

abbrev projection : Pt → D false → ℕ
projection r (df n) = r.x
projection r (dl n i) = n

abbrev of-a-call : (ℕ → Pt) → D false → ℕ
of-a-call g (df n) = (g n).x
of-a-call g (dl n i) = n

abbrev variable : (ℕ → ℕ) → D false → ℕ
variable f (df n) = f n
variable f (dl n i) = n

abbrev tuple : D false → ℕ × ℕ
tuple (df n) = (n , n)
tuple (dl n i) = (n , zero)

mod _ (k : ℕ) where
  abbrev plus-k : ℕ → ℕ
  plus-k n = suc n
  abbrev sibling : D false → ℕ
  sibling (df n) = plus-k n
  sibling (dl n i) = n
"
    );
    let [
        implicit,
        as_printed,
        projection,
        of_a_call,
        variable,
        tuple,
        sibling,
    ] = antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        [
            "implicit",
            "as-printed",
            "projection",
            "of-a-call",
            "variable",
            "tuple",
            "sibling",
        ]
        .map(|n| {
            let d = c.decls.iter().find(|d| d.name == n).expect("declared");
            d.errors.first().expect("rejected").message.finding()
        })
    });
    assert!(
        implicit.contains("there it must be `idf (suc n)` (both taken")
            && implicit.ends_with(
                "the value is in the notation antt prints, which is not always source syntax)"
            ),
        "{implicit}"
    );
    // (the value as printed is refused as source)
    assert!(!as_printed.contains("In plain terms"), "{as_printed}");
    // (a projection is printed as it is written, but its field might be one that cannot be named: so the remark)
    assert!(
        projection.contains("there it must be `r.x` (both taken")
            && projection.ends_with(
                "the value is in the notation antt prints, which is not always source syntax)"
            ),
        "{projection}"
    );
    assert!(
        of_a_call.contains("there it must be `(g n).x` (both taken")
            && of_a_call.ends_with("which is not always source syntax)"),
        "{of_a_call}"
    );
    // (a bound variable takes no implicit argument: applied, it prints as it is written)
    assert!(
        variable.ends_with(
            "there it must be `f n` (both taken with this match's index equations proved by `refl`)"
        ),
        "{variable}"
    );
    // (a form that is not vouched for, and of which nothing is known to say)
    assert!(
        tuple.ends_with(
            "proved by `refl`; the value is in the notation antt prints, which is not always source syntax)"
        ),
        "{tuple}"
    );
    // (an item of the `mod _` block is printed as it is written inside it, without the block's parameters)
    assert!(
        sibling.ends_with(
            "there it must be `plus-k n` (both taken with this match's index equations proved by `refl`)"
        ),
        "{sibling}"
    );
}

#[test]
fn review_cases_nested_across_types_ackermann_calls_under_split_holes() {
    let src = format!(
        "{NAT}{LIST}
-- a nested constructor of another data type than the column's
abbrev isZeroHead : List ℕ → Bool
isZeroHead [] = false
isZeroHead (zero ∷ xs) = true
isZeroHead (suc n ∷ xs) = false

abbrev h1 : Bool
h1 = isZeroHead (zero ∷ [])

-- lexicographic recursion: the inner call keeps the first argument at its refined form
abbrev ack : ℕ → ℕ → ℕ
ack zero n = suc n
ack (suc m) zero = ack m (suc zero)
ack (suc m) (suc n) = ack m (ack (suc m) n)

abbrev a22 : ℕ
a22 = ack (suc (suc zero)) (suc (suc zero))

-- calls on a field whose node generalized an argument that a later pattern refines
infixl 6 ◌+'◌
abbrev ◌+'◌ : ℕ → ℕ → ℕ
zero +' n = n
suc m +' zero = suc (m +' suc zero)
suc m +' suc n = suc (m +' n)

abbrev p1 : ℕ
p1 = suc (suc zero) +' zero

abbrev p2 : ℕ
p2 = suc (suc zero) +' suc (suc (suc zero))

-- a call on a field under a constructor whose other field is split below
data T : Type 0 where
  tleaf : T
  tc : ℕ → T → T

abbrev g : T → ℕ
g tleaf = zero
g (tc zero t) = zero
g (tc (suc k) tleaf) = suc (g (tc k tleaf))
g (tc (suc k) (tc m t')) = zero

abbrev gv : ℕ
gv = g (tc (suc (suc zero)) tleaf)
"
    );
    assert_eq!(nf(&src, "h1"), "true");
    // ack 2 2 = 7
    assert_eq!(
        nf(&src, "a22"),
        "suc (suc (suc (suc (suc (suc (suc zero))))))"
    );
    // as equations: 2 +' 0 = suc (1 +' 1) = suc (suc (0 +' 0)) = 2; 2 +' 3 = suc (1 +' 2) =
    // suc (suc (0 +' 1)) = 3 — the call's second argument is something other than that argument's
    // current form
    assert_eq!(nf(&src, "p1"), "suc (suc zero)");
    assert_eq!(nf(&src, "p2"), "suc (suc (suc zero))");
    // g (tc 2 tleaf) = suc (g (tc 1 tleaf)) = suc (suc (g (tc 0 tleaf))) = 2
    assert_eq!(nf(&src, "gv"), "suc (suc zero)");
}

#[test]
fn holes_in_clause_bodies_report_goals_once_and_are_not_elaborator_bugs() {
    let src = format!("{NAT}\nabbrev pred : ℕ → ℕ\npred zero = zero\npred (suc n) = {{! n !}}\n");
    let (status, goals, errors) = antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c
            .decls
            .iter()
            .find(|d| d.name == "pred")
            .expect("pred")
            .clone();
        (format!("{:?}", d.status), d.goals.len(), d.errors.len())
    });
    assert_eq!((status.as_str(), goals, errors), ("HasHoles", 1, 0));
}

#[test]
fn sibling_splits_of_one_argument_in_different_branches_see_their_own_types() {
    // the type oracle caches the eliminator head per (depth, variable); two splits of the same
    // argument at the same depth under DIFFERENT constructors of an earlier split must not share
    // it — here P true forces to ℕ and P false to List ℕ
    let src = format!(
        "{NAT}{LIST}
abbrev P : Bool → Type 0
P true = ℕ
P false = List ℕ

abbrev f : (b : Bool) → ℕ → P b → ℕ
f true zero p = zero
f true (suc n) p = zero
f false zero [] = zero
f false zero (x ∷ xs) = suc zero
f false (suc n) p = zero

abbrev r : ℕ
r = f false zero (zero ∷ [])
"
    );
    assert_eq!(nf(&src, "r"), "suc zero");
}

#[test]
fn an_overloaded_constructor_in_a_structural_call_is_read_per_candidate() {
    // ℕ.suc and T.suc have the same explicit arity and different implicit layouts; the call
    // `deep (suc n)` must still be read as ℕ's suc (the one the split took)
    let src = format!(
        "{NAT}
data T : Type 0 where
  base : T
  suc : {{k : ℕ}} → T → T

abbrev deep : ℕ → ℕ
deep zero = zero
deep (suc zero) = suc zero
deep (suc (suc n)) = suc (deep (suc n))

abbrev d : ℕ
d = deep (suc (suc (suc zero)))
"
    );
    assert_eq!(nf(&src, "d"), "ℕ.suc (ℕ.suc (ℕ.suc zero))");
}

#[test]
fn elim_as_an_expression() {
    let src = format!(
        "{NAT}
-- as a λ: the eliminator on the argument it stands for
abbrev pred : ℕ → ℕ
pred = elim [ zero ↦ zero | suc n ↦ n ]

-- on a scrutinee, with a recursive call through the node (double stands for its own argument)
abbrev double : ℕ → ℕ
double = elim [ zero ↦ zero | suc (n → h) ↦ suc (suc h) ]

-- a named hypothesis in a case
abbrev double' : ℕ → ℕ
double' n = elim n [ zero ↦ zero | suc (m → h) ↦ suc (suc h) ]

abbrev not : Bool → Bool
not b = elim b [ true ↦ false | false ↦ true ]

-- inside a clause body, on a pattern variable: the call resolves through the CLAUSE's split on m
infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
zero + n = n
suc m + n = elim n [ zero ↦ suc m | suc k ↦ suc (suc (m + k)) ]

-- a non-variable scrutinee: constant motive
abbrev isZ : ℕ → Bool
isZ n = elim (pred n) [ zero ↦ true | suc _ ↦ false ]

abbrev p3 : ℕ
p3 = pred (suc (suc (suc zero)))

abbrev d2 : ℕ
d2 = double (suc (suc zero))

abbrev d2' : ℕ
d2' = double' (suc (suc zero))

abbrev nn : Bool
nn = not (not false)

abbrev s : ℕ
s = suc (suc zero) + suc zero

abbrev z1 : Bool
z1 = isZ (suc zero)
"
    );
    assert_eq!(nf(&src, "p3"), "suc (suc zero)");
    assert_eq!(nf(&src, "d2"), "suc (suc (suc (suc zero)))");
    assert_eq!(nf(&src, "d2'"), "suc (suc (suc (suc zero)))");
    assert_eq!(nf(&src, "nn"), "false");
    // (suc m) + (suc k) = suc (suc (m + k)): 2 + 1 = suc (suc (1 + 0)) = suc (suc 1) = 3
    assert_eq!(nf(&src, "s"), "suc (suc (suc zero))");
    assert_eq!(nf(&src, "z1"), "true");
}

#[test]
fn elim_errors() {
    let src = format!("{NAT}\nabbrev pred : ℕ → ℕ\npred = elim [ suc n ↦ n ]\n");
    let (kind, msg) = first_error(&src, "pred");
    assert_eq!(kind, "MissingCases", "{msg}");
    assert_eq!(super::told_to_write(&msg), ["zero ↦ "], "{msg}");
    // under two nested splits `half k` is two constructors deep from the argument: nobody's
    // hypothesis
    let src = format!(
        "{NAT}\nabbrev half : ℕ → ℕ\nhalf = elim [ zero ↦ zero | suc n ↦ elim n [ zero ↦ zero | suc k ↦ suc (half k) ] ]\n"
    );
    let (kind, msg) = first_error(&src, "half");
    assert_eq!(kind, "NotStructural", "{msg}");
    // nor is a call read THROUGH an inner `elim` (its split re-binds nothing, so that reading
    // would hold only extensionally): name the inner hypothesis instead — it is the enclosing
    // case at n := k, i.e. step2 (suc k)
    let src = format!(
        "{NAT}\nabbrev step2 : ℕ → ℕ\nstep2 = elim [ zero ↦ zero | suc n ↦ elim n [ zero ↦ zero | suc k ↦ suc (step2 (suc k)) ] ]\n"
    );
    let (kind, msg) = first_error(&src, "step2");
    assert_eq!(kind, "NotStructural", "{msg}");
    // naming the inner elim's hypothesis: h is THAT eliminator at k — here the enclosing case
    // `elim n […]` at n := k, i.e. step2 (suc k) (no case uses anything else that depends on n)
    let src = format!(
        "{NAT}\nabbrev step2 : ℕ → ℕ\nstep2 = elim [ zero ↦ zero | suc n ↦ elim n [ zero ↦ zero | suc (k → h) ↦ suc h ] ]\nabbrev v : ℕ\nv = step2 (suc (suc (suc (suc zero))))\n"
    );
    // step2 (suc (suc k)) = suc (step2 (suc k)), step2 1 = step2 0 = 0: step2 4 = 3
    assert_eq!(nf(&src, "v"), "suc (suc (suc zero))");
    // the same by clauses
    let src = format!(
        "{NAT}\nabbrev step2 : ℕ → ℕ\nstep2 zero = zero\nstep2 (suc zero) = zero\nstep2 (suc (suc k)) = suc (step2 (suc k))\nabbrev v : ℕ\nv = step2 (suc (suc (suc (suc zero))))\n"
    );
    assert_eq!(nf(&src, "v"), "suc (suc (suc zero))");
}

#[test]
fn elim_with_no_cases_nested_cases_and_in_synthesis_position() {
    let src = format!(
        "{NAT}
data ⊥ : Type 0 where

abbrev absurd : (A : Type 0) → ⊥ → A
absurd A e = elim e [ ]

-- nested constructor patterns in cases split the field further

abbrev pred2 : ℕ → ℕ
pred2 = elim [ zero ↦ zero | suc zero ↦ zero | suc (suc n) ↦ n ]

abbrev q : ℕ
q = pred2 (suc (suc (suc zero)))

"
    );
    nf(&src, "absurd");
    assert_eq!(nf(&src, "q"), "suc zero");
    // naming the hypothesis of a field two patterns deep inside ONE elim is refused (it would be
    // the inner eliminator's, capturing the outer one's at a stale instance)
    let src = format!(
        "{NAT}\nabbrev bad : ℕ → ℕ\nbad = elim [ zero ↦ zero | suc zero ↦ zero | suc (suc (n → h)) ↦ suc h ]\n"
    );
    let (kind, msg) = first_error(&src, "bad");
    assert_eq!(kind, "Scope", "{msg}");
    let src = format!("{NAT}\nabbrev bad : ℕ\nbad = (elim [ zero ↦ zero | suc n ↦ n ]) zero\n");
    let (kind, _) = first_error(&src, "bad");
    assert_eq!(kind, "CannotInfer");
}

#[test]
fn an_elim_lambda_after_an_implicit_binder_recurses_on_the_right_argument() {
    // {A} stands before the ℕ that the elim matches: the hypothesis is that of argument 2, not of A (so pin the value). With {A} written as a
    // pattern the hypothesis is had. Where the elim itself opens {A}, the field's type does not decide it, and no hypothesis can be named.
    let src = format!(
        "{NAT}
abbrev count : {{A : Type 0}} → ℕ → A → ℕ
count = elim [ zero ↦ λ a. zero | suc (n → h) ↦ λ a. suc (h a) ]

-- with the implicit written as a pattern
abbrev count' : {{A : Type 0}} → ℕ → A → ℕ
count' {{A}} = elim [ zero ↦ λ a. zero | suc (n → h) ↦ λ a. suc (suc (h a)) ]

abbrev c2 : ℕ
c2 = count' {{A = Bool}} (suc (suc zero)) true
"
    );
    assert_eq!(first_error(&src, "count").0, "CannotInfer");
    assert_eq!(nf(&src, "c2"), "suc (suc (suc (suc zero)))");
}

#[test]
fn a_call_of_the_function_in_a_case_of_an_elim_is_no_recursion() {
    // an elim-λ that is NOT the body (an argument of something else): no node
    let src = format!(
        "{NAT}\nabbrev shift : (ℕ → ℕ) → ℕ → ℕ\nshift h n = h (suc n)\nabbrev f : ℕ → ℕ\nf = shift (elim [ zero ↦ zero | suc n ↦ suc (f n) ])\n"
    );
    let (kind, msg) = first_error(&src, "f");
    assert_eq!(kind, "NotStructural", "{msg}");
    // an elim on a named variable is not a node either: f n = elim n [ zero ↦ n | suc k ↦ f k ] must not
    // silently become f n = n
    let src = format!("{NAT}\nabbrev f : ℕ → ℕ\nf n = elim n [ zero ↦ n | suc k ↦ f k ]\n");
    let (kind, msg) = first_error(&src, "f");
    assert_eq!(kind, "NotStructural", "{msg}");
    let src = format!("{NAT}\nabbrev f : ℕ → ℕ\nf n = elim n [ zero ↦ zero | suc k ↦ f k ]\n");
    let (kind, msg) = first_error(&src, "f");
    assert_eq!(kind, "NotStructural", "{msg}");
    // under a constructor in a single clause
    let src =
        format!("{NAT}\nabbrev f : ℕ → ℕ\nf x = suc (elim x [ zero ↦ zero | suc m ↦ f m ])\n");
    let (kind, msg) = first_error(&src, "f");
    assert_eq!(kind, "NotStructural", "{msg}");
    // a chain of elim-λs for successive arguments recurses by a named hypothesis, later arguments passed to
    // it
    let src = format!(
        "{NAT}
infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
◌+◌ = elim
  [ zero ↦ elim [ zero ↦ zero | suc k ↦ suc k ]
  | suc (m → h) ↦ elim [ zero ↦ suc m | suc k ↦ suc (suc (h k)) ]
  ]

abbrev five : ℕ
five = suc (suc zero) + suc (suc (suc zero))

-- the later argument is a PARAMETER of the earlier hypothesis: any value may be passed there,
-- not just the case's own pattern (g 2 0 = suc (g 1 1) = suc (suc (suc (g 0 0))) = 3)
abbrev g : ℕ → ℕ → ℕ
g = elim
  [ zero ↦ elim [ zero ↦ zero | suc _ ↦ zero ]
  | suc (m → h) ↦ elim [ zero ↦ suc (h (suc zero)) | suc k ↦ suc (suc (h zero)) ]
  ]

abbrev g20 : ℕ
g20 = g (suc (suc zero)) zero
"
    );
    assert_eq!(nf(&src, "five"), "suc (suc (suc (suc (suc zero))))");
    assert_eq!(nf(&src, "g20"), "suc (suc (suc zero))");
}

#[test]
fn elim_review_round_two_cases() {
    // an elim-λ inside a compound SCRUTINEE is not the next argument (token must not leak)
    let src = format!(
        "{NAT}\nabbrev app : (ℕ → ℕ) → ℕ → ℕ\napp g x = g x\nabbrev f : ℕ → ℕ → ℕ\nf a = elim (app (elim [ zero ↦ zero | suc n ↦ suc (suc (f a n)) ]) a) [ zero ↦ λ y. zero | suc k ↦ λ y. suc k ]\n"
    );
    let (kind, msg) = first_error(&src, "f");
    assert_eq!(kind, "NotStructural", "{msg}");
    // an elim on the variable being recursed on: its cases still reach the CLAUSE's hypothesis,
    // written with the variable itself (it stays in scope and is not refined for that purpose)
    let src = format!(
        "{NAT}
abbrev f : ℕ → ℕ → ℕ
f zero y = y
f (suc m) y = elim m [ zero ↦ f m y | suc k ↦ f m (suc y) ]

abbrev r : ℕ
r = f (suc (suc (suc zero))) zero
"
    );
    // f 3 0 = f 2 1 (m=2=suc 1) = f 1 2 (m=1=suc 0) = f 0 2 (m = 0: zero case) = 2
    assert_eq!(nf(&src, "r"), "suc (suc zero)");
    // a clause ending in a tail elim-λ whose cases call on the clause's field and on their own
    let src = format!(
        "{NAT}
abbrev h2 : ℕ → ℕ → ℕ
h2 zero = λ y. y
h2 (suc m) = elim [ zero ↦ h2 m zero | suc (k → h) ↦ suc h ]

abbrev w : ℕ
w = h2 (suc zero) (suc (suc zero))
"
    );
    // h2 1 2 = suc (h2 1 1) = suc (suc (h2 1 0)) = suc (suc (h2 0 0)) = 2
    assert_eq!(nf(&src, "w"), "suc (suc zero)");
}

#[test]
fn an_elim_lambda_inside_a_non_genuine_elim_is_not_the_next_argument() {
    let src = format!(
        "{NAT}\nabbrev app : (ℕ → ℕ → ℕ) → ℕ → ℕ\napp k y = k zero (suc y)\nabbrev f : ℕ → ℕ → ℕ\nf n = app (elim [ zero ↦ elim [ zero ↦ zero | suc m ↦ suc (f n m) ] | suc _ ↦ λ y. zero ])\n"
    );
    let (kind, msg) = first_error(&src, "f");
    assert_eq!(kind, "NotStructural", "{msg}");
    let src = format!(
        "{NAT}\nabbrev f : ℕ → ℕ → ℕ\nf n = elim n [ zero ↦ elim [ zero ↦ zero | suc m ↦ suc (f n m) ] | suc k ↦ λ y. y ]\n"
    );
    let (kind, msg) = first_error(&src, "f");
    assert_eq!(kind, "NotStructural", "{msg}");
    // a let VALUE at the body's own level is not tail position either (token-only guard)
    let src = format!(
        "{NAT}\nabbrev shift : (ℕ → ℕ) → ℕ → ℕ\nshift h n = h (suc n)\nabbrev f : ℕ → ℕ → ℕ\nf a = let g : ℕ → ℕ = elim [ zero ↦ zero | suc n ↦ f a n ] in shift g a\n"
    );
    let (kind, msg) = first_error(&src, "f");
    assert_eq!(kind, "NotStructural", "{msg}");
    // (2) an implicit written under another name in the pattern is still aligned by its
    // signature name in a call
    let src = format!(
        "{NAT}
abbrev cnst : {{A : Type 0}} → ℕ → A → A
cnst {{A = X}} = elim [ zero ↦ λ a. a | suc (m → h) ↦ λ a. h a ]

abbrev c : ℕ
c = cnst {{A = ℕ}} (suc (suc zero)) (suc zero)
"
    );
    assert_eq!(nf(&src, "c"), "suc zero");
}

#[test]
fn an_elim_on_a_field_of_a_compound_scrutinee() {
    // the outer elim's scrutinee is not a variable (a pseudo-column the function does not take);
    // an inner elim on one of ITS fields must still find its column
    let src = format!(
        "{NAT}
abbrev pred : ℕ → ℕ
pred = elim [ zero ↦ zero | suc n ↦ n ]

abbrev f : ℕ → ℕ
f n = elim (pred n) [ zero ↦ zero | suc k ↦ elim k [ zero ↦ zero | suc j ↦ j ] ]

abbrev g : ℕ → ℕ → ℕ
g n = λ m. elim m [ zero ↦ zero | suc k ↦ elim k [ zero ↦ n | suc j ↦ j ] ]

abbrev v : ℕ
v = f (suc (suc (suc (suc zero))))

abbrev w : ℕ
w = g zero (suc (suc (suc zero)))
"
    );
    // f 4: pred 4 = 3 = suc 2; k = 2 = suc 1 → j = 1
    assert_eq!(nf(&src, "v"), "suc zero");
    // g 0 3: m = 3 = suc 2, k = 2 = suc 1 → 1
    assert_eq!(nf(&src, "w"), "suc zero");
}

#[test]
fn the_cases_of_an_elim_on_a_named_variable_may_not_use_the_variable() {
    // n inside `suc (m → h) ↦ n * h` would be the OUTER n (the eliminator does not substitute it):
    // rejected with the fix in the message, rather than silently not factorial
    let src = format!(
        "{NAT}
infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
zero + n = n
suc m + n = suc (m + n)

infixl 7 ◌*◌
abbrev ◌*◌ : ℕ → ℕ → ℕ
zero * n = zero
suc m * n = n + m * n

abbrev fact : ℕ → ℕ
fact n = elim n [ zero ↦ suc zero | suc (m → h) ↦ n * h ]
"
    );
    let (kind, msg) = first_error(&src, "fact");
    assert_eq!(kind, "ScrutineeInCase", "{msg}");
    assert!(msg.contains("is `suc m`"), "{msg}");
    // written with the constructor it is factorial
    let src2 = src.replace("↦ n * h ]", "↦ suc m * h ]")
        + "\nabbrev f3 : ℕ\nf3 = fact (suc (suc (suc zero)))\n";
    assert_eq!(nf(&src2, "f3"), "suc (suc (suc (suc (suc (suc zero)))))");
    // a recursive call through the enclosing clause's hypothesis may still name the variable
    // (it is that clause's m; the call became the hypothesis)
    let src3 = format!(
        "{NAT}\nabbrev f : ℕ → ℕ → ℕ\nf zero y = y\nf (suc m) y = elim m [ zero ↦ f m y | suc k ↦ f m (suc y) ]\nabbrev r : ℕ\nr = f (suc (suc (suc zero))) zero\n"
    );
    assert_eq!(nf(&src3, "r"), "suc (suc zero)");
}

#[test]
fn scrutinee_use_is_judged_on_the_written_name() {
    // an inner elim whose type PARAMETER is the scrutinee is not a written use
    let src = format!(
        "{NAT}
data W (n : ℕ) : Type 0 where
  mk : ℕ → W n

abbrev g : (n : ℕ) → W n → ℕ
g n w = elim n [ zero ↦ elim w [ mk k ↦ k ] | suc m ↦ zero ]

abbrev v : ℕ
v = g zero (mk (suc zero))
"
    );
    assert_eq!(nf(&src, "v"), "suc zero");
    // with a written motive the cases may use the variable
    let src = format!(
        "{NAT}
abbrev g : (P : ℕ → ℕ → Type 0) → ((a : ℕ) → (b : ℕ) → P a b) → (n : ℕ) → P n n
g P p n = elim n as (λ x. P x n) [ zero ↦ p zero n | suc m ↦ p (suc m) n ]
"
    );
    nf(&src, "g");
    // an inner elim ON the outer elim's variable is a use of it (a bare-variable scrutinee too)
    let src = format!(
        "{NAT}\nabbrev f : ℕ → ℕ\nf n = elim n [ zero ↦ zero | suc m ↦ elim n [ zero ↦ suc zero | suc _ ↦ zero ] ]\n"
    );
    let (kind, msg) = first_error(&src, "f");
    assert_eq!(kind, "ScrutineeInCase", "{msg}");
    // a use of an OUTER elim's variable inside an inner elim's case is still a use
    let src = format!(
        "{NAT}\nabbrev f : ℕ → ℕ → ℕ\nf n k = elim n [ zero ↦ zero | suc m ↦ elim k [ zero ↦ n | suc j ↦ j ] ]\n"
    );
    let (kind, msg) = first_error(&src, "f");
    assert_eq!(kind, "ScrutineeInCase", "{msg}");
    assert!(msg.contains("is `suc m`"), "{msg}");
    // the message names the nested case pattern it is under
    let src = format!(
        "{NAT}\nabbrev f : ℕ → ℕ\nf n = elim n [ zero ↦ zero | suc zero ↦ zero | suc (suc k) ↦ n ]\n"
    );
    let (kind, msg) = first_error(&src, "f");
    assert_eq!(kind, "ScrutineeInCase", "{msg}");
    assert!(msg.contains("is `suc (suc k)`"), "{msg}");
    // passing the variable where an enclosing hypothesis is APPLIED to it is a use (the method
    // would close over the unmatched value): suc a + n by an elim on n must write suc k
    let src = format!(
        "{NAT}\ninfixl 6 ◌+◌\nabbrev ◌+◌ : ℕ → ℕ → ℕ\nzero + n = n\nsuc a + n = elim n [ zero ↦ suc a | suc k ↦ suc (suc (a + n)) ]\n"
    );
    let (kind, msg) = first_error(&src, "◌+◌");
    assert_eq!(kind, "ScrutineeInCase", "{msg}");
}

/// What the refusal of a use of the matched variable advises is followed, and admitted. It gives an edit for each of two cases.
/// `value`: the matched value is meant, and the case's pattern serves; `blank`: once its `_` has a name. `kept`: the type of a variable bound before the
/// `elim` has the unmatched value: there the pattern does not fit, and `_` or a written motive serves. `dependent`: the type of the `elim` mentions
/// the variable, so the motive binds it. `indexed`: the variable's type has an index, so the motive binds that too.
#[test]
fn what_the_refusal_of_the_matched_variable_advises_is_admitted() {
    const VEC: &str = "data Vec (A : Type 0) : ℕ → Type 0 where\n  vnil : Vec A zero\n  vcons : {n : ℕ} → A → Vec A n → Vec A (suc n)\n";
    let text = |name: &str, ty: &str, body: &str| {
        format!("{NAT}\n{VEC}\nabbrev {name} : (n : ℕ) → Vec ℕ n → {ty}\n{name} n u = {body}\n")
    };
    let refused = |name: &str, ty: &str, body: &str| first_error(&text(name, ty, body), name);
    let admitted = |name: &str, ty: &str, body: &str| {
        nf(&text(name, ty, body), name);
    };
    let (kind, msg) = refused("value", "ℕ", "elim n [ zero ↦ zero | suc k ↦ n ]");
    assert_eq!(kind, "ScrutineeInCase", "{msg}");
    assert!(
        msg.contains(" — for the matched value, write `suc k` — "),
        "{msg}"
    );
    admitted("value", "ℕ", "elim n [ zero ↦ zero | suc k ↦ suc k ]");
    let (kind, msg) = refused("blank", "ℕ", "elim n [ zero ↦ zero | suc _ ↦ n ]");
    assert_eq!(kind, "ScrutineeInCase", "{msg}");
    assert!(
        msg.contains("write `suc _`, with a name for each `_`, in the pattern too — "),
        "{msg}"
    );
    let (_, msg) = refused("rest", "ℕ", "elim n [ zero ↦ zero | _ ↦ n ]");
    assert!(
        msg.contains("put a new name in place of that `_`, and write that name here — "),
        "{msg}"
    );
    admitted("rest", "ℕ", "elim n [ zero ↦ zero | m ↦ m ]");
    let call = "g : ℕ → ℕ\ng zero = zero\ng (suc m) = elim m [ suc (k → h) ↦ h | _ ↦ g m ]\n";
    let (kind, msg) = first_error(&format!("{NAT}\n{call}"), "g");
    assert_eq!(kind, "ScrutineeInCase", "{msg}");
    assert!(!msg.contains("to call at"), "{msg}");
    let kept = |ty: &str| format!("[ zero ↦ zero | suc k ↦ let c : {ty} = u in k ]");
    let (kind, msg) = refused("kept", "ℕ", &format!("elim n {}", kept("Vec ℕ n")));
    assert_eq!(kind, "ScrutineeInCase", "{msg}");
    assert!(
        msg.contains("write `_` where the rest decides it, or give the `elim` a motive, `elim n as (λ ī x. T) [ … ]`, with `T` the type of the whole `elim`, `x` for `n` in it and `ī` for the indices of the type of `n`, if it has any"),
        "{msg}"
    );
    // (the pattern is the wrong edit here, which is why the refusal tells the two cases apart)
    let (kind, msg) = refused("kept", "ℕ", &format!("elim n {}", kept("Vec ℕ (suc k)")));
    assert_eq!(kind, "TypeMismatch", "{msg}");
    admitted("kept", "ℕ", &format!("elim n {}", kept("Vec ℕ _")));
    admitted(
        "kept",
        "ℕ",
        &format!("elim n as (λ x. ℕ) {}", kept("Vec ℕ n")),
    );
    const CASES: &str = "[ zero ↦ vnil | suc k ↦ let c : Vec ℕ n = u in vcons k (fill k) ]";
    let fill =
        "abbrev fill : (n : ℕ) → Vec ℕ n\nfill zero = vnil\nfill (suc k) = vcons k (fill k)\n";
    let dependent = |motive: &str| {
        format!(
            "{NAT}\n{VEC}\n{fill}\nabbrev dependent : (n : ℕ) → Vec ℕ n → Vec ℕ n\ndependent n u = elim n {motive}{CASES}\n"
        )
    };
    // (with no motive the goal is left alone, and the first case does not fit it)
    let (kind, msg) = first_error(&dependent(""), "dependent");
    assert_eq!(kind, "TypeMismatch", "{msg}");
    nf(&dependent("as (λ x. Vec ℕ x) "), "dependent");
    let indexed = |motive: &str| {
        format!("elim u {motive}[ vnil ↦ zero | vcons x xs ↦ let c : Vec ℕ n = u in x ]")
    };
    // (with no motive it is refused before the use of `u` is met: `n` is bound outside the `elim`)
    let (kind, msg) = refused("indexed", "ℕ", &indexed(""));
    assert_eq!(kind, "IndexEquationNotSolved", "{msg}");
    assert!(msg.contains("give the `elim` a motive"), "{msg}");
    admitted("indexed", "ℕ", &indexed("as (λ i x. ℕ) "));
}

/// An `elim` expression solves nothing that is bound outside it. So no goal in a case of one shows a variable that no binder of the case can name (an earlier claim was
/// about such goals): `before`, a bare `elim [ … ]` as a clause's whole right-hand side at an index that the clause has bound, and `nested`, a nested `refl` between two arguments, are refused.
/// With its motive written, or by clauses, each is admitted.
#[test]
fn an_elim_that_would_refine_what_is_bound_outside_it_is_refused_and_its_remedies_are_admitted() {
    const PRE: &str = "data Vec (A : Type 0) : ℕ → Type 0 where\n  vnil : Vec A zero\n  vcons : {n : ℕ} → A → Vec A n → Vec A (suc n)\n\n\
                       data M (A : Type 0) : Type 0 where\n  no : M A\n  ju : A → M A\n\n\
                       data D (A : Type 0) : Type 0 where\n  yes : A → D A\n  nope : D A\n";
    let refused = |text: &str, name: &str| {
        let (kind, msg) = first_error(&format!("{NAT}\n{PRE}\n{text}"), name);
        assert_eq!(kind, "IndexEquationNotSolved", "{text}: {msg}");
    };
    let admitted = |text: &str, name: &str| {
        nf(&format!("{NAT}\n{PRE}\n{text}"), name);
    };
    const BEFORE: &str = "abbrev before : {n : ℕ} → Vec ℕ n → Vec ℕ n → Vec ℕ n\n";
    refused(
        &format!("{BEFORE}before {{n = k}} v = elim [ vnil ↦ vnil | vcons {{n = m}} x xs ↦ ? ]\n"),
        "before",
    );
    refused(
        &format!(
            "{BEFORE}before {{n = k}} v y = elim y [ vnil ↦ vnil | vcons {{n = m}} x xs ↦ let h : Vec ℕ k = v in vcons x xs ]\n"
        ),
        "before",
    );
    admitted(
        &format!(
            "{BEFORE}before {{n = k}} v y = elim y as (λ j _. Vec ℕ j) [ vnil ↦ vnil | vcons {{n = m}} x xs ↦ let h : Vec ℕ k = v in vcons x xs ]\n"
        ),
        "before",
    );
    admitted(
        &format!(
            "{BEFORE}before v vnil = vnil\nbefore v (vcons {{n = m}} x xs) = let h : Vec ℕ (suc m) = v in vcons x xs\n"
        ),
        "before",
    );
    const NESTED: &str = "abbrev nested : (a b : ℕ) → D (Prim.Id ℕ a b) → Vec ℕ a → M (Vec ℕ b)\n";
    refused(
        &format!("{NESTED}nested a b d v = elim d [ yes refl ↦ ? | nope ↦ no ]\n"),
        "nested",
    );
    refused(
        &format!(
            "{NESTED}nested a b d v = elim d [ yes e ↦ elim e [ refl ↦ let h : M (Vec ℕ a) = ju v in h ] | nope ↦ no ]\n"
        ),
        "nested",
    );
    admitted(
        &format!("{NESTED}nested a b (yes refl) v = ju v\nnested a b nope v = no\n"),
        "nested",
    );
}

#[test]
fn an_elim_on_a_named_variable_is_a_local_eliminator() {
    // Its methods close over the context AS IT STANDS, the enclosing clause's hypotheses
    // included, and `(k → hk)` names THIS eliminator's result at k — not "g at suc k". Here the suc-case's methods capture r = g m; hk re-enters them with that
    // same r at every depth, so g (suc m) ≡ suc (g m) for every m and g 2 = 2. (Reading hk as
    // "g (suc k)" would give g 2 = g 1 = 1 — that function is the clause form below.) Documented
    // in docs/elaborator/s4 §4.10's as-built note; the alternative that makes the elim a split
    // of g itself was measured and is recorded there.
    let src = format!(
        "{NAT}\nabbrev g : ℕ → ℕ\ng zero = zero\ng (suc m) = let r = g m in elim m [ zero ↦ suc r | suc (k → hk) ↦ hk ]\nabbrev t : ℕ\nt = g (suc (suc zero))\n"
    );
    assert_eq!(nf(&src, "t"), "suc (suc zero)");
    // with `g m` written inside the case the text reads as if m were zero there: refused
    let src = format!(
        "{NAT}\nabbrev g : ℕ → ℕ\ng zero = zero\ng (suc m) = elim m [ zero ↦ suc (g m) | suc (k → hk) ↦ hk ]\n"
    );
    let (kind, msg) = first_error(&src, "g");
    assert_eq!(kind, "ScrutineeInCase", "{msg}");
    assert!(msg.contains("names its induction hypothesis"), "{msg}");
    // the clause form of the other reading: g 2 = g 1 = suc (g 0) = 1
    let src = format!(
        "{NAT}\nabbrev g : ℕ → ℕ\ng zero = zero\ng (suc zero) = suc (g zero)\ng (suc (suc k)) = g (suc k)\nabbrev t : ℕ\nt = g (suc (suc zero))\n"
    );
    assert_eq!(nf(&src, "t"), "suc zero");
    // without a named inner hypothesis there is no re-entry: the enclosing hypothesis is used
    // once per call, so recursion on m through the clause's hypothesis is plain — three deep
    let src = format!(
        "{NAT}
abbrev f : ℕ → ℕ → ℕ
f zero y = y
f (suc m) y = elim m [ zero ↦ f m (suc y) | suc zero ↦ f m (suc (suc y)) | suc (suc k) ↦ f m y ]

abbrev a : ℕ
a = f (suc (suc (suc zero))) zero
"
    );
    // f 3 0: m = 2 = suc (suc 0) → f 2 0; m = 1 = suc zero → f 1 2; m = 0 → f 0 3 = 3
    assert_eq!(nf(&src, "a"), "suc (suc (suc zero))");
    // an independent fold over the matched variable names its hypothesis freely (f (suc m) y = m + y)
    let src = format!(
        "{NAT}\nabbrev f : ℕ → ℕ → ℕ\nf zero y = y\nf (suc m) y = elim m [ zero ↦ y | suc (k → hk) ↦ suc hk ]\nabbrev b : ℕ\nb = f (suc (suc (suc zero))) (suc zero)\n"
    );
    // f 3 1 = (m = 2) 2 + 1 = 3
    assert_eq!(nf(&src, "b"), "suc (suc (suc zero))");
}

#[test]
fn an_elim_with_a_written_motive_on_an_indexed_scrutinee_is_j() {
    // the identity family as an indexed data type and its eliminator through `elim p as P`:
    // the motive ranges over the index then the scrutinee; J computes on refl exactly
    let src = format!(
        "{NAT}
data Id (A : Type 0) (a : A) : A → Type 0 where
  refl : Id A a a

abbrev J : (A : Type 0) → (a : A) → (P : (b : A) → Id A a b → Type 0) → P a refl → (b : A) → (p : Id A a b) → P b p
J A a P d b p = elim p as P [ refl ↦ d ]

abbrev subst : (A : Type 0) → (P : A → Type 0) → (a : A) → (b : A) → Id A a b → P a → P b
subst A P a b e = J A a (λ y q. P a → P y) (λ t. t) b e

abbrev tr : (A : Type 0) → (P : A → Type 0) → (a : A) → (b : A) → Id A a b → P b → P a
tr A P a b e = J A a (λ y q. P y → P a) (λ t. t) b e

abbrev cong : (A : Type 0) → (B : Type 0) → (f : A → B) → (a : A) → (b : A) → Id A a b → Id B (f a) (f b)
cong A B f a b e = J A a (λ y q. Id B (f a) (f y)) refl b e

abbrev two : ℕ
two = subst ℕ (λ k. ℕ) zero zero refl (suc (suc zero))

abbrev c : Id ℕ (suc zero) (suc zero)
c = cong ℕ ℕ suc zero zero refl
"
    );
    assert_eq!(nf(&src, "two"), "suc (suc zero)");
    assert_eq!(nf(&src, "c"), "refl");
    // without `as`: `b` is bound outside the `elim`, where nothing is solved
    let src2 = src.replace(
        "J A a P d b p = elim p as P [ refl ↦ d ]",
        "J A a P d b p = elim p [ refl ↦ d ]",
    );
    assert_eq!(first_error(&src2, "J").0, "IndexEquationNotSolved");
    // at a non-variable index (Id A a a — K) matches §7.8's equations apply and the reflexive one is
    // stuck: `a_local_elim_binds_nothing_of_the_context_again` below
    // a motive of the wrong shape is refused with the eliminator's expected motive type
    let src3 = src.replace(
        "J A a P d b p = elim p as P [ refl ↦ d ]",
        "J A a P d b p = elim p as (λ q. P b q) [ refl ↦ d ]",
    );
    let (kind, msg) = first_error(&src3, "J");
    assert_eq!(kind, "TypeMismatch", "{msg}");
    // a motive that is not a λ must synthesize exactly the eliminator's motive parameter
    let src5 = src.replace(
        "J A a P d b p = elim p as P [ refl ↦ d ]",
        "J A a P d b p = elim p as (P b) [ refl ↦ d ]",
    );
    let (kind, msg) = first_error(&src5, "J");
    assert_eq!(kind, "TypeMismatch", "{msg}");
    assert!(
        msg.contains("the scrutinee's indices, then the scrutinee"),
        "{msg}"
    );
    // one of the right type whose instance at the scrutinee is not the goal
    let src6 = src.replace(
        "J A a P d b p = elim p as P [ refl ↦ d ]",
        "J A a P d b p = elim p as (λ b' q. P a refl) [ refl ↦ d ]",
    );
    let (kind, msg) = first_error(&src6, "J");
    assert_eq!(kind, "TypeMismatch", "{msg}");
    assert!(msg.contains("at the scrutinee"), "{msg}");
}

#[test]
fn the_prelude_is_in_scope_and_shadowable() {
    // Id / refl / J / tr / J' / Unit / tt come from the built-in prelude; J and J' compute on refl
    let src = format!(
        "{NAT}
abbrev two : ℕ
two = tr {{0, 0}} ℕ zero (λ k. ℕ) zero refl (suc (suc zero))

abbrev sym : (a : ℕ) → (b : ℕ) → Id {{0}} ℕ a b → Id {{0}} ℕ b a
sym a b e = J' {{0, 0}} ℕ b (λ x q. Id {{0}} ℕ b x) refl a e

abbrev s : Id {{0}} ℕ zero zero
s = sym zero zero refl

abbrev u : Unit {{0}}
u = tt

-- tr and J' compute on refl by CONVERSION (matches §7.1 relies on it): these hold by refl
abbrev trβ : Id {{0}} ℕ (tr {{0, 0}} ℕ zero (λ k. ℕ) zero refl (suc zero)) (suc zero)
trβ = refl

abbrev J'β : Id {{0}} ℕ (J' {{0, 0}} ℕ zero (λ x q. ℕ) (suc zero) zero refl) (suc zero)
J'β = refl

"
    );
    // the printed `Prim.…` names round-trip, and reach the prelude past a shadowing declaration
    let shadowed = format!(
        "{NAT}
abbrev refl : ℕ
refl = zero

abbrev p : Prim.Id {{0}} ℕ zero zero
p = Prim.refl

abbrev q : ℕ
q = Prim.tr {{0, 0}} ℕ zero (λ k. ℕ) zero Prim.refl refl
"
    );
    assert_eq!(nf(&shadowed, "q"), "zero");
    assert_eq!(nf(&src, "two"), "suc (suc zero)");
    // (the kernel knows the prelude's names as `Prim.…`)
    assert_eq!(nf(&src, "s"), "refl");
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    assert!(c.prim.is_some());
    // the prelude's declarations are not reported as the file's
    assert!(
        c.decls.iter().all(|d| d.name != "J" && d.name != "Id"),
        "{:?}",
        c.decls.iter().map(|d| &d.name).collect::<Vec<_>>()
    );
    // a file may declare its own `refl` (the cubical library does): it shadows the prelude's
    let src = format!("{NAT}\nabbrev refl : ℕ\nrefl = zero\nabbrev r : ℕ\nr = refl\n");
    assert_eq!(nf(&src, "r"), "zero");
    // and a file's `tr` that fails to SCOPE still shadows it: a later use is a use of the
    // rejected declaration, not silently of the prelude's
    let src = format!("{NAT}\nabbrev tr : ℕ → ℕ\ntr n = oops\nabbrev two : ℕ\ntwo = tr zero\n");
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let two = c.decls.iter().find(|d| d.name == "two").expect("two");
    assert_ne!(two.status, crate::session::Status::Admitted, "{two:?}");
    // likewise a data group named like the prelude's that fails to scope
    let src = format!(
        "{NAT}\ndata Id : Type 0 where\n  mk : Oops → Id\nabbrev x : Id {{0}} ℕ zero zero\nx = refl\n"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let x = c.decls.iter().find(|d| d.name == "x").expect("x");
    assert_ne!(x.status, crate::session::Status::Admitted, "{x:?}");
    // a file's own CONSTRUCTOR `refl` (of another family) hides the prelude's from then on
    // rather than overloading with it; `Prim.refl` still names it
    let src = format!(
        "{NAT}\ndata Foo : Type 0 where\n  refl : Foo\nabbrev x : Id {{0}} ℕ zero zero\nx = refl\nabbrev y : Id {{0}} ℕ zero zero\ny = Prim.refl\n"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let status = |n: &str| c.decls.iter().find(|d| d.name == n).expect(n).status;
    assert_ne!(status("x"), crate::session::Status::Admitted);
    assert_eq!(status("y"), crate::session::Status::Admitted);
    // `Prim.X` for an X the prelude lacks, and when a data type `Prim` of the file's own hides the path
    let (kind, msg) = first_error(&format!("{NAT}\nabbrev n : ℕ\nn = Prim.nope\n"), "n");
    assert_eq!(kind, "Scope", "{msg}");
    assert!(
        msg.contains("module `Prim` has no `nope` that can be named from here"),
        "{msg}"
    );
    let (kind, msg) = first_error(
        &format!(
            "pub {NAT}\npub data Prim : Type 0 where\n  mk : Prim\nabbrev pub p : Prim.Id {{0}} ℕ zero zero\np = Prim.refl\n"
        ),
        "p",
    );
    assert_eq!(kind, "Scope", "{msg}");
    assert!(
        msg.starts_with("`Prim.Id`: data type `Prim` has no constructor `Id`"),
        "{msg}"
    );
    // (so does a plain definition, which has no members. `Prim.Id` is then a projection from it.
    // Behind `package.` the prelude is reached)
    let (kind, msg) = first_error(
        &format!(
            "pub {NAT}\nabbrev pub Prim : ℕ\nPrim = zero\nabbrev pub p : Prim.Id {{0}} ℕ zero zero\np = Prim.refl\n"
        ),
        "p",
    );
    assert_eq!(kind, "ExpectedRecord", "{msg}");
    assert!(
        msg.starts_with("`.Id` projects from a record, but this has type `ℕ`"),
        "{msg}"
    );
    let src = format!(
        "pub {NAT}\nabbrev pub Prim : ℕ\nPrim = zero\nabbrev pub p : package.Prim.Id {{0}} ℕ zero zero\np = package.Prim.refl\n"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let p = c.decls.iter().find(|d| d.name == "p").expect("p");
    assert_eq!(p.status, crate::session::Status::Admitted, "{:?}", p.errors);
}

#[test]
fn indexed_elim_with_a_motive_more_shapes() {
    let src = format!(
        "{NAT}
-- a λ motive over index and scrutinee
abbrev J2 : (A : Type 0) → (a : A) → (P : (b : A) → Id {{0}} A a b → Type 0) → P a refl → (b : A) → (p : Id {{0}} A a b) → P b p
J2 A a P d b p = elim p as (λ b' q. P b' q) [ refl ↦ d ]

-- two indices, a compound (let-bound) scrutinee, a zero-constructor indexed family
infix 4 ◌≤◌
data ◌≤◌ : ℕ → ℕ → Type 0 where
  z≤ : {{n : ℕ}} → zero ≤ n
  s≤ : {{m n : ℕ}} → m ≤ n → suc m ≤ suc n

abbrev lower : (m : ℕ) → (n : ℕ) → m ≤ n → ℕ
lower m n e = elim e as (λ a b x. ℕ) [ z≤ ↦ zero | s≤ (k → h) ↦ suc h ]

abbrev mk : (n : ℕ) → zero ≤ n
mk n = z≤ {{n = n}}

abbrev viaLet : (n : ℕ) → ℕ
viaLet n = elim (mk n) as (λ a b x. ℕ) [ z≤ ↦ n | s≤ _ ↦ zero ]

data Bot : ℕ → Type 0 where

abbrev absurd : (A : Type 0) → (n : ℕ) → Bot n → A
absurd A n b = elim b as (λ m x. A) [ ]

abbrev l2 : ℕ
l2 = lower (suc (suc zero)) (suc (suc (suc zero))) (s≤ {{m = suc zero}} {{n = suc (suc zero)}} (s≤ {{m = zero}} {{n = suc zero}} (z≤ {{n = suc zero}})))

abbrev v3 : ℕ
v3 = viaLet (suc (suc (suc zero)))
"
    );
    assert_eq!(nf(&src, "l2"), "suc (suc zero)");
    assert_eq!(nf(&src, "v3"), "suc (suc (suc zero))");
    nf(&src, "J2");
    nf(&src, "absurd");
}

const VEC: &str = "
data Vec (A : Type 0) : ℕ → Type 0 where
  nil  : Vec A zero
  cons : {n : ℕ} → A → Vec A n → Vec A (suc n)
";

#[test]
fn clauses_on_an_indexed_family_by_rule_two() {
    // the scrutinee's index is a distinct variable (n): the motive binds it, each case
    // instantiates it to the constructor's target, recursive calls go through the hypothesis
    // at the field's own index (matches §10.1 rule 2, matches §11.8)
    let src = format!(
        "{NAT}{VEC}
infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
zero + m = m
suc k + m = suc (k + m)

abbrev length : {{A : Type 0}} {{n : ℕ}} → Vec A n → ℕ
length nil = zero
length (cons x xs) = suc (length xs)

abbrev map : {{A B : Type 0}} {{n : ℕ}} → (A → B) → Vec A n → Vec B n
map f nil = nil
map {{B}} f (cons {{n}} x xs) = cons {{n = n}} (f x) (map {{B = B}} f xs)

abbrev append : {{A : Type 0}} {{m n : ℕ}} → Vec A m → Vec A n → Vec A (m + n)
append nil ys = ys
append {{n = n}} (cons {{n = k}} x xs) ys = cons {{n = k + n}} x (append {{n = n}} xs ys)

abbrev v2 : Vec ℕ (suc (suc zero))
v2 = cons {{n = suc zero}} (suc zero) (cons {{n = zero}} zero nil)

abbrev two : ℕ
two = suc (suc zero)

abbrev l : ℕ
l = length {{A = ℕ}} {{n = two + two}} (append {{A = ℕ}} {{m = two}} {{n = two}} v2 (map {{A = ℕ}} {{B = ℕ}} {{n = two}} suc v2))

abbrev m2 : Vec ℕ (suc (suc zero))
m2 = map {{A = ℕ}} {{B = ℕ}} {{n = two}} (λ k. suc (suc k)) v2
"
    );
    assert_eq!(nf(&src, "l"), "suc (suc (suc (suc zero)))");
    assert_eq!(
        nf(&src, "m2"),
        "cons {n = suc zero} (suc (suc (suc zero))) (cons {n = zero} (suc (suc zero)) nil)"
    );
}

#[test]
fn rule_two_boundaries() {
    // an index that is not a variable (vtail's suc n) takes index equations (matches §7.4, rule 3),
    // which the unifier discharges: the nil case is impossible, the cons case solved
    let src = format!(
        "{NAT}{VEC}\nabbrev vtail : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → Vec A n\nvtail (cons x xs) = xs\nabbrev v1 : Vec ℕ (suc zero)\nv1 = vtail {{A = ℕ}} {{n = suc zero}} (cons {{n = suc zero}} zero (cons {{n = zero}} (suc zero) nil))\n"
    );
    assert_eq!(nf(&src, "v1"), "cons {n = zero} (suc zero) nil");
    // a written index argument in a recursive call must be the recursive field's own index
    let src = format!(
        "{NAT}{VEC}\nabbrev len : {{A : Type 0}} {{n : ℕ}} → Vec A n → ℕ\nlen nil = zero\nlen (cons {{n}} x xs) = suc (len {{n = suc n}} xs)\n"
    );
    let (kind, msg) = first_error(&src, "len");
    assert_eq!(kind, "TypeMismatch", "{msg}");
    let src = format!(
        "{NAT}{VEC}\nabbrev len : {{A : Type 0}} {{n : ℕ}} → Vec A n → ℕ\nlen nil = zero\nlen (cons {{n}} x xs) = suc (len {{n = n}} xs)\nabbrev k : ℕ\nk = len {{A = ℕ}} {{n = suc zero}} (cons {{n = zero}} zero nil)\n"
    );
    assert_eq!(nf(&src, "k"), "suc zero");
    // an index determined by the match cannot be matched again (an inaccessible pattern)
    let src = format!(
        "{NAT}{VEC}\nabbrev hd : {{A : Type 0}} → (n : ℕ) → A → Vec A n → A\nhd zero d nil = d\nhd (suc k) d (cons x xs) = x\n"
    );
    // (n is split first — it is the leftmost column with a constructor in every clause — so by
    // the time v is split its index is the constructor zero / suc k, not a variable: rule 3,
    // whose unifier refutes the two absurd cases and accepts these two)
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    assert!(c.accepted(), "{:?}", c.decls);
    // an `elim` on a scrutinee at variable indices, under its motive
    let src = format!(
        "{NAT}{VEC}\nabbrev isNil : {{A : Type 0}} {{n : ℕ}} → Vec A n → Bool\nisNil v = elim v as (λ _ _. Bool) [ nil ↦ true | cons _ _ ↦ false ]\nabbrev b : Bool\nb = isNil {{A = ℕ}} {{n = zero}} nil\n"
    );
    assert_eq!(nf(&src, "b"), "true");
}

#[test]
fn rule_two_treats_a_determined_index_as_an_inaccessible_pattern() {
    // an elim chain whose index argument is NAMED: inside each case the name is the
    // constructor's target index, so the hypothesis is the function at the field
    let src = format!(
        "{NAT}{VEC}\nabbrev g : (n : ℕ) → Vec ℕ n → ℕ\ng n nil = n\ng n (cons {{n = k}} x xs) = g k xs\nabbrev t : ℕ\nt = g (suc zero) (cons {{n = zero}} zero nil)\n"
    );
    // g 1 (cons _ nil) = g 0 nil = (nil case: n, which is zero there) = 0
    assert_eq!(nf(&src, "t"), "zero");
    // a written pattern variable at the index column denotes that index (confirmation holds)
    let src = format!(
        "{NAT}{VEC}\nabbrev hd : {{A : Type 0}} → (n : ℕ) → Vec A n → A → A\nhd n nil d = d\nhd n (cons x xs) d = x\nabbrev idx : (n : ℕ) → Vec ℕ n → ℕ\nidx n nil = n\nidx n (cons x xs) = n\nabbrev i1 : ℕ\ni1 = idx (suc zero) (cons {{n = zero}} zero nil)\n"
    );
    // idx at cons: n is suc k = suc zero
    assert_eq!(nf(&src, "i1"), "suc zero");
    // a call under a rule-2 split
    let src = format!(
        "{NAT}{VEC}\ninfixl 6 ◌+◌\nabbrev ◌+◌ : ℕ → ℕ → ℕ\nzero + m = m\nsuc k + m = suc (k + m)\nabbrev sum : {{n : ℕ}} → Vec ℕ n → ℕ\nsum nil = zero\nsum (cons x xs) = x + sum xs\nabbrev s : ℕ\ns = sum {{n = suc (suc zero)}} (cons {{n = suc zero}} (suc zero) (cons {{n = zero}} (suc (suc zero)) nil))\n"
    );
    assert_eq!(nf(&src, "s"), "suc (suc (suc zero))");
    // a nested split on the field that is the recursive field's index: calls read its instance
    // index through that refinement
    let src = format!(
        "{NAT}{VEC}\nabbrev f : {{A : Type 0}} {{n : ℕ}} → Vec A n → ℕ\nf nil = zero\nf (cons {{n = zero}} x xs) = f xs\nf (cons {{n = suc j}} x xs) = suc (f {{n = suc j}} xs)\nabbrev r : ℕ\nr = f {{A = ℕ}} {{n = suc (suc zero)}} (cons {{n = suc zero}} zero (cons {{n = zero}} zero nil))\n"
    );
    // f [0,0] (n=2): cons{n = suc zero} → suc (f {1} [0]) → cons {n = zero}: f xs = f nil = 0 → 1
    assert_eq!(nf(&src, "r"), "suc zero");
    // an inner split's hypothesis is reachable (the determined index is not generalized there)
    let src = format!(
        "{NAT}{VEC}\nabbrev sum2 : {{n : ℕ}} → Vec ℕ n → ℕ → ℕ\nsum2 nil m = m\nsum2 (cons {{n = k}} x xs) zero = x\nsum2 (cons {{n = k}} x xs) (suc m) = sum2 {{n = suc k}} (cons {{n = k}} x xs) m\nabbrev u : ℕ\nu = sum2 {{n = suc zero}} (cons {{n = zero}} (suc (suc zero)) nil) (suc (suc zero))\n"
    );
    assert_eq!(nf(&src, "u"), "suc (suc zero)");
    // an index that is a FIELD of an enclosing pattern: rule 3 (the field is re-bound with the
    // scrutinee and solved to the constructor's target by the unifier — usable in the body)
    let src = format!(
        "{NAT}{VEC}\ndata Sg (A : Type 0) : Type 0 where\n  sg : (n : ℕ) → Vec A n → Sg A\nabbrev size : {{A : Type 0}} → Sg A → ℕ\nsize (sg n nil) = n\nsize (sg n (cons x xs)) = suc n\nabbrev z : ℕ\nz = size {{A = ℕ}} (sg (suc zero) (cons {{n = zero}} zero nil))\n"
    );
    assert_eq!(nf(&src, "z"), "suc (suc zero)");
}

#[test]
fn rule_two_second_review_round() {
    // a written index pattern variable stays right under a NESTED split of the field its target
    // mentions (the definition is refreshed at the deeper split)
    let src = format!(
        "{NAT}{VEC}\nabbrev idx2 : {{A : Type 0}} {{n : ℕ}} → Vec A n → ℕ\nidx2 {{n = m}} nil = m\nidx2 {{n = m}} (cons {{n = zero}} x xs) = m\nidx2 {{n = m}} (cons {{n = suc j}} x xs) = m\nabbrev i : ℕ\ni = idx2 {{A = ℕ}} {{n = suc zero}} (cons {{n = zero}} zero nil)\n"
    );
    assert_eq!(nf(&src, "i"), "suc zero");
    // a non-refining (named) elim leaves the index variable alone, like its scrutinee: entries
    // typed by it stay usable through an enclosing clause's hypothesis
    let src = format!(
        "{NAT}{VEC}\ndata L : Type 0 where\n  lnil : L\n  lcons : ℕ → L → L\nabbrev f : {{n : ℕ}} → Vec ℕ n → Vec ℕ n → L → ℕ\nf v w lnil = zero\nf {{n}} v w (lcons k ks) = elim w as (λ _ _. ℕ) [ nil ↦ f {{n = n}} v v ks | cons _ _ ↦ zero ]\nabbrev z : ℕ\nz = f {{n = zero}} nil nil (lcons zero lnil)\n"
    );
    assert_eq!(nf(&src, "z"), "zero");
    // a recursive field at a COMPUTED index is fine (only targets need to be constructor forms)
    let src = format!(
        "{NAT}\ninfixl 6 ◌+◌\nabbrev ◌+◌ : ℕ → ℕ → ℕ\nzero + m = m\nsuc k + m = suc (k + m)\ndata T : ℕ → Type 0 where\n  tl : T zero\n  tn : {{k : ℕ}} → T (k + k) → T (suc k)\nabbrev depth : {{n : ℕ}} → T n → ℕ\ndepth tl = zero\ndepth (tn t) = suc (depth t)\nabbrev d : ℕ\nd = depth {{n = suc zero}} (tn {{k = zero}} tl)\n"
    );
    assert_eq!(nf(&src, "d"), "suc zero");
    // a target index through a definition unfolds to its constructor form
    let src = format!(
        "{NAT}\nabbrev one : ℕ\none = suc zero\ndata U : ℕ → Type 0 where\n  u0 : U zero\n  u1 : U one\nabbrev tag : {{n : ℕ}} → U n → ℕ\ntag u0 = zero\ntag u1 = one\nabbrev w : ℕ\nw = tag {{n = suc zero}} u1\n"
    );
    assert_eq!(nf(&src, "w"), "suc zero");
    // `elim e [ ]` on an empty indexed family at a variable index
    let src = format!(
        "{NAT}\ndata E : ℕ → Type 0 where\nabbrev abort : {{n : ℕ}} → E n → ℕ\nabort e = elim e [ ]\n"
    );
    nf(&src, "abort");
    // the clause that is told for a missing case pastes: a determined index is no constructor's form in it
    let src = format!(
        "{NAT}{VEC}\nabbrev g : {{A : Type 0}} {{n : ℕ}} → Vec A n → Bool → ℕ\ng nil b = zero\ng (cons x xs) true = zero\n"
    );
    let (kind, msg) = first_error(&src, "g");
    assert_eq!(kind, "MissingCases", "{msg}");
    let [clause] = &super::told_to_write(&msg)[..] else {
        panic!("{msg}")
    };
    nf(&format!("{src}{clause}zero\n"), "g");
}

#[test]
fn a_determined_index_whose_target_is_a_parameter_split_later() {
    // E2's ea has target index n, a parameter that a deeper split refines:
    // the index `m` follows it there
    let src = format!(
        "{NAT}\ndata E2 (n : ℕ) : ℕ → Type 0 where\n  ea : E2 n n\n  eb : E2 n (suc n)\nabbrev f : (n : ℕ) → (m : ℕ) → E2 n m → ℕ\nf zero m ea = m\nf (suc k) m ea = m\nf n m eb = m\nabbrev v : ℕ\nv = f (suc zero) (suc (suc zero)) eb\nabbrev u : ℕ\nu = f (suc zero) (suc zero) ea\n"
    );
    assert_eq!(nf(&src, "v"), "suc (suc zero)");
    assert_eq!(nf(&src, "u"), "suc zero");
}

#[test]
fn determined_indices_follow_deeper_splits() {
    // an index that a split determines follows every deeper split, so it never names
    // a variable that a later split bound again, refined, or determined.
    // Id's target index is its parameter a; the Bool split after it generalizes A and a (matches §10.1
    // (a)), and b must follow them: clause 2's body b is then a : A as re-bound there.
    let src = format!(
        "{NAT}
abbrev pick : (A : Type 0) → (a : A) → (b : A) → Id {{0}} A a b → Bool → A
pick A a b refl true = a
pick A a b refl false = b

abbrev p : ℕ
p = pick ℕ (suc zero) (suc zero) refl false
"
    );
    assert_eq!(nf(&src, "p"), "suc zero");
    // Ω re-binding with ℕ-typed parameters, and a recursive call past the determined column
    let src = format!(
        "{NAT}
data E2 (n : ℕ) : ℕ → Type 0 where
  ea : E2 n n
  eb : E2 n (suc n)

abbrev f : (n : ℕ) → (m : ℕ) → E2 n m → ℕ → ℕ
f n m ea zero = m
f n m ea (suc j) = f n m ea j
f n m eb c = m

abbrev u : ℕ
u = f (suc zero) (suc zero) ea (suc (suc zero))
"
    );
    assert_eq!(nf(&src, "u"), "suc zero");
    // determination by a LATER rule-2 split (on the Vec, index n): m := n must become zero /
    // suc k with it — observed intensionally through idv's implicit index
    let src = format!(
        "{NAT}{VEC}
data E2 (n : ℕ) : ℕ → Type 0 where
  ea : E2 n n
  eb : E2 n (suc n)

abbrev idv : {{k : ℕ}} → Vec ℕ k → Vec ℕ k
idv v = v

abbrev g : (n : ℕ) → (m : ℕ) → E2 n m → Vec ℕ n → Vec ℕ m
g n m ea nil = idv {{k = m}} nil
g n m ea (cons {{n = k}} x xs) = idv {{k = m}} (cons {{n = k}} x xs)
g n m eb v = elim v as (λ n' v'. Vec ℕ (suc n')) [ nil ↦ cons {{n = zero}} zero nil | cons {{n = k}} x xs ↦ cons {{n = suc k}} x (cons {{n = k}} x xs) ]

abbrev w : Vec ℕ (suc zero)
w = g (suc zero) (suc zero) ea (cons {{n = zero}} (suc (suc zero)) nil)
"
    );
    assert_eq!(nf(&src, "w"), "cons {n = zero} (suc (suc zero)) nil");
    // through an `elim [ … ]` standing for the last argument it is refused: `n` is bound outside that form, where nothing is solved
    let src2 = src
        .replace(
            "g n m ea nil = idv {k = m} nil\ng n m ea (cons {n = k} x xs) = idv {k = m} (cons {n = k} x xs)",
            "g n m ea = elim [ nil ↦ idv {k = m} nil | cons {n = k} x xs ↦ idv {k = m} (cons {n = k} x xs) ]",
        )
        .replace("g n m eb v = elim v as", "g n m eb = λ v. elim v as");
    assert_ne!(src2, src);
    assert_eq!(first_error(&src2, "g").0, "IndexEquationNotSolved");
    // the re-definition's TYPE follows too: F's index is of the parameter type B, which the ℕ
    // split generalizes; b := a must be re-defined at the re-bound B (at the old one the kernel
    // would reject the let, and clause 2's body a : B would not meet the goal)
    let src = format!(
        "{NAT}
data F (A : Type 0) : A → Type 0 where
  mk : (a : A) → F A a

abbrev w : (B : Type 0) → (b : B) → F B b → ℕ → B
w B b (mk a) zero = b
w B b (mk a) (suc k) = a

abbrev x : ℕ
x = w ℕ (suc zero) (mk (suc zero)) (suc zero)
abbrev y : ℕ
y = w ℕ (suc zero) (mk (suc zero)) zero
"
    );
    assert_eq!(nf(&src, "x"), "suc zero");
    assert_eq!(nf(&src, "y"), "suc zero");
    // a determined index typed by ANOTHER determined index: j : Fin n with n determined by the
    // nested split on the field i (column order puts n's re-definition first)
    let src = format!(
        "{NAT}
data Fin : ℕ → Type 0 where
  fz : {{n : ℕ}} → Fin (suc n)
  fs : {{n : ℕ}} → Fin n → Fin (suc n)

data W (n : ℕ) : Fin n → Type 0 where
  w : (i : Fin n) → W n i

abbrev h : (n : ℕ) → (j : Fin n) → W n j → ℕ
h n j (w fz) = zero
h n j (w (fs i)) = suc zero

abbrev a : ℕ
a = h (suc (suc zero)) (fs {{n = suc zero}} (fz {{n = zero}})) (w (fs {{n = suc zero}} (fz {{n = zero}})))
"
    );
    assert_eq!(nf(&src, "a"), "suc zero");
    // two indices, the second's type mentioning a parameter that a nested ℕ split on a field
    // re-binds (depth's A): the List index must be re-defined at List of the re-bound A
    let src = format!(
        "{NAT}
data List (A : Type 0) : Type 0 where
  lnil : List A
  lcons : A → List A → List A

data Sized (A : Type 0) : ℕ → List A → Type 0 where
  snil : Sized A zero lnil
  scons : {{n : ℕ}} → (a : A) → {{l : List A}} → Sized A n l → Sized A (suc n) (lcons a l)

abbrev depth : {{A : Type 0}} → {{n : ℕ}} → {{l : List A}} → Sized A n l → ℕ
depth snil = zero
depth (scons {{n = zero}} a s) = suc zero
depth (scons {{n = suc k}} a s) = suc (suc zero)

abbrev d : ℕ
d = depth {{A = ℕ}} {{n = suc (suc zero)}} {{l = lcons zero (lcons zero lnil)}} (scons {{n = suc zero}} zero {{l = lcons zero lnil}} (scons {{n = zero}} zero {{l = lnil}} snil))
"
    );
    assert_eq!(nf(&src, "d"), "suc (suc zero)");
}

#[test]
fn index_columns_type_later_call_arguments() {
    // (matches §11.8) at a node's index columns the hypothesis is AT the recursive field's
    // instance indices, and every later argument of the call is typed with those in place: here
    // i's type Fin n is read at n := the field's index, so the written {{i = j}} fits
    let src = format!(
        "{NAT}
data Fin : ℕ → Type 0 where
  fz : {{n : ℕ}} → Fin (suc n)
  fs : {{n : ℕ}} → Fin n → Fin (suc n)

data T : (n : ℕ) → Fin n → Type 0 where
  leaf : T (suc zero) (fz {{n = zero}})
  node : {{n : ℕ}} → {{i : Fin n}} → T n i → T (suc n) (fs {{n = n}} i)

abbrev size : {{n : ℕ}} → {{i : Fin n}} → T n i → ℕ
size leaf = zero
size (node {{i = j}} t) = suc (size {{i = j}} t)

abbrev s : ℕ
s = size {{n = suc (suc zero)}} {{i = fs {{n = suc zero}} (fz {{n = zero}})}} (node {{n = suc zero}} {{i = fz {{n = zero}}}} leaf)
"
    );
    assert_eq!(nf(&src, "s"), "suc zero");
    // a hole in such an argument is a reported goal — the hypothesis takes no index, so the call
    // is still it — and not something the kernel is asked about (its goal is Fin n AT the field's
    // index)
    let held = src.replace("suc (size {i = j} t)", "suc (size {i = {! j !}} t)");
    let (status, goals, errors, goal) = antt_terms::with_large_stack(move |_| {
        let c = check_file(&held, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "size").expect("size");
        (
            format!("{:?}", d.status),
            d.goals.len(),
            d.errors.len(),
            d.goals
                .first()
                .and_then(|g| g.goal.as_ref().map(|s| s.glued.clone()))
                .unwrap_or_default(),
        )
    });
    assert_eq!((status.as_str(), goals, errors), ("HasHoles", 1, 0));
    assert_eq!(goal, "Fin n'", "{goal}");
    // a KEPT argument at a column an enclosing split determined (E2's m ≔ n, with n the Vec's
    // index): the hypothesis is at the field's index k there, so `g k k ea xs` is it — and the
    // other kept argument `ea` is typed at those indices; `suc k` at m is not the hypothesis
    let src = format!(
        "{NAT}{VEC}
data E2 (n : ℕ) : ℕ → Type 0 where
  ea : E2 n n
  eb : E2 n (suc n)

abbrev g : (n : ℕ) → (m : ℕ) → E2 n m → Vec ℕ n → ℕ
g n m ea nil = zero
g n m ea (cons {{n = k}} x xs) = suc (g k k ea xs)
g n m eb v = zero

abbrev two : ℕ
two = g (suc (suc zero)) (suc (suc zero)) ea (cons {{n = suc zero}} zero (cons {{n = zero}} zero nil))
"
    );
    assert_eq!(nf(&src, "two"), "suc (suc zero)");
    let (kind, msg) = first_error(&src.replace("g k k ea xs", "g k (suc k) ea xs"), "g");
    assert_eq!(kind, "TypeMismatch", "{msg}");
    // S is indexed by the vector, so `mk`'s field is one with the argument `w`: the pattern is written at `w`, where the call's `xs` is seen
    // to be a part of it
    let src = format!(
        "{NAT}{VEC}
data S (n : ℕ) : Vec ℕ n → Type 0 where
  mk : (v : Vec ℕ n) → S n v

abbrev g : (n : ℕ) → (w : Vec ℕ n) → S n w → ℕ
g n nil (mk nil) = zero
g n (cons {{n = k}} x xs) (mk (cons y ys)) = suc (g k xs (mk xs))

abbrev v2 : Vec ℕ (suc (suc zero))
v2 = cons {{n = suc zero}} zero (cons {{n = zero}} zero nil)
abbrev a : ℕ
a = g (suc (suc zero)) v2 (mk v2)
"
    );
    assert_eq!(nf(&src, "a"), "suc (suc zero)");
    // with the pattern at `mk`'s field alone the split is still of `w`, whose own pattern is then a bare name: no descent is seen
    let at_the_field = src
        .replace("g n nil (mk nil) = zero", "g n w (mk nil) = zero")
        .replace(
            "g n (cons {n = k} x xs) (mk (cons y ys)) =",
            "g n w (mk (cons {n = k} x xs)) =",
        );
    assert_ne!(at_the_field, src);
    assert_eq!(first_error(&at_the_field, "g").0, "NotStructural");
}

#[test]
fn index_equations_are_solved() {
    // matches §7.4 rule 3 with its unifier: vtail / vhead in their natural form — the nil case is
    // refuted (zero against suc: conflict through ℕ.no_confusion), the cons case solved
    // (injectivity at suc, then the index and the scrutinee solved by J') — and they compute
    let src = format!(
        "{NAT}{VEC}
abbrev vtail : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → Vec A n
vtail (cons x xs) = xs

abbrev vhead : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → A
vhead (cons x xs) = x

abbrev t : Vec ℕ (suc zero)
t = vtail {{A = ℕ}} {{n = suc zero}} (cons {{n = suc zero}} zero (cons {{n = zero}} (suc zero) nil))
abbrev h : ℕ
h = vhead {{A = ℕ}} {{n = zero}} t
"
    );
    assert_eq!(nf(&src, "t"), "cons {n = zero} (suc zero) nil");
    assert_eq!(nf(&src, "h"), "suc zero");
    // the solved index is usable in the body: {n} IS the field m there
    let src2 = src.replace("vhead (cons x xs) = x", "vhead {n} (cons {n = m} x xs) = x");
    assert_eq!(nf(&src2, "h"), "suc zero");
    // a clause written for the refuted case is refused
    let (kind, msg) = first_error(
        &src.replace(
            "vtail (cons x xs) = xs",
            "vtail nil = nil\nvtail (cons x xs) = xs",
        ),
        "vtail",
    );
    assert_eq!(kind, "UnreachableClause", "{msg}");
    assert!(msg.contains("can never apply"), "{msg}");
    // two indices: lz's case refuted (suc m against zero), ls's solved (m ≔ m', n ≔ suc n')
    let src = format!(
        "{NAT}
data LE : ℕ → ℕ → Type 0 where
  lz : {{n : ℕ}} → LE zero n
  ls : {{m n : ℕ}} → LE m n → LE (suc m) (suc n)

abbrev g : (m n : ℕ) → LE (suc m) n → ℕ
g m n (ls p) = m

abbrev w : ℕ
w = g zero (suc zero) (ls {{m = zero}} {{n = zero}} (lz {{n = zero}}))
"
    );
    assert_eq!(nf(&src, "w"), "zero");
    // a structural call through a rule-3 match: the hypothesis takes Ω — its index part (here
    // the written n := m and the field) — and then the equations, discharged by refl since the
    // call is at the field's own indices …
    let src = format!(
        "{NAT}
data D : ℕ → Type 0 where
  d0 : D (suc zero)
  ds : {{m : ℕ}} → D (suc m) → D (suc (suc m))

abbrev depth : (n : ℕ) → D (suc n) → ℕ
depth n d0 = zero
depth n (ds {{m}} x) = suc (depth m x)
abbrev two : ℕ
two = depth (suc zero) (ds {{m = zero}} d0)
"
    );
    assert_eq!(nf(&src, "two"), "suc zero");
    // … not at them, the equations do not hold by refl and the call is refused
    let (kind, msg) = first_error(
        &src.replace("= suc (depth m x)", "= suc (depth n x)"),
        "depth",
    );
    assert!(
        kind == "NotStructural" || kind == "TypeMismatch" || kind.starts_with("KernelRejected"),
        "{kind}: {msg}"
    );
    // from inside a tail elim (the equations come right after the node's own Ω, before the
    // arguments the elim chain introduces); an indexed wrapper (a kept implicit column stated
    // at the read-off member); a member standing in ANOTHER column's pattern; a member that
    // unification defined, read through its definition
    let src = format!(
        "{NAT}{VEC}
data D : ℕ → Type 0 where
  d0 : D (suc zero)
  ds : {{m : ℕ}} → D (suc m) → D (suc (suc m))
abbrev f3 : (n : ℕ) → D (suc n) → ℕ → ℕ
f3 n d0 = elim [ zero ↦ zero | suc k ↦ k ]
f3 n (ds {{m}} x) = elim [ zero ↦ zero | suc k ↦ suc (f3 m x k) ]
data BV : ℕ → Type 0 where
  bv : {{k : ℕ}} → Vec ℕ k → BV k
abbrev lenbv : {{n : ℕ}} → BV n → ℕ
lenbv (bv {{k}} nil) = zero
lenbv (bv {{k}} (cons {{n = m}} x xs)) = suc (lenbv {{n = m}} (bv {{k = m}} xs))
data IW : ℕ → Type 0 where
  iw : (k : ℕ) → IW k
abbrev giw : {{n : ℕ}} → IW n → Vec ℕ n → ℕ
giw (iw k) nil = zero
giw (iw k) (cons {{n = m}} x xs) = suc (giw {{n = m}} (iw m) xs)
data W : Type 0 where
  wrap : ℕ → W
abbrev unw : W → ℕ
unw (wrap k) = k
data E : ℕ → Type 0 where
  ez : {{n : ℕ}} → E n
  es : {{n : ℕ}} → E n → E n
abbrev ge : {{n : ℕ}} → E n → ℕ
ge ez = zero
ge (es x) = suc (ge x)
abbrev gw : (w : W) → E (unw w) → ℕ
gw w e = ge e
abbrev t43 : ℕ
t43 = f3 (suc zero) (ds {{m = zero}} d0) (suc (suc zero))
abbrev tbv : ℕ
tbv = lenbv {{n = suc (suc zero)}} (bv {{k = suc (suc zero)}} (cons {{n = suc zero}} zero (cons {{n = zero}} zero nil)))
abbrev tiw : ℕ
tiw = giw {{n = suc zero}} (iw (suc zero)) (cons {{n = zero}} zero nil)
abbrev tgw : ℕ
tgw = gw (wrap zero) (es {{n = zero}} (es {{n = zero}} (ez {{n = zero}})))
"
    );
    assert_eq!(nf(&src, "t43"), "suc zero");
    assert_eq!(nf(&src, "tbv"), "suc (suc zero)");
    assert_eq!(nf(&src, "tiw"), "suc zero");
    assert_eq!(nf(&src, "tgw"), "suc (suc zero)");
    // a nested one: the index part (bv's n and the vector) is read off the call's argument
    let src = format!(
        "{NAT}{VEC}
data BoxV : Type 0 where
  bv : {{n : ℕ}} → Vec ℕ n → BoxV
abbrev lenb : BoxV → ℕ
lenb (bv nil) = zero
lenb (bv (cons {{n = m}} x xs)) = suc (lenb (bv {{n = m}} xs))
abbrev l2 : ℕ
l2 = lenb (bv {{n = suc (suc zero)}} (cons {{n = suc zero}} zero (cons {{n = zero}} zero nil)))
"
    );
    assert_eq!(nf(&src, "l2"), "suc (suc zero)");
    // below a match whose equations were all solved, everything is as under rules 1 and 2: a
    // structural call through a deeper node, a later implicit argument inserted, a tail elim
    let src = format!(
        "{NAT}data Bool : Type 0 where
  true false : Bool

data T1 : ℕ → Type 0 where
  mk : Bool → T1 (suc zero)

abbrev f : T1 (suc zero) → ℕ → ℕ
f (mk b) zero = zero
f (mk b) (suc m) = suc (f (mk b) m)
abbrev g : T1 (suc zero) → Bool → ℕ
g (mk b) = elim [ true ↦ zero | false ↦ suc zero ]
abbrev three : ℕ
three = f (mk true) (suc (suc (suc zero)))
abbrev v : ℕ
v = g (mk true) false
"
    );
    assert_eq!(nf(&src, "three"), "suc (suc (suc zero))");
    assert_eq!(nf(&src, "v"), "suc zero");
}

#[test]
fn conflict_and_injectivity_corner_cases() {
    // the universe padding R⁺ = Unit → R: an index type one universe above the goal's
    let src = format!(
        "{NAT}
data U : Type 1 where
  u0 u1 : U
data P : U → Type 1 where
  p0 : P u0
  p1 : P u1
abbrev g : P u1 → ℕ
g p1 = suc zero
abbrev n1 : ℕ
n1 = g p1
"
    );
    assert_eq!(nf(&src, "n1"), "suc zero");
    // zipWith: the second vector is matched at the index the first match determined (rule 3
    // below rule 2), the recursive call goes through the rule-2 node above
    let src = format!(
        "{NAT}{VEC}
abbrev zipWith : {{A B C : Type 0}} {{n : ℕ}} → (A → B → C) → Vec A n → Vec B n → Vec C n
zipWith f nil nil = nil
zipWith {{A}} {{B}} {{C}} f (cons {{n = m}} x xs) (cons {{n = m'}} y ys) = cons {{n = m}} (f x y) (zipWith {{A = A}} {{B = B}} {{C = C}} {{n = m}} f xs ys)
abbrev hd2 : ℕ
hd2 = elim (zipWith {{A = ℕ}} {{B = ℕ}} {{C = ℕ}} {{n = suc zero}} (λ a b. suc a) (cons {{n = zero}} (suc zero) nil) (cons {{n = zero}} zero nil)) as (λ _ _. ℕ) [ nil ↦ zero | cons h _ ↦ h ]
"
    );
    assert_eq!(nf(&src, "hd2"), "suc (suc zero)");
    // an equation that solves an OUTER implicit (k ≔ zero), and a lemma ABOUT a Vec A (suc n)
    // (the scrutinee equation refines the goal)
    let src = format!(
        "{NAT}{VEC}
infix 4 ◌≤◌
data ◌≤◌ : ℕ → ℕ → Type 0 where
  z≤ : {{n : ℕ}} → zero ≤ n
  s≤ : {{m n : ℕ}} → m ≤ n → suc m ≤ suc n
abbrev inv : {{k j : ℕ}} → k ≤ suc j → ℕ
inv {{k}} z≤ = k
inv (s≤ p) = suc zero
abbrev i0 : ℕ
i0 = inv {{k = zero}} {{j = suc zero}} (z≤ {{n = suc (suc zero)}})

data IsCons (A : Type 0) : (n : ℕ) → Vec A n → Type 0 where
  isCons : {{n : ℕ}} → (x : A) → (xs : Vec A n) → IsCons A (suc n) (cons {{n = n}} x xs)
abbrev lemma : {{A : Type 0}} {{n : ℕ}} → (v : Vec A (suc n)) → IsCons A (suc n) v
lemma (cons {{n = m}} x xs) = isCons {{n = m}} x xs
"
    );
    assert_eq!(nf(&src, "i0"), "zero");
}

#[test]
fn solutions_compose_across_steps() {
    // m ≔ a by the first equation, then a ≔ zero by the second: the body's `m` must be
    // zero, not the stale `a`
    let src = format!(
        "{NAT}
data Eq (A : Type 0) : A → A → Type 0 where
  rfl : (a : A) → Eq A a a
abbrev idp : (n : ℕ) → Id {{0}} ℕ n n
idp n = refl
abbrev f : (m : ℕ) → Eq ℕ m zero → Id {{0}} ℕ m m
f m (rfl a) = idp m
abbrev g : (m : ℕ) → Eq ℕ m zero → Id {{0}} ℕ m m
g m (rfl a) = idp a
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    assert!(c.accepted(), "{:?}", c.decls);
    // … and across an injectivity step in between (m ≔ a, then suc a against suc (suc zero):
    // injectivity, then a ≔ suc zero)
    let src = format!(
        "{NAT}
data D2 : ℕ → ℕ → Type 0 where
  mk : (a : ℕ) → D2 a (suc a)
abbrev f : (m : ℕ) → D2 m (suc (suc zero)) → Id {{0}} ℕ m (suc zero)
f m (mk a) = refl
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    assert!(c.accepted(), "{:?}", c.decls);
    // not a cycle: the flexible k'' occurs in an EARLIER index of the scrutinee's type,
    // so the folded transport of the later component mentions it — the occurs check reads the
    // unfolded term
    let src = format!(
        "{NAT}infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
zero + m = m
suc k + m = suc (k + m)
data T2 : ℕ → ℕ → Type 0 where
  c : (a b : ℕ) → T2 a b
abbrev f : (k : ℕ) → T2 (suc k) k → ℕ
f k (c a b) = a + b
abbrev x : ℕ
x = f (suc zero) (c (suc (suc zero)) (suc zero))
"
    );
    assert_eq!(nf(&src, "x"), "suc (suc (suc zero))");
    // an aliased index type (a definition unfolding to the data type) on both paths
    let src = format!(
        "{NAT}
abbrev Nat : Type 0
Nat = ℕ
data VV : Nat → Type 0 where
  vn : VV zero
  vc : (k : Nat) → VV (suc k)
abbrev p : VV (suc zero) → Nat
p (vc k) = k
abbrev one : ℕ
one = suc (p (vc zero))
"
    );
    assert_eq!(nf(&src, "one"), "suc zero");
}

#[test]
fn splits_below_a_solved_match() {
    // what a match solved leaves the context, and a deeper split does not generalize it again: a nested
    // pattern on the vector's tail, a later Bool argument, a second vector, a Bool inside, the
    // diagonal constructor, two arguments at the same solved index, a named determined index
    let src = format!(
        "{NAT}{VEC}data Bool : Type 0 where
  true false : Bool

abbrev vsecond : {{A : Type 0}} {{n : ℕ}} → Vec A (suc (suc n)) → A
vsecond (cons x (cons y ys)) = y

abbrev vht : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → Bool → A
vht (cons x xs) true = x
vht (cons x xs) false = x

abbrev vlast2 : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → A
vlast2 (cons x nil) = x
vlast2 (cons x (cons y ys)) = y

abbrev fb : {{n : ℕ}} → Vec Bool (suc n) → ℕ
fb (cons true xs) = zero
fb (cons false xs) = suc zero

abbrev heads : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → Vec A (suc n) → A
heads (cons x xs) (cons y ys) = x

data Diag : ℕ → ℕ → Type 0 where
  dd : {{k : ℕ}} → Diag k k
abbrev fd : (a : ℕ) → Diag a zero → Vec ℕ a
fd a dd = nil
abbrev gd : (a : ℕ) → Diag a zero → ℕ
gd a dd = a

data T : ℕ → Type 0 where
  t1 : {{m : ℕ}} → T (suc m)
abbrev ft : {{n : ℕ}} → T (suc n) → T (suc n) → ℕ
ft t1 t1 = zero

abbrev zipK : {{A B C : Type 0}} {{n : ℕ}} → (A → B → C) → Vec A n → Vec B n → Vec C n
zipK f nil nil = nil
zipK {{A}} {{B}} {{C}} {{n = k}} f (cons {{n = m}} x xs) (cons {{n = m'}} y ys) = cons {{n = m}} (f x y) (zipK {{A = A}} {{B = B}} {{C = C}} {{n = m}} f xs ys)

abbrev s : ℕ
s = vsecond {{A = ℕ}} {{n = zero}} (cons {{n = suc zero}} zero (cons {{n = zero}} (suc zero) nil))
abbrev t7 : ℕ
t7 = vht {{A = ℕ}} {{n = zero}} (cons {{n = zero}} (suc zero) nil) false
abbrev l2 : ℕ
l2 = vlast2 {{A = ℕ}} {{n = suc zero}} (cons {{n = suc zero}} zero (cons {{n = zero}} (suc (suc zero)) nil))
abbrev g0 : ℕ
g0 = gd zero (dd {{k = zero}})
"
    );
    assert_eq!(nf(&src, "s"), "suc zero");
    assert_eq!(nf(&src, "t7"), "suc zero");
    assert_eq!(nf(&src, "l2"), "suc (suc zero)");
    assert_eq!(nf(&src, "g0"), "zero");
    // a field solved to a NON-form (i ≔ suc m) under a deeper split that
    // determines what the solution mentions (m ≔ zero): the solution follows
    let src = format!(
        "{NAT}infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
zero + m = m
suc k + m = suc (k + m)
data W : ℕ → Type 0 where
  w : {{i : ℕ}} → W i
data D : ℕ → Type 0 where
  dz : D zero
  ds : {{p : ℕ}} → D (suc p)
abbrev g : (m : ℕ) → W (suc m) → D m → ℕ
g m (w {{i = i}}) dz = i
g m (w {{i = i}}) (ds {{p = p}}) = i + p
abbrev g1 : ℕ
g1 = g zero (w {{i = suc zero}}) dz
"
    );
    assert_eq!(nf(&src, "g1"), "suc zero");
}

#[test]
fn an_argument_that_no_constructor_fits_is_dismissed_by_an_absurd_clause() {
    // matches §4.8: `lookup nil i` has i : Fin zero, which no constructor of Fin builds. antt does not search a case's
    // arguments for one of an empty type, so the text says so, by an absurd clause
    let src = format!(
        "{NAT}{VEC}
data Fin : ℕ → Type 0 where
  fz : {{n : ℕ}} → Fin (suc n)
  fs : {{n : ℕ}} → Fin n → Fin (suc n)
abbrev lookup : {{A : Type 0}} {{n : ℕ}} → Vec A n → Fin n → A
lookup nil i = elim i [ ]
lookup (cons x xs) fz = x
lookup {{A}} (cons {{n = m}} x xs) (fs {{n = m'}} i) = lookup {{A = A}} {{n = m}} xs i
abbrev v : Vec ℕ (suc (suc zero))
v = cons {{n = suc zero}} (suc zero) (cons {{n = zero}} (suc (suc zero)) nil)
abbrev l1 : ℕ
l1 = lookup {{A = ℕ}} {{n = suc (suc zero)}} v (fs {{n = suc zero}} (fz {{n = zero}}))
abbrev l0 : ℕ
l0 = lookup {{A = ℕ}} {{n = suc (suc zero)}} v (fz {{n = suc zero}})
"
    );
    assert_eq!(nf(&src, "l1"), "suc (suc zero)");
    assert_eq!(nf(&src, "l0"), "suc zero");
    // with the Fin first no such clause is wanted (the vector's split is then below a solved match)
    let src2 = src
        .replace("lookup nil i = elim i [ ]\n", "")
        .replace(
            "abbrev lookup : {A : Type 0} {n : ℕ} → Vec A n → Fin n → A",
            "abbrev lookup : {A : Type 0} {n : ℕ} → Fin n → Vec A n → A",
        )
        .replace("lookup (cons x xs) fz = x", "lookup fz (cons x xs) = x")
        .replace(
            "lookup {A} (cons {n = m} x xs) (fs {n = m'} i) = lookup {A = A} {n = m} xs i",
            "lookup {A} (fs {n = m'} i) (cons {n = m} x xs) = lookup {A = A} {n = m} i xs",
        )
        .replace(
            "v (fs {n = suc zero} (fz {n = zero}))",
            "(fs {n = suc zero} (fz {n = zero})) v",
        )
        .replace("v (fz {n = suc zero})", "(fz {n = suc zero}) v");
    assert_eq!(nf(&src2, "l1"), "suc (suc zero)");
    // a genuinely missing case at an inhabited index is still asked for
    let (kind, msg) = first_error(
        &src.replace(
            "lookup (cons x xs) fz = x
",
            "",
        ),
        "lookup",
    );
    assert_eq!(kind, "MissingCases", "{msg}");
}

#[test]
fn inaccessible_patterns() {
    // a constructor pattern written where a match above determined (rule 2) or solved (rule 3)
    // the variable is checked against that shape instead of split on: the same constructor's
    // sub-patterns constrain the shape's variables (`suc k` at n ≔ suc m binds k to m), a
    // different one means the clause does not apply there, a solved field (`{n = zero}`) too
    let src = format!(
        "{NAT}{VEC}
abbrev f : (n : ℕ) → Vec ℕ n → ℕ
f n nil = n
f (suc k) (cons x xs) = k

abbrev g : {{n : ℕ}} → Vec Bool (suc n) → ℕ
g {{n}} (cons true xs) = n
g {{n = suc k}} (cons false xs) = k
g {{n = zero}} (cons false xs) = zero

abbrev h : {{A : Type 0}} → Vec A (suc zero) → A
h (cons {{n = zero}} x xs) = x

abbrev t1 : ℕ
t1 = f (suc (suc zero)) (cons {{n = suc zero}} zero (cons {{n = zero}} zero nil))
abbrev t2 : ℕ
t2 = g {{n = suc zero}} (cons {{n = suc zero}} false (cons {{n = zero}} true nil))
abbrev t3 : ℕ
t3 = h {{A = ℕ}} (cons {{n = zero}} (suc zero) nil)
"
    );
    assert_eq!(nf(&src, "t1"), "suc zero");
    assert_eq!(nf(&src, "t2"), "zero");
    assert_eq!(nf(&src, "t3"), "suc zero");
    // the determined position's shape keeps up with a split of what it mentions (m
    // split first here); a name bound through it to a value another pattern of the clause then
    // matches DENOTES that constructor form (a let-definition at the leaf: `j` is
    // `suc i`); two constructor patterns landing on one variable are refused cleanly; `_` at a
    // compound determined term is fine; an under-applied constructor there is an arity error
    let src2 = format!(
        "{NAT}{VEC}data T2 : ℕ → Type 0 where
  t2 : T2 (suc (suc zero))
abbrev fb : (n : ℕ) → Vec ℕ n → ℕ
fb n nil = zero
fb (suc (suc j)) (cons {{n = suc i}} x xs) = j
fb n (cons {{n = zero}} x xs) = zero
abbrev fanon : {{n : ℕ}} → T2 n → Bool → ℕ
fanon {{n = suc _}} t2 true = zero
fanon t2 false = zero
abbrev x2 : ℕ
x2 = fb (suc (suc zero)) (cons {{n = suc zero}} zero (cons {{n = zero}} zero nil))
"
    );
    assert_eq!(nf(&src2, "x2"), "zero");
    let src3 = format!(
        "{NAT}{VEC}
abbrev fa : (n : ℕ) → Vec ℕ n → ℕ
fa n nil = zero
fa (suc j) (cons {{n = zero}} x xs) = j
fa (suc j) (cons {{n = suc i}} x xs) = j
abbrev x3 : ℕ
x3 = fa (suc (suc zero)) (cons {{n = suc zero}} zero (cons {{n = zero}} zero nil))
"
    );
    // j ≔ suc i with i = zero
    assert_eq!(nf(&src3, "x3"), "suc zero");
    let (kind, msg) = first_error(
        &format!(
            "{NAT}{VEC}
abbrev fe : {{n : ℕ}} → Vec ℕ n → Bool → ℕ
fe nil b = zero
fe {{n = suc}} (cons x xs) true = x
fe (cons x xs) false = x
"
        ),
        "fe",
    );
    assert_eq!(kind, "ConstructorArity", "{msg}");
    // a constructor the position can never be: the clause never applies, and is unreachable
    let (kind, msg) = first_error(
        &src.replace(
            "h (cons {n = zero} x xs) = x",
            "h (cons {n = zero} x xs) = x
h (cons {n = suc j} x xs) = x",
        ),
        "h",
    );
    assert_eq!(kind, "UnreachableClause", "{msg}");
    // a variable cannot name a compound determined term
    let (kind, msg) = first_error(
        &format!(
            "{NAT}{VEC}
abbrev k2 : (n : ℕ) → Vec ℕ (suc n) → ℕ
k2 (suc j) (cons {{n = suc i}} x (cons y ys)) = i
"
        ),
        "k2",
    );
    assert!(
        kind == "NotYetSupported" || kind == "MissingCases",
        "{kind}: {msg}"
    );
}

/// matches §7's residue simplification also computes the projections of
/// §6.7's tail helpers at `refl`: after an inversion through a constructor whose dependent
/// fields have two or more fields after them, the hole's goal and context name the fields, not
/// `(A.tail_amk_0 … refl).i`. (`out m` is stuck on the variable `m`, so `k`'s type depends on it. Fields typed
/// `F n` and `F m` with `abbrev F x = ℕ` only mention the field before, and get no helper.)
#[test]
fn inversion_through_a_tail_helper_leaves_no_residue() {
    let src = format!(
        "{NAT}data El (a : ℕ) : Type 0 where
  el : El a

abbrev out : {{a : ℕ}} → El a → ℕ
out el = zero

data A : Type 0 where
  amk : (n : ℕ) → (m : El n) → (k : El (out m)) → ℕ → A

data Q : A → Type 0 where
  q : (n : ℕ) → (m : El n) → (k : El (out m)) → (j : ℕ) → Q (amk n m k j)

abbrev un : (n : ℕ) → (m : El n) → (k : El (out m)) → (j : ℕ) → Q (amk n m k j) → El (out m)
un n m k j (q n' m' k' j') = {{! k' !}}
"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        for h in ["A.tail_amk_0", "A.tail_amk_1"] {
            assert!(c.ty(h).is_some(), "{h} not derived");
        }
        let d = c.decls.iter().find(|d| d.name == "un").expect("un");
        assert!(d.errors.is_empty(), "{:?}", d.errors);
        assert_eq!(d.goals.len(), 1, "{:?}", d.goals);
        let (ctx, goal) = (d.goals[0].context_text(), d.goals[0].goal_text());
        assert!(
            !ctx.contains("tail_amk") && !goal.contains("tail_amk"),
            "a tail helper's projection at refl was left in the hole report:\n{ctx}\n⊢ {goal}"
        );
        assert!(!ctx.contains("Prim.tr"), "{ctx}");
    });
}

#[test]
fn a_clause_under_an_index_equation_that_is_not_solved_is_refused() {
    // an equation nothing simplifies (a stuck `n + zero` against zero: neither side a variable the case may
    // instantiate, no K): the clause cannot be stated as an equation over its pattern variables (matches §12), whether or
    // not its body is written to take the equations; nor can a case of an `elim` expression be checked there; what to write
    // is the match at a variable index, in a helper that takes the equation (fixtures/…/StuckIndexEquation.antt and its twins)
    let pre = format!(
        "{NAT}infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
zero + m = m
suc k + m = suc (k + m)

data IsZ : ℕ → Type 0 where
  isz : IsZ zero

"
    );
    for body in ["suc n", "λ e₁ e₂. suc n"] {
        let src = format!("{pre}abbrev k : (n : ℕ) → IsZ (n + zero) → ℕ\nk n isz = {body}\n");
        let (kind, msg) = first_error(&src, "k");
        assert_eq!(kind, "IndexEquationNotSolved", "{msg}");
        assert!(
            msg.starts_with("cannot solve the index equation `0` = `n + 0`"),
            "{msg}"
        );
    }
    let src = format!(
        "{pre}abbrev k : (n : ℕ) → IsZ (n + zero) → ℕ\nk n z = elim z [ isz ↦ λ e₁ e₂. suc n ]\n"
    );
    let (kind, msg) = first_error(&src, "k");
    assert_eq!(kind, "IndexEquationNotSolved", "{msg}");
    assert!(
        msg.contains("all that is in scope at an `elim` expression is bound outside the match"),
        "{msg}"
    );
    let src = format!(
        "{pre}abbrev at : (n j : ℕ) → IsZ j → Id ℕ j (n + zero) → ℕ\nat n j isz e = suc n\nabbrev k : (n : ℕ) → IsZ (n + zero) → ℕ\nk n z = at n (n + zero) z refl\n\nabbrev k1 : ℕ\nk1 = k zero isz\n"
    );
    assert_eq!(nf(&src, "k1"), "suc zero");
    // an `elim [ … ]` that stands for the function's next argument: refused alike
    let src = format!(
        "{pre}abbrev k : (n : ℕ) → IsZ (n + zero) → ℕ\nk n = elim [ isz ↦ λ e₁ e₂. suc n ]\n"
    );
    let (kind, msg) = first_error(&src, "k");
    assert_eq!(kind, "IndexEquationNotSolved", "{msg}");
    assert!(
        msg.contains("all that is in scope at an `elim` expression is bound outside the match"),
        "{msg}"
    );
    // the other stuck shape: a higher inductive (or indexed) index type has no NoConfusion. A variable against a
    // term containing it under the type's own constructors — `C n n` against `cc : C m (suc m)` — is not stuck but
    // impossible (matches §7.8's cycle step): `g` below takes NO clause for it, and a clause written there is unreachable.
    let src = format!(
        "{NAT}
data S¹ : Type 0 where
  base : S¹
  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]
data P : S¹ → Type 0 where
  pb : P base
abbrev f : P base → ℕ
f pb = zero

data C : ℕ → ℕ → Type 0 where
  cc : {{m : ℕ}} → C m (suc m)
abbrev g : (n : ℕ) → C n n → ℕ
g n c = elim c [ ]
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let said = refusal_at_an_index_equation(&c, "f");
    assert!(said.contains("a type with path constructors"), "{said}");
    let g = c.decls.iter().find(|d| d.name == "g").expect("g");
    assert!(g.errors.is_empty(), "{:?}", g.errors);
    let (kind, msg) = first_error(
        &format!(
            "{NAT}
data C : ℕ → ℕ → Type 0 where
  cc : {{m : ℕ}} → C m (suc m)
abbrev g : (n : ℕ) → C n n → ℕ
g n cc = n
"
        ),
        "g",
    );
    assert_eq!(kind, "UnreachableClause", "{msg}");
    assert!(
        msg.contains("is ruled out by the index equation `suc n` = `n`"),
        "{msg}"
    );
}

#[test]
fn an_implicit_that_a_recursive_call_leaves_open_is_told_by_the_functions_name() {
    // the recursive call leaves `{Q}` out, and nothing in it determines it (were it `{P}`, the first argument's check would wait
    // for `xs`, which decides that: spec §4.5)
    let src = format!(
        "{NAT}data L (P : Type 0) : Type 0 where\n  nil : L P\n  cons : P → L P → L P\nabbrev f : {{Q P : Type 0}} → L Q → L P → ℕ\nf x nil = zero\nf x (cons a xs) = f (elim zero [ zero ↦ nil | suc k ↦ nil ]) xs\n"
    );
    assert_eq!(left_open(&src, "f"), ["f {Q = ▢}"]);
}

#[test]
fn a_where_bound_functions_error_is_reported_while_a_hole_stands_in_an_earlier_case() {
    // The compiler takes the hole of `f base` as a constant at a LEVEL of its own context while it works beneath it. The block of the
    // second clause is elaborated in another context, where that level is `x0`: read as the hole there, `go`'s type error passed.
    let src = "\
data S¹ : Type 0 where
  base : S¹
  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]
data Bool : Type 0 where
  true false : Bool
data Eq (x : Bool) : Bool → Type 0 where
  rfl : Eq x x
abbrev f : S¹ → S¹
f base = {! !}
f (loop i) = loop i
  where
    go : (x0 y : Bool) → Eq x0 y
    go x0 y = rfl
";
    let c = check_file(src, antt_terms::StackBudget::UNLIMITED);
    let d = c.decls.iter().find(|d| d.name == "f").expect("f");
    let e = d.errors.first().expect("refused");
    assert_eq!(e.kind.name(), "TypeMismatch", "{}", e.message.finding());
}

#[test]
fn a_where_bound_functions_body_is_determined_where_it_stands() {
    // the blank in `go` is settled by nothing in the block: only by the use in the clause's right-hand side, which is read afterward
    let src = format!(
        "{NAT}data P : Type 0 where\n  mk : ℕ → ℕ → P\n\ndata Eq (x : P) : P → Type 0 where\n  rfl : Eq x x\n\nabbrev f : ℕ → ℕ → ℕ\nf zero b = b\nf (suc a) b = let e : Eq go (mk a b) = rfl in a\n  where\n    go : P\n    go = mk _ b\n"
    );
    let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let d = c.decls.iter().find(|d| d.name == "f").expect("f");
    let e = d.errors.first().expect("refused");
    assert_eq!(e.kind.name(), "CannotInfer", "{}", e.message.finding());
    assert!(
        e.message.finding().contains(
            "is not determined by the `where` block itself. `go` is made a definition of its own"
        ),
        "{}",
        e.message.finding()
    );
}

#[test]
fn index_equations_for_elim_expressions() {
    // an `elim` EXPRESSION on a scrutinee whose indices are not distinct variables is a rule-3
    // node like a clause split (matches §7.4, §6.5 ¶"A user-written elim"): it re-binds the
    // scrutinee alone, the constructor's fields are solved toward the context, impossible cases
    // are dismissed by conflict — on a named variable, as a genuine `elim [ … ]` chain (where a
    // recursive call still goes through the chain's rule-2 node above and `elim [ ]` at `Fin
    // zero` needs no case), and on a compound scrutinee (let-bound; the goal cannot mention it)
    let fin = "data Fin : ℕ → Type 0 where\n  fz : {n : ℕ} → Fin (suc n)\n  fs : {n : ℕ} → Fin n → Fin (suc n)\n";
    let v3 = "abbrev v3 : Vec ℕ (suc (suc (suc zero)))\nv3 = cons {n = suc (suc zero)} (suc zero) (cons {n = suc zero} (suc (suc zero)) (cons {n = zero} (suc (suc (suc zero))) nil))\n";
    let src = format!(
        "{NAT}{VEC}{fin}{v3}
abbrev isNil : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → Bool
isNil v = elim v [ cons _ _ ↦ false ]

abbrev vtail : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → Vec A n
vtail v = elim v [ cons x xs ↦ xs ]

abbrev vhead : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → A
vhead = elim [ cons x xs ↦ x ]

abbrev third : ℕ
third = vhead {{A = ℕ}} {{n = zero}} (vtail {{A = ℕ}} {{n = suc zero}} (vtail {{A = ℕ}} {{n = suc (suc zero)}} v3))

abbrev lookup : {{A : Type 0}} {{n : ℕ}} → Vec A n → Fin n → A
lookup = elim [ nil ↦ elim [ ] | cons x (xs → h) ↦ elim [ fz ↦ x | fs i ↦ h i ] ]

abbrev picked : ℕ
picked = lookup {{A = ℕ}} {{n = suc (suc (suc zero))}} v3 (fs {{n = suc (suc zero)}} (fs {{n = suc zero}} (fz {{n = zero}})))

abbrev rep : {{A : Type 0}} → (n : ℕ) → A → Vec A n
rep zero a = nil
rep {{A}} (suc n) a = cons {{n = n}} a (rep {{A = A}} n a)

infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
zero + m = m
suc k + m = suc (k + m)

abbrev hd2 : ℕ → ℕ
hd2 a = elim (rep {{A = ℕ}} (suc (suc zero)) a) [ cons x xs ↦ x + a ]

abbrev six : ℕ
six = hd2 (suc (suc (suc zero)))

abbrev b : Bool
b = isNil {{A = ℕ}} {{n = suc (suc zero)}} v3
"
    );
    assert_eq!(nf(&src, "third"), "suc (suc (suc zero))");
    assert_eq!(nf(&src, "picked"), "suc (suc (suc zero))");
    assert_eq!(nf(&src, "six"), "suc (suc (suc (suc (suc (suc zero)))))");
    assert_eq!(nf(&src, "b"), "false");
    // the scrutinee equation refines a goal that mentions the (named) scrutinee; a nested pattern
    // below the rule-3 root is again a rule-3 split (its index is the solved `suc n`)
    let src = format!(
        "{NAT}{VEC}{v3}
data W : (n : ℕ) → Vec ℕ n → Type 0 where
  w : {{m : ℕ}} → (x : ℕ) → (xs : Vec ℕ m) → W (suc m) (cons {{n = m}} x xs)

abbrev toW : {{n : ℕ}} → (v : Vec ℕ (suc n)) → W (suc n) v
toW = elim [ cons {{n = m}} x xs ↦ w {{m = m}} x xs ]

abbrev second : {{A : Type 0}} {{n : ℕ}} → Vec A (suc (suc n)) → A
second v = elim v [ cons x (cons y ys) ↦ y ]

abbrev two : ℕ
two = second {{A = ℕ}} {{n = suc zero}} v3
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    assert!(c.accepted(), "{:?}", c.decls);
    assert_eq!(nf(&src, "two"), "suc (suc zero)");
    // a case written for a constructor the equations refute is an impossible case, as in a clause
    let src = format!(
        "{NAT}{VEC}\nabbrev isNil : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → Bool\nisNil v = elim v [ nil ↦ true | cons _ _ ↦ false ]\n"
    );
    let (kind, msg) = first_error(&src, "isNil");
    assert_eq!(kind, "UnreachableClause", "{msg}");
    assert!(msg.contains("can never apply"), "{msg}");
    // and a missing case lists only the constructors the equations leave possible
    let src = format!(
        "{NAT}{VEC}\nabbrev bad : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → Bool\nbad v = elim v [ ]\n"
    );
    let (kind, msg) = first_error(&src, "bad");
    assert_eq!(kind, "MissingCases", "{msg}");
    assert!(
        msg.contains("(cons _ _) = …") && !msg.contains("nil"),
        "{msg}"
    );
    // `elim e [ ]` on a named variable at indices every constructor conflicts with is complete,
    // and a case whose FIELD is at such indices says so, by an `elim` with no case (`qa i b`)
    let src = format!(
        "{NAT}{fin}abbrev noFin : {{A : Type 0}} → Fin zero → A
noFin i = elim i [ ]
abbrev noFin2 : {{A : Type 0}} → Fin zero → A
noFin2 = elim [ ]
data Q : Type 0 where
  qa : Fin zero → Bool → Q
  qb : Q
abbrev q0 : Q → ℕ
q0 q = elim q [ qa i b ↦ elim i [ ] | qb ↦ suc zero ]
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    assert!(c.accepted(), "{:?}", c.decls);
}

#[test]
fn a_local_elim_binds_nothing_of_the_context_again() {
    // a LOCAL `elim e as P [ … ]` at indices that are variables of the context: a sibling field of the enclosing
    // pattern (xs : Vec A m under `cons x xs`), a binder of the body. Nothing in the context is bound again. (With no motive
    // it is refused: nothing that is bound outside the form is solved. `antt:elim_known_limit_words` holds that.)
    let src = format!(
        "{NAT}{VEC}
abbrev f : {{A : Type 0}} {{n : ℕ}} → Vec A n → ℕ
f nil = zero
f (cons x xs) = elim xs as (λ _ _. ℕ) [ nil ↦ suc zero | cons y (ys → h) ↦ suc (suc h) ]

abbrev five : ℕ
five = f {{A = ℕ}} {{n = suc (suc (suc zero))}} (cons {{n = suc (suc zero)}} zero (cons {{n = suc zero}} zero (cons {{n = zero}} zero nil)))

abbrev g : {{A : Type 0}} → ((k : ℕ) → Vec A k → Bool)
g = λ k u. elim u as (λ _ _. Bool) [ nil ↦ true | cons _ _ ↦ false ]

abbrev gb : Bool
gb = g {{A = ℕ}} zero nil
"
    );
    assert_eq!(nf(&src, "five"), "suc (suc (suc (suc (suc zero))))");
    assert_eq!(nf(&src, "gb"), "true");
    // with no motive the variables that the indices MENTION stay fixed: an equation against one is stuck, and the case is
    // refused (matches §12), whatever its body
    let src = format!(
        "{NAT}infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
zero + m = m
suc k + m = suc (k + m)
data IsZ : ℕ → Type 0 where
  isz : IsZ zero

abbrev g2 : (k : ℕ) → IsZ (k + zero) → ℕ
g2 = λ k p. elim p [ isz ↦ λ e₁ e₂. k ]

abbrev g3 : (k : ℕ) → IsZ (k + zero) → ℕ
g3 = λ k p. elim p [ isz ↦ k ]
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let decl = |n: &str| c.decls.iter().find(|d| d.name == n).expect(n);
    for n in ["g2", "g3"] {
        let e = &decl(n).errors[0];
        assert_eq!(
            e.kind.name(),
            "IndexEquationNotSolved",
            "{n}: {}",
            e.message.finding()
        );
        assert!(
            e.words().contains("write a function by clauses"),
            "{n}: {}",
            e.words()
        );
    }
    // a genuine chain keeps the function's earlier arguments fixed where the clause form re-binds
    // them (the one asymmetry left): its equations stay, so it is refused, and the refusal says the clauses would solve them
    let src = format!(
        "{NAT}
data D : ℕ → Type 0 where
  d0 : D (suc zero)
  ds : {{m : ℕ}} → D (suc m) → D (suc (suc m))
abbrev depth : (n : ℕ) → D (suc n) → ℕ
depth n = elim [ d0 ↦ λ e₁ e₂. zero | ds {{m}} x ↦ λ e₁ e₂. zero ]
abbrev depthC : (n : ℕ) → D (suc n) → ℕ
depthC n d0 = zero
depthC n (ds {{m}} x) = suc (depthC m x)
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let depth = c.decls.iter().find(|d| d.name == "depth").expect("depth");
    let said = depth.errors[0].words();
    assert!(said.contains("write a function by clauses"), "{said}");
    let d = c.decls.iter().find(|d| d.name == "depthC").expect("depthC");
    assert!(d.errors.is_empty() && d.notes.is_empty(), "{d:?}");
    // K is not derivable: `Id A a a` repeats the parameter, the equation `Id A a a` between fixed
    // terms is deletion, and antt has no K — the case stands under it and is refused (J, at a variable
    // index, is rule 2 and fine: `elim_as_motive…` above)
    let src = format!(
        "{NAT}\ndata Id (A : Type 0) (a : A) : A → Type 0 where\n  refl : Id A a a\nabbrev K : (A : Type 0) → (a : A) → (P : Id A a a → Type 0) → P refl → (p : Id A a a) → P p\nK A a P d p = elim p [ refl ↦ d ]\n"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let k = c.decls.iter().find(|d| d.name == "K").expect("K");
    assert_eq!(
        k.errors[0].kind.name(),
        "IndexEquationNotSolved",
        "{:?}",
        k.errors
    );
    let note = &k.errors[0].message.finding();
    assert!(note.contains("that would be axiom K"), "{note}");
}

/// Index equations whose solution would bind again an argument at a pretype, which cannot be: refused; beside them, texts of the same shapes that are admitted.
#[test]
fn equations_that_would_bind_an_argument_at_a_pretype_again_are_refused() {
    let src = "\
data Bool : Type 0 where
  true false : Bool
data Unit : Type 0 where
  tt : Unit
data W : Bool → Type 0 where
  mk : W true
abbrev f : (i : 𝕀) (b : Bool) (u : Bool [ i = 0 ↦ b ]) (w : W b) → Unit
f i b u mk = tt
abbrev g : (i : 𝕀) (b : Bool) (u : Bool [ i = 0 ↦ b ]) (w : W b) → Unit
g i b u mk = λ e₁ e₂. tt
data Q : Bool → Type 0 where
  qt : Q true
abbrev h : (b : Bool) (x : W b) (i : 𝕀) (u : [ i = 0 ] → Q b) → Unit
h b mk i u = λ e₁ e₂. tt
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    for n in ["f", "g", "h"] {
        refusal_at_an_index_equation(&c, n);
    }
    let src = "\
data Bool : Type 0 where
  true false : Bool
data Unit : Type 0 where
  tt : Unit
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data W2 : Bool → Bool → Type 0 where
  mk2 : (c : Bool) → W2 c true
abbrev k : (i : 𝕀) (b : Bool) (b' : Bool) (u : Bool [ i = 0 ↦ b ]) (u' : Bool [ i = 0 ↦ b' ]) (w : W2 b b') → Unit
k i b b' u u' (mk2 c) = λ e₁ e₂. tt
data Vv : ℕ → Type 0 where
  vz : Vv (suc zero)
abbrev t7 : (n : ℕ) (i : 𝕀) (u : ℕ [ i = 0 ↦ n ]) (w : Vv (suc n)) → Unit
t7 n i u vz = λ e₁ e₂. tt
data W : Bool → Type 0 where
  mk : W true
abbrev Path : (A : Type 0) → A → A → Type 0
Path A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]
abbrev a2 : (b : Bool) (u : Bool) (p : Path Bool u b) (w : W b) → Unit
a2 b u p mk = tt
abbrev ec : (i : 𝕀) (b : Bool) (u : Bool [ i = 0 ↦ b ]) (w : W b) → Unit
ec i b u = elim [ mk ↦ λ e₁ e₂. tt ]
data W3 (p : Bool) : Bool → Bool → Type 0 where
  mk3 : (c : Bool) → W3 p c true
abbrev f3 : (i : 𝕀) (p : Bool) (b : Bool) (u : Bool [ i = 0 ↦ b ]) (w : W3 p b p) → Unit
f3 i p b u (mk3 c) = tt
mod _ (pm : Bool) where
  abbrev f3m : (i : 𝕀) (b : Bool) (u : Bool [ i = 0 ↦ b ]) (w : W3 pm b pm) → Unit
  f3m i b u (mk3 c) = λ e₁ e₂. tt
abbrev rg : (i : 𝕀) (b : Bool) (u : Bool [ i = 0 ↦ b ]) (w : W b) (q : W b [ i = 0 ↦ w ]) → Unit
rg i b u mk q = λ e₁ e₂. tt
data D : Bool → Type 0 where
  d : (c : Bool) → W c → D c
abbrev en2 : (i : 𝕀) (b : Bool) (u : Bool [ i = 0 ↦ b ]) (x : D b) → Unit
en2 i b u x = elim x [ d c mk ↦ tt ]
abbrev en3 : (i : 𝕀) (b : Bool) (u : Bool [ i = 0 ↦ b ]) → D b → Unit
en3 i b u = elim [ d c mk ↦ tt ]
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    for n in ["k", "t7", "ec", "f3m", "rg", "en3"] {
        refusal_at_an_index_equation(&c, n);
    }
    // (a listed loss)
    for n in ["f3", "en2"] {
        refusal_at_an_index_equation(&c, n);
    }
    for n in ["Path", "a2"] {
        let d = c.decls.iter().find(|d| d.name == n).expect(n);
        assert!(d.errors.is_empty(), "{n}: {:?}", d.errors);
    }
}

/// An `hcom`'s tube refusal prints the same two values as a boundary refusal, a hypothesis as the call.
#[test]
fn a_tube_refusal_shows_a_hypothesis_as_the_call() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev h3 : ℕ → ℕ → (i : 𝕀) → ℕ [ ]
h3 zero m = λ i. zero
h3 (suc n) m = λ i. let p : (ℕ → ℕ) → ℕ = λ k. h3 n (k m) i in hcom 0 1 zero [ i = 0 ↦ _. p (λ z. z) | i = 1 ↦ _. zero ]
abbrev plain : ℕ → (i : 𝕀) → ℕ [ ]
plain zero = λ i. zero
plain (suc n) = λ i. hcom 0 1 zero [ i = 0 ↦ _. plain n i | i = 1 ↦ _. zero ]
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    let said = |name: &str| {
        let d = c.decls.iter().find(|d| d.name == name).expect(name);
        let e = (d.errors.iter())
            .find(|e| e.kind.name() == "BoundaryMismatch")
            .unwrap_or_else(|| panic!("{:?}", d.errors));
        e.message.finding()
    };
    assert!(
        said("h3").starts_with(
            "where `i = 0` this tube starts with `h3 n m 0` (at `0`), but the cap is `0` there — an `hcom`'s tubes must start at the cap"
        ),
        "{}",
        said("h3")
    );
    assert!(
        said("plain").starts_with(
            "where `i = 0` this tube starts with `plain n 0` (at `0`), but the cap is `0` there — an `hcom`'s tubes must start at the cap"
        ),
        "{}",
        said("plain")
    );
}

/// A boundary refusal inside a case's body shows an induction hypothesis as the call, also where no text writes that call.
#[test]
fn a_boundary_refusal_in_a_body_shows_a_hypothesis_as_the_call() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev Path : (A : Type 0) → A → A → Type 0
Path A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]
data W : Type 0 where
  tip : W
  sup : (ℕ → W) → W
abbrev r : W → ℕ → ℕ
r tip m = zero
r (sup n) m = let p : (ℕ → ℕ) → ℕ = λ k. r (n (k m)) m in let pth : Path ℕ zero zero = λ i. p (λ z. z) in zero
abbrev plain : ℕ → ℕ
plain zero = zero
plain (suc n) = let pth : Path ℕ zero zero = λ i. plain n in zero
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    let said = |name: &str| {
        let d = c.decls.iter().find(|d| d.name == name).expect(name);
        let e = (d.errors.iter())
            .find(|e| e.kind.name() == "BoundaryMismatch")
            .unwrap_or_else(|| panic!("{:?}", d.errors));
        e.message.finding()
    };
    assert_eq!(
        said("r"),
        "on the face `i = 0` this λ's body is `r (n m) m`, but the extension (path) type requires `0` there"
    );
    assert_eq!(
        said("plain"),
        "on the face `i = 0` this λ's body is `plain n`, but the extension (path) type requires `0` there"
    );
}

/// A path constructor's case that disagrees with a face: the error keeps the places that its "here `?1` is …" legend names (`related`).
#[test]
fn a_face_refusal_keeps_the_places_that_its_legend_names() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data S¹ : Type 0 where
  base : S¹
  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]
abbrev const' : {A B : Type 0} → A → B → A
const' a b = a
abbrev f : S¹ → ℕ
f base = zero
f (loop i) = const' (suc zero) _
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    let d = c.decls.iter().find(|d| d.name == "f").expect("f");
    let e = d
        .errors
        .iter()
        .find(|e| e.kind.name() == "BoundaryMismatch")
        .unwrap_or_else(|| panic!("{:?}", d.errors));
    assert!(
        e.message
            .finding()
            .contains("here `?0` is the implicit argument {B} of `const'`")
            && (e.message.finding()).contains("`?1` is the `_` written at 11:32"),
        "{}",
        e.message.finding()
    );
    assert_eq!(e.related.len(), 2, "{:?}", e.related);
    // (`loop` has no face that is a recursive field: nothing is said of a recursive call)
    assert!(
        (e.message.finding()).contains("must agree there with the clauses for its end points")
            && !e.message.finding().contains("recursive call"),
        "{}",
        e.message.finding()
    );
}

/// Stuck index equations of several shapes (a bare variable, a constructor over one, a stuck call), in a body, under a shadowing name, nested: refused; their neighbors that can be
/// solved: admitted.
#[test]
fn stuck_equations_of_several_shapes_are_refused() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data Unit : Type 0 where
  tt : Unit
data Eq' (a : ℕ) : ℕ → Type 0 where
  rfl' : Eq' a a
data Eq2 (a : ℕ) : ℕ → Type 0 where
  rfl2 : Eq2 a (suc a)
data Vec' : ℕ → Type 0 where
  nil' : Vec' zero
  cons' : (n : ℕ) → ℕ → Vec' n → Vec' (suc n)
infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
zero + m = m
suc k + m = suc (k + m)
mod _ (x : ℕ) where
  abbrev sucSide : (y : ℕ) → Eq2 x (suc (suc y)) → Unit
  sucSide y rfl2 = λ e₁ e₂. tt
  abbrev ren : (y : ℕ) → Eq2 x (suc (suc y)) → Unit
  ren n rfl2 = λ e₁ e₂. tt
  abbrev shadow : (y : ℕ) (x : ℕ) → Eq2 x (suc (suc y)) → Unit
  shadow y x rfl2 = tt
  abbrev shadowKept : (y : ℕ) (x : ℕ) (i : 𝕀) (u : ℕ [ i = 0 ↦ x ]) → Eq2 x (suc (suc y)) → Unit
  shadowKept y x i u rfl2 = λ e₁ e₂. tt
abbrev headPlus : (n m : ℕ) → Vec' (n + m) → Unit
headPlus n m nil' = λ e₁ e₂. tt
headPlus n m (cons' k a v) = λ e₁ e₂. tt
abbrev same : (y : ℕ) → (p : Eq' y y) → Id (Eq' y y) p rfl'
same y rfl' = refl
abbrev inBody : (x k : ℕ) → Eq2 x (suc (suc k)) → Unit
inBody = λ x k p. elim p [ rfl2 ↦ λ e₁ e₂. tt ]
data P : Type 0 where
  pr : ℕ → ℕ → P
data F : P → Type 0 where
  mkF : (a b : ℕ) → F (pr (suc a) b)
mod _ (p : P) where
  abbrev nestA : F p → Unit
  nestA (mkF (suc a) d) = λ e₁ e₂. tt
  nestA (mkF zero d) = λ e₁ e₂. tt
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    for n in [
        "sucSide",
        "ren",
        "shadowKept",
        "headPlus",
        "same",
        "inBody",
        "nestA",
    ] {
        refusal_at_an_index_equation(&c, n);
    }
    for n in ["◌+◌", "shadow"] {
        let d = c.decls.iter().find(|d| d.name == n).expect(n);
        assert!(d.errors.is_empty(), "{n}: {:?}", d.errors);
    }
}

/// … and where a face's wanted value holds a recursive field's hypothesis, here an infinitary field applied, `f zero`, the refusal shows the call.
#[test]
fn a_face_refusal_shows_the_hypothesis_of_an_infinitary_field_as_the_call() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data W : Type 0 where
  leaf : W
  sup : (ℕ → W) → W
  ip : (f : ℕ → W) (i : 𝕀) → W [ i = 0 ↦ sup f | i = 1 ↦ f zero ]
abbrev g : W → ℕ
g leaf = zero
g (sup f) = suc zero
g (ip f i) = suc zero
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    let d = c.decls.iter().find(|d| d.name == "g").expect("g");
    let e = d
        .errors
        .iter()
        .find(|e| e.kind.name() == "BoundaryMismatch")
        .unwrap_or_else(|| panic!("{:?}", d.errors));
    assert!(
        e.message.finding().contains(
            "on the face `i = 1` the case `g (ip f i)` gives `1`, where `g (f 0)` is wanted"
        ),
        "{}",
        e.message.finding()
    );
}

/// A `mutual` block written hole-first keeps its goals: a sibling's case not yet produced is a
/// metavariable made at the block's base only where its type is CLOSED there — an unfinished earlier
/// case of the waiting member's (a hole under a constructor), named by a path constructor's face,
/// stands in that type over the member's own context, and the metavariable is then made there as before.
#[test]
fn a_mutual_block_with_an_unfinished_case_under_a_siblings_face_keeps_its_goals() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev add : ℕ → ℕ → ℕ
add zero n = n
add (suc m) n = suc (add m n)
mutual
  data NodeH : Type 0 where
    lf : ℕ → NodeH
  data ChainH : Type 0 where
    cc : NodeH → ChainH
    lk : (k : ℕ) (i : 𝕀) → ChainH [ i = 0 ↦ cc (lf k) | i = 1 ↦ cc (lf k) ]
abbrev mutual
  fa : NodeH → ℕ → ℕ
  fa (lf k) n = suc {! !}
  fb : ChainH → ℕ → ℕ
  fb (cc x) n = fa x n
  fb (lk k i) n = {! !}
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    let decl = |n: &str| c.decls.iter().find(|d| d.name == n).expect(n);
    for n in ["fa", "fb"] {
        assert!(
            decl(n).errors.iter().all(|e| e.kind.name() != "Internal"),
            "{n}: {:?}",
            decl(n).errors
        );
    }
    assert_eq!(
        decl("fa").goals.len() + decl("fb").goals.len(),
        2,
        "{:?}",
        c.decls
    );
}

/// A block of functions in which a member's case plainly mentions an argument of that member alone: `{X}` of `idT` is solved by `A`'s written type, `K n`. The finished block is
/// admitted. A sketch of it stands and keeps its goal, and is told of no dead end.
#[test]
fn a_members_case_may_mention_an_argument_of_that_member_alone() {
    let src = |node: &str| {
        format!(
            "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev K : ℕ → Type 1
K n = Type 0
abbrev idT : {{X : Type 1}} → X → X
idT x = x
abbrev cstT : {{Y : Type 1}} → Y → ℕ → ℕ
cstT y n = n
mutual
  data Tree (A : Type 0) : Type 0 where
    node : A → Forest A → Tree A
  data Forest (A : Type 0) : Type 0 where
    fnil : Forest A
    fcons : Tree A → Forest A → Forest A
abbrev mutual
  sizeT : (n : ℕ) → (A : K n) → Tree A → ℕ
  sizeT n A (node a f) = {node}
  sizeF : (n : ℕ) → (A : K n) → Forest A → ℕ
  sizeF n A fnil = cstT (idT A) zero
  sizeF n A (fcons t f) = sizeT n A t
"
        )
    };
    let check = |s: String| crate::session::check_file(&s, antt_terms::StackBudget::UNLIMITED);
    let finished = check(src("suc (sizeF n A f)"));
    assert!(finished.accepted(), "{:?}", finished.decls);
    let sketch = check(src("?"));
    let decl = |n: &str| sketch.decls.iter().find(|d| d.name == n).expect("declared");
    assert_eq!(decl("sizeT").goals.len(), 1, "{:?}", sketch.decls);
    for n in ["sizeT", "sizeF"] {
        assert!(decl(n).errors.is_empty(), "{n}: {:?}", decl(n).errors);
    }
}

/// A chain of solutions in a member of a `mutual` block, the first or the second, makes no auxiliary definition; a compiled case is listed with its member.
#[test]
fn a_compiled_case_of_a_mutual_block_is_listed_with_its_member() {
    let chain = "let x0 = tt in let x1 = dup x0 in let x2 = dup x1 in let x3 = dup x2 in let x4 = dup x3 in let x5 = dup x4 in let x6 = dup x5 in let x7 = dup x6 in let x8 = dup x7 in stop x8\n    where\n      stop : {X : Type 8} → X → Unit\n      stop x = tt";
    for (first, second) in [(chain, "tt"), ("tt", chain)] {
        let src = format!(
            "\
data Unit : Type 0 where
  tt : Unit
abbrev Pair {{ℓ}} : Type ℓ → Type ℓ → Type (ℓ + 1)
Pair A B = (P : Type ℓ) → (A → B → P) → P
abbrev dup {{ℓ}} : {{A : Type ℓ}} → A → Pair A A
dup a = λ P p. p a a
mutual
  data A : Type 0 where
    a0 : A
    a1 : B → A
  data B : Type 0 where
    b0 : B
    b1 : A → B
abbrev mutual
  fa : A → Unit
  fa a0 = {first}
  fa (a1 b) = fb b
  fb : B → Unit
  fb b0 = {second}
  fb (b1 a) = fa a
"
        );
        let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let decl = |n: &str| c.decls.iter().find(|d| d.name == n).expect("declared");
        for n in ["fa", "fb"] {
            assert!(decl(n).errors.is_empty(), "{n}: {:?}", decl(n).errors);
        }
        for n in ["fa", "fb"] {
            for case in &decl(n).auxiliary {
                assert!(
                    case.what.starts_with("a part of what") || case.name.ends_with(".stop"),
                    "{n}: {case:?}"
                );
                assert!(case.name.split('.').any(|part| part == n), "{n}: {case:?}");
            }
        }
    }
}

/// What the members of a block share is made between the members, and is named after the first. So too under a header whose reading goes in and out of arenas on the way (a partial element's type does): the block's auxiliaries are
/// listed and named as they are with no header. (The text is the fixture ACaseHeldBackForALaterMembersCase's.)
#[test]
fn a_blocks_auxiliaries_are_named_alike_under_a_header_that_is_read_through_arenas() {
    const HEAD: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

abbrev add : ℕ → ℕ → ℕ
add zero n = n
add (suc m) n = suc (add m n)

abbrev K : ℕ → Type 1
K n = Type 0

abbrev cst : {X : Type 0} → X → ℕ → ℕ
cst x y = y

mutual
  data NodeH (A : Type 0) : Type 0 where
    lf : A → NodeH A
  data ChainH (A : Type 0) : Type 0 where
    cc : NodeH A → ChainH A
    lk : (k : A) (i : 𝕀) → ChainH A [ i = 0 ↦ cc (lf k) | i = 1 ↦ cc (lf k) ]

";
    const BLOCK: [&str; 6] = [
        "abbrev mutual",
        "  fb : (m : ℕ) → (A : K m) → ChainH A → ℕ → ℕ",
        "  fb m A (cc x) y = fa m A x y",
        "  fb m A (lk k i) y = cst k (add y y)",
        "  fa : (m : ℕ) → (A : K m) → NodeH A → ℕ → ℕ",
        "  fa m A (lf k) y = cst k (add y y)",
    ];
    // for each member: what each of its auxiliaries is said to be, and after which member it is named
    let listed = |src: String| -> Vec<(String, String, Vec<&'static str>)> {
        let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let mut all = Vec::new();
        for n in ["fb", "fa"] {
            let d = c.decls.iter().find(|d| d.name == n).expect("declared");
            assert!(d.errors.is_empty(), "{n}: {:?}", d.errors);
            for a in &d.auxiliary {
                let after = ["fb", "fa"]
                    .into_iter()
                    .filter(|m| a.name.split('.').any(|part| part == *m));
                all.push((n.to_string(), a.what.to_string(), after.collect()));
            }
        }
        all
    };
    let plain = listed(format!("{HEAD}{}\n", BLOCK.join("\n")));
    let indented: Vec<String> = BLOCK.iter().map(|line| format!("  {line}")).collect();
    let under = listed(format!(
        "{HEAD}mod _ (j : 𝕀) (h : [ j = 0 ] → ℕ) where\n{}\n",
        indented.join("\n")
    ));
    // (That the header's reading leaves no arena in hand is held by a check of the block's task itself, in a build for tests, where the shared
    // definitions are made. This text has one such definition.)
    assert!(!plain.is_empty());
    assert_eq!(under, plain);
}

/// A chain of implicit solutions inside a member of a `mutual` block —
/// Kovács's `pairTest` shape, each `dup`'s `{A}` the pair type before it — is not written out at its
/// full size into the member's term. The member's `where` helper is a definition.
#[test]
fn a_chain_of_implicit_solutions_in_a_mutual_member_is_shared_not_inlined() {
    let src = "\
data Unit : Type 0 where
  tt : Unit
abbrev Pair {ℓ} : Type ℓ → Type ℓ → Type (ℓ + 1)
Pair A B = (P : Type ℓ) → (A → B → P) → P
abbrev dup {ℓ} : {A : Type ℓ} → A → Pair A A
dup a = λ P p. p a a
mutual
  data A : Type 0 where
    a0 : A
    a1 : B → A
  data B : Type 0 where
    b0 : B
    b1 : A → B
abbrev mutual
  fa : A → Unit
  fa a0 = let x0 = tt in let x1 = dup x0 in let x2 = dup x1 in let x3 = dup x2 in let x4 = dup x3 in let x5 = dup x4 in let x6 = dup x5 in let x7 = dup x6 in let x8 = dup x7 in let x9 = dup x8 in let x10 = dup x9 in let x11 = dup x10 in let x12 = dup x11 in stop x12
    where
      stop : {X : Type 12} → X → Unit
      stop x = tt
  fa (a1 b) = fb b
  fb : B → Unit
  fb b0 = tt
  fb (b1 a) = fa a
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    let decl = |n: &str| c.decls.iter().find(|d| d.name == n).expect(n);
    for n in ["fa", "fb"] {
        assert!(decl(n).errors.is_empty(), "{n}: {:?}", decl(n).errors);
    }
    let aux = &decl("fa").auxiliary;
    assert!(
        aux.iter().any(|a| a.name.ends_with("fa.@where.stop")),
        "{aux:?}"
    );
    // (whether the block's compiled cases are made definitions depends on the form that its members' terms take)
    let of_fb = &decl("fb").auxiliary;
    assert!(
        (of_fb.iter()).all(|a| a.what.starts_with("a part of what")),
        "`fb` has no chain and should list no auxiliary definition but its compiled cases; got {of_fb:?}"
    );
    // measured when set: 1,749 kernel steps (233,415 with the chain inlined into the member's term)
    assert!(
        decl("fa").steps.kernel < 20_000,
        "`fa` took {} kernel steps (bound 20,000): the chain of implicit solutions in its first \
         clause is probably written out in the member's term",
        decl("fa").steps.kernel
    );
}

/// Index equations that are stuck on a variable bound outside the match, which came to the constructor's side through a field: by parameters, by an implicit, by a literal, inside a
/// constructor's form. Each is refused. (The words: `tests::matches_words*`.)
#[test]
fn equations_stuck_on_the_constructors_side_are_refused() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data Unit : Type 0 where
  tt : Unit
data DP2 (p r : ℕ) : ℕ → ℕ → ℕ → Type 0 where
  cp2 : (z : ℕ) → DP2 p r zero z z
data DS3 : ℕ → ℕ → ℕ → Type 0 where
  cs3 : (y z : ℕ) → DS3 (suc y) (suc z) z
data DJ {B : Type 0} : B → ℕ → ℕ → Type 0 where
  cj : (b : B) (z : ℕ) → DJ b z z
mod _ (q : ℕ) where
  abbrev implOnly : (k : ℕ) → DJ zero q (suc k) → Unit
  implOnly k (cj b z) = tt
  abbrev par2 : (k : ℕ) → DP2 q q zero q (suc k) → Unit
  par2 k (cp2 z) = tt
  abbrev inj3 : (k : ℕ) → DS3 (suc q) (suc q) (suc k) → Unit
  inj3 k (cs3 y z) = tt
  data E3 : ℕ → ℕ → ℕ → Type 0 where
    f3 : (z : ℕ) → E3 z z q
  abbrev lit3f : (j k : ℕ) → E3 q (suc k) j → Unit
  lit3f j k (f3 z) = tt
abbrev par2Adv : (q q' k : ℕ) → DP2 q q zero q' (suc k) → Unit
par2Adv q q' k (cp2 z) = tt
abbrev inj3Second : (q q' k : ℕ) → DS3 (suc q) (suc q') (suc k) → Unit
inj3Second q q' k (cs3 y z) = tt
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    for n in ["implOnly", "par2", "inj3", "lit3f"] {
        refusal_at_an_index_equation(&c, n);
    }
    // (with an argument of its own at that index)
    for n in ["par2Adv", "inj3Second"] {
        let d = c.decls.iter().find(|d| d.name == n).expect(n);
        assert!(d.errors.is_empty(), "{n}: {:?}", d.errors);
    }
}

/// So where the outside variable stands on the constructor's side because an earlier equation of the same case solved a field to it.
#[test]
fn equations_against_an_outside_variable_that_came_through_a_field_are_refused() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data Unit : Type 0 where
  tt : Unit
data D : ℕ → ℕ → Type 0 where
  c : (z : ℕ) → D z z
mod _ (q : ℕ) where
  abbrev viaField : (k : ℕ) → D q (suc k) → Unit
  viaField k (c z) = tt
  abbrev viaChain : (k : ℕ) → D q (suc k) → Unit
  viaChain k = elim [ c z ↦ tt ]
abbrev viaFieldAdv : (q' k : ℕ) → D q' (suc k) → Unit
viaFieldAdv q' k (c z) = tt
mod _ (x : ℕ) where
  data E : ℕ → ℕ → Type 0 where
    e : (z : ℕ) → E z x
  abbrev literal : (k : ℕ) → E x (suc k) → Unit
  literal k (e z) = tt
  data E4 : ℕ → ℕ → ℕ → ℕ → Type 0 where
    e4 : (a z : ℕ) → E4 a z x z
  abbrev mix : (w k : ℕ) → E4 x w w (suc k) → Unit
  mix w k (e4 a z) = tt
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    for n in ["viaField", "viaChain", "literal", "mix"] {
        refusal_at_an_index_equation(&c, n);
    }
    // (with an argument of its own at that index)
    {
        let n = "viaFieldAdv";
        let d = c.decls.iter().find(|d| d.name == n).expect(n);
        assert!(d.errors.is_empty(), "{n}: {:?}", d.errors);
    }
}

/// A first-half refusal that names other clauses or patterns by number carries their places as
/// data too (s7 §7.2's `related`): `Related::Clause` for a whole clause, `Related::Pattern` for a
/// pattern inside one (`clause_error`).
#[test]
fn a_clause_refusal_keeps_the_places_of_the_clauses_and_patterns_it_names() {
    use crate::elab::error::Related;
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev twice : ℕ → ℕ
twice zero = zero
twice zero = suc zero
twice (suc n) = n
abbrev inexact : ℕ → ℕ → ℕ
inexact zero m = m
inexact (n , k) zero = n
abbrev arity : ℕ → ℕ → ℕ
arity zero = λ m. m
arity (suc n) m = n
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    let text = |at: crate::span::Span| &src[at.start as usize..at.end as usize];
    let err = |n: &str| {
        let d = c.decls.iter().find(|d| d.name == n).expect(n);
        d.errors
            .first()
            .unwrap_or_else(|| panic!("`{n}` should be refused"))
            .clone()
    };
    let overlap = err("twice");
    assert_eq!(overlap.kind.name(), "OverlappingClauses", "{overlap:?}");
    match overlap.related.as_slice() {
        // (the refusal stands at the second clause; the other clause it names is the first)
        [Related::Clause { at }] => assert_eq!(text(*at), "twice zero = zero", "{overlap:?}"),
        other => panic!(
            "`twice`'s refusal should list the other clause as a `Related::Clause`; got {other:?}"
        ),
    }
    let split = err("inexact");
    assert_eq!(split.kind.name(), "NotExactSplit", "{split:?}");
    match split.related.as_slice() {
        // (the constructor pattern that clause 1 writes at the first argument)
        [Related::Pattern { at }] => assert_eq!(text(*at), "zero", "{split:?}"),
        other => panic!(
            "`inexact`'s refusal should list the constructor pattern as a `Related::Pattern`; got {other:?}"
        ),
    }
    let arity = err("arity");
    assert_eq!(arity.kind.name(), "NotExactSplit", "{arity:?}");
    match arity.related.as_slice() {
        // (two clauses of different arity are both parties to the fault: the refusal stands at neither, and both are listed)
        [Related::Clause { at: one }, Related::Clause { at: other }] => assert_eq!(
            (text(*one), text(*other)),
            ("arity zero = λ m. m", "arity (suc n) m = n"),
            "{arity:?}"
        ),
        other => {
            panic!("`arity`'s refusal should list both clauses as `Related::Clause`; got {other:?}")
        }
    }
}

/// A path constructor's case refused at a face that is a recursive field's induction hypothesis shows the call when no pattern named the hypothesis.
#[test]
fn a_boundary_refusal_shows_an_unnamed_hypothesis_as_the_call() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data T : Type 0 where
  leaf : T
  node : T → T
  sq : (t : T) (i : 𝕀) → T [ i = 0 ↦ node t | i = 1 ↦ t ]
abbrev g : T → ℕ
g leaf = zero
g (node t) = g t
g (sq t i) = zero
abbrev adv : T → ℕ
adv = elim [ leaf ↦ zero | node (t → ht) ↦ ht | sq (x → hx) i ↦ zero ]
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    let d = c.decls.iter().find(|d| d.name == "g").expect("g");
    let e = d
        .errors
        .first()
        .expect("`g` should be refused at a face of `sq`");
    assert_eq!(e.kind.name(), "BoundaryMismatch", "{e:?}");
    assert!(
        e.message.finding().contains("where `g t` is wanted"),
        "{}",
        e.message.finding()
    );
    // a hypothesis that a case of an `elim` NAMES is shown by that name
    let d = c.decls.iter().find(|d| d.name == "adv").expect("adv");
    let e = d
        .errors
        .first()
        .expect("`adv` should be refused at a face of `sq`");
    assert!(
        e.message.finding().contains("where `hx` is wanted"),
        "the refusal should show `hx`; got: {}",
        e.message.finding()
    );
}

/// How a boundary refusal shows a hypothesis does not depend on which clause comes first. A hypothesis that an enclosing case of an `elim` chain names is shown by that name.
#[test]
fn a_boundary_refusal_says_what_a_hypothesis_is_whatever_the_order_of_the_clauses() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data S1 : Type 0 where
  base : S1
  loop : (i : 𝕀) → S1 [ i = 0 ↦ base | i = 1 ↦ base ]
abbrev pointFirst : ℕ → S1 → ℕ
pointFirst zero s = zero
pointFirst (suc n) base = pointFirst n base
pointFirst (suc n) (loop i) = suc zero
abbrev pointLast : ℕ → S1 → ℕ
pointLast zero s = zero
pointLast (suc n) (loop i) = suc zero
pointLast (suc n) base = pointLast n base
abbrev named : ℕ → S1 → ℕ
named = elim [ zero ↦ λ s. zero | suc (n → hn) ↦ elim [ base ↦ hn base | loop i ↦ suc zero ] ]
data T : Type 0 where
  lf : T
  nd : T → T
  sq : (t : T) (i : 𝕀) → T [ i = 0 ↦ nd t | i = 1 ↦ t ]
abbrev subSecond : T → ℕ → ℕ
subSecond lf m = zero
subSecond (nd t) m = subSecond t m
subSecond (sq x i) zero = subSecond x zero
subSecond (sq x i) (suc m) = suc zero
abbrev tupled : T → ℕ → (ℕ × ℕ) → ℕ
tupled lf m p = zero
tupled (nd t) m p = tupled t m p
tupled (sq x i) zero (a , b) = suc zero
tupled (sq x i) (suc m) (a , b) = suc zero
abbrev tupledSecond : T → ℕ → (ℕ × ℕ) → ℕ
tupledSecond lf m p = zero
tupledSecond (nd t) m p = tupledSecond t m p
tupledSecond (sq x i) zero (a , b) = tupledSecond x zero (a , b)
tupledSecond (sq x i) (suc m) (a , b) = suc zero
data Bool : Type 0 where
  true false : Bool
data G : Bool → Type 0 where
  ga : G true
  gb : G false
  gn : G true → G true
  gp : (x : G true) (i : 𝕀) → G true [ i = 0 ↦ gn x | i = 1 ↦ x ]
abbrev refuted : ℕ → G false → ℕ
refuted zero y = zero
refuted (suc n) gb = refuted n gb
data ⊥ : Type 0 where
data F : Bool → Type 0 where
  fa : F true
  fb : F false
  fp : (i : 𝕀) → F true [ i = 0 ↦ fa | i = 1 ↦ fa ]
abbrev unreached : ℕ → Bool → F true → ⊥ → ℕ
unreached zero c y e = zero
unreached (suc n) true fa e = unreached n true fa e
unreached (suc n) false fa e = unreached n false fa e
abbrev written : ℕ → F true → ℕ
written zero y = zero
written (suc n) fa = written n fa
written (suc n) (fp i) = zero
abbrev blank : ℕ → F true → ℕ
blank = elim [ zero ↦ λ y. zero | suc (n → _) ↦ elim [ fa ↦ blank n fa | fp i ↦ zero ] ]
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    let msg = |n: &str| -> String {
        let d = c.decls.iter().find(|d| d.name == n).expect(n);
        d.errors
            .first()
            .map(|e| e.message.finding())
            .unwrap_or_default()
    };
    let kind = |n: &str| -> String {
        let d = c.decls.iter().find(|d| d.name == n).expect(n);
        d.errors.first().map(|e| e.kind.name()).unwrap_or_default()
    };
    for n in ["pointFirst", "pointLast"] {
        let wanted = format!("where `{n} n base` is wanted");
        assert!(msg(n).contains(&wanted), "{}", msg(n));
    }
    // (a later argument is matched after a dimension one of whose faces is a recursive field)
    for n in ["subSecond", "tupled", "tupledSecond"] {
        assert_eq!(kind(n), "BoundaryMismatch", "{n}: {}", msg(n));
    }
    // a case that the index equations refute (`gp` at `G false`) meets its faces; the refusal of a written case shows the enclosing `suc` case's hypothesis as the call
    assert_eq!(msg("refuted"), "");
    assert!(
        msg("written").contains("written n fa"),
        "{}",
        msg("written")
    );
    // (a case that no clause reaches is missing; a bare `elim` makes no call of the function)
    assert_eq!(kind("unreached"), "MissingCases", "{}", msg("unreached"));
    assert_eq!(kind("blank"), "NotStructural", "{}", msg("blank"));
    // an enclosing case of an `elim` chain names it: it is shown by that name
    // (and nothing is called out of scope: the case writes `loop i`)
    assert!(
        msg("named").contains("where `hn base` is wanted")
            && !msg("named").contains("not in scope"),
        "`named`'s refusal should show `hn base`; got: {}",
        msg("named")
    );
}

/// Index equations in a chain of bare `elim`s, each beside the same match by clauses: the chain binds nothing of the function's earlier arguments again, so it is refused where the
/// clauses solve the equation.
#[test]
fn a_chain_of_bare_elims_is_refused_where_clauses_solve_the_equation() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data Unit : Type 0 where
  tt : Unit
data Eq' (a : ℕ) : ℕ → Type 0 where
  rfl' : Eq' a a
data D : ℕ → ℕ → Type 0 where
  c : (z : ℕ) → D z z
data P2 : ℕ → ℕ → Type 0 where
  p2 : (n : ℕ) → P2 (suc n) n
data E3 (a : ℕ) : ℕ → ℕ → Type 0 where
  e3 : (n : ℕ) → E3 a n n
mod _ (q : ℕ) where
  abbrev d3 : (k : ℕ) → D k q → Unit
  d3 k = elim [ c z ↦ tt ]
  abbrev d3c : (k : ℕ) → D k q → Unit
  d3c k (c z) = tt
  abbrev d2 : (k : ℕ) → D q k → Unit
  d2 k = elim [ c z ↦ tt ]
  abbrev d1 : (k : ℕ) → D q (suc k) → Unit
  d1 k = elim [ c z ↦ tt ]
mod _ (x : ℕ) where
  abbrev m1 : (y : ℕ) → P2 (suc y) x → Unit
  m1 y = elim [ p2 n ↦ tt ]
  abbrev m1c : (y : ℕ) → P2 (suc y) x → Unit
  m1c y (p2 n) = tt
  abbrev e3a : (y : ℕ) → E3 y x y → Unit
  e3a y = elim [ e3 n ↦ tt ]
  abbrev e3ac : (y : ℕ) → E3 y x y → Unit
  e3ac y (e3 n) = tt
  abbrev c1 : Eq' zero x → Unit
  c1 = elim [ rfl' ↦ tt ]
  abbrev atParam : (y : ℕ) → Eq' y x → Unit
  atParam y rfl' = tt
  abbrev renamed : (y : ℕ) → E3 y x y → Unit
  renamed w (e3 n) = tt
abbrev kept : (p q : ℕ) → Eq' p q → (i : 𝕀) → ℕ [ i = 0 ↦ q ] → Unit
kept p q rfl' i s = tt
abbrev keptParam : (y : ℕ) → (i : 𝕀) → (s : ℕ [ i = 0 ↦ y ]) → (u : ℕ) → Eq' y (suc u) → Unit
keptParam y i s u = elim [ rfl' ↦ λ e₁ e₂. tt ]
abbrev keptParamC : (y : ℕ) → (i : 𝕀) → (s : ℕ [ i = 0 ↦ y ]) → (u : ℕ) → Eq' y (suc u) → Unit
keptParamC y i s u rfl' = λ e₁ e₂. tt
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    for n in [
        "d3",
        "d2",
        "d1",
        "m1",
        "e3a",
        "c1",
        "keptParam",
        "keptParamC",
    ] {
        refusal_at_an_index_equation(&c, n);
    }
    // (a listed loss)
    {
        let n = "kept";
        refusal_at_an_index_equation(&c, n);
    }
    for n in ["d3c", "m1c", "e3ac", "atParam", "renamed"] {
        let d = c.decls.iter().find(|d| d.name == n).expect(n);
        assert!(d.errors.is_empty(), "{n}: {:?}", d.errors);
    }
}

/// Index equations against a variable that is bound outside the function (a module's parameter, an enclosing clause's variable), by clauses, in a chain of bare `elim`s and in a local
/// `elim`: refused. The same equations against a variable of the function's own: admitted. (The words: `tests::matches_words*`.)
#[test]
fn equations_against_what_is_bound_outside_the_function_are_refused() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data Unit : Type 0 where
  tt : Unit
data Eq' (a : ℕ) : ℕ → Type 0 where
  rfl' : Eq' a a
data Eq2 (a : ℕ) : ℕ → Type 0 where
  rfl2 : Eq2 a (suc a)
data G (a : ℕ) : ℕ → Type 0 where
  g : G a zero
data Z2 : ℕ → ℕ → Type 0 where
  z2 : Z2 zero zero
abbrev outer : (p q : ℕ) → Eq' p q → Unit
outer p q d = go p d where
  go : (p' : ℕ) → Eq' p' q → Unit
  go p' rfl' = tt
abbrev underSuc : (p q : ℕ) → Eq2 p (suc q) → Unit
underSuc p q d = go p d where
  go : (p' : ℕ) → Eq2 p' (suc q) → Unit
  go p' rfl2 = tt
abbrev outerFixed : (q : ℕ) → Unit
outerFixed q = go0 where
  go0 : Eq' zero q → Unit
  go0 rfl' = tt
abbrev underSucFixed : (q : ℕ) → Unit
underSucFixed q = go1 where
  go1 : Eq2 zero (suc q) → Unit
  go1 rfl2 = tt
abbrev own : (p q : ℕ) → Eq' p q → Unit
own p q rfl' = tt
abbrev ownRigid : (y : ℕ) → G y y → Unit
ownRigid y g = tt
mod _ (x : ℕ) where
  abbrev atMod : Eq' zero x → Unit
  atMod rfl' = tt
  abbrev helperFixed : Unit
  helperFixed = go2 where
    go2 : Eq' zero x → Unit
    go2 rfl' = tt
  abbrev solvedFirst2 : (y : ℕ) → Eq' x y → Eq' zero y → Unit
  solvedFirst2 y rfl' rfl' = λ e₁ e₂. tt
  abbrev atParam : (y : ℕ) → Eq' y x → Unit
  atParam y rfl' = tt
  abbrev atOwn : (y : ℕ) → Eq' x y → Unit
  atOwn y rfl' = tt
  abbrev byHand : G x x → Unit
  byHand g = λ e₁ e₂. tt
  abbrev helper : (y : ℕ) → Eq' y x → Unit
  helper y d = go y d where
    go : (y' : ℕ) → Eq' y' x → Unit
    go y' rfl' = tt
abbrev inElim : (q : ℕ) → Z2 q (suc q) → Unit
inElim q d = elim d [ z2 ↦ λ e₁ e₂ e₃. tt ]
mod _ (q : ℕ) where
  abbrev shadowed : (q' : ℕ) → Eq' q q' → Unit
  shadowed q rfl' = go q rfl' where
    go : (r : ℕ) → Eq' r q → Unit
    go r rfl' = tt
mod _ (q : ℕ) where
  abbrev hidden : (q' : ℕ) → Eq' q q' → Unit
  hidden q rfl' = go0 where
    go0 : Eq' zero q → Unit
    go0 rfl' = tt
mod _ (x : ℕ) where
  abbrev solvedFirst : (y z : ℕ) → Eq' x y → Eq' z y → Unit
  solvedFirst y z rfl' rfl' = tt
  abbrev chainAtParam : (y : ℕ) → Eq' y x → Unit
  chainAtParam y = elim [ rfl' ↦ tt ]
  abbrev chainFixed : Eq' zero x → Unit
  chainFixed = elim [ rfl' ↦ tt ]
abbrev outerChain : (p q : ℕ) → Eq' p q → Unit
outerChain p q d = go p d where
  go : (p' : ℕ) → Eq' p' q → Unit
  go p' = elim [ rfl' ↦ tt ]
abbrev chainOwn : (n : ℕ) → Eq2 zero (suc n) → Unit
chainOwn n = elim [ rfl2 ↦ tt ]
abbrev chainInChain : (n : ℕ) → ℕ → Eq2 zero (suc n) → Unit
chainInChain n = elim [ zero ↦ elim [ rfl2 ↦ tt ] | suc k ↦ elim [ rfl2 ↦ tt ] ]
data WrapE (a : ℕ) : Type 0 where
  wrapE : (n : ℕ) → Eq' n a → WrapE a
mod _ (x : ℕ) where
  abbrev chainConSide : (y : ℕ) → Eq' x (suc y) → Unit
  chainConSide y = elim [ rfl' ↦ tt ]
  abbrev chainConOwn : (y : ℕ) → Eq2 x (suc y) → Unit
  chainConOwn y = elim [ rfl2 ↦ tt ]
  abbrev localOutside : Eq2 zero (suc x) → Unit
  localOutside d = elim d [ rfl2 ↦ λ e₁ e₂. tt ]
  abbrev nestedOutside : WrapE x → Unit
  nestedOutside = elim [ wrapE n rfl' ↦ λ e₁ e₂. tt ]
";
    let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
    for n in [
        "outerFixed",
        "underSucFixed",
        "atMod",
        "helperFixed",
        "solvedFirst2",
        "byHand",
        "inElim",
        "hidden",
        "chainAtParam",
        "chainFixed",
        "outerChain",
        "chainOwn",
        "chainInChain",
        "chainConSide",
        "chainConOwn",
        "localOutside",
    ] {
        refusal_at_an_index_equation(&c, n);
    }
    {
        let n = "nestedOutside";
        let d = c.decls.iter().find(|d| d.name == n).expect(n);
        assert_eq!(d.errors[0].kind.name(), "ExpectedFunctionType", "{n}");
    }
    for n in [
        "outer",
        "underSuc",
        "own",
        "ownRigid",
        "atParam",
        "atOwn",
        "helper",
        "shadowed",
        "solvedFirst",
    ] {
        let d = c.decls.iter().find(|d| d.name == n).expect(n);
        assert!(d.errors.is_empty(), "{n}: {:?}", d.errors);
    }
}

/// A flat `elim` expression is the eliminator, placed directly, and nothing checks it against its text (matches §12,
/// `oracle::place_directly`). What that code is trusted for is pinned here on the honest code, at types where the kernel's typing
/// could not tell a mistake: the right constructor's case, field, hypothesis, field against its own hypothesis, and scrutinee.
#[test]
fn a_flat_elim_is_placed_as_it_is_written() {
    let src = format!(
        "{NAT}
data P : Type 0 where
  mk : Bool → Bool → P
data T : Type 0 where
  leaf : T
  node : T → T → T
abbrev not : Bool → Bool
not true = false
not false = true
abbrev con : Bool → ℕ
con b = elim b [ false ↦ suc zero | true ↦ zero ]
abbrev conT : ℕ
conT = con true
abbrev field : P → Bool
field p = elim p [ mk a b ↦ a ]
abbrev fieldV : Bool
fieldV = field (mk true false)
abbrev hyp : T → ℕ
hyp t = elim t [ leaf ↦ zero | node (a → ha) (b → hb) ↦ suc ha ]
abbrev hypV : ℕ
hypV = hyp (node (node leaf leaf) leaf)
abbrev own : ℕ → ℕ → ℕ
own m n = elim n [ zero ↦ m | suc (k → h) ↦ k ]
abbrev ownV : ℕ
ownV = own (suc (suc (suc zero))) (suc (suc zero))
abbrev scr : Bool → Bool → ℕ
scr a b = elim b [ true ↦ zero | false ↦ suc zero ]
abbrev scrV : ℕ
scrV = scr true false
abbrev cmp : Bool → ℕ
cmp a = elim (not a) [ true ↦ zero | false ↦ suc zero ]
abbrev cmpV : ℕ
cmpV = cmp true
"
    );
    for (name, value) in [
        ("conT", "zero"),
        ("fieldV", "true"),
        ("hypV", "suc (suc zero)"),
        ("ownV", "suc zero"),
        ("scrV", "suc zero"),
        ("cmpV", "suc zero"),
    ] {
        assert_eq!(nf(&src, name), value, "{name}");
    }
}

/// In a case's body a name of the context means the context's entry, whichever way the expression goes (matches §12.4): with a named
/// hypothesis the expression runs at other indices than the one it stands at, and an index variable's name must not follow them.
#[test]
fn a_name_of_the_context_means_the_same_in_a_flat_elim_and_a_compiled_one() {
    let src = format!(
        "{NAT}{VEC}
abbrev flat : (n : ℕ) → Vec ℕ n → ℕ
flat n v = elim v as (λ _ _. ℕ) [ nil ↦ n | cons y (ys → ih) ↦ ih ]
abbrev comp : (n : ℕ) → Vec ℕ n → ℕ
comp n v = elim v as (λ _ _. ℕ) [ nil ↦ n | cons zero (ys → ih) ↦ ih | cons (suc k) (ys → ih) ↦ ih ]
abbrev two : Vec ℕ (suc (suc zero))
two = cons {{n = suc zero}} zero (cons {{n = zero}} zero nil)
abbrev a : ℕ
a = flat (suc (suc zero)) two
abbrev b : ℕ
b = comp (suc (suc zero)) two
"
    );
    assert_eq!(nf(&src, "a"), "suc (suc zero)");
    assert_eq!(nf(&src, "b"), "suc (suc zero)");
}

/// A case's body is elaborated under the enclosing clause's own leaf (matches §12), so a sibling of a `mutual` block can be called in it.
#[test]
fn a_sibling_is_called_inside_a_case_of_an_elim_expression() {
    let src = format!(
        "{NAT}
abbrev add : ℕ → ℕ → ℕ
add zero n = n
add (suc m) n = suc (add m n)
mutual
  data Tree : Type 0 where
    tn : ℕ → Forest → Tree
  data Forest : Type 0 where
    fnil : Forest
    fcons : Tree → Forest → Forest
abbrev mutual
  sizeT : Tree → Bool → ℕ
  sizeT (tn n f) b = elim b [ true ↦ suc (sizeF f) | false ↦ n ]
  sizeF : Forest → ℕ
  sizeF fnil = zero
  sizeF (fcons t r) = add (sizeT t true) (elim r [ fnil ↦ zero | fcons _ _ ↦ sizeF r ])
abbrev three : ℕ
three = sizeT (tn zero (fcons (tn zero fnil) (fcons (tn zero fnil) fnil))) true
"
    );
    assert_eq!(nf(&src, "three"), "suc (suc (suc zero))");
}

/// An empty `elim` is typed at every motive: the kernel's word that the matched type is empty, where the compiler refutes each
/// constructor by its index.
#[test]
fn an_empty_elim_is_typed_at_every_motive() {
    let src = format!(
        "{NAT}data Fin : ℕ → Type 0 where\n  fz : {{n : ℕ}} → Fin (suc n)\n  fs : {{n : ℕ}} → Fin n → Fin (suc n)\nabbrev no : Fin zero → Bool\nno x = elim x [ ]\nabbrev yes : Fin (suc zero) → Bool\nyes x = elim x [ ]\n"
    );
    let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let decl = |n: &str| c.decls.iter().find(|d| d.name == n).expect(n);
    assert!(decl("no").errors.is_empty(), "{:?}", decl("no").errors);
    assert_eq!(decl("yes").errors[0].kind.name(), "MissingCases");
}

#[test]
fn nested_patterns_inside_an_elim_split_over_its_own_binders() {
    // a nested constructor pattern inside an `elim` expression is a split over what
    // the expression itself bound: the enclosing case's fields (the outer `cons`'s length) are
    // solved per inner case as in the clause form — in a bare `elim`, under `as` on a named variable, on a
    // sibling field and on a λ-bound scrutinee, and at a constructor's own field. Where an inner pattern would solve
    // what is bound OUTSIDE the expression, the match is written by clauses
    let v3 = "abbrev v3 : Vec ℕ (suc (suc (suc zero)))\nv3 = cons {n = suc (suc zero)} (suc zero) (cons {n = suc zero} (suc (suc zero)) (cons {n = zero} (suc (suc (suc zero))) nil))\n";
    let src = format!(
        "{NAT}{VEC}{v3}
abbrev g : {{A : Type 0}} {{n : ℕ}} → Vec A n → ℕ
g v = elim v as (λ _ _. ℕ) [ nil ↦ zero | cons y nil ↦ suc zero | cons y (cons z zs) ↦ suc (suc zero) ]

abbrev f : {{A : Type 0}} {{n : ℕ}} → Vec A n → ℕ
f = elim [ nil ↦ zero | cons y nil ↦ suc zero | cons y (cons z zs) ↦ suc (suc zero) ]

abbrev f2 : {{A : Type 0}} {{n : ℕ}} → Vec A n → ℕ
f2 nil = zero
f2 (cons x xs) = elim xs as (λ _ _. ℕ) [ nil ↦ suc zero | cons y nil ↦ suc (suc zero) | cons y (cons z zs) ↦ zero ]

abbrev g2 : (A : Type 0) → (k : ℕ) → Vec A k → ℕ
g2 = λ A k u. elim u as (λ _ _. ℕ) [ nil ↦ zero | cons y nil ↦ suc zero | cons y (cons z zs) ↦ suc (suc zero) ]

data BoxS : Type 0 where
  bs : (m : ℕ) → Vec ℕ (suc m) → BoxS
abbrev sec2 : (n : ℕ) → Vec ℕ (suc n) → ℕ
sec2 n (cons y nil) = y
sec2 n (cons y (cons z zs)) = z
abbrev sec3 : BoxS → ℕ
sec3 (bs n (cons y nil)) = y
sec3 (bs n (cons y (cons z zs))) = z
abbrev sec4 : BoxS → ℕ
sec4 b = elim b [ bs n (cons y nil) ↦ y | bs n (cons y (cons z zs)) ↦ z ]

abbrev sec : {{A : Type 0}} {{n : ℕ}} → (v : Vec A (suc (suc n))) → ℕ
sec {{A}} {{n}} v = elim v as (λ k w. ℕ) [ cons x (cons y ys) ↦ suc zero | cons x nil ↦ zero | nil ↦ zero ]

data W3 (n : ℕ) : Type 0 where
  w3 : Vec ℕ n → W3 n
abbrev fl : (k : ℕ) → W3 k → ℕ
fl k (w3 nil) = zero
fl k (w3 (cons y ys)) = y

data T : ℕ → Type 0 where
  leaf : T zero
  node : {{m : ℕ}} → (k : ℕ) → Vec ℕ k → T (suc m)
abbrev gt : {{m : ℕ}} → T (suc m) → ℕ
gt t = elim t [ node k nil ↦ zero | node k (cons x xs) ↦ x ]

abbrev r : Vec ℕ (suc (suc (suc (suc (suc zero)))))
r = cons {{n = suc (suc (suc (suc zero)))}} (g {{A = ℕ}} {{n = suc (suc (suc zero))}} v3) (cons {{n = suc (suc (suc zero))}} (f {{A = ℕ}} {{n = suc (suc (suc zero))}} v3) (cons {{n = suc (suc zero)}} (f2 {{A = ℕ}} {{n = suc (suc (suc zero))}} v3) (cons {{n = suc zero}} (sec2 (suc (suc zero)) v3) (cons {{n = zero}} (sec3 (bs (suc (suc zero)) v3)) nil))))
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    assert!(
        c.accepted(),
        "{:#?}",
        c.decls
            .iter()
            .filter(|d| !d.errors.is_empty())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        nf(&src, "r"),
        "cons {n = suc (suc (suc (suc zero)))} (suc (suc zero)) (cons {n = suc (suc (suc zero))} (suc (suc zero)) (cons {n = suc (suc zero)} zero (cons {n = suc zero} (suc (suc zero)) (cons {n = zero} (suc (suc zero)) nil))))"
    );
}

#[test]
fn an_argument_of_an_empty_indexed_family_is_split_by_an_absurd_clause() {
    // an absurd clause at an INDEXED family with no constructor, at variable indices and at others (matches §4.8).
    let src = format!(
        "{NAT}
data E0 (a : ℕ) : ℕ → Type 0 where
abbrev hb : Bool → (n : ℕ) → E0 zero n → Bool
hb true n e = true
hb false n e = elim e [ ]
abbrev hc : Bool → (n : ℕ) → E0 zero (suc n) → Bool
hc true n e = true
hc false n e = elim e [ ]
data Bot : Type 0 where
abbrev h : Bool → E0 (suc zero) (suc zero) → Bot
h true e = elim e [ ]
h false e = elim e [ ]
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    assert!(
        c.accepted(),
        "{:#?}",
        c.decls
            .iter()
            .filter(|d| !d.errors.is_empty())
            .collect::<Vec<_>>()
    );
}

#[test]
fn review_pins_for_elim_expressions() {
    let v3 = "abbrev v3 : Vec ℕ (suc (suc (suc zero)))\nv3 = cons {n = suc (suc zero)} (suc zero) (cons {n = suc zero} (suc (suc zero)) (cons {n = zero} (suc (suc (suc zero))) nil))\n";
    // three patterns deep in a LOCAL elim, a field solved by an inner split's equations
    // and NAMED in the body denotes its current solution,
    // as in the clause form — under `as`, on a named variable and on a
    // compound scrutinee
    let cases = "[ nil ↦ nil | cons {n = m} y nil ↦ cons {n = m} y nil | cons {n = m} y (cons {n = k} z nil) ↦ cons {n = m} y (cons {n = k} z nil) | cons {n = m} y (cons {n = k} z (cons {n = j} w ws)) ↦ cons {n = m} y (cons {n = k} z (cons {n = j} w ws)) ]";
    let src = format!(
        "{NAT}{VEC}{v3}
abbrev idv : {{n : ℕ}} → Vec ℕ n → Vec ℕ n
idv v = v
abbrev idA : (n : ℕ) → Vec ℕ n → Vec ℕ n
idA n v = elim v as (λ i u. Vec ℕ i) {cases}
abbrev idK : (n : ℕ) → Vec ℕ n → Vec ℕ n
idK n v = elim (idv {{n = n}} v) as (λ i u. Vec ℕ i) {cases}
abbrev r : Vec ℕ (suc (suc (suc zero)))
r = idA (suc (suc (suc zero))) (idK (suc (suc (suc zero))) v3)
"
    );
    assert_eq!(
        nf(&src, "r"),
        "cons {n = suc (suc zero)} (suc zero) (cons {n = suc zero} (suc (suc zero)) (cons {n = zero} (suc (suc (suc zero))) nil))"
    );
}

#[test]
fn an_elim_at_an_index_that_is_a_recursive_calls_value_means_the_same_compiled_and_as_written() {
    // While a function is compiled its recursive calls are induction hypotheses, that is variables; as written they are applications. An `elim`
    // in a body solves nothing that is bound outside it (matches §12), so it takes one form at both, and has one verdict.
    let src = format!(
        "{NAT}{VEC}
data F3 : ℕ → Type 0 where
  fc : {{n : ℕ}} → F3 n
abbrev f : {{n : ℕ}} → Vec ((k : ℕ) → F3 k) n → ℕ
f nil = zero
f (cons x xs) = elim (x (f xs)) [ fc ↦ suc (f xs) ]

data F2 : ℕ → Type 0 where
  fa : {{n : ℕ}} → F2 n
  fb : {{n : ℕ}} → F2 (suc n)
abbrev gz : (k : ℕ) → F2 k
gz k = fa {{n = k}}
abbrev g : {{n : ℕ}} → Vec ℕ n → ℕ
g nil = zero
g (cons x xs) = elim (gz (g xs)) [ fa ↦ suc (g xs) | fb ↦ zero ]

data Q : ℕ → Type 0 where
  qa : (k : ℕ) → Q k
  q1 : Q (suc zero)
abbrev mk : (k : ℕ) → Q k
mk k = qa k
abbrev fa1 : ℕ → ℕ
fa1 zero = zero
fa1 (suc zero) = elim (mk (fa1 zero)) [ qa k ↦ suc k | q1 ↦ suc zero ]
fa1 (suc (suc m)) = suc (fa1 (suc m))
abbrev f7 : ((a k : ℕ) → Vec (Q a) k) → {{n : ℕ}} → Vec Bool n → ℕ
f7 mkv nil = zero
f7 mkv (cons {{n = m}} x xs) = elim (mkv (f7 mkv xs) m) [ nil ↦ zero | cons y ys ↦ suc zero ]

data W : ℕ → Type 0 where
  w0 : W zero
  ws : {{m : ℕ}} → W m → ((k : ℕ) → Q k) → W (suc m)
abbrev cnt : (n : ℕ) → W n → ℕ
cnt n w0 = zero
cnt n (ws {{m}} x mk) = elim (mk (cnt m x)) [ qa k ↦ suc k | q1 ↦ zero ]
abbrev cnt2 : (n : ℕ) → W n → ℕ
cnt2 n w0 = zero
cnt2 n (ws {{m}} x mk) = let u : Q (cnt2 m x) = mk (cnt2 m x) in elim u [ qa k ↦ suc k | q1 ↦ zero ]
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let verdicts = ["f", "g", "fa1", "f7", "cnt", "cnt2"].map(|n| {
        let d = c.decls.iter().find(|d| d.name == n).expect(n);
        d.errors.first().map(|e| e.kind.name())
    });
    let stuck = || Some("IndexEquationNotSolved".to_string());
    assert_eq!(
        verdicts,
        [None, stuck(), stuck(), stuck(), stuck(), stuck()]
    );
    // a call's value elsewhere in a type is no trouble, nor is the same match made by clauses
    let fine = format!(
        "{NAT}{VEC}
data Id' (A : Type 0) (a : A) : A → Type 0 where
  refl' : Id' A a a
abbrev myrefl : (a : ℕ) → Id' ℕ a a
myrefl a = refl'
abbrev pick : (a b : ℕ) → Id' ℕ a b → ℕ
pick a b p = a
abbrev m : {{n : ℕ}} → Vec ℕ n → ℕ
m nil = zero
m (cons x xs) = suc (pick (m xs) (m xs) (myrefl (m xs)))
data Q : ℕ → Type 0 where
  qa : (k : ℕ) → Q k
  q1 : Q (suc zero)
abbrev mk : (k : ℕ) → Q k
mk k = qa k
abbrev at : (j : ℕ) → Q j → ℕ
at j (qa k) = suc k
at j q1 = zero
abbrev fd1 : ℕ → ℕ → ℕ
fd1 zero y = y
fd1 (suc zero) y = at (fd1 zero y) (mk (fd1 zero y))
fd1 (suc (suc m)) y = suc (fd1 (suc m) y)
abbrev r : Vec ℕ (suc (suc zero))
r = cons {{n = suc zero}} (m {{n = suc (suc zero)}} (cons {{n = suc zero}} zero (cons {{n = zero}} zero nil))) (cons {{n = zero}} (fd1 (suc zero) (suc (suc zero))) nil)
"
    );
    assert_eq!(
        nf(&fine, "r"),
        "cons {n = suc zero} (suc (suc zero)) (cons {n = zero} (suc (suc (suc zero))) nil)"
    );
}

/// An `elim` on something whose type has an index that is no variable is made by index equations. The compiled term that a refusal shows pastes back, and is read as the same term: the
/// refusal of the pasted text is the same to the letter. So whatever the scrutinee is: an application, a projection, a definition, a variable, or what a bare `elim` is applied to.
#[test]
fn the_compiled_elim_that_a_refusal_shows_pastes_back() {
    let refusal = |index: &str| {
        let text = format!(
            "{NAT}data Q : ℕ → Type 0 where\n  q : (k : ℕ) → Q k\n\nqq : Q (suc zero)\nqq = q (suc zero)\n\n\
             bad : (mk : (k : ℕ) → Q k) (r : Q (suc zero) × ℕ) (v : Q (suc zero)) → Prim.Id ℕ ({index}) zero\nbad mk r v = Prim.refl\n"
        );
        first_error(&text, "bad")
    };
    for written in [
        "elim (mk (suc zero)) [ q k ↦ suc k ]",
        "elim r.0 [ q k ↦ suc k ]",
        "elim qq [ q k ↦ suc k ]",
        "let g : Q (suc zero) → ℕ = elim [ q k ↦ suc k ] in g (mk (suc zero))",
        "let g : (w : Q (suc zero)) → ℕ = elim [ q k ↦ suc k ] in g (mk (suc zero))",
        "elim v [ q k ↦ suc k ]",
    ] {
        let (kind, said) = refusal(written);
        assert_eq!(kind, "TypeMismatch", "{written}: {said}");
        let shown = said.split('`').nth(3).expect("the index");
        assert_eq!(refusal(shown), (kind, said.clone()), "{written}");
    }
}

/// An `elim` whose cases have a constructor pattern at what is no data type: at the scrutinee, which is no variable; at a field; at the value that a bare `elim` matches.
#[test]
fn a_constructor_pattern_at_no_data_type_is_refused_in_an_elims_cases() {
    let text = format!(
        "{NAT}data B : Type 0 where\n  bb : (ℕ → ℕ) → B\n\n\
         at-it : (ℕ → ℕ → ℕ) → ℕ\nat-it mk = elim (mk (suc zero)) [ zero ↦ zero | suc n ↦ n ]\n\n\
         in-it : (ℕ → B) → ℕ\nin-it mk = elim (mk (suc zero)) [ bb zero ↦ zero | bb (suc n) ↦ n ]\n\n\
         unnamed : (ℕ → ℕ → ℕ) → ℕ\nunnamed mk = (let g : (ℕ → ℕ) → ℕ = elim [ zero ↦ zero | suc n ↦ n ] in g) (mk zero)\n\n\
         named : (ℕ → ℕ → ℕ) → ℕ\nnamed mk = (let g : (u : ℕ → ℕ) → ℕ = elim [ zero ↦ zero | suc n ↦ n ] in g) (mk zero)\n\n\
         long : (ℕ → ℕ → ℕ) → ℕ\nlong mk = elim (mk (suc (suc (suc (suc (suc (suc (suc zero)))))))) [ zero ↦ zero | suc n ↦ n ]\n"
    );
    for name in ["at-it", "in-it", "long"] {
        let (kind, said) = first_error(&text, name);
        assert_eq!(kind, "ExpectedDataType", "{said}");
    }
    // (a bare `elim` is refused for the type that is expected of it)
    for name in ["unnamed", "named"] {
        let (kind, said) = first_error(&text, name);
        assert_eq!(kind, "ExpectedFunctionType", "{said}");
        assert!(
            said.contains("and that argument's type, `ℕ → ℕ`, is a function type"),
            "{said}"
        );
    }
}

#[test]
fn in_the_cases_of_a_local_elim_an_index_variable_is_still_the_contexts() {
    // a local elim's motive binds an index of its own: in the cases `k` is still the context's
    // variable (matches §12.2) — `fz {{n = k}}` does not fit the nil case's goal
    // `Fin (suc zero)`, `fz {{n = zero}}` does
    let fin = "data Fin : ℕ → Type 0 where\n  fz : {n : ℕ} → Fin (suc n)\n  fs : {n : ℕ} → Fin n → Fin (suc n)\n";
    let src = format!(
        "{NAT}{VEC}{fin}abbrev g : (A : Type 0) → (k : ℕ) → Vec A k → Fin (suc k)\ng = λ A k u. elim u as (λ k' _. Fin (suc k')) [ nil ↦ fz {{n = zero}} | cons {{n = m}} _ _ ↦ fz {{n = suc m}} ]\n"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    assert!(c.accepted(), "{:?}", c.decls);
    let src = format!(
        "{NAT}{VEC}{fin}abbrev g : (A : Type 0) → (k : ℕ) → Vec A k → Fin (suc k)\ng = λ A k u. elim u as (λ k' _. Fin (suc k')) [ nil ↦ fz {{n = k}} | cons {{n = m}} _ _ ↦ fz {{n = suc m}} ]\n"
    );
    let (kind, msg) = first_error(&src, "g");
    assert!(
        kind == "IndexMismatch" || kind == "TypeMismatch",
        "{kind}: {msg}"
    );
    // recursion through the enclosing CLAUSE split from inside a nested case of a local elim
    let src = format!(
        "{NAT}{VEC}
abbrev f : {{A : Type 0}} {{n : ℕ}} → Vec A n → ℕ
f nil = zero
f (cons x xs) = elim xs as (λ _ _. ℕ) [ nil ↦ suc (f xs) | cons y nil ↦ suc (f xs) | cons y (cons z zs) ↦ suc (f xs) ]
abbrev t : ℕ
t = f {{A = ℕ}} {{n = suc (suc (suc zero))}} (cons {{n = suc (suc zero)}} zero (cons {{n = suc zero}} zero (cons {{n = zero}} zero nil)))
"
    );
    assert_eq!(nf(&src, "t"), "suc (suc (suc zero))");
}

#[test]
fn a_structural_calls_matched_argument_is_a_checked_term() {
    // the argument a structural call is matched by is elaborated and compared with the
    // node's instance, so a named field the constructor lacks, one given twice, or one after the
    // explicit arguments is the error it is anywhere — not silently the hypothesis
    // (the implicit field is the index, so that it is determined at its declaration, §4.11)
    let t = "data T : ℕ → Type 0 where\n  leaf : T zero\n  node : {k : ℕ} → T k → T (suc k)\n";
    let ok = format!(
        "{NAT}{t}abbrev d0 : {{n : ℕ}} → T n → ℕ\nd0 leaf = zero\nd0 (node {{k = k}} leaf) = suc zero\nd0 (node {{k = k}} (node {{k = j}} t)) = suc (d0 (node {{k = j}} t))\n"
    );
    let c = crate::session::check_file(&ok, antt_terms::StackBudget::UNLIMITED);
    assert!(c.accepted(), "{:?}", c.decls);
    for bad in [
        "d (node {k = j} {bogus = leaf} t)",
        "d (node {k = zero} {k = j} t)",
        "d (node t {k = j})",
    ] {
        let src = format!(
            "{NAT}{t}abbrev d : {{n : ℕ}} → T n → ℕ\nd leaf = zero\nd (node {{k = k}} leaf) = suc zero\nd (node {{k = k}} (node {{k = j}} t)) = suc ({bad})\n"
        );
        let (kind, msg) = first_error(&src, "d");
        assert_eq!(kind, "TypeMismatch", "{bad}: {msg}");
    }
}

#[test]
fn a_goal_in_an_absurd_clauses_block_shows_live_binders_only() {
    let src = format!(
        "{NAT}data Fin : ℕ → Type 0 where\n  fz : {{n : ℕ}} → Fin (suc n)\n\nf : (n : ℕ) → Fin n → ℕ\nf zero i = elim i [ ]\n  where\n    e : ℕ\n    e = ?h\nf (suc n) i = zero\n"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let f = c.decls.iter().find(|d| d.name == "f").expect("reported");
    assert_eq!(f.goals[0].context_text(), "i : Fin 0");
}

#[test]
fn goal_contexts_under_matches_show_live_binders_only() {
    // (matches §20.7a) a hole's context under the clause compiler lists the
    // LIVE binders only, shows a named index variable the match determined or solved as a
    // definition with its value, names binders as the SURFACE scope has them — what the body can
    // write keeps its name exactly, the rest is primed around it and marked — and uses one naming
    // for the lines, the goal, the `given` clause and the probe
    let fin = "data Fin : ℕ → Type 0 where\n  fz : {n : ℕ} → Fin (suc n)\n  fs : {n : ℕ} → Fin n → Fin (suc n)\n";
    let src = format!(
        "{NAT}{VEC}{fin}
abbrev hd : {{A : Type 0}} → (n : ℕ) → Vec A n → A → A
hd n nil d = {{! !}}
hd n (cons {{n = k}} x xs) d = {{! !}}

abbrev vlast : {{A : Type 0}} {{n : ℕ}} → Vec A (suc n) → A
vlast = elim [ cons {{n = k}} x xs ↦ {{! !}} ]

data D : ℕ → Type 0 where
  d0 : D (suc zero)
  ds : {{m : ℕ}} → D (suc m) → D (suc (suc m))
abbrev depth : (n : ℕ) → D (suc n) → ℕ
depth n d0 = zero
depth n (ds {{m}} x) = {{! !}}

data W : ℕ → Type 0 where
  w : (m : ℕ) → W m
abbrev f4 : (n : ℕ) → Vec ℕ n → W n
f4 n nil = w n
f4 n (cons a u) = {{! !}}

abbrev up : {{n : ℕ}} → Fin n → Fin (suc n)
up fz = fz
up (fs i) = {{! i !}}

abbrev len : {{A : Type 0}} {{n : ℕ}} → Vec A n → ℕ
len = elim [ nil ↦ {{! !}} | cons x xs ↦ zero ]

abbrev sh : ℕ → ℕ → ℕ
sh x y = elim y [ zero ↦ x | suc x ↦ {{! x !}} ]
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let goals = |name: &str| {
        c.decls
            .iter()
            .find(|d| d.name == name)
            .expect(name)
            .goals
            .iter()
            .map(|g| {
                (
                    g.context_text(),
                    g.goal_text(),
                    g.probe_error().map(str::to_string),
                )
            })
            .collect::<Vec<_>>()
    };
    // rule 2: the determined index (named `n` by the clause) as a definition, the matched vector
    // gone, the hypothesis (which no name reaches) not listed; the unwritten implicit keeps its name, marked unwritable
    let hd = goals("hd");
    assert_eq!(
        hd[0].0, "A : Type 0  (not in scope)\nd : A\nn ≔ 0 : ℕ",
        "{}",
        hd[0].0
    );
    assert_eq!(
        hd[1].0, "A : Type 0  (not in scope)\nk : ℕ\nx : A\nxs : Vec A k\nd : A\nn ≔ suc k : ℕ",
        "{}",
        hd[1].0
    );
    // rule 3 in a chain: none of the unifier's binders (e1, e2, q1, α, re-bound copies); the
    // implicit that solves the field `k` goes by that name
    let vl = goals("vlast");
    assert!(
        vl[0].0 == "A : Type 0  (not in scope)\nx : A\nk : ℕ\nxs : Vec A k"
            && !vl[0].0.contains("e2")
            && !vl[0].0.contains('α'),
        "{}",
        vl[0].0
    );
    assert_eq!(vl[0].1, "A");
    // rule 3 by clauses: the argument the clause names `n`, solved through the equations
    let dp = goals("depth");
    assert!(
        dp[0].0 == "m : ℕ\nx : D (suc m)\nn ≔ suc m : ℕ",
        "{}",
        dp[0].0
    );
    // a constructor's implicit field named like the user's argument takes the prime; the user's
    // `n` is `n`, in its line and in the goal
    let f4 = goals("f4");
    assert_eq!(
        f4[0].0, "n' : ℕ  (not in scope)\na : ℕ\nu : Vec ℕ n'\nn ≔ suc n' : ℕ",
        "{}",
        f4[0].0
    );
    assert_eq!(f4[0].1, "W (suc n')");
    // the probe speaks the same names as the lines
    let up = goals("up");
    assert!(up[0].0.ends_with("\ni : Fin n'"), "{}", up[0].0);
    assert_eq!(up[0].1, "Fin (suc (suc n'))");
    assert!(
        up[0]
            .2
            .as_deref()
            // (and says which of them the text does not name)
            .is_some_and(|p| p.contains("but this has type `Fin n'` — `n'` is not in scope here, ")),
        "{:?}",
        up[0].2
    );
    // a chain's adopted implicits are its own binders: the index the nil case determined is not
    // listed a second time as it stood before
    let len = goals("len");
    assert_eq!(len[0].0, "A : Type 0  (not in scope)", "{}", len[0].0);
    // shadowing follows the surface: the `x` the hole can write is `x`, the outer one is
    // primed; the matched `y` is listed saying what it is here
    let sh = goals("sh");
    assert!(
        sh[0]
            .0
            .starts_with("x' : ℕ  (not in scope: a nearer `x` hides it; bind that one under another name)\ny : ℕ  (matched by the enclosing `elim y`")
            && sh[0].0.ends_with("\nx : ℕ"),
        "{}",
        sh[0].0
    );
    // a hypothesis the ENCLOSING case named stays listed inside a nested `elim` (it is in scope)
    let src = format!(
        "{NAT}{VEC}abbrev vsum : {{n : ℕ}} → Vec ℕ n → ℕ\nvsum = elim [ nil ↦ zero | cons x (xs → h) ↦ elim xs as (λ _ _. ℕ) [ nil ↦ {{! h !}} | cons y (ys → h2) ↦ zero ] ]\n"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let d = c.decls.iter().find(|d| d.name == "vsum").expect("vsum");
    assert!(
        d.goals[0].context_text().ends_with("\nh : ℕ"),
        "{}",
        d.goals[0].context_text()
    );
    // a `_` pattern names nothing: its binder keeps the signature's name, unwritable
    let src = format!(
        "{NAT}abbrev t1 : (n : ℕ) → (m : ℕ) → ℕ\nt1 _ zero = {{! !}}\nt1 _ (suc k) = zero\n"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let d = c.decls.iter().find(|d| d.name == "t1").expect("t1");
    assert_eq!(d.goals[0].context_text(), "n : ℕ  (not in scope)");
    // a local named like a global keeps its name, and the global that it hides is written whole
    let src = format!(
        "{NAT}{VEC}abbrev two : ℕ\ntwo = suc (suc zero)\nabbrev k1 : (m : ℕ) → Vec ℕ two → Vec ℕ two\nk1 two v = {{! v !}}\n"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let d = c.decls.iter().find(|d| d.name == "k1").expect("k1");
    assert!(
        d.goals[0].context_text().starts_with("two : ℕ\n")
            && (d.goals[0].context_text()).ends_with(&format!("\nv : Vec ℕ {}", super::own("two"))),
        "{}",
        d.goals[0].context_text()
    );
}

#[test]
fn goal_contexts_lets_and_faces() {
    // a user's `let` shows its value as written, never normalized for display (a 2^20-deep
    // numeral here); a `given` clause is printed by the goal's names
    let src = format!(
        "{NAT}infixl 6 ◌+◌
abbrev ◌+◌ : ℕ → ℕ → ℕ
zero + m = m
suc k + m = suc (k + m)
abbrev dbl : ℕ → ℕ
dbl zero = zero
dbl (suc n) = suc (suc (dbl n))
abbrev pow : ℕ → ℕ
pow zero = suc zero
pow (suc n) = dbl (pow n)
abbrev twenty : ℕ
twenty = pow (suc (suc (suc (suc zero)))) + suc (suc (suc (suc zero)))
abbrev big : ℕ → ℕ
big x = let b : ℕ = pow twenty + x in {{! !}}

data S¹ : Type 0 where
  base : S¹
  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]
abbrev gv : (i : ℕ) → (k : 𝕀) → S¹ [ ]
gv zero = λ i. hcom 0 1 base [ i = 0 ↦ j. {{! !}} | i = 1 ↦ j. base ]
gv (suc m) = λ i. base
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let context = |name: &str| {
        let d = c.decls.iter().find(|d| d.name == name).expect(name);
        d.goals[0].context_text().clone()
    };
    assert_eq!(context("big"), "x : ℕ\nb ≔ pow twenty + x : ℕ");
    // a chain of lets is shown as written, each by the earlier names (no inlining)
    let src2 = format!(
        "{NAT}infixl 6 ◌+◌\nabbrev ◌+◌ : ℕ → ℕ → ℕ\nzero + m = m\nsuc k + m = suc (k + m)\nabbrev lets : ℕ → ℕ\nlets x = let a0 : ℕ = suc x in let a1 : ℕ = a0 + a0 in let a2 : ℕ = a1 + a1 in {{! a2 !}}\n"
    );
    let c2 = crate::session::check_file(&src2, antt_terms::StackBudget::UNLIMITED);
    let d = c2.decls.iter().find(|d| d.name == "lets").expect("lets");
    assert_eq!(
        d.goals[0].context_text(),
        "x : ℕ\na0 ≔ suc x : ℕ\na1 ≔ a0 + a0 : ℕ\na2 ≔ a1 + a1 : ℕ"
    );
    // (the assumed face written variable-first, as faces are declared; the tube must meet the cap
    // `base` at `j = 0`, its boundary)
    assert_eq!(
        context("gv"),
        "i : 𝕀\nj : 𝕀\ngiven i = 0\nboundary j = 0 ↦ base"
    );
}

/// The term is the same whether a level is written, left blank, or a parameter that is instantiated later.
#[test]
fn a_match_does_not_turn_on_a_level() {
    const PAIRS: &str = "data At {ℓ} : Type ℓ where
  at : At

data Two {ℓ} : Type ℓ where
  yes no : Two

data Big : Type 1 where
  leaf : Big
  node : Big → Big

data Same : Big → Big → Type 1 where
  same : (x : Big) → Same x x

one {ℓ} : At {ℓ} → ℕ
one x = zero

both {ℓ} : At {ℓ} → At {ℓ} → ℕ
both x y = zero

refuted {ℓ} : (Id (Two {ℓ}) yes no → ℕ) → At {ℓ} → ℕ
refuted f x = zero

mod _ (a0 : At {0}) (a1 : At {1}) (e : Same leaf (node leaf)) (d : Same (node leaf) (node leaf)) where
  by_a_later_argument : Id ℕ (both (elim e [ ]) a1) (both {1} (elim e [ ]) a1)
  by_a_later_argument = refl

  at_one_constructor
    : Id ℕ (both (elim d [ same x ↦ at ]) a1) (both {1} (elim d [ same x ↦ at ]) a1)
  at_one_constructor = refl

  by_the_case : Id ℕ (one (elim d [ same x ↦ a1 ])) (one {1} (elim d [ same x ↦ a1 ]))
  by_the_case = refl

  by_the_body
    : Id ℕ (let x : At = elim e [ ] in both x a1) (let x : At {1} = elim e [ ] in both x a1)
  by_the_body = refl

  of_the_index : Id ℕ (refuted (λ q. elim q [ ]) a0) (refuted {0} (λ q. elim q [ ]) a0)
  of_the_index = refl

abbrev at_any {ℓ} : Id (Two {ℓ}) yes no → ℕ
at_any q = elim q [ ]

abbrev at_zero : Id (Two {0}) yes no → ℕ
at_zero q = elim q [ ]

an_instance : (q : Id (Two {0}) yes no) → Id ℕ (at_any {0} q) (at_zero q)
an_instance q = refl

abbrev into_any {ℓ} : Same (node leaf) (node leaf) → At {ℓ}
into_any (same x) = at

abbrev into_one : Same (node leaf) (node leaf) → At {1}
into_one (same x) = at

an_instance_of_the_goal
  : (d : Same (node leaf) (node leaf)) → Id (At {1}) (into_any {1} d) (into_one d)
an_instance_of_the_goal d = refl
";
    antt_terms::with_large_stack(|_| {
        let src = format!("{NAT}{PAIRS}");
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        for d in &c.decls {
            let admitted = d.status == crate::session::Status::Admitted;
            assert!(admitted, "{}: {:?}", d.name, d.errors);
        }
    });
}

const CIRCLE: &str = "data S¹ : Type 0 where\n  base : S¹\n  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]\nabbrev Path {ℓ} : (A : Type ℓ) → A → A → Type ℓ\nPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n";

#[test]
fn path_constructor_cases_in_elim() {
    // a path constructor's case binds its dimensions after its fields and is a cube over them;
    // the kernel's method type prescribes its faces (the boundary's eliminations)
    let src = format!(
        "{NAT}{CIRCLE}
abbrev const : S¹ → ℕ
const = elim [ base ↦ zero | loop i ↦ zero ]
abbrev idS : S¹ → S¹
idS = elim [ base ↦ base | loop i ↦ loop i ]
abbrev at0 : S¹
at0 = idS (loop 0)
abbrev line : (i : 𝕀) → S¹
line i = idS (loop i)

data T² : Type 0 where
  pt : T²
  p : (i : 𝕀) → T² [ i = 0 ↦ pt | i = 1 ↦ pt ]
  q : (i : 𝕀) → T² [ i = 0 ↦ pt | i = 1 ↦ pt ]
  surf : (i j : 𝕀) → T² [ i = 0 ↦ q j | i = 1 ↦ q j | j = 0 ↦ p i | j = 1 ↦ p i ]
abbrev toS : T² → S¹
toS = elim [ pt ↦ base | p i ↦ loop i | q _ ↦ base | surf i j ↦ loop i ]

data Tr (A : Type 0) : Type 0 where
  inc : A → Tr A
  squash : (x y : Tr A) → (i : 𝕀) → Tr A [ i = 0 ↦ x | i = 1 ↦ y ]
abbrev rec : (A P : Type 0) → ((u v : P) → Path {{0}} P u v) → (A → P) → Tr A → P
rec A P prop f = elim [ inc a ↦ f a | squash (x → hx) (y → hy) i ↦ prop hx hy i ]

abbrev loopy : (s : S¹) → Path {{0}} S¹ s s
loopy = elim [ base ↦ λ _. base | loop i ↦ λ _. loop i ]

data Wrap : Type 0 where
  w : S¹ → ℕ → Wrap
abbrev unwrap : Wrap → ℕ
unwrap = elim [ w base n ↦ n | w (loop i) n ↦ n ]

data V2 : ℕ → Type 0 where
  vn : V2 zero
  vc : (n : ℕ) → S¹ → V2 n → V2 (suc n)
abbrev hdS : V2 (suc zero) → S¹
hdS = elim [ vc n base xs ↦ base | vc n (loop i) xs ↦ loop i ]
abbrev u : S¹
u = hdS (vc zero (loop 0) vn)
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    assert!(
        c.accepted(),
        "{:?}",
        c.decls
            .iter()
            .filter(|d| !d.errors.is_empty())
            .collect::<Vec<_>>()
    );
    assert_eq!(nf(&src, "at0"), "base");
    assert_eq!(nf(&src, "line"), "λ (i : 𝕀). loop i");
    assert_eq!(nf(&src, "u"), "base");
}

#[test]
fn path_constructor_case_errors() {
    // the cube must restrict to the point cases' values at its faces (the kernel's premise on
    // the abstraction); a dimension is bound, never matched; the dimensions must be written; a
    // missing path case is listed with its dimension
    let (kind, msg) = first_error(
        &format!("{NAT}{CIRCLE}abbrev f : S¹ → ℕ\nf = elim [ base ↦ zero | loop i ↦ suc zero ]\n"),
        "f",
    );
    assert_eq!(kind, "BoundaryMismatch", "{msg}");
    assert!(
        msg.contains("the case `loop i` gives `1`, where `0` is wanted"),
        "{msg}"
    );
    let (kind, msg) = first_error(
        &format!("{NAT}{CIRCLE}abbrev f : S¹ → ℕ\nf = elim [ base ↦ zero | loop zero ↦ zero ]\n"),
        "f",
    );
    assert_eq!(kind, "TypeMismatch", "{msg}");
    assert!(
        msg.contains("it is a dimension, which a pattern binds and does not match"),
        "{msg}"
    );
    let (kind, msg) = first_error(
        &format!("{NAT}{CIRCLE}abbrev f : S¹ → ℕ\nf = elim [ base ↦ zero | loop ↦ zero ]\n"),
        "f",
    );
    assert_eq!(kind, "ConstructorArity", "{msg}");
    assert!(msg.contains("write one pattern after `loop`"), "{msg}");
    let (kind, msg) = first_error(
        &format!("{NAT}{CIRCLE}abbrev f : S¹ → ℕ\nf = elim [ base ↦ zero ]\n"),
        "f",
    );
    assert_eq!(kind, "MissingCases", "{msg}");
    assert!(msg.contains("loop _ ↦ …"), "{msg}");
    // a named implicit written after the dimensions
    let (kind, msg) = first_error(
        &format!(
            "{NAT}data Q : ℕ → Type 0 where\n  qp : {{n : ℕ}} → Q n\n  ql : {{n : ℕ}} → (i : 𝕀) → Q n [ i = 0 ↦ qp {{n = n}} | i = 1 ↦ qp {{n = n}} ]\nabbrev f : (k : ℕ) → Q k → ℕ\nf k = elim [ qp {{n = m}} ↦ zero | ql i {{n = m}} ↦ zero ]\n"
        ),
        "f",
    );
    assert_eq!(kind, "ConstructorArity", "{msg}");
    assert!(
        msg.contains("`{n = …}` is written too late") && msg.contains("move `{n = …}` left"),
        "{msg}"
    );
    // a hole in a path case lists the dimension
    let c = crate::session::check_file(
        &format!("{NAT}{CIRCLE}abbrev f : S¹ → ℕ\nf = elim [ base ↦ zero | loop i ↦ {{! !}} ]\n"),
        antt_terms::StackBudget::UNLIMITED,
    );
    let d = c.decls.iter().find(|d| d.name == "f").expect("f");
    // … and the values the case must take at the faces
    assert_eq!(
        d.goals[0].context_text(),
        "i : 𝕀\nboundary i = 0 ↦ 0 | i = 1 ↦ 0"
    );
    // an unnamed hypothesis as a face's value is not a term the body can write, and an `elim` expression has no function to
    // call: the hypothesis has a line, which says whose it is and how to name it (docs/elaborator/matches/ §20.7a); a named one
    // is shown
    let c = crate::session::check_file(
        &format!(
            "{NAT}{CIRCLE}data Tr (A : Type 0) : Type 0 where\n  inc : A → Tr A\n  squash : (x y : Tr A) → (i : 𝕀) → Tr A [ i = 0 ↦ x | i = 1 ↦ y ]\nabbrev idT : (A : Type 0) → Tr A → Tr A\nidT A = elim [ inc a ↦ inc a | squash (x → hx) y i ↦ {{! !}} ]\n"
        ),
        antt_terms::StackBudget::UNLIMITED,
    );
    let d = c.decls.iter().find(|d| d.name == "idT").expect("idT");
    assert!(
        d.goals[0].context_text().ends_with(
            "hy : Tr A  (not in scope: the induction hypothesis of `y`; name it: `(y → hy)`)\ni : 𝕀\nboundary i = 0 ↦ hx | i = 1 ↦ hy"
        ),
        "{}",
        d.goals[0].context_text()
    );
}

#[test]
fn nested_patterns_are_not_exponential_in_their_depth() {
    // (matches §11.5 as built) a dead hypothesis — unreachable by a call, unnamed — is not re-bound
    // by later splits, so a d-deep nested pattern lowers to a term linear in d, not 2^d: the
    // printed definition at depth 12 is well under three times the one at depth 6
    fn deep(d: usize) -> String {
        let mut s = format!("{NAT}{VEC}abbrev f : {{n : ℕ}} → Vec ℕ n → ℕ\n");
        for k in 0..=d {
            let mut pat = if k == d {
                "rest".to_string()
            } else {
                "nil".to_string()
            };
            for j in (1..=k).rev() {
                pat = format!("(cons a{j} {pat})");
            }
            if k == 0 {
                pat = "nil".into();
            }
            s += &format!("f {pat} = zero\n");
        }
        s
    }
    let small = nf(&deep(6), "f").len();
    let large = nf(&deep(12), "f").len();
    assert!(
        large < 3 * small,
        "depth 6: {small} chars, depth 12: {large} chars"
    );
}

/// A goal's display does not read back a prescribed face whose value is stuck on an earlier case
/// the goal does not list (`Cx::cases_plain`). In this function of twenty clauses (twenty-two in the second run) over `T³`, `S¹`
/// and `ℕ` the unfinished cases of `pt3`, `la` and `lb` are small enough to be shown by value
/// and `sq`'s (over `CASE_SHOWN_LIMIT`) is not, so beneath `cu` the faces `k0 = 0, 1` are
/// `sq`'s constant applied; reading each back
/// with the shown cases' values inlined — a result the goal then drops for naming `sq`'s hidden constant —
/// would cost some 660,000 elaboration steps.
/// With those read-backs skipped it costs under 250,000. The text is run twice: with `sq`'s rows matching `ℕ` as
/// the others do, and with rows that match one constructor deeper, whose case is larger. Were the case to fall under the limit, it would be shown by
/// value, and the faces beneath `cu` read back up to `SHOWN_STEPS` and dropped, at some 400,000 steps.
#[test]
fn a_face_stuck_on_an_unshown_case_is_not_read_back() {
    let deeper = "\
f (sq i0 j0) base zero = zero
f (sq i0 j0) base (suc zero) = zero
f (sq i0 j0) base (suc (suc n)) = zero
f (sq i0 j0) (loop i1) zero = zero
f (sq i0 j0) (loop i1) (suc zero) = zero
f (sq i0 j0) (loop i1) (suc (suc n)) = {! !}
";
    let shallower = "\
f (sq i0 j0) base zero = zero
f (sq i0 j0) base (suc n) = zero
f (sq i0 j0) (loop i1) zero = zero
f (sq i0 j0) (loop i1) (suc n) = {! !}
";
    let text = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data S¹ : Type 0 where
  base : S¹
  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]
abbrev id : ℕ → ℕ
id x = x
data T³ : Type 0 where
  pt3 : T³
  la lb : (i : 𝕀) → T³ [ i = 0 ↦ pt3 | i = 1 ↦ pt3 ]
  sq : (i j : 𝕀) → T³ [ i = 0 ↦ la j | i = 1 ↦ la j | j = 0 ↦ lb i | j = 1 ↦ lb i ]
  cu : (i j k : 𝕀) → T³ [ k = 0 ↦ sq i j | k = 1 ↦ sq i j ]

abbrev f : T³ → S¹ → ℕ → ℕ
f pt3 base zero = zero
f pt3 base (suc n) = id {! !}
f pt3 (loop i1) zero = zero
f pt3 (loop i1) (suc n) = zero
f (la i0) base zero = {! !}
f (la i0) base (suc n) = let a : ℕ = zero in id {! !}
f (la i0) (loop i1) zero = {! !}
f (la i0) (loop i1) (suc n) = zero
f (lb i0) base zero = zero
f (lb i0) base (suc n) = {! !}
f (lb i0) (loop i1) zero = zero
f (lb i0) (loop i1) (suc n) = id (id {! !})
THE ROWS OF sq
f (cu i0 j0 k0) base zero = zero
f (cu i0 j0 k0) base (suc n) = ?
f (cu i0 j0 k0) (loop i1) zero = {! !}
f (cu i0 j0 k0) (loop i1) (suc n) = {! !}
";
    for sq_rows in [shallower, deeper] {
        let src = text.replace("THE ROWS OF sq\n", sq_rows);
        antt_terms::with_large_stack(move |_| {
            let c = crate::session::check_file_with(
                &src,
                crate::session::CheckOptions {
                    allow_holes: true,
                    ..crate::session::CheckOptions::on(antt_terms::StackBudget::UNLIMITED)
                },
            );
            let d = c.decls.iter().find(|d| d.name == "f").expect("f");
            assert_eq!(d.status, crate::session::Status::HasHoles, "{:?}", d.errors);
            assert_eq!(d.goals.len(), 10);
            assert!(
                d.steps.elaboration < 250_000,
                "{} elaboration steps",
                d.steps.elaboration
            );
        });
    }
}

/// A coercion in an indexed family is a value, also along a constant line. `lower` matches at indices that are no variables, so its case stands under index equations, each of which is
/// transported along what the coercion left. KNOWN PRICE: a proof by `refl` that computes through such a value meets the step limit, at a
/// derivation of size 2 as here, and of size 1.
#[test]
fn a_computation_through_a_value_that_a_coercion_moved_meets_the_limit() {
    let src = "
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data Le : ℕ → ℕ → Type 0 where
  z≤ : {n : ℕ} → Le zero n
  s≤ : {m n : ℕ} → Le m n → Le (suc m) (suc n)

abbrev lower : {x p : ℕ} → Le (suc x) (suc p) → Le x p
lower (s≤ h) = h

abbrev height : {a b : ℕ} → Le a b → ℕ
height z≤ = zero
height (s≤ h) = suc (height h)

abbrev moved : Le (suc (suc zero)) (suc (suc zero))
moved = coe 0 1 (i. Le (suc (suc zero)) (suc (suc zero))) (s≤ (s≤ z≤))

test : Id ℕ (height (lower moved)) (suc zero)
test = refl
";
    // (the functions are admitted; it is the computation at the moved value that does not end in time. The limit here is a fiftieth of the default, which it meets too)
    antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file_with(
            src,
            crate::session::CheckOptions::under(
                antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED)
                    .with_max_steps(1_000_000),
            ),
        );
        for d in &c.decls {
            if d.name != "test" {
                assert_eq!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
            }
        }
        let d = c.decls.iter().find(|d| d.name == "test").expect("test");
        assert!(d.errors[0].limit.is_some(), "{:?}", d.errors);
    });
}

/// η takes an index equation at a record type apart a field at a time, so a wide tuple costs a polynomial in its width. Stating all the fields'
/// equations at once, each over those before it, costs 4.8 million steps at six fields and meets the step limit at seven.
#[test]
fn an_index_equation_at_a_wide_tuple_is_taken_apart_a_field_at_a_time() {
    let src = "
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data W : ℕ × ℕ × ℕ × ℕ × ℕ × ℕ × ℕ × ℕ → Type 0 where
  wz : (x0 x1 x2 x3 x4 x5 x6 : ℕ) → W (x0 , x1 , x2 , x3 , x4 , x5 , x6 , zero)
  ws : (x0 x1 x2 x3 x4 x5 x6 y : ℕ) → W (x0 , x1 , x2 , x3 , x4 , x5 , x6 , suc y)

abbrev fw : (a0 a1 a2 a3 a4 a5 a6 b : ℕ) → W (a0 , a1 , a2 , a3 , a4 , a5 , a6 , suc b) → ℕ
fw a0 a1 a2 a3 a4 a5 a6 b (ws x0 x1 x2 x3 x4 x5 x6 y) = y
";
    antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "fw").expect("fw");
        assert_eq!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
        // (measured when set: 211,531 elaboration steps and 270,763 kernel steps)
        assert!(
            d.steps.elaboration < 300_000 && d.steps.kernel < 380_000,
            "{} elaboration steps, {} kernel steps",
            d.steps.elaboration,
            d.steps.kernel
        );
    });
}

/// A boundary refusal quotes a value that is too large to show (`crate::elab::shows::SHOWN_STEPS`)
/// no further than a message's cap: a compiled case can be of any size.
#[test]
fn a_boundary_refusal_does_not_quote_a_huge_case() {
    let src = r#"data ℕ : Type 0 where
  zero : ℕ
data Bool : Type 0 where
  true false : Bool
data S¹ : Type 0 where
  base : S¹
  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]
data T² : Type 0 where
  pt : T²
  lq : (i : 𝕀) → T² [ i = 0 ↦ pt | i = 1 ↦ pt ]
  surf : (i j : 𝕀) → T² [ j = 0 ↦ lq i | j = 1 ↦ lq i ]
data D : Bool → Type 0 where
  dt : D true
  df : ℕ → D false
  dl : (n : ℕ) (i : 𝕀) → D false [ i = 0 ↦ df n | i = 1 ↦ df n ]
data C : Type 0 where
  cp : ℕ → C
  node : C → C
  seg : (n : ℕ) (j : 𝕀) → C [ j = 0 ↦ cp n | j = 1 ↦ cp n ]
abbrev f0 : C → T² → (b2 : Bool) → D b2 → S¹
f0 (cp n0) pt true dt = base
f0 (cp n0) pt false (df n1) = base
f0 (cp n0) pt false (dl n2 i1) = ?
f0 (cp n0) (lq i1) true dt = ?
f0 (cp n0) (lq i1) false (df n2) = base
f0 (cp n0) (lq i1) false (dl n3 i2) = loop i2
f0 (cp n0) (surf i1 j2) true dt = ?
f0 (cp n0) (surf i1 j2) false (df n3) = ?
f0 (cp n0) (surf i1 j2) false (dl n4 i3) = ?
f0 (node n0) pt true dt = base
f0 (node n0) pt false (df n1) = base
f0 (node n0) pt false (dl n2 i1) = base
f0 (node n0) (lq i1) true dt = hcom 0 1 (?) [ i1 = 0 ↦ z. base | i1 = 1 ↦ z. ? ]
f0 (node n0) (lq i1) false (df n2) = loop i1
f0 (node n0) (lq i1) false (dl n3 i2) = ?
f0 (node n0) (surf i1 j2) true dt = ?
f0 (node n0) (surf i1 j2) false (df n3) = loop j2
f0 (node n0) (surf i1 j2) false (dl n4 i3) = ?
f0 (seg n1 i0) pt true dt = ?
f0 (seg n1 i0) pt false (df n2) = ?
f0 (seg n1 i0) pt false (dl n3 i2) = ?
f0 (seg n1 i0) (lq i2) true dt = ?
f0 (seg n1 i0) (lq i2) false (df n3) = ?
f0 (seg n1 i0) (lq i2) false (dl n4 i3) = ?
f0 (seg n1 i0) (surf i2 j3) true dt = ?
f0 (seg n1 i0) (surf i2 j3) false (df n4) = ?
f0 (seg n1 i0) (surf i2 j3) false (dl n5 i4) = ?
"#;
    let checked = |text: String| {
        antt_terms::with_large_stack(move |_| {
            let c = crate::session::check_file_with(
                &text,
                crate::session::CheckOptions {
                    allow_holes: true,
                    ..crate::session::CheckOptions::on(antt_terms::StackBudget::UNLIMITED)
                },
            );
            let d = c.decls.iter().find(|d| d.name == "f0").expect("f0");
            let said = (d.errors.iter())
                .find(|e| format!("{:?}", e.kind).contains("BoundaryMismatch"))
                .map(|e| e.message.finding());
            (d.status, d.errors.len(), said)
        })
    };
    let bounded = |said: &str| {
        assert!(
            said.len() < 3 * crate::report::SHOWN_CAP,
            "the refusal's message is {} bytes",
            said.len()
        );
        assert!(!said.contains(crate::elab::shows::NOT_SHOWN), "{said}");
    };
    // The sketch stands: the face that a finished clause misses lies behind holes (a listed loss).
    assert_eq!(
        checked(src.to_string()),
        (crate::session::Status::HasHoles, 0, None)
    );
    // With `base` for each hole it is refused there, and the two compiled cases are quoted whole: they are under the cap.
    let filled = src.replace("(?)", "base").replace('?', "base");
    let (status, _, said) = checked(filled);
    let said = said.unwrap_or_else(|| panic!("f0 should be refused at a face: {status:?}"));
    bounded(&said);
    assert!(
        said.contains("on the face `i1 = 0` the case `f0 (cp n0) (lq i1) b2 x5` gives `"),
        "{said}"
    );
    // A case that is over the cap: a later argument at a data type of five hundred constructors.
    let each = |line: &dyn Fn(usize) -> String| (0..500).map(line).collect::<String>();
    let big = format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\
         data S¹ : Type 0 where\n  base : S¹\n  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]\n\
         data Big : Type 0 where\n{}abbrev f0 : S¹ → Big → ℕ\n{}{}",
        each(&|k| format!("  c{k} : Big\n")),
        each(&|k| format!("f0 base c{k} = zero\n")),
        each(&|k| format!(
            "f0 (loop i) c{k} = {}\n",
            if k == 499 { "suc zero" } else { "zero" }
        )),
    );
    let (status, _, said) = checked(big);
    let said = said.unwrap_or_else(|| panic!("f0 should be refused at a face: {status:?}"));
    bounded(&said);
    for part in [
        antt_text::print::CUT_MARKER,
        "on the face `i = 0` the case `f0 (loop i) x''` gives `elim x'' as (λ x3. ℕ) [ c0 ↦ 0 | c1 ↦ 0 | ",
        ": a clause for the path constructor `loop` must agree there with the clauses for its end points",
    ] {
        assert!(said.contains(part), "no {part:?} in: {said}");
    }
}

/// A legend explains only what the reader can see: of a text the printer cut, the metavariables
/// whose names occur in the printed part (`?3` is not found inside `?32`); a whole text keeps all.
#[test]
fn a_cut_texts_legend_keeps_only_the_metavariables_printed() {
    use antt_terms::syntax::MetaId;
    let all = || crate::elab::shows::ShownMetas {
        terms: vec![MetaId(3), MetaId(32), MetaId(7)],
        ..Default::default()
    };
    let cut = format!("suc (?32 x) (?7){}", antt_text::print::CUT_MARKER);
    let mut m = all();
    m.keep_printed(&Default::default(), &cut, |_| String::new());
    assert_eq!(m.terms, vec![MetaId(32), MetaId(7)]);
    let mut m = all();
    m.keep_printed(&Default::default(), "suc (?32 x)", |_| String::new());
    assert_eq!(m.terms, all().terms);
    // a named hole shown through a hidden entry is looked for under its name, whole: `?a` is not
    // found inside `?ab`, nor inside the printer's primed `?a'`
    let named = || crate::elab::shows::ShownMetas {
        terms: vec![MetaId(1), MetaId(2)],
        shown_as: vec![(MetaId(1), "?ab".into()), (MetaId(2), "?a".into())].into(),
        ..Default::default()
    };
    let mut m = named();
    m.keep_printed(
        &Default::default(),
        &format!("suc (?ab x) (?a' y){}", antt_text::print::CUT_MARKER),
        |_| String::new(),
    );
    assert_eq!(m.terms, vec![MetaId(1)]);
    let mut m = named();
    m.keep_printed(
        &Default::default(),
        &format!("suc (?ab x) (?a y){}", antt_text::print::CUT_MARKER),
        |_| String::new(),
    );
    assert_eq!(m.terms, vec![MetaId(1), MetaId(2)]);
    // (any character a name may hold ends the match, `-` too; a name ending at the cut counts)
    let dashed = || crate::elab::shows::ShownMetas {
        terms: vec![MetaId(1), MetaId(2)],
        shown_as: vec![(MetaId(1), "?a-b".into()), (MetaId(2), "?a".into())].into(),
        ..Default::default()
    };
    let mut m = dashed();
    m.keep_printed(
        &Default::default(),
        &format!("suc (?a-b x){}", antt_text::print::CUT_MARKER),
        |_| String::new(),
    );
    assert_eq!(m.terms, vec![MetaId(1)]);
    let mut m = dashed();
    m.keep_printed(
        &Default::default(),
        &format!("suc (?a-b x) ?a{}", antt_text::print::CUT_MARKER),
        |_| String::new(),
    );
    assert_eq!(m.terms, vec![MetaId(1), MetaId(2)]);
    // (the printer's own shape: a space before the marker)
    let mut m = dashed();
    m.keep_printed(
        &Default::default(),
        &format!("suc (?a-b x) ?a {}", antt_text::print::CUT_MARKER),
        |_| String::new(),
    );
    assert_eq!(m.terms, vec![MetaId(1), MetaId(2)]);
    // (`]` ends a hole's own name as `⟩` does: the printer writes both with no space after a name)
    let mut m = dashed();
    m.keep_printed(
        &Default::default(),
        &format!(
            "hcom 0 1 A [i = 0 ↦ j. ?a-b | i = 1 ↦ j. ?a] (suc{}",
            antt_text::print::CUT_MARKER
        ),
        |_| String::new(),
    );
    assert_eq!(m.terms, vec![MetaId(1), MetaId(2)]);
    // (`|`, `[`, `⟨` and a backtick do not: a hole's name may hold them, and the printer never
    // writes them directly after a name, so `?a` is not found inside such a name)
    for longer in ["?a|b", "?a[0", "?a⟨x", "?a`b"] {
        let mut m = crate::elab::shows::ShownMetas {
            terms: vec![MetaId(1), MetaId(2)],
            shown_as: vec![(MetaId(1), longer.into()), (MetaId(2), "?a".into())].into(),
            ..Default::default()
        };
        m.keep_printed(
            &Default::default(),
            &format!("f ({longer} x) {}", antt_text::print::CUT_MARKER),
            |_| String::new(),
        );
        assert_eq!(m.terms, vec![MetaId(1)], "{longer}");
    }
    // (the core format's printer closes `⟨…⟩` without a space: the bracket ends a hole's own name too)
    let mut m = dashed();
    m.keep_printed(
        &Default::default(),
        &format!(
            "tcoe 0 1 (z. X z) ⟨?a-b, ?a⟩ (suc{}",
            antt_text::print::CUT_MARKER
        ),
        |_| String::new(),
    );
    assert_eq!(m.terms, vec![MetaId(1), MetaId(2)]);
}

/// `Cx::cases_plain`'s look at a face's head (see the test above) does not run the program:
/// `la`'s shown case is a call of a defined function that takes a million steps to
/// unfold (`spin (pow2 20) ?`), `lb`'s case is padded over `CASE_SHOWN_LIMIT` so that some case
/// IS skipped and the head of `sq`'s and `cu`'s faces is looked at — with `Ev::force`, which
/// leaves the call folded as the read-back does. Forced to a head by unfolding, the declaration
/// ran to the default step limit and its goals were lost.
#[test]
fn looking_at_a_face_s_head_does_not_unfold_a_defined_function() {
    let pad = format!("{}{{! !}}{}", "id (".repeat(330), ")".repeat(330));
    let big = format!("{}zero{}", "suc (".repeat(20), ")".repeat(20));
    let src = format!(
        "{NAT}abbrev id : ℕ → ℕ
id x = x
abbrev double : ℕ → ℕ
double zero = zero
double (suc n) = suc (suc (double n))
abbrev pow2 : ℕ → ℕ
pow2 zero = suc zero
pow2 (suc n) = double (pow2 n)
abbrev spin : ℕ → ℕ → ℕ
spin zero x = x
spin (suc k) x = spin k x
data T³ : Type 0 where
  pt3 : T³
  la lb : (i : 𝕀) → T³ [ i = 0 ↦ pt3 | i = 1 ↦ pt3 ]
  sq : (i j : 𝕀) → T³ [ i = 0 ↦ la j | i = 1 ↦ la j | j = 0 ↦ lb i | j = 1 ↦ lb i ]
  cu : (i j k : 𝕀) → T³ [ k = 0 ↦ sq i j | k = 1 ↦ sq i j ]

abbrev f : T³ → ℕ → ℕ
f pt3 zero = zero
f pt3 (suc n) = {{! !}}
f (la i0) zero = zero
f (la i0) (suc n) = spin (pow2 ({big})) {{! !}}
f (lb i0) zero = zero
f (lb i0) (suc n) = {pad}
f (sq i0 j0) zero = zero
f (sq i0 j0) (suc n) = {{! !}}
f (cu i0 j0 k0) zero = zero
f (cu i0 j0 k0) (suc n) = {{! !}}
"
    );
    antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file_with(
            &src,
            crate::session::CheckOptions {
                allow_holes: true,
                ..crate::session::CheckOptions::on(antt_terms::StackBudget::UNLIMITED)
            },
        );
        let d = c.decls.iter().find(|d| d.name == "f").expect("f");
        assert_eq!(d.status, crate::session::Status::HasHoles, "{:?}", d.errors);
        assert_eq!(d.goals.len(), 5);
        assert!(
            d.steps.elaboration < 1_000_000,
            "{} elaboration steps",
            d.steps.elaboration
        );
    });
}

/// A nest of flat `elim` expressions k deep costs the elaborator about k: each is the eliminator, placed directly, its cases'
/// bodies elaborated once where they stand (matches §12). The steps are
/// COUNTED, so a nest too deep for the step limit
/// is a located `ResourceLimit`, not a process that runs out of memory. The step figures are exact;
/// the ratio of processor times is a loose guard.
#[test]
fn nested_elims_cost_their_depth_and_are_refused_past_the_limit() {
    fn nest(n: usize) -> String {
        let mut body = String::new();
        for k in 1..=n {
            body += &format!("elim y{} [ zero ↦ zero | suc y{k} ↦ ", k - 1);
        }
        body += &format!("y{n}");
        body += &" ]".repeat(n);
        format!("{NAT}abbrev t : ℕ → ℕ\nt y0 = {body}\n")
    }
    fn run(n: usize, max_steps: u64) -> (std::time::Duration, crate::session::Status, u64, String) {
        antt_terms::with_large_stack(move |_| {
            let started = super::OnCpu::start();
            let c = crate::session::check_file_with(
                &nest(n),
                crate::session::CheckOptions::under(
                    antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED)
                        .with_max_steps(max_steps),
                ),
            );
            let took = started.elapsed();
            let d = c.decls.iter().find(|d| d.name == "t").expect("t");
            let msg = d
                .errors
                .first()
                .map(|e| format!("{}: {}", e.kind.name(), e.message.finding()));
            (took, d.status, d.steps.elaboration, msg.unwrap_or_default())
        })
    }
    let lim = antt_terms::store::Limits::DEFAULT_MAX_STEPS;
    let fastest = |n: usize| {
        (0..3)
            .map(|_| run(n, lim))
            .min_by_key(|r| r.0)
            .expect("runs")
    };
    let (small_t, st, small_s, msg) = fastest(100);
    assert_eq!(st, crate::session::Status::Admitted, "{msg}");
    let (large_t, st, large_s, msg) = fastest(400);
    assert_eq!(st, crate::session::Status::Admitted, "{msg}");
    assert!(
        large_s < small_s * 5,
        "100 deep took {small_s} elaboration steps but 400 deep took {large_s} — more than 5×"
    );
    assert!(
        large_t < small_t * 40,
        "[needs a calm machine] 100 deep took {small_t:?} but 400 deep took {large_t:?} — more than 40×"
    );
    // 1,000 deep is admitted (70,016 steps, seventy a level)
    // — and under a limit it outgrows, refused where it stands
    let (_, st, steps, msg) = run(1000, lim);
    assert_eq!(st, crate::session::Status::Admitted, "{msg}");
    assert!(steps < 100_000, "{steps}");
    let (_, st, _, msg) = run(1000, 10_000);
    assert_eq!(st, crate::session::Status::Rejected);
    assert!(
        msg.starts_with("ResourceLimit") && msg.contains("in its elaboration"),
        "{msg}"
    );
    // and says where in the declaration's text the elaborator was
    assert!(
        msg.contains("in its elaboration (it was elaborating the text at "),
        "{msg}"
    );
}

/// A blank does not pay for the `let`s above it: n nested `let`s with a blank each cost steps and time in proportion to n.
#[test]
fn a_blank_does_not_pay_for_the_entries_of_its_context() {
    fn run(n: usize) -> (u64, std::time::Duration) {
        let lets: String = (1..=n)
            .map(|i| format!("  let x{i} = idn x{} in\n", i - 1))
            .collect();
        let src = format!(
            "{NAT}abbrev idn : {{A : Type 0}} → A → A\nidn a = a\n\nabbrev f : ℕ → ℕ\nf x0 =\n{lets}  x{n}\n"
        );
        antt_terms::with_large_stack(move |stack| {
            let started = super::OnCpu::start();
            let c = check_file(&src, stack);
            let f = c.decls.iter().find(|d| d.name == "f").expect("f");
            assert_eq!(f.status, crate::session::Status::Admitted, "{:?}", f.errors);
            (f.steps.elaboration + f.steps.kernel, started.elapsed())
        })
    }
    let (few, many) = (run(8_000), run(32_000));
    assert!(
        many.0 < 5 * few.0 && many.1 < 10 * few.1,
        "[needs a calm machine] {few:?} at 8,000, {many:?} at 32,000"
    );
}

/// A declaration refused at the step limit while it is being elaborated says where in its text
/// the elaborator was: the innermost term it had entered and not yet left. Under growing limits
/// the position goes into the first line's nest, back out term by term as each is left, and on
/// to the second line's.
#[test]
fn a_step_limit_refusal_says_where_in_the_text_elaboration_was() {
    // (two nests of `elim`s, which cost steps to elaborate, one to a line)
    let nest = |n: usize| {
        let mut body = String::new();
        for k in 1..=n {
            body += &format!("elim y{} [ zero ↦ zero | suc y{k} ↦ ", k - 1);
        }
        body += &format!("y{n}");
        body += &" ]".repeat(n);
        body
    };
    let src = format!(
        "{NAT}
data Two : Type 0 where
  two : ℕ → ℕ → Two

abbrev t : ℕ → Two
t y0 =
  two ({})
      ({})
",
        nest(12),
        nest(12)
    );
    let at = |max_steps: u64| -> Option<(crate::session::Status, String)> {
        let c = crate::session::check_file_with(
            &src,
            crate::session::CheckOptions::under(
                antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED)
                    .with_max_steps(max_steps),
            ),
        );
        let d = c.decls.iter().find(|d| d.name == "t")?;
        Some((
            d.status,
            d.errors
                .first()
                .map(|e| e.message.finding())
                .unwrap_or_default(),
        ))
    };
    // the position a refusal of `t` names, as [line, column, line, column]; `None` when `t` is
    // admitted, is refused for another reason (a limit too small for `ℕ` itself), or names none
    let t_line = src.lines().position(|l| l == "t y0 =").expect("t y0 =") + 1;
    let position = |max_steps: u64| -> Option<[usize; 4]> {
        let (status, msg) = at(max_steps)?;
        if status == crate::session::Status::Admitted {
            return None;
        }
        let rest = msg.strip_prefix("in its elaboration (it was elaborating the text at ")?;
        let n: Vec<usize> = rest
            .split([')', ';'])
            .next()?
            .split(['–', ':'])
            .map(|x| x.parse().expect("a mark's group must be a number"))
            .collect();
        Some([n[0], n[1], n[2], n[3]])
    };
    let inside = |a: &[usize; 4], b: &[usize; 4]| {
        (b[0], b[1]) <= (a[0], a[1]) && (a[2], a[3]) <= (b[2], b[3])
    };
    let (l1, l2) = (t_line + 1, t_line + 2);
    // a scan of the limits that refuse it: both lines are reached, the first before the second; and the innermost term, not just the argument
    let most = check_file(&src, antt_terms::StackBudget::UNLIMITED)
        .decls
        .last()
        .expect("t")
        .steps
        .elaboration;
    let coarse: Vec<(u64, [usize; 4])> = (10..200_000)
        .step_by(1 + most as usize / 60)
        .map_while(|n| match at(n) {
            Some((crate::session::Status::Admitted, _)) => None,
            _ => Some((n, position(n))),
        })
        .filter_map(|(n, p)| p.map(|p| (n, p)))
        .collect();
    // (before the body and after it: the signature, the clause)
    assert!(
        coarse.iter().all(|(_, p)| p[0] >= t_line - 1 && p[2] <= l2),
        "{coarse:?}"
    );
    let coarse = Vec::from_iter(coarse.into_iter().filter(|(_, p)| p[0] >= l1));
    assert!(!coarse.is_empty());
    let first_on_l2 = coarse
        .iter()
        .position(|(_, p)| p[0] == l2)
        .expect("the second line");
    assert!(
        first_on_l2 > 0 && coarse[..first_on_l2].iter().all(|(_, p)| p[0] == l1),
        "{coarse:?}"
    );
    assert!(
        coarse.iter().any(|(_, p)| p[0] == p[2] && p[1] > 100),
        "{coarse:?}"
    );
    // every limit in the band where the first line's nest is left for the second's: a term that is left gives the position
    // to the one around it, and it never goes back into one (here no term is elaborated twice)
    let last_on_l1 =
        (coarse[..first_on_l2].iter().rposition(|(_, p)| p[2] == l1)).expect("the first line");
    let (lo, hi) = (
        coarse[last_on_l1.saturating_sub(1)].0,
        coarse[first_on_l2].0,
    );
    let fine: Vec<[usize; 4]> = (lo..=hi).filter_map(&position).collect();
    assert!(
        fine.windows(2)
            .any(|w| w[0] != w[1] && inside(&w[0], &w[1])),
        "never moved out to an enclosing term: {fine:?}"
    );
    assert!(fine.iter().any(|p| p[0] == l1 && p[2] == l2), "{fine:?}");
    // a variable is named only for the few steps of its own look-up (one for taking it up, the
    // kernel's for reading it) and is left at once, never while the terms around it work: no
    // more than three limits in a row name one
    let small = |p: &[usize; 4]| p[0] == p[2] && p[3] - p[1] <= 3;
    let mut run = 0;
    for w in fine.windows(2) {
        run = if small(&w[1]) && w[0] == w[1] {
            run + 1
        } else {
            0
        };
        assert!(run < 3, "a variable named for a run of limits: {fine:?}");
    }
    for i in 0..fine.len() {
        for j in i + 1..fine.len() {
            if !inside(&fine[j], &fine[i]) {
                assert!(
                    fine[j + 1..]
                        .iter()
                        .all(|k| !inside(k, &fine[i]) || k == &fine[j]),
                    "back into {:?} after leaving it for {:?}: {fine:?}",
                    fine[i],
                    fine[j]
                );
            }
        }
    }
}

/// What a declaration `f` of `src` comes to under a step limit: its status, its elaboration steps
/// and its first error's kind and message.
fn f_under(
    src: &str,
    max_steps: u64,
) -> (
    crate::session::Status,
    u64,
    Option<(crate::elab::error::ElabErrorKind, String)>,
) {
    let c = crate::session::check_file_with(
        src,
        crate::session::CheckOptions::under(
            antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED)
                .with_max_steps(max_steps),
        ),
    );
    let d = c.decls.iter().find(|d| d.name == "f").expect("f");
    (
        d.status,
        d.steps.elaboration,
        d.errors
            .first()
            .map(|e| (e.kind.clone(), e.message.finding())),
    )
}

/// The elaborator's own walk over the program's text counts (toward "the
/// budget"): a binder costs steps whatever its type costs the kernel (`Type 0` costs
/// it nothing). 300 plain binders, as a definition's BODY (no hole, so no goal is read back),
/// count four things each: the function type taken up, its domain taken up, the local bound and
/// the domain's written level; it was 0 steps in all.
#[test]
fn plain_binders_cost_steps() {
    let flat = format!(
        "abbrev f : Type 1\nf = {}Type 0\n",
        (0..300)
            .map(|i| format!("(x{i} : Type 0) → "))
            .collect::<String>()
    );
    let (status, steps, _) = f_under(&flat, 10_000_000);
    assert_eq!(status, crate::session::Status::Admitted);
    // (300 function types + 300 domains + 1 codomain taken up, 300 locals bound, 301 level
    // nodes: the entry points alone come to 601)
    assert!(steps >= 1_200, "{steps} steps for 300 binders");
}

/// A written universe level is read node by node, and an extension type's dimensions are bound
/// one by one: neither is a term, so each is counted where it is read or bound. (A level of 200
/// `⊔` and an extension type over 32 dimensions, each in a body with nothing else in it.)
#[test]
fn level_nodes_and_dimensions_cost_steps() {
    let wide = format!("abbrev f : Type 1\nf = Type ({}0)\n", "0 ⊔ ".repeat(200));
    let (status, steps, _) = f_under(&wide, 10_000_000);
    assert_eq!(status, crate::session::Status::Admitted);
    let wider = format!("abbrev f : Type 1\nf = Type ({}0)\n", "0 ⊔ ".repeat(400));
    let more = f_under(&wider, 10_000_000).1;
    assert!(
        more >= steps + 100,
        "{steps} steps for a level of 200 joins, {more} for 400"
    );
    let [few, more] = [8, 32].map(|n| {
        let dims = (1..=n).map(|i| format!("i{i} ")).collect::<String>();
        let (status, steps, error) = f_under(
            &format!("abbrev f : Type 1\nf = ({dims}: 𝕀) → Type 0 [ ]\n"),
            10_000_000,
        );
        assert_eq!(status, crate::session::Status::Admitted, "{error:?}");
        steps
    });
    assert!(
        more >= few + 8,
        "{few} steps for 8 dimensions, {more} for 32"
    );
}

/// The type of a binder group is read once, whatever the number of its names: a nest of groups,
/// W(d) = (a b : W(d−1)) → Type 0 → … (eight arrows) … → Type 0, costs its depth, with a body or with a hole.
#[test]
fn a_nest_of_binder_groups_costs_its_depth() {
    fn nest(d: usize) -> String {
        if d == 0 {
            "Type 0".to_string()
        } else {
            format!(
                "(a{d} b{d} : {}) → {}Type 0",
                nest(d - 1),
                "Type 0 → ".repeat(8)
            )
        }
    }
    use crate::session::Status::{Axiom, HasHoles};
    for (text, status) in [
        ("axiom f : W\n", Axiom),
        ("abbrev f : W\nf = ?\n", HasHoles),
    ] {
        let [small, large] = [12, 24].map(|d| f_under(&text.replace('W', &nest(d)), 1_000_000));
        assert_eq!([small.0, large.0], [status; 2], "{:?}", large.2);
        assert!(
            large.1 < 3 * small.1,
            "{} steps at 12, {} at 24",
            small.1,
            large.1
        );
    }
}

/// A step-limit refusal met in the OWN work of the compiler of matches (the tree, what it emits) names all the
/// function's clauses together; a term of a body names itself. The tree is made for the function as a whole. One
/// clause is the place only from where its body is taken up until a term of that body names
/// itself, and in this text no limit that is tried falls between.
#[test]
fn a_step_limit_refusal_in_the_clause_compilers_own_work_names_a_clause() {
    let src = format!(
        "{NAT}
data S : Type 0 where
  base : S
  loop loop' loop'' : (i : 𝕀) → S [ i = 0 ↦ base | i = 1 ↦ base ]

abbrev g : S → ℕ → ℕ
g base zero = zero
g base (suc n) = suc (g base n)
g (loop i) zero = zero
g (loop i) (suc n) = suc (g (loop i) n)
g (loop' i) zero = zero
g (loop' i) (suc n) = suc (g (loop' i) n)
g (loop'' i) zero = zero
g (loop'' i) (suc n) = suc (g (loop'' i) n)
"
    );
    let first = src
        .lines()
        .position(|l| l == "g base zero = zero")
        .expect("clause 1")
        + 1;
    let last = first + 7;
    // [line, column, line, column] of the position a refusal of `g` at the step limit names
    let refusal = |max_steps: u64| -> Option<Option<[usize; 4]>> {
        let c = crate::session::check_file_with(
            &src,
            crate::session::CheckOptions::under(
                antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED)
                    .with_max_steps(max_steps),
            ),
        );
        let d = c.decls.iter().find(|d| d.name == "g")?;
        let e = d.errors.first()?;
        if !(e.message.finding().starts_with("in its elaboration")
            && e.message.finding().contains("stopped at the step limit"))
        {
            return None;
        }
        Some(
            e.message
                .finding()
                .strip_prefix("in its elaboration (it was elaborating the text at ")
                .and_then(|rest| rest.split([')', ';']).next())
                .map(|p| {
                    let n: Vec<usize> = p
                        .split(['–', ':'])
                        .map(|x| x.parse().expect("a mark's group must be a number"))
                        .collect();
                    [n[0], n[1], n[2], n[3]]
                }),
        )
    };
    // (the limits under which all above `g` is admitted and `g`'s elaboration is stopped)
    let whole = check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let most = whole
        .decls
        .last()
        .expect("g")
        .steps
        .largest_task
        .elaboration;
    let seen: Vec<Option<[usize; 4]>> = (most / 2..most)
        .step_by(1 + most as usize / 200)
        .filter_map(refusal)
        .collect();
    assert!(seen.len() >= 30, "{} refusals", seen.len());
    let placed: Vec<[usize; 4]> = seen.iter().flatten().copied().collect();
    // most name a place (measured: 37 of 37; the margin is for step accounting that moves), and
    // every place is among `g`'s clauses
    assert!(
        placed.len() * 4 >= seen.len() * 3,
        "{} of {}",
        placed.len(),
        seen.len()
    );
    assert!(
        placed.iter().all(|p| first <= p[0] && p[2] <= last),
        "{placed:?}"
    );
    // all the clauses together, and a term inside a body
    assert!(
        placed
            .iter()
            .any(|p| p[0] == first && p[2] == last && p[1] == 1),
        "{placed:?}"
    );
    assert!(
        placed.iter().any(|p| p[0] == p[2] && p[1] > 1),
        "{placed:?}"
    );
}

/// Forty functions with two columns each stand between two whose calls of each other decide the choice of recursion variables
/// (matches §11.9.2). A search that went through their choices would not end.
#[test]
fn the_members_between_two_that_clash_are_not_gone_through() {
    let member = |f: &str, body: &str| {
        format!("  {f} : ℕ → ℕ → ℕ\n  {f} (suc a) (suc b) = {body}\n  {f} _ _ = zero\n")
    };
    for own_calls in [false, true] {
        let between: String = (0..40)
            .map(|i| match own_calls {
                true => member(&format!("g{i}"), &format!("g{i} a b")),
                false => member(&format!("g{i}"), "zero"),
            })
            .collect();
        // (`f`'s first column does not serve its call of `h`; its second does not serve `f b a`)
        for (call, admitted) in [("f a b", true), ("f b a", false)] {
            let f = member("f", "h a b");
            let h = format!("  h : ℕ → ℕ → ℕ\n  h a zero = zero\n  h a (suc b) = {call}\n");
            let (status, _, error) =
                f_under(&format!("{NAT}\nmutual\n{f}{between}{h}"), 10_000_000);
            match admitted {
                true => assert_eq!(status, crate::session::Status::Admitted, "{error:?}"),
                false => assert_eq!(
                    error.expect("refused").0,
                    crate::elab::error::ElabErrorKind::NotStructural
                ),
            }
        }
    }
}

/// The choice of a block's recursion variables is a search (matches §11.9.2), and its going back is counted. Here n + 1 functions
/// would each need another of n columns: for each two of them a further function has a column for each pair of unlike columns.
#[test]
fn the_search_for_a_blocks_recursion_variables_meets_the_step_limit() {
    let block = |n: usize| {
        let name = |i: usize| if i == 0 { "f".into() } else { format!("f{i}") };
        let function = |name: &str, columns: usize, body: &str| {
            let parts: String = (0..columns).map(|c| format!(" (suc a{c})")).collect();
            let (ty, blanks) = ("ℕ → ".repeat(columns), " _".repeat(columns));
            format!("  {name} : {ty}ℕ\n  {name}{parts} = {body}\n  {name}{blanks} = zero\n")
        };
        let unlike = || (0..n * n).map(|k| [k / n, k % n]).filter(|[c, d]| c != d);
        let mut text = format!("{NAT}\nabbrev both : ℕ → ℕ → ℕ\nboth a b = a\n\nmutual\n");
        for i in 0..=n {
            let calls = (0..=n).filter(|&j| j != i).fold("zero".into(), |rest, j| {
                let side = usize::from(j < i);
                let args: String = unlike().map(|pair| format!(" a{}", pair[side])).collect();
                format!("both (e{}x{}{args}) ({rest})", i.min(j), i.max(j))
            });
            text += &function(&name(i), n, &calls);
        }
        for (i, j) in (0..=n).flat_map(|j| (0..j).map(move |i| (i, j))) {
            text += &function(&format!("e{i}x{j}"), n * (n - 1), "zero");
        }
        text
    };
    let said = |n: usize| f_under(&block(n), 300_000).2.expect("no choice serves").1;
    assert!(!said(3).contains("step limit"), "{}", said(3));
    assert!(said(7).contains("step limit"), "{}", said(7));
}

/// A declaration refused at a resource limit INSIDE the mode switch's comparison (a term that
/// synthesizes its type, met by an expected type) also shows the two types being compared, as
/// they stood; in a `mutual` block too.
#[test]
#[ignore = "a minute or more: devloop.sh runs it without --landing"]
fn a_step_limit_refusal_inside_the_mode_switchs_comparison_shows_the_two_types() {
    // `big` is 1024 in unary: telling `P big` from `P (suc big)` walks both numerals
    let prelude = format!(
        "{NAT}
abbrev dbl : ℕ → ℕ
dbl zero = zero
dbl (suc n) = suc (suc (dbl n))

abbrev big : ℕ
big = dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (suc zero))))))))))

data P : ℕ → Type 0 where
  mk : (n : ℕ) → P n

abbrev have : P big
have = mk big
"
    );
    let alone = format!("{prelude}\nabbrev bad : P (suc big)\nbad = have\n");
    // (each function of a mutual block matches first on a sort of one mutual data block)
    let in_a_group = format!(
        "{prelude}
mutual
  data Tree : Type 0 where
    node : Forest → Tree
  data Forest : Type 0 where
    nil : Forest
    cons : Tree → Forest → Forest

abbrev mutual
  bad : Tree → P (suc big)
  bad (node f) = other f

  other : Forest → P (suc big)
  other nil = have
  other (cons t f) = bad t
"
    );
    let refusal = |src: &str, max_steps: u64| -> Option<String> {
        let src = src.to_string();
        let c = antt_terms::with_large_stack(move |stack| {
            let limits = antt_terms::store::Limits::on(stack).with_max_steps(max_steps);
            crate::session::check_file_with(&src, crate::session::CheckOptions::under(limits))
        });
        // (a limit too small for the prelude refuses `have` or `big` first: not a sample)
        if c.decls.iter().any(|d| {
            !["bad", "other"].contains(&d.name.as_str())
                && d.status != crate::session::Status::Admitted
        }) {
            return None;
        }
        // (a group's refusal is reported on one of its members)
        c.decls
            .iter()
            .filter(|d| d.name == "bad" || d.name == "other")
            .flat_map(|d| d.errors.iter())
            .find(|e| e.message.finding().contains("stopped at the step limit"))
            .map(|e| e.message.finding())
    };
    let compared = " — it stopped while comparing two types: the type expected of that text is `P (suc big)`, and that text's own type is `P big`, each as it stood when the comparison began, definitions not unfolded";
    let samples: Vec<String> = (500..12_000)
        .step_by(97)
        .filter_map(|n| refusal(&alone, n))
        .collect();
    assert!(
        !samples.is_empty(),
        "no limit refuses `bad` at the step limit"
    );
    // every sampled refusal is either outside that comparison (no such clause) or says exactly so,
    // last of all
    for m in &samples {
        assert!(
            !m.contains("it stopped while comparing") || m.ends_with(compared),
            "{m}"
        );
    }
    assert!(
        samples.iter().filter(|m| m.contains(compared)).count() >= 3,
        "{samples:?}"
    );
    // … and says which check stopped (the comparison was left to the kernel), the place, then the limit
    let shown = samples.iter().find(|m| m.contains(compared)).expect("one");
    assert!(
        shown.starts_with("in the kernel's check of it (")
            && shown.contains(": it was elaborating the text at ")
            && shown.contains("): stopped at the step limit ("),
        "{shown}"
    );
    // `have2`'s implicit is found before the indices are compared. (The family's name is long, so that
    // the two types get the clause that says where they differ.)
    let with_an_implicit = format!(
        "{prelude}
data AFamilyWhoseNameMakesTheTwoTypesLongEnoughForTheClause : ℕ → Type 0 → Type 1 where
  mkq : (n : ℕ) (A : Type 0) → AFamilyWhoseNameMakesTheTwoTypesLongEnoughForTheClause n A

abbrev have2 : {{A : Type 0}} → AFamilyWhoseNameMakesTheTwoTypesLongEnoughForTheClause big A
have2 = mkq big _

abbrev bad : AFamilyWhoseNameMakesTheTwoTypesLongEnoughForTheClause (suc big) ℕ
bad = have2
"
    );
    let explained = " — it stopped while comparing two types; as printed, the two types differ only where one has `(suc big)` (expected), right after `AFamilyWhoseNameMakesTheTwoTypesLongEnoughForTheClause`, and the other has `big` (that text's own): the type expected of that text is `AFamilyWhoseNameMakesTheTwoTypesLongEnoughForTheClause (suc big) ℕ`, and that text's own type is `AFamilyWhoseNameMakesTheTwoTypesLongEnoughForTheClause big ℕ`, each as it stood when the comparison began, definitions not unfolded";
    assert!(
        (500..12_000)
            .step_by(97)
            .filter_map(|n| refusal(&with_an_implicit, n))
            .any(|m| m.contains(explained)),
        "no sampled refusal says where they differ"
    );
    let data_of = |max_steps: u64| {
        let src = with_an_implicit.clone();
        let c = antt_terms::with_large_stack(move |stack| {
            let limits = antt_terms::store::Limits::on(stack).with_max_steps(max_steps);
            crate::session::check_file_with(&src, crate::session::CheckOptions::under(limits))
        });
        (c.decls.iter())
            .flat_map(|d| d.errors.iter())
            .find(|e| e.message.finding().contains(explained))
            .map(|e| (e.expected(), e.actual()))
    };
    let (expected, actual) = (500..12_000)
        .step_by(97)
        .find_map(data_of)
        .expect("sampled above");
    // (and the comparison's two sides as data, as the message prints them)
    assert_eq!(
        (expected.as_deref(), actual.as_deref()),
        (
            Some("AFamilyWhoseNameMakesTheTwoTypesLongEnoughForTheClause (suc big) ℕ"),
            Some("AFamilyWhoseNameMakesTheTwoTypesLongEnoughForTheClause big ℕ")
        )
    );
    let grouped: Vec<String> = (500..12_000)
        .step_by(97)
        .filter_map(|n| refusal(&in_a_group, n))
        .collect();
    assert!(grouped.iter().any(|m| m.contains(compared)), "{grouped:?}");
}

/// The same for a budget spent on the SIGNATURE and on fitting the body to it, before any term of
/// the body is reached: the refusal names the signature, then the body.
#[test]
fn a_step_limit_refusal_in_a_signature_names_the_signature() {
    // (the body as a λ, and as a clause: the binders are matched to the signature either way)
    for form in ["f = λ g. zero", "f g = zero"] {
        let src = format!(
            "{NAT}
abbrev plus : ℕ → ℕ → ℕ
plus zero n = n
plus (suc m) n = suc (plus m n)

abbrev times : ℕ → ℕ → ℕ
times zero n = zero
times (suc m) n = plus n (times m n)

abbrev pick : ℕ → Type 0 → Type 0
pick zero A = A
pick (suc n) A = pick n A

abbrev six : ℕ
six = suc (suc (suc (suc (suc (suc zero)))))

abbrev G : Type 0 → Type 0
G A = pick (times six (times six (times six six))) A

abbrev f : {{A : Type 0}}
    (g : G A)
    → ℕ
{form}
"
        );
        let f_line = src
            .lines()
            .position(|l| l.starts_with("abbrev f : "))
            .expect("f :")
            + 1;
        // per sampled limit until `f` is admitted: the position its refusal names, or `None`
        // (every limit of the first and the last stretch, because the signature's own elaboration
        // and fitting the body to it take only a few steps each)
        let mut seen: Vec<(u64, Option<[usize; 4]>)> = Vec::new();
        let mut limits: Vec<u64> = (1..40).chain((40..100_000).step_by(211)).collect();
        let (mut next, mut every) = (0, false);
        while let Some(&max_steps) = limits.get(next) {
            next += 1;
            let c = crate::session::check_file_with(
                &src,
                crate::session::CheckOptions::under(
                    antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED)
                        .with_max_steps(max_steps),
                ),
            );
            let Some(d) = c.decls.iter().find(|d| d.name == "f") else {
                continue;
            };
            if d.status == crate::session::Status::Admitted {
                if every {
                    break;
                }
                (limits, next, every) = (
                    (max_steps.saturating_sub(210)..max_steps).collect(),
                    0,
                    true,
                );
                continue;
            }
            let msg = d
                .errors
                .first()
                .map(|e| e.message.finding())
                .unwrap_or_default();
            if let Some(rest) =
                msg.strip_prefix("in its elaboration (it was elaborating the text at ")
            {
                let n: Vec<usize> = rest
                    .split([')', ';'])
                    .next()
                    .unwrap_or_default()
                    .split(['–', ':'])
                    .map(|x| x.parse().expect("a mark's group must be a number"))
                    .collect();
                seen.push((max_steps, Some([n[0], n[1], n[2], n[3]])));
            } else if msg.starts_with("in its elaboration: ") {
                seen.push((max_steps, None));
            }
        }
        // where each refusal says it was: in the signature (its own elaboration, then the whole of it
        // while it is examined, §4.11), and last on the body's line, while its binders
        // are matched to the signature; once there it does not go back
        assert!(!seen.is_empty(), "{form}");
        // (what comes after the body, the horizon and the filling in of solved metavariables, is
        // inside nothing: only there may a refusal lack a position)
        let last = seen
            .iter()
            .rposition(|(_, p)| p.is_some())
            .unwrap_or_else(|| panic!("{form}: no position at all: {seen:?}"));
        assert!(
            seen[..=last].iter().all(|(_, p)| p.is_some()),
            "{form}: {seen:?}"
        );
        let at: Vec<[usize; 4]> = seen.iter().filter_map(|(_, p)| *p).collect();
        let (sig, body) = (f_line..=f_line + 2, f_line + 3);
        assert!(
            at.iter()
                .all(|p| (sig.contains(&p[0]) && sig.contains(&p[2]))
                    || (p[0] == body && p[2] == body)),
            "{form}: f : at line {f_line}: {at:?}"
        );
        let first_body = at
            .iter()
            .position(|p| p[0] == body)
            .unwrap_or_else(|| panic!("{form}: nothing on the body's line: {at:?}"));
        assert!(
            first_body > 0 && at[first_body..].iter().all(|p| p[0] == body),
            "{form}: {at:?}"
        );
        assert!(
            at.iter().any(|p| p[0] == f_line && p[2] == f_line + 2),
            "{form}: {at:?}"
        );
    }
}

/// A clause's written binder that waits for a costly function type is the one a refusal names
/// while that type is computed, not the binder before it.
#[test]
fn a_step_limit_refusal_names_the_clause_binder_whose_function_type_is_being_computed() {
    let src = format!(
        "{NAT}
abbrev plus : ℕ → ℕ → ℕ
plus zero n = n
plus (suc m) n = suc (plus m n)

abbrev times : ℕ → ℕ → ℕ
times zero n = zero
times (suc m) n = plus n (times m n)

abbrev pick : ℕ → Type 0 → Type 0
pick zero A = A
pick (suc n) A = pick n A

abbrev six : ℕ
six = suc (suc (suc (suc (suc (suc zero)))))

abbrev Fn : Type 0
Fn = pick (times six (times six (times six six))) (ℕ → ℕ)

abbrev h : (x : ℕ) → Fn
h x g = zero
"
    );
    let clause = src
        .lines()
        .position(|l| l == "h x g = zero")
        .expect("the clause")
        + 1;
    let mut at: Vec<(u64, Option<[usize; 4]>)> = Vec::new();
    let most = check_file(&src, antt_terms::StackBudget::UNLIMITED)
        .decls
        .last()
        .expect("h")
        .steps
        .elaboration;
    for max_steps in (10..100_000).step_by(1 + most as usize / 40) {
        let c = crate::session::check_file_with(
            &src,
            crate::session::CheckOptions::under(
                antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED)
                    .with_max_steps(max_steps),
            ),
        );
        let Some(d) = c.decls.iter().find(|d| d.name == "h") else {
            continue;
        };
        if d.status == crate::session::Status::Admitted {
            break;
        }
        let msg = d
            .errors
            .first()
            .map(|e| e.message.finding())
            .unwrap_or_default();
        if let Some(rest) = msg.strip_prefix("in its elaboration (it was elaborating the text at ")
        {
            let n: Vec<usize> = rest
                .split([')', ';'])
                .next()
                .unwrap_or_default()
                .split(['–', ':'])
                .map(|x| x.parse().expect("a mark's group must be a number"))
                .collect();
            at.push((max_steps, Some([n[0], n[1], n[2], n[3]])));
        } else if msg.starts_with("in its elaboration: ") {
            at.push((max_steps, None));
        }
    }
    // (`h x g`: `x` is column 3, `g` column 5)
    let (x, g) = ([clause, 3, clause, 4], [clause, 5, clause, 6]);
    let named = |p: [usize; 4]| at.iter().filter(|(_, q)| *q == Some(p)).count();
    assert!(named(g) >= 3, "{at:?}");
    assert!(named(x) <= 1, "{at:?}");
}

#[test]
fn clauses_over_higher_inductive_types() {
    // a definition BY CLAUSES over a HIT: a path constructor's pattern binds its dimensions after
    // its fields like an `elim` case; the confirmation's left side, hypothesis readings and a
    // structural call's kept argument need the constructor's LINE as a term — its constant at the
    // type's parameters, read off the type the argument stands at wherever the term is built (a
    // parametrized HIT followed by a later match, `km`/`kt`/`ktn` — the later argument's split is
    // made at the commuted cube type, and the hypothesis that a case of `ktn`'s `elim` names is
    // its POINT once the cube opens, `h : ℕ` as under `pa`; under a rule-2 and a
    // rule-3 index, `h5`/`k1`; recursion on the HIT's own parameter argument, the hypothesis at
    // ITS instance, `t3`); a kept argument may nest the path constructor (`uw`), also one
    // split BELOW the node the call resolves at (`fw`: the later column splits first)
    let src = format!(
        "{NAT}{CIRCLE}
abbrev idS : S¹ → S¹
idS base = base
idS (loop i) = loop i
abbrev line : (i : 𝕀) → S¹
line i = idS (loop i)

data Tr (A : Type 0) : Type 0 where
  inc : A → Tr A
  squash : (x y : Tr A) → (i : 𝕀) → Tr A [ i = 0 ↦ x | i = 1 ↦ y ]
abbrev idT : (A : Type 0) → Tr A → Tr A
idT A (inc a) = inc a
idT A (squash x y i) = squash (idT A x) (idT A y) i
abbrev rec : (A P : Type 0) → ((u v : P) → Path {{0}} P u v) → (A → P) → Tr A → P
rec A P prop f (inc a) = f a
rec A P prop f (squash x y i) = prop (rec A P prop f x) (rec A P prop f y) i

abbrev f2 : S¹ → ℕ → ℕ
f2 base zero = zero
f2 base (suc n) = f2 base n
f2 (loop i) zero = zero
f2 (loop i) (suc n) = f2 (loop i) n
abbrev f3 : S¹ → ℕ → ℕ
f3 base zero = zero
f3 base (suc n) = f3 base n
f3 (loop i) zero = zero
f3 (loop i) (suc n) = f3 (loop i) n

data Wrap : Type 0 where
  w : S¹ → ℕ → Wrap
abbrev unwrap : Wrap → ℕ
unwrap (w base n) = n
unwrap (w (loop i) n) = n

abbrev v : ℕ
v = f2 (loop 0) (suc (suc zero))

data Two : Type 0 where
  tt ff : Two
data TA (A : Type 0) : Type 0 where
  pa : TA A
  la : (i : 𝕀) → TA A [ i = 0 ↦ pa | i = 1 ↦ pa ]
abbrev km : (A : Type 0) → TA A → Two → ℕ
km A pa tt = zero
km A pa ff = zero
km A (la i) tt = zero
km A (la i) ff = zero
abbrev kt : (A : Type 0) → TA A → ℕ → ℕ
kt A pa zero = zero
kt A pa (suc n) = kt A pa n
kt A (la i) zero = zero
kt A (la i) (suc n) = kt A (la i) n
abbrev ktn : (A : Type 0) → TA A → ℕ → ℕ
ktn A pa = elim [ zero ↦ zero | suc (n → h) ↦ h ]
ktn A (la i) = elim [ zero ↦ zero | suc (n → h) ↦ h ]
abbrev uw : Wrap → ℕ
uw (w base zero) = zero
uw (w base (suc n)) = uw (w base n)
uw (w (loop i) zero) = zero
uw (w (loop i) (suc n)) = uw (w (loop i) n)
data T (n : ℕ) : Type 0 where
  pt : T n
  ln : (k : ℕ) (i : 𝕀) → T n [ ]
data Ix : ℕ → Type 0 where
  iz : Ix zero
  isu : {{n : ℕ}} → Ix n → Ix (suc n)
abbrev h5 : (n : ℕ) → T n → Ix n → ℕ
h5 n pt iz = zero
h5 n pt (isu j) = zero
h5 n (ln k i) iz = k
h5 n (ln k i) (isu j) = k
abbrev k1 : (n : ℕ) → T n → Ix (suc n) → ℕ
k1 n pt (isu j) = zero
k1 n (ln k i) (isu j) = k
data DN (n : ℕ) : Type 0 where
  dnp : DN n
  dnl : (i : 𝕀) → DN n [ ]
abbrev t3 : (n : ℕ) → DN n → ℕ
t3 n dnp = zero
t3 zero (dnl i) = zero
t3 (suc m) (dnl i) = suc (t3 m (dnl i))
data W1 : Type 0 where
  w1 : S¹ → W1
abbrev fw : W1 → ℕ → ℕ
fw (w1 s) zero = zero
fw (w1 base) (suc n) = fw (w1 base) n
fw (w1 (loop i)) (suc n) = fw (w1 (loop i)) n
"
    );
    let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
    assert!(
        c.accepted(),
        "{:?} {:?}",
        c.stopped,
        c.decls
            .iter()
            .filter(|d| !d.errors.is_empty() || d.status != crate::session::Status::Admitted)
            .map(|d| (&d.name, &d.status, &d.errors, &d.goals, &d.obligations))
            .collect::<Vec<_>>()
    );
    assert_eq!(nf(&src, "line"), "λ (i : 𝕀). loop i");
    assert_eq!(nf(&src, "v"), "zero");
    // a wrong endpoint in a clause is the same located error as in an `elim` case
    let (kind, msg) = first_error(
        &format!("{NAT}{CIRCLE}abbrev bad : S¹ → ℕ\nbad base = zero\nbad (loop i) = suc zero\n"),
        "bad",
    );
    assert_eq!(kind, "BoundaryMismatch", "{msg}");
    assert!(
        msg.contains("the case `bad (loop i)` gives `1`, where `0` is wanted"),
        "{msg}"
    );
}

/// Under an indexed match with index equations a recursive call may write another value for a
/// constructor's field beside the scrutinee, as under rules 1 and 2 (matches §11.7): the field is read off
/// the call even where a split below refined it, so each function computes what its clauses say.
#[test]
fn a_field_beside_an_indexed_scrutinee_is_read_off_the_call() {
    let src = format!(
        "{NAT}{VEC}data T2 : Type 0 where\n  tk2 : Bool → (n : ℕ) → Vec ℕ n → T2\n\
         abbrev gA : T2 → ℕ\ngA (tk2 b n nil) = zero\n\
         gA (tk2 true n (cons {{n = m}} a w)) = suc (gA (tk2 false m w))\n\
         gA (tk2 false n (cons {{n = m}} a w)) = gA (tk2 true m w)\n\
         abbrev gB : T2 → Bool\ngB (tk2 b n nil) = b\n\
         gB (tk2 true n (cons {{n = m}} a w)) = gB (tk2 false m w)\n\
         gB (tk2 false n (cons {{n = m}} a w)) = gB (tk2 true m w)\n\
         abbrev tA : ℕ\ntA = gA (tk2 true (suc (suc zero)) (cons zero (cons zero nil)))\n\
         abbrev tB1 : Bool\ntB1 = gB (tk2 true (suc zero) (cons zero nil))\n\
         abbrev tB2 : Bool\ntB2 = gB (tk2 true (suc (suc zero)) (cons zero (cons zero nil)))\n\
         data T3 : Type 0 where\n  tk3 : Bool → ℕ → (n : ℕ) → Vec ℕ n → T3\n\
         abbrev gM : T3 → ℕ\ngM (tk3 b k n nil) = k\n\
         gM (tk3 true zero n (cons {{n = m}} a w)) = gM (tk3 false (suc zero) m w)\n\
         gM (tk3 true (suc k) n (cons {{n = m}} a w)) = gM (tk3 false k m w)\n\
         gM (tk3 false k n (cons {{n = m}} a w)) = gM (tk3 true (suc (suc k)) m w)\n\
         abbrev tM : ℕ\ntM = gM (tk3 true zero (suc (suc zero)) (cons zero (cons zero nil)))\n\
         data WK : ℕ → Type 0 where\n  wk : {{n : ℕ}} → Vec ℕ n → WK n\n\
         data OD : Type 0 where\n  od : {{n : ℕ}} → WK n → OD\n\
         abbrev sum : OD → ℕ\nsum (od (wk nil)) = zero\nsum (od (wk (cons a w))) = suc (sum (od (wk w)))\n\
         abbrev tS : ℕ\ntS = sum (od (wk (cons zero (cons zero nil))))\n"
    );
    // by the clauses: gA counts only the step taken at `true`; gB ends at the flipped field; a
    // second field a split below matched is read too
    assert_eq!(nf(&src, "tA"), "suc zero");
    assert_eq!(nf(&src, "tB1"), "false");
    assert_eq!(nf(&src, "tB2"), "true");
    assert_eq!(nf(&src, "tM"), "suc (suc (suc zero))");
    // the scrutinee inside two indexed wrappers: the match on the inner solves the outer one's
    // index, the pattern compared with has the solution in its place, and the call that varies
    // nothing is admitted
    assert_eq!(nf(&src, "tS"), "suc (suc zero)");
    // a blank at the field is determined by nothing: it is left open
    let blank = format!(
        "{NAT}{VEC}data T2 : Type 0 where\n  tk2 : Bool → (n : ℕ) → Vec ℕ n → T2\n\
         abbrev gU : T2 → Bool\ngU (tk2 b n nil) = b\n\
         gU (tk2 true n (cons {{n = m}} a w)) = gU (tk2 _ m w)\n\
         gU (tk2 false n (cons {{n = m}} a w)) = gU (tk2 true m w)\n"
    );
    assert_eq!(left_open(&blank, "gU"), ["▢"]);
}

/// Every recursive call is checked against its own compilation: the induction hypothesis it
/// was resolved to, read at the parameters it was given, must be the call as written (matches §11.2, §11.8).
/// The right programs below pass.
#[test]
fn right_recursive_calls_are_the_instances_written() {
    let src = format!(
        "{NAT}{VEC}{LIST}abbrev ◌++◌ : {{A : Type 0}} → List A → List A → List A\n[] ++ ys = ys\n(x ∷ xs) ++ ys = x ∷ (xs ++ ys)\n\
         abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         abbrev nest : ℕ → ℕ → ℕ\nnest zero x = x\nnest (suc n) x = nest n (nest n x)\n\
         abbrev ack : ℕ → ℕ → ℕ\nack zero n = suc n\nack (suc m) zero = ack m (suc zero)\n\
         ack (suc m) (suc n) = ack m (ack (suc m) n)\n\
         abbrev mapk : ℕ → (ℕ → ℕ) → ℕ\nmapk zero k = k zero\n\
         mapk (suc n) k = mapk n (λ y. mapk n (λ z. k (suc y)))\n\
         abbrev vsum : (n : ℕ) → Vec ℕ n → ℕ\nvsum n nil = zero\nvsum n (cons {{n = m}} a w) = plus a (vsum m w)\n\
         abbrev vsum2 : {{n : ℕ}} → Vec ℕ n → ℕ\nvsum2 nil = zero\nvsum2 (cons a w) = plus a (vsum2 w)\n\
         abbrev plus2 : ℕ → ℕ → ℕ\nplus2 = elim [ zero ↦ λ m. m | suc (n → h) ↦ λ m. suc (h m) ]\n\
         abbrev idT : Type 0 → Type 0\nidT A = A\n\
         abbrev len : (A : Type 0) → List A → ℕ\nlen A [] = zero\nlen A (x ∷ xs) = suc (len A xs)\n\
         data Ord : Type 0 where\n  oz : Ord\n  osuc : Ord → Ord\n  olim : (ℕ → Ord) → Ord\n\
         abbrev depth : Ord → ℕ → ℕ\ndepth oz k = zero\ndepth (osuc o) k = suc (depth o k)\n\
         depth (olim g) k = depth (g k) (suc k)\n\
         abbrev sw : ℕ → ℕ × ℕ → ℕ\nsw zero (a , b) = a\nsw (suc n) (a , b) = sw n (b , a)\n\
         data Tf : Type 0 where\n  tt ff : Tf\n\
         data IsT : Tf → Type 0 where\n  isT : IsT tt\n\
         abbrev ck : Tf → ℕ → ℕ\nck tt n = n\nck ff n = n\n\
         abbrev «use» : (b : Tf) → ℕ → IsT b → ℕ\n«use» b k p = k\n\
         abbrev fk2 : ℕ → ℕ → ℕ\n\
         fk2 m zero = m\nfk2 m (suc n) = let b : Tf = _ in «use» b (fk2 (ck b m) n) isT\n\
         abbrev t1 : ℕ\nt1 = nest (suc (suc zero)) (suc zero)\n\
         abbrev t2 : ℕ\nt2 = sw (suc zero) (zero , suc zero)\n"
    );
    assert_eq!(nf(&src, "t1"), "suc zero");
    assert_eq!(nf(&src, "t2"), "suc zero");
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        for d in &c.decls {
            assert!(d.errors.is_empty(), "{}: {:?}", d.name, d.errors);
        }
    });
}

/// An argument of a structural call that the induction hypothesis does not take is only compared, never put in the term, so the
/// kernel's check of it at the call is the only one its text gets (matches §11.8). While a metavariable
/// stands in it that check waits; still waiting when the call ends, it is kept for the declaration's
/// horizon. An argument that is taken (`f`'s first) stands in the term, and is refused there. The text below computes to `true` but holds a `vin` whose two components do not
/// agree, which only the kernel checks; `y : ?A` stands in it, and `?A` is solved only by
/// `later`'s last argument, after the whole call.
#[test]
fn a_kept_argument_still_waiting_when_its_call_ends_is_checked_at_the_horizon() {
    let src = |faces: &str| {
        format!(
            "{NAT}{KERNEL_ONLY_PRE}abbrev ign : {{A : Type 0}} → A → ((i : 𝕀) → [ i = 0 ] → Bool) → Bool → Bool\nign y p b = b\n\
             abbrev later : {{A : Type 0}} → (A → ℕ) → A → ℕ\nlater k a = k a\n\
             abbrev f : Bool → ℕ → ℕ\nf true zero = zero\n\
             f true (suc n) = later (λ y. f (ign y (λ i. [ {faces} ]) true) n) zero\n\
             f false n = zero\n\
             abbrev t : ℕ\nt = f true (suc (suc zero))\n"
        )
    };
    // agreeing faces: admitted, and the function computes
    assert_eq!(nf(&src("i = 0 ↦ true | i = 0 ↦ true"), "t"), "zero");
    // the shape written by accident: a `_` of a type with one inhabitant, which only the horizon's
    // own unit pass solves — so the horizon solves units BEFORE it asks about the kept arguments
    let unit = |faces: &str| {
        format!(
            "{NAT}{KERNEL_ONLY_PRE}record One : Type 0 where\n\
             abbrev ign : {{A : Type 0}} → A → ((i : 𝕀) → [ i = 0 ] → Bool) → Bool → Bool\nign y p b = b\n\
             abbrev f : Bool → ℕ → ℕ\nf true zero = zero\n\
             f true (suc n) = f (ign {{A = One}} _ (λ i. [ {faces} ]) true) n\n\
             f false n = zero\n\
             abbrev t : ℕ\nt = f true (suc (suc zero))\n"
        )
    };
    assert_eq!(nf(&unit("i = 0 ↦ true | i = 0 ↦ true"), "t"), "zero");
    // the other positions a hypothesis does not take share the same waiting list: a WRITTEN index
    // column (the hypothesis is at the field's own index) and the MATCHED argument itself
    let index = |faces: &str| {
        format!(
            "{NAT}{KERNEL_ONLY_PRE}{VEC}abbrev later : {{A : Type 0}} → (A → ℕ) → A → ℕ\nlater k a = k a\n\
             abbrev ignY : {{A : Type 0}} → A → ((i : 𝕀) → [ i = 0 ] → Bool) → ℕ → ℕ\nignY y p n = n\n\
             abbrev len : (n : ℕ) → Vec ℕ n → ℕ\nlen _ nil = zero\n\
             len _ (cons {{n = m}} x xs) = later (λ y. suc (len (ignY y (λ i. [ {faces} ]) m) xs)) zero\n\
             abbrev t : ℕ\nt = len _ (cons zero (cons zero nil))\n"
        )
    };
    let matched = |faces: &str| {
        format!(
            "{NAT}{KERNEL_ONLY_PRE}abbrev later : {{A : Type 0}} → (A → ℕ) → A → ℕ\nlater k a = k a\n\
             abbrev ignY : {{A : Type 0}} → A → ((i : 𝕀) → [ i = 0 ] → Bool) → ℕ → ℕ\nignY y p n = n\n\
             data P : Type 0 where\n  c : ℕ → ℕ → P\n\
             abbrev steps : P → ℕ\nsteps (c zero b) = b\nsteps (c (suc a) zero) = suc a\n\
             steps (c (suc a) (suc b)) = later (λ y. suc (steps (c a (ignY y (λ i. [ {faces} ]) b)))) zero\n\
             abbrev t : ℕ\nt = steps (c (suc zero) (suc zero))\n"
        )
    };
    assert_eq!(
        nf(&index("i = 0 ↦ true | i = 0 ↦ true"), "t"),
        "suc (suc zero)"
    );
    assert_eq!(nf(&matched("i = 0 ↦ true | i = 0 ↦ true"), "t"), "suc zero");
    // (`len`'s index stands in the served term; the matched argument of `steps` in none)
    for (src, name, begins) in [
        (index(KERNEL_ONLY_FACE), "len", KERNELS_WORDS),
        (
            matched(KERNEL_ONLY_FACE),
            "steps",
            "the kernel rejects this recursive call",
        ),
    ] {
        antt_terms::with_large_stack(move |_| {
            let _only = crate::tests::TheDoorLies::here();
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == name).expect("declared");
            let e = d
                .errors
                .first()
                .unwrap_or_else(|| panic!("{name}: an error"));
            assert_eq!(e.kind, KERNELS_KIND, "{name}: {}", e.message.finding());
            let said = e.message.finding();
            assert!(
                said.starts_with(begins) && said.contains(KERNELS_WORDS),
                "{name}: {said}"
            );
        });
    }
    // inside a hole's probe nothing is kept: the probe is recorded and the declaration has a hole
    let probed =
        src(KERNEL_ONLY_FACE).replace("f true (suc n) = later (", "f true (suc n) = {! later (");
    let probed = probed.replace(") n) zero\n", ") n) zero !}\n");
    antt_terms::with_large_stack(move |_| {
        let _only = crate::tests::TheDoorLies::here();
        let c = check_file(&probed, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "f").expect("declared");
        assert_eq!(d.status, crate::session::Status::HasHoles, "{:?}", d.errors);
        assert!(d.errors.is_empty(), "{:?}", d.errors);
    });
    let bad_unit = unit(KERNEL_ONLY_FACE);
    antt_terms::with_large_stack(move |_| {
        let _only = crate::tests::TheDoorLies::here();
        let c = check_file(&bad_unit, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "f").expect("declared");
        let e = d.errors.first().expect("an error");
        assert_eq!(e.kind, KERNELS_KIND, "{}", e.message.finding());
    });
    // what only the kernel refuses: refused once `?A` is known
    let bad = src(KERNEL_ONLY_FACE);
    antt_terms::with_large_stack(move |_| {
        let _only = crate::tests::TheDoorLies::here();
        let c = check_file(&bad, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "f").expect("declared");
        assert_ne!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
        let e = d.errors.first().expect("an error");
        assert_eq!(e.kind, KERNELS_KIND, "{}", e.message.finding());
        assert!(
            e.message.finding().contains(KERNELS_WORDS),
            "{}",
            e.message.finding()
        );
        let at = &bad[e.span.start as usize..e.span.end as usize];
        assert!(at.starts_with("vin "), "{at}");
    });
}

/// In a `mutual` block, a call of a sibling becomes the sibling's hypothesis, which takes neither the
/// data type's parameters nor its indices: what the call WRITES at those columns is only compared
/// with the field's own, never put in the term. So the kernel is asked about that text at the call,
/// as about a structural call's kept argument (matches §11.8); before, ill-typed text there was
/// admitted with no metavariable at all. The text below computes to the right parameter or index
/// but holds a `vin` whose two components do not agree, which only the kernel checks.
#[test]
fn what_a_sibling_call_writes_at_a_parameter_or_index_is_checked_by_the_kernel() {
    let src = |faces: &str| {
        format!(
            "{NAT}{KERNEL_ONLY_PRE}abbrev ignN : {{A : Type 0}} → A → ((i : 𝕀) → [ i = 0 ] → Bool) → ℕ → ℕ\nignN y p b = b\n\
             mutual\n  data P (n : ℕ) : Type 0 where\n    pleaf : P n\n    pnode : Q n → P n\n  \
             data Q (n : ℕ) : Type 0 where\n    qleaf : Q n\n    qnode : P n → Q n\n\
             mutual\n  data Even : ℕ → Type 0 where\n    ezero : Even zero\n    esuc : {{n : ℕ}} → Odd n → Even (suc n)\n  \
             data Odd : ℕ → Type 0 where\n    osuc : {{n : ℕ}} → Even n → Odd (suc n)\n\
             abbrev mutual\n  fp : (n : ℕ) → P n → ℕ\n  fp n pleaf = n\n  \
             fp n (pnode q) = gq (ignN zero (λ i. [ {faces} ]) n) q\n  \
             gq : (n : ℕ) → Q n → ℕ\n  gq n qleaf = n\n  gq n (qnode p) = fp n p\n\
             abbrev mutual\n  dE : (n : ℕ) → Even n → ℕ\n  dE _ ezero = zero\n  \
             dE _ (esuc {{n = m}} o) = suc (dO (ignN zero (λ i. [ {faces} ]) m) o)\n  \
             dO : (n : ℕ) → Odd n → ℕ\n  dO _ (osuc e) = suc (dE _ e)\n\
             abbrev t1 : ℕ\nt1 = fp (suc zero) (pnode (qnode pleaf))\n\
             abbrev t2 : ℕ\nt2 = dE _ (esuc (osuc ezero))\n"
        )
    };
    // agreeing faces: both blocks admitted, and they compute
    let good = src("i = 0 ↦ true | i = 0 ↦ true");
    assert_eq!(nf(&good, "t1"), "suc zero");
    assert_eq!(nf(&good, "t2"), "suc (suc zero)");
    // what only the kernel refuses: each block refused at the written argument
    let bad = src(KERNEL_ONLY_FACE);
    antt_terms::with_large_stack(move |_| {
        let _only = crate::tests::TheDoorLies::here();
        let c = check_file(&bad, antt_terms::StackBudget::UNLIMITED);
        for (name, what) in [("fp", "a parameter"), ("dE", "an index")] {
            let d = c.decls.iter().find(|d| d.name == name).expect("declared");
            assert_ne!(
                d.status,
                crate::session::Status::Admitted,
                "{name} ({what})"
            );
            let e = d
                .errors
                .first()
                .unwrap_or_else(|| panic!("{name}: an error"));
            assert_eq!(e.kind, KERNELS_KIND, "{name}: {}", e.message.finding());
            assert!(
                e.message.finding().contains(KERNELS_WORDS),
                "{name}: {}",
                e.message.finding()
            );
            assert!(
                e.span.end > e.span.start
                    && KERNEL_ONLY_FACE.contains(&bad[e.span.start as usize..e.span.end as usize]),
                "{name}: {}",
                &bad[e.span.start as usize..e.span.end as usize]
            );
        }
    });
}

/// An implicit proof that a recursive call leaves UNWRITTEN must have the type that the call's other arguments give its position (matches §11.2, §11.8). Where the call repeats them
/// the function is admitted, and computes. Where it moves one, nothing is chosen for the proof.
#[test]
fn an_unwritten_kept_position_must_fit_the_calls_other_arguments() {
    let src = |call: &str| {
        format!(
            "{NAT}data W : (n m : ℕ) → Id ℕ n m → Type 0 where\n  mkW : (n : ℕ) → W n n refl\n\
             abbrev g : (n m : ℕ) → {{e : Id ℕ n m}} → W n m e → ℕ → ℕ\n\
             g n m {{e = refl}} w zero = zero\n\
             g n m {{e = refl}} w (suc j) = suc ({call})\n\
             abbrev t : ℕ\nt = g zero zero (mkW zero) (suc (suc zero))\n"
        )
    };
    // the call at the hypothesis's arguments: admitted, and it computes
    assert_eq!(nf(&src("g n m w j"), "t"), "suc (suc zero)");
    // the call moves the index that the unwritten proof relates: no proof of `Id ℕ (suc n) n` is made up; it is left open, and the blank with it
    assert_eq!(
        left_open(&src("g (suc n) m _ j"), "g"),
        ["g … {e = ▢}", "▢"]
    );
}

/// The same where the call goes through the course-of-values memo. Here `{e}` is kept as `refl` and
/// determined by the result type only. The first text below is refused where its comment says.
#[test]
fn an_unwritten_kept_position_is_tested_again_once_the_calls_index_is_known() {
    let src = |sig: &str, clauses: &str, use_: &str| {
        format!(
            "{NAT}abbrev chkN : ℕ → (a b : ℕ) → Id ℕ a b → ℕ\nchkN r a b e = r\n\
             data T : (n m : ℕ) → Id ℕ n m → Type 0 where\n  mkT : (n : ℕ) → T n n refl\n\
             abbrev useT : {{n m : ℕ}} → {{e : Id ℕ n m}} → T n m e → ℕ\nuseT x = zero\n\
             abbrev snd : {{A : Type 0}} → ℕ → A → A\nsnd k a = a\n\
             abbrev keepT : {{n m : ℕ}} → {{e : Id ℕ n m}} → T n m e → T n m e\nkeepT x = x\n\
             abbrev downT : {{n : ℕ}} → T (suc n) (suc n) Prim.refl → T n n Prim.refl\ndownT {{n = n}} x = mkT n\n\
             {sig}\n{clauses}\nabbrev t : ℕ\nt = {use_}\n"
        )
    };
    let refused = |s: String| {
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&s, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == "g").expect("declared");
            assert_ne!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
            let e = d.errors.first().expect("an error");
            (e.kind.name(), e.message.finding())
        })
    };
    // the moved index an implicit the call leaves unwritten, through the memo (two constructors deep)
    let memo = |wrap: &str| {
        src(
            "abbrev g : {n : ℕ} → (m : ℕ) → {e : Id ℕ n m} → ℕ → T n m e",
            &format!(
                "g m {{e = refl}} zero = mkT m\ng m {{e = refl}} (suc zero) = mkT m\n\
                 g m {{e = refl}} (suc (suc j)) = {wrap} (g m j)"
            ),
            "useT (g {n = zero} zero {e = refl} (suc (suc (suc (suc zero)))))",
        )
    };
    assert_eq!(nf(&memo("keepT"), "t"), "zero");
    // (A recursive call is read as any application is, docs/elaborator/matches/ §13.6: what is wrong is told where `downT` takes the call, whose `{n}` the expected type has decided and whose
    // `{e}` is still open, and is shown so.)
    let (kind, msg) = refused(memo("downT"));
    assert_eq!(kind, "TypeMismatch", "{msg}");
    assert!(
        msg.contains("but this has type `T (suc (?0 m j)) m (?1 m j)`"),
        "{msg}"
    );
    // one constructor deep: neither the right call, whose `{e}` only its resolution determined, nor the user's mistake is determined as written (matches §13)
    let deep1 = |b: &str| {
        src(
            "abbrev g : (n m : ℕ) → {e : Id ℕ n m} → ℕ → T n m e",
            &format!(
                "g n m {{e = refl}} zero = mkT n\n\
                 g n m {{e = refl}} (suc j) = let u : ℕ = _ in snd (chkN (useT (g u m j)) u {b} Prim.refl) (mkT n)"
            ),
            "useT (g zero zero {e = refl} (suc (suc zero)))",
        )
    };
    // What the call leaves open is the declaration's obligation, told at its own place with what to write there and at which type: docs/elaborator/matches/ §9.7. Of the right call that is
    // `Id ℕ n n`. Of the user's mistake it is `Id ℕ (suc n) n`, which nothing can fill: the type says where the two differ. A listed loss of words; neither text is admitted.
    let owed = |text: String| {
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&text, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == "g").expect("declared");
            assert_eq!(d.status, crate::session::Status::Unsolved, "{:?}", d.errors);
            (d.obligations.iter())
                .map(|o| {
                    let by = &o.decided_by[0];
                    (
                        o.origin.describe.clone(),
                        by.edit.clone(),
                        by.slot_type.glued.clone(),
                    )
                })
                .collect::<Vec<_>>()
        })
    };
    for (b, slot) in [("n", "Id ℕ n n"), ("(suc n)", "Id ℕ (suc n) n")] {
        assert_eq!(
            owed(deep1(b)),
            [(
                "the implicit argument {e} of `useT`".to_string(),
                "useT {e = ▢}".to_string(),
                slot.to_string()
            )],
            "{b}"
        );
    }
}

/// A `_` at a type with one element (a record with no fields) that no comparison meets is given its
/// value by the horizon; a kernel question asked in the middle of the declaration about a type that
/// mentions it (beneath a path constructor's case an earlier clause's body stands in the boundary of
/// the type the next split must produce) gives it that value first: forced, nothing chosen (§5.2).
#[test]
fn a_units_blank_does_not_stop_a_kernel_question_asked_before_the_horizon() {
    let src = format!(
        "{NAT}data W : Type 0 where\n  wk : ℕ → W\nabbrev unw : W → ℕ\nunw (wk n) = n\n\
         record One : Type 0 where\n\
         abbrev ignW : {{A : Type 0}} → A → W → W\nignW y w = w\n\
         data RR : Type 0 where\n  rr : W → RR\n\
         data S1 : Type 0 where\n  base : S1\n  loop : (i : 𝕀) → S1 [ i = 0 ↦ base | i = 1 ↦ base ]\n\
         abbrev c0 : S1 → RR → ℕ → ℕ\n\
         c0 base (rr a) zero = unw a\n\
         c0 base (rr a) (suc k) = c0 base (rr (ignW {{A = One}} _ a)) k\n\
         c0 (loop i) (rr a) zero = unw a\n\
         c0 (loop i) (rr a) (suc k) = c0 (loop i) (rr (ignW {{A = One}} _ a)) k\n\
         abbrev t : ℕ\nt = c0 base (rr (wk (suc zero))) (suc (suc zero))\n"
    );
    assert_eq!(nf(&src, "t"), "suc zero");
    // three sibling questions, with no higher inductive type:
    // a `where`-bound function's signature, an `elim … as`'s goal, and `rw`'s goal
    let pre = format!(
        "{NAT}data W : Type 0 where\n  wk : ℕ → W\nrecord One : Type 0 where\n\
         abbrev ignW : {{A : Type 0}} → A → W → W\nignW y w = w\n"
    );
    let where_sig = format!(
        "{pre}data Vw (w : W) : Type 0 where\n  vn : Vw w\n  vc : ℕ → Vw w → Vw w\n\
         abbrev hh : W → ℕ\nhh a = go (vc zero vn)\n  where\n  go : Vw (ignW {{A = One}} _ a) → ℕ\n  go vn = zero\n  go (vc n r) = suc (go r)\n\
         abbrev t : ℕ\nt = hh (wk zero)\n"
    );
    assert_eq!(nf(&where_sig, "t"), "suc zero");
    let elim_as = format!(
        "{pre}abbrev P : W → Type 0\nP w = ℕ\nabbrev kk : (w : W) → P w → ℕ\nkk w x = x\n\
         abbrev eg : W → ℕ → ℕ\neg a n = kk (ignW {{A = One}} _ a) (elim n as (λ _. ℕ) [ zero ↦ zero | suc k ↦ k ])\n\
         abbrev t : ℕ\nt = eg (wk zero) (suc (suc zero))\n"
    );
    assert_eq!(nf(&elim_as, "t"), "suc zero");
    let rw_goal = format!(
        "{pre}infix 4 ◌≡◌\nabbrev ◌≡◌ {{ℓ}} : {{A : Type ℓ}} → A → A → Type ℓ\n\
         ◌≡◌ {{A = A}} a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\
         abbrev refl {{ℓ}} : {{A : Type ℓ}} {{a : A}} → a ≡ a\nrefl {{a = a}} = λ _. a\n\
         abbrev Q : W → ℕ → Type 0\nQ w n = n ≡ n\nabbrev kq : (w : W) (n : ℕ) → Q w n → ℕ\nkq w n x = n\n\
         abbrev er : (a : W) (m n : ℕ) → m ≡ n → ℕ\ner a m n e = kq (ignW {{A = One}} _ a) n (rw⁻¹ e refl)\n\
         abbrev t : ℕ\nt = er (wk zero) zero zero refl\n"
    );
    assert_eq!(nf(&rw_goal, "t"), "zero");
    // … and at the data type an `elim` on an expression splits, with and without `as`, and `rw`'s path
    let vw = format!(
        "{pre}abbrev unw : W → ℕ\nunw (wk n) = n\ndata Vw (w : W) : Type 0 where\n  vn : Vw w\n  vc : ℕ → Vw w → Vw w\n\
         abbrev mkV : (w : W) → Vw w\nmkV w = vc zero vn\n"
    );
    let scrut = format!(
        "{vw}abbrev ev : W → ℕ\nev a = elim (mkV (ignW {{A = One}} _ a)) [ vn ↦ zero | vc n r ↦ suc zero ]\n\
         abbrev t : ℕ\nt = ev (wk zero)\n"
    );
    assert_eq!(nf(&scrut, "t"), "suc zero");
    let scrut_as = scrut.replace("_ a)) [ vn", "_ a)) as (λ _. ℕ) [ vn");
    assert_eq!(nf(&scrut_as, "t"), "suc zero");
    let rw_path = format!(
        "{pre}abbrev unw : W → ℕ\nunw (wk n) = n\ninfix 4 ◌≡◌\nabbrev ◌≡◌ {{ℓ}} : {{A : Type ℓ}} → A → A → Type ℓ\n\
         ◌≡◌ {{A = A}} a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\
         abbrev refl {{ℓ}} : {{A : Type ℓ}} {{a : A}} → a ≡ a\nrefl {{a = a}} = λ _. a\n\
         abbrev lem : (w : W) → unw w ≡ unw w\nlem w = refl\n\
         abbrev er2 : (a : W) → unw a ≡ unw a\ner2 a = rw (lem (ignW {{A = One}} _ a)) refl\n\
         abbrev t : ℕ\nt = er2 (wk zero) 0\n"
    );
    assert_eq!(nf(&rw_path, "t"), "zero");
    // nothing is chosen: a blank at ℕ beside the unit's stays undetermined
    let mixed = src.replace(
        "(rr (ignW {A = One} _ a)) k\nc0 (loop",
        "(rr (ignW {A = ℕ} _ (ignW {A = One} _ a))) k\nc0 (loop",
    );
    assert_eq!(left_open(&mixed, "c0"), ["▢"]);
}

/// Something unsolved can reach a call through a VALUE of its context and not through its terms:
/// a blank or a hole bound by a `let`. The call's check then waits, at the call's end (`la`)
/// and at the horizon (`lh`, which also waits on a unit argument);
/// the right call is admitted and the hole is reported as the goal it is.
#[test]
fn a_blank_or_a_hole_behind_a_let_makes_the_calls_check_wait() {
    let src = format!(
        "{NAT}{VEC}data Tf : Type 0 where\n  tt ff : Tf\n\
         abbrev pick : Tf → ℕ → ℕ\npick tt n = n\npick ff n = suc n\n\
         abbrev useb : (b : Tf) → ℕ → Id Tf b tt → ℕ\nuseb b r e = r\n\
         abbrev hu : {{u : Unit {{0}}}} → ℕ → ℕ\nhu n = n\n\
         abbrev la : (n : ℕ) → Vec ℕ n → ℕ\nla n nil = zero\n\
         la n (cons {{n = m}} a w) = let b : Tf = _ in useb b (la (pick b m) w) refl\n\
         abbrev lh : (n : ℕ) → Vec ℕ n → ℕ → ℕ\nlh n nil k = k\n\
         lh n (cons {{n = m}} a w) k = let b : Tf = ? in suc (lh (pick b m) w (hu k))\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let la = c.decls.iter().find(|d| d.name == "la").expect("declared");
        assert!(la.errors.is_empty(), "la: {:?}", la.errors);
        let lh = c.decls.iter().find(|d| d.name == "lh").expect("declared");
        let shown = format!("{:?}", lh.errors);
        assert!(!shown.contains("Internal"), "lh: {shown}");
    });
}

/// A call of a `mutual` sibling is checked against the hypothesis it was compiled to (matches §13),
/// like a call of the function itself. Right programs are admitted and compute: indices written or
/// not, parameters in another order, calls under `λ` and `let`, nested calls. Two arguments swapped
/// by the test hook: refused, now or at the horizon. A user's own type error stays theirs.
#[test]
fn calls_of_a_mutual_sibling_are_the_instances_written() {
    let data = format!(
        "{NAT}abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         abbrev hu : {{u : Unit {{0}}}} → ℕ → ℕ\nhu n = n\n\
         mutual\n  data Even : ℕ → Type 0 where\n    ezero : Even zero\n    esuc : {{n : ℕ}} → Odd n → Even (suc n)\n  \
         data Odd : ℕ → Type 0 where\n    osuc : {{n : ℕ}} → Even n → Odd (suc n)\n\
         mutual\n  data Tree (A : Type 0) : Type 0 where\n    node : A → Forest A → Tree A\n  \
         data Forest (A : Type 0) : Type 0 where\n    fnil : Forest A\n    fcons : Tree A → Forest A → Forest A\n\
         mutual\n  data P (n m : ℕ) : Type 0 where\n    pleaf : P n m\n    pnode : Q n m → P n m\n  \
         data Q (n m : ℕ) : Type 0 where\n    qleaf : Q n m\n    qnode : P n m → Q n m\n"
    );
    let src = format!(
        "{data}\
         abbrev mutual\n  depthE : {{n : ℕ}} → Even n → ℕ\n  depthE ezero = zero\n  depthE (esuc o) = suc (depthO o)\n  \
         depthO : {{n : ℕ}} → Odd n → ℕ\n  depthO (osuc e) = suc (depthE e)\n\
         abbrev mutual\n  dE : (n : ℕ) → Even n → ℕ\n  dE _ ezero = zero\n  dE _ (esuc {{n = m}} o) = suc (dO m o)\n  \
         dO : (n : ℕ) → Odd n → ℕ\n  dO _ (osuc e) = suc (dE _ e)\n\
         abbrev mutual\n  sumT : {{A : Type 0}} → ℕ → ℕ → Tree A → ℕ\n  sumT a b (node x f) = suc (sumF a b f)\n  \
         sumF : {{A : Type 0}} → ℕ → ℕ → Forest A → ℕ\n  sumF a b fnil = a\n  \
         sumF a b (fcons t f) = plus (sumT a b t) (sumF b a f)\n\
         abbrev mutual\n  nsT : {{A : Type 0}} → ℕ → ℕ → Tree A → ℕ\n  nsT a b (node x f) = nsF a b f\n  \
         nsF : {{A : Type 0}} → ℕ → ℕ → Forest A → ℕ\n  nsF a b fnil = a\n  \
         nsF a b (fcons t f) =\n    let c : ℕ = suc b in let k : ℕ → ℕ = λ z. nsT (nsF z c f) (nsT a z t) t in k b\n\
         abbrev mutual\n  fp : (n m : ℕ) → P n m → ℕ\n  fp n m pleaf = n\n  fp n m (pnode q) = gq m n q\n  \
         gq : (m n : ℕ) → Q n m → ℕ\n  gq m n qleaf = m\n  gq m n (qnode p) = fp n m p\n\
         abbrev mutual\n  wT : {{A : Type 0}} → ℕ → ℕ → Tree A → ℕ\n  wT a b (node x f) = a\n  \
         wF : {{A : Type 0}} → ℕ → ℕ → Forest A → ℕ\n  wF a b fnil = a\n  wF a b (fcons t f) = wT (hu b) a t\n\
         abbrev t1 : ℕ\nt1 = depthE (esuc (osuc ezero))\n\
         abbrev t2 : ℕ\nt2 = dE _ (esuc (osuc ezero))\n\
         abbrev t3 : ℕ\nt3 = sumF (suc zero) zero (fcons (node zero fnil) fnil)\n\
         abbrev t4 : ℕ\nt4 = nsF (suc zero) (suc (suc zero)) (fcons (node zero fnil) fnil)\n\
         abbrev t5 : ℕ\nt5 = fp (suc zero) (suc (suc zero)) (pnode (qnode pleaf))\n\
         abbrev t6 : ℕ\nt6 = wF zero (suc zero) (fcons (node zero fnil) fnil)\n"
    );
    for (name, value) in [
        ("t1", "suc (suc zero)"),
        ("t2", "suc (suc zero)"),
        ("t3", "suc (suc zero)"),
        ("t4", "suc (suc zero)"),
        ("t5", "suc zero"),
        ("t6", "suc zero"),
    ] {
        assert_eq!(nf(&src, name), value, "{name}");
    }
    {
        let src = src.clone();
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            for d in &c.decls {
                assert!(d.errors.is_empty(), "{}: {:?}", d.name, d.errors);
            }
        });
    }
    // a USER's mistake in a written index that unification postponed (`c` is unsolved until
    // `pin c refl` is checked) stays the user's error, not antt's defect: the comparison is asked again at the call's end, and told in the rule's own words
    let users = format!(
        "{data}abbrev pin : (b : Bool) → Id Bool b false → ℕ → ℕ\npin b p n = n\n\
         abbrev hsel : Bool → ℕ → ℕ\nhsel true n = n\nhsel false n = suc n\n\
         abbrev mutual\n  wE : (n : ℕ) → Even n → ℕ → ℕ\n  wE _ ezero k = k\n  \
         wE _ (esuc {{n = m}} o) k = let c : Bool = _ in suc (wO (hsel c m) o (pin c refl (suc k)))\n  \
         wO : (n : ℕ) → Odd n → ℕ → ℕ\n  wO _ (osuc {{n = m}} e) k = plus k (wE m e k)\n"
    );
    let (kind, msg, data) = antt_terms::with_large_stack(move |_| {
        let c = check_file(&users, antt_terms::StackBudget::UNLIMITED);
        let e = (c.decls.iter())
            .flat_map(|d| d.errors.iter())
            .next()
            .expect("refused");
        let data = super::matter_decl::in_the_report(e, &users);
        (e.kind.name(), e.message.finding(), data)
    });
    assert_eq!(kind, "NotStructural", "{msg}");
    assert!(
        msg.contains(
            "does not fit the induction hypothesis: its index 1 gives `hsel false m` and `m`"
        ),
        "{msg}"
    );
    assert_eq!(data["call"]["callee"]["spelled"], "wO", "{data}");
}

/// A definition bound after the hypothesis (a `let` in the clause's body) is read alike on both
/// sides of the check of a recursive call against its own compilation (matches §13). The field `y` of
/// `k1` is a parameter the hypothesis takes by reading it off the call's evaluated argument, so
/// the call as compiled holds a let-bound value where the call as written holds the variable.
#[test]
fn a_let_bound_call_written_into_a_field_of_another_call_is_admitted() {
    let num = |n: u32| {
        (0..n).fold("zero".to_string(), |t, _| {
            if t == "zero" {
                "suc zero".into()
            } else {
                format!("suc ({t})")
            }
        })
    };
    let src = format!(
        "{NAT}abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         data LS : Type 0 where\n  nil : LS\n  cons : ℕ → LS → LS\n\
         data K : Type 0 where\n  k1 : LS → ℕ → K\n\
         abbrev fL : K → ℕ → ℕ\nfL (k1 nil y) a = plus y a\n\
         fL (k1 (cons x w) y) a = let r : ℕ = fL (k1 w y) a in fL (k1 w r) a\n\
         abbrev fP : K → ℕ → ℕ\nfP (k1 nil y) a = plus y a\n\
         fP (k1 (cons x w) y) a = let r : ℕ = fP (k1 w y) a in fP (k1 w (plus r r)) a\n\
         abbrev fS : K → ℕ → ℕ\nfS (k1 nil y) a = plus y a\nfS (k1 (cons x w) zero) a = fS (k1 w a) a\n\
         fS (k1 (cons x w) (suc y)) a = let r : ℕ = fS (k1 w (suc y)) a in fS (k1 w r) a\n\
         abbrev f2 : K → ℕ → ℕ\nf2 (k1 nil y) a = plus y a\n\
         f2 (k1 (cons x w) y) a =\n  let r : ℕ = f2 (k1 w y) a in let s : ℕ = f2 (k1 w r) a in f2 (k1 w s) a\n\
         abbrev fF : K → ℕ → ℕ\nfF (k1 nil y) a = plus y a\n\
         fF (k1 (cons x w) y) a = let g : ℕ → ℕ = λ z. fF (k1 w z) a in fF (k1 w (g y)) a\n\
         abbrev fN : K → ℕ → ℕ\nfN (k1 nil y) a = plus y a\n\
         fN (k1 (cons x w) y) a = fN (k1 w (fN (k1 w y) a)) a\n\
         abbrev fO : K → ℕ → ℕ\nfO (k1 nil y) a = plus y a\n\
         fO (k1 (cons x w) y) a = let r : ℕ = fO (k1 w y) a in fO (k1 w y) r\n\
         abbrev fC : K → ℕ → ℕ\nfC (k1 nil y) a = plus y a\n\
         fC (k1 (cons x w) y) a = let r : ℕ = plus y a in fC (k1 w r) a\n\
         abbrev gL : LS → ℕ → ℕ\ngL nil a = a\ngL (cons x w) a = let r : ℕ = gL w a in gL w (plus r r)\n\
         abbrev one : LS\none = cons zero nil\n\
         abbrev l0 : ℕ\nl0 = fL (k1 nil (suc zero)) (suc (suc zero))\n\
         abbrev l1 : ℕ\nl1 = fL (k1 one (suc zero)) (suc (suc zero))\n\
         abbrev l2 : ℕ\nl2 = fL (k1 (cons zero one) (suc zero)) (suc (suc zero))\n\
         abbrev l3 : ℕ\nl3 = fL (k1 (cons (suc zero) (cons (suc (suc zero)) one)) (suc (suc zero))) (suc zero)\n\
         abbrev p1 : ℕ\np1 = fP (k1 one (suc zero)) (suc (suc zero))\n\
         abbrev s0 : ℕ\ns0 = fS (k1 one zero) (suc (suc zero))\n\
         abbrev s1 : ℕ\ns1 = fS (k1 one (suc zero)) (suc (suc zero))\n\
         abbrev t2 : ℕ\nt2 = f2 (k1 one (suc zero)) (suc (suc zero))\n\
         abbrev tF : ℕ\ntF = fF (k1 one (suc zero)) (suc (suc zero))\n\
         abbrev n2 : ℕ\nn2 = fN (k1 (cons zero one) (suc zero)) (suc (suc zero))\n\
         abbrev o1 : ℕ\no1 = fO (k1 one (suc zero)) (suc (suc zero))\n\
         abbrev c1 : ℕ\nc1 = fC (k1 one (suc zero)) (suc (suc zero))\n\
         abbrev g1 : ℕ\ng1 = gL one (suc (suc zero))\n"
    );
    for (name, value) in [
        ("l0", 3),
        ("l1", 5),
        ("l2", 9),
        ("l3", 10),
        ("p1", 8),
        ("s0", 4),
        ("s1", 5),
        ("t2", 7),
        ("tF", 5),
        ("n2", 9),
        ("o1", 4),
        ("c1", 5),
        ("g1", 4),
    ] {
        assert_eq!(nf(&src, name), num(value), "{name}");
    }
    {
        let src = src.clone();
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            for d in &c.decls {
                assert!(d.errors.is_empty(), "{}: {:?}", d.name, d.errors);
            }
        });
    }
}

/// A definition bound above a call may hold another call, and the function has the clauses' values: an own
/// call at the clause's own fields before one at the definition, a sibling's call before an own call, an own
/// call before a sibling's, and an own call before another where a path constructor is matched.
#[test]
fn a_let_that_mentions_the_hypothesis_does_not_pass_another_instance() {
    const W2: &str = "data W2 : Type 0 where\n  w2 : S¹ → ℕ → ℕ → W2\n";
    let pre = format!(
        "{NAT}{CIRCLE}{W2}abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         data LS : Type 0 where\n  nil : LS\n  cons : ℕ → LS → LS\n\
         data K : Type 0 where\n  k1 : LS → ℕ → K\n\
         mutual\n  data Tr : Type 0 where\n    nd : ℕ → Fo → Tr\n  data Fo : Type 0 where\n    fn : Fo\n    fc : Tr → Fo → Fo\n"
    );
    let src = format!(
        "{pre}\
         abbrev fH : K → ℕ → ℕ\nfH (k1 nil y) a = plus y a\n\
         fH (k1 (cons x w) y) a = let r : ℕ = fH (k1 w y) a in fH (k1 w r) a\n\
         abbrev mutual\n  wT : Tr → ℕ → ℕ → ℕ\n  wT (nd x f) y a = wF f y (plus x a)\n  \
         wF : Fo → ℕ → ℕ → ℕ\n  wF fn y a = plus y a\n  wF (fc t f) y a = let r : ℕ = wT t y a in wF f r a\n\
         abbrev mutual\n  vT : Tr → ℕ → ℕ → ℕ\n  vT (nd x f) y a = plus x (plus y a)\n  \
         vF : Fo → ℕ → ℕ → ℕ\n  vF fn y a = plus y a\n  vF (fc t f) y a = let r : ℕ = vF f y a in vT t r a\n\
         abbrev gH : W2 → ℕ → ℕ\ngH (w2 base zero y) acc = plus y acc\n\
         gH (w2 base (suc n) y) acc = let r : ℕ = gH (w2 base n y) acc in gH (w2 base n r) acc\n\
         gH (w2 (loop i) zero y) acc = plus y acc\n\
         gH (w2 (loop i) (suc n) y) acc = let r : ℕ = gH (w2 (loop i) n y) acc in gH (w2 (loop i) n r) acc\n\
         abbrev pH : ℕ\npH = fH (k1 (cons zero (cons zero nil)) (suc zero)) (suc (suc zero))\n\
         abbrev pG : (i : 𝕀) → ℕ\npG i = gH (w2 (loop i) (suc (suc zero)) (suc zero)) (suc zero)\n"
    );
    // as written: admitted, with the clauses' values (9 and 5, by hand)
    {
        let src = src.clone();
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            for d in &c.decls {
                assert!(d.errors.is_empty(), "{}: {:?}", d.name, d.errors);
            }
        });
    }
    assert_eq!(
        nf(&src, "pH"),
        "suc (suc (suc (suc (suc (suc (suc (suc (suc zero))))))))"
    );
    assert_eq!(
        nf(&src, "pG"),
        "λ (i : 𝕀). suc (suc (suc (suc (suc zero))))"
    );
}

/// With a definition (a `let`) between the hypothesis and the call, a call given another instance
/// than the one written is still refused by the check of matches §13, and each program as written is
/// admitted. A `let` that uses the hypothesis writes the call at the clause's own fields; the `let`s of
/// `fC` and `fHY` do not use it, and `fHI` writes that call with no `let`.
#[test]
fn another_instance_is_refused_with_a_definition_above_the_call() {
    const DATA: &str = "abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         data LS : Type 0 where\n  nil : LS\n  cons : ℕ → LS → LS\n\
         data K : Type 0 where\n  k1 : LS → ℕ → K\n";
    let progs: Vec<(&str, String)> = vec![
        ("fC", "abbrev fC : K → ℕ → ℕ\nfC (k1 nil y) a = plus y a\nfC (k1 (cons x w) y) a = let r : ℕ = plus y a in fC (k1 w r) a\n".into()),
        ("fH", "abbrev fH : K → ℕ → ℕ\nfH (k1 nil y) a = plus y a\nfH (k1 (cons x w) y) a = let r : ℕ = fH (k1 w y) a in fH (k1 w r) a\n".into()),
        ("fH2", "abbrev fH2 : K → ℕ → ℕ\nfH2 (k1 nil y) a = plus y a\nfH2 (k1 (cons x w) y) a = let r : ℕ = fH2 (k1 w y) a in let s : ℕ = fH2 (k1 w y) r in fH2 (k1 w s) a\n".into()),
        ("fHF", "abbrev fHF : K → ℕ → ℕ\nfHF (k1 nil y) a = plus y a\nfHF (k1 (cons x w) y) a = let g : ℕ → ℕ = λ z. fHF (k1 w y) z in fHF (k1 w (g y)) a\n".into()),
        ("fHT", "abbrev fHT : K → ℕ → ℕ\nfHT (k1 nil y) a = plus y a\nfHT (k1 (cons x w) y) a = let p : ℕ × ℕ = (fHT (k1 w y) a, y) in fHT (k1 w p.0) a\n".into()),
        ("fHY", "abbrev fHY : K → ℕ → ℕ\nfHY (k1 nil y) a = plus y a\nfHY (k1 (cons x w) y) a = let r : ℕ = y in fHY (k1 w r) a\n".into()),
        ("fHL", "abbrev fHL : K → ℕ → ℕ → ℕ\nfHL (k1 nil y) a = λ z. plus y z\nfHL (k1 (cons x w) y) a = λ z. let r : ℕ = fHL (k1 w y) a z in fHL (k1 w r) a z\n".into()),
        ("fHI", "abbrev fHI : K → ℕ → ℕ\nfHI (k1 nil y) a = plus y a\nfHI (k1 (cons x w) y) a = fHI (k1 w (fHI (k1 w y) a)) a\n".into()),
        ("fHO", "abbrev fHO : K → ℕ → ℕ\nfHO (k1 nil y) a = plus y a\nfHO (k1 (cons x w) y) a = let r : ℕ = fHO (k1 w y) a in fHO (k1 w y) r\n".into()),
        ("fHr", "abbrev fHr : K → ℕ → ℕ\nfHr (k1 nil y) a = plus y a\nfHr (k1 (cons x w) y) a = let r : ℕ = fHr (k1 w y) a in fHr (k1 w r) r\n".into()),
    ];
    for (name, body) in &progs {
        let src = format!("{NAT}{DATA}{body}");
        // right as written: admitted
        {
            let (src, name) = (src.clone(), name.to_string());
            antt_terms::with_large_stack(move |_| {
                let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
                let d = c.decls.iter().find(|d| d.name == name).expect("declared");
                assert!(d.errors.is_empty(), "{name}: {:?}", d.errors);
            });
        }
    }
    // a mutual sibling's call with a let above it
    let sw2 = format!(
        "{NAT}{DATA}mutual\n  data Tr : Type 0 where\n    nd : ℕ → Fo → Tr\n  \
         data Fo : Type 0 where\n    fn : Fo\n    fc : Tr → Fo → Fo\n\
         abbrev mutual\n  bT : ℕ → ℕ → Tr → ℕ\n  bT a b (nd x f) = plus a b\n  \
         bF : ℕ → ℕ → Fo → ℕ\n  bF a b fn = a\n  bF a b (fc t f) = let r : ℕ = bT a a t in bT r (suc b) t\n\
         abbrev pb : ℕ\npb = bF (suc zero) (suc (suc zero)) (fc (nd zero fn) fn)\n"
    );
    assert_eq!(nf(&sw2, "pb"), "suc (suc (suc (suc (suc zero))))");
}

/// Beneath a path constructor's case, a call that holds another recursive call in a field passes
/// matches §13's check that the compiled call is the one written: the field is read off the argument with the
/// hypothesis's point kept a variable, so both sides name the point. The programs compute what their
/// clauses say; given the clause's own pattern as the argument written (test hook), `u` is refused.
#[test]
fn a_call_in_a_field_of_another_call_beneath_a_path_constructor_is_admitted() {
    let num = |n: u32| {
        (0..n).fold("zero".to_string(), |t, _| {
            if t == "zero" {
                "suc zero".into()
            } else {
                format!("suc ({t})")
            }
        })
    };
    const W2: &str = "data W2 : Type 0 where\n  w2 : S¹ → ℕ → ℕ → W2\n";
    let defs = |f: &str, rhs: &dyn Fn(&str) -> String| {
        format!(
            "abbrev {f} : W2 → ℕ → ℕ\n{f} (w2 base zero y) a = plus y a\n{f} (w2 base (suc n) y) a = {}\n\
             {f} (w2 (loop i) zero y) a = plus y a\n{f} (w2 (loop i) (suc n) y) a = {}\n",
            rhs("base"),
            rhs("(loop i)")
        )
    };
    let src = format!(
        "{NAT}{CIRCLE}{W2}abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n{}{}{}{}\
         data LS : Type 0 where\n  nil : LS\n  cons : ℕ → LS → LS\n\
         data WK : Type 0 where\n  wk : S¹ → LS → ℕ → WK\n\
         abbrev fwx : WK → ℕ → ℕ\nfwx (wk base nil y) a = plus y a\n\
         fwx (wk base (cons x l) y) a = fwx (wk base l (fwx (wk base l y) a)) a\n\
         fwx (wk (loop i) nil y) a = plus y a\n\
         fwx (wk (loop i) (cons x l) y) a = fwx (wk (loop i) l (fwx (wk (loop i) l y) a)) a\n\
         abbrev third : W2 → ℕ\nthird (w2 s m y) = y\n\
         abbrev fd : (w : W2) → Id ℕ (third w) (third w) → ℕ → ℕ\nfd (w2 base zero y) e a = plus y a\n\
         fd (w2 base (suc n) y) e a = fd (w2 base n (fd (w2 base n y) e a)) refl a\n\
         fd (w2 (loop i) zero y) e a = plus y a\n\
         fd (w2 (loop i) (suc n) y) e a = fd (w2 (loop i) n (fd (w2 (loop i) n y) e a)) refl a\n\
         abbrev qd : (w : W2) → ℕ → ℕ × Id ℕ (third w) (third w)\nqd (w2 base zero y) a = (plus y a , refl)\n\
         qd (w2 base (suc n) y) a = let r : ℕ × Id ℕ (qd (w2 base n y) a).0 (qd (w2 base n y) a).0 = qd (w2 base n (qd (w2 base n y) a).0) a in (r.0 , refl)\n\
         qd (w2 (loop i) zero y) a = (plus y a , refl)\n\
         qd (w2 (loop i) (suc n) y) a = let r : ℕ × Id ℕ (qd (w2 (loop i) n y) a).0 (qd (w2 (loop i) n y) a).0 = qd (w2 (loop i) n (qd (w2 (loop i) n y) a).0) a in (r.0 , refl)\n\
         abbrev pf : (i : 𝕀) → ℕ\npf i = fd (w2 (loop i) (suc (suc zero)) (suc zero)) refl (suc zero)\n\
         abbrev pq : (i : 𝕀) → ℕ\npq i = (qd (w2 (loop i) (suc (suc zero)) (suc zero)) (suc zero)).0\n\
         abbrev pu : (i : 𝕀) → ℕ\npu i = u (w2 (loop i) (suc (suc zero)) (suc zero)) (suc zero)\n\
         abbrev pm : (i : 𝕀) → ℕ\npm i = um (w2 (loop i) (suc (suc zero)) (suc zero)) (suc zero)\n\
         abbrev pi : (i : 𝕀) → ℕ\npi i = ui (w2 (loop i) (suc (suc zero)) (suc zero)) (suc zero)\n\
         abbrev ps : (i : 𝕀) → ℕ\nps i = us (w2 (loop i) (suc (suc zero)) (suc zero)) (suc zero)\n\
         abbrev px : (i : 𝕀) → ℕ\npx i = fwx (wk (loop i) (cons zero (cons zero nil)) (suc zero)) (suc (suc zero))\n",
        // the inner call written out in the field
        defs("u", &|p| format!("u (w2 {p} n (u (w2 {p} n y) a)) a")),
        // a `let` around the call and a written-out call in one field
        defs("um", &|p| format!(
            "let r : ℕ = um (w2 {p} n y) a in um (w2 {p} n (plus r (um (w2 {p} n y) a))) a"
        )),
        // the inner call bound by a `let` inside the written argument
        defs("ui", &|p| format!(
            "ui (w2 {p} n (let r : ℕ = ui (w2 {p} n y) a in r)) a"
        )),
        // a `let` that holds no call, named by both calls
        defs("us", &|p| format!(
            "let s : ℕ = a in us (w2 {p} n (us (w2 {p} n y) s)) s"
        )),
    );
    // two deep: y + 4a for `u`, `ui`, `us`, `fwx`, `fd` and `qd`; 8y + 15a for `um`. In `fd` a later
    // argument's type, in `qd` the result's, mentions the field that is read off
    for (name, value) in [
        ("pu", 5),
        ("pm", 23),
        ("pi", 5),
        ("ps", 5),
        ("px", 9),
        ("pf", 5),
        ("pq", 5),
    ] {
        assert_eq!(
            nf(&src, name),
            format!("λ (i : 𝕀). {}", num(value)),
            "{name}"
        );
    }
    {
        let src = src.clone();
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            for d in &c.decls {
                assert!(d.errors.is_empty(), "{}: {:?}", d.name, d.errors);
            }
        });
    }
    // a blank at the sibling field beside an indexed field is determined by nothing: it is left open
    let blank = format!(
        "{NAT}{CIRCLE}{VEC}abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         data KV : Type 0 where\n  kv : S¹ → (n : ℕ) → Vec ℕ n → ℕ → KV\n\
         abbrev gb : KV → ℕ → ℕ\ngb (kv base n nil y) a = plus y a\n\
         gb (kv base n (cons {{n = m}} x w) y) a = gb (kv base m w _) (plus x a)\n\
         gb (kv (loop i) n nil y) a = plus y a\n\
         gb (kv (loop i) n (cons {{n = m}} x w) y) a = gb (kv (loop i) m w _) (plus x a)\n\
         abbrev pb : (i : 𝕀) → ℕ\n\
         pb i = gb (kv (loop i) (suc (suc zero)) (cons (suc zero) (cons (suc (suc zero)) nil)) (suc zero)) zero\n"
    );
    assert_eq!(left_open(&blank, "gb")[0], "▢");
    // `uk` recurses beneath `loop i` only, and its end point's clause does not match `m`: the two do not meet at the face by computation
    let only_loop = format!(
        "{NAT}{CIRCLE}{W2}abbrev uk : W2 → ℕ → ℕ\nuk (w2 base m y) a = y\nuk (w2 (loop i) zero y) a = y\n\
         uk (w2 (loop i) (suc n) y) a = uk (w2 (loop i) n (uk (w2 (loop i) n y) a)) a\n\
         abbrev pk : (i : 𝕀) → ℕ\npk i = uk (w2 (loop i) (suc (suc zero)) (suc zero)) (suc zero)\n"
    );
    assert_eq!(first_error(&only_loop, "uk").0, "BoundaryMismatch");
}

/// A field of a call that is only STUCK on a metavariable (`ck b a` with `b` a `_` solved later) is a
/// term the user wrote: it is read off the call like any other (matches §11.2, §11.8). A metavariable standing there
/// by itself, a `_`, is the field's current value, also where a tuple pattern takes the field apart;
/// a projection the user writes of one is a term written. The programs evaluate as their clauses say.
#[test]
fn a_field_stuck_on_a_metavariable_is_read_off_the_call() {
    let num = |n: u32| {
        (0..n).fold("zero".to_string(), |t, _| {
            if t == "zero" {
                "suc zero".into()
            } else {
                format!("suc ({t})")
            }
        })
    };
    let src = format!(
        "pub {NAT}abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         pub data LS : Type 0 where\n  nil : LS\n  cons : ℕ → LS → LS\n\
         pub data K : Type 0 where\n  k1 : LS → ℕ → K\n\
         pub data Tf : Type 0 where\n  tt ff : Tf\n\
         pub data IsT : Tf → Type 0 where\n  isT : IsT tt\n\
         abbrev pub ck : Tf → ℕ → ℕ\nck tt n = n\nck ff n = suc n\n\
         abbrev pub «use» : (b : Tf) → ℕ → IsT b → ℕ\n«use» b k p = k\n\
         abbrev pub fQ : K → ℕ → ℕ\nfQ (k1 nil y) a = plus y a\n\
         fQ (k1 (cons x w) y) a = let b : Tf = _ in «use» b (fQ (k1 w (ck b a)) a) isT\n\
         abbrev pub fR : K → ℕ → ℕ\nfR (k1 nil y) a = plus y a\n\
         fR (k1 (cons x w) y) a = let b : Tf = _ in «use» b (fR (k1 w (ck b y)) a) isT\n\
         pub data IsD : (ℕ × ℕ) → ℕ → Type 0 where\n  isD : (n : ℕ) → IsD (n , n) n\n\
         abbrev pub useD : (p : ℕ × ℕ) → (n : ℕ) → ℕ → IsD p n → ℕ\nuseD p n k e = k\n\
         pub data IsS : (ℕ → ℕ) → Type 0 where\n  isS : IsS suc\n\
         abbrev pub useG : (g : ℕ → ℕ) → ℕ → IsS g → ℕ\nuseG g k p = k\n\
         abbrev pub fG : K → ℕ → ℕ\nfG (k1 nil y) a = plus y a\n\
         fG (k1 (cons x w) y) a = let g : ℕ → ℕ = _ in useG g (fG (k1 w (g a)) a) isS\n\
         abbrev pub fP : K → ℕ → ℕ\nfP (k1 nil y) a = plus y a\n\
         fP (k1 (cons x w) y) a = let p : ℕ × ℕ = _ in useD p a (fP (k1 w p.0) a) (isD a)\n\
         abbrev pub two : LS\ntwo = cons zero (cons zero nil)\n\
         abbrev pub vq : ℕ\nvq = fQ (k1 two (suc zero)) (suc (suc zero))\n\
         abbrev pub vr : ℕ\nvr = fR (k1 two (suc zero)) (suc (suc zero))\n\
         abbrev pub vp : ℕ\nvp = fP (k1 two (suc zero)) (suc (suc zero))\n\
         abbrev pub vg : ℕ\nvg = fG (k1 two (suc zero)) (suc (suc zero))\n"
    );
    {
        let src = src.clone();
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            for d in &c.decls {
                assert!(d.errors.is_empty(), "{}: {:?}", d.name, d.errors);
            }
        });
    }
    // with y = 1, a = 2: `fQ` and `fP` move the field to a, a + a = 4; `fR` keeps it, y + a = 3;
    // `fG` makes it suc a both times: (a + 1) + a = 5
    for (name, value) in [("vq", 4), ("vr", 3), ("vp", 4), ("vg", 5)] {
        assert_eq!(nf(&src, name), num(value), "{name}");
    }
    // a blank standing there by itself is determined by nothing: it is left open,
    // also where a tuple pattern takes the field apart
    let blanks = format!(
        "{NAT}abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         data LS : Type 0 where\n  nil : LS\n  cons : ℕ → LS → LS\n\
         data K : Type 0 where\n  k1 : LS → ℕ → K\n\
         abbrev fB : K → ℕ → ℕ\nfB (k1 nil y) a = plus y a\nfB (k1 (cons x w) y) a = fB (k1 w _) (suc a)\n\
         data KT : Type 0 where\n  kt : LS → (ℕ × ℕ) → KT\n\
         abbrev fT : KT → ℕ → ℕ\nfT (kt nil (p , q)) a = plus p (plus q a)\n\
         fT (kt (cons x w) (p , q)) a = fT (kt w _) (suc a)\n"
    );
    for f in ["fB", "fT"] {
        assert_eq!(left_open(&blanks, f), ["▢"], "{f}");
    }
}

/// A hole where a call must get smaller leaves a sketch with its goals (matches 16.6 (c)).
#[test]
fn a_hole_at_the_argument_that_gets_smaller_is_a_goal() {
    use crate::session::Status::{HasHoles, Rejected};
    let one = "f : ℕ → ℕ\nf zero = zero\n";
    for (text, status, goals) in [
        (format!("{one}f (suc n) = suc (f ?)\n"), HasHoles, 1),
        (format!("{one}f (suc zero) = zero\nf (suc (suc n)) = f (suc ?)\n"), HasHoles, 1),
        ("f : ℕ → ℕ → ℕ\nf zero m = ?\nf (suc n) m = f ? (f n (f ? ?))\n".to_string(), HasHoles, 4),
        (
            "mutual\n  f : ℕ → ℕ\n  f zero = zero\n  f (suc n) = g ?\n  g : ℕ → ℕ\n  g zero = zero\n  g (suc n) = f n\n".to_string(),
            HasHoles,
            1,
        ),
        (
            "f : ℕ → ℕ → ℕ\nf zero m = m\nf (suc n) zero = n\nf (suc n) (suc m) = f (suc n) ?\n".to_string(),
            HasHoles,
            1,
        ),
        // an implicit of the argument beside the call is read off the call
        (
            format!("h : (x : ℕ) → Id ℕ x x → ℕ\nh x p = x\nat : {{a : ℕ}} → Id ℕ a a\nat = refl\n{one}f (suc n) = h (f ?) at\n"),
            HasHoles,
            1,
        ),
        // no part of the pattern to pass; under a function; at an argument on which the clause does not match
        ("f : ℕ → ℕ\nf zero = f ?\nf (suc n) = n\n".to_string(), Rejected, 0),
        (format!("g : ℕ → ℕ\ng n = n\n{one}f (suc n) = f (g ?)\n"), Rejected, 0),
        ("f : ℕ → ℕ → ℕ\nf zero m = m\nf (suc n) m = f (suc n) ?\n".to_string(), Rejected, 0),
    ] {
        let src = format!("{NAT}{text}");
        let seen = antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let f = c.decls.iter().find(|d| d.name == "f").expect("f");
            (f.status, if f.errors.is_empty() { f.goals.len() } else { 0 }, f.obligations.is_empty())
        });
        assert_eq!(seen, (status, goals, true), "{text}");
    }
}

/// One call writes its part and the other leaves it out. Not where a parameter's value could make the blank the pattern's constructor.
#[test]
fn a_blank_is_read_beside_a_call_that_writes_its_part() {
    use crate::session::Status::{Admitted, Rejected};
    let data = |held: &str| {
        format!(
            "{NAT}data T : Type 0 where\n  leaf : T\n  node : T → T → T\nboth : ℕ → ℕ → ℕ\nboth a b = a\nmod _ (h : T → T) where\n\
             \x20 data All : T → Type 0 where\n    aleaf : All leaf\n    anode : {{l r : T}} → All {held} → All r → All (node l r)\n\
             \x20 f : (t : T) → All t → ℕ\n  f leaf a = zero\n  f (node l r) (anode p q) = both "
        )
    };
    for (held, body, status) in [
        ("l", "(f _ p) (f r q)", Admitted),
        ("l", "(f l p) (f _ q)", Admitted),
        ("leaf", "(f _ p) (f r q)", Admitted),
        ("(h l)", "(f _ p) (f r q)", Rejected),
    ] {
        let src = format!("{}{body}\n", data(held));
        let seen = antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            c.decls.iter().find(|d| d.name == "f").expect("f").status
        });
        assert_eq!(seen, status, "{held}: {body}");
    }
}

/// The part `sub t̄` that a call passes is read from its text only once its own check no longer waits.
#[test]
fn a_call_waits_while_the_part_that_it_passes_waits_for_its_type() {
    use crate::session::Status::{Admitted, HasHoles};
    let data = format!(
        "{NAT}abbrev add : ℕ → ℕ → ℕ\nadd zero n = n\nadd (suc m) n = suc (add m n)\n\
         data Acc : ℕ → Type 0 where\n  acc : {{n : ℕ}} → ((m : ℕ) → Bool → Acc m) → Acc n\n\
         data Q : ℕ → Type 0 where\n  q : (n : ℕ) → Acc n → Q n\n"
    );
    let whole = "f : (a : ℕ) → Acc a → ℕ\nf a (acc sub) = f (add a a) (sub ? ?)\n";
    let beneath = "f : (n : ℕ) → Q n → ℕ\nf n (q k (acc sub)) = ";
    for (text, status) in [
        (whole.to_string(), HasHoles),
        (format!("{beneath}f (add n n) (q ? (sub ? ?))\n"), HasHoles),
        (
            format!(
                "{beneath}let m : ℕ = _ in let r : ℕ = f (add n n) (q (add m n) (sub (add n m) true)) in let e : Id ℕ m n = refl in r\n"
            ),
            Admitted,
        ),
    ] {
        let src = format!("{data}{text}");
        let seen = antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let f = c.decls.iter().find(|d| d.name == "f").expect("f");
            (f.status, f.errors.len())
        });
        assert_eq!(seen, (status, 0), "{text}");
    }
}

/// A function under a block whose header has a hole is a sketch, like one with a hole of its own: it is never admitted, and what its
/// clauses leave open may hang on that hole's filling. So its clauses are not read as a finished function's are, and nothing is refused
/// that a filling could mend (s5 §5.7; once a known fault, where both functions ended in an internal error).
#[test]
fn a_function_under_a_header_with_a_hole_is_a_sketch() {
    use crate::session::Status;
    let data = format!(
        "{NAT}abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         data LS : Type 0 where\n  nil : LS\n  cons : ℕ → LS → LS\n\
         data K : Type 0 where\n  k1 : LS → ℕ → K\n\
         data P : ℕ → Type 0 where\n  mk : (n : ℕ) → P n\n\
         abbrev R : K → Type 0\nR (k1 l n) = P n\n\
         abbrev tie : {{A B : Type 0}} → A → A → B → B\ntie u v r = r\n"
    );
    let seen = |header: &str, function: &str, name: &'static str| {
        let src = format!("{data}mod _ ({header}) where\n{function}");
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == name).expect(name);
            let kinds: Vec<String> = d.errors.iter().map(|e| e.kind.name()).collect();
            (d.status, kinds)
        })
    };
    // the blank is decided by the type of `e`: nothing is refused while that is a hole, and the function is admitted once it is filled
    let f = "  abbrev f : (k : K) → ℕ → R k\n  f (k1 nil y) a = mk y\n  f (k1 (cons x w) y) a = tie e (f (k1 w _) (suc a)) (mk y)\n";
    assert_eq!(seen("e : ?", f, "f"), (Status::HasHoles, Vec::new()));
    assert_eq!(
        seen("e : P (suc zero)", f, "f"),
        (Status::Admitted, Vec::new())
    );
    // a blank that nothing decides: told once the header is filled
    let fb = "  abbrev fB : K → ℕ → ℕ\n  fB (k1 nil y) a = plus y a\n  fB (k1 (cons x w) y) a = fB (k1 w _) (suc a)\n";
    assert_eq!(seen("z : ?", fb, "fB"), (Status::HasHoles, Vec::new()));
    assert_eq!(seen("z : ℕ", fb, "fB"), (Status::Unsolved, Vec::new()));
}

/// The check of a recursive call against its own compilation (matches §11.8) also covers a call through a
/// hypothesis bound beneath a path constructor's pattern (a line over the cube's dimensions, or at
/// the leaf its re-presented point) and a section (compared by η). The programs below are admitted
/// and compute; given another instance as what was written (test hook), each is antt's own error.
#[test]
fn recursive_calls_beneath_a_path_constructor_and_sections_are_checked() {
    const SUSP: &str = "data Susp (A : Type 0) : Type 0 where\n  north south : Susp A\n  merid : (a : A) (i : 𝕀) → Susp A [ i = 0 ↦ north | i = 1 ↦ south ]\n";
    const WRAP: &str = "data Wrap : Type 0 where\n  w : S¹ → ℕ → Wrap\n";
    let src = format!(
        "{NAT}{CIRCLE}{SUSP}{WRAP}\
         abbrev halve : Susp ℕ → ℕ\nhalve north = zero\nhalve south = zero\nhalve (merid zero i) = zero\n\
         halve (merid (suc m) i) = halve (merid m i)\n\
         abbrev uw : Wrap → ℕ → ℕ\nuw (w base zero) acc = acc\nuw (w base (suc n)) acc = uw (w base n) (suc acc)\n\
         uw (w (loop i) zero) acc = acc\nuw (w (loop i) (suc n)) acc = uw (w (loop i) n) (suc acc)\n\
         abbrev tb : Wrap → ℕ → ℕ\ntb (w base zero) acc = acc\ntb (w base (suc n)) acc = tb (w base n) (suc acc)\n\
         tb (w (loop i) zero) acc = acc\n\
         tb (w (loop i) (suc n)) acc = hcom 0 1 (tb (w (loop i) n) (suc acc)) [ i = 0 ↦ j. tb (w (loop i) n) (suc acc) | i = 1 ↦ j. tb (w (loop i) n) (suc acc) ]\n\
         data WB : Type 0 where\n  leaf : WB\n  sup : Bool → (ℕ → WB) → WB\n\
         abbrev fw : S¹ → WB → ℕ → ℕ\nfw base leaf acc = acc\nfw base (sup b x1) acc = fw base (x1 zero) (suc acc)\n\
         fw (loop i) leaf acc = acc\nfw (loop i) (sup b x1) acc = fw (loop i) (x1 zero) (suc acc)\n\
         abbrev ap : (ℕ → ℕ) → ℕ → ℕ\nap f x = f x\n\
         abbrev sec : ℕ → ℕ → ℕ\nsec zero m = m\nsec (suc n) m = suc (ap (sec n) m)\n\
         abbrev sec2 : ℕ → ℕ → ℕ → ℕ\nsec2 zero a b = a\nsec2 (suc n) a b = ap (sec2 n b) a\n\
         abbrev pu : (i : 𝕀) → ℕ\npu i = uw (w (loop i) (suc (suc zero))) (suc zero)\n\
         abbrev pt : (i : 𝕀) → ℕ\npt i = tb (w (loop i) (suc (suc zero))) (suc zero)\n\
         abbrev ps : ℕ\nps = sec (suc (suc zero)) (suc zero)\n\
         abbrev ps2 : ℕ\nps2 = sec2 (suc zero) zero (suc zero)\n"
    );
    antt_terms::with_large_stack({
        let src = src.clone();
        move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            for d in &c.decls {
                assert!(d.errors.is_empty(), "{}: {:?}", d.name, d.errors);
            }
        }
    });
    assert_eq!(nf(&src, "pu"), "λ (i : 𝕀). suc (suc (suc zero))");
    assert_eq!(nf(&src, "pt"), "λ (i : 𝕀). suc (suc (suc zero))");
    assert_eq!(nf(&src, "ps"), "suc (suc (suc zero))");
    // (the section `sec2 n b` swaps the last two arguments at each step: one step from `zero , suc zero`)
    assert_eq!(nf(&src, "ps2"), "suc zero");
}

/// A hypothesis that cannot be had, and the matched variable where a call puts it into the term.
#[test]
fn a_named_hypothesis_and_the_matched_variable_are_held_wherever_they_stand() {
    let src = format!(
        "{NAT}{CIRCLE}data Empty : Type 0 where\n\
         data V : ℕ → Type 0 where\n  nil : V zero\n  cons : {{n : ℕ}} → Empty → V n → V (suc n)\n\
         data O : Type 0 where\n  oz : O\n  lim : (ℕ → O) → O\n\
         dimension : S¹ → ℕ\ndimension s = elim s as (λ _. ℕ) [ base ↦ zero | loop (i → h) ↦ h ]\n\
         no_motive : S¹ → ℕ\nno_motive s = elim s [ base ↦ zero | loop (i → h) ↦ zero ]\n\
         absurd : V (suc zero) → ℕ\nabsurd v = elim v [ cons e (r → h) ↦ elim e [ ] ]\n\
         served : {{n : ℕ}} → V n → ℕ\nserved = elim [ nil ↦ zero | cons e (r → h) ↦ elim e [ ] ]\n\
         infixl 6 ◌⊕◌\n◌⊕◌ : ℕ → ℕ → ℕ\nzero ⊕ y = y\nsuc m ⊕ y = elim y [ zero ↦ zero | suc k ↦ (m ⊕◌) y ]\n\
         infix 4 ◌⊗◌⊘◌\n◌⊗◌⊘◌ : ℕ → ℕ → ℕ → ℕ\ny ⊗ c ⊘ zero = c\ny ⊗ c ⊘ suc m = elim y [ zero ↦ zero | suc k ↦ (y ⊗◌⊘ m) c ]\n\
         beyond : ℕ → ℕ → ℕ\nbeyond zero = λ y. y\nbeyond (suc m) = λ y. elim y [ zero ↦ zero | suc k ↦ beyond m y ]\n\
         limit : ℕ → O → ℕ\nlimit y oz = zero\nlimit y (lim g) = elim y [ zero ↦ zero | suc k ↦ limit y (g y) ]\n\
         line : ℕ → ℕ → (i : 𝕀) → ℕ [ ]\nline zero y i = y\nline (suc m) y i = elim y [ zero ↦ zero | suc k ↦ line m y i ]\n\
         kept : ℕ → ℕ → (i : 𝕀) → ℕ [ ]\nkept y zero i = y\nkept y (suc m) i = elim y [ zero ↦ zero | suc k ↦ kept y m i ]\n"
    );
    let said = antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        (c.decls.iter())
            .filter_map(|d| Some(format!("{} {}", d.name, d.errors.first()?.kind.name())))
            .collect::<Vec<_>>()
    });
    let refused = [
        "dimension ConstructorArity",
        "no_motive ConstructorArity",
        "absurd NotStructural",
        "◌⊕◌ ScrutineeInCase",
        "beyond ScrutineeInCase",
        "limit ScrutineeInCase",
        "line ScrutineeInCase",
    ];
    assert_eq!(said, refused);
}

/// A column that a tail `elim [ … ]` chain introduces below the node is no member of a
/// re-presented point's telescope; a section that leaves it unwritten beneath a path constructor's
/// case is a section all the same for the check of the call, and is admitted as it was.
#[test]
fn a_section_in_a_tail_elim_chain_beneath_a_path_constructor_is_checked_as_a_section() {
    let src = format!(
        "{NAT}{CIRCLE}abbrev apn : (ℕ → ℕ) → ℕ → ℕ\napn g x = g x\n\
         abbrev ts : (s : S¹) → ℕ → ℕ → ℕ\nts base zero = elim [ zero ↦ zero | suc m ↦ m ]\n\
         ts base (suc n) = elim [ zero ↦ apn (ts base n) zero | suc m ↦ apn (ts base n) (suc (suc m)) ]\n\
         ts (loop i) zero = elim [ zero ↦ zero | suc m ↦ m ]\n\
         ts (loop i) (suc n) = elim [ zero ↦ apn (ts (loop i) n) zero | suc m ↦ apn (ts (loop i) n) (suc (suc m)) ]\n\
         abbrev qts : ℕ\nqts = ts base (suc (suc zero)) (suc (suc (suc zero)))\n"
    );
    antt_terms::with_large_stack({
        let src = src.clone();
        move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            for d in &c.decls {
                assert!(d.errors.is_empty(), "{}: {:?}", d.name, d.errors);
            }
        }
    });
    // by the clauses: 3 ↦ 4 ↦ 5, then the base row's `suc m ↦ m`
    assert_eq!(nf(&src, "qts"), "suc (suc (suc (suc zero)))");
}

/// A tuple whose type mentions the argument that is matched on a path constructor, taken apart in the path constructor's clauses alone, beneath a LATER match that the end point's
/// clauses make alike. The functions are admitted, and compute at the point and along the path.
#[test]
fn a_tuple_typed_over_a_path_constructors_argument_is_taken_apart_beneath_a_later_match() {
    let src = format!(
        "{NAT}{CIRCLE}data Q (s : S¹) : Type 0 where\n  qa qb : Q s\n\
         abbrev f : (s : S¹) → ℕ → (Q s × ℕ) → ℕ\nf base zero p = zero\nf base (suc k) p = zero\n\
         f (loop i) zero (q , m) = zero\nf (loop i) (suc k) (q , m) = zero\n\
         abbrev fv : ℕ\nfv = f base zero (qa , zero)\n\
         abbrev h : (s : S¹) → ℕ → (Q s × ℕ) → ℕ\nh base zero p = p.1\n\
         h base (suc k) p = suc (h base k p)\nh (loop i) zero (q , m) = m\n\
         h (loop i) (suc k) (q , m) = suc (h (loop i) k (q , m))\n\
         abbrev hv : ℕ\nhv = h base (suc (suc zero)) (qb , suc zero)\n\
         abbrev hl : 𝕀 → ℕ\nhl i = h (loop i) (suc (suc zero)) (qb , suc zero)\n\
         abbrev w : (s : S¹) → ℕ → (Q s × ℕ) → ℕ → ℕ\nw base zero p a = a\nw base (suc k) p a = a\n\
         w (loop i) zero (q , m) a = a\nw (loop i) (suc k) (q , m) a = a\n\
         abbrev wl : 𝕀 → ℕ\nwl i = w (loop i) (suc zero) (qa , zero) (suc zero)\n\
         data D (s : S¹) (k : ℕ) : Type 0 where\n  d0 : D s k\n\
         abbrev d : (s : S¹) → (k : ℕ) → D s k → (Q s × ℕ) → D s k\nd base zero a p = a\nd base (suc k) a p = a\n\
         d (loop i) zero a (q , m) = a\nd (loop i) (suc k) a (q , m) = a\n\
         abbrev two : (s : S¹) → ℕ → (Q s × ℕ) → (Q s × ℕ) → ℕ\ntwo base zero p r = r.1\ntwo base (suc k) p r = r.1\n\
         two (loop i) zero (q , m) (q2 , m2) = m2\ntwo (loop i) (suc k) (q , m) (q2 , m2) = m2\n\
         abbrev tl : 𝕀 → ℕ\ntl i = two (loop i) (suc zero) (qa , zero) (qb , suc (suc zero))\n\
         abbrev o : (s : S¹) (k : ℕ) (p : Q s × ℕ) (a : ℕ) (e : Q s) → ℕ\no base zero p a e = a\no base (suc k) p a e = a\n\
         o (loop i) zero (q , m) a e = a\no (loop i) (suc k) (q , m) a e = a\n\
         abbrev ol : 𝕀 → ℕ\nol i = o (loop i) (suc zero) (qa , zero) (suc (suc zero)) qb\n\
         abbrev g : (s : S¹) → (Q s × ℕ) → ℕ → ℕ\ng base p a = a\ng (loop i) (q , m) a = a\n\
         abbrev gl : 𝕀 → ℕ\ngl i = g (loop i) (qa , zero) (suc zero)\n\
         data R (s : S¹) (k : ℕ) : Type 0 where\n  ra rb : R s k\n\
         data KK (s : S¹) (k : ℕ) : Type 0 where\n  mk1 : R s k → (Q s × ℕ) → KK s k\n  \
         mk2 : R s k → (Q s × ℕ) → KK s k\n\
         abbrev kf : (s : S¹) → (k : ℕ) → KK s k → ℕ\nkf s k (mk1 y x) = zero\nkf base zero (mk2 y x) = zero\nkf base (suc k) (mk2 y x) = zero\n\
         kf (loop i) zero (mk2 y (q , m)) = zero\nkf (loop i) (suc k) (mk2 y (q , m)) = zero\n\
         abbrev kf1 : (s : S¹) → (k : ℕ) → KK s k → ℕ\nkf1 s k (mk1 y (q , m)) = zero\n\
         kf1 base zero (mk2 y (q , m)) = zero\nkf1 base (suc k) (mk2 y (q , m)) = zero\nkf1 (loop i) zero (mk2 y (q , m)) = zero\n\
         kf1 (loop i) (suc k) (mk2 y (q , m)) = zero\n\
         abbrev kf2 : (s : S¹) → (k : ℕ) → KK s k → ℕ\nkf2 s k (mk1 y x) = zero\nkf2 base zero (mk2 y x) = zero\nkf2 base (suc k) (mk2 y x) = zero\n\
         kf2 (loop i) zero (mk2 y x) = zero\nkf2 (loop i) (suc k) (mk2 y x) = zero\n\
         data Q2 (s : S¹) (k : ℕ) : Type 0 where\n  q2a q2b : Q2 s k\n\
         abbrev s2 : (s : S¹) (k : ℕ) (p : Q s × ℕ) (t : Q2 s k × ℕ) (c : ℕ) (y : Q2 s k) → ℕ\n\
         s2 base zero p t c y = c\ns2 base (suc k) p t c y = c\ns2 (loop i) zero (q , m) (q2 , m2) c y = c\n\
         s2 (loop i) (suc k) (q , m) (q2 , m2) c y = c\n\
         abbrev s2l : 𝕀 → ℕ\ns2l i = s2 (loop i) (suc zero) (qa , zero) (q2a , zero) (suc zero) q2b\n"
    );
    assert_eq!(nf(&src, "fv"), "zero");
    // recursion through the later split's hypothesis, at the point and along the path
    assert_eq!(nf(&src, "hv"), "suc (suc (suc zero))");
    assert_eq!(nf(&src, "hl"), "λ (i : 𝕀). suc (suc (suc zero))");
    // an argument written AFTER the tuple, which that split binds again before the cube opens
    assert_eq!(nf(&src, "wl"), "λ (i : 𝕀). suc zero");
    let admitted = |n: &str| {
        let (src, n) = (src.clone(), n.to_string());
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == n).expect("declared");
            assert!(d.errors.is_empty(), "{n}: {:?}", d.errors);
        })
    };
    // an argument between the one the later split matches and the tuple, typed over that one
    admitted("d");
    // two tuples the cube owes: the second is bound again over the first one's components
    assert_eq!(nf(&src, "tl"), "λ (i : 𝕀). suc (suc zero)");
    // an argument after the tuple (`a`), then one typed over `s` (`e`): the entries arrive out of
    // the point case's order (`e`, `k`, `a`): `k` stays, `a` and `e` are bound again in that order
    assert_eq!(nf(&src, "ol"), "λ (i : 𝕀). suc (suc zero)");
    // no later split at all: the argument after the tuple is bound again at the untupling's node
    assert_eq!(nf(&src, "gl"), "λ (i : 𝕀). suc zero");
    // the tuple is a constructor's field, after a sibling field whose type mentions the later
    // split's argument; the tuple pattern is written in some of the clauses (`kf`), in all, in none
    admitted("kf");
    admitted("kf1");
    admitted("kf2");
    // a second tuple taken apart later in the same walk: its entries arrive as `y`, `c` and are
    // bound again as `c`, `y`
    assert_eq!(nf(&src, "s2l"), "λ (i : 𝕀). suc zero");
    // a case that does not meet its face is refused as one, not as an internal error
    let bad = format!(
        "{NAT}data T : Type 0 where\n  lf : T\n  nd : T → T\n  \
         sq : (t : T) (i : 𝕀) → T [ i = 0 ↦ nd t | i = 1 ↦ t ]\n\
         data P (t : T) : Type 0 where\n  pa pb : P t\n\
         abbrev b : (t : T) → ℕ → (P t × ℕ) → ℕ\nb lf k p = zero\nb (nd t) k p = zero\n\
         b (sq x i) zero (q , m) = zero\nb (sq x i) (suc k) (q , m) = zero\n"
    );
    let (kind, msg) = first_error(&bad, "b");
    assert_eq!(kind, "BoundaryMismatch", "{msg}");
}

/// Beneath a path constructor's case: a constructor's field that is typed over a tuple whose own type mentions the argument matched on the path constructor. The functions are admitted
/// and compute along the path; a recursive call may write another value for the field, under `loop i` as under `base`.
#[test]
fn beneath_a_path_constructor_a_field_is_typed_over_a_tuple_that_mentions_the_matched_argument() {
    let src = format!(
        "{NAT}{CIRCLE}data Q (s : S¹) : Type 0 where\n  qa qb : Q s\n\
         data P (s : S¹) (x : Q s × ℕ) : Type 0 where\n  pa pb : P s x\n\
         data R (s : S¹) (x : Q s × ℕ) : Type 0 where\n  mk1 : P s x → R s x\n  mk2 : P s x → R s x\n\
         abbrev «use» : (s : S¹) (x : Q s × ℕ) → P s x → ℕ\n«use» s x v = x.1\n\
         abbrev cp : (s : S¹) (x : Q s × ℕ) → P s x → ℕ\ncp s x pa = zero\ncp s x pb = suc zero\n\
         abbrev f : (s : S¹) (x : Q s × ℕ) → R s x → Bool → Q s → ℕ\nf s x (mk1 v) b y = zero\n\
         f base x (mk2 v) true qa = zero\nf base x (mk2 v) true qb = zero\n\
         f base x (mk2 v) false qa = zero\nf base x (mk2 v) false qb = zero\n\
         f (loop i) x (mk2 v) true qa = zero\nf (loop i) x (mk2 v) true qb = zero\n\
         f (loop i) x (mk2 v) false qa = zero\nf (loop i) x (mk2 v) false qb = zero\n\
         abbrev g : (s : S¹) (x : Q s × ℕ) → R s x → ℕ → ℕ\ng s x (mk1 v) k = «use» s x v\n\
         g base x (mk2 v) zero = «use» base x v\ng base x (mk2 v) (suc k) = «use» base x v\ng (loop i) (q , m) (mk2 v) zero = «use» (loop i) (q , m) v\n\
         g (loop i) (q , m) (mk2 v) (suc k) = «use» (loop i) (q , m) v\n\
         abbrev gl : 𝕀 → ℕ\ngl i = g (loop i) (qa , suc (suc zero)) (mk2 pa) (suc zero)\n\
         data Box (k : ℕ) : Type 0 where\n  bx : Box k\n\
         data WW (s : S¹) (n : Q s × ℕ) : Type 0 where\n  wa : Box n.1 → Q s → WW s n\n  \
         wb : Box n.1 → Q s → WW s n\n\
         abbrev w : (s : S¹) → (n : Q s × ℕ) → (r : WW s n) → Bool → ℕ\nw s n (wa y0 y1) b = n.1\n\
         w base n (wb y0 y1) true = n.1\nw base n (wb y0 y1) false = n.1\nw (loop i) (q , m) (wb y0 y1) true = m\n\
         w (loop i) (q , m) (wb y0 y1) false = m\n\
         abbrev wl : 𝕀 → ℕ\nwl i = w (loop i) (qa , suc zero) (wb bx qb) true\n\
         abbrev r : (s : S¹) (x : Q s × ℕ) → R s x → ℕ → ℕ\nr s x (mk1 e) k = zero\n\
         r base x (mk2 e) zero = zero\nr base x (mk2 e) (suc k) = suc (r base x (mk2 e) k)\n\
         r (loop i) x (mk2 e) zero = zero\nr (loop i) x (mk2 e) (suc k) = suc (r (loop i) x (mk2 e) k)\n\
         abbrev rl : 𝕀 → ℕ\nrl i = r (loop i) (qa , zero) (mk2 pa) (suc (suc zero))\n\
         abbrev rv : (s : S¹) (x : Q s × ℕ) → R s x → ℕ → ℕ\nrv s x (mk1 e) k = zero\n\
         rv base x (mk2 e) zero = cp base x e\nrv base x (mk2 e) (suc k) = suc (rv base x (mk2 pb) k)\n\
         rv (loop i) x (mk2 e) zero = cp (loop i) x e\n\
         rv (loop i) x (mk2 e) (suc k) = suc (rv (loop i) x (mk2 pb) k)\n\
         abbrev rvl : 𝕀 → ℕ\nrvl i = rv (loop i) (qa , suc zero) (mk2 pa) (suc zero)\n\
         abbrev rx : (s : S¹) (x : Q s × ℕ) → R s x → ℕ → ℕ\nrx s x (mk1 e) k = zero\n\
         rx base x (mk2 e) zero = «use» base x e\nrx base x (mk2 e) (suc k) = rx base x (mk2 e) k\n\
         rx (loop i) x (mk2 e) zero = «use» (loop i) x e\n\
         rx (loop i) x (mk2 e) (suc k) = rx (loop i) x (mk2 pb) k\n"
    );
    antt_terms::with_large_stack({
        let src = src.clone();
        move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            for n in ["f", "g"] {
                let d = c.decls.iter().find(|d| d.name == n).expect("declared");
                assert!(d.errors.is_empty(), "{n}: {:?}", d.errors);
            }
        }
    });
    assert_eq!(nf(&src, "gl"), "λ (i : 𝕀). suc (suc zero)");
    // two fields, one typed over the tuple and one over `s` only
    assert_eq!(nf(&src, "wl"), "λ (i : 𝕀). suc zero");
    // recursion through the later split's hypothesis, which takes the field: read off the structural
    // call's argument
    assert_eq!(nf(&src, "rl"), "λ (i : 𝕀). suc (suc zero)");
    // the call may write another value for the field, under `loop i` as under `base`; where only
    // the `loop i` clause does, the two cases do not meet at the face and that is the refusal
    assert_eq!(nf(&src, "rvl"), "λ (i : 𝕀). suc (suc zero)");
    let (kind, msg) = first_error(&src, "rx");
    assert_eq!(kind, "BoundaryMismatch", "{msg}");
}

/// A hypothesis presented at a point takes its parameters in the clause's order. Here that is `e n x`, where the line took `n x` and left `e`,
/// whose type mentions `s`, to the cube. So `n` moves one place, and `x`'s type `Fin n` has to be read with `n` at its new place.
#[test]
fn a_point_reads_a_dependent_parameters_type_after_the_order_changes() {
    let src = format!(
        "{NAT}{CIRCLE}data Fin : ℕ → Type 0 where\n  fz : {{n : ℕ}} → Fin (suc n)\n  fs : {{n : ℕ}} → Fin n → Fin (suc n)\n\
         abbrev code : S¹ → Type 0\ncode base = ℕ\ncode (loop i) = ℕ\n\
         abbrev toℕ : {{n : ℕ}} → Fin n → ℕ\ntoℕ fz = zero\ntoℕ (fs x) = suc (toℕ x)\n\
         abbrev f : (s : S¹) → ℕ → code s → (n : ℕ) → Fin n → ℕ\n\
         f base zero e n x = toℕ x\nf base (suc m) e n x = suc (f base m e n x)\n\
         f (loop i) zero e n x = toℕ x\nf (loop i) (suc m) e n x = suc (f (loop i) m e n x)\n\
         abbrev probe : 𝕀 → ℕ\nprobe i = f (loop i) (suc zero) zero (suc (suc zero)) (fs fz)\n"
    );
    assert_eq!(nf(&src, "probe"), "λ (i : 𝕀). suc (suc zero)");
    let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let d = c.decls.iter().find(|d| d.name == "f").expect("f");
    // (a note would say that the hypothesis stayed a line)
    assert!(d.errors.is_empty() && d.notes.is_empty(), "{d:?}");
}

/// So with a second tuple taken apart after the first, and an entry `e` whose type mentions that second tuple.
#[test]
fn a_second_tuple_is_taken_apart_after_the_first_beneath_a_later_match() {
    let src = format!(
        "{NAT}{CIRCLE}data Q (s : S¹) : Type 0 where\n  qa qb : Q s\n\
         data D (k : ℕ) (s : S¹) : Type 0 where\n  da db : D k s\n\
         abbrev t5 : (s : S¹) (k : ℕ) (p : Q s × ℕ) (t : ℕ × ℕ) (e : D t.0 s) → ℕ\n\
         t5 base zero p t e = t.1\nt5 base (suc k) p t e = t.1\nt5 (loop i) zero (q , m) (a , b) e = b\n\
         t5 (loop i) (suc k) (q , m) (a , b) e = b\n\
         abbrev t5l : 𝕀 → ℕ\nt5l i = t5 (loop i) (suc zero) (qa , zero) (zero , suc (suc zero)) da\n\
         data E (s : S¹) (k : ℕ) : Type 0 where\n  e0 e1 : E s k\n\
         abbrev m3 : (s : S¹) (k : ℕ) (p : Q s × ℕ) (t : ℕ × ℕ) (e : E s t.0) → ℕ\n\
         m3 base zero p t e = zero\nm3 base (suc k) p t e = zero\nm3 (loop i) zero (q , m) (a , b) e = zero\n\
         m3 (loop i) (suc k) (q , m) (a , b) e = zero\n"
    );
    assert_eq!(nf(&src, "t5l"), "λ (i : 𝕀). suc (suc zero)");
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "m3").expect("declared");
        assert!(d.errors.is_empty(), "m3: {:?}", d.errors);
    });
}

#[test]
fn a_hole_beneath_two_path_constructors_shows_the_value_at_each_face_of_both_cubes() {
    // matches §14: the goal beneath two path constructors' patterns shows the VALUE that the case takes at each face of both
    // cubes, not "the function's value …"
    let src = format!(
        "{NAT}{CIRCLE}data W : Type 0 where\n  w : S¹ → S¹ → ℕ → W\nabbrev fg : W → ℕ → ℕ\nfg (w base base zero) acc = acc\nfg (w base base (suc m)) acc = fg (w base base m) (suc acc)\nfg (w base (loop j) zero) acc = acc\nfg (w base (loop j) (suc m)) acc = fg (w base (loop j) m) (suc acc)\nfg (w (loop i) base zero) acc = acc\nfg (w (loop i) base (suc m)) acc = fg (w (loop i) base m) (suc acc)\nfg (w (loop i) (loop j) zero) acc = ?\nfg (w (loop i) (loop j) (suc m)) acc = fg (w (loop i) (loop j) m) (suc acc)\n"
    );
    // (the same program with the hole filled is admitted)
    let filled = src.replace("zero) acc = ?\n", "zero) acc = acc\n");
    assert_ne!(filled, src);
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&filled, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "fg").expect("fg");
        assert_eq!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
    });
    let faces = antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "fg").expect("fg");
        assert_eq!(d.goals.len(), 1, "{:?}", d.errors);
        d.goals[0]
            .boundary
            .iter()
            .map(|f| (f.face.clone(), f.term.as_ref().map(|t| t.glued.clone())))
            .collect::<Vec<_>>()
    });
    // (the inner pattern's cube, `loop j`, is listed after, by its values too)
    assert_eq!(
        faces,
        vec![
            ("i = 0".to_string(), Some("acc".to_string())),
            ("i = 1".to_string(), Some("acc".to_string())),
            ("j = 0".to_string(), Some("acc".to_string())),
            ("j = 1".to_string(), Some("acc".to_string())),
        ],
    );
}

#[test]
fn a_where_function_is_closed_over_the_entries_it_uses() {
    // spec §4.12 / matches §13.6: a `where`-bound function lifted
    // at a clause's leaf is closed over its SUPPORT — the entries its body and type mention,
    // closed under their types — not over the whole leaf context. Beneath `f (suc n) b` the leaf
    // context holds the superseded outer `n₀` and `b₀` binders, the field `n`, its hypothesis and
    // the re-bound `b`; `g` uses `b` only, so its admitted type is `Bool → ℕ → ℕ`, not a Π over all
    // six — and the function's floated root eliminator, whose `suc` method names `g`, is then not
    // pinned under any argument (the whole-context reference pinned it under both).
    let src = format!(
        "{NAT}data Bool : Type 0 where\n  true : Bool\n  false : Bool\n\nabbrev f : ℕ → Bool → ℕ\nf zero b = zero\nf (suc n) b = g n\n  where\n  g : ℕ → ℕ\n  g m = elim b [ true ↦ suc m | false ↦ m ]\n\nabbrev two : ℕ\ntwo = f (suc (suc zero)) true\n"
    );
    assert_eq!(nf(&src, "two"), "suc (suc zero)");
    let tys = antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "f").expect("f");
        assert_eq!(format!("{:?}", d.status), "Admitted", "{:?}", d.errors);
        d.auxiliary
            .iter()
            .map(|a| (a.name.to_string(), a.ty.to_string()))
            .collect::<Vec<_>>()
    });
    let g = tys
        .iter()
        .find(|(n, _)| *n == super::own("f.@where.g"))
        .expect("g lifted");
    assert_eq!(g.1, "Bool → ℕ → ℕ", "g's admitted type: {}", g.1);
    // a clause-defined helper (its own case tree, floated prefix and confirmation) that is passed the
    // enclosing function's call on its clause's field, and a helper used from the cases of an `elim`
    // beneath the clause: both compute as written
    let src2 = format!(
        "{NAT}data Bool : Type 0 where\n  true : Bool\n  false : Bool\n\nabbrev h : ℕ → ℕ\nh zero = zero\nh (suc n) = go (h n) n\n  where\n  go : ℕ → ℕ → ℕ\n  go r zero = suc r\n  go r (suc m) = suc (go r m)\n\nabbrev k : ℕ → Bool → ℕ\nk zero b = zero\nk (suc n) b = elim b [ true ↦ g zero | false ↦ g n ]\n  where\n  g : ℕ → ℕ\n  g m = suc (suc m)\n\nabbrev three : ℕ\nthree = h (suc (suc (suc zero)))\nabbrev four : ℕ\nfour = k (suc (suc (suc zero))) false\n"
    );
    // (h (suc n) = n + suc (h n): h 3 = 6)
    assert_eq!(nf(&src2, "three"), "suc (suc (suc (suc (suc (suc zero)))))");
    assert_eq!(nf(&src2, "four"), "suc (suc (suc (suc zero)))");
}

/// A case that no clause reaches and that MAY be impossible is listed as not decided, with the reason its
/// index equations could not be decided: the type's §6.7 derived definitions are never derived for an indexed family (the second test).
/// Where they were refused at the step limit when the type was declared (the first test: the declaration's own error names
/// `C.NoConfusion`), the function is skipped for the type's sake.
#[test]
fn a_case_undecided_for_want_of_derived_definitions_says_why() {
    const SRC: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data C : Type 0 where
  c0 c1 c2 c3 c4 c5 c6 c7 c8 c9 c10 c11 c12 c13 c14 c15 c16 c17 c18 c19 c20 c21 c22 c23 c24 c25 c26 c27 c28 c29 c30 c31 c32 c33 c34 c35 c36 c37 c38 c39 : ℕ → C

data IsC0 : C → Type 0 where
  isC0 : (n : ℕ) → IsC0 (c0 n)

abbrev inv : (n : ℕ) → IsC0 (c1 n) → ℕ
inv n p = elim p [ ]
";
    antt_terms::with_large_stack(|_| {
        // the first of these limits that `C.NoConfusion` (forty constructors) does not fit
        let mut ladder = std::iter::successors(Some(20_000), |steps| Some(steps * 3 / 4))
            .take(16)
            .map(|steps| {
                let limits = antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED);
                let opts = crate::session::CheckOptions::under(limits.with_max_steps(steps));
                crate::session::check_file_with(SRC, opts)
            });
        let c = (ladder.find(|c| !c.accepted())).expect("a limit that stops it");
        let data = c.decls.iter().find(|d| d.name == "C").expect("C");
        assert!(
            data.errors[0]
                .message
                .finding()
                .contains("`C.NoConfusion` generated from this declaration"),
            "{:?}",
            data.errors
        );
        // (this is the "that error" of the sentence below: it names no flag, and notes which limit it speaks of raising)
        assert!(
            !data.errors[0].words().contains("--"),
            "{}",
            data.errors[0].words()
        );
        assert_eq!(
            data.errors[0].message.raising().collect::<Vec<_>>(),
            [crate::message::RunLimit::Steps]
        );
        // the type is in, and of what is generated from it nothing is: not the congruences either, which
        // the kernel had taken before it refused `C.NoConfusion`
        assert!(c.globals.lookup_data(&super::own("C")).is_some());
        let generated: Vec<&str> = (c.globals.defs().iter().flatten())
            .filter(|d| d.name.starts_with(&super::own("C.")))
            .map(|d| &*d.name)
            .collect();
        assert!(generated.is_empty(), "{generated:?}");
        let inv = c.decls.iter().find(|d| d.name == "inv").expect("inv");
        // (`inv` has no fault of its own: it rests on `C`, whose error names the limit)
        assert_eq!(inv.status, crate::session::Status::Skipped);
        assert_eq!(inv.depends_on_unadmitted, ["C"]);
        let msg = &inv.errors[0].message.finding();
        assert!(
            msg.contains("this match needs a definition that antt derives from the declaration of `C`, and those were not admitted"),
            "{msg}"
        );
        assert_eq!(c.verdict(), crate::session::Verdict::StepLimit);
        // under the default limit the case is dismissed and `inv` admitted
        let c = crate::session::check_file(SRC, antt_terms::StackBudget::UNLIMITED);
        assert!(
            c.decls
                .iter()
                .all(|d| d.status == crate::session::Status::Admitted),
            "{:?}",
            c.decls
                .iter()
                .map(|d| (&d.name, d.status))
                .collect::<Vec<_>>()
        );
    });
}

#[test]
fn a_case_undecided_at_an_indexed_family_says_why() {
    const SRC: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data Two : ℕ → ℕ → Type 0 where
  c : (n : ℕ) → ℕ → Two n n

data W : Two zero zero → Type 0 where
  w : W (c zero zero)

abbrev f : W (c zero (suc zero)) → ℕ
f p = elim p [ ]
";
    antt_terms::with_large_stack(|_| {
        let c = crate::session::check_file(SRC, antt_terms::StackBudget::UNLIMITED);
        let f = c.decls.iter().find(|d| d.name == "f").expect("f");
        assert_eq!(f.status, crate::session::Status::Rejected);
        let msg = &f.errors[0].message.finding();
        // one constructor against itself, different fields: not decided here (no limit to raise)
        assert!(
            msg.contains("both sides have the same constructor, of an indexed family, and antt does not know it to be injective"),
            "{msg}"
        );
        assert!(!msg.contains("step limit"), "{msg}");
    });
}

/// An absurd clause whose own cases cannot be decided (`elim q [ ]` at `D (vcons 1 vnil)`) says nothing about the plainly possible missing case of the same function: that one is told, as
/// missing.
#[test]
fn an_inner_undecided_elim_does_not_speak_for_the_outer_missing_case() {
    const SRC: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

data Vec (A : Type 0) : ℕ → Type 0 where
  vnil : Vec A zero
  vcons : {n : ℕ} → A → Vec A n → Vec A (suc n)

data D : Vec ℕ (suc zero) → Type 0 where
  d0 : D (vcons zero vnil)
  d1 : D (vcons (suc zero) vnil) → D (vcons zero vnil)

abbrev f : (v : Vec ℕ (suc zero)) → D v → ℕ
f v (d1 q) = elim q [ ]
";
    antt_terms::with_large_stack(|_| {
        let c = crate::session::check_file(SRC, antt_terms::StackBudget::UNLIMITED);
        let f = c.decls.iter().find(|d| d.name == "f").expect("f");
        let msg = &f.errors[0].message.finding();
        assert_eq!(f.errors[0].kind.name(), "MissingCases", "{msg}");
        assert!(msg.contains("no clause covers the case `f _ d0`"), "{msg}");
    });
}

/// A case whose index equation is a CYCLE at a type without the course-of-values memo is never
/// called impossible — the cycle may run through a function (`x` against `f x`, inhabited by
/// the identity), and whether it runs through the type's own constructors is not looked at
/// before the memo is found missing; the note says it is not decided and to write the case.
/// The ℕ twin, whose memo exists, reaches the through-constructors test: its note says that the
/// case written out would be refused too.
#[test]
fn a_cycle_at_a_type_without_the_memo_is_not_called_impossible() {
    const SRC: &str = "\
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ

mutual
  data Ev : Type 0 where
    ez : Ev
    es : Od → Ev
  data Od : Type 0 where
    os : Ev → Od

data RM : Ev → Ev → Type 0 where
  rm : (f : Ev → Ev) → (y : Ev) → RM y (f y)

abbrev cycm : (x : Ev) → RM x x → ℕ
cycm x p = elim p [ ]

data RN : ℕ → ℕ → Type 0 where
  rn : (f : ℕ → ℕ) → (y : ℕ) → RN y (f y)

abbrev cycn : (x : ℕ) → RN x x → ℕ
cycn x p = elim p [ ]
";
    antt_terms::with_large_stack(|_| {
        let c = crate::session::check_file(SRC, antt_terms::StackBudget::UNLIMITED);
        let m = &c
            .decls
            .iter()
            .find(|d| d.name == "cycm")
            .expect("cycm")
            .errors[0]
            .message
            .finding();
        assert!(!m.contains("impossible"), "{m}");
        assert!(
            m.contains("`x` would be solved by the other side, which depends on `x` itself"),
            "{m}"
        );
        let n = &c
            .decls
            .iter()
            .find(|d| d.name == "cycn")
            .expect("cycn")
            .errors[0]
            .message
            .finding();
        assert!(!n.contains("impossible"), "{n}");
        assert!(
            n.contains("`x` would be solved by the other side, which depends on `x` itself"),
            "{n}"
        );
    });
}

/// Each question to the directory notes a look at the row that it asks about or finds, and
/// `constructors` also at each constructor's; asked by a kernel id that the declaration lacks, at its
/// first sort's.
#[test]
fn every_question_to_the_data_directory_notes_a_look() {
    use crate::directory::DataInfo;
    use crate::directory::TableData;
    let checked = check_file(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc  : ℕ → ℕ\n",
        antt_terms::StackBudget::UNLIMITED,
    );
    // (the last group's rows are indexed when the next group begins: there is none)
    let mut table = checked.table;
    table.index_data(&checked.globals);
    let id_of = |name: &str| {
        let (id, _) = (table.rows().find(|(_, g)| g.name == name)).expect(name);
        id
    };
    let (nat, zero, suc) = (id_of("ℕ"), id_of("zero"), id_of("suc"));
    let noted = |ask: &dyn Fn(&TableData<'_>)| {
        let looks = crate::incr::Recorder::enabled();
        ask(&TableData::new(&table, &looks));
        looks.rows_looked_at()
    };
    let c = TableData::new(&table, &crate::incr::Recorder::default())
        .con_ref(zero)
        .expect("a constructor");
    let sort = |sort| antt_terms::syntax::SortRef { data: c.data, sort };
    let con = |con| antt_terms::syntax::ConRef { data: c.data, con };
    assert_eq!(noted(&|d| _ = d.constructors(nat)), [nat, zero, suc]);
    assert_eq!(noted(&|d| _ = d.con_ref(zero)), [zero]);
    assert_eq!(noted(&|d| _ = d.constructors_of_any(zero)), [zero]);
    assert_eq!(noted(&|d| _ = d.global_of_sort(sort(0))), [nat]);
    assert_eq!(noted(&|d| _ = d.global_of_conref(c)), [zero]);
    assert_eq!(noted(&|d| _ = d.global_of_sort(sort(9))), [nat]);
    assert_eq!(noted(&|d| _ = d.global_of_conref(con(9))), [nat]);
}

/// The directory the session keeps as rows are entered ([`crate::directory::DataDir`]) equals
/// one made in a single pass over the finished table, and one made in two passes that split a
/// declaration's constructors; a sort's constructors come back in the kernel's order.
#[test]
fn the_kept_data_directory_equals_one_made_from_the_whole_table() {
    let src = "\
data ℕ : Type 0 where
  zero : ℕ
  suc  : ℕ → ℕ

data Two : Type 0 where
  ff tt : Two

data Tree (A : Type 0) : Type 0 where
  leaf : A → Tree A
  node : Tree A → Tree A → Tree A

abbrev pred : ℕ → ℕ
pred zero    = zero
pred (suc n) = n

data Vec (A : Type 0) : ℕ → Type 0 where
  nil  : Vec A zero
  cons : {n : ℕ} → A → Vec A n → Vec A (suc n)

abbrev flip : Two → Two
flip ff = tt
flip tt = ff

data Bad : Type 0 where
  bad : NoSuchType → Bad

data After : Type 0 where
  one two : After

abbrev swap : After → After
swap one = helper two
  where
    helper : After → After
    helper x = x
swap two = one
";
    let checked = check_file(src, antt_terms::StackBudget::UNLIMITED);
    // (`Bad` is refused, so its rows are entered unadmitted; `After`, declared after it, is
    // compiled against all the same)
    for d in &checked.decls {
        let want = if d.name == "Bad" {
            crate::session::Status::Rejected
        } else {
            crate::session::Status::Admitted
        };
        assert_eq!(d.status, want, "{}: {:?}", d.name, d.errors);
    }
    // (the last group's rows are indexed when the next group begins: there is none)
    let mut table = checked.table;
    table.index_data(&checked.globals);
    assert_eq!(table.data_dir.covered(), table.len());
    let mut whole = crate::directory::DataDir::default();
    let (first, cells, filled) = table.cells();
    let cells = (first, cells);
    whole.catch_up(cells, filled, &checked.globals);
    assert_eq!(whole, table.data_dir);
    // and it is made row by row: a directory made over a prefix of the rows and then caught up
    // equals the whole (the prefix ends inside `Vec`'s constructors)
    let id_of = |table: &crate::elab::Table, name: &str| -> usize {
        let (id, _) = (table.rows().find(|(_, g)| g.name == name))
            .unwrap_or_else(|| panic!("the table has no row for {name}"));
        id.0 as usize
    };
    let cut = id_of(&table, "cons");
    let mut in_two = crate::directory::DataDir::default();
    in_two.catch_up(cells, &filled[..cut], &checked.globals);
    assert_eq!(in_two.covered(), cut);
    assert_ne!(in_two, whole);
    in_two.catch_up(cells, filled, &checked.globals);
    assert_eq!(in_two, whole);
    // a sort's constructors are listed in the kernel's order whatever order their rows stand in
    use crate::directory::DataInfo;
    let row = |name: &str| id_of(&table, name);
    let (nat, zero, suc) = (row("ℕ"), row("zero"), row("suc"));
    table.swap_rows(zero, suc);
    table.data_dir = crate::directory::DataDir::default();
    table.index_data(&checked.globals);
    let names: Vec<String> =
        crate::directory::TableData::new(&table, &crate::incr::Recorder::default())
            .constructors(crate::ast::GlobalId(nat as u32))
            .iter()
            .map(|c| c.name.clone())
            .collect();
    assert_eq!(names, ["zero", "suc"]);
    // a cell that is declared and still empty (the group's own that is being elaborated) does not
    // make the directory count as behind ...
    let mut scope = crate::scope::GlobalTable::default();
    for (_, g) in table.rows() {
        scope.push(crate::scope::GlobalEntry {
            name: g.name.clone(),
            kind: g.kind,
            site: g.site,
        });
    }
    let site = table.get(crate::ast::GlobalId(nat as u32)).site;
    let declared = table.declare(
        &mut scope,
        crate::scope::GlobalEntry {
            name: "being-elaborated".into(),
            kind: crate::scope::GlobalKind::Def,
            site,
        },
    );
    let _ = crate::directory::TableData::new(&table, &crate::incr::Recorder::default());
    // ... nor stands in its way: the directory goes by the rows FILLED, so one that is filled
    // after a later row is taken in when it comes
    let covered = table.data_dir.covered();
    table.index_data(&checked.globals);
    assert_eq!(table.data_dir.covered(), covered);
    let later = table.get(crate::ast::GlobalId(zero as u32)).clone();
    let later = table.enter_row(
        &mut scope,
        crate::elab::Global {
            kernel: crate::elab::KernelRef::Unadmitted,
            ..later
        },
    );
    table.index_data(&checked.globals);
    assert_eq!(table.data_dir.covered(), covered + 1);
    let row = table.get(later).clone();
    table.fill(declared, row);
    table.index_data(&checked.globals);
    assert_eq!(table.data_dir.covered(), covered + 2);
}

/// A directory that is behind the table answers nothing.
#[test]
#[should_panic = "its directory of data declarations covers"]
fn a_data_directory_that_is_behind_is_not_asked() {
    let mut checked = antt_terms::with_large_stack(|stack| {
        crate::session::check_file("data B : Type 0 where\n  t : B\n", stack)
    });
    checked.table.data_dir = crate::directory::DataDir::default();
    let _ = crate::directory::TableData::new(&checked.table, &crate::incr::Recorder::default());
}

/// The directory is the same whichever order the rows were filled in: a table whose every name is
/// declared in order, one constructor's row filled after all the others, and the directory brought
/// up to date before and after that.
#[test]
fn the_data_directory_takes_in_a_constructor_filled_after_later_rows() {
    let checked = antt_terms::with_large_stack(|_| {
        crate::session::check_file(
            "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata B : Type 0 where\n  t : B\n",
            antt_terms::StackBudget::UNLIMITED,
        )
    });
    let mut in_order = checked.table;
    in_order.index_data(&checked.globals);
    let (mut late, mut scope) = (
        crate::elab::Table::default(),
        crate::scope::GlobalTable::default(),
    );
    let mut held = None;
    for (_, g) in in_order.rows() {
        let cell = late.declare(
            &mut scope,
            crate::scope::GlobalEntry {
                name: g.name.clone(),
                kind: g.kind,
                site: g.site,
            },
        );
        if g.name == "zero" {
            held = Some((cell, g.clone()));
        } else {
            late.fill(cell, g.clone());
        }
    }
    late.index_data(&checked.globals);
    assert_ne!(late.data_dir, in_order.data_dir);
    let (cell, row) = held.expect("zero");
    let zero = late.fill(cell, row);
    late.index_data(&checked.globals);
    assert_eq!(late.data_dir, in_order.data_dir);
    assert!(
        crate::directory::TableData::new(&late, &crate::incr::Recorder::default())
            .con_ref(zero)
            .is_some()
    );
}

/// Recursive functions in which a match BENEATH the recursion's node determines or solves an argument that the calls repeat: programs written against faults of the compiler of matches that
/// was replaced, kept for their verdicts and for the values that their own `rfl` lemmas state.
#[test]
fn a_match_beneath_the_recursions_node_determines_an_argument_that_the_calls_repeat() {
    let src = format!(
        "{NAT}data Eq {{A : Type 0}} (x : A) : (x' : A) → Type 0 where\n  rfl : Eq {{A = A}} x x\n\
         data Lz (n : ℕ) : Type 0 where\n  lz : Lz n\n  cz : ℕ → Lz n → Lz n\n\
         abbrev ly : (y : ℕ) → (l : Lz y) → (u : ℕ) → Eq {{A = ℕ}} u y → ℕ\nly y lz u rfl = u\n\
         ly y (cz a l) u rfl = suc (ly y l u rfl)\n\
         abbrev lyv : Eq {{A = ℕ}} (ly (suc zero) (cz zero (cz zero lz)) (suc zero) rfl) (suc (suc (suc zero)))\nlyv = rfl\n\
         abbrev lyo : (u a : ℕ) → (l : Lz u) → Eq {{A = ℕ}} (ly u (cz a l) u rfl) (suc (ly u l u rfl))\nlyo u a l = rfl\n\
         abbrev lx : (y : ℕ) → (l : Lz y) → (u : ℕ) → Eq {{A = ℕ}} y u → ℕ\nlx y lz u rfl = u\n\
         lx y (cz a l) u rfl = suc (lx y l u rfl)\n\
         abbrev lxv : Eq {{A = ℕ}} (lx (suc zero) (cz zero (cz zero lz)) (suc zero) rfl) (suc (suc (suc zero)))\nlxv = rfl\n\
         abbrev lxo : (u a : ℕ) → (l : Lz u) → Eq {{A = ℕ}} (lx u (cz a l) u rfl) (suc (lx u l u rfl))\nlxo u a l = rfl\n\
         abbrev ls : (y : ℕ) → (l : Lz y) → (u : ℕ) → Eq {{A = ℕ}} (suc u) y → ℕ\nls y lz u rfl = u\n\
         ls y (cz a l) u rfl = suc (ls y l u rfl)\n\
         abbrev lsv : Eq {{A = ℕ}} (ls (suc (suc zero)) (cz zero (cz zero lz)) (suc zero) rfl) (suc (suc (suc zero)))\nlsv = rfl\n\
         abbrev lso : (u a : ℕ) → (l : Lz (suc u)) → Eq {{A = ℕ}} (ls (suc u) (cz a l) u rfl) (suc (ls (suc u) l u rfl))\n\
         lso u a l = rfl\n\
         data Tr (n : ℕ) : Type 0 where\n  lf : Tr n\n  nd : Tr n → Tr n\n  \
         sq : (i : 𝕀) → Tr n [ i = 0 ↦ lf | i = 1 ↦ lf ]\n\
         abbrev hy : (y : ℕ) → (t : Tr y) → (u : ℕ) → Eq {{A = ℕ}} u y → ℕ\nhy y lf u rfl = u\n\
         hy y (nd t) u rfl = suc (hy y t u rfl)\nhy y (sq i) u rfl = u\n\
         abbrev hyv : Eq {{A = ℕ}} (hy (suc zero) (nd (nd lf)) (suc zero) rfl) (suc (suc (suc zero)))\nhyv = rfl\n\
         abbrev hyo : (u : ℕ) → (t : Tr u) → Eq {{A = ℕ}} (hy u (nd t) u rfl) (suc (hy u t u rfl))\nhyo u t = rfl\n\
         abbrev hys : (u : ℕ) → (i : 𝕀) → Eq {{A = ℕ}} (hy u (sq i) u rfl) u\nhys u i = rfl\n\
         data P : Type 0 where\n  mk : ℕ → ℕ → P\n\
         abbrev g : (y n : ℕ) → (k : P) → Eq {{A = P}} (mk n y) k → (l : Lz y) → (u : ℕ) → Eq {{A = ℕ}} u y → ℕ\n\
         g y n k rfl lz u rfl = u\ng y n k rfl (cz a l) u rfl = suc (g y n k rfl l u rfl)\n\
         abbrev gv : Eq {{A = ℕ}} (g (suc zero) zero (mk zero (suc zero)) rfl (cz zero (cz zero lz)) (suc zero) rfl) \
         (suc (suc (suc zero)))\ngv = rfl\n\
         abbrev go : (u n a : ℕ) → (l : Lz u) → \
         Eq {{A = ℕ}} (g u n (mk n u) rfl (cz a l) u rfl) (suc (g u n (mk n u) rfl l u rfl))\ngo u n a l = rfl\n\
         abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         abbrev gc : (n m : ℕ) → Id ℕ (plus n n) m → (y : ℕ) → (l : Lz y) → (u : ℕ) → Eq {{A = ℕ}} u y → ℕ\n\
         gc n m refl y lz u rfl = plus m u\ngc n m refl y (cz a l) u rfl = suc (gc n m refl y l u rfl)\n\
         abbrev gcv : Eq {{A = ℕ}} (gc (suc zero) (suc (suc zero)) refl (suc zero) (cz zero (cz zero lz)) (suc zero) rfl) \
         (suc (suc (suc (suc (suc zero)))))\ngcv = rfl\n\
         abbrev gco : (n u a : ℕ) → (l : Lz u) → \
         Eq {{A = ℕ}} (gc n (plus n n) refl u (cz a l) u rfl) (suc (gc n (plus n n) refl u l u rfl))\ngco n u a l = rfl\n\
         data L2 (a b : ℕ) : Type 0 where\n  l0 : L2 a b\n  c2 : ℕ → L2 a b → L2 a b\n\
         abbrev g2 : (n m : ℕ) → Id ℕ (plus n n) m → (y z : ℕ) → (l : L2 y z) → (u : ℕ) → Eq {{A = ℕ}} u y → (w : ℕ) → \
         Eq {{A = ℕ}} w z → ℕ\n\
         g2 n m refl y z l0 u rfl w rfl = plus m (plus u w)\n\
         g2 n m refl y z (c2 a l) u rfl w rfl = suc (g2 n m refl y z l u rfl w rfl)\n\
         abbrev g2v : Eq {{A = ℕ}} (g2 (suc zero) (suc (suc zero)) refl (suc zero) (suc (suc (suc zero))) (c2 zero (c2 zero l0)) \
         (suc zero) rfl (suc (suc (suc zero))) rfl) (suc (suc (suc (suc (suc (suc (suc (suc zero))))))))\ng2v = rfl\n\
         abbrev g2o : (n u w a : ℕ) → (l : L2 u w) → Eq {{A = ℕ}} (g2 n (plus n n) refl u w (c2 a l) u rfl w rfl) \
         (suc (g2 n (plus n n) refl u w l u rfl w rfl))\ng2o n u w a l = rfl\n\
         abbrev gc4 : (n m : ℕ) → Id ℕ (plus n n) m → (y : ℕ) → (l : Lz y) → Eq {{A = ℕ}} m y → ℕ\n\
         gc4 n m refl y lz rfl = m\ngc4 n m refl y (cz a l) rfl = suc (gc4 n m refl y l rfl)\n\
         abbrev gc4v : Eq {{A = ℕ}} (gc4 (suc zero) (suc (suc zero)) refl (suc (suc zero)) (cz zero (cz zero lz)) rfl) \
         (suc (suc (suc (suc zero))))\ngc4v = rfl\n\
         abbrev gc4o : (n a : ℕ) → (l : Lz (plus n n)) → Eq {{A = ℕ}} (gc4 n (plus n n) refl (plus n n) (cz a l) rfl) \
         (suc (gc4 n (plus n n) refl (plus n n) l rfl))\ngc4o n a l = rfl\n\
         abbrev gl : (n m : ℕ) → Id ℕ (plus n n) m → (y : ℕ) → (l : Lz y) → (u : ℕ) → Eq {{A = ℕ}} (plus u u) y → ℕ\n\
         gl n m refl y lz u rfl = plus m u\ngl n m refl y (cz a l) u rfl = suc (gl n m refl y l u rfl)\n\
         abbrev glv : Eq {{A = ℕ}} (gl (suc zero) (suc (suc zero)) refl (suc (suc zero)) (cz zero (cz zero lz)) (suc zero) rfl) \
         (suc (suc (suc (suc (suc zero)))))\nglv = rfl\n\
         abbrev glo : (n u a : ℕ) → (l : Lz (plus u u)) → Eq {{A = ℕ}} (gl n (plus n n) refl (plus u u) (cz a l) u rfl) \
         (suc (gl n (plus n n) refl (plus u u) l u rfl))\nglo n u a l = rfl\n\
         abbrev gf : (n m : ℕ) → Id ℕ (plus n n) m → (u : ℕ) → (w : (k : ℕ) → Eq {{A = ℕ}} (suc (plus u u)) k) → (x : ℕ) → \
         Eq {{A = ℕ}} (suc (plus u u)) x → ℕ\n\
         gf n m refl u w zero q = m\ngf n m refl u w (suc x) rfl = suc (gf n m refl u w x (w x))\n\
         abbrev gfo : (n u : ℕ) → (w : (k : ℕ) → Eq {{A = ℕ}} (suc (plus u u)) k) → \
         Eq {{A = ℕ}} (gf n (plus n n) refl u w (suc (plus u u)) rfl) (suc (gf n (plus n n) refl u w (plus u u) (w (plus u u))))\n\
         gfo n u w = rfl\n\
         abbrev ft : (n m : ℕ) → Id ℕ (plus n n) m → (x a b : ℕ) → Eq {{A = ℕ}} (suc (plus a b)) x → ℕ\n\
         ft n m refl zero a b q = zero\nft n m refl (suc zero) a b q = m\nft n m refl (suc (suc x)) zero b q = m\n\
         ft n m refl (suc (suc x)) (suc a) b rfl = suc (ft n m refl (suc x) a b rfl)\n\
         abbrev ftv : Eq {{A = ℕ}} (ft (suc zero) (suc (suc zero)) refl (suc (suc (suc (suc zero)))) (suc (suc zero)) (suc zero) rfl) \
         (suc (suc (suc (suc zero))))\nftv = rfl\n\
         abbrev fto : (n a b : ℕ) → Eq {{A = ℕ}} (ft n (plus n n) refl (suc (suc (plus a b))) (suc a) b rfl) \
         (suc (ft n (plus n n) refl (suc (plus a b)) a b rfl))\nfto n a b = rfl\n\
         abbrev dbl : ℕ → ℕ\ndbl zero = zero\ndbl (suc n) = suc (suc (dbl n))\n\
         abbrev ge : (n m : ℕ) → Id ℕ (plus n n) m → (z y : ℕ) → Id ℕ (dbl z) y → (l : Lz y) → (u : ℕ) → \
         Eq {{A = ℕ}} (plus u u) z → ℕ\n\
         ge n m refl z y refl lz u rfl = m\nge n m refl z y refl (cz a l) u rfl = suc (ge n m refl z y refl l u rfl)\n\
         abbrev gev : Eq {{A = ℕ}} (ge (suc zero) (suc (suc zero)) refl (suc (suc zero)) (suc (suc (suc (suc zero)))) refl \
         (cz zero (cz zero lz)) (suc zero) rfl) (suc (suc (suc (suc zero))))\ngev = rfl\n\
         abbrev geo : (n u a : ℕ) → (l : Lz (dbl (plus u u))) → \
         Eq {{A = ℕ}} (ge n (plus n n) refl (plus u u) (dbl (plus u u)) refl (cz a l) u rfl) \
         (suc (ge n (plus n n) refl (plus u u) (dbl (plus u u)) refl l u rfl))\ngeo n u a l = rfl\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        for d in &c.decls {
            assert_eq!(
                d.status,
                crate::session::Status::Admitted,
                "{}: {:?}",
                d.name,
                d.errors
            );
        }
    });
    // a wrong recursive call is still the user's error: at `suc u`, `rfl` does not prove `Eq (suc u) y`: told as the mismatch at `rfl`
    let wrong = format!(
        "{NAT}data Eq {{A : Type 0}} (x : A) : (x' : A) → Type 0 where\n  rfl : Eq {{A = A}} x x\n\
         data Lz (n : ℕ) : Type 0 where\n  lz : Lz n\n  cz : ℕ → Lz n → Lz n\n\
         abbrev lw : (y : ℕ) → (l : Lz y) → (u : ℕ) → Eq {{A = ℕ}} u y → ℕ\nlw y lz u rfl = u\n\
         lw y (cz a l) u rfl = suc (lw y l (suc u) rfl)\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&wrong, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "lw").expect("lw");
        assert_ne!(d.status, crate::session::Status::Admitted, "{d:?}");
        let kind = d.errors.first().map(|e| e.kind.name()).unwrap_or_default();
        assert_eq!(kind, "TypeMismatch", "{:?}", d.errors);
    });
    // likewise in `ge`'s shape: at `suc u`, `rfl` does not prove `Eq (plus (suc u) (suc u)) z`
    let wrong_ge = format!(
        "{NAT}data Eq {{A : Type 0}} (x : A) : (x' : A) → Type 0 where\n  rfl : Eq {{A = A}} x x\n\
         data Lz (n : ℕ) : Type 0 where\n  lz : Lz n\n  cz : ℕ → Lz n → Lz n\n\
         abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         abbrev dbl : ℕ → ℕ\ndbl zero = zero\ndbl (suc n) = suc (suc (dbl n))\n\
         abbrev gew : (n m : ℕ) → Id ℕ (plus n n) m → (z y : ℕ) → Id ℕ (dbl z) y → (l : Lz y) → (u : ℕ) → \
         Eq {{A = ℕ}} (plus u u) z → ℕ\n\
         gew n m refl z y refl lz u rfl = m\n\
         gew n m refl z y refl (cz a l) u rfl = suc (gew n m refl z y refl l (suc u) rfl)\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&wrong_ge, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "gew").expect("gew");
        assert_ne!(d.status, crate::session::Status::Admitted, "{d:?}");
        let kind = d.errors.first().map(|e| e.kind.name()).unwrap_or_default();
        assert_eq!(kind, "TypeMismatch", "{:?}", d.errors);
    });
}

/// Functions over two higher inductive arguments, a pair `v w : T x₁ y` made equal by an earlier match, and an index that a later match determines: programs written against faults of the
/// compiler of matches that was replaced, kept for their verdicts and for the values that their own `rfl` lemmas state.
#[test]
fn two_higher_inductive_arguments_and_an_index_that_a_later_match_determines() {
    let src = format!(
        "{NAT}data Eq {{A : Type 0}} (x : A) : (x' : A) → Type 0 where\n  rfl : Eq {{A = A}} x x\n\
         abbrev double : ℕ → ℕ\ndouble zero = zero\ndouble (suc n) = suc (suc (double n))\n\
         data S : Type 0 where\n  pt : S\n  sl : (i : 𝕀) → S [ i = 0 ↦ pt | i = 1 ↦ pt ]\n\
         data T (s : S) : ℕ → Type 0 where\n  tn : T s zero\n  tc : {{n : ℕ}} → ℕ → T s n → T s (suc n)\n\
         abbrev t2 : (s : S) → T s (double (suc zero))\nt2 s = tc zero (tc (suc zero) tn)\n\
         abbrev c1 : (x1 : S) → (y u : ℕ) → (v w : T x1 y) → Eq {{A = T x1 y}} v w → S → Eq {{A = ℕ}} (double u) y → ℕ\n\
         c1 pt y u v w rfl pt rfl = u\nc1 pt y u v w rfl (sl j) rfl = u\n\
         c1 (sl i) y u v w rfl pt rfl = u\nc1 (sl i) y u v w rfl (sl j) rfl = u\n\
         abbrev c1v : Eq {{A = ℕ}} (c1 pt (double (suc zero)) (suc zero) (t2 pt) (t2 pt) rfl pt rfl) (suc zero)\nc1v = rfl\n\
         abbrev c1p : (i j : 𝕀) → (u : ℕ) → (v : T (sl i) (double u)) → Eq {{A = ℕ}} (c1 (sl i) (double u) u v v rfl (sl j) rfl) u\n\
         c1p i j u v = rfl\n\
         abbrev c2 : (x1 : S) → (y u : ℕ) → (v w : T x1 y) → Eq {{A = T x1 y}} v w → S → Eq {{A = ℕ}} (double u) y → \
         T x1 (double u)\n\
         c2 pt y u v w rfl pt rfl = w\nc2 pt y u v w rfl (sl j) rfl = w\n\
         c2 (sl i) y u v w rfl pt rfl = w\nc2 (sl i) y u v w rfl (sl j) rfl = w\n\
         abbrev c2w : Eq {{A = T pt (double (suc zero))}} (c2 pt (double (suc zero)) (suc zero) (t2 pt) (t2 pt) rfl pt rfl) (t2 pt)\n\
         c2w = rfl\n\
         abbrev c2p : (j : 𝕀) → (u : ℕ) → (v : T pt (double u)) → Eq {{A = T pt (double u)}} (c2 pt (double u) u v v rfl (sl j) rfl) v\n\
         c2p j u v = rfl\n\
         abbrev c0 : (x1 : S) → (y u : ℕ) → (v w : T x1 y) → Eq {{A = T x1 y}} v w → S → ℕ\n\
         c0 pt y u v w rfl pt = u\nc0 pt y u v w rfl (sl j) = u\nc0 (sl i) y u v w rfl pt = u\nc0 (sl i) y u v w rfl (sl j) = u\n\
         abbrev c4 : (x1 : S) → (y u : ℕ) → (v : T x1 y) → S → Eq {{A = ℕ}} (double u) y → T x1 (double u)\n\
         c4 pt y u v pt rfl = v\nc4 pt y u v (sl j) rfl = v\nc4 (sl i) y u v pt rfl = v\nc4 (sl i) y u v (sl j) rfl = v\n\
         abbrev idt : {{s : S}} → {{n : ℕ}} → T s n → T s n\nidt tn = tn\nidt (tc a t) = tc a t\n\
         abbrev c2s : (x1 : S) → (y u : ℕ) → (v w : T x1 y) → Eq {{A = T x1 y}} (idt v) w → S → Eq {{A = ℕ}} (double u) y → \
         T x1 (double u)\n\
         c2s pt y u v w rfl pt rfl = w\nc2s pt y u v w rfl (sl j) rfl = w\n\
         c2s (sl i) y u v w rfl pt rfl = w\nc2s (sl i) y u v w rfl (sl j) rfl = w\n\
         abbrev c2sw : Eq {{A = T pt (double (suc zero))}} (c2s pt (double (suc zero)) (suc zero) (t2 pt) (t2 pt) rfl pt rfl) (t2 pt)\n\
         c2sw = rfl\n\
         data G (s : S) (y : ℕ) (t : T s y) : Type 0 where\n  g0 g1 : G s y t\n\
         data H (s : S) (y : ℕ) (t : T s y) : G s y t → Type 0 where\n  h0 : H s y t g0\n\
         abbrev c17 : (x1 : S) → (y u : ℕ) → (v : T x1 y) → (k : G x1 y v) → H x1 y v k → S → Eq {{A = ℕ}} (double u) y → ℕ\n\
         c17 pt y u v k h0 pt rfl = u\nc17 pt y u v k h0 (sl j) rfl = u\n\
         c17 (sl i) y u v k h0 pt rfl = u\nc17 (sl i) y u v k h0 (sl j) rfl = u\n\
         abbrev c17v : (j : 𝕀) → Eq {{A = ℕ}} (c17 pt (double (suc zero)) (suc zero) (t2 pt) g0 h0 (sl j) rfl) (suc zero)\nc17v j = rfl\n\
         abbrev p24 : (x1 : S) → (y : ℕ) → (v w : T x1 y) → Eq {{A = T x1 y}} v w → S → T x1 y\n\
         p24 pt y v w rfl pt = w\np24 pt zero v w rfl (sl j) = w\np24 pt (suc n) v w rfl (sl j) = w\n\
         p24 (sl i) y v w rfl pt = w\np24 (sl i) zero v w rfl (sl j) = w\np24 (sl i) (suc n) v w rfl (sl j) = w\n\
         abbrev p24v : (j : 𝕀) → Eq {{A = T pt (double (suc zero))}} (p24 pt (double (suc zero)) (t2 pt) (t2 pt) rfl (sl j)) (t2 pt)\n\
         p24v j = rfl\n\
         abbrev p24s : (x1 : S) → (y : ℕ) → (v w : T x1 y) → Eq {{A = T x1 y}} (idt v) w → S → T x1 y\n\
         p24s pt y v w rfl pt = w\np24s pt zero v w rfl (sl j) = w\np24s pt (suc n) v w rfl (sl j) = w\n\
         p24s (sl i) y v w rfl pt = w\np24s (sl i) zero v w rfl (sl j) = w\np24s (sl i) (suc n) v w rfl (sl j) = w\n\
         abbrev p24sv : (j : 𝕀) → Eq {{A = T pt (double (suc zero))}} (p24s pt (double (suc zero)) (t2 pt) (t2 pt) rfl (sl j)) (t2 pt)\n\
         p24sv j = rfl\n\
         data Vec' : ℕ → Type 0 where\n  vn : Vec' zero\n  vc : {{n : ℕ}} → ℕ → Vec' n → Vec' (suc n)\n\
         data Sp (A : Type 0) : Type 0 where\n  pp : Sp A\n  sp : (a : A) → (i : 𝕀) → Sp A [ i = 0 ↦ pp | i = 1 ↦ pp ]\n\
         data TP (s : S) (n : ℕ) : Sp (Vec' n) → Type 0 where\n  tp : (r : Sp (Vec' n)) → ℕ → TP s n r\n\
         abbrev idp : {{s : S}} → {{n : ℕ}} → {{r : Sp (Vec' n)}} → TP s n r → TP s n r\nidp (tp r a) = tp r a\n\
         abbrev qi2 : (x1 : S) → (n : ℕ) → (y : Sp (Vec' n)) → (v w : TP x1 n y) → Eq {{A = TP x1 n y}} (idp v) w → S → TP x1 n y\n\
         qi2 pt n y v w rfl pt = w\nqi2 pt n pp v w rfl (sl j) = w\nqi2 pt n (sp a k) v w rfl (sl j) = w\n\
         qi2 (sl i) n y v w rfl pt = w\nqi2 (sl i) n pp v w rfl (sl j) = w\nqi2 (sl i) n (sp a k) v w rfl (sl j) = w\n\
         abbrev qi2o : (i j k : 𝕀) → (m : ℕ) → (a : Vec' m) → (v : TP (sl i) m (sp a k)) → \
         Eq {{A = TP (sl i) m (sp a k)}} (qi2 (sl i) m (sp a k) v (idp v) rfl (sl j)) (idp v)\n\
         qi2o i j k m a v = rfl\n\
         data Q (n : ℕ) : Type 0 where\n  qp : Q n\n  ql : (i : 𝕀) → Q n [ i = 0 ↦ qp | i = 1 ↦ qp ]\n\
         abbrev q20m : (x1 : S) → (n : ℕ) → (P : S → Q n → Type 0) → (f : (s : S) → (q : Q n) → P s q → P s q) → (y : Q n) → \
         (v w : P x1 y) → Eq {{A = P x1 y}} (f x1 y v) w → S → P x1 y\n\
         q20m pt n P f y v w rfl pt = w\nq20m pt zero P f qp v w rfl (sl j) = w\nq20m pt zero P f (ql k) v w rfl (sl j) = w\n\
         q20m pt (suc m) P f qp v w rfl (sl j) = w\nq20m pt (suc m) P f (ql k) v w rfl (sl j) = w\n\
         q20m (sl i) n P f y v w rfl pt = w\nq20m (sl i) zero P f qp v w rfl (sl j) = w\n\
         q20m (sl i) zero P f (ql k) v w rfl (sl j) = w\nq20m (sl i) (suc m) P f qp v w rfl (sl j) = w\n\
         q20m (sl i) (suc m) P f (ql k) v w rfl (sl j) = w\n\
         abbrev q20o : (i j k : 𝕀) → (m : ℕ) → (P : S → Q (suc m) → Type 0) → (f : (s : S) → (q : Q (suc m)) → P s q → P s q) → \
         (v : P (sl i) (ql k)) → Eq {{A = P (sl i) (ql k)}} (q20m (sl i) (suc m) P f (ql k) v (f (sl i) (ql k) v) rfl (sl j)) \
         (f (sl i) (ql k) v)\nq20o i j k m P f v = rfl\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        for name in [
            "c1v", "c1p", "c2w", "c2p", "c0", "c4", "c2sw", "c17v", "p24v", "p24sv", "qi2o", "q20o",
        ] {
            assert!(c.decls.iter().any(|d| d.name == name), "{name} is missing");
        }
        // (in these a match that stands after a path constructor's dimension would solve what stands before it; what
        // rests on them is skipped)
        let crossing = ["c1", "c2", "c4", "c2s", "c17"];
        for d in &c.decls {
            if crossing.contains(&&*d.name) {
                refusal_at_an_index_equation(&c, &d.name);
            } else if d.status != crate::session::Status::Skipped {
                assert_eq!(
                    d.status,
                    crate::session::Status::Admitted,
                    "{}: {:?}",
                    d.name,
                    d.errors
                );
            }
        }
    });
    // a path case that does not meet the point case at its ends is still the user's
    let wrong = format!(
        "{NAT}data Eq {{A : Type 0}} (x : A) : (x' : A) → Type 0 where\n  rfl : Eq {{A = A}} x x\n\
         abbrev double : ℕ → ℕ\ndouble zero = zero\ndouble (suc n) = suc (suc (double n))\n\
         data S : Type 0 where\n  pt : S\n  sl : (i : 𝕀) → S [ i = 0 ↦ pt | i = 1 ↦ pt ]\n\
         data T (s : S) : ℕ → Type 0 where\n  tn : T s zero\n  tc : {{n : ℕ}} → ℕ → T s n → T s (suc n)\n\
         abbrev cw : (x1 : S) → (y u : ℕ) → (v w : T x1 y) → Eq {{A = T x1 y}} v w → S → Eq {{A = ℕ}} (double u) y → ℕ\n\
         cw pt y u v w rfl pt rfl = u\ncw pt y u v w rfl (sl j) rfl = suc u\n\
         cw (sl i) y u v w rfl pt rfl = u\ncw (sl i) y u v w rfl (sl j) rfl = u\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&wrong, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "cw").expect("cw");
        assert_ne!(d.status, crate::session::Status::Admitted, "{d:?}");
        // (refused before its faces are looked at: it is of `c1`'s shape)
        let kind = d.errors.first().map(|e| e.kind.name()).unwrap_or_default();
        assert_eq!(kind, "IndexEquationNotSolved", "{:?}", d.errors);
    });
}

/// Beneath a path constructor's case, beneath a SPLIT (not an untupling) that opens the pending cube, the case
/// tree lists the entries bound again in the elaborator's order, so that an entry typed over a component of a tuple
/// taken apart earlier (`e : D t.0.1 s`) is restated when that component is itself taken apart later.
#[test]
fn an_entry_typed_over_a_component_is_restated_beneath_a_split_that_opens_the_cube() {
    let src = String::from(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\ndata Bool : Type 0 where\n  true false : Bool\ndata S¹ : Type 0 where\n  base : S¹\n  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]\ndata Q (s : S¹) : Type 0 where\n  qa qb : Q s\ndata D (k : ℕ) (s : S¹) : Type 0 where\n  da db : D k s\nabbrev E4 : (s : S¹) (t : (ℕ × ℕ) × Bool) (g : Q s) (e : D t.0.1 s) → ℕ\nE4 base (c , true) g e = zero\nE4 base ((x , y) , false) qa e = y\nE4 base (c , false) qb e = zero\nE4 (loop i) (c , true) g e = zero\nE4 (loop i) ((x , y) , false) qa e = y\nE4 (loop i) (c , false) qb e = zero\nabbrev e4l : 𝕀 → ℕ\ne4l i = E4 (loop i) ((zero , suc (suc zero)) , false) qa da\nabbrev e4b : ℕ\ne4b = E4 base ((zero , suc zero) , false) qa db\n",
    );
    let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let d = c.decls.iter().find(|d| d.name == "E4").expect("declared");
    assert_eq!(
        d.status,
        crate::session::Status::Admitted,
        "{:?}",
        d.errors.first().map(|e| e.message.finding())
    );
    // the second component of the pair, in the clause that takes the inner pair apart
    assert_eq!(nf(&src, "e4l"), "λ (i : 𝕀). suc (suc zero)");
    assert_eq!(nf(&src, "e4b"), "suc zero");
}

/// An argument that the match which opens the cube PINS (it stands in the matched argument's type, so
/// the match does not bind it again itself) is bound again by the cube's opening all the same, after the
/// components of a tuple it was written before: a tuple taken apart later finds it by level, not by place.
#[test]
fn an_argument_the_opening_match_pins_is_restated_beneath_the_opened_cube() {
    let src = String::from(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\ndata Bool : Type 0 where\n  true false : Bool\ndata S¹ : Type 0 where\n  base : S¹\n  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]\ndata P (k : ℕ) (s : S¹) : Type 0 where\n  pa pb : P k s\ndata Q2 (k : ℕ) (s : S¹) (p : P k s) : Type 0 where\n  q2a q2b : Q2 k s p\nabbrev Np0 : (s : S¹) (t : (ℕ × ℕ) × Bool) (p : P t.0.1 s) (g : Q2 t.0.1 s p) → ℕ\nNp0 base (c , true) p g = zero\nNp0 base ((x , y) , false) p q2a = y\nNp0 base (c , false) p q2b = suc zero\nNp0 (loop i) (c , true) p g = zero\nNp0 (loop i) ((x , y) , false) p q2a = y\nNp0 (loop i) (c , false) p q2b = suc zero\nabbrev np0l : 𝕀 → ℕ\nnp0l i = Np0 (loop i) ((suc zero , suc (suc zero)) , false) pa q2a\nabbrev np0b : ℕ\nnp0b = Np0 base ((zero , suc zero) , false) pb q2a\n",
    );
    let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
    let d = c.decls.iter().find(|d| d.name == "Np0").expect("declared");
    assert_eq!(
        d.status,
        crate::session::Status::Admitted,
        "{:?}",
        d.errors.first().map(|e| e.message.finding())
    );
    // the second component of the inner pair
    assert_eq!(nf(&src, "np0l"), "λ (i : 𝕀). suc (suc zero)");
    assert_eq!(nf(&src, "np0b"), "suc zero");
}

/// Functions with recursive calls inside an `elim x [ … ]` expression in a clause's body compute what their text says:
/// closed values, worked out by hand. (The marks round the calls are only stripped.)
#[test]
fn the_per_call_check_reaches_calls_inside_an_elim_expression_in_a_body() {
    const VC: &str =
        "data Vc : ℕ → Type 0 where\n  vn : Vc zero\n  vc : (k : ℕ) → ℕ → Vc k → Vc (suc k)\n";
    const FIN: &str = "data Fin : ℕ → Type 0 where\n  fz : {n : ℕ} → Fin (suc n)\n  fs : {n : ℕ} → Fin n → Fin (suc n)\n";
    // (the declaration the errors are reported on; a prelude; the function, each recursive call marked
    // «group|…»; closed uses; their values by hand). A companion that must go when a call goes is marked
    // ‹group|…›. Text marked ‹group|…› goes when call `group` goes: a `loop i` clause must equal the `base`
    // clause at i = 0 and at i = 1, so when a call is cut from one, the matching use of the hypothesis is cut
    // from the other.
    type Program = (
        &'static str,
        String,
        &'static str,
        &'static str,
        Vec<(&'static str, &'static str)>,
    );
    let programs: Vec<Program> = vec![
        // the `elim` is on `m`, the variable the clause itself recurses on, so each case's call uses the clause's
        // own hypothesis for `m`:
        // e1 3 0 = e1 2 1 = e1 1 2 = e1 0 2 = 2 ; e1 1 4 = e1 0 4 = 4
        (
            "e1",
            String::from(NAT),
            "abbrev e1 : ℕ → ℕ → ℕ\ne1 zero y = y\ne1 (suc m) y = elim m [ zero ↦ «0|e1 m y» | suc k ↦ «1|e1 m (suc y)» ]\n",
            "abbrev v : ℕ\nv = e1 (suc (suc (suc zero))) zero\nabbrev v2 : ℕ\nv2 = e1 (suc zero) (suc (suc (suc (suc zero))))\n",
            vec![
                ("v", "suc (suc zero)"),
                ("v2", "suc (suc (suc (suc zero)))"),
            ],
        ),
        // on another argument, beneath a constructor: e2 2 3 = suc (e2 1 2) = suc (suc (e2 0 1)) = 3 ;
        // e2 1 0 = suc (e2 0 0) = 1
        (
            "e2",
            String::from(NAT),
            "abbrev e2 : ℕ → ℕ → ℕ\ne2 zero b = b\ne2 (suc n) b = suc (elim b [ zero ↦ «0|e2 n zero» | suc q ↦ «1|e2 n q» ])\n",
            "abbrev v : ℕ\nv = e2 (suc (suc zero)) (suc (suc (suc zero)))\nabbrev v2 : ℕ\nv2 = e2 (suc zero) zero\n",
            vec![("v", "suc (suc (suc zero))"), ("v2", "suc zero")],
        ),
        // a call in the SCRUTINEE and one in a case: e3 1 2 = elim (e3 0 2 = 2) [ … | suc q ↦ e3 0 q ] = e3 0 1 = 1
        (
            "e3",
            String::from(NAT),
            "abbrev e3 : ℕ → ℕ → ℕ\ne3 zero b = b\ne3 (suc n) b = elim («0|e3 n b») [ zero ↦ zero | suc q ↦ «1|e3 n q» ]\n",
            "abbrev v : ℕ\nv = e3 (suc zero) (suc (suc zero))\n",
            vec![("v", "suc zero")],
        ),
        // nested two deep: e4 1 0 2 = e4 0 1 0 = 1 ; e4 1 0 0 = e4 0 0 0 = 0 ; e4 1 2 1 = e4 0 1 1 = 1
        (
            "e4",
            String::from(NAT),
            "abbrev e4 : ℕ → ℕ → ℕ → ℕ\ne4 zero a b = a\n\
             e4 (suc n) a b = elim a [ zero ↦ elim b [ zero ↦ «0|e4 n zero zero» | suc q ↦ «1|e4 n q zero» ] | suc p ↦ «2|e4 n p b» ]\n",
            "abbrev v : ℕ\nv = e4 (suc zero) zero (suc (suc zero))\nabbrev v2 : ℕ\nv2 = e4 (suc zero) zero zero\n\
             abbrev v3 : ℕ\nv3 = e4 (suc zero) (suc (suc zero)) (suc zero)\n",
            vec![("v", "suc zero"), ("v2", "zero"), ("v3", "suc zero")],
        ),
        // under a let: e5 2 1 = suc (e5 1 0) = suc (suc (e5 0 0)) = 2
        (
            "e5",
            String::from(NAT),
            "abbrev e5 : ℕ → ℕ → ℕ\ne5 zero b = b\n\
             e5 (suc n) b = let r : ℕ = elim b [ zero ↦ «0|e5 n zero» | suc q ↦ «1|e5 n q» ] in suc r\n",
            "abbrev v : ℕ\nv = e5 (suc (suc zero)) (suc zero)\n",
            vec![("v", "suc (suc zero)")],
        ),
        // two constructors deep, so through the course-of-values memo: e7 4 1 = suc (e7 2 0) = suc (suc (e7 0 0)) = 2
        (
            "e7",
            String::from(NAT),
            "abbrev e7 : ℕ → ℕ → ℕ\ne7 zero b = b\ne7 (suc zero) b = b\n\
             e7 (suc (suc n)) b = suc (elim b [ zero ↦ «0|e7 n zero» | suc q ↦ «1|e7 n q» ])\n",
            "abbrev v : ℕ\nv = e7 (suc (suc (suc (suc zero)))) (suc zero)\n",
            vec![("v", "suc (suc zero)")],
        ),
        // on an indexed scrutinee: e8 2 2 (vc 1 0 (vc 0 0 vn)) = e8 1 1 (vc 0 0 vn) = e8 0 0 vn = 0 ; e8 1 0 vn = e8 0 0 vn = 0 ;
        // e8 1 2 (vc 1 0 (vc 0 0 vn)) = e8 0 1 (vc 0 0 vn) = 1, which the other case's call would not give
        (
            "e8",
            format!("{NAT}{VC}"),
            "abbrev e8 : ℕ → (k : ℕ) → Vc k → ℕ\ne8 zero k w = k\n\
             e8 (suc n) k w = elim w as (λ _ _. ℕ) [ vn ↦ «0|e8 n zero vn» | vc j x u ↦ «1|e8 n j u» ]\n",
            "abbrev v : ℕ\nv = e8 (suc (suc zero)) (suc (suc zero)) (vc (suc zero) zero (vc zero zero vn))\n\
             abbrev v2 : ℕ\nv2 = e8 (suc zero) zero vn\n\
             abbrev v3 : ℕ\nv3 = e8 (suc zero) (suc (suc zero)) (vc (suc zero) zero (vc zero zero vn))\n",
            vec![("v", "zero"), ("v2", "zero"), ("v3", "suc zero")],
        ),
        // the same at a goal that names the refined index through a definition (`Fam k` is ℕ)
        (
            "e18",
            format!("{NAT}{VC}abbrev Fam : ℕ → Type 0\nFam k = ℕ\n"),
            "abbrev e18 : ℕ → (k : ℕ) → Vc k → Fam k\ne18 zero k w = k\n\
             e18 (suc n) k w = elim w as (λ _ _. ℕ) [ vn ↦ «0|e18 n zero vn» | vc j x u ↦ «1|e18 n j u» ]\n",
            "abbrev v : ℕ\nv = e18 (suc (suc zero)) (suc (suc zero)) (vc (suc zero) zero (vc zero zero vn))\n\
             abbrev v2 : ℕ\nv2 = e18 (suc zero) zero vn\n",
            vec![("v", "zero"), ("v2", "zero")],
        ),
        // beneath a path constructor's case: the point clause's calls are the companions of the `loop i`
        // clause's; the line e6 (loop i) 2 1 is constantly suc (e6 … 1 0) = 2
        (
            "e6",
            format!("{NAT}{CIRCLE}"),
            "abbrev e6 : S¹ → ℕ → ℕ → ℕ\ne6 base zero b = b\ne6 base (suc n) b = suc (elim b [ zero ↦ ‹0|e6 base n zero› | suc q ↦ ‹1|e6 base n q› ])\n\
             e6 (loop i) zero b = b\ne6 (loop i) (suc n) b = suc (elim b [ zero ↦ «0|e6 (loop i) n zero» | suc q ↦ «1|e6 (loop i) n q» ])\n",
            "abbrev v : 𝕀 → ℕ\nv i = e6 (loop i) (suc (suc zero)) (suc zero)\n",
            vec![("v", "λ (i : 𝕀). suc (suc zero)")],
        ),
        // an `elim` on a scrutinee of a higher inductive type, the call in ITS path constructor's case:
        // e10 2 (loop i) 1 = e10 1 (loop i) 1 = e10 0 (loop i) 1 = 1
        (
            "e10",
            format!("{NAT}{CIRCLE}"),
            "abbrev e10 : ℕ → S¹ → ℕ → ℕ\ne10 zero s b = b\ne10 (suc n) s b = elim s [ base ↦ ‹0|e10 n base b› | loop i ↦ «0|e10 n (loop i) b» ]\n",
            "abbrev v : 𝕀 → ℕ\nv i = e10 (suc (suc zero)) (loop i) (suc zero)\n",
            vec![("v", "λ (i : 𝕀). suc zero")],
        ),
        // inside a λ in the body (the scrutinee is a λ-bound variable): as e2, e11 2 3 = 3
        (
            "e11",
            String::from(NAT),
            "abbrev e11 : ℕ → ℕ → ℕ\ne11 zero = λ c. c\ne11 (suc n) = λ c. suc (elim c [ zero ↦ «0|e11 n zero» | suc q ↦ «1|e11 n q» ])\n",
            "abbrev v : ℕ\nv = e11 (suc (suc zero)) (suc (suc (suc zero)))\nabbrev v2 : ℕ\nv2 = e11 (suc zero) zero\n",
            vec![("v", "suc (suc (suc zero))"), ("v2", "suc zero")],
        ),
        // with a written motive: as e2, e12 2 3 = 3
        (
            "e12",
            String::from(NAT),
            "abbrev e12 : ℕ → ℕ → ℕ\ne12 zero b = b\n\
             e12 (suc n) b = suc (elim b as (λ y. ℕ) [ zero ↦ «0|e12 n zero» | suc q ↦ «1|e12 n q» ])\n",
            "abbrev v : ℕ\nv = e12 (suc (suc zero)) (suc (suc (suc zero)))\nabbrev v2 : ℕ\nv2 = e12 (suc zero) zero\n",
            vec![("v", "suc (suc (suc zero))"), ("v2", "suc zero")],
        ),
        // inside a case of a tail `elim [ … ]` chain, so each call also writes the argument the chain matches on:
        // e13 2 0 3 = suc (e13 1 0 2) = suc (suc (e13 0 0 1)) = 3
        (
            "e13",
            String::from(NAT),
            "abbrev e13 : ℕ → ℕ → ℕ → ℕ\ne13 zero = λ a b. b\n\
             e13 (suc n) = elim [ zero ↦ λ b. suc (elim b [ zero ↦ «0|e13 n zero zero» | suc q ↦ «1|e13 n zero q» ]) | suc a ↦ λ b. «2|e13 n a b» ]\n",
            "abbrev v : ℕ\nv = e13 (suc (suc zero)) zero (suc (suc (suc zero)))\nabbrev v2 : ℕ\nv2 = e13 (suc zero) zero zero\n\
             abbrev v3 : ℕ\nv3 = e13 (suc (suc zero)) (suc zero) (suc (suc zero))\n",
            vec![
                ("v", "suc (suc (suc zero))"),
                ("v2", "suc zero"),
                ("v3", "suc (suc zero)"),
            ],
        ),
        // through an infinitary field, applied to the `elim`'s own field: e14 (node (λ k. leaf)) 2 = suc (e14 leaf 1) = 2
        (
            "e14",
            format!("{NAT}data T : Type 0 where\n  leaf : T\n  node : (ℕ → T) → T\n"),
            "abbrev e14 : T → ℕ → ℕ\ne14 leaf b = b\ne14 (node g) b = suc (elim b [ zero ↦ «0|e14 (g zero) zero» | suc q ↦ «1|e14 (g q) q» ])\n",
            "abbrev v : ℕ\nv = e14 (node (λ k. leaf)) (suc (suc zero))\nabbrev v2 : ℕ\nv2 = e14 (node (λ k. leaf)) zero\n",
            vec![("v", "suc (suc zero)"), ("v2", "suc zero")],
        ),
        // nested patterns in a case, which split the field again inside the expression: e16 2 3 = suc (e16 1 1) = suc (suc (e16 0 1)) = 3
        (
            "e16",
            String::from(NAT),
            "abbrev e16 : ℕ → ℕ → ℕ\ne16 zero b = b\n\
             e16 (suc n) b = suc (elim b [ zero ↦ «0|e16 n zero» | suc zero ↦ «1|e16 n (suc zero)» | suc (suc q) ↦ «2|e16 n q» ])\n",
            "abbrev v : ℕ\nv = e16 (suc (suc zero)) (suc (suc (suc zero)))\nabbrev v2 : ℕ\nv2 = e16 (suc zero) zero\n",
            vec![("v", "suc (suc (suc zero))"), ("v2", "suc zero")],
        ),
        // an implicit argument the calls leave unwritten: as e2, e9 {A = Bool} 2 true 3 = 3
        (
            "e9",
            String::from(NAT),
            "abbrev e9 : {A : Type 0} → ℕ → A → ℕ → ℕ\ne9 zero a b = b\n\
             e9 (suc n) a b = suc (elim b [ zero ↦ «0|e9 n a zero» | suc q ↦ «1|e9 n a q» ])\n",
            "abbrev v : ℕ\nv = e9 {A = Bool} (suc (suc zero)) true (suc (suc (suc zero)))\n\
             abbrev v2 : ℕ\nv2 = e9 {A = Bool} (suc zero) true zero\n",
            vec![("v", "suc (suc (suc zero))"), ("v2", "suc zero")],
        ),
        // index equations in the expression itself (the scrutinee's index `suc k` is no variable: the `vc` case
        // forces `j` to be `k`, and there is no `vn` case because `zero` is not `suc k`): r1 2 1 (vc 1 0 t) = suc (r1 1 1 (vc 1 1 t)) = suc (suc (r1 0 1 (vc 1 2 t))) = suc (suc 2) = 4
        (
            "r1",
            format!("{NAT}{VC}"),
            "abbrev r1 : ℕ → (k : ℕ) → Vc (suc k) → ℕ\nr1 zero k w = elim w [ vc j x u ↦ x ]\n\
             r1 (suc n) k w = elim w [ vc j x u ↦ suc («0|r1 n k (vc k (suc x) u)») ]\n",
            "abbrev v : ℕ\nv = r1 (suc (suc zero)) (suc zero) (vc (suc zero) zero (vc zero zero vn))\n",
            vec![("v", "suc (suc (suc (suc zero)))")],
        ),
        // a SECTION of the function inside a case (the mark takes the whole application, so that `zero` fits in
        // its place): s1 2 3 = suc (s1 1 2) = suc (suc (s1 0 1)) = 3
        (
            "s1",
            format!("{NAT}abbrev ap1 : (ℕ → ℕ) → ℕ → ℕ\nap1 f x = f x\n"),
            "abbrev s1 : ℕ → ℕ → ℕ\ns1 zero b = b\n\
             s1 (suc n) b = suc (elim b [ zero ↦ «0|ap1 (s1 n) zero» | suc q ↦ «1|ap1 (s1 n) q» ])\n",
            "abbrev v : ℕ\nv = s1 (suc (suc zero)) (suc (suc (suc zero)))\nabbrev v2 : ℕ\nv2 = s1 (suc zero) zero\n",
            vec![("v", "suc (suc (suc zero))"), ("v2", "suc zero")],
        ),
        // a call whose ARGUMENT is an `elim` expression holding another call (one mark: the marks do not nest; the
        // arguments are elaborated before the outer call is checked, so the refusal is the INNER call's, `a1 n q`):
        // a1 1 2 = a1 0 (suc (a1 0 1)) = a1 0 3 = 4
        (
            "a1",
            String::from(NAT),
            "abbrev a1 : ℕ → ℕ → ℕ\na1 zero b = suc b\n\
             a1 (suc n) b = «0|a1 n (elim b [ zero ↦ zero | suc q ↦ suc (a1 n q) ])»\n",
            "abbrev v : ℕ\nv = a1 (suc zero) (suc (suc zero))\n",
            vec![("v", "suc (suc (suc (suc zero)))")],
        ),
        // two recursive fields at one node, each call through a different field's hypothesis:
        // e15 (nd lf (nd lf lf)) 1 = suc (e15 (nd lf lf) 0) = suc (suc (e15 lf 0)) = 2 (`l`'s hypothesis would give 1) ;
        // e15 (nd (nd lf lf) lf) 0 = suc (e15 (nd lf lf) 0) = 2 (`r`'s would give 1)
        (
            "e15",
            format!("{NAT}data B : Type 0 where\n  lf : B\n  nd : B → B → B\n"),
            "abbrev e15 : B → ℕ → ℕ\ne15 lf b = b\ne15 (nd l r) b = suc (elim b [ zero ↦ «0|e15 l zero» | suc q ↦ «1|e15 r q» ])\n",
            "abbrev v : ℕ\nv = e15 (nd lf (nd lf lf)) (suc zero)\nabbrev v2 : ℕ\nv2 = e15 (nd (nd lf lf) lf) zero\n",
            vec![("v", "suc (suc zero)"), ("v2", "suc (suc zero)")],
        ),
        // through the memo at an INDEXED family: with w = vc 1 0 (vc 0 0 vn), e20 2 w 2 = suc (e20 0 vn 1) = 2 ;
        // e20 2 w 0 = suc (e20 0 vn 0) = 1
        (
            "e20",
            format!("{NAT}{VC}"),
            "abbrev e20 : (k : ℕ) → Vc k → ℕ → ℕ\ne20 k vn b = b\ne20 k (vc j x vn) b = b\n\
             e20 k (vc j x (vc i y u)) b = suc (elim b [ zero ↦ «0|e20 i u zero» | suc q ↦ «1|e20 i u q» ])\n",
            "abbrev v : ℕ\nv = e20 (suc (suc zero)) (vc (suc zero) zero (vc zero zero vn)) (suc (suc zero))\n\
             abbrev v2 : ℕ\nv2 = e20 (suc (suc zero)) (vc (suc zero) zero (vc zero zero vn)) zero\n",
            vec![("v", "suc (suc zero)"), ("v2", "suc zero")],
        ),
        // an implicit INDEX that the calls leave unwritten and change: e23 {3} (fs (fs fz)) 3 = suc (e23 (fs fz) 2) =
        // suc (suc (e23 fz 1)) = 3 ; e23 {2} (fs fz) 0 = suc (e23 fz 0) = 1
        (
            "e23",
            format!("{NAT}{FIN}"),
            "abbrev e23 : {m : ℕ} → Fin m → ℕ → ℕ\ne23 fz b = b\n\
             e23 (fs x) b = suc (elim b [ zero ↦ «0|e23 x zero» | suc q ↦ «1|e23 x q» ])\n",
            "abbrev v : ℕ\nv = e23 {m = suc (suc (suc zero))} (fs (fs fz)) (suc (suc (suc zero)))\n\
             abbrev v2 : ℕ\nv2 = e23 {m = suc (suc zero)} (fs fz) zero\n",
            vec![("v", "suc (suc (suc zero))"), ("v2", "suc zero")],
        ),
        // the function's OWN call inside an `elim` expression within a `mutual` block (its calls of the sibling have
        // a check and a hook of their own): me (e2 (e1 (f1 e0))) 2 = suc (me (e1 (f1 e0)) 1) = suc (mf (f1 e0) 1) =
        // suc (me e0 1) = 2 ; me (e2 e0) 0 = suc (me e0 0) = 1
        (
            "me",
            format!(
                "{NAT}mutual\n  data E : Type 0 where\n    e0 : E\n    e1 : F → E\n    e2 : E → E\n  \
                 data F : Type 0 where\n    f0 : F\n    f1 : E → F\n"
            ),
            "abbrev mutual\n  me : E → ℕ → ℕ\n  me e0 b = b\n  me (e1 y) b = mf y b\n  \
             me (e2 x) b = suc (elim b [ zero ↦ «0|me x zero» | suc q ↦ «1|me x q» ])\n  \
             mf : F → ℕ → ℕ\n  mf f0 b = b\n  mf (f1 x) b = me x b\n",
            "abbrev v : ℕ\nv = me (e2 (e1 (f1 e0))) (suc (suc zero))\nabbrev v2 : ℕ\nv2 = me (e2 e0) zero\n",
            vec![("v", "suc (suc zero)"), ("v2", "suc zero")],
        ),
        // the call in the WRITTEN MOTIVE, not in a case (`Fam k` is ℕ): e17 1 2 = elim 2 […| suc q ↦ q ] = 1
        (
            "e17",
            format!("{NAT}abbrev Fam : ℕ → Type 0\nFam k = ℕ\n"),
            "abbrev e17 : ℕ → ℕ → ℕ\ne17 zero b = b\n\
             e17 (suc n) b = elim b as (λ y. Fam («0|e17 n y»)) [ zero ↦ zero | suc q ↦ q ]\n",
            "abbrev v : ℕ\nv = e17 (suc zero) (suc (suc zero))\n",
            vec![("v", "suc zero")],
        ),
        // under an INTERVAL binder, the dimension a trailing argument of the call: as e2, the cube e21 2 3 j is constantly 3
        (
            "e21",
            String::from(NAT),
            "abbrev e21 : ℕ → ℕ → (i : 𝕀) → ℕ [ ]\ne21 zero b = λ i. b\n\
             e21 (suc n) b = λ i. suc (elim b [ zero ↦ «0|e21 n zero i» | suc q ↦ «1|e21 n q i» ])\n",
            "abbrev v : 𝕀 → ℕ\nv j = e21 (suc (suc zero)) (suc (suc (suc zero))) j\nabbrev v2 : 𝕀 → ℕ\nv2 j = e21 (suc zero) zero j\n",
            vec![
                ("v", "λ (j : 𝕀). suc (suc (suc zero))"),
                ("v2", "λ (j : 𝕀). suc zero"),
            ],
        ),
        // the scrutinee's index IS the variable recursed on: e24 2 (vc 1 0 (vc 0 0 vn)) = suc (e24 1 (vc 0 0 vn)) = 2
        (
            "e24",
            format!("{NAT}{VC}"),
            "abbrev e24 : (n : ℕ) → Vc n → ℕ\ne24 zero w = zero\ne24 (suc n) w = elim w [ vc j x u ↦ suc («0|e24 n u») ]\n",
            "abbrev v : ℕ\nv = e24 (suc (suc zero)) (vc (suc zero) zero (vc zero zero vn))\n",
            vec![("v", "suc (suc zero)")],
        ),
        // in a `where` helper's own clauses, a case naming the enclosing clause's variable `a` (a helper's
        // errors are reported on its enclosing declaration): w1 2 3 = go 2 3 = suc (go 1 2) = suc (suc (go 0 1)) = 3
        (
            "w1",
            String::from(NAT),
            "abbrev w1 : ℕ → ℕ → ℕ\nw1 a b = go a b where\n  go : ℕ → ℕ → ℕ\n  go zero y = y\n  \
             go (suc n) y = suc (elim y [ zero ↦ «0|go n a» | suc q ↦ «1|go n q» ])\n",
            "abbrev v : ℕ\nv = w1 (suc (suc zero)) (suc (suc (suc zero)))\nabbrev v2 : ℕ\nv2 = w1 (suc zero) zero\n",
            vec![("v", "suc (suc (suc zero))"), ("v2", "suc (suc zero)")],
        ),
    ];
    // the function's text with the calls and companions of group `keep` as written and the others as `zero`
    // (`None`: all as written), and each CALL kept: its text and where it begins in the text returned
    fn with_calls(marked: &str, keep: Option<u32>) -> (String, Vec<(String, usize)>) {
        let (mut out, mut kept) = (String::new(), Vec::new());
        let mut rest = marked;
        while let Some(a) = rest.find(['«', '‹']) {
            let is_call = rest[a..].starts_with('«');
            let (open, close) = if is_call {
                ('«', '»')
            } else {
                ('‹', '›')
            };
            let b = rest.find(close).expect("a mark must close");
            out.push_str(&rest[..a]);
            let (group, text) = rest[a + open.len_utf8()..b]
                .split_once('|')
                .expect("a mark must read group|text");
            let group: u32 = group.parse().expect("a mark's group must be a number");
            if keep.is_none_or(|k| k == group) {
                if is_call {
                    kept.push((text.to_string(), out.len()));
                }
                out.push_str(text);
            } else {
                out.push_str("zero");
            }
            rest = &rest[b + close.len_utf8()..];
        }
        out.push_str(rest);
        (out, kept)
    }
    for (decl, prelude, marked, uses, values) in &programs {
        let whole = format!("{prelude}{}{uses}", with_calls(marked, None).0);
        for (name, want) in values {
            assert_eq!(nf(&whole, name), *want, "{decl}: {name}");
        }
    }
}

/// A pattern forty constructors deep, `deep (suc (suc (… m))) = zero`, is refused for its forty missing
/// cases within the minute this test allows (in practice at once). Printing a constructor's fields twice at
/// each level doubles the time per level, and that work is outside the step count that other tests pin.
#[test]
fn the_missing_cases_of_a_forty_deep_pattern_are_listed_within_a_minute() {
    let nest = |innermost: &str, depth: usize| {
        (0..depth).fold(innermost.to_string(), |p, _| {
            if p.contains(' ') {
                format!("suc ({p})")
            } else {
                format!("suc {p}")
            }
        })
    };
    let src = format!(
        "{NAT}abbrev deep : ℕ → ℕ\ndeep ({}) = zero\n",
        nest("m", 40)
    );
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(first_error(&src, "deep"));
    });
    let (kind, msg) = rx
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("the forty-deep pattern is refused, and within a minute");
    assert_eq!(kind, "MissingCases", "{msg}");
    assert!(msg.contains("no clause covers 40 cases"), "{msg}");
    // the first and the deepest of the forty clauses to write, each written out in full
    let told = super::told_to_write(&msg);
    assert_eq!(told.len(), 40, "{msg}");
    assert_eq!(told[0], "deep zero = ");
    assert_eq!(told[39], format!("deep ({}) = ", nest("zero", 39)));
}

/// A recursive call may vary a constructor field (`l`) although a field matched further (`s : Susp (KK l)`, `KK l = ℕ`)
/// names it without depending on it: the function is admitted and computes as it does with `s : Susp ℕ`. So are two
/// variants in which the varied field types another (`w : Vec ℕ l`): `a` alone varied, and `l` and `w` varied together.
#[test]
fn a_sibling_field_a_call_varies_is_not_dropped_for_a_field_that_only_spells_it() {
    // the last argument is matched alike in the clauses of the path constructor and of its end points
    let each = |row: &dyn Fn(&str, &str) -> String| {
        (["north", "south", "(merid zero j)", "(merid (suc c) j)"].iter())
            .flat_map(|s| ["zero", "(suc zero)", "(suc (suc k))"].map(|k| row(s, k)))
            .collect::<String>()
    };
    // the recursive clauses of the `Vec` program below: `w` is the pattern written for the vector field, `l2` and `w2`
    // what the call writes for `l` and for the vector
    let rows = |w: &str, l2: &str, w2: &str| {
        each(&|s, k| format!("f (pc l {w} (suc a) {s}) {k} = f (pc {l2} {w2} a {s}) {k}\n"))
    };
    let program = |field: &str| {
        format!(
            "{NAT}data Susp (A : Type 0) : Type 0 where\n  north south : Susp A\n  \
             merid : (a : A) (i : 𝕀) → Susp A [ i = 0 ↦ north | i = 1 ↦ south ]\n\
             abbrev plus : ℕ → ℕ → ℕ\nplus zero n = n\nplus (suc m) n = suc (plus m n)\n\
             abbrev KK : ℕ → Type 0\nKK l = ℕ\n\
             data P : Type 0 where\n  pc : (l : ℕ) → (a : ℕ) → Susp ({field}) → P\n\
             abbrev tag : ℕ → Susp ℕ → Susp ℕ\ntag l north = north\ntag l south = south\n\
             tag l (merid a j) = merid (plus l a) j\n\
             abbrev f : P → ℕ → Susp ℕ\nf (pc l zero s) k = tag l s\n{}\
             abbrev p1 : (j : 𝕀) → Susp ℕ\np1 j = f (pc zero (suc (suc zero)) (merid (suc (suc (suc zero))) j)) (suc (suc (suc zero)))\n\
             abbrev p2 : (j : 𝕀) → Susp ℕ\np2 j = f (pc zero (suc (suc zero)) (merid zero j)) (suc zero)\n",
            each(&|s, k| format!("f (pc l (suc a) {s}) {k} = f (pc (suc l) a {s}) {k}\n"))
        )
    };
    // f (pc 0 2 (merid 3 j)) 3 = f (pc 1 1 …) 3 = f (pc 2 0 …) 3 = tag 2 (merid 3 j) = merid 5 j ; likewise merid 2 j
    for field in ["ℕ", "KK l"] {
        let src = program(field);
        assert_eq!(
            nf(&src, "p1"),
            "λ (j : 𝕀). merid (suc (suc (suc (suc (suc zero))))) j",
            "{field}"
        );
        assert_eq!(
            nf(&src, "p2"),
            "λ (j : 𝕀). merid (suc (suc zero)) j",
            "{field}"
        );
    }
    // `w : Vec ℕ l` is matched further and `s : Susp (KK2 {l} w)` names it without depending on it. Both programs must be
    // admitted: calls that vary only `a` (re-binding `w` without `l` would leave `s` ill-typed at the later match on `w`),
    // and calls that vary `l` and `w` together.
    let second = |nil_rows: String, cons_rows: String, p1: &str, p2: &str| {
        format!(
            "{NAT}data Susp (A : Type 0) : Type 0 where\n  north south : Susp A\n  \
             merid : (a : A) (i : 𝕀) → Susp A [ i = 0 ↦ north | i = 1 ↦ south ]\n\
             abbrev plus : ℕ → ℕ → ℕ\nplus zero n = n\nplus (suc m) n = suc (plus m n)\n\
             data Vec (A : Type 0) : ℕ → Type 0 where\n  nil : Vec A zero\n  \
             cons : {{n : ℕ}} → A → Vec A n → Vec A (suc n)\n\
             abbrev sumv : {{n : ℕ}} → Vec ℕ n → ℕ\nsumv nil = zero\nsumv (cons x xs) = plus x (sumv xs)\n\
             abbrev KK2 : {{n : ℕ}} → Vec ℕ n → Type 0\nKK2 v = ℕ\n\
             data P : Type 0 where\n  pc : (l : ℕ) → (w : Vec ℕ l) → (a : ℕ) → Susp (KK2 w) → P\n\
             abbrev tag : ℕ → Susp ℕ → Susp ℕ\ntag l north = north\ntag l south = south\n\
             tag l (merid a j) = merid (plus l a) j\n\
             abbrev f : P → ℕ → Susp ℕ\nf (pc l w zero s) k = tag (sumv w) s\n{nil_rows}{cons_rows}\
             abbrev p1 : (j : 𝕀) → Susp ℕ\np1 j = {p1}\nabbrev p2 : (j : 𝕀) → Susp ℕ\np2 j = {p2}\n"
        )
    };
    // f (pc l w a s) k = tag (sumv w) s: tag 2 (merid 0 j) = merid 2 j ; tag 0 (merid 2 j) = merid 2 j
    let src = second(
        rows("nil", "l", "nil"),
        rows("(cons x xs)", "l", "(cons x xs)"),
        "f (pc (suc (suc zero)) (cons (suc zero) (cons (suc zero) nil)) (suc (suc zero)) (merid zero j)) (suc (suc (suc zero)))",
        "f (pc zero nil (suc (suc zero)) (merid (suc (suc zero)) j)) zero",
    );
    assert_eq!(nf(&src, "p1"), "λ (j : 𝕀). merid (suc (suc zero)) j");
    assert_eq!(nf(&src, "p2"), "λ (j : 𝕀). merid (suc (suc zero)) j");
    // each call lengthens `w` by one more `x` (or a `zero`): f (pc 1 [3] 2 (merid 0 j)) 3 = tag (sumv [3, 3, 3]) (merid 0 j)
    // = merid 9 j ; f (pc 0 [] 2 (merid 1 j)) 0 = tag (sumv [0, 0]) (merid 1 j) = merid 1 j
    let src = second(
        rows("nil", "(suc l)", "(cons zero nil)"),
        rows("(cons x xs)", "(suc l)", "(cons x (cons x xs))"),
        "f (pc (suc zero) (cons (suc (suc (suc zero))) nil) (suc (suc zero)) (merid zero j)) (suc (suc (suc zero)))",
        "f (pc zero nil (suc (suc zero)) (merid (suc zero) j)) zero",
    );
    assert_eq!(
        nf(&src, "p1"),
        "λ (j : 𝕀). merid (suc (suc (suc (suc (suc (suc (suc (suc (suc zero))))))))) j"
    );
    assert_eq!(nf(&src, "p2"), "λ (j : 𝕀). merid (suc zero) j");
}

/// An entry's type may only SPELL an argument that a later match binds again (`e : KK2 {v} u` with `KK2 w = ℕ`). What antt says of a function does not turn on how a type is
/// spelled: all three programs are admitted under both spellings, with their values.
#[test]
fn an_entry_that_only_spells_an_argument_bound_again_fares_as_under_the_plain_spelling() {
    let program = |ty: &str| {
        format!(
            "{NAT}data Vec (A : Type 0) : ℕ → Type 0 where\n  nil : Vec A zero\n  \
             cons : {{n : ℕ}} → A → Vec A n → Vec A (suc n)\n\
             abbrev KK2 : {{n : ℕ}} → Vec ℕ n → Type 0\nKK2 v = ℕ\n\
             data Tag2 (v : ℕ) (e : ℕ) : Type 0 where\n  tg : Tag2 v e\n\
             data Lst (A : Type 0) : Type 0 where\n  nl : Lst A\n  cn : A → Lst A → Lst A\n\
             abbrev g : (v : ℕ) → (u : Vec ℕ v) → (e : {ty}) → Lst (Tag2 v e) → ℕ → ℕ\n\
             g v u e nl m = zero\ng v u e (cn t ts) zero = suc zero\n\
             g v u e (cn t ts) (suc m) = suc (g v u e ts m)\n\
             abbrev z1 : ℕ\nz1 = g (suc zero) (cons zero nil) (suc (suc zero)) (cn tg (cn tg nl)) (suc (suc (suc zero)))\n"
        )
    };
    // g 1 [0] 2 [tg, tg] 3 = suc (g … [tg] 2) = suc (suc (g … [] 1)) = 2
    for ty in ["ℕ", "KK2 u"] {
        assert_eq!(nf(&program(ty), "z1"), "suc (suc zero)", "{ty}");
    }
    // the same where a parameter of the matched type only spells `u`, so that a field of the matched constructor is typed over it
    let seed = |ty: &str| {
        format!(
            "{NAT}data Vec (A : Type 0) : ℕ → Type 0 where\n  nil : Vec A zero\n  \
             cons : {{n : ℕ}} → A → Vec A n → Vec A (suc n)\n\
             abbrev KK2 : {{n : ℕ}} → Vec ℕ n → Type 0\nKK2 v = ℕ\n\
             data Tag3 (v : ℕ) (A : Type 0) : Type 0 where\n  tg3 : A → Tag3 v A\n\
             data Lst (A : Type 0) : Type 0 where\n  nl : Lst A\n  cn : A → Lst A → Lst A\n\
             abbrev g3 : (v : ℕ) → (u : Vec ℕ v) → Lst (Tag3 v ({ty})) → ℕ → ℕ\n\
             g3 v u nl m = zero\ng3 v u (cn t ts) zero = suc zero\n\
             g3 v u (cn t ts) (suc m) = suc (g3 v u ts m)\n\
             abbrev z3 : ℕ\nz3 = g3 (suc zero) (cons zero nil) (cn (tg3 zero) (cn (tg3 zero) nl)) (suc (suc (suc zero)))\n"
        )
    };
    for ty in ["ℕ", "KK2 u"] {
        assert_eq!(nf(&seed(ty), "z3"), "suc (suc zero)", "{ty}");
    }
    // and where what is matched, at a match with index equations, is the entry whose type only spells `u` (through `KK5 u = zero`)
    let rule3 = |ix: &str| {
        format!(
            "{NAT}data Vec (A : Type 0) : ℕ → Type 0 where\n  nil : Vec A zero\n  \
             cons : {{n : ℕ}} → A → Vec A n → Vec A (suc n)\n\
             data Fin : ℕ → Type 0 where\n  fz : {{n : ℕ}} → Fin (suc n)\n  fs : {{n : ℕ}} → Fin n → Fin (suc n)\n\
             data Lst (A : Type 0) : Type 0 where\n  nl : Lst A\n  cn : A → Lst A → Lst A\n\
             abbrev KK5 : {{n : ℕ}} → Vec ℕ n → ℕ\nKK5 w = zero\n\
             data Tag4 (v : ℕ) (k : ℕ) (x : Fin k) : Type 0 where\n  tg4 : Tag4 v k x\n\
             abbrev g4 : (v : ℕ) → (u : Vec ℕ v) → (x : Fin (suc ({ix}))) → Lst (Tag4 v (suc ({ix})) x) → ℕ\n\
             g4 v u x nl = zero\ng4 v u fz (cn t ts) = suc zero\ng4 v u (fs y) (cn t ts) = zero\n\
             abbrev c1 : ℕ\nc1 = g4 (suc zero) (cons zero nil) fz (cn tg4 nl)\n"
        )
    };
    for ix in ["zero", "KK5 u"] {
        assert_eq!(nf(&rule3(ix), "c1"), "suc zero", "{ix}");
    }
}

/// A type that only spells an argument which a later match binds again, through a definition: `Big u` with `Big w = Vec ℕ big`. The function is admitted, and costs about what it
/// costs with `Vec ℕ big` written out: `big` stays folded; its normal form holds a numeral 1,024 long.
#[test]
fn a_type_spelled_through_a_definition_costs_about_what_it_costs_written_out() {
    let program = |ty: &str| {
        format!(
            "{NAT}data Vec (A : Type 0) : ℕ → Type 0 where\n  nil : Vec A zero\n  \
             cons : {{n : ℕ}} → A → Vec A n → Vec A (suc n)\n\
             abbrev dbl : ℕ → ℕ\ndbl zero = zero\ndbl (suc n) = suc (suc (dbl n))\n\
             abbrev big : ℕ\nbig = dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (suc zero))))))))))\n\
             abbrev Big : {{n : ℕ}} → Vec ℕ n → Type 0\nBig w = Vec ℕ big\n\
             data TagB (v : ℕ) (A : Type 0) (e : A) : Type 0 where\n  tgb : TagB v A e\n\
             data Lst (A : Type 0) : Type 0 where\n  nl : Lst A\n  cn : A → Lst A → Lst A\n\
             abbrev g : (v : ℕ) → (u : Vec ℕ v) → (e : {ty}) → Lst (TagB v ({ty}) e) → ℕ → ℕ\n\
             g v u e nl m = zero\ng v u e (cn t ts) zero = suc zero\n\
             g v u e (cn t ts) (suc m) = suc (g v u e ts m)\n"
        )
    };
    let of = |ty: &'static str| {
        let src = program(ty);
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == "g").expect("g");
            assert_eq!(
                d.status,
                crate::session::Status::Admitted,
                "{ty}: {:?}",
                d.errors
            );
            d.steps.elaboration
        })
    };
    let (plain, spelled) = (of("Vec ℕ big"), of("Big u"));
    assert!(
        spelled < plain * 2,
        "spelled through `Big u` it takes {spelled} steps, written out {plain}"
    );
}

/// So where the name sits a thousand constructors deep in the type (`Vec ℕ (suc (… (KK u)))` with `KK w = zero`): admitted, within the default limits.
#[test]
fn a_name_that_a_type_only_spells_a_thousand_constructors_deep_is_no_bar() {
    let d = 1_000;
    let ty = format!("Vec ℕ ({}KK u{})", "suc (".repeat(d), ")".repeat(d));
    let src = format!(
        "{NAT}data Vec (A : Type 0) : ℕ → Type 0 where\n  nil : Vec A zero\n  \
         cons : {{n : ℕ}} → A → Vec A n → Vec A (suc n)\n\
         abbrev KK : {{n : ℕ}} → Vec ℕ n → ℕ\nKK w = zero\n\
         data TagB (v : ℕ) (A : Type 0) (e : A) : Type 0 where\n  tgb : TagB v A e\n\
         data Lst (A : Type 0) : Type 0 where\n  nl : Lst A\n  cn : A → Lst A → Lst A\n\
         abbrev g : (v : ℕ) → (u : Vec ℕ v) → (e : {ty}) → Lst (TagB v ({ty}) e) → ℕ → ℕ\n\
         g v u e nl m = zero\ng v u e (cn t ts) zero = suc zero\n\
         g v u e (cn t ts) (suc m) = suc (g v u e ts m)\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let g = c.decls.iter().find(|x| x.name == "g").expect("g");
        assert_eq!(g.status, crate::session::Status::Admitted, "{:?}", g.errors);
    });
}

/// So at a TUPLE pattern: `e : KK2 u`, and `p`, which `u`'s type names, is taken apart. Admitted under both spellings, with its value.
#[test]
fn at_a_tuple_pattern_an_entry_that_only_spells_an_argument_fares_as_spelled_plainly() {
    let program = |ty: &str| {
        format!(
            "{NAT}data Vec (A : Type 0) : ℕ → Type 0 where\n  nil : Vec A zero\n  \
             cons : {{n : ℕ}} → A → Vec A n → Vec A (suc n)\n\
             abbrev KK2 : {{n : ℕ}} → Vec ℕ n → Type 0\nKK2 v = ℕ\n\
             data Tag2 (v : ℕ) (e : ℕ) : Type 0 where\n  tg : Tag2 v e\n\
             data Lst (A : Type 0) : Type 0 where\n  nl : Lst A\n  cn : A → Lst A → Lst A\n\
             abbrev g6 : (p : ℕ × ℕ) → (u : Vec ℕ p.0) → (e : {ty}) → Lst (Tag2 p.0 e) → ℕ\n\
             g6 p u e nl = zero\ng6 (a , b) u e (cn t ts) = a\n\
             abbrev c2 : ℕ\nc2 = g6 (suc zero , zero) (cons zero nil) (suc (suc zero)) (cn tg nl)\n"
        )
    };
    for ty in ["ℕ", "KK2 u"] {
        assert_eq!(nf(&program(ty), "c2"), "suc zero", "{ty}");
    }
}

/// Beneath a path constructor's pattern, an argument whose type only MENTIONS an argument that depends on the matched one (`y : KY u` with `KY w = Bool`, `u : KB s`): the clauses
/// are admitted as with `y : Bool` written, compute the same, and cost about the same.
#[test]
fn beneath_a_path_constructor_a_type_that_only_mentions_a_dependent_argument_is_no_bar() {
    let program = |ty: &str| {
        format!(
            "data Bool : Type 0 where\n  true : Bool\n  false : Bool\n\
             data Susp (A : Type 0) : Type 0 where\n  north : Susp A\n  south : Susp A\n  \
             merid : A → (i : 𝕀) → Susp A [ i = 0 ↦ north | i = 1 ↦ south ]\n\
             abbrev KB : Susp Bool → Type 0\nKB s = Bool\n\nabbrev KY : Bool → Type 0\nKY u = Bool\n\
             abbrev g : (s : Susp Bool) → (u : KB s) → {ty} → Bool\n\
             g north u true = true\ng north u false = false\ng south u true = true\ng south u false = false\n\
             g (merid a j) u true = true\ng (merid a j) u false = false\n\
             abbrev p1 : Bool\np1 = g north true false\n\
             abbrev p2 : (j : 𝕀) → Bool\np2 j = g (merid true j) false true\n"
        )
    };
    for ty in ["Bool", "KY u"] {
        assert_eq!(nf(&program(ty), "p1"), "false", "{ty}");
        assert_eq!(nf(&program(ty), "p2"), "λ (j : 𝕀). true", "{ty}");
    }
    // a type that is small as written and enormous in normal form (a tower of pairs, 2¹⁶ components) costs about what its plain
    // spelling costs, though nothing here even matches that argument
    let tower = |ty: &str| {
        let mut s = String::from(
            "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\ndata Bool : Type 0 where\n  true : Bool\n  false : Bool\n\
             data Susp (A : Type 0) : Type 0 where\n  north : Susp A\n  south : Susp A\n  \
             merid : A → (i : 𝕀) → Susp A [ i = 0 ↦ north | i = 1 ↦ south ]\n\
             abbrev KB : Susp Bool → Type 0\nKB s = Bool\n\
             abbrev T0 : Type 0 → Type 0 → Type 0\nT0 A B = (b : B) × A\n",
        );
        for i in 1..=16 {
            s += &format!(
                "abbrev T{i} : Type 0 → Type 0 → Type 0\nT{i} A B = (l : T{} B B) × T{} A B\n",
                i - 1,
                i - 1
            );
        }
        s += "abbrev KT : Bool → Type 0\nKT u = T16 Bool ℕ\nabbrev KY : Bool → Type 0\nKY true = Bool\nKY false = ℕ\n";
        s += &format!(
            "abbrev gs : (s : Susp Bool) → (u : KB s) → {ty} → Bool → Bool\n\
             gs north u y true = true\ngs north u y false = false\ngs south u y true = true\ngs south u y false = false\n\
             gs (merid a j) u y true = true\ngs (merid a j) u y false = false\n"
        );
        s
    };
    let steps = |ty: &str| {
        let src = tower(ty);
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == "gs").expect("gs");
            assert_eq!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
            d.steps.elaboration
        })
    };
    let (plain, spelled) = (steps("T16 Bool ℕ"), steps("KT u"));
    assert!(spelled <= plain * 3, "spelled {spelled}, plain {plain}");
    // and a type that really depends on `u`, deep inside, is asked nothing costly: it stays dependent
    let genuine = steps("T16 (KY u → Bool) ℕ");
    assert!(genuine <= plain * 3, "genuine {genuine}, plain {plain}");
    // an argument that an index equation determines as a constructor's FIELD
    let determined = String::from(
        "data Bool : Type 0 where\n  true : Bool\n  false : Bool\n\
         data Susp (A : Type 0) : Type 0 where\n  north : Susp A\n  south : Susp A\n  \
         merid : A → (i : 𝕀) → Susp A [ i = 0 ↦ north | i = 1 ↦ south ]\n\
         abbrev KB : Susp Bool → Type 0\nKB s = Bool\n\nabbrev KY : Bool → Type 0\nKY u = Bool\n\
         data T (s : Susp Bool) (u : KB s) : KY u → Type 0 where\n  mk : (k : KY u) → T s u k\n\
         abbrev f : (s : Susp Bool) → (u : KB s) → (n : KY u) → T s u n → Bool → Bool\n\
         f s u n (mk k) true = k\nf north true n (mk k) false = k\nf north false n (mk k) false = k\n\
         f south true n (mk k) false = k\nf south false n (mk k) false = k\n\
         f (merid a j) true n (mk k) false = k\nf (merid a j) false n (mk k) false = k\n\
         abbrev q1 : (j : 𝕀) → Bool\nq1 j = f (merid true j) false true (mk true) false\n",
    );
    assert_eq!(nf(&determined, "q1"), "λ (j : 𝕀). true");
}

/// Calls one constructor deep at a course-of-values memo node whose own match has index equations
/// (`lf : B (double m)`), beside the calls two deep that make it one: each is the memo's component for its field.
/// No such call (`deep`), one (`used`), two beside two that are two deep (`both`): admitted, with the values the clauses give.
#[test]
fn calls_one_deep_at_a_memo_node_of_a_match_with_index_equations_have_the_clauses_values() {
    let src = format!(
        "{NAT}abbrev double : ℕ → ℕ\ndouble zero = zero\ndouble (suc n) = suc (suc (double n))\n\
         abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         data B : (x : ℕ) → Type 0 where\n  lf : (m : ℕ) → B (double m)\n  \
         bin : {{n : ℕ}} → (x : B n) → (x' : B n) → B n\n\
         abbrev deep : (n : ℕ) → (x : B n) → ℕ\ndeep _ (lf m) = m\ndeep _ (bin (lf m) c) = zero\n\
         deep n (bin (bin a b) c) = deep n a\n\
         abbrev used : (n : ℕ) → (x : B n) → ℕ\nused _ (lf m) = m\n\
         used n (bin (lf m) c) = suc (used n c)\nused n (bin (bin a b) c) = used n a\n\
         abbrev both : (n : ℕ) → (x : B n) → ℕ\nboth _ (lf m) = m\n\
         both n (bin (lf m) c) = plus (both n c) (both n c)\n\
         both n (bin (bin a b) c) = plus (both n a) (double (both n b))\n\
         abbrev l1 : B (suc (suc zero))\nl1 = lf (suc zero)\n\
         abbrev l2 : B (suc (suc (suc (suc zero))))\nl2 = lf (suc (suc zero))\n\
         abbrev n1 : ℕ\nn1 = deep (suc (suc zero)) (bin (bin l1 l1) l1)\n\
         abbrev u1 : ℕ\nu1 = used (suc (suc zero)) (bin l1 l1)\n\
         abbrev u2 : ℕ\nu2 = used (suc (suc zero)) (bin (bin l1 l1) l1)\n\
         abbrev u3 : ℕ\nu3 = used (suc (suc zero)) (bin l1 (bin l1 l1))\n\
         abbrev b1 : ℕ\nb1 = both (suc (suc (suc (suc zero)))) (bin (bin l2 (bin l2 l2)) l2)\n\
         abbrev b2 : ℕ\nb2 = both (suc (suc (suc (suc zero)))) (bin (bin (bin l2 l2) l2) l2)\n"
    );
    let num = |n: usize| {
        let mut s = String::from("zero");
        for k in 0..n {
            s = if k == 0 {
                format!("suc {s}")
            } else {
                format!("suc ({s})")
            };
        }
        s
    };
    // deep: the left-most leaf of (bin (bin l1 l1) l1) is lf 1
    assert_eq!(nf(&src, "n1"), num(1));
    // used: (bin l1 l1) ↦ suc (used at l1) = 2; (bin (bin l1 l1) l1) ↦ used at the inner bin's first field, l1 = 1;
    // (bin l1 (bin l1 l1)) ↦ suc (used at (bin l1 l1)) = 3
    assert_eq!(nf(&src, "u1"), num(2));
    assert_eq!(nf(&src, "u2"), num(1));
    assert_eq!(nf(&src, "u3"), num(3));
    // both: two calls at two depths, weighted so that a swapped route shows (the swapped values are 8 and 10)
    assert_eq!(nf(&src, "b1"), num(10));
    assert_eq!(nf(&src, "b2"), num(8));
    // where the memo node re-binds a SIBLING field (the deep call varies `k`, a field of `wk`), which the one-deep call
    // keeps; where the matched argument's index is no bare variable (`x : T (suc n)`), so that the node's members
    // are not its index terms; and at a one-element result type
    let more = format!(
        "{NAT}abbrev double : ℕ → ℕ\ndouble zero = zero\ndouble (suc n) = suc (suc (double n))\n\
         abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         data B : (x : ℕ) → Type 0 where\n  lf : (m : ℕ) → B (double m)\n  \
         bin : {{n : ℕ}} → (x : B n) → (x' : B n) → B n\n\
         data W : Type 0 where\n  wk : (k : ℕ) → W\n\
         abbrev fs : (w : W) → (n : ℕ) → (x : B n) → ℕ\nfs (wk k) _ (lf m) = plus k m\n\
         fs (wk k) n (bin (lf m) c) = suc (fs (wk k) n c)\n\
         fs (wk k) n (bin (bin a b) c) = fs (wk (suc k)) n a\n\
         abbrev fsu : (w : W) → (n : ℕ) → (x : B n) → Prim.Unit {{0}}\nfsu (wk k) _ (lf m) = record {{}}\n\
         fsu (wk k) n (bin (lf m) c) = fsu (wk k) n c\n\
         fsu (wk k) n (bin (bin a b) c) = fsu (wk (suc k)) n a\n\
         data T : (x : ℕ) → Type 0 where\n  tl : (m : ℕ) → T m\n  tb : {{n : ℕ}} → (x : T n) → (x' : T n) → T n\n\
         abbrev gs : (n : ℕ) → (x : T (suc n)) → ℕ\ngs n (tl m) = m\n\
         gs n (tb (tl m) c) = suc (gs n c)\ngs n (tb (tb a b) c) = gs n a\n\
         abbrev l1 : B (suc (suc zero))\nl1 = lf (suc zero)\n\
         abbrev s1 : ℕ\ns1 = fs (wk zero) (suc (suc zero)) (bin l1 l1)\n\
         abbrev s2 : ℕ\ns2 = fs (wk (suc (suc (suc zero)))) (suc (suc zero)) (bin (bin l1 l1) l1)\n\
         abbrev g1 : ℕ\ng1 = gs zero (tb (tl (suc zero)) (tl (suc zero)))\n\
         abbrev g2 : ℕ\ng2 = gs zero (tb (tb (tl (suc zero)) (tl (suc zero))) (tl (suc zero)))\n"
    );
    // fs: (bin l1 l1) ↦ suc (fs at l1) = suc (0 + 1) = 2; (bin (bin l1 l1) l1) from k = 3 ↦ fs (wk 4) at l1 = 4 + 1 = 5
    assert_eq!(nf(&more, "s1"), num(2));
    assert_eq!(nf(&more, "s2"), num(5));
    // gs: (tb (tl 1) (tl 1)) ↦ suc (gs at tl 1) = 2; (tb (tb (tl 1) (tl 1)) (tl 1)) ↦ gs at tl 1 = 1
    assert_eq!(nf(&more, "g1"), num(2));
    assert_eq!(nf(&more, "g2"), num(1));
    {
        let more = more.clone();
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&more, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == "fsu").expect("fsu");
            assert_eq!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
        });
    }
    // a FUNCTION-VALUED field at such a node, not called: admitted, at a result type with values as at a one-element
    // one (called: calls_through_a_function_valued_field_at_a_memo_node_with_index_equations_have_the_clauses_values)
    let inf = format!(
        "{NAT}abbrev double : ℕ → ℕ\ndouble zero = zero\ndouble (suc n) = suc (suc (double n))\n\
         data IT : (x : ℕ) → Type 0 where\n  il : (m : ℕ) → IT (double m)\n  \
         ib : {{n : ℕ}} → (x : IT n) → (k : ℕ → IT n) → IT n\n\
         abbrev inf : (n : ℕ) → (x : IT n) → ℕ\ninf _ (il m) = m\ninf n (ib (il m) k) = zero\n\
         inf n (ib (ib a k') k) = inf n a\n\
         abbrev infu : (n : ℕ) → (x : IT n) → Prim.Unit {{0}}\ninfu _ (il m) = record {{}}\n\
         infu n (ib (il m) k) = record {{}}\ninfu n (ib (ib a k') k) = infu n a\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&inf, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "infu").expect("infu");
        assert_eq!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
        let d = c.decls.iter().find(|d| d.name == "inf").expect("inf");
        assert_eq!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
    });
}

/// Calls through a FUNCTION-VALUED field at a course-of-values memo node whose own match has index equations: the
/// memo's component for such a field takes the field's own arguments first.
#[test]
fn calls_through_a_function_valued_field_at_a_memo_node_with_index_equations_have_the_clauses_values()
 {
    let src = format!(
        "{NAT}abbrev double : ℕ → ℕ\ndouble zero = zero\ndouble (suc n) = suc (suc (double n))\n\
         data O : (x : ℕ) → Type 0 where\n  ol : (m : ℕ) → O (double m)\n  os : {{n : ℕ}} → (x : O n) → O n\n  \
         olim : {{n : ℕ}} → (g : ℕ → O n) → O n\n\
         abbrev fo : (n : ℕ) → (x : O n) → ℕ\nfo _ (ol m) = m\nfo n (os (ol m)) = zero\nfo n (os (os o)) = suc (fo n o)\n\
         fo n (os (olim g)) = zero\nfo n (olim g) = suc (fo n (g zero))\n\
         abbrev k3 : ℕ → O (double (suc (suc (suc zero))))\nk3 z = os (os (ol (suc (suc (suc zero)))))\n\
         abbrev v1 : ℕ\nv1 = fo (double (suc (suc (suc zero)))) (olim k3)\n"
    );
    // fo 6 (olim k3) = suc (fo 6 (k3 0)) = suc (fo 6 (os (os (ol 3)))) = suc (suc (fo 6 (ol 3))) = suc (suc 3) = 5
    assert_eq!(nf(&src, "v1"), "suc (suc (suc (suc (suc zero))))");
    // the field's type DEPENDING on its argument (the index terms are read under the binder), and a field of arity two
    // whose second domain names the first and whose index names the second (a reader's programs; values by hand)
    let dep = format!(
        "{NAT}abbrev double : ℕ → ℕ\ndouble zero = zero\ndouble (suc n) = suc (suc (double n))\n\
         abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         data Fin : (x : ℕ) → Type 0 where\n  fz : {{n : ℕ}} → Fin (suc n)\n  fs : {{n : ℕ}} → (i : Fin n) → Fin (suc n)\n\
         abbrev toN : {{n : ℕ}} → Fin n → ℕ\ntoN fz = zero\ntoN (fs i) = suc (toN i)\n\
         data Q : (x : ℕ) → Type 0 where\n  ql : (m : ℕ) → Q (double m)\n  qs : {{n : ℕ}} → (x : Q n) → Q n\n  \
         qlim : (g : (k : ℕ) → Q (double k)) → Q zero\n\
         abbrev kq : (k : ℕ) → Q (double k)\nkq zero = ql zero\nkq (suc k) = qs (qs (qs (qs (ql (suc k)))))\n\
         abbrev fq : (n : ℕ) → (x : Q n) → ℕ\nfq _ (ql m) = m\nfq n (qs (ql m)) = zero\nfq n (qs (qs o)) = suc (fq n o)\n\
         fq n (qs (qlim g)) = zero\n\
         fq _ (qlim g) = plus (fq (double (suc (suc zero))) (g (suc (suc zero)))) (fq (double zero) (g zero))\n\
         abbrev d1 : ℕ\nd1 = fq zero (qlim kq)\n\
         data R : (x : ℕ) → Type 0 where\n  rl : (m : ℕ) → R (double m)\n  rs : {{n : ℕ}} → (x : R n) → R n\n  \
         rup : {{n : ℕ}} → (x : R n) → R (suc n)\n  \
         rlim : {{n : ℕ}} → (g : (k : ℕ) → (j : Fin (suc k)) → R (plus (toN j) n)) → R n\n\
         abbrev six : ℕ\nsix = double (suc (suc (suc zero)))\n\
         abbrev el : (a : ℕ) → R (plus a six)\nel zero = rs (rs (rl (suc (suc (suc zero)))))\nel (suc a) = rup (rs (rs (el a)))\n\
         abbrev kr : (k : ℕ) → (j : Fin (suc k)) → R (plus (toN j) six)\nkr k j = el (toN j)\n\
         abbrev fr : (n : ℕ) → (x : R n) → ℕ\nfr _ (rl m) = m\nfr n (rs (rl m)) = zero\nfr n (rs (rs o)) = suc (fr n o)\n\
         fr n (rs (rup o)) = zero\nfr n (rs (rlim g)) = zero\nfr _ (rup {{n}} o) = suc (suc (fr n o))\n\
         fr n (rlim g) = plus (fr n (g zero fz)) (double (fr (suc n) (g (suc zero) (fs fz))))\n\
         abbrev d3 : ℕ\nd3 = fr six (rlim kr)\n"
    );
    // fq 4 (kq 2) = suc (suc 2) = 4 and fq 0 (kq 0) = 0: 4
    assert_eq!(nf(&dep, "d1"), "suc (suc (suc (suc zero)))");
    // fr 6 (el 0) = 4; fr 7 (el 1) = suc (suc (suc (fr 6 (el 0)))) = 7: 4 + 14 = 18
    assert_eq!(
        nf(&dep, "d3"),
        (0..18).fold("zero".to_string(), |s, _| if s == "zero" {
            "suc zero".to_string()
        } else {
            format!("suc ({s})")
        })
    );
}

/// An index equation of a case is solved also for a variable of the function's own that stands in the matched
/// type's PARAMETERS: `a1 u rfl = u` at `Eq y (double u)`, the equality written with the function's `y` on its
/// parameter side. The match does not re-bind `y` (an eliminator's parameters are fixed), but the case's leftover
/// equation has `y` bare on one side, which is all §6.6's solution step needs. Values by `rfl`; K, a second
/// equation on the same parameter between two stuck terms, and a wrong program of the shape stay refused; an entry
/// bound since `y` that mentions it and is not moved (a memo above) is a located refusal.
#[test]
fn an_index_equation_is_solved_for_the_functions_own_variable_in_a_parameter() {
    let pre = format!(
        "{NAT}data Eq {{A : Type 0}} (x : A) : (x' : A) → Type 0 where\n  rfl : Eq {{A = A}} x x\n\
         abbrev double : ℕ → ℕ\ndouble zero = zero\ndouble (suc n) = suc (suc (double n))\n"
    );
    let right = format!(
        "{pre}abbrev a1 : {{y : ℕ}} → (u : ℕ) → Eq {{A = ℕ}} y (double u) → ℕ\na1 u rfl = u\n\
         abbrev a1v : Eq {{A = ℕ}} (a1 {{y = double (suc (suc zero))}} (suc (suc zero)) rfl) (suc (suc zero))\na1v = rfl\n\
         abbrev a2 : {{y : ℕ}} → (u : ℕ) → Eq {{A = ℕ}} y (double u) → ℕ\na2 {{y}} u rfl = y\n\
         abbrev a2v : Eq {{A = ℕ}} (a2 {{y = double (suc zero)}} (suc zero) rfl) (suc (suc zero))\na2v = rfl\n\
         data L (n : ℕ) : Type 0 where\n  ln : L n\n  lc : ℕ → L n → L n\n\
         abbrev len : (y : ℕ) → (l : L y) → (u : ℕ) → Eq {{A = ℕ}} y (double u) → ℕ\nlen y ln u rfl = u\n\
         len y (lc a l) u rfl = suc (len y l u rfl)\n\
         abbrev lenv : Eq {{A = ℕ}} (len (double (suc zero)) (lc zero (lc zero ln)) (suc zero) rfl) (suc (suc (suc zero)))\n\
         lenv = rfl\n\
         data B4 (n : ℕ) : ℕ → ℕ → Type 0 where\n  b4a : B4 n n zero\n  b4b : B4 n n (suc zero)\n\
         abbrev p8o : (y u : ℕ) → B4 y (suc u) y → ℕ\np8o y u b4b = y\n\
         abbrev p8ov : Eq {{A = ℕ}} (p8o (suc zero) zero b4b) (suc zero)\np8ov = rfl\n\
         data Bar3 (n : ℕ) : ℕ → ℕ → Type 0 where\n  bar3 : Bar3 n n zero\n\
         abbrev v13 : (y u : ℕ) → (k : ℕ) → Bar3 y (suc u) y → ℕ\nv13 y u zero e = elim e [ ]\nv13 y u (suc k) e = elim e [ ]\n"
    );
    // (`p8o` omits the case `b4a`, impossible only AFTER `y` is solved, `y := suc u` then `suc u ≟ zero`; `v13`
    // writes such a case's refutation under a constructor pattern: the path that refutes a case has the list too)
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&right, antt_terms::StackBudget::UNLIMITED);
        for d in &c.decls {
            assert_eq!(
                d.status,
                crate::session::Status::Admitted,
                "{}: {:?}",
                d.name,
                d.errors
            );
            assert!(d.notes.is_empty(), "{}: {:?}", d.name, d.notes);
        }
    });
    let refused = |src: String, f: &'static str| {
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == f).expect(f);
            assert_ne!(d.status, crate::session::Status::Admitted, "{f}");
            let e = d.errors.first().expect("an error");
            (e.kind.name(), e.words().into_owned())
        })
    };
    // K: the equation is between the parameter variable and itself; deleting it is never a rule
    let (kind, msg) = refused(
        format!(
            "{pre}abbrev k1 : (a : ℕ) → (P : Eq {{A = ℕ}} a a → Type 0) → P rfl → (e : Eq {{A = ℕ}} a a) → P e\nk1 a P p rfl = p\n"
        ),
        "k1",
    );
    assert_eq!(kind, "IndexEquationNotSolved", "{msg}");
    assert!(msg.contains("that would be axiom K"), "{msg}");
    // UIP by clauses: the first match determines `b`, the second then stands at a loop
    let (kind, msg) = refused(
        format!(
            "{pre}abbrev k2 : (a b : ℕ) → (p q : Eq {{A = ℕ}} a b) → Eq {{A = Eq {{A = ℕ}} a b}} p q\nk2 a b rfl rfl = rfl\n"
        ),
        "k2",
    );
    assert_eq!(kind, "IndexEquationNotSolved", "{msg}");
    assert!(msg.contains("that would be axiom K"), "{msg}");
    // a loop reached only after a parameter is solved: `r` solves `a := double u`, then `e` is a loop at `double u`
    let (kind, msg) = refused(
        format!(
            "{pre}abbrev k3 : (a u : ℕ) → (r : Eq {{A = ℕ}} a (double u)) → (P : Eq {{A = ℕ}} a a → Type 0) → P rfl → (e : Eq {{A = ℕ}} a a) → P e\nk3 a u rfl P p rfl = p\n"
        ),
        "k3",
    );
    assert_eq!(kind, "IndexEquationNotSolved", "{msg}");
    assert!(msg.contains("that would be axiom K"), "{msg}");
    // two equations on one parameter: the first solves it, the second is then between two stuck terms
    let (kind, msg) = refused(
        format!(
            "{pre}data Twice (a : ℕ) : ℕ → ℕ → Type 0 where\n  tw : Twice a a a\n\
                 abbrev r1 : (y u v : ℕ) → Twice y (double u) (double v) → ℕ\nr1 y u v tw = u\n"
        ),
        "r1",
    );
    assert_eq!(kind, "IndexEquationNotSolved", "{msg}");
    // a wrong program of the shape: the body is at the wrong type once `y` is `double u`
    let (kind, msg) = refused(
        format!(
            "{pre}data Vec' : ℕ → Type 0 where\n  vn : Vec' zero\n  vc : {{n : ℕ}} → ℕ → Vec' n → Vec' (suc n)\n\
                 abbrev w1 : {{y : ℕ}} → (u : ℕ) → Eq {{A = ℕ}} y (double u) → Vec' y → Vec' u\nw1 u rfl v = v\n"
        ),
        "w1",
    );
    assert_eq!(kind, "TypeMismatch", "{msg}");
    // a course-of-values memo bound above, at an argument whose type has `y` as a parameter, and the ways round that: all admitted
    let memo = |sig: &str, deep: bool| {
        format!(
            "{pre}data L (n : ℕ) : Type 0 where\n  ln : L n\n  lc : ℕ → L n → L n\n\
             abbrev p2b : (y : ℕ) → (l : L y) → (u : ℕ) → {sig} → ℕ\np2b y ln u rfl = u\n{}",
            if deep {
                "p2b y (lc a ln) u rfl = u\np2b y (lc a (lc b l)) u rfl = suc (p2b y l u rfl)\n"
            } else {
                "p2b y (lc a l) u rfl = suc (p2b y l u rfl)\n"
            }
        )
    };
    nf(&memo("Eq {A = ℕ} y (double u)", true), "p2b");
    // an earlier match of the clause set a variable equal to one typed over `y`: the value, with the
    // vector used in the body so that its type matters
    let vv = format!(
        "{pre}data Vec' : ℕ → Type 0 where\n  vn : Vec' zero\n  vc : {{n : ℕ}} → ℕ → Vec' n → Vec' (suc n)\n\
         abbrev len : {{n : ℕ}} → Vec' n → ℕ\nlen vn = zero\nlen (vc a v) = suc (len v)\n\
         abbrev vv5 : (y u : ℕ) → (v w : Vec' y) → Eq {{A = Vec' y}} v w → Eq {{A = ℕ}} y (double u) → ℕ\nvv5 y u v w rfl rfl = u\n\
         abbrev vv5v : Eq {{A = ℕ}} (vv5 (double (suc zero)) (suc zero) (vc zero (vc zero vn)) (vc zero (vc zero vn)) rfl rfl) \
         (suc zero)\nvv5v = rfl\n\
         abbrev vv6 : (y u : ℕ) → (v w : Vec' y) → Eq {{A = Vec' y}} v w → Eq {{A = ℕ}} y (double u) → Vec' (double u)\n\
         vv6 y u v w rfl rfl = w\n\
         abbrev vv6v : Eq {{A = ℕ}} (len (vv6 (double (suc zero)) (suc zero) (vc zero (vc zero vn)) (vc zero (vc zero vn)) rfl rfl)) \
         (suc (suc zero))\nvv6v = rfl\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&vv, antt_terms::StackBudget::UNLIMITED);
        for name in ["vv5v", "vv6v"] {
            assert!(c.decls.iter().any(|d| d.name == name), "{name} is missing");
        }
        for d in &c.decls {
            assert_eq!(
                d.status,
                crate::session::Status::Admitted,
                "{}: {:?}",
                d.name,
                d.errors
            );
        }
    });
    // a recursive call beneath a match on a higher inductive type whose parameter is `y`:
    // a closed value, the recursive clause for an OPEN tree and the path clause along its whole path, each by
    // `rfl`; and a path case that does not meet the point case at its ends is still the user's own error
    let tr = format!(
        "{pre}data Tr (n : ℕ) : Type 0 where\n  lf : Tr n\n  nd : Tr n → Tr n\n  \
         sq : (i : 𝕀) → Tr n [ i = 0 ↦ lf | i = 1 ↦ lf ]\n"
    );
    let hit = format!(
        "{tr}abbrev hr : (y : ℕ) → (t : Tr y) → (u : ℕ) → Eq {{A = ℕ}} y (double u) → ℕ\nhr y lf u rfl = u\n\
         hr y (nd t) u rfl = suc (hr y t u rfl)\nhr y (sq i) u rfl = u\n\
         abbrev hrv : Eq {{A = ℕ}} (hr (double (suc zero)) (nd (nd lf)) (suc zero) rfl) (suc (suc (suc zero)))\nhrv = rfl\n\
         abbrev hropen : (t : Tr (double (suc zero))) → Eq {{A = ℕ}} (hr (double (suc zero)) (nd t) (suc zero) rfl) \
         (suc (hr (double (suc zero)) t (suc zero) rfl))\nhropen t = rfl\n\
         abbrev hrsq : (i : 𝕀) → Eq {{A = ℕ}} (hr (double (suc zero)) (sq i) (suc zero) rfl) (suc zero)\nhrsq i = rfl\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&hit, antt_terms::StackBudget::UNLIMITED);
        // (The equality is matched AFTER a path constructor's dimension: it would solve `y`, which stands before that dimension
        // or it is a match after a dimension one of whose faces is a recursive field. What rests on these is skipped.)
        let refused = [("hr", "IndexEquationNotSolved")];
        for d in &c.decls {
            if let Some((_, kind)) = refused.iter().find(|(n, _)| *n == d.name) {
                assert_eq!(d.errors[0].kind.name(), *kind, "{}", d.name);
            } else if d.status != crate::session::Status::Skipped {
                assert_eq!(
                    d.status,
                    crate::session::Status::Admitted,
                    "{}: {:?}",
                    d.name,
                    d.errors
                );
            }
        }
    });
    // four more shapes: the equality matched ONLY in the path clause (`h4`); a path constructor with a RECURSIVE
    // field typed over `y` (`hrr`); an argument typed over `y` and the matched argument (`hp9`, and `hd` with a
    // result typed over both); and a second higher inductive argument (`g`). `hp9`, `hd` and `g` are refused (below).
    // Of `h4` and `hrr`: values, and every recursive and path clause for OPEN arguments, by `rfl`
    let more = format!(
        "{tr}data Vec' : ℕ → Type 0 where\n  vn : Vec' zero\n  vc : {{n : ℕ}} → ℕ → Vec' n → Vec' (suc n)\n\
         data Sq (n : ℕ) : Type 0 where\n  pt : Sq n\n  sl : (i : 𝕀) → Sq n [ i = 0 ↦ pt | i = 1 ↦ pt ]\n\
         abbrev h4 : (y u : ℕ) → (e : Eq {{A = ℕ}} y (double u)) → (s : Sq y) → ℕ\nh4 y u e pt = u\nh4 y u rfl (sl i) = u\n\
         abbrev h4p : (i : 𝕀) → Eq {{A = ℕ}} (h4 (double (suc zero)) (suc zero) rfl (sl i)) (suc zero)\nh4p i = rfl\n\
         abbrev h4l1 : (y u : ℕ) → (e : Eq {{A = ℕ}} y (double u)) → Eq {{A = ℕ}} (h4 y u e pt) u\nh4l1 y u e = rfl\n\
         abbrev h4l2 : (u : ℕ) → (i : 𝕀) → Eq {{A = ℕ}} (h4 (double u) u rfl (sl i)) u\nh4l2 u i = rfl\n\
         data Tq (n : ℕ) : Type 0 where\n  lq : Tq n\n  nq : Tq n → Tq n\n  \
         sqq : (t : Tq n) → (i : 𝕀) → Tq n [ i = 0 ↦ nq t | i = 1 ↦ t ]\n\
         abbrev hrr : (y : ℕ) → (t : Tq y) → (u : ℕ) → Eq {{A = ℕ}} y (double u) → ℕ\nhrr y lq u rfl = u\n\
         hrr y (nq t) u rfl = hrr y t u rfl\nhrr y (sqq t i) u rfl = hrr y t u rfl\n\
         abbrev hrrp : (i : 𝕀) → Eq {{A = ℕ}} (hrr (double (suc zero)) (sqq (nq lq) i) (suc zero) rfl) (suc zero)\nhrrp i = rfl\n\
         abbrev hrrl1 : (u : ℕ) → (t : Tq (double u)) → Eq {{A = ℕ}} (hrr (double u) (nq t) u rfl) (hrr (double u) t u rfl)\n\
         hrrl1 u t = rfl\n\
         abbrev hrrl2 : (u : ℕ) → (t : Tq (double u)) → (i : 𝕀) → \
         Eq {{A = ℕ}} (hrr (double u) (sqq t i) u rfl) (hrr (double u) t u rfl)\nhrrl2 u t i = rfl\n\
         abbrev W : (n : ℕ) → Tr n → Type 0\nW n t = Vec' n\n\
         abbrev hp9 : (y : ℕ) → (t : Tr y) → (p : W y t) → (u : ℕ) → Eq {{A = ℕ}} y (double u) → Vec' (double u)\n\
         hp9 y lf p u rfl = p\nhp9 y (nd t) p u rfl = hp9 y t p u rfl\nhp9 y (sq i) p u rfl = p\n\
         abbrev hp9l1 : (u : ℕ) → (t : Tr (double u)) → (p : Vec' (double u)) → \
         Eq {{A = Vec' (double u)}} (hp9 (double u) (nd t) p u rfl) (hp9 (double u) t p u rfl)\nhp9l1 u t p = rfl\n\
         abbrev hp9l2 : (u : ℕ) → (i : 𝕀) → (p : Vec' (double u)) → Eq {{A = Vec' (double u)}} (hp9 (double u) (sq i) p u rfl) p\n\
         hp9l2 u i p = rfl\n\
         abbrev g : (y : ℕ) → (s : Sq y) → (t : Tr y) → (u : ℕ) → Eq {{A = ℕ}} y (double u) → ℕ\n\
         g y pt lf u rfl = u\ng y pt (nd t) u rfl = suc (g y pt t u rfl)\ng y pt (sq j) u rfl = u\n\
         g y (sl i) lf u rfl = u\ng y (sl i) (nd t) u rfl = suc (g y (sl i) t u rfl)\ng y (sl i) (sq j) u rfl = u\n\
         abbrev gv : (i j : 𝕀) → Eq {{A = ℕ}} (g (double (suc zero)) (sl i) (nd (nd (sq j))) (suc zero) rfl) (suc (suc (suc zero)))\n\
         gv i j = rfl\n\
         abbrev gl1 : (u : ℕ) → (i : 𝕀) → (t : Tr (double u)) → \
         Eq {{A = ℕ}} (g (double u) (sl i) (nd t) u rfl) (suc (g (double u) (sl i) t u rfl))\ngl1 u i t = rfl\n\
         abbrev gl2 : (u : ℕ) → (i j : 𝕀) → Eq {{A = ℕ}} (g (double u) (sl i) (sq j) u rfl) u\ngl2 u i j = rfl\n\
         data Fam (n : ℕ) (t : Tr n) : Type 0 where\n  fm : Fam n t\n\
         abbrev hd : (y : ℕ) → (t : Tr y) → (v : Fam y t) → (u : ℕ) → Eq {{A = ℕ}} y (double u) → Fam y t\n\
         hd y lf v u rfl = v\nhd y (nd t) v u rfl = v\nhd y (sq i) v u rfl = v\n\
         abbrev hdo : (u : ℕ) → (i : 𝕀) → (v : Fam (double u) (sq i)) → \
         Eq {{A = Fam (double u) (sq i)}} (hd (double u) (sq i) v u rfl) v\nhdo u i v = rfl\n\
         abbrev hdn : (u : ℕ) → (t : Tr (double u)) → (v : Fam (double u) (nd t)) → \
         Eq {{A = Fam (double u) (nd t)}} (hd (double u) (nd t) v u rfl) v\nhdn u t v = rfl\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&more, antt_terms::StackBudget::UNLIMITED);
        // (The equality is matched AFTER a path constructor's dimension: it would solve `y`, which stands before that dimension
        // — what rests on these is skipped.)
        let refused = [
            ("hp9", "IndexEquationNotSolved"),
            ("g", "IndexEquationNotSolved"),
            ("hd", "IndexEquationNotSolved"),
        ];
        for d in &c.decls {
            if let Some((_, kind)) = refused.iter().find(|(n, _)| *n == d.name) {
                assert_eq!(d.errors[0].kind.name(), *kind, "{}", d.name);
            } else if d.status != crate::session::Status::Skipped {
                assert_eq!(
                    d.status,
                    crate::session::Status::Admitted,
                    "{}: {:?}",
                    d.name,
                    d.errors
                );
            }
        }
    });
    let (kind, msg) = refused(
        format!(
            "{tr}data Sq (n : ℕ) : Type 0 where\n  pt : Sq n\n  sl : (i : 𝕀) → Sq n [ i = 0 ↦ pt | i = 1 ↦ pt ]\n\
             abbrev h4w : (y u : ℕ) → (e : Eq {{A = ℕ}} y (double u)) → (s : Sq y) → ℕ\nh4w y u e pt = u\n\
             h4w y u rfl (sl i) = suc u\n"
        ),
        "h4w",
    );
    assert_eq!(kind, "BoundaryMismatch", "{msg}");
    let (kind, msg) = refused(
        format!(
            "{tr}abbrev hrw : (y : ℕ) → (t : Tr y) → (u : ℕ) → Eq {{A = ℕ}} y (double u) → ℕ\nhrw y lf u rfl = u\n\
             hrw y (nd t) u rfl = hrw y t u rfl\nhrw y (sq i) u rfl = suc u\n"
        ),
        "hrw",
    );
    // (of `hr`'s shape: refused before its faces are looked at)
    assert_eq!(kind, "IndexEquationNotSolved", "{msg}");
    for src in [
        memo("Eq {A = ℕ} (double u) y", true),
        memo("Eq {A = ℕ} y (double u)", false),
    ] {
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == "p2b").expect("p2b");
            assert_eq!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
        });
    }
}

/// Beneath a match with index equations a goal lists the function's later arguments in the same order
/// under every spelling of an argument's type: `t : K n` with `K n = ℕ` stays before `a`, as `t : ℕ`
/// does, also where `n` is solved as `suc y` over a later `y`. Where `t : T n` really depends on `n`
/// it moves behind `a`. A recursive call is written in the signature's order throughout.
#[test]
fn a_goal_lists_later_arguments_in_one_order_under_every_spelling_of_a_type() {
    const FIN: &str = "data Fin : ℕ → Type 0 where\n  fz : {n : ℕ} → Fin (suc n)\n  fs : {n : ℕ} → Fin n → Fin (suc n)\n";
    const EQ: &str = "data Eq : ℕ → ℕ → Type 0 where\n  rfl : (k : ℕ) → Eq k k\n";
    // the hole's context as text, and a closed value
    fn hole_and_value(src: &str, holed: &str, value: &str) -> (String, String) {
        let (src, holed, value) = (src.to_string(), holed.to_string(), value.to_string());
        antt_terms::with_large_stack(move |_| {
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == holed).expect("declared");
            assert!(d.errors.is_empty(), "{holed}: {:?}", d.errors);
            (
                d.goals[0].context_text(),
                c.normal_form(&value)
                    .unwrap_or_else(|e| panic!("{value}: {e}")),
            )
        })
    }
    let before = |ctx: &str, first: &str, second: &str| {
        let (a, b) = (ctx.find(first), ctx.find(second));
        assert!(
            a.is_some() && b.is_some() && a < b,
            "`{first}` before `{second}` in:\n{ctx}"
        );
    };
    // sn5 1 (fs fz) 1 0 1 by the clauses: the third clause at m = 0 is sn5 n (fs i) 0 t a = a = 1
    for kn in ["K n", "ℕ"] {
        let src = format!(
            "{NAT}{FIN}abbrev K : ℕ → Type 0\nK n = ℕ\n\
             abbrev sn5 : (n : ℕ) → Fin (suc n) → ℕ → {kn} → ℕ → ℕ\nsn5 n fz m t a = a\n\
             sn5 n (fs i) zero t a = a\nsn5 n (fs i) (suc m) t a = sn5 n (fs i) m t a\n\
             abbrev v : ℕ\nv = sn5 (suc zero) (fs fz) (suc zero) zero (suc zero)\n\
             abbrev sn6 : (n : ℕ) → Fin (suc n) → ℕ → {kn} → ℕ → ℕ\nsn6 n fz m t a = a\n\
             sn6 n (fs i) zero t a = a\nsn6 n (fs i) (suc m) t a = {{! !}}\n"
        );
        let (ctx, v) = hole_and_value(&src, "sn6", "v");
        before(&ctx, "\nt : ", "\na : ");
        assert_eq!(v, "suc zero", "with `{kn}` written");
    }
    // the match solves n as suc y, over the LATER argument y, which is left where it stands; what is bound again, x among it, comes after it, under
    // either spelling: g2 1 2 0 (rfl 1) 1 = g2 1 2 0 (rfl 1) 0 = x = 2
    for kn in ["K n", "ℕ"] {
        let corner = format!(
            "{NAT}{EQ}abbrev K : ℕ → Type 0\nK n = ℕ\n\
             abbrev g : (n : ℕ) → {kn} → (y : ℕ) → Eq (suc y) n → ℕ → ℕ\ng n x y (rfl _) zero = x\n\
             g n x y (rfl _) (suc m) = {{! !}}\n\
             abbrev g2 : (n : ℕ) → {kn} → (y : ℕ) → Eq (suc y) n → ℕ → ℕ\ng2 n x y (rfl _) zero = x\n\
             g2 n x y (rfl _) (suc m) = g2 n x y (rfl _) m\n\
             abbrev v : ℕ\nv = g2 (suc zero) (suc (suc zero)) zero (rfl (suc zero)) (suc zero)\n"
        );
        let (ctx, v) = hole_and_value(&corner, "g", "v");
        before(&ctx, "y : ", "\nx : ");
        assert_eq!(v, "suc (suc zero)", "with `{kn}` written");
    }
    // a GENUINE dependency: the match solves n as zero; t : T n is listed at T 0, in the signature's order, before a : T zero;
    // q3 0 (rfl 0) 1 (mk 0 1) (mk 0 2) = val a = 2
    let genuine = format!(
        "{NAT}{EQ}data T : ℕ → Type 0 where\n  mk : (k : ℕ) → ℕ → T k\n\
         abbrev val : (k : ℕ) → T k → ℕ\nval k (mk _ x) = x\n\
         abbrev q : (n : ℕ) → Eq zero n → ℕ → T n → T zero → ℕ\nq n (rfl _) zero t a = val zero a\n\
         q n (rfl _) (suc m) t a = {{! !}}\n\
         abbrev q3 : (n : ℕ) → Eq zero n → ℕ → T n → T zero → ℕ\nq3 n (rfl _) zero t a = val zero a\n\
         q3 n (rfl _) (suc m) t a = q3 n (rfl _) m t a\n\
         abbrev v3 : ℕ\nv3 = q3 zero (rfl zero) (suc zero) (mk zero (suc zero)) (mk zero (suc (suc zero)))\n"
    );
    let (ctx, v) = hole_and_value(&genuine, "q", "v3");
    before(&ctx, "\nt : ", "\na : ");
    assert_eq!(v, "suc (suc zero)");
}

/// Beneath a match on a higher inductive type a solution step decides by occurrence what it moves,
/// in every case, so that point and path clauses order a hypothesis's parameters alike. Here
/// `t : E3 c` is `ℕ` at both constructors but spells `n`, so it moves behind `a` in both, and a call's
/// arguments are placed accordingly: `… m t a` is in place (`gR`; `nP`, with `ℕ` written), `… m a t`
/// swapped (`gP`), a mixed pair does not meet at the face (`gQ`, `gS`).
#[test]
fn beneath_a_higher_inductive_match_the_point_and_path_cases_place_a_calls_arguments_alike() {
    let prelude = format!(
        "{NAT}infixl 6 ◌+◌\nabbrev ◌+◌ : ℕ → ℕ → ℕ\nzero + n = n\nsuc m + n = suc (m + n)\n\
         data Fin : ℕ → Type 0 where\n  fz : {{n : ℕ}} → Fin (suc n)\n  fs : {{n : ℕ}} → Fin n → Fin (suc n)\n\
         data C : Type 0 where\n  pt : (n : ℕ) → Fin (suc n) → C\n  \
         ln : (n : ℕ) (x : Fin (suc n)) (i : 𝕀) → C [ i = 0 ↦ pt n x | i = 1 ↦ pt n x ]\n\
         abbrev E3 : C → Type 0\nE3 (pt n x) = ℕ\nE3 (ln n x i) = ℕ\n\
         abbrev d : ℕ → ℕ\nd x = x + x\n"
    );
    // the function `f` over the argument type `ty`, the last two arguments of its point clause's call and of its
    // path clause's, and two closed uses: at the point and along the path, both at m = 1, t = 1, a = 0
    let family = |f: &str, ty: &str, point: &str, path: &str| {
        format!(
            "{prelude}abbrev {f} : (c : C) → ℕ → {ty} → ℕ → ℕ\n{f} (pt n fz) m t a = a\n\
             {f} (pt n (fs y)) zero t a = d t + a\n{f} (pt n (fs y)) (suc m) t a = {f} (pt n (fs y)) m {point}\n\
             {f} (ln n fz i) m t a = a\n{f} (ln n (fs y) i) zero t a = d t + a\n\
             {f} (ln n (fs y) i) (suc m) t a = {f} (ln n (fs y) i) m {path}\n\
             abbrev vp : ℕ\nvp = {f} (pt (suc zero) (fs fz)) (suc zero) (suc zero) zero\n\
             abbrev vl : (i : 𝕀) → ℕ\nvl i = {f} (ln (suc zero) (fs fz) i) (suc zero) (suc zero) zero\n"
        )
    };
    // in place: f … 0 1 0 = d 1 + 0 = 2 ; exchanged: f … 0 0 1 = d 0 + 1 = 1
    for (f, ty, body, want) in [
        ("gR", "E3 c", "t a", "suc (suc zero)"),
        ("gP", "E3 c", "a t", "suc zero"),
        ("nP", "ℕ", "t a", "suc (suc zero)"),
    ] {
        let src = family(f, ty, body, body);
        assert_eq!(nf(&src, "vp"), want, "{f}");
        assert_eq!(nf(&src, "vl"), format!("λ (i : 𝕀). {want}"), "{f}");
    }
    for (f, point, path) in [("gQ", "t a", "a t"), ("gS", "a t", "t a")] {
        let (kind, msg) = first_error(&family(f, "E3 c", point, path), f);
        assert_eq!(kind, "BoundaryMismatch", "{f}: {msg}");
    }
}

/// An entry whose type only SPELLS the solved variable is left in place only where the solved variable's own
/// type mentions nothing that stays live. Here the match on `mk v` solves `w : Vec ℕ l`, `l` is a parameter of the
/// matched family and stays, and `t : KK2 {l} w` spells both: left over `w`'s old binder, `t` would be taken along
/// by the next split (which re-binds `l`) and re-read as `KK2 {l'} w` with `w` still at `Vec ℕ l`, an ill-typed term.
/// So `t` moves, as it always did, and the function is admitted with the value its clauses give, under both spellings.
#[test]
fn an_entry_spelling_a_solved_variable_whose_type_stays_live_still_moves() {
    let program = |ty: &str| {
        format!(
            "{NAT}data Vec (A : Type 0) : ℕ → Type 0 where\n  nil : Vec A zero\n  \
             cons : {{n : ℕ}} → A → Vec A n → Vec A (suc n)\n\
             data Box (l : ℕ) : Type 0 where\n  box : Vec ℕ l → Box l\n\
             data T (l : ℕ) : Box l → Type 0 where\n  mk : (v : Vec ℕ l) → T l (box v)\n\
             abbrev KK2 : {{n : ℕ}} → Vec ℕ n → Type 0\nKK2 v = ℕ\n\
             abbrev g : (l : ℕ) → (w : Vec ℕ l) → T l (box w) → {ty} → ℕ → ℕ\n\
             g l w (mk v) t zero = t\ng l w (mk v) t (suc a) = a\n\
             abbrev v0 : ℕ\nv0 = g (suc zero) (cons zero nil) (mk (cons zero nil)) (suc (suc (suc (suc zero)))) zero\n\
             abbrev v1 : ℕ\nv1 = g (suc zero) (cons zero nil) (mk (cons zero nil)) zero (suc (suc zero))\n"
        )
    };
    for ty in ["ℕ", "KK2 w"] {
        let src = program(ty);
        assert_eq!(nf(&src, "v0"), "suc (suc (suc (suc zero)))", "{ty}");
        assert_eq!(nf(&src, "v1"), "suc zero", "{ty}");
    }
    // the same where the entry left in place would be a constructor's FIELD (`k : KK2 v`, the field `v` solved), and
    // in an ordinary shape (`s : KF i` with `i : Fin n` solved by `isv j : IsVar n (var j)`, `n` a parameter)
    let field = |ty: &str| {
        format!(
            "{NAT}data Vec (A : Type 0) : ℕ → Type 0 where\n  nil : Vec A zero\n  \
             cons : {{n : ℕ}} → A → Vec A n → Vec A (suc n)\n\
             data Box (l : ℕ) : Type 0 where\n  box : Vec ℕ l → Box l\n\
             abbrev KK2 : {{n : ℕ}} → Vec ℕ n → Type 0\nKK2 v = ℕ\n\
             data T2 (l : ℕ) (w : Vec ℕ l) : Box l → Type 0 where\n  mk2 : (v : Vec ℕ l) → {ty} → T2 l w (box v)\n\
             abbrev g : (l : ℕ) → (w : Vec ℕ l) → T2 l w (box w) → ℕ → ℕ\n\
             g l w (mk2 v k) zero = k\ng l w (mk2 v k) (suc a) = a\n\
             abbrev v0 : ℕ\nv0 = g (suc zero) (cons zero nil) (mk2 (cons zero nil) (suc (suc (suc zero)))) zero\n"
        )
    };
    let ordinary = |ty: &str| {
        format!(
            "{NAT}data Fin : ℕ → Type 0 where\n  fz : {{n : ℕ}} → Fin (suc n)\n  fs : {{n : ℕ}} → Fin n → Fin (suc n)\n\
             data Tm (n : ℕ) : Type 0 where\n  var : Fin n → Tm n\n  app : Tm n → Tm n → Tm n\n\
             data IsVar (n : ℕ) : Tm n → Type 0 where\n  isv : (j : Fin n) → IsVar n (var j)\n\
             abbrev KF : {{n : ℕ}} → Fin n → Type 0\nKF i = ℕ\n\
             abbrev f : (n : ℕ) → (i : Fin n) → IsVar n (var i) → {ty} → ℕ → ℕ\n\
             f n i (isv j) s zero = s\nf n i (isv j) s (suc m) = suc (f n i (isv j) s m)\n\
             abbrev v0 : ℕ\nv0 = f (suc zero) fz (isv fz) (suc (suc zero)) (suc (suc (suc zero)))\n"
        )
    };
    for ty in ["ℕ", "KK2 v"] {
        assert_eq!(nf(&field(ty), "v0"), "suc (suc (suc zero))", "{ty}");
    }
    for ty in ["ℕ", "KF i"] {
        // f 1 fz (isv fz) 2 3 = suc (suc (suc 2)) = 5
        assert_eq!(
            nf(&ordinary(ty), "v0"),
            "suc (suc (suc (suc (suc zero))))",
            "{ty}"
        );
    }
}

/// A match that solves an index equation for a variable standing in the matched type's PARAMETERS refuses an entry it
/// cannot move whose type depends on that variable, when the goal or a moved entry names it (a course-of-values memo's
/// entries). An argument whose type only SPELLS the variable (`t : K y` with `K y = ℕ`) is left in place by the solution
/// step, as `t : ℕ` is, and is no such entry: the function is admitted under both spellings, where the goal names the
/// argument (`pg2`) and where a moved argument's type does (`pg3`), and computes the same. So is `pz`, where the solution
/// itself mentions the argument (`Eq y (double t)`): read by occurrence the step moved `t` and the equation's type was
/// restated over a `t` it no longer named, a TypeMismatch on a right program.
#[test]
fn a_solution_for_a_parameter_does_not_refuse_an_argument_whose_type_only_spells_it() {
    let src = |ty: &str| {
        format!(
            "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\ndata Eq {{A : Type 0}} (x : A) : (x' : A) → Type 0 where\n  rfl : Eq {{A = A}} x x\nabbrev double : ℕ → ℕ\ndouble zero = zero\ndouble (suc n) = suc (suc (double n))\nabbrev K : ℕ → Type 0\nK n = ℕ\ndata Vec' : ℕ → Type 0 where\n  vn : Vec' zero\n  vc : {{n : ℕ}} → ℕ → Vec' n → Vec' (suc n)\nabbrev P : ℕ → ℕ → Type 0\nP y t = Vec' y\nabbrev pg2 : (y : ℕ) → (t : {ty}) → (u : ℕ) → Eq {{A = ℕ}} y (double u) → Eq {{A = ℕ}} t t\npg2 y t u rfl = rfl\nabbrev pg3 : (y : ℕ) → (t : {ty}) → P y t → (u : ℕ) → Eq {{A = ℕ}} y (double u) → ℕ\npg3 y t v u rfl = u\nabbrev v3 : ℕ\nv3 = pg3 (suc (suc zero)) zero (vc zero (vc zero vn)) (suc zero) rfl\nabbrev pz : (y : ℕ) → (t : {ty}) → Eq {{A = ℕ}} y (double t) → ℕ\npz y t rfl = t\nabbrev vz : ℕ\nvz = pz (suc (suc zero)) (suc zero) rfl\n"
        )
    };
    for ty in ["K y", "ℕ"] {
        let text = src(ty);
        antt_terms::with_large_stack({
            let text = text.clone();
            move |_| {
                let c = check_file(&text, antt_terms::StackBudget::UNLIMITED);
                for name in ["pg2", "pg3", "pz"] {
                    let d = c.decls.iter().find(|d| d.name == name).expect(name);
                    assert_eq!(
                        d.status,
                        crate::session::Status::Admitted,
                        "{name} with t : {ty}: {:?}",
                        d.errors
                    );
                }
            }
        });
        // pg3 2 0 [0, 0] 1 rfl = 1 ; pz 2 1 rfl = 1
        assert_eq!(nf(&text, "v3"), "suc zero", "{ty}");
        assert_eq!(nf(&text, "vz"), "suc zero", "{ty}");
    }
}

/// Where a match moves the function's later arguments (a solved index moves `t : T n` behind `a : T zero`; `Box w` pins
/// `w`, which the hypothesis then takes before `a`), a recursive call is written in the function's own order and the
/// compiler places its arguments: `p2`, `dw` (the moved arguments' types differ), `q5` (an argument the clauses match
/// further), `q8` (three arguments), `io` (an implicit one unwritten) and `vo` (one a later match determines). Each has the
/// value the clauses give, and nothing is noted about a hypothesis. (`q3` of
/// [`a_goal_lists_later_arguments_in_one_order_under_every_spelling_of_a_type`] is the plain case.)
#[test]
fn a_call_is_written_in_the_functions_order_where_a_match_moves_the_later_arguments() {
    let one = "(mk zero (suc zero))";
    let two = "(mk zero (suc (suc zero)))";
    let src = format!(
        "{NAT}data Eq : ℕ → ℕ → Type 0 where\n  rfl : (k : ℕ) → Eq k k\n\
         data T : ℕ → Type 0 where\n  mk : (k : ℕ) → ℕ → T k\n\
         abbrev val : (k : ℕ) → T k → ℕ\nval k (mk _ x) = x\n\
         data Vc : ℕ → Type 0 where\n  vn : Vc zero\n  vc : (k : ℕ) → ℕ → Vc k → Vc (suc k)\n\
         data Box (i : ℕ) : Type 0 where\n  box : ℕ → Box i\n\
         abbrev p2 : (a : ℕ) → (w : ℕ) → Box w → ℕ → ℕ\np2 a w (box y) zero = a\n\
         p2 a w (box y) (suc n) = p2 a w (box y) n\n\
         abbrev dw : (n : ℕ) → Eq zero n → ℕ → Vc n → Bool → Bool\ndw n (rfl _) zero t a = a\n\
         dw n (rfl _) (suc m) t a = dw n (rfl n) m t a\n\
         abbrev q5 : (n : ℕ) → Eq zero n → ℕ → ℕ → T n → T zero → ℕ\nq5 n (rfl _) zero y t a = val zero a\n\
         q5 n (rfl _) (suc m) zero t a = q5 n (rfl n) m zero t a\n\
         q5 n (rfl _) (suc m) (suc k) t a = q5 n (rfl n) m (suc k) t a\n\
         abbrev q8 : (n : ℕ) → Eq zero n → ℕ → ℕ → T n → T zero → ℕ\nq8 n (rfl _) zero c t a = val zero a\n\
         q8 n (rfl _) (suc m) c t a = q8 n (rfl n) m c t a\n\
         data P1 : ℕ → Type 0 where\n  mkq : (u : ℕ) → ℕ → P1 u\n\
         abbrev io : {{u : ℕ}} → (n : ℕ) → Eq zero n → ℕ → T n → T zero → P1 u\nio {{u}} n (rfl _) zero t a = mkq u (val zero a)\n\
         io n (rfl _) (suc m) t a = io n (rfl n) m t a\n\
         abbrev vo : (n : ℕ) → Eq zero n → ℕ → (k : ℕ) → Vc k → T n → T zero → ℕ\nvo n (rfl _) zero k v t a = val zero a\n\
         vo n (rfl _) (suc m) k vn t a = vo n (rfl n) m k vn t a\n\
         vo n (rfl _) (suc m) k (vc j x xs) t a = vo n (rfl n) m k (vc j x xs) t a\n\
         abbrev vp2 : ℕ\nvp2 = p2 (suc zero) (suc (suc zero)) (box zero) (suc (suc zero))\n\
         abbrev vdw : Bool\nvdw = dw zero (rfl zero) (suc zero) vn true\n\
         abbrev vq5 : ℕ\nvq5 = q5 zero (rfl zero) (suc (suc zero)) (suc zero) {one} {two}\n\
         abbrev vq8 : ℕ\nvq8 = q8 zero (rfl zero) (suc zero) zero {one} {two}\n\
         abbrev vio : P1 (suc zero)\nvio = io {{u = suc zero}} zero (rfl zero) (suc zero) {one} {two}\n\
         abbrev vvo : ℕ\nvvo = vo zero (rfl zero) (suc zero) (suc zero) (vc zero zero vn) {one} {two}\n"
    );
    // each hands `a` on as `a`: p2's is 1 (`w` is 2), dw's `true`, the others' holds 2 (`t` holds 1)
    assert_eq!(nf(&src, "vp2"), "suc zero");
    assert_eq!(nf(&src, "vdw"), "true");
    assert_eq!(nf(&src, "vq5"), "suc (suc zero)");
    assert_eq!(nf(&src, "vq8"), "suc (suc zero)");
    assert_eq!(nf(&src, "vio"), "mkq (suc zero) (suc (suc zero))");
    assert_eq!(nf(&src, "vvo"), "suc (suc zero)");
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        for d in &c.decls {
            assert!(d.errors.is_empty(), "{}: {:?}", d.name, d.errors);
            assert!(
                !d.notes.iter().any(|(_, m)| m.contains("hypothesis")),
                "{}: {:?}",
                d.name,
                d.notes
            );
        }
    });
}

/// The same where the hypothesis takes the function's moved arguments less directly: a course-of-values memo's
/// component (`qm`, a call three constructors deep beside one two deep; `q9`, two deep beside one through the outer
/// hypothesis), an infinitary field's hypothesis after the field's own argument (`qi`), sibling fields that one call
/// keeps and another varies (`qs`), the first and the last at once, a memo's component at a match that re-bound
/// siblings (`qz`), and a match with index equations of its own (`qe`). The closed values are the ones the clauses
/// give. (Nothing here pins that `qm` and `q9` go through a memo: if a later change stops that, they pass through
/// the plain case.)
#[test]
fn a_call_through_a_memo_an_infinitary_field_or_beside_varied_siblings_is_placed_where_a_match_moves_the_later_arguments()
 {
    let five = "(mk zero (suc (suc (suc (suc (suc zero))))))";
    let seven = "(mk zero (suc (suc (suc (suc (suc (suc (suc zero))))))))";
    let src = format!(
        "{NAT}data Eq : ℕ → ℕ → Type 0 where\n  rfl : (k : ℕ) → Eq k k\n\
         data T : ℕ → Type 0 where\n  mk : (k : ℕ) → ℕ → T k\n\
         abbrev val : (k : ℕ) → T k → ℕ\nval k (mk _ x) = x\n\
         abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\n\
         data W : Type 0 where\n  lfw : W\n  sup : (ℕ → W) → W\n\
         data P : Type 0 where\n  mkp : ℕ → ℕ → P\n\
         abbrev qm : (n : ℕ) → Eq zero n → ℕ → T n → T zero → ℕ\nqm n (rfl _) zero t a = val zero a\n\
         qm n (rfl _) (suc zero) t a = val zero a\nqm n (rfl _) (suc (suc zero)) t a = val zero a\n\
         qm n (rfl _) (suc (suc (suc m))) t a = plus (qm n (rfl n) m t a) (qm n (rfl n) (suc m) t a)\n\
         abbrev q9 : (n : ℕ) → Eq zero n → ℕ → T n → T zero → ℕ\nq9 n (rfl _) zero t a = val zero a\n\
         q9 n (rfl _) (suc zero) t a = val zero a\n\
         q9 n (rfl _) (suc (suc m)) t a = plus (q9 n (rfl n) m t a) (q9 n (rfl n) (suc m) t a)\n\
         abbrev qi : (n : ℕ) → Eq zero n → W → T n → T zero → ℕ\nqi n (rfl _) lfw t a = val zero a\n\
         qi n (rfl _) (sup g) t a = qi n (rfl n) (g zero) t a\n\
         abbrev qs : (n : ℕ) → Eq zero n → P → ℕ → T n → T zero → ℕ\nqs n (rfl _) (mkp u v) zero t a = val zero a\n\
         qs n (rfl _) (mkp u v) (suc m) t a = plus (qs n (rfl n) (mkp u v) m t a) (qs n (rfl n) (mkp v u) m t a)\n\
         abbrev qz : (n : ℕ) → Eq zero n → P → ℕ → T n → T zero → ℕ\nqz n (rfl _) (mkp u v) zero t a = val zero a\n\
         qz n (rfl _) (mkp u v) (suc zero) t a = val zero a\n\
         qz n (rfl _) (mkp u v) (suc (suc m)) t a = plus (qz n (rfl n) (mkp u v) m t a) (qz n (rfl n) (mkp v u) m t a)\n\
         abbrev double : ℕ → ℕ\ndouble zero = zero\ndouble (suc n) = suc (suc (double n))\n\
         data B : (x : ℕ) → Type 0 where\n  lf : (m : ℕ) → B (double m)\n  \
         bin : {{n : ℕ}} → (x : B n) → (x' : B n) → B n\n\
         abbrev qe : (n : ℕ) → Eq zero n → (k : ℕ) → B k → T n → T zero → ℕ\nqe n (rfl _) k (lf m) t a = val zero a\n\
         qe n (rfl _) k (bin x y) t a = qe n (rfl n) k x t a\n\
         abbrev ve : ℕ\nve = qe zero (rfl zero) (suc (suc zero)) (bin (lf (suc zero)) (lf (suc zero))) {five} {seven}\n\
         abbrev vm : ℕ\nvm = qm zero (rfl zero) (suc (suc (suc zero))) {five} {seven}\n\
         abbrev vz : ℕ\nvz = qz zero (rfl zero) (mkp (suc zero) zero) (suc (suc zero)) {five} {seven}\n\
         abbrev v9 : ℕ\nv9 = q9 zero (rfl zero) (suc (suc zero)) {five} {seven}\n\
         abbrev vi : ℕ\nvi = qi zero (rfl zero) (sup (λ _. lfw)) {five} {seven}\n\
         abbrev vs : ℕ\nvs = qs zero (rfl zero) (mkp (suc zero) zero) (suc zero) {five} {seven}\n"
    );
    let num = |n: usize| {
        let mut s = String::from("zero");
        for k in 0..n {
            s = if k == 0 {
                format!("suc {s}")
            } else {
                format!("suc ({s})")
            };
        }
        s
    };
    // each call hands `a` on as `a`: 7, and twice 7 where there are two
    assert_eq!(nf(&src, "vm"), num(14));
    assert_eq!(nf(&src, "v9"), num(14));
    assert_eq!(nf(&src, "vi"), num(7));
    assert_eq!(nf(&src, "vs"), num(14));
    assert_eq!(nf(&src, "vz"), num(14));
    assert_eq!(nf(&src, "ve"), num(7));
}

/// A component that a tuple pattern took out of an argument is taken by the hypothesis as an argument is (matches §5.1).
/// `qu`'s hypothesis takes `u`, `a`, `t` where `qu` has `(t , u)` before `a`; the call writes the tuple in its place
/// and the closed value is the one the clauses give (7, the `a` handed on as `a`).
#[test]
fn a_call_hands_on_a_tuple_patterns_components_where_a_match_moves_one_of_them() {
    let src = format!(
        "{NAT}data Eq : ℕ → ℕ → Type 0 where\n  rfl : (k : ℕ) → Eq k k\n\
         data T : ℕ → Type 0 where\n  mk : (k : ℕ) → ℕ → T k\n\
         abbrev val : (k : ℕ) → T k → ℕ\nval k (mk _ x) = x\n\
         abbrev qu : (n : ℕ) → Eq zero n → ℕ → T n × ℕ → T zero → ℕ\nqu n (rfl _) zero (t , u) a = val zero a\n\
         qu n (rfl _) (suc m) (t , u) a = qu n (rfl n) m (t , u) a\n\
         abbrev vu : ℕ\nvu = qu zero (rfl zero) (suc zero) ((mk zero (suc (suc (suc (suc (suc zero)))))) , zero) \
         (mk zero (suc (suc (suc (suc (suc (suc (suc zero))))))))\n"
    );
    assert_eq!(
        nf(&src, "vu"),
        "suc (suc (suc (suc (suc (suc (suc zero))))))"
    );
}

/// A variable `y : A` is solved by what is declared after it, `d t`, and `t`'s own type spells `y`. What is left where it stands hangs on whether the equation's type can come to have an η
/// law at an instance of what is bound OUTSIDE the declaration (docs/elaborator/matches/ §1.4, Law 2). With `A` an argument of the function it cannot: admitted, and it computes; a sketch of it
/// stands. With `A` a module's parameter or an enclosing function's argument it can, and at a function type it has one: refused.
#[test]
fn a_variable_solved_by_what_is_declared_after_it_hangs_on_where_the_equations_type_is_bound() {
    let pre = format!(
        "{NAT}\ndata Eq {{A : Type 0}} (x : A) : (x' : A) → Type 0 where\n  rfl : Eq {{A = A}} x x\nabbrev KA : {{A : Type 0}} → A → Type 0\nKA y = ℕ\n"
    );
    let own =
        "abbrev pzA : {A : Type 0} (d : ℕ → A) (y : A) → (t : KA y) → Eq {A = A} y (d t) → ℕ\n";
    assert_eq!(
        nf(
            &format!(
                "{pre}{own}pzA d y t rfl = t\nabbrev v : ℕ\nv = pzA {{A = ℕ}} suc (suc zero) zero rfl\n"
            ),
            "v"
        ),
        "zero"
    );
    for body in ["?", "{! t !}"] {
        let src = format!("{pre}{own}pzA d y t rfl = {body}\n");
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "pzA").expect("pzA");
        assert_eq!(
            d.status,
            crate::session::Status::HasHoles,
            "= {body}: {:?}",
            d.errors
        );
    }
    for (name, text) in [
        (
            "pzM",
            "mod _ {A : Type 0} where\n  abbrev pzM : (d : ℕ → A) (y : A) → (t : KA y) → Eq {A = A} y (d t) → ℕ\n  pzM d y t rfl = t\n",
        ),
        (
            "outer",
            "abbrev outer : (A : Type 0) (d : ℕ → A) (y : A) → (t : KA y) → Eq {A = A} y (d t) → ℕ\nouter A d y t e = go d y t e\n  where\n    \
             go : (d : ℕ → A) (y : A) → (t : KA y) → Eq {A = A} y (d t) → ℕ\n    go d y t rfl = t\n",
        ),
        (
            "pzFun",
            "abbrev pzFun : (d : ℕ → (ℕ → ℕ)) (y : ℕ → ℕ) → (t : KA y) → Eq {A = ℕ → ℕ} y (d t) → ℕ\npzFun d y t rfl = t\n",
        ),
    ] {
        let (kind, msg) = first_error(&format!("{pre}{text}"), name);
        assert_eq!(kind, "IndexEquationNotSolved", "{name}: {msg}");
    }
}

/// The paragraph on antt's two readings of a case of a bare `elim` is said only of what lies in a case's BODY, under a clause with
/// an earlier argument or a `where` block. Elsewhere the two readings are one, and the refusal's own advice is all there is to do.
/// A probe whose contents do not fit, and whose value on the face is the numeral 2¹⁸, too large to show: that is no refusal of the
/// declaration, which has a hole at the default limit and at a tenth of it. And a limit met in the run that judges the probe is the
/// probe's affair (spec §4.7): it is told that it does not fit, and the declaration keeps its hole.
#[test]
fn a_probes_boundary_refusal_too_large_to_show_leaves_the_declaration_its_hole() {
    let src = r"data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev Path {ℓ} : (A : Type ℓ) → A → A → Type ℓ
Path A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]
abbrev add : ℕ → ℕ → ℕ
add zero m = m
add (suc n) m = suc (add n m)

abbrev m1 : Path ℕ zero zero
m1 = {! λ i. go (suc (suc (suc (suc (suc (suc (suc (suc (suc (suc (suc (suc (suc (suc (suc (suc (suc (suc (zero))))))))))))))))))) !}
  where
  go : ℕ → ℕ
  go zero = suc zero
  go (suc n) = add (go n) (go n)
";
    let checked = |limits: antt_terms::store::Limits| {
        let opts = crate::session::CheckOptions::under(limits);
        let c = crate::session::check_file_with(src, opts);
        let d = c.decls.into_iter().find(|d| d.name == "m1").expect("m1");
        let said: Vec<String> = d.errors.iter().map(|e| e.message.finding()).collect();
        // (no kind but the limit's is told at any limit)
        for e in &d.errors {
            assert_eq!(e.kind.name(), "ResourceLimit", "{}", e.message.finding());
        }
        (d.status, said.join("\n"))
    };
    let limits = antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED);
    let (status, said) = checked(limits);
    assert_eq!(status, crate::session::Status::HasHoles, "{said}");
    let (status, said) = checked(limits.with_max_steps(1_000_000));
    assert_eq!(status, crate::session::Status::HasHoles, "{said}");
    // A limit that leaves the hole is followed by no larger one that does not, and none is met while a message about the contents is
    // written: that happens in the probe's own run.
    let mut has_its_hole = false;
    for max_steps in (1_000..200_000).step_by(4_000) {
        let (status, said) = checked(limits.with_max_steps(max_steps));
        assert!(
            !has_its_hole || status == crate::session::Status::HasHoles,
            "at {max_steps}: {said}"
        );
        has_its_hole = status == crate::session::Status::HasHoles;
        assert!(!said.contains("error message"), "at {max_steps}: {said}");
    }
    assert!(has_its_hole);
}

/// The sentence that stands for a value too large to show names the grant as it is.
#[test]
fn the_words_for_a_value_that_is_not_shown_name_the_grant() {
    let grant = format!("more than {} steps", crate::elab::shows::SHOWN_STEPS);
    for words in [
        crate::elab::shows::NOT_SHOWN,
        crate::elab::shows::GOAL_NOT_SHOWN,
    ] {
        assert!(words.contains(&grant), "{grant}");
        // (a message puts them between backticks)
        assert!(!words.contains('`'), "{words}");
    }
}

/// A function `f a` whose body is `n` `let`s and then `body`. Each `let` holds the one before it twice, so the
/// last, `x{n-1}`, has 2ⁿ leaves to write out, and so has its type.
fn sharing_lets(n: u32, body: &str) -> String {
    format!(
        "pub data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev pub dup : {{A : Type 0}} → A → A × A\ndup x = (x , x)\n\n\
         pub data Tk {{Y : Type 0}} (y : Y) : Type 0 where\n  tk : Tk y\n\nabbrev pub «use» : {{Y : Type 0}} (y : Y) → Tk y → ℕ\n«use» y t = zero\n\n\
         abbrev pub f : ℕ → ℕ\nf a = {}{body}\n",
        lets_of(n, "a")
    )
}

/// `let x0 = dup first in let x1 = dup x0 in … `, `n` of them.
fn lets_of(n: u32, first: &str) -> String {
    (0..n)
        .map(|k| match k {
            0 => format!("let x0 = dup {first} in "),
            k => format!("let x{k} = dup x{} in ", k - 1),
        })
        .collect()
}

/// The one goal of `name` in `src`, checked at the default limits, and the steps of its elaboration; `name` has
/// holes and no error.
fn the_goal_of(src: String, name: &'static str) -> (crate::report::Goal, u64) {
    antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = (c.decls.into_iter().find(|d| d.name == name)).expect("the declaration");
        assert_eq!(d.status, crate::session::Status::HasHoles, "{:?}", d.errors);
        let [goal] = &d.goals[..] else {
            panic!("{} goals", d.goals.len())
        };
        (goal.clone(), d.steps.elaboration)
    })
}

/// Whether `note`, a line's, says that the line's type takes more than `steps` steps to write out, after the beginning of the type. (A line that was down to the last grant,
/// 256 steps, shows no beginning.)
fn begins_and_takes_more_than(note: Option<&str>, steps: u64) -> bool {
    let why = crate::elab::shows::line_not_shown(false, steps, None);
    let tail = why
        .strip_prefix("its type is not shown")
        .expect("its words");
    note.is_some_and(|note| match steps {
        256 => note.ends_with(&why),
        _ => {
            note.contains("its type begins `") && note.ends_with(&format!(" …[not reached]`{tail}"))
        }
    })
}

/// A hole beneath hypotheses too large to show is a hole and no refusal (row 4.4 of the known faults, as it
/// stood: "and so is a hole's goal"). Each such hypothesis says in its own line that its type is too large, the first nine after the beginning of it, and the rest of the goal is shown.
/// After the first of them a line is granted a sixteenth, and after eight of those a sixteenth of that,
/// so the showing costs little more than it did while the first such line ended the goal.
#[test]
fn a_hole_beneath_hypotheses_too_large_to_show_is_still_a_hole() {
    // the `let`s; how many lines lose the whole grant, a sixteenth of it, and a sixteenth of that
    for (lets, lost) in [(21, [1, 7, 0]), (30, [1, 8, 8]), (50, [1, 8, 28])] {
        let (goal, steps) = the_goal_of(sharing_lets(lets, "?"), "f");
        assert_eq!(goal.goal.as_ref().expect("its type").glued, "ℕ");
        let noted = |steps: u64| {
            (goal.context.iter())
                .filter(|e| e.ty.is_none() && begins_and_takes_more_than(e.note.as_deref(), steps))
                .count()
        };
        let typed = goal.context.iter().filter(|e| e.ty.is_some()).count();
        let said = [noted(65_536), noted(4_096), noted(256)];
        assert_eq!(said, lost, "{typed} typed, {steps} steps");
        assert_eq!(typed + said.iter().sum::<usize>(), lets as usize + 1);
        assert_eq!(goal.context[0].ty.as_ref().expect("a : ℕ").glued, "ℕ");
        assert!(steps < 1_000_000, "{steps} elaboration steps");
    }
    assert_eq!(
        crate::elab::shows::line_not_shown(false, crate::elab::shows::SHOWN_STEPS, None),
        "its type is not shown: writing it out takes more than 65536 steps"
    );
    assert_eq!(
        crate::elab::shows::line_not_shown(true, 4_096, None),
        "its value is not shown: writing it out takes more than 4096 steps, which is what a line gets once others have been too large"
    );
    // (the beginning is quoted up to the first part that was not reached, and for 400 bytes at the most, to the end of a word)
    assert_eq!(
        crate::elab::shows::line_not_shown(
            false,
            256,
            Some("F a (g …[not reached]) …[not reached]")
        ),
        "its type begins `F a (g …[not reached]`: writing it out takes more than 256 steps, which is what a line gets once others have been too large"
    );
    let long = crate::elab::shows::line_not_shown(
        false,
        crate::elab::shows::SHOWN_STEPS,
        Some(&"word ".repeat(200)),
    );
    assert!(
        long.starts_with("its type begins `word word ") && long.contains(" word …[not reached]`: "),
        "{long}"
    );
    assert!(long.len() < 500, "{}", long.len());
    // (the first of them, whole)
    let (goal, _) = the_goal_of(sharing_lets(21, "?"), "f");
    let x13 = goal.context.iter().find(|e| e.name == "x13").expect("x13");
    let note = x13.note.as_deref().expect("a note");
    assert!(
        note.starts_with(
            "its type begins `(((((((((((((ℕ × ℕ) × (ℕ × ℕ)) × ((ℕ × ℕ) × (ℕ × ℕ))) × "
        ),
        "{note}"
    );
}

/// A variable that a match has given a value whose normal form is too large to show has the value in its line as the text has it, folded. A variable that the text cannot name and whose
/// type is too large to show says so in its line.
#[test]
fn a_large_value_is_shown_folded_and_an_unnamed_variables_large_type_says_so_in_its_line() {
    let seventeen = format!("{}zero{}", "suc (".repeat(17), ")".repeat(17));
    let src = format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev add : ℕ → ℕ → ℕ\nadd zero m = m\nadd (suc n) m = suc (add n m)\n\n\
         abbrev go : ℕ → ℕ\ngo zero = suc zero\ngo (suc n) = add (go n) (go n)\n\n\
         data Eq {{A : Type 0}} (a : A) : A → Type 0 where\n  same : Eq a a\n\n\
         g : (t : ℕ) → Eq t (go ({seventeen})) → ℕ\ng t same = ?\n"
    );
    let (goal, _) = the_goal_of(src, "g");
    let t = goal.context.iter().find(|e| e.name == "t").expect("t");
    assert_eq!(t.ty.as_ref().expect("its type").glued, "ℕ");
    // (the value is the index as the signature writes it, which nothing has computed)
    assert_eq!(t.value.as_ref().expect("its value").glued, "go 17");
    assert_eq!(t.note, None);

    let big = (1..=16).fold("let T0 : Type 0 = ℕ × ℕ in ".to_string(), |s, k| {
        format!("{s}let T{k} : Type 0 = T{} × T{} in ", k - 1, k - 1)
    });
    let src = format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata E (x : {big}T16) : Type 0 where\n  e : E x\n\n\
         abbrev g : {{x : {big}T16}} → E x → ℕ\ng y = ?\n"
    );
    let (goal, _) = the_goal_of(src, "g");
    let x = goal.context.iter().find(|e| e.name == "x").expect("x");
    assert!(x.ty.is_none() && !x.in_scope);
    let note = x.note.as_deref().expect("a note");
    assert!(
        note.starts_with("not in scope; its type begins `"),
        "{note}"
    );
    assert!(
        begins_and_takes_more_than(Some(note), crate::elab::shows::SHOWN_STEPS),
        "{note}"
    );
}

/// One binder's type can be too large at one hole and small at the next: `x : P i` is huge where `i = 0` and `ℕ` where `i = 1`. Each goal reads its own lines: what one
/// goal found too large is not held against another's.
#[test]
fn a_type_too_large_under_one_face_is_shown_under_another() {
    let big = (1..=20).fold("let T0 : Type 0 = ℕ × ℕ in ".to_string(), |s, k| {
        format!("{s}let T{k} : Type 0 = T{} × T{} in ", k - 1, k - 1)
    });
    let src = format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\n\
         g : (P : (j : 𝕀) → Type 0 [ j = 0 ↦ {big}T20 | j = 1 ↦ ℕ ]) (i : 𝕀) (x : P i) → ℕ\n\
         g P i x = hcom 0 1 zero [ i = 0 ↦ j. ? | i = 1 ↦ j. ? ]\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = (c.decls.into_iter().find(|d| d.name == "g")).expect("the declaration");
        assert_eq!(d.goals.len(), 2, "{:?}", d.errors);
        let x = |k: usize| (d.goals[k].context.iter().find(|e| e.name == "x")).expect("x");
        // (`P`'s own type is too large at both holes)
        assert!(x(0).ty.is_none(), "{:?}", x(0));
        assert_eq!(x(1).ty.as_ref().expect("its type").glued, "ℕ");
    });
}

/// Many holes beneath one such context: once the declaration's goals have lost eight whole grants, a line is granted a sixteenth, and the small lines are shown all the
/// same. (Eight whole grants lost at each hole took a declaration with a hundred holes to the step limit, where it had been admitted with its holes.) The goal's type names
/// variables whose types are too large: what computes its normal form does not pay for those again.
#[test]
fn many_holes_beneath_one_large_context_do_not_cost_the_limit() {
    for hole in ["?", "«use» x23 ?"] {
        let holes: String = (0..40)
            .map(|k| format!("let h{k} : ℕ = {hole} in "))
            .collect();
        let src = sharing_lets(24, &format!("{holes}zero"));
        antt_terms::with_large_stack(move |_| {
            let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = (c.decls.into_iter().find(|d| d.name == "f")).expect("the declaration");
            assert_eq!(d.status, crate::session::Status::HasHoles, "{:?}", d.errors);
            assert_eq!(d.goals.len(), 40);
            let last = d.goals.last().expect("a goal");
            let noted = |steps: u64| {
                (last.context.iter())
                    .filter(|e| begins_and_takes_more_than(e.note.as_deref(), steps))
                    .count()
            };
            assert_eq!(noted(65_536), 0);
            assert!(noted(4_096) > 0);
            assert_eq!(last.context[0].ty.as_ref().expect("a : ℕ").glued, "ℕ");
            let h38 = last.context.iter().find(|e| e.name == "h38").expect("h38");
            assert_eq!(h38.ty.as_ref().expect("h38 : ℕ").glued, "ℕ");
            let steps = d.steps.elaboration;
            // (under 4.1 and 9.4 million)
            assert!(steps < 12_000_000, "{hole}: {steps} elaboration steps");
        });
    }
}

/// So is one whose own type names the last of 17 sharing `let`s. (Its
/// placeholder is a metavariable of that type. The `let`s' values can be written by their names, but `Tk`'s hidden argument holds the TYPE of
/// `x16`, which doubles too and has no name, so the type is written out whole. At 23 `let`s such a hole still meets the limit, and a
/// larger limit helps.)
#[test]
fn a_hole_whose_type_is_too_large_to_show_is_still_a_hole() {
    let (goal, _) = the_goal_of(sharing_lets(17, "«use» {Y = _ × _} (x16 , x16) ?"), "f");
    // (Its own type is read with its sharing kept)
    let shown = &goal.goal.as_ref().expect("its type").glued;
    assert!(
        shown.starts_with("let s : Type 0 = "),
        "{}",
        &shown[..80.min(shown.len())]
    );
    let x16 = goal.context.iter().find(|e| e.name == "x16").expect("x16");
    assert!(
        begins_and_takes_more_than(x16.note.as_deref(), crate::elab::shows::SHOWN_STEPS / 16),
        "{:?}",
        x16.note
    );
}

/// A goal's own type that is too large to write out is read with its sharing kept. But the parts of a record type get no `let` where the goal is that
/// type: here it doubles 22 times, through annotated `let`s in the signature, and is not shown.
#[test]
fn a_goal_whose_shared_form_is_too_large_as_a_tree_is_not_shown() {
    let lets = (1..=22).fold("let T0 : Type 0 = Tk zero in ".to_string(), |s, k| {
        format!("{s}let T{k} : Type 0 = T{} × T{} in ", k - 1, k - 1)
    });
    let src = format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata Tk (n : ℕ) : Type 0 where\n  tk : Tk n\n\nabbrev f : {lets}T22\nf = ?\n"
    );
    let (goal, _) = the_goal_of(src, "f");
    assert_eq!(
        goal.goal.as_ref().expect("a sentence").glued,
        crate::elab::shows::GOAL_NOT_SHOWN
    );
}

/// A constant `f` whose body is `let T0 : Type 0 = ℕ in`, then `n` more `let`s, each the pair of the one before with itself, and then `body`.
/// So `T{n}` has 2ⁿ leaves to write out.
fn doubling_types(n: u32, body: &str) -> String {
    let lets = (1..=n).fold("let T0 : Type 0 = ℕ in ".to_string(), |s, k| {
        format!("{s}let T{k} : Type 0 = T{} × T{} in ", k - 1, k - 1)
    });
    format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev at : (A : Type 0) → A → ℕ\nat A a = zero\n\n\
         abbrev under : (A : Type 0) → (A → A) → ℕ\nunder A g = zero\n\nabbrev over : (A : Type 0) → (ℕ → A) → ℕ\nover A g = zero\n\n\
         abbrev line : (A : Type 0) → ((i : 𝕀) → A) → ℕ\nline A g = zero\n\n\
         abbrev f : ℕ\nf = {lets}{body}\n"
    )
}

/// What each goal of `f` in `src` shows for its type, and the steps of `f`'s elaboration; `f` has holes and no error.
fn the_goals_shown(src: String) -> (Vec<String>, u64) {
    antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = (c.decls.into_iter().find(|d| d.name == "f")).expect("f");
        assert_eq!(d.status, crate::session::Status::HasHoles, "{:?}", d.errors);
        let shown = |g: &crate::report::Goal| g.goal.as_ref().expect("a type").glued.clone();
        (d.goals.iter().map(shown).collect(), d.steps.elaboration)
    })
}

/// A goal that is too large to show with the `let`s above it written out shows them by their names, as the context's lines do, and
/// the hole costs little more than the try at writing them out, beneath 40 `let`s that double (written out, 23 meet the step
/// limit). The computed form is still there, as far as it is printed.
#[test]
fn a_goal_too_large_to_write_out_names_the_lets_above_it() {
    let (goal, steps) = the_goal_of(doubling_types(40, "at T40 ?"), "f");
    assert_eq!(goal.goal.as_ref().expect("a type").glued, "T40");
    let last = goal.context.last().expect("the last let");
    let value = last.value.as_ref().expect("a let");
    assert_eq!((&*last.name, &*value.glued), ("T40", "T39 × T39"));
    let computed = goal.computed.as_deref().expect("a computed form");
    assert!(
        computed.starts_with("(((") && computed.contains("ℕ × ℕ"),
        "{computed}"
    );
    assert!(
        steps < crate::elab::shows::SHOWN_STEPS + 10_000,
        "{steps} steps"
    );
}

/// What such a goal shows can be written at the hole: pasted there as the type of a `let`, it is read as the type that is expected.
#[test]
fn what_a_goal_shows_of_the_lets_above_it_reads_back_at_the_hole() {
    let (goal, _) = the_goal_of(doubling_types(40, "at T40 ?"), "f");
    let shown = &goal.goal.as_ref().expect("a type").glued;
    let pasted = format!("at T40 (let h : {shown} = ? in h)");
    let (again, _) = the_goal_of(doubling_types(40, &pasted), "f");
    assert_eq!(&again.goal.as_ref().expect("a type").glued, shown);
}

/// So does the type of a hypothesis, which is also a binder of the placeholder's own type.
#[test]
fn a_hypothesis_too_large_to_write_out_names_the_lets_above_it() {
    let (goal, steps) = the_goal_of(doubling_types(40, "under T40 (λ q. ?)"), "f");
    assert_eq!(goal.goal.as_ref().expect("a type").glued, "T40");
    let q = goal.context.last().expect("the hypothesis");
    assert_eq!(
        (&*q.name, &*q.ty.as_ref().expect("a type").glued),
        ("q", "T40")
    );
    assert!(
        steps < crate::elab::shows::SHOWN_STEPS + 10_000,
        "{steps} steps"
    );
}

/// The goal still reads `T40` once the declaration has ended and its record is filled in: a blank in a `let` that the goal names, solved or
/// not when the hole was met, belongs to the `let` and not to the goal's text.
#[test]
fn a_goal_that_names_lets_is_not_printed_again_with_their_definitions() {
    let src = doubling_types(40, "at T40 ?")
        .replace("let T0 : Type 0 = ℕ in", "let T0 : Type 0 = same ℕ in")
        .replace(
            "abbrev f : ℕ\n",
            "abbrev same : {A : Type 1} → A → A\nsame a = a\n\nabbrev f : ℕ\n",
        );
    let (goal, _) = the_goal_of(src, "f");
    assert_eq!(goal.goal.as_ref().expect("a type").glued, "T40");
    assert!(goal.computed.is_some());
}

/// Equal closed data is one row of the store whatever its type's parameters, so `l zero : E ℕ ℕ`, the value of `a`, is one
/// with the `l zero : E ℕ (ℕ × ℕ)` of the goal. That one is not shown as `a`, which has another type.
#[test]
fn a_let_of_closed_data_is_not_named_where_equal_data_stands_at_another_type() {
    let body = "let a : E ℕ ℕ = l zero in at (W (E ℕ ℕ) a × (W (E ℕ (ℕ × ℕ)) (l zero) × T40)) ?";
    let src = doubling_types(40, body).replace(
        "abbrev f : ℕ\n",
        "data E (A B : Type 0) : Type 0 where\n  l : A → E A B\n\ndata W (A : Type 0) (a : A) : Type 0 where\n  w : W A a\n\nabbrev f : ℕ\n",
    );
    let (goal, _) = the_goal_of(src.clone(), "f");
    let shown = goal.goal.as_ref().expect("a type").glued.clone();
    assert!(
        shown.contains("W (E ℕ T1) (l 0)") && shown.contains("T40"),
        "{shown}"
    );
    let pasted = src.replace(") ?\n", &format!(") (let h : {shown} = ? in h)\n"));
    assert_ne!(pasted, src);
    the_goal_of(pasted, "f");
}

/// A `let` whose name a nearer binder hides cannot be written at the hole, so it is written out, with the names of the `let`s above it.
#[test]
fn a_let_that_a_nearer_binder_hides_is_not_shown_by_its_name() {
    let (goal, _) = the_goal_of(doubling_types(40, "over T40 (λ T40. ?)"), "f");
    assert_eq!(goal.goal.as_ref().expect("a type").glued, "T39 × T39");
}

/// A constructor over a closed record is one node at every type, so a `let` of another type does not name it.
#[test]
fn a_let_does_not_name_closed_data_of_another_type() {
    let types = "data Box (A : Type 0) (n : A) : Type 0 where\n  box : Box A n\n\ndata M (A : Type 0) : Type 0 where\n  just : A → M A\n\n\
                 record R : Type 0 where\n  a : ℕ\n\nrecord S : Type 0 where\n  a : ℕ\n\nabbrev f : ℕ";
    let datum = "(just (record { a = zero }))";
    let body = format!(
        "let y : M R = {datum} in let w : Box (M R) {datum} = box in let z : Box (M R) y = w in at (T40 × Box (M S) {datum}) ?"
    );
    let (goals, _) = the_goals_shown(doubling_types(40, &body).replace("abbrev f : ℕ", types));
    assert!(goals[0].contains("just"), "{goals:?}");
}

/// The `let`s are known where the hole stands under a dimension; where a `let`'s value had been computed before the mention was evaluated
/// (the pair is checked against `T40`, and its parts against what that computes to); where a `let` only stands for another; and where no
/// `let` has its type written.
#[test]
fn the_lets_above_a_hole_are_known_however_the_goal_came_by_them() {
    let few = |tries: u64| tries * crate::elab::shows::SHOWN_STEPS + 10_000;
    for (body, shown, tries) in [
        ("line T40 (λ i. ?)", &["T40"][..], 1),
        ("at T40 (? , ?)", &["T39", "T39"], 2),
        ("let U : Type 0 = T40 in at U ?", &["U"], 1),
    ] {
        let (goals, steps) = the_goals_shown(doubling_types(40, body));
        assert_eq!(goals, shown, "{body}");
        assert!(steps < few(tries), "{body}: {steps} steps");
    }
    let bare = doubling_types(40, "at T40 ?").replace(" : Type 0 =", " =");
    let (goals, steps) = the_goals_shown(bare);
    assert_eq!(goals, ["T40"]);
    assert!(steps < few(1), "{steps} steps");
}

/// A refusal's words show such a type by the `let`s' names too.
#[test]
fn a_refusal_names_the_lets_of_a_type_too_large_to_write_out() {
    let src = doubling_types(40, "at T40 zero");
    antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "f").expect("f");
        assert_eq!(d.status, crate::session::Status::Rejected);
        let said = d.errors.first().expect("an error").message.finding();
        assert!(said.contains("`T40`"), "{said}");
        assert!(!said.contains(crate::elab::shows::NOT_SHOWN), "{said}");
    });
}

/// A refusal of another kind, whose words name such a value, is told as what it is:
/// `x20` is no function, and the message quotes its type.
#[test]
fn a_refusal_of_any_kind_whose_words_are_too_large_is_told_as_what_it_is() {
    let src = sharing_lets(21, "x20 zero");
    antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "f").expect("f");
        assert_eq!(d.status, crate::session::Status::Rejected);
        let e = d.errors.first().expect("an error");
        assert_ne!(e.kind.name(), "ResourceLimit", "{}", e.message.finding());
        assert!(
            e.message.finding().contains(crate::elab::shows::NOT_SHOWN),
            "{}",
            e.message.finding()
        );
        assert!(
            d.steps.elaboration < 1_000_000,
            "{} elaboration steps",
            d.steps.elaboration
        );
    });
}

/// A comparison still waiting at the end of its declaration is listed with its two sides. `app8`'s `F` is
/// applied to `zero`, which is not a variable, so the unifier cannot solve `?F` from `?F zero ≟` the type
/// of `x16` (2¹⁷ leaves), and the comparison waits. That side is not shown; the other is.
#[test]
fn a_side_too_large_to_show_of_a_comparison_that_waited_is_not_shown() {
    let src = sharing_lets(17, "app8 x16 (λ n x. zero)").replace(
        "abbrev pub f : ℕ → ℕ\n",
        "abbrev app8 : {F : ℕ → Type 0} → F zero → ((n : ℕ) → F n → ℕ) → ℕ\napp8 x g = zero\n\nabbrev pub f : ℕ → ℕ\n",
    );
    antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "f").expect("f");
        assert_eq!(d.status, crate::session::Status::Unsolved, "{:?}", d.errors);
        let [o] = &d.obligations[..] else {
            panic!("{} obligations", d.obligations.len())
        };
        let [waits] = &o.constraints[..] else {
            panic!("{} comparisons", o.constraints.len())
        };
        let sides = [&*waits.lhs, &*waits.rhs];
        assert!(sides.contains(&crate::elab::shows::NOT_SHOWN), "{sides:?}");
        assert!(
            sides
                .iter()
                .any(|it| it.starts_with('?') && it.ends_with(" a 0")),
            "{sides:?}"
        );
    });
}

/// A refused tuple pattern quotes the type of what it matches. Here that type is `T16` under 17 `let`s (`T0 = ℕ × ℕ`, then each `Tk` the product of the one before with itself), and the pattern
/// has three components where the type has two. The type is not shown. The declaration took 922,688 steps, under the bound. The refused text pays one whole read of the type before
/// the arity is refused (a known fault, not mended). The RIGHT text, `h (p , q) = zero`, costs 2.65 M.
#[test]
fn a_type_too_large_to_show_in_a_refused_pattern_is_not_shown() {
    let lets: String = (1..17).fold("let T0 = ℕ × ℕ in ".into(), |s: String, k| {
        format!("{s}let T{k} = T{} × T{} in ", k - 1, k - 1)
    });
    let src = format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev h : ({lets}T16) → ℕ\nh (p , q , r) = zero\n"
    );
    antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "h").expect("h");
        assert_eq!(d.status, crate::session::Status::Rejected, "{:?}", d.errors);
        let said = d.errors.first().expect("an error").message.finding();
        let wanted = format!(
            "has 3 components, but `{}` has 2",
            crate::elab::shows::NOT_SHOWN
        );
        assert!(said.contains(&wanted), "{said}");
        assert!(
            d.steps.elaboration < 1_200_000,
            "{} elaboration steps",
            d.steps.elaboration
        );
    });
}

/// A path constructor's case matched at a fixed index, its body `lets` and then the probe `{! contents !}`
/// (`report/CaseFaceAwaitingIndexProofs`, `pr1` and `pr2`): in the run that judges the probe the whole case is compared with its faces.
fn a_probe_at_a_fixed_index(lets: &str, contents: &str) -> String {
    format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\ndata Bool : Type 0 where\n  true false : Bool\n\
         data D : Bool → Type 0 where\n  dt : D true\n  df : ℕ → D false\n  \
         dl : (n : ℕ) (i : 𝕀) → D false [ i = 0 ↦ df n | i = 1 ↦ df n ]\n\
         abbrev dup : {{A : Type 0}} → A → A × A\ndup x = (x , x)\n\n\
         abbrev pr : D false → ℕ\npr (df n) = suc n\npr (dl n i) = {lets}{{! {contents} !}}\n"
    )
}

/// What antt says of a probe does not turn on whether all of its goal can be shown: beneath hypotheses too large to show,
/// the contents that fit are said to fit, and those that do not are told the face, as the text with them in the probe's place is.
#[test]
fn a_probe_is_judged_whether_or_not_its_goal_is_shown() {
    for lets in [String::new(), lets_of(17, "n")] {
        let shown = lets.is_empty();
        let (goal, _) = the_goal_of(a_probe_at_a_fixed_index(&lets, "suc n"), "pr");
        let whole = goal.context.iter().all(|e| e.ty.is_some());
        assert_eq!(whole, shown, "{:?}", goal.context.last());
        let probe = goal.probe.as_ref().expect("a probe");
        assert!(probe.fits && probe.unchecked.is_none(), "{probe:?}");

        let (goal, _) = the_goal_of(a_probe_at_a_fixed_index(&lets, "n"), "pr");
        let probe = goal.probe.as_ref().expect("a probe");
        assert!(!probe.fits, "{probe:?}");
        let error = probe.error.as_ref().expect("why");
        assert!(
            error.contains("on the face `i = 0` the case `pr (dl n i)` gives "),
            "{error}"
        );
        let refusal = probe.refusal.as_ref().expect("as data");
        assert_eq!(refusal.kind.name(), "BoundaryMismatch", "{error}");
    }
}

/// Each probe of `accept/holes/ProbesInAFourSortMutualBlock` fits. The run that judges one is the block with its contents written in and the
/// other two for bare holes. Where a comparison of that run waits for one of
/// those two holes, the record says so, and no more (docs/elaborator/s4 §4.7, `owed`).
#[test]
fn the_probes_of_a_four_sort_block_fit() {
    let src =
        include_str!("../../../../fixtures/surface/accept/holes/ProbesInAFourSortMutualBlock.antt");
    antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
        let goals: Vec<_> = c.decls.iter().flat_map(|d| &d.goals).collect();
        assert_eq!(goals.len(), 3);
        for goal in goals {
            let probe = goal.probe.as_ref().expect("a probe");
            assert!(probe.fits && probe.error.is_none(), "{probe:?}");
            assert_eq!(
                probe.unchecked.is_some(),
                !probe.owed.is_empty(),
                "{probe:?}"
            );
        }
    });
}

/// A case that is left open in a block's header changes nothing in an inner header. The text is the fixture with a block for its last data type. It is no
/// fixture: a tactic's note in a header keeps the block's declarations out of the cache as a text but not at one ticket, and `tickets.rs` compares those counts.
#[test]
fn a_case_that_is_left_open_in_a_header_changes_no_inner_header() {
    let mut src = include_str!(
        "../../../../fixtures/surface/accept/clauses/ACaseThatIsLeftOpenChangesNoOtherClause.antt"
    )
    .to_string();
    for (old, new) in [
        ("data Parameter", "mod _"),
        (
            "\n      : Type 0 where\n    parameter : Parameter p",
            " where\n    parameter : ℕ\n    parameter = zero",
        ),
        (
            "(k : ℕ) → Parameter here k (is (written k))\nparameter_at k = parameter",
            "ℕ → ℕ\nparameter_at k = parameter here k (is (written k))",
        ),
    ] {
        assert!(src.contains(old), "{old}");
        src = src.replace(old, new);
    }
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        assert!(c.decls.iter().any(|d| d.name == "parameter_at"));
        for d in &c.decls {
            let admitted = crate::session::Status::Admitted;
            assert_eq!(d.status, admitted, "{}: {:?}", d.name, d.errors);
        }
    });
}

/// A probe for the hole of `accept/holes/AComparisonThatWaitedIsRunAgainAgainstTheHole` is judged by its contents: those that meet the faces
/// fit, and those that do not are told the face that they miss, not the face that waited for the hole.
#[test]
fn a_probe_that_a_later_run_of_a_comparison_meets_is_judged_by_its_contents() {
    let sketch = include_str!(
        "../../../../fixtures/surface/accept/holes/AComparisonThatWaitedIsRunAgainAgainstTheHole.antt"
    );
    let (goal, _) = the_goal_of(sketch.replace("= ?", "= {! cst k y !}"), "h1");
    let probe = goal.probe.as_ref().expect("a probe");
    assert!(probe.fits && probe.unchecked.is_none(), "{probe:?}");

    let (goal, _) = the_goal_of(sketch.replace("= ?", "= {! zero !}"), "h1");
    let probe = goal.probe.as_ref().expect("a probe");
    assert!(!probe.fits, "{probe:?}");
    let error = probe.error.as_ref().expect("why");
    assert!(
        error.contains("on the face `i = 0` the case `h2 m A (s2p k i) y` gives "),
        "{error}"
    );
}

/// `go` at seventeen is the numeral 2¹⁷, too large to show. `text` has `{go}` where the call stands.
fn with_a_numeral_too_large_to_show(text: &str) -> String {
    let call = format!("go ({}zero{})", "suc (".repeat(17), ")".repeat(17));
    format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\ndata S¹ : Type 0 where\n  base : S¹\n  \
         loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]\n\
         abbrev Path : (A : Type 0) → A → A → Type 0\nPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\
         abbrev add : ℕ → ℕ → ℕ\nadd zero m = m\nadd (suc n) m = suc (add n m)\n\n{}",
        text.replace("{go}", &call).replace(
            "{where}",
            "  where\n  go : ℕ → ℕ\n  go zero = suc zero\n  go (suc n) = add (go n) (go n)\n"
        )
    )
}

/// A hole at the body of a path constructor's case lists what the case must be on each face. No face here counts
/// proofs by `refl`, so those values are only listed: one that is too large leaves the goal not shown.
#[test]
fn a_case_face_too_large_to_show_leaves_the_goal_not_shown() {
    let src = with_a_numeral_too_large_to_show(
        "abbrev m : S¹ → ℕ\nm base = {go}\n{where}m (loop i) = ?\n",
    );
    let (goal, _) = the_goal_of(src, "m");
    assert_eq!(
        goal.goal.as_ref().expect("a sentence").glued,
        crate::elab::shows::GOAL_NOT_SHOWN
    );
    assert!(goal.boundary.is_empty());
}

/// A hole under hundreds of faces, each with hundreds of variables, is shown for the first faces alone.
#[test]
fn a_hole_under_very_many_faces_is_shown_for_the_first() {
    let all = Vec::from_iter((0..300).map(|k| format!("a{k}")));
    let (names, faces) = (all.join(" "), all.join(" ∨ "));
    let src = format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n\nf : ({names} : 𝔽) → [ {faces} ] → ℕ\nf {names} = ?\n"
    );
    let c = antt_terms::with_large_stack(move |stack| crate::session::check_file(&src, stack));
    let goals = Vec::from_iter(
        c.decls
            .last()
            .expect("f")
            .goals
            .iter()
            .map(|it| &*it.goal.as_ref().expect("a goal").glued),
    );
    assert_eq!(goals.len(), 2, "{goals:?}");
    assert_eq!(goals[0], "ℕ");
    assert!(goals[1].contains("several cases or faces"), "{goals:?}");
}

/// A probe that differs from a carried face's value is told so where that value is too large to show, and is not
/// pointed to the goal, which does not list it.
#[test]
fn a_probe_refused_on_a_face_too_large_to_show_is_not_pointed_to_the_goal() {
    let src = with_a_numeral_too_large_to_show(
        "abbrev at : (k : ℕ) → Path ℕ k k → ℕ\nat k p = zero\n\nabbrev m : ℕ\nm = at ({go}) (λ i. {! zero !})\n{where}",
    );
    let (goal, _) = the_goal_of(src, "m");
    assert_eq!(
        goal.goal.as_ref().expect("a sentence").glued,
        crate::elab::shows::GOAL_NOT_SHOWN
    );
    let probe = goal.probe.as_ref().expect("a probe");
    assert!(!probe.fits);
    let error = probe.error.as_ref().expect("why");
    assert!(
        error.contains("on the face `i = 0` this λ's body is `0`"),
        "{error}"
    );
    // (the value is quoted as far as it was written out)
    assert!(
        error.contains("requires `add (add (add ")
            && !error.contains(crate::elab::shows::NOT_SHOWN),
        "{error}"
    );
}

/// A numeral that is one word in print is quoted whole, though it is tens of thousands of constructors.
#[test]
fn a_long_numeral_in_a_mismatch_is_quoted_as_a_numeral() {
    let src = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\ndata V (n : ℕ) : Type 0 where\n  v : V n\nf : V 50000 → V 40320\nf x = x\n";
    let words = antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(src, antt_terms::StackBudget::UNLIMITED);
        let d = (c.decls.into_iter().find(|d| d.name == "f")).expect("the declaration");
        d.errors[0].words().to_string()
    });
    assert!(
        words.contains("expected type `V 40320`, but this has type `V 50000`"),
        "{}",
        &words[..300.min(words.len())]
    );
}

/// A mismatch one of whose types is too large to write out quotes that type as far as it was written out, where it said "(not shown: …". The steps are
/// paid when they run out, and the read-back goes in the order of the print. Where the print comes to a part that was not reached before it comes to the message's cap, it ends
/// there, in the mark that a goal's computed form has for such a part, and the report does not list that copy among its terms.
#[test]
fn a_type_too_large_to_write_out_is_quoted_as_far_as_it_was_written_out() {
    let refusal_of = |src: String| {
        antt_terms::with_large_stack(move |_| {
            let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = (c.decls.into_iter().find(|d| d.name == "f")).expect("the declaration");
            let [e] = &d.errors[..] else {
                panic!("{:?}", d.errors)
            };
            e.clone()
        })
    };
    // (`x16 : ((…) × (…))`, 2¹⁷ leaves, where an `ℕ` is wanted: the cap comes first)
    let e = refusal_of(sharing_lets(17, "x16"));
    let words = e.words();
    assert!(
        words
            .contains("expected type `ℕ`, but this has type `((((((((((((((((ℕ × ℕ) × (ℕ × ℕ)) × "),
        "{}",
        &words[..300.min(words.len())]
    );
    assert!(!words.contains(crate::elab::shows::NOT_SHOWN));
    // (why it is not whole, and what may help, as the old sentence said it)
    assert!(
        words.ends_with(&crate::elab::shows::quoted_so_far()),
        "{}",
        &words[words.len() - 300..]
    );
    assert!(words.contains(" — one of these types takes more than 65536 steps to write out, so it is quoted only as far as those steps reached. antt prints a top-level definition by its name, "));
    // (the report lists it as it lists any term that the printer has cut)
    let listed = crate::report::terms_within(&e.message, usize::MAX, usize::MAX);
    assert_eq!(listed.len(), 2);
    assert_eq!(
        (listed[0].get("cut"), &listed[1]["cut"]),
        (None, &serde_json::json!(true))
    );
}

/// A part that computes deep meets the end of its grant early. The type is cut there all the same, and is quoted so far.
#[test]
fn a_type_that_is_cut_at_a_deep_part_is_quoted_so_far() {
    let src = format!(
        "data N : Type 0 where\n  z : N\n  s : N → N\n\ndata K : N → Type 0 where\n\nabbrev dbl : N → N\ndbl z = z\ndbl (s n) = s (s (dbl n))\n\n\
         abbrev end : N → N\nend z = z\nend (s n) = end n\n\nabbrev big : N\nbig = {}s z{}\n\nabbrev id : {{A : Type 0}} → A → A\nid x = x\n\n\
         f : N\nf = go (λ h. end big) (id z)\n  where\n    go : (m : N → N) → N → ((a : N) → K (id {{A = N}} (hcom 0 1 (m a) [ ]))) → N\n    go _ _ _ = z\n",
        "dbl (".repeat(14),
        ")".repeat(14)
    );
    let words = antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
        (c.decls.iter().find(|d| d.name == "f"))
            .expect("the declaration")
            .errors[0]
            .words()
            .to_string()
    });
    assert!(
        words.contains("expected type `N`, but this has type `"),
        "{words}"
    );
    assert!(words.contains("…[not reached]"), "{words}");
}

/// A text in which `go n` takes 2ⁿ steps to give `0`: so a term can spend its grant of steps before a hundred bytes of it are written out. `body`: the body of
/// `f : ℕ → ℕ`, which can use `mk`, `«use»` (whose second argument is to be a `Tk` of its first) and `go`; `{c}` in it is a constructor of twelve numbers with a long name.
fn with_numbers_that_are_dear_to_force(body: &str) -> String {
    const C: &str =
        "a-constructor-with-a-rather-long-name-so-that-two-texts-pass-the-hundred-and-twenty-bytes";
    format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata Tk {{Y : Type 0}} (y : Y) : Type 0 where\n  tk : Tk y\n\n\
         abbrev mk : {{Y : Type 0}} (y : Y) → Tk y\nmk y = tk\n\nabbrev «use» : {{Y : Type 0}} (y : Y) → Tk y → ℕ\n«use» y t = zero\n\n\
         data Way : Type 0 where\n  start : Way\n  left right : Way → Way\n\ndata P : Type 0 where\n  {C} : {}P\n\nabbrev f : ℕ → ℕ\nf a = {}\n  where\n  sum : ℕ → ℕ → ℕ\n  sum zero zero = zero\n  sum zero (suc m) = suc m\n  \
         sum (suc n) m = suc (sum n m)\n  go : ℕ → Way → ℕ\n  go zero k = zero\n  go (suc n) k = sum (go n (left k)) (go n (right k))\n",
        "ℕ → ".repeat(12),
        body.replace("{c}", C)
    )
}

/// `go` at the numeral `n`, in brackets, `times` times.
fn dear(n: usize, times: usize) -> String {
    vec![format!("(go ({}zero{}) start)", "suc (".repeat(n), ")".repeat(n)); times].join(" ")
}

/// A side whose steps are spent before the message's cap is reached ends in the mark for what was not reached. Two such sides that agree as far as one of them goes get no
/// clause on where they differ as printed: neither "identical" nor a difference at the place where one merely stops. Conversion is asked where it refused, and tells the true
/// place. The report lists no such side among its terms.
#[test]
fn two_sides_that_end_in_the_mark_are_not_held_against_each_other_past_it() {
    let refusal_of = |body: String| {
        let src = with_numbers_that_are_dear_to_force(&body);
        antt_terms::with_large_stack(move |_| {
            let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = (c.decls.into_iter().find(|d| d.name == "f")).expect("the declaration");
            let [e] = &d.errors[..] else {
                panic!("{:?}", d.errors)
            };
            e.clone()
        })
    };
    // (both stop at their first number; one stops sooner than the other; a whole side against one that stops)
    let (dear, zeros) = (dear(15, 1), ["zero"; 9].join(" "));
    for (first, second) in [
        (format!("{dear} zero"), format!("{dear} zero")),
        (format!("{dear} zero"), format!("zero {dear}")),
        ("zero zero".to_string(), format!("{dear} zero")),
    ] {
        let e = refusal_of(format!(
            "«use» ({{c}} {first} {zeros} zero) (mk ({{c}} {second} {zeros} (suc zero)))"
        ));
        let words = e.words();
        assert!(words.contains(" …[not reached]`"), "{words}");
        assert!(
            !words.contains("as printed") && !words.contains("identical"),
            "{words}"
        );
        assert!(
            words.contains(" — compared part by part, the two types first differ where one has `0` (expected) and the other has `1` (found)"),
            "{words}"
        );
        for listed in crate::report::terms_within(&e.message, usize::MAX, usize::MAX) {
            let text = listed["text"].as_str().expect("a text");
            assert!(!text.contains(antt_text::show::NOT_REACHED), "{text}");
        }
    }
}

/// A hypothesis whose type is dear to force costs its goal the grant that it loses and no more: the beginning that its line shows is cut out of what that grant wrote out. (Read
/// anew within 128 steps, it cost one forcing more.)
#[test]
fn the_beginning_of_a_type_that_is_dear_to_force_costs_no_step() {
    let src = with_numbers_that_are_dear_to_force(&format!(
        "let v = mk ({{c}} {} {}) in ?",
        dear(17, 2),
        ["zero"; 10].join(" ")
    ));
    let (goal, steps) = the_goal_of(src, "f");
    let v = goal.context.iter().find(|e| e.name == "v").expect("v");
    assert!(
        v.ty.is_none() && begins_and_takes_more_than(v.note.as_deref(), 65_536),
        "{v:?}"
    );
    assert!(steps < 10_000, "{steps} elaboration steps");
}

/// A refusal whose two types are dear to print stands under a limit (s7 §7.2): the kind, the place and the declaration are those of the whole refusal, and the two types
/// are shown, at every limit from the comparison's failure on.
#[test]
#[ignore = "a minute or more: devloop.sh runs it without --landing"]
fn a_refusal_that_was_being_worded_when_a_limit_came_keeps_its_kind_its_place_and_its_declaration()
{
    let lets = |from: &str| -> String {
        (0..10)
            .map(|k| match k {
                0 => format!("let x0 = dup {from} in "),
                k => format!("let x{k} = dup x{} in ", k - 1),
            })
            .collect()
    };
    let pre = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev dup : {A : Type 0} → A → A × A\ndup x = (x , x)\n\ndata Tk (n : ℕ) {Y : Type 0} (y : Y) : Type 0 where\n  tk : Tk n y\n\nabbrev mk0 : {Y : Type 0} (y : Y) → Tk zero y\nmk0 y = tk\n\n";
    // each declaration that has an error: its name, the error's kind and place, its message
    let refusals =
        |src: &str, limits: antt_terms::store::Limits| -> Vec<(String, String, u32, String)> {
            let opts = crate::session::CheckOptions::under(limits);
            (crate::session::check_file_with(src, opts).decls.iter())
                .flat_map(|d| {
                    (d.errors.iter()).map(|e| {
                        (
                            d.name.clone(),
                            e.kind.name().to_string(),
                            e.span.start,
                            e.message.finding(),
                        )
                    })
                })
                .collect()
        };
    let default = antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED);
    // once the kind is said it is said at every larger limit, of the same declaration at the same place
    let holds_from_the_failure_on = |src: &str, name: &str| {
        let whole = refusals(src, default);
        let [(at_name, kind, place, _)] = whole.as_slice() else {
            panic!("{whole:?}")
        };
        assert_eq!(
            (at_name.as_str(), kind.as_str()),
            (name, "TypeMismatch"),
            "{whole:?}"
        );
        let all = check_file(src, antt_terms::StackBudget::UNLIMITED).decls;
        let most = all
            .iter()
            .map(|d| d.steps.elaboration)
            .max()
            .expect("declarations");
        let mut found = false;
        for n in (1..=60).map(|k| most * k / 30) {
            let said = refusals(src, default.with_max_steps(n));
            let [(at_name, k, p, m)] = said.as_slice() else {
                // (a limit too small for what stands before)
                assert!(!found, "{n}: {said:?}");
                continue;
            };
            if k == "ResourceLimit" {
                assert!(!found, "{n}: the kind was known at a smaller limit: {m}");
                continue;
            }
            found = true;
            // (or the kernel refuses, and the limit stops the run that looks for the place)
            assert!(
                m.contains("expected type") || m.contains("the kernel refuses"),
                "{n}: {m}"
            );
            assert_eq!((at_name.as_str(), k, p), (name, kind, place), "{n}: {m}");
        }
        assert!(found, "{name}");
    };
    let plain = format!(
        "{pre}abbrev f : ℕ → ℕ\nf a = {}let u : Tk (suc zero) x9 = mk0 x9 in zero\n",
        lets("a")
    );
    holds_from_the_failure_on(&plain, "f");
    // (the second member of a block of functions)
    let in_a_block = format!(
        "{pre}mutual\n  data S0 : Type 0 where\n    c00 : S0\n    c01 : S1 → S0\n  data S1 : Type 0 where\n    c10 : S1\n    c11 : S0 → S1\n\nabbrev mutual\n  g1 : S1 → ℕ\n  g1 c10 = zero\n  g1 (c11 u) = g0 u\n  g0 : S0 → ℕ\n  g0 c00 = zero\n  g0 (c01 v) = {}let u : Tk (suc zero) x9 = mk0 x9 in g1 v\n",
        lets("v")
    );
    holds_from_the_failure_on(&in_a_block, "g0");
    // (and the first member points at it)
    let opts = crate::session::CheckOptions::under(default.with_max_steps(20_000));
    let c = crate::session::check_file_with(&in_a_block, opts);
    let g1 = c.decls.iter().find(|d| d.name == "g1").expect("g1");
    assert!(
        g1.errors.is_empty() && g1.notes.iter().any(|(_, n)| n.contains("see `g0`")),
        "{:?} {:?}",
        g1.errors,
        g1.notes
    );
    // (a constructor used as a function: its caller words the mismatch a second time)
    holds_from_the_failure_on(
        &format!(
            "{pre}data W {{Y : Type 0}} (y : Y) : Type 0 where\n  w : Tk zero y → W y\n\nabbrev f : ℕ → ℕ\nf a = {}let u : Tk (suc zero) x9 → W x9 = w in zero\n",
            lets("a")
        ),
        "f",
    );
    // (a comparison that is dear, beside an index that is long)
    let deep = format!("{}zero{}", "suc (".repeat(300), ")".repeat(300));
    holds_from_the_failure_on(
        &format!(
            "{pre}abbrev dbl : ℕ → ℕ\ndbl zero = zero\ndbl (suc n) = suc (suc (dbl n))\nabbrev big : ℕ\nbig = {}suc zero{}\n\
             data P2 : ℕ → ℕ → Type 0 where\n  mk2 : (m n : ℕ) → P2 m n\nabbrev have : P2 big ({deep})\nhave = mk2 big ({deep})\nabbrev f : P2 (suc big) ({deep})\nf = have\n",
            "dbl (".repeat(10),
            ")".repeat(10)
        ),
        "f",
    );
    // under a memory limit that the comparison passes
    let said = refusals(&plain, default.with_max_bytes(1 << 19));
    assert!(
        matches!(&said[..], [(_, kind, ..)] if kind == "TypeMismatch"),
        "{said:?}"
    );
}

/// On the boundary's road too, once the kind is said it is said at every larger limit, at the same place: a limit that is met after a `BoundaryMismatch` is finished (while it is printed,
/// say) leaves the refusal as it stood, with a note.
#[test]
#[ignore = "a minute or more: devloop.sh runs it without --landing"]
fn once_a_boundary_refusal_is_said_it_is_said_at_every_larger_limit() {
    let pre = format!(
        "{NAT}
abbrev add : ℕ → ℕ → ℕ
add zero m = m
add (suc n) m = suc (add n m)

abbrev go : ℕ → ℕ
go zero = suc zero
go (suc n) = add (go n) (go n)
"
    );
    let nine = "(suc (suc (suc (suc (suc (suc (suc (suc (suc (zero))))))))))";
    for (what, text) in [
        (
            "the written case is dear to print",
            format!(
                "data D : Bool → Type 0 where\n  dt : D true\n  df : ℕ → D false\n  dl : (n : ℕ) (i : 𝕀) → D false [ i = 0 ↦ df n | i = 1 ↦ df n ]\n\nabbrev p : D false → ℕ\np (df n) = suc n\np (dl n i) = go {nine}\n"
            ),
        ),
        (
            "a face's value is dear to compute",
            format!(
                "abbrev sub : ℕ → ℕ → ℕ\nsub n zero = n\nsub zero (suc m) = zero\nsub (suc n) (suc m) = sub n m\n\nabbrev big : ℕ → ℕ\nbig n = add (sub (go {nine}) (go {nine})) n\n\ndata E : Bool → Type 0 where\n  et : E true\n  ef : ℕ → E false\n  el : (n : ℕ) (i : 𝕀) → E false [ i = 0 ↦ ef n | i = 1 ↦ ef (big n) ]\n\nabbrev p : E false → ℕ\np (ef n) = suc n\np (el n i) = zero\n"
            ),
        ),
    ] {
        let src = format!("{pre}\n{text}");
        let said = |max_steps: u64| {
            let opts = crate::session::CheckOptions::under(
                antt_terms::store::Limits::on(antt_terms::StackBudget::UNLIMITED)
                    .with_max_steps(max_steps),
            );
            let c = crate::session::check_file_with(&src, opts);
            let d = c.decls.iter().find(|d| d.name == "p").expect("p");
            let e = d.errors.first().expect("refused").clone();
            let noted = (d.notes.iter())
                .any(|(_, n)| n.contains("antt met a limit after it had written this refusal"));
            (e.kind.name(), e.span.start, e.message.finding(), noted)
        };
        let (kind, place, whole, _) = said(10_000_000);
        assert_eq!(kind, "BoundaryMismatch", "{what}: {whole}");
        // (`finished`: sampled limits at which the session gave the finished refusal)
        let (mut found, mut finished) = (false, 0);
        // (finer where the first text's narrow window lies)
        let limits = (2_000..8_000).step_by(53);
        for n in limits.chain((8_000..60_000).step_by(211)) {
            let (k, at, m, noted) = said(n);
            if k == "ResourceLimit" {
                assert!(
                    !found,
                    "{what}, at {n}: the kind was known at a smaller limit: {m}"
                );
                continue;
            }
            found = true;
            assert_eq!(
                (k.as_str(), at),
                ("BoundaryMismatch", place),
                "{what}, at {n}: {m}"
            );
            assert!(
                finished == 0 || !m.contains("antt met a limit while it made"),
                "{what}, at {n}: another refusal's words after the finished one: {m}"
            );
            finished += usize::from(noted);
        }
        assert!(found, "{what}: no sampled limit lets the kind be said");
    }
}

/// The first refusal of `name` where the door lies in the check of clauses alone, with the line on which it stands. As it is, the text must be admitted.
fn refused_in_the_clause_check(
    src: String,
    name: &'static str,
) -> Option<(crate::elab::error::ElabError, String)> {
    antt_terms::with_large_stack(move |stack| {
        let c = check_file(&src, stack);
        assert!(c.accepted(), "{src}\n{:?}", c.decls);
        let _lies = crate::tests::TheDoorLies::in_the_clause_check();
        let c = check_file(&src, stack);
        let e = c
            .decls
            .iter()
            .find(|d| d.name == name)
            .expect("declared")
            .errors
            .first()?;
        let from = src[..e.span.start as usize]
            .rfind('\n')
            .map_or(0, |it| it + 1);
        Some((e.clone(), src[from..].lines().next()?.trim().to_string()))
    })
}

/// The check of clauses has the kernel TYPE the right-hand side before it asks conversion whether that equals the left-hand side. Conversion is directed by the
/// type, and at a record without fields it compares nothing. So a function into `Unit` whose right side is ill typed is refused by the typing alone.
#[test]
fn a_clauses_right_side_is_typed_before_conversion_is_asked_about_it() {
    for (clauses, at) in [
        ("u zero = LIE tt\nu (suc n) = u n", "u zero"),
        ("u zero = tt\nu (suc n) = LIE (u n)", "u (suc n)"),
    ] {
        let src = format!(
            "{NAT}{KERNEL_ONLY_PRE}abbrev u : ℕ → Unit {{0}}\n{}\n",
            clauses.replace("LIE", KERNEL_ONLY_ID)
        );
        let (e, line) = refused_in_the_clause_check(src, "u").expect("a refusal");
        assert!(
            e.kind == KERNELS_KIND && e.words().contains(KERNELS_WORDS) && line.starts_with(at),
            "{line}: {e:?}"
        );
    }
}

/// The cases of an `elim` expression that is not flat are checked as clauses, wherever in a body it stands (matches §13.11); those of a flat one are the kernel's own rule,
/// and it is not asked.
#[test]
fn the_cases_of_an_elim_expression_that_is_not_flat_are_checked() {
    use crate::session::hooks::{NO_AT, ONE_BY_ONE};
    let types = "data V' : ℕ → Type 0 where\n  one : V' (suc zero)\nabbrev at : (ℕ → ℕ) → ℕ → ℕ\nat g n = g n\n";
    let nested = "zero ↦ LIE zero | suc zero ↦ zero | suc (suc k) ↦ k";
    for (asked, u) in [
        (3, format!("u : ℕ → ℕ\nu n = elim n [ {nested} ]\n")),
        (
            3,
            format!("u : ℕ → ℕ\nu n = elim n as (λ _. ℕ) [ {nested} ]\n"),
        ),
        (3, format!("u : ℕ → ℕ\nu = at (elim [ {nested} ])\n")),
        (
            5,
            format!(
                "u : ℕ → ℕ → ℕ\nu zero n = let m : ℕ = suc n in at (elim [ {nested} ]) m\nu (suc j) n = u j n\n"
            ),
        ),
        (
            5,
            format!(
                "u : ℕ → ℕ → ℕ\nu zero n = let m : ℕ = suc n in elim m [ {nested} ]\nu (suc j) n = u j n\n"
            ),
        ),
        (
            1,
            "u : V' (suc zero) → ℕ\nu v = elim v [ one ↦ LIE zero ]\n".into(),
        ),
        (
            0,
            "u : ℕ → ℕ\nu n = elim n [ zero ↦ LIE zero | suc k ↦ k ]\n".into(),
        ),
        (
            0,
            "u : V' (suc zero) → ℕ\nu v = elim v as (λ _ _. ℕ) [ one ↦ LIE zero ]\n".into(),
        ),
    ] {
        let src = format!(
            "{NAT}{KERNEL_ONLY_PRE}{types}{}",
            u.replace("LIE", KERNEL_ONLY_ID)
        );
        let places = super::clauses_checked::stated(src.clone(), "u");
        assert_eq!(places.len(), asked, "{u}");
        // the kernel refuses what it is handed of a case
        let refused = refused_in_the_clause_check(src.clone(), "u");
        assert_eq!(
            refused.map(|it| it.0.kind),
            (asked > 0).then_some(KERNELS_KIND),
            "{u}"
        );
        // a no on any one of them refuses, there
        for at in places {
            let src = src.clone();
            let told = antt_terms::with_large_stack(move |stack| {
                ONE_BY_ONE.set(true);
                NO_AT.set(Some(at));
                let c = check_file(&src, stack);
                ONE_BY_ONE.set(false);
                NO_AT.set(None);
                (c.decls.last().expect("u").errors.first()).map(|e| (e.kind.name(), e.span.start))
            });
            assert_eq!(told, Some(("ClauseNotConfirmed".to_string(), at)), "{u}");
        }
    }
}

/// A function and its helpers are admitted before the kernel is asked about their clauses. If a clause is then not confirmed, all of them are
/// taken back: nothing of the declaration stays in the kernel's tables, and its names are free.
#[test]
fn a_declaration_whose_clause_is_not_confirmed_leaves_nothing_in_the_kernel() {
    let src = format!(
        "{NAT}o : ℕ → Unit {{0}}\no n = u n\n  where\n    u : ℕ → Unit {{0}}\n    u zero = tt\n    u (suc n) = u n\nf : ℕ → Unit {{0}}\nf zero = tt\nf (suc n) = f n\n"
    );
    let held = |spoiled: Option<&'static str>| {
        let src = src.clone();
        antt_terms::with_large_stack(move |_| {
            crate::session::hooks::SPOIL_THE_CLAUSES_OF.set(spoiled.map(str::to_string));
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            crate::session::hooks::SPOIL_THE_CLAUSES_OF.set(None);
            ["o", "o.@where.u", "f"].map(|n| {
                let n = super::own(n);
                (c.globals.lookup(&n).is_some(), c.globals.name_taken(&n))
            })
        })
    };
    let (there, gone) = ((true, true), (false, false));
    assert_eq!(held(None), [there, there, there]);
    assert_eq!(held(Some("f")), [there, there, gone]);
    assert_eq!(held(Some("o")), [gone, gone, there]);
}

/// An abstract function goes to the kernel as three items (spec §4.14): its symbol, the definition that holds its body, then the constant. If a
/// clause is then not confirmed, all three are taken back.
#[test]
fn a_sealed_function_whose_clause_is_not_confirmed_leaves_nothing_in_the_kernel() {
    let src = format!("{NAT}dbl : ℕ → ℕ\ndbl zero = zero\ndbl (suc n) = suc (suc (dbl n))\n");
    let held = |spoiled: bool| {
        let src = src.clone();
        antt_terms::with_large_stack(move |_| {
            crate::session::hooks::SPOIL_THE_CLAUSES_OF.set(spoiled.then(|| "dbl".to_string()));
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            crate::session::hooks::SPOIL_THE_CLAUSES_OF.set(None);
            ["@{dbl}", "dbl.@unfolding", "dbl"].map(|n| {
                let n = super::own(n);
                (c.globals.lookup(&n).is_some(), c.globals.name_taken(&n))
            })
        })
    };
    assert_eq!(held(false), [(true, true); 3]);
    assert_eq!(held(true), [(false, false); 3]);
}

/// A clause is closed over what it stands under, and the kernel is asked there: a proof of a cofibration; the symbols of an `unfolding` line (spec §4.14:
/// `mk (dbl zero)` is a `D zero` only where `dbl` unfolds); both.
#[test]
fn a_clause_under_a_proof_or_an_unfolding_line_is_typed_and_compared() {
    let above = format!(
        "{NAT}{KERNEL_ONLY_PRE}data D : ℕ → Type 0 where\n  mk : (n : ℕ) → D n\n\
         dbl : ℕ → ℕ\ndbl zero = zero\ndbl (suc n) = suc (suc (dbl n))\n"
    );
    for text in [
        "abbrev o : (i : 𝕀) → [ i = 1 ] → ℕ → Unit {0}\no i n = u n\n  where\n    u : ℕ → Unit {0}\n    u zero = ONE tt\n    u (suc n) = TWO (u n)\n",
        "abbrev o : ℕ → D zero\nunfolding dbl\no zero = mk (dbl zero)\no (suc n) = u n\n  where\n    u : ℕ → D zero\n    u zero = ONE (mk (dbl zero))\n    u (suc n) = TWO (u n)\n",
        "abbrev o : ℕ → D zero\nunfolding dbl\no zero = ONE (mk (dbl zero))\no (suc n) = TWO (o n)\n",
        "abbrev o : ℕ → D zero\nunfolding dbl\no n = mk (dbl zero)\n  where\n    w : (i : 𝕀) → [ i = 1 ] → ℕ → D zero\n    w i n = u n\n      where\n        \
         u : ℕ → D zero\n        u zero = ONE (mk (dbl zero))\n        u (suc n) = TWO (u n)\n",
    ] {
        for [lie, other] in [["ONE", "TWO "], ["TWO", "ONE "]] {
            let text = text.replace(lie, KERNEL_ONLY_ID).replace(other, "");
            let (e, line) = refused_in_the_clause_check(format!("{above}{text}"), "o")
                .unwrap_or_else(|| panic!("admitted: {text}"));
            assert!(
                e.kind == KERNELS_KIND && line.contains(KERNEL_ONLY_ID),
                "{text}{line}: {e:?}"
            );
        }
    }
}

/// The clauses of a sealed function inside `mod _` with a level and parameters: abstract (`rep`), abstract and under a line (`both`), an
/// `abbrev` under a line (`ab`). Each of the six is asked and holds.
#[test]
fn the_clauses_of_sealed_functions_in_a_module_block_are_judged() {
    let text = format!(
        "{NAT}data D : ℕ → Type 0 where\n  mk : (n : ℕ) → D n\n\
         dbl : ℕ → ℕ\ndbl zero = zero\ndbl (suc n) = suc (suc (dbl n))\n\
         mod _ {{ℓ}} (A : Type ℓ) (a : A) where\n  rep : ℕ → A\n  rep zero = a\n  rep (suc n) = rep n\n\n  \
         both : ℕ → D zero\n  unfolding dbl\n  both zero = mk (dbl zero)\n  both (suc n) = both n\n\n  \
         abbrev ab : ℕ → D zero\n  unfolding dbl\n  ab zero = mk (dbl zero)\n  ab (suc n) = ab n\n"
    );
    for name in ["rep", "both", "ab"] {
        assert_eq!(
            super::clauses_checked::stated(text.clone(), name).len(),
            2,
            "{name}"
        );
    }
}

/// A fault that only the kernel sees (a `vin` whose components do not agree where its dimension is 0), in a path constructor's
/// case that is made a definition without the kernel's word (`methods_to_lift`), and in the SECOND clause of that case. The
/// refusal is the kernel's own and stands at the faulty text, not at the case's first clause, where the definition's site is.
/// (fixture `reject/hits/FaultOnlyTheKernelSeesInAPathCaseBeneathARecursiveMatch` has the
/// fault in the first.)
#[test]
fn a_fault_in_an_unchecked_case_is_the_kernels_refusal_at_the_faulty_text() {
    let src = "\
data Bool : Type 0 where
  true false : Bool
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev Path : (A : Type 0) → A → A → Type 0
Path A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]
abbrev Fib : (A B : Type 0) (f : A → B) (b : B) → Type 0
Fib A B f b = (a : A) × Path B (f a) b
abbrev Contr : (C : Type 0) → Type 0
Contr C = (c : C) × ((x : C) → Path C x c)
abbrev Eqv : (A B : Type 0) → Type 0
Eqv A B = (f : A → B) × ((b : B) → Contr (Fib A B f b))
abbrev ign : ((A B : Type 0) (e : Eqv A B) (j : 𝕀) → A → B → V j A B e) → ℕ → ℕ
ign p b = b
data S¹ : Type 0 where
  base : S¹
  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]
abbrev f : S¹ → ℕ → ℕ → ℕ
f base zero zero = zero
f base zero (suc m) = zero
f base (suc n) zero = f base n zero
f base (suc n) (suc m) = f base n (suc m)
f (loop i) zero zero = zero
f (loop i) zero (suc m) = ign (λ A B e j a b. vin j a (honest {0} {B = B} (e.0 a) b)) zero
f (loop i) (suc n) zero = f (loop i) n zero
f (loop i) (suc n) (suc m) = f (loop i) n (suc m)
";
    let src = format!("{HONEST_AND_LIAR}{src}");
    antt_terms::with_large_stack(move |_| {
        let _only = crate::tests::TheDoorLies::here();
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = (c.decls.iter()).find(|d| d.name == "f").expect("f");
        let e = d.errors.first().expect("refused");
        assert_eq!(e.kind, KERNELS_KIND, "{}", e.message.finding());
        assert_eq!(
            &src[e.span.start as usize..e.span.end as usize],
            "vin j a (honest {0} {B = B} (e.0 a) b)"
        );
    })
}

/// Two such faults, of one kind, in two cases, and the clauses of the constructor declared LATER written first. What is shown is the refusal of ONE fault, its words and its place: that of
/// the constructor declared first, since the leaves are read in the tree's order and not in the text's.
#[test]
fn of_two_faults_in_unchecked_cases_the_refusal_has_the_words_and_the_place_of_one() {
    let src = "\
data Bool : Type 0 where
  true false : Bool
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev Path : (A : Type 0) → A → A → Type 0
Path A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]
abbrev Fib : (A B : Type 0) (f : A → B) (b : B) → Type 0
Fib A B f b = (a : A) × Path B (f a) b
abbrev Contr : (C : Type 0) → Type 0
Contr C = (c : C) × ((x : C) → Path C x c)
abbrev Eqv : (A B : Type 0) → Type 0
Eqv A B = (f : A → B) × ((b : B) → Contr (Fib A B f b))
abbrev ign : ((A B : Type 0) (e : Eqv A B) (j : 𝕀) → A → B → V j A B e) → ℕ → ℕ
ign p b = b
data F8 : Type 0 where
  fb : F8
  l1 : (i : 𝕀) → F8 [ i = 0 ↦ fb | i = 1 ↦ fb ]
  l2 : (i : 𝕀) → F8 [ i = 0 ↦ fb | i = 1 ↦ fb ]
abbrev f : F8 → ℕ → ℕ → ℕ
f fb zero zero = zero
f fb zero (suc m) = zero
f fb (suc n) zero = f fb n zero
f fb (suc n) (suc m) = f fb n (suc m)
f (l2 i) zero zero = zero
f (l2 i) zero (suc m) = ign (λ A B e j a second. vin j a (honest {0} {B = B} (e.0 a) second)) zero
f (l2 i) (suc n) zero = f (l2 i) n zero
f (l2 i) (suc n) (suc m) = f (l2 i) n (suc m)
f (l1 i) zero zero = zero
f (l1 i) zero (suc m) = ign (λ A B e j a first. vin j a (honest {0} {B = B} (e.0 a) first)) zero
f (l1 i) (suc n) zero = f (l1 i) n zero
f (l1 i) (suc n) (suc m) = f (l1 i) n (suc m)
";
    let src = format!("{HONEST_AND_LIAR}{src}");
    antt_terms::with_large_stack(move |_| {
        let _only = crate::tests::TheDoorLies::here();
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = (c.decls.iter()).find(|d| d.name == "f").expect("f");
        let e = d.errors.first().expect("refused");
        assert_eq!(e.kind, KERNELS_KIND, "{}", e.message.finding());
        assert!(
            e.message.finding().contains(" first`"),
            "{}",
            e.message.finding()
        );
        assert_eq!(
            &src[e.span.start as usize..e.span.end as usize],
            "vin j a (honest {0} {B = B} (e.0 a) first)"
        );
    })
}

/// The faulty text holds an IMPLICIT argument. The kernel's refusal quotes it with the solved metavariable written out, not folded (`idl (?4 i m f A B e j a b) b`): plain words, at the
/// faulty text.
#[test]
fn a_fault_in_an_unchecked_case_is_told_without_a_raw_metavariable() {
    let src = "\
data Bool : Type 0 where
  true false : Bool
data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev Path : (A : Type 0) → A → A → Type 0
Path A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]
abbrev Fib : (A B : Type 0) (f : A → B) (b : B) → Type 0
Fib A B f b = (a : A) × Path B (f a) b
abbrev Contr : (C : Type 0) → Type 0
Contr C = (c : C) × ((x : C) → Path C x c)
abbrev Eqv : (A B : Type 0) → Type 0
Eqv A B = (f : A → B) × ((b : B) → Contr (Fib A B f b))
abbrev ign : ((A B : Type 0) (e : Eqv A B) (j : 𝕀) → A → B → V j A B e) → ℕ → ℕ
ign p b = b
abbrev idl : {X : Type 0} → X → X
idl x = x
data S¹ : Type 0 where
  base : S¹
  loop : (i : 𝕀) → S¹ [ i = 0 ↦ base | i = 1 ↦ base ]
abbrev f : S¹ → ℕ → ℕ → ℕ
f base zero zero = zero
f base zero (suc m) = zero
f base (suc n) zero = f base n zero
f base (suc n) (suc m) = f base n (suc m)
f (loop i) zero zero = zero
f (loop i) zero (suc m) = ign (λ A B e j a b. vin j a (honest (e.0 a) (idl b))) zero
f (loop i) (suc n) zero = f (loop i) n zero
f (loop i) (suc n) (suc m) = f (loop i) n (suc m)
";
    let src = format!("{HONEST_AND_LIAR}{src}");
    antt_terms::with_large_stack(move |_| {
        let _only = crate::tests::TheDoorLies::here();
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = (c.decls.iter()).find(|d| d.name == "f").expect("f");
        let e = d.errors.first().expect("refused");
        assert_eq!(e.kind, KERNELS_KIND, "{}", e.message.finding());
        assert!(
            e.message.finding().contains("vin: under r = 0") && !e.message.finding().contains('?'),
            "{}",
            e.message.finding()
        );
        assert_eq!(
            &src[e.span.start as usize..e.span.end as usize],
            "vin j a (honest (e.0 a) (idl b))"
        );
    })
}

/// The same on plain data, in a text of another line's test ([`a_let_bound_blank_under_a_binder_makes_a_kept_arguments_check_wait`], as a
/// change of the same batch rewrites it): the faulty `vin` holds `sel`'s implicit argument and a `let`-bound blank. The refusal is
/// the compiled function's, in plain words. The clause's own would read `sel (?5 n b f i * * A B e j a b') u …`.
#[test]
fn a_fault_beside_a_let_bound_blank_is_told_without_a_raw_metavariable() {
    let src = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\ndata Bool : Type 0 where\n  true false : Bool\nabbrev KoPath : (A : Type 0) → A → A → Type 0\nKoPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\nabbrev KoFib : (A B : Type 0) (f : A → B) (b : B) → Type 0\nKoFib A B f b = (a : A) × KoPath B (f a) b\n\nabbrev KoContr : (C : Type 0) → Type 0\nKoContr C = (c : C) × ((x : C) → KoPath C x c)\n\nabbrev KoEqv : (A B : Type 0) → Type 0\nKoEqv A B = (f : A → B) × ((b : B) → KoContr (KoFib A B f b))\n\nabbrev ko : {X : Type 0} → ((A B : Type 0) (e : KoEqv A B) (j : 𝕀) → A → B → V j A B e) → X → X\nko p x = x\n\nabbrev at0 : ((i : 𝕀) → [ i = 0 ] → Bool) → Bool\nat0 p = p 0\nabbrev sel : {X : Type 0} → Bool → X → X → X\nsel true x y = x\nsel false x y = y\nabbrev tag : Bool → ℕ → ℕ\ntag true m = suc m\ntag false m = m\nabbrev chkT : ℕ → (b : Bool) → Id Bool b true → ℕ\nchkT n b e = tag b n\nabbrev chkF : ℕ → (b : Bool) → Id Bool b false → ℕ\nchkF n b e = tag b n\nabbrev f : ℕ → Bool → ℕ\nf zero b = zero\nf (suc n) b = let u : Bool = _ in chkF (f n (at0 (λ i. [ i = 0 ↦ true | i = 0 ↦ ko (λ A B e j a b. vin j a (honest (e.0 a) (sel u (e.0 a) b))) true ]))) u Prim.refl\nabbrev t : ℕ\nt = f (suc (suc zero)) true\n";
    let src = format!("{HONEST_AND_LIAR}{src}");
    antt_terms::with_large_stack(move |_| {
        let _only = crate::tests::TheDoorLies::here();
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = (c.decls.iter()).find(|d| d.name == "f").expect("f");
        let e = d.errors.first().expect("refused");
        assert_eq!(e.kind, KERNELS_KIND, "{}", e.message.finding());
        assert!(
            e.message.finding().contains("vin: under r = 0") && !e.message.finding().contains('?'),
            "{}",
            e.message.finding()
        );
    })
}

/// What the kernel refuses after a definition's elaboration is told in the surface language, as a goal is, so that what is shown can be pasted back
/// (once a known fault). Guards against the plain printer's core text, and against the module's own item read whole, also inside a
/// `mod _` block, where it stands applied to the block's own variables: `scratch.T.own B b p k`, which cannot be written in the module.
/// An argument that is left to inference elsewhere is written: the refusal may be about it.
/// The kernel's own words name the definition, not the name of antt's making under which the body of a definition that does not unfold is held.
/// (The elaborator is kept from seeing the fault: [`crate::tests::TheDoorLies`]. No ordinary text is known to draw such a refusal.)
#[test]
fn what_the_kernel_refuses_of_a_finished_definition_is_told_in_the_surface_language() {
    let top = "t : (A B : Type 0) (e : KoEqv A B) (b : B) (p : KoPath B b b) (j k : 𝕀) (a : A) → V j A B e\n\
               t A B e b p j k a = vin j a (honest (e.0 a) (p k))\n";
    let in_a_block = "mod _ (B : Type 0) (b : B) where\n  own : KoPath B b b → 𝕀 → B\n  own p k = p k\n\n\
               \x20 t : (A : Type 0) (e : KoEqv A B) (p : KoPath B b b) (j k : 𝕀) (a : A) → V j A B e\n\
               \x20 t A e p j k a = vin j a (honest (e.0 a) (own p k))\n";
    let a_field = "record Box (B : Type 0) : Type 0 where\n  get : B\n\n\
               t : (A B : Type 0) (e : KoEqv A B) (r : Box B) (j : 𝕀) (a : A) → V j A B e\n\
               t A B e r j a = vin j a (honest (e.0 a) r.get)\n";
    let a_pair = "t : (A B C : Type 0) (e : KoEqv A (B × C)) (b : B) (c : C) (j : 𝕀) (a : A) → V j A (B × C) e\n\
               t A B C e b c j a = vin j a (honest (e.0 a) (b, c))\n";
    let an_implicit = "pick : {B : Type 0} {b : B} → KoPath B b b → 𝕀 → B\npick p k = p k\n\n\
               t : (A B : Type 0) (e : KoEqv A B) (b : B) (p : KoPath B b b) (j k : 𝕀) (a : A) → V j A B e\n\
               t A B e b p j k a = vin j a (honest (e.0 a) (pick p k))\n";
    for (text, shown) in [
        (top, "(p k)"),
        (in_a_block, "(own p k)"),
        (a_field, "r.get"),
        (a_pair, "(b, c)"),
        (an_implicit, "(pick {B = B} {b = b} p k)"),
    ] {
        let src = format!("{KERNEL_ONLY_PRE}{text}");
        antt_terms::with_large_stack(move |_| {
            let _only = crate::tests::TheDoorLies::here();
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = c.decls.iter().find(|d| d.name == "t").expect("declared");
            let e = d.errors.first().expect("an error");
            let said = e.message.to_string();
            assert_eq!(e.kind, KERNELS_KIND, "{said}");
            let begins = format!("in the body of `{}`: {KERNELS_WORDS}", super::own("t"));
            assert!(said.starts_with(&begins), "{said}");
            let versus = format!(" (e.0 a) {shown}` versus `e.0 a` (at ");
            assert!(said.contains(&versus) && !said.contains('@'), "{said}");
        });
    }
}

/// Four surface fixtures hold a `vin` whose last premise fails. Each was written for a road by which such a fault reaches the kernel and is told in
/// the kernel's words, at the `vin`, where it once ended in an internal error or stood at the function's name. Since the elaborator compares that
/// premise, the fixture gate sees only the elaborator's refusal, so this test checks the same texts with a fault that the kernel alone is handed.
#[test]
fn the_fixtures_of_a_fault_that_only_the_kernel_sees() {
    for (src, name) in [
        (
            include_str!(
                "../../../../fixtures/surface/reject/clauses/FaultOnlyTheKernelSeesInAnArgumentThatAHelperIgnores.antt"
            ),
            "bad",
        ),
        (
            include_str!(
                "../../../../fixtures/surface/reject/clauses/WhereHelperRefusedThoughItsFunctionIsWithheld.antt"
            ),
            "f",
        ),
        (
            include_str!(
                "../../../../fixtures/surface/reject/hits/FaultOnlyTheKernelSeesInAPathCaseBeneathARecursiveMatch.antt"
            ),
            "f",
        ),
        (
            include_str!(
                "../../../../fixtures/surface/reject/clauses/AKernelsRefusalInsideAClosedFunctionIsPlacedAtTheTerm.antt"
            ),
            "cnt",
        ),
    ] {
        let src = format!("{HONEST_AND_LIAR}{src}")
            .replace(" a b)", " a (honest {0} {B = B} (e.0 a) b))");
        antt_terms::with_large_stack(move |_| {
            let _only = crate::tests::TheDoorLies::here();
            let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
            let d = (c.decls.iter()).find(|d| d.name == name).expect("declared");
            let e = d.errors.first().expect("refused");
            assert_eq!(e.kind, KERNELS_KIND, "{name}: {}", e.message.finding());
            assert!(
                e.message.finding().contains(KERNELS_WORDS),
                "{name}: {}",
                e.message.finding()
            );
            let placed_at = &src[e.span.start as usize..e.span.end as usize];
            assert!(placed_at.starts_with("vin "), "{name}: {placed_at}");
        });
    }
}

/// Text that antt reads and then drops is put to a kernel all the same: a later member's parameter
/// type in a `mutual` block of data types, of which only the value is compared with the first member's; an index in the line of an
/// `fcoe` in a face, whose value could be read back instead; an entry of a `rw` or `simp` list that is never applied, asked about at
/// once or, while something in it is open, at the declaration's end. Each text here holds a system's second face, which evaluation
/// loses. In the bad text only the kernel refuses that face ([`KERNEL_ONLY_FACE`]). In its twin the `vin` there is a right one.
#[test]
fn text_that_is_read_and_dropped_is_put_to_a_kernel() {
    let pre = format!(
        "{NAT}{KERNEL_ONLY_PRE}abbrev ign : ((i : 𝕀) → [ i = 0 ] → Bool) → ℕ → ℕ\nign p n = n\n\
         abbrev ignY : {{A : Type 0}} → A → ((i : 𝕀) → [ i = 0 ] → Bool) → ℕ → ℕ\nignY y p n = n\n\
         abbrev later : {{A R : Type 0}} → (A → R) → A → R\nlater k a = k a\n\
         record One : Type 0 where\n\
         abbrev ignU : One → ((i : 𝕀) → [ i = 0 ] → Bool) → ℕ → ℕ\nignU u p n = n\n\
         data F : ℕ → Type 0 where\n  mkF : (n : ℕ) → F n\n\
         infixl 6 ◌+◌\nabbrev ◌+◌ : ℕ → ℕ → ℕ\nzero + n = n\nsuc m + n = suc (m + n)\n\
         infix 4 ◌≡◌\nabbrev ◌≡◌ {{ℓ}} : {{A : Type ℓ}} → A → A → Type ℓ\n\
         ◌≡◌ {{A = A}} x y = (i : 𝕀) → A [ i = 0 ↦ x | i = 1 ↦ y ]\n\
         abbrev refl {{ℓ}} : {{A : Type ℓ}} {{x : A}} → x ≡ x\nrefl {{x = x}} = λ _. x\n\
         abbrev ap {{ℓ ℓ'}} : {{A : Type ℓ}} {{B : Type ℓ'}} (f : A → B) {{x y : A}} → x ≡ y → f x ≡ f y\nap f p = λ i. f (p i)\n\
         abbrev +-zero : (n : ℕ) → n + zero ≡ n\n+-zero zero = refl\n+-zero (suc n) = ap suc (+-zero n)\n"
    );
    // (the place, its text around the faces, and how the refusal begins if it is made at the declaration's end)
    type Place = (&'static str, fn(&str) -> String, Option<&'static str>);
    let places: [Place; 6] = [
        (
            "a later member's parameter type",
            |faces| {
                format!(
                    "mutual\n  data T1 (x : F zero) : Type 0 where\n    c1 : T2 x → T1 x\n  \
                     data T2 (x : F (ign (λ i. [ {faces} ]) zero)) : Type 0 where\n    c2 : T2 x\n"
                )
            },
            None,
        ),
        // (a blank at a type with one element is given that element only at the declaration's end)
        (
            "a later member's parameter type in which something is open",
            |faces| {
                format!(
                    "mutual\n  data T1 (x : F zero) : Type 0 where\n    c1 : T2 x → T1 x\n  \
                     data T2 (x : F (ignU _ (λ i. [ {faces} ]) zero)) : Type 0 where\n    c2 : T2 x\n"
                )
            },
            Some("the kernel rejects this parameter's type (checked once"),
        ),
        (
            "an index in the line of an fcoe in a face",
            |faces| {
                format!(
                    "data E : ℕ → Type 0 where\n  ept : (n : ℕ) → E n\n  \
                     mv : (x y : ℕ) (p : (i : 𝕀) → ℕ [ i = 0 ↦ x | i = 1 ↦ y ]) (i : 𝕀) → E y\n         \
                     [ i = 0 ↦ ept y | i = 1 ↦ fcoe 0 1 (z. E (ign (λ i. [ {faces} ]) (p z))) (ept x) ]\n"
                )
            },
            None,
        ),
        (
            "an entry of rw's list that is not applied",
            |faces| {
                format!(
                    "abbrev s : (f : ℕ → ℕ) (k : ℕ) → f (k + zero) ≡ f k\n\
                     s f k = rw (+-zero, ign (λ i. [ {faces} ]) zero) refl\n"
                )
            },
            None,
        ),
        (
            "an entry of simp's list that is not applied",
            |faces| {
                format!(
                    "abbrev s : (f : ℕ → ℕ) (k : ℕ) → f (k + zero) ≡ f k\n\
                     s f k = simp (+-zero, ign (λ i. [ {faces} ]) zero) refl\n"
                )
            },
            None,
        ),
        // (`y`'s type is open until `later`'s last argument has been elaborated)
        (
            "an entry of rw's list in which something is open",
            |faces| {
                format!(
                    "abbrev s : (f : ℕ → ℕ) (k : ℕ) → f (k + zero) ≡ f k\n\
                     s f k = later (λ y. rw (+-zero, ignY y (λ i. [ {faces} ]) zero) refl) zero\n"
                )
            },
            None,
        ),
    ];
    for (place, text, at_the_end) in places {
        let (honest, bad) = (
            format!(
                "{pre}{}",
                text("i = 0 ↦ true | i = 0 ↦ ko (λ A B e j a b. vin j a (e.0 a)) true")
            ),
            format!("{pre}{}", text(KERNEL_ONLY_FACE)),
        );
        antt_terms::with_large_stack(move |_| {
            let _only = crate::tests::TheDoorLies::here();
            let c = check_file(&honest, antt_terms::StackBudget::UNLIMITED);
            let refused: Vec<_> = c.decls.iter().filter(|d| !d.errors.is_empty()).collect();
            assert!(refused.is_empty(), "{place}, honest: {refused:#?}");
            let c = check_file(&bad, antt_terms::StackBudget::UNLIMITED);
            let e = (c.decls.iter())
                .find_map(|d| d.errors.first())
                .unwrap_or_else(|| panic!("{place}: admitted, though the kernel refuses the text"));
            let said = e.message.finding();
            assert_eq!(e.kind, KERNELS_KIND, "{place}: {said}");
            assert!(said.contains(KERNELS_WORDS), "{place}: {said}");
            assert!(
                said.starts_with(at_the_end.unwrap_or("")),
                "{place}: {said}"
            );
            // (as data: the kernel's kind, and the terms of its sentence)
            let Some(crate::matter::Matter::KernelRejected(found)) = e.message.matter() else {
                panic!("{place}: {said}");
            };
            let crate::matter::kernel_rejected::Finding::RefusedByTheKernel { refused, .. } =
                &**found
            else {
                panic!("{place}: {found:?}");
            };
            let terms = (e.message.found().iter())
                .filter(|part| matches!(part, crate::message::Part::Term(_)))
                .count();
            let found_kind = crate::elab::error::ElabErrorKind::KernelRejected;
            assert_eq!(found_kind(refused.kind), KERNELS_KIND, "{place}");
            assert_eq!(refused.shows.len(), terms, "{place}: {said}");
        });
    }
}

/// An index equation at a component of an argument (`p.0 = zero`) is solved: antt opens the tuple, or the record, down to that component by itself
/// (matches §8.2).
#[test]
fn an_equation_at_a_component_of_an_argument_is_solved() {
    let src = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\
         data E : ℕ → Type 0 where\n  ez : E zero\n  es : (n : ℕ) → E n → E (suc (suc n))\n\
         whole : (p : ℕ × ℕ) → E p.0 → ℕ\nwhole p ez = zero\nwhole p (es n e) = suc n\n\
         apart : (p : ℕ × ℕ) → E p.0 → ℕ\napart (a , b) ez = zero\napart (a , b) (es n e) = suc n\n\
         blank : (p : ℕ × ℕ) → E p.1 → ℕ\nblank _ ez = zero\nblank _ (es n e) = suc n\n\
         mixed : (p : ℕ × ℕ) → E p.0 → ℕ\nmixed (a , b) ez = zero\nmixed p (es n e) = suc n\n\
         nested : (p : (ℕ × ℕ) × ℕ) → E p.0.1 → ℕ\nnested p ez = zero\nnested p (es n e) = suc n\n\
         deep : (p : (ℕ × ℕ) × ℕ) → E p.0.1 → ℕ\ndeep ((a , b) , c) ez = zero\ndeep ((a , b) , c) (es n e) = suc n\n\
         record R : Type 0 where\n  fst : ℕ\n  snd : ℕ\n\
         declared : (r : R) → E r.fst → ℕ\ndeclared r ez = zero\ndeclared r (es n e) = suc n\n\
         through : (p : R × ℕ) → E p.0.fst → ℕ\nthrough p ez = zero\nthrough p (es n e) = suc n\n\
         applied : (p : (ℕ → ℕ) × ℕ) → E (p.0 zero) → ℕ\napplied p ez = zero\napplied p (es n e) = suc n\n\
         data D : ℕ → Type 0 where\n  dc : (p : ℕ × ℕ) → D p.0\n\
         a-field : D zero → ℕ\na-field (dc p) = zero\n";
    // the argument is opened down to the component: with the tuple pattern written, in some of the clauses, in none; at a blank; nested; at a declared record's field, and
    // through one; at a field of the case's own constructor
    for name in [
        "whole", "apart", "blank", "mixed", "nested", "deep", "declared", "through", "a-field",
    ] {
        nf(src, name);
    }
    // under an application the component as a variable solves nothing
    let (kind, msg) = first_error(src, "applied");
    assert_eq!(kind, "IndexEquationNotSolved", "{msg}");
    assert!(!msg.contains("tuple pattern"), "{msg}");
}

/// A clause with a `where` block is stated like any other, also where the compiler has carried a constructor along an index equation.
#[test]
fn a_clause_with_a_where_block_is_asked_of_the_kernel() {
    for clauses in [
        "f : ℕ → ℕ → ℕ\nf zero y = LIE (h zero)\n  where\n    h : ℕ → ℕ\n    h k = y\nf (suc n) y = g\n  where\n    g : ℕ\n    g = n\n",
        "f : ℕ → ℕ → ℕ\nf zero y = h zero\n  where\n    h : ℕ → ℕ\n    h k = y\nf (suc n) y = LIE g\n  where\n    g : ℕ\n    g = n\n",
        "f : {n : ℕ} → Vec ℕ (suc (suc n)) → ℕ\nf (cons a (cons b v)) = LIE h\n  where\n    h : ℕ\n    h = b\n",
        "f : ℕ → Bool → ℕ\nf n = elim [ true ↦ LIE h | false ↦ zero ]\n  where\n    h : ℕ\n    h = n\n",
    ] {
        let text = format!(
            "{NAT}{VEC}{KERNEL_ONLY_PRE}{}",
            clauses.replace("LIE", KERNEL_ONLY_ID)
        );
        let refused = refused_in_the_clause_check(text, "f");
        assert_eq!(refused.map(|it| it.0.kind), Some(KERNELS_KIND), "{clauses}");
    }
}

/// Clause 2 is ill typed, and clause 3 is dear. The verdict is the type error's under every limit, and not the limit's, which says that nothing was found wrong.
#[test]
fn a_clauses_type_error_is_told_whatever_a_later_clause_costs() {
    let checked = |src: String, max_steps: Option<u64>| {
        antt_terms::with_large_stack(move |stack| {
            let limits = antt_terms::store::Limits::on(stack);
            let limits = max_steps.map_or(limits, |n| limits.with_max_steps(n));
            crate::session::check_file_with(&src, crate::session::CheckOptions::under(limits))
        })
    };
    let pair = "data P : Type 0 where\n  mk : ℕ → ℕ → P\n";
    let costly = format!(
        "{NAT}{pair}data Eq (A : Type 0) (a : A) : A → Type 0 where\n  rfl : Eq A a a\n\
         abbrev plus : ℕ → ℕ → ℕ\nplus zero m = m\nplus (suc n) m = suc (plus n m)\nabbrev dbl : ℕ → ℕ\ndbl n = plus n n\n\
         abbrev big : ℕ\nbig = dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (suc zero))))))))))\n\
         f : P → ℕ → ℕ → ℕ\nf (mk zero y) q zero = zero\nf (mk zero y) q (suc k) = f (mk (suc zero) zero) (λ x. x) k\n\
         f (mk (suc a) y) q zero = let e : Eq ℕ (plus big (plus big big)) (plus (plus big big) big) = rfl in zero\n\
         f (mk (suc a) y) q (suc k) = zero\n"
    );
    for max_steps in [None, Some(30_000), Some(3_000)] {
        let c = checked(costly.clone(), max_steps);
        let d = c.decls.iter().find(|d| d.name == "f").expect("f");
        assert_eq!(
            (d.errors[0].kind.name().as_str(), d.errors[0].at_a_limit()),
            ("ExpectedFunctionType", false),
            "{max_steps:?}: {:?}",
            d.errors
        );
    }
}

#[test]
fn the_bare_name_of_a_function_whose_clauses_take_implicit_arguments_alone_is_told_what_to_write() {
    // A recursive call that leaves out all its arguments is a bare name. What it leaves out is read if it is forced. If not, it counts as the
    // pattern again, so it does not descend: the refusal shows the call to write.
    let advice = |f: &str, calls: &str| {
        format!(
            "the call `{f}` is not structural⋯write the implicit argument that gets smaller at the call, set to a part of its pattern: {calls}"
        )
    };
    let rep = |call: &str| {
        format!(
            "{NAT}{VEC}rep : {{n : ℕ}} → Vec ℕ n\nrep {{n = zero}} = nil\nrep {{n = suc n}} = cons zero {call}\n"
        )
    };
    let says = |said: &str, advice: String| advice.split('⋯').all(|part| said.contains(part));
    assert_eq!(nf(&rep("rep"), "rep"), nf(&rep("(rep {n = n})"), "rep"));
    // (in what follows the name alone is handed to a function that takes its argument at any index: nothing decides what it leaves out)
    let cnt = |call: &str| {
        format!(
            "{NAT}data P : ℕ → Type 0 where\n  p : (n : ℕ) → P n\nign : {{k : ℕ}} → P k → ℕ\nign q = zero\n\
             cnt : {{n : ℕ}} → P n\ncnt {{n = zero}} = p zero\ncnt {{n = suc n}} = let u = ign {call} in p (suc n)\n"
        )
    };
    let (kind, said) = first_error(&cnt("cnt"), "cnt");
    assert_eq!(kind, "NotStructural", "{said}");
    assert!(says(&said, advice("cnt", "`cnt {n = …}`")), "{said}");
    // (what it shows is admitted)
    let written = cnt("(cnt {n = n})");
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&written, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "cnt").expect("declared");
        assert_eq!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
    });
    // each argument on which a call from that clause can descend is shown, and a brace is kept from a name that begins with `-`
    let both = format!(
        "{NAT}data W : ℕ → ℕ → Type 0 where\n  w : (a b : ℕ) → W a b\nign : {{a b : ℕ}} → W a b → ℕ\nign q = zero\nboth : {{m -n : ℕ}} → W m -n\nboth {{m = zero}} {{ -n = k}} = w zero k\nboth {{m = suc m}} {{ -n = zero}} = w (suc m) zero\nboth {{m = suc m}} {{ -n = suc k}} = let u = ign both in w (suc m) (suc k)\n"
    );
    let (kind, said) = first_error(&both, "both");
    assert_eq!(kind, "NotStructural", "{said}");
    assert!(
        says(&said, advice("both", "`both {m = …}`, or `both { -n = …}`")),
        "{said}"
    );
    // … and no other: not `{A}`, which no clause matches on, and which the clause as written does decide. (The explicit argument is one that
    // the clauses do not introduce.)
    let keep = format!(
        "{NAT}{VEC}ign : {{A : Type 0}} {{k : ℕ}} → (Vec A k → Vec A k) → ℕ\nign g = zero\nkeep : {{A : Type 0}} {{n : ℕ}} → Vec A n → Vec A n\nkeep {{n = zero}} = λ v. v\nkeep {{A}} {{n = suc n}} = let u = ign {{A = A}} keep in λ v. v\n"
    );
    let (kind, said) = first_error(&keep, "keep");
    assert_eq!(kind, "NotStructural", "{said}");
    assert!(says(&said, advice("keep", "`keep {n = …}`")), "{said}");
    assert!(!said.contains("{A = …}"), "{said}");
    // where no match stands above the name, no call can be written there at all, and nothing is advised
    let flat = format!("{NAT}{VEC}flat : {{n : ℕ}} → Vec ℕ n\nflat {{n}} = flat\n");
    let (kind, said) = first_error(&flat, "flat");
    assert_eq!(kind, "NotStructural", "{said}");
    assert!(!said.contains("write the implicit argument"), "{said}");
    // in a `mutual` block, where a call also wants a field of the right member's type, nothing is advised
    let block = "mutual\n  data A : Type 0 where\n    a0 : A\n    a1 : B → A\n  data B : Type 0 where\n    b1 : A → B\n\
         data TA : A → Type 0 where\n  ta : (a : A) → TA a\ndata TB : B → Type 0 where\n  tb : (b : B) → TB b\n\
         ign : {b : B} → TB b → A\nign x = a0\n\
         mutual\n  fa : {a : A} → TA a\n  fa {a = a0} = ta a0\n  fa {a = a1 b} = let u = ign fb in ta (a1 b)\n  fb : {b : B} → TB b\n  fb {b = b1 a} = tb (b1 a)\n";
    let (kind, said) = antt_terms::with_large_stack(move |_| {
        let c = check_file(block, antt_terms::StackBudget::UNLIMITED);
        let e = (c.decls.iter().flat_map(|d| &d.errors).next()).expect("refused");
        (e.kind.name(), e.words().into_owned())
    });
    assert_eq!(kind, "NotStructural", "{said}");
    assert!(!said.contains("write the implicit argument"), "{said}");
    // Here the match is on the explicit argument, and no call can descend on `{n}`: nothing is advised.
    let len = format!(
        "{NAT}{VEC}ign : {{k : ℕ}} → (Vec ℕ k → ℕ) → ℕ\nign g = zero\nlen : {{n : ℕ}} → Vec ℕ n → ℕ\nlen nil = zero\nlen (cons x xs) = ign len\n"
    );
    let (kind, said) = first_error(&len, "len");
    assert_eq!(kind, "NotStructural", "{said}");
    assert!(
        said.contains("the call `len` is not structural")
            && !said.contains("write the implicit argument"),
        "{said}"
    );
}

#[test]
fn a_blank_of_a_recursive_call_that_nothing_decides_is_named() {
    // `n` stands in the type of `low n p` only under `add`, whose second case only calls `add` again, and nothing is asked of `u`.
    let g = |call: &str| {
        format!(
            "{NAT}data P : ℕ → Type 0 where\n  p : (n : ℕ) → P n\nabbrev add : ℕ → ℕ → ℕ\nadd zero m = m\nadd (suc n) m = add n (suc m)\n\
             low : (n : ℕ) → P (add (suc n) zero) → P (add n zero)\nlow n q = p (add n zero)\n\
             g : {{n : ℕ}} → ℕ → P (add n zero) → P n\ng {{n = zero}} m q = p zero\ng {{n = suc n}} zero q = p (suc n)\n\
             g {{n = suc n}} (suc m) q = let u = {call} in p (suc n)\n"
        )
    };
    assert_eq!(left_open(&g("g m (low n q)"), "g"), ["g {n = ▢}"]);
    // (What is to be written has a function that is spelled like a part of the name of an operator in scope in parentheses.)
    let x = g("(x) m (low n q)")
        .replace("\ng : ", "\ninfixl 6 ◌x◌\n◌x◌ : ℕ → ℕ → ℕ\na x b = a\nx : ")
        .replace("\ng {", "\n(x) {");
    assert_eq!(left_open(&x, "x"), ["(x) {n = ▢}"]);
    assert_eq!(left_open(&g("g {n = _} m (low n q)"), "g"), ["▢"]);
    // (what it shows is admitted)
    let written = g("g {n = n} m (low n q)");
    antt_terms::with_large_stack(move |_| {
        let c = check_file(&written, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "g").expect("declared");
        assert_eq!(d.status, crate::session::Status::Admitted, "{:?}", d.errors);
    });
}

/// `k` arguments of a family whose second constructor has a declared record's value for its own index, each matched in turn: the first `j` by `dx` and the next by `cx`,
/// for each `j`. Rule 2 cannot give an index variable such a value, so each of the matches goes by index equations.
fn a_row_of_matches_by_equations(k: usize) -> String {
    let each = |n: usize, f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<String>();
    let clauses = each(k + 1, &|j| {
        let last = match j < k {
            true => format!("(cx a{j} b{j}) {}", "_ ".repeat(k - j - 1)),
            false => String::new(),
        };
        format!(
            "test {}{}{last}= zero\n",
            "_ ".repeat(k),
            each(j, &|i| format!("(dx m{i}) "))
        )
    });
    format!(
        "{NAT}record R2 : Type 0 where\n  x : ℕ\n  y : ℕ\n\n\
         data DX : R2 → Type 0 where\n  dx : {{w : R2}} → ℕ → DX w\n  cx : (a b : ℕ) → DX (record {{ x = a ; y = b }})\n\n\
         test : {}→ {}ℕ\n{clauses}",
        each(k, &|i| format!("(p{i} : R2) ")),
        each(k, &|i| format!("DX p{i} → ")),
    )
}

/// That a match goes by index equations is settled before any of its cases is entered. Were it found out at `cx`, in the second case, the match would be planned
/// again, and with it the first case and every match beneath that: twice the steps for each argument more.
#[test]
fn a_row_of_matches_that_go_by_equations_is_planned_once() {
    let steps = |k| {
        antt_terms::with_large_stack(move |_| {
            let text = a_row_of_matches_by_equations(k);
            let c = check_file(&text, antt_terms::StackBudget::UNLIMITED);
            let test = c.decls.iter().find(|d| d.name == "test").expect("test");
            assert_eq!(
                test.status,
                crate::session::Status::Admitted,
                "{:?}",
                test.errors
            );
            test.steps.elaboration
        })
    };
    let (small, large) = (steps(8), steps(12));
    assert!(
        large < small * 4,
        "8 arguments took {small} elaboration steps, 12 took {large}: more than 4 times"
    );
}

/// The goal `Holds (naught n b)` names `n` and `b : Fin n` and depends on neither. The `elim` is admitted at it as at the goal spelled `Holds zero`.
#[test]
fn an_elim_whose_goal_only_names_an_entry_over_the_index_is_admitted() {
    let of = |goal: &str| {
        let src = format!(
            "{NAT}data Fin : ℕ → Type 0 where\n  fz : {{n : ℕ}} → Fin (suc n)\n  fs : {{n : ℕ}} → Fin n → Fin (suc n)\n\
             data Holds : ℕ → Type 0 where\n  holds : (n : ℕ) → Holds n\n\
             data At (a : ℕ) : ℕ → Type 0 where\n  at : (m : ℕ) → At a m\n\
             abbrev naught : (m : ℕ) → Fin m → ℕ\nnaught m b = zero\n\
             g : (n : ℕ) (b : Fin n) → At zero n → Holds ({goal})\n\
             g n b v = elim v [ at m ↦ holds zero ]\n"
        );
        let c = check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "g").expect("g");
        assert_eq!(
            d.status,
            crate::session::Status::Admitted,
            "{goal}: {:?}",
            d.errors
        );
    };
    of("zero");
    of("naught n b");
}

/// From a text: a mismatch of two short names leads with them, and what they compute to follows. The message on one line keeps its order.
#[test]
fn a_mismatch_of_two_short_names_leads_with_them() {
    let arrows = "ℕ → ".repeat(30);
    let src = format!(
        "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev Lft : Type 0\nLft = {arrows}ℕ\n\nabbrev Toks : Type 0\nToks = (ℕ → ℕ) → {arrows}ℕ\n\n\
         wrong : Lft → Toks\nwrong x = x\n"
    );
    let (lines, words) = antt_terms::with_large_stack(move |_| {
        let c = crate::session::check_file(&src, antt_terms::StackBudget::UNLIMITED);
        let d = c.decls.iter().find(|d| d.name == "wrong").expect("wrong");
        let e = d.errors.first().expect("a refusal");
        (e.lines(40), e.words().into_owned())
    });
    assert!(
        lines[0].starts_with("expected type `Toks`, but this has type `Lft`"),
        "{lines:?}"
    );
    assert!(
        lines[1]
            .trim_start()
            .starts_with("computed as far as they go, the two types "),
        "{lines:?}"
    );
    assert!(
        words.starts_with("computed as far as they go, the two types "),
        "{words}"
    );
}
