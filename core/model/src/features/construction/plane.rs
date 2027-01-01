// SPDX-License-Identifier: MIT
//! Construction planes (also those of imported .f3d designs). Each
//! definition gives the plane and an in-plane frame, which sketches on the
//! plane use. Mitcad's rules (experiment K67 tests them on .f3d designs):
//!
//! - offset: the reference frame moved along its normal (a face's normal is
//!   outward); a negative distance goes the other way; offset through a
//!   point: the same, by the point's distance from the reference;
//! - angle: the plane through the line, the reference plane turned about
//!   the line's direction by the angle (right-handed); at 0 it is parallel
//!   to the reference plane, or as close to it as a plane through the line
//!   can be;
//! - tangent: the plane touching a cylinder or cone along the line where
//!   the reference plane's normal, turned about the face's axis by the
//!   angle, leaves the face; the normal points away from the axis; an
//!   `offset` moves it along that normal, negative into the face;
//! - midplane: halfway between parallel planes with the first plane's
//!   normal and frame; between crossing planes the bisector through their
//!   intersection with the normal along n1 - n2 (between two faces of a
//!   solid, the plane through its inside);
//! - through two edges, an edge and a point, three points: the normal is
//!   d1 × d2 (d1 × (o2 - o1) for parallel lines), d × (p - o) and
//!   (p2 - p1) × (p3 - p1); the frame starts at the first line or point
//!   with x along it;
//! - tangent at a point, along a path, normal at a point: the outward face
//!   normal or the path's tangent, with the default x axis; a tangent
//!   plane's `offset` moves it along the face normal, negative into the
//!   face;
//! - perpendicular to a face at a point (mitcad#2111): through the face
//!   point nearest to the point, x along the reference direction (a line's
//!   direction, a plane's normal, else the first of X, Y, Z not along the
//!   face normal) projected onto the face's tangent plane there and turned
//!   about the face normal by the angle (right-handed), y along the outward
//!   face normal; the plane's normal is x × y;
//! - flange wall (mitcad#1776): the wall frame of the sheet-metal flange
//!   whose profile sketch lies on the plane, its origin on the bend's
//!   moving tangent line at the middle of the boundary, x along that line
//!   and y along the wall;
//! - lying along a path (mitcad#3981): through the path's point, x along
//!   its tangent, the normal x × the axis the path turns about in all
//!   (out of its turn), or the side of a face beside the edge there within
//!   60 degrees of it (out of the material); normal to a line: through the
//!   point, the normal along the line, with the default x axis.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{GeomRef, PathRef, Want, along_slot, distinct, finite};
use crate::datum::{
    Datum, DatumAxis, DatumPlane, DatumPoint, OriginDatum, PathParameter, SurfaceGeometry, Vec3,
};
use crate::features::pattern::none;
use crate::features::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::transform::Transform;
use mitcad_model_base::internal::datum::{ANGULAR, LINEAR, rotate, rotate_onto};
use mitcad_vec3::{add, norm, scale, sub, unit};
use mitcad_vec3::{cross, dot};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstructionPlaneDef<P = ParamId> {
    pub definition: PlaneDefinition<P>,
    /// Reverses the normal (y axis), e.g. to match an imported design whose
    /// stored plane faces the other way (K67).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    /// Bodies of other components that the definition's faces, edges and
    /// vertices are on (mitcad#196, as an extrusion's `object_links`): each
    /// is read in its component and moved into the plane's coordinates by
    /// the placements at its point of the timeline, so that a plane between
    /// faces of two components is made where the design places them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    /// Construction planes, axes and points (mitcad#1035) and sketches
    /// (mitcad#1039) of other components that the definition names: each
    /// datum, and each sketch's frame with its curves and points, made in
    /// its component's coordinates, is moved into the plane's by the
    /// placements, as `links` moves bodies.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub datum_links: BTreeMap<FeatureUid, OccurrenceLink>,
    /// Origin planes and axes of another component that the definition
    /// names (mitcad#5112: a plane at an angle picked in the assembly, about
    /// its Y axis): an origin datum (`xy`, `y`) listed here is that
    /// component's, which the link names, moved into the plane's
    /// coordinates by the placements at its point of the timeline, as
    /// `datum_links` moves construction features; one not listed is the
    /// plane's own component's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub origin_links: BTreeMap<OriginDatum, OccurrenceLink>,
}

