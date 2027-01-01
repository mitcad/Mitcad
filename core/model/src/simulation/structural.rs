// SPDX-License-Identifier: MIT
//! Beams and shells in a static study (mitcad#1335 section 12, phase 6;
//! mitcad#3280): a study may model a slender body as a beam and a body of
//! known thickness as a shell, beside its solid bodies, all in one mixed
//! model (`mitcad_fea::structure`).
//!
//! Everything is read from the body's analysis surface, the triangulation
//! the mesher starts from ([`super::mesher::AnalysisBody`]), with no
//! kernel:
//!
//! - **A beam** runs along the body's long axis (the principal axis of its
//!   volume with the largest spread) through its centroid, from end to
//!   end; its section is the body cut across its middle, solved for its
//!   area, second moments, torsion constant and shear centre by the
//!   solver's section solver. A body that is not slender (its length less
//!   than twice its width) or whose middle section falls apart is refused.
//! - **A shell** lies on the body's mid-surface: the faces are paired
//!   (planes facing away from each other the thickness apart, coaxial
//!   cylinders whose radii differ by it), one face of each pair carried
//!   half the distance to its partner; the faces left over must be the
//!   sheet's thin edges. The mid-surface's triangles are refined to the
//!   study's element size and each split into three quadrilaterals (MITC4
//!   shells). A body whose mid-surface cannot be found stays solid, and
//!   the results say why.
//!
//! **Connections:** a member's end within reach of another member (the sum
//! of their sections' half widths and the contact tolerance) is joined to
//! it rigidly, at the other's end or at a node put into it; members that
//! meet at a joint move together, and a member marked pinned turns freely
//! at its ends (its bending moments released). An end at a joint BUILD
//! placed its part with is rigid or pinned as that joint leaves the parts
//! free (mitcad#4809; a sliding one is refused), whatever the mark; the
//! study's bonded contacts between solid bodies are tied as in a solid
//! study. A sheet metal body's shell pairs its faces within its sheet metal
//! model's panels and bends and takes its Sheet Rules' thickness when the
//! idealisation gives none. A member's end on a
//! shell is coupled rigidly to the shell's nodes under its section; on a
//! solid body, its node follows the mean motion of the solid's nodes under
//! its section and spreads its forces over them (a distributing coupling:
//! the solid's face keeps its own shape; rigid only where a support holds
//! the joint itself). A shell's free edge on a solid body is coupled
//! rigidly to the solid's nodes along it.
//!
//! **Supports and loads** name the faces (and a beam's edges) of beam and
//! shell bodies as they do a solid's: a beam's end face holds or loads its
//! end node, a side face the whole member (a force on it is spread along
//! the member); a shell's face holds or loads the mid-surface under it
//! (pressure from either side), its thin edge the nodes along that edge.
//! Besides Fixed and Displacement along the global axes, Frictionless, Pin
//! and Displacement along other axes hold each picked point's directions
//! as combinations of its node's displacement and rotation
//! (`StructuralSupport::Held`); moments, remote and bearing loads are node
//! forces and moments (mitcad#4809).

use std::collections::{HashMap, HashSet};

use mitcad_fea::section::SectionShape;
use mitcad_fea::shell::TRIANGLE_QUADS;
use mitcad_fea::structural_results::{
    DisplayCase, MemberResults, MemberStation, ShellResults, ShellSummary, StructuralResults,
};
use mitcad_fea::{
    BeamElement, Control, Coupling, CouplingTarget, LoadCase, Material, Member, SectionProperties,
    ShellBody, ShellElement, StructuralCase, StructuralLoad, StructuralProblem, StructuralSupport,
    SymTensor,
};
use mitcad_tetmesh::{FaceSurface, Triangulation};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use super::conditions;
use super::mesher::AnalysisBody;
use super::problem::{
    BodyInput, SizedBy, join_bodies, solve_error, solver_settings, static_problem,
};
use super::{Entities, GLOBAL_AXES, LoadSpec, SimulationStudy, StudyKind, SupportSpec};
use crate::ids::BodyUid;

/// The most elements a member may be divided into.
pub const MAX_MEMBER_ELEMENTS: usize = 100;

fn default_elements() -> usize {
    10
}

fn is_default_elements(value: &usize) -> bool {
    *value == default_elements()
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// How a study models one of its bodies instead of as a solid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudyIdealisation {
    pub body: BodyUid,
    #[serde(flatten)]
    pub kind: Idealisation,
}

/// A beam or a shell.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "as", rename_all = "snake_case")]
pub enum Idealisation {
    /// A straight member along the body's long axis.
    Beam {
        /// Whether its ends are pinned (it carries no bending moment into
        /// its joints).
        #[serde(default, skip_serializing_if = "is_false")]
        pinned: bool,
        /// The elements it is divided into.
        #[serde(
            default = "default_elements",
            skip_serializing_if = "is_default_elements"
        )]
        elements: usize,
    },
    /// A shell on the body's mid-surface.
    Shell {
        /// The thickness (mm); 0 or left out: a sheet metal body's own,
        /// its Sheet Rules' (mitcad#4809).
        #[serde(default, skip_serializing_if = "is_zero")]
        thickness: f64,
    },
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// A sheet metal body's mid-surface as its sheet metal model gives it
/// (mitcad#4809), in the study's coordinates: the thickness of its Sheet
/// Rules, each flat panel's plane (a point and the normal) and each bend's
/// axis (a point, the direction) and inner radius. A shell of it pairs only
/// faces on the two sides of one panel or one bend, the thickness apart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetMidSurface {
    pub thickness: f64,
    pub panels: Vec<(Vec3, Vec3)>,
    pub bends: Vec<(Vec3, Vec3, f64)>,
}

/// How a joint of BUILD joins two parts (mitcad#4809), read from its free
/// motions: none (every motion its kind has is driven to a value, as BUILD
/// places parts) rigid, turns only pinned, slides sliding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    Rigid,
    Pinned,
    Sliding,
}

impl Connection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rigid => "rigid",
            Self::Pinned => "pinned",
            Self::Sliding => "sliding",
        }
    }
}

/// A joint of BUILD between two of a study's bodies (mitcad#4809): the
/// body of the part the joint places and the body of the part it places
/// it on (indices into the study's bodies), the joint's name and how it
/// joins them.
#[derive(Clone, Debug, PartialEq)]
pub struct StudyJoint {
    pub bodies: [usize; 2],
    pub joint: String,
    pub connection: Connection,
}

/// What a joint of BUILD joins a beam body to (mitcad#4809): another body
/// the study models as a beam or a shell (its index among the idealised
/// bodies), or a solid one (its index among the solid bodies).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointOther {
    Idealised(usize),
    Solid(usize),
}

/// A joint of BUILD at a beam or shell body (mitcad#4809).
#[derive(Clone, Debug, PartialEq)]
pub struct BodyJoint {
    /// The joint's name.
    pub name: String,
    /// The body it joins this one to.
    pub other: JointOther,
    /// How.
    pub connection: Connection,
}

/// Whether a load acts on solid bodies only: one of a body that turns
/// (mitcad#6074) or flies (mitcad#8144).
fn turns(kind: &LoadSpec) -> bool {
    matches!(
        kind,
        LoadSpec::Rotation { .. } | LoadSpec::Propeller { .. } | LoadSpec::Aircraft { .. }
    )
}

/// Why the study's beams and shells cannot be kept, if they cannot.
pub fn check_idealisations(study: &SimulationStudy) -> Result<(), String> {
    let name = &study.name;
    if study.idealisations.is_empty() {
        return Ok(());
    }
    if study.kind != StudyKind::Static {
        return Err(format!(
            "{name}: beams and shells are for static studies only"
        ));
    }
    if study.convergence.is_some() {
        return Err(format!(
            "{name}: a study with beams or shells has no mesh convergence"
        ));
    }
    // Bonded contacts are kept (mitcad#4809); contacts that open and slide
    // need the contact analysis, which solves solids only.
    if super::bolts::needs_contact_analysis(study) {
        return Err(format!(
            "{name}: a study with beams or shells has no contacts that open and slide, nor bolts"
        ));
    }
    // mitcad#6074.
    if let Some(load) = study.loads.iter().find(|load| turns(&load.kind)) {
        return Err(format!(
            "{name}: load {}: rotation and a propeller's load act on solid bodies only; make no beam or shell in this study",
            load.name
        ));
    }
    for (i, idealisation) in study.idealisations.iter().enumerate() {
        if !study.bodies.iter().any(|b| b.body == idealisation.body) {
            return Err(format!(
                "{name}: a beam or shell is made of a body the study does not analyze"
            ));
        }
        if study.idealisations[..i]
            .iter()
            .any(|other| other.body == idealisation.body)
        {
            return Err(format!(
                "{name}: a body is made a beam or a shell more than once"
            ));
        }
        match idealisation.kind {
            Idealisation::Beam { elements, .. } => {
                if !(1..=MAX_MEMBER_ELEMENTS).contains(&elements) {
                    return Err(format!(
                        "{name}: a beam is divided into 1 to {MAX_MEMBER_ELEMENTS} elements"
                    ));
                }
            }
            Idealisation::Shell { thickness } => {
                // 0: a sheet metal body's own (mitcad#4809).
                if !(thickness.is_finite() && thickness >= 0.0) {
                    return Err(format!("{name}: a shell's thickness must be positive"));
                }
            }
        }
    }
    Ok(())
}

/// The idealisation of a body, if the study has one: the same in every
/// placement the study has the body in (mitcad#3896).
pub fn idealisation_of(study: &SimulationStudy, body: BodyUid) -> Option<Idealisation> {
    study
        .idealisations
        .iter()
        .find(|i| i.body == body)
        .map(|i| i.kind)
}

// ---------------------------------------------------------------------
// Beams from the body's surface.

/// A beam read from a body's surface.
#[derive(Clone, Debug, PartialEq)]
pub struct BeamShape {
    /// Its axis' point (the volume's centroid) and direction.
    pub centre: Vec3,
    pub axis: Vec3,
    /// The distances of its ends from the centre along the axis.
    pub from: f64,
    pub to: f64,
    /// The section's y axis in space (z is axis × y).
    pub section_y: Vec3,
    /// The middle section in (y, z) about the axis.
    pub section: SectionShape,
    /// The largest distance of the body from its axis.
    pub radius: f64,
}

impl BeamShape {
    pub fn start(&self) -> Vec3 {
        v3::add_scaled(self.centre, self.axis, self.from)
    }

    pub fn end(&self) -> Vec3 {
        v3::add_scaled(self.centre, self.axis, self.to)
    }

    fn along(&self, p: Vec3) -> f64 {
        v3::dot(v3::sub(p, self.centre), self.axis)
    }

    fn section_z(&self) -> Vec3 {
        v3::cross(self.axis, self.section_y)
    }
}

/// The volume, centroid and second moments about the centroid of a closed
/// triangulation.
fn volume_moments(t: &Triangulation) -> (f64, Vec3, [f64; 9]) {
    let mut volume = 0.0;
    let mut first = [0.0; 3];
    let mut second = [0.0; 9];
    for tri in &t.triangles {
        let [a, b, c] = tri.map(|i| t.points[i as usize]);
        let v = v3::dot(a, v3::cross(b, c)) / 6.0;
        volume += v;
        let s = v3::add(v3::add(a, b), c);
        first = v3::add_scaled(first, s, v / 4.0);
        for i in 0..3 {
            for j in 0..3 {
                second[3 * i + j] +=
                    v / 20.0 * (a[i] * a[j] + b[i] * b[j] + c[i] * c[j] + s[i] * s[j]);
            }
        }
    }
    let centre = if volume.abs() > 0.0 {
        v3::scale(first, 1.0 / volume)
    } else {
        [0.0; 3]
    };
    for i in 0..3 {
        for j in 0..3 {
            second[3 * i + j] -= volume * centre[i] * centre[j];
        }
    }
    (volume, centre, second)
}

