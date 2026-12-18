// SPDX-License-Identifier: MIT
//! A casework's hinges and drawer slides (mitcad#2604, step 3;
//! `reference/build.md`, "Casework's hinges and drawer slides"): library parts
//! placed by their mount frames.
//!
//! Each place is a joint origin of the casework's own: on a construction
//! point where three planes meet (the origin planes, or hidden planes
//! offset from them by expressions of the casework's parameters), its axes
//! fixed by a frame override. So the places follow the casework's sizes.
//! The part (`add_casework`'s `hinges` or `slides`: `insert_component`'s
//! `library`) is inserted with `mount` onto each, by its first mount frame:
//! its joint keeps it there when the casework changes.
//!
//! A hinge's frame is the cup's centre on the door's back, z into the door
//! and x along its arm towards the cabinet's side; a slide's is the
//! cabinet member's outer face at its front end, z towards the cabinet's
//! side and x along the slide to the back (the library's generic parts,
//! `tools/libraries/profiles/cabinet-hardware.json`). The places face them:
//! a mounted frame's z is opposite its target's, its x the target's.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::expression;
use crate::{ApiError, DocumentCrateOps};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

/// How far a hinge cup's centre is from the door's hinged edge (mm): a
/// 35 mm cup 5 mm in from the edge.
pub const HINGE_EDGE: f64 = 22.5;

/// How far the top and the bottom hinge are from the door's ends (mm).
pub const HINGE_END: f64 = 100.0;

/// The hinges a door of a height (mm) takes: two up to 900 mm, three up to
/// 1500 mm, four above.
pub fn hinge_count(tall: f64) -> u32 {
    if tall <= 900.0 {
        2
    } else if tall <= 1500.0 {
        3
    } else {
        4
    }
}

/// A door to hinge: its panel's name, the hinges' x (the cup's centre),
/// the way their arms point (towards the cabinet's side it hinges on), its
/// bottom and its height, each an expression of the casework's parameters.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DoorHinges {
    pub door: String,
    pub x: String,
    pub x_axis: [f64; 3],
    pub bottom: String,
    pub tall: String,
}

/// Where a part goes: its name, the frame's origin (x, y, z expressions;
/// "0" on an origin plane) and its z and x axes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Place {
    pub name: String,
    pub at: [String; 3],
    pub z_axis: [f64; 3],
    pub x_axis: [f64; 3],
}

/// A door's `count` hinges on its back (y = 0): the first `HINGE_END` above
/// its bottom, the last as far below its top, the others evenly between.
pub(crate) fn hinge_places(door: &DoorHinges, count: u32) -> Vec<Place> {
    (0..count)
        .map(|k| {
            let z = if k == 0 {
                format!("{} + {HINGE_END} mm", door.bottom)
            } else {
                format!(
                    "{} + {HINGE_END} mm + {k} * ({} - {} mm) / {}",
                    door.bottom,
                    door.tall,
                    2.0 * HINGE_END,
                    count.max(2) - 1
                )
            };
            Place {
                name: format!("{} Hinge {}", door.door, k + 1),
                at: [door.x.clone(), "0".to_owned(), z],
                // Out of the door's back, into the cabinet: the hinge's z
                // goes into the door.
                z_axis: [0.0, 1.0, 0.0],
                x_axis: door.x_axis,
            }
        })
        .collect()
}

/// A pair of slides at height `z` (an expression), their frames on the
/// planes `left` and `right` (x expressions) at the front (y = 0), facing
/// the sides they mount on; named `<name> Left Slide` and `… Right Slide`.
pub(crate) fn slide_pair(name: &str, left: String, right: String, z: String) -> [Place; 2] {
    [
        Place {
            name: format!("{name} Left Slide"),
            at: [left, "0".to_owned(), z.clone()],
            z_axis: [1.0, 0.0, 0.0],
            x_axis: [0.0, 1.0, 0.0],
        },
        Place {
            name: format!("{name} Right Slide"),
            at: [right, "0".to_owned(), z],
            z_axis: [-1.0, 0.0, 0.0],
            x_axis: [0.0, 1.0, 0.0],
        },
    ]
}

/// What `place` made: the features to hide (planes, points, frames) and
/// the parts (`{kind, place, frame, component, occurrence, name, joint}`).
pub(crate) struct Placed {
    pub hidden: Vec<String>,
    pub features: Vec<String>,
    pub parts: Vec<Value>,
}

