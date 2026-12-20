// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! What tests/schedule_oracle.rs and tests/walks_oracle.rs compare of two runs, and how.
#![allow(dead_code)]

use antt_text::digest::HashedAsStored as _;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[path = "../../../antt-elab/tests/common/internal.rs"]
pub mod internal;

/// A list of things by name, each with what is compared of it.
pub type Named = Vec<(String, String)>;

/// What one run showed of one library.
pub struct Seen {
    pub library: String,
    /// per module in the order reported: where it came from, what the run made of its checked file,
    /// its place, how it stopped, which leaves of its `use` lines nothing uses, what else its header is warned of, and
    /// every field of every declaration's report but the two wall-clock counters, a declaration a line
    pub modules: Named,
    /// the same without what says where a module or a declaration came from, of the modules this
    /// run elaborated from source
    pub verdicts: Named,
    /// definitions, then data declarations, then records, each kind in installation order
    pub items: Named,
    /// per definition, in the same order: how it came in (checked, assumed, on trust) and what its
    /// check read
    pub ledger: Named,
    /// what no kernel of the run has checked
    pub on_trust: Vec<String>,
    /// what else the session says of the run as a whole
    pub session: String,
    /// the run's verdict and its list of axioms, by their whole names ([`antt_elab::session::LibraryChecked::axioms`]). They go by the reports
    /// alone, so they are to be the same whatever a run elaborated, loaded or left unopened
    pub rests_on: String,
    /// how many ids the kernel has issued to definitions, data declarations and records, counting the ids
    /// that hold no item (a refused candidate or a withdrawn item uses one up). A module that is loaded
    /// takes no id for the candidates that were refused when it was elaborated
    pub ids: [usize; 3],
    /// how many modules the run wrote to the cache whole, and how many it loaded from it, whole or in part. (A file in part may serve its module's readers alone, and is then never loaded
    /// for the module.)
    pub cached: usize,
    pub loaded: usize,
}

