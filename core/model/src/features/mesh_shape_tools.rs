// SPDX-License-Identifier: MIT
//! Mesh edits that change a mesh's shape (mitcad#2515; the algorithms in
//! `crate::mesh_tools`): features that make new mesh bodies of mesh bodies
//! and leave them as they were, hidden in the same undo step as the other
//! mesh edits (`features/mesh_tools.rs`, `document/mesh_convert.rs`).
//!
//! - `mesh_smooth`: a mesh or a region of it smoothed by an amount and a
//!   number of passes, sharp edges kept, the volume kept;
//! - `mesh_combine`: mesh bodies joined, cut or intersected (the kernel's
//!   boolean of their faceted solids, the result's faces triangulated
//!   again), or merged into one body without a boolean;
//! - `mesh_offset`: a mesh offset by a distance (outward, inward, or both
//!   ways as a closed wall), or shelled into a closed wall of a thickness
//!   with openings;
//! - `mesh_align`: a mesh moved onto another body by picked point pairs
//!   and a best fit, the deviation left stated;
//! - `mesh_plane_cut`: a mesh cut by a plane into two mesh bodies, the cut
//!   capped or open.
//!
//! A mesh a tool cannot work on (open, crossing itself) is refused in
//! words, with the places that paint where (a box about each hole, points
//! where triangles cut through each other). The new bodies' one face each
//! is named `<feature>:import(<n>)`: 0, and for Plane Cut 0 above, 1 below.

#[cfg(test)]
#[path = "mesh_shape_tools_tests.rs"]
mod tests;

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::mesh_convert::{DEFAULT_ANGLE, faceted_solid};
use super::mesh_tools::{
    MeshLasso, MeshTool, check_angle, check_range, mesh_body, mesh_of, one_body,
};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::exchange::{MeshTolerance, TriangleMesh};
use crate::ids::BodyUid;
use crate::kernel::{BooleanOp, Kernel};
use crate::mesh_tools::align::align;
use crate::mesh_tools::check::{Place, crossings, openings};
use crate::mesh_tools::offset::{Overreach, distance_range, offset, wall};
use crate::mesh_tools::plane_cut::plane_cut;
use crate::mesh_tools::region::{Brush, Lasso, Pick, picked};
use crate::mesh_tools::smooth::{MAX_PASSES, SmoothOptions, smooth};
use crate::mesh_tools::{joined, merged, volume};
use crate::notice::{FeatureError, NoticePlace};
use crate::parameters::ParamId;

/// The mesh bodies a mesh edit of this family makes its new bodies of:
/// what adding it hides.
pub fn edited_meshes<P>(def: &super::FeatureDef<P>) -> Vec<BodyUid> {
    use super::FeatureDef as F;
    match def {
        F::MeshSmooth(d) => vec![d.body],
        F::MeshCombine(d) => std::iter::once(d.target)
            .chain(d.tools.iter().copied())
            .collect(),
        F::MeshOffset(d) => vec![d.body],
        F::MeshAlign(d) => vec![d.body],
        F::MeshPlaneCut(d) => vec![d.body],
        _ => Vec::new(),
    }
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// A B-rep body's faces as triangles within 0.01 mm (Align's target), and
/// the faces of Combine's booleans (planes: their own triangles).
const FINE: MeshTolerance = MeshTolerance {
    deviation: 0.01,
    angle: 0.1,
    face_triangles: 0,
    max_edge: 0.0,
};

/// Rounded to a ten-thousandth, for the messages.
fn round(value: f64) -> f64 {
    (value * 1e4).round() / 1e4
}

fn notice_places(found: &[Place]) -> Vec<NoticePlace> {
    found
        .iter()
        .map(|place| match *place {
            Place::Point(at) => NoticePlace::point(at),
            Place::Box { min, max } => NoticePlace::Box { min, max },
        })
        .collect()
}

fn point_places(points: &[[f64; 3]]) -> Vec<NoticePlace> {
    points.iter().map(|p| NoticePlace::point(*p)).collect()
}

/// Refused in words, with the places that paint where.
fn refusal(message: String, places: Vec<NoticePlace>) -> String {
    FeatureError::new(message).with_places(places).text()
}

/// Which of Combine's meshes a message is about. Each message has a whole
/// text for each, no words of the mesh put in as a value (mitcad#3148); a
/// mesh is numbered among several tools (from 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CombineMesh {
    Target,
    /// The one tool mesh.
    Tool,
    /// Tool mesh `k` of several.
    NumberedTool(usize),
}

impl CombineMesh {
    /// Mesh `k` of `count` (the target first).
    fn of(k: usize, count: usize) -> Self {
        if k == 0 {
            Self::Target
        } else if count == 2 {
            Self::Tool
        } else {
            Self::NumberedTool(k)
        }
    }

    /// The mesh did not become a faceted solid: the reason `e`.
    fn not_a_solid(self, e: &str) -> String {
        match self {
            Self::Target => format!("the target mesh as a solid: {e}"),
            Self::Tool => format!("the tool mesh as a solid: {e}"),
            Self::NumberedTool(k) => format!("tool mesh {k} as a solid: {e}"),
        }
    }

