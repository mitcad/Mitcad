// SPDX-License-Identifier: MIT
//! The open ends of a sketch's profile curves (mitcad#5753, GitHub
//! mitcad/Mitcad#1810): the ends that no other profile curve meets, found
//! in the regions' own arrangement before any dangling piece is dropped,
//! with the same cuts, overlaps and tolerances. Sketch mode's Show Open
//! Ends marks them and counts them, so that a missed join of a slot is
//! found before it keeps the slot's region from closing.

use std::f64::consts::FRAC_PI_2;

use super::geometry::{Curve2, Nurbs, P2, clamped_uniform_knots, dist};
use super::ids::{EntityUid, FeatureUid};
use super::regions::{RESOLUTION, RegionCurve, own_area_regions, regions_and_layout};
use super::topo::{CurveId, EdgeName, FaceName};

fn line(id: u32, a: P2, b: P2) -> RegionCurve {
    RegionCurve::new(EntityUid(id), Curve2::Line { a, b })
}

fn circle(id: u32, center: P2, radius: f64) -> RegionCurve {
    RegionCurve::new(
        EntityUid(id),
        Curve2::Circle {
            center,
            radius,
            start: 0.0,
        },
    )
}

fn cubic(id: u32, control: [P2; 4]) -> RegionCurve {
    RegionCurve::new(
        EntityUid(id),
        Curve2::Nurbs(Nurbs {
            degree: 3,
            control: control.to_vec(),
            weights: Vec::new(),
            knots: clamped_uniform_knots(4, 3),
        }),
    )
}

/// The open ends: each one's curve (`c3`) and place.
fn open_ends(curves: &[RegionCurve]) -> Vec<(String, P2)> {
    let (_, layout) = regions_and_layout(curves);
    layout
        .open_ends()
        .iter()
        .map(|end| (end.curve.to_string(), end.point))
        .collect()
}

/// Whether `ends` has an end of `curve` within a nanometre of `at`.
fn has_end(ends: &[(String, P2)], curve: &str, at: P2) -> bool {
    ends.iter().any(|(c, p)| c == curve && dist(*p, at) <= 1e-9)
}

/// The slot's axis: 20° from the x axis, 47 mm between the arcs' centres,
/// 5 mm wide each way.
const ANGLE: f64 = 20.0 * std::f64::consts::PI / 180.0;
const LENGTH: f64 = 47.0;
const HALF_WIDTH: f64 = 5.0;
const START: P2 = [-120.0, 20.0];

fn along(p: P2, by: f64) -> P2 {
    [p[0] + by * ANGLE.cos(), p[1] + by * ANGLE.sin()]
}

fn across(p: P2, by: f64) -> P2 {
    [p[0] - by * ANGLE.sin(), p[1] + by * ANGLE.cos()]
}

/// An angled slot of two lines and two arcs, the curves `first` (the upper
/// line, which stops `gap` short of the far arc), `first + 1` (the far
/// arc), `first + 2` (the lower line) and `first + 3` (the near arc).
fn slot(first: u32, gap: f64) -> Vec<RegionCurve> {
    let far = along(START, LENGTH);
    let upper_end = along(across(far, HALF_WIDTH), -gap);
    vec![
        line(first, across(START, HALF_WIDTH), upper_end),
        RegionCurve::new(
            EntityUid(first + 1),
            Curve2::Arc {
                center: far,
                radius: HALF_WIDTH,
                start: ANGLE - FRAC_PI_2,
                end: ANGLE + FRAC_PI_2,
            },
        ),
        line(
            first + 2,
            across(far, -HALF_WIDTH),
            across(START, -HALF_WIDTH),
        ),
        RegionCurve::new(
            EntityUid(first + 3),
            Curve2::Arc {
                center: START,
                radius: HALF_WIDTH,
                start: ANGLE + FRAC_PI_2,
                end: ANGLE + 3.0 * FRAC_PI_2,
            },
        ),
    ]
}

