// SPDX-License-Identifier: MIT
//! Fillets and chamfers among the objects of a pattern or mirror of
//! features (mitcad#105). A fillet or chamfer leaves no tool body to copy;
//! the pattern applies it again at each element instead, on the copies of
//! the edges it rounds, after the copies of the features before it in the
//! timeline (the objects go in timeline order when one is a fillet or a
//! chamfer).
//!
//! The copies' edges are found by their names first. In each edge name, a
//! face that a copied feature made is renamed as the pattern names that
//! feature's copy at the element (`<pattern>:inst<element>(<face>)`, the
//! inner instances of a pattern of patterns inside), and a face that a
//! fillet or chamfer among the objects made is named as its copy is: the
//! copies' new faces are the pattern's, `<pattern>:fillet(<the copy's
//! edge>)` (`chamfer`, `corner` alike). Faces of other features keep their
//! names, so a chamfer between a copied boss and the plate it stands on is
//! repeated between the boss' copy and the plate. Where the renaming
//! changes which face of an edge's name comes first (names are sorted), a
//! two-distance or distance-angle set without a reference face takes its
//! other face (`flip`), so the distances stay on the faces the original
//! measured them on.
//!
//! An edge whose copy no body has by that name (no face of it was copied,
//! as for a fillet patterned without the features it rounds, or its other
//! face is another one at the copy's place) is found by its place: the
//! edge of a body whose middle, direction and length are those of the
//! original edge (on the body before the fillet) moved by the element's
//! transform. A piece of a rim (`#k`) whose copy's rim lies in other
//! pieces (mitcad#4715: a bore's rim cut in two by a revolved wall's seam,
//! its turned copies whole) is found on the copy's edges between the
//! copies of its faces that run along it moved there
//! ([`pieces_along_rim`]). An edge found none of these ways (a copy that
//! reaches no body) is left out with a warning. A mirror with `edges_by_name` (mitcad#3108)
//! does not look for edges by their place: a fillet's or chamfer's edge no
//! image has by its name is left out there, without a warning, and a
//! fillet or chamfer whose edges no image has is repeated nowhere.
//!
//! Each body gets the copies of all elements in one operation, else (when
//! that fails) one element after another. When that fails too, the pattern
//! applies all its objects one element after another
//! (`pattern.rs`, `Copying::by_elements`).
//!
//! Threads among the objects (mitcad#719: a tapped hole's modelled thread
//! is a thread feature on the hole's wall) are repeated alike, on the
//! copies of the faces they thread, found by their names or else by their
//! places; a mirror's image of a modelled one turns the other way, and a
//! modelled copy is turned as its original moved there (mitcad#733). On a
//! copy of another size (a Size per Step's, a `scale`'s) the thread is cut
//! at the size the copy takes, as a tapped hole's copy is built (mitcad#6741,
//! [`Moved::thread_scale`]); a copy that no size of the thread's series fits
//! stays without the thread, with a warning. The faces a cosmetic thread goes
//! on by their places are kept with that size for the threads query
//! ([`keep_placed`], mitcad#7129).
//!
//! Drafts among the objects (mitcad#3069: a boss with drafted sides
//! mirrored) are repeated alike, on the copies of the faces they draft (and
//! of their fixed edges): each copy turns about the draft's fixed plane
//! moved as the original moved there, pulled along the moved pull
//! direction, with the draft's angles, so a mirror's image of a drafted
//! boss narrows away from its base as the original does. A face or plane
//! the draft turns about is measured where it is (a face of the draft's own
//! body on the body before the draft); the copies of one element are
//! drafted in one operation, element after element, as each has a plane of
//! its own.
//!
//! A vertex chamfer among the objects (mitcad#4022) is repeated alike on
//! the copies of the corners it cuts off: each corner's vertex is named
//! as its faces' copies are named (a corner of a copied box), else (a
//! vertex chamfer patterned or mirrored without the features its corners
//! are of) it is the body's vertex at the corner's place moved by the
//! element's transform (within the same distance as an edge's middle). A
//! Three Distances corner's edges are found as a fillet's edges are, each
//! with its own distance. A corner found neither way is left out with a
//! warning that says so; the copies are never dropped without a word.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::bodies::BodySet;
use super::hole::ThreadedWall;
use super::pattern::{Element, Placed, built_again_factor};
use super::reference::FaceRef;
use super::thread::{PlacedThread, ThreadScale};
use super::{ChamferSizeDef, ChamferVertexSizeDef, EvalContext, FeatureDef, FilletSizeDef};
use crate::datum::PathParameter;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{EdgeMiddle, Kernel, KernelError};
use crate::topo::{EdgeName, FaceName, RoleKey, VertexName};
use crate::transform::{Instance, Transform};

/// Fillets and chamfers: what a pattern repeats on its copies' edges; and
/// threads and drafts, which it repeats on its copies' faces (mitcad#719:
/// a tapped hole's modelled thread among a pattern's features; mitcad#3069:
/// a drafted boss mirrored).
pub(crate) fn is_dressup(def: &FeatureDef) -> bool {
    matches!(
        def,
        FeatureDef::Fillet(_)
            | FeatureDef::Chamfer(_)
            | FeatureDef::Thread(_)
            | FeatureDef::Draft(_)
    )
}

/// The features whose faces a pattern of `objects` copies: the objects, and
/// the features of the patterns and mirrors of features among them
/// (`nested`: a feature's objects when it is such a pattern, else none).
pub(crate) fn copied_features(
    objects: &[FeatureUid],
    nested: &mut dyn FnMut(FeatureUid) -> Vec<FeatureUid>,
) -> BTreeSet<FeatureUid> {
    let mut out = BTreeSet::new();
    let mut todo = objects.to_vec();
    while let Some(uid) = todo.pop() {
        if out.insert(uid) {
            todo.extend(nested(uid));
        }
    }
    out
}

/// The edges a fillet's or chamfer's sets name; a draft's fixed edges and
/// its parting line (mitcad#4618).
/// (A vertex chamfer's Three Distances edges go with their corners,
/// [`corner_edges_at`].)
fn named_edges(def: &FeatureDef) -> Vec<EdgeName> {
    match def {
        FeatureDef::Fillet(f) => f.sets.iter().flat_map(|s| s.edges.clone()).collect(),
        FeatureDef::Chamfer(c) => c.sets.iter().flat_map(|s| s.edges.clone()).collect(),
        FeatureDef::Draft(d) => d
            .fixed_edges
            .iter()
            .chain(&d.parting_edges)
            .cloned()
            .collect(),
        _ => Vec::new(),
    }
}

/// The edges the copy at `instances` (the patterns that made it and its
/// element in each) leaves as they are, as the original's fillet or chamfer
/// names them ([`super::pattern::CircularPatternDef::unrounded_edges`],
/// mitcad#3375).
fn unrounded_at<K: Kernel>(ctx: &EvalContext<'_, K>, instances: &[Instance]) -> Vec<EdgeName> {
    let mut out = Vec::new();
    for instance in instances {
        let Ok(pattern) = ctx.feature_entry(instance.feature) else {
            continue;
        };
        if let FeatureDef::CircularPattern(pattern) = &pattern.def {
            for copy in pattern.unrounded() {
                if copy.element == instance.index {
                    out.extend(copy.edges.iter().cloned());
                }
            }
        }
    }
    out
}

/// Fillet or chamfer `def` without the edges `left` (its optional edges
/// too); None when nothing is left of it.
fn without_edges(def: &FeatureDef, left: &[EdgeName]) -> Option<FeatureDef> {
    let mut def = def.clone();
    match &mut def {
        FeatureDef::Fillet(fillet) => {
            for set in &mut fillet.sets {
                set.edges.retain(|e| !left.contains(e));
                if let Some(optional) = &mut set.optional_edges {
                    optional.retain(|e| !left.contains(e));
                }
            }
            fillet.sets.retain(|s| {
                !s.edges.is_empty()
                    || !s.optional().is_empty()
                    || !s.faces.is_empty()
                    || s.all_edges
            });
            if fillet.sets.is_empty() {
                return None;
            }
        }
        FeatureDef::Chamfer(chamfer) => {
            for set in &mut chamfer.sets {
                set.edges.retain(|e| !left.contains(e));
            }
            chamfer
                .sets
                .retain(|s| !s.edges.is_empty() || !s.faces.is_empty() || s.all_edges);
            if chamfer.sets.is_empty() && chamfer.vertices.is_empty() {
                return None;
            }
        }
        _ => {}
    }
    Some(def)
}

/// True when fillet or chamfer `def` (feature `uid`) rounds an edge of a
/// face the pattern copies (`copied`, its own faces aside): a hole and the
/// chamfer on its rim patterned together. Where the copies of those faces
/// lack the edge, the rounding is left out there with a warning, also at
/// every element: a copy the body's other faces cut differently has its
/// rim in pieces, not the original's edge (mitcad#4080: a grid's size
/// changed, the copy of a magnet hole crosses the end of the cell's floor).
/// A rounding patterned without the features whose edges it rounds finds
/// nothing to round at any element and fails the pattern.
fn rounds_copied_edges(def: &FeatureDef, uid: FeatureUid, copied: &BTreeSet<FeatureUid>) -> bool {
    matches!(def, FeatureDef::Fillet(_) | FeatureDef::Chamfer(_))
        && named_edges(def).iter().any(|edge| {
            edge.faces()
                .iter()
                .any(|face| face.feature != uid && copied.contains(&face.feature))
        })
}

