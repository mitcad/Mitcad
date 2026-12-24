// SPDX-License-Identifier: MIT
//! A letter of a text along a circle that dips below its baseline into the
//! circle (mitcad#5497): the circle cuts it in two, and the pieces of both
//! make the profiles. Each profile loop's pieces must meet (the profile
//! face joins its edges within 1e-7 mm), also where the letter's edge is
//! one curve of several Bézier pieces (the file's own outlines, one curve
//! per edge), and a cut a hair's breadth from a joint of the letter's
//! pieces must leave no sliver (the face's healing drops one and then
//! refuses the face for its changed edges).

use crate::EntityUid;
use crate::geometry::{Curve2, Nurbs, P2};
use crate::profile::SegmentGeometry;
use crate::regions::{RESOLUTION, Region, RegionCurve, regions};
use crate::text::{PlacedContour, TextOutline, composite};
use crate::topo::CurveId;

/// The profile face's gap between consecutive pieces of a loop (mm).
const JOINS: f64 = 1e-7;

/// A piece's ends in its own direction (a clamped spline's are its first
/// and last poles).
fn ends(g: &SegmentGeometry) -> Option<(P2, P2)> {
    match g {
        SegmentGeometry::Line { start, end } => Some((*start, *end)),
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => {
            let at = |a: f64| [center[0] + radius * a.cos(), center[1] + radius * a.sin()];
            Some((at(*start_angle), at(*end_angle)))
        }
        SegmentGeometry::BSpline { poles, .. } if poles.len() >= 2 => {
            Some((poles[0], poles[poles.len() - 1]))
        }
        _ => None,
    }
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The widest step between consecutive pieces of the region's loops, each
/// piece taken in whichever direction continues its loop (as the profile
/// face's loop check takes them, `geometry/src/profile.cpp`).
fn widest_step(region: &Region) -> f64 {
    let mut worst: f64 = 0.0;
    for lp in &region.profile.loops {
        let pieces: Vec<(P2, P2)> = lp
            .segments
            .iter()
            .filter_map(|s| ends(&s.geometry))
            .collect();
        assert_eq!(pieces.len(), lp.segments.len(), "pieces with ends only");
        if pieces.len() < 2 {
            continue;
        }
        let walk = |reversed: bool| {
            let start = if reversed { pieces[0].1 } else { pieces[0].0 };
            let mut current = if reversed { pieces[0].0 } else { pieces[0].1 };
            let mut step: f64 = 0.0;
            for &(a, b) in &pieces[1..] {
                let (forward, backward) = (dist(current, a), dist(current, b));
                step = step.max(forward.min(backward));
                current = if forward <= backward { b } else { a };
            }
            step.max(dist(current, start))
        };
        worst = worst.max(walk(false).min(walk(true)));
    }
    worst
}

/// The shortest piece of the region's loops (from end to end).
fn shortest_piece(region: &Region) -> f64 {
    region
        .profile
        .loops
        .iter()
        .flat_map(|lp| &lp.segments)
        .filter_map(|s| ends(&s.geometry))
        .map(|(a, b)| dist(a, b))
        .fold(f64::INFINITY, f64::min)
}

/// Each region's name, area, centroid and its loops' pieces, for a failing
/// assertion's message.
fn describe(found: &[Region]) -> String {
    let mut text = String::new();
    for region in found {
        text.push_str(&format!(
            "\n  {} area {:.6e} centroid {:?}",
            region.profile.key, region.area, region.centroid
        ));
        for (k, lp) in region.profile.loops.iter().enumerate() {
            for s in &lp.segments {
                text.push_str(&format!("\n    loop {k} {} {:?}", s.key, s.geometry));
            }
        }
    }
    text
}

fn circle(radius: f64) -> RegionCurve {
    RegionCurve::new(
        EntityUid(1),
        Curve2::Circle {
            center: [0.0, 0.0],
            radius,
            start: 0.0,
        },
    )
}

fn glyph_id() -> CurveId {
    CurveId::Glyph {
        text: EntityUid(7),
        glyph: 0,
        contour: 0,
    }
}

/// The region of the letter above the circle: of the three, the one of a
/// letter's size (the rest of the disc is 150 mm², the letter's point
/// inside the circle less than a thousandth of that).
fn letter_above(found: &[Region]) -> Option<&Region> {
    found.iter().find(|r| r.area > 0.2 && r.area < 1.0)
}

/// A letter standing on a circle of radius 7 about the origin, its bottom
/// a V whose point dips 0.01 mm into the circle, so that the circle
/// crosses its two bottom lines at a shallow angle (about 11 degrees). The
/// right bottom line is two pieces, their joint `joint` mm past the
/// crossing (as where a file's own outline has a vertex at the crossing).
fn dipping_letter(joint: f64) -> RegionCurve {
    let bottom: P2 = [0.0, 6.99];
    let right: P2 = [0.3, 7.05];
    // Where the right bottom line, bottom + s (right - bottom), crosses
    // the circle: |bottom + s d|^2 = 49.
    let d = [right[0] - bottom[0], right[1] - bottom[1]];
    let a = d[0] * d[0] + d[1] * d[1];
    let b = 2.0 * (bottom[0] * d[0] + bottom[1] * d[1]);
    let c = bottom[0] * bottom[0] + bottom[1] * bottom[1] - 49.0;
    let s = (-b + (b * b - 4.0 * a * c).sqrt()) / (2.0 * a);
    let s = s + joint / a.sqrt();
    let split = [bottom[0] + s * d[0], bottom[1] + s * d[1]];
    let corners = [bottom, split, right, [0.3, 7.5], [-0.3, 7.5], [-0.3, 7.05]];
    let parts: Vec<Curve2> = (0..corners.len())
        .map(|k| Curve2::Line {
            a: corners[k],
            b: corners[(k + 1) % corners.len()],
        })
        .collect();
    RegionCurve {
        uid: glyph_id(),
        curve: composite(&parts).expect("a closed contour"),
        parts,
        edges: Vec::new(),
    }
}

/// The circle cuts the letter in two (its point inside the circle, the
/// rest outside), and those pieces with the rest of the disc are the
/// regions. With the joint of the letter's pieces 40 nm past where the
/// circle crosses them, the piece beyond the cut runs on from the cut
/// (no sliver of 4e-8 mm), and every loop's pieces meet.
#[test]
fn a_letter_dipping_into_a_circle_makes_loops_that_close() {
    for joint in [4e-8, -4e-8, 0.05] {
        let found = regions(&[circle(7.0), dipping_letter(joint)]);
        let seen = describe(&found);
        assert_eq!(found.len(), 3, "joint {joint}: {seen}");
        assert!(letter_above(&found).is_some(), "joint {joint}: {seen}");
        for region in &found {
            let step = widest_step(region);
            assert!(
                step <= JOINS,
                "joint {joint}: {} has a step of {step:e} mm: {seen}",
                region.profile.key
            );
            let shortest = shortest_piece(region);
            assert!(
                shortest > RESOLUTION,
                "joint {joint}: {} has a piece of {shortest:e} mm: {seen}",
                region.profile.key
            );
        }
    }
}

/// A line's control points as a cubic Bézier curve's.
fn cubic(a: P2, b: P2) -> [P2; 4] {
    let at = |f: f64| [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
    [a, at(1.0 / 3.0), at(2.0 / 3.0), b]
}

/// The same letter as the file's own outlines give it, each edge one
/// curve (`text::join_runs`): its V bottom one cubic B-spline of two
/// pieces (seven control points, a knot of multiplicity three where they
/// meet at the V's point), its sides and top a line each. The circle
/// crosses the bottom on either side of its joint. Before mitcad#5497 the
/// letter's profile curve read the seven control points as one curve of
/// degree six, which lies off the V by thousandths of a millimetre: the
/// arc's ends and the letter's pieces did not meet (the import refused
/// the text cut's profiles, "it does not connect to the previous segment
/// of its loop"). Now each loop closes, and the letter's point inside the
/// circle is one piece of the bottom's curve across its joint, as the
/// file's edge is one.
#[test]
fn a_letter_edge_of_two_bezier_pieces_cut_by_a_circle_meets_its_arcs() {
    let (left, point, right): (P2, P2, P2) = ([-0.3, 7.05], [0.0, 6.99], [0.3, 7.05]);
    let mut control: Vec<P2> = cubic(left, point).to_vec();
    control.extend_from_slice(&cubic(point, right)[1..]);
    let bottom = Curve2::Nurbs(Nurbs {
        degree: 3,
        control,
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0],
    });
    let line = |a: P2, b: P2| Curve2::Line { a, b };
    let outline = TextOutline {
        id: EntityUid(7),
        family: String::new(),
        fallback: false,
        stored: true,
        contours: vec![PlacedContour {
            id: glyph_id(),
            parts: vec![
                bottom,
                line(right, [0.3, 7.5]),
                line([0.3, 7.5], [-0.3, 7.5]),
                line([-0.3, 7.5], left),
            ],
            edges: Vec::new(),
            stroke: false,
        }],
        dropped: Vec::new(),
        lines: 1,
        unmerged: None,
        fitted: None,
        characters: Vec::new(),
        height: 7.5,
    };
    let letter = outline.region_curves();
    assert_eq!(letter.len(), 1);
    assert_eq!(
        letter[0].parts.len(),
        5,
        "the bottom's two pieces and three lines"
    );
    assert_eq!(letter[0].edges, vec![2, 1, 1, 1], "the bottom one edge");
    let found = regions(&[circle(7.0), letter[0].clone()]);
    let seen = describe(&found);
    assert_eq!(found.len(), 3, "{seen}");
    assert!(letter_above(&found).is_some(), "{seen}");
    for region in &found {
        let step = widest_step(region);
        assert!(
            step <= JOINS,
            "{} has a step of {step:e} mm: {seen}",
            region.profile.key
        );
    }
    // The letter's point inside the circle: the arc and one piece of the
    // bottom's curve.
    let point_inside = found
        .iter()
        .find(|r| r.area < 0.01)
        .expect("the letter's point inside the circle");
    let pieces: usize = point_inside
        .profile
        .loops
        .iter()
        .map(|lp| lp.segments.len())
        .sum();
    assert_eq!(pieces, 2, "{seen}");
}
