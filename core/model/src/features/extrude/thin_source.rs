// SPDX-License-Identifier: MIT
//! Thin Extrude of body geometry (mitcad#3535), without a sketch:
//!
//! - walls around a planar body face's boundary loops (`profile_face`
//!   with `thin`): the face's outer loop and its holes become one profile
//!   region in the face's plane, so the walls lie as a sketch region's do
//!   (side 1 away from the face's area: outside the outer loop, into the
//!   holes), swept along the face's outward normal;
//! - walls along a body's edges lying in one plane (`thin.edges`): the
//!   edges joined end to end into chains, open or closed, as sketch
//!   curves' walls are (`thin.curves`), in the plane of the planar face of
//!   the body the edges lie in (along its outward normal), else in the
//!   plane the edges span.
//!
//! The face and the edges are found by their topological names on every
//! recompute (an upstream edit that renamed them finds them again, with a
//! warning); one that is gone fails the feature, nothing else is taken
//! instead. The wall curves are named `c1`, `c2`, … in the order of the
//! face's boundary or of the listed edges, so the walls' faces are
//! `outer(c1)`, `inner(c1)`, `side(c1[…])` and the caps as a sketch's.

use serde::{Deserialize, Serialize};

use super::super::curve_loop;
use super::super::path;
use super::super::reference::FaceRef;
use super::super::{CheckContext, EvalContext, References};
use super::taper_edges;
use super::{ExtrudeDef, Start};
use crate::datum::{DatumPlane, SurfaceGeometry};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Curve3, Kernel};
use crate::notice::{NoticePlace, placed, said};
use crate::profile::SketchFrame;
use crate::sweeps::PathCurve;
use crate::topo::{EdgeName, FaceBoundaryRef, FaceName, TopoName};
use crate::transform::Transform;
use mitcad_model_base::curves::join_tolerance_of;
use mitcad_vec3::{cross, dot, sub};

/// Edges of one body that thin walls follow instead of sketch curves
/// (mitcad#3535): `{"body": "F2.b0", "edges": ["E{…|…}", …]}`, in any
/// order, joined end to end into open or closed chains lying in one plane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WallEdges {
    pub body: BodyUid,
    pub edges: Vec<EdgeName>,
}

impl WallEdges {
    /// The body and the edges, as references (also of a profile of body
    /// edges, mitcad#5020).
    pub(crate) fn add_references(&self, references: &mut References) {
        references.body(self.body);
        references.edges(&self.edges);
    }
}

/// A face Thin Extrude cannot follow: one that is not planar.
const NOT_PLANAR: &str = "Thin Extrude follows a planar face; the selected face is not planar";

/// Checks thin walls along a body's edges: nothing else the walls could
/// follow beside them, the edges of a body before the feature, each once.
pub(super) fn check_wall_edges(
    def: &ExtrudeDef,
    ctx: &CheckContext<'_>,
    edges: &WallEdges,
) -> Result<(), String> {
    if def.wall_curves().is_some() {
        return Err("thin walls follow sketch curves or body edges, not both".to_owned());
    }
    if !def.profiles.is_empty() || def.profile_face.is_some() || !def.profile_curves.is_empty() {
        return Err(
            "thin walls along body edges take no profiles, face or profile curves beside them"
                .to_owned(),
        );
    }
    if def.surface || def.curves.is_some() || def.wrap.is_some() {
        return Err(
            "thin walls along body edges have no surface, sketch curves or wrap".to_owned(),
        );
    }
    if def.cut_scope.is_some() {
        return Err(
            "thin walls along body edges work on the bodies of their own component, without \
             cut_scope"
                .to_owned(),
        );
    }
    if matches!(def.start, Start::Object { .. }) {
        return Err(
            "thin walls along body edges start in the edges' plane or offset from it".to_owned(),
        );
    }
    ctx.body(edges.body)?;
    ctx.edges(&edges.edges)
}

