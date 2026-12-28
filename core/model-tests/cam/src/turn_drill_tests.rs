// SPDX-License-Identifier: MIT
//! Turn Drill: drilling on the spindle's axis with the part turning, on a
//! lathe without live tools and a solid bar without a model: the hole, the
//! boring that starts in it, the defaults, the refusals and what goes out
//! of date.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::FeatureError;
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

/// A lathe without live tools: a turning tool (1), a 12 mm twist drill
/// (2), a boring bar 8 mm thick (3), a 20 mm indexable drill (4), a
/// centre drill (5), a tap (6), its drill (7) and a left-hand tap (8). The bar is 30 mm, 60 long, 1 mm to
/// face, solid.
fn bar(controller: &str, operations: &[Value]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "lathe",
            "machine": {
                "name": "Lathe",
                "controller": controller,
                "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000,
                "rapid_feed": 20000,
                "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
            },
            "tools": {"tools": [
                {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
                 "diameter": 20, "flute_length": 3, "length": 30},
                {"number": 2, "name": "Drill", "shape": {"kind": "drill", "point_angle": 118},
                 "diameter": 12, "flute_length": 60, "length": 70},
                {"number": 3, "name": "Boring", "shape": {"kind": "boring", "nose_radius": 0.4},
                 "diameter": 8, "flute_length": 2, "length": 60},
                {"number": 4, "name": "U-drill", "shape": {"kind": "drill", "point_angle": 179},
                 "diameter": 20, "flute_length": 80, "length": 90},
                {"number": 5, "name": "Centre", "shape": {"kind": "spot_drill", "point_angle": 60},
                 "diameter": 8, "flute_length": 8, "length": 30},
                {"number": 6, "name": "Tap", "shape": {"kind": "tap", "pitch": 1.5},
                 "diameter": 10, "flute_length": 20, "length": 40},
                {"number": 7, "name": "Tap drill", "shape": {"kind": "drill", "point_angle": 118},
                 "diameter": 8.5, "flute_length": 60, "length": 70},
                {"number": 8, "name": "Left tap",
                 "shape": {"kind": "tap", "pitch": 1.5, "left_hand": true},
                 "diameter": 10, "flute_length": 20, "length": 40}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "top": 1},
            "lathe": {"program_number": 3001, "stock_diameter": 30, "stock_length": 60,
                      "profiles": [{"id": 1, "name": "Bore", "points": [
                          {"x": 16, "z": 0}, {"x": 16, "z": -20}, {"x": 0, "z": -20}]}]}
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

fn turn_drill(tool: u32, fields: Value) -> Value {
    let mut kind = json!({"type": "turn_drill"});
    for (key, value) in fields.as_object().unwrap() {
        kind[key] = value.clone();
    }
    json!({"kind": kind, "tool": tool})
}

fn bore(kind: &str) -> Value {
    json!({"kind": {"type": kind, "side": "inside"}, "tool": 3, "turning": {"profile": 1}})
}

fn generate(doc: &mut Document<MockKernel>) -> Vec<Value> {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}))["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .clone()
}

/// An operation's moves as `(rapid, x, z)`.
fn moves(doc: &Document<MockKernel>, index: usize) -> Vec<(bool, f64, f64)> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = &paths["operations"][index];
    assert!(op.get("error").is_none(), "{op}");
    op["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m.get("feed").is_none(),
                m["to"][0].as_f64().unwrap(),
                m["to"][2].as_f64().unwrap(),
            )
        })
        .collect()
}

fn deepest(moves: &[(bool, f64, f64)]) -> f64 {
    moves.iter().map(|m| m.2).fold(f64::INFINITY, f64::min)
}

