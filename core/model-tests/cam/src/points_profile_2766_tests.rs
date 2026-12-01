// SPDX-License-Identifier: MIT
//! Points profiles of a lathe setup through the JSON api (mitcad#2766,
//! GitHub mitcad/Mitcad#838) on the mock kernel: rows of points with X a
//! diameter and Z from the work zero, an angle in place of a coordinate,
//! a radius or chamfer at a corner. Turn Roughing and Turn Finishing that
//! name one (`turning.profile`) follow it in place of the model's section;
//! one starting behind the part's face is entered at its start as at a
//! limit towards the face, the stock in front left; editing a profile puts
//! the operations out of date; ids and typed values are kept through a
//! save; duplicate ids and missing profiles are refused in words. A setup
//! without bodies turns its bar alone, from the bar's size, the axis and
//! the work zero given.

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

/// A two-axis lathe on a Fanuc control with a turning tool (1).
fn lathe() -> Value {
    json!({
        "id": "lathe",
        "machine": {
            "name": "Lathe",
            "controller": "fanuc_turning",
            "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
            "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
            "max_feed": 5000,
            "rapid_feed": 20000,
            "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
        },
        "tools": {"tools": [
            {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
             "diameter": 20, "flute_length": 3, "length": 30}
        ]}
    })
}

/// The ticket's profile: Ø36 from the face to -6, out to Ø40 at 90
/// degrees (its Z from the angle) with a C1 chamfer on that corner, along
/// to -10 at 180 degrees (its X from the angle).
fn step_rows() -> Value {
    json!([
        {"x": 36, "z": 0},
        {"x": 36, "z": -6},
        {"x": 40, "angle": "90 deg", "corner": 1, "chamfer": true},
        {"z": -10, "angle": 180}
    ])
}

/// A block 40 x 30 x 10 turned about the design's Z through its middle (a
/// part 40 mm across, 10 long), the stock 2 mm over its radius, 1 mm in
/// front of the face and 5 behind it; a roughing (0.2 left) and a finish
/// of the outside.
fn turned() -> Document<MockKernel> {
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
        json!({"cmd": "cam_machine_put", "machine": lathe()}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "lathe": {"program_number": 2001}
        }}),
    );
    for operation in [
        json!({"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1, "stock_to_leave": 0.2}),
        json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    doc
}

/// The ids of the first setup's operations, in order.
fn operation_ids(doc: &Document<MockKernel>) -> Vec<u64> {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_u64().unwrap())
        .collect()
}

/// An operation of a generate's answer.
fn generated_op(generated: &Value, id: u64) -> Value {
    generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == json!(id))
        .unwrap_or_else(|| panic!("{generated}"))
        .clone()
}

/// An operation's toolpath moves as `(x, z)` (work coordinates, x a
/// radius).
fn moves(doc: &Document<MockKernel>, id: u64) -> Vec<(f64, f64)> {
    let paths = query(
        doc,
        json!({"query": "cam_toolpaths", "setup": 1, "operations": [id]}),
    );
    paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap_or_else(|| panic!("{paths}"))
        .iter()
        .map(|m| (m["to"][0].as_f64().unwrap(), m["to"][2].as_f64().unwrap()))
        .collect()
}

/// The smallest radius a toolpath reaches between two Z.
fn lowest(moves: &[(f64, f64)], z: std::ops::RangeInclusive<f64>) -> f64 {
    moves
        .iter()
        .filter(|(_, mz)| z.contains(mz))
        .map(|(x, _)| *x)
        .fold(f64::INFINITY, f64::min)
}

/// The first setup's lathe values replaced by `lathe`.
fn set_lathe(doc: &mut Document<MockKernel>, lathe: Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"lathe": lathe}}),
    );
}

