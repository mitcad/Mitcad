// SPDX-License-Identifier: MIT
//! A cylindrical or conical face laid flat at its own size (mitcad#4131,
//! Export Face as DXF).
//!
//! The kernel lays the face flat at its own surface
//! ([`crate::kernel::Kernel::face_development`]): a cylinder's chart is the
//! angle round the axis times the radius across and the length along the
//! axis up, a cone's the development about its apex. Unlike a sheet's
//! Flat Pattern, no material allowance and no Corner Gap: a face that
//! closes round its axis opens at its own seam, and a hole across the seam
//! becomes a notch on each side. Here the developed edges become regions
//! (an exterior and its holes each), seen as the face is seen from outside
//! the body.

use std::f64::consts::PI;

use super::{MaterialRegion, SheetFaceDevelopment};
use crate::ids::FeatureUid;
use crate::profile::SegmentGeometry;

/// The face's development as regions, each an exterior with its holes
/// (one region for a face of one piece), in the chart's millimetres. The
/// chart is turned over across its y axis where that shows the face as it
/// is seen from the side its outward normal points to: a cylinder's chart
/// shows an outer face so (the angle runs to the right seen from outside,
/// the axis up), a cone's chart shows an inner face so (its angle runs
/// counter-clockwise about the apex, which seen from outside an outer face
/// is clockwise). `mirrored` turns it over once more: the face of a body
/// shown mirrored by its occurrence.
pub fn developed_face_regions(
    development: &SheetFaceDevelopment,
    mirrored: bool,
) -> Result<Vec<MaterialRegion>, String> {
    let about_apex = development.half_angle > 0.0 || development.oblique.is_some();
    let turned = (development.inner_is_front != about_apex) != mirrored;
    let mut slot = 0;
    let mut out = Vec::new();
    for face in &development.faces {
        let curves: Vec<SegmentGeometry> = without_slits(
            face.iter()
                .map(|edge| {
                    if turned {
                        turned_over(&edge.geometry)
                    } else {
                        edge.geometry.clone()
                    }
                })
                .collect(),
        );
        if curves.is_empty() {
            continue;
        }
        out.extend(
            super::rederive::regions(FeatureUid(0), &mut slot, curves)
                .map_err(|e| format!("the face's outline laid flat: {e}"))?,
        );
    }
    if out.is_empty() {
        return Err("the face has no outline to lay flat".into());
    }
    Ok(out)
}

/// How near two ends of developed lines are the same point, mm.
const SAME_POINT: f64 = 1e-6;

/// The curves without the lines that lie on each other in pairs: a seam
/// inside a face that does not run all the way round (the face lies on
/// both sides of it, so the wire runs up it and back down), which the
/// development lays as two lines in one place. A cut along it would split
/// the face.
fn without_slits(curves: Vec<SegmentGeometry>) -> Vec<SegmentGeometry> {
    let same = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) <= SAME_POINT;
    let ends = |g: &SegmentGeometry| match g {
        SegmentGeometry::Line { start, end } => Some((*start, *end)),
        _ => None,
    };
    let mut dropped = vec![false; curves.len()];
    for i in 0..curves.len() {
        let Some((a, b)) = ends(&curves[i]).filter(|_| !dropped[i]) else {
            continue;
        };
        let twin = (i + 1..curves.len()).find(|&j| {
            !dropped[j]
                && ends(&curves[j])
                    .is_some_and(|(c, d)| (same(a, c) && same(b, d)) || (same(a, d) && same(b, c)))
        });
        if let Some(j) = twin {
            dropped[i] = true;
            dropped[j] = true;
        }
    }
    curves
        .into_iter()
        .zip(dropped)
        .filter_map(|(curve, gone)| (!gone).then_some(curve))
        .collect()
}

/// A curve turned over across the chart's y axis (x negated), running
/// counter-clockwise as before where it is an arc.
pub fn turned_over(geometry: &SegmentGeometry) -> SegmentGeometry {
    let m = |p: [f64; 2]| [-p[0], p[1]];
    match geometry {
        SegmentGeometry::Line { start, end } => SegmentGeometry::Line {
            start: m(*start),
            end: m(*end),
        },
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => SegmentGeometry::Arc {
            center: m(*center),
            radius: *radius,
            start_angle: PI - end_angle,
            end_angle: PI - start_angle,
        },
        SegmentGeometry::Circle {
            center,
            radius,
            start,
        } => SegmentGeometry::Circle {
            center: m(*center),
            radius: *radius,
            start: PI - start,
        },
        // A point at t turned over is the ellipse turned by -rotation at
        // pi - t.
        SegmentGeometry::Ellipse {
            center,
            major_radius,
            minor_radius,
            rotation,
        } => SegmentGeometry::Ellipse {
            center: m(*center),
            major_radius: *major_radius,
            minor_radius: *minor_radius,
            rotation: -rotation,
        },
        SegmentGeometry::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => SegmentGeometry::EllipseArc {
            center: m(*center),
            major_radius: *major_radius,
            minor_radius: *minor_radius,
            rotation: -rotation,
            start_angle: PI - end_angle,
            end_angle: PI - start_angle,
        },
        SegmentGeometry::BSpline {
            degree,
            poles,
            weights,
            knots,
            multiplicities,
            periodic,
        } => SegmentGeometry::BSpline {
            degree: *degree,
            poles: poles.iter().map(|p| m(*p)).collect(),
            weights: weights.clone(),
            knots: knots.clone(),
            multiplicities: multiplicities.clone(),
            periodic: *periodic,
        },
    }
}

#[cfg(test)]
#[path = "developed_face_tests.rs"]
mod tests;
