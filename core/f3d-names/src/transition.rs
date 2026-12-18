// SPDX-License-Identifier: MIT
//! The edges a fillet or chamfer rounds or bevels, proven from its history
//! step (mitcad#4375; the rules as the cadmpeg format description gives
//! them, CC BY 4.0, attributed to the cadmpeg project).
//!
//! The history holds the state before the item and the item's own state;
//! an entity keeps its number from one state to the next. A face of the
//! item's state is a **treatment face** when its surface is none of the
//! surfaces of the faces before: the rounding a fillet made, the bevel a
//! chamfer made. A face of the item's state **maps** to the face before it
//! that is the same entity on the same surface, else to the one face before
//! it on its surface; a face made again on a surface several faces before
//! share (the pieces of a split face) maps to the one piece no face of the
//! item's state keeps, or to the one of those that touched every face
//! beside it (mitcad#5287). The **supports** of a treatment face are the
//! faces beside it (across its edges) that map to a face before it; every edge
//! before the item that two supports of one treatment face share and that
//! the item's state no longer has is an edge the treatment replaced, unless
//! its two faces still meet in a new edge of the item's state (an edge the
//! treatment only made shorter is a new entity: it was trimmed, not
//! replaced), and when its geometry fits the treatment:
//!
//! - a cylinder (a constant-radius rounding of a straight edge): the edge
//!   runs along the cylinder's axis;
//! - a torus (the rounding of a circular edge): the edge runs round the
//!   torus' axis (its tangent is perpendicular to the axis);
//! - a plane, for a chamfer only, between two planar supports: the edge
//!   lies in a direction of the bevel plane. Its setbacks are the
//!   distances from the replaced edge to the bevel's edges on the two
//!   supports;
//! - a cone, for a chamfer only (the bevel of a circular edge, such as the
//!   rounded corner of a chamfer's tangent chain): the edge runs round the
//!   cone's axis;
//! - another surface (a variable or chord-length rounding, a curvature
//!   continuous one), for a fillet only: the one such edge its supports
//!   share.
//!
//! Directions agree within [`ANGLE`] (the description asks for `1e-9`; the
//! stored directions are unit vectors of the file's floating-point
//! geometry, and `1e-6` is a tenth of a micrometre across 100 mm). The
//! proof works on [`Topology`] and [`StepGeometry`], so that it is
//! tested on small made-up states; [`NamedStep`] gives them for two named
//! states of a blob.

use std::collections::{BTreeSet, HashMap, HashSet};

use mitcad_asm::brep::{self, P3, Surface, Transform};
use mitcad_asm::convert::{self, Options};

use super::{NamedState, Walker};

/// How far two unit directions may be off parallel (the norm of their
/// cross product) or off perpendicular (their dot product).
pub const ANGLE: f64 = 1e-6;

/// A face's surface as far as the proof reads it (mm, in its component's
/// coordinates; unit directions).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Carrier {
    Cylinder {
        origin: P3,
        axis: P3,
        radius: f64,
    },
    Torus {
        center: P3,
        axis: P3,
        minor: f64,
    },
    Plane {
        point: P3,
        normal: P3,
    },
    /// A cone that is not a cylinder (a bevel of a circular edge).
    Cone {
        origin: P3,
        axis: P3,
    },
    /// Another surface, or one that does not read.
    Other,
}

impl Carrier {
    /// The radius of a rounding on this surface (a cylinder's, a torus'
    /// minor one).
    pub fn blend_radius(&self) -> Option<f64> {
        match self {
            Carrier::Cylinder { radius, .. } => Some(*radius),
            Carrier::Torus { minor, .. } => Some(*minor),
            _ => None,
        }
    }
}

/// The topology of one state: each face's entity and surface entity, each
/// edge's entity and faces (indices into `faces`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Topology {
    pub faces: Vec<(usize, Option<usize>)>,
    pub edges: Vec<(usize, Vec<usize>)>,
}

/// The geometry the proof asks for, read only for the faces and edges it
/// needs.
pub trait StepGeometry {
    /// A face's surface in the item's state.
    fn after_carrier(&self, face: usize) -> Carrier;
    /// A face's surface in the state before the item.
    fn before_carrier(&self, face: usize) -> Carrier;
    /// An edge before the item: its middle point and unit direction there.
    fn before_edge(&self, edge: usize) -> Option<(P3, P3)>;
    /// An edge of the item's state: its middle point and unit direction.
    fn after_edge(&self, edge: usize) -> Option<(P3, P3)>;
}

/// One treatment face and the edges before the item it replaced.
#[derive(Clone, Debug, PartialEq)]
pub struct Treatment {
    /// The face in the item's state.
    pub face: usize,
    pub carrier: Carrier,
    /// The replaced edges (indices into the state before), increasing.
    pub edges: Vec<usize>,
    /// A bevel's two setbacks (mm), where it replaced one edge.
    pub setbacks: Option<[f64; 2]>,
}

/// The faces of each edge's faces lists, by face: the edges of each face.
fn face_edges(t: &Topology) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new(); t.faces.len()];
    for (e, (_, faces)) in t.edges.iter().enumerate() {
        for &f in faces {
            if let Some(list) = out.get_mut(f) {
                list.push(e);
            }
        }
    }
    out
}

fn parallel(a: P3, b: P3) -> bool {
    brep::norm(brep::cross(a, b)) <= ANGLE
}

fn perpendicular(a: P3, b: P3) -> bool {
    brep::dot(a, b).abs() <= ANGLE
}

