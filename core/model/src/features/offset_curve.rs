// SPDX-License-Identifier: MIT
//! Offset Curve (mitcad#3532, GitHub mitcad/Mitcad#1166): a curve at a
//! distance from a source curve measured along one support face, as a 3D
//! curve on that face. The source is a path ([`CurvePath`]: edges of a
//! body, sketch curves, the curve of a curve feature, a 3D sketch's
//! curves) lying on the face; from each place of it the kernel follows the
//! face square to the source for the distance (a geodesic step by step over
//! the surface) and fits one smooth curve on the surface through the places
//! reached ([`Kernel::offset_curve_on_face`]). A positive distance goes to
//! the left of the source's direction seen from outside the face, a
//! negative one to the right; `flip` takes the other side. Planar offsets
//! in a sketch stay the sketch's Offset.
//!
//! A source that turns at corners is offset in one go (since the second
//! round of mitcad#3532): each smooth run on its own, the runs' offsets
//! cut where they cross where the source turns towards the offset's side,
//! and joined by an arc at the distance round the corner where it turns
//! away.
//!
//! What the face cannot hold is refused in words: a source that does not
//! lie on the face, an offset that runs off the face (past its boundary or
//! into a hole) at that distance, one that folds over itself, and runs
//! whose offsets meet nowhere at a corner.
//!
//! The curve is the feature's [`Extras::curve`], its pieces named
//! `F5:curve1`, `F5:curve2`, ... in order (one for a smooth source): a path
//! for the features after it, as a Curve on Face's.
//! It follows the source, the face and the distance whenever they change.

use serde::{Deserialize, Serialize};

use super::geom_ref::{GeomRef, Resolver, Want};
use super::mapping::map_params;
use super::path::CurvePath;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo, FeatureOutput,
    References,
};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sweeps::PathCurve;

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffsetCurveDef<P = ParamId> {
    /// The curve offset: edges of a body, sketch curves, a curve feature's
    /// curve or a 3D sketch's curves, joined end to end, on the face.
    pub source: CurvePath,
    /// The face of a body the distance is measured along.
    pub face: GeomRef,
    /// The distance along the face (mm): positive to the left of the
    /// source's direction seen from outside the face, negative to the
    /// right.
    pub distance: P,
    /// Takes the other side.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
}

impl<P> OffsetCurveDef<P> {
    pub const TYPE: &'static str = "offset_curve";
    pub const BASE_NAME: &'static str = "OffsetCurve";

    map_params! {
        OffsetCurveDef {
            source: clone,
            face: clone,
            distance: param,
            flip: copy,
        }
    }
}

/// A distance checked: finite and not zero.
fn distance(value: f64) -> Result<f64, String> {
    if !value.is_finite() {
        return Err(format!(
            "the offset curve's distance must be a finite length, got {value}"
        ));
    }
    if value.abs() <= 1e-9 {
        return Err(
            "the offset curve's distance is zero: it would lie on its source; give a distance"
                .to_owned(),
        );
    }
    Ok(value)
}

impl FeatureInfo for OffsetCurveDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.source.add_references(&mut references);
        self.face.add_to(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.source
            .check(ctx)
            .map_err(|e| format!("the offset curve's source: {e}"))?;
        self.face.check(ctx, Want::Face)
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        distance(value(self.distance)).map(|_| ())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: its curve is made again.
        false
    }
}

impl<K: Kernel> Evaluate<K> for OffsetCurveDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let GeomRef::Face { body, face } = &self.face else {
            return Err("an offset curve needs a face of a body to measure along".to_owned());
        };
        let mut along = distance(ctx.param(self.distance)?)?;
        if self.flip {
            along = -along;
        }
        let source = self
            .source
            .resolve(ctx)
            .map_err(|e| format!("the offset curve's source: {e}"))?;
        if source.is_empty() {
            return Err("the offset curve's source has no curves".to_owned());
        }
        let shape = Resolver::shape(&mut *ctx, *body)?;
        let found = super::renamed::face_for(&mut *ctx, (*body, &shape), face)?;
        let pieces = ctx
            .kernel
            .offset_curve_on_face(&shape, &found, &source, along)
            .map_err(|e| format!("offset curve: {e}"))?;
        if pieces.is_empty() {
            return Err("the offset curve could not be made".to_owned());
        }
        let uid = ctx.uid;
        Ok(FeatureOutput {
            extras: Extras::of_curve(
                pieces
                    .into_iter()
                    .enumerate()
                    .map(|(i, curve)| PathCurve {
                        name: format!("{uid}:curve{}", i + 1),
                        curve,
                    })
                    .collect(),
            ),
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_checked() {
        assert_eq!(distance(5.0), Ok(5.0));
        assert_eq!(distance(-2.5), Ok(-2.5));
        assert!(distance(0.0).unwrap_err().contains("zero"));
        assert!(distance(f64::INFINITY).unwrap_err().contains("finite"));
    }
}
