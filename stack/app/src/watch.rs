// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

//! What changed in an app's folder, and what the page must do about it. Pure:
//! the snapshots come from `run`, which reads the disk.
//!
//! A style sheet that changed is swapped in place; a page whose markup
//! changed has its text patched, which keeps whatever the page's scripts
//! did; anything else (a script, an image, a file that came or went) reloads
//! the page, as nothing less is sure to show it.

use std::collections::BTreeMap;

/// What `run::snapshot` knows of a file: its length and its modified time in
/// nanoseconds since the epoch. A file whose pair differs has changed.
pub type Stamp = (u64, u128);

/// Every file of the folder, by its path relative to it with `/` between names.
pub type Snapshot = BTreeMap<String, Stamp>;

/// What the page does about one change.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    /// A style sheet changed: the page swaps it in place.
    Style(String),
    /// A page changed: it patches its text from the new markup.
    Markup(String),
    /// Anything else: the page reloads.
    Reload,
}

/// What the page must do to show `new` when it showed `old`, at most one
/// `Reload` and nothing else beside it, since a reload shows everything.
pub fn changes(old: &Snapshot, new: &Snapshot) -> Vec<Change> {
    let mut out = Vec::new();
    for (path, stamp) in new {
        match old.get(path) {
            Some(before) if before == stamp => {}
            Some(_) if path.ends_with(".css") => out.push(Change::Style(path.clone())),
            Some(_) if path.ends_with(".html") => out.push(Change::Markup(path.clone())),
            _ => return vec![Change::Reload],
        }
    }
    if old.keys().any(|path| !new.contains_key(path)) {
        return vec![Change::Reload];
    }
    out
}

/// `changes` as server-sent events: `event: style` or `event: markup` with
/// the path as its data, or `event: reload`. Empty for no change. A path
/// with a line break (which no web path has) reloads, as a data line cannot
/// carry it.
pub fn events(changes: &[Change]) -> String {
    let mut out = String::new();
    for change in changes {
        let (event, path) = match change {
            Change::Style(path) => ("style", path.as_str()),
            Change::Markup(path) => ("markup", path.as_str()),
            Change::Reload => return "event: reload\ndata: \n\n".to_string(),
        };
        if path.contains(['\n', '\r']) {
            return "event: reload\ndata: \n\n".to_string();
        }
        out.push_str(&format!("event: {event}\ndata: {path}\n\n"));
    }
    out
}

/// The tag `serve` puts into each page so it listens for changes.
pub const SCRIPT_TAG: &str = "<script src=\"/__app/reload.js\"></script>";

/// `html` with `SCRIPT_TAG` before its last `</body>` (any case), or at its
/// end when it has none.
pub fn inject(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let at = lower.rfind("</body").unwrap_or(html.len());
    format!("{}{SCRIPT_TAG}{}", &html[..at], &html[at..])
}

/// The script behind `SCRIPT_TAG`.
///
/// A markup change is patched three ways: the page keeps the markup it last
/// loaded, and a text node or attribute is set from the new markup only
/// where the old and new markup differ, so text a script wrote (a counter's
/// "Clicked 3 times") stays when the markup around it changes. If the shape
/// of the body changed (other elements, or another number of them), it
/// reloads instead.
pub const RELOAD_JS: &str = r#"// Open Rattle app serve: hot reload while developing.
(() => {
  const here = location.pathname.endsWith("/") ? location.pathname + "index.html" : location.pathname;
  let shown = null;
  fetch(here, { cache: "no-store" }).then((r) => r.text()).then((t) => { shown = t; });
  const parse = (text) => new DOMParser().parseFromString(text, "text/html").body;
  const same = (a, b) => a.nodeType === b.nodeType && a.nodeName === b.nodeName && a.childNodes.length === b.childNodes.length;
  const patch = (live, before, after) => {
    if (!same(before, after) || !same(live, before)) return false;
    if (live.nodeName === "SCRIPT") return true;
    if (live.nodeType === Node.TEXT_NODE) {
      if (before.data !== after.data) live.data = after.data;
      return true;
    }
    if (live.nodeType === Node.ELEMENT_NODE) {
      for (const { name, value } of after.attributes) {
        if (before.getAttribute(name) !== value) live.setAttribute(name, value);
      }
      for (const { name } of before.attributes) {
        if (!after.hasAttribute(name)) live.removeAttribute(name);
      }
    }
    for (let i = 0; i < live.childNodes.length; i++) {
      if (!patch(live.childNodes[i], before.childNodes[i], after.childNodes[i])) return false;
    }
    return true;
  };
  const events = new EventSource("/__app/changes");
  events.addEventListener("reload", () => location.reload());
  events.addEventListener("style", (e) => {
    for (const link of document.querySelectorAll('link[rel="stylesheet"]')) {
      const url = new URL(link.href);
      if (url.pathname === "/" + e.data) {
        url.searchParams.set("t", Date.now());
        link.href = url.href;
      }
    }
  });
  events.addEventListener("markup", async (e) => {
    if ("/" + e.data !== here) return;
    const text = await (await fetch(here, { cache: "no-store" })).text();
    if (shown === null || !patch(document.body, parse(shown), parse(text))) {
      location.reload();
      return;
    }
    shown = text;
  });
})();
"#;
