// SPDX-License-Identifier: MIT
//! Trace Image's fitting (mitcad#2674): synthetic images (a square, a
//! circle, an L with a fillet, a wavy blob) traced by `mitcad-image-trace`
//! and fitted into lines, arcs, circles and splines within the tolerance,
//! with their relations, and put into a sketch.

use mitcad_image_trace::{Detect, Grey, TraceInput, TraceOptions, trace};

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::P2;
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::trace_fit::{FitOptions, Piece, Relation, TracePlan, insert, plan};
use crate::{ConstraintKind, EntityKind};

/// The size of a pixel in these tests, mm.
const PIXEL: f64 = 0.5;

/// An image of `w × h` pixels: ink where `inside` holds, each pixel the
/// share of its area covered (4 × 4 samples).
fn render(w: usize, h: usize, inside: &dyn Fn(f64, f64) -> bool) -> Grey {
    let mut values = vec![1.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut covered = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f64 + (sx as f64 + 0.5) / 4.0;
                    let py = y as f64 + (sy as f64 + 0.5) / 4.0;
                    covered += usize::from(inside(px, py));
                }
            }
            values[y * w + x] = 1.0 - covered as f32 / 16.0;
        }
    }
    Grey {
        width: w,
        height: h,
        values,
    }
}

/// A pixel's place in the sketch: `u` along x, `v` down.
fn to_sketch(p: [f64; 2]) -> P2 {
    [p[0] * PIXEL, -p[1] * PIXEL]
}

fn options(splines: bool) -> FitOptions {
    FitOptions {
        tolerance: 0.25,
        corner_angle: 30.0,
        splines,
        pixel: PIXEL,
        constraints: true,
    }
}

/// The image's outlines in the sketch's coordinates.
fn traced(grey: &Grey) -> Vec<(Vec<P2>, bool)> {
    let traced = trace(
        grey,
        &TraceInput::Whole,
        &TraceOptions {
            detect: Detect::Outline,
            ..TraceOptions::default()
        },
    )
    .expect("traced");
    traced
        .paths
        .iter()
        .map(|p| (p.points.iter().map(|q| to_sketch(*q)).collect(), p.closed))
        .collect()
}

/// The image's outlines fitted.
fn fitted(grey: &Grey, fit: &FitOptions) -> TracePlan {
    plan(&traced(grey), fit)
}

fn near(a: P2, b: P2, within: f64) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= within
}

fn ends(plan: &TracePlan) -> Vec<P2> {
    plan.paths
        .iter()
        .flat_map(|p| &p.pieces)
        .filter_map(|piece| match piece {
            Piece::Line { start, .. } | Piece::Arc { start, .. } => Some(*start),
            _ => None,
        })
        .collect()
}

#[test]
fn a_square_is_four_lines_with_sharp_corners_horizontal_and_vertical() {
    let grey = render(80, 80, &|x, y| {
        (20.0..60.0).contains(&x) && (20.0..60.0).contains(&y)
    });
    let plan = fitted(&grey, &options(true));
    assert_eq!(plan.paths.len(), 1);
    assert!(plan.paths[0].closed);
    assert_eq!(plan.counts(), [4, 0, 0, 0], "{plan:?}");
    assert!(plan.deviation <= plan.tolerance, "{}", plan.deviation);
    // The corners where the sides cross, not cut off.
    let corners = ends(&plan);
    for expected in [[10.0, -10.0], [30.0, -10.0], [30.0, -30.0], [10.0, -30.0]] {
        assert!(
            corners.iter().any(|c| near(*c, expected, 0.1)),
            "{expected:?} in {corners:?}"
        );
    }
    let h = plan
        .relations
        .iter()
        .filter(|r| matches!(r, Relation::Horizontal(..)))
        .count();
    let v = plan
        .relations
        .iter()
        .filter(|r| matches!(r, Relation::Vertical(..)))
        .count();
    assert_eq!((h, v), (2, 2));
}

