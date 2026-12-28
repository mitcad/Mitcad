// SPDX-License-Identifier: MIT
//! The edges fillets and chamfers were made on, from the stored bodies
//! (mitcad#2930): the file's references to them are ids into the body
//! history, which the import does not read, so the edges are found where
//! the stored bodies show them.
//!
//! - A fillet on a straight edge between two planar faces leaves a
//!   cylindrical face of its radius tangent to both: the edge lay where
//!   their planes meet.
//! - A chamfer on such an edge leaves a planar face with four edges, two
//!   of them on those planes: the edge lay where they meet.
//!
//! The edge runs between the faces at the blend's ends: where its line
//! meets their planes, or a cylinder (where a straight side runs into a
//! rounded corner, the point the line touches it).
//!
//! On a circular edge where a cylinder meets a plane across its axis (a
//! shaft's end, a bore's rim, a boss's foot):
//!
//! - a fillet leaves a toroidal face of its radius about the cylinder's
//!   axis, tangent to the plane along a circle and to the cylinder;
//! - a chamfer leaves a conical face about that axis between a circle on
//!   the plane and one on the cylinder: its distances are how far their
//!   radii differ (on the plane) and how far the second lies from the
//!   plane (on the cylinder), equal for an equal-distance chamfer.
//!
//! A face a later split line cut into pieces counts as the one face it was
//! when the blend was made ([`split`]).
//!
//! The edge was the circle where the cylinder meets the plane: centred
//! where the axis meets the plane, of the cylinder's radius, as far round
//! as the blend's edge on the plane (a whole circle, or an arc between the
//! same angles).
//!
//! Lengths are in metres.

use mitcad_asm::brep::{Body, Curve, Surface};

mod corners;
mod split;
pub mod variable;

/// An edge a blend was made on (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlendEdge {
    /// The fillet's radius or the chamfer's distance.
    pub size: f64,
    /// A chamfer's distance on the other face (`size` for a fillet and an
    /// equal-distance chamfer).
    pub size2: f64,
    pub start: [f64; 3],
    pub end: [f64; 3],
    /// A fillet face's cylinder axis: a point and its direction.
    pub axis: Option<([f64; 3], [f64; 3])>,
    /// A circular edge: its circle and where it runs.
    pub arc: Option<Arc>,
    /// The ids of the features its blend face's names give (the one that
    /// made it, and those of earlier names it keeps; up to four), when the
    /// stored body names its faces.
    pub features: [Option<u32>; 4],
    /// A chamfer that took a step's ring away whole: where it was made is
    /// not on the stored bodies (`start`..`end` and `arc` are the
    /// remaining cylinder's circle where the chamfer meets it), the
    /// feature's sizes place it ([`Step`]).
    pub step: Option<Step>,
    /// A chamfer's edge that runs (`start` to `end`, an arc's `direction`)
    /// with the face of its `size` on its left, seen from outside that face
    /// (a straight edge between two planes, a circle between a plane and a
    /// cylinder about it): which of a two-distance chamfer's distances lies
    /// on which face is known (mitcad#2930).
    pub size_on_left: bool,
    /// A chamfer that took the wall it was made on away whole, between two
    /// parallel faces (`start`..`end` the wall's top on the higher face,
    /// a mouth's edge): its other reading, the wall's foot on the lower
    /// face (a pocket's floor edge the chamfer filled), which the stored
    /// faces do not tell apart; a sketch's wall does (mitcad#2930).
    pub foot: Option<Foot>,
    /// An edge that is neither a line nor a circle (`start`..`end` its
    /// ends): its middle along it and its length, by which the replay finds
    /// it (a rolling-ball blend's between curved faces, [`rolling_edge`]).
    pub along: Option<Along>,
}

/// A curved edge's middle (half its length along it from its start) and
/// its length (metres), see [`BlendEdge::along`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Along {
    pub mid: [f64; 3],
    pub length: f64,
    /// A closed edge that is no circle: points all the way round it, evenly
    /// along it, the first its start. The replay may start it elsewhere, so
    /// its middle does not tell it there; the curve does ([`round_curve`]).
    pub round: Option<Round>,
}

/// The points of a closed edge ([`Along::round`]).
pub type Round = [[f64; 3]; ROUND];

/// How many points a closed edge is kept by: with the curve through them
/// ([`round_curve`]) within a micrometre of the edge where it is no tighter
/// than a tenth of its length.
pub const ROUND: usize = 48;

/// The closed curve through a closed edge's points, as cubic Bezier pieces
/// end to end: their control points (`3 * ROUND + 1`), and its length. Each
/// piece runs along the curve's direction at both its ends, as an arc of
/// that turn does.
pub fn round_curve(points: &Round) -> Option<(Vec<[f64; 3]>, f64)> {
    let n = ROUND;
    let at = |k: usize| points[k % n];
    let ways: Vec<V> = (0..n)
        .map(|k| {
            let near = sub(at(k + 1), at(k + n - 1));
            let far = sub(at(k + 2), at(k + n - 2));
            unit([0, 1, 2].map(|i| 8.0 * near[i] - far[i]))
        })
        .collect::<Option<_>>()?;
    let mut poles = vec![points[0]];
    let mut length = 0.0;
    for k in 0..n {
        let (p, q) = (at(k), at(k + 1));
        let (s, t) = (ways[k], ways[(k + 1) % n]);
        let step = sub(q, p);
        let chord = dot(step, step).sqrt();
        let turn = dot(s, t).clamp(-1.0, 1.0).acos();
        let reach = chord / (3.0 * (turn / 4.0).cos().powi(2));
        poles.push([0, 1, 2].map(|i| p[i] + reach * s[i]));
        poles.push([0, 1, 2].map(|i| q[i] - reach * t[i]));
        poles.push(q);
        length += chord * (1.0 + turn * turn / 24.0);
    }
    (length.is_finite() && length > 0.0).then_some((poles, length))
}

/// The other reading of a chamfer that took its wall away whole
/// ([`BlendEdge::foot`], metres): the edge where the wall stood on the
/// lower face, running with the wall on its left (seen from inside the
/// pocket), `size` up the wall (the faces' rise) and `size2` along the
/// lower face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Foot {
    pub start: [f64; 3],
    pub end: [f64; 3],
    pub arc: Option<Arc>,
    pub size: f64,
    pub size2: f64,
}

/// A chamfer on a step's edge that took the step's ring away whole (it was
/// wider than the ring): its edge lay on the remaining cylinder, as far
/// from the chamfer's circle there as the chamfer's distance on that
/// cylinder, towards the ring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    /// The unit direction along the axis from the chamfer's circle on the
    /// remaining cylinder towards the ring.
    pub toward: [f64; 3],
    /// The chamfer's slope: how far it runs across the axis for each unit
    /// along the remaining cylinder (the tangent of its angle to it).
    pub slope: f64,
}

impl BlendEdge {
    /// The edge where `at` puts its points and `turned` its directions.
    pub fn placed(&self, at: &impl Fn(V) -> V, turned: &impl Fn(V) -> V) -> BlendEdge {
        let arc = |a: Arc| Arc {
            centre: at(a.centre),
            normal: turned(a.normal),
            mid: at(a.mid),
            direction: turned(a.direction),
            ..a
        };
        BlendEdge {
            start: at(self.start),
            end: at(self.end),
            axis: self.axis.map(|(p, d)| (at(p), turned(d))),
            arc: self.arc.map(arc),
            step: self.step.map(|s| Step {
                toward: turned(s.toward),
                ..s
            }),
            foot: self.foot.map(|f| Foot {
                start: at(f.start),
                end: at(f.end),
                arc: f.arc.map(arc),
                ..f
            }),
            along: self.along.map(|a| Along {
                mid: at(a.mid),
                round: a.round.map(|r| r.map(at)),
                ..a
            }),
            ..*self
        }
    }

    /// The edge on a body scaled by `factor` about `centre` (mitcad#6547).
    pub fn scaled(&self, centre: V, factor: f64) -> BlendEdge {
        let at = |p: V| -> V { std::array::from_fn(|i| centre[i] + factor * (p[i] - centre[i])) };
        let arc = |a: Arc| Arc {
            radius: a.radius * factor,
            length: a.length * factor,
            ..a
        };
        let e = self.placed(&at, &|v| v);
        BlendEdge {
            size: e.size * factor,
            size2: e.size2 * factor,
            arc: e.arc.map(arc),
            foot: e.foot.map(|f| Foot {
                size: f.size * factor,
                size2: f.size2 * factor,
                arc: f.arc.map(arc),
                ..f
            }),
            along: e.along.map(|a| Along {
                length: a.length * factor,
                ..a
            }),
            ..e
        }
    }

    /// Whether its blend face is named by a feature.
    pub fn named_by(&self, feature: u32) -> bool {
        self.features.contains(&Some(feature))
    }

    /// Whether the stored body names its blend face.
    pub fn named(&self) -> bool {
        self.features[0].is_some()
    }
}

/// A circular edge (metres): its circle, its middle (half way along it),
/// its length and the unit tangent at the middle along it. A whole circle
/// starts and ends at one point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc {
    pub centre: [f64; 3],
    pub normal: [f64; 3],
    pub radius: f64,
    pub mid: [f64; 3],
    pub length: f64,
    pub direction: [f64; 3],
}

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: V) -> Option<V> {
    let n = dot(a, a).sqrt();
    (n > 1e-12).then(|| a.map(|x| x / n))
}
fn v3(p: mitcad_asm::brep::P3) -> V {
    [p[0], p[1], p[2]]
}

/// A plane: a point and its unit normal (mm).
fn plane_of(body: &Body, face: usize) -> Option<(V, V)> {
    match body.surfaces.get(body.faces.get(face)?.surface)? {
        Surface::Plane { origin, normal, .. } => Some((v3(*origin), unit(v3(*normal))?)),
        _ => None,
    }
}

/// The faces on each edge.
fn edge_faces(body: &Body) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new(); body.edges.len()];
    for (f, face) in body.faces.iter().enumerate() {
        for l in &face.loops {
            for c in l {
                if let Some(e) = out.get_mut(c.edge)
                    && !e.contains(&f)
                {
                    e.push(f);
                }
            }
        }
    }
    out
}

/// The line where two planes meet: a point and its direction.
fn meet(a: (V, V), b: (V, V)) -> Option<(V, V)> {
    let d = unit(cross(a.1, b.1))?;
    // The point on both planes nearest the first plane's point.
    let (n1, n2) = (a.1, b.1);
    let (h1, h2) = (dot(n1, a.0), dot(n2, b.0));
    let c = dot(n1, n2);
    let det = 1.0 - c * c;
    if det.abs() < 1e-12 {
        return None;
    }
    let (k1, k2) = ((h1 - h2 * c) / det, (h2 - h1 * c) / det);
    Some(([0, 1, 2].map(|i| k1 * n1[i] + k2 * n2[i]), d))
}

/// Where a line meets a plane.
fn through(line: (V, V), plane: (V, V)) -> Option<V> {
    let den = dot(line.1, plane.1);
    if den.abs() < 1e-9 {
        return None;
    }
    let t = dot(sub(plane.0, line.0), plane.1) / den;
    Some([0, 1, 2].map(|i| line.0[i] + t * line.1[i]))
}

/// The edge between the two side planes of a blend face, clipped by the
/// planes of the faces at its ends (mm). An end on a planar face ends at
/// its plane; an end on another fillet (a chain of rounded edges,
/// mitcad#2930) at that fillet's side plane the line crosses, the corner
/// the two edges met at before they were rounded: of those planes, the
/// nearest one beyond each end of the blend face. An end on a face a later
/// feature made (by the faces' `ids`, [`made_later`]) is no end of the
/// edge: that feature cut the blend back after it was made, and the edge
/// ran on to the nearest plane of an earlier face beyond. An end on a
/// cylinder an earlier feature made is on that cylinder; the other ends in
/// a chain of one feature's blends (a ball in a corner, a toroidal blend)
/// are the chain's corners ([`corners`]).
fn original_edge(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    face: usize,
    sides: [usize; 2],
) -> Option<(V, V)> {
    let line = meet(plane_of(body, sides[0])?, plane_of(body, sides[1])?)?;
    original_edge_along(body, faces_of, ids, face, sides, line)
}

/// Whether a later feature than every one that named face `blend` made
/// face `other` (each of `other`'s names after all of `blend`'s, by their
/// features' ids, in the order the features were made; no names, no).
fn made_later(ids: &[Vec<Vec<i64>>], other: usize, blend: usize) -> bool {
    let of = |f: usize| {
        ids.get(f)
            .into_iter()
            .flatten()
            .filter_map(|n| n.get(1).copied())
    };
    matches!((of(other).min(), of(blend).max()), (Some(o), Some(b)) if o > b)
}

/// A fillet's side seen in the section square to its axis: a plane's line
/// (a point and its unit normal), a cylinder's circle (its axis' point
/// and radius), or the curve a surface extruded along the axis is swept
/// from (a sketch's spline or ellipse extruded, mitcad#2930), for sides
/// that run along the axis.
#[derive(Clone, Copy)]
enum Side<'a> {
    Plane(V, V),
    Circle(V, f64),
    Swept(&'a Curve),
}

/// A fillet's side face when it runs along the fillet's axis and touches
/// the fillet (radius `r` about the axis through `origin`): a plane at the
/// radius from the axis, a cylinder about a parallel axis at the sum or
/// the difference of the radii, or a surface extruded along the axis
/// (which the fillet touches along their shared straight edge).
fn side_of(body: &Body, face: usize, origin: V, axis: V, r: f64) -> Option<Side<'_>> {
    if let Some((p, n)) = plane_of(body, face) {
        let tangent = dot(n, axis).abs() < 1e-9 && (dot(sub(origin, p), n).abs() - r).abs() < 1e-6;
        return tangent.then_some(Side::Plane(p, n));
    }
    match body.surfaces.get(body.faces.get(face)?.surface)? {
        Surface::Cone {
            origin: o,
            axis: a,
            radius,
            half_angle,
            ..
        } if *half_angle == 0.0 => {
            let a = unit(v3(*a))?;
            if dot(a, axis).abs() < 1.0 - 1e-9 {
                return None;
            }
            let w = sub(v3(*o), origin);
            let off = sub(w, [0, 1, 2].map(|i| dot(w, axis) * axis[i]));
            let d = dot(off, off).sqrt();
            let tangent = (d - (radius + r)).abs() < 1e-6 || (d - (radius - r).abs()).abs() < 1e-6;
            tangent.then_some(Side::Circle(v3(*o), *radius))
        }
        Surface::Extrusion { curve, dir } => {
            let d = unit(v3(*dir))?;
            (dot(d, axis).abs() > 1.0 - 1e-9 && section_range(curve).is_some())
                .then_some(Side::Swept(curve))
        }
        _ => None,
    }
}

/// Which way from its axis (through `origin` along `axis`, a unit vector)
/// a fillet of radius `r` touches its side ([`side_of`]): towards a plane,
/// away from the centre of a round side it lies inside, towards the centre
/// of one it lies beside. None for a round side about the fillet's own axis
/// (its twin) and for an extruded curve.
fn contact(side: Side, origin: V, axis: V, r: f64) -> Option<V> {
    match side {
        Side::Plane(p, n) => {
            let s = dot(sub(p, origin), n).signum();
            Some(n.map(|x| s * x))
        }
        Side::Circle(c, radius) => {
            let w = sub(c, origin);
            let h = dot(w, axis);
            let off = [0, 1, 2].map(|i| w[i] - h * axis[i]);
            let d = dot(off, off).sqrt();
            let towards = unit(off).filter(|_| d > 1e-6)?;
            // Inside a wider side: away from its centre.
            let inside = radius > r && (d - (radius - r)).abs() < 1e-6;
            Some(if inside { towards.map(|x| -x) } else { towards })
        }
        Side::Swept(_) => None,
    }
}

/// The plane tangent to the cylinder about the line through `origin` along
/// `axis` (a unit vector) where edge `e` runs along it: a point of the edge
/// and the way to it from the axis.
fn tangent_at(body: &Body, e: usize, origin: V, axis: V) -> Option<(V, V)> {
    let m = v3(body.vertices.get(body.edges.get(e)?.vertices[0])?.point);
    let w = sub(m, origin);
    Some((m, unit(sub(w, axis.map(|x| x * dot(w, axis))))?))
}

/// The kind of a fillet's own face in its names.
const FILLET_FACE: i64 = 72;

/// Whether one fillet feature made faces `f` and `g`: each has one name, a
/// fillet's own face's, of the same feature.
fn same_fillet(ids: &[Vec<Vec<i64>>], f: usize, g: usize) -> bool {
    let of = |f: usize| match ids.get(f).map(Vec::as_slice) {
        Some([name]) if name.first() == Some(&FILLET_FACE) => name.get(1).copied(),
        _ => None,
    };
    of(f).is_some() && of(f) == of(g)
}

/// The parameter range of an extruded side's curve: a B-spline's or
/// interpolated curve's own, a whole turn of an ellipse; none for a line
/// (an extruded line is a plane) or a curve not evaluated here.
fn section_range(curve: &Curve) -> Option<(f64, f64)> {
    match curve {
        Curve::Ellipse { .. } => Some((0.0, std::f64::consts::TAU)),
        Curve::BSpline(_) | Curve::Interpolated { .. } => curve.range(),
        _ => None,
    }
}

/// The parameters where an extruded side's curve crosses the other side,
/// `g` a point's signed distance from it (mm): where `g` changes sign
/// (each to within the parameter's rounding: the curve sampled in
/// [`SECTION_SAMPLES`] steps, each change refined by bisection), and the
/// curve's ends that lie on it (within ten times [`TOL`]: a sketch curve
/// ending at the corner the fillet rounded, on the other side's curve).
fn sign_changes(curve: &Curve, g: impl Fn(V) -> f64) -> Vec<f64> {
    let Some((t0, t1)) = section_range(curve) else {
        return Vec::new();
    };
    let at = |t: f64| g(v3(curve.eval(t)));
    let n = SECTION_SAMPLES;
    let mut out: Vec<f64> = [t0, t1]
        .into_iter()
        .filter(|&t| at(t).abs() < 10.0 * TOL)
        .collect();
    let mut prev = (t0, at(t0));
    for k in 1..=n {
        let t = t0 + (t1 - t0) * k as f64 / n as f64;
        let here = (t, at(t));
        if prev.1 == 0.0 {
            out.push(prev.0);
        } else if prev.1.signum() != here.1.signum() && here.1 != 0.0 {
            let (mut a, mut b) = (prev, here);
            for _ in 0..80 {
                let m = (a.0 + b.0) / 2.0;
                let gm = at(m);
                if gm.signum() == a.1.signum() {
                    a = (m, gm);
                } else {
                    b = (m, gm);
                }
            }
            out.push((a.0 + b.0) / 2.0);
        }
        prev = here;
    }
    out
}

/// How many steps an extruded side's curve is sampled in to find where it
/// crosses the other side.
const SECTION_SAMPLES: usize = 4096;

/// Where two sides cross in the section through `origin` square to `axis`,
/// nearest the fillet's axis: the blended edge's line (a point and the
/// axis).
fn sides_meet(a: Side, b: Side, origin: V, axis: V) -> Option<(V, V)> {
    // Into the section plane through `origin`.
    let flat = |p: V| {
        let h = dot(sub(p, origin), axis);
        [0, 1, 2].map(|i| p[i] - h * axis[i])
    };
    let nearest = |points: Vec<V>| {
        points.into_iter().min_by(|p, q| {
            dot(sub(*p, origin), sub(*p, origin)).total_cmp(&dot(sub(*q, origin), sub(*q, origin)))
        })
    };
    // A line and a circle: the line's foot from the centre, then along it.
    let line_circle = |p: V, n: V, c: V, r: f64| -> Option<Vec<V>> {
        let (p, c) = (flat(p), flat(c));
        let s = dot(sub(c, p), n);
        let foot = [0, 1, 2].map(|i| c[i] - s * n[i]);
        let h2 = r * r - s * s;
        if h2 < -1e-9 {
            return None;
        }
        let h = h2.max(0.0).sqrt();
        let t = cross(axis, n);
        Some(vec![
            [0, 1, 2].map(|i| foot[i] + h * t[i]),
            [0, 1, 2].map(|i| foot[i] - h * t[i]),
        ])
    };
    let point = match (a, b) {
        (Side::Plane(p, n), Side::Plane(q, m)) => {
            return meet((p, n), (q, m));
        }
        (Side::Plane(p, n), Side::Circle(c, r)) | (Side::Circle(c, r), Side::Plane(p, n)) => {
            nearest(line_circle(p, n, c, r)?)?
        }
        (Side::Circle(c1, r1), Side::Circle(c2, r2)) => {
            let (c1, c2) = (flat(c1), flat(c2));
            let d = sub(c2, c1);
            let dd = dot(d, d).sqrt();
            if dd < 1e-12 {
                return None;
            }
            let u = d.map(|x| x / dd);
            let x = (dd * dd + r1 * r1 - r2 * r2) / (2.0 * dd);
            let h2 = r1 * r1 - x * x;
            if h2 < -1e-9 {
                return None;
            }
            let h = h2.max(0.0).sqrt();
            let t = cross(axis, u);
            let base = [0, 1, 2].map(|i| c1[i] + x * u[i]);
            nearest(vec![
                [0, 1, 2].map(|i| base[i] + h * t[i]),
                [0, 1, 2].map(|i| base[i] - h * t[i]),
            ])?
        }
        // An extruded side's curve where it crosses the other side's line
        // or circle in the section.
        (Side::Swept(curve), Side::Plane(p, n)) | (Side::Plane(p, n), Side::Swept(curve)) => {
            let ts = sign_changes(curve, |q| dot(sub(q, p), n));
            nearest(ts.into_iter().map(|t| flat(v3(curve.eval(t)))).collect())?
        }
        (Side::Swept(curve), Side::Circle(c, r)) | (Side::Circle(c, r), Side::Swept(curve)) => {
            let c = flat(c);
            let ts = sign_changes(curve, |q| {
                let w = sub(flat(q), c);
                dot(w, w).sqrt() - r
            });
            nearest(ts.into_iter().map(|t| flat(v3(curve.eval(t)))).collect())?
        }
        // Two extruded curves: not found here.
        (Side::Swept(_), Side::Swept(_)) => return None,
    };
    Some((point, axis))
}

