// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! Parts (`crate::carried`): three libraries, each under a plug-in's root and
//! each checked by a step of its own. `Bb` stands over `Aa`, and `Cc` over `Bb`. The step for `Cc` is handed what the step for
//! `Bb` wrote, and nothing of `Aa`.

use super::below::archive;
use super::nm;
use crate::build::Lhs;
use crate::fmt::FmtScope;
use crate::hash::Map;
use crate::names::NameTable;
use crate::plugin::{
    Bracket, BuiltModule, Filling, Plugin, PluginModule, Plugins, Refusal, Scope, WithPlugins,
};
use crate::session::{
    Below, Cache, CheckOptions, FileBelow, LibraryChecked, MemoryModules, ModuleOrigin, Own,
    check_modules,
};
use crate::span::Span;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A library of texts under a plug-in's root. With no texts: a library that the step is not handed.
struct Texts {
    root: &'static str,
    modules: Vec<(&'static str, String)>,
    /// whether a module named `Secret` is stated as a child. (It is always made for whoever has its whole name.)
    secret_stated: bool,
    /// [`Plugin::stands_below`]
    stands_below: bool,
    /// whether a filled definition takes `other` for its body, though its text is the same
    turns: bool,
    /// [`PluginModule::keeps_its_imports`]
    keeps: bool,
    /// what happens elsewhere when the first module is asked for
    meanwhile: std::sync::Mutex<Option<(Meanwhile, PathBuf)>>,
}

/// What another process does in a test's room.
type Meanwhile = fn(&Room);

fn happens(it: Meanwhile, room: PathBuf) {
    it(&std::mem::ManuallyDrop::new(Room(room)));
}

impl Plugin for Texts {
    fn root(&self) -> &str {
        self.root
    }
    fn describe(&self) -> String {
        format!("texts under {}", self.root)
    }
    fn at_hand(&self) -> bool {
        !self.modules.is_empty()
    }
    fn stands_below(&self) -> bool {
        self.stands_below
    }
    fn module(&self, name: &str) -> Result<PluginModule, String> {
        let meanwhile = self.meanwhile.lock().expect("no panic").take();
        (meanwhile.into_iter()).for_each(|(it, room)| happens(it, room));
        let text = (self.modules.iter()).find(|(n, text)| *n == name && text != A_CHILD_ALONE);
        let (_, text) = text.ok_or(format!("no module {name}"))?;
        // (a text that is not filled is the resolver's to give: `step` puts it there)
        let built = match Filled::read(text) {
            None => None,
            Some(filled) => Some(BuiltModule {
                stretches: vec![crate::plugin::Stretch::at_the_margin(
                    text.clone(),
                    crate::span::Handle(0),
                )],
                imports: (filled.imports.iter())
                    .map(|module| crate::plugin::BuiltImport {
                        module: module.to_string(),
                        at: crate::span::Handle(1).into(),
                    })
                    .collect(),
                uses: (filled.uses.iter())
                    .map(|path| {
                        crate::plugin::BuiltUse::new(
                            *path,
                            None,
                            false,
                            false,
                            crate::span::Handle(2),
                        )
                    })
                    .collect(),
                reads: (filled.leaf.iter())
                    .flat_map(|leaf| {
                        let at = Span::new(text.len() - leaf.len(), text.len());
                        let stack = antt_terms::StackBudget::UNLIMITED;
                        crate::plugin::use_tree_at(text, at, stack).expect("a tree")
                    })
                    .collect(),
                ..BuiltModule::default()
            }),
        };
        // (a module named `Syn` lends `⟦◌⟧`, and so does one that is filled with a use of it: [`Plugin::build`] below)
        let lends = name.ends_with(".Syn") || text.starts_with(FILLED) && text.contains('⟦');
        Ok(PluginModule {
            built,
            syntax: Vec::from_iter(lends.then(|| "⟦◌⟧".to_string())),
            identity: String::new(),
            keeps_its_imports: self.keeps,
        })
    }
    fn fill<'t>(
        &self,
        own: &str,
        mut m: Filling<'_, 't>,
        mut names: NameTable<'_, 't>,
    ) -> Result<(), Refusal> {
        let text = m.written(0).to_string();
        let filled = Filled::read(&text).expect("it was read so when the module was supplied");
        let at = Span::new(FILLED.len(), FILLED.len() + filled.name.len());
        let id = |m: &mut Filling<'_, 't>, (module, name): (&str, &str)| {
            m.named(module, &nm(name))[0].global
        };
        if self.turns && filled.name == "stops" {
            return Err(Refusal::new(at, "not today"));
        }
        let mut g = m.builder().group(&[], &[]);
        let ty = g.global(id(&mut m, filled.ty), at);
        let late = (filled.name == "picks").then(|| m.named(filled.body.0, &nm("late")));
        let late = late.and_then(|rows| Some(rows.first()?.global));
        let or_late = filled.or.and_then(|module| {
            if filled.name == "behind" {
                behind(m.import(module).and_then(|it| it.as_ref().ok())?, "late")
            } else if filled.name != "asks" {
                let table = m.import(module).and_then(|it| it.as_ref().ok())?;
                table.names.named("late").first().map(|row| row.global)
            } else {
                m.named(module, &nm("late")).first().map(|row| row.global)
            }
        });
        let or_late = or_late.or_else(|| match filled.name {
            "behind_its_own" => behind(&m.exports(), "late"),
            _ => None,
        });
        let body = match late.filter(|late| m.is_admitted(*late)).or(or_late) {
            _ if let Some(from) = text.find('⟦') => {
                let (syntax, drops) = (format!("{own}.{{syntax ⟦◌⟧}}"), filled.name == "drops");
                let leaves = [&*syntax, filled.body.0];
                let scope = crate::session::entry::GuestScope {
                    uses: super::leaves(&leaves[..1 + usize::from(drops)]),
                    ..Default::default()
                };
                match m.term(&mut names, &mut g, Span::new(from, text.len()), &scope) {
                    Err(_) if drops => g.global(id(&mut m, filled.body), at),
                    read => read?,
                }
            }
            Some(late) => g.global(late, at),
            None if self.turns => g.global(id(&mut m, (filled.body.0, "other")), at),
            None if filled.name == "takes" => {
                let name = if m.takes("Aa.Own") == Some(0) {
                    "other"
                } else {
                    "x"
                };
                g.global(id(&mut m, (filled.body.0, name)), at)
            }
            None if filled.name == "applies" => {
                let o = text.find(".other").expect("that body") + 1;
                let mut uses = super::leaves(&["Aa.Own.{o}"]);
                let zero = antt_terms::level::Level::from_summands(0, &[]);
                uses[0].applied = Some((2, crate::ast::Passes::new(vec![zero])));
                let scope = crate::session::entry::GuestScope {
                    uses,
                    ..Default::default()
                };
                let read = m.term(&mut names, &mut g, Span::new(o, o + 1), &scope);
                read.unwrap_or_else(|_| g.global(id(&mut m, filled.body), at))
            }
            // (antt reads the body as a term, under the leaf)
            None if filled.name == "reads" => {
                let (from, to) = (text.find(" = "), text.find(" by "));
                let term = Span::new(from.expect("a body") + 3, to.expect("a leaf"));
                let scope = crate::session::entry::GuestScope {
                    uses: super::leaves(filled.leaf.as_slice()),
                    ..Default::default()
                };
                m.term(&mut names, &mut g, term, &scope)?
            }
            None => g.global(id(&mut m, filled.body), at),
        };
        g.clause(Lhs::Alias, body, Vec::new(), at);
        if filled.name == "shut" {
            g.set_abstract();
        }
        if filled.name == "walks" {
            m.imports();
        }
        let x = names.name(&nm(filled.name), at)?;
        let came = m.submit(&names, &g.function(x, ty)?);
        let admitted = || came.reports[0].status == crate::session::Status::Admitted;
        assert!(filled.name != "doubts" || !admitted());
        Ok(())
    }
    fn children(&self, name: &str) -> Option<Vec<crate::session::Child>> {
        // (of a library that is not at hand nothing is stated, as by Rattle's plug-in for such a crate)
        if self.modules.is_empty() {
            return None;
        }
        // (the children of a module named `Unstated` are left to its header)
        if name.ends_with(".Unstated") {
            return None;
        }
        let open = self.secret_stated;
        let stated =
            (self.modules.iter().map(|(n, _)| *n)).filter(|n| open || !n.ends_with(".Secret"));
        // (a child named `Hid` is private to its parent and the modules below that)
        let mut children = crate::session::Child::among(stated, name);
        for child in &mut children {
            child.public = child.name != "Hid";
        }
        Some(children)
    }
    /// `⟦M x or K y⟧`: the item `x` of `M`, where `M` has that, and else the item `y` of `K`. With `behind` for `or`, `x` is sought in the modules that `M`'s rows denote.
    /// `⟦a else b⟧`: the term `a`, or `b` if antt refuses that.
    fn build<'t>(
        &self,
        at: &Bracket<'_>,
        cx: &mut Scope<'_, '_, 't>,
    ) -> Result<crate::build::Node, Refusal> {
        if let Some((a, b)) = at.text().split_once(" else ") {
            let (from, to) = (at.body.start as usize, at.body.end as usize);
            let first = cx.term(Span::new(from, from + a.len()));
            return first.or_else(|_| cx.term(Span::new(to - b.len(), to)));
        }
        let words: Vec<&str> = at.text().split_whitespace().collect();
        let [module, name, how @ ("or" | "behind"), other, or_name] = words[..] else {
            return Err(Refusal::new(at.whole, "no such use"));
        };
        let found = match how {
            "or" => cx.export(module, &nm(name)).first().copied(),
            _ => cx.exports(module).and_then(|table| behind(&table, name)),
        };
        let item = found.or_else(|| cx.export(other, &nm(or_name)).first().copied());
        let item = item.ok_or_else(|| Refusal::new(at.whole, "neither"))?;
        Ok(cx.group().global(item, at.whole))
    }
    fn format(&self, at: &Bracket<'_>, _: &mut FmtScope<'_>) -> Result<String, Refusal> {
        Err(Refusal::new(at.whole, "no syntax"))
    }
}

/// The item `name` of a module that a row of `table` denotes, or of one further down.
fn behind(table: &crate::scope::ModuleExports, name: &str) -> Option<crate::ast::GlobalId> {
    table.modules.iter().find_map(|row| {
        let here = row.table.names.named(name).first().map(|it| it.global);
        here.or_else(|| behind(&row.table, name))
    })
}

/// A plug-in for the root of a library that the step is not handed, which does not say so: [`Plugin::at_hand`] is as the trait has it.
struct Silent(&'static str);

impl Plugin for Silent {
    fn root(&self) -> &str {
        self.0
    }
    fn describe(&self) -> String {
        format!("nothing under {}", self.0)
    }
    fn module(&self, name: &str) -> Result<PluginModule, String> {
        Err(format!("no module {name}"))
    }
    fn build<'t>(
        &self,
        at: &Bracket<'_>,
        _: &mut Scope<'_, '_, 't>,
    ) -> Result<crate::build::Node, Refusal> {
        Err(Refusal::new(at.whole, "no syntax"))
    }
    fn format(&self, at: &Bracket<'_>, _: &mut FmtScope<'_>) -> Result<String, Refusal> {
        Err(Refusal::new(at.whole, "no syntax"))
    }
}

/// How the text of a module begins that its plug-in fills with groups.
const FILLED: &str = "filled: ";

/// What such a text says, `filled: x : M.T = K.b`: one definition `x` (abstract, if it is called `shut`; if `walks`, the plug-in takes its imports' whole tables; if `picks`, its body is `K.late` where that was admitted), its type the item `T` of the module `M`, its body the item
/// `b` of `K`. The module's stated imports are `M` and `K`. With ` by P.Q` at the end, `K` is not stated, and the leaf `P.Q` is, which leads there.
/// With ` or P` at the end, `P` is stated too, and the body is `P.late` where `P` has that: a definition called `asks` asks for the name, one called `behind` seeks it in the modules
/// that `P`'s rows denote, and any other goes through `P`'s table. With ` uses P`, the module has the line `use P`, and `behind_its_own` seeks `late` behind its own rows.
/// With a bracket at the very end, the body is that use of the module's own syntax. A definition called `drops` has `K.b` for its body if antt refuses the use, and one called `applies` if it refuses `o` of `Aa.Own` at level 0. A module whose definition is called `stops` is refused once the plug-in has turned. One called `doubts` panics if it is admitted.
struct Filled<'s> {
    name: &'s str,
    ty: (&'s str, &'s str),
    body: (&'s str, &'s str),
    imports: Vec<&'s str>,
    leaf: Option<&'s str>,
    or: Option<&'s str>,
    uses: Option<&'s str>,
}

impl<'s> Filled<'s> {
    fn read(text: &'s str) -> Option<Filled<'s>> {
        let text = text.strip_prefix(FILLED)?;
        let text = text.split_once(" ⟦").map_or(text, |it| it.0);
        let (text, uses) = text
            .split_once(" uses ")
            .map_or((text, None), |(t, u)| (t, Some(u)));
        let (text, or) = text
            .split_once(" or ")
            .map_or((text, None), |(t, o)| (t, Some(o)));
        let (text, leaf) = text
            .split_once(" by ")
            .map_or((text, None), |(t, l)| (t, Some(l)));
        let words: Vec<&str> = text.split(' ').collect();
        let [name, ":", ty, "=", body] = words[..] else {
            panic!("a filled module's text: {text}")
        };
        let item = |path: &'s str| path.rsplit_once('.').expect("a module and a name");
        let (ty, body) = (item(ty), item(body));
        let mut imports = vec![ty.0, body.0];
        imports.dedup();
        imports.truncate(if leaf.is_some() { 1 } else { 2 });
        imports.extend(or);
        Some(Filled {
            leaf,
            or,
            uses,
            name,
            ty,
            body,
            imports,
        })
    }
}

mod by_need;
mod linked;
mod record;
mod shown;
mod ties;

/// A folder for one test's directories, removed at the end.
struct Room(PathBuf);

impl Room {
    fn new(tag: &str) -> Room {
        static MADE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "antt-carried-{tag}{}-{}-{}",
            archive::tag(),
            std::process::id(),
            MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("a folder");
        Room(root)
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const AA_NAT: &str = "pub data N : Type 0 where\n  z : N\n  s : N → N\n\nabbrev pub one : N\none = s z\n\nabbrev pub unread : N\nunread = z\n";
const AA_MORE: &str = "from Aa.Nat use N, s, one\n\nabbrev pub two : N\ntwo = s one\n\nabbrev pub idle : N\nidle = one\n";
const BB: &str = "from Aa.Nat use N\nfrom Aa.More use two\n\nabbrev pub three : N\nthree = two\n";
const CC: &str = "from Bb.Top use three\n\nabbrev pub Path : (A : Type 0) → A → A → Type 0\nPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\nabbrev pub same : Path _ three three\nsame = λ i. three\n";

/// A module under no plug-in's root, which every step is handed as a text.
const LIB: &str = "pub data U : Type 0 where\n  u : U\n\nabbrev pub v : U\nv = u\n";

thread_local! {
    /// The text of that module in the steps that this test's thread runs from now on.
    static LIB_NOW: std::cell::RefCell<String> = std::cell::RefCell::new(LIB.to_string());
}

thread_local! {
    /// Whether the plug-ins of the steps that this test's thread runs from now on state a module named `Secret` as a child.
    static SECRET_STATED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// Whether, in those steps, the plug-in of a library that is not handed says that it is not at hand, or is [`Silent`].
    static SAYS_SO: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// The native extensions that they enable.
    static NATIVES: std::cell::Cell<Option<antt_terms::native::NativeSet>> = const { std::cell::Cell::new(None) };
    /// Whether their caller wants the session afterward.
    static SESSION_WANTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// whether [`step_under`] carries nothing and wants no session, as an author's check does
    static AT_THE_TOP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How many bytes of stack the threads of those steps have, if not antt's usual large stack.
    static STACK_NOW: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// How many steps a task of those steps may take, if not the usual.
    static STEPS_NOW: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// How many GiB a task's values may take in those steps.
    static GIB_NOW: std::cell::Cell<u64> = const { std::cell::Cell::new(8) };
    /// The lower module that those steps are told to show, if any.
    static SHOWS: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    /// The one that they are told to show if it has a file.
    static SHOWS_IF_FILED: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    /// Where libraries are mounted in the projects of [`step_under`]: for which, which, at what path.
    static MOUNTS: std::cell::Cell<&'static [[&'static str; 3]]> = const { std::cell::Cell::new(&[]) };
    /// Whether those steps call no module their own.
    static STATEMENTS_ALONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A file of the step's own directory that goes as soon as it is written.
    static GOES: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    /// What happens in the next of those steps: when its library `Cc` is first asked for a module, and when the turn of `Cc.Top` is over.
    static MEANWHILE: std::cell::Cell<Option<[Meanwhile; 2]>> = const { std::cell::Cell::new(None) };
    static STANDS_BELOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TURNS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The libraries that those steps are handed as texts under no plug-in's root.
    static AS_TEXTS: std::cell::Cell<&'static [&'static str]> = const { std::cell::Cell::new(&[]) };
    /// The library that those steps take to be handed to every step.
    static EVERYWHERE: std::cell::Cell<&'static str> = const { std::cell::Cell::new("Core") };
    /// Of which modules those steps read and make record packs.
    static PACKS: std::cell::Cell<fn(&str, bool) -> bool> = const { std::cell::Cell::new(|_, _| true) };
    /// Which modules get files in those steps.
    static KEEPS_FILES: std::cell::Cell<fn(&str) -> bool> = const { std::cell::Cell::new(|_| true) };
    /// Whether those steps hand back what they carry.
    static HANDS_BACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static INTERFACE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TAKEN: std::cell::RefCell<crate::interface::Taken> = Default::default();
    /// Whether those steps allow holes.
    static HOLES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The module that a bug of antt's stops in those steps, if one does ([`crate::session::HEADER_TAKEN_FOR_ANOTHER`]).
    static A_BUG_STOPS: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    /// Whether the texts of those steps keep their imports.
    static KEEPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How many threads those steps draw.
    static JOBS: std::cell::Cell<usize> = const { std::cell::Cell::new(4) };
    /// The seed by which those steps draw them, if they are to have any.
    static DRAWS: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// The module whose part those steps cannot open, and how many times.
    static FLAKY: std::cell::Cell<Option<(&'static str, usize)>> = const { std::cell::Cell::new(None) };
    /// the tables that those steps are given
    static PASSES: std::cell::RefCell<Vec<crate::passes::Table>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A host's run, with what the step is handed.
type AHostsRun = fn(&mut crate::session::Resolve<'_>, CheckOptions);

thread_local! {
    static AN_ENTRY: std::cell::Cell<Option<AHostsRun>> = const { std::cell::Cell::new(None) };
    static ENCODER: std::cell::Cell<crate::artifact::ItemEncoder> = Default::default();
}

/// For the text of a module that its plug-in has and does not build, and for which the resolver behind it has no text.
const WANTING: &str = "-- wanting";

/// For a name that its plug-in gives as a child, and has no module for.
const A_CHILD_ALONE: &str = "-- a child alone";

/// Another, which imports a module under a plug-in's root.
const OVER: &str = "from Aa.Base use B, b\n\nabbrev pub c : B\nc = b\n";

fn aa(nat: &str) -> Vec<(&'static str, String)> {
    vec![
        ("Aa.Nat", nat.to_string()),
        ("Aa.More", AA_MORE.to_string()),
    ]
}

/// One step of the build: the modules under `own` are checked over the cache directory `room/own`, with the libraries
/// `handed` (a root, its texts) and the directories of the steps `below`.
fn step(
    room: &Room,
    own: &'static str,
    roots: &[&str],
    handed: Vec<(&'static str, Vec<(&'static str, String)>)>,
    below: &[&str],
) -> LibraryChecked {
    step_as(room, own, roots, handed, below, true)
}

/// [`step`]. `carries`: it writes parts for the steps above it.
fn step_as(
    room: &Room,
    own: &'static str,
    roots: &[&str],
    handed: Vec<(&'static str, Vec<(&'static str, String)>)>,
    below: &[&str],
    carries: bool,
) -> LibraryChecked {
    step_if_it_opens(room, (own, roots), handed, below, carries).expect("the session opens")
}

fn step_if_it_opens(
    room: &Room,
    (own, roots): (&'static str, &[&str]),
    handed: Vec<(&'static str, Vec<(&'static str, String)>)>,
    below: &[&str],
    carries: bool,
) -> Result<LibraryChecked, String> {
    let dir = room.0.join(own);
    let below: Vec<Below> = (below.iter())
        // (`Folder=Root`: a folder under another name than the root's)
        .map(|b| b.split_once('=').unwrap_or((b, b)))
        .map(|(at, of)| Below {
            dir: room.0.join(at),
            modules: Default::default(),
            under: vec![format!("{of}.")],
            archive: None,
        })
        .map(archive::as_this_test_has_it)
        .map(|b| match FLAKY.get() {
            Some(fails) => record::flaky(b, fails),
            None => b,
        })
        .collect();
    let roots: Vec<String> = roots.iter().map(|r| r.to_string()).collect();
    let lib = LIB_NOW.with(|text| text.borrow().clone());
    let secret_stated = SECRET_STATED.with(std::cell::Cell::get);
    let says_so = SAYS_SO.with(std::cell::Cell::get);
    let (steps, session_wanted) = (STEPS_NOW.get(), SESSION_WANTED.get());
    let bytes = GIB_NOW.get() << 30;
    let (natives, stands_below) = (NATIVES.get().unwrap_or_default(), STANDS_BELOW.get());
    let (everywhere, keeps_records) = (EVERYWHERE.get(), PACKS.get());
    let (a_bug_stops, shows, allow_holes) = (A_BUG_STOPS.get(), SHOWS.get(), HOLES.get());
    let (if_filed, keeps_files) = (SHOWS_IF_FILED.get(), KEEPS_FILES.get());
    let (statements_alone, hands_back) = (STATEMENTS_ALONE.get(), HANDS_BACK.get());
    let (interface, interfaces) = (INTERFACE.get(), TAKEN.with_borrow(Clone::clone));
    let goes = GOES.get().map(|file| dir.join(file));
    let (meanwhile, at) = (MEANWHILE.take(), room.0.clone());
    let (as_texts, turns) = (AS_TEXTS.get(), TURNS.get());
    let (keeps, draws, jobs) = (KEEPS.get(), DRAWS.get(), JOBS.get());
    let (item_encoder, an_entry) = (ENCODER.get(), AN_ENTRY.get());
    let passes = PASSES.with_borrow(Clone::clone);
    let the_step = move |stack| {
        crate::session::HEADER_TAKEN_FOR_ANOTHER.set(a_bug_stops.map(str::to_string));
        let texts = [("Lib", &*lib), ("Over", OVER)].map(|(n, s)| (n.to_string(), s.to_string()));
        let mut texts = Map::from_iter(texts);
        let of_the_plugins = handed.iter().flat_map(|(_, modules)| modules);
        let held = of_the_plugins.filter(|(_, text)| text != WANTING);
        texts.extend(held.map(|(name, text)| (name.to_string(), text.clone())));
        let plugins = (handed.into_iter())
            .filter(|(root, _)| !as_texts.contains(root))
            .map(|(root, modules)| match modules.is_empty() && !says_so {
                true => Arc::new(Silent(root)) as Arc<dyn Plugin>,
                false => Arc::new(Texts {
                    root,
                    modules,
                    secret_stated,
                    stands_below,
                    turns,
                    keeps,
                    meanwhile: (meanwhile.filter(|_| root == "Cc"))
                        .map(|it| (it[0], at.clone()))
                        .into(),
                }) as Arc<dyn Plugin>,
            })
            .collect();
        let plugins = Plugins::new(plugins).expect("roots apart");
        let mut resolve = WithPlugins::new(Box::new(MemoryModules(texts)), plugins)
            .expect("each root is a library");
        let at_the_end = meanwhile.map(|it| {
            use crate::session::{Event::Done, Progress};
            Progress::to(move |event| {
                if matches!(
                    event,
                    Done {
                        module: "Cc.Top",
                        ..
                    }
                ) {
                    happens(it[1], at.clone());
                }
            })
        });
        let opts = CheckOptions {
            cache: Some(Cache { dir, threads: 0 }),
            cache_below: below,
            carry: carries.then(|| Own {
                modules: Default::default(),
                under: Vec::from_iter((!statements_alone).then(|| format!("{own}."))),
                shows: shows.iter().map(|it| it.to_string()).collect(),
                shows_if_filed: if_filed.iter().map(|it| it.to_string()).collect(),
                interface,
                everywhere: [everywhere.to_string()].into(),
                hands_back,
            }),
            progress: goes
                .map(|file| crate::session::Progress::to(move |_| _ = std::fs::remove_file(&file)))
                .or(at_the_end),
            session_wanted,
            keeps_records,
            keeps_files,
            natives,
            allow_holes,
            interfaces,
            item_encoder,
            passes,
            places: draws.map(|seed| Arc::new(crate::session::Drawn(jobs, seed)) as _),
            limits: match steps {
                Some(steps) => CheckOptions::on(stack).limits.with_max_steps(steps),
                None => CheckOptions::on(stack).limits,
            }
            .with_max_bytes(bytes),
            ..CheckOptions::on(stack)
        };
        an_entry.inspect(|run| run(&mut resolve, opts.clone()));
        check_modules(&roots, &mut resolve, opts).map_err(|why| why.to_string())
    };
    match STACK_NOW.with(std::cell::Cell::get) {
        None => antt_terms::with_large_stack(the_step),
        Some(bytes) => {
            let small = move || the_step(antt_terms::StackBudget::at_thread_entry(bytes));
            let thread = std::thread::Builder::new().stack_size(bytes);
            thread.spawn(small).expect("spawns").join().expect("ends")
        }
    }
}

/// What is wrong with a check, in short: each module that is not accepted, why it stopped, and its declarations' errors.
fn brief(c: &LibraryChecked) -> String {
    (c.modules.iter().filter(|m| !m.accepted()))
        .map(|m| {
            let errors: Vec<String> = (m.decls.iter())
                .flat_map(|d| {
                    d.errors
                        .iter()
                        .map(|e| format!("{}: {}", d.name, e.message.finding()))
                })
                .collect();
            let unadmitted: Vec<String> = (m.decls.iter())
                .filter(|d| d.status != crate::session::Status::Admitted)
                .map(|d| {
                    format!(
                        "{}: {:?}, goals {:?}, notes {:?}",
                        d.name, d.status, d.goals, d.notes
                    )
                })
                .collect();
            let errors = [errors, unadmitted].concat();
            let stopped = m.stopped.as_ref().map(|e| e.message.finding());
            format!(
                "{} ({:?}): stopped {stopped:?}; {errors:?}\n",
                m.name, m.checked_file
            )
        })
        .collect()
}

/// The files under `dir`, each by its place there, with its bytes.
pub(super) fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            match entry.path() {
                path if path.is_dir() => folders.push(path),
                path => out.push((
                    path.strip_prefix(dir).expect("under it").to_path_buf(),
                    std::fs::read(&path).expect("read"),
                )),
            }
        }
    }
    out.sort();
    out
}

/// The steps for `Aa` and `Bb`, over this text of `Aa.Nat`.
fn lower_steps(room: &Room, nat: &str) -> LibraryChecked {
    let a = step(
        room,
        "Aa",
        &["Aa.Nat", "Aa.More"],
        vec![("Aa", aa(nat))],
        &[],
    );
    assert!(a.accepted(), "{}", brief(&a));
    assert_eq!(a.carried, Some(Ok(Vec::new())), "nothing lies below Aa");
    let b = step(
        room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa(nat)), ("Bb", vec![("Bb.Top", BB.to_string())])],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    b
}

/// A step that hands back what it carries gives the bytes that it would have written, and leaves no folder of parts, not an earlier run's either.
#[test]
fn what_is_handed_back_is_what_would_have_been_written() {
    let room = Room::new("handed-back");
    let written = lower_steps(&room, AA_NAT);
    assert_eq!(written.handed_back, Default::default());
    let dir = room.0.join("Bb");
    let before = files(&dir);
    HANDS_BACK.set(true);
    let handed = vec![("Aa", aa(AA_NAT)), ("Bb", vec![("Bb.Top", BB.to_string())])];
    let again = step(&room, "Bb", &["Bb.Top"], handed, &["Aa"]);
    HANDS_BACK.set(false);
    assert_eq!(again.carried, written.carried);
    let (mut all, back) = (files(&dir), &again.handed_back);
    assert!(all.iter().all(|(at, _)| !at.starts_with("carried")));
    let at = |file: FileBelow<'_>| file.place_in(Path::new(""));
    all.extend((back.parts.iter()).map(|(name, it)| (at(FileBelow::Part(name)), it.clone())));
    all.extend((back.rests.iter()).map(|(name, it)| (at(FileBelow::Rests(name)), it.clone())));
    all.sort();
    let but_the_sum = before.into_iter().filter(|it| it.0 != at(FileBelow::Sum));
    assert!(all == but_the_sum.collect::<Vec<_>>());
}

/// There are enough modules for five helpers to be started.
#[test]
fn what_is_carried_is_the_same_with_any_number_of_helpers() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    static BY_HELPERS: AtomicUsize = AtomicUsize::new(0);
    let counted: crate::artifact::EncodeItems = |lists, g, items, sig| {
        // (the step's thread and the walks' have names)
        let helps = std::thread::current().name().is_none();
        BY_HELPERS.fetch_add(usize::from(helps), Relaxed);
        antt_text::binary::encode_with(lists, g, items, sig)
    };
    let names = Vec::from_iter((0..60).map(|k| &*format!("Aa.M{k}").leak()));
    let text = |k: usize| {
        let (line, below) = match k {
            0 => (String::new(), "z"),
            _ => (
                format!("pub from Aa.M{} use shut as below\n", k - 1),
                "below",
            ),
        };
        format!(
            "from Aa.Nat use N, z, s\n{line}\npub data T : Type 0 where\n  t : N → T\n\npub record R : Type 0 where\n  pub x : T\n\naxiom pub given : N\n\npub shut : N\nshut = s {below}\n\npub leans : N\nleans = given\n\nabbrev pub seen : R\nseen = record {{ x = t leans }}\n"
        )
    };
    let more = names.iter().enumerate().map(|(k, name)| (*name, text(k)));
    let aa = Vec::from_iter([("Aa.Nat", HEAD.to_string())].into_iter().chain(more));
    let uses = (0..60).map(|k| format!("from Aa.M{k} use R as R{k}, seen as o{k}\n"));
    let defs = (0..60).map(|k| format!("\nabbrev pub b{k} : R{k}\nb{k} = o{k}\n"));
    let bb = vec![("Bb.Top", uses.chain(defs).collect::<String>())];
    let carried = |jobs: usize| {
        let rooms = ["helpers", "helpers-shown", "helpers-texts"].map(Room::new);
        let of_aa = |room| step(room, "Aa", &names, vec![("Aa", aa.clone())], &[]);
        JOBS.set(jobs);
        DRAWS.set(Some(1));
        ENCODER.set(crate::artifact::ItemEncoder(counted));
        let a = of_aa(&rooms[0]);
        let handed = vec![("Aa", aa.clone()), ("Bb", bb.clone())];
        let b = step(&rooms[0], "Bb", &["Bb.Top"], handed, &["Aa"]);
        INTERFACE.set(true);
        STATEMENTS_ALONE.set(true);
        SHOWS.set(Some("Aa"));
        let shown = of_aa(&rooms[1]);
        AS_TEXTS.set(&["Aa"]);
        let texts = of_aa(&rooms[2]);
        AS_TEXTS.set(&[]);
        INTERFACE.set(false);
        STATEMENTS_ALONE.set(false);
        SHOWS.set(None);
        ENCODER.take();
        DRAWS.set(None);
        JOBS.set(4);
        [
            (0, "Aa", a),
            (0, "Bb", b),
            (1, "Aa", shown),
            (2, "Aa", texts),
        ]
        .map(|(at, own, step)| {
            // (no option accepts the axioms, so the steps are held to their declarations alone)
            use crate::session::Status::{Admitted, Axiom};
            let mut decls = step.modules.iter().flat_map(|m| &m.decls);
            let stands = decls.all(|d| matches!(d.status, Admitted | Axiom));
            let ran = step.modules.iter().all(|m| m.stopped.is_none());
            assert!(ran && stands, "{}", brief(&step));
            let all = files(&rooms[at].0.join(own).join("carried"));
            assert!(all.len() > 60, "{own}: {:?}", step.carried);
            all
        })
    };
    let alone = carried(1);
    assert!(carried(2) == alone && carried(6) == alone);
    assert!(BY_HELPERS.load(Relaxed) > 0 || antt_text::Pool::new(1).helpers() == 0);
}

