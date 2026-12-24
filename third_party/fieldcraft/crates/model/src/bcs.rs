//! Boundary conditions: prescribed degrees of freedom on a set's nodes or a reference point, and
//! the conducting walls of electromagnetic steps on a set's faces (perfect, or good conductors by
//! their surface impedance).
//!
//! Degrees of freedom are numbered 1–3 for translations along X, Y, Z and 4–6 for rotations about
//! them, in the global axes. Which steps a boundary condition is active in is listed explicitly by
//! each step ([`crate::steps`]).
//!
//! Two supports hold the translation along a direction of their own at each node instead of a
//! global degree of freedom ([`BoundaryCondition::held_directions`]): a **frictionless support**
//! holds the motion normal to a set's faces, flat or curved, and leaves the motion along them
//! free; a **cylindrical support** holds any of the radial, axial and tangential motions about an
//! axis, each at zero or at a value of its own. The implicit solvers eliminate each held direction
//! as a linear constraint d · u = value, as they do an inclined symmetry plane's (R. D. Cook,
//! D. S. Malkus, M. E. Plesha, R. J. Witt, *Concepts and Applications of Finite Element Analysis*,
//! 4th ed., Wiley 2002, §9.2, skew supports and multipoint constraints).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::nodal::integrate_face;
use crate::{Error, Model, Resolved, Result, context, finite, insert_new, not_in_use, remove_existing, replace_existing, require};

/// A set of degrees of freedom (1–6), written as a sorted list such as `[1, 2, 3]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "Vec<u8>", into = "Vec<u8>")]
pub struct Dofs(u8);

impl Dofs {
    pub fn all() -> Dofs {
        Dofs(0b111_111)
    }

    pub fn none() -> Dofs {
        Dofs(0)
    }

    pub fn contains(self, dof: u8) -> bool {
        (1..=6).contains(&dof) && self.0 & (1 << (dof - 1)) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The degrees of freedom as bits: bit `d - 1` for degree of freedom `d`.
    pub fn bits(self) -> u8 {
        self.0
    }

    /// The degrees of freedom of bits (bits above the sixth are ignored).
    pub fn from_bits(bits: u8) -> Dofs {
        Dofs(bits & 0b111_111)
    }

    /// The degrees of freedom in order.
    pub fn list(self) -> Vec<u8> {
        (1..=6).filter(|d| self.contains(*d)).collect()
    }
}

impl TryFrom<Vec<u8>> for Dofs {
    type Error = Error;
    fn try_from(v: Vec<u8>) -> Result<Dofs> {
        let mut mask = 0u8;
        for d in v {
            if !(1..=6).contains(&d) {
                return Err(Error::Invalid(format!("degree of freedom {d} is not in 1..=6")));
            }
            mask |= 1 << (d - 1);
        }
        Ok(Dofs(mask))
    }
}

impl From<Dofs> for Vec<u8> {
    fn from(d: Dofs) -> Vec<u8> {
        d.list()
    }
}

/// What a boundary condition, force or moment acts on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// The nodes of a set.
    Set(String),
    /// A reference point.
    ReferencePoint(String),
}

impl Target {
    pub fn set(&self) -> Option<&str> {
        match self {
            Target::Set(s) => Some(s),
            Target::ReferencePoint(_) => None,
        }
    }

    pub fn reference_point(&self) -> Option<&str> {
        match self {
            Target::ReferencePoint(r) => Some(r),
            Target::Set(_) => None,
        }
    }

    pub(crate) fn check_exists(&self, model: &Model) -> Result<()> {
        match self {
            Target::Set(s) => require(&model.sets, "set", s),
            Target::ReferencePoint(r) => require(&model.reference_points, "reference point", r),
        }
    }
}

impl std::fmt::Display for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Target::Set(s) => write!(f, "set `{s}`"),
            Target::ReferencePoint(r) => write!(f, "reference point `{r}`"),
        }
    }
}

/// The plane of a symmetry boundary condition, named by its normal: an axis (`"x"`), or any
/// direction (`{"normal": [1, 1, 0]}`, not necessarily of unit length).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Symmetry {
    /// The plane normal to X: no X translation, no rotation about Y or Z.
    X,
    Y,
    Z,
    /// A plane normal to a direction: no translation along it, no rotation about the two axes
    /// in the plane (n · u = 0, and θ ∥ n at nodes with rotations).
    Normal([f64; 3]),
}

/// A normal whose component along an axis is within this of 1 (unit length) is that axis.
const ALONG_AXIS: f64 = 1e-12; // unit-factors: a component of a unit vector

impl Symmetry {
    /// The plane normal to `normal`: [`Symmetry::X`], `Y` or `Z` when it lies along an axis,
    /// otherwise [`Symmetry::Normal`] with the unit normal; `None` for a zero or non-finite one.
    pub fn from_normal(normal: [f64; 3]) -> Option<Symmetry> {
        let unit = unit(normal)?;
        Some(match (0..3).find(|&k| (unit[k].abs() - 1.0).abs() < ALONG_AXIS) {
            Some(0) => Symmetry::X,
            Some(1) => Symmetry::Y,
            Some(2) => Symmetry::Z,
            _ => Symmetry::Normal(unit),
        })
    }

    /// The unit normal (`None` for a zero or non-finite [`Symmetry::Normal`]).
    pub fn unit_normal(self) -> Option<[f64; 3]> {
        match self {
            Symmetry::X => Some([1.0, 0.0, 0.0]),
            Symmetry::Y => Some([0.0, 1.0, 0.0]),
            Symmetry::Z => Some([0.0, 0.0, 1.0]),
            Symmetry::Normal(n) => unit(n),
        }
    }

    /// The axis (0–2) the normal lies along, so the condition holds global degrees of freedom;
    /// `None` for an inclined plane, which is a linear constraint instead.
    pub fn axis(self) -> Option<usize> {
        let n = self.unit_normal()?;
        (0..3).find(|&k| (n[k].abs() - 1.0).abs() < ALONG_AXIS)
    }

    /// The held global degrees of freedom: those of an axis-aligned plane; none for an inclined
    /// one, which holds combinations of them ([`Symmetry::unit_normal`]).
    pub fn dofs(self) -> Dofs {
        match self.axis() {
            Some(0) => Dofs(0b110_001),
            Some(1) => Dofs(0b101_010),
            Some(2) => Dofs(0b011_100),
            _ => Dofs::none(),
        }
    }

    /// The inclined plane's unit normal; `None` for one normal to an axis.
    pub fn inclined(self) -> Option<[f64; 3]> {
        if self.axis().is_some() { None } else { self.unit_normal() }
    }

    /// Two unit vectors in the plane, perpendicular to each other and to the unit normal n:
    /// t₁ = n × e / |n × e| with e the axis n leans on least, and t₂ = n × t₁ (`None` for a
    /// zero or non-finite normal).
    pub fn in_plane(self) -> Option<[[f64; 3]; 2]> {
        let n = self.unit_normal()?;
        let least = (0..3).fold(0, |m, k| if n[k].abs() < n[m].abs() { k } else { m });
        let mut e = [0.0; 3];
        e[least] = 1.0;
        let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let t1 = unit(cross(n, e))?;
        Some([t1, cross(n, t1)])
    }

    fn validate(self) -> Result<()> {
        if let Symmetry::Normal(n) = self
            && unit(n).is_none()
        {
            return Err(Error::Invalid(format!("the symmetry plane's normal must be a finite, non-zero vector, got {n:?}")));
        }
        Ok(())
    }
}

/// `v` scaled to unit length; `None` for a zero or non-finite vector.
pub(crate) fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let scale = v.iter().fold(0.0f64, |m, c| m.max(c.abs()));
    if !(scale > 0.0 && v.iter().all(|c| c.is_finite())) {
        return None;
    }
    let w = v.map(|c| c / scale);
    let length = w.iter().map(|c| c * c).sum::<f64>().sqrt();
    Some(w.map(|c| c / length))
}

