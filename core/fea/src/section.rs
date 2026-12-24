// SPDX-License-Identifier: MIT
//! Cross-section properties of a beam (mitcad#1335 section 12, phase 6):
//! our own 2D section solver for a profile given as a polygon with holes.
//!
//! The section is triangulated (a conforming Delaunay triangulation: the
//! outline divided to the element size, points on a grid inside, boundary
//! segments split until every one is an edge of the triangulation) and
//! meshed with quadratic triangles. Area, centroid and second moments are
//! integrated exactly over it; the torsion constant, the shear centre and
//! the shear areas come from Saint-Venant's torsion and flexure problems
//! solved on the mesh (Timoshenko and Goodier, "Theory of Elasticity",
//! chapters 10 and 12; Pilkey, "Analysis and Design of Elastic Beams"):
//!
//! - **torsion:** the warping function ω about the centroid, `∇²ω = 0`
//!   with `∂ω/∂n = z n_y − y n_z` on the outline, in the weak form
//!   `∫ ∇ω·∇w dA = ∫ (z ∂w/∂y − y ∂w/∂z) dA`; then
//!   `J = I_p − ∫ |∇ω|² dA`.
//! - **shear centre:** the pole about which the warping is orthogonal to
//!   y and z (Trefftz's definition).
//! - **shear areas:** for a shear force along a principal axis, the shear
//!   stress `τ = ∇θ` with `∇²θ = −u/I` and no flux through the outline
//!   (the flexure problem with Poisson's small terms left out, exact for
//!   ν = 0: a rectangle gives 5/6 of its area); the shear area is
//!   `1/∫ |∇θ|² dA` per unit force, from the shear strain energy.

use std::collections::HashMap;

use crate::control::Control;
use crate::error::FeaError;
use crate::solver::{self, SolverChoice, SolverSettings};
use crate::sparse::CsrMatrix;

/// A profile in its section plane: the outline counter-clockwise or
/// clockwise (either) and the holes inside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionShape {
    /// The outline's corners (y, z).
    pub outer: Vec<[f64; 2]>,
    /// Each hole's corners.
    pub holes: Vec<Vec<[f64; 2]>>,
}

impl SectionShape {
    /// A `width` (along y) by `height` (along z) rectangle centred on the
    /// origin.
    pub fn rectangle(width: f64, height: f64) -> Self {
        let (a, b) = (width / 2.0, height / 2.0);
        Self {
            outer: vec![[-a, -b], [a, -b], [a, b], [-a, b]],
            holes: Vec::new(),
        }
    }

    /// A round tube (`inner` 0: a solid round bar) as polygons of `sides`
    /// corners, centred on the origin.
    pub fn tube(outer: f64, inner: f64, sides: usize) -> Self {
        let ring = |r: f64| {
            (0..sides)
                .map(|i| {
                    let angle = std::f64::consts::TAU * i as f64 / sides as f64;
                    [r * angle.cos(), r * angle.sin()]
                })
                .collect::<Vec<_>>()
        };
        Self {
            outer: ring(outer),
            holes: if inner > 0.0 {
                vec![ring(inner)]
            } else {
                Vec::new()
            },
        }
    }
}

/// What a beam element needs of its section, in the coordinates the shape
/// was given in.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionProperties {
    /// Area.
    pub area: f64,
    /// The centroid (y, z).
    pub centroid: [f64; 2],
    /// `∫ z'² dA` about the centroid (bending about y).
    pub i_y: f64,
    /// `∫ y'² dA` about the centroid (bending about z).
    pub i_z: f64,
    /// `∫ y' z' dA`.
    pub i_yz: f64,
    /// The angle from y to the first principal axis (radians, within
    /// ±45°: axis 1 is the principal axis nearest to y); the second is a
    /// right angle further on.
    pub principal_angle: f64,
    /// The second moments about the principal axes 1 and 2: `∫ v² dA` and
    /// `∫ u² dA`, u along axis 1 and v along axis 2.
    pub principal: [f64; 2],
    /// Saint-Venant's torsion constant.
    pub torsion_constant: f64,
    /// The shear centre (y, z).
    pub shear_centre: [f64; 2],
    /// The shear areas for a shear force along principal axes 1 and 2.
    pub shear_areas: [f64; 2],
    /// The largest shear stress per unit torque.
    pub torsion_stress: f64,
    /// The largest shear stress per unit shear force along principal axes
    /// 1 and 2.
    pub shear_stress: [f64; 2],
    /// The outline's and the holes' corners, where the normal stress is
    /// largest.
    pub outline: Vec<[f64; 2]>,
    /// The quadratic triangles of the section's mesh.
    pub elements: usize,
}