/// A profile with a Ø36 step, a C1 corner and an outward line to Ø40 is
/// kept by the setup and drawn while the panel is open; both operations
/// follow it in place of the model, the roughing leaving its allowance,
/// the finish on the profile; editing it puts both out of date; one
/// starting behind the face is entered at its start (or at a tighter
/// limit), the stock in front left.
#[test]
fn roughing_and_finishing_follow_a_points_profile() {
    let mut doc = turned();
    let ids = operation_ids(&doc);
    let (roughing, finishing) = (ids[0], ids[1]);
    let profiles = |rows: Value| {
        json!({
            "program_number": 2001,
            "profiles": [
                {"id": 1, "name": "Step", "points": rows},
                {"id": 2, "name": "Neck", "points": [
                    {"x": 36, "z": -4}, {"x": 36, "z": -8}, {"x": 44, "z": -8}]}
            ]
        })
    };
    set_lathe(&mut doc, profiles(step_rows()));

    // The contour the panel draws (`cam_points_path`): a rapid to its
    // start, then along the rows, the chamfer cut off: start, the step's
    // foot, the chamfer's two ends, the end.
    let drawn = query(
        &doc,
        json!({"query": "cam_points_path", "setup": 1, "points": step_rows()}),
    );
    let drawn_moves = drawn["toolpath"]["moves"].as_array().unwrap();
    assert_eq!(drawn_moves[0]["kind"], json!("rapid"), "{drawn}");
    assert!(drawn["work"]["origin"].is_array(), "{drawn}");
    assert_eq!(drawn_moves.len(), 5, "{drawn}");
    // Rows that cannot be made: the reason with the row, nothing drawn.
    for (rows, message) in [
        (json!([{"x": 36}]), "The first point needs both X and Z."),
        (
            json!([{"x": 36, "z": 0}, {"x": 40}]),
            "Point 2 needs X and Z, or one of them and the angle of the line to it.",
        ),
        (
            json!([{"x": 36, "z": 0}, {"x": 40, "angle": 180}]),
            "Point 2: a line at 180 degrees never reaches the coordinate given.",
        ),
        (
            json!([{"x": 36, "z": 0}, {"x": 36, "z": -2, "corner": 3},
                   {"x": 46, "z": -2}]),
            "Point 2: the corner's radius (3) does not fit on its lines.",
        ),
    ] {
        let answer = query(
            &doc,
            json!({"query": "cam_points_path", "setup": 1, "points": rows}),
        );
        assert_eq!(answer["error"], json!(message), "{rows}");
        assert!(answer.get("toolpath").is_none(), "{answer}");
    }

    for op in [roughing, finishing] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": op, "changes": {
                "turning": {"profile": 1}}}),
        );
    }
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    for op in [roughing, finishing] {
        let entry = generated_op(&generated, op);
        assert_eq!(entry["state"], json!("up_to_date"), "{entry}");
    }
    // The roughing down to Ø36 and its allowance, the finish to Ø36
    // (radii), in front of the step.
    let rough = lowest(&moves(&doc, roughing), -5.5..=0.5);
    let finish = lowest(&moves(&doc, finishing), -5.5..=0.5);
    assert!((rough - 18.2).abs() < 0.01, "{rough}");
    assert!((finish - 18.0).abs() < 0.01, "{finish}");

    // Editing another profile leaves both up to date.
    set_lathe(
        &mut doc,
        json!({
            "program_number": 2001,
            "profiles": [
                {"id": 1, "name": "Step", "points": step_rows()},
                {"id": 2, "name": "Neck", "points": [
                    {"x": 36, "z": -4}, {"x": 36, "z": -9}, {"x": 44, "z": -9}]}
            ]
        }),
    );
    let setups = query(&doc, json!({"query": "cam_setups"}));
    for op in setups["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    // Editing the profile they follow puts both out of date.
    set_lathe(
        &mut doc,
        profiles(json!([
            {"x": 34, "z": 0}, {"x": 34, "z": -6}, {"x": 40, "z": -6}, {"x": 40, "z": -10}])),
    );
    let setups = query(&doc, json!({"query": "cam_setups"}));
    for op in setups["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("out_of_date"), "{op}");
    }

    // Starting behind the face (at -4): entered there through the limit
    // towards the face, nothing below the stock's surface (radius 22) in
    // front of it; a tighter limit the user gives (-6) counts instead, a
    // looser one (-2) does not.
    for (limit, from) in [(None, -4.0), (Some(-6.0), -6.0), (Some(-2.0), -4.0)] {
        let mut turning = json!({"profile": 2});
        if let Some(limit) = limit {
            turning["limit_from"] = json!(limit);
        }
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": roughing, "changes": {
                "turning": turning,
                "kind": {"type": "turn_rough", "side": "outside", "plunge": "free"}}}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let entry = generated_op(&generated, roughing);
        assert_eq!(entry["state"], json!("up_to_date"), "{entry}");
        let path = moves(&doc, roughing);
        for &(x, z) in &path {
            assert!(
                z <= from + 1e-6 || x >= 22.0 - 1e-9,
                "{limit:?}: ({x}, {z})"
            );
        }
        // It cuts the neck all the same.
        assert!(
            lowest(&path, -8.0..=from) < 22.0 - 1.0,
            "{limit:?}: {path:?}"
        );
    }
}