pub fn seen(library: &str, t: &antt_elab::session::LibraryChecked) -> Seen {
    use antt_elab::session::ModuleOrigin;
    let spell = |m: &antt_elab::session::ModuleReport, provenance: bool| {
        let decls: Vec<String> = (m.decls.iter())
            .map(|d| {
                let mut d = d.clone();
                (d.counters.elab_micros, d.counters.kernel_micros) = (0, 0);
                if !provenance {
                    d.reused = false;
                    d.record = antt_elab::session::RecordUse::NotAsked;
                }
                format!("{d:?}")
            })
            .collect();
        let origin = if provenance {
            format!(
                "{:?} {:?} {:?} {:?} {:?}",
                m.origin, m.checked_file, m.file, m.path, m.library
            )
        } else {
            String::new()
        };
        format!(
            "{origin} stopped {:?} unused {:?} warned of {:?}\n{}",
            m.stopped,
            m.unused,
            m.header_warnings,
            decls.join("\n")
        )
    };
    let g = &t.globals;
    // (By name: an id is one session's own number, and a candidate that the kernel refused still
    // uses one up. So where one run elaborates a module and the kernel refuses a first try in it,
    // and another run loads that module from what a copy handed back, every later item has a
    // different id in the two runs. Names are unique in a session. A data declaration goes by its
    // first sort, as the kernel's traces name it.)
    let named = |r: &antt_terms::globals::ItemRef| {
        use antt_terms::globals::ItemRef;
        match *r {
            ItemRef::Def(d) => format!("definition {}", g.def(d).expect("held").name),
            ItemRef::Data(d) => format!("data {}", g.data(d).expect("held").sorts[0].name),
            ItemRef::Record(r) => format!("record {}", g.record(r).expect("held").name),
        }
    };
    // (Sorted by those names: the kernel keeps the list by id.)
    let mentioned = |d: &antt_terms::globals::Def| {
        let mut names: Vec<String> = d.mentions.iter().map(named).collect();
        names.sort();
        names
    };
    let mut items: Named = Vec::new();
    // (one whose body was left in its file is like an item that was)
    let whole = |d: &&antt_terms::globals::Def| d.body != antt_terms::globals::DefBody::Withheld;
    items.extend(g.defs().iter().flatten().filter(whole).map(|d| {
        (
            format!("definition {}", d.name),
            format!(
                "iface {} body {} levels {} mentions {:?}",
                g.iface_hash(g.lookup(&d.name).expect("held"))
                    .expect("held")
                    .to_hex(),
                g.body_hash(g.lookup(&d.name).expect("held"))
                    .expect("held")
                    .to_hex(),
                d.level_params,
                mentioned(d)
            ),
        )
    }));
    // (A read goes by its name too, with its kind and what a cache would keep beside it: the hash of what was
    // read, or the rank.)
    let read = |r: &antt_terms::trace::Read| {
        use antt_terms::globals::ItemRef;
        use antt_terms::trace::ReadKind;
        let kept = match (r.item(), r.kind) {
            (ItemRef::Def(d), ReadKind::Rank) => {
                // (the module's number: within a module only the order counts, which the files hold)
                (g.def(d)).map(|d| antt_text::digest::unfold_rank_read(d.unfold_rank >> 64))
            }
            (ItemRef::Def(d), ReadKind::Body) => g.body_hash(d),
            (ItemRef::Def(d), _) => g.iface_hash(d),
            (ItemRef::Data(x), _) => g.data_hash(x),
            (ItemRef::Record(x), _) => g.record_hash(x),
        };
        let name = g.items().name_of(r.item());
        format!("{name:?} {:?} {:?}", r.kind, kept.expect("held"))
    };
    let ledger = (g.defs().iter().flatten())
        .map(|d| {
            let reads: std::collections::BTreeSet<String> =
                d.trace.reads.iter().map(read).collect();
            let came = format!("{:?} reads {reads:?}", d.admission);
            (d.name.to_string(), came)
        })
        .collect();
    let mut trust = t.globals.trust_report();
    let on_trust = std::mem::take(&mut trust.on_trust);
    // (it goes by admission, and modules that are walked side by side come in in another order)
    trust.assumed.sort();
    trust.withheld.sort();
    trust.native_answers.sort_by(|a, b| a.item.cmp(&b.item));
    items.extend(g.datas().iter().flatten().map(|d| {
        let sorts: Vec<&str> = d.sorts.iter().map(|s| &*s.name).collect();
        (
            format!("data {}", sorts.join(" | ")),
            format!("hash {}", g.data_hash(d.id).expect("held").to_hex()),
        )
    }));
    items.extend((g.records().iter().flatten()).map(|r| {
        (
            format!("record {}", r.name),
            format!("hash {}", g.record_hash(r.id).expect("held").to_hex()),
        )
    }));
    let count =
        |f: &dyn Fn(&ModuleOrigin) -> bool| t.modules.iter().filter(|m| f(&m.origin)).count();
    Seen {
        library: library.to_string(),
        modules: (t.modules.iter())
            .map(|m| (m.name.clone(), spell(m, true)))
            .collect(),
        verdicts: (t.modules.iter())
            .filter(|m| m.origin.taken_from_its_file().is_none())
            .map(|m| (m.name.clone(), spell(m, false)))
            .collect(),
        items,
        ledger,
        on_trust: on_trust.iter().map(|name| name.to_string()).collect(),
        session: format!(
            "sources parsed {}; packs unwritten {:?}; unusable {:?}; trust, but for what is on trust {trust:?}",
            t.sources_parsed, t.packs_unwritten, t.unusable
        ),
        rests_on: format!(
            "verdict {}; axioms {:?}; rested on {:?}",
            antt_elab::session::Verdict::of_file(&[], None, &t.modules).name(),
            (t.axioms().iter().map(|a| a.whole_name())).collect::<Vec<_>>(),
            t.axioms_rested_on()
        ),
        ids: [g.defs().len(), g.datas().len(), g.records().len()],
        cached: count(&|o| matches!(o, ModuleOrigin::SourceCached)),
        loaded: count(&|o| o.taken_from_its_file().is_some()),
    }
}