#[test]
fn a_circle_is_one_circle() {
    let grey = render(80, 80, &|x, y| (x - 40.0).hypot(y - 40.0) < 25.0);
    let plan = fitted(&grey, &options(true));
    assert_eq!(plan.counts(), [0, 0, 1, 0]);
    let Piece::Circle { center, radius } = &plan.paths[0].pieces[0] else {
        panic!("{plan:?}");
    };
    assert!(near(*center, [20.0, -20.0], 0.05), "{center:?}");
    assert!((radius - 12.5).abs() < 0.05, "{radius}");
}

/// An L of two bars 20 pixels wide, its inner corner rounded by a fillet
/// of radius 10 pixels.
fn filleted_l(x: f64, y: f64) -> bool {
    let bars = ((10.0..70.0).contains(&x) && (10.0..30.0).contains(&y))
        || ((10.0..30.0).contains(&x) && (10.0..70.0).contains(&y));
    let fillet =
        (30.0..40.0).contains(&x) && (30.0..40.0).contains(&y) && (x - 40.0).hypot(y - 40.0) > 10.0;
    bars || fillet
}

#[test]
fn an_l_with_a_fillet_is_six_lines_and_a_tangent_arc() {
    let grey = render(80, 80, &filleted_l);
    for splines in [false, true] {
        let plan = fitted(&grey, &options(splines));
        assert_eq!(plan.counts(), [6, 1, 0, 0], "{plan:?}");
        assert!(
            plan.deviation <= plan.tolerance,
            "{} with splines {splines}: {plan:?}",
            plan.deviation
        );
        let arc = plan.paths[0]
            .pieces
            .iter()
            .find_map(|p| match p {
                Piece::Arc { center, start, .. } => Some((*center, *start)),
                _ => None,
            })
            .expect("an arc");
        let radius = (arc.1[0] - arc.0[0]).hypot(arc.1[1] - arc.0[1]);
        assert!((radius - 5.0).abs() < 0.2, "{radius}");
        assert!(near(arc.0, [20.0, -20.0], 0.2), "{:?}", arc.0);
        let tangents = plan
            .relations
            .iter()
            .filter(|r| matches!(r, Relation::Tangent(..)))
            .count();
        assert_eq!(tangents, 2, "{:?}", plan.relations);
        let axes = plan.relations.len() - tangents;
        assert_eq!(axes, 6);
        // The outer corner is sharp.
        assert!(ends(&plan).iter().any(|c| near(*c, [5.0, -5.0], 0.1)));
    }
}

/// A wavy blob: its radius 20 pixels give or take 5, three times round.
fn blob(x: f64, y: f64) -> bool {
    let (dx, dy) = (x - 40.0, y - 40.0);
    let angle = dy.atan2(dx);
    dx.hypot(dy) < 20.0 + 5.0 * (3.0 * angle).sin()
}

#[test]
fn a_freeform_outline_is_one_spline_with_splines_and_arcs_without() {
    let grey = render(80, 80, &blob);
    let with = fitted(&grey, &options(true));
    // What a closed spline fit of the whole outline reaches, for the
    // message: its control points and deviation.
    let paths = traced(&grey);
    let spline_fit = paths.first().map(|(points, _)| {
        let mut loop_points = points.clone();
        loop_points.push(points[0]);
        crate::point_fit::fit(
            &loop_points,
            0.25,
            crate::point_fit::MAX_CONTROL,
            crate::point_fit::Ends::Closed,
        )
        .map(|f| (f.control.len(), f.deviation, f.within))
    });
    assert_eq!(
        with.counts(),
        [0, 0, 0, 1],
        "{} paths, {} points; spline fit {spline_fit:?}; {with:?}",
        paths.len(),
        paths.first().map_or(0, |p| p.0.len())
    );
    assert!(with.deviation <= with.tolerance);
    let Piece::Spline {
        closed, control, ..
    } = &with.paths[0].pieces[0]
    else {
        panic!()
    };
    assert!(*closed);
    assert_eq!(control.first(), control.last());
    assert!(with.relations.contains(&Relation::Tangent(0, 0, 0)));
    let without = fitted(&grey, &options(false));
    let counts = without.counts();
    assert_eq!(counts[3], 0);
    assert!(counts[1] >= 6, "{counts:?}");
    assert!(without.deviation <= without.tolerance);
}

