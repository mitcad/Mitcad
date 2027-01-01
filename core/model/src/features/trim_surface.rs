// SPDX-License-Identifier: MIT
//! Trim (mitcad#455): a surface body cut by a tool, keeping the pieces the
//! keep points pick (the piece nearest each) or, with `keep_all`, every
//! piece as a sheet of its own (mitcad#8120). The tool is a face
//! operation's: a plane (moved by `offset`), a face (of any body, extended
//! along its surface with `extend`, the default), a body, or sketch curves
//! (open or closed) swept both ways along `direction` (the sketch normal by
//! default), open chains that do not reach across the body lengthened at
//! their free ends with `extend` (mitcad#4509, `tool_curves.rs`), or a
//! curve feature's curve lying on the surface (mitcad#5358, `cut_tool.rs`),
//! which cuts it where it lies, an open one lengthened along the surface
//! with `extend`. The body keeps its id; its faces keep their names (`#k`
//! for pieces).

use serde::{Deserialize, Serialize};

use super::cut_tool::{CutTool, curve_chains};
use super::face_refs::{
    Resolved, chains_sheet, extended_open_chains, extended_tools, kernel_error, map_offset,
    resolve_tool,
};
use super::geom_ref::GeomRef;
use super::mapping::map_params;
use super::path::{self, SketchCurves};
use super::pattern::none;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::datum::Vec3;
use crate::exchange::BodyKind;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::surface_modelling::{TrimSpec, TrimTool};
use crate::sweeps::PathCurve;
use mitcad_vec3::unit;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrimSurfaceDef<P = ParamId> {
    /// A surface body.
    pub body: BodyUid,
    /// A face operation's tool or a curve feature's curve on the surface.
    pub tool: CutTool,
    /// Moves a plane tool along its normal.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    /// The direction sketch curves are swept along.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Vec3>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub extend: bool,
    /// Points (mm, the component's coordinates) that pick the pieces kept;
    /// none with `keep_all`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<[f64; 3]>,
    /// Every piece stays, each a sheet of its own in the body (mitcad#8120).
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_all: bool,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

impl<P> TrimSurfaceDef<P> {
    pub const TYPE: &'static str = "trim_surface";
    pub const BASE_NAME: &'static str = "Trim";

    map_params! {
        TrimSurfaceDef {
            body: copy,
            tool: clone,
            offset: with(map_offset),
            direction: copy,
            extend: copy,
            keep: clone,
            keep_all: copy,
        }
    }
}

impl FeatureInfo for TrimSurfaceDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        self.tool.add_to(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        self.tool.check(
            ctx,
            self.offset.is_some(),
            self.direction,
            "the trimming tool",
        )?;
        if matches!(self.tool, CutTool::Tool(GeomRef::Body(b)) if b == self.body) {
            return Err(format!("body {} cannot trim itself", self.body));
        }
        if self.keep_all && !self.keep.is_empty() {
            return Err("keep_all keeps every piece: leave out the keep points".to_owned());
        }
        if !self.keep_all && self.keep.is_empty() {
            return Err("no point picks the pieces to keep".to_owned());
        }
        if self.keep.iter().flatten().any(|v| !v.is_finite()) {
            return Err("a keep point is not finite".to_owned());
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

impl<K: Kernel> Evaluate<K> for TrimSurfaceDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let shape = ctx.surface_body(self.body)?;
        if matches!(ctx.kernel.body_kind(&shape), Ok(BodyKind::Solid)) {
            return Err(format!(
                "body {} (from {}) is a solid; Trim trims surface bodies (Split Body divides solids)",
                self.body,
                ctx.feature_name(self.body.feature)
            ));
        }
        let tool = match &self.tool {
            // A curve feature's curve cuts the surface where it lies on it
            // (mitcad#5358).
            CutTool::Curve(curve) => {
                let chains = curve_chains(ctx, curve)?;
                let spec = TrimSpec {
                    body: &shape,
                    tool: TrimTool::OnSurface { chains: &chains },
                    extend: self.extend,
                    keep: &self.keep,
                    keep_all: self.keep_all,
                };
                let trimmed = ctx.kernel.trim_surface(&spec).map_err(kernel_error)?;
                return Ok(FeatureOutput {
                    changes: vec![BodyChange::Set(self.body, trimmed)],
                    ..FeatureOutput::default()
                });
            }
            CutTool::Tool(tool) => tool,
        };
        // Sketch curves are swept as chains, open ones too; other tools
        // are a face operation's.
        let trimmed = if let Some((_, chains, direction)) = self.curve_chains(ctx, tool, &shape)? {
            let spec = TrimSpec {
                body: &shape,
                tool: TrimTool::Curves {
                    chains: &chains,
                    direction,
                },
                extend: self.extend,
                keep: &self.keep,
                keep_all: self.keep_all,
            };
            ctx.kernel.trim_surface(&spec).map_err(kernel_error)?
        } else {
            let tool = resolve_tool(
                ctx,
                tool,
                self.offset,
                self.direction,
                &[&shape],
                self.extend,
            )?;
            let spec = TrimSpec {
                body: &shape,
                tool: TrimTool::Tool(tool.input()),
                extend: self.extend,
                keep: &self.keep,
                keep_all: self.keep_all,
            };
            ctx.kernel.trim_surface(&spec).map_err(kernel_error)?
        };
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, trimmed)],
            ..FeatureOutput::default()
        })
    }

    /// The tool as the trim extends it, for the open command's preview
    /// only (mitcad#712); sketch curves swept as the trim sweeps them, open
    /// ones lengthened (mitcad#4509). None for a curve feature's curve,
    /// which is not swept (mitcad#5358): the curve itself is in the view.
    fn preview_tool(&self, ctx: &mut EvalContext<'_, K>) -> Option<K::Shape> {
        if !self.extend {
            return None;
        }
        let tool = self.tool.geom()?;
        let shape = ctx.surface_body(self.body).ok()?;
        let tool = match self.curve_chains(ctx, tool, &shape).ok()? {
            Some((frame, chains, direction)) => Resolved::Sheet {
                shape: chains_sheet(ctx, &frame, &chains, direction, &[&shape]).ok()?,
            },
            None => resolve_tool(
                ctx,
                tool,
                self.offset,
                self.direction,
                &[&shape],
                self.extend,
            )
            .ok()?,
        };
        extended_tools(ctx.kernel, &[&shape], &[&tool], self.extend)
    }
}