/// A beam along the body's long axis, its section the body's middle cut.
pub fn beam_shape(t: &Triangulation) -> Result<BeamShape, String> {
    let (volume, centre, moments) = volume_moments(t);
    if volume.is_nan() || volume <= 0.0 {
        return Err("it encloses no volume".to_owned());
    }
    let (values, vectors) = mitcad_fea::linalg::symmetric_eigen(&moments, 3);
    let largest = values
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let axis = v3::unit([
        vectors[largest][0],
        vectors[largest][1],
        vectors[largest][2],
    ])
    .ok_or_else(|| "it has no long axis".to_owned())?;
    let (mut from, mut to, mut radius) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
    for p in &t.points {
        let d = v3::sub(*p, centre);
        let along = v3::dot(d, axis);
        from = from.min(along);
        to = to.max(along);
        radius = radius.max(v3::norm(v3::add_scaled(d, axis, -along)));
    }
    if to - from < 4.0 * radius {
        return Err(
            "it is not slender enough to be a beam: its length is less than twice its width"
                .to_owned(),
        );
    }
    let up = if axis[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let section_y = v3::unit(v3::add_scaled(up, axis, -v3::dot(up, axis)))
        .ok_or_else(|| "it has no section direction".to_owned())?;
    let section_z = v3::cross(axis, section_y);
    // The middle cut, a hair off the middle so that it meets no point.
    let middle = (from + to) / 2.0 + 1e-7 * (to - from);
    let level = |i: u32| v3::dot(v3::sub(t.points[i as usize], centre), axis) - middle;
    let mut crossing: HashMap<(u32, u32), [f64; 2]> = HashMap::new();
    let mut segments: Vec<[(u32, u32); 2]> = Vec::new();
    for tri in &t.triangles {
        let mut cut = Vec::with_capacity(2);
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            let (da, db) = (level(a), level(b));
            if (da < 0.0) != (db < 0.0) {
                let key = (a.min(b), a.max(b));
                crossing.entry(key).or_insert_with(|| {
                    let s = da / (da - db);
                    let p = v3::combine(t.points[a as usize], 1.0 - s, t.points[b as usize], s);
                    let d = v3::sub(p, centre);
                    [v3::dot(d, section_y), v3::dot(d, section_z)]
                });
                cut.push(key);
            }
        }
        if cut.len() == 2 {
            segments.push([cut[0], cut[1]]);
        }
    }
    // Chain the segments into loops.
    let mut at: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, s) in segments.iter().enumerate() {
        for key in s {
            at.entry(*key).or_default().push(i);
        }
    }
    let mut used = vec![false; segments.len()];
    let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
    for start in 0..segments.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let first = segments[start][0];
        let mut key = segments[start][1];
        let mut polygon = vec![crossing[&first]];
        while key != first {
            polygon.push(crossing[&key]);
            let next = at
                .get(&key)
                .and_then(|list| list.iter().copied().find(|&s| !used[s]));
            let Some(next) = next else {
                return Err("its middle section is not closed".to_owned());
            };
            used[next] = true;
            key = if segments[next][0] == key {
                segments[next][1]
            } else {
                segments[next][0]
            };
        }
        if polygon.len() >= 3 {
            loops.push(polygon);
        }
    }
    let area = |p: &[[f64; 2]]| {
        (0..p.len())
            .map(|i| {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f64>()
            .abs()
            / 2.0
    };
    let outer = (0..loops.len())
        .max_by(|&a, &b| area(&loops[a]).total_cmp(&area(&loops[b])))
        .ok_or_else(|| "its middle section is empty".to_owned())?;
    let inside = |polygon: &[[f64; 2]], p: [f64; 2]| {
        let mut result = false;
        for i in 0..polygon.len() {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
                result = !result;
            }
        }
        result
    };
    let mut holes = Vec::new();
    for (i, polygon) in loops.iter().enumerate() {
        if i == outer {
            continue;
        }
        if !inside(&loops[outer], polygon[0]) {
            return Err("its middle section falls apart into separate pieces".to_owned());
        }
        holes.push(polygon.clone());
    }
    Ok(BeamShape {
        centre,
        axis,
        from,
        to,
        section_y,
        section: SectionShape {
            outer: loops[outer].clone(),
            holes,
        },
        radius,
    })
}

// ---------------------------------------------------------------------
// Shells from the body's surface.

/// A shell's mid-surface read from a body's surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShellShape {
    /// The mid-surface's nodes.
    pub points: Vec<Vec3>,
    /// Its quadrilaterals, counter-clockwise about the top side (the side
    /// of the faces carried to the middle).
    pub quads: Vec<[usize; 4]>,
    /// Each quadrilateral's top face (a face index of the surface).
    pub quad_faces: Vec<u32>,
    /// The face pairs: (top, bottom).
    pub pairs: Vec<(u32, u32)>,
    /// The thin edge faces.
    pub edges: Vec<u32>,
}