/// The corners a vertex chamfer cuts off (mitcad#4022), each vertex with
/// its Three Distances edges (none for Equal Distance); none for other
/// features.
fn named_corners(def: &FeatureDef) -> Vec<(VertexName, Vec<EdgeName>)> {
    match def {
        FeatureDef::Chamfer(c) => c
            .vertices
            .iter()
            .map(|corner| {
                let edges = match &corner.size {
                    ChamferVertexSizeDef::Equal(_) => Vec::new(),
                    ChamferVertexSizeDef::Edges(edges) => {
                        edges.iter().map(|e| e.edge.clone()).collect()
                    }
                };
                (corner.vertex.clone(), edges)
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// A vertex chamfer's corner found at its place on a copy (mitcad#4022):
/// the copy's vertex, and each Three Distances edge of the original with
/// the copy's edge along it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlacedCorner {
    pub vertex: VertexName,
    pub edges: Vec<(EdgeName, EdgeName)>,
}

/// The edges at the copy `vertex` along the original corner's `edges`
/// (`originals`: the edges' middles on the body before the chamfer), each
/// moved by `transform`: of the body's edges between two of the vertex's
/// faces (`middles`), the one whose direction is nearest the original's
/// moved there, where no other one is as near (the edges at a corner run
/// different ways; an edge the chamfer itself shortened keeps its
/// direction, not its middle). None when an edge has no such copy.
fn corner_edges_at(
    vertex: &VertexName,
    edges: &[EdgeName],
    originals: &[EdgeMiddle],
    transform: &Transform,
    middles: &[EdgeMiddle],
) -> Option<Vec<(EdgeName, EdgeName)>> {
    let at_vertex = |name: &EdgeName| {
        name.faces()
            .iter()
            .all(|f| vertex.faces().iter().any(|v| f.matches(v) || v.matches(f)))
    };
    let candidates: Vec<(EdgeName, [f64; 3])> = middles
        .iter()
        .filter_map(|m| Some((m.name.parse::<EdgeName>().ok()?, m.tangent)))
        .filter(|(name, _)| at_vertex(name))
        .collect();
    let mut found = Vec::with_capacity(edges.len());
    for edge in edges {
        let original = originals.iter().find(|m| {
            m.name
                .parse::<EdgeName>()
                .is_ok_and(|n| edge_matches(&n, edge))
        })?;
        let direction = transform.apply_vector(original.tangent);
        let along = |tangent: &[f64; 3]| -> f64 {
            (0..3).map(|i| tangent[i] * direction[i]).sum::<f64>().abs()
        };
        let mut ranked: Vec<(f64, &EdgeName)> = candidates
            .iter()
            .map(|(name, tangent)| (along(tangent), name))
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        match ranked.as_slice() {
            [(best, name), rest @ ..]
                if rest
                    .first()
                    .is_none_or(|(next, other)| *next < best - 1e-6 || other == name) =>
            {
                found.push((edge.clone(), (*name).clone()));
            }
            _ => return None,
        }
    }
    Some(found)
}

/// A body's vertex as [`Kernel::vertex_positions`] gives it: its name
/// (None without one) and its point.
type VertexPosition = (Option<String>, [f64; 3]);

/// The vertex of `positions` (a body's vertices with their names) at the
/// place of `original` moved by `transform`, within [`PLACE`].
fn vertex_at_place(
    original: [f64; 3],
    transform: &Transform,
    positions: &[VertexPosition],
) -> Option<VertexName> {
    let point = transform.apply_point(original);
    positions
        .iter()
        .filter(|(_, at)| mitcad_vec3::distance(*at, point) <= PLACE)
        .find_map(|(name, _)| name.as_ref()?.parse().ok())
}

/// True when a body's edge `actual` is meant by the reference `reference`:
/// its faces match (pieces of them too) and, with `#k`, its number.
fn edge_matches(actual: &EdgeName, reference: &EdgeName) -> bool {
    let [a, b] = actual.faces();
    let [x, y] = reference.faces();
    let faces = (a.matches(x) && b.matches(y)) || (a.matches(y) && b.matches(x));
    faces && reference.index.is_none_or(|k| actual.index == Some(k))
}

/// How far (mm) an edge's middle may lie from the original's moved there
/// and still be its copy found by its place.
const PLACE: f64 = 1e-4;

/// The edges of `middles` at the place of `original` moved by `transform`:
/// the same middle, direction and length.
fn at_place(original: &EdgeMiddle, transform: &Transform, middles: &[EdgeMiddle]) -> Vec<EdgeName> {
    let point = transform.apply_point(original.point);
    let tangent = transform.apply_vector(original.tangent);
    middles
        .iter()
        .filter(|m| {
            let d = (0..3)
                .map(|i| (m.point[i] - point[i]).powi(2))
                .sum::<f64>()
                .sqrt();
            let dot: f64 = (0..3).map(|i| m.tangent[i] * tangent[i]).sum();
            d <= PLACE
                && dot.abs() >= 1.0 - 1e-6
                && (m.length - original.length).abs() <= PLACE + 1e-9 * original.length
        })
        .filter_map(|m| m.name.parse().ok())
        .collect()
}

/// How far (mm) a point of one piece of a rim may lie from the other's
/// curve and still be on it (mitcad#4715): the two are the same
/// intersection of the same two faces, one of them moved, each worked out
/// by the kernel on its own to its tolerance.
const ON_RIM: f64 = 1e-2;

/// The least `|cos|` of the angle between the two pieces' directions there.
const ALONG_RIM: f64 = 1.0 - 1e-4;

/// The copy of one piece `original` of a rim (an edge numbered `#k` among
/// the edges between its two faces, on the body before the fillet) on the
/// copy's rim, where that rim lies in other pieces (mitcad#4715: the
/// original's rim is cut in two by the seam of a revolved face, its copies
/// turned away from the seam are whole, so the copy has no `#1`). Of
/// `candidates`, the copy's edges between the copies of the original's two
/// faces (with their middles), those along the original moved by
/// `transform`: the ones the moved original's middle lies on (a copy of
/// the rim in fewer pieces), and the ones whose middles lie on the
/// original (one in more pieces; asked where `transform` is a rigid motion
/// or a mirror, whose inverse moves them back). `on_candidate` gives a
/// candidate's point nearest a point; `on_original` the original's point
/// nearest a point where it was. A candidate is on the other where that
/// point is within [`ON_RIM`] and runs along it ([`ALONG_RIM`]). Empty when
/// none is: the copy lacks the edge.
fn pieces_along_rim(
    original: &EdgeMiddle,
    transform: &Transform,
    candidates: &[EdgeMiddle],
    on_candidate: &mut dyn FnMut(&EdgeName, [f64; 3]) -> Option<crate::datum::PathPoint>,
    on_original: &mut dyn FnMut([f64; 3]) -> Option<crate::datum::PathPoint>,
) -> Vec<EdgeName> {
    let point = transform.apply_point(original.point);
    let Some(tangent) = mitcad_vec3::unit(transform.apply_vector(original.tangent)) else {
        return Vec::new();
    };
    let back = transform
        .is_orthogonal()
        .then(|| crate::assembly::inverse(transform));
    let on = |at: Option<crate::datum::PathPoint>, point: [f64; 3], tangent: [f64; 3]| {
        at.is_some_and(|at| {
            mitcad_vec3::distance(at.point, point) <= ON_RIM
                && mitcad_vec3::dot(at.tangent, tangent).abs() >= ALONG_RIM
        })
    };
    let mut found = Vec::new();
    for candidate in candidates {
        let Ok(name) = candidate.name.parse::<EdgeName>() else {
            continue;
        };
        let along = on(on_candidate(&name, point), point, tangent)
            || back.is_some_and(|back| {
                let there = back.apply_point(candidate.point);
                mitcad_vec3::unit(back.apply_vector(candidate.tangent))
                    .is_some_and(|direction| on(on_original(there), there, direction))
            });
        if along && !found.contains(&name) {
            found.push(name);
        }
    }
    found
}

/// The shape of `body` that fillet or chamfer `uid` started from: the last
/// one the features before it set.
pub(super) fn input_shape<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    uid: FeatureUid,
    body: BodyUid,
) -> Option<K::Shape> {
    let mut shape = None;
    for result in ctx.env.history {
        if result.uid == uid {
            break;
        }
        if let Some(s) = result.shape_set(body) {
            shape = Some(s);
        }
    }
    shape.cloned()
}

/// The names of a fillet's or chamfer's references on one copy.
pub(crate) struct CopyNames<'a> {
    /// The pattern or mirror.
    pub pattern: FeatureUid,
    /// The features whose faces it copies ([`copied_features`]).
    pub copied: &'a BTreeSet<FeatureUid>,
    /// The fillets and chamfers among them.
    pub dressups: &'a BTreeSet<FeatureUid>,
    /// The instances that name the copy, innermost first: the inner
    /// patterns' (patterns of patterns), then the element's.
    pub instances: Vec<Instance>,
    /// Copies of edges found by their place, by original edge, where the
    /// names do not find them.
    pub placed: HashMap<EdgeName, Vec<EdgeName>>,
    /// Copies of a vertex chamfer's corners found by their place, by
    /// original vertex, where the names do not find them (mitcad#4022).
    pub placed_vertices: HashMap<VertexName, PlacedCorner>,
}

impl CopyNames<'_> {
    pub fn face(&self, face: &FaceName) -> FaceName {
        if self.dressups.contains(&face.feature) {
            FaceName {
                feature: self.pattern,
                role: face.role.clone(),
                key: face.key.as_ref().map(|k| self.key(k)),
                split: face.split.clone(),
            }
        } else if self.copied.contains(&face.feature) {
            self.instances
                .iter()
                .fold(face.clone(), |name, instance| instance.face(name))
        } else {
            face.clone()
        }
    }

    fn key(&self, key: &RoleKey) -> RoleKey {
        match key {
            RoleKey::Edge(edge) => RoleKey::Edge(Box::new(self.edge(edge))),
            RoleKey::Vertex(vertex) => RoleKey::Vertex(Box::new(self.vertex(vertex))),
            RoleKey::Face(face) => RoleKey::Face(Box::new(self.face(face))),
            other => other.clone(),
        }
    }

    pub fn edge(&self, edge: &EdgeName) -> EdgeName {
        let [a, b] = edge.faces();
        let mut copy = EdgeName::new(self.face(a), self.face(b));
        copy.index = edge.index;
        copy
    }

    /// The copy of `edge` without its `#k`, each face the copy keeps (one
    /// no copied feature made) that is a piece of a split face taken whole
    /// (mitcad#4896): the copy's rim may lie on other pieces of that face
    /// than the original's (a hole copied across a rib that cuts a plate's
    /// underside in two, its rim there two arcs, one on each piece). None
    /// where the copy keeps no such face.
    fn widened(&self, edge: &EdgeName) -> Option<EdgeName> {
        let mut widened = false;
        let [a, b] = edge.faces().each_ref().map(|face| {
            let copy = self.face(face);
            if copy == *face && !face.split.is_empty() {
                widened = true;
                FaceName {
                    split: Vec::new(),
                    ..copy
                }
            } else {
                copy
            }
        });
        widened.then(|| EdgeName::new(a, b))
    }

    pub fn vertex(&self, vertex: &VertexName) -> VertexName {
        let mut copy = VertexName::new(vertex.faces().iter().map(|f| self.face(f)))
            .expect("a vertex has faces");
        copy.index = vertex.index;
        copy
    }

    /// The copies of edges (found by their place, else those with a copied
    /// face), split into those whose first face stays first and, when
    /// `sides` (distances measured on the first face), those whose first
    /// face is now the second (edges found by their place keep theirs,
    /// except pieces of a rim between the copies of the original's faces,
    /// mitcad#4715, which follow their faces as a copy found by its name).
    fn edges(&self, edges: &[EdgeName], sides: bool) -> (Vec<EdgeName>, Vec<EdgeName>) {
        let (mut kept, mut swapped) = (Vec::new(), Vec::new());
        for edge in edges {
            let copy = self.edge(edge);
            let turned = sides && copy.faces()[0] != self.face(&edge.faces()[0]);
            if let Some(placed) = self.placed.get(edge) {
                // (A piece on another piece of a face the copy keeps,
                // mitcad#4896, follows its faces too.)
                let whole = self.widened(edge).unwrap_or_else(|| {
                    let mut whole = copy.clone();
                    whole.index = None;
                    whole
                });
                for piece in placed {
                    if turned && copy != *edge && edge_matches(piece, &whole) {
                        swapped.push(piece.clone());
                    } else {
                        kept.push(piece.clone());
                    }
                }
                continue;
            }
            if copy == *edge {
                continue;
            }
            if turned {
                swapped.push(copy);
            } else {
                kept.push(copy);
            }
        }
        (kept, swapped)
    }

    /// The copies of faces (those a copied feature made).
    fn faces(&self, faces: &[FaceName]) -> Vec<FaceName> {
        faces
            .iter()
            .map(|f| self.face(f))
            .filter(|copy| !faces.contains(copy))
            .collect()
    }

    /// The fillet, chamfer or draft on this copy: its sets with the copies'
    /// edges and faces; None when it rounds or drafts nothing copied. (A
    /// thread: [`thread_copy`].)
    pub fn definition(&self, def: &FeatureDef) -> Option<FeatureDef> {
        match def {
            FeatureDef::Fillet(fillet) => {
                let mut copy = fillet.clone();
                copy.sets = Vec::new();
                // The copies' corners of listed setbacks (mitcad#3952).
                for setback in &mut copy.setbacks {
                    setback.vertex = self.vertex(&setback.vertex);
                }
                for set in &fillet.sets {
                    let sides = matches!(set.size, FilletSizeDef::Asymmetric { .. })
                        && set.reference_face.is_none();
                    let (kept, swapped) = self.edges(&set.edges, sides);
                    // The copies' edges it rounds only where the body has
                    // them, by their names alone (mitcad#3375).
                    let (kept_optional, swapped_optional) = self.edges(set.optional(), sides);
                    let listed = |edges: Vec<EdgeName>| (!edges.is_empty()).then_some(edges);
                    let mut same = set.clone();
                    same.edges = kept;
                    same.optional_edges = listed(kept_optional);
                    same.faces = self.faces(&set.faces);
                    same.reference_face = set.reference_face.as_ref().map(|f| self.face(f));
                    if let Some(vertex) = same.size.start_vertex_mut() {
                        *vertex = self.vertex(vertex);
                    }
                    if !swapped.is_empty() || !swapped_optional.is_empty() {
                        let mut other = same.clone();
                        other.edges = swapped;
                        other.optional_edges = listed(swapped_optional);
                        other.faces = Vec::new();
                        if let FilletSizeDef::Asymmetric { flip, .. } = &mut other.size {
                            *flip = !*flip;
                        }
                        copy.sets.push(other);
                    }
                    if !same.edges.is_empty()
                        || !same.faces.is_empty()
                        || !same.optional().is_empty()
                    {
                        copy.sets.push(same);
                    }
                }
                (!copy.sets.is_empty()).then_some(FeatureDef::Fillet(copy))
            }
            FeatureDef::Chamfer(chamfer) => {
                let mut copy = chamfer.clone();
                copy.sets = Vec::new();
                // The copies' corners of listed setbacks (mitcad#3952).
                for setback in &mut copy.setbacks {
                    setback.vertex = self.vertex(&setback.vertex);
                }
                for set in &chamfer.sets {
                    let sides = !matches!(set.size, ChamferSizeDef::EqualDistance { .. })
                        && set.reference_face.is_none();
                    let (kept, swapped) = self.edges(&set.edges, sides);
                    let mut same = set.clone();
                    same.edges = kept;
                    same.faces = self.faces(&set.faces);
                    same.reference_face = set.reference_face.as_ref().map(|f| self.face(f));
                    if !swapped.is_empty() {
                        let mut other = same.clone();
                        other.edges = swapped;
                        other.faces = Vec::new();
                        other.flip = !other.flip;
                        copy.sets.push(other);
                    }
                    if !same.edges.is_empty() || !same.faces.is_empty() {
                        copy.sets.push(same);
                    }
                }
                // The vertex form's corners (mitcad#4022): at the copies'
                // vertices, a Three Distances corner's edges with their
                // distances; a corner whose vertex has no copy is left out.
                copy.vertices = Vec::new();
                for corner in &chamfer.vertices {
                    let placed = self.placed_vertices.get(&corner.vertex);
                    let vertex = match placed {
                        Some(placed) => placed.vertex.clone(),
                        None => self.vertex(&corner.vertex),
                    };
                    if vertex == corner.vertex {
                        continue;
                    }
                    let mut there = corner.clone();
                    there.vertex = vertex;
                    if let ChamferVertexSizeDef::Edges(edges) = &mut there.size {
                        for edge in edges {
                            let at_place = placed.and_then(|p| {
                                p.edges
                                    .iter()
                                    .find(|(e, _)| *e == edge.edge)
                                    .map(|(_, c)| c)
                            });
                            edge.edge = match at_place {
                                Some(copy) => copy.clone(),
                                None => self.edge(&edge.edge),
                            };
                        }
                    }
                    copy.vertices.push(there);
                }
                (!copy.sets.is_empty() || !copy.vertices.is_empty())
                    .then_some(FeatureDef::Chamfer(copy))
            }
            // A draft on the copies of the faces it drafts, each with the
            // copy of its fixed edge (where it has fixed edges).
            FeatureDef::Draft(draft) => {
                let mut copy = draft.clone();
                copy.faces = Vec::new();
                copy.fixed_edges = Vec::new();
                for (i, face) in draft.faces.iter().enumerate() {
                    let face_copy = self.face(face);
                    if draft.faces.contains(&face_copy) {
                        continue;
                    }
                    if let Some(edge) = draft.fixed_edges.get(i) {
                        let edge_copy = match self.placed.get(edge).and_then(|p| p.first()) {
                            Some(placed) => placed.clone(),
                            None => self.edge(edge),
                        };
                        copy.fixed_edges.push(edge_copy);
                    }
                    copy.faces.push(face_copy);
                }
                // A parting line (mitcad#4618): the copies of its edges,
                // the faces (where it names any) those of the copy.
                if draft.from_parting_line() {
                    copy.parting_edges = draft
                        .parting_edges
                        .iter()
                        .map(|edge| match self.placed.get(edge).and_then(|p| p.first()) {
                            Some(placed) => placed.clone(),
                            None => self.edge(edge),
                        })
                        .filter(|edge| !draft.parting_edges.contains(edge))
                        .collect();
                    let whole = draft.faces.is_empty() || !copy.faces.is_empty();
                    return (whole && !copy.parting_edges.is_empty())
                        .then_some(FeatureDef::Draft(copy));
                }
                (!copy.faces.is_empty()).then_some(FeatureDef::Draft(copy))
            }
            _ => None,
        }
    }
}

