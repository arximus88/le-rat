// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! The findings that `session.rs` itself makes, each on a real text: what a Rust caller gets, field by field. (These rows hold the words too: only a test that spells a finding's sentence keeps
//! its wording from changing unnoticed. Nothing but these rows reads a field that no word prints. Those that no text is known to reach have their words pinned in `matter/tests.rs`.)

use crate::message::Since;
use crate::session::{CheckOptions, Checked, check_file_with};
use serde_json::Value;

/// The numbers and the truth values, each with a proof that it is a set; a second proof of that for the numbers, of which antt knows nothing; and a function that passes a proof on and
/// takes a type that nothing determines.
const BASE: &str = "data ℕ : Type 0 where\n  zero : ℕ\n  suc : ℕ → ℕ\n\nabbrev nset : Prim.IsSet ℕ\nnset = hlevel\n\ndata Bool : Type 0 where\n  true false : Bool\n\nabbrev bset : Prim.IsSet Bool\nbset = hlevel\n\naxiom other : Prim.IsSet ℕ\n\nabbrev by : (A : Type 0) → Prim.IsSet ℕ → Prim.IsSet ℕ\nby A h = h\n\n";

fn check(src: String, max_steps: Option<u64>) -> Checked {
    antt_terms::with_large_stack(move |stack| {
        let limits = antt_terms::store::Limits::on(stack);
        let limits = max_steps.map_or(limits, |most| limits.with_max_steps(most));
        check_file_with(&src, CheckOptions::under(limits))
    })
}

/// An error's `matter` as the report writes it ([`crate::report::matter_json`]), made short, for a row that can be read. A name is its spelling, and `spelled = whole` if it has a whole
/// name, which then begins with its module's; a place is the text that stands there; a reason, whose data has tests of its own, is the number of its clauses.
fn short(e: &crate::elab::error::ElabError, src: &str) -> Value {
    fn walk(value: Value) -> Value {
        match value {
            Value::Object(name) if name.contains_key("spelled") => {
                assert!(!name.contains_key("out_of_reach"), "{name:?}");
                match (&name["spelled"], name.get("whole"), name.get("module")) {
                    (spelled, None, None) => spelled.clone(),
                    (
                        Value::String(spelled),
                        Some(Value::String(whole)),
                        Some(Value::String(module)),
                    ) => {
                        assert!(whole.starts_with(&format!("{module}.")), "{name:?}");
                        format!("{spelled} = {whole}").into()
                    }
                    other => panic!("{other:?}"),
                }
            }
            Value::Object(fields) => (fields.into_iter())
                .map(|(key, field)| match (&*key, field) {
                    ("reason", Value::Array(clauses)) => (key, clauses.len().into()),
                    (_, field) => (key, walk(field)),
                })
                .collect::<serde_json::Map<_, _>>()
                .into(),
            Value::Array(items) => items.into_iter().map(walk).collect(),
            other => other,
        }
    }
    let mut o = serde_json::json!({});
    crate::report::matter_json(&mut o, &e.message, &|at| {
        src[at.start as usize..at.end as usize].into()
    });
    walk(o["matter"].take())
}

/// An error's `matter` as the report writes it ([`crate::report::matter_json`]), whole but for its places, each of which is `null`: for the tests of other files too.
pub(super) fn matter_of(e: &crate::elab::error::ElabError) -> String {
    let mut o = serde_json::json!({});
    crate::report::matter_json(&mut o, &e.message, &|_| serde_json::Value::Null);
    assert_eq!(e.message.since(), Since::Whole, "{}", e.words());
    o["matter"].take().to_string()
}

