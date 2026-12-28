// SPDX-License-Identifier: MIT
//! Edges that are no lines and no circles seen as the circle they lie on in
//! a view (mitcad#5409).
//!
//! A Sheet Cut wrapped over a bend (Across Bends) meets the bend's round
//! faces in curves that are no circles: the kernel gives them as B-splines.
//! Seen along the bend's axis they still lie on the bend's circle, and an
//! edge picked whole there is that circle (its radius for a Radius, its arc
//! for the leader), not the chord between its ends. So such an edge is
//! seen as a circle where it bounds a round face whose axis lies along the
//! view's eye and its points lie on that face's circle in the view, else
//! where its points fit one circle within the import's geometric tolerance
//! ([`annotate::curve_seen_as_circle`]); elsewhere it is seen as before.
//! Its points are sampled once with the body's geometry ([`curve_points`],
//! [`BodyGeometry::curve_points`]).
//!
//! The same points say whether a view draws such an edge as a straight line
//! ([`seen_as_chord`], mitcad#6832), which an angle is measured on.

use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model::kernel::Kernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::transform::Transform;
use mitcad_model_drawing::ViewSpec;
use mitcad_model_drawing::annotate::{self, BodyGeometry};

/// How far apart the points sampled along such an edge may lie from it,
/// mm: the import's geometric tolerance (mitcad#224), as the round faces'
/// curved ends are sampled (mitcad#4047).
pub(super) const DEFLECTION: f64 = 0.01;
/// How far the sampled points' direction may turn from one to the next,
/// radians.
const ANGLE: f64 = 0.1;

/// The points along each of a body's edges that is no line and no circle,
/// as the kernel samples them in one call, in the body's coordinates and
/// in order along the edge (kept with the body's geometry,
/// [`BodyGeometry::curve_points`]). The kernel answers the edges in the
/// order they are asked, a degenerate one left out: a polyline is the
/// edge's whose ends are its ends, and an edge without one has none. Empty
/// where the kernel does not sample them.
pub(super) fn curve_points<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    geometry: &BodyGeometry,
) -> Vec<(EdgeName, Vec<Vec3>)> {
    let curved: Vec<(&EdgeName, Vec3, Vec3)> = geometry
        .edges
        .iter()
        .filter_map(|(name, curve)| match curve {
            CurveGeometry::Other { start, end, .. } => Some((name, *start, *end)),
            _ => None,
        })
        .collect();
    if curved.is_empty() {
        return Vec::new();
    }
    let names: Vec<EdgeName> = curved.iter().map(|(name, ..)| (*name).clone()).collect();
    let Ok(lines) = kernel.edge_polylines(shape, &names, &[], DEFLECTION, ANGLE) else {
        return Vec::new();
    };
    let near = |a: Vec3, b: Vec3| mitcad_vec3::distance(a, b) <= DEFLECTION;
    let mut out = Vec::new();
    let mut lines = lines.into_iter().peekable();
    for (name, start, end) in curved {
        let Some(line) = lines.peek() else {
            break;
        };
        let (Some(first), Some(last)) = (line.first(), line.last()) else {
            lines.next();
            continue;
        };
        let ends =
            (near(*first, start) && near(*last, end)) || (near(*first, end) && near(*last, start));
        if ends && let Some(line) = lines.next() {
            out.push((name.clone(), line));
        }
    }
    out
}

/// What a view needs to see an edge that is no line and no circle as the
/// circle it lies on, where its body is placed: the points along it and
/// the round faces it bounds (a point of the axis, the unit axis and the
/// radius).
pub(super) struct OnCircle {
    points: Vec<Vec3>,
    rounds: Vec<(Vec3, Vec3, f64)>,
}

impl OnCircle {
    /// Whether a view along `toward_eye` sees the edge on a circle.
    pub(super) fn seen(&self, toward_eye: Vec3) -> bool {
        annotate::curve_seen_as_circle(&self.points, &self.rounds, toward_eye).is_some()
    }
}

/// The points along an edge that is no line and no circle, as
/// [`curve_points`] samples it, of the shape alone (mitcad#6952: the lines
/// of an edge chosen in a view, found when the view is drawn without all
/// its body's edges sampled); one list per edge of that name, those of
/// fewer than three points left out.
pub(crate) fn sampled_edge<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edge: &EdgeName,
) -> Vec<Vec<Vec3>> {
    kernel
        .edge_polylines(shape, std::slice::from_ref(edge), &[], DEFLECTION, ANGLE)
        .unwrap_or_default()
        .into_iter()
        .filter(|points| points.len() >= 3)
        .collect()
}

