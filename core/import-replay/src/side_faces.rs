// SPDX-License-Identifier: MIT
//! A fillet's or chamfer's edge between two side faces, found by the
//! faces' names where no history state holds its body (mitcad#3998).
//!
//! A design kept without ASM history leaves the decoder no state to look
//! for the edges of a rolled-back dressup in (`_f3d.found`: no state,
//! [`mitcad_f3d_design::inputs::found_in_no_state`]). The input's stored
//! edge curve finds the edge where the body is still as it was when the
//! dressup was last computed ([`crate::refs::by_stored_curve`], mitcad#3987);
//! where the profile was edited after that (the item's stored curve lies
//! where the body no longer has an edge), only the names tell the edge.
//! Each of the input's two faces is named by a tag and one operation
//! (`tag 6, ops [301]`); the operation is an item's (`_f3d.ops`, its
//! component's operation table), and the tag one of the side faces that
//! item's extrusion or revolution named (`_f3d_side_faces`): the face swept
//! from a profile curve. The edge is the one replay edge between the side
//! faces the replay's feature of each item swept from those curves (in the
//! sketch's MitCad ids); none or several stay unresolved, and the stored
//! curve is tried as before.
//!
//! A face input the decoder found in no state is found the same way by the
//! first name it gives (mitcad#4532): a thread suppressed in the file
//! through the cut it depends on names the cut's side faces, which no
//! state of the file holds; built with the cut, the replay has them. Such a
//! name can also be that of the face at an end of an extrusion or
//! revolution, or of a side of an extrusion of a body's face, swept from an
//! edge of that face, which the names of the faces along it give in turn
//! (W-301).

use mitcad_dump::{Definition, Detail, EntityName, Fingerprint, Reference, TimelineItem, Vec3};
use mitcad_model::topo::RoleKey;
use mitcad_model::{BodyUid, EdgeName, FaceName, FeatureUid, Kernel};

use crate::Importer;
use crate::refs;

/// A face of the replay that a name of the file gives: the one its item's
/// feature made in that way (or a piece of it).
#[derive(Debug, Clone, PartialEq, Eq)]
enum NamedFace {
    /// The side swept from a profile curve, by the curve's MitCad id (`c25`).
    Curve { feature: FeatureUid, curve: String },
    /// The side of an extrusion of a body's face, swept from an edge of
    /// that face (W-301).
    Edge {
        feature: FeatureUid,
        edge: FaceEdge,
        ends: SideEnds,
    },
    /// The face at an end of an extrusion or revolution, by its role
    /// ([`end_role`], W-301).
    End {
        feature: FeatureUid,
        role: &'static str,
    },
}

/// An edge by the two faces along it, each by the faces its names give; the
/// edge has a name for each of them (none leads nowhere).
#[derive(Debug, Clone, PartialEq, Eq)]
struct FaceEdge([Vec<NamedFace>; 2]);

/// What is told of the edges at the ends of a side's edge, by which it is
/// told from the other pieces of that edge.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SideEnds {
    /// The two edges the sides next to it were swept from.
    Known(Box<[FaceEdge; 2]>),
    /// Nothing, and no other side has the same edge.
    Alone,
    /// Nothing, though another side has the same edge.
    Unknown,
}

impl NamedFace {
    /// Whether a replay face is this one (or a piece of it), as far as its
    /// own name tells ([`NamedFace::is_piece`] for the rest).
    fn is(&self, face: &FaceName) -> bool {
        match self {
            Self::Curve { feature, curve } => {
                face.feature == *feature
                    && face.role == "side"
                    && matches!(&face.key, Some(RoleKey::Segment(s)) if s.curve.to_string() == *curve)
            }
            Self::Edge { feature, edge, .. } => swept_from(face, *feature, edge),
            Self::End { feature, role } => face.feature == *feature && face.role == *role,
        }
    }

