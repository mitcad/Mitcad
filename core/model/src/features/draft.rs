// SPDX-License-Identifier: MIT
//! Draft: tilts faces of one body about a fixed plane. The plane is a plane
//! reference (an origin or construction plane, a fixed plane, moved by
//! `offset`) or a planar face; the faces turn about their intersection with
//! it by `angle`.
//!
//! The pull direction is the plane's normal, or for a face from the face
//! into the material; `flip` reverses it. A positive angle removes material
//! on the pull side (a negative one adds), so a side face drafted from the
//! bottom face narrows towards the top. `symmetric` drafts both sides of
//! the plane by `angle`, `angle2` sets the other side's angle; the faces are
//! split at the plane and each side narrows away from it. With
//! `tangent_chain` off, a face tangent to a drafted one is unsupported (the
//! geometry kernel drafts the whole chain).
//!
//! With `fixed_edges` (mitcad#2834), one straight edge per face in the
//! faces' order, each face turns about its own fixed edge instead: its edges
//! may lie at several heights along the pull direction, or run across it,
//! and the plane then gives only the pull direction. Such a draft has one
//! angle (not symmetric, no `angle2`, no `offset`).
//!
//! With `parting_edges` (mitcad#4618: the command's Parting Line type) the
//! faces are drafted from a parting line: one or more edges of the body,
//! curved and non-planar ones too. Each drafted face is replaced by the
//! ruled surface through its parting edges that makes `angle` with the
//! pull direction, trimmed by the faces around it; a positive angle leans
//! the surface into the material along the pull direction, so it removes
//! material on the pull side of the parting line and adds on the other.
//! `faces` may then be empty: the faces at the parting line on its pull
//! side are drafted, or with `other_side` those on its other side; given,
//! each must border the parting line. The pull direction is `pull`'s, or
//! without it the plane's, which may then also be an axis or a straight
//! edge (its direction); the plane gives nothing else and may be left out
//! with `pull`. Such a draft takes no `offset` and no `fixed_edges`. With
//! `tangent_chain` the parting line runs on along the edges that continue
//! it smoothly, the faces given or not (mitcad#4819): at those edges the
//! faces on the side the drafted faces lie on are drafted too.
//!
//! A two-sided draft from a parting line (mitcad#4819: `angle2`, or
//! `symmetric` for `angle` on both sides) drafts the faces on both sides
//! of it: those on its pull side by `angle` along the pull direction, those
//! on its other side by `angle2` against it, so that a positive `angle2`
//! narrows them away from the parting line as a two-angle draft about a
//! plane does. `faces` empty, the faces on both sides of each edge; given,
//! each face is drafted on the side of the line it lies on. `other_side`
//! then has no meaning and is refused. One feature with a second angle,
//! not two drafts (one with `other_side`): the parting line, the pull
//! direction and the faces are picked once and stay one item to edit, as
//! a two-angle draft about a plane is one, and the `.f3d` import's
//! two-sided parting-line draft, which may list faces on both sides, comes
//! in as the one item of the file without sorting its faces by side.
//!
//! `pull` (mitcad#4619) gives the pull direction apart from the plane: a
//! plane or planar face (its normal; a face's into its material, as the
//! plane's), an axis, a straight edge or a sketch line (its direction), a
//! cylinder's, cone's or torus' face or a circular edge (its axis). The
//! faces still turn about the plane, or about their fixed edges; with
//! fixed edges the plane may be left out, the pull direction then needed.
//! Without `pull`, the plane's normal, as before.
//!
//! With `move_parting_line` (mitcad#5972: the command's Move Parting Line)
//! the faces of each side do not turn about the plane but about the plane
//! parallel to it through their farthest point along that side's pull
//! direction, measured over all the side's drafted faces together: they
//! keep their size at that far end and lean out towards the plane by the
//! angle, so the part keeps its outside size and grows towards the plane.
//! One-sided, about the faces' far end along the pull direction; with
//! `symmetric` or `angle2` each side about its own far end, and where the
//! sides grow by different amounts they meet at the plane with a step face
//! lying in it, `<draft>:step`. Only about a plane: not with `fixed_edges`
//! (they are the faces' hinges) nor `parting_edges`.
//!
//! The faces keep their names; split pieces get `#k`.

use serde::{Deserialize, Serialize};

