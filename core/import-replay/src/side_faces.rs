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
//! state of the file holds; built with the cut, the replay has them.

use mitcad_dump::{EntityName, Fingerprint, TimelineItem, Vec3};
use mitcad_model::topo::RoleKey;
use mitcad_model::{BodyUid, EdgeName, FaceName, FeatureUid, Kernel};

use crate::Importer;
use crate::refs;

/// A side face of the replay: the feature that swept it and the MitCad id
/// of its profile curve (`c25`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct SideFace {
    feature: FeatureUid,
    curve: String,
}

impl SideFace {
    /// Whether a replay face is this one (or a piece of it).
    fn is(&self, face: &FaceName) -> bool {
        face.feature == self.feature
            && face.role == "side"
            && matches!(&face.key, Some(RoleKey::Segment(s)) if s.curve.to_string() == self.curve)
    }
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

    /// The replay's side face the item at `index` named `tag`: its
    /// feature, and the MitCad id of the profile curve the file's
    /// `_f3d_side_faces` gives for the tag.
    fn side_face(&self, index: i64, tag: &str) -> Option<SideFace> {
        let detail = serde_json::to_value(self.item_at(index)?.detail.as_ref()?).ok()?;
        let faces: Vec<&serde_json::Value> = detail
            .get("_f3d_side_faces")?
            .as_array()?
            .iter()
            .filter(|f| f["tag"].as_str() == Some(tag))
            .collect();
        let [face] = faces[..] else {
            return None;
        };
        let sketch = face["sketch_timeline_index"].as_i64()?;
        let curve = self
            .sketches
            .get(&sketch)?
            .ids
            .get(face["id"].as_str()?)?
            .clone();
        let feature = *self.features.get(&index)?;
        Some(SideFace { feature, curve })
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
        let faces: Vec<SideFace> = names
            .iter()
            .map(|n| {
                let item = self.item_of_operation(n.ops[0], component)?;
                self.side_face(item, &n.tag)
            })
            .collect::<Option<Vec<SideFace>>>()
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

    /// A face input the decoder found in no state, by the side face its
    /// first name gives ([`unplaced_face_name`]): the replay's face that the
    /// feature of the item of the name's operation (among the items of the
    /// file's component `component`) swept from the profile curve of the
    /// name's tag, on a body of the item's component; of its pieces the
    /// largest. `None` when the name leads to no side face of the replay
    /// (the feature is suppressed, or made no such face).
    pub(crate) fn face_by_side_name(
        &self,
        fp: &Fingerprint,
        component: Option<u64>,
    ) -> Option<(BodyUid, FaceName)> {
        let name = unplaced_face_name(fp)?;
        let item = self.item_of_operation(name.ops[0], component)?;
        let side = self.side_face(item, &name.tag)?;
        let kernel = self.doc.kernel();
        let mut best: Option<(f64, BodyUid, FaceName)> = None;
        for body in crate::body_scope::bodies(self.doc)
            .iter()
            .filter(|b| self.doc.body_component(b.uid) == Some(self.component))
        {
            for face in kernel.faces(body.shape).unwrap_or_default() {
                let Some(found) = face.names.first().and_then(|n| n.parse::<FaceName>().ok())
                else {
                    continue;
                };
                if side.is(&found) && best.as_ref().is_none_or(|(area, _, _)| face.area > *area) {
                    best = Some((face.area, body.uid, found));
                }
            }
        }
        if crate::tracing() {
            eprintln!(
                "import: face by its side face name {} {:?} ({side:?}): {:?}",
                name.tag,
                name.ops,
                best.as_ref().map(|(_, b, f)| format!("{b} {f}"))
            );
        }
        best.map(|(_, body, face)| (body, face))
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
    fn a_full_circle_is_a_closed_stored_curve() {
        let circle = |end: f64| {
            let mut fp = input(
                json!([[{"tag": "7", "kind": 0, "ops": [301]}],
                       [{"tag": "3", "kind": 0, "ops": [307]}]]),
                NO_STATE,
            );
            fp.f3d.as_mut().unwrap().curves = Some(vec![
                serde_json::from_value(json!({"type": "Arc3D", "center": [0.0, 0.0, 6.5],
                    "normal": [0.0, 0.0, -1.0], "referenceVector": [1.0, 0.0, 0.0],
                    "radius": 0.1, "startAngle": 0.0, "endAngle": end}))
                .unwrap(),
            ]);
            fp
        };
        assert!(stored_curve_closed(&circle(std::f64::consts::TAU)));
        assert!(!stored_curve_closed(&circle(std::f64::consts::PI)));
    }

    #[test]
    fn an_input_no_state_held_names_its_two_side_faces() {
        let fp = input(
            json!([[{"tag": "6", "kind": 0, "ops": [301]}],
                   [{"tag": "3", "kind": 0, "ops": [307]}]]),
            NO_STATE,
        );
        let [a, b] = side_face_names(&fp).unwrap();
        assert_eq!((a.tag.as_str(), a.ops.as_slice()), ("6", &[301][..]));
        assert_eq!((b.tag.as_str(), b.ops.as_slice()), ("3", &[307][..]));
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
}