    /// The mesh's faces left `left_out` of `faces` out of its solid.
    fn faces_left_out(self, left_out: usize, faces: usize) -> String {
        match self {
            Self::Target => format!(
                "the target mesh's faces do not build a closed solid for the boolean \
                 ({left_out} of {faces} left out)"
            ),
            Self::Tool => format!(
                "the tool mesh's faces do not build a closed solid for the boolean ({left_out} \
                 of {faces} left out)"
            ),
            Self::NumberedTool(k) => format!(
                "the faces of tool mesh {k} do not build a closed solid for the boolean \
                 ({left_out} of {faces} left out)"
            ),
        }
    }

    /// The boolean with this tool failed: the reason `e`.
    fn boolean_failed(self, e: &str) -> String {
        match self {
            Self::Target | Self::Tool => format!("the boolean with the tool mesh: {e}"),
            Self::NumberedTool(k) => format!("the boolean with tool mesh {k}: {e}"),
        }
    }

    /// Nothing is left after the boolean with this tool.
    fn nothing_left(self, op: BooleanOp) -> String {
        match (op, self) {
            (BooleanOp::Intersect, Self::Target | Self::Tool) => {
                "nothing is left: the target mesh and the tool mesh share no volume".to_owned()
            }
            (BooleanOp::Intersect, Self::NumberedTool(k)) => {
                format!("nothing is left: the target mesh and tool mesh {k} share no volume")
            }
            (_, Self::Target | Self::Tool) => {
                "nothing is left: the tool mesh takes the whole target away".to_owned()
            }
            (_, Self::NumberedTool(k)) => {
                format!("nothing is left: tool mesh {k} takes the whole target away")
            }
        }
    }
}

/// Refused unless the mesh is closed: the holes and the edges of more than
/// two triangles painted. Its counts after a colon, one whole message for
/// each of Combine's meshes (mitcad#3148).
fn require_closed(mesh: &TriangleMesh, which: CombineMesh) -> Result<(), String> {
    let found = openings(mesh);
    if found.closed() {
        return Ok(());
    }
    let holes = found.holes;
    let open = found.open_edges;
    let crowded = found.non_manifold_edges;
    Err(refusal(
        match which {
            CombineMesh::Target => format!(
                "Combine needs closed meshes, and the target mesh is open (holes: {holes}, open \
                 edges: {open}, edges of more than two triangles: {crowded}). Repair Mesh fills \
                 holes and makes a mesh manifold"
            ),
            CombineMesh::Tool => format!(
                "Combine needs closed meshes, and the tool mesh is open (holes: {holes}, open \
                 edges: {open}, edges of more than two triangles: {crowded}). Repair Mesh fills \
                 holes and makes a mesh manifold"
            ),
            CombineMesh::NumberedTool(k) => format!(
                "Combine needs closed meshes, and tool mesh {k} is open (holes: {holes}, open \
                 edges: {open}, edges of more than two triangles: {crowded}). Repair Mesh fills \
                 holes and makes a mesh manifold"
            ),
        },
        notice_places(&found.places),
    ))
}

/// Refused where the mesh crosses itself: the crossings painted.
fn require_uncrossed(mesh: &TriangleMesh, which: CombineMesh) -> Result<(), String> {
    let found = crossings(mesh);
    if found.pairs == 0 {
        return Ok(());
    }
    // One whole message for one pair and for several, the count a plural
    // template's (mitcad#3077), and for each of Combine's meshes
    // (mitcad#3148).
    let plural_count = found.pairs;
    Err(refusal(
        match (which, plural_count == 1) {
            (CombineMesh::Target, true) => "Combine needs meshes that do not cross themselves, \
                                            and the target mesh does: 1 pair of its triangles \
                                            cuts through each other"
                .to_owned(),
            (CombineMesh::Target, false) => format!(
                "Combine needs meshes that do not cross themselves, and the target mesh does: \
                 {plural_count} pairs of its triangles cut through each other"
            ),
            (CombineMesh::Tool, true) => "Combine needs meshes that do not cross themselves, \
                                          and the tool mesh does: 1 pair of its triangles cuts \
                                          through each other"
                .to_owned(),
            (CombineMesh::Tool, false) => format!(
                "Combine needs meshes that do not cross themselves, and the tool mesh does: \
                 {plural_count} pairs of its triangles cut through each other"
            ),
            (CombineMesh::NumberedTool(k), true) => format!(
                "Combine needs meshes that do not cross themselves, and tool mesh {k} does: 1 \
                 pair of its triangles cuts through each other"
            ),
            (CombineMesh::NumberedTool(k), false) => format!(
                "Combine needs meshes that do not cross themselves, and tool mesh {k} does: \
                 {plural_count} pairs of its triangles cut through each other"
            ),
        },
        point_places(&found.places),
    ))
}

// A region of a mesh: Smooth's region, Shell's openings.

/// Triangles of a mesh picked as Remove Region picks them (lassos, a
/// brush, numbers): Smooth's region, Shell's openings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct MeshRegion<P = ParamId> {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lassos: Vec<MeshLasso>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub brush: Vec<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triangles: Vec<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub through: bool,
}

