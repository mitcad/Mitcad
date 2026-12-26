// SPDX-License-Identifier: MIT
//! The element size at a place: `min(global, min_i (h_i + g · d_i))` over
//! the sizes `h_i` asked for at the curved faces and in the local regions,
//! `d_i` the distance to each and `g` the growth
//! (mitcad#sim-mend-mesh).
//!
//! FieldCraft keeps that field on a grid of at most 128 steps along the
//! body's diagonal and reads it back between the nodes, each of which holds
//! `h_i + g · d_i`. A face smaller than a few steps never read its own size
//! back: a fillet of 1 mm on a body of 360 mm asked for 0.39 mm (four
//! elements per 90°) and got 0.73 mm, 2.1 per 90°, and a finer mesh made
//! that 0.61 mm where 0.27 mm was asked, so that its peak stress seemed
//! settled 4 to 10 % too low. Here the grid is read far from such places
//! only; near them the field is the smallest of the sources' own values,
//! looked up in a tree of their boxes.
//!
//! A curved face with an exact surface asks at its triangles, not at their
//! corners alone: the kernel's triangles along a fillet are as long as the
//! fillet, and their middle asked for the largest size.

use fieldcraft_mesh::size::{LocalSize, Region, SizeField};
use fieldcraft_mesh::surface::BoundarySurface;
use fieldcraft_mesh::tet::QualityOptions;
use fieldcraft_mesh::tet::geometry::{AnalyticSurface, GradedSize, Tessellation, curvature_radii};
use mitcad_vec3::{self as v3, Vec3};

use crate::reference::closest_on_triangle;
use crate::sizes::OWN_SMALLEST;

/// Up to this share of the body's diagonal from a source (two steps of
/// FieldCraft's grid) the size grows by the growth itself.
const NEAR: f64 = 1.0 / 64.0;

/// Past [`NEAR`] the size grows by this times the growth: at least as fast
/// as on the grid, whose growth adds up along its three axes (√3 across
/// them), so that the grid's value takes over there without a step.
const BEYOND: f64 = 1.732_050_807_568_877_2;

/// The most sources in a leaf of the tree.
const LEAF: usize = 8;

/// The open nodes of a look-up: the tree halves its sources, so 2^63 of
/// them would need more.
const OPEN: usize = 64;

/// Where a size is asked for.
#[derive(Clone, Copy, Debug)]
enum Place {
    Point(Vec3),
    Ball(Vec3, f64),
    Box(Vec3, Vec3),
    Triangle([Vec3; 3]),
}

/// The distance from `p` to a box, 0 inside.
fn box_distance(p: Vec3, lo: Vec3, hi: Vec3) -> f64 {
    (0..3)
        .map(|k| (lo[k] - p[k]).max(p[k] - hi[k]).max(0.0).powi(2))
        .sum::<f64>()
        .sqrt()
}

impl Place {
    fn distance(&self, p: Vec3) -> f64 {
        match *self {
            Place::Point(at) => v3::distance(p, at),
            Place::Ball(center, radius) => (v3::distance(p, center) - radius).max(0.0),
            Place::Box(lo, hi) => box_distance(p, lo, hi),
            Place::Triangle([a, b, c]) => v3::distance(p, closest_on_triangle(p, a, b, c)),
        }
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        match *self {
            Place::Point(at) => (at, at),
            Place::Ball(center, radius) => (center.map(|x| x - radius), center.map(|x| x + radius)),
            Place::Box(lo, hi) => (lo, hi),
            Place::Triangle([a, b, c]) => (
                [0, 1, 2].map(|k| a[k].min(b[k]).min(c[k])),
                [0, 1, 2].map(|k| a[k].max(b[k]).max(c[k])),
            ),
        }
    }
}

/// A box of the tree with its sources (`start..end`) or its two halves
/// (`left`, `left + 1`), and the smallest size of them.
#[derive(Clone, Copy, Debug)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    least: f64,
    start: usize,
    end: usize,
    left: Option<usize>,
}

/// The size field of a mesh (see the module).
pub(crate) struct Field {
    grid: GradedSize,
    growth: f64,
    near: f64,
    nodes: Vec<Node>,
    /// The sources in the order of the tree's leaves.
    sources: Vec<(Place, f64)>,
}

