// SPDX-License-Identifier: MIT
//! Swept Flange (mitcad#6670): the section and the path made of a profile
//! and a face's edges, and their blanks against values worked out apart
//! from the model (the neutral surface's area by quadrature over the
//! section and the path).

use std::f64::consts::{FRAC_PI_2, FRAC_PI_6};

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
    // A corner beside an arc.
    let path = [arc(0.0, FRAC_PI_2), seg([0.0, 50.0], [0.0, 90.0])];
    let error = flange(&path, lip(10.0, 20.0), [4.0, 0.4], [6.0, 0.3]).unwrap_err();
    assert!(error.contains("beside an arc or a curve"), "{error}");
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
