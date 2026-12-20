// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! Section 11 on the model: the two worked examples (N2l, E4l), the texts of 11.5's "Why each part is
//! as it is", what the reading of the indices refuses, the pool (11.3), 11.8's steps, whole functions
//! through the tree, and functions declared together (11.9).
//!
//! Prose and test names count columns from 1; the code counts them from 0.

use std::rc::Rc;

use super::{Placed, descends_at, left_at_a_leaf, place, serve, takes, takes_by_the_calls_choice};
use crate::model::prelude::Prelude;
use crate::model::{ConId, M, Span, Val, VarId};
use crate::sem::{Bound, Hint, Sem, SortOf, Typed};
use crate::state::{
    Carried, ColumnThen, Down, Entry, NodeKind, NodeRecord, Nodes, Part, Parts, Present, Recursion,
    Role, Served, SlotRow, State, Variable,
};
use crate::text::{
    Body, Call, CallArg, CallId, Clause, ClauseId, Form, Function, FunctionId, Named, Pat,
    PatPlace, PatStep, PatVar, Plicity, Unserved,
};
use crate::tree::{Alive, at_the_root};
use crate::why::{Descent, Ended, Why};

// ---- the text, written shortly

fn v(n: u32) -> Pat<M> {
    Pat::Variable {
        name: PatVar(n),
        at: Span(n),
    }
}

fn c(con: ConId, explicit: Vec<Pat<M>>) -> Pat<M> {
    Pat::Con {
        cons: vec![con],
        explicit: explicit.into(),
        named: Vec::new().into(),
        at: Span(0),
    }
}

fn rv(n: u32) -> CallArg<M> {
    CallArg::Variable(PatVar(n), 0)
}

fn rc(con: ConId, explicit: Vec<CallArg<M>>) -> CallArg<M> {
    CallArg::Con {
        cons: vec![con],
        explicit: explicit.into(),
        named: Vec::new().into(),
    }
}

fn call(id: u32, args: Vec<CallArg<M>>) -> Call<M> {
    Call {
        id: CallId(id),
        at: Span(100 + id),
        of: FunctionId(0),
        args,
    }
}

fn clause(id: u32, explicit: Vec<Pat<M>>, calls: Vec<Call<M>>) -> Clause<M> {
    Clause {
        id: ClauseId(id),
        at: Span(0),
        explicit,
        named: Vec::new(),
        body: Body::Term,
        calls,
    }
}

fn function(ty: Val, binders: Vec<Plicity>, clauses: Vec<Clause<M>>) -> Function<M> {
    Function {
        id: FunctionId(0),
        at: Span(0),
        ty,
        explicit: binders.iter().filter(|b| **b == Plicity::Explicit).count(),
        binders,
        clauses,
    }
}

/// `(x₁ : A₁) … → result`, each type given over the values of the earlier binders.
fn pi(
    p: &mut Prelude,
    binders: Vec<(&str, Box<dyn Fn(&mut Prelude, &[Val]) -> Val>)>,
    result: Val,
) -> Val {
    let (mut vars, mut values) = (Vec::new(), Vec::new());
    for (name, ty) in binders {
        let ty = ty(p, &values);
        let (x, value) = p.m.generic(name, ty);
        vars.push(x);
        values.push(value);
    }
    vars.into_iter()
        .rev()
        .fold(result, |cod, x| p.m.pi_value(x, cod))
}

fn all(f: &Function<M>) -> Unserved {
    Unserved {
        own: f
            .clauses
            .iter()
            .flat_map(|c| c.calls.iter().map(|call| call.id))
            .collect(),
        pools: Vec::new(),
    }
}

fn only(ids: &[u32]) -> Unserved {
    Unserved {
        own: ids.iter().map(|id| CallId(*id)).collect(),
        pools: Vec::new(),
    }
}

fn root(p: &mut Prelude, f: &Function<M>) -> State<M> {
    match State::initial(&mut p.m, Form::Clauses, f) {
        Ok(st) => st,
        Err(_) => panic!("the root is refused"),
    }
}

fn key(st: &State<M>, i: usize) -> VarId {
    st.delta[i].key()
}

fn placed(
    p: &mut Prelude,
    f: &Function<M>,
    st: &State<M>,
    column: usize,
    s: &Unserved,
) -> Result<Placed<M>, Why<M>> {
    let alive = at_the_root(st, f);
    match place(&mut p.m, f, st, Some(key(st, column)), &alive, s) {
        Ok(placed) => Ok(placed),
        Err(Ended::Refused(failed)) => Err(failed.into_parts().0),
        Err(Ended::Stopped(_)) => panic!("a judgment stopped"),
    }
}

fn calls_of(serves: &[Served<M>]) -> Vec<u32> {
    serves.iter().map(|served| served.call.0).collect()
}

fn steps_of(served: &Served<M>) -> Vec<(ConId, usize, usize)> {
    served
        .steps
        .iter()
        .map(|d| (d.con, d.field, d.nth))
        .collect()
}

const E: Plicity = Plicity::Explicit;
const I: Plicity = Plicity::Implicit;

// ---- worked example 1 (N2l)

/// `f x zero = zero ; f zero (suc n) = f zero n ; f (suc m) (suc n) = plus (f m (suc n)) (f (suc m) n)`
fn n2l(p: &mut Prelude) -> Function<M> {
    let (zero, suc, nat) = (p.zero, p.suc, p.nat);
    let ty = pi(
        p,
        vec![
            ("x₁", Box::new(move |_, _| nat)),
            ("x₂", Box::new(move |_, _| nat)),
        ],
        nat,
    );
    function(
        ty,
        vec![E, E],
        vec![
            clause(0, vec![v(0), c(zero, vec![])], vec![]),
            clause(
                1,
                vec![c(zero, vec![]), c(suc, vec![v(0)])],
                vec![call(0, vec![rc(zero, vec![]), rv(0)])],
            ),
            clause(
                2,
                vec![c(suc, vec![v(0)]), c(suc, vec![v(1)])],
                vec![
                    call(1, vec![rv(0), rc(suc, vec![rv(1)])]),
                    call(2, vec![rc(suc, vec![rv(0)]), rv(1)]),
                ],
            ),
        ],
    )
}

#[test]
fn n2l_the_root_is_ind_on_column_2_and_the_call_that_is_left_starts_the_reach() {
    let mut p = Prelude::new();
    let f = n2l(&mut p);
    let st = root(&mut p, &f);
    let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 1, &all(&f)) else {
        panic!("ind x₂")
    };
    assert_eq!(calls_of(&at.serves), vec![0, 2]);
    assert_eq!(steps_of(&at.serves[0]), vec![(p.suc, 0, 0)]);
    // `f m (suc n)` is left, stands beneath suc's hypothesis, and does not repeat at column 1
    assert_eq!(at.reach, vec![key(&st, 0)]);
    // at column 1, of Σ, the first call writes the pattern again, and so does the third
    assert_eq!(at.serves[0].repeats, vec![0]);
    assert_eq!(at.serves[1].repeats, vec![0]);
}

/// A variable of Δ at a place.
fn entry(b: Bound<M>, role: Role<M>, place: Option<PatPlace<M>>) -> Entry<M> {
    Entry::Variable(Variable {
        bound: b,
        sort: SortOf::Kan(0),
        role,
        place,
    })
}

fn row(b: Bound<M>) -> SlotRow<M> {
    SlotRow {
        held: Carried::new(b.value, Some(b.ty), &Vec::new()),
        own: Some(b.var),
        implicit: false,
        parts: Parts::Whole,
    }
}

#[test]
fn n2l_in_suc_the_inner_node_is_ind_on_the_copy_and_binds_nothing_again() {
    let mut p = Prelude::new();
    let f = n2l(&mut p);
    // n , h , x° ⊢ ℕ
    let mut st = State::empty(Form::Clauses, p.nat);
    let n = Bound::fresh(&mut p.m, p.nat, Hint::Nothing);
    let to_nat = p.m.arrow(p.nat, p.nat);
    let h = Bound::fresh(&mut p.m, to_nat, Hint::Nothing);
    let x = Bound::fresh(&mut p.m, p.nat, Hint::Nothing);
    let node = crate::state::NodeId(0);
    let at_n = PatPlace::column(1).then(PatStep::Con(p.suc, 0));
    st.delta = vec![
        entry(n, Role::Argument, Some(at_n)),
        entry(h, Role::Hypothesis { node, field: 0 }, None),
        entry(x, Role::Copy { node }, Some(PatPlace::column(0))),
    ];
    let column_1 = st.label.add(row(x));
    let inner = st.label.add(row(n));
    let suc_n = p.suc_value(n.value);
    let column_2 = st.label.add(SlotRow {
        held: st.label.held_from_now(suc_n, Some(p.nat)),
        own: None,
        implicit: false,
        parts: Parts::Con(p.suc, vec![inner]),
    });
    st.label.columns = vec![column_1, column_2];
    let alive: Vec<Alive<M>> = [1, 2]
        .iter()
        .map(|&k| {
            let mut alive = Alive::new(ClauseId(k));
            let pattern = f.clauses[k as usize].explicit[0].clone();
            alive.constrain(column_1, pattern, PatPlace::column(0));
            alive
        })
        .collect();
    let Ok(Placed::Ind(at)) = place(&mut p.m, &f, &st, Some(x.var), &alive, &only(&[1])) else {
        panic!("ind x°")
    };
    assert_eq!(calls_of(&at.serves), vec![1]);
    assert!(at.reach.is_empty());
}

// ---- worked example 2 (E4l)

/// `g n v true = zero ; g n nil false = zero ; g n (cons m a nil) false = zero ;
/// g n (cons m a (cons k b u)) false = suc (g k u false)`, A in Γ.
fn e4l(p: &mut Prelude) -> Function<M> {
    e4l_over(p).0
}

/// E4l, with its A.
fn e4l_over(p: &mut Prelude) -> (Function<M>, VarId) {
    let (nil, cons, tt, ff, nat, bool_ty) = (p.nil, p.cons, p.tt, p.ff, p.nat, p.bool_ty);
    let (a_var, a) = p.m.outer("A", p.type0);
    let ty = pi(
        p,
        vec![
            ("n", Box::new(move |_, _| nat)),
            ("v", Box::new(move |p, xs| p.vec_ty(a, xs[0]))),
            ("b", Box::new(move |_, _| bool_ty)),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E, E, E],
        vec![
            clause(0, vec![v(0), v(1), c(tt, vec![])], vec![]),
            clause(1, vec![v(0), c(nil, vec![]), c(ff, vec![])], vec![]),
            clause(
                2,
                vec![
                    v(0),
                    c(cons, vec![v(1), v(2), c(nil, vec![])]),
                    c(ff, vec![]),
                ],
                vec![],
            ),
            clause(
                3,
                vec![
                    v(0),
                    c(cons, vec![v(1), v(2), c(cons, vec![v(3), v(4), v(5)])]),
                    c(ff, vec![]),
                ],
                vec![call(0, vec![rv(3), rv(5), rc(ff, vec![])])],
            ),
        ],
    );
    (f, a_var)
}

#[test]
fn e4l_rec_on_a_variable_that_is_not_the_split_variable_with_a_reach() {
    let mut p = Prelude::new();
    let f = e4l(&mut p);
    let st = root(&mut p, &f);
    let Ok(Placed::Rec { y, at }) = placed(&mut p, &f, &st, 2, &all(&f)) else {
        panic!("rec v")
    };
    assert_eq!(y, key(&st, 1));
    assert_eq!(at.reach, vec![key(&st, 0)]);
    assert_eq!(calls_of(&at.serves), vec![0]);
    assert_eq!(
        steps_of(&at.serves[0]),
        vec![(p.cons, 2, 0), (p.cons, 2, 0)]
    );
    assert!(at.serves[0].repeats.is_empty());
    // one yes for each parameter of Vec (11.5, premise 1)
    assert_eq!(at.parameters.len(), 1);
}

// ---- 11.5, "Why each part is as it is"

#[test]
fn a_call_that_is_left_beneath_a_case_with_no_hypothesis_is_not_counted() {
    // D (x : ℕ) : Type ; dz : D x ; ds : D x → D x
    // f x (ds v) = f x v ; f zero dz = zero ; f (suc m) dz = f m dz
    let mut p = Prelude::new();
    let (x, x_value) = p.m.generic("x", p.nat);
    let d = p.m.declare_data("D", 0, vec![x], vec![]);
    let dz = p.m.declare_con(d, "dz", vec![], vec![]);
    let d_x = p.m.data_value(d, vec![x_value], vec![]);
    let (r, _) = p.m.generic("r", d_x);
    let ds = p.m.declare_con(d, "ds", vec![(r, false)], vec![]);
    let (zero, suc, nat) = (p.zero, p.suc, p.nat);
    let ty = pi(
        &mut p,
        vec![
            ("x", Box::new(move |_, _| nat)),
            (
                "y",
                Box::new(move |p, xs| p.m.data_value(d, vec![xs[0]], vec![])),
            ),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E, E],
        vec![
            clause(
                0,
                vec![v(0), c(ds, vec![v(1)])],
                vec![call(0, vec![rv(0), rv(1)])],
            ),
            clause(1, vec![c(zero, vec![]), c(dz, vec![])], vec![]),
            clause(
                2,
                vec![c(suc, vec![v(0)]), c(dz, vec![])],
                vec![call(1, vec![rv(0), rc(dz, vec![])])],
            ),
        ],
    );
    let st = root(&mut p, &f);
    let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 1, &all(&f)) else {
        panic!("ind y")
    };
    assert_eq!(calls_of(&at.serves), vec![0]);
    assert!(
        at.reach.is_empty(),
        "x, on which ps depends, is not generalized"
    );
}

/// `length {A} {n} (cons m x xs) = suc (length xs)`
fn length(p: &mut Prelude) -> Function<M> {
    let (cons, nil, nat, type0) = (p.cons, p.nil, p.nat, p.type0);
    let ty = pi(
        p,
        vec![
            ("A", Box::new(move |_, _| type0)),
            ("n", Box::new(move |_, _| nat)),
            ("v", Box::new(move |p, xs| p.vec_ty(xs[0], xs[1]))),
        ],
        nat,
    );
    function(
        ty,
        vec![I, I, E],
        vec![
            clause(0, vec![c(nil, vec![])], vec![]),
            clause(
                1,
                vec![c(cons, vec![v(0), v(1), v(2)])],
                vec![call(0, vec![CallArg::Blank, CallArg::Blank, rv(2)])],
            ),
        ],
    )
}

#[test]
fn length_the_index_and_not_the_text_tells_the_two_blanks_apart() {
    let mut p = Prelude::new();
    let f = length(&mut p);
    let st = root(&mut p, &f);
    let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 2, &all(&f)) else {
        panic!("ind v")
    };
    assert_eq!(at.reach, vec![key(&st, 1)], "n, and not A");
    assert_eq!(at.serves[0].repeats, vec![1]);
    // (11.8, 5's `refl` holds what a call has at n to the part's own index)
    assert_eq!(at.pinned, vec![key(&st, 1)]);
}

/// `f : Θ → ℕ` with the one clause `f … (fs k i) = f _ … i` on a last column at `Fin t`.
fn on_fin(
    p: &mut Prelude,
    before: Vec<(&str, Box<dyn Fn(&mut Prelude, &[Val]) -> Val>)>,
    index: Box<dyn Fn(&mut Prelude, &[Val]) -> Val>,
) -> Function<M> {
    let (fin, fs, nat) = (p.fin, p.fs, p.nat);
    let n = before.len() as u32;
    let mut binders = before;
    binders.push((
        "y",
        Box::new(move |p, xs| {
            let t = index(p, xs);
            p.m.data_value(fin, vec![], vec![t])
        }),
    ));
    let ty = pi(p, binders, nat);
    let mut patterns: Vec<Pat<M>> = (0..n).map(v).collect();
    patterns.push(c(fs, vec![v(n), v(n + 1)]));
    let mut args = vec![CallArg::Blank; n as usize];
    args.push(rv(n + 1));
    function(
        ty,
        vec![E; n as usize + 1],
        vec![clause(0, patterns, vec![call(0, args)])],
    )
}

#[test]
fn an_index_is_read_down_through_a_constructor() {
    let mut p = Prelude::new();
    let nat = p.nat;
    let f = on_fin(
        &mut p,
        vec![
            ("a", Box::new(move |_, _| nat)),
            ("n", Box::new(move |_, _| nat)),
        ],
        Box::new(|p, xs| p.suc_value(xs[1])),
    );
    let st = root(&mut p, &f);
    let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 2, &all(&f)) else {
        panic!("ind y")
    };
    assert_eq!(at.reach, vec![key(&st, 1)]);
}

