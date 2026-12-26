// SPDX-License-Identifier: MIT
//! [`FeatureDef::visit_params`] gives what [`FeatureDef::map_params`] does
//! (mitcad#6623): the same slots with the same parameters in the same
//! order, for a definition of every feature type
//! (`visit_params_examples.json`: the API reference's examples, and the two
//! sketch definitions below with every kind of value they hold), and
//! [`FeatureDef::params`] lists them. The sketches are read without a copy.

use serde_json::{Value, json};

use super::{FeatureDef, ValueInput, definitions_copied_on_this_thread};
use crate::parameters::ParamId;

/// The definition with a parameter of its own in every value slot,
/// numbered as [`FeatureDef::map_params`] comes to them, and the slots.
fn numbered(def: &FeatureDef<ValueInput>) -> (FeatureDef, Vec<(String, ParamId)>) {
    let mut slots = Vec::new();
    let mut next = 0;
    let def = def
        .map_params(&mut |slot, _| {
            next += 1;
            let id = ParamId::from_raw(next);
            slots.push((slot.to_owned(), id));
            Ok::<_, ()>(id)
        })
        .expect("numbers never fail");
    (def, slots)
}

/// Compares the two ways for one definition and gives its slots' number.
fn compare(def: &FeatureDef<ValueInput>) -> usize {
    let (def, slots) = numbered(def);
    let name = def.type_name();
    let mut mapped = Vec::new();
    def.map_params(&mut |slot, id: &ParamId| {
        mapped.push((slot.to_owned(), *id));
        Ok::<_, ()>(*id)
    })
    .expect("a copy never fails");
    assert_eq!(mapped, slots, "{name}: map_params");
    let mut visited = Vec::new();
    def.visit_params(&mut |slot, id| visited.push((slot.to_owned(), *id)));
    assert_eq!(visited, mapped, "{name}: visit_params");
    let ids: Vec<ParamId> = mapped.into_iter().map(|(_, id)| id).collect();
    assert_eq!(def.params(), ids, "{name}: params");
    assert_eq!(def.references().params, ids, "{name}: references");
    slots.len()
}

fn read(value: &Value) -> Result<FeatureDef<ValueInput>, String> {
    serde_json::from_value(value.clone()).map_err(|e| format!("{}: {e}", value["type"]))
}

/// A sketch with every kind of value it holds.
fn sketch() -> Value {
    json!({
        "type": "sketch", "plane": "xy",
        "entities": [
            {"id": "c1", "type": "line", "start": "p2", "end": "p3"},
            {"id": "p2", "type": "point", "at": [0, 0]},
            {"id": "p3", "type": "point", "at": [60, 0]},
            {"id": "c4", "type": "circle", "center": "p5", "radius": 5},
            {"id": "p5", "type": "point", "at": [45, 20]}],
        "dimensions": [
            {"id": "k2", "type": "length", "line": "c1", "value": 60},
            {"id": "k3", "type": "diameter", "curve": "c4", "driven": true, "reference": "d1"}],
        "patterns": [
            {"id": "k4", "type": "circular", "center": "p2", "count": 3, "angle": 1,
             "radial_count": 2, "radial_spacing": 4, "entities": ["c4"]},
            {"id": "k5", "type": "rectangular", "direction": [1, 0], "count": [3, 1],
             "spacing": [5, 6], "size_increment": {"dimension": "k3", "step": 1},
             "gap": [1, 2], "entities": ["c4"]},
            // Without a size increment the gaps' slots move up.
            {"id": "k6", "type": "rectangular", "direction": [1, 0], "count": [3, 1],
             "spacing": [5, 6], "gap": [1, 2], "entities": ["c4"]}],
        "offsets": [{"id": "k7", "curves": ["c1"], "distance": 2, "results": ["c9"]}],
        "text_values": [{"text": "t7", "value": "Label"}],
        "placement": {"offset": 1, "x": 2, "y": 3, "angle": 0.5},
        "conic_rhos": [{"curve": "c8", "value": 0.4}],
        "text_numbers": [{"text": "t7", "of": "height", "value": 5}],
        "airfoils": [{"id": "k8", "upper": "c10", "lower": "c11", "trailing_edge": "c12",
            "chord": "c13", "pivot": "p14", "quarter_chord": "p15", "section": {
                "profile": {"type": "naca_four_digit", "camber_ratio": 0.02,
                            "camber_position_ratio": 0.4, "thickness_ratio": 0.12},
                "trailing_edge": {"type": "custom", "thickness": 0.5},
                "placement": {"chord": 300, "incidence_angle": 0.1, "pivot_ratio": 0.25,
                              "x": 1, "y": 2}}}]
    })
}

