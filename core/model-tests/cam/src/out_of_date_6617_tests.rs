// SPDX-License-Identifier: MIT
//! What puts a toolpath out of date (mitcad#6617), on the mock kernel:
//!
//! - A parameter behind any value of an operation: the Feed Height, the
//!   Ramp Feedrate, the leads' lines and the lead out's radius, the height
//!   and angle of a V-Carve's typed text. The operation is out of date when
//!   the parameter changes, and Generate gives the new size. (A toolpath
//!   pattern's spacings: `drill_hops_b1_tests`.)
//! - A parameter renamed is renamed in every value of every kind of
//!   operation and of the setups; one they use is not deleted; an
//!   expression that means nothing is refused in each of them.
//! - A body of the setup that was not picked, where the toolpath is made
//!   from the setup's bodies: a Pocket with Stock Contours, Adaptive
//!   Clearing, a Contour beside an open outline. Not a Contour of a closed
//!   profile, nor a Pocket without Stock Contours.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;

use crate::v_carve_5836_tests::{add, command, cuts, design, query, refusal, v_carve};

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

/// A router with a 6 mm flat end mill (1).
fn router() -> Value {
    json!({"cmd": "cam_machine_put", "machine": {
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
             "flute_length": 25, "length": 30,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
        ]}
    }})
}

/// A 40 x 30 x 10 block (F2) of the sketch F1, its stock the block's box
/// (work X and Y the design's, Z 0 at its top), and the parameter `size`
/// at 3 mm.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "size", "value": 3},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            router(),
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    doc
}

/// `op` with the fields of `more`.
fn with(mut op: Value, more: Value) -> Value {
    for (key, value) in more.as_object().unwrap() {
        op[key] = value.clone();
    }
    op
}

/// An outside Contour of the block at one depth, starting at the middle of
/// its front side.
fn contour(more: Value) -> Value {
    with(
        json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
               "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
               "depths": {"bottom": -5, "step_down": 5},
               "entry_positions": [{"kind": "point", "at": {"point": [20, -10, 0]}}]}),
        more,
    )
}

/// The states of the setup's operations.
fn states(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["state"].as_str().unwrap().to_owned())
        .collect()
}

/// Generates the setup; every operation comes out up to date.
fn generate(doc: &mut Document<MockKernel>) {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    for op in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
}

/// The moves of the setup's first toolpath: the kind, the end and the feed
/// (0 for a rapid).
fn moves(doc: &Document<MockKernel>) -> Vec<(String, [f64; 3], f64)> {
    query(doc, json!({"query": "cam_toolpaths", "setup": 1}))["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["kind"].as_str().unwrap().to_owned(),
                [0, 1, 2].map(|k| number(&m["to"][k])),
                m.get("feed").and_then(Value::as_f64).unwrap_or(0.0),
            )
        })
        .collect()
}

/// Where the first rapid down ends that a feed down goes on from.
fn feed_starts(doc: &Document<MockKernel>) -> f64 {
    moves(doc)
        .windows(2)
        .find(|w| w[0].0 == "rapid" && w[1].0 != "rapid" && w[1].1[2] < w[0].1[2])
        .map(|w| w[0].1[2])
        .expect("a plunge")
}

/// The feed of the first helix turn going down.
fn helix_feed(doc: &Document<MockKernel>) -> f64 {
    moves(doc)
        .windows(2)
        .find(|w| w[1].0 == "arc" && w[1].1[2] < w[0].1[2] - 1e-9)
        .map(|w| w[1].2)
        .expect("a helix")
}

/// How far in front of the block (Y 0) the tool's center goes in the
/// material: 3 mm along the side, more in a lead.
fn in_front(doc: &Document<MockKernel>) -> f64 {
    moves(doc)
        .iter()
        .filter(|(kind, to, _)| kind != "rapid" && to[2] < -0.5)
        .map(|(_, to, _)| -to[1])
        .fold(f64::NEG_INFINITY, f64::max)
}

