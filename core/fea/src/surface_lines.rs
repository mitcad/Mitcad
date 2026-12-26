// SPDX-License-Identifier: MIT
//! What is drawn over a result's coloured surface (mitcad#6728): the
//! elements' edges, a grid of evenly spaced lines, and places on the bodies
//! (a support's or a load's symbols) carried along with the deformation.
//!
//! All of it is found on the surface at rest and drawn on the surface as
//! the view has it: both are [`crate::surface::node_field`]s of one mesh, so
//! that they share their vertex numbers. A line's end is a share of the way
//! along a triangle's side, so that the lines follow whatever moves the
//! vertices, and there are the same lines in the same order at every scale.

use std::collections::{HashMap, HashSet};

use mitcad_vec3::{self as v3, Vec3};

use crate::contacts::closest_on_triangle;
use crate::cut::CutPlane;
use crate::mesh::{Mesh, TET10_EDGES};
use crate::surface::SurfaceField;

/// The most planes a grid cuts the surface with, over the three axes.
pub const MOST_GRID_PLANES: usize = 600;

/// How far off a grid's plane still counts as on it, as a share of the
/// grid's size: a flat face lying in the plane has nodes a rounding off it.
const ON_PLANE: f64 = 1e-6;

/// How far from the surface a place may lie and still go along with it, as
/// a share of the bodies' box: the symbols are placed on the bodies' own
/// surface, which the mesh follows with its elements' faces.
const REACH: f64 = 0.02;

/// A place on a triangle's side: `share` of the way from the vertex `from`
/// to the vertex `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidePlace {
    pub from: u32,
    pub to: u32,
    pub share: f64,
}

impl SidePlace {
    fn vertex(index: u32) -> Self {
        Self {
            from: index,
            to: index,
            share: 0.0,
        }
    }

    fn at(&self, points: &[Vec3]) -> Vec3 {
        let (a, b) = (points[self.from as usize], points[self.to as usize]);
        v3::add_scaled(a, v3::sub(b, a), self.share)
    }

    fn value(&self, values: &[f64]) -> f64 {
        let (a, b) = (values[self.from as usize], values[self.to as usize]);
        if self.share == 0.0 {
            a
        } else {
            a + (b - a) * self.share
        }
    }
}

/// A piece of a line on the surface.
pub type SurfaceLine = [SidePlace; 2];

/// The element edges on the outside of a mesh, corner to mid-edge node to
/// corner, each once: from the first `solid_triangles` triangles of
/// `surface`, a [`crate::surface::node_field`]'s four per element face
/// (what beams and shells add after them has no solid elements).
pub fn element_edges(surface: &SurfaceField, solid_triangles: usize) -> Vec<SurfaceLine> {
    let mut drawn: HashSet<(u32, u32)> = HashSet::new();
    let mut lines = Vec::new();
    let solid = &surface.triangles[..solid_triangles.min(surface.triangles.len())];
    for face in solid.as_chunks::<4>().0 {
        // Corners 0, 1, 2 and the mid nodes of (0, 1), (1, 2), (2, 0).
        let ([c0, m01, m20], [_, c1, m12], c2) = (face[0], face[1], face[2][2]);
        for (from, middle, to) in [(c0, m01, c1), (c1, m12, c2), (c2, m20, c0)] {
            if drawn.insert((from.min(to), from.max(to))) {
                lines.push([SidePlace::vertex(from), SidePlace::vertex(middle)]);
                lines.push([SidePlace::vertex(middle), SidePlace::vertex(to)]);
            }
        }
    }
    lines
}

/// The element edges on a surface that is not the whole outside of `mesh`,
/// each half of an edge once: what is left of the bodies when elements broke
/// ([`crate::ImpactResults::broken_surface`]), whose triangles do not lie in
/// fours. `surface` is valued with the number of each vertex's node.
pub fn element_edges_left(surface: &SurfaceField, mesh: &Mesh) -> Vec<SurfaceLine> {
    let node_of = |vertex: u32| surface.values[vertex as usize] as usize;
    let on: HashSet<usize> = surface.values.iter().map(|node| *node as usize).collect();
    let mut halves: HashSet<(usize, usize)> = HashSet::new();
    for element in &mesh.elements {
        for (edge, ends) in TET10_EDGES.iter().enumerate() {
            let middle = element.nodes[4 + edge];
            if on.contains(&middle) {
                halves.extend(ends.map(|end| (element.nodes[end], middle)));
            }
        }
    }
    let mut drawn: HashSet<(u32, u32)> = HashSet::new();
    let mut lines = Vec::new();
    for [a, b, c] in &surface.triangles {
        for (from, to) in [(*a, *b), (*b, *c), (*c, *a)] {
            let (i, j) = (node_of(from), node_of(to));
            if (halves.contains(&(i, j)) || halves.contains(&(j, i)))
                && drawn.insert((from.min(to), from.max(to)))
            {
                lines.push([SidePlace::vertex(from), SidePlace::vertex(to)]);
            }
        }
    }
    lines
}

