// SPDX-License-Identifier: MIT
//! What Measure finds between picks with an axis, a direction or a normal
//! (mitcad#647): the angle between any two of them, and the distances of
//! axes from axes, lines, points and planes, worked out here on the
//! geometry the kernel describes (`Kernel::face_geometry`,
//! `Kernel::edge_geometry`), in the design's coordinates. The `measure`
//! query (`core/model-api`) and the measured parameter
//! (`features/measured_parameter.rs`, mitcad#5597) share it, so that a
//! parameter made from Measure's Axis or Maximum distance keeps the value
//! Measure shows.

use mitcad_vec3::{add_scaled, cross, distance, dot, norm, sub, unit};

use crate::datum::{CurveGeometry, Datum, SurfaceGeometry, Vec3};
use crate::kernel::Kernel;
use crate::topo::{FaceName, TopoName};
use crate::transform::Transform;

/// The geometry of a pick that Measure works with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Element {
    /// A planar face or a datum plane: a point of it and its normal (a
    /// face's out of the material).
    Plane { origin: Vec3, normal: Vec3 },
    /// A straight edge from `start` to `end`.
    Line { start: Vec3, end: Vec3 },
    /// The axis of a cylindrical, conical or toroidal face, of a circle or
    /// an arc (`center`: `origin` is its centre), or a construction axis:
    /// a point of it and its unit direction.
    Axis {
        origin: Vec3,
        direction: Vec3,
        center: bool,
    },
    /// A vertex, a construction point or a sphere's centre.
    Point(Vec3),
}

/// What lies between two elements; the fields that apply are set.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Between {
    /// Between two directions or normals, radians (see [`angle`]).
    pub angle: Option<f64>,
    /// With an axis on one side at least: the distance of the axis from
    /// the other side's axis, line, point or parallel plane.
    pub axis_distance: Option<f64>,
    /// Where `axis_distance` is measured: on the first element, then on
    /// the second.
    pub axis_points: Option<[Vec3; 2]>,
    /// Between the centres of two circles or arcs.
    pub center_distance: Option<f64>,
}

impl Element {
    /// The axis of a curved face, a circle or a construction axis, as the
    /// query reports it: its point and unit direction.
    pub fn axis(&self) -> Option<(Vec3, Vec3)> {
        match self {
            Self::Axis {
                origin, direction, ..
            } => Some((*origin, *direction)),
            _ => None,
        }
    }

    /// A line that the element lies along: an axis or a straight edge.
    fn line(&self) -> Option<(Vec3, Vec3)> {
        match self {
            Self::Axis {
                origin, direction, ..
            } => Some((*origin, *direction)),
            Self::Line { start, end } => Some((*start, unit(sub(*end, *start))?)),
            _ => None,
        }
    }

    /// The unit normal of a plane.
    fn normal(&self) -> Option<Vec3> {
        match self {
            Self::Plane { normal, .. } => unit(*normal),
            _ => None,
        }
    }
}

/// The angle between two elements, radians: two normals 0 to π (as the
/// kernel measures planar faces); two lines (axes or straight edges) 0 to
/// π/2; a line against a plane 0 to π/2 from the plane (as a straight
/// edge against a planar face). None when either has no direction.
pub fn angle(a: &Element, b: &Element) -> Option<f64> {
    let full = |u: Vec3, v: Vec3| dot(u, v).clamp(-1.0, 1.0).acos();
    let acute = |u: Vec3, v: Vec3| dot(u, v).abs().min(1.0).acos();
    // + 0.0 turns -0.0 into 0.0.
    let value = match (a.normal(), b.normal(), a.line(), b.line()) {
        (Some(na), Some(nb), _, _) => full(na, nb),
        (_, _, Some((_, da)), Some((_, db))) => acute(da, db),
        (Some(n), _, _, Some((_, d))) | (_, Some(n), Some((_, d)), _) => {
            dot(n, d).abs().min(1.0).asin()
        }
        _ => return None,
    };
    Some(value + 0.0)
}

