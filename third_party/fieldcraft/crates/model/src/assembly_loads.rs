//! Hydrostatic, bearing and remote loads as consistent nodal forces: what every consumer (the
//! solvers, the deck writers) applies, resolved here once like a traction ([`crate::nodal`]).
//!
//! - **Hydrostatic pressure**: p(x) = ρ g max(0, h₀ − x·n̂) on element faces, with n̂ the unit up
//!   direction (opposite to gravity) and h₀ the free surface's height along it; positive pushes
//!   into the elements. Node i takes fᵢ = −∫ p Nᵢ n dA, integrated with the model's face rule
//!   ([`crate::nodal::integrate_face`]: the degree-4 Dunavant rule on triangles, 3 × 3
//!   Gauss–Legendre on quadrilaterals), which is exact for a pressure linear in x on flat linear
//!   and quadratic faces. A face that crosses the free surface is integrated through the kink of
//!   the max(0, …) at its Gauss points: only approximately, converging as the mesh is refined.
//! - **Bearing load**: the contact pressure of a shaft in a bore (or a bore on a pin) as the
//!   cosine distribution of the classical model of a pin in a close-fitting hole (W. C. Young,
//!   R. G. Budynas, A. M. Sadegh, *Roark's Formulas for Stress and Strain*, 8th ed., McGraw-Hill,
//!   Ch. 14, "Bodies under Direct Bearing and Shear Stress", §14.1 Table 14.1 & §14.2: the cosine
//!   radial pressure p = p₀ cos φ over the loaded half |φ| ≤ π/2, zero on the other half, whose
//!   resultant ∫₋π/₂^π/₂ (p₀ cos φ) cos φ R L dφ = p₀ R L π / 2 gives peak pressure
//!   p₀ = 2F / (π R L)). φ is the angle about the axis from the force's
//!   direction, |φ| ≤ π/2. The pressure pushes the surface along the force. On a set that covers
//!   that half symmetrically (a half cylinder, a whole bore, an arc centred on the force)
//!   p = p₀ cos φ. On an arc cut asymmetrically about the force the plain cosine leaves a
//!   transverse resultant, so the pressure is the generalisation p(φ) = cos φ (a + b sin φ) on
//!   the loaded half: the factor cos φ keeps the pressure zero at the edges of the loaded half,
//!   and the term in sin φ is the second degree of freedom, which lets the 2 × 2 system for a
//!   and b make the faces' discrete resultant equal the force's part normal to the axis exactly
//!   (b = 0 up to round-off when the set is symmetric, the cosine again). When that needs a
//!   negative pressure (a + b sin φ < 0 somewhere: the faces cannot carry the force by
//!   compression alone) the load is refused. The faces' nodes must lie on the cylinder to the
//!   accuracy of a circle meshed with at least [`BEARING_MIN_SEGMENTS`] segments per turn
//!   ([`bearing_radius_tolerance`]).
//! - **Remote force and moment**: a force F and moment M at a remote point x_r carried to a set
//!   by the consistent rigid fit of a distributing coupling ([`crate::nodal::surface_fit`] on
//!   faces, equal weights wᵢ = 1 on node-only sets): with centroid c, nodal shares
//!   sᵢ = ∫ Nᵢ dA / A (or 1 / N), levers pᵢ = ∫ Nᵢ (x − c) dA (or rᵢ = xᵢ − c), inertia
//!   J = ∫ (|r|² I − r rᵀ) dA (or Σ rᵢ rᵢᵀ), and scatter S = ∫ r rᵀ dA (strictly positive
//!   semidefinite even on distorted quadratic faces whose corner shape-function integrals are
//!   negative): fᵢ = sᵢ F + ω × pᵢ, where J ω = M + (x_r − c) × F. Then Σ fᵢ = F and
//!   Σ (xᵢ − x_r) × fᵢ = M exactly for both linear and quadratic faces (rigid-body statics:
//!   the weighted nodes move as a rigid body would, the way a distributing coupling spreads a
//!   load). Which moments a set takes follows the rank of S ([`crate::linalg::spread_rank`], the
//!   one test the solver's distributing coupling takes for its rotations too): with the principal
//!   spreads s₁ ≥ s₂ ≥ s₃ along e₁, e₂, e₃, J = tr S · I − S has the eigenvalues
//!   s₂ + s₃, s₁ + s₃, s₁ + s₂, so the moment about eᵢ can be carried unless the other two
//!   spreads vanish: only e₁ can fail, when s₂ + s₃ ≤ [`crate::linalg::COLLINEAR`] s₁ (rank 1,
//!   the nodes on a line along e₁). Rank 0 (one point): none, a force only; rank 1 (a line along
//!   d = e₁): those normal to the line, a moment with a part along d is refused; rank 2 or 3:
//!   every moment.

use std::collections::BTreeMap;

use crate::check::{Resolved, ResolvedSet};
use crate::linalg::{Rank, spread_rank};
use crate::nodal::integrate_face;
use crate::{ElementFace, Load, Model};

/// Nodal forces by node label, sorted.
type Nodal = Vec<(u32, [f64; 3])>;
type Outcome = std::result::Result<Nodal, String>;

/// The coarsest circle a bearing's faces may be meshed with, in segments per turn: below it the
/// nodes lie too far from the cylinder to be taken for one.
pub const BEARING_MIN_SEGMENTS: u32 = 12;

/// How far a bearing face's nodes may lie from the cylinder through their mean radius, relative
/// to that mean, for a circle meshed with `segments` straight segments per turn. The chord of a
/// face, with a mid-side node left on it, cuts a circle of radius R at R cos(π / N) halfway, so
/// the radii lie between R cos(π / N) and R, the mean m between the same bounds, and no node is
/// further from m than R (1 − cos(π / N)). Relative to the mean, which is at least
/// R cos(π / N), that is 1 / cos(π / N) − 1: 0.0353 for 12 segments (a little more than
/// 1 − cos(π / N), which is relative to R). The cosine goes through `libm`, as every result of
/// the CPU crates does.
pub fn bearing_radius_tolerance(segments: u32) -> f64 {
    1.0 / libm::cos(std::f64::consts::PI / f64::from(segments)) - 1.0
}

/// The largest component of a bearing force along its axis, relative to the force, that is
/// taken for round-off.
pub const BEARING_AXIAL_TOLERANCE: f64 = 1.0e-8;

/// How small the determinant of a bearing load's 2 × 2 system may be, relative to the products it
/// is the difference of, before the faces are taken for too narrow an arc to carry the force.
const BEARING_DETERMINANT_TOLERANCE: f64 = 1.0e-12; // unit-factors: relative tolerance, not a conversion

/// How far below zero a bearing load's least pressure may be, relative to its coefficient `a`,
/// and still be round-off.
const BEARING_TENSION_TOLERANCE: f64 = 1.0e-9; // unit-factors: relative tolerance, not a conversion

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scaled(a: [f64; 3], k: f64) -> [f64; 3] {
    a.map(|c| c * k)
}

/// The length of a vector, scaled first so that large finite components do not overflow.
pub(crate) fn length(v: [f64; 3]) -> f64 {
    let m = v.iter().fold(0.0f64, |m, c| m.max(c.abs()));
    if !(m > 0.0) || !m.is_finite() {
        return if m == 0.0 { 0.0 } else { f64::INFINITY };
    }
    let s = v.map(|c| c / m);
    m * dot(s, s).sqrt()
}

