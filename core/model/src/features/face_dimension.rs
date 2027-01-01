// SPDX-License-Identifier: MIT
//! Linear Dimension and Radial Dimension of a body's faces (mitcad#7919,
//! GitHub mitcad/Mitcad#2101): a size of the finished body set to the value
//! asked for, without the sketch it came from. A linear dimension holds the
//! distance between two parallel flat faces: the first stays, the second
//! moves along its normal, on the side of the first it is on. The distance
//! may also start at the midpoint of a straight edge or at a vertex of the
//! body (mitcad#8201), square to the face that moves; that point stays. Or
//! it holds the distance from the midpoint of a straight edge to a second
//! straight edge of the same flat face, square to the second edge
//! (mitcad#8107): the midpoint stays, and the flat face beside the second
//! edge moves. A radial dimension holds the radius of a bore or a boss about
//! its own axis.
//!
//! The feature stores the target, not the change: each recompute reads the
//! size the body has there and offsets the face by the difference
//! ([`Kernel::offset_faces_keeping_rounds`]: the neighbouring faces follow
//! along their surfaces, the roundings beside the face stay at their radius,
//! the faces keep their names), then reads the size back from the result. A
//! body that has the size already goes on as it is.

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::geom_ref::{about, placed_at};
use super::mapping::map_params;
use super::move_face::{LEVEL, parallel};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::datum::{CurveGeometry, Vec3};
use crate::ids::BodyUid;
use crate::kernel::{Cylinder, Kernel, Plane};
use crate::notice::{NoticePlace, about_place};
use crate::parameters::ParamId;
use crate::topo::{EdgeName, FaceName, VertexName};
use mitcad_vec3::{add, cross, dot, norm, scale, sub, unit};

/// Holds the distance between two parallel flat faces of one body
/// (`fixed`, `moved`), from an edge's midpoint or a vertex to a flat face
/// (`fixed_edge` or `fixed_vertex`, `moved`), or from an edge's midpoint to a
/// second edge of the same flat face (`fixed_edge`, `moved_edge`): one of
/// these pairs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinearDimensionDef<P = ParamId> {
    pub body: BodyUid,
    /// The face the distance is measured from; it stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<FaceName>,
    /// The face that moves to the distance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<FaceName>,
    /// The straight edge from whose midpoint the distance is measured; the
    /// midpoint stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_edge: Option<EdgeName>,
    /// The vertex the distance is measured from; it stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_vertex: Option<VertexName>,
    /// The straight edge that moves to the distance, with the flat face
    /// beside the one both edges bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_edge: Option<EdgeName>,
    /// Across the faces, from the point square to the face, or from the
    /// midpoint square to the second edge; more than 0.
    pub distance: P,
}

/// Holds the radius of a cylindrical face, a bore's or a boss's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadialDimensionDef<P = ParamId> {
    pub body: BodyUid,
    pub face: FaceName,
    /// More than 0.
    pub radius: P,
}

/// How far the size read back from the result may be off the one asked for
/// (mm): what the offset of an imported body's faces leaves.
const REACHED: f64 = 1e-5;

const NOT_FLAT: &str = "a selected face is not flat: select two parallel flat faces of one body";
const NOT_PARALLEL: &str = "the two faces are not parallel: select two parallel flat faces";
const IN_ONE_PLANE: &str =
    "the two faces lie in one plane: select two parallel faces with a distance between them";
const SAME_FACE: &str = "the same face is selected twice: select two parallel flat faces";
const NOT_ONE_PAIR: &str = "select a flat face, a straight edge or a vertex to measure from and a \
     flat face of the same body to move, or two straight edges of one flat face";
const MOVED_NOT_FLAT: &str = "the face to move is not flat: select a flat face";
const POINT_IN_PLANE: &str = "the point to measure from lies in the plane of the face to move: \
     select a face with a distance to it";
const VERTEX_MOVES: &str = "the vertex moves with this distance, so it cannot be measured from: \
     select a vertex away from the face that moves and the roundings beside it";