/// The part of a copy's definition `shape` has: the sets' edges and faces
/// it has, the sets whose reference face it has; None when nothing is
/// left. True when something was left out. A face or edge a sketch change
/// renamed is found again (`renamed.rs`, mitcad#272).
fn present<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    def: &FeatureDef,
) -> Option<(FeatureDef, bool)> {
    use super::renamed::{find_edge, find_face, find_vertex};
    let edge_now = |e: &EdgeName| match find_edge(kernel, shape, e) {
        Ok(None) => Some(e.clone()),
        Ok(Some(found)) => Some(found),
        Err(_) => None,
    };
    // A kernel that cannot tell leaves the face to the operation.
    let face_now = |f: &FaceName| match find_face(kernel, shape, f) {
        Ok(None) => Some(f.clone()),
        Ok(Some(found)) => Some(found),
        Err(_) => None,
    };
    let mut lost = false;
    let mut keep =
        |edges: &mut Vec<EdgeName>, faces: &mut Vec<FaceName>, reference: &mut Option<FaceName>| {
            let before = edges.len() + faces.len();
            *edges = edges.iter().filter_map(&edge_now).collect();
            *faces = faces.iter().filter_map(&face_now).collect();
            let reference = match reference {
                None => true,
                Some(face) => match face_now(face) {
                    Some(found) => {
                        *face = found;
                        true
                    }
                    None => false,
                },
            };
            let kept = reference && !(edges.is_empty() && faces.is_empty());
            lost |= !kept || edges.len() + faces.len() < before;
            kept
        };
    let def = match def {
        FeatureDef::Fillet(fillet) => {
            let mut copy = fillet.clone();
            copy.sets.retain_mut(|s| {
                // Those rounded only where the body has them (mitcad#3375):
                // one it lacks is not lost.
                s.take_optional(kernel, shape);
                if s.edges.is_empty() && s.faces.is_empty() {
                    return false;
                }
                keep(&mut s.edges, &mut s.faces, &mut s.reference_face)
            });
            (!copy.sets.is_empty()).then_some(FeatureDef::Fillet(copy))
        }
        FeatureDef::Chamfer(chamfer) => {
            let mut copy = chamfer.clone();
            copy.sets
                .retain_mut(|s| keep(&mut s.edges, &mut s.faces, &mut s.reference_face));
            // A vertex chamfer's corner is kept with its vertex and, for
            // Three Distances, its three edges found (mitcad#4022).
            let corners = copy.vertices.len();
            copy.vertices.retain_mut(|corner| {
                let Ok(found) = find_vertex(kernel, shape, &corner.vertex) else {
                    return false;
                };
                if let Some(found) = found {
                    corner.vertex = found;
                }
                if let ChamferVertexSizeDef::Edges(edges) = &mut corner.size {
                    for edge in edges {
                        let Some(found) = edge_now(&edge.edge) else {
                            return false;
                        };
                        edge.edge = found;
                    }
                }
                true
            });
            lost |= copy.vertices.len() < corners;
            (!copy.sets.is_empty() || !copy.vertices.is_empty())
                .then_some(FeatureDef::Chamfer(copy))
        }
        FeatureDef::Thread(thread) => {
            let mut copy = thread.clone();
            copy.faces = thread
                .faces
                .iter()
                .filter_map(|f| face_now(&f.face).map(|face| FaceRef { body: f.body, face }))
                .collect();
            lost |= copy.faces.len() < thread.faces.len();
            (!copy.faces.is_empty()).then_some(FeatureDef::Thread(copy))
        }
        // A face is kept with its fixed edge, both found.
        FeatureDef::Draft(draft) => {
            let mut copy = draft.clone();
            copy.faces = Vec::new();
            copy.fixed_edges = Vec::new();
            for (i, face) in draft.faces.iter().enumerate() {
                let Some(face) = face_now(face) else {
                    continue;
                };
                if let Some(edge) = draft.fixed_edges.get(i) {
                    let Some(edge) = edge_now(edge) else {
                        continue;
                    };
                    copy.fixed_edges.push(edge);
                }
                copy.faces.push(face);
            }
            lost |= copy.faces.len() < draft.faces.len();
            // A parting line (mitcad#4618): the edges found.
            if draft.from_parting_line() {
                copy.parting_edges = draft.parting_edges.iter().filter_map(&edge_now).collect();
                lost |= copy.parting_edges.len() < draft.parting_edges.len();
                let whole = draft.faces.is_empty() || !copy.faces.is_empty();
                (whole && !copy.parting_edges.is_empty()).then_some(FeatureDef::Draft(copy))
            } else {
                (!copy.faces.is_empty()).then_some(FeatureDef::Draft(copy))
            }
        }
        _ => None,
    }?;
    Some((def, lost))
}

/// The copies of several elements as one definition: all their sets.
fn merged(copies: &[(u32, FeatureDef)]) -> FeatureDef {
    let mut all = copies[0].1.clone();
    for (_, copy) in &copies[1..] {
        match (&mut all, copy) {
            (FeatureDef::Fillet(all), FeatureDef::Fillet(copy)) => {
                all.sets.extend(copy.sets.iter().cloned());
            }
            (FeatureDef::Chamfer(all), FeatureDef::Chamfer(copy)) => {
                all.sets.extend(copy.sets.iter().cloned());
                all.vertices.extend(copy.vertices.iter().cloned());
            }
            (FeatureDef::Thread(all), FeatureDef::Thread(copy)) => {
                all.faces.extend(copy.faces.iter().cloned());
            }
            _ => {}
        }
    }
    all
}

/// The face where `face`, one `thread` threads, lies moved by `transform`
/// (mitcad#733): on the bodies in order, a cylindrical face of the same
/// radius (times a scale's factor) on the moved axis with the moved ends
/// (within [`PLACE`]); the thread's own faces are not their copies. `original`: the body before the
/// thread. None when no body has a face there.
fn face_at_place<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    (original, face): (&K::Shape, &FaceName),
    thread: &super::ThreadDef,
    transform: &Transform,
    bodies: &[BodyUid],
) -> Option<FaceRef> {
    let near = |a: [f64; 3], b: [f64; 3]| mitcad_vec3::distance(a, b) <= PLACE;
    let c = ctx.kernel.face_cylinder(original, face).ok()?;
    let [a, b] = cylinder_ends(&c).map(|p| transform.apply_point(p));
    // (As wide as the original, or scaled with it, mitcad#6741.)
    let radius = if transform.is_orthogonal() {
        c.radius
    } else {
        c.radius * scaled_whole(transform, transform.apply_vector(c.axis.direction)).diameters
    };
    bodies.iter().find_map(|body| {
        let shape = set.get(*body)?;
        let listed = ctx.kernel.faces(shape).ok()?;
        listed
            .into_iter()
            .filter_map(|f| f.names.first()?.parse::<FaceName>().ok())
            .filter(|name| {
                !thread
                    .faces
                    .iter()
                    .any(|t| t.body == *body && t.face == *name)
            })
            .find(|name| {
                ctx.kernel.face_cylinder(shape, name).is_ok_and(|other| {
                    let [p, q] = cylinder_ends(&other);
                    (other.radius - radius).abs() <= PLACE
                        && ((near(p, a) && near(q, b)) || (near(p, b) && near(q, a)))
                })
            })
            .map(|name| FaceRef {
                body: *body,
                face: name,
            })
    })
}

/// Where a copy of a thread goes ([`thread_copy`]): the pattern's places, the
/// thread's own among them, the element, and where that took the thread.
struct CopyPlace<'a> {
    places: &'a [Placed],
    place: &'a Placed,
    element: &'a Element,
    moved: &'a Moved,
}

/// The copy of another size that the pattern made of `face`, one a thread is
/// on, where the thread's copy goes (mitcad#7129): the copy, by its name, of
/// the feature that made the face at the place among the pattern's that takes
/// the face's own feature where `to` takes the thread. A hole built again
/// keeps its depth, so its wall's ends are not the original's scaled
/// ([`face_at_place`]). The copy must lie on the moved axis, as wide as a
/// thread's copy there takes it. `original`: the body before the thread. None
/// when the pattern made no such copy.
fn scaled_copy_at_place<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    (original, face): (&K::Shape, &FaceName),
    to: &CopyPlace<'_>,
    bodies: &[BodyUid],
) -> Option<FaceRef> {
    use mitcad_vec3::{cross, distance, norm, sub, unit};
    // The face as its feature made it, and that feature's places, whose
    // copies of it are named so.
    let made = as_made(face);
    let named = |place: &Placed| {
        let steps = place.steps.iter();
        steps.fold(made.clone(), |name, (_, step)| step.face(name))
    };
    let of_made = |place: &&Placed| place.feature == made.feature;
    let places: Vec<&Placed> = to.places.iter().filter(of_made).collect();
    // Where the thread's place takes the feature: from the copy the thread
    // is on.
    let on = places.iter().find(|p| named(p) == *face)?.at();
    let at = to.place.at().after(&on);
    let ends = cylinder_ends(&ctx.kernel.face_cylinder(original, made).ok()?);
    let there = places.iter().find(|p| {
        let own = p.at();
        ends.iter()
            .all(|end| distance(own.apply_point(*end), at.apply_point(*end)) <= PLACE)
    })?;
    let name = to.element.instance(ctx.uid).face(named(there));
    let threaded = ctx.kernel.face_cylinder(original, face).ok()?;
    let by = &to.moved.by;
    let axis = by.apply_vector(threaded.axis.direction);
    let radius = threaded.radius * to.moved.thread_scale(ctx, &name, axis).diameters;
    let ends = cylinder_ends(&threaded).map(|end| by.apply_point(end));
    let body = bodies.iter().copied().find(|body| {
        let Some(shape) = set.get(*body) else {
            return false;
        };
        let exact = super::renamed::find_face(ctx.kernel, shape, &name);
        matches!(exact, Ok(None))
            && ctx.kernel.face_cylinder(shape, &name).is_ok_and(|copy| {
                let along = unit(copy.axis.direction);
                let off = |end: [f64; 3]| {
                    along.map(|along| norm(cross(sub(end, copy.axis.origin), along)))
                };
                (copy.radius - radius).abs() <= PLACE
                    && ends.iter().all(|e| off(*e).is_some_and(|off| off <= PLACE))
            })
    })?;
    Some(FaceRef { body, face: name })
}

/// The face as its feature made it, inside the copies' names around it.
fn as_made(face: &FaceName) -> &FaceName {
    let mut made = face;
    while let Some(inner) = crate::copied_faces::copied(made) {
        made = inner;
    }
    made
}

