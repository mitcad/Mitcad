// SPDX-License-Identifier: MIT
//! The JSON Schemas of the commands of a propeller blade's stations
//! (mitcad#7254): those of `core/model-api/src/propellers.rs`, written from
//! their fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "add_propeller_station",
    "edit_propeller_station",
    "remove_propeller_stations",
];

fn propeller() -> Value {
    json!({"type": "string", "pattern": "^F[0-9]+$", "description": "The Propeller feature (F1)"})
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "add_propeller_station" => json!({
            "description": "Puts a station into a Propeller's blade, in its place from the hub outward, as one undo step; the other stations keep their ids and parameters. What the station leaves out of section and blade_angle is what the blade has at its radius (the chord there, with the kind and the profile of the nearest station, and with the section its sweep and lean), or with like what that station has, as values of its own. Result: station (its id), index, parameters.",
            "properties": {
                "uid": propeller(),
                "station": {
                    "type": "object",
                    "description": "The station as the definition lists it: radius (mm from the axis) or radius_ratio (of the outer radius), and optionally id, name, section, blade_angle, sweep and lean",
                    "additionalProperties": true
                },
                "like": {"type": "string", "description": "The id of a station to copy: a duplicate at the new radius"}
            },
            "required": ["uid", "station"],
            "examples": [
                {"cmd": "add_propeller_station", "uid": "F1", "station": {"radius_ratio": "75 %", "name": "Outer"}},
                {"cmd": "add_propeller_station", "uid": "F1", "station": {"radius": "100 mm"}, "like": "s3"}
            ]
        }),
        "edit_propeller_station" => json!({
            "description": "Changes fields of one station of a Propeller's blade as one undo step. changes takes the station's fields: name, radius or radius_ratio (one takes the other's place), section (its own fields that change, or a whole one of another type), blade_angle, sweep and lean; null takes a field away. The id stays. Result: parameters.",
            "properties": {
                "uid": propeller(),
                "station": {"type": "string", "description": "The station's id (s2)"},
                "changes": {"type": "object", "minProperties": 1, "additionalProperties": true, "description": "The fields that change"}
            },
            "required": ["uid", "station", "changes"],
            "examples": [
                {"cmd": "edit_propeller_station", "uid": "F1", "station": "s3", "changes": {"section": {"chord": "38 mm"}}},
                {"cmd": "edit_propeller_station", "uid": "F1", "station": "s2", "changes": {"radius_ratio": "30 %", "name": null}}
            ]
        }),
        "remove_propeller_stations" => json!({
            "description": "Takes stations out of a Propeller's blade as one undo step; two or more must stay, the last one an airfoil or a curved plate. The others keep their ids and parameters. Result: parameters.",
            "properties": {
                "uid": propeller(),
                "stations": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The stations' ids"}
            },
            "required": ["uid", "stations"],
            "examples": [{"cmd": "remove_propeller_stations", "uid": "F1", "stations": ["s4"]}]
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