#[test]
fn a_parameter_behind_any_value_puts_the_toolpath_out_of_date() {
    type Measure = fn(&Document<MockKernel>) -> f64;
    let pocket = json!({"kind": {"type": "pocket"}, "tool": 1,
        "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
        "depths": {"bottom": -3, "step_down": 3},
        "entry": {"kind": "helix", "angle": "3 deg", "radius": "1.5 mm"},
        "cutting": {"ramp_feed": "size * 110"}});
    let cases: [(&str, Value, Measure, [f64; 2]); 5] = [
        (
            "the Feed Height",
            contour(json!({"heights": {"retract": 8, "feed": "size"}})),
            feed_starts,
            [3.0, 4.0],
        ),
        ("the Ramp Feedrate", pocket, helix_feed, [330.0, 440.0]),
        (
            "the lead in's line (the lead out's too: Same as Lead-In)",
            contour(json!({"lead": {"radius": 2, "linear": "size"}})),
            in_front,
            [8.0, 9.0],
        ),
        (
            "the lead out's radius",
            contour(json!({"lead": {"radius": 1}, "lead_out": {"radius": "size"}})),
            in_front,
            [6.0, 7.0],
        ),
        (
            "the lead out's line",
            contour(json!({"lead": {"radius": 1}, "lead_out": {"radius": 1, "linear": "size"}})),
            in_front,
            [7.0, 8.0],
        ),
    ];
    for (what, operation, measure, [before, after]) in cases {
        let mut doc = block();
        add(&mut doc, operation);
        generate(&mut doc);
        let found = measure(&doc);
        assert!((found - before).abs() < 1e-6, "{what}: {found}");

        command(
            &mut doc,
            json!({"cmd": "set_parameter", "name": "size", "value": 4}),
        );
        assert_eq!(states(&doc), ["out_of_date"], "{what}");
        generate(&mut doc);
        let found = measure(&doc);
        assert!((found - after).abs() < 1e-6, "{what} changed: {found}");

        // The operation is named when its parameter is deleted.
        let refused = refusal(&mut doc, json!({"cmd": "delete_parameter", "name": "size"}));
        assert!(refused.contains("the CAM operation "), "{what}: {refused}");
    }
}

/// The size of the cuts in X and Y.
fn cut_size(doc: &Document<MockKernel>) -> [f64; 2] {
    let cuts = cuts(doc).unwrap();
    [0, 1].map(|k| {
        let at = cuts.iter().map(|p| p[k]);
        at.clone().fold(f64::NEG_INFINITY, f64::max) - at.fold(f64::INFINITY, f64::min)
    })
}

#[test]
fn a_typed_text_follows_the_parameters_of_its_height_and_angle() {
    let mut doc = design();
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "size", "value": 3},
            {"cmd": "add_parameter", "name": "turn", "expression": "0 deg"},
        ]),
    );
    add(
        &mut doc,
        v_carve(
            2,
            json!([{"kind": "text", "text": {"words": "MitCad", "height": "size * 2",
                    "angle": "turn"}, "at": {"point": [30, 20, 0]}}]),
            json!({}),
        ),
    );
    generate(&mut doc);
    let small = cut_size(&doc);
    assert!(small[0] > 2.0 * small[1], "{small:?}");

    // From 6 to 8 mm high: a third larger both ways.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "size", "value": 4}),
    );
    assert_eq!(states(&doc), ["out_of_date"], "its height");
    generate(&mut doc);
    let large = cut_size(&doc);
    for k in 0..2 {
        assert!(
            (large[k] - small[k] * 4.0 / 3.0).abs() < 0.1,
            "{small:?} {large:?}"
        );
    }

    // Turned a quarter: as high as it was wide.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "turn", "expression": "90 deg"}),
    );
    assert_eq!(states(&doc), ["out_of_date"], "its angle");
    generate(&mut doc);
    let turned = cut_size(&doc);
    assert!(
        (turned[0] - large[1]).abs() < 0.1 && (turned[1] - large[0]).abs() < 0.1,
        "{large:?} {turned:?}"
    );
}

#[test]
fn an_expression_that_means_nothing_is_refused_in_every_value() {
    let mut doc = block();
    for more in [
        json!({"heights": {"feed": "nothing"}}),
        json!({"cutting": {"ramp_feed": "nothing"}}),
        json!({"lead": {"radius": 1, "linear": "nothing"}}),
        json!({"lead": {"radius": 1}, "lead_out": {"radius": "nothing"}}),
        json!({"lead": {"radius": 1}, "lead_out": {"radius": 1, "linear": "nothing"}}),
    ] {
        let said = refusal(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": contour(more.clone())}),
        );
        assert!(said.contains("is not a value here"), "{more}: {said}");
    }
    let mut doc = design();
    for text in [
        json!({"words": "Mi", "height": "nothing"}),
        json!({"words": "Mi", "height": 6, "angle": "nothing"}),
    ] {
        let inputs = json!([{"kind": "text", "text": text, "at": {"point": [30, 20, 0]}}]);
        let said = refusal(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1,
                   "operation": v_carve(2, inputs.clone(), json!({}))}),
        );
        assert!(said.contains("is not a value here"), "{inputs}: {said}");
    }
}

