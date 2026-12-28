// SPDX-License-Identifier: MIT
//! References to a coil's faces saved while each was one face (mitcad#7056).
//!
//! A coil with a square or triangular section has every side face in pieces
//! of a third of a turn, `F2:side0#0`, `F2:side0#1`, … (mitcad#4461). Before,
//! `F2:side0` was one face, and a number after it was a piece that a later
//! feature had cut. So a coil of a saved design (`whole_names`, `coil.rs`)
//! has a second name with the old meaning on each piece, `F2:side0_whole`,
//! numbered as the whole face was (`geometry/src/coil_names.hpp`), also
//! inside the names of the faces made on them
//! (`F3:chamfer(E{F2:side0_whole|F2:side2_whole})`).
//!
//! Which of the two a stored name means is settled once, when the design is
//! read (`file/coil_names.rs`), by the program that saved it:
//!
//! - One from before the pieces: its names are written as whole ones
//!   ([`in_whole_faces`]), which have one meaning from then on.
//! - Another, or not known: the names stay. A name means what it says
//!   wherever it finds something, and only one that finds nothing is read as
//!   a whole face's, told as any name found again (`renamed.rs`, rule 6).
//!   Those that may have been saved as whole ones are listed on the coil
//!   (`unsure_names`) with the feature that holds them.
//!
//! The listed names are read both ways, and a warning says where they find
//! different faces or edges; nothing is said of one that finds the same:
//!
//! - a feature's, whatever way it finds its geometry, after it is evaluated,
//!   on the bodies it read ([`tell_unsure`]);
//! - a joint's, a constraint set's or a motion link's, which find their
//!   geometry when they are applied, on the bodies it names there
//!   ([`unsure_joined`]);
//! - those the design holds outside its features (appearances, print
//!   settings), on the bodies at the marker; the coil warns
//!   ([`tell_elsewhere`]).
//!
//! Auto Fix takes the feature off the list, which keeps the name as it is;
//! picking another face or edge gives a name that is not on it.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;
use std::sync::Arc;

use super::{EvalContext, FeatureDef, FeatureEntry};
use crate::datum::CurveGeometry;
use crate::document::DocState;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::notice::NoticePlace;
use crate::recompute::{BodyState, Read, Recomputed};
use crate::topo::{EdgeName, FaceName, REPLACED_ROLE, RoleKey, TopoName, VertexName};

/// The end of the role of a whole side face.
const WHOLE: &str = "_whole";

/// More coils than this in one name are read together or not at all.
const MOST_COILS: usize = 4;

