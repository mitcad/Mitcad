// SPDX-License-Identifier: MIT
//! Trim and Break of an offset's source circle at the point where the
//! offset's helper line meets it (mitcad#5704, cloud report #2190): a
//! circle of 10 mm across about a fixed centre, its 5 mm offset outward (a
//! circle of 20 mm across with its helper line level on the right, from
//! the inner circle to the outer one), and two level lines 2.5 mm above and
//! below the centre from the outer circle to the vertical through the
//! centre. Trim of the inner circle's short piece between the helper and
//! one of the level lines turned the circle into an arc that ends at the
//! helper's inner end; the solve's start then put that end across the
//! arc's middle, and the arc lost most of what the trim had kept. Now the
//! trim removes only the 30° piece, the helper stays on the right, the
//! outer circle stays an offset of 10 mm radius about the same centre, and
//! Break at the same places keeps both pieces with their ends in place.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist};
use crate::ids::FeatureUid;
use crate::modify::{BreakAt, BreakMode};
use crate::parameters::Parameters;
use crate::solve::Solved;
use crate::values::ValueInput;
use std::f64::consts::{PI, TAU};

/// The inner circle's radius, the offset's distance and how far the level
/// lines run above and below the centre.
const RADIUS: f64 = 5.0;
const DISTANCE: f64 = 5.0;
const HEIGHT: f64 = 2.5;

/// How near (millimetres) a solved point is to where it belongs.
const NEAR: f64 = 1e-6;

struct Case {
    circle: EntityUid,
    outer: EntityUid,
    helper: EntityUid,
    /// The helper's ends: on the inner circle and on the outer one.
    inner_end: EntityUid,
    outer_end: EntityUid,
}

/// The sketch of the report (its axes and dimensions as fixed points): the
/// inner circle with its diameter, its offset outward, and the two level
/// lines from the outer circle to the vertical through the centre.
fn sketch(edit: &mut SketchEdit) -> Case {
    let centre = edit.add_point([0.0, 0.0]);
    edit.set_fixed(&[Ref::Point(centre)], true).unwrap();
    let circle = edit.add_curve(EntityKind::Circle {
        center: centre,
        radius: RADIUS,
        start: 0.0,
    });
    edit.add_dimension(
        DimensionKind::Diameter { curve: circle },
        Some(&ValueInput::Number(2.0 * RADIUS)),
        false,
        None,
    )
    .unwrap();
    let (_, made) = edit
        .offset_cornered_keeping(&[circle], &ValueInput::Number(DISTANCE), false, true)
        .unwrap();
    let outer = made[0];
    let helper = edit.def.offsets[0].helpers[0];
    let (inner_end, outer_end) = edit.def.entity(helper).unwrap().kind.ends().unwrap();
    let r = RADIUS + DISTANCE;
    for y in [HEIGHT, -HEIGHT] {
        let a = edit.add_point([(r * r - y * y).sqrt(), y]);
        let b = edit.add_point([0.0, y]);
        edit.set_fixed(&[Ref::Point(b)], true).unwrap();
        let line = edit.add_curve(EntityKind::Line {
            start: a,
            end: b,
            centerline: false,
        });
        edit.add_constraint(ConstraintKind::Horizontal { line });
        edit.add_constraint(ConstraintKind::Coincident {
            point: Ref::Point(a),
            entity: Ref::Curve(outer),
        });
    }
    Case {
        circle,
        outer,
        helper,
        inner_end,
        outer_end,
    }
}

fn solves(edit: &SketchEdit) -> Solved {
    let s = edit.solved().unwrap();
    assert!(s.status.conflicts.is_empty(), "{:?}", s.status);
    assert!(s.status.degenerate.is_empty(), "{:?}", s.status);
    s
}

/// Where the inner circle's crossing with a level line is, `y` above the
/// centre on its right.
fn crossing(y: f64) -> P2 {
    [(RADIUS * RADIUS - y * y).sqrt(), y]
}

/// A place on the inner circle at `degrees`.
fn on_circle(degrees: f64) -> P2 {
    let t = degrees.to_radians();
    [RADIUS * t.cos(), RADIUS * t.sin()]
}