/// How the plane is defined; lengths in millimetres, angles in radians.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlaneDefinition<P = ParamId> {
    /// Offset Plane: parallel to a plane or planar face.
    Offset { plane: GeomRef, distance: P },
    /// Plane at Angle: through a line, at an angle to a plane.
    Angle {
        line: GeomRef,
        angle: P,
        plane: GeomRef,
    },
    /// Tangent Plane: touching a cylindrical or conical face, at an angle
    /// about its axis from a reference plane.
    Tangent {
        face: GeomRef,
        angle: P,
        plane: GeomRef,
        /// Moves the plane along its normal (mm, mitcad#1779): positive
        /// away from the face, negative into it; none is 0.
        #[serde(default = "none", skip_serializing_if = "Option::is_none")]
        offset: Option<P>,
    },
    /// Midplane between two planes or planar faces.
    Midplane { plane1: GeomRef, plane2: GeomRef },
    /// Plane Through Two Edges: two lines in one plane.
    TwoEdges { line1: GeomRef, line2: GeomRef },
    /// Plane Through Three Points.
    ThreePoints {
        point1: GeomRef,
        point2: GeomRef,
        point3: GeomRef,
    },
    /// Through a line and a point off it.
    EdgeAndPoint { line: GeomRef, point: GeomRef },
    /// Tangent to a face at the face point nearest to a point. The face may
    /// be a plane (mitcad#2282): the result is that plane (before the
    /// offset), facing along its normal.
    TangentAtPoint {
        face: GeomRef,
        point: GeomRef,
        /// As [`PlaneDefinition::Tangent`]'s `offset`.
        #[serde(default = "none", skip_serializing_if = "Option::is_none")]
        offset: Option<P>,
    },
    /// Plane Along Path: normal to a path at a fraction of its length, or
    /// at a length (mm) from its start with `physical`.
    AlongPath {
        path: PathRef,
        distance: P,
        #[serde(default, skip_serializing_if = "is_false")]
        physical: bool,
    },
    /// Normal to a path at the path point nearest to a point.
    NormalAtPoint { path: PathRef, point: GeomRef },
    /// A fixed plane (the non-parametric `setByPlane` of .f3d designs, and the
    /// importer's fallback for definitions Mitcad lacks): its origin and
    /// frame. The x axis is normalized and y made perpendicular to it.
    Fixed {
        origin: Vec3,
        x_axis: Vec3,
        y_axis: Vec3,
    },
    /// Offset through a point: parallel to a plane or planar face, through
    /// a point (a vertex or another point).
    OffsetThroughPoint { plane: GeomRef, point: GeomRef },
    /// The wall of the sheet-metal flange whose profile sketch lies on the
    /// plane (mitcad#1776): the wall's sketch frame
    /// (`sheet::folded::flange_profile_frame`), worked out again at every
    /// recompute from the sheet before the plane and the flange's boundary,
    /// angle, radius and position, so that the profile stays on the wall
    /// when the sheet's edge or the flange changes. The flange is the first
    /// one in the timeline whose `profile` is a sketch on this plane; until
    /// one names such a sketch (while a new flange's profile is drawn), the
    /// plane is the stored frame, as a fixed plane.
    FlangeWall {
        origin: Vec3,
        x_axis: Vec3,
        y_axis: Vec3,
    },
    /// Plane Perpendicular to Face at Point (mitcad#2111): through the face
    /// point nearest to `point`, containing the face's normal there, turned
    /// about that normal by `angle` from the reference direction. The face
    /// may be a plane (mitcad#2282): through the point's projection onto
    /// it, containing its normal.
    PerpendicularAtPoint {
        face: GeomRef,
        point: GeomRef,
        /// Radians about the face normal; none is 0.
        #[serde(default = "none", skip_serializing_if = "Option::is_none")]
        angle: Option<P>,
        /// What angle 0 lies along: a line's direction or a plane's normal
        /// (an axis, a straight or circular edge, a sketch line, a face of
        /// revolution's axis, a plane or a planar face), projected onto the
        /// face's tangent plane at the point; none is the first of the
        /// origin axes X, Y, Z that is not along the face normal.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reference: Option<GeomRef>,
    },
    /// Plane Lying Along Path (mitcad#3981): through the path's point at a
    /// fraction of its length (or a length in mm with `physical`), its x
    /// axis the path's tangent there, square to the plane the path turns
    /// in and facing out of the way the path turns in all
    /// ([`lying_along`]). On a path of a body's edges, a face beside the
    /// edge at the point whose outward normal lies within 60 degrees of the
    /// plane's normal decides the side instead: out of the material.
    LyingAlongPath {
        path: PathRef,
        distance: P,
        #[serde(default, skip_serializing_if = "is_false")]
        physical: bool,
    },
    /// Plane Normal to Line (mitcad#3981): through a point, its normal
    /// along a line's direction (a construction or origin axis, a straight
    /// edge or sketch line, a circular edge's or a face of revolution's
    /// axis, a fixed axis), with the default x axis.
    NormalToLine { line: GeomRef, point: GeomRef },
}

impl<P> ConstructionPlaneDef<P> {
    pub const TYPE: &'static str = "construction_plane";
    pub const BASE_NAME: &'static str = "Plane";

    pub fn new(definition: PlaneDefinition<P>) -> Self {
        Self {
            definition,
            flip: false,
            links: BTreeMap::new(),
            datum_links: BTreeMap::new(),
            origin_links: BTreeMap::new(),
        }
    }