/// `side0`, `side1`, …: a coil's side by its number, not `side(c1)` or
/// `side0_whole`.
fn is_side(face: &FaceName) -> bool {
    face.key.is_none()
        && face
            .role
            .strip_prefix("side")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The faces in the key of `face`.
fn nested(face: &FaceName) -> Vec<&FaceName> {
    match &face.key {
        Some(RoleKey::Edge(edge)) => edge.faces().iter().collect(),
        Some(RoleKey::Vertex(vertex)) => vertex.faces().iter().collect(),
        Some(RoleKey::Face(inner)) => vec![inner.as_ref()],
        _ => Vec::new(),
    }
}

/// Collects the features whose sides `face` names, at any depth.
fn collect_makers(face: &FaceName, makers: &mut Vec<FeatureUid>) {
    if is_side(face) && !makers.contains(&face.feature) {
        makers.push(face.feature);
    }
    for inner in nested(face) {
        collect_makers(inner, makers);
    }
}

/// Whether the face in the key of `face` is named in another design's ids: a
/// derived part's, by its source, or a replaced component's.
fn holds_foreign(face: &FaceName) -> bool {
    matches!(face.key, Some(RoleKey::Face(_)))
        && (face.role == "part" || face.role == REPLACED_ROLE)
}

/// `face` with the sides of the features `of` named as whole faces; with
/// `own`, only those of this design's features ([`holds_foreign`]).
fn whole_of(face: &FaceName, of: &[FeatureUid], own: bool) -> FaceName {
    let mut named = face.clone();
    if own && holds_foreign(face) {
        return named;
    }
    let whole = |face: &FaceName| whole_of(face, of, own);
    if is_side(face) && of.contains(&face.feature) {
        named.role.push_str(WHOLE);
    }
    named.key = match &face.key {
        Some(RoleKey::Edge(edge)) => {
            let [a, b] = edge.faces();
            let mut key = EdgeName::new(whole(a), whole(b));
            key.index = edge.index;
            Some(RoleKey::Edge(Box::new(key)))
        }
        Some(RoleKey::Vertex(vertex)) => {
            VertexName::new(vertex.faces().iter().map(whole)).map(|mut key| {
                key.index = vertex.index;
                RoleKey::Vertex(Box::new(key))
            })
        }
        Some(RoleKey::Face(inner)) => Some(RoleKey::Face(Box::new(whole(inner)))),
        other => other.clone(),
    };
    named
}

/// `face` with the sides of the features `of` named as whole faces, those of
/// a derived part's design too.
fn whole(face: &FaceName, of: &[FeatureUid]) -> FaceName {
    whole_of(face, of, false)
}

/// Whether the name means the same read both ways: no side in it, or a side
/// without a number, which is all its pieces.
fn one_meaning(face: &FaceName) -> bool {
    face.key.is_none() && (face.split.is_empty() || !is_side(face))
}

fn finds<K: Kernel>(kernel: &K, shape: &K::Shape, face: &FaceName) -> bool {
    kernel.count_faces(shape, face).is_ok_and(|n| n > 0)
}

/// `face` read as a name of whole faces, where the body has such a face: a
/// name of several coils with as many of them read so as finds one (a coil
/// that has its pieces' names alone is not).
fn read_whole<K: Kernel>(kernel: &K, shape: &K::Shape, face: &FaceName) -> Option<FaceName> {
    if one_meaning(face) {
        return None;
    }
    let mut makers = Vec::new();
    collect_makers(face, &mut makers);
    if makers.is_empty() {
        return None;
    }
    let every = whole(face, &makers);
    if finds(kernel, shape, &every) {
        return Some(every);
    }
    if makers.len() < 2 || makers.len() > MOST_COILS {
        return None;
    }
    let mut some: Vec<u32> = (1..(1u32 << makers.len()) - 1).collect();
    some.sort_by_key(|set| std::cmp::Reverse(set.count_ones()));
    some.into_iter()
        .map(|set| {
            let of: Vec<FeatureUid> = makers
                .iter()
                .enumerate()
                .filter(|(i, _)| set & (1 << i) != 0)
                .map(|(_, uid)| *uid)
                .collect();
            whole(face, &of)
        })
        .find(|name| finds(kernel, shape, name))
}

/// The names of the body's faces, without what `faces` measures where the
/// kernel gives them so.
fn face_names<K: Kernel>(kernel: &K, shape: &K::Shape) -> Vec<Vec<String>> {
    kernel.face_name_lists(shape).unwrap_or_else(|_| {
        let faces = kernel.faces(shape).unwrap_or_default();
        faces.into_iter().map(|face| face.names).collect()
    })
}

/// The body's faces, by their names.
fn listed<K: Kernel>(kernel: &K, shape: &K::Shape) -> Vec<Vec<FaceName>> {
    face_names(kernel, shape)
        .iter()
        .map(|names| {
            names
                .iter()
                .filter_map(|n| FaceName::from_str(n).ok())
                .collect()
        })
        .collect()
}

/// Whether two names find different ones of the faces `faces`.
fn differ(faces: &[Vec<FaceName>], a: &FaceName, b: &FaceName) -> bool {
    faces.iter().any(|names| {
        let has = |name: &FaceName| names.iter().any(|n| n.matches(name));
        has(a) != has(b)
    })
}

/// `edge` between the whole faces its faces are read as, where the body has
/// such an edge.
fn read_whole_edge<K: Kernel>(kernel: &K, shape: &K::Shape, edge: &EdgeName) -> Option<EdgeName> {
    let [a, b] = edge
        .faces()
        .each_ref()
        .map(|f| read_whole(kernel, shape, f));
    if a.is_none() && b.is_none() {
        return None;
    }
    let [stored_a, stored_b] = edge.faces();
    let mut named = EdgeName::new(
        a.unwrap_or_else(|| stored_a.clone()),
        b.unwrap_or_else(|| stored_b.clone()),
    );
    named.index = edge.index;
    (kernel.count_edges(shape, &named) > 0).then_some(named)
}

/// [`read_whole_edge`] for a vertex.
fn read_whole_vertex<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    vertex: &VertexName,
) -> Option<VertexName> {
    let mut any = false;
    let mut named = VertexName::new(vertex.faces().iter().map(|f| {
        let whole = read_whole(kernel, shape, f);
        any |= whole.is_some();
        whole.unwrap_or_else(|| f.clone())
    }))?;
    named.index = vertex.index;
    (any && kernel.vertex_point(shape, &named).is_ok()).then_some(named)
}