impl<P> MeshRegion<P> {
    map_params! {
        MeshRegion {
            lassos: clone,
            brush: clone,
            radius: option,
            triangles: clone,
            through: copy,
        }
    }
}

fn map_region<P, Q, E>(
    region: &Option<MeshRegion<P>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<MeshRegion<Q>>, E> {
    region.as_ref().map(|r| r.map_params(f)).transpose()
}

impl MeshRegion {
    /// Checks the picks; `empty` is the whole refusal of a region that
    /// picks by nothing (no words of the region put in as a value,
    /// mitcad#3148).
    fn check(&self, empty: &str) -> Result<(), String> {
        if self.lassos.is_empty() && self.brush.is_empty() && self.triangles.is_empty() {
            return Err(empty.to_owned());
        }
        if !self.brush.is_empty() && self.radius.is_none() {
            return Err("a brush needs its radius".to_owned());
        }
        if let Some(lasso) = self.lassos.iter().find(|l| l.points.len() < 3) {
            return Err(format!(
                "a lasso needs at least 3 points, got {}",
                lasso.points.len()
            ));
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        match self.radius {
            Some(id) => check_range("the brush radius", value(id), 0.0, 1e6, " mm"),
            None => Ok(()),
        }
    }

    /// Whether each triangle of the mesh is picked.
    fn picked<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        mesh: &TriangleMesh,
    ) -> Result<Vec<bool>, String> {
        let radius = self.radius.map(|id| ctx.param(id)).transpose()?;
        if let Some(r) = radius {
            check_range("the brush radius", r, 0.0, 1e6, " mm")?;
        }
        let pick = Pick {
            lassos: self
                .lassos
                .iter()
                .map(|l| Lasso {
                    normal: l.normal,
                    points: l.points.clone(),
                })
                .collect(),
            brush: radius
                .filter(|_| !self.brush.is_empty())
                .map(|radius| Brush {
                    radius,
                    points: self.brush.clone(),
                }),
            triangles: self.triangles.clone(),
            through: self.through,
        };
        Ok(picked(mesh, &pick))
    }
}

// Smooth.

/// A mesh body smoothed: `passes` passes each moving a vertex `amount` (more
/// than 0, at most 1) of the way to its neighbours' middle and back a
/// little; edges sharper than `sharp_angle` (radians) kept when given; the
/// volume of a closed mesh kept unless `keep_volume` is false; only the
/// triangles of `region` when given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct MeshSmoothDef<P = ParamId> {
    pub body: BodyUid,
    pub amount: P,
    pub passes: P,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sharp_angle: Option<P>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub keep_volume: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<MeshRegion<P>>,
}

impl<P> MeshSmoothDef<P> {
    pub const TYPE: &'static str = "mesh_smooth";
    pub const BASE_NAME: &'static str = "Smooth";

    map_params! {
        MeshSmoothDef {
            body: copy,
            amount: param,
            passes: param,
            sharp_angle: option,
            keep_volume: copy,
            region: with(map_region),
        }
    }
}

fn check_amount(value: f64) -> Result<(), String> {
    check_range("the amount", value, 0.0, 1.0, "")
}

fn check_passes(value: f64) -> Result<(), String> {
    if value.is_finite() && value >= 1.0 && value <= MAX_PASSES as f64 && value.fract() == 0.0 {
        Ok(())
    } else {
        Err(format!(
            "the passes must be a whole number from 1 to {MAX_PASSES}, got {value}"
        ))
    }
}

