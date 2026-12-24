// SPDX-License-Identifier: MIT
//! Section views of results (mitcad#1335 section 14, mitcad#3881): a
//! plane through the results, the part of the bodies on its front side
//! (where its normal points) taken away so that the inside shows.
//!
//! Two parts make the section: the outside surface's triangles on the
//! back side, those the plane crosses clipped to it (their values
//! interpolated along the cut sides), and the cut face itself, where the
//! plane crosses the elements. For the cut face each tet10 is split into
//! its eight linear sub-tetrahedra (the four corner ones and the inner
//! octahedron split along the diagonal between the mid nodes of edges
//! (0, 2) and (1, 3)); a sub-tetrahedron the plane crosses gives a
//! triangle or a quadrilateral whose corners lie on its sides, the values
//! interpolated linearly between the nodes' values. Everything is cut at
//! the places the nodes are drawn (deformed by the shown scale), so the
//! section is of the shape the view shows. The cut face's triangles face
//! along the plane's normal, towards the viewer of the section.

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};

use crate::mesh::Mesh;
use crate::surface::SurfaceField;

/// A section plane: through `origin`, the side `normal` points to taken
/// away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutPlane {
    origin: Vec3,
    normal: Vec3,
}

impl CutPlane {
    /// The plane through `origin` with `normal` (any length but zero);
    /// None for a zero or non-finite normal or origin.
    pub fn new(origin: Vec3, normal: Vec3) -> Option<Self> {
        if !origin.iter().all(|v| v.is_finite()) {
            return None;
        }
        let normal = v3::unit(normal)?;
        normal
            .iter()
            .all(|v| v.is_finite())
            .then_some(Self { origin, normal })
    }

    pub fn origin(&self) -> Vec3 {
        self.origin
    }

    /// The unit normal.
    pub fn normal(&self) -> Vec3 {
        self.normal
    }

    /// The signed distance of `p`: positive on the side taken away.
    pub fn distance(&self, p: Vec3) -> f64 {
        v3::dot(v3::sub(p, self.origin), self.normal)
    }
}

/// The eight linear sub-tetrahedra of a tet10 by local node (mid nodes 4
/// to 9 on the edges (0, 1), (1, 2), (0, 2), (0, 3), (1, 3), (2, 3)).
const SUB_TETS: [[usize; 4]; 8] = [
    [0, 4, 6, 7],
    [4, 1, 5, 8],
    [6, 5, 2, 9],
    [7, 8, 9, 3],
    [6, 8, 4, 5],
    [6, 8, 5, 9],
    [6, 8, 9, 7],
    [6, 8, 7, 4],
];

/// The sides of a tetrahedron.
const TET_SIDES: [[usize; 2]; 6] = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];

/// A section: the field drawn and how many of its triangles are the cut
/// face (the last ones).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub field: SurfaceField,
    pub cut_triangles: usize,
}

/// A field being built, its vertices shared by key.
#[derive(Default)]
struct Builder {
    field: SurfaceField,
    kept: HashMap<u32, u32>,
    crossings: HashMap<(u32, u32), u32>,
    cut: HashMap<(usize, usize), u32>,
}

impl Builder {
    fn push(&mut self, point: Vec3, value: f64) -> u32 {
        self.field.points.push(point);
        self.field.values.push(value);
        (self.field.points.len() - 1) as u32
    }

    fn finish(mut self) -> SurfaceField {
        let field = &mut self.field;
        field.min = field.values.iter().copied().fold(f64::INFINITY, f64::min);
        field.max = field
            .values
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        if field.values.is_empty() {
            field.min = 0.0;
            field.max = 0.0;
        }
        self.field
    }
}