/// The distance of `p` from the line through `o` along the unit `d`.
fn off_line(p: P3, o: P3, d: P3) -> f64 {
    brep::norm(brep::cross(brep::sub(p, o), d))
}

/// The item's state against the state before it ([`treatments`]).
struct Step<'t> {
    before: &'t Topology,
    after: &'t Topology,
    /// Before: faces by entity, faces by surface, edges by face.
    face_of_entity: HashMap<usize, usize>,
    owners: HashMap<usize, Vec<usize>>,
    before_edges: Vec<Vec<usize>>,
    /// After: the edge entities, edges by face.
    after_edge_entities: HashSet<usize>,
    after_edges: Vec<Vec<usize>>,
    /// [`Step::faces_met_again`], once per step.
    met_again: HashSet<(usize, usize)>,
    /// [`Step::maps_to`] of each face of the item's state, once per step.
    mapped: Vec<Option<usize>>,
}

impl<'t> Step<'t> {
    fn new(before: &'t Topology, after: &'t Topology) -> Self {
        let mut owners: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut face_of_entity = HashMap::new();
        for (i, (entity, surface)) in before.faces.iter().enumerate() {
            face_of_entity.insert(*entity, i);
            if let Some(s) = surface {
                owners.entry(*s).or_default().push(i);
            }
        }
        let mut step = Step {
            before,
            after,
            face_of_entity,
            owners,
            before_edges: face_edges(before),
            after_edge_entities: after.edges.iter().map(|(e, _)| *e).collect(),
            after_edges: face_edges(after),
            met_again: HashSet::new(),
            mapped: Vec::new(),
        };
        step.mapped = step.map_faces();
        step.met_again = step.faces_met_again();
        step
    }

    /// A face of the item's state on a surface no face before it has.
    fn is_treatment(&self, face: usize) -> bool {
        self.after.faces[face]
            .1
            .is_some_and(|s| !self.owners.contains_key(&s))
    }

    /// The face before the item that a face of its state maps to
    /// ([`Step::map_faces`]).
    fn maps_to(&self, face: usize) -> Option<usize> {
        self.mapped.get(face).copied().flatten()
    }

    /// The face before the item that a face of its state is the same
    /// entity of, on the same surface.
    fn same_entity(&self, face: usize) -> Option<usize> {
        let (entity, surface) = self.after.faces[face];
        let surface = surface?;
        let b = *self.face_of_entity.get(&entity)?;
        (self.before.faces[b].1 == Some(surface)).then_some(b)
    }

    /// The face before the item that each face of its state maps to: the
    /// same entity on the same surface, else the one face before it on its
    /// surface. (mitcad#5287) A face the step made again as a new entity on
    /// a surface several faces before share (the pieces of a face an
    /// earlier cut split) maps to the one of those pieces that no face of
    /// the item's state is the same entity of; where several are left, to
    /// the one of them that touched, before the item, every face before
    /// that the faces beside it map to by entity or by a surface of one
    /// face (and none where that does not single one out).
    fn map_faces(&self) -> Vec<Option<usize>> {
        let after = self.after;
        let simple: Vec<Option<usize>> = (0..after.faces.len())
            .map(|f| {
                let surface = after.faces[f].1?;
                self.same_entity(f)
                    .or_else(|| match self.owners.get(&surface).map(Vec::as_slice) {
                        Some([b]) => Some(*b),
                        _ => None,
                    })
            })
            .collect();
        let kept: HashSet<usize> = (0..after.faces.len())
            .filter_map(|f| self.same_entity(f))
            .collect();
        let touched = |b: usize, n: usize| {
            self.before_edges[b]
                .iter()
                .any(|&e| self.before.edges[e].1.contains(&n))
        };
        (0..after.faces.len())
            .map(|f| {
                if simple[f].is_some() {
                    return simple[f];
                }
                let pieces = self.owners.get(&after.faces[f].1?)?;
                let left: Vec<usize> = pieces
                    .iter()
                    .copied()
                    .filter(|b| !kept.contains(b))
                    .collect();
                if let [b] = left.as_slice() {
                    return Some(*b);
                }
                let beside: BTreeSet<usize> = self.after_edges[f]
                    .iter()
                    .flat_map(|&e| after.edges[e].1.iter().copied())
                    .filter(|&n| n != f)
                    .filter_map(|n| simple[n])
                    .filter(|b| !pieces.contains(b))
                    .collect();
                if beside.is_empty() {
                    return None;
                }
                let mut fit = left
                    .iter()
                    .copied()
                    .filter(|&b| beside.iter().all(|&n| touched(b, n)));
                match (fit.next(), fit.next()) {
                    (Some(b), None) => Some(b),
                    _ => None,
                }
            })
            .collect()
    }

    /// The supports of a treatment face: (the face before, the face of the
    /// item's state beside the treatment, the edges between the two).
    fn supports(&self, face: usize) -> Vec<(usize, usize, Vec<usize>)> {
        let mut out: Vec<(usize, usize, Vec<usize>)> = Vec::new();
        for &e in &self.after_edges[face] {
            for &n in &self.after.edges[e].1 {
                if n == face || self.is_treatment(n) {
                    continue;
                }
                let Some(b) = self.maps_to(n) else { continue };
                match out.iter_mut().find(|(x, y, _)| *x == b && *y == n) {
                    Some(s) => s.2.push(e),
                    None => out.push((b, n, vec![e])),
                }
            }
        }
        out
    }