    // Written by hand: the definition maps by its kind (`definition.angle`).
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<ConstructionPlaneDef<Q>, E> {
        use PlaneDefinition as D;
        let definition = match &self.definition {
            D::Offset { plane, distance } => D::Offset {
                plane: plane.clone(),
                distance: f("definition.distance", distance)?,
            },
            D::Angle { line, angle, plane } => D::Angle {
                line: line.clone(),
                angle: f("definition.angle", angle)?,
                plane: plane.clone(),
            },
            D::Tangent {
                face,
                angle,
                plane,
                offset,
            } => D::Tangent {
                face: face.clone(),
                angle: f("definition.angle", angle)?,
                plane: plane.clone(),
                offset: map_offset(offset, f)?,
            },
            D::Midplane { plane1, plane2 } => D::Midplane {
                plane1: plane1.clone(),
                plane2: plane2.clone(),
            },
            D::TwoEdges { line1, line2 } => D::TwoEdges {
                line1: line1.clone(),
                line2: line2.clone(),
            },
            D::ThreePoints {
                point1,
                point2,
                point3,
            } => D::ThreePoints {
                point1: point1.clone(),
                point2: point2.clone(),
                point3: point3.clone(),
            },
            D::EdgeAndPoint { line, point } => D::EdgeAndPoint {
                line: line.clone(),
                point: point.clone(),
            },
            D::TangentAtPoint {
                face,
                point,
                offset,
            } => D::TangentAtPoint {
                face: face.clone(),
                point: point.clone(),
                offset: map_offset(offset, f)?,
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
            D::NormalAtPoint { path, point } => D::NormalAtPoint {
                path: path.clone(),
                point: point.clone(),
            },
            D::Fixed {
                origin,
                x_axis,
                y_axis,
            } => D::Fixed {
                origin: *origin,
                x_axis: *x_axis,
                y_axis: *y_axis,
            },
            D::OffsetThroughPoint { plane, point } => D::OffsetThroughPoint {
                plane: plane.clone(),
                point: point.clone(),
            },
            D::FlangeWall {
                origin,
                x_axis,
                y_axis,
            } => D::FlangeWall {
                origin: *origin,
                x_axis: *x_axis,
                y_axis: *y_axis,
            },
            D::PerpendicularAtPoint {
                face,
                point,
                angle,
                reference,
            } => D::PerpendicularAtPoint {
                face: face.clone(),
                point: point.clone(),
                angle: angle
                    .as_ref()
                    .map(|value| f("definition.angle", value))
                    .transpose()?,
                reference: reference.clone(),
            },
            D::LyingAlongPath {
                path,
                distance,
                physical,
            } => D::LyingAlongPath {
                path: path.clone(),
                distance: f(along_slot(*physical), distance)?,
                physical: *physical,
            },
            D::NormalToLine { line, point } => D::NormalToLine {
                line: line.clone(),
                point: point.clone(),
            },
        };
        Ok(ConstructionPlaneDef {
            definition,
            flip: self.flip,
            links: self.links.clone(),
            datum_links: self.datum_links.clone(),
            origin_links: self.origin_links.clone(),
        })
    }

    /// The references with what each must be.
    fn inputs(&self) -> Vec<(&GeomRef, Want)> {
        use PlaneDefinition as D;
        match &self.definition {
            D::Offset { plane, .. } => vec![(plane, Want::Plane)],
            D::Angle { line, plane, .. } => vec![(line, Want::Line), (plane, Want::Plane)],
            D::Tangent { face, plane, .. } => vec![(face, Want::Face), (plane, Want::Plane)],
            D::Midplane { plane1, plane2 } => vec![(plane1, Want::Plane), (plane2, Want::Plane)],
            D::TwoEdges { line1, line2 } => vec![(line1, Want::Line), (line2, Want::Line)],
            D::ThreePoints {
                point1,
                point2,
                point3,
            } => vec![
                (point1, Want::Point),
                (point2, Want::Point),
                (point3, Want::Point),
            ],
            D::EdgeAndPoint { line, point } => vec![(line, Want::Line), (point, Want::Point)],
            D::TangentAtPoint { face, point, .. } => {
                vec![(face, Want::FaceOrPlane), (point, Want::Point)]
            }
            D::AlongPath { .. } | D::Fixed { .. } | D::FlangeWall { .. } => Vec::new(),
            D::NormalAtPoint { point, .. } => vec![(point, Want::Point)],
            D::OffsetThroughPoint { plane, point } => {
                vec![(plane, Want::Plane), (point, Want::Point)]
            }
            // The reference is checked as a direction (`direction`).
            D::PerpendicularAtPoint { face, point, .. } => {
                vec![(face, Want::FaceOrPlane), (point, Want::Point)]
            }
            D::LyingAlongPath { .. } => Vec::new(),
            D::NormalToLine { line, point } => vec![(line, Want::Axis), (point, Want::Point)],
        }
    }

    /// The optional reference direction (`perpendicular_at_point`).
    fn direction(&self) -> Option<&GeomRef> {
        match &self.definition {
            PlaneDefinition::PerpendicularAtPoint { reference, .. } => reference.as_ref(),
            _ => None,
        }
    }

    fn path(&self) -> Option<&PathRef> {
        match &self.definition {
            PlaneDefinition::AlongPath { path, .. }
            | PlaneDefinition::NormalAtPoint { path, .. }
            | PlaneDefinition::LyingAlongPath { path, .. } => Some(path),
            _ => None,
        }
    }
}

impl FeatureInfo for ConstructionPlaneDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for (reference, _) in self.inputs() {
            reference.add_to(&mut references);
        }
        if let Some(path) = self.path() {
            path.add_to(&mut references);
        }
        if let Some(direction) = self.direction() {
            direction.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        let inputs = self.inputs();
        for (reference, want) in &inputs {
            reference.check(ctx, *want)?;
        }
        distinct(&inputs.iter().map(|(r, _)| *r).collect::<Vec<_>>())?;
        // An origin link names an origin datum the definition uses
        // (mitcad#5112).
        for origin in self.origin_links.keys() {
            if !inputs
                .iter()
                .any(|(r, _)| matches!(r, GeomRef::Origin(o) if o == origin))
            {
                return Err(format!(
                    "the link of the origin {} names nothing the plane uses",
                    origin.display_name()
                ));
            }
        }
        if let Some(path) = self.path() {
            path.check(ctx)?;
        }
        if let Some(direction) = self.direction() {
            crate::features::coordinate_system::check_reference_direction(ctx, direction)?;
        }
        if let PlaneDefinition::Fixed {
            origin,
            x_axis,
            y_axis,
        }
        | PlaneDefinition::FlangeWall {
            origin,
            x_axis,
            y_axis,
        } = &self.definition
        {
            fixed(*origin, *x_axis, *y_axis)?;
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: a datum, made again.
        false
    }
}

impl<K: Kernel> Evaluate<K> for ConstructionPlaneDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        use PlaneDefinition as D;
        ctx.geom_links.clone_from(&self.links);
        ctx.datum_links.clone_from(&self.datum_links);
        ctx.origin_links.clone_from(&self.origin_links);
        // Plane Along Path's limits for its preview's markers (mitcad#3529).
        let mut limits = None;
        let plane = match &self.definition {
            D::Offset { plane, distance } => {
                let base = ctx.plane(plane)?;
                let distance = ctx.param(*distance)?;
                base.translated(scale(base.normal(), distance))
            }
            D::Angle { line, angle, plane } => {
                let line = ctx.axis(line)?;
                let base = ctx.plane(plane)?;
                at_angle(&line, &base, ctx.param(*angle)?)?
            }
            D::Tangent {
                face,
                angle,
                plane,
                offset,
            } => {
                let surface = ctx.surface(face)?;
                let base = ctx.plane(plane)?;
                let touching = tangent(&surface, &base, ctx.param(*angle)?)?;
                offset_along_normal(touching, *offset, ctx)?
            }
            D::Midplane { plane1, plane2 } => midplane(&ctx.plane(plane1)?, &ctx.plane(plane2)?),
            D::TwoEdges { line1, line2 } => through_lines(&ctx.axis(line1)?, &ctx.axis(line2)?)?,
            D::ThreePoints {
                point1,
                point2,
                point3,
            } => through_points(ctx.point(point1)?, ctx.point(point2)?, ctx.point(point3)?)?,
            D::EdgeAndPoint { line, point } => {
                through_line_and_point(&ctx.axis(line)?, ctx.point(point)?)?
            }
            D::TangentAtPoint {
                face,
                point,
                offset,
            } => {
                let point = ctx.point(point)?;
                let touch = ctx.face_point(face, point)?;
                let touching = DatumPlane::from_normal(touch.point, touch.normal, None);
                offset_along_normal(touching, *offset, ctx)?
            }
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
                // Markers and the drag handle only: a path whose limits
                // cannot be told still gives its plane.
                limits = path_limits(ctx, path)
                    .ok()
                    .map(|limits| limits.standing_at(value, *physical, on.tangent));
                DatumPlane::from_normal(on.point, on.tangent, None)
            }
            D::NormalAtPoint { path, point } => {
                let point = ctx.point(point)?;
                let on = ctx.path_point(path, PathParameter::Near(point))?;
                DatumPlane::from_normal(on.point, on.tangent, None)
            }
            D::Fixed {
                origin,
                x_axis,
                y_axis,
            } => fixed(*origin, *x_axis, *y_axis)?,
            D::OffsetThroughPoint { plane, point } => {
                let base = ctx.plane(plane)?;
                let distance = base.distance_to(ctx.point(point)?);
                base.translated(scale(base.normal(), distance))
            }
            D::FlangeWall {
                origin,
                x_axis,
                y_axis,
            } => match crate::sheet::folded::flange_wall_plane(ctx)? {
                Some(wall) => DatumPlane {
                    origin: wall.origin,
                    x_axis: wall.x_axis,
                    y_axis: wall.y_axis,
                },
                None => fixed(*origin, *x_axis, *y_axis)?,
            },
            D::PerpendicularAtPoint {
                face,
                point,
                angle,
                reference,
            } => {
                let near = ctx.point(point)?;
                let on = ctx.face_point(face, near)?;
                let along = match reference {
                    Some(reference) => Some((
                        reference,
                        crate::features::coordinate_system::direction(ctx, reference, on.point)?,
                    )),
                    None => None,
                };
                let angle = match angle {
                    Some(id) => ctx.param(*id)?,
                    None => 0.0,
                };
                perpendicular_at(on.point, on.normal, along, angle)?
            }
            D::LyingAlongPath {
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
                limits = path_limits(ctx, path)
                    .ok()
                    .map(|limits| limits.standing_at(value, *physical, on.tangent));
                // A position the path gives no point at is left out.
                let directions = path_directions(|s| {
                    ctx.path_point(path, PathParameter::Fraction(s))
                        .ok()
                        .map(|p| p.tangent)
                });
                let walls = path_walls(ctx, path, on.point);
                lying_along(on.point, on.tangent, &walls, &directions)?
            }
            D::NormalToLine { line, point } => {
                let line = ctx.axis(line)?;
                let point = ctx.point(point)?;
                let normal = unit(line.direction).ok_or("the line has no direction")?;
                DatumPlane::from_normal(point, normal, None)
            }
        };
        let plane = if self.flip {
            DatumPlane {
                y_axis: scale(plane.y_axis, -1.0),
                ..plane
            }
        } else {
            plane
        };
        let datum = finite(Datum::Plane(plane))?;
        let drawn_about = self.first_point().and_then(|point| ctx.point(point).ok());
        let drawn = self.drawn(ctx, &plane).map(|extent| match drawn_about {
            Some(point) => extent.about(point),
            None => extent,
        });
        Ok(FeatureOutput {
            datum: Some(datum),
            extras: Extras {
                drawn,
                drawn_about,
                path_limits: limits,
                ..Extras::default()
            },
            ..FeatureOutput::default()
        })
    }
}

