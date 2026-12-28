// SPDX-License-Identifier: MIT
//! Curves tangent to each other at a shared end keep their regions
//! (mitcad#7298). In a reported sketch of a guitar neck and headstock two
//! splines leave each of two points in the same direction. The pieces were
//! sorted round a point by directions taken a billionth of the spline's
//! domain along it, where the faster spline had turned by more than the
//! 1e-9 rad within which directions are equal: the two were sorted the
//! wrong way round, the faces beside them ran together, and all nine pieces
//! of the headstock were dropped as bridges, with no open end to show.
//!
//! The same for every kind of tangent join: a line, an arc or a spline with
//! a spline, at the spline's end or at one of its inner knots; and for a
//! join a hair off tangent, whose curves cross back within the tolerance.
//! The areas are those of the exact curves' line integrals.

use super::*;
use crate::EntityUid;
use crate::geometry::{Nurbs, clamped_uniform_knots};

const O: P2 = [0.0, 0.0];

fn line(a: P2, b: P2) -> Curve2 {
    Curve2::Line { a, b }
}

fn spline(degree: usize, control: &[P2]) -> Curve2 {
    Curve2::Nurbs(Nurbs {
        degree,
        control: control.to_vec(),
        weights: Vec::new(),
        knots: clamped_uniform_knots(control.len(), degree),
    })
}

/// The arc about `center` from `start` counter-clockwise to `end`.
fn arc(center: P2, start: P2, end: P2) -> Curve2 {
    let angle = |p: P2| (p[1] - center[1]).atan2(p[0] - center[0]);
    Curve2::Arc {
        center,
        radius: dist(center, start),
        start: angle(start),
        end: crate::geometry::angle_after(angle(start), angle(end)),
    }
}

/// The curves as c1, c2, … in their order.
fn numbered(curves: &[Curve2]) -> Vec<RegionCurve> {
    (1..)
        .zip(curves)
        .map(|(id, c)| RegionCurve::new(EntityUid(id), c.clone()))
        .collect()
}

