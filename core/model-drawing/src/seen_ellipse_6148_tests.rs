// SPDX-License-Identifier: MIT
//! A circle or an arc seen tilted (mitcad#6148): the view sees the ellipse
//! it draws, its nearest point is the nearest of the drawn outline (an
//! arc's only where the arc is), and its mark follows it. A radius and a
//! diameter on it are laid out as before, along its long axis. A circle
//! seen end on or edge on is none.

use std::f64::consts::{FRAC_1_SQRT_2, PI, TAU};

use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_vec3::vec2::distance;

use crate::Standard;
use crate::annotate::{
    AnnotationType, Frame, Seen, SeenEllipse, ViewAnnotation, lay_out, placed_at, seen_curve,
};
use crate::clip::ViewMap;
use crate::compose::{Bounds, EXTENSION_GAP};

type P2 = [f64; 2];

/// An isometric view's direction to the eye and its axes on the sheet.
fn isometric() -> (Vec3, Vec3, Vec3) {
    let (s2, s3, s6) = (FRAC_1_SQRT_2, 1.0 / 3f64.sqrt(), 1.0 / 6f64.sqrt());
    ([s3, -s3, s3], [s2, s2, 0.0], [-s6, s6, 2.0 * s6])
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The point at `t` of the circle of radius 20 about (30, 25, 20) in a
/// level plane, from its point furthest along x.
fn on_circle(t: f64) -> Vec3 {
    [30.0 + 20.0 * t.cos(), 25.0 + 20.0 * t.sin(), 20.0]
}

/// That circle from `from` to `to` counter-clockwise about its normal,
/// which points up or, turned over, down.
fn curve(from: f64, to: f64, up: bool) -> CurveGeometry {
    CurveGeometry::Circle {
        center: [30.0, 25.0, 20.0],
        normal: [0.0, 0.0, if up { 1.0 } else { -1.0 }],
        radius: 20.0,
        start: on_circle(from),
        end: on_circle(to),
    }
}

/// How the isometric view sees a curve.
fn seen(curve: &CurveGeometry) -> Seen {
    let (eye, x, y) = isometric();
    seen_curve(curve, None, |p| [dot(p, x), dot(p, y)], eye).unwrap()
}

fn drawn(t: f64) -> P2 {
    let (_, x, y) = isometric();
    [dot(on_circle(t), x), dot(on_circle(t), y)]
}

/// The distance of `q` from the ellipse's points `from` to `to`, tried one
/// by one: at most 0.01 more than the true one for the sizes here.
fn tried(e: &SeenEllipse, from: f64, to: f64, q: P2) -> f64 {
    (0..=4000)
        .map(|i| distance(q, e.at(from + (to - from) * f64::from(i) / 4000.0)))
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn a_tilted_circle_is_seen_as_the_ellipse_its_points_are_drawn_on() {
    let whole = seen(&curve(0.0, 0.0, true));
    let Seen::Ellipse(e) = whole else {
        panic!("{whole:?}");
    };
    assert_eq!(e.arc, None);
    assert!((e.radius - 20.0).abs() < 1e-9);
    assert!((e.minor - 20.0 / 3f64.sqrt()).abs() < 1e-9);
    for i in 0..48 {
        let p = drawn(TAU * f64::from(i) / 48.0);
        assert!(whole.distance(p) < 1e-9, "{i}: {}", whole.distance(p));
        assert!(distance(whole.nearest(p), p) < 1e-9, "{i}");
    }
    // A point of the long axis inside it is on no line of the view.
    let inside = [e.center[0] + 10.0 * e.across[0], e.center[1]];
    assert!(whole.distance(inside) > 5.0);

    // An arc is there from its start to its end, whichever way its normal
    // points, and nowhere else.
    for up in [true, false] {
        let (from, to) = if up { (0.4, 3.0) } else { (3.0, 0.4) };
        let arc = seen(&curve(from, to, up));
        let Seen::Ellipse(e) = arc else {
            panic!("{arc:?}");
        };
        let (start, end) = e.arc.unwrap();
        assert!((end - start - 2.6).abs() < 1e-9, "{up}: {start} {end}");
        for i in 0..=26 {
            let p = drawn(0.4 + 0.1 * f64::from(i));
            assert!(arc.distance(p) < 1e-9, "{up}, {i}: {}", arc.distance(p));
        }
        assert!(arc.distance(drawn(1.7 + PI)) > 10.0, "{up}");
        // Just past an end the end is nearest.
        assert!(
            distance(arc.nearest(drawn(3.05)), drawn(3.0)) < 1e-9,
            "{up}"
        );
        assert!(
            distance(arc.nearest(drawn(0.35)), drawn(0.4)) < 1e-9,
            "{up}"
        );
        // Its place along it, there and back (a datum label's tip).
        let middle = drawn(1.7);
        let t = arc.fraction(middle).unwrap();
        assert!((t - 0.5).abs() < 1e-9, "{up}: {t}");
        assert!(distance(arc.at_fraction(t, middle).unwrap(), middle) < 1e-9);
    }
}

#[test]
fn a_circle_end_on_or_edge_on_is_no_ellipse() {
    let looking = |eye: Vec3, x: Vec3, y: Vec3| {
        seen_curve(
            &curve(0.0, 0.0, true),
            None,
            |p| [dot(p, x), dot(p, y)],
            eye,
        )
        .unwrap()
    };
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let above = looking(z, x, y);
    assert!(matches!(above, Seen::Circle { end_on: true, .. }));
    let front = looking([0.0, -1.0, 0.0], x, z);
    assert!(matches!(front, Seen::Circle { end_on: false, .. }));
    // A lean of 0.005 degrees is drawn as a straight line still.
    let lean = 0.005_f64.to_radians();
    let nearly = looking(
        [0.0, -lean.cos(), lean.sin()],
        x,
        [0.0, lean.sin(), lean.cos()],
    );
    assert!(matches!(nearly, Seen::Circle { end_on: false, .. }));
}

#[test]
fn the_nearest_point_is_the_nearest_of_the_drawn_outline() {
    // From nearly round to nearly a line, turned on the sheet.
    let (s, c) = 0.3_f64.sin_cos();
    let arcs = [
        None,
        Some((0.2, 1.9)),
        Some((2.0, 5.5)),
        Some((PI + 0.1, TAU - 0.1)),
        Some((-0.6, 5.0)),
    ];
    for minor in [9.999, 6.0, 1.0, 0.01] {
        for arc in arcs {
            let e = SeenEllipse {
                center: [3.0, -2.0],
                radius: 10.0,
                across: [c, s],
                minor,
                arc,
            };
            let (from, to) = arc.unwrap_or((0.0, TAU));
            for i in 0..6 {
                for k in 0..6 {
                    // Both axes and the centre among them.
                    let (u, v) = (f64::from(i) * 5.0 - 15.0, f64::from(k) * 4.0 - 12.0);
                    let q = [3.0 + u * c - v * s, -2.0 + u * s + v * c];
                    let near = e.nearest(q);
                    let best = tried(&e, from, to, q);
                    let d = distance(q, near);
                    assert!(
                        d <= best + 1e-9 && d >= best - 0.01,
                        "minor {minor}, arc {arc:?}, {q:?}: {d}, tried {best}"
                    );
                    // On the arc itself.
                    assert!(
                        tried(&e, from, to, near) < 0.01,
                        "minor {minor}, arc {arc:?}, {q:?}: {near:?} off it"
                    );
                }
            }
        }
    }
}

#[test]
fn the_mark_follows_the_outline() {
    let mut e = SeenEllipse {
        center: [0.0, 0.0],
        radius: 20.0,
        across: [1.0, 0.0],
        minor: 12.0,
        arc: None,
    };
    let farthest = |points: &[P2], closed: bool, e: &SeenEllipse| {
        let next = points.iter().skip(1).chain(closed.then_some(&points[0]));
        points
            .iter()
            .zip(next)
            .map(|(a, b)| {
                let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                distance(middle, e.nearest(middle))
            })
            .fold(0.0, f64::max)
    };
    let whole = e.outline(0.01);
    assert!(whole.len() >= 32 && whole.len() <= 720, "{}", whole.len());
    assert!(distance(whole[0], whole[whole.len() - 1]) > 1e-3);
    assert!(farthest(&whole, true, &e) <= 0.01 + 1e-9);
    e.arc = Some((0.5, 2.0));
    let part = e.outline(0.01);
    assert!(distance(part[0], e.at(0.5)) < 1e-12);
    assert!(distance(part[part.len() - 1], e.at(2.0)) < 1e-12);
    assert!(farthest(&part, false, &e) <= 0.01 + 1e-9);

    // The same outline drawn the other way is one choice; the rest of the
    // ellipse is another.
    let turned = SeenEllipse {
        across: [-1.0, 0.0],
        arc: Some((0.5 + PI, 2.0 + PI)),
        ..e
    };
    assert!(e.same_outline(&turned, 1e-6));
    let rest = SeenEllipse {
        arc: Some((2.0, 0.5 + TAU)),
        ..e
    };
    assert!(!e.same_outline(&rest, 1e-6));
}

#[test]
fn a_radius_and_a_diameter_keep_their_place_along_the_long_axis() {
    let map = ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0]);
    let mut view_box = Bounds::empty();
    view_box.add([70.0, 80.0]);
    view_box.add([130.0, 120.0]);
    let frame = Frame {
        map: &map,
        view_box,
        text: 3.5,
        standard: Standard::Iso,
        separator: crate::DecimalSeparator::Point,
        extension_gap: EXTENSION_GAP,
        marks: &[],
    };
    for (arc, reach) in [
        (None, None),
        // Its left half and a little more: a radius to the left.
        (Some((1.5, 4.7)), Some([-20.0, 20.0 * 1.5_f64.cos()])),
    ] {
        let tilted = Seen::Ellipse(SeenEllipse {
            center: [5.0, 0.0],
            radius: 20.0,
            across: [1.0, 0.0],
            minor: 12.0,
            arc,
        });
        // The same circle as the straight line it was seen as before.
        let line = Seen::Circle {
            center: [5.0, 0.0],
            radius: 20.0,
            end_on: false,
            across: [1.0, 0.0],
            arc: reach.map(|[low, high]| (low, high)),
        };
        for kind in [AnnotationType::Radius, AnnotationType::Diameter] {
            for click in [None, Some([90.0, 140.0]), Some([120.0, 60.0])] {
                let mut on_ellipse = ViewAnnotation::new(1, kind, Vec::new());
                let mut on_line = on_ellipse.clone();
                if let Some(at) = click {
                    placed_at(&mut on_ellipse, &[tilted], &frame, at);
                    placed_at(&mut on_line, &[line], &frame, at);
                }
                assert_eq!(on_ellipse, on_line, "{kind:?} {click:?}");
                let a = lay_out(&on_ellipse, &[tilted], &frame, None, &[]).unwrap();
                let b = lay_out(&on_line, &[line], &frame, None, &[]).unwrap();
                assert_eq!(a.group, b.group, "{kind:?} {click:?}");
            }
        }
    }
}
