// SPDX-License-Identifier: MIT
//! The map of a Swept Flange (mitcad#6670) on charts written out by hand;
//! those a profile and a path make are in `swept_tests.rs`.

use super::*;
use crate::ids::FeatureUid;
use crate::sheet::{MaterialParity, PanelId, SweptRun};
use std::f64::consts::FRAC_PI_2;

fn close(a: f64, b: f64, off: f64) -> bool {
    (a - b).abs() <= off
}

/// A wall 10 high straight down from the edge of a quarter disc of radius
/// 50 (without thickness in its lateral place: the neutral line on the
/// front), its path the whole arc.
fn cup(out: f64, high: f64) -> SweptEmbedding {
    let line = |start: P2, end: P2, from: f64| RolledPiece {
        start,
        end,
        centre: None,
        sweep: 0.0,
        from,
        to: from + dist(start, end),
    };
    SweptEmbedding {
        base: PanelId {
            feature: FeatureUid(3),
            slot: 0,
        },
        front_frame: SketchFrame::XY,
        front_to_back_sign: MaterialParity::Positive,
        thickness: 2.0,
        pieces: vec![
            line([0.0, 0.0], [out, 0.0], 0.0),
            line([out, 0.0], [out, -high], out),
        ],
        k_factor: 0.5,
        transverse_k_factor: 0.0,
        runs: vec![SweptRun {
            curve: crate::sheet::BoundedCurve2 {
                geometry: SegmentGeometry::Arc {
                    center: [0.0, 0.0],
                    radius: 50.0,
                    start_angle: 0.0,
                    end_angle: FRAC_PI_2,
                },
                range: crate::sheet::ParamSpan {
                    first: 0.0,
                    last: FRAC_PI_2,
                },
            },
            turn: -FRAC_PI_2,
            inside: 50.0,
            outside: 50.0 + out + 2.0,
            continued: [false, false],
            spread: Some(SweptSpread {
                centre: [0.0, 0.0],
                radius: 50.0,
                start: [1.0, 0.0],
                lead: 0.0,
                sides: [true; 2],
                excess: 0.0,
                taken: None,
            }),
        }],
    }
}

/// The blank of a drawn cup: a bottom of diameter `d` and a wall `h` high
/// come from a disc of the diameter `D`, `D^2 = d^2 + 4 d h`. The flange's
/// neutral line is at the front with the transverse K-factor 0.
#[test]
fn a_cups_wall_comes_from_the_disc_that_keeps_its_area() {
    let chart = cup(10.0, 20.0);
    let map = SweptMap::new(&chart).unwrap();
    assert_eq!(map.fault(), None);
    let (d, h): (f64, f64) = (120.0, 20.0);
    let blank = (d * d + 4.0 * d * h).sqrt() / 2.0;
    for u in [0.0, 0.25, 0.7, 1.0] {
        let [path, edge] = map.line_across(0, u);
        assert!(close(norm(path), 50.0, 1e-9));
        assert!(close(norm(edge), blank, 1e-9), "{edge:?} for {blank}");
    }
    let formed = &map.forming()[0];
    let area = FRAC_PI_2 * (blank * blank - 2500.0) / 2.0;
    assert!(close(formed.formed_area, area, 1e-9 * area));
    assert!(close(formed.blank_area, area, 1e-5 * area));
    // The free edge on the disc's rim, drawn in to the wall.
    assert!(close(formed.strain(), 60.0 / blank - 1.0, 1e-5));
}

