// SPDX-License-Identifier: MIT
//! Fillet Radius (mitcad#8202, GitHub mitcad/Mitcad#2190): the radius of a
//! rounding on the finished body set to the value asked for, whether a Fillet
//! made it or it came with an imported solid. Unlike a bore
//! ([`super::RadialDimensionDef`]) a rounding cannot change about its own
//! axis: it touches the faces along its sides, which stay where they are, so
//! its axis moves with the radius.
//!
//! The feature stores the target, not the change: each recompute reads the
//! rounding on the body before it and makes it again at the radius between the
//! same faces ([`Kernel::set_rounding_radius`]: taken away, and the edge it
//! leaves rounded), then reads the radius back from the result. A picked face
//! stands for its whole tangent chain of roundings of one radius. A body that
//! has the radius already goes on as it is.

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::geom_ref::placed_at;
use super::mapping::map_params;
use super::move_face::LEVEL;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::ids::BodyUid;
use crate::kernel::{Kernel, Rounding};
use crate::notice::NoticePlace;
use crate::parameters::ParamId;
use crate::topo::FaceName;

/// Holds the radius of roundings of one body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoundingRadiusDef<P = ParamId> {
    pub body: BodyUid,
    /// Faces of the roundings, one or more of each tangent chain.
    pub faces: Vec<FaceName>,
    /// More than 0.
    pub radius: P,
}

/// How far the radius read back from the result may be off the one asked for
/// (mm).
const REACHED: f64 = 1e-5;

/// The same where the radius is measured across a blend surface, which
/// follows the rolling ball within the geometry kernel's approximation
/// (relative; `geometry/src/draft_rounds.cpp`, `kRadiusSpread`).
const MEASURED: f64 = 1e-3;

const NOT_REACHED: &str = "the rounding cannot be set to this radius: the faces around it do not \
     let it grow or shrink that far";

/// The refusals of `geometry/src/rounding_radius.cpp` as a person reads them,
/// listed as whole messages so that each is a template of the model's
/// messages, as Offset Face's ([`super::offset_face::GEOMETRY_REFUSALS`]). A
/// test checks that the geometry still says them.
pub const GEOMETRY_REFUSALS: [&str; 4] = [
    NOT_A_ROUNDING,
    "the rounding cannot be set to another radius: the faces beside it do not meet in an edge when it is taken away",
    "the neighboring faces leave no room for a rounding of this radius",
    "the rounding meets other roundings, which cannot be made again with it at this radius",
];

const NOT_A_ROUNDING: &str = "the face is not a rounding of one radius between two faces it runs smoothly into: select the rounding of an edge";

impl<P> RoundingRadiusDef<P> {
    pub const TYPE: &'static str = "rounding_radius";
    pub const BASE_NAME: &'static str = "FilletRadius";

    map_params! {
        RoundingRadiusDef {
            body: copy,
            faces: clone,
            radius: param,
        }
    }
}

impl FeatureInfo for RoundingRadiusDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(ctx, &self.faces, "roundings to set the radius of")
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

/// Whether the rounding read back has the radius asked for.
fn reached(now: &Rounding, target: f64) -> bool {
    let within = if now.measured {
        REACHED.max(MEASURED * target)
    } else {
        REACHED
    };
    (now.radius - target).abs() <= within
}

impl<K: Kernel> Evaluate<K> for RoundingRadiusDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let target = ctx.positive(self.radius)?;
        let shape = ctx.surface_body(self.body)?;
        let faces = require_faces(ctx, self.body, &shape, &self.faces)?;
        let mut there = true;
        for face in &faces {
            let before = ctx
                .kernel
                .rounding(&shape, face)
                .map_err(kernel_error)?
                .ok_or_else(|| at(face, self.body, NOT_A_ROUNDING))?;
            there = there && (before.radius - target).abs() <= LEVEL;
        }
        let result = if there {
            shape
        } else {
            let result = ctx
                .kernel
                .set_rounding_radius(ctx.uid, &shape, &faces, target)
                .map_err(kernel_error)?;
            for face in &faces {
                let now = ctx.kernel.rounding(&result, face).map_err(kernel_error)?;
                if !now.is_some_and(|now| reached(&now, target)) {
                    return Err(at(face, self.body, NOT_REACHED));
                }
            }
            ctx.warn_notes(&result);
            result
        };
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, result)],
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::GEOMETRY_REFUSALS;
    use crate::test_support::joined_literals;

    /// The refusals listed are still the geometry's (mitcad#8202).
    #[test]
    fn the_listed_refusals_are_the_geometrys() {
        let source = joined_literals(include_str!("../../../../geometry/src/rounding_radius.cpp"));
        for refusal in GEOMETRY_REFUSALS {
            assert!(
                source.contains(refusal),
                "the geometry no longer says \"{refusal}\""
            );
        }
    }
}
