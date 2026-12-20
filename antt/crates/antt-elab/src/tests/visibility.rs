// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! Who can name what (docs/packaging.md §1): `pub`, `use` trees, `pub use`, `mod` lines and the tree,
//! fields, and one name for one thing in a module. In-memory libraries stand in for a project's.

use crate::hash::Map;
use crate::session::{CheckOptions, Checked, MemoryModules, Status, check_with};

/// Check `entry` as the module `name` beside the modules `files`.
fn run_as(files: &[(&str, &str)], name: &str, entry: &str) -> Checked {
    let map: Map<String, String> = (files.iter())
        .map(|(n, s)| (n.to_string(), s.to_string()))
        .collect();
    let (entry, name) = (entry.to_string(), name.to_string());
    antt_terms::with_large_stack(move |stack| {
        check_with(
            &entry,
            &name,
            &mut MemoryModules(map),
            CheckOptions::on(stack),
        )
    })
}

/// What stopped the file, or the first error of its first rejected declaration; empty if it is accepted.
fn refusal(c: &Checked) -> String {
    if let Some(e) = &c.stopped {
        return e.message.finding();
    }
    (c.decls.iter().filter(|d| d.status != Status::Admitted))
        .find_map(|d| d.errors.first())
        .map_or(String::new(), |e| e.message.finding())
}

#[track_caller]
fn accepted(files: &[(&str, &str)], name: &str, entry: &str) {
    let why = refusal(&run_as(files, name, entry));
    assert_eq!(why, "", "in {entry}");
}

#[track_caller]
fn refused(files: &[(&str, &str)], name: &str, entry: &str, with: &str) {
    let why = refusal(&run_as(files, name, entry));
    assert!(
        why.contains(with),
        "expected {with:?} in {why:?}\nfor {entry}"
    );
}

const NAT: &str = "pub data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nhelper : ℕ\nhelper = suc zero\n\npub two : ℕ\ntwo = suc helper\n";

/// A name is private to its module and the modules below it; `pub` opens it; a constructor goes with its type.
#[test]
fn a_name_is_private_unless_marked() {
    let lib = [("L", "pub mod Nat\n"), ("L.Nat", NAT)];
    accepted(
        &lib,
        "M",
        "from L.Nat use ℕ, suc, two\nx : ℕ\nx = suc two\n",
    );
    refused(
        &lib,
        "M",
        "from L.Nat use ℕ, helper\nx : ℕ\nx = helper\n",
        "module `L.Nat` has no `helper` that can be named from here: it is private to `L.Nat` and the modules below it",
    );
    // (qualified, the same)
    accepted(&lib, "M", "use L.Nat\nx : Nat.ℕ\nx = Nat.two\n");
    // (a line that brings items brings no qualifier: the refusal says what to write, and that is read; so is the name, once a line brings it)
    refused(
        &lib,
        "M",
        "from L.Nat use ℕ\nx : ℕ\nx = Nat.two\n",
        "a `use` line of this file names the module `L.Nat`: write `L.Nat.two`",
    );
    accepted(&lib, "M", "from L.Nat use ℕ\nx : ℕ\nx = L.Nat.two\n");
    accepted(
        &lib,
        "M",
        "from L.Nat use ℕ\nuse L.Nat\nx : ℕ\nx = Nat.two\n",
    );
    // (only what the tables bear out: the name under which a line does bring it; the module that has the item; no line that would be
    // refused; nothing of an item that the module lacks or hides)
    refused(
        &lib,
        "M",
        "from L.Nat use ℕ\nuse L.Nat as N\nx : ℕ\nx = Nat.two\n",
        "names the module `L.Nat`, which is brought in as `N`: write `N.two`",
    );
    let taken = refusal(&run_as(
        &lib,
        "M",
        "from L.Nat use ℕ\nNat : ℕ\nNat = L.Nat.two\nx : ℕ\nx = Nat.two\n",
    ));
    assert!(
        !taken.is_empty() && !taken.contains("add `use L.Nat`"),
        "{taken}"
    );
    for entry in [
        // (declared further down; and brought in under a name that a variable hides)
        "from L.Nat use ℕ\nx : ℕ\nx = Nat.two\nNat : ℕ\nNat = L.Nat.two\n",
        "from L.Nat use ℕ\nuse L.Nat as N\nx : ℕ → ℕ\nx N = Nat.two\n",
    ] {
        let why = refusal(&run_as(&lib, "M", entry));
        assert!(
            why.contains("write `L.Nat.two`") && !why.contains("add `use L.Nat`"),
            "{why}"
        );
    }
    let no_word = |entry: &str| {
        let why = refusal(&run_as(&lib, "M", entry));
        assert!(
            !why.is_empty() && !why.contains("names the module"),
            "{why}"
        );
    };
    no_word("from L.Nat use ℕ\nx : ℕ\nx = Nat.helper\n");
    no_word("from L.Nat use ℕ\nx : ℕ\nx = Nat.three\n");
    let two = [
        ("L", "pub mod A\npub mod B\n"),
        ("L.A", "pub mod Nat\n"),
        ("L.B", "pub mod Nat\n"),
        ("L.A.Nat", "pub data P : Type 0 where\n  a : P\n"),
        (
            "L.B.Nat",
            "pub data Q : Type 0 where\n  b : Q\n\npub b2 : Q\nb2 = b\n",
        ),
    ];
    refused(
        &two,
        "M",
        "from L.A.Nat use P\nfrom L.B.Nat use Q\nx : Q\nx = Nat.b2\n",
        "names the module `L.B.Nat`: write `L.B.Nat.b2`",
    );
    refused(
        &lib,
        "M",
        "from Prim.Axiom use Ac\nx : Type 1\nx = Axiom.Lem {0}\n",
        "names the module `Prim.Axiom`: add `use Prim.Axiom`, if `Axiom` names nothing else in this file",
    );
    refused(
        &lib,
        "M",
        "use L.Nat\nx : Nat.ℕ\nx = Nat.helper\n",
        "it is private to `L.Nat`",
    );
    // from below, every name
    let lib = [
        ("L", "pub mod Nat\n"),
        ("L.Nat", &format!("mod Sub\n{NAT}")[..]),
        ("L.Nat.Sub", ""),
    ];
    accepted(
        &lib,
        "L.Nat.Sub",
        "from L.Nat use ℕ, helper\nx : ℕ\nx = helper\n",
    );
    // a sibling is not below
    refused(
        &lib,
        "L.Other",
        "from L.Nat use ℕ, helper\nx : ℕ\nx = helper\n",
        "it is private to `L.Nat`",
    );
}

/// Every step of a path is tested: a `pub` name in a private module is out of reach from outside its parent.
#[test]
fn a_private_module_is_named_from_its_parent_and_below() {
    let lib = [
        ("L", "mod Nat\npub mod Open\n"),
        ("L.Nat", NAT),
        ("L.Open", ""),
    ];
    refused(
        &lib,
        "M",
        "from L.Nat use ℕ\nx : ℕ → ℕ\nx n = n\n",
        "is private to `L` and the modules below it: to be named from `M` it wants `pub mod Nat` in `L`",
    );
    accepted(&lib, "L.Open", "from L.Nat use ℕ\nx : ℕ → ℕ\nx n = n\n");
}

/// The longest beginning of a path that the `mod` lines make a module is the module, and the rest is looked up in its
/// table. What no `mod` line names is no module.
#[test]
fn the_tree_says_which_part_of_a_path_is_the_module() {
    let lib = [
        ("L", "pub mod A\n"),
        ("L.A", "pub mod B\npub data T : Type 0 where\n  t : T\n"),
        ("L.A.B", "pub data U : Type 0 where\n  u : U\n"),
        ("L.A.C", "pub data W : Type 0 where\n  w : W\n"),
    ];
    accepted(
        &lib,
        "M",
        "from L.A use T, t, B.U, B.u\nx : T\nx = t\ny : U\ny = u\n",
    );
    accepted(
        &lib,
        "M",
        "from L use A.T, A.B.U\nx : T → U → T\nx a _ = a\n",
    );
    accepted(&lib, "M", "use L.A.B\nx : B.U\nx = B.u\n");
    refused(
        &lib,
        "M",
        "from L.A.C use W\nx : W → W\nx a = a\n",
        "module `L.A` has no `C` that can be named from here",
    );
    refused(
        &lib,
        "M",
        "from L.Z use W\nx : W → W\nx a = a\n",
        "module `L` has no `Z` that can be named from here",
    );
    refused(
        &lib,
        "M",
        "from L.A use T.Below\n",
        "`T.Below` in module `L.A` is no item that a `use` line can bring in",
    );
}

/// A `use` path may end in a constructor behind the name of its data type. Of the rows that the bare name would bring, it brings the one that
/// is that type's.
#[test]
fn a_use_line_brings_a_constructor_behind_the_name_of_its_data_type() {
    let lib = [
        ("L", "pub mod A\npub mod B\npub mod Mid\n"),
        (
            "L.A",
            "pub data N : Type 0 where\n  z : N\n  s : N → N\n\n\
             pub data M : Type 0 where\n  z : M\n\n\
             infixr 5 ◌∷◌\n\n\
             pub data Li : Type 0 where\n  nil : Li\n  ◌∷◌ : N → Li → Li\n\n\
             pub data W : Type 0 where\n  below : W\n\n\
             data Hid : Type 0 where\n  h : Hid\n\n\
             abbrev pub keep : {A B : Type 0} → A → B → A\nkeep a b = a\n",
        ),
        ("L.B", "pub from L.A use N, keep, N.z\n"),
        ("L.Mid", "pub from L.A use N, Li\n"),
    ];
    // One constructor of the two: where no type is expected, the name is read. (The control: the bare name brings both.)
    let alone = "x : N\nx = keep z z\n";
    accepted(&lib, "P", &format!("from L.A use N, keep, N.z\n{alone}"));
    refused(
        &lib,
        "P",
        &format!("from L.A use N, keep, z\n{alone}"),
        "several data types",
    );
    // It is passed on like any row, and alone.
    accepted(&lib, "P", &format!("from L.B use N, keep, z\n{alone}"));
    // The other ways of writing the path, a new name, a pattern.
    accepted(
        &lib,
        "P",
        "from L.A use N\nfrom L.A.N use z, s\nx : N\nx = s z\n",
    );
    accepted(
        &lib,
        "P",
        "from L.A use N\nfrom L.A.N use z\nx : N\nx = z\n",
    );
    accepted(
        &lib,
        "P",
        "from L.A use N, N.z as o, N.s\nf : N → N\nf o = o\nf (s k) = k\n",
    );
    // It is the table's own row, so an operator has its fixity.
    accepted(
        &lib,
        "P",
        "from L.A use Li, N.z, Li.nil, Li.◌∷◌\nx : Li\nx = z ∷ z ∷ nil\n",
    );
    // No derived definition is an item, so a constructor that is spelled like one is meant here, though not in a term.
    accepted(&lib, "P", "from L.A use W, W.below\nx : W\nx = below\n");
    // What is refused, each for its own reason.
    let no_item = "is no item that a `use` line can bring in";
    for (line, why) in [
        (
            "from L.A use W.Below",
            "`W.Below` in module `L.A` {}: it is a name for a definition that antt derives wherever it is written",
        ),
        (
            "from L.A use N.nope",
            "`N.nope` in module `L.A` {}: data type `N` has no constructor `nope`",
        ),
        (
            "from L.A use M.s",
            "`M.s` in module `L.A` {}: data type `M` has no constructor `s`",
        ),
        // (a module that passes the type on alone has no row for the constructor)
        (
            "from L.Mid use Li.◌∷◌",
            "`Li.◌∷◌` in module `L.Mid` {}: `Li` has a constructor `◌∷◌`, but this module does not pass it on under that name. Bring `Li` in and write `Li.◌∷◌` where it is used",
        ),
        (
            "from L.A use Hid.h",
            "module `L.A` has no `Hid` that can be named from here",
        ),
    ] {
        refused(&lib, "P", &format!("{line}\n"), &why.replace("{}", no_item));
    }
}