/// The arc `id` as solved: its start and end and how far it turns
/// counter-clockwise from its start.
fn arc(s: &Solved, id: EntityUid) -> (P2, P2, f64, f64) {
    let curve = &s.curves[&id];
    let Curve2::Arc {
        center,
        radius,
        start,
        end,
    } = *curve
    else {
        panic!("c{} is {curve:?}", id.0);
    };
    assert!(dist(center, [0.0, 0.0]) <= NEAR, "{curve:?}");
    assert!((radius - RADIUS).abs() <= NEAR, "{curve:?}");
    let (a, b) = curve.ends().unwrap();
    (a, b, start, (end - start).rem_euclid(TAU))
}

/// Whether the arc starting at the angle `from` and turning `span` passes
/// through the angle `at`.
fn passes(from: f64, span: f64, at: f64) -> bool {
    (at - from).rem_euclid(TAU) < span
}

/// The offset is still there, its outer circle 10 mm round the same
/// centre, the helper level on the right from the inner circle to the
/// outer one, the level lines where they were.
fn check_offset(edit: &SketchEdit, case: &Case, s: &Solved) {
    assert_eq!(edit.def.offsets.len(), 1, "{:?}", edit.def.offsets);
    let offset = &edit.def.offsets[0];
    assert_eq!(offset.curves, vec![case.circle], "{offset:?}");
    assert_eq!(offset.results, vec![case.outer], "{offset:?}");
    assert_eq!(offset.helpers, vec![case.helper], "{offset:?}");
    let Curve2::Circle { center, radius, .. } = s.curves[&case.outer] else {
        panic!("the outer circle is {:?}", s.curves[&case.outer]);
    };
    assert!(dist(center, [0.0, 0.0]) <= NEAR, "{center:?}");
    assert!((radius - (RADIUS + DISTANCE)).abs() <= NEAR, "{radius}");
    let inner = s.points[&case.inner_end];
    let outer = s.points[&case.outer_end];
    assert!(
        dist(inner, [RADIUS, 0.0]) <= NEAR,
        "helper's inner end at {inner:?}"
    );
    assert!(
        dist(outer, [RADIUS + DISTANCE, 0.0]) <= NEAR,
        "helper's outer end at {outer:?}"
    );
    for (id, curve) in &s.curves {
        if let Curve2::Line { a, b } = curve
            && *id != case.helper
        {
            assert!(
                (a[1] - b[1]).abs() <= NEAR && (a[1].abs() - HEIGHT).abs() <= NEAR,
                "c{} runs from {a:?} to {b:?}",
                id.0
            );
        }
    }
}

/// Solving again from the stored result keeps every point where it is.
fn check_solves_again(edit: &mut SketchEdit, s: &Solved) {
    s.store(&mut edit.def.entities);
    let again = solves(edit);
    for (p, was) in &s.points {
        let now = again.points[p];
        assert!(
            dist(now, *was) <= NEAR,
            "p{} moved from {was:?} to {now:?}",
            p.0
        );
    }
}

#[test]
fn trim_below_the_helper_removes_only_the_picked_piece() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let case = sketch(&mut edit);
    let before = solves(&edit);
    check_offset(&edit, &case, &before);

    // The short piece between the helper and the lower level line.
    edit.trim(case.circle, on_circle(-15.0)).unwrap();
    let s = solves(&edit);
    let kind = &edit.def.entity(case.circle).unwrap().kind;
    let EntityKind::Arc { start, .. } = *kind else {
        panic!("the trimmed circle is {kind:?}");
    };
    assert_eq!(start, case.inner_end, "{kind:?}");
    // Counter-clockwise from the helper round the top and the left to the
    // lower line: all but the 30° picked.
    let (a, b, from, span) = arc(&s, case.circle);
    assert!(dist(a, [RADIUS, 0.0]) <= NEAR, "the arc starts at {a:?}");
    assert!(dist(b, crossing(-HEIGHT)) <= NEAR, "the arc ends at {b:?}");
    assert!(
        (span - 11.0 * PI / 6.0).abs() <= 1e-6,
        "the arc turns {span}"
    );
    for at in [PI / 2.0, PI, 1.5 * PI] {
        assert!(passes(from, span, at), "the arc misses {at}");
    }
    assert!(!passes(from, span, (-15.0f64).to_radians()));
    check_offset(&edit, &case, &s);
    check_solves_again(&mut edit, &s);
}

