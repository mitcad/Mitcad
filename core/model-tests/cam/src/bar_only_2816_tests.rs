// SPDX-License-Identifier: MIT
//! A lathe setup without bodies end to end (mitcad#2816, GitHub
//! mitcad/Mitcad#853) on the mock kernel: an empty design, New Setup with
//! the stock around the bodies (none), a 30 mm bar 60 mm long with 1 mm
//! to face; a stepped pin typed as a points profile; Turn Facing, Turn
//! Roughing and Turn Finishing; Generate, post and Simulate. A tube starts
//! with its bore and is bored to a bore profile; a bar no longer than its
//! top margin and a missing bar size are refused in words.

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

/// A two-axis lathe on a Fanuc control: a turning tool (1) and a boring
/// bar 8 mm thick (3).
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
            {"number": 3, "name": "Boring", "shape": {"kind": "boring", "nose_radius": 0.4},
             "diameter": 8, "flute_length": 2, "length": 40}
        ]}
    })
}

/// The reporter's stepped pin, six rows: Ø20 from the face with a C1
/// chamfer at its corner to Z -25, Ø26 to -40, out to the bar (Ø30).
fn pin() -> Value {
    json!([
        {"x": 0, "z": 0},
        {"x": 20, "z": 0, "corner": 1, "chamfer": true},
        {"x": 20, "z": -25},
        {"x": 26, "z": -25},
        {"x": 26, "z": -40},
        {"x": 30, "z": -40}
    ])
}

/// A counterbore in a tube with a 10 mm bore: Ø16 from the face to Z -12,
/// then in to the tube's bore.
fn counterbore() -> Value {
    json!([{"x": 16, "z": 0}, {"x": 16, "z": -12}, {"x": 10, "z": -12}])
}

