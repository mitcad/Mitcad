// SPDX-License-Identifier: MIT
//! Reverse Z on a lathe setup through the JSON api (mitcad#2763, GitHub
//! mitcad/Mitcad#833) on the mock kernel: the block 40 x 30 x 10 standing
//! on the design's Z 0 (turning_tests.rs), turned about the design's Z by
//! two setups that share that spindle axis. The second is reversed: its Z
//! points the other way, so its front (the default work zero) is the
//! block's bottom at the design's Z 0, and the stock's margins (1 mm in
//! front, 5 behind) follow the new ends. A work zero picked on the part is
//! kept by both, each with its own direction. The paths, the program and
//! the simulation are made from that frame; the choice is saved and opened
//! again, and the setup without it keeps its orientation and writes
//! nothing new.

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

/// A two-axis lathe on a Fanuc control: a turning tool and a parting
/// blade.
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
             "diameter": 20, "flute_length": 3, "length": 30},
            {"number": 2, "name": "Parting", "shape": {"kind": "parting", "width": 3},
             "diameter": 20, "flute_length": 25, "length": 30}
        ]}
    })
}

/// The block on the lathe with two setups on the design's Z, the stock
/// 2 mm over the radius, 1 mm in front of the part's front and 5 behind
/// its back: setup 1 as before, setup 2 reversed. Each faces, roughs,
/// finishes and parts off.
fn two_setups() -> Document<MockKernel> {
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
    for lathe in [
        json!({"program_number": 2001}),
        json!({"program_number": 2002, "reverse_z": true}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_setup_add", "setup": {
                "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
                "post": {"canned_cycles": true},
                "lathe": lathe
            }}),
        );
    }
    for setup in [1, 2] {
        for operation in [
            json!({"kind": {"type": "turn_face"}, "tool": 1}),
            json!({"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1, "stock_to_leave": 0.2}),
            json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1}),
            json!({"kind": {"type": "turn_part_off"}, "tool": 2, "turning": {"peck": 3}}),
        ] {
            command(
                &mut doc,
                json!({"cmd": "cam_operation_add", "setup": setup, "operation": operation}),
            );
        }
    }
    doc
}

/// The work of setup `id` (1 or 2) as `cam_setups` gives it.
fn work(doc: &Document<MockKernel>, id: usize) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][id - 1]["work"].clone()
}

fn near(a: &Value, b: f64) -> bool {
    a.as_f64().is_some_and(|a| (a - b).abs() < 1e-9)
}

/// A work Z of the setup's frame as the design's Z (the frame's Z is
/// along the design's Z either way).
fn design_z(work: &Value, z: f64) -> f64 {
    work["origin"][2].as_f64().unwrap() + work["z"][2].as_f64().unwrap() * z
}

/// The turned part's front and back and the stock's front and back, in
/// work Z.
fn ends(work: &Value) -> [f64; 4] {
    let turning = &work["turning"];
    assert!(turning.is_object(), "{work}");
    let outside = turning["part"]["outside"].as_array().unwrap();
    [
        outside.first().unwrap()["z"].as_f64().unwrap(),
        outside.last().unwrap()["z"].as_f64().unwrap(),
        turning["part"]["stock_face"].as_f64().unwrap(),
        turning["stock_back"].as_f64().unwrap(),
    ]
}

fn assert_ends(work: &Value, expected: [f64; 4]) {
    let got = ends(work);
    for (g, e) in got.iter().zip(expected) {
        assert!((g - e).abs() < 1e-9, "{got:?} against {expected:?}: {work}");
    }
}

/// The stock's front and back are at `expected` in the design's Z.
fn assert_stock_in_design(work: &Value, expected: (f64, f64)) {
    let [_, _, face, back] = ends(work);
    let got = (design_z(work, face), design_z(work, back));
    assert!(
        (got.0 - expected.0).abs() < 1e-9 && (got.1 - expected.1).abs() < 1e-9,
        "{got:?} against {expected:?}: {work}"
    );
}

