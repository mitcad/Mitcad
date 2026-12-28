// SPDX-License-Identifier: MIT
//! Swept Flange (mitcad#6670): the section and the path made of a profile
//! and a face's edges, and their blanks against values worked out apart
//! from the model (the neutral surface's area by quadrature over the
//! section and the path).

use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_4, FRAC_PI_6};

use super::*;
use crate::Document;
use crate::sketch::geometry::dist;
use crate::test_support::def;
use crate::testing::MockKernel;
use serde_json::json;

const T: f64 = 2.0;

fn close(a: f64, b: f64, off: f64) -> bool {
    (a - b).abs() <= off
}

fn seg(start: P2, end: P2) -> BoundedCurve2 {
    BoundedCurve2::from_geometry(SegmentGeometry::Line { start, end }).unwrap()
}

/// An arc about the origin of the radius 50 between two angles, run from
/// the first.
fn arc(first: f64, last: f64) -> BoundedCurve2 {
    BoundedCurve2 {
        geometry: SegmentGeometry::Arc {
            center: [0.0, 0.0],
            radius: 50.0,
            start_angle: first.min(last),
            end_angle: first.max(last),
        },
        range: ParamSpan { first, last },
    }
}

/// `out` from the edge in the face's plane, then `down` away from the back.
fn lip(out: f64, down: f64) -> Vec<Piece> {
    vec![
        Piece::Line {
            a: [0.0, 0.0],
            b: [out, 0.0],
        },
        Piece::Line {
            a: [out, 0.0],
            b: [out, -down],
        },
    ]
}

/// The path of the stepped plate: up a step of 30 degrees, 40 long, between
/// two parallel edges of 50.
fn stepped() -> Vec<BoundedCurve2> {
    let x = 50.0 + 40.0 * FRAC_PI_6.cos();
    vec![
        seg([0.0, 0.0], [50.0, 0.0]),
        seg([50.0, 0.0], [x, 20.0]),
        seg([x, 20.0], [x + 50.0, 20.0]),
    ]
}

/// The flange's chart on the face z = 0, its back at z = 2.
fn flange(
    path: &[BoundedCurve2],
    profile: Vec<Piece>,
    [r1, k1]: [f64; 2],
    [r2, k2]: [f64; 2],
) -> Result<SweptEmbedding, String> {
    let (front, back) = built_section(profile, T, r1)?;
    let (pieces, width) = roll::across(&front, true, T, k1);
    let reach = roll::radial_extent(&front, &back);
    let path = rounded(path, reach, r2)?;
    Ok(SweptEmbedding {
        base: PanelId {
            feature: FeatureUid(3),
            slot: 0,
        },
        front_frame: SketchFrame::XY,
        front_to_back_sign: MaterialParity::Positive,
        thickness: T,
        pieces,
        k_factor: k1,
        transverse_k_factor: k2,
        runs: runs(&path.curves, reach, width)?,
    })
}

/// Along a straight edge the blank is the section developed; the
/// longitudinal radius and K-factor change it, each on its own.
#[test]
fn a_straight_flange_is_as_wide_as_its_section_is_long() {
    let path = [seg([0.0, 0.0], [100.0, 0.0])];
    for ([r, k], width) in [
        ([3.0, 0.5], 30.283_185_307_2),
        ([5.0, 0.5], 29.424_777_960_8),
        ([3.0, 0.3], 29.654_866_776_5),
    ] {
        let chart = flange(&path, lip(10.0, 20.0), [r, k], [6.0, 0.3]).unwrap();
        let map = SweptMap::new(&chart).unwrap();
        assert!(close(map.width(), width, 1e-9), "{}", map.width());
        assert!(map.forming().is_empty());
        let [a, b] = map.line_across(0, 0.5);
        assert!(dist(a, [50.0, 0.0]) <= 1e-12 && dist(b, [50.0, -width]) <= 1e-9);
    }
}

