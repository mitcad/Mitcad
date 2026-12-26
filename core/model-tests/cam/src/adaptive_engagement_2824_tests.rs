// SPDX-License-Identifier: MIT
//! Adaptive Clearing's maximum engagement and the stepover it has not
//! (mitcad#2824, GitHub mitcad/Mitcad#880) on the mock kernel: a 40 x 30
//! block 10 high (F2.b0) with a 30 x 20 pocket profile on a second sketch
//! (F3), a router with a 6 mm and a 2 mm flat end mill, one setup.
//!
//! - The kind's `max_engagement` goes to generation: left out it is the
//!   engine's 45 degrees (the toolpath of an explicit 45), 60 gives
//!   another toolpath; it is kept through an edit and a save and reopen.
//! - A value out of its range is refused in words.
//! - Minimum Cutting Radius keeps the tool a corner's arc out of
//!   each inside corner and leaves that material to Rest Machining.
//! - What it leaves for a smaller tool (a gap round an island narrower
//!   than the tool) is said by Generate, with its size and its place; a
//!   pocket it clears has no note.
//! - A stepover an older design saved with Adaptive Clearing or Rest
//!   Machining is kept and not used; a Pocket's still spaces its loops.
//! - Both Ways, Minimum Ramp Diameter, Maximum Ramp Stepdown, Ramp
//!   Clearance Height and the Helical Ramp Diameter (GitHub
//!   mitcad/Mitcad#1254): generated, saved and refused as the panel and
//!   the engine take them; a helix radius and the equal diameter post the
//!   same program, as a literal and as a parameter's expression.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::{FeatureError, NoticePlace, user_text_leaks};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

const OUT_OF_RANGE: &str = "The maximum engagement must be more than 0 and less than 180 degrees.";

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

/// The block with its pocket profile, the router and a setup whose stock
/// is 1 mm above the block.
fn pocketed() -> Document<MockKernel> {
    pocketed_of(30.0, 20.0)
}

/// [`pocketed`] with a pocket profile of another size.
fn pocketed_of(width: f64, height: f64) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [5, 5], "width": width, "height": height},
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

fn operations(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .clone()
}

fn by_name(ops: &[Value], name: &str) -> Value {
    ops.iter()
        .find(|o| o["name"] == json!(name))
        .unwrap_or_else(|| panic!("no operation {name}"))
        .clone()
}

/// Each operation's state after Generate, every one up to date.
fn generate(doc: &mut Document<MockKernel>) {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    for op in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
}

/// The moves of the named operation's toolpath, computed now.
fn moves(doc: &Document<MockKernel>, name: &str) -> Value {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = by_name(paths["operations"].as_array().unwrap(), name);
    assert!(op.get("error").is_none(), "{op}");
    let moves = op["toolpath"]["moves"].clone();
    assert!(!moves.as_array().unwrap().is_empty(), "{name} cuts");
    moves
}

#[test]
fn adaptive_clearing_takes_its_maximum_engagement() {
    let mut doc = pocketed();
    let adaptive = |engagement: Option<Value>| match engagement {
        Some(v) => json!({"type": "adaptive", "max_engagement": v}),
        None => json!({"type": "adaptive"}),
    };
    let default = add(&mut doc, operation("Default", adaptive(None), 1, json!({})));
    add(
        &mut doc,
        operation("Forty-five", adaptive(Some(json!(45))), 1, json!({})),
    );
    add(
        &mut doc,
        operation("Sixty", adaptive(Some(json!("60 deg"))), 1, json!({})),
    );
    // Kept as given; none when left out.
    let ops = operations(&doc);
    assert_eq!(
        by_name(&ops, "Default")["kind"],
        json!({"type": "adaptive"})
    );
    assert_eq!(
        by_name(&ops, "Sixty")["kind"],
        json!({"type": "adaptive", "max_engagement": "60 deg"})
    );
    generate(&mut doc);
    // Left out: the engine's 45 degrees; 60 cuts deeper steps.
    assert_eq!(moves(&doc, "Default"), moves(&doc, "Forty-five"));
    assert_ne!(moves(&doc, "Default"), moves(&doc, "Sixty"));

    // Edited to 60: out of date, then the toolpath of 60.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": default,
               "changes": {"kind": adaptive(Some(json!(60)))}}),
    );
    let edited = by_name(&operations(&doc), "Default");
    assert_ne!(edited["state"], json!("up_to_date"), "{edited}");
    assert_eq!(edited["kind"]["max_engagement"], json!(60.0));
    generate(&mut doc);
    assert_eq!(moves(&doc, "Default"), moves(&doc, "Sixty"));

    // Saved and opened again: kept, up to date, and generated the same.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kinds: Vec<Value> = file["cam"]["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].clone())
        .collect();
    assert_eq!(
        kinds,
        vec![
            json!({"type": "adaptive", "max_engagement": 60.0}),
            json!({"type": "adaptive", "max_engagement": 45.0}),
            json!({"type": "adaptive", "max_engagement": "60 deg"}),
        ]
    );
    let before = moves(&doc, "Sixty");
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    for op in operations(&reopened) {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    assert_eq!(moves(&reopened, "Default"), before);
    assert_eq!(moves(&reopened, "Sixty"), before);
}