const FACE_NOT_REACHED: &str = "the face cannot be set to this distance: the faces around it do \
     not let it move there";
const SAME_EDGE: &str =
    "the same edge is selected twice: select two straight edges of the same flat face";
const NOT_STRAIGHT: &str =
    "a selected edge is not straight: select two straight edges of the same flat face";
const NOT_ONE_FACE: &str = "the two edges do not belong to one flat face: select two straight \
     edges of the same flat face";
const IN_ONE_LINE: &str = "the first edge's midpoint is in line with the second edge: select two \
     edges with a distance between them";
const SIDE_NOT_FLAT: &str = "the face beside the second edge is not flat, so it cannot be moved \
     to a distance: select an edge between two flat faces";
const MIDPOINT_MOVES: &str = "the first edge changes its length with this distance, so its \
     midpoint does not stay: select an edge that does not touch the face that moves";
const EDGE_NOT_REACHED: &str = "the second edge cannot be set to this distance: the faces around \
     it do not let it move there";
const NOT_ROUND: &str = "the face is not cylindrical: select the wall of a round bore or boss";
const DISTANCE_NOT_REACHED: &str = "the faces cannot be set to this distance: the faces around \
     them do not let the second one move there";
const RADIUS_NOT_REACHED: &str = "the face cannot be set to this radius: the faces around it do \
     not let it grow or shrink that far";

/// The refusal of `offset_faces_keeping_rounds`
/// (`geometry/src/offset_carried.cpp`) as a person reads it, listed as a
/// whole message so that it is a template of the model's messages, as
/// Offset Face's ([`super::offset_face::GEOMETRY_REFUSALS`], which has those
/// of the offset itself). A test checks that the geometry still says it.
pub const GEOMETRY_REFUSALS: [&str; 1] = [
    "the round face runs smoothly into the faces along its sides, as a rounding or the end of a slot does, so its radius cannot change about its axis without moving them: set the radius of a rounding with Fillet Radius or in its own feature, a slot in its sketch",
];

impl<P> LinearDimensionDef<P> {
    pub const TYPE: &'static str = "linear_dimension";
    pub const BASE_NAME: &'static str = "LinearDimension";

    map_params! {
        LinearDimensionDef {
            body: copy,
            fixed: clone,
            moved: clone,
            fixed_edge: clone,
            fixed_vertex: clone,
            moved_edge: clone,
            distance: param,
        }
    }

    /// What the distance is between; an error for none or parts of several.
    fn pair(&self) -> Result<Pair<'_>, String> {
        match (
            (&self.fixed, &self.fixed_edge, &self.fixed_vertex),
            (&self.moved, &self.moved_edge),
        ) {
            ((Some(fixed), None, None), (Some(moved), None)) => Ok(Pair::Faces(fixed, moved)),
            ((None, Some(fixed), None), (Some(moved), None)) => {
                Ok(Pair::PointToFace(Stays::Midpoint(fixed.clone()), moved))
            }
            ((None, None, Some(fixed)), (Some(moved), None)) => {
                Ok(Pair::PointToFace(Stays::Vertex(fixed.clone()), moved))
            }
            ((None, Some(fixed), None), (None, Some(moved))) => Ok(Pair::Edges(fixed, moved)),
            _ => Err(NOT_ONE_PAIR.to_owned()),
        }
    }
}

/// The two references of a linear dimension: what stays, what moves.
enum Pair<'a> {
    Faces(&'a FaceName, &'a FaceName),
    PointToFace(Stays, &'a FaceName),
    Edges(&'a EdgeName, &'a EdgeName),
}

/// The point a distance to a flat face is measured from (mitcad#8201): a
/// straight edge's midpoint or a vertex.
enum Stays {
    Midpoint(EdgeName),
    Vertex(VertexName),
}

