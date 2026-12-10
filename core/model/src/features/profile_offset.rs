// SPDX-License-Identifier: MIT
//! Profile offsets (mitcad#3211, GitHub mitcad/Mitcad#975): a solid
//! Extrude's or Revolve's sketch profiles offset in their sketch plane by a
//! distance of the feature's own before the solid is built, outward (the
//! areas grow, holes shrink) or inward (the areas shrink, holes grow). The
//! sketch keeps its curves, so the other features that take its profiles
//! see them at their own size; the faces the solid gets are named as
//! without the offset, so references to them stay. A solid Extrude of a
//! planar body face takes one too (mitcad#3903): the kernel offsets the
//! face's area in its plane before the sweep (`signed_distance` into
//! `FaceExtrudeSpec::profile_offset`), its sides named after the face's
//! edges as without it.

use serde::{Deserialize, Serialize};

use super::{EvalContext, is_false};
use crate::kernel::{Axis, Kernel};
use crate::parameters::ParamId;
use crate::profile::{ProfileRegion, SketchFrame, cross, dot};

/// The offset of a feature's profiles (`profile_offset`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileOffset<P = ParamId> {
    /// How far the profiles' boundaries move, mm, not negative; zero
    /// leaves them as they are.
    pub distance: P,
    /// Moves the boundaries into the profiles' areas instead of out of
    /// them.
    #[serde(default, skip_serializing_if = "is_false")]
    pub inward: bool,
}

/// What a feature with a profile offset takes: sketch profiles of a solid,
/// or the planar body face of a solid extrusion (mitcad#3903).
pub(crate) const SOLID_PROFILES_ONLY: &str = "a profile offset applies to the sketch profiles of a solid extrusion or revolution and to the body face of a solid extrusion, not to thin walls, a surface, a wrapped extrusion or a revolved body face";

impl<P> ProfileOffset<P> {
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<ProfileOffset<Q>, E> {
        Ok(ProfileOffset {
            distance: f("profile_offset.distance", &self.distance)?,
            inward: self.inward,
        })
    }
}

impl ProfileOffset {
    /// A distance that is no number or negative is refused in words.
    pub(crate) fn check_value(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_distance(value(self.distance))
    }
}

fn check_distance(distance: f64) -> Result<(), String> {
    if !distance.is_finite() {
        return Err("the profile offset must be a distance in mm".to_owned());
    }
    if distance < 0.0 {
        return Err(format!(
            "the profile offset must not be negative, got {distance}: choose Inward to shrink the profiles"
        ));
    }
    Ok(())
}

/// The regions offset as `offset` says, in the frame's plane; the regions
/// as they are without one or at a distance of zero.
pub(crate) fn offset_profiles<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    frame: &SketchFrame,
    regions: Vec<ProfileRegion>,
    offset: Option<&ProfileOffset>,
) -> Result<Vec<ProfileRegion>, String> {
    let signed = signed_distance(ctx, offset)?;
    if signed == 0.0 || regions.is_empty() {
        return Ok(regions);
    }
    ctx.kernel
        .offset_regions(frame, &regions, signed)
        .map_err(|e| e.to_string())
}

/// The offset as a signed distance in mm: positive outward, negative
/// inward; zero without one or at a distance of zero. A distance that is no
/// number or negative is refused in words.
pub(crate) fn signed_distance<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    offset: Option<&ProfileOffset>,
) -> Result<f64, String> {
    let Some(offset) = offset else {
        return Ok(0.0);
    };
    let distance = ctx.param(offset.distance)?;
    check_distance(distance)?;
    // Zero either way is zero (no negative zero to tell apart).
    if distance == 0.0 {
        return Ok(0.0);
    }
    Ok(if offset.inward { -distance } else { distance })
}