impl<P> ExtrudeDef<P> {
    /// The edges thin walls follow instead of sketch curves (mitcad#3535).
    pub fn wall_edges(&self) -> Option<&WallEdges> {
        self.thin.as_ref().and_then(|t| t.edges.as_ref())
    }
}

impl ExtrudeDef {
    /// The body `body` as a body geometry's thin extrusion reads it: as it
    /// is now, or for a pattern's copy (`placement`) as the original found
    /// it, before feature `feature`.
    pub(super) fn source_body<K: Kernel>(
        ctx: &mut EvalContext<'_, K>,
        body: BodyUid,
        feature: FeatureUid,
        placement: Option<&Transform>,
    ) -> Result<K::Shape, String> {
        match placement.and_then(|_| ctx.body_before(feature, body)) {
            Some(before) => Ok(before),
            None => ctx.surface_body(body),
        }
    }

    /// The tool of a thin extrusion of a planar body face (mitcad#3535):
    /// walls around the face's boundary loops as found on its body now,
    /// with the extrusion's wall parameters, extents, start offset,
    /// direction and flip, in a frame on the face's plane whose normal
    /// points out of the material. A pattern's copy (`placement`) finds the
    /// face as the original found it and moves that frame as a sketch
    /// profile's is moved (its direction and a mirror's reflection with
    /// it). A face that is gone or not planar fails the feature.
    pub(super) fn face_wall_tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        face: &FaceRef,
        participants: &[(BodyUid, K::Shape)],
        feature: FeatureUid,
        placement: Option<&Transform>,
    ) -> Result<K::Shape, String> {
        let body = Self::source_body(ctx, face.body, feature, placement)?;
        let found = self.found_profile_face(ctx, &body, face)?;
        let frame = planar_face_frame(ctx, &body, &found)?;
        let (edges, boundary): (Vec<Option<EdgeName>>, Vec<Curve3>) = ctx
            .kernel
            .face_boundary(&body, &found)
            .map_err(super::super::face_refs::kernel_error)?
            .into_iter()
            .map(|(edge, curve)| {
                let edge = match edge {
                    FaceBoundaryRef::Named(edge) => Some(edge),
                    FaceBoundaryRef::Profile { .. } => None,
                };
                (edge, curve)
            })
            .unzip();
        if boundary.is_empty() {
            return Err(placed(
                "the selected face has no boundary edges to follow",
                NoticePlace::face(face.face.to_string()),
                format!("face {} has no boundary edges to follow", face.face),
            ));
        }
        let regions = curve_loop::boundary_regions(&frame, boundary)?;
        // Taper Edges' picks as the boundary curves they stand for
        // (mitcad#4001).
        let picks = taper_edges::body_picks(
            self,
            ctx,
            face.body,
            &body,
            &taper_edges::WallSource::Boundary {
                edges: &edges,
                face: &found,
            },
        )?;
        self.tool_with(
            ctx,
            &frame,
            &regions,
            participants,
            placement.unwrap_or(&Transform::IDENTITY),
            feature,
            None,
            None,
            picks.as_ref(),
        )
    }

    /// The tool of thin walls along a body's edges (mitcad#3535): the
    /// edges as found on the body now, joined into chains as sketch
    /// curves' walls are, in the edges' plane ([`edge_frame`]). A
    /// pattern's copy (`placement`) finds the edges as the original found
    /// them; [`ExtrudeDef::tool_with`] moves them with the edges' plane as
    /// it moves a sketch's curves with the sketch, and a `direction` of the
    /// extrusion's own with them.
    pub(super) fn edge_wall_tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        edges: &WallEdges,
        participants: &[(BodyUid, K::Shape)],
        feature: FeatureUid,
        placement: Option<&Transform>,
    ) -> Result<K::Shape, String> {
        let body = Self::source_body(ctx, edges.body, feature, placement)?;
        let (found, pieces) = edge_pieces(ctx, edges, &body)?;
        let frame = edge_frame(ctx, &body, &pieces)?;
        // Taper Edges' picks as the walls' curves (mitcad#4001): the k-th
        // edge followed is the curve `c<k>`.
        let picks = taper_edges::body_picks(
            self,
            ctx,
            edges.body,
            &body,
            &taper_edges::WallSource::Edges(&found),
        )?;
        self.tool_with(
            ctx,
            &frame,
            &[],
            participants,
            placement.unwrap_or(&Transform::IDENTITY),
            feature,
            None,
            Some(pieces.as_slice()),
            picks.as_ref(),
        )
    }
}