/// The name of whole faces that `face` was saved as, where the name as it is
/// stored finds nothing.
pub(super) fn saved_whole_face<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    face: &FaceName,
) -> Option<FaceName> {
    read_whole(kernel, shape, face).filter(|_| !finds(kernel, shape, face))
}

/// [`saved_whole_face`] for an edge.
pub(super) fn saved_whole_edge<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edge: &EdgeName,
) -> Option<EdgeName> {
    read_whole_edge(kernel, shape, edge).filter(|_| kernel.count_edges(shape, edge) == 0)
}

/// [`saved_whole_face`] for a vertex.
pub(super) fn saved_whole_vertex<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    vertex: &VertexName,
) -> Option<VertexName> {
    read_whole_vertex(kernel, shape, vertex).filter(|_| kernel.vertex_point(shape, vertex).is_err())
}

/// [`saved_whole_face`] among `faces` (each face's names): for face
/// appearances (`renamed::faces_found`).
pub(super) fn saved_whole_among(faces: &[Vec<FaceName>], reference: &FaceName) -> Option<FaceName> {
    if one_meaning(reference) {
        return None;
    }
    let mut makers = Vec::new();
    collect_makers(reference, &mut makers);
    if makers.is_empty() {
        return None;
    }
    let has = |name: &FaceName| faces.iter().flatten().any(|n| n.matches(name));
    if has(reference) {
        return None;
    }
    let named = whole(reference, &makers);
    has(&named).then_some(named)
}

/// The name `text` with the sides of the coils `of` named as whole faces, as
/// a program from before the pieces meant it; None for a text that is no
/// such name or means the same either way. (Not those in another design's
/// ids: a derived part's design is settled when it is read itself.)
pub(crate) fn in_whole_faces(text: &str, of: &[FeatureUid]) -> Option<String> {
    if !text.contains(":side") {
        return None;
    }
    let stored = text.parse::<TopoName>().ok()?;
    // (Between two faces the number of an edge counts all their edges, which
    // the pieces can have changed: those names are told apart too.)
    let part = |face: &FaceName, index: Option<u32>| {
        if index.is_none() && one_meaning(face) {
            face.clone()
        } else {
            whole_of(face, of, true)
        }
    };
    let named = match &stored {
        TopoName::Face(face) => TopoName::Face(part(face, None)),
        TopoName::Edge(edge) => {
            let [a, b] = edge.faces();
            let mut named = EdgeName::new(part(a, edge.index), part(b, edge.index));
            named.index = edge.index;
            TopoName::Edge(named)
        }
        TopoName::Vertex(vertex) => {
            let mut named = VertexName::new(vertex.faces().iter().map(|f| part(f, vertex.index)))?;
            named.index = vertex.index;
            TopoName::Vertex(named)
        }
    };
    (named != stored).then(|| named.to_string())
}

/// In every warning about a name that may have been saved for another face
/// or edge: Auto Fix knows them by it ([`is_unsure`]).
const UNSURE: &str = "as the coil's faces are built in pieces now";