/// A solid bar drilled and bored to a blind bore: every operation made, the
/// simulation finds no crash and nothing cut into the part (without bodies
/// the drilled hole is the part's), both controls write it.
#[test]
fn a_solid_bar_is_drilled_and_bored() {
    for controller in ["linuxcnc_turning", "fanuc_turning"] {
        let mut doc = bar(
            controller,
            &[
                turn_drill(2, json!({"depth": 20})),
                bore("turn_rough"),
                bore("turn_finish"),
            ],
        );
        for op in generate(&mut doc) {
            assert_eq!(op["state"], json!("up_to_date"), "{op}");
        }
        let drill = moves(&doc, 0);
        let point = 6.0 / 59f64.to_radians().tan();
        assert!((deepest(&drill) + 20.0 + point).abs() < 1e-6, "{drill:?}");
        assert!(drill.iter().all(|m| m.1.abs() < 1e-9 || m.2 > 1.0 + 1e-9));
        // The bar's own path starts inside the drilled hole.
        let rough = moves(&doc, 1);
        assert!(rough[0].1 <= 6.0 && rough[0].1 > 0.0, "{rough:?}");
        assert!(deepest(&rough) >= -20.0 - 1e-6 && deepest(&rough) < -19.0);
        let simulated = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
        assert_eq!(simulated["rapid_cuts"], json!([]), "{simulated}");
        assert_eq!(simulated["gouges"], json!([]), "{}", simulated["gouges"]);
        let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
        let text = post["text"].as_str().unwrap_or_else(|| panic!("{post}"));
        let drilling = &text[..text.find("(TURN ROUGHING").unwrap()];
        assert!(drilling.contains("G97 S"), "{text}");
        assert!(!drilling.contains("G96"), "{text}");
    }
}

/// Without a drilling the bar has no hole to bore; one too shallow, too
/// late, suppressed or taken out leaves none either, and changing it puts
/// the boring out of date.
#[test]
fn a_boring_follows_the_drilling_before_it() {
    const NO_HOLE: &str =
        "The stock has no hole for the boring bar: drill it first or give the stock a bore.";
    let mut doc = bar("fanuc_turning", &[bore("turn_rough")]);
    assert_eq!(generate(&mut doc)[0]["error"], json!(NO_HOLE));
    // After it: no hole yet when it starts.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": turn_drill(2, json!({"depth": 20}))}),
    );
    assert_eq!(generate(&mut doc)[0]["error"], json!(NO_HOLE));

    let mut doc = bar(
        "fanuc_turning",
        &[
            turn_drill(2, json!({"depth": 20})),
            bore("turn_rough"),
            bore("turn_finish"),
        ],
    );
    generate(&mut doc);
    let ops = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"].clone()
    };
    let id = ops(&doc)[0]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"kind": {"type": "turn_drill", "depth": 12}}}),
    );
    for index in 0..3 {
        assert_eq!(ops(&doc)[index]["state"], json!("out_of_date"), "{index}");
    }
    let generated = generate(&mut doc);
    for index in [1, 2] {
        // The height with its unit for the person, for agents and the log
        // as before (mitcad#6648).
        let refused = FeatureError::from_text(generated[index]["error"].as_str().unwrap());
        assert_eq!(
            refused.message,
            "The drilled hole is not deep enough for the boring bar: its full diameter ends at Z -12 mm. Drill deeper, or stop the boring there."
        );
        assert_eq!(
            refused.agent_text(),
            "The drilled hole is not deep enough for the boring bar: its full diameter ends at Z -12. Drill deeper, or stop the boring there."
        );
    }
}

/// Peck left out: a twist drill deeper than 3 times its diameter comes out
/// after every peck, one less deep and an indexable drill do not; the depth
/// is the full diameter's, or the tip's.
#[test]
fn defaults_go_by_the_tool_and_the_depth() {
    let pecks = |tool: u32, fields: Value| {
        let doc = bar("fanuc_turning", &[turn_drill(tool, fields)]);
        let m = moves(&doc, 0);
        (m.iter().filter(|m| !m.0).count(), deepest(&m))
    };
    // 35 deep from the stock's face, the point 3.605 more.
    assert_eq!(pecks(2, json!({"depth": 34})).0, 1);
    assert!(pecks(2, json!({"depth": 40})).0 > 3);
    assert_eq!(pecks(4, json!({"depth": 55})).0, 1);
    assert_eq!(pecks(2, json!({"depth": 40, "peck": "none"})).0, 1);
    assert!(pecks(4, json!({"depth": 40, "peck": "chip_break"})).0 > 1);
    let (_, tip) = pecks(5, json!({"depth": 4, "tip": true}));
    assert!((tip + 4.0).abs() < 1e-9, "{tip}");
}