#[test]
fn an_index_over_gamma_names_nothing() {
    let mut p = Prelude::new();
    let nat = p.nat;
    let endo = p.m.arrow(nat, nat);
    let (_, k) = p.m.outer("k", endo);
    let (_, a) = p.m.outer("a", nat);
    let f = on_fin(
        &mut p,
        vec![("x", Box::new(move |_, _| nat))],
        Box::new(move |p, _| p.m.apply(k, a).unwrap_or_else(|_| panic!("a stop"))),
    );
    let st = root(&mut p, &f);
    let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 1, &all(&f)) else {
        panic!("ind y")
    };
    assert!(at.reach.is_empty());
}

#[test]
fn a_neutral_index_over_the_functions_own_argument_is_refused() {
    // g : (x : ℕ) → Fin (k x) → ℕ, k in Γ
    let mut p = Prelude::new();
    let nat = p.nat;
    let endo = p.m.arrow(nat, nat);
    let (_, k) = p.m.outer("k", endo);
    let f = on_fin(
        &mut p,
        vec![("x", Box::new(move |_, _| nat))],
        Box::new(move |p, xs| p.m.apply(k, xs[0]).unwrap_or_else(|_| panic!("a stop"))),
    );
    let st = root(&mut p, &f);
    let Err(Why::IndexLeaf { path, .. }) = placed(&mut p, &f, &st, 1, &all(&f)) else {
        panic!("11.5, the indices, 5")
    };
    assert!(path.index == 0 && path.path.is_empty());
}

#[test]
fn an_index_variable_on_which_ps_depends_too_is_refused_at_premise_1() {
    // D (p : ℕ) : ℕ → Type ; d1 : (k : ℕ) → D p k → D p (suc k) ; f a (d1 k r) = f _ r at D a a
    let mut p = Prelude::new();
    let (param, param_value) = p.m.generic("p", p.nat);
    let (index, _) = p.m.generic("i", p.nat);
    let d = p.m.declare_data("D", 0, vec![param], vec![index]);
    let (k, k_value) = p.m.generic("k", p.nat);
    let d_k = p.m.data_value(d, vec![param_value], vec![k_value]);
    let (r, _) = p.m.generic("r", d_k);
    let suc_k = p.suc_value(k_value);
    let d1 =
        p.m.declare_con(d, "d1", vec![(k, false), (r, false)], vec![suc_k]);
    let nat = p.nat;
    let ty = pi(
        &mut p,
        vec![
            ("a", Box::new(move |_, _| nat)),
            (
                "y",
                Box::new(move |p, xs| p.m.data_value(d, vec![xs[0]], vec![xs[0]])),
            ),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E, E],
        vec![clause(
            0,
            vec![v(0), c(d1, vec![v(1), v(2)])],
            vec![call(0, vec![CallArg::Blank, rv(2)])],
        )],
    );
    let st = root(&mut p, &f);
    let Err(Why::ParametersInTheReach { parameter, .. }) = placed(&mut p, &f, &st, 1, &all(&f))
    else {
        panic!("11.5, 1")
    };
    assert_eq!(parameter, 0);
}

// ---- Law 2, and its one exception (11, "Stability")

/// What `place` says, in positions: the form, y, the reach, and each served call with its steps.
fn shape(placed: &Placed<M>, st: &State<M>) -> (u8, Option<usize>, Vec<usize>, Vec<(u32, usize)>) {
    let positions = |at: &crate::deriv::NodeAt<M>| {
        let reach = at.reach.iter().filter_map(|x| st.position(*x)).collect();
        let serves = at
            .serves
            .iter()
            .map(|x| (x.call.0, x.steps.len()))
            .collect();
        (reach, serves)
    };
    match placed {
        Placed::Nothing => (0, None, Vec::new(), Vec::new()),
        Placed::InsideACube(..) => panic!("no test has such a cube"),
        Placed::Ind(at) => {
            let (reach, serves) = positions(at);
            (1, None, reach, serves)
        }
        Placed::Rec { y, at } => {
            let (reach, serves) = positions(at);
            (2, st.position(*y), reach, serves)
        }
    }
}

#[test]
fn at_an_instance_of_gamma_the_search_says_the_same() {
    // E4l at A := ℕ
    let mut p = Prelude::new();
    let (mut f, a) = e4l_over(&mut p);
    let st = root(&mut p, &f);
    let base = placed(&mut p, &f, &st, 2, &all(&f)).ok().unwrap();
    let base = shape(&base, &st);
    f.ty =
        p.m.instance(f.ty, &[(a, p.nat)])
            .unwrap_or_else(|_| panic!("a stop"));
    let st = root(&mut p, &f);
    let instance = placed(&mut p, &f, &st, 2, &all(&f)).ok().unwrap();
    assert_eq!(base, shape(&instance, &st));
    assert_eq!(base, (2, Some(1), vec![0], vec![(0, 2)]));
}

#[test]
fn a_variable_at_an_index_whose_type_gets_one_element_no_longer_counts() {
    // W (F : Type 0) : F → Type 0 ; w1 : (t : F) → W F t → W F t
    // f x z (w1 t r) (cons m a u) = f x _ r u   at (x : F) (z : ℕ) (y : W F x) (v : Vec ℕ z) → ℕ
    let mut p = Prelude::new();
    let (param, param_value) = p.m.generic("F", p.type0);
    let (index, _) = p.m.generic("i", param_value);
    let w = p.m.declare_data("W", 0, vec![param], vec![index]);
    let (t, t_value) = p.m.generic("t", param_value);
    let w_t = p.m.data_value(w, vec![param_value], vec![t_value]);
    let (r, _) = p.m.generic("r", w_t);
    let w1 =
        p.m.declare_con(w, "w1", vec![(t, false), (r, false)], vec![t_value]);
    let (f_var, f_value) = p.m.outer("F", p.type0);
    let (nat, cons) = (p.nat, p.cons);
    let ty = pi(
        &mut p,
        vec![
            ("x", Box::new(move |_, _| f_value)),
            ("z", Box::new(move |_, _| nat)),
            (
                "y",
                Box::new(move |p, xs| p.m.data_value(w, vec![f_value], vec![xs[0]])),
            ),
            ("v", Box::new(move |p, xs| p.vec_ty(nat, xs[1]))),
        ],
        nat,
    );
    let mut f = function(
        ty,
        vec![E; 4],
        vec![clause(
            0,
            vec![
                v(0),
                v(1),
                c(w1, vec![v(2), v(3)]),
                c(cons, vec![v(4), v(5), v(6)]),
            ],
            vec![call(0, vec![rv(0), CallArg::Blank, rv(3), rv(6)])],
        )],
    );
    // at an open F the index x starts the reach, and z is inside it
    let st = root(&mut p, &f);
    let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 2, &all(&f)) else {
        panic!("ind y")
    };
    assert_eq!(at.reach, vec![key(&st, 0), key(&st, 1)]);
    // at F := ⊤ the reach is empty: the one exception (1.4)
    f.ty =
        p.m.instance(f.ty, &[(f_var, p.top)])
            .unwrap_or_else(|_| panic!("a stop"));
    let st = root(&mut p, &f);
    let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 2, &all(&f)) else {
        panic!("ind y")
    };
    assert!(at.reach.is_empty());
}

#[test]
fn an_index_at_a_type_with_one_element_names_nothing_however_it_is_spelled() {
    // D (k : ℕ) : (Fin k → ⊤) → Type 0 ; d1 : (g' g'' : Fin k → ⊤) → D k g' → D k g''.   Γ = h : (k : ℕ) → Fin k → ⊤
    // f k g (d1 g' g'' r) = f k _ r   at (k : ℕ) (g : Fin k → ⊤) (y : D k t) → ℕ,   t being g, or h k
    // The index's TYPE names k, so step 1 says no. The type has one element, so g ≡ h k, and the two
    // signatures convert: the value is not read (11.5, 1a; 2.3), and the reach is empty at both.
    let mut p = Prelude::new();
    let (nat, top, fin) = (p.nat, p.top, p.fin);
    let to_top = move |p: &mut Prelude, k: Val| {
        let fin_k = p.m.data_value(fin, vec![], vec![k]);
        p.m.arrow(fin_k, top)
    };
    let (param, k) = p.m.generic("k", nat);
    let at_k = to_top(&mut p, k);
    let (index, _) = p.m.generic("i", at_k);
    let d = p.m.declare_data("D", 0, vec![param], vec![index]);
    let (g1, g1_value) = p.m.generic("g'", at_k);
    let (g2, g2_value) = p.m.generic("g''", at_k);
    let d_g1 = p.m.data_value(d, vec![k], vec![g1_value]);
    let (r, _) = p.m.generic("r", d_g1);
    let fields = vec![(g1, false), (g2, false), (r, false)];
    let d1 = p.m.declare_con(d, "d1", fields, vec![g2_value]);
    let (hk, hk_value) = p.m.generic("k", nat);
    let cod = to_top(&mut p, hk_value);
    let h_ty = p.m.pi_value(hk, cod);
    let (_, h) = p.m.outer("h", h_ty);
    for spelled_by_h in [false, true] {
        let ty = pi(
            &mut p,
            vec![
                ("k", Box::new(move |_, _| nat)),
                ("g", Box::new(move |p, xs| to_top(p, xs[0]))),
                (
                    "y",
                    Box::new(move |p, xs| {
                        let t = match spelled_by_h {
                            true => p.m.apply(h, xs[0]).unwrap_or_else(|_| panic!("a stop")),
                            false => xs[1],
                        };
                        p.m.data_value(d, vec![xs[0]], vec![t])
                    }),
                ),
            ],
            nat,
        );
        let f = function(
            ty,
            vec![E; 3],
            vec![clause(
                0,
                vec![v(0), v(1), c(d1, vec![v(2), v(3), v(4)])],
                vec![call(0, vec![rv(0), CallArg::Blank, rv(4)])],
            )],
        );
        let st = root(&mut p, &f);
        let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 2, &all(&f)) else {
            panic!("ind y")
        };
        assert!(at.reach.is_empty());
    }
}

// ---- some further functions: the node and the reach at the root

#[test]
fn course_of_values_sibling_neutral() {
    // P = pr : ℕ → Bool → P.  g q (pr m b) zero = … ; g q (pr m b) (suc zero) = … ;
    // g q (pr m b) (suc (suc n)) = g q q n.
    // The node is rec on column 3, two steps down, with column 2 for its reach; column 1 repeats.
    let mut p = Prelude::new();
    let pair = p.m.declare_data("P", 0, vec![], vec![]);
    let pair_ty = p.m.data_value(pair, vec![], vec![]);
    let (m, _) = p.m.generic("m", p.nat);
    let (b, _) = p.m.generic("b", p.bool_ty);
    let pr =
        p.m.declare_con(pair, "pr", vec![(m, false), (b, false)], vec![]);
    let (nat, zero, suc) = (p.nat, p.zero, p.suc);
    let ty = pi(
        &mut p,
        vec![
            ("q", Box::new(move |_, _| pair_ty)),
            ("r", Box::new(move |_, _| pair_ty)),
            ("n", Box::new(move |_, _| nat)),
        ],
        nat,
    );
    let second = || c(pr, vec![v(1), v(2)]);
    let f = function(
        ty,
        vec![E; 3],
        vec![
            clause(0, vec![v(0), second(), c(zero, vec![])], vec![]),
            clause(
                1,
                vec![v(0), second(), c(suc, vec![c(zero, vec![])])],
                vec![],
            ),
            clause(
                2,
                vec![v(0), second(), c(suc, vec![c(suc, vec![v(3)])])],
                vec![call(0, vec![rv(0), rv(0), rv(3)])],
            ),
        ],
    );
    let st = root(&mut p, &f);
    let found = placed(&mut p, &f, &st, 1, &all(&f)).ok().unwrap();
    assert_eq!(shape(&found, &st), (2, Some(2), vec![1], vec![(0, 2)]));
}

#[test]
fn a_difference_seen_late() {
    // late (suc n) (suc m) = … late ‹other› m …
    // The node is rec on column 2, with column 1 for its reach.
    let mut p = Prelude::new();
    let (nat, zero, suc) = (p.nat, p.zero, p.suc);
    let ty = pi(
        &mut p,
        vec![
            ("a", Box::new(move |_, _| nat)),
            ("b", Box::new(move |_, _| nat)),
        ],
        nat,
    );
    let z = || c(zero, vec![]);
    let f = function(
        ty,
        vec![E; 2],
        vec![
            clause(0, vec![z(), z()], vec![]),
            clause(1, vec![z(), c(suc, vec![v(0)])], vec![]),
            clause(2, vec![c(suc, vec![v(0)]), z()], vec![]),
            clause(
                3,
                vec![c(suc, vec![v(0)]), c(suc, vec![v(1)])],
                vec![call(0, vec![CallArg::Other, rv(1)])],
            ),
        ],
    );
    let st = root(&mut p, &f);
    let found = placed(&mut p, &f, &st, 0, &all(&f)).ok().unwrap();
    assert_eq!(shape(&found, &st), (2, Some(1), vec![0], vec![(0, 1)]));
}

#[test]
fn a_call_with_another_constructor_at_a_kept_argument() {
    // D : ℕ → Type 0 ; dd2 dd3 : (k : ℕ) → D k.   f : (y : ℕ) → D (suc y) → ℕ → ℕ
    // f y (dd2 _) (suc m) = … f ‹other› (dd3 ‹other›) m …
    // The node is rec on column 3, with y and d for its reach.
    let mut p = Prelude::new();
    let (index, _) = p.m.generic("i", p.nat);
    let d = p.m.declare_data("D", 0, vec![], vec![index]);
    let (k, k_value) = p.m.generic("k", p.nat);
    let dd2 = p.m.declare_con(d, "dd2", vec![(k, false)], vec![k_value]);
    let (k, k_value) = p.m.generic("k", p.nat);
    let dd3 = p.m.declare_con(d, "dd3", vec![(k, false)], vec![k_value]);
    let (nat, zero, suc) = (p.nat, p.zero, p.suc);
    let ty = pi(
        &mut p,
        vec![
            ("y", Box::new(move |_, _| nat)),
            (
                "d",
                Box::new(move |p, xs| {
                    let index = p.suc_value(xs[0]);
                    p.m.data_value(d, vec![], vec![index])
                }),
            ),
            ("n", Box::new(move |_, _| nat)),
        ],
        nat,
    );
    let blank = || Pat::blank(Span(0));
    let f = function(
        ty,
        vec![E; 3],
        vec![
            clause(
                0,
                vec![v(0), c(dd2, vec![blank()]), c(zero, vec![])],
                vec![],
            ),
            clause(
                1,
                vec![v(0), c(dd2, vec![blank()]), c(suc, vec![v(1)])],
                vec![call(
                    0,
                    vec![CallArg::Other, rc(dd3, vec![CallArg::Other]), rv(1)],
                )],
            ),
            clause(
                2,
                vec![v(0), c(dd3, vec![blank()]), c(zero, vec![])],
                vec![],
            ),
            clause(
                3,
                vec![v(0), c(dd3, vec![blank()]), c(suc, vec![v(1)])],
                vec![],
            ),
        ],
    );
    let st = root(&mut p, &f);
    let found = placed(&mut p, &f, &st, 1, &all(&f)).ok().unwrap();
    assert_eq!(shape(&found, &st), (2, Some(2), vec![0, 1], vec![(0, 1)]));
}

// ---- 11.3, 3 and 11.4 at a type with no `Below`

/// `f zero = zero ; f (suc zero) = zero ; f (suc (suc n)) = f n`, or with `f (suc n)` for the call.
fn two_deep(p: &mut Prelude, one_deep: bool) -> Function<M> {
    let (nat, zero, suc) = (p.nat, p.zero, p.suc);
    let ty = pi(p, vec![("x", Box::new(move |_, _| nat))], nat);
    let arg = if one_deep {
        rc(suc, vec![rv(0)])
    } else {
        rv(0)
    };
    function(
        ty,
        vec![E],
        vec![
            clause(0, vec![c(zero, vec![])], vec![]),
            clause(1, vec![c(suc, vec![c(zero, vec![])])], vec![]),
            clause(
                2,
                vec![c(suc, vec![c(suc, vec![v(0)])])],
                vec![call(0, vec![arg])],
            ),
        ],
    )
}

#[test]
fn at_the_split_variable_of_a_type_with_no_below_the_node_is_ind_and_a_deeper_call_is_refused() {
    use crate::sem::ClosedBy;
    let mut p = Prelude::new();
    p.m.close_below(p.nat_sort, ClosedBy::PathConstructor);
    let f = two_deep(&mut p, true);
    let st = root(&mut p, &f);
    assert!(matches!(
        placed(&mut p, &f, &st, 0, &all(&f)),
        Ok(Placed::Ind(_))
    ));
    let f = two_deep(&mut p, false);
    let st = root(&mut p, &f);
    let Err(Why::NoBelow {
        depth, closed_by, ..
    }) = placed(&mut p, &f, &st, 0, &all(&f))
    else {
        panic!("11.4")
    };
    assert!(depth == 2 && closed_by == ClosedBy::PathConstructor);
}