/// A `cam` section with an operation of every kind on two setups, a mill's
/// and a lathe's, every value of them `v`.
fn every_value(v: &str) -> Value {
    let lead = json!({"radius": v, "linear": v});
    let milled = json!({
        "depths": {"top": v, "bottom": v, "step_down": v},
        "heights": {"clearance": v, "retract": v, "feed": v},
        "cutting": {"spindle_rpm": v, "feed": v, "plunge_feed": v, "ramp_feed": v},
        "stepover": v, "stock_to_leave": v, "axial_stock_to_leave": v, "stock_offset": v,
        "entry": {"kind": "helix", "radius": v, "angle": v, "diameter": v},
        "tabs": {"spacing": v, "width": v, "height": v},
        "lead": lead, "lead_out": lead,
        "finishing_passes": {"count": 2, "stepover": v},
        "finish_feedrate": v, "finishing_overlap": v,
        "finishing_stepdowns": {"count": 2, "stepdown": v}
    });
    let ramp = json!({"angle": v, "max_stepdown": v, "feed": v});
    let holes = json!({"mode": "diameter_range", "min": v, "max": v});
    let adaptive = json!({
        "max_engagement": v, "optimal_load": v, "min_cutting_radius": v,
        "no_engagement_feed": v, "lift_height": v, "min_ramp_diameter": v,
        "max_ramp_stepdown": v, "ramp_clearance": v
    });
    let text = json!({"inputs": [{"kind": "text", "at": {"point": [0, 0, 0]},
                                  "text": {"words": "Mi", "height": v, "angle": v}}]});
    let none = json!({});
    let mill: Vec<(Value, Value)> = vec![
        (
            json!({"type": "facing"}),
            json!({"entry": {"kind": "ramp", "angle": v}}),
        ),
        (
            json!({"type": "contour", "width_of_cut": {"length": v}, "height_of_cut": {"length": v}}),
            json!({"tangential_extension": v, "contour_ramp": ramp}),
        ),
        (json!({"type": "pocket"}), json!({"slot_feedrate": v})),
        (
            json!({"type": "chamfer_2d", "width": v, "tip_offset": v, "clearance": v}),
            none.clone(),
        ),
        (
            json!({"type": "drill", "dwell": v, "peck_reduction": v, "min_peck": v,
                   "break_through": v, "holes": holes}),
            none.clone(),
        ),
        (
            with(json!({"type": "adaptive"}), adaptive.clone()),
            none.clone(),
        ),
        (json!({"type": "rest"}), none.clone()),
        (
            with(
                json!({"type": "roughing_3d", "adaptive": true, "fine_step_down": v}),
                adaptive,
            ),
            none.clone(),
        ),
        (
            json!({"type": "raster_finish", "angle": v, "slope": v}),
            none.clone(),
        ),
        (
            json!({"type": "waterline_finish", "slope": v, "ramp": ramp}),
            none.clone(),
        ),
        (json!({"type": "horizontal_finish"}), none.clone()),
        (
            json!({"type": "router_edge", "feature": "F1"}),
            none.clone(),
        ),
        (
            json!({"type": "v_carve", "start_depth": v, "flat_depth": v, "sharp_corner_angle": v,
                   "tolerance": v, "flat_stepover": v}),
            text.clone(),
        ),
        (json!({"type": "v_carve_clearance"}), none.clone()),
        (
            json!({"type": "helical_bore", "pitch": v, "angle": v,
                   "finish": {"stock": v, "feed": v}, "holes": holes}),
            none.clone(),
        ),
        (
            json!({"type": "deburr", "width": v, "tip_offset": v, "min_angle": v,
                   "exclude_holes": {"min": v, "max": v}, "clearance": v}),
            none.clone(),
        ),
        (
            json!({"type": "thread_mill", "diameter": v, "pitch": v, "depth": v, "tip_radius": v,
                   "break_through": v, "holes": holes}),
            none.clone(),
        ),
        (
            json!({"type": "trace", "axial_offset": v, "line_width": v, "fade_in": v,
                   "fade_out": v}),
            text,
        ),
        (
            json!({"type": "texture", "min_depth": v, "max_depth": v, "min_length": v,
                   "max_length": v, "max_overlap": v, "variation": v, "angle": v,
                   "boundary_offset": v}),
            none.clone(),
        ),
        (
            json!({"type": "round_finish", "stepover_radius": v, "slope": v}),
            none.clone(),
        ),
        (
            json!({"type": "slope_finish", "slope_from": v, "slope_to": v, "angle": v, "slope": v,
                   "cusp": v, "overlap": v, "no_engagement_feed": v,
                   "avoid_clearance": v}),
            json!({"boundary_offset": v}),
        ),
    ];
    let turning = json!({"turning": {
        "surface_speed": v, "max_rpm": v, "feed_per_rev": v, "depth_of_cut": v, "peck": v,
        "stock_to_leave_z": v, "limit_from": v, "limit_to": v, "limit_x": v
    }});
    let lathe: Vec<(Value, Value)> = vec![
        (json!({"type": "turn_face"}), turning.clone()),
        (json!({"type": "turn_rough"}), turning.clone()),
        (json!({"type": "turn_finish"}), turning.clone()),
        (
            json!({"type": "turn_groove", "z_from": v, "z_to": v}),
            turning.clone(),
        ),
        (json!({"type": "turn_part_off", "z": v}), turning.clone()),
        (json!({"type": "turn_drill", "depth": v}), turning.clone()),
        (
            json!({"type": "turn_thread", "pitch": v, "diameter": v, "diameter_end": v,
                   "z_start": v, "z_end": v, "depth": v, "tip_radius": v}),
            turning,
        ),
        // A live tool on a plane.
        (
            json!({"type": "pocket"}),
            json!({"live": "plane", "plane": {"c": v, "b": v}}),
        ),
    ];
    let mut id = 10;
    let mut operations = |kinds: Vec<(Value, Value)>, common: &Value| -> Vec<Value> {
        kinds
            .into_iter()
            .map(|(kind, more)| {
                id += 1;
                let op =
                    json!({"id": id, "name": format!("Operation {id}"), "tool": 1, "kind": kind});
                with(with(op, common.clone()), more)
            })
            .collect()
    };
    let milled = operations(mill, &milled);
    let turned = operations(lathe, &none);
    let spindle = json!({
        "stock_bore": v, "stock_diameter": v, "stock_length": v, "change_diameter": v,
        "change_z": v, "origin_z": v, "chuck_gap": v,
        "hand_over": {"grip_z": v, "withdraw": v, "rpm": v, "feed": v},
        "profiles": [{"id": 1, "name": "Profile",
                      "points": [{"x": v, "z": v, "angle": v, "corner": v}]}]
    });
    json!({"version": 1, "next_id": 100, "setups": [
        {
            "id": 1, "name": "Mill", "safe_height": v, "clamp_height": v,
            "stock": {"kind": "fixed", "x": v, "y": v, "z": v, "top": v,
                      "x_offset": v, "y_offset": v},
            "patterns": [
                {"operations": [11], "kind": {"type": "linear", "spacing": v}},
                {"operations": [12], "kind": {"type": "grid", "spacing": v, "spacing2": v}}
            ],
            "operations": milled
        },
        {
            "id": 2, "name": "Lathe", "safe_height": v,
            "stock": {"kind": "around_bodies", "side": v, "top": v, "bottom": v},
            "lathe": spindle,
            "operations": turned
        }
    ]})
}

