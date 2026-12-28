// SPDX-License-Identifier: MIT
//! Rebuild Surface (mitcad#6976; reference/sweeps-surfaces.md
//! "rebuild_surface"): B-spline faces of a surface body fitted again within
//! `tolerance`, with the fewest control points that do, or with a chosen
//! `degree` and the spans `spans_u` and `spans_v`. Along its edges a face
//! keeps what `continuity` says (its edges, its tangent plane, its
//! curvature across them), so that it meets its neighbours as it did. Faces
//! of other surface types stay as they are. Every face of the body when
//! none is named; a rebuilt face must be bounded by its surface's parameter
//! range alone. The body keeps its id and the faces their names. What
//! became of each face goes to the result ([`super::Extras::rebuilt`]),
//! which the preview reports to the panel.

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo,
    FeatureOutput, References,
};
use crate::ids::BodyUid;
use crate::kernel::{Kernel, RebuildSpans, RebuildSpec};
use crate::parameters::ParamId;
use crate::surfaces::PatchContinuity;
use crate::topo::FaceName;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RebuildSurfaceDef<P = ParamId> {
    pub body: BodyUid,
    /// The faces; none: every face of the body.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceName>,
    /// The farthest a rebuilt face may lie from the face it was (mm, more
    /// than 0).
    pub tolerance: P,
    /// The degree both ways and the spans along U and V, all three; none of
    /// them: the fewest control points within the tolerance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub degree: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spans_u: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spans_v: Option<u32>,
    /// What the faces keep along their edges.
    #[serde(default = "tangent", skip_serializing_if = "is_tangent")]
    pub continuity: PatchContinuity,
}

fn tangent() -> PatchContinuity {
    PatchContinuity::G1
}

fn is_tangent(value: &PatchContinuity) -> bool {
    *value == PatchContinuity::G1
}

/// The degrees and the spans that can be chosen (as
/// geometry/include/mitcad/geometry/rebuild_surface.hpp has them).
const DEGREES: std::ops::RangeInclusive<u32> = 2..=7;
const SPANS: std::ops::RangeInclusive<u32> = 1..=200;

impl<P> RebuildSurfaceDef<P> {
    pub const TYPE: &'static str = "rebuild_surface";
    pub const BASE_NAME: &'static str = "RebuildSurface";

    map_params! {
        RebuildSurfaceDef {
            body: copy,
            faces: clone,
            tolerance: param,
            degree: copy,
            spans_u: copy,
            spans_v: copy,
            continuity: copy,
        }
    }

    /// The chosen degree and spans; None: automatic. Refused when only
    /// some of them are given, or out of their ranges.
    fn chosen(&self) -> Result<Option<RebuildSpans>, String> {
        let (degree, u, v) = match (self.degree, self.spans_u, self.spans_v) {
            (None, None, None) => return Ok(None),
            (Some(degree), Some(u), Some(v)) => (degree, u, v),
            _ => {
                return Err(
                    "a rebuilt surface has a degree and spans both ways, or none of them"
                        .to_owned(),
                );
            }
        };
        if !DEGREES.contains(&degree) {
            return Err(format!(
                "the degree of a rebuilt surface is a whole number from {} to {}, got {degree}",
                DEGREES.start(),
                DEGREES.end()
            ));
        }
        for spans in [u, v] {
            if !SPANS.contains(&spans) {
                return Err(format!(
                    "the spans of a rebuilt surface are a whole number from {} to {}, got {spans}",
                    SPANS.start(),
                    SPANS.end()
                ));
            }
        }
        Ok(Some(RebuildSpans { degree, u, v }))
    }
}

impl FeatureInfo for RebuildSurfaceDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        if !self.faces.is_empty() {
            check_faces(ctx, &self.faces, "faces")?;
        }
        self.chosen().map(|_| ())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let tolerance = value(self.tolerance);
        if !(tolerance > 0.0 && tolerance.is_finite()) {
            return Err(format!(
                "the rebuild tolerance must be greater than zero, got {tolerance}"
            ));
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for RebuildSurfaceDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let tolerance = ctx.positive(self.tolerance)?;
        let shape = ctx.surface_body(self.body)?;
        let faces = if self.faces.is_empty() {
            Vec::new()
        } else {
            require_faces(ctx, self.body, &shape, &self.faces)?
        };
        let spec = RebuildSpec {
            tolerance,
            chosen: self.chosen()?,
            continuity: self.continuity,
        };
        let rebuilt = ctx
            .kernel
            .rebuild_surface(&shape, &faces, &spec)
            .map_err(kernel_error)?;
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, rebuilt.shape)],
            extras: Extras {
                rebuilt: rebuilt.faces,
                ..Extras::default()
            },
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The short form is written back as short, and the chosen basis whole.
    #[test]
    fn a_definition_keeps_its_form() {
        for text in [
            r#"{"body":"F6.b0","tolerance":"0.02"}"#,
            r#"{"body":"F6.b0","faces":["F6:blend"],"tolerance":"0.02","degree":3,"spans_u":5,"spans_v":2,"continuity":"g2"}"#,
        ] {
            let def: RebuildSurfaceDef<String> = serde_json::from_str(text).unwrap();
            assert_eq!(serde_json::to_string(&def).unwrap(), text);
        }
    }
}