impl FeatureInfo for MeshSmoothDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if let Some(region) = &self.region {
            region.check("a region needs a lasso, a brush stroke or triangles")?;
        }
        ctx.body(self.body)
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_amount(value(self.amount))?;
        check_passes(value(self.passes))?;
        if let Some(id) = self.sharp_angle {
            check_angle("the sharp edge angle", value(id), 180.0)?;
        }
        match &self.region {
            Some(region) => region.check_values(value),
            None => Ok(()),
        }
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::uses([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for MeshSmoothDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let amount = ctx.param(self.amount)?;
        let passes = ctx.param(self.passes)?;
        check_amount(amount)?;
        check_passes(passes)?;
        let sharp_angle = self.sharp_angle.map(|id| ctx.param(id)).transpose()?;
        if let Some(angle) = sharp_angle {
            check_angle("the sharp edge angle", angle, 180.0)?;
        }
        let mesh = mesh_of(ctx, self.body, MeshTool::Smooth)?;
        let region = match &self.region {
            Some(region) => Some(region.picked(ctx, &mesh)?),
            None => None,
        };
        let done = smooth(
            &mesh,
            region.as_deref(),
            &SmoothOptions {
                amount,
                passes: passes as usize,
                sharp_angle,
                keep_volume: self.keep_volume,
            },
        )?;
        // A line for each count, each a whole message for one and for
        // several, the count a plural template's; the passes after a colon
        // (mitcad#3077).
        let mut lines = Vec::new();
        let plural_count = done.free + done.along_edges;
        let moved = round(done.moved);
        lines.push(if plural_count == 1 {
            format!("Smoothed 1 vertex (passes: {passes}); moved up to {moved} mm")
        } else {
            format!("Smoothed {plural_count} vertices (passes: {passes}); moved up to {moved} mm")
        });
        let plural_count = done.along_edges;
        if plural_count == 1 {
            lines.push("1 vertex was smoothed along sharp edges".to_owned());
        } else if plural_count > 1 {
            lines.push(format!(
                "{plural_count} vertices were smoothed along sharp edges"
            ));
        }
        match done.volume {
            Some((before, after)) if (after - before).abs() <= 1e-6 * before.abs().max(1e-9) => {
                lines.push(format!("The volume was kept at {} mm³", round(after)));
            }
            Some((before, after)) => lines.push(format!(
                "The volume went from {} to {} mm³",
                round(before),
                round(after)
            )),
            None if self.keep_volume => {
                // The counts after a colon (mitcad#3148).
                let found = openings(&mesh);
                let holes = found.holes;
                let open = found.open_edges;
                let crowded = found.non_manifold_edges;
                ctx.warn_at(
                    format!(
                        "the mesh is open (holes: {holes}, open edges: {open}, edges of more than \
                         two triangles: {crowded}), so it encloses no volume to keep; it was \
                         smoothed without keeping one"
                    ),
                    notice_places(&found.places),
                );
            }
            None => {}
        }
        for line in lines {
            ctx.inform(line);
        }
        let shape = mesh_body(ctx, &done.mesh, 0)?;
        let uid = ctx.new_body();
        Ok(one_body(uid, shape))
    }
}

// Combine.

/// What `mesh_combine` does with its meshes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeshCombineOp {
    /// The volume of any of them.
    Join,
    /// The target's volume less the tools'.
    Cut,
    /// The volume all of them share.
    Intersect,
    /// The meshes put together into one body as they are, no boolean.
    Merge,
}

/// Mesh bodies combined into a new mesh body: `tools` joined to, cut from
/// or intersected with `target` (the kernel's boolean of their faceted
/// solids, closed meshes that do not cross themselves), or all merged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshCombineDef<P = ParamId> {
    pub target: BodyUid,
    pub tools: Vec<BodyUid>,
    pub operation: MeshCombineOp,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> MeshCombineDef<P> {
    pub const TYPE: &'static str = "mesh_combine";
    pub const BASE_NAME: &'static str = "MeshCombine";

    map_params! {
        MeshCombineDef {
            target: copy,
            tools: clone,
            operation: copy,
            values: phantom,
        }
    }
}

/// How finely Combine welds a mesh into a faceted solid (mm).
const FACETED_TOLERANCE: f64 = 1e-5;

