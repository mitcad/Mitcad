// SPDX-License-Identifier: MIT
//! Points held on a derived offset of a mixed chain, a line followed by a
//! spline (mitcad#2278): a line started at the offset's outer end gets a
//! point of its own held there, on the exact offset of the source line's
//! end; a point on the line's offset and one at the spline's offset end
//! stay on the exact offset as the source moves.

use super::*;
use crate::def::SketchDef;
use crate::edit::{PointInput, SketchEdit};
use crate::geometry::{P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::values::ValueInput;

/// A line from (0, 0) to (10, 0) and a fitted spline from there through
/// (20, 5) to (30, 0), offset 2 to the right of the chain (below the
/// line): the line, the spline, the line's start point and the offset's
/// results.
fn mixed(edit: &mut SketchEdit<'_>) -> (EntityUid, EntityUid, EntityUid, Vec<EntityUid>) {
    let a = edit.add_point([0.0, 0.0]);
    let b = edit.add_point([10.0, 0.0]);
    let c = edit.add_point([20.0, 5.0]);
    let e = edit.add_point([30.0, 0.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: a,
        end: b,
        centerline: false,
    });
    let spline = edit.add_curve(EntityKind::FittedSpline {
        points: vec![b, c, e],
        closed: false,
        tangents: Vec::new(),
    });
    let (_, results) = edit
        .offset(&[line, spline], &ValueInput::Number(2.0))
        .unwrap();
    assert!(edit.def.offsets[0].derived);
    (line, spline, a, results)
}

/// The exact offset by 2 to the right of a line from `a` to `b`, at `a`.
fn right_of(a: P2, b: P2) -> P2 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let n = dx.hypot(dy);
    [a[0] + 2.0 * dy / n, a[1] - 2.0 * dx / n]
}

#[test]
fn a_line_started_at_a_derived_offset_end_gets_a_point_held_there() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (line, _, a, results) = mixed(&mut edit);
    let Some(EntityKind::Line { start: corner, .. }) =
        edit.def.entity(results[0]).map(|e| e.kind.clone())
    else {
        panic!("the line's offset is a line");
    };
    let drawn = edit
        .add_line(
            PointInput::Existing(corner),
            PointInput::At([-6.0, -9.0]),
            false,
            false,
        )
        .unwrap();
    let Some(EntityKind::Line { start: own, .. }) = edit.def.entity(drawn).map(|e| e.kind.clone())
    else {
        panic!("a line");
    };
    assert_ne!(own, corner, "the computed point is not shared");
    assert!(edit.def.constraints.iter().any(|c| c.kind
        == ConstraintKind::Coincident {
            point: Ref::Point(own),
            entity: Ref::Point(corner),
        }));
    let solved = edit.solved().unwrap();
    assert!(dist(solved.points[&own], [0.0, -2.0]) < 1e-9);
    // The source line's start moves: the drawn line's start follows on
    // the exact offset.
    if let Some(EntityKind::Point { at }) = edit.def.entity_mut(a).map(|e| &mut e.kind) {
        *at = [0.0, 3.0];
    }
    let solved = edit.solved().unwrap();
    let Some(crate::geometry::Curve2::Line { a: s, b: t }) = solved.curves.get(&line).cloned()
    else {
        panic!("a line");
    };
    let want = right_of(s, t);
    assert!(dist(solved.points[&own], want) < 1e-7, "{want:?}");
    // The offset's own corner is where the point is held.
    assert!(dist(solved.points[&corner], want) < 1e-7);
    edit.finish().unwrap();
}
