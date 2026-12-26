// SPDX-License-Identifier: MIT
//! The body of a sheet folded along a curved line and what is refused
//! (mitcad#6787), without a kernel: the faces a blank folds into, that they
//! close, and each refusal of a line or a blank.

use super::super::creased_body::body;
use super::*;
use crate::exact_body::{ExactBodySpec, ExactCurve, ExactSurface};
use crate::ids::FeatureUid;
use crate::sketch::solve::Solved;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const THICKNESS: f64 = 1.5;
/// Edges on their faces, mm.
const CLOSE: f64 = 1e-6;

fn uid(n: u64) -> FeatureUid {
    FeatureUid(n)
}

fn panel() -> PanelId {
    PanelId {
        feature: uid(3),
        slot: 0,
    }
}

fn line(start: P2, end: P2) -> SegmentGeometry {
    SegmentGeometry::Line { start, end }
}

fn arc(center: P2, radius: f64, from: f64, to: f64) -> SegmentGeometry {
    SegmentGeometry::Arc {
        center,
        radius,
        start_angle: from.to_radians(),
        end_angle: to.to_radians(),
    }
}

fn at(radius: f64, degrees: f64) -> P2 {
    let (s, c) = degrees.to_radians().sin_cos();
    [radius * c, radius * s]
}

/// A strip between two circles about the origin over the angles `from` to
/// `to`.
fn strip(inner: f64, outer: f64, from: f64, to: f64) -> MaterialRegion {
    region(
        uid(3),
        0,
        vec![
            arc([0.0; 2], outer, from, to),
            line(at(outer, to), at(inner, to)),
            arc([0.0; 2], inner, from, to),
            line(at(inner, from), at(outer, from)),
        ],
    )
    .unwrap()
}

fn with_hole(mut blank: MaterialRegion, hole: Vec<SegmentGeometry>, slot: u32) -> MaterialRegion {
    blank
        .loops
        .extend(region(uid(3), slot, hole).unwrap().loops);
    blank
}

fn circle(center: P2, radius: f64) -> Vec<SegmentGeometry> {
    vec![SegmentGeometry::Circle {
        center,
        radius,
        start: 0.0,
    }]
}

fn solved(curves: Vec<Curve2>) -> (Solved, Vec<EntityUid>) {
    let mut out = Solved::default();
    let ids: Vec<EntityUid> = (1..=curves.len() as u32).map(EntityUid).collect();
    out.curves = ids.iter().copied().zip(curves).collect();
    (out, ids)
}

fn drawn_arc(center: P2, radius: f64, from: f64, to: f64) -> Curve2 {
    Curve2::Arc {
        center,
        radius,
        start: from.to_radians(),
        end: to.to_radians(),
    }
}

fn read(curves: Vec<Curve2>) -> Result<Vec<CreasePiece>, Refusal> {
    let (solved, ids) = solved(curves);
    chain(&solved, &ids, &|p| p, &|p| [p[0], p[1], 0.0])
}

fn folded(curves: Vec<Curve2>, degrees: f64) -> CreasedEmbedding {
    let pieces = read(curves).unwrap();
    let anchor = pieces.last().unwrap().to / 2.0;
    CreasedEmbedding {
        fold: uid(5),
        sketch: uid(4),
        pieces,
        front_frame: SketchFrame::XY,
        front_to_back_sign: MaterialParity::Positive,
        angle: degrees.to_radians(),
        anchor,
        fixed_left: true,
        thickness: THICKNESS,
    }
}

fn made(e: &CreasedEmbedding, blank: &MaterialRegion) -> Result<ExactBodySpec, Refusal> {
    body(&Blank::new(e, blank)?, panel())
}

fn refused(e: &CreasedEmbedding, blank: &MaterialRegion) -> Refusal {
    match made(e, blank) {
        Err(refusal) => refusal,
        Ok(_) => panic!("no refusal"),
    }
}

fn count(spec: &ExactBodySpec, role: &str) -> usize {
    spec.faces.iter().filter(|f| f.name.role == role).count()
}