impl Stays {
    /// This point by the names the shape has it under now, as every
    /// reference is found again after a change before the feature.
    fn found_on<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        body: BodyUid,
        shape: &K::Shape,
    ) -> Result<Self, String> {
        match self {
            Self::Midpoint(edge) => ctx
                .require_edges(body, shape, std::slice::from_ref(edge))?
                .into_iter()
                .next()
                .map(Self::Midpoint)
                .ok_or_else(|| NOT_ONE_PAIR.to_owned()),
            Self::Vertex(vertex) => ctx.vertex_on((body, shape), vertex).map(Self::Vertex),
        }
    }

    /// Where it is on a shape.
    fn point<K: Kernel>(
        &self,
        kernel: &K,
        shape: &K::Shape,
        body: BodyUid,
    ) -> Result<Vec3, String> {
        match self {
            Self::Midpoint(edge) => ends_on(kernel, shape, edge, body).map(midpoint),
            Self::Vertex(vertex) => kernel
                .vertex_point(shape, vertex)
                .map_err(|e| about(NoticePlace::vertex(vertex.to_string()), body, &e)),
        }
    }

    /// Why a distance that moves the point itself is refused.
    fn moves(&self, body: BodyUid) -> String {
        match self {
            Self::Midpoint(edge) => at_edge(edge, body, MIDPOINT_MOVES),
            Self::Vertex(vertex) => placed_at(
                NoticePlace::vertex(vertex.to_string()),
                body,
                VERTEX_MOVES,
                format!("vertex {vertex}: {VERTEX_MOVES}"),
            ),
        }
    }
}

impl<P> RadialDimensionDef<P> {
    pub const TYPE: &'static str = "radial_dimension";
    pub const BASE_NAME: &'static str = "RadialDimension";

    map_params! {
        RadialDimensionDef {
            body: copy,
            face: clone,
            radius: param,
        }
    }
}

impl FeatureInfo for LinearDimensionDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, self.fixed.iter().chain(&self.moved));
        references.edges(self.fixed_edge.iter().chain(&self.moved_edge));
        for face in self.fixed_vertex.iter().flat_map(|v| v.faces()) {
            references.features.extend(face.features());
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        match self.pair()? {
            Pair::Faces(fixed, moved) => {
                if fixed == moved {
                    return Err(at(moved, self.body, SAME_FACE));
                }
                check_faces(
                    ctx,
                    &[fixed.clone(), moved.clone()],
                    "faces to set the distance of",
                )
            }
            Pair::PointToFace(stays, moved) => {
                match &stays {
                    Stays::Midpoint(edge) => ctx.edges(std::slice::from_ref(edge))?,
                    Stays::Vertex(vertex) => {
                        for feature in vertex.faces().iter().flat_map(FaceName::features) {
                            ctx.feature(feature).map_err(|e| {
                                about_place(NoticePlace::vertex(vertex.to_string()), &e)
                            })?;
                        }
                    }
                }
                check_faces(ctx, std::slice::from_ref(moved), "face to move")
            }
            Pair::Edges(fixed, moved) => {
                if fixed == moved {
                    return Err(at_edge(moved, self.body, SAME_EDGE));
                }
                ctx.edges(&[fixed.clone(), moved.clone()])
            }
        }
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if value(self.distance) > 0.0 {
            Ok(())
        } else if self.moved_edge.is_some() {
            Err("the distance to the edge must be greater than zero".to_owned())
        } else if self.fixed.is_some() {
            Err("the distance between the faces must be greater than zero".to_owned())
        } else {
            Err("the distance to the face must be greater than zero".to_owned())
        }
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl FeatureInfo for RadialDimensionDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, [&self.face]);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(
            ctx,
            std::slice::from_ref(&self.face),
            "face to set the radius of",
        )
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if value(self.radius) > 0.0 {
            Ok(())
        } else {
            Err("the radius must be greater than zero".to_owned())
        }
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

/// `said` about `face` of `body`, which the view paints; agents read its
/// name.
fn at(face: &FaceName, body: BodyUid, said: &str) -> String {
    placed_at(
        NoticePlace::face(face.to_string()),
        body,
        said,
        format!("face {face}: {said}"),
    )
}

