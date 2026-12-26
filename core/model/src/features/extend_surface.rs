// SPDX-License-Identifier: MIT
//! Extend (mitcad#455): a surface body's faces extended `distance` past
//! named edges of their open boundary: the surface continued (`natural`),
//! or leaving the edge tangent to it (`tangent`) or also with its
//! curvature (`curvature`). The body keeps its id and its faces their
//! names; each extended face stays one face.
//!
//! Since mitcad#3666 (GitHub mitcad/Mitcad#1236) a negative `distance` sets
//! the boundary back instead: a strip as wide taken off along the edges,
//! measured along the face's own surface (the mode does not matter). And
//! instead of a distance, `to` (the "To Object" extent) names what the
//! surface is continued up to: sketch curves, an edge, a face, a body or a
//! plane ([`Want::Bound`]); the continuation stops where the object meets
//! it, on the side of the face.

use serde::{Deserialize, Serialize};

use super::face_refs::kernel_error;
use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::path::SketchCurves;
use super::pattern::none;
use super::sheet_edges::{self, OpeningEdgesRef};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::exchange::BodyKind;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::surface_modelling::{ExtendMode, ExtendTarget, OpeningEdges};
use crate::sweeps::PathCurve;
use crate::topo::{EdgeName, TopoName};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtendSurfaceDef<P = ParamId> {
    /// A surface body.
    pub body: BodyUid,
    /// Named edges of its open boundary.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeName>,
    /// Free edges of its openings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<OpeningEdgesRef>,
    /// How far past the edges (mm, along the surface): more than 0
    /// extends the surface, less than 0 sets its boundary back
    /// (mitcad#3666). Left out with `to`.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub distance: Option<P>,
    #[serde(default, skip_serializing_if = "ExtendMode::is_natural")]
    pub mode: ExtendMode,
    /// The "To Object" extent (mitcad#3666): what the surface is continued
    /// up to instead of a distance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<GeomRef>,
}

impl<P> ExtendSurfaceDef<P> {
    pub const TYPE: &'static str = "extend_surface";
    pub const BASE_NAME: &'static str = "Extend";

    map_params! {
        ExtendSurfaceDef {
            body: copy,
            edges: clone,
            openings: clone,
            distance: option,
            mode: copy,
            to: clone,
        }
    }
}

impl FeatureInfo for ExtendSurfaceDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        references.edges(&self.edges);
        sheet_edges::add_references(&mut references, &self.openings);
        if let Some(to) = &self.to {
            to.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        if self.edges.is_empty() && self.openings.is_empty() {
            return Err("no edges selected".to_owned());
        }
        if !self.edges.is_empty() {
            ctx.edges(&self.edges)?;
        }
        sheet_edges::check(ctx, &self.openings)?;
        match (&self.to, self.distance.is_some()) {
            (Some(_), true) => {
                Err("Extend takes a distance or an object to extend up to, not both".to_owned())
            }
            (None, false) => Err("Extend needs a distance or an object to extend up to".to_owned()),
            (Some(to), false) => {
                to.check(ctx, Want::Bound)
                    .map_err(|e| format!("the object to extend up to: {e}"))?;
                if matches!(to, GeomRef::Body(b) if *b == self.body) {
                    return Err("a surface cannot be extended up to itself".to_owned());
                }
                Ok(())
            }
            (None, true) => Ok(()),
        }
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let Some(distance) = self.distance else {
            return Ok(());
        };
        let distance = value(distance);
        if distance != 0.0 && distance.is_finite() {
            Ok(())
        } else {
            Err(format!(
                "the extension must not be zero (a negative one sets the boundary back), got \
                 {distance}"
            ))
        }
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for ExtendSurfaceDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let distance = match self.distance {
            Some(id) => Some(ctx.param(id)?),
            None => None,
        };
        let shape = ctx.surface_body(self.body)?;
        if matches!(ctx.kernel.body_kind(&shape), Ok(BodyKind::Solid)) {
            return Err(format!(
                "body {} (from {}) is a solid; Extend extends surface bodies",
                self.body,
                ctx.feature_name(self.body.feature)
            ));
        }
        let edges = if self.edges.is_empty() {
            Vec::new()
        } else {
            ctx.require_edges(self.body, &shape, &self.edges)?
        };
        let resolved = sheet_edges::resolve(ctx, self.body, &shape, &self.openings)?;
        let openings = sheet_edges::kernel_openings(&resolved);
        let extended = match (&self.to, distance) {
            (Some(to), _) => extend_to(ctx, &shape, &edges, &openings, to, self.mode)?,
            (None, Some(distance)) if distance != 0.0 && distance.is_finite() => ctx
                .kernel
                .extend_surface(&shape, &edges, &openings, distance, self.mode)
                .map_err(kernel_error)?,
            (None, Some(distance)) => {
                return Err(format!(
                    "the extension must not be zero (a negative one sets the boundary back), \
                     got {distance}"
                ));
            }
            (None, None) => {
                return Err("Extend needs a distance or an object to extend up to".to_owned());
            }
        };
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, extended)],
            ..FeatureOutput::default()
        })
    }
}

/// The surface extended up to the object `to` (mitcad#3666): sketch curves
/// and edges as curves in model space, a face or a body as its faces, other
/// references as the plane they stand for.
fn extend_to<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    shape: &K::Shape,
    edges: &[EdgeName],
    openings: &[OpeningEdges<'_>],
    to: &GeomRef,
    mode: ExtendMode,
) -> Result<K::Shape, String> {
    let with_target = |ctx: &mut EvalContext<'_, K>, target: &ExtendTarget<'_, K::Shape>| {
        ctx.kernel
            .extend_surface_to(shape, edges, openings, target, mode)
            .map_err(kernel_error)
    };
    match to {
        GeomRef::SketchCurves { sketch, curves } => {
            let frame = ctx.sketch(*sketch)?.frame;
            let curves = SketchCurves {
                sketch: *sketch,
                curves: curves.clone(),
                chain: false,
                reversed: false,
            };
            let pieces = curves.curves_on(ctx, &frame)?;
            with_target(ctx, &ExtendTarget::Curves(&pieces))
        }
        GeomRef::Edge { body, edge } => {
            let target = ctx.surface_body(*body)?;
            let found = ctx.edge_on(*body, &target, edge)?;
            let curves = ctx
                .kernel
                .curves_of(&target, &TopoName::Edge(found.clone()))
                .map_err(kernel_error)?;
            if curves.is_empty() {
                return Err(crate::notice::said(
                    "the edge to extend up to is no longer there",
                    format!("the edge {edge} to extend up to gives no curve on body {body}"),
                ));
            }
            let pieces: Vec<PathCurve> = curves
                .into_iter()
                .map(|curve| PathCurve {
                    name: found.to_string(),
                    curve,
                })
                .collect();
            with_target(ctx, &ExtendTarget::Curves(&pieces))
        }
        GeomRef::Face { body, face } => {
            let target = ctx.surface_body(*body)?;
            let face = ctx.face_on(*body, &target, face)?;
            with_target(
                ctx,
                &ExtendTarget::Faces {
                    shape: &target,
                    faces: std::slice::from_ref(&face),
                },
            )
        }
        GeomRef::Body(body) => {
            let target = ctx.surface_body(*body)?;
            with_target(
                ctx,
                &ExtendTarget::Faces {
                    shape: &target,
                    faces: &[],
                },
            )
        }
        other => {
            let plane = ctx.plane(other)?;
            with_target(
                ctx,
                &ExtendTarget::Plane {
                    origin: plane.origin,
                    normal: plane.normal(),
                },
            )
        }
    }
}
