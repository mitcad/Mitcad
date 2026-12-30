// SPDX-License-Identifier: MIT
//! The Ramp Feedrate (RF1) on the mock kernel, on the block of
//! `adaptive_engagement_2824_tests` (a 30 x 20 pocket profile, a 6 mm end
//! mill at 1200 mm/min, plunge 300):
//!
//! - A new operation's helix turns and ramp legs go down at 70 % of the
//!   feed, following the feed when it changes; the way down to the top and
//!   a plunge at the plunge feed.
//! - A Ramp Feed per Minute typed is taken, and kept through a save.
//! - An operation from before it (no `ramp_from_feed` in the file) goes
//!   down at the plunge feed as it did, and saves as it was.
//! - `cam_operation_auto` gives the worked value and where it comes from.
//!
//! And the entry itself (GitHub #2077): a shallow level is ramped into, and
//! a cut too short for its ramp or helix is told in the notes.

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

/// The block with its pocket profile, the router and a setup whose stock
/// is 1 mm above the block.
fn pocketed() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [5, 5], "width": 30, "height": 20},
            {"cmd": "cam_machine_put", "machine": {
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
                     "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
                    {"number": 2, "name": "2 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 2,
                     "flute_length": 6, "length": 12,
                     "cutting": {"spindle_rpm": 20000, "feed": 600, "plunge_feed": 150}}
                ]}
            }},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}},
        ]),
    );
    doc
}

/// An operation on the pocket profile, 3 mm below the stock's top in one
/// level, with the fields given.
fn operation(name: &str, kind: Value, tool: u32, extra: Value) -> Value {
    let mut op = json!({"name": name, "kind": kind, "tool": tool,
                        "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
                        "depths": {"bottom": -3, "step_down": 4}});
    if let (Some(op), Some(extra)) = (op.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            op.insert(key.clone(), value.clone());
        }
    }
    op
}

fn add(doc: &mut Document<MockKernel>, op: Value) -> u64 {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": op}),
    )["operation"]
        .as_u64()
        .unwrap()
}

/// The feeds of the named operation's helix turns (arcs going down) and
/// of its straight moves going down, computed now.
fn down_feeds(doc: &mut Document<MockKernel>, name: &str) -> (Vec<f64>, Vec<f64>) {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = paths["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == json!(name))
        .unwrap_or_else(|| panic!("no operation {name}"))
        .clone();
    assert!(op.get("error").is_none(), "{op}");
    let (mut arcs, mut lines) = (Vec::new(), Vec::new());
    let mut z = f64::INFINITY;
    for m in op["toolpath"]["moves"].as_array().unwrap() {
        let to = m["to"][2].as_f64().unwrap();
        if to < z - 1e-9 {
            match m["kind"].as_str().unwrap() {
                "arc" => arcs.push(m["feed"].as_f64().unwrap()),
                "line" => lines.push(m["feed"].as_f64().unwrap()),
                _ => {}
            }
        }
        z = to;
    }
    (arcs, lines)
}

fn helix() -> Value {
    json!({"entry": {"kind": "helix", "angle": "3 deg", "radius": "1.5 mm"}})
}

fn all(feeds: &[f64], feed: f64) -> bool {
    !feeds.is_empty() && feeds.iter().all(|&f| (f - feed).abs() < 1e-6)
}

#[test]
fn a_new_operation_ramps_at_seventy_percent_of_the_feed() {
    let mut doc = pocketed();
    let id = add(
        &mut doc,
        operation("Helix", json!({"type": "adaptive"}), 1, helix()),
    );
    add(
        &mut doc,
        operation(
            "Zig-Zag",
            json!({"type": "pocket"}),
            1,
            json!({"entry": {"kind": "ramp", "angle": "3 deg"}}),
        ),
    );
    add(
        &mut doc,
        operation(
            "Plunge",
            json!({"type": "pocket"}),
            1,
            json!({"entry": {"kind": "plunge"}}),
        ),
    );
    let (arcs, lines) = down_feeds(&mut doc, "Helix");
    assert!(all(&arcs, 840.0), "{arcs:?}");
    assert!(lines.iter().all(|&f| f == 300.0), "{lines:?}");
    let (_, lines) = down_feeds(&mut doc, "Zig-Zag");
    assert!(lines.iter().any(|&f| (f - 840.0).abs() < 1e-6), "{lines:?}");
    assert!(
        lines
            .iter()
            .all(|&f| f == 300.0 || (f - 840.0).abs() < 1e-6),
        "{lines:?}"
    );
    let (arcs, lines) = down_feeds(&mut doc, "Plunge");
    assert!(arcs.is_empty() && all(&lines, 300.0), "{lines:?}");

    // The feed changed: the ramp follows it; an edit keeps the operation
    // a new one.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"cutting": {"feed": 1000}}}),
    );
    assert!(all(&down_feeds(&mut doc, "Helix").0, 700.0));
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": id}),
    )["values"]["ramp_feed"]
        .clone();
    assert_eq!(auto["source"], json!("feed"), "{auto}");
    assert!(
        (auto["value"].as_f64().unwrap() - 700.0).abs() < 1e-6,
        "{auto}"
    );

    // Typed: taken, kept through a save and reopen.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"cutting": {"feed": 1000, "ramp_feed": "500 mm"}}}),
    );
    assert!(all(&down_feeds(&mut doc, "Helix").0, 500.0));
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert!(all(&down_feeds(&mut reopened, "Helix").0, 500.0));
    let auto = query(
        &reopened,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": id}),
    )["values"]["ramp_feed"]
        .clone();
    assert_eq!(auto["source"], json!("set"), "{auto}");
}