#[test]
fn a_turn_drill_is_refused_in_words() {
    let failed = |op: Value| {
        let mut doc = bar("fanuc_turning", &[op]);
        generate(&mut doc)[0]["error"].as_str().unwrap().to_owned()
    };
    assert_eq!(
        failed(turn_drill(2, json!({}))),
        "The part has no bore to drill for: give the hole's depth."
    );
    assert_eq!(
        failed(turn_drill(2, json!({"depth": 0}))),
        "The hole's depth must be above zero."
    );
    assert_eq!(
        failed(turn_drill(5, json!({"depth": 40}))),
        "The hole is deeper than the tool sticks out of its holder (30 mm): the holder would run into the part."
    );
    let mut doc = bar("fanuc_turning", &[]);
    for tool in [1, 3] {
        let e = doc
            .command(
                &json!({"cmd": "cam_operation_add", "setup": 1,
                        "operation": turn_drill(tool, json!({"depth": 5}))})
                .to_string(),
            )
            .unwrap_err();
        assert_eq!(
            e.to_string(),
            "Turn Drill needs a drill, a spot drill, a countersink, a reamer or a tap."
        );
    }
}

/// What Generate and Post say of the drilling `op`, posted all the same.
fn said(op: Value) -> (Value, Value, String) {
    let mut doc = bar("linuxcnc_turning", &[op]);
    let made = generate(&mut doc).remove(0);
    assert_eq!(made["state"], json!("up_to_date"), "{made}");
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = post["text"].as_str().unwrap_or_else(|| panic!("{post}"));
    (
        made["notes"].clone(),
        post["warnings"].clone(),
        text.to_owned(),
    )
}

/// A drill at `M4` (mitcad#6477): a right-hand one is pushed backwards
/// into the part. Said, not refused: a left-hand drill needs it.
#[test]
fn a_drill_turned_counterclockwise_is_said() {
    let mut op = turn_drill(2, json!({"depth": 20}));
    let (notes, warnings, text) = said(op.clone());
    assert!(notes.is_null() && warnings.is_null(), "{notes} {warnings}");
    let turns = |text: &str, code: &str| {
        text.lines()
            .any(|l| l.contains("G97 S") && l.ends_with(code))
    };
    assert!(turns(&text, " M3") && !turns(&text, " M4"), "{text}");
    op["spindle"] = json!("ccw");
    let (notes, warnings, text) = said(op);
    assert!(turns(&text, " M4"), "{text}");
    let words = "The spindle turns counterclockwise: only a left-hand tool cuts that way. Choose Clockwise for a right-hand one.";
    assert_eq!(notes, json!([words]));
    assert_eq!(warnings, json!([format!("Turn Drill 1: {words}")]));
}

/// The bar ends at Z -59 (60 long, 1 to face): a drill past it is in the
/// chuck (mitcad#6477), its point included; one within the bar is not.
#[test]
fn a_drill_out_of_the_back_of_the_bar_is_said() {
    let deep = |depth: f64| said(turn_drill(2, json!({"depth": depth})));
    let (notes, warnings, _) = deep(55.0);
    assert!(notes.is_null() && warnings.is_null(), "{notes} {warnings}");
    // The full diameter to Z -57, the point 3.605 more.
    let (notes, warnings, _) = deep(57.0);
    let words = "The drill comes out 1.61 mm behind the stock, inside the chuck: check that no part stop is there and that the chuck's bore is wider than 12 mm.";
    assert_eq!(notes, json!([words]));
    assert_eq!(warnings, json!([format!("Turn Drill 1: {words}")]));
}

/// Generate's findings, in words.
fn findings(doc: &mut Document<MockKernel>) -> Vec<String> {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}))["setups"][0]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["message"].as_str().unwrap().to_owned())
        .collect()
}

/// Drilled, then tapped with the same operation and a tap: named for it,
/// one synchronised block at the tap's pitch, and nothing to look at.
#[test]
fn a_tap_taps_the_drilled_hole() {
    let mut doc = bar(
        "linuxcnc_turning",
        &[
            turn_drill(7, json!({"depth": 30})),
            turn_drill(6, json!({"depth": 20})),
            turn_drill(6, json!({"depth": 25, "cycle": "tapping"})),
        ],
    );
    let made = generate(&mut doc);
    let names: Vec<&str> = made.iter().map(|o| o["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Turn Drill 1", "Tapping 1", "Tapping 2"]);
    assert!(made.iter().all(|o| o["state"] == "up_to_date"), "{made:?}");
    assert_eq!(findings(&mut doc), Vec::<String>::new());

    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert!(posted.get("warnings").is_none(), "{posted}");
    let text = posted["text"].as_str().unwrap();
    // 6 m/min at 10 mm.
    assert!(text.contains("G97 S191 M3"), "{text}");
    assert!(text.contains("G33.1 Z-20. K1.5"), "{text}");
    assert!(text.contains("G33.1 Z-25. K1.5"), "{text}");

    // A speed typed is the speed; a left-hand tap turns the other way.
    let mut op = turn_drill(8, json!({"depth": 20}));
    op["cutting"] = json!({"spindle_rpm": 150});
    let doc = bar(
        "linuxcnc_turning",
        &[turn_drill(7, json!({"depth": 30})), op],
    );
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = posted["text"].as_str().unwrap();
    assert!(text.contains("G97 S150 M4"), "{text}");

    // Simulate: nothing hit.
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{sim}");
}