/// [`at`] for an edge.
fn at_edge(edge: &EdgeName, body: BodyUid, said: &str) -> String {
    placed_at(
        NoticePlace::edge(edge.to_string()),
        body,
        said,
        format!("edge {edge}: {said}"),
    )
}

/// Where the second face's plane lies from the first one's along its own
/// normal (below 0: behind it). None for planes that are not parallel.
fn spacing(fixed: &Plane, moved: &Plane) -> Option<f64> {
    let normal = unit(moved.normal)?;
    parallel(fixed.normal, normal).then(|| dot(sub(moved.origin, fixed.origin), normal))
}

/// [`spacing`] of two faces of a shape; None too for a face that is gone or
/// not flat there.
fn spacing_on<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    fixed: &FaceName,
    moved: &FaceName,
) -> Option<f64> {
    let from = kernel.face_plane(shape, fixed).ok()?;
    let to = kernel.face_plane(shape, moved).ok()?;
    spacing(&from, &to)
}

/// The ends of a straight edge of a shape.
fn ends_on<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edge: &EdgeName,
    body: BodyUid,
) -> Result<[Vec3; 2], String> {
    match kernel.edge_geometry(shape, edge) {
        Ok(CurveGeometry::Line { start, end }) => Ok([start, end]),
        Ok(_) => Err(at_edge(edge, body, NOT_STRAIGHT)),
        Err(e) => Err(about(NoticePlace::edge(edge.to_string()), body, &e)),
    }
}

fn midpoint([start, end]: [Vec3; 2]) -> Vec3 {
    scale(add(start, end), 0.5)
}

/// The way from `point` to the line through the ends, square to the line.
/// None for ends in one place.
fn across(point: Vec3, [start, end]: [Vec3; 2]) -> Option<Vec3> {
    let along = unit(sub(end, start))?;
    let to = sub(start, point);
    Some(sub(to, scale(along, dot(to, along))))
}

/// The face that moves with the second edge: the one on its other side from
/// the flat face that both edges bound, in whose plane `way` lies (from the
/// first edge's midpoint to the second edge). The names of the edges tell
/// their faces. None for edges that share no such flat face.
fn face_beside<'a, K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    fixed: &EdgeName,
    moved: &'a EdgeName,
    way: Vec3,
) -> Option<&'a FaceName> {
    let [a, b] = moved.faces();
    [(a, b), (b, a)]
        .into_iter()
        .find(|(shared, side)| {
            shared != side
                && fixed.faces().contains(shared)
                && kernel
                    .face_plane(shape, shared)
                    .ok()
                    .and_then(|plane| unit(plane.normal))
                    .is_some_and(|normal| dot(way, normal).abs() <= REACHED)
        })
        .map(|(_, side)| side)
}

/// Whether two cylinders have one axis, whichever way it points.
fn same_axis(a: &Cylinder, b: &Cylinder) -> bool {
    let between = sub(b.axis.origin, a.axis.origin);
    unit(a.axis.direction).is_some_and(|along| {
        parallel(along, b.axis.direction) && norm(cross(between, along)) <= REACHED
    })
}

fn output<S>(body: BodyUid, shape: S) -> FeatureOutput<S> {
    FeatureOutput {
        changes: vec![BodyChange::Set(body, shape)],
        ..FeatureOutput::default()
    }
}

impl<K: Kernel> Evaluate<K> for LinearDimensionDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let target = ctx.positive(self.distance)?;
        let shape = ctx.surface_body(self.body)?;
        let result = match self.pair()? {
            Pair::Faces(fixed, moved) => {
                faces_at_distance(ctx, self.body, shape, (fixed, moved), target)?
            }
            Pair::PointToFace(stays, moved) => {
                face_at_distance(ctx, self.body, shape, (&stays, moved), target)?
            }
            Pair::Edges(fixed, moved) => {
                edge_at_distance(ctx, self.body, shape, (fixed, moved), target)?
            }
        };
        Ok(output(self.body, result))
    }
}

