// SPDX-License-Identifier: MIT
//! Sheet Cut projected along the sketch's normal (mitcad#6262), with no
//! kernel: where a wall of the sweep runs along the chosen surface, which
//! half of the sheet has the middle as its surface, and which sketch curve
//! a hit's boundary comes from. The hits themselves and the cut are the CLI
//! tests' (`cli.sheet_cut_projected`, `_bends`, `_beside`).

use super::*;
use std::f64::consts::FRAC_PI_2;

const T: f64 = 4.75;
const R: f64 = 8.0;
const DOWN: Sweep = Sweep {
    frame: SketchFrame::XY,
    direction: [0.0, 0.0, -1.0],
    start: 0.0,
    end: 60.0,
};

fn region(curves: Vec<SegmentGeometry>) -> MaterialRegion {
    let mut slot = 0;
    let mut found = regions(FeatureUid(9), &mut slot, curves).expect("a closed outline");
    assert_eq!(found.len(), 1);
    found.remove(0)
}

fn rectangle([x0, y0]: [f64; 2], [x1, y1]: [f64; 2]) -> MaterialRegion {
    let line = |start: [f64; 2], end: [f64; 2]| SegmentGeometry::Line { start, end };
    region(vec![
        line([x0, y0], [x1, y0]),
        line([x1, y0], [x1, y1]),
        line([x1, y1], [x0, y1]),
        line([x0, y1], [x0, y0]),
    ])
}

fn circle(center: [f64; 2], radius: f64) -> MaterialRegion {
    region(vec![SegmentGeometry::Circle {
        center,
        radius,
        start: 0.0,
    }])
}

/// A flange standing down from z = -12.75 to -40 with its front at x = 0,
/// the material towards -x, y from 0 to 40.
fn flange() -> SheetPatch {
    SheetPatch {
        domain: SheetDomainRef::Panel(PanelId {
            feature: FeatureUid(3),
            slot: 0,
        }),
        regions: vec![rectangle([0.0, 0.0], [40.0, 27.25])],
        embedding: SheetEmbedding::Plane {
            // x along y, y down: the normal is (0,1,0) x (0,0,-1) = -x.
            front_frame: SketchFrame {
                origin: [0.0, 0.0, -12.75],
                x_axis: [0.0, 1.0, 0.0],
                y_axis: [0.0, 0.0, -1.0],
            },
            front_to_back_sign: MaterialParity::Positive,
        },
    }
}

/// The bend beside it, a quarter from the top (at x = -12.75) to the
/// flange, its front outside.
fn bend() -> SheetPatch {
    let neutral = R + 0.42 * T;
    SheetPatch {
        domain: SheetDomainRef::Bend(BendId {
            feature: FeatureUid(3),
            slot: 0,
        }),
        regions: vec![rectangle([0.0, 0.0], [neutral * FRAC_PI_2, 40.0])],
        embedding: SheetEmbedding::Cylinder(CylinderEmbedding {
            centre: [-12.75, 0.0, -12.75],
            axis: [0.0, 1.0, 0.0],
            radial_start: [0.0, 0.0, 1.0],
            angular_direction: [1.0, 0.0, 0.0],
            inside_radius: R,
            neutral_radius: neutral,
            angle_extent: FRAC_PI_2,
            inner_is_front: false,
        }),
    }
}

fn grazes(sweep: &Sweep, profile: &MaterialRegion, patch: &SheetPatch, depth: f64) -> bool {
    sweep.grazes(profile, patch, depth, T).expect("an answer")
}

#[test]
fn an_edge_on_a_flanges_surface_is_not_projected_onto_it() {
    let on = rectangle([-20.0, 10.0], [0.0, 16.0]);
    // On the front: not defined there; the middle and the back are apart.
    assert!(grazes(&DOWN, &on, &flange(), 0.0));
    assert!(!grazes(&DOWN, &on, &flange(), T / 2.0));
    assert!(!grazes(&DOWN, &on, &flange(), T));
    // Past the flange, or short of it: its sides cross the surface.
    assert!(!grazes(
        &DOWN,
        &rectangle([-20.0, 10.0], [5.0, 16.0]),
        &flange(),
        0.0
    ));
    assert!(!grazes(
        &DOWN,
        &rectangle([-20.0, 10.0], [-6.0, 16.0]),
        &flange(),
        0.0
    ));
    // Beside the flange's material, or beyond the cut's extent.
    assert!(!grazes(
        &DOWN,
        &rectangle([-20.0, 50.0], [0.0, 56.0]),
        &flange(),
        0.0
    ));
    let short = Sweep { end: 10.0, ..DOWN };
    assert!(!grazes(&short, &on, &flange(), 0.0));
    // A circle touching the plane from beside it.
    assert!(grazes(&DOWN, &circle([-3.0, 20.0], 3.0), &flange(), 0.0));
    assert!(!grazes(&DOWN, &circle([-2.0, 20.0], 3.0), &flange(), 0.0));
}