/// The unit vector along `v`, if it is finite and not zero.
pub(crate) fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let m = v.iter().fold(0.0f64, |m, c| m.max(c.abs()));
    if !(m > 0.0 && m.is_finite()) {
        return None;
    }
    let s = v.map(|c| c / m);
    let n = dot(s, s).sqrt();
    Some(s.map(|c| c / n))
}

/// The point at shape function values `n` of a face with nodes at `xyz`.
fn position(n: &[f64], xyz: &[[f64; 3]]) -> [f64; 3] {
    let mut x = [0.0; 3];
    for (ni, p) in n.iter().zip(xyz) {
        for (xk, pk) in x.iter_mut().zip(p) {
            *xk += ni * pk;
        }
    }
    x
}

/// Sorted, summed nodal forces, every one finite.
fn finish(name: &str, out: BTreeMap<u32, [f64; 3]>) -> Outcome {
    if let Some((n, _)) = out.iter().find(|(_, v)| v.iter().any(|c| !c.is_finite())) {
        return Err(format!("the {name} gives node {n} a force that is not a finite number; check its values"));
    }
    Ok(out.into_iter().collect())
}

fn accumulate(out: &mut BTreeMap<u32, [f64; 3]>, label: u32, v: [f64; 3]) {
    let e = out.entry(label).or_default();
    for (ek, vk) in e.iter_mut().zip(v) {
        *ek += vk;
    }
}

impl Model {
    /// The node labels and coordinates of an element face.
    fn face_geometry(&self, f: ElementFace) -> std::result::Result<(Vec<u32>, Vec<[f64; 3]>), String> {
        let labels = self.face_nodes(f).ok_or_else(|| format!("element {} face {} is missing", f.element, f.face))?;
        let xyz = labels.iter().map(|n| self.node(*n).map(|p| p.xyz).ok_or_else(|| format!("node {n} is missing"))).collect::<Result<_, _>>()?;
        Ok((labels, xyz))
    }

    /// Integrate `traction(x, n dA)` (a force per area at x, given the weighted outward normal)
    /// over a set's faces into consistent nodal forces ∫ Nᵢ t dA.
    fn integrate_faces(
        &self,
        faces: &[ElementFace],
        mut traction: impl FnMut([f64; 3], [f64; 3]) -> [f64; 3],
    ) -> std::result::Result<BTreeMap<u32, [f64; 3]>, String> {
        let mut out = BTreeMap::new();
        for f in faces {
            let (labels, xyz) = self.face_geometry(*f)?;
            integrate_face(&xyz, |n, nda| {
                let t = traction(position(n, &xyz), nda);
                for (label, ni) in labels.iter().zip(n) {
                    accumulate(&mut out, *label, scaled(t, *ni));
                }
            })
            .map_err(|e| format!("element {} face {}: {e}", f.element, f.face))?;
        }
        Ok(out)
    }

    /// The gravity of the model's gravity loads, all of which must be the same vector.
    fn model_gravity(&self) -> std::result::Result<[f64; 3], String> {
        let mut found: Option<[f64; 3]> = None;
        for l in self.loads.values() {
            if let Load::Gravity { acceleration, .. } = l {
                match found {
                    None => found = Some(*acceleration),
                    Some(a) if a == *acceleration => {}
                    Some(_) => return Err("the model's gravity loads differ; give the hydrostatic pressure its `up` direction and `gravity`".into()),
                }
            }
        }
        found.ok_or_else(|| "the model has no gravity load to take the up direction and gravity from; give `up` and `gravity`".into())
    }

    /// A hydrostatic pressure on a set's faces as nodal forces (module docs).
    pub(crate) fn hydrostatic_values(
        &self,
        set: &str,
        density: f64,
        level: f64,
        gravity: Option<f64>,
        up: Option<[f64; 3]>,
        r: &Resolved,
    ) -> Outcome {
        let up = match up {
            Some(u) => unit(u).ok_or("the up direction must be a finite vector that is not zero")?,
            None => unit(self.model_gravity()?.map(|c| -c)).ok_or("the model's gravity has no direction to take up from")?,
        };
        let g = match gravity {
            Some(g) => g,
            None => length(self.model_gravity()?),
        };
        let rho_g = density * g;
        if !(rho_g > 0.0 && rho_g.is_finite()) {
            return Err(format!("the liquid's weight per volume ρ g must be a positive finite number, got {rho_g}"));
        }
        let faces = r.sets.get(set).map(|s| s.faces.as_slice()).unwrap_or_default();
        if faces.is_empty() {
            return Err(format!("set `{set}` has no element faces to press on"));
        }
        let out = self.integrate_faces(faces, |x, nda| {
            let p = rho_g * (level - dot(x, up)).max(0.0);
            scaled(nda, -p)
        })?;
        finish("hydrostatic pressure", out)
    }

    /// A bearing load on a set's cylindrical faces as nodal forces (module docs).
    pub(crate) fn bearing_values(&self, set: &str, origin: [f64; 3], axis: [f64; 3], force: [f64; 3], r: &Resolved) -> Outcome {
        let (pa, pb, cosine, skew) = self.bearing_coefficients(set, origin, axis, force, r)?;
        let out = cosine
            .into_iter()
            .map(|(n, v)| {
                let w = skew.get(&n).copied().unwrap_or([0.0; 3]);
                (n, [0, 1, 2].map(|k| pa * v[k] + pb * w[k]))
            })
            .collect();
        finish("bearing load", out)
    }