/// A boundary condition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BoundaryCondition {
    /// Every degree of freedom held at zero.
    Fixed { target: Target },
    /// Prescribed values for some degrees of freedom: `values[i]` is degree of freedom `i + 1`
    /// (`null` leaves it free, `0` holds it).
    Displacement { target: Target, values: [Option<f64>; 6] },
    /// Mirror symmetry about a plane through the nodes.
    Symmetry { target: Target, plane: Symmetry },
    /// A prescribed temperature (degree of freedom [`TEMPERATURE_DOF`]) at the target's nodes,
    /// in heat transfer and coupled temperature–displacement steps.
    Temperature { target: Target, value: f64 },
    /// A prescribed magnetic vector potential \(A_z\) (degree of freedom [`MAGNETIC_POTENTIAL_DOF`])
    /// at the target's nodes, in magnetostatic steps: the far-field box holds \(A_z=0\)
    /// (docs/rfc/0004-magnetostatics.md).
    MagneticPotential { target: Target, value: f64 },
    /// A perfect electric conductor on the faces of the target set, in electromagnetic steps: the
    /// tangential electric field vanishes there, E × n = 0, so every edge and face unknown on
    /// those faces is held at zero (an edge is held because a face that holds it is, never
    /// because its two nodes are: docs/rfc/0001-electromagnetics.md §8.2).
    PerfectConductor { target: Target },
    /// A good conductor on the faces of the target set, in electromagnetic steps, by its surface
    /// impedance: the field inside the metal decays within the skin
    /// depth δ = √(2 / (ω μ₀ μᵣ σ)), much thinner than the wavelength, so the metal is not meshed and
    /// its faces carry Zₛ = (1 + j) Rₛ, Rₛ = √(ω μ₀ μᵣ / (2σ)) (D. M. Pozar, *Microwave
    /// Engineering*, 4th ed., Wiley 2012, §1.7, eq. 1.131). Cavity steps hold the tangential field
    /// on it as on a perfect conductor and give each mode's quality factor from the power the
    /// walls absorb (Pozar 2012, §6.7, the perturbation method).
    Conductor {
        target: Target,
        /// Electrical conductivity σ, S/m (copper ≈ 5.8e7).
        conductivity: f64,
        /// The metal's relative permeability μᵣ (1 for copper, aluminium, silver and gold).
        #[serde(default = "one")]
        permeability: f64,
    },
    /// A waveguide port on the faces of the target set, in driven electromagnetic steps: the
    /// faces are a cross-section where a mode enters and leaves the model, `port` its number
    /// (1, 2, … in the S-matrix). The faces lie in one plane; their mode is found from the
    /// cross-section (a rectangle's TE₁₀: D. M. Pozar, *Microwave Engineering*, 4th ed., Wiley
    /// 2012, §3.3). Other steps ignore it.
    WaveguidePort { target: Target, port: u32 },
    /// A frictionless support on the element faces of the target set (in a 2D model, its element
    /// edges): at every node of those faces the translation along the faces' normal is zero and
    /// the motion along them is free; rotations are free. The normal at a node is the average of
    /// the normals of the set's faces around it that meet smoothly, each weighted by the node's
    /// share of the face ([`BoundaryCondition::held_directions`]), so a curved face is held along
    /// its own normal at every node; where faces meet at a sharp edge (normals more than 30°
    /// apart) each side is held along its own normal: two directions on an edge, three at a
    /// corner.
    Frictionless { target: Target },
    /// A cylindrical support of the target set's nodes about the axis through `origin` along
    /// `axis` (not necessarily of unit length): any of the radial, axial and tangential
    /// translations is held, at zero or at the given value (a length; `null` or left out leaves
    /// it free). The directions are those of each node's own position: radial away from the axis,
    /// axial along it, tangential axis × radial. A node on the axis has no radial or tangential
    /// direction: only its axial component is held there, with a warning.
    Cylindrical {
        target: Target,
        origin: [f64; 3],
        axis: [f64; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radial: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        axial: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tangential: Option<f64>,
    },
    /// An open boundary on the faces of the target set, in driven electromagnetic steps: a wave
    /// leaving the model there is absorbed by the first-order condition
    /// n × curl E + j k n × (n × E) = 0 of an outgoing spherical wave, k the wavenumber of the
    /// medium behind the faces (A. F. Peterson, "Absorbing boundary conditions for the vector wave
    /// equation", Microwave Opt. Technol. Lett. 1(2):62–64, 1988; J.-M. Jin, *The Finite Element
    /// Method in Electromagnetics*, 3rd ed., Wiley 2014, ch. 9). It reflects a little of a wave
    /// that meets it obliquely or from a source close by; a [`BoundaryCondition::MatchedLayer`]
    /// behind it reflects far less. Other steps ignore it.
    Absorbing { target: Target },
    /// A perfectly matched layer on the elements of the target set, in driven electromagnetic
    /// steps: the layer is a shell of the model's bounding box around the rest of the elements,
    /// and its material is stretched so that a wave enters it without reflection and decays
    /// there, by the anisotropic absorber of Z. S. Sacks, D. M. Kingsland, R. Lee and J.-F. Lee
    /// (IEEE Trans. Antennas Propag. 43(12):1460–1463, 1995) with the conductivity rising as the
    /// square of the depth. `reflection` is what a wave at normal incidence keeps after crossing
    /// the layer twice (its far side is a perfect conductor or an [`BoundaryCondition::Absorbing`]
    /// face): 1e-6 is −120 dB. Other steps ignore it.
    MatchedLayer { target: Target, reflection: f64 },
}

fn one() -> f64 {
    1.0
}

/// A node closer to a cylindrical support's axis than this fraction of the support's largest
/// radius is on the axis.
const ON_AXIS: f64 = 1e-9; // unit-factors: relative to the support's largest radius

/// One translation a support holds at a node: d · u = `value`, with d a unit vector in the global
/// axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeldDirection {
    pub node: u32,
    pub direction: [f64; 3],
    pub value: f64,
}

/// What a frictionless or cylindrical support holds ([`BoundaryCondition::held_directions`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HeldDirections {
    /// Node by node in label order; at one node a cylindrical support's radial, then axial, then
    /// tangential direction, a frictionless support's one direction per group of faces (one on a
    /// smooth surface, two on a sharp edge, three at a corner) in a canonical order.
    pub held: Vec<HeldDirection>,
    /// The nodes of a cylindrical support holding a radial or tangential component that lie on
    /// its axis, where those directions are undefined: only their axial component is held.
    pub on_axis: Vec<u32>,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A unit vector with the components that are round-off of it (below [`ALONG_AXIS`]) set to zero,
/// so a direction in a coordinate plane involves no third translation.
fn snapped(v: [f64; 3]) -> [f64; 3] {
    v.map(|c| if c.abs() < ALONG_AXIS { 0.0 } else { c })
}

/// The name of the set a support holds; a reference point is refused.
fn support_set<'t>(target: &'t Target, what: &str) -> Result<&'t str> {
    match target {
        Target::Set(s) => Ok(s),
        Target::ReferencePoint(r) => Err(Error::Invalid(format!("a {what} holds a set's nodes, not a reference point (`{r}`)"))),
    }
}

/// The coordinates of node `label` of set `set`.
fn coordinates(model: &Model, set: &str, label: u32) -> Result<[f64; 3]> {
    model.node(label).map(|n| n.xyz).ok_or_else(|| Error::Invalid(format!("node {label} of set `{set}` is not in the mesh")))
}

/// Two face normals at a node closer than 30° (as lines: n and −n are one direction) belong to
/// one smooth surface; further apart, the faces meet at a sharp edge or corner, each side held
/// along its own normal. 30° lies between the mesher's default curvature angle, 22.5° per element
/// along a curved face (so the faces of a curved surface meshed by default stay in one group), and
/// 45°, a chamfer's edge, the gentlest edge parts are commonly designed with. Its cosine, √3 / 2.
const FEATURE_ANGLE_COS: f64 = 0.866_025_403_784_438_6;

/// The most element faces of a frictionless support's set around one node: the grouping of their
/// normals compares them in pairs. A mesh puts a few dozen faces at a node at most.
const MAX_FACES_AT_NODE: usize = 1024;

/// Orders two vectors component by component (a total order, NaN included).
fn order(a: &[f64; 3], b: &[f64; 3]) -> std::cmp::Ordering {
    a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])).then(a[2].total_cmp(&b[2]))
}

/// The sign that makes a unit vector's first component of size at least 1/2 positive (a unit
/// vector has one, of size 1/√3 or more): `d` and `−d` give the same canonical vector, and the
/// sign is not decided by a component that is round-off of zero.
fn canonical_sign(d: [f64; 3]) -> f64 {
    match d.iter().find(|c| c.abs() >= 0.5) {
        Some(c) if *c < 0.0 => -1.0,
        _ => 1.0,
    }
}