#[test]
fn a_maximum_engagement_out_of_its_range_is_refused() {
    let mut doc = pocketed();
    let id = add(
        &mut doc,
        operation("Adaptive", json!({"type": "adaptive"}), 1, json!({})),
    );
    let saved = doc.to_json();
    for engagement in [
        json!(0),
        json!(-10),
        json!(180),
        json!(270),
        json!("200 deg"),
    ] {
        let kind = json!({"type": "adaptive", "max_engagement": engagement});
        let message = refused(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1,
                   "operation": operation("Refused", kind.clone(), 1, json!({}))}),
        );
        assert_eq!(message, OUT_OF_RANGE, "{engagement}");
        let message = refused(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"kind": kind}}),
        );
        assert_eq!(message, OUT_OF_RANGE, "{engagement}");
    }
    // Nothing changed.
    assert_eq!(doc.to_json(), saved);
    // Just inside the range is taken.
    for engagement in [1, 179] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": id,
                   "changes": {"kind": {"type": "adaptive", "max_engagement": engagement}}}),
        );
    }
}

#[test]
fn a_saved_stepover_is_not_used_by_adaptive_clearing_or_rest_machining() {
    let mut doc = pocketed();
    let adaptive = json!({"type": "adaptive"});
    let rest = json!({"type": "rest", "from_tool": 1});
    // As the report has them: Adaptive Clearing with Stepover empty, 1 mm
    // and 8 mm; Rest Machining with it empty and 0.5 mm. Pockets with it
    // empty and 1 mm.
    add(
        &mut doc,
        operation("Pocket", json!({"type": "pocket"}), 1, json!({})),
    );
    add(
        &mut doc,
        operation(
            "Pocket 1 mm",
            json!({"type": "pocket"}),
            1,
            json!({"stepover": 1}),
        ),
    );
    add(
        &mut doc,
        operation("Adaptive", adaptive.clone(), 1, json!({})),
    );
    let one = add(
        &mut doc,
        operation("Adaptive 1 mm", adaptive.clone(), 1, json!({"stepover": 1})),
    );
    add(
        &mut doc,
        operation("Adaptive 8 mm", adaptive, 1, json!({"stepover": 8})),
    );
    add(&mut doc, operation("Rest", rest.clone(), 2, json!({})));
    add(
        &mut doc,
        operation("Rest 0.5 mm", rest, 2, json!({"stepover": 0.5})),
    );
    generate(&mut doc);
    let check = |doc: &Document<MockKernel>| {
        assert_eq!(moves(doc, "Adaptive 1 mm"), moves(doc, "Adaptive"));
        assert_eq!(moves(doc, "Adaptive 8 mm"), moves(doc, "Adaptive"));
        assert_eq!(moves(doc, "Rest 0.5 mm"), moves(doc, "Rest"));
        // A pocket's stepover spaces its offset loops.
        assert_ne!(moves(doc, "Pocket 1 mm"), moves(doc, "Pocket"));
    };
    check(&doc);

    // An older design with them opens up to date, keeps them and
    // generates the same.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let ops = file["cam"]["setups"][0]["operations"].as_array().unwrap();
    assert_eq!(by_name(ops, "Adaptive 8 mm")["stepover"], json!(8.0));
    assert_eq!(by_name(ops, "Rest 0.5 mm")["stepover"], json!(0.5));
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    for op in operations(&reopened) {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    check(&reopened);
    generate(&mut reopened);
    check(&reopened);

    // The panel's edit clears it (`stepover` null): the same toolpath.
    let before = moves(&reopened, "Adaptive 1 mm");
    command(
        &mut reopened,
        json!({"cmd": "cam_operation_edit", "operation": one, "changes": {"stepover": null}}),
    );
    assert!(
        by_name(&operations(&reopened), "Adaptive 1 mm")
            .get("stepover")
            .is_none()
    );
    generate(&mut reopened);
    assert_eq!(moves(&reopened, "Adaptive 1 mm"), before);
}

/// Optimal Load: the width of a straight cut with the arc, so
/// 1.5 mm with the 6 mm tool is `acos(1 - 2 * 1.5 / 6)`, 60 degrees: the
/// toolpath of that maximum engagement. It is kept as given and through
/// a save; out of its range (not more than 0, not less than the tool's
/// diameter) or with a maximum engagement too it is refused in words.
#[test]
fn optimal_load_is_the_width_of_cut_the_engagement_is_kept_to() {
    const LOAD: &str = "The Optimal Load must be more than 0 and less than the tool's diameter.";
    const BOTH: &str = "Set the Optimal Load or the Maximum Engagement, not both.";
    let mut doc = pocketed();
    let degrees = (1.0f64 - 2.0 * 1.5 / 6.0).acos().to_degrees();
    let load = add(
        &mut doc,
        operation(
            "Load",
            json!({"type": "adaptive", "optimal_load": "1.5 mm"}),
            1,
            json!({}),
        ),
    );
    add(
        &mut doc,
        operation(
            "Angle",
            json!({"type": "adaptive", "max_engagement": degrees}),
            1,
            json!({}),
        ),
    );
    add(
        &mut doc,
        operation("Default", json!({"type": "adaptive"}), 1, json!({})),
    );
    assert_eq!(
        by_name(&operations(&doc), "Load")["kind"],
        json!({"type": "adaptive", "optimal_load": "1.5 mm"})
    );
    generate(&mut doc);
    assert_eq!(moves(&doc, "Load"), moves(&doc, "Angle"));
    assert_ne!(moves(&doc, "Load"), moves(&doc, "Default"));

    let saved = doc.to_json();
    for (load_value, message) in [
        (json!(0), LOAD),
        (json!(-1), LOAD),
        (json!(6), LOAD),
        (json!("7 mm"), LOAD),
    ] {
        let kind = json!({"type": "adaptive", "optimal_load": load_value});
        let refusal = refused(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1,
                   "operation": operation("Refused", kind.clone(), 1, json!({}))}),
        );
        assert_eq!(refusal, message, "{load_value}");
        let refusal = refused(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": load, "changes": {"kind": kind}}),
        );
        assert_eq!(refusal, message, "{load_value}");
    }
    // Against the operation's own tool: 2 mm is the 2 mm tool's diameter.
    let refusal = refused(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": load,
               "changes": {"tool": 2, "kind": {"type": "adaptive", "optimal_load": "2 mm"}}}),
    );
    assert_eq!(refusal, LOAD);
    let refusal = refused(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": load,
               "changes": {"kind": {"type": "adaptive", "optimal_load": 1, "max_engagement": 30}}}),
    );
    assert_eq!(refusal, BOTH);
    assert_eq!(doc.to_json(), saved);

    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    assert_eq!(moves(&reopened, "Load"), moves(&doc, "Angle"));
}

