// SPDX-License-Identifier: MIT
//! Sketch Trim of a circle's cap cut off by a chord whose ends are held on
//! the circle (mitcad#2788): the click removes the cap between the chord's
//! ends, the rest of the circle becomes an arc ending at them, and the
//! chord and everything else stay where the sketch showed them, also when
//! the stored positions are not those shown (after a parameter change).

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::solve::Solved;

const RADIUS: f64 = 24.5;
/// How high above the centre the chord runs.
const CHORD: f64 = 14.0;

/// The sketch of the report: a circle about a fixed centre, a level chord
/// above the centre with both ends held on the circle, and a level
/// construction line from a fixed point inside out past the circle's
/// right side, with a point held on both. `stored` gives the stored
/// positions of the chord's left and right ends and of that point, which
/// need not be on the circle.
struct Case {
    circle: EntityUid,
    chord: EntityUid,
    left: EntityUid,
    right: EntityUid,
    on_line: EntityUid,
}

fn sketch(edit: &mut SketchEdit, stored: [P2; 3]) -> Case {
    let centre = edit.add_point([0.0, 0.0]);
    edit.set_fixed(&[Ref::Point(centre)], true).unwrap();
    let circle = edit.add_curve(EntityKind::Circle {
        center: centre,
        radius: RADIUS,
        start: 0.0,
    });
    let left = edit.add_point(stored[0]);
    let right = edit.add_point(stored[1]);
    let chord = edit.add_curve(EntityKind::Line {
        start: left,
        end: right,
        centerline: false,
    });
    edit.add_constraint(ConstraintKind::Horizontal { line: chord });
    for end in [left, right] {
        edit.add_constraint(ConstraintKind::Coincident {
            point: Ref::Point(end),
            entity: Ref::Curve(circle),
        });
    }
    let inner = edit.add_point([5.0, 0.0]);
    edit.set_fixed(&[Ref::Point(inner)], true).unwrap();
    let outer = edit.add_point([RADIUS + 4.0, 0.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: inner,
        end: outer,
        centerline: false,
    });
    edit.set_construction(&[line], true).unwrap();
    edit.add_constraint(ConstraintKind::Horizontal { line });
    let on_line = edit.add_point(stored[2]);
    for on in [line, circle] {
        edit.add_constraint(ConstraintKind::Coincident {
            point: Ref::Point(on_line),
            entity: Ref::Curve(on),
        });
    }
    Case {
        circle,
        chord,
        left,
        right,
        on_line,
    }
}

/// Where the chord's ends lie on the circle.
fn chord_ends() -> (P2, P2) {
    let x = (RADIUS * RADIUS - CHORD * CHORD).sqrt();
    ([-x, CHORD], [x, CHORD])
}

fn point(solved: &Solved, p: EntityUid) -> P2 {
    solved.points[&p]
}

/// Checks the trimmed sketch against the one before: the circle an arc
/// from the chord's left end round below to its right end, on the circle
/// as it was; the chord as it was; every point where it was.
fn check_trimmed(edit: &SketchEdit, case: &Case, before: &Solved) {
    let after = edit.solved().unwrap();
    assert!(after.status.conflicts.is_empty(), "{:?}", after.status);
    assert!(after.status.degenerate.is_empty(), "{:?}", after.status);
    // Every point that was there is where it was shown.
    for (p, was) in &before.points {
        let now = after.points.get(p).copied();
        assert!(
            now.is_some_and(|now| dist(now, *was) <= 1e-6),
            "p{} moved from {was:?} to {now:?}",
            p.0
        );
    }
    // The circle is an arc ending at the chord's ends, the chord's left
    // end its start (counter-clockwise from there round below).
    let kind = &edit.def.entity(case.circle).unwrap().kind;
    let EntityKind::Arc { start, end, .. } = *kind else {
        panic!("the trimmed circle is {kind:?}");
    };
    assert_eq!((start, end), (case.left, case.right), "{kind:?}");
    // The chord stays, between the same points.
    let chord = &edit.def.entity(case.chord).unwrap().kind;
    assert_eq!(chord.ends(), Some((case.left, case.right)), "{chord:?}");
    let Curve2::Circle { radius, .. } = before.curves[&case.circle] else {
        panic!("not a circle before the trim");
    };
    let arc = &after.curves[&case.circle];
    let Curve2::Arc { radius: r, .. } = *arc else {
        panic!("the trimmed circle solves as {arc:?}");
    };
    assert!((r - radius).abs() <= 1e-6, "radius {r}, was {radius}");
    // The lower part and the right side stay, the cap is gone.
    for kept in [[0.0, -radius], [radius, 0.0], [-radius, 0.0]] {
        assert!(arc.closest(kept).1 <= 1e-6, "{kept:?} is off {arc:?}");
    }
    assert!(arc.closest([0.0, radius]).1 > 1.0, "the cap stays: {arc:?}");
    let (a, b) = after.curves[&case.chord].ends().unwrap();
    let (left, right) = (point(before, case.left), point(before, case.right));
    assert!(
        dist(a, left) <= 1e-6 && dist(b, right) <= 1e-6,
        "{a:?} {b:?}"
    );
}

#[test]
fn a_click_on_the_cap_removes_it_and_keeps_the_chord() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (left, right) = chord_ends();
    let case = sketch(&mut edit, [left, right, [RADIUS, 0.0]]);
    let before = edit.solved().unwrap();
    assert!(dist(point(&before, case.left), left) <= 1e-9);
    assert!(dist(point(&before, case.on_line), [RADIUS, 0.0]) <= 1e-9);
    // Halfway along the cap.
    edit.trim(case.circle, [0.0, RADIUS]).unwrap();
    check_trimmed(&edit, &case, &before);
}

#[test]
fn the_trim_keeps_the_sketch_where_it_is_shown_not_where_it_is_stored() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // Stored apart from where the sketch solves, as after a parameter
    // change: the chord's left end inside the circle, the right one and
    // the point on the construction line a little off it.
    let case = sketch(&mut edit, [[-12.0, 6.0], [21.0, 13.5], [24.0, 0.5]]);
    let before = edit.solved().unwrap();
    assert!(
        point(&before, case.left)[0] < -10.0,
        "{:?}",
        point(&before, case.left)
    );
    let Curve2::Circle { radius, .. } = before.curves[&case.circle] else {
        panic!("not a circle");
    };
    // Halfway along the cap as shown.
    edit.trim(case.circle, [0.0, radius]).unwrap();
    check_trimmed(&edit, &case, &before);
}
