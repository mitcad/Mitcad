// SPDX-License-Identifier: MIT
//! A cylindrical or conical face laid flat as Export Face as DXF writes it
//! (mitcad#4131): the regions of its development
//! ([`mitcad_model::sheet::developed_face::developed_face_regions`]) as a
//! part's outline, its exteriors on `CUT_OUTER` and holes on `CUT_INNER`
//! as a planar face's. Lines and arcs stay lines and arcs; other edges are
//! the kernel's B-splines through their exact development (within 1e-8
//! mm), written as the B-splines they are, as a planar face's B-spline
//! edges are (mitcad#853).

use std::f64::consts::TAU;
use std::sync::Arc;

use mitcad_model::profile::SegmentGeometry;
use mitcad_model::sheet::MaterialRegion;

use super::ViewSpline;
use super::bspline::Spline2;
use super::cut_sheet::{Outline, OutlineLoop, PartView, Piece, SplineCurve, end_to_end};

/// How far the points written for an ellipse (which the development does
/// not make; for completeness) may lie from it, mm.
const ELLIPSE_DEVIATION: f64 = 1e-3;

/// The regions as a part's outline seen along the face `face`: each
/// exterior counter-clockwise and each hole clockwise, the exteriors first
/// and each kind the largest first, as a Flat Pattern part's
/// ([`super::cut_sheet::flat_part_view`]). No bend lines, marks or frame.
pub fn developed_part_view(face: &str, regions: &[MaterialRegion]) -> Result<PartView, String> {
    let mut out: Vec<OutlineLoop> = Vec::new();
    for region in regions {
        for (i, contour) in region.loops.iter().enumerate() {
            let pieces = contour
                .edges
                .iter()
                .map(|edge| piece_of(&edge.curve.geometry))
                .collect::<Result<Vec<_>, _>>()?;
            if pieces.is_empty() {
                continue;
            }
            let mut found = OutlineLoop {
                outer: i == 0,
                pieces: end_to_end(pieces),
            };
            // The material on the pieces' left.
            if (found.signed_area() > 0.0) != found.outer {
                found.pieces = found.pieces.iter().rev().map(Piece::reversed).collect();
            }
            out.push(found);
        }
    }
    out.sort_by(|a, b| {
        b.outer.cmp(&a.outer).then(
            b.signed_area()
                .abs()
                .partial_cmp(&a.signed_area().abs())
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    Ok(PartView {
        face: face.to_owned(),
        faces: Vec::new(),
        outline: Outline { loops: out },
        bends: Vec::new(),
        frame: None,
        own_marks: Vec::new(),
        tears: 0,
    })
}

/// A developed edge as a piece of the outline.
fn piece_of(geometry: &SegmentGeometry) -> Result<Piece, String> {
    Ok(match geometry {
        SegmentGeometry::Line { start, end } => Piece::Line(*start, *end),
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => {
            let mut sweep = (end_angle - start_angle).rem_euclid(TAU);
            if sweep < 1e-12 {
                sweep = TAU;
            }
            Piece::Arc {
                center: *center,
                radius: *radius,
                start: *start_angle,
                sweep,
            }
        }
        SegmentGeometry::Circle {
            center,
            radius,
            start,
        } => Piece::Arc {
            center: *center,
            radius: *radius,
            start: *start,
            sweep: TAU,
        },
        SegmentGeometry::Ellipse {
            center,
            major_radius,
            minor_radius,
            rotation,
        } => ellipse(*center, *major_radius, *minor_radius, *rotation, 0.0, TAU),
        SegmentGeometry::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => {
            let mut sweep = (end_angle - start_angle).rem_euclid(TAU);
            if sweep < 1e-12 {
                sweep = TAU;
            }
            ellipse(
                *center,
                *major_radius,
                *minor_radius,
                *rotation,
                *start_angle,
                start_angle + sweep,
            )
        }
        SegmentGeometry::BSpline {
            degree,
            poles,
            weights,
            knots,
            multiplicities,
            periodic,
        } => {
            let mut flat = Vec::new();
            for (k, m) in knots.iter().zip(multiplicities) {
                flat.extend(std::iter::repeat_n(*k, *m as usize));
            }
            let spline = if *periodic {
                None
            } else {
                Spline2::of(&ViewSpline {
                    degree: *degree,
                    knots: flat,
                    poles: poles.clone(),
                    weights: weights.clone(),
                    points: Vec::new(),
                })
            }
            .ok_or("an edge of the face laid flat is a curve the drawing cannot write")?;
            let (from, to) = spline.domain();
            Piece::Spline {
                curve: Arc::new(SplineCurve::new(spline)),
                from,
                to,
            }
        }
    })
}

/// Points of an ellipse from `t0` to `t1` (its parameter angles), within
/// [`ELLIPSE_DEVIATION`] of it.
fn ellipse(center: [f64; 2], a: f64, b: f64, rotation: f64, t0: f64, t1: f64) -> Piece {
    let largest = a.abs().max(b.abs()).max(ELLIPSE_DEVIATION);
    let step = 2.0 * (1.0 - ELLIPSE_DEVIATION / largest).clamp(-1.0, 1.0).acos();
    let n = (((t1 - t0) / step.max(1e-6)).ceil() as usize).clamp(16, 4096);
    let (s, c) = rotation.sin_cos();
    Piece::Polyline(
        (0..=n)
            .map(|i| {
                let t = t0 + (t1 - t0) * i as f64 / n as f64;
                let (x, y) = (a * t.cos(), b * t.sin());
                [center[0] + x * c - y * s, center[1] + x * s + y * c]
            })
            .collect(),
    )
}

#[cfg(test)]
#[path = "developed_face_tests.rs"]
mod tests;