/// The angle and the axis distances of two elements; `parallel` is the
/// largest angle (radians) at which two directions count as parallel.
pub fn between(a: &Element, b: &Element, parallel: f64) -> Between {
    let mut result = Between {
        angle: angle(a, b),
        ..Between::default()
    };
    if let (
        Element::Axis {
            origin: ca,
            center: true,
            ..
        },
        Element::Axis {
            origin: cb,
            center: true,
            ..
        },
    ) = (a, b)
    {
        result.center_distance = Some(distance(*ca, *cb) + 0.0);
    }
    // Axis distances need an axis on one side at least: two straight edges,
    // planes or points have their closest distance only.
    let points = match (a, b) {
        (Element::Axis { .. }, _) => axis_points(a, b, parallel),
        (_, Element::Axis { .. }) => axis_points(b, a, parallel).map(|[p, q]| [q, p]),
        _ => None,
    };
    if let Some(points) = points {
        result.axis_distance = Some(distance(points[0], points[1]) + 0.0);
        result.axis_points = Some(points.map(|p| p.map(|x| x + 0.0)));
    }
    result
}

/// Where the axis `axis` comes nearest to `other`: the point on the axis,
/// then the one on `other`. For another axis or a straight edge's line:
/// the ends of the common perpendicular of skew lines, the point where
/// they meet, or for parallel lines the axis's point and its foot on the
/// other; for a point, its foot on the axis; for a plane parallel to the
/// axis, the axis's point and its foot on the plane (None when the plane
/// is not parallel: its angle tells).
fn axis_points(axis: &Element, other: &Element, parallel: f64) -> Option<[Vec3; 2]> {
    let (o, d) = axis.line()?;
    let foot = |p: Vec3, origin: Vec3, direction: Vec3| {
        add_scaled(origin, direction, dot(sub(p, origin), direction))
    };
    match other {
        Element::Point(p) => Some([foot(*p, o, d), *p]),
        Element::Plane { origin, .. } => {
            let n = other.normal()?;
            if dot(n, d).abs() > parallel.sin() {
                return None;
            }
            Some([o, add_scaled(o, n, -dot(sub(o, *origin), n))])
        }
        Element::Axis { .. } | Element::Line { .. } => {
            let (p, e) = other.line()?;
            let c = cross(d, e);
            if norm(c) <= parallel.sin() {
                return Some([o, foot(o, p, e)]);
            }
            // The common perpendicular: o + s d and p + t e with the
            // segment between them square to both lines.
            let w = sub(o, p);
            let b = dot(d, e);
            let (dw, ew) = (dot(d, w), dot(e, w));
            let denominator = 1.0 - b * b;
            let s = (b * ew - dw) / denominator;
            let t = (ew - b * dw) / denominator;
            Some([add_scaled(o, d, s), add_scaled(p, e, t)])
        }
    }
}

/// A round pick that Measure's Maximum distance works with (mitcad#5531,
/// GitHub mitcad/Mitcad#1761): a cylindrical face (`circle` false,
/// `center` a point of its axis: the one the kernel gives, as
/// [`Element::Axis`]) or a circle or an arc (`circle` true, `center` its
/// centre), with its axis (or normal) and radius, in the design's
/// coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Round {
    pub center: Vec3,
    pub axis: Vec3,
    pub radius: f64,
    pub circle: bool,
}