/// Where Plane Along Path's path begins and ends as the plane reaches them
/// (mitcad#3529, GitHub mitcad/Mitcad#1194): its points at the fractions 0
/// and 1 (Distance 0 and 1; with Physical Distance, the lengths 0 and
/// `length`), in the coordinates the plane is made in, the path's length
/// (mm) and whether it closes on itself, the two points one. The preview
/// reports it (`path_limits`) for the panel's markers at the path's ends.
///
/// Where the plane stands on it too (mitcad#3895, GitHub mitcad/Mitcad#1195),
/// for the Distance handle that drags the plane along the path: `at`, how
/// far along the path the plane is, in mm from its start (the Distance times
/// `length`, or the Length with Physical Distance), and `tangent`, the
/// path's unit tangent there, the way the Distance grows (the plane's
/// normal before Reverse Normal).
///
/// Point Along Path reports the same (mitcad#4639, GitHub
/// mitcad/Mitcad#1524): `at` and `tangent` where the point is, for its
/// Distance arrow along the path, and the path's ends for its markers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathLimits {
    pub start: Vec3,
    pub end: Vec3,
    pub length: f64,
    pub closed: bool,
    #[serde(default)]
    pub at: f64,
    #[serde(default)]
    pub tangent: Vec3,
}

impl PathLimits {
    /// The limits with where the plane stands: at `value` (a fraction of
    /// the length, or a length in mm when `physical`), the path's tangent
    /// there `tangent`.
    pub(crate) fn standing_at(self, value: f64, physical: bool, tangent: Vec3) -> PathLimits {
        PathLimits {
            at: if physical { value } else { value * self.length },
            tangent,
            ..self
        }
    }
}