impl FeatureInfo for MeshCombineDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.target);
        for tool in &self.tools {
            references.body(*tool);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.tools.is_empty() {
            return Err("Combine needs a tool mesh besides the target".to_owned());
        }
        if self.tools.contains(&self.target) {
            return Err("the target mesh is one of the tools too".to_owned());
        }
        let mut seen = std::collections::HashSet::new();
        if !self.tools.iter().all(|t| seen.insert(*t)) {
            return Err("a tool mesh is picked more than once".to_owned());
        }
        ctx.body(self.target)?;
        for tool in &self.tools {
            ctx.body(*tool)?;
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::uses([self.target]).using(self.tools.iter().copied())
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for MeshCombineDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let mut meshes = vec![mesh_of(ctx, self.target, MeshTool::Combine)?];
        for tool in &self.tools {
            meshes.push(mesh_of(ctx, *tool, MeshTool::Combine)?);
        }
        let count = meshes.len();
        let which = |k: usize| CombineMesh::of(k, count);
        let op = match self.operation {
            MeshCombineOp::Merge => {
                let all = merged(&meshes);
                // The target and at least one tool: several meshes, the
                // count a plural template's, the triangles after a colon
                // (mitcad#3077).
                let plural_count = meshes.len();
                let triangles = all.triangles.len();
                ctx.inform(format!(
                    "Merged {plural_count} meshes into one body (triangles: {triangles})"
                ));
                let shape = mesh_body(ctx, &all, 0)?;
                let uid = ctx.new_body();
                return Ok(one_body(uid, shape));
            }
            MeshCombineOp::Join => BooleanOp::Join,
            MeshCombineOp::Cut => BooleanOp::Cut,
            MeshCombineOp::Intersect => BooleanOp::Intersect,
        };
        for (k, mesh) in meshes.iter().enumerate() {
            require_closed(mesh, which(k))?;
            require_uncrossed(mesh, which(k))?;
        }
        let mut solids = Vec::with_capacity(meshes.len());
        for (k, mesh) in meshes.iter().enumerate() {
            let faceted = faceted_solid(mesh, FACETED_TOLERANCE, DEFAULT_ANGLE)
                .map_err(|e| which(k).not_a_solid(&e.to_string()))?;
            let (built, report) = ctx
                .kernel
                .boundary_body(&faceted.boundary)
                .map_err(|e| which(k).not_a_solid(&e.to_string()))?;
            if report.left_out > 0 || !report.solid {
                return Err(which(k).faces_left_out(report.left_out, faceted.boundary.faces.len()));
            }
            solids.push(built);
        }
        let mut solids = solids.into_iter();
        let mut current = vec![solids.next().ok_or("Combine has no target mesh")?];
        for (k, tool) in solids.enumerate() {
            let targets: Vec<&K::Shape> = current.iter().collect();
            let out = ctx
                .kernel
                .boolean(op, &targets, &tool)
                .map_err(|e| which(k + 1).boolean_failed(&e.to_string()))?;
            current = out.pieces.into_iter().map(|piece| piece.shape).collect();
            if current.is_empty() {
                return Err(which(k + 1).nothing_left(op));
            }
        }
        let mut pieces = Vec::with_capacity(current.len());
        for shape in &current {
            pieces.push(
                ctx.kernel
                    .triangle_mesh(shape, &FINE)
                    .map_err(|e| format!("the combined body's triangles: {e}"))?,
            );
        }
        let result = joined(&merged(&pieces));
        if result.triangles.is_empty() {
            return Err("the combined body has no triangles".to_owned());
        }
        let found = openings(&result);
        if found.closed() {
            // One whole message for each operation (no verb put in as a
            // value), several meshes the count a plural template's, the
            // triangles after a colon (mitcad#3077).
            let plural_count = meshes.len();
            let triangles = result.triangles.len();
            let enclosed = round(volume(&result));
            ctx.inform(match self.operation {
                MeshCombineOp::Cut => format!(
                    "Cut {plural_count} meshes: a closed mesh enclosing {enclosed} mm³ \
                     (triangles: {triangles})"
                ),
                MeshCombineOp::Intersect => format!(
                    "Intersected {plural_count} meshes: a closed mesh enclosing {enclosed} mm³ \
                     (triangles: {triangles})"
                ),
                MeshCombineOp::Join | MeshCombineOp::Merge => format!(
                    "Joined {plural_count} meshes: a closed mesh enclosing {enclosed} mm³ \
                     (triangles: {triangles})"
                ),
            });
        } else {
            // The counts after a colon (mitcad#3148).
            let holes = found.holes;
            let open = found.open_edges;
            let crowded = found.non_manifold_edges;
            ctx.warn_at(
                format!(
                    "the combined mesh is open (holes: {holes}, open edges: {open}, edges of more \
                     than two triangles: {crowded}); Repair Mesh can close it"
                ),
                notice_places(&found.places),
            );
        }
        let shape = mesh_body(ctx, &result, 0)?;
        let uid = ctx.new_body();
        Ok(one_body(uid, shape))
    }
}

// Offset and Shell.

/// Whether `mesh_offset` moves the surface or makes a wall of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeshOffsetMode {
    /// The surface moved by the distance (both ways: the closed wall
    /// between the two offsets).
    #[default]
    Offset,
    /// A closed wall of the distance's thickness, with openings.
    Shell,
}

/// Which way `mesh_offset` goes from the surface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeshOffsetSide {
    /// Along the triangles' normals (out of a closed mesh).
    #[default]
    Outward,
    Inward,
    /// Both ways: an offset by the distance each way, a shell half the
    /// thickness each way.
    Both,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// A mesh body offset or shelled: with `mode` `offset` the surface moved
/// by `distance` (mm) to `side` (both: the closed wall between the moves
/// either way); with `shell` a closed wall `distance` thick on `side` of
/// the surface (both: half each way), the triangles of `openings` taken
/// out and the rims they leave joined across the wall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct MeshOffsetDef<P = ParamId> {
    pub body: BodyUid,
    #[serde(default, skip_serializing_if = "is_default")]
    pub mode: MeshOffsetMode,
    #[serde(default, skip_serializing_if = "is_default")]
    pub side: MeshOffsetSide,
    pub distance: P,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openings: Option<MeshRegion<P>>,
}

impl<P> MeshOffsetDef<P> {
    pub const TYPE: &'static str = "mesh_offset";
    pub const BASE_NAME: &'static str = "MeshOffset";

    map_params! {
        MeshOffsetDef {
            body: copy,
            mode: copy,
            side: copy,
            distance: param,
            openings: with(map_region),
        }
    }
}