#[test]
fn an_edge_on_a_bends_outline_is_not_projected_onto_it() {
    // The bend's front ends at the flange, its outline seen from above.
    let on = rectangle([-20.0, 10.0], [0.0, 16.0]);
    assert!(grazes(&DOWN, &on, &bend(), 0.0));
    assert!(!grazes(&DOWN, &on, &bend(), T));
    // An edge in the bend, clear of the outline.
    assert!(!grazes(
        &DOWN,
        &rectangle([-20.0, 10.0], [-2.0, 16.0]),
        &bend(),
        0.0
    ));
    // The back's outline lies a thickness further in.
    let inner = rectangle([-20.0, 10.0], [-T, 16.0]);
    assert!(grazes(&DOWN, &inner, &bend(), T));
    assert!(!grazes(&DOWN, &inner, &bend(), 0.0));
}

#[test]
fn a_sweep_along_a_bends_axis_runs_along_it_where_it_touches() {
    // Seen along y, on XZ (its y along -z), the front is a quarter circle
    // of radius 12.75 about x = -12.75, z = -12.75.
    let along = Sweep {
        frame: SketchFrame {
            origin: [0.0, -5.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, -1.0],
        },
        direction: [0.0, 1.0, 0.0],
        start: 0.0,
        end: 60.0,
    };
    // A circle inside it, touching it at 45 degrees.
    let shift = (12.75 - 2.0) * std::f64::consts::FRAC_1_SQRT_2;
    let touching = circle([-12.75 + shift, 12.75 - shift], 2.0);
    assert!(grazes(&along, &touching, &bend(), 0.0));
    let across = circle([-12.75 + shift + 1.0, 12.75 - shift], 2.0);
    assert!(!grazes(&along, &across, &bend(), 0.0));
}

#[test]
fn the_middle_is_a_surface_of_each_half() {
    for inner_is_front in [false, true] {
        let mut bent = bend();
        if let SheetEmbedding::Cylinder(c) = &mut bent.embedding {
            c.inner_is_front = inner_is_front;
        }
        let charts = [flange(), bent];
        for p in [[3.0, 4.0], [11.0, 20.0]] {
            for (k, chart) in charts.iter().enumerate() {
                let middle = chart_point(&chart.embedding, p, T / 2.0, T);
                let (front, back) = (&halved(&charts, T, false)[k], &halved(&charts, T, true)[k]);
                // The front half's back and the back half's front.
                for (half, depth) in [(front, T / 2.0), (back, 0.0)] {
                    let q = chart_point(&half.embedding, p, depth, T / 2.0);
                    assert!(norm(sub(q, middle)) < 1e-12, "{q:?} {middle:?}");
                }
                let start = chart_point(&chart.embedding, p, 0.0, T);
                let end = chart_point(&chart.embedding, p, T, T);
                assert!(norm(sub(chart_point(&front.embedding, p, 0.0, T / 2.0), start)) < 1e-12);
                assert!(norm(sub(chart_point(&back.embedding, p, T / 2.0, T / 2.0), end)) < 1e-12);
            }
        }
    }
}

#[test]
fn a_hits_boundary_is_named_by_the_curve_it_comes_from() {
    // The slot x = -20..-2, y = 10..16 on the bend's front: its end at
    // x = -2 lies at the bend angle asin(10.75 / 12.75).
    let profile = rectangle([-20.0, 10.0], [-2.0, 16.0]);
    let neutral = R + 0.42 * T;
    let u = neutral * (10.75f64 / 12.75).asin();
    let hit = rectangle([0.0, 10.0], [u, 16.0]);
    let bend = bend();
    let of = profile_of(&DOWN, std::slice::from_ref(&profile), &hit, &bend, 0.0, T);
    assert_eq!(of, Ok(Some(0)));
    let elsewhere = rectangle([0.0, 20.0], [u, 26.0]);
    let of = profile_of(
        &DOWN,
        std::slice::from_ref(&profile),
        &elsewhere,
        &bend,
        0.0,
        T,
    );
    assert_eq!(of, Ok(None));
    let (mut pieces, mut slot) = (BTreeMap::new(), 0);
    let named = named_by_profile(
        FeatureUid(12),
        &DOWN,
        Some(&profile),
        &mut pieces,
        hit,
        &bend,
        (0.0, T),
        &mut slot,
    )
    .expect("names");
    let sources: Vec<&SheetCurveId> = profile.loops[0]
        .edges
        .iter()
        .map(|e| &e.piece.curve)
        .collect();
    let mut from_profile = 0;
    for edge in &named.loops[0].edges {
        let (a, b) = edge.curve.ends().expect("ends");
        if a[0].abs() < 1e-9 && b[0].abs() < 1e-9 {
            // The chart's own boundary, on the tangent line.
            assert!(!sources.contains(&&edge.piece.curve));
        } else {
            assert!(sources.contains(&&edge.piece.curve), "{edge:?}");
            from_profile += 1;
        }
    }
    assert_eq!((from_profile, pieces.len()), (3, 3));
    // The same curves met again elsewhere are further pieces of them.
    let again = named_by_profile(
        FeatureUid(12),
        &DOWN,
        Some(&profile),
        &mut pieces,
        rectangle([0.0, 10.0], [u, 16.0]),
        &bend,
        (0.0, T),
        &mut slot,
    )
    .expect("names");
    assert_eq!(
        again.loops[0]
            .edges
            .iter()
            .filter(|e| e.piece.piece == 1)
            .count(),
        3
    );
}
