// SPDX-License-Identifier: MIT
//! Deleting a projected point a line was drawn from (mitcad#3182, GitHub
//! mitcad/Mitcad#1103): the end point of a line of an earlier sketch
//! projected into this one, and a line drawn from it.
//!
//! - Drawn now, the line has an end point of its own held on the projected
//!   point by a Coincident: deleting the projected point takes only it, its
//!   Coincident and its projection; the line stays where it is.
//! - Drawn before, the line uses the projected point as its own end:
//!   deleting it leaves that end as an ordinary sketch point (not reference
//!   geometry, not fixed, out of the projection); the line stays.

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::{EntityUid, FeatureUid};
use crate::modify::Item;
use crate::parameters::Parameters;
use crate::{ConstraintKind, EntityKind, Projection, Ref};

fn line_between(edit: &mut SketchEdit, start: EntityUid, end: EntityUid) -> EntityUid {
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

/// A point of an earlier sketch projected here: reference geometry, fixed
/// where its source is, listed by a linked projection of that point.
fn projected_point(edit: &mut SketchEdit, at: P2) -> EntityUid {
    let point = edit.add_point(at);
    let e = edit.def.entity_mut(point).unwrap();
    e.reference = true;
    e.fixed = true;
    let mut p: Projection = serde_json::from_value(serde_json::json!({
        "source": {"sketch": "F1", "point": "p2"},
        "entities": [],
        "by_geometry": true,
    }))
    .unwrap();
    p.entities = vec![Ref::Point(point)];
    edit.def.projections.push(p);
    point
}

fn ends(edit: &SketchEdit, curve: EntityUid) -> (EntityUid, EntityUid) {
    edit.def.entity(curve).unwrap().kind.ends().unwrap()
}

fn solved_ends(edit: &SketchEdit, curve: EntityUid) -> (P2, P2) {
    edit.solved().unwrap().curves[&curve]
        .clone()
        .ends()
        .unwrap()
}

fn near(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-7
}

#[test]
fn deleting_the_projected_point_keeps_a_line_held_on_it() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    let projected = projected_point(&mut edit, [25.0, 0.0]);
    // The line drawn from the projected point: its own start, coincident
    // with the projected point.
    let start = edit.add_point([25.0, 0.0]);
    let end = edit.add_point([25.0, 30.0]);
    let line = line_between(&mut edit, start, end);
    let held = edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(start),
        entity: Ref::Point(projected),
    });

    edit.remove(&[Item::Entity(Ref::Point(projected))]).unwrap();

    assert!(
        edit.def.entity(projected).is_none(),
        "the projected point goes"
    );
    assert!(
        !edit.def.constraints.iter().any(|c| c.id == held),
        "its Coincident goes with it"
    );
    assert!(edit.def.projections.is_empty(), "and its projection");
    assert_eq!(ends(&edit, line), (start, end), "the line stays");
    let (s, e) = solved_ends(&edit, line);
    assert!(near(s, [25.0, 0.0]) && near(e, [25.0, 30.0]), "{s:?} {e:?}");
}

#[test]
fn deleting_a_projected_point_a_line_uses_as_its_end_keeps_the_line() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    // An older design: the line's start is the projected point itself.
    let projected = projected_point(&mut edit, [25.0, 0.0]);
    let end = edit.add_point([25.0, 30.0]);
    let line = line_between(&mut edit, projected, end);

    edit.remove(&[Item::Entity(Ref::Point(projected))]).unwrap();

    assert_eq!(ends(&edit, line), (projected, end), "the line stays");
    let point = edit.def.entity(projected).expect("its end stays");
    assert!(
        !point.reference && !point.fixed,
        "as an ordinary sketch point: {point:?}"
    );
    assert!(edit.def.projections.is_empty(), "no longer projected");
    assert!(
        !edit.report.removed.contains(&Ref::Curve(line).to_string()),
        "{:?}",
        edit.report.removed
    );
    let (s, e) = solved_ends(&edit, line);
    assert!(near(s, [25.0, 0.0]) && near(e, [25.0, 30.0]), "{s:?} {e:?}");
}

#[test]
fn deleting_the_line_too_takes_the_projected_point() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    let projected = projected_point(&mut edit, [25.0, 0.0]);
    let end = edit.add_point([25.0, 30.0]);
    let line = line_between(&mut edit, projected, end);

    edit.remove(&[
        Item::Entity(Ref::Point(projected)),
        Item::Entity(Ref::Curve(line)),
    ])
    .unwrap();

    assert!(edit.def.entity(projected).is_none());
    assert!(edit.def.entity(line).is_none());
    assert!(edit.def.entity(end).is_none());
    assert!(edit.def.projections.is_empty());
}

#[test]
fn deleting_a_projected_edge_end_keeps_a_line_drawn_from_it() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    // A projected edge from (0, 0) to (40, 0) and a line drawn from its
    // end, using that end as its own.
    let (s, e) = (edit.add_point([0.0, 0.0]), edit.add_point([40.0, 0.0]));
    let edge = line_between(&mut edit, s, e);
    for id in [s, e, edge] {
        let x = edit.def.entity_mut(id).unwrap();
        x.reference = true;
        x.fixed = true;
    }
    let mut p: Projection = serde_json::from_value(serde_json::json!({
        "source": "E{F2:import(14)|F2:import(5)}",
        "entities": [],
        "by_geometry": true,
    }))
    .unwrap();
    p.entities = vec![Ref::Point(s), Ref::Point(e), Ref::Curve(edge)];
    edit.def.projections.push(p);
    let top = edit.add_point([40.0, 30.0]);
    let line = line_between(&mut edit, e, top);

    edit.remove(&[Item::Entity(Ref::Point(e))]).unwrap();

    // The projected edge goes with its end, and its other end it alone
    // used; the line stays on an ordinary point.
    assert!(edit.def.entity(edge).is_none());
    assert!(edit.def.entity(s).is_none());
    assert_eq!(ends(&edit, line), (e, top));
    let point = edit.def.entity(e).unwrap();
    assert!(!point.reference && !point.fixed, "{point:?}");
    assert!(edit.def.projections.is_empty());
}