/// Refuses offset regions that the revolution about `axis` cannot turn
/// where the regions before the offset could (mitcad#3211): an offset
/// profile that reaches across an axis in the sketch plane (an outward
/// offset of a profile drawn up to the axis), or round an axis that pierces
/// the plane. Whatever the regions before the offset do is left to the
/// revolution's own checks.
pub(crate) fn check_revolve_axis(
    frame: &SketchFrame,
    axis: &Axis,
    before: &[ProfileRegion],
    after: &[ProfileRegion],
) -> Result<(), String> {
    const TOLERANCE: f64 = 1e-6;
    let normal = frame.normal();
    let length = dot(axis.direction, axis.direction).sqrt();
    if length == 0.0 || !length.is_finite() {
        return Ok(());
    }
    let direction = axis.direction.map(|v| v / length);
    let along_normal = dot(direction, normal);
    if along_normal.abs() < 1e-9 {
        // Parallel to the sketch plane: every point on one side of it.
        let across = cross(direction, normal);
        let crosses = |region: &ProfileRegion| {
            let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
            for point in region.polygons().into_iter().flatten() {
                let p = frame.point(point);
                let side = dot(
                    [
                        p[0] - axis.origin[0],
                        p[1] - axis.origin[1],
                        p[2] - axis.origin[2],
                    ],
                    across,
                );
                low = low.min(side);
                high = high.max(side);
            }
            low < -TOLERANCE && high > TOLERANCE
        };
        if after.iter().any(crosses) && !before.iter().any(crosses) {
            return Err(
                "the profile offset carries a profile across the revolve axis: use a smaller offset, or an inward one"
                    .to_owned(),
            );
        }
        return Ok(());
    }
    // The axis pierces the sketch plane: not inside a profile.
    let to_plane = [
        frame.origin[0] - axis.origin[0],
        frame.origin[1] - axis.origin[1],
        frame.origin[2] - axis.origin[2],
    ];
    let t = dot(to_plane, normal) / along_normal;
    let pierce = [
        axis.origin[0] + direction[0] * t - frame.origin[0],
        axis.origin[1] + direction[1] * t - frame.origin[1],
        axis.origin[2] + direction[2] * t - frame.origin[2],
    ];
    let at = [dot(pierce, frame.x_axis), dot(pierce, frame.y_axis)];
    let holds = |region: &ProfileRegion| region.contains(at);
    if after.iter().any(holds) && !before.iter().any(holds) {
        return Err(
            "the profile offset makes a profile reach round the revolve axis: use a smaller offset"
                .to_owned(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{ProfileLoop, ProfileSegment, SegmentGeometry};
    use crate::topo::{RegionKey, SegmentKey};

    fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> ProfileRegion {
        let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        let segments: Vec<ProfileSegment> = (0..4)
            .map(|i| ProfileSegment {
                key: SegmentKey::closed(crate::ids::EntityUid(i + 1)),
                geometry: SegmentGeometry::Line {
                    start: corners[i as usize],
                    end: corners[(i as usize + 1) % 4],
                },
            })
            .collect();
        ProfileRegion {
            key: RegionKey::new(segments.iter().map(|s| s.key.clone())).expect("segments"),
            loops: vec![ProfileLoop { segments }],
        }
    }

    #[test]
    fn distances_that_are_no_number_or_negative_are_refused() {
        assert!(check_distance(0.0).is_ok());
        assert!(check_distance(2.5).is_ok());
        assert!(
            check_distance(f64::NAN)
                .unwrap_err()
                .contains("must be a distance")
        );
        assert!(check_distance(-1.0).unwrap_err().contains("Inward"));
    }

    #[test]
    fn an_offset_across_the_axis_in_the_plane_is_refused() {
        // The sketch's y axis as the revolve axis; a profile drawn up to it.
        let axis = Axis {
            origin: [0.0; 3],
            direction: [0.0, 1.0, 0.0],
        };
        let before = [rectangle(0.0, 0.0, 10.0, 5.0)];
        let outward = [rectangle(-1.0, -1.0, 11.0, 6.0)];
        let inward = [rectangle(1.0, 1.0, 9.0, 4.0)];
        let error = check_revolve_axis(&SketchFrame::XY, &axis, &before, &outward).unwrap_err();
        assert!(error.contains("across the revolve axis"), "{error}");
        assert!(check_revolve_axis(&SketchFrame::XY, &axis, &before, &inward).is_ok());
        // A profile that crossed before is the revolution's own to refuse.
        assert!(check_revolve_axis(&SketchFrame::XY, &axis, &outward, &outward).is_ok());
    }

    #[test]
    fn an_offset_round_an_axis_through_the_plane_is_refused() {
        // Along the sketch normal through (11.5, 2): beside the profile,
        // inside its outward offset.
        let axis = Axis {
            origin: [11.5, 2.0, -5.0],
            direction: [0.0, 0.0, 2.0],
        };
        let before = [rectangle(0.0, 0.0, 10.0, 5.0)];
        let outward = [rectangle(-2.0, -2.0, 12.0, 7.0)];
        let error = check_revolve_axis(&SketchFrame::XY, &axis, &before, &outward).unwrap_err();
        assert!(error.contains("round the revolve axis"), "{error}");
        assert!(check_revolve_axis(&SketchFrame::XY, &axis, &before, &before).is_ok());
    }
}
