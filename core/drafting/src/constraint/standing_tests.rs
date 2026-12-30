// SPDX-License-Identifier: MIT
//! Tests of how the groups' standing is kept between views (mitcad#5132),
//! by counters, not timings: an edit solves only its own groups again; a
//! window away from every constraint looks into no group.

use std::collections::BTreeMap;

use mitcad_expr::Quantity;
use mitcad_geom2d::geometry::P2;

use super::*;
use crate::constraint::marks::{MarkState, Marks, marks};
use crate::constraint::{Kind, NewConstraint, Part, Ref, add};
use crate::entity::{EntityKind, Line};

const MODEL: SpaceId = SpaceId::Model;

fn line(d: &mut Drafting, start: P2, end: P2) -> Handle {
    let common = d.new_common();
    d.add(&MODEL, common, EntityKind::Line(Line { start, end }))
        .unwrap()
}

fn constrain(d: &mut Drafting, kind: Kind, refs: Vec<Ref>) -> Handle {
    let parameters: BTreeMap<String, Quantity> = BTreeMap::new();
    add(d, &MODEL, NewConstraint::new(kind, refs), &parameters).unwrap()
}

fn set_end(d: &mut Drafting, h: Handle, end: P2) {
    d.model.modify(h, |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            l.end = end;
        }
    });
}

fn everything() -> Rect {
    Rect::new([-1000.0, -1000.0], [1000.0, 1000.0])
}

/// The solves and groups looked into by one view of the window.
fn view(d: &Drafting, window: &Rect) -> (StandingCounts, Marks) {
    let before = counts(d);
    let m = marks(d, &MODEL, window, 0.01).expect("the space has constraints");
    let after = counts(d);
    (
        StandingCounts {
            solves: after.solves - before.solves,
            looked: after.looked - before.looked,
        },
        m,
    )
}

/// Two groups: a horizontal line `a` and a horizontal line `b`.
fn two_groups() -> (Drafting, Handle, Handle) {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [0.0, 5.0], [10.0, 5.0]);
    constrain(&mut d, Kind::Horizontal, vec![Ref::whole(a)]);
    constrain(&mut d, Kind::Horizontal, vec![Ref::whole(b)]);
    (d, a, b)
}

#[test]
fn an_edit_solves_only_its_own_groups_again() {
    let (mut d, a, b) = two_groups();
    let free = line(&mut d, [100.0, 100.0], [110.0, 100.0]);
    assert_eq!(view(&d, &everything()).0.solves, 2);
    // An edit of an entity without constraints solves nothing.
    set_end(&mut d, free, [120.0, 105.0]);
    assert_eq!(view(&d, &everything()).0.solves, 0);
    // An edit of a, made without following its constraint: its group
    // alone, which no longer holds.
    let snapshot = d.clone();
    set_end(&mut d, a, [10.0, 3.0]);
    let (counted, m) = view(&d, &everything());
    assert_eq!(counted.solves, 1);
    assert_eq!(m.groups, 2);
    assert_eq!(m.unmet, 1);
    assert!(
        m.symbols
            .iter()
            .filter(|s| s.entity == a)
            .all(|s| s.state == Some(MarkState::Conflicting))
    );
    assert!(
        m.symbols
            .iter()
            .filter(|s| s.entity == b)
            .all(|s| s.state.is_none())
    );
    // Undo: the snapshot's a differs from the one kept; b does not.
    d = snapshot;
    let (counted, m) = view(&d, &everything());
    assert_eq!(counted.solves, 1);
    assert_eq!(m.unmet, 0);
    // A constraint added to b's group: that group alone.
    let c = line(&mut d, [10.0, 5.0], [10.0, 15.0]);
    constrain(
        &mut d,
        Kind::Coincident,
        vec![Ref::new(b, Part::End), Ref::new(c, Part::Start)],
    );
    let (counted, m) = view(&d, &everything());
    assert_eq!(counted.solves, 1);
    assert_eq!(m.groups, 2);
    // The constraint removed: b's group, now without c, alone.
    let coincident = crate::constraint::on_entity(&d, &MODEL, c);
    assert_eq!(crate::constraint::remove(&mut d, &coincident), 1);
    let (counted, m) = view(&d, &everything());
    assert_eq!(counted.solves, 1);
    assert_eq!(m.groups, 2);
}

#[test]
fn a_window_away_from_every_constraint_looks_into_no_group() {
    let (d, ..) = two_groups();
    let away = Rect::new([500.0, 500.0], [600.0, 600.0]);
    let (counted, m) = view(&d, &away);
    assert_eq!(counted, StandingCounts::default());
    assert_eq!(m.groups, 0);
    assert!(m.symbols.is_empty());
    // A window round a alone: its group only.
    let (counted, m) = view(&d, &Rect::new([-1.0, -1.0], [11.0, 1.0]));
    assert_eq!(counted.looked, 1);
    assert_eq!(counted.solves, 1);
    assert_eq!(m.groups, 1);
    assert_eq!(view(&d, &away).0, StandingCounts::default());
}