/// The directions a frictionless support holds at one node, from the shares of the faces around
/// it (any order, any sign): the shares whose normals lie within the feature angle of each other
/// (as lines, chained from face to face, so a finely faceted curved surface is one group) are
/// summed, each turned to agree with the face it was reached from, and every group gives one unit
/// direction. A flat or smooth surface gives one, a sharp edge two, a corner three. The shares are
/// put in a canonical order first and every direction is given its canonical sign, so neither the
/// order of the faces nor the way they face changes a bit of the result; the directions come in
/// that canonical order.
fn grouped_normals(shares: &[[f64; 3]]) -> Vec<[f64; 3]> {
    // (canonical unit normal, share turned the same way).
    let mut members: Vec<([f64; 3], [f64; 3])> = shares
        .iter()
        .filter_map(|s| {
            let d = unit(*s)?;
            let sign = canonical_sign(d);
            // + 0.0 turns −0.0 into 0.0, so d and −d give the same bits.
            Some((d.map(|c| sign * c + 0.0), s.map(|c| sign * c + 0.0)))
        })
        .collect();
    members.sort_by(|a, b| order(&a.0, &b.0).then(order(&a.1, &b.1)));
    let mut taken = vec![false; members.len()];
    let mut out = Vec::new();
    for start in 0..members.len() {
        if taken.get(start).copied().unwrap_or(true) {
            continue;
        }
        if let Some(t) = taken.get_mut(start) {
            *t = true;
        }
        // (member, its sign in the group), in the order reached.
        let mut group = vec![(start, 1.0)];
        let mut next = 0;
        while let Some(&(i, sign)) = group.get(next) {
            next += 1;
            let Some(&(di, _)) = members.get(i) else { continue };
            for (j, (dj, _)) in members.iter().enumerate() {
                let cos = sign * dot(di, *dj);
                if cos.abs() >= FEATURE_ANGLE_COS
                    && let Some(t) = taken.get_mut(j).filter(|t| !**t)
                {
                    *t = true;
                    group.push((j, if cos < 0.0 { -1.0 } else { 1.0 }));
                }
            }
        }
        // Summed in the canonical order, not the order reached.
        group.sort_by_key(|g| g.0);
        let mut sum = [0.0; 3];
        for (i, sign) in group {
            if let Some((_, share)) = members.get(i) {
                for (s, c) in sum.iter_mut().zip(share) {
                    *s += sign * c;
                }
            }
        }
        if let Some(d) = unit(sum).map(snapped) {
            let sign = canonical_sign(d);
            out.push(d.map(|c| sign * c + 0.0));
        }
    }
    out.sort_by(order);
    out
}

/// The shares of an element edge's nodes in a 2D frictionless support: for each node, the edge's
/// in-plane normal at that node, as long as ∫ |Nᵢ| dξ times |dx/dξ| there (the 2D counterpart of
/// a face's ∫ |Nᵢ| n dA = ∫ |Nᵢ| |dx/dξ| dξ n, with dx/dξ taken at the node). The tangent at a node
/// is dx/dξ = Σ N′ⱼ(ξᵢ) xⱼ over ξ ∈ [−1, 1] and the normal is the tangent turned by −90°,
/// (tᵧ, −tₓ), the side the chord's normal was on. A linear edge (2 nodes) has one tangent, half
/// its chord, and weights 1 and 1, so each node's share is half the edge's length, ∫ Nᵢ n ds
/// exactly; a quadratic edge (3 nodes: the ends, then the mid-side node, at ξ = −1, 1, 0) has its
/// own tangent at each node and weights 1/2, 1/2 and 4/3, so a curved edge is held along its
/// normal at each node, not along its chord's (a straight one of length L gives L/4, L/4 and
/// 2L/3). Both are the one rule, so an end node shared by a linear and a quadratic edge weighs
/// them as the integrals do, as a node shared by a linear and a quadratic face is. Only the
/// directions are kept, so the scale matters only where shares of different edges are summed at
/// a node. Any other count is read as its first two nodes.
fn edge_node_shares(xs: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let turn = |t: [f64; 3], w: f64| [w * t[1], -w * t[0], 0.0];
    match xs {
        [a, b, m] => {
            let at = |wa: f64, wb: f64, wm: f64| [0, 1, 2].map(|k| wa * a[k] + wb * b[k] + wm * m[k]);
            vec![turn(at(-1.5, -0.5, 2.0), 0.5), turn(at(0.5, 1.5, -2.0), 0.5), turn(at(-0.5, 0.5, 0.0), 4.0 / 3.0)]
        }
        [a, b, ..] => {
            let t = [0, 1, 2].map(|k| 0.5 * (b[k] - a[k]));
            vec![turn(t, 1.0); xs.len()]
        }
        _ => Vec::new(),
    }
}

/// The normals of a frictionless support at the nodes of its set's faces. Each face gives each of
/// its nodes the share ∫ |Nᵢ| n dA (the consistent nodal normal ∫ Nᵢ n dA of a linear face; the
/// magnitude keeps a quadratic face's corner weights, whose integrals vanish, positive); in a 2D
/// model each element edge gives each node its in-plane normal at that node ([`edge_node_shares`]).
/// At each node the shares are grouped by direction ([`grouped_normals`]): faces that meet
/// smoothly are held along their summed normal, each side of a sharp edge or corner along its
/// own, so the set's faces need not face the same way and a set over several faces of a block
/// holds each of them.
fn frictionless_normals(model: &Model, resolved: &Resolved, target: &Target) -> Result<HeldDirections> {
    let name = support_set(target, "frictionless support")?;
    let set = resolved.sets.get(name).ok_or_else(|| Error::NotFound(format!("set `{name}`")))?;
    let mut normals: BTreeMap<u32, Vec<[f64; 3]>> = BTreeMap::new();
    let mut add = |label: u32, share: [f64; 3]| normals.entry(label).or_default().push(share);
    if resolved.planar.is_empty() {
        for face in &set.faces {
            let labels = model.face_nodes(*face).ok_or_else(|| Error::Invalid(format!("a face of set `{name}` has no nodes")))?;
            let xs = labels.iter().map(|l| coordinates(model, name, *l)).collect::<Result<Vec<_>>>()?;
            let mut shares = vec![[0.0; 3]; labels.len()];
            integrate_face(&xs, |shape, nda| {
                for (s, n) in shares.iter_mut().zip(shape) {
                    for k in 0..3 {
                        s[k] += n.abs() * nda[k];
                    }
                }
            })?;
            for (label, share) in labels.iter().zip(shares) {
                add(*label, share);
            }
        }
    } else {
        for edge in resolved.planar_edges(name) {
            let labels = model.edge_nodes(edge).ok_or_else(|| Error::Invalid(format!("an edge of set `{name}` has no nodes")))?;
            let xs = labels.iter().map(|l| coordinates(model, name, *l)).collect::<Result<Vec<_>>>()?;
            for (label, share) in labels.iter().zip(edge_node_shares(&xs)) {
                add(*label, share);
            }
        }
    }
    if normals.is_empty() {
        return Err(Error::Invalid(format!(
            "a frictionless support holds a set's element faces (in a 2D model, its element edges): set `{name}` has none"
        )));
    }
    let mut held = Vec::with_capacity(normals.len());
    for (node, shares) in normals {
        if shares.len() > MAX_FACES_AT_NODE {
            return Err(Error::Invalid(format!(
                "{} faces of set `{name}` meet at node {node}, more than the {MAX_FACES_AT_NODE} a frictionless support takes at one node",
                shares.len()
            )));
        }
        let directions = grouped_normals(&shares);
        if directions.is_empty() {
            return Err(Error::Invalid(format!("the faces of set `{name}` have no normal at node {node} (they have no area there)")));
        }
        held.extend(directions.into_iter().map(|direction| HeldDirection { node, direction, value: 0.0 }));
    }
    Ok(HeldDirections { held, on_axis: Vec::new() })
}

/// The directions of a cylindrical support at its set's nodes, in label order: for node x, with
/// r = (x − o) − ((x − o) · a) a its offset from the axis through o along the unit vector a, the
/// radial direction r / |r|, the axial a and the tangential a × r / |r|.
fn cylindrical_directions(
    model: &Model,
    resolved: &Resolved,
    target: &Target,
    origin: [f64; 3],
    axis: [f64; 3],
    components: [Option<f64>; 3],
) -> Result<HeldDirections> {
    let name = support_set(target, "cylindrical support")?;
    let a = unit(axis).ok_or_else(|| Error::Invalid(format!("the cylindrical support's axis must be a finite, non-zero vector, got {axis:?}")))?;
    let [radial, axial, tangential] = components;
    let mut offsets = Vec::new();
    for &node in resolved.target_nodes(target) {
        let x = coordinates(model, name, node)?;
        let d = [x[0] - origin[0], x[1] - origin[1], x[2] - origin[2]];
        let along = dot(d, a);
        offsets.push((node, [d[0] - along * a[0], d[1] - along * a[1], d[2] - along * a[2]]));
    }
    let largest = offsets.iter().fold(0.0f64, |m, (_, r)| m.max(dot(*r, *r).sqrt()));
    let mut out = HeldDirections::default();
    for (node, r) in offsets {
        let radius = dot(r, r).sqrt();
        let outward = (radius > ON_AXIS * largest).then(|| r.map(|c| c / radius));
        if outward.is_none() && (radial.is_some() || tangential.is_some()) {
            out.on_axis.push(node);
        }
        for (value, direction) in [(radial, outward), (axial, Some(a)), (tangential, outward.map(|e| cross(a, e)))] {
            if let (Some(value), Some(direction)) = (value, direction) {
                out.held.push(HeldDirection { node, direction: snapped(direction), value });
            }
        }
    }
    Ok(out)
}