/// Round a convex quarter arc the free edge is the arc of the disc that
/// keeps the area, round a concave one of the hole that does; each K-factor
/// moves it on its own, and the arc selected stays as it is whatever the
/// transverse radius.
#[test]
fn a_curved_flange_comes_from_the_disc_or_the_hole_of_its_area() {
    let outward = [
        ([0.5, 0.5], 77.918_438_928_3, -0.217_127),
        ([0.5, 0.2], 77.756_563_227_9, -0.223_217),
        ([0.3, 0.5], 77.436_779_456_0, -0.212_261),
    ];
    let inward = [
        ([0.5, 0.5], 34.933_945_971_3, 0.230_894),
        ([0.5, 0.2], 35.088_182_927_1, 0.208_384),
        ([0.3, 0.5], 35.724_536_708_2, 0.203_655),
    ];
    let convex = (arc(0.0, FRAC_PI_2), lip(10.0, 20.0), outward);
    let concave = (arc(FRAC_PI_2, 0.0), lip(6.0, 8.0), inward);
    for (path, profile, cases) in [convex, concave] {
        for ([k1, k2], radius, strain) in cases {
            for transverse in [3.0, 9.0] {
                let chart = flange(
                    std::slice::from_ref(&path),
                    profile.clone(),
                    [3.0, k1],
                    [transverse, k2],
                )
                .unwrap();
                let map = SweptMap::new(&chart).unwrap();
                assert_eq!(map.fault(), None);
                for u in [0.0, 0.3, 1.0] {
                    let r = norm(map.line_across(0, u)[1]);
                    assert!(close(r, radius, 1e-8), "{r} for {radius}");
                }
                let forming = map.forming();
                assert!(close(forming[0].strain(), strain, 1e-5), "{forming:?}");
            }
        }
    }
}

/// The reporter's stepped plate: both steps rounded to the transverse
/// radius at the flange's nearest, the first (convex) shrunk and the second
/// (concave) stretched, each keeping its area on the blank.
#[test]
fn a_stepped_flange_keeps_its_area_at_both_turns() {
    // R1, K1, R2, K2 and the formed areas over the two turns.
    for ([r1, k1, r2, k2], areas) in [
        ([4.0, 0.4, 6.0, 0.3], [1_217.906_108, 1_020.335_973]),
        ([3.0, 0.4, 6.0, 0.3], [1_236.408_406, 1_051.714_078]),
        ([4.0, 0.5, 6.0, 0.3], [1_230.907_821, 1_043.712_446]),
        ([4.0, 0.4, 8.0, 0.3], [1_217.179_452, 1_019.609_317]),
        ([4.0, 0.4, 6.0, 0.45], [1_221.173_365, 1_023.603_230]),
    ] {
        let chart = flange(&stepped(), lip(10.0, 20.0), [r1, k1], [r2, k2]).unwrap();
        let map = SweptMap::new(&chart).unwrap();
        assert_eq!(map.fault(), None);
        let forming = map.forming();
        assert_eq!(forming.len(), 2);
        assert!(forming[0].turn < 0.0 && forming[1].turn > 0.0);
        for (f, area) in forming.iter().zip(areas) {
            assert!(close(f.inside, r2, 1e-9), "{f:?}");
            assert!(close(f.formed_area, area, 1e-5), "{f:?} for {area}");
            assert!(close(f.blank_area, area, 1e-2), "{f:?} for {area}");
        }
        // Lines across meet nowhere, and the free edge runs on unbroken.
        let edge = map.line_along(map.width());
        let numbers: Vec<u32> = edge.iter().map(|(number, _)| *number).collect();
        // Each run's straight part 1, those a turn takes 0 and 2.
        assert_eq!(numbers, [1, 2, 4, 8, 9, 10, 12, 16, 17]);
        for pair in edge.windows(2) {
            let end = BoundedCurve2::from_geometry(pair[0].1.clone())
                .unwrap()
                .ends()
                .unwrap()
                .1;
            let start = BoundedCurve2::from_geometry(pair[1].1.clone())
                .unwrap()
                .ends()
                .unwrap()
                .0;
            assert!(dist(end, start) <= 1e-6, "{end:?} {start:?}");
        }
        assert!(!crosses_itself(&blank(FeatureUid(6), &map, &chart.runs).unwrap()).unwrap());
    }
}

/// Places of the stepped flange's blank go to the flange and back, beside
/// its straight parts, over its turns and between.
#[test]
fn a_stepped_flanges_places_go_to_the_flange_and_back() {
    let chart = flange(&stepped(), lip(10.0, 20.0), [4.0, 0.4], [6.0, 0.3]).unwrap();
    let map = SweptMap::new(&chart).unwrap();
    for run in 0..chart.runs.len() {
        for u in [0.02, 0.3, 0.5, 0.8, 0.98] {
            for s in [0.5, 6.0, 11.0, 28.0] {
                let p = map.blank_point(run, u, s);
                let x = map.point(p, 1.25).unwrap();
                let (q, depth) = map.coordinates(x).unwrap();
                assert!(dist(p, q) <= 1e-7, "{run} {u} {s}: {p:?} {q:?}");
                assert!(close(depth, 1.25, 1e-7));
                assert!(close(map.distance_at(p).unwrap(), s, 1e-7));
            }
        }
    }
}

