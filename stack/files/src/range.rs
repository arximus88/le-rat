//! Which bytes a `Range` field asks for (RFC 9110 section 14).
//!
//! Owns: `select`.
//! Never absorbs: reading those bytes, or the preconditions that come first
//! (`condition`, `plan`).
//! The properties it keeps, tested in `tests.rs`: one range of the unit
//! `bytes` is `first-last`, `first-` or `-suffix` (section 14.1.2); a last
//! byte past the end is the end; a suffix longer than the file is the whole
//! file; a range whose first byte is past the end, or a suffix of 0, is
//! unsatisfiable (416, with the length); a first byte after the last is a
//! syntax error. A syntax error, another unit, and several ranges are all
//! answered with the whole file (200), which section 14.2 allows: a server
//! "MAY ignore" a range field, and several ranges would need a multipart
//! answer, whose overlapping and out-of-order forms are a known way to make
//! a server do a lot of work for few bytes. An empty file has no bytes to
//! send, so a satisfiable suffix of it is the whole (empty) file too.
//! Numbers of any length are read without overflow or panic (section 14.1.2):
//! one too big for 64 bits counts as the largest, which no file reaches, so a
//! first byte that big is a 416, a last byte that big is the end and a suffix
//! that big is the whole file, as the true numbers would be.

/// What to send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// The whole file, as for a request without `Range`.
    Whole,
    /// These bytes, both ends included (206).
    Partial { first: u64, last: u64 },
    /// None of it exists (416).
    Unsatisfiable,
}

/// The selection for a `Range` field value on a file of `len` bytes.
pub fn select(value: &str, len: u64) -> Selection {
    let Some((unit, set)) = value.split_once('=') else { return Selection::Whole };
    if !unit.eq_ignore_ascii_case("bytes") {
        return Selection::Whole;
    }
    // A list may have empty items (section 5.6.1), but needs one real item.
    let specs: Vec<&str> = set.split(',').map(|s| s.trim_matches(is_blank)).filter(|s| !s.is_empty()).collect();
    let mut parsed = Vec::new();
    for spec in &specs {
        let Some(spec) = Spec::parse(spec) else { return Selection::Whole };
        parsed.push(spec);
    }
    match parsed.as_slice() {
        [one] => one.select(len),
        _ => Selection::Whole,
    }
}

fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

enum Spec {
    Int(u64, Option<u64>),
    Suffix(u64),
}

impl Spec {
    fn parse(spec: &str) -> Option<Spec> {
        let (first, last) = spec.split_once('-')?;
        match (first, last) {
            ("", suffix) => Some(Spec::Suffix(number(suffix)?)),
            (first, "") => Some(Spec::Int(number(first)?, None)),
            (first, last) => {
                let (first, last) = (number(first)?, number(last)?);
                (first <= last).then_some(Spec::Int(first, Some(last)))
            }
        }
    }

    fn select(&self, len: u64) -> Selection {
        match *self {
            Spec::Int(first, _) if first >= len => Selection::Unsatisfiable,
            Spec::Int(first, last) => Selection::Partial { first, last: last.map_or(len - 1, |last| last.min(len - 1)) },
            Spec::Suffix(0) => Selection::Unsatisfiable,
            Spec::Suffix(_) if len == 0 => Selection::Whole,
            Spec::Suffix(n) => Selection::Partial { first: len.saturating_sub(n), last: len - 1 },
        }
    }
}

/// `1*DIGIT`, saturating at `u64::MAX` instead of overflowing.
fn number(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(s.bytes().fold(0u64, |n, b| n.saturating_mul(10).saturating_add(u64::from(b - b'0'))))
}