/// Where the plane crosses the side from `a` (distance `da`, value `va`)
/// to `b`: the point and the value there.
fn crossing(a: Vec3, b: Vec3, da: f64, db: f64, va: f64, vb: f64) -> (Vec3, f64) {
    let t = if (da - db).abs() > 0.0 {
        (da / (da - db)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    (v3::add_scaled(a, v3::sub(b, a), t), va + (vb - va) * t)
}

/// The outside's triangles on the back side of the plane, clipped to it.
fn clip_outside(field: &SurfaceField, plane: &CutPlane, out: &mut Builder) {
    let distance: Vec<f64> = field.points.iter().map(|p| plane.distance(*p)).collect();
    let kept = |d: f64| d <= 0.0;
    for triangle in &field.triangles {
        let d = triangle.map(|v| distance[v as usize]);
        let inside = d.iter().filter(|&&d| kept(d)).count();
        if inside == 0 {
            continue;
        }
        let mut polygon: Vec<u32> = Vec::with_capacity(4);
        for k in 0..3 {
            let (a, b) = (triangle[k], triangle[(k + 1) % 3]);
            let (da, db) = (distance[a as usize], distance[b as usize]);
            if kept(da) {
                let index = match out.kept.get(&a) {
                    Some(&index) => index,
                    None => {
                        let index = out.push(field.points[a as usize], field.values[a as usize]);
                        out.kept.insert(a, index);
                        index
                    }
                };
                polygon.push(index);
            }
            if kept(da) != kept(db) {
                let key = (a.min(b), a.max(b));
                let index = match out.crossings.get(&key) {
                    Some(&index) => index,
                    None => {
                        let (p, q) = (key.0 as usize, key.1 as usize);
                        let (point, value) = crossing(
                            field.points[p],
                            field.points[q],
                            distance[p],
                            distance[q],
                            field.values[p],
                            field.values[q],
                        );
                        let index = out.push(point, value);
                        out.crossings.insert(key, index);
                        index
                    }
                };
                polygon.push(index);
            }
        }
        for k in 1..polygon.len().saturating_sub(1) {
            out.field
                .triangles
                .push([polygon[0], polygon[k], polygon[k + 1]]);
        }
    }
}

/// The cut face: where the plane crosses the elements' sub-tetrahedra.
fn cut_face(
    mesh: &Mesh,
    places: &[Vec3],
    node_values: &[f64],
    plane: &CutPlane,
    out: &mut Builder,
) -> usize {
    let distance: Vec<f64> = places.iter().map(|p| plane.distance(*p)).collect();
    let normal = plane.normal();
    // Two directions in the plane, to order a quadrilateral's corners.
    let u = v3::unit(v3::cross(
        normal,
        if normal[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        },
    ))
    .unwrap_or([0.0, 0.0, 1.0]);
    let w = v3::cross(normal, u);
    let mut count = 0;
    for element in &mesh.elements {
        // Elements wholly on one side are passed over at once.
        let node_sides = element.nodes.map(|n| distance[n] <= 0.0);
        if node_sides.iter().all(|&s| s) || node_sides.iter().all(|&s| !s) {
            continue;
        }
        for sub in &SUB_TETS {
            let nodes = sub.map(|local| element.nodes[local]);
            let side = nodes.map(|n| distance[n] <= 0.0);
            if side.iter().all(|&s| s) || side.iter().all(|&s| !s) {
                continue;
            }
            let mut corners: Vec<(u32, Vec3)> = Vec::with_capacity(4);
            for [i, j] in TET_SIDES {
                if side[i] == side[j] {
                    continue;
                }
                let key = (nodes[i].min(nodes[j]), nodes[i].max(nodes[j]));
                let index = match out.cut.get(&key) {
                    Some(&index) => index,
                    None => {
                        let (p, q) = key;
                        let (point, value) = crossing(
                            places[p],
                            places[q],
                            distance[p],
                            distance[q],
                            node_values[p],
                            node_values[q],
                        );
                        let index = out.push(point, value);
                        out.cut.insert(key, index);
                        index
                    }
                };
                corners.push((index, out.field.points[index as usize]));
            }
            if corners.len() < 3 {
                continue;
            }
            // Around their middle in the plane.
            let middle = v3::scale(
                corners.iter().fold([0.0; 3], |s, (_, p)| v3::add(s, *p)),
                1.0 / corners.len() as f64,
            );
            corners.sort_by(|(_, a), (_, b)| {
                let angle = |p: &Vec3| {
                    let d = v3::sub(*p, middle);
                    v3::dot(d, w).atan2(v3::dot(d, u))
                };
                angle(a).total_cmp(&angle(b))
            });
            for k in 1..corners.len() - 1 {
                let mut triangle = [corners[0], corners[k], corners[k + 1]];
                let facing = v3::cross(
                    v3::sub(triangle[1].1, triangle[0].1),
                    v3::sub(triangle[2].1, triangle[0].1),
                );
                if v3::dot(facing, normal) < 0.0 {
                    triangle.swap(1, 2);
                }
                out.field.triangles.push(triangle.map(|(index, _)| index));
                count += 1;
            }
        }
    }
    count
}

/// The section of `field` (the outside of `mesh` as drawn, with values)
/// by `plane`: its triangles on the back side, clipped, then the cut face
/// through the elements, with `places` (each node where it is drawn) and
/// `node_values` (each node's value). The lowest and highest values are
/// those of the section.
pub fn section_field(
    field: &SurfaceField,
    mesh: &Mesh,
    places: &[Vec3],
    node_values: &[f64],
    plane: &CutPlane,
) -> Section {
    let mut out = Builder::default();
    clip_outside(field, plane, &mut out);
    let cut_triangles = if places.len() == mesh.nodes.len() && node_values.len() == mesh.nodes.len()
    {
        cut_face(mesh, places, node_values, plane, &mut out)
    } else {
        0
    };
    Section {
        field: out.finish(),
        cut_triangles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Tet10;
    use crate::surface::node_field;

    /// One tet10 on the corners (0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)
    /// with its mid nodes halfway, valued by x.
    fn tet() -> (Mesh, Vec<f64>) {
        let c = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let mid = |a: usize, b: usize| v3::scale(v3::add(c[a], c[b]), 0.5);
        let nodes = vec![
            c[0],
            c[1],
            c[2],
            c[3],
            mid(0, 1),
            mid(1, 2),
            mid(0, 2),
            mid(0, 3),
            mid(1, 3),
            mid(2, 3),
        ];
        let values = nodes.iter().map(|p| p[0]).collect();
        let mesh = Mesh {
            nodes,
            elements: vec![Tet10 {
                nodes: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                body: 0,
            }],
            faces: Vec::new(),
            edges: Vec::new(),
            vertices: Vec::new(),
        };
        (mesh, values)
    }

    fn area(field: &SurfaceField, triangles: &[[u32; 3]]) -> f64 {
        triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|v| field.points[v as usize]);
                0.5 * v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a)))
            })
            .sum()
    }

    #[test]
    fn a_plane_across_a_tet_cuts_its_section_exactly() {
        let (mesh, values) = tet();
        let field = node_field(&mesh, &values, None, 0.0);
        let plane = CutPlane::new([0.25, 0.0, 0.0], [2.0, 0.0, 0.0]).expect("a plane");
        let section = section_field(&field, &mesh, &mesh.nodes, &values, &plane);
        let drawn = &section.field;
        assert!(section.cut_triangles > 0);
        // Nothing past the plane; the cut face on it, valued x = 0.25.
        assert!(drawn.points.iter().all(|p| p[0] <= 0.25 + 1e-12));
        let cut = &drawn.triangles[drawn.triangles.len() - section.cut_triangles..];
        for triangle in cut {
            for &v in triangle {
                assert!((drawn.points[v as usize][0] - 0.25).abs() < 1e-12);
                assert!((drawn.values[v as usize] - 0.25).abs() < 1e-12);
            }
            let [a, b, c] = triangle.map(|v| drawn.points[v as usize]);
            assert!(
                v3::cross(v3::sub(b, a), v3::sub(c, a))[0] >= 0.0,
                "faces +x"
            );
        }
        // The section of the tet at x = 0.25: a right triangle with legs 0.75.
        assert!((area(drawn, cut) - 0.75 * 0.75 / 2.0).abs() < 1e-12);
        assert!((drawn.max - 0.25).abs() < 1e-12);
        assert!(drawn.min.abs() < 1e-12);
        // The outside kept: its area on the three faces through the origin
        // and the slanted face's part, all at x <= 0.25.
        let outside = &drawn.triangles[..drawn.triangles.len() - section.cut_triangles];
        let kept_area = area(drawn, outside);
        // x = 0 face 0.5; y = 0 and z = 0 faces 0.5 - 0.75²/2 each; the
        // slanted face's part (√3/2)(1 - 0.75²).
        let expected = 0.5 + 2.0 * (0.5 - 0.28125) + 3f64.sqrt() / 2.0 * (1.0 - 0.5625);
        assert!(
            (kept_area - expected).abs() < 1e-12,
            "{kept_area} {expected}"
        );
    }

    #[test]
    fn a_plane_beside_the_mesh_keeps_all_or_nothing() {
        let (mesh, values) = tet();
        let field = node_field(&mesh, &values, None, 0.0);
        let behind = CutPlane::new([2.0, 0.0, 0.0], [1.0, 0.0, 0.0]).expect("a plane");
        let all = section_field(&field, &mesh, &mesh.nodes, &values, &behind);
        assert_eq!(all.cut_triangles, 0);
        assert_eq!(all.field.triangles.len(), field.triangles.len());
        let ahead = CutPlane::new([-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]).expect("a plane");
        let none = section_field(&field, &mesh, &mesh.nodes, &values, &ahead);
        assert!(none.field.triangles.is_empty());
        assert!(none.field.points.is_empty());
        assert!(CutPlane::new([0.0; 3], [0.0; 3]).is_none());
    }
}
