// SPDX-License-Identifier: MIT
//! Envelope (mitcad#1271): a new body, a light outer skin of bodies. The
//! source is every body of the feature's component or of a component an
//! occurrence places (a linked machine's too), with the bodies of the
//! occurrences placed in it, or bodies chosen there. Gaps, holes and
//! features smaller than the detail size are closed over; openings larger
//! than it (a tunnel where product flows through a machine, the space
//! under a table) stay open, and enclosed cavities fill.
//!
//! The bodies are tessellated by the kernel ([`Kernel::triangle_mesh`])
//! and wrapped on a grid of cells half the detail size in plain Rust
//! (`wrap.rs`); the wrapped surface's triangles merge into planar faces
//! (Convert Mesh's [`faceted_solid`]) and the kernel builds them as a
//! solid ([`Kernel::boundary_body`]), its faces named
//! `<feature>:import(<n>)`. The result is a faceted solid of few faces
//! whatever the source: its faces are parallel to the axes of the
//! feature's component, within one cell of the source's outside. It is
//! built again from the bodies on every recompute, so it follows their
//! edits; the bodies themselves are only read.
//!
//! With the shape `box` (mitcad#5019) the envelope is instead the smallest
//! box holding the source: the tight box of the bodies' trimmed faces
//! ([`Kernel::bounding_box`], each body moved into the box's frame first
//! where that turns it), square to the feature's component's axes or to
//! the frame of `orientation` (a plane, a planar face or a construction
//! coordinate system), grown by `offset` on every side or by per-side
//! offsets, its sizes rounded up to a multiple of `round` evenly on both
//! sides. It is a box primitive named after the feature: `<feature>:bottom`
//! at the frame's lowest z, `top` at its highest, `side0` at the lowest y,
//! `side1` at the highest x, `side2` at the highest y and `side3` at the
//! lowest x. A box also holds picked `geometry` (mitcad#7911, `picked.rs`):
//! faces, edges and vertices, sketch curves and points and construction
//! points of the source's component, alone or with its listed bodies.

#[cfg(test)]
mod box_tests;
mod picked;
#[cfg(test)]
mod tests;
use mitcad_model_leaves::features::envelope::wrap;
#[cfg(test)]
mod wrap_tests;

use serde::{Deserialize, Serialize};

use super::geom_ref::{GeomRef, Want};
use super::joint::OccurrencePath;
use super::mapping::map_params;
use super::mesh_convert::{DEFAULT_ANGLE, faceted_solid};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    RecomputeRole, References,
};
use crate::exchange::{MeshTolerance, TriangleMesh};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::{BoundingBox, Kernel};
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::transform::{PrimitiveShape, PrimitiveSpec, Transform};

pub use wrap::{MAX_CELLS, MAX_TRIANGLES, Wrapped, check_detail, wrap};

/// The detail size when the definition gives none: this share of the
/// source's diagonal, ...
pub const DEFAULT_DETAIL_SHARE: f64 = 0.01;

/// ... and at least this (mm).
pub const MIN_DEFAULT_DETAIL: f64 = 5.0;

/// Nesting of occurrences the source follows at most.
const MAX_DEPTH: usize = 64;

/// A box's source thinner than this (mm) across an axis has no size there:
/// above what a flat face's box measures (1e-7 on each side), below any
/// body.
const FLAT: f64 = 1e-6;

/// A new body wrapping the bodies of the feature's component, or of the
/// component at the end of `occurrence` (a path from the feature's
/// component), with the bodies of the occurrences placed in it; or only
/// `bodies` of that component. `detail` (mm): the size of the gaps and
/// holes closed over (default: 1 % of the source's diagonal, at least
/// 5 mm). With `shape` `box` (mitcad#5019): the smallest box holding
/// the source instead, square to the component's axes or to
/// `orientation`'s frame, grown by the offsets (mm; a per-side offset
/// overrides `offset` on its side) and its sizes rounded up to a multiple
/// of `round` (mm; 0 or none: not rounded). A box's source may also be
/// `geometry` of that component (mitcad#7911), alone or with `bodies`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct EnvelopeDef<P = ParamId> {
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<BodyUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<P>,
    /// A wrapped skin (the default, as saved designs have it) or a box.
    #[serde(default, skip_serializing_if = "EnvelopeShape::is_wrap")]
    pub shape: EnvelopeShape,
    /// The frame a box is square to: a plane, a planar face or a
    /// construction coordinate system; none: the component's axes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<GeomRef>,
    /// How far a box stands off the source on every side (negative:
    /// inside it).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    /// A box's offsets on single sides, in its frame, each overriding
    /// `offset` on its side.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset_x_min: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset_x_max: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset_y_min: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset_y_max: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset_z_min: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset_z_max: Option<P>,
    /// A box's sizes rounded up to a multiple of this, grown evenly on
    /// both sides; 0 or none: as they are.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub round: Option<P>,
    /// Faces, edges and vertices of bodies, sketch curves and points and
    /// construction points of the source's component a box holds
    /// (mitcad#7911): with `bodies` both, without them only these.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub geometry: Vec<GeomRef>,
}