/// The body with the second face `target` from the first.
fn faces_at_distance<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: K::Shape,
    (fixed, moved): (&FaceName, &FaceName),
    target: f64,
) -> Result<K::Shape, String> {
    let faces = require_faces(ctx, body, &shape, &[fixed.clone(), moved.clone()])?;
    let [fixed, moved] = faces.as_slice() else {
        return Err(SAME_FACE.to_owned());
    };
    let plane = |face: &FaceName| {
        ctx.kernel
            .face_plane(&shape, face)
            .map_err(|_| at(face, body, NOT_FLAT))
    };
    let (from, to) = (plane(fixed)?, plane(moved)?);
    let level = spacing(&from, &to).ok_or_else(|| at(moved, body, NOT_PARALLEL))?;
    if level.abs() <= LEVEL {
        return Err(at(moved, body, IN_ONE_PLANE));
    }
    // Along the moved face's normal, out of the material: away from the
    // first face where it lies in front of it, towards it behind it.
    let change = level.signum() * (target - level.abs());
    if change.abs() <= LEVEL {
        return Ok(shape);
    }
    let result = ctx
        .kernel
        .offset_faces_keeping_rounds(ctx.uid, &shape, std::slice::from_ref(moved), change)
        .map_err(kernel_error)?;
    let reached = spacing_on(ctx.kernel, &result, fixed, moved)
        .is_some_and(|now| (now - level.signum() * target).abs() <= REACHED);
    if !reached {
        return Err(at(moved, body, DISTANCE_NOT_REACHED));
    }
    Ok(result)
}

/// The body with the flat face `target` from the point (mitcad#8201), along
/// the face's normal and on the side of the point it is on. A result where
/// the point is elsewhere or the distance another is refused.
fn face_at_distance<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: K::Shape,
    (stays, moved): (&Stays, &FaceName),
    target: f64,
) -> Result<K::Shape, String> {
    let faces = require_faces(ctx, body, &shape, std::slice::from_ref(moved))?;
    let [moved] = faces.as_slice() else {
        return Err(NOT_ONE_PAIR.to_owned());
    };
    let stays = stays.found_on(ctx, body, &shape)?;
    let from = stays.point(ctx.kernel, &shape, body)?;
    let level_on = |shape: &K::Shape| {
        let plane = ctx.kernel.face_plane(shape, moved).ok()?;
        Some(dot(sub(plane.origin, from), unit(plane.normal)?))
    };
    let level = level_on(&shape).ok_or_else(|| at(moved, body, MOVED_NOT_FLAT))?;
    if level.abs() <= LEVEL {
        return Err(at(moved, body, POINT_IN_PLANE));
    }
    // Along the face's normal, as between two faces.
    let change = level.signum() * (target - level.abs());
    if change.abs() <= LEVEL {
        return Ok(shape);
    }
    let result = ctx
        .kernel
        .offset_faces_keeping_rounds(ctx.uid, &shape, std::slice::from_ref(moved), change)
        .map_err(kernel_error)?;
    let now = stays.point(ctx.kernel, &result, body).ok();
    if now.is_some_and(|now| norm(sub(now, from)) > REACHED) {
        return Err(stays.moves(body));
    }
    let reached = now.is_some()
        && level_on(&result).is_some_and(|now| (now - level.signum() * target).abs() <= REACHED);
    if !reached {
        return Err(at(moved, body, FACE_NOT_REACHED));
    }
    Ok(result)
}