    /// Whether `face`, which [`NamedFace::is`] this one by its name, is it
    /// among the pieces of its edge: the sides next to it, along the body's
    /// `edges`, are those swept from the edges at its ends.
    fn is_piece(&self, face: &FaceName, edges: &[EdgeName]) -> bool {
        let Self::Edge { feature, ends, .. } = self else {
            return true;
        };
        match ends {
            SideEnds::Known(ends) => ends.iter().all(|end| {
                edges.iter().any(|e| {
                    let [x, y] = e.faces();
                    (x == face && swept_from(y, *feature, end))
                        || (y == face && swept_from(x, *feature, end))
                })
            }),
            SideEnds::Alone => true,
            SideEnds::Unknown => false,
        }
    }
}

impl FaceEdge {
    fn is(&self, edge: &EdgeName) -> bool {
        let named = |names: &[NamedFace], face: &FaceName| names.iter().any(|n| n.is(face));
        let ([a, b], [x, y]) = (&self.0, edge.faces());
        (named(a, x) && named(b, y)) || (named(a, y) && named(b, x))
    }
}

/// Whether `face` is a side that `feature`, an extrusion of a body's face,
/// swept from `edge`.
fn swept_from(face: &FaceName, feature: FeatureUid, edge: &FaceEdge) -> bool {
    face.feature == feature
        && face.role == "side"
        && matches!(&face.key, Some(RoleKey::Edge(e)) if edge.is(e))
}

/// The role of the face at an end of an extrusion or revolution that the
/// file names `tag` (W-301, W-716). To one side 1 is where it starts and 2
/// where it ends. To two sides and with a symmetric extent 2 is where side
/// one ends and 1 where side two does, which this program names the other
/// way round: `start` is the far face of side one there.
///
/// *(Read from the history states of the designs at hand, against their
/// sketches' planes and lengths, where an item names both faces or one. To
/// one side: by a distance, from the profile's plane (888 with both faces)
/// and from a plane offset from it (10), and up to an object (50); through
/// all only face 1 is on a body (11). By a distance to each side: 26.
/// Symmetric by a distance: 33, 3 of them from an offset plane. A revolution
/// by one angle.)* None is given for what no design has shown: up to the next
/// face, two sides of which one is no distance or has no positive one, a
/// thin wall to two sides (its names are on the profile's plane too, in 5) and
/// a start on a selected face.
fn end_role(item: &TimelineItem, tag: &str) -> Option<&'static str> {
    let two_sides = match item.detail.as_ref()? {
        Detail::Extrude(d) => {
            let raw = item.f3d.as_ref()?.extrude.as_ref()?;
            let solid = d.is_thin_extrude != Some(true);
            let one = d.symmetric_extent.as_ref().or(d.extent_one.as_ref());
            match (raw.extent_a?, raw.sides.as_deref()?, raw.start?) {
                (1, [1, 0], 0 | 1) | (1, [2 | 4, 0], 0) => false,
                (2, [1, 1], 0) if solid && goes_on(one) && goes_on(d.extent_two.as_ref()) => true,
                (3, [1, 0 | 1], 0 | 1) if solid && goes_on(one) => true,
                _ => return None,
            }
        }
        Detail::Revolve(d)
            if d.extent_definition.as_ref().is_some_and(|e| {
                e.definition_type.as_deref() == Some("AngleExtentDefinition")
                    && e.is_symmetric == Some(false)
            }) =>
        {
            false
        }
        _ => return None,
    };
    match (tag, two_sides) {
        ("1", false) | ("2", true) => Some("start"),
        ("2", false) | ("1", true) => Some("end"),
        _ => None,
    }
}

/// Whether a side of an extrusion goes on by a positive distance.
fn goes_on(side: Option<&Definition>) -> bool {
    matches!(
        side.and_then(|s| s.distance.as_ref()),
        Some(Reference::Parameter(p)) if p.value.is_some_and(|v| v > 0.0)
    )
}