/// `pub use` passes a name on, under the name that it has here; a plain `use` passes it to the modules below alone; what
/// is not `pub` cannot be passed on.
#[test]
fn pub_use_passes_a_name_on() {
    let lib = [
        (
            "L",
            "pub mod Nat\nmod Inner\npub from L.Nat use ℕ, two as deux\nfrom L.Nat use suc\npub use L.Nat as N\n",
        ),
        ("L.Nat", NAT),
        ("L.Inner", ""),
    ];
    accepted(&lib, "M", "from L use ℕ, deux\nx : ℕ\nx = deux\n");
    accepted(&lib, "M", "from L.N use ℕ, two\nx : ℕ\nx = two\n");
    accepted(&lib, "M", "use L.N\nx : N.ℕ\nx = N.two\n");
    refused(
        &lib,
        "M",
        "from L use ℕ, suc\nx : ℕ → ℕ\nx = suc\n",
        "it is private to `L`",
    );
    accepted(&lib, "L.Inner", "from L use ℕ, suc\nx : ℕ → ℕ\nx = suc\n");
    let lib = [
        ("L", "pub mod Nat\n"),
        ("L.Nat", &format!("mod Sub\n{NAT}")[..]),
        ("L.Nat.Sub", ""),
    ];
    refused(
        &lib,
        "L.Nat.Sub",
        "pub from L.Nat use helper\n",
        "`helper` is private to `L.Nat` and the modules below it, so `pub use` cannot pass it on",
    );
}

/// `pub use` passes on no module whose `mod` line is not `pub`, and whoever goes through a row that denotes a module sees
/// that module from outside, though the file that wrote the row stands below it.
#[test]
fn a_private_module_is_not_reached_through_a_row() {
    let inner = ("L.Internal", "pub data S : Type 0 where\n  s : S\n");
    let lib = [
        ("L", "mod Internal\npub mod Open\n"),
        inner,
        ("L.Open", "pub use L.Internal as I\n"),
    ];
    refused(
        &lib,
        "M",
        "from L.Open.I use S, s\nx : S\nx = s\n",
        "module `L.Internal` is private to `L` and the modules below it, so `pub use` cannot pass it on",
    );
    let lib = [("L", "mod Internal\npub use L.Internal as I\n"), inner];
    refused(
        &lib,
        "M",
        "from L use I\nx : I.S\nx = I.s\n",
        "so `pub use` cannot pass it on",
    );
    // (a `pub` item of a private module can be passed on: the private module is only where it lives)
    let lib = [("L", "mod Internal\npub from L.Internal use S, s\n"), inner];
    accepted(&lib, "M", "from L use S, s\nx : S\nx = s\n");
    let lib = [
        ("L", "mod Internal\npub mod F\n"),
        inner,
        ("L.F", "use L.Internal\npub mod Sub\n"),
        ("L.F.Sub", "pub use L.F as G\n"),
    ];
    refused(
        &lib,
        "M",
        "from L.F.Sub.G.Internal use S\n",
        "it is private to `L.F`",
    );
}

/// A module has one thing under one name.
#[test]
fn two_rows_of_one_spelling_are_refused() {
    let lib = [
        ("L", "pub mod Nat\npub mod Two\n"),
        ("L.Nat", NAT),
        ("L.Two", "pub data two : Type 0 where\n"),
    ];
    refused(
        &lib,
        "M",
        "from L.Nat use ℕ, two\ntwo : ℕ\ntwo = two\n",
        "`two` is already a name of this module (a `use` line brings it)",
    );
    refused(
        &lib,
        "M",
        "from L.Nat use two\nfrom L.Two use two\n",
        "`two` is already brought in and names something else",
    );
    accepted(
        &lib,
        "M",
        "from L.Nat use two\nfrom L.Two use two as deux\n",
    );
    refused(
        &lib,
        "M",
        "use L.Nat\nNat : Type 1\nNat = Type 0\n",
        "`Nat` is already a name of this module",
    );
    // (a `where` function and a local are no rows)
    accepted(&lib, "M", "from L.Nat use ℕ, two\nx : ℕ → ℕ\nx two = two\n");
    // what the prelude brings unasked can be hidden
    accepted(&lib, "M", "tt : Type 1\ntt = Type 0\n");
    // constructors share a name however they came, and the type chooses; a constructor and a definition do not
    accepted(
        &lib,
        "M",
        "from L.Nat use ℕ, zero, suc\n\nabove : ℕ\nabove = suc zero\n\ndata Fin : ℕ → Type 0 where\n  zero : {n : ℕ} → Fin (suc n)\n  suc : {n : ℕ} → Fin n → Fin (suc n)\n\n\
         one : Fin (suc (suc zero))\none = suc zero\n\nto : {n : ℕ} → Fin n → ℕ\nto zero = zero\nto (suc k) = suc (to k)\n",
    );
    refused(
        &lib,
        "M",
        "from L.Nat use ℕ, two\ndata B : Type 0 where\n  two : B\n",
        "`two` is already a name of this module (a `use` line brings it)",
    );
    refused(
        &lib,
        "M",
        "from L.Nat use ℕ, zero\nzero : ℕ\nzero = ℕ.zero\n",
        "`zero` is already a name of this module (a `use` line brings it)",
    );
    // in other modules the name means those that the module declares; an operator has one fixity
    let list =
        "infixr 5 ◌∷◌\npub data List : Type 0 where\n  [] : List\n  ◌∷◌ : List → List → List\n";
    let all = |marks: &str, fixity: &str| {
        format!(
            "{marks}from L use List, [], ◌∷◌\n\n{fixity}pub data All : List → Type 0 where\n  [] : All []\n  ◌∷◌ : {{x xs : List}} → All x → All xs → All (x ∷ xs)\n"
        )
    };
    let user = "from L use List\nfrom A use All, [], ◌∷◌\n\nx : All (List.[] List.∷ List.[])\nx = [] ∷ []\n";
    accepted(&[("L", list)], "A", &all("", "infixr 5 ◌∷◌\n"));
    // (another fixity is refused at its line alone)
    let other = run_as(&[("L", list)], "A", &all("", "infixl 5 ◌∷◌\n"));
    assert!(
        other
            .decls
            .iter()
            .any(|d| d.name == "All" && d.errors.is_empty())
    );
    refused(
        &[("L", list)],
        "A",
        &all("", "infixl 5 ◌∷◌\n"),
        "brings a constructor `◌∷◌` with `infixr 5`",
    );
    // (so too in a block; where none is brought, the file gives it)
    let bare = list.replace("infixr 5 ◌∷◌\n", "");
    for (block, by) in [
        ("mutual", "  "),
        ("mod _ where", "  "),
        ("mod A {ℓ} where", ""),
    ] {
        let text = |line: &str| {
            format!(
                "from L use List, ◌∷◌\n\n{block}\n{by}{line} 5 ◌∷◌\n{by}data T : Type 0 where\n{by}  ◌∷◌ : T → T → T\n"
            )
        };
        accepted(&[("L", list)], "A", &text("infixr"));
        refused(&[("L", list)], "A", &text("infixl"), "share a fixity");
        accepted(&[("L", &bare)], "A", &text("infixr"));
    }
    refused(
        &lib,
        "M",
        "from L.Nat use ℕ, zero\nuse L.Two as zero\n\ndata B : Type 0 where\n  zero : B\n",
        "(a `use` line brings a module under it)",
    );
    refused(
        &lib,
        "M",
        "pub from L.Nat use ℕ, zero\n\ndata B : Type 0 where\n  zero : B\n",
        "(a `pub` line passes it on)",
    );
    // (the module's own path names what it declares)
    refused(
        &lib,
        "M",
        "from L.Nat use ℕ, zero\n\ndata B : Type 0 where\n  zero : B\n\ny : ℕ\ny = M.zero\n",
        "is not a constructor of `ℕ`",
    );
    // (the brought one serves beside a type that is refused)
    let c = run_as(
        &lib,
        "M",
        "from L.Nat use ℕ, zero\n\ndata B : Type 0 where\n  zero : nope\n\ny : ℕ\ny = zero\n",
    );
    assert!((c.decls.iter()).any(|d| d.name == "y" && d.errors.is_empty()));
    refused(
        &[("L", list)],
        "A",
        &all("pub ", ""),
        "write `[] as …` on that line",
    );
    let own = user.replace("List.[] List.∷ List.[]", "List.◌∷◌ List.[] List.[]");
    accepted(&[("L", list), ("A", &all("", ""))], "M", &own);
    let theirs = "from L use List\nfrom A use []\n\nx : List\nx = []\n";
    for reader in ["M", "A.Below"] {
        refused(
            &[("L", list), ("A", &all("", ""))],
            reader,
            theirs,
            "is not a constructor of `List`",
        );
    }
    accepted(
        &lib,
        "M",
        "from L.Nat use ℕ, zero as z\ndata B : Type 0 where\n  zero : B\n",
    );
    accepted(
        &lib,
        "M",
        "data A : Type 0 where\n  zero : A\ndata B : Type 0 where\n  zero : B\n",
    );
}

/// `mod` lines: a child's name is a row; a child with no text is refused.
#[test]
fn mod_lines() {
    let lib = [("M.Sub", "")];
    accepted(&lib, "M", "mod Sub\n");
    refused(
        &lib,
        "M",
        "mod Sub\nmod Sub\n",
        "`mod Sub` is written twice",
    );
    // (a module's name has no holes, so `a_b` and `a_b` are one name there)
    let under = [("M.a_b", "")];
    accepted(&under, "M", "mod a_b\n");
    refused(
        &under,
        "M",
        "mod a_b\nmod a_b\n",
        "`mod a_b` is written twice",
    );
    // (so too a row that denotes a module, also one whose name is no operator's and is read as one atom)
    let rows = [
        ("L", "pub mod Arch\npub use L.Arch.x86_64\n"),
        ("L.Arch", "pub mod x86_64\n"),
        ("L.Arch.x86_64", "pub data N : Type 0 where\n  z : N\n"),
    ];
    accepted(&rows, "M", "from L.x86_64 use N\n");
    accepted(&rows, "M", "from L.x86_64 use N\n");
    accepted(
        &rows,
        "M",
        "use L.x86_64\nabbrev t : Type 0\nt = x86_64.N\n",
    );
    refused(&lib, "M", "mod Gone\n", "module `M.Gone`: not found");
    // a child that is declared and cannot be had is the module that a path through it is told of
    let gone = [("L", "pub mod Raw\n")];
    refused(
        &gone,
        "M",
        "from L.Raw use m\n",
        "module `L.Raw`: not found",
    );
    refused(
        &lib,
        "M",
        "mod Sub\ndata Sub : Type 0 where\n",
        "`Sub` is already a name of this module (a `mod` line declares a child module of that name)",
    );
}

/// `mod` is read wherever `module` is; a file's own line has the file's name.
#[test]
fn mod_for_module() {
    let pow = "mod Pow {u} (A : Type u) where\n\nmod _ (a : A) where\n  pub it : A\n  it = a\n";
    let lib = [("L", "pub mod Pow\n"), ("L.Pow", pow)];
    accepted(&lib, "M", "from L.Pow ⊥ use it\n\nx : ⊥ → ⊥\nx = it\n");
    accepted(&[], "L", "mod L where\n");
    accepted(&[], "L.data", "mod «data» where\n");
    accepted(&[], "L.a_b", "mod «a_b» where\n");
    refused(&[], "L.Pow", "mod Other where\n", "write `mod Pow … where`");
}

/// A child may be brought under its own name by a `use` line of its parent, above its `mod` line or below.
#[test]
fn the_order_of_a_mod_line_and_a_use_line_of_the_child_decides_nothing() {
    let lib = [
        ("L", "pub mod P\n"),
        ("L.P.S", "pub data T : Type 0 where\n  t : T\n"),
    ];
    for header in ["mod S\nuse L.P.S\n", "use L.P.S\nmod S\n"] {
        accepted(&lib, "L.P", &format!("{header}x : S.T\nx = S.t\n"));
    }
}