/// The farthest points of two round picks with parallel axes, across their
/// axes (mitcad#5531): in a cross-section square to both axes, the point
/// of `a`'s circle and the point of `b`'s farthest apart, on the line
/// through the two axes, each beyond its own axis away from the other, so
/// that they are the axes' distance and both radii apart. The
/// cross-section is a circle's plane (two circles must lie in one plane
/// within `tolerance` mm), else the one through `a`'s axis point, where
/// `axis_points` measures. Coaxial picks (axes within `tolerance` of each
/// other) are measured along a fixed direction square to the axes. None
/// for axes not parallel within `parallel` radians, two circles in
/// different planes, or a radius that is not above zero. Whether the
/// points lie on the picks (a face's bounds, an arc's sweep) is the
/// caller's to check.
pub fn farthest_points(a: &Round, b: &Round, parallel: f64, tolerance: f64) -> Option<[Vec3; 2]> {
    let da = unit(a.axis)?;
    let db = unit(b.axis)?;
    if norm(cross(da, db)) > parallel.sin() || !(a.radius > 0.0 && b.radius > 0.0) {
        return None;
    }
    let foot = |p: Vec3, origin: Vec3, direction: Vec3| {
        add_scaled(origin, direction, dot(sub(p, origin), direction))
    };
    // The cross-section's point on a's axis.
    let on_a = match (a.circle, b.circle) {
        (true, true) => {
            if dot(sub(b.center, a.center), da).abs() > tolerance {
                return None;
            }
            a.center
        }
        (false, true) => foot(b.center, a.center, da),
        _ => a.center,
    };
    let on_b = foot(on_a, b.center, db);
    let across = sub(on_b, on_a);
    let way = if norm(across) > tolerance {
        unit(across)?
    } else {
        square_to(da)?
    };
    Some(
        [
            add_scaled(on_a, way, -a.radius),
            add_scaled(on_b, way, b.radius),
        ]
        .map(|p| p.map(|x| x + 0.0)),
    )
}

