// SPDX-License-Identifier: MIT
//! The form of a marked pick ([`super::picks::Marker`]), each field's own
//! (mitcad#7062).
//!
//! A pick of a sketch, construction geometry or a mount frame that nothing
//! of the replacement stands for becomes a face that is not there
//! (`{"body": "F12.b0", "face": "F12:replaced"}`). A field for a plane or
//! an axis takes a face; one for a line or a point does not, and the
//! feature would be refused, and the whole replacement with it. Such a
//! field gets the edge between that face and itself
//! (`{"body": "F12.b0", "edge": "E{F12:replaced|F12:replaced}"}`), and a
//! path the path along that edge (`"edges": [...]`), as the path of a
//! pattern does (mitcad#6580) and a surface sweep's curves do. An attached
//! point of a 3D sketch takes neither, but the vertex of that face alone
//! (`{"body": "F12.b0", "vertex": "V{F12:replaced}"}`, mitcad#7068). A
//! profile takes none of them and names no sketch at all, which
//! [`super::picks::Picks::apply`] writes itself (mitcad#7075). One
//! feature may name the same geometry in fields of several kinds, so each
//! field is asked by itself, all others as they were before.
//!
//! The port of a Flex item takes only the end of a pipe or of a Flex item.
//! One matched to another face of the replacement (an imported body's, where
//! the end was) is marked too ([`lose_ports`], mitcad#7250).

use serde_json::Value;

use crate::document::DocState;
use crate::document::save_component::edit_def;
use crate::features::flex::is_end;
use crate::features::{CheckContext, FeatureEntry};
use crate::ids::FeatureUid;
use crate::topo::{EdgeName, FaceName, REPLACED_ROLE, VertexName};

/// Gives each marker face put into `new`, the definition `old` of `entry`
/// with its picks re-pointed, the form its field takes. One that no form
/// suits stays a face.
pub(super) fn settle(state: &DocState, entry: &FeatureEntry, old: &Value, new: &mut Value) {
    let mut places = Vec::new();
    marker_places(old, new, "", &mut places);
    for (place, face) in places {
        let Some(on_face) = new.pointer(&place).cloned() else {
            continue;
        };
        let takes = |with: &Value| takes(state, entry, &place, with, face.feature);
        if takes(&on_face) {
            continue;
        }
        let other = [
            Some(as_edge(&on_face, &face)),
            Some(as_path(&on_face, &face)),
            as_vertex(&on_face, &face),
        ]
        .into_iter()
        .flatten()
        .find(takes);
        if let Some(other) = other
            && let Some(value) = new.pointer_mut(&place)
        {
            *value = other;
        }
    }
}

/// Marks the ports in `new`, the definition `old` of a Flex item with its
/// picks re-pointed, that went to a face that is no end of a pipe or of a
/// Flex item, as ports without a counterpart are marked; the nodes they are
/// of, by index. Other picks of the same face keep it.
pub(super) fn lose_ports(state: &DocState, old: &Value, new: &mut Value) -> Vec<usize> {
    let mut lost = Vec::new();
    let Some(nodes) = new.get_mut("nodes").and_then(Value::as_array_mut) else {
        return lost;
    };
    for (i, node) in nodes.iter_mut().enumerate() {
        let Some(was) = old.pointer(&format!("/nodes/{i}/port")) else {
            continue;
        };
        let Some(port) = node.get_mut("port").filter(|port| **port != *was) else {
            continue;
        };
        let (Some(face), Some(was)) = (face_in(port), face_in(was)) else {
            continue;
        };
        let end = state
            .entry(face.feature)
            .is_some_and(|maker| is_end(&face, &maker.def));
        if end || face.role == REPLACED_ROLE {
            continue;
        }
        let marked = FaceName::replaced(face.feature, was);
        port["face"] = Value::String(marked.to_string());
        lost.push(i);
    }
    lost
}

/// The face a reference names.
fn face_in(reference: &Value) -> Option<FaceName> {
    reference.get("face")?.as_str()?.parse().ok()
}

/// The marker on `face` as the edge between it and itself, its other fields
/// (its body, its own link) kept.
fn as_edge(on_face: &Value, face: &FaceName) -> Value {
    let edge = EdgeName::new(face.clone(), face.clone());
    instead_of_face(on_face, "edge", Value::String(edge.to_string()))
}

/// The marker on `face` as the path along that edge.
fn as_path(on_face: &Value, face: &FaceName) -> Value {
    let edge = EdgeName::new(face.clone(), face.clone());
    let edges = vec![Value::String(edge.to_string())];
    instead_of_face(on_face, "edges", Value::Array(edges))
}

