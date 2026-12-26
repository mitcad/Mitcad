// SPDX-License-Identifier: MIT
//! Construction points (also those of imported .f3d designs): vertices,
//! intersections and centres. Lines are extended to intersect; lines that
//! pass each other without meeting are an error (what imported designs
//! expect there is experiment K69). Also points offset along the normal
//! from a plane or a face, their base placed as a hole's, and points at
//! coordinates in a frame (mitcad#3953).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{GeomRef, PathRef, Want, along_slot, distinct, finite};
use crate::datum::{
    CurveGeometry, Datum, DatumAxis, DatumPlane, DatumPoint, OriginDatum, PathParameter,
    SurfaceGeometry, Vec3,
};
use crate::exchange::BodyKind;
use crate::features::geom_ref::Resolver;
use crate::features::place_at::{Form, PlaceAt};
use crate::features::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use mitcad_model_base::internal::datum::{ANGULAR, LINEAR};
use mitcad_vec3::{add, norm, scale, sub, unit};
use mitcad_vec3::{cross, dot};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstructionPointDef<P = ParamId> {
    pub definition: PointDefinition<P>,
    /// Bodies of other components that the definition's faces, edges and
    /// vertices are on (mitcad#1029, as a construction plane's `links`):
    /// each is read in its component and moved into the point's
    /// coordinates by the placements at its point of the timeline.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    /// Construction planes, axes and points (mitcad#1035) and sketches
    /// (mitcad#1039) of other components that the definition names, as a
    /// construction plane's `datum_links`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub datum_links: BTreeMap<FeatureUid, OccurrenceLink>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PointDefinition<P = ParamId> {
    /// Point at Vertex (or at another point).
    Point { point: GeomRef },
    /// Point Through Two Edges: where two lines meet.
    TwoEdges { line1: GeomRef, line2: GeomRef },
    /// Point Through Three Planes.
    ThreePlanes {
        plane1: GeomRef,
        plane2: GeomRef,
        plane3: GeomRef,
    },
    /// Point at Center of Circle/Sphere/Torus: a circular edge, or a
    /// spherical or toroidal face.
    Center { entity: GeomRef },
    /// Point at Edge and Plane: where a line meets a plane.
    EdgeAndPlane { line: GeomRef, plane: GeomRef },
    /// Point Along Path: at a fraction of the path's length, or a length
    /// (mm) from its start with `physical`.
    AlongPath {
        path: PathRef,
        distance: P,
        #[serde(default, skip_serializing_if = "is_false")]
        physical: bool,
    },
    /// A fixed point (the non-parametric points of .f3d designs, the importer's
    /// fallback).
    Fixed { point: Vec3 },
    /// Point Offset from Plane or Face (mitcad#3953): a base point on an
    /// origin plane, a construction plane or a face, moved `offset` (mm,
    /// either sign) along the normal there. On a plane or a planar face the
    /// base is placed as a hole's By Pick places a hole: `at`, a
    /// placement's face form (`face` at `offset1` and `offset2` from the
    /// lines `edge1` and `edge2`, an origin plane from its own axes; its
    /// `flip` turns the normal round, its `align` turns nothing on a point,
    /// and it takes no `offset` of its own). On a curved face (or any face
    /// or plane) the base is the point of `face` nearest to `near`, the
    /// point picked in the feature's component's coordinates, and the
    /// normal the face's there. Exactly one of `at` and `face` with `near`.
    FaceOffset {
        // (A function of its own: `default` alone would ask P for Default.)
        #[serde(default = "no_place", skip_serializing_if = "Option::is_none")]
        at: Option<Box<PlaceAt<P>>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        face: Option<GeomRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        near: Option<Vec3>,
        offset: P,
    },
    /// Points from Coordinates (mitcad#3953): `x`, `y` and `z` (mm) along
    /// the axes of `frame` from its origin. `frame` is the component's
    /// origin (`"origin"`: its own axes) or a frame of a plane datum: a
    /// Coordinate System, a joint origin, an origin or construction plane
    /// or a planar face (its origin, its x and y axes, its normal as z).
    Coordinates { frame: GeomRef, x: P, y: P, z: P },
    /// Point at the Average of Points (mitcad#3969): the centroid of two or
    /// more points (vertices, sketch points, construction points, fixed
    /// points), whatever their order, found again on every recompute.
    Average { points: Vec<GeomRef> },
    /// Point at Body Center of Mass (mitcad#4148): the volume centroid of
    /// one solid body at uniform density (its material is not used), found
    /// again on every recompute, so it follows the body's edits and moves;
    /// a body of another component through `links`.
    BodyCenter { body: GeomRef },
}

fn no_place<P>() -> Option<Box<PlaceAt<P>>> {
    None
}