/// The same thing brought twice is one row, with the marks of both lines. Syntax is not passed on.
#[test]
fn a_row_brought_twice_has_the_marks_of_both_lines() {
    let lib = [
        (
            "L",
            "pub mod Nat\nfrom L.Nat use two\npub from L.Nat use two\nuse L.Nat\npub use L.Nat\n",
        ),
        ("L.Nat", NAT),
    ];
    accepted(&lib, "M", "from L use two, Nat.ℕ\nx : ℕ\nx = two\n");
    // (so too a module that comes by a row of another module's table, whichever line stands first)
    for lines in [
        "use L.Way.N\npub use L.Way.N\n",
        "pub use L.Way.N\nuse L.Way.N\n",
    ] {
        let by_a_row = [
            ("L", &format!("pub mod Nat\npub mod Way\n{lines}")[..]),
            ("L.Nat", NAT),
            ("L.Way", "pub use L.Nat as N\n"),
        ];
        accepted(&by_a_row, "M", "from L.N use ℕ, two\nx : ℕ\nx = two\n");
    }
    refused(
        &lib,
        "M",
        "pub from L use syntax ⟦◌⟧\n",
        "syntax is not passed on",
    );
    // with no plug-in for it, the module that is named is all that stands round the leaf, on whichever side of the other leaves it is written
    // (the first leaf's refusal is the one that is looked at)
    for (group, why) in [
        (
            "syntax ⟦◌⟧, function",
            "this import brings syntax, which only a plug-in's module exports, and no plug-in is registered for `Rattle` here",
        ),
        (
            "function, syntax ⟦◌⟧",
            "not found (no module `Rattle.hello.copy_in` in this library)",
        ),
    ] {
        refused(
            &lib,
            "M",
            &format!("from Rattle.hello.copy_in use {group}\n"),
            &format!("module `Rattle.hello.copy_in`: {why}"),
        );
    }
    // (the control: with no marked leaf the path's module is not known to be `Rattle.hello.copy_in`)
    let unmarked = refusal(&run_as(
        &lib,
        "M",
        "from Rattle.hello.copy_in use function\n",
    ));
    assert!(
        !unmarked.contains("module `Rattle.hello.copy_in`"),
        "{unmarked}"
    );
}

/// A term goes through a row that denotes a module, and on through that module's rows.
#[test]
fn a_term_goes_through_module_rows() {
    let lib = [("L", "pub mod Nat\npub use L.Nat as N\n"), ("L.Nat", NAT)];
    accepted(&lib, "M", "use L\nx : L.N.ℕ\nx = L.N.two\n");
    refused(
        &lib,
        "M",
        "use L\nx : L.N.ℕ\nx = L.N.helper\n",
        "it is private to `L.Nat`",
    );
}

/// A parent and its child cannot use each other.
#[test]
fn a_cycle_is_refused() {
    let lib = [
        ("L", "pub mod A\npub from L.A use T\n"),
        ("L.A", "from L use T\npub data T : Type 0 where\n"),
    ];
    refused(&lib, "M", "from L use T\n", "import cycle: L → L.A → L");
}

const PAIR: &str = "pub record P : Type 1 where\n  pub fst : Type 0\n  snd : Type 0\n\npub mk : Type 0 → P\nmk A = record { fst = A; snd = A }\n";

/// A field that `..` leaves out is told as that where a refusal shows it, and a proposed clause names no private one.
#[test]
fn a_refusal_under_a_rest_names_no_private_field_to_write() {
    let lib = format!(
        "{NAT}\npub record H : Type 0 where\n  pub a : ℕ\n  secret : ℕ\n\nabbrev pub peek : H → ℕ\npeek h = h.secret\n\npub data F : ℕ → Type 0 where\n  e : (n : ℕ) → F n\n\npub data E : Type 0 where\n\npub record K : Type 0 where\n  pub n : ℕ\n  none : E\n"
    );
    for (clause, told) in [
        (
            "ℕ\nf record { .. } (e zero) = zero",
            "the case `f record { .. } (e (suc _))`",
        ),
        (
            "F h.a\nf record { a = x; .. } w = w",
            "it is a field that `..` leaves out of the pattern at 3:3",
        ),
    ] {
        let text = format!(
            "from L use ℕ, zero, suc, H, peek, F, e\nf : (h : H) → F (peek h) → {clause}\n"
        );
        refused(&[("L", &lib)], "M", &text, told);
    }
    let text = "from L use ℕ, zero, suc, K\nf : K → ℕ\nf record { n = suc m; .. } = m\n";
    let c = run_as(&[("L", &lib)], "M", text);
    let advice = (c.decls.iter().find_map(|d| d.errors.first()?.advice())).expect("advice");
    assert!(
        advice.contains("`f record { n = zero; .. } = …`"),
        "{advice}"
    );
}

/// What the elaborator finds of a private field, as data: the record by its whole name, which no sentence prints, and the fields.
#[test]
fn what_is_found_of_a_private_field_names_the_record_and_the_fields() {
    use crate::matter::{Matter, scope::Finding};
    let lib = [("L", PAIR)];
    let found = |entry: &str| -> Finding {
        let c = run_as(&lib, "M", entry);
        let e = (c.decls.iter().find_map(|d| d.errors.first())).expect("refused");
        match e.message.matter() {
            Some(Matter::Scope(finding)) => (**finding).clone(),
            _ => panic!("{}", e.words()),
        }
    };
    let spelled = |items: &[crate::matter::NamedItem]| -> Vec<String> {
        items
            .iter()
            .map(|item| item.spelled().to_string())
            .collect()
    };
    let Finding::PrivateField {
        field,
        record,
        module,
    } = found("from L use P\nf : P → Type 0\nf p = p.snd\n")
    else {
        panic!("another finding")
    };
    assert_eq!(
        (field.spelled(), record.spelled(), record.whole()),
        ("snd", "P", Some("L.P"))
    );
    assert!(module.is_none());
    let Finding::RecordValueWithPrivateFields { record, private } =
        found("from L use P\nf : Type 0 → P\nf A = record { fst = A; snd = A }\n")
    else {
        panic!("another finding")
    };
    assert_eq!(
        (record.whole(), spelled(&private)),
        (Some("L.P"), vec!["snd".to_string()])
    );
    for clause in [
        "f = λ record { fst = a }. a",
        "f record { fst = a; snd = _ } = a",
    ] {
        let Finding::PatternOfARecordWithPrivateFields { record, private } =
            found(&format!("from L use P\nf : P → Type 0\n{clause}\n"))
        else {
            panic!("another finding")
        };
        assert_eq!(
            (record.whole(), spelled(&private)),
            (Some("L.P"), vec!["snd".to_string()])
        );
    }
}

/// A record's fields are marked one by one. Outside the record's module and those below it a private field cannot be
/// projected, named or opened, and no value of the record can be made.
#[test]
fn a_field_is_private_unless_marked() {
    let lib = [("L", &format!("mod Sub\n{PAIR}")[..]), ("L.Sub", "")];
    accepted(&lib, "M", "from L use P\nf : P → Type 0\nf p = p.fst\n");
    refused(
        &lib,
        "M",
        "from L use P\nf : P → Type 0\nf p = p.snd\n",
        "the field `snd` of record `P` is private",
    );
    refused(
        &lib,
        "M",
        "from L use P\nf : P → Type 0\nf = P.snd\n",
        "the field `snd` of record `P` is private",
    );
    refused(
        &lib,
        "M",
        "from L use P\nmod _ (p : P) where\n  open p use snd\n  f : Type 0\n  f = snd\n",
        "the field `snd` of record `P` is private",
    );
    refused(
        &lib,
        "M",
        "from L use P\nf : Type 0 → P\nf A = record { fst = A; snd = A }\n",
        "no value of record `P` can be made here with `record { … }`: its field(s) `snd` are private",
    );
    // nor is one taken apart by a record's pattern, which names every field: whether it names the private one, blanks it or leaves it out
    for fields in ["fst = a; snd = b", "fst = a; snd = _", "fst = a"] {
        refused(
            &lib,
            "M",
            &format!("from L use P\nf : P → Type 0\nf = λ record {{ {fields} }}. a\n"),
            "names every field, and the field(s) `snd` of record `P` are private",
        );
    }
    // (with `..` it leaves the private one out, and still cannot name it)
    let with_a_rest = |fields: &str| {
        format!("from L use P\nf : P → Type 0\nf = λ record {{ {fields}; .. }}. a\n")
    };
    accepted(&lib, "M", &with_a_rest("fst = a"));
    for fields in ["snd = a", "fst = a; snd = _"] {
        let private = "the field `snd` of record `P` is private";
        refused(&lib, "M", &with_a_rest(fields), private);
    }
    // (and so in a clause)
    let clause =
        |fields: &str| format!("from L use P\nf : P → Type 0\nf record {{ {fields} }} = a\n");
    accepted(&lib, "M", &clause("fst = a; .."));
    for (fields, told) in [
        (
            "fst = a; snd = _",
            "names every field, and the field(s) `snd`",
        ),
        (
            "fst = a; snd = _; ..",
            "the field `snd` of record `P` is private",
        ),
    ] {
        refused(&lib, "M", &clause(fields), told);
    }
    for (term, told) in [
        (
            "λ p. record { fst = ⊥; .. }",
            "stands only in a record's pattern",
        ),
        (
            "λ p. record p { fst = ⊥; .. }",
            "stands only at the end of a record's pattern",
        ),
        (
            "λ record { ..; fst = a }. a",
            "stands only at the end of a record's pattern",
        ),
        (
            "λ (a, ..). a",
            "stands only at the end of a record's pattern",
        ),
        (
            "λ record { fst = a .. }. a",
            "stands only at the end of a record's pattern",
        ),
        ("λ p. record { fst = ⊥; ..p }", "write `record r { x = a }`"),
        ("λ record { nope = a; .. }. a", "has no field `nope`"),
    ] {
        refused(
            &lib,
            "M",
            &format!("from L use P\nf : P → P\nf = {term}\n"),
            told,
        );
    }
    let outside = "from L use P\nf : P → Type 0\nf = λ record { fst = a; snd = b }. a\n";
    let c = run_as(&lib, "M", outside);
    let kind = (c.decls.iter().find_map(|d| d.errors.first())).map(|e| e.kind.name());
    assert_eq!(kind.as_deref(), Some("Scope"));
    // (from a module below the record's it is)
    accepted(
        &lib,
        "L.Sub",
        "from L use P\nf : P → Type 0\nf = λ record { fst = a; snd = b }. b\n",
    );
    // a path may end in a field: the projection function comes under the field's name
    accepted(
        &lib,
        "M",
        "from L use P, P.fst as first\nf : P → Type 0\nf = first\n",
    );
    refused(
        &lib,
        "M",
        "from L use P.snd\n",
        "the field `snd` of record `P` is private",
    );
    // the field is what comes, though the record's module has a row of the field's name that denotes a module
    let a_module_of_that_name = [
        ("K", "pub data T : Type 0 where\n  t : T\n"),
        ("L", &format!("pub use K as fst\n{PAIR}")[..]),
    ];
    accepted(
        &a_module_of_that_name,
        "M",
        "from L use P, P.fst\nf : P → Type 0\nf = fst\n",
    );
    // (and by its own name the row still brings the module)
    accepted(
        &a_module_of_that_name,
        "M",
        "use L.fst\nx : fst.T\nx = fst.t\n",
    );
    // (So a text that named the field and leaned on the module is refused. The two share the name where both are brought, in either order: the bare name is the
    // field's projection, and before a dot the module answers.)
    refused(
        &a_module_of_that_name,
        "M",
        "from L use P.fst\nx : fst.T\nx = fst.t\n",
        "`.T` projects from a record, but this has type `L.P → Type 0`",
    );
    for header in [
        "use K as fst\nfrom L use P, P.fst",
        "from L use P, P.fst\nuse L.fst",
        "use L.fst\nfrom L use P, P.fst",
    ] {
        accepted(
            &a_module_of_that_name,
            "M",
            &format!("{header}\nf : P → Type 0\nf = fst\nx : fst.T\nx = fst.t\n"),
        );
    }
    // from below, by whatever road the record came
    let by_a_road = [
        ("L", &format!("mod Sub\npub mod Re\n{PAIR}")[..]),
        ("L.Sub", ""),
        ("L.Re", "pub from L use P\n"),
    ];
    accepted(
        &by_a_road,
        "L.Sub",
        "from L.Re use P\nf : P → Type 0\nf = P.snd\ng : P → Type 0\ng p = p.snd\n",
    );
    accepted(
        &lib,
        "L.Sub",
        "from L use P\nf : P → Type 0\nf p = p.snd\ng : Type 0 → P\ng A = record { fst = A; snd = A }\n",
    );
}