/// The marker on `face` as the vertex of that face alone (mitcad#7068).
fn as_vertex(on_face: &Value, face: &FaceName) -> Option<Value> {
    let vertex = VertexName::new([face.clone()])?;
    Some(instead_of_face(
        on_face,
        "vertex",
        Value::String(vertex.to_string()),
    ))
}

/// The reference `on_face` with the field `key` in the place of its face.
fn instead_of_face(on_face: &Value, key: &str, item: Value) -> Value {
    let mut other = on_face.clone();
    if let Value::Object(map) = &mut other {
        map.remove("face");
        map.insert(key.to_owned(), item);
    }
    other
}

/// The marker face a reference is; None for other values.
fn marker_face(value: &Value) -> Option<FaceName> {
    value.get("body")?;
    let face = face_in(value)?;
    (face == FaceName::new(face.feature, REPLACED_ROLE, None)).then_some(face)
}

/// The JSON pointers of the marker faces in `new` where `old` has other
/// geometry than a face, each with the face. The two have the same fields
/// but for the maps of links.
fn marker_places(old: &Value, new: &Value, at: &str, out: &mut Vec<(String, FaceName)>) {
    if let Some(face) = marker_face(new) {
        if old.get("face").is_none() {
            out.push((at.to_owned(), face));
        }
        return;
    }
    match new {
        Value::Object(map) => {
            for (key, item) in map {
                if let Some(old) = old.get(key) {
                    let key = key.replace('~', "~0").replace('/', "~1");
                    marker_places(old, item, &format!("{at}/{key}"), out);
                }
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                if let Some(old) = old.get(i) {
                    marker_places(old, item, &format!("{at}/{i}"), out);
                }
            }
        }
        _ => {}
    }
}

/// Whether the field of `entry` at the JSON pointer `place` takes `with`,
/// a reference to the feature `marker` of the replacement, which goes
/// before `entry` on the timeline. The links of its paths are left out: the
/// one of the path asked about has moved.
fn takes(
    state: &DocState,
    entry: &FeatureEntry,
    place: &str,
    with: &Value,
    marker: FeatureUid,
) -> bool {
    let Some(position) = state.position(entry.uid) else {
        return false;
    };
    let edited = edit_def(&entry.def, &mut |value| {
        let Some(field) = value.pointer_mut(place) else {
            return false;
        };
        field.clone_from(with);
        if let Value::Object(map) = value {
            map.remove("datum_links");
        }
        true
    });
    let Ok(Some(def)) = edited else {
        return false;
    };
    let mut earlier = state.features[..position].to_vec();
    if let Some(at) = state.position(marker).filter(|at| *at >= position) {
        earlier.push(state.features[at].clone());
    }
    let ctx = CheckContext {
        uid: entry.uid,
        earlier: &earlier,
        all: &state.features,
        index: &state.feature_index,
    };
    def.info().check(&ctx).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_marker_face_is_found_where_other_geometry_was() {
        let marker = json!({"body": "F12.b0", "face": "F12:replaced", "link": {"source": "O1"}});
        let old = json!({
            "definition": {"plane": {"mount": "F7:mount(end_b)"}, "point": "F5"},
            "others": ["F4", {"body": "F3.b0", "face": "F3:replaced"}, "F6"],
            "a/b": "F5",
        });
        let new = json!({
            "definition": {"plane": marker, "point": "F13"},
            "others": [marker, {"body": "F12.b0", "face": "F12:replaced"},
                       {"body": "F12.b0", "face": "F12:replaced(F3:top)"}],
            "a/b": marker,
            "links": {"F12.b0": {"source": "O1"}},
        });
        let mut places = Vec::new();
        marker_places(&old, &new, "", &mut places);
        let mut found: Vec<&str> = places.iter().map(|(place, _)| place.as_str()).collect();
        found.sort_unstable();
        // Neither a face that was one before nor an old face's own marker.
        assert_eq!(found, ["/a~1b", "/definition/plane", "/others/0"]);
        for (place, face) in &places {
            assert_eq!(new.pointer(place), Some(&marker));
            assert_eq!(
                as_edge(&marker, face),
                json!({"body": "F12.b0", "edge": "E{F12:replaced|F12:replaced}",
                       "link": {"source": "O1"}})
            );
            assert_eq!(
                as_path(&marker, face),
                json!({"body": "F12.b0", "edges": ["E{F12:replaced|F12:replaced}"],
                       "link": {"source": "O1"}})
            );
            assert_eq!(
                as_vertex(&marker, face),
                Some(json!({"body": "F12.b0", "vertex": "V{F12:replaced}",
                            "link": {"source": "O1"}}))
            );
        }
    }
}