#[test]
fn a_candidate_that_is_not_the_split_variable_is_passed_over_where_its_type_has_no_below() {
    // late's shape: the tree splits column 1, the call descends at column 2
    use crate::sem::ClosedBy;
    let mut p = Prelude::new();
    let (nat, zero, suc) = (p.nat, p.zero, p.suc);
    let ty = pi(
        &mut p,
        vec![
            ("a", Box::new(move |_, _| nat)),
            ("b", Box::new(move |_, _| nat)),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E; 2],
        vec![
            clause(0, vec![c(zero, vec![]), v(0)], vec![]),
            clause(
                1,
                vec![c(suc, vec![v(0)]), c(suc, vec![v(1)])],
                vec![call(0, vec![CallArg::Local, rv(1)])],
            ),
        ],
    );
    let mut st = root(&mut p, &f);
    assert!(matches!(
        placed(&mut p, &f, &st, 0, &all(&f)),
        Ok(Placed::Rec { .. })
    ));
    p.m.close_below(p.nat_sort, ClosedBy::PathConstructor);
    assert!(matches!(
        placed(&mut p, &f, &st, 0, &all(&f)),
        Ok(Placed::Nothing)
    ));
    // and the refusal at a leaf tells it, in the second run
    let telescope = crate::split::telescope(&st, 0, &[]);
    st.record_node(NodeRecord {
        kind: NodeKind::Split,
        at: Span(0),
        telescope,
        columns: st.columns_now(),
    });
    for second_run in [false, true] {
        p.m.second_run = second_run;
        let (why, ..) = left_at_a_leaf(&mut p.m, &f, &st, &all(&f)).into_parts();
        let Why::NotStructural {
            passed,
            bound_by_a_local_elim,
            ..
        } = why
        else {
            panic!("11.3, 6")
        };
        assert!(bound_by_a_local_elim);
        assert_eq!(passed.len(), usize::from(second_run));
        assert!(passed.iter().all(|passed| {
            passed.why == crate::why::PassedWhy::NoBelow(ClosedBy::PathConstructor)
                && passed.candidate.var == key(&st, 1)
        }));
    }
}

// ---- 11.3: the pool

#[test]
fn beneath_a_pool_a_case_places_the_node_that_its_neighbors_calls_ask_for() {
    // f zero (suc n) = zero ; f (suc m) (suc n) = f (suc m) n, in the case `zero` of a split of x that
    // is taken to stand at a higher inductive type: v stands after x's place.
    let mut p = Prelude::new();
    let (zero, suc, nat) = (p.zero, p.suc, p.nat);
    let ty = pi(
        &mut p,
        vec![
            ("x", Box::new(move |_, _| nat)),
            ("v", Box::new(move |_, _| nat)),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E, E],
        vec![
            clause(0, vec![c(zero, vec![]), c(suc, vec![v(0)])], vec![]),
            clause(
                1,
                vec![c(suc, vec![v(0)]), c(suc, vec![v(1)])],
                vec![call(0, vec![rc(suc, vec![rv(0)]), rv(1)])],
            ),
        ],
    );
    let mut st = root(&mut p, &f);
    let telescope = crate::split::telescope(&st, 0, &[]);
    st.record_node(NodeRecord {
        kind: NodeKind::Split,
        at: Span(0),
        telescope,
        columns: st.columns_now(),
    });
    st.take_out(key(&st, 0));
    let alone = only(&[]);
    assert!(matches!(
        placed(&mut p, &f, &st, 0, &alone),
        Ok(Placed::Nothing)
    ));
    let pooled = Unserved {
        own: Vec::new(),
        pools: vec![crate::text::Pool {
            node: 0,
            calls: vec![CallId(0)],
        }],
    };
    let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 0, &pooled) else {
        panic!("ind v, as in the neighbor's case")
    };
    assert_eq!(calls_of(&at.serves), vec![0]);
}

#[test]
fn at_a_cases_own_field_the_cases_own_calls_alone_are_read() {
    // S = north | merid ℕ (standing for Susp ℕ; the model has no dimension) ; W = e | w ℕ.
    // f north (w (suc n)) = f north (w n) ; f (merid a) (w (suc n)) = f (merid a) (w n)
    // In merid's case, at the split of n: a , n. The neighbor's call writes `north` where a's place lies
    // beneath `merid`, so it is not defined there. Were it read there, a would be named, and with the cube
    // between a and n the node would be refused (ReachNotMovable).
    let mut p = Prelude::new();
    let susp = p.m.declare_data("S", 0, vec![], vec![]);
    let susp_ty = p.m.data_value(susp, vec![], vec![]);
    let north = p.m.declare_con(susp, "north", vec![], vec![]);
    let (a, _) = p.m.generic("a", p.nat);
    let merid = p.m.declare_con(susp, "merid", vec![(a, false)], vec![]);
    let wrap = p.m.declare_data("W", 0, vec![], vec![]);
    let wrap_ty = p.m.data_value(wrap, vec![], vec![]);
    let (k, _) = p.m.generic("k", p.nat);
    let w = p.m.declare_con(wrap, "w", vec![(k, false)], vec![]);
    let (nat, suc) = (p.nat, p.suc);
    let ty = pi(
        &mut p,
        vec![
            ("x", Box::new(move |_, _| susp_ty)),
            ("v", Box::new(move |_, _| wrap_ty)),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E, E],
        vec![
            clause(
                0,
                vec![c(north, vec![]), c(w, vec![c(suc, vec![v(0)])])],
                vec![call(0, vec![rc(north, vec![]), rc(w, vec![rv(0)])])],
            ),
            clause(
                1,
                vec![c(merid, vec![v(0)]), c(w, vec![c(suc, vec![v(1)])])],
                vec![call(1, vec![rc(merid, vec![rv(0)]), rc(w, vec![rv(1)])])],
            ),
        ],
    );
    // the record of N₀, the split of x, at the root; then merid's case after the split of v: a , n
    let mut st = root(&mut p, &f);
    let telescope = crate::split::telescope(&st, 0, &[]);
    st.record_node(NodeRecord {
        kind: NodeKind::Split,
        at: Span(0),
        telescope,
        columns: st.columns_now(),
    });
    let a = Bound::fresh(&mut p.m, nat, Hint::Nothing);
    let n = Bound::fresh(&mut p.m, nat, Hint::Nothing);
    let at_a = PatPlace::column(0).then(PatStep::Con(merid, 0));
    let at_n = PatPlace::column(1).then(PatStep::Con(w, 0));
    st.delta = vec![
        entry(a, Role::Argument, Some(at_a)),
        entry(n, Role::Argument, Some(at_n.clone())),
    ];
    let slot = st.label.add(row(n));
    let mut alive = Alive::new(ClauseId(1));
    alive.constrain(slot, c(suc, vec![v(1)]), at_n);
    let own = only(&[1]);
    let Ok(Placed::Ind(at)) = place(&mut p.m, &f, &st, Some(n.var), &[alive.clone()], &own) else {
        panic!("ind n")
    };
    assert!(at.reach.is_empty(), "the case's own call repeats at a");
    let pooled = Unserved {
        own: vec![CallId(1)],
        pools: vec![crate::text::Pool {
            node: 0,
            calls: vec![CallId(0), CallId(1)],
        }],
    };
    let Ok(Placed::Ind(at)) = place(&mut p.m, &f, &st, Some(n.var), &[alive], &pooled) else {
        panic!("ind n")
    };
    assert_eq!(calls_of(&at.serves), vec![0, 1]);
    assert!(at.reach.is_empty(), "as by the case's own call");

    // At a tree node on the case's own field a, an earlier entry, the later n is not taken, though
    // by the pool it is a candidate; nor at a leaf or an opening.
    for own_variable in [Some(a.var), None] {
        assert!(matches!(
            place(&mut p.m, &f, &st, own_variable, &[], &pooled),
            Ok(Placed::Nothing)
        ));
    }
}

#[test]
fn the_later_part_of_the_path_restricts_the_pool_and_a_later_node_takes_out_of_it() {
    // f north (suc m) (suc k) = f north (suc m) k, the one clause, over x , m , k. In a case of the split of x
    // the call is pooled. Beneath a split of m that has taken `zero`, the call, whose clause writes `suc` there,
    // is not in S⁺(N); beneath `suc` it is. Once a later node above has served it, it is out of the pool.
    let mut p = Prelude::new();
    let two = p.m.declare_data("S", 0, vec![], vec![]);
    let two_ty = p.m.data_value(two, vec![], vec![]);
    let north = p.m.declare_con(two, "north", vec![], vec![]);
    let (nat, zero, suc) = (p.nat, p.zero, p.suc);
    let ty = pi(
        &mut p,
        vec![
            ("x", Box::new(move |_, _| two_ty)),
            ("m", Box::new(move |_, _| nat)),
            ("k", Box::new(move |_, _| nat)),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E; 3],
        vec![clause(
            0,
            vec![c(north, vec![]), c(suc, vec![v(0)]), c(suc, vec![v(1)])],
            vec![call(
                0,
                vec![rc(north, vec![]), rc(suc, vec![rv(0)]), rv(1)],
            )],
        )],
    );
    let mut st = root(&mut p, &f);
    let record = |st: &State<M>, in_hand: usize| NodeRecord {
        kind: NodeKind::Split,
        at: Span(0),
        telescope: crate::split::telescope(st, in_hand, &[]),
        columns: st.columns_now(),
    };
    let n0 = record(&st, 0);
    st.record_node(n0);
    st.take_out(key(&st, 0));
    let pooled = Unserved {
        own: Vec::new(),
        pools: vec![crate::text::Pool {
            node: 0,
            calls: vec![CallId(0)],
        }],
    };
    // at the split of k, with m not yet split: the call is in S⁺(N)
    assert!(matches!(
        placed(&mut p, &f, &st, 1, &pooled),
        Ok(Placed::Ind(_))
    ));
    // the path splits m, and takes `zero` or `suc`
    for (taken, is_there) in [(zero, false), (suc, true)] {
        let mut st = st.clone();
        let split_of_m = record(&st, 0);
        st.record_node(split_of_m);
        let slot = st.label.columns[1];
        st.take_out(key(&st, 0));
        st.label.row_mut(slot).parts = Parts::Con(taken, Vec::new());
        let found = placed(&mut p, &f, &st, 0, &pooled);
        assert_eq!(matches!(found, Ok(Placed::Ind(_))), is_there);
    }
    // a later node above has served it
    let mut served_above = record(&st, 1);
    served_above.kind = NodeKind::Rec(Recursion {
        sort: p.nat_sort,
        place: PatPlace::column(2),
        serves: vec![Served {
            call: CallId(0),
            steps: Vec::new(),
            applied: 0,
            repeats: Vec::new(),
            of: 0,
        }],
        indices: Vec::new(),
        goal: p.nat,
        block: None,
        pinned: Vec::new(),
        solved: Vec::new(),
    });
    st.record_node(served_above);
    assert!(matches!(
        placed(&mut p, &f, &st, 1, &pooled),
        Ok(Placed::Nothing)
    ));
}

/// x : S (north | south | merid ℕ, standing for a type with a path constructor), then the later columns.
/// It gives the state in a case of N₀, the split of x, with x gone and N₀ recorded, and the pool.
fn beneath_a_split_of_column_1(p: &mut Prelude, f: &Function<M>) -> (State<M>, Unserved) {
    let mut st = root(p, f);
    let telescope = crate::split::telescope(&st, 0, &[]);
    st.record_node(NodeRecord {
        kind: NodeKind::Split,
        at: Span(0),
        telescope,
        columns: st.columns_now(),
    });
    st.take_out(key(&st, 0));
    let pooled = Unserved {
        own: Vec::new(),
        pools: vec![crate::text::Pool {
            node: 0,
            calls: all(f).own,
        }],
    };
    (st, pooled)
}

fn three_cases(p: &mut Prelude) -> (Val, ConId, ConId, ConId) {
    let sort = p.m.declare_data("S", 0, vec![], vec![]);
    let ty = p.m.data_value(sort, vec![], vec![]);
    let north = p.m.declare_con(sort, "north", vec![], vec![]);
    let south = p.m.declare_con(sort, "south", vec![], vec![]);
    let (a, _) = p.m.generic("a", p.nat);
    let merid = p.m.declare_con(sort, "merid", vec![(a, false)], vec![]);
    (ty, north, south, merid)
}

#[test]
fn a_later_candidate_wants_a_clause_alive_that_writes_a_constructor_there() {
    // f north (suc n) b = f north n b ; f south y true = zero ; f south y false = zero.
    // In south's case N splits b, which is later; by the pool y is a candidate; south's own clauses never
    // touch y. Taken there, a type of y's that is blocked on Γ would pass it over at the base and not at an
    // instance, against Law 2. So it is not taken, whatever y's type is.
    let mut p = Prelude::new();
    let (ty_x, north, south, _) = three_cases(&mut p);
    let (nat, bool_ty, suc, tt, ff) = (p.nat, p.bool_ty, p.suc, p.tt, p.ff);
    let ty = pi(
        &mut p,
        vec![
            ("x", Box::new(move |_, _| ty_x)),
            ("y", Box::new(move |_, _| nat)),
            ("b", Box::new(move |_, _| bool_ty)),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E; 3],
        vec![
            clause(
                0,
                vec![c(north, vec![]), c(suc, vec![v(0)]), v(1)],
                vec![call(0, vec![rc(north, vec![]), rv(0), rv(1)])],
            ),
            clause(1, vec![c(south, vec![]), v(0), c(tt, vec![])], vec![]),
            clause(2, vec![c(south, vec![]), v(0), c(ff, vec![])], vec![]),
        ],
    );
    let (st, pooled) = beneath_a_split_of_column_1(&mut p, &f);
    let in_case = |ids: &[u32]| -> Vec<Alive<M>> {
        (at_the_root(&st, &f).into_iter())
            .filter(|a| ids.contains(&a.clause.0))
            .collect()
    };
    let b = key(&st, 1);
    assert!(matches!(
        place(&mut p.m, &f, &st, Some(b), &in_case(&[1, 2]), &pooled),
        Ok(Placed::Nothing)
    ));
    // in north's own case, at the split of y, it is taken
    let y = key(&st, 0);
    assert!(matches!(
        place(&mut p.m, &f, &st, Some(y), &in_case(&[0]), &pooled),
        Ok(Placed::Ind(_))
    ));
}

#[test]
fn a_call_that_descends_at_its_own_cases_field_is_left_out_of_the_pool() {
    // t (merid (suc m)) n = t (merid m) (suc n) ; t north (suc n) = t north n.
    // The first is for a node on merid's own field. It does neither at n; in the pool it would bar n in north.
    let mut p = Prelude::new();
    let (ty_x, north, _, merid) = three_cases(&mut p);
    let (nat, suc) = (p.nat, p.suc);
    let ty = pi(
        &mut p,
        vec![
            ("x", Box::new(move |_, _| ty_x)),
            ("n", Box::new(move |_, _| nat)),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E; 2],
        vec![
            clause(
                0,
                vec![c(merid, vec![c(suc, vec![v(0)])]), v(1)],
                vec![call(0, vec![rc(merid, vec![rv(0)]), rc(suc, vec![rv(1)])])],
            ),
            clause(
                1,
                vec![c(north, vec![]), c(suc, vec![v(0)])],
                vec![call(1, vec![rc(north, vec![]), rv(0)])],
            ),
        ],
    );
    let (st, mut pooled) = beneath_a_split_of_column_1(&mut p, &f);
    pooled.own = vec![CallId(1)];
    let alive: Vec<Alive<M>> = (at_the_root(&st, &f).into_iter())
        .filter(|a| a.clause.0 == 1)
        .collect();
    let n = key(&st, 0);
    let Ok(Placed::Ind(at)) = place(&mut p.m, &f, &st, Some(n), &alive, &pooled) else {
        panic!("ind n in north")
    };
    assert_eq!(calls_of(&at.serves), vec![1]);
}

