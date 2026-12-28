// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 SolidCraft contributors
//
// Adapted from SolidCraft (https://github.com/tangency-labs/solidcraft, release
// v0.73.0, commit 7d8c105da5adc2a2b3b9598502f328e43cd2563a): the upgrade
// steps of the change files of `crates/doc/src/format/v64` to `v102`, a
// module each, named as its file.
// Changes: the steps return `Result<(), String>`; the limits are constants
// of this file; `construction-refs-by-id` tells an origin plane
// and a component's datum by this reader's own functions;
// `thread-series` reads the series from the designation's letters, not from
// SolidCraft's thread catalogue. README.md in this folder has each file's
// SHA-256 and the steps left out, which need SolidCraft's evaluated model.

//! SolidCraft's upgrade steps of formats 64 to 102 (mitcad#7141). Most mark
//! an older design's feature so that it keeps being built as it was; the
//! mark is what the import reads (`core/solidcraft/src/kinds.rs`).

/// The most features a design holds (`document.rs`, `MAX_FEATURES`).
const MAX_FEATURES: usize = 10_000;
/// The most welds a design holds (`weld.rs`, `MAX_WELDS`).
const MAX_WELDS: usize = 1_000;
/// The built-in steel rule (`sheet.rs`, `STEEL_RULE_NAME`).
const STEEL_RULE_NAME: &str = "Steel (mm)";

