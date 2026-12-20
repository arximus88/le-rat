// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! The specification's own run texts for section 11, as far as the model's reader takes them
//! (harness/terms/fx; each is named as it is there). For a text that the rules admit: the clauses are
//! compiled; each clause is then stated of the compiler's term (`stated`), and the compiler's term is stated
//! equal, at open arguments, to the term that was written by hand by the rules and that antt's kernel
//! admits (`agree`). Every statement must hold by conversion. For a text that the rules refuse: the
//! refusal's variant.
//!
//! The texts are as they stand in the harness, less their `use` lines; but where a fixture's files stand in
//! a `mod _ (…) where`, they are read as one text in which it is opened once, so that they share its
//! variables, and a name is not applied to them again.

use std::rc::Rc;

use crate::model::read::{Program, Serve};
use crate::model::{M, Model, Span};
use crate::text::Function;
use crate::why::{Ended, Why};
use crate::{rec, tree};

fn refusal(why: &Why<M>) -> &'static str {
    match why {
        Why::ParametersInTheReach { .. } => "ParametersInTheReach",
        Why::IndexLeaf { .. } => "IndexLeaf",
        Why::NotStructural { .. } => "NotStructural",
        _ => "another refusal",
    }
}

/// Reads the files in turn. It gives how many statements were read, or what went wrong: a refusal's
/// variant, the reader's own words, or the statements that do not hold.
fn run(files: &[&str]) -> Result<usize, String> {
    let mut p = Program::new();
    let serve: Serve = Rc::new(rec::serve);
    let mut compile = |m: &mut Model, f: &Function<M>| {
        let made = tree::compile(m, f).map_err(|ended| match ended {
            Ended::Refused(failed) => refusal(&failed.into_parts().0).to_owned(),
            Ended::Stopped(_) => "a stop".to_owned(),
        })?;
        assert!(
            m.unbound(&made).is_empty(),
            "an emitted term names a binder that nothing above it binds"
        );
        Ok(made)
    };
    p.compile_block = Some(Rc::new(|m, block| {
        let made = tree::compile_block(m, block).map_err(|ended| match ended {
            Ended::Refused(failed) => failed.into_parts().0.name().to_owned(),
            Ended::Stopped(_) => "a stop".to_owned(),
        })?;
        for term in &made {
            assert!(
                m.unbound(term).is_empty(),
                "an emitted term names a binder that nothing above it binds"
            );
        }
        Ok(made)
    }));
    for file in files {
        p.read(file, &serve, &mut compile)?;
    }
    let fail: Vec<&str> = (p.statements.iter().filter(|s| !s.1))
        .map(|s| s.0.as_str())
        .collect();
    if fail.is_empty() {
        Ok(p.statements.len())
    } else {
        Err(format!("these do not hold: {}", fail.join(" ")))
    }
}