impl SectionProperties {
    /// The section's principal axes 1 and 2 as unit vectors in (y, z).
    pub fn principal_axes(&self) -> [[f64; 2]; 2] {
        let (s, c) = self.principal_angle.sin_cos();
        [[c, s], [-s, c]]
    }

    /// A point's coordinates (u, v) along the principal axes, from the
    /// centroid.
    pub fn principal_coordinates(&self, point: [f64; 2]) -> [f64; 2] {
        let [a1, a2] = self.principal_axes();
        let d = [point[0] - self.centroid[0], point[1] - self.centroid[1]];
        [d[0] * a1[0] + d[1] * a1[1], d[0] * a2[0] + d[1] * a2[1]]
    }
}

/// A triangulated section: the corners and quadratic triangles (three
/// corners counter-clockwise, then the mid nodes of edges 0–1, 1–2, 2–0).
#[derive(Clone, Debug, Default)]
pub struct SectionMesh {
    /// Node positions.
    pub nodes: Vec<[f64; 2]>,
    /// Six nodes per triangle.
    pub triangles: Vec<[usize; 6]>,
}

fn signed_area(polygon: &[[f64; 2]]) -> f64 {
    let n = polygon.len();
    (0..n)
        .map(|i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

fn inside(polygon: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = polygon.len();
    let mut result = false;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                result = !result;
            }
        }
    }
    result
}

fn segment_distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let length2 = d[0] * d[0] + d[1] * d[1];
    let t = if length2 > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = [a[0] + t * d[0] - p[0], a[1] + t * d[1] - p[1]];
    (q[0] * q[0] + q[1] * q[1]).sqrt()
}