/// [`PathLimits`] of `path` through the same [`EvalContext::path_point`]
/// the plane is made by: the path resolved alike (its chain's order, its
/// stored direction, the occurrences it is linked from). Point Along
/// Path's too (mitcad#4639).
pub(crate) fn path_limits<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    path: &PathRef,
) -> Result<PathLimits, String> {
    let start = ctx.path_point(path, PathParameter::Fraction(0.0))?.point;
    let end = ctx.path_point(path, PathParameter::Fraction(1.0))?.point;
    let length = ctx.path_length(path)?;
    if !(length.is_finite() && length > 0.0) {
        return Err("the path has no length".to_owned());
    }
    // As a chain's ends join (mitcad#3563): within the join tolerance of
    // where they lie, a path round a closed sketch chain, a circle or a
    // closed route.
    let gap = norm(sub(start, end));
    let closed = gap < length && gap <= mitcad_model_base::curves::join_tolerance_of([start, end]);
    Ok(PathLimits {
        start,
        end,
        length,
        closed,
        at: 0.0,
        tangent: [0.0; 3],
    })
}

impl ConstructionPlaneDef {
    /// The point the plane is made through, the first one of several: its
    /// drawing is centred there (mitcad#8084). None for a plane made
    /// without a point.
    fn first_point(&self) -> Option<&GeomRef> {
        use PlaneDefinition as D;
        match &self.definition {
            D::ThreePoints { point1: point, .. }
            | D::EdgeAndPoint { point, .. }
            | D::TangentAtPoint { point, .. }
            | D::NormalAtPoint { point, .. }
            | D::OffsetThroughPoint { point, .. }
            | D::PerpendicularAtPoint { point, .. }
            | D::NormalToLine { point, .. } => Some(point),
            D::Offset { .. }
            | D::Angle { .. }
            | D::Tangent { .. }
            | D::Midplane { .. }
            | D::TwoEdges { .. }
            | D::AlongPath { .. }
            | D::LyingAlongPath { .. }
            | D::Fixed { .. }
            | D::FlangeWall { .. } => None,
        }
    }

    /// Where the plane is drawn without a size of its own (mitcad#1827,
    /// [`super::drawn`]): over the faces it is made on or from (offset,
    /// at an angle, tangent, midplane), else over the bodies and geometry
    /// it goes through; none for a fixed plane.
    fn drawn<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        plane: &DatumPlane,
    ) -> Option<super::DrawnExtent> {
        use PlaneDefinition as D;
        let (faces, nearby): (Vec<&GeomRef>, Vec<&GeomRef>) = match &self.definition {
            D::Offset { plane, .. } => (vec![plane], Vec::new()),
            D::OffsetThroughPoint { plane, point } => (vec![plane], vec![point]),
            D::Angle { line, plane, .. } => (vec![plane], vec![line]),
            D::Tangent { face, .. } => (vec![face], Vec::new()),
            D::TangentAtPoint { face, point, .. } => (vec![face], vec![point]),
            D::Midplane { plane1, plane2 } => (vec![plane1, plane2], Vec::new()),
            D::TwoEdges { line1, line2 } => (Vec::new(), vec![line1, line2]),
            D::ThreePoints {
                point1,
                point2,
                point3,
            } => (Vec::new(), vec![point1, point2, point3]),
            D::EdgeAndPoint { line, point } => (Vec::new(), vec![line, point]),
            D::NormalAtPoint { point, .. } => (Vec::new(), vec![point]),
            D::AlongPath { .. } | D::LyingAlongPath { .. } => (Vec::new(), Vec::new()),
            D::NormalToLine { line, point } => (Vec::new(), vec![line, point]),
            D::Fixed { .. } | D::FlangeWall { .. } => return None,
            // Edge-on to the face: over where it cuts the face's body.
            D::PerpendicularAtPoint { face, point, .. } => (Vec::new(), vec![face, point]),
        };
        super::drawn::plane_extent(ctx, plane, &faces, &nearby, self.path())
    }
}