/// A steep ramp (mitcad#6477): 70 % of the feed at 25 degrees was
/// `G1 ... F840`, 355 mm/min straight down where the plunge feed is 300.
/// Left empty it goes down at the plunge feed at most; typed, as typed.
#[test]
fn a_steep_ramp_goes_down_no_faster_than_the_plunge_feed() {
    let mut doc = pocketed();
    let id = add(
        &mut doc,
        operation(
            "Steep",
            json!({"type": "pocket"}),
            1,
            json!({"entry": {"kind": "ramp", "angle": "25 deg"}}),
        ),
    );
    let along = 300.0 / 25f64.to_radians().sin();
    let (_, lines) = down_feeds(&mut doc, "Steep");
    assert!(
        lines.iter().any(|&f| (f - along).abs() < 1e-6),
        "{lines:?}, not {along}"
    );
    assert!(lines.iter().all(|&f| f <= along + 1e-6), "{lines:?}");
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": id}),
    )["values"]["ramp_feed"]
        .clone();
    assert_eq!(auto["source"], json!("ramp_angle"), "{auto}");
    assert!(
        (auto["value"].as_f64().unwrap() - along).abs() < 1e-6,
        "{auto}"
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"cutting": {"ramp_feed": 800}}}),
    );
    let (_, lines) = down_feeds(&mut doc, "Steep");
    assert!(lines.contains(&800.0), "{lines:?}");
}

#[test]
fn an_operation_from_before_the_ramp_feedrate_ramps_at_the_plunge_feed() {
    let mut doc = pocketed();
    add(
        &mut doc,
        operation("Helix", json!({"type": "adaptive"}), 1, helix()),
    );
    // As a file from before it has the operation: no `ramp_from_feed`.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let cutting = &mut file["cam"]["setups"][0]["operations"][0]["cutting"];
    assert_eq!(cutting["ramp_from_feed"], json!(true), "{cutting}");
    cutting.as_object_mut().unwrap().remove("ramp_from_feed");
    if cutting.as_object().unwrap().is_empty() {
        file["cam"]["setups"][0]["operations"][0]
            .as_object_mut()
            .unwrap()
            .remove("cutting");
    }
    let old = file.to_string();
    let mut doc = Document::from_json(&old, MockKernel::default()).unwrap();
    doc.recompute();
    let (arcs, _) = down_feeds(&mut doc, "Helix");
    assert!(all(&arcs, 300.0), "{arcs:?}");
    let id = file["cam"]["setups"][0]["operations"][0]["id"]
        .as_u64()
        .unwrap();
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": id}),
    )["values"]["ramp_feed"]
        .clone();
    assert_eq!(auto["source"], json!("plunge_feed"), "{auto}");
    assert_eq!(auto["value"], json!(300.0), "{auto}");
    // Edited (its feed), still one from before; saved as it was.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"cutting": {"feed": 1000}}}),
    );
    assert!(all(&down_feeds(&mut doc, "Helix").0, 300.0));
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(
        saved["cam"]["setups"][0]["operations"][0]["cutting"]
            .get("ramp_from_feed")
            .is_none()
    );
}