#[test]
fn a_pooled_call_at_a_constructor_of_another_data_type_is_not_read() {
    // f north (suc n) = f north n ; f south (cons m a l) = f south l.
    // y's type is given as it stands in north's case, ℕ; south's clause writes `cons` at y's place.
    let mut p = Prelude::new();
    let (ty_x, north, south, _) = three_cases(&mut p);
    let (nat, suc, cons) = (p.nat, p.suc, p.cons);
    let ty = pi(
        &mut p,
        vec![
            ("x", Box::new(move |_, _| ty_x)),
            ("y", Box::new(move |_, _| nat)),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E; 2],
        vec![
            clause(
                0,
                vec![c(north, vec![]), c(suc, vec![v(0)])],
                vec![call(0, vec![rc(north, vec![]), rv(0)])],
            ),
            clause(
                1,
                vec![c(south, vec![]), c(cons, vec![v(0), v(1), v(2)])],
                vec![call(1, vec![rc(south, vec![]), rv(2)])],
            ),
        ],
    );
    let (st, mut pooled) = beneath_a_split_of_column_1(&mut p, &f);
    pooled.own = vec![CallId(0)];
    let alive: Vec<Alive<M>> = (at_the_root(&st, &f).into_iter())
        .filter(|a| a.clause.0 == 0)
        .collect();
    let y = key(&st, 0);
    let Ok(Placed::Ind(at)) = place(&mut p.m, &f, &st, Some(y), &alive, &pooled) else {
        panic!("ind y in north")
    };
    assert_eq!(calls_of(&at.serves), vec![0]);
}

/// `T b`, with `T zero = ℕ ; T (suc _) = ℕ`: an eliminator on b.
fn t_at(p: &mut Prelude, b: Val) -> Val {
    let (x, _) = p.m.generic("x", p.nat);
    let universe = p.m.quote(p.type0).unwrap_or_else(|_| panic!("a stop"));
    let head = crate::sem::ElimHead {
        sort: p.nat_sort,
        levels: Vec::new(),
        motive_level: 1,
        ps: Vec::new(),
        motive: p.m.lam(x, universe),
        siblings: Vec::new(),
    };
    let nat = p.m.quote(p.nat).unwrap_or_else(|_| panic!("a stop"));
    let (k, _) = p.m.generic("k", p.nat);
    let (h, _) = p.m.generic("h", p.type0);
    let at_suc = p.m.lam(h, nat.clone());
    let at_suc = p.m.lam(k, at_suc);
    let scrutinee = p.m.quote(b).unwrap_or_else(|_| panic!("a stop"));
    let term = p.m.elim(&head, vec![nat, at_suc], Vec::new(), scrutinee);
    p.m.eval(&term).unwrap_or_else(|_| panic!("a stop"))
}

#[test]
fn a_candidate_whose_type_has_no_head_form_is_refused() {
    // 11.3, 3.  f : (b : ℕ) → T b → ℕ ; f zero zero = … ; f zero (suc n) = f zero n ; f (suc b) y = …
    // At the root N splits b; y is a candidate by the call, and `T b` has no head form.
    let mut p = Prelude::new();
    let (nat, zero, suc) = (p.nat, p.zero, p.suc);
    let ty = pi(
        &mut p,
        vec![
            ("b", Box::new(move |_, _| nat)),
            ("y", Box::new(move |p, xs| t_at(p, xs[0]))),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E; 2],
        vec![
            clause(0, vec![c(zero, vec![]), c(zero, vec![])], vec![]),
            clause(
                1,
                vec![c(zero, vec![]), c(suc, vec![v(0)])],
                vec![call(0, vec![rc(zero, vec![]), rv(0)])],
            ),
            clause(2, vec![c(suc, vec![v(0)]), v(1)], vec![]),
        ],
    );
    let st = root(&mut p, &f);
    let (b, y) = (key(&st, 0), key(&st, 1));
    let alive = at_the_root(&st, &f);
    let Err(Ended::Refused(failed)) = place(&mut p.m, &f, &st, Some(b), &alive, &all(&f)) else {
        panic!("11.3, 3")
    };
    assert!(matches!(
        failed.into_parts().0,
        Why::NotData { x: Some(x), .. } if x.var == y
    ));
}

#[test]
fn a_pooled_call_at_an_overloaded_name_is_not_read_where_by_ys_type_it_does_neither() {
    // L = nil | cons A (L A) ; M = nil | cons (M A) A, the names overloaded.
    // f north (cons a l) = f north l ; f south (cons l a) = f south l.
    // y's type is given as it stands in north's case: y : L.
    // South's clause writes `cons`, which may be L's; by L's declaration its call, at the first
    // field, does neither. Read so, it would bar y in north.
    let mut p = Prelude::new();
    let (ty_x, north, south, _) = three_cases(&mut p);
    let nat = p.nat;
    let l = p.m.declare_data("L", 0, vec![], vec![]);
    let l_ty = p.m.data_value(l, vec![], vec![]);
    let (a, _) = p.m.generic("a", nat);
    let (t, _) = p.m.generic("t", l_ty);
    let cons_l =
        p.m.declare_con(l, "cons", vec![(a, false), (t, false)], vec![]);
    let m_sort = p.m.declare_data("M", 0, vec![], vec![]);
    let m_ty = p.m.data_value(m_sort, vec![], vec![]);
    let (t, _) = p.m.generic("t", m_ty);
    let (a, _) = p.m.generic("a", nat);
    let cons_m =
        p.m.declare_con(m_sort, "cons", vec![(t, false), (a, false)], vec![]);
    let overloaded = |fields: Vec<Pat<M>>| Pat::Con {
        cons: vec![cons_l, cons_m],
        explicit: fields.into(),
        named: Vec::new().into(),
        at: Span(0),
    };
    let ty = pi(
        &mut p,
        vec![
            ("x", Box::new(move |_, _| ty_x)),
            ("y", Box::new(move |_, _| l_ty)),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E; 2],
        vec![
            clause(
                0,
                vec![c(north, vec![]), overloaded(vec![v(0), v(1)])],
                vec![call(0, vec![rc(north, vec![]), rv(1)])],
            ),
            clause(
                1,
                vec![c(south, vec![]), overloaded(vec![v(0), v(1)])],
                vec![call(1, vec![rc(south, vec![]), rv(0)])],
            ),
        ],
    );
    let (st, mut pooled) = beneath_a_split_of_column_1(&mut p, &f);
    pooled.own = vec![CallId(0)];
    let alive: Vec<Alive<M>> = (at_the_root(&st, &f).into_iter())
        .filter(|a| a.clause.0 == 0)
        .collect();
    let y = key(&st, 0);
    let Ok(Placed::Ind(at)) = place(&mut p.m, &f, &st, Some(y), &alive, &pooled) else {
        panic!("ind y in north")
    };
    assert_eq!(calls_of(&at.serves), vec![0]);
}

// ---- 11.1, 11.2

#[test]
fn a_blank_inside_a_constructor_is_whatever_the_pattern_writes_there() {
    // f (cons m a (cons k b u)) = f (cons _ b u) : descends ; = f (cons _ _ _) : repeats
    let mut p = Prelude::new();
    let (cons, nat) = (p.cons, p.nat);
    let (_, a) = p.m.outer("A", p.type0);
    let (_, n) = p.m.outer("n", nat);
    let ty = pi(
        &mut p,
        vec![("v", Box::new(move |p, _| p.vec_ty(a, n)))],
        nat,
    );
    let pattern = || c(cons, vec![v(0), v(1), c(cons, vec![v(2), v(3), v(4)])]);
    let blank = || CallArg::Blank;
    let f = function(
        ty,
        vec![E],
        vec![clause(
            0,
            vec![pattern()],
            vec![
                call(0, vec![rc(cons, vec![blank(), rv(3), rv(4)])]),
                call(1, vec![rc(cons, vec![blank(), blank(), blank()])]),
                call(2, vec![rc(cons, vec![rv(2), rv(3), rv(4)])]),
            ],
        )],
    );
    let st = root(&mut p, &f);
    let does = |p: &mut Prelude, id: u32| {
        let (why, ..) = left_at_a_leaf(&mut p.m, &f, &st, &only(&[id])).into_parts();
        let Why::NotStructural { columns, .. } = why else {
            panic!("11.3, 6: a call left at a leaf is not structural")
        };
        columns[0].does
    };
    assert_eq!(does(&mut p, 0), Descent::Descends);
    assert_eq!(does(&mut p, 1), Descent::Repeats);
    assert_eq!(does(&mut p, 2), Descent::Descends);
}

#[test]
fn an_overloaded_name_is_picked_by_the_type_and_an_implicit_field_goes_by_its_name() {
    // T : Type ; leaf : T ; node : {l : T} (k : ℕ) (r : T) → T.   f (node {l = x} k r) = f x + f r
    let mut p = Prelude::new();
    let t = p.m.declare_data("T", 0, vec![], vec![]);
    let t_ty = p.m.data_value(t, vec![], vec![]);
    p.m.declare_con(t, "leaf", vec![], vec![]);
    let (l, _) = p.m.generic("l", t_ty);
    let (k, _) = p.m.generic("k", p.nat);
    let (r, _) = p.m.generic("r", t_ty);
    let node =
        p.m.declare_con(t, "node", vec![(l, true), (k, false), (r, false)], vec![]);
    let nat = p.nat;
    let ty = pi(&mut p, vec![("t", Box::new(move |_, _| t_ty))], nat);
    let pattern = Pat::Con {
        // `suc` stands for another type's constructor of the same name
        cons: vec![p.suc, node],
        explicit: vec![v(1), v(2)].into(),
        named: vec![Named {
            positions: vec![None, Some(0)],
            name_at: Span(0),
            after: 0,
            passed_over: false,
            pat: v(0),
        }]
        .into(),
        at: Span(0),
    };
    let f = function(
        ty,
        vec![E],
        vec![clause(
            0,
            vec![pattern],
            vec![call(0, vec![rv(0)]), call(1, vec![rv(2)])],
        )],
    );
    let st = root(&mut p, &f);
    let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 0, &all(&f)) else {
        panic!("ind t")
    };
    assert_eq!(steps_of(&at.serves[0]), vec![(node, 0, 0)]);
    assert_eq!(steps_of(&at.serves[1]), vec![(node, 2, 1)]);
}

#[test]
fn with_no_call_nothing_is_placed() {
    let mut p = Prelude::new();
    let f = n2l(&mut p);
    let st = root(&mut p, &f);
    assert!(matches!(
        placed(&mut p, &f, &st, 1, &only(&[])),
        Ok(Placed::Nothing)
    ));
}

#[test]
fn an_implicit_that_the_call_leaves_out_matches_whether_or_not_the_pattern_names_it() {
    // V (A : Type 0) : ℕ → Type 0 ; vcons : {n : ℕ} → A → V A n → V A (suc n)
    // f (vcons a (vcons b u)) = f (vcons b u)   and   f (vcons a (vcons {m} b u)) = f (vcons b u)
    let mut p = Prelude::new();
    let (param, param_value) = p.m.generic("A", p.type0);
    let (index, _) = p.m.generic("i", p.nat);
    let vec = p.m.declare_data("V", 0, vec![param], vec![index]);
    let (n, n_value) = p.m.generic("n", p.nat);
    let (x, _) = p.m.generic("x", param_value);
    let tail = p.m.data_value(vec, vec![param_value], vec![n_value]);
    let (xs, _) = p.m.generic("xs", tail);
    let suc_n = p.suc_value(n_value);
    let fields = vec![(n, true), (x, false), (xs, false)];
    let vcons = p.m.declare_con(vec, "vcons", fields, vec![suc_n]);
    let (_, a_ty) = p.m.outer("A", p.type0);
    let (_, k) = p.m.outer("k", p.nat);
    let nat = p.nat;
    let ty = pi(
        &mut p,
        vec![(
            "v",
            Box::new(move |p, _| p.m.data_value(vec, vec![a_ty], vec![k])),
        )],
        nat,
    );
    for named in [false, true] {
        let named = if named {
            vec![Named {
                positions: vec![Some(0)],
                name_at: Span(0),
                after: 0,
                passed_over: false,
                pat: v(9),
            }]
        } else {
            Vec::new()
        };
        let inner = Pat::Con {
            cons: vec![vcons],
            explicit: vec![v(1), v(2)].into(),
            named: named.into(),
            at: Span(0),
        };
        let f = function(
            ty,
            vec![E],
            vec![clause(
                0,
                vec![c(vcons, vec![v(0), inner])],
                vec![call(0, vec![rc(vcons, vec![rv(1), rv(2)])])],
            )],
        );
        let st = root(&mut p, &f);
        let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 0, &all(&f)) else {
            panic!("ind v")
        };
        assert_eq!(steps_of(&at.serves[0]), vec![(vcons, 2, 0)]);
    }
}

// ---- 11.5's premises 2 and 3

#[test]
fn an_entry_at_a_pretype_in_the_reach_is_refused() {
    // f : (n : ℕ) (e : Pre) (y : Fin n) → ℕ ; the index names n, so e stands from e₀ to y
    let mut p = Prelude::new();
    let nat = p.nat;
    let f = on_fin(
        &mut p,
        vec![
            ("n", Box::new(move |_, _| nat)),
            ("e", Box::new(|p, _| p.m.pretype())),
        ],
        Box::new(|_, xs| xs[0]),
    );
    let st = root(&mut p, &f);
    let Err(Why::ReachNotMovable { entry, .. }) = placed(&mut p, &f, &st, 2, &all(&f)) else {
        panic!("11.5, 2")
    };
    assert!(entry.var == key(&st, 1));
}

#[test]
fn an_entry_after_y_that_stays_and_is_typed_over_the_reach_is_refused() {
    // f : (n : ℕ) (y : Fin n) (e : Fin n → Pre) → ℕ ;  f n (fs k i) e = f _ i …
    let mut p = Prelude::new();
    let (nat, fin, fs) = (p.nat, p.fin, p.fs);
    let ty = pi(
        &mut p,
        vec![
            ("n", Box::new(move |_, _| nat)),
            (
                "y",
                Box::new(move |p, xs| p.m.data_value(fin, vec![], vec![xs[0]])),
            ),
            (
                "e",
                Box::new(move |p, xs| {
                    let (dom, cod) = (p.m.data_value(fin, vec![], vec![xs[0]]), p.m.pretype());
                    p.m.arrow(dom, cod)
                }),
            ),
        ],
        nat,
    );
    let f = function(
        ty,
        vec![E; 3],
        vec![clause(
            0,
            vec![v(0), c(fs, vec![v(1), v(2)]), v(3)],
            vec![call(0, vec![CallArg::Blank, rv(2), CallArg::Other])],
        )],
    );
    let st = root(&mut p, &f);
    let Err(Why::StaysOver { entry, .. }) = placed(&mut p, &f, &st, 1, &all(&f)) else {
        panic!("11.5, 3")
    };
    assert!(entry.var == key(&st, 2));
}

// ---- texts that tell 11.5's reach from rival rules: where a dependence could lapse or begin at an
// ---- instance, the base is refused, and so no law is owed

#[test]
fn at_its_instances_the_neutral_index_is_fixed_or_a_variable() {
    let mut p = Prelude::new();
    let nat = p.nat;
    let endo = p.m.arrow(nat, nat);
    let (k_var, k) = p.m.outer("k", endo);
    let mut f = on_fin(
        &mut p,
        vec![("x", Box::new(move |_, _| nat))],
        Box::new(move |p, xs| p.m.apply(k, xs[0]).unwrap_or_else(|_| panic!("a stop"))),
    );
    let open = f.ty;
    let (z, z_value) = p.m.generic("z", nat);
    let zero = p.zero_value();
    let (constant, identity) = (p.m.lam_value(z, zero), p.m.lam_value(z, z_value));
    // k := λ _. zero: the index lives before all of Δ, and nothing is generalized
    f.ty =
        p.m.instance(open, &[(k_var, constant)])
            .unwrap_or_else(|_| panic!("a stop"));
    let st = root(&mut p, &f);
    let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 1, &all(&f)) else {
        panic!("ind y")
    };
    assert!(at.reach.is_empty());
    // k := λ z. z: the index IS x
    f.ty =
        p.m.instance(open, &[(k_var, identity)])
            .unwrap_or_else(|_| panic!("a stop"));
    let st = root(&mut p, &f);
    let Ok(Placed::Ind(at)) = placed(&mut p, &f, &st, 1, &all(&f)) else {
        panic!("ind y")
    };
    assert_eq!(at.reach, vec![key(&st, 0)]);
}