/// A unit vector square to the unit vector `d`, always the same for it.
fn square_to(d: Vec3) -> Option<Vec3> {
    let other = if d[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    unit(cross(d, other))
}

/// Whether the point `p` lies on a circle or an arc (mitcad#5531): within
/// `tolerance` mm of the circle about `center` square to `normal` of
/// `radius`, and within its sweep counter-clockwise about `normal` from
/// `start` to `end` (the whole circle when they are one point), as
/// `CurveGeometry::Circle` describes it.
pub fn on_arc(circle: &Round, start: Vec3, end: Vec3, p: Vec3, tolerance: f64) -> bool {
    let Some(n) = unit(circle.axis) else {
        return false;
    };
    let flat = |v: Vec3| add_scaled(v, n, -dot(v, n));
    let offset = sub(p, circle.center);
    if dot(offset, n).abs() > tolerance || (norm(flat(offset)) - circle.radius).abs() > tolerance {
        return false;
    }
    if distance(start, end) <= tolerance {
        return true;
    }
    let Some(x) = unit(flat(sub(start, circle.center))) else {
        return false;
    };
    let y = cross(n, x);
    let turn = std::f64::consts::TAU;
    let angle = |v: Vec3| {
        let a = dot(v, y).atan2(dot(v, x));
        if a < 0.0 { a + turn } else { a }
    };
    let sweep = angle(sub(end, circle.center));
    let at = angle(offset);
    let slack = tolerance / circle.radius.max(tolerance);
    at <= sweep + slack || at >= turn - slack
}

// The picks' geometry from the kernel (mitcad#5597: shared by the measure
// query and the measured parameter).

/// An axis through `origin` along `direction` (made a unit vector), for
/// Measure (mitcad#647); `center`: `origin` is a circle's centre.
pub fn axis_element(origin: Vec3, direction: Vec3, center: bool) -> Option<Element> {
    Some(Element::Axis {
        origin,
        direction: unit(direction)?,
        center,
    })
}

/// An element of Measure moved by `t` (mitcad#647).
pub fn moved_element(element: &Element, t: &Transform) -> Option<Element> {
    Some(match element {
        Element::Plane { origin, normal } => Element::Plane {
            origin: t.apply_point(*origin),
            normal: t.apply_vector(*normal),
        },
        Element::Line { start, end } => Element::Line {
            start: t.apply_point(*start),
            end: t.apply_point(*end),
        },
        Element::Axis {
            origin,
            direction,
            center,
        } => return axis_element(t.apply_point(*origin), t.apply_vector(*direction), *center),
        Element::Point(p) => Element::Point(t.apply_point(*p)),
    })
}

/// A datum's element, where it is: a plane, an axis or a point.
pub fn datum_element(datum: &Datum) -> Option<Element> {
    match datum {
        Datum::Plane(p) => Some(Element::Plane {
            origin: p.origin,
            normal: p.normal(),
        }),
        Datum::Axis(a) => axis_element(a.origin, a.direction, false),
        Datum::Point(p) => Some(Element::Point(p.point)),
    }
}

/// The plane, axis, line or point of a named face, edge or vertex of
/// `shape`, in its coordinates (mitcad#647): a planar face's plane (the
/// middle of the face on it, `Kernel::face_plane`), a cylindrical, conical
/// or toroidal face's axis, a sphere's centre, a straight edge's line, a
/// circle's or an arc's axis through its centre, a vertex's point; None
/// for other geometry.
pub fn element_of<K: Kernel>(kernel: &K, shape: &K::Shape, name: &TopoName) -> Option<Element> {
    match name {
        TopoName::Face(face) => {
            let plane = || {
                kernel.face_plane(shape, face).ok().map(|p| Element::Plane {
                    origin: p.origin,
                    normal: p.normal,
                })
            };
            match kernel.face_geometry(shape, face) {
                Ok(
                    SurfaceGeometry::Cylinder { origin, axis, .. }
                    | SurfaceGeometry::Cone { origin, axis, .. }
                    | SurfaceGeometry::Torus {
                        center: origin,
                        axis,
                        ..
                    },
                ) => axis_element(origin, axis, false),
                Ok(SurfaceGeometry::Sphere { center, .. }) => Some(Element::Point(center)),
                Ok(SurfaceGeometry::Plane { origin, normal }) => {
                    plane().or(Some(Element::Plane { origin, normal }))
                }
                _ => plane(),
            }
        }
        TopoName::Edge(edge) => match kernel.edge_geometry(shape, edge).ok()? {
            CurveGeometry::Line { start, end } => Some(Element::Line { start, end }),
            CurveGeometry::Circle { center, normal, .. } => axis_element(center, normal, true),
            CurveGeometry::Other { .. } => None,
        },
        TopoName::Vertex(vertex) => kernel.vertex_point(shape, vertex).ok().map(Element::Point),
    }
}

/// How far from a pick a point of the Maximum distance may lie and still
/// count as on it (mitcad#5531), mm: the points are worked out from the
/// exact surfaces and circles, so only rounding separates them.
pub const ON_PICK: f64 = 1e-5;

/// A round pick of the Maximum distance (mitcad#5531): its cylinder or
/// circle in the design's coordinates, and what tells whether a point lies
/// on the pick itself.
pub struct RoundPick<S> {
    pub round: Round,
    on: RoundOn<S>,
}

enum RoundOn<S> {
    /// A cylindrical face: the shape it is looked up on (the body's own,
    /// or a placed copy), its name, and the motion from the design's
    /// coordinates into that shape's.
    Face {
        shape: S,
        face: FaceName,
        into: Transform,
    },
    /// A circle or an arc: its ends in the design's coordinates (one point
    /// for a whole circle).
    Arc { start: Vec3, end: Vec3 },
}

/// The inverse of a rigid motion or a mirror: its transposed rotation.
fn inverse_orthogonal(t: &Transform) -> Transform {
    let linear: [[f64; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| t.linear[c][r]));
    let back = Transform {
        linear,
        translation: [0.0; 3],
    };
    Transform {
        linear,
        translation: back.apply_vector(t.translation).map(|x| -x),
    }
}

/// A cylindrical face or a circular edge named in `shape`, which `placed`
/// places in the design, as the Maximum distance takes it (mitcad#5531);
/// None for any other pick (a cone, a torus, a vertex). As a toroidal
/// face's ring: a rigid motion or a mirror keeps the sizes and is applied
/// to the geometry; another placement is looked up on a placed copy.
pub fn round_pick<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    name: &TopoName,
    placed: &Transform,
) -> Option<RoundPick<K::Shape>> {
    let (shape, placed, into) = if placed.is_orthogonal() {
        (shape.clone(), *placed, inverse_orthogonal(placed))
    } else {
        (
            kernel.transform_shape(shape, placed, None).ok()?,
            Transform::IDENTITY,
            Transform::IDENTITY,
        )
    };
    match name {
        TopoName::Face(face) => match kernel.face_geometry(&shape, face).ok()? {
            SurfaceGeometry::Cylinder {
                origin,
                axis,
                radius,
            } => Some(RoundPick {
                round: Round {
                    center: placed.apply_point(origin),
                    axis: placed.apply_vector(axis),
                    radius,
                    circle: false,
                },
                on: RoundOn::Face {
                    shape,
                    face: face.clone(),
                    into,
                },
            }),
            _ => None,
        },
        TopoName::Edge(edge) => match kernel.edge_geometry(&shape, edge).ok()? {
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                start,
                end,
            } => Some(RoundPick {
                round: Round {
                    center: placed.apply_point(center),
                    axis: placed.apply_vector(normal),
                    radius,
                    circle: true,
                },
                on: RoundOn::Arc {
                    start: placed.apply_point(start),
                    end: placed.apply_point(end),
                },
            }),
            _ => None,
        },
        TopoName::Vertex(_) => None,
    }
}