/// `s` without what the session holds: for a run whose caller wants nothing of the session (`CheckOptions::session_wanted`). What such a session holds of a cached module
/// goes by what was asked for, and by whether modules were walked on threads.
pub fn but_for_the_session(mut s: Seen) -> Seen {
    (s.items, s.ledger, s.on_trust, s.ids) = (Vec::new(), Vec::new(), Vec::new(), [0; 3]);
    s
}

/// Every file under `dir`, by its path from there, with its bytes.
pub fn files_of(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    assert!(
        dir.is_dir(),
        "the run wrote no cache directory at {}",
        dir.display()
    );
    let mut out = BTreeMap::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).unwrap_or_else(|e| panic!("{}: {e}", d.display())) {
            let p = e.unwrap_or_else(|e| panic!("{}: {e}", d.display())).path();
            if p.is_dir() {
                dirs.push(p);
            } else {
                let name = p
                    .strip_prefix(dir)
                    .expect("under dir")
                    .display()
                    .to_string()
                    // (named with `/` on every platform: the callers tell `records/…` from the rest by it)
                    .replace('\\', "/");
                let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                out.insert(name, bytes);
            }
        }
    }
    out
}

/// Two texts from a little before the first place they differ, cut short.
pub fn from_the_difference<'a>(a: &'a str, b: &'a str) -> (String, String) {
    let same = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let cut = |s: &str| -> String { s.chars().skip(same.saturating_sub(60)).take(240).collect() };
    (cut(a), cut(b))
}

/// The first place two lists differ, in words (`a` is the reference's); `None` if they are the same.
pub fn first_difference(
    what: &str,
    a: &[(String, String)],
    b: &[(String, String)],
) -> Option<String> {
    let order = (a.iter().zip(b)).find(|((an, _), (bn, _))| an != bn);
    if let Some(((an, _), (bn, _))) = order {
        return Some(format!(
            "where the reference has {what} {an} this run has {bn}"
        ));
    }
    if a.len() != b.len() {
        let (longer, whose) = if a.len() > b.len() {
            (a, "only the reference has")
        } else {
            (b, "only this run has")
        };
        let extra = &longer[a.len().min(b.len())].0;
        return Some(format!(
            "{} {what}(s) against {}: {whose} {extra}",
            a.len(),
            b.len()
        ));
    }
    (a.iter().zip(b)).find_map(|((name, at), (_, bt))| {
        if at == bt {
            return None;
        }
        let line = (at.lines().zip(bt.lines())).find(|(x, y)| x != y);
        Some(match line {
            Some((x, y)) => {
                let (x, y) = from_the_difference(x, y);
                format!("{what} {name}:\n    reference: …{x}…\n    this run:  …{y}…")
            }
            None => format!("{what} {name}: one of the two says more at its end"),
        })
    })
}

pub fn compare_files(
    a: &BTreeMap<String, Vec<u8>>,
    b: &BTreeMap<String, Vec<u8>>,
) -> Option<String> {
    let only = |x: &BTreeMap<String, Vec<u8>>, y: &BTreeMap<String, Vec<u8>>| {
        let v: Vec<&str> = (x.keys().filter(|n| !y.contains_key(*n)))
            .take(3)
            .map(String::as_str)
            .collect();
        v.join(", ")
    };
    if !a.keys().eq(b.keys()) {
        return Some(format!(
            "the cache directories hold other files: {} against {} (only the reference's: {}; only this run's: {})",
            a.len(),
            b.len(),
            only(a, b),
            only(b, a)
        ));
    }
    (a.iter().zip(b.values()))
        .find(|((_, x), y)| x != y)
        .map(|((n, _), _)| format!("the cache file {n} has other bytes"))
}