fn orient(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Bowyer–Watson's Delaunay triangulation of `points` (counter-clockwise
/// triangles), the super-triangle's corners removed.
fn delaunay(points: &[[f64; 2]], control: &Control) -> Result<Vec<[usize; 3]>, FeaError> {
    let n = points.len();
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in points {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let size = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-30);
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let mut all = points.to_vec();
    all.push([mid[0] - 20.0 * size, mid[1] - 20.0 * size]);
    all.push([mid[0] + 20.0 * size, mid[1] - 20.0 * size]);
    all.push([mid[0], mid[1] + 20.0 * size]);
    struct Tri {
        v: [usize; 3],
        centre: [f64; 2],
        radius2: f64,
        alive: bool,
    }
    let circle = |all: &[[f64; 2]], v: [usize; 3]| {
        let (a, b, c) = (all[v[0]], all[v[1]], all[v[2]]);
        let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
        let a2 = a[0] * a[0] + a[1] * a[1];
        let b2 = b[0] * b[0] + b[1] * b[1];
        let c2 = c[0] * c[0] + c[1] * c[1];
        let x = (a2 * (b[1] - c[1]) + b2 * (c[1] - a[1]) + c2 * (a[1] - b[1])) / d;
        let y = (a2 * (c[0] - b[0]) + b2 * (a[0] - c[0]) + c2 * (b[0] - a[0])) / d;
        let r2 = (a[0] - x).powi(2) + (a[1] - y).powi(2);
        ([x, y], r2)
    };
    let mut tris = Vec::new();
    let first = [n, n + 1, n + 2];
    let (centre, radius2) = circle(&all, first);
    tris.push(Tri {
        v: first,
        centre,
        radius2,
        alive: true,
    });
    for (index, p) in points.iter().enumerate() {
        if index % 256 == 0 {
            control.check()?;
        }
        let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
        let mut directed: Vec<(usize, usize)> = Vec::new();
        for tri in tris.iter_mut().filter(|t| t.alive) {
            let d2 = (p[0] - tri.centre[0]).powi(2) + (p[1] - tri.centre[1]).powi(2);
            if d2 < tri.radius2 * (1.0 - 1e-12) {
                tri.alive = false;
                for k in 0..3 {
                    let (a, b) = (tri.v[k], tri.v[(k + 1) % 3]);
                    *counts.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                    directed.push((a, b));
                }
            }
        }
        // The cavity's boundary: the edges only one removed triangle has.
        directed.retain(|&(a, b)| counts[&(a.min(b), a.max(b))] == 1);
        for (a, b) in directed {
            let v = [a, b, index];
            if orient(all[a], all[b], all[index]) <= 0.0 {
                return Err(FeaError::Setup(
                    "the section could not be triangulated".to_owned(),
                ));
            }
            let (centre, radius2) = circle(&all, v);
            tris.push(Tri {
                v,
                centre,
                radius2,
                alive: true,
            });
        }
        if tris.len() > 4 * (tris.iter().filter(|t| t.alive).count() + 16) {
            tris.retain(|t| t.alive);
        }
    }
    Ok(tris
        .into_iter()
        .filter(|t| t.alive && t.v.iter().all(|&v| v < n))
        .map(|t| t.v)
        .collect())
}

/// Meshes the section with quadratic triangles of about `size`.
pub fn mesh_section(
    shape: &SectionShape,
    size: f64,
    control: &Control,
) -> Result<SectionMesh, FeaError> {
    let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
    for (index, polygon) in std::iter::once(&shape.outer)
        .chain(&shape.holes)
        .enumerate()
    {
        let mut polygon: Vec<[f64; 2]> = polygon.clone();
        polygon.dedup_by(|a, b| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-12);
        while polygon.len() > 1 && polygon.first() == polygon.last() {
            polygon.pop();
        }
        let finite = polygon.iter().flatten().all(|v| v.is_finite());
        if polygon.len() < 3 || !finite || signed_area(&polygon).abs() < 1e-300 {
            return Err(FeaError::Setup(if index == 0 {
                "the section's outline encloses no area".to_owned()
            } else {
                "a hole of the section encloses no area".to_owned()
            }));
        }
        if index > 0 && !polygon.iter().all(|&p| inside(&shape.outer, p)) {
            return Err(FeaError::Setup(
                "a hole of the section is not inside its outline".to_owned(),
            ));
        }
        loops.push(polygon);
    }
    if !(size.is_finite() && size > 0.0) {
        return Err(FeaError::Setup(
            "the section's element size must be positive".to_owned(),
        ));
    }
    // The outline divided to the size: each loop a cycle of point indices.
    let mut points: Vec<[f64; 2]> = Vec::new();
    let mut cycles: Vec<Vec<usize>> = Vec::new();
    for polygon in &loops {
        let mut cycle = Vec::new();
        for i in 0..polygon.len() {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            let pieces = (length / size).ceil().max(1.0) as usize;
            for k in 0..pieces {
                let t = k as f64 / pieces as f64;
                cycle.push(points.len());
                points.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
            }
        }
        cycles.push(cycle);
    }
    let in_region =
        |p: [f64; 2]| inside(&loops[0], p) && !loops[1..].iter().any(|hole| inside(hole, p));
    let boundary_distance = |p: [f64; 2]| {
        loops
            .iter()
            .flat_map(|polygon| {
                (0..polygon.len())
                    .map(move |i| segment_distance(p, polygon[i], polygon[(i + 1) % polygon.len()]))
            })
            .fold(f64::MAX, f64::min)
    };
    // Points inside on a staggered grid, kept away from the outline.
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in &loops[0] {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let row = size * 3f64.sqrt() / 2.0;
    let rows = ((hi[1] - lo[1]) / row).ceil() as usize + 1;
    let columns = ((hi[0] - lo[0]) / size).ceil() as usize + 1;
    if rows.saturating_mul(columns) > 4_000_000 {
        return Err(FeaError::Setup(
            "the section's elements would be too many".to_owned(),
        ));
    }
    for j in 0..rows {
        for i in 0..columns {
            let shift = if j % 2 == 1 { 0.5 } else { 0.0 };
            let p = [
                lo[0] + (i as f64 + shift + 0.0137) * size,
                lo[1] + (j as f64 + 0.0291) * row,
            ];
            if in_region(p) && boundary_distance(p) > 0.6 * size {
                points.push(p);
            }
        }
        control.check()?;
    }
    // Delaunay triangulations until every boundary segment is an edge;
    // a missing one is split at its middle.
    let mut triangles = Vec::new();
    for round in 0..40 {
        triangles = delaunay(&points, control)?;
        let mut edges = std::collections::HashSet::new();
        for t in &triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                edges.insert((a.min(b), a.max(b)));
            }
        }
        let mut split = false;
        for cycle in &mut cycles {
            let mut next = Vec::with_capacity(cycle.len());
            for i in 0..cycle.len() {
                let (a, b) = (cycle[i], cycle[(i + 1) % cycle.len()]);
                next.push(a);
                if !edges.contains(&(a.min(b), a.max(b))) {
                    split = true;
                    next.push(points.len());
                    let (p, q) = (points[a], points[b]);
                    points.push([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]);
                }
            }
            *cycle = next;
        }
        if !split {
            break;
        }
        if round == 39 {
            return Err(FeaError::Setup(
                "the section's outline could not be kept in its triangulation".to_owned(),
            ));
        }
    }
    triangles.retain(|t| {
        let c = [
            (points[t[0]][0] + points[t[1]][0] + points[t[2]][0]) / 3.0,
            (points[t[0]][1] + points[t[1]][1] + points[t[2]][1]) / 3.0,
        ];
        in_region(c)
    });
    if triangles.is_empty() {
        return Err(FeaError::Setup(
            "the section could not be triangulated".to_owned(),
        ));
    }
    // Mid nodes.
    let mut nodes = points;
    let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
    let mut quadratic = Vec::with_capacity(triangles.len());
    for t in triangles {
        let mut mid = |a: usize, b: usize, nodes: &mut Vec<[f64; 2]>| {
            *mids.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let (p, q) = (nodes[a], nodes[b]);
                nodes.push([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]);
                nodes.len() - 1
            })
        };
        let m01 = mid(t[0], t[1], &mut nodes);
        let m12 = mid(t[1], t[2], &mut nodes);
        let m20 = mid(t[2], t[0], &mut nodes);
        quadratic.push([t[0], t[1], t[2], m01, m12, m20]);
    }
    // Drop the grid points the triangles do not use (none normally).
    let mut used = vec![false; nodes.len()];
    for t in &quadratic {
        for &n in t {
            used[n] = true;
        }
    }
    let mut renumber = vec![usize::MAX; nodes.len()];
    let mut kept = Vec::new();
    for (i, p) in nodes.iter().enumerate() {
        if used[i] {
            renumber[i] = kept.len();
            kept.push(*p);
        }
    }
    for t in &mut quadratic {
        for n in t.iter_mut() {
            *n = renumber[*n];
        }
    }
    Ok(SectionMesh {
        nodes: kept,
        triangles: quadratic,
    })
}