impl ShellShape {
    /// The nodes on the mid-surface's boundary.
    pub fn boundary_nodes(&self) -> Vec<usize> {
        let mut count: HashMap<(usize, usize), usize> = HashMap::new();
        for q in &self.quads {
            for k in 0..4 {
                let (a, b) = (q[k], q[(k + 1) % 4]);
                *count.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        let mut nodes: Vec<usize> = count
            .into_iter()
            .filter(|(_, n)| *n == 1)
            .flat_map(|((a, b), _)| [a, b])
            .collect();
        nodes.sort_unstable();
        nodes.dedup();
        nodes
    }
}

/// A face's triangles, area, outward normal (area weighted) and points.
struct FaceData {
    triangles: Vec<usize>,
    area: f64,
    normal: Vec3,
    centroid: Vec3,
    points: Vec<u32>,
    perimeter: f64,
}

fn face_data(t: &Triangulation, faces: usize) -> Vec<FaceData> {
    let mut data: Vec<FaceData> = (0..faces)
        .map(|_| FaceData {
            triangles: Vec::new(),
            area: 0.0,
            normal: [0.0; 3],
            centroid: [0.0; 3],
            points: Vec::new(),
            perimeter: 0.0,
        })
        .collect();
    let mut edges: Vec<HashMap<(u32, u32), usize>> = vec![HashMap::new(); faces];
    for (i, tri) in t.triangles.iter().enumerate() {
        let f = t.faces[i] as usize;
        if f >= faces {
            continue;
        }
        let [a, b, c] = tri.map(|v| t.points[v as usize]);
        let n = v3::cross(v3::sub(b, a), v3::sub(c, a));
        let area = v3::norm(n) / 2.0;
        let d = &mut data[f];
        d.triangles.push(i);
        d.area += area;
        d.normal = v3::add_scaled(d.normal, n, 0.5);
        d.centroid = v3::add_scaled(d.centroid, v3::add(v3::add(a, b), c), area / 3.0);
        d.points.extend_from_slice(tri);
        for k in 0..3 {
            let (p, q) = (tri[k], tri[(k + 1) % 3]);
            *edges[f].entry((p.min(q), p.max(q))).or_insert(0) += 1;
        }
    }
    for (f, d) in data.iter_mut().enumerate() {
        if d.area > 0.0 {
            d.centroid = v3::scale(d.centroid, 1.0 / d.area);
        }
        d.normal = v3::unit(d.normal).unwrap_or([0.0; 3]);
        d.points.sort_unstable();
        d.points.dedup();
        d.perimeter = edges[f]
            .iter()
            .filter(|(_, n)| **n == 1)
            .map(|((a, b), _)| v3::distance(t.points[*a as usize], t.points[*b as usize]))
            .sum();
    }
    data
}

fn point_triangle_distance(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f64 {
    // Ericson, "Real-Time Collision Detection", 5.1.5.
    let ab = v3::sub(b, a);
    let ac = v3::sub(c, a);
    let ap = v3::sub(p, a);
    let d1 = v3::dot(ab, ap);
    let d2 = v3::dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return v3::distance(p, a);
    }
    let bp = v3::sub(p, b);
    let d3 = v3::dot(ab, bp);
    let d4 = v3::dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return v3::distance(p, b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return v3::distance(p, v3::add_scaled(a, ab, v));
    }
    let cp = v3::sub(p, c);
    let d5 = v3::dot(ab, cp);
    let d6 = v3::dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return v3::distance(p, c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return v3::distance(p, v3::add_scaled(a, ac, w));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return v3::distance(p, v3::add_scaled(b, v3::sub(c, b), w));
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    v3::distance(p, v3::add(a, v3::add(v3::scale(ab, v), v3::scale(ac, w))))
}

fn distance_to_face(t: &Triangulation, face: &FaceData, p: Vec3) -> f64 {
    face.triangles
        .iter()
        .map(|&i| {
            let [a, b, c] = t.corners(i);
            point_triangle_distance(p, a, b, c)
        })
        .fold(f64::INFINITY, f64::min)
}

/// How two faces lie the thickness apart: their distance, when they do.
fn paired(
    t: &Triangulation,
    surfaces: &[FaceSurface],
    data: &[FaceData],
    f: usize,
    g: usize,
    thickness: f64,
) -> Option<f64> {
    let within = 0.15 * thickness;
    let distance = match (&surfaces[f], &surfaces[g]) {
        (FaceSurface::Plane { .. }, FaceSurface::Plane { .. }) => {
            if v3::dot(data[f].normal, data[g].normal) > -0.99 {
                return None;
            }
            v3::dot(v3::sub(data[g].centroid, data[f].centroid), data[f].normal).abs()
        }
        (
            FaceSurface::Cylinder {
                origin: o1,
                axis: a1,
                radius: r1,
            },
            FaceSurface::Cylinder {
                origin: o2,
                axis: a2,
                radius: r2,
            },
        ) => {
            let a1 = v3::unit(*a1)?;
            let a2 = v3::unit(*a2)?;
            if v3::dot(a1, a2).abs() < 0.999 {
                return None;
            }
            let d = v3::sub(*o2, *o1);
            let off = v3::norm(v3::add_scaled(d, a1, -v3::dot(d, a1)));
            if off > 0.01 * thickness + 1e-6 {
                return None;
            }
            (r1 - r2).abs()
        }
        _ => return None,
    };
    if (distance - thickness).abs() > within {
        return None;
    }
    // Most of the smaller face lies across from the other.
    let (small, large) = if data[f].points.len() <= data[g].points.len() {
        (f, g)
    } else {
        (g, f)
    };
    let across = data[small]
        .points
        .iter()
        .filter(|&&p| distance_to_face(t, &data[large], t.points[p as usize]) <= distance + within)
        .count();
    (2 * across >= data[small].points.len()).then_some(distance)
}

/// The sheet metal model's panel or bend a face lies on (mitcad#4809): a
/// plane parallel to a panel's, on it or the thickness from it; a cylinder
/// coaxial with a bend's, of its inner or outer radius. Panels are counted
/// first, then bends.
fn sheet_domain(surface: &FaceSurface, data: &FaceData, sheet: &SheetMidSurface) -> Option<usize> {
    let t = sheet.thickness;
    let within = 0.05 * t + 1e-6;
    match surface {
        FaceSurface::Plane { .. } => sheet.panels.iter().position(|(point, normal)| {
            let Some(n) = v3::unit(*normal) else {
                return false;
            };
            let d = v3::dot(v3::sub(data.centroid, *point), n).abs();
            v3::dot(n, data.normal).abs() > 0.999 && (d < within || (d - t).abs() < within)
        }),
        FaceSurface::Cylinder {
            origin,
            axis,
            radius,
        } => sheet
            .bends
            .iter()
            .position(|(centre, bend_axis, inner)| {
                let (Some(a), Some(b)) = (v3::unit(*axis), v3::unit(*bend_axis)) else {
                    return false;
                };
                let d = v3::sub(*origin, *centre);
                let off = v3::norm(v3::add_scaled(d, b, -v3::dot(d, b)));
                v3::dot(a, b).abs() > 0.999
                    && off < within
                    && ((radius - inner).abs() < within || (radius - inner - t).abs() < within)
            })
            .map(|i| sheet.panels.len() + i),
        _ => None,
    }
}

/// The thickness of a shell: the idealisation's, else (0) its sheet metal
/// model's (mitcad#4809); a thickness that is not the sheet's is refused.
pub fn shell_thickness(thickness: f64, sheet: Option<&SheetMidSurface>) -> Result<f64, String> {
    match sheet {
        None if thickness > 0.0 => Ok(thickness),
        None => Err("it is no sheet metal body, so its shell needs a thickness".to_owned()),
        Some(sheet) if thickness == 0.0 => Ok(sheet.thickness),
        Some(sheet) if (thickness - sheet.thickness).abs() <= 1e-6 * sheet.thickness.max(1.0) => {
            Ok(thickness)
        }
        Some(sheet) => Err(format!(
            "its Sheet Rules make it {} mm thick: leave the shell's thickness out to take it",
            crate::internal::build::round(sheet.thickness)
        )),
    }
}

/// The shell's mid-surface, its quadrilaterals about `size`; a sheet
/// metal body's faces paired as its sheet metal model's panels and bends
/// lie (mitcad#4809).
pub fn shell_shape(
    body: &AnalysisBody,
    thickness: f64,
    size: f64,
    sheet: Option<&SheetMidSurface>,
) -> Result<ShellShape, String> {
    let t = &body.surface.triangulation;
    let surfaces = &body.surface.surfaces;
    let faces = surfaces.len();
    let data = face_data(t, faces);
    let domains: Vec<Option<usize>> = (0..faces)
        .map(|f| sheet.and_then(|sheet| sheet_domain(&surfaces[f], &data[f], sheet)))
        .collect();
    // Pairs, the closest to the thickness first.
    let mut candidates = Vec::new();
    for f in 0..faces {
        for g in f + 1..faces {
            // A sheet's faces pair on one panel or bend only.
            if sheet.is_some() && (domains[f].is_none() || domains[f] != domains[g]) {
                continue;
            }
            if let Some(d) = paired(t, surfaces, &data, f, g, thickness) {
                candidates.push(((d - thickness).abs(), f, g));
            }
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut partner: Vec<Option<usize>> = vec![None; faces];
    for (_, f, g) in candidates {
        if partner[f].is_none() && partner[g].is_none() {
            partner[f] = Some(g);
            partner[g] = Some(f);
        }
    }
    if partner.iter().all(Option::is_none) {
        return Err(format!(
            "it has no two faces {} mm apart",
            crate::internal::build::round(thickness)
        ));
    }
    let mut edges = Vec::new();
    for f in 0..faces {
        if partner[f].is_none() && !data[f].triangles.is_empty() {
            if data[f].area > 0.75 * thickness * data[f].perimeter {
                return Err(
                    "a face of it is neither one of two faces the thickness apart nor a thin edge"
                        .to_owned(),
                );
            }
            edges.push(f as u32);
        }
    }
    // The top faces: one of each pair, the same side throughout (faces of
    // one side share points, the two sides never do).
    let mut top: Vec<Option<bool>> = vec![None; faces];
    let shares = |a: usize, b: usize| {
        let (x, y) = (&data[a].points, &data[b].points);
        x.iter().any(|p| y.binary_search(p).is_ok())
    };
    while let Some(seed) = (0..faces).find(|&f| partner[f].is_some() && top[f].is_none()) {
        let other = partner[seed].expect("paired");
        top[seed] = Some(true);
        top[other] = Some(false);
        let mut changed = true;
        while changed {
            changed = false;
            for f in 0..faces {
                if partner[f].is_none() || top[f].is_some() {
                    continue;
                }
                let touches_top = (0..faces).any(|g| top[g] == Some(true) && shares(f, g));
                if touches_top {
                    top[f] = Some(true);
                    top[partner[f].expect("paired")] = Some(false);
                    changed = true;
                }
            }
        }
    }
    // The top faces' points carried to the middle (averaged where faces
    // meet).
    let mut moved: HashMap<u32, (Vec3, usize)> = HashMap::new();
    let mut pairs = Vec::new();
    for f in 0..faces {
        if top[f] != Some(true) {
            continue;
        }
        let g = partner[f].expect("paired");
        pairs.push((f as u32, g as u32));
        for &p in &data[f].points {
            let point = t.points[p as usize];
            let middle = to_middle(&surfaces[f], &surfaces[g], &data[f], point, thickness);
            let entry = moved.entry(p).or_insert(([0.0; 3], 0));
            entry.0 = v3::add(entry.0, middle);
            entry.1 += 1;
        }
    }
    let mut index: HashMap<u32, usize> = HashMap::new();
    let mut points = Vec::new();
    let mut triangles: Vec<([usize; 3], u32)> = Vec::new();
    for &(f, _) in &pairs {
        for &i in &data[f as usize].triangles {
            let tri = t.triangles[i].map(|p| {
                *index.entry(p).or_insert_with(|| {
                    let (sum, n) = moved[&p];
                    points.push(v3::scale(sum, 1.0 / n as f64));
                    points.len() - 1
                })
            });
            triangles.push((tri, f));
        }
    }
    // Refined to the size: each triangle into four, as many times as the
    // longest side needs; new points on the middle surface.
    let longest = triangles
        .iter()
        .flat_map(|(tri, _)| (0..3).map(|k| v3::distance(points[tri[k]], points[tri[(k + 1) % 3]])))
        .fold(0.0f64, f64::max);
    let mut levels = 0;
    while levels < 6 && longest / f64::from(1u32 << levels) > size {
        levels += 1;
    }
    let middle_of = |f: u32, p: Vec3| -> Vec3 {
        let g = partner[f as usize].expect("paired");
        project_middle(&surfaces[f as usize], &surfaces[g], p)
    };
    for _ in 0..levels {
        let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
        let mut next = Vec::with_capacity(4 * triangles.len());
        for &(tri, f) in &triangles {
            let mut mid = |a: usize, b: usize, points: &mut Vec<Vec3>| {
                *mids.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let p = v3::combine(points[a], 0.5, points[b], 0.5);
                    points.push(middle_of(f, p));
                    points.len() - 1
                })
            };
            let ab = mid(tri[0], tri[1], &mut points);
            let bc = mid(tri[1], tri[2], &mut points);
            let ca = mid(tri[2], tri[0], &mut points);
            next.push(([tri[0], ab, ca], f));
            next.push(([ab, tri[1], bc], f));
            next.push(([ca, bc, tri[2]], f));
            next.push(([ab, bc, ca], f));
        }
        triangles = next;
    }
    // Three quadrilaterals per triangle.
    let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
    let mut quads = Vec::with_capacity(3 * triangles.len());
    let mut quad_faces = Vec::with_capacity(3 * triangles.len());
    for &(tri, f) in &triangles {
        let mut mid = |a: usize, b: usize, points: &mut Vec<Vec3>| {
            *mids.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let p = v3::combine(points[a], 0.5, points[b], 0.5);
                points.push(middle_of(f, p));
                points.len() - 1
            })
        };
        let ab = mid(tri[0], tri[1], &mut points);
        let bc = mid(tri[1], tri[2], &mut points);
        let ca = mid(tri[2], tri[0], &mut points);
        let centre = v3::scale(
            v3::add(v3::add(points[tri[0]], points[tri[1]]), points[tri[2]]),
            1.0 / 3.0,
        );
        points.push(middle_of(f, centre));
        let g = points.len() - 1;
        let all = [tri[0], tri[1], tri[2], ab, bc, ca, g];
        for q in TRIANGLE_QUADS {
            quads.push(q.map(|k| all[k]));
            quad_faces.push(f);
        }
    }
    Ok(ShellShape {
        points,
        quads,
        quad_faces,
        pairs,
        edges,
    })
}

/// A point of face `f` carried half way to its partner `g`.
fn to_middle(f: &FaceSurface, g: &FaceSurface, data: &FaceData, p: Vec3, thickness: f64) -> Vec3 {
    match (f, g) {
        (FaceSurface::Cylinder { .. }, FaceSurface::Cylinder { .. }) => project_middle(f, g, p),
        _ => {
            // Planes: inwards (against the outward normal) by half their
            // distance.
            let distance = match (f, g) {
                (FaceSurface::Plane { .. }, FaceSurface::Plane { point, normal }) => {
                    let n = v3::unit(*normal).unwrap_or(data.normal);
                    v3::dot(v3::sub(p, *point), n).abs()
                }
                _ => thickness,
            };
            v3::add_scaled(p, data.normal, -distance / 2.0)
        }
    }
}

/// A point near the middle surface of a pair put onto it: between two
/// coaxial cylinders, at their mean radius; between two planes, as it is.
fn project_middle(f: &FaceSurface, g: &FaceSurface, p: Vec3) -> Vec3 {
    match (f, g) {
        (
            FaceSurface::Cylinder {
                origin,
                axis,
                radius: r1,
            },
            FaceSurface::Cylinder { radius: r2, .. },
        ) => {
            let Some(axis) = v3::unit(*axis) else {
                return p;
            };
            let d = v3::sub(p, *origin);
            let along = v3::dot(d, axis);
            let radial = v3::add_scaled(d, axis, -along);
            match v3::unit(radial) {
                Some(u) => v3::add(
                    v3::add_scaled(*origin, axis, along),
                    v3::scale(u, (r1 + r2) / 2.0),
                ),
                None => p,
            }
        }
        _ => p,
    }
}

// ---------------------------------------------------------------------
// The mixed model.

/// A body the study models as a beam or a shell, ready for the solver.
pub struct IdealisedBody {
    pub name: String,
    pub material: Material,
    pub analysis: AnalysisBody,
    pub kind: Idealisation,
    /// A sheet metal body's mid-surface from its sheet metal model
    /// (mitcad#4809).
    pub sheet: Option<SheetMidSurface>,
    /// The joints of BUILD at it (mitcad#4809): a beam's end there is
    /// joined as the joint says, rigidly or pinned.
    pub joints: Vec<BodyJoint>,
}

/// What a beam body became.
struct BeamPart {
    body: usize,
    shape: BeamShape,
    member: usize,
    /// Its nodes from start to end with their distances from the centre.
    nodes: Vec<(usize, f64)>,
    first_element: usize,
}

/// What a shell body became.
struct ShellPart {
    body: usize,
    shape: ShellShape,
    /// The structural node of each mid-surface point.
    nodes: Vec<usize>,
    first_element: usize,
    thickness: f64,
}

/// The structural problem's parts and what is needed to show its results.
struct Built {
    problem: StructuralProblem,
    beams: Vec<BeamPart>,
    shells: Vec<ShellPart>,
    /// The study's support of each structural support (reactions are added
    /// up by name).
    support_names: Vec<String>,
}

fn nearest_node(problem: &StructuralProblem, nodes: &[usize], p: Vec3) -> Option<usize> {
    nodes.iter().copied().min_by(|&a, &b| {
        v3::distance(problem.nodes[a], p).total_cmp(&v3::distance(problem.nodes[b], p))
    })
}

/// Per beam or shell body (its index among the idealised bodies): the face
/// indices and the edges' middles a support or load names on it.
type BodyParts = Vec<(usize, Vec<usize>, Vec<Vec3>)>;

/// The entities `at` names split: those of the solid bodies, and the faces
/// and edges of each beam or shell body (by its index among `idealised`).
/// A body the study has in several placements has each name in all of them.
fn split_entities(at: &Entities, idealised: &[IdealisedBody]) -> (Entities, BodyParts) {
    let mut solid = Entities::default();
    let mut parts: BodyParts = Vec::new();
    let part = |body: usize, parts: &mut BodyParts| match parts.iter().position(|p| p.0 == body) {
        Some(i) => i,
        None => {
            parts.push((body, Vec::new(), Vec::new()));
            parts.len() - 1
        }
    };
    for face in &at.faces {
        let mut on_members = false;
        for (b, body) in idealised.iter().enumerate() {
            let found: Vec<usize> = body
                .analysis
                .faces
                .iter()
                .enumerate()
                .filter(|(_, names)| names.contains(face))
                .map(|(i, _)| i)
                .collect();
            if !found.is_empty() {
                let i = part(b, &mut parts);
                for face in found {
                    // Two names may be of one face.
                    if !parts[i].1.contains(&face) {
                        parts[i].1.push(face);
                    }
                }
                on_members = true;
            }
        }
        if !on_members {
            solid.faces.push(face.clone());
        }
    }
    for edge in &at.edges {
        let mut on_members = false;
        for (b, body) in idealised.iter().enumerate() {
            if let Some((_, middle)) = body.analysis.edges.iter().find(|(e, _)| e == edge) {
                let i = part(b, &mut parts);
                if let Some(middle) = middle {
                    parts[i].2.push(*middle);
                }
                on_members = true;
            }
        }
        if !on_members {
            solid.edges.push(edge.clone());
        }
    }
    solid.vertices = at.vertices.clone();
    (solid, parts)
}

/// The shares of a load's total that a beam or shell body's picked faces
/// (each) and edges (each the same) take.
struct MemberShares {
    faces: Vec<f64>,
    edge: f64,
}

/// How a load that is a total (a force, a moment, a remote or a bearing
/// load) is shared over everything it names on every body, as over solid
/// bodies: faces by their areas, edges alike. `solid_area` is that of its
/// faces on solid bodies, `solid_others` how many edges or vertices it has
/// there. The solid bodies' share, then that of each part of `split`.
fn shares(
    split: &[(usize, Vec<usize>, Vec<Vec3>)],
    idealised: &[IdealisedBody],
    solid_area: f64,
    solid_others: usize,
) -> (f64, Vec<MemberShares>) {
    let areas: Vec<Vec<f64>> = split
        .iter()
        .map(|(body, faces, _)| {
            let surface = &idealised[*body].analysis.surface;
            let data = face_data(&surface.triangulation, surface.surfaces.len());
            faces
                .iter()
                .map(|&face| data.get(face).map_or(0.0, |d| d.area))
                .collect()
        })
        .collect();
    let area = solid_area + areas.iter().flatten().sum::<f64>();
    let others = solid_others + split.iter().map(|part| part.2.len()).sum::<usize>();
    // A load names faces or edges, not both (`SimulationStudy::check`).
    let (per_area, per_other) = if area > 0.0 {
        (1.0 / area, 0.0)
    } else {
        (0.0, 1.0 / others.max(1) as f64)
    };
    let members = areas
        .into_iter()
        .map(|areas| MemberShares {
            faces: areas.into_iter().map(|a| a * per_area).collect(),
            edge: per_other,
        })
        .collect();
    (
        solid_area * per_area + solid_others as f64 * per_other,
        members,
    )
}

/// The area of a load's faces in the solid bodies' mesh; 0 for one that is
/// not a total over faces.
fn loaded_area(mesh: &mitcad_fea::Mesh, kind: &mitcad_fea::LoadKind) -> f64 {
    use mitcad_fea::{LoadKind, Target};
    let faces = match kind {
        LoadKind::Force {
            target: Target::Faces(faces),
            ..
        }
        | LoadKind::Moment { faces, .. }
        | LoadKind::Remote { faces, .. }
        | LoadKind::Bearing { faces, .. } => faces,
        _ => return 0.0,
    };
    mesh.faces_tagged(faces)
        .map(|face| {
            let points = mesh.face_nodes(face).map(|node| mesh.nodes[node]);
            mitcad_fea::element::surface_points(&points)
                .map(|point| point.area)
                .sum::<f64>()
        })
        .sum()
}

/// Whether a load is a total that its faces share.
fn is_total(kind: &LoadSpec) -> bool {
    matches!(
        kind,
        LoadSpec::Force { .. }
            | LoadSpec::Moment { .. }
            | LoadSpec::Remote { .. }
            | LoadSpec::Bearing { .. }
    )
}

/// Whether a face of a beam body is an end face: (true, end 0 or 1) or a
/// side face (false, _).
fn beam_end(body: &IdealisedBody, beam: &BeamShape, face: usize) -> Option<usize> {
    let t = &body.analysis.surface.triangulation;
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for (i, tri) in t.triangles.iter().enumerate() {
        if t.faces[i] as usize != face {
            continue;
        }
        for &p in tri {
            let along = beam.along(t.points[p as usize]);
            low = low.min(along);
            high = high.max(along);
        }
    }
    let reach = beam.radius.max(1e-9);
    if high - low > reach {
        return None;
    }
    if low < beam.from + reach {
        Some(0)
    } else if high > beam.to - reach {
        Some(1)
    } else {
        None
    }
}

/// The total of a pressure `p` on a face of a body (outward normals): the
/// force on it, `−p Σ n dA`.
fn pressure_force(t: &Triangulation, face: usize, p: f64) -> Vec3 {
    let mut total = [0.0; 3];
    for (i, tri) in t.triangles.iter().enumerate() {
        if t.faces[i] as usize != face {
            continue;
        }
        let [a, b, c] = tri.map(|v| t.points[v as usize]);
        total = v3::add_scaled(total, v3::cross(v3::sub(b, a), v3::sub(c, a)), -0.5 * p);
    }
    total
}

fn build(
    study: &SimulationStudy,
    solids: Vec<BodyInput>,
    idealised: &[IdealisedBody],
    control: &Control,
) -> Result<Built, String> {
    // The solid bodies with their supports' and loads' solid parts.
    let mut solid_study = study.clone();
    // Bonded contacts between solid bodies are kept (mitcad#4809); one with
    // a side on a beam or shell body is left to the couplings, which join
    // such a body where it touches the others.
    solid_study.contacts.retain(|contact| {
        !contact.suppressed
            && contact.sides.iter().all(|side| {
                let at = Entities {
                    faces: side.clone(),
                    ..Entities::default()
                };
                split_entities(&at, idealised).1.is_empty()
            })
    });
    solid_study.load_cases.clear();
    solid_study.idealisations.clear();
    let mut support_split = Vec::new();
    for support in &mut solid_study.supports {
        let (solid, parts) = split_entities(&support.at, idealised);
        support.at = solid;
        support_split.push(parts);
    }
    let mut load_split = Vec::new();
    for load in &mut solid_study.loads {
        let (solid, parts) = split_entities(&load.at, idealised);
        load.at = solid;
        load_split.push(parts);
    }
    let solid_supports: Vec<usize> = (0..study.supports.len())
        .filter(|&i| !solid_study.supports[i].at.is_empty())
        .collect();
    let solid_loads: Vec<usize> = (0..study.loads.len())
        .filter(|&i| {
            let load = &solid_study.loads[i];
            !load.at.is_empty() && !matches!(load.kind, LoadSpec::Gravity { .. })
        })
        .collect();
    solid_study.supports = solid_supports
        .iter()
        .map(|&i| solid_study.supports[i].clone())
        .collect();
    solid_study.loads = solid_loads
        .iter()
        .map(|&i| solid_study.loads[i].clone())
        .collect();
    let has_solids = !solids.is_empty();
    let solid_problem = static_problem(&solid_study, join_bodies(solids)?)?;
    let mut problem = StructuralProblem {
        materials: solid_problem.materials.clone(),
        mesh: solid_problem.mesh.clone(),
        bodies: solid_problem.bodies.clone(),
        contacts: solid_problem.contacts.clone(),
        ..StructuralProblem::default()
    };
    let tolerance = study.contact_tolerance.max(1e-6);
    // Beams.
    let mut beams: Vec<BeamPart> = Vec::new();
    let mut shells: Vec<ShellPart> = Vec::new();
    for (b, body) in idealised.iter().enumerate() {
        control.check().map_err(|e| e.to_string())?;
        let material = problem.materials.len();
        problem.materials.push(body.material.clone());
        match body.kind {
            Idealisation::Beam { .. } => {
                let shape = beam_shape(&body.analysis.surface.triangulation)
                    .map_err(|why| format!("body {} cannot be a beam: {why}", body.name))?;
                let section = mitcad_fea::section_properties(&shape.section, None, control)
                    .map_err(|e| format!("body {} cannot be a beam: {e}", body.name))?;
                problem.sections.push(section);
                problem.members.push(Member {
                    name: body.name.clone(),
                    material,
                    section: problem.sections.len() - 1,
                    section_y: shape.section_y,
                });
                beams.push(BeamPart {
                    body: b,
                    member: problem.members.len() - 1,
                    shape,
                    nodes: Vec::new(),
                    first_element: 0,
                });
            }
            Idealisation::Shell { thickness } => {
                let size = body
                    .analysis
                    .sizes
                    .max_size
                    .unwrap_or_else(|| body.analysis.surface.triangulation.diagonal() / 20.0);
                // Checked before the solve: a shell whose mid-surface
                // cannot be found is solid already (`stays_solid`). A
                // sheet metal body's thickness is its own (mitcad#4809).
                let thickness = shell_thickness(thickness, body.sheet.as_ref())
                    .map_err(|why| format!("body {}: {why}", body.name))?;
                let shape = shell_shape(&body.analysis, thickness, size, body.sheet.as_ref())
                    .map_err(|why| format!("body {}: {why}", body.name))?;
                problem.shell_bodies.push(ShellBody {
                    name: body.name.clone(),
                    material,
                    thickness,
                });
                let offset = problem.nodes.len();
                problem.nodes.extend_from_slice(&shape.points);
                let first_element = problem.shells.len();
                for q in &shape.quads {
                    problem.shells.push(ShellElement {
                        nodes: q.map(|i| i + offset),
                        body: problem.shell_bodies.len() - 1,
                    });
                }
                shells.push(ShellPart {
                    body: b,
                    nodes: (offset..offset + shape.points.len()).collect(),
                    shape,
                    first_element,
                    thickness,
                });
            }
        }
    }
    // Where members meet: each member's end against the other members.
    let mut stations: Vec<Vec<f64>> = beams
        .iter()
        .map(|beam| {
            let n = match idealised[beam.body].kind {
                Idealisation::Beam { elements, .. } => elements,
                Idealisation::Shell { .. } => 1,
            };
            (0..=n)
                .map(|k| beam.shape.from + (beam.shape.to - beam.shape.from) * k as f64 / n as f64)
                .collect()
        })
        .collect();
    // (member, end) joined to (other member, its distance along it).
    let mut joins: Vec<((usize, usize), (usize, f64))> = Vec::new();
    for (a, beam) in beams.iter().enumerate() {
        for end in 0..2 {
            let e = if end == 0 {
                beam.shape.start()
            } else {
                beam.shape.end()
            };
            for (b, other) in beams.iter().enumerate() {
                if a == b {
                    continue;
                }
                let along = other.shape.along(e).clamp(other.shape.from, other.shape.to);
                let q = v3::add_scaled(other.shape.centre, other.shape.axis, along);
                if v3::distance(e, q) > beam.shape.radius + other.shape.radius + tolerance {
                    continue;
                }
                // Onto the other's end when it is within reach of it.
                let along = if along - other.shape.from < other.shape.radius {
                    other.shape.from
                } else if other.shape.to - along < other.shape.radius {
                    other.shape.to
                } else {
                    stations[b].push(along);
                    along
                };
                joins.push(((a, end), (b, along)));
            }
        }
    }
    // Each member's ends pinned or not: as the joint of BUILD there says
    // (mitcad#4809), elsewhere as the member is marked.
    let ends_pinned = joint_ends(idealised, &beams, &shells, &joins, &problem, tolerance)?;
    // The members' nodes and elements.
    for (index, beam) in beams.iter_mut().enumerate() {
        let list = &mut stations[index];
        list.sort_by(f64::total_cmp);
        let span = beam.shape.to - beam.shape.from;
        list.dedup_by(|a, b| (*a - *b).abs() < 1e-3 * span);
        beam.first_element = problem.beams.len();
        for &along in list.iter() {
            problem
                .nodes
                .push(v3::add_scaled(beam.shape.centre, beam.shape.axis, along));
            beam.nodes.push((problem.nodes.len() - 1, along));
        }
        let pinned = ends_pinned[index];
        let last = beam.nodes.len() - 2;
        for (k, pair) in beam.nodes.windows(2).enumerate() {
            problem.beams.push(BeamElement {
                nodes: [pair[0].0, pair[1].0],
                member: beam.member,
                pinned: [pinned[0] && k == 0, pinned[1] && k == last],
            });
        }
    }
    let node_at = |beams: &[BeamPart], member: usize, along: f64| -> usize {
        beams[member]
            .nodes
            .iter()
            .min_by(|a, b| (a.1 - along).abs().total_cmp(&(b.1 - along).abs()))
            .map(|n| n.0)
            .expect("a member has nodes")
    };
    // Supports.
    let mut support_names = Vec::new();
    for (s, support) in study.supports.iter().enumerate() {
        let owner = format!("support {}", support.name);
        if let Some(position) = solid_supports.iter().position(|&i| i == s) {
            problem.supports.push(StructuralSupport::Solid(
                solid_problem.supports[position].clone(),
            ));
            support_names.push(support.name.clone());
        }
        let values: Option<[Option<f64>; 6]> = match &support.kind {
            SupportSpec::Fixed => Some([Some(0.0); 6]),
            SupportSpec::Displacement { axes, x, y, z } if *axes == GLOBAL_AXES => {
                Some([*x, *y, *z, None, None, None])
            }
            // Displacements along other axes, frictionless faces and pins
            // hold combinations of the nodes' motions (mitcad#4809).
            _ => None,
        };
        if !support_split[s].is_empty()
            && let Some(why) = conditions::refused_on_member(Some(support), None)
        {
            return Err(why);
        }
        for (body, faces, edge_points) in &support_split[s] {
            let Some(values) = values else {
                let rows = held_rows(
                    &owner,
                    &support.kind,
                    &problem,
                    &beams,
                    &shells,
                    idealised,
                    *body,
                    faces,
                    edge_points,
                )?;
                problem.supports.push(StructuralSupport::Held {
                    name: support.name.clone(),
                    rows,
                });
                support_names.push(support.name.clone());
                continue;
            };
            let nodes = picked_nodes(
                &owner,
                &problem,
                &beams,
                &shells,
                idealised,
                *body,
                faces,
                edge_points,
            )?;
            problem.supports.push(StructuralSupport::Nodes {
                name: support.name.clone(),
                nodes,
                values,
            });
            support_names.push(support.name.clone());
        }
    }
    // Loads: each study load becomes the solver's loads of its parts, each
    // with its share where the solver gives it the load's total.
    let mut parts_of_load: Vec<Vec<(usize, f64)>> = Vec::with_capacity(study.loads.len());
    for (l, load) in study.loads.iter().enumerate() {
        let owner = format!("load {}", load.name);
        let mut parts = Vec::new();
        let on_solids = solid_loads.iter().position(|&i| i == l);
        let (solid_share, member_shares) = {
            let (area, others) = on_solids.map_or((0.0, 0), |position| {
                let at = &solid_study.loads[position].at;
                (
                    loaded_area(&solid_problem.mesh, &solid_problem.loads[position].kind),
                    at.edges.len() + at.vertices.len(),
                )
            });
            shares(&load_split[l], idealised, area, others)
        };
        if let Some(position) = on_solids {
            problem
                .loads
                .push(StructuralLoad::Solid(solid_problem.loads[position].clone()));
            let whole = load_split[l].is_empty() || !is_total(&load.kind);
            parts.push((
                problem.loads.len() - 1,
                if whole { 1.0 } else { solid_share },
            ));
        }
        if let LoadSpec::Gravity { acceleration } = load.kind {
            problem.loads.push(StructuralLoad::Gravity {
                name: load.name.clone(),
                acceleration,
            });
            parts.push((problem.loads.len() - 1, 1.0));
            // The point masses beams and shells carry weigh with it, as
            // remote loads (mitcad#6151); those on solid bodies weigh in
            // the solver.
            for (mass_load, split) in study.loads.iter().zip(&load_split) {
                let LoadSpec::PointMass { point, mass, .. } = &mass_load.kind else {
                    continue;
                };
                let weight = LoadSpec::Remote {
                    point: *point,
                    // kg to t.
                    force: v3::scale(acceleration, mass * 1e-3),
                    moment: [0.0; 3],
                };
                let (_, mass_shares) = shares(split, idealised, 0.0, 0);
                for ((body, faces, edge_points), own) in split.iter().zip(&mass_shares) {
                    for part in structural_loads(
                        &format!("load {}", mass_load.name),
                        &mass_load.name,
                        &weight,
                        &problem,
                        &beams,
                        &shells,
                        idealised,
                        *body,
                        faces,
                        edge_points,
                        own,
                    )? {
                        problem.loads.push(part);
                        parts.push((problem.loads.len() - 1, 1.0));
                    }
                }
            }
            parts_of_load.push(parts);
            continue;
        }
        if !load_split[l].is_empty()
            && let Some(why) = conditions::refused_on_member(None, Some(load))
        {
            return Err(why);
        }
        if matches!(load.kind, LoadSpec::PointMass { .. }) {
            // Its weight is one force: on one beam or shell, or on solids.
            if load_split[l].len() > 1 || (!parts.is_empty() && !load_split[l].is_empty()) {
                return Err(format!(
                    "{owner}: a beam or a shell carries a point mass alone; pick faces of one body"
                ));
            }
            parts_of_load.push(parts);
            continue;
        }
        for ((body, faces, edge_points), own) in load_split[l].iter().zip(&member_shares) {
            for load in structural_loads(
                &owner,
                &load.name,
                &load.kind,
                &problem,
                &beams,
                &shells,
                idealised,
                *body,
                faces,
                edge_points,
                own,
            )? {
                problem.loads.push(load);
                parts.push((problem.loads.len() - 1, 1.0));
            }
        }
        parts_of_load.push(parts);
    }
    let cases: Vec<(String, Vec<(usize, f64)>)> = if study.load_cases.is_empty() {
        vec![(
            "Load case 1".to_owned(),
            (0..study.loads.len()).map(|i| (i, 1.0)).collect(),
        )]
    } else {
        let mut cases = Vec::new();
        for case in &study.load_cases {
            let mut loads = Vec::new();
            for (name, factor) in &case.loads {
                let index = study
                    .loads
                    .iter()
                    .position(|l| l.name == *name)
                    .ok_or_else(|| format!("load case {}: there is no load {name}", case.name))?;
                loads.push((index, *factor));
            }
            cases.push((case.name.clone(), loads));
        }
        cases
    };
    problem.load_cases = cases
        .into_iter()
        .map(|(name, loads)| LoadCase {
            name,
            loads: loads
                .into_iter()
                .flat_map(|(l, factor)| {
                    parts_of_load[l]
                        .iter()
                        .map(move |&(part, share)| (part, factor * share))
                })
                .collect(),
        })
        .collect();
    // Couplings: joints of members, members' ends on shells and solids,
    // shells' edges on solids.
    let held_structural: HashSet<usize> = problem
        .supports
        .iter()
        .filter_map(|s| match s {
            StructuralSupport::Nodes { nodes, .. } => Some(nodes.clone()),
            StructuralSupport::Held { rows, .. } => {
                Some(rows.iter().map(|(node, _)| *node).collect())
            }
            StructuralSupport::Solid(_) => None,
        })
        .flatten()
        .collect();
    let held_solid: HashSet<usize> = problem
        .supports
        .iter()
        .filter_map(|s| match s {
            // An elastic support's faces are free to move (mitcad#6151).
            StructuralSupport::Solid(support)
                if matches!(support.kind, mitcad_fea::SupportKind::Elastic { .. }) =>
            {
                None
            }
            StructuralSupport::Solid(support) => Some(support.selection.nodes(&problem.mesh)),
            StructuralSupport::Nodes { .. } | StructuralSupport::Held { .. } => None,
        })
        .flatten()
        .collect();
    let solid_surface: Vec<usize> = {
        let mut nodes: Vec<usize> = problem
            .mesh
            .faces
            .iter()
            .flat_map(|f| problem.mesh.face_nodes(f))
            .filter(|n| !held_solid.contains(n))
            .collect();
        nodes.sort_unstable();
        nodes.dedup();
        nodes
    };
    // Joint clusters of structural nodes.
    let n = problem.nodes.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for ((a, end), (b, along)) in &joins {
        let e = if *end == 0 {
            beams[*a].nodes[0].0
        } else {
            beams[*a].nodes[beams[*a].nodes.len() - 1].0
        };
        let other = node_at(&beams, *b, *along);
        let (ra, rb) = (find(&mut parent, e), find(&mut parent, other));
        if ra != rb {
            parent[ra] = rb;
        }
    }
    let mut claimed_structural: HashSet<usize> = HashSet::new();
    let mut claimed_solid: HashSet<usize> = HashSet::new();
    // Each cluster's members' ends with what they reach.
    let mut clusters: HashMap<usize, Vec<usize>> = HashMap::new();
    for beam in &beams {
        for &(node, _) in &beam.nodes {
            let root = find(&mut parent, node);
            clusters.entry(root).or_default().push(node);
        }
    }
    let mut roots: Vec<usize> = clusters.keys().copied().collect();
    roots.sort_unstable();
    let shell_nodes: Vec<(usize, f64)> = shells
        .iter()
        .flat_map(|s| s.nodes.iter().map(move |&n| (n, s.thickness)))
        .collect();
    let mut coupling_count = 0;
    for root in roots {
        let mut members_nodes = clusters.remove(&root).unwrap_or_default();
        members_nodes.sort_unstable();
        members_nodes.dedup();
        // Ends of members in the cluster and their reach.
        let ends: Vec<(usize, f64)> = beams
            .iter()
            .flat_map(|beam| {
                let first = beam.nodes[0].0;
                let last = beam.nodes[beam.nodes.len() - 1].0;
                [(first, beam.shape.radius), (last, beam.shape.radius)]
            })
            .filter(|(node, _)| members_nodes.contains(node))
            .collect();
        let master = members_nodes
            .iter()
            .copied()
            .find(|node| held_structural.contains(node))
            .unwrap_or(members_nodes[0]);
        // The joint's other nodes move with it (a cluster of one node, a
        // member's node no other joins, has none).
        let mut structural_slaves: Vec<usize> = members_nodes
            .iter()
            .copied()
            .filter(|node| *node != master && !held_structural.contains(node))
            .collect();
        let mut solid_slaves = Vec::new();
        for &(end, radius) in &ends {
            let p = problem.nodes[end];
            for &(node, thickness) in &shell_nodes {
                if claimed_structural.contains(&node) || held_structural.contains(&node) {
                    continue;
                }
                if v3::distance(problem.nodes[node], p) <= radius + thickness / 2.0 + tolerance {
                    structural_slaves.push(node);
                    claimed_structural.insert(node);
                }
            }
            // The solid's nodes under the section; when its mesh is coarser
            // than the section, its nearest six (a joint needs several
            // nodes to carry a moment), if they are near.
            let mut near: Vec<(f64, usize)> = solid_surface
                .iter()
                .filter(|n| !claimed_solid.contains(n))
                .map(|&n| (v3::distance(problem.mesh.nodes[n], p), n))
                .filter(|(d, _)| *d <= 10.0 * (radius + tolerance))
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let under = near
                .iter()
                .take_while(|(d, _)| *d <= radius + tolerance)
                .count();
            let touches = near.first().is_some_and(|(d, _)| *d <= radius + tolerance);
            if touches {
                let take = if under >= 4 { under } else { near.len().min(6) };
                for &(_, node) in &near[..take] {
                    solid_slaves.push(node);
                    claimed_solid.insert(node);
                }
            }
        }
        structural_slaves.sort_unstable();
        structural_slaves.dedup();
        claimed_structural.insert(master);
        claimed_structural.extend(structural_slaves.iter().copied());
        if !structural_slaves.is_empty() {
            coupling_count += 1;
            problem.couplings.push(Coupling {
                name: format!("Joint {coupling_count}"),
                node: master,
                target: CouplingTarget::Nodes(structural_slaves),
                distributing: false,
            });
        }
        if !solid_slaves.is_empty() {
            coupling_count += 1;
            // Spread over the solid's face (it keeps its own shape), unless
            // a support holds the joint's node itself.
            problem.couplings.push(Coupling {
                name: format!("Joint {coupling_count}"),
                node: master,
                target: CouplingTarget::SolidNodes(solid_slaves),
                distributing: !held_structural.contains(&master),
            });
        }
    }
    // Shells' free edges on solids.
    if has_solids {
        for shell in &shells {
            for local in shell.shape.boundary_nodes() {
                let node = shell.nodes[local];
                if claimed_structural.contains(&node) && !is_master(&problem, node) {
                    continue;
                }
                let p = problem.nodes[node];
                let reach = 0.75 * shell.thickness + tolerance;
                let slaves: Vec<usize> = solid_surface
                    .iter()
                    .copied()
                    .filter(|n| {
                        !claimed_solid.contains(n)
                            && v3::distance(problem.mesh.nodes[*n], p) <= reach
                    })
                    .collect();
                if slaves.is_empty() {
                    continue;
                }
                claimed_solid.extend(slaves.iter().copied());
                coupling_count += 1;
                problem.couplings.push(Coupling {
                    name: format!("Edge {coupling_count}"),
                    node,
                    target: CouplingTarget::SolidNodes(slaves),
                    distributing: false,
                });
            }
        }
    }
    Ok(Built {
        problem,
        beams,
        shells,
        support_names,
    })
}

/// A member's joins: (its end, the other member, the distance along it).
type Joins = [((usize, usize), (usize, f64))];

/// Each member's ends pinned or not (mitcad#4809): an end at a joint of
/// BUILD as the joint says (rigid or pinned; one that lets the parts slide
/// is refused in words), the others as the member is marked. A joint of two
/// members acts on the end of the member it places where that end meets
/// the other member, else on the other's end where it meets this one's
/// side; a joint of a member and a shell or a solid body on the member's
/// end nearest that body.
fn joint_ends(
    idealised: &[IdealisedBody],
    beams: &[BeamPart],
    shells: &[ShellPart],
    joins: &Joins,
    problem: &StructuralProblem,
    tolerance: f64,
) -> Result<Vec<[bool; 2]>, String> {
    let mut ends: Vec<[bool; 2]> = beams
        .iter()
        .map(|beam| {
            let marked = matches!(
                idealised[beam.body].kind,
                Idealisation::Beam { pinned: true, .. }
            );
            [marked, marked]
        })
        .collect();
    let node_bodies = problem.mesh.node_bodies();
    for (a, beam) in beams.iter().enumerate() {
        for joint in &idealised[beam.body].joints {
            let at: Option<(usize, usize)> = match joint.other {
                JointOther::Idealised(other) => match beams.iter().position(|b| b.body == other) {
                    Some(b) => joins
                        .iter()
                        .find(|((m, _), (o, _))| *m == a && *o == b)
                        .or_else(|| joins.iter().find(|((m, _), (o, _))| *m == b && *o == a))
                        .map(|((m, e), _)| (*m, *e)),
                    None => shells.iter().find(|s| s.body == other).and_then(|shell| {
                        nearest_end(
                            beam,
                            shell.nodes.iter().map(|&n| problem.nodes[n]),
                            shell.thickness + tolerance,
                        )
                        .map(|end| (a, end))
                    }),
                },
                JointOther::Solid(body) => nearest_end(
                    beam,
                    problem
                        .mesh
                        .nodes
                        .iter()
                        .zip(&node_bodies)
                        .filter(|(_, b)| **b == body)
                        .map(|(p, _)| *p),
                    tolerance,
                )
                .map(|end| (a, end)),
            };
            // A joint of parts whose members do not meet joins nothing.
            let Some((member, end)) = at else {
                continue;
            };
            match joint.connection {
                Connection::Rigid => ends[member][end] = false,
                Connection::Pinned => ends[member][end] = true,
                Connection::Sliding => {
                    return Err(format!(
                        "joint {} lets {} slide on the part it is joined to: a beam is joined rigidly or pinned only",
                        joint.name, idealised[beam.body].name
                    ));
                }
            }
        }
    }
    Ok(ends)
}

/// The end of a member within its section's reach and `reach` of the
/// points, the nearer one when both are.
fn nearest_end(beam: &BeamPart, points: impl Iterator<Item = Vec3>, reach: f64) -> Option<usize> {
    let (start, end) = (beam.shape.start(), beam.shape.end());
    let mut nearest = [f64::INFINITY; 2];
    for p in points {
        nearest[0] = nearest[0].min(v3::distance(p, start));
        nearest[1] = nearest[1].min(v3::distance(p, end));
    }
    let limit = beam.shape.radius + reach;
    match (nearest[0] <= limit, nearest[1] <= limit) {
        (true, true) => Some(usize::from(nearest[1] < nearest[0])),
        (true, false) => Some(0),
        (false, true) => Some(1),
        (false, false) => None,
    }
}

fn is_master(problem: &StructuralProblem, node: usize) -> bool {
    problem.couplings.iter().any(|c| c.node == node)
}

/// The structural nodes a support or load picks on a beam or shell body.
#[allow(clippy::too_many_arguments)]
fn picked_nodes(
    owner: &str,
    problem: &StructuralProblem,
    beams: &[BeamPart],
    shells: &[ShellPart],
    idealised: &[IdealisedBody],
    body: usize,
    faces: &[usize],
    edge_points: &[Vec3],
) -> Result<Vec<usize>, String> {
    let mut nodes = Vec::new();
    if let Some(beam) = beams.iter().find(|b| b.body == body) {
        let all: Vec<usize> = beam.nodes.iter().map(|n| n.0).collect();
        for &face in faces {
            match beam_end(&idealised[body], &beam.shape, face) {
                Some(0) => nodes.push(all[0]),
                Some(_) => nodes.push(all[all.len() - 1]),
                None => nodes.extend_from_slice(&all),
            }
        }
        for p in edge_points {
            nodes.extend(nearest_node(problem, &all, *p));
        }
    } else if let Some(shell) = shells.iter().find(|s| s.body == body) {
        if !edge_points.is_empty() {
            return Err(format!("{owner}: pick a face of a shell, not an edge"));
        }
        for &face in faces {
            nodes.extend(shell_face_nodes(&idealised[body], shell, face));
        }
    }
    nodes.sort_unstable();
    nodes.dedup();
    if nodes.is_empty() {
        return Err(format!(
            "{owner} selects nothing of {}",
            idealised[body].name
        ));
    }
    Ok(nodes)
}

/// A shell's face's mid-surface nodes: a side's under it, a thin edge's
/// along it.
fn shell_face_nodes(body: &IdealisedBody, shell: &ShellPart, face: usize) -> Vec<usize> {
    let face = face as u32;
    let top = shell
        .shape
        .pairs
        .iter()
        .find(|(t, b)| *t == face || *b == face)
        .map(|(t, _)| *t);
    match top {
        Some(top) => {
            let mut nodes: Vec<usize> = shell
                .shape
                .quads
                .iter()
                .zip(&shell.shape.quad_faces)
                .filter(|(_, f)| **f == top)
                .flat_map(|(q, _)| q.map(|i| shell.nodes[i]))
                .collect();
            nodes.sort_unstable();
            nodes.dedup();
            nodes
        }
        None => {
            let t = &body.analysis.surface.triangulation;
            let data = face_data(t, body.analysis.surface.surfaces.len());
            let Some(edge) = data.get(face as usize) else {
                return Vec::new();
            };
            let reach = 0.6 * shell.thickness;
            shell
                .shape
                .boundary_nodes()
                .into_iter()
                .filter(|&i| distance_to_face(t, edge, shell.shape.points[i]) <= reach)
                .map(|i| shell.nodes[i])
                .collect()
        }
    }
}

/// The solver's loads of a study load's part on a beam or shell body, whose
/// faces and edges take `shares` of the load's total.
#[allow(clippy::too_many_arguments)]
fn structural_loads(
    owner: &str,
    name: &str,
    kind: &LoadSpec,
    problem: &StructuralProblem,
    beams: &[BeamPart],
    shells: &[ShellPart],
    idealised: &[IdealisedBody],
    body: usize,
    faces: &[usize],
    edge_points: &[Vec3],
    shares: &MemberShares,
) -> Result<Vec<StructuralLoad>, String> {
    let not_here = || format!("{owner}: gravity loads every body; pick no faces for it");
    // Refused with the study (`check_idealisations`).
    let turning = || format!("{owner}: it acts on solid bodies only");
    let mut out = Vec::new();
    if let Some(beam) = beams.iter().find(|b| b.body == body) {
        let all: Vec<usize> = beam.nodes.iter().map(|n| n.0).collect();
        let length = beam.shape.to - beam.shape.from;
        let t = &idealised[body].analysis.surface.triangulation;
        for (&face, &share) in faces.iter().zip(&shares.faces) {
            let end = beam_end(&idealised[body], &beam.shape, face);
            let nodes = match end {
                Some(0) => vec![all[0]],
                Some(_) => vec![all[all.len() - 1]],
                None => all.clone(),
            };
            // Moments and remote loads (mitcad#4809): the force shared by
            // the face's nodes (an end's, or every node of the member), the
            // moment about their middle with it.
            let force = match kind {
                LoadSpec::Force { force } => v3::scale(*force, share),
                LoadSpec::Pressure { pressure, .. } => pressure_force(t, face, *pressure),
                // A beam does not see its section: a bearing load is its
                // force, at its end or along it.
                LoadSpec::Bearing { force, .. } => v3::scale(*force, share),
                LoadSpec::Moment { axis, moment } => {
                    let couple =
                        v3::scale(v3::unit(axis.direction).unwrap_or([0.0; 3]), moment * share);
                    out.push(node_loads(&nodes, name, [0.0; 3], couple));
                    continue;
                }
                LoadSpec::Remote {
                    point,
                    force,
                    moment,
                } => {
                    let force = v3::scale(*force, share);
                    let centre = centre_of(problem, &nodes);
                    let couple = v3::add(
                        v3::scale(*moment, share),
                        v3::cross(v3::sub(*point, centre), force),
                    );
                    out.push(node_loads(&nodes, name, force, couple));
                    continue;
                }
                LoadSpec::Gravity { .. } => return Err(not_here()),
                LoadSpec::Rotation { .. }
                | LoadSpec::Propeller { .. }
                | LoadSpec::Aircraft { .. } => return Err(turning()),
                // Its weight comes with gravity (`build`).
                LoadSpec::PointMass { .. } => continue,
            };
            match end {
                Some(_) => out.push(StructuralLoad::Nodes {
                    name: name.to_owned(),
                    nodes,
                    force,
                    moment: [0.0; 3],
                }),
                None => out.push(StructuralLoad::Members {
                    name: name.to_owned(),
                    members: vec![beam.member],
                    per_length: v3::scale(force, 1.0 / length),
                }),
            }
        }
        for p in edge_points {
            let LoadSpec::Force { force } = kind else {
                return Err(format!(
                    "{owner}: an edge of a beam takes a force only; pick a face for this load"
                ));
            };
            out.extend(
                nearest_node(problem, &all, *p).map(|node| StructuralLoad::Nodes {
                    name: name.to_owned(),
                    nodes: vec![node],
                    force: v3::scale(*force, shares.edge),
                    moment: [0.0; 3],
                }),
            );
        }
    } else if let Some(shell) = shells.iter().find(|s| s.body == body) {
        if !edge_points.is_empty() {
            return Err(format!("{owner}: pick a face of a shell, not an edge"));
        }
        for (&face, &share) in faces.iter().zip(&shares.faces) {
            let face32 = face as u32;
            let pair = shell
                .shape
                .pairs
                .iter()
                .find(|(t, b)| *t == face32 || *b == face32)
                .copied();
            let elements: Vec<usize> = match pair {
                Some((top, _)) => shell
                    .shape
                    .quad_faces
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| **f == top)
                    .map(|(i, _)| shell.first_element + i)
                    .collect(),
                None => Vec::new(),
            };
            match (kind, pair) {
                (LoadSpec::Pressure { pressure, .. }, Some((top, _))) => {
                    out.push(StructuralLoad::ShellPressure {
                        name: name.to_owned(),
                        elements,
                        pressure: if top == face32 { *pressure } else { -pressure },
                    });
                }
                (LoadSpec::Force { force }, Some(_)) => out.push(StructuralLoad::ShellForce {
                    name: name.to_owned(),
                    elements,
                    force: v3::scale(*force, share),
                }),
                (LoadSpec::Force { force }, None) => {
                    let nodes = shell_face_nodes(&idealised[body], shell, face);
                    if nodes.is_empty() {
                        return Err(format!(
                            "{owner} selects nothing of {}",
                            idealised[body].name
                        ));
                    }
                    out.push(StructuralLoad::Nodes {
                        name: name.to_owned(),
                        nodes,
                        force: v3::scale(*force, share),
                        moment: [0.0; 3],
                    });
                }
                (LoadSpec::Pressure { .. }, None) => {
                    return Err(format!(
                        "{owner}: a pressure on a shell's thin edge: use a force"
                    ));
                }
                (LoadSpec::Gravity { .. }, _) => return Err(not_here()),
                (LoadSpec::PointMass { .. }, _) => {}
                (
                    LoadSpec::Rotation { .. }
                    | LoadSpec::Propeller { .. }
                    | LoadSpec::Aircraft { .. },
                    _,
                ) => {
                    return Err(turning());
                }
                // Moments, remote and bearing loads (mitcad#4809): on the
                // face's mid-surface nodes.
                (
                    LoadSpec::Moment { .. } | LoadSpec::Remote { .. } | LoadSpec::Bearing { .. },
                    _,
                ) => {
                    let nodes = shell_face_nodes(&idealised[body], shell, face);
                    if nodes.is_empty() {
                        return Err(format!(
                            "{owner} selects nothing of {}",
                            idealised[body].name
                        ));
                    }
                    out.push(match kind {
                        LoadSpec::Moment { axis, moment } => {
                            let couple = v3::scale(
                                v3::unit(axis.direction).unwrap_or([0.0; 3]),
                                moment * share,
                            );
                            spread_on_nodes(name, problem, &nodes, [0.0; 3], couple)
                        }
                        LoadSpec::Remote {
                            point,
                            force,
                            moment,
                        } => {
                            let force = v3::scale(*force, share);
                            let centre = centre_of(problem, &nodes);
                            let couple = v3::add(
                                v3::scale(*moment, share),
                                v3::cross(v3::sub(*point, centre), force),
                            );
                            spread_on_nodes(name, problem, &nodes, force, couple)
                        }
                        LoadSpec::Bearing { axis, force } => {
                            let t = &idealised[body].analysis.surface.triangulation;
                            let away = faces_away(t, face, axis);
                            let force = v3::scale(*force, share);
                            bearing_on_nodes(name, problem, &nodes, axis, force, away)
                                .ok_or_else(|| {
                                    format!(
                                        "{owner}: no part of the face of {} faces the bearing load's direction",
                                        idealised[body].name
                                    )
                                })?
                        }
                        _ => unreachable!("moments, remote and bearing loads only"),
                    });
                }
            }
        }
    }
    Ok(out)
}