/// Two lines away from the slot, each with two open ends.
fn two_lines() -> Vec<RegionCurve> {
    vec![
        line(10, [-60.0, 60.0], [-30.0, 45.0]),
        line(11, [-80.0, 0.0], [-20.0, 0.0]),
    ]
}

/// The reported case: a slot with a missed join and two lines on their
/// own show six open ends; joined, the slot's two go, its region closes and
/// the lines keep their four; the slot alone shows none.
#[test]
fn a_slot_with_a_gap_and_two_lines_have_six_open_ends() {
    let mut curves = slot(1, 0.1);
    curves.extend(two_lines());
    let (found, layout) = regions_and_layout(&curves);
    assert!(found.is_empty(), "the open slot bounds no region");
    let ends: Vec<(String, P2)> = layout
        .open_ends()
        .iter()
        .map(|end| (end.curve.to_string(), end.point))
        .collect();
    assert_eq!(ends.len(), 6, "{ends:?}");
    let far = along(START, LENGTH);
    assert!(
        has_end(&ends, "c1", along(across(far, HALF_WIDTH), -0.1)),
        "{ends:?}"
    );
    assert!(has_end(&ends, "c2", across(far, HALF_WIDTH)), "{ends:?}");
    for (curve, at) in [
        ("c10", [-60.0, 60.0]),
        ("c10", [-30.0, 45.0]),
        ("c11", [-80.0, 0.0]),
        ("c11", [-20.0, 0.0]),
    ] {
        assert!(has_end(&ends, curve, at), "{curve} at {at:?}: {ends:?}");
    }

    let mut joined = slot(1, 0.0);
    joined.extend(two_lines());
    let (found, layout) = regions_and_layout(&joined);
    assert_eq!(found.len(), 1, "the joined slot bounds its region");
    let ends: Vec<&str> = layout
        .open_ends()
        .iter()
        .map(|end| match &end.curve {
            CurveId::Curve(EntityUid(10)) => "c10",
            CurveId::Curve(EntityUid(11)) => "c11",
            _ => "slot",
        })
        .collect();
    assert_eq!(ends, ["c10", "c10", "c11", "c11"]);

    let alone = open_ends(&slot(1, 0.0));
    assert!(alone.is_empty(), "{alone:?}");
}

/// A join within the regions' tolerance is a join: the slot's ends half
/// the resolution apart meet, as they do for the region.
#[test]
fn a_gap_within_the_tolerance_is_no_open_end() {
    let curves = slot(1, 0.5 * RESOLUTION);
    let (found, layout) = regions_and_layout(&curves);
    assert_eq!(found.len(), 1);
    assert!(layout.open_ends().is_empty(), "{:?}", layout.open_ends());
}

/// Both sides of the contact tolerance (as
/// `regions_tests::a_line_short_of_a_circle_by_more_than_the_resolution_dangles`):
/// a line from the centre that ends half the resolution short of the
/// circle meets it, one twice the resolution short does not.
#[test]
fn a_line_short_of_a_circle_meets_it_within_the_resolution_only() {
    let radius = 17.45;
    for (short, open) in [(0.5 * RESOLUTION, 1), (2.0 * RESOLUTION, 2)] {
        let curves = [
            circle(1, [0.0, 0.0], radius),
            line(2, [0.0, 0.0], [radius - short, 0.0]),
        ];
        let ends = open_ends(&curves);
        assert_eq!(ends.len(), open, "{short} mm short: {ends:?}");
        assert!(has_end(&ends, "c2", [0.0, 0.0]), "{ends:?}");
        if open == 2 {
            assert!(has_end(&ends, "c2", [radius - short, 0.0]), "{ends:?}");
        }
    }
}

