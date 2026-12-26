// SPDX-License-Identifier: MIT
//! Wrap Body (mitcad#5024; reference/sweeps-surfaces.md "Wrap Body"): bodies bent round an
//! axis parallel to a neutral face, the neutral face's lengths kept, so
//! that a flat tile bent round a ring's axis and repeated with Circular
//! Pattern about the same axis closes the ring.
//!
//! The map ([`crate::kernel::Kernel::wrap_body`]): a point at s across the
//! axis in the neutral plane (from the line under the axis), t along it and
//! h from the plane away from the axis goes to the angle s / R about the
//! axis at the radius R + h, t along the axis as before; R is the axis'
//! distance from the neutral plane. The bodies bend towards the axis' side
//! of the neutral plane; `flip` bends them the other way, round the axis'
//! mirror image in the plane. Bodies that reach the axis (R + h <= 0
//! somewhere), a body wider across the axis than one full turn, and an axis
//! not parallel to the neutral face or on it are refused in words. The
//! bodies keep their ids and their faces their names.
//!
//! A remark says through what angle the bodies wrap and how many copies
//! close a full turn, with the distance of the axis from the neutral face
//! at which a whole number of them does ([`turn_remark`]).
//!
//! Bend By Angle (mitcad#5420): with `angle` the bodies wrap through that
//! angle (above 0, at most a full turn): R is their combined extent across
//! the axis divided by it, the axis giving only the direction and the side
//! (the line under it on the neutral plane stays where it is, s = 0, and
//! the centre of the bend is R from the plane). A body that goes once
//! round (its width 2π R within [`FULL_TURN`]) is wrapped as a closed
//! ring, its meeting ends joined by the kernel (`WrapBodySpec::full_turn`),
//! in either mode. The remark then says the radius used ([`angle_remark`]).

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use super::face_refs::kernel_error;
use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::moves::check_bodies;
use super::pattern::none;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::datum::Vec3;
use crate::ids::BodyUid;
use crate::kernel::{Kernel, WrapBodySpec};
use crate::notice::NoticePlace;
use crate::parameters::ParamId;
use crate::transform::Transform;
use mitcad_vec3::{cross, dot, scale, sub, unit};

/// The sine of the largest angle between the axis and the neutral face
/// taken as parallel.
pub const PARALLEL: f64 = 1.0e-6;

/// The least distance of the axis from the neutral face, mm.
pub const OFF_FACE: f64 = 1.0e-6;

/// The relative tolerance of a full turn: a body whose width across the
/// axis is 2π R within this share of it goes once round (the refusal of a
/// body wider than a full turn has the same).
pub const FULL_TURN: f64 = 1.0e-9;

/// Bodies bent round an axis (see the module's documentation); its one
/// value the optional angle to bend through.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrapBodyDef<P = ParamId> {
    /// Solids and surface bodies.
    pub bodies: Vec<BodyUid>,
    /// A planar face or a plane: the surface whose lengths are kept.
    pub neutral: GeomRef,
    /// A construction axis, a straight edge, a sketch line or the axis of a
    /// round face, parallel to the neutral face and off it.
    pub axis: GeomRef,
    /// Bend the other way: round the axis' mirror image in the neutral
    /// plane.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    /// Bend By Angle (mitcad#5420): radians the bodies wrap through, above
    /// 0 and at most a full turn; the radius follows from their width
    /// across the axis. None (left out of the file): the axis' distance
    /// from the neutral face is the radius.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
}

impl<P> WrapBodyDef<P> {
    pub const TYPE: &'static str = "wrap_body";
    pub const BASE_NAME: &'static str = "WrapBody";

    map_params! {
        WrapBodyDef {
            bodies: clone,
            neutral: clone,
            axis: clone,
            flip: copy,
            angle: option,
        }
    }
}

/// Why a neutral plane and an axis make no wrap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameRefusal {
    NotParallel,
    OnFace,
}

impl FrameRefusal {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotParallel => {
                "the axis is not parallel to the neutral face: pick an axis parallel to it"
            }
            Self::OnFace => {
                "the axis lies on the neutral face: pick an axis off the face, as far from it as \
                 the radius to bend round"
            }
        }
    }

    /// The message when the bodies bend through an angle (mitcad#5420),
    /// where the axis gives only the direction and the side.
    pub fn message_by_angle(self) -> &'static str {
        match self {
            Self::NotParallel => self.message(),
            Self::OnFace => {
                "the axis lies on the neutral face: pick an axis off the face, on the side the \
                 bodies are to bend towards"
            }
        }
    }
}