/// The two faces an edge input names, each by one tag of one operation,
/// where the decoder had no state to look for them in; `None` for any
/// other input.
pub(crate) fn side_face_names(fp: &Fingerprint) -> Option<[&EntityName; 2]> {
    let f3d = fp.f3d.as_ref()?;
    if !f3d
        .found
        .as_deref()
        .is_some_and(mitcad_f3d_design::inputs::found_in_no_state)
    {
        return None;
    }
    let entities = f3d.entities.as_deref()?;
    let [a, b] = [entities.first()?, entities.get(1)?].map(|names| match names.as_slice() {
        [name] if name.kind == 0 && name.ops.len() == 1 && name.tag.parse::<u64>().is_ok() => {
            Some(name)
        }
        _ => None,
    });
    Some([a?, b?])
}

/// The name a face input gives its face first (a `face` or `bounded_face`
/// recipe), by one tag of one operation (`tag 4, ops [314]`), where the
/// decoder found the face in no state of the file (no point on it):
/// mitcad#4532, a thread suppressed in the file through the cut it
/// depends on, which no state holds, names the cut's side faces so.
/// `None` for any other input.
pub(crate) fn unplaced_face_name(fp: &Fingerprint) -> Option<&EntityName> {
    if fp.point_on_face.is_some() {
        return None;
    }
    let names = fp.f3d.as_ref()?.entities.as_deref()?.first()?;
    match names.as_slice() {
        [name] if name.kind == 0 && name.ops.len() == 1 && name.tag.parse::<u64>().is_ok() => {
            Some(name)
        }
        _ => None,
    }
}