/// A profile drawn on the back gives the flange the same one drawn on the
/// front does, and one that leaves the edge at an angle starts with a bend
/// at the edge.
#[test]
fn a_profile_starts_on_either_side_of_the_edge() {
    let (front, _) = built_section(lip(10.0, 20.0), T, 3.0).unwrap();
    let on_back = vec![
        Piece::Line {
            a: [12.0, -20.0],
            b: [12.0, T],
        },
        Piece::Line {
            a: [12.0, T],
            b: [0.0, T],
        },
    ];
    let (other, _) = built_section(on_back, T, 3.0).unwrap();
    assert_eq!(front.len(), other.len());
    for (a, b) in front.iter().zip(&other) {
        assert!(dist(a.start(), b.start()) <= 1e-9 && dist(a.end(), b.end()) <= 1e-9);
    }
    // Straight up from the front, away from the back: a bend of the inside
    // radius 3 at the edge, the wall 3 out from it.
    let up = vec![Piece::Line {
        a: [0.0, 0.0],
        b: [0.0, -20.0],
    }];
    let (front, back) = built_section(up, T, 3.0).unwrap();
    assert_eq!(front.len(), 2);
    assert!(dist(front[0].start(), [0.0, 0.0]) <= 1e-9);
    assert!(dist(back[0].start(), [0.0, T]) <= 1e-9);
    assert!(dist(front[1].end(), [3.0, -20.0]) <= 1e-9);
    // Not on the edge, or back over the face.
    let off = vec![Piece::Line {
        a: [1.0, 0.0],
        b: [9.0, 0.0],
    }];
    let error = built_section(off, T, 3.0).unwrap_err();
    assert!(error.contains("does not start on the edge path"), "{error}");
    let inward = vec![Piece::Line {
        a: [0.0, 0.0],
        b: [-9.0, 0.0],
    }];
    let error = built_section(inward, T, 3.0).unwrap_err();
    assert!(error.contains("turns back over the face"), "{error}");
}

/// Radii that do not fit are refused in words before a body is made.
#[test]
fn radii_that_do_not_fit_are_refused() {
    // The step's straight part between two bends of 40.
    let error = flange(&stepped(), lip(60.0, 20.0), [4.0, 0.4], [60.0, 0.3]).unwrap_err();
    assert!(error.contains("too short for the bends"), "{error}");
    // A flange past the centre of the selected arc.
    let inward = [arc(FRAC_PI_2, 0.0)];
    let error = flange(&inward, lip(55.0, 20.0), [4.0, 0.4], [6.0, 0.3]).unwrap_err();
    assert!(error.contains("reaches the center"), "{error}");
    // One the blank has no room for, inside and out.
    let chart = flange(&inward, lip(10.0, 60.0), [4.0, 0.4], [6.0, 0.3]).unwrap();
    assert_eq!(
        SweptMap::new(&chart).unwrap().fault(),
        Some(Fault::Stretched)
    );
    // A corner beside an arc: the arc of 18 that rounds it ends 15.574 along
    // the line, on a line of 10 it does not fit.
    let path = [arc(0.0, FRAC_PI_2), seg([0.0, 50.0], [0.0, 60.0])];
    let error = flange(&path, lip(10.0, 20.0), [4.0, 0.4], [6.0, 0.3]).unwrap_err();
    assert!(error.contains("beside an arc or a curve"), "{error}");
    let path = [arc(0.0, FRAC_PI_2), seg([0.0, 50.0], [0.0, 90.0])];
    let made = rounded(&path, (0.0, 12.0), 6.0).unwrap();
    let start = made.curves[2].ends().unwrap().0;
    assert!(dist(start, [0.0, (68.0_f64.powi(2) - 324.0).sqrt()]) <= 1e-9);
    // An arc 2.5 long between two corners of 30 degrees, whose bends each take
    // about 1.6 of it.
    let half = 0.025;
    let short = arc(-FRAC_PI_2 - half, -FRAC_PI_2 + half);
    let (from, to) = short.ends().unwrap();
    let (s, c) = (FRAC_PI_6 + half).sin_cos();
    let path = [
        seg([from[0] - 50.0 * c, from[1] + 50.0 * s], from),
        short,
        seg(to, [to[0] + 50.0 * c, to[1] + 50.0 * s]),
    ];
    let error = rounded(&path, (0.0, 12.0), 6.0).err().unwrap();
    assert!(error.contains("curved part of the edge path"), "{error}");
    assert!(rounded(&path, (0.0, 12.0), 2.0).is_ok());
}

/// The path of a line, a sharp corner of 30 degrees, an arc of the radius
/// 100 that turns back by 10 degrees, a sharp corner of 20 degrees and a
/// line (mitcad#6926).
fn cornered() -> Vec<BoundedCurve2> {
    let centre = [100.0, -100.0 * FRAC_PI_6.cos()];
    let (first, last) = (4.0 * FRAC_PI_6, 11.0 * FRAC_PI_6 / 3.0);
    let end = add(centre, [100.0 * last.cos(), 100.0 * last.sin()]);
    vec![
        seg([0.0, 0.0], [50.0, 0.0]),
        BoundedCurve2 {
            geometry: SegmentGeometry::Arc {
                center: centre,
                radius: 100.0,
                start_angle: last,
                end_angle: first,
            },
            range: ParamSpan { first, last },
        },
        seg(end, [end[0] + 60.0, end[1]]),
    ]
}

