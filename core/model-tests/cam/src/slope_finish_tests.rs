// SPDX-License-Identifier: MIT
//! Slope Finishing through the JSON api on the mock kernel: a block whose
//! whole top is a dome finished by rows and levels, Simulate finding no
//! gouge and only the cusps left; the kind kept as given, the stock not
//! roughed said, faces to avoid.
//!
//! The mock kernel meshes the block as its box: the test gives it the
//! dome's mesh (`shape_meshes`), which the toolpaths and Simulate's part
//! both read.

use serde_json::{Value, json};

use mitcad_model::cam::engine::toolpath::{Move, P3, move_points};
use mitcad_model::exchange::TriangleMesh;
use mitcad_model::testing::MockKernel;
use mitcad_model::{BodyUid, Document};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The dome over the 20 x 16 block: a sphere of this radius, its top in
/// the block's middle at z = 10.
const SPHERE_RADIUS: f64 = 25.0;
/// The stock round the block (mm).
const SIDE: f64 = 4.0;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The dome over the block, a grid of 2 mm.
fn dome_mesh() -> TriangleMesh {
    let (nx, ny) = (10u32, 8u32);
    let mut mesh = TriangleMesh::default();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (f64::from(i) * 2.0, f64::from(j) * 2.0);
            let r2 = (x - 10.0).powi(2) + (y - 8.0).powi(2);
            let z = 10.0 - SPHERE_RADIUS + (SPHERE_RADIUS * SPHERE_RADIUS - r2).sqrt();
            mesh.vertices.push([x, y, z]);
        }
    }
    let at = |i: u32, j: u32| j * (nx + 1) + i;
    for j in 0..ny {
        for i in 0..nx {
            mesh.triangles
                .push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            mesh.triangles
                .push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    mesh
}

/// The domed block (F2.b0), a router with a ball (1) and a flat end mill (2)
/// of 6 mm and a setup.
fn domed() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 16},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "router",
                "machine": {"name": "Bench router", "controller": "grbl",
                    "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
                "tools": {"tools": [
                    {"number": 1, "name": "6 mm ball end mill", "shape": {"kind": "ball"}, "diameter": 6,
                     "flute_length": 18, "length": 25,
                     "cutting": {"spindle_rpm": 18000, "feed": 1500, "plunge_feed": 400}},
                    {"number": 2, "shape": {"kind": "flat"}, "diameter": 6, "flute_length": 18, "length": 25,
                     "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}]}}},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "side": SIDE, "top": 1}}},
        ]),
    );
    let body: BodyUid = serde_json::from_value(json!("F2.b0")).unwrap();
    let shape = doc.body_shape(body).unwrap().clone();
    doc.kernel()
        .shape_meshes
        .borrow_mut()
        .insert(shape.history.clone(), dome_mesh());
    doc
}

fn add(operation: Value) -> Value {
    json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation})
}

fn operation(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0].clone()
}

/// Generates the one operation and gives its state and notes.
fn generated(doc: &mut Document<MockKernel>) -> Value {
    let answer = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    answer["setups"][0]["operations"][0].clone()
}

#[test]
fn a_dome_finished_by_rows_and_levels_simulates_without_a_gouge() {
    // The dome is 31 degrees steep at the block's corners: a split of 15
    // gives it both kinds of pass, the one left out loops nearly alone.
    let mut before = 0;
    for split in [None, Some(15.0)] {
        let mut doc = domed();
        // Level by level: a spiral has no two moves at one height.
        let mut kind = json!({"type": "slope_finish", "cusp": 0.02, "overlap": 0.7,
                              "spiral_steep": false});
        if let Some(split) = split {
            kind["slope"] = json!(split);
        }
        command(
            &mut doc,
            add(json!({"kind": kind, "tool": 1, "depths": {"step_down": 0.18}})),
        );
        let op = operation(&doc);
        assert_eq!(op["name"], json!("Slope Finishing 1"));
        assert_eq!(op["kind"], kind);
        let op = generated(&mut doc);
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
        let levels =
            query(&doc, json!({"query": "cam_toolpaths", "setup": 1}))["operations"][0]["toolpath"]
                ["moves"]
                .as_array()
                .unwrap()
                .windows(2)
                .filter(|w| {
                    let to = |k: usize, a: usize| w[k]["to"][a].as_f64().unwrap();
                    w[1]["kind"] == json!("line")
                        && (to(0, 2) - to(1, 2)).abs() < 1e-9
                        && (to(0, 0) - to(1, 0)).abs() > 0.01
                        && (to(0, 1) - to(1, 1)).abs() > 0.01
                })
                .count();
        assert!(levels > 2 * before, "{levels} moves round it, {before}");
        before = levels;
        let sim = query(
            &doc,
            json!({"query": "cam_simulate", "setup": 1, "result": "remaining", "tolerance": 0.05}),
        );
        let left = &sim["remaining"];
        assert_eq!(sim["rapid_cuts"], json!([]), "{split:?}");
        assert_eq!(left["gouge"], json!(0.0), "{split:?}: {left}");
        assert!(left["max"].as_f64().unwrap() <= 0.05, "{split:?}: {left}");
        assert!(sim["removed"].as_f64().unwrap() > 300.0, "{split:?}");
    }
}

