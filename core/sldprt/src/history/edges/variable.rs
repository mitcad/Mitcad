// SPDX-License-Identifier: MIT
//! The edges of a fillet whose radius runs along them (`VarFillet_c`,
//! mitcad#6526), from its stored faces.
//!
//! The feature keeps two radii per edge, the k-th edge's as its dimensions
//! 2k and 2k + 1 from 0, and names its face over the k-th edge by the place
//! k + 1 *(NIST's FTC 7: VarFillet1's four edges of 12.9 to 12.7 mm and
//! VarFillet3's eight of 7.214 to 7.122 mm, their faces' records in the
//! order 1, 4, 3, 2 with the same two sides as the edges' records 1, 4, 3
//! and 2)*. The stored face is a B-spline surface tangent to both sides
//! along its two long edges: how far those lie from the line where the
//! sides meet gives the radius all along, so which end has which radius and
//! how it runs between them are read there, not guessed.
//!
//! Lengths are in mm here, except what [`VariableEdge`] keeps.

use super::*;
use crate::history::faces::surface_normal;

/// How far (the sine of the angle) the face's normal may differ from its
/// side's where they touch.
const TANGENT: f64 = 5e-3;

/// How far (mm) the radius along a stored face may lie from the file's radii
/// run along it: a few micrometres of the file's own approximation.
const RADIUS: f64 = 3e-3;

/// An edge a fillet of variable radius rounded.
#[derive(Debug, Clone, PartialEq)]
pub struct VariableEdge {
    /// Its face's place among the feature's: the edge's number, from 1.
    pub place: i64,
    pub start: V,
    pub end: V,
    /// The radius (metres) at parts of the edge's length from its start.
    pub radii: Vec<(f64, f64)>,
}

/// How a radius runs from one end of an edge to the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Law {
    Straight,
    /// Level at both ends.
    Smooth,
}

impl Law {
    fn at(self, t: f64) -> f64 {
        match self {
            Law::Straight => t,
            Law::Smooth => t * t * (3.0 - 2.0 * t),
        }
    }
}

impl VariableEdge {
    /// Whether the radius runs from `radii`'s first at the edge's end to its
    /// second at the start (true) or the other way, and its law, as the
    /// stored face shows them; None where it shows neither.
    pub fn run(&self, radii: [f64; 2]) -> Option<(bool, Law)> {
        let off = |turned: bool, law: Law| {
            let [a, b] = if turned { [radii[1], radii[0]] } else { radii };
            self.radii
                .iter()
                .map(|(t, r)| (a + (b - a) * law.at(*t) - r).abs())
                .fold(0.0, f64::max)
        };
        let ways = [
            (false, Law::Straight),
            (false, Law::Smooth),
            (true, Law::Straight),
            (true, Law::Smooth),
        ];
        ways.into_iter()
            .map(|(turned, law)| (off(turned, law), turned, law))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|(d, ..)| !self.radii.is_empty() && *d * 1000.0 < RADIUS)
            .map(|(_, turned, law)| (turned, law))
    }
}

/// The edges the faces that `feature` names on a body rounded (`ids` the
/// faces' names, `order` the features in the history's order, as
/// [`blend_edges_ordered`] takes them). A face whose sides are not two
/// planes gives none.
pub fn variable_edges(
    body: &Body,
    ids: &[Vec<Vec<i64>>],
    order: &[u32],
    feature: u32,
) -> Vec<VariableEdge> {
    let faces_of = edge_faces(body);
    let ordered = in_history_order(ids, order);
    let mut out = Vec::new();
    for f in 0..body.faces.len() {
        let place = ids
            .get(f)
            .into_iter()
            .flatten()
            .find(|n| n.len() > 4 && n[1] == i64::from(feature))
            .map(|n| n[4]);
        if let Some(place) = place
            && let Some(edge) = variable_edge(body, &faces_of, &ordered, f, place)
        {
            out.push(edge);
        }
    }
    out
}