/// The curves of a rounded path run on from one to the next, tangent.
fn runs_on(path: &Rounded) {
    for pair in path.curves.windows(2) {
        let (end, start) = (pair[0].ends().unwrap().1, pair[1].ends().unwrap().0);
        assert!(dist(end, start) <= 1e-9, "{end:?} {start:?}");
        assert!(corner(&pair[0], &pair[1]).unwrap().abs() <= 1e-8);
    }
}

/// The free edge of a flange's blank is unbroken and crosses nothing, and
/// places go to the flange and back beside every run.
fn lies_flat(chart: &SweptEmbedding) {
    let map = SweptMap::new(chart).unwrap();
    assert_eq!(map.fault(), None);
    let edge = map.line_along(map.width());
    for pair in edge.windows(2) {
        let ends = |g: &SegmentGeometry| {
            let c = BoundedCurve2::from_geometry(g.clone()).unwrap();
            c.ends().unwrap()
        };
        let (end, start) = (ends(&pair[0].1).1, ends(&pair[1].1).0);
        assert!(dist(end, start) <= 1e-6, "{end:?} {start:?}");
    }
    assert!(!crosses_itself(&blank(FeatureUid(6), &map, &chart.runs).unwrap()).unwrap());
    for run in 0..chart.runs.len() {
        for u in [0.02, 0.3, 0.5, 0.8, 0.98] {
            for s in [0.5, 11.0, 28.0] {
                let p = map.blank_point(run, u, s);
                let x = map.point(p, 1.25).unwrap();
                let (q, depth) = map.coordinates(x).unwrap();
                assert!(dist(p, q) <= 1e-7, "{run} {u} {s}: {p:?} {q:?}");
                assert!(close(depth, 1.25, 1e-7));
            }
        }
    }
}

/// Sharp corners beside an arc are rounded tangent to it and to the line,
/// the flange's least radius there the transverse one; the arc keeps its
/// radius, and each turn its area on the blank (mitcad#6926). Reference
/// values by quadrature, apart from the model.
#[test]
fn a_corner_beside_an_arc_is_rounded_and_the_arc_kept() {
    let made = rounded(&cornered(), (0.0, 12.0), 6.0).unwrap();
    assert_eq!(made.sources, [Some(0), None, Some(1), None, Some(2)]);
    runs_on(&made);
    let radii: Vec<f64> = made
        .curves
        .iter()
        .filter_map(|c| match c.geometry {
            SegmentGeometry::Arc { radius, .. } => Some(radius),
            _ => None,
        })
        .collect();
    assert_eq!(radii, [6.0, 100.0, 18.0]);
    // Where the first arc leaves the line and meets the picked one.
    let [from, to] = [0, 1].map(|i| made.curves[i].ends().unwrap().1);
    assert!(dist(from, [48.417_352_574_2, 0.0]) <= 1e-9, "{from:?}");
    assert!(
        dist(to, [51.337_125_070_0, 0.758_346_771_0]) <= 1e-9,
        "{to:?}"
    );

    let chart = flange(&cornered(), lip(10.0, 20.0), [4.0, 0.4], [6.0, 0.3]).unwrap();
    let map = SweptMap::new(&chart).unwrap();
    assert_eq!(map.fault(), None);
    let forming = map.forming();
    let expected = [
        (-0.508_226_593_5, 6.0, 1_224.135_942, -0.177_174),
        (0.122_311_613_3, 88.0, 328.091_522, -0.053_333),
        (0.385_914_980_2, 6.0, 991.008_284, 0.163_260),
    ];
    assert_eq!(forming.len(), expected.len());
    for (f, (turn, inside, area, strain)) in forming.iter().zip(expected) {
        assert!(close(f.turn, turn, 1e-9), "{f:?}");
        assert!(close(f.inside, inside, 1e-9), "{f:?}");
        assert!(close(f.formed_area, area, 1e-5), "{f:?}");
        assert!(close(f.blank_area, area, 1e-2), "{f:?}");
        assert!(close(f.strain(), strain, 1e-5), "{f:?}");
    }
    // The bends beside the arc, which itself turns towards the flange, are
    // laid flat over the straight run on their other side only: a centre
    // between the two would lie nearer.
    let sides: Vec<_> = chart
        .runs
        .iter()
        .filter_map(|r| r.spread.as_ref())
        .map(|z| z.leads().map(|lead| lead > 0.0))
        .collect();
    assert_eq!(sides, [[true, false], [false, false], [false, true]]);
    assert!(
        chart
            .runs
            .iter()
            .filter_map(|r| r.spread.as_ref())
            .all(|z| z.taken.is_none())
    );
    lies_flat(&chart);
}