/// The forms a point offset from a plane or face takes.
const FACE_OFFSET_FORMS: &str = "a point offset from a plane or face takes either at (on a plane or a planar face) or face with near (on any face)";

/// Whether a frame reference is the component's origin point.
fn origin_frame(frame: &GeomRef) -> bool {
    matches!(frame, GeomRef::Origin(OriginDatum::Origin))
}

impl<P> ConstructionPointDef<P> {
    pub const TYPE: &'static str = "construction_point";
    pub const BASE_NAME: &'static str = "Point";

    pub fn new(definition: PointDefinition<P>) -> Self {
        Self {
            definition,
            links: BTreeMap::new(),
            datum_links: BTreeMap::new(),
        }
    }

    // Written by hand: the definition maps by its kind (`definition.distance`,
    // `definition.fraction`).
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<ConstructionPointDef<Q>, E> {
        use PointDefinition as D;
        let definition = match &self.definition {
            D::Point { point } => D::Point {
                point: point.clone(),
            },
            D::TwoEdges { line1, line2 } => D::TwoEdges {
                line1: line1.clone(),
                line2: line2.clone(),
            },
            D::ThreePlanes {
                plane1,
                plane2,
                plane3,
            } => D::ThreePlanes {
                plane1: plane1.clone(),
                plane2: plane2.clone(),
                plane3: plane3.clone(),
            },
            D::Center { entity } => D::Center {
                entity: entity.clone(),
            },
            D::EdgeAndPlane { line, plane } => D::EdgeAndPlane {
                line: line.clone(),
                plane: plane.clone(),
            },
            D::AlongPath {
                path,
                distance,
                physical,
            } => D::AlongPath {
                path: path.clone(),
                // A fraction of the path is unitless (mitcad#662).
                distance: f(along_slot(*physical), distance)?,
                physical: *physical,
            },
            D::Fixed { point } => D::Fixed { point: *point },
            D::FaceOffset {
                at,
                face,
                near,
                offset,
            } => D::FaceOffset {
                at: at
                    .as_deref()
                    .map(|at| at.map_params("definition.at.", &mut *f).map(Box::new))
                    .transpose()?,
                face: face.clone(),
                near: *near,
                offset: f("definition.offset", offset)?,
            },
            D::Coordinates { frame, x, y, z } => D::Coordinates {
                frame: frame.clone(),
                x: f("definition.x", x)?,
                y: f("definition.y", y)?,
                z: f("definition.z", z)?,
            },
            D::Average { points } => D::Average {
                points: points.clone(),
            },
            D::BodyCenter { body } => D::BodyCenter { body: body.clone() },
        };
        Ok(ConstructionPointDef {
            definition,
            links: self.links.clone(),
            datum_links: self.datum_links.clone(),
        })
    }

    fn inputs(&self) -> Vec<(&GeomRef, Want)> {
        use PointDefinition as D;
        match &self.definition {
            D::Point { point } => vec![(point, Want::Point)],
            D::TwoEdges { line1, line2 } => vec![(line1, Want::Line), (line2, Want::Line)],
            D::ThreePlanes {
                plane1,
                plane2,
                plane3,
            } => vec![
                (plane1, Want::Plane),
                (plane2, Want::Plane),
                (plane3, Want::Plane),
            ],
            D::Center { entity } => vec![(entity, Want::EdgeOrFace)],
            D::EdgeAndPlane { line, plane } => vec![(line, Want::Line), (plane, Want::Plane)],
            // A placement's references are its own (`PlaceAt::check`).
            D::FaceOffset { face, .. } => {
                face.iter().map(|face| (face, Want::FaceOrPlane)).collect()
            }
            D::Coordinates { frame, .. } if origin_frame(frame) => Vec::new(),
            D::Coordinates { frame, .. } => vec![(frame, Want::Plane)],
            D::AlongPath { .. } | D::Fixed { .. } => Vec::new(),
            D::Average { points } => points.iter().map(|p| (p, Want::Point)).collect(),
            D::BodyCenter { body } => vec![(body, Want::Body)],
        }
    }
}

impl ConstructionPointDef {
    /// Checks a point offset from a plane or face: one form, its
    /// placement's references and its picked point.
    fn check_face_offset(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        let PointDefinition::FaceOffset { at, face, near, .. } = &self.definition else {
            return Ok(());
        };
        match (at, face, near) {
            (Some(at), None, None) => {
                if !matches!(at.form()?, Form::Face(_)) {
                    return Err(
                        "the base of a point offset from a plane is a point on a plane or a planar face"
                            .to_owned(),
                    );
                }
                if at.offset.is_some() {
                    return Err(
                        "the point's distance from the plane is its own offset, not the placement's"
                            .to_owned(),
                    );
                }
                at.check(ctx)
            }
            (None, Some(_), Some(near)) if near.iter().all(|v| v.is_finite()) => Ok(()),
            (None, Some(_), Some(_)) => Err("the picked point must be finite".to_owned()),
            _ => Err(FACE_OFFSET_FORMS.to_owned()),
        }
    }
}

