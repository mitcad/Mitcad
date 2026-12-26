// SPDX-License-Identifier: MIT
//! Body edges as the profile of Extrude and Revolve (mitcad#5020, GitHub
//! mitcad/Mitcad#1665), without a sketch: `profile_edges`, `{"body":
//! "F2.b0", "edges": ["E{…|…}", …]}` (the form of Thin Extrude's
//! `thin.edges`, [`WallEdges`]), instead of profiles, a face, profile
//! curves or sketch curves.
//!
//! The edges are found by their topological names on every recompute (a
//! renamed one found again with a warning, one that is gone failing the
//! feature) and joined end to end, as Thin Extrude's edges are
//! (`thin_source::edge_pieces`), in the plane Thin Extrude finds for them
//! (`thin_source::edges_plane`: the first planar face of the body holding
//! them, else the plane they span). Closed chains lying in one plane bound
//! regions as a sketch's closed curves do (a loop inside another its hole,
//! `curve_loop::edge_regions`): a solid extrudes them along the plane's
//! normal or revolves them, a surface sweeps their loops. Open chains, or
//! chains in no one plane, make a surface only; one in no plane is
//! extruded along a `direction` of the extrusion's own. The curves are
//! named `c1`, `c2`, … in the order of the listed edges, so the result's
//! faces are named as a sketch profile's (`side(c1[c4,c2])`, the caps by
//! the region's key).

use super::super::curve_loop;
use super::super::path;
use super::super::{CheckContext, EvalContext};
use super::thin_source::{edge_pieces, edges_plane};
use super::{ExtrudeDef, Sheet, Start, WallEdges, unit_direction};
use crate::datum::DatumPlane;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::profile::{ProfileRegion, SketchFrame};
use crate::sweeps::PathCurve;
use crate::transform::Transform;

/// Edges of one body as a profile (mitcad#5020): the form of Thin
/// Extrude's edges, `{"body": "F2.b0", "edges": ["E{…|…}", …]}`.
pub type ProfileEdges = WallEdges;

/// Open chains or chains in no one plane bound no area: an Extrude's
/// refusal of them without `surface`.
pub(crate) const EXTRUDE_SURFACE_ONLY: &str =
    "open or non-planar edges make a surface only: use Surface Extrude";

/// A Revolve's refusal of open or non-planar edges without `surface`.
pub(crate) const REVOLVE_SURFACE_ONLY: &str =
    "open or non-planar edges make a surface only: use Surface Revolve";

/// A surface extrusion of edges in no one plane without a direction.
const NEEDS_DIRECTION: &str = "the selected edges do not lie in one plane: a surface of them is \
                               extruded along a direction; choose one";

/// A profile of body edges read on its body: the edges' curves in model
/// space, named `c1`, `c2`, … in the order listed, and the plane they lie
/// in, if any.
pub(crate) struct EdgeProfile {
    pub pieces: Vec<PathCurve>,
    /// The edges' plane, its normal out of the material where a planar face
    /// of the body holds them; None when they lie in no one plane (or on
    /// one straight line no planar face holds).
    pub plane: Option<SketchFrame>,
}

impl EdgeProfile {
    /// The edges as found on `body` now, and their plane.
    pub(crate) fn read<K: Kernel>(
        ctx: &mut EvalContext<'_, K>,
        edges: &ProfileEdges,
        body: &K::Shape,
    ) -> Result<Self, String> {
        if edges.edges.is_empty() {
            return Err("select the edges of the profile".to_owned());
        }
        let (_, pieces) = edge_pieces(ctx, edges, body)?;
        let plane = edges_plane(ctx, body, &pieces).ok();
        Ok(Self { pieces, plane })
    }

    /// The areas the closed loops bound in the edges' plane, and that
    /// plane's frame; open or non-planar edges refused with `surface_only`.
    pub(crate) fn regions(
        &self,
        surface_only: &str,
    ) -> Result<(SketchFrame, Vec<ProfileRegion>), String> {
        let Some(frame) = self.plane else {
            return Err(surface_only.to_owned());
        };
        match curve_loop::edge_regions(&frame, &self.pieces)? {
            Some(regions) => Ok((frame, regions)),
            None => Err(surface_only.to_owned()),
        }
    }

