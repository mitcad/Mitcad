// SPDX-License-Identifier: MIT
//! Save as My Post for MillenniumOS and Estlcam (mitcad#2880, follow-up of
//! mitcad#2838) through the JSON api on the mock kernel: a router on each
//! copies its built-in post and writes the same program with the copy (on
//! MillenniumOS with its tool table, the drilling cycles and the probing
//! of the work zero; on Estlcam in millimeters and inches with its notices
//! by the units), `cam_dialects` says which posts probe the work zero, an
//! edit of the tool table is written, and the copy of Estlcam refuses
//! another work offset than G54 in words.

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

fn query_refused(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

/// A router on `controller` with a 6 mm flat end mill (1) and a 5 mm
/// drill (2), changed by hand.
fn router(controller: &str) -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Bench router",
            "controller": controller,
            "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 18, "length": 25,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
            {"number": 2, "name": "5 mm drill", "shape": {"kind": "drill", "point_angle": 118},
             "diameter": 5, "flute_length": 15, "length": 25,
             "cutting": {"spindle_rpm": 10000, "feed": 400, "plunge_feed": 200}}
        ]}
    })
}

/// A 40 x 30 block 10 high on a router on `controller`: an outside contour
/// and a hole at (20, 15), drilled as the controller's canned cycle; the
/// setup `setup` (its options).
fn milled(controller: &str, setup: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router(controller)}),
    );
    command(&mut doc, json!({"cmd": "cam_setup_add", "setup": setup}));
    for operation in [
        json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
               "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
               "depths": {"bottom": -11}}),
        json!({"kind": {"type": "drill"}, "tool": 2,
               "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
               "depths": {"bottom": -11}}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    doc
}

/// Save as My Post: the copy of `dialect` put into the design; its
/// controller and the post.
fn save_as_my_post(doc: &mut Document<MockKernel>, dialect: &str, name: &str) -> (String, Value) {
    let template = query(
        doc,
        json!({"query": "cam_my_post_template", "dialect": dialect, "name": name}),
    );
    assert_eq!(template["lathe"], json!(false));
    let id = template["id"].as_str().unwrap().to_owned();
    let put = command(
        doc,
        json!({"cmd": "cam_my_post_put", "id": id, "post": template["post"]}),
    );
    assert_eq!(put["version"], json!(1));
    (
        put["controller"].as_str().unwrap().to_owned(),
        template["post"].clone(),
    )
}

fn text(post: &Value) -> String {
    post["text"].as_str().unwrap().to_owned()
}