/// Format 64: an extrude with both a From Object and a To Object keeps
/// starting on a plane parallel to the sketch at the level of the From face
/// (`from_level`).
pub mod extrude_from_slanted_to_flat {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features {
            if feature.get("type").and_then(Value::as_str) != Some("extrude") {
                continue;
            }
            let Some(extent) = feature.get_mut("extent").and_then(Value::as_object_mut) else {
                continue;
            };
            let set = |key: &str| extent.get(key).is_some_and(|p| !p.is_null());
            if set("from") && set("to") {
                extent.insert("from_level".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 64: a midplane keeps its origin at the point its planes were picked
/// and the axes it had there (`old_frame`).
pub mod midplane_old_frame {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        mark(v);
        Ok(())
    }

    /// Mark every midplane in the design, wherever it is: a feature's plane, a plane another plane
    /// is built on, a plane in a canvas or a joint.
    fn mark(v: &mut Value) {
        match v {
            Value::Object(o) => {
                if is_midplane(o) {
                    o.insert("old_frame".into(), Value::Bool(true));
                }
                for (key, x) in o.iter_mut() {
                    // Another tool's data is kept as it is (#1015): a midplane in it is not ours.
                    if key != "metadata" {
                        mark(x);
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(mark),
            _ => {}
        }
    }

    /// A midplane reference: its type, and the two planes it is between.
    fn is_midplane(o: &serde_json::Map<String, Value>) -> bool {
        o.get("type").and_then(Value::as_str) == Some("midplane")
            && o.get("a").is_some()
            && o.get("b").is_some()
    }
}

/// Format 67: a hole at sketch points (not a Single hole) keeps the numbered
/// names of its faces (`legacy_face_roles`).
pub mod hole_point_face_roles {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features {
            if feature.get("type").and_then(Value::as_str) != Some("hole") {
                continue;
            }
            if let Some(points) = feature.get_mut("points").and_then(Value::as_object_mut)
                && !points
                    .get("single")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            {
                points.insert("legacy_face_roles".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 69: an equation curve keeps reading its trigonometry in radians
/// (`radians_trig`).
pub mod equation_curve_degrees {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let features = v.get_mut("features").and_then(Value::as_array_mut);
        for feature in features.into_iter().flatten() {
            if feature.get("type").and_then(Value::as_str) != Some("sketch") {
                continue;
            }
            let equations = feature
                .pointer_mut("/sketch/equations")
                .and_then(Value::as_array_mut);
            for equation in equations
                .into_iter()
                .flatten()
                .filter_map(Value::as_object_mut)
            {
                if equation.contains_key("curve") {
                    equation.insert("radians_trig".into(), Value::Bool(true));
                }
            }
        }
        Ok(())
    }
}

/// Format 70: a design that uses one of the three inch rules of the plastic
/// library, whose limits were in millimetres, gets that rule as its own with
/// the limits it had.
pub mod plastic_inch_rule_limits {
    use serde_json::{Map, Value, json};

    /// Each inch rule, with the maximum and minimum thickness it had before this change.
    const OLD_LIMITS: [(&str, &str, &str, &str); 3] = [
        ("ABS (0.1 in)", "ABS Plastic", "3.5 mm", "1.2 mm"),
        ("Nylon (PA6) (0.1 in)", "Nylon 6", "3 mm", "0.8 mm"),
        (
            "Polypropylene (PP) (0.1 in)",
            "Polypropylene",
            "3.8 mm",
            "0.8 mm",
        ),
    ];

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(plastic) = v.get_mut("plastic").and_then(Value::as_object_mut) else {
            return Ok(());
        };
        let used = used_rules(plastic);
        let own: Vec<String> = match plastic.get("rules").and_then(Value::as_array) {
            Some(rules) => rules
                .iter()
                .filter_map(|r| r.get("name").and_then(Value::as_str))
                .map(str::to_string)
                .collect(),
            None => Vec::new(),
        };
        let added: Vec<Value> = OLD_LIMITS
            .iter()
            .filter(|(name, ..)| used.iter().any(|u| u == name) && !own.iter().any(|o| o == name))
            .map(|&(name, material, max, min)| old_rule(name, material, max, min))
            .collect();
        if added.is_empty() {
            return Ok(());
        }
        match plastic.get_mut("rules").and_then(Value::as_array_mut) {
            Some(rules) => rules.extend(added),
            None => {
                plastic.insert("rules".into(), Value::Array(added));
            }
        }
        Ok(())
    }

    /// The names of the active rule and of the rules assigned to bodies.
    fn used_rules(plastic: &Map<String, Value>) -> Vec<String> {
        let active = plastic.get("active").and_then(Value::as_str);
        let assigned = plastic
            .get("assigned")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|a| a.values().filter_map(Value::as_str));
        active
            .into_iter()
            .chain(assigned)
            .map(str::to_string)
            .collect()
    }

    /// An inch rule as the library gave it before this change.
    fn old_rule(name: &str, material: &str, max: &str, min: &str) -> Value {
        json!({
            "name": name,
            "material": material,
            "thickness": "0.1 in",
            "nominal_radius": "0.5 * Thickness",
            "clearance": "0.004 in",
            "knife_edge": "0.04 in",
            "reveal_height": "0.02 in",
            "thickness_variation": "0.15 * Thickness",
            "draft": "2 deg",
            "max_thickness": max,
            "min_thickness": min,
            "min_draft": "0.5 deg",
        })
    }
}

/// Format 70: every feature keeps ordering the pieces it splits a body into
/// by their least face name (`least_face_piece_order`).
pub mod split_pieces_by_their_cut_faces {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features {
            if let Value::Object(o) = feature {
                o.insert("least_face_piece_order".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 75: a variable or spline fillet keeps rounding only its picked
/// edges (`tangent_chain: false`).
pub mod variable_fillet_tangent_chain {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if feature.get("type").and_then(Value::as_str) != Some("fillet") {
                continue;
            }
            let law = feature.pointer("/style/type").and_then(Value::as_str);
            if !matches!(law, Some("variable" | "spline")) {
                continue;
            }
            if let Some(o) = feature.as_object_mut() {
                o.insert("tangent_chain".into(), Value::Bool(false));
            }
        }
        Ok(())
    }
}

/// Format 76: an extrude From Object keeps starting on a plane parallel to
/// the sketch when the face is curved (`from_curved_level`).
pub mod extrude_from_curved_face {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features {
            if feature.get("type").and_then(Value::as_str) != Some("extrude") {
                continue;
            }
            let Some(extent) = feature.get_mut("extent").and_then(Value::as_object_mut) else {
                continue;
            };
            if extent.get("from").is_some_and(|p| !p.is_null()) {
                extent.insert("from_curved_level".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 76: a brush stroke's width in screen points becomes a diameter,
/// eight points a millimetre.
pub mod grease_pencil_physical_width {
    use serde_json::{Value, json};

    pub fn step(design: &mut Value) -> Result<(), String> {
        for feature in design
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            for wire in feature
                .pointer_mut("/sketch/wires")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                let Some(wire) = wire.as_object_mut() else {
                    continue;
                };
                let Some(width) = wire.remove("ink_width") else {
                    continue;
                };
                if wire.get("ink_diameter").is_none_or(Value::is_null)
                    && let Some(width) = width.as_f64()
                {
                    wire.insert("ink_diameter".into(), json!((width / 8.0).clamp(1e-9, 1e9)));
                }
            }
        }
        Ok(())
    }
}

/// Format 76: a feature with stored face names keeps finding them as they
/// were built then (`plain_face_names`).
pub mod plain_face_names {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let plain = feature
                .get("face_names")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty());
            if plain && let Some(o) = feature.as_object_mut() {
                o.insert("plain_face_names".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 76: a Through All extrude of a design before format 52 keeps the
/// side Direction names, whatever the sign of its saved distance
/// (`through_all_by_direction`).
pub mod through_all_side_by_direction {
    use serde_json::Value;

    /// The first format whose Through All took the side of a negative saved distance.
    const SIGNED_THROUGH_ALL: u32 = 52;

    pub fn step(v: &mut Value) -> Result<(), String> {
        // The file's own format is still in it: upgrades never rewrite `format`, and a file without
        // one is format 1.
        let version = match v.get("format").and_then(Value::as_str) {
            Some(format) => crate::version_of(format),
            None => Some(1),
        };
        if version.is_none_or(|n| n >= SIGNED_THROUGH_ALL) {
            return Ok(());
        }
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if feature.get("type").and_then(Value::as_str) != Some("extrude") {
                continue;
            }
            if let Some(extent) = feature.get_mut("extent").and_then(Value::as_object_mut)
                && extent.get("through_all").and_then(Value::as_bool) == Some(true)
                && extent.get("to").is_none_or(Value::is_null)
            {
                extent.insert("through_all_by_direction".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 77: an extrude that runs on along its To face's surface keeps the
/// face its pick was snapped to (`to_snapped_face`).
pub mod extend_to_face_edge_picks {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features {
            if feature.get("type").and_then(Value::as_str) != Some("extrude") {
                continue;
            }
            let Some(extent) = feature.get_mut("extent").and_then(Value::as_object_mut) else {
                continue;
            };
            if extent.get("extend_to_face").and_then(Value::as_bool) == Some(true)
                && extent.get("to").is_some_and(|p| !p.is_null())
            {
                extent.insert("to_snapped_face".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 77: an extrude's To and From picks keep being moved clear of their
/// face's edges (`pick_clamped`).
pub mod extrude_exact_object_pick {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features {
            if feature.get("type").and_then(Value::as_str) != Some("extrude") {
                continue;
            }
            let Some(extent) = feature.get_mut("extent").and_then(Value::as_object_mut) else {
                continue;
            };
            if ["to", "from", "to2"]
                .iter()
                .any(|k| extent.get(*k).is_some_and(|p| !p.is_null()))
            {
                extent.insert("pick_clamped".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 77: a sketch on a face named by its history, saved in format 75 or
/// 76, keeps the frame that takes its body's moves (`moved_frame`).
pub mod lineage_frame_moves {
    use serde_json::Value;

    /// The first format whose lineage frames took a body's in-place Moves (0.52.0, #8877).
    const MOVED_LINEAGE_FRAMES: u32 = 75;

    pub fn step(v: &mut Value) -> Result<(), String> {
        // The file's own format is still in it: upgrades never rewrite `format`, and a file without
        // one is format 1.
        let version = match v.get("format").and_then(Value::as_str) {
            Some(format) => crate::version_of(format),
            None => Some(1),
        };
        if version.is_none_or(|n| n < MOVED_LINEAGE_FRAMES) {
            return Ok(());
        }
        if let Some(features) = v.get_mut("features") {
            mark(features, 0);
        }
        Ok(())
    }

    /// Every face anchor under `v` (a sketch's plane, its base planes, a construction plane) whose
    /// face is named by its history.
    fn mark(v: &mut Value, depth: usize) {
        if depth > 64 {
            return;
        }
        match v {
            Value::Object(fields) => {
                if let Some(Value::Object(anchor)) = fields.get_mut("anchor")
                    && anchor
                        .get("target")
                        .and_then(|t| t.get("certificate"))
                        .and_then(|c| c.get("kind"))
                        .and_then(Value::as_str)
                        == Some("lineage")
                {
                    anchor.insert("moved_frame".into(), Value::Bool(true));
                }
                for (key, value) in fields.iter_mut() {
                    if key != "anchor" && key != "sketch" {
                        mark(value, depth + 1);
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| mark(item, depth + 1)),
            _ => {}
        }
    }
}

/// Format 77: a Scale keeps the thread records of the bodies it scales
/// (`keeps_thread_records`).
pub mod scale_drops_thread_records {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(features) = v.get_mut("features").and_then(Value::as_array_mut) else {
            return Ok(());
        };
        for feature in features {
            if feature.get("type").and_then(Value::as_str) == Some("scale")
                && let Some(kind) = feature.as_object_mut()
            {
                kind.insert("keeps_thread_records".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 78: a hole whose direction points away from its face keeps being
/// turned into the material (`mirror_outward`).
pub mod hole_keeps_explicit_direction {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features {
            if feature.get("type").and_then(Value::as_str) != Some("hole") {
                continue;
            }
            if let Some(object) = feature.as_object_mut() {
                object.insert("mirror_outward".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 80: a fillet that turned by itself (`turn: auto`) keeps sweeping
/// its turns (`swept`).
pub mod fillet_auto_mitres_first {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if feature.get("type").and_then(Value::as_str) != Some("fillet") {
                continue;
            }
            if let Some(turn) = feature
                .get_mut("turn")
                .filter(|t| t.as_str() == Some("auto"))
            {
                *turn = Value::from("swept");
            }
        }
        Ok(())
    }
}

/// Format 81: a Split Face by a sketch keeps cutting along the lines its
/// curves were drawn with (`drawn_polylines`).
pub mod split_face_exact_curves {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if feature.get("type").and_then(Value::as_str) != Some("split_face")
                || feature.get("sketch").is_none_or(Value::is_null)
            {
                continue;
            }
            let loops = feature
                .get("loops")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let wires = feature
                .get("wires")
                .and_then(Value::as_array)
                .is_some_and(|w| !w.is_empty());
            if !loops
                && !wires
                && let Some(f) = feature.as_object_mut()
            {
                f.insert("drawn_polylines".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 81: a surface loft with an end above G0 keeps the ends it was built
/// with (`sampled_ends`).
pub mod surface_loft_square_ends {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        if features.len() > super::MAX_FEATURES {
            return Err("document too large".to_owned());
        }
        for feature in features.iter_mut() {
            if feature.get("type").and_then(Value::as_str) != Some("surface_loft") {
                continue;
            }
            let above_g0 = feature
                .get("continuity")
                .and_then(Value::as_array)
                .is_some_and(|ends| {
                    ends.iter()
                        .any(|g| g.as_str().is_some_and(|g| !g.eq_ignore_ascii_case("g0")))
                });
            if above_g0 && let Some(f) = feature.as_object_mut() {
                f.insert("sampled_ends".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 82: a seam weld that asked for a nugget it was never drawn with
/// keeps its marks (`spot_look: marks`).
pub mod seam_weld_nugget {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(welds)) = v.get_mut("welds") else {
            return Ok(());
        };
        if welds.len() > super::MAX_WELDS {
            return Err("too many welds".to_owned());
        }
        for settings in welds.iter_mut().filter_map(|w| w.get_mut("settings")) {
            let seam = settings.get("weld_type").and_then(Value::as_str) == Some("seam");
            let nugget = matches!(
                settings.get("spot_look").and_then(Value::as_str),
                Some("ball" | "marks_ball")
            );
            if seam
                && nugget
                && let Some(s) = settings.as_object_mut()
            {
                s.insert("spot_look".into(), Value::String("marks".into()));
            }
        }
        Ok(())
    }
}

/// Format 83: an edge weld's `w`, which was saved and never read, is dropped.
pub mod edge_weld_width {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for weld in v
            .get_mut("welds")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let Some(settings) = weld.get_mut("settings") else {
                continue;
            };
            if settings.get("weld_type").and_then(Value::as_str) != Some("edge") {
                continue;
            }
            if let Some(size) = settings.get_mut("size").and_then(Value::as_object_mut) {
                size.remove("w");
            }
        }
        Ok(())
    }
}

/// Format 84: a profile pick by curves keeps its `sides` only where they name
/// exactly the curves of its loops.
pub mod curve_pick_sides_match_loops {
    use std::collections::BTreeSet;

    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        // every `profiles` in the features, a feature's or a section's alike, without recursion; a
        // linked part's importer options are the plugin's own and are kept as they are
        let Some(features) = v.get_mut("features") else {
            return Ok(());
        };
        let mut stack = vec![features];
        while let Some(node) = stack.pop() {
            match node {
                Value::Object(map) => {
                    for (key, value) in map.iter_mut() {
                        match key.as_str() {
                            "importer" => {}
                            "profiles" => {
                                mend(value);
                                stack.push(value);
                            }
                            _ => stack.push(value),
                        }
                    }
                }
                Value::Array(items) => stack.extend(items.iter_mut()),
                _ => {}
            }
        }
        Ok(())
    }

    /// A curve pick's `sides`, mended as [`kept_sides`] says; anything else is left as it is.
    fn mend(pick: &mut Value) {
        let Some(map) = pick.as_object_mut() else {
            return;
        };
        if map.get("type").and_then(Value::as_str) != Some("curves") {
            return;
        }
        match kept_sides(map.get("loops"), map.get("sides")) {
            Kept::All => {}
            Kept::None => {
                map.remove("sides");
            }
            Kept::Some(sides) => {
                map.insert("sides".into(), Value::Array(sides));
            }
        }
    }

    /// What a curve pick keeps of its `sides`.
    enum Kept {
        /// Every entry as it is (or no `sides`, or a shape the validator judges).
        All,
        /// No entry: `sides` goes.
        None,
        /// These entries, the ones that do not match emptied.
        Some(Vec<Value>),
    }

    fn kept_sides(loops: Option<&Value>, sides: Option<&Value>) -> Kept {
        let (Some(loops), Some(sides)) = (
            loops.and_then(Value::as_array),
            sides.and_then(Value::as_array),
        ) else {
            return Kept::All;
        };
        // a loop of anything but curve ids, or an entry of anything but `{curve, side}` sides, is
        // left for the validator to refuse
        let Some(loops) = loops.iter().map(curve_ids).collect::<Option<Vec<_>>>() else {
            return Kept::All;
        };
        let Some(named) = sides.iter().map(sided_curves).collect::<Option<Vec<_>>>() else {
            return Kept::All;
        };
        if named.len() != loops.len() {
            return Kept::None;
        }
        let mut changed = false;
        let mut kept = Vec::with_capacity(sides.len());
        for ((entry, named), curves) in sides.iter().zip(&named).zip(&loops) {
            if named.is_empty() || named == curves {
                kept.push(entry.clone());
            } else {
                changed = true;
                kept.push(Value::Array(Vec::new()));
            }
        }
        if kept
            .iter()
            .all(|entry| entry.as_array().is_some_and(Vec::is_empty))
        {
            Kept::None
        } else if changed {
            Kept::Some(kept)
        } else {
            Kept::All
        }
    }

    /// A loop's curve ids, or `None` where it is not a list of them.
    fn curve_ids(loop_: &Value) -> Option<BTreeSet<&str>> {
        loop_.as_array()?.iter().map(Value::as_str).collect()
    }

    /// The curves a sides entry names, or `None` where it is not a list of sides as they are
    /// written: exactly a `curve` id and a `side` this format knows.
    fn sided_curves(entry: &Value) -> Option<BTreeSet<&str>> {
        const SIDES: [&str; 5] = ["inside", "outside", "left", "right", "both"];
        entry
            .as_array()?
            .iter()
            .map(|side| {
                let side = side.as_object()?;
                let known = side.len() == 2
                    && side
                        .get("side")
                        .and_then(Value::as_str)
                        .is_some_and(|s| SIDES.contains(&s));
                known
                    .then(|| side.get("curve").and_then(Value::as_str))
                    .flatten()
            })
            .collect()
    }
}

/// Format 85: construction axes, points and planes, and the members of a
/// frame trim, are referred to by feature id instead of by name; a name that
/// finds nothing gets an id no feature has.
pub mod construction_refs_by_id {
    use std::collections::{HashMap, HashSet};

    use serde_json::{Map, Value};

    /// Maximum JSON recursion depth.
    const MAX_DEPTH: usize = 128;

    /// The feature types a construction reference names.
    const CONSTRUCTION: [&str; 3] = [
        "construction_axis",
        "construction_point",
        "construction_plane",
    ];

    struct Index {
        ids: HashSet<u64>,
        /// The first construction feature of each exact name, in timeline order: the first not
        /// suppressed, which the rebuild evaluated, else the first.
        construction: HashMap<String, u64>,
        /// The same, among the construction features of one component.
        construction_in: HashMap<(u64, String), u64>,
        /// Each occurrence's component.
        occurrence_component: HashMap<u64, u64>,
        /// The first feature of each name, any letter case.
        by_ascii_lower: HashMap<String, u64>,
        /// Ids given to names that found nothing, with the next one to give.
        dangling: HashMap<String, u64>,
        next_id: u64,
    }

    impl Index {
        fn build(features: &[Value], occurrences: &[Value], next_id: u64) -> Self {
            let mut index = Index {
                ids: HashSet::with_capacity(features.len()),
                construction: HashMap::new(),
                construction_in: HashMap::new(),
                occurrence_component: occurrences
                    .iter()
                    .filter_map(|o| {
                        Some((
                            o.get("id")?.as_u64()?,
                            o.get("component").and_then(Value::as_u64).unwrap_or(0),
                        ))
                    })
                    .collect(),
                by_ascii_lower: HashMap::with_capacity(features.len()),
                dangling: HashMap::new(),
                next_id,
            };
            for f in features {
                let Some(o) = f.as_object() else { continue };
                let (Some(id), Some(name)) = (
                    o.get("id").and_then(Value::as_u64),
                    o.get("name").and_then(Value::as_str),
                ) else {
                    continue;
                };
                index.ids.insert(id);
                index.next_id = index.next_id.max(id.saturating_add(1));
                index
                    .by_ascii_lower
                    .entry(name.to_ascii_lowercase())
                    .or_insert(id);
            }
            // Those the rebuild evaluated first, then the suppressed ones where no other has the name.
            for suppressed in [false, true] {
                for o in features.iter().filter_map(Value::as_object) {
                    let (Some(id), Some(name)) = (
                        o.get("id").and_then(Value::as_u64),
                        o.get("name").and_then(Value::as_str),
                    ) else {
                        continue;
                    };
                    if !o
                        .get("type")
                        .and_then(Value::as_str)
                        .is_some_and(|t| CONSTRUCTION.contains(&t))
                        || o.get("suppressed")
                            .and_then(Value::as_bool)
                            .unwrap_or(false)
                            != suppressed
                    {
                        continue;
                    }
                    let component = o.get("component").and_then(Value::as_u64).unwrap_or(0);
                    index.construction.entry(name.to_string()).or_insert(id);
                    index
                        .construction_in
                        .entry((component, name.to_string()))
                        .or_insert(id);
                }
            }
            index
        }

        /// The component a joint side's geometry belongs to: its part's occurrence's, the root's for
        /// occurrence 0. `None` for an occurrence the design does not have.
        fn side_component(&self, o: &Map<String, Value>) -> Option<u64> {
            let occurrence = o.get("occurrence")?.as_u64()?;
            let part = o
                .get("inside")
                .and_then(Value::as_array)
                .and_then(|a| a.last())
                .and_then(Value::as_u64)
                .unwrap_or(occurrence);
            if part == 0 {
                Some(0)
            } else {
                self.occurrence_component.get(&part).copied()
            }
        }

        /// A name that found nothing: one id no feature has per name, its name kept for errors.
        fn dangling(&mut self, name: &str) -> u64 {
            if let Some(id) = self.dangling.get(name) {
                return *id;
            }
            let id = self.next_id.max(1);
            self.next_id = id.saturating_add(1);
            self.dangling.insert(name.to_string(), id);
            id
        }

        /// A construction axis, point or plane by its exact name, as the rebuild found it: in
        /// `component` when one is given (a joint side's).
        fn construction(&mut self, name: &str, component: Option<u64>) -> u64 {
            let found = match component {
                Some(c) => self.construction_in.get(&(c, name.to_string())),
                None => self.construction.get(name),
            };
            match found {
                Some(id) => *id,
                None => self.dangling(name),
            }
        }

        /// `Document::find_feature`: an id written as a number, then a name in any letter case.
        fn find_feature(&mut self, name: &str) -> u64 {
            if let Ok(id) = name.parse::<u64>()
                && self.ids.contains(&id)
            {
                return id;
            }
            match self.by_ascii_lower.get(&name.to_ascii_lowercase()) {
                Some(id) => *id,
                None => self.dangling(name),
            }
        }
    }

    fn depth_error() -> String {
        "damaged design: nested too deeply".to_owned()
    }

    /// The world planes, by name.
    fn is_origin_plane(name: &str) -> bool {
        matches!(name.to_ascii_uppercase().as_str(), "XY" | "XZ" | "YZ")
    }

    fn is_origin_axis(name: &str) -> bool {
        matches!(name.to_ascii_uppercase().as_str(), "X" | "Y" | "Z")
    }

    /// An object's `name`, when it is a string.
    fn name_of(o: &Map<String, Value>) -> Option<String> {
        text(o, "name")
    }

    /// An object's `key`, when it is a string.
    fn text(o: &Map<String, Value>, key: &str) -> Option<String> {
        o.get(key).and_then(Value::as_str).map(str::to_string)
    }

    /// Replace `o`'s `name` with `feature`, the id.
    fn to_id(o: &mut Map<String, Value>, id: u64) {
        o.remove("name");
        o.insert("feature".into(), Value::from(id));
    }

    /// A sketch link's source (`LinkSource`): a construction point, axis or plane by name becomes
    /// one by id. Origin axes and planes and a component origin's datum keys stay names.
    fn link_source(v: &mut Value, index: &mut Index, depth: usize) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err(depth_error());
        }
        let Value::Object(o) = v else { return Ok(()) };
        let kind = o
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        match (kind.as_str(), name_of(o)) {
            ("construction_point", Some(name)) => to_id(o, index.construction(&name, None)),
            ("axis", Some(name))
                if !is_origin_axis(&name) && crate::kinds::datum_key(&name).is_none() =>
            {
                let id = index.construction(&name, None);
                to_id(o, id);
                o.insert("type".into(), Value::from("construction_axis"));
            }
            // The rebuild found a projected plane as `find_feature` does (#1134).
            ("plane", Some(name))
                if !is_origin_plane(&name) && crate::kinds::datum_key(&name).is_none() =>
            {
                let id = index.find_feature(&name);
                to_id(o, id);
                o.insert("type".into(), Value::from("construction_plane"));
            }
            _ => {
                for key in ["a", "b", "from"] {
                    if let Some(x) = o.get_mut(key) {
                        link_source(x, index, depth + 1)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Every reference in `v`. `trim` says `v` is inside a frame trim feature, whose members are
    /// `{feature, line}` objects naming a Frame Member.
    /// `component` is the component of the joint side `v` is in, if it is in one.
    fn rewrite(
        v: &mut Value,
        index: &mut Index,
        trim: bool,
        component: Option<u64>,
        depth: usize,
    ) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err(depth_error());
        }
        match v {
            Value::Object(o) => {
                let kind = o
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                // A joint side: the rebuild found its construction axis in the side's component.
                let component = if o.contains_key("snap") && o.contains_key("occurrence") {
                    index.side_component(o)
                } else {
                    component
                };
                // A construction axis or point picked to build from (`GeoRef`), a revolve's or coil's
                // construction axis (`AxisRef`), a joint's (`AxisTarget`).
                if matches!(kind.as_str(), "axis" | "construct_point" | "construction")
                    && let Some(name) = name_of(o)
                {
                    let id = index.construction(&name, component);
                    to_id(o, id);
                    return Ok(());
                }
                // A joint on a construction axis named in the shorthand (`Snap::Axis`).
                if let Some(name) = text(o, "axis").filter(|n| kind == "axis" && !is_origin_axis(n))
                {
                    let id = index.construction(&name, component);
                    o.insert(
                        "axis".into(),
                        serde_json::json!({"type": "construction", "feature": id}),
                    );
                }
                // A circular pattern's construction axis.
                if let Some(name) = text(o, "axis_feature") {
                    let id = index.construction(&name, component);
                    o.insert("axis_feature".into(), Value::from(id));
                }
                // A frame trim member.
                if let Some(name) = text(o, "feature")
                    .filter(|_| trim && o.len() == 2 && o.get("line").is_some_and(Value::is_string))
                {
                    let id = index.find_feature(&name);
                    o.insert("feature".into(), Value::from(id));
                    return Ok(());
                }
                for (key, x) in o.iter_mut() {
                    if key == "source" && x.get("type").is_some() {
                        link_source(x, index, depth + 1)?;
                    } else if key != "metadata" {
                        // Metadata is kept exactly as saved, whatever it holds.
                        rewrite(x, index, trim, component, depth + 1)?;
                    }
                }
            }
            Value::Array(a) => {
                for x in a.iter_mut() {
                    rewrite(x, index, trim, component, depth + 1)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn step(v: &mut Value) -> Result<(), String> {
        let features = v
            .get("features")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        if features.len() > super::MAX_FEATURES {
            return Err("document too large".to_owned());
        }
        let next_id = v.get("next_id").and_then(Value::as_u64).unwrap_or(1);
        let occurrences = v
            .get("occurrences")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let mut index = Index::build(features, occurrences, next_id);
        if let Some(Value::Array(features)) = v.get_mut("features") {
            for f in features.iter_mut() {
                let trim = f.get("type").and_then(Value::as_str) == Some("frame_trim");
                // The feature's own `type` and `name` are not a reference: only what it holds.
                if let Value::Object(o) = f {
                    for (key, x) in o.iter_mut() {
                        if !matches!(key.as_str(), "type" | "name" | "id" | "metadata") {
                            rewrite(x, &mut index, trim, None, 0)?;
                        }
                    }
                }
            }
        }
        // References outside the features: the assembly's joints, contacts, motion studies and
        // mirrors, and a canvas's plane. Nothing else a design saves holds one: named selections,
        // links, metadata and the rest are kept exactly as saved, though a pick there can look like
        // a reference.
        for key in ["assembly", "canvases"] {
            if let Some(x) = v.get_mut(key) {
                rewrite(x, &mut index, false, None, 0)?;
            }
        }
        if !index.dangling.is_empty()
            && let Some(o) = v.as_object_mut()
        {
            let names = o
                .entry("deleted_feature_names")
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(names) = names {
                for (name, id) in &index.dangling {
                    names.insert(id.to_string(), Value::from(name.clone()));
                }
            }
            o.insert("next_id".into(), Value::from(index.next_id));
        }
        Ok(())
    }
}

/// Format 85: an extrude's To or From that is a construction plane or point
/// loses the face name stored for it.
pub mod extrude_reference_points_name_no_face {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if !matches!(
                feature.get("type").and_then(Value::as_str),
                Some("extrude" | "surface_extrude")
            ) {
                continue;
            }
            let Some(extent) = feature.get("extent") else {
                continue;
            };
            let has = |key: &str| extent.get(key).is_some_and(|x| !x.is_null());
            let (to, from) = (has("to"), has("from"));
            // The slots of the face names, in their order: To, then From.
            let mut gone = Vec::new();
            if to && has("to_ref") {
                gone.push(0);
            }
            if from && has("from_ref") {
                gone.push(usize::from(to));
            }
            let Some(names) = feature.get_mut("face_names").and_then(Value::as_array_mut) else {
                continue;
            };
            for i in gone.into_iter().rev() {
                if i < names.len() {
                    names.remove(i);
                }
            }
        }
        Ok(())
    }
}

/// Format 85: a hole's modelled thread keeps its flanks in half turns
/// (`half_turn_flanks`).
pub mod tapped_continuous_flanks {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for f in features.iter_mut().filter_map(Value::as_object_mut) {
            let tapped = f.get("thread").and_then(Value::as_str).is_some();
            if f.get("type").and_then(Value::as_str) == Some("hole")
                && tapped
                && f.get("modeled").and_then(Value::as_bool) == Some(true)
            {
                f.insert("half_turn_flanks".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 87: an inserted file's mark `inserted` becomes the id of the
/// component it made (`made_component`).
pub mod import_made_component {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features {
            let Some(object) = feature.as_object_mut() else {
                continue;
            };
            let Some(marked) = object.remove("inserted") else {
                continue;
            };
            let component = object
                .get("component")
                .and_then(Value::as_u64)
                .filter(|c| *c != 0);
            if let (Value::Bool(true), Some(component)) = (marked, component) {
                object.insert("made_component".into(), Value::from(component));
            }
        }
        Ok(())
    }
}

/// Format 89: a sheet metal feature that names the built-in steel rule in a
/// design with rules of its own names the design's first rule, which it was
/// built with.
pub mod sheet_steel_rule_by_name {
    use serde_json::Value;

    use super::STEEL_RULE_NAME;

    /// The sheet metal features that keep a rule name.
    const RULED: [&str; 5] = [
        "sheet_base",
        "sheet_contour",
        "sheet_convert",
        "sheet_surface_convert",
        "sheet_recognize",
    ];

    pub fn step(v: &mut Value) -> Result<(), String> {
        let names: Vec<&str> = v
            .pointer("/sheet/rules")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|r| r.get("name").and_then(Value::as_str))
            .collect();
        // With no rules of its own, or with one named as the steel rule, the steel name always found
        // what it names.
        let Some(first) = names.first().map(|n| n.to_string()) else {
            return Ok(());
        };
        if names.contains(&STEEL_RULE_NAME) {
            return Ok(());
        }
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let ruled = feature
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|t| RULED.contains(&t));
            if ruled && feature.get("rule").and_then(Value::as_str) == Some(STEEL_RULE_NAME) {
                feature["rule"] = Value::String(first.clone());
            }
        }
        if let Some(sheet) = v.get_mut("sheet").and_then(Value::as_object_mut)
            && sheet.get("active").and_then(Value::as_str) == Some(STEEL_RULE_NAME)
        {
            sheet.remove("active");
        }
        Ok(())
    }
}

/// Format 90: a flipped Align onto a plane or a frame keeps moving without
/// turning (`flip_moves_only`).
pub mod align_flip_against_plane_or_frame {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features.iter_mut().filter_map(Value::as_object_mut) {
            let set = |key: &str| feature.get(key).is_some_and(|x| !x.is_null());
            let held = ["from_plane", "to_plane", "from_frame", "to_frame"]
                .iter()
                .any(|k| set(k));
            if feature.get("type").and_then(Value::as_str) == Some("align")
                && feature.get("flip") == Some(&Value::Bool(true))
                && held
            {
                feature.insert("flip_moves_only".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 91: a face projection of a sketch attached to that face takes the
/// face's certified name.
pub mod anchored_auto_projection_names {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if feature.get("type").and_then(Value::as_str) != Some("sketch") {
                continue;
            }
            let Some(target) = feature.pointer("/plane/anchor/target") else {
                continue;
            };
            // Only a certified attachment can supply the exact name; an ordinary old face name
            // must retain its legacy lookup semantics.
            if !target.get("certificate").is_some_and(Value::is_object) {
                continue;
            }
            let (Some(name), Some(body)) = (
                target.get("name").and_then(Value::as_str),
                target.get("body").and_then(Value::as_str),
            ) else {
                continue;
            };
            let (name, body) = (name.to_owned(), body.to_owned());
            for link in feature
                .pointer_mut("/sketch/links")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if link.get("auto_face").and_then(Value::as_bool) == Some(true)
                    && link.pointer("/source/type").and_then(Value::as_str) == Some("face")
                    && link.pointer("/source/body").and_then(Value::as_str) == Some(body.as_str())
                    && link
                        .get("face_name")
                        .and_then(Value::as_str)
                        .and_then(|s| s.strip_prefix('?'))
                        == Some(name.as_str())
                {
                    link["face_name"] = Value::String(name.clone());
                }
            }
        }
        Ok(())
    }
}

/// Format 91: a hole's modelled thread keeps being drilled at the hole's
/// diameter first (`drilled_then_sized`).
pub mod hole_tapped_drilled_at_size {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for f in features.iter_mut().filter_map(Value::as_object_mut) {
            let tapped = f.get("thread").and_then(Value::as_str).is_some();
            if f.get("type").and_then(Value::as_str) == Some("hole")
                && tapped
                && f.get("modeled").and_then(Value::as_bool) == Some(true)
            {
                f.insert("drilled_then_sized".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 91: a join that keeps touching bodies apart finds the names of the
/// pieces it splits off in `split_names` too.
pub mod join_split_names {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let joins = feature.get("operation").and_then(Value::as_str) == Some("join")
                && feature
                    .get("touching")
                    .and_then(Value::as_str)
                    .is_none_or(|t| t == "separate")
                && feature.get("type").and_then(Value::as_str) != Some("pattern");
            let unnamed = feature
                .get("split_names")
                .and_then(Value::as_array)
                .is_none_or(Vec::is_empty);
            let Some(names) = feature
                .get("body_names")
                .filter(|n| n.as_array().is_some_and(|n| !n.is_empty()))
                .cloned()
            else {
                continue;
            };
            if let Some(feature) = feature.as_object_mut().filter(|_| joins && unnamed) {
                feature.insert("split_names".into(), names);
            }
        }
        Ok(())
    }
}

/// Format 92: the features whose picks name no body are listed
/// (`first_box_picks`), so they keep taking the first body whose box holds
/// the pick.
pub mod box_pick_first_body {
    use serde_json::{Value, json};

    /// The saved fields a feature places itself on a body by, or copies features that do.
    const PICKS: [&str; 6] = ["faces", "face", "edges", "position", "points", "features"];

    pub fn step(v: &mut Value) -> Result<(), String> {
        let unnamed = |f: &&Value| {
            f.get("body").is_none_or(Value::is_null)
                && PICKS.iter().any(|k| f.get(k).is_some_and(|v| !v.is_null()))
        };
        let features = v
            .get("features")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        let ids: Vec<u64> = features
            .filter(unnamed)
            .filter_map(|f| f.get("id").and_then(Value::as_u64))
            .collect();
        if let Some(design) = v.as_object_mut().filter(|_| !ids.is_empty()) {
            design.insert("first_box_picks".into(), json!(ids));
        }
        Ok(())
    }
}

/// Format 92: a converted mesh whose stored name differs from the mesh's
/// loses the stored name, which was ignored.
pub mod mesh_convert_body_name {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if feature.get("type").and_then(Value::as_str) != Some("mesh_convert") {
                continue;
            }
            let stale = feature
                .pointer("/body_names/0")
                .is_some_and(|stored| Some(stored) != feature.get("body"));
            if let Some(feature) = feature.as_object_mut() {
                if stale {
                    feature.remove("body_names");
                }
                feature.remove("requested_body_names");
            }
        }
        Ok(())
    }
}

/// Format 92: a sketch on a face of a design of format 48 or older keeps the
/// axes the older kernel gave the face (`old_kernel_frame`).
pub mod old_kernel_face_frame {
    use serde_json::Value;

    /// The last design format 0.30.1's kernel wrote.
    const LAST_OLD_KERNEL_FORMAT: u32 = 48;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let version = match v.get("format").and_then(Value::as_str) {
            Some(format) => crate::version_of(format),
            None => Some(1),
        };
        if version.is_some_and(|n| n <= LAST_OLD_KERNEL_FORMAT) {
            mark(v, 0);
        }
        Ok(())
    }

    /// Every face anchor under `v`, outside bulk geometry payloads.
    fn mark(v: &mut Value, depth: usize) {
        if depth > 128 {
            return;
        }
        match v {
            Value::Object(fields) => {
                if fields.get("type").and_then(Value::as_str) == Some("face")
                    && let Some(Value::Object(anchor)) = fields.get_mut("anchor")
                {
                    anchor.insert("old_kernel_frame".into(), Value::Bool(true));
                }
                for (key, child) in fields.iter_mut() {
                    if ![
                        "sketch",
                        "meshes",
                        "step",
                        "configs",
                        "appearances",
                        "materials",
                    ]
                    .contains(&key.as_str())
                    {
                        mark(child, depth + 1);
                    }
                }
            }
            Value::Array(values) => values.iter_mut().for_each(|child| mark(child, depth + 1)),
            _ => {}
        }
    }
}

/// Format 95: a surface loft through 3D curves without guide rails keeps
/// blending between samples of them (`sampled_sections`).
pub mod surface_loft_sampled_sections {
    use std::collections::{BTreeMap, BTreeSet};

    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        if features.len() > super::MAX_FEATURES {
            return Err("document too large".to_owned());
        }
        // Each sketch feature's saved planar curves, by the feature's id: read once, so each
        // section curve is one lookup. A section curve that is not one of them is taken for a 3D
        // curve: a saved wire, or one a link refresh adds when the sketch is evaluated, which the
        // file does not hold. The mark only matters to a loft the evaluation finds through 3D
        // curves, so a curve taken for one wrongly (one deleted since) changes nothing.
        let mut planar: BTreeMap<u64, BTreeSet<&str>> = BTreeMap::new();
        for f in features.iter() {
            let Some(id) = f.get("id").and_then(Value::as_u64) else {
                continue;
            };
            let Some(sketch) = f.get("sketch").filter(|s| s.is_object()) else {
                continue;
            };
            let curves = sketch
                .get("curves")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let wires: BTreeSet<&str> = sketch
                .get("wires")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|w| w.get("id").and_then(Value::as_str))
                .collect();
            // A wire's id is its own, whatever a planar curve is called.
            planar.entry(id).or_default().extend(
                curves
                    .iter()
                    .filter_map(|c| c.get("id").and_then(Value::as_str))
                    .filter(|c| !wires.contains(c)),
            );
        }
        let mut marks = Vec::new();
        for (k, feature) in features.iter().enumerate() {
            if feature.get("type").and_then(Value::as_str) != Some("surface_loft") {
                continue;
            }
            let railed = feature
                .get("rails")
                .and_then(Value::as_array)
                .is_some_and(|r| !r.is_empty());
            let above_g0 = feature
                .get("continuity")
                .and_then(Value::as_array)
                .is_some_and(|ends| {
                    ends.iter()
                        .any(|g| g.as_str().is_some_and(|g| !g.eq_ignore_ascii_case("g0")))
                });
            let Some(sections) = feature.get("sections").and_then(Value::as_array) else {
                continue;
            };
            // Only sketch sections: a body's edge chain kept the blend, and still does.
            let sketch_only = sections
                .iter()
                .all(|s| s.get("body").is_none_or(Value::is_null));
            // A loft that says already how it is built (a design written with the field) keeps it.
            let said = feature
                .get("sampled_sections")
                .is_some_and(|v| !v.is_null());
            if railed || above_g0 || !sketch_only || said {
                continue;
            }
            let in_space = sections.iter().any(|s| {
                let flat = s
                    .get("sketch")
                    .and_then(Value::as_u64)
                    .and_then(|sketch| planar.get(&sketch));
                s.get("curves").and_then(Value::as_array).is_some_and(|c| {
                    c.iter()
                        .filter_map(Value::as_str)
                        .any(|c| !flat.is_some_and(|f| f.contains(c)))
                })
            });
            if in_space {
                marks.push(k);
            }
        }
        for k in marks {
            if let Some(f) = features.get_mut(k).and_then(Value::as_object_mut) {
                f.insert("sampled_sections".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 96: an extrude, revolve or sweep that makes a new body loses its
/// `touching: one_body`, which was ignored there.
pub mod new_profile_one_body {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let profile = matches!(
                feature.get("type").and_then(Value::as_str),
                Some("extrude" | "revolve" | "sweep")
            );
            let new_body = feature
                .get("operation")
                .and_then(Value::as_str)
                .is_none_or(|op| op == "new_body");
            if profile
                && new_body
                && feature.get("touching").and_then(Value::as_str) == Some("one_body")
                && let Some(object) = feature.as_object_mut()
            {
                object.remove("touching");
            }
        }
        Ok(())
    }
}

/// Format 97: a fold with neither a fixed point nor a side that stays keeps
/// folding the side it folded (`side_as_before`).
pub mod fold_side_as_before {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features.iter_mut().filter_map(Value::as_object_mut) {
            let set = |key: &str| feature.get(key).is_some_and(|x| !x.is_null());
            if feature.get("type").and_then(Value::as_str) == Some("sheet_fold")
                && !set("stays")
                && !set("fixed")
            {
                feature.insert("side_as_before".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 99: a corner join cut as `butt` becomes `miter`, the geometry it
/// had.
pub mod corner_join_miter {
    use serde_json::Value;

    fn migrate_corner(corner: &mut Value) {
        let Some(corner) = corner.as_object_mut() else {
            return;
        };
        if !corner.contains_key("covering") || !corner.contains_key("covered") {
            return;
        }
        if matches!(corner.get("kind"), Some(Value::String(kind)) if kind != "butt") {
            return;
        }
        corner.insert("kind".into(), Value::String("miter".into()));
    }

    pub fn step(value: &mut Value) -> Result<(), String> {
        let Some(features) = value.get_mut("features").and_then(Value::as_array_mut) else {
            return Ok(());
        };
        for feature in features {
            match feature.get("type").and_then(Value::as_str) {
                Some("sheet_corner_join") => migrate_corner(feature),
                Some("sheet_flange") => {
                    if let Some(corners) = feature.get_mut("corners").and_then(Value::as_array_mut)
                    {
                        corners.iter_mut().for_each(migrate_corner);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Format 99: a corner join saved as `miter` becomes `butt`, one kind again:
/// a rip with both panels cut back by half the gap.
pub mod corner_join_rip {
    use serde_json::Value;

    fn migrate_corner(corner: &mut Value) {
        let Some(kind) = corner.get_mut("kind") else {
            return;
        };
        if kind.as_str() == Some("miter") {
            *kind = Value::String("butt".into());
        }
    }

    pub fn step(value: &mut Value) -> Result<(), String> {
        let Some(features) = value.get_mut("features").and_then(Value::as_array_mut) else {
            return Ok(());
        };
        for feature in features {
            match feature.get("type").and_then(Value::as_str) {
                Some("sheet_corner_join") => migrate_corner(feature),
                Some("sheet_flange") => {
                    if let Some(corners) = feature.get_mut("corners").and_then(Value::as_array_mut)
                    {
                        corners.iter_mut().for_each(migrate_corner);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Format 99: a loft along three or more guide rails keeps how its sections
/// lean (`rails_leaning`).
pub mod loft_rails_leaning {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        if features.len() > super::MAX_FEATURES {
            return Err("document too large".to_owned());
        }
        for f in features.iter_mut().filter_map(Value::as_object_mut) {
            let loft = matches!(
                f.get("type").and_then(Value::as_str),
                Some("loft" | "surface_loft")
            );
            let many = f
                .get("rails")
                .and_then(Value::as_array)
                .is_some_and(|r| r.len() > 2);
            // A loft that says already how it is built (a design written with the field) keeps it.
            let said = f.get("rails_leaning").is_some_and(|v| !v.is_null());
            if loft && many && !said {
                f.insert("rails_leaning".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 99: an Offset Faces with stored names keeps finding single pieces
/// of a split face (`piece_face_names`).
pub mod offset_faces_whole_split_face {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let offset = feature.get("type").and_then(Value::as_str) == Some("offset_face");
            let named = feature
                .get("face_names")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty());
            if offset
                && named
                && let Some(o) = feature.as_object_mut()
            {
                o.insert("piece_face_names".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 99: a curve projected onto a surface keeps being kept or left out
/// whole (`whole`).
pub mod projected_curves_whole {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features {
            let links = feature
                .get_mut("sketch")
                .and_then(|s| s.get_mut("links"))
                .and_then(Value::as_array_mut);
            for link in links.into_iter().flatten() {
                let Some(source) = link.get_mut("source").and_then(Value::as_object_mut) else {
                    continue;
                };
                if source.get("type").and_then(Value::as_str) == Some("on_surface") {
                    source.insert("whole".into(), Value::Bool(true));
                }
            }
        }
        Ok(())
    }
}

/// Format 102: a loft's connector keeps being taken at the nearest place of
/// its section (`nearest`).
pub mod loft_connector_curve {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        if features.len() > super::MAX_FEATURES {
            return Err("document too large".to_owned());
        }
        for f in features.iter_mut().filter_map(Value::as_object_mut) {
            if !matches!(
                f.get("type").and_then(Value::as_str),
                Some("loft" | "surface_loft")
            ) {
                continue;
            }
            let Some(Value::Array(connectors)) = f.get_mut("connectors") else {
                continue;
            };
            for c in connectors.iter_mut().filter_map(Value::as_object_mut) {
                // A connector that says already how it is taken keeps it.
                if c.get("nearest").is_none_or(Value::is_null) {
                    c.insert("nearest".into(), Value::Bool(true));
                }
            }
        }
        Ok(())
    }
}

/// Format 102: a projected curve cut where it turns behind the face keeps the
/// turns told on its projection (`fitted_turns`).
pub mod projected_curves_fitted_turns {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        let Some(Value::Array(features)) = v.get_mut("features") else {
            return Ok(());
        };
        for feature in features {
            let links = feature
                .get_mut("sketch")
                .and_then(|s| s.get_mut("links"))
                .and_then(Value::as_array_mut);
            for link in links.into_iter().flatten() {
                let Some(source) = link.get_mut("source").and_then(Value::as_object_mut) else {
                    continue;
                };
                if source.get("type").and_then(Value::as_str) == Some("on_surface")
                    && source.get("whole") != Some(&Value::Bool(true))
                {
                    source.insert("fitted_turns".into(), Value::Bool(true));
                }
            }
        }
        Ok(())
    }
}

/// Format 102: a Split Face by a sketch without a direction keeps cutting
/// everywhere the curves' sweep meets the faces (`swept_through`).
pub mod split_face_3d_curve_on_its_side {
    use serde_json::Value;

    pub fn step(v: &mut Value) -> Result<(), String> {
        for feature in v
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let given = |k: &str| feature.get(k).is_some_and(|x| !x.is_null());
            if feature.get("type").and_then(Value::as_str) != Some("split_face")
                || !given("sketch")
                || given("direction")
            {
                continue;
            }
            if let Some(f) = feature.as_object_mut() {
                f.insert("swept_through".into(), Value::Bool(true));
            }
        }
        Ok(())
    }
}

/// Format 77: a thread is its series and its designation: the form an older
/// design saved (`metric`, `unified`, `trapezoidal`, …) becomes the series
/// (`series`; ISO metric coarse is left out), `C10x1.5x90` becomes
/// `Custom 10x1.5x90`, and a modelled thread keeps its face as drawn
/// (`face_as_drawn`). SolidCraft reads the series from its thread
/// catalogue; here the designation's letters say it.
pub mod thread_series {
    use serde_json::{Map, Value};

    /// The series of a Unified designation by its ending (`1/4-28 UNF`).
    fn unified(designation: &str) -> &'static str {
        let d = designation.trim().to_ascii_uppercase();
        let has = |mark: &str| d.contains(mark);
        if has("UNEF") {
            "unef"
        } else if has("UNF") {
            "unf"
        } else if has("UNS") {
            "uns"
        } else if has("UN") && !has("UNC") {
            "un_constant_pitch"
        } else {
            "unc"
        }
    }

    /// The series of a thread saved without a form: its designation's, but
    /// never a Unified one, which such a thread was refused as.
    fn formless(designation: &str) -> Option<&'static str> {
        let d = designation.trim().to_ascii_uppercase();
        let digit_after = |mark: &str| {
            d.strip_prefix(mark)
                .is_some_and(|r| r.trim_start().starts_with(|c: char| c.is_ascii_digit()))
        };
        if digit_after("TR") {
            Some("trapezoidal")
        } else if digit_after("G") {
            Some("bspp_g")
        } else if digit_after("RP") || digit_after("RC") || digit_after("R") {
            Some("bspt_r")
        } else if d.ends_with("NPT") {
            Some("npt")
        } else {
            None
        }
    }

    /// The series an older form's name meant; none for ISO metric, which is
    /// what a thread without a series is.
    fn series_of_form(
        form: Option<&str>,
        designation: &str,
    ) -> Result<Option<&'static str>, String> {
        let Some(form) = form else {
            return Ok(formless(designation));
        };
        Ok(match form.trim().to_ascii_lowercase().as_str() {
            "metric" => None,
            "unified" => Some(unified(designation)),
            "trapezoidal" => Some("trapezoidal"),
            "acme" => Some("acme"),
            "buttress" => Some("buttress_metric"),
            "buttress_asme" => Some("buttress_inch"),
            "square" => Some("square"),
            "bspp" => Some("bspp_g"),
            "rp" | "bspt" => Some("bspt_r"),
            "npt" => Some("npt"),
            "custom" => Some("custom"),
            _ => {
                return Err("a thread's form is not one this format knows".to_owned());
            }
        })
    }

    /// `C10x1.5x90` (diameter, pitch and angle in plain decimals) as the
    /// later formats write it, `Custom 10x1.5x90`; none for any other text.
    fn renewed_custom(old: &str) -> Option<String> {
        let t: String = old
            .trim()
            .to_ascii_uppercase()
            .replace('×', "X")
            .split_whitespace()
            .collect();
        let parts: Vec<f64> = t
            .strip_prefix('C')?
            .split('X')
            .map(|p| {
                p.chars()
                    .all(|c| c.is_ascii_digit() || c == '.')
                    .then(|| p.parse::<f64>().ok())
                    .flatten()
            })
            .collect::<Option<_>>()?;
        match parts.as_slice() {
            [d, p, a] => Some(format!("Custom {d}x{p}x{a}")),
            _ => None,
        }
    }

    fn renew(f: &mut Map<String, Value>, field: &str) {
        if let Some(new) = f
            .get(field)
            .and_then(Value::as_str)
            .and_then(renewed_custom)
        {
            f.insert(field.to_owned(), Value::String(new));
        }
    }

    pub fn step(v: &mut Value) -> Result<(), String> {
        let features = v.get_mut("features").and_then(Value::as_array_mut);
        for f in features
            .into_iter()
            .flatten()
            .filter_map(Value::as_object_mut)
        {
            let kind = f
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let modelled = f.get("modeled").and_then(Value::as_bool) == Some(true);
            if kind == "thread" {
                let form = match f.remove("form") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(form)) => Some(form),
                    Some(_) => return Err("a thread's form is not a name".to_owned()),
                };
                if form.as_deref().is_some_and(|x| x.trim() == "custom") {
                    renew(f, "designation");
                }
                let designation = f
                    .get("designation")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                if let Some(series) = series_of_form(form.as_deref(), &designation)? {
                    f.insert("series".to_owned(), Value::from(series));
                }
            }
            let tapped = kind == "hole" && f.get("thread").is_some_and(Value::is_string);
            if tapped {
                renew(f, "thread");
            }
            if modelled && (kind == "thread" || tapped) {
                f.insert("face_as_drawn".to_owned(), Value::Bool(true));
            }
        }
        Ok(())
    }
}