/// Outside a record's module an honest text over a value that the module shows is admitted.
/// `former` is an `abbrev pub` over a record with a private field, so what antt makes of a type that names `former n` can hold the
/// value written out. Privacy is about the names that a text writes, and these texts write none that is hidden.
#[test]
fn an_honest_text_over_a_value_that_its_module_shows_is_admitted() {
    let lib = [(
        "L",
        "pub data N : Type 0 where\n  z : N\n  s : N → N\n\n\
         pub record Tagged : Type 0 where\n  pub a : N\n  tag : N\n\n\
         abbrev pub former : N → Tagged\nformer n = record { a = n; tag = z }\n",
    )];
    let held = "from L use N, z, Tagged, former\ndata H : Tagged → Type 0 where\n  h : (y : Tagged) → H y\n";
    for text in [
        // a match on a family that `former n` indexes
        "from L use N, Tagged, former\ndata I : Tagged → Type 0 where\n  i : (n : N) → I (former n)\n\
         f : (n : N) → I (former n) → N\nf n (i m) = m\n"
            .to_string(),
        // `rw` in the goal and at a hypothesis, and `simp`, each with a path between two numbers
        format!(
            "{held}t : (n m : N) → Path N n m → H (former n) → H (former m)\nt n m e x = rw (← e) x\n"
        ),
        format!(
            "{held}t : (n m : N) → Path N n m → H (former n) → H (former m)\nt n m e x = rw e at x\n"
        ),
        format!(
            "{held}t : (n : N) → Path N n z → H (former z) → H (former n)\nt n e x = simp e x\n"
        ),
    ] {
        // (every declaration admitted: this file's `refusal` sees no blank that stays open)
        let c = run_as(&lib, "M", &text);
        assert!(c.accepted(), "{:?} in {text}", refusal(&c));
    }
}

/// Where the words stand.
#[test]
fn where_the_words_stand() {
    let none: [(&str, &str); 0] = [];
    let lib = [("L", "pub data T : Type 0 where\n  t : T\n")];
    refused(
        &lib,
        "M",
        "x : Type 1\nx = Type 0\nfrom L use T\n",
        "a `from` line stands at the top of its file",
    );
    refused(
        &lib,
        "M",
        "x : Type 1\nx = Type 0\nuse L.T\n",
        "a `use` line stands at the top of its file",
    );
    refused(
        &lib,
        "M",
        "mod _ (A : Type 0) where\n  use L.T\n",
        "a `use` line stands at the top of its file",
    );
    refused(
        &lib,
        "M",
        "x : Type 1\nx = Type 0\nmod Sub\n",
        "a `mod` line stands at the top of its file",
    );
    for loose in ["use L. {T}\n", "use L .{T}\n", "use L.\n  {T}\n"] {
        refused(
            &lib,
            "M",
            loose,
            "a group follows its path with no space round the dot",
        );
    }
    // (in a module that another needs, too: the header read by itself and the parsed text agree that it is refused)
    let loose = [
        ("L", "pub mod A\npub mod B\n"),
        ("L.B", "pub data T : Type 0 where\n"),
        ("L.A", "use L.B. {T}\n"),
    ];
    refused(
        &loose,
        "M",
        "use L.A\n",
        "a group follows its path with no space round the dot",
    );
    refused(&lib, "M", "from L use in\n", "«in»");
    refused(&none, "M", "mod data\n", "«data»");
    // (and after a mark, which nearly every declaration of a library begins with)
    refused(&none, "M", "pub let : Type 1\nlet = Type 0\n", "«let»");
    // (`unfold` is kept for a form that is to come, so that the texts are rewritten once)
    refused(
        &none,
        "M",
        "unfold : Type 1\nunfold = Type 0\n",
        "it opens the form `unfold f in e`",
    );
    accepted(&none, "M", "«unfold» : Type 1\n«unfold» = Type 0\n");
    refused(
        &none,
        "M",
        "unfoldable abbrev pub use : Type 1\nuse = Type 0\n",
        "«use»",
    );
    // (so too where the line is a parent's, whose header is read by itself)
    let parent = [("L", "pub mod com\n"), ("L.V", "")];
    refused(&parent, "M", "use L.V\n", "«com»");
    refused(
        &none,
        "M",
        "pub pub x : Type 1\nx = Type 0\n",
        "`pub` is written once",
    );
    refused(
        &none,
        "M",
        "pub unfoldable x : Type 1\nx = Type 0\n",
        "the marks are written in the order `pattern unfoldable abbrev pub`",
    );
    accepted(&none, "M", "unfoldable pub x : Type 1\nx = Type 0\n");
    refused(
        &none,
        "M",
        "unfoldable pub data T : Type 0 where\n",
        "only a definition has a body",
    );
    refused(
        &none,
        "M",
        "pub mutual\n  x : Type 1\n  x = Type 0\n",
        "block takes no `pub`",
    );
    refused(
        &none,
        "M",
        "pub mod _ (A : Type 0) where\n  x : Type 1\n  x = Type 0\n",
        "block takes no `pub`",
    );
    refused(
        &none,
        "M",
        "x : Type 1\npub x = Type 0\n",
        "`pub` goes on a signature (`pub x : …`, once, above the clauses), not on a clause",
    );
    refused(
        &none,
        "M",
        "use : Type 1\nuse = Type 0\n",
        "`use` is a reserved word",
    );
    accepted(&none, "M", "«use» : Type 1\n«use» = Type 0\n");
}

/// The formatter on header lines: one space between words; a list stands on one line if it fits, and goes on below if not, with no
/// trailing comma: names are filled, and each path has a line; the lines of the header stay together. What it gives is a fixed point
/// and brings the same names.
#[test]
fn the_formatter_on_header_lines() {
    let stack = antt_terms::StackBudget::UNLIMITED;
    for (src, want) in [
        ("use   A.B\n", "use A.B\n"),
        (
            "mod  E  (x : T)  where\nuse F\n",
            "mod E (x : T) where\nuse F\n",
        ),
        ("use A.B   as  C\n", "use A.B as C\n"),
        ("from A use   x ,y  as z \n", "from A use x, y as z\n"),
        (
            "from A use x, B.y,B.z, w\n",
            "from A use w, x\nfrom A.B use y, z\n",
        ),
        ("from A use x,\n  y\n", "from A use x, y\n"),
        (
            "from A use\n  x,\n  B.y, B.z,\n",
            "from A use x\nfrom A.B use y, z\n",
        ),
        (
            "from A use x, B.a_name_of_thirty_characters_00, B.a_name_of_thirty_characters_01, B.a_name_of_thirty_characters_02 as y, B.z\n",
            "from A use x\nfrom A.B use\n    a_name_of_thirty_characters_00, a_name_of_thirty_characters_01,\n    a_name_of_thirty_characters_02 as y, z\n",
        ),
        ("from A use -x, y!\n", "from A use -x, y!\n"),
        (
            "from A use x, -- one\n  y\n",
            "from A use\n    x,  -- one\n    y\n",
        ),
        (
            "unfoldable   pub  from A use x\npub   mod B\nmod  C\n",
            "unfoldable pub from A use x\npub mod B\nmod C\n",
        ),
        (
            "use A\n\n\nuse B\nx : Type 1\nx = Type 0\n",
            "use A\nuse B\n\nx : Type 1\nx = Type 0\n",
        ),
        (
            "unfoldable  abbrev   pub x : Type 1\nx = Type 0\n",
            "unfoldable abbrev pub x : Type 1\nx = Type 0\n",
        ),
        (
            "pub record R : Type 1 where\n  pub   f : Type 0\n  g : Type 0\n",
            "pub record R : Type 1 where\n  pub f : Type 0\n  g : Type 0\n",
        ),
    ] {
        let out =
            crate::fmt::format(src, stack).unwrap_or_else(|e| panic!("{src:?}: {}", e.render(src)));
        assert_eq!(out, want, "{src:?}");
        assert_eq!(
            crate::fmt::format(&out, stack).as_deref(),
            Ok(want),
            "a fixed point: {src:?}"
        );
        let tree = |text: &str| {
            let (toks, cst) = crate::parse_file(text, stack).expect("parses");
            super::sexp::file_so(text, &toks, &cst, true)
        };
        assert_eq!(tree(src), tree(&out), "{src:?}");
    }
}

/// The tree of a `use` line that a host's own text holds ([`crate::plugin::use_tree_at`]) is laid out as a file's is behind its `use`, if that is flat and sorted.
#[test]
fn a_hosts_use_tree_is_laid_out() {
    let stack = antt_terms::StackBudget::UNLIMITED;
    for tree in [
        "M.N   as  Y",
        "M.{ a ,b  as c }",
        "M.{a,\n b}",
        "package.lib.M.{ x }",
        "package.lib.M",
        "M.*",
        "M.{ -- why\n a, b }",
        "{- c -} package.lib.M",
        "{- c -} M.{a}",
        "M.{a {- } ; ) -}, b}",
    ] {
        let src = format!("ghost use {tree};");
        let at = crate::span::Span::new(10, 10 + tree.len());
        let place = crate::fmt::Place {
            column: 4,
            indent: 0,
        };
        let out = crate::fmt::format_use_tree(&src, at, place, crate::fmt::WIDTH, stack)
            .map_err(|e| e.message.to_string())
            .expect(tree);
        let file = crate::fmt::format(&format!("use {tree}\n"), stack).expect(tree);
        assert_eq!(format!("use {out}\n"), file, "{tree:?}");
        // laid out again it does not change
        let again = format!("ghost use {out};");
        let at = crate::span::Span::new(10, 10 + out.len());
        let twice = crate::fmt::format_use_tree(&again, at, place, crate::fmt::WIDTH, stack)
            .map_err(|e| e.message.to_string());
        assert_eq!(twice.as_deref(), Ok(&*out), "{tree:?}");
    }
    // (a file's formatter wants the plug-in of a line that brings syntax; a tree by itself is laid out with none)
    let src = "ghost use M.{syntax ⟦◌⟧,  f , syntax  quote {◌}  as ask {◌}};";
    let place = crate::fmt::Place {
        column: 10,
        indent: 0,
    };
    let out = crate::fmt::format_use_tree(
        src,
        crate::span::Span::new(10, src.len() - 1),
        place,
        crate::fmt::WIDTH,
        stack,
    );
    assert_eq!(
        out.map_err(|e| e.message.to_string()).as_deref(),
        Ok("M.{syntax ⟦◌⟧, f, syntax quote {◌} as ask {◌}}")
    );
    // a refusal names a line of the text, and not one counted from the tree
    let src = "one\ntwo\nghost use M.{a b};";
    let refused = crate::fmt::format_use_tree(
        src,
        crate::span::Span::new(18, src.len() - 1),
        place,
        crate::fmt::WIDTH,
        stack,
    )
    .expect_err("refused");
    let words = refused.message.to_string();
    assert!(words.contains("3:13"), "{words}");
    // further in, a group that is opened stands on the place's indentation
    let src = "  ghost use M.{a, -- c\n b};";
    let place = crate::fmt::Place {
        column: 12,
        indent: 2,
    };
    let out = crate::fmt::format_use_tree(
        src,
        crate::span::Span::new(12, src.len() - 1),
        place,
        crate::fmt::WIDTH,
        stack,
    );
    assert_eq!(
        out.map_err(|e| e.message.to_string()).as_deref(),
        Ok("M.{\n    a,  -- c\n    b,\n  }")
    );
}

const DOUBLE: &str = "pub data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev pub Eq : ℕ → ℕ → Type 0\nEq a b = (i : 𝕀) → ℕ [ i = 0 ↦ a | i = 1 ↦ b ]\n\nunfoldable pub open-two : ℕ\nopen-two = suc (suc zero)\n\npub shut-two : ℕ\nshut-two = suc (suc zero)\n";