fn variable_edge(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    f: usize,
    place: i64,
) -> Option<VariableEdge> {
    const STEPS: usize = 16;
    let surface = body
        .surfaces
        .get(body.faces.get(f)?.surface)
        .filter(|s| matches!(s, Surface::BSpline(_)))?;
    // Its sides: planes tangent to it along their shared edges, each with
    // points of those.
    let mut sides: Vec<(usize, (V, V), Vec<V>)> = Vec::new();
    for (e, other) in neighbours(body, faces_of, f) {
        let Some(plane) = plane_of(body, other) else {
            continue;
        };
        let edge = body.edges.get(e)?;
        let curve = body.curves.get(edge.curve)?;
        let points: Vec<V> = (0..=STEPS)
            .map(|k| {
                let s = k as f64 / STEPS as f64;
                v3(curve.eval(edge.t[0] + s * (edge.t[1] - edge.t[0])))
            })
            .collect();
        let normal = surface_normal(surface, points[STEPS / 2])?;
        let across = cross(normal, plane.1);
        if dot(across, across).sqrt() > TANGENT {
            continue;
        }
        match sides.iter_mut().find(|(g, ..)| *g == other) {
            Some((_, _, p)) => p.extend(points),
            None => sides.push((other, plane, points)),
        }
    }
    let [(a, plane_a, on_a), (b, plane_b, on_b)] = &sides[..] else {
        return None;
    };
    let line = meet(*plane_a, *plane_b)?;
    let (s, e) = original_edge_along(body, faces_of, ids, f, [*a, *b], line)?;
    let along = |p: V| dot(sub(p, line.0), line.1);
    let across = |p: V| {
        let w = sub(p, line.0);
        let t = dot(w, line.1);
        [0, 1, 2].map(|i| w[i] - t * line.1[i])
    };
    // Half the angle between the sides, seen from the line.
    let (ua, ub) = (
        unit(across(on_a[STEPS / 2]))?,
        unit(across(on_b[STEPS / 2]))?,
    );
    let half = (0.5 * dot(ua, ub).clamp(-1.0, 1.0).acos()).tan();
    let (t0, t1) = (along(s), along(e));
    if (t1 - t0).abs() < 1e-6 {
        return None;
    }
    let radii = on_a
        .iter()
        .chain(on_b)
        .map(|&p| {
            let w = across(p);
            (
                (along(p) - t0) / (t1 - t0),
                dot(w, w).sqrt() * half / 1000.0,
            )
        })
        .collect();
    Some(VariableEdge {
        place,
        start: s.map(|x| x / 1000.0),
        end: e.map(|x| x / 1000.0),
        radii,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_asm::brep::{BSplineSurface, Coedge, Edge, Face, Vertex};

    /// The edge along z where x = 0 and y = 0 meet, 0 to 40 mm, rounded by a
    /// radius that runs straight from 4 to 2 mm: its face the quarter
    /// circles about (r, r) joined by lines, its long edges on the planes.
    fn rounded() -> (Body, Vec<Vec<Vec<i64>>>) {
        let (r0, r1, l) = (4.0, 2.0, 40.0);
        let w = 0.5f64.sqrt();
        let surface = Surface::BSpline(BSplineSurface {
            u_degree: 2,
            v_degree: 1,
            u_knots: vec![0.0, 1.0],
            u_mults: vec![3, 3],
            v_knots: vec![0.0, 1.0],
            v_mults: vec![2, 2],
            nu: 3,
            nv: 2,
            poles: vec![
                [0.0, r0, 0.0],
                [0.0, r1, l],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, l],
                [r0, 0.0, 0.0],
                [r1, 0.0, l],
            ],
            weights: Some(vec![1.0, 1.0, w, w, 1.0, 1.0]),
            u_periodic: false,
            v_periodic: false,
            u_closed: false,
            v_closed: false,
        });
        let plane = |origin: V, normal: V, u_dir: V| Surface::Plane {
            origin,
            normal,
            u_dir,
        };
        let line = |a: V, b: V| Curve::Line {
            origin: a,
            dir: sub(b, a),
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
        let points = [[0.0, r0, 0.0], [0.0, r1, l], [r0, 0.0, 0.0], [r1, 0.0, l]];
        let body = Body {
            surfaces: vec![
                surface,
                plane([0.0; 3], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                plane([0.0; 3], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
                plane([0.0; 3], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
                plane([0.0, 0.0, l], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            ],
            faces: vec![
                face(0, &[0, 1, 2, 3]),
                face(1, &[0]),
                face(2, &[1]),
                face(3, &[2]),
                face(4, &[3]),
            ],
            edges: vec![
                edge(0, [0, 1]),
                edge(1, [2, 3]),
                edge(2, [0, 2]),
                edge(3, [1, 3]),
            ],
            curves: vec![
                line(points[0], points[1]),
                line(points[2], points[3]),
                line(points[0], points[2]),
                line(points[1], points[3]),
            ],
            vertices: points
                .iter()
                .map(|p| Vertex {
                    point: *p,
                    tolerance: 1e-6,
                })
                .collect(),
            ..Body::default()
        };
        let mut ids = vec![Vec::new(); 5];
        ids[0] = vec![vec![56, 458, 7, 0, 3]];
        (body, ids)
    }

    #[test]
    fn a_variable_fillet_s_edge_and_radii_from_its_face() {
        let (body, ids) = rounded();
        let edges = variable_edges(&body, &ids, &[], 458);
        assert_eq!(edges.len(), 1, "{edges:?}");
        let e = &edges[0];
        assert_eq!(e.place, 3);
        let mut ends = [e.start[2], e.end[2]];
        ends.sort_by(f64::total_cmp);
        assert!(ends[0].abs() < 1e-9 && (ends[1] - 0.04).abs() < 1e-9);
        // The larger radius where z is 0, whichever way the edge runs.
        let turned = e.start[2] > e.end[2];
        assert_eq!(e.run([0.004, 0.002]), Some((turned, Law::Straight)));
        assert_eq!(e.run([0.002, 0.004]), Some((!turned, Law::Straight)));
        // Radii the face does not have.
        assert_eq!(e.run([0.004, 0.003]), None);
        // Another feature's.
        assert!(variable_edges(&body, &ids, &[], 459).is_empty());
        // A fillet of one radius gives no edge for such a face, and says so.
        let (fillets, _, rest) = blend_edges_and_rest(&body, &ids, &[]);
        assert!(fillets.is_empty());
        assert_eq!(rest, [(458, "spline")]);
        // A radius level at both ends.
        let level = VariableEdge {
            place: 1,
            start: [0.0; 3],
            end: [0.0, 0.0, 0.04],
            radii: (0..=8)
                .map(|k| {
                    let t = f64::from(k) / 8.0;
                    (t, 0.004 - 0.002 * Law::Smooth.at(t))
                })
                .collect(),
        };
        assert_eq!(level.run([0.004, 0.002]), Some((false, Law::Smooth)));
        assert_eq!(level.run([0.002, 0.004]), Some((true, Law::Smooth)));
    }
}
