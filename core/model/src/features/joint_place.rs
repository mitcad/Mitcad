// SPDX-License-Identifier: MIT
//! Where a Rigid joint's origin B lies on its flat face (mitcad#6892: Mount
//! Component on any flat face): instead of the face's middle, a point
//!
//! - at two distances from two straight edges, on the middle's side of
//!   both (as a hole's By Pick and Place On measure them);
//! - at two distances from a circle's centre (a round flange's outer edge,
//!   an existing hole's rim), square to each other;
//! - at two distances from the face's middle (the middle itself at 0).
//!
//! The frame's z is the face's outward normal and its x runs along `align`
//! (a straight edge) or from the circle's centre toward another circle's
//! (`toward`: a second existing hole); without either it is the face's own.
//! The joint's Angle and offsets start from that frame. Everything is kept
//! as references on origin B's occurrence, resolved again on every
//! recompute, so the joint follows the face, its edges and its holes.

use serde::{Deserialize, Serialize};

use super::geom_ref::GeomRef;
use super::joint::{JointOrigin, check_geometry};
use super::pattern::none;
use super::place_at::{offset_point, offsets_of};
use super::{CheckContext, References};
use crate::datum::DatumAxis;
use crate::joints::{frame, frame_parts};
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::transform::Transform;
use mitcad_vec3::{add_scaled, cross, dot, norm, scale, sub, unit};

/// Where origin B lies on its face (see the module documentation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JointPlace<P = ParamId> {
    /// The straight edges the distances are measured from, both or neither.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge1: Option<JointOrigin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge2: Option<JointOrigin>,
    /// A circular edge: the distances are measured from its centre. Not
    /// with edges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<JointOrigin>,
    /// Square to `edge1`, or along the frame's x axis, mm; 0 without it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub distance1: Option<P>,
    /// Square to `edge2`, or along the frame's y axis, mm; 0 without it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub distance2: Option<P>,
    /// A straight edge the frame's x axis runs along.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<JointOrigin>,
    /// With `center`: a circular edge whose centre the frame's x axis
    /// points to. Not with `align`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toward: Option<JointOrigin>,
}

/// The failure of a joint whose place names geometry that is gone.
const PLACE_GONE: &str = "the edge or hole the component is placed from is gone: its component \
                          was replaced or changed, and nothing there matches it; place the \
                          component again";

