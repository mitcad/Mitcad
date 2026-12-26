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
//! copies of the faces they thread; a mirror's image of a modelled one turns
//! the other way, and a modelled copy is turned as its original moved there
//! (mitcad#733).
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
use super::pattern::Element;
use super::reference::FaceRef;
use super::{ChamferSizeDef, ChamferVertexSizeDef, EvalContext, FeatureDef, FilletSizeDef};
use crate::datum::PathParameter;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{EdgeMiddle, Kernel};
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

    /// The fillet or chamfer on this copy: its sets with the copies' edges
    /// and faces; None when it rounds nothing copied.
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
            // A thread on the copies of the faces it threads.
            FeatureDef::Thread(thread) => {
                let mut copy = thread.clone();
                copy.faces = thread
                    .faces
                    .iter()
                    .map(|f| FaceRef {
                        body: f.body,
                        face: self.face(&f.face),
                    })
                    .filter(|c| !thread.faces.iter().any(|f| f.face == c.face))
                    .collect();
                (!copy.faces.is_empty()).then_some(FeatureDef::Thread(copy))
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

/// A thread's copy on the faces where its faces lie moved by `transform`
/// (mitcad#733): on the bodies in order, a cylindrical face of the same
/// radius on the moved axis with the moved ends (within [`PLACE`]); the
/// original faces themselves are not their copies. None when a face has
/// no copy there.
fn threads_by_place<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    uid: FeatureUid,
    home: BodyUid,
    thread: &super::ThreadDef,
    transform: &Transform,
    bodies: &[BodyUid],
) -> Option<FeatureDef> {
    let original = input_shape(ctx, uid, home)?;
    let ends = |c: &crate::kernel::Cylinder| -> [[f64; 3]; 2] {
        [
            c.axis.origin,
            std::array::from_fn(|i| c.axis.origin[i] + c.length * c.axis.direction[i]),
        ]
    };
    let near = |a: [f64; 3], b: [f64; 3]| mitcad_vec3::distance(a, b) <= PLACE;
    let mut faces = Vec::new();
    for face in &thread.faces {
        let c = ctx.kernel.face_cylinder(&original, &face.face).ok()?;
        let [a, b] = ends(&c).map(|p| transform.apply_point(p));
        let found = bodies.iter().find_map(|body| {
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
                        let [p, q] = ends(&other);
                        (other.radius - c.radius).abs() <= PLACE
                            && ((near(p, a) && near(q, b)) || (near(p, b) && near(q, a)))
                    })
                })
                .map(|name| FaceRef {
                    body: *body,
                    face: name,
                })
        })?;
        faces.push(found);
    }
    let mut copy = thread.clone();
    copy.faces = faces;
    Some(FeatureDef::Thread(copy))
}

/// The most copies of a fillet or chamfer applied in one operation.
const DRESSED_AT_ONCE: usize = 128;

/// Rounds, bevels or threads `shape` (of `body`) by the copies' definitions
/// of the elements in `group` (one operation), their new faces named after
/// `pattern`. A modelled thread's copies are turned as the original moved
/// to each (`moves`: the elements' transforms, mitcad#733). `feature`: the
/// fillet, chamfer or thread repeated. A fillet or chamfer that fails is
/// kept for the import's failure dump while a recording runs
/// ([`crate::dressup_record`], mitcad#2722).
fn dress<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    (pattern, feature): (FeatureUid, FeatureUid),
    group: &[(u32, FeatureDef)],
    moves: &HashMap<u32, Transform>,
    body: BodyUid,
    shape: &K::Shape,
) -> Result<K::Shape, String> {
    if matches!(group.first(), Some((_, FeatureDef::Draft(_)))) {
        return dress_drafts(ctx, (pattern, feature), group, moves, shape);
    }
    let def = merged(group);
    let result = match &def {
        FeatureDef::Fillet(fillet) => fillet.round(ctx, pattern, shape),
        FeatureDef::Chamfer(chamfer) => chamfer.bevel(ctx, pattern, shape),
        _ => return dress_threads(ctx, pattern, def, group, moves, body, shape),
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
    moves: &HashMap<u32, Transform>,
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
            .copied()
            .ok_or_else(|| format!("the copy of {} at element {index} has no place", entry.name))?;
        drafted = copy.draft_copy(ctx, pattern, &drafted, plane, &transform)?;
    }
    Ok(drafted)
}