/// With no record pack a step says and writes all else as with them: from nothing, over what a run of either kind left, and after an edit.
#[test]
fn a_step_with_no_record_packs_says_and_writes_all_else_as_ever() {
    let run = |room: &Room, packs: bool, more: &str| {
        PACKS.set(if packs { |_, _| true } else { |_, _| false });
        step(room, "Aa", &["Aa.More"], vec![("Aa", aa(AA_NAT))], &[]);
        let top = format!("{BB}\naxiom pub given : N\n\npub bad : N\nbad = N\n{more}");
        let handed = vec![("Aa", aa(AA_NAT)), ("Bb", vec![("Bb.Top", top)])];
        let b = step(room, "Bb", &["Bb.Top"], handed, &["Aa"]);
        PACKS.set(|_, _| true);
        let rows = b.modules.iter().flat_map(|m| &m.decls);
        let reused = rows.clone().filter(|d| d.reused).count();
        let words = |d: &crate::session::DeclReport| format!("{:?}", d.errors);
        let rows: Vec<_> = (rows.map(|d| (d.name.clone(), d.status, d.steps, words(d)))).collect();
        let (packs, rest): (Vec<_>, Vec<_>) =
            (files(&room.0).into_iter()).partition(|(at, _)| at.iter().any(|it| it == "records"));
        ((rows, b.carried, rest), packs, reused)
    };
    let edit = "\npub more : N\nmore = three\n";
    let (with, without) = (Room::new("packs"), Room::new("no-packs"));
    let (said, packs, _) = run(&with, true, "");
    let (said_without, none, _) = run(&without, false, "");
    assert!(said == said_without && !packs.is_empty() && none.is_empty());
    let (fresh, ..) = run(&Room::new("packs-fresh"), true, edit);
    // (packs that lie there are left alone; and a run that wants them and finds none elaborates every group)
    let (over_packs, left, reused) = run(&with, false, edit);
    assert!(over_packs == fresh && left == packs && reused == 0);
    let (over_none, made, reused) = run(&without, true, edit);
    assert!(over_none == fresh && !made.is_empty() && reused == 0);
    // (a pack that is older than the module's file still serves)
    let edit = "\npub other : N\nother = given\n";
    let (over_older, _, reused) = run(&with, true, edit);
    let (fresh, ..) = run(&Room::new("packs-fresh-again"), true, edit);
    assert!(over_older.2 == fresh.2 && reused > 0);
    // (the host says it module by module: here, of one of the two from its first edit on)
    let some = Room::new("some-packs");
    let made = ["", "\n-- edited\n"].map(|edit| {
        let mut texts = aa(AA_NAT);
        texts[1].1.push_str(edit);
        PACKS.set(|module, has_a_file| module == "Aa.Nat" || has_a_file);
        step(&some, "Aa", &["Aa.More"], vec![("Aa", texts)], &[]);
        PACKS.set(|_, _| true);
        files(&some.0.join("Aa/records")).len()
    });
    // (beside the built-in modules' file, if the program has a build id: on Windows the tests have none)
    let built_in = usize::from(crate::tests::has_a_build_id());
    assert_eq!(made, [1 + built_in, 2 + built_in]);
    // (nor does the check of one file make a pack)
    let dir = Room::new("no-packs-file").0.join("cache");
    let made = antt_terms::with_large_stack(move |stack| {
        let opts = CheckOptions {
            cache: Some(Cache {
                dir: dir.clone(),
                threads: 0,
            }),
            keeps_records: |_, _| false,
            ..CheckOptions::on(stack)
        };
        let mut none = MemoryModules(Map::new());
        let checked = crate::session::check_with(AA_NAT, "One", &mut none, opts);
        assert!(checked.accepted());
        let made = dir.join("records").exists();
        let _ = std::fs::remove_dir_all(dir.parent().expect("the room"));
        made
    });
    assert!(!made);
}

/// A module that gets no file is reported and carried as one that gets it, and leaves nothing else in the directory.
#[test]
fn a_module_that_gets_no_file_is_reported_and_carried_as_ever() {
    let top = format!(
        "{CC}\naxiom pub given : Path _ three three\n\npub leans : Path _ three three\nleans = given\n\npub bad : Path _ three three\nbad = three\n"
    );
    let made = [true, false].map(|keeps| {
        let room = Room::new("no-file");
        lower_steps(&room, AA_NAT);
        KEEPS_FILES.set(if keeps { |_| true } else { |it| it != "Cc.Top" });
        STATEMENTS_ALONE.set(true);
        SHOWS.set(Some("Cc.Top"));
        let bb = ("Bb", vec![("Bb.Top", BB.to_string())]);
        let handed = vec![
            ("Aa", Vec::new()),
            bb,
            ("Cc", vec![("Cc.Top", top.clone())]),
        ];
        let c = step(&room, "Cc", &["Cc.Top"], handed, &["Bb"]);
        SHOWS.set(None);
        STATEMENTS_ALONE.set(false);
        KEEPS_FILES.set(|_| true);
        let (parts, rest): (Vec<_>, Vec<_>) =
            (files(&room.0.join("Cc")).into_iter()).partition(|(at, _)| at.starts_with("carried"));
        assert_eq!(rest.is_empty(), !keeps);
        let rests_on = c.module("Cc.Top").expect("reported").rests_on.clone();
        (brief(&c), rests_on, c.carried, parts)
    });
    assert!(made[0] == made[1] && matches!(&made[0].2, Some(Ok(all)) if !all.is_empty()));
}

/// Its groups have no reads on record, so a later run must find no records of them.
#[test]
fn a_module_that_gets_no_file_leaves_no_record() {
    let room = Room::new("no-file-records");
    let top = "from Lib use N, z, k, Path\n\npub law : Path N k z\nlaw = λ _. z\n";
    let accepted = [("z", false), ("s z", true)].map(|(k, keeps)| {
        LIB_NOW.set(format!("{HEAD}abbrev pub k : N\nk = {k}\n"));
        KEEPS_FILES.set(if keeps { |_| true } else { |_| false });
        let handed = vec![("Cc", vec![("Cc.Top", top.to_string())])];
        step_as(&room, "Cc", &["Cc.Top"], handed, &[], false).accepted()
    });
    LIB_NOW.set(LIB.to_string());
    assert_eq!(accepted, [true, false]);
}

/// Nor does it vouch for what a reader did not find in it.
#[test]
fn a_module_that_gets_no_file_holds_no_read() {
    let room = Room::new("no-file-reads");
    let accepted = ["", "module {ℓ}\n"].map(|line| {
        let (dir, a) = (room.0.clone(), format!("{line}pub data M : Type 0 where\n"));
        antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                cache: Some(Cache { dir, threads: 0 }),
                session_wanted: false,
                keeps_files: |it| it != "A",
                ..CheckOptions::on(stack)
            };
            let c = "use A .. as K\npub from B .. use N\n";
            let texts = [("A", &*a), ("B", "pub data N : Type 0 where\n"), ("C", c)];
            let texts = texts.map(|(name, text)| (name.to_string(), text.to_string()));
            let checked = check_modules(
                &["C".into()],
                &mut MemoryModules(Map::from_iter(texts)),
                opts,
            );
            checked.expect("it opens").accepted()
        })
    });
    assert_eq!(accepted, [true, false]);
}

/// A host that keeps records of no module begins no record of what was judged, and keeps up one that is there.
#[test]
fn with_no_records_no_record_of_what_was_judged_is_begun() {
    let room = Room::new("no-judged");
    let check = |keeps_records: fn(&str, bool) -> bool, edit: &str| {
        let (dir, text) = (room.0.clone(), format!("{AA_NAT}{edit}"));
        antt_terms::with_large_stack(move |stack| {
            let opts = CheckOptions {
                cache: Some(Cache { dir, threads: 0 }),
                session_wanted: false,
                keeps_records,
                ..CheckOptions::on(stack)
            };
            let mut texts = MemoryModules(Map::from_iter([("One".to_string(), text)]));
            check_modules(&["One".to_string()], &mut texts, opts).expect("it opens");
        });
        std::fs::read(room.0.join(crate::judged::FILE)).ok()
    };
    assert_eq!(check(|_, _| false, ""), None);
    let begun = check(|_, has_a_file| has_a_file, "");
    let kept_up = check(|_, _| false, "\n-- edited\n");
    assert!(begun.is_some() && kept_up.is_some() && begun != kept_up);
}

/// `Cc` is checked with no text and no checked file of `Aa`: what `Bb`'s items mention of it comes from the parts that
/// `Bb`'s step wrote. What they do not mention is not there.
#[test]
fn a_step_is_handed_the_step_below_and_nothing_beneath_that() {
    let room = Room::new("three");
    let b = lower_steps(&room, AA_NAT);
    assert_eq!(
        b.carried,
        Some(Ok(vec!["Aa.More".to_string(), "Aa.Nat".to_string()]))
    );
    // (what `antt print` lists of a part: its clusters by their keys, each after what it needs)
    let part =
        std::fs::read(room.0.join("Bb").join("carried").join("Aa.Nat.oantt")).expect("a part");
    let header = crate::artifact::Header::parse(&part).expect("a header");
    let listed = crate::carried::listed(&header, &part).expect("clusters");
    let keys: Vec<&str> = listed.iter().map(|(key, _)| &**key).collect();
    assert_eq!(keys, ["Aa.Nat.N", "Aa.Nat.one"]);
    let c = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![
            ("Aa", Vec::new()),
            ("Bb", vec![("Bb.Top", BB.to_string())]),
            ("Cc", vec![("Cc.Top", CC.to_string())]),
        ],
        &["Bb"],
    );
    assert!(c.accepted(), "{}", brief(&c));
    // (a host that does not say that `Aa` is not at hand gets no parts)
    SAYS_SO.with(|says| says.set(false));
    let silent = step(
        &room,
        "Cs",
        &["Cs.Top"],
        vec![
            ("Aa", Vec::new()),
            ("Bb", vec![("Bb.Top", BB.to_string())]),
            ("Cs", vec![("Cs.Top", CC.to_string())]),
        ],
        &["Bb"],
    );
    SAYS_SO.with(|says| says.set(true));
    assert!(!silent.accepted(), "a part stood where nobody said so");
    assert!(
        brief(&silent).contains("no module Aa"),
        "{}",
        brief(&silent)
    );
    for m in ["Aa.Nat", "Aa.More", "Bb.Top"] {
        let origin = &c.module(m).expect("reported").origin;
        assert!(
            matches!(origin, ModuleOrigin::Artifact { .. }),
            "{m}: {origin:?}"
        );
    }
    let holds = |name: &str| c.globals.lookup(name).is_some();
    assert!(holds("Bb.Top.three") && holds("Aa.More.two") && holds("Aa.Nat.one"));
    assert!(c.globals.lookup_data("Aa.Nat.N").is_some());
    assert!(!holds("Aa.Nat.unread") && !holds("Aa.More.idle"));
    // what a part brought is told as an item of the module that the part is of; what this step checked is not told
    let told = super::on_trust::by_module(&c.globals, &c.table);
    for (module, name) in [
        ("Aa.Nat", "N"),
        ("Aa.Nat", "one"),
        ("Aa.More", "two"),
        ("Bb.Top", "three"),
    ] {
        let item = (module.to_string(), name.to_string());
        assert!(told.contains(&item), "{item:?} is not among {told:?}");
    }
    assert!(told.iter().all(|(m, _)| m != "Cc.Top"), "{told:?}");
    // what Cc's own items mention of Aa goes on, for a step above it
    assert_eq!(
        c.carried,
        Some(Ok(vec![
            "Aa.More".to_string(),
            "Aa.Nat".to_string(),
            "Bb.Top".to_string()
        ]))
    );
}

/// A caller that wants the session finds its roots in it, also one that comes as a part or from a lower step's file.
#[test]
fn over_parts_a_session_that_is_wanted_holds_its_roots() {
    let room = Room::new("wanted");
    lower_steps(&room, AA_NAT);
    for (root, item) in [("Bb.Top", "Bb.Top.three"), ("Aa.More", "Aa.More.two")] {
        for wanted in [false, true] {
            SESSION_WANTED.set(wanted);
            let handed = vec![("Aa", Vec::new()), ("Bb", vec![("Bb.Top", BB.to_string())])];
            let c = step_as(&room, "Cc", &[root], handed, &["Bb"], false);
            SESSION_WANTED.set(false);
            assert!(c.accepted(), "{}", brief(&c));
            assert_eq!(c.globals.lookup(item).is_some(), wanted, "{root}");
        }
    }
}

/// A dotted name goes down to a module that comes as a part. That `Aa` has the child `Nat` is known by the parts alone: the step has no text of `Aa`, and its plug-in states no children.
/// A part has no names for a text, so the name is refused, and is told so of `Aa.Nat`. So alone, and beside a line that has the part at hand; from nothing, and a second time over the
/// step's own directory.
#[test]
fn a_dotted_name_goes_down_to_a_module_that_comes_as_a_part() {
    let room = Room::new("a-path-into-a-part");
    lower_steps(&room, AA_NAT);
    for (own, top, header) in [
        ("Ca", "Ca.Top", ""),
        ("Cb", "Cb.Top", "from Bb.Top use three\n\n"),
    ] {
        let text = format!("{header}abbrev pub w : Aa.Nat.N\nw = Aa.Nat.one\n");
        for again in [false, true] {
            let c = step(
                &room,
                own,
                &[top],
                vec![
                    ("Aa", Vec::new()),
                    ("Bb", vec![("Bb.Top", BB.to_string())]),
                    (own, vec![(top, text.clone())]),
                ],
                &["Bb"],
            );
            let said = brief(&c);
            assert!(
                said.contains(
                    "w: `Aa.Nat.N`: module `Aa.Nat` has no `N` that can be named from here"
                ),
                "{text}again: {again}: {said}"
            );
        }
    }
}

/// So too through a row, and behind a qualifier for the row: `Bb.Top` passes `Aa.Nat` on as `NN`, and `Aa.Nat.Deep` comes as a part, which shows its names: the refusal is of the type.
#[test]
fn a_dotted_name_goes_down_behind_a_row_to_a_module_that_comes_as_a_part() {
    let room = Room::new("a-row-into-a-part");
    let aa = || {
        let deep = "from Aa.Nat use N, z\n\nabbrev pub dz : N\ndz = z\n";
        vec![
            ("Aa.Nat", AA_NAT.to_string()),
            ("Aa.Nat.Deep", deep.to_string()),
        ]
    };
    let a = step(
        &room,
        "Aa",
        &["Aa.Nat", "Aa.Nat.Deep"],
        vec![("Aa", aa())],
        &[],
    );
    assert!(a.accepted(), "{}", brief(&a));
    let bb = || {
        let text = "pub use Aa.Nat as NN\n\nabbrev pub k : Aa.Nat.N\nk = Aa.Nat.Deep.dz\n";
        vec![("Bb.Top", text.to_string())]
    };
    let handed = vec![("Aa", aa()), ("Bb", bb())];
    let b = step(&room, "Bb", &["Bb.Top"], handed, &["Aa"]);
    assert!(b.accepted(), "{}", brief(&b));
    for (own, top, header, path) in [
        ("Ca", "Ca.Top", "", "Bb.Top.NN.Deep.dz"),
        ("Cb", "Cb.Top", "use Bb.Top.NN as Q\n\n", "Q.Deep.dz"),
    ] {
        let text = format!("{header}abbrev pub w : Type 0\nw = {path}\n");
        for again in [false, true] {
            let handed = vec![
                ("Aa", Vec::new()),
                ("Bb", bb()),
                (own, vec![(top, text.clone())]),
            ];
            let said = brief(&step(&room, own, &[top], handed, &["Bb"]));
            assert!(
                said.contains("w: expected type `Type 0`, but this has type `"),
                "{text}again: {again}: {said}"
            );
        }
    }
}

/// A lower step's module went down behind a row of a library that this step is not handed, by a line, by a line that nothing uses, by a path, by a leaf that is stated for it, and through a row of its own library that passes such a row on. A part shows no rows, so the module's
/// file says where they led. It is taken.
#[test]
fn a_lower_steps_file_says_where_its_paths_led_behind_the_rows_of_a_part() {
    let room = Room::new("behind-a-parts-row");
    let aa = || {
        let deep = "from Aa.Nat use N, z\n\nabbrev pub dz : N\ndz = z\n";
        vec![
            ("Aa.Nat", AA_NAT.to_string()),
            ("Aa.Nat.Deep", deep.to_string()),
            ("Aa.M", "pub use Aa.Nat as NN\n".to_string()),
        ]
    };
    let all = ["Aa.Nat", "Aa.Nat.Deep", "Aa.M"];
    let a = step(&room, "Aa", &all, vec![("Aa", aa())], &[]);
    assert!(a.accepted(), "{}", brief(&a));
    let bb = || {
        let k =
            |header: &str, body: &str| format!("{header}\n\nabbrev pub k : Aa.Nat.N\nk = {body}\n");
        vec![
            ("Bb.Line", k("from Aa.M.NN.Deep use dz", "dz")),
            ("Bb.Idle", k("from Aa.M.NN.Deep use dz", "Aa.Nat.z")),
            ("Bb.Path", k("", "Aa.M.NN.Deep.dz")),
            ("Bb.Row", "pub use Aa.M.NN as N2\n".to_string()),
            ("Bb.Twice", k("from Bb.Row.N2.Deep use dz", "dz")),
            (
                "Bb.Leaf",
                "filled: k : Aa.Nat.N = Aa.Nat.Deep.dz by Aa.M.NN.Deep".to_string(),
            ),
        ]
    };
    let tops = ["Bb.Line", "Bb.Idle", "Bb.Path", "Bb.Leaf", "Bb.Twice"];
    let b = step(
        &room,
        "Bb",
        &tops,
        vec![("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let text =
        "from Bb.Line use k\nfrom Bb.Idle use k as l\nfrom Bb.Path use k as m\nfrom Bb.Leaf use k as n\nfrom Bb.Twice use k as o\n"
            .to_string();
    let cc = || ("Cc", vec![("Cc.Top", text.clone())]);
    let over_parts = vec![("Aa", Vec::new()), ("Bb", bb()), cc()];
    let c = step(&room, "Cc", &["Cc.Top"], over_parts, &["Bb"]);
    assert!(c.accepted(), "{}", brief(&c));
    for top in tops {
        let origin = &c.module(top).expect("reported").origin;
        assert!(origin.taken_from_its_file().is_some(), "{top}");
    }
}

/// Of a path behind a part's row, a step lists the module that the path leads to before the module that has the row. The lower step, which has the library whole, lists them the other
/// way round. So `Bb.Leaf`'s imports stand in another order in the step above, which opens it. There `Bb.Reader`, which took `Bb.Leaf`'s whole table, is held to the hash made of it.
#[test]
fn the_order_of_a_filled_modules_imports_is_no_change_of_its_table() {
    let room = Room::new("order-of-imports");
    let aa = || {
        let deep = "from Aa.Nat use N, z\n\nabbrev pub dz : N\ndz = z\n";
        vec![
            ("Aa.Nat", AA_NAT.to_string()),
            ("Aa.Nat.Deep", deep.to_string()),
            ("Aa.M", "pub use Aa.Nat as NN\n".to_string()),
        ]
    };
    let all = ["Aa.Nat", "Aa.Nat.Deep", "Aa.M"];
    let a = step(&room, "Aa", &all, vec![("Aa", aa())], &[]);
    assert!(a.accepted(), "{}", brief(&a));
    let bb = || {
        vec![
            (
                "Bb.Leaf",
                "filled: k : Aa.Nat.N = Aa.Nat.Deep.dz by Aa.M.NN.Deep".to_string(),
            ),
            (
                "Bb.Reader",
                "filled: walks : Aa.Nat.N = Bb.Leaf.k".to_string(),
            ),
            ("Bb.Api", "pub from Aa.Nat use N\n".to_string()),
        ]
    };
    let tops = ["Bb.Leaf", "Bb.Reader", "Bb.Api"];
    let b = step(
        &room,
        "Bb",
        &tops,
        vec![("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    // (`Cc.First` has its turn first, and opens `Bb.Leaf`, before `Bb.Reader`'s file is judged)
    let first = "from Bb.Api use N\nfrom Bb.Leaf use k\n\nabbrev pub f : N\nf = k\n".to_string();
    let top = "from Bb.Api use N\nfrom Cc.First use f\nfrom Bb.Reader use walks\n\nabbrev pub t : N\nt = f\n\nabbrev pub u : N\nu = walks\n".to_string();
    let cc = ("Cc", vec![("Cc.First", first), ("Cc.Top", top)]);
    let c = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![("Aa", Vec::new()), ("Bb", bb()), cc],
        &["Bb"],
    );
    assert!(c.accepted(), "{}", brief(&c));
    for lower in tops {
        let origin = &c.module(lower).expect("reported").origin;
        assert!(origin.taken_from_its_file().is_some(), "{lower}");
    }
}

/// A library that is at hand takes no part ([`Plugin::at_hand`]). So none stands in for a module that its plug-in has and does not
/// build, where only the text is wanting: that is the host's mistake, and is told.
#[test]
fn no_part_stands_in_for_a_module_whose_text_is_wanting() {
    let room = Room::new("wanting");
    lower_steps(&room, AA_NAT);
    let c = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![
            ("Aa", vec![("Aa.Nat", WANTING.to_string())]),
            ("Bb", vec![("Bb.Top", BB.to_string())]),
            ("Cc", vec![("Cc.Top", CC.to_string())]),
        ],
        &["Bb"],
    );
    let said = brief(&c);
    assert!(!c.accepted());
    assert!(
        said.contains(
            "(texts under Aa) does not build it, and the host's resolver has no text for it"
        ),
        "{said}"
    );
}

/// Nor do the parts below such a module make a node of it, since its library is at hand ([`Plugin::at_hand`]). Its plug-in leaves its
/// children to its header, which nobody can read, so a path through it is refused for the wanting text.
#[test]
fn no_part_makes_a_node_of_a_module_whose_text_is_wanting() {
    const KID: &str = "pub data K : Type 0 where\n  k : K\n";
    const OVER_KID: &str = "from Aa.Unstated.Kid use K, k\n\nabbrev pub top : K\ntop = k\n";
    let room = Room::new("wanting-node");
    let aa = || {
        vec![
            ("Aa.Unstated", "pub mod Kid\n".to_string()),
            ("Aa.Unstated.Kid", KID.to_string()),
        ]
    };
    let bb = || vec![("Bb.Top", OVER_KID.to_string())];
    let a = step(&room, "Aa", &["Aa.Unstated.Kid"], vec![("Aa", aa())], &[]);
    assert!(a.accepted(), "{}", brief(&a));
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let part = (room.0.join("Bb").join("carried")).join("Aa.Unstated.Kid.oantt");
    assert!(part.exists(), "PREMISE: a part of the child lies below");
    let c = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![
            ("Aa", vec![("Aa.Unstated", WANTING.to_string())]),
            ("Bb", bb()),
            ("Cc", vec![("Cc.Top", "use Aa.Unstated.Kid\n".to_string())]),
        ],
        &["Bb"],
    );
    let said = brief(&c);
    assert!(!c.accepted());
    assert!(
        said.contains(
            "(texts under Aa) does not build it, and the host's resolver has no text for it"
        ),
        "{said}"
    );
}

/// What the step for `Bb` writes keeps every byte after an edit in `Aa` to what `Bb` neither read nor carries, and moves
/// with the body of a definition that it carries.
#[test]
fn the_step_above_an_edit_writes_the_same_bytes_unless_it_carries_what_moved() {
    let written = |tag: &str, nat: &str| {
        let room = Room::new(tag);
        lower_steps(&room, nat);
        let all = files(&room.0.join("Bb"));
        // (the record packs are the step's own scratch: no later step is handed them, and they hold marks of the run)
        (all.into_iter())
            .filter(|(path, _)| !path.starts_with("records"))
            .collect::<Vec<_>>()
    };
    let first = written("bytes-0", AA_NAT);
    assert!(first.iter().any(|(path, _)| path.starts_with("carried")));
    let unread = AA_NAT.replace("unread = z", "unread = s z");
    let commented = format!("-- a comment\n{AA_NAT}\nabbrev pub new : N\nnew = z\n");
    for (tag, nat) in [("bytes-1", &unread), ("bytes-2", &commented)] {
        assert_ne!(nat, AA_NAT);
        let now = written(tag, nat);
        let names =
            |all: &[(PathBuf, Vec<u8>)]| all.iter().map(|f| f.0.clone()).collect::<Vec<_>>();
        assert_eq!(names(&now), names(&first), "{tag}");
        let moved: Vec<&PathBuf> = (now.iter().zip(&first))
            .filter(|(now, was)| now != was)
            .map(|(now, _)| &now.0)
            .collect();
        assert!(moved.is_empty(), "{tag}: {moved:?}");
    }
    let carried = AA_NAT.replace("one = s z", "one = s (s z)");
    assert_ne!(carried, AA_NAT);
    let part = |all: &[(PathBuf, Vec<u8>)]| {
        let nat = all
            .iter()
            .find(|f| f.0 == Path::new("carried/Aa.Nat.oantt"));
        nat.expect("a part of Aa.Nat").1.clone()
    };
    assert!(part(&written("bytes-3", &carried)) != part(&first));
}

/// Two libraries over `Aa`, each of which carries another part of `Aa.Nat`, and a fourth over both. The two parts are joined:
/// what either holds is there, and what both hold (a data type, a record, a definition that is abstract, as definitions are unless
/// marked) is there once. What `Cc` carries on has the same bytes in whichever order the two are listed, and where
/// `Aa` is at hand whole. `Bb` also imports a library of which it mentions nothing. And `Cc`'s directory holds nothing of a lower step's own
/// modules but parts.
#[test]
fn two_parts_of_one_module_are_joined() {
    SESSION_WANTED.set(true);
    let nat = format!(
        "{AA_NAT}\npub record Pair : Type 0 where\n  pub fst : N\n  pub snd : N\n\npub closed : Pair\nclosed = record {{ fst = z; snd = z }}\n\nabbrev pub spare : N\nspare = z\n"
    );
    let bb = "from Aa.Nat use N, one, Pair, closed\nuse Xx.Idle\n\nabbrev pub three : N\nthree = one\n\nabbrev pub left : Pair\nleft = closed\n";
    let bd = "from Aa.Nat use N, unread, Pair, closed\n\nabbrev pub four : N\nfour = unread\n\nabbrev pub right : Pair\nright = closed\n";
    let cc = "from Bb.Top use three, left\nfrom Bd.Top use four, right\n\nabbrev pub Path : (A : Type 0) → A → A → Type 0\nPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\nabbrev pub p : Path _ three three\np = λ i. three\n\nabbrev pub q : Path _ four four\nq = λ i. four\n\nabbrev pub same : Path _ left right\nsame = λ i. left\n";
    let xx = || {
        vec![(
            "Xx.Idle",
            "pub data U : Type 0 where\n  u : U\n".to_string(),
        )]
    };
    let top = |root: &'static str, text: &str| {
        (
            root,
            vec![(
                ["Bb.Top", "Bd.Top", "Cc.Top"][["Bb", "Bd", "Cc"]
                    .iter()
                    .position(|r| *r == root)
                    .expect("one of three")],
                text.to_string(),
            )],
        )
    };
    let carried_on = |tag: &str, whole: bool, below: &[&str]| {
        let room = Room::new(tag);
        let a = step(
            &room,
            "Aa",
            &["Aa.Nat", "Aa.More"],
            vec![("Aa", aa(&nat))],
            &[],
        );
        assert!(a.accepted(), "{}", brief(&a));
        let x = step(&room, "Xx", &["Xx.Idle"], vec![("Xx", xx())], &[]);
        assert!(x.accepted(), "{}", brief(&x));
        let b = step(
            &room,
            "Bb",
            &["Bb.Top"],
            vec![("Aa", aa(&nat)), ("Xx", xx()), top("Bb", bb)],
            &["Aa", "Xx"],
        );
        assert!(b.accepted(), "{}", brief(&b));
        let d = step(
            &room,
            "Bd",
            &["Bd.Top"],
            vec![("Aa", aa(&nat)), top("Bd", bd)],
            &["Aa"],
        );
        assert!(d.accepted(), "{}", brief(&d));
        assert_eq!(d.carried, Some(Ok(vec!["Aa.Nat".to_string()])));
        let of_aa = if whole { aa(&nat) } else { Vec::new() };
        let c = step(
            &room,
            "Cc",
            &["Cc.Top"],
            vec![
                ("Aa", of_aa),
                ("Xx", Vec::new()),
                top("Bb", bb),
                top("Bd", bd),
                top("Cc", cc),
            ],
            below,
        );
        assert!(c.accepted(), "{tag}: {}", brief(&c));
        let holds = |name: &str| c.globals.lookup(name).is_some();
        assert!(
            holds("Aa.Nat.one") && holds("Aa.Nat.unread") && holds("Aa.Nat.closed"),
            "{tag}"
        );
        assert_eq!(holds("Aa.Nat.spare"), whole, "{tag}");
        let all = files(&room.0.join("Cc"));
        let (parts, others): (Vec<_>, Vec<_>) = all
            .into_iter()
            .partition(|(path, _)| path.starts_with("carried"));
        let strays: Vec<&PathBuf> = (others.iter().map(|f| &f.0))
            .filter(|path| !path.starts_with("records") && *path != Path::new("Cc.Top.oantt"))
            .collect();
        assert!(strays.is_empty(), "{tag}: {strays:?}");
        parts
    };
    let first = carried_on("diamond-0", false, &["Bb", "Bd"]);
    assert!(
        first
            .iter()
            .any(|f| f.0 == Path::new("carried/Aa.Nat.oantt"))
    );
    assert!(carried_on("diamond-1", false, &["Bd", "Bb"]) == first);
    assert!(carried_on("diamond-2", true, &["Aa", "Bb", "Bd"]) == first);
}

/// A module of `Aa` that only passes on another's items, and one that `Bb` imports and never uses, each have a part all the same, an
/// empty one: `Bb`'s file is taken only where each of its imports has a file. The first leads to the part of the module whose
/// items it passes on: a later step's graph has nothing else to go by.
#[test]
fn a_part_leads_to_the_parts_of_what_its_module_reaches() {
    let room = Room::new("leads");
    let aa = || {
        vec![
            (
                "Aa.Deep",
                "pub data N : Type 0 where\n  z : N\n".to_string(),
            ),
            ("Aa.Mid", "pub from Aa.Deep use N, z\n".to_string()),
            (
                "Aa.Idle",
                "pub data I : Type 0 where\n  i : I\n".to_string(),
            ),
        ]
    };
    let bb = || {
        vec![(
            "Bb.Top",
            "pub from Aa.Mid use N, z\nuse Aa.Idle\n\nabbrev pub naught : N\nnaught = z\n"
                .to_string(),
        )]
    };
    let a = step(&room, "Aa", &["Aa.Mid", "Aa.Idle"], vec![("Aa", aa())], &[]);
    assert!(a.accepted(), "{}", brief(&a));
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let all = ["Aa.Deep", "Aa.Idle", "Aa.Mid"]
        .map(str::to_string)
        .to_vec();
    assert_eq!(b.carried, Some(Ok(all)));
    let cc = "from Bb.Top use N, naught\n\nabbrev pub again : N\nagain = naught\n";
    let c = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![
            ("Aa", Vec::new()),
            ("Bb", bb()),
            ("Cc", vec![("Cc.Top", cc.to_string())]),
        ],
        &["Bb"],
    );
    assert!(c.accepted(), "{}", brief(&c));
    let origin = &c.module("Bb.Top").expect("reported").origin;
    assert!(
        matches!(origin, ModuleOrigin::Artifact { .. }),
        "{origin:?}"
    );
    assert!(
        c.globals.lookup_data("Aa.Deep.N").is_some()
            && c.globals.lookup_data("Aa.Idle.I").is_none()
    );
}

/// A module under no plug-in's root cannot come as a part, and every step is handed it. So no part of it is written, though
/// what is carried mentions it. The part that mentions it imports it: no text of `Bb` or `Cc` names it.
#[test]
fn a_module_under_no_plugins_root_is_not_carried() {
    let room = Room::new("text");
    let aa = || {
        vec![(
            "Aa.Uses",
            "pub from Lib use U\nfrom Lib use v\n\nabbrev pub w : U\nw = v\n".to_string(),
        )]
    };
    let bb = || {
        vec![(
            "Bb.Top",
            "pub from Aa.Uses use U\nfrom Aa.Uses use w\n\nabbrev pub x : U\nx = w\n".to_string(),
        )]
    };
    let a = step(&room, "Aa", &["Aa.Uses"], vec![("Aa", aa())], &[]);
    assert!(a.accepted(), "{}", brief(&a));
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    assert_eq!(b.carried, Some(Ok(vec!["Aa.Uses".to_string()])));
    let cc = "from Bb.Top use U, x\n\nabbrev pub y : U\ny = x\n";
    let c = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![
            ("Aa", Vec::new()),
            ("Bb", bb()),
            ("Cc", vec![("Cc.Top", cc.to_string())]),
        ],
        &["Bb"],
    );
    assert!(c.accepted(), "{}", brief(&c));
}