/// An empty design with the lathe and a setup on the bar alone (30 mm,
/// 60 long, 1 mm top margin, canned cycles), `lathe` added to its lathe
/// values, and `operations` added to it in order.
fn empty_design(lathe_values: Value, operations: &[Value]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": lathe()}),
    );
    let mut values = json!({"program_number": 3001, "stock_diameter": 30, "stock_length": 60});
    for (key, value) in lathe_values.as_object().unwrap() {
        values[key] = value.clone();
    }
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "top": 1},
            "post": {"canned_cycles": true},
            "lathe": values
        }}),
    );
    for operation in operations {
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

/// The points an operation's toolpath runs through as `(x, z)` (work
/// coordinates, x a radius): each move's end, and points at most 0.05 mm
/// apart along the straight line to it from the move before.
fn path_points(doc: &Document<MockKernel>, id: u64) -> Vec<(f64, f64)> {
    let paths = query(
        doc,
        json!({"query": "cam_toolpaths", "setup": 1, "operations": [id]}),
    );
    let moves = paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap_or_else(|| panic!("{paths}"));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for m in moves {
        let to = (m["to"][0].as_f64().unwrap(), m["to"][2].as_f64().unwrap());
        if let Some(&from) = out.last() {
            let length = (to.0 - from.0).hypot(to.1 - from.1);
            let n = ((length / 0.05).ceil() as usize).clamp(1, 100_000);
            for k in 1..n {
                let t = k as f64 / n as f64;
                out.push((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t));
            }
        }
        out.push(to);
    }
    out
}

/// The smallest radius a toolpath reaches between two Z.
fn lowest(points: &[(f64, f64)], z: std::ops::RangeInclusive<f64>) -> f64 {
    points
        .iter()
        .filter(|(_, pz)| z.contains(pz))
        .map(|(x, _)| *x)
        .fold(f64::INFINITY, f64::min)
}

/// The largest radius a toolpath reaches between two Z.
fn highest(points: &[(f64, f64)], z: std::ops::RangeInclusive<f64>) -> f64 {
    points
        .iter()
        .filter(|(_, pz)| z.contains(pz))
        .map(|(x, _)| *x)
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Every operation of a generate's answer up to date.
fn all_up_to_date(generated: &Value) {
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    assert!(!ops.is_empty(), "{generated}");
    for op in ops {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
}

/// The 3D stock of a simulation: cut, its surface a mesh, compared with
/// the profiles followed and not cut into.
fn solid_not_gouged(simulated: &Value) {
    let solid = &simulated["solid"];
    let triangles = solid["mesh"]["triangles"].as_array().unwrap();
    assert!(!triangles.is_empty(), "{}", solid["cubes"]);
    let (initial, volume) = (
        solid["initial"].as_f64().unwrap(),
        solid["volume"].as_f64().unwrap(),
    );
    assert!(volume < initial, "{initial} {volume}");
    assert_eq!(solid["gouge"], json!(0.0), "{}", solid["gouges"]);
    // Compared with the profiles, not with an empty part: what is left
    // over them is a sliver, not the whole stock.
    let left = solid["left"].as_f64().unwrap();
    assert!(left < 50.0, "{left} of {volume}");
}

/// GitHub mitcad/Mitcad#853's job on an empty design: the facing ends at
/// Z 0 over the centre; the roughing leaves its allowance on Ø20 and Ø26
/// and the finish is on them; the post gives a program with the roughing
/// and finishing cycles; the simulation compares with the profile and
/// reports no gouges, in the section and in 3D.
#[test]
fn a_stepped_pin_is_faced_turned_posted_and_simulated_without_a_model() {
    let mut doc = empty_design(
        json!({"profiles": [{"id": 1, "name": "Pin", "points": pin()}]}),
        &[
            json!({"kind": {"type": "turn_face"}, "tool": 1}),
            json!({"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1,
                   "stock_to_leave": 0.2, "turning": {"profile": 1}}),
            json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1,
                   "turning": {"profile": 1}}),
        ],
    );
    // The bar alone: its face at the work zero, 1 mm to face in front of
    // it, its back 60 mm behind the stock's face.
    let work = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone();
    let turning = &work["turning"];
    assert!(work["error"].is_null(), "{work}");
    assert_eq!(turning["part"]["stock_radius"], json!(15.0), "{work}");
    assert_eq!(turning["part"]["stock_face"], json!(1.0), "{work}");
    assert_eq!(turning["stock_back"], json!(-59.0), "{work}");
    assert_eq!(work["origin"], json!([0.0, 0.0, 0.0]), "{work}");

    let ids = operation_ids(&doc);
    let (facing, roughing, finishing) = (ids[0], ids[1], ids[2]);
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    all_up_to_date(&generated);

    // The facing: its last pass at Z 0, across the centre; nothing cut
    // behind Z 0.
    let face = path_points(&doc, facing);
    assert!(
        face.iter().any(|(x, z)| z.abs() < 1e-9 && *x < 0.0),
        "{face:?}"
    );
    let deepest = face.iter().map(|(_, z)| *z).fold(f64::INFINITY, f64::min);
    assert!(deepest > -1e-9, "{deepest}");

    // The roughing 0.2 over Ø20 and Ø26 (radii 10 and 13), the finish on
    // them.
    let (rough, finish) = (path_points(&doc, roughing), path_points(&doc, finishing));
    assert!(
        (lowest(&rough, -24.0..=-2.0) - 10.2).abs() < 0.01,
        "{rough:?}"
    );
    assert!(
        (lowest(&finish, -24.0..=-2.0) - 10.0).abs() < 0.01,
        "{finish:?}"
    );
    assert!(
        (lowest(&rough, -39.0..=-26.0) - 13.2).abs() < 0.01,
        "{rough:?}"
    );
    assert!(
        (lowest(&finish, -39.0..=-26.0) - 13.0).abs() < 0.01,
        "{finish:?}"
    );
    // Neither goes below the profile anywhere along it.
    assert!(lowest(&finish, -40.0..=-25.5) > 13.0 - 0.01, "{finish:?}");

    // The post: a program of the setup with the roughing and finishing
    // cycles.
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = post["text"].as_str().unwrap_or_else(|| panic!("{post}"));
    assert!(text.contains("O3001"), "{text}");
    assert!(text.contains("G71 "), "{text}");
    assert!(text.contains("G70 "), "{text}");
    assert!(text.contains("M30"), "{text}");

    // Simulate: compared with the pin's profile, no gouge, no rapid
    // through the stock, nothing left but the nose's radius in the
    // shoulders' corners.
    let simulated = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(simulated["turning"], json!(true), "{simulated}");
    assert!(
        simulated["gouges"].as_array().unwrap().is_empty(),
        "{}",
        simulated["gouges"]
    );
    assert!(
        simulated["rapid_cuts"].as_array().unwrap().is_empty(),
        "{}",
        simulated["rapid_cuts"]
    );
    let left = simulated["left"].as_f64().unwrap();
    assert!(left < 0.5, "{left} at {}", simulated["left_at"]);
    solid_not_gouged(&simulated);
}

/// A tube (Stock Bore 10): the part starts with its bore at the face, the
/// facing ends inside the bore, never over the centre; a boring bar
/// roughs and finishes a counterbore profile, and the simulation compares
/// the bore with that profile (behind it with the tube's own bore): no
/// gouge, in the section and in 3D.
#[test]
fn a_tube_starts_with_its_bore_and_is_bored_to_a_profile() {
    let mut doc = empty_design(
        json!({"stock_bore": 10,
               "profiles": [{"id": 2, "name": "Counterbore", "points": counterbore()}]}),
        &[
            json!({"kind": {"type": "turn_face"}, "tool": 1}),
            json!({"kind": {"type": "turn_rough", "side": "inside"}, "tool": 3,
                   "stock_to_leave": 0.2, "turning": {"profile": 2}}),
            json!({"kind": {"type": "turn_finish", "side": "inside"}, "tool": 3,
                   "turning": {"profile": 2}}),
        ],
    );
    let work = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone();
    let part = &work["turning"]["part"];
    assert!(work["error"].is_null(), "{work}");
    assert_eq!(part["stock_inner_radius"], json!(5.0), "{work}");
    let xz = |v: &Value| (v["x"].as_f64().unwrap(), v["z"].as_f64().unwrap());
    let inside: Vec<(f64, f64)> = part["inside"].as_array().unwrap().iter().map(xz).collect();
    assert_eq!(inside, vec![(5.0, 0.0), (5.0, -59.0)], "{work}");
    assert_eq!(xz(&part["outside"][0]), (5.0, 0.0), "{work}");

    let ids = operation_ids(&doc);
    let (facing, roughing, finishing) = (ids[0], ids[1], ids[2]);
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    all_up_to_date(&generated);

    // The facing at Z 0 ends inside the bore (5 less the 2 mm clearance).
    let face = path_points(&doc, facing);
    let inmost = face.iter().map(|(x, _)| *x).fold(f64::INFINITY, f64::min);
    assert!((inmost - 3.0).abs() < 1e-6, "{face:?}");

    // The counterbore (radius 8): roughed 0.2 inside it, finished on it.
    let (rough, finish) = (path_points(&doc, roughing), path_points(&doc, finishing));
    assert!(
        (highest(&rough, -11.0..=-1.0) - 7.8).abs() < 0.01,
        "{rough:?}"
    );
    assert!(
        (highest(&finish, -11.0..=-1.0) - 8.0).abs() < 0.01,
        "{finish:?}"
    );
    // Nothing bored behind the counterbore's floor.
    assert!(highest(&finish, -59.0..=-12.5) <= 5.0 + 1e-6, "{finish:?}");

    // Simulate: the bore against the counterbore profile; the tube's bore
    // behind it is not read as cut into.
    let simulated = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert!(
        simulated["gouges"].as_array().unwrap().is_empty(),
        "{}",
        simulated["gouges"]
    );
    assert!(
        simulated["rapid_cuts"].as_array().unwrap().is_empty(),
        "{}",
        simulated["rapid_cuts"]
    );
    let left = simulated["left"].as_f64().unwrap();
    assert!(left < 0.5, "{left} at {}", simulated["left_at"]);
    solid_not_gouged(&simulated);
}

/// What the setup needs is said in words: the bar's diameter and length
/// without a model, a bar longer than its top margin, a work zero in
/// front of the part; a valid bar has no error.
#[test]
fn a_setup_without_a_model_says_what_its_bar_needs() {
    let mut doc = empty_design(json!({}), &[]);
    let set = |doc: &mut Document<MockKernel>, changes: Value| {
        command(
            doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": changes}),
        );
    };
    let error = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_setups"}))["setups"][0]["work"]["error"].clone()
    };
    assert!(error(&doc).is_null(), "{}", error(&doc));

    let missing = json!(
        "The setup has no bodies to turn: give the bar's diameter and length to turn points profiles without a model."
    );
    set(&mut doc, json!({"lathe": {"program_number": 3001}}));
    assert_eq!(error(&doc), missing);
    set(
        &mut doc,
        json!({"lathe": {"program_number": 3001, "stock_diameter": 30}}),
    );
    assert_eq!(error(&doc), missing);

    let short = json!(
        "The bar must be longer than the stock in front of its face: make Bar Length longer than Top Margin."
    );
    for length in [1.0, 0.5] {
        set(
            &mut doc,
            json!({"lathe": {"program_number": 3001, "stock_diameter": 30, "stock_length": length}}),
        );
        assert_eq!(error(&doc), short, "{length}");
    }

    set(
        &mut doc,
        json!({"lathe": {"program_number": 3001, "stock_diameter": 30, "stock_length": 60},
               "wcs": {"origin": {"kind": "part_back"}}}),
    );
    assert_eq!(
        error(&doc),
        json!(
            "With the work zero at the back of the part, a setup without bodies has no part to turn: put the work zero at the front of the part or of the stock."
        )
    );
    set(
        &mut doc,
        json!({"wcs": {"origin": {"kind": "stock_front"}}}),
    );
    assert!(error(&doc).is_null(), "{}", error(&doc));

    // An operation of a setup that cannot be made fails with its words.
    set(
        &mut doc,
        json!({"lathe": {"program_number": 3001, "stock_diameter": 30, "stock_length": 1},
               "wcs": {"origin": {"kind": "part_front"}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": {"kind": {"type": "turn_face"}, "tool": 1}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("failed"), "{op}");
    assert_eq!(op["error"], short, "{op}");
}
