// SPDX-License-Identifier: MIT
//! Designs of several parts (mitcad#2909): a component's `parts` in the
//! manifest, what `library_add` writes into it and what `library check`
//! says about it. The format is in `docs/libraries.md`, *Parts*; the
//! model's side (a component of each part, the options shared) in
//! `core/model-api/src/reference/linked-designs.md`, "Library designs of several parts".
//!
//! ```json
//! "parts": [{"id": "shell", "name": "Shell", "bodies": ["Shell"]},
//!           {"id": "lid", "name": "Lid", "bodies": ["Lid"], "mounts": ["hinge"]}]
//! ```
//!
//! A part names the design's bodies that make it by the names the design
//! gives them, and optionally the mount frames that are its own wherever
//! they lie; a frame it does not name is the part's whose body it lies on.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::build::valid_frame_name;
use super::manifest::{DesignPart, ManifestComponent, Problems, valid_id};

/// The parts a `library_add` command gives (`parts`), else None; refused
/// when they cannot be read.
pub fn command_parts(command: &Value) -> Result<Option<Vec<DesignPart>>, String> {
    match command.get("parts").filter(|p| !p.is_null()) {
        Some(given) => serde_json::from_value::<Vec<DesignPart>>(given.clone())
            .map(Some)
            .map_err(|e| format!("the parts cannot be read: {e}")),
        None => Ok(None),
    }
}

/// What is wrong with a component's `parts` by themselves (the design
/// they name is checked with the folder, [`check_design`]): each part has
/// an id used once, a name and bodies; a body and a frame are in one part
/// only; a BUILD component has none.
pub fn check_component(component: &ManifestComponent, label: &str, out: &mut Problems) {
    if component.parts.is_empty() {
        return;
    }
    if component.build.is_some() {
        out.error(format!(
            "{label}: a Build component is placed whole; it has no parts"
        ));
    }
    let mut ids = BTreeSet::new();
    let mut bodies: BTreeMap<&str, &str> = BTreeMap::new();
    let mut frames: BTreeMap<&str, &str> = BTreeMap::new();
    for (i, part) in component.parts.iter().enumerate() {
        let id = part.id.as_str();
        if !valid_id(id) {
            out.error(format!(
                "{label}: parts[{i}]: {id} is no part id (2 to 64 of a-z, 0-9 and -)"
            ));
        } else if !ids.insert(id) {
            out.error(format!("{label}: the part {id} is listed twice"));
        }
        if part.name.trim().is_empty() {
            out.error(format!("{label}: the part {id} has no name"));
        }
        if part.bodies.is_empty() {
            out.error(format!("{label}: the part {id} names no bodies"));
        }
        for body in &part.bodies {
            if body.trim().is_empty() {
                out.error(format!(
                    "{label}: the part {id} names a body without a name"
                ));
                continue;
            }
            match bodies.insert(body.as_str(), id) {
                Some(other) if other == id => {
                    out.error(format!(
                        "{label}: the part {id} names the body {body} twice"
                    ));
                }
                Some(other) => out.error(format!(
                    "{label}: the body {body} is in the parts {other} and {id}"
                )),
                None => {}
            }
        }
        for frame in &part.mounts {
            if !valid_frame_name(frame) {
                out.error(format!(
                    "{label}: the part {id}: mount frame “{frame}” is no frame name (letters, \
                     digits, _ - + .)"
                ));
                continue;
            }
            match frames.insert(frame.as_str(), id) {
                Some(other) if other == id => {
                    out.error(format!(
                        "{label}: the part {id} names the mount frame {frame} twice"
                    ));
                }
                Some(other) => out.error(format!(
                    "{label}: the mount frame {frame} is in the parts {other} and {id}"
                )),
                None => {}
            }
        }
    }
    if component.parts.len() == 1 {
        out.warn(format!(
            "{label}: it has one part only; a design inserted whole needs no parts"
        ));
    }
}

