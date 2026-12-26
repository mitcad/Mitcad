// SPDX-License-Identifier: MIT
//! Constraints and dimensions between two tangent handles of one Fit Point
//! Spline when points merge (mitcad#6584, found with GitHub
//! mitcad/Mitcad#1920): which handles are one item named twice, the
//! relation kept by a merge and by Clean Up, and dropped with a handle the
//! spline no longer has (its two ends joined, a duplicate that ran the
//! other way).

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, norm};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::repair::{CleanUpOptions, JoinOptions};
use crate::spline_handles::{HandleRef, HandleTo, handle_vector};
use crate::spline_tangents::HandleSide::{self, After, Before};

fn handle(curve: EntityUid, point: EntityUid, side: HandleSide) -> HandleRef {
    HandleRef { curve, point, side }
}

/// Equal between two handles, read from its file form: that is the same
/// whether the second slot takes only a handle or also a line
/// (mitcad#6707).
fn equal(a: HandleRef, b: HandleRef) -> ConstraintKind {
    serde_json::from_value(serde_json::json!({"type": "handle_equal", "a": a, "b": b})).unwrap()
}

/// Equal, Parallel and Perpendicular between two handles.
fn relations(a: HandleRef, b: HandleRef) -> [ConstraintKind; 3] {
    let to = HandleTo::Handle(b);
    [
        equal(a, b),
        ConstraintKind::HandleParallel { handle: a, to },
        ConstraintKind::HandlePerpendicular { handle: a, to },
    ]
}

/// Whether each relation between two handles, and the angle between them,
/// names one item twice; the same for all.
fn twice(a: HandleRef, b: HandleRef) -> bool {
    let angle = DimensionKind::HandleAngle {
        handle: a,
        to: HandleTo::Handle(b),
        reverse: false,
    }
    .names_twice();
    for kind in relations(a, b) {
        assert_eq!(kind.names_twice(), angle, "{kind:?}");
    }
    angle
}

/// An open fit point spline through `places`: it and its points.
fn spline(edit: &mut SketchEdit<'_>, places: &[P2]) -> (EntityUid, Vec<EntityUid>) {
    let points: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
    let id = edit.add_curve(EntityKind::FittedSpline {
        points: points.clone(),
        closed: false,
        tangents: Vec::new(),
    });
    (id, points)
}

fn line(edit: &mut SketchEdit<'_>, a: P2, b: P2) -> (EntityUid, EntityUid) {
    let (start, end) = (edit.add_point(a), edit.add_point(b));
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    (start, end)
}

fn kinds(edit: &SketchEdit<'_>) -> Vec<ConstraintKind> {
    edit.def
        .constraints
        .iter()
        .map(|c| c.kind.clone())
        .collect()
}

#[test]
fn two_handles_of_one_spline_are_not_one_item_twice() {
    let u = EntityUid;
    let (c, d) = (u(9), u(19));
    // The two ends' handles, and two next to each other.
    assert!(!twice(handle(c, u(1), After), handle(c, u(4), Before)));
    assert!(!twice(handle(c, u(1), After), handle(c, u(2), After)));
    // Two splines that share the fit point they meet at.
    assert!(!twice(handle(c, u(4), Before), handle(d, u(4), After)));
    // One handle twice, and the two sides of one fit point, which share
    // its tangent.
    assert!(twice(handle(c, u(2), After), handle(c, u(2), After)));
    assert!(twice(handle(c, u(2), Before), handle(c, u(2), After)));
    // One handle, alone or with a line.
    let h = handle(c, u(2), After);
    assert!(!ConstraintKind::HandleHorizontal { handle: h }.names_twice());
    assert!(!DimensionKind::HandleLength { handle: h }.names_twice());
    assert!(
        !ConstraintKind::HandleParallel {
            handle: h,
            to: HandleTo::Line(u(12)),
        }
        .names_twice()
    );
}

#[test]
fn a_merge_keeps_the_relation_of_the_handles_where_two_splines_meet() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &[[0.0, 0.0], [10.0, 10.0], [20.0, 0.0]]);
    let (d, q) = spline(&mut edit, &[[20.0, 0.0], [30.0, -12.0], [45.0, 0.0]]);
    edit.add_constraint(ConstraintKind::HandleParallel {
        handle: handle(c, p[2], Before),
        to: HandleTo::Handle(handle(d, q[0], After)),
    });
    edit.merge_points(p[2], q[0]).unwrap();
    assert_eq!(
        kinds(&edit),
        [ConstraintKind::HandleParallel {
            handle: handle(c, p[2], Before),
            to: HandleTo::Handle(handle(d, p[2], After)),
        }]
    );
    edit.def.check_definition().unwrap();
}

#[test]
fn clean_up_keeps_equal_handles_of_one_spline() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(
        &mut edit,
        &[[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [34.0, 6.0]],
    );
    // A line's end 0.03 mm from the spline's, and a line drawn twice: Join
    // Open Ends and Remove Duplicates both look at every constraint.
    line(&mut edit, [34.03, 6.0], [50.0, 6.0]);
    line(&mut edit, [0.0, 40.0], [10.0, 40.0]);
    line(&mut edit, [0.0, 40.0], [10.0, 40.0]);
    let (a, b) = (handle(c, p[0], After), handle(c, p[3], Before));
    let relation = equal(a, b);
    edit.add_constraint(relation.clone());
    let cleaned = edit.clean_up(None, &CleanUpOptions::default()).unwrap();
    assert_eq!(cleaned.duplicates.len(), 1, "{cleaned:?}");
    assert_eq!(cleaned.joined.joined.len(), 1, "{cleaned:?}");
    assert_eq!(kinds(&edit), [relation]);
    let solved = edit.solved().unwrap();
    let length = |h: HandleRef| norm(handle_vector(&solved.fit_handles, h).unwrap());
    assert!((length(a) - length(b)).abs() < 1e-6);
    edit.finish().unwrap();
}

#[test]
fn a_joined_or_reversed_end_drops_only_the_relations_of_its_lost_handle() {
    // The spline's own two ends joined: it starts and ends at one point,
    // which has no handle before the start.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let places = [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [0.03, 0.0]];
    let (c, p) = spline(&mut edit, &places);
    let inner = ConstraintKind::HandleParallel {
        handle: handle(c, p[1], After),
        to: HandleTo::Handle(handle(c, p[2], After)),
    };
    edit.add_constraint(inner.clone());
    for kind in relations(handle(c, p[1], After), handle(c, p[3], Before)) {
        edit.add_constraint(kind);
    }
    let joined = edit.join_open_ends(None, &JoinOptions::default()).unwrap();
    assert_eq!(joined.joined.len(), 1, "{joined:?}");
    assert_eq!(kinds(&edit), [inner]);
    edit.def.check_definition().unwrap();

    // A spline drawn again from its end to its start goes into the first:
    // its start handle is after the kept one's end.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let mut places = [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [34.0, 6.0]];
    let (kept, p) = spline(&mut edit, &places);
    places.reverse();
    let (again, q) = spline(&mut edit, &places);
    let relation = |curve: EntityUid, a: EntityUid, b: EntityUid| ConstraintKind::HandleParallel {
        handle: handle(curve, a, After),
        to: HandleTo::Handle(handle(curve, b, After)),
    };
    edit.add_constraint(relation(again, q[1], q[2]));
    edit.add_constraint(relation(again, q[0], q[1]));
    let removed = edit.remove_duplicates(None, false).unwrap();
    assert_eq!(removed.len(), 1, "{removed:?}");
    assert_eq!(kinds(&edit), [relation(kept, p[2], p[1])]);
    edit.def.check_definition().unwrap();
}
