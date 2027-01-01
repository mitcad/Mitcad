// SPDX-License-Identifier: MIT
//! The JSON Schemas of what a flow study does with the design's parameters
//! and its kept results (mitcad#6123): the commands of
//! `core/model-api/src/simulation_kept.rs`, written from their fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

use super::text;

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "set_simulation_parameters",
    "change_simulation_parameters",
    "keep_simulation_result",
    "rename_simulation_result",
    "delete_simulation_result",
    "use_simulation_values",
    "solve_simulation_range",
];

fn value(description: &str) -> Value {
    json!({"type": ["number", "string"], "description": description})
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let study = || {
        text(
            "The study, such as a propeller, wind turbine, fan, pump, external flow (kind airflow) or aircraft (kind aerodynamics) study, or a static study",
        )
    };
    let spec = match name {
        "set_simulation_parameters" => json!({
            "description": "Sets the design's parameters a flow study lists, in place of those it has. Refused: an unknown parameter, a text, a measured one, and one an expression drives (with what drives it). One undo step that recomputes nothing. Result: parameters.",
            "properties": {
                "name": study(),
                "parameters": {"type": "array", "items": {"type": "string"}, "maxItems": 20, "description": "The parameters by name, in the order they are shown; [] for none"}
            },
            "required": ["name", "parameters"],
            "examples": [{"cmd": "set_simulation_parameters", "name": "Propeller1", "parameters": ["Pitch", "Chord"]}]
        }),
        "change_simulation_parameters" => json!({
            "description": "Changes parameters a flow study lists: the ordinary parameter edit, so the design itself changes and the study's results are out of date. One undo step for all of them (none when nothing changes). Result: changed (the parameters whose values changed, those that follow among them).",
            "properties": {
                "name": study(),
                "values": {
                    "type": "object",
                    "additionalProperties": value("A number in mm, radians or without a unit, or a text with units (160 mm)"),
                    "description": "The new value of each parameter by its name"
                }
            },
            "required": ["name", "values"],
            "examples": [{"cmd": "change_simulation_parameters", "name": "Propeller1", "values": {"Pitch": "160 mm"}}]
        }),
        "keep_simulation_result" => json!({
            "description": "Keeps a flow study's present result under a name with the design: its numbers and curves, the values of the study's parameters and its settings, no mesh and no flow field. Refused without a result, while it is being solved and when it is out of date. One undo step. Result: result (the name).",
            "properties": {
                "name": study(),
                "result": text("The result's name; the next free Result 1 when left out")
            },
            "required": ["name"],
            "examples": [{"cmd": "keep_simulation_result", "name": "Propeller1", "result": "Pitch 150"}]
        }),
        "rename_simulation_result" => json!({
            "description": "Gives a kept result of a flow study another name. One undo step. Result: result (the name).",
            "properties": {
                "name": study(),
                "result": text("The kept result"),
                "new_name": text("Its new name, free in the study")
            },
            "required": ["name", "result", "new_name"],
            "examples": [{"cmd": "rename_simulation_result", "name": "Propeller1", "result": "Result 1", "new_name": "Pitch 150"}]
        }),
        "delete_simulation_result" => json!({
            "description": "Deletes a kept result of a flow study. One undo step.",
            "properties": {"name": study(), "result": text("The kept result")},
            "required": ["name", "result"],
            "examples": [{"cmd": "delete_simulation_result", "name": "Propeller1", "result": "Result 1"}]
        }),
        "use_simulation_values" => json!({
            "description": "Puts the parameters' values of a kept result, or of a step of the study's last range, back into the design, and the angle and the speed of a static study's Aircraft Loads into them. Refused where the design has a parameter no more, an expression drives it now or its limits do not take the value. One undo step (none when the design has the values). Result: changed. Give either result or step.",
            "properties": {
                "name": study(),
                "result": text("The kept result"),
                "step": {"type": "integer", "minimum": 1, "description": "The step of the study's last range (simulation_range), from 1"}
            },
            "required": ["name"],
            "examples": [
                {"cmd": "use_simulation_values", "name": "Propeller1", "result": "Pitch 150"},
                {"cmd": "use_simulation_values", "name": "Propeller1", "step": 3}
            ]
        }),
        "solve_simulation_range" => json!({
            "description": "Solves a flow study or a static study over a range of one or two of the parameters it lists, for a static study also of the angle of attack or the speed of its Aircraft Loads (Air.angle, Air.speed for a load Air), on a copy of the design: the design, its undo history and the study's present result stay as they are. The steps are solved one at a time, the first parameter the slower one; ask simulation_range_estimate first for how many and how long. A step that cannot be made or solved is a row with its failure in words. Result: study, ended (\"done\" or \"cancelled\"), steps, and per finished step the numbers and curves in the shape of simulation_comparison; simulation_range gives them again with the best step.",
            "properties": {
                "name": study(),
                "parameters": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": 2,
                    "description": "The range of one or two of the study's parameters, at most 200 steps in all",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "parameter": text("The parameter's name, or in a static study <load>.angle (degrees) or <load>.speed (m/s) of an Aircraft Load"),
                            "first": value("Its first value: a number in mm, radians or without a unit, or a text with units"),
                            "last": value("Its last value"),
                            "steps": {"type": "integer", "minimum": 2, "maximum": 50, "description": "How many values, the first and the last among them"}
                        },
                        "required": ["parameter", "first", "last", "steps"]
                    }
                },
                "cache": text("A results folder: each step's results are taken from it when it has them and written to it (writes files)"),
                "gpu": {"type": "boolean", "default": true, "description": "Whether an external flow may be solved on the GPU; false: the CPU only"}
            },
            "required": ["name", "parameters"],
            "examples": [
                {"cmd": "solve_simulation_range", "name": "Propeller1", "parameters": [{"parameter": "Pitch", "first": "120 mm", "last": "180 mm", "steps": 5}]},
                {"cmd": "solve_simulation_range", "name": "Spar", "parameters": [{"parameter": "Tube", "first": "8 mm", "last": "12 mm", "steps": 3}, {"parameter": "Air.angle", "first": 0, "last": 10, "steps": 5}]}
            ]
        }),
        _ => return None,
    };
    Some(spec)
}
