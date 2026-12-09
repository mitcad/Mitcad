// SPDX-License-Identifier: MIT
//! Circles and arcs tangent to derived offsets (mitcad#3847): a Tangent of
//! a circle or an arc of the sketch with a curve an offset of a spline or an
//! ellipse computes holds the circle's centre on the exact offset of the
//! source by the distance plus or minus its radius, on the side the circle
//! is on and where it is nearest the curve, within the part of the source
//! the curve shows; other curves and round corners are refused in words.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::values::ValueInput;

/// A fitted spline through `points` and its offset by `distance` (to its
/// right; to its left when negative): the spline, its fit points and the
/// offset's first result.
fn spline_offset(
    edit: &mut SketchEdit<'_>,
    points: &[P2],
    distance: f64,
) -> (EntityUid, Vec<EntityUid>, EntityUid) {
    let fit: Vec<EntityUid> = points.iter().map(|p| edit.add_point(*p)).collect();
    let spline = edit.add_curve(EntityKind::FittedSpline {
        points: fit.clone(),
        closed: false,
        tangents: Vec::new(),
    });
    let (_, results) = edit
        .offset(&[spline], &ValueInput::Number(distance))
        .unwrap();
    assert!(edit.def.offsets[0].derived);
    (spline, fit, results[0])
}

const GENTLE: [P2; 4] = [[0.0, 0.0], [10.0, 6.0], [20.0, 4.0], [30.0, 10.0]];

/// A circle of `radius` about `at`: the circle and its centre.
fn circle(edit: &mut SketchEdit<'_>, at: P2, radius: f64) -> (EntityUid, EntityUid) {
    let center = edit.add_point(at);
    let c = edit.add_curve(EntityKind::Circle {
        center,
        radius,
        start: 0.0,
    });
    (c, center)
}

/// The place `along` from the source curve `source`, at the share `share`
/// of its domain, on the side its offset's curve `result` is.
fn beside(
    edit: &SketchEdit<'_>,
    source: EntityUid,
    result: EntityUid,
    share: f64,
    along: f64,
) -> P2 {
    let solved = edit.solved().unwrap();
    let curve = &solved.curves[&source];
    let (lo, hi) = curve.domain();
    let on = curve.point(lo + share * (hi - lo));
    let (t, _) = solved.curves[&result].closest(on);
    let out = solved.curves[&result].point(t);
    let gap = dist(out, on);
    [
        on[0] + (out[0] - on[0]) * along / gap,
        on[1] + (out[1] - on[1]) * along / gap,
    ]
}

/// The solved radius of a circle or an arc.
fn radius_of(curve: &Curve2) -> f64 {
    match curve {
        Curve2::Circle { radius, .. } | Curve2::Arc { radius, .. } => *radius,
        other => panic!("a circle or an arc, got {other:?}"),
    }
}

/// The circle (or arc) `circle` about `center` touches the offset by
/// `distance` of `source` (its curve `result`) on `side`: 1 beyond the
/// offset, -1 between it and the source. Its centre is at `distance + side
/// r` from the source exactly and at `r` from the offset's fitted curve.
/// Returns the centre.
fn assert_touches(
    edit: &SketchEdit<'_>,
    source: EntityUid,
    result: EntityUid,
    circle: EntityUid,
    center: EntityUid,
    distance: f64,
    side: f64,
) -> P2 {
    let solved = edit.solved().unwrap();
    let c = solved.points[&center];
    let r = radius_of(&solved.curves[&circle]);
    let from_source = solved.curves[&source].closest(c).1;
    assert!(
        (from_source - (distance + side * r)).abs() < 1e-6,
        "{c:?} (radius {r}) is {from_source} from the source"
    );
    let from_offset = solved.curves[&result].closest(c).1;
    assert!(
        (from_offset - r).abs() < 2e-4,
        "{c:?} (radius {r}) is {from_offset} from the offset's curve"
    );
    c
}

fn moved(edit: &mut SketchEdit<'_>, point: EntityUid, to: P2) {
    if let Some(EntityKind::Point { at }) = edit.def.entity_mut(point).map(|e| &mut e.kind) {
        *at = to;
    }
}

#[test]
fn a_circle_touches_a_spline_offset_from_either_side_and_follows_the_spline() {
    // Beyond the offset (5.5 from the spline, the offset at 3), and between
    // the spline and its offset (1.4 from the spline).
    for (from_source, side) in [(5.5, 1.0), (1.4, -1.0)] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let (spline, fit, result) = spline_offset(&mut edit, &GENTLE, 3.0);
        let start = beside(&edit, spline, result, 0.45, from_source);
        let (c, center) = circle(&mut edit, start, 1.0);
        let free = edit.solved().unwrap().status.dof;
        edit.add_constraint(ConstraintKind::tangent(c, result));
        let at = assert_touches(&edit, spline, result, c, center, 3.0, side);
        // The contact nearest where the circle was: it moved only across.
        assert!(dist(at, start) < 2.0, "{at:?} from {start:?}");
        // The circle slides along the offset and changes its radius: one
        // degree of freedom less.
        assert_eq!(edit.solved().unwrap().status.dof, free - 1);
        // The spline changes its shape: the circle follows on its side.
        moved(&mut edit, fit[2], [20.0, 1.0]);
        assert_touches(&edit, spline, result, c, center, 3.0, side);
        edit.finish().unwrap();
    }
}

