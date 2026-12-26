// SPDX-License-Identifier: MIT
//! Flatten (mitcad#6260; reference/sweeps-surfaces.md "flatten"): faces of a
//! body laid flat as one net, a new surface body whose faces lie in one
//! plane, for paper templates and models: no thickness, no allowance, no
//! K-factor.
//!
//! Each face keeps its own size: a flat face as it is, a cylindrical or
//! conical one laid flat as Export Face as DXF lays it. The faces stay
//! joined across the edges they share, the folds, except at `cut_edges`,
//! where the net is open. A face that closes round its axis opens at its own
//! seam, or along its straight line through the seam's point with no gap.
//! The source body is not changed; the net follows it.

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::geom_ref::{GeomRef, PathRef, Want};
use super::mapping::map_params;
use super::pattern::none;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo,
    FeatureOutput, References,
};
use crate::datum::{PathParameter, Vec3};
use crate::ids::BodyUid;
use crate::kernel::{FlattenSpec, Kernel};
use crate::parameters::ParamId;
use crate::topo::{EdgeName, FaceName};

/// Where the net lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlattenPlacement {
    /// In the plane of the first face: its own, or the one that touches it
    /// along the straight line its development starts at.
    #[default]
    KeepInPlace,
    /// In the XY plane, its outward side up, the lower left corner of its
    /// box at the origin.
    OnXyPlane,
}

fn in_place(placement: &FlattenPlacement) -> bool {
    *placement == FlattenPlacement::KeepInPlace
}

/// Faces laid flat (see the module's documentation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlattenDef<P = ParamId> {
    /// A surface body or a solid.
    pub body: BodyUid,
    /// The faces laid flat, the first one the one the others are laid
    /// beside; none: every face.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceName>,
    /// Edges between the faces where the net is cut open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cut_edges: Vec<EdgeName>,
    /// The point a face that closes round its axis is opened through: a
    /// vertex or another point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seam: Option<GeomRef>,
    /// The same point as a place on an edge, named or free (a cone
    /// surface's base edge), `seam_position` along it; instead of `seam`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seam_edge: Option<PathRef>,
    /// Where on the seam's edge the point is, a share of its length from 0
    /// to 1; 0.5 when left out.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub seam_position: Option<P>,
    #[serde(default, skip_serializing_if = "in_place")]
    pub placement: FlattenPlacement,
}

impl<P> FlattenDef<P> {
    pub const TYPE: &'static str = "flatten";
    pub const BASE_NAME: &'static str = "Flatten";

    map_params! {
        FlattenDef {
            body: copy,
            faces: clone,
            cut_edges: clone,
            seam: clone,
            seam_edge: clone,
            seam_position: option,
            placement: copy,
        }
    }
}

/// The refusal of a position along the seam's edge outside it.
pub const SEAM_POSITION_RANGE: &str = "the seam position must be from 0 to 1 along the edge";

/// The refusal of a seam given both ways.
const ONE_SEAM: &str = "the seam runs through one point: give a point or a place on an edge";

/// The refusal of a seam on something else than one edge.
const ONE_EDGE: &str = "the seam point lies on one edge of a body";

impl FeatureInfo for FlattenDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        references.edges(&self.cut_edges);
        if let Some(seam) = &self.seam {
            seam.add_to(&mut references);
        }
        if let Some(edge) = &self.seam_edge {
            edge.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        if !self.faces.is_empty() {
            check_faces(ctx, &self.faces, "faces")?;
        }
        if !self.cut_edges.is_empty() {
            ctx.edges(&self.cut_edges)?;
        }
        match (&self.seam, &self.seam_edge) {
            (Some(_), Some(_)) => Err(ONE_SEAM.to_owned()),
            // (An edge as a point is its centre or middle, off the face.)
            (Some(GeomRef::Edge { .. }), None) => Err(
                "the seam point is a vertex or a point; an edge is given as the seam's edge"
                    .to_owned(),
            ),
            (Some(seam), None) => seam.check(ctx, Want::Point),
            (None, Some(edge)) => {
                let PathRef::Edges {
                    edges, openings, ..
                } = edge
                else {
                    return Err(ONE_EDGE.to_owned());
                };
                if edges.len() + openings.len() != 1 {
                    return Err(ONE_EDGE.to_owned());
                }
                edge.check(ctx)
            }
            (None, None) => Ok(()),
        }
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::uses([self.body])
    }

    fn stored(&self) -> bool {
        // Not stored: its folds are found again with its body.
        false
    }
}

impl FlattenDef {
    /// The point the seam runs through.
    fn seam_point<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<Option<Vec3>, String> {
        if let Some(seam) = &self.seam {
            return ctx.point(seam).map(Some);
        }
        let Some(edge) = &self.seam_edge else {
            return Ok(None);
        };
        let position = match self.seam_position {
            Some(id) => ctx.param(id)?,
            None => 0.5,
        };
        if !(0.0..=1.0).contains(&position) {
            return Err(SEAM_POSITION_RANGE.to_owned());
        }
        let on = ctx.path_point(edge, PathParameter::Fraction(position))?;
        Ok(Some(on.point))
    }
}

impl<K: Kernel> Evaluate<K> for FlattenDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let shape = ctx.surface_body(self.body)?;
        let faces = if self.faces.is_empty() {
            Vec::new()
        } else {
            require_faces(ctx, self.body, &shape, &self.faces)?
        };
        let cut_edges = if self.cut_edges.is_empty() {
            Vec::new()
        } else {
            ctx.require_edges(self.body, &shape, &self.cut_edges)?
        };
        let seam = self.seam_point(ctx)?;
        let net = ctx
            .kernel
            .flatten_faces(
                ctx.uid,
                &shape,
                &FlattenSpec {
                    faces: &faces,
                    cut_edges: &cut_edges,
                    seam,
                    on_xy: self.placement == FlattenPlacement::OnXyPlane,
                },
            )
            .map_err(kernel_error)?;
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(ctx.new_body(), net.shape)],
            extras: Extras {
                folds: net.folds,
                ..Extras::default()
            },
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_definition_reads_and_writes_only_what_it_sets() {
        let plain = r#"{"body":"F1.b0"}"#;
        let def: FlattenDef<String> = serde_json::from_str(plain).unwrap();
        assert_eq!(def.placement, FlattenPlacement::KeepInPlace);
        assert_eq!(serde_json::to_string(&def).unwrap(), plain);
        let full = r#"{"body":"F1.b0","faces":["F1:side0"],"cut_edges":["E{F1:side0|F1:top}"],"seam_edge":{"body":"F1.b0","edges":["E{F1:side0|F1:top}"]},"seam_position":"0.25","placement":"on_xy_plane"}"#;
        let def: FlattenDef<String> = serde_json::from_str(full).unwrap();
        assert_eq!(def.seam_position.as_deref(), Some("0.25"));
        assert_eq!(def.placement, FlattenPlacement::OnXyPlane);
        let back: FlattenDef<String> =
            serde_json::from_str(&serde_json::to_string(&def).unwrap()).unwrap();
        assert_eq!(back, def);
    }
}
