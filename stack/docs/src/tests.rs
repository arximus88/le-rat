// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

use std::fs;
use std::path::PathBuf;

use crate::page;
use crate::run;
use crate::source::{self, Item};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("docs-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn names(items: &[Item]) -> Vec<String> {
    items.iter().map(|i| format!("{} {}", i.kind, i.name)).collect()
}

const SAMPLE: &str = r#"//! The crate.
//!
//! Second paragraph.

use std::fmt;

/// Adds.
///
/// Two lines.
#[inline]

pub fn add(a: u8, b: u8) -> u8 {
    /// Not an item: inside a function.
    pub fn inner() {}
    a + b
}

/// A long one.
pub fn long<T>(
    first: [u8; 2],
    second: T,
) -> T
where
    T: Copy,
{
    second
}

//// A plain comment, not a doc.
pub(crate) fn hidden() {}
fn private() {}

/// The limit.
//// Not part of it.
pub const LIMIT: [u8; 2] = [1, 2];

/// A point.
pub struct Point {
    pub x: u8,
}

impl Point {
    /// Makes one.
    pub fn new() -> Self { Point { x: 0 } }
    fn helper() {}
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { Ok(()) }
}

pub mod child;
mod secret;
"#;

#[test]
fn public_items_are_listed_with_their_docs_and_declarations() {
    let module = source::parse(SAMPLE);
    assert_eq!(module.doc, "The crate.\n\nSecond paragraph.");
    assert_eq!(module.mods, ["child"]);
    assert_eq!(names(&module.items), ["fn add", "fn long", "const LIMIT", "struct Point", "fn Point::new", "mod child"]);
    let add = &module.items[0];
    assert_eq!(add.doc, "Adds.\n\nTwo lines.");
    assert_eq!(add.signature, "pub fn add(a: u8, b: u8) -> u8");
    assert_eq!(module.items[1].signature, "pub fn long<T>(\n    first: [u8; 2],\n    second: T,\n) -> T\nwhere\n    T: Copy,");
    assert_eq!(module.items[2].doc, "The limit.");
    assert_eq!(module.items[2].signature, "pub const LIMIT: [u8; 2]");
    assert_eq!(module.items[3].signature, "pub struct Point");
    assert_eq!(module.items[4].doc, "Makes one.");
    assert_eq!(module.items[4].signature, "pub fn new() -> Self");
    assert_eq!(module.items[5].doc, "");
}

#[test]
fn braces_in_comments_strings_and_chars_are_not_code() {
    let text = r##"pub fn tricky() {
    let a = "}{ \" }";
    let b = '}';
    let c = '\'';
    let d = r#"} " }"#;
    let e = br"}\";
    /* } /* } */ } */
    // }
    let f: &'static str = "x";
    pub fn nested() {}
}

pub fn after() {}

pub fn multi() {
    let s = "line one }
line two }";
    pub fn still_inside() {}
}

pub fn last() {}
"##;
    let module = source::parse(text);
    assert_eq!(names(&module.items), ["fn tricky", "fn after", "fn multi", "fn last"]);
}

#[test]
fn every_word_from_the_source_is_escaped() {
    let doc = "Uses `Vec<u8>` & <b>bold</b>.\n\n- one `a`\n  more\n- two\n\n```\nlet x = \"<script>\";\n```\nA ` lone tick.";
    let html = page::doc_html(doc);
    assert_eq!(
        html,
        "<p>Uses <code>Vec&lt;u8&gt;</code> &amp; &lt;b&gt;bold&lt;/b&gt;.</p>\n<ul>\n<li>one <code>a</code> more</li>\n<li>two</li>\n</ul>\n\
<pre><code>let x = &quot;&lt;script&gt;&quot;;</code></pre>\n<p>A ` lone tick.</p>\n"
    );
    let module = source::parse("/// <img onerror=x>\npub fn f<T: Into<u8>>(x: T) {}\n");
    let text = page::render("k", &[], &module);
    assert!(text.contains("&lt;img onerror=x&gt;") && text.contains("pub fn f&lt;T: Into&lt;u8&gt;&gt;(x: T)"), "{text}");
    assert!(!text.contains("<img") && !text.contains("<T"), "{text}");
}

#[test]
fn each_public_module_gets_a_page_linked_from_its_parent() {
    let dir = folder("crate").join("my-crate");
    fs::create_dir_all(dir.join("src/a")).unwrap();
    fs::write(dir.join("src/lib.rs"), "//! Root.\npub mod a;\nmod hidden;\npub mod inline {\n    pub fn g() {}\n}\n").unwrap();
    fs::write(dir.join("src/a.rs"), "//! A.\npub mod b;\n/// F.\npub fn f() {}\n").unwrap();
    fs::write(dir.join("src/a/b.rs"), "//! B.\n").unwrap();
    let out = dir.join("doc");
    let pages = run::generate(&dir, &out).unwrap();
    assert_eq!(pages, ["index.html", "my_crate.a.html", "my_crate.a.b.html"]);
    let mut written: Vec<String> = fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    written.sort();
    assert_eq!(written, ["index.html", "my_crate.a.b.html", "my_crate.a.html"]);
    let index = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("<a href=\"my_crate.a.html\">a</a>") && !index.contains("hidden"), "{index}");
    let a = fs::read_to_string(out.join("my_crate.a.html")).unwrap();
    assert!(a.contains("<a href=\"my_crate.a.b.html\">b</a>") && a.contains("<section id=\"fn.f\">") && a.contains("<p>F.</p>"), "{a}");
    assert!(fs::read_to_string(out.join("my_crate.a.b.html")).unwrap().contains("<p>B.</p>"));
}

#[test]
fn a_missing_module_file_stops_the_run_before_any_page() {
    let dir = folder("broken").join("k");
    fs::create_dir_all(dir.join("src/both")).unwrap();
    fs::write(dir.join("src/lib.rs"), "pub mod gone;\n").unwrap();
    let out = dir.join("doc");
    let error = run::generate(&dir, &out).unwrap_err();
    assert!(error.contains("module gone"), "{error}");
    assert!(!out.exists());
    fs::write(dir.join("src/lib.rs"), "pub mod both;\n").unwrap();
    fs::write(dir.join("src/both.rs"), "").unwrap();
    fs::write(dir.join("src/both/mod.rs"), "").unwrap();
    assert!(run::generate(&dir, &out).unwrap_err().contains("both"));
    assert!(!out.exists());
    fs::remove_file(dir.join("src/both.rs")).unwrap();
    assert!(run::generate(&dir, &dir.join("src/doc")).unwrap_err().contains("inside the crate's src"));
    assert!(!dir.join("src/doc").exists());
    assert_eq!(run::generate(&dir, &out).unwrap(), ["index.html", "k.both.html"]);
}