/// [`dress`] for threads.
fn dress_threads<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    pattern: FeatureUid,
    def: FeatureDef,
    group: &[(u32, FeatureDef)],
    moves: &HashMap<u32, Transform>,
    body: BodyUid,
    shape: &K::Shape,
) -> Result<K::Shape, String> {
    match def {
        FeatureDef::Thread(thread) => {
            let faces: Vec<(FaceName, Option<Transform>)> = group
                .iter()
                .flat_map(|(index, copy)| {
                    let faces = match copy {
                        FeatureDef::Thread(copy) => copy.faces.clone(),
                        _ => Vec::new(),
                    };
                    faces
                        .into_iter()
                        .map(move |f| (f.face, moves.get(index).copied()))
                })
                .collect();
            thread.thread_on(ctx, pattern, body, shape, &faces)
        }
        _ => Err("only fillets, chamfers, threads and drafts are repeated on copies".to_owned()),
    }
}

/// Fillet or chamfer `uid` applied again on its copies at the elements
/// (see the module's documentation). `steps`: the transforms and instances
/// of the inner patterns that took it to this place (patterns of
/// patterns), innermost first. The copies go on the bodies that have
/// their edges, the fillet's or chamfer's own body first. False when no
/// copy finds an edge; fails when the operation fails on a copy.
pub(crate) fn repeat_dressup<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    uid: FeatureUid,
    steps: &[(Transform, Instance)],
    elements: &[Element],
    copied: &BTreeSet<FeatureUid>,
    dressups: &BTreeSet<FeatureUid>,
) -> Result<bool, String> {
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
    let mut moves: HashMap<u32, Transform> = HashMap::new();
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
        // A thread whose faces no copied feature made (a pattern of the
        // thread alone, mitcad#733) goes on the faces at their copies'
        // places.
        let by_name = names.definition(def);
        let by_place = match (&by_name, def) {
            (None, FeatureDef::Thread(thread)) => {
                threads_by_place(ctx, set, uid, home, thread, &transform, &bodies)
            }
            _ => None,
        };
        let Some(mut copy) = by_name.or(by_place) else {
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
        moves.insert(element.index, transform);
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
        let list = missing
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let name = &entry.name;
        // One whole message for one element and for several (mitcad#3005);
        // a vertex chamfer's copies lack corners (mitcad#4022).
        ctx.warn(match (corners.is_empty(), missing.len() > 1) {
            (true, true) => {
                format!("{name} is not repeated where the copies lack its edges (elements {list})")
            }
            (true, false) => {
                format!("{name} is not repeated where the copies lack its edges (element {list})")
            }
            (false, true) => format!(
                "{name} is not repeated where the copies lack the corners it cuts off (elements {list})"
            ),
            (false, false) => format!(
                "{name} is not repeated where the copies lack the corners it cuts off (element {list})"
            ),
        });
    }
    for (body, copies) in work {
        let mut dressed = set.get(body).cloned().expect("the body has the copies");
        // In groups of at most DRESSED_AT_ONCE copies: the kernel compares
        // every pair of the roundings of one operation (a thousand copies of
        // a rounding took a minute in that alone).
        for group in copies.chunks(DRESSED_AT_ONCE) {
            dressed = match dress(ctx, (pattern, uid), group, &moves, body, &dressed) {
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
                            (pattern, uid),
                            std::slice::from_ref(one),
                            &moves,
                            body,
                            &dressed,
                        )
                        .map_err(|e| format!("{} at element {}: {e}", entry.name, one.0))?;
                    }
                    dressed
                }
            };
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