#[test]
fn the_reach_does_not_hang_on_what_ps_depends_on() {
    // L (A : Type 0) : Type 0 ; lc : A → L A → L A.   f : (a b : ℕ) → L (F a) → ℕ ; f a b (lc x t) = f a (suc b) t
    // "All of Δ₁ that ps allows" would be b at an open F, and a , b at F := λ _. ℕ.
    let mut p = Prelude::new();
    let (param, param_value) = p.m.generic("A", p.type0);
    let list = p.m.declare_data("L", 0, vec![param], vec![]);
    let (x, _) = p.m.generic("x", param_value);
    let l_a = p.m.data_value(list, vec![param_value], vec![]);
    let (t, _) = p.m.generic("t", l_a);
    let lc =
        p.m.declare_con(list, "lc", vec![(x, false), (t, false)], vec![]);
    let (nat, suc) = (p.nat, p.suc);
    let family = p.m.arrow(nat, p.type0);
    let (f_var, f_value) = p.m.outer("F", family);
    let ty = pi(
        &mut p,
        vec![
            ("a", Box::new(move |_, _| nat)),
            ("b", Box::new(move |_, _| nat)),
            (
                "v",
                Box::new(move |p, xs| {
                    let at_a =
                        p.m.apply(f_value, xs[0])
                            .unwrap_or_else(|_| panic!("a stop"));
                    p.m.data_value(list, vec![at_a], vec![])
                }),
            ),
        ],
        nat,
    );
    let mut f = function(
        ty,
        vec![E; 3],
        vec![clause(
            0,
            vec![v(0), v(1), c(lc, vec![v(2), v(3)])],
            vec![call(0, vec![rv(0), rc(suc, vec![rv(1)]), rv(3)])],
        )],
    );
    let st = root(&mut p, &f);
    let base = placed(&mut p, &f, &st, 2, &all(&f)).ok().unwrap();
    let base = shape(&base, &st);
    let (z, _) = p.m.generic("z", nat);
    let constant = p.m.lam_value(z, nat);
    f.ty =
        p.m.instance(f.ty, &[(f_var, constant)])
            .unwrap_or_else(|_| panic!("a stop"));
    let st = root(&mut p, &f);
    let instance = placed(&mut p, &f, &st, 2, &all(&f)).ok().unwrap();
    assert_eq!(base, shape(&instance, &st));
    assert_eq!(base.2, vec![1], "b alone, at both");
}

// ---- 11.8

fn present(was: Bound<M>, part: Part, place: Option<PatPlace<M>>, now: Typed<Val>) -> Present<M> {
    Present {
        was: was.var,
        was_ty: Some(was.ty),
        part,
        place,
        cube: None,
        held: Carried::new(now.value, Some(now.ty), &Vec::new()),
    }
}

fn then(b: Bound<M>) -> ColumnThen<M> {
    ColumnThen {
        value: b.value,
        ty: Some(b.ty),
    }
}

fn typed(value: Val, ty: Val) -> Typed<Val> {
    Typed { value, ty }
}

fn fresh(p: &mut Prelude, name: &str, ty: Val) -> Bound<M> {
    // a binder of Δ whose print is `name`
    let (x, _) = p.m.generic(name, ty);
    let cod = p.nat;
    let pi = p.m.pi_value(x, cod);
    let crate::sem::TypeHead::Pi { cod, .. } = crate::judge::type_head_or_none(&mut p.m, pi)
        .map(|h| h.0)
        .unwrap_or_else(|_| panic!("a stop"))
    else {
        panic!("a Π has a Π for its head form")
    };
    Bound::fresh(&mut p.m, ty, Hint::Binder(cod))
}

/// E4l's leaf: the node `rec v` at `n , v , b`, and beneath it `k , a , b' , u , H` with
/// v = cons (suc k) a (cons k b' u).
fn e4l_leaf(p: &mut Prelude) -> (Nodes<M>, [Bound<M>; 5]) {
    let (_, a_ty) = p.m.outer("A", p.type0);
    let (nat, bool_ty) = (p.nat, p.bool_ty);
    let n = fresh(p, "n", nat);
    let vec_n = p.vec_ty(a_ty, n.value);
    let v = fresh(p, "v", vec_n);
    let b = fresh(p, "b", bool_ty);
    let k = fresh(p, "k", nat);
    let a = fresh(p, "a", a_ty);
    let b1 = fresh(p, "b'", a_ty);
    let vec_k = p.vec_ty(a_ty, k.value);
    let u = fresh(p, "u", vec_k);
    let top = p.top;
    let h = fresh(p, "H", top);
    let suc_k = p.suc_value(k.value);
    let inner = p.m.con_value(p.cons, vec![k.value, b1.value, u.value]);
    let outer = p.m.con_value(p.cons, vec![suc_k, a.value, inner]);
    let suc_suc_k = p.suc_value(suc_k);
    let outer_ty = p.vec_ty(a_ty, suc_suc_k);
    let ff = p.m.con_value(p.ff, vec![]);
    let down = Down {
        con: p.cons,
        field: 2,
        nth: 0,
    };
    let record = NodeRecord {
        kind: NodeKind::Rec(Recursion {
            sort: p.vec,
            place: PatPlace::column(1),
            serves: vec![Served {
                call: CallId(0),
                steps: vec![down, down],
                applied: 0,
                repeats: Vec::new(),
                of: 0,
            }],
            indices: vec![n.typed()],
            goal: p.nat,
            block: None,
            pinned: Vec::new(),
            solved: Vec::new(),
        }),
        at: Span(0),
        telescope: vec![
            present(
                n,
                Part::Reach,
                Some(PatPlace::column(0)),
                typed(suc_suc_k, nat),
            ),
            present(
                v,
                Part::InHand,
                Some(PatPlace::column(1)),
                typed(outer, outer_ty),
            ),
            present(
                b,
                Part::After,
                Some(PatPlace::column(2)),
                typed(ff, bool_ty),
            ),
            present(h, Part::Below, None, h.typed()),
        ],
        columns: vec![then(n), then(v), then(b)],
    };
    let nodes = Nodes {
        list: vec![Rc::new(record)],
        label: crate::state::Label::empty(Form::Clauses),
    };
    (nodes, [k, a, b1, u, h])
}

fn served(
    p: &mut Prelude,
    nodes: &Nodes<M>,
    call: &Call<M>,
    args: &[Typed<Val>],
) -> Result<String, Why<M>> {
    match serve(&mut p.m, nodes, call, args, &[]) {
        Ok(Ok(tm)) => Ok(p.m.show_term(&tm)),
        Ok(Err(failed)) => Err(failed.into_parts().0),
        Err(_) => panic!("a judgment stopped"),
    }
}

#[test]
fn e4l_the_call_is_h_1_0_k_refl_false() {
    let mut p = Prelude::new();
    let (nodes, [k, _, _, u, _]) = e4l_leaf(&mut p);
    let text = call(0, vec![rv(3), rv(5), rc(p.ff, vec![])]);
    let ff = p.m.con_value(p.ff, vec![]);
    let args = [k.typed(), u.typed(), typed(ff, p.bool_ty)];
    assert_eq!(
        served(&mut p, &nodes, &text, &args).ok(),
        Some("(H.1.0 k refl false)".to_owned())
    );
    let (place, steps, applied) = descends_at(&nodes, CallId(0)).unwrap();
    assert!(place.column == 1 && steps.len() == 2 && applied == 0);
}

#[test]
fn a_refl_that_fails_refuses_the_call() {
    // the call gives `suc k` for n, and u : Vec A k
    let mut p = Prelude::new();
    let (nodes, [k, _, _, u, _]) = e4l_leaf(&mut p);
    let text = call(0, vec![CallArg::Other, rv(5), rc(p.ff, vec![])]);
    let ff = p.m.con_value(p.ff, vec![]);
    let suc_k = p.suc_value(k.value);
    let args = [typed(suc_k, p.nat), u.typed(), typed(ff, p.bool_ty)];
    let Err(Why::CallsEquationFails { position, .. }) = served(&mut p, &nodes, &text, &args) else {
        panic!("11.8, 5")
    };
    assert_eq!(position, 0);
}

#[test]
fn a_column_that_the_node_left_in_place_is_compared() {
    // as E4l, with n before the reach: the call's k is held against n's present value, suc (suc k)
    let mut p = Prelude::new();
    let (mut nodes, [k, _, _, u, _]) = e4l_leaf(&mut p);
    Rc::make_mut(&mut nodes.list[0]).telescope[0].part = Part::Before;
    let text = call(0, vec![CallArg::Blank, rv(5), rc(p.ff, vec![])]);
    let ff = p.m.con_value(p.ff, vec![]);
    let args = [k.typed(), u.typed(), typed(ff, p.bool_ty)];
    let Err(Why::CallDiffers { place, blank, .. }) = served(&mut p, &nodes, &text, &args) else {
        panic!("11.8, 3")
    };
    assert!(place.column == 0 && blank);
}

#[test]
fn a_call_whose_value_lacks_the_paths_constructor_is_refused() {
    // as E4l, with the reach's entry at the place column 1 · suc.0: the call's value there must be a suc
    let mut p = Prelude::new();
    let (mut nodes, [k, _, _, u, _]) = e4l_leaf(&mut p);
    let place = PatPlace::column(0).then(PatStep::Con(p.suc, 0));
    Rc::make_mut(&mut nodes.list[0]).telescope[0].place = Some(place);
    let text = call(0, vec![CallArg::Other, rv(5), rc(p.ff, vec![])]);
    let ff = p.m.con_value(p.ff, vec![]);
    let args = [k.typed(), u.typed(), typed(ff, p.bool_ty)];
    let suc = p.suc;
    let Err(Why::CallHasNoHead { wanted, path, .. }) = served(&mut p, &nodes, &text, &args) else {
        panic!("11.8, 2")
    };
    assert!(wanted == suc && path.column == 0 && path.path.is_empty());
}

#[test]
fn a_call_that_waits_on_a_metavariable_stops_and_is_not_refused() {
    let mut p = Prelude::new();
    let (nodes, [_, _, _, u, _]) = e4l_leaf(&mut p);
    let text = call(0, vec![CallArg::Other, rv(5), rc(p.ff, vec![])]);
    let ff = p.m.con_value(p.ff, vec![]);
    let meta = p.m.meta(crate::model::MetaId(0));
    let args = [typed(meta, p.nat), u.typed(), typed(ff, p.bool_ty)];
    assert!(serve(&mut p.m, &nodes, &text, &args, &[]).is_err());
}

#[test]
fn n2l_the_three_calls() {
    // the outer node: ind x₂ at x₁ , x₂, reach x₁ ; in suc: n , h , x°.
    // the inner node: ind x° at n , h , x° ; in suc: m , k.
    let mut p = Prelude::new();
    let nat = p.nat;
    let x1 = fresh(&mut p, "x₁", nat);
    let x2 = fresh(&mut p, "x₂", nat);
    let n = fresh(&mut p, "n", nat);
    let to_nat = p.m.arrow(nat, nat);
    let h = fresh(&mut p, "h", to_nat);
    let x = fresh(&mut p, "x°", nat);
    let m = fresh(&mut p, "m", nat);
    let k = fresh(&mut p, "k", nat);
    let (suc_n, suc_m) = (p.suc_value(n.value), p.suc_value(m.value));
    let down = Down {
        con: p.suc,
        field: 0,
        nth: 0,
    };
    let serves = |id: u32| Served {
        call: CallId(id),
        steps: vec![down],
        applied: 0,
        repeats: Vec::new(),
        of: 0,
    };
    let at_n = PatPlace::column(1).then(PatStep::Con(p.suc, 0));
    let at_m = PatPlace::column(0).then(PatStep::Con(p.suc, 0));
    let outer = NodeRecord {
        kind: NodeKind::Ind(Recursion {
            sort: p.nat_sort,
            place: PatPlace::column(1),
            serves: vec![serves(0), serves(2)],
            indices: Vec::new(),
            goal: p.nat,
            block: None,
            pinned: Vec::new(),
            solved: Vec::new(),
        }),
        at: Span(0),
        telescope: vec![
            present(
                x1,
                Part::Reach,
                Some(PatPlace::column(0)),
                typed(suc_m, nat),
            ),
            present(
                x2,
                Part::InHand,
                Some(PatPlace::column(1)),
                typed(suc_n, nat),
            ),
            present(n, Part::Field(0), Some(at_n.clone()), n.typed()),
            present(h, Part::Hypothesis(0), None, h.typed()),
        ],
        columns: vec![then(x1), then(x2)],
    };
    let inner = NodeRecord {
        kind: NodeKind::Ind(Recursion {
            sort: p.nat_sort,
            place: PatPlace::column(0),
            serves: vec![serves(1)],
            indices: Vec::new(),
            goal: p.nat,
            block: None,
            pinned: Vec::new(),
            solved: Vec::new(),
        }),
        at: Span(0),
        telescope: vec![
            present(n, Part::Before, Some(at_n), n.typed()),
            present(h, Part::Before, None, h.typed()),
            present(
                x,
                Part::InHand,
                Some(PatPlace::column(0)),
                typed(suc_m, nat),
            ),
            present(m, Part::Field(0), Some(at_m), m.typed()),
            present(k, Part::Hypothesis(0), None, k.typed()),
        ],
        columns: vec![
            then(x),
            ColumnThen {
                value: suc_n,
                ty: Some(nat),
            },
        ],
    };
    let nodes = Nodes {
        list: vec![Rc::new(outer), Rc::new(inner)],
        label: crate::state::Label::empty(Form::Clauses),
    };
    // f m (suc n) ↝ k ;  f (suc m) n ↝ h (suc m)
    let f = n2l(&mut p);
    let calls = &f.clauses[2].calls;
    let args = [m.typed(), typed(suc_n, nat)];
    assert_eq!(
        served(&mut p, &nodes, &calls[0], &args).ok(),
        Some("k".to_owned())
    );
    let args = [typed(suc_m, nat), n.typed()];
    assert_eq!(
        served(&mut p, &nodes, &calls[1], &args).ok(),
        Some("(h (suc m))".to_owned())
    );
}

// ---- whole functions, through the tree: each clause holds by refl of the emitted term

mod whole {
    use std::rc::Rc;

    use super::*;
    use crate::judge;
    use crate::model::{Model, Term};
    use crate::sem::{Ask, Leaf};
    use crate::tree;

    fn name(leaf: &Leaf<M>, n: u32) -> Typed<Val> {
        let row = leaf
            .names
            .iter()
            .find(|row| row.name == PatVar(n))
            .expect("the clause binds the name");
        typed(row.value, row.ty.expect("no dimension"))
    }

    /// A call in a body: served aside, as the elaborator does it.
    fn serve_in(
        m: &mut Model,
        leaf: &Leaf<M>,
        call: &Call<M>,
        args: &[Typed<Val>],
    ) -> Ask<Rc<Term>> {
        match m.aside(|m| serve(m, &leaf.nodes, call, args, &[])).0? {
            Ok(tm) => Ok(tm),
            Err(_) => panic!("the call is refused"),
        }
    }

    fn compiled(p: &mut Prelude, f: &Function<M>) -> Val {
        let tm = match tree::compile(&mut p.m, f) {
            Ok(tm) => tm,
            Err(_) => panic!("the function is refused"),
        };
        p.m.eval(&tm).unwrap_or_else(|_| panic!("a stop"))
    }

    fn at(p: &mut Prelude, f: Val, args: &[Val]) -> Val {
        args.iter().fold(f, |f, a| {
            p.m.apply(f, *a).unwrap_or_else(|_| panic!("a stop"))
        })
    }

    fn holds(p: &mut Prelude, a: Val, b: Val, ty: Val) -> bool {
        judge::converts(&mut p.m, a, b, ty)
            .unwrap_or_else(|_| panic!("a stop"))
            .is_ok()
    }

    /// 11.8, 2 and 4, as [`takes`] tells it. `f (suc m) n` is served by the root's node on the second column, whose reach is the first: what the call has there goes into the
    /// term. `f m (suc n)` is served by the node beneath, on the reach's copy, which binds nothing again: both its arguments are compared, and dropped.
    #[test]
    fn what_a_served_term_takes_of_the_calls_own_arguments() {
        let mut p = Prelude::new();
        let f = n2l(&mut p);
        let told = Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = told.clone();
        p.m.bodies.push((
            ClauseId(2),
            Rc::new(move |_, leaf| {
                for call in [1, 2, 9] {
                    let places = takes(&leaf.nodes, CallId(call));
                    let places = places.map(|all| {
                        (all.iter().map(|place| (place.column, place.path.len())))
                            .collect::<Vec<_>>()
                    });
                    seen.borrow_mut().push(places);
                }
                Ok(Rc::new(Term::Body(leaf.clause)))
            }),
        ));
        compiled(&mut p, &f);
        assert_eq!(*told.borrow(), vec![Some(vec![]), Some(vec![(0, 0)]), None]);
    }

    /// `length {A} {n} (cons m x xs) = suc (length xs)`: n stands in the reach, and its value goes into the served term; but it stands there as the index of the vector's type, and 11.8, 5's
    /// `refl` holds what the call has there to the part's own index. So it is taken, and not by the call's choice.
    #[test]
    fn what_the_indices_name_is_not_taken_by_the_calls_choice() {
        let mut p = Prelude::new();
        let f = length(&mut p);
        let told = Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = told.clone();
        p.m.bodies.push((
            ClauseId(1),
            Rc::new(move |_, leaf| {
                let columns = |all: Vec<&PatPlace<M>>| -> Vec<usize> {
                    all.iter().map(|place| place.column).collect()
                };
                seen.borrow_mut().extend([
                    takes(&leaf.nodes, CallId(0)).map(columns),
                    takes_by_the_calls_choice(&leaf.nodes, CallId(0)).map(columns),
                ]);
                Ok(Rc::new(Term::Body(leaf.clause)))
            }),
        ));
        compiled(&mut p, &f);
        assert_eq!(*told.borrow(), vec![Some(vec![1]), Some(vec![])]);
    }