impl<P> JointPlace<P> {
    /// Converts the values; their slots are `place.distance1` and
    /// `place.distance2`.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<JointPlace<Q>, E> {
        Ok(JointPlace {
            edge1: self.edge1.clone(),
            edge2: self.edge2.clone(),
            center: self.center.clone(),
            distance1: self
                .distance1
                .as_ref()
                .map(|v| f("place.distance1", v))
                .transpose()?,
            distance2: self
                .distance2
                .as_ref()
                .map(|v| f("place.distance2", v))
                .transpose()?,
            align: self.align.clone(),
            toward: self.toward.clone(),
        })
    }

    /// What it names, each with its field.
    pub fn rows(&self) -> impl Iterator<Item = (&'static str, &JointOrigin)> {
        [
            ("edge1", &self.edge1),
            ("edge2", &self.edge2),
            ("center", &self.center),
            ("align", &self.align),
            ("toward", &self.toward),
        ]
        .into_iter()
        .filter_map(|(field, origin)| Some((field, origin.as_ref()?)))
    }

    /// What it names, to change (Replace Component, Update Link, a reparent
    /// and the other sites that change a joint's origins).
    pub fn origins_mut(&mut self) -> impl Iterator<Item = &mut JointOrigin> {
        [
            &mut self.edge1,
            &mut self.edge2,
            &mut self.center,
            &mut self.align,
            &mut self.toward,
        ]
        .into_iter()
        .flatten()
    }

    pub(crate) fn add_references(&self, references: &mut References) {
        for (_, origin) in self.rows() {
            origin.add_references(references);
        }
    }

    /// Edges on origin B's own occurrence, beside a face for origin B, and
    /// one way of measuring.
    pub(crate) fn check(&self, ctx: &CheckContext<'_>, b: &JointOrigin) -> Result<(), String> {
        if !matches!(b.geometry, GeomRef::Face { .. }) {
            return Err("place: origin b must be on a flat face".to_owned());
        }
        if self.edge1.is_some() != self.edge2.is_some() {
            return Err("place: a place is measured from two edges".to_owned());
        }
        if self.edge1.is_some() && self.center.is_some() {
            return Err("place: a place is measured from edges or from a circle".to_owned());
        }
        if self.toward.is_some() && (self.center.is_none() || self.align.is_some()) {
            return Err("place: toward needs center and takes no align".to_owned());
        }
        for (field, origin) in self.rows() {
            if origin.occurrence != b.occurrence {
                return Err(format!(
                    "place: {field} is on another component than origin b"
                ));
            }
            if origin.direction.is_some() || origin.frame_override.is_some() {
                return Err(format!(
                    "place: {field} takes no direction and no frame override"
                ));
            }
            // (Replace Component marks what it finds no match for on a
            // face: kept, so that the joint fails saying so.)
            if !matches!(origin.geometry, GeomRef::Edge { .. }) && !origin.geometry.is_marked() {
                return Err(format!("place: {field} is an edge of the face"));
            }
            check_geometry(ctx, &origin.geometry).map_err(|e| format!("place: {field}: {e}"))?;
        }
        Ok(())
    }

    /// Fails, in words, when an edge it names is gone.
    pub(crate) fn kept(&self) -> Result<(), String> {
        if self.rows().any(|(_, origin)| origin.geometry.is_marked()) {
            return Err(PLACE_GONE.to_owned());
        }
        Ok(())
    }

    /// The frame of the place in the face's component's coordinates: `face`
    /// the face's own frame (its middle, z its outward normal), `distances`
    /// the values and `origin_frame` the frame of each edge it names (a
    /// straight edge's z along it, a circle's at its centre).
    pub fn frame_on(
        &self,
        face: &Transform,
        distances: [f64; 2],
        origin_frame: &dyn Fn(&JointOrigin) -> Result<Transform, String>,
    ) -> Result<Transform, String> {
        self.kept()?;
        let named = |origin: &Option<JointOrigin>| origin.as_ref().map(origin_frame).transpose();
        let [middle, own_x, _, normal] = frame_parts(face);
        let normal = unit(normal).ok_or("the face has no normal")?;
        let flat = |v: [f64; 3]| add_scaled(v, normal, -dot(v, normal));
        let center = named(&self.center)?.map(|f| {
            add_scaled(
                f.translation,
                normal,
                dot(sub(middle, f.translation), normal),
            )
        });
        let along = match (named(&self.align)?, named(&self.toward)?, center) {
            (Some(edge), _, _) => frame_parts(&edge)[3],
            (None, Some(other), Some(center)) => sub(other.translation, center),
            _ => own_x,
        };
        let along = flat(along);
        if norm(along) < 1e-9 {
            return Err("the edge the component lines up with is square to the face".to_owned());
        }
        let x = scale(along, 1.0 / norm(along));
        let y = cross(normal, x);
        let origin = match (named(&self.edge1)?, named(&self.edge2)?) {
            (Some(a), Some(b)) => offset_point(
                &SketchFrame {
                    origin: middle,
                    x_axis: x,
                    y_axis: y,
                },
                &[line_of(&a), line_of(&b)],
                distances,
                middle,
            )?,
            _ => add_scaled(
                add_scaled(center.unwrap_or(middle), x, distances[0]),
                y,
                distances[1],
            ),
        };
        Ok(frame(origin, x, normal))
    }

    /// The distances from `edge1` and `edge2` at which [`Self::frame_on`]
    /// puts the origin on `point`, and how square the edges are to each
    /// other: the sine of the angle between them. Refused, in words, for
    /// parallel edges.
    pub fn distances_of(
        &self,
        face: &Transform,
        point: [f64; 3],
        origin_frame: &dyn Fn(&JointOrigin) -> Result<Transform, String>,
    ) -> Result<([f64; 2], f64), String> {
        self.kept()?;
        let (Some(edge1), Some(edge2)) = (&self.edge1, &self.edge2) else {
            return Err("place: a place is measured from two edges".to_owned());
        };
        let [origin, x_axis, y_axis, _] = frame_parts(face);
        offsets_of(
            &SketchFrame {
                origin,
                x_axis,
                y_axis,
            },
            &[
                line_of(&origin_frame(edge1)?),
                line_of(&origin_frame(edge2)?),
            ],
            point,
            origin,
        )
    }
}

