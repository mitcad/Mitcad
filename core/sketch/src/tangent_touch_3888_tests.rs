// SPDX-License-Identifier: MIT
//! A spline that starts at a line's end tangent to it is not cut near
//! that end (mitcad#3888). The sketch of a reported design held a closed
//! outline of four lines and two cubic splines from one of its corners to
//! the opposite one, each leaving the outline's line there tangentially (a
//! pointed oval). For the first 0.0177 mm a spline stays within 2e-7 mm
//! of its line; the intersections found a run of hits along that stretch
//! and kept its far end as if the curves lay on each other, so the
//! profile regions cut the spline there and a split along the regions
//! carried a straight piece of 0.0177 mm at each tip.

use super::EntityUid;
use super::geometry::{Curve2, Nurbs, P2, clamped_uniform_knots, dist};
use super::intersect::{intersections, intersections_with_contact};
use super::regions::{RegionCurve, regions};

/// The regions' tolerance for a sketch of this size, and the distance
/// within which a curve's end meets another (`regions.rs`).
const TOL: f64 = 1e-6;
const CONTACT: f64 = 1e-5;

/// The outline's corners: left, top, right, bottom.
const LEFT: P2 = [-15.5, 10.10362971081845];
const TOP: P2 = [0.0, 19.052558883257646];
const RIGHT: P2 = [15.5, 10.10362971081845];
const BOTTOM: P2 = [0.0, 1.1547005383792541];

fn line(a: P2, b: P2) -> Curve2 {
    Curve2::Line { a, b }
}

fn cubic(control: [P2; 4]) -> Curve2 {
    Curve2::Nurbs(Nurbs {
        degree: 3,
        control: control.to_vec(),
        weights: Vec::new(),
        knots: clamped_uniform_knots(4, 3),
    })
}

/// The upper spline: from the left corner along the upper left line (its
/// second control point lies on it), to the right corner along the upper
/// right one.
fn upper() -> Curve2 {
    cubic([
        LEFT,
        [-0.5, 18.763883748662835],
        [0.5, 18.763883748662835],
        RIGHT,
    ])
}

/// The lower spline, the upper one mirrored, along the lower lines.
fn lower() -> Curve2 {
    cubic([
        LEFT,
        [-0.5, 1.4433756729740637],
        [0.5, 1.4433756729740637],
        RIGHT,
    ])
}

/// Each way round, the curves meet once, at `at`, an end of both.
fn meet_once_at(a: &Curve2, b: &Curve2, at: P2) {
    for (x, y) in [(a, b), (b, a)] {
        let hits = intersections_with_contact(x, y, TOL, CONTACT);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!(dist(hits[0].point, at) < CONTACT, "{hits:?}");
        assert!(dist(x.point(hits[0].ta), at) < CONTACT, "{hits:?}");
        assert!(dist(y.point(hits[0].tb), at) < CONTACT, "{hits:?}");
    }
}

#[test]
fn a_spline_leaving_a_line_tangentially_at_its_end_meets_it_once() {
    // The spline's curvature at its start, about 0.0011 / mm: within the
    // tolerance of the line for some 0.04 mm.
    meet_once_at(&line(LEFT, TOP), &upper(), LEFT);
    meet_once_at(&line(BOTTOM, LEFT), &lower(), LEFT);
    meet_once_at(&line(TOP, RIGHT), &upper(), RIGHT);
    meet_once_at(&line(RIGHT, BOTTOM), &lower(), RIGHT);
    // A line and a spline that start at one point, the spline along the
    // line and bending away from it.
    let spline = cubic([[0.0, 0.0], [17.0, 0.0], [18.0, 1.0], [30.0, 10.0]]);
    meet_once_at(&line([0.0, 0.0], [20.0, 0.0]), &spline, [0.0, 0.0]);
    meet_once_at(&line([20.0, 0.0], [0.0, 0.0]), &spline, [0.0, 0.0]);
    // The two splines meet at the tips only.
    let hits = intersections(&upper(), &lower(), TOL);
    assert_eq!(hits.len(), 2, "{hits:?}");
    for hit in &hits {
        assert!(
            dist(hit.point, LEFT) < CONTACT || dist(hit.point, RIGHT) < CONTACT,
            "{hit:?}"
        );
    }
}

#[test]
fn a_line_drawn_along_a_straight_stretch_of_a_spline_still_lies_on_it() {
    // The spline's first span is straight (its first four control points
    // on the line): the curves lie on each other up to where it bends, and
    // the stretch keeps its two ends.
    let spline = Curve2::Nurbs(Nurbs {
        degree: 3,
        control: vec![
            [0.0, 0.0],
            [2.0, 0.0],
            [4.0, 0.0],
            [6.0, 0.0],
            [8.0, 3.0],
            [10.0, 8.0],
        ],
        weights: Vec::new(),
        knots: clamped_uniform_knots(6, 3),
    });
    let hits = intersections_with_contact(&line([0.0, 0.0], [20.0, 0.0]), &spline, TOL, CONTACT);
    assert!(hits.len() >= 2, "{hits:?}");
    assert!(
        hits.iter().any(|h| dist(h.point, [0.0, 0.0]) < CONTACT),
        "{hits:?}"
    );
    assert!(hits.iter().any(|h| h.point[0] > 1.0), "{hits:?}");
}

#[test]
fn the_oval_between_two_splines_keeps_each_spline_whole() {
    let (c9, c10, c11, c12, c18, c21) = (9, 10, 11, 12, 18, 21);
    let curve = |id: u32, c: Curve2| RegionCurve::new(EntityUid(id), c);
    let curves = vec![
        curve(c9, line(LEFT, TOP)),
        curve(c10, line(TOP, RIGHT)),
        curve(c11, line(RIGHT, BOTTOM)),
        curve(c12, line(BOTTOM, LEFT)),
        curve(c18, upper()),
        curve(c21, lower()),
    ];
    let found = regions(&curves);
    // The oval, and the pieces between it and the outline above and below.
    assert_eq!(found.len(), 3, "{found:?}");
    let ids = |region: &super::regions::Region| -> Vec<u32> {
        let mut ids: Vec<u32> = region
            .profile
            .loops
            .iter()
            .flat_map(|l| &l.segments)
            .map(|s| match &s.key.curve {
                super::topo::CurveId::Curve(uid) => uid.0,
                other => panic!("{other}"),
            })
            .collect();
        ids.sort_unstable();
        ids
    };
    let mut layouts: Vec<Vec<u32>> = found.iter().map(ids).collect();
    layouts.sort();
    // One segment per curve: no spline cut near the tips, no piece of a
    // line standing in for the spline's start.
    assert_eq!(
        layouts,
        vec![vec![c9, c10, c18], vec![c11, c12, c21], vec![c18, c21]],
        "{found:?}"
    );
    for region in &found {
        assert_eq!(region.profile.loops.len(), 1, "{region:?}");
    }
}