use super::face_refs::{
    Resolved, add_faces, check_faces, check_tool, kernel_error, map_offset, require_faces,
    resolve_tool,
};
use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::datum::SurfaceGeometry;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{DraftSpec, Kernel, ToolInput};
use crate::parameters::ParamId;
use crate::topo::{EdgeName, FaceName};
use crate::transform::Transform;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct DraftDef<P = ParamId> {
    pub body: BodyUid,
    /// The drafted faces; a draft from a parting line may leave them out
    /// (the kernel takes the faces beside the line), so the field may be
    /// missing in its definition.
    #[serde(default)]
    pub faces: Vec<FaceName>,
    /// The fixed plane: a plane or a planar face. Left out only with fixed
    /// edges and a pull direction (mitcad#4619).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<GeomRef>,
    /// Moves a plane (not a face) along its normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    /// Radians.
    pub angle: P,
    #[serde(default, skip_serializing_if = "is_false")]
    pub symmetric: bool,
    /// The angle on the other side of the plane (two angles), or of the
    /// parting line (mitcad#4819).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle2: Option<P>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub tangent_chain: bool,
    /// Each face's own fixed edge, in the faces' order (mitcad#2834); empty:
    /// the faces turn about the plane.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixed_edges: Vec<EdgeName>,
    /// The parting line the faces are drafted from (mitcad#4618); empty:
    /// a draft about the plane or the fixed edges.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parting_edges: Vec<EdgeName>,
    /// With a parting line and no faces given: the faces on the other side
    /// of it (one-sided only).
    #[serde(default, skip_serializing_if = "is_false")]
    pub other_side: bool,
    /// The pull direction apart from the plane (mitcad#4619): a plane, an
    /// axis, an edge, a sketch line or a face (see the module); absent:
    /// the plane's normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<GeomRef>,
    /// Each side's faces turn about the plane through their far end along
    /// the pull direction instead of the plane (mitcad#5972, see the
    /// module); about a plane only.
    #[serde(default, skip_serializing_if = "is_false")]
    pub move_parting_line: bool,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

impl<P> DraftDef<P> {
    pub const TYPE: &'static str = "draft";
    pub const BASE_NAME: &'static str = "Draft";

    map_params! {
        DraftDef {
            body: copy,
            faces: clone,
            plane: clone,
            offset: with(map_offset),
            angle: param,
            symmetric: copy,
            angle2: option,
            flip: copy,
            tangent_chain: copy,
            fixed_edges: clone,
            parting_edges: clone,
            other_side: copy,
            pull: clone,
            move_parting_line: copy,
        }
    }

    /// True for a draft from a parting line (mitcad#4618).
    pub fn from_parting_line(&self) -> bool {
        !self.parting_edges.is_empty()
    }
}

fn check_angle(angle: f64) -> Result<(), String> {
    if angle != 0.0 && angle.abs() < std::f64::consts::FRAC_PI_2 {
        Ok(())
    } else {
        Err(format!(
            "the draft angle must be between -90 and 90 degrees and not zero, got {angle} rad"
        ))
    }
}

impl FeatureInfo for DraftDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        references.edges(&self.fixed_edges);
        references.edges(&self.parting_edges);
        if let Some(plane) = &self.plane {
            plane.add_to(&mut references);
        }
        if let Some(pull) = &self.pull {
            pull.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        let check_pull = || match &self.pull {
            Some(pull) => pull
                .check(ctx, Want::Axis)
                .or_else(|_| pull.check(ctx, Want::Plane))
                .map_err(|e| format!("the pull direction: {e}")),
            None => Ok(()),
        };
        // From a parting line the faces may be left to the kernel
        // (mitcad#4618).
        if !self.from_parting_line() || !self.faces.is_empty() {
            check_faces(ctx, &self.faces, "faces to draft")?;
        }
        // Move Parting Line (mitcad#5972) moves the hinge off the plane:
        // fixed edges are the faces' own hinges, and a parting line has no
        // single far end.
        if self.move_parting_line && self.from_parting_line() {
            return Err(MOVE_NOT_FROM_PARTING_LINE.to_owned());
        }
        if self.move_parting_line && !self.fixed_edges.is_empty() {
            return Err(MOVE_NOT_ABOUT_FIXED_EDGES.to_owned());
        }
        if self.from_parting_line() {
            // The pull direction: `pull`, or else the plane, which may be a
            // plane, a planar face or an axis.
            match &self.plane {
                Some(plane) => {
                    let as_plane = check_tool(
                        ctx,
                        plane,
                        Want::Plane,
                        self.offset.is_some(),
                        None,
                        "the pull direction",
                    );
                    if let Err(plane_error) = as_plane {
                        check_tool(
                            ctx,
                            plane,
                            Want::Line,
                            self.offset.is_some(),
                            None,
                            "the pull direction",
                        )
                        .map_err(|_| plane_error)?;
                    }
                }
                None if self.pull.is_none() => {
                    return Err("a draft from a parting line needs a pull direction".to_owned());
                }
                None => {}
            }
            check_pull()?;
            if !self.fixed_edges.is_empty() {
                return Err(
                    "a draft turns its faces about fixed edges or drafts them from a parting line, \
                     not both"
                        .to_owned(),
                );
            }
            if self.offset.is_some() {
                return Err(
                    "a draft from a parting line takes no offset of its pull direction".to_owned(),
                );
            }
            // Both sides (mitcad#4819): a second angle or the same one.
            if self.symmetric && self.angle2.is_some() {
                return Err("a symmetric draft has one angle".to_owned());
            }
            if self.other_side && (self.symmetric || self.angle2.is_some()) {
                return Err(
                    "a draft from a parting line on both sides of it has no other side to choose"
                        .to_owned(),
                );
            }
            for edge in &self.parting_edges {
                for feature in edge.features() {
                    ctx.feature(feature).map_err(|e| {
                        crate::notice::about_place(
                            crate::notice::NoticePlace::edge(edge.to_string()),
                            &e.to_string(),
                        )
                    })?;
                }
            }
            return Ok(());
        }
        if self.other_side {
            return Err(
                "only a draft from a parting line drafts the faces on the other side".to_owned(),
            );
        }
        match &self.plane {
            Some(plane) => check_tool(
                ctx,
                plane,
                Want::Plane,
                self.offset.is_some(),
                None,
                "the fixed plane",
            )?,
            None if self.fixed_edges.is_empty() => {
                return Err("a draft needs the fixed plane its faces turn about".to_owned());
            }
            None if self.pull.is_none() => return Err(NO_DIRECTION.to_owned()),
            None if self.offset.is_some() => {
                return Err("a draft without a fixed plane has no plane to offset".to_owned());
            }
            None => {}
        }
        check_pull()?;
        if self.symmetric && self.angle2.is_some() {
            return Err("a symmetric draft has one angle".to_owned());
        }
        if !self.fixed_edges.is_empty() {
            if self.fixed_edges.len() != self.faces.len() {
                return Err(
                    "a draft about fixed edges needs one fixed edge for each drafted face"
                        .to_owned(),
                );
            }
            if self.symmetric || self.angle2.is_some() || self.offset.is_some() {
                return Err(
                    "a draft about fixed edges has one angle and takes no offset of its plane"
                        .to_owned(),
                );
            }
            for edge in &self.fixed_edges {
                for feature in edge.features() {
                    ctx.feature(feature).map_err(|e| {
                        crate::notice::about_place(
                            crate::notice::NoticePlace::edge(edge.to_string()),
                            &e.to_string(),
                        )
                    })?;
                }
            }
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_angle(value(self.angle))?;
        self.angle2.map_or(Ok(()), |a| check_angle(value(a)))
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl DraftDef {
    /// The angle and the other side's angle (a symmetric draft's is the
    /// angle), checked.
    fn angles<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<(f64, Option<f64>), String> {
        let angle = ctx.param(self.angle)?;
        check_angle(angle).map_err(|e| format!("{}: {e}", ctx.param_name(self.angle)))?;
        let angle2 = match self.angle2 {
            Some(id) => {
                let value = ctx.param(id)?;
                check_angle(value).map_err(|e| format!("{}: {e}", ctx.param_name(id)))?;
                Some(value)
            }
            None if self.symmetric => Some(angle),
            None => None,
        };
        Ok((angle, angle2))
    }

    /// The pull direction `pull` gives (mitcad#4619), a unit vector before
    /// `flip`; none without it. A face of the draft's own body is measured
    /// on `before` where it is given (as [`DraftDef::pull_plane`]).
    fn pull_direction<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        before: Option<&K::Shape>,
    ) -> Result<Option<[f64; 3]>, String> {
        let Some(reference) = &self.pull else {
            return Ok(None);
        };
        let along = match reference {
            GeomRef::Face { body, face } => {
                let measured = match before {
                    Some(before) if *body == self.body => {
                        ctx.kernel.face_geometry(before, face).ok()
                    }
                    _ => None,
                };
                let geometry = match measured {
                    Some(geometry) => geometry,
                    None => ctx
                        .surface(reference)
                        .map_err(|e| format!("the pull direction: {e}"))?,
                };
                match geometry {
                    // Into the material, as a face picked as the plane.
                    SurfaceGeometry::Plane { normal, .. } => normal.map(|v| -v),
                    SurfaceGeometry::Cylinder { axis, .. }
                    | SurfaceGeometry::Cone { axis, .. }
                    | SurfaceGeometry::Torus { axis, .. } => axis,
                    _ => {
                        return Err("the pull direction: the face is neither planar nor round \
                                    about an axis"
                            .to_owned());
                    }
                }
            }
            _ => match ctx.axis(reference) {
                Ok(axis) => axis.direction,
                Err(not_axis) => match ctx.plane(reference) {
                    Ok(plane) => plane.normal(),
                    Err(_) => return Err(format!("the pull direction: {not_axis}")),
                },
            },
        };
        mitcad_vec3::unit(along)
            .map(|d| Some(d.map(|v| v + 0.0)))
            .ok_or_else(|| "the pull direction has no length".to_owned())
    }

    /// The fixed plane as a plane through `origin` whose `normal` is the
    /// pull direction before `flip` (a face's from the face into the
    /// material), for the draft's copies in a pattern or mirror
    /// (mitcad#3069), and the pull direction `pull` gives (mitcad#4619).
    /// Without a plane (fixed edges and a pull direction), the plane
    /// through the origin square to the pull direction. A face of the
    /// draft's own body is measured on the body as it was before the draft
    /// (`before`), where there is one.
    pub(super) fn pull_plane<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        before: Option<&K::Shape>,
    ) -> Result<DraftFrame, String> {
        let pull = self.pull_direction(ctx, before)?;
        let plane = match (&self.plane, pull) {
            (Some(plane), _) => self.plane_of(ctx, plane, before)?,
            (None, Some(pull)) => ([0.0; 3], pull),
            (None, None) => return Err(NO_DIRECTION.to_owned()),
        };
        Ok(DraftFrame { plane, pull })
    }

    /// [`DraftDef::pull_plane`]'s plane.
    fn plane_of<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        plane: &GeomRef,
        before: Option<&K::Shape>,
    ) -> Result<([f64; 3], [f64; 3]), String> {
        let not_planar = || "the fixed plane of the draft is not a planar face".to_owned();
        match self.pull_tool(ctx, plane)? {
            Resolved::Plane { origin, normal } => Ok((origin, normal)),
            Resolved::Face { shape, face } => {
                let on = match (plane, before) {
                    (GeomRef::Face { body, .. }, Some(before)) if *body == self.body => before,
                    _ => &shape,
                };
                let geometry = ctx
                    .kernel
                    .face_geometry(on, &face)
                    .or_else(|_| ctx.kernel.face_geometry(&shape, &face))
                    .map_err(kernel_error)?;
                match geometry {
                    // The outward normal turned into the material.
                    SurfaceGeometry::Plane { origin, normal } => {
                        let normal = mitcad_vec3::unit(normal).ok_or_else(not_planar)?;
                        Ok((origin, normal.map(|v| -v + 0.0)))
                    }
                    _ => Err(not_planar()),
                }
            }
            _ => Err("the fixed plane of the draft must be a plane or a planar face".to_owned()),
        }
    }

    /// The fixed plane `plane` resolved; for a draft from a parting line
    /// (mitcad#4618) the pull direction, which may also be an axis, a
    /// straight edge or a sketch line: a plane through it whose normal is
    /// its direction.
    fn pull_tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        plane: &GeomRef,
    ) -> Result<Resolved<K::Shape>, String> {
        if !self.from_parting_line() || matches!(plane, GeomRef::Face { .. }) {
            return resolve_tool(ctx, plane, self.offset, None, &[], false);
        }
        let along = |axis: crate::datum::DatumAxis| Resolved::Plane {
            origin: axis.origin.map(|v| v + 0.0),
            normal: axis.direction.map(|v| v + 0.0),
        };
        // Lines first where the reference is one (a sketch line's sketch
        // has a plane of its own).
        let line_first = matches!(
            plane,
            GeomRef::Edge { .. } | GeomRef::SketchCurves { .. } | GeomRef::FixedAxis { .. }
        );
        if line_first {
            return ctx.axis(plane).map(along);
        }
        match ctx.plane(plane) {
            Ok(resolved) => Ok(Resolved::Plane {
                origin: resolved.origin.map(|v| v + 0.0),
                normal: resolved.normal().map(|v| v + 0.0),
            }),
            Err(error) => ctx.axis(plane).map(along).map_err(|_| error),
        }
    }

    /// This draft's copy (its faces and fixed edges those of the copy) on
    /// `shape`, about its fixed plane and along its pull direction `frame`
    /// ([`DraftDef::pull_plane`]) moved by `transform`; `feature` names
    /// what it makes (the pattern or mirror). A mirror's image pulls along
    /// the image of the direction, so its faces narrow the same way as the
    /// original's.
    pub(super) fn draft_copy<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        shape: &K::Shape,
        frame: DraftFrame,
        transform: &Transform,
    ) -> Result<K::Shape, String> {
        let (angle, angle2) = self.angles(ctx)?;
        let plane = frame.plane;
        let normal = mitcad_vec3::unit(transform.apply_vector(plane.1))
            .ok_or("the fixed plane of the draft has no normal at the copy")?;
        let pull = match frame.pull {
            Some(pull) => Some(
                mitcad_vec3::unit(transform.apply_vector(pull))
                    .ok_or("the pull direction of the draft has no length at the copy")?
                    .map(|v| v + 0.0),
            ),
            None => None,
        };
        let spec = DraftSpec {
            faces: &self.faces,
            plane: ToolInput::Plane {
                origin: transform.apply_point(plane.0).map(|v| v + 0.0),
                normal: normal.map(|v| v + 0.0),
            },
            angle,
            angle2,
            flip: self.flip,
            tangent_chain: self.tangent_chain,
            fixed_edges: &self.fixed_edges,
            parting_edges: &self.parting_edges,
            other_side: self.other_side,
            pull,
            move_parting_line: self.move_parting_line,
        };
        ctx.kernel
            .draft(feature, shape, &spec)
            .map_err(kernel_error)
    }
}