/// The largest port number: an S-matrix of this many ports is far beyond what a direct factor
/// of the model would hold anyway.
pub const MAX_PORTS: u32 = 64;

/// The model's number of the temperature degree of freedom (the deck formats' convention).
pub const TEMPERATURE_DOF: u8 = 11;

/// The model's number of the 2D magnetic vector potential \(A_z\) (docs/rfc/0004-magnetostatics.md).
pub const MAGNETIC_POTENTIAL_DOF: u8 = 12;

impl BoundaryCondition {
    pub fn target(&self) -> &Target {
        match self {
            BoundaryCondition::Fixed { target }
            | BoundaryCondition::Displacement { target, .. }
            | BoundaryCondition::Symmetry { target, .. }
            | BoundaryCondition::Temperature { target, .. }
            | BoundaryCondition::MagneticPotential { target, .. }
            | BoundaryCondition::PerfectConductor { target }
            | BoundaryCondition::Conductor { target, .. }
            | BoundaryCondition::WaveguidePort { target, .. }
            | BoundaryCondition::Frictionless { target }
            | BoundaryCondition::Cylindrical { target, .. }
            | BoundaryCondition::Absorbing { target }
            | BoundaryCondition::MatchedLayer { target, .. } => target,
        }
    }

    /// The constrained structural degrees of freedom (1–6); none for a temperature, and none for a
    /// frictionless or cylindrical support, which holds directions of its own
    /// ([`BoundaryCondition::held_directions`]).
    pub fn dofs(&self) -> Dofs {
        match self {
            BoundaryCondition::Temperature { .. }
            | BoundaryCondition::MagneticPotential { .. }
            | BoundaryCondition::PerfectConductor { .. }
            | BoundaryCondition::Conductor { .. }
            | BoundaryCondition::WaveguidePort { .. }
            | BoundaryCondition::Frictionless { .. }
            | BoundaryCondition::Cylindrical { .. }
            | BoundaryCondition::Absorbing { .. }
            | BoundaryCondition::MatchedLayer { .. } => Dofs::none(),
            BoundaryCondition::Fixed { .. } => Dofs::all(),
            BoundaryCondition::Displacement { values, .. } => {
                Dofs(values.iter().enumerate().filter(|(_, v)| v.is_some()).fold(0, |m, (i, _)| m | (1 << i)))
            }
            BoundaryCondition::Symmetry { plane, .. } => plane.dofs(),
        }
    }

    /// Whether it drives the model on its own, as a load does: a non-zero prescribed
    /// displacement (a cylindrical support's too) or a non-zero prescribed temperature (a support
    /// only holds).
    pub fn drives(&self) -> bool {
        match self {
            BoundaryCondition::Displacement { values, .. } => values.iter().flatten().any(|v| *v != 0.0),
            BoundaryCondition::Cylindrical { radial, axial, tangential, .. } => [radial, axial, tangential].into_iter().flatten().any(|v| *v != 0.0),
            BoundaryCondition::Temperature { value, .. } | BoundaryCondition::MagneticPotential { value, .. } => *value != 0.0,
            BoundaryCondition::Fixed { .. }
            | BoundaryCondition::Frictionless { .. }
            | BoundaryCondition::Symmetry { .. }
            | BoundaryCondition::PerfectConductor { .. }
            | BoundaryCondition::Conductor { .. }
            | BoundaryCondition::WaveguidePort { .. }
            | BoundaryCondition::Absorbing { .. }
            | BoundaryCondition::MatchedLayer { .. } => false,
        }
    }

    /// Whether it prescribes temperatures (rather than motion).
    pub fn is_thermal(&self) -> bool {
        matches!(self, BoundaryCondition::Temperature { .. })
    }

    /// Whether it holds translations along directions of its own at each node (a frictionless or
    /// cylindrical support) rather than global degrees of freedom.
    pub fn holds_directions(&self) -> bool {
        matches!(self, BoundaryCondition::Frictionless { .. } | BoundaryCondition::Cylindrical { .. })
    }

    /// The translations a frictionless or cylindrical support holds, node by node (empty for every
    /// other boundary condition): a frictionless support's normals at each node of its set's faces
    /// (one per group of faces meeting smoothly there),
    /// a cylindrical support's radial, axial and tangential directions at each node of its set
    /// that it holds, with their values. Built from the mesh as it is, so it follows a remesh.
    pub fn held_directions(&self, model: &Model, resolved: &Resolved) -> Result<HeldDirections> {
        match self {
            BoundaryCondition::Frictionless { target } => frictionless_normals(model, resolved, target),
            BoundaryCondition::Cylindrical { target, origin, axis, radial, axial, tangential } => {
                cylindrical_directions(model, resolved, target, *origin, *axis, [*radial, *axial, *tangential])
            }
            _ => Ok(HeldDirections::default()),
        }
    }

    /// Whether it holds the electric field (rather than motion or temperature).
    pub fn is_electromagnetic(&self) -> bool {
        matches!(
            self,
            BoundaryCondition::PerfectConductor { .. }
                | BoundaryCondition::Conductor { .. }
                | BoundaryCondition::WaveguidePort { .. }
                | BoundaryCondition::Absorbing { .. }
                | BoundaryCondition::MatchedLayer { .. }
        )
    }

    /// What an electromagnetic boundary condition is, for messages; `None` for the others.
    pub fn em_kind(&self) -> Option<&'static str> {
        Some(match self {
            BoundaryCondition::PerfectConductor { .. } => "perfect conductor",
            BoundaryCondition::Conductor { .. } => "conductor",
            BoundaryCondition::WaveguidePort { .. } => "waveguide port",
            BoundaryCondition::Absorbing { .. } => "absorbing boundary",
            BoundaryCondition::MatchedLayer { .. } => "matched layer",
            _ => return None,
        })
    }

    /// Whether it prescribes the magnetic vector potential (rather than motion, temperature or E).
    pub fn is_magnetostatic(&self) -> bool {
        matches!(self, BoundaryCondition::MagneticPotential { .. })
    }

    /// The prescribed value of a constrained degree of freedom (1–6, or [`TEMPERATURE_DOF`]);
    /// `None` when it is free.
    pub fn value(&self, dof: u8) -> Option<f64> {
        match self {
            BoundaryCondition::Temperature { value, .. } => (dof == TEMPERATURE_DOF).then_some(*value),
            BoundaryCondition::MagneticPotential { value, .. } => (dof == MAGNETIC_POTENTIAL_DOF).then_some(*value),
            BoundaryCondition::PerfectConductor { .. }
            | BoundaryCondition::Conductor { .. }
            | BoundaryCondition::WaveguidePort { .. }
            | BoundaryCondition::Absorbing { .. }
            | BoundaryCondition::MatchedLayer { .. } => None,
            // Their directions are not global degrees of freedom.
            BoundaryCondition::Frictionless { .. } | BoundaryCondition::Cylindrical { .. } => None,
            BoundaryCondition::Displacement { values, .. } => values.get(usize::from(dof).checked_sub(1)?).copied().flatten(),
            _ => self.dofs().contains(dof).then_some(0.0),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if let (Some(kind), Target::ReferencePoint(r)) = (self.em_kind(), self.target()) {
            let of = if matches!(self, BoundaryCondition::MatchedLayer { .. }) { "elements" } else { "faces" };
            return Err(Error::Invalid(format!("a {kind} is a set of {of}, not a reference point (`{r}`)")));
        }
        if let BoundaryCondition::MatchedLayer { reflection, .. } = self
            && !(*reflection > 0.0 && *reflection < 1.0)
        {
            return Err(Error::Invalid(format!("a matched layer's reflection lies between 0 and 1 (1e-6 is −120 dB), got {reflection}")));
        }
        if let BoundaryCondition::WaveguidePort { port, .. } = self
            && !(1..=MAX_PORTS).contains(port)
        {
            return Err(Error::Invalid(format!("ports are numbered 1 to {MAX_PORTS}, got {port}")));
        }
        if let BoundaryCondition::Conductor { conductivity, permeability, .. } = self {
            crate::positive("conductivity", *conductivity)?;
            crate::Electromagnetic { permittivity: 1.0, permeability: *permeability, magnetization: [0.0, 0.0] }.validate()?;
        }
        if let BoundaryCondition::Symmetry { plane, .. } = self {
            plane.validate()?;
        }
        if let BoundaryCondition::Frictionless { target } = self {
            support_set(target, "frictionless support")?;
        }
        if let BoundaryCondition::Cylindrical { target, origin, axis, radial, axial, tangential } = self {
            support_set(target, "cylindrical support")?;
            crate::check_coordinates(origin).map_err(|e| Error::Invalid(format!("the cylindrical support's axis point: {e}")))?;
            if unit(*axis).is_none() {
                return Err(Error::Invalid(format!("the cylindrical support's axis must be a finite, non-zero vector, got {axis:?}")));
            }
            for (what, v) in [("radial", radial), ("axial", axial), ("tangential", tangential)] {
                if let Some(v) = v {
                    finite(&format!("the {what} displacement"), *v)?;
                }
            }
            if radial.is_none() && axial.is_none() && tangential.is_none() {
                return Err(Error::Invalid("a cylindrical support needs at least one of `radial`, `axial` and `tangential`".into()));
            }
        }
        if let BoundaryCondition::Temperature { target, value } = self {
            finite("temperature", *value)?;
            if let Target::ReferencePoint(r) = target {
                return Err(Error::Invalid(format!("reference points have no temperature (`{r}`); prescribe it on a set")));
            }
        }
        if let BoundaryCondition::MagneticPotential { target, value } = self {
            finite("magnetic potential", *value)?;
            if let Target::ReferencePoint(r) = target {
                return Err(Error::Invalid(format!("reference points have no magnetic potential (`{r}`); prescribe it on a set")));
            }
        }
        if let BoundaryCondition::Displacement { values, .. } = self {
            for (i, v) in values.iter().enumerate() {
                if let Some(v) = v {
                    finite(&format!("degree of freedom {}", i + 1), *v)?;
                }
            }
            if values.iter().all(Option::is_none) {
                return Err(Error::Invalid("a displacement boundary condition needs at least one value".into()));
            }
        }
        Ok(())
    }
}