    /// Solve for the `(a, b)` cosine pressure coefficients `p(φ) = cos φ (a + b sin φ)` and unit
    /// basis nodal force maps (`cosine`, `skew`) of a bearing load.
    fn bearing_coefficients(
        &self,
        set: &str,
        origin: [f64; 3],
        axis: [f64; 3],
        force: [f64; 3],
        r: &Resolved,
    ) -> std::result::Result<(f64, f64, BTreeMap<u32, [f64; 3]>, BTreeMap<u32, [f64; 3]>), String> {
        let a = unit(axis).ok_or("a bearing load's axis must be a finite vector that is not zero")?;
        let along = unit(force).ok_or("a bearing load's force must be a finite vector that is not zero")?;
        if dot(along, a).abs() > BEARING_AXIAL_TOLERANCE {
            return Err("a bearing load's force must be perpendicular to its axis".into());
        }
        let faces = r.sets.get(set).map(|s| s.faces.as_slice()).unwrap_or_default();
        if faces.is_empty() {
            return Err(format!("set `{set}` has no element faces to bear on"));
        }
        let radial = |x: [f64; 3]| {
            let d = sub(x, origin);
            sub(d, scaled(a, dot(d, a)))
        };
        // The faces must lie on one cylinder about the axis.
        let mut radii: BTreeMap<u32, f64> = BTreeMap::new();
        for f in faces {
            let (labels, xyz) = self.face_geometry(*f)?;
            for (label, p) in labels.iter().zip(xyz) {
                radii.insert(*label, length(radial(p)));
            }
        }
        let mean = radii.values().sum::<f64>() / radii.len() as f64;
        if !(mean > 0.0 && mean.is_finite()) {
            return Err(format!("the faces of set `{set}` are not a cylinder about the bearing's axis"));
        }
        let tolerance = bearing_radius_tolerance(BEARING_MIN_SEGMENTS);
        if let Some((n, rad)) = radii.iter().find(|(_, rad)| (**rad - mean).abs() > tolerance * mean) {
            return Err(format!(
                "the faces of set `{set}` are not a cylinder about the bearing's axis: node {n} is {rad} from it, the faces' mean radius is {mean}; \
                 the nodes may lie within {:.2} % of the mean radius, the faceting of a circle of at least {BEARING_MIN_SEGMENTS} segments per turn",
                100.0 * tolerance
            ));
        }
        // The frame about the axis: e₁ along the force (its part normal to the axis, which is
        // all of it up to the round-off refused above), e₂ = a × e₁; φ is measured from e₁.
        let e1 = unit(sub(along, scaled(a, dot(along, a)))).ok_or("a bearing load's force must be perpendicular to its axis")?;
        let e2 = unit(cross(a, e1)).ok_or("a bearing load's force must be perpendicular to its axis")?;
        let target = dot(force, e1);
        // cos φ and sin φ of the direction the pressure pushes the surface at x, into the
        // material: against the outward normal.
        let angle = |x: [f64; 3], nda: [f64; 3]| {
            let er = unit(radial(x))?;
            let push = if dot(nda, er) < 0.0 { er } else { scaled(er, -1.0) };
            Some((dot(push, e1), dot(push, e2)))
        };
        // Two unit shapes on the loaded half (cos φ > 0): cos φ and sin φ cos φ; and the range of
        // sin φ across both quadrature points and loaded-face boundary nodes so edge tension is caught.
        let mut spread = (f64::INFINITY, f64::NEG_INFINITY);
        let mut cosine = BTreeMap::new();
        for f in faces {
            let (labels, xyz) = self.face_geometry(*f)?;
            let mut face_loaded = false;
            let mut push_sign = 1.0_f64;
            integrate_face(&xyz, |n, nda| {
                let x = position(n, &xyz);
                let t = match angle(x, nda) {
                    Some((c, s)) if c > 0.0 => {
                        face_loaded = true;
                        push_sign = if dot(nda, radial(x)) < 0.0 { 1.0 } else { -1.0 };
                        spread = (spread.0.min(s), spread.1.max(s));
                        scaled(nda, -c)
                    }
                    _ => [0.0; 3],
                };
                for (label, ni) in labels.iter().zip(n) {
                    accumulate(&mut cosine, *label, scaled(t, *ni));
                }
            })
            .map_err(|e| format!("element {} face {}: {e}", f.element, f.face))?;
            if face_loaded {
                for p in xyz {
                    if let Some(er) = unit(radial(p)) {
                        let push = scaled(er, push_sign);
                        if dot(push, e1) > 0.0 {
                            let s = dot(push, e2);
                            spread = (spread.0.min(s), spread.1.max(s));
                        }
                    }
                }
            }
        }
        let skew = self.integrate_faces(faces, |x, nda| match angle(x, nda) {
            Some((c, s)) if c > 0.0 => scaled(nda, -c * s),
            _ => [0.0; 3],
        })?;
        let total = |m: &BTreeMap<u32, [f64; 3]>| m.values().fold([0.0; 3], |s, v| [s[0] + v[0], s[1] + v[1], s[2] + v[2]]);
        let (r_cos, r_skew) = (total(&cosine), total(&skew));
        // p = a cos φ + b sin φ cos φ with the resultant (target, 0) in (e₁, e₂):
        // [[ma, mb], [mc, md]] (a, b) = (target, 0).
        let (ma, mb, mc, md) = (dot(r_cos, e1), dot(r_skew, e1), dot(r_cos, e2), dot(r_skew, e2));
        if !(ma > 0.0 && ma.is_finite()) {
            return Err(format!("the faces of set `{set}` take no bearing pressure along the force"));
        }
        let det = ma * md - mb * mc;
        if !(det.abs() > BEARING_DETERMINANT_TOLERANCE * ((ma * md).abs() + (mb * mc).abs())) {
            return Err(format!("the faces of set `{set}` cover too narrow an angle about the axis to carry the bearing force"));
        }
        let (pa, pb) = (target * md / det, -target * mc / det);
        // cos φ (a + b sin φ) is linear in sin φ: its least value is at an end of its range.
        let lowest = (pa + pb * spread.0).min(pa + pb * spread.1);
        if !(pa > 0.0 && lowest >= -BEARING_TENSION_TOLERANCE * pa) {
            return Err(format!(
                "the faces of set `{set}` cannot carry the bearing force by compression alone: the loaded half of the cylinder is cut so asymmetrically about the force's direction that balancing the transverse resultant would need tension; cover the half the force points to, or an arc centred on it"
            ));
        }
        Ok((pa, pb, cosine, skew))
    }

    /// A remote force and moment on a set as nodal forces (module docs).
    pub(crate) fn remote_values(&self, name: &str, set: &ResolvedSet, point: [f64; 3], force: [f64; 3], moment: [f64; 3]) -> Outcome {
        let (nodes, centroid, share, lever, scatter): (Vec<u32>, [f64; 3], Vec<f64>, Vec<[f64; 3]>, [[f64; 3]; 3]) = if set.faces.is_empty() {
            if set.nodes.is_empty() {
                return Err(format!("set `{name}` has no nodes"));
            }
            let mut nodes = set.nodes.clone();
            nodes.sort_unstable();
            nodes.dedup();
            let mut xyz = Vec::with_capacity(nodes.len());
            for &n in &nodes {
                let p = self.node(n).map(|p| p.xyz).ok_or_else(|| format!("node {n} of set `{name}` is missing"))?;
                xyz.push(p);
            }
            let count = nodes.len() as f64;
            let mut c = [0.0; 3];
            for p in &xyz {
                for (ck, pk) in c.iter_mut().zip(p) {
                    *ck += pk / count;
                }
            }
            let lever: Vec<[f64; 3]> = xyz.iter().map(|p| sub(*p, c)).collect();
            let mut scatter = [[0.0; 3]; 3];
            for r in &lever {
                for (a, row) in scatter.iter_mut().enumerate() {
                    for (b, v) in row.iter_mut().enumerate() {
                        *v += r[a] * r[b];
                    }
                }
            }
            (nodes, c, vec![1.0 / count; xyz.len()], lever, scatter)
        } else {
            let mut node_set: Vec<u32> = Vec::new();
            let mut face_nodes_list: Vec<(Vec<u32>, Vec<[f64; 3]>)> = Vec::with_capacity(set.faces.len());
            for f in &set.faces {
                let (labels, xyz) = self.face_geometry(*f)?;
                node_set.extend_from_slice(&labels);
                face_nodes_list.push((labels, xyz));
            }
            node_set.sort_unstable();
            node_set.dedup();
            let patches: Vec<(Vec<usize>, Vec<[f64; 3]>)> = face_nodes_list
                .into_iter()
                .map(|(labels, xyz)| {
                    let idx = labels.iter().map(|l| node_set.binary_search(l).unwrap_or(0)).collect();
                    (idx, xyz)
                })
                .collect();
            let fit = crate::nodal::surface_fit(&patches, node_set.len())
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("the faces of set `{name}` have no area to share the load by"))?;
            (node_set, fit.centroid, fit.share, fit.lever, fit.scatter)
        };
        let mc = {
            let arm = cross(sub(point, centroid), force);
            [moment[0] + arm[0], moment[1] + arm[1], moment[2] + arm[2]]
        };
        let omega = solve_inertia(&scatter, mc, length(moment) + length(sub(point, centroid)) * length(force))
            .map_err(|why| format!("set `{name}` {why}"))?;
        let out = nodes
            .iter()
            .zip(share)
            .zip(lever)
            .map(|((&n, s), p)| {
                let spin = cross(omega, p);
                (n, [0, 1, 2].map(|k| s * force[k] + spin[k]))
            })
            .collect();
        finish("remote load", out)
    }
}