/// A value left out. (A named default, so that serde asks no `Default` of
/// the parameter type.)
fn none<P>() -> Option<P> {
    None
}

/// What an Envelope makes of its source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvelopeShape {
    /// A skin of planar faces wrapped around it (mitcad#1271).
    #[default]
    Wrap,
    /// The smallest box holding it (mitcad#5019).
    Box,
}

impl EnvelopeShape {
    pub fn is_wrap(&self) -> bool {
        *self == Self::Wrap
    }
}

/// The sides of a box in its frame, in the order of [`side_offsets`]: the
/// definition's field of each.
pub const SIDE_FIELDS: [&str; 6] = [
    "offset_x_min",
    "offset_y_min",
    "offset_z_min",
    "offset_x_max",
    "offset_y_max",
    "offset_z_max",
];

impl<P> EnvelopeDef<P> {
    pub const TYPE: &'static str = "envelope";
    pub const BASE_NAME: &'static str = "Envelope";

    map_params! {
        EnvelopeDef {
            occurrence: clone,
            bodies: clone,
            detail: option,
            shape: copy,
            orientation: clone,
            offset: option,
            offset_x_min: option,
            offset_x_max: option,
            offset_y_min: option,
            offset_y_max: option,
            offset_z_min: option,
            offset_z_max: option,
            round: option,
            geometry: clone,
        }
    }

    /// Whether the source is what is listed (`bodies`, `geometry`), not
    /// everything in its component.
    pub fn is_listed(&self) -> bool {
        !(self.bodies.is_empty() && self.geometry.is_empty())
    }

    /// The features the listed bodies and the picked geometry are of.
    pub(crate) fn source_features(&self) -> impl Iterator<Item = FeatureUid> + '_ {
        let bodies = self.bodies.iter().map(|body| body.feature);
        bodies.chain(self.geometry.iter().filter_map(picked::owner))
    }

    /// What the orientation refers to.
    pub(crate) fn orientation_references(&self) -> References {
        let mut references = References::default();
        if let Some(orientation) = &self.orientation {
            orientation.add_to(&mut references);
        }
        references
    }

    /// The listed bodies, then those the picked faces, edges and vertices
    /// are on.
    pub(crate) fn source_bodies(&self) -> impl Iterator<Item = BodyUid> + '_ {
        let bodies = self.bodies.iter().copied();
        bodies.chain(self.geometry.iter().filter_map(picked::body))
    }

    /// The per-side offsets, in the order of [`SIDE_FIELDS`]: the lowest
    /// x, y and z, then the highest.
    pub fn side_offsets(&self) -> [Option<&P>; 6] {
        [
            self.offset_x_min.as_ref(),
            self.offset_y_min.as_ref(),
            self.offset_z_min.as_ref(),
            self.offset_x_max.as_ref(),
            self.offset_y_max.as_ref(),
            self.offset_z_max.as_ref(),
        ]
    }

    /// Whether it has a value or a reference only a box has.
    fn has_box_fields(&self) -> bool {
        self.orientation.is_some()
            || self.offset.is_some()
            || self.round.is_some()
            || self.side_offsets().iter().any(Option::is_some)
    }
}