/// The box around the surface's points; None without any.
fn bounds(points: &[Vec3]) -> Option<[Vec3; 2]> {
    let first = *points.first()?;
    let (mut low, mut high) = (first, first);
    for p in points {
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    Some([low, high])
}

/// The grid on the surface at rest: where the planes x, y and z = every
/// whole multiple of `size` (mm, above 0) cross its triangles. None when it
/// would take more than [`MOST_GRID_PLANES`] planes.
pub fn grid_lines(rest: &SurfaceField, size: f64) -> Option<Vec<SurfaceLine>> {
    let Some([low, high]) = bounds(&rest.points) else {
        return Some(Vec::new());
    };
    let planes: f64 = (0..3)
        .map(|k| (high[k] / size).floor() - (low[k] / size).ceil() + 1.0)
        .sum();
    // No number: a size of nothing.
    if planes.is_nan() || planes > MOST_GRID_PLANES as f64 {
        return None;
    }
    let on = ON_PLANE * size;
    let mut lines = Vec::new();
    for triangle in &rest.triangles {
        let corners = triangle.map(|v| rest.points[v as usize]);
        for axis in 0..3 {
            let along = corners.map(|p| p[axis]);
            let lowest = along.iter().copied().fold(f64::INFINITY, f64::min);
            let highest = along.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let first = ((lowest - on) / size).ceil() as i64;
            let last = ((highest + on) / size).floor() as i64;
            for number in first..=last {
                let level = number as f64 * size;
                // Points on the plane count as below it: a line along a side
                // two triangles share is drawn once, and a face lying in the
                // plane has none.
                let above = along.map(|c| c - level > on);
                let mut ends = Vec::with_capacity(2);
                for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                    if above[i] == above[j] {
                        continue;
                    }
                    // From the lower vertex number, the same place for both
                    // triangles of the side.
                    let (i, j) = if triangle[i] < triangle[j] {
                        (i, j)
                    } else {
                        (j, i)
                    };
                    ends.push(SidePlace {
                        from: triangle[i],
                        to: triangle[j],
                        share: ((level - along[i]) / (along[j] - along[i])).clamp(0.0, 1.0),
                    });
                }
                if let [a, b] = ends[..]
                    && v3::distance(a.at(&rest.points), b.at(&rest.points)) > on
                {
                    lines.push([a, b]);
                }
            }
        }
    }
    Some(lines)
}

/// A vertex of its own after the field's others; its number.
fn push(out: &mut SurfaceField, point: Vec3, value: f64) -> u32 {
    out.points.push(point);
    out.values.push(value);
    (out.points.len() - 1) as u32
}

/// Puts `lines` of the surface `drawn` on the field the view gets, as pairs
/// of its vertices; places between vertices become vertices of their own,
/// after the others, valued by their share. Without a section `out` is
/// `drawn` itself, whose vertices are then used as they are; with one the
/// lines keep the part behind its `plane`. The field's lowest and highest
/// value stay.
pub fn put_lines(
    out: &mut SurfaceField,
    drawn: &SurfaceField,
    lines: &[SurfaceLine],
    plane: Option<&CutPlane>,
) -> Vec<[u32; 2]> {
    let mut known: HashMap<(u32, u32, u64), u32> = HashMap::new();
    let mut pairs = Vec::with_capacity(lines.len());
    for line in lines {
        let points = line.map(|end| end.at(&drawn.points));
        let values = line.map(|end| end.value(&drawn.values));
        let distances = points.map(|p| plane.map_or(-1.0, |plane| plane.distance(p)));
        if distances.iter().all(|d| *d > 0.0) {
            continue;
        }
        pairs.push([0, 1].map(|k| {
            if distances[k] > 0.0 {
                // Past the section: the end moves back to it.
                let share = (distances[k] / (distances[k] - distances[1 - k])).clamp(0.0, 1.0);
                let point = v3::add_scaled(points[k], v3::sub(points[1 - k], points[k]), share);
                let value = values[k] + (values[1 - k] - values[k]) * share;
                return push(out, point, value);
            }
            let end = line[k];
            if plane.is_none() && end.share == 0.0 {
                return end.from;
            }
            *known
                .entry((end.from, end.to, end.share.to_bits()))
                .or_insert_with(|| push(out, points[k], values[k]))
        }));
    }
    pairs
}