/// Dunavant's six-point rule of degree 4 on a triangle: area coordinates
/// and weights (summing to 1).
const DUNAVANT4: [([f64; 3], f64); 6] = [
    (
        [
            0.108_103_018_168_070,
            0.445_948_490_915_965,
            0.445_948_490_915_965,
        ],
        0.223_381_589_678_011,
    ),
    (
        [
            0.445_948_490_915_965,
            0.108_103_018_168_070,
            0.445_948_490_915_965,
        ],
        0.223_381_589_678_011,
    ),
    (
        [
            0.445_948_490_915_965,
            0.445_948_490_915_965,
            0.108_103_018_168_070,
        ],
        0.223_381_589_678_011,
    ),
    (
        [
            0.816_847_572_980_459,
            0.091_576_213_509_771,
            0.091_576_213_509_771,
        ],
        0.109_951_743_655_322,
    ),
    (
        [
            0.091_576_213_509_771,
            0.816_847_572_980_459,
            0.091_576_213_509_771,
        ],
        0.109_951_743_655_322,
    ),
    (
        [
            0.091_576_213_509_771,
            0.091_576_213_509_771,
            0.816_847_572_980_459,
        ],
        0.109_951_743_655_322,
    ),
];

/// A straight-sided quadratic triangle at area coordinates `l`: its six
/// shape functions and their gradients, and its area.
fn tri6(x: &[[f64; 2]; 3], l: [f64; 3]) -> ([f64; 6], [[f64; 2]; 6], f64) {
    let area2 = orient(x[0], x[1], x[2]);
    let g = [
        [(x[1][1] - x[2][1]) / area2, (x[2][0] - x[1][0]) / area2],
        [(x[2][1] - x[0][1]) / area2, (x[0][0] - x[2][0]) / area2],
        [(x[0][1] - x[1][1]) / area2, (x[1][0] - x[0][0]) / area2],
    ];
    let n = [
        l[0] * (2.0 * l[0] - 1.0),
        l[1] * (2.0 * l[1] - 1.0),
        l[2] * (2.0 * l[2] - 1.0),
        4.0 * l[0] * l[1],
        4.0 * l[1] * l[2],
        4.0 * l[2] * l[0],
    ];
    let mut d = [[0.0; 2]; 6];
    for k in 0..2 {
        d[0][k] = (4.0 * l[0] - 1.0) * g[0][k];
        d[1][k] = (4.0 * l[1] - 1.0) * g[1][k];
        d[2][k] = (4.0 * l[2] - 1.0) * g[2][k];
        d[3][k] = 4.0 * (l[1] * g[0][k] + l[0] * g[1][k]);
        d[4][k] = 4.0 * (l[2] * g[1][k] + l[1] * g[2][k]);
        d[5][k] = 4.0 * (l[0] * g[2][k] + l[2] * g[0][k]);
    }
    (n, d, area2 / 2.0)
}