/// A box `bounds` (in its frame) grown by `grow_min` at its lowest x, y
/// and z and by `grow_max` at its highest, then each size rounded up to a
/// multiple of `round` (0: not rounded), grown evenly on both sides; Err
/// in words when the offsets leave nothing of it, or give no size to a
/// source that has none across an axis (a point, a flat face, an edge along
/// an axis: mitcad#7911).
pub fn sized_box(
    bounds: &BoundingBox,
    grow_min: [f64; 3],
    grow_max: [f64; 3],
    round: f64,
) -> Result<BoundingBox, String> {
    if grow_min.iter().chain(&grow_max).any(|v| !v.is_finite()) {
        return Err("the box's offsets must be finite".to_owned());
    }
    check_round(round)?;
    let mut min: [f64; 3] = std::array::from_fn(|i| bounds.min[i] - grow_min[i]);
    let mut max: [f64; 3] = std::array::from_fn(|i| bounds.max[i] + grow_max[i]);
    let flat: Vec<&str> = (0..3)
        .filter(|&i| bounds.max[i] - bounds.min[i] <= FLAT && max[i] - min[i] <= FLAT)
        .map(|i| ["X", "Y", "Z"][i])
        .collect();
    match flat.as_slice() {
        [] => {}
        [axis] => {
            return Err(format!(
                "the source is flat across {axis}: give that side an offset"
            ));
        }
        [first, second] => {
            return Err(format!(
                "the source is flat across {first} and {second}: give those sides an offset"
            ));
        }
        _ => {
            return Err(
                "the source is flat across X, Y and Z: give those sides an offset".to_owned(),
            );
        }
    }
    for i in 0..3 {
        let size = max[i] - min[i];
        if !(size.is_finite() && size > 0.0) {
            return Err(
                "the negative offsets leave no box: together they take more than the source's size \
                 across it"
                    .to_owned(),
            );
        }
        if round > 0.0 {
            // Up to the next multiple, a size already one (within rounding
            // of its value) kept.
            let steps = size / round;
            let rounded = (steps - 1e-9 * steps.max(1.0)).ceil().max(1.0) * round;
            let grow = (rounded - size) / 2.0;
            min[i] -= grow;
            max[i] += grow;
        }
    }
    Ok(BoundingBox { min, max })
}

/// A box's rounding: finite, 0 (off) or more.
fn check_round(round: f64) -> Result<(), String> {
    if round.is_finite() && round >= 0.0 {
        Ok(())
    } else {
        Err("the box's size rounding must be 0 (off) or more".to_owned())
    }
}

/// The detail size of a source within `bounds` when none is given.
pub fn default_detail(bounds: &BoundingBox) -> f64 {
    let diagonal = mitcad_vec3::distance(bounds.max, bounds.min);
    (diagonal * DEFAULT_DETAIL_SHARE).max(MIN_DEFAULT_DETAIL)
}

/// How finely the source is tessellated for a detail size: within a
/// quarter of it (the wrap's cells are half of it).
pub fn mesh_tolerance(detail: f64) -> MeshTolerance {
    MeshTolerance {
        deviation: (detail / 4.0).max(0.001),
        angle: 0.5,
        face_triangles: 0,
        max_edge: 0.0,
    }
}