    #[test]
    fn n2l_three_clauses_by_refl() {
        let mut p = Prelude::new();
        let f = n2l(&mut p);
        let (nat, zero, suc) = (p.nat, p.zero, p.suc);
        let to_nat = p.m.arrow(nat, nat);
        let binary = p.m.arrow(nat, to_nat);
        let (_, plus) = p.m.outer("plus", binary);
        p.m.bodies.push((
            ClauseId(0),
            Rc::new(move |m, _| Ok(m.con_tm(zero, &[], vec![], vec![]))),
        ));
        let call = f.clauses[1].calls[0].clone();
        p.m.bodies.push((
            ClauseId(1),
            Rc::new(move |m, leaf| {
                let z = m.con_value(zero, vec![]);
                serve_in(m, leaf, &call, &[typed(z, nat), name(leaf, 0)])
            }),
        ));
        let calls = f.clauses[2].calls.clone();
        p.m.bodies.push((
            ClauseId(2),
            Rc::new(move |m, leaf| {
                let (a, b) = (name(leaf, 0), name(leaf, 1));
                let (suc_a, suc_b) = (
                    m.con_value(suc, vec![a.value]),
                    m.con_value(suc, vec![b.value]),
                );
                let first = serve_in(m, leaf, &calls[0], &[a, typed(suc_b, nat)])?;
                let second = serve_in(m, leaf, &calls[1], &[typed(suc_a, nat), b])?;
                let plus = m.quote(plus)?;
                Ok(Sem::app(m, plus, vec![first, second]))
            }),
        ));
        let value = compiled(&mut p, &f);
        let (_, x) = p.m.outer("x", nat);
        let (_, m) = p.m.outer("m", nat);
        let (_, n) = p.m.outer("n", nat);
        let z = p.zero_value();
        let (suc_m, suc_n) = (p.suc_value(m), p.suc_value(n));
        // f x zero = zero
        let left = at(&mut p, value, &[x, z]);
        assert!(holds(&mut p, left, z, nat));
        // f zero (suc n) = f zero n
        let (left, right) = (at(&mut p, value, &[z, suc_n]), at(&mut p, value, &[z, n]));
        assert!(holds(&mut p, left, right, nat));
        // f (suc m) (suc n) = plus (f m (suc n)) (f (suc m) n)
        let left = at(&mut p, value, &[suc_m, suc_n]);
        let (one, two) = (
            at(&mut p, value, &[m, suc_n]),
            at(&mut p, value, &[suc_m, n]),
        );
        let right = at(&mut p, plus, &[one, two]);
        assert!(holds(&mut p, left, right, nat));
    }

    #[test]
    fn e4l_four_clauses_by_refl() {
        let mut p = Prelude::new();
        let f = e4l(&mut p);
        let (nat, bool_ty, zero, suc, ff) = (p.nat, p.bool_ty, p.zero, p.suc, p.ff);
        for k in 0..3 {
            p.m.bodies.push((
                ClauseId(k),
                Rc::new(move |m, _| Ok(m.con_tm(zero, &[], vec![], vec![]))),
            ));
        }
        let call = f.clauses[3].calls[0].clone();
        p.m.bodies.push((
            ClauseId(3),
            Rc::new(move |m, leaf| {
                let no = m.con_value(ff, vec![]);
                let args = [name(leaf, 3), name(leaf, 5), typed(no, bool_ty)];
                let served = serve_in(m, leaf, &call, &args)?;
                Ok(m.con_tm(suc, &[], vec![], vec![served]))
            }),
        ));
        let value = compiled(&mut p, &f);
        // the A of e4l's signature is the first outer variable that it made; a second of the same
        // name would be another type, so the arguments are made at the signature's own domain
        let crate::sem::TypeHead::Pi { cod, .. } = crate::judge::type_head_or_none(&mut p.m, f.ty)
            .map(|h| h.0)
            .unwrap_or_else(|_| panic!("a stop"))
        else {
            panic!("g's type is a Π")
        };
        let (_, k) = p.m.outer("k", nat);
        let at_k = p.m.inst(cod, k).unwrap_or_else(|_| panic!("a stop"));
        let crate::sem::TypeHead::Pi {
            dom: crate::sem::Dom::Term(vec_k),
            ..
        } = crate::judge::type_head_or_none(&mut p.m, at_k)
            .map(|h| h.0)
            .unwrap_or_else(|_| panic!("a stop"))
        else {
            panic!("g's type at k is a Π over a term")
        };
        let crate::sem::TypeHead::Data { ps, .. } =
            crate::judge::type_head_or_none(&mut p.m, vec_k)
                .map(|h| h.0)
                .unwrap_or_else(|_| panic!("a stop"))
        else {
            panic!("v's type is a data type")
        };
        let a_ty = ps[0].value;
        let (_, a) = p.m.outer("a", a_ty);
        let (_, b) = p.m.outer("b", a_ty);
        let (_, u) = p.m.outer("u", vec_k);
        let (_, n) = p.m.outer("n", nat);
        let vec_n = p.vec_ty(a_ty, n);
        let (_, v) = p.m.outer("v", vec_n);
        let (z, yes, no) = (
            p.zero_value(),
            p.m.con_value(p.tt, vec![]),
            p.m.con_value(p.ff, vec![]),
        );
        // g n v true = zero
        let left = at(&mut p, value, &[n, v, yes]);
        assert!(holds(&mut p, left, z, nat));
        // g zero nil false = zero
        let nil = p.m.con_value(p.nil, vec![]);
        let left = at(&mut p, value, &[z, nil, no]);
        assert!(holds(&mut p, left, z, nat));
        // g (suc zero) (cons zero a nil) false = zero
        let (one, single) = (p.suc_value(z), p.m.con_value(p.cons, vec![z, a, nil]));
        let left = at(&mut p, value, &[one, single, no]);
        assert!(holds(&mut p, left, z, nat));
        // g (suc (suc k)) (cons (suc k) a (cons k b u)) false = suc (g k u false)
        let suc_k = p.suc_value(k);
        let suc_suc_k = p.suc_value(suc_k);
        let inner = p.m.con_value(p.cons, vec![k, b, u]);
        let outer = p.m.con_value(p.cons, vec![suc_k, a, inner]);
        let left = at(&mut p, value, &[suc_suc_k, outer, no]);
        let right = at(&mut p, value, &[k, u, no]);
        let right = p.suc_value(right);
        assert!(holds(&mut p, left, right, nat));
    }

    #[test]
    fn two_rec_nodes_at_one_tree_node_six_clauses_by_refl() {
        // h zero b true = zero ; h (suc zero) b true = zero ; h (suc (suc a)) b true = h a b true
        // h a zero false = zero ; h a (suc zero) false = zero ; h a (suc (suc b)) false = h a b false
        // The tree splits column 3 first. There rec on column 1 serves the first call; the search is made
        // again at the same node, and rec on column 2, beneath it, serves the second (11.3, 5).
        let mut p = Prelude::new();
        let (nat, bool_ty, zero, suc, tt, ff) = (p.nat, p.bool_ty, p.zero, p.suc, p.tt, p.ff);
        let ty = pi(
            &mut p,
            vec![
                ("a", Box::new(move |_, _| nat)),
                ("b", Box::new(move |_, _| nat)),
                ("t", Box::new(move |_, _| bool_ty)),
            ],
            nat,
        );
        let z = || c(zero, vec![]);
        let one = || c(suc, vec![c(zero, vec![])]);
        let two = |n: u32| c(suc, vec![c(suc, vec![v(n)])]);
        let f = function(
            ty,
            vec![E; 3],
            vec![
                clause(0, vec![z(), v(0), c(tt, vec![])], vec![]),
                clause(1, vec![one(), v(0), c(tt, vec![])], vec![]),
                clause(
                    2,
                    vec![two(0), v(1), c(tt, vec![])],
                    vec![call(0, vec![rv(0), rv(1), rc(tt, vec![])])],
                ),
                clause(3, vec![v(0), z(), c(ff, vec![])], vec![]),
                clause(4, vec![v(0), one(), c(ff, vec![])], vec![]),
                clause(
                    5,
                    vec![v(0), two(1), c(ff, vec![])],
                    vec![call(1, vec![rv(0), rv(1), rc(ff, vec![])])],
                ),
            ],
        );
        for k in [0, 1, 3, 4] {
            p.m.bodies.push((
                ClauseId(k),
                Rc::new(move |m, _| Ok(m.con_tm(zero, &[], vec![], vec![]))),
            ));
        }
        for (k, flag) in [(2, tt), (5, ff)] {
            let call = f.clauses[k as usize].calls[0].clone();
            p.m.bodies.push((
                ClauseId(k),
                Rc::new(move |m, leaf| {
                    let flag = m.con_value(flag, vec![]);
                    let args = [name(leaf, 0), name(leaf, 1), typed(flag, bool_ty)];
                    serve_in(m, leaf, &call, &args)
                }),
            ));
        }
        let value = compiled(&mut p, &f);
        let (_, a) = p.m.outer("a", nat);
        let (_, b) = p.m.outer("b", nat);
        let (zero, yes, no) = (
            p.zero_value(),
            p.m.con_value(tt, vec![]),
            p.m.con_value(ff, vec![]),
        );
        let one = p.suc_value(zero);
        let (suc_a, suc_b) = (p.suc_value(a), p.suc_value(b));
        let (two_a, two_b) = (p.suc_value(suc_a), p.suc_value(suc_b));
        for args in [[zero, b, yes], [one, b, yes], [a, zero, no], [a, one, no]] {
            let left = at(&mut p, value, &args);
            assert!(holds(&mut p, left, zero, nat));
        }
        let (left, right) = (
            at(&mut p, value, &[two_a, b, yes]),
            at(&mut p, value, &[a, b, yes]),
        );
        assert!(holds(&mut p, left, right, nat));
        let (left, right) = (
            at(&mut p, value, &[a, two_b, no]),
            at(&mut p, value, &[a, b, no]),
        );
        assert!(holds(&mut p, left, right, nat));
    }

    /// The bodies of E4l.
    fn e4l_bodies(p: &mut Prelude, f: &Function<M>) {
        let (bool_ty, zero, suc, ff) = (p.bool_ty, p.zero, p.suc, p.ff);
        for k in 0..3 {
            p.m.bodies.push((
                ClauseId(k),
                Rc::new(move |m, _| Ok(m.con_tm(zero, &[], vec![], vec![]))),
            ));
        }
        let call = f.clauses[3].calls[0].clone();
        p.m.bodies.push((
            ClauseId(3),
            Rc::new(move |m, leaf| {
                let no = m.con_value(ff, vec![]);
                let args = [name(leaf, 3), name(leaf, 5), typed(no, bool_ty)];
                let served = serve_in(m, leaf, &call, &args)?;
                Ok(m.con_tm(suc, &[], vec![], vec![served]))
            }),
        ));
    }

    #[test]
    fn law_2_e4l_at_an_instance_the_term_is_the_bases_at_the_instance() {
        let mut p = Prelude::new();
        let (mut f, a) = e4l_over(&mut p);
        e4l_bodies(&mut p, &f);
        let base = compiled(&mut p, &f);
        let sigma = [(a, p.nat)];
        let base_at_sigma =
            p.m.instance(base, &sigma)
                .unwrap_or_else(|_| panic!("a stop"));
        f.ty =
            p.m.instance(f.ty, &sigma)
                .unwrap_or_else(|_| panic!("a stop"));
        let instance = compiled(&mut p, &f);
        assert!(holds(&mut p, instance, base_at_sigma, f.ty));
    }

    #[test]
    fn the_one_exception_the_verdict_falls_at_a_call_that_leaves_a_varying_argument_unwritten() {
        // f x z (w1 t r) nil = zero ; f x z (w1 t r) (cons m a u) = f x _ r u
        // at (x : F) (z : ℕ) (y : W F x) (v : Vec ℕ z) → ℕ. At an open F the blank takes the value m; at
        // F := ⊤ the reach is empty, and 11.8's step 3 asks m ≡ suc m.
        let mut p = Prelude::new();
        let (param, param_value) = p.m.generic("F", p.type0);
        let (index, _) = p.m.generic("i", param_value);
        let w = p.m.declare_data("W", 0, vec![param], vec![index]);
        let (t, t_value) = p.m.generic("t", param_value);
        let w_t = p.m.data_value(w, vec![param_value], vec![t_value]);
        let (r, _) = p.m.generic("r", w_t);
        let w1 =
            p.m.declare_con(w, "w1", vec![(t, false), (r, false)], vec![t_value]);
        let (f_var, f_value) = p.m.outer("F", p.type0);
        let (nat, nil, cons, zero) = (p.nat, p.nil, p.cons, p.zero);
        let ty = pi(
            &mut p,
            vec![
                ("x", Box::new(move |_, _| f_value)),
                ("z", Box::new(move |_, _| nat)),
                (
                    "y",
                    Box::new(move |p, xs| p.m.data_value(w, vec![f_value], vec![xs[0]])),
                ),
                ("v", Box::new(move |p, xs| p.vec_ty(nat, xs[1]))),
            ],
            nat,
        );
        let third = || c(w1, vec![v(2), v(3)]);
        let mut f = function(
            ty,
            vec![E; 4],
            vec![
                clause(0, vec![v(0), v(1), third(), c(nil, vec![])], vec![]),
                clause(
                    1,
                    vec![v(0), v(1), third(), c(cons, vec![v(4), v(5), v(6)])],
                    vec![call(0, vec![rv(0), CallArg::Blank, rv(3), rv(6)])],
                ),
            ],
        );
        p.m.bodies.push((
            ClauseId(0),
            Rc::new(move |m, _| Ok(m.con_tm(zero, &[], vec![], vec![]))),
        ));
        let text = f.clauses[1].calls[0].clone();
        let refusals = Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = refusals.clone();
        p.m.bodies.push((
            ClauseId(1),
            Rc::new(move |m, leaf| {
                let args = [name(leaf, 0), name(leaf, 4), name(leaf, 3), name(leaf, 6)];
                let served = m.aside(|m| serve(m, &leaf.nodes, &text, &args, &[])).0?;
                match served {
                    Ok(tm) => {
                        seen.borrow_mut().push(None);
                        Ok(tm)
                    }
                    Err(failed) => {
                        let Why::CallDiffers { place, blank, .. } = failed.into_parts().0 else {
                            panic!("another refusal")
                        };
                        seen.borrow_mut().push(Some((place.column, blank)));
                        Ok(m.con_tm(zero, &[], vec![], vec![]))
                    }
                }
            }),
        ));
        compiled(&mut p, &f);
        f.ty =
            p.m.instance(f.ty, &[(f_var, p.top)])
                .unwrap_or_else(|_| panic!("a stop"));
        compiled(&mut p, &f);
        assert_eq!(*refusals.borrow(), vec![None, Some((1, true))]);
    }

    #[test]
    fn length_two_clauses_by_refl() {
        let mut p = Prelude::new();
        let f = length(&mut p);
        let (nat, zero, suc, type0) = (p.nat, p.zero, p.suc, p.type0);
        p.m.bodies.push((
            ClauseId(0),
            Rc::new(move |m, _| Ok(m.con_tm(zero, &[], vec![], vec![]))),
        ));
        let call = f.clauses[1].calls[0].clone();
        p.m.bodies.push((
            ClauseId(1),
            Rc::new(move |m, leaf| {
                // the blanks at their values: A from xs's type, n the field m
                let xs = name(leaf, 2);
                let crate::sem::TypeHead::Data { ps, .. } =
                    crate::judge::type_head_or_none(m, xs.ty).map(|h| h.0)?
                else {
                    panic!("xs's type is a data type")
                };
                let args = [typed(ps[0].value, type0), name(leaf, 0), xs];
                let served = serve_in(m, leaf, &call, &args)?;
                Ok(m.con_tm(suc, &[], vec![], vec![served]))
            }),
        ));
        let value = compiled(&mut p, &f);
        let (_, a_ty) = p.m.outer("A", type0);
        let (_, m) = p.m.outer("m", nat);
        let (_, x) = p.m.outer("x", a_ty);
        let vec_m = p.vec_ty(a_ty, m);
        let (_, xs) = p.m.outer("xs", vec_m);
        let (z, suc_m) = (p.zero_value(), p.suc_value(m));
        let nil = p.m.con_value(p.nil, vec![]);
        let left = at(&mut p, value, &[a_ty, z, nil]);
        assert!(holds(&mut p, left, z, nat));
        let cons = p.m.con_value(p.cons, vec![m, x, xs]);
        let left = at(&mut p, value, &[a_ty, suc_m, cons]);
        let right = at(&mut p, value, &[a_ty, m, xs]);
        let right = p.suc_value(right);
        assert!(holds(&mut p, left, right, nat));
    }
}