/// The `cam` section of the design's file.
fn cam_section(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str::<Value>(&doc.to_json()).unwrap()["cam"].take()
}

/// How often `text` has `part`.
fn count(text: &Value, part: &str) -> usize {
    text.to_string().matches(part).count()
}

#[test]
fn a_rename_reaches_every_value_and_a_parameter_in_use_is_not_deleted() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "oldgap", "value": 1}),
    );
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let section = every_value("oldgap + 1");
    let given = count(&section, "oldgap");
    file["cam"] = section;
    let mut doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    // Every value was read: none has a name the file does not know.
    let read = cam_section(&doc);
    assert_eq!(count(&read, "oldgap"), given, "{read}");

    // Each setup and each operation is named as using it.
    let refused = refusal(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "oldgap"}),
    );
    for setup in read["setups"].as_array().unwrap() {
        let name = setup["name"].as_str().unwrap();
        assert!(
            refused.contains(&format!("the CAM setup {name}")),
            "{refused}"
        );
        for op in setup["operations"].as_array().unwrap() {
            let named = format!(
                "the CAM operation {} of {name}",
                op["name"].as_str().unwrap()
            );
            assert!(refused.contains(&named), "{named}: {refused}");
        }
    }

    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "oldgap", "new_name": "newgap"}),
    );
    let renamed = cam_section(&doc);
    assert_eq!(count(&renamed, "oldgap"), 0, "{renamed}");
    assert_eq!(count(&renamed, "newgap + 1"), given, "{renamed}");
}

/// The top edge of the right wall of [`walled`].
const EDGE: &str = "E{F3:side1|F3:top}";

/// The base of [`walled`], `height` high.
fn base(height: f64) -> Value {
    json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 40, "width": 30,
           "height": height, "operation": "new_body"})
}