/// Transition Type on Adaptive Clearing: `smooth` joins the
/// cuts in arcs tangent to both where the tool stays down (another
/// toolpath, with arcs at the floor), `straight_line` is what leaving it
/// out cuts. Kept as given through a save.
#[test]
fn adaptive_clearing_takes_its_transition_type() {
    let mut doc = pocketed();
    for (name, kind) in [
        ("Default", json!({"type": "adaptive"})),
        (
            "Straight",
            json!({"type": "adaptive", "transition_type": "straight_line"}),
        ),
        (
            "Smooth",
            json!({"type": "adaptive", "transition_type": "smooth"}),
        ),
    ] {
        add(&mut doc, operation(name, kind, 1, json!({})));
    }
    assert_eq!(
        by_name(&operations(&doc), "Smooth")["kind"],
        json!({"type": "adaptive", "transition_type": "smooth"})
    );
    generate(&mut doc);
    assert_eq!(moves(&doc, "Default"), moves(&doc, "Straight"));
    assert_ne!(moves(&doc, "Default"), moves(&doc, "Smooth"));
    let floor_arcs = |name: &str| {
        moves(&doc, name)
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["kind"] == json!("arc") && m["to"][2].as_f64().unwrap() < -2.9)
            .count()
    };
    assert!(floor_arcs("Smooth") > floor_arcs("Default") + 10);
    let refused_kind = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": operation("Bad", json!({"type": "adaptive", "transition_type": "wavy"}), 1, json!({}))}),
    );
    assert!(!refused_kind.is_empty());

    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    assert_eq!(moves(&reopened, "Smooth"), moves(&doc, "Smooth"));
}