/// The libraries of the project at `root` whose sources lie under `root`. (One that the project file
/// lists from another tree, a dependency, is compared under its own tree.)
pub fn own_libraries(root: &Path, project: &antt_elab::project::Project) -> Vec<usize> {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    (0..project.libraries.len())
        .filter(|&lib| {
            canon(project.libraries[lib].src().expect("a library of files"))
                .starts_with(canon(root))
        })
        .collect()
}

/// EVERY field is named, so that a new one (a thread count for elaboration, say) does not compile
/// until someone has decided what this oracle does with it.
pub fn options(
    stack: antt_terms::StackBudget,
    cache: Option<(&Path, usize)>,
    allow_holes: bool,
) -> antt_elab::session::CheckOptions {
    antt_elab::session::CheckOptions {
        record_info: false,
        implicits_shown: false,
        no_advice: false,
        for_a_report: false,
        folds: None,
        heads: None,
        parts_of_the_goal: Vec::new(),
        whole_types: None,
        types_within: None,
        computed_types: false,
        normal_form_of: None,
        limits: antt_terms::store::Limits::on(stack),
        allow_holes,
        natives: Default::default(),
        cache: cache.map(|(dir, threads)| antt_elab::session::Cache {
            dir: dir.to_path_buf(),
            // (this field counts the threads BESIDE the calling one: `-j N` gives it N - 1)
            threads: threads - 1,
        }),
        cache_below: Vec::new(),
        passes: Vec::new(),
        carry: None,
        item_encoder: Default::default(),
        axioms: Default::default(),
        session_wanted: true,
        by_statement: true,
        keeps_records: |_, _| true,
        keeps_files: |_| true,
        shows_goals: |_, _| true,
        lists_tactics: |_| false,
        interfaces: Default::default(),
        // (nobody listens; that a listener moves nothing of what is seen here: antt-elab's `tests::progress`, and a case of walks_oracle.rs)
        progress: None,
        places: None,
        kernel: None,
    }
}

