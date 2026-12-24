// SPDX-License-Identifier: MIT
//! Loads on a part of the faces (mitcad#6151): a force or a pressure on the
//! area a flat outline cuts out of them ([`LoadArea`]), and a liquid's
//! pressure below its surface ([`Liquid`]).
//!
//! The part need not follow the mesh. Each boundary triangle is cut by the
//! outline's bands and by the liquid's surface in its own coordinates, and
//! what is left is integrated on its own with the triangle's shape
//! functions. The cut is exact on a triangle with straight sides, so a
//! force keeps its size and the moment of its area on any mesh; a triangle
//! with a curved side is first divided into 64, and so is only its cut's
//! outline an approximation.

use mitcad_vec3::{self as v3, Vec3};

use crate::element::{self, SurfacePoint, TRI_GAUSS6, tri6_shape};
use crate::error::FeaError;
use crate::loads::Out;
use crate::mesh::Mesh;

/// A flat area: the inside of closed outlines in a plane.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadArea {
    origin: Vec3,
    x: Vec3,
    y: Vec3,
    /// How far a face may lie from the plane to be under the area.
    tolerance: f64,
    /// The area cut into bands along x, disjoint, by rising y.
    bands: Vec<Band>,
}

/// A trapezoid between two values of v, its sides given by u there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Band {
    v: [f64; 2],
    left: [f64; 2],
    right: [f64; 2],
}

impl LoadArea {
    /// The inside of `loops` (closed polygons, the holes among them) in
    /// the plane through `origin` with the unit axes `x` and `y`; `None`
    /// when they enclose nothing. Faces within `tolerance` of the plane
    /// lie under it.
    pub fn new(
        origin: Vec3,
        x: Vec3,
        y: Vec3,
        loops: &[Vec<[f64; 2]>],
        tolerance: f64,
    ) -> Option<Self> {
        let x = v3::unit(x)?;
        let y = v3::unit(v3::add_scaled(y, x, -v3::dot(x, y)))?;
        let points = loops.iter().flatten();
        if points.clone().flatten().any(|c| !c.is_finite()) {
            return None;
        }
        let mut levels: Vec<f64> = points.map(|p| p[1]).collect();
        levels.sort_by(f64::total_cmp);
        let height = levels.last()? - levels.first()?;
        levels.dedup_by(|a, b| *a - *b <= 1e-9 * height);
        let mut bands = Vec::new();
        for pair in levels.windows(2) {
            let v = [pair[0], pair[1]];
            let middle = (v[0] + v[1]) / 2.0;
            // The sides that cross the band: u at its two levels.
            let mut sides: Vec<[f64; 2]> = Vec::new();
            for polygon in loops {
                for (i, a) in polygon.iter().enumerate() {
                    let b = polygon[(i + 1) % polygon.len()];
                    if (a[1] < middle) == (b[1] < middle) {
                        continue;
                    }
                    sides.push(v.map(|level| {
                        let t = ((level - a[1]) / (b[1] - a[1])).clamp(0.0, 1.0);
                        a[0] + t * (b[0] - a[0])
                    }));
                }
            }
            sides.sort_by(|a, b| (a[0] + a[1]).total_cmp(&(b[0] + b[1])));
            for &[left, right] in sides.as_chunks::<2>().0 {
                if right[0] + right[1] > left[0] + left[1] {
                    bands.push(Band { v, left, right });
                }
            }
        }
        (!bands.is_empty()).then_some(Self {
            origin,
            x,
            y,
            tolerance,
            bands,
        })
    }

    /// Its size.
    pub fn area(&self) -> f64 {
        self.bands
            .iter()
            .map(|b| (b.v[1] - b.v[0]) * (b.right[0] + b.right[1] - b.left[0] - b.left[1]) / 2.0)
            .sum()
    }

    /// The normal of its plane.
    pub fn normal(&self) -> Vec3 {
        v3::cross(self.x, self.y)
    }