/// No hole before it, one too narrow or too shallow: said, never refused;
/// a boring before it is a hole.
#[test]
fn a_tapping_without_its_hole_is_a_warning() {
    let tapping = || turn_drill(6, json!({"depth": 20}));
    let said = |operations: &[Value]| {
        let mut doc = bar("linuxcnc_turning", operations);
        let made = generate(&mut doc);
        assert!(made.iter().all(|o| o["state"] == "up_to_date"), "{made:?}");
        let found = findings(&mut doc);
        let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
        assert!(posted["text"].as_str().unwrap().contains("G33.1"));
        let warned = posted.get("warnings").cloned().unwrap_or(json!([]));
        assert_eq!(warned, json!(found));
        found
    };
    assert_eq!(
        said(&[tapping()]),
        ["Tapping 1: no drilling on center before it. A tap needs its hole drilled first."]
    );
    // A drilling after it does not count.
    assert_eq!(
        said(&[tapping(), turn_drill(7, json!({"depth": 30}))]).len(),
        1
    );
    assert_eq!(
        said(&[turn_drill(5, json!({"depth": 22})), tapping()]),
        [
            "Tapping 1: the hole drilled before it is 8 mm wide, narrower than the tap's drill (8.5 mm)."
        ]
    );
    let short = said(&[turn_drill(7, json!({"depth": 15})), tapping()]);
    assert_eq!(short.len(), 1, "{short:?}");
    let short = FeatureError::from_text(&short[0]);
    assert_eq!(
        short.message,
        "Tapping 1: the hole drilled before it ends at Z -15 mm, the tap goes to Z -20 mm."
    );
    assert_eq!(
        short.agent_text(),
        "Tapping 1: the hole drilled before it ends at Z -15, the tap goes to Z -20."
    );
    assert!(
        said(&[
            turn_drill(2, json!({"depth": 25})),
            bore("turn_rough"),
            tapping()
        ])
        .is_empty()
    );
}

#[test]
fn a_tapping_is_refused_in_words() {
    let failed = |controller: &str, op: Value| {
        let mut doc = bar(controller, &[op]);
        generate(&mut doc)[0]["error"].as_str().unwrap().to_owned()
    };
    assert_eq!(
        failed("linuxcnc_turning", turn_drill(6, json!({}))),
        "The part has no bore to tap: give the thread's depth."
    );
    assert_eq!(
        failed("linuxcnc_turning", turn_drill(6, json!({"depth": 45}))),
        "The hole is deeper than the tool sticks out of its holder (40 mm): the holder would run into the part."
    );
    let mut doc = bar("linuxcnc_turning", &[]);
    let mut add = |tool: u32, cycle: &str| {
        let op = turn_drill(tool, json!({"depth": 5, "cycle": cycle}));
        doc.command(&json!({"cmd": "cam_operation_add", "setup": 1, "operation": op}).to_string())
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        add(2, "tapping"),
        "Tapping cuts with a tap: choose a tap as the tool."
    );
    assert_eq!(
        add(6, "drilling"),
        "A tap only taps: choose Tapping as the Cycle."
    );
    // Never as plain moves: a control without such a block is refused.
    let doc = bar("fanuc_turning", &[turn_drill(6, json!({"depth": 20}))]);
    let e = doc
        .query(&json!({"query": "cam_post", "setup": 1}).to_string())
        .unwrap_err()
        .to_string();
    assert!(e.contains("A tap is never written as plain moves"), "{e}");
}

