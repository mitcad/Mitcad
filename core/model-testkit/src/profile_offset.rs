// SPDX-License-Identifier: MIT
//! The mock kernel's profile offsets (mitcad#3211): each loop's lines moved
//! along their normals away from the region's material (or into it, for a
//! negative distance) and met again where neighbouring lines cross, arcs
//! and circles by their radius. Enough for the model's tests of rectangles,
//! circles and plates with holes; other curves are refused.

use mitcad_model_base::kernel::KernelError;
use mitcad_model_base::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry};

const NOTHING_LEFT: &str =
    "the inward profile offset is larger than the profile allows: nothing of it would be left";

pub(crate) fn offset_regions(
    regions: &[ProfileRegion],
    distance: f64,
) -> Result<Vec<ProfileRegion>, KernelError> {
    if !distance.is_finite() {
        return Err(KernelError::failed("the profile offset is not a number"));
    }
    regions
        .iter()
        .map(|region| offset_region(region, distance))
        .collect()
}

fn offset_region(region: &ProfileRegion, distance: f64) -> Result<ProfileRegion, KernelError> {
    let polygons = region.polygons();
    let mut loops = Vec::with_capacity(region.loops.len());
    for (index, profile_loop) in region.loops.iter().enumerate() {
        // Away from the material: out of the outer loop, into a hole.
        let grow = if index == 0 { distance } else { -distance };
        let polygon = polygons.get(index).cloned().unwrap_or_default();
        match offset_loop(&profile_loop.segments, &polygon, grow)? {
            Some(segments) => loops.push(ProfileLoop { segments }),
            None if index == 0 => return Err(KernelError::failed(NOTHING_LEFT)),
            // A hole the offset closes.
            None => {}
        }
    }
    Ok(ProfileRegion {
        key: region.key.clone(),
        loops,
    })
}

fn inside(polygon: &[[f64; 2]], point: [f64; 2]) -> bool {
    let mut result = false;
    for (j, p) in polygon.iter().enumerate() {
        let q = polygon[(j + 1) % polygon.len()];
        if (p[1] > point[1]) != (q[1] > point[1]) {
            let x = p[0] + (point[1] - p[1]) / (q[1] - p[1]) * (q[0] - p[0]);
            if point[0] < x {
                result = !result;
            }
        }
    }
    result
}

fn signed_area(polygon: &[[f64; 2]]) -> f64 {
    let mut sum = 0.0;
    for (j, p) in polygon.iter().enumerate() {
        let q = polygon[(j + 1) % polygon.len()];
        sum += p[0] * q[1] - q[0] * p[1];
    }
    sum / 2.0
}

fn ends(geometry: &SegmentGeometry) -> Option<([f64; 2], [f64; 2])> {
    match geometry {
        SegmentGeometry::Line { start, end } => Some((*start, *end)),
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => Some((
            [
                center[0] + radius * start_angle.cos(),
                center[1] + radius * start_angle.sin(),
            ],
            [
                center[0] + radius * end_angle.cos(),
                center[1] + radius * end_angle.sin(),
            ],
        )),
        _ => None,
    }
}