impl Model {
    pub fn boundary_conditions(&self) -> &BTreeMap<String, BoundaryCondition> {
        &self.boundary_conditions
    }

    pub fn boundary_condition(&self, name: &str) -> Option<&BoundaryCondition> {
        self.boundary_conditions.get(name)
    }

    fn check_bc(&self, name: &str, bc: &BoundaryCondition) -> Result<()> {
        bc.validate().map_err(|e| context("boundary condition", name, e))?;
        bc.target().check_exists(self).map_err(|e| context("boundary condition", name, e))
    }

    pub fn add_boundary_condition(&mut self, name: &str, bc: BoundaryCondition) -> Result<()> {
        self.check_bc(name, &bc)?;
        insert_new(&mut self.boundary_conditions, "boundary condition", name, bc)
    }

    pub fn replace_boundary_condition(&mut self, name: &str, bc: BoundaryCondition) -> Result<()> {
        self.check_bc(name, &bc)?;
        if let Some(a) = self.boundary_condition_amplitudes.get(name)
            && !bc.takes_amplitude()
        {
            return Err(Error::Invalid(format!(
                "boundary condition `{name}` follows amplitude `{a}`, which only a prescribed displacement or temperature takes: remove the amplitude first"
            )));
        }
        replace_existing(&mut self.boundary_conditions, "boundary condition", name, bc)
    }

    /// The steps that list a boundary condition, as `step \`name\`` strings.
    pub fn boundary_condition_users(&self, name: &str) -> Vec<String> {
        self.steps.iter().filter(|s| s.boundary_conditions.contains(name)).map(|s| format!("step `{}`", s.name)).collect()
    }

    /// Remove a boundary condition that no step lists (and the amplitude it follows, if any,
    /// lets go of it).
    pub fn remove_boundary_condition(&mut self, name: &str) -> Result<()> {
        not_in_use("boundary condition", name, self.boundary_condition_users(name))?;
        remove_existing(&mut self.boundary_conditions, "boundary condition", name)?;
        self.boundary_condition_amplitudes.remove(name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dofs_and_values() {
        let d: Dofs = serde_json::from_value(serde_json::json!([3, 1, 1])).unwrap();
        assert_eq!(d.list(), vec![1, 3]);
        assert_eq!(serde_json::to_value(d).unwrap(), serde_json::json!([1, 3]));
        assert!(serde_json::from_value::<Dofs>(serde_json::json!([0])).is_err());
        assert!(serde_json::from_value::<Dofs>(serde_json::json!([7])).is_err());
        assert_eq!(Symmetry::X.dofs().list(), vec![1, 5, 6]);
        assert_eq!(Symmetry::Y.dofs().list(), vec![2, 4, 6]);
        assert_eq!(Symmetry::Z.dofs().list(), vec![3, 4, 5]);

        let t = Target::Set("s".into());
        let bc = BoundaryCondition::Displacement { target: t.clone(), values: [Some(0.0), None, Some(1.5), None, None, None] };
        assert_eq!(bc.dofs().list(), vec![1, 3]);
        assert_eq!((bc.value(1), bc.value(2), bc.value(3), bc.value(0), bc.value(9)), (Some(0.0), None, Some(1.5), None, None));
        assert_eq!(BoundaryCondition::Fixed { target: t.clone() }.value(6), Some(0.0));
        assert!(BoundaryCondition::Displacement { target: t.clone(), values: [None; 6] }.validate().is_err());
        assert!(BoundaryCondition::Displacement { target: t, values: [Some(f64::NAN), None, None, None, None, None] }.validate().is_err());
        let hot = BoundaryCondition::Temperature { target: Target::Set("s".into()), value: 80.0 };
        assert_eq!((hot.value(TEMPERATURE_DOF), hot.value(1), hot.dofs().list()), (Some(80.0), None, vec![]));
        assert!(hot.is_thermal());
        assert!(BoundaryCondition::Temperature { target: Target::Set("s".into()), value: f64::INFINITY }.validate().is_err());
        assert!(BoundaryCondition::Temperature { target: Target::ReferencePoint("RP".into()), value: 1.0 }.validate().is_err());
        let json = serde_json::json!({"type": "symmetry", "target": {"reference_point": "RP"}, "plane": "z"});
        let parsed: BoundaryCondition = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), json);
    }

    #[test]
    fn inclined_symmetry_planes() {
        let tilt = Symmetry::from_normal([1.0, 1.0, 0.0]).unwrap();
        let h = 1.0 / 2f64.sqrt();
        assert_eq!(tilt, Symmetry::Normal([h, h, 0.0]));
        assert_eq!((tilt.axis(), tilt.dofs(), tilt.inclined()), (None, Dofs::none(), Some([h, h, 0.0])));
        assert_eq!(Symmetry::from_normal([0.0, -2.0, 0.0]), Some(Symmetry::Y));
        assert_eq!(Symmetry::Normal([0.0, 0.0, 3.0]).dofs(), Symmetry::Z.dofs());
        assert_eq!(Symmetry::Normal([0.0, 0.0, 3.0]).inclined(), None);
        for bad in [[0.0; 3], [f64::NAN, 1.0, 0.0], [f64::INFINITY, 0.0, 0.0]] {
            assert_eq!(Symmetry::from_normal(bad), None);
            let bc = BoundaryCondition::Symmetry { target: Target::Set("s".into()), plane: Symmetry::Normal(bad) };
            assert!(bc.validate().is_err(), "{bad:?}");
        }
        // The tiniest and the largest finite normals still give a unit one.
        assert_eq!(Symmetry::from_normal([1e-300, 1e-300, 0.0]), Some(Symmetry::Normal([h, h, 0.0])));
        assert_eq!(Symmetry::from_normal([f64::MAX, f64::MAX, 0.0]), Some(Symmetry::Normal([h, h, 0.0])));
        for plane in [tilt, Symmetry::X, Symmetry::Normal([0.3, -2.0, 7.0])] {
            let n = plane.unit_normal().unwrap();
            let [a, b] = plane.in_plane().unwrap();
            let dot = |u: [f64; 3], v: [f64; 3]| (0..3).map(|k| u[k] * v[k]).sum::<f64>();
            for (u, v, want) in [(a, a, 1.0), (b, b, 1.0), (a, b, 0.0), (a, n, 0.0), (b, n, 0.0)] {
                assert!((dot(u, v) - want).abs() < 1e-15, "{plane:?}");
            }
        }
        let json = serde_json::json!({"type": "symmetry", "target": {"set": "s"}, "plane": {"normal": [1.0, 1.0, 0.0]}});
        let parsed: BoundaryCondition = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(parsed, BoundaryCondition::Symmetry { target: Target::Set("s".into()), plane: Symmetry::Normal([1.0, 1.0, 0.0]) });
        assert_eq!(serde_json::to_value(&parsed).unwrap(), json);
    }