/// The faces close, their edges lie on them, and all are planes, cylinders
/// and cones but the walls of edges that are no line or circle on the
/// folded sheet.
fn sound(spec: &ExactBodySpec) {
    assert!(spec.closed());
    assert!(spec.deviation() < CLOSE, "{}", spec.deviation());
    let mut names: Vec<String> = spec.faces.iter().map(|f| f.name.to_string()).collect();
    names.sort();
    let all = names.len();
    names.dedup();
    assert_eq!(names.len(), all, "each face has a name of its own");
}

#[test]
fn a_strip_along_an_arc_folds_into_cones_that_meet_on_the_folded_circle() {
    for degrees in [60.0_f64, 90.0, 120.0, -90.0] {
        let e = folded(vec![drawn_arc([0.0; 2], 120.0, 50.0, 130.0)], degrees);
        let spec = made(&e, &strip(100.0, 140.0, 50.0, 130.0)).unwrap();
        sound(&spec);
        // Two cones on each side, the walls along both round edges and the
        // two walls of each end.
        assert_eq!(spec.faces.len(), 10, "{degrees}");
        assert_eq!(count(&spec, "sheet_front"), 2);
        assert_eq!(count(&spec, "sheet_back"), 2);
        let half = degrees.abs().to_radians() / 2.0;
        for face in &spec.faces {
            match (&face.surface, face.name.role.as_str()) {
                (ExactSurface::Cone { half_angle, .. }, "sheet_front" | "sheet_back") => {
                    assert!((half_angle - (FRAC_PI_2 - half)).abs() < 1e-12);
                }
                // Along the round edges the wall stands square on a cone.
                (ExactSurface::Cone { half_angle, .. }, _) => {
                    assert!((half_angle - half).abs() < 1e-12);
                }
                (ExactSurface::Plane { .. }, "sheet_side0") => {}
                (surface, role) => panic!("{role} on {surface:?}"),
            }
        }
        // The crease on the front and on the back: one circle each, of the
        // drawn radius times cos a.
        let radius = 120.0 * half.cos();
        let creases = spec
            .edges
            .iter()
            .filter(|edge| {
                matches!(&edge.curve, ExactCurve::Circle { radius: r, .. }
                    if (r - radius).abs() < 1e-9)
            })
            .count();
        assert_eq!(creases, 2, "{degrees}");
        let turned = 80_f64.to_radians() / half.cos();
        assert!(spec.edges.iter().any(
            |edge| matches!(&edge.curve, ExactCurve::Circle { radius: r, .. }
                if (r - radius).abs() < 1e-9 && (edge.last - edge.first - turned).abs() < 1e-9)
        ));
    }
}

/// A line `legs[0]` long, an arc of `radius` over `turn` degrees to the left
/// and a line `legs[1]` long, on a sheet from `radii[0]` to `radii[1]` about
/// the arc and as far beside the lines.
fn along(radius: f64, turn: f64, legs: [f64; 2], radii: [f64; 2]) -> (Vec<Curve2>, MaterialRegion) {
    let ahead = at(1.0, turn + 90.0);
    let on = |p: P2| [p[0] + legs[1] * ahead[0], p[1] + legs[1] * ahead[1]];
    let to = at(radius, turn);
    let curves = vec![
        Curve2::Line {
            a: [radius, -legs[0]],
            b: [radius, 0.0],
        },
        drawn_arc([0.0; 2], radius, 0.0, turn),
        Curve2::Line { a: to, b: on(to) },
    ];
    let [inner, outer] = radii;
    let (i, o) = (at(inner, turn), at(outer, turn));
    let blank = region(
        uid(3),
        0,
        vec![
            line([outer, -legs[0]], [outer, 0.0]),
            arc([0.0; 2], outer, 0.0, turn),
            line(o, on(o)),
            line(on(o), on(i)),
            line(on(i), i),
            arc([0.0; 2], inner, 0.0, turn),
            line([inner, 0.0], [inner, -legs[0]]),
            line([inner, -legs[0]], [outer, -legs[0]]),
        ],
    )
    .unwrap();
    (curves, blank)
}

fn line_arc_line() -> (Vec<Curve2>, MaterialRegion) {
    along(90.0, 50.0, [40.0, 30.0], [65.0, 115.0])
}