/// Inserts `library` (a `hinge` or a `slide`) at each place: a joint origin
/// in `component` (None: the active one) on a construction point, and the
/// part by its first mount frame onto it, `occurrence` being the
/// casework's occurrence from the active component ("" when it is the
/// active one). A part that cannot be placed refuses the casework in
/// words.
pub(crate) fn place<K: Kernel>(
    doc: &mut Document<K>,
    component: Option<&str>,
    occurrence: &str,
    library: &Value,
    kind: &str,
    places: &[Place],
) -> Result<Placed, ApiError> {
    let mut made = Placed {
        hidden: Vec::new(),
        features: Vec::new(),
        parts: Vec::new(),
    };
    let add = |doc: &mut Document<K>, name: Option<&str>, def: Value| -> Result<String, ApiError> {
        let mut command = json!({"cmd": "add_feature", "def": def});
        if let Some(component) = component {
            command["component"] = json!(component);
        }
        if let Some(name) = name {
            command["name"] = json!(name);
        }
        super::answered(&doc.run_command(command)?, "uid")
    };
    // The planes by axis and offset, made once.
    let mut planes: BTreeMap<(usize, String), String> = BTreeMap::new();
    const ORIGIN_PLANES: [&str; 3] = ["yz", "xz", "xy"];
    for place in places {
        let mut through = Vec::with_capacity(3);
        for (axis, offset) in place.at.iter().enumerate() {
            if offset == "0" {
                through.push(ORIGIN_PLANES[axis].to_owned());
                continue;
            }
            let key = (axis, offset.clone());
            if let Some(uid) = planes.get(&key) {
                through.push(uid.clone());
                continue;
            }
            let uid = add(
                doc,
                None,
                json!({"type": "construction_plane", "definition": {"type": "offset",
                    "plane": ORIGIN_PLANES[axis], "distance": expression(offset)}}),
            )?;
            made.features.push(uid.clone());
            made.hidden.push(uid.clone());
            planes.insert(key, uid.clone());
            through.push(uid);
        }
        let point = add(
            doc,
            None,
            json!({"type": "construction_point", "definition": {"type": "three_planes",
                "plane1": through[0], "plane2": through[1], "plane3": through[2]}}),
        )?;
        made.features.push(point.clone());
        made.hidden.push(point.clone());
        let frame = add(
            doc,
            Some(&place.name),
            json!({"type": "joint_origin", "geometry": point,
                "frame_override": {"z_axis": place.z_axis, "x_axis": place.x_axis}}),
        )?;
        super::ensure_ok(doc, &frame, "a place of the casework's hardware")?;
        made.features.push(frame.clone());
        made.hidden.push(frame.clone());
        let inserted = doc
            .run_command(json!({"cmd": "insert_component", "library": library,
                "mount": {"at": {"occurrence": occurrence, "geometry": frame}}}))
            .map_err(|e| {
                ApiError(if kind == "hinge" {
                    format!("the casework's hinges could not be placed: {}", e.0)
                } else {
                    format!("the casework's slides could not be placed: {}", e.0)
                })
            })?;
        made.parts.push(json!({
            "kind": kind,
            "place": place.name,
            "frame": frame,
            "component": inserted["component"],
            "occurrence": inserted["occurrence"],
            "name": inserted["name"],
            "joint": inserted["joint"],
        }));
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_doors_hinges_are_spaced_from_its_ends() {
        assert_eq!(hinge_count(700.0), 2);
        assert_eq!(hinge_count(900.0), 2);
        assert_eq!(hinge_count(1200.0), 3);
        assert_eq!(hinge_count(1800.0), 4);
        let door = DoorHinges {
            door: "Door".into(),
            x: "C_DoorGap + 22.5 mm".into(),
            x_axis: [-1.0, 0.0, 0.0],
            bottom: "C_DoorGap".into(),
            tall: "C_Height - 2 * C_DoorGap".into(),
        };
        let places = hinge_places(&door, 3);
        assert_eq!(places.len(), 3);
        assert_eq!(places[0].name, "Door Hinge 1");
        assert_eq!(places[0].at[2], "C_DoorGap + 100 mm");
        assert_eq!(
            places[2].at[2],
            "C_DoorGap + 100 mm + 2 * (C_Height - 2 * C_DoorGap - 200 mm) / 2"
        );
        assert_eq!(places[1].at[1], "0");
        assert_eq!(places[1].z_axis, [0.0, 1.0, 0.0]);
        assert_eq!(places[1].x_axis, [-1.0, 0.0, 0.0]);
        let [left, right] = slide_pair("Drawer 1", "T".into(), "W - T".into(), "Z".into());
        assert_eq!(left.name, "Drawer 1 Left Slide");
        assert_eq!(left.z_axis, [1.0, 0.0, 0.0]);
        assert_eq!(right.z_axis, [-1.0, 0.0, 0.0]);
        assert_eq!(right.at, ["W - T".to_owned(), "0".into(), "Z".into()]);
    }
}