impl FeatureInfo for MeshOffsetDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if let Some(openings) = &self.openings {
            if self.mode != MeshOffsetMode::Shell {
                return Err("openings are for a shell; an offset has none".to_owned());
            }
            openings.check("the openings need a lasso, a brush stroke or triangles")?;
        }
        ctx.body(self.body)
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_range(self.distance_name(), value(self.distance), 0.0, 1e5, " mm")?;
        match &self.openings {
            Some(openings) => openings.check_values(value),
            None => Ok(()),
        }
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::uses([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl MeshOffsetDef {
    fn distance_name(&self) -> &'static str {
        match self.mode {
            MeshOffsetMode::Offset => "the distance",
            MeshOffsetMode::Shell => "the thickness",
        }
    }
}

impl<K: Kernel> Evaluate<K> for MeshOffsetDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let distance = ctx.param(self.distance)?;
        check_range(self.distance_name(), distance, 0.0, 1e5, " mm")?;
        let tool = match self.mode {
            MeshOffsetMode::Offset => MeshTool::Offset,
            MeshOffsetMode::Shell => MeshTool::Shell,
        };
        let mesh = mesh_of(ctx, self.body, tool)?;
        // The lines after the first, each a whole message (mitcad#3148):
        // the trimming, the offset surface's distance from the mesh, the
        // shell's rims (mitcad#3077).
        let mut lines: Vec<String> = Vec::new();
        // Where the moved triangles turned over and a closed mesh's offset
        // was built from its distance instead (mitcad#2564).
        const TRIMMED: &str = "The moved surface was trimmed where it turned over";
        let (made, folded, folded_places, overreach, text) = match (self.mode, self.side) {
            (MeshOffsetMode::Offset, MeshOffsetSide::Outward | MeshOffsetSide::Inward) => {
                let signed = if self.side == MeshOffsetSide::Inward {
                    -distance
                } else {
                    distance
                };
                let moved = offset(&mesh, signed);
                // One whole message for each side (mitcad#3148).
                let by = round(distance);
                let text = if self.side == MeshOffsetSide::Inward {
                    format!("Offset {by} mm inward")
                } else {
                    format!("Offset {by} mm outward")
                };
                if moved.trimmed {
                    lines.push(TRIMMED.to_owned());
                }
                if moved.folded == 0
                    && let Some((least, most)) = distance_range(&mesh, &moved.mesh)
                {
                    lines.push(format!(
                        "The surface lies {} to {} mm from the mesh",
                        round(least),
                        round(most)
                    ));
                }
                (
                    moved.mesh,
                    moved.folded,
                    moved.folded_places,
                    moved.overreach,
                    text,
                )
            }
            (MeshOffsetMode::Offset, MeshOffsetSide::Both) => {
                let made = wall(&mesh, -distance, distance, None)?;
                let text = format!(
                    "Offset {} mm both ways: a closed wall {} mm thick",
                    round(distance),
                    round(2.0 * distance)
                );
                if made.trimmed {
                    lines.push(TRIMMED.to_owned());
                }
                (
                    made.mesh,
                    made.folded,
                    made.folded_places,
                    made.overreach,
                    text,
                )
            }
            (MeshOffsetMode::Shell, _) => {
                let (inner, outer) = match self.side {
                    MeshOffsetSide::Outward => (0.0, distance),
                    MeshOffsetSide::Inward => (-distance, 0.0),
                    MeshOffsetSide::Both => (-distance / 2.0, distance / 2.0),
                };
                let openings = match &self.openings {
                    Some(region) => Some(region.picked(ctx, &mesh)?),
                    None => None,
                };
                let made = wall(&mesh, inner, outer, openings.as_deref())?;
                // One whole message for each side, the triangles after a
                // colon; the rims a line of their own, the count a plural
                // template's (mitcad#3077).
                let triangles = made.mesh.triangles.len();
                let thickness = round(distance);
                let text = match self.side {
                    MeshOffsetSide::Outward => format!(
                        "Shelled {thickness} mm outward: a closed wall (triangles: {triangles})"
                    ),
                    MeshOffsetSide::Inward => format!(
                        "Shelled {thickness} mm inward: a closed wall (triangles: {triangles})"
                    ),
                    MeshOffsetSide::Both => format!(
                        "Shelled {thickness} mm both ways: a closed wall (triangles: {triangles})"
                    ),
                };
                if made.trimmed {
                    lines.push(TRIMMED.to_owned());
                }
                let plural_count = made.rims;
                if plural_count == 1 {
                    lines.push("The wall is open at 1 rim".to_owned());
                } else if plural_count > 1 {
                    lines.push(format!("The wall is open at {plural_count} rims"));
                }
                (
                    made.mesh,
                    made.folded,
                    made.folded_places,
                    made.overreach,
                    text,
                )
            }
        };
        // One whole message for each mode (no word put in as a value) and
        // for one and for several, the count a plural template's; the
        // places after a colon (mitcad#3077).
        let by = round(distance);
        if folded > 0 {
            let plural_count = folded;
            let message = match (overreach, self.mode) {
                (Overreach::TurnedOver, MeshOffsetMode::Offset) if folded == 1 => format!(
                    "Offset by {by} mm turns 1 triangle over where the mesh curves tighter than \
                     that; a smaller distance works"
                ),
                (Overreach::TurnedOver, MeshOffsetMode::Offset) => format!(
                    "Offset by {by} mm turns {plural_count} triangles over where the mesh curves \
                     tighter than that; a smaller distance works"
                ),
                (Overreach::TurnedOver, MeshOffsetMode::Shell) if folded == 1 => format!(
                    "Shell by {by} mm turns 1 triangle over where the mesh curves tighter than \
                     that; a smaller thickness works"
                ),
                (Overreach::TurnedOver, MeshOffsetMode::Shell) => format!(
                    "Shell by {by} mm turns {plural_count} triangles over where the mesh curves \
                     tighter than that; a smaller thickness works"
                ),
                (Overreach::TooThin, MeshOffsetMode::Offset) => format!(
                    "Offset by {by} mm is more than the mesh can take: where its sides come \
                     closer than that allows (places: {folded}), the offset surface would split \
                     apart, close a hole or vanish; a smaller distance works"
                ),
                (Overreach::TooThin, MeshOffsetMode::Shell) => format!(
                    "Shell by {by} mm is more than the mesh can take: where its sides come \
                     closer than that allows (places: {folded}), the shell would split apart, \
                     close a hole or vanish; a smaller thickness works"
                ),
            };
            return Err(refusal(message, point_places(&folded_places)));
        }
        let crossed = crossings(&made);
        if crossed.pairs > 0 {
            let plural_count = crossed.pairs;
            return Err(refusal(
                match (self.mode, plural_count == 1) {
                    (MeshOffsetMode::Offset, true) => {
                        "the offset surface would cross itself: 1 pair of its triangles cuts \
                         through each other (where the mesh's sides come closer than the \
                         distance); a smaller one works"
                            .to_owned()
                    }
                    (MeshOffsetMode::Offset, false) => format!(
                        "the offset surface would cross itself: {plural_count} pairs of its \
                         triangles cut through each other (where the mesh's sides come closer \
                         than the distance); a smaller one works"
                    ),
                    (MeshOffsetMode::Shell, true) => {
                        "the shell would cross itself: 1 pair of its triangles cuts through each \
                         other (where the mesh's sides come closer than the thickness); a \
                         smaller one works"
                            .to_owned()
                    }
                    (MeshOffsetMode::Shell, false) => format!(
                        "the shell would cross itself: {plural_count} pairs of its triangles cut \
                         through each other (where the mesh's sides come closer than the \
                         thickness); a smaller one works"
                    ),
                },
                point_places(&crossed.places),
            ));
        }
        ctx.inform(text);
        for line in lines {
            ctx.inform(line);
        }
        let shape = mesh_body(ctx, &made, 0)?;
        let uid = ctx.new_body();
        Ok(one_body(uid, shape))
    }
}

