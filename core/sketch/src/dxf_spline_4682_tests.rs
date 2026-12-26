// SPDX-License-Identifier: MIT
//! Insert DXF makes a drawing's splines in the form the geometry kernel can
//! build (mitcad#4682, GitHub mitcad/Mitcad#1611): the inner knots at most
//! `degree` times, the end knots at most `degree + 1` times, the curve the
//! same at every parameter.
//!
//! - A chain of Bézier pieces written as one spline, each piece with end
//!   control points of its own (its inner knots `degree + 1` times), is one
//!   spline with one control point at each joint; a rational one keeps its
//!   shape on both sides.
//! - Where the pieces do not meet, the spline is split into two.
//! - An end knot repeated more than `degree + 1` times loses the control
//!   point it leaves without influence; knots a billionth apart are one.
//! - A spline the kernel takes already stays as it is.
//! - What cannot be a curve at all is told and left out, and the rest of
//!   the drawing is inserted: a weight that is not positive, knots that
//!   decrease, a spline of no length. Fit points at the place of the one
//!   before go, and an elliptical arc whose ends meet is the ellipse or, a
//!   sliver, left out (the sketch refused the whole drawing for them).

use mitcad_dxf::{Drawing, Geometry, Point2, Spline, Units};

use super::dxf::{DxfInsert, insert_drawing};
use super::dxf_spline::{SplinePiece, kernel_pieces};
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, Nurbs};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::{Entity, EntityKind};

const TOLERANCE: f64 = 1e-6;

fn pt(x: f64, y: f64) -> Point2 {
    Point2::new(x, y)
}

/// Whether the geometry kernel builds a spline with these knots: its first
/// and last knot at most `degree + 1` times, every other at most `degree`
/// times, none decreasing (as OCCT's `BSplCLib::NbPoles` counts them).
fn kernel_takes(degree: usize, knots: &[f64]) -> bool {
    if knots.windows(2).any(|w| w[1] < w[0]) {
        return false;
    }
    let mut runs: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < knots.len() {
        let run = knots[i..].iter().take_while(|k| **k == knots[i]).count();
        runs.push(run);
        i += run;
    }
    let last = runs.len() - 1;
    runs.iter().enumerate().all(|(j, m)| {
        if j == 0 || j == last {
            *m <= degree + 1
        } else {
            *m <= degree
        }
    })
}

fn nurbs(degree: usize, control: &[Point2], weights: &[f64], knots: &[f64]) -> Nurbs {
    Nurbs {
        degree,
        control: control.iter().map(|p| [p.x, p.y]).collect(),
        weights: weights.to_vec(),
        knots: knots.to_vec(),
    }
}

/// The pieces trace the drawn spline: at parameters inside its spans (not
/// at a knot, where a jump has two sides), the piece whose range holds the
/// parameter is at the same point; and every piece is one the kernel takes.
fn same_curve(
    degree: usize,
    control: &[Point2],
    weights: &[f64],
    knots: &[f64],
) -> Vec<SplinePiece> {
    let pieces = kernel_pieces(degree, control, weights, knots, TOLERANCE).unwrap();
    let drawn = nurbs(degree, control, weights, knots);
    let made: Vec<Nurbs> = pieces
        .iter()
        .map(|p| nurbs(degree, &p.control, &p.weights, &p.knots))
        .collect();
    for piece in &pieces {
        assert!(kernel_takes(degree, &piece.knots), "{piece:?}");
        assert_eq!(
            piece.knots.len(),
            piece.control.len() + degree + 1,
            "{piece:?}"
        );
        assert!(piece.weights.is_empty() || piece.weights.len() == piece.control.len());
    }
    let (lo, hi) = drawn.domain();
    for k in 0..200 {
        let t = lo + (hi - lo) * (k as f64 + 0.37) / 200.0;
        if knots.iter().any(|u| (u - t).abs() < 1e-9) {
            continue;
        }
        let Some(piece) = made.iter().find(|n| {
            let (a, b) = n.domain();
            a < t && t < b
        }) else {
            // A part left out: no length, or between pieces that jump.
            continue;
        };
        let (want, got) = (drawn.point(t), piece.point(t));
        assert!(
            (want[0] - got[0]).hypot(want[1] - got[1]) <= 1e-9,
            "at {t}: {want:?} drawn, {got:?} made"
        );
    }
    pieces
}

