// SPDX-License-Identifier: MIT
//! A point a projection made for itself (mitcad#4128): where the sketch's
//! plane crosses an edge, picked with Intersect before a body whose section
//! curves were joined to that point. Taking the body's pick back deletes its
//! curves; the edge's point stays with the edge's projection. Deleted by
//! name it still goes, and a curve's end point that its own projection made
//! with it still goes with the curve.

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::ids::{EntityUid, FeatureUid};
use crate::modify::Item;
use crate::parameters::Parameters;
use crate::{EntityKind, Projection, Ref};

/// A projection record of `source` listing `entities`, linked.
fn record(edit: &mut SketchEdit, source: serde_json::Value, entities: Vec<Ref>) {
    let mut p: Projection = serde_json::from_value(serde_json::json!({
        "source": source,
        "entities": [],
        "by_geometry": true,
    }))
    .unwrap();
    p.entities = entities;
    edit.def.projections.push(p);
}

/// Reference geometry, fixed, as projections make it.
fn reference(edit: &mut SketchEdit, ids: &[EntityUid]) {
    for id in ids {
        let e = edit.def.entity_mut(*id).unwrap();
        e.reference = true;
        e.fixed = true;
    }
}

/// The edge's point at (20, 0), its own projection; the body's line from
/// it to (0, 15) with its other end, a projection of their own.
fn edge_point_and_body_line(edit: &mut SketchEdit) -> (EntityUid, EntityUid, EntityUid) {
    let crossing = edit.add_point([20.0, 0.0]);
    reference(edit, &[crossing]);
    record(
        edit,
        serde_json::json!({"sketch": "F1", "point": "p2"}),
        vec![Ref::Point(crossing)],
    );
    let other = edit.add_point([0.0, 15.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: crossing,
        end: other,
        centerline: false,
    });
    reference(edit, &[other, line]);
    record(
        edit,
        serde_json::json!({"sketch": "F1", "curve": "c4"}),
        vec![Ref::Curve(line), Ref::Point(other)],
    );
    (crossing, other, line)
}

#[test]
fn deleting_a_joined_curve_keeps_the_point_another_projection_made() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    let (crossing, other, line) = edge_point_and_body_line(&mut edit);

    edit.remove(&[Item::Entity(Ref::Curve(line))]).unwrap();

    assert!(edit.def.entity(line).is_none(), "the body's line goes");
    assert!(edit.def.entity(other).is_none(), "with its own end point");
    let kept = edit.def.entity(crossing).expect("the edge's point stays");
    assert!(kept.reference && kept.fixed, "{kept:?}");
    assert_eq!(edit.def.projections.len(), 1, "{:?}", edit.def.projections);
    assert_eq!(edit.def.projections[0].entities, vec![Ref::Point(crossing)]);
    assert_eq!(edit.def.check_definition(), Ok(()));
}

#[test]
fn deleting_the_point_by_name_still_takes_it() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    let (crossing, _, line) = edge_point_and_body_line(&mut edit);

    edit.remove(&[
        Item::Entity(Ref::Curve(line)),
        Item::Entity(Ref::Point(crossing)),
    ])
    .unwrap();

    assert!(edit.def.entity(crossing).is_none());
    assert!(edit.def.entity(line).is_none());
    assert!(
        edit.def.projections.is_empty(),
        "{:?}",
        edit.def.projections
    );
}

#[test]
fn a_curve_takes_the_end_points_its_own_projection_made() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    let start = edit.add_point([0.0, 0.0]);
    let end = edit.add_point([40.0, 0.0]);
    let line = edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    reference(&mut edit, &[start, end, line]);
    record(
        &mut edit,
        serde_json::json!({"sketch": "F1", "curve": "c4"}),
        vec![Ref::Curve(line), Ref::Point(start), Ref::Point(end)],
    );

    edit.remove(&[Item::Entity(Ref::Curve(line))]).unwrap();

    for id in [line, start, end] {
        assert!(edit.def.entity(id).is_none(), "{id:?} goes");
    }
    assert!(
        edit.def.projections.is_empty(),
        "{:?}",
        edit.def.projections
    );
}