/// The points the tool's center passes at the floor (3 mm down) in the
/// named operation's toolpath, arcs sampled along them.
fn floor_points(doc: &Document<MockKernel>, name: &str) -> Vec<[f64; 2]> {
    let n = |v: &Value| v.as_f64().unwrap();
    let mut out = Vec::new();
    let mut prev: [f64; 3] = [0.0, 0.0, 100.0];
    for m in moves(doc, name).as_array().unwrap() {
        let to = [n(&m["to"][0]), n(&m["to"][1]), n(&m["to"][2])];
        if (to[2] + 3.0).abs() < 1e-9 && (prev[2] + 3.0).abs() < 1e-9 {
            for k in 0..=50 {
                let t = f64::from(k) / 50.0;
                out.push(if m["kind"] == json!("arc") {
                    let c = [n(&m["center"][0]), n(&m["center"][1])];
                    let a0 = (prev[1] - c[1]).atan2(prev[0] - c[0]);
                    let mut a1 = (to[1] - c[1]).atan2(to[0] - c[0]);
                    let ccw = m["ccw"] == json!(true);
                    if ccw && a1 <= a0 {
                        a1 += std::f64::consts::TAU;
                    } else if !ccw && a1 >= a0 {
                        a1 -= std::f64::consts::TAU;
                    }
                    let r = (prev[0] - c[0]).hypot(prev[1] - c[1]);
                    let a = a0 + (a1 - a0) * t;
                    [c[0] + r * a.cos(), c[1] + r * a.sin()]
                } else {
                    [
                        prev[0] + (to[0] - prev[0]) * t,
                        prev[1] + (to[1] - prev[1]) * t,
                    ]
                });
            }
        }
        prev = to;
    }
    out
}

/// How near the tool's center comes to a corner of the 30 x 20 pocket.
fn nearest_corner(points: &[[f64; 2]]) -> f64 {
    let corners = [[5.0, 5.0], [35.0, 5.0], [35.0, 25.0], [5.0, 25.0]];
    points
        .iter()
        .flat_map(|p| corners.map(|c| (p[0] - c[0]).hypot(p[1] - c[1])))
        .fold(f64::INFINITY, f64::min)
}

/// Minimum Cutting Radius on Adaptive Clearing goes to
/// generation: with 2 mm the 6 mm tool's center keeps a corner's arc
/// √2·(3 + 2) − 2 from each corner of the pocket (left out, the old path,
/// √2·3); it is kept through a save and reopen; a negative value is
/// refused in words; Rest Machining from the earlier operations then
/// finds more in the corners than after the sharp-cornered path.
#[test]
fn adaptive_clearing_takes_its_minimum_cutting_radius() {
    let mut doc = pocketed();
    for (name, kind) in [
        ("Sharp", json!({"type": "adaptive"})),
        (
            "Zero",
            json!({"type": "adaptive", "min_cutting_radius": "0 mm"}),
        ),
        (
            "Rounded",
            json!({"type": "adaptive", "min_cutting_radius": "2 mm"}),
        ),
    ] {
        add(&mut doc, operation(name, kind, 1, json!({})));
    }
    assert_eq!(
        by_name(&operations(&doc), "Rounded")["kind"],
        json!({"type": "adaptive", "min_cutting_radius": "2 mm"})
    );
    generate(&mut doc);
    assert_eq!(moves(&doc, "Sharp"), moves(&doc, "Zero"));
    let sharp = nearest_corner(&floor_points(&doc, "Sharp"));
    let rounded = nearest_corner(&floor_points(&doc, "Rounded"));
    assert!(sharp < 2f64.sqrt() * 3.0 + 0.3, "sharp: {sharp}");
    let keep = 2f64.sqrt() * 5.0 - 2.0;
    assert!(rounded > keep - 0.05, "rounded: {rounded}, {keep} wanted");

    let refused_value = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": operation("Bad", json!({"type": "adaptive", "min_cutting_radius": "-1 mm"}), 1, json!({}))}),
    );
    assert!(
        refused_value.contains("Minimum Cutting Radius"),
        "{refused_value}"
    );

    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    assert_eq!(moves(&reopened, "Rounded"), moves(&doc, "Rounded"));

    // Rest Machining with the 2 mm tool after each: more is left in the
    // rounded corners.
    let rest_length = |first: Value| {
        let mut doc = pocketed();
        add(&mut doc, operation("First", first, 1, json!({})));
        add(
            &mut doc,
            operation(
                "Rest",
                json!({"type": "rest", "source": {"kind": "previous_operations"}}),
                2,
                json!({}),
            ),
        );
        generate(&mut doc);
        let pts = floor_points(&doc, "Rest");
        let near = nearest_corner(&pts);
        assert!(near < 2.0, "the rest tool goes into the corners: {near}");
        pts.windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum::<f64>()
    };
    let after_sharp = rest_length(json!({"type": "adaptive"}));
    let after_rounded = rest_length(json!({"type": "adaptive", "min_cutting_radius": "2 mm"}));
    assert!(
        after_rounded > after_sharp * 1.2,
        "rest after rounded {after_rounded}, after sharp {after_sharp}"
    );
}