/// What is wrong with the design a component's `parts` names (its file's
/// JSON): every body a part names is a body the design names, every frame
/// a part names is a mount frame of the design; a shown body of the design
/// in no part is a warning (it is left out when the parts are inserted).
pub fn check_design(
    component: &ManifestComponent,
    label: &str,
    design: &Value,
    out: &mut Problems,
) {
    if component.parts.is_empty() {
        return;
    }
    let path = &component.path;
    let listed: Vec<&Value> = design
        .get("bodies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    let named: BTreeSet<&str> = listed
        .iter()
        .filter_map(|b| b.get("name").and_then(Value::as_str))
        .collect();
    let mut used = BTreeSet::new();
    for part in &component.parts {
        for body in &part.bodies {
            if named.contains(body.as_str()) {
                used.insert(body.as_str());
            } else {
                out.error(format!(
                    "{label}: {path}: the part {} names the body {body}, which the design does \
                     not name; give the body that name in the design",
                    part.id
                ));
            }
        }
    }
    for body in &listed {
        let Some(name) = body.get("name").and_then(Value::as_str) else {
            continue;
        };
        let hidden = body.get("visible").and_then(Value::as_bool) == Some(false);
        if !hidden && !used.contains(name) {
            out.warn(format!(
                "{label}: {path}: the body {name} is in no part; the parts are inserted without it"
            ));
        }
    }
    let frames: BTreeSet<String> = super::mounts::design_mounts(design)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    for part in &component.parts {
        for frame in &part.mounts {
            if !frames.contains(frame) {
                out.error(format!(
                    "{label}: {path}: the part {} names the mount frame {frame}, which the design \
                     does not have",
                    part.id
                ));
            }
        }
    }
}

/// A mount frame of a design and the body it lies on, by the names the
/// design gives them: what says which part of a design of several parts
/// the frame is ([`part_frames`]). A library's index keeps them
/// (mitcad#6102, [`super::index`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignFrame {
    pub name: String,
    /// None for a frame on no body (a fixed plane, a datum) or on one the
    /// design does not name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

/// The mount frames of a design (its file's JSON) in its order, each with
/// the body its joint origin lies on (a face, an edge, a vertex or the
/// body). Read from the design as saved: a body that only some options
/// make is not counted.
pub fn design_frames(design: &Value) -> Vec<DesignFrame> {
    let names: BTreeMap<&str, &str> = design
        .get("bodies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| Some((b.get("uid")?.as_str()?, b.get("name")?.as_str()?)))
        .collect();
    super::mounts::design_mount_features(design)
        .into_iter()
        .map(|(name, _, feature)| DesignFrame {
            name,
            body: feature
                .get("geometry")
                .and_then(|g| g.get("body"))
                .and_then(Value::as_str)
                .and_then(|uid| names.get(uid))
                .map(|body| (*body).to_owned()),
        })
        .collect()
}

/// Each part's own mount frames in the design (its `frames`), by name in
/// the design's order, as an insert gives them to the part's component
/// (mitcad#2947; the model's `design_parts::frame_parts`): the frames the
/// part's `mounts` names, then the frames on one of its bodies; a frame on
/// no part's body is the first part's. Insert from Library offers these
/// frames when one part is inserted alone.
pub fn part_frames(parts: &[DesignPart], frames: &[DesignFrame]) -> Vec<Vec<String>> {
    let mut out = vec![Vec::new(); parts.len()];
    if parts.is_empty() {
        return out;
    }
    for frame in frames {
        let named = parts.iter().position(|p| p.mounts.contains(&frame.name));
        let on = frame
            .body
            .as_ref()
            .and_then(|body| parts.iter().position(|p| p.bodies.contains(body)));
        out[named.or(on).unwrap_or(0)].push(frame.name.clone());
    }
    out
}

/// The component's `parts` as `library_show` gives them: as the manifest
/// has them, each with its own mount frames (`frames`, [`part_frames`])
/// when the design's are known.
pub fn parts_json(parts: &[DesignPart], frames: Option<&[DesignFrame]>) -> Value {
    let frames = frames.map(|f| part_frames(parts, f));
    Value::Array(
        parts
            .iter()
            .enumerate()
            .map(|(k, part)| {
                let mut entry = serde_json::to_value(part).unwrap_or(Value::Null);
                if let Some(frames) = &frames {
                    entry["frames"] = serde_json::json!(frames[k]);
                }
                entry
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn part(id: &str, bodies: &[&str], mounts: &[&str]) -> DesignPart {
        DesignPart {
            id: id.to_owned(),
            name: id.to_owned(),
            bodies: bodies.iter().map(|b| (*b).to_owned()).collect(),
            mounts: mounts.iter().map(|m| (*m).to_owned()).collect(),
        }
    }

    #[test]
    fn each_part_has_the_frames_on_its_bodies_and_those_it_names() {
        // Shell (F2.b0) and Lid (F4.b0); foot on a fixed plane, hinge on
        // the lid's face, rim on the shell's edge, handle on a fixed plane
        // that the lid names, a suppressed frame on the lid.
        let design = json!({
            "bodies": [{"uid": "F2.b0", "name": "Shell"}, {"uid": "F4.b0", "name": "Lid"}],
            "features": [
                {"type": "extrude", "uid": "F2"},
                {"type": "joint_origin", "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1]},
                 "mount": {"name": "foot", "kind": "face"}},
                {"type": "joint_origin", "geometry": {"body": "F4.b0", "face": "F4:end"},
                 "mount": {"name": "hinge", "kind": "face"}},
                {"type": "joint_origin", "geometry": {"body": "F2.b0", "edge": "E{F2:end|F2:side}"},
                 "name": "mount:rim"},
                {"type": "joint_origin", "geometry": {"origin": [0, 15, 5], "normal": [-1, 0, 0]},
                 "mount": {"name": "handle", "kind": "face"}},
                {"type": "joint_origin", "geometry": {"body": "F4.b0"}, "suppressed": true,
                 "mount": {"name": "spare", "kind": "face"}}
            ]
        });
        let parts = [
            part("shell", &["Shell"], &[]),
            part("lid", &["Lid"], &["handle"]),
        ];
        let frames = design_frames(&design);
        assert_eq!(
            part_frames(&parts, &frames),
            vec![
                vec!["foot".to_owned(), "rim".to_owned()],
                vec!["hinge".to_owned(), "handle".to_owned()]
            ]
        );
        let shown = parts_json(&parts, Some(&frames));
        assert_eq!(shown[0]["id"], "shell");
        assert_eq!(shown[0]["frames"], json!(["foot", "rim"]));
        assert_eq!(shown[1]["mounts"], json!(["handle"]));
        assert_eq!(shown[1]["frames"], json!(["hinge", "handle"]));
        // Without the design, as the manifest has them.
        assert_eq!(parts_json(&parts, None)[1].get("frames"), None);
        // No parts: nothing.
        assert!(part_frames(&[], &frames).is_empty());
    }
}