/// Who may unfold what: a definition is abstract; its own module and the modules below it may name it
/// on an `unfolding` line; elsewhere it must be marked `unfoldable`, and every line that passes it on must say so.
#[test]
fn unfoldable_is_a_right_beside_visibility() {
    let lib = [
        ("L", &format!("mod Sub\npub mod Face\n{DOUBLE}")[..]),
        ("L.Sub", ""),
        (
            "L.Face",
            "unfoldable pub from L use open-two as passed\npub from L use open-two as kept\n",
        ),
    ];
    let proof = |brings: &str, name: &str, line: &str| {
        format!(
            "from L use ℕ, zero, suc, Eq\n{brings}\np : Eq {name} (suc (suc zero))\n{line}p = λ _. suc (suc zero)\n"
        )
    };
    // nothing unfolds by itself
    assert_ne!(
        refusal(&run_as(
            &lib,
            "M",
            &proof("from L use open-two", "open-two", "")
        )),
        ""
    );
    accepted(
        &lib,
        "M",
        &proof("from L use open-two", "open-two", "unfolding open-two\n"),
    );
    accepted(
        &lib,
        "M",
        &proof("use L", "L.open-two", "unfolding L.open-two\n"),
    );
    refused(
        &lib,
        "M",
        &proof("from L use shut-two", "shut-two", "unfolding shut-two\n"),
        "`shut-two` cannot be unfolded here: take it out of this `unfolding` and use a lemma about it; or, if you can change where it is declared, mark it `unfoldable` there",
    );
    refused(
        &lib,
        "M",
        &proof("from L use shut-two", "shut-two", "unfolding shut-two\n"),
        "An `abbrev` that has its own `unfolding` line unfolds wherever all that its line names does",
    );
    // (all such names of a line are told at once)
    refused(
        &lib,
        "M",
        &proof(
            "from L use shut-two\nfrom L.Face use kept",
            "shut-two",
            "unfolding shut-two kept\n",
        ),
        "`shut-two`, `kept` cannot be unfolded here: take them out of this `unfolding` and use a lemma about them; or, if you can change where they are declared, mark them `unfoldable` there",
    );
    // from below, every definition
    accepted(
        &lib,
        "L.Sub",
        &proof("from L use shut-two", "shut-two", "unfolding shut-two\n"),
    );
    // the right goes along a chain of lines only where each says so
    accepted(
        &lib,
        "M",
        &proof("from L.Face use passed", "passed", "unfolding passed\n"),
    );
    refused(
        &lib,
        "M",
        &proof("from L.Face use kept", "kept", "unfolding kept\n"),
        "`kept` cannot be unfolded here",
    );
    // from below, by whatever road the name came: a line that passes it on without the word takes nothing from them
    let deep = [
        ("L", &format!("pub mod Sub\n{DOUBLE}")[..]),
        ("L.Sub", "pub from L use shut-two\npub mod Deep\n"),
        ("L.Sub.Deep", ""),
    ];
    accepted(
        &deep,
        "L.Sub.Deep",
        &proof(
            "from L.Sub use shut-two",
            "shut-two",
            "unfolding shut-two\n",
        ),
    );
    refused(
        &deep,
        "M",
        &proof(
            "from L.Sub use shut-two",
            "shut-two",
            "unfolding shut-two\n",
        ),
        "`shut-two` cannot be unfolded here",
    );
    // and cannot be passed on by who does not have it
    let lib = [
        ("L", &format!("pub mod Face\n{DOUBLE}")[..]),
        ("L.Face", ""),
    ];
    refused(
        &lib,
        "M",
        "unfoldable pub from L use shut-two\n",
        "`shut-two` cannot be unfolded from here, so `unfoldable` has nothing to pass on",
    );
    // nor by a module below, which has it for where it stands: else whoever names that module would have it too. So also without
    // `pub`: beside a plain `pub use` of the same name the two lines would make one row, with the marks of both
    for lines in [
        "unfoldable pub from L use shut-two\n",
        "unfoldable from L use shut-two\n",
        "pub from L use shut-two\nunfoldable from L use shut-two\n",
        "unfoldable from L use shut-two\npub from L use shut-two\n",
    ] {
        refused(
            &lib,
            "L.Face",
            lines,
            "`shut-two`: remove `unfoldable` from this line, or mark it `unfoldable` in module `L` (`L` does not mark it, so only `L` and the modules below it may unfold it; this module may do so without the word, and cannot pass that right on)",
        );
    }
    // what is marked where it is declared, or unfolds everywhere, a module below passes on like any other, with `pub` or without
    for lines in [
        "unfoldable pub from L use open-two\n",
        "unfoldable from L use open-two\n",
        "unfoldable pub from L use Eq\n",
    ] {
        accepted(&lib, "L.Face", lines);
    }
    // and so does a module below that one, from it
    let hops = [
        ("L", &format!("pub mod Face\n{DOUBLE}")[..]),
        (
            "L.Face",
            "pub mod Deep\nunfoldable pub from L use open-two\n",
        ),
        ("L.Face.Deep", ""),
    ];
    accepted(
        &hops,
        "L.Face.Deep",
        "unfoldable pub from L.Face use open-two\n",
    );
    // what is no definition has no body, from below as from outside
    // (a member is told by its own name; so is a record's field)
    let with_a_record = [
        (
            "L",
            &format!("pub mod Face\n{DOUBLE}\npub record R : Type 0 where\n  pub f : ℕ\n")[..],
        ),
        ("L.Face", ""),
    ];
    for name in ["R", "R.f"] {
        refused(
            &with_a_record,
            "L.Face",
            &format!("unfoldable pub from L use {name}\n"),
            "is not a definition: only a definition has a body to unfold",
        );
    }
    for (from, written, name) in [
        ("L.Face", "ℕ", "ℕ"),
        ("L.Face", "zero", "zero"),
        ("M", "ℕ", "ℕ"),
        ("L.Face", "ℕ.suc", "suc"),
    ] {
        refused(
            &lib,
            from,
            &format!("unfoldable pub from L use {written}\n"),
            &format!("`{name}` is not a definition: only a definition has a body to unfold"),
        );
    }
}

/// A refusal advises an `unfolding` line only for what the module may unfold. Of anything else it says to use a lemma.
#[test]
fn a_refusal_advises_no_unfolding_line_that_would_be_refused() {
    let lib = [("L", &format!("mod Sub\n{DOUBLE}")[..]), ("L.Sub", "")];
    let said = |module: &str, name: &str| {
        let text = format!(
            "from L use ℕ, zero, suc, {name}\ndata P : ℕ → Type 0 where\n  mk : (n : ℕ) → P n\n\nq : P (suc (suc zero))\nq = mk (suc (suc zero))\n\np : P {name}\np = q\n"
        );
        let c = run_as(&lib, module, &text);
        let e = (c.decls.iter().find_map(|d| d.errors.first())).expect("refused");
        e.words().into_owned()
    };
    const LINE: &str = "name it on an `unfolding` line";
    let may = said("M", "open-two");
    assert!(
        may.contains("`open-two` does not unfold here: ") && may.contains(LINE),
        "{may}"
    );
    let below = said("L.Sub", "shut-two");
    assert!(
        below.contains("`shut-two` does not unfold here: ") && below.contains(LINE),
        "{below}"
    );
    let may_not = said("M", "shut-two");
    assert!(
        may_not.contains("`shut-two` (of `L`) does not unfold here: if that is in the way, use a lemma about it, or unfold `K`, if the library has a list `pub unfolding K = …` for it (this module may not unfold it by name: not marked `unfoldable`)")
            && !may_not.contains(LINE),
        "{may_not}"
    );
    // so too where a type is stuck on such a definition
    let lib = [("L", "pub Ty : Type 1\nTy = Type 0 → Type 0\n")];
    let c = run_as(&lib, "M", "from L use Ty\nf : Ty\nf = λ x. x\n");
    let e = (c.decls.iter().find_map(|d| d.errors.first())).expect("refused");
    let stuck = e.words();
    assert!(
        stuck.contains("would have to unfold `L.Ty`, which does not unfold here: use a lemma about it, or unfold `K`, if the library has a list `pub unfolding K = …` for it (this module may not unfold it by name: not marked `unfoldable`)")
            && !stuck.contains(LINE),
        "{stuck}"
    );
}

/// Unfolding goes through `unfoldable` (spec §4.14). `through` is `unfoldable pub`, and
/// its own `unfolding` line names `shut-two`, which is not `unfoldable`. An outsider who unfolds `through` computes with the
/// body of `shut-two` too, though it may not name `shut-two` on a line. Where `through` has no such line the outsider
/// gets as far as `shut-two` and no further.
#[test]
fn an_outsider_unfolds_through_an_unfoldable_definition() {
    let lib =
        |line: &str| format!("{DOUBLE}\nunfoldable pub through : ℕ\n{line}through = shut-two\n");
    let outsider = |line: &str| {
        format!(
            "from L use ℕ, zero, suc, Eq, shut-two, through\np : Eq through (suc (suc zero))\n{line}p = λ _. suc (suc zero)\n"
        )
    };
    let with_the_line = [("L", &lib("unfolding shut-two\n")[..])];
    accepted(&with_the_line, "M", &outsider("unfolding through\n"));
    // (nothing unfolds by itself, and the outsider's own right to `shut-two` is as it was)
    assert_ne!(refusal(&run_as(&with_the_line, "M", &outsider(""))), "");
    refused(
        &with_the_line,
        "M",
        &outsider("unfolding through shut-two\n"),
        "`shut-two` cannot be unfolded here: take it out of this `unfolding` and use a lemma about it; or, if you can change where it is declared, mark it `unfoldable` there",
    );
    let without_it = [("L", &lib("")[..])];
    assert_ne!(
        refusal(&run_as(&without_it, "M", &outsider("unfolding through\n"))),
        ""
    );
}

/// On an `unfolding` line a name means a definition: a variable of an enclosing `mod _` block hides none there.
#[test]
fn a_variable_hides_no_definition_on_an_unfolding_line() {
    let none: [(&str, &str); 0] = [];
    let text = |line: &str| {
        format!(
            "{DOUBLE}\nA : ℕ\nA = suc (suc zero)\n\nsame : Eq A (suc (suc zero))\nunfolding A\nsame = λ _. suc (suc zero)\n\nmod _ (A : ℕ) where\n  p : Eq shut-two (suc (suc zero))\n  {line}\n  p = λ _. suc (suc zero)\n"
        )
    };
    accepted(&none, "M", &text("unfolding shut-two A"));
    // (a name that is a variable and no definition is still told so)
    refused(
        &none,
        "M",
        &text("unfolding shut-two A")
            .replace("mod _ (A : ℕ)", "mod _ (A B : ℕ)")
            .replace("shut-two A", "shut-two B"),
        "`B` is a local variable here, not a definition",
    );
}

/// An `abbrev` with no line, named on a line, is idle there and no error, whosever it is: to make a definition more
/// transparent breaks no line that names it. A note says that the name can go.
#[test]
fn an_abbreviation_named_on_a_line_is_idle() {
    let lib = [(
        "L",
        "pub data ℕ : Type 0 where\n  zero : ℕ\n\nabbrev pub ab : ℕ\nab = zero\n",
    )];
    let c = run_as(&lib, "M", "from L use ℕ, ab\np : ℕ\nunfolding ab\np = ab\n");
    assert_eq!(refusal(&c), "");
    let p = c.decls.iter().find(|d| d.name == "p").expect("a report");
    let notes: Vec<&str> = p.notes.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(
        notes,
        [
            "`ab` is an `abbrev` with no `unfolding` line of its own, so it unfolds everywhere already: on this `unfolding` line the name does nothing and can go"
        ]
    );
}