/// Where the cut is too short for the ramp or the helix the notes say that
/// the tool goes straight down, with the place (GitHub #2077).
#[test]
fn a_cut_too_short_for_its_ramp_is_told_in_the_notes() {
    let mut doc = pocketed();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [10, 10], "width": 6.5, "height": 6.5},
        ]),
    );
    let small = json!([{"kind": "region", "sketch": "F4", "region": R}]);
    let ramp = json!({"kind": "ramp", "angle": "3 deg"});
    let inside = json!({"type": "contour", "side": "inside"});
    let mut notes = |kind: &Value, extra: Value| -> Vec<Value> {
        let id = add(&mut doc, operation("Ramped", kind.clone(), 1, extra));
        let run = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let made = run["setups"][0]["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == json!(id))
            .unwrap_or_else(|| panic!("{run}"));
        assert!(made.get("error").is_none(), "{made}");
        made["notes"].as_array().cloned().unwrap_or_default()
    };
    let told = |notes: &[Value]| {
        notes
            .iter()
            .filter(|n| n.to_string().contains("too short there for a ramp"))
            .count()
    };
    for kind in [&inside, &json!({"type": "pocket"})] {
        for entry in [&ramp, &helix()["entry"]] {
            let short = notes(kind, json!({"inputs": small, "entry": entry}));
            assert_eq!(told(&short), 1, "{kind} {entry}: {short:?}");
            assert!(short[0].to_string().contains("in 1 place"), "{short:?}");
        }
        let plunge = json!({"inputs": small, "entry": {"kind": "plunge"}});
        assert_eq!(told(&notes(kind, plunge)), 0, "{kind}");
    }
    // Room enough; and the ramp down the contour, which takes no entry.
    assert_eq!(told(&notes(&inside, json!({"entry": ramp}))), 0);
    let down = json!({"entry": ramp, "contour_ramp": {"angle": "2 deg"}});
    assert_eq!(told(&notes(&inside, down)), 0);
}

/// The operations that clear through the pocket's and the rest's cuts tell
/// it too; not where the bigger tool cut the place already.
#[test]
fn a_rest_a_roughing_and_a_clearance_too_short_for_their_ramp_tell_it() {
    let mut doc = pocketed();
    let mill = |number: u32, shape: Value, diameter: f64| {
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": number, "shape": shape, "diameter": diameter, "flute_length": 6, "length": 25,
            "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}}})
    };
    let flat = json!({"kind": "flat"});
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [10, 10], "width": 6.5, "height": 6.5},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [20, 10], "width": 5.2, "height": 5.2},
            mill(3, flat.clone(), 10.0),
            mill(4, flat, 6.2),
            mill(5, json!({"kind": "engraver", "angle": 90, "tip_diameter": 0}), 6.0),
        ]),
    );
    let area = |sketch: &str| json!([{"kind": "region", "sketch": sketch, "region": R}]);
    let ramp = json!({"kind": "ramp", "angle": "3 deg"});
    let carve = add(
        &mut doc,
        json!({"kind": {"type": "v_carve", "flat_depth": 0.1}, "tool": 5,
               "inputs": area("F4"), "depths": {"top": 0}}),
    );
    let rest = |from_tool: u32| {
        let kind = json!({"type": "rest", "from_tool": from_tool});
        operation(
            "Rest",
            kind,
            1,
            json!({"inputs": area("F4"), "entry": ramp}),
        )
    };
    let roughing = operation(
        "Roughing",
        json!({"type": "roughing_3d"}),
        1,
        json!({"inputs": area("F5"), "entry": ramp, "depths": {"bottom": -0.5}}),
    );
    let clearance = json!({"kind": {"type": "v_carve_clearance", "v_carve": carve}, "tool": 1,
                           "entry": ramp});
    for (op, told) in [
        // The bigger tool never got into the hole.
        (rest(3), true),
        // It did: only the corners are left, the middle is cut.
        (rest(4), false),
        (roughing, true),
        (clearance, true),
    ] {
        // (First, as a clearance comes before its V-Carve.)
        let id = command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "index": 0, "operation": op}),
        )["operation"]
            .clone();
        let run = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let made = &run["setups"][0]["operations"][0];
        assert_eq!(made["id"], id, "{run}");
        assert_eq!(made["state"], json!("up_to_date"), "{made}");
        let notes = made["notes"].to_string();
        let words =
            "The tool goes straight down in 1 place: the cut is too short there for a ramp.";
        assert_eq!(notes.contains(words), told, "{op}: {notes}");
    }
}

