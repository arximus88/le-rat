//! Styles: class lists, inline values, scoped sheets and the head entry.

use crate::element::{Element, Node};
use crate::render::render_to_string;
use crate::style::{classes, inline, scope, Sheet, StyleError};

#[test]
fn classes_keep_each_true_name_once_in_order() {
    assert_eq!(classes(&[("btn", true), ("off", false), ("big", true), ("btn", true)]), Ok("btn big".to_string()));
    assert_eq!(classes(&[("a", false)]), Ok(String::new()));
    assert_eq!(classes(&[("two words", true)]), Err(StyleError::BadClass("two words".to_string())));
    assert_eq!(classes(&[("", false)]), Err(StyleError::BadClass(String::new())));
}

#[test]
fn inline_refuses_values_that_break_out() {
    assert_eq!(inline(&[("color", "red"), ("--gap", " 4px ")]), Ok("color: red; --gap: 4px;".to_string()));
    for bad in ["red; x: y", "a}", "</style>", "a\\b", "", "  ", "a\nb"] {
        assert_eq!(inline(&[("color", bad)]), Err(StyleError::BadValue(bad.to_string())), "{bad:?}");
    }
    for bad in ["co lor", "--", "a:b", ""] {
        assert_eq!(inline(&[(bad, "red")]), Err(StyleError::BadProperty(bad.to_string())), "{bad:?}");
    }
}

#[test]
fn sheet_rules_reach_only_inside_their_scope() {
    let sheet = Sheet::new("card").unwrap().rule("p, &:hover > b", &[("color", "red")]).unwrap().rule("&", &[("margin", "0")]).unwrap();
    assert_eq!(
        sheet.css(),
        "[data-scope=\"card\"] p, [data-scope=\"card\"]:hover > b { color: red; } [data-scope=\"card\"] { margin: 0; }"
    );
    assert_eq!(scope("card"), Ok("card".to_string()));
    assert_eq!(Sheet::new("a b"), Err(StyleError::BadScope("a b".to_string())));
    for bad in ["p, ", "p{", "a[x=\"y\"]", "</style>"] {
        assert_eq!(Sheet::new("c").unwrap().rule(bad, &[("color", "red")]), Err(StyleError::BadValue(bad.to_string())), "{bad:?}");
    }
}

#[test]
fn every_instance_attaches_the_same_style_entry() {
    // The head writes equal entries once (`head.rs`), so equal sheets from
    // many instances must make equal entries holding the sheet's text.
    let make = || Sheet::new("card").unwrap().rule("& > p", &[("color", "red")]).unwrap();
    assert_eq!(make().attach(), make().attach());
    assert_eq!(make().attach(), crate::head::style(make().css()));
    let other = Sheet::new("card").unwrap().rule("& > p", &[("color", "blue")]).unwrap();
    assert_ne!(make().attach(), other.attach());
}

#[test]
fn style_text_that_could_close_it_stays_escaped() {
    let raw = Element::node(Node::new("style").unwrap().child(Element::text("a > b { }")).unwrap());
    assert_eq!(render_to_string(&raw), "<style>a > b { }</style>");
    let hostile = Element::node(Node::new("style").unwrap().child(Element::text("</style><script>")).unwrap());
    let out = render_to_string(&hostile);
    assert_eq!(out.matches('<').count(), 2, "{out}");
    // Outside `<style>` the same text is escaped as before.
    let p = Element::node(Node::new("p").unwrap().child(Element::text("a > b")).unwrap());
    assert_eq!(render_to_string(&p), "<p>a &gt; b</p>");
}