#[test]
fn planes_along_the_straight_parts_and_cones_along_the_arc() {
    let (curves, blank) = line_arc_line();
    for degrees in [60.0, 90.0, 120.0] {
        let e = folded(curves.clone(), degrees);
        let spec = made(&e, &blank).unwrap();
        sound(&spec);
        assert_eq!(count(&spec, "sheet_front"), 6);
        assert_eq!(count(&spec, "sheet_back"), 6);
        assert_eq!(count(&spec, "sheet_crease"), 0);
        // Six walls along the edges beside the line and two at each end.
        assert_eq!(count(&spec, "sheet_side0"), 10);
        for face in &spec.faces {
            assert!(
                matches!(
                    face.surface,
                    ExactSurface::Plane { .. } | ExactSurface::Cone { .. }
                ),
                "{}",
                face.name
            );
        }
    }
    // Drawn in any order and either way round the line is the same, its
    // direction the first curve's.
    let mut other = curves.clone();
    other.swap(0, 2);
    let turned = read(other).unwrap();
    let straight = read(curves).unwrap();
    assert_eq!(turned.len(), 3);
    assert!((turned.last().unwrap().to - straight.last().unwrap().to).abs() < 1e-9);
}

#[test]
fn holes_beside_and_across_the_line() {
    let e = folded(vec![drawn_arc([0.0; 2], 120.0, 50.0, 130.0)], 90.0);
    let blank = strip(100.0, 140.0, 50.0, 130.0);
    // Beside the line: a wall of its own.
    let beside = with_hole(blank.clone(), circle(at(131.0, 80.0), 3.0), 10);
    let spec = made(&e, &beside).unwrap();
    sound(&spec);
    assert_eq!(count(&spec, "sheet_side0"), 7);
    assert_eq!(count(&spec, "sheet_crease"), 0);
    // Across the line: the crease is cut in two, the hole's wall in one on
    // each side; where its edge crosses the arc a little unevenly the two
    // walls part on the joint.
    let across = with_hole(blank.clone(), circle(at(120.0, 95.0), 6.0), 10);
    let spec = made(&e, &across).unwrap();
    sound(&spec);
    assert_eq!(count(&spec, "sheet_side0"), 8);
    // A hole cut slantwise across the line: a window turned by 30 degrees.
    let (c, s) = (30_f64.to_radians().cos(), 30_f64.to_radians().sin());
    let middle = at(120.0, 90.0);
    let corner = |x: f64, y: f64| [middle[0] + c * x - s * y, middle[1] + s * x + c * y];
    let corners = [
        corner(-5.0, -8.0),
        corner(5.0, -8.0),
        corner(5.0, 8.0),
        corner(-5.0, 8.0),
    ];
    let window: Vec<SegmentGeometry> = (0..4)
        .map(|i| line(corners[i], corners[(i + 1) % 4]))
        .collect();
    let spec = made(&e, &with_hole(blank, window, 20)).unwrap();
    sound(&spec);
    // Two crossings, each with a strip of the joint above the middle of the
    // sheet and one below it.
    assert_eq!(count(&spec, "sheet_crease"), 4);
    // The crease of the Flat Pattern stops at the hole.
    let blank = with_hole(
        strip(100.0, 140.0, 50.0, 130.0),
        circle(at(120.0, 95.0), 6.0),
        10,
    );
    let traced = Blank::traced(&e, &blank).map_err(|r| r.said).ok().unwrap();
    let lines = traced.crease_lines();
    assert_eq!(lines.len(), 2);
    let length: f64 = lines
        .iter()
        .map(|g| match g {
            SegmentGeometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                assert!(center[0].hypot(center[1]) < 1e-9 && (radius - 120.0).abs() < 1e-9);
                radius * (end_angle - start_angle)
            }
            other => panic!("{other:?}"),
        })
        .sum();
    // The hole takes a chord of its circle out of the arc.
    let missing = 2.0 * 120.0 * 2.0 * (3.0_f64 / 120.0).asin();
    assert!((length - (120.0 * 80_f64.to_radians() - missing)).abs() < 1e-6);
}

