//! `json`: JSON values, read and written, for the Rattle back end.
//! See issue #69 (B3).
//!
//! Owns: `Value`, `decode`, `encode`, and `wire`: a program's own types
//! as JSON (`Wire`, `record!`, `to_string`, `from_str`). Pure: no I/O.
//! The properties it keeps, tested in `tests.rs`: `decode(encode(v)) == v`
//! for every value with finite numbers; `decode` accepts exactly RFC 8259
//! JSON (no trailing commas, no leading zeros, no lone surrogates, nothing
//! after the value) and refuses nesting deeper than `MAX_DEPTH`, so a hostile
//! body cannot exhaust the stack; object keys keep their order, and a
//! repeated key is refused rather than silently picking one.
//!
//! Like `ui`, these files are Rattle's Rust dialect (`.rs`), so rustc builds
//! them today; contracts come when a file is renamed to `.rt`.

mod decode;
mod encode;
pub mod wire;

pub use decode::{decode, Refused, MAX_DEPTH};
pub use encode::encode;
pub use wire::{from_str, to_string, Mismatch, Unreadable, Wire};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    /// Keys in the order they were written; no key twice.
    Object(Vec<(String, Value)>),
}

impl Value {
    /// The value under `key`, if this is an object that has it.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
