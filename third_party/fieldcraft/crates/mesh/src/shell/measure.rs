//! The quality of a whole shell mesh (#1397): what `mesh.shell` reports and the shell corpus
//! freezes, so a change to the quadrilateral methods (#1353) shows a measured gain or loss.
//!
//! - **Element counts**: quadrilaterals and triangles.
//! - **Spreads** ([`Spread`]: smallest, mean, nearest-rank percentiles and largest) of every
//!   element corner angle, and, over the quadrilaterals, of the smallest corner scaled Jacobian
//!   (Knupp, *Algebraic mesh quality metrics*, SIAM J. Sci. Comput. 23(1):193–218, 2001), the
//!   warp (Robinson, *Some new distortion measures for quadrilaterals*, FEAD 3(3):183–197, 1987)
//!   and η = max(1 − max_k |90° − α_k| / 90°, 0), the worst corner's distance from a right angle
//!   (Remacle, Lambrechts, Seny, Marchandise, Johnen, Geuzaine, *Blossom-Quad: a non-uniform
//!   quadrilateral mesh generator using a minimum-cost perfect-matching algorithm*, IJNME
//!   89(9):1102–1119, 2012, §5). Each is [`crate::quality`]'s measure of the element, so it
//!   agrees with `mesh.quality`.
//! - **d4** (Blossom-Quad, §5): the share of the interior vertices that have exactly four
//!   quadrilaterals around them and nothing else, the regular vertices of a quad mesh. A vertex
//!   is interior when every element edge at it joins two elements of one face: a vertex on a
//!   free edge, a junction or a curve between two faces is not.
//! - **τ**, the size efficiency (Blossom-Quad, eq. 2): `τ = exp((1/n) Σ δ_e)` over the `n` edges
//!   of the mesh, with `δ_e = l_e − 1` when `l_e < 1` and `1/l_e − 1` otherwise, `l_e` the edge's
//!   length over the target size. 1 when every edge has the target length; an edge half or twice
//!   as long gives the same `δ_e = −1/2`.
//!
//! Sums run in element and edge order, so the measures are the same on every run.

use super::ShellMesh;
use crate::quality::shape;
use crate::vec3::{angle_deg, dist, sub};
use crate::{Error, Result};

type P = [f64; 3];

/// The percentiles a [`Spread`] gives, in percent.
pub const PERCENTILES: [u32; 5] = [1, 5, 50, 95, 99];

/// The spread of one measure over the mesh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spread {
    /// Values measured.
    pub count: usize,
    pub min: f64,
    pub mean: f64,
    /// The nearest-rank percentiles of [`PERCENTILES`]: the smallest value with at least that
    /// share of the values at or below it.
    pub percentiles: [f64; 5],
    pub max: f64,
}

impl Spread {
    /// The spread of `values` (the mean sums in their order); `None` when there are none. NaN
    /// values are left out.
    pub fn of(mut values: Vec<f64>) -> Option<Spread> {
        values.retain(|v| !v.is_nan());
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        values.sort_by(f64::total_cmp);
        let n = values.len();
        let (&min, &max) = (values.first()?, values.last()?);
        // Rank ⌈p n / 100⌉, counted from 1, in u64 (p n overflows a 32-bit usize past 43 million).
        let at = |p: u32| {
            let rank = (u64::from(p) * n as u64).div_ceil(100).max(1) - 1;
            usize::try_from(rank).ok().and_then(|r| values.get(r)).copied().unwrap_or(max)
        };
        Some(Spread { count: n, min, mean, percentiles: PERCENTILES.map(at), max })
    }
}

/// The quality of a shell mesh ([module docs](self)).
#[derive(Debug, Clone, PartialEq)]
pub struct ShellQuality {
    pub quads: usize,
    pub triangles: usize,
    /// Every corner of every element, in degrees, measured inside the element (a concave
    /// quadrilateral's reflex corner past 180°).
    pub corner_angle: Option<Spread>,
    /// Per quadrilateral: its smallest corner scaled Jacobian.
    pub scaled_jacobian: Option<Spread>,
    /// Per quadrilateral: its warp, in degrees.
    pub warp: Option<Spread>,
    /// Per quadrilateral: η.
    pub eta: Option<Spread>,
    /// Vertices with every element edge at them inside one face.
    pub interior_vertices: usize,
    /// Interior vertices with exactly four quadrilaterals around them and nothing else.
    pub regular_vertices: usize,
    /// `regular_vertices / interior_vertices`, when the mesh has quadrilaterals and interior
    /// vertices.
    pub d4: Option<f64>,
    /// The mesh's edges.
    pub edges: usize,
    /// τ against the target size, when the mesh has edges.
    pub efficiency: Option<f64>,
}