/// Where `unfoldable` has nothing to allow.
#[test]
fn unfoldable_on_what_unfolds_everywhere_is_refused() {
    let none: [(&str, &str); 0] = [];
    refused(
        &none,
        "M",
        "unfoldable abbrev pub x : Type 1\nx = Type 0\n",
        "`x` is an `abbrev` with no `unfolding` line, so it unfolds everywhere already",
    );
    accepted(
        &none,
        "M",
        "y : Type 1\ny = Type 0\n\nunfoldable abbrev pub x : Type 1\nunfolding y\nx = y\n",
    );
    // (such a one named on a line is idle: `an_abbreviation_named_on_a_line_is_idle`)
    accepted(
        &none,
        "M",
        "abbrev y : Type 1\ny = Type 0\n\nx : Type 1\nunfolding y\nx = y\n",
    );
}

/// A plug-in's modules are found by the children that it states ([`crate::plugin::Plugin::children`]), and it is asked for a
/// module only where they lead. Where a path leaves the tree at a node that has children and no text, the plug-in is asked
/// for the node, and then for the name that is not among the children, and its own words are what the user is shown.
#[test]
fn a_plugin_gives_the_reason_in_its_own_words_where_a_path_leaves_its_tree() {
    use crate::plugin::{Bracket, Plugin, PluginModule, Plugins, Refusal, Scope, WithPlugins};
    #[derive(Default)]
    struct Knowing(crate::tests::cells::RefCell<Vec<String>>);
    impl Plugin for Knowing {
        fn root(&self) -> &str {
            "Host"
        }
        fn describe(&self) -> String {
            "a plug-in that knows its modules".into()
        }
        fn children(&self, name: &str) -> Option<Vec<crate::session::Child>> {
            Some(crate::session::Child::among(["Host.k.f"], name))
        }
        fn module(&self, name: &str) -> Result<PluginModule, String> {
            self.0.borrow_mut().push(name.to_string());
            match name {
                "Host.k.f" => Ok(PluginModule {
                    built: None,
                    syntax: Vec::new(),
                    identity: String::new(),
                    keeps_its_imports: false,
                }),
                _ => Err(format!(
                    "the crates of this check have no function `{name}`"
                )),
            }
        }
        fn build(
            &self,
            _: &Bracket<'_>,
            _: &mut Scope<'_, '_, '_>,
        ) -> Result<crate::build::Node, Refusal> {
            unreachable!("it exports no syntax")
        }
        fn format(
            &self,
            _: &Bracket<'_>,
            _: &mut crate::fmt::FmtScope<'_>,
        ) -> Result<String, Refusal> {
            unreachable!("it exports no syntax")
        }
    }
    let run = |entry: &'static str| {
        antt_terms::with_large_stack(move |stack| {
            let knowing = std::sync::Arc::new(Knowing::default());
            let plugins = Plugins::new(vec![knowing.clone()]).expect("one plug-in");
            // (the one module, which the plug-in does not build)
            let text = (
                "Host.k.f".to_string(),
                "pub data T : Type 0 where\n  t : T\n".to_string(),
            );
            let mut resolve =
                WithPlugins::new(Box::new(MemoryModules(Map::from_iter([text]))), plugins)
                    .expect("each root is a library");
            let opts = CheckOptions::on(stack);
            let why = refusal(&check_with(entry, "M", &mut resolve, opts));
            (why, knowing.0.take())
        })
    };
    assert_eq!(
        run("from Host.k.f use T, t\nx : T\nx = t\n"),
        (String::new(), vec!["Host.k.f".to_string()])
    );
    assert_eq!(
        run("from Host.k.last.Brackets use syntax ⟦◌⟧\n"),
        (
            "module `Host.k.last`: the crates of this check have no function `Host.k.last`; nor is `last` a name of module `Host.k`, which has no text: the crates of this check have no function `Host.k`"
                .to_string(),
            vec!["Host.k".to_string(), "Host.k.last".to_string()]
        )
    );
    assert_eq!(
        run("from Host.k.g use x\n"),
        (
            "module `Host.k.g`: the crates of this check have no function `Host.k.g`; nor is `g` a name of module `Host.k`, which has no text: the crates of this check have no function `Host.k`".to_string(),
            vec!["Host.k".to_string(), "Host.k.g".to_string()]
        )
    );
    for entry in ["use Host.k.last as last\n", "use Host.k.last\n"] {
        assert_eq!(
            run(entry),
            (
                "module `Host.k.last`: the crates of this check have no function `Host.k.last`; nor is `last` a name of module `Host.k`, which has no text: the crates of this check have no function `Host.k`"
                    .to_string(),
                vec!["Host.k".to_string(), "Host.k.last".to_string()]
            )
        );
    }
    assert_eq!(
        run("use Host.k.f as f\nx : f.T\nx = f.t\n"),
        (String::new(), vec!["Host.k.f".to_string()])
    );
}

/// One name, one meaning goes by the local spelling alone: a leaf brought under an alias stands beside a child module that
/// has the leaf's own name, and the path in front of the list makes no name.
#[test]
fn an_alias_on_a_leaf_makes_room_for_a_child_of_its_name() {
    let lib = [
        ("P", "pub mod Routine\n"),
        (
            "P.Routine",
            "pub data Routine : Type 0 where\n  r : Routine\n",
        ),
        ("C.Routine", ""),
    ];
    accepted(
        &lib,
        "C",
        "from P.Routine use Routine as R, r\npub mod Routine\nx : R\nx = r\n",
    );
    refused(
        &lib,
        "C",
        "from P.Routine use Routine\npub mod Routine\n",
        "`Routine` is already a name of this module",
    );
    refused(
        &lib,
        "C",
        "use P.Routine\npub mod Routine\n",
        "`Routine` is already a name of this module",
    );
    accepted(
        &lib,
        "C",
        "use P.Routine as PR\npub mod Routine\nx : PR.Routine\nx = PR.r\n",
    );
}

/// The text that is checked names its own children as any other module of its library does. Where they are given, its `mod` lines
/// decide nothing.
#[test]
fn the_text_that_is_checked_names_its_own_child_where_children_are_given() {
    // in memory, a module that has no text there is given what lies under its name
    let child = ("L.P.Q", "pub data T : Type 0 where\n  t : T\n");
    let uses = "from L.P.Q use T, t\nx : T\nx = t\n";
    let given = [("L", "pub mod P\n"), child];
    accepted(&given, "L.P", uses);
    // (the text in hand is its text: what is no child of it is looked up in its table)
    refused(
        &given,
        "L.P",
        "from L.P.R use T\n",
        "import cycle: L.P → L.P",
    );
    // where children go by `mod` lines, those of the text in hand count, whatever an older text of the module says
    let without = [("L", "pub mod P\n"), ("L.P", ""), child];
    accepted(&without, "L.P", &format!("mod Q\n{uses}"));
    let with = [("L", "pub mod P\n"), ("L.P", "mod Q\n"), child];
    refused(&with, "L.P", uses, "import cycle: L.P → L.P");
}

/// A module that a host asks for by name ([`crate::session::check_modules`]) is held to the `mod` lines as a file is: one that no
/// chain of them leads to is no module, and is not checked. A private one is a module like any other.
#[test]
fn a_module_asked_for_by_name_is_held_to_the_mod_lines() {
    let asked = |files: &[(&str, &str)], root: &str| {
        let map: Map<String, String> = (files.iter())
            .map(|(n, s)| (n.to_string(), s.to_string()))
            .collect();
        let root = root.to_string();
        antt_terms::with_large_stack(move |stack| {
            let roots = [root.clone()];
            let opts = CheckOptions::on(stack);
            let c = crate::session::check_modules(&roots, &mut MemoryModules(map), opts)
                .expect("the session opens");
            let m = c.module(&root).expect("every root is accounted for");
            let said = (m.stopped.as_ref()).map_or(String::new(), |e| e.message.finding());
            (m.accepted(), m.decls.len(), said)
        })
    };
    let one = "pub data T : Type 0 where\n  t : T\n";
    let lib = [
        ("L", "pub mod A\nmod B\n"),
        ("L.A", "mod Deep\n"),
        ("L.A.Deep", one),
        ("L.A.Loose", one),
        ("L.B", one),
        ("L.C", one),
    ];
    assert_eq!(asked(&lib, "L.B"), (true, 1, String::new()));
    assert_eq!(asked(&lib, "L.A.Deep"), (true, 1, String::new()));
    assert_eq!(
        asked(&lib, "L.C"),
        (
            false,
            0,
            "module `L.C` could not be loaded: no `mod` line names this file, so it is no module: add `mod C` (or `pub mod C`) to the header of module `L`".to_string()
        )
    );
    assert_eq!(
        asked(&lib, "L.A.Loose"),
        (
            false,
            0,
            "module `L.A.Loose` could not be loaded: no `mod` line names this file, so it is no module: add `mod Loose` (or `pub mod Loose`) to the header of module `L.A`".to_string()
        )
    );
    // (where no line names a module above the root, the words name that module)
    let nested = [("L", ""), ("L.X", "mod Y\n"), ("L.X.Y", one)];
    assert_eq!(
        asked(&nested, "L.X.Y"),
        (
            false,
            0,
            "module `L.X.Y` could not be loaded: no chain of `mod` lines leads to this file, so it is no module: none names module `L.X`, which lies above it: add `mod X` (or `pub mod X`) to the header of module `L`".to_string()
        )
    );
    // a name that has no text is told so, and not sent to write a `mod` line for it
    assert_eq!(
        asked(&lib, "L.Z"),
        (
            false,
            0,
            "module `L.Z` could not be loaded: not found (no module `L.Z` in this library)"
                .to_string()
        )
    );
    // where children are given there is no line to ask for: what is there is a module, and what is not is told so
    let given = [("G.A", one)];
    assert_eq!(asked(&given, "G.A"), (true, 1, String::new()));
    assert_eq!(
        asked(&given, "G.B"),
        (
            false,
            0,
            "module `G.B` could not be loaded: not found (no module `G.B` in this library)"
                .to_string()
        )
    );
}