impl FeatureInfo for ConstructionPointDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for (reference, _) in self.inputs() {
            reference.add_to(&mut references);
        }
        if let PointDefinition::AlongPath { path, .. } = &self.definition {
            path.add_to(&mut references);
        }
        if let PointDefinition::FaceOffset { at: Some(at), .. } = &self.definition {
            at.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        let inputs = self.inputs();
        for (reference, want) in &inputs {
            reference.check(ctx, *want)?;
        }
        distinct(&inputs.iter().map(|(r, _)| *r).collect::<Vec<_>>())?;
        if let PointDefinition::AlongPath { path, .. } = &self.definition {
            path.check(ctx)?;
        }
        if let PointDefinition::Fixed { point } = &self.definition
            && !point.iter().all(|v| v.is_finite())
        {
            return Err("the point's coordinates must be finite".to_owned());
        }
        if let PointDefinition::Average { points } = &self.definition
            && points.len() < 2
        {
            return Err("a point at the average of points needs two or more points".to_owned());
        }
        self.check_face_offset(ctx)
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: a datum, made again.
        false
    }
}

impl<K: Kernel> Evaluate<K> for ConstructionPointDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        use PointDefinition as D;
        ctx.geom_links.clone_from(&self.links);
        ctx.datum_links.clone_from(&self.datum_links);
        // Point Along Path's path ends and where the point stands on it
        // (mitcad#4639), as Plane Along Path reports them.
        let mut limits = None;
        let point = match &self.definition {
            D::Point { point } => ctx.point(point)?,
            D::TwoEdges { line1, line2 } => meet(&ctx.axis(line1)?, &ctx.axis(line2)?)?,
            D::ThreePlanes {
                plane1,
                plane2,
                plane3,
            } => common_point(
                &ctx.plane(plane1)?,
                &ctx.plane(plane2)?,
                &ctx.plane(plane3)?,
            )?,
            D::Center { entity } => match entity {
                GeomRef::Edge { .. } => match ctx.curve(entity)? {
                    CurveGeometry::Circle { center, .. } => center,
                    other => {
                        return Err(format!(
                            "{entity} is not a circle or an arc ({})",
                            other.kind()
                        ));
                    }
                },
                _ => match ctx.surface(entity)? {
                    SurfaceGeometry::Sphere { center, .. }
                    | SurfaceGeometry::Torus { center, .. } => center,
                    other => {
                        return Err(format!(
                            "{entity} is not a sphere or a torus ({})",
                            other.kind()
                        ));
                    }
                },
            },
            D::EdgeAndPlane { line, plane } => crossing(&ctx.axis(line)?, &ctx.plane(plane)?)?,
            D::AlongPath {
                path,
                distance,
                physical,
            } => {
                let value = ctx.param(*distance)?;
                let at = if *physical {
                    PathParameter::Length(value)
                } else {
                    PathParameter::Fraction(value)
                };
                let on = ctx.path_point(path, at)?;
                // For the Distance arrow and the path's end markers only
                // (mitcad#4639): a path whose limits cannot be told still
                // gives its point.
                limits = super::plane::path_limits(ctx, path)
                    .ok()
                    .map(|limits| limits.standing_at(value, *physical, on.tangent));
                on.point
            }
            D::Fixed { point } => *point,
            D::FaceOffset {
                at,
                face,
                near,
                offset,
            } => {
                let offset = ctx.param(*offset)?;
                let (base, normal) = match (at, face, near) {
                    // As a hole's By Pick places a hole (`place_at.rs`).
                    (Some(at), None, None) => {
                        let placed = ctx.place_def(at)?;
                        (placed.frame.origin, placed.frame.normal())
                    }
                    // The face's own normal where the pick is (on a curved
                    // face the local one).
                    (None, Some(face), Some(near)) => {
                        let found = ctx.face_point(face, *near)?;
                        (found.point, found.normal)
                    }
                    _ => return Err(FACE_OFFSET_FORMS.to_owned()),
                };
                let normal =
                    unit(normal).ok_or("the face has no normal where the point is placed")?;
                add(base, scale(normal, offset))
            }
            D::Coordinates { frame, x, y, z } => {
                let along = [ctx.param(*x)?, ctx.param(*y)?, ctx.param(*z)?];
                let plane = if origin_frame(frame) {
                    DatumPlane {
                        origin: [0.0; 3],
                        x_axis: [1.0, 0.0, 0.0],
                        y_axis: [0.0, 1.0, 0.0],
                    }
                } else {
                    ctx.plane(frame)?
                };
                in_frame(&plane, along)
            }
            D::Average { points } => {
                let mut sum = [0.0; 3];
                for p in points {
                    sum = add(sum, ctx.point(p)?);
                }
                // Checked: two or more.
                scale(sum, 1.0 / points.len().max(1) as f64)
            }
            D::BodyCenter { body } => body_center(ctx, body)?,
        };
        Ok(FeatureOutput {
            datum: Some(finite(Datum::Point(DatumPoint { point }))?),
            extras: Extras {
                path_limits: limits,
                ..Extras::default()
            },
            ..FeatureOutput::default()
        })
    }
}

