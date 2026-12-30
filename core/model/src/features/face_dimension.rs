// SPDX-License-Identifier: MIT
//! Linear Dimension and Radial Dimension of a body's faces (mitcad#7919,
//! GitHub mitcad/Mitcad#2101): a size of the finished body set to the value
//! asked for, without the sketch it came from. A linear dimension holds the
//! distance between two parallel flat faces: the first stays, the second
//! moves along its normal, on the side of the first it is on. A radial
//! dimension holds the radius of a bore or a boss about its own axis.
//!
//! The feature stores the target, not the change: each recompute reads the
//! size the body has there and offsets the face by the difference
//! ([`Kernel::offset_faces_keeping_rounds`]: the neighbouring faces follow
//! along their surfaces, the roundings beside the face stay at their radius,
//! the faces keep their names), then reads the size back from the result. A
//! body that has the size already goes on as it is.

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::geom_ref::placed_at;
use super::mapping::map_params;
use super::move_face::{LEVEL, parallel};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::ids::BodyUid;
use crate::kernel::{Cylinder, Kernel, Plane};
use crate::notice::NoticePlace;
use crate::parameters::ParamId;
use crate::topo::FaceName;
use mitcad_vec3::{cross, dot, norm, sub, unit};

/// Holds the distance between two parallel flat faces of one body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinearDimensionDef<P = ParamId> {
    pub body: BodyUid,
    /// The face the distance is measured from; it stays.
    pub fixed: FaceName,
    /// The face that moves to the distance.
    pub moved: FaceName,
    /// Across the faces, more than 0.
    pub distance: P,
}

/// Holds the radius of a cylindrical face, a bore's or a boss's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadialDimensionDef<P = ParamId> {
    pub body: BodyUid,
    pub face: FaceName,
    /// More than 0.
    pub radius: P,
}

/// How far the size read back from the result may be off the one asked for
/// (mm): what the offset of an imported body's faces leaves.
const REACHED: f64 = 1e-5;

const NOT_FLAT: &str = "a selected face is not flat: select two parallel flat faces of one body";
const NOT_PARALLEL: &str = "the two faces are not parallel: select two parallel flat faces";
const IN_ONE_PLANE: &str =
    "the two faces lie in one plane: select two parallel faces with a distance between them";
const SAME_FACE: &str = "the same face is selected twice: select two parallel flat faces";
const NOT_ROUND: &str = "the face is not cylindrical: select the wall of a round bore or boss";
const DISTANCE_NOT_REACHED: &str = "the faces cannot be set to this distance: the faces around \
     them do not let the second one move there";
const RADIUS_NOT_REACHED: &str = "the face cannot be set to this radius: the faces around it do \
     not let it grow or shrink that far";

/// The refusal of `offset_faces_keeping_rounds`
/// (`geometry/src/offset_carried.cpp`) as a person reads it, listed as a
/// whole message so that it is a template of the model's messages, as
/// Offset Face's ([`super::offset_face::GEOMETRY_REFUSALS`], which has those
/// of the offset itself). A test checks that the geometry still says it.
pub const GEOMETRY_REFUSALS: [&str; 1] = [
    "the round face runs smoothly into the faces along its sides, as a rounding or the end of a slot does, so its radius cannot change about its axis without moving them",
];

impl<P> LinearDimensionDef<P> {
    pub const TYPE: &'static str = "linear_dimension";
    pub const BASE_NAME: &'static str = "LinearDimension";

    map_params! {
        LinearDimensionDef {
            body: copy,
            fixed: clone,
            moved: clone,
            distance: param,
        }
    }
}

impl<P> RadialDimensionDef<P> {
    pub const TYPE: &'static str = "radial_dimension";
    pub const BASE_NAME: &'static str = "RadialDimension";

    map_params! {
        RadialDimensionDef {
            body: copy,
            face: clone,
            radius: param,
        }
    }
}

impl FeatureInfo for LinearDimensionDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, [&self.fixed, &self.moved]);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        if self.fixed == self.moved {
            return Err(at(&self.moved, self.body, SAME_FACE));
        }
        check_faces(
            ctx,
            &[self.fixed.clone(), self.moved.clone()],
            "faces to set the distance of",
        )
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if value(self.distance) > 0.0 {
            Ok(())
        } else {
            Err("the distance between the faces must be greater than zero".to_owned())
        }
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl FeatureInfo for RadialDimensionDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, [&self.face]);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(
            ctx,
            std::slice::from_ref(&self.face),
            "face to set the radius of",
        )
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if value(self.radius) > 0.0 {
            Ok(())
        } else {
            Err("the radius must be greater than zero".to_owned())
        }
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

/// `said` about `face` of `body`, which the view paints; agents read its
/// name.
fn at(face: &FaceName, body: BodyUid, said: &str) -> String {
    placed_at(
        NoticePlace::face(face.to_string()),
        body,
        said,
        format!("face {face}: {said}"),
    )
}