impl Field {
    /// The field of `samples` (points with their size), `faces` (triangles
    /// with theirs) and `locals` over the box `lo` to `hi`, `growth` the
    /// change of size per length.
    pub fn new(
        global: f64,
        samples: &[(Vec3, f64)],
        faces: &[([Vec3; 3], f64)],
        locals: &[LocalSize],
        lo: Vec3,
        hi: Vec3,
        growth: f64,
    ) -> Self {
        let mut sources: Vec<(Place, f64)> = Vec::new();
        sources.extend(samples.iter().map(|&(p, h)| (Place::Point(p), h)));
        sources.extend(faces.iter().map(|&(t, h)| (Place::Triangle(t), h)));
        for local in locals {
            match &local.region {
                Region::Box { lo, hi } => sources.push((Place::Box(*lo, *hi), local.size)),
                Region::Sphere { center, radius } => {
                    sources.push((Place::Ball(*center, *radius), local.size));
                }
                Region::Triangles(triangles) => {
                    sources.extend(triangles.iter().map(|t| (Place::Triangle(*t), local.size)))
                }
            }
        }
        sources.retain(|(place, h)| {
            let (a, b) = place.bounds();
            *h > 0.0 && *h < global && a.iter().chain(&b).all(|x| x.is_finite())
        });
        let mut field = Self {
            grid: GradedSize::new(global, samples, locals, lo, hi, growth),
            growth: growth.max(0.0),
            near: NEAR * v3::distance(lo, hi),
            nodes: Vec::new(),
            sources: Vec::new(),
        };
        field.build(&sources);
        field
    }

    /// The tree: each box with more than [`LEAF`] sources halved at the
    /// median of their middles along its longest side.
    fn build(&mut self, sources: &[(Place, f64)]) {
        if sources.is_empty() {
            return;
        }
        let boxes: Vec<(Vec3, Vec3)> = sources.iter().map(|(place, _)| place.bounds()).collect();
        let mut items: Vec<usize> = (0..sources.len()).collect();
        let node = |items: &[usize], start: usize, end: usize| {
            let mut out = Node {
                lo: [f64::INFINITY; 3],
                hi: [f64::NEG_INFINITY; 3],
                least: f64::INFINITY,
                start,
                end,
                left: None,
            };
            for &i in &items[start..end] {
                let (a, b) = boxes[i];
                for k in 0..3 {
                    out.lo[k] = out.lo[k].min(a[k]);
                    out.hi[k] = out.hi[k].max(b[k]);
                }
                out.least = out.least.min(sources[i].1);
            }
            out
        };
        self.nodes.push(node(&items, 0, items.len()));
        let mut next = 0;
        while next < self.nodes.len() {
            let Node {
                lo, hi, start, end, ..
            } = self.nodes[next];
            if end - start > LEAF {
                let side = |k: usize| hi[k] - lo[k];
                let axis = (1..3).fold(0, |best, k| if side(k) > side(best) { k } else { best });
                let middle = |i: usize| boxes[i].0[axis] + boxes[i].1[axis];
                let half = (end - start) / 2;
                items[start..end].select_nth_unstable_by(half, |&s, &t| {
                    middle(s).total_cmp(&middle(t)).then(s.cmp(&t))
                });
                self.nodes[next].left = Some(self.nodes.len());
                self.nodes.push(node(&items, start, start + half));
                self.nodes.push(node(&items, start + half, end));
            }
            next += 1;
        }
        self.sources = items.into_iter().map(|i| sources[i]).collect();
    }

    /// How much larger than a source's an element is, `distance` from it.
    fn grown(&self, distance: f64) -> f64 {
        let past = (distance - self.near).max(0.0);
        self.growth * (distance - past + BEYOND * past)
    }

    /// The smallest of `most` and the sources' sizes at `p`.
    fn least(&self, p: Vec3, most: f64) -> f64 {
        let mut best = most;
        let bound = |n: usize| {
            let node = &self.nodes[n];
            node.least + self.grown(box_distance(p, node.lo, node.hi))
        };
        let mut open = [(0.0, 0usize); OPEN];
        let mut count = 0;
        if !self.nodes.is_empty() {
            open[0] = (bound(0), 0);
            count = 1;
        }
        while count > 0 {
            count -= 1;
            let (least, n) = open[count];
            if least >= best {
                continue;
            }
            let node = &self.nodes[n];
            match node.left {
                Some(left) => {
                    // The half with the smaller bound looked at first.
                    let halves = [(bound(left), left), (bound(left + 1), left + 1)];
                    let first = usize::from(halves[1].0 < halves[0].0);
                    open[count] = halves[1 - first];
                    open[count + 1] = halves[first];
                    count += 2;
                }
                None => {
                    for (place, h) in &self.sources[node.start..node.end] {
                        best = best.min(h + self.grown(place.distance(p)));
                    }
                }
            }
        }
        best
    }
}