/// The report of a root that is refused has no path, so its words give the file, and the file whose header wants the line.
#[test]
fn a_refused_root_is_told_which_files_are_meant() {
    let dir = std::env::temp_dir().join(format!("antt-refused-root-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src/X")).expect("a folder is made");
    for (file, text) in [("Lib", ""), ("A", ""), ("X", "mod Y\n"), ("X/Y", "")] {
        std::fs::write(dir.join(format!("src/{file}.antt")), text).expect("a file is written");
    }
    let project = crate::project::Project {
        file: dir.join(crate::project::PROJECT_FILE),
        libraries: vec![crate::project::Library {
            name: "l".into(),
            source: crate::project::Source::Folder {
                src: dir.join("src"),
            },
            deps: Vec::new(),
        }],
        native_extensions: Vec::new(),
        axioms: Vec::new(),
        mounts: Vec::new(),
        unread: Vec::new(),
    };
    let said = |root: &'static str| {
        let project = project.clone();
        antt_terms::with_large_stack(move |stack| {
            let mut resolve = crate::session::ProjectModules::new(project, 0);
            let roots = [root.to_string()];
            let c = crate::session::check_modules(&roots, &mut resolve, CheckOptions::on(stack))
                .expect("the session opens");
            let m = c.module(root).expect("every root is accounted for");
            assert_eq!(m.path, None);
            m.stopped.as_ref().expect("refused").message.finding()
        })
    };
    let path = |file: &str| {
        dir.join("src")
            .join(format!(
                "{}.antt",
                file.replace('/', std::path::MAIN_SEPARATOR_STR)
            ))
            .display()
            .to_string()
    };
    assert_eq!(
        said("l.A"),
        format!(
            "module `l.A` could not be loaded: no `mod` line names this file ({}), so it is no module: add `mod A` (or `pub mod A`) to the header of module `l` ({})",
            path("A"),
            path("Lib")
        )
    );
    // a header that does not parse is named by its file too
    std::fs::write(dir.join("src/Lib.antt"), "mod (\n").expect("a file is written");
    let unread = said("l.X.Y");
    let begins = format!(
        "module `l.X.Y` could not be loaded: the header of module `l` ({}) cannot be read, so it is not known whether this file ({}) is a module: 1:5: Parse",
        path("Lib"),
        path("X/Y")
    );
    assert!(unread.starts_with(&begins), "{unread}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The imports that a plug-in states for a module that it fills with groups are held to the `mod` lines and their marks, as
/// the `use` paths of a text of the plug-in's are.
#[test]
fn a_plug_ins_stated_import_is_held_to_the_mod_lines() {
    use crate::build::Node;
    use crate::fmt::FmtScope;
    use crate::plugin::{
        Bracket, BuiltModule, Filling, Plugin, PluginModule, Plugins, Refusal, Scope, WithPlugins,
    };
    /// Its one module, `Sample.Uses`, declares nothing and states this import.
    struct Stating(&'static str);
    impl Plugin for Stating {
        fn root(&self) -> &str {
            "Sample"
        }
        fn describe(&self) -> String {
            "a plug-in that states an import".into()
        }
        fn children(&self, name: &str) -> Option<Vec<crate::session::Child>> {
            Some(crate::session::Child::among(["Sample.Uses"], name))
        }
        fn module(&self, name: &str) -> Result<PluginModule, String> {
            if name != "Sample.Uses" {
                return Err(format!("no module `{name}`"));
            }
            Ok(PluginModule {
                built: Some(BuiltModule {
                    stretches: Vec::new(),
                    uses: Vec::new(),
                    imports: vec![crate::plugin::BuiltImport {
                        module: self.0.to_string(),
                        at: crate::span::Handle(1).into(),
                    }],
                    ..BuiltModule::default()
                }),
                syntax: Vec::new(),
                identity: String::new(),
                keeps_its_imports: false,
            })
        }
        fn build(&self, _: &Bracket<'_>, _: &mut Scope<'_, '_, '_>) -> Result<Node, Refusal> {
            unreachable!("it exports no syntax")
        }
        fn format(&self, _: &Bracket<'_>, _: &mut FmtScope<'_>) -> Result<String, Refusal> {
            unreachable!("it exports no syntax")
        }
        fn fill<'t>(
            &self,
            _: &str,
            _: Filling<'_, 't>,
            _: crate::names::NameTable<'_, 't>,
        ) -> Result<(), Refusal> {
            Ok(())
        }
    }
    let dir = std::env::temp_dir().join(format!("antt-stated-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.clone();
    // what stopped the module, and whether it was loaded from the cache
    let stating_under = move |root: &'static str, import: &'static str| {
        let dir = cache.clone();
        antt_terms::with_large_stack(move |stack| {
            let files = [
                ("L", root),
                ("L.Open", "mod Inner\n"),
                ("L.Open.Inner", ""),
                ("L.Hidden", ""),
                ("L.Loose", ""),
            ]
            .map(|(n, s)| (n.to_string(), s.to_string()));
            let plugins = Plugins::new(vec![std::sync::Arc::new(Stating(import))]).expect("one");
            let inner = Box::new(MemoryModules(Map::from_iter(files)));
            let opts = CheckOptions {
                cache: Some(crate::session::Cache { dir, threads: 0 }),
                ..CheckOptions::on(stack)
            };
            let c = crate::session::check_modules(
                &["Sample.Uses".to_string()],
                &mut WithPlugins::new(inner, plugins).expect("each root is a library"),
                opts,
            )
            .expect("the session opens");
            let m = c.module("Sample.Uses").expect("reported");
            (
                (m.stopped.as_ref()).map_or(String::new(), |e| e.message.finding()),
                matches!(m.origin, crate::session::ModuleOrigin::Artifact { .. }),
            )
        })
    };
    let stating = |import| stating_under("pub mod Open\nmod Hidden\n", import).0;
    assert_eq!(stating("L.Open"), "");
    assert_eq!(
        stating("L.Hidden"),
        "module `L.Hidden`: is private to `L` and the modules below it: to be named from elsewhere it wants `pub mod Hidden` in `L`"
    );
    assert_eq!(
        stating("L.Open.Inner"),
        "module `L.Open.Inner`: is private to `L.Open` and the modules below it: to be named from elsewhere it wants `pub mod Inner` in `L.Open`"
    );
    assert_eq!(
        stating("L.Loose"),
        "module `L.Loose`: no `mod` line names it, so it is no module: it wants `pub mod Loose` in `L`"
    );
    // (a name that has no text is told so; a library's root module is named by no `mod` line)
    assert_eq!(
        stating("L.Nope"),
        "module `L.Nope`: not found (no module `L.Nope` in this library)"
    );
    assert_eq!(stating("L"), "");
    // a checked file in the cache does not outlive the mark: neither the module's text nor its import's has moved
    let open = "pub mod Open\npub mod Hidden\n";
    assert_eq!(stating_under(open, "L.Hidden"), (String::new(), false));
    assert_eq!(stating_under(open, "L.Hidden"), (String::new(), true));
    assert!(stating("L.Hidden").contains("is private to `L`"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The import lines that a front end hands over as data ([`crate::session::entry::Entry::open`]) are held to the `mod` lines and their
/// marks, as the `use` paths of a text checked under the entry's name are.
#[test]
fn an_entrys_import_line_is_held_to_the_mod_lines() {
    use crate::session::entry::{Entry, ImportLine};
    let importing = |entry: &'static str, import: &'static str| {
        antt_terms::with_large_stack(move |stack| {
            let files = [
                ("L", "pub mod Open\nmod Hidden\n"),
                ("L.Open", ""),
                ("L.Hidden", ""),
                ("L.Loose", ""),
            ]
            .map(|(n, s)| (n.to_string(), s.to_string()));
            let lines = [ImportLine {
                module: import.to_string(),
                at: crate::span::Span::default(),
            }];
            let mut resolve = MemoryModules(Map::from_iter(files));
            let opened = Entry::open(entry, &lines, &mut resolve, CheckOptions::on(stack));
            let opened = opened.unwrap_or_else(|_| panic!("the session opens"));
            let found = opened.import(import).expect("a line");
            found.as_ref().err().cloned().unwrap_or_default()
        })
    };
    assert_eq!(importing("Host", "L.Open"), "");
    assert_eq!(
        importing("Host", "L.Hidden"),
        "is private to `L` and the modules below it: to be named from elsewhere it wants `pub mod Hidden` in `L`"
    );
    // (from below the parent it is in reach)
    assert_eq!(importing("L.Open.Host", "L.Hidden"), "");
    assert_eq!(
        importing("Host", "L.Loose"),
        "no `mod` line names it, so it is no module: it wants `pub mod Loose` in `L`"
    );
    assert_eq!(
        importing("Host", "L.Nope"),
        "not found (no module `L.Nope` in this library)"
    );
}

/// What is named like a module's file and is no regular file is told what it is, of the name that was written, and is not opened.
#[cfg(unix)]
#[test]
fn a_pipe_named_like_a_module_is_told_what_it_is() {
    let dir = std::env::temp_dir().join(format!("antt-tree-pipe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("host")).expect("a folder is made");
    let made = std::process::Command::new("mkfifo")
        .arg(dir.join("host/More.antt"))
        .status();
    assert!(made.is_ok_and(|s| s.success()), "mkfifo");
    let root = format!("host/{}.antt", crate::project::ROOT_FILE);
    std::fs::write(dir.join(root), "pub mod More\npub mod Uses\n").expect("a file is written");
    let project = crate::project::Project {
        file: dir.join(crate::project::PROJECT_FILE),
        libraries: vec![crate::project::Library {
            name: "host".into(),
            source: crate::project::Source::Folder {
                src: dir.join("host"),
            },
            deps: Vec::new(),
        }],
        native_extensions: Vec::new(),
        axioms: Vec::new(),
        mounts: Vec::new(),
        unread: Vec::new(),
    };
    // (on a thread of its own: whoever opened the pipe would wait for ever, and the test is to fail then, not to hang)
    let (said, hears) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let why = antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions::on(stack);
            let mut resolve = crate::session::ProjectModules::new(project, 0);
            refusal(&check_with(
                "from host.More use x\n",
                "host.Uses",
                &mut resolve,
                opts,
            ))
        });
        let _ = said.send(why);
    });
    let why =
        (hears.recv_timeout(std::time::Duration::from_secs(60))).expect("the pipe is not opened");
    assert_eq!(
        why.replace(&dir.display().to_string(), "DIR"),
        "module `host.More`: DIR/host/More.antt is no regular file (a FIFO, a socket or a device)"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A table holds the tables of the modules that its rows denote, as deep as modules pass one another on; a `use` line's
/// groups nest as deep as the text likes. A table is freed, copied and shown without recursion; a line is freed, copied
/// and walked without it.
#[test]
fn a_long_chain_of_tables_is_freed_and_shown_on_a_small_stack() {
    use crate::scope::{Exports, FileId, ModuleExports, ModuleRow, ModuleRows};
    let table = |rows: Vec<ModuleRow>| ModuleExports {
        taken_at: Default::default(),
        block_in: 0,
        takes: Default::default(),
        module: "M".into(),
        whole: true,
        file: FileId(0),
        names: Exports::new(Vec::new()),
        modules: ModuleRows::new(rows),
        hidden: Default::default(),
        sealed: Default::default(),
        namespaces: Default::default(),
        beside_a_child: Vec::new(),
        syntax: Vec::new(),
        identity: String::new(),
        reach: Default::default(),
    };
    let small = std::thread::Builder::new().stack_size(64 << 10);
    let done = small.spawn(move || {
        let mut top = table(Vec::new());
        for _ in 0..200_000 {
            let row = ModuleRow {
                spelling: antt_text::atoms::Unmarked::of("S"),
                table: std::sync::Arc::new(top),
                public: true,
            };
            top = table(vec![row]);
        }
        let copy = top.clone();
        assert!(format!("{copy:?}").len() < 1_000);
        drop(top);
        drop(copy);
        // (a view that is kept may keep the next)
        let first = std::sync::Arc::new(table(Vec::new()));
        let mut view = std::sync::Arc::clone(&first);
        for k in 1..20_000 {
            let level = Some(antt_terms::level::Level::constant(k));
            view = view.kept_at(crate::ast::Passes::new(vec![level]), &|_| true);
        }
        drop((view, first));
        // (the tree of a line: no tree holds a tree)
        let line = crate::cst::UseDecl {
            in_the_body: false,
            from: None,
            applied: Default::default(),
            kw: crate::token::TokIx(0),
            tree: crate::cst::UseTree::Group {
                path: crate::token::TokIx(0),
                dot: crate::token::TokIx(0),
                open: crate::token::TokIx(0),
                items: vec![crate::cst::UseIx(199_999)],
                close: crate::token::TokIx(0),
            },
            below: (0..200_000u32)
                .map(|k| crate::cst::UseTree::Group {
                    path: crate::token::TokIx(0),
                    dot: crate::token::TokIx(0),
                    open: crate::token::TokIx(0),
                    items: if k == 0 {
                        Vec::new()
                    } else {
                        vec![crate::cst::UseIx(k - 1)]
                    },
                    close: crate::token::TokIx(0),
                })
                .collect(),
        };
        assert!(line.clone().leaves(false, false).is_empty());
    });
    done.expect("a thread").join().expect("nothing overflows");
}

/// Counts the reads of each module; keeps what the trees saw, as a project's resolver does.
struct Counting(MemoryModules, Map<String, u32>, crate::session::tree::Kept);

impl crate::session::Modules for Counting {
    fn resolve(&mut self, from: Option<&str>, import: &str) -> Result<String, String> {
        self.0.resolve(from, import)
    }
    fn read(&mut self, name: &str) -> Result<crate::session::ModuleText, String> {
        *self.1.entry(name.to_string()).or_insert(0) += 1;
        self.0.read(name)
    }
    fn children_given(&mut self, name: &str) -> Option<Vec<crate::session::Child>> {
        self.0.children_given(name)
    }
    fn kept(&mut self) -> Option<&mut crate::session::tree::Kept> {
        Some(&mut self.2)
    }
}

/// While the graph is built a module's text is read once, whether the tree of modules comes to it first (`L.A`, `L.A.B`:
/// a `use` path asks for their children before the graph visits them) or the graph does (`L.C`, which `L.D` names
/// afterward). The text of each module that enters the graph counts as read for its header, `L.E`'s too, of whose children no path asks: each scope check is handed its `mod` lines.
#[test]
fn a_source_is_read_once_when_the_graph_is_built() {
    let files = [
        ("L", "pub mod A\npub mod C\npub mod D\npub mod E\n"),
        ("L.A", "pub mod B\n"),
        ("L.A.B", "pub x : Type 1\nx = Type 0\n"),
        ("L.C", "pub c : Type 1\nc = Type 0\n"),
        ("L.D", "from L.C use c\n\npub d : Type 1\nd = c\n"),
        ("L.E", "pub e : Type 1\ne = Type 0\n"),
    ];
    let map: Map<String, String> = files
        .iter()
        .map(|(n, s)| (n.to_string(), s.to_string()))
        .collect();
    let mut resolve = Counting(MemoryModules(map), Map::default(), Default::default());
    let entry = "use L.C\nfrom L.A.B use x\nfrom L.D use d\nuse L.E\n\ny : Type 1\ny = x\n";
    let checked = antt_terms::with_large_stack(move |stack| {
        let checked = check_with(entry, "M", &mut resolve, CheckOptions::on(stack));
        (checked.accepted(), checked.headers, resolve.1)
    });
    let (accepted, headers, reads) = checked;
    assert!(accepted);
    let times = files.map(|(m, _)| (m, reads.get(m).copied().unwrap_or(0)));
    assert_eq!(times, files.map(|(m, _)| (m, 1)));
    let for_its_header = |m: &str| headers.iter().any(|h| h.name == m);
    assert!(files.iter().all(|(m, _)| for_its_header(m)), "{headers:?}");
}

/// What the loader finds for a text: the modules of the `use` lines, and then each module that a dotted name leads to which the scope checker has read
/// as a path, each once, with where the first such path's module ends. Also one that the file may not name, with
/// why. Not in it: the module's own path, and what stands behind an item that a line brings.
#[test]
fn the_loader_finds_what_a_text_names_by_a_whole_path() {
    use crate::session::tree::{Found, Header, Tree, UsePath};
    // (as the loader asks: the lines, then the names `read`, each where it first stands, less the module's own path; each spelling once)
    fn found_for(
        src: &str,
        read: &[&str],
        module: &str,
        resolve: &mut MemoryModules,
    ) -> Vec<Found> {
        let read: Vec<crate::scope::PathRead> = (read.iter())
            .map(|names| {
                let at = src.find(names).expect("it stands in the text");
                crate::scope::PathRead {
                    names: names.to_string(),
                    rooted: false,
                    at: crate::span::Span::new(at, at + names.len()),
                    after_a_refusal: false,
                }
            })
            .collect();
        let stack = antt_terms::StackBudget::UNLIMITED;
        let (toks, cst) = crate::parse_file(src, stack).expect("it parses");
        let (header, mut tree) = (Header::of_cst(src, &toks, &cst), Tree::new(stack));
        let mut all = tree.find_all(&header, module, resolve);
        let read = UsePath::all_read_as_paths(src, &read);
        let mentioned = tree.find_mentioned(&header, &read, &all, module, resolve);
        all.extend(
            mentioned
                .into_iter()
                .filter(|found| found.written != module),
        );
        let mut out: Vec<Found> = Vec::new();
        for found in all {
            if !out.iter().any(|f| f.written == found.written) {
                out.push(found);
            }
        }
        out
    }
    let files = [
        ("L", "pub mod A\npub mod C\npub mod M\n"),
        ("L.A", "pub mod B\nmod H\n"),
        ("L.A.B", "pub x : Type 1\nx = Type 0\n"),
        ("L.A.H", "pub h : Type 1\nh = Type 0\n"),
        ("L.C", "pub c : Type 1\nc = Type 0\n"),
    ];
    let map: Map<String, String> = files
        .iter()
        .map(|(n, s)| (n.to_string(), s.to_string()))
        .collect();
    let mut resolve = MemoryModules(map);
    let src = "use L.C as Q\n\n-- L.A.in-a-comment\ny : Type 1\ny = L.A.B.x\n\nz : Type 1\nz = L.A.B.x \"L.A.in-a-text\" Q.c L.M.y L.A.H.h\n\n\
               data K : Type 0 where\n  k : K\n\nw : K\nw = K.k\n";
    let read = ["L.A.B.x", "L.M.y", "L.A.H.h"];
    let found = found_for(src, &read, "L.M", &mut resolve);
    let told: Vec<(&str, &str, bool)> = found
        .iter()
        .map(|f| (f.written.as_str(), f.at.text(src), f.module.is_ok()))
        .collect();
    assert_eq!(
        told,
        [
            ("L.C", "L.C", true),
            ("L.A.B", "L.A.B", true),
            ("L.A.H", "L.A.H", false)
        ]
    );
    assert_eq!(found[1].at.start as usize, src.find("L.A.B.x").unwrap());
    let why = found[2].module.as_ref().unwrap_err().words();
    assert!(why.contains("is private to `L.A`"), "{why}");
    // (and of a module that a path reaches down from a qualifier, by its whole name)
    let src = "use L.A as Q\n\ny : Type 1\ny = Q.B.x\n";
    let found = found_for(src, &["Q.B.x"], "L.M", &mut resolve);
    let told: Vec<(&str, &str)> = (found.iter())
        .map(|f| (f.written.as_str(), f.at.text(src)))
        .collect();
    assert_eq!(told, [("L.A", "L.A"), ("L.A.B", "Q.B.x")]);
    // (nor of what stands behind an item that a line brings: `h` is no qualifier, so `h.B.x` is not looked up as `L.A.B.x`)
    let src = "from L.A use h\n\ny : Type 1\ny = h.B.x\n";
    let found = found_for(src, &["h.B.x"], "L.M", &mut resolve);
    let told: Vec<&str> = found.iter().map(|f| f.written.as_str()).collect();
    assert_eq!(told, ["L.A"]);
    // (and of a native extension's module that a path names, once, whether or not a line names it too; not of `Prim` or of the axioms'
    // module)
    let src =
        "y : Prim.Native.Nat.ℕ\ny = Prim.Native.Nat.zero\n\nz : Prim.Unit\nz = Prim.Axiom.Lem\n";
    let read = [
        "Prim.Native.Nat.ℕ",
        "Prim.Native.Nat.zero",
        "Prim.Unit",
        "Prim.Axiom.Lem",
    ];
    let found = found_for(src, &read, "L.M", &mut resolve);
    let told: Vec<(&str, &str)> = (found.iter())
        .map(|f| (f.written.as_str(), f.at.text(src)))
        .collect();
    assert_eq!(told, [("Prim.Native.Nat", "Prim.Native.Nat")]);
    let src = "from Prim.Native.Nat use ℕ\n\ny : ℕ\ny = Prim.Native.Nat.zero\n";
    let found = found_for(src, &["Prim.Native.Nat.zero"], "L.M", &mut resolve);
    assert_eq!(found.len(), 1, "{found:?}");
}

/// Through one resolver a header is read once, however many walks ask. Whoever keeps the resolver after the files may have changed empties first
/// what it kept.
#[test]
fn a_header_is_read_once_through_one_resolver() {
    let files = [
        ("L", "pub mod A\n"),
        ("L.A", "pub mod B\n"),
        ("L.A.B", "pub x : Type 1\nx = Type 0\n"),
    ];
    let map: Map<String, String> = files
        .iter()
        .map(|(n, s)| (n.to_string(), s.to_string()))
        .collect();
    let mut resolve = Counting(MemoryModules(map), Map::default(), Default::default());
    let src = "from L.A.B use x\n";
    let stack = antt_terms::StackBudget::UNLIMITED;
    let (toks, cst) = crate::parse_file(src, stack).expect("it parses");
    let ask = |resolve: &mut Counting| {
        let lines = crate::session::named_by_the_use_lines(src, &toks, &cst, "M", resolve, stack);
        let named: Vec<_> = lines.into_iter().map(|line| line.module).collect();
        assert_eq!(named, [Ok("L.A.B".to_string())]);
    };
    for _ in 0..5 {
        ask(&mut resolve);
    }
    let reads =
        |resolve: &Counting| ["L", "L.A", "L.A.B"].map(|m| resolve.1.get(m).copied().unwrap_or(0));
    assert_eq!(reads(&resolve), [1, 1, 1]);
    resolve.2.forget();
    ask(&mut resolve);
    assert_eq!(reads(&resolve), [2, 2, 2]);
}

/// Through one resolver the walks ask a plug-in once for a module's children, however many paths go through the module and
/// however many walks ask. Whoever empties what the resolver kept has it asked again.
#[test]
fn the_walks_ask_a_plugin_once_for_a_modules_children() {
    use crate::plugin::{Bracket, Plugin, PluginModule, Plugins, Refusal, Scope, WithPlugins};
    #[derive(Default)]
    struct Asked(crate::tests::cells::RefCell<Vec<String>>);
    impl Plugin for Asked {
        fn root(&self) -> &str {
            "Host"
        }
        fn describe(&self) -> String {
            "a plug-in that notes what it is asked".into()
        }
        fn children(&self, name: &str) -> Option<Vec<crate::session::Child>> {
            self.0.borrow_mut().push(name.to_string());
            Some(crate::session::Child::among(["Host.k"], name))
        }
        fn module(&self, _: &str) -> Result<PluginModule, String> {
            unreachable!("a walk for what a text needs makes no module whose children are stated")
        }
        fn build(
            &self,
            _: &Bracket<'_>,
            _: &mut Scope<'_, '_, '_>,
        ) -> Result<crate::build::Node, Refusal> {
            unreachable!("it exports no syntax")
        }
        fn format(
            &self,
            _: &Bracket<'_>,
            _: &mut crate::fmt::FmtScope<'_>,
        ) -> Result<String, Refusal> {
            unreachable!("it exports no syntax")
        }
    }
    let asked = std::sync::Arc::new(Asked::default());
    let plugins = Plugins::new(vec![asked.clone()]).expect("one plug-in");
    let keeping = Counting(
        MemoryModules(Map::default()),
        Map::default(),
        Default::default(),
    );
    let mut resolve = WithPlugins::new(Box::new(keeping), plugins).expect("each root is a library");
    let src = "from Host.k use a\nfrom Host.k use b\nfrom Host.k.f use c\n";
    let stack = antt_terms::StackBudget::UNLIMITED;
    let (toks, cst) = crate::parse_file(src, stack).expect("it parses");
    let ask = |resolve: &mut WithPlugins<'_>| {
        let lines = crate::session::named_by_the_use_lines(src, &toks, &cst, "M", resolve, stack);
        let named: Vec<_> = lines.into_iter().map(|line| line.module).collect();
        assert_eq!(named, [Ok("Host.k".to_string())]);
        let mut names = asked.0.take();
        names.sort();
        names
    };
    let once = ["Host", "Host.k"];
    assert_eq!(ask(&mut resolve), once);
    assert_eq!(ask(&mut resolve), [""; 0]);
    (crate::session::Modules::kept(&mut resolve).expect("it keeps")).forget();
    assert_eq!(ask(&mut resolve), once);
    // through a resolver that keeps nothing: once for each walk
    let plugins = Plugins::new(vec![asked.clone()]).expect("one plug-in");
    let mut resolve = WithPlugins::new(Box::new(MemoryModules(Map::default())), plugins)
        .expect("each root is a library");
    assert!(crate::session::Modules::kept(&mut resolve).is_none());
    assert_eq!(ask(&mut resolve), once);
    assert_eq!(ask(&mut resolve), once);
}

/// `search` proves a record by its fields only where its author could write the record's value: not outside the record's module if a
/// field is private.
#[test]
fn search_builds_no_record_with_a_private_field() {
    let lib = [(
        "L",
        "pub data U : Type 0 where\n  u : U\n\npub record Open : Type 0 where\n  pub a : U\n  pub b : U\n\n\
         pub record Shut : Type 0 where\n  pub a : U\n  b : U\n\ninside : U → Shut\ninside x = search\n",
    )];
    accepted(
        &lib,
        "M",
        "from L use U, Open\nf : U → Open\nf x = search\n",
    );
    refused(
        &lib,
        "M",
        "from L use U, Shut\nf : U → Shut\nf x = search\n",
        "`search`: no proof of `Shut` was found. A deeper search would find nothing either. No hypothesis fits the goal as it stands",
    );
}