/// An open spline has its two ends; closed curves (a circle, an ellipse, a
/// closed spline) have none.
#[test]
fn open_splines_have_ends_and_closed_curves_none() {
    let spline = cubic(1, [[0.0, 0.0], [10.0, 10.0], [20.0, -10.0], [30.0, 0.0]]);
    let ends = open_ends(&[spline]);
    assert_eq!(ends.len(), 2, "{ends:?}");
    assert!(has_end(&ends, "c1", [0.0, 0.0]) && has_end(&ends, "c1", [30.0, 0.0]));

    let closed = vec![
        circle(1, [0.0, 0.0], 5.0),
        RegionCurve::new(
            EntityUid(2),
            Curve2::Ellipse {
                center: [30.0, 0.0],
                major: 8.0,
                minor: 4.0,
                rotation: 0.3,
            },
        ),
        cubic(3, [[60.0, 0.0], [80.0, 20.0], [80.0, -20.0], [60.0, 0.0]]),
    ];
    let none = open_ends(&closed);
    assert!(none.is_empty(), "{none:?}");
}

/// A chain of lines joined end to end has open ends only at its two
/// extremities; a T-junction's stem meets the bar's middle, so the stem's
/// other end and the bar's ends are open; a line drawn twice over itself
/// has its two ends once.
#[test]
fn chains_t_junctions_and_overlaps() {
    let chain = [
        line(1, [0.0, 0.0], [10.0, 0.0]),
        line(2, [10.0, 0.0], [10.0, 10.0]),
        line(3, [10.0, 10.0], [20.0, 15.0]),
    ];
    let ends = open_ends(&chain);
    assert_eq!(ends.len(), 2, "{ends:?}");
    assert!(has_end(&ends, "c1", [0.0, 0.0]) && has_end(&ends, "c3", [20.0, 15.0]));

    let tee = [
        line(1, [0.0, 0.0], [20.0, 0.0]),
        line(2, [10.0, 0.0], [10.0, 10.0]),
    ];
    let ends = open_ends(&tee);
    assert_eq!(ends.len(), 3, "{ends:?}");
    assert!(has_end(&ends, "c1", [0.0, 0.0]));
    assert!(has_end(&ends, "c1", [20.0, 0.0]));
    assert!(has_end(&ends, "c2", [10.0, 10.0]));
    assert!(
        !ends.iter().any(|(_, p)| dist(*p, [10.0, 0.0]) <= 1e-9),
        "{ends:?}"
    );

    let twice = [
        line(1, [0.0, 0.0], [10.0, 0.0]),
        line(2, [0.0, 0.0], [10.0, 0.0]),
    ];
    let ends = open_ends(&twice);
    assert_eq!(ends.len(), 2, "{ends:?}");
}

/// The circular edge of the face a sketch lies on (radius 30).
fn face_edge() -> RegionCurve {
    let edge = EdgeName::new(
        FaceName::new(FeatureUid(2), "end", None),
        FaceName::new(FeatureUid(2), "side", None),
    )
    .with_index(0);
    RegionCurve::new(
        CurveId::FaceEdge(Box::new(edge.into())),
        Curve2::Circle {
            center: [0.0, 0.0],
            radius: 30.0,
            start: 0.0,
        },
    )
}

/// On a face, a line that ends on the face's edge meets it there, as the
/// regions take it; a line with one end inside the face has that end
/// open; an automatic boundary's open line (the outline projected when the
/// sketch was made) is not the user's and shows none.
#[test]
fn a_line_ending_on_the_face_edge_meets_it() {
    let own = [
        line(1, [-30.0, 0.0], [30.0, 0.0]),
        line(2, [0.0, -30.0], [0.0, -10.0]),
    ];
    let automatic = [face_edge(), line(50, [40.0, 40.0], [50.0, 50.0])];
    let found = own_area_regions(&own, &automatic);
    let ends: Vec<(String, P2)> = found
        .layout
        .open_ends()
        .iter()
        .map(|end| (end.curve.to_string(), end.point))
        .collect();
    assert_eq!(ends.len(), 1, "{ends:?}");
    assert!(has_end(&ends, "c2", [0.0, -10.0]), "{ends:?}");
}