/// The body with the second edge `target` from the first one's midpoint
/// (mitcad#8107), measured square to the second edge in the flat face that
/// both bound: the flat face on the other side of the second edge moves, and
/// the edge stays on its side of the midpoint. A result where the midpoint
/// is elsewhere or the distance another is refused.
fn edge_at_distance<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: K::Shape,
    (fixed, moved): (&EdgeName, &EdgeName),
    target: f64,
) -> Result<K::Shape, String> {
    let edges = ctx.require_edges(body, &shape, &[fixed.clone(), moved.clone()])?;
    let [fixed, moved] = edges.as_slice() else {
        return Err(SAME_EDGE.to_owned());
    };
    if fixed == moved {
        return Err(at_edge(moved, body, SAME_EDGE));
    }
    let from = midpoint(ends_on(ctx.kernel, &shape, fixed, body)?);
    let way = across(from, ends_on(ctx.kernel, &shape, moved, body)?)
        .ok_or_else(|| at_edge(moved, body, NOT_STRAIGHT))?;
    let side = face_beside(ctx.kernel, &shape, fixed, moved, way)
        .ok_or_else(|| at_edge(moved, body, NOT_ONE_FACE))?;
    let level = norm(way);
    let towards = unit(way)
        .filter(|_| level > LEVEL)
        .ok_or_else(|| at_edge(moved, body, IN_ONE_LINE))?;
    let outward = ctx
        .kernel
        .face_plane(&shape, side)
        .ok()
        .and_then(|plane| unit(plane.normal))
        .ok_or_else(|| at(side, body, SIDE_NOT_FLAT))?;
    if (target - level).abs() <= LEVEL {
        return Ok(shape);
    }
    // The edge moves by the difference in the flat face; the face beside it,
    // which may lean, by that much of it along its own normal.
    let lean = dot(towards, outward);
    if lean.abs() <= LEVEL {
        return Err(at_edge(moved, body, EDGE_NOT_REACHED));
    }
    let change = (target - level) * lean;
    let result = ctx
        .kernel
        .offset_faces_keeping_rounds(ctx.uid, &shape, std::slice::from_ref(side), change)
        .map_err(kernel_error)?;
    let now = |edge: &EdgeName| ends_on(ctx.kernel, &result, edge, body).ok();
    if now(fixed).is_some_and(|ends| norm(sub(midpoint(ends), from)) > REACHED) {
        return Err(at_edge(fixed, body, MIDPOINT_MOVES));
    }
    let reached = now(fixed).is_some()
        && now(moved)
            .and_then(|ends| across(from, ends))
            .is_some_and(|way| norm(sub(way, scale(towards, target))) <= REACHED);
    if !reached {
        return Err(at_edge(moved, body, EDGE_NOT_REACHED));
    }
    Ok(result)
}

impl<K: Kernel> Evaluate<K> for RadialDimensionDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let target = ctx.positive(self.radius)?;
        let shape = ctx.surface_body(self.body)?;
        let faces = require_faces(ctx, self.body, &shape, std::slice::from_ref(&self.face))?;
        let [face] = faces.as_slice() else {
            return Err(NOT_ROUND.to_owned());
        };
        let before = ctx
            .kernel
            .face_cylinder(&shape, face)
            .map_err(|_| at(face, self.body, NOT_ROUND))?;
        // Out of the material: a boss grows, a bore's wall moves towards its
        // axis.
        let growth = target - before.radius;
        let change = if before.internal { -growth } else { growth };
        if change.abs() <= LEVEL {
            return Ok(output(self.body, shape));
        }
        let result = ctx
            .kernel
            .offset_faces_keeping_rounds(ctx.uid, &shape, &faces, change)
            .map_err(kernel_error)?;
        let reached = ctx
            .kernel
            .face_cylinder(&result, face)
            .is_ok_and(|now| (now.radius - target).abs() <= REACHED && same_axis(&before, &now));
        if !reached {
            return Err(at(face, self.body, RADIUS_NOT_REACHED));
        }
        Ok(output(self.body, result))
    }
}

#[cfg(test)]
mod tests {
    use super::GEOMETRY_REFUSALS;
    use crate::test_support::joined_literals;

    /// The refusal listed is still the geometry's (mitcad#7919).
    #[test]
    fn the_listed_refusals_are_the_geometrys() {
        let source = joined_literals(include_str!("../../../../geometry/src/offset_carried.cpp"));
        for refusal in GEOMETRY_REFUSALS {
            assert!(
                source.contains(refusal),
                "the geometry no longer says \"{refusal}\""
            );
        }
    }
}