/// The ends of a round face's axis.
fn cylinder_ends(c: &crate::kernel::Cylinder) -> [[f64; 3]; 2] {
    [
        c.axis.origin,
        std::array::from_fn(|i| c.axis.origin[i] + c.length * c.axis.direction[i]),
    ]
}

/// A thread's copy, and those of its faces that were found by their places.
struct ThreadCopy {
    thread: super::ThreadDef,
    placed: Vec<FaceName>,
}

/// The copy of `thread` (feature `uid`, on body `home`) at the element that
/// `names` names and `to` moves to, on `bodies`:
/// - Where no copied feature made its faces (a pattern of the thread alone,
///   mitcad#733), on the faces at their places ([`face_at_place`]); None
///   when one has none there.
/// - Else on the copies of the faces the copied features made, each by its
///   name, or by its place where no body has that name (mitcad#6745: a
///   mirror of a hole, a pattern of the hole, its thread and a pattern of
///   the thread copies the holes by the hole's pattern, the threads by the
///   thread's own). A face with neither keeps its name, for the caller to
///   leave out with its warning.
///
/// A copy of another size is looked for among the copies the pattern made of
/// the face first ([`scaled_copy_at_place`], mitcad#7129).
fn thread_copy<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    (uid, home): (FeatureUid, BodyUid),
    thread: &super::ThreadDef,
    names: &CopyNames<'_>,
    to: &CopyPlace<'_>,
    bodies: &[BodyUid],
) -> Option<ThreadCopy> {
    // The body before the thread, read when a place is looked for.
    let mut before: Option<Option<K::Shape>> = None;
    let mut at_place = |face: &FaceName| {
        let original = before
            .get_or_insert_with(|| input_shape(ctx, uid, home))
            .as_ref()?;
        let by = &to.moved.by;
        let scaled = if by.is_orthogonal() {
            None
        } else {
            scaled_copy_at_place(ctx, set, (original, face), to, bodies)
        };
        scaled.or_else(|| face_at_place(ctx, set, (original, face), thread, by, bodies))
    };
    let mut copy = thread.clone();
    copy.faces.clear();
    let mut placed = Vec::new();
    // The faces a copied feature made, each with its copy's name.
    let copied: Vec<(&FaceRef, FaceName)> = thread
        .faces
        .iter()
        .map(|f| (f, names.face(&f.face)))
        .filter(|(_, name)| !thread.faces.iter().any(|f| f.face == *name))
        .collect();
    if copied.is_empty() {
        for face in &thread.faces {
            let found = at_place(&face.face)?;
            placed.push(found.face.clone());
            copy.faces.push(found);
        }
    }
    for (face, name) in copied {
        let by_name = bodies.iter().any(|body| {
            set.get(*body)
                .is_some_and(|s| super::renamed::find_face(ctx.kernel, s, &name).is_ok())
        });
        let found = if by_name { None } else { at_place(&face.face) };
        copy.faces.push(match found {
            Some(found) => {
                placed.push(found.face.clone());
                found
            }
            None => FaceRef {
                body: face.body,
                face: name,
            },
        });
    }
    Some(ThreadCopy {
        thread: copy,
        placed,
    })
}

/// Where a pattern or mirror took the original of a copy.
struct Moved {
    /// The element's transform after the inner patterns'.
    by: Transform,
    /// What the diameters of a hole there were scaled by where the pattern
    /// built it again at its place, its depth its own
    /// ([`built_again_factor`]); None where it moved or scaled the finished
    /// hole.
    built_again: Option<f64>,
}

impl Moved {
    /// What the thread on `face`, a round copy there whose axis runs along
    /// `axis`, is scaled by (mitcad#6741): the wall of a hole built again
    /// has its diameter scaled and its depth its own; any other face was
    /// scaled whole, along its axis too.
    fn thread_scale<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        face: &FaceName,
        axis: [f64; 3],
    ) -> ThreadScale {
        if self.by.is_orthogonal() {
            return ThreadScale::NONE;
        }
        let hole = ctx
            .feature_entry(as_made(face).feature)
            .is_ok_and(|entry| matches!(entry.def, FeatureDef::Hole(_)));
        match self.built_again.filter(|_| hole) {
            Some(factor) => ThreadScale {
                diameters: factor,
                along: 1.0,
            },
            None => scaled_whole(&self.by, axis),
        }
    }
}

/// What `transform` scales a round face by whose image's axis runs along
/// `axis`: across the axis (alike in every direction, as the image is round
/// too) and along it.
fn scaled_whole(transform: &Transform, axis: [f64; 3]) -> ThreadScale {
    use mitcad_vec3::{cross, norm};
    let determinant = transform.determinant();
    // The axis taken back by the inverse of the linear part, whose columns
    // are the rows' cross products over the determinant.
    let [a, b, c] = transform.linear;
    let columns = [cross(b, c), cross(c, a), cross(a, b)];
    let back: [f64; 3] =
        std::array::from_fn(|i| (0..3).map(|k| columns[k][i] * axis[k]).sum::<f64>() / determinant);
    let along = norm(axis) / norm(back);
    let diameters = (determinant.abs() / along).sqrt();
    if along.is_finite() && diameters.is_finite() && along > 0.0 && diameters > 0.0 {
        ThreadScale { diameters, along }
    } else {
        ThreadScale::NONE
    }
}

/// Keeps the faces of `body` that the pattern put cosmetic thread `thread`
/// on by their places ([`thread_copy`]), as they are on `before`, the
/// body before the thread: their names do not tell of it (mitcad#6742). Each
/// with what its thread was scaled by (mitcad#7129).
fn keep_placed<'f, K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    thread: FeatureUid,
    (body, before): (BodyUid, &K::Shape),
    faces: impl Iterator<Item = &'f ThreadedFace>,
) {
    for (_, face, scale) in faces {
        let Ok(cylinder) = ctx.kernel.face_cylinder(before, face) else {
            continue;
        };
        // (Again where the copies are made another way.)
        ctx.placed_threads
            .retain(|p| p.thread != thread || p.body != body || p.face != *face);
        ctx.placed_threads.push(PlacedThread {
            thread,
            body,
            face: face.clone(),
            cylinder,
            scale: *scale,
        });
    }
}

/// The most copies of a fillet or chamfer applied in one operation.
const DRESSED_AT_ONCE: usize = 128;

/// Rounds, bevels or threads `shape` (of `body`) by the copies' definitions
/// of the elements in `group` (one operation), their new faces named after
/// `pattern`. A modelled thread's copies are turned as the original moved
/// to each (`moves`: where the elements took it, mitcad#733). `feature`: the
/// fillet, chamfer or thread repeated. A fillet or chamfer that fails is
/// kept for the import's failure dump while a recording runs
/// ([`crate::dressup_record`], mitcad#2722). `threaded` gets the faces that
/// have the thread.
fn dress<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    (pattern, feature): (FeatureUid, FeatureUid),
    group: &[(u32, FeatureDef)],
    moves: &HashMap<u32, Moved>,
    (body, shape): (BodyUid, &K::Shape),
    threaded: &mut Vec<ThreadedFace>,
) -> Result<K::Shape, String> {
    if matches!(group.first(), Some((_, FeatureDef::Draft(_)))) {
        return dress_drafts(ctx, (pattern, feature), group, moves, shape);
    }
    let def = merged(group);
    let result = match &def {
        FeatureDef::Fillet(fillet) => fillet.round(ctx, pattern, shape),
        FeatureDef::Chamfer(chamfer) => chamfer.bevel(ctx, pattern, shape),
        _ => {
            let on = (body, shape);
            return dress_threads(ctx, (pattern, feature), def, group, moves, on, threaded);
        }
    };
    if let Err(error) = &result {
        crate::dressup_record::record(|| {
            failure(ctx, (pattern, feature), group, &def, shape, error)
        });
    }
    result
}

/// What the kernel was given for a fillet's or chamfer's copies that it
/// failed (`def`, the copies of `group` merged, on `shape`), for the
/// import's failure dump (mitcad#2722): the definition with its parameters
/// as their values, the body as the kernel stores it.
fn failure<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    (pattern, feature): (FeatureUid, FeatureUid),
    group: &[(u32, FeatureDef)],
    def: &FeatureDef,
    shape: &K::Shape,
    error: &str,
) -> crate::dressup_record::DressupFailure {
    let params = ctx.env.params;
    let valued = def.map_params(&mut |_, id| {
        // (A parameter without a value is written as null.)
        Ok::<_, ()>(super::ValueInput::Number(
            params.value(*id).unwrap_or(f64::NAN),
        ))
    });
    crate::dressup_record::DressupFailure {
        kind: if matches!(def, FeatureDef::Fillet(_)) {
            "fillet"
        } else {
            "chamfer"
        },
        pattern,
        feature,
        elements: group.iter().map(|(index, _)| *index).collect(),
        def: valued
            .ok()
            .and_then(|d| serde_json::to_value(d).ok())
            .unwrap_or(serde_json::Value::Null),
        input: ctx.kernel.shape_bytes(shape).unwrap_or_default(),
        error: error.to_owned(),
    }
}

/// [`dress`] for drafts (mitcad#3069): each element's copy in turn, about
/// draft `feature`'s fixed plane moved by the element's transform
/// (`moves`); the plane is measured once, where the original is.
fn dress_drafts<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    (pattern, feature): (FeatureUid, FeatureUid),
    group: &[(u32, FeatureDef)],
    moves: &HashMap<u32, Moved>,
    shape: &K::Shape,
) -> Result<K::Shape, String> {
    let entry = ctx.feature_entry(feature)?;
    let FeatureDef::Draft(original) = &entry.def else {
        return Err(format!("{} is not a draft", entry.name));
    };
    let before = input_shape(ctx, feature, original.body);
    let plane = original.pull_plane(ctx, before.as_ref())?;
    let mut drafted = shape.clone();
    for (index, copy) in group {
        let FeatureDef::Draft(copy) = copy else {
            continue;
        };
        let transform = moves
            .get(index)
            .map(|moved| moved.by)
            .ok_or_else(|| format!("the copy of {} at element {index} has no place", entry.name))?;
        drafted = copy.draft_copy(ctx, pattern, &drafted, plane, &transform)?;
    }
    Ok(drafted)
}

/// A copy of a face to thread: its element, its name, and the transform
/// that took the original there.
type ThreadedCopy = (u32, FaceName, Option<Transform>);

/// A copy of a face that has its thread: its element, its name, and what the
/// thread was scaled by.
type ThreadedFace = (u32, FaceName, ThreadScale);

/// [`dress`] for threads: those of the original's size in one operation,
/// then those of each other size (mitcad#6741). `made` gets the faces
/// threaded: not those left without the thread, and none when it fails.
/// `feature`: the thread repeated.
fn dress_threads<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    (pattern, feature): (FeatureUid, FeatureUid),
    def: FeatureDef,
    group: &[(u32, FeatureDef)],
    moves: &HashMap<u32, Moved>,
    (body, shape): (BodyUid, &K::Shape),
    made: &mut Vec<ThreadedFace>,
) -> Result<K::Shape, String> {
    let FeatureDef::Thread(thread) = def else {
        return Err("only fillets, chamfers, threads and drafts are repeated on copies".to_owned());
    };
    let mut runs: Vec<(ThreadScale, Vec<ThreadedCopy>)> = vec![(ThreadScale::NONE, Vec::new())];
    for (index, copy) in group {
        let FeatureDef::Thread(copy) = copy else {
            continue;
        };
        let moved = moves.get(index);
        for face in &copy.faces {
            let scale = match moved.filter(|m| !m.by.is_orthogonal()) {
                None => ThreadScale::NONE,
                Some(moved) => match ctx.kernel.face_cylinder(shape, &face.face) {
                    Ok(cylinder) => moved.thread_scale(ctx, &face.face, cylinder.axis.direction),
                    // (A shaft a pattern scaled across itself only is no
                    // longer round where its axis lies in that plane.)
                    Err(_) => {
                        left_unthreaded(ctx, *index, "the scaled copy of its face is not round");
                        continue;
                    }
                },
            };
            let place = (*index, face.face.clone(), moved.map(|m| m.by));
            match runs.iter_mut().find(|(s, _)| same_scale(*s, scale)) {
                Some((_, copies)) => copies.push(place),
                None => runs.push((scale, vec![place])),
            }
        }
    }
    let mut threaded = shape.clone();
    let mut done: Vec<ThreadedFace> = Vec::new();
    for (scale, copies) in runs.iter().filter(|(_, copies)| !copies.is_empty()) {
        threaded = if *scale == ThreadScale::NONE {
            let faces = faces_of(copies);
            let next = thread.thread_on(ctx, pattern, body, &threaded, &faces)?;
            done.extend(threaded_faces(copies, *scale));
            next
        } else {
            thread_scaled(
                ctx,
                (pattern, &thread),
                (body, &threaded),
                copies,
                *scale,
                &mut done,
            )?
        };
    }
    // A cosmetic tapering thread's cone takes the copy's face along the
    // thread's part, and no body has the copy without it: the threads query
    // measures the thread on the face as it was (mitcad#6736), as a tapped
    // hole keeps its walls. So are the walls of holes that a modelled thread
    // or an undercut takes, for CAM (mitcad#7247).
    if thread.takes_faces() {
        let coned = thread.tapers() && !thread.modeled;
        for (_, face, scale) in &done {
            let Ok(cylinder) = ctx.kernel.face_cylinder(shape, face) else {
                continue;
            };
            if !coned && !cylinder.internal {
                continue;
            }
            // (Again where the copies are made another way.)
            ctx.threaded_walls
                .retain(|w| w.body != body || w.wall != *face);
            ctx.threaded_walls.push(ThreadedWall {
                body,
                wall: face.clone(),
                cylinder,
                start_high: thread.location.is_high(),
                thread: Some(feature),
                scale: *scale,
            });
        }
    }
    made.extend(done);
    Ok(threaded)
}