/// Generates the setup, checks every operation came out and the program
/// is written, and simulates it: the work of the simulation is the
/// setup's own, the part turned to its 20 mm radius halfway between its
/// front and back, nothing left where it was parted off just behind its
/// back, the bar's 22 mm further back, nothing gouged and no rapid cut.
fn generates_posts_and_simulates(doc: &mut Document<MockKernel>, id: usize) {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": id}));
    for op in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "setup {id}: {op}");
    }
    let post = query(doc, json!({"query": "cam_post", "setup": id}));
    let text = post["text"].as_str().unwrap();
    assert!(text.contains("G71 "), "setup {id}: {text}");
    assert!(text.contains("G70 P"), "setup {id}: {text}");

    let setup_work = work(doc, id);
    let [front, back, _, _] = ends(&setup_work);
    let sim = query(doc, json!({"query": "cam_simulate", "setup": id}));
    assert_eq!(sim["turning"], json!(true));
    for key in ["origin", "x", "y", "z", "turning"] {
        assert_eq!(sim["work"][key], setup_work[key], "setup {id}: {key}");
    }
    assert!(sim["rapid_cuts"].as_array().unwrap().is_empty(), "{sim}");
    assert!(sim["gouges"].as_array().unwrap().is_empty(), "{sim}");
    assert!(sim["left"].as_f64().unwrap() < 0.01, "{}", sim["left"]);
    let stock = &sim["stock"];
    let zs: Vec<f64> = serde_json::from_value(stock["z"].clone()).unwrap();
    let inner: Vec<f64> = serde_json::from_value(stock["inner"].clone()).unwrap();
    let outer: Vec<f64> = serde_json::from_value(stock["outer"].clone()).unwrap();
    let at = |z: f64| {
        let i = zs
            .iter()
            .position(|v| (v - z).abs() < 0.026)
            .unwrap_or_else(|| panic!("setup {id}: no node at {z}"));
        (inner[i], outer[i])
    };
    let (i, o) = at((front + back) / 2.0);
    assert!(i == 0.0 && (o - 20.0).abs() < 0.01, "setup {id}: {i} {o}");
    let (i, o) = at(back - 1.5);
    assert!(o <= i + 1e-9, "setup {id}: {i} {o}");
    let (_, o) = at(back - 10.0);
    assert!((o - 22.0).abs() < 1e-9, "setup {id}: {o}");
}

