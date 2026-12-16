// SPDX-License-Identifier: MIT
//! The machine's table (FX1): kept with the machine, given in the setup's
//! work coordinates by `cam_table`, refused in words when it cannot be,
//! and changing neither the toolpaths' state nor the posted program.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn mill(table: Option<Value>) -> Value {
    let mut machine = json!({"id": "mill", "machine": {
        "name": "Mill", "controller": "linuxcnc",
        "travel": {"min": [-800, -500, -400], "max": [0, 0, 0]},
        "spindle": {"min_rpm": 100, "max_rpm": 12000, "nose_diameter": 60, "nose_length": 80},
        "max_feed": 5000, "rapid_feed": 10000},
        "tools": {"tools": [{"number": 1, "shape": {"kind": "flat"}, "diameter": 6,
            "flute_length": 18, "length": 60,
            "cutting": {"spindle_rpm": 8000, "feed": 800, "plunge_feed": 200}}]}});
    if let Some(table) = table {
        machine["machine"]["table"] = table;
    }
    machine
}

fn plate() -> Value {
    json!({"kind": "grid_plate", "size": [1400, 500, 50], "pitch": 50, "first": [25, 25],
           "hole_diameter": 12, "counterbore": [14, 5]})
}

/// A 40 x 30 x 10 box with a facing, the stock the box itself: work zero at
/// its top's front left corner.
fn faced() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": mill(None)},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}},
            {"cmd": "cam_operation_add", "setup": 1,
             "operation": {"kind": {"type": "facing"}, "tool": 1}},
            {"cmd": "cam_generate", "setup": 1},
        ]),
    );
    doc
}

fn table(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_table", "setup": 1}))["table"].clone()
}

#[test]
fn the_table_is_drawn_under_the_stock_or_where_the_machine_has_it() {
    let mut doc = faced();
    assert_eq!(table(&doc), Value::Null);
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": mill(Some(plate()))}),
    );
    let drawn = table(&doc);
    assert_eq!(drawn["kind"], json!("grid_plate"));
    assert_eq!(drawn["placed"], json!("under_stock"));
    // Centred under the stock (X 0 to 40, Y 0 to 30, down to Z-11).
    assert_eq!(drawn["origin"], json!([-680.0, -235.0, -11.0]));
    assert_eq!(
        drawn["boxes"],
        json!([{"min": [-680.0, -235.0, -61.0], "max": [720.0, 265.0, -11.0]}])
    );
    assert_eq!(drawn["holes"].as_array().unwrap().len(), 280);
    assert_eq!(
        drawn["holes"][0],
        json!({"name": "A1", "at": [-655.0, -210.0]})
    );
    // With the table's and the work zero's places on the machine known.
    let mut known = plate();
    known["position"] = json!([-900, -480, -420]);
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": mill(Some(known))},
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {"placement": [-400, -250, -300]}},
        ]),
    );
    let drawn = table(&doc);
    assert_eq!(drawn["placed"], json!("position"));
    assert_eq!(drawn["origin"], json!([-500.0, -230.0, -120.0]));
}

#[test]
fn a_table_leaves_the_toolpaths_up_to_date_and_the_program_as_it_was() {
    let mut doc = faced();
    let state = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0]["state"].clone()
    };
    let post = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_post", "setup": 1}))["text"].clone()
    };
    let (before, text) = (state(&doc), post(&doc));
    assert!(text.as_str().unwrap().contains("G53 G0 Z0"));
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": mill(Some(plate()))}),
    );
    assert_eq!(state(&doc), before);
    assert_eq!(post(&doc), text);
    // Kept with the machine, as given.
    let machines = query(&doc, json!({"query": "cam_machines"}));
    assert_eq!(
        machines["machines"][0]["machine"]["table"]["counterbore"],
        json!([14.0, 5.0])
    );
}

#[test]
fn a_table_that_cannot_be_is_refused_naming_the_machine() {
    let mut doc = faced();
    let mut thin = json!({"kind": "t_slot", "size": [900, 400, 20], "slots": 3, "pitch": 100,
                          "width": 16});
    let refused = doc
        .command(
            &json!({"cmd": "cam_machine_put", "machine": mill(Some(thin.clone()))}).to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("The machine Mill: The table is too thin for its T-slots."),
        "{refused}"
    );
    thin["size"][2] = json!(60);
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": mill(Some(thin))}),
    );
    assert_eq!(table(&doc)["boxes"].as_array().unwrap().len(), 9);
}

/// A design of a table 300 x 200 x 40 with a stop on it, away from the
/// origin, written to a file.
fn table_design(name: &str) -> std::path::PathBuf {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut part = Document::new(kernel);
    command(
        &mut part,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [500, 70],
             "length": 300, "width": 200, "height": 40, "operation": "new_body"}},
        ]),
    );
    let path = mitcad_model::testing::unique_temp_dir("cam-table-part").join(name);
    std::fs::write(&path, part.to_json()).unwrap();
    path
}

#[test]
fn a_part_files_shape_is_the_table_and_is_kept_with_the_machine() {
    let mut doc = faced();
    let path = table_design("My table.mitcad");
    let made = doc.query(
        &json!({"query": "cam_table_from_file", "path": path.display().to_string()}).to_string(),
    );
    let made: Value = serde_json::from_str(&made.unwrap()).unwrap();
    assert_eq!(made["table"]["kind"], json!("part"), "{made}");
    assert_eq!(made["table"]["file"], json!("My table.mitcad"));
    assert_eq!(made["table"]["size"], json!([300.0, 200.0, 40.0]));
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": mill(Some(made["table"].clone()))}),
    );
    // Its file is not needed any more.
    std::fs::remove_file(&path).unwrap();
    let drawn = table(&doc);
    assert_eq!(drawn["kind"], json!("part"));
    // The middle of its top under the middle of the stock (X 20, Y 15, Z-11).
    assert_eq!(drawn["origin"], json!([-130.0, -85.0, -11.0]));
    let v: Vec<f64> = serde_json::from_value(drawn["mesh"]["vertices"].clone()).unwrap();
    let range = |k: usize| {
        v.iter()
            .skip(k)
            .step_by(3)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), c| {
                (lo.min(*c), hi.max(*c))
            })
    };
    assert_eq!(
        [range(0), range(1), range(2)],
        [(-130.0, 170.0), (-85.0, 115.0), (-51.0, -11.0)]
    );

    // A shape that cannot be read, a file that is not there.
    let mut broken = made["table"].clone();
    broken["mesh"]["triangles"] = json!("AAAA");
    let refused = doc
        .command(&json!({"cmd": "cam_machine_put", "machine": mill(Some(broken))}).to_string())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("choose its file again"), "{refused}");
    let missing = doc
        .query(
            &json!({"query": "cam_table_from_file", "path": path.display().to_string()})
                .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        missing.contains("My table.mitcad cannot be read"),
        "{missing}"
    );
}