/// The listed edges of a body as found on `body` now (a renamed one found
/// again, with a warning; one that is gone fails), and each one's curve in
/// model space, named `c1`, `c2`, … in the order listed (mitcad#3535; a
/// profile of body edges's too, mitcad#5020). An edge that names several
/// edges, or a point, is refused in words.
pub(crate) fn edge_pieces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    edges: &WallEdges,
    body: &K::Shape,
) -> Result<(Vec<EdgeName>, Vec<PathCurve>), String> {
    let found = ctx.edges_on(edges.body, body, &edges.edges)?;
    let mut pieces = Vec::with_capacity(found.len());
    for (i, (edge, stored)) in found.iter().zip(&edges.edges).enumerate() {
        let curves = ctx
            .kernel
            .curves_of(body, &TopoName::Edge(edge.clone()))
            .map_err(super::super::face_refs::kernel_error)?;
        let mut curves = curves.into_iter();
        let curve = match (curves.next(), curves.next()) {
            (Some(curve), None) => curve,
            (None, _) => return Err(ctx.missing_edge_on(edges.body, body, stored)),
            (Some(_), Some(_)) => {
                return Err(placed(
                    "a selected edge stands for several edges; select one edge at a time",
                    NoticePlace::edge(stored.to_string()),
                    format!("edge {stored} names several edges; name one with #k"),
                ));
            }
        };
        if matches!(curve, Curve3::Point(_)) {
            return Err(placed(
                "a selected edge has no length to follow",
                NoticePlace::edge(stored.to_string()),
                format!("edge {stored} is a point"),
            ));
        }
        pieces.push(PathCurve {
            name: curve_loop::boundary_curve(i).curve_name(),
            curve,
        });
    }
    Ok((found, pieces))
}

/// A frame on a planar face's plane, its origin at the face's middle and
/// its normal out of the material ([`Kernel::face_plane`]); a face that is
/// not planar is refused in words.
fn planar_face_frame<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: &K::Shape,
    face: &FaceName,
) -> Result<SketchFrame, String> {
    let not_planar = || {
        placed(
            NOT_PLANAR,
            NoticePlace::face(face.to_string()),
            format!("face {face} is not planar: Thin Extrude follows a planar face"),
        )
    };
    // A kernel that cannot tell the surface leaves it to the plane.
    if let Ok(surface) = ctx.kernel.face_geometry(body, face)
        && !matches!(surface, SurfaceGeometry::Plane { .. })
    {
        return Err(not_planar());
    }
    let plane = ctx
        .kernel
        .face_plane(body, face)
        .map_err(|_| not_planar())?;
    Ok(DatumPlane::from_normal(plane.origin, plane.normal, None).frame())
}

/// The plane thin walls along edges lie in (mitcad#3535): that of the
/// first planar face of the body (in the body's face order) whose plane
/// holds every edge, its normal out of the material, so the walls rise
/// from the face the edges bound as the face's own extrusion does; else
/// the plane the edges span, its normal turned away from the middle of the
/// body's box. Edges that do not lie in one plane, or lie on one straight
/// line no planar face holds, are refused in words.
pub(super) fn edge_frame<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: &K::Shape,
    pieces: &[PathCurve],
) -> Result<SketchFrame, String> {
    edges_plane(ctx, body, pieces).map_err(|miss| match miss {
        PlaneMiss::NoEdges => "no edges selected".to_owned(),
        PlaneMiss::Line => said(
            "the selected edges lie on one straight line and bound no planar face: select edges \
             that turn, or the face itself",
            "the edges lie on one line and in no planar face of the body: no plane for the walls",
        ),
        PlaneMiss::NotInOnePlane => said(
            "the selected edges do not lie in one plane: Thin Extrude walls lie in one plane",
            "the edges do not lie in one plane",
        ),
    })
}