/// What a lower step wrote of a module cannot be used where an import of it was stopped, and the module's error says so in words. Its importers are told where it began all the same, and that
/// error once, as over a chain of texts. Here a bug of antt's stops `Lib`, which every step is handed as a text. Over it stand a part, `Aa.Uses`; a lower step's checked
/// file, `Bb.Top`; and a text, `Cc.Top`.
#[test]
fn what_a_lower_step_wrote_over_a_stopped_import_names_where_it_began() {
    let room = Room::new("began");
    let aa = || {
        vec![(
            "Aa.Uses",
            "pub from Lib use U\nfrom Lib use v\n\nabbrev pub w : U\nw = v\n".to_string(),
        )]
    };
    let bb = || {
        vec![(
            "Bb.Top",
            "pub from Aa.Uses use U\nfrom Aa.Uses use w\n\nabbrev pub x : U\nx = w\n".to_string(),
        )]
    };
    let a = step(&room, "Aa", &["Aa.Uses"], vec![("Aa", aa())], &[]);
    assert!(a.accepted(), "{}", brief(&a));
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let cc = "from Bb.Top use U, x\n\nabbrev pub y : U\ny = x\n";
    A_BUG_STOPS.set(Some("Lib"));
    let c = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![
            ("Aa", Vec::new()),
            ("Bb", bb()),
            ("Cc", vec![("Cc.Top", cc.to_string())]),
        ],
        &["Bb"],
    );
    A_BUG_STOPS.set(None);
    let stopped = |name: &str| {
        let m = c
            .module(name)
            .unwrap_or_else(|| panic!("{name} is reported"));
        m.stopped
            .clone()
            .unwrap_or_else(|| panic!("{name} stopped"))
    };
    let lib = stopped("Lib");
    let began = format!(
        "could not be checked, because of a bug in antt ({})",
        lib.words()
    );
    assert_eq!(
        stopped("Aa.Uses").words(),
        format!(
            "module `Aa.Uses`: it is not at hand, and the part of it from a lower step of the build cannot be used: import Lib not loaded from an artifact (module Lib: {began})"
        )
    );
    assert_eq!(
        stopped("Bb.Top").words(),
        format!(
            "module `Bb.Top`: its checked file, which a lower step of the build wrote, cannot be used: import Aa.Uses not loaded from an artifact (module Aa.Uses: rests on module `Lib`, which {began})"
        )
    );
    // (As data. Each is told anew as antt's fault, since a bug in antt stopped the import: the finding holds the refusal, with its own matter. No step is to be run again: an import cannot be had.)
    for (name, held) in [
        (
            "Aa.Uses",
            r#"{"code":"part-from-a-lower-step-cannot-be-used","module":{"spelled":"Aa.Uses","whole":"Aa.Uses"},"run_it_again":false,"why":{"not_yet_data":"why-of-the-loader"}}"#,
        ),
        (
            "Bb.Top",
            r#"{"code":"checked-file-of-a-lower-step-cannot-be-used","module":{"spelled":"Bb.Top","whole":"Bb.Top"},"run_them_again":false,"why":{"not_yet_data":"why-of-the-loader"}}"#,
        ),
    ] {
        let told: serde_json::Value =
            serde_json::from_str(&super::matter_session::matter_of(&stopped(name))).expect("JSON");
        assert_eq!(
            told["code"], "imported-module-stopped-on-a-fault-of-antt",
            "{name}"
        );
        assert_eq!(
            told["refusal"]["matter"].to_string(),
            held,
            "{name}: {told}"
        );
    }
    let top = stopped("Cc.Top");
    assert_eq!(
        top.words(),
        format!("module `Bb.Top`: rests on module `Lib`, which {began}")
    );
    let [crate::message::Part::ImportRefused(refused)] = top.message.found() else {
        panic!("one part: {:?}", top.message)
    };
    let crate::message::WhyNot::Stopped { bottom, .. } = &refused.why else {
        panic!("a stopped import: {refused:?}")
    };
    assert_eq!((bottom.module(), bottom.error()), ("Lib", &lib));
    // Likewise where `Lib` has an error of its own. What the lower steps wrote says nothing of it in words, and hands it up all the same.
    LIB_NOW
        .with(|text| *text.borrow_mut() = format!("{LIB}\nabbrev pub broken : U\nbroken = ( (\n"));
    let c = step(
        &room,
        "Cd",
        &["Cd.Top"],
        vec![
            ("Aa", Vec::new()),
            ("Bb", bb()),
            ("Cd", vec![("Cd.Top", cc.to_string())]),
        ],
        &["Bb"],
    );
    LIB_NOW.with(|text| *text.borrow_mut() = LIB.to_string());
    let stopped = |name: &str| {
        let m = c
            .module(name)
            .unwrap_or_else(|| panic!("{name} is reported"));
        m.stopped
            .clone()
            .unwrap_or_else(|| panic!("{name} stopped"))
    };
    let lib = stopped("Lib");
    assert_eq!(lib.kind, crate::elab::error::ElabErrorKind::Parse);
    let top = stopped("Bb.Top");
    assert!(!top.words().contains("again"), "{}", top.words());
    assert_eq!(
        stopped("Cd.Top").words(),
        format!(
            "module `Bb.Top`: rests on module `Lib`, which has errors ({})",
            lib.words()
        )
    );
}

/// A part that cannot be used, because another build of antt wrote it or because its items do not load, stops the module
/// that it stands for, with the reason. Nothing is put in its place: the part is a lower step's.
#[test]
fn a_part_that_cannot_be_used_stops_its_module() {
    for (tag, before, put_in, why) in [
        (
            "other-build",
            &b"--@ kernel "[..],
            &b"another-"[..],
            "another build of antt wrote it",
        ),
        (
            "no-items",
            &antt_text::binary::MAGIC[..3],
            b"?",
            "cannot be used",
        ),
    ] {
        let room = Room::new(tag);
        lower_steps(&room, AA_NAT);
        let path = room.0.join("Bb").join("carried").join("Aa.Nat.oantt");
        let part = std::fs::read(&path).expect("a part");
        let at = (part.windows(before.len()).position(|w| w == before)).expect("it is there");
        let forged = match tag {
            "other-build" => [
                &part[..at + before.len()],
                put_in,
                &part[at + before.len()..],
            ]
            .concat(),
            // (a byte of the first cluster's items, in place: the lengths stay)
            _ => [&part[..at], put_in, &part[at + 1..]].concat(),
        };
        let forged = crate::artifact::resealed(&forged).expect("a body line");
        std::fs::write(&path, forged).expect("written");
        let c = step(
            &room,
            "Cc",
            &["Cc.Top"],
            vec![
                ("Aa", Vec::new()),
                ("Bb", vec![("Bb.Top", BB.to_string())]),
                ("Cc", vec![("Cc.Top", CC.to_string())]),
            ],
            &["Bb"],
        );
        assert!(!c.accepted(), "{tag}");
        assert!(brief(&c).contains(why), "{tag}: {}", brief(&c));
        assert!(!room.0.join("Cc").join("Aa.Nat.oantt").exists(), "{tag}");
    }
}

/// What a lower step wrote may meet one of this run's limits as it is taken in: here the stack's, on a thread with a small one, at an item
/// that nests deeply. That is no fault of any text, and antt could not tell: the module is stopped at the limit, and the verdict of
/// each module that is not accepted is the limit's, not the user's. By both roads:
/// - a part, at a cluster that is not its first: the data type's has come in by then;
/// - a lower step's checked file that reaches a part, which is not checked from its text in the file's place.
///
/// Nothing of the lower steps' is touched, and nobody is told to run them again, which would change nothing. A run with room accepts all.
#[test]
fn what_a_lower_step_wrote_meets_a_limit_and_no_text_is_blamed() {
    use crate::elab::error::{ElabErrorKind, Limit};
    use crate::session::Verdict;
    let nest = |inmost: &str| format!("{}{inmost}{}", "s (".repeat(20_000), ")".repeat(20_000));
    let deep_nat = AA_NAT.replace("one = s z", &format!("one = {}", nest("z")));
    let deep_bb = BB
        .replace("from Aa.Nat use N", "from Aa.Nat use N, s")
        .replace("three = two", &format!("three = {}", nest("two")));
    for (tag, nat, bb, stopped) in [
        ("a-part-at-a-limit", &*deep_nat, BB, "Aa.Nat"),
        ("a-file-over-parts-at-a-limit", AA_NAT, &*deep_bb, "Bb.Top"),
    ] {
        let room = Room::new(tag);
        let a = step(
            &room,
            "Aa",
            &["Aa.Nat", "Aa.More"],
            vec![("Aa", aa(nat))],
            &[],
        );
        assert!(a.accepted(), "{tag}: {}", brief(&a));
        let handed = vec![("Aa", aa(nat)), ("Bb", vec![("Bb.Top", bb.to_string())])];
        let b = step(&room, "Bb", &["Bb.Top"], handed, &["Aa"]);
        assert!(b.accepted(), "{tag}: {}", brief(&b));
        let below = || [files(&room.0.join("Aa")), files(&room.0.join("Bb"))];
        let before = below();
        let top = || {
            let handed = vec![
                ("Aa", Vec::new()),
                ("Bb", vec![("Bb.Top", bb.to_string())]),
                ("Cc", vec![("Cc.Top", CC.to_string())]),
            ];
            step(&room, "Cc", &["Cc.Top"], handed, &["Bb"])
        };
        // (The least stack that a budget takes, of which half is its margin: some 50 bytes for each level of the nest, where the
        // kernel's scope pass takes a few hundred. With 16 MiB the step goes through.)
        STACK_NOW.set(Some(2 << 20));
        let c = top();
        STACK_NOW.set(None);
        let at = (c.modules.iter().find(|m| m.name == stopped)).expect("reported");
        let stop = at.stopped.as_ref().expect("it is stopped");
        assert_eq!(
            (&stop.kind, stop.limit),
            (&ElabErrorKind::ResourceLimit, Some(Limit::Stack)),
            "{tag}: {}",
            brief(&c)
        );
        let words = stop.message.finding();
        assert!(
            words.contains("went over one of this run's limits"),
            "{tag}: {words}"
        );
        assert_eq!(
            super::matter_session::matter_of(stop),
            format!(
                r#"{{"code":"taking-in-the-work-of-a-lower-step-met-a-limit","limit":"stack","module":{{"spelled":"{stopped}","whole":"{stopped}"}},"why":{{"not_yet_data":"why-of-the-loader"}}}}"#
            ),
            "{tag}"
        );
        // (the loader's clause, which is no data yet, is what the sentence ends in)
        let Some(crate::matter::Matter::ResourceLimit(found)) = stop.message.matter() else {
            panic!("{tag}: {words}")
        };
        let crate::matter::resource_limit::Finding::TakingInTheWorkOfALowerStepMetALimit {
            why,
            ..
        } = &**found
        else {
            panic!("{tag}: {found:?}")
        };
        let [crate::message::Part::Unsorted(why)] = why.parts() else {
            panic!("{tag}: {why:?}")
        };
        assert_eq!(
            words,
            format!(
                "module `{stopped}`: taking in what a lower step of the build wrote of it went over one of this run's limits: {why}"
            ),
            "{tag}"
        );
        assert!(why.len() > 20, "{tag}: {why}");
        assert!(!brief(&c).contains(" again"), "{tag}: {}", brief(&c));
        let verdicts: Vec<_> = (c.modules.iter().filter(|m| !m.accepted()))
            .map(|m| (m.name.as_str(), m.verdict()))
            .collect();
        assert!(
            verdicts.iter().any(|(name, _)| *name == "Cc.Top"),
            "{tag}: {verdicts:?}"
        );
        assert!(
            verdicts.iter().all(|(_, v)| *v == Verdict::OutOfStack),
            "{tag}: {verdicts:?}"
        );
        assert!(
            before == below(),
            "{tag}: a lower step's directory has changed"
        );
        let c = top();
        assert!(c.accepted(), "{tag}: {}", brief(&c));
    }
}

/// A checked file states the limits that it was made under, and a run with lower ones passes it over: under those the check might not
/// have gone through. A module with a text is then checked from it. A part has none, and a lower step's file that reaches a part cannot be
/// checked again either. So antt cannot tell whether such a module passes under this run's limits, which is no finding against any
/// text: the module is stopped for want of the limit that falls short, and the verdict of each module that is not accepted is that
/// limit's. The stop gives both sets of figures and both ways round. Nothing of the lower steps' is touched. A run under the lower
/// steps' limits accepts all.
#[test]
fn a_check_under_lower_limits_than_a_lower_steps_cannot_tell() {
    use crate::elab::error::Limit;
    use crate::session::Verdict;
    let usual = antt_terms::store::Limits::DEFAULT_MAX_STEPS;
    let room = Room::new("lower-limits");
    STEPS_NOW.set(Some(2 * usual));
    lower_steps(&room, AA_NAT);
    let below = || [files(&room.0.join("Aa")), files(&room.0.join("Bb"))];
    let before = below();
    let top = || {
        let handed = vec![
            ("Aa", Vec::new()),
            ("Bb", vec![("Bb.Top", BB.to_string())]),
            ("Cc", vec![("Cc.Top", CC.to_string())]),
        ];
        step(&room, "Cc", &["Cc.Top"], handed, &["Bb"])
    };
    STEPS_NOW.set(None);
    let c = top();
    let part = (c.modules.iter().find(|m| m.name == "Aa.Nat")).expect("reported");
    let stop = part.stopped.as_ref().expect("it is stopped");
    assert_eq!(stop.limit, Some(Limit::Steps), "{}", brief(&c));
    let words = stop.message.finding();
    for said in [
        &*format!("{} steps", 2 * usual),
        &*format!("{usual} steps"),
        "Give this run those limits, or run the lower steps under this run's",
    ] {
        assert!(words.contains(said), "no {said:?} in {words}");
    }
    for advice in ["step again", "steps again"] {
        assert!(!brief(&c).contains(advice), "{}", brief(&c));
    }
    assert_eq!(
        super::matter_session::matter_of(stop),
        r#"{"code":"work-of-a-lower-step-made-under-higher-limits","limit":"steps","module":{"spelled":"Aa.Nat","whole":"Aa.Nat"},"why":{"not_yet_data":"why-of-the-loader"}}"#
    );
    assert!(stop.message.raising().eq([crate::message::RunLimit::Steps]));
    let verdicts: Vec<_> = (c.modules.iter().filter(|m| !m.accepted()))
        .map(|m| (m.name.as_str(), m.verdict()))
        .collect();
    assert!(
        verdicts.iter().any(|(name, _)| *name == "Cc.Top"),
        "{verdicts:?}"
    );
    assert!(
        verdicts.iter().all(|(_, v)| *v == Verdict::StepLimit),
        "{verdicts:?}"
    );
    assert!(before == below(), "a lower step's directory has changed");
    STEPS_NOW.set(Some(2 * usual));
    let c = top();
    STEPS_NOW.set(None);
    assert!(c.accepted(), "{}", brief(&c));
}

/// Two steps carry parts of `Aa.Nat`, one of them under another step limit. The check above stops at the step limit, whichever step it asks first.
#[test]
fn parts_serve_a_check_only_if_each_does() {
    let usual = antt_terms::store::Limits::DEFAULT_MAX_STEPS;
    let room = Room::new("parts-of-two-limits");
    STEPS_NOW.set(Some(2 * usual));
    lower_steps(&room, AA_NAT);
    STEPS_NOW.set(None);
    std::fs::rename(room.0.join("Bb"), room.0.join("Dd")).expect("moved");
    lower_steps(&room, AA_NAT);
    for below in [["Bb", "Dd"], ["Dd", "Bb"]] {
        let handed = vec![
            ("Aa", Vec::new()),
            ("Bb", vec![("Bb.Top", BB.to_string())]),
            ("Cc", vec![("Cc.Top", CC.to_string())]),
        ];
        let c = step_as(&room, "Cc", &["Cc.Top"], handed, &below, false);
        let top = c.module("Cc.Top").expect("reported").verdict();
        assert_eq!(top, crate::session::Verdict::StepLimit, "{}", brief(&c));
    }
}

/// A lower step's module that reaches no part is checked from its text where its file cannot be taken: here `Bb.Free`, which the top step is
/// handed with a comment more than the lower step saw. On a small stack one declaration of it meets the limit. The module is not
/// stopped, and gets no file. `Bb.Top`, a lower step's file that reaches parts and imports it, can then not be used. That is no fault
/// of any text: its verdict, and that of what imports it, is the limit's, and nobody is told to run the lower steps again. With room
/// the same check accepts all.
#[test]
fn a_limit_at_a_declaration_below_is_no_fault_of_what_imports_it() {
    use crate::elab::error::Limit;
    use crate::session::Verdict;
    // (deep enough for the elaborator to run out of 2 MiB, and not for the reader, which would stop the module: 100 levels pass, and at
    // 800 the reader stops)
    let deep = format!("{}o{}", "up (".repeat(600), ")".repeat(600));
    let free = format!(
        "pub data M : Type 0 where\n  o : M\n  n : M → M\n\nabbrev up : M → M\nup m = n m\n\nabbrev pub deep : M\ndeep = {deep}\n"
    );
    let bb_top = BB.replace("from Aa.Nat use N", "from Aa.Nat use N\nfrom Bb.Free use M");
    let bb = |free: String| vec![("Bb.Free", free), ("Bb.Top", bb_top.clone())];
    let room = Room::new("a-declaration-at-a-limit");
    let a = step(
        &room,
        "Aa",
        &["Aa.Nat", "Aa.More"],
        vec![("Aa", aa(AA_NAT))],
        &[],
    );
    assert!(a.accepted(), "{}", brief(&a));
    let handed = vec![("Aa", aa(AA_NAT)), ("Bb", bb(free.clone()))];
    let b = step(&room, "Bb", &["Bb.Free", "Bb.Top"], handed, &["Aa"]);
    assert!(b.accepted(), "{}", brief(&b));
    let top = || {
        let handed = vec![
            ("Aa", Vec::new()),
            ("Bb", bb(format!("-- a comment\n{free}"))),
            ("Cc", vec![("Cc.Top", CC.to_string())]),
        ];
        step(&room, "Cc", &["Cc.Top"], handed, &["Bb"])
    };
    STACK_NOW.set(Some(2 << 20));
    let c = top();
    STACK_NOW.set(None);
    let of = |name: &str| (c.modules.iter().find(|m| m.name == name)).expect("reported");
    let limits: Vec<_> = (of("Bb.Free").decls.iter().flat_map(|d| &d.errors))
        .map(|e| e.limit)
        .collect();
    assert!(of("Bb.Free").stopped.is_none(), "{}", brief(&c));
    assert_eq!(limits, [Some(Limit::Stack)], "{}", brief(&c));
    let stop = of("Bb.Top").stopped.as_ref().expect("it is stopped");
    assert_eq!(stop.limit, Some(Limit::Stack), "{}", brief(&c));
    assert!(!brief(&c).contains(" again"), "{}", brief(&c));
    let verdicts: Vec<_> = (c.modules.iter().filter(|m| !m.accepted()))
        .map(|m| (m.name.as_str(), m.verdict()))
        .collect();
    assert_eq!(
        verdicts,
        ["Bb.Free", "Bb.Top", "Cc.Top"].map(|name| (name, Verdict::OutOfStack))
    );
    let c = top();
    assert!(c.accepted(), "{}", brief(&c));
}

/// And so through a sound module between the two. `Bb.Mid` imports `Bb.Free`, names nothing of it that met the limit, and is admitted
/// whole. It gets no file all the same, since a file states the hash of each import's, and `Bb.Free` has none. `Bb.Top`, which imports
/// `Bb.Mid` alone, can then not be used, and that too is the limit's doing.
#[test]
fn a_limit_below_travels_through_a_sound_module() {
    use crate::elab::error::Limit;
    use crate::session::Verdict;
    let deep = format!("{}o{}", "up (".repeat(600), ")".repeat(600));
    let free = format!(
        "pub data M : Type 0 where\n  o : M\n  n : M → M\n\nabbrev up : M → M\nup m = n m\n\nabbrev pub deep : M\ndeep = {deep}\n"
    );
    let mid = "from Bb.Free use M, o\n\nabbrev pub small : M\nsmall = o\n".to_string();
    let bb_top = BB.replace(
        "from Aa.Nat use N",
        "from Aa.Nat use N\nfrom Bb.Mid use small",
    );
    let bb = |free: String| {
        vec![
            ("Bb.Free", free),
            ("Bb.Mid", mid.clone()),
            ("Bb.Top", bb_top.clone()),
        ]
    };
    let room = Room::new("a-limit-through-a-sound-module");
    let a = step(
        &room,
        "Aa",
        &["Aa.Nat", "Aa.More"],
        vec![("Aa", aa(AA_NAT))],
        &[],
    );
    assert!(a.accepted(), "{}", brief(&a));
    let handed = vec![("Aa", aa(AA_NAT)), ("Bb", bb(free.clone()))];
    let b = step(
        &room,
        "Bb",
        &["Bb.Free", "Bb.Mid", "Bb.Top"],
        handed,
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let top = || {
        let handed = vec![
            ("Aa", Vec::new()),
            ("Bb", bb(format!("-- a comment\n{free}"))),
            ("Cc", vec![("Cc.Top", CC.to_string())]),
        ];
        step(&room, "Cc", &["Cc.Top"], handed, &["Bb"])
    };
    STACK_NOW.set(Some(2 << 20));
    let c = top();
    STACK_NOW.set(None);
    let of = |name: &str| (c.modules.iter().find(|m| m.name == name)).expect("reported");
    assert!(of("Bb.Mid").accepted(), "{}", brief(&c));
    let stop = of("Bb.Top").stopped.as_ref().expect("it is stopped");
    assert_eq!(stop.limit, Some(Limit::Stack), "{}", brief(&c));
    assert!(!brief(&c).contains(" again"), "{}", brief(&c));
    let verdicts: Vec<_> = (c.modules.iter().filter(|m| !m.accepted()))
        .map(|m| (m.name.as_str(), m.verdict()))
        .collect();
    assert_eq!(
        verdicts,
        ["Bb.Free", "Bb.Top", "Cc.Top"].map(|name| (name, Verdict::OutOfStack))
    );
    let c = top();
    assert!(c.accepted(), "{}", brief(&c));
}

/// A module with an error of its own is not excused by a limit below it. `Bb.Mid` is as above, but for a declaration that is wrong. What
/// imports it is told of errors, and the verdict is the user's.
#[test]
fn an_error_of_its_own_is_not_excused_by_a_limit_below() {
    use crate::session::Verdict;
    let deep = format!("{}o{}", "up (".repeat(600), ")".repeat(600));
    let free = format!(
        "pub data M : Type 0 where\n  o : M\n  n : M → M\n\nabbrev up : M → M\nup m = n m\n\nabbrev pub deep : M\ndeep = {deep}\n"
    );
    let sound = "from Bb.Free use M, o\n\nabbrev pub small : M\nsmall = o\n".to_string();
    let wrong = format!("{sound}\nabbrev pub wrong : M\nwrong = M\n");
    let bb_top = BB.replace(
        "from Aa.Nat use N",
        "from Aa.Nat use N\nfrom Bb.Mid use small",
    );
    let bb = |free: String, mid: &str| {
        vec![
            ("Bb.Free", free),
            ("Bb.Mid", mid.to_string()),
            ("Bb.Top", bb_top.clone()),
        ]
    };
    let room = Room::new("an-error-of-its-own");
    let a = step(
        &room,
        "Aa",
        &["Aa.Nat", "Aa.More"],
        vec![("Aa", aa(AA_NAT))],
        &[],
    );
    assert!(a.accepted(), "{}", brief(&a));
    let handed = vec![("Aa", aa(AA_NAT)), ("Bb", bb(free.clone(), &sound))];
    let b = step(
        &room,
        "Bb",
        &["Bb.Free", "Bb.Mid", "Bb.Top"],
        handed,
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let handed = vec![
        ("Aa", Vec::new()),
        ("Bb", bb(format!("-- a comment\n{free}"), &wrong)),
        ("Cc", vec![("Cc.Top", CC.to_string())]),
    ];
    STACK_NOW.set(Some(2 << 20));
    let c = step(&room, "Cc", &["Cc.Top"], handed, &["Bb"]);
    STACK_NOW.set(None);
    let of = |name: &str| (c.modules.iter().find(|m| m.name == name)).expect("reported");
    for name in ["Bb.Mid", "Bb.Top"] {
        assert_eq!(
            of(name).verdict(),
            Verdict::RejectedUser,
            "{name}: {}",
            brief(&c)
        );
    }
}

/// Over a data type `M` with `a` and `b`: under a step limit below the default it counts as stopped at that limit ([`crate::tests::feels`]).
pub(super) const FEELS: &str = "\nfeels_the_steps : M\nfeels_the_steps = a\n";

/// Under a step limit below the default it counts as stopped at the stack, which no file states ([`crate::tests::feels`]).
const FEELS_THE_STACK: &str = "\nfeels_the_stack : M\nfeels_the_stack = a\n";

/// A limit that a module only FEELS is told upward as that limit. Every step runs under one small step limit. The lower step sees `Bb.Free` as a
/// bare data type. The top step is handed it with [`FEELS_THE_STACK`] below, so it checks it from its text. Then all of `Bb.Free` is admitted, and it gets no checked file, since what it
/// holds is known for this limit alone. So the lower step's file of `Bb.Top`, which imports it, cannot be used. No text is at fault, and to
/// run the lower steps again would not help: a higher limit does. (Once the verdict was the user's.)
#[test]
fn a_limit_that_is_only_felt_is_told_upward_as_that_limit() {
    use crate::elab::error::Limit;
    use crate::session::Verdict;
    let data = "pub data M : Type 0 where\n  a b : M\n";
    let bb_top = BB.replace("from Aa.Nat use N", "from Aa.Nat use N\nfrom Bb.Free use M");
    let bb = |free: String| vec![("Bb.Free", free), ("Bb.Top", bb_top.clone())];
    // all three steps under the step limit `steps`, or the default; `None` if a lower step is not accepted
    let under = |steps: Option<u64>, feels: &str| {
        let room = Room::new(&format!("a-limit-that-is-only-felt-{steps:?}"));
        STEPS_NOW.set(steps);
        let a = step(
            &room,
            "Aa",
            &["Aa.Nat", "Aa.More"],
            vec![("Aa", aa(AA_NAT))],
            &[],
        );
        let handed = vec![("Aa", aa(AA_NAT)), ("Bb", bb(data.to_string()))];
        let b = step(&room, "Bb", &["Bb.Free", "Bb.Top"], handed, &["Aa"]);
        let c = (a.accepted() && b.accepted()).then(|| {
            let handed = vec![
                ("Aa", Vec::new()),
                ("Bb", bb(format!("{data}{feels}"))),
                ("Cc", vec![("Cc.Top", CC.to_string())]),
            ];
            step(&room, "Cc", &["Cc.Top"], handed, &["Bb"])
        });
        STEPS_NOW.set(None);
        c
    };
    // (where the limit is only felt is looked for: each limit is a tenth above the last)
    let only_felt = |feels: &str| {
        let limits = std::iter::successors(Some(2_000u64), |l| Some(l + l / 10));
        let limits = limits.take_while(|l| *l < 1_000_000);
        let felt = |c: &LibraryChecked| {
            let free = (c.modules.iter().find(|m| m.name == "Bb.Free")).expect("reported");
            free.accepted() && free.group_records.iter().any(|g| g.felt_the_limit)
        };
        (limits.filter_map(|l| under(Some(l), feels)).find(felt))
            .expect("at some limit it is only felt")
    };
    // (a file states the step limit, so to feel that one costs nothing)
    let c = only_felt(FEELS);
    assert!(c.accepted(), "{}", brief(&c));
    let c = only_felt(FEELS_THE_STACK);
    let of = |name: &str| (c.modules.iter().find(|m| m.name == name)).expect("reported");
    let stop = of("Bb.Top").stopped.as_ref().expect("it is stopped");
    assert_eq!(stop.limit, Some(Limit::Stack), "{}", brief(&c));
    assert!(!brief(&c).contains(" again"), "{}", brief(&c));
    let verdicts: Vec<_> = (c.modules.iter().filter(|m| !m.accepted()))
        .map(|m| (m.name.as_str(), m.verdict()))
        .collect();
    assert_eq!(
        verdicts,
        ["Bb.Top", "Cc.Top"].map(|name| (name, Verdict::OutOfStack))
    );
    // with room the same hand-over goes through
    let c = under(None, FEELS_THE_STACK).expect("the lower steps are accepted");
    assert!(c.accepted(), "{}", brief(&c));
}

/// A step whose own module only feels a limit is accepted, and writes no checked file of it and no parts. It tells its host so, with the
/// module and the limit ([`LibraryChecked::carried`]): the host is the one that can run the step again with more room, or hand the steps
/// above the library whole.
#[test]
fn a_step_that_only_feels_a_limit_tells_its_host_which() {
    let data = format!("pub data M : Type 0 where\n  a b : M\n{FEELS_THE_STACK}");
    let bb_top = BB.replace("from Aa.Nat use N", "from Aa.Nat use N\nfrom Bb.Free use M");
    let under = |steps: u64| {
        let room = Room::new(&format!("a-step-that-only-feels-a-limit-{steps}"));
        STEPS_NOW.set(Some(steps));
        let a = step(
            &room,
            "Aa",
            &["Aa.Nat", "Aa.More"],
            vec![("Aa", aa(AA_NAT))],
            &[],
        );
        let bb = vec![("Bb.Free", data.to_string()), ("Bb.Top", bb_top.clone())];
        let mut handed = vec![("Aa", aa(AA_NAT)), ("Bb", bb)];
        let roots = ["Bb.Free", "Bb.Top"];
        let b = step(&room, "Bb", &roots, handed.clone(), &["Aa"]);
        handed.push(("Cc", vec![("Cc.Top", CC.to_string())]));
        let c = step(&room, "Cc", &["Cc.Top"], handed, &["Aa", "Bb"]);
        STEPS_NOW.set(None);
        (a.accepted() && b.accepted() && c.accepted()).then_some([b, c])
    };
    // (where the limit is only felt is looked for: each limit is a tenth above the last)
    let limits =
        std::iter::successors(Some(2_000u64), |l| Some(l + l / 10)).take_while(|l| *l < 1_000_000);
    let [b, c] = (limits.filter_map(under))
        .find(|[b, _]| matches!(b.carried, Some(Err(_))))
        .expect("at some limit the step is accepted and writes no parts");
    let (Some(Err(why)), Some(Err(above))) = (&b.carried, &c.carried) else {
        panic!("the step above wrote parts")
    };
    let felt = |m| b.module(m).expect("reported").limit_felt.is_some();
    assert_eq!(["Bb.Free", "Bb.Top"].map(felt), [true, false]);
    // (the step above checks the module again, and names it too)
    assert_eq!(why, above);
    assert_eq!(
        why,
        "no parts were written: no checked file could be written for module Bb.Free: FeltTheLimit: its check came close to a limit of this run (`stack`), so what it holds is known for this limit alone; a run with more room can write the file"
    );
}

/// A step's own module meets the byte budget. It has a file, and the steps above take that under the same budget. Under a larger one nothing is taken that rests on it: here `Cc` gets
/// nothing of `Aa`, since only a body that is left out names it. So too where `Bb` was first checked by a run that carries nothing, and where `Aa` is the archive of such a run.
#[test]
fn what_rests_on_a_module_that_met_the_byte_budget_serves_that_budget_alone() {
    fn build(top: u64, kept: bool, carries: bool) {
        let text = |name: &str, body: &str| {
            format!("from Lib use U, u\n\npub {name} : U\n{name} = {body}\n")
        };
        let aa = vec![
            ("Aa.Free", text("feels_the_bytes", "u")),
            ("Aa.Mid", text("mid", "Aa.Free.feels_the_bytes")),
        ];
        let bb = vec![("Bb.Top", text("b", "Aa.Mid.mid"))];
        let cc = vec![("Cc.Top", text("c", "Bb.Top.b"))];
        let room = Room::new("met-bytes-below");
        GIB_NOW.set(2);
        let handed = vec![("Aa", aa.clone())];
        let a = step_as(&room, "Aa", &["Aa.Mid"], handed, &[], carries);
        let handed = || vec![("Aa", aa.clone()), ("Bb", bb.clone())];
        if kept {
            step_as(&room, "Bb", &["Bb.Top"], handed(), &["Aa"], false);
        }
        SHOWS.set(Some("Aa.Mid"));
        let b = step(&room, "Bb", &["Bb.Top"], handed(), &["Aa"]);
        SHOWS.set(None);
        // (a part says so too, also when it is joined with one that does not)
        let part = std::fs::read(room.0.join("Bb/carried/Aa.Mid.oantt")).expect("carried");
        let word = part
            .windows(6)
            .position(|it| it == b" alone")
            .expect("said");
        let silent = [&part[..word], &part[word + 6..]].concat();
        let silent = crate::artifact::resealed(&silent).expect("a part");
        let both =
            crate::carried::joined(&[(silent.into(), 0), (part.into(), 1)]).expect("they agree");
        let head = crate::artifact::Header::parse(&both).expect("a head");
        assert!(head.made_under.iter().all(|it| it.bytes_alone));
        let free = b.module("Aa.Free").expect("reported");
        assert!(free.origin.taken_from_its_file().is_some());
        assert!(a.accepted() && matches!(b.carried, Some(Ok(_))));
        GIB_NOW.set(top);
        let handed = vec![("Aa", Vec::new()), ("Bb", bb.clone()), ("Cc", cc)];
        let c = step(&room, "Cc", &["Cc.Top"], handed, &["Bb"]);
        GIB_NOW.set(8);
        assert_eq!(c.accepted(), top == 2, "{top}, {kept}: {}", brief(&c));
    }
    for (top, kept) in [(2, false), (3, false), (2, true), (3, true)] {
        build(top, kept, true);
    }
    super::below::archive::over_archives(&[|| build(2, false, false), || build(3, false, false)]);
}

/// Where the library below is handed over too, its plug-in supplies its modules, their own checked files are taken, and
/// the parts of them are not looked at: all of a module is there. So also where a part lies at the place of the module's own
/// checked file: it is passed over, and the module is checked from its text.
#[test]
fn a_module_that_is_at_hand_is_not_taken_from_a_part() {
    SESSION_WANTED.set(true);
    for misplaced in [false, true] {
        let room = Room::new(&format!("at-hand-{misplaced}"));
        lower_steps(&room, AA_NAT);
        if misplaced {
            let part = room.0.join("Bb").join("carried").join("Aa.Nat.oantt");
            std::fs::copy(part, room.0.join("Aa").join("Aa.Nat.oantt")).expect("copied");
        }
        let c = step(
            &room,
            "Cc",
            &["Cc.Top"],
            vec![
                ("Aa", aa(AA_NAT)),
                ("Bb", vec![("Bb.Top", BB.to_string())]),
                ("Cc", vec![("Cc.Top", CC.to_string())]),
            ],
            &["Bb", "Aa"],
        );
        assert!(c.accepted(), "{misplaced}: {}", brief(&c));
        let holds = |name: &str| c.globals.lookup(name).is_some();
        assert!(
            holds("Aa.Nat.unread") && holds("Aa.More.idle"),
            "{misplaced}"
        );
        let loaded = matches!(
            c.module("Aa.Nat").expect("reported").origin,
            ModuleOrigin::Artifact { .. }
        );
        assert_eq!(loaded, !misplaced);
    }
}

/// What `Bb` passes on by `pub use` can be named above it, and comes with what stands under it: `Cc` matches on a data type of `Aa`
/// by its constructors, which takes the type's derived definitions, and projects a field of a record of `Aa`.
#[test]
fn what_is_passed_on_comes_with_what_stands_under_it() {
    let room = Room::new("passed-on");
    let nat = format!("{AA_NAT}\npub record Pair : Type 0 where\n  pub fst : N\n  pub snd : N\n");
    let a = step(
        &room,
        "Aa",
        &["Aa.Nat", "Aa.More"],
        vec![("Aa", aa(&nat))],
        &[],
    );
    assert!(a.accepted(), "{}", brief(&a));
    let bb = "pub from Aa.Nat use N, z, s, Pair\n\nabbrev pub both : Pair\nboth = record { fst = z ; snd = s z }\n";
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa(&nat)), ("Bb", vec![("Bb.Top", bb.to_string())])],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let cc = "from Bb.Top use N, z, s, Pair, both\n\nabbrev pub Path : (A : Type 0) → A → A → Type 0\nPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\nabbrev pub pred : N → N\npred z = z\npred (s n) = n\n\nabbrev pub p : Path N (pred both.snd) z\np = λ i. z\n";
    let c = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![
            ("Aa", Vec::new()),
            ("Bb", vec![("Bb.Top", bb.to_string())]),
            ("Cc", vec![("Cc.Top", cc.to_string())]),
        ],
        &["Bb"],
    );
    assert!(c.accepted(), "{}", brief(&c));
    let origin = &c.module("Bb.Top").expect("reported").origin;
    assert!(
        matches!(origin, ModuleOrigin::Artifact { .. }),
        "{origin:?}"
    );
}