/// The loop moved `grow` away from its inside (the polygon's); None when
/// nothing of it is left.
fn offset_loop(
    segments: &[ProfileSegment],
    polygon: &[[f64; 2]],
    grow: f64,
) -> Result<Option<Vec<ProfileSegment>>, KernelError> {
    const EPSILON: f64 = 1e-4;
    let mut moved = Vec::with_capacity(segments.len());
    // Each line's moved direction, for the corners.
    let mut lines: Vec<Option<([f64; 2], [f64; 2])>> = Vec::with_capacity(segments.len());
    for segment in segments {
        let geometry = match &segment.geometry {
            SegmentGeometry::Line { start, end } => {
                let d = [end[0] - start[0], end[1] - start[1]];
                let length = d[0].hypot(d[1]);
                let mut n = [d[1] / length, -d[0] / length];
                let middle = [(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0];
                if inside(
                    polygon,
                    [middle[0] + EPSILON * n[0], middle[1] + EPSILON * n[1]],
                ) {
                    n = [-n[0], -n[1]];
                }
                let shift = [n[0] * grow, n[1] * grow];
                let start = [start[0] + shift[0], start[1] + shift[1]];
                let end = [end[0] + shift[0], end[1] + shift[1]];
                lines.push(Some((start, d)));
                SegmentGeometry::Line { start, end }
            }
            SegmentGeometry::Circle {
                center,
                radius,
                start,
            } => {
                lines.push(None);
                let radius = radius + grow;
                if radius <= 0.0 {
                    return Ok(None);
                }
                SegmentGeometry::Circle {
                    center: *center,
                    radius,
                    start: *start,
                }
            }
            SegmentGeometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                lines.push(None);
                let mut end = *end_angle;
                if end <= *start_angle {
                    end += std::f64::consts::TAU;
                }
                let middle = (start_angle + end) / 2.0;
                let out = [middle.cos(), middle.sin()];
                let at = [
                    center[0] + (radius + EPSILON) * out[0],
                    center[1] + (radius + EPSILON) * out[1],
                ];
                let radius = if inside(polygon, at) {
                    radius - grow
                } else {
                    radius + grow
                };
                if radius <= 0.0 {
                    return Err(KernelError::failed(
                        "the mock kernel does not offset an arc down to nothing",
                    ));
                }
                SegmentGeometry::Arc {
                    center: *center,
                    radius,
                    start_angle: *start_angle,
                    end_angle: *end_angle,
                }
            }
            _ => {
                return Err(KernelError::failed(
                    "the mock kernel offsets lines, arcs and circles only",
                ));
            }
        };
        moved.push(ProfileSegment {
            key: segment.key.clone(),
            geometry,
        });
    }
    // Neighbouring lines meet where their moved lines cross, at the ends
    // they shared.
    let count = moved.len();
    for i in 0..count {
        let j = (i + 1) % count;
        if i == j {
            continue;
        }
        let (Some((p, d)), Some((q, e))) = (lines[i], lines[j]) else {
            continue;
        };
        let (Some(a), Some(b)) = (ends(&segments[i].geometry), ends(&segments[j].geometry)) else {
            continue;
        };
        let denominator = d[0] * e[1] - d[1] * e[0];
        if denominator.abs() < 1e-12 {
            continue;
        }
        let t = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) / denominator;
        let meet = [p[0] + t * d[0], p[1] + t * d[1]];
        let close = |u: [f64; 2], v: [f64; 2]| (u[0] - v[0]).hypot(u[1] - v[1]) < 1e-6;
        for (first_end, second_end) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let u = if first_end == 0 { a.0 } else { a.1 };
            let v = if second_end == 0 { b.0 } else { b.1 };
            if close(u, v) {
                set_end(&mut moved[i].geometry, first_end, meet);
                set_end(&mut moved[j].geometry, second_end, meet);
                break;
            }
        }
    }
    // Lines that passed each other: the loop turned inside out.
    let all_lines = moved
        .iter()
        .all(|s| matches!(s.geometry, SegmentGeometry::Line { .. }));
    if all_lines && moved.len() >= 3 {
        let before = signed_area(polygon);
        let after = signed_area(&loop_corners(&moved));
        if after.abs() < 1e-9 || before.signum() != after.signum() {
            return Ok(None);
        }
    }
    Ok(Some(moved))
}

/// A region's loops for the mock's spec log: `LLLL | C8`, a line `L`, a
/// circle or an arc by its radius.
pub(crate) fn summary(region: &ProfileRegion) -> String {
    region
        .loops
        .iter()
        .map(|l| {
            l.segments
                .iter()
                .map(|s| match &s.geometry {
                    SegmentGeometry::Line { .. } => "L".to_owned(),
                    SegmentGeometry::Circle { radius, .. } => {
                        format!("C{}", super::number(*radius))
                    }
                    SegmentGeometry::Arc { radius, .. } => format!("A{}", super::number(*radius)),
                    _ => "S".to_owned(),
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn set_end(geometry: &mut SegmentGeometry, which: usize, point: [f64; 2]) {
    if let SegmentGeometry::Line { start, end } = geometry {
        if which == 0 {
            *start = point;
        } else {
            *end = point;
        }
    }
}

/// The corners of a loop of lines in order around it.
fn loop_corners(segments: &[ProfileSegment]) -> Vec<[f64; 2]> {
    let region = ProfileRegion {
        key: mitcad_model_base::topo::RegionKey::new(segments.iter().map(|s| s.key.clone()))
            .expect("a loop has segments"),
        loops: vec![ProfileLoop {
            segments: segments.to_vec(),
        }],
    };
    region.polygons().into_iter().next().unwrap_or_default()
}