    fn cylindrical(radial: Option<f64>, axial: Option<f64>, tangential: Option<f64>) -> BoundaryCondition {
        BoundaryCondition::Cylindrical { target: Target::Set("s".into()), origin: [0.0; 3], axis: [0.0, 0.0, 2.0], radial, axial, tangential }
    }

    /// The new supports' JSON: a component left free is not written, and a file without one
    /// reads as free; they hold no global degree of freedom and are checked on their own.
    #[test]
    fn frictionless_and_cylindrical_supports_read_write_and_check() {
        let json = serde_json::json!({"type": "frictionless", "target": {"set": "s"}});
        let parsed: BoundaryCondition = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(parsed, BoundaryCondition::Frictionless { target: Target::Set("s".into()) });
        assert_eq!(serde_json::to_value(&parsed).unwrap(), json);
        assert!(parsed.holds_directions() && !parsed.drives() && parsed.dofs().is_empty() && parsed.value(1).is_none());

        let json =
            serde_json::json!({"type": "cylindrical", "target": {"set": "s"}, "origin": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 2.0], "radial": 0.0});
        let parsed: BoundaryCondition = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(parsed, cylindrical(Some(0.0), None, None));
        assert_eq!(serde_json::to_value(&parsed).unwrap(), json, "free components are left out");
        assert!(parsed.holds_directions() && !parsed.drives() && parsed.dofs().is_empty() && parsed.value(1).is_none());
        assert!(cylindrical(None, Some(1e-3), None).drives());
        assert!(parsed.validate().is_ok());
        // An unknown component is refused, as every boundary condition's unknown field is.
        let typo = serde_json::json!({"type": "cylindrical", "target": {"set": "s"}, "origin": [0, 0, 0], "axis": [0, 0, 1], "radail": 0});
        assert!(serde_json::from_value::<BoundaryCondition>(typo).is_err());

        let bad = [
            BoundaryCondition::Frictionless { target: Target::ReferencePoint("RP".into()) },
            BoundaryCondition::Cylindrical {
                target: Target::ReferencePoint("RP".into()),
                origin: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                radial: Some(0.0),
                axial: None,
                tangential: None,
            },
            cylindrical(None, None, None),
            cylindrical(Some(f64::NAN), None, None),
            cylindrical(None, None, Some(f64::INFINITY)),
            BoundaryCondition::Cylindrical {
                target: Target::Set("s".into()),
                origin: [0.0; 3],
                axis: [0.0; 3],
                radial: Some(0.0),
                axial: None,
                tangential: None,
            },
            BoundaryCondition::Cylindrical {
                target: Target::Set("s".into()),
                origin: [f64::NAN, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                radial: Some(0.0),
                axial: None,
                tangential: None,
            },
            BoundaryCondition::Cylindrical {
                target: Target::Set("s".into()),
                origin: [0.0; 3],
                axis: [f64::INFINITY, 0.0, 1.0],
                radial: Some(0.0),
                axial: None,
                tangential: None,
            },
        ];
        for bc in bad {
            assert!(bc.validate().is_err(), "{bc:?}");
        }
    }

    /// Two triangles meeting at a ridge along Y at z = 1, sloping down to x = ±1 at z = 0: their
    /// normals (±1, 0, 1)/√2 are 90° apart, so the ridge nodes are held along both (not along
    /// their average (0, 0, 1), which left the ridge free to slide along (1, 0, ±1)), the eaves
    /// along their own triangle's, each with its canonical sign (+x). A cylindrical support about Z holds node by node along its
    /// own radial, axial and tangential directions, and skips a node on the axis radially.
    #[test]
    fn held_directions_follow_the_faces_and_the_axis() {
        let mut m = Model::default();
        for (label, xyz) in [(1, [0.0, 0.0, 1.0]), (2, [0.0, 1.0, 1.0]), (3, [1.0, 0.0, 0.0]), (4, [-1.0, 0.0, 0.0])] {
            m.set_node(label, xyz).unwrap();
        }
        m.set_element(1, crate::ElementKind::Tri3, vec![1, 3, 2]).unwrap();
        m.set_element(2, crate::ElementKind::Tri3, vec![1, 2, 4]).unwrap();
        let faces = vec![crate::ElementFace { element: 1, face: 1 }, crate::ElementFace { element: 2, face: 1 }];
        m.add_set("roof", crate::Set { faces, ..crate::Set::default() }).unwrap();
        m.add_set("pts", crate::Set { nodes: vec![1, 3, 4], ..crate::Set::default() }).unwrap();
        let resolved = Resolved {
            sets: [("roof".to_string(), m.resolve_set("roof").unwrap()), ("pts".to_string(), m.resolve_set("pts").unwrap())].into(),
            ..Resolved::default()
        };
        let roof = BoundaryCondition::Frictionless { target: Target::Set("roof".into()) };
        let held = roof.held_directions(&m, &resolved).unwrap();
        let h = 1.0 / 2f64.sqrt();
        let (east, west) = ([h, 0.0, h], [h, 0.0, -h]);
        let want: [(u32, &[[f64; 3]]); 4] = [(1, &[east, west]), (2, &[east, west]), (3, &[east]), (4, &[west])];
        assert_eq!(held.held.len(), 6);
        for (node, directions) in want {
            let got: Vec<&HeldDirection> = held.held.iter().filter(|d| d.node == node).collect();
            assert_eq!(got.len(), directions.len(), "node {node}");
            for n in directions {
                let close = |d: &&HeldDirection| d.value == 0.0 && (0..3).all(|k| (d.direction[k] - n[k]).abs() < 1e-15);
                assert!(got.iter().any(close), "node {node}: {n:?} not in {got:?}");
            }
        }
        assert!(held.on_axis.is_empty());
        // A set without faces cannot be held along its normal.
        let pts = BoundaryCondition::Frictionless { target: Target::Set("pts".into()) };
        assert!(pts.held_directions(&m, &resolved).is_err());

        // About the Z axis through (0, 0, 0): node 1 (0, 0, 1) is on it; node 3 (1, 0, 0) has
        // radial X and tangential Y; node 4 (−1, 0, 0) radial −X and tangential −Y.
        let support = BoundaryCondition::Cylindrical {
            target: Target::Set("pts".into()),
            origin: [0.0; 3],
            axis: [0.0, 0.0, 5.0],
            radial: Some(2e-3),
            axial: Some(0.0),
            tangential: Some(0.0),
        };
        let held = support.held_directions(&m, &resolved).unwrap();
        assert_eq!(held.on_axis, vec![1]);
        let got: Vec<(u32, [f64; 3], f64)> = held.held.iter().map(|d| (d.node, d.direction, d.value)).collect();
        assert_eq!(
            got,
            vec![
                (1, [0.0, 0.0, 1.0], 0.0),
                (3, [1.0, 0.0, 0.0], 2e-3),
                (3, [0.0, 0.0, 1.0], 0.0),
                (3, [0.0, 1.0, 0.0], 0.0),
                (4, [-1.0, 0.0, 0.0], 2e-3),
                (4, [0.0, 0.0, 1.0], 0.0),
                (4, [0.0, -1.0, 0.0], 0.0),
            ]
        );
        // Every other boundary condition holds no direction of its own.
        assert_eq!(BoundaryCondition::Fixed { target: Target::Set("pts".into()) }.held_directions(&m, &resolved).unwrap(), HeldDirections::default());
    }

    /// The directions of a frictionless support's set at one node, by label.
    fn held_at(held: &HeldDirections, node: u32) -> Vec<[f64; 3]> {
        held.held.iter().filter(|d| d.node == node).map(|d| d.direction).collect()
    }

    /// A model's sets resolved, as the check resolves them; `planar` makes it a 2D model.
    fn resolved(m: &Model, names: &[&str], planar: BTreeMap<u32, crate::Extent>) -> Resolved {
        let sets = names.iter().map(|n| (n.to_string(), m.resolve_set(n).unwrap())).collect();
        Resolved { sets, planar, ..Resolved::default() }
    }