/// ω with J ω = m, J = tr S · I − S, for the scatter matrix S = Σ wᵢ rᵢ rᵢᵀ of a remote load's
/// nodes. In S's principal frame J is diagonal, with s₂ + s₃, s₁ + s₃, s₁ + s₂ (module docs), so
/// ω = Σ (eᵢ · m) eᵢ / jᵢ over the directions jᵢ is not zero for. The rank comes from
/// [`spread_rank`], the test the distributing coupling shares: only the principal direction of the
/// largest spread can have j ≈ 0 (nodes on a line along it, and then a moment part along it,
/// above round-off of `scale`, is an error). Nodes at one point (S = 0) take no moment.
fn solve_inertia(scatter: &[[f64; 3]; 3], m: [f64; 3], scale: f64) -> std::result::Result<[f64; 3], String> {
    let tolerance = BEARING_AXIAL_TOLERANCE * scale;
    let spreads = spread_rank(scatter).ok_or("has node coordinates too large to share a moment by")?;
    if spreads.rank == Rank::Point {
        if length(m) > tolerance {
            return Err("has its nodes at one point, which cannot take a moment; add nodes or apply the load at the set".into());
        }
        return Ok([0.0; 3]);
    }
    let (values, vectors) = (spreads.values, spreads.vectors);
    let mut omega = [0.0; 3];
    for i in 0..3 {
        let e = [vectors[0][i], vectors[1][i], vectors[2][i]];
        let part = dot(e, m);
        if i == 0 && matches!(spreads.rank, Rank::Line(_)) {
            if part.abs() > tolerance {
                return Err("has its nodes on one line, which cannot take a moment about that line".into());
            }
            continue;
        }
        // The sum of the other two spreads: no cancellation against the trace.
        let j = values[(i + 1) % 3] + values[(i + 2) % 3];
        for (ok, ek) in omega.iter_mut().zip(e) {
            *ok += part / j * ek;
        }
    }
    Ok(omega)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Quantity as Q;
    use crate::{ElementKind, Set};

    /// Hex8 elements on the corner lattice of `n` cells, node (i, j, k) at `map(i/nx, j/ny, k/nz)`;
    /// with `wrap` the j direction closes on itself (a ring). Also the node labels by (i, j, k).
    fn hexes(n: [usize; 3], wrap: bool, map: impl Fn([f64; 3]) -> [f64; 3]) -> (Model, impl Fn(usize, usize, usize) -> u32) {
        let around = if wrap { n[1] } else { n[1] + 1 };
        let label = move |i: usize, j: usize, k: usize| (1 + i + (n[0] + 1) * (j % around + around * k)) as u32;
        let mut m = Model::default();
        for k in 0..=n[2] {
            for j in 0..around {
                for i in 0..=n[0] {
                    let q = [i as f64 / n[0] as f64, j as f64 / n[1] as f64, k as f64 / n[2] as f64];
                    m.set_node(label(i, j, k), map(q)).unwrap();
                }
            }
        }
        let mut e = 1;
        for k in 0..n[2] {
            for j in 0..n[1] {
                for i in 0..n[0] {
                    let nodes = vec![
                        label(i, j, k),
                        label(i + 1, j, k),
                        label(i + 1, j + 1, k),
                        label(i, j + 1, k),
                        label(i, j, k + 1),
                        label(i + 1, j, k + 1),
                        label(i + 1, j + 1, k + 1),
                        label(i, j + 1, k + 1),
                    ];
                    m.set_element(e, ElementKind::Hex8, nodes).unwrap();
                    e += 1;
                }
            }
        }
        (m, label)
    }

    /// The element faces whose nodes all satisfy `f`.
    fn faces_where(m: &Model, f: impl Fn([f64; 3]) -> bool) -> Vec<ElementFace> {
        let mut out = Vec::new();
        for (label, e) in m.elements() {
            for face in 1..=e.kind.faces().len() as u8 {
                let fc = ElementFace { element: *label, face };
                if m.face_nodes(fc).unwrap().iter().all(|n| f(m.node(*n).unwrap().xyz)) {
                    out.push(fc);
                }
            }
        }
        out
    }

    fn resolved(name: &str, set: ResolvedSet) -> Resolved {
        Resolved { sets: BTreeMap::from([(name.to_string(), set)]), ..Resolved::default() }
    }

    /// Σ f and Σ (x − about) × f.
    fn resultants(m: &Model, values: &Nodal, about: [f64; 3]) -> ([f64; 3], [f64; 3]) {
        values.iter().fold(([0.0; 3], [0.0; 3]), |(f, mo), (n, v)| {
            let arm = cross(sub(m.node(*n).unwrap().xyz, about), *v);
            ([0, 1, 2].map(|k| f[k] + v[k]), [0, 1, 2].map(|k| mo[k] + arm[k]))
        })
    }

    fn close(a: f64, b: f64, scale: f64) -> bool {
        (a - b).abs() <= 1e-12 * scale
    }

    /// A vertical wall x = 0 of width b = 2 (y) and depth H = 3 (z), water (ρ = 1000, g = 9.81) up
    /// to its top: the resultant is ½ ρ g b H² = 0.5 × 1000 × 9.81 × 2 × 9 = 88 290 along +x (into
    /// the elements behind the wall) and its centre of pressure is H/3 = 1 above the base, so the
    /// moment about the base line (the y axis) is M_y = Σ z fₓ = 88 290 × 1 = 88 290. A linear
    /// pressure on linear faces: exact to round-off. With the free surface at z = 2 (a mesh line)
    /// the resultant is ½ × 1000 × 9.81 × 2 × 2² = 39 240 at 2/3 above the base (M_y = 26 160),
    /// and the nodes above the surface carry nothing.
    #[test]
    fn hydrostatic_pressure_on_a_wall_is_exact() {
        let (mut m, _) = hexes([1, 2, 3], false, |q| [0.5 * q[0], 2.0 * q[1], 3.0 * q[2]]);
        let faces = faces_where(&m, |x| x[0] == 0.0);
        assert_eq!(faces.len(), 6);
        let r = resolved("wall", ResolvedSet { faces, ..ResolvedSet::default() });
        let given = m.hydrostatic_values("wall", 1000.0, 3.0, Some(9.81), Some([0.0, 0.0, 2.0]), &r).unwrap();
        let (f, mo) = resultants(&m, &given, [0.0; 3]);
        // The faces lie in x = 0, so the forces are along x only, and M_y = Σ (z fₓ − x f_z) = Σ z fₓ.
        assert!(close(f[0], 88_290.0, 88_290.0) && f[1] == 0.0 && f[2] == 0.0, "{f:?}");
        assert!(close(mo[1], 88_290.0, 88_290.0) && mo[0] == 0.0, "{mo:?}");
        // M_z = −Σ y fₓ: the pressure is uniform across the width, centred at y = 1.
        assert!(close(mo[2], -88_290.0, 88_290.0), "{mo:?}");

        let clipped = m.hydrostatic_values("wall", 1000.0, 2.0, Some(9.81), Some([0.0, 0.0, 1.0]), &r).unwrap();
        let (f, mo) = resultants(&m, &clipped, [0.0; 3]);
        assert!(close(f[0], 39_240.0, 39_240.0) && close(mo[1], 26_160.0, 26_160.0), "{f:?} {mo:?}");
        for (n, v) in &clipped {
            if m.node(*n).unwrap().xyz[2] > 2.5 {
                assert_eq!(*v, [0.0; 3], "node {n} is above the free surface");
            }
        }

        // Up and g from the model's gravity give the same forces.
        assert!(m.hydrostatic_values("wall", 1000.0, 3.0, None, None, &r).is_err(), "no gravity to take them from");
        m.add_load("g", Load::Gravity { acceleration: [0.0, 0.0, -9.81], set: None }).unwrap();
        assert_eq!(m.hydrostatic_values("wall", 1000.0, 3.0, None, None, &r).unwrap(), given);
        m.add_load("g2", Load::Gravity { acceleration: [0.0, -9.81, 0.0], set: None }).unwrap();
        assert!(m.hydrostatic_values("wall", 1000.0, 3.0, None, None, &r).is_err(), "two gravities");
        assert_eq!(m.hydrostatic_values("wall", 1000.0, 3.0, Some(9.81), Some([0.0, 0.0, 1.0]), &r).unwrap(), given, "given ones win");
        assert!(m.hydrostatic_values("none", 1000.0, 3.0, Some(9.81), Some([0.0, 0.0, 1.0]), &r).is_err(), "no faces");
        assert!(m.hydrostatic_values("wall", 1e300, 3.0, Some(1e300), Some([0.0, 0.0, 1.0]), &r).is_err(), "ρ g overflows");
    }

    /// A bore of radius R = 1 and length L = 1 in a ring of 16 segments (outer radius 2) about the
    /// z axis, loaded by F = 1000 along +x: the faces' resultant is F to round-off (p₀ comes from
    /// the discrete resultant; on a true cylinder p₀ = 2F/(π R L) ≈ 636.6), the nodal forces
    /// mirror about the x axis (fₓ equal, f_y opposite), and the nodes of the unloaded half
    /// (x < 0) carry exactly nothing.
    #[test]
    fn a_bearing_load_carries_its_force_on_the_loaded_half() {
        let n = 16;
        let (m, label) = hexes([1, n, 1], true, |q| {
            let t = 2.0 * std::f64::consts::PI * q[1];
            [(1.0 + q[0]) * libm::cos(t), (1.0 + q[0]) * libm::sin(t), q[2]]
        });
        let bore = faces_where(&m, |x| (length([x[0], x[1], 0.0]) - 1.0).abs() < 1e-9);
        assert_eq!(bore.len(), n);
        let r = resolved("bore", ResolvedSet { faces: bore, ..ResolvedSet::default() });
        let (pa, pb, _, _) = m.bearing_coefficients("bore", [0.0, 0.0, 0.5], [0.0, 0.0, 3.0], [1000.0, 0.0, 0.0], &r).unwrap();
        let p0_exact = 2.0 * 1000.0 / (std::f64::consts::PI * 1.0 * 1.0);
        assert!(pb.abs() <= 1e-12 * pa, "symmetric bore must give zero sin term: b={pb}");
        assert!((pa - p0_exact).abs() / p0_exact < 0.02, "16-segment peak {pa} vs closed form p0={p0_exact}");
        // Fine 64-segment bore converges closely to Roark's closed form p0 = 2F/(pi R L).
        let (fine, _) = hexes([1, 64, 1], true, |q| {
            let t = 2.0 * std::f64::consts::PI * q[1];
            [(1.0 + q[0]) * libm::cos(t), (1.0 + q[0]) * libm::sin(t), q[2]]
        });
        let fine_bore =
            resolved("bore", ResolvedSet { faces: faces_where(&fine, |x| (length([x[0], x[1], 0.0]) - 1.0).abs() < 1e-9), ..ResolvedSet::default() });
        let (pa_fine, pb_fine, _, _) = fine.bearing_coefficients("bore", [0.0, 0.0, 0.5], [0.0, 0.0, 1.0], [1000.0, 0.0, 0.0], &fine_bore).unwrap();
        assert!(pb_fine.abs() <= 1e-12 * pa_fine);
        assert!((pa_fine - p0_exact).abs() / p0_exact < 0.002, "64-segment peak {pa_fine} vs closed form p0={p0_exact}");
        let values = m.bearing_values("bore", [0.0, 0.0, 0.5], [0.0, 0.0, 3.0], [1000.0, 0.0, 0.0], &r).unwrap();
        let (f, _) = resultants(&m, &values, [0.0; 3]);
        assert!(close(f[0], 1000.0, 1000.0) && close(f[1], 0.0, 1000.0) && close(f[2], 0.0, 1000.0), "{f:?}");
        let force: BTreeMap<u32, [f64; 3]> = values.iter().copied().collect();
        for k in 0..2 {
            for j in 0..n {
                let (a, b) = (force[&label(0, j, k)], force[&label(0, (n - j) % n, k)]);
                assert!(close(a[0], b[0], 1000.0) && close(a[1], -b[1], 1000.0) && close(a[2], b[2], 1000.0), "{j}: {a:?} {b:?}");
                if m.node(label(0, j, k)).unwrap().xyz[0] < -1e-9 {
                    assert_eq!(a, [0.0; 3], "node {} on the unloaded half", label(0, j, k));
                } else {
                    assert!(a[0] >= 0.0, "pushes along the force");
                }
            }
        }

        // Refused: a force along the axis, faces off the cylinder, an axis that misses the bore.
        assert!(m.bearing_values("bore", [0.0; 3], [0.0, 0.0, 1.0], [0.0, 0.0, 1000.0], &r).is_err());
        assert!(m.bearing_values("bore", [0.0; 3], [0.0, 0.0, 1.0], [1000.0, 0.0, 1.0], &r).is_err());
        let all = resolved("all", ResolvedSet { faces: faces_where(&m, |_| true), ..ResolvedSet::default() });
        let off = m.bearing_values("all", [0.0; 3], [0.0, 0.0, 1.0], [1000.0, 0.0, 0.0], &all).unwrap_err();
        assert!(off.contains("not a cylinder"), "{off}");
        assert!(m.bearing_values("bore", [0.5, 0.0, 0.0], [0.0, 0.0, 1.0], [1000.0, 0.0, 0.0], &r).is_err(), "an offset axis");
        assert!(m.bearing_values("bore", [0.0; 3], [1.0, 0.0, 0.0], [0.0, 1000.0, 0.0], &r).is_err(), "another axis");
        let axial = Load::BearingLoad { set: "bore".into(), origin: [0.0; 3], axis: [0.0, 0.0, 1.0], force: [1.0, 0.0, 1.0] };
        assert!(axial.validate().is_err());
    }

    /// The radius a bearing's nodes may deviate by follows the faceting of the circle: 1 / cos(π/N)
    /// − 1 of the mean radius for N segments (0.035276 for 12, 0.008629 for 24). A ring of 16 faces
    /// whose odd nodes lie at radius ρ and even ones at 1 has the mean (1 + ρ) / 2 and the
    /// deviation (1 − ρ) / 2, relative (1 − ρ) / (1 + ρ): at the limit for 12 segments
    /// ρ = (1 − 0.035276) / (1 + 0.035276) = 0.93185, so ρ = 0.94 is taken and ρ = 0.92 refused,
    /// with the limit and the segments it implies in the message.
    #[test]
    fn the_bearing_radius_tolerance_is_the_faceting_of_the_minimum_segments() {
        let tolerance = bearing_radius_tolerance(BEARING_MIN_SEGMENTS);
        assert_eq!(BEARING_MIN_SEGMENTS, 12);
        assert!((tolerance - 0.035276).abs() < 1e-6, "{tolerance}");
        assert!((bearing_radius_tolerance(24) - 0.008629).abs() < 1e-6, "{}", bearing_radius_tolerance(24));
        assert!(bearing_radius_tolerance(24) < tolerance);
        let ring = |rho: f64| {
            let (m, _) = hexes([1, 16, 1], true, |q| {
                let odd = (q[1] * 16.0).round() as usize % 2 == 1;
                let (r, t) = (if odd { rho } else { 1.0 } + q[0], 2.0 * std::f64::consts::PI * q[1]);
                [r * libm::cos(t), r * libm::sin(t), q[2]]
            });
            let bore = faces_where(&m, |x| length([x[0], x[1], 0.0]) < 1.5);
            assert_eq!(bore.len(), 16);
            let r = resolved("bore", ResolvedSet { faces: bore, ..ResolvedSet::default() });
            m.bearing_values("bore", [0.0, 0.0, 0.5], [0.0, 0.0, 1.0], [1000.0, 0.0, 0.0], &r)
        };
        assert!(ring(0.94).is_ok(), "{:?}", ring(0.94));
        let refused = ring(0.92).unwrap_err();
        assert!(refused.contains("not a cylinder") && refused.contains("3.53 %") && refused.contains("12 segments per turn"), "{refused}");
    }

    #[test]
    fn bearing_compression_guard_catches_tension_at_face_boundary() {
        let deg30 = std::f64::consts::FRAC_PI_6;
        let (mut m, _) = hexes([1, 1, 1], false, |q| {
            let t = -deg30 + deg30 * q[1];
            [(1.0 + q[0]) * libm::cos(t), (1.0 + q[0]) * libm::sin(t), q[2]]
        });
        let base_nodes = m.nodes().len() as u32;
        let base_elems = m.elements().len() as u32;
        let (m2, _) = hexes([1, 1, 1], false, |q| {
            let t = deg30 * q[1];
            [(1.0 + q[0]) * libm::cos(t), (1.0 + q[0]) * libm::sin(t), 6.0 * q[2]]
        });
        for (id, node) in m2.nodes() {
            m.set_node(*id + base_nodes, node.xyz).unwrap();
        }
        for (id, elem) in m2.elements() {
            let nodes: Vec<u32> = elem.nodes.iter().map(|n| n + base_nodes).collect();
            m.set_element(*id + base_elems, elem.kind, nodes).unwrap();
        }
        let bore = faces_where(&m, |x| (length([x[0], x[1], 0.0]) - 1.0).abs() < 1e-9);
        assert_eq!(bore.len(), 2);
        let r = resolved("bore", ResolvedSet { faces: bore, ..ResolvedSet::default() });
        let err = m.bearing_values("bore", [0.0; 3], [0.0, 0.0, 1.0], [1000.0, 0.0, 0.0], &r).unwrap_err();
        assert!(err.contains("compression alone"), "{err}");
    }

    /// F = (1, −2, 3) and M = (4, 5, −6) at x_r = (10, 1, −2) on the faces x = 1 of a skewed block
    /// (area weights) and on their nodes (equal weights): Σ f = F and Σ (x − x_r) × f = M to
    /// round-off. Nodes on one line take a moment normal to it but not about it; one node takes
    /// no moment.
    #[test]
    fn a_remote_load_keeps_its_force_and_moment() {
        let (m, label) = hexes([1, 2, 2], false, |q| [q[0], 2.0 * q[1], 3.0 * q[2] * (1.0 + q[1])]);
        let (point, force, moment) = ([10.0, 1.0, -2.0], [1.0, -2.0, 3.0], [4.0, 5.0, -6.0]);
        let check = |set: &ResolvedSet, point: [f64; 3], force: [f64; 3], moment: [f64; 3]| {
            let values = m.remote_values("end", set, point, force, moment).unwrap();
            let (f, mo) = resultants(&m, &values, point);
            assert!((0..3).all(|k| close(f[k], force[k], 100.0) && close(mo[k], moment[k], 100.0)), "{f:?} {mo:?}");
        };
        let faces = ResolvedSet { faces: faces_where(&m, |x| x[0] == 1.0), ..ResolvedSet::default() };
        check(&faces, point, force, moment);
        let end: Vec<u32> = m.nodes().keys().copied().filter(|n| m.node(*n).unwrap().xyz[0] == 1.0).collect();
        let nodes = ResolvedSet { nodes: end, ..ResolvedSet::default() };
        check(&nodes, point, force, moment);
        // A pure moment: no net force.
        check(&nodes, point, [0.0; 3], moment);

        // A line along z: a moment about x is taken, one about z is not.
        let line = ResolvedSet { nodes: (0..=2).map(|k| label(1, 0, k)).collect(), ..ResolvedSet::default() };
        check(&line, [10.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let about = m.remote_values("end", &line, [10.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]).unwrap_err();
        assert!(about.contains("one line"), "{about}");
        let one = ResolvedSet { nodes: vec![label(1, 0, 0)], ..ResolvedSet::default() };
        let at = m.node(label(1, 0, 0)).unwrap().xyz;
        assert_eq!(m.remote_values("end", &one, at, force, [0.0; 3]).unwrap(), vec![(label(1, 0, 0), force)]);
        assert!(m.remote_values("end", &one, at, force, moment).unwrap_err().contains("one point"));
        assert!(m.remote_values("end", &ResolvedSet::default(), at, force, moment).is_err(), "an empty set");
        assert!(m.remote_values("end", &nodes, [1e300, 1e300, 0.0], [1e300, 0.0, 1e300], [0.0; 3]).is_err(), "overflow is refused");
    }

    /// A model of loose nodes at `xyz` (labels 1…) and the set of all of them.
    fn points(xyz: &[[f64; 3]]) -> (Model, ResolvedSet) {
        let mut m = Model::default();
        for (i, p) in xyz.iter().enumerate() {
            m.set_node(i as u32 + 1, *p).unwrap();
        }
        (m, ResolvedSet { nodes: (1..=xyz.len() as u32).collect(), ..ResolvedSet::default() })
    }

    /// Which moments a remote load's nodes take, by the rank of their scatter S = Σ r rᵀ about
    /// the centroid (J = tr S I − S has the eigenvalues s₂ + s₃, s₁ + s₃, s₁ + s₂ along the
    /// principal directions). The moment is M at the centroid (the origin here), F = 0.
    ///
    /// Four nodes (±1, ±1e-6, 0): S = diag(4, 4e-12, 0) (the cross terms cancel), tr S = 4 + 4e-12,
    /// s₂ / s₁ = 1e-12 ≤ 1e-8, so rank 1 along x. M = (0, 1, 0): ω = (0, ¼, 0) (j_y = 4), fᵢ =
    /// ω × rᵢ = (0, 0, −¼ x), Σ x² ¼ = 1 = M_y, Σ f = 0: carried exactly. (The old far-corner axis
    /// (1, 1e-6, 0) refused it: its dot with M, 1e-6, is above 1e-8.) M = (0, 0, 1): ω_z = 1 /
    /// (4 + 4e-12), Σ (x² + y²) ω_z = 1. M = (1, 0, 0), about the line: refused, a lever arm of 1e-6
    /// would need forces of 1/(4e-12) × 1e-6 = 2.5e5 per unit moment.
    ///
    /// With ±1e-3 instead S = diag(4, 4e-6, 0), s₂ / s₁ = 1e-6 > 1e-8: rank 2, and M = (1, 0, 0) is
    /// carried: j_x = 4e-6, ω_x = 2.5e5, fᵢ = (0, 0, ω_x y) = (0, 0, ±250), Σ y f_z = 2.5e5 × 4e-6 = 1.
    ///
    /// The square (±1, ±1, 0): S = diag(4, 4, 0), J = diag(4, 4, 8), any M is carried: M = (1, 2, 3)
    /// gives ω = (¼, ½, ⅜) and f at (1, 1, 0) of (−⅜ y, ⅜ x, ¼ y − ½ x) = (−0.375, 0.375, −0.25).
    ///
    /// Nodes t (1, 2, 2), t = −1, 0, 1, strictly on a line: S = 2 v vᵀ, v = (1, 2, 2), tr S = 18. M
    /// = (1, 2, 2), along the line, is refused; M = (2, −1, 0) (normal to it) gives ω = M / 18
    /// and Σ r × f = 18 ω = M.
    #[test]
    fn a_remote_load_takes_the_moments_its_nodes_span() {
        let moment_of = |m: &Model, set: &ResolvedSet, mo: [f64; 3]| m.remote_values("pts", set, [0.0; 3], [0.0; 3], mo);
        let carried = |m: &Model, values: &Nodal, mo: [f64; 3], tolerance: f64| {
            let (f, got) = resultants(m, values, [0.0; 3]);
            assert!((0..3).all(|k| close(f[k], 0.0, 1.0) && (got[k] - mo[k]).abs() <= tolerance * 4.0), "{f:?} {got:?}");
        };

        let thin = |e: f64| points(&[[1.0, e, 0.0], [1.0, -e, 0.0], [-1.0, e, 0.0], [-1.0, -e, 0.0]]);
        let (m, set) = thin(1.0e-6);
        let about_y = moment_of(&m, &set, [0.0, 1.0, 0.0]).unwrap();
        for (n, f) in &about_y {
            let x = m.node(*n).unwrap().xyz[0];
            assert!(f[0] == 0.0 && f[1] == 0.0 && close(f[2], -0.25 * x, 1.0), "{n}: {f:?}");
        }
        carried(&m, &about_y, [0.0, 1.0, 0.0], 1e-12);
        carried(&m, &moment_of(&m, &set, [0.0, 0.0, 1.0]).unwrap(), [0.0, 0.0, 1.0], 1e-12);
        let along = moment_of(&m, &set, [1.0, 0.0, 0.0]).unwrap_err();
        assert!(along.contains("one line"), "{along}");

        let (m, set) = thin(1.0e-3);
        let about_x = moment_of(&m, &set, [1.0, 0.0, 0.0]).unwrap();
        for (n, f) in &about_x {
            let y = m.node(*n).unwrap().xyz[1];
            assert!((f[2] - 250.0 * y.signum()).abs() <= 1e-6 && f[0].abs() <= 1e-9 && f[1].abs() <= 1e-9, "{n}: {f:?}");
        }
        carried(&m, &about_x, [1.0, 0.0, 0.0], 1e-8);

        let (m, set) = points(&[[1.0, 1.0, 0.0], [1.0, -1.0, 0.0], [-1.0, 1.0, 0.0], [-1.0, -1.0, 0.0]]);
        let square = moment_of(&m, &set, [1.0, 2.0, 3.0]).unwrap();
        let first = square.iter().find(|(n, _)| *n == 1).unwrap().1;
        assert!(close(first[0], -0.375, 1.0) && close(first[1], 0.375, 1.0) && close(first[2], -0.25, 1.0), "{first:?}");
        carried(&m, &square, [1.0, 2.0, 3.0], 1e-12);

        let (m, set) = points(&[[-1.0, -2.0, -2.0], [0.0, 0.0, 0.0], [1.0, 2.0, 2.0]]);
        let line = moment_of(&m, &set, [1.0, 2.0, 2.0]).unwrap_err();
        assert!(line.contains("one line"), "{line}");
        carried(&m, &moment_of(&m, &set, [2.0, -1.0, 0.0]).unwrap(), [2.0, -1.0, 0.0], 1e-12);
    }

    /// A bearing on a 16-segment ring (bore R = 1, L = 1, segments of 22.5°) over the arc from 0 to
    /// 135° (six faces), whose force is not centred on it. Along 45°: φ from the force runs from
    /// −45° to 90°, and the unit shapes cos φ and sin φ cos φ over it have the resultants (the
    /// true cylinder) (3π/8 + ¼, ¼) = (1.428, 0.25) and (0.1179, 0.4512) about (e₁, e₂), so
    /// a = 0.4512 / 0.6149 = 0.734 and b = −0.25 / 0.6149 = −0.407 (det 1.428 × 0.4512 − 0.1179 ×
    /// 0.25 = 0.6149), a + b sin φ ≥ 0.327 > 0 on it: the resultant is F exactly, whatever the
    /// faceting. Along 0° the loaded part is only 0° to 90°: (π/4, ½) and (⅓, ⅓), det 0.0951,
    /// a = 3.50, b = −5.26, and a + b sin φ = −1.75 at φ = 90°: tension, refused.
    #[test]
    fn a_bearing_load_on_an_arc_off_the_force_carries_it_or_is_refused() {
        let n = 16;
        let (m, _) = hexes([1, n, 1], true, |q| {
            let t = 2.0 * std::f64::consts::PI * q[1];
            [(1.0 + q[0]) * libm::cos(t), (1.0 + q[0]) * libm::sin(t), q[2]]
        });
        let arc = faces_where(&m, |x| {
            let angle = libm::atan2(x[1], x[0]);
            (length([x[0], x[1], 0.0]) - 1.0).abs() < 1e-9 && angle > -1e-9 && angle < 135.0_f64.to_radians() + 1e-9
        });
        assert_eq!(arc.len(), 6);
        let r = resolved("arc", ResolvedSet { faces: arc, ..ResolvedSet::default() });
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let force = [1000.0 * h, 1000.0 * h, 0.0];
        let (pa, pb, _, _) = m.bearing_coefficients("arc", [0.0, 0.0, 0.5], [0.0, 0.0, 1.0], force, &r).unwrap();
        let (a_norm, b_norm) = (pa / 1000.0, pb / 1000.0);
        assert!((a_norm - 0.734).abs() < 0.02 && (b_norm - (-0.407)).abs() < 0.02, "16-segment a={a_norm}, b={b_norm}");
        // Fine 64-segment arc matches the continuum closed form a = 0.734, b = -0.407 closely.
        let (fine, _) = hexes([1, 64, 1], true, |q| {
            let t = 2.0 * std::f64::consts::PI * q[1];
            [(1.0 + q[0]) * libm::cos(t), (1.0 + q[0]) * libm::sin(t), q[2]]
        });
        let fine_arc = faces_where(&fine, |x| {
            let angle = libm::atan2(x[1], x[0]);
            (length([x[0], x[1], 0.0]) - 1.0).abs() < 1e-9 && angle > -1e-9 && angle < 135.0_f64.to_radians() + 1e-9
        });
        let fine_r = resolved("arc", ResolvedSet { faces: fine_arc, ..ResolvedSet::default() });
        let (pa_f, pb_f, _, _) = fine.bearing_coefficients("arc", [0.0, 0.0, 0.5], [0.0, 0.0, 1.0], force, &fine_r).unwrap();
        assert!(
            (pa_f / 1000.0 - 0.734).abs() < 0.002 && (pb_f / 1000.0 - (-0.407)).abs() < 0.002,
            "64-segment a={}, b={}",
            pa_f / 1000.0,
            pb_f / 1000.0
        );
        let values = m.bearing_values("arc", [0.0, 0.0, 0.5], [0.0, 0.0, 1.0], force, &r).unwrap();
        let (f, _) = resultants(&m, &values, [0.0; 3]);
        assert!((0..3).all(|k| close(f[k], force[k], 1000.0)), "{f:?}");
        let refused = m.bearing_values("arc", [0.0, 0.0, 0.5], [0.0, 0.0, 1.0], [1000.0, 0.0, 0.0], &r).unwrap_err();
        assert!(refused.contains("compression alone"), "{refused}");
        // Centred on the force the arc takes the plain cosine again: the force along 67.5° (the
        // arc's middle), whose loaded half contains it, resultant F.
        let middle = [1000.0 * libm::cos(67.5_f64.to_radians()), 1000.0 * libm::sin(67.5_f64.to_radians()), 0.0];
        let values = m.bearing_values("arc", [0.0, 0.0, 0.5], [0.0, 0.0, 1.0], middle, &r).unwrap();
        let (f, _) = resultants(&m, &values, [0.0; 3]);
        assert!((0..3).all(|k| close(f[k], middle[k], 1000.0)), "{f:?}");
    }

    /// Each number converts as its quantity; directions do not.
    #[test]
    fn the_assembly_loads_convert_by_quantity() {
        let factor = |q: Q| match q {
            Q::Length => 10.0,
            Q::Density => 100.0,
            Q::Acceleration => 3.0,
            Q::Force => 5.0,
            Q::Moment => 7.0,
            _ => 1.0,
        };
        let mut m = Model::default();
        m.set_node(1, [0.0; 3]).unwrap();
        m.add_set("s", Set { nodes: vec![1], ..Set::default() }).unwrap();
        let s = || "s".to_string();
        m.add_load("h", Load::HydrostaticPressure { set: s(), density: 1000.0, level: 2.0, gravity: Some(9.81), up: Some([0.0, 0.0, 2.0]) }).unwrap();
        m.add_load("b", Load::BearingLoad { set: s(), origin: [1.0, 2.0, 3.0], axis: [0.0, 0.0, 2.0], force: [4.0, 0.0, 0.0] }).unwrap();
        m.add_load("r", Load::RemoteLoad { set: s(), point: [1.0, 2.0, 3.0], force: [1.0, 0.0, 0.0], moment: [0.0, 0.0, 2.0] }).unwrap();
        let c = m.converted(&|q, v| Some(v * factor(q))).unwrap();
        let hydrostatic =
            Load::HydrostaticPressure { set: s(), density: 100_000.0, level: 20.0, gravity: Some(9.81 * 3.0), up: Some([0.0, 0.0, 2.0]) };
        assert_eq!(c.load("h"), Some(&hydrostatic));
        assert_eq!(c.load("b"), Some(&Load::BearingLoad { set: s(), origin: [10.0, 20.0, 30.0], axis: [0.0, 0.0, 2.0], force: [20.0, 0.0, 0.0] }));
        assert_eq!(c.load("r"), Some(&Load::RemoteLoad { set: s(), point: [10.0, 20.0, 30.0], force: [5.0, 0.0, 0.0], moment: [0.0, 0.0, 14.0] }));
    }

    /// The scatter matrix of nodes at ±1e100 (entries 1e200, whose squares overflow) or ±1e-85
    /// (entries 1e-170, whose squares underflow) ranks the set as the nodes at ±1 do: ω scales as
    /// 1 / k, a moment about the line of collinear nodes is refused, one normal to it is carried.
    #[test]
    fn the_rank_of_a_remote_load_does_not_depend_on_the_size_of_the_nodes() {
        let plane = |k: f64| [[2.0 * k, 0.5 * k, 0.0], [0.5 * k, k, 0.0], [0.0, 0.0, 0.5 * k]];
        let line = |k: f64| [[0.5 * k, 0.5 * k, 0.0], [0.5 * k, 0.5 * k, 0.0], [0.0, 0.0, 0.0]];
        let moment = [0.3, 1.0, -0.2];
        let reference = solve_inertia(&plane(1.0), moment, 1.0).unwrap();
        assert!(reference.iter().all(|w| w.abs() > 1e-3), "{reference:?}");
        for k in [1e100, 1e-170, 1e154, 1e200] {
            let omega = solve_inertia(&plane(k), moment, 1.0).unwrap();
            assert!((0..3).all(|i| (omega[i] * k - reference[i]).abs() <= 1e-9 * reference[i].abs().max(1e-3)), "{k:e}: {omega:?}");
            let along = solve_inertia(&line(k), [1.0, 1.0, 0.0], 1.0);
            assert!(along.is_err(), "{k:e}: a moment about the line is carried: {along:?}");
            let across = solve_inertia(&line(k), [1.0, -1.0, 0.0], 1.0).unwrap();
            assert!(across.iter().all(|w| w.is_finite()) && (across[0] + across[1]).abs() <= 1e-9 * across[0].abs(), "{k:e}: {across:?}");
        }
    }

    /// A remote load on quadratic (`Hex20` / `Quad8`) faces, including a distorted face whose
    /// corner shape-function area integrals are negative, integrates scatter consistently over
    /// Gauss points (`surface_fit`) so `spread_rank` never sees negative weights and Σ f, Σ r × f
    /// match F and M exactly.
    #[test]
    fn a_remote_load_on_quadratic_and_distorted_quad8_faces_carries_force_and_moment() {
        let mut m = Model::default();
        // Hex20 on [0, 2] x [0, 3] x [0, 1] with face 1 (z = 0) slightly curved/distorted.
        let corners = [[0., 0., 0.], [2., 0., 0.], [2., 3., 0.], [0., 3., 0.], [0., 0., 1.], [2., 0., 1.], [2., 3., 1.], [0., 3., 1.]];
        let mut xyz = corners.to_vec();
        for (idx, e) in ElementKind::Hex20.edges().iter().enumerate() {
            if let [a, b, _] = **e {
                let mut mid = [0, 1, 2].map(|i| (corners[a][i] + corners[b][i]) / 2.0);
                // Bow the bottom edges in-plane to create a distorted Quad8 face with negative corner weights.
                if idx == 0 {
                    mid[1] -= 0.25;
                } else if idx == 2 {
                    mid[1] += 0.25;
                }
                xyz.push(mid);
            }
        }
        for (i, p) in xyz.iter().enumerate() {
            m.set_node(i as u32 + 1, *p).unwrap();
        }
        m.set_element(1, ElementKind::Hex20, (1..=20).collect()).unwrap();
        let face = ElementFace { element: 1, face: 1 };
        let w = m.surface_weights(&[face]).unwrap();
        assert!(w[&1] < 0.0, "Quad8 corner weight is negative: {}", w[&1]);

        let set = ResolvedSet { faces: vec![face], ..ResolvedSet::default() };
        let (point, force, moment) = ([5.0, -1.0, 2.0], [10.0, -20.0, 30.0], [40.0, 50.0, -60.0]);
        let values = m.remote_values("quad8", &set, point, force, moment).unwrap();
        let (f, mo) = resultants(&m, &values, point);
        assert!((0..3).all(|k| close(f[k], force[k], 100.0) && close(mo[k], moment[k], 100.0)), "{f:?} {mo:?}");
    }
}