impl FeatureInfo for EnvelopeDef {
    fn references(&self) -> References {
        let mut references = self.orientation_references();
        for body in &self.bodies {
            references.body(*body);
        }
        for picked in &self.geometry {
            picked.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        for (i, body) in self.bodies.iter().enumerate() {
            if self.bodies[..i].contains(body) {
                return Err(format!("body {body} is listed more than once"));
            }
            ctx.body(*body)?;
        }
        if self.shape.is_wrap() && !self.geometry.is_empty() {
            return Err(
                "faces, edges and points are for the Box shape; a wrapped envelope takes a \
                 component or bodies"
                    .to_owned(),
            );
        }
        picked::check(&self.geometry, ctx)?;
        match self.shape {
            EnvelopeShape::Wrap if self.has_box_fields() => Err(
                "offsets, size rounding and an orientation are for the Box shape; a wrapped envelope \
                 has none"
                    .to_owned(),
            ),
            EnvelopeShape::Wrap => Ok(()),
            EnvelopeShape::Box if self.detail.is_some() => Err(
                "a detail size is for the Wrap shape; a box holds the source whole and has none"
                    .to_owned(),
            ),
            EnvelopeShape::Box => match &self.orientation {
                Some(orientation) => orientation.check(ctx, Want::Plane),
                None => Ok(()),
            },
        }
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if let Some(detail) = self.detail {
            check_detail(value(detail))?;
        }
        let offsets = std::iter::once(self.offset.as_ref()).chain(self.side_offsets());
        if offsets.flatten().any(|id| !value(*id).is_finite()) {
            return Err("the box's offsets must be finite".to_owned());
        }
        self.round.map_or(Ok(()), |round| check_round(value(round)))
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        true
    }

    fn role(&self) -> RecomputeRole {
        RecomputeRole::Waits
    }
}

/// The source's shapes, each with the transform from its component's
/// coordinates into the feature's.
pub type Sources<S> = Vec<(S, Transform)>;

impl EnvelopeDef {
    /// The component the source is in and the transform from its
    /// coordinates into the feature's.
    fn place<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<(ComponentUid, Transform), String> {
        let own = ctx.component();
        // Which component the occurrence places and which occurrences are
        // placed in it depend on the assembly's structure, which the
        // placements and bodies read do not show: an occurrence placed
        // since, or one that now places another component (Show as
        // Envelope, mitcad#1276), makes the cached result stale
        // (mitcad#1321).
        if !self.occurrence.is_empty() || !self.is_listed() {
            ctx.reads.push(crate::recompute::Read::Structure(
                crate::features::extrude_scope::structure_key(&ctx.env),
            ));
        }
        if self.occurrence.is_empty() {
            return Ok((own, Transform::IDENTITY));
        }
        let assembly = ctx.env.assembly;
        let at = crate::joints::path_component(assembly, own, &self.occurrence.0)?;
        let mut placement = Transform::IDENTITY;
        for uid in &self.occurrence.0 {
            if assembly
                .occurrence(*uid)
                .is_some_and(|o| o.pattern.is_some())
                && !ctx.env.placements.contains_key(uid)
            {
                return Err(format!(
                    "pattern occurrence {uid} is unavailable at this timeline position"
                ));
            }
            placement = placement.after(&ctx.placement(*uid));
        }
        Ok((at, placement))
    }

    /// The bodies of the source (see [`EnvelopeDef`]), which is at `place`
    /// ([`EnvelopeDef::place`]); none when only geometry is picked.
    fn sources<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        place: (ComponentUid, Transform),
    ) -> Result<Sources<K::Shape>, String> {
        let (component, placement) = place;
        let mut sources = Vec::new();
        if self.is_listed() {
            for body in &self.bodies {
                sources.push((ctx.body_in(component, *body)?, placement));
            }
        } else {
            let ended = ctx.env.ended();
            let path = self.occurrence.0.clone();
            gather(ctx, component, placement, &mut sources, &ended, &path)?;
        }
        Ok(sources)
    }
}

/// Every body of `component` and of the occurrences placed in it, at
/// this point of the timeline, moved by `placement` (also the contents
/// whose centre a Mirror of components turns its copies about,
/// mitcad#5135). `path` leads to `component`; the placements `ended` below
/// it are left out (mitcad#8216), for a caller that reads the assembly's
/// structure.
pub(crate) fn gather<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    component: ComponentUid,
    placement: Transform,
    sources: &mut Sources<K::Shape>,
    ended: &crate::ended_placements::EndedPlacements,
    path: &[OccurrenceUid],
) -> Result<(), String> {
    if path.len() > MAX_DEPTH {
        return Err(format!(
            "the occurrences are nested more than {MAX_DEPTH} deep"
        ));
    }
    for (_, shape) in ctx.bodies_in(component) {
        sources.push((shape, placement));
    }
    let assembly = ctx.env.assembly;
    let children: Vec<(OccurrenceUid, ComponentUid, bool)> = assembly
        .children(component)
        .map(|o| (o.uid, o.component, o.pattern.is_some()))
        .collect();
    for (uid, child, patterned) in children {
        // A pattern's occurrence placed only by a later feature is not
        // there yet.
        if patterned && !ctx.env.placements.contains_key(&uid) {
            continue;
        }
        let mut below = path.to_vec();
        below.push(uid);
        if ended.ends(&below) {
            continue;
        }
        let at = placement.after(&ctx.placement(uid));
        gather(ctx, child, at, sources, ended, &below)?;
    }
    Ok(())
}