/// Each row: a text, which stands after [`BASE`]; the declaration that carries the error; the text at the error's place; its words, whole; the matter of its first error, EVERY FIELD
/// ([`short`]). In the order of the codes.
const ROWS: &[(&str, &str, &str, &str, &str)] = &[
    (
        "ruleset Good = (nset, bset)\n\nruleset BackSet = (← Good)\n",
        "BackSet",
        "Good",
        "`←` marks one equation, and `Good` is a set; mark its members where it is declared",
        r#"{"code":"back-on-a-set-in-a-ruleset","set":"Good"}"#,
    ),
    // (what was not admitted is the data type: a constructor is no declaration)
    (
        "data Bad : Type 0 where\n  bad : zero → Bad\n\nruleset OnBadCon = (bad)\n",
        "OnBadCon",
        "bad",
        "the data type of constructor `bad` was not admitted (it has holes or undetermined implicits, or was rejected), so this cannot be checked",
        r#"{"code":"data-type-of-a-constructor-not-admitted","constructor":"bad","data_type":"Bad","one_of_several":false}"#,
    ),
    // (the way back is direct, and by the type's own name)
    (
        "abbrev mutual\n  data U : Type 0 where\n    nat : U\n    pi : (a : U) → (El a → U) → U\n\n  El : U → Type 0\n  El nat = ℕ\n  El (pi a b) = (x : El a) → El (b x)\n",
        "U",
        "El",
        "the data declaration `U` mentions `El`, a function of the same `mutual` block, and `El` leads back to `U`: a data type and a function each defined through the other — induction-recursion — which the kernel's theory of signatures does not admit (antt's docs/kernel/signatures.md R5)",
        r#"{"closed_by":null,"code":"induction-recursion","data":"U = scratch.T.U","function":"El = scratch.T.El","through":[]}"#,
    ),
    // (through a second function, which names a constructor alone)
    (
        "abbrev mutual\n  data U : Type 0 where\n    nat : U\n    pi : El zero → U\n\n  El : ℕ → Type 0\n  El n = Aux n\n\n  Aux : ℕ → Type 0\n  Aux n = Prim.IsSet (Prim.Path _ nat nat)\n",
        "U",
        "El",
        "the data declaration `U` mentions `El`, a function of the same `mutual` block, and `El` leads back to `U` through `Aux`, `Aux` naming `nat` — inside this block `U`'s constructor, whatever else bears the name: a data type and a function each defined through the other — induction-recursion — which the kernel's theory of signatures does not admit (antt's docs/kernel/signatures.md R5)",
        r#"{"closed_by":{"constructor":"nat","named_by":"Aux = scratch.T.Aux"},"code":"induction-recursion","data":"U = scratch.T.U","function":"El = scratch.T.El","through":["Aux = scratch.T.Aux"]}"#,
    ),
    // (through two, in the order of the way)
    (
        "abbrev mutual\n  data U : Type 0 where\n    nat : U\n    pi : El zero → U\n\n  El : ℕ → Type 0\n  El n = Aux n\n\n  Aux : ℕ → Type 0\n  Aux n = Aux2 n\n\n  Aux2 : ℕ → Type 0\n  Aux2 n = Prim.IsSet U\n",
        "U",
        "El",
        "the data declaration `U` mentions `El`, a function of the same `mutual` block, and `El` leads back to `U` through `Aux`, `Aux2`: a data type and a function each defined through the other — induction-recursion — which the kernel's theory of signatures does not admit (antt's docs/kernel/signatures.md R5)",
        r#"{"closed_by":null,"code":"induction-recursion","data":"U = scratch.T.U","function":"El = scratch.T.El","through":["Aux = scratch.T.Aux","Aux2 = scratch.T.Aux2"]}"#,
    ),
    // (directly, with a constructor named: no member stands between, and it is the function that names it)
    (
        "abbrev mutual\n  data U : Type 0 where\n    nat : U\n    pi : El zero → U\n\n  El : ℕ → Type 0\n  El n = Prim.IsSet (Prim.Path _ nat nat)\n",
        "U",
        "El",
        "the data declaration `U` mentions `El`, a function of the same `mutual` block, and `El` leads back to `U`, `El` naming `nat` — inside this block `U`'s constructor, whatever else bears the name: a data type and a function each defined through the other — induction-recursion — which the kernel's theory of signatures does not admit (antt's docs/kernel/signatures.md R5)",
        r#"{"closed_by":{"constructor":"nat","named_by":"El = scratch.T.El"},"code":"induction-recursion","data":"U = scratch.T.U","function":"El = scratch.T.El","through":[]}"#,
    ),
    (
        "abbrev mutual\n  data Tree : Type 0 where\n    leaf : Tree\n\n  double : ℕ → ℕ\n  double n = n\n",
        "double",
        "double",
        "a `mutual` block holds data declarations only (one kernel signature) or definitions only (mutually recursive functions), not both; this block's data declarations mention none of its functions, so move them out, into a block of their own ahead of this one",
        r#"{"code":"mutual-block-of-data-and-definitions","first_function":"double = scratch.T.double"}"#,
    ),
    // (one function that it mentions, and what that one uses)
    (
        "abbrev mutual\n  data E : Type 0 where\n    mk : (n : ℕ) → IsE n → E\n\n  IsE : ℕ → Type 0\n  IsE n = Help n\n\n  Help : ℕ → Type 0\n  Help n = ℕ\n",
        "E",
        "IsE",
        "the data declaration `E` mentions the function `IsE` of the same `mutual` block, and no signature, right-hand side or `where` block of it, or of anything it uses, mentions `E` — so the data type and the function are not defined through each other, and the block only needs splitting in order: declare `IsE`, `Help` before `E`, outside this block (a `mutual` block holds data declarations only, or definitions only)",
        r#"{"before":["IsE = scratch.T.IsE","Help = scratch.T.Help"],"code":"mutual-block-only-needs-splitting","data":"E = scratch.T.E","functions":["IsE = scratch.T.IsE"]}"#,
    ),
    // (one function that it mentions, which uses no other)
    (
        "abbrev mutual\n  data E : Type 0 where\n    mk : (n : ℕ) → IsE n → E\n\n  IsE : ℕ → Type 0\n  IsE n = ℕ\n",
        "E",
        "IsE",
        "the data declaration `E` mentions the function `IsE` of the same `mutual` block, and no signature, right-hand side or `where` block of it, or of anything it uses, mentions `E` — so the data type and the function are not defined through each other, and the block only needs splitting in order: declare `IsE` before `E`, outside this block (a `mutual` block holds data declarations only, or definitions only)",
        r#"{"before":["IsE = scratch.T.IsE"],"code":"mutual-block-only-needs-splitting","data":"E = scratch.T.E","functions":["IsE = scratch.T.IsE"]}"#,
    ),
    // (two)
    (
        "abbrev mutual\n  data E : Type 0 where\n    mk : P zero → Q zero → E\n\n  P : ℕ → Type 0\n  P n = ℕ\n\n  Q : ℕ → Type 0\n  Q n = ℕ\n",
        "E",
        "P",
        "the data declaration `E` mentions the functions `P`, `Q` of the same `mutual` block, and no signature, right-hand side or `where` block of them, or of anything they use, mentions `E` — so the data type and the functions are not defined through each other, and the block only needs splitting in order: declare `P`, `Q` before `E`, outside this block (a `mutual` block holds data declarations only, or definitions only)",
        r#"{"before":["P = scratch.T.P","Q = scratch.T.Q"],"code":"mutual-block-only-needs-splitting","data":"E = scratch.T.E","functions":["P = scratch.T.P","Q = scratch.T.Q"]}"#,
    ),
    (
        "mutual\n  data A {ℓ} : Type ℓ where\n    a : A\n  data B {ℓ κ} : Type ℓ where\n    b : B\n",
        "B",
        "B",
        "the data declarations of one `mutual` block form one kernel signature with ONE list of level parameters: `B` declares `{ℓ κ}` where `A` declares `{ℓ}`",
        r#"{"code":"mutual-data-differ-in-level-parameters","declared":"B = scratch.T.B","first":"A = scratch.T.A","first_levels":["ℓ"],"levels":["ℓ","κ"]}"#,
    ),
    (
        "mutual\n  f {ℓ} : ℕ → ℕ\n  f zero = zero\n  f (suc n) = g n\n\n  g : ℕ → ℕ\n  g zero = zero\n  g (suc n) = f n\n",
        "g",
        "g",
        "the functions of one `mutual` block share ONE list of level parameters (one eliminator serves them all): `g` declares `{}` where `f` declares `{ℓ}`",
        r#"{"code":"mutual-functions-differ-in-level-parameters","declared":"g = scratch.T.g","first":"f = scratch.T.f","first_levels":["ℓ"],"levels":[]}"#,
    ),
    (
        "abbrev bad : ℕ\nbad = true\n\nruleset OnBad = (bad)\n",
        "OnBad",
        "bad",
        "`bad` was not admitted (it has holes or undetermined implicits, or was rejected), so this cannot be checked",
        r#"{"code":"not-admitted","item":"bad"}"#,
    ),
    (
        "ruleset Applied = (← by ℕ other, nset)\n",
        "Applied",
        "by ℕ other",
        "a `ruleset` lists the bare names of declared lemmas, of constructors, of definitions to open and of other sets, and this entry is none of those. An applied lemma, a hypothesis, or a name that `open` brings in is written in the form's own list, beside the set",
        r#"{"back":true,"code":"ruleset-entry-is-no-bare-name"}"#,
    ),
    (
        "ruleset Sort = (ℕ, nset)\n",
        "Sort",
        "ℕ",
        "a `ruleset` lists lemmas, constructors, definitions to open and other sets, and `ℕ` is none of these",
        r#"{"back":false,"code":"ruleset-entry-of-a-kind-that-no-ruleset-lists","entry":"ℕ"}"#,
    ),
    // (what no word prints: whose constructors they are)
    (
        "data Even : Type 0 where\n  base : Even\n\ndata Odd : Type 0 where\n  base : Odd\n\nruleset Shared = (base, nset)\n",
        "Shared",
        "base",
        "2 constructors in scope here share this name, and an entry of a `ruleset` names one item. Say which is meant: write it behind the name of its data type, as `ℕ.zero` is written",
        r#"{"back":false,"code":"ruleset-entry-shared-by-constructors","data_types":["Even","Odd"],"entry":"base"}"#,
    ),
    (
        "axiom l : 𝕀 → ℕ\n",
        "l",
        "𝕀 → ℕ",
        "the type of the axiom `l` is a pretype, which is in no universe: an axiom's type lies in some `Type ℓ` (a pretype is, or has inside it, a cubical subtype, a partial type, or a function from `𝕀` or `𝔽`)",
        r#"{"as_written":true,"axiom":"l = scratch.T.l","code":"type-of-an-axiom-is-a-pretype"}"#,
    ),
    // (the type is none as it is written: the block's parameter makes it one)
    (
        "mod _ (i : 𝕀) where\n  axiom m : ℕ\n",
        "m",
        "ℕ",
        "the parameters of the `mod _` blocks around an axiom lead its type, and with them the type of `m` is a pretype, which is in no universe: an axiom's type lies in some `Type ℓ` (a pretype is, or has inside it, a cubical subtype, a partial type, or a function from `𝕀` or `𝔽`)",
        r#"{"as_written":false,"axiom":"m = scratch.T.m","code":"type-of-an-axiom-is-a-pretype"}"#,
    ),
];