/// [`original_edge`] along a given line (a point and its unit direction).
fn original_edge_along(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    face: usize,
    sides: [usize; 2],
    line: (V, V),
) -> Option<(V, V)> {
    let mut ends = Vec::new();
    for l in &body.faces[face].loops {
        for c in l {
            for &other in &faces_of[c.edge] {
                if other != face && !sides.contains(&other) && !ends.contains(&other) {
                    ends.push(other);
                }
            }
        }
    }
    // The planes an end can lie on.
    let mut planes: Vec<(V, V)> = Vec::new();
    // Where the line ends on cylinders that stood before the blend, or at a
    // corner a later feature's face covers.
    let mut standing: Vec<V> = Vec::new();
    // Those corners alone.
    let mut met: Vec<V> = Vec::new();
    // The planar faces the blend itself ends on.
    let mut flat_ends: Vec<(usize, (V, V))> = Vec::new();
    let mut cut_back = false;
    for &other in &ends {
        if made_later(ids, other, face) {
            // The faces the later feature cut into round its face: the
            // planes the edge most likely ran on to.
            cut_back = true;
            let before = planes.len();
            for (_, g) in neighbours(body, faces_of, other) {
                if g != face
                    && !sides.contains(&g)
                    && !made_later(ids, g, face)
                    && let Some(p) = plane_of(body, g)
                {
                    planes.push(p);
                }
            }
            // No plane there, but another blend of this one's feature: the
            // corner their two edges met in.
            if planes.len() == before {
                let corner =
                    corners::past_later_blend(body, faces_of, ids, face, sides, other, line);
                standing.extend(corner);
                met.extend(corner);
            }
            continue;
        }
        if let Some(p) = corners::on_earlier_cylinder(body, faces_of, ids, face, other, line) {
            standing.push(p);
            continue;
        }
        let mitre = mitre_side(body, faces_of, ids, face, other, sides);
        if mitre.is_none()
            && let Some(p) = plane_of(body, other)
        {
            flat_ends.push((other, p));
        }
        match mitre.or_else(|| plane_of(body, other)) {
            Some(p) => planes.push(p),
            None => {
                // Another fillet: its side planes (tangent to it across its
                // edges along its axis).
                if let Some(Surface::Cone {
                    origin,
                    axis,
                    radius,
                    half_angle,
                    ..
                }) = body.surfaces.get(body.faces[other].surface)
                    && *half_angle == 0.0
                    && let Some(axis) = unit(v3(*axis))
                {
                    for (e, side) in neighbours(body, faces_of, other) {
                        if !is_line(body, e).is_some_and(|d| dot(d, axis).abs() > 1.0 - 1e-9) {
                            continue;
                        }
                        if let Some((p, n)) = plane_of(body, side)
                            && dot(n, axis).abs() < 1e-9
                            && (dot(sub(v3(*origin), p), n).abs() - radius).abs() < 1e-6
                        {
                            planes.push((p, n));
                        }
                    }
                }
            }
        }
    }
    // The blend face's extent along the line.
    let along = |p: V| dot(sub(p, line.0), line.1);
    let extent: Vec<f64> = body.faces[face]
        .loops
        .iter()
        .flatten()
        .filter_map(|c| body.edges.get(c.edge))
        .flat_map(|e| e.vertices)
        .filter_map(|v| body.vertices.get(v))
        .map(|v| along(v3(v.point)))
        .collect();
    let lo = extent.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = extent.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !(lo.is_finite() && hi.is_finite()) {
        return None;
    }
    // Where the line meets the planar face the blend's last (or first) end
    // lies on. An edge that leans from that plane's normal (between drafted
    // walls) meets it short of the blend's own farthest point there, by less
    // than the blend is wide (mitcad#6526: NIST's FTC 7, 0.04 mm short).
    let own_end = |last: bool| -> Option<f64> {
        let at = flat_ends.iter().filter_map(|&(other, plane)| {
            let near = blend_end_near(body, faces_of, face, other)?;
            let t = along(near);
            let off = sub(sub(near, line.0), line.1.map(|x| x * t));
            let crossing = along(through(line, plane)?);
            ((hi - t < t - lo) == last && (crossing - t).abs() <= dot(off, off).sqrt())
                .then_some(crossing)
        });
        if last {
            at.max_by(f64::total_cmp)
        } else {
            at.min_by(f64::total_cmp)
        }
    };
    // The corner a later blend covers at the blend's last (or first) end,
    // short of the blend's own farthest point there: the later face cuts the
    // blend off slanting, so that its sides' ends may lie past the corner, by
    // less than the blend is wide (mitcad#6526: NIST's FTC 7, 0.37 mm past).
    let width = body.faces[face]
        .loops
        .iter()
        .flatten()
        .filter_map(|c| body.edges.get(c.edge))
        .flat_map(|e| e.vertices)
        .filter_map(|v| body.vertices.get(v))
        .map(|v| {
            let w = sub(v3(v.point), line.0);
            let off = sub(w, line.1.map(|x| x * dot(w, line.1)));
            dot(off, off).sqrt()
        })
        .fold(0.0, f64::max);
    let own_corner = |last: bool| -> Option<f64> {
        let at = met.iter().map(|&p| along(p)).filter(|t| {
            let short = if last { hi - t } else { t - lo };
            ((hi - t < t - lo) == last) && short <= width
        });
        if last {
            at.max_by(f64::total_cmp)
        } else {
            at.min_by(f64::total_cmp)
        }
    };
    // The nearest crossings of the planes beyond each end of the blend.
    let span = |planes: &[(V, V)]| -> Option<(f64, f64)> {
        let crossings: Vec<f64> = planes
            .iter()
            .filter(|(_, n)| dot(*n, line.1).abs() > 1e-6)
            .filter_map(|&plane| through(line, plane).map(along))
            .chain(standing.iter().map(|&p| {
                // The blend's own end where the line only touches the
                // cylinder, to within the rounding.
                let t = along(p);
                [lo, hi]
                    .into_iter()
                    .find(|end| (t - end).abs() < 10.0 * TOL)
                    .unwrap_or(t)
            }))
            .collect();
        let start = crossings
            .iter()
            .copied()
            .filter(|t| *t <= lo + 1e-6)
            .max_by(f64::total_cmp)
            .or_else(|| own_corner(false))
            .or_else(|| own_end(false))
            .unwrap_or(f64::NEG_INFINITY);
        let end = crossings
            .iter()
            .copied()
            .filter(|t| *t >= hi - 1e-6 && *t > start + 1e-6)
            .min_by(f64::total_cmp)
            .or_else(|| own_corner(true))
            .or_else(|| own_end(true))
            .unwrap_or(f64::INFINITY);
        (start.is_finite() && end.is_finite() && end - start >= 1e-6).then_some((start, end))
    };
    // An end a later feature cut back where the faces round its face give
    // none: the planes of the body's earlier planar faces. (Where the other
    // end lies in a chain of its own feature's blends, that corner: the
    // nearest plane beyond it may be any face's, mitcad#6526.)
    let chained = || {
        (cut_back
            && ends
                .iter()
                .any(|&other| corners::same_feature(ids, face, other)))
        .then(|| corners::straight(body, faces_of, ids, face, sides, line))
        .flatten()
    };
    let near = span(&planes);
    if near.is_none()
        && let Some(edge) = chained()
    {
        return Some(edge);
    }
    let found = near.or_else(|| {
        if !cut_back {
            return None;
        }
        let mut all = planes.clone();
        for g in 0..body.faces.len() {
            if g != face
                && !sides.contains(&g)
                && !made_later(ids, g, face)
                && let Some(p) = plane_of(body, g)
            {
                all.push(p);
            }
        }
        span(&all)
    });
    if let Some((start, end)) = found {
        let at = |t: f64| [0, 1, 2].map(|i| line.0[i] + t * line.1[i]);
        return Some((at(start), at(end)));
    }
    // The ends one by one ([`end_on`]: also a cylinder the line meets).
    let one_by_one = || {
        let [first, second] = ends[..] else {
            return None;
        };
        let at = |end: usize| {
            // (Round a blend of its own feature: the corner beyond that.)
            if corners::round_own_blend(body, faces_of, ids, end).is_some_and(|g| g != face) {
                return None;
            }
            corners::on_earlier_cylinder(body, faces_of, ids, face, end, line)
                .or_else(|| {
                    let side = mitre_side(body, faces_of, ids, face, end, sides)?;
                    through(line, side)
                })
                .or_else(|| end_on(body, faces_of, face, sides, end, line))
        };
        let (a, b) = (at(first)?, at(second)?);
        ((along(a) - along(b)).abs() > 1e-6).then_some((a, b))
    };
    // In a chain of one feature's blends, the corners its edges met in.
    one_by_one().or_else(|| corners::straight(body, faces_of, ids, face, sides, line))
}

/// Where a chamfer's strip (`blend`, between `sides`) ends on the strip of
/// the next edge of its own feature (`end`, planar too): the plane that
/// strip's edge met the shared side in, where the two edges' corner was
/// (mitcad#6526: the six edges of a nut's top, each strip mitred with the
/// next; the next strip's own plane cuts the edge short of the corner, or
/// runs past it in a pocket). None for any other end.
fn mitre_side(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    end: usize,
    sides: [usize; 2],
) -> Option<(V, V)> {
    if !corners::same_feature(ids, blend, end) {
        return None;
    }
    plane_of(body, end)?;
    let round = neighbours(body, faces_of, end);
    let shared = round
        .iter()
        .find(|(_, g)| sides.contains(g))
        .and_then(|&(e, _)| is_line(body, e))?;
    let mut found = round.iter().filter(|&&(e, g)| {
        g != blend
            && !sides.contains(&g)
            && !corners::same_feature(ids, blend, g)
            && is_line(body, e).is_some_and(|d| dot(d, shared).abs() > 1.0 - 1e-9)
    });
    let &(_, side) = found.next()?;
    if found.any(|&(_, g)| g != side) {
        return None;
    }
    plane_of(body, side)
}

/// Where an edge's line meets the face at one end of its blend: a plane;
/// a blend of the next edge of a chain (a cylinder tangent to one of the
/// blend's side planes and to another plane): the corner, where the line
/// meets that other plane; or another cylinder (the line's point on it
/// nearest the blend's own end there; a line tangent to it, as a straight
/// side runs into a rounded corner, touches it where it comes closest to
/// its axis).
fn end_on(
    body: &Body,
    faces_of: &[Vec<usize>],
    blend: usize,
    sides: [usize; 2],
    end: usize,
    line: (V, V),
) -> Option<V> {
    if let Some(plane) = plane_of(body, end) {
        return through(line, plane);
    }
    let tangent = cylinder_sides(body, faces_of, end);
    if tangent.len() == 2
        && tangent.iter().any(|t| sides.contains(t))
        && let Some(&other) = tangent.iter().find(|t| !sides.contains(t))
    {
        return through(line, plane_of(body, other)?);
    }
    if let Some(Surface::Torus { center, axis, .. }) =
        body.surfaces.get(body.faces.get(end)?.surface)
    {
        return torus_end(body, faces_of, blend, end, (v3(*center), v3(*axis)), line);
    }
    let Some(Surface::Cone {
        origin,
        axis,
        radius,
        half_angle,
        ..
    }) = body.surfaces.get(body.faces.get(end)?.surface)
    else {
        return None;
    };
    let a = unit(v3(*axis))?;
    if *half_angle != 0.0 {
        // A line along the cone's axis (a keyway's corner ending on the
        // chamfer round the bore's end): it meets the cone where the cone's
        // radius (`radius + h tan(half_angle)` at `h` along the axis from
        // its origin) is the line's distance from the axis.
        if dot(a, line.1).abs() > 1.0 - 1e-9 {
            let rho = off_axis(line.0, v3(*origin), a);
            let tan = half_angle.tan();
            if tan.abs() < 1e-12 {
                return None;
            }
            let h = (rho - radius) / tan;
            let at = dot(sub(line.0, v3(*origin)), a);
            let t = (h - at) * dot(a, line.1).signum();
            return Some([0, 1, 2].map(|i| line.0[i] + t * line.1[i]));
        }
        // A chamfer running on round a circular edge (a cone about the
        // edge's axis, square to the line): the straight edge ran into
        // the circular one tangent to it, where the line comes closest to
        // the axis (mitcad#2930).
        if dot(a, line.1).abs() > 1e-6 {
            return None;
        }
        // Unless the line crosses the cylinder the circular edge lay on
        // (a square pocket's side running into a round relief drilled at
        // its corner, the circle's centre inside the square): it ended
        // where it crosses that circle, at the crossing nearest the
        // blend's own end there (mitcad#2930).
        let o = v3(*origin);
        let rc = neighbours(body, faces_of, end)
            .into_iter()
            .find_map(|(_, f)| {
                cylinder_of(body, f).and_then(|(c, ca, r)| {
                    (dot(ca, a).abs() > 1.0 - 1e-9 && off_axis(c, o, a) < TOL).then_some(r)
                })
            });
        let w = sub(line.0, o);
        let t = -dot(w, line.1) + dot(w, a) * dot(a, line.1);
        let closest = [0, 1, 2].map(|i| line.0[i] + t * line.1[i]);
        if let Some(rc) = rc
            && off_axis(closest, o, a) < rc - 10.0 * TOL
            && let Some(near) = blend_end_near(body, faces_of, blend, end)
        {
            let t_near = dot(sub(near, line.0), line.1);
            return line_cylinder(line, o, a, rc, t_near);
        }
        return Some(closest);
    }
    let near = blend_end_near(body, faces_of, blend, end)?;
    let t_near = dot(sub(near, line.0), line.1);
    line_cylinder(line, v3(*origin), a, *radius, t_near)
}

/// [`end_on`] where the face at the blend's end is a torus about `axis`
/// (its centre and axis, mm): the blend of the next edge of a chain that
/// ran round a circular edge, where a cylinder about that axis met a plane
/// (a block's upright edges rounded, then the loop of its front face's
/// edges: each straight edge of the loop ran into the circle beside it
/// tangent to it, mitcad#5923). The straight edge ended where its line
/// meets that cylinder, the torus's neighbour about its axis (the crossing
/// nearest the blend's own end there; a line tangent to it, where it comes
/// closest). None where the torus has no such neighbour.
fn torus_end(
    body: &Body,
    faces_of: &[Vec<usize>],
    blend: usize,
    end: usize,
    torus: (V, V),
    line: (V, V),
) -> Option<V> {
    let (centre, axis) = (torus.0, unit(torus.1)?);
    let (origin, radius) = neighbours(body, faces_of, end)
        .into_iter()
        .filter(|&(_, f)| f != blend)
        .find_map(|(_, f)| {
            let (c, a, r) = cylinder_of(body, f)?;
            (dot(a, axis).abs() > 1.0 - 1e-9 && off_axis(c, centre, axis) < TOL).then_some((c, r))
        })?;
    let near = blend_end_near(body, faces_of, blend, end)?;
    let t_near = dot(sub(near, line.0), line.1);
    line_cylinder(line, origin, axis, radius, t_near)
}

/// A blend's own end at the face `end`: the middle of its edges'
/// vertices shared with that face.
fn blend_end_near(body: &Body, faces_of: &[Vec<usize>], blend: usize, end: usize) -> Option<V> {
    let mut points = Vec::new();
    for l in &body.faces[blend].loops {
        for c in l {
            if faces_of[c.edge].contains(&end) {
                let e = &body.edges[c.edge];
                for v in e.vertices {
                    points.push(v3(body.vertices.get(v)?.point));
                }
            }
        }
    }
    if points.is_empty() {
        return None;
    }
    let n = points.len() as f64;
    Some([0, 1, 2].map(|i| points.iter().map(|p| p[i]).sum::<f64>() / n))
}

/// Where a line (a point and a unit direction) meets the cylinder about
/// `origin` along unit `a` of `radius`: the crossing nearest the
/// parameter `t_near` along the line, or where a line tangent to it
/// comes closest (within the tolerance).
fn line_cylinder(line: (V, V), origin: V, a: V, radius: f64, t_near: f64) -> Option<V> {
    // |p' + t d'| = r across the axis.
    let flat = |v: V| {
        let along = dot(v, a);
        [0, 1, 2].map(|i| v[i] - along * a[i])
    };
    let (p, d) = (flat(sub(line.0, origin)), flat(line.1));
    let (qa, qb, qc) = (dot(d, d), 2.0 * dot(p, d), dot(p, p) - radius * radius);
    if qa < 1e-18 {
        return None;
    }
    let disc = qb * qb - 4.0 * qa * qc;
    let t = if disc < 0.0 {
        // Tangent: where it comes closest, within the tolerance.
        let t = -qb / (2.0 * qa);
        let closest = [0, 1, 2].map(|i| p[i] + t * d[i]);
        if (dot(closest, closest).sqrt() - radius).abs() > 10.0 * TOL {
            return None;
        }
        t
    } else {
        let r = disc.sqrt();
        let (t1, t2) = ((-qb - r) / (2.0 * qa), (-qb + r) / (2.0 * qa));
        if (t1 - t_near).abs() <= (t2 - t_near).abs() {
            t1
        } else {
            t2
        }
    };
    Some([0, 1, 2].map(|i| line.0[i] + t * line.1[i]))
}

/// The neighbouring faces of a face across its edges, with each edge.
fn neighbours(body: &Body, faces_of: &[Vec<usize>], face: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for l in &body.faces[face].loops {
        for c in l {
            for &other in &faces_of[c.edge] {
                if other != face {
                    out.push((c.edge, other));
                }
            }
        }
    }
    out
}

/// The planes tangent to a cylindrical face across its straight edges
/// along its axis (a fillet's sides).
fn cylinder_sides(body: &Body, faces_of: &[Vec<usize>], face: usize) -> Vec<usize> {
    let Some(Surface::Cone {
        origin,
        axis,
        radius,
        half_angle,
        ..
    }) = body
        .faces
        .get(face)
        .and_then(|f| body.surfaces.get(f.surface))
    else {
        return Vec::new();
    };
    let Some(axis) = unit(v3(*axis)).filter(|_| *half_angle == 0.0) else {
        return Vec::new();
    };
    let mut out: Vec<usize> = neighbours(body, faces_of, face)
        .into_iter()
        .filter(|&(e, _)| is_line(body, e).is_some_and(|d| dot(d, axis).abs() > 1.0 - 1e-9))
        .filter_map(|(_, o)| {
            let (p, n) = plane_of(body, o)?;
            let tangent = dot(n, axis).abs() < 1e-9
                && (dot(sub(v3(*origin), p), n).abs() - radius).abs() < 1e-6;
            tangent.then_some(o)
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The face a fillet's side was before a later blend rounded the edge
/// between them (the stored faces' ids tell it was made later): a later
/// fillet's or chamfer's face `later` across the fillet's straight edge
/// `edge` along `axis` ran from the fillet to the side face, which lies
/// across its other straight edge along the axis (mitcad#2930), leaving
/// out the faces of features after the later one (a cut into it). None
/// when the face was not made later or has no single such face beyond it.
fn beyond_later(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    edge: usize,
    later: usize,
    axis: V,
) -> Option<usize> {
    if !made_later(ids, later, blend) {
        return None;
    }
    let mut beyond: Vec<usize> = neighbours(body, faces_of, later)
        .into_iter()
        .filter(|&(e, g)| {
            e != edge
                && g != blend
                && !made_later(ids, g, later)
                && is_line(body, e).is_some_and(|d| dot(d, axis).abs() > 1.0 - 1e-9)
        })
        .map(|(_, g)| g)
        .collect();
    beyond.sort_unstable();
    beyond.dedup();
    match beyond[..] {
        [g] => Some(g),
        _ => None,
    }
}

fn is_line(body: &Body, edge: usize) -> Option<V> {
    match body.curves.get(body.edges.get(edge)?.curve)? {
        Curve::Line { dir, .. } => unit(v3(*dir)),
        _ => None,
    }
}

/// The edges fillets and chamfers were made on in a stored body (metres).
pub fn blend_edges(body: &Body) -> (Vec<BlendEdge>, Vec<BlendEdge>) {
    blend_edges_named(body, &[])
}

/// [`blend_edges`] with the stored faces' ids (`ids` per face, as the XT
/// reader gives them: each of a face's names): each edge keeps the ids of
/// the features its blend face's names give (each name's second number),
/// which tells blends of one size apart and leaves out the copies a later
/// mirror or pattern made.
pub fn blend_edges_named(body: &Body, ids: &[Vec<Vec<i64>>]) -> (Vec<BlendEdge>, Vec<BlendEdge>) {
    blend_edges_ordered(body, ids, &[])
}

/// The faces' names with each feature id replaced by its place in the
/// history (`order`: the features' ids in the order of the history's
/// items), which [`made_later`] compares: an id tells when the feature was
/// created, not where it stands in the history (a cut placed before a
/// fillet created earlier keeps its smaller id, mitcad#2930). Unchanged
/// without the order or where a name's feature is not in it.
fn in_history_order(ids: &[Vec<Vec<i64>>], order: &[u32]) -> Vec<Vec<Vec<i64>>> {
    let place = |id: i64| {
        order
            .iter()
            .position(|&o| i64::from(o) == id)
            .map(|p| p as i64)
    };
    let known = !order.is_empty()
        && ids
            .iter()
            .flatten()
            .filter_map(|n| n.get(1))
            .all(|&id| place(id).is_some());
    if !known {
        return ids.to_vec();
    }
    ids.iter()
        .map(|names| {
            names
                .iter()
                .map(|n| {
                    let mut n = n.clone();
                    if let Some(id) = n.get_mut(1) {
                        *id = place(*id).unwrap_or(*id);
                    }
                    n
                })
                .collect()
        })
        .collect()
}

/// [`blend_edges_named`] with the features' ids in the history's order
/// (`order`), which tells which faces a later feature made
/// ([`in_history_order`]).
pub fn blend_edges_ordered(
    body: &Body,
    ids: &[Vec<Vec<i64>>],
    order: &[u32],
) -> (Vec<BlendEdge>, Vec<BlendEdge>) {
    let (fillets, chamfers, _) = blend_edges_and_rest(body, ids, order);
    (fillets, chamfers)
}

/// [`blend_edges_ordered`], and per feature its faces that gave no edge, each
/// by its kind in words, for a fillet or chamfer some of whose own faces give
/// none (mitcad#6526). A ball in a corner and a blend that runs round another
/// of its feature rounded no edge of their own and are left out.
#[allow(clippy::type_complexity)]
pub fn blend_edges_and_rest(
    body: &Body,
    ids: &[Vec<Vec<i64>>],
    order: &[u32],
) -> (Vec<BlendEdge>, Vec<BlendEdge>, Vec<(u32, &'static str)>) {
    let whole = split::whole_faces(body, ids, order);
    let (body, ids) = whole
        .as_ref()
        .map_or((body, ids), |(b, i)| (b, i.as_slice()));
    let ordered = in_history_order(ids, order);
    let (fillets, chamfers) = blend_faces(body, &ordered);
    let faces_of = edge_faces(body);
    let mut rest = Vec::new();
    for f in 0..body.faces.len() {
        let found = fillets.iter().chain(&chamfers).any(|(g, _)| *g == f);
        let ball = matches!(
            body.surfaces.get(body.faces[f].surface),
            Some(Surface::Sphere { .. })
        );
        if found || ball || corners::round_own_blend(body, &faces_of, &ordered, f).is_some() {
            continue;
        }
        for feature in features_of(ids, f).into_iter().flatten() {
            rest.push((feature, kind_of(body, f)));
        }
    }
    let named = |v: Vec<(usize, BlendEdge)>| {
        v.into_iter()
            .map(|(f, e)| BlendEdge {
                features: features_of(ids, f),
                ..e
            })
            .collect()
    };
    (named(fillets), named(chamfers), rest)
}

/// The ids of the features a face's names give (up to four).
fn features_of(ids: &[Vec<Vec<i64>>], f: usize) -> [Option<u32>; 4] {
    let mut out = [None; 4];
    let names = ids.get(f).map(Vec::as_slice).unwrap_or_default();
    for (slot, id) in out.iter_mut().zip(
        names
            .iter()
            .filter_map(|n| n.get(1).and_then(|&v| u32::try_from(v).ok())),
    ) {
        *slot = Some(id);
    }
    out
}

/// A sketch's line (model coordinates, metres) with its sketch's normal:
/// the plane an extrusion of it made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SketchLine {
    pub start: [f64; 3],
    pub end: [f64; 3],
    pub normal: [f64; 3],
}

/// A fillet's side seen in its section, as [`Side`] without a swept curve.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Known {
    Plane(V, V),
    Circle(V, f64),
}

impl Known {
    fn of(side: Side) -> Option<Known> {
        match side {
            Side::Plane(p, n) => Some(Known::Plane(p, n)),
            Side::Circle(c, r) => Some(Known::Circle(c, r)),
            Side::Swept(_) => None,
        }
    }

    fn side(self) -> Side<'static> {
        match self {
            Known::Plane(p, n) => Side::Plane(p, n),
            Known::Circle(c, r) => Side::Circle(c, r),
        }
    }
}

/// One of a [`Lost`] pair's fillets (mm): its cylinder, the side it still
/// has, how far its edge ran along its axis (from `origin`), its features.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LostBlend {
    origin: V,
    axis: V,
    radius: f64,
    side: Known,
    span: (f64, f64),
    features: [Option<u32>; 4],
}

/// A fillet whose side face a later fillet took away whole (the face was
/// narrower than the later fillet's radius, which rolled on over the first
/// fillet), with that later fillet (mitcad#2930). The first fillet's edge
/// ran between its remaining side and the lost face; the later one's
/// between the lost face and the face beyond it. The stored bodies do not
/// keep the lost face; the sketch line that made it does
/// ([`Lost::edges`]). What [`blend_edges_named`] found on the two faces
/// (`stored`) stands where no sketch line does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lost {
    first: LostBlend,
    later: LostBlend,
    stored: [Option<BlendEdge>; 2],
}

impl Lost {
    /// The edges [`blend_edges_named`] found on its two faces, which
    /// [`Lost::edges`] replace.
    pub fn stored(&self) -> impl Iterator<Item = &BlendEdge> {
        self.stored.iter().flatten()
    }

