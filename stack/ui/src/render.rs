//! Server-side rendering: an element tree to an HTML string.
//!
//! Owns: escaping and `render_to_string`. Text inside `<style>` with no
//! `<` is written raw, since CSS needs `>`; it still cannot open a tag.
//! Never absorbs: tree building, diffing or any platform call.
//! The property it keeps, tested in `tests.rs` and to become a contract:
//! parsing the output gives back the same tree, so no text can open a tag
//! (and a line break that starts a `pre`, `textarea` or `listing`, which a
//! parser drops, is written twice). A CR is written as `&#13;`, since a
//! parser reads a raw CR, or CR LF, as one LF. The one character no HTML
//! carries is U+0000: a parser drops it from text and reads it as U+FFFD
//! in an attribute, so it is written as U+FFFD; an app that must show text
//! exactly refuses it first (see `notes`). Raw `<style>` text keeps a CR
//! as a line break, which CSS reads the same.

use crate::element::{Element, Node};

/// Escapes text between tags.
pub fn escape_text(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            '\0' => out.push('\u{FFFD}'),
            _ => out.push(c),
        }
    }
}

/// Escapes a double-quoted attribute value.
pub fn escape_attr(value: &str, out: &mut String) {
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\r' => out.push_str("&#13;"),
            '\0' => out.push('\u{FFFD}'),
            _ => out.push(c),
        }
    }
}

pub fn render_to_string(element: &Element) -> String {
    let mut out = String::new();
    render_into(element, &mut out);
    out
}

fn render_into(element: &Element, out: &mut String) {
    match element {
        Element::Text(text) => escape_text(text, out),
        Element::Node(node) => render_node(node, out),
    }
}

fn render_node(node: &Node, out: &mut String) {
    out.push('<');
    out.push_str(node.tag());
    for (name, value) in node.attrs() {
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        escape_attr(value, out);
        out.push('"');
    }
    out.push('>');
    if node.is_void() {
        return;
    }
    let content = out.len();
    for child in node.children() {
        match child {
            // CSS needs `>` and `&` as written. Text with no `<` cannot
            // close the element, so it goes in raw; any other is escaped.
            Element::Text(text) if node.tag() == "style" && !text.contains('<') => out.push_str(text),
            _ => render_into(child, out),
        }
    }
    // A parser drops one line feed right after these start tags, so a
    // content that starts with one gets another, for the parser to drop
    // (HTML 13.2.6.4.7). A CR is written as `&#13;`, which it keeps.
    if matches!(node.tag(), "pre" | "textarea" | "listing") && out[content..].starts_with('\n') {
        out.insert(content, '\n');
    }
    out.push_str("</");
    out.push_str(node.tag());
    out.push('>');
}