/// Reverse Z turns the part from its other end: the axis the other way,
/// the default work zero at the new front, the margins on the new ends;
/// a picked work zero is kept; paths, program and simulation follow; the
/// choice is saved and opened again, and the other setup is as it was.
#[test]
fn reverse_z_turns_the_part_from_its_other_end() {
    let mut doc = two_setups();

    // Setup 1 as before: Z up, the zero at the block's top (Z 10).
    let normal = work(&doc, 1);
    assert_eq!(normal["z"], json!([0.0, 0.0, 1.0]), "{normal}");
    assert!(near(&normal["origin"][2], 10.0), "{normal}");
    assert_ends(&normal, [0.0, -10.0, 1.0, -15.0]);
    assert_stock_in_design(&normal, (11.0, -5.0));

    // Setup 2 reversed: Z down, the zero at the block's bottom (Z 0), the
    // part from 0 to -10, the stock 1 mm below the bottom (the design's
    // Z -1) and 5 above the top (Z 15).
    let reversed = work(&doc, 2);
    assert_eq!(reversed["z"], json!([0.0, 0.0, -1.0]), "{reversed}");
    assert!(near(&reversed["origin"][2], 0.0), "{reversed}");
    assert!(near(
        &reversed["origin"][0],
        normal["origin"][0].as_f64().unwrap()
    ));
    assert!(near(
        &reversed["origin"][1],
        normal["origin"][1].as_f64().unwrap()
    ));
    assert_ends(&reversed, [0.0, -10.0, 1.0, -15.0]);
    assert_stock_in_design(&reversed, (-1.0, 15.0));
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert_eq!(setups["setups"][1]["lathe"]["reverse_z"], json!(true));
    assert!(setups["setups"][0]["lathe"].get("reverse_z").is_none());

    for id in [1, 2] {
        generates_posts_and_simulates(&mut doc, id);
    }

    // A work zero picked on the part at the design's Z 4: kept by both,
    // each along its own Z. Setup 1's front is 6 above it, setup 2's 4
    // below it (in its own Z, 4 in front); the stock stays where the
    // margins put it in the design.
    for id in [1, 2] {
        command(
            &mut doc,
            json!({"cmd": "cam_setup_edit", "setup": id, "changes": {
                "wcs": {"origin": {"kind": "point", "at": {"point": [20, 15, 4]}}}}}),
        );
    }
    let normal = work(&doc, 1);
    assert_eq!(normal["z"], json!([0.0, 0.0, 1.0]), "{normal}");
    assert!(near(&normal["origin"][2], 4.0), "{normal}");
    assert_ends(&normal, [6.0, -4.0, 7.0, -9.0]);
    assert_stock_in_design(&normal, (11.0, -5.0));
    let reversed = work(&doc, 2);
    assert_eq!(reversed["z"], json!([0.0, 0.0, -1.0]), "{reversed}");
    assert!(near(&reversed["origin"][2], 4.0), "{reversed}");
    assert_ends(&reversed, [4.0, -6.0, 5.0, -11.0]);
    assert_stock_in_design(&reversed, (-1.0, 15.0));
    // Made again from the moved zero.
    for id in [1, 2] {
        generates_posts_and_simulates(&mut doc, id);
    }

    // Saved and opened again: setup 2 still reversed, setup 1 not, and
    // only setup 2 writes the choice.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let setups_file = &file["cam"]["setups"];
    assert_eq!(
        setups_file[1]["lathe"]["reverse_z"],
        json!(true),
        "{setups_file}"
    );
    assert!(
        setups_file[0]["lathe"].get("reverse_z").is_none(),
        "{setups_file}"
    );
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    reopened.recompute();
    assert_eq!(work(&reopened, 1), work(&doc, 1));
    assert_eq!(work(&reopened, 2), work(&doc, 2));
    let reversed = work(&reopened, 2);
    assert_eq!(reversed["z"], json!([0.0, 0.0, -1.0]), "{reversed}");
    assert_ends(&reversed, [4.0, -6.0, 5.0, -11.0]);

    // Cleared: setup 2 is turned as setup 1 again, and writes nothing.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 2, "changes": {
            "lathe": {"program_number": 2002}}}),
    );
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert!(setups["setups"][1]["lathe"].get("reverse_z").is_none());
    let cleared = work(&doc, 2);
    assert_eq!(cleared["z"], json!([0.0, 0.0, 1.0]), "{cleared}");
    assert_ends(&cleared, [6.0, -4.0, 7.0, -9.0]);
}

/// A file written before Reverse Z (no `reverse_z` in its lathe setup)
/// opens with the setup turned as it was, and is written back unchanged.
#[test]
fn a_lathe_setup_without_reverse_z_keeps_its_orientation() {
    let mut doc = two_setups();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 2, "changes": {
            "lathe": {"program_number": 2002}}}),
    );
    let saved = doc.to_json();
    assert!(!saved.contains("reverse_z"), "{saved}");
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    reopened.recompute();
    for id in [1, 2] {
        let work = work(&reopened, id);
        assert_eq!(work["z"], json!([0.0, 0.0, 1.0]), "{work}");
        assert!(near(&work["origin"][2], 10.0), "{work}");
        assert_ends(&work, [0.0, -10.0, 1.0, -15.0]);
    }
}
