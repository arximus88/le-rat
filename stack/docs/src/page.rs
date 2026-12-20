// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

//! One HTML page per module. Pure: a `Module` and its place in the crate
//! in, the page's text out.
//!
//! Every word that comes from the source (doc text, names, signatures) is
//! escaped, so a doc comment can never put markup or a script on the page.
//! Doc text keeps a small part of Markdown: paragraphs, `- ` lists,
//! fenced code blocks and `code` spans.

use crate::source::{Item, Module};

/// The file a module's page is written to: `index.html` for the crate's
/// root (`path` empty), else the crate's name and the module path joined
/// by dots, which a root page can never be named.
pub fn file_name(krate: &str, path: &[String]) -> String {
    if path.is_empty() { "index.html".to_string() } else { format!("{krate}.{}.html", path.join(".")) }
}

/// `text` safe inside HTML text and quoted attributes.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// One line of doc text, escaped, with each pair of backticks made a
/// `<code>` span. An unpaired backtick stays as it is.
fn inline(text: &str) -> String {
    let parts: Vec<&str> = text.split('`').collect();
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        let paired = i % 2 == 1 && i + 1 < parts.len();
        let unpaired_tick = i % 2 == 1 && !paired;
        match () {
            _ if paired => out.push_str(&format!("<code>{}</code>", escape(part))),
            _ if unpaired_tick => out.push_str(&format!("`{}", escape(part))),
            _ => out.push_str(&escape(part)),
        }
    }
    out
}

/// Doc text as HTML.
pub fn doc_html(text: &str) -> String {
    let mut out = String::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut list: Vec<String> = Vec::new();
    let mut fence: Option<Vec<&str>> = None;
    let flush = |out: &mut String, paragraph: &mut Vec<&str>, list: &mut Vec<String>| {
        if !paragraph.is_empty() {
            let joined: Vec<String> = paragraph.iter().map(|l| inline(l.trim())).collect();
            out.push_str(&format!("<p>{}</p>\n", joined.join("\n")));
            paragraph.clear();
        }
        if !list.is_empty() {
            out.push_str("<ul>\n");
            for entry in list.iter() {
                out.push_str(&format!("<li>{}</li>\n", inline(entry.trim())));
            }
            out.push_str("</ul>\n");
            list.clear();
        }
    };
    for line in text.lines() {
        if let Some(code) = fence.as_mut() {
            if line.trim_start().starts_with("```") {
                out.push_str(&format!("<pre><code>{}</code></pre>\n", escape(&code.join("\n"))));
                fence = None;
            } else {
                code.push(line);
            }
        } else if line.trim_start().starts_with("```") {
            flush(&mut out, &mut paragraph, &mut list);
            fence = Some(Vec::new());
        } else if line.trim().is_empty() {
            flush(&mut out, &mut paragraph, &mut list);
        } else if let Some(entry) = line.trim_start().strip_prefix("- ") {
            if !paragraph.is_empty() {
                let mut none = Vec::new();
                flush(&mut out, &mut paragraph, &mut none);
            }
            list.push(entry.to_string());
        } else if !list.is_empty() && line.starts_with(' ') {
            // A list entry's next line.
            if let Some(last) = list.last_mut() {
                last.push(' ');
                last.push_str(line.trim());
            }
        } else {
            if !list.is_empty() {
                let mut none = Vec::new();
                flush(&mut out, &mut none, &mut list);
            }
            paragraph.push(line);
        }
    }
    if let Some(code) = fence {
        out.push_str(&format!("<pre><code>{}</code></pre>\n", escape(&code.join("\n"))));
    }
    flush(&mut out, &mut paragraph, &mut list);
    out
}

const STYLE: &str = "body{font:16px/1.5 system-ui,sans-serif;max-width:52rem;margin:0 auto;padding:1rem;color:#1d1d1f}\
pre{white-space:pre-wrap;overflow-wrap:anywhere;background:#f4f4f6;padding:.6rem;border-radius:6px}\
code{font:14px ui-monospace,monospace}h3 code{font-weight:normal;color:#666}\
section{border-top:1px solid #ddd;margin-top:1rem}nav a{margin-right:.5rem}";

/// The anchor of an item on its page.
pub fn anchor(item: &Item) -> String {
    format!("{}.{}", item.kind, item.name.replace("::", "."))
}

/// The page of the module at `path` in crate `krate`.
pub fn render(krate: &str, path: &[String], module: &Module) -> String {
    let full = std::iter::once(krate.to_string()).chain(path.iter().cloned()).collect::<Vec<_>>().join("::");
    let mut out = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<nav>",
        escape(&full)
    );
    for depth in 0..=path.len() {
        let name = if depth == 0 { krate } else { path[depth - 1].as_str() };
        out.push_str(&format!("<a href=\"{}\">{}</a>", escape(&file_name(krate, &path[..depth])), escape(name)));
    }
    out.push_str(&format!("</nav>\n<h1>{} <code>{}</code></h1>\n", if path.is_empty() { "Crate" } else { "Module" }, escape(&full)));
    out.push_str(&doc_html(&module.doc));
    if !module.mods.is_empty() {
        out.push_str("<h2>Modules</h2>\n<ul>\n");
        for name in &module.mods {
            let mut child = path.to_vec();
            child.push(name.clone());
            out.push_str(&format!("<li><a href=\"{}\">{}</a></li>\n", escape(&file_name(krate, &child)), escape(name)));
        }
        out.push_str("</ul>\n");
    }
    let items: Vec<&Item> = module.items.iter().filter(|i| !(i.kind == "mod" && module.mods.contains(&i.name))).collect();
    if !items.is_empty() {
        out.push_str("<h2>Items</h2>\n");
        for item in items {
            out.push_str(&format!(
                "<section id=\"{}\">\n<h3><code>{}</code> {}</h3>\n<pre><code>{}</code></pre>\n{}</section>\n",
                escape(&anchor(item)),
                escape(&item.kind),
                escape(&item.name),
                escape(&item.signature),
                doc_html(&item.doc)
            ));
        }
    }
    out.push_str("</body>\n</html>\n");
    out
}