/// An arc that leaves `p` in the direction `d` and turns left by `sweep`
/// (right where it is negative) about a centre `radius` away.
fn arc_from(p: P2, d: f64, radius: f64, sweep: f64) -> BoundedCurve2 {
    let first = d - sweep.signum() * FRAC_PI_2;
    let last = first + sweep;
    BoundedCurve2 {
        geometry: SegmentGeometry::Arc {
            center: sub(p, [radius * first.cos(), radius * first.sin()]),
            radius,
            start_angle: first.min(last),
            end_angle: first.max(last),
        },
        range: ParamSpan { first, last },
    }
}

/// A line of 60, a sharp corner of `turn` towards the flange and an arc.
fn steep(turn: f64, radius: f64, sweep: f64) -> Vec<BoundedCurve2> {
    vec![
        seg([0.0, 0.0], [60.0, 0.0]),
        arc_from([60.0, 0.0], -turn, radius, sweep.to_radians()),
    ]
}

/// Steep corners towards the flange beside an arc or a spline have a blank:
/// the turn is laid flat over the curve beside it too, and each turn keeps
/// its area (mitcad#7118). Reference values by quadrature, apart from the
/// model.
#[test]
fn a_steep_corner_is_laid_flat_over_the_curve_beside_it() {
    // Of each turn: its angle, the area and the blank's free edge.
    let beside_arcs = [
        (
            steep(FRAC_PI_4, 60.0, 90.0),
            [
                (0.684_559_722, 1_016.843_441, 24.169_671),
                (-1.469_957_885, 2_642.819_005, 114.102_297),
            ],
        ),
        (
            steep(FRAC_PI_3, 60.0, 90.0),
            [
                (0.907_922_503, 1_371.118_903, 31.125_687),
                (-1.431_521_279, 2_445.553_565, 105.593_999),
            ],
        ),
        (
            steep(FRAC_PI_2, 60.0, 90.0),
            [
                (1.337_928_149, 2_116.531_321, 48.217_909),
                (-1.337_928_149, 1_999.640_773, 86.364_455),
            ],
        ),
        (
            steep(FRAC_PI_2, 150.0, 40.0),
            [
                (1.463_447_411, 2_475.819_435, 54.456_022),
                (-0.590_782_785, 1_815.568_050, 69.192_902),
            ],
        ),
        // An arc that turns towards the flange itself.
        (
            steep(FRAC_PI_3, 150.0, -40.0),
            [
                (1.124_288_710, 3_354.624_163, 76.374_139),
                (0.621_040_542, 788.795_578, 22.707_819),
            ],
        ),
    ];
    let holds = |path: &[BoundedCurve2], turns: &[(f64, f64, f64)]| {
        let chart = flange(path, lip(10.0, 20.0), [4.0, 0.4], [6.0, 0.3]).unwrap();
        lies_flat(&chart);
        let forming = SweptMap::new(&chart).unwrap().forming();
        assert_eq!(forming.len(), turns.len());
        for (f, (turn, area, edge)) in forming.iter().zip(turns) {
            assert!(close(f.turn, *turn, 1e-8), "{f:?}");
            assert!(close(f.formed_area, *area, 1e-5), "{f:?} for {area}");
            assert!(close(f.blank_area, *area, 1e-2), "{f:?} for {area}");
            assert!(close(f.blank_edge, *edge, 1e-3), "{f:?} for {edge}");
        }
        chart
    };
    for (path, turns) in &beside_arcs {
        let chart = holds(path, turns);
        let taken = chart.runs[1].spread.as_ref().and_then(|z| z.taken);
        assert!(
            taken.is_some_and(|t| t.iter().all(|part| *part > 0.0)),
            "{taken:?}"
        );
    }
    // Between two arcs that turn away from the flange, none straight.
    let start = (-140.0_f64).to_radians();
    let from = [60.0 + 80.0 * start.cos(), 80.0 + 80.0 * start.sin()];
    let path = [
        arc_from(from, start + FRAC_PI_2, 80.0, 50.0_f64.to_radians()),
        arc_from([60.0, 0.0], -FRAC_PI_4, 60.0, FRAC_PI_3),
    ];
    holds(
        &path,
        &[
            (-0.798_924_504, 1_800.906_359, 74.255_307),
            (0.616_201_553, 721.700_514, 18.741_023),
            (-0.951_741_063, 1_658.843_360, 71.672_689),
        ],
    );
    // Beside a spline that leaves the corner at 60 degrees and turns back.
    let (s, c) = FRAC_PI_3.sin_cos();
    let pole = |along: f64, off: f64| [60.0 + along * c + off * s, off * c - along * s];
    let spline = SegmentGeometry::BSpline {
        degree: 3,
        poles: vec![
            [60.0, 0.0],
            pole(25.0, 0.0),
            pole(50.0, 6.0),
            pole(70.0, 20.0),
        ],
        weights: Vec::new(),
        knots: vec![0.0, 1.0],
        multiplicities: vec![4, 4],
        periodic: false,
    };
    let path = [
        seg([0.0, 0.0], [60.0, 0.0]),
        BoundedCurve2::from_geometry(spline).unwrap(),
    ];
    holds(
        &path,
        &[
            (0.985_164_372, 1_708.177_572, 38.267_101),
            (-0.548_692_785, 1_396.052_884, 55.135_157),
        ],
    );
}

