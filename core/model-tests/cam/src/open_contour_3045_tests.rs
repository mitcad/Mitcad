// SPDX-License-Identifier: MIT
//! A Contour beside open outlines through the model (mitcad#3045, the
//! open-outline parts of mitcad#3017 and mitcad#3018) on the mock
//! kernel's box (40 x 30 x 10): the ramp down the contour beside an edge
//! with its tangential extension and its leads, and two edges of the box
//! in one Contour, one of them flipped, each cut on its own side, the
//! arrows of `cam_contour_outlines` saying the same as the toolpath the
//! view draws.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The box's top edge at x = 40 (y 0 to 30).
const RIGHT: &str = "E{F1:side1|F1:top}";
/// The box's top edge at x = 0 (y 30 to 0).
const LEFT: &str = "E{F1:side3|F1:top}";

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

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

fn point(value: &Value) -> [f64; 3] {
    [number(&value[0]), number(&value[1]), number(&value[2])]
}

/// A router on grbl with a 6 mm flat end mill (1).
fn router() -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Bench router",
            "controller": "grbl",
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
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
        ]}
    })
}

/// The box with its two edges and one setup (its stock the box: work X
/// and Y the design's, Z 0 at its top).
fn part() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.named_curves.borrow_mut().extend([
        (
            RIGHT.to_owned(),
            Curve3::Line {
                start: [40.0, 0.0, 10.0],
                end: [40.0, 30.0, 10.0],
            },
        ),
        (
            LEFT.to_owned(),
            Curve3::Line {
                start: [0.0, 30.0, 10.0],
                end: [0.0, 0.0, 10.0],
            },
        ),
    ]);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    doc
}

fn edge(name: &str) -> Value {
    json!({"kind": "edges", "body": "F1.b0", "edges": [name]})
}

/// Generates the setup; the first operation's toolpath moves.
fn generated_moves(doc: &mut Document<MockKernel>) -> Vec<Value> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(
        generated["setups"][0]["operations"][0]["state"],
        json!("up_to_date"),
        "{generated}"
    );
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = &paths["operations"][0];
    assert!(op.get("error").is_none(), "{op}");
    op["toolpath"]["moves"].as_array().unwrap().clone()
}

#[test]
fn the_ramp_down_beside_an_open_edge_runs_along_it_and_its_extension_and_leads_level() {
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "contour", "side": "outside"}, "tool": 1,
            "inputs": [edge(RIGHT)], "depths": {"bottom": -10},
            "tangential_extension": 5, "lead": {"radius": 3},
            "contour_ramp": {"angle": "2 deg", "feed": "250 mm"}}}),
    );
    // The tool center 3 mm beyond the edge (x = 43), climbing from y = 35
    // (5 mm on past the edge's end) towards y = -5. Down once to the top
    // above the lead in's start; the edge itself, 30 mm, ramped down at 2
    // degrees (1.047 a lap): 10 laps (an even number) of 1 mm back and
    // forth along it at the ramp feed; the lead in, the extension before
    // the edge at the top, the level lap at the bottom with the extension
    // after it and the lead out at the cutting feed.
    let mut at: Option<[f64; 3]> = None;
    let mut plunges = 0;
    let mut laps: Vec<[f64; 3]> = Vec::new();
    let (mut level_top, mut level_bottom) = (0.0, 0.0);
    let mut first: Option<[f64; 3]> = None;
    let mut last: Option<[f64; 3]> = None;
    for m in generated_moves(&mut doc) {
        let to = point(&m["to"]);
        if let (Some(from), false) = (at, m["kind"] == json!("rapid")) {
            assert!(to[2] <= from[2] + 1e-9, "goes up at {m}");
            let across = (to[0] - from[0]).hypot(to[1] - from[1]);
            let feed = number(&m["feed"]);
            first.get_or_insert(to);
            last = Some(to);
            if to[2] < from[2] - 1e-9 && across < 1e-9 {
                plunges += 1;
                assert_eq!(to[2], 0.0, "{m}");
                assert_eq!(feed, 300.0, "{m}");
            } else if to[2] < from[2] - 1e-9 {
                assert_eq!(feed, 250.0, "{m}");
                for q in [from, to] {
                    assert!((q[0] - 43.0).abs() < 1e-6, "{m}");
                    assert!(q[1] > -1e-6 && q[1] < 30.0 + 1e-6, "{m}");
                }
                assert!(
                    from[2] - to[2] <= across * 2f64.to_radians().tan() + 1e-9,
                    "{m}"
                );
                laps.push(to);
            } else {
                assert_eq!(feed, 1200.0, "{m}");
                assert!(to[2].abs() < 1e-9 || (to[2] + 10.0).abs() < 1e-9, "{m}");
                if m["kind"] == json!("line") {
                    if to[2].abs() < 1e-9 {
                        level_top += across;
                    } else {
                        level_bottom += across;
                    }
                }
            }
            // Never on the part's side of the cut.
            assert!(to[0] >= 43.0 - 1e-6, "{m}");
        }
        at = Some(to);
    }
    assert_eq!(plunges, 1);
    let first = first.unwrap();
    assert!(
        (first[0] - 46.0).abs() < 1e-6 && (first[1] - 38.0).abs() < 1e-6,
        "{first:?}"
    );
    assert_eq!(laps.len(), 10, "{laps:?}");
    for (k, to) in laps.iter().enumerate() {
        let y = if k % 2 == 0 { 0.0 } else { 30.0 };
        assert!((to[1] - y).abs() < 1e-6, "{laps:?}");
        assert!((to[2] + (k + 1) as f64).abs() < 1e-6, "{laps:?}");
    }
    assert!((level_top - 5.0).abs() < 1e-6, "{level_top}");
    assert!((level_bottom - 35.0).abs() < 1e-6, "{level_bottom}");
    let last = last.unwrap();
    assert!(
        (last[0] - 46.0).abs() < 1e-6
            && (last[1] + 8.0).abs() < 1e-6
            && (last[2] + 10.0).abs() < 1e-6,
        "{last:?}"
    );
    // The program at the ramp feed, the stock cut without a rapid into it.
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert!(
        posted["text"].as_str().unwrap().contains("F250"),
        "{posted}"
    );
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);
}