/// The same with modules that their plug-in FILLS with groups, four steps high. Each step is handed the step below it alone: what
/// `Cc` carries of `Aa` it has from `Bb`'s parts, and `Dd` has it from `Cc`'s.
#[test]
fn filled_modules_come_as_parts_and_are_carried_on() {
    let room = Room::new("filled");
    let aa_all = || {
        let mut all = aa(AA_NAT);
        all.push(("Aa.Gen", "filled: g : Aa.Nat.N = Aa.More.two".to_string()));
        all
    };
    // (nothing can be named through a part, so `Cc` has the type's name from a module of `Bb` that passes it on)
    let bb = || {
        vec![
            ("Bb.Gen", "filled: h : Aa.Nat.N = Aa.Gen.g".to_string()),
            ("Bb.Api", "pub from Aa.Nat use N\n".to_string()),
        ]
    };
    let cc = || vec![("Cc.Gen", "filled: k : Bb.Api.N = Bb.Gen.h".to_string())];
    // (a proof by computation: it opens `k`, `h`, `g`, `two` and `one`)
    let dd = "from Cc.Gen use k\n\nabbrev pub Path : (A : Type 0) → A → A → Type 0\nPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\nabbrev pub same : Path _ k k\nsame = λ i. k\n";
    let a = step(&room, "Aa", &["Aa.Gen"], vec![("Aa", aa_all())], &[]);
    assert!(a.accepted(), "{}", brief(&a));
    let b = step(
        &room,
        "Bb",
        &["Bb.Gen", "Bb.Api"],
        vec![("Aa", aa_all()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let all_of_aa = ["Aa.Gen", "Aa.More", "Aa.Nat"].map(str::to_string).to_vec();
    assert_eq!(b.carried, Some(Ok(all_of_aa.clone())));
    let c = step(
        &room,
        "Cc",
        &["Cc.Gen"],
        vec![("Aa", Vec::new()), ("Bb", bb()), ("Cc", cc())],
        &["Bb"],
    );
    assert!(c.accepted(), "{}", brief(&c));
    let of_bb = ["Bb.Api", "Bb.Gen"].map(str::to_string).to_vec();
    assert_eq!(c.carried, Some(Ok([all_of_aa, of_bb].concat())));
    let d = step(
        &room,
        "Dd",
        &["Dd.Top"],
        vec![
            ("Aa", Vec::new()),
            ("Bb", Vec::new()),
            ("Cc", cc()),
            ("Dd", vec![("Dd.Top", dd.to_string())]),
        ],
        &["Cc"],
    );
    assert!(d.accepted(), "{}", brief(&d));
    let holds = |name: &str| d.globals.lookup(name).is_some();
    assert!(holds("Aa.Gen.g") && holds("Aa.Nat.one") && !holds("Aa.Nat.unread"));
    // a part of a module says the same whether its writer had the module whole or as a part
    for part in ["Aa.Gen.oantt", "Aa.More.oantt", "Aa.Nat.oantt"] {
        let of = |step: &str| {
            std::fs::read(room.0.join(step).join("carried").join(part)).expect("a part")
        };
        assert!(of("Bb") == of("Cc"), "{part}");
    }
}

/// The members of a cached set wait until the set is taken: also under plug-ins, in a step that carries, for a filled module, and where they lie in parts.
#[test]
fn a_sets_members_wait_until_the_set_is_taken_or_handed_on() {
    let one = |x: &str| {
        format!(
            "from Aa.C use C\n\npub data T : Type 0 where\n  t : T\n\ninstance abbrev pub {x} : C T\n{x} = record {{ v = t }}\n\nabbrev pub got : ⦃c : C T⦄ → T\ngot ⦃c⦄ = c.v\n\nabbrev pub u : T\nu = t\n"
        )
    };
    let sets = "pub from Aa.One use T, got\n\npub instances all = (Aa.One.one, Aa.Two.two)\n\npub ruleset rules = (Aa.Two.u)\n\nabbrev pub k : Type 0\nk = T\n";
    let aa = || {
        let class = "pub record C (A : Type 0) : Type 0 where\n  pub v : A\n";
        let all = [("Aa.C", class), ("Aa.Sets", sets)].map(|(n, s)| (n, s.to_string()));
        Vec::from_iter(
            all.into_iter()
                .chain([("Aa.One", one("one")), ("Aa.Two", one("two"))]),
        )
    };
    let went = |c: &LibraryChecked| {
        assert!(c.accepted() && c.first_attempt.is_none(), "{}", brief(c));
        c.globals.lookup_data("Aa.Two.T").is_some()
    };
    for (k, (top, takes)) in [
        ("from Aa.Sets use k\n\npub x : Type 0\nx = k\n", false),
        ("pub from Aa.Sets use all\n", true),
        ("pub instances h = (Aa.Sets.all)\n", true),
        ("mod In where\n  ruleset h = (Aa.Sets.rules)\n", true),
        ("mod In where\n  ruleset h = (Aa.Two.u)\n", true),
        ("filled: x : Aa.One.T = Aa.One.got uses Aa.Sets.all", true),
        ("filled: x : Aa.One.T = Aa.One.u uses Aa.Sets.k", false),
    ]
    .into_iter()
    .enumerate()
    {
        AS_TEXTS.set(if top.starts_with("mod") { &["Bb"] } else { &[] });
        let run = |room: &Room| {
            let bb = vec![("Bb.Top", top.to_string())];
            let handed = vec![("Aa", aa()), ("Bb", bb)];
            let took = went(&step(room, "Bb", &["Bb.Top"], handed, &["Aa"]));
            (took, files(&room.0.join("Bb/carried")))
        };
        let [lean, full] = ["lean", "full"].map(|it| Room::new(&format!("set-{it}-{k}")));
        for room in [&lean, &full] {
            went(&step(room, "Aa", &["Aa.Sets"], vec![("Aa", aa())], &[]));
        }
        let (made, kept) = (run(&lean), run(&lean));
        SESSION_WANTED.set(true);
        let whole = run(&full);
        SESSION_WANTED.set(false);
        assert_eq!((made.0, kept.0), (takes, takes), "{top}");
        assert!(made.1 == whole.1 && kept.1 == whole.1, "{top}");
    }
    AS_TEXTS.set(&[]);
    let room = Room::new("set-over-parts");
    let bb = || vec![("Bb.Sets", sets.to_string())];
    went(&step(&room, "Aa", &["Aa.Sets"], vec![("Aa", aa())], &[]));
    let handed = vec![("Aa", aa()), ("Bb", bb())];
    went(&step(&room, "Bb", &["Bb.Sets"], handed, &["Aa"]));
    for (top, takes) in [
        ("from Bb.Sets use k\n\npub x : Type 0\nx = k\n", false),
        ("from Bb.Sets use T, got, all\n\npub x : T\nx = got\n", true),
    ] {
        let cc = vec![("Cc.Top", top.to_string())];
        let handed = vec![("Aa", Vec::new()), ("Bb", bb()), ("Cc", cc)];
        let c = step_as(&room, "Cc", &["Cc.Top"], handed, &["Bb"], false);
        assert_eq!(went(&c), takes, "{top}");
    }
}

/// A module that a kept file has only seen gets the part that it got when the file was made.
#[test]
fn a_part_of_a_module_that_was_only_seen_keeps_its_bytes() {
    let aa = |s1: &str| {
        let h = "from Aa.C use U\n\npub e : (y : U) → Path U y y\ne y = λ j. y\n";
        let s0 = "pub from Aa.C use U\n\npub ruleset r = (Aa.H.e)\n\npub v : U\nv = U.u\n";
        let c = "pub data U : Type 0 where\n  u : U\n";
        let all = [("Aa.C", c), ("Aa.H", h), ("Aa.S0", s0), ("Aa.S1", s1)];
        Vec::from(all.map(|(name, text)| (name, text.to_string())))
    };
    let s = "pub ruleset s = (Aa.H.e)\n";
    for (k, names_it) in ["pub ruleset r = (Aa.S0.r)\n", "w : Aa.C.U\nw = Aa.S0.v\n"]
        .into_iter()
        .enumerate()
    {
        let (room, s1) = (Room::new(&format!("only-seen-{k}")), [s, names_it].concat());
        step(&room, "Aa", &["Aa.S1"], vec![("Aa", aa(&s1))], &[]);
        let top = "pub from Aa.C use U\n\npub ruleset t = (Aa.S1.s)\n";
        let [made, kept] = [(); 2].map(|()| {
            let handed = vec![("Aa", aa(&s1)), ("Ee", vec![("Ee.S", top.to_string())])];
            assert!(step(&room, "Ee", &["Ee.S"], handed, &["Aa"]).accepted());
            files(&room.0.join("Ee/carried"))
        });
        assert!(made == kept, "{names_it}");
    }
}

/// A module under no plug-in's root that imports a lower module under one: a later step would be handed the first and not the
/// second. What such a module mentions is not followed, so the step writes no parts, and says why.
#[test]
fn a_text_module_over_a_lower_plugins_module_stops_the_carrying() {
    let room = Room::new("text-over");
    let aa = || {
        vec![(
            "Aa.Base",
            "pub data B : Type 0 where\n  b : B\n".to_string(),
        )]
    };
    let a = step(&room, "Aa", &["Aa.Base"], vec![("Aa", aa())], &[]);
    assert!(a.accepted(), "{}", brief(&a));
    let bb = "from Over use c\nfrom Aa.Base use B\n\nabbrev pub d : B\nd = c\n";
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa()), ("Bb", vec![("Bb.Top", bb.to_string())])],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let why = b.carried.expect("it was asked").expect_err("no parts");
    assert!(
        why.contains("module Over") && why.contains("imports Aa.Base"),
        "{why}"
    );
    assert!(!room.0.join("Bb").join("carried").exists());
}

/// A file that the check's OWN cache directory has kept from an earlier run is a second snapshot by design, so it is held to what it
/// read of a module that came as a part. `Cc`'s proof computes through `Bb`'s `three` down to the body of `Aa.Nat.one`. That body is
/// edited; the steps for `Aa` and `Bb` run again and pass, and of all that `Cc` is handed only `Bb`'s part of `Aa.Nat` moves. The step for
/// `Cc`, run again over its own directory, checks its module again and refuses the proof, as a check from nothing does. The test runs that step
/// both ways, since one that does not carry could leave its kept file unopened.
#[test]
fn a_kept_file_of_the_checks_own_is_held_to_what_it_read_of_a_part() {
    for carries in [true, false] {
        a_kept_file_is_held(carries);
    }
}

fn a_kept_file_is_held(carries: bool) {
    let bb =
        "pub from Aa.Nat use N, z, s\nfrom Aa.More use two\n\nabbrev pub three : N\nthree = two\n";
    let cc = "from Bb.Top use N, z, s, three\n\nabbrev pub Path : (A : Type 0) → A → A → Type 0\nPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\npub computed : Path N three (s (s z))\ncomputed = λ i. s (s z)\n";
    let steps = |room: &Room, nat: &str| {
        let a = step(
            room,
            "Aa",
            &["Aa.Nat", "Aa.More"],
            vec![("Aa", aa(nat))],
            &[],
        );
        assert!(a.accepted(), "{}", brief(&a));
        let b = step(
            room,
            "Bb",
            &["Bb.Top"],
            vec![("Aa", aa(nat)), ("Bb", vec![("Bb.Top", bb.to_string())])],
            &["Aa"],
        );
        assert!(b.accepted(), "{}", brief(&b));
        step_as(
            room,
            "Cc",
            &["Cc.Top"],
            vec![
                ("Aa", Vec::new()),
                ("Bb", vec![("Bb.Top", bb.to_string())]),
                ("Cc", vec![("Cc.Top", cc.to_string())]),
            ],
            &["Bb"],
            carries,
        )
    };
    let edited = AA_NAT.replace("one = s z", "one = s (s z)");
    assert_ne!(edited, AA_NAT);
    let from_nothing = steps(&Room::new(&format!("kept-fresh-{carries}")), &edited);
    assert!(
        !from_nothing.accepted(),
        "PREMISE: after the edit the proof is false"
    );
    let room = Room::new(&format!("kept-{carries}"));
    let first = steps(&room, AA_NAT);
    assert!(first.accepted(), "{}", brief(&first));
    // (the control: with nothing edited the kept file is taken)
    let again = steps(&room, AA_NAT);
    let origin = &again.module("Cc.Top").expect("reported").origin;
    assert!(
        matches!(origin, ModuleOrigin::Artifact { .. }),
        "{origin:?}"
    );
    let after = steps(&room, &edited);
    assert!(!after.accepted(), "{carries}: a stale proof was kept");
}

/// What a check is handed from lower steps need not come from one state of the sources. Here it does not. In the first snapshot
/// `x = z`. In the second `x = s z`, and a lemma `y` says that `x` is `s z`. `Bb` was checked over the first and mentions `x`; `Bd` was checked
/// over the second and passes `y` on. Each step is honest, and no byte is forged. `Cc` is handed both. With the first snapshot's `x`
/// beside the second's `y` it could prove that `z` is `s z`, and did, until two copies were compared.
#[test]
fn two_parts_that_differ_in_what_both_hold_are_refused() {
    let path = "abbrev pub Path : (A : Type 0) → A → A → Type 0\nPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\n";
    let snapshot = |x: &str, lemma: &str| {
        let mut all = aa(AA_NAT);
        all.push((
            "Aa.Base",
            format!("from Aa.Nat use N, z, s\n\n{path}abbrev pub x : N\nx = {x}\n{lemma}"),
        ));
        all
    };
    let bb = "pub from Aa.Nat use N, z, s\npub from Aa.Base use Path\nfrom Aa.Base use x\n\nabbrev pub mine : N\nmine = x\n";
    let bd = "pub from Aa.Base use y\n";
    let cc =
        "from Bb.Top use N, z, s, Path\nfrom Bd.Top use y\n\npub bad : Path N z (s z)\nbad = y\n";
    let verdict = |tag: &str, bb: &str, below: [&str; 2]| {
        let room = Room::new(tag);
        for (own, top, text, aa) in [
            ("Bb", "Bb.Top", bb, snapshot("z", "")),
            (
                "Bd",
                "Bd.Top",
                bd,
                snapshot("s z", "\npub y : Path N x (s z)\ny = λ i. s z\n"),
            ),
        ] {
            let a = step(&room, "Aa", &["Aa.Base"], vec![("Aa", aa.clone())], &[]);
            assert!(a.accepted(), "{}", brief(&a));
            let b = step(
                &room,
                own,
                &[top],
                vec![("Aa", aa), (own, vec![(top, text.to_string())])],
                &["Aa"],
            );
            assert!(b.accepted(), "{}", brief(&b));
        }
        let c = step(
            &room,
            "Cc",
            &["Cc.Top"],
            vec![
                ("Aa", Vec::new()),
                ("Bb", vec![("Bb.Top", bb.to_string())]),
                ("Bd", vec![("Bd.Top", bd.to_string())]),
                ("Cc", vec![("Cc.Top", cc.to_string())]),
            ],
            &below,
        );
        (c.accepted(), brief(&c))
    };
    let (first, second) = (
        verdict("mix-0", bb, ["Bb", "Bd"]),
        verdict("mix-1", bb, ["Bd", "Bb"]),
    );
    // (both hold `x`, and differ in it: in whichever order they are listed, neither is used)
    for refused in [first, second] {
        assert!(!refused.0);
        let words = "two of them carry different copies of Aa.Base.x";
        assert!(refused.1.contains(words), "{}", refused.1);
    }
    // (so also where `Bb` has opened `x`)
    let opened = format!("{bb}\npub held : Path N x z\nheld = λ i. z\n");
    let caught = verdict("mix-2", &opened, ["Bd", "Bb"]);
    assert!(!caught.0);
    assert!(caught.1.contains("disagree"), "{}", caught.1);
}

/// A carried item is taken only where all that it rests on is what it was where it was checked, and that reaches outside the parts. A lemma of
/// `Aa` computes down to the body of `Lib.v`, an item of a module that every step has for itself. That body is edited, and the step for `Cc`
/// is run alone, over what the steps for `Aa` and `Bb` wrote before the edit. The lemma is false now. There is one copy of everything, and no
/// checked file that `Cc` is handed read `v`: what catches it is the hash that the lemma's cluster states.
#[test]
fn a_part_is_held_to_what_its_items_rest_on_outside_the_parts() {
    let room = Room::new("rests");
    let path = "abbrev pub Path : (A : Type 0) → A → A → Type 0\nPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\n";
    let aa = || {
        vec![(
            "Aa.Uses",
            format!(
                "pub from Lib use U, u\nfrom Lib use v\n\n{path}abbrev pub w : U\nw = v\n\npub lemma : Path U w u\nlemma = λ i. u\n"
            ),
        )]
    };
    let bb = || vec![("Bb.Top", "pub from Aa.Uses use lemma\n".to_string())];
    let a = step(&room, "Aa", &["Aa.Uses"], vec![("Aa", aa())], &[]);
    assert!(a.accepted(), "{}", brief(&a));
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let top = |tag: &'static str| {
        step(
            &room,
            tag,
            &[["Cc.Top", "Cd.Top"][usize::from(tag == "Cd")]],
            vec![
                ("Aa", Vec::new()),
                ("Bb", bb()),
                (
                    tag,
                    vec![(
                        ["Cc.Top", "Cd.Top"][usize::from(tag == "Cd")],
                        "pub from Bb.Top use lemma\n".to_string(),
                    )],
                ),
            ],
            &["Bb"],
        )
    };
    let before = top("Cc");
    assert!(before.accepted(), "{}", brief(&before));
    LIB_NOW.with(|text| {
        let edited = LIB
            .replace("  u : U\n", "  u : U\n  u2 : U\n")
            .replace("v = u\n", "v = u2\n");
        assert_ne!(edited, LIB);
        *text.borrow_mut() = edited;
    });
    let after = top("Cd");
    assert!(!after.accepted());
    let words = "what Aa.Uses.lemma rests on is not here what it was in the step that carried it";
    assert!(
        brief(&after).contains(words) || brief(&after).contains("rests on is not here"),
        "{}",
        brief(&after)
    );
}

const HEAD: &str = "pub data N : Type 0 where\n  z : N\n  s : N → N\n\nabbrev pub Path : (A : Type 0) → A → A → Type 0\nPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\n";

/// `Aa.Base` with two data types declared together, the first under the name `first`, the second with its constructors in the order given; `f` sends
/// the second type's first constructor to `z` and the other to `s z`, and `k` is `ca`.
fn two_types(first: &str, one: &str, two: &str) -> Vec<(&'static str, String)> {
    let text = format!(
        "{HEAD}mutual\n  pub data {first} : Type 0 where\n    p : {first}\n  pub data T2 : Type 0 where\n    {one} : T2\n    {two} : T2\n\nabbrev pub f : T2 → N\nf {one} = z\nf {two} = s z\n\nabbrev pub k : T2\nk = ca\n"
    );
    vec![("Aa.Base", text)]
}