impl<K: Kernel> Importer<'_, K> {
    /// The timeline item at `index`.
    pub(crate) fn item_at(&self, index: i64) -> Option<&TimelineItem> {
        self.dump
            .timeline_items()
            .iter()
            .enumerate()
            .find(|(p, it)| it.index.unwrap_or(*p as i64) == index)
            .map(|(_, it)| it)
    }

    /// The item whose operations include `op`, among the items of
    /// `component` where it is known; `None` unless exactly one is.
    pub(crate) fn item_of_operation(&self, op: i64, component: Option<u64>) -> Option<i64> {
        let found: Vec<i64> = self
            .dump
            .timeline_items()
            .iter()
            .enumerate()
            .filter(|(_, it)| {
                it.f3d.as_ref().is_some_and(|f| {
                    f.ops.as_ref().is_some_and(|ops| ops.contains(&op))
                        && (component.is_none() || f.component == component)
                })
            })
            .map(|(p, it)| it.index.unwrap_or(p as i64))
            .collect();
        match found[..] {
            [index] => Some(index),
            _ => None,
        }
    }

    /// The replay's face the item at `index` named `tag`: a side its
    /// `_f3d_side_faces` lists, by the MitCad id of its profile curve or by
    /// the edge of a body's face, else the face where it starts or ends
    /// ([`end_role`]).
    fn named_face(&self, index: i64, tag: &str) -> Option<NamedFace> {
        let item = self.item_at(index)?;
        let feature = *self.features.get(&index)?;
        let detail = serde_json::to_value(item.detail.as_ref()?).ok()?;
        let sides = detail["_f3d_side_faces"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut named = sides.iter().filter(|f| f["tag"].as_str() == Some(tag));
        let Some(face) = named.next() else {
            return end_role(item, tag).map(|role| NamedFace::End { feature, role });
        };
        if named.next().is_some() {
            return None;
        }
        if let Some(edge) = face.get("edge") {
            let component = item.f3d.as_ref().and_then(|f| f.component);
            let shared = sides.iter().filter(|f| f.get("edge") == Some(edge)).count() > 1;
            let known = face["ends"].as_array().and_then(|ends| {
                let [a, b] = &ends[..] else {
                    return None;
                };
                Some(Box::new([
                    self.face_edge(a, index, component)?,
                    self.face_edge(b, index, component)?,
                ]))
            });
            return Some(NamedFace::Edge {
                feature,
                edge: self.face_edge(edge, index, component)?,
                ends: match known {
                    _ if !shared => SideEnds::Alone,
                    Some(ends) => SideEnds::Known(ends),
                    None => SideEnds::Unknown,
                },
            });
        }
        let sketch = face["sketch_timeline_index"].as_i64()?;
        let curve = self
            .sketches
            .get(&sketch)?
            .ids
            .get(face["id"].as_str()?)?
            .clone();
        Some(NamedFace::Curve { feature, curve })
    }

    /// An edge of the face that the item at `index` extrudes, as its
    /// `_f3d_side_faces` gives it: the faces that the names of the two
    /// faces along it lead to, each made by an item before it (in its
    /// `component`). `None` where a face has no such name.
    fn face_edge(
        &self,
        edge: &serde_json::Value,
        index: i64,
        component: Option<u64>,
    ) -> Option<FaceEdge> {
        let faces: [Vec<EntityName>; 2] = serde_json::from_value(edge.clone()).ok()?;
        let faces = faces.map(|names| {
            names
                .iter()
                .filter(|name| name.kind == 0)
                .filter_map(|name| {
                    let [op] = name.ops[..] else {
                        return None;
                    };
                    let item = self
                        .item_of_operation(op, component)
                        .filter(|&item| item < index)?;
                    self.named_face(item, &name.tag)
                })
                .collect::<Vec<NamedFace>>()
        });
        faces
            .iter()
            .all(|names| !names.is_empty())
            .then_some(FaceEdge(faces))
    }

    /// A fillet's or chamfer's edge that no history state held, by the
    /// side faces its input names ([`side_face_names`]): the one replay
    /// edge between them. `None` when a name does not lead to a side face
    /// of the replay, or no edge or several lie between them.
    pub(crate) fn dressup_edge_by_side_faces(
        &self,
        replay: &refs::ReplayEdges,
        fp: &Fingerprint,
    ) -> Option<Vec<refs::FoundEdge>> {
        let names = side_face_names(fp)?;
        let f3d = fp.f3d.as_ref()?;
        // The faces' operations are numbered per component: the items of
        // the component of the item that made the edge's body.
        let component = f3d
            .producer
            .and_then(|p| self.item_at(p))
            .and_then(|it| it.f3d.as_ref())
            .and_then(|f| f.component);
        let faces: Vec<NamedFace> = names
            .iter()
            .map(|n| {
                let item = self.item_of_operation(n.ops[0], component)?;
                // Sides swept from a sketch's curve alone, as was checked
                // on such inputs (mitcad#3998).
                self.named_face(item, &n.tag)
                    .filter(|face| matches!(face, NamedFace::Curve { .. }))
            })
            .collect::<Option<Vec<NamedFace>>>()
            .or_else(|| {
                if crate::tracing() {
                    eprintln!(
                        "import: edge by its side faces: a face of {:?} is no side face of the replay",
                        names.map(|n| (n.tag.clone(), n.ops.clone()))
                    );
                }
                None
            })?;
        let (a, b) = (&faces[0], &faces[1]);
        let found = refs::edges_between(replay, &|f| a.is(f), &|f| b.is(f));
        // Coincident copies in several bodies keep the first body, as a
        // choice (as `refs::dressup_edge_match` does).
        let body = found.first()?.0;
        let in_body: Vec<&(BodyUid, EdgeName, Vec3, Option<[Vec3; 2]>)> =
            found.iter().filter(|e| e.0 == body).collect();
        let copies = found.iter().any(|e| e.0 != body);
        if crate::tracing() {
            eprintln!(
                "import: edge by its side faces {a:?} and {b:?}: {:?}",
                in_body
                    .iter()
                    .map(|(_, n, _, ends)| format!("{n} ends {ends:.3?}"))
                    .collect::<Vec<_>>()
            );
        }
        // One edge; or the pieces of one closed edge, which the replay
        // splits where the faces' seams cross it, where the file's edge
        // is closed.
        if in_body.len() > 1 {
            let ends: Option<Vec<[Vec3; 2]>> = in_body.iter().map(|e| e.3).collect();
            if !(stored_curve_closed(fp) && ends.is_some_and(|ends| one_closed_loop(&ends))) {
                return None;
            }
        }
        Some(
            in_body
                .into_iter()
                .map(|(body, name, mid, _)| refs::FoundEdge {
                    body: *body,
                    name: name.clone(),
                    mid: *mid,
                    // (Which way the edge runs in the file is not known.)
                    direction: None,
                    chosen_from_multiple: copies,
                    sliver_twin: false,
                })
                .collect(),
        )
    }

    /// A face input the decoder found in no state, by the face its first
    /// name gives ([`unplaced_face_name`]): the replay's face that the
    /// feature of the item of the name's operation (among the items of the
    /// file's component `component`) made with the name's tag
    /// ([`Importer::named_face`]: swept from a profile curve or an edge of
    /// the face it extrudes, or at one of its ends), on a body of the item's
    /// component; of its pieces the largest. `None` when the name leads to
    /// no such face of the replay (the feature is suppressed, or made no
    /// such face).
    pub(crate) fn face_by_side_name(
        &self,
        fp: &Fingerprint,
        component: Option<u64>,
    ) -> Option<(BodyUid, FaceName)> {
        let mut best: Option<(f64, BodyUid, FaceName)> = None;
        for piece in self.faces_by_side_name(fp, component)? {
            if best.as_ref().is_none_or(|(area, _, _)| piece.0 > *area) {
                best = Some(piece);
            }
        }
        best.map(|(_, body, face)| (body, face))
    }

    /// [`Importer::face_by_side_name`] where the replay has that face in one
    /// piece on one body, else `None`: the profile of an extrusion
    /// is the whole face, so of several pieces none is it (W-167).
    pub(crate) fn whole_face_by_side_name(
        &self,
        fp: &Fingerprint,
        component: Option<u64>,
    ) -> Option<(BodyUid, FaceName)> {
        let mut pieces = self.faces_by_side_name(fp, component)?.into_iter();
        match (pieces.next(), pieces.next()) {
            (Some((_, body, face)), None) => Some((body, face)),
            _ => None,
        }
    }

    /// The pieces of the face a face input's first name gives
    /// ([`Importer::face_by_side_name`]), each with its area (mm²) and its
    /// body, on the bodies of the item's component.
    fn faces_by_side_name(
        &self,
        fp: &Fingerprint,
        component: Option<u64>,
    ) -> Option<Vec<(f64, BodyUid, FaceName)>> {
        let names = |n: &EntityName| format!("{} {:?}", n.tag, n.ops);
        let name = unplaced_face_name(fp)?;
        let item = self.item_of_operation(name.ops[0], component);
        let named = item.and_then(|item| self.named_face(item, &name.tag));
        let (Some(item), Some(named)) = (item, named) else {
            if crate::tracing() {
                // Which part of the way is missing: the item, or the name
                // among those its operation gave its side faces.
                let given: Vec<String> = item
                    .and_then(|i| self.item_at(i))
                    .and_then(|i| serde_json::to_value(i.detail.as_ref()?).ok())
                    .and_then(|d| d.get("_f3d_side_faces")?.as_array().cloned())
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|f| f["tag"].as_str().map(str::to_owned))
                    .collect();
                eprintln!(
                    "import: face by its side face name {}: of item {item:?}, which names the side faces {given:?}",
                    names(name),
                );
            }
            return None;
        };
        let kernel = self.doc.kernel();
        let mut pieces: Vec<(f64, BodyUid, FaceName)> = Vec::new();
        for body in crate::body_scope::bodies(self.doc)
            .iter()
            .filter(|b| self.doc.body_component(b.uid) == Some(self.component))
        {
            let mut here: Vec<(f64, BodyUid, FaceName)> = Vec::new();
            for face in kernel.faces(body.shape).unwrap_or_default() {
                let Some(found) = face.names.first().and_then(|n| n.parse::<FaceName>().ok())
                else {
                    continue;
                };
                if named.is(&found) {
                    here.push((face.area, body.uid, found));
                }
            }
            if here.is_empty() {
                continue;
            }
            let edges: Vec<EdgeName> = kernel
                .edges(body.shape)
                .unwrap_or_default()
                .iter()
                .filter_map(|e| e.name.as_deref()?.parse().ok())
                .collect();
            here.retain(|(_, _, face)| named.is_piece(face, &edges));
            pieces.extend(here);
        }
        if crate::tracing() {
            eprintln!(
                "import: face by its side face name {} of item {item} ({named:?}): {:?}",
                names(name),
                pieces
                    .iter()
                    .map(|(area, b, f)| format!("{b} {f} ({area:.4} mm²)"))
                    .collect::<Vec<_>>()
            );
        }
        Some(pieces)
    }
}