    /// The frame a surface of the edges is made in: their plane, or for
    /// edges in no one plane a plane square to `along` through the first
    /// edge's start; None for those without `along`.
    pub(crate) fn sheet_frame(&self, along: Option<[f64; 3]>) -> Option<SketchFrame> {
        if let Some(frame) = self.plane {
            return Some(frame);
        }
        let along = along?;
        let first = self
            .pieces
            .first()
            .and_then(|p| path::samples(&p.curve).first().copied())?;
        Some(DatumPlane::from_normal(first, along, None).frame())
    }
}

/// Checks an extrusion of a profile of body edges: nothing else a profile
/// could be beside them, a solid or a surface (not thin walls), in the
/// edges' plane or offset from it, the edges of a body before the feature.
pub(super) fn check(
    def: &ExtrudeDef,
    ctx: &CheckContext<'_>,
    edges: &ProfileEdges,
) -> Result<(), String> {
    if !def.profiles.is_empty()
        || def.profile_face.is_some()
        || !def.profile_curves.is_empty()
        || def.curves.is_some()
        || def.wrap.is_some()
    {
        return Err(
            "a profile of body edges goes alone: no profiles, face, curves or wrap beside it"
                .to_owned(),
        );
    }
    if def.thin.is_some() {
        return Err(
            "a profile of body edges makes a solid or a surface; thin walls follow edges as \
             thin.edges"
                .to_owned(),
        );
    }
    if def.cut_scope.is_some() {
        return Err(
            "a profile of body edges works on the bodies of its own component, without cut_scope"
                .to_owned(),
        );
    }
    if matches!(def.start, Start::Object { .. }) {
        return Err(
            "a profile of body edges starts in the edges' plane or offset from it".to_owned(),
        );
    }
    if def.taper_edges.is_some() {
        return Err(
            "Taper Edges lean the walls of sketch profiles, a face or thin walls, not of a profile \
             of body edges"
                .to_owned(),
        );
    }
    if def.surface && !def.operation.makes_bodies() {
        return Err("a surface extrusion is a new body or a new component".to_owned());
    }
    if edges.edges.is_empty() {
        return Err("select the edges of the profile".to_owned());
    }
    ctx.body(edges.body)?;
    ctx.edges(&edges.edges)
}

impl ExtrudeDef {
    /// The solid tool of a profile of body edges (mitcad#5020): the areas
    /// their closed loops bound in their plane, swept as a sketch's regions
    /// are, with every extent, start offset, direction and flip a sketch
    /// profile takes. A pattern's copy (`placement`) finds the edges as the
    /// original found them and moves their plane as a sketch's. Open or
    /// non-planar edges are refused in words (a surface's only).
    pub(super) fn edge_profile_tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        edges: &ProfileEdges,
        participants: &[(BodyUid, K::Shape)],
        feature: FeatureUid,
        placement: Option<&Transform>,
    ) -> Result<K::Shape, String> {
        let body = Self::source_body(ctx, edges.body, feature, placement)?;
        let profile = EdgeProfile::read(ctx, edges, &body)?;
        let (frame, regions) = profile.regions(EXTRUDE_SURFACE_ONLY)?;
        self.tool_with(
            ctx,
            &frame,
            &regions,
            participants,
            placement.unwrap_or(&Transform::IDENTITY),
            feature,
            None,
            None,
            None,
        )
    }

    /// The surface of a profile of body edges (mitcad#5020): their loops
    /// and open chains swept where they lie, along their plane's normal or
    /// the extrusion's own `direction`; edges in no one plane only along a
    /// direction, refused in words without one.
    pub(super) fn edge_profile_sheet<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        edges: &ProfileEdges,
    ) -> Result<K::Shape, String> {
        let body = ctx.surface_body(edges.body)?;
        let profile = EdgeProfile::read(ctx, edges, &body)?;
        let along = self.direction.map(unit_direction).transpose()?;
        let frame = profile
            .sheet_frame(along)
            .ok_or_else(|| NEEDS_DIRECTION.to_owned())?;
        let uid = ctx.uid;
        let chains = [profile.pieces];
        self.tool_with(
            ctx,
            &frame,
            &[],
            &[],
            &Transform::IDENTITY,
            uid,
            Some(Sheet::Chains {
                chains: &chains,
                drawn: &chains[0],
            }),
            None,
            None,
        )
    }
}