/// What Generate warns of in the setup's findings of the kind `stock`.
fn stock_warnings(answer: &Value) -> Vec<String> {
    answer["setups"][0]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["kind"] == json!("stock"))
        .map(|f| f["message"].as_str().unwrap().to_owned())
        .collect()
}

/// A Slope Finishing of the dome, its kind with `more`.
fn slope_with(more: Value) -> Value {
    let mut kind = json!({"type": "slope_finish"});
    for (k, v) in more.as_object().unwrap() {
        kind[k] = v.clone();
    }
    json!({"kind": kind, "tool": 1})
}

/// Stock that nothing roughed is said first by Generate and with the program
/// by Post Process, and holds nothing.
#[test]
fn stock_not_roughed_is_said_first_and_holds_nothing() {
    let mut doc = domed();
    let cutting = |rpm: u32| json!({"spindle_rpm": rpm, "feed": 1500, "plunge_feed": 400});
    let mut op = slope_with(json!({}));
    // Faster than the machine's spindle turns.
    op["cutting"] = cutting(30000);
    let id = command(&mut doc, add(op))["operation"].clone();
    let generate =
        |doc: &mut Document<MockKernel>| command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    // 1 mm of stock stands on the dome's top, 4.5 mm at its corners.
    let answer = generate(&mut doc);
    let findings = answer["setups"][0]["findings"].as_array().unwrap();
    assert!(findings.len() >= 2, "{answer}");
    assert_eq!(findings[0]["kind"], json!("stock"), "{answer}");
    assert_eq!(findings[0]["operation"], json!(0), "{answer}");
    let said = stock_warnings(&answer);
    assert_eq!(said.len(), 1, "{answer}");
    assert!(
        said[0].starts_with(
            "Slope Finishing 1: not roughed before it: more than 3 mm of stock stands over the tool, the most at X"
        ) && said[0].ends_with(" mm). It is cut all the same."),
        "{said:?}"
    );
    // Said again though nothing is computed again.
    assert_eq!(stock_warnings(&generate(&mut doc)), said);
    // The program is held for its speed, not for the stock.
    let post = |doc: &Document<MockKernel>, check: bool| {
        query(
            doc,
            json!({"query": "cam_post", "setup": 1, "check": check}),
        )
    };
    let held = post(&doc, true);
    assert_eq!(held["blocked"], json!(true), "{held}");
    let checks = held["checks"].as_array().unwrap();
    assert!(checks.iter().all(|c| c["kind"] != "stock"), "{held}");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"cutting": cutting(18000)}}),
    );
    for check in [true, false] {
        let written = post(&doc, check);
        assert!(written["text"].is_string(), "{written}");
        assert_eq!(written["warnings"], json!(said), "checked: {check}");
    }
}

/// A roughing that ended too high is said too, one that did its work is not,
/// and the toolpath is the same behind both.
#[test]
fn a_roughing_that_stopped_too_high_is_said() {
    let mut doc = domed();
    let depths = |bottom: Value| json!({"step_down": 1, "bottom": bottom});
    let rough = command(
        &mut doc,
        add(json!({
            "kind": {"type": "roughing_3d"}, "tool": 2, "stock_to_leave": 0.3,
            "axial_stock_to_leave": 0.3, "depths": depths(json!(-0.9))})),
    )["operation"]
        .clone();
    command(&mut doc, add(slope_with(json!({}))));
    let made = |doc: &mut Document<MockKernel>| {
        let answer = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
        let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
        (
            stock_warnings(&answer),
            paths["operations"][1]["toolpath"].clone(),
        )
    };
    let (high, path) = made(&mut doc);
    assert_eq!(high.len(), 1, "{high:?}");
    assert!(
        high[0].starts_with(
            "Slope Finishing 1: the roughing before it leaves more than 3 mm of stock over the tool, the most at X"
        ),
        "{high:?}"
    );
    // To its full depth: the finishing stays up to date.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": rough,
               "changes": {"depths": depths(Value::Null)}}),
    );
    let listed = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"].clone();
    assert_eq!(listed[1]["state"], json!("up_to_date"), "{listed}");
    let (whole, same) = made(&mut doc);
    assert!(whole.is_empty(), "{whole:?}");
    assert_eq!(same, path);
    // A pattern of the finishing alone: its other copy was never roughed.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
            {"name": "Domes", "operations": [listed[1]["id"]],
             "kind": {"type": "linear", "count": 2}}]}}),
    );
    let (copies, _) = made(&mut doc);
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(copies[0].contains("in the pattern Domes"), "{copies:?}");
}