/// The surface at rest and as drawn, asked where a place on the bodies has
/// gone.
pub struct Carrier<'a> {
    rest: &'a SurfaceField,
    drawn: &'a SurfaceField,
    low: Vec3,
    cell: f64,
    reach: f64,
    /// The triangles near each cell of the bodies' box.
    near: HashMap<[i64; 3], Vec<usize>>,
}

impl<'a> Carrier<'a> {
    /// `rest` and `drawn` are fields of one mesh at two scales.
    pub fn new(rest: &'a SurfaceField, drawn: &'a SurfaceField) -> Self {
        let [low, high] = bounds(&rest.points).unwrap_or_default();
        let size = v3::distance(low, high);
        let mut carrier = Self {
            rest,
            drawn,
            low,
            cell: (size / 32.0).max(f64::MIN_POSITIVE),
            reach: REACH * size,
            near: HashMap::new(),
        };
        if size <= 0.0 || rest.points.len() != drawn.points.len() {
            return carrier;
        }
        for (index, triangle) in rest.triangles.iter().enumerate() {
            let corners = triangle.map(|v| rest.points[v as usize]);
            let Some([from, to]) = bounds(&corners) else {
                continue;
            };
            let first = carrier.cell_of(from.map(|v| v - carrier.reach));
            let last = carrier.cell_of(to.map(|v| v + carrier.reach));
            for x in first[0]..=last[0] {
                for y in first[1]..=last[1] {
                    for z in first[2]..=last[2] {
                        carrier.near.entry([x, y, z]).or_default().push(index);
                    }
                }
            }
        }
        carrier
    }

    fn cell_of(&self, p: Vec3) -> [i64; 3] {
        [0, 1, 2].map(|k| ((p[k] - self.low[k]) / self.cell).floor() as i64)
    }

    /// Where `p`, a place on the bodies at rest, is drawn: moved as the
    /// nearest place of the surface is; `p` itself when the surface is not
    /// near it.
    pub fn moved(&self, p: Vec3) -> Vec3 {
        let mut best: Option<(f64, usize, Vec3)> = None;
        for &index in self.near.get(&self.cell_of(p)).into_iter().flatten() {
            let corners = self.rest.triangles[index].map(|v| self.rest.points[v as usize]);
            let on = closest_on_triangle(p, &corners);
            let distance = v3::distance(p, on);
            if distance <= self.reach && best.is_none_or(|(least, ..)| distance < least) {
                best = Some((distance, index, on));
            }
        }
        let Some((_, index, on)) = best else {
            return p;
        };
        let triangle = self.rest.triangles[index].map(|v| v as usize);
        let shares = shares_of(on, &triangle.map(|v| self.rest.points[v]));
        let mut moved = p;
        for (vertex, share) in triangle.into_iter().zip(shares) {
            let by = v3::sub(self.drawn.points[vertex], self.rest.points[vertex]);
            moved = v3::add_scaled(moved, by, share);
        }
        moved
    }
}