    /// The pairs of faces before the item (smaller first) that a new edge
    /// of its state lies between: an edge before between them that the
    /// state no longer has was trimmed (made again shorter, as a new
    /// entity), not replaced.
    fn faces_met_again(&self) -> HashSet<(usize, usize)> {
        let before: HashSet<usize> = self.before.edges.iter().map(|(e, _)| *e).collect();
        let mut out = HashSet::new();
        for (entity, faces) in &self.after.edges {
            if before.contains(entity) {
                continue;
            }
            let mapped: Vec<usize> = faces.iter().filter_map(|&f| self.maps_to(f)).collect();
            if let [a, b] = mapped.as_slice()
                && a != b
            {
                out.insert((*a.min(b), *a.max(b)));
            }
        }
        out
    }

    /// The edges before the item that two of `supports` share, that its
    /// state no longer has and whose faces it does not meet again in a new
    /// edge ([`Step::faces_met_again`]).
    fn shared_deleted(&self, supports: &[usize]) -> BTreeSet<usize> {
        let met_again = &self.met_again;
        let mut out = BTreeSet::new();
        for (k, &a) in supports.iter().enumerate() {
            for &e in &self.before_edges[a] {
                let (entity, faces) = &self.before.edges[e];
                if self.after_edge_entities.contains(entity) {
                    continue;
                }
                if let [f, g] = faces.as_slice()
                    && met_again.contains(&(*f.min(g), *f.max(g)))
                {
                    continue;
                }
                if faces
                    .iter()
                    .any(|f| *f != a && supports[k + 1..].contains(f))
                {
                    out.insert(e);
                }
            }
        }
        out
    }
}

/// The treatment faces of a fillet's (`bevel` false) or chamfer's (`bevel`
/// true) history step and the edges each replaced ([`Treatment`]); faces
/// that replaced none are left out.
pub fn treatments(
    before: &Topology,
    after: &Topology,
    geometry: &dyn StepGeometry,
    bevel: bool,
) -> Vec<Treatment> {
    treatments_counted(before, after, geometry, bevel).0
}

/// What became of a step's new faces in [`treatments`] (for the import's
/// trace, mitcad#4596, printed as it is): how many faces on a new surface
/// the step made, how many of them had fewer than two supports, how many
/// had supports that shared no edge the step deleted, and the carriers of
/// those whose shared deleted edges none fitted (`cylinder`, `torus`,
/// `plane`, `cone`, `other`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Census {
    pub new_faces: usize,
    pub one_support: usize,
    pub no_shared_deleted: usize,
    pub unfitted: Vec<&'static str>,
}

impl Carrier {
    /// The carrier's kind in a word ([`Census`]).
    pub fn kind(&self) -> &'static str {
        match self {
            Carrier::Cylinder { .. } => "cylinder",
            Carrier::Torus { .. } => "torus",
            Carrier::Plane { .. } => "plane",
            Carrier::Cone { .. } => "cone",
            Carrier::Other => "other",
        }
    }
}

/// [`treatments`] with its [`Census`].
pub fn treatments_counted(
    before: &Topology,
    after: &Topology,
    geometry: &dyn StepGeometry,
    bevel: bool,
) -> (Vec<Treatment>, Census) {
    let step = Step::new(before, after);
    let mut out = Vec::new();
    let mut census = Census::default();
    for face in 0..after.faces.len() {
        if !step.is_treatment(face) {
            continue;
        }
        census.new_faces += 1;
        let supports = step.supports(face);
        let mut faces: Vec<usize> = supports.iter().map(|s| s.0).collect();
        faces.sort_unstable();
        faces.dedup();
        if faces.len() < 2 {
            census.one_support += 1;
            continue;
        }
        let shared = step.shared_deleted(&faces);
        if shared.is_empty() {
            census.no_shared_deleted += 1;
            continue;
        }
        let carrier = geometry.after_carrier(face);
        let fits = |e: usize| -> bool {
            let Some((_, d)) = geometry.before_edge(e) else {
                return false;
            };
            match carrier {
                Carrier::Cylinder { axis, .. } if !bevel => parallel(d, axis),
                Carrier::Torus { axis, .. } if !bevel => perpendicular(d, axis),
                Carrier::Plane { normal, .. } if bevel => {
                    perpendicular(d, normal)
                        && before.edges[e].1.iter().all(|&f| {
                            !faces.contains(&f)
                                || matches!(geometry.before_carrier(f), Carrier::Plane { .. })
                        })
                }
                Carrier::Cone { axis, .. } if bevel => perpendicular(d, axis),
                _ => false,
            }
        };
        let edges: Vec<usize> = match carrier {
            // (mitcad#4691) Several such edges when they are pieces of one
            // chain between the same two supports (a free-form rounding
            // between two earlier roundings, each face of the chain beside
            // every piece of it).
            Carrier::Other if !bevel => {
                if shared.len() == 1 || one_pair(before, &shared) {
                    shared.into_iter().collect()
                } else {
                    Vec::new()
                }
            }
            _ => shared.into_iter().filter(|&e| fits(e)).collect(),
        };
        if edges.is_empty() {
            census.unfitted.push(carrier.kind());
            continue;
        }
        let setbacks = match (bevel, edges.as_slice()) {
            (true, [e]) => setbacks(&step, geometry, *e, &supports),
            _ => None,
        };
        out.push(Treatment {
            face,
            carrier,
            edges,
            setbacks,
        });
    }
    (out, census)
}