    /// The grouping of the face normals at a node, against what each case must hold: one direction
    /// on a flat or smooth surface (the shares summed: n₁ and n₂ 10° apart give their bisector, at
    /// 5°), two on an edge sharper than 30° (90°, and 45°, a chamfer), three at a corner, none
    /// without area. The result is the same, bit for bit, in any order of the faces and whichever
    /// way each faces: the exact 90° ridge of (±1, 0, 1), where the sign of the sum used to decide.
    #[test]
    fn face_normals_are_grouped_by_direction_whatever_their_order_and_sign() {
        let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        let scaled = |v: [f64; 3], f: f64| v.map(|c| c * f);
        // Flat: the faces of either side of a wall do not cancel.
        assert_eq!(grouped_normals(&[scaled(z, 2.0), scaled(z, -3.0), z]), vec![z]);
        assert_eq!(grouped_normals(&[[0.0; 3], scaled(z, -1.0)]), vec![z]);
        assert!(grouped_normals(&[[0.0; 3]]).is_empty());
        // A corner: three directions, in the canonical order.
        let corner = vec![z, y, x];
        for shares in [[scaled(x, 2.0), y, scaled(z, -3.0)], [scaled(z, 3.0), scaled(x, -2.0), y], [y, scaled(z, -3.0), scaled(x, 2.0)]] {
            assert_eq!(grouped_normals(&shares), corner);
        }
        // The exact 90° ridge, in every order and sign: both normals, (1, 0, −1)/√2 and
        // (1, 0, 1)/√2 with their canonical sign.
        let (a, b) = ([0.25, 0.0, 0.25], [-0.5, 0.0, 0.5]);
        let ridge = grouped_normals(&[a, b]);
        assert_eq!(ridge.len(), 2);
        let h = 1.0 / 2f64.sqrt();
        assert!((0..3).all(|k| (ridge[0][k] - [h, 0.0, -h][k]).abs() < 1e-15 && (ridge[1][k] - [h, 0.0, h][k]).abs() < 1e-15), "{ridge:?}");
        let flip = |v: [f64; 3]| v.map(|c| -c);
        for shares in [[b, a], [flip(a), b], [b, flip(a)], [a, flip(b)], [flip(b), flip(a)]] {
            assert_eq!(grouped_normals(&shares), ridge, "{shares:?}");
        }
        // Smooth, 10° apart: one direction, the bisector at 5°.
        let (c10, s10) = (libm::cos(10f64.to_radians()), libm::sin(10f64.to_radians()));
        let smooth = grouped_normals(&[x, [c10, s10, 0.0]]);
        let (c5, s5) = (libm::cos(5f64.to_radians()), libm::sin(5f64.to_radians()));
        assert_eq!(smooth.len(), 1);
        assert!((smooth[0][0] - c5).abs() < 1e-15 && (smooth[0][1] - s5).abs() < 1e-15 && smooth[0][2] == 0.0, "{smooth:?}");
        // A 45° chamfer's edge is sharp: both faces held.
        assert_eq!(grouped_normals(&[x, [h, h, 0.0]]).len(), 2);
    }

