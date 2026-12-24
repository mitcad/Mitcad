// SPDX-License-Identifier: MIT
//! Tests of how the groups' standing is kept between views (mitcad#5132),
//! by counters, not timings: a second view of an unchanged drawing solves
//! no group; an edit solves only its own groups again; a window away from
//! every constraint looks into no group; a drawing of 10 000 constraints
//! in 1 000 groups gives a view's marks with no solve after the first; the
//! annotational constraints' tile keeps its token until they change.

use std::collections::{BTreeMap, HashSet};

use mitcad_expr::Quantity;
use mitcad_geom2d::geometry::P2;

use super::*;
use crate::constraint::marks::{MarkState, Marks, marks};
use crate::constraint::{Kind, NewConstraint, Part, Ref, add, link};
use crate::entity::{EntityKind, Line};
use crate::render::{CONSTRAINTS_TOKEN, ViewSpec, render_view_holding};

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
fn a_second_view_of_an_unchanged_drawing_solves_no_group() {
    let (d, ..) = two_groups();
    let (first, m) = view(&d, &everything());
    assert_eq!(first.solves, 2);
    assert_eq!(first.looked, 2);
    assert_eq!(m.groups, 2);
    let (second, again) = view(&d, &everything());
    assert_eq!(second.solves, 0);
    assert_eq!(second.looked, 2);
    assert_eq!(again, m, "the marks stay as they were");
    // A copy (an undo snapshot) shares what is kept.
    let copy = d.clone();
    assert_eq!(view(&copy, &everything()).0.solves, 0);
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

#[test]
fn ten_thousand_constraints_in_a_thousand_groups_solve_once() {
    // Each group a chain of ten lines along x, its ends coincident, the
    // first line horizontal: ten constraints.
    let mut d = Drafting::new();
    let mut lines: Vec<Vec<Handle>> = Vec::with_capacity(1000);
    for k in 0..1000 {
        let y = 20.0 * k as f64;
        let chain: Vec<Handle> = (0..10)
            .map(|i| {
                let x = 10.0 * i as f64;
                line(&mut d, [x, y], [x + 10.0, y])
            })
            .collect();
        lines.push(chain);
    }
    let make = |d: &mut Drafting, kind: Kind, refs: Vec<Ref>| {
        let handle = d.next_handle();
        let c = Constraint {
            handle,
            paper: None,
            kind,
            refs,
            dimensional: None,
        };
        link(d, &MODEL, &c);
        d.constraints.push(c);
    };
    for chain in &lines {
        make(&mut d, Kind::Horizontal, vec![Ref::whole(chain[0])]);
        for pair in chain.windows(2) {
            make(
                &mut d,
                Kind::Coincident,
                vec![Ref::new(pair[0], Part::End), Ref::new(pair[1], Part::Start)],
            );
        }
    }
    assert_eq!(d.constraints.len(), 10_000);
    let all = Rect::new([-10.0, -10.0], [200.0, 20_010.0]);
    let (first, m) = view(&d, &all);
    assert_eq!(m.groups, 1000);
    assert_eq!(first.solves, 1000);
    assert_eq!(m.unmet, 0);
    // Every view after the first: no solve.
    for _ in 0..3 {
        let (again, n) = view(&d, &all);
        assert_eq!(again.solves, 0);
        assert_eq!(n.groups, 1000);
    }
    // A window round one group looks into that one alone.
    let one = Rect::new([-1.0, 395.0], [101.0, 405.0]);
    let (counted, m) = view(&d, &one);
    assert_eq!(counted.looked, 1);
    assert_eq!(counted.solves, 0);
    assert_eq!(m.groups, 1);
    // An edit of one line: its group alone, once.
    set_end(&mut d, lines[500][9], [100.0, 10_001.0]);
    let (counted, m) = view(&d, &all);
    assert_eq!(counted.solves, 1);
    assert_eq!(m.groups, 1000);
    assert_eq!(view(&d, &all).0.solves, 0);
}

#[test]
fn the_annotational_constraints_tile_keeps_its_token_until_they_change() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let mut new = NewConstraint::new(Kind::Aligned, vec![Ref::whole(a)]);
    new.form = Form::Annotational;
    let parameters: BTreeMap<String, Quantity> = BTreeMap::new();
    add(&mut d, &MODEL, new, &parameters).unwrap();
    let spec = ViewSpec {
        window: everything(),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let none = |_: &Entity| false;
    let render = |d: &Drafting, held: &[String]| {
        render_view_holding(d, &MODEL, &spec, &HashSet::new(), held, &none, None).unwrap()
    };
    let first = render(&d, &[]);
    let token = first.chunks.last().cloned().unwrap();
    assert!(token.starts_with(CONSTRAINTS_TOKEN));
    assert!(first.tiles.iter().any(|t| t.token == token));
    // Held: the token alone, no tile.
    let again = render(&d, std::slice::from_ref(&token));
    assert_eq!(again.chunks.last(), Some(&token));
    assert!(!again.tiles.iter().any(|t| t.token == token));
    // Not held: the tile again, under the same token.
    assert!(render(&d, &[]).tiles.iter().any(|t| t.token == token));
    // Another group's edit leaves the token as it is.
    let b = line(&mut d, [0.0, 50.0], [10.0, 50.0]);
    constrain(&mut d, Kind::Horizontal, vec![Ref::whole(b)]);
    let other = render(&d, std::slice::from_ref(&token));
    assert_eq!(other.chunks.last(), Some(&token));
    assert!(!other.tiles.iter().any(|t| t.token == token));
    // What it measures changes: a new token, and its tile.
    set_end(&mut d, a, [20.0, 0.0]);
    let changed = render(&d, std::slice::from_ref(&token));
    let now = changed.chunks.last().cloned().unwrap();
    assert!(now.starts_with(CONSTRAINTS_TOKEN));
    assert_ne!(now, token);
    assert!(changed.tiles.iter().any(|t| t.token == now));
}