/// A lower step's checked file that reaches a part is taken only where all that its items rest on is what its own step stated. (On each of these
/// roads `Cc` was made to prove that `s z` is `z`, under one rule or another for which recorded reads to ask.) In the first state of `Aa`,
/// `f k` is `z`, and `Bb` proves so. The second state renames the first of two types that are declared together and swaps the constructors of
/// the second: `f` and `k` hash as before, and `f k` is `s z`. `Bb`'s read of the declaration goes by the first type's name, which the second
/// state's parts do not have; its items reach the declaration by the second type's.
#[test]
fn a_lower_steps_file_is_held_to_what_its_items_rest_on() {
    let (one, two) = (
        || two_types("T1", "ca", "cb"),
        || two_types("T0", "cb", "ca"),
    );
    let top = "pub from Aa.Base use N, z, s, Path\nfrom Aa.Base use f, k\n\npub thm : Path N (f k) z\nthm = λ i. z\n";
    let passes = "pub from Aa.Base use N, z, s, Path, f, k\n";
    // (It reads the first type, in an annotation that is compared and dropped, and mentions nothing of it. The annotation stands in a signature: one in
    // a body stays in the term, and the item would mention the type.)
    let reads = "use Aa.Base\nfrom Aa.Base use N, z\n\nabbrev K : Type 0 → Type 0\nK _ = N\n\nabbrev ap : (N → Type 0) → N → Type 0\nap F a = F a\n\npub d : ap (λ (x : K Base.T1). N) z → N\nd = λ x. x\n";
    let cc = "from Bb.Top use N, z, s, Path, thm\n\npub bad : Path N (s z) z\nbad = thm\n";
    let aa = |room: &Room, state: Vec<(&'static str, String)>| {
        let a = step(room, "Aa", &["Aa.Base"], vec![("Aa", state)], &[]);
        assert!(a.accepted(), "{}", brief(&a));
    };
    // (a file for which no hash is stated has its reads of rows, types, bodies and members asked as ever)
    let (a_read, another) = (
        "interface Aa.Base.T1 reads differently",
        "is not here what it was in the step that checked this module",
    );
    let refused = |tag: &str,
                   room: &Room,
                   handed: Vec<(&'static str, Vec<(&'static str, String)>)>,
                   below: &[&str],
                   why: &str| {
        let mut all = vec![("Aa", Vec::new()), ("Cc", vec![("Cc.Top", cc.to_string())])];
        all.extend(handed);
        let c = step(room, "Cc", &["Cc.Top"], all, below);
        assert!(!c.accepted(), "{tag}");
        let said = brief(&c);
        let words = "its checked file, which a lower step of the build wrote, cannot be used";
        // (the directory of a step that wrote no parts is a plain cache: its module is made again, and refused)
        let stopped = said.contains(words) || tag == "rests-2" || tag == "rests-3";
        assert!(stopped && said.contains(why), "{tag}: {said}");
    };
    // Bb's files of the first state beside Bd's parts of the second, and beside the parts of a third step, of the first state, that read
    // what Bb read. Of Bb's folder `carried`: all is there but its parts; nothing is there; its step wrote none.
    for (tag, carries, removed, why) in [
        ("rests-0", true, ".oantt", another),
        ("rests-1", true, "", a_read),
        ("rests-2", false, "", a_read),
    ] {
        let room = Room::new(tag);
        let bb = || vec![("Bb.Top", top.to_string())];
        let bd = || vec![("Bd.Top", passes.to_string())];
        let de = || vec![("De.Top", reads.to_string())];
        aa(&room, one());
        let b = step_as(
            &room,
            "Bb",
            &["Bb.Top"],
            vec![("Aa", one()), ("Bb", bb())],
            &["Aa"],
            carries,
        );
        assert!(b.accepted(), "{}", brief(&b));
        let e = step(
            &room,
            "De",
            &["De.Top"],
            vec![("Aa", one()), ("De", de())],
            &["Aa"],
        );
        assert!(e.accepted(), "{}", brief(&e));
        aa(&room, two());
        let d = step(
            &room,
            "Bd",
            &["Bd.Top"],
            vec![("Aa", two()), ("Bd", bd())],
            &["Aa"],
        );
        assert!(d.accepted(), "{}", brief(&d));
        let carried = room.0.join("Bb").join("carried");
        for (path, _) in files(&carried)
            .into_iter()
            .filter(|(path, _)| path.to_string_lossy().ends_with(removed))
        {
            std::fs::remove_file(carried.join(path)).expect("removed");
        }
        refused(
            tag,
            &room,
            vec![("Bb", bb()), ("Bd", bd())],
            &["Bb", "Bd", "De"],
            why,
        );
    }
    // one directory, every step carrying: one module of Bb was checked before the edit, another alone after it, which takes the first one's file away
    let room = Room::new("rests-3");
    let bb = || vec![("Bb.Top", top.to_string()), ("Bb.Two", passes.to_string())];
    aa(&room, one());
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", one()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    aa(&room, two());
    let b = step(
        &room,
        "Bb",
        &["Bb.Two"],
        vec![("Aa", two()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let gone = "with no usable checked file";
    refused("rests-3", &room, vec![("Bb", bb())], &["Bb"], gone);
}

/// WHAT STILL RESTS ON ONE SNAPSHOT, kept as a test so that nobody need argue it: not whether an item is well typed, but that what a check is
/// handed is of one state of the sources. Two whole lower outputs of two states of `Aa` that share nothing in which they differ. No test can tell:
/// a step's output keeps its bytes across states that differ in nothing that it carries, which is the point of it, so it holds no mark of
/// the state. First, only the fixities of two operators differ; `Bb` passes one operator on and `Bd` the other. `Cc`'s text is then read as in
/// neither state, and is accepted where either state alone refuses it. Then two definitions differ, and each output passes one on: what
/// `Cc` proves of the two is true of the items that it was handed, and of neither state.
#[test]
fn lower_outputs_of_two_states_that_share_nothing_pass() {
    let ops = |(p, q): (u32, u32)| {
        let text = format!(
            "{HEAD}infixl {p} ◌⊕◌\nabbrev pub ◌⊕◌ : N → N → N\na ⊕ b = a\n\ninfixl {q} ◌⊗◌\nabbrev pub ◌⊗◌ : N → N → N\na ⊗ b = b\n"
        );
        vec![("Aa.Ops", text)]
    };
    let bb = "pub from Aa.Ops use N, z, s, Path, ◌⊗◌\n";
    let bd = "pub from Aa.Ops use ◌⊕◌\n";
    let cc = "from Bb.Top use N, z, s, Path, ◌⊗◌\nfrom Bd.Top use ◌⊕◌\n\npub wrong : Path N (z ⊕ z ⊗ s z) (s z)\nwrong = λ i. s z\n";
    let accepted = |tag: &str, for_bb: (u32, u32), for_bd: (u32, u32)| {
        let room = Room::new(tag);
        for (own, top, text, state) in [("Bb", "Bb.Top", bb, for_bb), ("Bd", "Bd.Top", bd, for_bd)]
        {
            let a = step(&room, "Aa", &["Aa.Ops"], vec![("Aa", ops(state))], &[]);
            assert!(a.accepted(), "{}", brief(&a));
            let b = step(
                &room,
                own,
                &[top],
                vec![("Aa", ops(state)), (own, vec![(top, text.to_string())])],
                &["Aa"],
            );
            assert!(b.accepted(), "{}", brief(&b));
        }
        let handed = vec![
            ("Aa", Vec::new()),
            ("Bb", vec![("Bb.Top", bb.to_string())]),
            ("Bd", vec![("Bd.Top", bd.to_string())]),
            ("Cc", vec![("Cc.Top", cc.to_string())]),
        ];
        step(&room, "Cc", &["Cc.Top"], handed, &["Bb", "Bd"]).accepted()
    };
    assert!(!accepted("rows-0", (6, 7), (6, 7)));
    assert!(!accepted("rows-1", (8, 9), (8, 9)));
    assert!(accepted("rows-2", (6, 7), (8, 9)));
    let defs = |v: &str| {
        vec![(
            "Aa.Defs",
            format!("{HEAD}abbrev pub x : N\nx = {v}\n\nabbrev pub y : N\ny = {v}\n"),
        )]
    };
    let (bb, bd) = (
        "pub from Aa.Defs use N, z, s, Path, x\n",
        "pub from Aa.Defs use y\n",
    );
    let cc = "from Bb.Top use N, z, s, Path, x\nfrom Bd.Top use y\n\npub apart : Path N (s x) y\napart = λ i. s z\n";
    let accepted = |tag: &str, for_bb: &str, for_bd: &str| {
        let room = Room::new(tag);
        for (own, top, text, state) in [("Bb", "Bb.Top", bb, for_bb), ("Bd", "Bd.Top", bd, for_bd)]
        {
            let a = step(&room, "Aa", &["Aa.Defs"], vec![("Aa", defs(state))], &[]);
            assert!(a.accepted(), "{}", brief(&a));
            let b = step(
                &room,
                own,
                &[top],
                vec![("Aa", defs(state)), (own, vec![(top, text.to_string())])],
                &["Aa"],
            );
            assert!(b.accepted(), "{}", brief(&b));
        }
        let handed = vec![
            ("Aa", Vec::new()),
            ("Bb", vec![("Bb.Top", bb.to_string())]),
            ("Bd", vec![("Bd.Top", bd.to_string())]),
            ("Cc", vec![("Cc.Top", cc.to_string())]),
        ];
        step(&room, "Cc", &["Cc.Top"], handed, &["Bb", "Bd"]).accepted()
    };
    assert!(!accepted("defs-0", "z", "z"));
    assert!(!accepted("defs-1", "s z", "s z"));
    assert!(accepted("defs-2", "z", "s z"));
}

/// An id that the kernel spent on something withdrawn stays empty, and a module that is accepted can have such ids among its own: a
/// carrying step passes them by.
#[test]
fn a_carrying_step_passes_by_the_ids_that_hold_nothing() {
    let room = Room::new("empty-ids");
    lower_steps(&room, AA_NAT);
    // (the helper of the first reading goes, once the blank of the call is known)
    let bd = "from Aa.Nat use N, z, s\n\npub data At : N → Type 0 where\n  at : (n : N) → At n\n\npub g : (n : N) → At n → N\ng z w = z\ng (s n) w = help (g _ (at n))\n  where\n    help : N → N\n    help z = z\n    help (s m) = m\n";
    let d = step(
        &room,
        "Bd",
        &["Bd.Top"],
        vec![("Aa", aa(AA_NAT)), ("Bd", vec![("Bd.Top", bd.to_string())])],
        &["Aa"],
    );
    assert!(d.accepted(), "{}", brief(&d));
    assert!(matches!(d.carried, Some(Ok(_))), "{:?}", d.carried);
    let empty = d
        .globals
        .defs()
        .iter()
        .filter(|slot| slot.is_none())
        .count();
    assert!(empty > 0, "PREMISE: the module leaves an id empty");
}

/// A step that names both ends of a chain: it is handed `Aa` whole and `Cc`, and the library between them, `Bb`, comes as parts. `Cc`'s file was
/// written over a part of `Aa.Nat`, and here the module is at hand whole. What goes by the whole of the module (its table) is not asked for such a
/// file, so it is taken; to check it again would fail, since nothing can be named through the parts of `Bb`.
#[test]
fn a_file_written_over_a_part_is_taken_where_the_module_is_whole() {
    let room = Room::new("both-ends");
    lower_steps(&room, AA_NAT);
    let c = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![
            ("Aa", Vec::new()),
            ("Bb", vec![("Bb.Top", BB.to_string())]),
            ("Cc", vec![("Cc.Top", CC.to_string())]),
        ],
        &["Bb"],
    );
    assert!(c.accepted(), "{}", brief(&c));
    let ee = "from Aa.Nat use N, one\nfrom Cc.Top use same\n\nabbrev pub both : N\nboth = one\n";
    for (own, top, carries) in [("Ee", "Ee.Top", true), ("Ef", "Ef.Top", false)] {
        let handed = vec![
            ("Aa", aa(AA_NAT)),
            ("Bb", Vec::new()),
            ("Cc", vec![("Cc.Top", CC.to_string())]),
            (own, vec![(top, ee.to_string())]),
        ];
        let e = step_as(&room, own, &[top], handed, &["Aa", "Cc"], carries);
        assert!(e.accepted(), "{own}: {}", brief(&e));
        let origin = &e.module("Cc.Top").expect("reported").origin;
        let checked_again = matches!(origin, ModuleOrigin::Source | ModuleOrigin::SourceCached);
        assert!(!checked_again, "{own}: {origin:?}");
    }
}

/// What a lower step's file says of such a path is held to the tree where the tree is at hand: the child to which the path went down is stated no more, and the file is refused.
#[test]
fn what_a_lower_steps_file_says_of_a_path_is_held_to_a_tree_at_hand() {
    let room = Room::new("told-and-at-hand");
    let secret = "from Zz.T use N, z\n\nabbrev pub dz : N\ndz = z\n";
    let zz = || vec![("Zz.T", AA_NAT.to_string()), ("Zz.T.Secret", secret.into())];
    let aa = || vec![("Aa.M", "pub use Zz.T as NN\n".to_string())];
    let k = |path: &str| format!("from {path}.Secret use dz\n\nabbrev pub k : Zz.T.N\nk = dz\n");
    let bb = || {
        let row = "pub use Aa.M.NN as N2\n".to_string();
        vec![
            ("Bb.Row", row),
            ("Bb.Two", k("Bb.Row.N2")),
            ("Bb.One", k("Aa.M.NN")),
        ]
    };
    let all = [("Zz", zz()), ("Aa", aa()), ("Bb", bb())];
    for (k, (own, roots)) in [
        ("Zz", &["Zz.T", "Zz.T.Secret"][..]),
        ("Aa", &["Aa.M"]),
        ("Bb", &["Bb.One", "Bb.Two"]),
    ]
    .into_iter()
    .enumerate()
    {
        let c = step(&room, own, roots, all[..=k].to_vec(), &["Zz", "Aa"][..k]);
        assert!(c.accepted(), "{}", brief(&c));
    }
    for (top, dirs) in [("One", ["C1", "D1"]), ("Two", ["C2", "D2"])] {
        for (stated, dir) in [true, false].into_iter().zip(dirs) {
            SECRET_STATED.set(stated);
            let cc = vec![("Cc.Top", format!("from Bb.{top} use k\n"))];
            let handed = vec![("Zz", zz()), ("Aa", Vec::new()), ("Bb", bb()), ("Cc", cc)];
            let c = step(&room, dir, &["Cc.Top"], handed, &["Bb", "Zz"]);
            assert_eq!(c.accepted(), stated, "{top}: {}", brief(&c));
        }
    }
    SECRET_STATED.set(true);
}

/// A MODULE that is passed on by `pub use` through two steps has a part in the second step's output too, an empty one: a load of the passing
/// module's file looks the denoted module's table up.
#[test]
fn a_module_that_is_passed_on_has_a_part_at_every_step() {
    let room = Room::new("module-row");
    let a = step(
        &room,
        "Aa",
        &["Aa.Nat", "Aa.More"],
        vec![("Aa", aa(AA_NAT))],
        &[],
    );
    assert!(a.accepted(), "{}", brief(&a));
    let bb = || {
        vec![(
            "Bb.Top",
            "pub use Aa.More\npub from Aa.Nat use N\n".to_string(),
        )]
    };
    let cc = || {
        vec![(
            "Cc.Top",
            "pub use Bb.Top.More\npub from Bb.Top use N\n".to_string(),
        )]
    };
    let dd = "from Cc.Top use N\n\nabbrev pub T : Type 0\nT = N\n";
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa(AA_NAT)), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let c = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![("Aa", Vec::new()), ("Bb", bb()), ("Cc", cc())],
        &["Bb"],
    );
    assert!(c.accepted(), "{}", brief(&c));
    assert!(
        c.carried
            .as_ref()
            .is_some_and(|w| w.as_ref().is_ok_and(|w| w.contains(&"Aa.More".to_string()))),
        "{:?}",
        c.carried
    );
    let handed = vec![
        ("Aa", Vec::new()),
        ("Bb", Vec::new()),
        ("Cc", cc()),
        ("Dd", vec![("Dd.Top", dd.to_string())]),
    ];
    let d = step(&room, "Dd", &["Dd.Top"], handed, &["Cc"]);
    assert!(d.accepted(), "{}", brief(&d));
}

/// A part that may stay shut is held to what it mentions in the modules at hand. `Cc`'s kept file looked at `Bb.Top` alone, `Bb`'s file read nothing of `Lib` that moves, and the lemma of `Aa` on which both
/// rest computes down to the body of `Lib.v`. That body alone is edited, and the step for `Cc` is run again, not carrying, over its own kept directory and
/// `Bb`'s old output. Every file's reads hold; what refuses is the hash of `Lib.v`.
#[test]
fn a_part_that_is_not_needed_is_held_to_what_lies_beneath_it() {
    let room = Room::new("unopened");
    let lib = |v: &str| {
        format!("pub data U : Type 0 where\n  u : U\n  u2 : U\n\nabbrev pub v : U\nv = {v}\n")
    };
    LIB_NOW.with(|text| *text.borrow_mut() = lib("u"));
    let path = "abbrev pub Path : (A : Type 0) → A → A → Type 0\nPath A a b = (i : 𝕀) → A [ i = 0 ↦ a | i = 1 ↦ b ]\n\n";
    let aa = || {
        vec![(
            "Aa.Uses",
            format!(
                "pub from Lib use U, u\nfrom Lib use v\n\n{path}abbrev pub w : U\nw = v\n\npub lemma : Path U w u\nlemma = λ i. u\n"
            ),
        )]
    };
    let bb = || {
        vec![(
            "Bb.Top",
            "from Aa.Uses use U, u, w, Path, lemma\n\npub thm : Path U w u\nthm = lemma\n"
                .to_string(),
        )]
    };
    let a = step(&room, "Aa", &["Aa.Uses"], vec![("Aa", aa())], &[]);
    assert!(a.accepted(), "{}", brief(&a));
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let top = || {
        let cc = vec![("Cc.Top", "pub from Bb.Top use thm\n".to_string())];
        step_as(
            &room,
            "Cc",
            &["Cc.Top"],
            vec![("Aa", Vec::new()), ("Bb", bb()), ("Cc", cc)],
            &["Bb"],
            false,
        )
    };
    let before = top();
    assert!(before.accepted(), "{}", brief(&before));
    LIB_NOW.with(|text| *text.borrow_mut() = lib("u2"));
    let after = top();
    assert!(!after.accepted(), "what rests on an edited body was kept");
    assert!(
        brief(&after).contains("rests on is not here"),
        "{}",
        brief(&after)
    );
}

/// A lower step's file can have read a module that its own module does not import. (On this road `Cc` was made to prove that `s z` is `z`, while reads
/// were skipped by one question and the hash was asked by another.) The kernel's name `Aa.Base.S.x` is a definition of the module `Aa.Base.S` in the
/// first state, and a field of the record `S` of `Aa.Base` in the second, which has no such module; `g` hashes alike in both, and is `z` in the first and
/// `s z` in the second. `Bb`, of the first state, proves that `g` is `z`, and imports `Yy` alone. `Yy` is at hand whole, in the second state, and brings parts of
/// `Aa` in that state; `Aa` is not at hand. `Gg`, of the first state, brings a part of `Aa.Base.S` that holds something else.
#[test]
fn what_a_lower_file_read_of_a_part_is_skipped_only_where_it_is_hashed() {
    let nat = || ("Aa.Nat", HEAD.to_string());
    let one = || {
        vec![
            nat(),
            ("Aa.Base.S", "from Aa.Nat use N, z\n\nabbrev pub x : N → N\nx _ = z\n\nabbrev pub y : N\ny = z\n".to_string()),
            ("Aa.Base", "from Aa.Nat use N, z\nfrom Aa.Base.S use x\n\nabbrev q : N\nq = z\n\nabbrev pub g : N\ng = x q\n".to_string()),
        ]
    };
    let two = || {
        vec![
            nat(),
            ("Aa.Base", "from Aa.Nat use N, z, s\n\npub record S : Type 0 where\n  pub x : N\n\nabbrev q : S\nq = record { x = s z }\n\nabbrev pub g : N\ng = S.x q\n".to_string()),
        ]
    };
    let yy = || {
        vec![(
            "Yy.Top",
            "pub from Aa.Nat use N, z, s, Path\npub from Aa.Base use g\n".to_string(),
        )]
    };
    let bb = || {
        vec![("Bb.Top", "pub from Yy.Top use N, z, s, Path\nfrom Yy.Top use g\n\npub thm : Path N g z\nthm = λ i. z\n".to_string())]
    };
    let gg = || {
        vec![(
            "Gg.Top",
            "from Aa.Base.S use y\nfrom Aa.Nat use N\n\npub v : N\nv = y\n".to_string(),
        )]
    };
    let cc = "from Gg.Top use v\npub from Bb.Top use N, z, s, Path\nfrom Bb.Top use thm\n\npub bad : Path N (s z) z\nbad = thm\n";
    // Bb's step carries or not; then of its folder `carried` the parts are removed, or nothing is
    for (tag, carries_b, removed) in [
        ("skip-0", false, "-"),
        ("skip-1", true, ".oantt"),
        ("skip-2", true, "-"),
    ] {
        let room = Room::new(tag);
        let accepted = |c: LibraryChecked| assert!(c.accepted(), "{tag}: {}", brief(&c));
        accepted(step(
            &room,
            "Aa",
            &["Aa.Base", "Aa.Nat", "Aa.Base.S"],
            vec![("Aa", one())],
            &[],
        ));
        accepted(step(
            &room,
            "Yy",
            &["Yy.Top"],
            vec![("Aa", one()), ("Yy", yy())],
            &["Aa"],
        ));
        accepted(step_as(
            &room,
            "Bb",
            &["Bb.Top"],
            vec![("Aa", one()), ("Yy", yy()), ("Bb", bb())],
            &["Aa", "Yy"],
            carries_b,
        ));
        accepted(step(
            &room,
            "Gg",
            &["Gg.Top"],
            vec![("Aa", one()), ("Gg", gg())],
            &["Aa"],
        ));
        for gone in ["Aa", "Yy"] {
            std::fs::remove_dir_all(room.0.join(gone)).expect("removed");
        }
        accepted(step(
            &room,
            "Aa",
            &["Aa.Base", "Aa.Nat"],
            vec![("Aa", two())],
            &[],
        ));
        accepted(step(
            &room,
            "Yy",
            &["Yy.Top"],
            vec![("Aa", two()), ("Yy", yy())],
            &["Aa"],
        ));
        let carried = room.0.join("Bb").join("carried");
        for (path, _) in files(&carried)
            .into_iter()
            .filter(|(path, _)| path.to_string_lossy().ends_with(removed))
        {
            std::fs::remove_file(carried.join(path)).expect("removed");
        }
        for (own, top, carries) in [("Cc", "Cc.Top", true), ("Ct", "Ct.Top", false)] {
            let handed = vec![
                ("Aa", Vec::new()),
                ("Yy", yy()),
                ("Bb", bb()),
                ("Gg", gg()),
                (own, vec![(top, cc.to_string())]),
            ];
            let c = step_as(&room, own, &[top], handed, &["Yy", "Bb", "Gg"], carries);
            assert!(!c.accepted(), "{tag}, {own}");
            // (The part of `Aa.Base` has items under `Aa.Base.S`, so that module cannot be had. skip-2: with Bb's own parts of `Aa` there too, two
            // parts of `Aa.Base` differ in what both hold.)
            let words = match tag {
                "skip-2" => crate::carried::DISAGREE,
                _ => "and another as a block or type in it",
            };
            assert!(brief(&c).contains(words), "{tag}, {own}: {}", brief(&c));
        }
    }
}

/// Every kind of item of a module over a part is under the module's hash on both sides, where its step states it and where a later step makes
/// it again: else an honest build would be refused.
#[test]
fn every_kind_of_item_is_under_its_modules_hash() {
    let room = Room::new("kinds");
    let aa = || vec![("Aa.Base", HEAD.to_string())];
    let bb = || {
        vec![("Bb.Top", "pub from Aa.Base use N, z, s, Path\n\npub data L : Type 0 where\n  nil : L\n  cons : N → L → L\n\npub record R : Type 0 where\n  a : N\n  b : N\n\nmutual\n  pub data E : Type 0 where\n    e0 : E\n    e1 : O → E\n  pub data O : Type 0 where\n    o1 : E → O\n\npub hid : N → N\nhid n = h n\n  where\n    h : N → N\n    h m = s m\n\nmod _ (t : N) where\n  abbrev pub inner : N\n  inner = s t\n\nabbrev pub len : L → N\nlen nil = z\nlen (cons _ l) = s (len l)\n\nabbrev pub pair : R\npair = record { a = z; b = s z }\n".to_string())]
    };
    let cc = "from Bb.Top use N, z, s, Path, L, nil, cons, R, E, e0, O, hid, inner, len, pair\n\nabbrev pub t : N\nt = len (cons (hid (inner z)) nil)\n\nabbrev pub same : Path N t (s z)\nsame = λ i. s z\n";
    let a = step(&room, "Aa", &["Aa.Base"], vec![("Aa", aa())], &[]);
    assert!(a.accepted(), "{}", brief(&a));
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    let handed = vec![
        ("Aa", Vec::new()),
        ("Bb", bb()),
        ("Cc", vec![("Cc.Top", cc.to_string())]),
    ];
    let c = step(&room, "Cc", &["Cc.Top"], handed, &["Bb"]);
    assert!(c.accepted(), "{}", brief(&c));
    let origin = &c.module("Bb.Top").expect("reported").origin;
    assert!(
        matches!(origin, ModuleOrigin::Artifact { .. }),
        "{origin:?}"
    );
}

/// A check that holds no part and carries nothing asks for no hash: with every lower library at hand whole, a lower step's file stands by its reads, as ever. `Aa` is
/// edited under an abstract body that `Bb` never read, and `Bb`'s step is not run again. `Cc`'s check takes `Bb`'s file, from nothing and over its own
/// kept directory alike, and leaves no marker behind.
#[test]
fn a_check_that_holds_no_part_asks_for_no_hash() {
    let room = Room::new("no-part");
    let aa = |v: &str| vec![("Aa.Base", format!("{HEAD}pub f : N → N\nf n = {v}\n"))];
    let bb = || {
        vec![(
            "Bb.Top",
            "pub from Aa.Base use N, z, s, Path, f\n\nabbrev pub h : N → N\nh = f\n".to_string(),
        )]
    };
    let cc =
        "from Bb.Top use N, z, s, Path, h\n\nabbrev pub same : Path (N → N) h h\nsame = λ i. h\n";
    let top = |v: &str, own: &'static str, name: &'static str| {
        let handed = vec![
            ("Aa", aa(v)),
            ("Bb", bb()),
            (own, vec![(name, cc.to_string())]),
        ];
        step_as(&room, own, &[name], handed, &["Aa", "Bb"], own == "Cf")
    };
    for state in ["s n", "n"] {
        let a = step(&room, "Aa", &["Aa.Base"], vec![("Aa", aa(state))], &[]);
        assert!(a.accepted(), "{}", brief(&a));
        if state == "s n" {
            let b = step(
                &room,
                "Bb",
                &["Bb.Top"],
                vec![("Aa", aa(state)), ("Bb", bb())],
                &["Aa"],
            );
            assert!(b.accepted(), "{}", brief(&b));
        }
        for (own, name) in [
            ("Cc", "Cc.Top"),
            (
                ["Cd", "Ce"][usize::from(state == "n")],
                ["Cd.Top", "Ce.Top"][usize::from(state == "n")],
            ),
        ] {
            let c = top(state, own, name);
            assert!(c.accepted(), "{state}, {own}: {}", brief(&c));
            let origin = &c.module("Bb.Top").expect("reported").origin;
            assert!(
                matches!(origin, ModuleOrigin::Artifact { .. }),
                "{state}, {own}: {origin:?}"
            );
            assert!(
                !room.0.join(own).join("Bb.Top.oantt").exists(),
                "{state}, {own}"
            );
        }
        // (one that carries holds the file to its hash)
        assert_eq!(top(state, "Cf", "Cf.Top").accepted(), state == "s n");
    }
}

/// What counts as a module's name, which only the display asks, goes by the modules that a session holds, and a session over parts holds fewer than
/// the step that wrote a file. `Bb.Top` has a qualifier `Qq`, spelled as the head of a module that it reaches through `Aa.Nat` and mentions nothing
/// of, so no part of that module is written. The file's read of that is not asked over parts: an honest build is not refused.
#[test]
fn what_counts_as_a_modules_name_is_not_asked_over_parts() {
    let room = Room::new("qualifier");
    let qq = || {
        vec![(
            "Qq.Deep",
            "pub data D : Type 0 where\n  d : D\n".to_string(),
        )]
    };
    let aa = || {
        vec![(
            "Aa.Nat",
            format!("from Qq.Deep use D, d\n\n{HEAD}abbrev pub dd : D\ndd = d\n"),
        )]
    };
    let bb = || {
        vec![(
            "Bb.Top",
            "from Aa.Nat use N\nuse Aa.Nat as Qq\n\nabbrev pub t : N\nt = search (Qq.z)\n"
                .to_string(),
        )]
    };
    let cc = "from Bb.Top use t\n\nabbrev pub u : Type 0 → Type 0\nu A = A\n";
    let accepted = |c: LibraryChecked| assert!(c.accepted(), "{}", brief(&c));
    accepted(step(&room, "Qq", &["Qq.Deep"], vec![("Qq", qq())], &[]));
    accepted(step(
        &room,
        "Aa",
        &["Aa.Nat"],
        vec![("Qq", qq()), ("Aa", aa())],
        &["Qq"],
    ));
    accepted(step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Qq", Vec::new()), ("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    ));
    let text = std::fs::read(room.0.join("Bb").join("Bb.Top.oantt")).expect("written");
    let header = crate::artifact::Header::parse(&text).expect("parsed");
    let reads = header
        .parsed_reads(&text)
        .expect("read back")
        .expect("all recorded");
    let asks =
        |r: &crate::artifact::OwnedRead| r.read.kind == crate::records::ReadKind::ModuleNamed;
    assert!(
        reads.iter().any(asks),
        "PREMISE: the file lists such a read"
    );
    let handed = vec![
        ("Qq", Vec::new()),
        ("Aa", Vec::new()),
        ("Bb", bb()),
        ("Cc", vec![("Cc.Top", cc.to_string())]),
    ];
    accepted(step(&room, "Cc", &["Cc.Top"], handed, &["Bb"]));
}

/// THE PROGRAM'S CHECK: every library at hand whole, no part in the graph, nothing carried, and what can be left unopened is left. The file of
/// `Cc.Top` was written over parts of `Aa`. It stands by its reads of rows, types, bodies and members, which are asked of whole modules, where a name
/// that is not there is stale; what goes by the whole of a module that was a part then is forgiven it. `states`: `Aa`'s text where the libraries
/// were built, and where the program is checked. Gives the verdicts of a check from nothing and of one over the directory that it left, and
/// what the second said of `Cc.Top`'s file.
fn program(
    tag: &str,
    states: [Vec<(&'static str, String)>; 2],
    roots: [&[&str]; 2],
) -> ([bool; 2], String) {
    let room = Room::new(tag);
    let [built, now] = states;
    let bb = || {
        vec![(
            "Bb.Top",
            "pub from Aa.Base use N, z, s, Path, f, k\n".to_string(),
        )]
    };
    let cc = || {
        vec![("Cc.Top", "pub from Bb.Top use N, z, s, Path\nfrom Bb.Top use f, k\n\npub thm : Path N (f k) z\nthm = λ i. z\n".to_string())]
    };
    let accepted = |c: LibraryChecked| assert!(c.accepted(), "{tag}: {}", brief(&c));
    accepted(step(
        &room,
        "Aa",
        roots[0],
        vec![("Aa", built.clone())],
        &[],
    ));
    accepted(step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", built), ("Bb", bb())],
        &["Aa"],
    ));
    accepted(step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![("Aa", Vec::new()), ("Bb", bb()), ("Cc", cc())],
        &["Bb"],
    ));
    std::fs::remove_dir_all(room.0.join("Aa")).expect("removed");
    accepted(step(&room, "Aa", roots[1], vec![("Aa", now.clone())], &[]));
    let run = || {
        let top = vec![(
            "Pp.Top",
            "from Cc.Top use N, z, Path, thm\n\npub main : Path N z z\nmain = λ i. z\n".to_string(),
        )];
        let handed = vec![("Aa", now.clone()), ("Bb", bb()), ("Cc", cc()), ("Pp", top)];
        step_as(&room, "Pp", &["Pp.Top"], handed, &["Aa", "Bb", "Cc"], false)
    };
    let (fresh, kept) = (run(), run());
    let said = format!(
        "{:?}",
        kept.module("Cc.Top").expect("reported").checked_file
    );
    ([fresh.accepted(), kept.accepted()], said)
}

#[test]
fn a_programs_check_takes_files_that_were_written_over_parts_by_their_reads() {
    let base: &[&str] = &["Aa.Base"];
    let one = || two_types("T1", "ca", "cb");
    // an honest build: taken, and left unopened once the program's own file is kept
    let (verdicts, said) = program("program-0", [one(), one()], [base, base]);
    assert_eq!(verdicts, [true, true]);
    assert!(said.contains("Unopened"), "{said}");
    // Aa edited, and the libraries above it not built again. A body that Cc read has moved:
    let moved = || {
        let mut all = one();
        all[0].1 = all[0].1.replace("f ca = z", "f ca = s z");
        all
    };
    assert_ne!(moved(), one());
    assert_eq!(
        program("program-1", [one(), moved()], [base, base]).0,
        [false, false]
    );
    // the first of two types that are declared together is renamed, and the second's constructors are swapped:
    assert_eq!(
        program(
            "program-2",
            [one(), two_types("T0", "cb", "ca")],
            [base, base]
        )
        .0,
        [false, false]
    );
    // what nobody above read has moved, under an abstract body: taken
    let with = |v: &str| {
        let mut all = one();
        all[0].1 += &format!("\npub hidden : N\nhidden = {v}\n");
        all
    };
    assert_eq!(
        program("program-3", [with("z"), with("s z")], [base, base]).0,
        [true, true]
    );
}

/// The same where a kernel's name is a definition of the module `Aa.Base.S` in the state in which the libraries were built, and a field of the
/// record `S` of `Aa.Base` where the program is checked.
#[test]
fn a_programs_check_is_not_taken_in_by_a_name_of_two_forms() {
    let built = vec![
        ("Aa.Base.S", "from Aa.Base.T use N, z\n\nabbrev pub x : N → N\nx _ = z\n".to_string()),
        ("Aa.Base.T", HEAD.to_string()),
        ("Aa.Base", "pub from Aa.Base.T use N, z, s, Path\nfrom Aa.Base.S use x\n\nabbrev pub k : N\nk = z\n\nabbrev pub f : N → N\nf n = x n\n".to_string()),
    ];
    let now = vec![
        ("Aa.Base.T", HEAD.to_string()),
        ("Aa.Base", "pub from Aa.Base.T use N, z, s, Path\n\npub record S : Type 0 where\n  pub x : N\n\nabbrev pub k : S\nk = record { x = s z }\n\nabbrev pub f : S → N\nf n = S.x n\n".to_string()),
    ];
    let verdicts = program(
        "program-4",
        [built, now],
        [
            &["Aa.Base", "Aa.Base.S", "Aa.Base.T"],
            &["Aa.Base", "Aa.Base.T"],
        ],
    )
    .0;
    assert_eq!(verdicts, [false, false]);
}