// ---- 11.9: functions declared together

mod block {
    use std::rc::Rc;

    use super::*;
    use crate::judge;
    use crate::model::{Model, Term};
    use crate::sem::{Ask, Leaf};
    use crate::tree;

    fn name(leaf: &Leaf<M>, n: u32) -> Typed<Val> {
        let row = (leaf.names.iter().find(|row| row.name == PatVar(n)))
            .expect("the clause binds the name");
        typed(row.value, row.ty.expect("no dimension"))
    }

    fn serve_in(
        m: &mut Model,
        leaf: &Leaf<M>,
        call: &Call<M>,
        args: &[Typed<Val>],
    ) -> Ask<Rc<Term>> {
        match m.aside(|m| serve(m, &leaf.nodes, call, args, &[])).0? {
            Ok(tm) => Ok(tm),
            Err(_) => panic!("the call is refused"),
        }
    }

    /// A call of member `of`.
    fn call_of(of: u32, id: u32, args: Vec<CallArg<M>>) -> Call<M> {
        Call {
            of: FunctionId(of),
            ..call(id, args)
        }
    }

    fn member(id: u32, ty: Val, binders: Vec<Plicity>, clauses: Vec<Clause<M>>) -> Function<M> {
        Function {
            id: FunctionId(id),
            ..function(ty, binders, clauses)
        }
    }

    fn compiled(p: &mut Prelude, block: &[Function<M>]) -> Vec<Val> {
        let terms = match tree::compile_block(&mut p.m, block) {
            Ok(terms) => terms,
            Err(_) => panic!("the block is refused"),
        };
        (terms.iter())
            .map(|tm| {
                assert!(
                    p.m.unbound(tm).is_empty(),
                    "an emitted term names a binder that nothing above it binds"
                );
                p.m.eval(tm).unwrap_or_else(|_| panic!("a stop"))
            })
            .collect()
    }

    fn at(p: &mut Prelude, f: Val, args: &[Val]) -> Val {
        (args.iter()).fold(f, |f, a| {
            p.m.apply(f, *a).unwrap_or_else(|_| panic!("a stop"))
        })
    }

    fn holds(p: &mut Prelude, a: Val, b: Val, ty: Val) -> bool {
        (judge::converts(&mut p.m, a, b, ty).unwrap_or_else(|_| panic!("a stop"))).is_ok()
    }

    /// The model tells a clause's body by its ClauseId alone, so a block's clauses are numbered through.
    #[test]
    fn even_and_odd_four_clauses_by_refl() {
        // even zero = true ; even (suc n) = odd n ; odd zero = false ; odd (suc n) = even n
        let mut p = Prelude::new();
        let (nat, bool_ty, zero, suc, tt, ff) = (p.nat, p.bool_ty, p.zero, p.suc, p.tt, p.ff);
        let ty = pi(&mut p, vec![("n", Box::new(move |_, _| nat))], bool_ty);
        let even = member(
            0,
            ty,
            vec![E],
            vec![
                clause(0, vec![c(zero, vec![])], vec![]),
                clause(
                    1,
                    vec![c(suc, vec![v(0)])],
                    vec![call_of(1, 0, vec![rv(0)])],
                ),
            ],
        );
        let odd = member(
            1,
            ty,
            vec![E],
            vec![
                clause(2, vec![c(zero, vec![])], vec![]),
                clause(
                    3,
                    vec![c(suc, vec![v(0)])],
                    vec![call_of(0, 1, vec![rv(0)])],
                ),
            ],
        );
        for (id, value) in [(0, tt), (2, ff)] {
            (p.m.bodies).push((
                ClauseId(id),
                Rc::new(move |m, _| Ok(m.con_tm(value, &[], vec![], vec![]))),
            ));
        }
        for (id, f) in [(1, &even), (3, &odd)] {
            let call = f.clauses[1].calls[0].clone();
            (p.m.bodies).push((
                ClauseId(id),
                Rc::new(move |m, leaf| serve_in(m, leaf, &call, &[name(leaf, 0)])),
            ));
        }
        let made = compiled(&mut p, &[even, odd]);
        let (even, odd) = (made[0], made[1]);
        let (_, n) = p.m.outer("n", nat);
        let (z, suc_n) = (p.zero_value(), p.suc_value(n));
        let (yes, no) = (p.m.con_value(tt, vec![]), p.m.con_value(ff, vec![]));
        let left = at(&mut p, even, &[z]);
        assert!(holds(&mut p, left, yes, bool_ty));
        let left = at(&mut p, odd, &[z]);
        assert!(holds(&mut p, left, no, bool_ty));
        let (left, right) = (at(&mut p, even, &[suc_n]), at(&mut p, odd, &[n]));
        assert!(holds(&mut p, left, right, bool_ty));
        let (left, right) = (at(&mut p, odd, &[suc_n]), at(&mut p, even, &[n]));
        assert!(holds(&mut p, left, right, bool_ty));
        // and a false control
        let (left, right) = (at(&mut p, even, &[suc_n]), at(&mut p, even, &[n]));
        assert!(!holds(&mut p, left, right, bool_ty));
    }

    #[test]
    fn an_argument_that_is_handed_on_is_generalized_the_smallest_pair() {
        // f : (a : ℕ) → ℕ → ℕ            g : ℕ → (a : ℕ) → ℕ      (the columns in another order)
        // f a zero = a                    g zero a = a
        // f a (suc n) = g n (suc a)       g (suc zero) a = a
        //                                 g (suc (suc n)) a = f a n
        let mut p = Prelude::new();
        let (nat, zero, suc) = (p.nat, p.zero, p.suc);
        let ty = pi(
            &mut p,
            vec![
                ("x", Box::new(move |_, _| nat)),
                ("y", Box::new(move |_, _| nat)),
            ],
            nat,
        );
        let f = member(
            0,
            ty,
            vec![E, E],
            vec![
                clause(0, vec![v(0), c(zero, vec![])], vec![]),
                clause(
                    1,
                    vec![v(0), c(suc, vec![v(1)])],
                    vec![call_of(1, 0, vec![rv(1), rc(suc, vec![rv(0)])])],
                ),
            ],
        );
        let g = member(
            1,
            ty,
            vec![E, E],
            vec![
                clause(2, vec![c(zero, vec![]), v(0)], vec![]),
                clause(3, vec![c(suc, vec![c(zero, vec![])]), v(0)], vec![]),
                clause(
                    4,
                    vec![c(suc, vec![c(suc, vec![v(0)])]), v(1)],
                    vec![call_of(0, 1, vec![rv(1), rv(0)])],
                ),
            ],
        );
        for (id, n) in [(0, 0), (2, 0), (3, 0)] {
            (p.m.bodies).push((
                ClauseId(id),
                Rc::new(move |m, leaf| m.quote(name(leaf, n).value)),
            ));
        }
        let call = f.clauses[1].calls[0].clone();
        (p.m.bodies).push((
            ClauseId(1),
            Rc::new(move |m, leaf| {
                let (a, n) = (name(leaf, 0), name(leaf, 1));
                let suc_a = m.con_value(suc, vec![a.value]);
                serve_in(m, leaf, &call, &[n, typed(suc_a, nat)])
            }),
        ));
        let call = g.clauses[2].calls[0].clone();
        (p.m.bodies).push((
            ClauseId(4),
            Rc::new(move |m, leaf| serve_in(m, leaf, &call, &[name(leaf, 1), name(leaf, 0)])),
        ));
        let made = compiled(&mut p, &[f, g]);
        let (f, g) = (made[0], made[1]);
        let (_, a) = p.m.outer("a", nat);
        let (_, n) = p.m.outer("n", nat);
        let z = p.zero_value();
        let (suc_a, suc_n, one) = (p.suc_value(a), p.suc_value(n), p.suc_value(z));
        let two_n = p.suc_value(suc_n);
        for (left, right) in [
            (at(&mut p, f, &[a, z]), a),
            (at(&mut p, g, &[z, a]), a),
            (at(&mut p, g, &[one, a]), a),
        ] {
            assert!(holds(&mut p, left, right, nat));
        }
        let (left, right) = (at(&mut p, f, &[a, suc_n]), at(&mut p, g, &[n, suc_a]));
        assert!(holds(&mut p, left, right, nat));
        let (left, right) = (at(&mut p, g, &[two_n, a]), at(&mut p, f, &[a, n]));
        assert!(holds(&mut p, left, right, nat));
    }

    /// L (A : Type 0) : Type 0 ; ln ; lc : A → L A → L A
    fn list(p: &mut Prelude) -> (crate::model::SortId, ConId, ConId) {
        let (param, param_value) = p.m.generic("A", p.type0);
        let list = p.m.declare_data("L", 0, vec![param], vec![]);
        let ln = p.m.declare_con(list, "ln", vec![], vec![]);
        let (x, _) = p.m.generic("x", param_value);
        let l_a = p.m.data_value(list, vec![param_value], vec![]);
        let (t, _) = p.m.generic("t", l_a);
        let lc =
            p.m.declare_con(list, "lc", vec![(x, false), (t, false)], vec![]);
        (list, ln, lc)
    }

    #[test]
    fn a_parameter_column_at_two_positions_and_a_reach_four_clauses_by_refl() {
        // up : (A : Type 0) → L A → ℕ → ℕ             on : ℕ → (A : Type 0) → L A → ℕ
        // up A ln k = k                               on k A ln = k
        // up A (lc x t) k = on (suc k) A t            on k A (lc x t) = up A t (suc k)
        let mut p = Prelude::new();
        let (list, ln, lc) = list(&mut p);
        let (nat, type0, suc) = (p.nat, p.type0, p.suc);
        let up_ty = pi(
            &mut p,
            vec![
                ("A", Box::new(move |_, _| type0)),
                (
                    "v",
                    Box::new(move |p, xs| p.m.data_value(list, vec![xs[0]], vec![])),
                ),
                ("k", Box::new(move |_, _| nat)),
            ],
            nat,
        );
        let on_ty = pi(
            &mut p,
            vec![
                ("k", Box::new(move |_, _| nat)),
                ("A", Box::new(move |_, _| type0)),
                (
                    "v",
                    Box::new(move |p, xs| p.m.data_value(list, vec![xs[1]], vec![])),
                ),
            ],
            nat,
        );
        let up = member(
            0,
            up_ty,
            vec![E; 3],
            vec![
                clause(0, vec![v(0), c(ln, vec![]), v(1)], vec![]),
                clause(
                    1,
                    vec![v(0), c(lc, vec![v(1), v(2)]), v(3)],
                    vec![call_of(1, 0, vec![rc(suc, vec![rv(3)]), rv(0), rv(2)])],
                ),
            ],
        );
        let on = member(
            1,
            on_ty,
            vec![E; 3],
            vec![
                clause(2, vec![v(0), v(1), c(ln, vec![])], vec![]),
                clause(
                    3,
                    vec![v(0), v(1), c(lc, vec![v(2), v(3)])],
                    vec![call_of(0, 1, vec![rv(1), rv(3), rc(suc, vec![rv(0)])])],
                ),
            ],
        );
        (p.m.bodies).push((ClauseId(0), Rc::new(|m, leaf| m.quote(name(leaf, 1).value))));
        (p.m.bodies).push((ClauseId(2), Rc::new(|m, leaf| m.quote(name(leaf, 0).value))));
        let call = up.clauses[1].calls[0].clone();
        (p.m.bodies).push((
            ClauseId(1),
            Rc::new(move |m, leaf| {
                let suc_k = m.con_value(suc, vec![name(leaf, 3).value]);
                serve_in(
                    m,
                    leaf,
                    &call,
                    &[typed(suc_k, nat), name(leaf, 0), name(leaf, 2)],
                )
            }),
        ));
        let call = on.clauses[1].calls[0].clone();
        (p.m.bodies).push((
            ClauseId(3),
            Rc::new(move |m, leaf| {
                let suc_k = m.con_value(suc, vec![name(leaf, 0).value]);
                serve_in(
                    m,
                    leaf,
                    &call,
                    &[name(leaf, 1), name(leaf, 3), typed(suc_k, nat)],
                )
            }),
        ));
        let made = compiled(&mut p, &[up, on]);
        let (up, on) = (made[0], made[1]);
        let (_, a) = p.m.outer("A", type0);
        let (_, k) = p.m.outer("k", nat);
        let (_, x) = p.m.outer("x", a);
        let l_a = p.m.data_value(list, vec![a], vec![]);
        let (_, t) = p.m.outer("t", l_a);
        let (nil, cons, suc_k) = (
            p.m.con_value(ln, vec![]),
            p.m.con_value(lc, vec![x, t]),
            p.suc_value(k),
        );
        let left = at(&mut p, up, &[a, nil, k]);
        assert!(holds(&mut p, left, k, nat));
        let left = at(&mut p, on, &[k, a, nil]);
        assert!(holds(&mut p, left, k, nat));
        let (left, right) = (
            at(&mut p, up, &[a, cons, k]),
            at(&mut p, on, &[suc_k, a, t]),
        );
        assert!(holds(&mut p, left, right, nat));
        let (left, right) = (
            at(&mut p, on, &[k, a, cons]),
            at(&mut p, up, &[a, t, suc_k]),
        );
        assert!(holds(&mut p, left, right, nat));
        // and a false control
        let (left, right) = (at(&mut p, up, &[a, cons, k]), at(&mut p, on, &[k, a, t]));
        assert!(!holds(&mut p, left, right, nat));
    }

    #[test]
    fn a_parameter_column_that_a_later_arguments_index_names_is_solved_beneath_the_step() {
        // T (n : ℕ) : Type 0 ; t0 ; ts : T n → T n.      f , g : (n : ℕ) → T n → Fin n → ℕ
        // f n t0 i = zero ; f n (ts t) (fz k) = g n t (fz k) ; f n (ts t) (fs k i) = g n t (fs k i)
        // g n t0 i = zero ; g n (ts t) i = f n t i
        // n is a parameter column. Beneath the step f splits i : Fin p, and 'suc k ≃ p' is Binder's, p being live.
        let mut p = Prelude::new();
        let (param, param_value) = p.m.generic("n", p.nat);
        let t_sort = p.m.declare_data("T", 0, vec![param], vec![]);
        let t0 = p.m.declare_con(t_sort, "t0", vec![], vec![]);
        let t_n = p.m.data_value(t_sort, vec![param_value], vec![]);
        let (r, _) = p.m.generic("r", t_n);
        let ts = p.m.declare_con(t_sort, "ts", vec![(r, false)], vec![]);
        let (nat, fin, fz, fs, zero) = (p.nat, p.fin, p.fz, p.fs, p.zero);
        let ty = pi(
            &mut p,
            vec![
                ("n", Box::new(move |_, _| nat)),
                (
                    "t",
                    Box::new(move |p, xs| p.m.data_value(t_sort, vec![xs[0]], vec![])),
                ),
                (
                    "i",
                    Box::new(move |p, xs| p.m.data_value(fin, vec![], vec![xs[0]])),
                ),
            ],
            nat,
        );
        let f = member(
            0,
            ty,
            vec![E; 3],
            vec![
                clause(0, vec![v(0), c(t0, vec![]), v(1)], vec![]),
                clause(
                    1,
                    vec![v(0), c(ts, vec![v(1)]), c(fz, vec![v(2)])],
                    vec![call_of(1, 0, vec![rv(0), rv(1), rc(fz, vec![rv(2)])])],
                ),
                clause(
                    2,
                    vec![v(0), c(ts, vec![v(1)]), c(fs, vec![v(2), v(3)])],
                    vec![call_of(
                        1,
                        1,
                        vec![rv(0), rv(1), rc(fs, vec![rv(2), rv(3)])],
                    )],
                ),
            ],
        );
        let g = member(
            1,
            ty,
            vec![E; 3],
            vec![
                clause(3, vec![v(0), c(t0, vec![]), v(1)], vec![]),
                clause(
                    4,
                    vec![v(0), c(ts, vec![v(1)]), v(2)],
                    vec![call_of(0, 2, vec![rv(0), rv(1), rv(2)])],
                ),
            ],
        );
        for id in [0, 3] {
            (p.m.bodies).push((
                ClauseId(id),
                Rc::new(move |m, _| Ok(m.con_tm(zero, &[], vec![], vec![]))),
            ));
        }
        let fin_at = move |m: &mut Model, n: Val| m.data_value(fin, vec![], vec![n]);
        let call = f.clauses[1].calls[0].clone();
        (p.m.bodies).push((
            ClauseId(1),
            Rc::new(move |m, leaf| {
                let n = name(leaf, 0);
                let (i, ty) = (
                    m.con_value(fz, vec![name(leaf, 2).value]),
                    fin_at(m, n.value),
                );
                serve_in(m, leaf, &call, &[n, name(leaf, 1), typed(i, ty)])
            }),
        ));
        let call = f.clauses[2].calls[0].clone();
        (p.m.bodies).push((
            ClauseId(2),
            Rc::new(move |m, leaf| {
                let n = name(leaf, 0);
                let i = m.con_value(fs, vec![name(leaf, 2).value, name(leaf, 3).value]);
                let ty = fin_at(m, n.value);
                serve_in(m, leaf, &call, &[n, name(leaf, 1), typed(i, ty)])
            }),
        ));
        let call = g.clauses[1].calls[0].clone();
        (p.m.bodies).push((
            ClauseId(4),
            Rc::new(move |m, leaf| {
                serve_in(
                    m,
                    leaf,
                    &call,
                    &[name(leaf, 0), name(leaf, 1), name(leaf, 2)],
                )
            }),
        ));
        let made = compiled(&mut p, &[f, g]);
        let (f, g) = (made[0], made[1]);
        let (_, k) = p.m.outer("k", nat);
        let suc_k = p.suc_value(k);
        let t_ty = p.m.data_value(t_sort, vec![suc_k], vec![]);
        let (_, t) = p.m.outer("t", t_ty);
        let fin_k = p.m.data_value(fin, vec![], vec![k]);
        let (_, j) = p.m.outer("j", fin_k);
        let fin_suc_k = p.m.data_value(fin, vec![], vec![suc_k]);
        let (_, i) = p.m.outer("i", fin_suc_k);
        let (ts_t, at_fz, at_fs) = (
            p.m.con_value(ts, vec![t]),
            p.m.con_value(fz, vec![k]),
            p.m.con_value(fs, vec![k, j]),
        );
        for later in [at_fz, at_fs] {
            let (left, right) = (
                at(&mut p, f, &[suc_k, ts_t, later]),
                at(&mut p, g, &[suc_k, t, later]),
            );
            assert!(holds(&mut p, left, right, nat));
        }
        let (left, right) = (
            at(&mut p, g, &[suc_k, ts_t, i]),
            at(&mut p, f, &[suc_k, t, i]),
        );
        assert!(holds(&mut p, left, right, nat));
    }