/// antt's root directory.
pub fn antt_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The fixture libraries (some have rejected declarations and holes).
pub fn fixture_libraries() -> Vec<PathBuf> {
    let fixtures = antt_root().join("fixtures/surface/libraries");
    let mut trees: Vec<_> = std::fs::read_dir(&fixtures)
        .unwrap_or_else(|e| panic!("{}: {e}", fixtures.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(antt_elab::project::PROJECT_FILE).exists())
        .collect();
    trees.sort();
    assert!(
        trees.len() >= 5,
        "only {} fixture libraries under {}: have they moved?",
        trees.len(),
        fixtures.display()
    );
    trees
}

/// A project of two libraries, written under the temporary directory afresh: errors in several
/// modules of the one, of several kinds, with admitted modules beside, below and above them; and a
/// second library that depends on the first. In modules P and Q of the first the kernel refuses
/// candidates, and each refusal uses up an id ([`Seen::ids`]).
pub fn project_with_errors(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("antt-errors-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for dir in ["src/N", "src-u"] {
        std::fs::create_dir_all(root.join(dir)).expect("a directory");
    }
    let project = r#"{ "name": "u", "src": "src-u", "mounts": { "t": "src" } }"#;
    crate::common::lay_project(&root, project);
    for (module, text) in [
        (
            "A",
            "pub data Empty : Type 0 where\n\npub data Unit : Type 0 where\n  tt : Unit\n\npub data Bool : Type 0 where\n  true false : Bool\n\nabbrev pub not : Bool → Bool\nnot true = false\nnot false = true\n",
        ),
        // (a false statement beside a true one)
        (
            "B",
            "from t.A use Bool, true, false, not\n\nabbrev pub good : Bool\ngood = not true\n\nabbrev pub bad : Id Bool true false\nbad = refl\n",
        ),
        (
            "C",
            "from t.A use Unit, tt\n\nabbrev pub c : Unit\nc = tt\n",
        ),
        // (rests on what was not admitted)
        (
            "D",
            "from t.A use Bool, true, false\nfrom t.B use good, bad\n\nabbrev pub d1 : Bool\nd1 = good\n\nabbrev pub d2 : Id Bool true false\nd2 = bad\n",
        ),
        // (ill typed; a name that is not in scope)
        (
            "E",
            "from t.A use Unit, Empty\nfrom t.C use c\n\nabbrev pub e1 : Unit\ne1 = c\n\nabbrev pub e2 : Empty\ne2 = c\n\nabbrev pub e3 : Unit\ne3 = nowhere\n",
        ),
        (
            "F",
            "from t.A use Bool, Unit\nfrom t.D use d1\nfrom t.E use e1\n\nabbrev pub f1 : Bool\nf1 = d1\n\nabbrev pub f2 : Unit\nf2 = e1\n",
        ),
        // (does not parse, and who imports it)
        ("G", "from t.A use Unit;\n\npub g : Unit\n"),
        (
            "H",
            "from t.A use Unit, tt\nfrom t.G use g\n\nabbrev pub h : Unit\nh = tt\n",
        ),
        (
            "I",
            "from t.C use c\nfrom t.A use Unit\n\nabbrev pub i : Unit\ni = c\n",
        ),
        // (a hole under a binder spelled like a module that stands in the session, unreached)
        ("J", "abbrev j : (A : Type 0) → A → A\nj A x = ?\n"),
        // (and like one of which it reaches only a part that has no item)
        (
            "N",
            "from t.A use Unit, tt\n\nabbrev pub n : Unit\nn = tt\n",
        ),
        ("N/S", "from t.A use Unit\n"),
        (
            "X",
            "use t.N.S\n\nabbrev pub x : (N : Type 0) → N → N\nx N a = ?\n",
        ),
        // (two fields too large for their universes: the elaborator leaves that to the kernel, which
        // refuses both declarations)
        (
            "P",
            "data Wrap : Type 0 where\n  wrap : Type 0 → Wrap\n\nrecord Big : Type 0 where\n  big : Type 0\n\npub data Later : Type 0 where\n  later : Later\n",
        ),
        // (all admitted. The elaborator's first candidate for `q` has a copy of the `hcom` under i = 0,
        // where its i = 1 tube can never hold and the kernel accepts only `[]`. The kernel refuses it,
        // spending an id: the only definition that it refuses in this project. The second has `[]` there)
        (
            "Q",
            "abbrev Path : (A : Type 0) → A → A → Type 0\nPath A a b = (j : 𝕀) → A [ j = 0 ↦ a | j = 1 ↦ b ]\n\nabbrev g : (A : Type 0) (i : 𝕀) {x : A} → (Path A x x → [ i = 0 ] → A) → Path A x x → A\ng A i f y = y 0\n\nabbrev pub q : (A : Type 0) (a : A) (i : 𝕀) → A\nq A a i = g A i (λ p. p 0) (λ j. hcom 0 1 a [ i = 0 ↦ z. a | i = 1 ↦ z. a ])\n",
        ),
        // (uses items of P and Q, so that a term mentions items admitted after the refused candidates)
        (
            "R",
            "from t.P use Later, later\nfrom t.Q use q\n\nabbrev pub r : (i : 𝕀) → Later\nr i = q Later later i\n",
        ),
        // (the second library)
        (
            "-u/K",
            "from t.A use Unit\nfrom t.C use c\n\nabbrev pub k : Unit\nk = c\n",
        ),
        (
            "-u/L",
            "from t.A use Bool\nfrom t.B use good\nfrom u.K use k\n\nabbrev pub l : Bool\nl = good\n",
        ),
    ] {
        let file = match module.strip_prefix("-u/") {
            Some(module) => format!("src-u/{module}.antt"),
            None => format!("src/{module}.antt"),
        };
        // (with the `mod` line that makes it a module, from each library's root down)
        crate::common::write(root.join(file), text).expect("written");
    }
    root
}