// Align.

/// A point picked on the mesh (`from`) and where it belongs on the target
/// (`to`), in the component's coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshPointPair {
    pub from: [f64; 3],
    pub to: [f64; 3],
}

/// A mesh body moved onto `target` (a mesh body, or a solid or surface
/// body by its faces' triangles) as a new mesh body: by the point pairs
/// (three or more), then by best fit unless `best_fit` is false.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshAlignDef<P = ParamId> {
    pub body: BodyUid,
    pub target: BodyUid,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pairs: Vec<MeshPointPair>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub best_fit: bool,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> MeshAlignDef<P> {
    pub const TYPE: &'static str = "mesh_align";
    pub const BASE_NAME: &'static str = "MeshAlign";

    map_params! {
        MeshAlignDef {
            body: copy,
            target: copy,
            pairs: clone,
            best_fit: copy,
            values: phantom,
        }
    }
}

impl FeatureInfo for MeshAlignDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        references.body(self.target);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.body == self.target {
            return Err(
                "Align moves a mesh onto another body; the target is the mesh itself".to_owned(),
            );
        }
        if !self.pairs.is_empty() && self.pairs.len() < 3 {
            return Err(format!(
                "aligning by points needs three point pairs or more, got {}",
                self.pairs.len()
            ));
        }
        if self.pairs.is_empty() && !self.best_fit {
            return Err("Align needs point pairs, best fit or both".to_owned());
        }
        if self
            .pairs
            .iter()
            .any(|p| p.from.iter().chain(&p.to).any(|x| !x.is_finite()))
        {
            return Err("a point of a pair is not three finite numbers".to_owned());
        }
        ctx.body(self.body)?;
        ctx.body(self.target)
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::uses([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for MeshAlignDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let moving = mesh_of(ctx, self.body, MeshTool::Align)?;
        let target_shape = ctx.body(self.target)?;
        let target = if ctx.is_mesh(&target_shape) {
            mesh_of(ctx, self.target, MeshTool::Align)?
        } else {
            joined(
                &ctx.kernel
                    .triangle_mesh(&target_shape, &FINE)
                    .map_err(|e| format!("the target's faces as triangles: {e}"))?,
            )
        };
        if target.triangles.is_empty() {
            return Err("the target has no faces to align to".to_owned());
        }
        let pairs: Vec<([f64; 3], [f64; 3])> = self.pairs.iter().map(|p| (p.from, p.to)).collect();
        let aligned = align(&moving.vertices, &target, &pairs, self.best_fit)?;
        let moved = TriangleMesh {
            vertices: moving
                .vertices
                .iter()
                .map(|p| aligned.transform.apply(*p))
                .collect(),
            triangles: moving.triangles.clone(),
        };
        if self.best_fit && !aligned.converged {
            // One whole message for one and for several, the count a
            // plural template's (mitcad#3077).
            let plural_count = aligned.iterations;
            ctx.warn(if plural_count == 1 {
                "the best fit stopped after 1 iteration before it settled; the mesh may lie a \
                 little off"
                    .to_owned()
            } else {
                format!(
                    "the best fit stopped after {plural_count} iterations before it settled; the \
                     mesh may lie a little off"
                )
            });
        }
        let middle = |mesh: &TriangleMesh| {
            let n = mesh.vertices.len().max(1) as f64;
            mesh.vertices.iter().fold([0.0; 3], |sum, p| {
                [sum[0] + p[0] / n, sum[1] + p[1] / n, sum[2] + p[2] / n]
            })
        };
        let shift = mitcad_vec3::distance(middle(&moving), middle(&moved));
        ctx.inform(format!(
            "Moved {} mm and turned {}°; the mesh lies within {} mm of the target, {} mm on \
             average (root mean square)",
            round(shift),
            round(aligned.transform.angle().to_degrees()),
            round(aligned.max),
            round(aligned.rms)
        ));
        let shape = mesh_body(ctx, &moved, 0)?;
        let uid = ctx.new_body();
        Ok(one_body(uid, shape))
    }
}