/// The box around the sources as placed.
pub(crate) fn placed_bounds<K: Kernel>(
    kernel: &K,
    sources: &Sources<K::Shape>,
) -> Result<Option<BoundingBox>, String> {
    let mut bounds: Option<BoundingBox> = None;
    for (shape, placement) in sources {
        let Some(b) = kernel.bounding_box(shape).map_err(|e| e.to_string())? else {
            continue;
        };
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for corner in b.corners() {
            let p = placement.apply_point(corner);
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        let b = BoundingBox { min, max };
        bounds = Some(match bounds {
            Some(a) => a.union(&b),
            None => b,
        });
    }
    Ok(bounds)
}

/// An envelope the kernel built ([`build`]), not yet adopted by a feature.
pub struct Built<S> {
    pub shape: S,
    /// The detail size used (the default when none was given).
    pub detail: f64,
    /// Its planar faces.
    pub faces: usize,
    /// The grid it was wrapped on: cells along x, y and z, and their size.
    pub cells: [usize; 3],
    pub cell: f64,
}

impl<S> Built<S> {
    /// What the feature's details tell of it.
    pub fn info(&self) -> String {
        format!(
            "detail size {} mm: {} faces wrapped on {} × {} × {} cells of {} mm",
            round(self.detail),
            self.faces,
            self.cells[0],
            self.cells[1],
            self.cells[2],
            round(self.cell)
        )
    }
}

/// The envelope of shapes, each moved by its transform, at `detail` (mm;
/// None: [`default_detail`] of their box): tessellated by the kernel,
/// wrapped ([`wrap`]), merged into planar faces ([`faceted_solid`]) and
/// built as a solid ([`Kernel::boundary_body`]). The shapes are only
/// read. Shared by the feature and by linked components shown by their
/// envelopes (`document/envelope.rs`).
pub fn build<K: Kernel>(
    kernel: &K,
    sources: &Sources<K::Shape>,
    detail: Option<f64>,
) -> Result<Built<K::Shape>, String> {
    if let Some(detail) = detail {
        check_detail(detail)?;
    }
    let bounds =
        placed_bounds(kernel, sources)?.ok_or_else(|| "there are no bodies to wrap".to_owned())?;
    let detail = detail.unwrap_or_else(|| default_detail(&bounds));
    let tolerance = mesh_tolerance(detail);
    let mut meshes: Vec<TriangleMesh> = Vec::with_capacity(sources.len());
    for (shape, placement) in sources {
        let mut mesh = kernel
            .triangle_mesh(shape, &tolerance)
            .map_err(|e| format!("the bodies' triangles: {e}"))?;
        if !placement.is_identity() {
            for v in &mut mesh.vertices {
                *v = placement.apply_point(*v);
            }
        }
        meshes.push(mesh);
    }
    let wrapped = wrap(&meshes, detail)?;
    // The meshes are no longer needed: the source's triangles go before
    // the solid is built.
    drop(meshes);
    let faceted = faceted_solid(&wrapped.mesh, wrapped.cell * 1e-3, DEFAULT_ANGLE)
        .map_err(|e| format!("the envelope's faces: {e}"))?;
    let faces = faceted.boundary.faces.len();
    let (shape, report) = kernel
        .boundary_body(&faceted.boundary)
        .map_err(|e| format!("the envelope's solid: {e}"))?;
    if report.left_out > 0 || !report.solid {
        let mut message = format!(
            "the envelope's {faces} faces do not build a closed solid ({} left out)",
            report.left_out
        );
        if let Some(first) = report.messages.first() {
            message.push_str(&format!(": {first}"));
        }
        return Err(message);
    }
    if matches!(kernel.is_valid(&shape), Ok(false)) {
        return Err("the envelope's solid is not valid".to_owned());
    }
    Ok(Built {
        shape,
        detail,
        faces,
        cells: wrapped.cells,
        cell: wrapped.cell,
    })
}

/// The tight box of the sources in the frame `to_frame` maps the
/// feature's coordinates into: each body's own where its placement into
/// the frame does not turn it (moved along), else the box of a turned
/// copy (the box of a turned box would hold more than the body). None
/// when there is nothing to bound.
fn framed_bounds<K: Kernel>(
    kernel: &K,
    sources: &Sources<K::Shape>,
    to_frame: &Transform,
) -> Result<Option<BoundingBox>, String> {
    let mut bounds: Option<BoundingBox> = None;
    for (shape, placement) in sources {
        let map = to_frame.after(placement);
        let turn = Transform {
            linear: map.linear,
            translation: [0.0; 3],
        };
        let b = if turn.is_identity() {
            kernel
                .bounding_box(shape)
                .map_err(|e| e.to_string())?
                .map(|b| BoundingBox {
                    min: std::array::from_fn(|i| b.min[i] + map.translation[i]),
                    max: std::array::from_fn(|i| b.max[i] + map.translation[i]),
                })
        } else {
            let turned = kernel
                .transform_shape(shape, &map, None)
                .map_err(|e| format!("the bodies turned into the box's frame: {e}"))?;
            kernel.bounding_box(&turned).map_err(|e| e.to_string())?
        };
        let Some(b) = b else {
            continue;
        };
        bounds = Some(match bounds {
            Some(a) => a.union(&b),
            None => b,
        });
    }
    Ok(bounds)
}

/// The point of a frame's coordinates (along its x and y axes and its
/// normal).
fn frame_point(frame: &SketchFrame, local: [f64; 3]) -> [f64; 3] {
    let normal = frame.normal();
    std::array::from_fn(|i| {
        frame.origin[i]
            + local[0] * frame.x_axis[i]
            + local[1] * frame.y_axis[i]
            + local[2] * normal[i]
    })
}

impl EnvelopeDef {
    /// The box shape (see the module): the tight box in the frame of the
    /// source's bodies and picked geometry, which are at `place`, grown and
    /// rounded, as a box primitive named after the feature.
    fn evaluate_box<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        sources: &Sources<K::Shape>,
        place: (ComponentUid, Transform),
    ) -> Result<FeatureOutput<K::Shape>, String> {
        let frame = match &self.orientation {
            Some(orientation) => {
                let plane = ctx.plane(orientation)?;
                SketchFrame {
                    origin: plane.origin,
                    x_axis: plane.x_axis,
                    y_axis: plane.y_axis,
                }
            }
            None => SketchFrame::XY,
        };
        let uniform = match self.offset {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        let mut sides = [uniform; 6];
        for (side, id) in sides.iter_mut().zip(self.side_offsets()) {
            if let Some(id) = id {
                *side = ctx.param(*id)?;
            }
        }
        let round = match self.round {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        let to_frame = Transform::between_frames(&frame, &SketchFrame::XY);
        let bodies = framed_bounds(ctx.kernel, sources, &to_frame)?;
        let picks = picked::bounds(ctx, &self.geometry, place, &to_frame)?;
        let bounds = bodies
            .into_iter()
            .chain(picks)
            .reduce(|a, b| a.union(&b))
            .ok_or_else(|| "there are no bodies to hold in the box".to_owned())?;
        let sized = sized_box(
            &bounds,
            [sides[0], sides[1], sides[2]],
            [sides[3], sides[4], sides[5]],
            round,
        )?;
        let size: [f64; 3] = std::array::from_fn(|i| sized.max[i] - sized.min[i]);
        let spec = PrimitiveSpec {
            feature: ctx.uid,
            frame: SketchFrame {
                origin: frame_point(&frame, sized.min),
                ..frame
            },
            shape: PrimitiveShape::Box {
                length: size[0],
                width: size[1],
                height: size[2],
            },
        };
        let shape = ctx
            .kernel
            .primitive(&spec)
            .map_err(|e| format!("the envelope's box: {e}"))?;
        ctx.inform(box_info(size));
        let body = ctx.new_body();
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(body, shape)],
            ..FeatureOutput::default()
        })
    }
}

/// What the feature's details tell of a box: its sizes along its frame's
/// x, y and z.
pub fn box_info(size: [f64; 3]) -> String {
    format!(
        "box {} × {} × {} mm",
        round(size[0]),
        round(size[1]),
        round(size[2])
    )
}

impl<K: Kernel> Evaluate<K> for EnvelopeDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let detail = match self.detail {
            Some(id) => Some(ctx.param(id)?),
            None => None,
        };
        let place = self.place(ctx)?;
        let sources = self.sources(ctx, place)?;
        if self.shape == EnvelopeShape::Box {
            return self.evaluate_box(ctx, &sources, place);
        }
        let built = build(ctx.kernel, &sources, detail)?;
        let (solid, _) = ctx
            .kernel
            .adopt_shape(ctx.uid, &built.shape, 0)
            .map_err(|e| format!("the envelope's faces: {e}"))?;
        ctx.inform(built.info());
        let body = ctx.new_body();
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(body, solid)],
            ..FeatureOutput::default()
        })
    }
}

/// A size in a message: to a thousandth of a millimetre.
fn round(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}