/// Where the second face's plane lies from the first one's along its own
/// normal (below 0: behind it). None for planes that are not parallel.
fn spacing(fixed: &Plane, moved: &Plane) -> Option<f64> {
    let normal = unit(moved.normal)?;
    parallel(fixed.normal, normal).then(|| dot(sub(moved.origin, fixed.origin), normal))
}

/// [`spacing`] of two faces of a shape; None too for a face that is gone or
/// not flat there.
fn spacing_on<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    fixed: &FaceName,
    moved: &FaceName,
) -> Option<f64> {
    let from = kernel.face_plane(shape, fixed).ok()?;
    let to = kernel.face_plane(shape, moved).ok()?;
    spacing(&from, &to)
}

/// Whether two cylinders have one axis, whichever way it points.
fn same_axis(a: &Cylinder, b: &Cylinder) -> bool {
    let between = sub(b.axis.origin, a.axis.origin);
    unit(a.axis.direction).is_some_and(|along| {
        parallel(along, b.axis.direction) && norm(cross(between, along)) <= REACHED
    })
}

fn output<S>(body: BodyUid, shape: S) -> FeatureOutput<S> {
    FeatureOutput {
        changes: vec![BodyChange::Set(body, shape)],
        ..FeatureOutput::default()
    }
}

impl<K: Kernel> Evaluate<K> for LinearDimensionDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let target = ctx.positive(self.distance)?;
        let shape = ctx.surface_body(self.body)?;
        let faces = require_faces(
            ctx,
            self.body,
            &shape,
            &[self.fixed.clone(), self.moved.clone()],
        )?;
        let [fixed, moved] = faces.as_slice() else {
            return Err(SAME_FACE.to_owned());
        };
        let plane = |face: &FaceName| {
            ctx.kernel
                .face_plane(&shape, face)
                .map_err(|_| at(face, self.body, NOT_FLAT))
        };
        let (from, to) = (plane(fixed)?, plane(moved)?);
        let level = spacing(&from, &to).ok_or_else(|| at(moved, self.body, NOT_PARALLEL))?;
        if level.abs() <= LEVEL {
            return Err(at(moved, self.body, IN_ONE_PLANE));
        }
        // Along the moved face's normal, out of the material: away from the
        // first face where it lies in front of it, towards it behind it.
        let change = level.signum() * (target - level.abs());
        if change.abs() <= LEVEL {
            return Ok(output(self.body, shape));
        }
        let result = ctx
            .kernel
            .offset_faces_keeping_rounds(ctx.uid, &shape, std::slice::from_ref(moved), change)
            .map_err(kernel_error)?;
        let reached = spacing_on(ctx.kernel, &result, fixed, moved)
            .is_some_and(|now| (now - level.signum() * target).abs() <= REACHED);
        if !reached {
            return Err(at(moved, self.body, DISTANCE_NOT_REACHED));
        }
        Ok(output(self.body, result))
    }
}

impl<K: Kernel> Evaluate<K> for RadialDimensionDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let target = ctx.positive(self.radius)?;
        let shape = ctx.surface_body(self.body)?;
        let faces = require_faces(ctx, self.body, &shape, std::slice::from_ref(&self.face))?;
        let [face] = faces.as_slice() else {
            return Err(NOT_ROUND.to_owned());
        };
        let before = ctx
            .kernel
            .face_cylinder(&shape, face)
            .map_err(|_| at(face, self.body, NOT_ROUND))?;
        // Out of the material: a boss grows, a bore's wall moves towards its
        // axis.
        let growth = target - before.radius;
        let change = if before.internal { -growth } else { growth };
        if change.abs() <= LEVEL {
            return Ok(output(self.body, shape));
        }
        let result = ctx
            .kernel
            .offset_faces_keeping_rounds(ctx.uid, &shape, &faces, change)
            .map_err(kernel_error)?;
        let reached = ctx
            .kernel
            .face_cylinder(&result, face)
            .is_ok_and(|now| (now.radius - target).abs() <= REACHED && same_axis(&before, &now));
        if !reached {
            return Err(at(face, self.body, RADIUS_NOT_REACHED));
        }
        Ok(output(self.body, result))
    }
}

#[cfg(test)]
mod tests {
    use super::GEOMETRY_REFUSALS;
    use crate::test_support::joined_literals;

    /// The refusal listed is still the geometry's (mitcad#7919).
    #[test]
    fn the_listed_refusals_are_the_geometrys() {
        let source = joined_literals(include_str!("../../../../geometry/src/offset_carried.cpp"));
        for refusal in GEOMETRY_REFUSALS {
            assert!(
                source.contains(refusal),
                "the geometry no longer says \"{refusal}\""
            );
        }
    }
}