// Plane Cut.

/// Which pieces `mesh_plane_cut` keeps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeshCutKeep {
    #[default]
    Both,
    /// The piece on the side the plane's normal points to.
    Above,
    Below,
}

/// A mesh body cut by `plane` (an origin plane, a construction plane, a
/// planar face) into the piece above it and the piece below, as new mesh
/// bodies (`keep` either or both: above first); the cut closed by a cap
/// unless `cap` is false.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshPlaneCutDef<P = ParamId> {
    pub body: BodyUid,
    pub plane: GeomRef,
    #[serde(default, skip_serializing_if = "is_default")]
    pub keep: MeshCutKeep,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub cap: bool,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> MeshPlaneCutDef<P> {
    pub const TYPE: &'static str = "mesh_plane_cut";
    pub const BASE_NAME: &'static str = "PlaneCut";

    map_params! {
        MeshPlaneCutDef {
            body: copy,
            plane: clone,
            keep: copy,
            cap: copy,
            values: phantom,
        }
    }
}

impl FeatureInfo for MeshPlaneCutDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        self.plane.add_to(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.plane.check(ctx, Want::Plane)?;
        ctx.body(self.body)
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::uses([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for MeshPlaneCutDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let frame = ctx.plane(&self.plane)?;
        let mesh = mesh_of(ctx, self.body, MeshTool::PlaneCut)?;
        let cut = plane_cut(&mesh, frame.origin, frame.normal(), self.cap)?;
        if self.cap && cut.open > 0 {
            // The counts after a colon (mitcad#3148).
            let found = openings(&mesh);
            let holes = found.holes;
            let open = found.open_edges;
            let crowded = found.non_manifold_edges;
            return Err(refusal(
                format!(
                    "the cut runs across an opening of the mesh (holes: {holes}, open edges: \
                     {open}, edges of more than two triangles: {crowded}), so it cannot be \
                     capped; Repair Mesh fills holes, or cut without a cap"
                ),
                notice_places(&found.places),
            ));
        }
        let mut output = FeatureOutput::default();
        // The pieces kept, whether each is the one above, with its volume;
        // one whole message for each side and each choice of pieces, no
        // side's word put in as a value (mitcad#3148).
        let mut kept: Vec<(bool, f64)> = Vec::new();
        for (k, (piece, wanted, above)) in [
            (&cut.above, self.keep != MeshCutKeep::Below, true),
            (&cut.below, self.keep != MeshCutKeep::Above, false),
        ]
        .into_iter()
        .enumerate()
        {
            if !wanted {
                continue;
            }
            if piece.triangles.is_empty() {
                return Err(if above {
                    "no triangle of the mesh lies above the plane; it only touches the plane there"
                } else {
                    "no triangle of the mesh lies below the plane; it only touches the plane there"
                }
                .to_owned());
            }
            let shape = mesh_body(ctx, piece, k as u32)?;
            let uid = ctx.new_body();
            output.changes.push(BodyChange::Set(uid, shape));
            kept.push((above, round(volume(piece))));
        }
        ctx.inform(match (self.cap, kept.as_slice()) {
            (true, [(true, v)]) => {
                format!("Cut the mesh, the cut capped: kept the piece above ({v} mm³)")
            }
            (true, [(false, v)]) => {
                format!("Cut the mesh, the cut capped: kept the piece below ({v} mm³)")
            }
            (true, [(_, a), (_, b)]) => format!(
                "Cut the mesh, the cut capped: kept the pieces above ({a} mm³) and below ({b} \
                 mm³)"
            ),
            (false, [(true, _)]) => "Cut the mesh, the cut left open: kept the piece above".into(),
            (false, [(false, _)]) => "Cut the mesh, the cut left open: kept the piece below".into(),
            (false, [_, _]) => {
                "Cut the mesh, the cut left open: kept the pieces above and below".into()
            }
            _ => "Cut the mesh".into(),
        });
        Ok(output)
    }
}
