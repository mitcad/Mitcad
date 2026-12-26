// SPDX-License-Identifier: MIT
//! Split face: splits faces of one body along a tool (surface
//! intersection, or along a vector for sketch curves). The tool is a plane
//! (moved by `offset`), a face (of any body, extended along its surface
//! with `extend`, the default), a body or sketch curves swept along
//! `direction` (the sketch normal by default). The body's shape does not
//! change; the pieces of each face keep its name with `#k`. Every face must
//! be split. A closest point split is not supported. The tool may also be a
//! curve feature's curve lying on the faces (mitcad#5358, `cut_tool.rs`), which
//! splits them where it lies, an open one lengthened along the faces'
//! surface with `extend`.

use serde::{Deserialize, Serialize};

use super::cut_tool::{CutTool, curve_chains};
use super::face_refs::{
    add_faces, check_faces, extended_tools, kernel_error, map_offset, require_faces, resolve_tool,
};
use super::geom_ref::GeomRef;
use super::mapping::map_params;
use super::pattern::none;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::datum::Vec3;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::topo::FaceName;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitFaceDef<P = ParamId> {
    pub body: BodyUid,
    pub faces: Vec<FaceName>,
    /// A face operation's tool or a curve feature's curve on the faces.
    pub tool: CutTool,
    /// Moves a plane tool along its normal.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    /// The direction sketch curves are swept along (the along vector).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Vec3>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub extend: bool,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

impl<P> SplitFaceDef<P> {
    pub const TYPE: &'static str = "split_face";
    pub const BASE_NAME: &'static str = "SplitFace";

    map_params! {
        SplitFaceDef {
            body: copy,
            faces: clone,
            tool: clone,
            offset: with(map_offset),
            direction: copy,
            extend: copy,
        }
    }
}

impl FeatureInfo for SplitFaceDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        self.tool.add_to(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(ctx, &self.faces, "faces to split")?;
        self.tool.check(
            ctx,
            self.offset.is_some(),
            self.direction,
            "the splitting tool",
        )?;
        match &self.tool {
            CutTool::Tool(GeomRef::Body(body)) if *body == self.body => {
                Err("a body cannot split its own faces".to_owned())
            }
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

impl<K: Kernel> Evaluate<K> for SplitFaceDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let shape = ctx.surface_body(self.body)?;
        let faces = require_faces(ctx, self.body, &shape, &self.faces)?;
        let split = match &self.tool {
            // A curve feature's curve splits the faces where it lies on
            // them (mitcad#5358).
            CutTool::Curve(curve) => {
                let chains = curve_chains(ctx, curve)?;
                ctx.kernel
                    .split_faces_along_curves(ctx.uid, &shape, &faces, &chains, self.extend)
                    .map_err(kernel_error)?
            }
            CutTool::Tool(tool) => {
                let tool = resolve_tool(
                    ctx,
                    tool,
                    self.offset,
                    self.direction,
                    &[&shape],
                    self.extend,
                )?;
                ctx.kernel
                    .split_faces(ctx.uid, &shape, &faces, &tool.input(), self.extend)
                    .map_err(kernel_error)?
            }
        };
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, split)],
            ..FeatureOutput::default()
        })
    }

    /// The tool as the split extends it, for the open command's preview
    /// only (mitcad#712); none for a curve feature's curve, which is not
    /// swept (mitcad#5358).
    fn preview_tool(&self, ctx: &mut EvalContext<'_, K>) -> Option<K::Shape> {
        if !self.extend {
            return None;
        }
        let tool = self.tool.geom()?;
        let shape = ctx.surface_body(self.body).ok()?;
        let tool = resolve_tool(
            ctx,
            tool,
            self.offset,
            self.direction,
            &[&shape],
            self.extend,
        )
        .ok()?;
        extended_tools(ctx.kernel, &[&shape], &[&tool], self.extend)
    }
}