#[test]
fn an_edge_at_a_slant_ends_on_the_joint() {
    // A rectangle across an arc: its ends cross the line at a slant.
    let e = folded(vec![drawn_arc([0.0; 2], 120.0, 70.0, 110.0)], 90.0);
    let x = at(120.0, 70.0)[0];
    let blank = rectangle(uid(3), 0, [-x, 90.0], [x, 150.0]).unwrap();
    let spec = made(&e, &blank).unwrap();
    sound(&spec);
    assert_eq!(count(&spec, "sheet_crease"), 4);
    // Half of the strips on the joint's one side, half on its other: the
    // wall over an arc is round.
    let round = spec
        .faces
        .iter()
        .filter(|f| f.name.role == "sheet_crease")
        .all(|f| matches!(f.surface, ExactSurface::Cylinder { .. }));
    assert!(round);
}

#[test]
fn a_straight_line_drawn_in_parts_is_a_straight_fold() {
    let parts = vec![
        Curve2::Line {
            a: [0.0, 0.0],
            b: [10.0, 0.0],
        },
        Curve2::Line {
            a: [30.0, 0.0],
            b: [10.0, 0.0],
        },
    ];
    let pieces = read(parts).unwrap();
    let [one] = pieces.as_slice() else {
        panic!("{pieces:?}");
    };
    assert_eq!(one.curvature, 0.0);
    assert!((one.to - 30.0).abs() < 1e-12);
}

#[test]
fn lines_that_are_no_bend_line_are_refused() {
    let to = |a: P2, b: P2| Curve2::Line { a, b };
    let said = |curves: Vec<Curve2>| read(curves).unwrap_err();
    let corner = said(vec![
        to([0.0, 0.0], [10.0, 0.0]),
        to([10.0, 0.0], [20.0, 5.0]),
    ]);
    assert!(corner.said.contains("has a corner"), "{}", corner.said);
    assert_eq!(corner.places, vec![NoticePlace::point([10.0, 0.0, 0.0])]);
    let apart = said(vec![
        to([0.0, 0.0], [10.0, 0.0]),
        to([12.0, 0.0], [20.0, 0.0]),
    ]);
    assert!(apart.said.contains("do not join end to end"));
    let branched = said(vec![
        to([0.0, 0.0], [10.0, 0.0]),
        to([10.0, 0.0], [20.0, 0.0]),
        to([10.0, 0.0], [10.0, 9.0]),
    ]);
    assert!(branched.said.contains("meet at one point"));
    let whole = said(vec![Curve2::Circle {
        center: [0.0; 2],
        radius: 5.0,
        start: 0.0,
    }]);
    assert!(whole.said.contains("is closed"), "{}", whole.said);
    let halves = said(vec![
        drawn_arc([0.0; 2], 5.0, 0.0, 180.0),
        drawn_arc([0.0; 2], 5.0, 180.0, 360.0),
    ]);
    assert!(halves.said.contains("is closed"));
    let ellipse = said(vec![Curve2::EllipticalArc {
        center: [0.0; 2],
        major: 9.0,
        minor: 5.0,
        rotation: 0.0,
        start: 0.0,
        end: 1.0,
    }]);
    assert!(ellipse.said.contains("a spline or an ellipse"));
}

#[test]
fn a_line_that_crosses_itself_is_found() {
    // Round three quarters of a circle and straight on through its start's
    // line.
    let loop_back = read(vec![
        Curve2::Line {
            a: [10.0, -60.0],
            b: [10.0, 0.0],
        },
        drawn_arc([0.0; 2], 10.0, 0.0, 270.0),
        Curve2::Line {
            a: [0.0, -10.0],
            b: [60.0, -10.0],
        },
    ])
    .unwrap();
    let p = crosses_itself(&loop_back).expect("a crossing");
    assert!((p[0] - 10.0).abs() < 1e-9 && (p[1] + 10.0).abs() < 1e-9);
    let (curves, _) = line_arc_line();
    assert_eq!(crosses_itself(&read(curves).unwrap()), None);
}