/// Two cubic Bézier pieces as one spline, each with four control points;
/// the second starts at `joint`.
fn chain(joint: Point2) -> (Vec<Point2>, Vec<f64>) {
    let control = vec![
        pt(0.0, 0.0),
        pt(1.0, 2.0),
        pt(3.0, 2.0),
        pt(4.0, 0.0),
        joint,
        pt(5.0, -2.0),
        pt(7.0, -2.0),
        pt(8.0, 0.0),
    ];
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0];
    (control, knots)
}

#[test]
fn a_bezier_chain_with_its_own_joint_control_points_is_one_spline_the_kernel_takes() {
    let (control, knots) = chain(pt(4.0, 0.0));
    assert!(
        !kernel_takes(3, &knots),
        "the drawn spline is one the kernel refuses"
    );
    let pieces = same_curve(3, &control, &[], &knots);
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    assert_eq!(pieces[0].control.len(), 7, "one control point at the joint");
    assert_eq!(
        pieces[0].knots,
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0]
    );
    // Within the tolerance of the joint: still one.
    let (control, knots) = chain(pt(4.0 + 0.5 * TOLERANCE, 0.0));
    assert_eq!(
        kernel_pieces(3, &control, &[], &knots, TOLERANCE)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_rational_chain_keeps_the_shape_of_both_sides() {
    let (control, knots) = chain(pt(4.0, 0.0));
    // The second piece's weights start at three times the first's last: its
    // curve is that of its weights divided by 3.
    let weights = vec![1.0, 2.0, 2.0, 1.0, 3.0, 1.5, 6.0, 3.0];
    let pieces = same_curve(3, &control, &weights, &knots);
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    assert_eq!(pieces[0].weights, vec![1.0, 2.0, 2.0, 1.0, 0.5, 2.0, 1.0]);
}

#[test]
fn pieces_that_do_not_meet_are_two_splines() {
    let (control, knots) = chain(pt(4.0, 1.0));
    let pieces = same_curve(3, &control, &[], &knots);
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    assert_eq!(pieces[0].control, control[..4].to_vec());
    assert_eq!(pieces[1].control, control[4..].to_vec());
    assert_eq!(
        pieces[0].knots,
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]
    );
    assert_eq!(
        pieces[1].knots,
        vec![1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0]
    );
}

#[test]
fn an_extra_end_knot_goes_with_the_control_point_it_leaves_without_influence() {
    // Degree 2, its first knot four times: the first control point counts
    // nowhere in the range.
    let control = vec![
        pt(-5.0, 9.0),
        pt(0.0, 0.0),
        pt(2.0, 3.0),
        pt(4.0, -1.0),
        pt(6.0, 0.0),
    ];
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0];
    assert!(!kernel_takes(2, &knots));
    let pieces = same_curve(2, &control, &[], &knots);
    assert_eq!(pieces.len(), 1);
    assert_eq!(pieces[0].control, control[1..].to_vec());
    assert_eq!(pieces[0].knots, vec![0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0]);
    // The same at the last knot.
    let control: Vec<Point2> = control.iter().rev().map(|p| pt(-p.x, p.y)).collect();
    let knots = vec![0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0, 2.0];
    let pieces = same_curve(2, &control, &[], &knots);
    assert_eq!(pieces[0].control, control[..4].to_vec());
    assert_eq!(pieces[0].knots, vec![0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0]);
}