/// How often the cutting moves come by the middles of the dome's squares,
/// one count for each face of the block: the mock kernel gives the faces
/// the squares in turn.
fn squares_cut(doc: &Document<MockKernel>) -> [usize; 6] {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let mut places: Vec<[f64; 2]> = Vec::new();
    let mut at: Option<P3> = None;
    for m in paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
    {
        let m: Move = serde_json::from_value(m.clone()).unwrap();
        // (The ways from cut to cut run faster, over what stands.)
        let cuts = match m {
            Move::Line { feed, .. } | Move::Arc { feed, .. } => feed <= 1500.0,
            Move::Rapid { .. } => false,
        };
        if let Some(mut a) = at.filter(|_| cuts) {
            for to in move_points(a, &m, 0.01) {
                let long = (to[0] - a[0]).hypot(to[1] - a[1]);
                let n = (long / 0.1).ceil().max(1.0);
                places.extend((0..=n as usize).map(|k| {
                    let t = k as f64 / n;
                    [a[0] + (to[0] - a[0]) * t, a[1] + (to[1] - a[1]) * t]
                }));
                a = to;
            }
        }
        at = Some(m.to());
    }
    let mut hits = [0; 6];
    for square in 0..80 {
        // The ball of 3 mm touches the dome there from farther out.
        let out = |v: f64, middle: f64| {
            middle + SIDE + (v - middle) * (SPHERE_RADIUS + 3.0) / SPHERE_RADIUS
        };
        let (i, j) = (square % 10, square / 10);
        let [x, y] = [
            out(f64::from(i) * 2.0 + 1.0, 10.0),
            out(f64::from(j) * 2.0 + 1.0, 8.0),
        ];
        let by = places.iter().filter(|p| (p[0] - x).hypot(p[1] - y) < 0.4);
        hits[square as usize % 6] += by.count();
    }
    hits
}

#[test]
fn faces_to_avoid_are_kept_and_left_out() {
    let mut doc = domed();
    let slope = |more: Value, inputs: Value| {
        let mut kind = json!({"type": "slope_finish", "cusp": 0.02});
        for (key, value) in more.as_object().unwrap() {
            kind[key] = value.clone();
        }
        json!({"kind": kind, "tool": 1, "inputs": inputs})
    };
    let face = |face: &str| json!({"kind": "avoid", "body": "F2.b0", "face": face});
    let top = format!("F2:end({R})");
    command(&mut doc, add(slope(json!({}), json!([]))));
    generated(&mut doc);
    let all = squares_cut(&doc);
    assert!(all.iter().all(|&n| n > 0), "{all:?}");
    let id = operation(&doc)["id"].clone();
    let edit = |to: Value| {
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"kind": to["kind"], "inputs": to["inputs"]}})
    };
    // Avoided it is no boundary: the rest of the bodies is still cut.
    let avoided = slope(json!({}), json!([face(&top)]));
    command(&mut doc, edit(avoided.clone()));
    let op = operation(&doc);
    assert_eq!(op["state"], json!("out_of_date"));
    assert_eq!(op["inputs"], avoided["inputs"]);
    let op = generated(&mut doc);
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let some = squares_cut(&doc);
    let kept: Vec<usize> = (0..6).filter(|&k| some[k] == 0).collect();
    assert_eq!(kept.len(), 1, "{some:?} of {all:?}");
    // Farther from it, the squares beside it are cut less.
    command(
        &mut doc,
        edit(slope(json!({"avoid_clearance": 0.5}), json!([face(&top)]))),
    );
    assert_eq!(operation(&doc)["kind"]["avoid_clearance"], json!(0.5));
    let op = generated(&mut doc);
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let less = squares_cut(&doc);
    assert_eq!(less[kept[0]], 0, "{less:?}");
    let sum = |hits: [usize; 6]| hits.iter().sum::<usize>();
    assert!(sum(less) < sum(some), "{less:?} of {some:?}");
    command(
        &mut doc,
        edit(slope(json!({"avoid_clearance": -0.5}), json!([face(&top)]))),
    );
    assert_eq!(
        generated(&mut doc)["error"],
        json!("The Avoid Clearance must be 0 or more.")
    );
    command(&mut doc, edit(slope(json!({}), json!([face("F9:end")]))));
    assert_eq!(
        generated(&mut doc)["error"],
        json!("A face of the operation is gone.")
    );
    // No other operation has them.
    let raster = json!({"kind": {"type": "raster_finish"}, "tool": 1, "inputs": [face(&top)]});
    assert!(refused(&mut doc, add(raster)).contains("Only Slope Finishing keeps away from faces."));
}