impl<S> RoundPick<S> {
    /// Whether the point `p` (design coordinates) lies on the pick: on
    /// the face itself (the kernel's nearest point of the face, every
    /// piece of its name, is the point), or within the arc's sweep.
    fn holds<K: Kernel<Shape = S>>(&self, kernel: &K, p: Vec3) -> bool {
        match &self.on {
            RoundOn::Face { shape, face, into } => {
                let local = into.apply_point(p);
                kernel
                    .face_point_normal(shape, face, local)
                    .is_ok_and(|found| distance(found.point, local) <= ON_PICK)
            }
            RoundOn::Arc { start, end } => on_arc(&self.round, *start, *end, p, ON_PICK),
        }
    }
}

/// The farthest points of two round picks with parallel axes
/// ([`farthest_points`], within `parallel` radians, mitcad#5531), only
/// where each lies on its pick: a partial face or an arc that does not
/// reach there has no Maximum distance (nothing approximated).
pub fn farthest_on_picks<K: Kernel>(
    kernel: &K,
    a: &RoundPick<K::Shape>,
    b: &RoundPick<K::Shape>,
    parallel: f64,
) -> Option<[Vec3; 2]> {
    let points = farthest_points(&a.round, &b.round, parallel, ON_PICK)?;
    (a.holds(kernel, points[0]) && b.holds(kernel, points[1])).then_some(points)
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, FRAC_PI_6, PI};

    use super::*;

    const PARALLEL: f64 = 1e-6;

    fn axis(origin: Vec3, direction: Vec3) -> Element {
        Element::Axis {
            origin,
            direction: unit(direction).unwrap(),
            center: false,
        }
    }

    fn circle(center: Vec3, normal: Vec3) -> Element {
        Element::Axis {
            origin: center,
            direction: unit(normal).unwrap(),
            center: true,
        }
    }

    fn near(actual: Option<f64>, expected: f64) {
        let actual = actual.expect("a value");
        assert!(
            (actual - expected).abs() < 1e-9,
            "{actual} instead of {expected}"
        );
    }

    fn near_points(actual: Option<[Vec3; 2]>, expected: [Vec3; 2]) {
        let actual = actual.expect("points");
        for (p, q) in actual.iter().zip(&expected) {
            assert!(
                distance(*p, *q) < 1e-9,
                "{actual:?} instead of {expected:?}"
            );
        }
    }

    #[test]
    fn parallel_axes_are_their_distance_apart() {
        let a = axis([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]);
        let b = axis([30.0, 40.0, -7.0], [0.0, 0.0, -1.0]);
        let found = between(&a, &b, PARALLEL);
        near(found.angle, 0.0);
        near(found.axis_distance, 50.0);
        near_points(found.axis_points, [[0.0, 0.0, 5.0], [30.0, 40.0, 5.0]]);
        assert_eq!(found.center_distance, None);
    }

    #[test]
    fn skew_axes_meet_their_common_perpendicular() {
        // Along X at z = 0 and along Y through (5, 0, 12): the
        // perpendicular from (5, 0, 0) to (5, 0, 12).
        let a = axis([-3.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        let b = axis([5.0, 9.0, 12.0], [0.0, 1.0, 0.0]);
        let found = between(&a, &b, PARALLEL);
        near(found.angle, FRAC_PI_2);
        near(found.axis_distance, 12.0);
        near_points(found.axis_points, [[5.0, 0.0, 0.0], [5.0, 0.0, 12.0]]);
        // Either way round.
        let back = between(&b, &a, PARALLEL);
        near(back.axis_distance, 12.0);
        near_points(back.axis_points, [[5.0, 0.0, 12.0], [5.0, 0.0, 0.0]]);
    }

    #[test]
    fn intersecting_axes_meet_at_a_point() {
        let a = axis([0.0, 0.0, 0.0], [1.0, 1.0, 0.0]);
        let b = axis([10.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let found = between(&a, &b, PARALLEL);
        near(found.angle, FRAC_PI_4);
        near(found.axis_distance, 0.0);
        near_points(found.axis_points, [[10.0, 10.0, 0.0], [10.0, 10.0, 0.0]]);
    }

    #[test]
    fn an_axis_against_a_straight_edge_a_point_and_planes() {
        let a = axis([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        // A straight edge at 30 degrees from the axis, in the plane x = 4.
        let edge = Element::Line {
            start: [4.0, 0.0, 0.0],
            end: [4.0, FRAC_PI_6.sin(), FRAC_PI_6.cos()],
        };
        let found = between(&a, &edge, PARALLEL);
        near(found.angle, FRAC_PI_6);
        near(found.axis_distance, 4.0);
        // A point: its distance from the axis and its foot.
        let point = between(&Element::Point([3.0, 4.0, 9.0]), &a, PARALLEL);
        assert_eq!(point.angle, None);
        near(point.axis_distance, 5.0);
        near_points(point.axis_points, [[3.0, 4.0, 9.0], [0.0, 0.0, 9.0]]);
        // A plane parallel to the axis: the offset.
        let wall = Element::Plane {
            origin: [7.0, 0.0, 0.0],
            normal: [-1.0, 0.0, 0.0],
        };
        let found = between(&a, &wall, PARALLEL);
        near(found.angle, 0.0);
        near(found.axis_distance, 7.0);
        near_points(found.axis_points, [[0.0, 0.0, 0.0], [7.0, 0.0, 0.0]]);
        // A plane across it: the angle against the plane, no distance.
        let tilted = Element::Plane {
            origin: [0.0, 0.0, 3.0],
            normal: [0.0, 1.0, 1.0],
        };
        let found = between(&tilted, &a, PARALLEL);
        near(found.angle, FRAC_PI_4);
        assert_eq!(found.axis_distance, None);
        assert_eq!(found.axis_points, None);
    }

    #[test]
    fn circles_report_their_centres_distance() {
        // Two coaxial circles 6 apart: the same axis, centres 6 apart.
        let a = circle([1.0, 2.0, 0.0], [0.0, 0.0, 1.0]);
        let b = circle([1.0, 2.0, 6.0], [0.0, 0.0, -1.0]);
        let found = between(&a, &b, PARALLEL);
        near(found.center_distance, 6.0);
        near(found.axis_distance, 0.0);
        near(found.angle, 0.0);
        // A circle against a construction axis at 90 degrees.
        let x = axis([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        let found = between(&a, &x, PARALLEL);
        near(found.angle, FRAC_PI_2);
        near(found.axis_distance, 2.0);
        assert_eq!(found.center_distance, None);
    }

    #[test]
    fn angles_without_axes_follow_the_kernel() {
        let up = Element::Plane {
            origin: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
        };
        let down = Element::Plane {
            origin: [0.0, 0.0, 5.0],
            normal: [0.0, 0.0, -1.0],
        };
        near(angle(&up, &down), PI);
        let edge = Element::Line {
            start: [0.0; 3],
            end: [1.0, 0.0, 1.0],
        };
        near(angle(&up, &edge), FRAC_PI_4);
        let found = between(&up, &edge, PARALLEL);
        assert_eq!(found.axis_distance, None);
        assert_eq!(angle(&up, &Element::Point([0.0; 3])), None);
    }

    // The Maximum distance (mitcad#5531).

    const ON: f64 = 1e-6;

    fn round(center: Vec3, axis: Vec3, radius: f64, circle: bool) -> Round {
        Round {
            center,
            axis,
            radius,
            circle,
        }
    }

    #[test]
    fn parallel_cylinders_are_farthest_across_their_axes() {
        // Radii 4.25 and 3, axes 35 apart along X (one pointing down): the
        // axes' distance and both radii, in a's cross-section.
        let a = round([0.0, 0.0, 5.0], [0.0, 0.0, 1.0], 4.25, false);
        let b = round([35.0, 0.0, -20.0], [0.0, 0.0, -1.0], 3.0, false);
        let points = farthest_points(&a, &b, PARALLEL, ON);
        near_points(points, [[-4.25, 0.0, 5.0], [38.0, 0.0, 5.0]]);
        near(points.map(|[p, q]| distance(p, q)), 42.25);
        // Either way round.
        near_points(
            farthest_points(&b, &a, PARALLEL, ON),
            [[38.0, 0.0, -20.0], [-4.25, 0.0, -20.0]],
        );
        // Skew or crossing axes have no such points.
        let across = round([0.0, 30.0, 0.0], [1.0, 0.0, 0.0], 3.0, false);
        assert_eq!(farthest_points(&a, &across, PARALLEL, ON), None);
    }

    #[test]
    fn circles_are_farthest_in_their_common_plane() {
        // Two rims in the plane z = 10, centres 30 and 40 apart: 50 + 5 + 2.
        let a = round([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], 5.0, true);
        let b = round([30.0, 40.0, 10.0], [0.0, 0.0, -1.0], 2.0, true);
        near_points(
            farthest_points(&a, &b, PARALLEL, ON),
            [[-3.0, -4.0, 10.0], [31.2, 41.6, 10.0]],
        );
        // In different planes: none.
        let lower = round([30.0, 40.0, 4.0], [0.0, 0.0, 1.0], 2.0, true);
        assert_eq!(farthest_points(&a, &lower, PARALLEL, ON), None);
        // A cylinder against a circle: in the circle's plane.
        let wall = round([30.0, 40.0, 0.0], [0.0, 0.0, 1.0], 2.0, false);
        near_points(
            farthest_points(&wall, &a, PARALLEL, ON),
            [[31.2, 41.6, 10.0], [-3.0, -4.0, 10.0]],
        );
        // Coaxial: the radii added along a fixed direction square to the
        // axis.
        let inner = round([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], 2.0, true);
        let points = farthest_points(&a, &inner, PARALLEL, ON).expect("points");
        near(Some(distance(points[0], points[1])), 7.0);
        near(Some(dot(sub(points[1], points[0]), [0.0, 0.0, 1.0])), 0.0);
    }

    #[test]
    fn a_point_lies_on_an_arc_within_its_sweep() {
        // A half circle of radius 2 about Z from (2, 0) through (0, 2) to
        // (-2, 0).
        let half = round([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0, true);
        let (start, end) = ([2.0, 0.0, 0.0], [-2.0, 0.0, 0.0]);
        assert!(on_arc(&half, start, end, [0.0, 2.0, 0.0], ON));
        assert!(on_arc(&half, start, end, [2.0, 0.0, 0.0], ON));
        assert!(on_arc(&half, start, end, [-2.0, 0.0, 0.0], ON));
        assert!(!on_arc(&half, start, end, [0.0, -2.0, 0.0], ON));
        // Off the circle or its plane.
        assert!(!on_arc(&half, start, end, [0.0, 2.5, 0.0], ON));
        assert!(!on_arc(&half, start, end, [0.0, 2.0, 0.1], ON));
        // A whole circle: everywhere round.
        assert!(on_arc(&half, start, start, [0.0, -2.0, 0.0], ON));
    }
}