/// What a point at a body's center of mass says of a body without volume
/// (mitcad#4148).
const NO_VOLUME: &str =
    "a point at a body's center of mass needs a solid body; the body picked has no volume";

/// The volume centroid of a body at uniform density (mitcad#4148): the body
/// as the feature reads it (one of another component moved into the
/// feature's coordinates by its link). A surface or mesh body, or one
/// without volume, is refused.
fn body_center<K: Kernel>(ctx: &mut EvalContext<'_, K>, body: &GeomRef) -> Result<Vec3, String> {
    // Checked: a body reference.
    let GeomRef::Body(uid) = body else {
        return Err("a point at a body's center of mass needs a solid body".to_owned());
    };
    let shape = Resolver::shape(ctx, *uid)?;
    match ctx.kernel.body_kind(&shape) {
        Ok(BodyKind::Sheet) => {
            return Err("a point at a body's center of mass needs a solid body; the body picked is a surface body".to_owned());
        }
        Ok(BodyKind::Mesh) => {
            return Err("a point at a body's center of mass needs a solid body; the body picked is a mesh body".to_owned());
        }
        Ok(BodyKind::Empty) => return Err(NO_VOLUME.to_owned()),
        // A solid, or a kernel that cannot tell: the volume tells.
        Ok(BodyKind::Solid) | Err(_) => {}
    }
    let mass = ctx
        .kernel
        .mass_properties(&shape)
        .map_err(|e| format!("the body's center of mass cannot be measured: {e}"))?;
    if !mass.volume.is_finite() || mass.volume.abs() <= LINEAR * LINEAR * LINEAR {
        return Err(NO_VOLUME.to_owned());
    }
    Ok(mass.center)
}

/// The point `along` (x, y, z) from a frame's origin along its x and y axes
/// and its normal.
pub(crate) fn in_frame(frame: &DatumPlane, along: Vec3) -> Vec3 {
    let in_plane = add(
        add(frame.origin, scale(frame.x_axis, along[0])),
        scale(frame.y_axis, along[1]),
    );
    add(in_plane, scale(frame.normal(), along[2]))
}

/// Where two lines meet, extended as far as needed.
pub(crate) fn meet(first: &DatumAxis, second: &DatumAxis) -> Result<Vec3, String> {
    let (d1, d2) = (first.direction, second.direction);
    let b = dot(d1, d2);
    let denominator = 1.0 - b * b;
    if denominator.sqrt() < ANGULAR {
        return Err("the two lines are parallel".to_owned());
    }
    let w = sub(first.origin, second.origin);
    let (d, e) = (dot(d1, w), dot(d2, w));
    let p = add(first.origin, scale(d1, (b * e - d) / denominator));
    let q = add(second.origin, scale(d2, (e - b * d) / denominator));
    let apart = norm(sub(p, q));
    if apart > LINEAR {
        return Err(format!(
            "the two lines do not meet (they pass {apart:.6} mm apart)"
        ));
    }
    Ok(scale(add(p, q), 0.5))
}

/// The point the three planes share.
pub(crate) fn common_point(a: &DatumPlane, b: &DatumPlane, c: &DatumPlane) -> Result<Vec3, String> {
    let (n1, n2, n3) = (a.normal(), b.normal(), c.normal());
    let determinant = dot(n1, cross(n2, n3));
    if determinant.abs() < ANGULAR {
        return Err("the three planes do not meet in one point".to_owned());
    }
    let (h1, h2, h3) = (dot(n1, a.origin), dot(n2, b.origin), dot(n3, c.origin));
    let sum = add(
        add(scale(cross(n2, n3), h1), scale(cross(n3, n1), h2)),
        scale(cross(n1, n2), h3),
    );
    Ok(scale(sum, 1.0 / determinant))
}

/// Where a line meets a plane, extended as far as needed.
pub(crate) fn crossing(line: &DatumAxis, plane: &DatumPlane) -> Result<Vec3, String> {
    let normal = plane.normal();
    let along = dot(line.direction, normal);
    if along.abs() < ANGULAR {
        return Err("the line is parallel to the plane".to_owned());
    }
    let t = dot(sub(plane.origin, line.origin), normal) / along;
    Ok(add(line.origin, scale(line.direction, t)))
}
