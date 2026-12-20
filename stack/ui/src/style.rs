//! Styles: class lists, inline `style` values and scoped style sheets.
//! See issue #254.
//!
//! Owns: `classes`, `inline`, `scope` and `Sheet`, which build the text of
//! a `class` or `style` attribute and a component's own `<style>` entry.
//! Never absorbs: rendering (`render.rs`), the head (`head.rs`) or any
//! platform call. A value computed from a signal is just a new attribute
//! value, so the diff changes that one attribute and nothing else.
//!
//! The properties it keeps, tested in `tests/style.rs`: a class list keeps
//! each true name once, in order; no value can end its declaration or
//! rule, or close the `<style>` it sits in; a scoped rule only reaches
//! inside an element that carries its scope; a sheet attached by many
//! instances is written into the head once.

use crate::element::{is_name, Element};
use crate::head;

/// Why a style can't be built. Each names the text it refused.
#[derive(Clone, Debug, PartialEq)]
pub enum StyleError {
    /// A class name that is empty or holds white space, which would make
    /// it two names or none.
    BadClass(String),
    /// A property that is not a name or a `--custom` property.
    BadProperty(String),
    /// A value or selector holding a character that could end the
    /// declaration, the rule or the `<style>` element.
    BadValue(String),
    /// A scope that is not a name.
    BadScope(String),
}

/// The attribute that marks an element as the root of a scope.
pub const SCOPE_ATTR: &str = "data-scope";

/// A `class` value from `(name, on)` pairs: the names that are on, in the
/// order given, each once.
pub fn classes(list: &[(&str, bool)]) -> Result<String, StyleError> {
    let mut kept: Vec<&str> = Vec::new();
    for &(name, on) in list {
        if name.is_empty() || name.chars().any(char::is_whitespace) {
            return Err(StyleError::BadClass(name.to_string()));
        }
        if on && !kept.contains(&name) {
            kept.push(name);
        }
    }
    Ok(kept.join(" "))
}

fn is_property(name: &str) -> bool {
    match name.strip_prefix("--") {
        Some(custom) => !custom.is_empty() && custom.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
        None => is_name(name),
    }
}

/// Characters that would end a declaration, a rule or the style element.
fn breaks_out(text: &str) -> bool {
    text.chars().any(|c| matches!(c, ';' | '{' | '}' | '<' | '\\') || c.is_control())
}

pub(crate) fn declarations(list: &[(&str, &str)]) -> Result<String, StyleError> {
    let mut out = String::new();
    for &(property, value) in list {
        if !is_property(property) {
            return Err(StyleError::BadProperty(property.to_string()));
        }
        if value.trim().is_empty() || breaks_out(value) {
            return Err(StyleError::BadValue(value.to_string()));
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(property);
        out.push_str(": ");
        out.push_str(value.trim());
        out.push(';');
    }
    Ok(out)
}

/// A `style` value from `(property, value)` pairs, such as
/// `[("color", "red"), ("width", "40px")]`. A pair with an empty value is
/// refused rather than dropped, so a missing computed value is seen.
pub fn inline(list: &[(&str, &str)]) -> Result<String, StyleError> {
    declarations(list)
}

/// The attribute that makes an element the root of `scope`:
/// `node.attr(SCOPE_ATTR, &scope("card")?)`.
pub fn scope(name: &str) -> Result<String, StyleError> {
    if is_name(name) { Ok(name.to_string()) } else { Err(StyleError::BadScope(name.to_string())) }
}

/// A style sheet of rules scoped to one component. Each selector reaches
/// only inside an element carrying `data-scope="NAME"`; `&` stands for
/// that element itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    scope: String,
    css: String,
}

impl Sheet {
    pub fn new(scope_name: &str) -> Result<Sheet, StyleError> {
        Ok(Sheet { scope: scope(scope_name)?, css: String::new() })
    }

    /// Adds a rule. A selector list (`a, b`) is scoped part by part.
    pub fn rule(mut self, selectors: &str, list: &[(&str, &str)]) -> Result<Sheet, StyleError> {
        let root = format!("[{SCOPE_ATTR}=\"{}\"]", self.scope);
        let mut scoped = Vec::new();
        for part in selectors.split(',') {
            let part = part.trim();
            if part.is_empty() || breaks_out(part) || part.contains(['"', '\'']) {
                return Err(StyleError::BadValue(selectors.to_string()));
            }
            scoped.push(if part.contains('&') { part.replace('&', &root) } else { format!("{root} {part}") });
        }
        let body = declarations(list)?;
        if !self.css.is_empty() {
            self.css.push(' ');
        }
        self.css.push_str(&scoped.join(", "));
        self.css.push_str(" { ");
        self.css.push_str(&body);
        self.css.push_str(" }");
        Ok(self)
    }

    /// The CSS text.
    pub fn css(&self) -> &str {
        &self.css
    }

    /// The head entry to place where the component draws. Equal sheets
    /// from many instances are written into the head once.
    pub fn attach(&self) -> Element {
        head::style(&self.css)
    }
}