    /// Both fillets' edges, where exactly one plane of the sketch lines
    /// read so far (`lines`, extruded along the fillets' axis) fits: tangent
    /// to the first fillet, meeting its remaining side and the face beyond
    /// the later fillet within the line's ends (the face the line made ran
    /// from one edge to the other), that corner within twice the later
    /// fillet's radius of its axis.
    pub fn edges(&self, lines: &[SketchLine]) -> Option<[BlendEdge; 2]> {
        let (a, b) = (&self.first, &self.later);
        let mut found: Vec<(V, V, V, V)> = Vec::new();
        for l in lines {
            let Some(n) = unit(l.normal) else {
                continue;
            };
            if dot(n, a.axis).abs() < 1.0 - 1e-9 || dot(n, b.axis).abs() < 1.0 - 1e-9 {
                continue;
            }
            let (s, e) = (l.start.map(|x| x * 1000.0), l.end.map(|x| x * 1000.0));
            let Some(dir) = unit(sub(e, s)) else {
                continue;
            };
            let Some(pn) = unit(cross(dir, n)) else {
                continue;
            };
            if (dot(sub(a.origin, s), pn).abs() - a.radius).abs() > 1e-6 {
                continue;
            }
            let lost = Side::Plane(s, pn);
            let (Some(first), Some(second)) = (
                sides_meet(a.side.side(), lost, a.origin, a.axis),
                sides_meet(b.side.side(), lost, b.origin, b.axis),
            ) else {
                continue;
            };
            let length = dot(sub(e, s), dir);
            let on = |p: V| {
                let t = dot(sub(p, s), dir);
                t > -10.0 * TOL && t < length + 10.0 * TOL
            };
            let w = sub(second.0, b.origin);
            let h = dot(w, b.axis);
            let off = sub(w, b.axis.map(|x| x * h));
            if !on(first.0) || !on(second.0) || dot(off, off).sqrt() > 2.0 * b.radius {
                continue;
            }
            let same = |q: &(V, V, V, V)| {
                dot(q.1, pn).abs() > 1.0 - 1e-9 && dot(sub(q.0, s), pn).abs() < 1e-6
            };
            if !found.iter().any(same) {
                found.push((s, pn, first.0, second.0));
            }
        }
        let [(_, _, p1, p2)] = found[..] else {
            return None;
        };
        let edge = |blend: &LostBlend, p: V| {
            let at = |t: f64| {
                let shift = t - dot(sub(p, blend.origin), blend.axis);
                [0, 1, 2].map(|i| (p[i] + shift * blend.axis[i]) / 1000.0)
            };
            BlendEdge {
                size: blend.radius / 1000.0,
                size2: blend.radius / 1000.0,
                start: at(blend.span.0),
                end: at(blend.span.1),
                axis: Some((blend.origin.map(|x| x / 1000.0), blend.axis)),
                arc: None,
                features: blend.features,
                step: None,
                size_on_left: false,
                foot: None,
                along: None,
            }
        };
        Some([edge(a, p1), edge(b, p2)])
    }
}

/// A cylindrical face's axis point, unit direction and radius.
fn cylinder_of(body: &Body, face: usize) -> Option<(V, V, f64)> {
    match body.surfaces.get(body.faces.get(face)?.surface)? {
        Surface::Cone {
            origin,
            axis,
            radius,
            half_angle,
            ..
        } if *half_angle == 0.0 => Some((v3(*origin), unit(v3(*axis))?, *radius)),
        _ => None,
    }
}

/// The faces round a fillet whose side a later fillet took away whole
/// ([`Lost`]).
#[derive(Debug, Clone, Copy, PartialEq)]
struct LostSide {
    /// The side it still has.
    known: usize,
    /// The later fillet's face, where its other side was.
    later: usize,
    /// The plane beyond the later fillet.
    beyond: usize,
}

/// A fillet face (`f`) whose side a later fillet took away whole: across
/// its two straight edges along its axis an earlier face it is tangent to
/// and a later fillet's face, beyond which lies a plane it is not tangent
/// to (the later fillet ran between that plane and the lost face, which
/// was narrower than its radius, and rolled on over the first fillet).
fn lost_side(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    f: usize,
) -> Option<LostSide> {
    let (o, axis, r) = cylinder_of(body, f)?;
    let along: Vec<(usize, usize)> = neighbours(body, faces_of, f)
        .into_iter()
        .filter(|&(e, _)| is_line(body, e).is_some_and(|d| dot(d, axis).abs() > 1.0 - 1e-9))
        .collect();
    let mut faces: Vec<usize> = along.iter().map(|x| x.1).collect();
    faces.sort_unstable();
    faces.dedup();
    let [p, q] = faces[..] else {
        return None;
    };
    for (known, later) in [(p, q), (q, p)] {
        if made_later(ids, known, f) || !made_later(ids, later, f) {
            continue;
        }
        let Some((_, later_axis, _)) = cylinder_of(body, later) else {
            continue;
        };
        if dot(later_axis, axis).abs() < 1.0 - 1e-9
            || side_of(body, known, o, axis, r)
                .and_then(Known::of)
                .is_none()
        {
            continue;
        }
        let Some(&(edge, _)) = along.iter().find(|x| x.1 == later) else {
            continue;
        };
        let Some(beyond) = beyond_later(body, faces_of, ids, f, edge, later, axis) else {
            continue;
        };
        let square = plane_of(body, beyond).is_some_and(|(_, n)| dot(n, axis).abs() < 1e-9);
        if square && side_of(body, beyond, o, axis, r).is_none() {
            return Some(LostSide {
                known,
                later,
                beyond,
            });
        }
    }
    None
}

/// How far a fillet's edge ran along its axis from `origin` (mm), between
/// its blend face's ends; where those ends tell it the same along any line
/// parallel to the axis (planes square to it).
#[allow(clippy::too_many_arguments)]
fn span_along(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    face: usize,
    sides: [usize; 2],
    origin: V,
    axis: V,
    radius: f64,
) -> Option<(f64, f64)> {
    let across = if axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let perp = unit(cross(axis, across))?;
    let at = |shift: f64| {
        let p = [0, 1, 2].map(|i| origin[i] + shift * perp[i]);
        let (s, e) = original_edge_along(body, faces_of, ids, face, sides, (p, axis))?;
        Some((dot(sub(s, origin), axis), dot(sub(e, origin), axis)))
    };
    let (a, b) = (at(0.0)?, at(radius)?);
    ((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6).then_some(a)
}

/// A fillet's face as a [`LostBlend`], the first of `sides` the side it
/// still has (`ranked`: `ids` in the history's order).
fn lost_blend(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    ranked: &[Vec<Vec<i64>>],
    face: usize,
    sides: [usize; 2],
) -> Option<LostBlend> {
    let (origin, axis, radius) = cylinder_of(body, face)?;
    let side = Known::of(side_of(body, sides[0], origin, axis, radius)?)?;
    let span = span_along(body, faces_of, ranked, face, sides, origin, axis, radius)?;
    Some(LostBlend {
        origin,
        axis,
        radius,
        side,
        span,
        features: features_of(ids, face),
    })
}

/// A fillet wider than the wall beside its edge, which rolled over the wall
/// onto the arc the wall ran into tangent (mitcad#6526: NIST's FTC 8's
/// Fillet1, of 3.175 mm beside walls of 1.524 mm). The stored bodies keep no
/// face of the wall, only the arc's and the edge's other side; where those
/// two cross ([`blend_edges_named`]'s edge, `stored`) is not where the edge
/// was: the wall's sketch line tells ([`Swallowed::edge`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Swallowed {
    /// The fillet, its side the arc's face.
    blend: LostBlend,
    /// The edge's other side.
    other: Known,
    stored: BlendEdge,
}

impl Swallowed {
    /// The edge read from the stored faces, which [`Swallowed::edge`]
    /// replaces.
    pub fn stored(&self) -> &BlendEdge {
        &self.stored
    }

    /// The edge the fillet was made on, where exactly one corner of the
    /// sketch lines read so far (`lines`, extruded along the fillet's axis)
    /// fits: a line that runs from the arc, tangent to it there, to the
    /// edge's other side, the fillet touching the arc past where the line
    /// leaves it.
    pub fn edge(&self, lines: &[SketchLine]) -> Option<BlendEdge> {
        let b = &self.blend;
        let Known::Circle(centre, radius) = b.side else {
            return None;
        };
        let near = 10.0 * TOL;
        let flat = |p: V| {
            let h = dot(sub(p, b.origin), b.axis);
            [0, 1, 2].map(|i| p[i] - h * b.axis[i])
        };
        let far = |p: V, q: V| {
            let w = sub(p, q);
            dot(w, w).sqrt()
        };
        let centre = flat(centre);
        let on_other = |p: V| match self.other {
            Known::Plane(q, n) => dot(sub(p, q), n).abs() < near,
            Known::Circle(c, r) => (far(p, flat(c)) - r).abs() < near,
        };
        // Where the fillet touches the arc.
        let out = unit(sub(b.origin, centre))?;
        let contact = [0, 1, 2].map(|i| centre[i] + radius * out[i]);
        let mut found: Vec<V> = Vec::new();
        for l in lines {
            if !unit(l.normal).is_some_and(|n| dot(n, b.axis).abs() > 1.0 - 1e-9) {
                continue;
            }
            let (s, e) = (
                flat(l.start.map(|x| x * 1000.0)),
                flat(l.end.map(|x| x * 1000.0)),
            );
            for (touch, corner) in [(s, e), (e, s)] {
                let Some(dir) = unit(sub(corner, touch)) else {
                    continue;
                };
                let tangent = (far(touch, centre) - radius).abs() < near
                    && dot(sub(touch, centre), dir).abs() < near;
                if tangent
                    && on_other(corner)
                    && dot(sub(contact, touch), dir) < -near
                    && far(corner, b.origin) < 2.0 * b.radius
                    && !found.iter().any(|&q| far(q, corner) < near)
                {
                    found.push(corner);
                }
            }
        }
        let [corner] = found[..] else {
            return None;
        };
        let at = |t: f64| [0, 1, 2].map(|i| (corner[i] + t * b.axis[i]) / 1000.0);
        Some(BlendEdge {
            start: at(b.span.0),
            end: at(b.span.1),
            ..self.stored
        })
    }
}

/// A fillet wider than the wall beside its edge, which rolled over the wall
/// onto the extruded curve the wall ran into tangent (mitcad#7117: a fillet
/// of 1.5 mm beside a wall of 0.17 mm, onto a spoke's side drawn as a
/// spline). As with [`Swallowed`] the stored bodies keep no face of the wall;
/// here the curve ends where the wall began and never reaches the edge's
/// other side, so that [`blend_edges_named`] finds no edge at all. The
/// wall's sketch line tells it ([`RolledOver::edge`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RolledOver {
    /// The fillet, its side the edge's other side.
    blend: LostBlend,
    /// The extruded curve's ends, each with the way it would run on there.
    ends: [(V, V); 2],
}

/// An extruded side's curve's ends (mm), each with the way (a unit vector)
/// it would run on beyond it.
fn curve_ends(curve: &Curve) -> Option<[(V, V); 2]> {
    let (t0, t1) = section_range(curve)?;
    let step = 1e-6 * (t1 - t0);
    let at = |t: f64| v3(curve.eval(t));
    Some([
        (at(t0), unit(sub(at(t0), at(t0 + step)))?),
        (at(t1), unit(sub(at(t1), at(t1 - step)))?),
    ])
}

impl RolledOver {
    /// The edge the fillet was made on, where exactly one corner of the
    /// sketch lines read so far (`lines`, extruded along the fillet's axis)
    /// fits: a line that runs on from an end of the curve, tangent to it, to
    /// the edge's other side, the fillet lying past where the line leaves
    /// the curve.
    pub fn edge(&self, lines: &[SketchLine]) -> Option<BlendEdge> {
        let b = &self.blend;
        let near = 10.0 * TOL;
        let flat = |p: V| {
            let h = dot(sub(p, b.origin), b.axis);
            [0, 1, 2].map(|i| p[i] - h * b.axis[i])
        };
        let far = |p: V, q: V| {
            let w = sub(p, q);
            dot(w, w).sqrt()
        };
        let on_other = |p: V| match b.side {
            Known::Plane(q, n) => dot(sub(p, q), n).abs() < near,
            Known::Circle(c, r) => (far(p, flat(c)) - r).abs() < near,
        };
        let mut found: Vec<V> = Vec::new();
        for l in lines {
            if !unit(l.normal).is_some_and(|n| dot(n, b.axis).abs() > 1.0 - 1e-9) {
                continue;
            }
            let (s, e) = (
                flat(l.start.map(|x| x * 1000.0)),
                flat(l.end.map(|x| x * 1000.0)),
            );
            for (touch, corner) in [(s, e), (e, s)] {
                let Some(dir) = unit(sub(corner, touch)) else {
                    continue;
                };
                let runs_on = self
                    .ends
                    .iter()
                    .any(|&(end, on)| far(touch, flat(end)) < near && dot(dir, on) > 1.0 - 1e-6);
                if runs_on
                    && on_other(corner)
                    && dot(sub(b.origin, touch), dir) < -near
                    && far(corner, b.origin) < 2.0 * b.radius
                    && !found.iter().any(|&q| far(q, corner) < near)
                {
                    found.push(corner);
                }
            }
        }
        let [corner] = found[..] else {
            return None;
        };
        let at = |t: f64| [0, 1, 2].map(|i| (corner[i] + t * b.axis[i]) / 1000.0);
        Some(BlendEdge {
            size: b.radius / 1000.0,
            size2: b.radius / 1000.0,
            start: at(b.span.0),
            end: at(b.span.1),
            axis: Some((b.origin.map(|x| x / 1000.0), b.axis)),
            arc: None,
            features: b.features,
            step: None,
            size_on_left: false,
            foot: None,
            along: None,
        })
    }
}

/// The faces of a stored body that a fillet names as its own
/// ([`FILLET_FACE`]) and that give no edge, between an extruded curve's face
/// and another side ([`RolledOver`]); `order` as for [`blend_edges_ordered`].
pub fn rolled_over(body: &Body, ids: &[Vec<Vec<i64>>], order: &[u32]) -> Vec<RolledOver> {
    let whole = split::whole_faces(body, ids, order);
    let (body, ids) = whole
        .as_ref()
        .map_or((body, ids), |(b, i)| (b, i.as_slice()));
    let faces_of = edge_faces(body);
    let ranked = in_history_order(ids, order);
    let (fillets, _) = blend_faces(body, &ranked);
    let own = |f: usize| {
        ids.get(f)
            .into_iter()
            .flatten()
            .any(|n| n.first() == Some(&FILLET_FACE))
    };
    (0..body.faces.len())
        .filter(|&f| own(f) && !fillets.iter().any(|(g, _)| *g == f))
        .filter_map(|f| {
            let (o, axis, r) = cylinder_of(body, f)?;
            let mut sides: Vec<usize> = neighbours(body, &faces_of, f)
                .into_iter()
                .filter(|&(e, g)| {
                    g != f && is_line(body, e).is_some_and(|d| dot(d, axis).abs() > 1.0 - 1e-9)
                })
                .map(|(_, g)| g)
                .collect();
            sides.sort_unstable();
            sides.dedup();
            let [a, b] = sides[..] else {
                return None;
            };
            if made_later(&ranked, a, f) || made_later(&ranked, b, f) {
                return None;
            }
            [(a, b), (b, a)].into_iter().find_map(|(swept, other)| {
                let Side::Swept(curve) = side_of(body, swept, o, axis, r)? else {
                    return None;
                };
                Some(RolledOver {
                    ends: curve_ends(curve)?,
                    blend: lost_blend(body, &faces_of, ids, &ranked, f, [other, swept])?,
                })
            })
        })
        .collect()
}

/// The fillets of a stored body between an arc's face and another side,
/// which may have taken away a wall between them ([`Swallowed`]); `order` as
/// for [`blend_edges_ordered`].
pub fn swallowed_sides(body: &Body, ids: &[Vec<Vec<i64>>], order: &[u32]) -> Vec<Swallowed> {
    let whole = split::whole_faces(body, ids, order);
    let (body, ids) = whole
        .as_ref()
        .map_or((body, ids), |(b, i)| (b, i.as_slice()));
    let faces_of = edge_faces(body);
    let ranked = in_history_order(ids, order);
    let (fillets, _) = blend_faces(body, &ranked);
    fillets
        .iter()
        .filter_map(|&(f, edge)| {
            let (o, axis, r) = cylinder_of(body, f)?;
            let mut sides: Vec<usize> = neighbours(body, &faces_of, f)
                .into_iter()
                .filter(|&(e, g)| {
                    g != f && is_line(body, e).is_some_and(|d| dot(d, axis).abs() > 1.0 - 1e-9)
                })
                .map(|(_, g)| g)
                .collect();
            sides.sort_unstable();
            sides.dedup();
            let [a, b] = sides[..] else {
                return None;
            };
            if made_later(&ranked, a, f) || made_later(&ranked, b, f) {
                return None;
            }
            let known = |g: usize| side_of(body, g, o, axis, r).and_then(Known::of);
            [(a, b), (b, a)].into_iter().find_map(|(arc, other)| {
                let blend = lost_blend(body, &faces_of, ids, &ranked, f, [arc, other])?;
                matches!(blend.side, Known::Circle(..)).then_some(())?;
                Some(Swallowed {
                    blend,
                    other: known(other)?,
                    stored: BlendEdge {
                        features: features_of(ids, f),
                        ..edge
                    },
                })
            })
        })
        .collect()
}

/// The fillets of a stored body whose side a later fillet took away whole,
/// with those later fillets ([`Lost`]; mm, the edges come out in metres);
/// `order` as for [`blend_edges_ordered`].
pub fn lost_sides(body: &Body, ids: &[Vec<Vec<i64>>], order: &[u32]) -> Vec<Lost> {
    let whole = split::whole_faces(body, ids, order);
    let (body, ids) = whole
        .as_ref()
        .map_or((body, ids), |(b, i)| (b, i.as_slice()));
    let faces_of = edge_faces(body);
    let ranked = in_history_order(ids, order);
    let blend = |face: usize, side: usize, other: usize| {
        lost_blend(body, &faces_of, ids, &ranked, face, [side, other])
    };
    let (fillets, _) = blend_faces(body, &ranked);
    let stored = |face: usize| {
        fillets
            .iter()
            .find(|(g, _)| *g == face)
            .map(|&(_, e)| BlendEdge {
                features: features_of(ids, face),
                ..e
            })
    };
    (0..body.faces.len())
        .filter_map(|f| {
            let l = lost_side(body, &faces_of, &ranked, f)?;
            Some(Lost {
                first: blend(f, l.known, l.later)?,
                later: blend(l.later, l.beyond, f)?,
                stored: [stored(f), stored(l.later)],
            })
        })
        .collect()
}