/// No-Engagement Feedrate on Adaptive Clearing goes to
/// generation: the same moves with the ways that cut nothing at the fast
/// feed (left out, the machine's maximum feed, 5000, as
/// `cam_operation_auto` says); kept through a save and reopen; 0 refused
/// in words.
#[test]
fn adaptive_clearing_takes_its_no_engagement_feedrate() {
    let mut doc = pocketed();
    for (name, kind) in [
        (
            "Machine",
            json!({"type": "adaptive", "transition_type": "smooth"}),
        ),
        (
            "Fast",
            json!({"type": "adaptive", "transition_type": "smooth", "no_engagement_feed": "4000 mm"}),
        ),
    ] {
        add(&mut doc, operation(name, kind, 1, json!({})));
    }
    generate(&mut doc);
    let (a, b) = (moves(&doc, "Machine"), moves(&doc, "Fast"));
    let (a, b) = (a.as_array().unwrap(), b.as_array().unwrap());
    assert_eq!(a.len(), b.len());
    let at = |ms: &[Value], feed: f64| ms.iter().filter(|m| m["feed"] == json!(feed)).count();
    assert_eq!(at(a, 4000.0), 0);
    assert_eq!(at(b, 5000.0), 0);
    assert!(at(b, 4000.0) > 5, "{} fast moves", at(b, 4000.0));
    assert_eq!(at(a, 5000.0), at(b, 4000.0));
    for (ma, mb) in a.iter().zip(b) {
        assert_eq!(ma["to"], mb["to"]);
    }
    let auto = |kind: Value| {
        query(
            &doc,
            json!({"query": "cam_operation_auto", "setup": 1,
                   "changes": operation("A", kind, 1, json!({}))}),
        )["values"]["no_engagement_feed"]
            .clone()
    };
    assert_eq!(
        auto(json!({"type": "adaptive"})),
        json!({"value": 5000.0, "source": "machine_max_feed"})
    );
    assert_eq!(
        auto(json!({"type": "adaptive", "no_engagement_feed": "4000 mm"})),
        json!({"value": 4000.0, "source": "set"})
    );
    // A cutting feed above the machine's maximum: never slower than it.
    let over = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1,
               "changes": operation("A", json!({"type": "adaptive"}), 1,
                                    json!({"cutting": {"feed": "6000 mm"}}))}),
    )["values"]["no_engagement_feed"]
        .clone();
    assert_eq!(over, json!({"value": 6000.0, "source": "cutting_feed"}));
    let refused_value = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": operation("Bad", json!({"type": "adaptive", "no_engagement_feed": "0 mm"}), 1, json!({}))}),
    );
    assert!(
        refused_value.contains("No-Engagement Feedrate"),
        "{refused_value}"
    );
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    assert_eq!(moves(&reopened, "Fast"), moves(&doc, "Fast"));
}

/// Lift Height on Adaptive Clearing goes to generation (moves
/// 0.2 mm above the 3 mm floor, none without it); kept through a save and
/// reopen; less than 0 refused in words.
#[test]
fn adaptive_clearing_takes_its_lift_height() {
    let mut doc = pocketed();
    for (name, kind) in [
        (
            "Floor",
            json!({"type": "adaptive", "transition_type": "smooth"}),
        ),
        (
            "Lifted",
            json!({"type": "adaptive", "transition_type": "smooth", "lift_height": "0.2 mm",
                   "no_engagement_feed": "4000 mm"}),
        ),
    ] {
        add(&mut doc, operation(name, kind, 1, json!({})));
    }
    generate(&mut doc);
    let lifted = |name: &str| {
        moves(&doc, name)
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| (m["to"][2].as_f64().unwrap() + 2.8).abs() < 1e-9)
            .count()
    };
    assert_eq!(lifted("Floor"), 0);
    assert!(lifted("Lifted") > 5, "{} lifted moves", lifted("Lifted"));
    let refused_value = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": operation("Bad", json!({"type": "adaptive", "lift_height": "-1 mm"}), 1, json!({}))}),
    );
    assert!(refused_value.contains("Lift Height"), "{refused_value}");
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    assert_eq!(moves(&reopened, "Lifted"), moves(&doc, "Lifted"));
}