    #[test]
    fn a_parameter_column_whose_declared_type_names_a_position_of_kind_a_stands_at_its_witness() {
        // Wq (F : Type 0) (Q : F → Type 0) (u : F) (v : Q u) ; qz ; qs : Wq F Q u v → Wq F Q u v.   Γ = QF : ⊤ → Type 0
        // f , g : (u : ⊤) (v : QF u) → Wq ⊤ QF u v → ℕ → ℕ
        // f u v qz n = n ; f u v (qs t) n = g u v t (suc n) ; g u v qz n = zero ; g u v (qs t) n = f u v t n
        // u : ⊤ lives before u, so its position is of kind (a), and u is generalized; v's stays
        // (b). p for v is bound at Φ's `Q u` at the WITNESS of u, `QF (record {})`: at u as spelled it would name f's own u,
        // which nothing above the shared term binds.
        let mut p = Prelude::new();
        let (nat, type0, top, zero, suc) = (p.nat, p.type0, p.top, p.zero, p.suc);
        let (f_param, f_value) = p.m.generic("F", type0);
        let q_ty = p.m.arrow(f_value, type0);
        let (q_param, q_value) = p.m.generic("Q", q_ty);
        let (u_param, u_value) = p.m.generic("u", f_value);
        let q_u =
            p.m.apply(q_value, u_value)
                .unwrap_or_else(|_| panic!("a stop"));
        let (v_param, v_value) = p.m.generic("v", q_u);
        let wq =
            p.m.declare_data("Wq", 0, vec![f_param, q_param, u_param, v_param], vec![]);
        let qz = p.m.declare_con(wq, "qz", vec![], vec![]);
        let itself =
            p.m.data_value(wq, vec![f_value, q_value, u_value, v_value], vec![]);
        let (r, _) = p.m.generic("r", itself);
        let qs = p.m.declare_con(wq, "qs", vec![(r, false)], vec![]);
        let family = p.m.arrow(top, type0);
        let (_, qf) = p.m.outer("QF", family);
        let qf_at =
            move |p: &mut Prelude, u: Val| p.m.apply(qf, u).unwrap_or_else(|_| panic!("a stop"));
        let ty = pi(
            &mut p,
            vec![
                ("u", Box::new(move |_, _| top)),
                ("v", Box::new(move |p, xs| qf_at(p, xs[0]))),
                (
                    "t",
                    Box::new(move |p, xs| p.m.data_value(wq, vec![top, qf, xs[0], xs[1]], vec![])),
                ),
                ("n", Box::new(move |_, _| nat)),
            ],
            nat,
        );
        let clauses = |first: u32, of: u32, last: CallArg<M>| {
            vec![
                clause(first, vec![v(0), v(1), c(qz, vec![]), v(2)], vec![]),
                clause(
                    first + 1,
                    vec![v(0), v(1), c(qs, vec![v(2)]), v(3)],
                    vec![call_of(of, first, vec![rv(0), rv(1), rv(2), last])],
                ),
            ]
        };
        let f = member(0, ty, vec![E; 4], clauses(0, 1, rc(suc, vec![rv(3)])));
        let g = member(1, ty, vec![E; 4], clauses(2, 0, rv(3)));
        (p.m.bodies).push((ClauseId(0), Rc::new(|m, leaf| m.quote(name(leaf, 2).value))));
        (p.m.bodies).push((
            ClauseId(2),
            Rc::new(move |m, _| Ok(m.con_tm(zero, &[], vec![], vec![]))),
        ));
        let call = f.clauses[1].calls[0].clone();
        (p.m.bodies).push((
            ClauseId(1),
            Rc::new(move |m, leaf| {
                let suc_n = m.con_value(suc, vec![name(leaf, 3).value]);
                let args = [
                    name(leaf, 0),
                    name(leaf, 1),
                    name(leaf, 2),
                    typed(suc_n, nat),
                ];
                serve_in(m, leaf, &call, &args)
            }),
        ));
        let call = g.clauses[1].calls[0].clone();
        (p.m.bodies).push((
            ClauseId(3),
            Rc::new(move |m, leaf| {
                let args = [name(leaf, 0), name(leaf, 1), name(leaf, 2), name(leaf, 3)];
                serve_in(m, leaf, &call, &args)
            }),
        ));
        let made = compiled(&mut p, &[f, g]);
        let (f, g) = (made[0], made[1]);
        let (_, u) = p.m.outer("u", top);
        let v_ty = qf_at(&mut p, u);
        let (_, v_) = p.m.outer("v", v_ty);
        let t_ty = p.m.data_value(wq, vec![top, qf, u, v_], vec![]);
        let (_, t) = p.m.outer("t", t_ty);
        let (_, n) = p.m.outer("n", nat);
        let (at_qz, at_qs, suc_n, z) = (
            p.m.con_value(qz, vec![]),
            p.m.con_value(qs, vec![t]),
            p.suc_value(n),
            p.zero_value(),
        );
        let left = at(&mut p, f, &[u, v_, at_qz, n]);
        assert!(holds(&mut p, left, n, nat));
        let left = at(&mut p, g, &[u, v_, at_qz, n]);
        assert!(holds(&mut p, left, z, nat));
        let (left, right) = (
            at(&mut p, f, &[u, v_, at_qs, n]),
            at(&mut p, g, &[u, v_, t, suc_n]),
        );
        assert!(holds(&mut p, left, right, nat));
        let (left, right) = (
            at(&mut p, g, &[u, v_, at_qs, n]),
            at(&mut p, f, &[u, v_, t, n]),
        );
        assert!(holds(&mut p, left, right, nat));
    }

    #[test]
    fn a_parameter_at_a_type_with_one_element_is_fixed_however_it_is_spelled() {
        // D (n : ℕ) (g : Fin n → ⊤) : Type 0 ; d0 : D n g ; ds : D n g → D n g.   Γ = h : (n : ℕ) → Fin n → ⊤
        // f1 , f2 : (n : ℕ) (g : Fin n → ⊤) (y : D n t) → ℕ, t being g, or h n
        // f1 n g d0 = zero ; f1 n g (ds r) = suc (f2 n g r) ; and f2 likewise, calling f1
        // The second parameter's TYPE names n, so (a) says no; it has one element, so the two signatures convert: the
        // position is fixed, by its witness, and g is generalized with the member's other arguments (11.9.3, 3 (a')).
        let mut p = Prelude::new();
        let (nat, top, fin, zero, suc) = (p.nat, p.top, p.fin, p.zero, p.suc);
        let to_top = move |p: &mut Prelude, n: Val| {
            let fin_n = p.m.data_value(fin, vec![], vec![n]);
            p.m.arrow(fin_n, top)
        };
        let (n_param, n) = p.m.generic("n", nat);
        let at_n = to_top(&mut p, n);
        let (g_param, g) = p.m.generic("g", at_n);
        let d = p.m.declare_data("D", 0, vec![n_param, g_param], vec![]);
        let d0 = p.m.declare_con(d, "d0", vec![], vec![]);
        let d_n_g = p.m.data_value(d, vec![n, g], vec![]);
        let (r, _) = p.m.generic("r", d_n_g);
        let ds = p.m.declare_con(d, "ds", vec![(r, false)], vec![]);
        let (hn, hn_value) = p.m.generic("n", nat);
        let cod = to_top(&mut p, hn_value);
        let h_ty = p.m.pi_value(hn, cod);
        let (_, h) = p.m.outer("h", h_ty);
        let mut made = Vec::new();
        for spelled_by_h in [false, true] {
            let ty = pi(
                &mut p,
                vec![
                    ("n", Box::new(move |_, _| nat)),
                    ("g", Box::new(move |p, xs| to_top(p, xs[0]))),
                    (
                        "y",
                        Box::new(move |p, xs| {
                            let t = match spelled_by_h {
                                true => p.m.apply(h, xs[0]).unwrap_or_else(|_| panic!("a stop")),
                                false => xs[1],
                            };
                            p.m.data_value(d, vec![xs[0], t], vec![])
                        }),
                    ),
                ],
                nat,
            );
            let one = |id: u32, other: u32| {
                member(
                    id,
                    ty,
                    vec![E; 3],
                    vec![
                        clause(2 * id, vec![v(0), v(1), c(d0, vec![])], vec![]),
                        clause(
                            2 * id + 1,
                            vec![v(0), v(1), c(ds, vec![v(2)])],
                            vec![call_of(other, id, vec![rv(0), rv(1), rv(2)])],
                        ),
                    ],
                )
            };
            let block = [one(0, 1), one(1, 0)];
            p.m.bodies.clear();
            for f in &block {
                (p.m.bodies).push((
                    f.clauses[0].id,
                    Rc::new(move |m, _| Ok(m.con_tm(zero, &[], vec![], vec![]))),
                ));
                let call = f.clauses[1].calls[0].clone();
                (p.m.bodies).push((
                    f.clauses[1].id,
                    Rc::new(move |m, leaf| {
                        let args = [name(leaf, 0), name(leaf, 1), name(leaf, 2)];
                        let served = serve_in(m, leaf, &call, &args)?;
                        Ok(m.con_tm(suc, &[], vec![], vec![served]))
                    }),
                ));
            }
            made.push((compiled(&mut p, &block), ty));
        }
        // Law 1: the two spellings' members convert, at the signature that the two share up to conversion.
        let ((by_g, ty), (by_h, _)) = (&made[0], &made[1]);
        assert!(holds(&mut p, by_g[0], by_h[0], *ty));
        assert!(holds(&mut p, by_g[1], by_h[1], *ty));
        // The second clause, by conversion, at open arguments.
        let (_, n) = p.m.outer("n", nat);
        let at_n = to_top(&mut p, n);
        let (_, g) = p.m.outer("g", at_n);
        let d_n_g = p.m.data_value(d, vec![n, g], vec![]);
        let (_, r) = p.m.outer("r", d_n_g);
        let ds_r = p.m.con_value(ds, vec![r]);
        let (left, inner) = (
            at(&mut p, by_h[0], &[n, g, ds_r]),
            at(&mut p, by_h[1], &[n, g, r]),
        );
        let right = p.suc_value(inner);
        assert!(holds(&mut p, left, right, nat));
    }

    #[test]
    fn a_block_with_no_call_and_a_member_with_no_eligible_column_is_refused_and_an_empty_block_is_empty()
     {
        // f zero = zero ; f (suc n) = zero ; g x = zero.   g writes no constructor, so it has no recursion variable.
        let mut p = Prelude::new();
        let (nat, zero, suc) = (p.nat, p.zero, p.suc);
        let ty = pi(&mut p, vec![("x", Box::new(move |_, _| nat))], nat);
        let f = member(
            0,
            ty,
            vec![E],
            vec![
                clause(0, vec![c(zero, vec![])], vec![]),
                clause(1, vec![c(suc, vec![v(0)])], vec![]),
            ],
        );
        let g = member(1, ty, vec![E], vec![clause(2, vec![v(0)], vec![])]);
        // g is joined to no call, so it is cut off and goes by 11.3: the block is admitted (11.9).
        assert!(matches!(crate::rec::together(&mut p.m, &[f, g]), Ok(made) if made.len() == 2));
        assert!(matches!(crate::rec::together(&mut p.m, &[]), Ok(none) if none.is_empty()));
    }

    #[test]
    fn a_call_that_hands_another_type_to_a_parameter_column_is_refused() {
        // up A (lc x t) = on ℕ t : 11.9.7, 3 asks r ≡ p at the parameter column
        let mut p = Prelude::new();
        let (list, ln, lc) = list(&mut p);
        let (nat, type0, zero) = (p.nat, p.type0, p.zero);
        let ty = pi(
            &mut p,
            vec![
                ("A", Box::new(move |_, _| type0)),
                (
                    "v",
                    Box::new(move |p, xs| p.m.data_value(list, vec![xs[0]], vec![])),
                ),
            ],
            nat,
        );
        let clauses = |first: u32, of: u32| {
            vec![
                clause(first, vec![v(0), c(ln, vec![])], vec![]),
                clause(
                    first + 1,
                    vec![v(0), c(lc, vec![v(1), v(2)])],
                    vec![call_of(of, first, vec![CallArg::Other, rv(2)])],
                ),
            ]
        };
        let up = member(0, ty, vec![E; 2], clauses(0, 1));
        let on = member(1, ty, vec![E; 2], clauses(2, 0));
        for id in [0, 2] {
            (p.m.bodies).push((
                ClauseId(id),
                Rc::new(move |m, _| Ok(m.con_tm(zero, &[], vec![], vec![]))),
            ));
        }
        let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
        for (id, f) in [(1, &up), (3, &on)] {
            let (call, seen) = (f.clauses[1].calls[0].clone(), seen.clone());
            (p.m.bodies).push((
                ClauseId(id),
                Rc::new(move |m, leaf| {
                    let args = [typed(nat, type0), name(leaf, 2)];
                    let Err(failed) = m.aside(|m| serve(m, &leaf.nodes, &call, &args, &[])).0?
                    else {
                        panic!("the call is served")
                    };
                    let Why::CallDiffers { place, .. } = failed.into_parts().0 else {
                        panic!("another refusal")
                    };
                    seen.borrow_mut().push(place.column);
                    Ok(m.con_tm(zero, &[], vec![], vec![]))
                }),
            ));
        }
        compiled(&mut p, &[up, on]);
        assert_eq!(*seen.borrow(), vec![0, 0]);
    }

    #[test]
    fn a_siblings_call_that_descends_nowhere_refuses_the_block() {
        // even (suc n) = odd (suc n)
        let mut p = Prelude::new();
        let (nat, bool_ty, zero, suc) = (p.nat, p.bool_ty, p.zero, p.suc);
        let ty = pi(&mut p, vec![("n", Box::new(move |_, _| nat))], bool_ty);
        let clauses = |first: u32, of: u32, arg: CallArg<M>| {
            vec![
                clause(first, vec![c(zero, vec![])], vec![]),
                clause(
                    first + 1,
                    vec![c(suc, vec![v(0)])],
                    vec![call_of(of, first, vec![arg])],
                ),
            ]
        };
        let even = member(0, ty, vec![E], clauses(0, 1, rc(suc, vec![rv(0)])));
        let odd = member(1, ty, vec![E], clauses(2, 0, rv(0)));
        let Err(Ended::Refused(failed)) = tree::compile_block(&mut p.m, &[even, odd]) else {
            panic!("11.9.2, 3")
        };
        assert!(matches!(
            failed.into_parts().0,
            Why::NotStructural { call, .. } if call.id == CallId(0)
        ));
    }
}