fn dialect_entry(doc: &Document<MockKernel>, id: &str) -> Value {
    let dialects = query(doc, json!({"query": "cam_dialects"}));
    dialects["dialects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == json!(id))
        .cloned()
        .unwrap_or_else(|| panic!("{id} not in {dialects}"))
}

#[test]
fn a_millenniumos_copy_writes_its_tool_table_cycles_and_probing() {
    let mut doc = milled(
        "millenniumos",
        json!({"stock": {"kind": "around_bodies", "top": 1}, "work_offset": 2,
               "probe_work_zero": true, "post": {"canned_cycles": true}}),
    );
    let builtin = text(&query(&doc, json!({"query": "cam_post", "setup": 1})));
    assert!(
        builtin.contains(
            "\nM4000 P1 R3 S\"6 mm flat end mill\"\nM4000 P2 R2.5 S\"5 mm drill\"\nG28\n"
        ),
        "{builtin}"
    );
    assert!(builtin.contains("\nG6600 W2\nG55\n"), "{builtin}");
    // The hole as MillenniumOS' cycle, one whole line per hole.
    assert!(
        builtin
            .lines()
            .any(|l| ["G81 ", "G83 ", "G73 "].iter().any(|c| l.starts_with(c))),
        "{builtin}"
    );
    let (controller, post) = save_as_my_post(&mut doc, "millenniumos", "Shop MillenniumOS");
    assert_eq!(controller, "my:shop-millenniumos");
    assert_eq!(post["base"], json!("millenniumos"));
    assert_eq!(
        post["milling"]["tool_table"],
        json!(["M4000 P{tool} R{radius} S\"{name_q}\""])
    );
    // Both probe the work zero, as the setup panel's option needs to know.
    assert_eq!(
        dialect_entry(&doc, "millenniumos")["probes_work_zero"],
        json!(true)
    );
    assert_eq!(
        dialect_entry(&doc, &controller),
        json!({"id": controller, "label": "Shop MillenniumOS", "extension": "gcode",
               "my_post": true, "version": 1, "probes_work_zero": true})
    );
    assert!(
        dialect_entry(&doc, "grbl")
            .get("probes_work_zero")
            .is_none()
    );
    // The same program with the copy, in millimeters and in inches.
    for units in ["millimetres", "inches"] {
        let builtin = text(&query(
            &doc,
            json!({"query": "cam_post", "setup": 1, "units": units}),
        ));
        let mine = text(&query(
            &doc,
            json!({"query": "cam_post", "setup": 1, "dialect": controller, "units": units}),
        ));
        assert_eq!(mine, builtin, "{units}");
    }
    // An edit of the tool table is written.
    let mut edited = post.clone();
    edited["milling"]["tool_table"] = json!(["M4000 P{tool} R{radius} S\"{name_q}\" D{diameter}"]);
    command(
        &mut doc,
        json!({"cmd": "cam_my_post_put", "id": "shop-millenniumos", "post": edited}),
    );
    let written = text(&query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "dialect": controller}),
    ));
    assert!(
        written.contains("\nM4000 P1 R3 S\"6 mm flat end mill\" D6\n"),
        "{written}"
    );
    // Without the probing's lines the copy refuses the setup's probing.
    let mut without = post.clone();
    without["milling"]["probe"] = json!([]);
    command(
        &mut doc,
        json!({"cmd": "cam_my_post_put", "id": "shop-millenniumos", "post": without}),
    );
    assert!(
        dialect_entry(&doc, &controller)
            .get("probes_work_zero")
            .is_none()
    );
    assert_eq!(
        query_refused(
            &doc,
            json!({"query": "cam_post", "setup": 1, "dialect": controller})
        ),
        "This post has no command for probing the work zero."
    );
}

#[test]
fn an_estlcam_copy_writes_its_notices_and_keeps_one_work_zero() {
    let mut doc = milled(
        "estlcam",
        json!({"stock": {"kind": "around_bodies", "top": 1}}),
    );
    let (controller, post) = save_as_my_post(&mut doc, "estlcam", "");
    assert_eq!(controller, "my:my-estlcam");
    assert_eq!(post["name"], json!("My Estlcam"));
    assert_eq!(post["milling"]["one_work_zero"], json!(true));
    for units in ["millimetres", "inches"] {
        let builtin = text(&query(
            &doc,
            json!({"query": "cam_post", "setup": 1, "units": units}),
        ));
        let mine = text(&query(
            &doc,
            json!({"query": "cam_post", "setup": 1, "dialect": controller, "units": units}),
        ));
        assert_eq!(mine, builtin, "{units}");
        assert!(
            mine.contains("(Set Estlcam to these units before running it.)\n"),
            "{mine}"
        );
    }
    // The machine writes with the copy; another work offset is refused in
    // words, the controller kept.
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router(&controller)}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"work_offset": 2}}),
    );
    assert_eq!(
        query_refused(&doc, json!({"query": "cam_post", "setup": 1})),
        "This post has one work zero, set in its controller; choose G54 as the setup's work \
         offset."
    );
    let machines = query(&doc, json!({"query": "cam_machines"}));
    assert_eq!(
        machines["machines"][0]["machine"]["controller"],
        json!(controller)
    );
}