/// The blend edges of [`blend_edges`] with their blend faces.
#[allow(clippy::type_complexity)]
fn blend_faces(
    body: &Body,
    ids: &[Vec<Vec<i64>>],
) -> (Vec<(usize, BlendEdge)>, Vec<(usize, BlendEdge)>) {
    let faces_of = edge_faces(body);
    let mut fillets = Vec::new();
    let mut chamfers = Vec::new();
    // The face each edge pushed so far came from.
    let (mut fillet_faces, mut chamfer_faces) = (Vec::new(), Vec::new());
    let mut current = 0;
    for (f, face) in body.faces.iter().enumerate() {
        fillet_faces.resize(fillets.len(), current);
        chamfer_faces.resize(chamfers.len(), current);
        current = f;
        // A rolling ball between curved faces (a wrapped letter's walls and
        // top): the edge it rounded from its spine and contact edges.
        if let Some(Surface::RollingBall {
            spine,
            needed,
            radius,
            ..
        }) = body.surfaces.get(face.surface)
        {
            // Round a blend of its own feature: it rounded no edge.
            if corners::round_own_blend(body, &faces_of, ids, f).is_some() {
                continue;
            }
            // All the way round (a drafted boss's foot): a closed edge.
            if let Some(edge) = corners::closed(body, &faces_of, ids, f, (spine, *needed), *radius)
            {
                fillets.push(edge);
            } else if let Some(edge) = rolling_edge(body, f, spine, *needed, *radius) {
                fillets.push(corners::curved(body, &faces_of, ids, f, &edge).unwrap_or(edge));
            }
            continue;
        }
        match body.surfaces.get(face.surface) {
            Some(Surface::Cone {
                origin,
                axis,
                radius,
                half_angle,
                ..
            }) if *half_angle == 0.0 => {
                let Some(axis) = unit(v3(*axis)) else {
                    continue;
                };
                // The side faces: across edges along the axis, planes
                // tangent to the cylinder, or cylinders along it touching
                // it (a rounded edge between a plane and an extruded arc,
                // or two extruded arcs, mitcad#2930). (A fillet whose side
                // a later fillet took away whole: [`lost_sides`].)
                let o = v3(*origin);
                let along_axis: Vec<(usize, usize)> = neighbours(body, &faces_of, f)
                    .into_iter()
                    .filter(|&(e, _)| {
                        is_line(body, e).is_some_and(|d| dot(d, axis).abs() > 1.0 - 1e-9)
                    })
                    .collect();
                // Its twin: a cylinder about the same axis of the same
                // radius, the other edge's fillet where the two took the
                // face between them away whole (a plate's end rounded in
                // full by two fillets of half its width, mitcad#2930). No
                // side; the face they took lay tangent to both where they
                // meet.
                let twin = |other: usize| {
                    cylinder_of(body, other).is_some_and(|(c, a, r)| {
                        let w = sub(c, o);
                        let off = sub(w, axis.map(|x| x * dot(w, axis)));
                        dot(a, axis).abs() > 1.0 - 1e-9
                            && dot(off, off).sqrt() < 1e-6
                            && (r - radius).abs() < 1e-6
                    })
                };
                let twins: Vec<(usize, usize)> = along_axis
                    .iter()
                    .copied()
                    .filter(|&(_, other)| other != f && twin(other))
                    .collect();
                // Which ways from the axis the sides across a face's edges
                // along it touch the cylinder ([`contact`]).
                let contacts = |g: usize| -> Vec<V> {
                    neighbours(body, &faces_of, g)
                        .into_iter()
                        .filter(|&(e, _)| {
                            is_line(body, e).is_some_and(|d| dot(d, axis).abs() > 1.0 - 1e-9)
                        })
                        .filter_map(|(_, h)| {
                            contact(side_of(body, h, o, axis, *radius)?, o, axis, *radius)
                        })
                        .collect()
                };
                // Twins of a full round: their sides touch the cylinder on
                // opposite sides of it, two radii apart (flat or round ones,
                // whichever way the stored surfaces' normals point,
                // mitcad#7117).
                let full_round = |own: &[V]| {
                    let &[(_, twin_face)] = &twins[..] else {
                        return false;
                    };
                    let theirs = contacts(twin_face);
                    own.iter()
                        .any(|&n| theirs.iter().any(|&m| dot(n, m) < -1.0 + 1e-9))
                };
                let round = full_round(&contacts(f));
                let mut sides: Vec<(usize, Side)> = Vec::new();
                for &(e, other) in &along_axis {
                    // (One it meets in several edges is one side.)
                    if other != f
                        && !(round && twin(other))
                        && !sides.iter().any(|(g, _)| *g == other)
                        && let Some(side) = side_of(body, other, o, axis, *radius)
                    {
                        // Another fillet of the same feature is no wall that
                        // stood before it: the two took the wall between
                        // them away whole, which lay tangent to both where
                        // they meet (mitcad#7117: a step's 20 mm wall between
                        // a convex and a concave fillet of 10 mm, whose
                        // edges were given 10 mm off).
                        let side = if same_fillet(ids, f, other)
                            && matches!(side, Side::Circle(..))
                            && let Some((m, n)) = tangent_at(body, e, o, axis)
                        {
                            Side::Plane(m, n)
                        } else {
                            side
                        };
                        sides.push((other, side));
                    }
                }
                // The face taken away: tangent to the cylinder along the
                // edge the twins share, square to the way from the axis.
                let lost = || -> Option<(usize, (V, V))> {
                    let &[(e, other)] = &twins[..] else {
                        return None;
                    };
                    Some((other, tangent_at(body, e, o, axis)?))
                };
                if round
                    && let [(a, side)] = sides[..]
                    && let Some((other, (m, n))) = lost()
                    && let Some(line) = sides_meet(side, Side::Plane(m, n), o, axis)
                    && let Some((s, e)) =
                        original_edge_along(body, &faces_of, ids, f, [a, other], line)
                {
                    fillets.push(BlendEdge {
                        size: radius / 1000.0,
                        size2: radius / 1000.0,
                        start: s.map(|x| x / 1000.0),
                        end: e.map(|x| x / 1000.0),
                        axis: Some((v3(*origin).map(|x| x / 1000.0), axis)),
                        arc: None,
                        features: [None; 4],
                        step: None,
                        size_on_left: false,
                        foot: None,
                        along: None,
                    });
                    continue;
                }
                if let [(a, sa), (b, sb)] = sides[..]
                    && a != b
                    && let Some(line) = sides_meet(sa, sb, o, axis)
                    && let Some((s, e)) = original_edge_along(body, &faces_of, ids, f, [a, b], line)
                {
                    fillets.push(BlendEdge {
                        size: radius / 1000.0,
                        size2: radius / 1000.0,
                        start: s.map(|x| x / 1000.0),
                        end: e.map(|x| x / 1000.0),
                        axis: Some((v3(*origin).map(|x| x / 1000.0), axis)),
                        arc: None,
                        features: [None; 4],
                        step: None,
                        size_on_left: false,
                        foot: None,
                        along: None,
                    });
                }
            }
            Some(Surface::Plane { .. }) => {
                // A four-sided strip: two opposite neighbours are planes
                // meeting on a line parallel to the strip.
                let edges: Vec<usize> = face.loops.iter().flatten().map(|c| c.edge).collect();
                if face.loops.len() != 1 || edges.len() != 4 {
                    continue;
                }
                let n = neighbours(body, &faces_of, f);
                let long: Vec<(usize, usize)> = n
                    .iter()
                    .copied()
                    .filter(|&(e, _)| is_line(body, e).is_some())
                    .collect();
                for (i, &(e1, a)) in long.iter().enumerate() {
                    for &(e2, b) in &long[i + 1..] {
                        let (Some(d1), Some(d2)) = (is_line(body, e1), is_line(body, e2)) else {
                            continue;
                        };
                        if dot(d1, d2).abs() < 1.0 - 1e-9 || a == b {
                            continue;
                        }
                        let (Some(pa), Some(pb)) = (plane_of(body, a), plane_of(body, b)) else {
                            continue;
                        };
                        // Two parallel planes facing the same way: the
                        // chamfer took the wall between them away whole
                        // (as deep as the wall); the edge was where the
                        // higher plane met the wall, which stood along their
                        // normal on the strip's edge on the lower plane (as
                        // an extruded pocket's wall stands).
                        let used_up = || {
                            let (na, nb) = (outward(body, a)?, outward(body, b)?);
                            if dot(na, nb) < 1.0 - 1e-9 {
                                return None;
                            }
                            let rise = dot(sub(pa.0, pb.0), na);
                            if rise.abs() < TOL {
                                return None;
                            }
                            let lower = if rise > 0.0 { e2 } else { e1 };
                            let v = body.edges.get(lower)?;
                            let p = v3(body.vertices.get(v.vertices[0])?.point);
                            let up = rise.abs();
                            Some(([0, 1, 2].map(|i| p[i] + up * na[i]), d1))
                        };
                        let Some(line) = meet(pa, pb).or_else(used_up) else {
                            continue;
                        };
                        if dot(line.1, d1).abs() < 1.0 - 1e-9 {
                            continue;
                        }
                        // The chamfer's distance on each side: from the
                        // line to the strip's edge on that face.
                        let dist = |e: usize| {
                            let v = &body.edges[e];
                            let p = v3(body.vertices[v.vertices[0]].point);
                            let w = sub(p, line.0);
                            let along = dot(w, line.1);
                            (dot(w, w) - along * along).max(0.0).sqrt()
                        };
                        let (da, db) = (dist(e1), dist(e2));
                        if da < 1e-6 || db < 1e-6 {
                            continue;
                        }
                        let edge = match meet(pa, pb) {
                            Some(_) => original_edge(body, &faces_of, ids, f, [a, b]),
                            None => original_edge_along(body, &faces_of, ids, f, [a, b], line),
                        };
                        // The wall taken away whole: its foot, the higher
                        // face's strip edge lowered onto the lower face.
                        let foot = || -> Option<Foot> {
                            meet(pa, pb).is_none().then_some(())?;
                            let na = outward(body, a)?;
                            let rise = dot(sub(pa.0, pb.0), na);
                            let (high, low) = if rise > 0.0 { (e1, e2) } else { (e2, e1) };
                            let point = |edge: usize| {
                                let v = body.edges.get(edge)?;
                                Some(v3(body.vertices.get(v.vertices[0])?.point))
                            };
                            let (ph, pl) = (point(high)?, point(low)?);
                            let up = rise.abs();
                            let q = sub(ph, na.map(|x| x * up));
                            let foot_line = (q, line.1);
                            let (mut s, mut e) =
                                original_edge_along(body, &faces_of, ids, f, [a, b], foot_line)?;
                            // The pocket's side: from the wall across to
                            // the strip's edge on the lower face.
                            let w = sub(pl, q);
                            let along = dot(w, line.1);
                            let across = sub(w, line.1.map(|x| x * along));
                            let run = dot(across, across).sqrt();
                            let across = unit(across)?;
                            let t = unit(sub(e, s))?;
                            // The wall (up, along the faces' normal) on
                            // the edge's left, seen from the pocket.
                            if dot(cross(across, t), na) < 0.0 {
                                std::mem::swap(&mut s, &mut e);
                            }
                            let m = |p: V| p.map(|x| x / 1000.0);
                            Some(Foot {
                                start: m(s),
                                end: m(e),
                                arc: None,
                                size: up / 1000.0,
                                size2: run / 1000.0,
                            })
                        };
                        if let Some((mut s, mut e)) = edge {
                            // The edge runs with face a (its distance the
                            // edge's `size`) on its left, seen from outside
                            // face a: the face lies off the line towards
                            // the strip's edge on it.
                            let into_a = {
                                let v = &body.edges[e1];
                                let p = v3(body.vertices[v.vertices[0]].point);
                                let w = sub(p, line.0);
                                let along = dot(w, line.1);
                                sub(w, line.1.map(|x| x * along))
                            };
                            let sided = match (outward(body, a), unit(sub(e, s))) {
                                (Some(out), Some(t)) => {
                                    if dot(cross(out, t), into_a) < 0.0 {
                                        std::mem::swap(&mut s, &mut e);
                                    }
                                    true
                                }
                                _ => false,
                            };
                            chamfers.push(BlendEdge {
                                size: da / 1000.0,
                                size2: db / 1000.0,
                                start: s.map(|x| x / 1000.0),
                                end: e.map(|x| x / 1000.0),
                                axis: None,
                                arc: None,
                                features: [None; 4],
                                step: None,
                                size_on_left: sided,
                                foot: foot(),
                                along: None,
                            });
                        }
                    }
                }
            }
            Some(Surface::Torus {
                center,
                axis,
                major,
                minor,
                ..
            }) => {
                let Some(axis) = unit(v3(*axis)) else {
                    continue;
                };
                let (c, r) = (v3(*center), *minor);
                // Round a blend of its own feature: it rounded no edge.
                if corners::round_own_blend(body, &faces_of, ids, f).is_some() {
                    continue;
                }
                if let Some(rim) = circle_rim(body, &faces_of, f, c, axis, false)
                    // Tangent to the plane along its circle of the
                    // torus's major radius, and to the cylinder.
                    && (rim.plane_radius - major).abs() < TOL
                    && (dot(sub(rim.plane_centre, c), axis).abs() - r).abs() < TOL
                    && ((rim.cylinder_radius - major).abs() - r).abs() < TOL
                    && let Some(edge) = rim.edge(body, r, r, cut_round(body, &faces_of, ids, f), false)
                {
                    fillets.push(corners::circular(body, &faces_of, ids, f, &edge).unwrap_or(edge));
                } else if let Some(edge) = torus_edge(body, &faces_of, f, c, axis, *major, r) {
                    // Between other faces about its axis (a cylinder and a
                    // cone, two cones, a cone and a plane).
                    fillets.push(corners::circular(body, &faces_of, ids, f, &edge).unwrap_or(edge));
                }
            }
            Some(Surface::Cone { origin, axis, .. }) => {
                let Some(axis) = unit(v3(*axis)) else {
                    continue;
                };
                if let Some(rim) = circle_rim(body, &faces_of, f, v3(*origin), axis, true) {
                    // Its distances: on the plane, as far as the radii
                    // differ; on the cylinder, as far from the plane (on a
                    // taper, [`Rim::along`]).
                    let (d, h) = rim.sizes.unwrap_or_else(|| {
                        let d = (rim.plane_radius - rim.cylinder_radius).abs();
                        let h = rim.along.unwrap_or_else(|| {
                            dot(sub(rim.cylinder_centre, rim.plane_centre), axis).abs()
                        });
                        (d, h)
                    });
                    if d > TOL
                        && h > TOL
                        && let Some(edge) =
                            rim.edge(body, d, h, cut_round(body, &faces_of, ids, f), true)
                    {
                        chamfers.push(edge);
                    }
                } else if let Some(edge) = cone_edge(body, &faces_of, f, v3(*origin), axis) {
                    // Its sides rounded by later fillets.
                    chamfers.push(edge);
                }
            }
            _ => {}
        }
    }
    fillet_faces.resize(fillets.len(), current);
    chamfer_faces.resize(chamfers.len(), current);
    join_crossing_arcs(&mut chamfers);
    (
        fillet_faces.into_iter().zip(fillets).collect(),
        chamfer_faces.into_iter().zip(chamfers).collect(),
    )
}

/// A chamfer's circular edge that a straight edge of its chain ran into
/// across the circle, not tangent to it (a square pocket's side into a
/// round relief drilled at its corner, mitcad#2930): the straight edge
/// ended where its line crosses the circle ([`end_on`]), and so did the
/// circular one, which [`Rim::edge`] reads from the cone's circle on the
/// plane scaled onto the cylinder (right only where the line runs into it
/// tangent). Its ends are moved onto the straight edges' ends that lie on
/// its circle, within twice the chamfer's larger distance of them (how far
/// the two readings differ there), its sweep changed by as much (metres).
fn join_crossing_arcs(edges: &mut [BlendEdge]) {
    let dist = |p: V, q: V| {
        let d = sub(p, q);
        dot(d, d).sqrt()
    };
    let ends: Vec<V> = edges
        .iter()
        .filter(|e| e.arc.is_none() && e.axis.is_none() && e.along.is_none() && e.step.is_none())
        .flat_map(|e| [e.start, e.end])
        .collect();
    let tol = 10.0 * TOL / 1000.0;
    for e in edges.iter_mut() {
        let Some(arc) = e.arc else {
            continue;
        };
        if e.step.is_some() || e.foot.is_some() || dist(e.start, e.end) < tol {
            continue;
        }
        let (c, n, r) = (arc.centre, arc.normal, arc.radius);
        let reach = 2.0 * e.size.max(e.size2);
        let on_circle = |p: V| {
            let d = sub(p, c);
            let h = dot(d, n);
            h.abs() < tol && ((dot(d, d) - h * h).max(0.0).sqrt() - r).abs() < tol
        };
        let near = |q: V| {
            ends.iter()
                .copied()
                .filter(|&p| on_circle(p) && dist(p, q) > tol && dist(p, q) < reach)
                .min_by(|&p, &s| dist(p, q).total_cmp(&dist(s, q)))
        };
        let (s, t) = (near(e.start), near(e.end));
        if s.is_none() && t.is_none() {
            continue;
        }
        let (start, end) = (s.unwrap_or(e.start), t.unwrap_or(e.end));
        // Angles about the normal from the old start; the sense the arc
        // runs in from its direction at its middle.
        let Some(u) = unit(sub(e.start, c)) else {
            continue;
        };
        let w = cross(n, u);
        let angle = |p: V| {
            let d = sub(p, c);
            dot(d, w).atan2(dot(d, u))
        };
        let sense = if dot(cross(n, sub(arc.mid, c)), arc.direction) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        // How far each end turned (the old start at 0, the old end a sweep
        // on), each by less than half a turn.
        let turned = |from: f64, to: f64| {
            let mut d = to - from;
            while d > std::f64::consts::PI {
                d -= std::f64::consts::TAU;
            }
            while d <= -std::f64::consts::PI {
                d += std::f64::consts::TAU;
            }
            d
        };
        let old_sweep = arc.length / r;
        let a0 = angle(start);
        let a1 = sense * old_sweep + turned(sense * old_sweep, angle(end));
        let sweep = (a1 - a0) * sense;
        if !(sweep > 1e-9 && sweep <= std::f64::consts::TAU + 1e-9) {
            continue;
        }
        let am = a0 + sense * sweep / 2.0;
        let mid: V = [0, 1, 2].map(|i| c[i] + r * (am.cos() * u[i] + am.sin() * w[i]));
        let Some(direction) = unit(cross(n, sub(mid, c))) else {
            continue;
        };
        e.start = start;
        e.end = end;
        e.arc = Some(Arc {
            mid,
            length: r * sweep,
            direction: direction.map(|x| x * sense),
            ..arc
        });
    }
}

/// Blend edges on one circle (centre, axis and radius) of one size, named
/// by the same features (pieces of one blend, not two blends of a size on
/// parts of one circle), where
/// one of them goes all the way round ([`cut_round`]): the pieces of one
/// blend round that circle, which later features split (a collar's bore
/// chamfered, then cut in two bodies), all made on the one whole circle;
/// it is kept once. Over all the stored bodies' edges (metres).
pub fn whole_circles(edges: Vec<BlendEdge>) -> Vec<BlendEdge> {
    let m = 1e-3 * TOL;
    let near = |a: V, b: V| dot(sub(a, b), sub(a, b)).sqrt() < m;
    let same = |a: &BlendEdge, b: &BlendEdge| match (a.arc, b.arc) {
        (Some(p), Some(q)) => {
            near(p.centre, q.centre)
                && dot(p.normal, q.normal).abs() > 1.0 - 1e-9
                && (p.radius - q.radius).abs() < m
                && (a.size - b.size).abs() < m
                && (a.size2 - b.size2).abs() < m
                // Of one blend: the same features name them.
                && a.features == b.features
        }
        _ => false,
    };
    let whole = |e: &BlendEdge| {
        e.arc
            .is_some_and(|a| (a.length - std::f64::consts::TAU * a.radius).abs() < m)
    };
    let mut out: Vec<BlendEdge> = Vec::new();
    for e in &edges {
        if !whole(e) && edges.iter().any(|o| whole(o) && same(e, o)) {
            continue;
        }
        if whole(e) && out.iter().any(|o| whole(o) && same(e, o)) {
            continue;
        }
        out.push(*e);
    }
    out
}

/// The edges of a stored body between its faces `a` and `b` (metres), as a
/// blend of `size` made on them would have them: a line from its start to
/// its end, a circle or an arc of one (mitcad#2929: a fillet that failed
/// in the file names its edges by the faces they lie between, which the
/// stored bodies keep). Another curve (an ellipse, a spline) by its ends,
/// its middle along it and its length ([`BlendEdge::along`]). None where
/// an edge there cannot be evaluated.
pub fn edges_between(body: &Body, a: usize, b: usize, size: f64) -> Option<Vec<BlendEdge>> {
    let faces_of = edge_faces(body);
    let mut out = Vec::new();
    for (e, faces) in faces_of.iter().enumerate() {
        if a == b || !faces.contains(&a) || !faces.contains(&b) {
            continue;
        }
        let edge = body.edges.get(e)?;
        let curve = body.curves.get(edge.curve)?;
        let m = |t: f64| v3(curve.eval(t)).map(|x| x / 1000.0);
        let plain = BlendEdge {
            size,
            size2: size,
            start: m(edge.t[0]),
            end: m(edge.t[1]),
            axis: None,
            arc: None,
            features: [None; 4],
            step: None,
            size_on_left: false,
            foot: None,
            along: None,
        };
        if is_line(body, e).is_some() {
            out.push(plain);
        } else if let Some((centre, _, radius)) = circle_of(body, e) {
            let whole = (edge.t[1] - edge.t[0]).abs() < 1e-9;
            out.push(circle_edge(body, e, centre, radius, size * 1000.0, whole)?);
        } else {
            out.push(BlendEdge {
                along: Some(along_curve(m, edge.t)?),
                ..plain
            });
        }
    }
    Some(out)
}

/// A curve's middle along it and its length (metres) over `t` (`at`
/// giving its points, metres), from a fine polyline of it; None where a
/// point is not a number.
fn along_curve(at: impl Fn(f64) -> V, t: [f64; 2]) -> Option<Along> {
    const STEPS: usize = 256;
    let points: Vec<V> = (0..=STEPS)
        .map(|k| at(t[0] + (t[1] - t[0]) * k as f64 / STEPS as f64))
        .collect();
    middle_along(&points)
}

/// The middle along a polyline and its length; None where a point is not a
/// number.
fn middle_along(points: &[V]) -> Option<Along> {
    if points.iter().flatten().any(|x| !x.is_finite()) {
        return None;
    }
    let lengths: Vec<f64> = points
        .windows(2)
        .map(|w| dot(sub(w[1], w[0]), sub(w[1], w[0])).sqrt())
        .collect();
    let length: f64 = lengths.iter().sum();
    let mut run = 0.0;
    for (k, l) in lengths.iter().enumerate() {
        if run + l >= length / 2.0 {
            let s = if *l > 0.0 {
                (length / 2.0 - run) / l
            } else {
                0.0
            };
            let (p, q) = (points[k], points[k + 1]);
            return Some(Along {
                mid: [0, 1, 2].map(|i| p[i] + s * (q[i] - p[i])),
                length,
                round: None,
            });
        }
        run += l;
    }
    None
}

/// How far apart (mm) points of the stored bodies may lie and be one.
const TOL: f64 = 1e-5;

/// A surface's kind in words.
fn kind_of(body: &Body, face: usize) -> &'static str {
    match body
        .faces
        .get(face)
        .and_then(|f| body.surfaces.get(f.surface))
    {
        Some(Surface::Plane { .. }) => "flat",
        Some(Surface::Cone { half_angle, .. }) if *half_angle == 0.0 => "cylindrical",
        Some(Surface::Cone { .. }) => "conical",
        Some(Surface::Sphere { .. }) => "spherical",
        Some(Surface::Torus { .. }) => "toroidal",
        Some(Surface::BSpline(_)) => "spline",
        Some(Surface::RollingBall { .. }) => "rolling-ball",
        _ => "other",
    }
}

/// Each face of a body in words, for a blend whose edges are not found:
/// its kind, and for a cylindrical face the kinds of the faces beside it
/// (across its straight edges) and at its ends (across the others).
pub fn face_descriptions(body: &Body) -> Vec<String> {
    let faces_of = edge_faces(body);
    (0..body.faces.len())
        .map(|f| {
            let kind = kind_of(body, f);
            if kind != "cylindrical" {
                return kind.to_owned();
            }
            let (mut sides, mut ends): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
            for (e, o) in neighbours(body, &faces_of, f) {
                let k = kind_of(body, o);
                if is_line(body, e).is_some() {
                    sides.push(k);
                } else {
                    ends.push(k);
                }
            }
            sides.sort_unstable();
            ends.sort_unstable();
            format!(
                "cylindrical between {} and ending on {}",
                if sides.is_empty() {
                    "nothing".to_owned()
                } else {
                    sides.join(" and ")
                },
                if ends.is_empty() {
                    "nothing".to_owned()
                } else {
                    ends.join(" and ")
                }
            )
        })
        .collect()
}

/// A circle edge's circle: its centre, unit normal and radius (mm).
fn circle_of(body: &Body, edge: usize) -> Option<(V, V, f64)> {
    match body.curves.get(body.edges.get(edge)?.curve)? {
        Curve::Ellipse {
            center,
            normal,
            major,
            minor,
            ..
        } if (major - minor).abs() <= 1e-9 * major.max(1.0) => {
            Some((v3(*center), unit(v3(*normal))?, *major))
        }
        _ => None,
    }
}

/// How far a point lies from a line through `origin` along unit `axis`.
fn off_axis(p: V, origin: V, axis: V) -> f64 {
    let w = sub(p, origin);
    let along = dot(w, axis);
    (dot(w, w) - along * along).max(0.0).sqrt()
}

/// A blend face about an axis between a plane across the axis and a
/// cylinder about it: its edge on the plane, that circle, and the
/// cylinder's radius and its circle on the face (mm).
struct Rim {
    plane_edge: usize,
    /// The plane's face (none where the blend took it away whole).
    plane_face: Option<usize>,
    plane_centre: V,
    plane_radius: f64,
    cylinder_radius: f64,
    cylinder_centre: V,
    /// Where the second face is a cone (a taper) rather than a cylinder:
    /// the blend's distance along it from the edge (mm).
    along: Option<f64>,
    /// The blend's two distances where the circles left do not give them
    /// (a step's ring taken away whole: the ring's width and the
    /// chamfer's run along the axis).
    sizes: Option<(f64, f64)>,
    /// A chamfer that took a step's ring away whole ([`Step`]): the unit
    /// direction towards the ring and its slope.
    step: Option<(V, f64)>,
    /// A chamfer's cone between two parallel planes (the wall taken away
    /// whole): from the higher plane's circle to the lower one's centre,
    /// for the other reading, the wall's foot ([`Foot`]).
    foot_shift: Option<V>,
}

impl Rim {
    /// The edge the blend was made on (metres): the circle where the
    /// cylinder met the plane, as far round as the blend's edge on the
    /// plane, `size` the blend's; with `whole` (a later feature cut the
    /// blend's face back, [`cut_round`]) the whole circle from there.
    /// With `plane_left` (a chamfer) the edge runs with the plane's face on
    /// its left, seen from outside that face: where the replay measures a
    /// chamfer's distance (its first distance; a distance and angle's
    /// distance, the angle from that face) when the file sets no side.
    fn edge(
        &self,
        body: &Body,
        size: f64,
        size2: f64,
        whole: bool,
        plane_left: bool,
    ) -> Option<BlendEdge> {
        let e = body.edges.get(self.plane_edge)?;
        let curve = body.curves.get(e.curve)?;
        let (_, normal, _) = circle_of(body, self.plane_edge)?;
        let [t0, t1] = e.t;
        let sweep = (t1 - t0).abs();
        if !(sweep > 1e-9 && sweep <= std::f64::consts::TAU + 1e-9) {
            return None;
        }
        let (t1, sweep) = if whole {
            (
                t0 + std::f64::consts::TAU * (t1 - t0).signum(),
                std::f64::consts::TAU,
            )
        } else {
            (t1, sweep)
        };
        let k = self.cylinder_radius / self.plane_radius;
        let c = self.plane_centre;
        let at = |t: f64| {
            let p = v3(curve.eval(t));
            [0, 1, 2].map(|i| c[i] + (p[i] - c[i]) * k)
        };
        let (mut start, mut end, mid) = (at(t0), at(t1), at((t0 + t1) / 2.0));
        let sense = if t1 > t0 { 1.0 } else { -1.0 };
        let mut direction = unit(cross(normal, sub(mid, c)))?.map(|x| x * sense);
        // The plane's face lies off the edge towards its circle on the
        // plane (outwards where that circle is the larger).
        let mut sided = false;
        if plane_left && let Some(out) = self.plane_face.and_then(|f| outward(body, f)) {
            let towards = if self.plane_radius > self.cylinder_radius {
                1.0
            } else {
                -1.0
            };
            let left = dot(cross(out, direction), sub(mid, c)) * towards;
            if left < 0.0 {
                direction = direction.map(|x| -x);
                std::mem::swap(&mut start, &mut end);
            }
            // (`size` is the distance on the plane where it is the radii's
            // difference, not a step's ring.)
            sided = self.sizes.is_none() && self.step.is_none();
        }
        let m = |p: V| p.map(|x| x / 1000.0);
        // The wall taken away whole: the other reading, the higher plane's
        // circle lowered onto the lower plane (the wall's foot), running
        // with the wall on its left seen from the pocket, `size` up it.
        let foot = self.foot_shift.filter(|_| plane_left).and_then(|shift| {
            let lowered = |p: V| [0, 1, 2].map(|i| p[i] + shift[i]);
            let fc = lowered(c);
            let fat = |t: f64| lowered(v3(curve.eval(t)));
            let (mut fs, mut fe, fm) = (fat(t0), fat(t1), fat((t0 + t1) / 2.0));
            let mut t = unit(cross(normal, sub(fm, fc)))?.map(|x| x * sense);
            // The pocket's side: from the wall's circle towards the
            // strip's circle on the lower plane.
            let across =
                unit(sub(fm, fc))?.map(|x| x * (self.cylinder_radius - self.plane_radius).signum());
            let up = unit(shift.map(|x| -x))?;
            if dot(cross(across, t), up) < 0.0 {
                t = t.map(|x| -x);
                std::mem::swap(&mut fs, &mut fe);
            }
            Some(Foot {
                start: m(fs),
                end: m(fe),
                arc: Some(Arc {
                    centre: m(fc),
                    normal,
                    radius: self.plane_radius / 1000.0,
                    mid: m(fm),
                    length: self.plane_radius * sweep / 1000.0,
                    direction: t,
                }),
                size: dot(shift, normal).abs() / 1000.0,
                size2: (self.plane_radius - self.cylinder_radius).abs() / 1000.0,
            })
        });
        Some(BlendEdge {
            size: size / 1000.0,
            size2: size2 / 1000.0,
            start: m(start),
            end: m(end),
            axis: None,
            arc: Some(Arc {
                centre: m(c),
                normal,
                radius: self.cylinder_radius / 1000.0,
                mid: m(mid),
                length: self.cylinder_radius * sweep / 1000.0,
                direction,
            }),
            features: [None; 4],
            step: self.step.map(|(toward, slope)| Step { toward, slope }),
            size_on_left: sided,
            foot,
            along: None,
        })
    }
}