/// The Laplacian's stiffness of the mesh with node 0 held (its row and
/// column left out), and a solve of it.
struct Laplace {
    prepared: solver::Prepared,
    n: usize,
}

impl Laplace {
    fn new(mesh: &SectionMesh, control: &Control) -> Result<Self, FeaError> {
        let n = mesh.nodes.len();
        let mut rows: Vec<Vec<usize>> = vec![Vec::new(); n - 1];
        for t in &mesh.triangles {
            for &a in t {
                for &b in t {
                    if a > 0 && b > 0 {
                        rows[a - 1].push(b - 1);
                    }
                }
            }
        }
        for row in &mut rows {
            row.sort_unstable();
            row.dedup();
        }
        let mut k = CsrMatrix::from_pattern(rows);
        for t in &mesh.triangles {
            let x = [mesh.nodes[t[0]], mesh.nodes[t[1]], mesh.nodes[t[2]]];
            for (l, w) in DUNAVANT4 {
                let (_, d, area) = tri6(&x, l);
                for a in 0..6 {
                    for b in 0..6 {
                        if t[a] > 0 && t[b] > 0 {
                            let value = (d[a][0] * d[b][0] + d[a][1] * d[b][1]) * w * area;
                            k.add(t[a] - 1, t[b] - 1, value);
                        }
                    }
                }
            }
        }
        let settings = SolverSettings {
            choice: SolverChoice::Direct,
            memory_limit: u64::MAX,
            ..SolverSettings::default()
        };
        let prepared = solver::prepare(k, &settings, control, &|eq| (eq + 1, 0))?;
        Ok(Self { prepared, n })
    }

    /// The solution (node 0 at zero) for nodal right-hand side `b`.
    fn solve(&self, b: &[f64], control: &Control) -> Result<Vec<f64>, FeaError> {
        let (x, _) = self.prepared.solve(&b[1..self.n], control)?;
        let mut full = Vec::with_capacity(self.n);
        full.push(0.0);
        full.extend(x);
        Ok(full)
    }
}