/// Direction "Both Ways" on Adaptive Clearing (GitHub #1254) goes to
/// generation (the fronts are cut differently), is kept through a save
/// and reopen, is left out of the file when off and leaves it again when
/// an edit sends the kind without it. The pocket is 20 x 10: the 2 mm
/// tool's fronts are as many and as long beside its diameter as the 6 mm
/// tool's in the engine's own 60 x 30 pocket, which it cuts back
/// (`both_ways_keeps_to_the_engagement_and_stays_down`, core/cam).
#[test]
fn adaptive_clearing_takes_both_ways() {
    let mut doc = pocketed_of(20.0, 10.0);
    let mut ids = Vec::new();
    for (name, kind) in [
        (
            "One way",
            json!({"type": "adaptive", "max_engagement": "30 deg"}),
        ),
        (
            "Both ways",
            json!({"type": "adaptive", "max_engagement": "30 deg", "both_ways": true}),
        ),
    ] {
        // The 2 mm tool: many fronts, long beside its diameter.
        ids.push(add(&mut doc, operation(name, kind, 2, json!({}))));
    }
    generate(&mut doc);
    let (a, b) = (moves(&doc, "One way"), moves(&doc, "Both ways"));
    assert_ne!(a, b, "Both Ways changes nothing");
    let saved = doc.to_json();
    assert_eq!(
        saved.matches("\"both_ways\"").count(),
        1,
        "only the one that has it saves it"
    );
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    assert_eq!(moves(&reopened, "Both ways"), b);
    // Climb again: the kind sent without it.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": ids[1], "changes": {
            "kind": {"type": "adaptive", "max_engagement": "30 deg"}}}),
    );
    assert!(!doc.to_json().contains("\"both_ways\""));
    generate(&mut doc);
    assert_eq!(moves(&doc, "Both ways"), a);
}

/// The refusal's words (no names or coordinates in them) and its one
/// place, a point.
fn placed_refusal(text: &str) -> String {
    let error = FeatureError::from_text(text);
    assert_eq!(user_text_leaks(&error.message), None, "{text}");
    assert!(
        matches!(error.places.as_slice(), [NoticePlace::Point { .. }]),
        "one point expected: {:?} in {text}",
        error.places
    );
    error.message
}

/// The error of the named operation's toolpath.
fn toolpath_error(doc: &Document<MockKernel>, name: &str) -> String {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = by_name(paths["operations"].as_array().unwrap(), name);
    op["error"]
        .as_str()
        .unwrap_or_else(|| panic!("{op}"))
        .to_owned()
}

/// Minimum Ramp Diameter on Adaptive Clearing (GitHub #1254): with the
/// helix fitting, the toolpath is the one without it; where the pocket
/// has room for less, generating is refused in words with the diameters,
/// the place given with it; a helix asked for smaller than it is refused;
/// a plunge needs no helix. Kept through a save and reopen, left out of
/// the file unset, 0 refused.
#[test]
fn adaptive_clearing_takes_its_minimum_ramp_diameter() {
    let mut doc = pocketed();
    let helix = json!({"entry": {"kind": "helix", "angle": "3 deg", "radius": "1.5 mm"}});
    for (name, kind) in [
        ("Helix", json!({"type": "adaptive"})),
        (
            "Fits",
            json!({"type": "adaptive", "min_ramp_diameter": "2 mm"}),
        ),
    ] {
        add(&mut doc, operation(name, kind, 1, helix.clone()));
    }
    generate(&mut doc);
    assert_eq!(moves(&doc, "Helix"), moves(&doc, "Fits"));
    let saved = doc.to_json();
    assert_eq!(saved.matches("\"min_ramp_diameter\"").count(), 1);
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    // The 30 x 20 pocket leaves the 6 mm tool's center 7 mm of room round
    // its middle: a 14 mm helix is made 90 % of that, less than 14 mm.
    add(
        &mut doc,
        operation(
            "No room",
            json!({"type": "adaptive", "min_ramp_diameter": "14 mm"}),
            1,
            json!({"entry": {"kind": "helix", "angle": "3 deg", "diameter": "14 mm"}}),
        ),
    );
    // The 3 mm helix asked for is smaller than 4 mm.
    add(
        &mut doc,
        operation(
            "Too small",
            json!({"type": "adaptive", "min_ramp_diameter": "4 mm"}),
            1,
            helix,
        ),
    );
    // A plunge has no helix to refuse.
    add(
        &mut doc,
        operation(
            "Plunged",
            json!({"type": "adaptive", "min_ramp_diameter": "4 mm"}),
            1,
            json!({"entry": {"kind": "plunge"}}),
        ),
    );
    let message = placed_refusal(&toolpath_error(&doc, "No room"));
    assert!(
        message.starts_with(
            "The helix into this area cannot be made: the Minimum Ramp Diameter is 14 mm, and at most "
        ) && message.contains(" mm fits here."),
        "{message}"
    );
    assert_eq!(
        toolpath_error(&doc, "Too small"),
        "The helix is smaller than the Minimum Ramp Diameter: set a larger Helical Ramp Diameter."
    );
    moves(&doc, "Plunged");
    let refused_value = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": operation("Bad", json!({"type": "adaptive", "min_ramp_diameter": "0 mm"}), 1, json!({}))}),
    );
    assert_eq!(
        refused_value,
        "The Minimum Ramp Diameter must be more than 0."
    );
}