/// Beside an arc that turns towards the flange itself, a shallow corner is
/// laid flat over the straight run alone, whose centre lies farther off, and
/// one that leaves the flange no room is refused (mitcad#7118).
#[test]
fn a_corner_with_no_room_for_the_flange_has_no_blank() {
    let made =
        |path: &[BoundedCurve2]| flange(path, lip(10.0, 20.0), [4.0, 0.4], [6.0, 0.3]).unwrap();
    let chart = made(&steep(20.0_f64.to_radians(), 60.0, -60.0));
    let z = chart.runs[1].spread.as_ref().unwrap();
    assert!(z.taken.is_none() && z.leads()[1] == 0.0, "{z:?}");
    assert!(close(z.radius, 84.650_838, 1e-6), "{z:?}");
    lies_flat(&chart);
    let chart = made(&steep(FRAC_PI_2, 60.0, -60.0));
    assert_eq!(
        SweptMap::new(&chart).unwrap().fault(),
        Some(Fault::Stretched)
    );
}

/// A shallow turn is laid flat over as much of the runs beside it as one of
/// 30 degrees, so that the area it adds spreads out: at 10 degrees the free
/// edge lies at most 1.31 mm outside the flange's own width, where it lay 6 mm
/// outside, and the less the path turns the less (mitcad#7118). Reference
/// values apart from the model.
#[test]
fn a_shallow_turn_does_not_bulge_the_free_edge() {
    let made = |degrees: f64| {
        let (s, c) = degrees.to_radians().sin_cos();
        let path = [
            seg([0.0, 0.0], [60.0, 0.0]),
            seg([60.0, 0.0], [60.0 + 60.0 * c, -60.0 * s]),
        ];
        let chart = flange(&path, lip(10.0, 20.0), [4.0, 0.4], [6.0, 0.3]).unwrap();
        lies_flat(&chart);
        SweptMap::new(&chart).unwrap()
    };
    for (degrees, bulge) in [
        (5.0, 0.596_98),
        (10.0, 1.310_80),
        (20.0, 3.213_84),
        (30.0, 6.242_82),
    ] {
        let map = made(degrees);
        let most = (0..3)
            .flat_map(|run| (0..=400).map(move |i| (run, f64::from(i) / 400.0)))
            .map(|(run, u)| {
                let [path, edge] = map.line_across(run, u);
                (dist(path, edge) - map.width()).abs()
            })
            .fold(0.0, f64::max);
        assert!(close(most, bulge, 2e-3), "{degrees}: {most} for {bulge}");
    }
    // The outline at 10 degrees: across from places of the first line, where
    // the turn starts at 40.212, and from the middle of the arc.
    let map = made(10.0);
    let length = 60.0 - 18.0 * 5.0_f64.to_radians().tan();
    for (x, edge) in [
        (30.0, [30.0, -29.539_822_37]),
        (45.0, [44.362_965_83, -30.092_869_17]),
        (50.0, [48.680_500_91, -30.490_661_63]),
        (55.0, [52.992_532_63, -30.703_628_29]),
    ] {
        let [path, across] = map.line_across(0, x / length);
        assert!(dist(path, [x, 0.0]) <= 1e-9, "{path:?}");
        assert!(dist(across, edge) <= 1e-6, "{across:?} for {edge:?}");
    }
    let [_, across] = map.line_across(1, 0.5);
    let middle = [57.305_198_35, -30.801_723_76];
    assert!(dist(across, middle) <= 1e-6, "{across:?}");
    let f = &map.forming()[0];
    assert!(close(f.formed_area, 1_121.431_537, 1e-5), "{f:?}");
    assert!(close(f.blank_area, 1_121.431_537, 1e-2), "{f:?}");
    assert!(close(f.blank_edge, 34.312_670, 1e-3), "{f:?}");
}