#[test]
fn blanks_that_cannot_be_folded_are_refused() {
    let line_over = |r: f64, from: f64, to: f64| vec![drawn_arc([0.0; 2], r, from, to)];
    // Too wide on the hollow side of a small arc: the sheet reaches almost to
    // the arc's centre.
    let e = folded(line_over(20.0, 40.0, 140.0), 90.0);
    let x = at(20.0, 40.0)[0];
    let wide = rectangle(uid(3), 0, [-x, 0.3], [x, 40.0]).unwrap();
    let refusal = refused(&e, &wide);
    assert!(refusal.said.contains("too wide"), "{}", refusal.said);
    assert!(refusal.said.contains("19.25 mm"), "{}", refusal.said);
    assert!(!refusal.places.is_empty());
    // Narrower than the joint: 0.75 mm at 90 degrees.
    let e = folded(line_over(120.0, 50.0, 130.0), 90.0);
    let refusal = refused(&e, &strip(100.0, 120.5, 50.0, 130.0));
    assert!(refusal.said.contains("narrower"), "{}", refusal.said);
    assert!(refusal.said.contains("0.75 mm"), "{}", refusal.said);
    // Not across the sheet at all.
    let refusal = refused(&e, &strip(130.0, 150.0, 50.0, 130.0));
    assert!(refusal.said.contains("does not cross"), "{}", refusal.said);
    // Ending inside the sheet.
    let refusal = refused(&e, &strip(100.0, 140.0, 45.0, 130.0));
    assert!(refusal.said.contains("ends inside"), "{}", refusal.said);
    assert_eq!(refusal.places.len(), 1);
    // An edge that runs along the line.
    let near = with_hole(
        strip(100.0, 140.0, 50.0, 130.0),
        vec![
            arc([0.0; 2], 121.0, 80.0, 100.0),
            line(at(121.0, 100.0), at(120.4, 100.0)),
            arc([0.0; 2], 120.4, 80.0, 100.0),
            line(at(120.4, 80.0), at(121.0, 80.0)),
        ],
        10,
    );
    let refusal = refused(&e, &near);
    assert!(refusal.said.contains("runs along"), "{}", refusal.said);
}

#[test]
fn a_line_that_leaves_the_sheet_and_comes_back_is_refused() {
    // The line passes over a notch from the outer edge.
    let notched = region(
        uid(3),
        0,
        vec![
            arc([0.0; 2], 140.0, 50.0, 85.0),
            line(at(140.0, 85.0), at(110.0, 85.0)),
            arc([0.0; 2], 110.0, 85.0, 95.0),
            line(at(110.0, 95.0), at(140.0, 95.0)),
            arc([0.0; 2], 140.0, 95.0, 130.0),
            line(at(140.0, 130.0), at(100.0, 130.0)),
            arc([0.0; 2], 100.0, 50.0, 130.0),
            line(at(100.0, 50.0), at(140.0, 50.0)),
        ],
    )
    .unwrap();
    let e = folded(vec![drawn_arc([0.0; 2], 120.0, 50.0, 130.0)], 90.0);
    let refusal = refused(&e, &notched);
    assert!(refusal.said.contains("comes back"), "{}", refusal.said);
    assert_eq!(refusal.places.len(), 4);
}

/// An open strip of 254 degrees folded by 90 turns 359.2 degrees round (a
/// lamp shade); one of 255 would turn 360.6.
#[test]
fn a_lamp_shade_turns_just_under_a_whole_turn() {
    let shade = |degrees: f64| {
        let e = folded(vec![drawn_arc([0.0; 2], 120.0, 0.0, degrees)], 90.0);
        made(&e, &strip(100.0, 140.0, 0.0, degrees))
    };
    let spec = shade(254.0).unwrap();
    sound(&spec);
    let turned = 254_f64.to_radians() / (PI / 4.0).cos();
    assert!(turned < TAU);
    let refusal = shade(255.0).err().unwrap();
    assert!(refusal.said.contains("360.6 degrees"), "{}", refusal.said);
}

#[test]
fn sides_that_would_meet_are_refused() {
    // Two legs that part by 80 degrees in the blank: folded by 120 degrees
    // the arc between them turns 200 degrees, and the legs' sides run into
    // each other.
    let (curves, blank) = along(30.0, 100.0, [60.0, 60.0], [5.0, 32.0]);
    let refusal = refused(&folded(curves.clone(), 120.0), &blank);
    assert!(
        refusal.said.contains("run into each other"),
        "{}",
        refusal.said
    );
    assert!(!refusal.places.is_empty());
    // Folded less they stay apart.
    sound(&made(&folded(curves, 45.0), &blank).unwrap());
}