/// The middle of structural nodes.
fn centre_of(problem: &StructuralProblem, nodes: &[usize]) -> Vec3 {
    let mut centre = [0.0; 3];
    for &node in nodes {
        centre = v3::add_scaled(centre, problem.nodes[node], 1.0 / nodes.len().max(1) as f64);
    }
    centre
}

/// A force and a moment (about the nodes' middle) shared equally by a
/// beam's nodes as nodal forces and moments (mitcad#4809): the shares of
/// the force have no moment about the nodes' middle, so the moment is
/// carried whole.
fn node_loads(nodes: &[usize], name: &str, force: Vec3, moment: Vec3) -> StructuralLoad {
    let n = nodes.len().max(1) as f64;
    let (f, m) = (v3::scale(force, 1.0 / n), v3::scale(moment, 1.0 / n));
    StructuralLoad::NodeForces {
        name: name.to_owned(),
        forces: nodes
            .iter()
            .map(|&node| (node, [f[0], f[1], f[2], m[0], m[1], m[2]]))
            .collect(),
    }
}

/// A force and a moment (about the nodes' middle) spread over a shell's
/// nodes (mitcad#4809): the force shared equally, the moment as forces
/// square to the nodes' offsets from their middle, `ω × r` with
/// `Σ r × (ω × r) = M`; the part of the moment about a line the nodes lie
/// along (which forces cannot carry) as nodal moments shared equally.
fn spread_on_nodes(
    name: &str,
    problem: &StructuralProblem,
    nodes: &[usize],
    force: Vec3,
    moment: Vec3,
) -> StructuralLoad {
    let n = nodes.len().max(1) as f64;
    let centre = centre_of(problem, nodes);
    let mut s = [0.0; 9];
    for &node in nodes {
        let r = v3::sub(problem.nodes[node], centre);
        let rr = v3::dot(r, r);
        for a in 0..3 {
            for b in 0..3 {
                s[3 * a + b] += if a == b { rr } else { 0.0 } - r[a] * r[b];
            }
        }
    }
    let (values, vectors) = mitcad_fea::linalg::symmetric_eigen(&s, 3);
    let largest = values.iter().copied().fold(0.0f64, f64::max);
    let mut omega = [0.0; 3];
    let mut nodal = [0.0; 3];
    for (value, vector) in values.iter().zip(&vectors) {
        let v = [vector[0], vector[1], vector[2]];
        let along = v3::dot(moment, v);
        if largest > 0.0 && *value > 1e-9 * largest {
            omega = v3::add_scaled(omega, v, along / value);
        } else {
            nodal = v3::add_scaled(nodal, v, along / n);
        }
    }
    StructuralLoad::NodeForces {
        name: name.to_owned(),
        forces: nodes
            .iter()
            .map(|&node| {
                let r = v3::sub(problem.nodes[node], centre);
                let f = v3::add(v3::scale(force, 1.0 / n), v3::cross(omega, r));
                (node, [f[0], f[1], f[2], nodal[0], nodal[1], nodal[2]])
            })
            .collect(),
    }
}

