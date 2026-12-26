// SPDX-License-Identifier: MIT
//! Replace face: replaces faces of one body with a target; the neighbouring
//! faces extend or shorten along their own surfaces to the target. The
//! faces and the target may be of any surface type. The target is a plane
//! reference (moved by `offset`), a face of a body or a body (its faces:
//! the surface bodies and construction planes of .f3d designs); a face of
//! the body itself works as a surface too, the body itself does not.
//!
//! The new face is `<feature>:replace(<face>)`, after the first replaced
//! face (pieces `#k`); the other faces keep their names.

use serde::{Deserialize, Serialize};

use super::face_refs::{
    Resolved, add_faces, check_faces, check_tool, kernel_error, map_offset, require_faces,
    resolve_tool,
};
use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::pattern::none;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::topo::FaceName;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplaceFaceDef<P = ParamId> {
    pub body: BodyUid,
    pub faces: Vec<FaceName>,
    /// A plane, a face or another body.
    pub target: GeomRef,
    /// Moves a plane target (not a face) along its normal.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub tangent_chain: bool,
    /// With the tangent chain (mitcad#4429): the faces the chain adds move
    /// with the faces replaced, by the same translation, instead of being
    /// replaced by the target (the faces replaced flat and parallel to a
    /// planar target). Off by default, as the app's Replace Face has it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub carry_tangent: bool,
    /// Keep Appearances (mitcad#5763): the new face keeps the look of the
    /// target it lies on (a face's, else a body's; its only face's for a
    /// body of one face), as Combine's tools' faces do (mitcad#5759). A
    /// plane brings no look. Left out or false: the new face shows the
    /// body's look.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_appearances: bool,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

impl<P> ReplaceFaceDef<P> {
    pub const TYPE: &'static str = "replace_face";
    pub const BASE_NAME: &'static str = "ReplaceFace";

    map_params! {
        ReplaceFaceDef {
            body: copy,
            faces: clone,
            target: clone,
            offset: with(map_offset),
            tangent_chain: copy,
            carry_tangent: copy,
            keep_appearances: copy,
        }
    }
}

impl FeatureInfo for ReplaceFaceDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        self.target.add_to(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(ctx, &self.faces, "faces to replace")?;
        check_tool(
            ctx,
            &self.target,
            Want::Surface,
            self.offset.is_some(),
            None,
            "the target",
        )?;
        match &self.target {
            GeomRef::Body(body) if *body == self.body => Err(format!(
                "the target: body {body} cannot replace its own faces"
            )),
            _ => Ok(()),
        }
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for ReplaceFaceDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let shape = ctx.surface_body(self.body)?;
        let faces = require_faces(ctx, self.body, &shape, &self.faces)?;
        let target = resolve_tool(ctx, &self.target, self.offset, None, &[&shape], false)?;
        let replaced = if self.tangent_chain && self.carry_tangent {
            ctx.kernel
                .replace_faces_carrying_tangent(ctx.uid, &shape, &faces, &target.input())
        } else {
            ctx.kernel
                .replace_faces(ctx.uid, &shape, &faces, &target.input(), self.tangent_chain)
        }
        .map_err(kernel_error)?;
        // The new face keeps the look of the face or body it lies on
        // (mitcad#5763): its name is the feature's own, so the source is
        // recorded here, not found by name.
        let kept_faces = if self.keep_appearances {
            let source = match (&self.target, &target) {
                (GeomRef::Face { body, .. }, Resolved::Face { shape, face }) => Some(
                    super::kept_faces::body_source(ctx.kernel, *body, shape, Some(face)),
                ),
                (GeomRef::Body(body), Resolved::Body { shape }) => Some(
                    super::kept_faces::body_source(ctx.kernel, *body, shape, None),
                ),
                _ => None,
            };
            super::kept_faces::made_from(
                ctx.kernel,
                ctx.uid,
                &["replace"],
                &[(self.body, &replaced)],
                source.as_slice(),
            )
        } else {
            Default::default()
        };
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, replaced)],
            kept_faces,
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ReplaceFaceDef;

    /// `carry_tangent` (mitcad#4429) is off unless given, and left out of
    /// the stored definition when off: definitions stored before it read
    /// and write as they did.
    #[test]
    fn carry_tangent_is_off_unless_given() {
        let plain: ReplaceFaceDef<String> = serde_json::from_value(serde_json::json!(
            {"body": "F2.b0", "faces": ["F2:end(r{c1})"], "target": "xy"}
        ))
        .unwrap();
        assert!(plain.tangent_chain);
        assert!(!plain.carry_tangent);
        let stored = serde_json::to_value(&plain).unwrap();
        assert!(stored.get("carry_tangent").is_none(), "{stored}");
        let carried: ReplaceFaceDef<String> = serde_json::from_value(serde_json::json!(
            {"body": "F2.b0", "faces": ["F2:end(r{c1})"], "target": "xy", "carry_tangent": true}
        ))
        .unwrap();
        assert!(carried.carry_tangent);
        assert_eq!(
            serde_json::to_value(&carried).unwrap()["carry_tangent"],
            true
        );
    }
}