/// `copies` with their thread, scaled by `scale`.
fn threaded_faces(
    copies: &[ThreadedCopy],
    scale: ThreadScale,
) -> impl Iterator<Item = ThreadedFace> + '_ {
    copies
        .iter()
        .map(move |(index, face, _)| (*index, face.clone(), scale))
}

/// Whether two copies are of one size: their factors alike but for the
/// rounding of their transforms.
fn same_scale(a: ThreadScale, b: ThreadScale) -> bool {
    (a.diameters - b.diameters).abs() <= 1e-9 * a.diameters.max(b.diameters)
        && (a.along - b.along).abs() <= 1e-9 * a.along.max(b.along)
}

fn faces_of(copies: &[ThreadedCopy]) -> Vec<(FaceName, Option<Transform>)> {
    copies
        .iter()
        .map(|(_, face, moved)| (face.clone(), *moved))
        .collect()
}

/// The thread on `copies` of another size, all scaled by `scale`
/// (mitcad#6741): in one operation, else (when that fails) one after
/// another. A copy that cannot have the thread (no size of the series is as
/// small) is left without it and says why, as a pattern leaves out such a
/// copy of a tapped hole; `done` gets the faces threaded.
fn thread_scaled<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    (pattern, thread): (FeatureUid, &super::ThreadDef),
    (body, shape): (BodyUid, &K::Shape),
    copies: &[ThreadedCopy],
    scale: ThreadScale,
    done: &mut Vec<ThreadedFace>,
) -> Result<K::Shape, String> {
    let faces = faces_of(copies);
    match thread.thread_on_scaled(ctx, pattern, (body, shape), &faces, scale) {
        Ok(threaded) => {
            done.extend(threaded_faces(copies, scale));
            Ok(threaded)
        }
        Err(e) if KernelError::is_out_of_memory(&e) || e.contains("canceled") => Err(e),
        Err(e) if copies.len() == 1 => {
            left_unthreaded(ctx, copies[0].0, &e);
            Ok(shape.clone())
        }
        Err(_) => {
            let mut threaded = shape.clone();
            for one in copies {
                let one = std::slice::from_ref(one);
                threaded =
                    thread_scaled(ctx, (pattern, thread), (body, &threaded), one, scale, done)?;
            }
            Ok(threaded)
        }
    }
}

/// Warns that the copy at element `index` has no thread, and why.
fn left_unthreaded<K: Kernel>(ctx: &mut EvalContext<'_, K>, index: u32, why: &str) {
    ctx.warn(format!("copy {index} is left without its thread: {why}"));
}

/// Warns that the copies of the fillet, chamfer, thread or draft `name` at
/// `elements` are left out. `corners`: it cuts corners off (a vertex
/// chamfer, mitcad#4022), not edges.
pub(super) fn warn_left_out<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    name: &str,
    corners: bool,
    elements: &[u32],
) {
    let list = elements
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    // One whole message for one element and for several (mitcad#3005).
    ctx.warn(match (corners, elements.len() > 1) {
        (false, true) => {
            format!("{name} is not repeated where the copies lack its edges (elements {list})")
        }
        (false, false) => {
            format!("{name} is not repeated where the copies lack its edges (element {list})")
        }
        (true, true) => format!(
            "{name} is not repeated where the copies lack the corners it cuts off (elements {list})"
        ),
        (true, false) => format!(
            "{name} is not repeated where the copies lack the corners it cuts off (element {list})"
        ),
    });
}

