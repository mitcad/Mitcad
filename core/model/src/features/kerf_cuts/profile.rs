// SPDX-License-Identifier: MIT
//! A kerf's profile across the board, to be extruded along the kerf: x
//! along the board from its From end, y the depth into the board (0 at the
//! face). Above the face the kerf goes straight up to `-overshoot`, so
//! that the cut leaves no sliver at the face and stays the kerf's width
//! there. Counter-clockwise; its curves `c<first_curve>` … in order.

use super::super::mortise_tenon::curve;
use super::layout::{KerfShape, KerfTool};
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry};
use crate::topo::{RegionKey, SegmentKey};

/// Curve numbers each kerf's profile takes (the most a profile has).
pub const KERF_CURVE_STRIDE: u32 = 8;

/// One step around the profile from where the last one ended.
enum Step {
    To([f64; 2]),
    Arc {
        center: [f64; 2],
        radius: f64,
        start: f64,
        end: f64,
    },
}

fn on_circle(center: [f64; 2], radius: f64, angle: f64) -> [f64; 2] {
    [
        center[0] + radius * angle.cos(),
        center[1] + radius * angle.sin(),
    ]
}

/// The profile of the kerf `tool` cuts `depth` deep (its `shape` there),
/// centered at `center` along the board.
pub fn kerf_profile(
    tool: &KerfTool,
    shape: &KerfShape,
    depth: f64,
    center: f64,
    overshoot: f64,
    first_curve: u32,
) -> ProfileRegion {
    let (c, d, half) = (center, depth, shape.width / 2.0);
    // From the cap's corner above the face, counter-clockwise: along the
    // cap, down the far side into the board, back along the bottom and up.
    let start = [c - half, -overshoot];
    let mut steps = vec![Step::To([c + half, -overshoot])];
    match *tool {
        KerfTool::Straight { .. } => {
            steps.extend([Step::To([c + half, d]), Step::To([c - half, d])]);
        }
        KerfTool::TaperedFlat { tip, .. } => {
            steps.push(Step::To([c + half, 0.0]));
            if tip > 0.0 {
                steps.extend([Step::To([c + tip / 2.0, d]), Step::To([c - tip / 2.0, d])]);
            } else {
                steps.push(Step::To([c, d]));
            }
            steps.push(Step::To([c - half, 0.0]));
        }
        KerfTool::TaperedBall { radius: r, .. } => {
            let center = [c, d - r];
            steps.push(Step::To([c + half, 0.0]));
            if d >= r {
                // Flanks tangent to the ball where its normal leans by the
                // taper.
                let side = shape.included_angle / 2.0;
                steps.push(Step::To(on_circle(center, r, side)));
                steps.push(Step::Arc {
                    center,
                    radius: r,
                    start: side,
                    end: std::f64::consts::PI - side,
                });
            } else {
                // Shallower than the ball: the circle below the face.
                let at_face = (r - d).atan2(half);
                steps.push(Step::Arc {
                    center,
                    radius: r,
                    start: at_face,
                    end: std::f64::consts::PI - at_face,
                });
            }
            steps.push(Step::To([c - half, 0.0]));
        }
    }
    steps.push(Step::To(start));

    let mut geometries = Vec::new();
    let mut at = start;
    for step in steps {
        match step {
            Step::To(point) => {
                if (point[0] - at[0]).hypot(point[1] - at[1]) > 1e-12 {
                    geometries.push(SegmentGeometry::Line {
                        start: at,
                        end: point,
                    });
                }
                at = point;
            }
            Step::Arc {
                center,
                radius,
                start,
                end,
            } => {
                geometries.push(SegmentGeometry::Arc {
                    center,
                    radius,
                    start_angle: start,
                    end_angle: end,
                });
                at = on_circle(center, radius, end);
            }
        }
    }
    let count = geometries.len() as u32;
    let id = |i: u32| curve(first_curve + i % count);
    let segments: Vec<ProfileSegment> = geometries
        .into_iter()
        .zip(0..)
        .map(|(geometry, i)| ProfileSegment {
            key: SegmentKey::between(id(i), id(i + count - 1), id(i + 1)),
            geometry,
        })
        .collect();
    let key = RegionKey::new(segments.iter().map(|s| s.key.clone())).expect("a loop has segments");
    ProfileRegion {
        key,
        loops: vec![ProfileLoop { segments }],
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::{Taper, kerf_shape};
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    fn close(actual: [f64; 2], expected: [f64; 2]) {
        assert!(
            (actual[0] - expected[0]).abs() < 1e-9 && (actual[1] - expected[1]).abs() < 1e-9,
            "{actual:?} is not {expected:?}"
        );
    }

    /// Where each segment starts, in order.
    fn starts(region: &ProfileRegion) -> Vec<[f64; 2]> {
        region.loops[0]
            .segments
            .iter()
            .map(|segment| match &segment.geometry {
                SegmentGeometry::Line { start, .. } => *start,
                SegmentGeometry::Arc {
                    center,
                    radius,
                    start_angle,
                    ..
                } => [
                    center[0] + radius * start_angle.cos(),
                    center[1] + radius * start_angle.sin(),
                ],
                other => panic!("unexpected {other:?}"),
            })
            .collect()
    }

    /// Twice the signed area, the arcs sampled.
    fn signed_area(region: &ProfileRegion) -> f64 {
        let mut points = Vec::new();
        for segment in &region.loops[0].segments {
            match &segment.geometry {
                SegmentGeometry::Line { start, .. } => points.push(*start),
                SegmentGeometry::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                } => {
                    for i in 0..16 {
                        let t = start_angle + (end_angle - start_angle) * f64::from(i) / 16.0;
                        points.push([center[0] + radius * t.cos(), center[1] + radius * t.sin()]);
                    }
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        (0..points.len())
            .map(|i| {
                let (p, q) = (points[i], points[(i + 1) % points.len()]);
                p[0] * q[1] - q[0] * p[1]
            })
            .sum()
    }

    /// The segments' ends meet their successors' starts.
    fn assert_closed(region: &ProfileRegion) {
        let segments = &region.loops[0].segments;
        let starts = starts(region);
        for (i, segment) in segments.iter().enumerate() {
            let end = match &segment.geometry {
                SegmentGeometry::Line { end, .. } => *end,
                SegmentGeometry::Arc {
                    center,
                    radius,
                    end_angle,
                    ..
                } => [
                    center[0] + radius * end_angle.cos(),
                    center[1] + radius * end_angle.sin(),
                ],
                other => panic!("unexpected {other:?}"),
            };
            close(end, starts[(i + 1) % starts.len()]);
        }
    }

    fn profile(tool: KerfTool, depth: f64) -> ProfileRegion {
        let shape = kerf_shape(&tool, depth).unwrap();
        kerf_profile(&tool, &shape, depth, 100.0, 1.0, 16)
    }

    #[test]
    fn straight_is_a_rectangle_above_and_into_the_face() {
        let region = profile(
            KerfTool::Straight {
                width: 2.0,
                flute_length: None,
            },
            17.0,
        );
        let points = starts(&region);
        assert_eq!(points.len(), 4);
        for (actual, expected) in
            points
                .iter()
                .zip([[99.0, -1.0], [101.0, -1.0], [101.0, 17.0], [99.0, 17.0]])
        {
            close(*actual, expected);
        }
        assert_closed(&region);
    }

    #[test]
    fn sharp_v_is_a_triangle_with_a_cap_above_the_face() {
        // 90° V, 16 deep: 32 wide at the face.
        let tool = KerfTool::TaperedFlat {
            tip: 0.0,
            diameter: 40.0,
            taper: Taper::IncludedAngle(FRAC_PI_2),
        };
        let region = profile(tool, 16.0);
        let points = starts(&region);
        assert_eq!(points.len(), 5);
        for (actual, expected) in points.iter().zip([
            [84.0, -1.0],
            [116.0, -1.0],
            [116.0, 0.0],
            [100.0, 16.0],
            [84.0, 0.0],
        ]) {
            close(*actual, expected);
        }
        assert_closed(&region);
    }

    #[test]
    fn flat_tip_v_is_a_trapezoid() {
        let tool = KerfTool::TaperedFlat {
            tip: 2.0,
            diameter: 40.0,
            taper: Taper::IncludedAngle(FRAC_PI_2),
        };
        let region = profile(tool, 10.0);
        let points = starts(&region);
        assert_eq!(points.len(), 6);
        // 2 + 2·10·tan 45° = 22 at the face.
        for (actual, expected) in points.iter().zip([
            [89.0, -1.0],
            [111.0, -1.0],
            [111.0, 0.0],
            [101.0, 10.0],
            [99.0, 10.0],
            [89.0, 0.0],
        ]) {
            close(*actual, expected);
        }
        assert_closed(&region);
    }

    #[test]
    fn taper_ball_has_one_arc_tangent_to_both_flanks() {
        let side = 4f64.to_radians();
        let tool = KerfTool::TaperedBall {
            radius: 0.5,
            diameter: 3.175,
            taper: Taper::IncludedAngle(2.0 * side),
        };
        let region = profile(tool, 10.0);
        let arcs: Vec<_> = region.loops[0]
            .segments
            .iter()
            .filter_map(|segment| match segment.geometry {
                SegmentGeometry::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                } => Some((center, radius, start_angle, end_angle)),
                _ => None,
            })
            .collect();
        assert_eq!(arcs.len(), 1);
        let (center, radius, start, end) = arcs[0];
        close(center, [100.0, 9.5]);
        assert!((radius - 0.5).abs() < 1e-12);
        assert!(
            (start - side).abs() < 1e-12 && (end - (std::f64::consts::PI - side)).abs() < 1e-12
        );
        assert_closed(&region);
        assert!(signed_area(&region) > 0.0);
    }

    #[test]
    fn shallow_ball_is_a_circular_segment() {
        let tool = KerfTool::TaperedBall {
            radius: 1.0,
            diameter: 2.0,
            taper: Taper::IncludedAngle(0.0),
        };
        let region = profile(tool, 0.5);
        let points = starts(&region);
        let half = 0.75f64.sqrt();
        assert_eq!(points.len(), 4);
        close(points[2], [100.0 + half, 0.0]);
        close(points[3], [100.0 - half, 0.0]);
        assert_closed(&region);
        assert!(signed_area(&region) > 0.0);
    }

    #[test]
    fn profiles_run_counter_clockwise() {
        for (tool, depth) in [
            (
                KerfTool::Straight {
                    width: 2.0,
                    flute_length: None,
                },
                17.0,
            ),
            (
                KerfTool::TaperedFlat {
                    tip: 0.0,
                    diameter: 6.0,
                    taper: Taper::IncludedAngle(1.0),
                },
                4.0,
            ),
            (
                KerfTool::TaperedBall {
                    radius: 1.0,
                    diameter: 2.0,
                    taper: Taper::IncludedAngle(0.0),
                },
                5.0,
            ),
        ] {
            assert!(signed_area(&profile(tool, depth)) > 0.0, "{tool:?}");
        }
    }

    #[test]
    fn curves_are_numbered_from_first_curve() {
        let region = profile(
            KerfTool::Straight {
                width: 2.0,
                flute_length: None,
            },
            17.0,
        );
        assert_eq!(region.loops[0].segments.len(), 4);
        assert!((region.loops[0].segments.len() as u32) <= KERF_CURVE_STRIDE);
        assert_eq!(
            region.loops[0].segments[0].key,
            SegmentKey::between(curve(16), curve(19), curve(17))
        );
    }
}
