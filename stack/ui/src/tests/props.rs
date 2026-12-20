//! `props!` and `..attrs`: required props are `new`'s parameters, optional
//! and default props have setters, a generic component takes two types,
//! and a caller's attributes reach the root without overriding it.

use crate::element::{BuildError, Element};
use crate::markup;
use crate::markup::IntoChildren;
use crate::props::Attrs;
use crate::render::render_to_string;

crate::props! {
    /// A titled box around any child.
    pub struct CardProps<T: IntoChildren + Clone> {
        pub title: String,
        pub body: T,
        pub subtitle?: String,
        pub level: u8 = 2,
        pub attrs: Attrs = Attrs::new(),
    }
}

fn card<T: IntoChildren + Clone>(props: &CardProps<T>) -> Result<Element, BuildError> {
    markup!(section { class: "card", id: "card", ..props.attrs,
        if props.level == 1 { h1 { { props.title.as_str() } } } else { h2 { { props.title.as_str() } } }
        if let Some(subtitle) = &props.subtitle { p { class: "sub", { subtitle.as_str() } } }
        div { { props.body.clone() } }
    })
}

#[test]
fn props_take_what_the_caller_leaves_out_from_their_declaration() {
    // Only the required props: the optional one is absent, the default is 2.
    let plain = CardProps::new("Fruit".into(), "pear");
    assert_eq!((plain.subtitle.as_deref(), plain.level, plain.attrs.is_empty()), (None, 2, true));
    assert_eq!(
        render_to_string(&card(&plain).unwrap()),
        r#"<section class="card" id="card"><h2>Fruit</h2><div>pear</div></section>"#
    );
    // Every setter, and the same component over a second child type.
    let full = CardProps::new(String::from("Count"), 7u32).subtitle("so far").level(1u8);
    assert_eq!(
        render_to_string(&card(&full).unwrap()),
        r#"<section class="card" id="card"><h1>Count</h1><p class="sub">so far</p><div>7</div></section>"#
    );
}

#[test]
fn spread_attributes_reach_the_root_but_never_replace_its_own() {
    let attrs = Attrs::new()
        .with("class", "wide")
        .with("id", "mine")
        .with("data-test", "c1")
        .with("title", None::<&str>)
        .with("aria-label", "Fruit card");
    assert_eq!(attrs.get("title"), None, "an absent attribute was kept");
    let props = CardProps::new("Fruit".into(), "pear").subtitle("ripe").attrs(attrs);
    assert_eq!(
        render_to_string(&card(&props).unwrap()),
        r#"<section class="card wide" id="card" data-test="c1" aria-label="Fruit card"><h2>Fruit</h2><p class="sub">ripe</p><div>pear</div></section>"#
    );
    // Written before the tag's own attributes, the spread still loses to them.
    let early = markup!(p { ..Attrs::new().with("id", "theirs").with("class", "b"), class: "a", id: "own" }).unwrap();
    assert_eq!(render_to_string(&early), r#"<p class="a b" id="own"></p>"#);
    // A spread name is checked like any other.
    let bad = CardProps::new("Fruit".into(), "pear").subtitle("ripe").attrs(Attrs::new().with("on click", "x"));
    assert_eq!(card(&bad), Err(BuildError::BadAttribute("on click".into())));
}

/// Compiles `source` as a crate that uses this one, and returns rustc's
/// short-form errors. The test binary sits beside `libui.rlib` (test.sh).
fn compile(source_text: &str) -> (bool, String) {
    let dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let rlib = dir.join("libui.rlib");
    assert!(rlib.exists(), "no {}: run through stack/test.sh", rlib.display());
    let work = std::env::temp_dir().join(format!("ui-props-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let source = work.join("card.rs");
    std::fs::write(&source, source_text).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--error-format", "short"])
        .arg("--extern")
        .arg(format!("ui={}", rlib.display()))
        .arg("--out-dir")
        .arg(&work)
        .arg(&source)
        .current_dir(&work)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&work).unwrap();
    (output.status.success(), String::from_utf8_lossy(&output.stderr).into_owned())
}

const DECLARED: &str = "ui::props! {
    pub struct Props<T: Clone> {
        pub title: String,
        pub items: Vec<T>,
        pub note?: String,
        pub dense: bool = false,
    }
}
";

#[test]
fn a_missing_required_prop_is_a_compile_error_and_a_missing_optional_one_is_not() {
    // Optional and default props left out, over two item types: compiles.
    let calls = "pub fn calls() {\n    let _ = Props::new(\"a\".into(), vec![1u8]);\n    let _ = Props::new(\"b\".into(), vec![\"x\"]).dense(true);\n}\n";
    let (ok, errors) = compile(&format!("{DECLARED}{calls}"));
    assert!(ok, "leaving out optional props did not compile:\n{errors}");

    // The required `items` left out: refused at the call.
    let calls = "pub fn calls() {\n    let _ = Props::<u8>::new(\"a\".into());\n}\n";
    let (ok, errors) = compile(&format!("{DECLARED}{calls}"));
    assert!(!ok, "a missing required prop compiled");
    assert!(errors.contains("card.rs:10:13: error[E0061]"), "{errors}");

    // A required prop has no setter to reach around `new` with.
    let calls = "pub fn calls() {\n    let _ = Props::new(\"a\".into(), vec![1u8]).title(\"b\");\n}\n";
    let (ok, errors) = compile(&format!("{DECLARED}{calls}"));
    assert!(!ok, "a required prop had a setter");
    assert!(errors.contains("error[E0599]"), "{errors}");
}