    /// Places spread over it about `step` apart, its outline's corners
    /// among them no nearer each other than that along the outline.
    pub fn places(&self, step: f64) -> Vec<Vec3> {
        let mut out = Vec::new();
        let (Some(first), Some(last)) = (self.bands.first(), self.bands.last()) else {
            return out;
        };
        let (low, high) = (first.v[0], last.v[1]);
        let rows = ((high - low) / step).ceil().clamp(1.0, 1e4) as usize;
        for row in 0..=rows {
            // A little inside at the two ends, where a band may be a point.
            let v = (low + (high - low) * row as f64 / rows as f64)
                .clamp(low + 1e-6 * (high - low), high - 1e-6 * (high - low));
            for band in self.bands.iter().filter(|b| b.v[0] <= v && v < b.v[1]) {
                let t = (v - band.v[0]) / (band.v[1] - band.v[0]);
                let left = band.left[0] + t * (band.left[1] - band.left[0]);
                let right = band.right[0] + t * (band.right[1] - band.right[0]);
                let columns = ((right - left) / step).ceil().clamp(1.0, 1e4) as usize;
                for column in 0..=columns {
                    let u = left + (right - left) * column as f64 / columns as f64;
                    out.push(v3::add_scaled(
                        v3::add_scaled(self.origin, self.x, u),
                        self.y,
                        v,
                    ));
                }
            }
        }
        out
    }

    /// Triangles that cover it, to draw it with.
    pub fn triangles(&self) -> Vec<[Vec3; 3]> {
        let at = |u: f64, v: f64| v3::add_scaled(v3::add_scaled(self.origin, self.x, u), self.y, v);
        let mut out = Vec::with_capacity(2 * self.bands.len());
        for b in &self.bands {
            let corners = [
                at(b.left[0], b.v[0]),
                at(b.right[0], b.v[0]),
                at(b.right[1], b.v[1]),
                at(b.left[1], b.v[1]),
            ];
            if b.right[0] > b.left[0] {
                out.push([corners[0], corners[1], corners[2]]);
            }
            if b.right[1] > b.left[1] {
                out.push([corners[0], corners[2], corners[3]]);
            }
        }
        out
    }

    /// The part of the triangle `corners` under the area, as its size;
    /// nothing for a triangle off the plane or square to it.
    pub fn covers(&self, corners: &[Vec3; 3]) -> f64 {
        let full = v3::norm(v3::cross(
            v3::sub(corners[1], corners[0]),
            v3::sub(corners[2], corners[0]),
        )) / 2.0;
        self.cut(corners).iter().map(|p| 2.0 * full * size(p)).sum()
    }

    /// The polygons the area leaves of a flat triangle, in the triangle's
    /// own coordinates (the shares of its second and third corner).
    fn cut(&self, corners: &[Vec3; 3]) -> Vec<Vec<[f64; 2]>> {
        let normal = v3::cross(self.x, self.y);
        let own = v3::unit(v3::cross(
            v3::sub(corners[1], corners[0]),
            v3::sub(corners[2], corners[0]),
        ));
        if own.is_none_or(|own| v3::dot(own, normal).abs() < 0.5) {
            return Vec::new();
        }
        let from = corners.map(|p| v3::sub(p, self.origin));
        if from
            .iter()
            .any(|p| v3::dot(*p, normal).abs() > self.tolerance)
        {
            return Vec::new();
        }
        let u = from.map(|p| v3::dot(p, self.x));
        let v = from.map(|p| v3::dot(p, self.y));
        let low = v.iter().copied().fold(f64::INFINITY, f64::min);
        let high = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mut out = Vec::new();
        for band in &self.bands {
            if band.v[1] <= low || band.v[0] >= high {
                continue;
            }
            let side = |s: [f64; 2], k: usize| {
                s[0] + (s[1] - s[0]) * (v[k] - band.v[0]) / (band.v[1] - band.v[0])
            };
            let mut polygon = WHOLE.to_vec();
            for inside in [
                std::array::from_fn(|k| v[k] - band.v[0]),
                std::array::from_fn(|k| band.v[1] - v[k]),
                std::array::from_fn(|k| u[k] - side(band.left, k)),
                std::array::from_fn(|k| side(band.right, k) - u[k]),
            ] {
                polygon = clip(&polygon, inside);
            }
            if polygon.len() >= 3 {
                out.push(polygon);
            }
        }
        out
    }
}

