// SPDX-License-Identifier: MIT
//! The JSON Schemas of loudspeaker studies (mitcad#7998): the study's own
//! values as `add_simulation_study` and `edit_simulation_study` take them, and
//! the commands of `core/model-api/src/simulation_loudspeaker.rs`. The drift
//! test `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

use super::text;

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "tune_loudspeaker",
    "fit_loudspeaker",
    "list_loudspeaker_parts",
];

fn above_zero(description: &str) -> Value {
    json!({"type": "number", "exclusiveMinimum": 0, "description": description})
}

fn direction(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": description})
}

fn body() -> Value {
    json!({"description": "The body by name or uid, or with the occurrence it is in", "oneOf": [
        {"type": "string"},
        {"type": "object", "properties": {"body": {"type": "string"}, "occurrence": {"type": "string"}}, "required": ["body"], "additionalProperties": false}
    ]})
}

fn rim(description: &str) -> Value {
    json!({"type": "object", "description": description, "properties": {
        "body": body(),
        "edges": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The closed chain of the body's edges around the opening"}
    }, "required": ["body", "edges"], "additionalProperties": false})
}

/// A row of a way.
fn filter() -> Value {
    let family = json!({"type": "string", "enum": ["butterworth", "linkwitz_riley", "bessel"], "default": "linkwitz_riley"});
    json!({"type": "object", "description": "A filter; the first is the nearest to the amplifier", "properties": {
        "kind": {"type": "object", "description": "low_pass, high_pass: family, order 1 to 4, frequency; band_pass: from and to in place of frequency; level: reduction (dB) by two resistors; notch: frequency, depth (dB), quality: all these are passive and may have the load (Ω) they are worked out for, the drivers' rated impedance when left out. impedance_correction against the voice coils' inductance, resonance_correction against the peak at the resonance. inverted: the drivers joined the other way round. active_low_pass, active_high_pass, gain (dB), delay (ms) and equalizer (shape, frequency, gain in dB, quality) go into an active crossover", "properties": {
            "type": {"type": "string", "enum": ["low_pass", "high_pass", "band_pass", "level", "impedance_correction", "resonance_correction", "notch", "inverted", "active_low_pass", "active_high_pass", "gain", "delay", "equalizer"]},
            "family": family,
            "order": {"type": "integer", "minimum": 1, "maximum": 4},
            "frequency": above_zero("Hz"),
            "from": above_zero("Hz"),
            "to": above_zero("Hz"),
            "load": above_zero("Ω"),
            "reduction": above_zero("dB"),
            "depth": above_zero("dB"),
            "quality": above_zero("Q"),
            "gain": {"type": "number", "description": "dB"},
            "delay": {"type": "number", "minimum": 0, "description": "ms"},
            "shape": {"type": "string", "enum": ["peak", "low_shelf", "high_shelf"], "default": "peak"}
        }, "required": ["type"], "additionalProperties": false},
        "parts": {"type": "array", "items": {"type": "number", "exclusiveMinimum": 0}, "description": "The values of its parts (Ω, mH, µF) in the order loudspeaker_crossover lists them, in place of those its kind gives"},
        "held": {"type": "boolean", "default": false, "description": "Fit to Target leaves it as it is"},
        "off": {"type": "boolean", "default": false, "description": "Not in the way now"}
    }, "required": ["kind"], "additionalProperties": false})
}