#[test]
fn knots_a_billionth_apart_are_one() {
    let control = vec![
        pt(0.0, 0.0),
        pt(1.0, 1.0),
        pt(2.0, 0.0),
        pt(3.0, 1.0),
        pt(4.0, 0.0),
        pt(5.0, 1.0),
    ];
    let snapped = |second: f64| {
        let knots = vec![0.0, 0.0, 0.0, 0.0, 0.5, second, 1.0, 1.0, 1.0, 1.0];
        let pieces = kernel_pieces(3, &control, &[], &knots, TOLERANCE).unwrap();
        (knots, pieces[0].knots.clone())
    };
    let (_, near) = snapped(0.5 + 0.9e-9);
    assert_eq!(near, [0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0]);
    // Two billionths apart they stay two.
    let (given, apart) = snapped(0.5 + 2e-9);
    assert_eq!(apart, given);
}

#[test]
fn a_spline_the_kernel_takes_stays_as_it_is() {
    let control = vec![
        pt(0.0, 0.0),
        pt(1.0, 3.0),
        pt(2.0, -1.0),
        pt(3.0, 2.0),
        pt(4.0, 0.0),
    ];
    let weights = vec![1.0, 0.5, 2.0, 0.5, 1.0];
    // Clamped, of degree 2 with an inner knot twice; an open (unclamped)
    // uniform one of degree 3.
    for (degree, knots) in [
        (2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0]),
        (3, vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]),
    ] {
        assert!(kernel_takes(degree, &knots));
        let pieces = same_curve(degree, &control, &weights, &knots);
        assert_eq!(
            pieces,
            vec![SplinePiece {
                control: control.clone(),
                weights: weights.clone(),
                knots: knots.clone(),
                index: (0..control.len()).collect(),
            }]
        );
    }
}

#[test]
fn what_cannot_be_a_curve_is_told() {
    let (control, knots) = chain(pt(4.0, 0.0));
    let refused = |weights: &[f64], knots: &[f64], control: &[Point2]| {
        kernel_pieces(3, control, weights, knots, TOLERANCE).unwrap_err()
    };
    let mut weights = vec![1.0; control.len()];
    weights[2] = 0.0;
    assert_eq!(
        refused(&weights, &knots, &control),
        "a spline with a weight that is not positive"
    );
    let mut decreasing = knots.clone();
    decreasing.swap(4, 8);
    assert_eq!(
        refused(&[], &decreasing, &control),
        "a spline whose knots decrease"
    );
    let still = vec![pt(1.0, 1.0); control.len()];
    assert_eq!(refused(&[], &knots, &still), "a spline without length");
    let flat = vec![0.0; knots.len()];
    assert_eq!(
        refused(&[], &flat, &control),
        "a spline without a parameter range"
    );
}

/// The drawing inserted into a new sketch, which must solve: the result,
/// the sketch's entities and its solved curves.
fn inserted(drawing: &Drawing) -> (DxfInsert, Vec<Entity>, Vec<Curve2>) {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let result = insert_drawing(&mut edit, drawing, [3.0, 2.0]).unwrap();
    let solved = edit.solved().unwrap();
    let entities = edit.def.entities.clone();
    let curves = entities
        .iter()
        .filter(|e| !e.kind.is_point())
        .map(|e| {
            solved
                .curves
                .get(&e.id)
                .cloned()
                .unwrap_or_else(|| panic!("{e:?} not solved"))
        })
        .collect();
    (result, entities, curves)
}

fn spline(control: Vec<Point2>, weights: Vec<f64>, knots: Vec<f64>) -> Geometry {
    Geometry::Spline(Spline {
        degree: 3,
        control_points: control,
        knots,
        weights,
        ..Spline::default()
    })
}