/// Whether a feature's warning is about such a name.
pub(super) fn is_unsure(warning: &str) -> bool {
    warning.contains(UNSURE)
}

/// The warning about a name that is used as it is stored although it may
/// have been saved as the other. (In plain words "which of the faces was
/// picked …", the names in its places, `notice.rs`.)
fn uncertain(stored: &dyn std::fmt::Display, other: &dyn std::fmt::Display) -> String {
    format!(
        "it is not certain which of the {stored} and {other} was picked, as the coil's faces are \
         built in pieces now; the one that has the name now is used: keep it with Auto Fix, or \
         pick the other one"
    )
}

/// The warning about an edge's number ([`numbers_changed`]).
fn renumbered(edge: &EdgeName) -> String {
    format!(
        "edge {edge} may be another than the one picked, as the coil's faces are built in pieces \
         now: keep it with Auto Fix, or pick the right one"
    )
}

/// The coil's own warning about names the design holds outside its features:
/// appearances, print settings and the like, which have none of their own.
const ELSEWHERE: &str = "appearances and other settings of the design may be on other faces than \
     those picked, as the coil's faces are built in pieces now: check them; Auto Fix keeps them \
     where they are";

/// What speaks for another face or edge than the one a name finds.
#[derive(Debug, PartialEq)]
enum Doubt {
    /// Read the other way, by this name, it finds another.
    Other(TopoName),
    /// The number of the edge can have changed ([`numbers_changed`]).
    Number(EdgeName),
}

impl Doubt {
    /// The warning about the name `stored`.
    fn warning(&self, stored: &TopoName) -> String {
        match self {
            Self::Other(other) => uncertain(stored, other),
            Self::Number(edge) => renumbered(edge),
        }
    }
}

/// What speaks for another face or edge than the one `name` finds on the
/// body `shape`; None where nothing does.
fn doubt<K: Kernel>(kernel: &K, shape: &K::Shape, name: &TopoName) -> Option<Doubt> {
    match name {
        TopoName::Face(face) => {
            let whole = read_whole(kernel, shape, face)?;
            (finds(kernel, shape, face) && differ(&listed(kernel, shape), face, &whole))
                .then_some(Doubt::Other(TopoName::Face(whole)))
        }
        TopoName::Edge(edge) => {
            if kernel.count_edges(shape, edge) == 0 {
                return None;
            }
            if let Some(whole) = read_whole_edge(kernel, shape, edge) {
                let faces = listed(kernel, shape);
                let [a, b] = edge.faces();
                let [c, d] = whole.faces();
                // (Two names sort their faces each in its own way.)
                let same = |x: &FaceName, y: &FaceName| !differ(&faces, x, y);
                if !(same(a, c) && same(b, d) || same(a, d) && same(b, c)) {
                    return Some(Doubt::Other(TopoName::Edge(whole)));
                }
            }
            numbers_changed(kernel, shape, edge).then(|| Doubt::Number(edge.clone()))
        }
        TopoName::Vertex(vertex) => {
            let whole = read_whole_vertex(kernel, shape, vertex)?;
            let stored = kernel.vertex_point(shape, vertex).ok()?;
            let other = kernel.vertex_point(shape, &whole).ok()?;
            (mitcad_vec3::norm(mitcad_vec3::sub(stored, other)) > SAME_POINT)
                .then_some(Doubt::Other(TopoName::Vertex(whole)))
        }
    }
}

/// The bodies of `reads`.
fn bodies_read(reads: &[Read]) -> BTreeSet<BodyUid> {
    fn add(read: &Read, bodies: &mut BTreeSet<BodyUid>) {
        match read {
            Read::Body(uid, Some(_)) | Read::BodyIn(_, uid, Some(_)) => {
                bodies.insert(*uid);
            }
            Read::AllBodies(read) | Read::BodiesIn(_, read) => {
                bodies.extend(read.iter().map(|(uid, _)| *uid));
            }
            Read::InPosition(_, read) => add(read, bodies),
            _ => {}
        }
    }
    let mut bodies = BTreeSet::new();
    for read in reads {
        add(read, &mut bodies);
    }
    bodies
}