/// Ids and values are kept as typed through a save; two profiles of one
/// id are refused, and a file with them opens without its CAM, saying
/// why; an operation cannot name a profile its setup does not have, a
/// profile in use is not removed, and a file where one is missing opens
/// with the operation saying so at Generate; only roughings and finishes
/// follow a profile.
#[test]
fn profiles_are_saved_as_typed_and_references_are_checked() {
    let mut doc = turned();
    let ids = operation_ids(&doc);
    let (roughing, finishing) = (ids[0], ids[1]);
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "d", "value": 36},
        ]),
    );
    let rows = json!([
        {"x": "d", "z": 0},
        {"x": "d", "z": "-6 mm"},
        {"x": 40, "angle": "90 deg", "corner": 1, "chamfer": true},
        {"z": -10, "angle": 180}
    ]);
    set_lathe(
        &mut doc,
        json!({"program_number": 2001, "profiles": [{"id": 7, "name": "Step", "points": rows}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": finishing, "changes": {
            "turning": {"profile": 7}}}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = &file["cam"]["setups"][0]["lathe"]["profiles"];
    assert_eq!(kept.as_array().map(Vec::len), Some(1), "{kept}");
    assert_eq!(kept[0]["id"], json!(7), "{kept}");
    assert_eq!(kept[0]["name"], json!("Step"), "{kept}");
    let points = &kept[0]["points"];
    assert_eq!(points[0]["x"], json!("d"), "{kept}");
    assert_eq!(points[1]["z"], json!("-6 mm"), "{kept}");
    assert_eq!(points[2]["angle"], json!("90 deg"), "{kept}");
    assert_eq!(points[2]["corner"].as_f64(), Some(1.0), "{kept}");
    assert_eq!(points[2]["chamfer"], json!(true), "{kept}");
    assert!(points[2].get("z").is_none(), "{kept}");
    assert!(points[3].get("x").is_none(), "{kept}");
    assert_eq!(points[3]["angle"].as_f64(), Some(180.0), "{kept}");
    assert!(points[0].get("chamfer").is_none(), "{kept}");
    let finish_file = file["cam"]["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == json!(finishing))
        .unwrap()
        .clone();
    assert_eq!(finish_file["turning"]["profile"], json!(7), "{finish_file}");
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    reopened.recompute();
    let generated = command(&mut reopened, json!({"cmd": "cam_generate", "setup": 1}));
    // The model-based roughing generates with its saved settings, the
    // finish follows the reopened profile (the parameter's 36).
    for op in [roughing, finishing] {
        let entry = generated_op(&generated, op);
        assert_eq!(entry["state"], json!("up_to_date"), "{entry}");
    }
    let finish = lowest(&moves(&reopened, finishing), -5.5..=0.5);
    assert!((finish - 18.0).abs() < 0.01, "{finish}");

    // Two profiles of one id.
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"lathe": {
                "profiles": [{"id": 7, "name": "A", "points": []},
                             {"id": 7, "name": "B", "points": []}]}}})
        )
        .contains("Two points profiles of a setup have one id."),
    );
    let mut twice = file.clone();
    twice["cam"]["setups"][0]["lathe"]["profiles"] = json!([
        {"id": 7, "name": "A", "points": []}, {"id": 7, "name": "B", "points": []}]);
    let read = Document::from_json(&twice.to_string(), MockKernel::default()).unwrap();
    assert_eq!(
        read.unknown_fields().unreadable_cam.as_deref(),
        Some("Two points profiles of a setup have one id.")
    );

    // A profile the setup does not have, a profile in use removed.
    let missing = "Turn Finishing 1 follows a points profile the setup does not have: choose another geometry for it first.";
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": finishing, "changes": {
                "turning": {"profile": 8}}})
        )
        .contains(missing),
    );
    // The profile in use taken out: refused naming it and its operation
    // (mitcad#2817).
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"lathe": {
                "program_number": 2001}}})
        )
        .contains("Turn Finishing 1 follows the points profile Step: change its Geometry first."),
    );
    // Only roughings and finishes follow one.
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "turn_face"}, "tool": 1, "turning": {"profile": 7}}})
        )
        .contains("only Turn Roughing and Turn Finishing follow a points profile."),
    );
    // A file whose profile is gone opens; the finish says so.
    let mut gone = file.clone();
    gone["cam"]["setups"][0]["lathe"]
        .as_object_mut()
        .unwrap()
        .remove("profiles");
    let mut opened = Document::from_json(&gone.to_string(), MockKernel::default()).unwrap();
    opened.recompute();
    let generated = command(&mut opened, json!({"cmd": "cam_generate", "setup": 1}));
    let entry = generated_op(&generated, finishing);
    assert_eq!(entry["state"], json!("failed"), "{entry}");
    assert_eq!(
        entry["error"],
        json!("The operation's points profile is no longer in the setup: choose another geometry."),
        "{entry}"
    );
    assert_eq!(
        generated_op(&generated, roughing)["state"],
        json!("up_to_date")
    );
}