/// The posted program of setup 1, generated now.
fn posted(doc: &mut Document<MockKernel>) -> String {
    generate(doc);
    query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Helical Ramp Diameter (GitHub #1254): a helix given by its diameter
/// cuts and posts what half of it given as the radius does, as a literal
/// and as an expression of a parameter; the panel's edit of an older
/// design (the radius replaced by the equal diameter) posts the same
/// program, saved and opened again. `cam_operation_auto` gives both,
/// worked out from the tool when unset.
#[test]
fn a_helical_ramp_diameter_cuts_and_posts_as_half_of_it_as_a_radius() {
    let program = |entry: Value| {
        let mut doc = pocketed();
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": "hr", "expression": "1.5 mm"}),
        );
        let id = add(
            &mut doc,
            operation(
                "Helix",
                json!({"type": "adaptive"}),
                1,
                json!({"entry": entry}),
            ),
        );
        (posted(&mut doc), doc, id)
    };
    let (radius, mut doc, id) =
        program(json!({"kind": "helix", "angle": "3 deg", "radius": "1.5 mm"}));
    for entry in [
        json!({"kind": "helix", "angle": "3 deg", "diameter": "3 mm"}),
        json!({"kind": "helix", "angle": "3 deg", "radius": "hr"}),
        json!({"kind": "helix", "angle": "3 deg", "diameter": "(hr) * 2"}),
        json!({"kind": "helix", "angle": "3 deg", "diameter": 3}),
    ] {
        assert_eq!(program(entry.clone()).0, radius, "{entry}");
    }
    // The older design edited as the panel sends it, then saved and
    // opened again: the same program.
    for diameter in [json!("3 mm"), json!("(hr) * 2")] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
                "entry": {"kind": "helix", "angle": "3 deg", "diameter": diameter}}}),
        );
        let saved = doc.to_json();
        assert!(!saved.contains("\"radius\""), "{saved}");
        let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
        reopened.recompute();
        assert_eq!(reopened.to_json(), saved);
        assert_eq!(posted(&mut reopened), radius, "{diameter}");
    }
    let auto = |entry: Value| {
        query(
            &doc,
            json!({"query": "cam_operation_auto", "setup": 1,
                   "changes": operation("A", json!({"type": "adaptive"}), 1, json!({"entry": entry}))}),
        )["values"]
            .clone()
    };
    let worked = auto(json!({"kind": "helix", "angle": "3 deg"}));
    assert_eq!(worked["helix_diameter"]["value"], json!(3.0), "{worked}");
    assert_eq!(worked["helix_radius"]["value"], json!(1.5), "{worked}");
    let given = auto(json!({"kind": "helix", "angle": "3 deg", "radius": "2 mm"}));
    assert_eq!(given["helix_diameter"]["value"], json!(4.0), "{given}");
    let given = auto(json!({"kind": "helix", "angle": "3 deg", "diameter": "5 mm"}));
    assert_eq!(given["helix_radius"]["value"], json!(2.5), "{given}");
    let why = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": operation("Bad", json!({"type": "adaptive"}), 1,
                                      json!({"entry": {"kind": "helix", "angle": "3 deg", "diameter": "0 mm"}}))}),
    );
    assert_eq!(why, "The Helical Ramp Diameter must be more than 0.");
}

/// The helix's turns of the named operation: each arc going down, from
/// the Z where it starts to where it ends.
fn turns(doc: &Document<MockKernel>, name: &str) -> Vec<(f64, f64)> {
    let moves = moves(doc, name);
    let moves = moves.as_array().unwrap();
    moves
        .windows(2)
        .filter(|w| w[1]["kind"] == json!("arc"))
        .map(|w| {
            (
                w[0]["to"][2].as_f64().unwrap(),
                w[1]["to"][2].as_f64().unwrap(),
            )
        })
        .filter(|(from, to)| to < &(from - 1e-9))
        .collect()
}

