// SPDX-License-Identifier: MIT
//! What a copied drawing's dimensional constraints read of the design and
//! their expressions under the copy's names (mitcad#6726).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use mitcad_expr::Quantity;

use super::{Reads, renamed};
use crate::constraint::{Kind, NewConstraint, Ref, add, expression};
use crate::entity::{EntityKind, Line};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

/// A drawing with a level line for each `(name, expression)`, its length
/// held by a constraint of that name; the constraints' handles.
fn drawing(
    constraints: &[(&str, &str)],
    parameters: &BTreeMap<String, Quantity>,
) -> (Drafting, Vec<Handle>) {
    let mut d = Drafting::starting_at(Handle(1));
    let mut handles = Vec::new();
    for (i, (name, text)) in constraints.iter().enumerate() {
        let y = 10.0 * i as f64;
        let common = d.new_common();
        let line = EntityKind::Line(Line {
            start: [0.0, y],
            end: [5.0, y],
        });
        let line = d.add(&SpaceId::Model, common, line).unwrap();
        let mut new = NewConstraint::new(Kind::Aligned, vec![Ref::whole(line)]);
        new.name = Some((*name).to_owned());
        new.expression = Some((*text).to_owned());
        handles.push(add(&mut d, &SpaceId::Model, new, parameters).unwrap());
    }
    (d, handles)
}

fn parameters(values: &[(&str, f64)]) -> BTreeMap<String, Quantity> {
    values
        .iter()
        .map(|(name, mm)| ((*name).to_owned(), Quantity::length(*mm)))
        .collect()
}

fn names(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

/// A constraint's name and expression.
fn text(d: &Drafting, handle: Handle) -> (String, String) {
    let c = d.constraints.get(handle).unwrap();
    let dimensional = c.dimensional.as_ref().unwrap();
    (dimensional.name.clone(), dimensional.expression.clone())
}

fn pair(name: &str, expression: &str) -> (String, String) {
    (name.to_owned(), expression.to_owned())
}

#[test]
fn the_drawing_s_own_names_are_not_the_design_s() {
    // `d1` is the drawing's constraint, also where the design has a d1.
    let (d, _) = drawing(
        &[("d1", "width / 2"), ("d2", "d1 + depth"), ("d3", "7")],
        &parameters(&[("width", 30.0), ("depth", 4.0), ("d1", 99.0)]),
    );
    let mut reads = Reads::default();
    reads.add(&d);
    let wanted: BTreeSet<String> = ["depth", "width"].map(str::to_owned).into();
    assert_eq!(reads.parameters, wanted);
    assert!(reads.tables.is_empty());
}

#[test]
fn names_that_swap_are_renamed_all_at_once() {
    let (d, handles) = drawing(
        &[("d1", "2 * width - depth"), ("d2", "d1")],
        &parameters(&[("width", 30.0), ("depth", 4.0)]),
    );
    let swap = names(&[("width", "depth"), ("depth", "width")]);
    let copy = renamed(&d, &swap, &HashMap::new()).unwrap();
    assert_eq!(text(&copy, handles[0]), pair("d1", "2 * depth - width"));
    assert_eq!(text(&copy, handles[1]), pair("d2", "d1"));
    // The drawing copied from is as it was; names of others change nothing.
    assert_eq!(text(&d, handles[0]), pair("d1", "2 * width - depth"));
    let others = names(&[("height", "height_1"), ("width", "width")]);
    assert!(renamed(&d, &others, &HashMap::new()).is_none());
}

#[test]
fn a_constraint_gives_way_to_a_parameter_s_new_name() {
    // The design's d5 is d1 in the copy, a name the drawing has: its d1
    // takes the next free one, and what used it follows.
    let (d, handles) = drawing(
        &[("d1", "12"), ("d2", "d1 + d5")],
        &parameters(&[("d5", 30.0)]),
    );
    let mut copy = renamed(&d, &names(&[("d5", "d1")]), &HashMap::new()).unwrap();
    assert_eq!(text(&copy, handles[0]), pair("d3", "12"));
    assert_eq!(text(&copy, handles[1]), pair("d2", "d3 + d1"));
    // It means the same: 12 + 30, and follows the design's d1.
    let changed = expression::refresh(&mut copy, &parameters(&[("d1", 30.0)]));
    assert!(changed.is_empty(), "{changed:?}");
    let changed = expression::refresh(&mut copy, &parameters(&[("d1", 40.0)]));
    assert_eq!(changed, [handles[1]]);
}