/// A design without bodies: the lathe setup's bar (its diameter and
/// length, its face the top margin in front of the work zero), the
/// design's Z as the spindle axis and the work zero where it passes the
/// design's origin. Without the bar's size it says what it needs; with
/// it a roughing and a finish following a profile generate, the
/// roughing leaving its allowance, and the simulation compares with the
/// finish's profile; one from the model is refused in words.
#[test]
fn a_bar_without_bodies_turns_a_points_profile() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": lathe()}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "top": 1},
            "lathe": {"program_number": 2001}
        }}),
    );
    let work = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone();
    assert_eq!(
        work["error"],
        json!(
            "The setup has no bodies to turn: give the bar's diameter and length to turn points profiles without a model."
        ),
        "{work}"
    );
    set_lathe(
        &mut doc,
        json!({"program_number": 2001, "stock_diameter": 44, "stock_length": 30,
               "profiles": [{"id": 1, "name": "Step", "points": step_rows()}]}),
    );
    let work = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone();
    let turning = &work["turning"];
    assert_eq!(turning["part"]["stock_radius"], json!(22.0), "{work}");
    assert_eq!(turning["part"]["stock_face"], json!(1.0), "{work}");
    assert_eq!(turning["stock_back"], json!(-29.0), "{work}");
    assert_eq!(work["origin"], json!([0.0, 0.0, 0.0]), "{work}");

    for operation in [
        json!({"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1, "stock_to_leave": 0.2,
               "turning": {"profile": 1}}),
        json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1,
               "turning": {"profile": 1}}),
        json!({"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    let ids = operation_ids(&doc);
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    for op in [ids[0], ids[1]] {
        let entry = generated_op(&generated, op);
        assert_eq!(entry["state"], json!("up_to_date"), "{entry}");
    }
    let from_model = generated_op(&generated, ids[2]);
    assert_eq!(from_model["state"], json!("failed"), "{from_model}");
    assert_eq!(
        from_model["error"],
        json!(
            "The setup has no bodies to turn: choose a points profile as the operation's geometry."
        )
    );
    let rough = lowest(&moves(&doc, ids[0]), -5.5..=0.5);
    let finish = lowest(&moves(&doc, ids[1]), -5.5..=0.5);
    assert!((rough - 18.2).abs() < 0.01, "{rough}");
    assert!((finish - 18.0).abs() < 0.01, "{finish}");

    // Simulated without the refused roughing: compared with the finish's
    // profile, not cut into.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": ids[2]}),
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let simulated = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    let gouges = simulated["gouges"].as_array();
    assert!(
        gouges.is_none_or(|g| g.is_empty()),
        "{}",
        simulated["gouges"]
    );
}