/// The quality of `mesh` against the target element size `size` (τ).
pub fn shell_quality(mesh: &ShellMesh, size: f64) -> Result<ShellQuality> {
    if !(size > 0.0 && size.is_finite()) {
        return Err(Error::Invalid(format!("the target size must be a positive length, got {size}")));
    }
    let mut m = Measuring {
        points: &mesh.points,
        angles: Vec::with_capacity(3 * mesh.triangles.len() + 4 * mesh.quads.len()),
        around: vec![Around::default(); mesh.points.len()],
        edges: Vec::with_capacity(3 * mesh.triangles.len() + 4 * mesh.quads.len()),
    };
    let face = |faces: &[u32], i: usize| faces.get(i).copied().unwrap_or(u32::MAX);
    for (i, t) in mesh.triangles.iter().enumerate() {
        let p = m.visit(t, face(&mesh.tri_face, i), false)?;
        m.angles.extend([0, 1, 2].map(|k| angle_deg(sub(p[(k + 1) % 3], p[k]), sub(p[(k + 2) % 3], p[k]))));
    }
    let (mut scaled, mut warp, mut eta) =
        (Vec::with_capacity(mesh.quads.len()), Vec::with_capacity(mesh.quads.len()), Vec::with_capacity(mesh.quads.len()));
    for (i, q) in mesh.quads.iter().enumerate() {
        let p = m.visit(q, face(&mesh.quad_face, i), true)?;
        let a = shape::quad_corner_angles(p);
        m.angles.extend(a);
        let worst = a.iter().fold(0.0_f64, |w, x| w.max((90.0 - x).abs()));
        eta.push((1.0 - worst / 90.0).max(0.0));
        scaled.push(shape::quad_scaled_jacobian(p));
        warp.push(shape::warp(p));
    }
    // Each edge's uses, in order: inside one face when two elements of one face hold it.
    m.edges.sort_unstable();
    let (mut edges, mut delta, mut k) = (0usize, 0.0, 0usize);
    while let Some(&(a, b, f)) = m.edges.get(k) {
        let run = m.edges.get(k..).map_or(0, |r| r.iter().take_while(|e| (e.0, e.1) == (a, b)).count());
        let inside = run == 2 && m.edges.get(k + 1).is_some_and(|e| e.2 == f);
        if !inside {
            for v in [a, b] {
                if let Some(x) = m.around.get_mut(v as usize) {
                    x.on_curve = true;
                }
            }
        }
        let l = dist(m.point(a)?, m.point(b)?) / size;
        delta += if l < 1.0 { l - 1.0 } else { 1.0 / l - 1.0 };
        edges += 1;
        k += run.max(1);
    }
    let used = m.around.iter().filter(|a| a.quads + a.triangles > 0 && !a.on_curve);
    let interior = used.clone().count();
    let regular = used.filter(|a| a.quads == 4 && a.triangles == 0).count();
    Ok(ShellQuality {
        quads: mesh.quads.len(),
        triangles: mesh.triangles.len(),
        corner_angle: Spread::of(m.angles),
        scaled_jacobian: Spread::of(scaled),
        warp: Spread::of(warp),
        eta: Spread::of(eta),
        interior_vertices: interior,
        regular_vertices: regular,
        d4: (!mesh.quads.is_empty() && interior > 0).then(|| regular as f64 / interior as f64),
        edges,
        efficiency: (edges > 0).then(|| libm::exp(delta / edges as f64)),
    })
}

/// What one vertex has around it: quadrilaterals, triangles, and whether an element edge at it
/// is not inside one face.
#[derive(Default, Clone, Copy)]
struct Around {
    quads: usize,
    triangles: usize,
    on_curve: bool,
}

/// The lists [`shell_quality`] gathers element by element.
struct Measuring<'a> {
    points: &'a [P],
    /// Every corner angle, in degrees (a reflex quadrilateral corner past 180°).
    angles: Vec<f64>,
    around: Vec<Around>,
    /// Every element edge (low vertex, high vertex) with the element's face.
    edges: Vec<(u32, u32, u32)>,
}

impl Measuring<'_> {
    fn point(&self, v: u32) -> Result<P> {
        self.points.get(v as usize).copied().ok_or_else(|| Error::Failed(format!("a shell element refers to node {v} of {}", self.points.len())))
    }

    /// Take in element `e` on face `face`: its vertices' counts and its edges. Returns its corners.
    fn visit<const N: usize>(&mut self, e: &[u32; N], face: u32, quad: bool) -> Result<[P; N]> {
        let mut p = [[0.0; 3]; N];
        for (o, &v) in p.iter_mut().zip(e) {
            *o = self.point(v)?;
        }
        for (k, &v) in e.iter().enumerate() {
            if let Some(a) = self.around.get_mut(v as usize) {
                if quad { a.quads += 1 } else { a.triangles += 1 }
            }
            let w = e[(k + 1) % N];
            self.edges.push((v.min(w), v.max(w), face));
        }
        Ok(p)
    }
}