impl SizeField for Field {
    fn size(&self, p: Vec3) -> f64 {
        self.least(p, self.grid.size(p))
    }
}

/// The smallest radius of curvature of a face's exact surface at `p`. A
/// ring's inner side bends round its axis as well, by the radius
/// `R / |cos θ| − r` (`cos θ` −1 innermost), which is the smaller one from a
/// ring radius `R` under twice the tube's `r`; FieldCraft takes `r` alone.
pub(crate) fn radius_at(surface: &AnalyticSurface, p: Vec3) -> f64 {
    let own = surface.radius_at(p);
    let AnalyticSurface::Torus {
        center,
        axis,
        major,
        minor,
    } = *surface
    else {
        return own;
    };
    let Some(axis) = v3::unit(axis).filter(|_| major > minor && minor > 0.0) else {
        return own;
    };
    let d = v3::sub(p, center);
    let off = v3::norm(v3::sub(d, v3::scale(axis, v3::dot(d, axis))));
    let cosine = (off - major) / minor;
    if cosine < 0.0 {
        own.min(major / cosine.abs().min(1.0) - minor)
    } else {
        own
    }
}

/// The smallest radius of curvature at each point of a boundary, as
/// FieldCraft's [`curvature_radii`] with [`radius_at`] on the exact
/// surfaces.
pub(crate) fn radii(boundary: &BoundarySurface, geometry: &Tessellation) -> Vec<f64> {
    let mut radii = curvature_radii(boundary, geometry);
    for (triangle, face) in boundary.triangles().iter().zip(boundary.tri_face()) {
        let Some(surface @ AnalyticSurface::Torus { .. }) = geometry.analytic(*face) else {
            continue;
        };
        for &v in triangle {
            if let (Some(p), Some(r)) =
                (boundary.points().get(v as usize), radii.get_mut(v as usize))
            {
                *r = r.min(radius_at(surface, *p));
            }
        }
    }
    radii
}

/// The settings a mesh's size field is made with.
#[derive(Clone, Copy)]
pub(crate) struct FieldSettings<'a> {
    /// The largest size (mm).
    pub global: f64,
    pub options: &'a QualityOptions,
    /// The largest angle the smallest element may make an element span on a
    /// hollow curved face ([`crate::sizes::MeshSizes::hollow_arc`]).
    pub hollow: Option<f64>,
}

/// Whether a face's exact surface is hollow at a triangle of it (its corners
/// counterclockwise seen from outside the body): the body lies round the
/// surface's axis or centre and not on it, as at a hole or an inside
/// rounding. A torus by its tube.
fn is_hollow(surface: &AnalyticSurface, [a, b, c]: &[Vec3; 3]) -> bool {
    let middle = v3::scale(v3::add(v3::add(*a, *b), *c), 1.0 / 3.0);
    // The point of the axis level with the triangle's middle.
    let foot = |origin: Vec3, axis: Vec3| {
        let axis = v3::unit(axis)?;
        let along = v3::dot(v3::sub(middle, origin), axis);
        Some(v3::add_scaled(origin, axis, along))
    };
    let center = match *surface {
        AnalyticSurface::Plane { .. } => None,
        AnalyticSurface::Cylinder { origin, axis, .. } => foot(origin, axis),
        AnalyticSurface::Cone { apex, axis, .. } => foot(apex, axis),
        AnalyticSurface::Sphere { center, .. } => Some(center),
        AnalyticSurface::Torus {
            center,
            axis,
            major,
            ..
        } => foot(center, axis)
            .and_then(|foot| v3::unit(v3::sub(middle, foot)))
            .map(|out| v3::add_scaled(center, out, major)),
    };
    let outward = v3::cross(v3::sub(*b, *a), v3::sub(*c, *a));
    center.is_some_and(|center| v3::dot(outward, v3::sub(center, middle)) > 0.0)
}

/// What the hollow curved faces ask for below the study's smallest element.
pub(crate) struct HollowSizes {
    /// The size at each point of the boundary, infinite where none is asked.
    pub points: Vec<f64>,
    /// The triangles with theirs.
    pub faces: Vec<([Vec3; 3], f64)>,
}