/// The references of `def`, the definition of the feature `uid`, that a coil
/// lists as unsure, and the bodies it names.
fn unsure_held(
    features: &[Arc<FeatureEntry>],
    uid: FeatureUid,
    def: &FeatureDef,
) -> (Vec<TopoName>, BTreeSet<BodyUid>) {
    let names: BTreeSet<&str> = features
        .iter()
        // (A coil's list by its own uid is for `tell_elsewhere`.)
        .filter(|entry| entry.uid != uid)
        .filter_map(|entry| match &entry.def {
            FeatureDef::Coil(coil) => Some(&coil.unsure_names),
            _ => None,
        })
        .flatten()
        .filter(|unsure| unsure.feature == uid)
        .flat_map(|unsure| unsure.names.iter().map(String::as_str))
        .collect();
    let mut held: Vec<TopoName> = Vec::new();
    let mut bodies = BTreeSet::new();
    if !names.is_empty()
        && let Ok((value, _)) = crate::def_json::to_json(def)
    {
        crate::def_json::read_references(&value, &mut |text| {
            if let Ok(body) = text.parse::<BodyUid>() {
                bodies.insert(body);
            } else if names.contains(text)
                && let Ok(name) = text.parse::<TopoName>()
                && !held.contains(&name)
            {
                held.push(name);
            }
        });
    }
    (held, bodies)
}

/// Warns about the names of the feature just evaluated, `def`, that a coil
/// lists as unsure and that find other faces or edges read the other way, on
/// the bodies the feature read. Called for every feature, so that no way of
/// finding geometry is left out.
pub(crate) fn tell_unsure<K: Kernel>(ctx: &mut EvalContext<'_, K>, def: &FeatureDef) {
    let env = ctx.env;
    let (held, _) = unsure_held(env.features, ctx.uid, def);
    if held.is_empty() {
        return;
    }
    let shapes: Vec<K::Shape> = bodies_read(&ctx.reads)
        .into_iter()
        .filter_map(|uid| {
            let held = env
                .bodies
                .get(&uid)
                .or_else(|| env.components.values().find_map(|b| b.get(&uid)))?;
            Some(
                crate::recompute::held_shape(env.pending, uid, held)
                    .value
                    .clone(),
            )
        })
        .collect();
    for name in &held {
        let kernel = ctx.kernel;
        if let Some(doubt) = shapes.iter().find_map(|s| doubt(kernel, s, name)) {
            ctx.warn(doubt.warning(name));
        }
    }
}

/// [`tell_unsure`] of `entry`, a joint, a constraint set or another feature
/// that is applied after its evaluation, which reads no bodies
/// (`crate::joints::applies`): the warnings about its names, on the bodies it
/// names among those of every component where it is in the timeline.
pub(crate) fn unsure_joined<'a, K: Kernel>(
    kernel: &K,
    features: &[Arc<FeatureEntry>],
    entry: &FeatureEntry,
    components: impl Iterator<Item = &'a BodyState<K::Shape>> + Clone,
) -> Vec<String>
where
    K::Shape: 'a,
{
    let (held, bodies) = unsure_held(features, entry.uid, &entry.def);
    if held.is_empty() {
        return Vec::new();
    }
    let shapes: Vec<&K::Shape> = bodies
        .iter()
        .filter_map(|uid| components.clone().find_map(|bodies| bodies.get(uid)))
        .map(|body| &body.value)
        .collect();
    held.iter()
        .filter_map(|name| {
            let mut shapes = shapes.iter().copied();
            let doubt = shapes.find_map(|s| doubt(kernel, s, name))?;
            Some(doubt.warning(name))
        })
        .collect()
}