/// A place on the blank, its place on the formed flange, and back.
#[test]
fn a_place_goes_to_the_flange_and_back() {
    let map = SweptMap::new(&cup(10.0, 20.0)).unwrap();
    for (angle, radius) in [(0.1_f64, 52.0_f64), (0.8, 57.0), (1.5, 71.0)] {
        let p = [radius * angle.cos(), radius * angle.sin()];
        for depth in [0.0, 0.5, 2.0] {
            let x = map.point(p, depth).unwrap();
            let (q, d) = map.coordinates(x).unwrap();
            assert!(dist(p, q) <= 1e-9 && close(d, depth, 1e-9), "{p:?} {q:?}");
        }
        // At the same angle about the axis.
        let x = map.point(p, 0.0).unwrap();
        assert!(close(x[1].atan2(x[0]), angle, 1e-12));
        let [_, a, b, back] = map.tangent(p).unwrap();
        assert!(close(dot3(a, b), 0.0, 1e-12) && close(dot3(a, back), 0.0, 1e-12));
    }
    // Beside the arc's ends and inside the disc there is no flange.
    assert!(map.point([55.0, -1.0], 0.0).is_none());
    assert!(map.point([40.0, 5.0], 0.0).is_none());
}

/// The length a turn is laid flat over, less what its lines across sweep
/// at the path: none without straight parts, and for a turn taken over
/// straight parts alone what the corner's two sides have over the arc.
#[test]
fn the_excess_is_the_paths_length_over_the_lines_across_it() {
    assert_eq!(excess(0.5, 20.0, 20.0, 0.0), 0.0);
    // By an independent quadrature (30 degrees, the arc of radius 18
    // spread to a centre 75.7079 away, 15.4628 along each side).
    let turn = std::f64::consts::PI / 6.0;
    let (arc, radius) = (18.0, 75.707_963_267_948_97);
    let lead = (radius - arc) * (turn / 2.0).tan();
    assert!(close(lead, 15.462_802, 1e-6));
    assert!(close(excess(turn, arc, radius, lead), 0.274_630, 1e-6));
    // Along the run on one side only (mitcad#6926): a turn of the radius 18
    // by 0.385915 to a centre 55.8496 behind its own.
    let (turn, apart) = (0.385_914_980_205_091_6_f64, 55.849_555_921_538_75);
    let (radius, lead) = (18.0 + apart * turn.cos(), apart * turn.sin());
    let got = excess_beside(turn, 18.0, radius, lead);
    assert!(close(got, 0.404_548_561_5, 1e-9), "{got}");
}

/// Over parts of any curves the excess is the one between two straight runs
/// where they are straight, and none where the lines from the centre would
/// not run on along the path (mitcad#7118).
#[test]
fn the_excess_over_any_curves_is_that_between_straight_ones() {
    let turn = std::f64::consts::PI / 6.0;
    let (arc, radius) = (18.0, 75.707_963_267_948_97);
    let lead = (radius - arc) * (turn / 2.0).tan();
    let line = |start: P2, end: P2| {
        crate::sheet::BoundedCurve2::from_geometry(SegmentGeometry::Line { start, end }).unwrap()
    };
    // Along +x to the origin, round to the right about (0, -18), and on.
    let end = [arc * turn.sin(), arc * (turn.cos() - 1.0)];
    let on = add(end, scale([turn.cos(), -turn.sin()], lead));
    let runs = [
        line([-lead, 0.0], [0.0, 0.0]),
        crate::sheet::BoundedCurve2 {
            geometry: SegmentGeometry::Arc {
                center: [0.0, -arc],
                radius: arc,
                start_angle: FRAC_PI_2 - turn,
                end_angle: FRAC_PI_2,
            },
            range: ParamSpan {
                first: FRAC_PI_2,
                last: FRAC_PI_2 - turn,
            },
        },
        line(end, on),
    ];
    let curves: Vec<Curve2> = runs.iter().map(|r| r.support().unwrap()).collect();
    let parts: Vec<(&Curve2, ParamSpan)> = curves
        .iter()
        .zip(&runs)
        .map(|(c, r)| (c, r.range))
        .collect();
    let centre = [-lead, -radius];
    let got = excess_over(&parts, centre, 1.0).unwrap();
    assert!(close(got, excess(turn, arc, radius, lead), 1e-9), "{got}");
    assert_eq!(excess_over(&parts, centre, -1.0), None);
}
