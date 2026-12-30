// SPDX-License-Identifier: MIT
//! The shapes of a loudspeaker study's pictures (mitcad#7998): a section
//! through the elements of the air, their outside, and a plane of points
//! around the box. Millimeters; the values are phasors, so that a picture can
//! be played.

use std::collections::HashMap;

use mitcad_acoustics::Complex;
use mitcad_vec3::{self as v3, Vec3};

use super::loudspeaker_air::{Axes, inside};

/// Triangles with a value at each point.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub values: Vec<Complex>,
}

/// The edges of a tetrahedron by its corners.
const EDGES: [[usize; 2]; 6] = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];

fn point(p: &[f32; 3]) -> Vec3 {
    p.map(f64::from)
}

/// The section of elements by a plane, the values taken along their edges.
pub fn section(
    nodes: &[[f32; 3]],
    tets: &[[u32; 4]],
    values: &[Complex],
    origin: Vec3,
    normal: Vec3,
) -> Shown {
    let height: Vec<f64> = nodes
        .iter()
        .map(|p| v3::dot(v3::sub(point(p), origin), normal))
        .collect();
    let mut out = Shown::default();
    let mut known: HashMap<(u32, u32), u32> = HashMap::new();
    for tet in tets {
        let above = |k: usize| height[tet[k] as usize] >= 0.0;
        let mut cut = |[i, j]: [usize; 2]| -> u32 {
            let (a, b) = (tet[i].min(tet[j]), tet[i].max(tet[j]));
            *known.entry((a, b)).or_insert_with(|| {
                let (ha, hb) = (height[a as usize], height[b as usize]);
                let share = ha / (ha - hb);
                let (pa, pb) = (point(&nodes[a as usize]), point(&nodes[b as usize]));
                out.points.push(v3::add_scaled(pa, v3::sub(pb, pa), share));
                let (va, vb) = (values[a as usize], values[b as usize]);
                out.values.push(va + (vb - va) * share);
                out.points.len() as u32 - 1
            })
        };
        let crossed: Vec<[usize; 2]> = EDGES
            .into_iter()
            .filter(|[i, j]| above(*i) != above(*j))
            .collect();
        match crossed[..] {
            [a, b, c] => {
                let corners = [cut(a), cut(b), cut(c)];
                out.triangles.push(corners);
            }
            // The first and the last of the four have no corner in common:
            // they are across from each other.
            [a, b, c, d] => {
                let [a, b, c, d] = [cut(a), cut(b), cut(c), cut(d)];
                out.triangles.push([a, b, d]);
                out.triangles.push([a, d, c]);
            }
            _ => {}
        }
    }
    out
}

/// The outside of the elements: the faces only one of them has.
pub fn outside(nodes: &[[f32; 3]], tets: &[[u32; 4]], values: &[Complex]) -> Shown {
    const FACES: [[usize; 3]; 4] = [[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]];
    let mut faces: HashMap<[u32; 3], ([u32; 3], u32)> = HashMap::new();
    for tet in tets {
        for face in FACES {
            let own = face.map(|k| tet[k]);
            let mut key = own;
            key.sort_unstable();
            faces.entry(key).or_insert((own, 0)).1 += 1;
        }
    }
    let mut outer: Vec<[u32; 3]> = faces
        .into_values()
        .filter(|(_, count)| *count == 1)
        .map(|(face, _)| face)
        .collect();
    outer.sort_unstable();
    let mut place: HashMap<u32, u32> = HashMap::new();
    let mut out = Shown::default();
    for face in outer {
        let corners = face.map(|node| {
            *place.entry(node).or_insert_with(|| {
                out.points.push(point(&nodes[node as usize]));
                out.values.push(values[node as usize]);
                out.points.len() as u32 - 1
            })
        });
        out.triangles.push(corners);
    }
    out
}