#[test]
fn a_larger_tolerance_makes_fewer_curves() {
    let grey = render(80, 80, &blob);
    let fine = fitted(&grey, &options(false));
    let coarse = fitted(
        &grey,
        &FitOptions {
            tolerance: 1.5,
            ..options(false)
        },
    );
    let pieces = |p: &TracePlan| p.counts().iter().sum::<usize>();
    assert!(pieces(&coarse) < pieces(&fine));
    assert!(coarse.deviation <= 1.5);
}

#[test]
fn the_corner_angle_decides_which_bends_are_corners() {
    // Two straight runs meeting at a bend of 20 degrees, finely sampled.
    let turn = 20f64.to_radians();
    let mut points: Vec<P2> = (0..=40).map(|k| [k as f64 * 0.25, 0.0]).collect();
    points.extend((1..=40).map(|k| {
        let s = k as f64 * 0.25;
        [10.0 + s * turn.cos(), s * turn.sin()]
    }));
    let sharp = FitOptions {
        corner_angle: 15.0,
        tolerance: 0.01,
        constraints: false,
        ..options(false)
    };
    let plan_sharp = plan(&[(points.clone(), false)], &sharp);
    assert_eq!(plan_sharp.counts(), [2, 0, 0, 0]);
    // The bend kept where the lines cross.
    let corner = ends(&plan_sharp)[1];
    assert!(near(corner, [10.0, 0.0], 1e-6), "{corner:?}");
    let smooth = FitOptions {
        corner_angle: 30.0,
        ..sharp
    };
    let plan_smooth = plan(&[(points, false)], &smooth);
    let joins = &plan_smooth.paths[0].smooth;
    assert!(joins.len() > 1, "one piece for the bent path");
    assert!(joins[1..].iter().all(|s| *s));
    assert!(
        plan_smooth.deviation <= plan_smooth.tolerance,
        "{}",
        plan_smooth.deviation
    );
}

#[test]
fn a_noisy_straight_path_is_one_horizontal_line() {
    let points: Vec<P2> = (0..=100)
        .map(|k| [k as f64 * 0.5, if k % 2 == 0 { 0.08 } else { -0.08 }])
        .collect();
    let plan = plan(&[(points, false)], &options(true));
    assert_eq!(plan.counts(), [1, 0, 0, 0]);
    assert_eq!(plan.relations, vec![Relation::Horizontal(0, 0)]);
}

#[test]
fn the_fit_goes_into_the_sketch_as_joined_constrained_curves() {
    let grey = render(80, 80, &filleted_l);
    let plan = fitted(&grey, &options(false));
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let made = insert(&mut edit, &plan).expect("inserted");
    assert_eq!(made.curves.len(), 7);
    assert!(!made.relations_dropped);
    assert_eq!(made.constraints, 8, "{plan:?}");
    // Seven joins and the arc's centre.
    assert_eq!(made.points, 8);
    let lines = edit
        .def
        .entities
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
        .count();
    assert_eq!(lines, 6);
    assert!(
        edit.def
            .constraints
            .iter()
            .any(|c| matches!(c.kind, ConstraintKind::Tangent { .. }))
    );
    let solved = edit.solved().expect("solves");
    assert!(solved.status.conflicts.is_empty());
    let (def, _) = edit.finish().expect("finished");
    assert_eq!(def.entities.len(), 7 + 8);
}