/// Each region's area and the curves of its outer loop, by area.
fn areas(regions: &[Region]) -> Vec<(f64, Vec<u32>)> {
    let mut found: Vec<(f64, Vec<u32>)> = regions
        .iter()
        .map(|r| {
            let mut curves: Vec<u32> = r.profile.loops[0]
                .segments
                .iter()
                .map(|s| s.key.curve.entity().expect("a sketch curve").0)
                .collect();
            curves.sort_unstable();
            curves.dedup();
            (r.area, curves)
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found
}

/// That `curves`, in their order and in the reverse one, bound regions of
/// the `expected` areas, with no open end and no loop lost.
fn bound(case: &str, curves: &[Curve2], expected: &[f64]) {
    let forward = numbered(curves);
    let mut backward = forward.clone();
    backward.reverse();
    for curves in [forward, backward] {
        let (found, layout) = regions_and_layout(&curves);
        let found = areas(&found);
        assert_eq!(found.len(), expected.len(), "{case}: {found:?}");
        for ((area, _), expected) in found.iter().zip(expected) {
            assert!((area - expected).abs() <= 1e-5, "{case}: {found:?}");
        }
        assert!(layout.open_ends().is_empty(), "{case}");
        assert!(layout.loop_breaks().is_empty(), "{case}");
    }
}

/// The reported sketch's profile curves with their numbers there, but its
/// six round holes.
fn reported() -> Vec<RegionCurve> {
    let (p6, p7) = (
        [484.9999999216743, 20.83499997715484],
        [484.99999992167426, -20.83500002284516],
    );
    let (p26, p27) = (
        [505.14677703869984, 20.541445743103722],
        [516.9999999216743, 36.83499997715484],
    );
    let (p30, p31) = (
        [519.8387249689088, -20.327372664526102],
        [527.4199999216743, -54.335000022845165],
    );
    let (p17, p18) = (
        [2.0195639425554277, 22.558604155369725],
        [8.361100366994899, 27.77999997715481],
    );
    let (p21, p22) = (
        [2.0195639425554273, -22.558604201060113],
        [8.361100366994899, -27.780000022845194],
    );
    let p39 = [655.6641895363144, -5.5588972076419605];
    let p41 = [647.7686854832725, -59.35689720764099];
    let p48 = [567.6814246232419, -42.376000022845126];
    let p53 = [620.4905947944458, -36.332775413918995];
    let p54 = [607.8819671557626, -28.343486907934736];
    let center = [647.6239676564386, -31.85727799662824];
    let (p76, p77) = (
        [149.92999992167424, 25.717230848731095],
        [149.92999992167424, -25.717230894421462],
    );
    [
        (5, line(p6, p7)),
        (
            10,
            arc([126.99999992167427, -2.2845158258841352e-08], p17, p21),
        ),
        (14, line(p6, p18)),
        (15, line(p7, p22)),
        (16, arc([8.26858574151137, 21.43067394645898], p18, p17)),
        (20, arc([8.26858574151137, -21.430673992149366], p21, p22)),
        (
            24,
            spline(3, &[p6, [495.0733884801871, 20.688222860129283], p26, p27]),
        ),
        (
            28,
            spline(3, &[p7, [502.41936244529154, -20.58118634368563], p30, p31]),
        ),
        (38, line(p27, p39)),
        (40, arc(center, p41, p39)),
        (43, arc(center, p53, p41)),
        (47, arc([490.9178870300001, 142.305778439923], p31, p48)),
        (50, arc([708.4335963827256, -381.0050186694137], p54, p48)),
        (52, arc([610.6239137537218, -37.960229020206434], p53, p54)),
        (75, line(p76, p77)),
        (
            78,
            spline(
                5,
                &[
                    p27,
                    p26,
                    [494.9017385745735, 11.000000000001002],
                    [488.9999999216743, 11.000000000001002],
                    [488.9999999216743, -10.999999999998996],
                    [498.26906759617725, -10.999999999998996],
                    p30,
                    p31,
                ],
            ),
        ),
    ]
    .into_iter()
    .map(|(id, curve)| RegionCurve::new(EntityUid(id), curve))
    .collect()
}

#[test]
fn the_reported_headstock_is_a_region_beside_the_necks() {
    let (found, layout) = regions_and_layout(&reported());
    let expected = [
        // Between the neck's end and the splines.
        (630.640941, vec![5, 24, 28, 78]),
        (7970.554114, vec![10, 14, 15, 16, 20, 75]),
        // The headstock.
        (9923.044425, vec![38, 40, 43, 47, 50, 52, 78]),
        (15598.255998, vec![5, 14, 15, 75]),
    ];
    let found = areas(&found);
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for ((area, curves), (expected, along)) in found.iter().zip(&expected) {
        assert!((area - expected).abs() <= 1e-3, "{found:?}");
        assert_eq!(curves, along, "{found:?}");
    }
    assert!(layout.open_ends().is_empty());
    assert!(layout.loop_breaks().is_empty());
}

/// A spline that bends much for the length of its first control segment,
/// along x at the origin: curvature 1/15 there.
fn bent() -> Curve2 {
    spline(3, &[O, [10.0, 0.0], [20.0, 10.0], [30.0, 40.0]])
}

/// `a` and `b`, which start at the origin, their far ends joined by a line,
/// and two lines from the origin round `b` to its end: three pieces at the
/// origin.
fn beside(a: Curve2, b: Curve2) -> Vec<Curve2> {
    let end = |c: &Curve2| c.ends().expect("an open curve").1;
    let (ea, eb) = (end(&a), end(&b));
    let back = [-30.0, -20.0];
    vec![a, b, line(ea, eb), line(O, back), line(back, eb)]
}

/// An arc of `radius` from the origin, along x turned by `turn`, bending
/// left through 0.4 rad.
fn arc_from_origin(radius: f64, turn: f64) -> Curve2 {
    let start = turn - std::f64::consts::FRAC_PI_2;
    Curve2::Arc {
        center: [-radius * turn.sin(), radius * turn.cos()],
        radius,
        start,
        end: start + 0.4,
    }
}

#[test]
fn a_spline_and_a_line_arc_or_spline_tangent_at_a_shared_end_keep_their_regions() {
    bound(
        "a line",
        &beside(bent(), line(O, [30.0, 0.0])),
        &[300.0, 375.0],
    );
    bound(
        "an arc that bends more",
        &beside(bent(), arc_from_origin(7.5, 0.0)),
        &[0.181642, 19.846486, 174.988636],
    );
    bound(
        "an arc that bends less",
        &beside(bent(), arc_from_origin(30.0, 0.0)),
        &[14.069257, 36.179059, 76.541204],
    );
    let slower = spline(3, &[O, [40.0, 0.0], [60.0, 144.0], [90.0, -30.0]]);
    bound(
        "a spline that bends a little less",
        &beside(bent(), slower),
        &[167.143683, 1886.143683, 3207.856317],
    );
}

#[test]
fn a_curve_tangent_to_a_spline_at_its_inner_knot_keeps_the_regions_beside_it() {
    // Knots at 1/3 and 2/3; bending right at the second, by 1/48.
    let control = [
        [-40.0, 12.0],
        [-25.0, 2.0],
        [-8.0, -1.0],
        [8.0, 3.0],
        [22.0, 1.0],
        [40.0, 10.0],
    ];
    let wavy = spline(3, &control);
    let [knot, along, _] = wavy.eval(2.0 / 3.0);
    let u = scale(along, 1.0 / norm(along));
    let (left, right) = ([-45.0, -60.0], [45.0, -60.0]);
    // From the knot along the spline to `far`, and round below it.
    let sketch = |curve: Curve2, far: P2| {
        vec![
            wavy.clone(),
            curve,
            line(far, right),
            line(right, control[5]),
            line(control[0], left),
            line(left, right),
        ]
    };
    let down = |radius: f64| {
        let center = add(knot, [u[1] * radius, -u[0] * radius]);
        let end = (knot[1] - center[1]).atan2(knot[0] - center[0]);
        let curve = Curve2::Arc {
            center,
            radius,
            start: end - 6.0 / radius,
            end,
        };
        let far = curve.ends().expect("an open curve").0;
        sketch(curve, far)
    };
    bound(
        "an arc that bends more",
        &down(15.0),
        &[901.36926, 4548.201574],
    );
    bound(
        "an arc that bends less",
        &down(300.0),
        &[0.096792, 878.245154, 4571.325679],
    );
    let far = add(knot, scale(u, 25.0));
    bound(
        "a line",
        &sketch(line(knot, far), far),
        &[0.217212, 280.893675, 5168.677159],
    );
}

#[test]
fn a_join_a_hair_off_tangent_keeps_its_regions() {
    // The line starts above the spline, which bends up and crosses it
    // 2e-5 to 0.02 mm on: at most 5e-7 mm apart between, one point to the
    // intersections, so that the line runs on below the spline.
    let slight = || spline(3, &[O, [10.0, 0.0], [20.0, 1.5], [30.0, 4.0]]);
    let turned = |by: f64| beside(slight(), line(O, [30.0, 30.0 * by]));
    bound("a line by 1e-7", &turned(1e-7), &[41.249955, 299.999955]);
    bound("a line by 1e-5", &turned(1e-5), &[41.2455, 299.9955]);
    bound("a line by 1e-4", &turned(1e-4), &[41.205, 299.955]);
    // Farther apart than the tolerance: a crossing of its own.
    bound("a line by 2e-4", &turned(2e-4), &[41.16, 299.91]);
    // Turned away from the spline: no crossing.
    bound("a line by -1e-4", &turned(-1e-4), &[41.295, 300.045]);
    bound(
        "an arc by -1e-4",
        &beside(bent(), arc_from_origin(7.5, -1e-4)),
        &[0.181416, 19.851685, 174.983297],
    );
    bound(
        "an arc by 1e-4",
        &beside(bent(), arc_from_origin(7.5, 1e-4)),
        &[0.181868, 19.841287, 174.993975],
    );
}

#[test]
fn a_loop_lost_with_nothing_open_is_marked_at_its_tangent_joins() {
    // The reported curves cut up, then one of the splines (c28) bent the
    // other way at its end (its second control point on past the third), with
    // no new cut: its pieces lie about that end in an order that no drawing
    // has, as when a join is sorted wrongly.
    let curves = reported();
    let mut other = curves.clone();
    let spline_28 = other
        .iter_mut()
        .find(|c| c.uid == CurveId::Curve(EntityUid(28)))
        .expect("the spline");
    let Curve2::Nurbs(n) = &mut spline_28.curve else {
        panic!("a spline");
    };
    let end = n.control[3];
    n.control[1] = add(n.control[2], scale(sub(n.control[2], end), 0.3));

    let bounds = curves.iter().map(|c| c.curve.bounds()).collect();
    let mut arrangement = Arrangement::new(&curves, bounds, FLOOR);
    assert!(arrangement.open_ends().is_empty());
    arrangement.curves = &other;
    let breaks = arrangement.clean();
    let (found, _) = arrangement.regions();
    assert_eq!(found.len(), 2, "the neck's regions are left: {found:?}");
    // Both tangent joins, each with the two splines that meet there.
    let ids = |found: &LoopBreak| -> Vec<u32> {
        found
            .curves
            .iter()
            .filter_map(|c| c.entity().map(|uid| uid.0))
            .collect()
    };
    let at = |p: P2| {
        breaks
            .iter()
            .find(|b| dist(b.point, p) <= 1e-9)
            .map(ids)
            .unwrap_or_else(|| panic!("no mark at {p:?}: {breaks:?}"))
    };
    assert_eq!(breaks.len(), 2, "{breaks:?}");
    assert_eq!(at([516.9999999216743, 36.83499997715484]), [24, 78]);
    assert_eq!(at([527.4199999216743, -54.335000022845165]), [28, 78]);
}

#[test]
fn a_line_between_two_loops_is_no_lost_loop() {
    // It bounds nothing and is dropped, but no loop is lost with it.
    let circle = |x: f64| Curve2::Circle {
        center: [x, 0.0],
        radius: 5.0,
        start: 0.0,
    };
    let curves = numbered(&[circle(0.0), circle(30.0), line([5.0, 0.0], [25.0, 0.0])]);
    let (found, layout) = regions_and_layout(&curves);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(layout.open_ends().is_empty());
    assert!(layout.loop_breaks().is_empty(), "{layout:?}");
}