/// GitHub #2077, as reported: a Contour round a 40 mm block, a 6 mm tool, two
/// levels of 0.5 mm, a ramp of 5 degrees. Both levels were entered straight
/// down, 14.2 mm3 gone at the first feed move.
#[test]
fn a_shallow_contour_is_ramped_into_at_both_levels() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 40},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {"id": "m", "machine": {
                "name": "M", "controller": "grbl",
                "travel": {"min": [-300, -300, -150], "max": [0, 0, 0]},
                "spindle": {"min_rpm": 1000, "max_rpm": 13000, "nose_diameter": 19, "nose_length": 12},
                "max_feed": 1200, "rapid_feed": 1200}, "tools": {"tools": []}}},
            {"cmd": "cam_tool_put", "machine": "m", "tool": {
                "number": 1, "name": "flat 6", "shape": {"kind": "flat"}, "diameter": 6,
                "flute_length": 20, "length": 30, "flutes": 2,
                "cutting": {"spindle_rpm": 10000, "feed": 1000, "plunge_feed": 300}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "m",
                "stock": {"kind": "around_bodies", "side": 15, "top": 0, "bottom": 0}}},
        ]),
    );
    let id = add(
        &mut doc,
        json!({"name": "ramp 5", "kind": {"type": "contour", "side": "outside"}, "tool": 1,
               "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
               "depths": {"top": 0, "bottom": -1, "step_down": 0.5},
               "entry": {"kind": "ramp", "angle": "5 deg"}}),
    );
    let run = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let made = &run["setups"][0]["operations"][0];
    assert_eq!(made["state"], json!("up_to_date"), "{made}");
    assert!(
        !made["notes"].to_string().contains("straight down"),
        "{made}"
    );

    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let moves = paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .clone();
    let to = |m: &Value| -> [f64; 3] { serde_json::from_value(m["to"].clone()).unwrap() };
    let mut ramped = [false; 2];
    for w in moves.windows(2) {
        let (a, b) = (to(&w[0]), to(&w[1]));
        if w[1]["kind"] == json!("rapid") || b[2] >= a[2] - 1e-9 {
            continue;
        }
        if (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6 {
            assert!(b[2] > -1e-9, "straight down from {a:?} to {b:?}");
        } else {
            for (done, z) in ramped.iter_mut().zip([-0.5, -1.0]) {
                *done |= (b[2] - z).abs() < 1e-9;
            }
        }
    }
    assert_eq!(ramped, [true; 2]);

    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = posted["text"].as_str().unwrap();
    assert!(text.contains("G1 Z0 F300"), "{text}");
    assert!(!text.lines().any(|l| l.starts_with("G1 Z-")), "{text}");

    let first = moves
        .iter()
        .position(|m| m["kind"] != json!("rapid"))
        .unwrap();
    let cut = query(
        &doc,
        json!({"query": "cam_simulate", "setup": 1, "until": {"operation": id, "move": first}}),
    );
    assert!(
        cut["removed"].as_f64().unwrap() < 1e-6,
        "{}",
        cut["removed"]
    );
}