/// How far apart (mm) the ends of two replay edges may lie and still be
/// one vertex.
const JOINED: f64 = 1e-4;

/// Whether the curve an edge input stores is closed (a full circle, a
/// closed spline): its ends within 1e-6 cm.
fn stored_curve_closed(fp: &Fingerprint) -> bool {
    let mut stored = fp.clone();
    // (The curve's ends, as the matcher takes them for an input without
    // a middle and length.)
    stored.mid_point = None;
    stored.length = None;
    refs::by_stored_curve(&stored).is_some_and(|c| match (c.start_point, c.end_point) {
        (Some(Some(p)), Some(Some(q))) => crate::geom::distance(p, q) <= 1e-6,
        _ => false,
    })
}

/// Whether edges with the ends `ends` (mm) join end to end into one
/// closed loop, none of them closed by itself.
fn one_closed_loop(ends: &[[Vec3; 2]]) -> bool {
    let near = |p: Vec3, q: Vec3| crate::geom::distance(p, q) <= JOINED;
    if ends.len() < 2 || ends.iter().any(|[p, q]| near(*p, *q)) {
        return false;
    }
    let mut used = vec![false; ends.len()];
    used[0] = true;
    let start = ends[0][0];
    let mut at = ends[0][1];
    for _ in 1..ends.len() {
        let next: Vec<usize> = (0..ends.len())
            .filter(|&k| !used[k] && (near(ends[k][0], at) || near(ends[k][1], at)))
            .collect();
        let [k] = next[..] else {
            return false;
        };
        used[k] = true;
        at = if near(ends[k][0], at) {
            ends[k][1]
        } else {
            ends[k][0]
        };
    }
    near(at, start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn input(entities: serde_json::Value, found: &str) -> Fingerprint {
        serde_json::from_value(json!({"_f3d": {"object_id": 7, "recipe": "edge",
            "entities": entities, "found": found}}))
        .unwrap()
    }

    const NO_STATE: &str =
        "suppressed in the file: no ASM history of its component holds a state before it";

    #[test]
    fn pieces_of_one_closed_edge_join_into_one_loop() {
        let (p, q) = ([1.0, 0.0, 64.9], [-1.0, 0.0, 64.9]);
        // Two halves of a circle, either way round, and three pieces.
        assert!(one_closed_loop(&[[p, q], [q, p]]));
        assert!(one_closed_loop(&[[p, q], [p, q]]));
        let r = [0.0, 1.0, 64.9];
        assert!(one_closed_loop(&[[p, q], [r, q], [p, r]]));
        // Two closed loops (a hole through two walls), an open chain,
        // one piece, a branch.
        assert!(!one_closed_loop(&[[p, p], [q, q]]));
        assert!(!one_closed_loop(&[[p, q], [q, r]]));
        assert!(!one_closed_loop(&[[p, q]]));
        assert!(!one_closed_loop(&[[p, q], [q, p], [p, r]]));
    }

    #[test]
    fn other_inputs_name_no_side_faces() {
        let two = json!([[{"tag": "6", "kind": 0, "ops": [301]}],
                         [{"tag": "7", "kind": 0, "ops": [301]}]]);
        // Looked for in a state and not found there: its reason stays.
        assert!(side_face_names(&input(two.clone(), "no edge between the faces named")).is_none());
        assert!(side_face_names(&input(two, NO_STATE)).is_some());
        // A face renamed by a later operation, an edge's own name, one
        // face only.
        for entities in [
            json!([[{"tag": "6", "kind": 0, "ops": [301, 305]}],
                   [{"tag": "7", "kind": 0, "ops": [301]}]]),
            json!([[{"tag": "-1029", "kind": 0, "ops": [301]}],
                   [{"tag": "7", "kind": 0, "ops": [301]}]]),
            json!([[{"tag": "6", "kind": 0, "ops": [301]}]]),
        ] {
            assert!(
                side_face_names(&input(entities.clone(), NO_STATE)).is_none(),
                "{entities}"
            );
        }
    }

    /// W-301: an extrusion of a body's face that touches one other face
    /// along two edges, as a reported lid's does. The file names two sides
    /// by that pair of faces, and only the sides next to them tell which is
    /// which; one that nothing tells apart is none of them.
    #[test]
    fn a_side_of_an_extruded_face_is_told_from_its_edges_other_piece_by_its_neighbours() {
        let face = |text: &str| text.parse::<FaceName>().unwrap();
        let feature = |n: u32| face(&format!("F{n}:start")).feature;
        let curve = |c: &str| {
            vec![NamedFace::Curve {
                feature: feature(2),
                curve: c.to_owned(),
            }]
        };
        let end = |n: u32| {
            vec![NamedFace::End {
                feature: feature(n),
                role: "end",
            }]
        };
        let side = |ends: SideEnds| NamedFace::Edge {
            feature: feature(3),
            edge: FaceEdge([end(1), end(2)]),
            ends,
        };
        let between = |a: &str, b: &str| {
            side(SideEnds::Known(Box::new([
                FaceEdge([curve(a), end(2)]),
                FaceEdge([curve(b), end(2)]),
            ])))
        };
        // The sides in turn: one of c1, a piece of the edge, c2, c3, the
        // other piece, c4.
        let wall = |c: &str| format!("F3:side(E{{F2:end(r{{c1}})|F2:side({c})}})");
        let piece = |n: u32| format!("F3:side(E{{F1:end(r{{c1}})|F2:end(r{{c1}})}}#{n})");
        let round = [
            wall("c1"),
            piece(0),
            wall("c2"),
            wall("c3"),
            piece(1),
            wall("c4"),
        ];
        let edges: Vec<EdgeName> = (0..round.len())
            .map(|i| EdgeName::new(face(&round[i]), face(&round[(i + 1) % round.len()])))
            .collect();
        let found = |named: &NamedFace| -> Vec<String> {
            round
                .iter()
                .filter(|text| {
                    let face = face(text);
                    named.is(&face) && named.is_piece(&face, &edges)
                })
                .cloned()
                .collect()
        };
        assert_eq!(found(&between("c1", "c2")), [piece(0)]);
        assert_eq!(found(&between("c4", "c3")), [piece(1)]);
        assert!(found(&between("c1", "c3")).is_empty());
        assert!(found(&side(SideEnds::Unknown)).is_empty());
        assert_eq!(found(&side(SideEnds::Alone)), [piece(0), piece(1)]);
    }
}