/// The line of a straight edge's frame, whose z runs along it.
fn line_of(edge: &Transform) -> DatumAxis {
    DatumAxis {
        origin: edge.translation,
        direction: frame_parts(edge)[3],
    }
}

/// An optional place's values (`map_params!`'s `with`).
pub(crate) fn map_place<P, Q, E>(
    place: &Option<Box<JointPlace<P>>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<Box<JointPlace<Q>>>, E> {
    place
        .as_ref()
        .map(|place| place.map_params(f).map(Box::new))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::OccurrencePath;

    /// An edge the frames below are looked up by.
    fn edge(index: u32) -> JointOrigin {
        JointOrigin {
            occurrence: OccurrencePath(Vec::new()),
            geometry: GeomRef::FixedPoint([f64::from(index), 0.0, 0.0]),
            direction: None,
            frame_override: None,
        }
    }

    fn place(names: [Option<u32>; 5]) -> JointPlace<f64> {
        let [edge1, edge2, center, align, toward] = names.map(|n| n.map(edge));
        JointPlace {
            edge1,
            edge2,
            center,
            distance1: None,
            distance2: None,
            align,
            toward,
        }
    }

    /// A 100 x 60 face at z = 5 with its middle at (50, 30): edge 1 along x
    /// at y = 0, edge 2 along y at x = 0, circle 3 round (20, 10, 0) and
    /// circle 4 round (20, 40, 0).
    fn frames(origin: &JointOrigin) -> Result<Transform, String> {
        let GeomRef::FixedPoint([index, _, _]) = origin.geometry else {
            return Err("no edge".to_owned());
        };
        Ok(match index as u32 {
            1 => frame([50.0, 0.0, 5.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            2 => frame([0.0, 30.0, 5.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            3 => Transform::translation([20.0, 10.0, 0.0]),
            _ => Transform::translation([20.0, 40.0, 0.0]),
        })
    }

    fn at(place: &JointPlace<f64>, distances: [f64; 2]) -> [[f64; 3]; 4] {
        let face = frame([50.0, 30.0, 5.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        frame_parts(&place.frame_on(&face, distances, &frames).unwrap())
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        norm(sub(a, b)) < 1e-9
    }

    #[test]
    fn a_place_is_measured_from_edges_a_circle_or_the_middle() {
        let [o, x, _, z] = at(
            &place([Some(1), Some(2), None, Some(1), None]),
            [12.0, 25.0],
        );
        assert!(close(o, [25.0, 12.0, 5.0]), "{o:?}");
        assert!(close(x, [1.0, 0.0, 0.0]) && close(z, [0.0, 0.0, 1.0]));
        let [o, _, _, _] = at(&place([None; 5]), [0.0, 0.0]);
        assert!(close(o, [50.0, 30.0, 5.0]), "{o:?}");
        // From a circle's centre, on the face's plane.
        let [o, _, _, _] = at(&place([None, None, Some(3), None, None]), [3.0, 4.0]);
        assert!(close(o, [23.0, 14.0, 5.0]), "{o:?}");
        // Along the way to another circle's centre: x is the face's y.
        let [o, x, _, _] = at(&place([None, None, Some(3), None, Some(4)]), [0.0, 0.0]);
        assert!(close(o, [20.0, 10.0, 5.0]), "{o:?}");
        assert!(close(x, [0.0, 1.0, 0.0]), "{x:?}");
    }
}