/// Whether a face of a body looks away from an axis (a shaft's or a tube's
/// outside), by its outward normals; a thin edge square to the axis does not.
pub(super) fn faces_away(t: &Triangulation, face: usize, axis: &super::AxisSpec) -> bool {
    let Some(along) = v3::unit(axis.direction) else {
        return false;
    };
    let (mut away, mut size) = (0.0, 0.0);
    for (tri, _) in t
        .triangles
        .iter()
        .zip(&t.faces)
        .filter(|(_, f)| **f as usize == face)
    {
        let [a, b, c] = tri.map(|v| t.points[v as usize]);
        let middle = v3::scale(v3::add(v3::add(a, b), c), 1.0 / 3.0);
        let normal = v3::cross(v3::sub(b, a), v3::sub(c, a));
        size += v3::norm(normal);
        if let Some(radial) = radial_of(axis.origin, along, middle) {
            away += v3::dot(normal, radial);
        }
    }
    away > 0.1 * size
}

/// A bearing load on a shell's nodes (mitcad#4809): the force shared by
/// the nodes on the side of the axis that is pressed, each by how squarely
/// it faces the force (a cosine, as the solid's bearing load); None when no
/// node faces it. A hole is pressed on the side the force pushes towards, a
/// face that looks `away` from the axis on the other side.
fn bearing_on_nodes(
    name: &str,
    problem: &StructuralProblem,
    nodes: &[usize],
    axis: &super::AxisSpec,
    force: Vec3,
    away: bool,
) -> Option<StructuralLoad> {
    let a = v3::unit(axis.direction)?;
    // The force square to the axis.
    let across = v3::add_scaled(force, a, -v3::dot(force, a));
    let direction = v3::scale(v3::unit(across)?, if away { -1.0 } else { 1.0 });
    let weights: Vec<f64> = nodes
        .iter()
        .map(|&node| {
            let d = v3::sub(problem.nodes[node], axis.origin);
            v3::unit(v3::add_scaled(d, a, -v3::dot(d, a)))
                .map_or(0.0, |radial| v3::dot(radial, direction).max(0.0))
        })
        .collect();
    let total: f64 = weights.iter().sum();
    if total.is_nan() || total <= 0.0 {
        return None;
    }
    Some(StructuralLoad::NodeForces {
        name: name.to_owned(),
        forces: nodes
            .iter()
            .zip(&weights)
            .filter(|(_, w)| **w > 0.0)
            .map(|(&node, w)| {
                let f = v3::scale(force, w / total);
                (node, [f[0], f[1], f[2], 0.0, 0.0, 0.0])
            })
            .collect(),
    })
}

