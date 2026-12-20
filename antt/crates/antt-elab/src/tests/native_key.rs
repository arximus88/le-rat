// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! The project file's `"native-extensions"`: how it is read, how it joins what the host enabled
//! ([`natives_of`]), and that a session over a project asks for itself.

use crate::project::Project;
use crate::session::{CheckOptions, natives_of};
use antt_terms::native::{ExtensionRef, NativeExtension, NativeRegistry, NativeSet};

/// An extension that binds nothing.
#[derive(Debug)]
struct Ext(&'static str, &'static [&'static str]);

impl NativeExtension for Ext {
    fn name(&self) -> &'static str {
        self.0
    }
    fn requires(&self) -> &'static [&'static str] {
        self.1
    }
    fn summary(&self) -> &'static str {
        "binds nothing"
    }
}

static ONE: Ext = Ext("one", &[]);
static TWO: Ext = Ext("two", &["one"]);
static ALL: [ExtensionRef; 2] = [&ONE, &TWO];

fn registry() -> NativeRegistry {
    NativeRegistry::new(&ALL)
}

/// A project file with one library and, at its top, `more`.
fn project(more: &str) -> Result<Project, String> {
    let text = format!(r#"{{"name":"p"{more}}}"#);
    Project::parse(std::path::Path::new("/somewhere/antt-project.json"), &text)
}

fn naming(names: &str) -> Project {
    project(&format!(r#","native-extensions":{names}"#)).expect("a project file")
}

#[test]
fn the_key_is_read_as_written() {
    assert!(project("").expect("no key").native_extensions.is_empty());
    assert!(naming("[]").native_extensions.is_empty());
    let read = naming(r#"["two","one"]"#);
    assert_eq!(read.native_extensions, ["two", "one"]);
    // (it is a key that antt reads, and the note on one that it does not read lists it)
    assert_eq!(read.unread_note(), None);
    let note = project(r#","native-extension":["one"]"#).expect("a mistyped key");
    let note = note.unread_note().expect("a note");
    assert!(
        note.contains(r#"the key "native-extension" (mistyped?)"#)
            && note.contains(
                r#"It reads only "name", "src", "mounts", "native-extensions", "axioms""#
            ),
        "{note}"
    );
    for bad in [r#""one""#, "[1]", r#"{"one":true}"#, "null"] {
        let why = project(&format!(r#","native-extensions":{bad}"#)).expect_err(bad);
        assert!(
            why.contains(r#"/somewhere/antt-project.json: expected "native-extensions": [ extension names … ]"#),
            "{why}"
        );
    }
}

#[test]
fn the_files_extensions_join_the_hosts() {
    let none = NativeSet::none_of(registry());
    let one = registry().select("one").expect("one");
    let names = |host, project: Option<&Project>| natives_of(host, project).map(|set| set.names());
    // no project, no key, an empty list: the host's own
    assert_eq!(names(one, None), Ok(vec!["one"]));
    assert_eq!(names(one, Some(&project("").unwrap())), Ok(vec!["one"]));
    assert_eq!(names(none, Some(&naming("[]"))), Ok(vec![]));
    // the file alone; both, with a name in both
    assert_eq!(names(none, Some(&naming(r#"["one"]"#))), Ok(vec!["one"]));
    let both = naming(r#"["two","one"]"#);
    assert_eq!(names(one, Some(&both)), Ok(vec!["one", "two"]));
    // (asked again of its own answer, it answers the same: a host and the session may both ask)
    let joined = natives_of(one, Some(&both)).expect("joined");
    assert_eq!(natives_of(joined, Some(&both)), Ok(joined));
}

#[test]
fn a_list_that_cannot_be_had_is_refused_in_words() {
    let none = NativeSet::none_of(registry());
    let refused = |host, names: &str| natives_of(host, Some(&naming(names))).expect_err(names);
    let at = r#"/somewhere/antt-project.json: "native-extensions" "#;
    assert_eq!(
        refused(none, r#"["three"]"#),
        format!(
            r#"{at}names "three", and there is no native extension of that name; the available ones are one, two"#
        )
    );
    // (one string is one name)
    assert!(refused(none, r#"["one,two"]"#).contains(r#"names "one,two", and there is no native"#));
    assert!(refused(none, r#"[""]"#).contains(r#"names "", and there is no native"#));
    assert_eq!(
        refused(none, r#"["one","one"]"#),
        format!(r#"{at}names "one" twice"#)
    );
    // the list is held by itself: what the host enabled does not complete it
    let one = registry().select("one").expect("one");
    for host in [none, one] {
        assert_eq!(
            refused(host, r#"["two"]"#),
            format!(r#"{at}names "two", which requires "one"; name it too"#)
        );
    }
    // a host with no extension built in does not pass the key over
    assert_eq!(
        refused(NativeSet::default(), r#"["one"]"#),
        format!(
            r#"{at}names "one", and this program has no native extension built in, so it cannot check this project"#
        )
    );
}

/// Two projects on disk. `app`'s file lists `base`, whose sources `base`'s own file governs.
pub(super) fn on_disk(tag: &str, app_key: &str, base_key: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("antt-native-key-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (file, text) in [
        (
            "app/antt-project.json",
            format!(r#"{{"name":"app","mounts":{{"base":"../base"}}{app_key}}}"#),
        ),
        (
            "base/antt-project.json",
            format!(r#"{{"name":"base"{base_key}}}"#),
        ),
        (
            "base/src/Lib.antt",
            "abbrev pub b : Type 1\nb = Type 0\n".to_string(),
        ),
        (
            "app/src/Lib.antt",
            "from base use b\n\nabbrev pub a : Type 1\na = b\n".to_string(),
        ),
    ] {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
        std::fs::write(path, text).expect("written");
    }
    dir
}

pub(super) const KEY: &str = r#","native-extensions":["one"]"#;

/// Every way of opening a session over a project enables what its file names, with no word from the host but its
/// registry; and a host that has no registry is refused by each.
#[test]
fn a_session_over_a_project_asks_for_itself() {
    let dir = on_disk("asks", KEY, "");
    let file = dir.join("app").join("antt-project.json");
    antt_terms::with_large_stack(move |stack| {
        let project = Project::read(&file).expect("read");
        let with = |natives| CheckOptions {
            natives,
            ..CheckOptions::on(stack)
        };
        let (has, has_not) = (
            with(NativeSet::none_of(registry())),
            with(NativeSet::default()),
        );
        let order = project.check_order();
        let why = "has no native extension built in";
        // a whole project; a library
        let all = crate::session::check_project(&project, &order, has.clone()).expect("opens");
        assert_eq!(all.session.globals.natives().names(), ["one"]);
        assert!(all.session.modules.iter().all(|m| m.stopped.is_none()));
        let all = crate::session::check_project(&project, &order, has_not.clone()).expect("opens");
        assert!(!all.session.modules.is_empty());
        for m in &all.session.modules {
            let stopped = m.stopped.as_ref().expect("stopped");
            assert!(
                stopped.message.finding().contains(why),
                "{}",
                stopped.message.finding()
            );
        }
        let library = crate::session::check_library(&project, 0, has.clone()).expect("opens");
        assert_eq!(library.globals.natives().names(), ["one"]);
        // a file
        let path = project.libraries[0]
            .src()
            .expect("a library of files")
            .join("Lib.antt");
        let src = std::fs::read_to_string(&path).expect("read");
        let checked = crate::session::check_path(&path, &src, has.clone());
        assert_eq!(checked.globals.natives().names(), ["one"]);
        assert!(checked.stopped.is_none());
        let checked = crate::session::check_path(&path, &src, has_not.clone());
        let stopped = checked.stopped.expect("stopped");
        assert!(
            stopped.message.finding().contains(why),
            "{}",
            stopped.message.finding()
        );
        assert_eq!(
            super::matter_session::matter_of(&stopped),
            r#"{"code":"native-extensions-of-the-project-refused","why":{"not_yet_data":"what-is-wrong-with-the-native-extensions-named"}}"#
        );
        // (the words are `natives_of`'s, and nothing more)
        assert_eq!(
            Err(stopped.message.finding()),
            natives_of(NativeSet::default(), Some(&project)).map(|_| ())
        );
        // a host's own module
        let mut resolve = crate::session::ProjectModules::new(project.clone(), 0);
        let opened = crate::session::entry::Entry::open("app.Made", &[], &mut resolve, has);
        let key = opened.map(|e| String::from_utf8_lossy(e.key_prefix()).into_owned());
        assert!(key.is_ok_and(|key| key.contains(r#"natives={"one"}"#)));
        let mut resolve = crate::session::ProjectModules::new(project.clone(), 0);
        let refused = crate::session::entry::Entry::open("app.Made", &[], &mut resolve, has_not);
        assert!(refused.is_err_and(|e| e.to_string().contains(why)));
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// The key is the checked project's own. What the file that governs a dependency's sources names is not asked.
#[test]
fn a_dependencys_key_is_not_inherited() {
    let dir = on_disk("inherit", "", KEY);
    let app = Project::read(&dir.join("app").join("antt-project.json")).expect("read");
    let base = Project::read(&dir.join("base/antt-project.json")).expect("read");
    let none = NativeSet::none_of(registry());
    assert_eq!(
        natives_of(none, Some(&base)).map(|s| s.names()),
        Ok(vec!["one"])
    );
    assert_eq!(natives_of(none, Some(&app)).map(|s| s.names()), Ok(vec![]));
    let _ = std::fs::remove_dir_all(&dir);
}
