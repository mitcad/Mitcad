// SPDX-License-Identifier: MIT
//! The JSON Schemas of loudspeaker drivers' data (mitcad#7998): the commands
//! of `core/model-api/src/driver_data.rs`, written from their fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

use super::text;

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "set_driver_data",
    "edit_driver_data",
    "set_driver_cone",
    "remove_driver_data",
];

/// What a block's values are, for both commands that take them.
const VALUES: &str = "re Ω, le mH, bl N/A, mms g, cms mm/N, vas L, rms kg/s, fs Hz, qms, qes, qts, sd cm², xmax mm (one way), impedance Ω (rated), power W, sensitivity dB (2.83 V, 1 m), diameter mm (the voice coil's)";

fn component() -> Value {
    text("The component, by uid or name; the design's root when left out")
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "set_driver_data" => json!({
            "description": format!("Makes a component a loudspeaker driver or a passive radiator: sets its data in the place of what it had. Give what the data sheet gives; the other values are worked out from them, and values that contradict each other are told by the driver_data query, not refused. Values are numbers in fixed units: {VALUES}. A passive radiator has only mms, cms, vas, rms, fs, qms, sd and xmax. Refused when a value is no number, zero or below, or when the component's data are those of the design it is linked to or made from. One undo step that recomputes nothing. Result: the driver_data query's answer for the component."),
            "properties": {
                "component": component(),
                "data": json!({
                    "type": "object",
                    "description": "The block: kind (driver or passive_radiator), values (an object by the keys above), source (where the values are from), cone (places on the faces that move, each at and normal in the component's own axes; set_driver_cone makes them of faces), closed_back (true of a driver closed at its back, as a dome tweeter: it does not meet the air of the box), response and impedance (measured curves: points of frequency in Hz, level in dB or impedance in Ω, and phase in degrees; used_above, the frequency from which the curve takes the model's place; file, its name)"
                })
            },
            "required": ["data"],
            "examples": [{"cmd": "set_driver_data", "component": "C2",
                "data": {
                    "kind": "driver",
                    "values": {"re": 5.6, "fs": 45, "qms": 4, "qes": 0.42, "vas": 14, "sd": 133, "xmax": 5},
                    "source": "data sheet"
                }}]
        }),
        "edit_driver_data" => json!({
            "description": format!("Changes keys of a component's driver data: each key of changes (kind, values, source, cone, closed_back, response, impedance) takes the place of the block's own, and a null takes it out; the keys of values change one by one, and what is left out stays. A component without driver data gets them. Values: {VALUES}. Refused as set_driver_data is. One undo step that recomputes nothing. Result: the driver_data query's answer for the component."),
            "properties": {
                "component": component(),
                "changes": json!({
                    "type": "object",
                    "description": "The block's keys with their new values"
                })
            },
            "required": ["changes"],
            "examples": [{"cmd": "edit_driver_data", "component": "C2",
                "changes": {"values": {"xmax": 6.5, "power": null}}}]
        }),
        "set_driver_cone" => json!({
            "description": "Tells which faces of a driver or a passive radiator move: the cone, the dust cap and the half of the surround that moves with them. They are kept as places in the component's own axes, so they follow it into other designs. An empty list takes them out. Refused for a face that is not on the component's bodies. One undo step that recomputes nothing. Result: the driver_data query's answer for the component.",
            "properties": {
                "component": component(),
                "faces": json!({
                    "type": "array",
                    "description": "The faces that move, all on the side that looks out of the box",
                    "items": {
                        "type": "object",
                        "properties": {
                            "body": text("The body, by uid or name"),
                            "face": text("One of the face's names (the faces query)"),
                            "occurrence": text("Where it is, by the occurrences from the root; the body's first placement when left out")
                        },
                        "required": ["body", "face"],
                        "additionalProperties": false
                    }
                })
            },
            "required": ["faces"],
            "examples": [{"cmd": "set_driver_cone", "component": "C2",
                "faces": [{"body": "B3", "face": "F2:end(c1)"}]}]
        }),
        "remove_driver_data" => json!({
            "description": "Removes the driver data of a component: it is no loudspeaker driver any more. One undo step that recomputes nothing. Result: component.",
            "properties": {
                "component": component()
            },
            "examples": [{"cmd": "remove_driver_data", "component": "C2"}]
        }),
        _ => return None,
    };
    Some(spec)
}