impl TrimSurfaceDef {
    /// A sketch-curve tool's chains as the trim sweeps them, with the
    /// sketch's frame and the unit sweep direction: every chain of the
    /// curves, open ones lengthened by Extend Trimming Tool when they do not
    /// reach across the body (mitcad#4509). None for other tools.
    fn curve_chains<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        tool: &GeomRef,
        shape: &K::Shape,
    ) -> Result<Option<CurveChains>, String> {
        let GeomRef::SketchCurves { sketch, curves } = tool else {
            return Ok(None);
        };
        let curves = SketchCurves {
            sketch: *sketch,
            curves: curves.clone(),
            chain: false,
            reversed: false,
        };
        let output = ctx.sketch(*sketch)?;
        let frame = output.frame;
        let mut chains = path::wall_chains(curves.curves_on(ctx, &frame)?, &frame)?;
        let direction = match self.direction {
            Some(d) => unit(d).ok_or("the direction is zero")?,
            None => frame.normal(),
        };
        if self.extend {
            chains = extended_open_chains(ctx, &frame, chains, direction, &[shape]);
        }
        Ok(Some((frame, chains, direction)))
    }
}

/// A sketch-curve tool's frame, chains and unit sweep direction.
type CurveChains = (SketchFrame, Vec<Vec<PathCurve>>, [f64; 3]);