/// The direction of a point from an axis, square to it.
fn radial_of(origin: Vec3, axis: Vec3, p: Vec3) -> Option<Vec3> {
    let d = v3::sub(p, origin);
    v3::unit(v3::add_scaled(d, axis, -v3::dot(d, axis)))
}

/// A face's normal at a point of it: a plane's, a cylinder's radial
/// direction there, else the face's mean normal.
fn surface_normal(surface: &FaceSurface, face_normal: Vec3, p: Vec3) -> Vec3 {
    match surface {
        FaceSurface::Plane { normal, .. } => v3::unit(*normal).unwrap_or(face_normal),
        FaceSurface::Cylinder { origin, axis, .. } => v3::unit(*axis)
            .and_then(|a| radial_of(*origin, a, p))
            .unwrap_or(face_normal),
        _ => face_normal,
    }
}

/// The directions a frictionless support or a pin holds a face's point in
/// (mitcad#4809): a frictionless face's normal; a pin's radial and
/// tangential directions about its axis and the axis, as it holds them.
fn held_directions(
    kind: &SupportSpec,
    surface: &FaceSurface,
    face_normal: Vec3,
    p: Vec3,
) -> Vec<Vec3> {
    match kind {
        SupportSpec::Frictionless => vec![surface_normal(surface, face_normal, p)],
        SupportSpec::Pin {
            axis,
            radial,
            tangential,
            axial,
        } => {
            let Some(a) = v3::unit(axis.direction) else {
                return Vec::new();
            };
            let mut out = Vec::new();
            if let Some(r) = radial_of(axis.origin, a, p) {
                if *radial {
                    out.push(r);
                }
                if *tangential {
                    out.push(v3::cross(a, r));
                }
            }
            if *axial {
                out.push(a);
            }
            out
        }
        _ => Vec::new(),
    }
}