/// The optional `offset` of a tangent plane mapped (slot
/// `definition.offset`, after the definition's other values).
fn map_offset<P, Q, E>(
    offset: &Option<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<Q>, E> {
    offset
        .as_ref()
        .map(|value| f("definition.offset", value))
        .transpose()
}

/// `plane` moved along its own normal by the optional `offset` (mitcad#1779;
/// none leaves it where it is). The normal is the one the definition gives,
/// before `flip`: positive is away from the face.
fn offset_along_normal<K: Kernel>(
    plane: DatumPlane,
    offset: Option<ParamId>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<DatumPlane, String> {
    let Some(offset) = offset else {
        return Ok(plane);
    };
    let distance = ctx.param(offset)?;
    Ok(plane.translated(scale(plane.normal(), distance)))
}

/// A fixed plane from its origin and (nearly) perpendicular axes.
pub(crate) fn fixed(origin: Vec3, x_axis: Vec3, y_axis: Vec3) -> Result<DatumPlane, String> {
    if !origin
        .iter()
        .chain(&x_axis)
        .chain(&y_axis)
        .all(|v| v.is_finite())
    {
        return Err("the plane's numbers must be finite".to_owned());
    }
    let x_axis = unit(x_axis).ok_or("the plane's x axis is zero")?;
    let y_axis = unit(sub(y_axis, scale(x_axis, dot(y_axis, x_axis))))
        .filter(|_| norm(cross(x_axis, y_axis)) > ANGULAR * norm(y_axis))
        .ok_or("the plane's y axis is zero or along its x axis")?;
    Ok(DatumPlane {
        origin,
        x_axis,
        y_axis,
    })
}

/// The plane through `line` turned by `angle` about it from `base`.
pub(crate) fn at_angle(
    line: &DatumAxis,
    base: &DatumPlane,
    angle: f64,
) -> Result<DatumPlane, String> {
    let d = line.direction;
    let n0 = base.normal();
    // The plane through the line closest to parallel with the base.
    let n1 = unit(sub(n0, scale(d, dot(n0, d))))
        .ok_or("the line is at right angles to the reference plane")?;
    let turn = |v: Vec3| rotate(rotate_onto(v, n0, n1), d, angle);
    Ok(DatumPlane {
        origin: line.project(base.origin),
        x_axis: turn(base.x_axis),
        y_axis: turn(base.y_axis),
    })
}

/// The plane touching a cylinder or cone, at `angle` about its axis from
/// the direction of the reference plane's normal.
#[doc(hidden)]
pub fn tangent(
    surface: &SurfaceGeometry,
    base: &DatumPlane,
    angle: f64,
) -> Result<DatumPlane, String> {
    let (origin, axis, radius, half_angle) = match *surface {
        SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius,
        } => (origin, axis, radius, 0.0),
        SurfaceGeometry::Cone {
            origin,
            axis,
            radius,
            half_angle,
        } => (origin, axis, radius, half_angle),
        ref other => {
            return Err(format!(
                "a tangent plane needs a cylindrical or conical face, not a {} face",
                other.kind()
            ));
        }
    };
    let n0 = base.normal();
    let u0 = unit(sub(n0, scale(axis, dot(n0, axis))))
        .ok_or("the reference plane is at right angles to the face's axis")?;
    let u = rotate(u0, axis, angle);
    let (sin, cos) = half_angle.sin_cos();
    let normal = sub(scale(u, cos), scale(axis, sin));
    let line = DatumAxis {
        origin: add(origin, scale(u, radius)),
        direction: add(scale(axis, cos), scale(u, sin)),
    };
    let turn = |v: Vec3| rotate_onto(rotate(rotate_onto(v, n0, u0), axis, angle), u, normal);
    Ok(DatumPlane {
        origin: line.project(base.origin),
        x_axis: turn(base.x_axis),
        y_axis: turn(base.y_axis),
    })
}

pub(crate) fn midplane(first: &DatumPlane, second: &DatumPlane) -> DatumPlane {
    let (n1, n2) = (first.normal(), second.normal());
    match first.intersection(second) {
        None => {
            let gap = dot(sub(second.origin, first.origin), n1);
            first.translated(scale(n1, gap / 2.0))
        }
        Some(line) => {
            let normal = unit(sub(n1, n2)).expect("crossing planes have different normals");
            DatumPlane::from_normal(line.origin, normal, Some(first.x_axis))
        }
    }
}

pub(crate) fn through_lines(first: &DatumAxis, second: &DatumAxis) -> Result<DatumPlane, String> {
    let d1 = first.direction;
    let gap = sub(second.origin, first.origin);
    let crossing = cross(d1, second.direction);
    let normal = if norm(crossing) < ANGULAR {
        unit(cross(d1, gap))
            .filter(|_| first.distance_to(second.origin) > LINEAR)
            .ok_or("the two lines are the same line")?
    } else {
        let normal = scale(crossing, 1.0 / norm(crossing));
        let apart = dot(gap, normal).abs();
        if apart > LINEAR {
            return Err(format!(
                "the two lines do not lie in one plane (they pass {apart:.6} mm apart)"
            ));
        }
        normal
    };
    Ok(DatumPlane::from_normal(first.origin, normal, Some(d1)))
}

pub(crate) fn through_points(p1: Vec3, p2: Vec3, p3: Vec3) -> Result<DatumPlane, String> {
    let (a, b) = (sub(p2, p1), sub(p3, p1));
    let normal = cross(a, b);
    let size = norm(a).max(norm(b));
    // Points that are not finite are refused here too.
    if !normal.iter().all(|v| v.is_finite()) || norm(normal) <= LINEAR * size.max(1.0) {
        return Err("the three points lie on one line".to_owned());
    }
    let normal = unit(normal).ok_or("the three points lie on one line")?;
    Ok(DatumPlane::from_normal(p1, normal, Some(a)))
}

pub(crate) fn through_line_and_point(line: &DatumAxis, point: Vec3) -> Result<DatumPlane, String> {
    let off = line.distance_to(point);
    if off.is_nan() || off <= LINEAR {
        return Err("the point lies on the line".to_owned());
    }
    let normal =
        unit(cross(line.direction, sub(point, line.origin))).ok_or("the point lies on the line")?;
    Ok(DatumPlane::from_normal(
        line.origin,
        normal,
        Some(line.direction),
    ))
}

/// The plane through `at` containing the unit face normal `normal`, its x
/// axis along `reference`'s direction (else the first of X, Y, Z not along
/// the normal) projected square to the normal and turned about it by
/// `angle`, its y axis the normal (mitcad#2111). A reference along the
/// normal is refused.
pub(crate) fn perpendicular_at(
    at: Vec3,
    normal: Vec3,
    reference: Option<(&GeomRef, Vec3)>,
    angle: f64,
) -> Result<DatumPlane, String> {
    let normal = unit(normal).ok_or("the face has no normal at the point")?;
    let across = |v: Vec3| unit(sub(v, scale(normal, dot(v, normal))));
    let start = match reference {
        Some((reference, direction)) => across(direction)
            .filter(|_| norm(cross(direction, normal)) > ANGULAR * norm(direction))
            .ok_or_else(|| {
                reference.error(|what| {
                    format!(
                        "{what} is along the face's normal at the point: pick a reference across it"
                    )
                })
            })?,
        None => {
            let along = |axis: Vec3| dot(axis, normal).abs() >= 1.0 - 1e-3;
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
                .into_iter()
                .find(|axis| !along(*axis))
                .and_then(across)
                .ok_or("the face has no normal at the point")?
        }
    };
    Ok(DatumPlane {
        origin: at,
        x_axis: rotate(start, normal, angle),
        y_axis: normal,
    })
}

/// How many even steps [`path_directions`] first reads a path at.
const PATH_STEPS: u32 = 16;
/// At most this many directions read in all, however many steps are halved.
const PATH_READS_MAX: usize = 256;
/// A step narrower than this (a share of the path, 0 to 1) is not halved
/// again: a corner between two curves stays a corner.
const PATH_STEP_NARROWEST: f64 = 1e-6;

/// The path's unit directions at steps along it, in order, for
/// [`lying_along`] (mitcad#3981). `direction_at(s)` is the direction a
/// share `s` (0 to 1) of the way along; a step where it gives none, or
/// one of no length, is left out. The path is read at [`PATH_STEPS`] even
/// steps and at the middle of each; a step that turns a right angle or
/// more on either side of its middle is halved until neither does (or it
/// is [`PATH_STEP_NARROWEST`] wide, or [`PATH_READS_MAX`] reads are made),
/// so that no step's turn is read the wrong way round.
pub(crate) fn path_directions(mut direction_at: impl FnMut(f64) -> Option<Vec3>) -> Vec<Vec3> {
    let mut read = |s: f64| direction_at(s).and_then(unit).map(|d| (s, d));
    let even: Vec<(f64, Vec3)> = (0..=PATH_STEPS)
        .filter_map(|k| read(f64::from(k) / f64::from(PATH_STEPS)))
        .collect();
    let mut reads = PATH_STEPS as usize + 1;
    let mut directions: Vec<Vec3> = even.first().map(|&(_, d)| d).into_iter().collect();
    for pair in even.windows(2) {
        // From `from`, reach each of `ahead` in turn (the last first): a
        // sharp half is reached through its own middle.
        let mut from = pair[0];
        let mut ahead = vec![pair[1]];
        while let Some(&to) = ahead.last() {
            let middle = if reads < PATH_READS_MAX && to.0 - from.0 > PATH_STEP_NARROWEST {
                reads += 1;
                read(0.5 * (from.0 + to.0))
            } else {
                None
            };
            if let Some(m) = middle {
                if dot(from.1, m.1) <= 0.0 || dot(m.1, to.1) <= 0.0 {
                    ahead.push(m);
                    continue;
                }
                directions.push(m.1);
            }
            directions.push(to.1);
            from = to;
            ahead.pop();
        }
    }
    directions
}

/// The plane lying along a path at `origin`, where the path runs along
/// `tangent` (mitcad#3981): its x axis the tangent, square to the plane
/// the path turns in, facing out of the way the path turns in all.
/// `directions` are the path's along it ([`path_directions`]).
///
/// The path's plane is square to the turns between neighbouring
/// directions, each counted the same way round as the widest, so a path
/// that bends both ways (an S) has one too. On a loop the plane faces out
/// of the loop; an open path that turns as much each way faces out of its
/// first bend. Where one of `walls` (the outward normals of the faces the
/// path runs along at `origin`) lies within 60 degrees of the plane's
/// normal either way, the plane faces the side the nearest such wall
/// faces: out of the material, on a hole's rim too.
pub(crate) fn lying_along(
    origin: Vec3,
    tangent: Vec3,
    walls: &[Vec3],
    directions: &[Vec3],
) -> Result<DatumPlane, String> {
    let tangent = unit(tangent).ok_or("the path has no direction at the point")?;
    let turns: Vec<(Vec3, f64)> = directions
        .windows(2)
        .map(|pair| (cross(pair[0], pair[1]), dot(pair[0], pair[1])))
        .collect();
    let widest = turns
        .iter()
        .map(|turn| turn.0)
        .max_by(|a, b| norm(*a).total_cmp(&norm(*b)))
        .unwrap_or([0.0; 3]);
    let spanned = turns.iter().fold([0.0; 3], |sum, (turn, _)| {
        if dot(*turn, widest) < 0.0 {
            sub(sum, *turn)
        } else {
            add(sum, *turn)
        }
    });
    let straight = "a straight path turns in no plane for the plane to lie in";
    if norm(spanned) <= ANGULAR {
        return Err(straight.to_owned());
    }
    let axis = unit(spanned).ok_or(straight)?;
    // The path turns counter-clockwise in all about the axis it keeps; a
    // path that turns as much each way, as its first bend does.
    let angles: Vec<f64> = turns
        .iter()
        .map(|(turn, cos)| dot(*turn, axis).atan2(*cos))
        .collect();
    let total: f64 = angles.iter().sum();
    let sense = if total.abs() <= ANGULAR {
        angles
            .iter()
            .copied()
            .find(|a| a.abs() > ANGULAR)
            .unwrap_or(1.0)
    } else {
        total
    };
    let up = if sense < 0.0 { scale(axis, -1.0) } else { axis };
    let out = cross(tangent, up);
    if norm(out) <= ANGULAR {
        return Err(
            "the path runs square to the plane it turns in at the point, so no plane lies along it there"
                .to_owned(),
        );
    }
    let normal = unit(out).ok_or(straight)?;
    let wall = walls
        .iter()
        .filter_map(|w| unit(*w).map(|w| dot(w, normal)))
        .filter(|cos| cos.abs() >= 0.5)
        .max_by(|a, b| a.abs().total_cmp(&b.abs()));
    let normal = match wall {
        Some(cos) if cos < 0.0 => scale(normal, -1.0),
        _ => normal,
    };
    Ok(DatumPlane {
        origin,
        x_axis: tangent,
        y_axis: cross(normal, tangent),
    })
}

/// The outward normals at `at` of the faces beside the edge of a path of
/// a body's edges that `at` lies on (mitcad#3981): the walls that decide
/// which side a plane lying along the path faces. None for another path;
/// a face with no normal there is left out.
fn path_walls<K: Kernel>(ctx: &mut EvalContext<'_, K>, path: &PathRef, at: Vec3) -> Vec<Vec3> {
    let PathRef::Edges { body, edges, .. } = path else {
        return Vec::new();
    };
    let mut walls = Vec::new();
    for edge in edges {
        if edges.len() > 1 {
            // The edge `at` lies on: its own path reaches `at`.
            let single = PathRef::Edges {
                body: *body,
                edges: vec![edge.clone()],
                openings: Vec::new(),
            };
            let Ok(on) = ctx.path_point(&single, PathParameter::Near(at)) else {
                continue;
            };
            if norm(sub(on.point, at))
                > mitcad_model_base::curves::join_tolerance_of([at, on.point])
            {
                continue;
            }
        }
        for face in edge.faces() {
            let reference = GeomRef::Face {
                body: *body,
                face: face.clone(),
            };
            if let Ok(touch) = ctx.face_point(&reference, at) {
                walls.push(touch.normal);
            }
        }
    }
    walls
}

/// What a plane's frame follows when the plane moves into a component
/// placed differently (mitcad#3413, Move to Component): the definition is
/// made again there, in that component's coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaneRebase {
    /// Its place, normal and in-plane axes come from its inputs alone: they
    /// stay where they were when the inputs do.
    Inputs,
    /// Its place and normal come from its inputs, its in-plane axes from
    /// the component's (the default x axis at a point of a face or a path):
    /// the plane stays, its axes may turn in it.
    Placement,
}