/// The sizes of the hollow curved faces a study's smallest element is too
/// large for (mitcad#6764, [`crate::sizes::HOLLOW_LEAST`]): the study's arc,
/// or the smallest element where that is larger, but no more than
/// `settings.hollow` spans and no less than the mesher's own smallest
/// element. None with that one as the smallest, which has no such setting to
/// give way, and none on free-form faces.
pub(crate) fn hollow_sizes(
    boundary: &BoundarySurface,
    geometry: &Tessellation,
    settings: &FieldSettings<'_>,
) -> HollowSizes {
    let FieldSettings {
        global,
        options,
        hollow,
    } = *settings;
    let points = boundary.points();
    let mut out = HollowSizes {
        points: vec![f64::INFINITY; points.len()],
        faces: Vec::new(),
    };
    let Some(most) = hollow.filter(|_| options.min_size > OWN_SMALLEST) else {
        return out;
    };
    let floor = options.min_size * global;
    let size = |r: f64| {
        let least = floor.min((most * r).max(OWN_SMALLEST * global));
        (options.curvature_angle * r).max(least)
    };
    for (triangle, face) in boundary.triangles().iter().zip(boundary.tri_face()) {
        let Some(surface) = geometry.analytic(*face) else {
            continue;
        };
        let corners = triangle.map(|v| points.get(v as usize).copied().unwrap_or_default());
        if !is_hollow(surface, &corners) {
            continue;
        }
        let sizes = corners.map(|p| size(surface.radius_at(p)));
        for (&v, h) in triangle.iter().zip(sizes) {
            if let Some(least) = out.points.get_mut(v as usize) {
                *least = least.min(h);
            }
        }
        // The largest of its corners', as the curvature's own below.
        out.faces
            .push((corners, sizes.into_iter().fold(0.0, f64::max)));
    }
    out
}

/// The size field of a boundary with the mesh's settings, as FieldCraft's
/// `size_field` makes it (edge seeds, which MitCad gives none, left out):
/// the largest size limited by the curvature and in thin walls, and by the
/// local sizes, never below the smallest element but on hollow curved faces
/// ([`hollow_sizes`]).
pub(crate) fn size_field(
    boundary: &BoundarySurface,
    geometry: &Tessellation,
    settings: &FieldSettings<'_>,
) -> Field {
    let FieldSettings {
        global, options, ..
    } = *settings;
    let points = boundary.points();
    let (lo, hi) = bounds(points);
    let floor = options.min_size * global;
    let mut samples = Vec::new();
    let mut faces = Vec::new();
    if options.curvature_angle > 0.0 {
        let size = |r: f64| (options.curvature_angle * r).max(floor);
        for (p, r) in points.iter().zip(radii(boundary, geometry)) {
            if size(r) < global {
                samples.push((*p, size(r)));
            }
        }
        for (triangle, face) in boundary.triangles().iter().zip(boundary.tri_face()) {
            let Some(surface) = geometry.analytic(*face) else {
                continue;
            };
            let corners = triangle.map(|v| points.get(v as usize).copied().unwrap_or_default());
            // The largest of its corners': every place on it asks for no
            // more.
            let largest = corners
                .iter()
                .map(|p| size(radius_at(surface, *p)))
                .fold(0.0, f64::max);
            if largest < global {
                faces.push((corners, largest));
            }
        }
    }
    if options.proximity > 0.0 {
        for (p, thickness) in points.iter().zip(geometry.thickness()) {
            let h = (thickness / options.proximity).max(floor);
            if h < global {
                samples.push((*p, h));
            }
        }
    }
    let hollow = hollow_sizes(boundary, geometry, settings);
    let asked = points.iter().copied().zip(hollow.points);
    samples.extend(asked.filter(|(_, h)| *h < global));
    faces.extend(hollow.faces.into_iter().filter(|(_, h)| *h < global));
    Field::new(
        global,
        &samples,
        &faces,
        &options.locals,
        lo,
        hi,
        options.grading,
    )
}

/// The field of the local sizes alone, which an element on the boundary is
/// held to at its corners; none without any.
pub(crate) fn local_field(
    boundary: &BoundarySurface,
    global: f64,
    options: &QualityOptions,
) -> Option<Field> {
    let (lo, hi) = bounds(boundary.points());
    (!options.locals.is_empty())
        .then(|| Field::new(global, &[], &[], &options.locals, lo, hi, options.grading))
}