/// Whether a blend face about an axis borders a face a later feature made
/// ([`made_later`]): that feature cut the blend back after it was made (a
/// chamfer round a disc's rim, then the teeth cut into it), and the
/// circular edge it was made on went all the way round.
fn cut_round(body: &Body, faces_of: &[Vec<usize>], ids: &[Vec<Vec<i64>>], face: usize) -> bool {
    neighbours(body, faces_of, face)
        .into_iter()
        .any(|(_, other)| made_later(ids, other, face))
}

/// A planar face's outward normal: its plane's, turned where the face is
/// reversed.
fn outward(body: &Body, face: usize) -> Option<V> {
    let (_, n) = plane_of(body, face)?;
    Some(if body.faces.get(face)?.reversed {
        n.map(|x| -x)
    } else {
        n
    })
}

/// The plane and cylinder a face about an axis lies between ([`Rim`]):
/// one circle edge about the axis shared with a plane across it, and
/// circle edges about it shared with one cylinder about it. With
/// `used_up` (a chamfer's cone), also a face whose cylinder the blend took
/// away whole (a chamfer as deep as the wall it was made on): two circle
/// edges about the axis on two parallel planes facing the same way, at
/// different heights; the blend's edge was on the higher plane (along
/// their outward normal), the cylinder's radius the lower circle's. That is
/// exact where the chamfer was as deep as the wall; a deeper one ran on into
/// the lower face, its sizes then differ from the feature's, and the
/// feature's edges are not found *(the private corpus: four parts whose
/// pockets' walls a chamfer of their depth took away)*.
fn circle_rim(
    body: &Body,
    faces_of: &[Vec<usize>],
    face: usize,
    at: V,
    axis: V,
    used_up: bool,
) -> Option<Rim> {
    let coaxial = |centre: V, normal: V| {
        dot(normal, axis).abs() > 1.0 - 1e-9 && off_axis(centre, at, axis) < TOL
    };
    // The circle edges on planes across the axis: edge, centre, radius,
    // face.
    let mut planes: Vec<(usize, V, f64, usize)> = Vec::new();
    // The circle edges on cylinders about the axis (each on its own
    // cylinder's radius): edge, centre, radius, face.
    let mut cylinders: Vec<(usize, V, f64, usize)> = Vec::new();
    // With `used_up`, the circle edges on cones about the axis: edge,
    // centre, radius, the cone's origin, unit axis, radius and half angle.
    #[allow(clippy::type_complexity)]
    let mut tapers: Vec<(usize, V, f64, V, V, f64, f64)> = Vec::new();
    for (e, other) in neighbours(body, faces_of, face) {
        let Some((centre, _, radius)) = circle_of(body, e).filter(|c| coaxial(c.0, c.1)) else {
            continue;
        };
        match body.surfaces.get(body.faces[other].surface)? {
            Surface::Plane { normal: n, .. } => {
                if dot(unit(v3(*n))?, axis).abs() < 1.0 - 1e-9 {
                    continue;
                }
                if !planes.iter().any(|p| p.0 == e) {
                    planes.push((e, centre, radius, other));
                }
            }
            Surface::Cone {
                origin,
                axis: a,
                radius: rc,
                half_angle,
                ..
            } if *half_angle == 0.0 => {
                let a = unit(v3(*a))?;
                if dot(a, axis).abs() < 1.0 - 1e-9 || off_axis(v3(*origin), at, axis) > TOL {
                    continue;
                }
                // The cylinder's circle on the face (its radius is the
                // cylinder's).
                if (radius - rc).abs() > TOL {
                    continue;
                }
                if !cylinders.iter().any(|c| c.0 == e) {
                    cylinders.push((e, centre, *rc, other));
                }
            }
            // A taper about the axis (a pipe thread's cone): its origin,
            // axis, radius there and half angle, with the shared circle.
            Surface::Cone {
                origin,
                axis: a,
                radius: rc,
                half_angle,
                ..
            } if used_up => {
                let a = unit(v3(*a))?;
                if dot(a, axis).abs() < 1.0 - 1e-9 || off_axis(v3(*origin), at, axis) > TOL {
                    continue;
                }
                if !tapers.iter().any(|t| t.0 == e) {
                    tapers.push((e, centre, radius, v3(*origin), a, *rc, *half_angle));
                }
            }
            _ => {}
        }
    }
    // One cylinder's radius, or (used up) the two of a step.
    let mut radii: Vec<f64> = Vec::new();
    for c in &cylinders {
        if !radii.iter().any(|r| (r - c.2).abs() <= TOL) {
            radii.push(c.2);
        }
    }
    let cylinder = match radii[..] {
        [r] => cylinders
            .iter()
            .rev()
            .find(|c| (c.2 - r).abs() <= TOL)
            .map(|c| (c.2, c.1)),
        _ => None,
    };
    let mut along = None;
    let mut sizes = None;
    let mut step = None;
    let mut foot_shift = None;
    let (plane_edge, plane_centre, plane_radius, cylinder_radius, cylinder_centre) =
        match (cylinder, &planes[..]) {
            // Two edges on planes: not one rim.
            (Some((r, c)), [(e, centre, radius, _)]) => (*e, *centre, *radius, r, c),
            // A chamfer between a plane across the axis and a taper about
            // it (a pipe thread's cone): the edge was the circle where the
            // plane meets the taper (its radius `radius + h tan(half_angle)`
            // at the plane's height `h` along its axis). Its second distance
            // is the one it would have on a face square to the plane, by
            // its own slope (rise over run between its two circles): the
            // file's angle chamfer (a distance on the plane and an angle to
            // it) does not reach the taper at that distance times the
            // angle's tangent.
            (None, [(e, centre, radius, _)])
                if used_up && cylinders.is_empty() && tapers.len() == 1 =>
            {
                let (_, tc, tr, origin, a, rc, half_angle) = tapers[0];
                let h = dot(sub(*centre, origin), a);
                let edge_radius = rc + h * half_angle.tan();
                let rise = dot(sub(tc, *centre), axis).abs();
                let run = (radius - tr).abs();
                if run < TOL {
                    return None;
                }
                along = Some((radius - edge_radius).abs() * rise / run);
                (*e, *centre, *radius, edge_radius, tc)
            }
            (None, [p, q]) if used_up && p.3 != q.3 => {
                let (np, nq) = (outward(body, p.3)?, outward(body, q.3)?);
                if dot(np, nq) < 1.0 - 1e-9 {
                    return None;
                }
                let rise = dot(sub(p.1, q.1), np);
                if rise.abs() < TOL {
                    return None;
                }
                let (upper, lower) = if rise > 0.0 { (p, q) } else { (q, p) };
                foot_shift = Some(sub(lower.1, upper.1));
                (upper.0, upper.1, upper.2, lower.2, lower.1)
            }
            // A cone between two cylinders of a step whose ring the chamfer
            // took away whole (wider than the ring): the edge lay on the
            // cylinder that remains, the step's inner one in a bore (the
            // larger cylinder facing in), its outer one on a shaft, at the
            // chamfer's distance on it from the chamfer's circle there,
            // towards the ring ([`Step`]; the feature's sizes give it). Given
            // as that circle with the ring's width and the chamfer's run
            // along the axis.
            (None, []) if used_up && radii.len() == 2 && cylinders.len() == 2 => {
                let (p, q) = (&cylinders[0], &cylinders[1]);
                let (big, small) = if p.2 > q.2 { (p, q) } else { (q, p) };
                let (stays, gone) = if body.faces.get(big.3)?.reversed {
                    (small, big)
                } else {
                    (big, small)
                };
                let rise = dot(sub(gone.1, stays.1), axis);
                let ring = (big.2 - small.2).abs();
                if rise.abs() < TOL || ring < TOL {
                    return None;
                }
                let toward = axis.map(|x| x * rise.signum());
                step = Some((toward, ring / rise.abs()));
                sizes = Some((ring, rise.abs()));
                (stays.0, stays.1, stays.2, stays.2, stays.1)
            }
            _ => return None,
        };
    let plane_face = planes.iter().find(|p| p.0 == plane_edge).map(|p| p.3);
    (plane_radius > TOL).then_some(Rim {
        plane_edge,
        plane_face,
        plane_centre,
        plane_radius,
        cylinder_radius,
        cylinder_centre,
        along,
        sizes,
        step,
        foot_shift,
    })
}

