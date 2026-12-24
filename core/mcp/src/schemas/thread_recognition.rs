// SPDX-License-Identifier: MIT
//! The JSON Schema of Recognize Threads' conversion (mitcad#5749): the
//! command of `core/model-api/src/thread_recognition.rs`, written from its
//! fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["convert_threads"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "convert_threads" => json!({
            "description": "Converts threads modeled as grooves in a body, as the recognize_threads query lists them, into cosmetic threads: per thread a Thread Conversion replaces its grooves by the plain hole or shaft face and a cosmetic Thread of its size goes on that face. A thread with problems, or an ambiguous one without a size, is refused; a replacement the geometry cannot make safely refuses the whole command and changes nothing. One undo step. Result: body, converted (each index, conversion and thread features, standard, designation, internal).",
            "properties": {
                "body": {"type": "string", "pattern": "^F(0|[1-9][0-9]*)\\.b(0|[1-9][0-9]*)$", "description": "The body (F1.b0)"},
                "threads": {
                    "type": "array",
                    "minItems": 1,
                    "description": "The threads to convert",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "index": {"type": "integer", "minimum": 0, "description": "The thread's index in the recognize_threads query's list"},
                            "standard": {"type": "string", "enum": ["iso_metric", "unified", "whitworth", "npt", "tyre_valve", "forming_screw", "trapezoidal", "iso_taper", "iso_parallel", "custom"], "description": "The standard of the size chosen from the thread's sizes", "default": "iso_metric"},
                            "designation": {"type": "string", "description": "A size of the thread's sizes (M6x1, 1/4-20 UNC); needed when it matched several, else its match"}
                        },
                        "required": ["index"]
                    }
                }
            },
            "required": ["body", "threads"],
            "examples": [
                {"cmd": "convert_threads", "body": "F1.b0", "threads": [{"index": 0}]},
                {"cmd": "convert_threads", "body": "F1.b0", "threads": [{"index": 1, "standard": "unified", "designation": "1/4-20 UNC"}]}
            ]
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