/// A 40 x 30 base 6 high (F1) with walls 10 high round it, bodies of their
/// own: the left one (F2, X 0 to 8), the right one (F3, X 32 to 40) and the
/// back one (F4, Y 22 to 30): an open pocket, its floor (the base's top) at
/// Z-4. The stock is their box: it stays when the base alone gets lower.
/// Sketch F5 is the floor, F6 its three walls as an open chain, F7 the
/// part's right side as a line: with the names of F6's lines and of F7's.
fn walled() -> (Document<MockKernel>, Vec<Value>, Vec<Value>) {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.named_curves.borrow_mut().insert(
        EDGE.into(),
        Curve3::Line {
            start: [40.0, 0.0, 10.0],
            end: [40.0, 30.0, 10.0],
        },
    );
    let mut doc = Document::new(kernel);
    let wall = |corner: [f64; 2], size: [f64; 2]| {
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": corner,
               "length": size[0], "width": size[1], "height": 10, "operation": "new_body"}})
    };
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": base(6.0)},
            wall([0.0, 0.0], [8.0, 30.0]),
            wall([32.0, 0.0], [8.0, 30.0]),
            wall([8.0, 22.0], [24.0, 8.0]),
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [8, 0], "width": 24, "height": 22},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.create"},
            router(),
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    let mut lines = |sketch: &str, points: &[[f64; 2]]| -> Vec<Value> {
        points
            .windows(2)
            .map(|ends| {
                command(
                    &mut doc,
                    json!({"cmd": "sketch.add_line", "sketch": sketch,
                           "start": ends[0], "end": ends[1]}),
                )["made"][0]
                    .clone()
            })
            .collect()
    };
    let chain = lines("F6", &[[8.0, 0.0], [8.0, 22.0], [32.0, 22.0], [32.0, 0.0]]);
    let side = lines("F7", &[[40.0, 0.0], [40.0, 30.0]]);
    (doc, chain, side)
}

#[test]
fn a_body_not_picked_counts_where_the_toolpath_is_made_from_it() {
    let (mut doc, chain, side) = walled();
    let floor = json!([{"kind": "region", "sketch": "F5", "region": R}]);
    let chain = json!([{"kind": "curves", "sketch": "F6", "curves": chain}]);
    let line = json!([{"kind": "curves", "sketch": "F7", "curves": side}]);
    let edge = json!([{"kind": "edges", "body": "F3.b0", "edges": [EDGE]}]);
    let outside = json!({"type": "contour", "side": "outside"});
    let inside = json!({"type": "contour", "side": "inside"});
    let on = json!({"type": "contour", "side": "on"});
    let ticked = json!({"stock_contours": true});
    let lead = json!({"lead": {"radius": 1}});
    let none = json!({});
    // The kind, the picks, the bottom and what else is set; whether it is
    // made from the setup's bodies.
    let cases = [
        (json!({"type": "pocket"}), &floor, -4, &ticked, true),
        (json!({"type": "pocket"}), &chain, -4, &ticked, true),
        (json!({"type": "adaptive"}), &chain, -4, &none, true),
        (json!({"type": "adaptive"}), &chain, -4, &ticked, true),
        // Its open side is found beside the picked floor.
        (json!({"type": "adaptive"}), &floor, -4, &none, true),
        // Which side of the open outline the part is on.
        (outside.clone(), &line, -10, &none, true),
        (outside, &edge, -10, &none, true),
        // On the line there is no side to ask for.
        (on, &line, -10, &none, false),
        // A closed profile, with a lead and without.
        (inside.clone(), &floor, -4, &none, false),
        (inside, &floor, -4, &lead, false),
        (json!({"type": "pocket"}), &floor, -4, &none, false),
    ];
    for (kind, inputs, bottom, more, _) in &cases {
        add(
            &mut doc,
            with(
                json!({"kind": kind, "tool": 1, "inputs": inputs,
                       "depths": {"bottom": bottom, "step_down": 2}}),
                (*more).clone(),
            ),
        );
    }
    generate(&mut doc);
    assert!(states(&doc).iter().all(|s| s == "up_to_date"));

    // The base alone, 1 mm lower: no operation picks it, and the stock
    // round the walls stays as it was.
    let work = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone()
    };
    let before = work(&doc);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": base(5.0)}),
    );
    assert_eq!(work(&doc), before);
    for ((kind, inputs, _, more, reads), state) in cases.iter().zip(states(&doc)) {
        let expected = if *reads { "out_of_date" } else { "up_to_date" };
        assert_eq!(state, expected, "{kind} of {inputs}, {more}");
    }
    generate(&mut doc);
}