#[test]
fn the_compilers_term_converts_with_the_term_written_by_hand() {
    let mut wrong = Vec::new();
    for (name, files) in ADMITTED {
        match run(files) {
            Ok(statements) if statements >= 3 => {}
            Ok(statements) => wrong.push(format!("{name}: {statements} statements")),
            Err(why) => wrong.push(format!("{name}: {why}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn what_the_rules_refuse_is_refused_by_its_own_premise() {
    for (name, why, files) in REFUSED {
        assert_eq!(run(files), Err((*why).to_owned()), "{name}");
    }
}

const ADMITTED: &[(&str, &[&str])] = &[
    (
        "B.N2l",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev pub plus : ℕ → ℕ → ℕ
plus x y = (elim x as (λ _. ℕ → ℕ) [ zero ↦ λ n. n | suc (m → h) ↦ λ n. suc (h n) ]) y"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub f : ℕ → ℕ → ℕ
f x zero = zero
f zero (suc n) = f zero n
f (suc m) (suc n) = plus (f m (suc n)) (f (suc m) n)"##,
            r##"abbrev pub f·hand : ℕ → ℕ → ℕ
f·hand x₁ x₂ = (elim x₂ as (λ _. (x° : ℕ) → ℕ)
  [ zero ↦ λ x°. zero
  | suc (n → h) ↦ λ x°. elim x° as (λ _. ℕ)
      [ zero ↦ h zero
      | suc (m → k) ↦ plus k (h (suc m)) ] ]) x₁
-- the clauses, stated of the hand-written term
abbrev c-1 : (x : ℕ) → Id ℕ (f·hand x zero) zero
c-1 x = refl
abbrev c-2 : (n : ℕ) → Id ℕ (f·hand zero (suc n)) (f·hand zero n)
c-2 n = refl
abbrev c-3 : (m n : ℕ) → Id ℕ (f·hand (suc m) (suc n)) (plus (f·hand m (suc n)) (f·hand (suc m) n))
c-3 m n = refl"##,
            r##"abbrev c-1 : (x : ℕ) → Id ℕ (f x zero) zero
c-1 x = refl
abbrev c-2 : (n : ℕ) → Id ℕ (f zero (suc n)) (f zero n)
c-2 n = refl
abbrev c-3 : (m n : ℕ) → Id ℕ (f (suc m) (suc n)) (plus (f m (suc n)) (f (suc m) n))
c-3 m n = refl"##,
            r##"agree : (x₁ x₂ : ℕ) → Id ℕ (f x₁ x₂) (f·hand x₁ x₂)
agree x₁ x₂ = refl"##,
        ],
    ),
    (
        "B.N2",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev pub plus : ℕ → ℕ → ℕ
plus x y = (elim x as (λ _. ℕ → ℕ) [ zero ↦ λ n. n | suc (m → h) ↦ λ n. suc (h n) ]) y"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub f : ℕ → ℕ → ℕ
f x zero = zero
f zero (suc n) = f zero n
f (suc m) (suc n) = plus (f m (suc n)) (f (suc m) n)"##,
            r##"abbrev pub f·hand : ℕ → ℕ → ℕ
f·hand x₁ x₂ = (elim x₂ as (λ _. (x° : ℕ) → ℕ)
  [ zero ↦ λ x°. zero
  | suc (n → h) ↦ λ x°. elim x° as (λ _. ℕ)
      [ zero ↦ h zero
      | suc (m → k) ↦ plus k (h (suc m)) ] ]) x₁
-- the clauses, stated of the hand-written term
abbrev c-1 : (x : ℕ) → Id ℕ (f·hand x zero) zero
c-1 x = refl
abbrev c-2 : (n : ℕ) → Id ℕ (f·hand zero (suc n)) (f·hand zero n)
c-2 n = refl
abbrev c-3 : (m n : ℕ) → Id ℕ (f·hand (suc m) (suc n)) (plus (f·hand m (suc n)) (f·hand (suc m) n))
c-3 m n = refl"##,
            r##"abbrev c-1 : (x : ℕ) → Id ℕ (f x zero) zero
c-1 x = refl
abbrev c-2 : (n : ℕ) → Id ℕ (f zero (suc n)) (f zero n)
c-2 n = refl
abbrev c-3 : (m n : ℕ) → Id ℕ (f (suc m) (suc n)) (plus (f m (suc n)) (f (suc m) n))
c-3 m n = refl"##,
            r##"agree : (x₁ x₂ : ℕ) → Id ℕ (f x₁ x₂) (f·hand x₁ x₂)
agree x₁ x₂ = refl"##,
        ],
    ),
    (
        "B.P1",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data D (x : ℕ) : Type 0 where
  dz : D x
  ds : D x → D x"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub f : (x : ℕ) → D x → ℕ
f x (ds v) = f x v
f zero dz = zero
f (suc m) dz = f m dz"##,
            r##"abbrev pub f·hand : (x : ℕ) → D x → ℕ
f·hand x₁ x₂ = elim x₂ as (λ _. ℕ)
  [ dz ↦ elim x₁ as (λ _. ℕ) [ zero ↦ zero | suc (m → k) ↦ k ]
  | ds (v → h) ↦ h ]
-- the clauses, stated of the hand-written term
abbrev c-1 : (x : ℕ) (v : D x) → Id ℕ (f·hand x (ds v)) (f·hand x v)
c-1 x v = refl
abbrev c-2 : Id ℕ (f·hand zero dz) zero
c-2 = refl
abbrev c-3 : (m : ℕ) → Id ℕ (f·hand (suc m) dz) (f·hand m dz)
c-3 m = refl"##,
            r##"abbrev c-1 : (x : ℕ) (v : D x) → Id ℕ (f x (ds v)) (f x v)
c-1 x v = refl
abbrev c-2 : Id ℕ (f zero dz) zero
c-2 = refl
abbrev c-3 : (m : ℕ) → Id ℕ (f (suc m) dz) (f m dz)
c-3 m = refl"##,
            r##"agree : (x : ℕ) (d : D x) → Id ℕ (f x d) (f·hand x d)
agree x d = refl"##,
        ],
    ),
    (
        "B.B3l",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Vec (A : Type 0) : ℕ → Type 0 where
  nil  : Vec A zero
  cons : (n : ℕ) → A → Vec A n → Vec A (suc n)"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub last : (A : Type 0) (n : ℕ) → Vec A (suc n) → A
last A _ (cons _ a nil) = a
last A _ (cons _ a (cons k b u)) = last A k (cons k b u)"##,
            r##"-- 'last', turned: of a field and a bare copy the COPY is solved (n° ≔ m; a, t, h stay); the inner split's m ≔ suc k is a step at no copy and binds a, b, u, h again
abbrev pub last·hand : (A : Type 0) (n : ℕ) → Vec A (suc n) → A
last·hand A n x = (elim x as (λ y x'. (n° : ℕ) (q : Id ℕ y (suc n°)) → A)
  [ nil ↦ λ n° q. ℕ.no_confusion {0} A zero (suc n°) q
  | cons m a (t → h) ↦ λ n° q. ℕ.no_confusion {0} A (suc m) (suc n°) q (λ q₁ α.
      J' (Id ℕ (suc m) (suc n°)) (ℕ.ap_suc m n° q₁) (λ e' _. A)
        (J ℕ m (λ n₁ _. A)
          ((elim t as (λ y t'. (q₂ : Id ℕ y m) (h₁ : (n¹ : ℕ) → Id ℕ m (suc n¹) → A) → A)
             [ nil ↦ λ q₂ h₁. J ℕ zero (λ m' _. (a₁ : A) (h₂ : (n¹ : ℕ) → Id ℕ m' (suc n¹) → A) → A) (λ a₁ h₂. a₁) m q₂ a h₁
             | cons k b u ↦ λ q₂ h₁. J ℕ (suc k) (λ m' _. (a₁ : A) (b₁ : A) (u₁ : Vec A k) (h₂ : (n¹ : ℕ) → Id ℕ m' (suc n¹) → A) → A) (λ a₁ b₁ u₁ h₂. h₂ k refl) m q₂ a b u h₁ ]) refl h)
          n° q₁)
        q α) ]) n refl
-- the clauses, stated of the hand-written term
abbrev cl-1 : (A : Type 0) (a : A) → Id A (last·hand A zero (cons zero a nil)) a
cl-1 A a = refl
abbrev cl-2 : (A : Type 0) (k : ℕ) (a b : A) (u : Vec A k) → Id A (last·hand A (suc k) (cons (suc k) a (cons k b u))) (last·hand A k (cons k b u))
cl-2 A k a b u = refl"##,
            r##"abbrev cl-1 : (A : Type 0) (a : A) → Id A (last A zero (cons zero a nil)) a
cl-1 A a = refl
abbrev cl-2 : (A : Type 0) (k : ℕ) (a b : A) (u : Vec A k) → Id A (last A (suc k) (cons (suc k) a (cons k b u))) (last A k (cons k b u))
cl-2 A k a b u = refl"##,
            r##"abbrev agree : (A : Type 0) (n : ℕ) (x : Vec A (suc n)) → Id A (last A n x) (last·hand A n x)
agree A n x = refl"##,
        ],
    ),
    (
        "B.R3l.g-field-over-a-copy",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data L : ℕ → Type 0 where
  l0 : (n : ℕ) → L n
  l1 : (n : ℕ) → L (suc n) → L (suc (suc n))"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub g : (c : ℕ) → L (suc c) → ℕ
g _ (l0 _) = zero
g _ (l1 k t) = suc (g k t)"##,
            r##"abbrev pub g·hand : (c : ℕ) → L (suc c) → ℕ
g·hand c x = (elim x as (λ y x'. (c° : ℕ) (q : Id ℕ y (suc c°)) → ℕ)
  [ l0 k ↦ λ c° q. J' ℕ (suc c°) (λ k' q'. ℕ) zero k q
  | l1 k (t → h) ↦ λ c° q. ℕ.no_confusion {0} ℕ (suc (suc k)) (suc c°) q (λ q'' α.
        J' (Id ℕ (suc (suc k)) (suc c°)) (ℕ.ap_suc (suc k) c° q'') (λ e' _. ℕ)
          (J ℕ (suc k) (λ c₁ q'. ℕ) (suc (h k refl)) c° q'') q α) ]) c refl
-- the clauses, stated of the hand-written term
abbrev cl-1 : (c : ℕ) → Id ℕ (g·hand c (l0 (suc c))) zero
cl-1 c = refl
abbrev cl-2 : (k : ℕ) (t : L (suc k)) → Id ℕ (g·hand (suc k) (l1 k t)) (suc (g·hand k t))
cl-2 k t = refl"##,
            r##"abbrev cl-1 : (c : ℕ) → Id ℕ (g c (l0 (suc c))) zero
cl-1 c = refl
abbrev cl-2 : (k : ℕ) (t : L (suc k)) → Id ℕ (g (suc k) (l1 k t)) (suc (g k t))
cl-2 k t = refl"##,
            r##"agree : (c : ℕ) (x : L (suc c)) → Id ℕ (g c x) (g·hand c x)
agree c x = refl"##,
        ],
    ),
    (
        "B.R3l.sd-binder-at-a-copy-after-field",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Le2 : ℕ → ℕ → Type 0 where
  lr : (n : ℕ) → Le2 n n
  ls : (n m : ℕ) → Le2 n m → Le2 n (suc m)"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub sd : (a c : ℕ) → Le2 (suc a) c → Le2 a c
sd a _ (lr _) = ls a a (lr a)
sd a _ (ls _ m l) = ls a m (sd a m l)"##,
            r##"abbrev pub sd·hand : (a c : ℕ) → Le2 (suc a) c → Le2 a c
sd·hand a c x = (elim x as (λ y1 y2 x'. (a° c° : ℕ) (q1 : Id ℕ y1 (suc a°)) (q2 : Id ℕ y2 c°) → Le2 a° c°)
  [ lr n ↦ λ a° c° q1 q2. J' ℕ (suc a°) (λ n' q'. (q2' : Id ℕ n' c°) → Le2 a° c°) (λ q2'. J ℕ (suc a°) (λ c₁ _. Le2 a° c₁) (ls a° a° (lr a°)) c° q2') n q1 q2
  | ls n m (l → h) ↦ λ a° c° q1 q2. J' ℕ (suc a°) (λ n' q'. (m' : ℕ) (l' : Le2 n' m') (h' : (a¹ c¹ : ℕ) (r1 : Id ℕ n' (suc a¹)) (r2 : Id ℕ m' c¹) → Le2 a¹ c¹) (q2' : Id ℕ (suc m') c°) → Le2 a° c°)
        (λ m' l' h' q2'. J ℕ (suc m') (λ c₁ _. (l'' : Le2 (suc a°) m') (h'' : (a¹ c¹ : ℕ) (r1 : Id ℕ (suc a°) (suc a¹)) (r2 : Id ℕ m' c¹) → Le2 a¹ c¹) → Le2 a° c₁)
           (λ l'' h''. ls a° m' (h'' a° m' refl refl)) c° q2' l' h') n q1 m l h q2 ]) a c refl refl
-- the clauses, stated of the hand-written term
abbrev cl-1 : (a : ℕ) → Id (Le2 a (suc a)) (sd·hand a (suc a) (lr (suc a))) (ls a a (lr a))
cl-1 a = refl
abbrev cl-2 : (a m : ℕ) (l : Le2 (suc a) m) → Id (Le2 a (suc m)) (sd·hand a (suc m) (ls (suc a) m l)) (ls a m (sd·hand a m l))
cl-2 a m l = refl"##,
            r##"abbrev cl-1 : (a : ℕ) → Id (Le2 a (suc a)) (sd a (suc a) (lr (suc a))) (ls a a (lr a))
cl-1 a = refl
abbrev cl-2 : (a m : ℕ) (l : Le2 (suc a) m) → Id (Le2 a (suc m)) (sd a (suc m) (ls (suc a) m l)) (ls a m (sd a m l))
cl-2 a m l = refl"##,
            r##"agree : (a c : ℕ) (x : Le2 (suc a) c) → Id (Le2 a c) (sd a c x) (sd·hand a c x)
agree a c x = refl"##,
        ],
    ),
    (
        "H.E6l-rec-at-suc-depth-two",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Vec (A : Type 0) : ℕ → Type 0 where
  nil  : Vec A zero
  cons : (n : ℕ) → A → Vec A n → Vec A (suc n)"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"mod _ (A : Type 0) where
  abbrev pub gl : (n : ℕ) → Vec A (suc n) → ℕ
  gl _ (cons _ a nil) = zero
  gl _ (cons _ a (cons _ b nil)) = zero
  gl _ (cons _ a (cons _ b (cons j c w))) = suc (gl j (cons j c w))
  -- spec-b-texts/L/E6l, brought to the present form on (b) by hn-terms: Refute and Heads of the first plain split at Π Ξ. G with Ξ = H₂, applied to H₂ (7.0, 7.4, 7.7)
  abbrev P : (y : ℕ) → Vec A y → Type 0
  P y x = (n° : ℕ) → Id ℕ y (suc n°) → ℕ
  abbrev Bl : (y : ℕ) → Vec A y → Type 0
  Bl y x = Vec.Below {0} A P y x
  abbrev pub gl·hand : (n : ℕ) → Vec A (suc n) → ℕ
  gl·hand n v = Vec.rec_below {0} A P (λ y x H n° q.
    J' ℕ (suc n°) (λ y₁ _. (x₁ : Vec A y₁) (H₁ : Bl y₁ x₁) → ℕ)
      (λ x₁ H₁. (elim x₁ as (λ y₂ x₂. (q₁ : Id ℕ y₂ (suc n°)) (H₂ : Bl (suc n°) (J ℕ y₂ (λ k _. Vec A k) x₂ (suc n°) q₁)) → ℕ)
        [ nil ↦ λ q₁ H₂. ℕ.no_confusion {0} ((H₃ : Bl (suc n°) (J ℕ zero (λ k _. Vec A k) nil (suc n°) q₁)) → ℕ) zero (suc n°) q₁ H₂
        | cons m a t ↦ λ q₁ H₂. ℕ.no_confusion {0} ((H₃ : Bl (suc n°) (J ℕ (suc m) (λ k _. Vec A k) (cons m a t) (suc n°) q₁)) → ℕ) (suc m) (suc n°) q₁ (λ q₂ α.
            J' (Id ℕ (suc m) (suc n°)) (ℕ.ap_suc m n° q₂) (λ e' _. (H₃ : Bl (suc n°) (J ℕ (suc m) (λ k _. Vec A k) (cons m a t) (suc n°) e')) → ℕ)
              (λ H₃. J' ℕ n° (λ m' q₂'. (a₁ : A) (t₁ : Vec A m') (H₄ : Bl (suc n°) (J ℕ (suc m') (λ k _. Vec A k) (cons m' a₁ t₁) (suc n°) (ℕ.ap_suc m' n° q₂'))) → ℕ)
                  (λ a₁ t₁ H₄. (elim t₁ as (λ y₃ t₃. (q₃ : Id ℕ y₃ n°) (H₅ : Bl (suc n°) (cons n° a₁ (J ℕ y₃ (λ k _. Vec A k) t₃ n° q₃))) → ℕ)
                     [ nil ↦ λ q₃ H₅. J ℕ zero (λ n₁ q₃'. (a₂ : A) (H₆ : Bl (suc n₁) (cons n₁ a₂ (J ℕ zero (λ k' _. Vec A k') nil n₁ q₃'))) → ℕ) (λ a₂ H₆. zero) n° q₃ a₁ H₅
                     | cons k b u ↦ λ q₃ H₅. J ℕ (suc k) (λ n₁ q₃'. (a₂ : A) (b₂ : A) (u₁ : Vec A k) (H₆ : Bl (suc n₁) (cons n₁ a₂ (J ℕ (suc k) (λ k' _. Vec A k') (cons k b₂ u₁) n₁ q₃'))) → ℕ)
                         (λ a₂ b₂ u₁ H₆. (elim u₁ as (λ y₄ u₄. (q₄ : Id ℕ y₄ k) (H₇ : Bl (suc (suc k)) (cons (suc k) a₂ (cons k b₂ (J ℕ y₄ (λ k' _. Vec A k') u₄ k q₄)))) → ℕ)
                            [ nil ↦ λ q₄ H₇. J ℕ zero (λ k₁ q₄'. (a₃ : A) (b₃ : A) (H₈ : Bl (suc (suc k₁)) (cons (suc k₁) a₃ (cons k₁ b₃ (J ℕ zero (λ k' _. Vec A k') nil k₁ q₄')))) → ℕ) (λ a₃ b₃ H₈. zero) k q₄ a₂ b₂ H₇
                            | cons j c w ↦ λ q₄ H₇. J ℕ (suc j) (λ k₁ q₄'. (a₃ : A) (b₃ : A) (c₁ : A) (w₁ : Vec A j) (H₈ : Bl (suc (suc k₁)) (cons (suc k₁) a₃ (cons k₁ b₃ (J ℕ (suc j) (λ k' _. Vec A k') (cons j c₁ w₁) k₁ q₄')))) → ℕ)
                                (λ a₃ b₃ c₁ w₁ H₈. suc (H₈.1.0 j refl)) k q₄ a₂ b₂ c w H₇ ]) refl H₆)
                         n° q₃ a₁ b u H₅ ]) refl H₄)
                  m q₂ a t H₃)
              q₁ α) H₂ ]) refl H₁)
      y q x H) (suc n) v n refl
  -- the clauses, stated of the hand-written term
  abbrev cl-1 : (a : A) → Id ℕ (gl·hand zero (cons zero a nil)) zero
  cl-1 a = refl
  abbrev cl-2 : (a b : A) → Id ℕ (gl·hand (suc zero) (cons (suc zero) a (cons zero b nil))) zero
  cl-2 a b = refl
  abbrev cl-3 : (j : ℕ) (a b c : A) (w : Vec A j) → Id ℕ (gl·hand (suc (suc j)) (cons (suc (suc j)) a (cons (suc j) b (cons j c w)))) (suc (gl·hand j (cons j c w)))
  cl-3 j a b c w = refl
  -- the clauses, stated of the compiler's term
  abbrev cl-1 : (a : A) → Id ℕ (gl zero (cons zero a nil)) zero
  cl-1 a = refl
  abbrev cl-2 : (a b : A) → Id ℕ (gl (suc zero) (cons (suc zero) a (cons zero b nil))) zero
  cl-2 a b = refl
  abbrev cl-3 : (j : ℕ) (a b c : A) (w : Vec A j) → Id ℕ (gl (suc (suc j)) (cons (suc (suc j)) a (cons (suc j) b (cons j c w)))) (suc (gl j (cons j c w)))
  cl-3 j a b c w = refl
  agree : (n : ℕ) (v : Vec A (suc n)) → Id ℕ (gl n v) (gl·hand n v)
  agree n v = refl"##,
        ],
    ),
    (
        "att-law2.NI-ind-in-ind",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data L : ℕ → Type 0 where
  l0 : (k : ℕ) → L k
  l1 : (k : ℕ) → L k → L k"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub f : (c n : ℕ) → L (suc c) → ℕ
f c zero (l0 k) = k
f c zero (l1 k t) = suc (f c zero t)
f c (suc m) (l0 k) = f (suc c) m (l0 (suc k))
f c (suc m) (l1 k t) = f c (suc m) t"##,
            r##"abbrev pub f·hand : (c n : ℕ) → L (suc c) → ℕ
f·hand c n d = (elim n as (λ _. (c° : ℕ) (d° : L (suc c°)) → ℕ)
  [ zero ↦ λ c° d°. (elim d° as (λ y d'. (c₂ : ℕ) (q : Id ℕ y (suc c₂)) → ℕ)
      [ l0 k ↦ λ c₂ q. J' ℕ (suc c₂) (λ k' _. ℕ) (suc c₂) k q
      | l1 k (t → h₂) ↦ λ c₂ q. J' ℕ (suc c₂) (λ k' _. (t' : L k') (h₂' : (c₃ : ℕ) (q₃ : Id ℕ k' (suc c₃)) → ℕ) → ℕ) (λ t' h₂'. suc (h₂' c₂ refl)) k q t h₂ ]) c° refl
  | suc (m → h) ↦ λ c° d°. (elim d° as (λ y d'. (c₂ : ℕ) (q : Id ℕ y (suc c₂)) → ℕ)
      [ l0 k ↦ λ c₂ q. J' ℕ (suc c₂) (λ k' _. ℕ) (h (suc c₂) (l0 (suc (suc c₂)))) k q
      | l1 k (t → h₂) ↦ λ c₂ q. J' ℕ (suc c₂) (λ k' _. (t' : L k') (h₂' : (c₃ : ℕ) (q₃ : Id ℕ k' (suc c₃)) → ℕ) → ℕ) (λ t' h₂'. h₂' c₂ refl) k q t h₂ ]) c° refl ]) c d
-- the clauses, stated of the hand-written term
abbrev c1 : (c : ℕ) → Id ℕ (f·hand c zero (l0 (suc c))) (suc c)
c1 c = refl
abbrev c2 : (c : ℕ) (t : L (suc c)) → Id ℕ (f·hand c zero (l1 (suc c) t)) (suc (f·hand c zero t))
c2 c t = refl
abbrev c3 : (c m : ℕ) → Id ℕ (f·hand c (suc m) (l0 (suc c))) (f·hand (suc c) m (l0 (suc (suc c))))
c3 c m = refl
abbrev c4 : (c m : ℕ) (t : L (suc c)) → Id ℕ (f·hand c (suc m) (l1 (suc c) t)) (f·hand c (suc m) t)
c4 c m t = refl"##,
            r##"abbrev c1 : (c : ℕ) → Id ℕ (f c zero (l0 (suc c))) (suc c)
c1 c = refl
abbrev c2 : (c : ℕ) (t : L (suc c)) → Id ℕ (f c zero (l1 (suc c) t)) (suc (f c zero t))
c2 c t = refl
abbrev c3 : (c m : ℕ) → Id ℕ (f c (suc m) (l0 (suc c))) (f (suc c) m (l0 (suc (suc c))))
c3 c m = refl
abbrev c4 : (c m : ℕ) (t : L (suc c)) → Id ℕ (f c (suc m) (l1 (suc c) t)) (f c (suc m) t)
c4 c m t = refl"##,
            r##"agree : (c n : ℕ) (d : L (suc c)) → Id ℕ (f c n d) (f·hand c n d)
agree c n d = refl"##,
        ],
    ),
    (
        "att-law2.NR-rec-in-ind",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data L : ℕ → Type 0 where
  l0 : (k : ℕ) → L k
  l1 : (k : ℕ) → L k → L k"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub g : (c n : ℕ) → L (suc c) → ℕ
g c zero d = zero
g c (suc m) (l0 k) = g (suc c) m (l0 (suc k))
g c (suc m) (l1 k (l0 j)) = k
g c (suc m) (l1 k (l1 j t)) = g c (suc m) t"##,
            r##"abbrev P : (y : ℕ) → L y → Type 0
P y x = (c° : ℕ) → Id ℕ y (suc c°) → ℕ
abbrev Bl : (y : ℕ) → L y → Type 0
Bl y x = L.Below {0} P y x
abbrev pub g·hand : (c n : ℕ) → L (suc c) → ℕ
g·hand c n d = (elim n as (λ _. (c° : ℕ) (d° : L (suc c°)) → ℕ)
  [ zero ↦ λ c° d°. zero
  | suc (m → h) ↦ λ c° d°. L.rec_below {0} P (λ y d' H c₂ q.
      J' ℕ (suc c₂) (λ y₁ _. (d₁ : L y₁) (H₁ : Bl y₁ d₁) → ℕ)
        (λ d₁ H₁. (elim d₁ as (λ y₂ d₂. (q₁ : Id ℕ y₂ (suc c₂)) (H₂ : Bl (suc c₂) (J ℕ y₂ (λ k _. L k) d₂ (suc c₂) q₁)) → ℕ)
           [ l0 k ↦ λ q₁ H₂. J' ℕ (suc c₂) (λ k' q'. (H₃ : Bl (suc c₂) (J ℕ k' (λ k'' _. L k'') (l0 k') (suc c₂) q')) → ℕ) (λ H₃. h (suc c₂) (l0 (suc (suc c₂)))) k q₁ H₂
           | l1 k t ↦ λ q₁ H₂. J' ℕ (suc c₂) (λ k' q'. (t₁ : L k') (H₃ : Bl (suc c₂) (J ℕ k' (λ k'' _. L k'') (l1 k' t₁) (suc c₂) q')) → ℕ)
               (λ t₁ H₃. (elim t₁ as (λ y₃ t₃. (q₃ : Id ℕ y₃ (suc c₂)) (H₄ : Bl (suc c₂) (l1 (suc c₂) (J ℕ y₃ (λ k _. L k) t₃ (suc c₂) q₃))) → ℕ)
                  [ l0 j ↦ λ q₃ H₄. J' ℕ (suc c₂) (λ j' q'. (H₅ : Bl (suc c₂) (l1 (suc c₂) (J ℕ j' (λ k _. L k) (l0 j') (suc c₂) q'))) → ℕ) (λ H₅. suc c₂) j q₃ H₄
                  | l1 j t₂ ↦ λ q₃ H₄. J' ℕ (suc c₂) (λ j' q'. (t₄ : L j') (H₅ : Bl (suc c₂) (l1 (suc c₂) (J ℕ j' (λ k _. L k) (l1 j' t₄) (suc c₂) q'))) → ℕ) (λ t₄ H₅. H₅.1.0 c₂ refl) j q₃ t₂ H₄ ]) refl H₃)
               k q₁ t H₂ ]) refl H₁)
        y q d' H) (suc c°) d° c° refl ]) c d
-- the clauses, stated of the hand-written term
abbrev c1 : (c : ℕ) (d : L (suc c)) → Id ℕ (g·hand c zero d) zero
c1 c d = refl
abbrev c2 : (c m : ℕ) → Id ℕ (g·hand c (suc m) (l0 (suc c))) (g·hand (suc c) m (l0 (suc (suc c))))
c2 c m = refl
abbrev c3 : (c m : ℕ) → Id ℕ (g·hand c (suc m) (l1 (suc c) (l0 (suc c)))) (suc c)
c3 c m = refl
abbrev c4 : (c m : ℕ) (t : L (suc c)) → Id ℕ (g·hand c (suc m) (l1 (suc c) (l1 (suc c) t))) (g·hand c (suc m) t)
c4 c m t = refl"##,
            r##"abbrev c1 : (c : ℕ) (d : L (suc c)) → Id ℕ (g c zero d) zero
c1 c d = refl
abbrev c2 : (c m : ℕ) → Id ℕ (g c (suc m) (l0 (suc c))) (g (suc c) m (l0 (suc (suc c))))
c2 c m = refl
abbrev c3 : (c m : ℕ) → Id ℕ (g c (suc m) (l1 (suc c) (l0 (suc c)))) (suc c)
c3 c m = refl
abbrev c4 : (c m : ℕ) (t : L (suc c)) → Id ℕ (g c (suc m) (l1 (suc c) (l1 (suc c) t))) (g c (suc m) t)
c4 c m t = refl"##,
            r##"agree : (c n : ℕ) (d : L (suc c)) → Id ℕ (g c n d) (g·hand c n d)
agree c n d = refl"##,
        ],
    ),
    (
        "walk4.Vhyp-term",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data D2 : ℕ → Type 0 where
  d0 : (m : ℕ) → D2 m
  d1 : (m : ℕ) → D2 m → D2 m"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub fh : (k : ℕ) → D2 k → ℕ
fh zero d = zero
fh (suc n) (d0 _) = fh n (d0 n)
fh (suc n) (d1 _ t) = fh (suc n) t"##,
            r##"abbrev pub fh·hand : (k : ℕ) → D2 k → ℕ
fh·hand k d = (elim k as (λ x'. (d° : D2 x') → ℕ)
  [ zero ↦ λ d°. zero
  | suc (n → h) ↦ λ d°. (elim d° as (λ i _. (n° : ℕ) (h° : D2 n° → ℕ) (q : Id ℕ i (suc n°)) → ℕ)
      [ d0 m ↦ λ n° h° q. J' ℕ (suc n°) (λ m' _. ℕ) (h° (d0 n°)) m q
      | d1 m (t → h₂) ↦ λ n° h° q. J' ℕ (suc n°) (λ m' _. (t' : D2 m') (h₂' : (n₁ : ℕ) (h₁ : D2 n₁ → ℕ) → Id ℕ m' (suc n₁) → ℕ) → ℕ)
          (λ t' h₂'. h₂' n° h° refl) m q t h₂ ]) n h refl ]) d
-- the clauses, stated of the hand-written term
abbrev cl-1 : (d : D2 zero) → Id ℕ (fh·hand zero d) zero
cl-1 d = refl
abbrev cl-2 : (n : ℕ) → Id ℕ (fh·hand (suc n) (d0 (suc n))) (fh·hand n (d0 n))
cl-2 n = refl
abbrev cl-3 : (n : ℕ) (t : D2 (suc n)) → Id ℕ (fh·hand (suc n) (d1 (suc n) t)) (fh·hand (suc n) t)
cl-3 n t = refl"##,
            r##"abbrev cl-1 : (d : D2 zero) → Id ℕ (fh zero d) zero
cl-1 d = refl
abbrev cl-2 : (n : ℕ) → Id ℕ (fh (suc n) (d0 (suc n))) (fh n (d0 n))
cl-2 n = refl
abbrev cl-3 : (n : ℕ) (t : D2 (suc n)) → Id ℕ (fh (suc n) (d1 (suc n) t)) (fh (suc n) t)
cl-3 n t = refl"##,
            r##"agree : (k : ℕ) (d : D2 k) → Id ℕ (fh k d) (fh·hand k d)
agree k d = refl"##,
        ],
    ),
    (
        "walk4.F3-term",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data D3 : ℕ → ℕ → Type 0 where
  e0 : (a b : ℕ) → D3 a b
  e1 : (a b : ℕ) → D3 a b → D3 a b"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub f3 : (x y : ℕ) → D3 (suc x) y → ℕ
f3 x y (e0 a b) = zero
f3 x y (e1 a b t) = suc (f3 x y t)"##,
            r##"abbrev pub f3·hand : (x y : ℕ) → D3 (suc x) y → ℕ
f3·hand x y v = (elim v as (λ i j _. (x° y° : ℕ) (q₁ : Id ℕ i (suc x°)) (q₂ : Id ℕ j y°) → ℕ)
  [ e0 a b ↦ λ x° y° q₁ q₂. J' ℕ (suc x°) (λ a' _. (b' : ℕ) (q₂' : Id ℕ b' y°) → ℕ) (λ b' q₂'. J' ℕ y° (λ b'' _. ℕ) zero b' q₂') a q₁ b q₂
  | e1 a b (t → h) ↦ λ x° y° q₁ q₂. J' ℕ (suc x°)
      (λ a' _. (b' : ℕ) (t' : D3 a' b') (h' : (x₁ y₁ : ℕ) → Id ℕ a' (suc x₁) → Id ℕ b' y₁ → ℕ) (q₂' : Id ℕ b' y°) → ℕ)
      (λ b' t' h' q₂'. J' ℕ y° (λ b'' _. (t'' : D3 (suc x°) b'') (h'' : (x₁ y₁ : ℕ) → Id ℕ (suc x°) (suc x₁) → Id ℕ b'' y₁ → ℕ) → ℕ)
         (λ t'' h''. suc (h'' x° y° refl refl)) b' q₂' t' h')
      a q₁ b t h q₂ ]) x y refl refl
-- the clauses, stated of the hand-written term
abbrev cl-1 : (x y : ℕ) → Id ℕ (f3·hand x y (e0 (suc x) y)) zero
cl-1 x y = refl
abbrev cl-2 : (x y : ℕ) (t : D3 (suc x) y) → Id ℕ (f3·hand x y (e1 (suc x) y t)) (suc (f3·hand x y t))
cl-2 x y t = refl"##,
            r##"abbrev cl-1 : (x y : ℕ) → Id ℕ (f3 x y (e0 (suc x) y)) zero
cl-1 x y = refl
abbrev cl-2 : (x y : ℕ) (t : D3 (suc x) y) → Id ℕ (f3 x y (e1 (suc x) y t)) (suc (f3 x y t))
cl-2 x y t = refl"##,
            r##"agree : (x y : ℕ) (v : D3 (suc x) y) → Id ℕ (f3 x y v) (f3·hand x y v)
agree x y v = refl"##,
        ],
    ),
    (
        "H.infinitary-field",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data T : Type 0 where
  lf : T
  nd : (ℕ → T) → T"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub dp : T → ℕ → ℕ
dp lf b = b
dp (nd g) b = suc (dp (g b) (suc b))"##,
            r##"-- written by hn-terms by 11.6 and 11.8: ind t, Δ₂ = b bound again by position; the part 'g b' of an infinitary field: pr = h applied to b
abbrev pub dp·hand : T → ℕ → ℕ
dp·hand t b = (elim t as (λ _. (b' : ℕ) → ℕ)
  [ lf ↦ λ b'. b'
  | nd (g → h) ↦ λ b'. suc (h b' (suc b')) ]) b
-- the clauses, stated of the hand-written term
cl-1 : (b : ℕ) → Id ℕ (dp·hand lf b) b
cl-1 b = refl
cl-2 : (g : ℕ → T) (b : ℕ) → Id ℕ (dp·hand (nd g) b) (suc (dp·hand (g b) (suc b)))
cl-2 g b = refl"##,
            r##"cl-1 : (b : ℕ) → Id ℕ (dp lf b) b
cl-1 b = refl
cl-2 : (g : ℕ → T) (b : ℕ) → Id ℕ (dp (nd g) b) (suc (dp (g b) (suc b)))
cl-2 g b = refl"##,
            r##"agree : (t : T) (b : ℕ) → Id ℕ (dp t b) (dp·hand t b)
agree t b = refl"##,
        ],
    ),
    (
        "W6.p45-ack",
        &[
            r##"abbrev pub the : (A : Type 0) → A → A
the A x = x
pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Bool : Type 0 where
  true : Bool
  false : Bool
pub data ⊥ : Type 0 where
abbrev pub plus : ℕ → ℕ → ℕ
plus zero n = n
plus (suc m) n = suc (plus m n)
pub data Vec (A : Type 0) : ℕ → Type 0 where
  nil : Vec A zero
  cons : {n : ℕ} → A → Vec A n → Vec A (suc n)
pub data Fin : ℕ → Type 0 where
  fz : {n : ℕ} → Fin (suc n)
  fs : {n : ℕ} → Fin n → Fin (suc n)
pub data Le : ℕ → ℕ → Type 0 where
  z≤ : {n : ℕ} → Le zero n
  s≤ : {m n : ℕ} → Le m n → Le (suc m) (suc n)"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub ack : ℕ → ℕ → ℕ
ack zero n = suc n
ack (suc m) zero = ack m (suc zero)
ack (suc m) (suc n) = ack m (ack (suc m) n)"##,
            r##"abbrev pub ack·hand : ℕ → ℕ → ℕ
ack·hand a₁ a₂ = (elim a₁ as (λ a₃. (a₄ : ℕ) → ℕ) [ zero ↦ λ a₅. suc a₅ | suc (m₁ → h₁) ↦ λ a₆. elim a₆ as (λ a₇. ℕ) [ zero ↦ h₁ (suc zero) | suc (n₁ → h₂) ↦ h₁ h₂ ] ]) a₂
-- the clauses, stated of the emitted term: cl- at the leaf (13.9's third answer), wl- over Λ (its first two)
abbrev cl-ack-0 : (a₅ : ℕ) → Id (ℕ) (ack·hand zero a₅) (suc a₅)
cl-ack-0 a₅ = refl
abbrev cl-ack-1 : (m₁ : ℕ) → Id (ℕ) (ack·hand (suc m₁) zero) (ack·hand m₁ (suc zero))
cl-ack-1 m₁ = refl
abbrev cl-ack-2 : (m₁ : ℕ) (n₁ : ℕ) → Id (ℕ) (ack·hand (suc m₁) (suc n₁)) (ack·hand m₁ (ack·hand (suc m₁) n₁))
cl-ack-2 m₁ n₁ = refl
abbrev wl-ack-0 : (a₈ : ℕ) (a₉ : ℕ) (a₁₀ : ℕ) → Id (ℕ) (ack·hand zero a₁₀) (suc a₁₀)
wl-ack-0 a₈ a₉ a₁₀ = refl
abbrev wl-ack-1 : (a₁₁ : ℕ) (a₁₂ : ℕ) (f1₁ : ℕ) (a₁₃ : ℕ) → Id (ℕ) (ack·hand (suc f1₁) zero) (ack·hand f1₁ (suc zero))
wl-ack-1 a₁₁ a₁₂ f1₁ a₁₃ = refl
abbrev wl-ack-2 : (a₁₄ : ℕ) (a₁₅ : ℕ) (f1₂ : ℕ) (a₁₆ : ℕ) (f1₃ : ℕ) → Id (ℕ) (ack·hand (suc f1₂) (suc f1₃)) (ack·hand f1₂ (ack·hand (suc f1₂) f1₃))
wl-ack-2 a₁₄ a₁₅ f1₂ a₁₆ f1₃ = refl"##,
            r##"-- the clauses, stated of the compiler's term
abbrev cl-ack-0 : (a₅ : ℕ) → Id (ℕ) (ack zero a₅) (suc a₅)
cl-ack-0 a₅ = refl
abbrev cl-ack-1 : (m₁ : ℕ) → Id (ℕ) (ack (suc m₁) zero) (ack m₁ (suc zero))
cl-ack-1 m₁ = refl
abbrev cl-ack-2 : (m₁ : ℕ) (n₁ : ℕ) → Id (ℕ) (ack (suc m₁) (suc n₁)) (ack m₁ (ack (suc m₁) n₁))
cl-ack-2 m₁ n₁ = refl
abbrev wl-ack-0 : (a₈ : ℕ) (a₉ : ℕ) (a₁₀ : ℕ) → Id (ℕ) (ack zero a₁₀) (suc a₁₀)
wl-ack-0 a₈ a₉ a₁₀ = refl
abbrev wl-ack-1 : (a₁₁ : ℕ) (a₁₂ : ℕ) (f1₁ : ℕ) (a₁₃ : ℕ) → Id (ℕ) (ack (suc f1₁) zero) (ack f1₁ (suc zero))
wl-ack-1 a₁₁ a₁₂ f1₁ a₁₃ = refl
abbrev wl-ack-2 : (a₁₄ : ℕ) (a₁₅ : ℕ) (f1₂ : ℕ) (a₁₆ : ℕ) (f1₃ : ℕ) → Id (ℕ) (ack (suc f1₂) (suc f1₃)) (ack f1₂ (ack (suc f1₂) f1₃))
wl-ack-2 a₁₄ a₁₅ f1₂ a₁₆ f1₃ = refl"##,
            r##"agree-ack : (z1· : ℕ) (z2· : ℕ) → Id (ℕ) (ack z1· z2·) (ack·hand z1· z2·)
agree-ack z1· z2· = refl"##,
        ],
    ),
    (
        "X.TR24-tm-bare-index",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Tm : ℕ → Type 0 where
  var : (n : ℕ) → Tm n
  wk  : (n : ℕ) → Tm n → Tm n
  lam : (n : ℕ) → Tm (suc n) → Tm n"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub size : (n : ℕ) → Tm n → ℕ
size n (var m) = zero
size n (wk m t) = suc (size m t)
size n (lam m t) = suc (size (suc m) t)"##,
            r##"abbrev pub size·hand : (n : ℕ) → Tm n → ℕ
size·hand n x = (elim x as (λ y x'. (n° : ℕ) (q : Id ℕ y n°) → ℕ)
  [ var m ↦ λ n° q. J ℕ m (λ n' _. ℕ) zero n° q
  | wk m (t → h) ↦ λ n° q. J ℕ m (λ n' _. ℕ) (suc (h m refl)) n° q
  | lam m (t → h) ↦ λ n° q. J ℕ m (λ n' _. ℕ) (suc (h (suc m) refl)) n° q ]) n refl
-- the clauses, stated of the hand-written term
abbrev c-1 : (m : ℕ) → Id ℕ (size·hand m (var m)) zero
c-1 m = refl
abbrev c-2 : (m : ℕ) (t : Tm m) → Id ℕ (size·hand m (wk m t)) (suc (size·hand m t))
c-2 m t = refl
abbrev c-3 : (m : ℕ) (t : Tm (suc m)) → Id ℕ (size·hand m (lam m t)) (suc (size·hand (suc m) t))
c-3 m t = refl"##,
            r##"abbrev c-1 : (m : ℕ) → Id ℕ (size m (var m)) zero
c-1 m = refl
abbrev c-2 : (m : ℕ) (t : Tm m) → Id ℕ (size m (wk m t)) (suc (size m t))
c-2 m t = refl
abbrev c-3 : (m : ℕ) (t : Tm (suc m)) → Id ℕ (size m (lam m t)) (suc (size (suc m) t))
c-3 m t = refl"##,
            r##"agree : (n : ℕ) (x : Tm n) → Id ℕ (size n x) (size·hand n x)
agree n x = refl"##,
        ],
    ),
    (
        "walk5.x6-own-case-component",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev pub the : (A : Type 0) → A → A
the A x = x
pub data D : ℕ → Type 0 where
  r0 : (p : ℕ × ℕ) → D (p.0)
  r1 : (p : ℕ × ℕ) → D (suc (p.0)) → D (p.0)"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub f : (c : ℕ) → D (suc c) → ℕ
f c (r0 p) = p.1
f c (r1 p t) = f (suc c) t"##,
            r##"abbrev pub f·hand : (c : ℕ) → D (suc c) → ℕ
f·hand c x = (elim x as (λ y x'. (c° : ℕ) (q : Id ℕ y (suc c°)) → ℕ)
  [ r0 p ↦ λ c° q. the ((c₁ c₂ c°' : ℕ) (q' : Id ℕ c₁ (suc c°')) → ℕ)
      (λ c₁ c₂ c°' q'. J' ℕ (suc c°') (λ c' _. (c₂' : ℕ) → ℕ) (λ c₂'. c₂') c₁ q' c₂) (p.0) (p.1) c° q
  | r1 p (t → h) ↦ λ c° q. the ((c₁ c₂ : ℕ) (t₁ : D (suc c₁)) (h₁ : (c''' : ℕ) → Id ℕ (suc c₁) (suc c''') → ℕ) (c°' : ℕ) (q' : Id ℕ c₁ (suc c°')) → ℕ)
      (λ c₁ c₂ t₁ h₁ c°' q'. J' ℕ (suc c°') (λ c' _. (c₂' : ℕ) (t₂ : D (suc c')) (h₂ : (c''' : ℕ) → Id ℕ (suc c') (suc c''') → ℕ) → ℕ)
         (λ c₂' t₂ h₂. h₂ (suc c°') refl) c₁ q' c₂ t₁ h₁) (p.0) (p.1) t h c° q ]) c refl
-- the clauses, stated of the hand-written term
abbrev cl-1 : (c b : ℕ) → Id ℕ (f·hand c (r0 (suc c , b))) b
cl-1 c b = refl
abbrev cl-2 : (c b : ℕ) (t : D (suc (suc c))) → Id ℕ (f·hand c (r1 (suc c , b) t)) (f·hand (suc c) t)
cl-2 c b t = refl"##,
            r##"abbrev cl-1 : (c b : ℕ) → Id ℕ (f c (r0 (suc c , b))) b
cl-1 c b = refl
abbrev cl-2 : (c b : ℕ) (t : D (suc (suc c))) → Id ℕ (f c (r1 (suc c , b) t)) (f (suc c) t)
cl-2 c b t = refl"##,
            r##"agree : (c : ℕ) (x : D (suc c)) → Id ℕ (f c x) (f·hand c x)
agree c x = refl"##,
        ],
    ),
    (
        "W.walk-1-W3",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub ack : ℕ → ℕ → ℕ
ack zero n = suc n
ack (suc m) zero = ack m (suc zero)
ack (suc m) (suc n) = ack m (ack (suc m) n)"##,
            r##"abbrev pub ack·hand : ℕ → ℕ → ℕ
ack·hand x₁ x₂ = (elim x₁ as (λ x'. (y : ℕ) → ℕ)
  [ zero ↦ λ n. suc n
  | suc (m → h) ↦ λ y. elim y as (λ y'. ℕ)
      [ zero ↦ h (suc zero)
      | suc (n → h₂) ↦ h h₂ ] ]) x₂
-- the clauses, stated of the hand-written term
abbrev cl-1 : (n : ℕ) → Id ℕ (ack·hand zero n) (suc n)
cl-1 n = refl
abbrev cl-2 : (m : ℕ) → Id ℕ (ack·hand (suc m) zero) (ack·hand m (suc zero))
cl-2 m = refl
abbrev cl-3 : (m n : ℕ) → Id ℕ (ack·hand (suc m) (suc n)) (ack·hand m (ack·hand (suc m) n))
cl-3 m n = refl"##,
            r##"abbrev cl-1 : (n : ℕ) → Id ℕ (ack zero n) (suc n)
cl-1 n = refl
abbrev cl-2 : (m : ℕ) → Id ℕ (ack (suc m) zero) (ack m (suc zero))
cl-2 m = refl
abbrev cl-3 : (m n : ℕ) → Id ℕ (ack (suc m) (suc n)) (ack m (ack (suc m) n))
cl-3 m n = refl"##,
            r##"agree : (x₁ x₂ : ℕ) → Id ℕ (ack x₁ x₂) (ack·hand x₁ x₂)
agree x₁ x₂ = refl"##,
        ],
    ),
    (
        "walk4.R2-term",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev pub apQ : (A : Type 0) (B : A → Type 0) (u v : (x : A) × B x) (q₁ : Id A (u.0) (v.0)) (q₂ : Id (B (v.0)) (J A (u.0) (λ k _. B k) (u.1) (v.0) q₁) (v.1)) → Id ((x : A) × B x) u v
apQ A B u v q₁ q₂ = J A (u.0) (λ b e. (r : B b) → Id (B b) (J A (u.0) (λ k _. B k) (u.1) b e) r → Id ((x : A) × B x) u (b , r)) (λ r e₂. J (B (u.0)) (u.1) (λ r' _. Id ((x : A) × B x) u (u.0 , r')) refl r e₂) (v.0) q₁ (v.1) q₂
abbrev pub ncQ : (A : Type 0) (B : A → Type 0) (G : Type 0) (u v : (x : A) × B x) (q : Id ((x : A) × B x) u v) → ((q₁ : Id A (u.0) (v.0)) (q₂ : Id (B (v.0)) (J A (u.0) (λ k _. B k) (u.1) (v.0) q₁) (v.1)) (α : Id (Id ((x : A) × B x) u v) q (apQ A B u v q₁ q₂)) → G) → G
ncQ A B G u v q = J ((x : A) × B x) u (λ v' e'. ((q₁ : Id A (u.0) (v'.0)) (q₂ : Id (B (v'.0)) (J A (u.0) (λ k _. B k) (u.1) (v'.0) q₁) (v'.1)) (α : Id (Id ((x : A) × B x) u v') e' (apQ A B u v' q₁ q₂)) → G) → G) (λ κ. κ refl refl refl) v q
abbrev pub the : (A : Type 0) → A → A
the A x = x
pub data R2 : ℕ × ℕ → Type 0 where
  r0 : (a b : ℕ) → R2 (a , b)
  r1 : (a b : ℕ) → R2 (a , b) → R2 (suc a , b)"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub f : (p : ℕ × ℕ) → R2 p → ℕ
f p (r0 a b) = zero
f p (r1 a b t) = suc (f _ t)"##,
            r##"abbrev pub f·hand : (p : ℕ × ℕ) → R2 p → ℕ
f·hand p x = (elim x as (λ y _. (p° : ℕ × ℕ) (q : Id (ℕ × ℕ) y p°) → ℕ)
  [ r0 a b ↦ λ p° q. J (ℕ × ℕ) (a , b) (λ p' _. ℕ) zero p° q
  | r1 a b (t → h) ↦ λ p° q. J (ℕ × ℕ) (suc a , b) (λ p' _. ℕ) (suc (h (a , b) refl)) p° q ]) p refl
-- the clauses, stated of the hand-written term
abbrev cl-1 : (a b : ℕ) → Id ℕ (f·hand (a , b) (r0 a b)) zero
cl-1 a b = refl
abbrev cl-2 : (a b : ℕ) (t : R2 (a , b)) → Id ℕ (f·hand (suc a , b) (r1 a b t)) (suc (f·hand (a , b) t))
cl-2 a b t = refl"##,
            r##"abbrev cl-1 : (a b : ℕ) → Id ℕ (f (a , b) (r0 a b)) zero
cl-1 a b = refl
abbrev cl-2 : (a b : ℕ) (t : R2 (a , b)) → Id ℕ (f (suc a , b) (r1 a b t)) (suc (f (a , b) t))
cl-2 a b t = refl"##,
            r##"abbrev agree : (p : ℕ × ℕ) (x : R2 p) → Id ℕ (f p x) (f·hand p x)
agree p x = refl"##,
        ],
    ),
    (
        "walk4.Xrec-term",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data L : ℕ → Type 0 where
  l0 : (n : ℕ) → L n
  l1 : (n : ℕ) → L (suc n) → L (suc (suc n))"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub g2 : (c : ℕ) → L (suc c) → ℕ
g2 c (l0 k) = zero
g2 c (l1 k (l0 j)) = zero
g2 c (l1 k (l1 j t)) = suc (g2 _ t)"##,
            r##"abbrev pub PL : (y : ℕ) → L y → Type 0
PL y _ = (c° : ℕ) (q : Id ℕ y (suc c°)) → ℕ
abbrev pub g2·hand : (c : ℕ) → L (suc c) → ℕ
g2·hand c v = L.rec_below {0} PL (λ y y' H c° q. J' ℕ (suc c°) (λ y₂ _. (y₃ : L y₂) (H₂ : L.Below {0} PL y₂ y₃) → ℕ)
  (λ y₃ H₂. (elim y₃ as (λ z z'. (q₂ : Id ℕ z (suc c°)) (H₃ : L.Below {0} PL (suc c°) (J ℕ z (λ k _. L k) z' (suc c°) q₂)) → ℕ)
    [ l0 k ↦ λ q₂ H₃. J' ℕ (suc c°) (λ k' e'. (H₄ : L.Below {0} PL (suc c°) (J ℕ k' (λ j _. L j) (l0 k') (suc c°) e')) → ℕ) (λ H₄. zero) k q₂ H₃
    | l1 k t ↦ λ q₂ H₃. ℕ.no_confusion {0} ((H₃° : L.Below {0} PL (suc c°) (J ℕ (suc (suc k)) (λ j _. L j) (l1 k t) (suc c°) q₂)) → ℕ) (suc (suc k)) (suc c°) q₂
        (λ q₃ α. J' (Id ℕ (suc (suc k)) (suc c°)) (ℕ.ap_suc (suc k) c° q₃)
           (λ e' _. (H₄ : L.Below {0} PL (suc c°) (J ℕ (suc (suc k)) (λ j _. L j) (l1 k t) (suc c°) e')) → ℕ)
           (λ H₄. J ℕ (suc k) (λ w' e'. (t' : L (suc k)) (H₅ : L.Below {0} PL (suc w') (J ℕ (suc (suc k)) (λ j _. L j) (l1 k t') (suc w') (ℕ.ap_suc (suc k) w' e'))) → ℕ)
              (λ t' H₅. (elim t' as (λ z z'. (q₄ : Id ℕ z (suc k)) (H₆ : L.Below {0} PL (suc (suc k)) (l1 k (J ℕ z (λ j _. L j) z' (suc k) q₄))) → ℕ)
                 [ l0 j ↦ λ q₄ H₆. J' ℕ (suc k) (λ j' e'. (H₇ : L.Below {0} PL (suc (suc k)) (l1 k (J ℕ j' (λ i _. L i) (l0 j') (suc k) e'))) → ℕ) (λ H₇. zero) j q₄ H₆
                 | l1 j u ↦ λ q₄ H₆. ℕ.no_confusion {0} ((H° : L.Below {0} PL (suc (suc k)) (l1 k (J ℕ (suc (suc j)) (λ i _. L i) (l1 j u) (suc k) q₄))) → ℕ) (suc (suc j)) (suc k) q₄
                     (λ q₅ α₂. J' (Id ℕ (suc (suc j)) (suc k)) (ℕ.ap_suc (suc j) k q₅)
                        (λ e' _. (H₇ : L.Below {0} PL (suc (suc k)) (l1 k (J ℕ (suc (suc j)) (λ i _. L i) (l1 j u) (suc k) e'))) → ℕ)
                        (λ H₇. J ℕ (suc j) (λ w' e'. (u' : L (suc j)) (H₈ : L.Below {0} PL (suc (suc w')) (l1 w' (J ℕ (suc (suc j)) (λ i _. L i) (l1 j u') (suc w') (ℕ.ap_suc (suc j) w' e')))) → ℕ)
                           (λ u' H₈. suc (H₈.1.0 j refl)) k q₅ u H₇)
                        q₄ α₂) H₆ ]) refl H₅)
              c° q₃ t H₄)
           q₂ α) H₃ ]) refl H₂) y q y' H) (suc c) v c refl
-- the clauses, stated of the hand-written term
abbrev cl-1 : (c : ℕ) → Id ℕ (g2·hand c (l0 (suc c))) zero
cl-1 c = refl
abbrev cl-2 : (k : ℕ) → Id ℕ (g2·hand (suc k) (l1 k (l0 (suc k)))) zero
cl-2 k = refl
abbrev cl-3 : (j : ℕ) (u : L (suc j)) → Id ℕ (g2·hand (suc (suc j)) (l1 (suc j) (l1 j u))) (suc (g2·hand j u))
cl-3 j u = refl"##,
            r##"abbrev cl-1 : (c : ℕ) → Id ℕ (g2 c (l0 (suc c))) zero
cl-1 c = refl
abbrev cl-2 : (k : ℕ) → Id ℕ (g2 (suc k) (l1 k (l0 (suc k)))) zero
cl-2 k = refl
abbrev cl-3 : (j : ℕ) (u : L (suc j)) → Id ℕ (g2 (suc (suc j)) (l1 (suc j) (l1 j u))) (suc (g2 j u))
cl-3 j u = refl"##,
            r##"agree : (c : ℕ) (v : L (suc c)) → Id ℕ (g2 c v) (g2·hand c v)
agree c v = refl"##,
        ],
    ),
    (
        "walk5.x7-rec-at-index",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data L : ℕ → Type 0 where
  l0 : (n : ℕ) → L n
  l1 : (n : ℕ) → L (suc n) → L (suc (suc n))"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub g2 : (c : ℕ) → L (suc c) → ℕ
g2 c (l0 k) = zero
g2 c (l1 k (l0 j)) = zero
g2 c (l1 k (l1 j t)) = suc (g2 _ t)"##,
            r##"abbrev pub P : (y : ℕ) → L y → Type 0
P y x = (c° : ℕ) (q : Id ℕ y (suc c°)) → ℕ
abbrev pub g2·hand : (c : ℕ) → L (suc c) → ℕ
g2·hand c x = L.rec_below {0} P (λ y x' H c° q.
  J' ℕ (suc c°) (λ y' q'. (x₁ : L y') (H₁ : L.Below {0} P y' x₁) → ℕ)
    (λ x₁ H₁. (elim x₁ as (λ y₂ x₂. (q₁ : Id ℕ y₂ (suc c°)) (H₂ : L.Below {0} P (suc c°) (J ℕ y₂ (λ k _. L k) x₂ (suc c°) q₁)) → ℕ)
      [ l0 k ↦ λ q₁ H₂. J' ℕ (suc c°) (λ k' q'. (H₃ : L.Below {0} P (suc c°) (J ℕ k' (λ z _. L z) (l0 k') (suc c°) q')) → ℕ) (λ H₃. zero) k q₁ H₂
      | l1 k t ↦ λ q₁ H₂. ℕ.no_confusion {0} ((H₂' : L.Below {0} P (suc c°) (J ℕ (suc (suc k)) (λ z _. L z) (l1 k t) (suc c°) q₁)) → ℕ) (suc (suc k)) (suc c°) q₁ (λ q₂ α.
          J' (Id ℕ (suc (suc k)) (suc c°)) (ℕ.ap_suc (suc k) c° q₂) (λ e' _. (H₂' : L.Below {0} P (suc c°) (J ℕ (suc (suc k)) (λ z _. L z) (l1 k t) (suc c°) e')) → ℕ)
            (λ H₂'. J ℕ (suc k) (λ c' q'. (t₁ : L (suc k)) (H₃ : L.Below {0} P (suc c') (J ℕ (suc (suc k)) (λ z _. L z) (l1 k t₁) (suc c') (ℕ.ap_suc (suc k) c' q'))) → ℕ)
               (λ t₁ H₃. (elim t₁ as (λ y₃ x₃. (q₃ : Id ℕ y₃ (suc k)) (H₄ : L.Below {0} P (suc (suc k)) (l1 k (J ℕ y₃ (λ z _. L z) x₃ (suc k) q₃))) → ℕ)
                  [ l0 j ↦ λ q₃ H₄. J' ℕ (suc k) (λ j' q'. (H₅ : L.Below {0} P (suc (suc k)) (l1 k (J ℕ j' (λ z _. L z) (l0 j') (suc k) q'))) → ℕ) (λ H₅. zero) j q₃ H₄
                  | l1 j t₂ ↦ λ q₃ H₄. ℕ.no_confusion {0} ((H₄' : L.Below {0} P (suc (suc k)) (l1 k (J ℕ (suc (suc j)) (λ z _. L z) (l1 j t₂) (suc k) q₃))) → ℕ) (suc (suc j)) (suc k) q₃ (λ q₄ α₂.
                      J' (Id ℕ (suc (suc j)) (suc k)) (ℕ.ap_suc (suc j) k q₄) (λ e' _. (H₄' : L.Below {0} P (suc (suc k)) (l1 k (J ℕ (suc (suc j)) (λ z _. L z) (l1 j t₂) (suc k) e'))) → ℕ)
                        (λ H₄'. J ℕ (suc j) (λ k' q'. (t₃ : L (suc j)) (H₅ : L.Below {0} P (suc (suc k')) (l1 k' (J ℕ (suc (suc j)) (λ z _. L z) (l1 j t₃) (suc k') (ℕ.ap_suc (suc j) k' q')))) → ℕ)
                           (λ t₃ H₅. suc (H₅.1.0 j refl)) k q₄ t₂ H₄')
                        q₃ α₂) H₄ ]) refl H₃)
               c° q₂ t H₂')
            q₁ α) H₂ ]) refl H₁)
    y q x' H) (suc c) x c refl
-- the clauses, stated of the hand-written term
abbrev cl-1 : (c : ℕ) → Id ℕ (g2·hand c (l0 (suc c))) zero
cl-1 c = refl
abbrev cl-2 : (k : ℕ) → Id ℕ (g2·hand (suc k) (l1 k (l0 (suc k)))) zero
cl-2 k = refl
abbrev cl-3 : (j : ℕ) (t : L (suc j)) → Id ℕ (g2·hand (suc (suc j)) (l1 (suc j) (l1 j t))) (suc (g2·hand j t))
cl-3 j t = refl"##,
            r##"abbrev cl-1 : (c : ℕ) → Id ℕ (g2 c (l0 (suc c))) zero
cl-1 c = refl
abbrev cl-2 : (k : ℕ) → Id ℕ (g2 (suc k) (l1 k (l0 (suc k)))) zero
cl-2 k = refl
abbrev cl-3 : (j : ℕ) (t : L (suc j)) → Id ℕ (g2 (suc (suc j)) (l1 (suc j) (l1 j t))) (suc (g2 j t))
cl-3 j t = refl"##,
            r##"agree : (c : ℕ) (x : L (suc c)) → Id ℕ (g2 c x) (g2·hand c x)
agree c x = refl"##,
        ],
    ),
    (
        "W6.p42b-tabulate",
        &[
            r##"abbrev pub the : (A : Type 0) → A → A
the A x = x
pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Bool : Type 0 where
  true : Bool
  false : Bool
pub data ⊥ : Type 0 where
abbrev pub plus : ℕ → ℕ → ℕ
plus zero n = n
plus (suc m) n = suc (plus m n)
pub data Vec (A : Type 0) : ℕ → Type 0 where
  nil : Vec A zero
  cons : {n : ℕ} → A → Vec A n → Vec A (suc n)
pub data Fin : ℕ → Type 0 where
  fz : {n : ℕ} → Fin (suc n)
  fs : {n : ℕ} → Fin n → Fin (suc n)
pub data Le : ℕ → ℕ → Type 0 where
  z≤ : {n : ℕ} → Le zero n
  s≤ : {m n : ℕ} → Le m n → Le (suc m) (suc n)"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub tabulate : {A : Type 0} {n : ℕ} → (Fin n → A) → Vec A n
tabulate {n = zero} f = nil
tabulate {n = suc m} f = cons (f fz) (tabulate  {n = m} (λ i. f (fs i)))"##,
            r##"abbrev pub tabulate·hand : {A : Type 0} {n : ℕ} → (Fin n → A) → Vec A n
tabulate·hand {A} {n} a₁ = (elim n as (λ n₁. (a₂ : Fin n₁ → A) → Vec A n₁) [ zero ↦ λ a₃. nil | suc (m₁ → h₁) ↦ λ a₄. cons (a₄ fz) (h₁ (λ i. a₄ (fs i))) ]) a₁
-- the clauses, stated of the emitted term: cl- at the leaf (13.9's third answer), wl- over Λ (its first two)
abbrev cl-tabulate-0 : (A : Type 0) (a₃ : Fin zero → A) → Id (Vec A zero) (tabulate·hand {A = A} {n = zero} a₃) (nil)
cl-tabulate-0 A a₃ = refl
abbrev cl-tabulate-1 : (A : Type 0) (m₁ : ℕ) (a₄ : Fin (suc m₁) → A) → Id (Vec A (suc m₁)) (tabulate·hand {A = A} {n = suc m₁} a₄) (cons (a₄ fz) (tabulate·hand {A = A} {n = m₁} (λ i. a₄ (fs i))))
cl-tabulate-1 A m₁ a₄ = refl
abbrev wl-tabulate-0 : (A₁ : Type 0) (n₂ : ℕ) (a₅ : Fin n₂ → A₁) (a₆ : Fin zero → A₁) → Id (Vec A₁ zero) (tabulate·hand {A = A₁} {n = zero} a₆) (nil)
wl-tabulate-0 A₁ n₂ a₅ a₆ = refl
abbrev wl-tabulate-1 : (A₂ : Type 0) (n₃ : ℕ) (a₇ : Fin n₃ → A₂) (f1₁ : ℕ) (a₈ : Fin (suc f1₁) → A₂) → Id (Vec A₂ (suc f1₁)) (tabulate·hand {A = A₂} {n = suc f1₁} a₈) (cons (a₈ fz) (tabulate·hand {A = A₂} {n = f1₁} (λ i. a₈ (fs i))))
wl-tabulate-1 A₂ n₃ a₇ f1₁ a₈ = refl"##,
            r##"-- the clauses, stated of the compiler's term
abbrev cl-tabulate-0 : (A : Type 0) (a₃ : Fin zero → A) → Id (Vec A zero) (tabulate {A = A} {n = zero} a₃) (nil)
cl-tabulate-0 A a₃ = refl
abbrev cl-tabulate-1 : (A : Type 0) (m₁ : ℕ) (a₄ : Fin (suc m₁) → A) → Id (Vec A (suc m₁)) (tabulate {A = A} {n = suc m₁} a₄) (cons (a₄ fz) (tabulate {A = A} {n = m₁} (λ i. a₄ (fs i))))
cl-tabulate-1 A m₁ a₄ = refl
abbrev wl-tabulate-0 : (A₁ : Type 0) (n₂ : ℕ) (a₅ : Fin n₂ → A₁) (a₆ : Fin zero → A₁) → Id (Vec A₁ zero) (tabulate {A = A₁} {n = zero} a₆) (nil)
wl-tabulate-0 A₁ n₂ a₅ a₆ = refl
abbrev wl-tabulate-1 : (A₂ : Type 0) (n₃ : ℕ) (a₇ : Fin n₃ → A₂) (f1₁ : ℕ) (a₈ : Fin (suc f1₁) → A₂) → Id (Vec A₂ (suc f1₁)) (tabulate {A = A₂} {n = suc f1₁} a₈) (cons (a₈ fz) (tabulate {A = A₂} {n = f1₁} (λ i. a₈ (fs i))))
wl-tabulate-1 A₂ n₃ a₇ f1₁ a₈ = refl"##,
            r##"agree-tabulate : (A : Type 0) (n : ℕ) (z1· : Fin n → A) → Id (Vec A n) (tabulate {A = A} {n = n} z1·) (tabulate·hand {A = A} {n = n} z1·)
agree-tabulate A n z1· = refl"##,
        ],
    ),
    (
        "W6.p60-merge",
        &[
            r##"abbrev pub the : (A : Type 0) → A → A
the A x = x
pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Bool : Type 0 where
  true : Bool
  false : Bool
pub data ⊥ : Type 0 where
abbrev pub plus : ℕ → ℕ → ℕ
plus zero n = n
plus (suc m) n = suc (plus m n)
pub data Vec (A : Type 0) : ℕ → Type 0 where
  nil : Vec A zero
  cons : {n : ℕ} → A → Vec A n → Vec A (suc n)
pub data Fin : ℕ → Type 0 where
  fz : {n : ℕ} → Fin (suc n)
  fs : {n : ℕ} → Fin n → Fin (suc n)
pub data Le : ℕ → ℕ → Type 0 where
  z≤ : {n : ℕ} → Le zero n
  s≤ : {m n : ℕ} → Le m n → Le (suc m) (suc n)
pub data List (A : Type 0) : Type 0 where
  lnil : List A
  lcons : A → List A → List A
abbrev pub le : ℕ → ℕ → Bool
le zero n = true
le (suc m) zero = false
le (suc m) (suc n) = le m n
abbrev pub ite : {A : Type 0} → Bool → A → A → A
ite true a b = a
ite false a b = b"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub merge : List ℕ → List ℕ → List ℕ
merge lnil lnil = lnil
merge lnil (lcons y ys) = lcons y ys
merge (lcons x xs) lnil = lcons x xs
merge (lcons x xs) (lcons y ys) = ite (le x y) (lcons x (merge xs (lcons y ys))) (lcons y (merge (lcons x xs) ys))"##,
            r##"abbrev pub merge·hand : List ℕ → List ℕ → List ℕ
merge·hand a₁ a₂ = (elim a₁ as (λ a₃. (a₄ : List ℕ) → List ℕ) [ lnil ↦ λ a₅. elim a₅ as (λ a₆. List ℕ) [ lnil ↦ lnil | lcons y₁ ys₁ ↦ lcons y₁ ys₁ ] | lcons x₁ (xs₁ → h₁) ↦ λ a₇. elim a₇ as (λ a₈. List ℕ) [ lnil ↦ lcons x₁ xs₁ | lcons y₂ (ys₂ → h₂) ↦ ite (le x₁ y₂) (lcons x₁ (h₁ (lcons y₂ ys₂))) (lcons y₂ h₂) ] ]) a₂
-- the clauses, stated of the emitted term: cl- at the leaf (13.9's third answer), wl- over Λ (its first two)
abbrev cl-merge-0 : Id (List ℕ) (merge·hand lnil lnil) (lnil)
cl-merge-0  = refl
abbrev cl-merge-1 : (y₁ : ℕ) (ys₁ : List ℕ) → Id (List ℕ) (merge·hand lnil (lcons y₁ ys₁)) (lcons y₁ ys₁)
cl-merge-1 y₁ ys₁ = refl
abbrev cl-merge-2 : (x₁ : ℕ) (xs₁ : List ℕ) → Id (List ℕ) (merge·hand (lcons x₁ xs₁) lnil) (lcons x₁ xs₁)
cl-merge-2 x₁ xs₁ = refl
abbrev cl-merge-3 : (x₁ : ℕ) (xs₁ : List ℕ) (y₂ : ℕ) (ys₂ : List ℕ) → Id (List ℕ) (merge·hand (lcons x₁ xs₁) (lcons y₂ ys₂)) (ite (le x₁ y₂) (lcons x₁ (merge·hand xs₁ (lcons y₂ ys₂))) (lcons y₂ (merge·hand (lcons x₁ xs₁) ys₂)))
cl-merge-3 x₁ xs₁ y₂ ys₂ = refl
abbrev wl-merge-0 : (a₉ : List ℕ) (a₁₀ : List ℕ) (a₁₁ : List ℕ) → Id (List ℕ) (merge·hand lnil lnil) (lnil)
wl-merge-0 a₉ a₁₀ a₁₁ = refl
abbrev wl-merge-1 : (a₁₂ : List ℕ) (a₁₃ : List ℕ) (a₁₄ : List ℕ) (f1₁ : ℕ) (f2₁ : List ℕ) → Id (List ℕ) (merge·hand lnil (lcons f1₁ f2₁)) (lcons f1₁ f2₁)
wl-merge-1 a₁₂ a₁₃ a₁₄ f1₁ f2₁ = refl
abbrev wl-merge-2 : (a₁₅ : List ℕ) (a₁₆ : List ℕ) (f1₂ : ℕ) (f2₂ : List ℕ) (a₁₇ : List ℕ) → Id (List ℕ) (merge·hand (lcons f1₂ f2₂) lnil) (lcons f1₂ f2₂)
wl-merge-2 a₁₅ a₁₆ f1₂ f2₂ a₁₇ = refl
abbrev wl-merge-3 : (a₁₈ : List ℕ) (a₁₉ : List ℕ) (f1₃ : ℕ) (f2₃ : List ℕ) (a₂₀ : List ℕ) (f1₄ : ℕ) (f2₄ : List ℕ) → Id (List ℕ) (merge·hand (lcons f1₃ f2₃) (lcons f1₄ f2₄)) (ite (le f1₃ f1₄) (lcons f1₃ (merge·hand f2₃ (lcons f1₄ f2₄))) (lcons f1₄ (merge·hand (lcons f1₃ f2₃) f2₄)))
wl-merge-3 a₁₈ a₁₉ f1₃ f2₃ a₂₀ f1₄ f2₄ = refl"##,
            r##"-- the clauses, stated of the compiler's term
abbrev cl-merge-0 : Id (List ℕ) (merge lnil lnil) (lnil)
cl-merge-0  = refl
abbrev cl-merge-1 : (y₁ : ℕ) (ys₁ : List ℕ) → Id (List ℕ) (merge lnil (lcons y₁ ys₁)) (lcons y₁ ys₁)
cl-merge-1 y₁ ys₁ = refl
abbrev cl-merge-2 : (x₁ : ℕ) (xs₁ : List ℕ) → Id (List ℕ) (merge (lcons x₁ xs₁) lnil) (lcons x₁ xs₁)
cl-merge-2 x₁ xs₁ = refl
abbrev cl-merge-3 : (x₁ : ℕ) (xs₁ : List ℕ) (y₂ : ℕ) (ys₂ : List ℕ) → Id (List ℕ) (merge (lcons x₁ xs₁) (lcons y₂ ys₂)) (ite (le x₁ y₂) (lcons x₁ (merge xs₁ (lcons y₂ ys₂))) (lcons y₂ (merge (lcons x₁ xs₁) ys₂)))
cl-merge-3 x₁ xs₁ y₂ ys₂ = refl
abbrev wl-merge-0 : (a₉ : List ℕ) (a₁₀ : List ℕ) (a₁₁ : List ℕ) → Id (List ℕ) (merge lnil lnil) (lnil)
wl-merge-0 a₉ a₁₀ a₁₁ = refl
abbrev wl-merge-1 : (a₁₂ : List ℕ) (a₁₃ : List ℕ) (a₁₄ : List ℕ) (f1₁ : ℕ) (f2₁ : List ℕ) → Id (List ℕ) (merge lnil (lcons f1₁ f2₁)) (lcons f1₁ f2₁)
wl-merge-1 a₁₂ a₁₃ a₁₄ f1₁ f2₁ = refl
abbrev wl-merge-2 : (a₁₅ : List ℕ) (a₁₆ : List ℕ) (f1₂ : ℕ) (f2₂ : List ℕ) (a₁₇ : List ℕ) → Id (List ℕ) (merge (lcons f1₂ f2₂) lnil) (lcons f1₂ f2₂)
wl-merge-2 a₁₅ a₁₆ f1₂ f2₂ a₁₇ = refl
abbrev wl-merge-3 : (a₁₈ : List ℕ) (a₁₉ : List ℕ) (f1₃ : ℕ) (f2₃ : List ℕ) (a₂₀ : List ℕ) (f1₄ : ℕ) (f2₄ : List ℕ) → Id (List ℕ) (merge (lcons f1₃ f2₃) (lcons f1₄ f2₄)) (ite (le f1₃ f1₄) (lcons f1₃ (merge f2₃ (lcons f1₄ f2₄))) (lcons f1₄ (merge (lcons f1₃ f2₃) f2₄)))
wl-merge-3 a₁₈ a₁₉ f1₃ f2₃ a₂₀ f1₄ f2₄ = refl"##,
            r##"agree-merge : (z1· : List ℕ) (z2· : List ℕ) → Id (List ℕ) (merge z1· z2·) (merge·hand z1· z2·)
agree-merge z1· z2· = refl"##,
        ],
    ),
    (
        // Less its hand term, an `elim … as P Q [ … ]` with a motive for each sort, which the reader does not take.
        "B.M5",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev pub plus : ℕ → ℕ → ℕ
plus x y = (elim x as (λ _. ℕ → ℕ) [ zero ↦ λ n. n | suc (m → h) ↦ λ n. suc (h n) ]) y
mutual
  pub data Tree : Type 0 where
    node : ℕ → Forest → Tree
  pub data Forest : Type 0 where
    fnil : Forest
    fcons : Tree → Forest → Forest"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev mutual
  pub sizeT : Tree → ℕ
  pub sizeF : Forest → ℕ
  sizeT (node n f) = suc (sizeF f)
  sizeF fnil = zero
  sizeF (fcons t f) = plus (sizeT t) (sizeF f)"##,
            r##"abbrev m1 : (n : ℕ) (f : Forest) → Id ℕ (sizeT (node n f)) (suc (sizeF f))
m1 n f = refl
abbrev m2 : Id ℕ (sizeF fnil) zero
m2 = refl
abbrev m3 : (t : Tree) (f : Forest) → Id ℕ (sizeF (fcons t f)) (plus (sizeT t) (sizeF f))
m3 t f = refl"##,
        ],
    ),
    (
        // Calls three deep through the sorts of a signature, of a function alone and in a block.
        "deep at a mutual signature",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev pub plus : ℕ → ℕ → ℕ
plus x y = (elim x as (λ _. ℕ → ℕ) [ zero ↦ λ n. n | suc (m → h) ↦ λ n. suc (h n) ]) y
mutual
  pub data Tree : Type 0 where
    node : (n : ℕ) → Row n → Tree
  pub data Row : ℕ → Type 0 where
    end : Row zero
    more : (n : ℕ) → Held → Row n → Row (suc n)
  pub data Held : Type 0 where
    held : Tree → Held"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev pub first : Tree → ℕ
first (node _ end) = zero
first (node _ (more n (held t) r)) = suc (first t)
abbrev mutual
  pub size : Tree → ℕ
  pub sizes : (n : ℕ) → Row n → ℕ
  pub depth : Tree → ℕ
  size (node n r) = suc (sizes n r)
  sizes _ end = zero
  sizes _ (more n (held t) r) = plus (size t) (plus (depth t) (sizes n r))
  depth (node _ end) = zero
  depth (node _ (more n (held t) r)) = suc (depth t)"##,
            r##"abbrev d1 : (n : ℕ) (t : Tree) (r : Row n) → Id ℕ (first (node (suc n) (more n (held t) r))) (suc (first t))
d1 n t r = refl
abbrev d2 : (n : ℕ) (r : Row n) → Id ℕ (size (node n r)) (suc (sizes n r))
d2 n r = refl
abbrev d3 : (n : ℕ) (t : Tree) (r : Row n) → Id ℕ (sizes (suc n) (more n (held t) r)) (plus (size t) (plus (depth t) (sizes n r)))
d3 n t r = refl
abbrev d4 : (n : ℕ) (t : Tree) (r : Row n) → Id ℕ (depth (node (suc n) (more n (held t) r))) (suc (depth t))
d4 n t r = refl"##,
        ],
    ),
    (
        // Less its hand term, whose `elim … as` the reader does not take.
        "S.st-rec-T8",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Bool : Type 0 where
  true false : Bool"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev mutual
  pub even : ℕ → Bool
  even zero = true
  even (suc n) = odd n
  pub odd : ℕ → Bool
  odd zero = false
  odd (suc n) = even n"##,
            r##"cl-1 : Id {0} Bool (even zero) true
cl-1 = refl
cl-2 : (n : ℕ) → Id {0} Bool (even (suc n)) (odd n)
cl-2 n = refl
cl-3 : Id {0} Bool (odd zero) false
cl-3 = refl
cl-4 : (n : ℕ) → Id {0} Bool (odd (suc n)) (even n)
cl-4 n = refl"##,
        ],
    ),
    (
        // Less its hand term, whose `elim … as` the reader does not take.
        "walk4.U14-term",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Bool : Type 0 where
  false : Bool
  true : Bool"##,
            r##"pub mod Prelude
pub mod src
pub mod hand
pub mod stated
pub mod agree"##,
            r##"abbrev mutual
  pub ev : ℕ → Bool
  ev zero = true
  ev (suc n) = od n
  pub od : ℕ → Bool
  od zero = false
  od (suc n) = ev n"##,
            r##"abbrev c1 : Id Bool (ev zero) true
c1 = refl
abbrev c2 : (n : ℕ) → Id Bool (ev (suc n)) (od n)
c2 n = refl
abbrev c3 : Id Bool (od zero) false
c3 = refl
abbrev c4 : (n : ℕ) → Id Bool (od (suc n)) (ev n)
c4 n = refl"##,
        ],
    ),
    (
        "11.9 (ii): a reach in each member (fx MutualFunctions, sizeT / sizeF, at no parameter)",
        &[r##"data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev plus : ℕ → ℕ → ℕ
plus zero n = n
plus (suc m) n = suc (plus m n)
mutual
  data Tree : Type 0 where
    node : ℕ → Forest → Tree
  data Forest : Type 0 where
    fnil : Forest
    fcons : Tree → Forest → Forest
abbrev mutual
  sizeT : ℕ → Tree → ℕ
  sizeT w (node a f) = suc (sizeF w f)
  sizeF : ℕ → Forest → ℕ
  sizeF w fnil = w
  sizeF w (fcons t f) = plus (sizeT zero t) (sizeF w f)
abbrev c1 : (w a : ℕ) (f : Forest) → Id ℕ (sizeT w (node a f)) (suc (sizeF w f))
c1 w a f = refl
abbrev c2 : (w : ℕ) → Id ℕ (sizeF w fnil) w
c2 w = refl
abbrev c3 : (w : ℕ) (t : Tree) (f : Forest) → Id ℕ (sizeF w (fcons t f)) (plus (sizeT zero t) (sizeF w f))
c3 w t f = refl"##],
    ),
    (
        "11.9 (ii): a parameter column at two positions, and a reach (fx MutualFunctions, sizeT / sizeF)",
        &[r##"data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev plus : ℕ → ℕ → ℕ
plus zero n = n
plus (suc m) n = suc (plus m n)
mutual
  data Tree (A : Type 0) : Type 0 where
    node : A → Forest A → Tree A
  data Forest (A : Type 0) : Type 0 where
    fnil : Forest A
    fcons : Tree A → Forest A → Forest A
abbrev mutual
  sizeT : (A : Type 0) → ℕ → Tree A → ℕ
  sizeT A w (node a f) = suc (sizeF w A f)
  sizeF : ℕ → (A : Type 0) → Forest A → ℕ
  sizeF w A fnil = w
  sizeF w A (fcons t f) = plus (sizeT A zero t) (sizeF w A f)
abbrev c1 : (A : Type 0) (w : ℕ) (a : A) (f : Forest A) → Id ℕ (sizeT A w (node a f)) (suc (sizeF w A f))
c1 A w a f = refl
abbrev c2 : (A : Type 0) (w : ℕ) → Id ℕ (sizeF w A fnil) w
c2 A w = refl
abbrev c3 : (A : Type 0) (w : ℕ) (t : Tree A) (f : Forest A) → Id ℕ (sizeF w A (fcons t f)) (plus (sizeT A zero t) (sizeF w A f))
c3 A w t f = refl"##],
    ),
    (
        "11.9 (ii): several members at one sort (fx SeveralFunctionsOfAMutualBlockMatchOnOneType, sum-tree and its three)",
        &[r##"data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev plus : ℕ → ℕ → ℕ
plus zero n = n
plus (suc m) n = suc (plus m n)
mutual
  data Tree : Type 0 where
    node : ℕ → Forest → Tree
  data Forest : Type 0 where
    fnil : Forest
    fcons : Tree → Forest → Forest
abbrev mutual
  sumT : Tree → ℕ
  sumT (node n f) = plus n (sumF f)
  sumF : Forest → ℕ
  sumF fnil = zero
  sumF (fcons t f) = plus (sumT t) (sumF f)
  trees : Forest → ℕ
  trees fnil = zero
  trees (fcons t f) = suc (plus (nodes t) (trees f))
  nodes : Tree → ℕ
  nodes (node n f) = trees f
abbrev c1 : (n : ℕ) (f : Forest) → Id ℕ (sumT (node n f)) (plus n (sumF f))
c1 n f = refl
abbrev c2 : (t : Tree) (f : Forest) → Id ℕ (sumF (fcons t f)) (plus (sumT t) (sumF f))
c2 t f = refl
abbrev c3 : (t : Tree) (f : Forest) → Id ℕ (trees (fcons t f)) (suc (plus (nodes t) (trees f)))
c3 t f = refl
abbrev c4 : (n : ℕ) (f : Forest) → Id ℕ (nodes (node n f)) (trees f)
c4 n f = refl"##],
    ),
    (
        "11.9 (ii): an index in each member (fx MutualFunctions, dE / dO)",
        &[r##"data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev plus : ℕ → ℕ → ℕ
plus zero n = n
plus (suc m) n = suc (plus m n)
mutual
  data Even : ℕ → Type 0 where
    ezero : Even zero
    esuc : (n : ℕ) → Odd n → Even (suc n)
  data Odd : ℕ → Type 0 where
    osuc : (n : ℕ) → Even n → Odd (suc n)
abbrev mutual
  dE : (n : ℕ) → Even n → ℕ
  dE k ezero = zero
  dE k (esuc n o) = suc (dO n o)
  dO : (n : ℕ) → Odd n → ℕ
  dO k (osuc n e) = suc (dE n e)
abbrev c1 : Id ℕ (dE zero ezero) zero
c1 = refl
abbrev c2 : (n : ℕ) (o : Odd n) → Id ℕ (dE (suc n) (esuc n o)) (suc (dO n o))
c2 n o = refl
abbrev c3 : (n : ℕ) (e : Even n) → Id ℕ (dO (suc n) (osuc n e)) (suc (dE n e))
c3 n e = refl"##],
    ),
    (
        "11.9.8: a member's own call that repeats at y and descends beneath (fx MutualMemoBeneathSharedRoot)",
        &[r##"data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
abbrev plus : ℕ → ℕ → ℕ
plus zero n = n
plus (suc m) n = suc (plus m n)
mutual
  data Tr : Type 0 where
    nd : Fo → Tr
  data Fo : Type 0 where
    fn : Fo
    fc : Tr → Fo → Fo
abbrev mutual
  st : Tr → ℕ → ℕ
  st (nd f) zero = sf f zero
  st (nd f) (suc zero) = suc (sf f zero)
  st (nd f) (suc (suc n)) = plus (suc (st (nd f) n)) (sf f n)
  sf : Fo → ℕ → ℕ
  sf fn n = n
  sf (fc t f) n = plus (st t n) (sf f n)
abbrev c1 : (f : Fo) → Id ℕ (st (nd f) zero) (sf f zero)
c1 f = refl
abbrev c2 : (f : Fo) (n : ℕ) → Id ℕ (st (nd f) (suc (suc n))) (plus (suc (st (nd f) n)) (sf f n))
c2 f n = refl
abbrev c3 : (t : Tr) (f : Fo) (n : ℕ) → Id ℕ (sf (fc t f) n) (plus (st t n) (sf f n))
c3 t f n = refl"##],
    ),
    (
        "att-hits M3c, base: two parameter columns, the second's type naming the first",
        &[r##"data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data Wq (F : Type 0) (Q : F → Type 0) (u : F) (v : Q u) : Type 0 where
  qz : Wq F Q u v
  qs : Wq F Q u v → Wq F Q u v
mod _ (FF : Type 0) (QF : FF → Type 0) where
  abbrev mutual
    f : (u : FF) (v : QF u) → Wq FF QF u v → ℕ → ℕ
    f u v qz n = n
    f u v (qs t) n = g u v t (suc n)
    g : (u : FF) (v : QF u) → Wq FF QF u v → ℕ → ℕ
    g u v qz n = zero
    g u v (qs t) n = f u v t n
  abbrev c1 : (u : FF) (v : QF u) (n : ℕ) → Id ℕ (f u v qz n) n
  c1 u v n = refl
  abbrev c2 : (u : FF) (v : QF u) (t : Wq FF QF u v) (n : ℕ) → Id ℕ (f u v (qs t) n) (g u v t (suc n))
  c2 u v t n = refl
  abbrev c3 : (u : FF) (v : QF u) (t : Wq FF QF u v) (n : ℕ) → Id ℕ (g u v (qs t) n) (f u v t n)
  c3 u v t n = refl"##],
    ),
];

const REFUSED: &[(&str, &str, &[&str])] = &[
    (
        "R.21.2.8-parameter-in-the-reach",
        "ParametersInTheReach",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data L (b : ℕ) : Type 0 where
  l0 : L b
  l1 : L b → L b"##,
            r##"pub mod Prelude
pub mod src"##,
            r##"abbrev pub f : (a b : ℕ) → L b → ℕ
f a b l0 = a
f a b (l1 t) = f (suc a) b t"##,
        ],
    ),
    (
        "R.21.2.22-index-variable-in-ps",
        "ParametersInTheReach",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data D (p : ℕ) : ℕ → Type 0 where
  d0 : (k : ℕ) → D p k
  d1 : (k : ℕ) → D p k → D p k"##,
            r##"pub mod Prelude
pub mod src"##,
            r##"abbrev pub f : (a : ℕ) → D a a → ℕ
f a (d0 k) = zero
f a (d1 k t) = suc (f a t)"##,
        ],
    ),
    (
        "R.21.2.22-neutral-index-no-parameter",
        "IndexLeaf",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data D2 : ℕ → Type 0 where
  d0 : (m : ℕ) → D2 m
  d1 : (m : ℕ) → D2 m → D2 m"##,
            r##"pub mod Prelude
pub mod src"##,
            r##"mod _ (k : ℕ → ℕ) where
  abbrev pub gd : (x : ℕ) → D2 (k x) → ℕ
  gd x (d0 m) = zero
  gd x (d1 m t) = suc (gd x t)"##,
        ],
    ),
    (
        "R.21.2.22-neutral-index-over-ps",
        "IndexLeaf",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data D (p : ℕ) : ℕ → Type 0 where
  d0 : (k : ℕ) → D p k
  d1 : (k : ℕ) → D p k → D p k"##,
            r##"pub mod Prelude
pub mod src"##,
            r##"mod _ (k : ℕ → ℕ) where
  abbrev pub f : (a : ℕ) → D a (k a) → ℕ
  f a (d0 j) = zero
  f a (d1 j t) = suc (f a t)"##,
        ],
    ),
    (
        "R.21.2.6-call-descends-on-a-blank",
        "NotStructural",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Q (x : ℕ) : Type 0 where
  q : Q x
abbrev pub down : {n : ℕ} → Q (suc n) → Q n
down v = q"##,
            r##"pub mod Prelude
pub mod src"##,
            r##"abbrev pub f : {n : ℕ} → Q n → ℕ
f {n = zero} v = zero
f {n = suc n} v = f (down v)"##,
        ],
    ),
    (
        "R.21.2.26-pattern-sent-to-another-variable",
        "NotStructural",
        &[
            r##"pub data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
pub data Holds : ℕ → Type 0 where
  holds : (n : ℕ) → Holds n"##,
            r##"pub mod Prelude
pub mod src"##,
            r##"abbrev pub hs : (n : ℕ) → Holds n → ℕ
hs n (holds zero) = zero
hs n (holds (suc m)) = hs m (holds m)"##,
        ],
    ),
    (
        "11.9.3, 3: a fixed parameter beside a parameter column, in members a call joins",
        "MutualBlock",
        &[r##"data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data Li (A : Type 0) : Type 0 where
  nl : Li A
  cn : A → Li A → Li A
abbrev mutual
  f : Li ℕ → ℕ
  f nl = zero
  f (cn a t) = g ℕ t
  g : (A : Type 0) → Li A → ℕ
  g A nl = zero
  g A (cn a t) = g A t"##],
    ),
    (
        "R.18.3-MutualBlock-two-data-types (the harness's text: its calls descend nowhere, so 11.9.2 refuses first)",
        "NotStructural",
        &[r##"data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data Bool : Type 0 where
  true : Bool
  false : Bool
data Li (A : Type 0) : Type 0 where
  nl : Li A
  cn : A → Li A → Li A
abbrev mutual
  f : ℕ → ℕ
  f zero = zero
  f (suc n) = g (cn n nl)
  g : Li ℕ → ℕ
  g nl = zero
  g (cn n l) = f n"##],
    ),
];

// ---- 11.9.2, 3: a block with no tuple is refused for the reason that holds, where that reason is

/// A block's refusal in a line: where it stands, and all its data. Members, calls and columns are counted from 0, the calls through
/// the block in the text's order.
fn in_a_line(block: &[Function<M>], why: &Why<M>, at: Span) -> String {
    let member = block.iter().find(|f| f.at == at);
    let mut calls = (block.iter().flat_map(|f| &f.clauses)).flat_map(|clause| &clause.calls);
    let stands = match (member, calls.find(|call| call.at == at)) {
        (Some(f), _) => format!("member {}", f.id.0),
        (None, Some(call)) => format!("call {}", call.id.0),
        (None, None) => "neither a member nor a call".to_owned(),
    };
    let data = match why {
        Why::NotStructural { call, columns, .. } => {
            let columns = columns
                .iter()
                .map(|c| format!("{} {:?}", c.place.column, c.does));
            let columns: Vec<String> = columns.collect();
            format!(
                "call {} of member {}: {}",
                call.id.0,
                call.of.0,
                columns.join(", ")
            )
        }
        Why::NoRecursionVariable {
            member,
            barred,
            calls,
            called,
        } => {
            let barred = barred
                .iter()
                .map(|b| format!("{} {:?}", b.place.column, b.bar));
            let barred: Vec<String> = barred.collect();
            let barred = barred.join(", ");
            format!(
                "member {}: [{barred}], calls: {calls}, called: {called}",
                member.0
            )
        }
        Why::NoChoiceServes { calls } => {
            let pair = |p: &crate::why::Across<M>| {
                let barred = |bar: Option<crate::why::Bar>| {
                    bar.map_or(String::new(), |b| format!(" ({b:?})"))
                };
                let (from, to) = (barred(p.from_barred), barred(p.to_barred));
                format!("{}{from} to {}{to}", p.from.column, p.to)
            };
            let call = |c: &crate::why::Pulls<M>| {
                let pairs: Vec<String> = c.descends.iter().map(pair).collect();
                let (id, caller, of) = (c.call.id.0, c.caller.0, c.call.of.0);
                format!(
                    "call {id} in member {caller} of member {of}: {}",
                    pairs.join(", ")
                )
            };
            calls.iter().map(call).collect::<Vec<String>>().join("; ")
        }
        _ => String::new(),
    };
    format!("at {stands}: {} {data}", why.name())
}

/// What the one block of functions in `BLOCKS_OVER` and then `block` ends in: "admitted", or [`in_a_line`].
fn the_block_ends_in(block: &str) -> String {
    let mut p = Program::new();
    let serve: Serve = Rc::new(rec::serve);
    let mut compile = |m: &mut Model, f: &Function<M>| {
        tree::compile(m, f).map_err(|_| "a function before the block is not admitted".to_owned())
    };
    p.compile_block = Some(Rc::new(|m, block| {
        tree::compile_block(m, block).map_err(|ended| match ended {
            Ended::Refused(failed) => {
                let (why, _, at, _) = failed.into_parts();
                in_a_line(block, &why, at)
            }
            Ended::Stopped(_) => "a stop".to_owned(),
        })
    }));
    match p.read(&format!("{BLOCKS_OVER}{block}"), &serve, &mut compile) {
        Ok(()) if p.statements.iter().all(|holds| holds.1) => "admitted".to_owned(),
        Ok(()) => "admitted, and a clause does not hold of the term".to_owned(),
        Err(line) => line,
    }
}

const BLOCKS_OVER: &str = r##"data ℕ : Type 0 where
  zero : ℕ
  suc : ℕ → ℕ
data Bool : Type 0 where
  true : Bool
  false : Bool
data ⊥ : Type 0 where
abbrev plus : ℕ → ℕ → ℕ
plus zero n = n
plus (suc m) n = suc (plus m n)
mutual
  data T1 : Type 0 where
    t0 : T1
    t1 : T2 → T1
  data T2 : Type 0 where
    u0 : T2
    u1 : T1 → T2 → T2
  data T3 : Type 0 where
    base : T3
    loop : (i : 𝕀) → T3 [ i = 0 ↦ base | i = 1 ↦ base ]
"##;

/// What is wrong with the block; the block; [`in_a_line`]; and the block mended, which is admitted.
const NO_TUPLE: &[(&str, &str, &str, &str)] = &[
    (
        "the second member's call of the first passes no part of its clause's pattern; the first member's call is blameless",
        r##"abbrev mutual
  f : ℕ → ℕ
  f zero = zero
  f (suc n) = g n
  g : ℕ → ℕ
  g zero = zero
  g (suc n) = f (suc (suc n))"##,
        "at call 1: NotStructural call 1 of member 0: 0 Neither",
        r##"abbrev mutual
  f : ℕ → ℕ
  f zero = zero
  f (suc n) = g n
  g : ℕ → ℕ
  g zero = zero
  g (suc n) = f n"##,
    ),
    (
        "the second member's call of itself passes no part; it repeats where no constructor is written, which is no column to recurse on",
        r##"abbrev mutual
  fa : (t : ℕ) → T1 → ℕ
  fa t t0 = t
  fa t (t1 b) = fb t b
  fb : (t : ℕ) → T2 → ℕ
  fb t u0 = t
  fb t (u1 x r) = plus (fa t x) (fb t u0)"##,
        "at call 2: NotStructural call 2 of member 1: 1 Neither",
        r##"abbrev mutual
  fa : (t : ℕ) → T1 → ℕ
  fa t t0 = t
  fa t (t1 b) = fb t b
  fb : (t : ℕ) → T2 → ℕ
  fb t u0 = t
  fb t (u1 x r) = plus (fa t x) (fb t r)"##,
    ),
    (
        "of two calls that pass no part, the first in the text",
        r##"abbrev mutual
  f : ℕ → ℕ
  f zero = zero
  f (suc n) = g n
  g : ℕ → ℕ
  g zero = zero
  g (suc n) = plus (f (suc n)) (g (suc (suc n)))"##,
        "at call 1: NotStructural call 1 of member 0: 0 Neither",
        r##"abbrev mutual
  f : ℕ → ℕ
  f zero = zero
  f (suc n) = g n
  g : ℕ → ℕ
  g zero = zero
  g (suc n) = plus (f n) (g n)"##,
    ),
    (
        "a member that matches nothing, which the block calls",
        r##"abbrev mutual
  f : ℕ → ℕ
  f x = x
  g : ℕ → ℕ
  g zero = zero
  g (suc n) = f n"##,
        "at member 0: NoRecursionVariable member 0: [], calls: false, called: true",
        r##"abbrev f : ℕ → ℕ
f x = x
abbrev g : ℕ → ℕ
g zero = zero
g (suc n) = f n"##,
    ),
    (
        "a member that matches nothing, calls the block and is called by it",
        r##"abbrev mutual
  f : ℕ → ℕ
  f zero = zero
  f (suc n) = g n
  g : ℕ → ℕ
  g n = f n"##,
        "at member 1: NoRecursionVariable member 1: [], calls: true, called: true",
        r##"abbrev f : ℕ → ℕ
f zero = zero
f (suc n) = f n
abbrev g : ℕ → ℕ
g n = f n"##,
    ),
    (
        "a call descends only from a column on which its caller cannot recurse: a variable in some clause, and no Below",
        r##"abbrev mutual
  a : T1 → Bool → ℕ
  a t0 true = zero
  a (t1 x) true = b x
  a y false = zero
  b : T2 → ℕ
  b u0 = zero
  b (u1 x r) = a x true"##,
        "at call 0: NoChoiceServes call 0 in member 0 of member 1: 0 (NoBelow { closed_by: Mutual, in_every_clause: false }) to 0",
        r##"abbrev mutual
  a : T1 → Bool → ℕ
  a t0 true = zero
  a (t1 x) true = b x
  a t0 false = zero
  a (t1 x) false = zero
  b : T2 → ℕ
  b u0 = zero
  b (u1 x r) = a x true"##,
    ),
    (
        "a call descends only to a column at which its callee writes no constructor",
        r##"abbrev mutual
  f : ℕ → ℕ
  f zero = zero
  f (suc n) = g n zero
  g : ℕ → ℕ → ℕ
  g a zero = zero
  g a (suc b) = f b"##,
        "at call 0: NoChoiceServes call 0 in member 0 of member 1: 0 to 0 (NoConstructor)",
        r##"abbrev mutual
  f : ℕ → ℕ
  f zero = zero
  f (suc n) = g zero n
  g : ℕ → ℕ → ℕ
  g a zero = zero
  g a (suc b) = f b"##,
    ),
    (
        "a call descends only to a column of its callee's before which another is matched in every clause, at a type with no Below",
        r##"abbrev mutual
  a : ℕ → T1 → ℕ
  a zero t0 = zero
  a zero (t1 x) = zero
  a (suc n) t0 = zero
  a (suc n) (t1 x) = b n x
  b : ℕ → T2 → ℕ
  b zero u0 = zero
  b zero (u1 y r) = zero
  b (suc m) u0 = zero
  b (suc m) (u1 y r) = a (suc m) y"##,
        "at call 1: NoChoiceServes call 1 in member 1 of member 0: 1 to 1 (NoBelow { closed_by: Mutual, in_every_clause: true })",
        r##"abbrev mutual
  a : T1 → ℕ → ℕ
  a t0 zero = zero
  a (t1 x) zero = zero
  a t0 (suc n) = zero
  a (t1 x) (suc n) = b n x
  b : ℕ → T2 → ℕ
  b zero u0 = zero
  b zero (u1 y r) = zero
  b (suc m) u0 = zero
  b (suc m) (u1 y r) = a y (suc m)"##,
    ),
    (
        "two calls in one member descend from two columns; the third call is dropped",
        r##"abbrev mutual
  f : ℕ → ℕ → ℕ
  f zero b = zero
  f (suc a) zero = zero
  f (suc a) (suc b) = plus (g a) (g b)
  g : ℕ → ℕ
  g zero = zero
  g (suc n) = f n n"##,
        "at call 0: NoChoiceServes call 0 in member 0 of member 1: 0 to 0; call 1 in member 0 of member 1: 1 to 0",
        r##"abbrev mutual
  f : ℕ → ℕ → ℕ
  f zero b = zero
  f (suc a) zero = zero
  f (suc a) (suc b) = plus (g a) (g a)
  g : ℕ → ℕ
  g zero = zero
  g (suc n) = f n n"##,
    ),
    (
        "a member's call of itself and its call of a sibling descend from two columns",
        r##"abbrev mutual
  f : ℕ → ℕ → ℕ
  f zero b = zero
  f (suc a) zero = g a
  f (suc a) (suc b) = f (suc (suc a)) b
  g : ℕ → ℕ
  g zero = zero
  g (suc m) = f m m"##,
        "at call 0: NoChoiceServes call 0 in member 0 of member 1: 0 to 0; call 1 in member 0 of member 0: 1 to 1",
        r##"abbrev mutual
  f : ℕ → ℕ → ℕ
  f zero b = zero
  f (suc a) zero = g a
  f (suc a) (suc b) = f a b
  g : ℕ → ℕ
  g zero = zero
  g (suc m) = f m m"##,
    ),
    (
        "each call has its pairs of eligible columns, and no tuple serves both",
        r##"abbrev mutual
  f : ℕ → ℕ → ℕ
  f zero b = zero
  f (suc a) zero = zero
  f (suc a) (suc b) = g a b
  g : ℕ → ℕ → ℕ
  g zero b = zero
  g (suc a) zero = zero
  g (suc a) (suc b) = f b a"##,
        "at call 0: NoChoiceServes call 0 in member 0 of member 1: 0 to 0, 1 to 1; call 1 in member 1 of member 0: 0 to 1, 1 to 0",
        r##"abbrev mutual
  f : ℕ → ℕ → ℕ
  f zero b = zero
  f (suc a) zero = zero
  f (suc a) (suc b) = g a b
  g : ℕ → ℕ → ℕ
  g zero b = zero
  g (suc a) zero = zero
  g (suc a) (suc b) = f a b"##,
    ),
    (
        "a call into a member at a column from which that member's own call cannot descend",
        r##"abbrev mutual
  f : ℕ → ℕ
  f zero = zero
  f (suc n) = g n (suc zero)
  g : ℕ → ℕ → ℕ
  g zero b = zero
  g (suc a) zero = zero
  g (suc a) (suc b) = g (suc (suc a)) b"##,
        "at call 0: NoChoiceServes call 0 in member 0 of member 1: 0 to 0; call 1 in member 1 of member 1: 1 to 1",
        r##"abbrev mutual
  f : ℕ → ℕ
  f zero = zero
  f (suc n) = g (suc zero) n
  g : ℕ → ℕ → ℕ
  g zero b = zero
  g (suc a) zero = zero
  g (suc a) (suc b) = g (suc (suc a)) b"##,
    ),
];

#[test]
fn a_block_with_no_tuple_is_refused_for_the_reason_that_holds_where_it_holds() {
    let mut wrong = Vec::new();
    for (what, block, line, mended) in NO_TUPLE {
        for (text, wanted) in [(block, *line), (mended, "admitted")] {
            let ends_in = the_block_ends_in(text);
            if ends_in != wanted {
                wrong.push(format!(
                    "{what}:\n{text}\n  wanted: {wanted}\n  it is:  {ends_in}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
