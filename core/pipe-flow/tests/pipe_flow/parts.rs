// SPDX-License-Identifier: MIT
//! Evaluated blocks of the parts the cases are made of.

use serde_json::{Value, json};

/// Water at 20 °C: 998.21 kg/m³, 1.0034 mm²/s.
pub fn water() -> mitcad_pipe_flow::Medium {
    mitcad_pipe_flow::Fluid::Water.at(20.0).unwrap()
}

/// A part with the ends `a` and `b` and the laws between them.
pub fn straight(bore: f64, laws: Value) -> Value {
    json!({
        "ends": {"a": {"bore": bore}, "b": {"bore": bore}},
        "paths": [{"id": "main", "from": "a", "to": "b", "laws": laws}],
    })
}

pub fn pipe(bore: f64, length: f64, roughness: f64) -> Value {
    straight(
        bore,
        json!([{"kind": "pipe", "diameter": bore, "length": length, "roughness": roughness}]),
    )
}

pub fn valve(kv: f64) -> Value {
    straight(20.0, json!([{"kind": "kv", "kv": kv}]))
}

/// The Kv of a circuit that loses `head` metres of its fluid at `flow`:
/// from flow = Kv (dp / 1 bar)^0.5 (1000 / density)^0.5, dp = density g
/// head, the density goes out.
pub fn kv_for(flow: f64, head: f64) -> f64 {
    flow * (100.0 / (9.80665 * head)).sqrt()
}

/// The pump of three speeds: at 1.2, 1.8 and 2.4 m³/h its curves go through
/// the loss of the line of case 2 in water, and at 1.75 m³/h that of speed 2
/// through its loss in 30 % glycol.
pub fn three_speeds() -> Value {
    let speed = |id: &str, flow: Value, head: Value| {
        json!({"id": id, "name": format!("Speed {id}"), "type": "fixed",
               "last_point": "zero_rise", "points": {"flow": flow, "head": head}})
    };
    pump(json!([
        speed("1", json!([0, 1.2, 2]), json!([0.9, 0.455740, 0])),
        speed(
            "2",
            json!([0, 1, 1.75, 1.8, 2.8]),
            json!([2, 1.7, 1.029717, 0.997943, 0])
        ),
        speed("3", json!([0, 2.4, 3.6]), json!([3, 1.745930, 0])),
    ]))
}

/// The settings of a controlled pump: its maximum curve 6, 5.5, 4 and 1.5 m
/// at 0 to 3 m³/h.
pub fn controlled() -> Value {
    pump(json!([
        {"id": "3", "name": "Maximum", "type": "fixed", "speed": 4800, "last_point": "printed",
         "points": {"flow": [0, 1, 2, 3], "head": [6, 5.5, 4, 1.5], "power": [20, 30, 40, 45],
                    "npsh": [null, 0.5, 1, 2]}},
        {"id": "cp", "name": "Constant pressure", "type": "constant_pressure",
         "set": [0.5, 6], "limit": "3"},
        {"id": "pp", "name": "Proportional pressure", "type": "proportional_pressure",
         "set": [0.5, 6], "at_no_flow": 0.5, "limit": "3"},
        {"id": "n", "name": "Set speed", "type": "speed", "limit": "3"},
    ]))
}

fn pump(settings: Value) -> Value {
    straight(
        27.3,
        json!([{"kind": "mover", "rise": "head", "basis": "total", "default": "3",
                "speeds": [800, 4800], "fluid": {"name": "water", "temperature": 20},
                "settings": settings, "off": {"kind": "kv", "kv": 6}}]),
    )
}

/// A tee of 20 mm with its measured coefficients; `losses` replaces them.
pub fn tee(losses: Option<Value>) -> Value {
    let measured = json!([
        {"common": "a", "to": "b", "share": [0, 0.6666666666666666, 1], "zeta": [0.4, 0.1, 0]},
        {"common": "a", "to": "c", "share": [0, 0.3333333333333333, 1], "zeta": [0.95, 0.9, 1.3]},
        {"common": "a", "from": "b", "share": [0, 0.6666666666666666, 1], "zeta": [0.1, 0.3, 0.5]},
        {"common": "a", "from": "c", "share": [0, 0.3333333333333333, 1],
         "zeta": [-1.2, -0.4, 0.9]},
    ]);
    json!({
        "ends": {"a": {"bore": 20}, "b": {"bore": 20}, "c": {"bore": 20}},
        "nodes": ["mid"],
        "paths": [{"id": "a", "from": "a", "to": "mid", "laws": []},
                  {"id": "b", "from": "mid", "to": "b", "laws": []},
                  {"id": "c", "from": "mid", "to": "c", "laws": []}],
        "junctions": [{"node": "mid", "angle": 90, "branch": "c",
                       "losses": losses.unwrap_or(measured)}],
    })
}

/// A three-way valve that mixes: `a` opens with the position, `b` shuts.
pub fn three_way() -> Value {
    json!({
        "ends": {"a": {"bore": 25, "mark": "A"}, "b": {"bore": 25, "mark": "B"},
                 "ab": {"bore": 25, "mark": "AB"}},
        "positions": [{"id": "opening", "unit": "share", "range": [0, 1], "default": 1}],
        "paths": [
            {"id": "a", "from": "a", "to": "ab", "laws": [{"kind": "kv", "by": "opening",
             "points": {"position": [0, 0.5, 1], "kv": [0, 5, 10]}}]},
            {"id": "b", "from": "b", "to": "ab", "laws": [{"kind": "kv", "by": "opening",
             "points": {"position": [0, 0.5, 1], "kv": [10, 5, 0]}}]}],
    })
}

/// A check valve that 2 kPa opens.
pub fn check_valve() -> Value {
    json!({
        "ends": {"a": {"bore": 25}, "b": {"bore": 25}},
        "paths": [{"id": "main", "from": "a", "to": "b", "one_way": {"opening": 2},
                   "laws": [{"kind": "kv", "kv": 9}]}],
    })
}