#[test]
fn trim_above_the_helper_removes_only_the_picked_piece() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let case = sketch(&mut edit);

    // The short piece between the upper level line and the helper.
    edit.trim(case.circle, on_circle(15.0)).unwrap();
    let s = solves(&edit);
    let kind = &edit.def.entity(case.circle).unwrap().kind;
    let EntityKind::Arc { end, .. } = *kind else {
        panic!("the trimmed circle is {kind:?}");
    };
    assert_eq!(end, case.inner_end, "{kind:?}");
    let (a, b, from, span) = arc(&s, case.circle);
    assert!(dist(a, crossing(HEIGHT)) <= NEAR, "the arc starts at {a:?}");
    assert!(dist(b, [RADIUS, 0.0]) <= NEAR, "the arc ends at {b:?}");
    assert!(
        (span - 11.0 * PI / 6.0).abs() <= 1e-6,
        "the arc turns {span}"
    );
    for at in [PI / 2.0, PI, 1.5 * PI] {
        assert!(passes(from, span, at), "the arc misses {at}");
    }
    assert!(!passes(from, span, 15.0f64.to_radians()));
    check_offset(&edit, &case, &s);
    check_solves_again(&mut edit, &s);
}

#[test]
fn break_at_the_helper_keeps_both_pieces_in_place() {
    for (degrees, height) in [(-15.0f64, -HEIGHT), (15.0, HEIGHT)] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let case = sketch(&mut edit);
        let pieces = edit
            .break_curve(
                case.circle,
                BreakAt::At(on_circle(degrees)),
                BreakMode::Crossings,
            )
            .unwrap();
        assert_eq!(pieces.len(), 2, "{degrees}°: {pieces:?}");
        assert_eq!(pieces[0], case.circle, "{degrees}°: {pieces:?}");
        let s = solves(&edit);
        // Both pieces end at the helper's inner end and at the crossing
        // with the level line; together they make the whole circle, the
        // one around the pick 30°.
        let (rest_a, rest_b, _, rest_span) = arc(&s, pieces[0]);
        let (short_a, short_b, short_from, short_span) = arc(&s, pieces[1]);
        let (helper_end, line_end) = ([RADIUS, 0.0], crossing(height));
        let rest_ends = if degrees < 0.0 {
            (helper_end, line_end)
        } else {
            (line_end, helper_end)
        };
        assert!(
            dist(rest_a, rest_ends.0) <= NEAR && dist(rest_b, rest_ends.1) <= NEAR,
            "{degrees}°: the rest runs from {rest_a:?} to {rest_b:?}"
        );
        assert!(
            dist(short_a, rest_ends.1) <= NEAR && dist(short_b, rest_ends.0) <= NEAR,
            "{degrees}°: the short piece runs from {short_a:?} to {short_b:?}"
        );
        assert!((short_span - PI / 6.0).abs() <= 1e-6, "{short_span}");
        assert!((rest_span + short_span - TAU).abs() <= 1e-6, "{rest_span}");
        assert!(passes(short_from, short_span, degrees.to_radians()));
        let kinds: Vec<(EntityUid, EntityUid)> = pieces
            .iter()
            .map(|p| edit.def.entity(*p).unwrap().kind.ends().unwrap())
            .collect();
        assert!(
            kinds
                .iter()
                .all(|(a, b)| *a == case.inner_end || *b == case.inner_end),
            "{degrees}°: {kinds:?}"
        );
        check_offset(&edit, &case, &s);
        check_solves_again(&mut edit, &s);
    }
}

/// An offset of an arc whose helper is not at an end of it keeps its
/// helper across the arc's middle as before.
#[test]
fn an_ordinary_arc_offset_keeps_its_helper_at_the_middle() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let centre = edit.add_point([0.0, 0.0]);
    edit.set_fixed(&[Ref::Point(centre)], true).unwrap();
    let start = edit.add_point(on_circle(0.0));
    let end = edit.add_point(on_circle(90.0));
    let source = edit.add_curve(EntityKind::Arc {
        center: centre,
        start,
        end,
    });
    edit.offset(&[source], &ValueInput::Number(DISTANCE))
        .unwrap();
    let helper = edit.def.offsets[0].helpers[0];
    let (inner, _) = edit.def.entity(helper).unwrap().kind.ends().unwrap();
    let s = solves(&edit);
    let at = s.points[&inner];
    assert!(
        dist(at, on_circle(45.0)) <= NEAR,
        "the helper's inner end at {at:?}"
    );
}