/// Maximum Ramp Stepdown and Ramp Clearance Height on Adaptive Clearing
/// (GitHub #1254) go to generation: no turn of the helix goes down more
/// than the stepdown, and the helix starts the clearance above the top,
/// at most at the retract height; a Zig-Zag ramp starts there too. Kept
/// through a save and reopen; bad values refused.
#[test]
fn adaptive_clearing_takes_its_ramp_settings() {
    let mut doc = pocketed();
    let helix = json!({"entry": {"kind": "helix", "angle": "3 deg", "diameter": "4 mm"}});
    let zig_zag = json!({"entry": {"kind": "ramp", "angle": "3 deg"}});
    for (name, kind, entry) in [
        ("Helix", json!({"type": "adaptive"}), &helix),
        (
            "Stepdown",
            json!({"type": "adaptive", "max_ramp_stepdown": "0.2 mm"}),
            &helix,
        ),
        (
            "Clearance",
            json!({"type": "adaptive", "ramp_clearance": "1 mm"}),
            &helix,
        ),
        (
            "High",
            json!({"type": "adaptive", "ramp_clearance": "100 mm"}),
            &helix,
        ),
        ("Zig-Zag", json!({"type": "adaptive"}), &zig_zag),
        (
            "Zig-Zag high",
            json!({"type": "adaptive", "ramp_clearance": "1 mm"}),
            &zig_zag,
        ),
    ] {
        add(&mut doc, operation(name, kind, 1, entry.clone()));
    }
    generate(&mut doc);
    let plain = turns(&doc, "Helix");
    let top = plain[0].0;
    // 2 mm radius at 3 degrees: at most 0.659 mm a turn, more than the
    // stepdown below.
    assert!(plain.iter().all(|(a, b)| a - b > 0.3), "{plain:?}");
    let fine = turns(&doc, "Stepdown");
    assert!(fine.len() > plain.len());
    assert!(fine.iter().all(|(a, b)| a - b <= 0.2 + 1e-9), "{fine:?}");
    assert!((fine.last().unwrap().1 - plain.last().unwrap().1).abs() < 1e-9);
    assert!((turns(&doc, "Clearance")[0].0 - (top + 1.0)).abs() < 1e-9);
    // At most at the retract height, 2 mm above the top here.
    let high = turns(&doc, "High")[0].0;
    assert!((high - (top + 2.0)).abs() < 1e-9, "{high}");
    // The zig-zag's legs: going down while going sideways.
    let first_leg = |name: &str| {
        let moves = moves(&doc, name);
        let moves = moves.as_array().unwrap();
        moves
            .windows(2)
            .map(|w| {
                let at = |m: &Value| [0, 1, 2].map(|k| m["to"][k].as_f64().unwrap());
                (at(&w[0]), at(&w[1]))
            })
            .find(|(a, b)| b[2] < a[2] - 1e-9 && (b[0] - a[0]).hypot(b[1] - a[1]) > 1e-9)
            .unwrap_or_else(|| panic!("{name}: no ramp"))
            .0[2]
    };
    assert!((first_leg("Zig-Zag high") - (first_leg("Zig-Zag") + 1.0)).abs() < 1e-9);
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    assert_eq!(moves(&reopened, "Stepdown"), moves(&doc, "Stepdown"));
    for (field, bad, text) in [
        (
            "max_ramp_stepdown",
            "0 mm",
            "The Maximum Ramp Stepdown must be more than 0.",
        ),
        (
            "ramp_clearance",
            "-1 mm",
            "The Ramp Clearance Height must be zero or more.",
        ),
    ] {
        let mut kind = json!({"type": "adaptive"});
        kind[field] = json!(bad);
        let why = refused(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1,
                   "operation": operation("Bad", kind, 1, json!({}))}),
        );
        assert_eq!(why, text);
    }
}

#[test]
fn what_adaptive_clearing_leaves_for_a_smaller_tool_is_said() {
    let mut doc = pocketed();
    // An island 8 by 12 in the pocket, 4 mm off three of its walls: the
    // 6 mm tool clears the left of it only, the 2 mm tool goes round.
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [23, 9], "width": 8, "height": 12}),
    );
    // (The pocket round the island keeps the name of its outline.)
    let inputs = json!([{"kind": "region", "sketch": "F3", "region": R}]);
    for tool in [1, 2] {
        let mut op = operation(
            &format!("Tool {tool}"),
            json!({"type": "adaptive"}),
            tool,
            json!({}),
        );
        op["inputs"] = inputs.clone();
        add(&mut doc, op);
    }
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    let left = by_name(ops, "Tool 1");
    let notes = left["notes"].as_array().unwrap_or_else(|| panic!("{left}"));
    assert_eq!(notes.len(), 1, "{left}");
    let note = FeatureError::from_text(notes[0].as_str().unwrap());
    let started = "Left for a smaller tool: 1 place too tight for this one, ";
    for text in [note.message.as_str(), note.agent_text()] {
        assert!(
            text.starts_with(started) && text.contains(" the largest up to 4."),
            "{text}"
        );
    }
    // Where it is: the note's place, its X and Y only in the detail for
    // agents and the log (mitcad#6644).
    assert!(note.message.contains(" mm wide. To clear it,"), "{note:?}");
    assert!(note.agent_text().contains(" mm wide at X"), "{note:?}");
    assert_eq!(note.places.len(), 1, "{note:?}");
    let round = by_name(ops, "Tool 2");
    assert!(round.get("notes").is_none(), "{round}");
}