/// At the end of the recompute: the names that a coil lists as unsure and
/// that no feature holds warn on the coil where they find other faces or
/// edges read the other way, on the bodies at the marker. (What an earlier
/// recompute, whose results this one went on from, said of its bodies is
/// taken away.)
pub(crate) fn tell_elsewhere<K: Kernel>(
    kernel: &K,
    state: &DocState,
    done: &mut Recomputed<K::Shape>,
) {
    let lists: BTreeMap<FeatureUid, Vec<TopoName>> = state
        .features
        .iter()
        .filter_map(|entry| {
            let FeatureDef::Coil(coil) = &entry.def else {
                return None;
            };
            let names: Vec<TopoName> = coil
                .unsure_names
                .iter()
                .filter(|unsure| unsure.feature == entry.uid)
                .flat_map(|unsure| unsure.names.iter().filter_map(|n| n.parse().ok()))
                .collect();
            (!names.is_empty()).then_some((entry.uid, names))
        })
        .collect();
    if lists.is_empty() {
        return;
    }
    // The bodies with whole faces' names: the others have one reading.
    let bodies: Vec<(BodyUid, &K::Shape)> = done
        .bodies
        .iter()
        .map(|(uid, body)| (*uid, &body.value))
        .filter(|&(_, shape)| {
            let mut names = face_names(kernel, shape).into_iter().flatten();
            names.any(|name| name.contains(WHOLE))
        })
        .collect();
    for result in &mut done.results {
        let Some(names) = lists.get(&result.uid) else {
            continue;
        };
        if !result.status.is_ok() {
            continue;
        }
        let mut places: Vec<NoticePlace> = Vec::new();
        let mut details: Vec<String> = Vec::new();
        for name in names {
            for &(uid, shape) in &bodies {
                let Some(doubt) = doubt(kernel, shape, name) else {
                    continue;
                };
                let body = uid.to_string();
                details.push(format!("on body {body} {}", doubt.warning(name)));
                places.push(place(name).in_body(&body));
                if let Doubt::Other(other) = &doubt {
                    places.push(place(other).in_body(&body));
                }
            }
        }
        let before = result.warnings();
        let mut all: Vec<String> = before
            .iter()
            .filter(|w| !w.starts_with(ELSEWHERE))
            .cloned()
            .collect();
        if !details.is_empty() {
            all.push(crate::notice::said_at(
                ELSEWHERE,
                format!("{ELSEWHERE}: {}", details.join("; ")),
                places,
            ));
        }
        if all != before {
            result.applied_warnings = Some(all);
        }
    }
}

/// The face, edge or vertex `name` as a warning's place.
fn place(name: &TopoName) -> NoticePlace {
    match name {
        TopoName::Face(face) => NoticePlace::face(face.to_string()),
        TopoName::Edge(edge) => NoticePlace::edge(edge.to_string()),
        TopoName::Vertex(vertex) => NoticePlace::vertex(vertex.to_string()),
    }
}

/// How near (mm) two edges' ends are at one point.
const SAME_POINT: f64 = 1e-6;