/// The refusal of an angle that is not above 0 and at most a full turn.
pub const ANGLE_RANGE: &str =
    "the angle to bend through must be above 0 degrees and at most 360 degrees";

/// The refusal of bodies with no width across the axis to bend through an
/// angle.
pub const NO_WIDTH: &str =
    "the bodies have no width across the axis: there is nothing to bend through the angle";

/// The refusal of a body that reaches the axis at the radius an angle
/// gives.
pub const REACHES_BY_ANGLE: &str = "the body reaches the axis at the radius this angle gives: \
     bend through a smaller angle, or pick the neutral face on the axis' side of the body";

/// The wrap of the neutral plane through `plane_origin` with the unit
/// `normal` round the axis through `axis_origin` along `direction`: the
/// foot of the axis on the plane, the axis' direction square to the
/// normal, the normal away from the axis (towards it with `flip`) and the
/// axis' distance from the plane.
pub fn wrap_frame(
    plane_origin: Vec3,
    normal: Vec3,
    axis_origin: Vec3,
    direction: Vec3,
    flip: bool,
) -> Result<WrapBodySpec, FrameRefusal> {
    let normal = unit(normal).ok_or(FrameRefusal::NotParallel)?;
    let direction = unit(direction).ok_or(FrameRefusal::NotParallel)?;
    if dot(direction, normal).abs() > PARALLEL {
        return Err(FrameRefusal::NotParallel);
    }
    let along = unit(sub(direction, scale(normal, dot(direction, normal))))
        .ok_or(FrameRefusal::NotParallel)?;
    let distance = dot(sub(axis_origin, plane_origin), normal);
    if distance.is_nan() || distance.abs() <= OFF_FACE {
        return Err(FrameRefusal::OnFace);
    }
    // The normal towards the axis, then away from it (the other way with
    // flip: the axis' mirror image is on the other side).
    let towards = if distance > 0.0 {
        normal
    } else {
        scale(normal, -1.0)
    };
    let away = if flip { towards } else { scale(towards, -1.0) };
    Ok(WrapBodySpec {
        origin: sub(axis_origin, scale(normal, distance)),
        along,
        away,
        radius: distance.abs(),
        full_turn: false,
    })
}

/// The map from model coordinates into the wrap's: x across the axis (s),
/// y along it (t), z away from it (h).
pub fn to_wrap_coordinates(spec: &WrapBodySpec) -> Transform {
    let across = cross(spec.along, spec.away);
    let rows = [across, spec.along, spec.away];
    Transform {
        linear: rows,
        translation: rows.map(|row| -dot(row, spec.origin)),
    }
}

/// A number for a message: at most `places` decimals, trailing zeros off.
fn rounded(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// The remark on the bodies' extent `width` across the axis (mm) at the
/// radius `radius`: the angle they wrap through and the copies that close a
/// full turn; where those are not a whole number, the radius at which the
/// nearest whole number does.
pub fn turn_remark(width: f64, radius: f64) -> String {
    let angle = width / radius;
    let degrees = rounded(angle.to_degrees(), 2);
    let copies = 2.0 * PI / angle;
    let whole = copies.round().max(1.0);
    if (copies - whole).abs() <= 1.0e-6 * whole {
        return format!(
            "the bodies wrap through {degrees} degrees about the axis: {} copies close a full turn",
            whole as u64
        );
    }
    // N copies of the width close a turn at the radius N w / (2 pi).
    format!(
        "the bodies wrap through {degrees} degrees about the axis: a full turn takes {} copies; \
         {} copies close it with the axis {} mm from the neutral face",
        rounded(copies, 3),
        whole as u64,
        rounded(whole * width / (2.0 * PI), 4)
    )
}

/// The remark of a wrap through `angle` radians (mitcad#5420): the angle
/// and the radius at the neutral face it gives (mm).
pub fn angle_remark(angle: f64, radius: f64) -> String {
    format!(
        "the bodies wrap through {} degrees about the axis at a radius of {} mm",
        rounded(angle.to_degrees(), 2),
        rounded(radius, 4)
    )
}

/// The angle of a Bend By Angle, checked: above 0 and at most a full turn
/// (within [`FULL_TURN`], taken as the full turn).
pub fn checked_angle(angle: f64) -> Result<f64, &'static str> {
    let turn = 2.0 * PI;
    if !(angle.is_finite() && angle > 0.0 && angle <= turn * (1.0 + FULL_TURN)) {
        return Err(ANGLE_RANGE);
    }
    Ok(angle.min(turn))
}