/// An S between two level lines, 50 along and 20 up, tangent to both.
fn wave() -> Vec<BoundedCurve2> {
    let s = SegmentGeometry::BSpline {
        degree: 3,
        poles: vec![[30.0, 0.0], [55.0, 0.0], [65.0, 20.0], [90.0, 20.0]],
        weights: Vec::new(),
        knots: vec![0.0, 1.0],
        multiplicities: vec![4, 4],
        periodic: false,
    };
    vec![
        seg([0.0, 0.0], [30.0, 0.0]),
        BoundedCurve2::from_geometry(s).unwrap(),
        seg([90.0, 20.0], [120.0, 20.0]),
    ]
}

/// Along a spline the blank keeps the formed area both ways it turns, and
/// the spline is one edge of the blank as it is of the face (mitcad#6926).
/// Reference values by quadrature, apart from the model.
#[test]
fn a_flange_along_a_spline_keeps_its_area() {
    let chart = flange(&wave(), lip(6.0, 8.0), [3.0, 0.5], [6.0, 0.3]).unwrap();
    assert_eq!(chart.runs.len(), 4);
    let map = SweptMap::new(&chart).unwrap();
    assert_eq!(map.fault(), None);
    let expected = [
        (-0.519_146_114, 494.491_668, 35.475_400, 39.251_385),
        (0.519_146_114, 417.295_101, 28.207_354, 24.457_297),
    ];
    let forming = map.forming();
    assert_eq!(forming.len(), expected.len());
    for (f, (turn, area, formed, flat)) in forming.iter().zip(expected) {
        assert!(close(f.turn, turn, 1e-7), "{f:?}");
        assert!(close(f.formed_area, area, 1e-4), "{f:?}");
        assert!(close(f.blank_area, area, 1e-2), "{f:?}");
        assert!(close(f.formed_edge, formed, 1e-5), "{f:?}");
        assert!(close(f.blank_edge, flat, 1e-3), "{f:?}");
    }
    let region = blank(FeatureUid(6), &map, &chart.runs).unwrap();
    assert!(!crosses_itself(&region).unwrap());
    let along: Vec<&MaterialEdge> = region.loops[0]
        .edges
        .iter()
        .filter(|e| (0..4).any(|i| e.piece == generated(FeatureUid(6), PATH + i)))
        .collect();
    assert_eq!(along.len(), 3);
    let spline = along
        .iter()
        .find(|e| matches!(e.curve.geometry, SegmentGeometry::BSpline { .. }))
        .unwrap();
    assert_eq!(spline.piece, generated(FeatureUid(6), PATH + 1));
    let ParamSpan { first, last } = spline.curve.range;
    assert_eq!((first.min(last), first.max(last)), (0.0, 1.0));
}

/// A sharp corner beside a spline: the rounding touches it where its normal
/// runs through the arc's centre, and the spline ends there.
#[test]
fn a_corner_beside_a_spline_is_rounded_on_the_spline() {
    let [_, spline, _] = <[BoundedCurve2; 3]>::try_from(wave()).unwrap();
    // Down to the spline's start at 45 degrees, and on along it.
    let path = [seg([0.0, 30.0], [30.0, 0.0]), spline.clone()];
    let made = rounded(&path, (0.0, 8.0), 5.0).unwrap();
    assert_eq!(made.sources, [Some(0), None, Some(1)]);
    runs_on(&made);
    let ParamSpan { first, last } = made.curves[2].range;
    assert!(first > 0.0 && first < 0.1 && last == 1.0, "{first} {last}");
    assert_eq!(made.curves[2].geometry, spline.geometry);
    assert!(matches!(
        made.curves[1].geometry,
        SegmentGeometry::Arc { radius, .. } if radius == 5.0
    ));
}

/// The Flat Pattern's bends: the section's arc along the flange, then the
/// turns across it, each with its own radius and K-factor.
#[test]
fn a_swept_flanges_bends_carry_their_own_radii_and_k_factors() {
    let chart = flange(&stepped(), lip(10.0, 20.0), [4.0, 0.4], [6.0, 0.3]).unwrap();
    let map = SweptMap::new(&chart).unwrap();
    let region = blank(FeatureUid(6), &map, &chart.runs).unwrap();
    let panel = PanelId {
        feature: FeatureUid(6),
        slot: 0,
    };
    let bends = flat_bends(
        panel,
        &chart,
        Isometry2::IDENTITY,
        SheetReferenceSide::Front,
        std::slice::from_ref(&region),
    )
    .unwrap();
    assert_eq!(bends.len(), 3);
    let along = &bends[0];
    assert!(along.curved && along.centerlines.len() > 3);
    assert!(close(along.radius, 4.0, 1e-9) && close(along.k_factor, 0.4, 1e-12));
    assert!(close(along.allowance, FRAC_PI_2 * 4.8, 1e-9));
    assert_eq!(along.direction, "up");
    // Beside the first straight part it lies where the section's arc does.
    let first = along.centerlines[0].start;
    assert!(close(first[1], -(6.0 + FRAC_PI_2 * 2.4), 1e-6), "{first:?}");
    // The lip stands towards the front: round the convex turn the front is
    // the inside, round the concave one the back.
    for (bend, angle, direction) in [
        (&bends[1], -FRAC_PI_6, "up"),
        (&bends[2], FRAC_PI_6, "down"),
    ] {
        assert!(!bend.curved && bend.centerlines.len() == 1);
        assert!(close(bend.radius, 6.0, 1e-9) && close(bend.k_factor, 0.3, 1e-12));
        assert!(close(bend.angle, angle, 1e-9) && bend.direction == direction);
        assert!(close(bend.allowance, FRAC_PI_6 * 6.6, 1e-9));
    }
    assert_eq!(
        bends.iter().map(|b| b.bend.slot).collect::<Vec<_>>(),
        [0, 1, 2]
    );
}