/// The points of a picked face of a beam or shell body, each with the
/// structural node that carries it (mitcad#4809): a beam's end face's
/// points its end node's, a side face's each its nearest node's along the
/// member; for a shell, each mid-surface node under the face, at half the
/// thickness to either side along the shell's normal there.
fn face_points(
    body: &IdealisedBody,
    beams: &[BeamPart],
    shells: &[ShellPart],
    problem: &StructuralProblem,
    index: usize,
    face: usize,
) -> Vec<(usize, Vec3)> {
    let t = &body.analysis.surface.triangulation;
    if let Some(beam) = beams.iter().find(|b| b.body == index) {
        let mut points: Vec<u32> = t
            .triangles
            .iter()
            .zip(&t.faces)
            .filter(|(_, f)| **f as usize == face)
            .flat_map(|(tri, _)| *tri)
            .collect();
        points.sort_unstable();
        points.dedup();
        let end = beam_end(body, &beam.shape, face);
        return points
            .into_iter()
            .map(|p| {
                let point = t.points[p as usize];
                let node = match end {
                    Some(0) => beam.nodes[0].0,
                    Some(_) => beam.nodes[beam.nodes.len() - 1].0,
                    None => {
                        let along = beam.shape.along(point);
                        beam.nodes
                            .iter()
                            .min_by(|a, b| (a.1 - along).abs().total_cmp(&(b.1 - along).abs()))
                            .map_or(beam.nodes[0].0, |n| n.0)
                    }
                };
                (node, point)
            })
            .collect();
    }
    let Some(shell) = shells.iter().find(|s| s.body == index) else {
        return Vec::new();
    };
    let normals = shell_normals(&shell.shape);
    let local: HashMap<usize, usize> = shell
        .nodes
        .iter()
        .enumerate()
        .map(|(i, &node)| (node, i))
        .collect();
    shell_face_nodes(body, shell, face)
        .into_iter()
        .flat_map(|node| {
            let d = local.get(&node).map_or([0.0; 3], |&i| normals[i]);
            let p = problem.nodes[node];
            [-0.5, 0.5].map(|side| (node, v3::add_scaled(p, d, side * shell.thickness)))
        })
        .collect()
}

/// Each mid-surface point's normal: its quadrilaterals' (the cross of
/// their diagonals) added up.
fn shell_normals(shape: &ShellShape) -> Vec<Vec3> {
    let mut normals = vec![[0.0; 3]; shape.points.len()];
    for q in &shape.quads {
        let [a, b, c, d] = q.map(|i| shape.points[i]);
        let n = v3::cross(v3::sub(c, a), v3::sub(d, b));
        for &i in q {
            normals[i] = v3::add(normals[i], n);
        }
    }
    normals
        .into_iter()
        .map(|n| v3::unit(n).unwrap_or([0.0, 0.0, 1.0]))
        .collect()
}

/// The rows a support other than a Fixed one or a displacement along the
/// global axes holds a beam or shell body's nodes by (mitcad#4809): a
/// frictionless face each of its points along the face's normal, a pin
/// each point of its face radially, tangentially and along its axis as it
/// holds them (each point carried by its node, so that the face is held
/// as the node turns it too); a displacement along other axes each picked
/// node along the axes it holds (by 0 only).
#[allow(clippy::too_many_arguments)]
fn held_rows(
    owner: &str,
    kind: &SupportSpec,
    problem: &StructuralProblem,
    beams: &[BeamPart],
    shells: &[ShellPart],
    idealised: &[IdealisedBody],
    body: usize,
    faces: &[usize],
    edge_points: &[Vec3],
) -> Result<Vec<(usize, [f64; 6])>, String> {
    let mut rows = Vec::new();
    let row = |node: usize, p: Vec3, e: Vec3| -> (usize, [f64; 6]) {
        let q = v3::cross(v3::sub(p, problem.nodes[node]), e);
        (node, [e[0], e[1], e[2], q[0], q[1], q[2]])
    };
    match kind {
        SupportSpec::Displacement { axes, x, y, z } => {
            let values = [*x, *y, *z];
            if values.iter().flatten().any(|v| *v != 0.0) {
                return Err(format!(
                    "{owner}: a beam or shell is moved along other axes than the global ones by 0 only"
                ));
            }
            let nodes = picked_nodes(
                owner,
                problem,
                beams,
                shells,
                idealised,
                body,
                faces,
                edge_points,
            )?;
            for node in nodes {
                for (k, value) in values.iter().enumerate() {
                    if value.is_some() {
                        rows.push(row(node, problem.nodes[node], axes[k]));
                    }
                }
            }
        }
        SupportSpec::Frictionless | SupportSpec::Pin { .. } => {
            if !edge_points.is_empty() {
                return Err(format!(
                    "{owner}: pick faces of a beam or shell for this support, not edges"
                ));
            }
            let analysis = &idealised[body].analysis;
            let data = face_data(
                &analysis.surface.triangulation,
                analysis.surface.surfaces.len(),
            );
            for &face in faces {
                let (Some(surface), Some(face_data)) =
                    (analysis.surface.surfaces.get(face), data.get(face))
                else {
                    continue;
                };
                for (node, p) in face_points(&idealised[body], beams, shells, problem, body, face) {
                    for e in held_directions(kind, surface, face_data.normal, p) {
                        rows.push(row(node, p, e));
                    }
                }
            }
        }
        // Fixed supports and displacements along the global axes hold the
        // nodes themselves (`picked_nodes`); an elastic support is refused
        // before (`conditions::refused_on_member`).
        SupportSpec::Fixed | SupportSpec::Elastic { .. } => {}
    }
    if rows.is_empty() {
        return Err(format!(
            "{owner} selects nothing of {} that it can hold",
            idealised[body].name
        ));
    }
    Ok(rows)
}

// ---------------------------------------------------------------------
// Solving and the results.

/// A shell body whose mid-surface cannot be found, in words; `None` when
/// it can be (or the body is no shell).
pub fn stays_solid(
    body: &AnalysisBody,
    kind: Idealisation,
    sheet: Option<&SheetMidSurface>,
) -> Option<String> {
    let Idealisation::Shell { thickness } = kind else {
        return None;
    };
    let size = body
        .sizes
        .max_size
        .unwrap_or_else(|| body.surface.triangulation.diagonal() / 20.0);
    // A sheet metal body's own thickness (mitcad#4809).
    let thickness = match shell_thickness(thickness, sheet) {
        Ok(thickness) => thickness,
        Err(why) => return Some(why),
    };
    shell_shape(body, thickness, size, sheet).err()
}