/// The section's properties, its mesh's elements about `size` (none: from
/// the section's own size and the thickness of its walls, two elements
/// across a wall and at least twelve across the whole).
pub fn section_properties(
    shape: &SectionShape,
    size: Option<f64>,
    control: &Control,
) -> Result<SectionProperties, FeaError> {
    let outer_area = signed_area(&shape.outer).abs();
    let perimeter: f64 = std::iter::once(&shape.outer)
        .chain(&shape.holes)
        .map(|polygon| {
            (0..polygon.len())
                .map(|i| {
                    let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
                    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
                })
                .sum::<f64>()
        })
        .sum();
    let net_area = outer_area
        - shape
            .holes
            .iter()
            .map(|h| signed_area(h).abs())
            .sum::<f64>();
    let size = size.unwrap_or_else(|| {
        // Two elements across a wall (2A/P is a thin wall's thickness), at
        // least twelve across the whole.
        (net_area.max(0.0).sqrt() / 12.0).min(net_area / perimeter)
    });
    let mesh = mesh_section(shape, size, control)?;
    let tri_points = |t: &[usize; 6]| [mesh.nodes[t[0]], mesh.nodes[t[1]], mesh.nodes[t[2]]];
    // Area and moments.
    let (mut area, mut sy, mut sz) = (0.0, 0.0, 0.0);
    for t in &mesh.triangles {
        let x = tri_points(t);
        for (l, w) in DUNAVANT4 {
            let (_, _, a) = tri6(&x, l);
            let p = point_at(&x, l);
            area += w * a;
            sy += w * a * p[0];
            sz += w * a * p[1];
        }
    }
    if area.is_nan() || area <= 0.0 {
        return Err(FeaError::Setup("the section encloses no area".to_owned()));
    }
    let centroid = [sy / area, sz / area];
    let (mut ayy, mut azz, mut ayz) = (0.0, 0.0, 0.0);
    for t in &mesh.triangles {
        let x = tri_points(t);
        for (l, w) in DUNAVANT4 {
            let (_, _, a) = tri6(&x, l);
            let p = point_at(&x, l);
            let (y, z) = (p[0] - centroid[0], p[1] - centroid[1]);
            ayy += w * a * y * y;
            azz += w * a * z * z;
            ayz += w * a * y * z;
        }
    }
    let laplace = Laplace::new(&mesh, control)?;
    // Torsion: the warping function about the centroid.
    let n = mesh.nodes.len();
    let mut b = vec![0.0; n];
    for t in &mesh.triangles {
        let x = tri_points(t);
        for (l, w) in DUNAVANT4 {
            let (_, d, a) = tri6(&x, l);
            let p = point_at(&x, l);
            let (y, z) = (p[0] - centroid[0], p[1] - centroid[1]);
            for k in 0..6 {
                b[t[k]] += w * a * (z * d[k][0] - y * d[k][1]);
            }
        }
    }
    let omega = laplace.solve(&b, control)?;
    let energy: f64 = omega.iter().zip(&b).map(|(o, f)| o * f).sum();
    let polar = ayy + azz;
    let torsion_constant = polar - energy;
    // The shear centre: the pole whose warping is orthogonal to y and z.
    let (mut wy, mut wz) = (0.0, 0.0);
    for t in &mesh.triangles {
        let x = tri_points(t);
        for (l, w) in DUNAVANT4 {
            let (shape_values, _, a) = tri6(&x, l);
            let p = point_at(&x, l);
            let value: f64 = (0..6).map(|k| shape_values[k] * omega[t[k]]).sum();
            wy += w * a * value * (p[0] - centroid[0]);
            wz += w * a * value * (p[1] - centroid[1]);
        }
    }
    // [−Iyz Ayy; −Azz Iyz] [ys; zs] = [∫ωy; ∫ωz]
    // The warping about a pole (ys, zs) from the centroid is
    // ω − zs y + ys z (it meets the pole's boundary condition); its
    // products with y and z vanish where
    // −Iyz ys + Ayy zs = ∫ω y and −Azz ys + Iyz zs = ∫ω z.
    let det = ayy * azz - ayz * ayz;
    let shear_centre = if det > 0.0 {
        let ys = (ayz * wy - ayy * wz) / det;
        let zs = (azz * wy - ayz * wz) / det;
        [centroid[0] + ys, centroid[1] + zs]
    } else {
        centroid
    };
    // Principal axes: axis 1 the one nearest to y (within 45°); y and z
    // when every axis is principal (a square, a round section).
    let mut principal_angle = if (ayy - azz).hypot(2.0 * ayz) <= 1e-9 * (ayy + azz) {
        0.0
    } else {
        0.5 * (2.0 * ayz).atan2(ayy - azz)
    };
    if principal_angle > std::f64::consts::FRAC_PI_4 {
        principal_angle -= std::f64::consts::FRAC_PI_2;
    } else if principal_angle <= -std::f64::consts::FRAC_PI_4 {
        principal_angle += std::f64::consts::FRAC_PI_2;
    }
    let (s, c) = principal_angle.sin_cos();
    let uu = c * c * ayy + 2.0 * s * c * ayz + s * s * azz;
    let vv = s * s * ayy - 2.0 * s * c * ayz + c * c * azz;
    // Shear: the flexure problems along both principal axes.
    let mut shear_areas = [0.0; 2];
    let mut shear_stress = [0.0; 2];
    let mut torsion_stress: f64 = 0.0;
    for axis in 0..2 {
        let mut b = vec![0.0; n];
        for t in &mesh.triangles {
            let x = tri_points(t);
            for (l, w) in DUNAVANT4 {
                let (shape_values, _, a) = tri6(&x, l);
                let p = point_at(&x, l);
                let (y, z) = (p[0] - centroid[0], p[1] - centroid[1]);
                let coordinate = if axis == 0 {
                    c * y + s * z
                } else {
                    -s * y + c * z
                };
                let moment = if axis == 0 { uu } else { vv };
                for k in 0..6 {
                    b[t[k]] += w * a * coordinate / moment * shape_values[k];
                }
            }
        }
        let theta = laplace.solve(&b, control)?;
        let flexibility: f64 = theta.iter().zip(&b).map(|(o, f)| o * f).sum();
        shear_areas[axis] = if flexibility > 0.0 {
            1.0 / flexibility
        } else {
            area
        };
        // The largest shear stress per unit force: |∇θ| at the corners.
        for t in &mesh.triangles {
            let x = tri_points(t);
            for corner in 0..3 {
                let mut l = [0.0; 3];
                l[corner] = 1.0;
                let (_, d, _) = tri6(&x, l);
                let g = (0..6).fold([0.0; 2], |g, k| {
                    [g[0] + d[k][0] * theta[t[k]], g[1] + d[k][1] * theta[t[k]]]
                });
                shear_stress[axis] = f64::max(shear_stress[axis], g[0].hypot(g[1]));
            }
        }
    }
    // The largest torsional shear stress per unit torque.
    if torsion_constant > 0.0 {
        for t in &mesh.triangles {
            let x = tri_points(t);
            for corner in 0..3 {
                let mut l = [0.0; 3];
                l[corner] = 1.0;
                let (_, d, _) = tri6(&x, l);
                let g = (0..6).fold([0.0; 2], |g, k| {
                    [g[0] + d[k][0] * omega[t[k]], g[1] + d[k][1] * omega[t[k]]]
                });
                let p = x[corner];
                let (y, z) = (p[0] - centroid[0], p[1] - centroid[1]);
                let tau = (g[0] - z).hypot(g[1] + y) / torsion_constant;
                torsion_stress = torsion_stress.max(tau);
            }
        }
    }
    let outline = std::iter::once(&shape.outer)
        .chain(&shape.holes)
        .flatten()
        .copied()
        .collect();
    Ok(SectionProperties {
        area,
        centroid,
        i_y: azz,
        i_z: ayy,
        i_yz: ayz,
        principal_angle,
        principal: [vv, uu],
        torsion_constant,
        shear_centre,
        shear_areas,
        torsion_stress,
        shear_stress,
        outline,
        elements: mesh.triangles.len(),
    })
}

fn point_at(x: &[[f64; 2]; 3], l: [f64; 3]) -> [f64; 2] {
    [
        l[0] * x[0][0] + l[1] * x[1][0] + l[2] * x[2][0],
        l[0] * x[0][1] + l[1] * x[1][1] + l[2] * x[2][1],
    ]
}