#[test]
fn an_inserted_bezier_chain_is_one_spline_and_a_jump_two_joined_to_the_lines() {
    let mut drawing = Drawing::new(Units::Millimeters);
    let (control, knots) = chain(pt(4.0, 0.0));
    drawing.push("0", spline(control, Vec::new(), knots));
    let (control, knots) = chain(pt(4.0, 1.0));
    let moved: Vec<Point2> = control.iter().map(|p| pt(p.x, p.y + 10.0)).collect();
    drawing.push("0", spline(moved, Vec::new(), knots));
    // A line from the first spline's start to the second's end.
    drawing.push(
        "0",
        Geometry::Line {
            start: pt(0.0, 0.0),
            end: pt(8.0, 10.0),
        },
    );
    let (result, entities, curves) = inserted(&drawing);
    assert!(result.skipped.is_empty(), "{:?}", result.skipped);
    assert_eq!(
        result.curves, 4,
        "one spline, two pieces of the other, the line"
    );
    for (entity, curve) in entities.iter().filter(|e| !e.kind.is_point()).zip(&curves) {
        if let (EntityKind::Spline { degree, knots, .. }, Curve2::Nurbs(n)) = (&entity.kind, curve)
        {
            assert!(kernel_takes(*degree as usize, knots), "{entity:?}");
            assert!(kernel_takes(n.degree, &n.knots), "{n:?}");
        }
    }
    // The ends shared: the line's two with the splines', the jump's ends
    // apart. `points` counts the shared end points: the chain's two and the
    // pieces' four. With the interior control points 7 of the chain and
    // 4 + 4 of the pieces.
    assert_eq!(result.points, 6, "{entities:?}");
    let all_points = entities.iter().filter(|e| e.kind.is_point()).count();
    assert_eq!(all_points, 15, "{entities:?}");
    let line_ends = entities
        .iter()
        .find_map(|e| match e.kind {
            EntityKind::Line { start, end, .. } => Some([start, end]),
            _ => None,
        })
        .unwrap();
    let on_splines = |id| {
        entities.iter().any(|e| {
            matches!(&e.kind, EntityKind::Spline { control, .. }
                if control.first() == Some(&id) || control.last() == Some(&id))
        })
    };
    assert!(line_ends.iter().all(|id| on_splines(*id)), "{entities:?}");
}

#[test]
fn one_entity_that_cannot_be_a_curve_leaves_the_rest_of_the_drawing() {
    let mut drawing = Drawing::new(Units::Millimeters);
    drawing.push(
        "0",
        Geometry::Line {
            start: pt(0.0, 0.0),
            end: pt(10.0, 0.0),
        },
    );
    // A spline with a weight of zero.
    let (control, knots) = chain(pt(4.0, 0.0));
    let mut weights = vec![1.0; control.len()];
    weights[1] = 0.0;
    drawing.push("outline", spline(control, weights, knots));
    // Fit points with one twice: the spline through them takes it once.
    drawing.push(
        "0",
        Geometry::Spline(Spline {
            degree: 3,
            fit_points: vec![pt(10.0, 0.0), pt(12.0, 3.0), pt(12.0, 3.0), pt(15.0, 0.0)],
            ..Spline::default()
        }),
    );
    // An elliptical arc whose ends meet after a sliver, and one nearly all
    // round.
    drawing.push(
        "0",
        Geometry::Ellipse {
            center: pt(30.0, 0.0),
            major_axis: pt(4.0, 0.0),
            ratio: 0.5,
            start_param: 1.0,
            end_param: 1.0 + 1e-9,
        },
    );
    drawing.push(
        "0",
        Geometry::Ellipse {
            center: pt(40.0, 0.0),
            major_axis: pt(4.0, 0.0),
            ratio: 0.5,
            start_param: 1.0,
            end_param: 1.0 + std::f64::consts::TAU - 1e-9,
        },
    );
    let (result, entities, _) = inserted(&drawing);
    assert_eq!(
        result.skipped,
        vec![
            "entity 1 (layer outline): a spline with a weight that is not positive".to_owned(),
            "entity 3 (layer 0): an elliptical arc too short to keep".to_owned(),
        ]
    );
    assert_eq!(
        result.curves, 3,
        "the line, the fit point spline, the ellipse"
    );
    let fitted = entities
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::FittedSpline { points, .. } => Some(points.len()),
            _ => None,
        })
        .unwrap();
    assert_eq!(fitted, 3);
    assert!(
        entities
            .iter()
            .any(|e| matches!(e.kind, EntityKind::Ellipse { .. }))
    );
}
