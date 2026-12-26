// SPDX-License-Identifier: MIT
//! Stitch (mitcad#456): bodies' faces sewn into one body where their edges
//! meet within a tolerance. The first body keeps its id and becomes the
//! sewn body, a solid where the faces close up, else a surface body; the
//! others are consumed. The faces keep their names. Several bodies none of
//! which the kernel sews to another, a solid (which has no open edges)
//! among them, fail with [`KernelError::STITCH_NOTHING_SEWN`], which names
//! Combine, rather than becoming one body of separate pieces (mitcad#4246).
//! Surface bodies alone that meet nowhere still become one body.
//!
//! [`KernelError::STITCH_NOTHING_SEWN`]: crate::kernel::KernelError::STITCH_NOTHING_SEWN

use serde::{Deserialize, Serialize};

use super::face_refs::kernel_error;
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StitchDef<P = ParamId> {
    /// The bodies sewn; the first becomes the result.
    pub bodies: Vec<BodyUid>,
    /// Edges this close are sewn (mm); 0 for the kernel's own precision.
    pub tolerance: P,
    /// Keep Appearances (mitcad#5763): the faces of the other bodies keep
    /// their looks in the sewn body (as Combine's, mitcad#5759). Left out
    /// or false: the sewn body shows the first body's look alone.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_appearances: bool,
}

impl<P> StitchDef<P> {
    pub const TYPE: &'static str = "stitch";
    pub const BASE_NAME: &'static str = "Stitch";

    map_params! {
        StitchDef {
            bodies: clone,
            tolerance: param,
            keep_appearances: copy,
        }
    }
}

fn check_tolerance(tolerance: f64) -> Result<(), String> {
    if tolerance >= 0.0 && tolerance.is_finite() {
        Ok(())
    } else {
        Err(format!(
            "the stitch tolerance must not be negative, got {tolerance}"
        ))
    }
}

impl FeatureInfo for StitchDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for body in &self.bodies {
            references.body(*body);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.bodies.is_empty() {
            return Err("no bodies to stitch selected".to_owned());
        }
        for (i, body) in self.bodies.iter().enumerate() {
            if self.bodies[..i].contains(body) {
                return Err(format!("body {body} is listed more than once"));
            }
            ctx.body(*body)?;
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_tolerance(value(self.tolerance))
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these(self.bodies.iter().copied())
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for StitchDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let Some(first) = self.bodies.first().copied() else {
            return Err("no bodies to stitch selected".to_owned());
        };
        let tolerance = ctx.param(self.tolerance)?;
        check_tolerance(tolerance)?;
        // Mesh bodies are refused (mitcad#399).
        let shapes = self
            .bodies
            .iter()
            .map(|body| ctx.surface_body(*body))
            .collect::<Result<Vec<_>, _>>()?;
        let refs: Vec<&K::Shape> = shapes.iter().collect();
        let sewn = ctx.kernel.stitch(&refs, tolerance).map_err(kernel_error)?;
        let mut changes = vec![BodyChange::Set(first, sewn)];
        changes.extend(self.bodies[1..].iter().map(|b| BodyChange::Remove(*b)));
        // The other bodies' faces keep their looks (mitcad#5763).
        let kept_faces = if self.keep_appearances {
            super::kept_faces::kept_merged(ctx, &changes)
        } else {
            Default::default()
        };
        Ok(FeatureOutput {
            changes,
            kept_faces,
            ..FeatureOutput::default()
        })
    }
}