fn bounds(points: &[Vec3]) -> (Vec3, Vec3) {
    points.iter().fold(
        ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
        |(lo, hi), p| {
            (
                [0, 1, 2].map(|k| lo[k].min(p[k])),
                [0, 1, 2].map(|k| hi[k].max(p[k])),
            )
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quarter of a cylinder's side of radius `r` along X, `facets`
    /// facets round and one along `length`, as the kernel gives a fillet.
    fn fillet(r: f64, length: f64, facets: usize) -> Vec<[Vec3; 3]> {
        let at = |i: usize, x: f64| {
            let angle = std::f64::consts::FRAC_PI_2 * i as f64 / facets as f64;
            [x, r * angle.cos(), r * angle.sin()]
        };
        (0..facets)
            .flat_map(|i| {
                let (a, b) = (at(i, 0.0), at(i + 1, 0.0));
                let (c, d) = (at(i + 1, length), at(i, length));
                [[a, b, c], [a, c, d]]
            })
            .collect()
    }

    /// Four elements per 90° of a 1 mm fillet on bodies of 100, 200 and
    /// 360 mm: π/2 · r / 4 = 0.393 mm everywhere on it, along its length
    /// too, and h + 0.3 d beside it. FieldCraft's grid gave 0.73 mm on
    /// 360 mm.
    #[test]
    fn a_small_fillet_reads_its_own_size() {
        let asked = std::f64::consts::FRAC_PI_2 / 4.0;
        for diagonal in [100.0, 200.0, 360.0] {
            let side = diagonal / 3f64.sqrt();
            let faces: Vec<_> = fillet(1.0, side / 2.0, 6)
                .into_iter()
                .map(|t| (t, asked))
                .collect();
            let global = diagonal / 20.0;
            let field = Field::new(global, &[], &faces, &[], [0.0; 3], [side; 3], 0.3);
            for k in 0..=20 {
                let x = side / 2.0 * f64::from(k) / 20.0;
                for angle in [0.0f64, 0.4, 0.8, 1.2, 1.57] {
                    let p = [x, angle.cos(), angle.sin()];
                    let h = field.size(p);
                    // The facets lie up to 0.009 mm off the arc.
                    assert!(
                        h >= asked && h < asked + 0.3 * 0.01,
                        "{h} for {asked} on {diagonal} mm"
                    );
                }
            }
            // A millimetre off the fillet's edge, along Y.
            let h = field.size([side / 4.0, 2.0, 0.0]);
            assert!((h - (asked + 0.3)).abs() < 1e-9, "{h}");
            // Far away the largest size.
            assert!((field.size([side; 3]) - global).abs() < 1e-9 * global);
        }
    }

    /// Every size times 0.7 gives a field 0.7 times as large at the fillet
    /// (the grid's went to 0.84, 0.87, 0.89 and 0.91 of the one before).
    #[test]
    fn a_finer_setting_is_finer_at_a_small_fillet() {
        let side = 360.0 / 3f64.sqrt();
        let at = |factor: f64| {
            let size = std::f64::consts::FRAC_PI_2 / 4.0 * factor;
            let faces: Vec<_> = fillet(1.0, 100.0, 6)
                .into_iter()
                .map(|t| (t, size))
                .collect();
            Field::new(18.0 * factor, &[], &faces, &[], [0.0; 3], [side; 3], 0.3)
                .size([50.0, 1.0, 0.0])
        };
        for step in 0..4 {
            let ratio = at(0.7f64.powi(step + 1)) / at(0.7f64.powi(step));
            assert!((ratio - 0.7).abs() < 1e-6, "{ratio}");
        }
    }

    /// A typed local size is read back at its region and grows from it: a
    /// box, a ball and a face, each 0.1 mm on a body of 360 mm.
    #[test]
    fn local_sizes_are_read_back_as_typed() {
        let side = 360.0 / 3f64.sqrt();
        let regions = [
            Region::Box {
                lo: [50.0, 50.0, 50.0],
                hi: [51.0, 52.0, 50.5],
            },
            Region::Sphere {
                center: [50.0, 51.0, 50.0],
                radius: 0.5,
            },
            Region::Triangles(vec![[
                [49.0, 50.0, 50.0],
                [51.0, 50.0, 50.0],
                [50.0, 53.0, 50.0],
            ]]),
        ];
        for region in regions {
            let local = LocalSize { region, size: 0.1 };
            let field = Field::new(
                18.0,
                &[],
                &[],
                std::slice::from_ref(&local),
                [0.0; 3],
                [side; 3],
                0.3,
            );
            let inside = [50.0, 51.0, 50.0];
            assert!((field.size(inside) - 0.1).abs() < 1e-12, "{local:?}");
            let off = [50.0, 51.0, 47.0];
            let expected = 0.1 + 0.3 * local.region.distance(off);
            assert!((field.size(off) - expected).abs() < 1e-9, "{local:?}");
        }
    }

    /// The tree gives what a look at every source gives.
    #[test]
    fn the_tree_finds_the_smallest_source() {
        let mut seed = 7u64;
        let mut next = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        let samples: Vec<(Vec3, f64)> = (0..500)
            .map(|_| {
                let p = [100.0 * next(), 60.0 * next(), 5.0 * next()];
                (p, 0.2 + 3.0 * next())
            })
            .collect();
        let field = Field::new(6.0, &samples, &[], &[], [0.0; 3], [100.0, 60.0, 5.0], 0.3);
        for _ in 0..200 {
            let p = [100.0 * next(), 60.0 * next(), 5.0 * next()];
            let every = samples
                .iter()
                .map(|(x, h)| h + field.grown(v3::distance(p, *x)))
                .fold(6.0, f64::min);
            assert!((field.least(p, 6.0) - every).abs() < 1e-12);
        }
        assert!(field.size([f64::NAN, 0.0, 0.0]) > 0.0);
    }

    /// A face is hollow where the body lies round its axis, centre or tube:
    /// the same triangle turned over is the outside of a pin, a ball or a
    /// ring.
    #[test]
    fn a_hollow_face_is_told_from_a_round_one() {
        let (origin, axis) = ([0.0; 3], [0.0, 0.0, 1.0]);
        let surfaces = [
            AnalyticSurface::Cylinder {
                origin: [0.0, 0.0, -7.0],
                axis,
                radius: 5.0,
            },
            AnalyticSurface::Cone {
                apex: [0.0, 0.0, -5.0],
                axis,
                half_angle: std::f64::consts::FRAC_PI_4,
            },
            AnalyticSurface::Sphere {
                center: origin,
                radius: 5.0,
            },
            AnalyticSurface::Torus {
                center: origin,
                axis,
                major: 4.0,
                minor: 1.0,
            },
        ];
        // Counterclockwise seen from the axis, by (5, 0, 0).
        let inside = [[5.0, 0.1, 0.0], [5.0, -0.1, 0.0], [5.0, 0.0, 0.1]];
        let outside = [inside[1], inside[0], inside[2]];
        for surface in &surfaces {
            assert!(is_hollow(surface, &inside), "{surface:?}");
            assert!(!is_hollow(surface, &outside), "{surface:?}");
        }
        let plane = AnalyticSurface::Plane {
            normal: [1.0, 0.0, 0.0],
            point: [5.0, 0.0, 0.0],
        };
        assert!(!is_hollow(&plane, &inside) && !is_hollow(&plane, &outside));
        // The side of a ring's tube next to the axis, seen from the axis, is
        // the tube's outside.
        let waist = inside.map(|p| [p[0] - 2.0, p[1], p[2]]);
        assert!(!is_hollow(&surfaces[3], &waist));
    }

    /// The inner side of a ring of radii 5 and 4 mm bends round its axis by
    /// 5 − 4 = 1 mm; the outer side and a slim ring by the tube's radius.
    #[test]
    fn a_tight_rings_waist_has_its_own_radius() {
        let ring = |major, minor| AnalyticSurface::Torus {
            center: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            major,
            minor,
        };
        assert!((radius_at(&ring(5.0, 4.0), [1.0, 0.0, 0.0]) - 1.0).abs() < 1e-12);
        assert!((radius_at(&ring(5.0, 4.0), [9.0, 0.0, 0.0]) - 4.0).abs() < 1e-12);
        assert!((radius_at(&ring(5.0, 4.0), [5.0, 0.0, 4.0]) - 4.0).abs() < 1e-12);
        assert!((radius_at(&ring(5.0, 1.0), [4.0, 0.0, 0.0]) - 1.0).abs() < 1e-12);
    }
}