/// The fillet, chamfer, thread or draft at `place` applied again on its
/// copies at the elements (see the module's documentation), after the inner
/// patterns that took it to this place (patterns of patterns). The copies
/// go on the bodies that have their edges, its own body first. False when no
/// copy finds an edge; fails when the operation fails on a copy. `places`:
/// all the pattern's.
pub(super) fn repeat_dressup<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    (places, place): (&[Placed], &Placed),
    elements: &[Element],
    copied: &BTreeSet<FeatureUid>,
    dressups: &BTreeSet<FeatureUid>,
) -> Result<bool, String> {
    let (uid, steps) = (place.feature, &place.steps);
    let entry = ctx.feature_entry(uid)?;
    // Its result read, so that its changes recompute the pattern (and its
    // input body with them); one that failed is not repeated.
    ctx.feature_changed_bodies(uid)?;
    let home = match &entry.def {
        FeatureDef::Fillet(fillet) => fillet.body,
        FeatureDef::Chamfer(chamfer) => chamfer.body,
        FeatureDef::Thread(thread) => thread
            .faces
            .first()
            .map(|f| f.body)
            .ok_or_else(|| format!("{} threads no face", entry.name))?,
        FeatureDef::Draft(draft) => draft.body,
        _ => {
            return Err(format!(
                "{} is not a fillet, chamfer, thread or draft",
                entry.name
            ));
        }
    };
    let pattern = ctx.uid;
    // A mirror whose images round only the edges they have by their names
    // (mitcad#3108): a fillet's or chamfer's edge no image has by its name
    // is left out at that image, not looked for at its place.
    let by_name_only = matches!(entry.def, FeatureDef::Fillet(_) | FeatureDef::Chamfer(_))
        && ctx
            .feature_entry(pattern)
            .is_ok_and(|p| matches!(&p.def, FeatureDef::Mirror(m) if m.edges_by_name));
    // The bodies to look on: the fillet's own first, then those the
    // pattern changed or made (copied faces are only there), then the
    // others (edges found by their place).
    let mut changed = set.changed();
    if let Some(at) = changed.iter().position(|b| *b == home) {
        changed[..=at].rotate_right(1);
    }
    let mut bodies = changed.clone();
    if !bodies.contains(&home) && set.get(home).is_some() {
        bodies.insert(0, home);
    }
    bodies.extend(
        set.uids()
            .into_iter()
            .filter(|b| !changed.contains(b) && *b != home),
    );
    // Where the edges were before the fillet, and the bodies' edges, for
    // the copies found by their place (measured when needed).
    let named = named_edges(&entry.def);
    let mut originals: Option<Vec<EdgeMiddle>> = None;
    // The body before the fillet, for pieces of a rim (mitcad#4715).
    let mut before: Option<Option<K::Shape>> = None;
    let mut middles: BTreeMap<BodyUid, Vec<EdgeMiddle>> = BTreeMap::new();
    // A vertex chamfer's corners, where they were before it and the
    // bodies' vertices, for the copies found by their place (mitcad#4022).
    let corners = named_corners(&entry.def);
    let mut corner_points: Option<Vec<Option<[f64; 3]>>> = None;
    let mut positions: BTreeMap<BodyUid, Vec<VertexPosition>> = BTreeMap::new();
    let at = steps
        .iter()
        .fold(Transform::IDENTITY, |done, (t, _)| t.after(&done));
    let mut work: Vec<(BodyUid, Vec<(u32, FeatureDef)>)> = Vec::new();
    // The elements' transforms, for the copies of modelled threads.
    let mut moves: HashMap<u32, Moved> = HashMap::new();
    // The faces a thread's copies found by their places, by element.
    let mut by_places: HashMap<u32, Vec<FaceName>> = HashMap::new();
    let mut missing = Vec::new();
    // Where the last copy's edge was found by its name: the copies of one
    // element after another lie on bodies in that order (a pattern's new
    // bodies), so the search for the next goes on from there. Scanning
    // every body for every element took 5 s for 372 copies on bodies of
    // their own (mitcad#673).
    let mut last_hit = 0;
    // Whether a copy leaves edges as they are (mitcad#3375).
    let mut leaves_edges = false;
    for element in elements {
        let mut instances: Vec<Instance> = steps.iter().map(|(_, i)| *i).collect();
        instances.push(element.instance(pattern));
        let unrounded = unrounded_at(ctx, &instances);
        let own = if unrounded.is_empty() {
            None
        } else {
            leaves_edges = true;
            // (Every edge of it: nothing to round at this copy.)
            let Some(own) = without_edges(&entry.def, &unrounded) else {
                continue;
            };
            Some(own)
        };
        let def = own.as_ref().unwrap_or(&entry.def);
        let mut names = CopyNames {
            pattern,
            copied,
            dressups,
            instances,
            placed: HashMap::new(),
            placed_vertices: HashMap::new(),
        };
        let transform = element.transform.after(&at);
        let mut unfound = false;
        // Edges left out because the copy lacks them by their names
        // (`by_name_only`).
        let mut left_out = false;
        // The body a copied edge was found on by its name.
        let mut hint: Option<BodyUid> = None;
        for edge in named.iter().filter(|e| !unrounded.contains(e)) {
            let copy = names.edge(edge);
            let by_name = copy != *edge && {
                let n = changed.len();
                let hit = (0..n).map(|k| (last_hit + k) % n).find(|&i| {
                    set.get(changed[i])
                        .is_some_and(|s| ctx.kernel.count_edges(s, &copy) > 0)
                });
                if let Some(i) = hit {
                    last_hit = i;
                    hint.get_or_insert(changed[i]);
                }
                hit.is_some()
            };
            // A face of the edge the copy keeps that is a piece of a split
            // face (mitcad#4896): the copy's rim may lie on other pieces of
            // it too.
            let widened = names.widened(edge).filter(|_| copy != *edge);
            if by_name && widened.is_none() {
                continue;
            }
            // A piece of a rim (`#k`) whose copy lies in other pieces
            // (mitcad#4715): the copy's edges between the copies of its
            // faces along the original moved there; and a rim on a piece
            // of a face the copy keeps, whose copy lies on other pieces of
            // that face, found by its name or not (mitcad#4896: a hole and
            // the chamfer of its rim on a plate's underside patterned round
            // a ring, two copies across a rib under the plate, which cuts
            // the underside in two there and the copy's rim into an arc on
            // each piece; both are the copy's rim). Found by the faces'
            // names, so also for a mirror that takes edges by name only.
            if copy != *edge && (edge.index.is_some() || widened.is_some()) {
                let originals = originals.get_or_insert_with(|| {
                    input_shape(ctx, uid, home)
                        .and_then(|s| ctx.kernel.edge_middles(&s).ok())
                        .unwrap_or_default()
                });
                let before = before.get_or_insert_with(|| input_shape(ctx, uid, home));
                let whole = widened.clone().unwrap_or_else(|| {
                    let mut whole = copy.clone();
                    whole.index = None;
                    whole
                });
                let mut pieces = Vec::new();
                let mut on_body = None;
                for original in originals.iter().filter(|m| {
                    m.name
                        .parse::<EdgeName>()
                        .is_ok_and(|n| edge_matches(&n, edge))
                }) {
                    let Ok(original_name) = original.name.parse::<EdgeName>() else {
                        continue;
                    };
                    for body in &changed {
                        let Some(shape) = set.get(*body) else {
                            continue;
                        };
                        let on = middles
                            .entry(*body)
                            .or_insert_with(|| ctx.kernel.edge_middles(shape).unwrap_or_default());
                        let candidates: Vec<EdgeMiddle> = on
                            .iter()
                            .filter(|m| {
                                m.name
                                    .parse::<EdgeName>()
                                    .is_ok_and(|n| edge_matches(&n, &whole))
                            })
                            .cloned()
                            .collect();
                        // (Found by its name and nothing on the other
                        // pieces: nothing to add.)
                        let only_named = by_name
                            && candidates.iter().all(|m| {
                                m.name
                                    .parse::<EdgeName>()
                                    .is_ok_and(|n| edge_matches(&n, &copy))
                            });
                        if candidates.is_empty() || only_named {
                            continue;
                        }
                        let kernel = ctx.kernel;
                        let mut on_candidate = |name: &EdgeName, near: [f64; 3]| {
                            kernel
                                .path_point(
                                    shape,
                                    std::slice::from_ref(name),
                                    PathParameter::Near(near),
                                )
                                .ok()
                        };
                        let mut on_original = |near: [f64; 3]| {
                            before.as_ref().and_then(|b| {
                                kernel
                                    .path_point(
                                        b,
                                        std::slice::from_ref(&original_name),
                                        PathParameter::Near(near),
                                    )
                                    .ok()
                            })
                        };
                        let found = pieces_along_rim(
                            original,
                            &transform,
                            &candidates,
                            &mut on_candidate,
                            &mut on_original,
                        );
                        if !found.is_empty() {
                            on_body.get_or_insert(*body);
                            for piece in found {
                                if !pieces.contains(&piece) {
                                    pieces.push(piece);
                                }
                            }
                            break;
                        }
                    }
                }
                if by_name {
                    // (Found by its name: the pieces on the other pieces
                    // of the kept face join it; none, the name alone.)
                    if pieces.iter().any(|piece| !edge_matches(piece, &copy)) {
                        let mut all = vec![copy.clone()];
                        all.extend(
                            pieces
                                .into_iter()
                                .filter(|piece| !edge_matches(piece, &copy)),
                        );
                        names.placed.insert(edge.clone(), all);
                    }
                    continue;
                }
                if let Some(body) = on_body {
                    hint.get_or_insert(body);
                    names.placed.insert(edge.clone(), pieces);
                    continue;
                }
            }
            if by_name {
                continue;
            }
            if by_name_only {
                names.placed.insert(edge.clone(), Vec::new());
                left_out = true;
                continue;
            }
            let originals = originals.get_or_insert_with(|| {
                input_shape(ctx, uid, home)
                    .and_then(|s| ctx.kernel.edge_middles(&s).ok())
                    .unwrap_or_default()
            });
            let mut placed = Vec::new();
            for original in originals.iter().filter(|m| {
                m.name
                    .parse::<EdgeName>()
                    .is_ok_and(|n| edge_matches(&n, edge))
            }) {
                for body in &bodies {
                    let Some(shape) = set.get(*body) else {
                        continue;
                    };
                    let on = middles
                        .entry(*body)
                        .or_insert_with(|| ctx.kernel.edge_middles(shape).unwrap_or_default());
                    let found = at_place(original, &transform, on);
                    if !found.is_empty() {
                        placed.extend(found);
                        break;
                    }
                }
            }
            if placed.is_empty() {
                unfound = true;
            } else {
                names.placed.insert(edge.clone(), placed);
            }
        }
        // A vertex chamfer's corners (mitcad#4022): by their names where a
        // body the pattern changed or made has them, else by their places.
        for (k, (vertex, corner_edges)) in corners.iter().enumerate() {
            let copy = names.vertex(vertex);
            let by_name = copy != *vertex
                && changed.iter().any(|body| {
                    set.get(*body)
                        .is_some_and(|s| super::renamed::find_vertex(ctx.kernel, s, &copy).is_ok())
                });
            if by_name {
                continue;
            }
            if by_name_only {
                left_out = true;
                continue;
            }
            let points = corner_points.get_or_insert_with(|| {
                let before = input_shape(ctx, uid, home);
                corners
                    .iter()
                    .map(|(v, _)| {
                        before
                            .as_ref()
                            .and_then(|s| ctx.kernel.vertex_point(s, v).ok())
                    })
                    .collect()
            });
            let Some(original) = points[k] else {
                unfound = true;
                continue;
            };
            // The body's vertex there, then (Three Distances) its edges
            // along the original's.
            let found = bodies.iter().find_map(|body| {
                let shape = set.get(*body)?;
                let on = positions
                    .entry(*body)
                    .or_insert_with(|| ctx.kernel.vertex_positions(shape).unwrap_or_default());
                let there = vertex_at_place(original, &transform, on).filter(|v| v != vertex)?;
                Some((*body, there))
            });
            let placed = found.and_then(|(body, there)| {
                if corner_edges.is_empty() {
                    return Some(PlacedCorner {
                        vertex: there,
                        edges: Vec::new(),
                    });
                }
                let originals = originals.get_or_insert_with(|| {
                    input_shape(ctx, uid, home)
                        .and_then(|s| ctx.kernel.edge_middles(&s).ok())
                        .unwrap_or_default()
                });
                let shape = set.get(body)?;
                let on = middles
                    .entry(body)
                    .or_insert_with(|| ctx.kernel.edge_middles(shape).unwrap_or_default());
                let edges = corner_edges_at(&there, corner_edges, originals, &transform, on)?;
                Some(PlacedCorner {
                    vertex: there,
                    edges,
                })
            });
            match placed {
                Some(placed) => {
                    names.placed_vertices.insert(vertex.clone(), placed);
                }
                None => unfound = true,
            }
        }
        // A thread's copy goes on the faces that have the copies' names, or
        // lie at their places.
        let moved = Moved {
            by: transform,
            built_again: built_again_factor(ctx, place, element),
        };
        let copy = match def {
            FeatureDef::Thread(thread) => {
                let of = (uid, home);
                let to = CopyPlace {
                    places,
                    place,
                    element,
                    moved: &moved,
                };
                thread_copy(ctx, set, of, thread, &names, &to, &bodies).map(|copy| {
                    by_places.insert(element.index, copy.placed);
                    FeatureDef::Thread(copy.thread)
                })
            }
            _ => names.definition(def),
        };
        let Some(mut copy) = copy else {
            // (No edge of it on this image by its name: nothing to round
            // there, as asked.)
            if !left_out {
                missing.push(element.index);
            }
            continue;
        };
        // A mirror's image of a modelled thread turns the other way. A
        // cosmetic thread keeps its designation (mitcad#733): it is the
        // tapped size, and no stored design shows a mirrored one
        // left-handed.
        if let FeatureDef::Thread(thread) = &mut copy
            && thread.modeled
            && transform.determinant() < 0.0
        {
            thread.thread.right_handed = !thread.thread.right_handed;
        }
        moves.insert(element.index, moved);
        // The body its edges were found on by name first, where it has the
        // whole copy; else the bodies in order.
        let on = |body: BodyUid| {
            let shape = set.get(body)?;
            present(ctx.kernel, shape, &copy).map(|(def, lost)| (body, def, lost))
        };
        let found = hint
            .and_then(on)
            .filter(|(_, _, lost)| !lost)
            .or_else(|| bodies.iter().copied().find_map(on));
        let Some((body, def, lost)) = found else {
            missing.push(element.index);
            continue;
        };
        if lost || unfound {
            missing.push(element.index);
        }
        match work.iter_mut().find(|(b, _)| *b == body) {
            Some((_, copies)) => copies.push((element.index, def)),
            None => work.push((body, vec![(element.index, def)])),
        }
    }
    // A rounding of edges of faces the pattern copies, whose copies lack
    // them at every element (mitcad#4080): left out with the warning below,
    // as where some elements lack them.
    let cut_differently =
        !by_name_only && !missing.is_empty() && rounds_copied_edges(&entry.def, uid, copied);
    if work.is_empty() && !cut_differently {
        // Every image lacks its edges by their names: repeated nowhere, as
        // asked, which is no failure.
        // (Or it leaves every edge as it is, mitcad#3375.)
        return Ok((by_name_only || leaves_edges) && missing.is_empty());
    }
    if !missing.is_empty() {
        warn_left_out(ctx, &entry.name, !corners.is_empty(), &missing);
    }
    for (body, copies) in work {
        let mut dressed = set.get(body).cloned().expect("the body has the copies");
        let mut threaded: Vec<ThreadedFace> = Vec::new();
        // In groups of at most DRESSED_AT_ONCE copies: the kernel compares
        // every pair of the roundings of one operation (a thousand copies of
        // a rounding took a minute in that alone).
        for group in copies.chunks(DRESSED_AT_ONCE) {
            let of = (pattern, uid);
            dressed = match dress(ctx, of, group, &moves, (body, &dressed), &mut threaded) {
                Ok(dressed) => dressed,
                Err(e) if group.len() == 1 => {
                    return Err(format!("{} at element {}: {e}", entry.name, group[0].0));
                }
                // One element after another, where the copies' roundings get
                // in each other's way at once.
                Err(_) => {
                    let mut dressed = dressed;
                    for one in group {
                        dressed = dress(
                            ctx,
                            of,
                            std::slice::from_ref(one),
                            &moves,
                            (body, &dressed),
                            &mut threaded,
                        )
                        .map_err(|e| format!("{} at element {}: {e}", entry.name, one.0))?;
                    }
                    dressed
                }
            };
        }
        if let FeatureDef::Thread(thread) = &entry.def
            && !thread.modeled
            && let Some(before) = set.get(body)
        {
            let faces = threaded.iter().filter(|(index, face, _)| {
                by_places
                    .get(index)
                    .is_some_and(|placed| placed.contains(face))
            });
            keep_placed(ctx, uid, (body, before), faces);
        }
        set.set(body, dressed);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::{ChamferCorner, ChamferDef, ChamferSetDef};
    use crate::parameters::ParamId;

    fn name(text: &str) -> FaceName {
        text.parse().unwrap()
    }

    fn edge(a: &str, b: &str) -> EdgeName {
        EdgeName::new(name(a), name(b))
    }

    #[test]
    fn copied_faces_take_the_instances_and_dressup_faces_the_pattern() {
        let copied: BTreeSet<FeatureUid> = [FeatureUid(4), FeatureUid(5), FeatureUid(7)].into();
        let dressups: BTreeSet<FeatureUid> = [FeatureUid(5)].into();
        let names = CopyNames {
            pattern: FeatureUid(9),
            copied: &copied,
            dressups: &dressups,
            instances: vec![
                Instance::new(FeatureUid(7), 1),
                Instance::new(FeatureUid(9), 2),
            ],
            placed: HashMap::new(),
            placed_vertices: HashMap::new(),
        };
        // A face of a copied feature, inner instance inside the outer one;
        // the plate's face stays.
        assert_eq!(
            names
                .edge(&edge("F4:side(c1)#1", "F2:end(r{c1})"))
                .to_string(),
            "E{F2:end(r{c1})|F9:inst2(F7:inst1(F4:side(c1)#1))}"
        );
        // A face the copied chamfer F5 made: the pattern's, its edge copied.
        assert_eq!(
            names
                .face(&name("F5:chamfer(E{F2:end(r{c1})|F4:side(c1)})#0"))
                .to_string(),
            "F9:chamfer(E{F2:end(r{c1})|F9:inst2(F7:inst1(F4:side(c1)))})#0"
        );
    }

    #[test]
    fn a_round_face_scaled_whole_is_scaled_across_and_along_its_axis() {
        let near = |scale: ThreadScale, diameters: f64, along: f64| {
            assert!(
                (scale.diameters - diameters).abs() < 1e-12 && (scale.along - along).abs() < 1e-12,
                "{scale:?}, not {diameters} and {along}"
            );
        };
        let axis = mitcad_vec3::unit([1.0, 2.0, 2.0]).unwrap();
        // Alike in every direction, mirrored or not.
        let half = Transform::scale([3.0, 4.0, 5.0], [0.5; 3]);
        near(scaled_whole(&half, axis), 0.5, 0.5);
        let mirror = Transform::mirror([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]).unwrap();
        near(scaled_whole(&half.after(&mirror), axis), 0.5, 0.5);
        // Across the pattern only: a shaft along the plane's normal keeps
        // its length.
        let flat = Transform::scale_in_plane([0.0; 3], axis, 0.8).unwrap();
        near(scaled_whole(&flat, axis), 0.8, 1.0);
    }

    #[test]
    fn edges_without_copied_faces_need_their_place_and_sides_follow_their_faces() {
        let copied: BTreeSet<FeatureUid> = [FeatureUid(3), FeatureUid(5)].into();
        let dressups: BTreeSet<FeatureUid> = [FeatureUid(5)].into();
        let names = CopyNames {
            pattern: FeatureUid(6),
            copied: &copied,
            dressups: &dressups,
            instances: vec![Instance::new(FeatureUid(6), 1)],
            placed: HashMap::new(),
            placed_vertices: HashMap::new(),
        };
        let two = |edges: Vec<EdgeName>| ChamferSetDef {
            edges,
            faces: Vec::new(),
            all_edges: false,
            size: ChamferSizeDef::TwoDistances {
                distance1: ParamId::from_raw(1),
                distance2: ParamId::from_raw(2),
            },
            reference_face: None,
            flip: false,
            tangent_chain: true,
        };
        // F3's side comes first in the original's name, the copy of it
        // after F4's face: the copy takes the other face. F2's edge has no
        // copied face.
        let swapped = edge("F3:side(c1)", "F4:end(r{c2})");
        let kept = edge("F2:end(r{c1})", "F3:side(c1)");
        let own = edge("F2:end(r{c1})", "F2:side(c1)");
        let chamfer = FeatureDef::Chamfer(ChamferDef {
            body: "F2.b0".parse().unwrap(),
            sets: vec![two(vec![swapped, kept, own.clone()])],
            corner: ChamferCorner::Chamfer,
            vertices: Vec::new(),
            setbacks: Vec::new(),
        });
        let FeatureDef::Chamfer(copy) = names.definition(&chamfer).unwrap() else {
            panic!("a chamfer");
        };
        let sets: Vec<(Vec<String>, bool)> = copy
            .sets
            .iter()
            .map(|s| (s.edges.iter().map(ToString::to_string).collect(), s.flip))
            .collect();
        assert_eq!(
            sets,
            [
                (
                    vec!["E{F4:end(r{c2})|F6:inst1(F3:side(c1))}".to_owned()],
                    true
                ),
                (
                    vec!["E{F2:end(r{c1})|F6:inst1(F3:side(c1))}".to_owned()],
                    false
                ),
            ]
        );
        // A chamfer of F2's edge only rounds nothing copied by name; found
        // by its place, the edge there is taken.
        let plate = FeatureDef::Chamfer(ChamferDef {
            body: "F2.b0".parse().unwrap(),
            sets: vec![two(vec![own.clone()])],
            corner: ChamferCorner::Chamfer,
            vertices: Vec::new(),
            setbacks: Vec::new(),
        });
        assert!(names.definition(&plate).is_none());
        let there = edge("F2:end(r{c1})", "F2:side(c3)");
        let names = CopyNames {
            placed: [(own, vec![there.clone()])].into(),
            ..names
        };
        let FeatureDef::Chamfer(copy) = names.definition(&plate).unwrap() else {
            panic!("a chamfer");
        };
        assert_eq!(copy.sets[0].edges, [there]);
    }

    #[test]
    fn edges_are_found_by_their_place() {
        let middle = |name: &str, point: [f64; 3]| EdgeMiddle {
            name: name.to_owned(),
            point,
            tangent: [0.0, 1.0, 0.0],
            length: 4.0,
        };
        let original = middle("E{F2:a|F2:b}", [1.0, 2.0, 3.0]);
        let body = [
            middle("E{F2:a|F2:c}", [11.0, 2.0, 3.0]),
            middle("E{F2:a|F2:d}", [21.0, 2.0, 3.0]),
            EdgeMiddle {
                length: 5.0,
                ..middle("E{F2:a|F2:e}", [31.0, 2.0, 3.0])
            },
        ];
        let moved = |x: f64| Transform::translation([x, 0.0, 0.0]);
        let found = |x: f64| -> Vec<String> {
            at_place(&original, &moved(x), &body)
                .iter()
                .map(ToString::to_string)
                .collect()
        };
        assert_eq!(found(10.0), ["E{F2:a|F2:c}"]);
        assert_eq!(found(20.0 + 5e-5), ["E{F2:a|F2:d}"]);
        // Too far, or another length.
        assert!(found(20.001).is_empty());
        assert!(found(30.0).is_empty());
        // Matching names: pieces of faces, numbers.
        let reference = edge("F2:a", "F2:b");
        assert!(edge_matches(&edge("F2:b#1", "F2:a"), &reference));
        assert!(edge_matches(&reference.clone().with_index(2), &reference));
        assert!(!edge_matches(&reference, &reference.clone().with_index(2)));
    }

    #[test]
    fn a_vertex_chamfers_corners_follow_the_copies() {
        // mitcad#4022: a vertex chamfer F3 of a box F2, patterned by F4.
        use crate::features::{ChamferEdgeDistanceDef, ChamferVertexDef};
        let vertex = |faces: &[&str]| VertexName::new(faces.iter().map(|f| name(f))).unwrap();
        let top = "F2:end(r{c1})";
        let (a, b) = ("F2:side(c2)", "F2:side(c3)");
        let corner = vertex(&[top, a, b]);
        let other = vertex(&["F2:start(r{c1})", a, b]);
        let edges = [edge(a, b), edge(top, a), edge(top, b)];
        let chamfer = FeatureDef::Chamfer(ChamferDef {
            body: "F2.b0".parse().unwrap(),
            sets: Vec::new(),
            corner: ChamferCorner::Chamfer,
            setbacks: Vec::new(),
            vertices: vec![
                ChamferVertexDef {
                    vertex: corner.clone(),
                    size: ChamferVertexSizeDef::Equal(ParamId::from_raw(1)),
                },
                ChamferVertexDef {
                    vertex: other.clone(),
                    size: ChamferVertexSizeDef::Edges(
                        edges
                            .iter()
                            .enumerate()
                            .map(|(k, e)| ChamferEdgeDistanceDef {
                                edge: e.clone(),
                                distance: ParamId::from_raw(2 + k as u32),
                            })
                            .collect(),
                    ),
                },
            ],
        });
        let copied: BTreeSet<FeatureUid> = [FeatureUid(2), FeatureUid(3)].into();
        let dressups: BTreeSet<FeatureUid> = [FeatureUid(3)].into();
        let names = CopyNames {
            pattern: FeatureUid(4),
            copied: &copied,
            dressups: &dressups,
            instances: vec![Instance::new(FeatureUid(4), 1)],
            placed: HashMap::new(),
            placed_vertices: HashMap::new(),
        };
        // The box copied: each corner at its copy, the Three Distances
        // edges with their distances.
        let inst = |face: &str| format!("F4:inst1({face})");
        let FeatureDef::Chamfer(copy) = names.definition(&chamfer).unwrap() else {
            panic!("a chamfer");
        };
        assert!(copy.sets.is_empty());
        assert_eq!(copy.vertices.len(), 2);
        assert_eq!(
            copy.vertices[0].vertex,
            vertex(&[&inst(top), &inst(a), &inst(b)])
        );
        assert_eq!(
            copy.vertices[0].size,
            ChamferVertexSizeDef::Equal(ParamId::from_raw(1))
        );
        assert_eq!(
            copy.vertices[1].vertex,
            vertex(&[&inst("F2:start(r{c1})"), &inst(a), &inst(b)])
        );
        let ChamferVertexSizeDef::Edges(copied_edges) = &copy.vertices[1].size else {
            panic!("three distances");
        };
        let expected: Vec<(EdgeName, ParamId)> = edges
            .iter()
            .enumerate()
            .map(|(k, e)| (names.edge(e), ParamId::from_raw(2 + k as u32)))
            .collect();
        let got: Vec<(EdgeName, ParamId)> = copied_edges
            .iter()
            .map(|e| (e.edge.clone(), e.distance))
            .collect();
        assert_eq!(got, expected);
        assert_ne!(got[0].0, edges[0]);

        // The chamfer patterned alone: no corner copied by its name; a
        // corner found at its place is taken there, the other left out.
        let alone: BTreeSet<FeatureUid> = [FeatureUid(3)].into();
        let names = CopyNames {
            copied: &alone,
            ..names
        };
        assert!(names.definition(&chamfer).is_none());
        let there = vertex(&[top, "F2:side(c1)", a]);
        let names = CopyNames {
            placed_vertices: [(
                corner.clone(),
                PlacedCorner {
                    vertex: there.clone(),
                    edges: Vec::new(),
                },
            )]
            .into(),
            ..names
        };
        let FeatureDef::Chamfer(copy) = names.definition(&chamfer).unwrap() else {
            panic!("a chamfer");
        };
        assert_eq!(copy.vertices.len(), 1);
        assert_eq!(copy.vertices[0].vertex, there);
        // A Three Distances corner found there takes the edges found along
        // its own.
        let near = vertex(&["F2:start(r{c1})", "F2:side(c1)", a]);
        let along = [
            edge("F2:side(c1)", a),
            edge("F2:start(r{c1})", "F2:side(c1)"),
            edge("F2:start(r{c1})", a),
        ];
        let names = CopyNames {
            placed_vertices: [(
                other.clone(),
                PlacedCorner {
                    vertex: near.clone(),
                    edges: edges.iter().cloned().zip(along.iter().cloned()).collect(),
                },
            )]
            .into(),
            ..names
        };
        let FeatureDef::Chamfer(copy) = names.definition(&chamfer).unwrap() else {
            panic!("a chamfer");
        };
        assert_eq!(copy.vertices.len(), 1);
        assert_eq!(copy.vertices[0].vertex, near);
        let ChamferVertexSizeDef::Edges(copied_edges) = &copy.vertices[0].size else {
            panic!("three distances");
        };
        let got: Vec<EdgeName> = copied_edges.iter().map(|e| e.edge.clone()).collect();
        assert_eq!(got, along);
    }

    #[test]
    fn a_corners_edges_are_found_by_their_direction_at_the_copy() {
        // A box corner at x = 40 mirrored to x = 0: the image's vertical
        // edge, its edge along y, and the edge along x it shares with the
        // original corner, which the original's chamfer shortened (its
        // middle moved, its direction kept).
        let middle = |a: &str, b: &str, point: [f64; 3], tangent: [f64; 3]| EdgeMiddle {
            name: edge(a, b).to_string(),
            point,
            tangent,
            length: 1.0,
        };
        let (top, c2, c3, c4) = ("F2:top", "F2:c2", "F2:c3", "F2:c4");
        let originals = [
            middle(c2, c3, [40.0, 30.0, 10.0], [0.0, 0.0, 1.0]),
            middle(top, c3, [20.0, 30.0, 20.0], [1.0, 0.0, 0.0]),
            middle(top, c2, [40.0, 15.0, 20.0], [0.0, 1.0, 0.0]),
        ];
        let now = [
            middle(c3, c4, [0.0, 30.0, 10.0], [0.0, 0.0, -1.0]),
            middle(top, c3, [19.0, 30.0, 20.0], [1.0, 0.0, 0.0]),
            middle(top, c4, [0.0, 15.0, 20.0], [0.0, 1.0, 0.0]),
            middle(top, "F2:c1", [20.0, 0.0, 20.0], [1.0, 0.0, 0.0]),
        ];
        let mirror = Transform::mirror([20.0, 0.0, 0.0], [1.0, 0.0, 0.0]).unwrap();
        let image = VertexName::new([name(top), name(c3), name(c4)]).unwrap();
        let wanted = [edge(c2, c3), edge(top, c3), edge(top, c2)];
        let found = corner_edges_at(&image, &wanted, &originals, &mirror, &now).unwrap();
        let copies: Vec<EdgeName> = found.into_iter().map(|(_, copy)| copy).collect();
        assert_eq!(copies, [edge(c3, c4), edge(top, c3), edge(top, c4)]);
        // Two edges at the vertex running the same way: no copy.
        let twice = [
            middle(c3, c4, [0.0, 30.0, 10.0], [0.0, 1.0, 0.0]),
            now[2].clone(),
        ];
        assert!(corner_edges_at(&image, &wanted[2..], &originals, &mirror, &twice).is_none());
    }

    #[test]
    fn vertices_are_found_by_their_place() {
        let positions = [
            (Some("V{F2:a|F2:b|F2:c}".to_owned()), [0.0, 0.0, 0.0]),
            (None, [10.0, 0.0, 0.0]),
            (Some("V{F2:a|F2:b|F2:d}".to_owned()), [20.0, 0.0, 0.0]),
        ];
        let moved = |x: f64| Transform::translation([x, 0.0, 0.0]);
        let found = |x: f64| vertex_at_place([0.0, 0.0, 0.0], &moved(x), &positions);
        assert_eq!(
            found(20.0 + 5e-5).map(|v| v.to_string()),
            Some("V{F2:a|F2:b|F2:d}".to_owned())
        );
        // A vertex without a name, or none there.
        assert!(found(10.0).is_none());
        assert!(found(20.001).is_none());
    }

    #[test]
    fn roundings_of_copied_edges_are_left_out_where_the_copies_lack_them() {
        // mitcad#4080: the hole F10 cut into the floor F4, the chamfer F11
        // on its rim, patterned together; the rim's copy is in pieces where
        // the floor ends under it.
        let rim = edge("F10:side(c32)", "F4:end(r{c14})");
        let chamfer = |edges: Vec<EdgeName>| {
            FeatureDef::Chamfer(ChamferDef {
                body: "F2.b0".parse().unwrap(),
                sets: vec![ChamferSetDef {
                    edges,
                    faces: Vec::new(),
                    all_edges: false,
                    size: ChamferSizeDef::EqualDistance {
                        distance: ParamId::from_raw(1),
                    },
                    reference_face: None,
                    flip: false,
                    tangent_chain: true,
                }],
                corner: ChamferCorner::Chamfer,
                vertices: Vec::new(),
                setbacks: Vec::new(),
            })
        };
        let together: BTreeSet<FeatureUid> = [FeatureUid(10), FeatureUid(11)].into();
        assert!(rounds_copied_edges(
            &chamfer(vec![rim.clone()]),
            FeatureUid(11),
            &together
        ));
        // Patterned without the hole: nothing of it copied, the pattern
        // fails where no copy has the edge (as before).
        let alone: BTreeSet<FeatureUid> = [FeatureUid(11)].into();
        assert!(!rounds_copied_edges(
            &chamfer(vec![rim.clone()]),
            FeatureUid(11),
            &alone
        ));
        // An edge between the chamfer's own face and the floor: its own
        // faces do not count.
        let own = edge(
            "F11:chamfer(E{F10:side(c32)|F4:end(r{c14})})",
            "F4:end(r{c14})",
        );
        assert!(!rounds_copied_edges(
            &chamfer(vec![own]),
            FeatureUid(11),
            &alone
        ));
    }

    /// An arc of a hole's rim: `center + radius (0, cos t, sin t)` for t
    /// from `from` to `to` (radians, `from < to`), in the plane x = center.x.
    #[derive(Clone, Copy)]
    struct RimArc {
        center: [f64; 3],
        radius: f64,
        from: f64,
        to: f64,
    }

    impl RimArc {
        fn at(&self, t: f64) -> crate::datum::PathPoint {
            let [x, y, z] = self.center;
            crate::datum::PathPoint {
                point: [x, y + self.radius * t.cos(), z + self.radius * t.sin()],
                tangent: [0.0, -t.sin(), t.cos()],
            }
        }

        /// The arc's point nearest `p` (its ends where `p`'s angle is off
        /// the arc).
        fn nearest(&self, p: [f64; 3]) -> crate::datum::PathPoint {
            let turn = std::f64::consts::TAU;
            let mut t = (p[2] - self.center[2]).atan2(p[1] - self.center[1]);
            while t < self.from {
                t += turn;
            }
            if t > self.to {
                let ends = [self.at(self.from), self.at(self.to)];
                return if mitcad_vec3::distance(ends[0].point, p)
                    <= mitcad_vec3::distance(ends[1].point, p)
                {
                    ends[0]
                } else {
                    ends[1]
                };
            }
            self.at(t)
        }

        fn middle(&self, name: &str) -> EdgeMiddle {
            let m = self.at((self.from + self.to) / 2.0);
            EdgeMiddle {
                name: name.to_owned(),
                point: m.point,
                tangent: m.tangent,
                length: self.radius * (self.to - self.from),
            }
        }
    }

    /// [`pieces_along_rim`] of `original` on the copy's `pieces` (each an
    /// arc where the original is, moved by `transform`), by name.
    fn along(original: RimArc, transform: &Transform, pieces: &[(&str, RimArc)]) -> Vec<String> {
        let back = crate::assembly::inverse(transform);
        let moved = |p: crate::datum::PathPoint| crate::datum::PathPoint {
            point: transform.apply_point(p.point),
            tangent: transform.apply_vector(p.tangent),
        };
        let candidates: Vec<EdgeMiddle> = pieces
            .iter()
            .map(|(name, arc)| {
                let m = arc.middle(name);
                EdgeMiddle {
                    point: transform.apply_point(m.point),
                    tangent: transform.apply_vector(m.tangent),
                    ..m
                }
            })
            .collect();
        let mut on_candidate = |name: &EdgeName, p: [f64; 3]| {
            let (_, arc) = pieces.iter().find(|(n, _)| *n == name.to_string())?;
            Some(moved(arc.nearest(back.apply_point(p))))
        };
        let mut on_original = |p: [f64; 3]| Some(original.nearest(p));
        pieces_along_rim(
            &original.middle("E{F2:side(c2[c1,c3])|F4:side(c1)}#1"),
            transform,
            &candidates,
            &mut on_candidate,
            &mut on_original,
        )
        .iter()
        .map(ToString::to_string)
        .collect()
    }

    #[test]
    fn a_rims_piece_is_found_on_the_copys_other_pieces() {
        use std::f64::consts::{PI, TAU};
        // mitcad#4715: a hole's rim on a revolved face, cut in two by the
        // face's seam (z = 0): the chamfer names its piece #1, below the
        // seam. Turned a quarter about the revolve's axis (y), the copy's
        // rim is whole.
        let rim = |from: f64, to: f64| RimArc {
            center: [20.0, 20.0, 0.0],
            radius: 3.0,
            from,
            to,
        };
        let below = rim(PI, TAU);
        let turned = Transform::rotation([0.0; 3], [0.0, 1.0, 0.0], PI / 2.0).unwrap();
        let whole = "E{F2:side(c2[c1,c3])|F6:inst1(F4:side(c1))}";
        assert_eq!(along(below, &turned, &[(whole, rim(0.0, TAU))]), [whole]);
        // A copy whose rim lies in two other pieces (another seam across
        // it): both pieces along the original's, the one whose middle lies
        // on it (the first, off the original's middle) and the one the
        // original's middle lies on.
        let first = "E{F2:side(c2[c1,c3])|F6:inst1(F4:side(c1))}#0";
        let second = "E{F2:side(c2[c1,c3])|F6:inst1(F4:side(c1))}#1";
        let pieces = [
            (first, rim(PI, 1.25 * PI)),
            (second, rim(1.25 * PI, 2.25 * PI)),
        ];
        assert_eq!(along(below, &turned, &pieces), [first, second]);
        assert_eq!(along(below, &turned, &pieces[..1]), [first]);
        // Without the inverse of a scale, only the moved middle is asked.
        let scaled = Transform::scale([0.0; 3], [1.0, 1.0, 1.0 + 1e-6]);
        assert_eq!(along(below, &scaled, &pieces), [second]);
        // A mirror image alike.
        let mirrored = Transform::mirror([0.0; 3], [1.0, 0.0, 0.0]).unwrap();
        assert_eq!(along(below, &mirrored, &[(whole, rim(0.0, TAU))]), [whole]);
        // The piece above the seam only: the original's middle is not on
        // it, nor is its middle on the original (they meet at an end).
        assert!(along(below, &turned, &[(first, rim(0.0, PI))]).is_empty());
        // A rim elsewhere between the same faces (another hole of the
        // copy): no piece of the original's.
        let elsewhere = RimArc {
            center: [20.0, 30.0, 0.0],
            ..rim(0.0, TAU)
        };
        assert!(along(below, &turned, &[(whole, elsewhere)]).is_empty());
        // Off by a micrometre (the copy's rim worked out on its own): still
        // along it; off by a tenth of a millimetre: not.
        let near = |d: f64| RimArc {
            radius: 3.0 + d,
            ..rim(0.0, TAU)
        };
        assert_eq!(along(below, &turned, &[(whole, near(1e-3))]), [whole]);
        assert!(along(below, &turned, &[(whole, near(0.1))]).is_empty());
    }

    #[test]
    fn a_rims_piece_is_found_on_a_moved_copys_pieces() {
        use std::f64::consts::{PI, TAU};
        // mitcad#4808: Rectangular Pattern, Pattern on Path without a turn,
        // Pattern at Points and a Table Pattern's row move a copy without
        // turning it. A rim cut in two (below and above z = 0), its copy
        // 30 mm up, there whole: found from the moved middle; in two other
        // pieces: both, the one whose middle lies on the original found by
        // moving it back.
        let rim = |from: f64, to: f64| RimArc {
            center: [20.0, 20.0, 0.0],
            radius: 3.0,
            from,
            to,
        };
        let below = rim(PI, TAU);
        let up = Transform::translation([0.0, 0.0, 30.0]);
        let whole = "E{F2:side(c2[c1,c3])|F6:inst1(F4:side(c1))}";
        assert_eq!(along(below, &up, &[(whole, rim(0.0, TAU))]), [whole]);
        let first = "E{F2:side(c2[c1,c3])|F6:inst1(F4:side(c1))}#0";
        let second = "E{F2:side(c2[c1,c3])|F6:inst1(F4:side(c1))}#1";
        let pieces = [
            (first, rim(PI, 1.25 * PI)),
            (second, rim(1.25 * PI, 2.25 * PI)),
        ];
        assert_eq!(along(below, &up, &pieces), [first, second]);
        // A copy moved a tenth of a millimetre farther than the element
        // (its rim another hole's): no piece of the original's.
        let farther = Transform::translation([0.0, 0.0, 30.1]);
        let back = Transform::translation([0.0, 0.0, -30.1]);
        let mut on_original = |p: [f64; 3]| Some(below.nearest(p));
        let mut on_candidate = |_: &EdgeName, p: [f64; 3]| {
            let at = rim(0.0, TAU).nearest(back.apply_point(p));
            Some(crate::datum::PathPoint {
                point: farther.apply_point(at.point),
                tangent: at.tangent,
            })
        };
        let moved = rim(0.0, TAU).middle(whole);
        let candidate = EdgeMiddle {
            point: farther.apply_point(moved.point),
            ..moved
        };
        assert!(
            pieces_along_rim(
                &below.middle("E{F2:side(c2[c1,c3])|F4:side(c1)}#1"),
                &up,
                &[candidate],
                &mut on_candidate,
                &mut on_original,
            )
            .is_empty()
        );
    }

    #[test]
    fn a_rim_on_a_kept_faces_piece_is_found_on_its_other_pieces() {
        use std::f64::consts::{PI, TAU};
        // mitcad#4896: a hole F5 in a plate's underside F4 (a piece of it,
        // #0#0, another rib having split the underside) and the chamfer of
        // its whole rim, patterned round an axis. A copy lands across a rib
        // under the plate, which cuts the underside in two there: the
        // copy's rim is an arc on each piece, #0#0 and #0#2, both its rim.
        let copied: BTreeSet<FeatureUid> = [FeatureUid(5)].into();
        let dressups = BTreeSet::new();
        let names = CopyNames {
            pattern: FeatureUid(6),
            copied: &copied,
            dressups: &dressups,
            instances: vec![Instance::new(FeatureUid(6), 1)],
            placed: HashMap::new(),
            placed_vertices: HashMap::new(),
        };
        let original = edge("F4:end(r{c1})#0#0", "F5:side(c2)");
        let widened = names.widened(&original).expect("a kept face's piece");
        assert_eq!(
            widened.to_string(),
            "E{F4:end(r{c1})|F6:inst1(F5:side(c2))}"
        );
        let on_this = "E{F4:end(r{c1})#0#0|F6:inst1(F5:side(c2))}";
        let on_that = "E{F4:end(r{c1})#0#2|F6:inst1(F5:side(c2))}";
        for piece in [on_this, on_that] {
            assert!(edge_matches(&piece.parse().unwrap(), &widened));
        }
        assert!(!edge_matches(
            &on_that.parse().unwrap(),
            &names.edge(&original)
        ));
        // A kept face that is no piece, or both faces copied: as before.
        assert!(
            names
                .widened(&edge("F4:end(r{c1})", "F5:side(c2)"))
                .is_none()
        );
        assert!(
            names
                .widened(&edge("F5:end(r{c2})#1", "F5:side(c2)"))
                .is_none()
        );
        // The two arcs of the copy's rim along the whole original rim
        // turned there; an arc of another hole between the same faces not.
        let rim = |from: f64, to: f64| RimArc {
            center: [20.0, 20.0, 0.0],
            radius: 1.75,
            from,
            to,
        };
        let turned = Transform::rotation([0.0; 3], [0.0, 1.0, 0.0], PI / 3.0).unwrap();
        let arcs = [
            (on_this, rim(0.4 * PI, 0.6 * PI)),
            (on_that, rim(1.4 * PI, 1.6 * PI)),
        ];
        assert_eq!(along(rim(0.0, TAU), &turned, &arcs), [on_this, on_that]);
        let elsewhere = RimArc {
            center: [20.0, 30.0, 0.0],
            ..rim(1.4 * PI, 1.6 * PI)
        };
        assert_eq!(
            along(rim(0.0, TAU), &turned, &[arcs[0], (on_that, elsewhere)]),
            [on_this]
        );
        // Both arcs go into the copy's definition, following their faces.
        let names = CopyNames {
            placed: [(
                original.clone(),
                vec![names.edge(&original), on_that.parse().unwrap()],
            )]
            .into(),
            ..names
        };
        let (kept, swapped) = names.edges(std::slice::from_ref(&original), false);
        assert!(swapped.is_empty());
        assert_eq!(
            kept.iter().map(ToString::to_string).collect::<Vec<_>>(),
            [on_this, on_that]
        );
    }

    #[test]
    fn rim_pieces_found_by_their_place_follow_their_faces() {
        // mitcad#4715: a two-distance chamfer's distances stay on the faces
        // the original measured them on where the copy's rim was found in
        // other pieces, as for an edge found by its name.
        let copied: BTreeSet<FeatureUid> = [FeatureUid(4)].into();
        let dressups = BTreeSet::new();
        let original = edge("F4:side(c1)", "F3:side(c2)").with_index(1);
        let names = CopyNames {
            pattern: FeatureUid(1),
            copied: &copied,
            dressups: &dressups,
            instances: vec![Instance::new(FeatureUid(1), 1)],
            placed: HashMap::new(),
            placed_vertices: HashMap::new(),
        };
        let copy = names.edge(&original);
        // "F1:inst1(…)" sorts before "F3:…": the copied face is now first.
        assert_eq!(copy.faces()[0], names.face(&name("F4:side(c1)")));
        let mut whole = copy.clone();
        whole.index = None;
        let elsewhere = edge("F3:side(c2)", "F3:end(r{c1})");
        let names = CopyNames {
            placed: [(original.clone(), vec![whole.clone(), elsewhere.clone()])].into(),
            ..names
        };
        let (kept, swapped) = names.edges(std::slice::from_ref(&original), true);
        assert_eq!(swapped, [whole.clone()]);
        assert_eq!(kept, std::slice::from_ref(&elsewhere));
        // Equal distances measure no side.
        let (kept, swapped) = names.edges(std::slice::from_ref(&original), false);
        assert!(swapped.is_empty());
        assert_eq!(kept, [whole, elsewhere]);
    }
}