/// A plane of points around a place, `half` to each side, `count` steps
/// across; the triangles between them.
pub fn plane(origin: Vec3, normal: Vec3, half: f64, count: usize) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let Some(axes) = Axes::along(origin, normal) else {
        return (Vec::new(), Vec::new());
    };
    let across = count + 1;
    let at = |k: usize| half * (2.0 * k as f64 / count.max(1) as f64 - 1.0);
    let points = (0..across * across)
        .map(|k| axes.point([at(k % across), at(k / across)], 0.0))
        .collect();
    let mut triangles = Vec::with_capacity(2 * count * count);
    for y in 0..count {
        for x in 0..count {
            let corner = |dx: usize, dy: usize| ((y + dy) * across + x + dx) as u32;
            triangles.push([corner(0, 0), corner(1, 0), corner(1, 1)]);
            triangles.push([corner(0, 0), corner(1, 1), corner(0, 1)]);
        }
    }
    (points, triangles)
}

/// Which places lie outside a closed surface.
pub fn open_places(points: Vec<Vec3>, triangles: Vec<[u32; 3]>, places: &[Vec3]) -> Vec<bool> {
    let surface = mitcad_tetmesh::Triangulation {
        faces: vec![0; triangles.len()],
        points,
        triangles,
    };
    places.iter().map(|p| !inside(&surface, *p)).collect()
}

/// The points with a value and the triangles between them alone.
pub fn known(points: &[Vec3], triangles: &[[u32; 3]], values: &[Option<Complex>]) -> Shown {
    let mut out = Shown::default();
    let place: Vec<Option<u32>> = points
        .iter()
        .zip(values)
        .map(|(p, value)| {
            value.map(|value| {
                out.points.push(*p);
                out.values.push(value);
                out.points.len() as u32 - 1
            })
        })
        .collect();
    for [a, b, c] in triangles {
        let corner = |node: &u32| place[*node as usize];
        if let (Some(a), Some(b), Some(c)) = (corner(a), corner(b), corner(c)) {
            out.triangles.push([a, b, c]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cube of side 10 as six tetrahedra around its diagonal, with a value
    /// that grows evenly along x and turns with z.
    fn cube() -> (Vec<[f32; 3]>, Vec<[u32; 4]>, Vec<Complex>) {
        let nodes: Vec<[f32; 3]> = (0..8u8)
            .map(|i| [0, 1, 2].map(|k| if (i >> k) & 1 == 1 { 10.0 } else { 0.0 }))
            .collect();
        let tets = vec![
            [0, 1, 3, 7],
            [0, 3, 2, 7],
            [0, 2, 6, 7],
            [0, 6, 4, 7],
            [0, 4, 5, 7],
            [0, 5, 1, 7],
        ];
        let values = nodes
            .iter()
            .map(|p| Complex::new(f64::from(p[0]), f64::from(p[2])))
            .collect();
        (nodes, tets, values)
    }

    fn area(shown: &Shown) -> f64 {
        shown
            .triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| shown.points[i as usize]);
                0.5 * v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a)))
            })
            .sum()
    }

    /// A section covers the plane's part of the cube once, whichever way it
    /// goes through the elements, with the values that belong there.
    #[test]
    fn a_section_covers_the_plane_once() {
        let (nodes, tets, values) = cube();
        let slanted = v3::unit([1.0, 0.3, 0.2]).unwrap();
        for normal in [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], slanted] {
            let shown = section(&nodes, &tets, &values, [4.0, 5.0, 5.0], normal);
            // It meets the four sides along x: the square over the cosine.
            let steepest = normal.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            assert!((area(&shown) - 100.0 / steepest).abs() < 1e-9);
            for (p, value) in shown.points.iter().zip(&shown.values) {
                assert!((value - Complex::new(p[0], p[2])).norm() < 1e-9);
            }
        }
        let skin = outside(&nodes, &tets, &values);
        assert_eq!((skin.points.len(), skin.triangles.len()), (8, 12));
        assert!((area(&skin) - 600.0).abs() < 1e-9);
    }

    /// A plane's points without a value leave a hole.
    #[test]
    fn a_plane_leaves_out_what_is_not_known() {
        let (points, triangles) = plane([1.0, 2.0, 3.0], [0.0, 0.0, 1.0], 5.0, 4);
        assert_eq!((points.len(), triangles.len()), (25, 32));
        assert!(points.iter().all(|p| p[2] == 3.0));
        let values: Vec<_> = (0..25)
            .map(|k| (k != 12).then_some(Complex::new(1.0, 0.0)))
            .collect();
        let shown = known(&points, &triangles, &values);
        // Six triangles meet at the middle point.
        assert_eq!((shown.points.len(), shown.triangles.len()), (24, 26));
    }
}