/// A crate three levels down of which nothing is carried. `Cc`'s files, written in a check over parts, state that they reach less than their modules
/// reach where all is whole. That line is let stand: the files are taken in a check that has all whole, a program's or one that carries, and no
/// copy of them is put into that check's own directory. So also for `Cc.Own`, which looked at no part at all, and has a qualifier spelled as the
/// silent crate's head.
#[test]
fn a_file_written_over_parts_is_not_copied_into_the_directory_of_a_check_that_has_all_whole() {
    let room = Room::new("silent");
    let qq = || {
        vec![(
            "Qq.Deep",
            "pub data D : Type 0 where\n  d : D\n".to_string(),
        )]
    };
    let aa = || {
        vec![(
            "Aa.Nat",
            format!("from Qq.Deep use D, d\n\n{HEAD}abbrev pub dd : D\ndd = d\n"),
        )]
    };
    let bb = || {
        vec![(
            "Bb.Top",
            "pub from Aa.Nat use N, z\n\npub data W : Type 0 where\n  w : W\n".to_string(),
        )]
    };
    let cc = || {
        vec![
            ("Cc.Top", "from Bb.Top use N, z\n\nabbrev pub t : N\nt = z\n".to_string()),
            ("Cc.Own", "from Bb.Top use W\nuse Bb.Top as Qq\n\nabbrev pub o : W\no = h\n  where\n    h : W\n    h = Qq.w\n".to_string()),
            ("Cc.Free", "pub data F : Type 0 where\n  f : F\n".to_string()),
        ]
    };
    let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{}", brief(c));
    accepted(&step(&room, "Qq", &["Qq.Deep"], vec![("Qq", qq())], &[]));
    accepted(&step(
        &room,
        "Aa",
        &["Aa.Nat"],
        vec![("Qq", qq()), ("Aa", aa())],
        &["Qq"],
    ));
    accepted(&step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Qq", Vec::new()), ("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    ));
    let over_parts = vec![
        ("Qq", Vec::new()),
        ("Aa", Vec::new()),
        ("Bb", bb()),
        ("Cc", cc()),
    ];
    accepted(&step(
        &room,
        "Cc",
        &["Cc.Top", "Cc.Own", "Cc.Free"],
        over_parts,
        &["Bb"],
    ));
    for (own, name, carries) in [("Pp", "Pp.Top", false), ("Pq", "Pq.Top", true)] {
        for round in 0..2 {
            let top = vec![(
                name,
                "from Cc.Top use t\nfrom Cc.Own use o\n\nabbrev pub u : Type 0 → Type 0\nu A = A\n"
                    .to_string(),
            )];
            let handed = vec![
                ("Qq", qq()),
                ("Aa", aa()),
                ("Bb", bb()),
                ("Cc", cc()),
                (own, top),
            ];
            let p = step_as(
                &room,
                own,
                &[name],
                handed,
                &["Qq", "Aa", "Bb", "Cc"],
                carries,
            );
            accepted(&p);
            assert!(
                !matches!(p.carried, Some(Err(_))),
                "{own}, {round}: {:?}",
                p.carried
            );
            for lower in ["Cc.Top", "Cc.Own", "Bb.Top"] {
                let origin = &p.module(lower).expect("reported").origin;
                assert!(
                    matches!(origin, ModuleOrigin::Artifact { .. }),
                    "{own}, {round}, {lower}: {origin:?}"
                );
                assert!(
                    !room.0.join(own).join(format!("{lower}.oantt")).exists(),
                    "{own}, {round}, {lower}"
                );
                // (once the program's own file is kept, nothing is opened: a 'reaches' line that differs does not send the file to the session)
                if !carries && round == 1 {
                    let said = format!("{:?}", p.module(lower).expect("reported").checked_file);
                    assert!(said.contains("Unopened"), "{lower}: {said}");
                }
            }
        }
    }
    // THE MARK ITSELF: on the files of modules that reached a part where they were written, whether or not they looked at one, and on no other
    let marked = |dir: &str, module: &str| {
        let text =
            std::fs::read(room.0.join(dir).join(format!("{module}.oantt"))).expect("written");
        let header = crate::artifact::Header::parse(&text).expect("parsed");
        assert_eq!(
            header.over_parts,
            String::from_utf8_lossy(&text).contains("\n--@ over-parts\n")
        );
        header.over_parts
    };
    assert!(marked("Cc", "Cc.Top") && marked("Cc", "Cc.Own"));
    assert!(
        !marked("Cc", "Cc.Free"),
        "checked in a step that held parts, and it reaches none"
    );
    assert!(marked("Bb", "Bb.Top"), "Qq came to Bb's step as parts");
    assert!(!marked("Aa", "Aa.Nat") && !marked("Pp", "Pp.Top") && !marked("Pq", "Pq.Top"));
    // THE SILENT CRATE EDITED, honestly, and the crates above it not built again. Nothing of it is carried above Bb, and no file above Aa read
    // it: Aa's own file goes stale by its reads and is checked again from its text, which is at hand. Nothing is wrongly refused.
    let edited = || {
        vec![(
            "Qq.Deep",
            "pub data D : Type 0 where\n  d0 : D\n  d : D\n".to_string(),
        )]
    };
    accepted(&step(
        &room,
        "Qq",
        &["Qq.Deep"],
        vec![("Qq", edited())],
        &[],
    ));
    let verdicts = ["Pp", "Pr"].map(|own| {
        let name = ["Pp.Top", "Pr.Top"][usize::from(own == "Pr")];
        let top = vec![(
            name,
            "from Cc.Top use t\nfrom Cc.Own use o\n\nabbrev pub u : Type 0 → Type 0\nu A = A\n"
                .to_string(),
        )];
        let handed = vec![
            ("Qq", edited()),
            ("Aa", aa()),
            ("Bb", bb()),
            ("Cc", cc()),
            (own, top),
        ];
        step_as(
            &room,
            own,
            &[name],
            handed,
            &["Qq", "Aa", "Bb", "Cc"],
            false,
        )
        .accepted()
    });
    assert_eq!(verdicts, [true, true], "kept, and from nothing");
}

/// A lower step's file for which NO hash is stated, written over a part, in a check that holds that part. Its reads of rows, types, bodies and members
/// are asked of the session, and hold; what goes by the whole of the module, and the word that stands for its table's hash, is forgiven it. So an
/// honest file is taken even without its step's folder `carried`, where another step's parts hold all that it read.
#[test]
fn a_file_with_no_stated_hash_is_taken_over_parts_that_hold_all_that_it_read() {
    let room = Room::new("unhashed");
    lower_steps(&room, AA_NAT);
    let bb = || vec![("Bb.Top", BB.to_string())];
    let cc = || vec![("Cc.Top", CC.to_string())];
    let c = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![("Aa", Vec::new()), ("Bb", bb()), ("Cc", cc())],
        &["Bb"],
    );
    assert!(c.accepted(), "{}", brief(&c));
    // (Cc's file stays, and all of its folder `carried` goes: so no hash is stated for it, and Aa comes from Bb's parts)
    std::fs::remove_dir_all(room.0.join("Cc").join("carried")).expect("removed");
    let dd = "from Cc.Top use same

abbrev pub u : Type 0 → Type 0
u A = A
";
    let handed = vec![
        ("Aa", Vec::new()),
        ("Bb", bb()),
        ("Cc", cc()),
        ("Dd", vec![("Dd.Top", dd.to_string())]),
    ];
    let d = step(&room, "Dd", &["Dd.Top"], handed, &["Bb", "Cc"]);
    assert!(d.accepted(), "{}", brief(&d));
    let origin = &d.module("Cc.Top").expect("reported").origin;
    assert!(
        matches!(origin, ModuleOrigin::Artifact { .. }),
        "{origin:?}"
    );
}

/// A stated hash that cannot be read fails closed: the file is held to a hash that nothing equals. (Here a directory lies where the file should.)
#[test]
fn a_stated_hash_that_cannot_be_read_refuses_the_file() {
    let room = Room::new("unreadable");
    lower_steps(&room, AA_NAT);
    let stated = room.0.join("Bb").join("carried").join("Bb.Top.rests");
    let top = || {
        let handed = vec![
            ("Aa", Vec::new()),
            ("Bb", vec![("Bb.Top", BB.to_string())]),
            ("Cc", vec![("Cc.Top", CC.to_string())]),
        ];
        step(&room, "Cc", &["Cc.Top"], handed, &["Bb"])
    };
    assert!(top().accepted(), "PREMISE");
    std::fs::remove_file(&stated).expect("it was written");
    std::fs::create_dir(&stated).expect("made");
    let c = top();
    assert!(!c.accepted());
    assert!(
        brief(&c).contains(crate::carried::DISAGREE),
        "{}",
        brief(&c)
    );
}

/// A check that holds a part copies no lower step's file into its own directory. (A copy stood by its reads in the next
/// run, where the file below is held to its hash, so a kept directory said yes where a check from nothing said no.) `Bb.Top`'s file was written
/// with all whole. Then a module beneath it gains an import, so it reaches more than its file says; and the check holds a part of something
/// that `Bb.Top` does not reach.
#[test]
fn a_check_that_holds_a_part_copies_no_lower_file_into_its_own_directory() {
    let room = Room::new("no-copy");
    let qq = || {
        vec![(
            "Qq.Deep",
            "pub data D : Type 0 where\n  d : D\n".to_string(),
        )]
    };
    let low = |over: bool| {
        format!(
            "{}pub data L : Type 0 where\n  l : L\n",
            ["", "from Qq.Deep use D\n\n"][usize::from(over)]
        )
    };
    let aa = |over: bool, v: &str| {
        vec![
            ("Aa.Low", low(over)),
            (
                "Aa.Nat",
                format!("from Aa.Low use L\n\n{HEAD}pub h : N\nh = {v}\n"),
            ),
        ]
    };
    let bb = || {
        vec![(
            "Bb.Top",
            "from Aa.Nat use N, h\n\nabbrev pub t : N\nt = h\n".to_string(),
        )]
    };
    let zz = || {
        vec![(
            "Zz.Deep",
            "pub data Y : Type 0 where\n  y : Y\n".to_string(),
        )]
    };
    let gg = || vec![("Gg.Top", "pub from Zz.Deep use Y, y\n".to_string())];
    let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{}", brief(c));
    accepted(&step(&room, "Qq", &["Qq.Deep"], vec![("Qq", qq())], &[]));
    accepted(&step(
        &room,
        "Aa",
        &["Aa.Nat"],
        vec![("Aa", aa(false, "z"))],
        &[],
    ));
    accepted(&step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa(false, "z")), ("Bb", bb())],
        &["Aa"],
    ));
    accepted(&step(&room, "Zz", &["Zz.Deep"], vec![("Zz", zz())], &[]));
    accepted(&step(
        &room,
        "Gg",
        &["Gg.Top"],
        vec![("Zz", zz()), ("Gg", gg())],
        &["Zz"],
    ));
    let again = |v: &str| {
        std::fs::remove_dir_all(room.0.join("Aa")).expect("removed");
        accepted(&step(
            &room,
            "Aa",
            &["Aa.Nat"],
            vec![("Qq", qq()), ("Aa", aa(true, v))],
            &["Qq"],
        ));
    };
    let top = |v: &str, own: &'static str, name: &'static str| {
        let text =
            "from Bb.Top use t\nfrom Gg.Top use Y, y\n\nabbrev pub v : Y\nv = y\n".to_string();
        let handed = vec![
            ("Qq", qq()),
            ("Aa", aa(true, v)),
            ("Bb", bb()),
            ("Zz", Vec::new()),
            ("Gg", gg()),
            (own, vec![(name, text)]),
        ];
        step_as(
            &room,
            own,
            &[name],
            handed,
            &["Qq", "Aa", "Bb", "Gg"],
            false,
        )
    };
    again("z");
    accepted(&top("z", "Pk", "Pk.Top"));
    assert!(!room.0.join("Pk").join("Bb.Top.oantt").exists());
    // an abstract body that Bb never read moves, and Bb's step is not run again: kept and from nothing say the same
    again("s z");
    let (kept, fresh) = (top("s z", "Pk", "Pk.Top"), top("s z", "Pf", "Pf.Top"));
    assert_eq!(
        kept.accepted(),
        fresh.accepted(),
        "{}\n{}",
        brief(&kept),
        brief(&fresh)
    );
}