impl ConstructionPlaneDef {
    /// How the definition comes out in other coordinates, or why it cannot
    /// keep its place and orientation there, in words.
    pub fn rebase_kind(&self) -> Result<PlaneRebase, &'static str> {
        use PlaneDefinition as D;
        match &self.definition {
            D::Offset { .. }
            | D::OffsetThroughPoint { .. }
            | D::Angle { .. }
            | D::Midplane { .. }
            | D::TwoEdges { .. }
            | D::ThreePoints { .. }
            | D::EdgeAndPoint { .. }
            | D::Fixed { .. } => Ok(PlaneRebase::Inputs),
            D::TangentAtPoint { .. } => Ok(PlaneRebase::Placement),
            D::AlongPath { path, .. } | D::NormalAtPoint { path, .. } => match path {
                PathRef::Line { .. } | PathRef::Helix(_) | PathRef::Fixed(_) => {
                    Err("it runs along a fixed path")
                }
                _ => Ok(PlaneRebase::Placement),
            },
            // Its x axis is the path's tangent, its normal from the path.
            D::LyingAlongPath { path, .. } => match path {
                PathRef::Line { .. } | PathRef::Helix(_) | PathRef::Fixed(_) => {
                    Err("it runs along a fixed path")
                }
                _ => Ok(PlaneRebase::Inputs),
            },
            D::NormalToLine { .. } => Ok(PlaneRebase::Placement),
            D::Tangent { .. } => Err(
                "it turns about the axis of a curved face, whose sense the component's axes set",
            ),
            D::PerpendicularAtPoint { .. } => Err(
                "its direction across the face comes from the component's axes or a reference whose sense they set",
            ),
            D::FlangeWall { .. } => Err("it follows the wall of a sheet-metal flange"),
        }
    }

    /// The references with what each must be, for a move between
    /// placements (mitcad#3413).
    pub fn rebase_inputs(&self) -> Vec<(&GeomRef, Want)> {
        self.inputs()
    }

    /// The definition in the coordinates `transform` takes its own to
    /// (mitcad#3413): origin datums and fixed planes, axes and points become
    /// fixed ones where they were, a fixed plane's frame moves along; the
    /// rest (construction features, faces, edges, sketches) is made again
    /// there by the features that move with the plane, or read through
    /// its links.
    pub fn rebase(&mut self, transform: &Transform) {
        use PlaneDefinition as D;
        let references: Vec<&mut GeomRef> = match &mut self.definition {
            D::Offset { plane, .. } => vec![plane],
            D::Angle { line, plane, .. } => vec![line, plane],
            D::Tangent { face, plane, .. } => vec![face, plane],
            D::Midplane { plane1, plane2 } => vec![plane1, plane2],
            D::TwoEdges { line1, line2 } => vec![line1, line2],
            D::ThreePoints {
                point1,
                point2,
                point3,
            } => vec![point1, point2, point3],
            D::EdgeAndPoint { line, point } => vec![line, point],
            D::TangentAtPoint { face, point, .. } => vec![face, point],
            D::NormalAtPoint { point, .. } => vec![point],
            D::OffsetThroughPoint { plane, point } => vec![plane, point],
            D::PerpendicularAtPoint {
                face,
                point,
                reference,
                ..
            } => {
                let mut references = vec![face, point];
                references.extend(reference.as_mut());
                references
            }
            D::AlongPath { .. } | D::LyingAlongPath { .. } => Vec::new(),
            D::NormalToLine { line, point } => vec![line, point],
            D::Fixed {
                origin,
                x_axis,
                y_axis,
            }
            | D::FlangeWall {
                origin,
                x_axis,
                y_axis,
            } => {
                *origin = transform.apply_point(*origin);
                *x_axis = transform.apply_vector(*x_axis);
                *y_axis = transform.apply_vector(*y_axis);
                Vec::new()
            }
        };
        for reference in references {
            if let Some(fixed) = fixed_in(reference, transform) {
                *reference = fixed;
            }
        }
    }
}