/// Whether a body `width` across the axis goes once round at `radius`:
/// 2π `radius` within [`FULL_TURN`] (wider is refused).
pub fn goes_once_round(width: f64, radius: f64) -> bool {
    let turn = 2.0 * PI * radius;
    (width - turn).abs() <= FULL_TURN * turn
}

impl FeatureInfo for WrapBodyDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for body in &self.bodies {
            references.body(*body);
        }
        self.neutral.add_to(&mut references);
        self.axis.add_to(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_bodies(ctx, &self.bodies)?;
        self.neutral.check(ctx, Want::Plane)?;
        self.axis.check(ctx, Want::Axis)
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these(self.bodies.iter().copied()).making_own_bodies()
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for WrapBodyDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let plane = ctx.plane(&self.neutral)?;
        let axis = ctx.axis(&self.axis)?;
        let normal = cross(plane.x_axis, plane.y_axis);
        let by_angle = self.angle.is_some();
        let mut spec = wrap_frame(plane.origin, normal, axis.origin, axis.direction, self.flip)
            .map_err(|refusal| {
                if by_angle {
                    refusal.message_by_angle()
                } else {
                    refusal.message()
                }
                .to_owned()
            })?;
        let angle = match self.angle {
            Some(id) => Some(checked_angle(ctx.param(id)?).map_err(str::to_owned)?),
            None => None,
        };
        // The bodies' boxes in the wrap's coordinates, (s, t, h): they do
        // not depend on the radius.
        let to_wrap = to_wrap_coordinates(&spec);
        let mut shapes = Vec::with_capacity(self.bodies.len());
        let mut across: Option<(f64, f64)> = None;
        for body in &self.bodies {
            let shape = ctx.surface_body(*body)?;
            let placed = ctx
                .kernel
                .move_shape(&shape, &to_wrap, None)
                .map_err(kernel_error)?;
            let Some(extent) = ctx.kernel.bounding_box(&placed).map_err(kernel_error)? else {
                return Err("the body is empty: there is nothing to wrap".to_owned());
            };
            across = Some(match across {
                Some((low, high)) => (low.min(extent.min[0]), high.max(extent.max[0])),
                None => (extent.min[0], extent.max[0]),
            });
            shapes.push((*body, shape, extent));
        }
        // Bend By Angle (mitcad#5420): the radius at which the bodies'
        // combined width wraps through the angle.
        if let Some(angle) = angle {
            let width = across.map_or(0.0, |(low, high)| high - low);
            if !(width.is_finite() && width > 0.0) {
                return Err(NO_WIDTH.to_owned());
            }
            spec.radius = width / angle;
        }
        let mut wraps = Vec::with_capacity(shapes.len());
        for (body, shape, extent) in shapes {
            let refused = |said: &str| -> String {
                let place = match ctx.kernel.bounding_box(&shape) {
                    Ok(Some(b)) => NoticePlace::Box {
                        min: b.min,
                        max: b.max,
                    },
                    _ => NoticePlace::point(spec.origin),
                };
                crate::notice::placed(said, place, format!("body {body}: {said}"))
            };
            if spec.radius + extent.min[2] <= 1.0e-9 * spec.radius {
                return Err(refused(if by_angle {
                    REACHES_BY_ANGLE
                } else {
                    "the body reaches the axis: move the axis farther from the neutral face, or \
                     pick the neutral face on the axis' side of the body"
                }));
            }
            let width = extent.max[0] - extent.min[0];
            if width > 2.0 * PI * spec.radius * (1.0 + FULL_TURN) {
                return Err(refused(
                    "the body would wrap past one full turn: move the axis farther from the \
                     neutral face",
                ));
            }
            // A body that goes once round is wrapped as a closed ring.
            let own = WrapBodySpec {
                full_turn: goes_once_round(width, spec.radius),
                ..spec
            };
            wraps.push((body, shape, own));
        }
        if let Some((low, high)) = across
            && high - low > 0.0
        {
            let remark = match angle {
                Some(angle) => angle_remark(angle, spec.radius),
                None => turn_remark(high - low, spec.radius),
            };
            ctx.remark(remark, Vec::new());
        }
        let mut changes = Vec::with_capacity(wraps.len());
        for (body, shape, own) in &wraps {
            let wrapped = ctx.kernel.wrap_body(shape, own).map_err(kernel_error)?;
            changes.push(BodyChange::Set(*body, wrapped));
        }
        Ok(FeatureOutput {
            changes,
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_vec3::norm;

    fn near(a: Vec3, b: Vec3) -> bool {
        norm(sub(a, b)) < 1e-12
    }

    #[test]
    fn frame_of_a_plane_and_an_axis() {
        // The plane z = 0 facing up, the axis along y 50 below it.
        let spec = wrap_frame(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [3.0, 7.0, -50.0],
            [0.0, 2.0, 0.0],
            false,
        )
        .unwrap();
        assert!(near(spec.origin, [3.0, 7.0, 0.0]));
        assert!(near(spec.along, [0.0, 1.0, 0.0]));
        assert!(near(spec.away, [0.0, 0.0, 1.0]));
        assert!((spec.radius - 50.0).abs() < 1e-12);
        // Flipped: round the axis' mirror image, 50 above.
        let flipped = wrap_frame(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [3.0, 7.0, -50.0],
            [0.0, 1.0, 0.0],
            true,
        )
        .unwrap();
        assert!(near(flipped.away, [0.0, 0.0, -1.0]));
        assert!(near(flipped.origin, [3.0, 7.0, 0.0]));
        // The wrap's coordinates: x across (y × z = x), y along, z away.
        let t = to_wrap_coordinates(&spec);
        assert!(near(t.apply_point([13.0, 9.0, 2.0]), [10.0, 2.0, 2.0]));
    }

    #[test]
    fn refusals_of_the_frame() {
        assert_eq!(
            wrap_frame(
                [0.0; 3],
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 5.0],
                [0.0, 1.0, 0.1],
                false
            ),
            Err(FrameRefusal::NotParallel)
        );
        assert_eq!(
            wrap_frame(
                [0.0; 3],
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                false
            ),
            Err(FrameRefusal::OnFace)
        );
    }

    #[test]
    fn copies_that_close_a_turn() {
        // 20 mm at 50 mm: 0.4 rad, 22.92 degrees, 15.708 copies; 16 close
        // it at 16 x 20 / 2 pi = 50.9296 mm.
        assert_eq!(
            turn_remark(20.0, 50.0),
            "the bodies wrap through 22.92 degrees about the axis: a full turn takes 15.708 \
             copies; 16 copies close it with the axis 50.9296 mm from the neutral face"
        );
        // 60 degrees: 6 copies.
        assert_eq!(
            turn_remark(PI * 10.0 / 3.0, 10.0),
            "the bodies wrap through 60 degrees about the axis: 6 copies close a full turn"
        );
    }

    #[test]
    fn bend_by_angle_helpers() {
        // 200 mm through 360 degrees: R = 200 / 2 pi = 31.831 mm.
        let radius = 200.0 / (2.0 * PI);
        assert_eq!(
            angle_remark(2.0 * PI, radius),
            "the bodies wrap through 360 degrees about the axis at a radius of 31.831 mm"
        );
        assert_eq!(
            angle_remark(PI, 200.0 / PI),
            "the bodies wrap through 180 degrees about the axis at a radius of 63.662 mm"
        );
        // The angle's range: above 0, at most a full turn (a hair over it
        // taken as the full turn).
        assert_eq!(checked_angle(PI), Ok(PI));
        assert_eq!(checked_angle(2.0 * PI * (1.0 + 1.0e-12)), Ok(2.0 * PI));
        for wrong in [0.0, -1.0, 2.0 * PI * 1.001, f64::NAN, f64::INFINITY] {
            assert_eq!(checked_angle(wrong), Err(ANGLE_RANGE), "{wrong}");
        }
        // Once round: 2 pi R within 1e-9 of it.
        assert!(goes_once_round(200.0, radius));
        assert!(goes_once_round(200.0 * (1.0 - 1.0e-12), radius));
        assert!(!goes_once_round(199.99, radius));
        assert!(!goes_once_round(100.0, radius));
    }
}