/// Whether the edges before the item all lie between the same two faces.
fn one_pair(before: &Topology, edges: &BTreeSet<usize>) -> bool {
    let pair = |e: usize| -> Option<(usize, usize)> {
        match before.edges[e].1.as_slice() {
            [f, g] if f != g => Some((*f.min(g), *f.max(g))),
            _ => None,
        }
    };
    let mut pairs = edges.iter().map(|&e| pair(e));
    match pairs.next() {
        Some(Some(first)) => pairs.all(|p| p == Some(first)),
        _ => false,
    }
}

/// A bevel's setbacks on the two faces of its replaced edge `e`: the
/// distance from the edge to the bevel's edge on each.
fn setbacks(
    step: &Step,
    geometry: &dyn StepGeometry,
    e: usize,
    supports: &[(usize, usize, Vec<usize>)],
) -> Option<[f64; 2]> {
    let (mid, dir) = geometry.before_edge(e)?;
    let faces = &step.before.edges[e].1;
    let [a, b] = faces.as_slice() else {
        return None;
    };
    let on = |f: usize| -> Option<f64> {
        let (_, _, edges) = supports.iter().find(|s| s.0 == f)?;
        let (p, _) = geometry.after_edge(*edges.first()?)?;
        Some(off_line(p, mid, dir))
    };
    Some([on(*a)?, on(*b)?])
}

/// The two side edges of a full round (mitcad#2279) that took away `center`
/// (a face before the item): the edges of the face its state no longer has
/// between it and a support of a rounding, along the rounding (a
/// cylinder's axis, round a torus' axis). `None` unless there are at least
/// two.
pub fn full_round_edges(
    before: &Topology,
    after: &Topology,
    geometry: &dyn StepGeometry,
    center: usize,
) -> Option<Vec<usize>> {
    let step = Step::new(before, after);
    let mut out = BTreeSet::new();
    for face in 0..after.faces.len() {
        if !step.is_treatment(face) {
            continue;
        }
        let carrier = geometry.after_carrier(face);
        let supports: Vec<usize> = step.supports(face).iter().map(|s| s.0).collect();
        for &e in &step.before_edges[center] {
            let (entity, faces) = &before.edges[e];
            if step.after_edge_entities.contains(entity)
                || !faces.iter().any(|f| *f != center && supports.contains(f))
            {
                continue;
            }
            let Some((_, d)) = geometry.before_edge(e) else {
                continue;
            };
            let along = match carrier {
                Carrier::Cylinder { axis, .. } => parallel(d, axis),
                Carrier::Torus { axis, .. } => perpendicular(d, axis),
                _ => false,
            };
            if along {
                out.insert(e);
            }
        }
    }
    (out.len() >= 2).then(|| out.into_iter().collect())
}

/// For each face of the item's state, the face before the item it maps
/// to: the same entity on the same surface, else the one face before it on
/// its surface, else the piece of a split face it was made again from
/// (mitcad#5287); for mitcad#4386, the prefix
/// references of an edge recipe that name a face the item made again.
pub fn mapped_faces(before: &Topology, after: &Topology) -> Vec<Option<usize>> {
    let step = Step::new(before, after);
    (0..after.faces.len()).map(|f| step.maps_to(f)).collect()
}

/// A face on a new surface that replaced no edge although two faces or
/// more before the item support it ([`Census::no_shared_deleted`]): what
/// the proof saw, for the import's trace (mitcad#5287: a design's fillet
/// of three arcs, each rounding with its supports but no shared deleted
/// edge).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Untreated {
    /// The face in the item's state and its entity.
    pub face: usize,
    pub entity: usize,
    /// The faces of the item's state across its edges.
    pub beside: Vec<Beside>,
    /// The edges before the item between two of its supports.
    pub between: Vec<Between>,
}

/// A face of the item's state beside an [`Untreated`] face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beside {
    pub face: usize,
    pub entity: usize,
    pub surface: Option<usize>,
    /// On a surface no face before the item has (not a support).
    pub new_surface: bool,
    /// The face before the item it maps to (a support).
    pub maps_to: Option<usize>,
    /// The face before the item of the same entity, if any.
    pub entity_before: Option<usize>,
    /// How many faces before the item lie on its surface.
    pub surface_owners: usize,
}

/// An edge before the item between two supports of an [`Untreated`] face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Between {
    /// Index into the state before and its entity.
    pub edge: usize,
    pub entity: usize,
    pub faces: Vec<usize>,
    /// The item's state still has its entity.
    pub kept: bool,
    /// Its two faces meet again in a new edge of the item's state.
    pub met_again: bool,
}

/// The faces of a step that [`treatments_counted`] counts as
/// [`Census::no_shared_deleted`], each with what it saw ([`Untreated`]).
pub fn untreated(before: &Topology, after: &Topology) -> Vec<Untreated> {
    let step = Step::new(before, after);
    let mut out = Vec::new();
    for face in 0..after.faces.len() {
        if !step.is_treatment(face) {
            continue;
        }
        let mut faces: Vec<usize> = step.supports(face).iter().map(|s| s.0).collect();
        faces.sort_unstable();
        faces.dedup();
        if faces.len() < 2 || !step.shared_deleted(&faces).is_empty() {
            continue;
        }
        let mut seen = HashSet::new();
        let beside = step.after_edges[face]
            .iter()
            .flat_map(|&e| after.edges[e].1.iter().copied())
            .filter(|&n| n != face && seen.insert(n))
            .map(|n| {
                let (entity, surface) = after.faces[n];
                Beside {
                    face: n,
                    entity,
                    surface,
                    new_surface: step.is_treatment(n),
                    maps_to: step.maps_to(n),
                    entity_before: step.face_of_entity.get(&entity).copied(),
                    surface_owners: surface
                        .and_then(|s| step.owners.get(&s))
                        .map_or(0, Vec::len),
                }
            })
            .collect();
        let between = before
            .edges
            .iter()
            .enumerate()
            .filter_map(|(e, (entity, f))| match f.as_slice() {
                [a, b] if a != b && faces.contains(a) && faces.contains(b) => Some(Between {
                    edge: e,
                    entity: *entity,
                    faces: f.clone(),
                    kept: step.after_edge_entities.contains(entity),
                    met_again: step.met_again.contains(&(*a.min(b), *a.max(b))),
                }),
                _ => None,
            })
            .collect();
        out.push(Untreated {
            face,
            entity: after.faces[face].0,
            beside,
            between,
        });
    }
    out
}

