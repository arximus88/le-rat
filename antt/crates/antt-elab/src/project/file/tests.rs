// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A folder of this test's own, which holds a project file at each of `files`' folders. It goes when dropped.
struct Laid(PathBuf);

impl Laid {
    fn new(test: &str, files: &[(&str, &str)]) -> Laid {
        let dir = std::env::temp_dir().join(format!("antt-one-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (folder, text) in files {
            std::fs::create_dir_all(dir.join(folder).join("src")).unwrap();
            std::fs::write(dir.join(folder).join(PROJECT_FILE), text).unwrap();
        }
        Laid(dir)
    }

    fn read(&self, folder: &str) -> Result<Project, String> {
        Project::read(&self.0.join(folder).join(PROJECT_FILE))
    }
}

impl Drop for Laid {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const BASE: &str = r#"{"name": "base"}"#;

#[test]
fn a_file_is_read_with_all_that_it_mounts() {
    let laid = Laid::new(
        "all",
        &[
            (
                "app",
                r#"{"name": "app", "mounts": {"util": "../util", "base": "../base"},
                    "axioms": ["base.M.f"], "native-extensions": ["nat"]}"#,
            ),
            (
                "util",
                r#"{"name": "util", "src": ".", "mounts": {"base": "../base"}, "axioms": ["util.M.g"]}"#,
            ),
            ("base", BASE),
        ],
    );
    let at = |path: &str| laid.0.join("app").join(path);
    let expected = Project {
        file: at(PROJECT_FILE),
        libraries: vec![
            Library::of_files("app", at("src"), vec![1, 2]),
            Library::of_files("util", at("../util"), vec![2]),
            Library::of_files("base", at("../base/src"), vec![]),
        ],
        native_extensions: vec!["nat".into()],
        axioms: vec!["base.M.f".into()],
        mounts: Vec::new(),
        unread: Vec::new(),
    };
    assert_eq!(laid.read("app"), Ok(expected));
    // a module goes by its own library's file
    let util = Project::locate(&laid.0.join("util/X.antt"))
        .unwrap()
        .unwrap();
    assert_eq!(util.axioms, ["util.M.g"]);
}

#[test]
fn a_path_that_is_not_the_projects_name_is_a_mount() {
    let laid = Laid::new(
        "paths",
        &[
            (
                "c",
                r#"{"name": "c-proofs", "mounts": {"R.c.proofs": ".", "R.c.specs": "../s", "base": "../base", "b": "../base"}}"#,
            ),
            (
                "s",
                r#"{"name": "c-specs", "mounts": {"R.c.specs": ".", "c-specs": "../base"}}"#,
            ),
            ("base", BASE),
        ],
    );
    let read = laid.read("c").unwrap();
    let deps: Vec<&[usize]> = read.libraries.iter().map(|l| &l.deps[..]).collect();
    assert_eq!(deps, [&[1, 2][..], &[2], &[]]);
    let mounts: Vec<_> = (read.mounts.iter().map(|it| (it.by, it.library, &*it.at))).collect();
    let expected = [
        (0, 0, "R.c.proofs"),
        (0, 1, "R.c.specs"),
        (0, 2, "base"),
        (0, 2, "b"),
        (1, 1, "R.c.specs"),
        (1, 2, "c-specs"),
    ];
    assert_eq!(mounts, expected);
}

#[test]
fn a_mod_line_is_answered_by_a_mount() {
    let app = r#"{"name": "app", "mounts": {"app.Net.Y": "../base"}}"#;
    let laid = Laid::new("child", &[("app", app), ("base", BASE)]);
    for (file, text) in [
        ("app/src/Lib.antt", "mod Net\n"),
        ("app/src/Net.antt", "mod Y\n\nabbrev t : Type 1\nt = Y.t\n"),
        ("base/src/Lib.antt", "abbrev pub t : Type 1\nt = Type 0\n"),
    ] {
        std::fs::write(laid.0.join(file), text).unwrap();
    }
    let project = laid.read("app").unwrap();
    antt_terms::with_large_stack(move |stack| {
        let opts = crate::session::CheckOptions::on(stack);
        let checked = crate::session::check_library(&project, 0, opts);
        assert!(checked.expect("listed").accepted());
    });
}

#[test]
fn a_child_further_down_may_be_called_prim() {
    let app = r#"{"name": "app", "mounts": {"app.Net.Prim": "../base"}}"#;
    let laid = Laid::new("deeper", &[("app", app), ("base", BASE)]);
    assert!(laid.read("app").is_ok());
}

#[test]
fn a_project_that_is_reached_by_two_ways_is_one_project() {
    let laid = Laid::new(
        "twice",
        &[
            (
                "app",
                r#"{"name": "app", "mounts": {"l": "../l", "r": "../r"}}"#,
            ),
            ("l", r#"{"name": "l", "mounts": {"base": "../base"}}"#),
            ("r", r#"{"name": "r", "mounts": {"base": "../link"}}"#),
            ("base", BASE),
        ],
    );
    if !crate::tests::try_link(laid.0.join("base"), laid.0.join("link")) {
        return;
    }
    let read = laid.read("app").unwrap();
    assert_eq!(read.libraries.len(), 4);
    assert_eq!(read.libraries[1].deps, read.libraries[2].deps);
}

/// As in a build's sandbox, where each file is a link that leads out and the folders are the sandbox's own.
#[test]
fn mounts_are_followed_from_where_a_linked_file_stands() {
    let app = r#"{"name": "app", "mounts": {"base": "../base"}}"#;
    let laid = Laid::new("sandbox", &[("out/app", app), ("out/base", BASE)]);
    for folder in ["app", "base"] {
        let [real, link] = ["out", "in"].map(|side| laid.0.join(side).join(folder));
        std::fs::create_dir_all(link.join("src")).unwrap();
        if !crate::tests::try_link(real.join(PROJECT_FILE), link.join(PROJECT_FILE)) {
            return;
        }
    }
    let read = laid.read("in/app").unwrap();
    let src = read.libraries[1].src().map(resolved);
    assert_eq!(src, Some(resolved(&laid.0.join("in/base/src"))));
}

/// Links lead to a folder whose real path is too long for the system to give. As it is written, the path leads to another project.
#[cfg_attr(
    windows,
    ignore = "a path of 5,000 characters has a real path there, for the limit is 32,767"
)]
#[test]
fn a_folder_with_no_real_path_is_refused() {
    let symlink = |to: &dyn AsRef<std::path::Path>, at: &dyn AsRef<std::path::Path>| {
        assert!(crate::tests::try_link(to, at), "a link");
    };
    let files = [("app", BASE), ("q", r#"{"name": "q"}"#)];
    let laid = Laid::new("long", &files);
    let (long, mut at) = ("d".repeat(250), laid.0.join("app/l"));
    symlink(&".", &at);
    for _ in 0..20 {
        std::fs::create_dir(at.join(&long)).unwrap();
        symlink(&long, &at.join("n"));
        at.push("n");
    }
    for key in ["src", "mounts"] {
        let far = format!(r#""l{}/../../q""#, "/n".repeat(20));
        std::fs::create_dir_all(at.join("../../q")).unwrap();
        let far = if key == "src" {
            far
        } else {
            format!(r#"{{"q": {far}}}"#)
        };
        let text = format!(r#"{{"name": "app", "{key}": {far}}}"#);
        let why = Project::parse(&laid.0.join("app").join(PROJECT_FILE), &text).unwrap_err();
        assert!(why.contains("too long"), "{why}");
    }
    // (nor may the way to a folder be padded till looks below it fail)
    let padded = format!(
        r#"{{"name": "app", "src": "{}src"}}"#,
        "src/../".repeat(300)
    );
    assert!(Project::parse(&laid.0.join("app").join(PROJECT_FILE), &padded).is_err());
    // (a mount that is not there is not found by how it reads)
    let text = r#"{"name": "app", "mounts": {"q": "../q", "r": "none/../../q"}}"#;
    assert!(Project::parse(&laid.0.join("app").join(PROJECT_FILE), text).is_err());
    // (and a file there is of no project)
    let file = at.join("X.antt");
    std::fs::write(&file, "").unwrap();
    assert!(Project::locate(&file).is_err());
    // (a host that names such a root itself has its modules checked)
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(at.join("r")).unwrap();
    std::fs::write(at.join("r/Lib.antt"), "x : ⊥\nx = tt\n").unwrap();
    let mut by_hand = laid.read("app").unwrap();
    by_hand.libraries[0] = Library::of_files("base", at.join("r"), Vec::new());
    antt_terms::with_large_stack(move |stack| {
        let opts = crate::session::CheckOptions::on(stack);
        let checked = crate::session::check_project(&by_hand, &[0], opts);
        assert!(checked.is_ok_and(|it| !it.session.accepted()));
    });
    let itself = r#"{"name": "a", "mounts": {"b.a": "."}}"#;
    assert!(Project::parse(&laid.0.join("none").join(PROJECT_FILE), itself).is_ok());
}

#[test]
fn the_hint_for_a_project_that_is_not_mounted_names_the_importers_file() {
    let laid = Laid::new(
        "hint",
        &[
            (
                "",
                r#"{"name": "all", "mounts": {"a": "a", "base": "base"}}"#,
            ),
            ("a", r#"{"name": "a"}"#),
            ("base", BASE),
        ],
    );
    let wanted = crate::project::ModuleRef {
        library: 1,
        name: "base.M".into(),
    };
    let hint = laid.read("").unwrap().undeclared_hint(&wanted).unwrap();
    let file = resolved(&laid.0.join("a")).join(PROJECT_FILE);
    let words = format!(
        "add \"base\", with its folder, to \"mounts\" in {}",
        file.display()
    );
    assert!(hint.contains(&words), "{hint}");
}

#[test]
fn unread_keys_are_collected_from_every_file() {
    let laid = Laid::new(
        "unread",
        &[
            (
                "a",
                r#"{"name": "a", "x": [{"k": 1}, {"k": 2}], "mounts": {"b": "../b"}}"#,
            ),
            ("b", r#"{"name": "b", "mount": {"a": "../a"}}"#),
        ],
    );
    let unread = [(None, "x".into()), (Some("b".into()), "mount".into())];
    assert_eq!(laid.read("a").unwrap().unread, unread);
}

#[test]
fn the_first_edition_may_be_named() {
    let named = r#"{"name": "a", "edition": "1", "mounts": {"b": "../b"}}"#;
    let laid = Laid::new(
        "edition",
        &[("a", named), ("b", r#"{"name": "b", "edition": "1"}"#)],
    );
    assert_eq!(laid.read("a").unwrap().unread_note(), None);
}

#[test]
fn what_is_refused() {
    let others = [
        ("base", BASE),
        ("twin", BASE),
        ("all", r#"{"libraries": [{"name": "a", "src": "src"}]}"#),
        ("back", r#"{"name": "back", "mounts": {"a": "../a"}}"#),
        ("a/src/in", r#"{"name": "in", "src": "."}"#),
        ("later", r#"{"name": "later", "edition": "2"}"#),
        (
            "over",
            r#"{"name": "over", "mounts": {"later": "../later"}}"#,
        ),
    ];
    let mounts = |these: &str| format!(r#"{{"name": "a", "mounts": {these}}}"#);
    for (text, words) in [
        (
            mounts(r#"{"back": "../back"}"#),
            "form a cycle: a → back → a",
        ),
        (
            mounts(r#"{"base": "../base", "b": "../twin"}"#),
            "names its library \"base\" too",
        ),
        (
            mounts(r#"{"x": "../none"}"#),
            "cannot read its antt-project.json",
        ),
        (mounts(r#"{"all": "../all"}"#), "expected one library"),
        (
            mounts(r#"{"base": "../base", "base": "../twin"}"#),
            "the key \"base\" stands twice",
        ),
        (
            mounts(r#"{"a": "../base"}"#),
            "stands there under its own name",
        ),
        (mounts(r#"{"x..y": "../base"}"#), "has an empty segment"),
        (mounts(r#"{"Prim.x": "../base"}"#), "built-in modules"),
        (mounts(r#"{"a.Prim": "../base"}"#), "built-in modules"),
        (
            mounts(r#"{"R.a": ".", "R.a.Prim.x": "../base"}"#),
            "built-in modules",
        ),
        (
            mounts(r#"{"in": "src/in"}"#),
            "the same or nested source roots",
        ),
        (
            mounts(r#"{"over": "../over"}"#),
            "later/antt-project.json: this library is written in edition \"2\"",
        ),
        (r#"{"edition": "2"}"#.into(), "reads only edition \"1\""),
        (r#"{"name": "a", "edition": 1}"#.into(), "a string, as in"),
        (mounts(r#"{"base": 1}"#), "a folder's path"),
        (mounts(r#"["../base"]"#), "an object such as"),
        (r#"{"name": "a", "name": "b"}"#.into(), "stands twice"),
        (r#"{"name": "a.b"}"#.into(), "no name for a library"),
        (r#"{"name": "Prim"}"#.into(), "no name for a library"),
        (r#"{"name": 1}"#.into(), "expected one library"),
        ("{}".into(), "expected one library"),
        (
            r#"{"name": "a", "axioms": 1}"#.into(),
            "whole names of axioms",
        ),
        (
            r#"{"name": "a", "src": "../base/src"}"#.into(),
            "would be checked under that one",
        ),
    ] {
        let files: Vec<_> = others.into_iter().chain([("a", &*text)]).collect();
        let said = Laid::new("refused", &files).read("a").unwrap_err();
        let said = crate::tests::slashed(&said);
        assert!(said.contains(words), "{text}: {said}");
    }
}