/// [`step`] under a PROJECT: a library of files, `base`, and each plug-in's root a library with the dependencies that `deps` gives it. (The other
/// tests of this file run without a project, where no library declares anything.)
fn step_under(
    room: &Room,
    own: &'static str,
    handed: Vec<(&'static str, Vec<(&'static str, String)>)>,
    deps: &[(&'static str, &[&str])],
    below: &[&str],
) -> LibraryChecked {
    step_under_with(room, own, handed, deps, below, [&[], &[]])
}

/// [`step_under`], with modules of the library of files: those that are the step's own too, and those that the directories below may hold.
fn step_under_with(
    room: &Room,
    own: &'static str,
    handed: Vec<(&'static str, Vec<(&'static str, String)>)>,
    deps: &[(&'static str, &[&str])],
    below: &[&str],
    [own_too, held_below]: [&[&str]; 2],
) -> LibraryChecked {
    use crate::project::{Library, Project, Source};
    let write = |rel: &str, text: &str| {
        let p = room.0.join(rel);
        std::fs::create_dir_all(p.parent().expect("in the room")).expect("a folder");
        super::tree::write(&p, text).expect("written");
    };
    write("antt-project.json", r#"{"name": "base", "src": "base"}"#);
    write("base/Nat.antt", HEAD);
    // (a path inside its own library, written short)
    write(
        "base/More.antt",
        "from base.Nat use N, z, s\n\nabbrev pub two : N\ntwo = s (s z)\n",
    );
    let mut project = Project::read(&room.0.join("antt-project.json")).expect("the project file");
    // (`base` is there already: `deps` may give it dependencies)
    for (name, _) in deps.iter().filter(|(name, _)| *name != "base") {
        project.libraries.push(Library {
            name: name.to_string(),
            source: Source::Plugin,
            deps: Vec::new(),
        });
    }
    for (name, declared) in deps {
        let at = |n: &str| project.library(n).expect("a library");
        let (library, declared) = (at(name), declared.iter().map(|d| at(d)).collect());
        project.libraries[library].deps = declared;
    }
    for [by, library, at] in MOUNTS.get() {
        if let (Some(by), Some(library)) = (project.library(by), project.library(library)) {
            let at = at.to_string();
            (project.mounts).push(crate::project::Mount { by, library, at });
        }
    }
    let dir = room.0.join(own);
    let below: Vec<Below> = (below.iter())
        .map(|b| Below {
            dir: room.0.join(b),
            modules: held_below.iter().map(|m| m.to_string()).collect(),
            under: vec![format!("{b}.")],
            archive: None,
        })
        .map(archive::as_this_test_has_it)
        .collect();
    let own_too = own_too.iter().map(|m| m.to_string()).collect();
    let (secret_stated, carries) = (SECRET_STATED.get(), !AT_THE_TOP.get());
    let (shows, statements_alone) = (SHOWS.get(), STATEMENTS_ALONE.get());
    antt_terms::with_large_stack(move |stack| {
        let at = project.library(own).expect("a library");
        let inner = Box::new(crate::session::ProjectModules::new(project, at));
        let mut held = crate::session::HeldTexts::new(inner);
        let of_the_plugins = handed.iter().flat_map(|(_, modules)| modules);
        for (name, text) in of_the_plugins.filter(|(_, text)| text != WANTING) {
            held.hold(*name, text.as_str(), None);
        }
        let plugins = (handed.into_iter())
            .map(|(root, modules)| {
                Arc::new(Texts {
                    meanwhile: Default::default(),
                    root,
                    modules,
                    secret_stated,
                    stands_below: false,
                    turns: false,
                    keeps: false,
                }) as Arc<dyn Plugin>
            })
            .collect();
        let plugins = Plugins::new(plugins).expect("roots apart");
        let mut resolve =
            WithPlugins::new(Box::new(held), plugins).expect("each root is a library");
        let opts = CheckOptions {
            cache: Some(Cache { dir, threads: 0 }),
            cache_below: below,
            carry: carries.then(|| Own {
                modules: own_too,
                under: Vec::from_iter((!statements_alone).then(|| format!("{own}."))),
                shows: shows.iter().map(|it| it.to_string()).collect(),
                ..Own::default()
            }),
            session_wanted: carries,
            ..CheckOptions::on(stack)
        };
        check_modules(&["Top".to_string()], &mut resolve, opts).expect("the session opens")
    })
}

/// Nobody wrote a part's import lines: they are the carried modules that its module reaches, by their whole names. So they are held neither to what
/// the part's library declares nor to privacy on the way, and a host lists a library that it was not handed with no dependencies at all. And a
/// module that is first reached through such a line is a module of its own library, like any other: `base.More`, which only `Aa` imports, writes a path
/// inside its own library short.
#[test]
fn a_parts_import_lines_are_held_to_no_librarys_dependencies() {
    let room = Room::new("project");
    let text = |below: &str, name: &str, of: &str| {
        format!(
            "from base.Nat use N\nfrom {below} use {of}\n\nabbrev pub {name} : N\n{name} = {of}\n"
        )
    };
    let aa = || vec![("Aa.Top", text("base.More", "a", "two"))];
    let bb = || vec![("Bb.Top", text("Aa.Top", "b", "a"))];
    let cc = || vec![("Cc.Top", text("Bb.Top", "c", "b"))];
    let dd = || vec![("Dd.Top", text("Cc.Top", "d", "c"))];
    let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{}", brief(c));
    accepted(&step_under(
        &room,
        "Aa",
        vec![("Aa", aa())],
        &[("Aa", &["base"])],
        &[],
    ));
    let deps: &[(&'static str, &[&str])] = &[("Aa", &["base"]), ("Bb", &["Aa", "base"])];
    accepted(&step_under(
        &room,
        "Bb",
        vec![("Aa", aa()), ("Bb", bb())],
        deps,
        &["Aa"],
    ));
    // (from here on what is not handed is listed with no dependencies)
    let deps: &[(&'static str, &[&str])] = &[
        ("Aa", &[]),
        ("Bb", &["Aa", "base"]),
        ("Cc", &["Bb", "base"]),
    ];
    let c = step_under(
        &room,
        "Cc",
        vec![("Aa", Vec::new()), ("Bb", bb()), ("Cc", cc())],
        deps,
        &["Bb"],
    );
    accepted(&c);
    assert_eq!(
        c.module("base.More")
            .expect("reached through the part")
            .library
            .as_deref(),
        Some("base")
    );
    let deps: &[(&'static str, &[&str])] = &[
        ("Aa", &[]),
        ("Bb", &[]),
        ("Cc", &["Bb", "base"]),
        ("Dd", &["Cc", "base"]),
    ];
    let handed = vec![
        ("Aa", Vec::new()),
        ("Bb", Vec::new()),
        ("Cc", cc()),
        ("Dd", dd()),
    ];
    let d = step_under(&room, "Dd", handed, deps, &["Cc"]);
    accepted(&d);
    for lower in ["Aa.Top", "Bb.Top", "Cc.Top"] {
        let origin = &d.module(lower).expect("reported").origin;
        assert!(
            matches!(origin, ModuleOrigin::Artifact { .. }),
            "{lower}: {origin:?}"
        );
    }
    // A library that is not handed must still be listed. Left out, it is named, and the advice is not to run a step again.
    let deps: &[(&'static str, &[&str])] = &[
        ("Bb", &[]),
        ("Cc", &["Bb", "base"]),
        ("De", &["Cc", "base"]),
    ];
    let de = vec![("De.Top", text("Cc.Top", "d", "c"))];
    let handed = vec![("Bb", Vec::new()), ("Cc", cc()), ("De", de)];
    let e = step_under(&room, "De", handed, deps, &["Cc"]);
    let said = brief(&e);
    assert!(
        !e.accepted() && said.contains("`Aa` is no library of this project"),
        "{said}"
    );
    assert!(!said.contains("Run that step again"), "{said}");
}

/// Libraries that are mounted at paths are built step by step like any others. A leaf that is lent to a filled module goes by the mounts, a refusal writes
/// the reader's path through parts, and a kept file goes when a mount leads elsewhere.
#[test]
fn mounted_libraries_are_carried_from_step_to_step() {
    let room = Room::new("mounts");
    let low = |v: &str| format!("from base.Nat use N, z, s\n\nabbrev pub v : N\nv = {v}\n");
    let a = "from base.Nat use N, z, Path\n\npub a : N\na = R.a.Low.v\n\nabbrev pub Is : Type 0\nIs = Path N a z\n";
    let aa = vec![("Aa.Top", a.to_string()), ("Aa.Low", low("z"))];
    let ab = vec![("Ab.Top", low("z")), ("Ab.Low", low("s z"))];
    let filled = |leaf: &str| format!("filled: x : base.Nat.N = Aa.Low.v by {leaf}");
    let b = "pub from own.Top use a, Is\npub from R.b.Gen use x\n";
    let bb = |leaf| vec![("Bb.Top", b.to_string()), ("Bb.Gen", filled(leaf))];
    let deps: &[(&'static str, &[&str])] = &[
        ("Aa", &["base"]),
        ("Bb", &["Aa", "base"]),
        ("Ab", &["base"]),
        ("Cc", &["Bb", "Ab", "Aa", "base"]),
    ];
    const ALL: [[&str; 3]; 6] = [
        ["Cc", "Aa", "R.low"],
        ["Aa", "Aa", "R.a"],
        ["Bb", "Aa", "own"],
        ["Bb", "Bb", "R.b"],
        ["Cc", "Bb", "R.a"],
        ["Cc", "Ab", "R.low"],
    ];
    MOUNTS.set(&ALL[1..]);
    let made = step_under(&room, "Aa", vec![("Aa", aa.clone())], &deps[..1], &[]);
    assert!(made.accepted(), "{}", brief(&made));
    for (leaf, taken) in [("Aa.Low", false), ("own.Low", true)] {
        let handed = vec![("Aa", aa.clone()), ("Bb", bb(leaf))];
        let made = step_under(&room, "Bb", handed, &deps[..2], &["Aa"]);
        assert_eq!(made.accepted(), taken, "{}", brief(&made));
    }
    // (a kept file goes when the name that its leaf wrote is hidden)
    const SEEN: [[&str; 3]; 3] = [
        ["Aa", "Aa", "R.a"],
        ["Bb", "base", "own"],
        ["Bb", "Bb", "R.b"],
    ];
    for (mounts, taken) in [(&SEEN[..], true), (&ALL[1..], false)] {
        MOUNTS.set(mounts);
        let bb = vec![
            ("Bb.Top", "use R.b.Gen\n".to_string()),
            ("Bb.Gen", filled("Aa.Low")),
        ];
        let handed = vec![("Aa", aa.clone()), ("Bb", bb)];
        let made = step_under(&room, "Bb", handed, &deps[..2], &["Aa"]);
        assert_eq!(made.accepted(), taken, "{}", brief(&made));
    }
    let handed = vec![("Aa", aa.clone()), ("Bb", bb("own.Low"))];
    step_under(&room, "Bb", handed, &deps[..2], &["Aa"]);
    let over = |aa: &Vec<(&'static str, String)>, deps: &[(&'static str, &[&str])], text: &str| {
        let c = format!("from base.Nat use N, z, Path\nfrom R.a.Top use Is\n\n{text}");
        let cc = vec![("Cc.Top", c)];
        let handed = vec![
            ("Aa", aa.clone()),
            ("Bb", bb("own.Low")),
            ("Ab", ab.clone()),
            ("Cc", cc),
        ];
        step_under(&room, "Cc", handed, deps, &["Bb", "Aa"])
    };
    let less = [deps[0], deps[1], deps[2], ("Cc", &["Bb", "Ab", "base"])];
    let wrong = brief(&over(&Vec::new(), &less, "pub p : Is\np = λ i. z\n"));
    assert!(wrong.contains("from R.a.Top use a"), "{wrong}");
    AT_THE_TOP.set(true);
    let is_z = "pub p : Path N R.low.Low.v z\np = λ i. z\n";
    for (mounts, holds) in [(&ALL[..5], true), (&ALL[1..], false), (&ALL[..5], true)] {
        MOUNTS.set(mounts);
        assert_eq!(over(&aa, deps, is_z).accepted(), holds);
    }
    // (two mounts change places under a text that names both; and one more mount moves nothing)
    const BOTH: [[&str; 3]; 8] = [
        ["Cc", "Aa", "R.x"],
        ["Cc", "Ab", "R.y"],
        ["Cc", "Bb", "R.a"],
        ["Aa", "Aa", "R.a"],
        ["Bb", "Aa", "own"],
        ["Bb", "Bb", "R.b"],
        ["Cc", "Aa", "R.y"],
        ["Cc", "Ab", "R.x"],
    ];
    const MORE: [[&str; 3]; 7] = [
        BOTH[0],
        BOTH[1],
        BOTH[2],
        BOTH[3],
        BOTH[4],
        BOTH[5],
        ["Cc", "Cc", "R.c"],
    ];
    let names_both = "pub p : Path N R.x.Low.v z\np = λ i. z\n\nabbrev pub y : N\ny = R.y.Low.v\n";
    for (mounts, holds, made) in [
        (&BOTH[..6], true, true),
        (&MORE[..], true, false),
        (&BOTH[2..], false, true),
    ] {
        MOUNTS.set(mounts);
        let c = over(&aa, deps, names_both);
        let origin = &c.module("Cc.Top").expect("reported").origin;
        let taken = origin.taken_from_its_file().is_some();
        assert_eq!((c.accepted(), taken), (holds, !made));
    }
    AT_THE_TOP.set(false);
    MOUNTS.set(&[]);
}

/// A library that is mounted as a child is reached through it from step to step, also where neither it nor its parent is handed; and a kept file goes when another library is that child.
#[test]
fn a_mounted_child_is_carried_from_step_to_step() {
    let room = Room::new("mounted-child");
    let low = |v: &str| format!("from base.Nat use N, z, s\n\nabbrev pub v : N\nv = {v}\n");
    let [aa, ab] = [("Aa.Top", "z"), ("Ab.Top", "s z")].map(|(top, v)| vec![(top, low(v))]);
    let bb = vec![
        ("Bb.Top", "pub from Bb.Kid.Top use v\n".to_string()),
        ("Bb.Kid", A_CHILD_ALONE.to_string()),
    ];
    let c = "from base.Nat use N, z, Path\n\npub p : Path N Bb.Kid.Top.v z\np = λ i. Bb.Top.v\n";
    let cc = vec![("Cc.Top", c.to_string())];
    let dd = vec![(
        "Dd.Top",
        "from Cc.Top use p\n\nabbrev pub u : Type 0 → Type 0\nu A = A\n".to_string(),
    )];
    let deps: &[(&'static str, &[&str])] = &[
        ("Aa", &["base"]),
        ("Ab", &["base"]),
        ("Bb", &["Aa", "Ab"]),
        ("Cc", &["Bb", "base"]),
        ("Dd", &["Cc"]),
    ];
    const KIDS: [[&str; 3]; 2] = [["Bb", "Aa", "Bb.Kid"], ["Bb", "Ab", "Bb.Kid"]];
    for (kid, holds) in [(0, true), (1, false), (0, true)] {
        MOUNTS.set(&KIDS[kid..=kid]);
        let lower = || vec![("Aa", aa.clone()), ("Ab", ab.clone()), ("Bb", bb.clone())];
        let made = step_under(&room, "Bb", lower(), &deps[..3], &[]);
        assert!(made.accepted(), "{}", brief(&made));
        let handed = lower().into_iter().chain([("Cc", cc.clone())]).collect();
        let made = step_under(&room, "Cc", handed, &deps[..4], &["Bb"]);
        assert_eq!(made.accepted(), holds, "{}", brief(&made));
    }
    let none = ["Aa", "Ab", "Bb"].map(|absent| (absent, Vec::new()));
    let handed = none.into_iter().chain([("Cc", cc), ("Dd", dd)]).collect();
    let made = step_under(&room, "Dd", handed, deps, &["Cc"]);
    assert!(made.accepted(), "{}", brief(&made));
    MOUNTS.set(&[]);
}

/// A part that is alone is taken as it lies, which is what joining it with nothing gives.
#[test]
fn a_part_by_itself_is_what_joining_gives() {
    let room = Room::new("alone");
    for shows in [None, Some("Aa.Nat")] {
        lower_steps(&room, AA_NAT);
        SHOWS.set(shows);
        let both = vec![("Aa", aa(AA_NAT)), ("Bb", vec![("Bb.Top", BB.to_string())])];
        step(&room, "Bb", &["Bb.Top"], both, &["Aa"]);
        SHOWS.set(None);
        let parts = files(&room.0.join("Bb/carried")).into_iter();
        let parts =
            Vec::from_iter(parts.filter(|(at, _)| at.extension() == Some("oantt".as_ref())));
        assert_eq!(parts.len(), 2);
        for (at, part) in parts {
            let met = |at| (crate::session::Lent::from(part.clone()), at);
            let joined = crate::carried::joined(&[met(0)]);
            let taken = crate::carried::as_one(vec![met(0)]).map(|(bytes, _)| bytes.to_vec());
            let twice = crate::carried::joined(&[met(0), met(1)]);
            assert!(
                taken == joined && taken == twice && taken == Ok(part),
                "{at:?}"
            );
        }
    }
}

/// A part gives nobody a way to a module that the plug-in can make itself. While `Aa`'s plug-in stated `Aa.Secret` as a child, `Bb` named it, and its step
/// carried a part of it. Now the plug-in states it as nobody's child, and still makes it for whoever has its whole name. In a check that is handed `Aa`
/// whole and lists `Bb`'s old directory, the part does not make the name a child: else a `use` path would lead to the real table.
#[test]
fn a_part_opens_no_way_to_a_module_that_its_plug_in_can_make() {
    let room = Room::new("secret");
    let aa = || {
        vec![
            ("Aa.Nat", AA_NAT.to_string()),
            (
                "Aa.Secret",
                "from Aa.Nat use N, z\n\nabbrev pub x : N\nx = z\n".to_string(),
            ),
        ]
    };
    let over = |own: &str| {
        format!("from Aa.Secret use x\nfrom Aa.Nat use N\n\nabbrev pub {own} : N\n{own} = x\n")
    };
    let bb = || vec![("Bb.Top", over("y"))];
    let a = step(
        &room,
        "Aa",
        &["Aa.Nat", "Aa.Secret"],
        vec![("Aa", aa())],
        &[],
    );
    assert!(a.accepted(), "{}", brief(&a));
    let b = step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    );
    assert!(b.accepted(), "{}", brief(&b));
    assert!(
        room.0
            .join("Bb")
            .join("carried")
            .join("Aa.Secret.oantt")
            .exists(),
        "PREMISE: a part of it lies below"
    );
    SECRET_STATED.with(|stated| stated.set(false));
    let handed = vec![("Aa", aa()), ("Cc", vec![("Cc.Top", over("w"))])];
    let c = step(&room, "Cc", &["Cc.Top"], handed, &["Aa", "Bb"]);
    assert!(
        !c.accepted(),
        "a part made a way to a module that is nobody's child"
    );
    assert!(
        brief(&c).contains("`Aa` has no such child"),
        "{}",
        brief(&c)
    );
}

/// Nor does a part's import line bring such a module. Else `Aa` could gain a text with a record of that name while no list moves, under modules that stand as judged.
#[test]
fn a_parts_import_line_brings_no_module_that_is_nobodys_child() {
    let room = Room::new("unlisted");
    let texts = |all: &[(&'static str, &str)]| {
        Vec::from_iter(all.iter().map(|(name, text)| (*name, text.to_string())))
    };
    let secret = "abbrev pub T : record { T : Type 0 } → Type 0\nT r = ⊥\n";
    let secret = ("Aa.Secret", secret);
    let bb = texts(&[("Bb.Top", "pub from Aa.Secret use T\n")]);
    EVERYWHERE.set("Aa");
    STATEMENTS_ALONE.set(true);
    SHOWS.set(Some("Bb.Top"));
    let handed = vec![("Aa", texts(&[secret])), ("Bb", bb)];
    assert!(step(&room, "Bb", &["Bb.Top"], handed, &[]).accepted());
    SECRET_STATED.set(false);
    let record = ("Aa", "pub record Secret : Type 1 where\n  pub T : Type 0\n");
    let boom = "k : Aa.Secret → Type 0\nk = Aa.Secret.T\n\nboom : ⊥\nboom = Cc.M.v tt\n";
    for (aa, top) in [(vec![secret], ""), (vec![secret, record], boom)] {
        let s = "abbrev pub S : Type 0\nS = Bb.Top.T (record { T = Unit {0} })\n";
        let v = "pub v : Cc.U.S → ⊥\nv x = x\n";
        let cc = texts(&[("Cc.U", s), ("Cc.M", v), ("Cc.Top", top)]);
        let handed = vec![("Aa", texts(&aa)), ("Bb", Vec::new()), ("Cc", cc)];
        let roots = ["Cc.Top", "Cc.M", "Cc.U"];
        let c = step_as(&room, "Cc", &roots, handed, &["Bb"], false);
        let said = brief(&c);
        assert!(said.contains("`Aa` has no child module"), "{said}");
    }
}

/// Nor are a part's import lines held to privacy on the way. `Aa.Mid.Hid` is private to `Aa.Mid`. What `Bb.Top` mentions reaches an item of it, lawfully,
/// through `Aa.Mid`; so the part of `Bb.Top` that `Cc`'s step carries imports it. `Dd` names `Cc` and `Aa`: it has `Aa` whole, with its marks, and `Bb` in parts.
#[test]
fn a_parts_import_lines_are_held_to_no_privacy_on_the_way() {
    let room = Room::new("private");
    let aa = || {
        vec![
            ("Aa.Base", HEAD.to_string()),
            (
                "Aa.Mid.Hid",
                "from Aa.Base use N, z\n\nabbrev pub h : N\nh = z\n".to_string(),
            ),
            ("Aa.Mid", "pub from Aa.Mid.Hid use h as m\n".to_string()),
        ]
    };
    let bb = || {
        vec![(
            "Bb.Top",
            "pub from Aa.Base use N\nfrom Aa.Mid use m\n\nabbrev pub b : N\nb = m\n".to_string(),
        )]
    };
    let cc = || {
        vec![(
            "Cc.Top",
            "from Bb.Top use N, b\n\nabbrev pub c : N\nc = b\n".to_string(),
        )]
    };
    let dd = "from Aa.Base use N\nfrom Cc.Top use c\n\nabbrev pub d : N\nd = c\n";
    let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{}", brief(c));
    accepted(&step(&room, "Aa", &["Aa.Mid"], vec![("Aa", aa())], &[]));
    accepted(&step(
        &room,
        "Bb",
        &["Bb.Top"],
        vec![("Aa", aa()), ("Bb", bb())],
        &["Aa"],
    ));
    accepted(&step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![("Aa", Vec::new()), ("Bb", bb()), ("Cc", cc())],
        &["Bb"],
    ));
    // PREMISES: the name is private where Aa is whole, and the part imports it
    let peeks = vec![
        ("Aa", aa()),
        (
            "Pp",
            vec![("Pp.Top", "from Aa.Mid.Hid use h\n".to_string())],
        ),
    ];
    let p = step(&room, "Pp", &["Pp.Top"], peeks, &["Aa"]);
    assert!(
        brief(&p).contains("is private to `Aa.Mid`"),
        "{}",
        brief(&p)
    );
    let part =
        std::fs::read(room.0.join("Cc").join("carried").join("Bb.Top.oantt")).expect("carried");
    let header = crate::artifact::Header::parse(&part).expect("parsed");
    assert!(
        header
            .imports
            .iter()
            .any(|line| line.module == "Aa.Mid.Hid"),
        "{:?}",
        header.imports
    );
    let handed = vec![
        ("Aa", aa()),
        ("Bb", Vec::new()),
        ("Cc", cc()),
        ("Dd", vec![("Dd.Top", dd.to_string())]),
    ];
    accepted(&step(&room, "Dd", &["Dd.Top"], handed, &["Aa", "Cc"]));
    // And the line gives no TEXT the name: in the same graph, with the part's line in it, a text that writes the path is refused as ever.
    let peeks = format!("from Aa.Mid.Hid use h\n{dd}");
    let handed = vec![
        ("Aa", aa()),
        ("Bb", Vec::new()),
        ("Cc", cc()),
        ("De", vec![("De.Top", peeks)]),
    ];
    let e = step(&room, "De", &["De.Top"], handed, &["Aa", "Cc"]);
    assert!(
        brief(&e).contains("is private to `Aa.Mid`"),
        "{}",
        brief(&e)
    );
}

/// An import that a plug-in states for a module that it fills is held to privacy, also where the check has only a part of the private module.
#[test]
fn a_stated_import_of_a_private_module_is_refused_over_parts_too() {
    let room = Room::new("private-import");
    let aa = || {
        vec![
            ("Aa.Base", HEAD.to_string()),
            (
                "Aa.Mid.Hid",
                "from Aa.Base use N, z\n\nabbrev pub h : N\nh = z\n".to_string(),
            ),
            ("Aa.Mid", "pub from Aa.Mid.Hid use h\n".to_string()),
        ]
    };
    let bb = || {
        let top = "from Aa.Base use N\nfrom Aa.Mid use h\n\nabbrev pub b : N\nb = h\n";
        ("Bb", vec![("Bb.Top", top.to_string())])
    };
    assert!(step(&room, "Aa", &["Aa.Mid"], vec![("Aa", aa())], &[]).accepted());
    assert!(step(&room, "Bb", &["Bb.Top"], vec![("Aa", aa()), bb()], &["Aa"]).accepted());
    for (own, top, aa, below) in [
        ("Cc", "Cc.Top", aa(), &["Aa", "Bb"][..]),
        ("Cd", "Cd.Top", Vec::new(), &["Bb"]),
    ] {
        let filled = "filled: x : Aa.Base.N = Aa.Mid.Hid.h".to_string();
        let handed = vec![("Aa", aa), bb(), (own, vec![(top, filled)])];
        let said = brief(&step(&room, own, &[top], handed, below));
        assert!(said.contains("is private to `Aa.Mid`"), "{own}: {said}");
    }
}

/// That one module may state an import lets no other do so: not one from which it is private, nor one of a library that does not declare it.
/// (`Top` states the module that may first.)
#[test]
fn a_stated_import_is_held_to_each_module_that_states_it() {
    let text = |it: &str| it.to_string();
    let base = format!(
        "{HEAD}abbrev pub n : N
n = z
"
    );
    let hidden = "filled: x : Aa.Base.N = Aa.Mid.Hid.h";
    let aa = vec![
        ("Aa.Base", base),
        ("Aa.Mid", text("")),
        (
            "Aa.Mid.Hid",
            text(
                "from Aa.Base use N, z

abbrev pub h : N
h = z
",
            ),
        ),
        ("Aa.Mid.In", text(hidden)),
        ("Aa.Out", text(hidden)),
        ("Aa.Top", text("filled: y : Aa.Mid.In.x = Aa.Out.x")),
    ];
    let plain = "filled: x : Aa.Base.N = Aa.Base.n";
    let bb = vec![("Bb.In", text(plain))];
    let cc = vec![
        ("Cc.Out", text(plain)),
        ("Cc.Top", text("filled: y : Bb.In.x = Cc.Out.x")),
    ];
    let deps: &[(&'static str, &[&str])] = &[("Aa", &[]), ("Bb", &["Aa"]), ("Cc", &["Bb"])];
    for (own, may, may_not, why) in [
        ("Aa", "Aa.Mid.In", "Aa.Out", "is private to `Aa.Mid`"),
        ("Cc", "Bb.In", "Cc.Out", "that it declares as a dependency"),
    ] {
        let handed = vec![("Aa", aa.clone()), ("Bb", bb.clone()), ("Cc", cc.clone())];
        let c = step_under(&Room::new("stated-import"), own, handed, deps, &[]);
        let accepted = |name| c.module(name).expect("reported").accepted();
        let said = brief(&c);
        assert!(accepted(may) && !accepted(may_not), "{said}");
        assert!(said.contains(why), "{said}");
    }
}

/// A look that was made ahead is for its own text alone. `Aa.Top`'s `use` line has `Aa.Unstated` read, and the next module to be visited is `Lib`.
#[test]
fn a_look_made_ahead_serves_no_other_text() {
    let aa = [
        ("Aa.Top", "filled: x : Lib.U = Lib.v uses Aa.Unstated.y"),
        ("Aa.Unstated", "filled: y : Lib.U = Lib.v"),
    ];
    let handed = vec![("Aa", aa.map(|(name, text)| (name, text.to_string())).into())];
    DRAWS.set(Some(1));
    let room = Room::new("look-ahead");
    let c = step_as(&room, "Aa", &["Aa.Top", "Aa.Unstated"], handed, &[], false);
    DRAWS.set(None);
    assert!(c.accepted(), "{}", brief(&c));
}

/// Two modules that lend syntax wait for the table of `Aa.Low`, which `Aa.First` leaves unopened. The one below it gets the whole table, and the other its `pub` rows.
#[test]
fn those_that_wait_for_a_table_get_each_its_own_view() {
    let room = Room::new("views-to-come");
    let low =
        "from Aa.Nat use N, z, s\n\nabbrev hid : N\nhid = s z\n\nabbrev pub nil : N\nnil = z\n";
    let syn = "from Aa.Nat use N\nfrom Aa.Low use nil\n\nabbrev pub x : N\nx = nil\n";
    let mid = "from Aa.Nat use N\nfrom Aa.Low.Syn use x\nfrom Aa.Syn use x as y\n\npub m : N\nm = x\n\npub n : N\nn = y\n";
    let first = "from Aa.Nat use N, z\nfrom Aa.Mid use m\n\npub f : N\nf = m\n";
    let asks = |by: &str, gets: &str| {
        format!(
            "from {by} use syntax ⟦◌⟧\nfrom Aa.Nat use N, z, s\nfrom Aa.First use f\n\npub g : N\ng = f\n\npub p : Id N ⟦Aa.Low hid or Aa.Low nil⟧ {gets}\np = refl\n"
        )
    };
    // (from nothing, and then with the three top modules edited)
    for edit in ["", "\nk : N\nk = z\n"] {
        let aa = vec![
            ("Aa.Nat", HEAD.to_string()),
            ("Aa.Low", low.to_string()),
            ("Aa.Low.Syn", syn.to_string()),
            ("Aa.Syn", syn.to_string()),
            ("Aa.Mid", mid.to_string()),
            ("Aa.First", first.to_string() + edit),
            ("Aa.In", asks("Aa.Low.Syn", "(s z)") + edit),
            ("Aa.Out", asks("Aa.Syn", "z") + edit),
        ];
        let roots = ["Aa.In", "Aa.Out"];
        let c = step_as(&room, "Aa", &roots, vec![("Aa", aa)], &[], false);
        assert!(c.accepted(), "{edit:?}: {}", brief(&c));
    }
}

/// In a check that holds a part, the check's own directory serves no module for which a lower step states a hash. `Pk` keeps its
/// directory. Once, `Bb`'s file was stale, since `Aa` had moved under it, so `Pk`'s check made `Bb.Top` itself and kept the file.
/// HONEST: both lower steps run again. The kept check takes `Bb`'s file from `Bb`'s directory, as a check from nothing does.
/// A MIX: then an abstract body of `Aa` that `Bb` never looked at moves, and `Bb`'s step does not run. The kept copy would stand by its reads, where
/// the file below is held to its hash. Kept and from nothing say the same.
#[test]
fn a_kept_directory_serves_no_module_for_which_a_lower_step_states_a_hash() {
    kept_lower("kept-lower", true);
}

/// Whether the checked file at `path`, which must be there, is a source-only marker.
fn marker(path: &Path) -> bool {
    let bytes = std::fs::read(path).expect("a file is there");
    crate::artifact::Header::parse(&bytes)
        .expect("parsed")
        .source_only
}

/// The same story's mix, by itself.
#[test]
fn a_kept_directory_and_an_empty_one_refuse_the_same_mix() {
    kept_lower("kept-mix", false);
}

/// `honest`: what the kept check does after both lower steps ran again is looked at; else only what it does with the mix.
fn kept_lower(tag: &str, honest: bool) {
    let room = Room::new(tag);
    let nat = |ty: &str, v: &str| {
        format!("{HEAD}abbrev pub Id2 : Type 0 → Type 0\nId2 A = A\n\npub h : {ty}\nh = {v}\n")
    };
    let aa = |ty: &str, v: &str| vec![("Aa.Nat", nat(ty, v))];
    let bb = || {
        vec![(
            "Bb.Top",
            "from Aa.Nat use N, h\n\nabbrev pub t : N\nt = h\n".to_string(),
        )]
    };
    let zz = || {
        vec![(
            "Zz.Deep",
            "pub data Y : Type 0 where\n  y : Y\n".to_string(),
        )]
    };
    let gg = || vec![("Gg.Top", "pub from Zz.Deep use Y, y\n".to_string())];
    let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{}", brief(c));
    let lower = |dir: &'static str, ty: &str, v: &str| {
        let _ = std::fs::remove_dir_all(room.0.join(dir));
        accepted(&match dir {
            "Aa" => step(&room, "Aa", &["Aa.Nat"], vec![("Aa", aa(ty, v))], &[]),
            _ => step(
                &room,
                "Bb",
                &["Bb.Top"],
                vec![("Aa", aa(ty, v)), ("Bb", bb())],
                &["Aa"],
            ),
        });
    };
    // (the check holds a part of Zz, which Bb does not reach)
    let top = |ty: &str, v: &str, own: &'static str, name: &'static str| {
        let text =
            "from Bb.Top use t\nfrom Gg.Top use Y, y\n\nabbrev pub v : Y\nv = y\n".to_string();
        let handed = vec![
            ("Aa", aa(ty, v)),
            ("Bb", bb()),
            ("Zz", Vec::new()),
            ("Gg", gg()),
            (own, vec![(name, text)]),
        ];
        step_as(&room, own, &[name], handed, &["Aa", "Bb", "Gg"], false)
    };
    lower("Aa", "N", "z");
    lower("Bb", "N", "z");
    accepted(&step(&room, "Zz", &["Zz.Deep"], vec![("Zz", zz())], &[]));
    accepted(&step(
        &room,
        "Gg",
        &["Gg.Top"],
        vec![("Zz", zz()), ("Gg", gg())],
        &["Zz"],
    ));
    lower("Aa", "Id2 N", "z");
    accepted(&top("Id2 N", "z", "Pk", "Pk.Top"));
    assert!(
        !marker(&room.0.join("Pk").join("Bb.Top.oantt")),
        "PREMISE: the check made Bb.Top itself, and kept the file"
    );
    if honest {
        // (while Bb's step has not run again, each run passes its own copy over, finds the file below stale, and makes the module again)
        let again = top("Id2 N", "z", "Pk", "Pk.Top");
        accepted(&again);
        let origin = &again.module("Bb.Top").expect("reported").origin;
        assert!(
            !matches!(origin, ModuleOrigin::Artifact { .. }),
            "{origin:?}"
        );
    }
    lower("Bb", "Id2 N", "z");
    if honest {
        let kept = top("Id2 N", "z", "Pk", "Pk.Top");
        accepted(&kept);
        let b = kept.module("Bb.Top").expect("reported");
        assert!(
            matches!(b.origin, ModuleOrigin::Artifact { .. }),
            "{:?}",
            b.origin
        );
        let at = b.checked_file_at.as_ref().expect("read somewhere");
        assert!(at.starts_with(room.0.join("Bb")), "{}", at.display());
        return;
    }
    // a mix
    lower("Aa", "Id2 N", "s z");
    let (kept, fresh) = (
        top("Id2 N", "s z", "Pk", "Pk.Top"),
        top("Id2 N", "s z", "Pf", "Pf.Top"),
    );
    assert!(
        !fresh.accepted() && brief(&fresh).contains(crate::carried::DISAGREE),
        "{}",
        brief(&fresh)
    );
    assert!(
        !kept.accepted() && brief(&kept).contains(crate::carried::DISAGREE),
        "{}",
        brief(&kept)
    );
}

/// A kept file of another text hides nothing of the file below where the new text names a module by a PATH alone. `Bb.Top` comes to name `base.Tall`,
/// the tallest module that it reaches, by a path and with no `use` line. The check's own directory holds a file of `Bb.Top`'s earlier text, from a
/// run in which the file below was stale. The module's visit takes the file below, with the paths that it states, so the file is loaded, as over an
/// empty directory. No assertion counts readings of the text, so this test does not show that the extra reading has gone.
/// `Bb.Top` reaches no part here, and no marker lies in the place of the kept file: neither case is covered.
#[test]
fn a_kept_file_of_another_text_hides_no_path_of_the_file_below() {
    kept_of_another_text("kept-paths", "base.Tall.tall");
}

/// So with a `use` line that nothing uses, which counts for nothing in a module's number in the unfolding order. Only a module of
/// a library of files has such lines. `base.F` is `Bb`'s own too, so its file lies below. It comes to have a line for `base.Tall` that nothing uses:
/// it stands two high, and five if the line counts, and `base.Q` stands three high. The check's own directory holds a file of `base.F`'s earlier
/// text. `Pk.Top`, which is elaborated in the check, solves an implicit argument by comparing `f _` with `q z`, and which of the two conversion
/// unfolds first, the one whose module stands higher, decides how many steps that takes. Over the kept directory `uses` takes the steps that it takes
/// over an empty one. THE CONTROL: with the line used, it takes others.
#[test]
fn the_file_below_is_taken_with_the_idle_lines_that_it_states() {
    let room = Room::new("kept-idle");
    let write = |file: &str, text: &str| {
        std::fs::create_dir_all(room.0.join("base")).expect("a folder");
        super::tree::write(room.0.join(file), text).expect("written");
    };
    let f = |line: &str, leans: &str| {
        let text = format!("from base.Nat use N\n{line}\nabbrev pub f : N → N\nf n = n\n{leans}");
        write("base/F.antt", &text);
    };
    write(
        "base/Mid.antt",
        "from base.Nat use N\nfrom base.More use two\n\nabbrev pub mid : N\nmid = two\n",
    );
    write(
        "base/Tall.antt",
        "from base.Nat use N\nfrom base.Mid use mid\n\nabbrev pub tall : N\ntall = mid\n",
    );
    write(
        "base/Q.antt",
        "from base.Nat use N\nfrom base.More use two\n\nabbrev pub q : N → N\nq n = n\n\nabbrev leans : N\nleans = two\n",
    );
    let bb = || {
        let text = "from base.Nat use N\nfrom base.F use f\n\nabbrev pub b : N → N\nb = f\n";
        vec![("Bb.Top", text.to_string())]
    };
    let zz = || vec![("Zz.Top", "pub data Y : Type 0 where\n  y : Y\n".to_string())];
    let gg = || vec![("Gg.Top", "pub from Zz.Top use Y, y\n".to_string())];
    let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{}", brief(c));
    let deps: &[(&'static str, &[&str])] = &[
        ("Bb", &["base"]),
        ("Zz", &[]),
        ("Gg", &["Zz"]),
        ("Pk", &["Bb", "Gg", "base"]),
    ];
    let lower_bb = || {
        let _ = std::fs::remove_dir_all(room.0.join("Bb"));
        let own_too: [&[&str]; 2] = [&["base.F"], &[]];
        accepted(&step_under_with(
            &room,
            "Bb",
            vec![("Bb", bb())],
            deps,
            &[],
            own_too,
        ));
    };
    // (The check holds a part of Zz.) Where `base.F` and `Pk.Top` came from, and the steps of `uses`.
    let top = |more: &str, held_below: &[&str]| {
        let text = format!(
            "from base.Nat use N, z\nfrom base.F use f\nfrom base.Q use q\nfrom Bb.Top use b\nfrom Gg.Top use Y, y\n\nabbrev pick : {{m : N}} → Id N (f m) (q z) → N\npick p = z\n\nabbrev pub uses : N\nuses = pick refl\n\nabbrev pub w : N\nw = b z\n\nabbrev pub v : Y\nv = y\n{more}"
        );
        let handed = vec![
            ("Bb", bb()),
            ("Zz", Vec::new()),
            ("Gg", gg()),
            ("Pk", vec![("Pk.Top", text)]),
        ];
        let c = step_under_with(&room, "Pk", handed, deps, &["Bb", "Gg"], [&[], held_below]);
        accepted(&c);
        let origin = |m: &str| c.module(m).expect("reported").origin.clone();
        let top = &c.module("Pk.Top").expect("reported").decls;
        let uses = top.iter().find(|d| d.name == "uses");
        let steps = uses.map(|d| (d.steps.elaboration, d.steps.kernel));
        (origin("base.F"), origin("Pk.Top"), steps)
    };
    let (line, more) = (
        "from base.Tall use tall\n",
        "\nabbrev pub more : N\nmore = z\n",
    );
    accepted(&step_under(&room, "Zz", vec![("Zz", zz())], deps, &[]));
    let handed = vec![("Zz", zz()), ("Gg", gg())];
    accepted(&step_under(&room, "Gg", handed, deps, &["Zz"]));
    f("", "");
    lower_bb();
    // (nothing below may hold `base.F` yet, so the check makes it itself)
    top("", &[]);
    assert!(
        !marker(&room.0.join("Pk").join("base.F.oantt")),
        "PREMISE: the check made base.F itself, and kept the file"
    );
    let from_a_file = |origin: &ModuleOrigin| matches!(origin, ModuleOrigin::Artifact { .. });
    f(line, "");
    lower_bb();
    let kept = top(more, &["base.F"]);
    std::fs::remove_dir_all(room.0.join("Pk")).expect("removed");
    let fresh = top(more, &["base.F"]);
    for (how, run) in [("kept", &kept), ("empty", &fresh)] {
        assert!(from_a_file(&run.0), "{how}: base.F: {:?}", run.0);
        assert!(
            !from_a_file(&run.1),
            "PREMISE, {how}: Pk.Top is elaborated: {:?}",
            run.1
        );
    }
    assert_eq!(
        kept.2, fresh.2,
        "over the kept directory `uses` takes other steps"
    );
    // the control
    f(line, "\nabbrev leans : N\nleans = tall\n");
    lower_bb();
    std::fs::remove_dir_all(room.0.join("Pk")).expect("removed");
    assert_ne!(
        top(more, &["base.F"]).2,
        fresh.2,
        "PREMISE: the order of the two modules does not move the steps of `uses`"
    );
}

/// So in the two cases in which what lies at the module's place in the check's own directory is neither a file of the module nor a plain marker.
/// A MARKER THAT RETIRES A FILE WHICH FAILED TO LOAD, over a module that reaches a part: only the whole graph can tell that it
/// does, so the file below is taken late ([`DepGraph::take_lower_files_from_below`]). What that file states of the text, its paths and its idle
/// lines, the module's visit must have taken already. Else the file is passed over for a path that "has come or gone", and the text is read
/// again. That reading stops at `from Zz.Top use Y`, since a part's table is empty, and so before the path: no edge is laid, and the module, which
/// cannot be made from its text over a part, is stopped. A FOLDER: the visit takes the file below at once. Each gives what an empty directory gives.
#[test]
fn past_a_retiring_marker_and_past_a_folder_the_file_below_is_taken_with_what_it_states() {
    what_lies_at_the_modules_place("kept-late", Reaches::ByALine, false);
}

/// Where the module reaches no part, the retiring marker stays in force, and the module is made from its text: `uses` takes the steps that it takes
/// over an empty directory. An honest head says what the reading before the check finds, so there what the visit took cannot show. So a third
/// run has a file below whose head lies about the idle line: the reading puts that right.
#[test]
fn a_retiring_marker_that_stays_in_force_moves_no_number() {
    what_lies_at_the_modules_place("kept-in-force", Reaches::Nothing, false);
}

/// So where the module reaches the part only through another module, `base.Via`, and has no line of its own that brings a name from a part. There
/// the text is read to its end, so a visit that took nothing from the file below would cost only a second look. This test holds that such a run gives what an
/// empty directory gives, the idle lines among that. That the second look is saved is shown by no test: none counts readings.
#[test]
fn so_where_the_part_is_reached_through_another_module() {
    what_lies_at_the_modules_place("kept-late-via", Reaches::ThroughAnother, false);
}

/// At the top of a build a check has second places ([`Cache::second_place_of`]). A retiring marker keeps the visit from a file that lies there: else the file below is not taken late, and a
/// module that reaches a part is stopped.
#[test]
fn at_the_top_past_a_retiring_marker_the_file_below_goes_before_one_at_the_second_place() {
    what_lies_at_the_modules_place("kept-late-top", Reaches::ByALine, true);
}

/// How `base.F` reaches `Zz.Top`, which the check is not handed.
#[derive(Clone, Copy, PartialEq)]
enum Reaches {
    /// by a `use` line of its own
    ByALine,
    /// by a line for `base.Via`, which has such a line, and is `Bb`'s own too
    ThroughAnother,
    Nothing,
}

/// `base.F` is `Bb`'s own too, so its file lies below. It names `base.More` by a path alone, and has a line for `base.Tall` that nothing uses: it
/// stands three high, and five if the line counts, and `base.Q` stands four high. The probe is that of
/// [`the_file_below_is_taken_with_the_idle_lines_that_it_states`]. THE CONTROL: with
/// the line used, `uses` takes other steps. A file that cannot be read is not tried: these tests may run as root, who can read every file.
fn what_lies_at_the_modules_place(tag: &str, reaches: Reaches, a_second_file: bool) {
    let reaches_a_part = reaches != Reaches::Nothing;
    let room = Room::new(tag);
    let write = |file: &str, text: &str| {
        std::fs::create_dir_all(room.0.join("base")).expect("a folder");
        super::tree::write(room.0.join(file), text).expect("written");
    };
    let f = |leans: &str| {
        let (line, ty) = match reaches {
            Reaches::ByALine => ("from Zz.Top use Y\n", "Y"),
            Reaches::ThroughAnother => ("from base.Via use via\n", "via"),
            Reaches::Nothing => ("", "N"),
        };
        let text = format!(
            "from base.Nat use N\n{line}from base.Tall use tall\n\nabbrev pub f : N → N\nf n = n\n\nabbrev pub ty : Type 0\nty = {ty}\n\nabbrev pub by_a_path : N\nby_a_path = base.More.two\n{leans}"
        );
        write("base/F.antt", &text);
    };
    if reaches == Reaches::ThroughAnother {
        write(
            "base/Via.antt",
            "from Zz.Top use Y\n\nabbrev pub via : Type 0\nvia = Y\n",
        );
    }
    write(
        "base/Mid.antt",
        "from base.Nat use N\nfrom base.More use two\n\nabbrev pub mid : N\nmid = two\n",
    );
    write(
        "base/Tall.antt",
        "from base.Nat use N\nfrom base.Mid use mid\n\nabbrev pub tall : N\ntall = mid\n",
    );
    write(
        "base/Q.antt",
        "from base.Nat use N\nfrom base.Mid use mid\n\nabbrev pub q : N → N\nq n = n\n\nabbrev leans : N\nleans = mid\n",
    );
    let bb = || {
        let text = "from base.Nat use N\nfrom base.F use f\n\nabbrev pub b : N → N\nb = f\n";
        vec![("Bb.Top", text.to_string())]
    };
    let zz = || vec![("Zz.Top", "pub data Y : Type 0 where\n  y : Y\n".to_string())];
    let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{}", brief(c));
    let deps: &[(&'static str, &[&str])] = &[
        ("base", &["Zz"]),
        ("Zz", &[]),
        ("Bb", &["base"]),
        ("Pk", &["Bb", "base"]),
    ];
    let lower_bb = || {
        let _ = std::fs::remove_dir_all(room.0.join("Bb"));
        let handed = vec![("Zz", zz()), ("Bb", bb())];
        let own_too: [&[&str]; 2] = [&["base.F", "base.Via"], &[]];
        accepted(&step_under_with(
            &room,
            "Bb",
            handed,
            deps,
            &["Zz"],
            own_too,
        ));
    };
    let (own, lower) = (
        room.0.join("Pk").join("base.F.oantt"),
        room.0.join("Bb").join("base.F.oantt"),
    );
    // (The check is not handed Zz.) Whether `base.F` was taken from the file below and `Pk.Top` elaborated, and the steps of `uses`.
    let top = |how: &str| {
        let text = "from base.Nat use N, z\nfrom base.F use f\nfrom base.Q use q\nfrom Bb.Top use b\n\nabbrev pick : {m : N} → Id N (f m) (q z) → N\npick p = z\n\nabbrev pub uses : N\nuses = pick refl\n\nabbrev pub w : N\nw = b z\n";
        let handed = vec![
            ("Bb", bb()),
            ("Zz", Vec::new()),
            ("Pk", vec![("Pk.Top", text.to_string())]),
        ];
        AT_THE_TOP.set(a_second_file);
        let c = step_under_with(
            &room,
            "Pk",
            handed,
            deps,
            &["Bb"],
            [&[], &["base.F", "base.Via"]],
        );
        AT_THE_TOP.set(false);
        assert!(c.accepted(), "{how}: {}", brief(&c));
        let from_a_file = |m: &str| {
            matches!(
                c.module(m).expect("reported").origin,
                ModuleOrigin::Artifact { .. }
            )
        };
        let at = c
            .module("base.F")
            .expect("reported")
            .checked_file_at
            .clone();
        let top = &c.module("Pk.Top").expect("reported").decls;
        let uses = top.iter().find(|d| d.name == "uses");
        let steps = uses.map(|d| (d.steps.elaboration, d.steps.kernel));
        (
            from_a_file("base.F") && at.as_deref() == Some(&*lower),
            !from_a_file("Pk.Top"),
            steps,
        )
    };
    accepted(&step_under(&room, "Zz", vec![("Zz", zz())], deps, &[]));
    f("");
    lower_bb();
    assert_eq!(
        room.0
            .join("Bb")
            .join("carried")
            .join("Zz.Top.oantt")
            .exists(),
        reaches_a_part,
        "PREMISE: Bb's step carried a part of Zz.Top if base.F reaches it, and else none"
    );
    let fresh = top("over an empty directory");
    assert!(
        fresh.0 && fresh.1,
        "PREMISE, over an empty directory: base.F comes from the file below, and Pk.Top is elaborated"
    );
    // (The last only where the marker stays in force, so that the file below is not loaded: its head is made to say that the text has no idle line,
    // by which `base.F` would stand five high. The control makes the file anew.)
    const LIES: &str = "a retiring marker, over a file below whose head lies";
    let cases: &[&str] = match reaches_a_part {
        true => &["a retiring marker", "a folder"],
        false => &["a retiring marker", "a folder", LIES],
    };
    for &lies_there in cases {
        std::fs::remove_dir_all(room.0.join("Pk")).expect("removed");
        if lies_there == "a folder" {
            std::fs::create_dir_all(&own).expect("a folder");
        } else {
            let below = std::fs::read(&lower).expect("written");
            let source = crate::artifact::Header::parse(&below)
                .expect("parsed")
                .stated
                .source;
            let why = "RoundTrip(\"the loader panicked\")";
            let retired = crate::session::retire_artifact(&own, &source, why, true);
            assert!(matches!(retired, crate::session::Retired::Marked));
            if a_second_file {
                let second = room.0.join("Pk").join("without-holes");
                std::fs::create_dir_all(&second).expect("a folder");
                std::fs::copy(&lower, second.join("base.F.oantt")).expect("copied");
            }
            if lies_there == LIES {
                let line = b"--@ unused ";
                let from = (below.windows(line.len()).position(|w| w == line))
                    .expect("PREMISE: the file below states an idle line");
                let to = from
                    + below[from..]
                        .iter()
                        .position(|&b| b == b'\n')
                        .expect("a line")
                    + 1;
                let forged = [&below[..from], &below[to..]].concat();
                let forged = crate::artifact::resealed(&forged).expect("a body line");
                std::fs::write(&lower, forged).expect("written");
            }
        }
        let kept = top(lies_there);
        // (a marker that stays in force keeps the file out)
        let from_below = reaches_a_part || lies_there == "a folder";
        assert_eq!(
            kept.0, from_below,
            "{lies_there}: whether base.F comes from the file below"
        );
        assert!(kept.1, "PREMISE, {lies_there}: Pk.Top is elaborated");
        assert_eq!(
            kept.2, fresh.2,
            "{lies_there}: `uses` takes other steps than over an empty directory"
        );
    }
    // the control
    f("\nabbrev leans : N\nleans = tall\n");
    lower_bb();
    std::fs::remove_dir_all(room.0.join("Pk")).expect("removed");
    assert_ne!(
        top("the control").2,
        fresh.2,
        "PREMISE: the order of the two modules does not move the steps of `uses`"
    );
}

/// `Bb.Top` is edited: `t` becomes `term`. The check's own directory holds a file of its earlier text.
fn kept_of_another_text(tag: &str, term: &str) {
    let room = Room::new(tag);
    std::fs::create_dir_all(room.0.join("base")).expect("a folder");
    let tall = "from base.Nat use N\nfrom base.More use two\n\nabbrev pub tall : N\ntall = two\n";
    super::tree::write(room.0.join("base/Tall.antt"), tall).expect("written");
    let aa = |ty: &str| {
        let top = format!(
            "from base.Nat use N, z\n\nabbrev pub Id2 : Type 0 → Type 0\nId2 A = A\n\npub h : {ty}\nh = z\n"
        );
        vec![("Aa.Top", top)]
    };
    let bb = |t: &str| {
        let text = format!(
            "from base.Nat use N\nfrom Aa.Top use h\n\nabbrev pub t : N\nt = {t}\n\nabbrev pub u : N\nu = h\n"
        );
        vec![("Bb.Top", text)]
    };
    let zz = || vec![("Zz.Top", "pub data Y : Type 0 where\n  y : Y\n".to_string())];
    let gg = || vec![("Gg.Top", "pub from Zz.Top use Y, y\n".to_string())];
    let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{}", brief(c));
    let deps: &[(&'static str, &[&str])] = &[
        ("Aa", &["base"]),
        ("Bb", &["Aa", "base"]),
        ("Zz", &[]),
        ("Gg", &["Zz"]),
        ("Pk", &["Bb", "Gg"]),
        ("Pf", &["Bb", "Gg"]),
    ];
    let lower_aa = |ty: &str| {
        let _ = std::fs::remove_dir_all(room.0.join("Aa"));
        accepted(&step_under(&room, "Aa", vec![("Aa", aa(ty))], deps, &[]));
    };
    let lower_bb = |ty: &str, t: &str| {
        let _ = std::fs::remove_dir_all(room.0.join("Bb"));
        let handed = vec![("Aa", aa(ty)), ("Bb", bb(t))];
        accepted(&step_under(&room, "Bb", handed, deps, &["Aa"]));
    };
    // (the check holds a part of Zz, which Bb does not reach)
    let top = |t: &str, own: &'static str, name: &'static str| {
        let text =
            "from Bb.Top use t\nfrom Gg.Top use Y, y\n\nabbrev pub v : Y\nv = y\n".to_string();
        let handed = vec![
            ("Aa", aa("Id2 N")),
            ("Bb", bb(t)),
            ("Zz", Vec::new()),
            ("Gg", gg()),
            (own, vec![(name, text)]),
        ];
        step_under(&room, own, handed, deps, &["Aa", "Bb", "Gg"])
    };
    lower_aa("N");
    lower_bb("N", "h");
    accepted(&step_under(&room, "Zz", vec![("Zz", zz())], deps, &[]));
    let handed = vec![("Zz", zz()), ("Gg", gg())];
    accepted(&step_under(&room, "Gg", handed, deps, &["Zz"]));
    lower_aa("Id2 N");
    accepted(&top("h", "Pk", "Pk.Top"));
    assert!(
        !marker(&room.0.join("Pk").join("Bb.Top.oantt")),
        "PREMISE: the check made Bb.Top itself, and kept the file"
    );
    lower_bb("Id2 N", term);
    for (own, name) in [("Pk", "Pk.Top"), ("Pf", "Pf.Top")] {
        let c = top(term, own, name);
        accepted(&c);
        let b = c.module("Bb.Top").expect("reported");
        assert!(
            matches!(b.origin, ModuleOrigin::Artifact { .. }),
            "{own}: {:?}",
            b.origin
        );
        let at = b.checked_file_at.as_ref().expect("read somewhere");
        assert!(at.starts_with(room.0.join("Bb")), "{own}: {}", at.display());
    }
    // (and hands on the same part of it)
    let part = |own: &str| {
        std::fs::read(room.0.join(own).join("carried/Bb.Top.oantt")).expect("a part of Bb.Top")
    };
    assert!(part("Pk") == part("Pf"), "the two parts of Bb.Top differ");
}

/// Nor does a MARKER in the check's own directory hide such a module's file. One state, but for an edit that is undone. While `Aa` was edited, and handed whole,
/// `Cc`'s check made `Gg.Top` itself, refused it, and left a marker. With the edit undone, `Cc`'s check runs over parts again, on the files of its first run.
/// The marker must not send `Gg.Top`'s text to be checked over a part, through which nothing can be named: the kept directory would refuse for good what an
/// empty one accepts. (A refused declaration alone leaves no marker: the next test. Here the name that the scope check refuses has
/// whole paths behind it, which the reading ahead has read and the check has not, and a module of which antt's two readings differ gets a marker.)
#[test]
fn a_kept_marker_hides_no_file_for_which_a_lower_step_states_a_hash() {
    what_a_refusing_check_left("kept-marker", "Aa.Base.f Aa.Base.k", true);
}

/// Nor does a CHECKED FILE IN PART, which is what a check leaves for a module with a refused declaration. It states the refusal, so it is not gone by for the module
/// itself; and like the marker it must not send the module's text to be checked over a part.
#[test]
fn a_kept_file_in_part_hides_no_file_for_which_a_lower_step_states_a_hash() {
    what_a_refusing_check_left("kept-in-part", "x", false);
}

/// The story of the two tests above. `body`: what `Gg.Top.v` gives back. `leaves_a_marker`: what the refusing check is to leave at the module's place, a marker or a checked file in part.
fn what_a_refusing_check_left(tag: &str, body: &str, leaves_a_marker: bool) {
    let room = Room::new(tag);
    let (one, two) = (
        || two_types("T1", "ca", "cb"),
        || two_types("T0", "cb", "ca"),
    );
    let gg = || {
        vec![(
            "Gg.Top",
            format!(
                "use Aa.Base\npub from Aa.Base use N\n\nabbrev K : Type 0 → Type 0\nK _ = N\n\npub v : N → N\nv = λ (x : K Base.T1). {body}\n"
            ),
        )]
    };
    let cc = || {
        vec![(
            "Cc.Top",
            "from Gg.Top use N, v\n\nabbrev pub w : N → N\nw = v\n".to_string(),
        )]
    };
    let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{}", brief(c));
    accepted(&step(&room, "Aa", &["Aa.Base"], vec![("Aa", one())], &[]));
    accepted(&step(
        &room,
        "Gg",
        &["Gg.Top"],
        vec![("Aa", one()), ("Gg", gg())],
        &["Aa"],
    ));
    let over_parts = || {
        step(
            &room,
            "Cc",
            &["Cc.Top"],
            vec![("Aa", Vec::new()), ("Gg", gg()), ("Cc", cc())],
            &["Gg"],
        )
    };
    accepted(&over_parts());
    std::fs::rename(room.0.join("Aa"), room.0.join("Aa-old")).expect("moved");
    accepted(&step(&room, "Aa", &["Aa.Base"], vec![("Aa", two())], &[]));
    let edited = step(
        &room,
        "Cc",
        &["Cc.Top"],
        vec![("Aa", two()), ("Gg", gg()), ("Cc", cc())],
        &["Aa", "Gg"],
    );
    assert!(!edited.accepted());
    assert_eq!(
        marker(&room.0.join("Cc").join("Gg.Top.oantt")),
        leaves_a_marker,
        "PREMISE: what was left"
    );
    std::fs::remove_dir_all(room.0.join("Aa")).expect("removed");
    std::fs::rename(room.0.join("Aa-old"), room.0.join("Aa")).expect("moved");
    let kept = over_parts();
    accepted(&kept);
    let at = kept
        .module("Gg.Top")
        .expect("reported")
        .checked_file_at
        .clone()
        .expect("read somewhere");
    assert!(at.starts_with(room.0.join("Gg")), "{}", at.display());
}

/// A marker that took the place of a file which failed to LOAD is there to keep that file out of the next run, so that the module is made from
/// its text. It stays in force where that can be done: `Gg.Leaf` reaches no part. `Gg.Top` reaches one, and over a part its
/// text cannot be checked. So its marker is passed over like any other, and the file below is tried again, as in a check from nothing.
#[test]
fn a_marker_that_retired_a_file_below_stays_in_force_where_the_text_can_be_checked() {
    for (tag, why) in [
        ("kept-retired-0", "RoundTrip(\"the loader panicked\")"),
        ("kept-retired-1", "RoundTrip(\"load refused part-way: x\")"),
    ] {
        let room = Room::new(tag);
        let one = || two_types("T1", "ca", "cb");
        let gg = || {
            vec![
                (
                    "Gg.Top",
                    "use Aa.Base\npub from Aa.Base use N\n\npub v : N → N\nv = λ x. x\n"
                        .to_string(),
                ),
                (
                    "Gg.Leaf",
                    "pub data L : Type 0 where\n  l : L\n".to_string(),
                ),
            ]
        };
        let cc = || {
            vec![(
                "Cc.Top",
                "from Gg.Top use N, v\nfrom Gg.Leaf use L, l\n\nabbrev pub w : N → N\nw = v\n\nabbrev pub m : L\nm = l\n".to_string(),
            )]
        };
        let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{tag}: {}", brief(c));
        accepted(&step(&room, "Aa", &["Aa.Base"], vec![("Aa", one())], &[]));
        accepted(&step(
            &room,
            "Gg",
            &["Gg.Top", "Gg.Leaf"],
            vec![("Aa", one()), ("Gg", gg())],
            &["Aa"],
        ));
        let over_parts = || {
            step(
                &room,
                "Cc",
                &["Cc.Top"],
                vec![("Aa", Vec::new()), ("Gg", gg()), ("Cc", cc())],
                &["Gg"],
            )
        };
        accepted(&over_parts());
        for file in ["Gg.Top.oantt", "Gg.Leaf.oantt"] {
            let below = std::fs::read(room.0.join("Gg").join(file)).expect("written");
            let source = crate::artifact::Header::parse(&below)
                .expect("parsed")
                .stated
                .source;
            let retired =
                crate::session::retire_artifact(&room.0.join("Cc").join(file), &source, why, true);
            assert!(matches!(retired, crate::session::Retired::Marked), "{tag}");
        }
        let kept = over_parts();
        accepted(&kept);
        for (name, from_below) in [("Gg.Top", true), ("Gg.Leaf", false)] {
            let m = kept.module(name).expect("reported");
            let loaded = matches!(m.origin, ModuleOrigin::Artifact { .. });
            assert_eq!(loaded, from_below, "{tag}: {name}: {:?}", m.origin);
            let at = m.checked_file_at.as_ref().expect("read somewhere");
            let dir = room.0.join(if from_below { "Gg" } else { "Cc" });
            assert!(at.starts_with(dir), "{tag}: {name}: {}", at.display());
        }
    }
}

/// A part stands for a module only under a root whose library is not at hand. `Aa` once had a module `Aa.Old`. `Gg.Top` names it, and
/// `Gg`'s step carried a part of it. Then `Aa.Old` went, `Aa`'s step ran again, and `Gg`'s did not. A program's check is handed every library whole,
/// `Gg` as it was. From nothing it refuses, since `Gg.Top` names a module that nobody makes. Over the steps' directories it refuses too: the old
/// part is not looked for. (Guards against taking the part and accepting the program.)
/// Nor does a part's import line lead to one, which is a whole name and goes by nobody's children. `Hh`, over `Gg`, carried parts of `Gg.Top` and of `Aa.Old`.
/// A check is handed `Aa` and `Hh` whole, and `Gg` in parts: the part of `Gg.Top` imports `Aa.Old`, which nobody makes.
#[test]
fn a_library_at_hand_takes_no_part() {
    let room = Room::new("at-hand");
    let old = || ("Aa.Old", format!("{HEAD}pub x : N\nx = z\n"));
    let new = || ("Aa.New", "pub data M : Type 0 where\n  m : M\n".to_string());
    let gg = || {
        vec![(
            "Gg.Top",
            "from Aa.Old use x\npub from Aa.Old use N\n\nabbrev pub t : N\nt = x\n".to_string(),
        )]
    };
    let top = "from Gg.Top use N, t\nfrom Aa.New use M, m\n\nabbrev pub u : N\nu = t\n\nabbrev pub v : M\nv = m\n";
    let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{}", brief(c));
    let both = || vec![old(), new()];
    accepted(&step(
        &room,
        "Aa",
        &["Aa.Old", "Aa.New"],
        vec![("Aa", both())],
        &[],
    ));
    accepted(&step(
        &room,
        "Gg",
        &["Gg.Top"],
        vec![("Aa", both()), ("Gg", gg())],
        &["Aa"],
    ));
    let hh = || {
        vec![(
            "Hh.Top",
            "from Gg.Top use t\npub from Gg.Top use N\n\nabbrev pub h : N\nh = t\n".to_string(),
        )]
    };
    accepted(&step(
        &room,
        "Hh",
        &["Hh.Top"],
        vec![("Aa", Vec::new()), ("Gg", gg()), ("Hh", hh())],
        &["Gg"],
    ));
    for step in ["Gg", "Hh"] {
        let part = room.0.join(step).join("carried").join("Aa.Old.oantt");
        assert!(
            part.exists(),
            "PREMISE: a part of it lies in {step}'s output"
        );
    }
    std::fs::remove_dir_all(room.0.join("Aa")).expect("removed");
    accepted(&step(
        &room,
        "Aa",
        &["Aa.New"],
        vec![("Aa", vec![new()])],
        &[],
    ));
    // from nothing, with no directory listed; and over the steps' directories
    for (own, name, below) in [
        ("Pf", "Pf.Top", &[][..]),
        ("Pp", "Pp.Top", &["Aa", "Gg"][..]),
    ] {
        let handed = vec![
            ("Aa", vec![new()]),
            ("Gg", gg()),
            (own, vec![(name, top.to_string())]),
        ];
        let p = step_as(&room, own, &[name], handed, below, false);
        assert!(
            !p.accepted(),
            "{own}: a part stood for a module of a library at hand"
        );
        assert!(brief(&p).contains("Aa.Old"), "{own}: {}", brief(&p));
    }
    let handed = vec![
        ("Aa", vec![new()]),
        ("Gg", Vec::new()),
        ("Hh", hh()),
        (
            "Qq",
            vec![(
                "Qq.Top",
                "from Hh.Top use N, h\n\nabbrev pub k : N\nk = h\n".to_string(),
            )],
        ),
    ];
    let q = step_as(&room, "Qq", &["Qq.Top"], handed, &["Aa", "Hh"], false);
    assert!(
        !q.accepted(),
        "a part's import line led to a part of a library at hand"
    );
    assert!(brief(&q).contains("Aa.Old"), "{}", brief(&q));
}

/// A part can enter the graph late. `Cc.Top` names `base.Late` by a path alone, with no `use` line, so the module is fetched
/// when `Cc.Top`'s turn has come. `base.Late` is `Ll`'s own, and its file lies below; it uses `Aa.Top`, which is not at hand and comes as a part. Before
/// that turn nothing in the graph reaches a part. Whether the check could hold a part is settled before the first module, by the host's word, so
/// the file below is held to its stated hash, and `Cc.Top`'s file says that it was written over parts. A second run takes `Cc.Top` from its file.
/// THE CONTROL: in a step from nothing, with nothing taken from below, the listed directory changes no byte of what the step writes.
#[test]
fn a_part_that_enters_late_is_taken() {
    let room = Room::new("late");
    let aa = || vec![("Aa.Top", format!("{HEAD}pub x : N\nx = z\n"))];
    let late = "from Aa.Top use N, x\n\nabbrev pub T : Type 0\nT = N\n\nabbrev pub y : T\ny = x\n";
    std::fs::create_dir_all(room.0.join("base")).expect("a folder");
    super::tree::write(room.0.join("base/Late.antt"), late).expect("written");
    let ll = "from base.Late use T, y\n\nabbrev pub l : T\nl = y\n";
    let by_a_path = "abbrev pub t : base.Late.T\nt = base.Late.y\n";
    let accepted = |c: &LibraryChecked| assert!(c.accepted(), "{}", brief(c));
    accepted(&step_under(
        &room,
        "Aa",
        vec![("Aa", aa())],
        &[("Aa", &[])],
        &[],
    ));
    let l = step_under_with(
        &room,
        "Ll",
        vec![("Aa", aa()), ("Ll", vec![("Ll.Top", ll.to_string())])],
        &[("Aa", &[]), ("base", &["Aa"]), ("Ll", &["base", "Aa"])],
        &["Aa"],
        [&["base.Late"], &[]],
    );
    accepted(&l);
    for there in [
        "base.Late.oantt",
        "carried/base.Late.rests",
        "carried/Aa.Top.oantt",
    ] {
        assert!(
            room.0.join("Ll").join(there).exists(),
            "PREMISE: Ll's step wrote {there}: {:?}",
            l.carried
        );
    }
    let deps: &[(&'static str, &[&str])] = &[
        ("Aa", &[]),
        ("base", &["Aa"]),
        ("Cc", &["base"]),
        ("Cd", &["base"]),
    ];
    let over = |own: &'static str, text: &str, below: &[&str]| {
        let top: &'static str = if own == "Cc" { "Cc.Top" } else { "Cd.Top" };
        let handed = vec![("Aa", Vec::new()), (own, vec![(top, text.to_string())])];
        step_under_with(&room, own, handed, deps, below, [&[], &["base.Late"]])
    };
    let from_a_file = |c: &LibraryChecked, m: &str| {
        let origin = &c.module(m).expect("reported").origin;
        matches!(origin, ModuleOrigin::Artifact { .. })
    };
    let first = over("Cc", by_a_path, &["Ll"]);
    accepted(&first);
    assert!(from_a_file(&first, "base.Late") && from_a_file(&first, "Aa.Top"));
    let written = std::fs::read(room.0.join("Cc").join("Cc.Top.oantt")).expect("written");
    let header = crate::artifact::Header::parse(&written).expect("parsed");
    assert!(header.over_parts, "its module reaches a part");
    let second = over("Cc", by_a_path, &["Ll"]);
    accepted(&second);
    assert!(from_a_file(&second, "Cc.Top"), "{}", brief(&second));
    // the control
    let plain = "from base.Nat use N, z\n\nabbrev pub k : N\nk = z\n";
    accepted(&over("Cd", plain, &["Ll"]));
    let with = files(&room.0.join("Cd"));
    std::fs::remove_dir_all(room.0.join("Cd")).expect("removed");
    accepted(&over("Cd", plain, &[]));
    // (a step over no directory keeps the built-in modules, if the program has a build id: on Windows the tests have none)
    if crate::tests::has_a_build_id() {
        std::fs::remove_file(room.0.join("Cd/records/built-in")).expect("written");
    }
    assert!(
        with == files(&room.0.join("Cd")),
        "the listed directory moved a byte"
    );
}

/// A module that a text names by a path alone can come as a part. `Bb.Top` names `Aa`'s modules by paths, with no `use` line, and its step
/// carries parts of them. `Cc`'s step is handed nothing of `Aa`. There `Bb.Top`'s file is held to where the paths of its text lead now, which is to the
/// parts: it is taken, as where the text has `use` lines ([`a_step_is_handed_the_step_below_and_nothing_beneath_that`]). To make the module from its text
/// would fail, since nothing can be named through a part. That holds for a path as for a line: a path of `Cd.Top`'s own text into a part rejects its
/// declaration, and no other, where a `use` line for the same item stops the file.
#[test]
fn a_part_is_named_by_a_path_alone() {
    let room = Room::new("by-a-path");
    let bb = || {
        let text = "abbrev pub three : Aa.Nat.N\nthree = Aa.More.two\n";
        vec![("Bb.Top", text.to_string())]
    };
    let a = step(
        &room,
        "Aa",
        &["Aa.Nat", "Aa.More"],
        vec![("Aa", aa(AA_NAT))],
        &[],
    );
    assert!(a.accepted(), "{}", brief(&a));
    let handed = vec![("Aa", aa(AA_NAT)), ("Bb", bb())];
    let b = step(&room, "Bb", &["Bb.Top"], handed, &["Aa"]);
    assert!(b.accepted(), "{}", brief(&b));
    assert_eq!(
        b.carried,
        Some(Ok(vec!["Aa.More".to_string(), "Aa.Nat".to_string()]))
    );
    let over = |own: &'static str, top: &'static str, text: String| {
        let handed = vec![("Aa", Vec::new()), ("Bb", bb()), (own, vec![(top, text)])];
        step(&room, own, &[top], handed, &["Bb"])
    };
    let c = over("Cc", "Cc.Top", CC.to_string());
    assert!(c.accepted(), "{}", brief(&c));
    for m in ["Aa.Nat", "Aa.More", "Bb.Top"] {
        let origin = &c.module(m).expect("reported").origin;
        assert!(
            matches!(origin, ModuleOrigin::Artifact { .. }),
            "{m}: {origin:?}"
        );
    }
    // a path of the step's own text into a part
    let d = over(
        "Cd",
        "Cd.Top",
        format!("{CC}\nabbrev pub bad : Type 0\nbad = Aa.Nat.N\n"),
    );
    let top = d.module("Cd.Top").expect("reported");
    assert!(top.stopped.is_none(), "{}", brief(&d));
    let refused: Vec<&str> = (top.decls.iter())
        .filter(|d| d.status != crate::session::Status::Admitted)
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(refused, ["bad"], "{}", brief(&d));
    assert!(brief(&d).contains("`Aa.Nat.N`"), "{}", brief(&d));
    // a line for the same item
    let e = over("Ce", "Ce.Top", format!("from Aa.Nat use N\n{CC}"));
    let top = e.module("Ce.Top").expect("reported");
    assert!(top.stopped.is_some(), "{}", brief(&e));
}

const LEM_PLAIN: &str = "pub data N : Type 0 where\n  z : N\n  s : N → N\n\npub one : N\none = s z\n\nabbrev pub unread : N\nunread = z\n";
const LEM_USED: &str = "from Prim.Axiom use lem\n\npub data N : Type 0 where\n  z : N\n  s : N → N\n\npub one : N\none = elim (lem (Unit {0}) (λ _ _. λ _. tt)) [ yes x ↦ s z | no x ↦ s z ]\n\nabbrev pub unread : N\nunread = z\n";
const LEM_DD: &str = "from Cc.Top use Path, same\nfrom Bb.Top use three\n\nabbrev pub again : Path _ three three\nagain = same\n";

/// The axioms that the module named `m` of `c` rests on.
fn rested_on(c: &LibraryChecked, m: &str) -> Vec<String> {
    let report = c.module(m).expect("reported");
    report.rests_on.iter().map(|a| a.whole_name()).collect()
}

/// A part's item rests on `lem`, and a body below a part takes it up and drops it. The list follows in the steps above, also at a program's step that carries
/// nothing: in a fresh folder for each state, and in one folder that all the states pass through.
#[test]
fn what_rests_on_lem_is_carried_and_followed() {
    let lem = vec!["Prim.Axiom.lem".to_string()];
    let none: Vec<String> = Vec::new();
    for fresh in [true, false] {
        let mut room = Room::new("lem");
        for (k, nat, want) in [
            (0, LEM_PLAIN, &none),
            (1, LEM_USED, &lem),
            (2, LEM_PLAIN, &none),
            (3, LEM_USED, &lem),
            (4, LEM_USED, &lem),
        ] {
            if fresh {
                room = Room::new(&format!("lem-{k}"));
            }
            let bb = || ("Bb", vec![("Bb.Top", BB.to_string())]);
            let cc = || ("Cc", vec![("Cc.Top", CC.to_string())]);
            let a = step(
                &room,
                "Aa",
                &["Aa.Nat", "Aa.More"],
                vec![("Aa", aa(nat))],
                &[],
            );
            assert_eq!(a.carried, Some(Ok(Vec::new())), "{k} {}", brief(&a));
            let b = step(
                &room,
                "Bb",
                &["Bb.Top"],
                vec![("Aa", aa(nat)), bb()],
                &["Aa"],
            );
            assert!(
                matches!(&b.carried, Some(Ok(list)) if !list.is_empty()),
                "{k} {fresh}: {:?} {}",
                b.carried,
                brief(&b)
            );
            assert_eq!(&rested_on(&b, "Bb.Top"), want, "{k} {fresh}");
            let c = step(
                &room,
                "Cc",
                &["Cc.Top"],
                vec![("Aa", Vec::new()), bb(), cc()],
                &["Bb"],
            );
            assert!(
                matches!(&c.carried, Some(Ok(_))),
                "{k} {fresh}: {}",
                brief(&c)
            );
            for module in ["Cc.Top", "Bb.Top", "Aa.Nat"] {
                assert_eq!(&rested_on(&c, module), want, "{k} {fresh} {module}");
            }
            let dd = ("Dd", vec![("Dd.Top", LEM_DD.to_string())]);
            let handed = vec![("Aa", Vec::new()), bb(), cc(), dd];
            let d = step_as(&room, "Dd", &["Dd.Top"], handed, &["Cc", "Bb"], false);
            assert_eq!(&rested_on(&d, "Dd.Top"), want, "{k} {fresh}: {}", brief(&d));
            let listed: Vec<String> = (d.axioms_rested_on().iter())
                .map(|a| a.whole_name())
                .collect();
            assert_eq!(&listed, want, "{k} {fresh}");
            assert_eq!(d.axioms().len(), 0, "a built-in axiom has no row");
        }
    }
}

#[test]
fn parts_are_taken_from_an_archive_as_from_a_directory() {
    let opened = archive::over_archives(&[
        record::nothing_stands_over_a_mix_or_without_a_sum,
        record::nothing_stands_over_another_file_that_no_sum_covers,
        record::a_lower_module_that_is_not_read_keeps_its_table,
        record::a_lower_module_does_not_stand_over_another_file_of_its_length,
        a_step_is_handed_the_step_below_and_nothing_beneath_that,
        a_dotted_name_goes_down_to_a_module_that_comes_as_a_part,
        two_parts_of_one_module_are_joined,
        a_part_that_cannot_be_used_stops_its_module,
        two_parts_that_differ_in_what_both_hold_are_refused,
        a_lower_steps_file_is_held_to_what_its_items_rest_on,
        a_stated_hash_that_cannot_be_read_refuses_the_file,
        a_kept_directory_serves_no_module_for_which_a_lower_step_states_a_hash,
        a_part_is_named_by_a_path_alone,
        by_need::a_parts_definition_enters_when_it_is_asked_for,
        by_need::a_parts_rows_are_read_when_they_are_looked_at,
        by_need::a_part_is_held_to_its_checksums_as_it_is_read,
        by_need::what_is_carried_does_not_go_by_the_road,
        by_need::a_functions_clauses_enter_with_it,
    ]);
    for file in ["Aa.Nat.oantt", "Bb.Top.rests", "sum"] {
        assert!(opened.contains(&Path::new("carried").join(file)), "{file}");
    }
}

/// The unfolding help opens a module that was left for late, where a body needs it: the check does not start over.
#[test]
fn the_help_opens_what_a_body_needs() {
    let room = Room::new("help-late");
    let mid = "from Aa.Nat use N\n\nunfoldable pub t : N\nt = Aa.Low.x\n";
    let face = "pub from Aa.Nat use N, z, s\nunfoldable pub from Aa.Far use t\n";
    let aa: Vec<_> = [
        ("Aa.Nat", AA_NAT),
        ("Aa.Low", "filled: x : Aa.Nat.N = Aa.Nat.one"),
        ("Aa.Mid", mid),
        ("Aa.Far", "unfoldable pub from Aa.Mid use t\n"),
        ("Aa.Face", face),
    ]
    .map(|(name, text)| (name, text.to_string()))
    .into();
    let run = |own, more: &str| {
        let c = vec![("Cc.Top", format!("from Aa.Face use N, z, s, t\n\n{more}"))];
        let handed = vec![("Aa", aa.clone()), ("Cc", c)];
        step_as(&room, own, &["Cc.Top"], handed, &[], false)
    };
    run("Cc", "");
    let [kept, fresh] = ["Cc", "Fresh"].map(|own| run(own, "p : Id N t (s z)\np = refl\n"));
    let help = |c: &LibraryChecked| {
        let p = &c.module("Cc.Top").expect("reported").decls[0];
        format!("{:?}", p.unfolding_help.as_ref().expect("help").outcome)
    };
    assert!(kept.first_attempt.is_none());
    assert_eq!([help(&kept), help(&fresh)], ["Admitted"; 2]);
}

/// A lower step's module comes with no file and another text, which meets the step limit. That step's file above it cannot be used, which is no error of a text, over a kept directory either.
#[test]
fn a_lower_module_that_is_made_again_keeps_no_refusal_at_the_step_limit() {
    let low = |doubled: usize| {
        let many = format!("{}s z{}", "dbl (".repeat(doubled), ")".repeat(doubled));
        format!(
            "pub data N : Type 0 where\n  z : N\n  s : N → N\n\nabbrev dbl : N → N\ndbl z = z\ndbl (s n) = s (s (dbl n))\n\n\
             abbrev spin : N → N\nspin z = z\nspin (s n) = spin n\n\nabbrev pub T : Type 0\nT = Id N (spin ({many})) z\n\npub dear : T\ndear = refl\n"
        )
    };
    let top = "from Aa.Base use B, b\nfrom Bb.Low use T, dear\n\npub w : T\nw = dear\n\npub c : B\nc = b\n";
    let bb = |doubled| vec![("Bb.Low", low(doubled)), ("Bb.Top", top.to_string())];
    let aa = vec![(
        "Aa.Base",
        "pub data B : Type 0 where\n  b : B\n".to_string(),
    )];
    let room = Room::new("lower-step-limit");
    STEPS_NOW.set(Some(4096));
    step(&room, "Aa", &["Aa.Base"], vec![("Aa", aa.clone())], &[]);
    let handed = vec![("Aa", aa), ("Bb", bb(1))];
    let made = step(&room, "Bb", &["Bb.Top"], handed, &["Aa"]);
    assert!(made.accepted(), "{}", brief(&made));
    std::fs::remove_file(room.0.join("Bb/Bb.Low.oantt")).expect("it was written");
    for _ in 0..3 {
        let handed = vec![("Aa", Vec::new()), ("Bb", bb(12))];
        let c = step_as(&room, "Cc", &["Bb.Low", "Bb.Top"], handed, &["Bb"], false);
        let class = c.module("Bb.Top").expect("reported").verdict();
        assert_eq!(class, crate::session::Verdict::StepLimit, "{}", brief(&c));
    }
}

/// A step files no refusal at the step limit, so the step above checks the module again, and cannot tell either.
#[test]
fn a_refusal_at_the_step_limit_is_no_error_in_the_step_above() {
    let many = format!("{}s z{}", "dbl (".repeat(12), ")".repeat(12));
    let a = format!(
        "pub data N : Type 0 where\n  z : N\n  s : N → N\n\nabbrev dbl : N → N\ndbl z = z\ndbl (s n) = s (s (dbl n))\n\n\
         abbrev spin : N → N\nspin z = z\nspin (s n) = spin n\n\nabbrev pub T : Type 0\nT = Id N (spin ({many})) z\n\npub dear : T\ndear = refl\n"
    );
    let a = vec![("Aa.Nat", a)];
    let b = "from Aa.Nat use T, dear\n\npub w : T\nw = dear\n".to_string();
    let room = Room::new("step-limit");
    STEPS_NOW.set(Some(2048));
    step(&room, "Aa", &["Aa.Nat"], vec![("Aa", a.clone())], &[]);
    let handed = vec![("Aa", a), ("Bb", vec![("Bb.Top", b)])];
    let above = step(&room, "Bb", &["Bb.Top"], handed, &["Aa"]);
    let classes = crate::session::verdicts_among(&above.modules);
    assert_eq!(classes, [crate::session::Verdict::StepLimit; 2]);
}

/// `beta` is written before `alpha`.
#[test]
fn a_refusal_to_write_a_part_comes_before_a_later_panic() {
    use antt_text::binary::{NodeLists, NotEncodable, Source, encode_with};
    fn picky(
        lists: &NodeLists,
        g: Source<'_>,
        items: &[antt_terms::globals::ItemRef],
        data_sig: &dyn Fn(antt_terms::syntax::DataId) -> Option<antt_terms::data::DataSig>,
    ) -> Result<Vec<u8>, NotEncodable> {
        let bytes = encode_with(lists, g, items, data_sig)?;
        let has = |word: &[u8]| bytes.windows(word.len()).any(|it| it == word);
        match (has(b"both"), has(b"alpha"), has(b"beta")) {
            (false, true, _) => std::panic::resume_unwind(Box::new(())),
            (false, _, true) => Err(NotEncodable::Term("planted".into())),
            _ => Ok(bytes),
        }
    }
    let two = "pub data N : Type 0 where\n  z : N\n\nabbrev pub alpha : N\nalpha = z\n\nabbrev pub beta : N\nbeta = z\n\npub data P : Type 0 where\n  p : N → N → P\n\nabbrev pub both : P\nboth = p alpha beta\n";
    let user = "from Aa.Two use P, both\n\nabbrev pub user : P\nuser = both\n";
    let (room, a) = (Room::new("picky"), vec![("Aa.Two", two.to_string())]);
    step(&room, "Aa", &["Aa.Two"], vec![("Aa", a.clone())], &[]);
    let handed = vec![("Aa", a), ("Bb", vec![("Bb.Use", user.to_string())])];
    ENCODER.set(crate::artifact::ItemEncoder(picky));
    let carried = step(&room, "Bb", &["Bb.Use"], handed, &["Aa"]).carried;
    ENCODER.take();
    let words = "no part of module Aa.Two can be written: Aa.Two.beta cannot be written in the items' binary form: planted";
    assert_eq!(carried, Some(Err(words.to_string())));
}