/// Solves a study with beams or shells: its solid bodies meshed already,
/// its beam and shell bodies from their surfaces. `notes` (bodies that
/// stay solid) go with the mesh's information.
pub fn solve_structural(
    study: &SimulationStudy,
    key: String,
    solids: Vec<BodyInput>,
    idealised: Vec<IdealisedBody>,
    mesh_info: String,
    notes: Vec<String>,
    control: &Control,
) -> Result<mitcad_fea::store::StoredResults, String> {
    let names: Vec<String> = solids.iter().map(|b| b.name.clone()).collect();
    let built = build(study, solids, &idealised, control)?;
    let solved = mitcad_fea::solve_structure(&built.problem, &solver_settings(study), control)
        .map_err(|e| solve_error(e, SizedBy::Elements))?;
    let problem = &built.problem;
    // The solid bodies' cases as a static solution's.
    let mut cases = Vec::with_capacity(solved.cases.len());
    for case in &solved.cases {
        let mut reactions: Vec<mitcad_fea::Reaction> = Vec::new();
        for (name, reaction) in built.support_names.iter().zip(&case.reactions) {
            match reactions.iter_mut().find(|r| r.support == *name) {
                Some(r) => {
                    r.force = v3::add(r.force, reaction.force);
                    r.moment = v3::add(r.moment, reaction.moment);
                }
                None => reactions.push(mitcad_fea::Reaction {
                    support: name.clone(),
                    force: reaction.force,
                    moment: reaction.moment,
                }),
            }
        }
        cases.push(mitcad_fea::StaticResult {
            load_case: case.load_case.clone(),
            displacement: case.solid_displacement.clone(),
            strain: case.solid_element_strain.clone(),
            stress: case.solid_element_stress.clone(),
            reactions,
            iterations: 0,
            applied: case.applied,
        });
    }
    let structural = structural_results(&built, &idealised, &solved.cases);
    let mut info: serde_json::Value = if mesh_info.is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(&mesh_info).unwrap_or_else(|_| serde_json::json!({}))
    };
    // The joints of BUILD the members were joined by (mitcad#4809).
    let joints: Vec<serde_json::Value> = idealised
        .iter()
        .flat_map(|body| {
            let names = &names;
            let idealised = &idealised;
            body.joints.iter().map(move |joint| {
                let other = match joint.other {
                    JointOther::Idealised(k) => idealised[k].name.clone(),
                    JointOther::Solid(k) => names.get(k).cloned().unwrap_or_default(),
                };
                serde_json::json!({
                    "joint": joint.name,
                    "member": body.name,
                    "other": other,
                    "connection": joint.connection.as_str(),
                })
            })
        })
        .collect();
    info["beams_and_shells"] = serde_json::json!({
        "members": built.beams.len(),
        "beam_elements": problem.beams.len(),
        "shells": built.shells.len(),
        "shell_elements": problem.shells.len(),
        "couplings": problem.couplings.len(),
        "contacts": problem.contacts.len(),
        "joints": joints,
        "stays_solid": notes,
    });
    Ok(mitcad_fea::store::StoredResults {
        key,
        mesh: problem.mesh.clone(),
        bodies: names,
        mesh_info: info.to_string(),
        solution: mitcad_fea::StaticSolution {
            cases,
            method: solved.method,
            dofs: solved.dofs,
            memory: 0,
            device: solved.device.clone(),
            gpu_full: solved.gpu_full.clone(),
        },
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: Some(structural),
        // Topology optimisation (mitcad#3281).
        topology: None,
        printed: None,
        vibration: None,
        impact: None,
    })
}

fn lerp(a: &[f64], b: &[f64], s: f64) -> Vec<f64> {
    a.iter().zip(b).map(|(x, y)| x + s * (y - x)).collect()
}

fn structural_results(
    built: &Built,
    idealised: &[IdealisedBody],
    cases: &[StructuralCase],
) -> StructuralResults {
    let problem = &built.problem;
    let mut results = StructuralResults::default();
    for beam in &built.beams {
        let elements = beam.nodes.len() - 1;
        let mut per_case = Vec::with_capacity(cases.len());
        for case in cases {
            let mut stations = Vec::with_capacity(elements + 1);
            for k in 0..=elements {
                let (element, end) = if k == elements {
                    (beam.first_element + k - 1, 1)
                } else {
                    (beam.first_element + k, 0)
                };
                let node = beam.nodes[k].0;
                stations.push(MemberStation {
                    at: beam.nodes[k].1 - beam.shape.from,
                    forces: case.beam_forces[element][end],
                    stress: case.beam_stress[element][end],
                    displacement: case.nodes[node],
                });
            }
            per_case.push(stations);
        }
        // Its line and axes for its diagrams (mitcad#4809); its body's
        // points are set below.
        let section = &problem.sections[problem.members[beam.member].section];
        let axes = mitcad_fea::beam::BeamAxes::new(
            beam.shape.start(),
            beam.shape.end(),
            beam.shape.section_y,
            section,
        )
        .map_or([beam.shape.section_y, beam.shape.section_z()], |a| {
            [a.e1, a.e2]
        });
        results.members.push(MemberResults {
            name: idealised[beam.body].name.clone(),
            length: beam.shape.to - beam.shape.from,
            cases: per_case,
            start: beam.shape.start(),
            end: beam.shape.end(),
            axes,
            surface: [0, 0],
        });
    }
    let node_stress: Vec<Vec<Option<[SymTensor; 2]>>> = cases
        .iter()
        .map(|case| case.shell_node_stress(problem))
        .collect();
    for shell in &built.shells {
        let range = shell.first_element..shell.first_element + shell.shape.quads.len();
        let summaries = cases
            .iter()
            .map(|case| {
                let mut summary = ShellSummary::default();
                for stresses in &case.shell_stress[range.clone()] {
                    for corner in stresses {
                        for (largest, stress) in summary.max_von_mises.iter_mut().zip(corner) {
                            *largest = largest.max(stress.von_mises());
                        }
                    }
                }
                for &node in &shell.nodes {
                    let d = case.nodes[node];
                    summary.max_displacement =
                        summary.max_displacement.max(v3::norm([d[0], d[1], d[2]]));
                }
                summary
            })
            .collect();
        results.shells.push(ShellResults {
            name: idealised[shell.body].name.clone(),
            thickness: shell.thickness,
            cases: summaries,
        });
    }
    // The bodies' own surfaces, coloured.
    results.cases = vec![DisplayCase::default(); cases.len()];
    for (index, beam) in built.beams.iter().enumerate() {
        let t = &idealised[beam.body].analysis.surface.triangulation;
        let offset = results.points.len() as u32;
        results.points.extend_from_slice(&t.points);
        results.members[index].surface = [offset, results.points.len() as u32];
        results
            .triangles
            .extend(t.triangles.iter().map(|tri| tri.map(|i| i + offset)));
        let section = &problem.sections[problem.members[beam.member].section];
        for (c, case) in cases.iter().enumerate() {
            for p in &t.points {
                let (u, s) = beam_point(beam, section, case, *p);
                results.cases[c].displacement.push(u);
                results.cases[c].stress.push(s);
            }
        }
    }
    for shell in &built.shells {
        let body = &idealised[shell.body];
        let t = &body.analysis.surface.triangulation;
        let offset = results.points.len() as u32;
        results.points.extend_from_slice(&t.points);
        results
            .triangles
            .extend(t.triangles.iter().map(|tri| tri.map(|i| i + offset)));
        // Each surface point's side: 1 on a top face, 0 on a bottom face,
        // none on a thin edge.
        let mut side: Vec<Option<usize>> = vec![None; t.points.len()];
        for (i, tri) in t.triangles.iter().enumerate() {
            let f = t.faces[i];
            let s = if shell.shape.pairs.iter().any(|p| p.0 == f) {
                Some(1)
            } else if shell.shape.pairs.iter().any(|p| p.1 == f) {
                Some(0)
            } else {
                None
            };
            for &v in tri {
                if s.is_some() && side[v as usize].is_none() {
                    side[v as usize] = s;
                }
            }
        }
        let grid = Grid::new(&shell.shape.points, shell.thickness.max(1e-6) * 4.0);
        for (c, case) in cases.iter().enumerate() {
            for (i, p) in t.points.iter().enumerate() {
                let local = grid.nearest(&shell.shape.points, *p);
                let node = shell.nodes[local];
                let d = case.nodes[node];
                let r = v3::sub(*p, problem.nodes[node]);
                let theta = [d[3], d[4], d[5]];
                let u = v3::add([d[0], d[1], d[2]], v3::cross(theta, r));
                let stress = match node_stress[c][node] {
                    Some(s) => match side[i] {
                        Some(k) => s[k],
                        None => SymTensor(std::array::from_fn(|j| (s[0].0[j] + s[1].0[j]) / 2.0)),
                    },
                    None => SymTensor::default(),
                };
                results.cases[c].displacement.push(u);
                results.cases[c].stress.push(stress);
            }
        }
    }
    results
}

/// A beam body's surface point's displacement (the section moving
/// rigidly with the member) and stress: the axial and bending stress there
/// along the member, with the section's largest shear stress of the torque
/// and the shear forces around it. That is exact on a twisted round bar's
/// surface; elsewhere it is not less than the stress there, as the
/// station's own equivalent stress.
fn beam_point(
    beam: &BeamPart,
    section: &SectionProperties,
    case: &StructuralCase,
    p: Vec3,
) -> (Vec3, SymTensor) {
    let along = beam.shape.along(p).clamp(beam.shape.from, beam.shape.to);
    let k = beam
        .nodes
        .windows(2)
        .position(|w| along <= w[1].1)
        .unwrap_or(beam.nodes.len() - 2);
    let (a, b) = (beam.nodes[k], beam.nodes[k + 1]);
    let s = if b.1 > a.1 {
        ((along - a.1) / (b.1 - a.1)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let d = lerp(&case.nodes[a.0], &case.nodes[b.0], s);
    let axis_point = v3::add_scaled(beam.shape.centre, beam.shape.axis, along);
    let r = v3::sub(p, axis_point);
    let u = v3::add([d[0], d[1], d[2]], v3::cross([d[3], d[4], d[5]], r));
    let element = beam.first_element + k;
    let f0 = case.beam_forces[element][0];
    let f1 = case.beam_forces[element][1];
    let axial = f0.axial + s * (f1.axial - f0.axial);
    let m1 = f0.bending[0] + s * (f1.bending[0] - f0.bending[0]);
    let m2 = f0.bending[1] + s * (f1.bending[1] - f0.bending[1]);
    let point = [
        v3::dot(r, beam.shape.section_y),
        v3::dot(r, beam.shape.section_z()),
    ];
    let [pu, pv] = section.principal_coordinates(point);
    let sigma =
        axial / section.area + m1 * pv / section.principal[0] - m2 * pu / section.principal[1];
    let x = beam.shape.axis;
    // The section's largest shear stress, around the member as its torque
    // turns.
    let [t0, t1] = case.beam_stress[element];
    let torsion = f0.torsion + s * (f1.torsion - f0.torsion);
    let tau = (t0.shear + s * (t1.shear - t0.shear)).copysign(torsion);
    let t = v3::unit(v3::cross(x, r)).unwrap_or(beam.shape.section_y);
    let stress = SymTensor([
        sigma * x[0] * x[0] + 2.0 * tau * x[0] * t[0],
        sigma * x[1] * x[1] + 2.0 * tau * x[1] * t[1],
        sigma * x[2] * x[2] + 2.0 * tau * x[2] * t[2],
        sigma * x[0] * x[1] + tau * (x[0] * t[1] + x[1] * t[0]),
        sigma * x[1] * x[2] + tau * (x[1] * t[2] + x[2] * t[1]),
        sigma * x[2] * x[0] + tau * (x[2] * t[0] + x[0] * t[2]),
    ]);
    (u, stress)
}

/// Points in cells, for the nearest of them.
struct Grid {
    cell: f64,
    cells: HashMap<[i64; 3], Vec<usize>>,
}

impl Grid {
    fn key(&self, p: Vec3) -> [i64; 3] {
        p.map(|c| (c / self.cell).floor() as i64)
    }

    fn new(points: &[Vec3], cell: f64) -> Self {
        let mut grid = Grid {
            cell,
            cells: HashMap::new(),
        };
        for (i, p) in points.iter().enumerate() {
            let key = grid.key(*p);
            grid.cells.entry(key).or_default().push(i);
        }
        grid
    }

    /// The nearest point to `p` (rings of cells outwards until one is
    /// found and the next ring cannot hold a nearer one).
    fn nearest(&self, points: &[Vec3], p: Vec3) -> usize {
        let centre = self.key(p);
        let mut best: Option<(usize, f64)> = None;
        for ring in 0..64i64 {
            for dx in -ring..=ring {
                for dy in -ring..=ring {
                    for dz in -ring..=ring {
                        if dx.abs().max(dy.abs()).max(dz.abs()) != ring {
                            continue;
                        }
                        let key = [centre[0] + dx, centre[1] + dy, centre[2] + dz];
                        for &i in self.cells.get(&key).map(Vec::as_slice).unwrap_or(&[]) {
                            let d = v3::distance(points[i], p);
                            if best.is_none_or(|(_, b)| d < b) {
                                best = Some((i, d));
                            }
                        }
                    }
                }
            }
            if let Some((_, d)) = best
                && d <= ring as f64 * self.cell
            {
                break;
            }
        }
        best.map_or(0, |(i, _)| i)
    }
}