#[test]
fn each_finding_of_the_session_has_its_data() {
    let mut codes: Vec<String> = Vec::new();
    for (text, declaration, place, words, matter) in ROWS {
        let src = format!("{BASE}{text}");
        let checked = check(src.clone(), None);
        let report = (checked.decls.iter().rev())
            .find(|d| d.name == *declaration)
            .unwrap_or_else(|| panic!("no report of {declaration}: {text}"));
        let e =
            (report.errors.first()).unwrap_or_else(|| panic!("{declaration} has no error: {text}"));
        assert_eq!(
            &src[e.span.start as usize..e.span.end as usize],
            *place,
            "{text}"
        );
        assert_eq!(*e.words(), **words, "{text}");
        assert_eq!(short(e, &src).to_string(), *matter, "{text}");
        assert_eq!(e.message.since(), Since::Whole, "{text}");
        codes.push(e.message.matter().expect("a matter").code().to_string());
    }
    assert!(codes.is_sorted(), "{codes:?}");
}

/// A module that a host asks for by name, and that cannot be loaded. (What else stops a module has its data held where a test draws it: `tests/carried.rs`, `below.rs`, `modules.rs`,
/// `tactics.rs`, `plugin.rs`, `native_key.rs`; or its words pinned in `matter/tests.rs`.)
#[test]
fn a_root_that_cannot_be_loaded_has_its_data() {
    let stopped = antt_terms::with_large_stack(|stack| {
        let texts = [("L".to_string(), String::new())].into_iter().collect();
        let mut modules = crate::session::MemoryModules(texts);
        let opts = crate::session::CheckOptions::on(stack);
        let c = crate::session::check_modules(&["L.Z".to_string()], &mut modules, opts)
            .expect("the session opens");
        let m = c.module("L.Z").expect("every root is accounted for");
        m.stopped.clone().expect("it is stopped")
    });
    assert_eq!(
        *stopped.words(),
        *"module `L.Z` could not be loaded: not found (no module `L.Z` in this library)"
    );
    assert_eq!(
        matter_of(&stopped),
        r#"{"code":"module-could-not-be-loaded","module":{"spelled":"L.Z","whole":"L.Z"},"why":{"not_yet_data":"why-of-the-loader"}}"#
    );
}