/// An origin datum or a fixed plane, axis or point as the fixed one where
/// `transform` takes it, its frame exactly as it resolves; None for any
/// other reference.
pub(crate) fn fixed_in(reference: &GeomRef, transform: &Transform) -> Option<GeomRef> {
    let datum = match reference {
        GeomRef::Origin(origin) => origin.datum(),
        GeomRef::FixedPlane {
            origin,
            normal,
            x_axis,
        } => Datum::Plane(DatumPlane::from_normal(*origin, unit(*normal)?, *x_axis)),
        GeomRef::FixedAxis { origin, direction } => Datum::Axis(DatumAxis {
            origin: *origin,
            direction: *direction,
        }),
        GeomRef::FixedPoint(point) => Datum::Point(DatumPoint { point: *point }),
        _ => return None,
    };
    Some(match datum {
        Datum::Plane(plane) => GeomRef::FixedPlane {
            origin: transform.apply_point(plane.origin),
            normal: transform.apply_vector(plane.normal()),
            x_axis: Some(transform.apply_vector(plane.x_axis)),
        },
        Datum::Axis(axis) => GeomRef::FixedAxis {
            origin: transform.apply_point(axis.origin),
            direction: transform.apply_vector(axis.direction),
        },
        Datum::Point(point) => GeomRef::FixedPoint(transform.apply_point(point.point)),
    })
}

#[cfg(test)]
#[path = "plane_origin_links_tests.rs"]
mod origin_links_tests;
