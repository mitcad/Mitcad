// SPDX-License-Identifier: MIT
//! The JSON Schemas of components' flow data (mitcad#7193): the commands of
//! `core/model-api/src/flow_data.rs`, written from their fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

use super::text;

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["set_flow_data", "edit_flow_data", "remove_flow_data"];

fn sources() -> Value {
    json!({
        "type": "object",
        "description": "Where values come from, by an id the block's laws name as source: each an object with text, and url, file, page, date when known. Merged into the design's sources; a null takes one out",
        "additionalProperties": {"type": ["object", "null"]}
    })
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "set_flow_data" => json!({
            "description": "Sets the flow data of a component: what it tells about the flow of a liquid or a gas through it, in the place of the data it had. The block names the component's mount frames as its ends and gives the loss of each path between them by laws of five kinds: pipe (friction by diameter, length and roughness), local (a loss coefficient, or a bend or a change of diameter worked out from its shape), kv (a valve, by its position), curve (points of flow and pressure) and mover (a pump or a fan by its settings). Units are fixed: mm, degrees, m³/h, kPa, a pump's head in m, W. A value is a number or an expression of the design's parameters; points are written in the block or are rows of a design table picked by a key. Refused when a value cannot be worked out, an end has no mount frame, or the component's data are those of the design it is linked to or made from. One undo step that recomputes nothing. Result: the flow_data query's answer for the component.",
            "properties": {
                "component": text("The component, by uid or name; the design's root when left out"),
                "data": json!({
                    "type": "object",
                    "description": "The block: ends (an object by mount frame name, each with bore and the maker's mark), nodes and closed (lists of names), positions, paths (each id, from, to and laws in series; laws null when the loss is not known, an empty list when there is none), junctions, stores"
                }),
                "sources": sources()
            },
            "required": ["data"],
            "examples": [{"cmd": "set_flow_data",
                "data": {
                    "ends": {"end_a": {"bore": "Bore"}, "end_b": {"bore": "Bore"}},
                    "paths": [{"id": "main", "from": "end_a", "to": "end_b", "laws": [
                        {"kind": "pipe", "diameter": "Bore", "length": "Length", "roughness": 0.045, "source": "handbook"}]}]
                },
                "sources": {"handbook": {"text": "Roughness of new welded steel pipe, a handbook's table"}}}]
        }),
        "edit_flow_data" => json!({
            "description": "Changes keys of a component's flow data: each key of changes (ends, nodes, closed, positions, paths, junctions, stores) takes the place of the block's own whole, a null takes it out, and what is left out stays. Refused as set_flow_data is, and for a component without flow data. One undo step that recomputes nothing. Result: the flow_data query's answer for the component.",
            "properties": {
                "component": text("The component, by uid or name; the design's root when left out"),
                "changes": json!({
                    "type": "object",
                    "description": "The block's keys with their new values"
                }),
                "sources": sources()
            },
            "examples": [{"cmd": "edit_flow_data", "component": "C2",
                "changes": {"ends": {"end_a": {"bore": 20}, "end_b": {"bore": 25}}}}]
        }),
        "remove_flow_data" => json!({
            "description": "Removes the flow data of a component, with the sources no other block names. One undo step that recomputes nothing. Result: component.",
            "properties": {
                "component": text("The component, by uid or name; the design's root when left out")
            },
            "examples": [{"cmd": "remove_flow_data", "component": "C2"}]
        }),
        _ => return None,
    };
    Some(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_here_has_its_spec() {
        for name in COMMANDS {
            assert!(spec(name).is_some(), "{name}");
        }
    }
}