/// Whether `edge` is numbered among the edges between two faces, some of
/// which meet end to end: where two thirds of a coil's turn meet on a body's
/// flat face the edge between the faces can stay in two pieces, so that the
/// numbers after it differ.
fn numbers_changed<K: Kernel>(kernel: &K, shape: &K::Shape, edge: &EdgeName) -> bool {
    use mitcad_vec3::{norm, sub};
    if edge.index.is_none() {
        return false;
    }
    let mut every = edge.clone();
    every.index = None;
    let count = kernel.count_edges(shape, &every);
    let mut ends: Vec<[[f64; 3]; 2]> = Vec::new();
    for k in 0..u32::try_from(count).unwrap_or(0) {
        every.index = Some(k);
        let Ok(curve) = kernel.edge_geometry(shape, &every) else {
            return false;
        };
        let (CurveGeometry::Line { start, end }
        | CurveGeometry::Circle { start, end, .. }
        | CurveGeometry::Other { start, end, .. }) = curve;
        ends.push([start, end]);
    }
    let meet = |a: &[[f64; 3]; 2], b: &[[f64; 3]; 2]| {
        a.iter()
            .any(|p| b.iter().any(|q| norm(sub(*p, *q)) <= SAME_POINT))
    };
    ends.iter()
        .enumerate()
        .any(|(i, a)| ends[..i].iter().any(|b| meet(a, b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{MockKernel, MockShape};

    fn face(text: &str) -> FaceName {
        text.parse().unwrap()
    }

    fn edge(text: &str) -> EdgeName {
        text.parse().unwrap()
    }

    fn body(faces: &[&[&str]]) -> Vec<Vec<FaceName>> {
        faces
            .iter()
            .map(|names| names.iter().map(|n| face(n)).collect())
            .collect()
    }

    /// Every number of a side becomes the whole side's, at any depth; other
    /// faces' names stay.
    #[test]
    fn a_name_is_read_as_whole_faces_at_any_depth() {
        let of = [FeatureUid(2)];
        for (stored, named) in [
            ("F2:side0#1", "F2:side0_whole#1"),
            ("inst1(F2:side0)#1", "inst1(F2:side0_whole)#1"),
            (
                "F3:chamfer(E{F1:side0|F2:side2#0}#1)#2",
                "F3:chamfer(E{F1:side0|F2:side2_whole#0}#1)#2",
            ),
            ("F2:start", "F2:start"),
            ("F2:side(c1)#1", "F2:side(c1)#1"),
        ] {
            // (A pattern's copy is named by the pattern, `F4:inst1(…)`.)
            let text = |t: &str| t.replace("inst1(", "F4:inst1(");
            assert_eq!(whole(&face(&text(stored)), &of), face(&text(named)));
        }
        assert!(one_meaning(&face("F2:side0")));
        assert!(!one_meaning(&face("F2:side0#1")));
        assert!(one_meaning(&face("F1:top#1")));
    }

    /// The names of a design from before the pieces are written as whole
    /// faces' ones, at any depth and of the coils asked for alone; a side
    /// without a number means the same as it is, but not beside the number of
    /// an edge.
    #[test]
    fn names_from_before_the_pieces_become_whole_ones() {
        let of = [FeatureUid(2)];
        let named = |text: &str| in_whole_faces(text, &of);
        for (stored, whole) in [
            ("F2:side0#1", "F2:side0_whole#1"),
            ("E{F1:side0#3|F2:side0#2}", "E{F1:side0#3|F2:side0_whole#2}"),
            ("E{F1:top|F2:side0}#1", "E{F1:top|F2:side0_whole}#1"),
            (
                "E{F2:side0|F3:chamfer(E{F2:side0|F2:side2})}",
                "E{F2:side0|F3:chamfer(E{F2:side0_whole|F2:side2_whole})}",
            ),
            (
                "V{F1:top|F2:side0#1|F2:side2#0}",
                "V{F1:top|F2:side0_whole#1|F2:side2_whole#0}",
            ),
        ] {
            assert_eq!(named(stored).as_deref(), Some(whole), "{stored}");
            // Once: the name written has one meaning.
            assert_eq!(named(whole), None, "{whole}");
        }
        for text in [
            "F2:side0",
            "E{F1:top|F2:side0}",
            "F5:side0#1",
            // (Another design's F2, of a derived part and of a component
            // that was replaced.)
            "F9:part(F2:side0#1)",
            "F9:replaced(F2:side0#1)#1",
            "F2:side(c1)#1",
            "F2:start",
            "a note on F2:side0#1",
        ] {
            assert_eq!(named(text), None, "{text}");
        }
    }

    /// The names of a face cut in two: its pieces hold every third's name,
    /// and the number after the whole name is the old one. A stored name that
    /// finds something means it (a third picked before the cut looks like an
    /// old piece); one that finds nothing is read as a whole face's.
    #[test]
    fn a_stored_name_that_finds_faces_means_them() {
        let cut = body(&[
            &["F2:side0#0#0", "F2:side0#1#0", "F2:side0_whole#0"],
            &["F2:side0#0#1", "F2:side0#1#1", "F2:side0_whole#1"],
        ]);
        for name in ["F2:side0#1", "F2:side0#0#1", "F2:side0", "F2:side0_whole#1"] {
            assert_eq!(saved_whole_among(&cut, &face(name)), None, "{name}");
        }
        assert!(differ(&cut, &face("F2:side0#1"), &face("F2:side0_whole#1")));
        assert!(!differ(&cut, &face("F2:side0"), &face("F2:side0_whole")));
        let one = body(&[&["F2:side0#0", "F2:side0_whole#1"]]);
        assert_eq!(
            saved_whole_among(&one, &face("F2:side0#1")),
            Some(face("F2:side0_whole#1"))
        );
        // A coil with its pieces' names alone.
        let new = body(&[&["F2:side0#0#0"]]);
        assert_eq!(saved_whole_among(&new, &face("F2:side0#1")), None);
    }

    /// Every warning is one Auto Fix knows, and a person reads it without
    /// the names, which are its places.
    #[test]
    fn the_warnings_are_known_and_plain() {
        let plain = |text: &str| {
            assert!(is_unsure(text), "{text}");
            mitcad_model_base::notice::plain_message(text)
        };
        let (message, places) = plain(&uncertain(&face("F2:side0#1"), &face("F2:side0_whole#1")));
        assert_eq!(
            message,
            "it is not certain which of the faces was picked, as the coil's faces are built in \
             pieces now; the one that has the name now is used: keep it with Auto Fix, or pick \
             the other one"
        );
        assert_eq!(places.len(), 2);
        let (message, places) = plain(&renumbered(&edge("E{F1:top|F2:side0_whole}#1")));
        assert_eq!(
            message,
            "an edge may be another than the one picked, as the coil's faces are built in pieces \
             now: keep it with Auto Fix, or pick the right one"
        );
        assert_eq!(places.len(), 1);
        assert_eq!(plain(ELSEWHERE), (ELSEWHERE.to_owned(), Vec::new()));
        let told = crate::notice::said_at(
            ELSEWHERE,
            "on body F2.b0 …",
            [NoticePlace::face("F2:side0#1").in_body("F2.b0")],
        );
        assert!(is_unsure(&told) && told.starts_with(ELSEWHERE));
    }

    /// The faces of a new-body coil's chamfer, three to an old one: the
    /// edges along the old face are found on every piece.
    #[test]
    fn an_edge_of_a_chamfer_on_a_whole_edge_is_found_on_every_piece() {
        let kernel = MockKernel::default();
        let pieces = [0, 1, 2].map(|k| {
            (
                format!("F3:chamfer(E{{F2:side0#{k}|F2:side2#{k}}})"),
                format!("F2:side0#{k}"),
            )
        });
        let mut shape = MockShape {
            history: String::new(),
            faces: Vec::new(),
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        };
        for (chamfer, side) in &pieces {
            shape.faces.push(face(chamfer));
            shape.faces.push(face(side));
            shape.edges.push((face(chamfer), face(side)));
            let mut aliases = kernel.face_aliases.lock().unwrap();
            aliases.insert(
                chamfer.clone(),
                vec!["F3:chamfer(E{F2:side0_whole|F2:side2_whole})".to_owned()],
            );
            aliases.insert(side.clone(), vec!["F2:side0_whole".to_owned()]);
        }
        let stored = edge("E{F2:side0|F3:chamfer(E{F2:side0|F2:side2})}");
        let found = saved_whole_edge(&kernel, &shape, &stored);
        assert_eq!(
            found,
            Some(edge(
                "E{F2:side0|F3:chamfer(E{F2:side0_whole|F2:side2_whole})}"
            ))
        );
        // A name of today stays.
        let (chamfer, side) = &pieces[1];
        let today = EdgeName::new(face(chamfer), face(side));
        assert_eq!(saved_whole_edge(&kernel, &shape, &today), None);
        assert_eq!(doubt(&kernel, &shape, &TopoName::Edge(today)), None);
    }
}
