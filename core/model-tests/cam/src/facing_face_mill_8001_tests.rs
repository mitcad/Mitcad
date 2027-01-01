// SPDX-License-Identifier: MIT
//! A Facing with a face mill (GitHub #2116, mitcad#8001) through the JSON
//! api on the mock kernel: the reported 2 in fly cutter over a 40 x 30 x 10
//! block under 1 mm of stock, and a live one on a lathe. It keeps its kind,
//! faces the whole stock however the rows run, and is refused where it would
//! come down into the stock.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The block, a 12 x 10 rectangle inside its top (F3), `machine` and a setup.
fn block(machine: Value, setup: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 10], "width": 12, "height": 10},
            {"cmd": "cam_machine_put", "machine": machine},
            {"cmd": "cam_setup_add", "setup": setup},
        ]),
    );
    doc
}

fn fly_cutter() -> Value {
    json!({"number": 4, "name": "2 in fly cutter", "shape": {"kind": "face_mill", "corner_radius": 0.8},
           "diameter": 50.8, "flute_length": 6, "length": 40,
           "cutting": {"spindle_rpm": 2000, "feed": 800, "plunge_feed": 200}})
}

fn add(doc: &mut Document<MockKernel>, operation: Value) {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
}

/// The last operation as `cam_toolpaths` has it.
fn last(doc: &Document<MockKernel>) -> Value {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    paths["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone()
}

#[test]
fn a_two_inch_fly_cutter_faces_the_stock_and_never_comes_down_into_it() {
    let machine = json!({
        "id": "mill",
        "machine": {
            "name": "Mill", "controller": "linuxcnc",
            "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 100, "max_rpm": 24000, "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000, "rapid_feed": 6000
        },
        "tools": {"tools": [fly_cutter()]}
    });
    let setup = json!({"stock": {"kind": "around_bodies", "top": 1}});
    for operation in [
        json!({"kind": {"type": "facing", "rows": "along_x"}}),
        json!({"kind": {"type": "facing", "rows": "along_y"}}),
        json!({"kind": {"type": "facing", "rows": "long_side"}, "depths": {"step_down": 0.4}}),
        json!({"kind": {"type": "facing", "one_way": true}, "depths": {"step_down": 0.4}}),
    ] {
        let mut doc = block(machine.clone(), setup.clone());
        let mut operation = operation;
        operation["tool"] = json!(4);
        add(&mut doc, operation.clone());

        // Reopened, the tool is what it was and the Facing cuts with it.
        let mut doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        doc.recompute();
        let machines = query(&doc, json!({"query": "cam_machines"})).to_string();
        assert!(machines.contains(r#""kind":"face_mill""#), "{machines}");
        let faced = last(&doc);
        assert!(faced.get("error").is_none(), "{operation}: {faced}");

        // The 1 mm is off the whole block, nothing cut at the rapid rate.
        let sim = query(
            &doc,
            json!({"query": "cam_simulate", "setup": 1, "result": "remaining"}),
        );
        assert_eq!(sim["rapid_cuts"], json!([]), "{operation}");
        let left = sim["remaining"]["max"].as_f64().unwrap();
        assert!(left.abs() < 0.01, "{operation}: {left} mm left");

        let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
        let text = posted["text"].as_str().unwrap();
        assert!(text.contains("T4 M6"), "{text}");
    }

    let mut doc = block(machine, setup);
    // Its automatic stepover: 60 % of the cutting diameter.
    add(&mut doc, json!({"kind": {"type": "facing"}, "tool": 4}));
    let id = last(&doc)["id"].clone();
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": id, "changes": {}}),
    );
    let stepover = auto["values"]["stepover"]["value"].as_f64().unwrap();
    assert!((stepover - 30.48).abs() < 1e-9, "{auto}");

    // An Area inside the stock: the center would come down beside the stock,
    // the cutter's edge into it.
    add(
        &mut doc,
        json!({"kind": {"type": "facing"}, "tool": 4,
               "inputs": [{"kind": "region", "sketch": "F3", "region": R}]}),
    );
    let refused = last(&doc);
    let why = refused["error"].as_str().expect("an inset area is refused");
    assert!(
        why.contains("Tool 4 is a face mill, which does not cut at its center"),
        "{why}"
    );
    assert!(
        refused.get("toolpath").is_none_or(Value::is_null),
        "{refused}"
    );

    // Cut again 60 mm along X, it would come down on the other copy's stock;
    // 100 mm along it is clear, and the change is noticed.
    let mut patterned = |spacing: f64| {
        command(
            &mut doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
                {"name": "Plates", "operations": [id],
                 "kind": {"type": "linear", "count": 2, "spacing": spacing}}]}}),
        );
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        paths["operations"][0]["error"].as_str().map(str::to_owned)
    };
    assert_eq!(patterned(100.0), None);
    let why = patterned(60.0).expect("the copies are too near");
    assert!(
        why.contains("another copy of the toolpath pattern"),
        "{why}"
    );
}

#[test]
fn a_live_face_mill_keeps_clear_of_the_bar_too() {
    let mut cutter = fly_cutter();
    cutter["mount"] = json!("axial");
    let machine = json!({
        "id": "mill-turn",
        "machine": {
            "name": "Mill-turn", "controller": "fanuc_turning",
            "travel": {"min": [-60, -40, -300], "max": [150, 40, 200]},
            "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
            "max_feed": 5000, "rapid_feed": 20000,
            "lathe": {"turret_stations": 12, "chuck_diameter": 160, "chuck_length": 50,
                      "axes": {"c": true, "live_tools": true}}
        },
        "tools": {"tools": [cutter]}
    });
    let setup = json!({"stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5}});
    let mut doc = block(machine, setup);
    // Over the bar's whole end; over the block's 40 x 30 inside the bar.
    for (inputs, clear) in [
        (json!([]), true),
        (
            json!([{"kind": "region", "sketch": "F1", "region": R}]),
            false,
        ),
    ] {
        add(
            &mut doc,
            json!({"kind": {"type": "facing"}, "tool": 4, "live": "face", "inputs": inputs,
                   "depths": {"bottom": 0}}),
        );
        command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let setups = query(&doc, json!({"query": "cam_setups"}));
        let operations = setups["setups"][0]["operations"].as_array().unwrap();
        let op = operations.last().unwrap();
        if clear {
            assert_eq!(op["state"], "up_to_date", "{op}");
        } else {
            let why = op["error"].as_str().unwrap_or_default();
            assert!(why.contains("Tool 4 is a face mill"), "{op}");
        }
    }
}