    /// A quadratic hex20 unit cube (eight-node faces, whose corner weights ∫ Nᵢ dA are negative)
    /// with a frictionless support on all six faces: every node of the cube's faces is held along
    /// each face it lies on, exactly along the axes: 3 directions at the 8 corners (fully held in
    /// translation), 2 at the 12 mid-edge nodes. On the top face alone, its 8 nodes are held along
    /// Z only. The faces listed in reverse give the same rows.
    #[test]
    fn a_frictionless_block_is_held_along_both_faces_of_an_edge_and_all_three_at_a_corner() {
        let mut m = Model::default();
        let corners =
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]];
        let edges = [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)];
        let mut xyz: Vec<[f64; 3]> = corners.to_vec();
        for (i, j) in edges {
            let (p, q): ([f64; 3], [f64; 3]) = (corners[i], corners[j]);
            xyz.push([0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1]), 0.5 * (p[2] + q[2])]);
        }
        for (i, p) in xyz.iter().enumerate() {
            m.set_node(i as u32 + 1, *p).unwrap();
        }
        m.set_element(1, crate::ElementKind::Hex20, (1..=20).collect()).unwrap();
        let faces: Vec<crate::ElementFace> = (1..=6).map(|face| crate::ElementFace { element: 1, face }).collect();
        let reversed: Vec<crate::ElementFace> = faces.iter().rev().copied().collect();
        m.add_set("all", crate::Set { faces, ..crate::Set::default() }).unwrap();
        m.add_set("reversed", crate::Set { faces: reversed, ..crate::Set::default() }).unwrap();
        m.add_set("top", crate::Set { faces: vec![crate::ElementFace { element: 1, face: 2 }], ..crate::Set::default() }).unwrap();
        let r = resolved(&m, &["all", "reversed", "top"], BTreeMap::new());
        let support = |name: &str| BoundaryCondition::Frictionless { target: Target::Set(name.into()) }.held_directions(&m, &r).unwrap();
        let all = support("all");
        assert_eq!(all, support("reversed"));
        // Along e_k for every axis k the node lies on a face of (x_k = 0 or 1), in canonical order
        // (Z, Y, X).
        for (i, p) in xyz.iter().enumerate() {
            let want: Vec<[f64; 3]> =
                (0..3).rev().filter(|&k| p[k] == 0.0 || p[k] == 1.0).map(|k| [0, 1, 2].map(|j| if j == k { 1.0 } else { 0.0 })).collect();
            assert_eq!(want.len(), if i < 8 { 3 } else { 2 });
            assert_eq!(held_at(&all, i as u32 + 1), want, "node {}", i + 1);
        }
        assert_eq!(all.held.len(), 8 * 3 + 12 * 2);
        let top = support("top");
        assert_eq!(top.held.len(), 8);
        assert!(top.held.iter().all(|d| d.direction == [0.0, 0.0, 1.0] && xyz[d.node as usize - 1][2] == 1.0), "{top:?}");
    }

    /// A cylinder of radius 1 about Z, one row of shell faces round it. Finely faceted, every node
    /// is held along one direction, its own radial one (to round-off): eight-node faces whose
    /// mid-side nodes lie on the circle (curved quadratic faces, 24 round, 15° each), and flat
    /// four-node faces 22.5° apart (16 round). Coarsely faceted, 8 round, the faces meet at 45°,
    /// a sharp edge: each node is held along both faces' normals, at its azimuth ± 22.5°.
    #[test]
    fn a_faceted_cylinder_is_held_radially_and_a_coarse_one_along_each_facet() {
        fn ring(n: u32, quadratic: bool) -> (Model, BTreeMap<u32, f64>) {
            let mut m = Model::default();
            let mut azimuth = BTreeMap::new();
            let step = 2.0 * std::f64::consts::PI / f64::from(n);
            let mut node = |m: &mut Model, label: u32, t: f64, z: f64| {
                m.set_node(label, [libm::cos(t), libm::sin(t), z]).unwrap();
                azimuth.insert(label, t);
            };
            // Bottom and top corners, then (quadratic) the bottom and top arcs' mid-side nodes and
            // the vertical edges'.
            for i in 0..n {
                let t = step * f64::from(i);
                node(&mut m, i + 1, t, 0.0);
                node(&mut m, n + i + 1, t, 1.0);
                if quadratic {
                    node(&mut m, 2 * n + i + 1, t + 0.5 * step, 0.0);
                    node(&mut m, 3 * n + i + 1, t + 0.5 * step, 1.0);
                    node(&mut m, 4 * n + i + 1, t, 0.5);
                }
            }
            let mut faces = Vec::new();
            for i in 0..n {
                let j = (i + 1) % n;
                let (kind, nodes) = if quadratic {
                    (crate::ElementKind::Quad8, vec![i + 1, j + 1, n + j + 1, n + i + 1, 2 * n + i + 1, 4 * n + j + 1, 3 * n + i + 1, 4 * n + i + 1])
                } else {
                    (crate::ElementKind::Quad4, vec![i + 1, j + 1, n + j + 1, n + i + 1])
                };
                m.set_element(i + 1, kind, nodes).unwrap();
                faces.push(crate::ElementFace { element: i + 1, face: 1 });
            }
            m.add_set("wall", crate::Set { faces, ..crate::Set::default() }).unwrap();
            (m, azimuth)
        }
        // How far a direction is from the line at azimuth t: the sine between them.
        let off = |d: [f64; 3], t: f64| (d[0] * libm::sin(t) - d[1] * libm::cos(t)).abs();
        for (n, quadratic) in [(24, true), (16, false), (8, false)] {
            let (m, azimuth) = ring(n, quadratic);
            let r = resolved(&m, &["wall"], BTreeMap::new());
            let held = BoundaryCondition::Frictionless { target: Target::Set("wall".into()) }.held_directions(&m, &r).unwrap();
            let half = std::f64::consts::PI / f64::from(n);
            for (&label, &t) in &azimuth {
                let got = held_at(&held, label);
                if n == 8 {
                    assert_eq!(got.len(), 2, "n = {n}, node {label}: {got:?}");
                    for t in [t - half, t + half] {
                        assert!(got.iter().any(|d| off(*d, t) < 1e-13 && d[2] == 0.0), "n = {n}, node {label}: {got:?}");
                    }
                } else {
                    assert_eq!(got.len(), 1, "n = {n}, node {label}: {got:?}");
                    assert!(off(got[0], t) < 1e-13 && got[0][2] == 0.0, "n = {n}, node {label}: {got:?}");
                }
            }
        }
    }

    /// In a 2D model (plane or axisymmetric) the support holds element edges: two quad4 squares
    /// side by side, [0, 2] × [0, 1]. On the bottom edges every node is held along Y; on the whole
    /// outline the four corners are held along X and Y (fully held in the plane), the two mid
    /// nodes along the one edge they lie on. A ring of quad8 between r = 1 and 2, 32 round, held
    /// on its curved inner edges: every inner node (corner and mid-side) along its own radial
    /// direction, to round-off.
    #[test]
    fn a_frictionless_support_in_2d_holds_each_edge_and_both_at_a_corner() {
        let edge = |element: u32, edge: u8| crate::ElementEdge { element, edge };
        let mut m = Model::default();
        for (label, xyz) in
            [(1, [0.0, 0.0, 0.0]), (2, [1.0, 0.0, 0.0]), (3, [2.0, 0.0, 0.0]), (4, [0.0, 1.0, 0.0]), (5, [1.0, 1.0, 0.0]), (6, [2.0, 1.0, 0.0])]
        {
            m.set_node(label, xyz).unwrap();
        }
        m.set_element(1, crate::ElementKind::Quad4, vec![1, 2, 5, 4]).unwrap();
        m.set_element(2, crate::ElementKind::Quad4, vec![2, 3, 6, 5]).unwrap();
        m.add_set("bottom", crate::Set { edges: vec![edge(1, 1), edge(2, 1)], ..crate::Set::default() }).unwrap();
        let outline = vec![edge(1, 1), edge(2, 1), edge(2, 2), edge(2, 3), edge(1, 3), edge(1, 4)];
        m.add_set("outline", crate::Set { edges: outline, ..crate::Set::default() }).unwrap();
        let (x, y) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        for extent in [crate::Extent::Thickness(1.0), crate::Extent::Revolved] {
            let r = resolved(&m, &["bottom", "outline"], [(1, extent), (2, extent)].into());
            let support = |name: &str| BoundaryCondition::Frictionless { target: Target::Set(name.into()) }.held_directions(&m, &r).unwrap();
            let bottom = support("bottom");
            assert_eq!(bottom.held.len(), 3, "{extent:?}");
            assert!((1..=3).all(|node| held_at(&bottom, node) == vec![y]), "{extent:?}: {bottom:?}");
            let outline = support("outline");
            for node in [1, 3, 4, 6] {
                assert_eq!(held_at(&outline, node), vec![y, x], "{extent:?}, node {node}");
            }
            for node in [2, 5] {
                assert_eq!(held_at(&outline, node), vec![y], "{extent:?}, node {node}");
            }
        }

        // The ring: inner corners 1..=n, outer n+1..=2n, then the inner arc's, the outer arc's and
        // the radial edges' mid-side nodes; edge 4 of each element runs along the inner arc.
        let n = 32u32;
        let step = 2.0 * std::f64::consts::PI / f64::from(n);
        let at = |r: f64, t: f64| [r * libm::cos(t), r * libm::sin(t), 0.0];
        let mut ring = Model::default();
        let mut inner = BTreeMap::new();
        for i in 0..n {
            let t = step * f64::from(i);
            let tm = t + 0.5 * step;
            ring.set_node(i + 1, at(1.0, t)).unwrap();
            ring.set_node(n + i + 1, at(2.0, t)).unwrap();
            ring.set_node(2 * n + i + 1, at(1.0, tm)).unwrap();
            ring.set_node(3 * n + i + 1, at(2.0, tm)).unwrap();
            ring.set_node(4 * n + i + 1, at(1.5, t)).unwrap();
            inner.insert(i + 1, t);
            inner.insert(2 * n + i + 1, tm);
        }
        let mut edges = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            let nodes = vec![i + 1, n + i + 1, n + j + 1, j + 1, 4 * n + i + 1, 3 * n + i + 1, 4 * n + j + 1, 2 * n + i + 1];
            ring.set_element(i + 1, crate::ElementKind::Quad8, nodes).unwrap();
            edges.push(edge(i + 1, 4));
        }
        ring.add_set("bore", crate::Set { edges, ..crate::Set::default() }).unwrap();
        let planar = (1..=n).map(|e| (e, crate::Extent::Revolved)).collect();
        let r = resolved(&ring, &["bore"], planar);
        let held = BoundaryCondition::Frictionless { target: Target::Set("bore".into()) }.held_directions(&ring, &r).unwrap();
        assert_eq!(held.held.len(), inner.len());
        for (&label, &t) in &inner {
            let got = held_at(&held, label);
            assert_eq!(got.len(), 1, "node {label}: {got:?}");
            let d = got[0];
            assert!((d[0] * libm::sin(t) - d[1] * libm::cos(t)).abs() < 1e-13 && d[2] == 0.0, "node {label}: {d:?}");
        }
    }

    /// A quadratic 2D edge is held along its normal at each node, not along its chord's. One quad8
    /// element, its bottom edge (edge 1: nodes 1, 2 and the mid-side 5) the parabola y = x² on
    /// ξ ∈ [−1, 1] through (−1, 1), (1, 1) and (0, 0), so x(ξ) = (ξ, ξ²) and dx/dξ = (1, 2ξ). The
    /// normal is the tangent turned by −90°, (tᵧ, −tₓ), then given its canonical sign (first
    /// component of size ≥ 1/2 positive): at node 1 (ξ = −1, t = (1, −2)) (−2, −1)/√5 → (2, 1)/√5;
    /// at node 2 (ξ = 1, t = (1, 2)) (2, −1)/√5; at node 5 (ξ = 0, t = (1, 0)) (0, −1) → (0, 1).
    /// The chord (1 → 2, along X) would give (0, 1) at all three, 63.4° from the end normals.
    #[test]
    fn a_frictionless_support_holds_a_quadratic_2d_edge_along_its_normal_at_each_node() {
        let mut m = Model::default();
        for (label, xyz) in [(1, [-1.0, 1.0, 0.0]), (2, [1.0, 1.0, 0.0]), (5, [0.0, 0.0, 0.0]), (3, [1.0, 3.0, 0.0]), (4, [-1.0, 3.0, 0.0])] {
            m.set_node(label, xyz).unwrap();
        }
        for (label, xyz) in [(6, [1.0, 2.0, 0.0]), (7, [0.0, 3.0, 0.0]), (8, [-1.0, 2.0, 0.0])] {
            m.set_node(label, xyz).unwrap();
        }
        m.set_element(1, crate::ElementKind::Quad8, vec![1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        m.add_set("arc", crate::Set { edges: vec![crate::ElementEdge { element: 1, edge: 1 }], ..crate::Set::default() }).unwrap();
        let r = resolved(&m, &["arc"], [(1, crate::Extent::Thickness(1.0))].into());
        let held = BoundaryCondition::Frictionless { target: Target::Set("arc".into()) }.held_directions(&m, &r).unwrap();
        let s5 = 1.0 / 5f64.sqrt();
        for (node, want) in [(1, [2.0 * s5, s5, 0.0]), (2, [2.0 * s5, -s5, 0.0]), (5, [0.0, 1.0, 0.0])] {
            let got = held_at(&held, node);
            assert_eq!(got.len(), 1, "node {node}: {got:?}");
            let d = got[0];
            assert!((0..3).all(|k| (d[k] - want[k]).abs() < 1e-14), "node {node}: {d:?}, want {want:?}");
            // Not the chord's normal, Y.
            if node != 5 {
                assert!(d[0].abs() > 0.8, "node {node}: {d:?}");
            }
        }
    }
}