/// `G33.1 Z-20. K1.5` in a hole drilled just as deep gave no word though
/// the tap runs on past Z-20 (mitcad#6477): the operation notes it, and it
/// is no finding, as nothing is known to be wrong.
#[test]
fn a_tapping_on_center_says_that_it_runs_on() {
    let mut doc = bar(
        "linuxcnc_turning",
        &[
            turn_drill(7, json!({"depth": 20})),
            turn_drill(6, json!({"depth": 20})),
        ],
    );
    let made = generate(&mut doc);
    assert!(made[0]["notes"].is_null(), "{}", made[0]);
    let notes = made[1]["notes"].to_string();
    assert!(
        notes.contains("G33.1 runs on past the tap's Bottom"),
        "{notes}"
    );
    assert_eq!(findings(&mut doc), Vec::<String>::new());
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = post["text"].as_str().unwrap();
    assert!(text.contains("G33.1 Z-20. K1.5"), "{text}");
}

/// A bar taken into a bore narrower than it fits: said by Generate and the
/// post, by the bore as the operations before leave it; made all the same.
#[test]
fn a_bar_in_too_narrow_a_bore_is_a_warning() {
    let tool = |number: u32, kind: Value, diameter: f64, min_bore: Value| {
        json!({"cmd": "cam_tool_put", "machine": "lathe", "tool": {
            "number": number, "shape": kind, "diameter": diameter, "flute_length": 2,
            "length": 60, "min_bore": min_bore}})
    };
    let boring = json!({"kind": "boring", "nose_radius": 0.4});
    let threader = json!({"kind": "threading", "angle": 60, "inside": true});
    let thread = json!({"kind": {"type": "turn_thread", "side": "inside", "pitch": 1.5,
                                 "diameter": 17.6, "z_start": 0, "z_end": -10}, "tool": 7});
    // Drilled 12 mm, bored to 16 mm.
    let steps = [
        turn_drill(2, json!({"depth": 30})),
        bore("turn_rough"),
        bore("turn_finish"),
    ];

    // A bar that fits, and one whose smallest bore is not known.
    for fits in [json!("12 mm"), Value::Null] {
        let mut doc = bar("linuxcnc_turning", &steps);
        command(&mut doc, tool(3, boring.clone(), 8.0, fits));
        assert_eq!(findings(&mut doc), Vec::<String>::new());
    }

    // Too narrow as drilled; the roughing makes room for the finishing.
    let mut doc = bar("linuxcnc_turning", &steps);
    command(&mut doc, tool(3, boring.clone(), 8.0, json!(14)));
    let said = findings(&mut doc);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].ends_with(": its tool needs a bore of at least 14 mm, and goes into one of 12 mm."),
        "{said:?}"
    );
    let made = generate(&mut doc);
    assert!(made.iter().all(|o| o["state"] == "up_to_date"), "{made:?}");
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(posted["warnings"], json!(said));

    // An inside threading tool: by its bar without a smallest bore.
    for (diameter, min_bore, expected) in [
        (10.0, Value::Null, None),
        (
            10.0,
            json!(20),
            Some("its tool needs a bore of at least 20 mm, and goes into one of 16 mm."),
        ),
        (
            18.0,
            Value::Null,
            Some("its bar is 18 mm thick, and goes into a bore of 16 mm."),
        ),
        // A smallest bore that another tool's code left.
        (
            18.0,
            json!(14),
            Some("its bar is 18 mm thick, and goes into a bore of 16 mm."),
        ),
    ] {
        let mut doc = bar("linuxcnc_turning", &steps);
        command(&mut doc, tool(7, threader.clone(), diameter, min_bore));
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": thread}),
        );
        let made = generate(&mut doc);
        assert_eq!(made[3]["state"], "up_to_date", "{made:?}");
        let said = findings(&mut doc);
        match expected {
            None => assert_eq!(said, Vec::<String>::new()),
            Some(words) => assert!(said.len() == 1 && said[0].ends_with(words), "{said:?}"),
        }
    }

    // Kept with the tool, and on tools that cut in a bore only.
    let tools =
        query(&doc, json!({"query": "cam_machines"}))["machines"][0]["tools"]["tools"].clone();
    let kept = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["number"] == 3)
        .unwrap();
    assert_eq!(kept["min_bore"], json!(14.0));
    let refused = doc
        .command(&tool(1, json!({"kind": "turning"}), 20.0, json!(20)).to_string())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("does not cut in a bore"), "{refused}");
}
