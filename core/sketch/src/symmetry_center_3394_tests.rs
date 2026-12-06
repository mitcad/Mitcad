// SPDX-License-Identifier: MIT
//! Symmetry about a centre point (mitcad#3394, GitHub mitcad/Mitcad#1137):
//! a Symmetry's `axis` may be a point (`p3`, or a midpoint `c4:mid`) for a
//! half turn about it; a line (`c4`) mirrors as before, and older designs
//! read as they were. A centre that is one of the two points, or a curve
//! other than a line, is refused; points merged across the centre become a
//! Coincident.

use serde_json::json;

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::{Constraint, ConstraintKind, ConstraintUid, EntityKind, Ref};

fn line(edit: &mut SketchEdit, a: P2, b: P2) -> (EntityUid, EntityUid, EntityUid) {
    let (start, end) = (edit.add_point(a), edit.add_point(b));
    let line = edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    (line, start, end)
}

fn fixed_point(edit: &mut SketchEdit, at: P2) -> EntityUid {
    let p = edit.add_point(at);
    edit.def.entity_mut(p).unwrap().fixed = true;
    p
}

fn solved_at(edit: &SketchEdit, p: EntityUid) -> P2 {
    edit.solved().unwrap().points[&p]
}

fn kind_of(edit: &SketchEdit, k: ConstraintUid) -> ConstraintKind {
    let c = edit.def.constraints.iter().find(|c| c.id == k);
    c.expect("the constraint stays").kind.clone()
}

fn opposite(a: P2, b: P2, centre: P2) -> bool {
    dist([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], centre) <= 1e-7
}

fn symmetric(a: Ref, b: Ref, axis: Ref) -> ConstraintKind {
    ConstraintKind::Symmetric {
        a,
        b,
        axis,
        radii: true,
        centres: true,
    }
}

#[test]
fn a_point_or_a_midpoint_is_read_and_written_as_the_centre() {
    for value in [
        json!({"type": "symmetric", "a": "p3", "b": "p4", "axis": "p1"}),
        json!({"type": "symmetric", "a": "c5", "b": "c6", "axis": "p1"}),
        json!({"type": "symmetric", "a": "p3", "b": "p4", "axis": "c9:mid"}),
        json!({"type": "symmetric", "a": "c5", "b": "c6", "axis": "c9"}),
    ] {
        let k: ConstraintKind = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&k).unwrap(), value, "written as read");
    }
    // An older design's line.
    let old: ConstraintKind =
        serde_json::from_value(json!({"type": "symmetric", "a": "p3", "b": "p4", "axis": "c9"}))
            .unwrap();
    assert_eq!(
        old,
        symmetric(
            Ref::Point(EntityUid(3)),
            Ref::Point(EntityUid(4)),
            Ref::Curve(EntityUid(9))
        )
    );
}

#[test]
fn points_and_lines_turn_about_a_point_and_a_line_s_midpoint() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let centre = fixed_point(&mut edit, [2.0, 3.0]);
    let a = fixed_point(&mut edit, [10.0, 4.0]);
    let b = edit.add_point([-5.0, 1.0]);
    edit.add_constraint(symmetric(Ref::Point(a), Ref::Point(b), Ref::Point(centre)));
    edit.def.check_definition().unwrap();
    assert!(opposite(
        solved_at(&edit, a),
        solved_at(&edit, b),
        [2.0, 3.0]
    ));
    assert_eq!(edit.solved().unwrap().status.dof, 0);

    // Two lines about the midpoint of a third, fixed one.
    let (base, _, _) = line(&mut edit, [20.0, 0.0], [40.0, 10.0]);
    let ends: Vec<EntityUid> = edit.def.entity(base).unwrap().kind.points();
    for p in ends {
        edit.def.entity_mut(p).unwrap().fixed = true;
    }
    let (la, a1, a2) = line(&mut edit, [32.0, 6.0], [36.0, 12.0]);
    let (lb, b1, b2) = line(&mut edit, [28.5, 4.2], [24.0, -1.5]);
    for p in [a1, a2] {
        edit.def.entity_mut(p).unwrap().fixed = true;
    }
    edit.add_constraint(symmetric(Ref::Curve(la), Ref::Curve(lb), Ref::Mid(base)));
    edit.def.check_definition().unwrap();
    let solved = edit.solved().unwrap();
    assert_eq!(solved.status.dof, 0);
    assert!(solved.status.redundant.is_empty());
    // The ends nearest after the half turn pair up: start with start.
    assert!(opposite(
        solved.points[&a1],
        solved.points[&b1],
        [30.0, 5.0]
    ));
    assert!(opposite(
        solved.points[&a2],
        solved.points[&b2],
        [30.0, 5.0]
    ));
}

#[test]
fn a_centre_is_a_point_apart_from_the_two_and_not_another_curve() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let p = edit.add_point([1.0, 1.0]);
    let q = edit.add_point([-1.0, -1.0]);
    let centre = edit.add_point([0.0, 0.0]);
    let circle = edit.add_curve(EntityKind::Circle {
        center: centre,
        radius: 5.0,
        start: 0.0,
    });
    let with = |kind: ConstraintKind| {
        let mut def = edit.def.clone();
        def.constraints
            .push(Constraint::new(ConstraintUid(90), kind));
        def.check_definition()
    };
    assert!(with(symmetric(Ref::Point(p), Ref::Point(q), Ref::Point(centre))).is_ok());
    let error = with(symmetric(Ref::Point(p), Ref::Point(q), Ref::Curve(circle))).unwrap_err();
    assert!(error.contains("expected line"), "{error}");
    let error = with(symmetric(Ref::Point(p), Ref::Point(q), Ref::Point(q))).unwrap_err();
    assert!(error.contains("constrained to itself"), "{error}");
}

#[test]
fn points_merged_across_the_centre_become_a_coincident() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let centre = edit.add_point([0.0, 0.0]);
    let p = edit.add_point([3.0, 1.0]);
    let q = edit.add_point([-3.0, -1.0]);
    let k = edit.add_constraint(symmetric(Ref::Point(p), Ref::Point(q), Ref::Point(centre)));
    // The pair merged: the point is at the centre.
    edit.merge_points(p, q).unwrap();
    assert_eq!(
        kind_of(&edit, k),
        ConstraintKind::Coincident {
            point: Ref::Point(p),
            entity: Ref::Point(centre),
        }
    );
    // A point merged into the centre: its pair is there too.
    let r = edit.add_point([4.0, 2.0]);
    let s = edit.add_point([-4.0, -2.0]);
    let k = edit.add_constraint(symmetric(Ref::Point(r), Ref::Point(s), Ref::Point(centre)));
    edit.merge_points(centre, r).unwrap();
    assert_eq!(
        kind_of(&edit, k),
        ConstraintKind::Coincident {
            point: Ref::Point(centre),
            entity: Ref::Point(s),
        }
    );
}
