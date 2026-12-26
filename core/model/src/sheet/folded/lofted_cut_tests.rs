// SPDX-License-Identifier: MIT
//! Notches in a Lofted Flange's chart (mitcad#2575): cut edges joined into
//! chains, their ends placed on the chart's boundary, and the boundary
//! between them that closes the material taken away.

use super::*;
use crate::ids::FeatureUid;

/// The square 10 x 10 at the origin, anticlockwise.
fn square() -> MaterialRegion {
    let mut region = super::super::super::polygon(
        FeatureUid(1),
        0,
        &[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
    )
    .expect("a square");
    super::super::super::develop::orient(&mut region).expect("oriented");
    region
}

fn line(a: [f64; 2], b: [f64; 2]) -> SegmentGeometry {
    SegmentGeometry::Line { start: a, end: b }
}

fn ends(curves: &[SegmentGeometry]) -> Vec<([f64; 2], [f64; 2])> {
    curves
        .iter()
        .map(|g| {
            BoundedCurve2::from_geometry(g.clone())
                .and_then(|c| c.ends())
                .expect("ends")
        })
        .collect()
}

#[test]
fn a_notch_is_an_open_chain_from_edge_to_edge() {
    // A U-shaped notch at the bottom edge, its pieces in any order and way.
    let curves = vec![
        line([6.0, 3.0], [4.0, 3.0]),
        line([4.0, 0.0], [4.0, 3.0]),
        line([6.0, 0.0], [6.0, 3.0]),
    ];
    let chains = joined(&ends(&curves));
    assert_eq!(chains.len(), 1);
    let chain = &chains[0];
    assert!(!chain.closed);
    assert_eq!(chain.items.len(), 3);
    let mut found = [chain.start, chain.end];
    found.sort_by(|a, b| a[0].total_cmp(&b[0]));
    assert!(
        near2(found[0], [4.0, 0.0]) && near2(found[1], [6.0, 0.0]),
        "{found:?}"
    );
    // A hole closes.
    let hole = vec![
        line([2.0, 2.0], [3.0, 2.0]),
        line([3.0, 3.0], [3.0, 2.0]),
        line([3.0, 3.0], [2.0, 2.0]),
    ];
    let chains = joined(&ends(&hole));
    assert_eq!(chains.len(), 1);
    assert!(chains[0].closed);
}

#[test]
fn a_notch_closes_along_the_boundary_between_its_ends() {
    let region = square();
    let regions = [region];
    let at = |p: [f64; 2]| {
        place_on(&regions, p)
            .expect("placed")
            .expect("on the boundary")
    };
    let (a, b) = (at([4.0, 0.0]), at([6.0, 0.0]));
    assert_eq!((a.region, a.lp, b.region, b.lp), (0, 0, 0, 0));
    // Anticlockwise, b lies ahead of a on the bottom edge.
    let lp = &regions[0].loops[0];
    let n = lp.edges.len() as f64;
    assert!(
        ((b.at - a.at).rem_euclid(n) - 0.2).abs() < 1e-12,
        "{a:?} {b:?}"
    );
    // From a on to b: the bottom edge between them.
    let pieces = along(lp, a.at, b.at).expect("along").0;
    assert_eq!(pieces.len(), 1);
    let (p, q) = BoundedCurve2::from_geometry(pieces[0].clone())
        .and_then(|c| c.ends())
        .expect("ends");
    let mut xs = [p[0], q[0]];
    xs.sort_by(f64::total_cmp);
    assert!((xs[0] - 4.0).abs() < 1e-12 && (xs[1] - 6.0).abs() < 1e-12);
    assert!(p[1].abs() < 1e-12 && q[1].abs() < 1e-12);
    // From b on round to a: the rest of the outline, past three corners.
    let rest = along(lp, b.at, a.at).expect("along").0;
    assert_eq!(rest.len(), 5);
    assert!(near2(loop_point(lp, a.at).expect("a point"), [4.0, 0.0]));
    // A point off the boundary has no place.
    assert!(place_on(&regions, [5.0, 5.0]).expect("placed").is_none());
}

/// mitcad#5373: a cut's edge that ends nanometres before the chart's
/// corner closes along the boundary with no piece shorter than the
/// sheet's tolerance (the face would take its ends as one vertex), the
/// pieces still meeting within it from the cut's end to the next start.
#[test]
fn a_cut_ending_nanometres_from_a_corner_closes_without_a_piece_of_no_length() {
    use crate::sheet::TOLERANCE;
    use crate::sketch::geometry::dist;
    let regions = [square()];
    let lp = &regions[0].loops[0];
    let at = |p: [f64; 2]| {
        place_on(&regions, p)
            .expect("placed")
            .expect("on the boundary")
    };
    for off in [3e-8, 3e-7, 1e-3] {
        let (a, b) = (at([10.0 - off, 0.0]), at([10.0, 3.0]));
        let outline = closing(lp, &a, &b).expect("closed");
        let mut end = a.point;
        let mut length = 0.0;
        for (p, q) in ends(&outline) {
            let piece = dist(p, q);
            assert!(piece > TOLERANCE, "{off}: a piece of {piece} mm");
            // Each piece either way round, on from where the last ended.
            let (p, q) = if dist(end, p) <= dist(end, q) {
                (p, q)
            } else {
                (q, p)
            };
            assert!(dist(end, p) <= TOLERANCE, "{off}: a gap at {p:?}");
            length += piece;
            end = q;
        }
        assert!(dist(end, b.point) <= TOLERANCE, "{off}: ends at {end:?}");
        assert!(
            (length - 3.0 - off).abs() <= TOLERANCE,
            "{off}: {length} mm long"
        );
    }
}

#[test]
fn earlier_cuts_lie_on_the_boundary() {
    let regions = [square()];
    assert!(on_boundary(&line([2.0, 0.0], [7.0, 0.0]), &regions).expect("checked"));
    assert!(!on_boundary(&line([2.0, 0.0], [2.0, 3.0]), &regions).expect("checked"));
}

/// A contour roll's chart (mitcad#5356): a flat ring a quarter turn about
/// the y axis, from r 20 out to r 60 at y 0, the material below it (the
/// back at y -2), developed at the neutral radius 40: chart x is the angle
/// turned times 40, chart y the distance from the axis less 20.
fn ring() -> RolledEmbedding {
    RolledEmbedding {
        centre: [0.0; 3],
        axis: [0.0, 1.0, 0.0],
        radial_start: [1.0, 0.0, 0.0],
        angular_direction: [0.0, 0.0, 1.0],
        angle_extent: std::f64::consts::FRAC_PI_2,
        neutral_radius: 40.0,
        pieces: vec![RolledPiece {
            start: [20.0, 0.0],
            end: [60.0, 0.0],
            centre: None,
            sweep: 0.0,
            from: 0.0,
            to: 40.0,
        }],
        material_left: false,
        k_factor: 0.5,
        path: Vec::new(),
        opened: Vec::new(),
    }
}

fn near3(a: V3, b: V3) -> bool {
    distance(a, b) <= 1e-9
}

#[test]
fn a_rolls_points_are_located_on_its_chart() {
    let r = ring();
    let surface = Developed::Rolled(r.clone());
    // On the front and on the back, with the material direction there.
    let front = surface
        .locate(r.point([10.0, 15.0], 0.0), 0.0, 1.0)
        .expect("on the front");
    assert!(near2(front.chart, [10.0, 15.0]), "{front:?}");
    assert!(front.depth.abs() < 1e-9, "{front:?}");
    assert!(near3(front.front_to_back, [0.0, -1.0, 0.0]), "{front:?}");
    let back = surface
        .locate(r.point([10.0, 15.0], 2.0), 2.0, 1.0)
        .expect("on the back");
    assert!((back.depth - 2.0).abs() < 1e-9, "{back:?}");
    // Back into the body.
    assert!(near3(
        surface.point([10.0, 15.0], 2.0),
        r.point([10.0, 15.0], 2.0)
    ));
    // Past the ring's outer edge in its plane: off the roll, not on its
    // front.
    assert!(
        surface
            .locate(r.placed([70.0, 0.0], 0.25), 0.0, 1.0)
            .is_none()
    );
}

#[test]
fn a_rolls_cut_edges_are_laid_as_lines_or_splines() {
    let r = ring();
    let surface = Developed::Rolled(r.clone());
    // A radial edge 0.3 rad round, from r 30 out to r 50: a line across
    // the chart at x 12, from y 10 to y 30.
    let curve = Curve3::Line {
        start: r.placed([30.0, 0.0], 0.3),
        end: r.placed([50.0, 0.0], 0.3),
    };
    let points = sampled(&curve, [0.0, 1.0]).expect("sampled");
    match charted(&surface, &curve, [0.0, 1.0], &points, 1.0).expect("laid") {
        SegmentGeometry::Line { start, end } => {
            assert!(near2(start, [12.0, 10.0]) && near2(end, [12.0, 30.0]));
        }
        other => panic!("a line: {other:?}"),
    }
    // A circle of radius 5 on the ring's front about r 40 at 0.5 rad: the
    // ring's map bends it, a closed spline through its points laid.
    let circle = Curve3::Conic {
        center: r.placed([40.0, 0.0], 0.5),
        normal: [0.0, 1.0, 0.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 5.0,
        minor: 5.0,
        start: 0.0,
        end: std::f64::consts::TAU,
        closed: true,
    };
    let points = sampled(&circle, [0.0, 1.0]).expect("sampled");
    let laid = charted(&surface, &circle, [0.0, 1.0], &points, 1.0).expect("laid");
    assert!(!matches!(laid, SegmentGeometry::Line { .. }), "{laid:?}");
    let (a, b) = BoundedCurve2::from_geometry(laid)
        .and_then(|c| c.ends())
        .expect("ends");
    assert!(near2(a, b), "{a:?} {b:?}");
}

#[test]
fn laid_points_on_a_line_in_order_are_one() {
    let line = chart_line(&[[0.0, 0.0], [1.0, 1.0], [3.0, 3.0]]).expect("a line");
    assert!(matches!(line, SegmentGeometry::Line { start, end }
        if near2(start, [0.0, 0.0]) && near2(end, [3.0, 3.0])));
    // Off the line, back along it, or closed: no line.
    assert!(chart_line(&[[0.0, 0.0], [1.0, 1.1], [3.0, 3.0]]).is_none());
    assert!(chart_line(&[[0.0, 0.0], [2.0, 2.0], [1.0, 1.0], [3.0, 3.0]]).is_none());
    assert!(chart_line(&[[0.0, 0.0], [1.0, 0.0], [0.0, 0.0]]).is_none());
}

/// mitcad#6670: a round hole across the edge a swept flange starts at is
/// two halves, each ending on the edge itself. Ends off it by the sheet's
/// tolerance left an edge of that length, and the sheet had no Flat Pattern.
#[test]
fn a_hole_across_a_swept_flanges_edge_is_divided_on_the_edge() {
    let start = [0.0, 0.0];
    let flange = SweptEmbedding {
        base: PanelId {
            feature: FeatureUid(3),
            slot: 0,
        },
        front_frame: SketchFrame::XY,
        front_to_back_sign: MaterialParity::Positive,
        thickness: 2.0,
        pieces: vec![crate::sheet::RolledPiece {
            start,
            end: [10.0, 0.0],
            centre: None,
            sweep: 0.0,
            from: 0.0,
            to: 10.0,
        }],
        k_factor: 0.5,
        transverse_k_factor: 0.5,
        runs: vec![crate::sheet::SweptRun {
            curve: BoundedCurve2::from_geometry(line(start, [50.0, 0.0])).expect("a line"),
            turn: 0.0,
            inside: 0.0,
            outside: 0.0,
            continued: [false, false],
            spread: None,
        }],
    };
    let map = SweptMap::new(&flange).expect("a map");
    let charts = [(flange.base, Developed::Swept(Box::new(map)))];
    // From a point on the edge round, and from one off it.
    for (from, count) in [(0.0_f64, 2), (1.0, 3)] {
        let circle = Curve3::Conic {
            center: [20.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [from.cos(), from.sin(), 0.0],
            major: 4.0,
            minor: 4.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        };
        let parts = parted(&charts, &circle);
        assert_eq!(parts.len(), count, "{parts:?}");
        for pair in parts.windows(2) {
            assert!((pair[0][1] - pair[1][0]).abs() < 1e-15, "{parts:?}");
            let p = point_at(&circle, pair[0][1]).expect("a point");
            assert!(p[1].abs() < 1e-10, "{p:?}");
        }
    }
}