#[test]
fn two_open_edges_one_flipped_are_cut_each_on_its_own_side_as_their_arrows_say() {
    let mut doc = part();
    let contour = |flipped: Value| {
        json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
               "inputs": [edge(RIGHT), edge(LEFT)], "depths": {"bottom": -10},
               "flipped_outlines": flipped})
    };
    let arrows = |doc: &Document<MockKernel>, changes: Value| {
        query(
            doc,
            json!({"query": "cam_contour_outlines", "setup": 1, "changes": changes}),
        )
    };

    // Unflipped: two open outlines cut outside, each arrow halfway along
    // its edge at the top, pointing away from the box.
    let shown = arrows(&doc, contour(json!([])));
    assert!(shown.get("error").is_none(), "{shown}");
    let outlines = shown["outlines"].as_array().unwrap().clone();
    assert_eq!(outlines.len(), 2, "{shown}");
    let is_left = |o: &Value| point(&o["at"])[0].abs() < 1e-6;
    let left_number = outlines
        .iter()
        .find(|o| is_left(o))
        .map(|o| o["number"].clone())
        .expect("an arrow on the edge at x = 0");
    for o in &outlines {
        assert_eq!(o["closed"], json!(false), "{shown}");
        assert_eq!(o["flipped"], json!(false), "{shown}");
        assert_eq!(o["side"], json!("outside"), "{shown}");
        let (at, toward) = (point(&o["at"]), point(&o["toward"]));
        assert!(
            (at[1] - 15.0).abs() < 1e-6 && (at[2] - 10.0).abs() < 1e-6,
            "{shown}"
        );
        let away = if is_left(o) { -1.0 } else { 1.0 };
        assert!(
            (toward[0] - away).abs() < 1e-9 && toward[1].abs() < 1e-9 && toward[2].abs() < 1e-9,
            "{shown}"
        );
    }

    // The edge at x = 0 flipped: cut inside, on the box's side, its arrow
    // into the box; the other still outside.
    let flipped = contour(json!([left_number]));
    let shown = arrows(&doc, flipped.clone());
    assert!(shown.get("error").is_none(), "{shown}");
    assert_eq!(shown["flipped_outlines"], json!([left_number]), "{shown}");
    let outlines = shown["outlines"].as_array().unwrap().clone();
    for o in &outlines {
        let left = is_left(o);
        assert_eq!(o["flipped"], json!(left), "{shown}");
        let side = if left { "inside" } else { "outside" };
        assert_eq!(o["side"], json!(side), "{shown}");
        assert!((point(&o["toward"])[0] - 1.0).abs() < 1e-9, "{shown}");
    }

    // One Generate: the toolpath the view draws cuts the edge at x = 40
    // 3 mm beyond it and the edge at x = 0 3 mm inside the box, each the
    // side its arrow points to.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": flipped}),
    );
    let ends: Vec<[f64; 3]> = generated_moves(&mut doc)
        .iter()
        .filter(|m| m["kind"] != json!("rapid"))
        .map(|m| point(&m["to"]))
        .filter(|q| q[2] < -1e-9)
        .collect();
    for q in &ends {
        assert!(
            (q[0] - 43.0).abs() < 1e-6 || (q[0] - 3.0).abs() < 1e-6,
            "cut at {q:?}"
        );
        assert!(q[1] > -1e-6 && q[1] < 30.0 + 1e-6, "cut at {q:?}");
    }
    for o in &outlines {
        let (at, toward) = (point(&o["at"]), point(&o["toward"]));
        let x = at[0] + 3.0 * toward[0];
        assert!(
            ends.iter().any(|q| (q[0] - x).abs() < 1e-6),
            "no cut at x = {x}: {ends:?}"
        );
    }

    // Kept in the file and read back.
    let saved = doc.to_json();
    let reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    let operations = query(&reopened, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(
        operations["operations"][0]["flipped_outlines"],
        json!([left_number]),
        "{operations}"
    );
}

#[test]
fn an_entry_position_by_an_open_edge_is_not_used_and_said() {
    // LK5a: an open outline starts at its end; the point changes nothing
    // and Generate says why.
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "contour", "side": "outside"}, "tool": 1,
            "inputs": [edge(RIGHT)], "depths": {"bottom": -10},
            "tangential_extension": 5}}),
    );
    let without = generated_moves(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 2, "changes": {
            "entry_positions": [{"kind": "point", "at": {"point": [50, 15, 10]}}]}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(
        generated["setups"][0]["operations"][0]["notes"],
        json!(["Entry position not used: an open outline starts at its end."]),
        "{generated}"
    );
    assert_eq!(generated_moves(&mut doc), without);
}