/// A whole triangle in its own coordinates.
const WHOLE: [[f64; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];

/// A polygon's size in the triangle's coordinates (the whole one: ½).
fn size(polygon: &[[f64; 2]]) -> f64 {
    (0..polygon.len())
        .map(|i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// The part of a polygon where a function with the values `at` at the
/// triangle's corners is not negative.
fn clip(polygon: &[[f64; 2]], at: [f64; 3]) -> Vec<[f64; 2]> {
    let value = |p: &[f64; 2]| at[0] + p[0] * (at[1] - at[0]) + p[1] * (at[2] - at[0]);
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (i, a) in polygon.iter().enumerate() {
        let b = &polygon[(i + 1) % polygon.len()];
        let (fa, fb) = (value(a), value(b));
        if fa >= 0.0 {
            out.push(*a);
        }
        if (fa >= 0.0) != (fb >= 0.0) {
            let t = fa / (fa - fb);
            out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
    }
    out
}

/// A liquid that stands against the faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Liquid {
    /// A point of its surface.
    pub surface: Vec3,
    /// The way gravity pulls (any length but zero).
    pub down: Vec3,
    /// How much the pressure grows per length of depth: its density times
    /// gravity's acceleration.
    pub per_depth: f64,
}

impl Liquid {
    /// The depth of a place below the surface (negative above it).
    pub fn depth(&self, place: Vec3) -> f64 {
        v3::unit(self.down).map_or(0.0, |down| v3::dot(v3::sub(place, self.surface), down))
    }
}

/// What acts on a part of the faces.
#[derive(Clone, Debug, PartialEq)]
pub enum PartLoad {
    /// A total force, spread evenly.
    Force(Vec3),
    /// A pressure, positive pushing into the body; with a liquid it is that
    /// of the gas on its surface, which presses the faces above the surface
    /// too, and below it the liquid's own is added, growing with the depth.
    Pressure {
        /// The pressure (of the gas, with a liquid).
        pressure: f64,
        /// The liquid; none: the pressure is the same everywhere.
        liquid: Option<Liquid>,
    },
}

/// Adds `load` on the part of the faces tagged `tags` under `area` (none:
/// the whole faces) to `out`.
pub(crate) fn load(
    mesh: &Mesh,
    name: &str,
    tags: &[u32],
    area: Option<&LoadArea>,
    load: &PartLoad,
    out: &mut Out<'_>,
) -> Result<(), FeaError> {
    let setup = |text: String| Err(FeaError::Setup(text));
    if mesh.faces_tagged(tags).next().is_none() {
        return setup(format!("load {name} selects nothing in the mesh"));
    }
    match load {
        PartLoad::Force(force) => {
            let size = integrate(mesh, tags, area, None, None, None, |_| [0.0; 3]);
            if size <= 0.0 {
                return setup(format!("load {name}: its area does not lie on its faces"));
            }
            let traction = v3::scale(*force, 1.0 / size);
            integrate(mesh, tags, area, None, None, Some(out), |_| traction);
        }
        PartLoad::Pressure { pressure, liquid } => {
            if let Some(liquid) = liquid
                && (v3::unit(liquid.down).is_none()
                    || !(liquid.per_depth.is_finite() && liquid.per_depth >= 0.0))
            {
                return setup(format!(
                    "load {name}: a liquid needs a density and a direction of gravity"
                ));
            }
            if on_pressed(mesh, tags, area, *pressure, liquid.as_ref(), None, out) <= 0.0 {
                return setup(match (area, liquid) {
                    (None, Some(_)) => {
                        format!("load {name}: the liquid does not reach its faces")
                    }
                    (Some(_), Some(_)) => format!(
                        "load {name}: its area does not lie on its faces below the liquid's surface"
                    ),
                    _ => format!("load {name}: its area does not lie on its faces"),
                });
            }
        }
    }
    Ok(())
}

/// Adds a pressure on a part of the faces to `out` and returns the size of
/// the part pressed. A gas presses alike on all it touches, so `pressure`
/// acts above a liquid's surface as below it. With `moved` (the nodes'
/// displaced places) it pushes on the displaced faces; the part and the
/// depths stay those of the faces as they were.
pub(crate) fn on_pressed(
    mesh: &Mesh,
    tags: &[u32],
    area: Option<&LoadArea>,
    pressure: f64,
    liquid: Option<&Liquid>,
    moved: Option<&[Vec3]>,
    out: &mut Out<'_>,
) -> f64 {
    let mut size = 0.0;
    if liquid.is_none() || pressure != 0.0 {
        size = integrate(mesh, tags, area, None, moved, Some(&mut *out), |point| {
            v3::scale(point.normal, -pressure)
        });
    }
    if let Some(liquid) = liquid {
        let wet = integrate(mesh, tags, area, Some(liquid), moved, Some(out), |point| {
            let deep = liquid.per_depth * liquid.depth(point.point).max(0.0);
            v3::scale(point.normal, -deep)
        });
        size = size.max(wet);
    }
    size
}

/// Each node's share of the part of the faces tagged `tags` under `area`
/// (the integral of its shape function, by node), and the part's size.
pub(crate) fn shares(mesh: &Mesh, tags: &[u32], area: &LoadArea) -> (Vec<f64>, f64) {
    let mut forces = vec![[0.0; 3]; mesh.nodes.len()];
    let mut out = Out::Nodes(&mut forces);
    let size = integrate(mesh, tags, Some(area), None, None, Some(&mut out), |_| {
        [1.0, 0.0, 0.0]
    });
    (forces.into_iter().map(|f| f[0]).collect(), size)
}

/// How many times finer a triangle with a curved side is cut along each
/// side.
const CURVED: usize = 8;

/// Integrates `traction` over the part of the faces tagged `tags` under
/// `area` and below `liquid`'s surface into `out` (when given); returns
/// the part's size. A point's place is on the faces as they are, its
/// normal and size on `moved` when that is given.
fn integrate(
    mesh: &Mesh,
    tags: &[u32],
    area: Option<&LoadArea>,
    liquid: Option<&Liquid>,
    moved: Option<&[Vec3]>,
    mut out: Option<&mut Out<'_>>,
    traction: impl Fn(&SurfacePoint) -> Vec3,
) -> f64 {
    let mut total = 0.0;
    for face in mesh.faces_tagged(tags) {
        let nodes = mesh.face_nodes(face);
        let x = nodes.map(|node| mesh.nodes[node]);
        let on = moved.map_or(x, |moved| nodes.map(|node| moved[node]));
        let longest = [(0, 1), (1, 2), (2, 0)]
            .iter()
            .map(|&(a, b)| v3::distance(x[a], x[b]))
            .fold(0.0, f64::max);
        let curved = [(0, 1, 3), (1, 2, 4), (2, 0, 5)].iter().any(|&(a, b, m)| {
            v3::distance(x[m], v3::combine(x[a], 0.5, x[b], 0.5)) > 1e-9 * longest
        });
        let mut m = if curved { CURVED } else { 1 };
        if let Some(Out::Points { size, .. }) = out.as_deref()
            && *size > 0.0
            && longest.is_finite()
        {
            m = m.max((longest / size).ceil().clamp(1.0, 64.0) as usize);
        }
        for piece in pieces(m) {
            let corners = piece.map(|[s, t]| {
                let (n, _) = tri6_shape(s, t);
                (0..6).fold([0.0; 3], |p, k| v3::add_scaled(p, x[k], n[k]))
            });
            let mut polygons = match area {
                Some(area) => area.cut(&corners),
                None => vec![WHOLE.to_vec()],
            };
            if let Some(liquid) = liquid {
                let depths = corners.map(|p| liquid.depth(p));
                for polygon in &mut polygons {
                    *polygon = clip(polygon, depths);
                }
            }
            for polygon in polygons {
                for k in 2..polygon.len() {
                    let corner = |p: [f64; 2]| -> [f64; 2] {
                        std::array::from_fn(|c| {
                            piece[0][c]
                                + p[0] * (piece[1][c] - piece[0][c])
                                + p[1] * (piece[2][c] - piece[0][c])
                        })
                    };
                    let part = [polygon[0], polygon[k - 1], polygon[k]].map(corner);
                    for point in part_points(&x, &on, &part) {
                        total += point.area;
                        let t = traction(&point);
                        match out.as_deref_mut() {
                            Some(Out::Nodes(forces)) => {
                                for (node, n) in nodes.iter().zip(point.shape) {
                                    forces[*node] =
                                        v3::add_scaled(forces[*node], t, n * point.area);
                                }
                            }
                            Some(Out::Points { forces, .. }) => {
                                forces.push((point.point, v3::scale(t, point.area)));
                            }
                            Some(Out::Each(each)) => each(face, &point, t),
                            None => {}
                        }
                    }
                }
            }
        }
    }
    total
}

/// The reference triangle cut into `m²` alike ones, oriented as it is.
fn pieces(m: usize) -> Vec<[[f64; 2]; 3]> {
    let step = 1.0 / m as f64;
    let mut out = Vec::with_capacity(m * m);
    for i in 0..m {
        for j in 0..m - i {
            let p = |di: usize, dj: usize| [(i + di) as f64 * step, (j + dj) as f64 * step];
            out.push([p(0, 0), p(1, 0), p(0, 1)]);
            if i + j + 1 < m {
                out.push([p(1, 0), p(1, 1), p(0, 1)]);
            }
        }
    }
    out
}

/// The integration points of the triangle `part` of a boundary triangle's
/// coordinates: places by its nodes `x`, normals and sizes by `on`.
fn part_points(x: &[Vec3; 6], on: &[Vec3; 6], part: &[[f64; 2]; 3]) -> Vec<SurfacePoint> {
    let along: [[f64; 2]; 2] =
        std::array::from_fn(|k| std::array::from_fn(|c| part[k + 1][c] - part[0][c]));
    let share = (along[0][0] * along[1][1] - along[0][1] * along[1][0]).abs();
    if share <= 0.0 {
        return Vec::new();
    }
    TRI_GAUSS6
        .iter()
        .filter_map(|([p, q], weight)| {
            let at: [f64; 2] =
                std::array::from_fn(|c| part[0][c] + p * along[0][c] + q * along[1][c]);
            let (n, d) = element::tri6_shape(at[0], at[1]);
            let mut place = [0.0; 3];
            let mut along_s = [0.0; 3];
            let mut along_t = [0.0; 3];
            for k in 0..6 {
                place = v3::add_scaled(place, x[k], n[k]);
                along_s = v3::add_scaled(along_s, on[k], d[k][0]);
                along_t = v3::add_scaled(along_t, on[k], d[k][1]);
            }
            let normal = v3::cross(along_s, along_t);
            let scale = v3::norm(normal);
            (scale > 0.0).then(|| SurfacePoint {
                point: place,
                normal: v3::scale(normal, 1.0 / scale),
                area: weight * scale * share,
                shape: n,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(low: f64, high: f64) -> Vec<[f64; 2]> {
        vec![[low, low], [high, low], [high, high], [low, high]]
    }

    fn area_of(loops: &[Vec<[f64; 2]>]) -> LoadArea {
        LoadArea::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], loops, 0.1).expect("an area")
    }

    #[test]
    fn a_hole_is_left_out_whichever_way_it_runs() {
        let mut hole = square(1.0, 2.0);
        for _ in 0..2 {
            let area = area_of(&[square(0.0, 4.0), hole.clone()]);
            assert!((area.area() - 15.0).abs() < 1e-12, "{}", area.area());
            let drawn: f64 = area
                .triangles()
                .iter()
                .map(|[a, b, c]| v3::norm(v3::cross(v3::sub(*b, *a), v3::sub(*c, *a))) / 2.0)
                .sum();
            assert!((drawn - 15.0).abs() < 1e-12, "{drawn}");
            hole.reverse();
        }
    }

    #[test]
    fn a_triangle_is_covered_where_the_area_lies_on_it() {
        let area = area_of(&[square(0.0, 1.0)]);
        // A right triangle with legs of 4: the unit square at its corner.
        let corners = [[0.0, 0.0, 0.05], [4.0, 0.0, 0.05], [0.0, 4.0, 0.05]];
        assert!((area.covers(&corners) - 1.0).abs() < 1e-12);
        // Beyond the tolerance, and square to the plane: nothing.
        assert_eq!(area.covers(&corners.map(|p| [p[0], p[1], 0.2])), 0.0);
        assert_eq!(area.covers(&corners.map(|p| [p[0], 0.5, 0.02 * p[1]])), 0.0);
    }

    #[test]
    fn outlines_that_enclose_nothing_are_no_area() {
        let flat = vec![vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]];
        assert!(LoadArea::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &flat, 0.1).is_none());
        assert!(LoadArea::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &[], 0.1).is_none());
    }
}