#[test]
fn circles_touch_a_wavy_offset_at_the_contact_nearest_each() {
    let wavy = [
        [0.0, 0.0],
        [10.0, 4.0],
        [20.0, -2.0],
        [30.0, 4.0],
        [40.0, 0.0],
    ];
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (spline, _, result) = spline_offset(&mut edit, &wavy, 1.0);
    // Two candidates on one curve: each circle touches where it is.
    let mut circles = Vec::new();
    for share in [0.2, 0.7] {
        let start = beside(&edit, spline, result, share, 2.0);
        let (c, center) = circle(&mut edit, start, 0.5);
        edit.add_constraint(ConstraintKind::tangent(result, c));
        circles.push((c, center, start));
    }
    let mut centres = Vec::new();
    for (c, center, start) in &circles {
        let at = assert_touches(&edit, spline, result, *c, *center, 1.0, 1.0);
        assert!(dist(at, *start) < 1.0, "{at:?} from {start:?}");
        centres.push(at);
    }
    assert!(dist(centres[0], centres[1]) > 10.0, "{centres:?}");
    edit.finish().unwrap();
}

#[test]
fn circles_touch_an_ellipse_offset_outward_and_inward() {
    // A 20 x 10 ellipse about the origin: its offset to the right is
    // outside, to the left inside.
    for (distance, start) in [(2.0, [0.0, 9.0]), (-1.5, [0.0, 1.5])] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let center = edit.add_point([0.0, 0.0]);
        let major = edit.add_point([10.0, 0.0]);
        let ellipse = edit.add_curve(EntityKind::Ellipse {
            center,
            major,
            minor_radius: 5.0,
        });
        let (_, results) = edit
            .offset(&[ellipse], &ValueInput::Number(distance))
            .unwrap();
        assert!(edit.def.offsets[0].derived);
        let (c, c_center) = circle(&mut edit, start, 1.0);
        edit.add_constraint(ConstraintKind::tangent(c, results[0]));
        // Beyond the offset from the ellipse either way.
        let at = assert_touches(&edit, ellipse, results[0], c, c_center, distance.abs(), 1.0);
        assert!(at[0].abs() < 1.0, "near the top: {at:?}");
        edit.finish().unwrap();
    }
}

/// A line from (0, 0) to (10, 0) and a fitted spline from there through
/// (20, 5) to (30, 0), offset 2 to the right of the chain (below the
/// line): the offset's results, the line's first.
fn mixed(edit: &mut SketchEdit<'_>) -> Vec<EntityUid> {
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
    results
}

#[test]
fn circles_and_arcs_touch_the_line_piece_of_a_mixed_offset_within_it() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let results = mixed(&mut edit);
    // Below the middle of the line's offset (at y = -2).
    let (inside, inside_center) = circle(&mut edit, [5.0, -5.0], 1.5);
    edit.add_constraint(ConstraintKind::tangent(inside, results[0]));
    // Before the offset's outer end: the contact stays at that end.
    let (before, before_center) = circle(&mut edit, [-6.0, -6.0], 1.0);
    edit.add_constraint(ConstraintKind::tangent(before, results[0]));
    // An arc below the line's offset, moved whole with its ends.
    let arc_center = edit.add_point([7.0, -7.0]);
    let arc_start = edit.add_point([9.0, -7.0]);
    let arc_end = edit.add_point([5.0, -7.0]);
    let arc = edit.add_curve(EntityKind::Arc {
        center: arc_center,
        start: arc_start,
        end: arc_end,
    });
    edit.add_constraint(ConstraintKind::tangent(results[0], arc));
    let solved = edit.solved().unwrap();
    let q = solved.points[&inside_center];
    let r = radius_of(&solved.curves[&inside]);
    assert!((q[1] + 2.0 + r).abs() < 1e-7, "{q:?} radius {r}");
    assert!((0.0..=10.0).contains(&q[0]), "{q:?}");
    let q = solved.points[&before_center];
    let r = radius_of(&solved.curves[&before]);
    assert!(q[0].abs() < 1e-7 && (q[1] + 2.0 + r).abs() < 1e-7, "{q:?}");
    let q = solved.points[&arc_center];
    let r = radius_of(&solved.curves[&arc]);
    assert!((q[1] + 2.0 + r).abs() < 1e-7, "{q:?} radius {r}");
    assert!((0.0..=10.0).contains(&q[0]), "{q:?}");
    for p in [arc_start, arc_end] {
        assert!((dist(solved.points[&p], q) - r).abs() < 1e-7);
    }
    edit.finish().unwrap();
}

#[test]
fn a_line_or_a_chosen_end_is_refused_in_words() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (_, _, result) = spline_offset(&mut edit, &GENTLE, 3.0);
    let a = edit.add_point([0.0, -10.0]);
    let b = edit.add_point([30.0, -10.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: a,
        end: b,
        centerline: false,
    });
    let id = edit.add_constraint(ConstraintKind::tangent(line, result));
    let error = edit.solved().map(|_| ()).unwrap_err().to_string();
    assert!(error.contains("only a circle or an arc"), "{error}");
    edit.def.constraints.retain(|c| c.id != id);
    // At a chosen end: a circle touches where it touches.
    let (c, center) = circle(&mut edit, [15.0, -6.0], 1.0);
    edit.add_constraint(ConstraintKind::Tangent {
        a: c,
        b: result,
        at: Some(center),
    });
    let error = edit.solved().map(|_| ()).unwrap_err().to_string();
    assert!(error.contains("not at a chosen end"), "{error}");
}