/// Why a file is no module of a library: each of the six, drawn by a file on the disk. (Their words, whole: `matter/tests.rs`; from the command line: `crates/antt/tests/cli_no_module.rs`.)
#[test]
fn each_reason_why_a_file_is_no_module_has_its_data() {
    let room = std::env::temp_dir().join(format!("antt-matter-no-module-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&room);
    let put = |at: &str, text: &str| {
        // (by its parts, as the sentence writes a path)
        let path = at
            .split('/')
            .fold(room.clone(), |path, part| path.join(part));
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        std::fs::write(&path, text).expect("written");
        path
    };
    let project = put("p/antt-project.json", r#"{"name":"l"}"#);
    put("p/src/Lib.antt", "");
    put("ill/antt-project.json", "{");
    let text = |path: &std::path::Path| serde_json::json!(path.display().to_string());
    let l = r#"{"spelled":"l"}"#;
    /// where the file lies in the room, and its matter, given its path
    type Row<'a> = (&'a str, &'a dyn Fn(&std::path::Path) -> String);
    let rows: [Row<'_>; 6] = [
        ("p/elsewhere/A.antt", &|file| {
            format!(
                r#"{{"code":"file-in-no-library-of-its-project","file":{},"libraries":[{l}],"project_file":{}}}"#,
                text(file),
                text(&project)
            )
        }),
        ("p/src/A.antt", &|file| {
            format!(
                r#"{{"code":"no-mod-lines-lead-to-the-file","file":{},"library":{l},"module":{{"spelled":"l.A","whole":"l.A"}},"why":{{"not_yet_data":"why-of-the-loader"}}}}"#,
                text(file)
            )
        }),
        ("none/A.antt", &|file| {
            format!(r#"{{"code":"no-project-file","file":{}}}"#, text(file))
        }),
        ("p/src/a.b/C.antt", &|file| {
            format!(
                r#"{{"code":"path-is-no-module-name","file":{},"library":{l}}}"#,
                text(file)
            )
        }),
        ("ill/A.antt", &|file| {
            format!(
                r#"{{"code":"project-file-cannot-be-used","file":{},"why":{{"not_yet_data":"why-a-project-file-cannot-be-used"}}}}"#,
                text(file)
            )
        }),
        ("p/src/Prim.antt", &|file| {
            format!(
                r#"{{"code":"unusable-module-name","file":{},"library":{l},"module":{{"spelled":"Prim","whole":"l.Prim"}},"why":{{"not_yet_data":"why-a-module-name-is-not-usable"}}}}"#,
                text(file)
            )
        }),
    ];
    for (at, data) in rows {
        let file = put(at, "");
        let stopped = antt_terms::with_large_stack({
            let file = file.clone();
            move |stack| {
                let opts = crate::session::CheckOptions::on(stack);
                let checked = crate::session::check_path(&file, "", opts);
                checked.stopped.expect("it is no module")
            }
        });
        assert_eq!(
            stopped.kind,
            crate::elab::error::ElabErrorKind::NoModule,
            "{at}"
        );
        assert_eq!(matter_of(&stopped), data(&file), "{at}");
        // (a host that asks only which module the file is gets the same sentence)
        let asked = crate::session::resolver_for(&file, antt_terms::StackBudget::UNLIMITED);
        assert_eq!(asked.err().as_deref(), Some(&*stopped.words()), "{at}");
        // (one sentence whole, with the clause that is not data yet)
        if at == "p/src/Prim.antt" {
            let why = crate::project::check_module_name("Prim").expect_err("it is antt's own");
            assert_eq!(
                stopped.words(),
                format!(
                    "this file lies under library `l`'s `src/` as module `Prim`, which is not a usable module name — {why}; rename or move the file"
                )
            );
        }
    }
    let _ = std::fs::remove_dir_all(&room);
}

/// The seventh reason: what a host's own resolver says of a text ([`crate::ide::Surface::with_resolver`]; that the words reach an editor's session: `tests/ide.rs`).
#[test]
fn what_the_resolver_of_a_host_says_has_its_data() {
    let path = std::path::Path::new("generated/Z.antt");
    let no = crate::session::NoModule::by_a_host(path, "this is no crate's".to_string());
    let stopped = no.refusal();
    assert_eq!(stopped.kind, crate::elab::error::ElabErrorKind::NoModule);
    assert_eq!(stopped.words(), "this is no crate's");
    assert_eq!(
        matter_of(&stopped),
        r#"{"code":"host-says-that-the-file-is-no-module","file":"generated/Z.antt","why":{"not_yet_data":"why-a-host-says-that-a-text-is-no-module"}}"#
    );
}

/// The words have steps of their own: a refusal that is found under a step limit has the place and the matter that it has under none.
#[test]
fn no_step_limit_takes_a_refusals_data() {
    // (two types that take steps to read back: forty constructors in each)
    let deep = |n: usize| format!("{}z{}", "s (".repeat(n), ")".repeat(n));
    let text = format!(
        "data N : Type 0 where\n  z : N\n  s : N → N\n\ndbl : N → N\ndbl n = n\n\n\
         data Fam : N → Type 0 where\n  fam : (n : N) → Fam n\n\n\
         have : Fam ({1})\nhave = fam ({1})\n\ntypes : Fam ({0})\ntypes = have\n\n\
         cap : (i : 𝕀) → N\ncap i = hcom 0 1 (s (s (s (s z)))) [ i = 0 ↦ j. dbl (s (s z)) ]\n\n\
         ccap : (i : 𝕀) → N\nccap i = com 0 1 (_. N) (s (s (s (s z)))) [ i = 0 ↦ j. dbl (s (s z)) ]\n\n\
         tubes : (p : (j : 𝕀) → N [ j = 0 ↦ z ]) (i k : 𝕀) → N\ntubes p i k = hcom 0 1 z [ i = 0 ↦ j. z | k = 0 ↦ j. p j ]\n\n\
         faces : (i k : 𝕀) → [ i = 0 ∨ k = 0 ] → N\nfaces i k = [ i = 0 ↦ s (s z) | k = 0 ↦ dbl (s z) ]\n\n\
         Ext : Type 0\nExt = (i k : 𝕀) → N [ i = 0 ↦ s (s z) | k = 0 ↦ dbl (s z) ]\n\n\
         Sub : (i k : 𝕀) → Type 0\nSub i k = N [ i = 0 ↦ s (s z) | k = 0 ↦ dbl (s z) ]\n\n\
         path : (i : 𝕀) → N [ i = 0 ↦ s z | i = 1 ↦ s z ]\npath i = dbl (s (s z))\n\n\
         sub : (i : 𝕀) → (N [ i = 0 ↦ s z ])\nsub i = dbl (s (s z))\n",
        deep(41),
        deep(40)
    );
    antt_terms::with_large_stack(move |stack| {
        let under = |steps| {
            let limits = antt_terms::store::Limits::on(stack).with_max_steps(steps);
            let opts = crate::session::CheckOptions::under(limits);
            let c = crate::session::check_file_with(&text, opts);
            assert!(c.stopped.is_none(), "{:?}", c.stopped);
            let first = c.decls.iter().filter_map(|d| d.errors.first());
            let its_own = |e: &&crate::elab::error::ElabError| e.kind.name().ends_with("Mismatch");
            let code = |e: &crate::elab::error::ElabError| e.message.matter().map(|it| it.code());
            let data = first
                .filter(its_own)
                .map(|e| (e.span, code(e), e.expected(), e.actual()));
            data.collect::<Vec<_>>()
        };
        let whole = under(antt_terms::store::Limits::DEFAULT_MAX_STEPS);
        assert_eq!(whole.len(), 9, "{whole:?}");
        for steps in (1..1200).step_by(37) {
            let found = under(steps);
            assert!(
                found.iter().all(|it| whole.contains(it)),
                "{steps}: {found:?}"
            );
        }
        assert_eq!(under(1200), whole);
    });
}

/// A limit that is met while a record's projection functions are built: the finding with the limit's figures, its kind, and its sentence whole, by hand, with each kind of limit's figures as the
/// report writes them; and then by a text, under a small term arena. (A step limit falls on the record first.)
#[test]
fn a_limit_met_while_projection_functions_are_built_has_its_data() {
    use antt_terms::store::{Resource, ResourceLimitExceeded};
    use antt_terms::syntax::{ArenaFull, ArenaTable};
    let of = |resource| {
        let met = ResourceLimitExceeded {
            resource,
            bytes: 9,
            limit: 8,
            steps: 5,
        };
        let finding =
            crate::matter::kernel_rejected::Finding::BuildingProjectionFunctionsMetALimit {
                met: met.into(),
            };
        crate::elab::error::ElabError::of(crate::span::Span::new(0, 0), finding)
    };
    let e = of(Resource::Steps);
    assert_eq!(
        e.kind,
        crate::elab::error::ElabErrorKind::KernelRejected(antt_terms::ErrorKind::ResourceLimit)
    );
    assert_eq!(
        e.words(),
        format!(
            "building this record's projection functions was refused — the record and its fields are admitted, but no `R.f` is: stopped at the step limit (8 steps a task, where the default is {})",
            antt_terms::store::Limits::DEFAULT_MAX_STEPS
        )
    );
    assert_eq!(
        e.message.raising().collect::<Vec<_>>(),
        [crate::message::RunLimit::Steps]
    );
    let table = ArenaFull::Table {
        table: ArenaTable::Nodes,
        entries: 7,
    };
    for (resource, met) in [
        (
            Resource::Steps,
            r#"{"bytes":9,"limit":"steps","steps":5,"stood_at":8}"#,
        ),
        (
            Resource::Stack,
            r#"{"bytes":9,"limit":"stack","steps":5,"stood_at":8}"#,
        ),
        (
            Resource::Toil,
            r#"{"bytes":9,"limit":"toil","steps":5,"stood_at":8}"#,
        ),
        (
            Resource::StoreBytes,
            r#"{"bytes":9,"limit":"memory-limit","steps":5,"stood_at":8}"#,
        ),
        (
            Resource::Rows,
            r#"{"bytes":9,"limit":"rows","steps":5,"stood_at":8}"#,
        ),
        // (a figure that a limit does not have is null)
        (
            Resource::Ids,
            r#"{"bytes":null,"limit":"ids","steps":5,"stood_at":8}"#,
        ),
        (
            Resource::Memory,
            r#"{"bytes":9,"limit":"memory","steps":5,"stood_at":null}"#,
        ),
        (
            Resource::TermArena(table),
            r#"{"arena":"table-full","bytes":null,"entries":7,"limit":"term-arena","steps":5,"stood_at":8,"table":"nodes"}"#,
        ),
        (
            Resource::TermArena(ArenaFull::Commit),
            r#"{"arena":"not-committed","bytes":null,"limit":"term-arena","steps":5,"stood_at":8}"#,
        ),
        (
            Resource::TermArena(ArenaFull::IdSpace),
            r#"{"arena":"ids-spent","bytes":null,"limit":"term-arena","steps":5,"stood_at":8}"#,
        ),
        (
            Resource::TermArena(ArenaFull::ScratchIds),
            r#"{"arena":"scratch-ids-spent","bytes":null,"limit":"term-arena","steps":5,"stood_at":8}"#,
        ),
    ] {
        let e = of(resource);
        assert_eq!(
            matter_of(&e),
            format!(r#"{{"code":"building-projection-functions-met-a-limit","met":{met}}}"#)
        );
        // (the sentence speaks of raising a limit only where whoever runs antt may set it; toil is allowed by the step)
        let raising: Vec<_> = e.message.raising().collect();
        match resource {
            Resource::Steps | Resource::Toil => {
                assert_eq!(raising, [crate::message::RunLimit::Steps])
            }
            Resource::StoreBytes => assert_eq!(raising, [crate::message::RunLimit::Memory]),
            _ => assert!(raising.is_empty(), "{resource:?}: {raising:?}"),
        }
    }
    // (920 fields, after more and more numbers: the projection functions are the first thing for which the arena has no room)
    // (each stands on the one before it, so that no two share their nodes)
    let number = |k: usize| {
        let before = k.checked_sub(1).map_or("z".into(), |k| format!("n{k}"));
        format!("{}{before}{}", "s (".repeat(300), ")".repeat(300))
    };
    let fields: String = (0..920).map(|k| format!("  a{k} : N\n")).collect();
    let (kind, limit, matter) = antt_terms::with_large_stack(move |stack| {
        let limits = antt_terms::store::Limits::on(stack)
            .with_arena(antt_terms::syntax::ArenaCapacity::with_nodes(1 << 16));
        let refused = (170..216).step_by(4).find_map(|numbers| {
            let numbers: String = (0..numbers)
                .map(|k| format!("abbrev n{k} : N\nn{k} = {}\n\n", number(k)))
                .collect();
            let text = format!(
                "data N : Type 0 where\n  z : N\n  s : N → N\n\n{numbers}record B : Type 0 where\n{fields}"
            );
            let options = crate::session::CheckOptions::under(limits);
            let c = crate::session::check_file_with(&text, options);
            let e = (c.decls.iter().find(|d| d.name == "B")?.errors.first())?;
            Some((e.kind.clone(), e.limit, matter_of(e)))
        });
        refused.expect("refused")
    });
    assert_eq!(
        (kind, limit),
        (
            crate::elab::error::ElabErrorKind::KernelRejected(antt_terms::ErrorKind::ResourceLimit),
            Some(crate::elab::error::Limit::Arena)
        )
    );
    let matter: serde_json::Value = serde_json::from_str(&matter).expect("JSON");
    assert_eq!(matter["code"], "building-projection-functions-met-a-limit");
    assert_eq!(
        (&matter["met"]["limit"], &matter["met"]["arena"]),
        (
            &serde_json::json!("term-arena"),
            &serde_json::json!("table-full")
        ),
        "{matter}"
    );
    assert_eq!(
        (
            &matter["met"]["stood_at"],
            &matter["met"]["bytes"],
            &matter["met"]["table"]
        ),
        (
            &serde_json::json!(1 << 16),
            &serde_json::Value::Null,
            &serde_json::json!("nodes")
        ),
        "{matter}"
    );
}

/// What is refused, for no fault of antt's, of the definitions that antt makes for a declaration: a derived definition that met a limit (swept over the limits), a declaration that was still
/// being read for them, and one at too large a level.
/// (A record's projection functions: `a_limit_met_while_projection_functions_are_built_has_its_data`.) The data, and each sentence whole
/// up to what the kernel, or the code that builds the definition, said.
#[test]
fn a_generated_definition_that_the_kernel_refuses_has_its_data() {
    let text = "data N : Type 0 where\n  z : N\n  s : N → N\n";
    let found: std::collections::BTreeSet<(String, String)> =
        antt_terms::with_large_stack(move |stack| {
            (1..900)
                .step_by(3)
                .flat_map(|steps| {
                    let limits = antt_terms::store::Limits::on(stack).with_max_steps(steps);
                    let opts = crate::session::CheckOptions::under(limits);
                    let c = crate::session::check_file_with(text, opts);
                    let errors = c.decls.iter().flat_map(|d| d.errors.iter());
                    errors
                        .filter(|e| {
                            e.words()
                                .contains("generated from this declaration was refused")
                        })
                        .map(|e| {
                            assert_eq!(e.limit, Some(crate::elab::error::Limit::Steps));
                            assert_eq!(
                                e.message.raising().collect::<Vec<_>>(),
                                [crate::message::RunLimit::Steps]
                            );
                            let words = e.words();
                            // (what follows is the kernel's sentence, or that of the code which builds the definition)
                            let so_far = words.find("will not elaborate").expect("both say so");
                            let colon = words[so_far..].find(": ").expect("a sentence follows");
                            let (head, said) = words.split_at(so_far + colon);
                            assert!(said.contains("limit"), "{words}");
                            (matter_of(e), head.to_string())
                        })
                        .collect::<Vec<_>>()
                })
                .collect()
        });
    let derived = |name: &str| {
        (
            format!(
                r#"{{"code":"derived-definition-met-a-limit","definition":{{"module":"scratch.T","spelled":"{name}","whole":"scratch.T.{name}"}},"limit":"steps","sentence":{{"not_yet_data":"sentence-of-the-kernel"}}}}"#
            ),
            format!(
                "the definition `{name}` generated from this declaration was refused — the type and its constructors are admitted, but nothing is derived for it (no congruences, `NoConfusion` or `Below`), so matches that need injectivity or disjointness of its constructors, and structural calls more than one constructor deep, will not elaborate"
            ),
        )
    };
    assert!(found.contains(&derived("N.NoConfusion")), "{found:#?}");
    // (a declaration that was still being read for its derived definitions: no definition is named, since none was begun)
    let read = format!(
        "{text}\ndata P : N → Type 0 where\n  p : (n : N) → P n\n\
             abbrev add : N → N → N\nadd z n = n\nadd (s m) n = s (add m n)\n\
             abbrev dbl : N → N\ndbl z = z\ndbl (s n) = s (s (dbl n))\n\
             abbrev big : N\nbig = dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (s z))))))))\n\
             abbrev Q : N → Type 0\nQ n = P (add big n)\n\
             data D : Type 0 where\n  c : (n : N) → Q n → D\n"
    );
    let e = antt_terms::with_large_stack(move |stack| {
        let limits = antt_terms::store::Limits::on(stack).with_max_steps(1_750);
        let opts = crate::session::CheckOptions::under(limits);
        let c = crate::session::check_file_with(&read, opts);
        c.decls.last().expect("D").errors[0].clone()
    });
    assert_eq!(
        (e.kind.name().as_str(), e.limit),
        ("ResourceLimit", Some(crate::elab::error::Limit::Steps))
    );
    assert_eq!(
        e.message.raising().collect::<Vec<_>>(),
        [crate::message::RunLimit::Steps]
    );
    assert!(
        e.words().starts_with("the definitions that are generated from this declaration were refused before any was built — the type and its constructors are admitted, but nothing is derived for it (no congruences, `NoConfusion` or `Below`), so matches that need injectivity or disjointness of its constructors, and structural calls more than one constructor deep, will not elaborate: stopped at the step limit (1750 steps a task, "),
        "{}",
        e.words()
    );
    assert_eq!(
        matter_of(&e),
        r#"{"code":"preparing-the-derived-definitions-met-a-limit","limit":"steps","sentence":{"not_yet_data":"sentence-of-the-kernel"},"sorts":[{"module":"scratch.T","spelled":"D","whole":"scratch.T.D"}]}"#
    );
    // (at the largest level: the derived definitions stand a level above the type)
    let text = "data E : Type 16777216 where\n  ez : E\n  es : E → E\n";
    let e = super::matter_decl::first_error(text).expect("refused");
    assert_eq!(
        e.kind,
        crate::elab::error::ElabErrorKind::KernelRejected(antt_terms::ErrorKind::LevelTooLarge)
    );
    assert_eq!((e.limit, e.message.raising().count()), (None, 0));
    assert!(
        e.words()
            .starts_with(&format!("{}: ", derived("E.NoConfusion").1)),
        "{}",
        e.words()
    );
    assert_eq!(
        matter_of(&e),
        r#"{"code":"derived-definition-at-too-large-a-level","definition":{"module":"scratch.T","spelled":"E.NoConfusion","whole":"scratch.T.E.NoConfusion"},"sentence":{"not_yet_data":"sentence-of-the-kernel"}}"#
    );
}

/// A declaration whose own elaboration met a limit: the frame of its data by a text, swept over some limits: the limit's figures, the place, the six shares, which add up to the task's steps, and
/// the comparison that it stopped in, which is not data yet.
#[test]
fn an_elaboration_that_met_a_limit_has_its_data() {
    // (`big` is 1024 in unary: to tell `P big` from `P (s big)` walks both numerals)
    let text = "data N : Type 0 where\n  z : N\n  s : N → N\n\n\
                abbrev dbl : N → N\ndbl z = z\ndbl (s n) = s (s (dbl n))\n\n\
                abbrev big : N\nbig = dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (dbl (s z))))))))))\n\n\
                data P : N → Type 0 where\n  mk : (n : N) → P n\n\n\
                abbrev have : P big\nhave = mk big\n\nabbrev bad : P (s big)\nbad = have\n";
    let found: Vec<(u64, crate::elab::error::ElabError)> =
        antt_terms::with_large_stack(move |stack| {
            (200..1_500)
                .step_by(100)
                .filter_map(|steps| {
                    let limits = antt_terms::store::Limits::on(stack).with_max_steps(steps);
                    let c = crate::session::check_file_with(
                        text,
                        crate::session::CheckOptions::under(limits),
                    );
                    let bad = c.decls.iter().find(|d| d.name == "bad")?;
                    let e = bad.errors.first()?;
                    let said = e.words();
                    (said.starts_with("in its elaboration")
                        || said.starts_with("in the kernel's check of it"))
                    .then(|| (steps, e.clone()))
                })
                .collect()
        });
    assert!(
        !found.is_empty(),
        "no sampled limit stops that declaration's elaboration"
    );
    let mut compared = 0;
    for (steps, e) in found {
        assert_eq!(
            (&e.kind, e.limit),
            (
                &crate::elab::error::ElabErrorKind::KernelRejected(
                    antt_terms::ErrorKind::ResourceLimit
                ),
                Some(crate::elab::error::Limit::Steps)
            )
        );
        let matter: serde_json::Value = serde_json::from_str(&matter_of(&e)).expect("JSON");
        assert_eq!(matter["code"], "elaboration-met-a-limit");
        assert_eq!(
            (&matter["met"]["limit"], &matter["met"]["stood_at"]),
            (&serde_json::json!("steps"), &serde_json::json!(steps))
        );
        let stopped = &matter["stopped"];
        // (those of the run that left the comparison to the kernel, and of the run that says where)
        let count = |steps: &serde_json::Value| steps.as_u64().expect("a count of steps");
        assert!(
            count(&stopped["steps"]) <= 2 * count(&matter["met"]["steps"]),
            "{matter}"
        );
        // (the place: the body, `have`; its end is a place by itself. `matter_of` writes no place, so once more with the bytes)
        let mut with_places = serde_json::json!({});
        crate::report::matter_json(&mut with_places, &e.message, &|at| {
            serde_json::json!([at.start, at.end])
        });
        let body = text.rfind("have").expect("the body") as u32;
        assert_eq!(
            with_places["matter"]["stopped"]["at"],
            serde_json::json!({ "from": [body, body + 4], "to": [body + 4, body + 4] }),
            "{}",
            e.words()
        );
        let shares = stopped["phases"].as_array().expect("a list");
        let kinds: Vec<&str> = shares
            .iter()
            .filter_map(|share| share["phase"]["form"].as_str())
            .collect();
        assert_eq!(
            kinds,
            [
                "signature",
                "terms",
                "unification",
                "clauses",
                "confirmation",
                "zonking"
            ]
        );
        assert_eq!(
            shares
                .iter()
                .filter_map(|share| share["steps"].as_u64())
                .sum::<u64>(),
            stopped["steps"].as_u64().expect("a count")
        );
        assert!(stopped["deciding"].is_null(), "{matter}");
        // (the two types are shown where a second run could reach the comparison)
        let shown = e
            .words()
            .contains(" — it stopped while comparing two types");
        assert_eq!(
            stopped["compared"],
            match shown {
                true =>
                    serde_json::json!({ "not_yet_data": "the-comparison-that-a-limit-stopped" }),
                false => serde_json::Value::Null,
            }
        );
        compared += usize::from(shown);
    }
    assert!(compared > 0, "no sampled limit shows the two types");
}

/// The rest of such a finding's data, which the sweep above takes for granted: one refusal of each kind, whole.
#[test]
fn a_refusal_whose_printing_met_a_limit_has_all_its_fields() {
    use crate::matter::clauses::{Former, PrintingMetALimit};
    use crate::matter::{Matter, boundary_mismatch, type_mismatch};
    let cut_short = || {
        let met = antt_terms::store::ResourceLimitExceeded {
            resource: antt_terms::store::Resource::StoreBytes,
            bytes: 9,
            limit: 8,
            steps: 5,
        };
        Box::new(PrintingMetALimit {
            failed_within: 7,
            met: met.into(),
        })
    };
    let json = |matter: Matter| {
        let e = crate::elab::error::ElabError::of(crate::span::Span::new(0, 0), matter);
        // (a limit of memory is spoken of as one to raise too)
        let raising: Vec<_> = e.message.raising().collect();
        assert_eq!(raising, [crate::message::RunLimit::Memory]);
        matter_of(&e)
    };
    let cut = r#""cut_short":{"failed_within":7,"met":{"bytes":9,"limit":"memory-limit","steps":5,"stood_at":8}}"#;
    assert_eq!(
        json(
            type_mismatch::Finding::PrintingTheTwoTypesMetALimit {
                cut_short: cut_short()
            }
            .into()
        ),
        format!(r#"{{"code":"printing-the-two-types-met-a-limit",{cut}}}"#)
    );
    let face = crate::matter::ShownTerm::NotWritten(crate::matter::NotWritten::TooManySteps);
    assert_eq!(
        json(
            boundary_mismatch::Finding::PrintingTheTwoValuesMetALimit {
                face,
                compared: boundary_mismatch::ComparedOnAFace::PartAndAnEarlierPart {
                    former: Former::PartialElement,
                },
                cut_short: cut_short(),
            }
            .into()
        ),
        format!(
            r#"{{"code":"printing-the-two-values-met-a-limit","compared":{{"form":"part-and-an-earlier-part","former":{{"form":"partial-element"}}}},{cut},"face":{{"not_written":"too-many-steps"}}}}"#
        )
    );
}