/// The sampled points of each of a body's edges that is no line and no
/// circle, looked up by the edge (a view's candidates ask for every edge).
pub(super) fn points_by_edge(
    geometry: &BodyGeometry,
) -> std::collections::HashMap<&EdgeName, &[Vec3]> {
    geometry
        .curve_points
        .iter()
        .map(|(edge, points)| (edge, points.as_slice()))
        .collect()
}

/// [`OnCircle`] of a body's edge where its body is placed (`transform`);
/// none for an edge whose points the kernel did not sample (a line, a
/// circle).
pub(super) fn on_circle(
    geometry: &BodyGeometry,
    edge: &EdgeName,
    transform: &Transform,
) -> Option<OnCircle> {
    let (_, points) = geometry.curve_points.iter().find(|(e, _)| e == edge)?;
    Some(on_circle_with(geometry, edge, points, transform))
}

/// [`on_circle`] with the edge's points given.
pub(super) fn on_circle_with(
    geometry: &BodyGeometry,
    edge: &EdgeName,
    points: &[Vec3],
    transform: &Transform,
) -> OnCircle {
    let rounds = geometry
        .cylinders
        .iter()
        .filter(|face| {
            edge.faces()
                .iter()
                .any(|f| *f == face.face || face.names.contains(f))
        })
        .map(|face| {
            (
                transform.apply_point(face.origin),
                transform.apply_vector(face.axis),
                face.radius,
            )
        })
        .collect();
    OnCircle {
        points: points.iter().map(|p| transform.apply_point(*p)).collect(),
        rounds,
    }
}

/// Whether a view draws a body's edge that is no line and no circle, where
/// its body is placed (`transform`), as the straight line between its ends
/// ([`annotate::curve_seen_as_chord`], mitcad#6832); not an edge whose
/// points the kernel did not sample.
pub(super) fn seen_as_chord(
    geometry: &BodyGeometry,
    edge: &EdgeName,
    transform: &Transform,
    spec: &ViewSpec,
) -> bool {
    geometry
        .curve_points
        .iter()
        .find(|(e, _)| e == edge)
        .is_some_and(|(_, points)| {
            annotate::curve_seen_as_chord(points, |p| spec.project(transform.apply_point(p)))
        })
}

/// The arc view points round a centre cover (view mm), as a circle seen end
/// on has it ([`annotate::Seen::Circle`]): its angles in the view,
/// counter-clockwise from the first to the second, all round but the
/// widest gap between the points' angles. None with fewer than two points
/// off the centre.
pub(super) fn arc_covered(
    center: [f64; 2],
    points: impl Iterator<Item = [f64; 2]>,
) -> Option<(f64, f64)> {
    use std::f64::consts::TAU;
    let mut angles: Vec<f64> = points
        .filter_map(|p| {
            let (u, v) = (p[0] - center[0], p[1] - center[1]);
            (u.hypot(v) > 1e-9).then(|| v.atan2(u))
        })
        .collect();
    if angles.len() < 2 {
        return None;
    }
    angles.sort_by(f64::total_cmp);
    let first = angles[0];
    let last = angles[angles.len() - 1];
    // Round past the last back to the first, else between two neighbours.
    let mut arc = (first, last);
    let mut gap = first + TAU - last;
    for w in angles.windows(2) {
        if w[1] - w[0] > gap {
            gap = w[1] - w[0];
            arc = (w[1], w[0] + TAU);
        }
    }
    Some(arc)
}

/// An edge that is no line and no circle (`curve`, placed) as the circle a
/// view along `toward_eye` sees it on ([`annotate::curve_seen_as_circle`]);
/// any other curve, and one the view does not see on a circle, as it is.
pub(super) fn seen_as_circle(
    curve: CurveGeometry,
    on: Option<&OnCircle>,
    toward_eye: Vec3,
) -> CurveGeometry {
    match (&curve, on) {
        (CurveGeometry::Other { .. }, Some(on)) => {
            annotate::curve_seen_as_circle(&on.points, &on.rounds, toward_eye).unwrap_or(curve)
        }
        _ => curve,
    }
}