/// How much each corner of the triangle has of `p`, a place on it.
fn shares_of(p: Vec3, [a, b, c]: &[Vec3; 3]) -> [f64; 3] {
    let normal = v3::cross(v3::sub(*b, *a), v3::sub(*c, *a));
    let whole = v3::dot(normal, normal);
    if whole <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let part = |q: Vec3, r: Vec3| v3::dot(v3::cross(v3::sub(q, p), v3::sub(r, p)), normal) / whole;
    [part(*b, *c), part(*c, *a), part(*a, *b)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square plate of side 10 at z = 0 as `node_field` gives an element
    /// face's: two element faces of four triangles each, valued by x.
    fn plate(lift: f64) -> SurfaceField {
        let corner = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let place = |x: f64, y: f64| [x, y, lift * x];
        let mut field = SurfaceField::default();
        for [x, y] in corner {
            field.points.push(place(x, y));
        }
        // The middles of 0-1, 1-2, 2-0, 2-3 and 3-0.
        for (a, b) in [(0, 1), (1, 2), (2, 0), (2, 3), (3, 0)] {
            let ([ax, ay], [bx, by]): ([f64; 2], [f64; 2]) = (corner[a], corner[b]);
            field.points.push(place((ax + bx) / 2.0, (ay + by) / 2.0));
        }
        field.values = field.points.iter().map(|p| p[0]).collect();
        for [c0, c1, c2, m01, m12, m20] in [[0, 1, 2, 4, 5, 6], [0, 2, 3, 6, 7, 8]] {
            field.triangles.extend([
                [c0, m01, m20],
                [m01, c1, m12],
                [m20, m12, c2],
                [m01, m12, m20],
            ]);
        }
        field.max = 10.0;
        field
    }

    fn length(field: &SurfaceField, pairs: &[[u32; 2]]) -> f64 {
        pairs
            .iter()
            .map(|pair| {
                let [a, b] = pair.map(|v| field.points[v as usize]);
                v3::distance(a, b)
            })
            .sum()
    }

    #[test]
    fn the_element_edges_are_the_faces_sides_each_once() {
        let rest = plate(0.0);
        let lines = element_edges(&rest, rest.triangles.len());
        // Four sides and one diagonal, two pieces each.
        assert_eq!(lines.len(), 10);
        let mut out = rest.clone();
        let pairs = put_lines(&mut out, &rest, &lines, None);
        assert!((length(&out, &pairs) - (40.0 + 200f64.sqrt())).abs() < 1e-9);
        // Drawn between the vertices there are.
        assert_eq!(out.points.len(), rest.points.len());
        // A beam's or a shell's triangles after the solids' have none.
        assert_eq!(element_edges(&rest, 4).len(), 6);
        assert!(element_edges(&rest, 0).is_empty());
    }

    #[test]
    fn the_grid_has_a_line_every_size_and_goes_with_the_surface() {
        let rest = plate(0.0);
        let lines = grid_lines(&rest, 2.5).expect("a grid");
        let mut out = rest.clone();
        let pairs = put_lines(&mut out, &rest, &lines, None);
        // x and y = 0, 2.5, 5 and 7.5 across the plate; the far sides at 10
        // have nothing above them.
        assert!((length(&out, &pairs) - 80.0).abs() < 1e-9);
        for pair in &pairs {
            for v in pair.map(|v| v as usize) {
                let [x, y, _] = out.points[v];
                let on = |c: f64| ((c / 2.5) - (c / 2.5).round()).abs() < 1e-9;
                assert!(on(x) || on(y), "{x} {y}");
                assert!((out.values[v] - x).abs() < 1e-9);
            }
        }
        assert_eq!((out.min, out.max), (rest.min, rest.max));
        // Tilted as a deformed shape is: the same lines on it.
        let tilted = plate(0.5);
        let mut raised = tilted.clone();
        let again = put_lines(&mut raised, &tilted, &lines, None);
        assert_eq!(again, pairs);
        assert!(
            raised
                .points
                .iter()
                .all(|p| (p[2] - 0.5 * p[0]).abs() < 1e-9)
        );
    }

    #[test]
    fn a_face_lying_a_rounding_off_a_plane_of_the_grid_has_no_scribble() {
        let mut rest = plate(0.0);
        for (index, p) in rest.points.iter_mut().enumerate() {
            p[2] = 10.0 + if index % 2 == 0 { 1e-12 } else { -1e-12 };
        }
        let lines = grid_lines(&rest, 5.0).expect("a grid");
        let mut out = rest.clone();
        let pairs = put_lines(&mut out, &rest, &lines, None);
        assert!((length(&out, &pairs) - 40.0).abs() < 1e-6);
    }

    #[test]
    fn a_grid_too_fine_for_the_bodies_is_none() {
        assert!(grid_lines(&plate(0.0), 0.01).is_none());
        assert!(grid_lines(&plate(0.0), 0.0).is_none());
        assert!(grid_lines(&SurfaceField::default(), 1.0).is_some_and(|l| l.is_empty()));
    }

    #[test]
    fn a_section_keeps_the_lines_behind_it() {
        let rest = plate(0.0);
        let lines = element_edges(&rest, rest.triangles.len());
        let plane = CutPlane::new([4.0, 0.0, 0.0], [1.0, 0.0, 0.0]).expect("a plane");
        let mut out = SurfaceField::default();
        let pairs = put_lines(&mut out, &rest, &lines, Some(&plane));
        // The side at x = 0, 4 of the two along x and of the diagonal.
        assert!((length(&out, &pairs) - (18.0 + 32f64.sqrt())).abs() < 1e-9);
        assert!(out.points.iter().all(|p| p[0] <= 4.0 + 1e-12));
        for (point, value) in out.points.iter().zip(&out.values) {
            assert!((point[0] - value).abs() < 1e-9);
        }
    }

    #[test]
    fn a_place_on_the_bodies_goes_with_them_and_one_off_them_stays() {
        let (rest, drawn) = (plate(0.0), plate(0.5));
        let carrier = Carrier::new(&rest, &drawn);
        let near = |a: Vec3, b: Vec3| v3::distance(a, b) < 1e-9;
        assert!(near(carrier.moved([4.0, 3.0, 0.0]), [4.0, 3.0, 2.0]));
        // A little off the elements' flat faces, as a round face is.
        assert!(near(carrier.moved([4.0, 3.0, 0.1]), [4.0, 3.0, 2.1]));
        assert!(near(carrier.moved([10.0, 10.0, 0.0]), [10.0, 10.0, 5.0]));
        assert!(near(carrier.moved([4.0, 3.0, 6.0]), [4.0, 3.0, 6.0]));
    }
}