/// What a draft without a fixed plane lacks.
const NO_DIRECTION: &str = "a draft about fixed edges needs a fixed plane or a pull direction";

/// Move Parting Line with a parting line or fixed edges (mitcad#5972).
const MOVE_NOT_FROM_PARTING_LINE: &str =
    "a draft from a parting line cannot move the parting line; draft about a plane to move it";
const MOVE_NOT_ABOUT_FIXED_EDGES: &str =
    "a draft about fixed edges turns its faces about those edges and cannot move the parting line";

/// A draft's fixed plane, `(origin, normal)` with the normal its pull
/// direction before `flip`, and the pull direction of its own, for its
/// copies ([`DraftDef::pull_plane`]).
#[derive(Debug, Clone, Copy)]
pub(super) struct DraftFrame {
    pub plane: ([f64; 3], [f64; 3]),
    pub pull: Option<[f64; 3]>,
}

impl<K: Kernel> Evaluate<K> for DraftDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let (angle, angle2) = self.angles(ctx)?;
        let shape = ctx.surface_body(self.body)?;
        let faces = require_faces(ctx, self.body, &shape, &self.faces)?;
        let fixed_edges = ctx.require_edges(self.body, &shape, &self.fixed_edges)?;
        let parting_edges = ctx.require_edges(self.body, &shape, &self.parting_edges)?;
        let pull = self.pull_direction(ctx, None)?;
        // A parting line's plane may also be an axis (mitcad#4618).
        let plane = match &self.plane {
            Some(plane) => Some(self.pull_tool(ctx, plane)?),
            None => None,
        };
        // Without a plane (fixed edges or a parting line, and a pull
        // direction), the plane square to the pull direction, which then
        // gives only that.
        let plane = match (&plane, pull) {
            (Some(plane), _) => plane.input(),
            (None, Some(normal)) => ToolInput::Plane {
                origin: [0.0; 3],
                normal,
            },
            (None, None) if self.from_parting_line() => {
                return Err("a draft from a parting line needs a pull direction".to_owned());
            }
            (None, None) => return Err(NO_DIRECTION.to_owned()),
        };
        let spec = DraftSpec {
            faces: &faces,
            plane,
            angle,
            angle2,
            flip: self.flip,
            tangent_chain: self.tangent_chain,
            fixed_edges: &fixed_edges,
            parting_edges: &parting_edges,
            other_side: self.other_side,
            pull,
            move_parting_line: self.move_parting_line,
        };
        let drafted = ctx
            .kernel
            .draft(ctx.uid, &shape, &spec)
            .map_err(kernel_error)?;
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, drafted)],
            ..FeatureOutput::default()
        })
    }
}
