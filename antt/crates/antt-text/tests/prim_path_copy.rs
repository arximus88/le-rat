// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! With a variable named `Path` in scope, `Copier` followed by `show::layout` writes a
//! path type as `Path N z z`, as `Printer` does: `Path` is the core text's keyword, so
//! writing `Prim.Path` bare would be refused when read back.

#[allow(dead_code)]
#[path = "common/judged.rs"]
mod judged;

use antt_text::copy::{Copier, NOTHING_WRITTEN};
use antt_text::door;
use antt_text::names::{text_label, text_name};
use antt_text::print::{Names, Printer};
use antt_text::show::layout;
use antt_text::{Item, Session};

const UNLIMITED: antt_terms::StackBudget = antt_terms::StackBudget::UNLIMITED;
const TEXT: &str = include_str!("prim_path_case.core.antt");

#[test]
fn a_path_type_under_a_variable_named_path_is_written_alike() {
    let mut s = Session::with_globals(judged::judged(antt_terms::Globals::on(UNLIMITED)));
    s.load(TEXT).expect("admitted");
    let d = (s.items().iter())
        .filter_map(|i| match i {
            Item::Def(d) => Some(*d),
            _ => None,
        })
        .next_back()
        .expect("f");
    let body = s.globals().def(d).unwrap().body.term().expect("a body");
    let printer = Printer::of(s.globals(), UNLIMITED)
        .writing_names(text_name)
        .writing_labels(text_label);
    let copier = Copier::of(s.globals(), UNLIMITED).writing_names(text_name);
    let mut taken = Names::default();
    printer.collect_fixed_names(body, &mut taken);
    let floor = taken.len();
    let printed = printer.term_under(&mut taken, floor, body);
    let copy = copier.term_under(&mut taken, floor, &[], NOTHING_WRITTEN, body);
    let shown = layout(
        &copy.with_numerals_written_out(),
        Some(text_name),
        Some(text_label),
    );
    assert_eq!(shown, printed);
}