/// A loudspeaker study's own values.
pub(super) fn values() -> Value {
    let sold = |fallback: &str| json!({"type": "string", "enum": ["e12", "e24", "exact"], "default": fallback, "description": "The values that are sold: E12, E24, or exact"});
    json!({"type": "object", "description": "A loudspeaker study's values; the whole object replaces the study's, each value left out takes its default. The study's bodies are the box's panels, braces and port tubes, the drivers' bodies and any damping material; a driver is a component with driver data (set_driver_data)", "properties": {
        "ports": {"type": "array", "description": "The openings of the box", "items": {"type": "object", "properties": {
            "name": text("The port's name"),
            "mouth": rim("The rim of the end that opens to the outside, or into the other chamber; the study closes it"),
            "inner": rim("The rim of its inner end; left out: found by following the port straight in. A port that bends needs it"),
            "length": above_zero("Its length along its middle (mm) in place of the one found"),
            "parameter": text("The design's parameter that is the port's length: tune_loudspeaker sets it")
        }, "required": ["name", "mouth"], "additionalProperties": false}},
        "damping": {"type": "array", "description": "The bodies that are damping material: the sound goes through them", "items": {"type": "object", "properties": {
            "body": body(),
            "material": {"type": "object", "description": "wool (the default), foam, felt, or other by its flow_resistivity (N·s/m⁴)", "properties": {
                "type": {"type": "string", "enum": ["wool", "foam", "felt", "other"]},
                "flow_resistivity": above_zero("N·s/m⁴")
            }, "required": ["type"], "additionalProperties": false}
        }, "required": ["body"], "additionalProperties": false}},
        "ways": {"type": "array", "description": "The crossover: the driver groups, each the drivers that hang on the same filters; left out: all of them side by side on one amplifier", "items": {"type": "object", "properties": {
            "name": text("The driver group's name"),
            "drivers": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The drivers by the names or uids of their occurrences (Woofer:1)"},
            "series": {"type": "boolean", "default": false, "description": "Joined one after another in place of side by side"},
            "filters": {"type": "array", "items": filter()},
            "amplifier": {"type": "integer", "minimum": 1, "maximum": 16, "default": 1, "description": "The amplifier it hangs on; an active crossover has one for each way"},
            "wire": {"type": "number", "minimum": 0.1, "maximum": 5, "default": 1, "description": "The diameter of the coils' wire (mm), for their resistance"}
        }, "required": ["name", "drivers"], "additionalProperties": false}},
        "losses": {"type": "object", "description": "The losses of the box as Q values at its own resonance, 0: none. The defaults are usual starting values", "properties": {
            "absorption": {"type": "number", "minimum": 0},
            "leak": {"type": "number", "minimum": 0},
            "port": {"type": "number", "minimum": 0}
        }, "additionalProperties": false},
        "voltage": {"type": "number", "exclusiveMinimum": 0, "maximum": 1000, "default": 2.83, "description": "The amplifier's voltage (V)"},
        "distance": {"type": "number", "exclusiveMinimum": 0, "default": 1000, "description": "Where the level is given (mm)"},
        "in_wall": {"type": "boolean", "default": true, "description": "Box Response in a large wall, as data sheets give it, or in the open"},
        "surroundings": {"type": "string", "enum": ["open", "floor", "wall", "floor_and_wall"], "default": "open", "description": "Where the loudspeaker plays, for the radiation"},
        "temperature": {"type": "number", "minimum": -50, "maximum": 80, "default": 20, "description": "The air's temperature (°C)"},
        "listening": direction("The way to the listener; left out: where the first driver looks that looks to a side, else the way out of the first such port. A box whose drivers and ports all go up or down needs it for its radiation"),
        "air_and_walls": {"type": "object", "description": "The air and the walls inside, solved by finite elements", "properties": {
            "solve": {"type": "boolean", "default": true},
            "walls_move": {"type": "boolean", "default": true, "description": "false: the walls are as if of stone"},
            "highest": {"type": "number", "minimum": 50, "maximum": 5000, "default": 1000, "description": "Up to this frequency (Hz)"},
            "standing": {"type": "string", "enum": ["feet", "floor", "free"], "default": "feet", "description": "How the box is held: on four feet, on its whole bottom, or hung softly"},
            "up": direction("The way up; left out: along Z")
        }, "additionalProperties": false},
        "radiation": {"type": "object", "description": "The sound around the box, solved by boundary elements", "properties": {
            "solve": {"type": "boolean", "default": true},
            "lowest": {"type": "number", "minimum": 5, "default": 50, "description": "Hz"},
            "highest": {"type": "number", "maximum": 20000, "default": 5000, "description": "Hz; the time grows fast with it: ask loudspeaker_estimate"},
            "per_octave": {"type": "integer", "enum": [1, 2, 3, 4, 6, 8, 12, 16, 24, 48], "default": 6},
            "angle_step": {"type": "number", "minimum": 2, "maximum": 45, "default": 10, "description": "Degrees between the directions of the directivity"},
            "distance": {"type": "number", "exclusiveMinimum": 0, "default": 2000, "description": "The distance the directivity is given at (mm)"},
            "method": {"type": "string", "enum": ["auto", "direct", "iterative"], "default": "auto", "description": "auto: by the time and the free memory"}
        }, "additionalProperties": false},
        "fit": {"type": "object", "description": "The target of fit_loudspeaker", "properties": {
            "from": above_zero("Hz"),
            "to": above_zero("Hz"),
            "slope": {"type": "number", "minimum": -24, "maximum": 24, "default": 0, "description": "dB for each octave upwards: 0 flat, negative falling"},
            "level": {"type": "number", "minimum": 20, "maximum": 160, "description": "The level in the middle of the range (dB); left out: as loud as the drivers can follow"},
            "least_impedance": above_zero("The lowest impedance the amplifier may see (Ω); left out: any"),
            "resistors": sold("e24"),
            "coils": sold("e12"),
            "capacitors": sold("e12")
        }, "additionalProperties": false},
        "listed_parts": {"type": "array", "items": {"type": "string"}, "description": "The purchased items list_loudspeaker_parts put there; keep them as they are"}
    }, "additionalProperties": false})
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let study = || text("The loudspeaker study");
    let spec = match name {
        "tune_loudspeaker" => json!({
            "description": "Tunes a box by one of its ports: looks for the port's length that makes the box resonate at a frequency, on a copy of the design, and puts it into the design's parameter the study names for the port. Refused without such a parameter, for a frequency no length gives, and where the design cannot be built with it. One undo step. Result: port, parameter, before and value (mm), text, frequency (the tuning now).",
            "properties": {
                "name": study(),
                "port": text("The port's name in the study"),
                "frequency": above_zero("The tuning wanted (Hz)")
            },
            "required": ["name", "port", "frequency"],
            "examples": [{"cmd": "tune_loudspeaker", "name": "Loudspeaker1", "port": "Port 1", "frequency": 42}]
        }),
        "fit_loudspeaker" => json!({
            "description": "Fits the values of a study's crossover to its target (fit) and rounds its parts to values that are sold. A filter with held true stays as it is. One undo step. Result: how far the level is from the target, dB, as the root of the mean square, in before (with the values it had), fitted and sold; largest (the largest difference with the values that are sold), level, ways.",
            "properties": {
                "name": study(),
                "basis": {"type": "string", "enum": ["box", "radiation"], "default": "box", "description": "Whether the drivers' levels are Box Response's or the solved radiation's at the listener"}
            },
            "required": ["name"],
            "examples": [{"cmd": "fit_loudspeaker", "name": "Loudspeaker1", "basis": "radiation"}]
        }),
        "list_loudspeaker_parts" => json!({
            "description": "Puts the resistors, inductors and capacitors of a study's crossover among the design's purchased items, which the bill of materials lists. Those it put there before are changed: one that is no longer in the crossover goes, one that stays keeps its supplier. One undo step. Result: parts (name, quantity).",
            "properties": {"name": study()},
            "required": ["name"],
            "examples": [{"cmd": "list_loudspeaker_parts", "name": "Loudspeaker1"}]
        }),
        _ => return None,
    };
    Some(spec)
}