/// A blob's state's topology for the proof ([`Topology`]).
pub fn topology(state: &NamedState) -> Topology {
    let w = Walker {
        file: state.file,
        view: state.view.as_ref(),
    };
    // face: next, loop, shell, subshell, surface.
    let surface = |face: usize| -> Option<usize> {
        let mut c = w.cursor(face)?;
        for _ in 0..4 {
            w.ptr(&mut c)?;
        }
        w.ptr(&mut c)?
    };
    Topology {
        faces: state
            .faces
            .iter()
            .map(|f| (f.entity, surface(f.entity)))
            .collect(),
        edges: state
            .edges
            .iter()
            .map(|e| (e.entity, e.faces.clone()))
            .collect(),
    }
}

/// A point and a direction moved by a body's transform.
fn moved(tr: &Option<Transform>, p: P3, d: P3) -> (P3, P3, f64) {
    match tr {
        Some(tr) => {
            let rotate = |v: P3| {
                [
                    brep::dot(tr.m[0], v),
                    brep::dot(tr.m[1], v),
                    brep::dot(tr.m[2], v),
                ]
            };
            (
                brep::add(rotate(p), tr.t),
                brep::normalize(rotate(d)),
                brep::norm(tr.m[0]),
            )
        }
        None => (p, d, 1.0),
    }
}

/// A face's surface in a named state ([`Carrier`]).
pub fn carrier(state: &NamedState, face: usize) -> Carrier {
    let Some(f) = state.faces.get(face) else {
        return Carrier::Other;
    };
    let body = state.bodies[f.body].record;
    let Ok(s) = convert::face_surface(
        state.file,
        body,
        f.entity,
        &Options::default(),
        state.view.as_ref(),
        2,
    ) else {
        return Carrier::Other;
    };
    match s.surface {
        Surface::Cone {
            origin,
            axis,
            radius,
            half_angle: 0.0,
            ..
        } => {
            let (origin, axis, k) = moved(&s.transform, origin, axis);
            Carrier::Cylinder {
                origin,
                axis,
                radius: radius * k,
            }
        }
        Surface::Torus {
            center,
            axis,
            minor,
            ..
        } => {
            let (center, axis, k) = moved(&s.transform, center, axis);
            Carrier::Torus {
                center,
                axis,
                minor: minor * k,
            }
        }
        Surface::Plane { origin, normal, .. } => {
            let (point, normal, _) = moved(&s.transform, origin, normal);
            Carrier::Plane { point, normal }
        }
        Surface::Cone { origin, axis, .. } => {
            let (origin, axis, _) = moved(&s.transform, origin, axis);
            Carrier::Cone { origin, axis }
        }
        _ => Carrier::Other,
    }
}

/// [`StepGeometry`] of two named states of one blob: the state before the
/// item and the item's own.
pub struct NamedStep<'s, 'a> {
    pub before: &'s NamedState<'a>,
    pub after: &'s NamedState<'a>,
}

impl StepGeometry for NamedStep<'_, '_> {
    fn after_carrier(&self, face: usize) -> Carrier {
        carrier(self.after, face)
    }

    fn before_carrier(&self, face: usize) -> Carrier {
        carrier(self.before, face)
    }

    fn before_edge(&self, edge: usize) -> Option<(P3, P3)> {
        let g = self.before.edge(edge).ok()?;
        Some((g.mid, g.direction))
    }