/// A curve that turns both ways is a run for each.
#[test]
fn a_curve_that_turns_both_ways_is_divided_between() {
    let s = BoundedCurve2::from_geometry(SegmentGeometry::BSpline {
        degree: 3,
        poles: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [80.0, 30.0]],
        weights: Vec::new(),
        knots: vec![0.0, 1.0],
        multiplicities: vec![4, 4],
        periodic: false,
    })
    .unwrap();
    let parts = one_way(&s).unwrap();
    assert_eq!(parts.len(), 2);
    assert!(close(parts[0].range.last, 0.5, 1e-6));
    let runs = runs(&parts, (0.0, 5.0), 12.0).unwrap();
    // Left, towards the face, first; then as far to the right.
    assert!(runs[0].turn < 0.0 && close(runs[0].turn, -runs[1].turn, 1e-6));
    assert_eq!(runs[0].continued, [false, true]);
}

/// What the feature refuses of picks and sketches, in words.
#[test]
fn picks_a_swept_flange_cannot_take_are_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    let rules = json!({"type": "sheet_rules", "thickness": 2, "bend_radius": 3,
        "allowance": {"type": "k_factor", "k": 0.5}, "reference_side": "front",
        "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
        "corner_relief": {"type": "round", "width": 2, "depth": 3}});
    doc.add_feature(&def(rules), None).unwrap();
    // F2: a plate 100 by 40; F4: a lip on x = 0; F5: one on the plate.
    doc.add_feature(
        &def(json!({"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [100, 0]},
            {"id": "p3", "type": "point", "at": [100, 40]},
            {"id": "p4", "type": "point", "at": [0, 40]},
            {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
            {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
            {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]})),
        None,
    )
    .unwrap();
    doc.add_feature(
        &def(
            json!({"type": "sheet_face", "rules": "F1", "profiles": [{"sketch": "F2",
            "region": "r{c5[c8,c6],c6[c5,c7],c7[c6,c8],c8[c7,c5]}"}]}),
        ),
        None,
    )
    .unwrap();
    for plane in ["yz", "xy"] {
        doc.add_feature(
            &def(json!({"type": "sketch", "plane": plane, "entities": [
                {"id": "p1", "type": "point", "at": [0, 0]},
                {"id": "p2", "type": "point", "at": [0, -10]},
                {"id": "p3", "type": "point", "at": [20, -10]},
                {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
                {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]})),
            None,
        )
        .unwrap();
    }
    let edge = |segment: &str| {
        json!({"panel": {"feature": "F3", "slot": 0},
               "curve": {"type": "sketch", "sketch": "F2", "segment": segment}})
    };
    let all = ["c5[c8,c6]", "c6[c5,c7]", "c7[c6,c8]", "c8[c7,c5]"];
    let mut refused = |sketch: &str, path: &[&str], words: &str| {
        let path: Vec<_> = path.iter().map(|s| edge(s)).collect();
        let made = doc.add_feature(
            &def(
                json!({"type": "sheet_swept_flange", "body": "F3.b0", "sketch": sketch,
                       "curves": ["c4", "c5"], "path": path}),
            ),
            None,
        );
        let said = match made {
            Err(e) => e.to_string(),
            Ok(added) => {
                let said = format!("{:?}", doc.status(added.uid));
                // A failed one blocks its sheet for those after it.
                doc.delete_feature(added.uid, false).unwrap();
                said
            }
        };
        assert!(said.contains(words), "{said}");
    };
    refused("F4", &all, "closes on itself");
    refused("F4", &[all[0], all[2]], "do not follow each other");
    refused("F5", &[all[0]], "does not stand square to the edge path");
    refused("F4", &[], "needs an edge path of at least one edge");
    refused("F4", &[all[0], all[0]], "picked more than once");
}