/// Why edges have no plane ([`edges_plane`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaneMiss {
    /// No edges at all.
    NoEdges,
    /// They lie on one straight line that no planar face of the body holds.
    Line,
    /// They do not lie in one plane.
    NotInOnePlane,
}

/// The plane edges' curves lie in, as [`edge_frame`] finds it (shared with
/// a profile of body edges, mitcad#5020): that of the first planar face of
/// the body whose plane holds every edge, its normal out of the material;
/// else the plane the edges span, its normal away from the middle of the
/// body's box. Why there is none otherwise.
pub(crate) fn edges_plane<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: &K::Shape,
    pieces: &[PathCurve],
) -> Result<SketchFrame, PlaneMiss> {
    let points: Vec<[f64; 3]> = pieces
        .iter()
        .flat_map(|p| path::samples(&p.curve))
        .collect();
    // As far off as a profile of curves may lie (`curve_loop`'s plane
    // tolerance), by the points' size wherever they lie.
    let tolerance = 10.0 * join_tolerance_of(points.iter().copied());
    let holds = |origin: [f64; 3], normal: [f64; 3]| {
        points
            .iter()
            .all(|p| dot(sub(*p, origin), normal).abs() <= tolerance)
    };
    let faces = ctx.kernel.faces(body).unwrap_or_default();
    for info in faces.iter().filter(|f| f.surface == "plane") {
        let Some(name) = info.names.iter().find_map(|n| n.parse::<FaceName>().ok()) else {
            continue;
        };
        let Ok(plane) = ctx.kernel.face_plane(body, &name) else {
            continue;
        };
        if holds(plane.origin, plane.normal) {
            return Ok(DatumPlane::from_normal(plane.origin, plane.normal, None).frame());
        }
    }
    let first = *points.first().ok_or(PlaneMiss::NoEdges)?;
    let normal = spanned_normal(pieces, &points).ok_or(PlaneMiss::Line)?;
    if !holds(first, normal) {
        return Err(PlaneMiss::NotInOnePlane);
    }
    // Away from the body's middle, as a face's outward normal.
    let normal = match ctx.kernel.bounding_box(body) {
        Ok(Some(bounds)) => {
            let middle: [f64; 3] = std::array::from_fn(|i| (bounds.min[i] + bounds.max[i]) / 2.0);
            if dot(sub(middle, first), normal) > 0.0 {
                normal.map(|v| -v)
            } else {
                normal
            }
        }
        _ => normal,
    };
    Ok(DatumPlane::from_normal(first, normal, None).frame())
}

/// The unit normal of the plane the curves span: a conic's own normal,
/// else that of the widest triangle of their points; None when they lie on
/// one line.
fn spanned_normal(pieces: &[PathCurve], points: &[[f64; 3]]) -> Option<[f64; 3]> {
    let unit = |v: [f64; 3]| {
        let length = dot(v, v).sqrt();
        (length > 0.0).then(|| v.map(|c| c / length))
    };
    if let Some(normal) = pieces.iter().find_map(|p| match &p.curve {
        Curve3::Conic { normal, .. } => unit(*normal),
        _ => None,
    }) {
        return Some(normal);
    }
    let first = *points.first()?;
    // The point farthest from the first, then the one farthest from the
    // line through both.
    let far = points.iter().copied().max_by(|a, b| {
        let (da, db) = (sub(*a, first), sub(*b, first));
        dot(da, da).total_cmp(&dot(db, db))
    })?;
    let along = sub(far, first);
    let reach = dot(along, along).sqrt();
    if reach == 0.0 {
        return None;
    }
    let widest = points
        .iter()
        .map(|p| cross(along, sub(*p, first)))
        .max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b)))?;
    // Collinear within the points' own tolerance.
    let off = dot(widest, widest).sqrt() / reach;
    if off <= join_tolerance_of(points.iter().copied()) {
        return None;
    }
    unit(widest)
}