    fn after_edge(&self, edge: usize) -> Option<(P3, P3)> {
        let g = self.after.edge(edge).ok()?;
        Some((g.mid, g.direction))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made-up geometry: carriers by face, edges by index.
    #[derive(Default)]
    struct Made {
        after: HashMap<usize, Carrier>,
        before: HashMap<usize, Carrier>,
        before_edges: HashMap<usize, (P3, P3)>,
        after_edges: HashMap<usize, (P3, P3)>,
    }

    impl StepGeometry for Made {
        fn after_carrier(&self, face: usize) -> Carrier {
            self.after.get(&face).copied().unwrap_or(Carrier::Other)
        }
        fn before_carrier(&self, face: usize) -> Carrier {
            self.before.get(&face).copied().unwrap_or(Carrier::Other)
        }
        fn before_edge(&self, edge: usize) -> Option<(P3, P3)> {
            self.before_edges.get(&edge).copied()
        }
        fn after_edge(&self, edge: usize) -> Option<(P3, P3)> {
            self.after_edges.get(&edge).copied()
        }
    }

    const PLANE: Carrier = Carrier::Plane {
        point: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
    };

    /// A block's edge along x between its top (face entity 10, surface
    /// 110) and its front (11, 111), with its two ends (12, 112 and 13,
    /// 113): the edge (entity 20) before, and after it the treatment face
    /// (entity 14 on the new surface 114) between top and front. The top
    /// and the front keep their entities; their edges to the treatment
    /// are new (21, 22); the ends' edges to the top and front persist (23
    /// to 26) and the ends get new edges to the treatment (27, 28).
    fn block_edge() -> (Topology, Topology) {
        let before = Topology {
            faces: vec![
                (10, Some(110)),
                (11, Some(111)),
                (12, Some(112)),
                (13, Some(113)),
            ],
            edges: vec![
                (20, vec![0, 1]),
                (23, vec![0, 2]),
                (24, vec![0, 3]),
                (25, vec![1, 2]),
                (26, vec![1, 3]),
            ],
        };
        let after = Topology {
            faces: vec![
                (10, Some(110)),
                (11, Some(111)),
                (12, Some(112)),
                (13, Some(113)),
                (14, Some(114)),
            ],
            edges: vec![
                (21, vec![0, 4]),
                (22, vec![1, 4]),
                (23, vec![0, 2]),
                (24, vec![0, 3]),
                (25, vec![1, 2]),
                (26, vec![1, 3]),
                (27, vec![2, 4]),
                (28, vec![3, 4]),
            ],
        };
        (before, after)
    }

    #[test]
    fn a_rounding_replaces_the_edge_its_supports_shared() {
        let (before, after) = block_edge();
        let mut g = Made::default();
        g.after.insert(
            4,
            Carrier::Cylinder {
                origin: [0.0, 2.0, -2.0],
                axis: [1.0, 0.0, 0.0],
                radius: 2.0,
            },
        );
        g.before_edges.insert(0, ([5.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
        let t = treatments(&before, &after, &g, false);
        assert_eq!(t.len(), 1, "{t:?}");
        assert_eq!(t[0].face, 4);
        assert_eq!(t[0].edges, [0]);
        assert_eq!(t[0].carrier.blend_radius(), Some(2.0));
        // The end faces share no deleted edge with the top or the front.
        // A rounding whose axis runs across the edge replaced none of it.
        g.after.insert(
            4,
            Carrier::Cylinder {
                origin: [0.0; 3],
                axis: [0.0, 1.0, 0.0],
                radius: 2.0,
            },
        );
        assert!(treatments(&before, &after, &g, false).is_empty());
        // Nor does a chamfer make a cylinder.
        g.after.insert(
            4,
            Carrier::Cylinder {
                origin: [0.0; 3],
                axis: [1.0, 0.0, 0.0],
                radius: 2.0,
            },
        );
        assert!(treatments(&before, &after, &g, true).is_empty());
    }

    #[test]
    fn a_bevel_gives_its_setbacks() {
        let (before, after) = block_edge();
        let mut g = Made::default();
        // The top is z = 0 (y ≥ 0), the front y = 0 (z ≤ 0); the bevel cuts
        // 1 mm into the top and 3 mm down the front.
        g.after.insert(
            4,
            Carrier::Plane {
                point: [0.0, 1.0, 0.0],
                normal: [0.0, 3.0 / 10f64.sqrt(), 1.0 / 10f64.sqrt()],
            },
        );
        g.before.insert(0, PLANE);
        g.before.insert(1, PLANE);
        g.before_edges.insert(0, ([5.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
        g.after_edges.insert(0, ([5.0, 1.0, 0.0], [1.0, 0.0, 0.0]));
        g.after_edges.insert(1, ([5.0, 0.0, -3.0], [1.0, 0.0, 0.0]));
        let t = treatments(&before, &after, &g, true);
        assert_eq!(t.len(), 1, "{t:?}");
        assert_eq!(t[0].edges, [0]);
        let [a, b] = t[0].setbacks.unwrap();
        assert!(
            (a - 1.0).abs() < 1e-12 && (b - 3.0).abs() < 1e-12,
            "{a} {b}"
        );
        // A fillet makes no plane.
        assert!(treatments(&before, &after, &g, false).is_empty());
        // A support that is not a plane: no bevel.
        g.before.insert(1, Carrier::Other);
        assert!(treatments(&before, &after, &g, true).is_empty());
    }

    #[test]
    fn a_bevel_cone_replaces_the_circular_edge_round_its_axis() {
        // Read as a rounded corner: the top (z = 0) and a cylinder round
        // the z axis (radius 5) shared the circular edge, here at its point
        // on x; the chamfer's cone cuts 1 mm into the top and 2 mm down the
        // cylinder.
        let (before, after) = block_edge();
        let mut g = Made::default();
        g.after.insert(
            4,
            Carrier::Cone {
                origin: [0.0, 0.0, -2.0],
                axis: [0.0, 0.0, 1.0],
            },
        );
        g.before.insert(0, PLANE);
        g.before.insert(
            1,
            Carrier::Cylinder {
                origin: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                radius: 5.0,
            },
        );
        g.before_edges.insert(0, ([5.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
        g.after_edges.insert(0, ([4.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
        g.after_edges.insert(1, ([5.0, 0.0, -2.0], [0.0, 1.0, 0.0]));
        let t = treatments(&before, &after, &g, true);
        assert_eq!(t.len(), 1, "{t:?}");
        assert_eq!(t[0].edges, [0]);
        let [a, b] = t[0].setbacks.unwrap();
        assert!(
            (a - 1.0).abs() < 1e-12 && (b - 2.0).abs() < 1e-12,
            "{a} {b}"
        );
        // A fillet makes no cone.
        assert!(treatments(&before, &after, &g, false).is_empty());
        // An edge along the cone's axis is not one it bevels.
        g.before_edges.insert(0, ([5.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
        assert!(treatments(&before, &after, &g, true).is_empty());
    }

    #[test]
    fn the_census_says_why_a_new_face_is_no_treatment() {
        let (before, after) = block_edge();
        let mut g = Made::default();
        g.before_edges.insert(0, ([5.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
        // A rounding along the edge: one new face, a treatment.
        g.after.insert(
            4,
            Carrier::Cylinder {
                origin: [0.0, 2.0, -2.0],
                axis: [1.0, 0.0, 0.0],
                radius: 2.0,
            },
        );
        let (t, census) = treatments_counted(&before, &after, &g, false);
        assert_eq!(t.len(), 1);
        assert_eq!(
            census,
            Census {
                new_faces: 1,
                ..Census::default()
            }
        );
        // A torus whose axis runs along the edge fits none of the deleted
        // edges.
        g.after.insert(
            4,
            Carrier::Torus {
                center: [0.0; 3],
                axis: [1.0, 0.0, 0.0],
                minor: 2.0,
            },
        );
        let (t, census) = treatments_counted(&before, &after, &g, false);
        assert!(t.is_empty());
        assert_eq!(census.unfitted, ["torus"]);
        assert_eq!(census.new_faces, 1);
        // The edge kept: the supports share no deleted edge.
        let mut kept = after.clone();
        kept.edges.push((20, vec![0, 1]));
        let (_, census) = treatments_counted(&before, &kept, &g, false);
        assert_eq!((census.new_faces, census.no_shared_deleted), (1, 1));
    }

    /// (mitcad#5287) A new face counted as sharing no deleted edge says
    /// what the proof saw: the faces beside it, the faces before they map
    /// to, and the edges between its supports, kept or met again.
    #[test]
    fn a_new_face_without_a_shared_deleted_edge_says_what_it_saw() {
        let (before, after) = block_edge();
        // A treatment: nothing to say.
        assert!(untreated(&before, &after).is_empty());
        // The edge between top and front kept.
        let mut kept = after.clone();
        kept.edges.push((20, vec![0, 1]));
        let u = untreated(&before, &kept);
        assert_eq!(u.len(), 1, "{u:?}");
        assert_eq!((u[0].face, u[0].entity), (4, 14));
        let beside: Vec<(usize, Option<usize>, bool)> = u[0]
            .beside
            .iter()
            .map(|b| (b.face, b.maps_to, b.new_surface))
            .collect();
        assert_eq!(
            beside,
            [
                (0, Some(0), false),
                (1, Some(1), false),
                (2, Some(2), false),
                (3, Some(3), false)
            ]
        );
        assert!(u[0].beside.iter().all(|b| b.surface_owners == 1));
        let first = &u[0].between[0];
        assert_eq!((first.edge, first.entity), (0, 20));
        assert!(first.kept && !first.met_again);
        // The top made again as a new entity on a surface two faces before
        // share, the other made again too and both touching the faces
        // beside the top (an edge 29 between the end and the other end):
        // the top maps to none and supports nothing.
        let mut shared = before.clone();
        shared.faces[2].1 = Some(110);
        shared.edges.push((29, vec![2, 3]));
        let mut renamed = after.clone();
        renamed.faces[0] = (30, Some(110));
        renamed.faces[2] = (32, Some(110));
        // (The rounding's supports are then the front and the end 13,
        // which share only an edge the step kept.)
        let u = untreated(&shared, &renamed);
        assert_eq!(u.len(), 1, "{u:?}");
        let top = u[0].beside.iter().find(|b| b.face == 0).expect("the top");
        assert_eq!(
            (top.maps_to, top.entity_before, top.surface_owners),
            (None, None, 2)
        );
        assert!(u[0].between.iter().all(|b| b.kept));
    }

    #[test]
    fn a_free_form_rounding_takes_the_pieces_of_one_chain_between_its_supports() {
        // (mitcad#4691) The edge between top and front in two pieces (20
        // and 29), both replaced by a rounding of another surface (a
        // free-form rounding between two earlier roundings): it takes both.
        let (mut before, after) = block_edge();
        before.edges.push((29, vec![0, 1]));
        let g = Made::default();
        let (t, census) = treatments_counted(&before, &after, &g, false);
        assert_eq!(t.len(), 1, "{census:?}");
        assert_eq!(t[0].carrier, Carrier::Other);
        assert_eq!(t[0].edges, [0, 5]);
        // A chamfer of another surface takes none.
        assert!(treatments(&before, &after, &g, true).is_empty());
        // Shared deleted edges between other faces too (the top's edge to
        // an end, gone and not made again): which of them it replaced
        // does not read.
        let mut gone = after.clone();
        gone.edges.retain(|(entity, _)| *entity != 23);
        let (t, census) = treatments_counted(&before, &gone, &g, false);
        assert!(t.is_empty(), "{t:?}");
        assert_eq!(census.unfitted, ["other"]);
    }

    #[test]
    fn an_edge_its_faces_meet_again_in_a_new_edge_was_trimmed() {
        // A rounding of another surface between top and front that runs
        // into the end (face 2): the end's edges to the top and the front
        // are made again shorter, as new entities (33, 35), so they look
        // deleted; they were trimmed, and the rounding's one replaced edge
        // is the top's and the front's (0).
        let (before, mut after) = block_edge();
        after.edges[2] = (33, vec![0, 2]);
        after.edges[4] = (35, vec![1, 2]);
        let mut g = Made::default();
        g.after.insert(4, Carrier::Other);
        let t = treatments(&before, &after, &g, false);
        assert_eq!(t.len(), 1, "{t:?}");
        assert_eq!(t[0].edges, [0]);
        // Without the new edges the end's edges are taken away with the
        // top's: three candidates, none proven.
        after.edges.remove(4);
        after.edges.remove(2);
        assert!(treatments(&before, &after, &g, false).is_empty());
    }

    #[test]
    fn an_edge_the_state_keeps_was_not_replaced() {
        let (before, mut after) = block_edge();
        // The edge between top and front is still there (another item's
        // new face beside them changed nothing of it).
        after.edges.push((20, vec![0, 1]));
        let mut g = Made::default();
        g.after.insert(
            4,
            Carrier::Cylinder {
                origin: [0.0; 3],
                axis: [1.0, 0.0, 0.0],
                radius: 2.0,
            },
        );
        g.before_edges.insert(0, ([5.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
        assert!(treatments(&before, &after, &g, false).is_empty());
    }

    #[test]
    fn a_new_face_on_a_surface_of_one_face_before_maps_to_it() {
        // The top is made again as a new entity (15) on its surface: it
        // maps to the top before, and is a support all the same.
        let (before, mut after) = block_edge();
        after.faces[0] = (15, Some(110));
        let mut g = Made::default();
        g.after.insert(
            4,
            Carrier::Torus {
                center: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                minor: 1.5,
            },
        );
        // A circular edge round the z axis, here at its point on x.
        g.before_edges.insert(0, ([5.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
        let t = treatments(&before, &after, &g, false);
        assert_eq!(t.len(), 1, "{t:?}");
        assert_eq!(t[0].carrier.blend_radius(), Some(1.5));
    }

    /// (mitcad#5287) A rounding of a circular edge between a face an earlier
    /// cut split in three pieces on one surface and a face beside it: the
    /// step made the rounded piece again as a new entity. It maps to the
    /// one piece no face of the item's state keeps, or, where several are
    /// left, to the one that touched every face beside it before; so the
    /// rounding replaced the edge its supports shared. Where the pieces
    /// left all touched them, it maps to none and no edge is proven.
    #[test]
    fn a_face_made_again_on_a_surface_of_several_pieces_maps_to_its_piece() {
        let (mut before, mut after) = block_edge();
        // The top's other two pieces (entities 40 and 41), kept.
        before.faces.push((40, Some(110)));
        before.faces.push((41, Some(110)));
        after.faces.push((40, Some(110)));
        after.faces.push((41, Some(110)));
        // The top made again (entity 30).
        after.faces[0] = (30, Some(110));
        let mut g = Made::default();
        g.after.insert(
            4,
            Carrier::Torus {
                center: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                minor: 1.5,
            },
        );
        // A circular edge round the z axis, here at its point on x.
        g.before_edges.insert(0, ([5.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
        assert_eq!(mapped_faces(&before, &after)[0], Some(0));
        let t = treatments(&before, &after, &g, false);
        assert_eq!(t.len(), 1, "{t:?}");
        assert_eq!(t[0].edges, [0]);
        // The other two pieces gone too: the top touched both ends, which
        // the top's state has beside it; the others touched neither.
        after.faces.truncate(5);
        assert_eq!(mapped_faces(&before, &after)[0], Some(0));
        let t = treatments(&before, &after, &g, false);
        assert_eq!(t.len(), 1, "{t:?}");
        assert_eq!(t[0].edges, [0]);
        // A piece gone that touched both ends as well: nothing tells the
        // top's piece, and no edge is proven.
        before.edges.push((50, vec![4, 2]));
        before.edges.push((51, vec![4, 3]));
        assert_eq!(mapped_faces(&before, &after)[0], None);
        assert!(treatments(&before, &after, &g, false).is_empty());
    }

    #[test]
    fn a_full_round_takes_the_side_edges_along_its_axis() {
        // A rib's top (face 0) between its two sides (1, 2) and its ends
        // (3, 4): edges 0 and 1 to the sides run along x, 2 and 3 to the
        // ends across it. After: the top is gone, one cylinder (face entity
        // 15 on surface 115) between the sides and the ends.
        let before = Topology {
            faces: vec![
                (10, Some(110)),
                (11, Some(111)),
                (12, Some(112)),
                (13, Some(113)),
                (14, Some(114)),
            ],
            edges: vec![
                (20, vec![0, 1]),
                (21, vec![0, 2]),
                (22, vec![0, 3]),
                (23, vec![0, 4]),
            ],
        };
        let after = Topology {
            faces: vec![
                (11, Some(111)),
                (12, Some(112)),
                (13, Some(113)),
                (14, Some(114)),
                (15, Some(115)),
            ],
            edges: vec![
                (30, vec![0, 4]),
                (31, vec![1, 4]),
                (32, vec![2, 4]),
                (33, vec![3, 4]),
            ],
        };
        let mut g = Made::default();
        g.after.insert(
            4,
            Carrier::Cylinder {
                origin: [0.0; 3],
                axis: [1.0, 0.0, 0.0],
                radius: 2.0,
            },
        );
        g.before_edges
            .insert(0, ([0.0, -2.0, 0.0], [1.0, 0.0, 0.0]));
        g.before_edges
            .insert(1, ([0.0, 2.0, 0.0], [-1.0, 0.0, 0.0]));
        g.before_edges
            .insert(2, ([-5.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
        g.before_edges
            .insert(3, ([5.0, 0.0, 0.0], [0.0, -1.0, 0.0]));
        assert_eq!(full_round_edges(&before, &after, &g, 0), Some(vec![0, 1]));
        // A rounding whose surface does not read tells no side.
        g.after.insert(4, Carrier::Other);
        assert_eq!(full_round_edges(&before, &after, &g, 0), None);
    }
}