/// A 3D sketch with every kind of value it holds.
fn spatial_sketch() -> Value {
    json!({
        "type": "spatial_sketch", "support": "xy",
        "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [40, 0, 0]}],
        "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}],
        "dimensions": [
            {"id": "k3", "type": "length", "line": "c3", "value": 40},
            {"id": "k4", "type": "length", "line": "c3", "reference": "d1"}],
        "planar": {
            "placement": {"x": 2, "angle": 0.5},
            "patterns": [{"id": "k5", "type": "circular", "center": "p1", "count": 3,
                          "angle": 1, "entities": ["c3"]}],
            "offsets": [{"id": "k7", "curves": ["c3"], "distance": 2, "results": ["c9"]}],
            "text_values": [{"text": "t7", "value": "Label"}],
            "text_numbers": [{"text": "t7", "of": "height", "value": 5}]},
        "patterns": [
            {"id": "k8", "type": "rectangular", "originals": ["p1"], "directions": [
                {"along": {"frame": "x"}, "count": 3, "distance": 10},
                {"along": {"frame": "y"}, "count": 2, "distance": 20}]},
            {"id": "k9", "type": "circular", "originals": ["p1"], "axes": [
                {"axis": {"frame": "z"}, "count": 4, "angle": 1}]}]
    })
}

#[test]
fn every_feature_type_is_visited_as_it_is_mapped() {
    let examples: Vec<Value> =
        serde_json::from_str(include_str!("visit_params_examples.json")).unwrap();
    let mut unread = Vec::new();
    let mut seen = Vec::new();
    for example in &examples {
        match read(example) {
            Ok(def) => {
                compare(&def);
                seen.push(def.type_name());
            }
            Err(error) => unread.push(error),
        }
    }
    assert!(
        unread.is_empty(),
        "examples not read:\n{}",
        unread.join("\n")
    );
    // A type made after the list goes through `map_params` itself until it
    // gets a visitor of its own, and then an example here.
    let missing: Vec<_> = FeatureDef::TYPE_NAMES
        .iter()
        .filter(|name| !seen.contains(name))
        .collect();
    println!("types without an example: {missing:?}");
    assert!(seen.len() >= 162, "{} types compared", seen.len());
}

#[test]
fn sketches_are_visited_with_every_value_and_no_copy() {
    // 2 dimensions, 2 + 5 + 4 of the patterns, an offset, a text, 4 of the
    // placement, a Rho, a text's number and 3 + 1 + 5 of the airfoil.
    let sketch = read(&sketch()).unwrap();
    assert_eq!(compare(&sketch), 2 + 11 + 1 + 1 + 4 + 1 + 1 + 9);
    // 2 dimensions, 2 + 1 + 1 + 1 + 1 of the planar records, 3 of the patterns.
    let spatial = read(&spatial_sketch()).unwrap();
    assert_eq!(compare(&spatial), 2 + 6 + 3);
    let before = definitions_copied_on_this_thread();
    for def in [&sketch, &spatial] {
        let (def, _) = numbered(def);
        assert!(!def.params().is_empty());
    }
    assert_eq!(definitions_copied_on_this_thread(), before);
}