/// A face about an axis seen in the half plane through it (`r` from the
/// axis, `z` along it from `centre`): the line `n·(r, z) = d` (`n` a unit
/// vector) a plane across the axis, a cylinder or a cone about it makes;
/// for a cone both senses of its angle (which way it widens is read from
/// the fillet it touches).
fn profile_lines(body: &Body, face: usize, centre: V, axis: V) -> Vec<([f64; 2], f64)> {
    let Some(surface) = body
        .faces
        .get(face)
        .and_then(|f| body.surfaces.get(f.surface))
    else {
        return Vec::new();
    };
    match surface {
        Surface::Plane { origin, normal, .. } => match unit(v3(*normal)) {
            Some(n) if dot(n, axis).abs() > 1.0 - 1e-9 => {
                vec![([0.0, 1.0], dot(sub(v3(*origin), centre), axis))]
            }
            _ => Vec::new(),
        },
        Surface::Cone {
            origin,
            axis: a,
            radius,
            half_angle,
            ..
        } => {
            let Some(a) = unit(v3(*a)) else {
                return Vec::new();
            };
            let o = v3(*origin);
            if dot(a, axis).abs() < 1.0 - 1e-9 || off_axis(o, centre, axis) > TOL {
                return Vec::new();
            }
            if *half_angle == 0.0 {
                return vec![([1.0, 0.0], *radius)];
            }
            // r = radius + k (z - zo), the sense of k either way.
            let zo = dot(sub(o, centre), axis);
            [1.0, -1.0]
                .into_iter()
                .map(|s| {
                    let k = s * half_angle.tan();
                    let len = (1.0 + k * k).sqrt();
                    ([1.0 / len, -k / len], (radius - k * zo) / len)
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// A fillet's toroidal face (`major`, `minor` about `axis` through
/// `centre`) between two other faces about its axis, across its circle
/// edges: in the half plane through the axis each is a line the fillet's
/// section (the circle of radius `minor` about `(major, 0)`) touches; the
/// edge was the circle where the two lines meet, as far round as the
/// fillet's own circle edges (mitcad#2930: a shoulder's fillet between a
/// cylinder and a cone of a turned part).
fn torus_edge(
    body: &Body,
    faces_of: &[Vec<usize>],
    face: usize,
    centre: V,
    axis: V,
    major: f64,
    minor: f64,
) -> Option<BlendEdge> {
    // The lines the fillet's section touches, one of each side.
    let touching = |face: usize| -> Vec<([f64; 2], f64)> {
        profile_lines(body, face, centre, axis)
            .into_iter()
            .filter(|(n, d)| ((n[0] * major - d).abs() - minor).abs() < 10.0 * TOL)
            .collect()
    };
    // The faces across its circle edges about the axis (with how many such
    // edges each), one such edge, and whether a later feature trimmed the
    // face: an edge that is no circle (a flat or a hole cut through it).
    let mut sides: Vec<(usize, usize)> = Vec::new();
    let mut along = None;
    let mut cut = false;
    for (e, other) in neighbours(body, faces_of, face) {
        let Some((c, n, _)) = circle_of(body, e) else {
            cut = true;
            continue;
        };
        if dot(n, axis).abs() < 1.0 - 1e-9 || off_axis(c, centre, axis) > TOL {
            continue;
        }
        along.get_or_insert(e);
        match sides.iter_mut().find(|(f, _)| *f == other) {
            Some((_, k)) => *k += 1,
            None => sides.push((other, 1)),
        }
    }
    // More than two: those the section touches, or another fillet's torus
    // about the axis (a groove a later cut made beside it is no side).
    if sides.len() > 2 {
        sides.retain(|&(f, _)| {
            touching(f).len() == 1 || round_section(body, f, centre, axis).is_some()
        });
    }
    // One side only, a cylinder about the axis the section touches: the
    // plane across the axis it ran into was taken away whole by this very
    // fillet (a groove's floor rounded into its end wall, the wall no wider
    // than the fillet, mitcad#2929). That plane is the section's tangent
    // across the axis on the side the face lies (z = ±minor); the edge was
    // the cylinder's circle there.
    if let [(a, ka)] = sides[..] {
        let edge = along?;
        let [([nr, nz], d)] = touching(a)[..] else {
            return None;
        };
        if nz.abs() > 1e-9 {
            return None;
        }
        let radius = d / nr;
        let mut far = 0.0_f64;
        for l in &body.faces[face].loops {
            for c in l {
                for &v in &body.edges.get(c.edge)?.vertices {
                    let z = dot(sub(v3(body.vertices.get(v)?.point), centre), axis);
                    if z.abs() > far.abs() {
                        far = z;
                    }
                }
            }
        }
        if far.abs() <= TOL || radius <= TOL {
            return None;
        }
        let z = minor.copysign(far);
        return circle_edge(
            body,
            edge,
            [0, 1, 2].map(|i| centre[i] + z * axis[i]),
            radius,
            minor,
            cut || ka > 1,
        );
    }
    let [(a, ka), (b, kb)]: [(usize, usize); 2] = sides[..].try_into().ok()?;
    let edge = along?;
    // The rim split into arcs, or the face cut through: the edge was made
    // whole, before the later features trimmed it.
    let whole = cut || ka > 1 || kb > 1;
    let at = |r: f64, z: f64| {
        (r > TOL)
            .then(|| {
                circle_edge(
                    body,
                    edge,
                    [0, 1, 2].map(|i| centre[i] + z * axis[i]),
                    r,
                    minor,
                    whole,
                )
            })
            .flatten()
    };
    let (la, lb) = (touching(a), touching(b));
    // One side a line, the other an earlier fillet's torus this one
    // touches, or a ball (a rod run into a ball, mitcad#2930: NIST's FTC 6):
    // the edge was where the line meets that section (the corner the fillet
    // left, the rod's circle on the ball), nearest this section
    // (`on_earlier_fillet`).
    for (lines, torus) in [(&la, b), (&lb, a)] {
        if let [(n, d)] = lines[..]
            && let Some((r, z)) = on_earlier_fillet(body, torus, (n, d), centre, axis, major, minor)
        {
            return at(r, z);
        }
    }
    // One side a line, the other a surface of revolution about the axis
    // whose profile the section touches (`on_revolved_profile`).
    for (lines, other) in [(&la, b), (&lb, a)] {
        if let [(n, d)] = lines[..]
            && let Some((r, z)) =
                on_revolved_profile(body, other, (n, d), centre, axis, major, minor)
        {
            return at(r, z);
        }
    }
    // A side the fillet touches, or one a later fillet took away whole
    // (`consumed_side`).
    let ((n1, d1), (n2, d2)) = match (&la[..], &lb[..]) {
        ([l1], [l2]) => (*l1, *l2),
        ([known], []) => (
            *known,
            consumed_side(body, faces_of, face, b, *known, centre, axis, major, minor)?,
        ),
        ([], [known]) => (
            consumed_side(body, faces_of, face, a, *known, centre, axis, major, minor)?,
            *known,
        ),
        _ => return None,
    };
    let det = n1[0] * n2[1] - n1[1] * n2[0];
    if det.abs() < 1e-9 {
        return None;
    }
    let r = (d1 * n2[1] - d2 * n1[1]) / det;
    let z = (n1[0] * d2 - n2[0] * d1) / det;
    at(r, z)
}

/// A fillet's side that is a surface of revolution about its axis (a curve,
/// an ellipse or a B-spline, spun about it: a dome), seen in the half plane
/// through the axis (`r`, `z` from `centre`): its profile is the curve's.
/// Where the fillet's section (the circle of radius `minor` about
/// `(major, 0)`) touches the profile, the edge was where the other side's
/// line `n·(r, z) = d` crosses it, the crossing nearest the section
/// (mitcad#2929: a radius-30 fillet between a shaft and a spun ellipse's
/// dome). None where the side is no such surface, the section does not
/// touch it, or the line does not cross it.
fn on_revolved_profile(
    body: &Body,
    side: usize,
    (n, d): ([f64; 2], f64),
    centre: V,
    axis: V,
    major: f64,
    minor: f64,
) -> Option<(f64, f64)> {
    let Surface::Revolution {
        curve,
        origin,
        axis: a,
    } = body.surfaces.get(body.faces.get(side)?.surface)?
    else {
        return None;
    };
    let a = unit(v3(*a))?;
    if dot(a, axis).abs() < 1.0 - 1e-9 || off_axis(v3(*origin), centre, axis) > TOL {
        return None;
    }
    let (t0, t1) = match curve {
        Curve::Ellipse { .. } => (0.0, std::f64::consts::TAU),
        _ => curve.range()?,
    };
    let half = |t: f64| -> [f64; 2] {
        let p = sub(v3(curve.eval(t)), centre);
        let z = dot(p, axis);
        let w = sub(p, axis.map(|x| x * z));
        [dot(w, w).sqrt(), z]
    };
    let from_section = |t: f64| {
        let q = half(t);
        ((q[0] - major).powi(2) + q[1].powi(2)).sqrt()
    };
    let line = |t: f64| {
        let q = half(t);
        n[0] * q[0] + n[1] * q[1] - d
    };
    const STEPS: usize = 4096;
    let at = |i: usize| t0 + (t1 - t0) * i as f64 / STEPS as f64;
    // The profile's point nearest the section's centre, refined between
    // its neighbouring samples (golden section).
    let best = (0..=STEPS).min_by(|&i, &j| from_section(at(i)).total_cmp(&from_section(at(j))))?;
    let (mut lo, mut hi) = (at(best.saturating_sub(1)), at((best + 1).min(STEPS)));
    let g = (5.0_f64.sqrt() - 1.0) / 2.0;
    for _ in 0..80 {
        let (p, q) = (hi - g * (hi - lo), lo + g * (hi - lo));
        if from_section(p) < from_section(q) {
            hi = q;
        } else {
            lo = p;
        }
    }
    let touch = 0.5 * (lo + hi);
    if (from_section(touch) - minor).abs() > 10.0 * TOL {
        return None;
    }
    // The crossings of the line, the one nearest the touching point.
    let mut crossing: Option<(f64, f64)> = None;
    for i in 0..STEPS {
        let (mut a0, mut b0) = (at(i), at(i + 1));
        let (fa, fb) = (line(a0), line(b0));
        if fa == 0.0 || fa.signum() == fb.signum() {
            continue;
        }
        for _ in 0..80 {
            let m = 0.5 * (a0 + b0);
            if line(m).signum() == line(a0).signum() {
                a0 = m;
            } else {
                b0 = m;
            }
        }
        let t = 0.5 * (a0 + b0);
        let far = (t - touch).abs();
        if crossing.is_none_or(|(_, f)| far < f) {
            crossing = Some((t, far));
        }
    }
    let q = half(crossing?.0);
    Some((q[0], q[1]))
}

/// A chamfer's conical face about an axis whose sides later fillets rounded
/// (each of its circle edges borders a torus about the axis, not the face
/// it was made against): in the half plane through the axis (`r`, `z` from
/// `origin`) the cone is a line; each later fillet's section touches it,
/// and the fillet's other side is a line its section touches, the
/// chamfer's side before the fillet. The edge was where those two sides
/// meet; the chamfer's distances run from there to where the cone's line
/// crosses each *(seen: a screw's end chamfered, both its edges rounded
/// after; mitcad#2930)*.
fn cone_edge(
    body: &Body,
    faces_of: &[Vec<usize>],
    face: usize,
    origin: V,
    axis: V,
) -> Option<BlendEdge> {
    // The torus across each circle edge about the axis, and one such edge.
    let mut tori: Vec<usize> = Vec::new();
    let mut along = None;
    let mut cut = false;
    for (e, other) in neighbours(body, faces_of, face) {
        let Some((c, n, _)) = circle_of(body, e) else {
            cut = true;
            continue;
        };
        if dot(n, axis).abs() < 1.0 - 1e-9 || off_axis(c, origin, axis) > TOL {
            continue;
        }
        along.get_or_insert(e);
        if !tori.contains(&other) {
            tori.push(other);
        }
    }
    let [ta, tb]: [usize; 2] = tori[..].try_into().ok()?;
    let edge = along?;
    // A side may be the face the chamfer was made on, not rounded later (a
    // shaft's cylinder beside a lead-in taper whose end a later fillet
    // rounded, mitcad#2929): its own line is the side's. At least one side
    // is a later fillet's torus (else the rim is read as a plain one).
    let (sa, sb) = (
        torus_section(body, ta, origin, axis),
        torus_section(body, tb, origin, axis),
    );
    if sa.is_none() && sb.is_none() {
        return None;
    }
    let touches = |(n, d): ([f64; 2], f64), q: [f64; 2], r: f64| {
        ((n[0] * q[0] + n[1] * q[1] - d).abs() - r).abs() < 10.0 * TOL
    };
    let touched =
        |l: ([f64; 2], f64), s: Option<([f64; 2], f64)>| s.is_none_or(|(q, r)| touches(l, q, r));
    // The cone's line: the sense the sections touch.
    let cone = profile_lines(body, face, origin, axis)
        .into_iter()
        .find(|&l| touched(l, sa) && touched(l, sb))?;
    let direct = |f: usize| -> Option<([f64; 2], f64)> {
        match profile_lines(body, f, origin, axis)[..] {
            [line] => Some(line),
            _ => None,
        }
    };
    // Each fillet's other side: a line its section touches, not the cone.
    let side = |torus: usize, q: [f64; 2], r: f64| -> Option<([f64; 2], f64)> {
        let mut found: Vec<([f64; 2], f64)> = Vec::new();
        for (e, other) in neighbours(body, faces_of, torus) {
            let Some((c, n, _)) = circle_of(body, e) else {
                continue;
            };
            if other == face || dot(n, axis).abs() < 1.0 - 1e-9 || off_axis(c, origin, axis) > TOL {
                continue;
            }
            for l in profile_lines(body, other, origin, axis) {
                if touches(l, q, r) && !found.contains(&l) {
                    found.push(l);
                }
            }
        }
        match found[..] {
            [line] => Some(line),
            _ => None,
        }
    };
    let la = match sa {
        Some((q, r)) => side(ta, q, r)?,
        None => direct(ta)?,
    };
    let lb = match sb {
        Some((q, r)) => side(tb, q, r)?,
        None => direct(tb)?,
    };
    let meet = |(n1, d1): ([f64; 2], f64), (n2, d2): ([f64; 2], f64)| -> Option<[f64; 2]> {
        let det = n1[0] * n2[1] - n1[1] * n2[0];
        (det.abs() > 1e-9).then(|| {
            [
                (d1 * n2[1] - d2 * n1[1]) / det,
                (n1[0] * d2 - n2[0] * d1) / det,
            ]
        })
    };
    let corner = meet(la, lb)?;
    let (pa, pb) = (meet(cone, la)?, meet(cone, lb)?);
    let dist = |p: [f64; 2]| (p[0] - corner[0]).hypot(p[1] - corner[1]);
    let (da, db) = (dist(pa), dist(pb));
    if corner[0] <= TOL || da <= TOL || db <= TOL {
        return None;
    }
    let mut out = circle_edge(
        body,
        edge,
        [0, 1, 2].map(|i| origin[i] + corner[1] * axis[i]),
        corner[0],
        da,
        cut,
    )?;
    out.size2 = db / 1000.0;
    Some(out)
}

/// A round side's section as [`torus_section`]'s, also a ball's centred on
/// the axis.
fn round_section(body: &Body, side: usize, centre: V, axis: V) -> Option<([f64; 2], f64)> {
    match body.surfaces.get(body.faces.get(side)?.surface)? {
        Surface::Sphere { center, radius, .. } => {
            let c = v3(*center);
            (off_axis(c, centre, axis) <= TOL)
                .then(|| ([0.0, dot(sub(c, centre), axis)], radius.abs()))
        }
        _ => torus_section(body, side, centre, axis),
    }
}

/// A torus side's section in the half plane of a fillet's (`r` from `axis`,
/// `z` along it from `centre`): its centre and radius, for a torus about
/// the same axis.
fn torus_section(body: &Body, side: usize, centre: V, axis: V) -> Option<([f64; 2], f64)> {
    let Some(Surface::Torus {
        center,
        axis: a,
        major,
        minor,
        ..
    }) = body
        .faces
        .get(side)
        .and_then(|f| body.surfaces.get(f.surface))
    else {
        return None;
    };
    let a = unit(v3(*a))?;
    if dot(a, axis).abs() < 1.0 - 1e-9 || off_axis(v3(*center), centre, axis) > TOL {
        return None;
    }
    Some(([*major, dot(sub(v3(*center), centre), axis)], *minor))
}

/// Whether two sections (centres and radii) touch.
fn sections_touch(p: [f64; 2], rp: f64, q: [f64; 2], rq: f64) -> bool {
    let apart = (q[0] - p[0]).hypot(q[1] - p[1]);
    (apart - (rp + rq)).abs() < 10.0 * TOL || (apart - (rp - rq).abs()).abs() < 10.0 * TOL
}

/// Where a line `n·(r, z) = d` meets a circle (centre, radius) of the half
/// plane, the meeting nearest `near`.
fn line_meets_circle(
    (n, d): ([f64; 2], f64),
    c: [f64; 2],
    radius: f64,
    near: [f64; 2],
) -> Option<[f64; 2]> {
    let foot = [n[0] * d, n[1] * d];
    let along = [-n[1], n[0]];
    let w = [foot[0] - c[0], foot[1] - c[1]];
    let b = w[0] * along[0] + w[1] * along[1];
    let disc = b * b - (w[0] * w[0] + w[1] * w[1] - radius * radius);
    if disc < -1e-9 {
        return None;
    }
    let root = disc.max(0.0).sqrt();
    let at = |t: f64| [foot[0] + t * along[0], foot[1] + t * along[1]];
    let (p1, p2) = (at(-b - root), at(-b + root));
    let dist = |p: [f64; 2]| (p[0] - near[0]).hypot(p[1] - near[1]);
    Some(if dist(p1) <= dist(p2) { p1 } else { p2 })
}

/// A fillet (section: radius `minor` about `(major, 0)`) between a side
/// line it touches and an earlier fillet's torus (or a ball) it touches: the edge it
/// rounded was the corner the earlier fillet left with that side, where
/// the line meets the earlier fillet's section, the meeting nearest this
/// section *(seen: a screw's shoulder rounded whole, its outer corner
/// rounded by a smaller fillet after; mitcad#2930)*.
fn on_earlier_fillet(
    body: &Body,
    torus: usize,
    line: ([f64; 2], f64),
    centre: V,
    axis: V,
    major: f64,
    minor: f64,
) -> Option<(f64, f64)> {
    let (q, rq) = round_section(body, torus, centre, axis)?;
    if !sections_touch([major, 0.0], minor, q, rq) {
        return None;
    }
    let p = line_meets_circle(line, q, rq, [major, 0.0])?;
    Some((p[0], p[1]))
}

/// The side of a toroidal fillet (section: the circle of radius `minor`
/// about `(major, 0)` in the half plane through `axis` from `centre`) that a
/// later fillet took away whole, as a line of that half plane: `later` is
/// the later fillet's torus about the same axis, its section touching this
/// one's, and `known` the fillet's other side (a line its section
/// touches). The side was a shoulder, square to the shaft, no wider than
/// the fillet: the fillet ran from the shaft over the shoulder's outer
/// corner (where the later fillet's other side, a line its section
/// touches, meets this section, the meeting nearest the later section),
/// which the later fillet then rounded; the shoulder is the line square to
/// `known` through that corner. *(Seen: a screw's two ends, one shoulder
/// as wide as the fillet, the other half as wide, the fillet rolling over
/// its corner; the tangent there gave the shoulder only at the first, 2.9
/// mm off at the other; mitcad#2930.)*
#[allow(clippy::too_many_arguments)]
fn consumed_side(
    body: &Body,
    faces_of: &[Vec<usize>],
    face: usize,
    later: usize,
    known: ([f64; 2], f64),
    centre: V,
    axis: V,
    major: f64,
    minor: f64,
) -> Option<([f64; 2], f64)> {
    // The later section, touching this one.
    let (q, r2) = round_section(body, later, centre, axis)?;
    if !sections_touch([major, 0.0], minor, q, r2) {
        return None;
    }
    // The later fillet's other side, a line its section touches.
    let mut lines: Vec<([f64; 2], f64)> = Vec::new();
    for (e, other) in neighbours(body, faces_of, later) {
        let Some((c, n, _)) = circle_of(body, e) else {
            continue;
        };
        if other == face || dot(n, axis).abs() < 1.0 - 1e-9 || off_axis(c, centre, axis) > TOL {
            continue;
        }
        for l in profile_lines(body, other, centre, axis) {
            let touches = ((l.0[0] * q[0] + l.0[1] * q[1] - l.1).abs() - r2).abs() < 10.0 * TOL;
            if touches && !lines.contains(&l) {
                lines.push(l);
            }
        }
    }
    let [line] = lines[..] else {
        return None;
    };
    // The shoulder's outer corner, and the line square to the shaft there.
    let p = line_meets_circle(line, [major, 0.0], minor, q)?;
    let m = [-known.0[1], known.0[0]];
    Some((m, m[0] * p[0] + m[1] * p[1]))
}

/// The edge a blend was made on (metres): the circle about the axis of a
/// circle edge `e` of its face, centred at `centre` with `radius`, as far
/// round as `e` (the whole circle with `whole`: the face trimmed by later
/// features), `size` the blend's.
fn circle_edge(
    body: &Body,
    e: usize,
    centre: V,
    radius: f64,
    size: f64,
    whole: bool,
) -> Option<BlendEdge> {
    let edge = body.edges.get(e)?;
    let curve = body.curves.get(edge.curve)?;
    let (c, normal, _) = circle_of(body, e)?;
    let [t0, t1] = if whole {
        [edge.t[0], edge.t[0] + std::f64::consts::TAU]
    } else {
        edge.t
    };
    let sweep = (t1 - t0).abs();
    if !(sweep > 1e-9 && sweep <= std::f64::consts::TAU + 1e-9) {
        return None;
    }
    let at = |t: f64| {
        let p = v3(curve.eval(t));
        let w = sub(p, c);
        let radial = unit(sub(w, normal.map(|x| x * dot(w, normal))))?;
        Some([0, 1, 2].map(|i| centre[i] + radius * radial[i]))
    };
    let (start, mid) = (at(t0)?, at((t0 + t1) / 2.0)?);
    let end = if whole { start } else { at(t1)? };
    let sense = if t1 > t0 { 1.0 } else { -1.0 };
    let direction = unit(cross(normal, sub(mid, centre)))?.map(|x| x * sense);
    let m = |p: V| p.map(|x| x / 1000.0);
    Some(BlendEdge {
        size: size / 1000.0,
        size2: size / 1000.0,
        start: m(start),
        end: m(end),
        axis: None,
        arc: Some(Arc {
            centre: m(centre),
            normal,
            radius: radius / 1000.0,
            mid: m(mid),
            length: radius * sweep / 1000.0,
            direction,
        }),
        features: [None; 4],
        step: None,
        size_on_left: false,
        foot: None,
        along: None,
    })
}

/// The edge a rolling-ball blend face rounded (metres): at each point `c`
/// of the ball's centre line (`spine` over `needed`), the ball touches the
/// two faces it rolls between at the face's two contact edges (those that
/// run along the spine at its `radius`), in the directions `a1` and `a2`
/// from `c`; the edge lies where the faces' tangent planes there meet,
/// `c + radius (a1 + a2) / (1 + a1·a2)` (exact for planes, within
/// `radius²` times the faces' curvature otherwise: micrometres for the
/// 0.1 mm fillets of wrapped letters). Given by its ends, its middle along
/// it and its length ([`BlendEdge::along`]); None where the face has not
/// two such contact edges.
fn rolling_edge(
    body: &Body,
    face: usize,
    spine: &Curve,
    needed: [f64; 2],
    radius: f64,
) -> Option<BlendEdge> {
    const SPINE: usize = 64;
    const EDGE: usize = 256;
    let [a, b] = needed;
    if b.partial_cmp(&a) != Some(std::cmp::Ordering::Greater)
        || radius.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
    {
        return None;
    }
    let finite = |p: &V| p.iter().all(|x| x.is_finite());
    let centres: Vec<V> = (0..=SPINE)
        .map(|k| v3(spine.eval(a + (b - a) * k as f64 / SPINE as f64)))
        .collect();
    if !centres.iter().all(finite) {
        return None;
    }
    let dist = |p: V, q: V| dot(sub(p, q), sub(p, q)).sqrt();
    // The nearest point of a polyline to `p`.
    let nearest = |line: &[V], p: V| -> Option<(V, usize)> {
        let mut best: Option<(f64, V, usize)> = None;
        for (k, w) in line.windows(2).enumerate() {
            let d = sub(w[1], w[0]);
            let len2 = dot(d, d);
            let t = if len2 > 0.0 {
                (dot(sub(p, w[0]), d) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = [0, 1, 2].map(|i| w[0][i] + t * d[i]);
            let e = dist(p, q);
            if best.is_none_or(|(b, _, _)| e < b) {
                best = Some((e, q, k));
            }
        }
        best.map(|(_, q, k)| (q, k))
    };
    let near_radius = |d: f64| (d - radius).abs() <= 0.05 * radius + 1e-6;
    // The contact edges: every point at the radius from the spine, their
    // ends at spine points a quarter of it apart (the ends' cross sections
    // stay at one spine point).
    let mut contacts: Vec<Vec<V>> = Vec::new();
    for c in body.faces.get(face)?.loops.iter().flatten() {
        let Some(e) = body.edges.get(c.edge) else {
            continue;
        };
        let Some(curve) = body.curves.get(e.curve) else {
            continue;
        };
        let points: Vec<V> = (0..=EDGE)
            .map(|k| v3(curve.eval(e.t[0] + (e.t[1] - e.t[0]) * k as f64 / EDGE as f64)))
            .collect();
        if !points.iter().all(finite) {
            continue;
        }
        let on_ball = points
            .iter()
            .all(|p| nearest(&centres, *p).is_some_and(|(q, _)| near_radius(dist(*p, q))));
        let at = |p: V| nearest(&centres, p).map_or(0, |(_, k)| k);
        let (first, last) = (at(points[0]), at(points[EDGE]));
        if on_ball && first.abs_diff(last) >= SPINE / 4 {
            contacts.push(points);
        }
    }
    let [one, two] = &contacts[..] else {
        return None;
    };
    let mut path: Vec<V> = Vec::new();
    for c in &centres {
        let (Some((p1, _)), Some((p2, _))) = (nearest(one, *c), nearest(two, *c)) else {
            continue;
        };
        if !near_radius(dist(p1, *c)) || !near_radius(dist(p2, *c)) {
            continue;
        }
        let (Some(a1), Some(a2)) = (unit(sub(p1, *c)), unit(sub(p2, *c))) else {
            continue;
        };
        let denominator = 1.0 + dot(a1, a2);
        if denominator < 1e-6 {
            continue;
        }
        let k = radius / denominator;
        path.push([0, 1, 2].map(|i| c[i] + k * (a1[i] + a2[i])));
    }
    if path.len() < 2 {
        return None;
    }
    let steps: Vec<f64> = path.windows(2).map(|w| dist(w[0], w[1])).collect();
    let length: f64 = steps.iter().sum();
    if length.is_nan() || length <= 1e-9 {
        return None;
    }
    // Half its length along it.
    let mut left = length / 2.0;
    let mut mid = path[0];
    for (w, s) in path.windows(2).zip(&steps) {
        if left <= *s {
            let t = if *s > 0.0 { left / s } else { 0.0 };
            mid = [0, 1, 2].map(|i| w[0][i] + t * (w[1][i] - w[0][i]));
            break;
        }
        left -= s;
    }
    let m = |p: V| p.map(|x| x / 1000.0);
    Some(BlendEdge {
        size: radius / 1000.0,
        size2: radius / 1000.0,
        start: m(path[0]),
        end: m(path[path.len() - 1]),
        axis: None,
        arc: None,
        features: [None; 4],
        step: None,
        size_on_left: false,
        foot: None,
        along: Some(Along {
            mid: m(mid),
            length: length / 1000.0,
            round: None,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_asm::brep::{Coedge, Edge, Face, Vertex};

    /// A box's edge along z at x = y = 10 mm, z 0 to 5 mm, rounded with
    /// radius 2: the cylinder between the planes x = 10 and y = 10, ended
    /// by z = 0 and z = 5.
    #[test]
    fn a_fillet_s_edge_from_its_face() {
        let plane = |origin: V, normal: V| Surface::Plane {
            origin,
            normal,
            u_dir: [0.0, 0.0, 1.0],
        };
        let face = |surface: usize, edges: &[usize]| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: vec![
                edges
                    .iter()
                    .map(|&edge| Coedge {
                        edge,
                        forward: true,
                    })
                    .collect(),
            ],
            point_loops: Vec::new(),
        };
        let edge = |curve: usize| Edge {
            curve,
            t: [0.0, 1.0],
            vertices: [0, 0],
            tolerance: 1e-6,
        };
        let body = Body {
            surfaces: vec![
                Surface::Cone {
                    origin: [8.0, 8.0, 0.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    radius: 2.0,
                    half_angle: 0.0,
                },
                plane([10.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
                plane([0.0, 10.0, 0.0], [0.0, 1.0, 0.0]),
                plane([0.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
                plane([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]),
            ],
            faces: vec![
                face(0, &[0, 1, 2, 3]),
                face(1, &[0]),
                face(2, &[1]),
                face(3, &[2]),
                face(4, &[3]),
            ],
            edges: vec![edge(0), edge(0), edge(1), edge(1)],
            curves: vec![
                Curve::Line {
                    origin: [10.0, 8.0, 0.0],
                    dir: [0.0, 0.0, 1.0],
                },
                Curve::Line {
                    origin: [8.0, 10.0, 0.0],
                    dir: [1.0, 0.0, 0.0],
                },
            ],
            vertices: vec![Vertex {
                point: [10.0, 8.0, 0.0],
                tolerance: 1e-6,
            }],
            ..Body::default()
        };
        let (fillets, chamfers) = blend_edges(&body);
        assert!(chamfers.is_empty());
        assert_eq!(fillets.len(), 1);
        let f = fillets[0];
        assert!((f.size - 0.002).abs() < 1e-12);
        let mut zs = [f.start[2], f.end[2]];
        zs.sort_by(f64::total_cmp);
        assert!((zs[0]).abs() < 1e-12 && (zs[1] - 0.005).abs() < 1e-12);
        for p in [f.start, f.end] {
            assert!((p[0] - 0.01).abs() < 1e-12 && (p[1] - 0.01).abs() < 1e-12);
        }
    }

    /// A 4 mm wide plate's end (x = 2) rounded in full by two fillets of 2
    /// mm on its corners: two quarter cylinders about the z axis meeting
    /// on x = 2, between the sides y = ±2, from z = 0 to 5. The edges were
    /// the corners (2, ±2), where the end face the fillets took away met
    /// the sides, not the sides' tangent lines (0, ±2).
    #[test]
    fn a_plate_s_end_rounded_in_full_by_two_fillets() {
        let plane = |origin: V, normal: V| Surface::Plane {
            origin,
            normal,
            u_dir: [1.0, 0.0, 0.0],
        };
        let cylinder = Surface::Cone {
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            ref_dir: [1.0, 0.0, 0.0],
            radius: 2.0,
            half_angle: 0.0,
        };
        let face = |surface: usize, edges: &[usize]| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: vec![
                edges
                    .iter()
                    .map(|&edge| Coedge {
                        edge,
                        forward: true,
                    })
                    .collect(),
            ],
            point_loops: Vec::new(),
        };
        let edge = |curve: usize, vertex: usize| Edge {
            curve,
            t: [0.0, 1.0],
            vertices: [vertex, vertex],
            tolerance: 1e-6,
        };
        let line = |origin: V, dir: V| Curve::Line { origin, dir };
        let body = Body {
            surfaces: vec![
                cylinder.clone(),
                cylinder,
                plane([0.0, 2.0, 0.0], [0.0, 1.0, 0.0]),
                plane([0.0, -2.0, 0.0], [0.0, -1.0, 0.0]),
                plane([0.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
                plane([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]),
            ],
            faces: vec![
                face(0, &[0, 1, 2, 3]),
                face(1, &[1, 4, 5, 6]),
                face(2, &[0]),
                face(3, &[4]),
                face(4, &[2, 5]),
                face(5, &[3, 6]),
            ],
            edges: vec![
                edge(0, 0),
                edge(1, 1),
                edge(3, 0),
                edge(3, 0),
                edge(2, 2),
                edge(3, 2),
                edge(3, 2),
            ],
            curves: vec![
                line([0.0, 2.0, 0.0], [0.0, 0.0, 1.0]),
                line([2.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                line([0.0, -2.0, 0.0], [0.0, 0.0, 1.0]),
                line([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            ],
            vertices: [[0.0, 2.0, 0.0], [2.0, 0.0, 0.0], [0.0, -2.0, 0.0]]
                .into_iter()
                .map(|point| Vertex {
                    point,
                    tolerance: 1e-6,
                })
                .collect(),
            ..Body::default()
        };
        // The fillets' edges at x and y (metres).
        let named_corners = |body: &Body, ids: &[Vec<Vec<i64>>], at: [[f64; 2]; 2]| {
            let (fillets, chamfers) = blend_edges_named(body, ids);
            assert!(chamfers.is_empty());
            assert_eq!(fillets.len(), 2, "{fillets:?}");
            for (f, [x, y]) in fillets.iter().zip(at) {
                assert!((f.size - 0.002).abs() < 1e-12);
                let mut zs = [f.start[2], f.end[2]];
                zs.sort_by(f64::total_cmp);
                assert!(
                    zs[0].abs() < 1e-12 && (zs[1] - 0.005).abs() < 1e-12,
                    "{f:?}"
                );
                for p in [f.start, f.end] {
                    assert!(
                        (p[0] - x).abs() < 1e-12 && (p[1] - y).abs() < 1e-12,
                        "{f:?}"
                    );
                }
            }
        };
        let corners = |body: &Body, at: [[f64; 2]; 2]| named_corners(body, &[], at);
        corners(&body, [[0.002, 0.002], [0.002, -0.002]]);
        // The second side's surface facing the other way, its face reversed
        // (mitcad#7117: both edges were given on the sides' tangent lines).
        let mut turned = body.clone();
        turned.surfaces[3] = plane([0.0, -2.0, 0.0], [0.0, 1.0, 0.0]);
        turned.faces[3].reversed = true;
        corners(&turned, [[0.002, 0.002], [0.002, -0.002]]);
        // A wall between two arcs about (0, -20): of 22 mm outside and 18 mm
        // inside (mitcad#7117). Its corners lie where the arcs meet x = 2.
        let arc = |radius: f64| Surface::Cone {
            origin: [0.0, -20.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            ref_dir: [1.0, 0.0, 0.0],
            radius,
            half_angle: 0.0,
        };
        let mut curved = body.clone();
        curved.surfaces[2] = arc(22.0);
        curved.surfaces[3] = arc(18.0);
        let y = |radius: f64| ((radius * radius - 4.0).sqrt() - 20.0) / 1000.0;
        corners(&curved, [[0.002, y(22.0)], [0.002, y(18.0)]]);
        // A step's wall y = 0 between the sides x = 2 and x = -2, taken away
        // whole by one feature's two fillets, a convex one about (0, -2) and
        // a concave one about (0, 2), which meet at the origin (mitcad#7117:
        // each took the other for a wall that stood before it). The edges
        // were where the wall met the sides.
        let mut step = body.clone();
        for (k, y) in [(0, -2.0), (1, 2.0)] {
            step.surfaces[k] = Surface::Cone {
                origin: [0.0, y, 0.0],
                axis: [0.0, 0.0, 1.0],
                ref_dir: [1.0, 0.0, 0.0],
                radius: 2.0,
                half_angle: 0.0,
            };
        }
        step.surfaces[2] = plane([2.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        step.surfaces[3] = plane([-2.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        let at = [[2.0, -2.0, 0.0], [0.0, 0.0, 0.0], [-2.0, 2.0, 0.0]];
        for (k, point) in at.into_iter().enumerate() {
            step.vertices[k].point = point;
            step.curves[k] = line(point, [0.0, 0.0, 1.0]);
        }
        let ids: Vec<Vec<Vec<i64>>> = [(72, 9), (72, 9), (74, 3), (74, 3), (74, 3), (74, 3)]
            .into_iter()
            .zip(1..)
            .map(|((kind, feature), place)| vec![vec![kind, feature, 1, 0, place]])
            .collect();
        named_corners(&step, &ids, [[0.002, 0.0], [-0.002, 0.0]]);
    }

    /// The box's edge of [`a_fillet_s_edge_from_its_face`] whose rounding a
    /// later cut ended at z = 5 (the face there named by a later feature
    /// than the rounding's): the edge ran on to the box's own top, z = 7.
    #[test]
    fn a_fillet_cut_back_by_a_later_feature_runs_to_an_earlier_face() {
        let plane = |origin: V, normal: V| Surface::Plane {
            origin,
            normal,
            u_dir: [0.0, 0.0, 1.0],
        };
        let face = |surface: usize, edges: &[usize]| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: vec![
                edges
                    .iter()
                    .map(|&edge| Coedge {
                        edge,
                        forward: true,
                    })
                    .collect(),
            ],
            point_loops: Vec::new(),
        };
        let edge = |curve: usize| Edge {
            curve,
            t: [0.0, 1.0],
            vertices: [0, 0],
            tolerance: 1e-6,
        };
        let body = Body {
            surfaces: vec![
                Surface::Cone {
                    origin: [8.0, 8.0, 0.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    radius: 2.0,
                    half_angle: 0.0,
                },
                plane([10.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
                plane([0.0, 10.0, 0.0], [0.0, 1.0, 0.0]),
                plane([0.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
                plane([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]),
                plane([0.0, 0.0, 7.0], [0.0, 0.0, 1.0]),
            ],
            faces: vec![
                face(0, &[0, 1, 2, 3]),
                face(1, &[0]),
                face(2, &[1]),
                face(3, &[2]),
                face(4, &[3]),
                face(5, &[]),
            ],
            edges: vec![edge(0), edge(0), edge(1), edge(1)],
            curves: vec![
                Curve::Line {
                    origin: [10.0, 8.0, 0.0],
                    dir: [0.0, 0.0, 1.0],
                },
                Curve::Line {
                    origin: [8.0, 10.0, 0.0],
                    dir: [1.0, 0.0, 0.0],
                },
            ],
            vertices: vec![Vertex {
                point: [10.0, 8.0, 0.0],
                tolerance: 1e-6,
            }],
            ..Body::default()
        };
        // The box's faces by feature 10, the rounding by 20, the cut's
        // face at z = 5 by 30.
        let named = |id: i64| vec![vec![0, id]];
        let ids = vec![
            named(20),
            named(10),
            named(10),
            named(10),
            named(30),
            named(10),
        ];
        let (fillets, _) = blend_edges_named(&body, &ids);
        assert_eq!(fillets.len(), 1);
        let mut zs = [fillets[0].start[2], fillets[0].end[2]];
        zs.sort_by(f64::total_cmp);
        assert!(
            zs[0].abs() < 1e-12 && (zs[1] - 0.007).abs() < 1e-12,
            "{zs:?}"
        );
        // Without the names the cut's face ends it.
        let (fillets, _) = blend_edges(&body);
        let mut zs = [fillets[0].start[2], fillets[0].end[2]];
        zs.sort_by(f64::total_cmp);
        assert!((zs[1] - 0.005).abs() < 1e-12, "{zs:?}");
        // Later by the history's order where it is known, not by the ids.
        let ids = vec![vec![vec![1, 240]], vec![vec![2, 412]], vec![vec![3, 409]]];
        let ranked = in_history_order(&ids, &[240, 412, 409]);
        assert!(!made_later(&ids, 2, 1) && made_later(&ranked, 2, 1));
    }

    /// A box's edge along z at x = y = 10 mm rounded with radius 2, from
    /// z = 0 up to where it meets the rounding (radius 2) of the top edge
    /// along x at y = 10, z = 5: the edge ran to that corner, z = 5 mm,
    /// the other rounding's side plane.
    #[test]
    fn a_fillet_ending_on_another_fillet_runs_to_their_corner() {
        let plane = |origin: V, normal: V| Surface::Plane {
            origin,
            normal,
            u_dir: [1.0, 0.0, 0.0],
        };
        let cylinder = |origin: V, axis: V| Surface::Cone {
            origin,
            axis,
            ref_dir: [0.0, 1.0, 0.0],
            radius: 2.0,
            half_angle: 0.0,
        };
        let face = |surface: usize, edges: &[usize]| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: vec![
                edges
                    .iter()
                    .map(|&edge| Coedge {
                        edge,
                        forward: true,
                    })
                    .collect(),
            ],
            point_loops: Vec::new(),
        };
        let edge = |curve: usize, vertices: [usize; 2]| Edge {
            curve,
            t: [0.0, 1.0],
            vertices,
            tolerance: 1e-6,
        };
        let line = |origin: V, dir: V| Curve::Line { origin, dir };
        let body = Body {
            surfaces: vec![
                cylinder([8.0, 8.0, 0.0], [0.0, 0.0, 1.0]),
                plane([10.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
                plane([0.0, 10.0, 0.0], [0.0, 1.0, 0.0]),
                plane([0.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
                cylinder([0.0, 8.0, 3.0], [1.0, 0.0, 0.0]),
                plane([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]),
            ],
            faces: vec![
                face(0, &[0, 1, 2, 3]),
                face(1, &[0]),
                face(2, &[1, 4]),
                face(3, &[2]),
                face(4, &[3, 4, 5]),
                face(5, &[5]),
            ],
            edges: vec![
                edge(0, [0, 1]),
                edge(1, [0, 1]),
                edge(2, [0, 0]),
                edge(3, [1, 1]),
                edge(4, [1, 1]),
                edge(5, [1, 1]),
            ],
            curves: vec![
                line([10.0, 8.0, 0.0], [0.0, 0.0, 1.0]),
                line([8.0, 10.0, 0.0], [0.0, 0.0, 1.0]),
                line([8.0, 8.0, 0.0], [1.0, 0.0, 0.0]),
                line([8.0, 8.0, 3.0], [0.0, 1.0, 0.0]),
                line([0.0, 10.0, 3.0], [1.0, 0.0, 0.0]),
                line([0.0, 8.0, 5.0], [1.0, 0.0, 0.0]),
            ],
            vertices: vec![
                Vertex {
                    point: [10.0, 8.0, 0.0],
                    tolerance: 1e-6,
                },
                Vertex {
                    point: [10.0, 8.0, 3.0],
                    tolerance: 1e-6,
                },
            ],
            ..Body::default()
        };
        let (fillets, _) = blend_edges(&body);
        let f = fillets
            .iter()
            .find(|f| f.axis.is_some_and(|(_, a)| a[2].abs() > 0.5))
            .expect("the edge along z");
        let mut zs = [f.start[2], f.end[2]];
        zs.sort_by(f64::total_cmp);
        assert!(
            zs[0].abs() < 1e-12 && (zs[1] - 0.005).abs() < 1e-12,
            "{zs:?}"
        );
        for p in [f.start, f.end] {
            assert!((p[0] - 0.01).abs() < 1e-12 && (p[1] - 0.01).abs() < 1e-12);
        }
    }

    /// Sides along z meeting in the section through the fillet's axis
    /// point: a plane x = 10 and a circle of radius 20 about the z axis
    /// cross at y = ±17.32 (the one nearer the fillet taken); two circles
    /// of radius 5, 8 apart, at (4, ±3).
    #[test]
    fn a_fillet_s_sides_meet_where_their_sections_cross() {
        let z = [0.0, 0.0, 1.0];
        let (p, d) = sides_meet(
            Side::Plane([10.0, 0.0, 7.0], [1.0, 0.0, 0.0]),
            Side::Circle([0.0, 0.0, -3.0], 20.0),
            [10.5, 17.0, 2.0],
            z,
        )
        .unwrap();
        assert_eq!(d, z);
        let want = [10.0, 300f64.sqrt(), 2.0];
        assert!((0..3).all(|i| (p[i] - want[i]).abs() < 1e-9), "{p:?}");
        let (p, _) = sides_meet(
            Side::Circle([0.0, 0.0, 0.0], 5.0),
            Side::Circle([8.0, 0.0, 0.0], 5.0),
            [4.0, 3.5, 1.0],
            z,
        )
        .unwrap();
        assert!(
            (0..3).all(|i| (p[i] - [4.0, 3.0, 1.0][i]).abs() < 1e-9),
            "{p:?}"
        );
        // Sides that do not cross.
        assert!(
            sides_meet(
                Side::Plane([30.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
                Side::Circle([0.0, 0.0, 0.0], 20.0),
                [25.0, 0.0, 0.0],
                z,
            )
            .is_none()
        );
        // A side extruded from a sketch's curve (here a circle of radius 20).
        let curve = Curve::Ellipse {
            center: [0.0, 0.0, 5.0],
            normal: z,
            major_dir: [1.0, 0.0, 0.0],
            major: 20.0,
            minor: 20.0,
        };
        let (p, _) = sides_meet(
            Side::Plane([10.0, 0.0, 7.0], [1.0, 0.0, 0.0]),
            Side::Swept(&curve),
            [10.5, 17.0, 2.0],
            z,
        )
        .unwrap();
        assert!((0..3).all(|i| (p[i] - want[i]).abs() < 1e-9), "{p:?}");
    }

    /// A tip's corner rounded twice (mm, the sketches in the plane y = 0,
    /// extruded along y): the flat z = 27 from the step's wall x = 34 to
    /// where the tip's arc (radius 105.89 about (151.39, 0)) meets it at
    /// x = 49; a fillet of 7.5 on the arc's edge, then one of 6.5 on the
    /// wall's, wider than the 5.69 of flat left between them, which took
    /// the flat away whole. The sketch's line z = 27 gives both edges; a
    /// line tangent to the first fillet too but square to the flat (along
    /// the wall, which it never meets) gives none, nor does a line of
    /// another plane's sketch.
    #[test]
    fn fillets_whose_flat_a_later_fillet_took_away_by_its_sketch_line() {
        let (c, big): (f64, f64) = (151.392_857_142_857_15, 105.892_857_142_857_15);
        let first_x = c - ((big + 7.5) * (big + 7.5) - 19.5 * 19.5).sqrt();
        let first = LostBlend {
            origin: [first_x, 0.0, 19.5],
            axis: [0.0, 1.0, 0.0],
            radius: 7.5,
            side: Known::Circle([c, 0.0, 0.0], big),
            span: (0.0, 10.0),
            features: [Some(470), None, None, None],
        };
        let rise = (14.0f64 * 14.0 - (40.5 - first_x) * (40.5 - first_x)).sqrt();
        let later = LostBlend {
            origin: [40.5, 0.0, 19.5 + rise],
            axis: [0.0, 1.0, 0.0],
            radius: 6.5,
            side: Known::Plane([34.0, 0.0, 0.0], [-1.0, 0.0, 0.0]),
            span: (0.0, 10.0),
            features: [Some(472), None, None, None],
        };
        let lost = Lost {
            first,
            later,
            stored: [None, None],
        };
        let m = |p: V| p.map(|x| x / 1000.0);
        let flat = SketchLine {
            start: m([34.0, 0.0, 27.0]),
            end: m([49.0, 0.0, 27.0]),
            normal: [0.0, 1.0, 0.0],
        };
        let along_wall = SketchLine {
            start: m([first_x + 7.5, 0.0, -19.5]),
            end: m([first_x + 7.5, 0.0, 19.5]),
            normal: [0.0, 1.0, 0.0],
        };
        let elsewhere = SketchLine {
            normal: [0.0, 0.0, 1.0],
            ..flat
        };
        let [a, b] = lost.edges(&[along_wall, elsewhere, flat]).unwrap();
        let near = |p: [f64; 3], q: V| (0..3).all(|i| (p[i] - q[i] / 1000.0).abs() < 1e-9);
        assert!(
            near(a.start, [49.0, 0.0, 27.0]) && near(a.end, [49.0, 10.0, 27.0]),
            "{a:?}"
        );
        assert!(
            near(b.start, [34.0, 0.0, 27.0]) && near(b.end, [34.0, 10.0, 27.0]),
            "{b:?}"
        );
        assert_eq!((a.size, b.size), (0.0075, 0.0065));
        assert_eq!((a.features[0], b.features[0]), (Some(470), Some(472)));
        assert!(lost.edges(&[along_wall, elsewhere]).is_none());
    }

    /// A shaft of radius 5 mm about z whose end at z = 10 is rounded or
    /// chamfered: the blend face between the end plane and the cylinder,
    /// its circle on the plane of radius `rim` and on the cylinder at
    /// `z`.
    fn shaft_end(blend: Surface, rim: f64, z: f64) -> Body {
        let circle = |centre: P, radius: f64| Curve::Ellipse {
            center: centre,
            normal: [0.0, 0.0, 1.0],
            major_dir: [1.0, 0.0, 0.0],
            major: radius,
            minor: radius,
        };
        let face = |surface: usize, loops: &[usize]| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: loops
                .iter()
                .map(|&edge| {
                    vec![Coedge {
                        edge,
                        forward: true,
                    }]
                })
                .collect(),
            point_loops: Vec::new(),
        };
        let edge = |curve: usize| Edge {
            curve,
            t: [0.0, std::f64::consts::TAU],
            vertices: [0, 0],
            tolerance: 1e-6,
        };
        Body {
            surfaces: vec![
                blend,
                Surface::Plane {
                    origin: [0.0, 0.0, 10.0],
                    normal: [0.0, 0.0, 1.0],
                    u_dir: [1.0, 0.0, 0.0],
                },
                Surface::Cone {
                    origin: [0.0, 0.0, 0.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    radius: 5.0,
                    half_angle: 0.0,
                },
            ],
            faces: vec![face(0, &[0, 1]), face(1, &[0]), face(2, &[1])],
            edges: vec![edge(0), edge(1)],
            curves: vec![circle([0.0, 0.0, 10.0], rim), circle([0.0, 0.0, z], 5.0)],
            vertices: vec![Vertex {
                point: [rim, 0.0, 10.0],
                tolerance: 1e-6,
            }],
            ..Body::default()
        }
    }

    type P = mitcad_asm::brep::P3;

    /// A straight side along x at y = 5 running into a rounded corner, a
    /// cylinder of radius 5 about z: the side's line touches it at x = 0;
    /// a line through it ends where it enters on the blend's side.
    #[test]
    fn an_edge_ends_on_a_rounded_corner() {
        let face = |surface: usize| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: vec![vec![Coedge {
                edge: 0,
                forward: true,
            }]],
            point_loops: Vec::new(),
        };
        let body = |near: P| Body {
            surfaces: vec![
                Surface::Plane {
                    origin: [0.0, 0.0, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    u_dir: [1.0, 0.0, 0.0],
                },
                Surface::Cone {
                    origin: [0.0, 0.0, 0.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    radius: 5.0,
                    half_angle: 0.0,
                },
            ],
            faces: vec![face(0), face(1)],
            edges: vec![Edge {
                curve: 0,
                t: [0.0, 1.0],
                vertices: [0, 0],
                tolerance: 1e-6,
            }],
            curves: vec![Curve::Line {
                origin: near,
                dir: [0.0, 0.0, 1.0],
            }],
            vertices: vec![Vertex {
                point: near,
                tolerance: 1e-6,
            }],
            ..Body::default()
        };
        let b = body([0.0, 5.0, 1.0]);
        let faces_of = edge_faces(&b);
        let p = end_on(
            &b,
            &faces_of,
            0,
            [0, 0],
            1,
            ([-10.0, 5.0, 1.0], [1.0, 0.0, 0.0]),
        )
        .unwrap();
        assert!(
            p.iter()
                .zip([0.0, 5.0, 1.0])
                .all(|(x, y)| (x - y).abs() < 1e-9)
        );
        // Through the cylinder at y = 3: the point nearest the blend's end.
        let b = body([-4.0, 3.0, 1.0]);
        let faces_of = edge_faces(&b);
        let p = end_on(
            &b,
            &faces_of,
            0,
            [0, 0],
            1,
            ([-10.0, 3.0, 1.0], [1.0, 0.0, 0.0]),
        )
        .unwrap();
        assert!(
            p.iter()
                .zip([-4.0, 3.0, 1.0])
                .all(|(x, y)| (x - y).abs() < 1e-9)
        );
        // A line along a cone's axis (a keyway's corner ending on the chamfer
        // round its bore), 6 mm from it: where the cone is as wide.
        let mut b = body([6.0, 0.0, 1.0]);
        b.surfaces[1] = Surface::Cone {
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            ref_dir: [1.0, 0.0, 0.0],
            radius: 5.0,
            half_angle: std::f64::consts::FRAC_PI_4,
        };
        let faces_of = edge_faces(&b);
        let line = ([6.0, 0.0, -3.0], [0.0, 0.0, 1.0]);
        let p = end_on(&b, &faces_of, 0, [0, 0], 1, line).unwrap();
        assert!(
            p.iter()
                .zip([6.0, 0.0, 1.0])
                .all(|(x, y)| (x - y).abs() < 1e-9)
        );
    }

    /// The shaft's end circle: radius 5 mm at z = 10, whole.
    fn assert_end_circle(e: &BlendEdge) {
        let a = e.arc.expect("a circular edge");
        assert!((a.radius - 0.005).abs() < 1e-12);
        assert!((a.length - std::f64::consts::TAU * 0.005).abs() < 1e-12);
        assert_eq!(a.normal, [0.0, 0.0, 1.0]);
        assert!(
            a.centre
                .iter()
                .zip([0.0, 0.0, 0.01])
                .all(|(x, y)| (x - y).abs() < 1e-12)
        );
        // A whole circle: it starts where it ends, its middle opposite.
        for (p, q) in [(e.start, [0.005, 0.0, 0.01]), (e.end, [0.005, 0.0, 0.01])] {
            assert!(p.iter().zip(q).all(|(x, y)| (x - y).abs() < 1e-12), "{p:?}");
        }
        assert!(
            a.mid
                .iter()
                .zip([-0.005, 0.0, 0.01])
                .all(|(x, y)| (x - y).abs() < 1e-12)
        );
    }

    /// A shaft's end (radius 5, end plane z = 10) chamfered 1 mm at 45°
    /// (the cone r + z = 14 in the half plane), both its edges rounded
    /// with radius 0.25 after: the fillet on the plane's side about
    /// (4.25 - 0.25√2, 9.75), the one on the cylinder's about (4.75, 9.25 -
    /// 0.25√2). The chamfer's edge was the circle where the plane met the
    /// cylinder (radius 5 at z = 10), its distances 1 and 1; the fillets'
    /// edges where the cone met the plane and the cylinder.
    #[test]
    fn a_chamfer_whose_edges_later_fillets_rounded() {
        let s2 = std::f64::consts::SQRT_2;
        let (t1, t2) = ([4.25 - 0.25 * s2, 9.75], [4.75, 9.25 - 0.25 * s2]);
        let circle = |z: f64, radius: f64| Curve::Ellipse {
            center: [0.0, 0.0, z],
            normal: [0.0, 0.0, 1.0],
            major_dir: [1.0, 0.0, 0.0],
            major: radius,
            minor: radius,
        };
        let face = |surface: usize, loops: &[usize]| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: loops
                .iter()
                .map(|&edge| {
                    vec![Coedge {
                        edge,
                        forward: true,
                    }]
                })
                .collect(),
            point_loops: Vec::new(),
        };
        let edge = |curve: usize| Edge {
            curve,
            t: [0.0, std::f64::consts::TAU],
            vertices: [0, 0],
            tolerance: 1e-6,
        };
        let torus = |c: [f64; 2]| Surface::Torus {
            center: [0.0, 0.0, c[1]],
            axis: [0.0, 0.0, 1.0],
            ref_dir: [1.0, 0.0, 0.0],
            major: c[0],
            minor: 0.25,
        };
        // Where each section touches the cone and its other side.
        let on_cone = |c: [f64; 2]| [c[0] + 0.25 / s2, c[1] + 0.25 / s2];
        let (c1, c2) = (on_cone(t1), on_cone(t2));
        let body = Body {
            surfaces: vec![
                Surface::Cone {
                    origin: [0.0, 0.0, 10.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    radius: 4.0,
                    half_angle: std::f64::consts::FRAC_PI_4,
                },
                torus(t1),
                torus(t2),
                Surface::Plane {
                    origin: [0.0, 0.0, 10.0],
                    normal: [0.0, 0.0, 1.0],
                    u_dir: [1.0, 0.0, 0.0],
                },
                Surface::Cone {
                    origin: [0.0, 0.0, 0.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    radius: 5.0,
                    half_angle: 0.0,
                },
            ],
            faces: vec![
                face(0, &[0, 1]),
                face(1, &[0, 2]),
                face(2, &[1, 3]),
                face(3, &[2]),
                face(4, &[3]),
            ],
            edges: vec![edge(0), edge(1), edge(2), edge(3)],
            curves: vec![
                circle(c1[1], c1[0]),
                circle(c2[1], c2[0]),
                circle(10.0, t1[0]),
                circle(t2[1], 5.0),
            ],
            vertices: vec![Vertex {
                point: [5.0, 0.0, 10.0],
                tolerance: 1e-6,
            }],
            ..Body::default()
        };
        let (fillets, chamfers) = blend_edges(&body);
        assert_eq!(chamfers.len(), 1, "{chamfers:?}");
        let c = chamfers[0];
        assert!(
            (c.size - 0.001).abs() < 1e-9 && (c.size2 - 0.001).abs() < 1e-9,
            "{c:?}"
        );
        let a = c.arc.unwrap();
        assert!(
            (a.radius - 0.005).abs() < 1e-9 && (a.centre[2] - 0.010).abs() < 1e-9,
            "{a:?}"
        );
        // The fillets on the chamfer's edges: radius 4 at z = 10, radius 5
        // at z = 9.
        assert_eq!(fillets.len(), 2, "{fillets:?}");
        for (r, z) in [(0.004, 0.010), (0.005, 0.009)] {
            assert!(
                fillets.iter().any(|f| {
                    f.arc.is_some_and(|a| {
                        (a.radius - r).abs() < 1e-9 && (a.centre[2] - z).abs() < 1e-9
                    })
                }),
                "{fillets:?}"
            );
        }
    }

    /// A shoulder (the plane z = 10 between radius 50 and radius 60 about
    /// z) rounded whole with radius 10 where it meets the shaft (radius
    /// 50): the fillet's section, about (60, 20) in the half plane, runs
    /// from (50, 20) to (60, 10), the shoulder gone. A fillet of radius 1
    /// after it rounded the corner (60, 10) where the first met the outer
    /// cylinder (radius 60): its section about (59, 20 - √120) touches both.
    /// The first fillet's edge was where the shaft met the shoulder (radius
    /// 50 at z = 10); the second's where the first fillet met the outer
    /// cylinder (radius 60 at z = 10). With a shoulder only to radius 55
    /// the first fillet rolls over the shoulder's corner (55, 10), its
    /// section about (60, 10 + √75): its edge is the same, the second's
    /// radius 55 at z = 10.
    #[test]
    fn a_fillet_whose_side_a_later_fillet_took_away() {
        for outer in [60.0_f64, 55.0] {
            // The first section's centre height, the second's.
            let zc = 10.0 + (100.0 - (outer - 60.0).powi(2)).sqrt();
            let z53 = zc - (121.0 - (outer - 61.0).powi(2)).sqrt();
            let corner = 10.0;
            let circle = |z: f64, radius: f64| Curve::Ellipse {
                center: [0.0, 0.0, z],
                normal: [0.0, 0.0, 1.0],
                major_dir: [1.0, 0.0, 0.0],
                major: radius,
                minor: radius,
            };
            let face = |surface: usize, loops: &[usize]| Face {
                surface,
                reversed: false,
                double_sided: false,
                loops: loops
                    .iter()
                    .map(|&edge| {
                        vec![Coedge {
                            edge,
                            forward: true,
                        }]
                    })
                    .collect(),
                point_loops: Vec::new(),
            };
            let edge = |curve: usize| Edge {
                curve,
                t: [0.0, std::f64::consts::TAU],
                vertices: [0, 0],
                tolerance: 1e-6,
            };
            let torus = |z: f64, major: f64, minor: f64| Surface::Torus {
                center: [0.0, 0.0, z],
                axis: [0.0, 0.0, 1.0],
                ref_dir: [1.0, 0.0, 0.0],
                major,
                minor,
            };
            let cylinder = |radius: f64| Surface::Cone {
                origin: [0.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                ref_dir: [1.0, 0.0, 0.0],
                radius,
                half_angle: 0.0,
            };
            // Where the two fillets' sections touch: 10/11 of the way from the
            // first's centre to the second's.
            let touch = [
                60.0 + 10.0 / 11.0 * (outer - 61.0),
                zc + 10.0 / 11.0 * (z53 - zc),
            ];
            let body = Body {
                surfaces: vec![
                    torus(zc, 60.0, 10.0),
                    cylinder(50.0),
                    torus(z53, outer - 1.0, 1.0),
                    cylinder(outer),
                ],
                // The first fillet between the shaft and the second fillet;
                // the second between the first and the outer cylinder.
                faces: vec![
                    face(0, &[0, 1]),
                    face(1, &[0]),
                    face(2, &[1, 2]),
                    face(3, &[2]),
                ],
                edges: vec![edge(0), edge(1), edge(2)],
                curves: vec![
                    circle(zc, 50.0),
                    circle(touch[1], touch[0]),
                    circle(z53, outer),
                ],
                vertices: vec![Vertex {
                    point: [50.0, 0.0, zc],
                    tolerance: 1e-6,
                }],
                ..Body::default()
            };
            let (fillets, _) = blend_edges(&body);
            assert_eq!(fillets.len(), 2, "{outer}: {fillets:?}");
            for (size, radius, z) in [(0.010, 0.050, 10.0), (0.001, outer / 1000.0, corner)] {
                let e = fillets
                    .iter()
                    .find(|e| (e.size - size).abs() < 1e-12)
                    .unwrap_or_else(|| panic!("{outer}: no fillet of {size}: {fillets:?}"));
                let arc = e.arc.unwrap();
                assert!((arc.radius - radius).abs() < 1e-9, "{outer}: {arc:?}");
                assert!(
                    (arc.centre[2] - z / 1000.0).abs() < 1e-9,
                    "{outer}: {arc:?}"
                );
            }
        }
    }

    /// A shoulder of a turned part: the shaft (radius 5 about z) runs into
    /// a cone of 45° narrowing upwards from the circle of radius 5 at
    /// z = 10 (r + z = 15), the corner rounded with radius 1. In the half
    /// plane the fillet's section is the circle about (4, 11 - √2), tangent
    /// to r = 5 and to r + z = 15; the edge was the circle of radius 5 at
    /// z = 10 where the two lines meet.
    #[test]
    fn a_fillet_between_a_cylinder_and_a_cone_about_one_axis() {
        let s = std::f64::consts::SQRT_2;
        let zc = 11.0 - s;
        let mut body = shaft_end(
            Surface::Torus {
                center: [0.0, 0.0, zc],
                axis: [0.0, 0.0, 1.0],
                ref_dir: [1.0, 0.0, 0.0],
                major: 4.0,
                minor: 1.0,
            },
            5.0,
            zc,
        );
        // The end plane made a cone, the fillet's circle on it where its
        // section touches the cone's line.
        body.surfaces[1] = Surface::Cone {
            origin: [0.0, 0.0, 10.0],
            axis: [0.0, 0.0, 1.0],
            ref_dir: [1.0, 0.0, 0.0],
            radius: 5.0,
            half_angle: std::f64::consts::FRAC_PI_4,
        };
        let touch = 4.0 + 1.0 / s;
        body.curves[0] = Curve::Ellipse {
            center: [0.0, 0.0, zc + 1.0 / s],
            normal: [0.0, 0.0, 1.0],
            major_dir: [1.0, 0.0, 0.0],
            major: touch,
            minor: touch,
        };
        let (fillets, chamfers) = blend_edges(&body);
        assert!(chamfers.is_empty());
        assert_eq!(fillets.len(), 1);
        let e = &fillets[0];
        assert!((e.size - 0.001).abs() < 1e-12);
        let arc = e.arc.unwrap();
        assert!((arc.radius - 0.005).abs() < 1e-9, "{arc:?}");
        assert!((arc.centre[2] - 0.010).abs() < 1e-9, "{arc:?}");
        assert!(arc.centre[0].abs() < 1e-12 && arc.centre[1].abs() < 1e-12);
        assert!((arc.length - 0.005 * std::f64::consts::TAU).abs() < 1e-9);
        // Split by later cuts, its pieces are the one whole circle, once.
        let mut piece = *e;
        piece.arc = Some(Arc {
            length: 0.3 * arc.length,
            ..arc
        });
        assert_eq!(whole_circles(vec![*e, piece, *e]), [*e]);
        // A torus touching only the cylinder is no fillet of the edge.
        body.surfaces[0] = Surface::Torus {
            center: [0.0, 0.0, zc - 0.5],
            axis: [0.0, 0.0, 1.0],
            ref_dir: [1.0, 0.0, 0.0],
            major: 4.0,
            minor: 1.0,
        };
        assert!(blend_edges(&body).0.is_empty());
        // A shaft's end rounded by 2 mm, its circle on the end plane cut in
        // two arcs by a later feature: the edge was the whole circle.
        let mut body = shaft_end(
            Surface::Torus {
                center: [0.0, 0.0, 8.0],
                axis: [0.0, 0.0, 1.0],
                ref_dir: [1.0, 0.0, 0.0],
                major: 3.0,
                minor: 2.0,
            },
            3.0,
            8.0,
        );
        body.edges[0].t = [0.0, std::f64::consts::PI];
        body.edges.push(Edge {
            curve: 0,
            t: [std::f64::consts::PI, std::f64::consts::TAU],
            vertices: [0, 0],
            tolerance: 1e-6,
        });
        for f in [0, 1] {
            body.faces[f].loops.push(vec![Coedge {
                edge: 2,
                forward: true,
            }]);
        }
        let (fillets, _) = blend_edges(&body);
        assert_eq!(fillets.len(), 1, "{fillets:?}");
        let arc = fillets[0].arc.unwrap();
        assert!((arc.radius - 0.005).abs() < 1e-9, "{arc:?}");
        assert!((arc.length - 0.005 * std::f64::consts::TAU).abs() < 1e-9);
    }

    /// A shaft of radius 5 about z chamfered 1 mm at 45° into its end
    /// z = 10, the end side of the chamfer rounded later by a fillet of
    /// 0.5 mm (mitcad#2929): the chamfer's cone borders the cylinder it was
    /// made on and the later fillet's torus, whose other side is the end
    /// plane. The edge was the cylinder's circle on the end plane, the
    /// chamfer 1 mm on each.
    #[test]
    fn a_chamfer_with_one_side_rounded_later() {
        let s2 = std::f64::consts::SQRT_2;
        let major = 4.5 - 0.5 * s2;
        let touch = [major + 0.5 / s2, 9.5 + 0.5 / s2];
        let circle = |z: f64, r: f64| Curve::Ellipse {
            center: [0.0, 0.0, z],
            normal: [0.0, 0.0, 1.0],
            major_dir: [1.0, 0.0, 0.0],
            major: r,
            minor: r,
        };
        let face = |surface: usize, loops: &[usize]| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: loops
                .iter()
                .map(|&edge| {
                    vec![Coedge {
                        edge,
                        forward: true,
                    }]
                })
                .collect(),
            point_loops: Vec::new(),
        };
        let edge = |curve: usize| Edge {
            curve,
            t: [0.0, std::f64::consts::TAU],
            vertices: [curve, curve],
            tolerance: 1e-6,
        };
        let vertex = |r: f64, z: f64| Vertex {
            point: [r, 0.0, z],
            tolerance: 1e-6,
        };
        let body = Body {
            surfaces: vec![
                Surface::Cone {
                    origin: [0.0, 0.0, 9.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    radius: 5.0,
                    half_angle: std::f64::consts::FRAC_PI_4,
                },
                Surface::Cone {
                    origin: [0.0, 0.0, 0.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    radius: 5.0,
                    half_angle: 0.0,
                },
                Surface::Torus {
                    center: [0.0, 0.0, 9.5],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    major,
                    minor: 0.5,
                },
                Surface::Plane {
                    origin: [0.0, 0.0, 10.0],
                    normal: [0.0, 0.0, 1.0],
                    u_dir: [1.0, 0.0, 0.0],
                },
            ],
            faces: vec![
                face(0, &[0, 1]),
                face(1, &[0]),
                face(2, &[1, 2]),
                face(3, &[2]),
            ],
            edges: vec![edge(0), edge(1), edge(2)],
            curves: vec![
                circle(9.0, 5.0),
                circle(touch[1], touch[0]),
                circle(10.0, major),
            ],
            vertices: vec![
                vertex(5.0, 9.0),
                vertex(touch[0], touch[1]),
                vertex(major, 10.0),
            ],
            ..Body::default()
        };
        let (_, chamfers) = blend_edges(&body);
        assert_eq!(chamfers.len(), 1, "{chamfers:?}");
        let e = &chamfers[0];
        assert!(
            (e.size - 0.001).abs() < 1e-9 && (e.size2 - 0.001).abs() < 1e-9,
            "{e:?}"
        );
        let arc = e.arc.unwrap();
        assert!((arc.radius - 0.005).abs() < 1e-9, "{arc:?}");
        assert!((arc.centre[2] - 0.010).abs() < 1e-9, "{arc:?}");
        // A chamfer between the end and a pipe thread's taper (half angle
        // 0.05): the edge was where the end meets the taper.
        let at = |z: f64| 5.0 + z * 0.05_f64.tan();
        let cone = |z: f64, half_angle: f64| Surface::Cone {
            origin: [0.0, 0.0, z],
            axis: [0.0, 0.0, 1.0],
            ref_dir: [1.0, 0.0, 0.0],
            radius: at(z),
            half_angle,
        };
        let mut body = shaft_end(cone(9.0, 0.8), 6.0, 9.0);
        body.surfaces[2] = cone(0.0, 0.05);
        body.curves[1] = circle(9.0, at(9.0));
        let (_, chamfers) = blend_edges(&body);
        assert_eq!(chamfers.len(), 1, "{chamfers:?}");
        let arc = chamfers[0].arc.expect("a circular edge");
        assert!((arc.radius - at(10.0) / 1000.0).abs() < 1e-12, "{arc:?}");
    }

    /// A fillet's side that is a surface of revolution (mitcad#2929): a
    /// circle of radius 10 about (r 20, z 0) spun about z. A section of
    /// radius 5 about (5, 0) touches it; the other side, the plane z = 5,
    /// crosses it at r = 20 ± √75, and the edge is the crossing nearer the
    /// section, r = 20 − √75. A section that does not touch it gives none.
    #[test]
    fn a_fillet_s_edge_on_a_spun_profile() {
        let body = Body {
            surfaces: vec![Surface::Revolution {
                curve: Curve::Ellipse {
                    center: [20.0, 0.0, 0.0],
                    normal: [0.0, 1.0, 0.0],
                    major_dir: [1.0, 0.0, 0.0],
                    major: 10.0,
                    minor: 10.0,
                },
                origin: [0.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
            }],
            faces: vec![Face {
                surface: 0,
                reversed: false,
                double_sided: false,
                loops: Vec::new(),
                point_loops: Vec::new(),
            }],
            ..Body::default()
        };
        let (r, z) = on_revolved_profile(
            &body,
            0,
            ([0.0, 1.0], 5.0),
            [0.0; 3],
            [0.0, 0.0, 1.0],
            5.0,
            5.0,
        )
        .unwrap();
        assert!((r - (20.0 - 75.0_f64.sqrt())).abs() < 1e-6, "{r}");
        assert!((z - 5.0).abs() < 1e-6, "{z}");
        assert!(
            on_revolved_profile(
                &body,
                0,
                ([0.0, 1.0], 5.0),
                [0.0; 3],
                [0.0, 0.0, 1.0],
                5.0,
                4.0
            )
            .is_none()
        );
    }

    /// A groove's floor (a cylinder of radius 2.5 mm about z) rounded into
    /// its end wall (the plane z = 12) by a fillet of 2 mm that took the
    /// wall away whole (mitcad#2929): the fillet's torus (major 0.5, minor 2
    /// about z through z = 10) borders only the cylinder about its axis,
    /// along their circle at z = 10, and a later cut across it. The edge was
    /// the cylinder's circle on the plane the section runs into on the
    /// face's side, z = 12, whole (the face cut).
    #[test]
    fn a_fillet_that_took_the_plane_it_ran_into_away_whole() {
        let face = |surface: usize, loops: &[usize]| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: loops
                .iter()
                .map(|&edge| {
                    vec![Coedge {
                        edge,
                        forward: true,
                    }]
                })
                .collect(),
            point_loops: Vec::new(),
        };
        let body = Body {
            surfaces: vec![
                Surface::Torus {
                    center: [0.0, 0.0, 10.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    major: 0.5,
                    minor: 2.0,
                },
                Surface::Cone {
                    origin: [0.0, 0.0, 0.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    radius: 2.5,
                    half_angle: 0.0,
                },
                Surface::Plane {
                    origin: [1.0, 0.0, 0.0],
                    normal: [1.0, 0.0, 0.0],
                    u_dir: [0.0, 1.0, 0.0],
                },
            ],
            faces: vec![face(0, &[0, 1]), face(1, &[0]), face(2, &[1])],
            edges: vec![
                Edge {
                    curve: 0,
                    t: [0.0, std::f64::consts::TAU],
                    vertices: [0, 0],
                    tolerance: 1e-6,
                },
                Edge {
                    curve: 1,
                    t: [0.0, 1.0],
                    vertices: [1, 2],
                    tolerance: 1e-6,
                },
            ],
            curves: vec![
                Curve::Ellipse {
                    center: [0.0, 0.0, 10.0],
                    normal: [0.0, 0.0, 1.0],
                    major_dir: [1.0, 0.0, 0.0],
                    major: 2.5,
                    minor: 2.5,
                },
                Curve::Line {
                    origin: [1.0, -1.0, 11.5],
                    dir: [0.0, 1.0, 0.0],
                },
            ],
            vertices: vec![
                Vertex {
                    point: [2.5, 0.0, 10.0],
                    tolerance: 1e-6,
                },
                Vertex {
                    point: [1.0, -1.0, 11.5],
                    tolerance: 1e-6,
                },
                Vertex {
                    point: [1.0, 0.0, 11.9],
                    tolerance: 1e-6,
                },
            ],
            ..Body::default()
        };
        let (fillets, chamfers) = blend_edges(&body);
        assert!(chamfers.is_empty());
        assert_eq!(fillets.len(), 1, "{fillets:?}");
        let e = &fillets[0];
        assert!((e.size - 0.002).abs() < 1e-12);
        let arc = e.arc.unwrap();
        assert!((arc.radius - 0.0025).abs() < 1e-9, "{arc:?}");
        assert!((arc.centre[2] - 0.012).abs() < 1e-9, "{arc:?}");
        assert!(
            (arc.length - 0.0025 * std::f64::consts::TAU).abs() < 1e-9,
            "{arc:?}"
        );
    }

    /// A pocket of radius 5 mm, 1 mm deep (floor z = 9, top z = 10, both
    /// facing up), its top edge chamfered 1 mm: the cone took the wall
    /// away whole and lies between the top (radius 6) and the floor
    /// (radius 5). The edge was the wall's circle on the top. Between faces
    /// facing opposite ways (a plate's two sides) there is no chamfer.
    #[test]
    fn a_chamfer_that_took_a_wall_away_whole() {
        let pocket = |floor: [f64; 3]| {
            let circle = |centre: P, radius: f64| Curve::Ellipse {
                center: centre,
                normal: [0.0, 0.0, 1.0],
                major_dir: [1.0, 0.0, 0.0],
                major: radius,
                minor: radius,
            };
            let face = |surface: usize, loops: &[usize]| Face {
                surface,
                reversed: false,
                double_sided: false,
                loops: loops
                    .iter()
                    .map(|&edge| {
                        vec![Coedge {
                            edge,
                            forward: true,
                        }]
                    })
                    .collect(),
                point_loops: Vec::new(),
            };
            let edge = |curve: usize| Edge {
                curve,
                t: [0.0, std::f64::consts::TAU],
                vertices: [0, 0],
                tolerance: 1e-6,
            };
            Body {
                surfaces: vec![
                    Surface::Cone {
                        origin: [0.0, 0.0, 9.0],
                        axis: [0.0, 0.0, 1.0],
                        ref_dir: [1.0, 0.0, 0.0],
                        radius: 5.0,
                        half_angle: std::f64::consts::FRAC_PI_4,
                    },
                    Surface::Plane {
                        origin: [0.0, 0.0, 10.0],
                        normal: [0.0, 0.0, 1.0],
                        u_dir: [1.0, 0.0, 0.0],
                    },
                    Surface::Plane {
                        origin: [0.0, 0.0, 9.0],
                        normal: floor,
                        u_dir: [1.0, 0.0, 0.0],
                    },
                ],
                faces: vec![face(0, &[0, 1]), face(1, &[0]), face(2, &[1])],
                edges: vec![edge(0), edge(1)],
                curves: vec![circle([0.0, 0.0, 10.0], 6.0), circle([0.0, 0.0, 9.0], 5.0)],
                vertices: vec![Vertex {
                    point: [6.0, 0.0, 10.0],
                    tolerance: 1e-6,
                }],
                ..Body::default()
            }
        };
        let (fillets, chamfers) = blend_edges(&pocket([0.0, 0.0, 1.0]));
        assert!(fillets.is_empty());
        assert_eq!(chamfers.len(), 1);
        assert!((chamfers[0].size - 0.001).abs() < 1e-12);
        assert!((chamfers[0].size2 - 0.001).abs() < 1e-12);
        assert_end_circle(&chamfers[0]);
        assert!(blend_edges(&pocket([0.0, 0.0, -1.0])).1.is_empty());
    }

    /// A pocket's floor (z = 0, facing up, the pocket at y > 0) and wall
    /// (y = 0, facing the pocket), their edge along x chamfered 4.5 mm
    /// along the floor and 1.59 mm up the wall, 20 mm long: the edge runs
    /// with the floor on its left (along +x seen from above), the floor's
    /// distance its `size`, and says so (mitcad#2930).
    #[test]
    fn a_straight_chamfer_s_edge_runs_with_its_first_size_s_face_on_its_left() {
        let face = |surface: usize, edges: &[usize]| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: vec![
                edges
                    .iter()
                    .map(|&edge| Coedge {
                        edge,
                        forward: true,
                    })
                    .collect(),
            ],
            point_loops: Vec::new(),
        };
        let plane = |origin: P, normal: P| Surface::Plane {
            origin,
            normal,
            u_dir: [1.0, 0.0, 0.0],
        };
        let line = |origin: P, dir: P| Curve::Line { origin, dir };
        let edge = |curve: usize, vertices: [usize; 2]| Edge {
            curve,
            t: [0.0, 1.0],
            vertices,
            tolerance: 1e-6,
        };
        let vertex = |point: P| Vertex {
            point,
            tolerance: 1e-6,
        };
        let s = (1.59f64 * 1.59 + 4.5 * 4.5).sqrt();
        let body = Body {
            surfaces: vec![
                plane([0.0, 4.5, 0.0], [0.0, 1.59 / s, 4.5 / s]),
                plane([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                plane([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                plane([0.0, 0.0, 0.0], [-1.0, 0.0, 0.0]),
                plane([20.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            ],
            faces: vec![
                face(0, &[0, 3, 1, 2]),
                face(1, &[0]),
                face(2, &[1]),
                face(3, &[2]),
                face(4, &[3]),
            ],
            edges: vec![
                edge(0, [0, 2]),
                edge(1, [1, 3]),
                edge(2, [0, 1]),
                edge(3, [2, 3]),
            ],
            curves: vec![
                line([0.0, 4.5, 0.0], [1.0, 0.0, 0.0]),
                line([0.0, 0.0, 1.59], [1.0, 0.0, 0.0]),
                line([0.0, 4.5, 0.0], [0.0, -4.5 / s, 1.59 / s]),
                line([20.0, 4.5, 0.0], [0.0, -4.5 / s, 1.59 / s]),
            ],
            vertices: vec![
                vertex([0.0, 4.5, 0.0]),
                vertex([0.0, 0.0, 1.59]),
                vertex([20.0, 4.5, 0.0]),
                vertex([20.0, 0.0, 1.59]),
            ],
            ..Body::default()
        };
        let (fillets, chamfers) = blend_edges(&body);
        assert!(fillets.is_empty());
        let [c] = &chamfers[..] else {
            panic!("{chamfers:?}");
        };
        assert!(c.size_on_left);
        assert!((c.size - 0.0045).abs() < 1e-9, "{c:?}");
        assert!((c.size2 - 0.00159).abs() < 1e-9, "{c:?}");
        let near = |p: [f64; 3], q: [f64; 3]| p.iter().zip(q).all(|(x, y)| (x - y).abs() < 1e-9);
        assert!(near(c.start, [0.0, 0.0, 0.0]), "{c:?}");
        assert!(near(c.end, [0.02, 0.0, 0.0]), "{c:?}");
    }

    /// A rolling-ball blend of radius 2 mm whose spine runs along z through
    /// (8, 8), touching the planes x = 10 and y = 10 along its contact
    /// edges (10, 8) and (8, 10) from z = 0 to 5: the edge it rounded is
    /// the corner (10, 10), 5 mm long, given by its middle and length. The
    /// face's edge across its end (its points off the ball) is no contact
    /// edge.
    #[test]
    fn a_rolling_ball_blend_s_edge_from_its_spine_and_contact_edges() {
        let line = |origin: V, dir: V| Curve::Line { origin, dir };
        let edge = |curve: usize, t: [f64; 2]| Edge {
            curve,
            t,
            vertices: [0, 0],
            tolerance: 1e-6,
        };
        let across = 2.0_f64.sqrt() * 2.0;
        let body = Body {
            surfaces: vec![Surface::Plane {
                origin: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                u_dir: [1.0, 0.0, 0.0],
            }],
            faces: vec![Face {
                surface: 0,
                reversed: false,
                double_sided: false,
                loops: vec![
                    [0, 1, 2]
                        .into_iter()
                        .map(|edge| Coedge {
                            edge,
                            forward: true,
                        })
                        .collect(),
                ],
                point_loops: Vec::new(),
            }],
            edges: vec![
                edge(0, [0.0, 5.0]),
                edge(1, [0.0, 5.0]),
                edge(2, [0.0, across]),
            ],
            curves: vec![
                line([10.0, 8.0, 0.0], [0.0, 0.0, 1.0]),
                line([8.0, 10.0, 0.0], [0.0, 0.0, 1.0]),
                line([10.0, 8.0, 0.0], [-0.5_f64.sqrt(), 0.5_f64.sqrt(), 0.0]),
            ],
            vertices: vec![Vertex {
                point: [10.0, 8.0, 0.0],
                tolerance: 1e-6,
            }],
            ..Body::default()
        };
        let spine = line([8.0, 8.0, 0.0], [0.0, 0.0, 1.0]);
        let e = rolling_edge(&body, 0, &spine, [0.0, 5.0], 2.0).expect("its edge");
        let near = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-9);
        assert!((e.size - 0.002).abs() < 1e-12);
        assert!(near(e.start, [0.01, 0.01, 0.0]), "{e:?}");
        assert!(near(e.end, [0.01, 0.01, 0.005]), "{e:?}");
        let along = e.along.expect("its middle and length");
        assert!(near(along.mid, [0.01, 0.01, 0.0025]), "{along:?}");
        assert!((along.length - 0.005).abs() < 1e-9, "{along:?}");
        // Without one of its contact edges it gives none.
        let mut one = body.clone();
        one.faces[0].loops[0].remove(1);
        assert!(rolling_edge(&one, 0, &spine, [0.0, 5.0], 2.0).is_none());
    }

    /// A floor (z = 0) with a wall (x = 0) along y from 0 to 30 mm and a
    /// boss of radius 5 mm about (20, 10) standing on it: the edge between
    /// the floor and the wall is the line, the one between the floor and
    /// the boss its whole circle, the wall and the boss share none
    /// (mitcad#2929).
    #[test]
    fn the_edges_between_two_faces() {
        let face = |surface: usize, edges: &[usize]| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: vec![
                edges
                    .iter()
                    .map(|&edge| Coedge {
                        edge,
                        forward: true,
                    })
                    .collect(),
            ],
            point_loops: Vec::new(),
        };
        let body = Body {
            surfaces: vec![
                Surface::Plane {
                    origin: [0.0, 0.0, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    u_dir: [1.0, 0.0, 0.0],
                },
                Surface::Plane {
                    origin: [0.0, 0.0, 0.0],
                    normal: [-1.0, 0.0, 0.0],
                    u_dir: [0.0, 1.0, 0.0],
                },
                Surface::Cone {
                    origin: [20.0, 10.0, 0.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    radius: 5.0,
                    half_angle: 0.0,
                },
            ],
            faces: vec![face(0, &[0, 1]), face(1, &[0]), face(2, &[1])],
            edges: vec![
                Edge {
                    curve: 0,
                    t: [0.0, 30.0],
                    vertices: [0, 1],
                    tolerance: 1e-6,
                },
                Edge {
                    curve: 1,
                    t: [0.0, std::f64::consts::TAU],
                    vertices: [2, 2],
                    tolerance: 1e-6,
                },
            ],
            curves: vec![
                Curve::Line {
                    origin: [0.0, 0.0, 0.0],
                    dir: [0.0, 1.0, 0.0],
                },
                Curve::Ellipse {
                    center: [20.0, 10.0, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    major_dir: [1.0, 0.0, 0.0],
                    major: 5.0,
                    minor: 5.0,
                },
            ],
            ..Body::default()
        };
        let far = |p: V, q: V| (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
        let line = edges_between(&body, 0, 1, 0.002).unwrap();
        assert_eq!(line.len(), 1);
        assert!(far(line[0].start, [0.0, 0.0, 0.0]) < 1e-12);
        assert!(far(line[0].end, [0.0, 0.03, 0.0]) < 1e-12);
        assert!(line[0].arc.is_none() && (line[0].size - 0.002).abs() < 1e-12);
        let circle = edges_between(&body, 0, 2, 0.002).unwrap();
        assert_eq!(circle.len(), 1);
        let arc = circle[0].arc.unwrap();
        assert!(far(arc.centre, [0.02, 0.01, 0.0]) < 1e-12);
        assert!((arc.radius - 0.005).abs() < 1e-12);
        assert!((arc.length - 0.005 * std::f64::consts::TAU).abs() < 1e-9);
        assert!((circle[0].size - 0.002).abs() < 1e-12);
        assert_eq!(edges_between(&body, 1, 2, 0.002), Some(Vec::new()));
    }

    /// A straight fillet of a chain that ends on the chain's torus round a
    /// circular edge (mitcad#5923: a block's upright edges rounded with 10
    /// mm, then its front face's loop with 2 mm): the torus about z (major
    /// 8, minor 2, centred at z = 28) between the front plane z = 30 and
    /// the upright fillet's cylinder about z of radius 10. The straight
    /// edge on y = 10, z = 30 ran into the circle tangent to it, at (0, 10,
    /// 30); a line crossing the cylinder (y = 6) ends at the crossing
    /// nearest the blend's end. A torus without a cylinder about its axis
    /// beside it gives no end.
    #[test]
    fn a_fillet_of_a_chain_ends_where_its_line_meets_the_torus_s_cylinder() {
        let face = |surface: usize, edges: &[usize]| Face {
            surface,
            reversed: false,
            double_sided: false,
            loops: vec![
                edges
                    .iter()
                    .map(|&edge| Coedge {
                        edge,
                        forward: true,
                    })
                    .collect(),
            ],
            point_loops: Vec::new(),
        };
        let body = |near: [f64; 3], cylinder_at: [f64; 3]| Body {
            surfaces: vec![
                Surface::Plane {
                    origin: [0.0, 0.0, 30.0],
                    normal: [0.0, 0.0, 1.0],
                    u_dir: [1.0, 0.0, 0.0],
                },
                Surface::Torus {
                    center: [0.0, 0.0, 28.0],
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    major: 8.0,
                    minor: 2.0,
                },
                Surface::Cone {
                    origin: cylinder_at,
                    axis: [0.0, 0.0, 1.0],
                    ref_dir: [1.0, 0.0, 0.0],
                    radius: 10.0,
                    half_angle: 0.0,
                },
            ],
            // The blend (its surface does not matter here), the torus at
            // its end, the cylinder beside the torus.
            faces: vec![face(0, &[0]), face(1, &[0, 1]), face(2, &[1])],
            edges: vec![
                Edge {
                    curve: 0,
                    t: [0.0, 1.0],
                    vertices: [0, 0],
                    tolerance: 1e-6,
                },
                Edge {
                    curve: 0,
                    t: [0.0, 1.0],
                    vertices: [1, 1],
                    tolerance: 1e-6,
                },
            ],
            curves: vec![Curve::Line {
                origin: near,
                dir: [1.0, 0.0, 0.0],
            }],
            vertices: vec![
                Vertex {
                    point: near,
                    tolerance: 1e-6,
                },
                Vertex {
                    point: [10.0, 0.0, 28.0],
                    tolerance: 1e-6,
                },
            ],
            ..Body::default()
        };
        let at = |b: &Body, line: (V, V)| {
            let faces_of = edge_faces(b);
            end_on(b, &faces_of, 0, [0, 0], 1, line)
        };
        let close = |p: V, q: V| p.iter().zip(q).all(|(x, y)| (x - y).abs() < 1e-9);
        let b = body([0.0, 9.0, 29.0], [0.0, 0.0, 0.0]);
        let p = at(&b, ([-20.0, 10.0, 30.0], [1.0, 0.0, 0.0])).unwrap();
        assert!(close(p, [0.0, 10.0, 30.0]), "{p:?}");
        let b = body([-8.0, 6.0, 29.0], [0.0, 0.0, 0.0]);
        let p = at(&b, ([-20.0, 6.0, 30.0], [1.0, 0.0, 0.0])).unwrap();
        assert!(close(p, [-8.0, 6.0, 30.0]), "{p:?}");
        // The cylinder about another axis: not the circle the torus rounds.
        let b = body([0.0, 9.0, 29.0], [3.0, 0.0, 0.0]);
        assert_eq!(at(&b, ([-20.0, 10.0, 30.0], [1.0, 0.0, 0.0])), None);
    }
}
