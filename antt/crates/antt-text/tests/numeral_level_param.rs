// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! `Copier` followed by `show::layout` writes a level parameter named `"1"` quoted, as
//! `Printer` does: bare, it would be read back as the constant level 1.

#[allow(dead_code)]
#[path = "common/judged.rs"]
mod judged;

use antt_text::copy::{Copier, NOTHING_WRITTEN};
use antt_text::door;
use antt_text::print::{Names, Printer};
use antt_text::show::layout;
use antt_text::{Item, Session};

const UNLIMITED: antt_terms::StackBudget = antt_terms::StackBudget::UNLIMITED;

#[test]
fn a_numeral_level_parameter_is_shown_alike() {
    let mut s = Session::with_globals(judged::judged(antt_terms::Globals::on(UNLIMITED)));
    s.load("idt {\"1\"} : Type \"1\" → Type \"1\"\nidt = λ A. A\n")
        .expect("admitted");
    let Item::Def(d) = s.items()[0] else { panic!() };
    let def = s.globals().def(d).unwrap();
    let levels = def.level_names.to_vec();
    let printer = Printer::of(s.globals(), UNLIMITED).with_level_names(levels.clone());
    let copier = Copier::of(s.globals(), UNLIMITED).with_level_names(levels.clone());
    let mut taken = Names::default();
    for n in &levels {
        taken.push(n.clone());
    }
    printer.collect_fixed_names(def.ty, &mut taken);
    let floor = taken.len();
    let printed = printer.term_under(&mut taken, floor, def.ty);
    let copy = copier.term_under(&mut taken, floor, &[], NOTHING_WRITTEN, def.ty);
    let shown = layout(&copy.with_numerals_written_out(), None, None);
    assert_eq!(shown, printed);
}
