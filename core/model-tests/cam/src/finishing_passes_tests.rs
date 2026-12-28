// SPDX-License-Identifier: MIT
//! A Contour's finishing (the Passes heading) on the mock kernel:
//! Multiple Finishing Passes stepped in to the wall, the Finish Feedrate on
//! the last, saved and cleared through `cam_operation_edit`, and refused on
//! another operation or with no passes.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::TriangleMesh;
use mitcad_model::ids::BodyUid;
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

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

/// A 40 x 30 block 10 high, a 12 x 10 rectangle at (10, 10) on a second
/// sketch (F3), a router with a 6 mm flat end mill (1), a 90 degree
/// engraving cutter with a sharp tip (3) and a 90 degree chamfer mill
/// with a 1 mm tip (4), and a setup whose stock's top is the block's (the
/// work zero at its front left corner, so that work X and Y are the
/// design's).
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 10], "width": 12, "height": 10},
        ]),
    );
    tools_and_setup(&mut doc);
    doc
}

/// The router with its tools and a setup round the bodies, its stock's
/// top theirs (see [`block`]).
fn tools_and_setup(doc: &mut Document<MockKernel>) {
    command(
        doc,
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
                 "flute_length": 18, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
                {"number": 3, "name": "Engraver", "shape": {"kind": "engraver", "angle": 90, "tip_diameter": 0},
                 "diameter": 6, "flute_length": 3, "length": 20,
                 "cutting": {"spindle_rpm": 18000, "feed": 600, "plunge_feed": 200}},
                {"number": 4, "name": "Chamfer", "shape": {"kind": "chamfer", "angle": 90, "tip_diameter": 1},
                 "diameter": 10, "flute_length": 5, "length": 20,
                 "cutting": {"spindle_rpm": 18000, "feed": 600, "plunge_feed": 200}}
            ]}
        }}),
    );
    command(
        doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
}

/// The feeds of a toolpath's cuts at the bottom, by the X the left side
/// of the rectangle is cut at (not the entries, at the plunge feed).
fn left_cuts(op: &Value) -> Vec<(f64, f64)> {
    op["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] == json!("line"))
        .filter(|m| (number(&m["to"][2]) + 2.0).abs() < 1e-9)
        .map(|m| (number(&m["to"][0]), number(&m["feed"])))
        .filter(|(x, feed)| *x < 10.0 && *feed != 300.0)
        .collect()
}

fn outside(changes: Value) -> Value {
    let mut op = json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
        "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
        "depths": {"bottom": -2}});
    for (k, v) in changes.as_object().unwrap() {
        op[k] = v.clone();
    }
    op
}

/// Why `cam_operation_add` refuses `operation`.
fn refusal(doc: &mut Document<MockKernel>, operation: &Value) -> String {
    let add = json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation});
    match doc.command(&add.to_string()) {
        Ok(added) => panic!("{operation} is not refused: {added}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn finishing_passes_step_in_to_the_wall_and_the_last_runs_at_the_finish_feed() {
    let mut doc = block();
    let added = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": outside(json!({}))}),
    );
    let id = added["operation"].clone();
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let plain =
        query(&doc, json!({"query": "cam_toolpaths", "setup": 1}))["operations"][0]["toolpath"]
            .clone();
    let plain_program = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
            "finishing_passes": {"count": 3, "stepover": 0.5},
            "finish_feedrate": 400}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let cuts = left_cuts(&paths["operations"][0]);
    // The 6 mm tool's centre 3 mm off the wall at X 10, the passes 0.5
    // apart from outside in: 6, 6.5, then 7 at 400 mm/min.
    let mut xs: Vec<f64> = cuts.iter().map(|c| c.0).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    assert_eq!(xs.len(), 3, "{cuts:?}");
    for (x, want) in xs.iter().zip([6.0, 6.5, 7.0]) {
        assert!((x - want).abs() < 1e-6, "{cuts:?}");
    }
    for (x, feed) in &cuts {
        let want = if (x - 7.0).abs() < 1e-6 {
            400.0
        } else {
            1200.0
        };
        assert!((feed - want).abs() < 1e-9, "{cuts:?}");
    }
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);

    // The repeat and the overlap on top, saved with the operation.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
            "repeat_finishing_pass": true, "finishing_overlap": 5}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let saved = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    let saved = saved.to_string();
    for key in [
        "finishing_passes",
        "finish_feedrate",
        "repeat_finishing_pass",
        "finishing_overlap",
    ] {
        assert!(saved.contains(key), "{key}: {saved}");
    }

    // Cleared, one pass at the wall at the cutting feed: the toolpath and
    // the program are the ones made before.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
            "finishing_passes": null, "finish_feedrate": null,
            "repeat_finishing_pass": false, "finishing_overlap": null}}),
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    assert_eq!(paths["operations"][0]["toolpath"], plain);
    let program = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"].clone();
    assert_eq!(program, plain_program);
    let cuts = left_cuts(&paths["operations"][0]);
    assert!(!cuts.is_empty());
    for (x, feed) in &cuts {
        assert!(
            (x - 7.0).abs() < 1e-6 && (feed - 1200.0).abs() < 1e-9,
            "{cuts:?}"
        );
    }
}

#[test]
fn finishing_is_refused_off_a_contour_and_without_passes() {
    let mut doc = block();
    for (operation, why) in [
        (
            json!({"kind": {"type": "adaptive"}, "tool": 1,
                   "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
                   "depths": {"bottom": -2}, "finish_feedrate": 400}),
            "Finishing passes, the finish feedrate, the repeated finishing pass and the \
             finishing overlap are for contours and pockets.",
        ),
        (
            outside(json!({"finishing_passes": {"count": 0, "stepover": 0.5}})),
            "An operation has 1 to 100 finishing passes.",
        ),
    ] {
        let refused = refusal(&mut doc, &operation);
        assert!(refused.contains(why), "{refused}");
    }
}

/// The depths a toolpath cuts the left side of the rectangle at, at the
/// cutting feed, by the X of the tool's centre there (top to bottom).
fn left_depths(op: &Value, x: f64) -> Vec<f64> {
    let mut zs: Vec<f64> = op["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] == json!("line") && number(&m["feed"]) == 1200.0)
        .filter(|m| (number(&m["to"][0]) - x).abs() < 1e-6)
        .map(|m| number(&m["to"][2]))
        .collect();
    zs.sort_by(|a, b| b.total_cmp(a));
    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    zs
}

#[test]
fn finishing_stepdowns_cut_the_last_depths_finer_and_final_depth_finishes_once() {
    let mut doc = block();
    let added = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": outside(json!({
            "depths": {"bottom": -6, "step_down": 3},
            "finishing_stepdowns": {"count": 2, "stepdown": 0.5}}))}),
    );
    let id = added["operation"].clone();
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    // 0 to -5 evenly at most 3 a step (-2.5, -5), then two of 0.5.
    let zs = left_depths(&paths["operations"][0], 7.0);
    assert_eq!(zs.len(), 4, "{zs:?}");
    for (z, want) in zs.iter().zip([-2.5, -5.0, -5.5, -6.0]) {
        assert!((z - want).abs() < 1e-6, "{zs:?}");
    }
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);

    // Two finishing passes, the last (at the wall) only at the bottom, by
    // depth: the outer pass at every depth, the wall once at -6.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id.clone(), "changes": {
            "finishing_stepdowns": null,
            "finishing_passes": {"count": 2, "stepover": 0.5},
            "finish_only_at_final_depth": true, "order_by_depth": true}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let outer = left_depths(&paths["operations"][0], 6.5);
    let wall = left_depths(&paths["operations"][0], 7.0);
    assert_eq!(outer.len(), 2, "{outer:?}");
    assert!(
        (outer[0] + 3.0).abs() < 1e-6 && (outer[1] + 6.0).abs() < 1e-6,
        "{outer:?}"
    );
    assert_eq!(wall.len(), 1, "{wall:?}");
    assert!((wall[0] + 6.0).abs() < 1e-6, "{wall:?}");
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);

    // Cleared, every depth at the step down, as before.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
            "finishing_passes": null, "finish_only_at_final_depth": false, "order_by_depth": false}}),
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let zs = left_depths(&paths["operations"][0], 7.0);
    assert_eq!(zs.len(), 2, "{zs:?}");
    assert!(
        (zs[0] + 3.0).abs() < 1e-6 && (zs[1] + 6.0).abs() < 1e-6,
        "{zs:?}"
    );
}

#[test]
fn finishing_stepdowns_are_refused_off_a_contour_and_over_a_hundred() {
    let mut doc = block();
    for (operation, why) in [
        (
            json!({"kind": {"type": "adaptive"}, "tool": 1,
                   "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
                   "depths": {"bottom": -2}, "order_by_depth": true}),
            "Finishing stepdowns and Order by Depth are for contours and pockets.",
        ),
        (
            outside(json!({"finishing_stepdowns": {"count": 101, "stepdown": 0.01}})),
            "An operation has 0 to 100 finishing stepdowns.",
        ),
    ] {
        let refused = refusal(&mut doc, &operation);
        assert!(refused.contains(why), "{refused}");
    }
}

#[test]
fn a_pockets_finishing_pass_cuts_its_wall_last_at_the_finish_feed() {
    let mut doc = block();
    let pocket = |changes: Value| {
        let mut op = json!({"kind": {"type": "pocket"}, "tool": 1,
            "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
            "depths": {"bottom": -2}});
        for (k, v) in changes.as_object().unwrap() {
            op[k] = v.clone();
        }
        op
    };
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": pocket(json!({
            "finishing_passes": {"count": 1, "stepover": 0.5},
            "finish_feedrate": 400, "repeat_finishing_pass": true}))}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let moves = paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .clone();
    // The 12 x 10 pocket at (10, 10): the wall loop 3 in from it (13 to
    // 19 by 13 to 17), at F400; the roughing loops at least 0.5 farther
    // in, at the cutting feed.
    let points = |feed: f64| -> Vec<(f64, f64)> {
        moves
            .iter()
            .filter(|m| m["kind"] == json!("line") && number(&m["feed"]) == feed)
            .filter(|m| (number(&m["to"][2]) + 2.0).abs() < 1e-9)
            .map(|m| (number(&m["to"][0]), number(&m["to"][1])))
            .collect()
    };
    let on = |v: f64, a: f64, b: f64| (v - a).abs() < 1e-6 || (v - b).abs() < 1e-6;
    let slow = points(400.0);
    assert!(!slow.is_empty());
    for (x, y) in &slow {
        assert!(on(*x, 13.0, 19.0) || on(*y, 13.0, 17.0), "{slow:?}");
    }
    let rough = points(1200.0);
    assert!(!rough.is_empty());
    // Only the link at the floor from the roughing to the wall loop's
    // start reaches the wall at the cutting feed.
    let (links, rough): (Vec<_>, Vec<_>) = rough
        .into_iter()
        .partition(|(x, y)| on(*x, 13.0, 19.0) || on(*y, 13.0, 17.0));
    assert_eq!(links.len(), 1, "{links:?}");
    for (x, y) in &rough {
        assert!(
            (13.5 - 1e-6..=18.5 + 1e-6).contains(x) && (13.5 - 1e-6..=16.5 + 1e-6).contains(y),
            "{rough:?}"
        );
    }
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);
}

#[test]
fn a_pockets_depths_finishing_stepdowns_order_by_step_and_order_by_depth() {
    let mut doc = block();
    // A second pocket, 10 x 8 at (26, 10), on its own sketch (F4).
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [26, 10], "width": 10, "height": 8},
        ]),
    );
    let both = json!([{"kind": "region", "sketch": "F3", "region": R},
                      {"kind": "region", "sketch": "F4", "region": R}]);
    let id = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "pocket"}, "tool": 1, "inputs": both,
            "depths": {"bottom": -4, "step_down": 2}, "order_by_depth": true}}),
    )["operation"]
        .clone();
    // (which pocket, depth) of each cut at a floor, in cutting order.
    let order = |doc: &Document<MockKernel>| -> Vec<(bool, f64)> {
        let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let mut out: Vec<(bool, f64)> = Vec::new();
        let mut at = 100.0;
        for m in paths["operations"][0]["toolpath"]["moves"]
            .as_array()
            .unwrap()
        {
            let z = number(&m["to"][2]);
            if m["kind"] != json!("rapid") && (z - at).abs() < 1e-9 {
                let here = (number(&m["to"][0]) > 24.0, z);
                if out.last() != Some(&here) {
                    out.push(here);
                }
            }
            at = z;
        }
        out
    };
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(
        order(&doc),
        vec![(false, -2.0), (true, -2.0), (false, -4.0), (true, -4.0)]
    );
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);
    // Off: each pocket to its bottom before the next.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id.clone(), "changes": {"order_by_depth": false}}),
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(
        order(&doc),
        vec![(false, -2.0), (false, -4.0), (true, -2.0), (true, -4.0)]
    );
    // One pocket, 2 finishing stepdowns of 0.5 and a finishing pass by
    // step: roughing at -1.5, -3, -3.5, -4, then the wall at each.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
            "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
            "finishing_stepdowns": {"count": 2, "stepdown": 0.5},
            "finishing_passes": {"count": 1, "stepover": 0.5}, "finish_feedrate": 400,
            "order_by_step": true}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let mut seq: Vec<(f64, f64)> = Vec::new();
    let mut at = 100.0;
    for m in paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
    {
        let z = number(&m["to"][2]);
        if m["kind"] != json!("rapid") && (z - at).abs() < 1e-9 {
            let here = (z, number(&m["feed"]));
            if seq.last() != Some(&here) {
                seq.push(here);
            }
        }
        at = z;
    }
    let want: Vec<(f64, f64)> = [-1.5, -3.0, -3.5, -4.0]
        .iter()
        .map(|z| (*z, 1200.0))
        .chain([-1.5, -3.0, -3.5, -4.0].iter().map(|z| (*z, 400.0)))
        .collect();
    assert_eq!(seq, want);
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);
}

#[test]
fn order_by_step_is_a_pockets_and_final_depth_a_contours() {
    let mut doc = block();
    for (operation, why) in [
        (
            outside(json!({"order_by_step": true})),
            "Order by Step is for pockets.",
        ),
        (
            json!({"kind": {"type": "pocket"}, "tool": 1,
                   "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
                   "depths": {"bottom": -2}, "finish_only_at_final_depth": true}),
            "Finish Only at Final Depth is for contours.",
        ),
    ] {
        let refused = refusal(&mut doc, &operation);
        assert!(refused.contains(why), "{refused}");
    }
}

/// The lowest point an operation's toolpath reaches.
fn lowest(doc: &Document<MockKernel>, index: usize) -> f64 {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    paths["operations"][index]["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| number(&m["to"][2]))
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn axial_stock_to_leave_cuts_the_floor_that_much_higher_and_is_cleared_by_an_edit() {
    let region = json!([{"kind": "region", "sketch": "F3", "region": R}]);
    for kind in [
        json!({"type": "pocket"}),
        json!({"type": "contour", "side": "outside"}),
        json!({"type": "adaptive"}),
    ] {
        let mut doc = block();
        let added = command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": kind, "tool": 1, "inputs": region, "depths": {"bottom": -2},
                "axial_stock_to_leave": 0.5}}),
        );
        let id = added["operation"].clone();
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("up_to_date"), "{kind}: {op}");
        assert!((lowest(&doc, 0) + 1.5).abs() < 1e-9, "{kind}");
        let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
        assert_eq!(
            sim["rapid_cuts"],
            json!([]),
            "{kind}: {}",
            sim["rapid_cuts"]
        );

        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
                "axial_stock_to_leave": null}}),
        );
        command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        assert!((lowest(&doc, 0) + 2.0).abs() < 1e-9, "{kind}");
    }
}

#[test]
fn axial_stock_to_leave_is_refused_below_0_up_to_the_top_and_off_a_2d_operation() {
    let region = json!([{"kind": "region", "sketch": "F3", "region": R}]);
    let to_the_top = "The Axial (floor) Stock to Leave leaves nothing to cut: it reaches the top.";
    for (axial, why) in [
        (
            -0.5,
            "The Axial (floor) Stock to Leave must be zero or more.",
        ),
        (2.0, to_the_top),
        (3.0, to_the_top),
    ] {
        let mut doc = block();
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "pocket"}, "tool": 1, "inputs": region, "depths": {"bottom": -2},
                "axial_stock_to_leave": axial}}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("failed"), "{axial}: {op}");
        assert!(op["error"].as_str().unwrap().contains(why), "{axial}: {op}");
    }
    let mut doc = block();
    let refused = refusal(
        &mut doc,
        &json!({"kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1},
                "axial_stock_to_leave": 0.5}),
    );
    assert!(
        refused.contains("Axial (floor) Stock to Leave is for contours, pockets,"),
        "{refused}"
    );
}

/// A 40 x 30 base 6 high with a 12 x 10 boss 10 high standing on it at
/// (14, 10) (a body of its own), the stock round both (its top the boss's,
/// so the base's top is at Z-4), and a sketch (F5) of the base's outline
/// with the boss's inside it and a 6 x 5 rectangle at (30, 3) where
/// nothing stands: its region R is the floor round the boss.
fn boss_part() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let extrude = |sketch: &str, height: f64| {
        json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": sketch, "region": R}],
            "extent": {"type": "distance", "distance": height}, "operation": "new_body"}})
    };
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            extrude("F1", 6.0),
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [14, 10], "width": 12, "height": 10},
            extrude("F3", 10.0),
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [14, 10], "width": 12, "height": 10},
            {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [30, 3], "width": 6, "height": 5},
        ]),
    );
    tools_and_setup(&mut doc);
    doc
}

#[test]
fn stock_contours_clears_round_a_boss_from_outside_the_stock_in() {
    let mut doc = boss_part();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "pocket"}, "tool": 1, "stock_contours": true,
            "inputs": [{"kind": "region", "sketch": "F5", "region": R}],
            "depths": {"bottom": -4}}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let moves = paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .clone();
    assert!((lowest(&doc, 0) + 4.0).abs() < 1e-9);
    // Every way down is outside the stock (0 to 40 by 0 to 30) by more
    // than the tool's radius; nothing comes nearer the boss than it.
    let mut at = [0.0, 0.0, 100.0];
    let mut downs = 0;
    for m in &moves {
        let to = [
            number(&m["to"][0]),
            number(&m["to"][1]),
            number(&m["to"][2]),
        ];
        if m["kind"] != json!("rapid") && to[2] < at[2] - 1e-9 {
            downs += 1;
            let outside = to[0] <= -3.0 || to[0] >= 43.0 || to[1] <= -3.0 || to[1] >= 33.0;
            assert!(outside, "down into the stock at {to:?}");
        }
        if to[2] < -1e-9 {
            let dx = (14.0 - to[0]).max(to[0] - 26.0).max(0.0);
            let dy = (10.0 - to[1]).max(to[1] - 20.0).max(0.0);
            assert!(dx.hypot(dy) >= 3.0 - 1e-6, "into the boss at {to:?}");
        }
        at = to;
    }
    assert!(downs >= 1, "{downs}");
    // The hole in the pick where the part does not stand is cut over:
    // a cut at the floor crosses its middle.
    let mut over = false;
    let mut prev: [f64; 3] = [0.0, 0.0, 100.0];
    for m in &moves {
        let to = [
            number(&m["to"][0]),
            number(&m["to"][1]),
            number(&m["to"][2]),
        ];
        let floor = (to[2] + 4.0).abs() < 1e-9 && (prev[2] + 4.0).abs() < 1e-9;
        for k in 0..=100 {
            let t = f64::from(k) / 100.0;
            let (x, y) = if m["kind"] == json!("arc") {
                let c = [number(&m["center"][0]), number(&m["center"][1])];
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
                (c[0] + r * a.cos(), c[1] + r * a.sin())
            } else {
                (
                    prev[0] + (to[0] - prev[0]) * t,
                    prev[1] + (to[1] - prev[1]) * t,
                )
            };
            over |= floor && (31.0..35.0).contains(&x) && (4.0..7.0).contains(&y);
        }
        prev = to;
    }
    assert!(over, "the empty hole is kept as an island");
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);

    // Off, the same pick is an ordinary pocket inside the base's outline.
    let id = op["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"stock_contours": false}}),
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    for m in paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
    {
        let (x, y) = (number(&m["to"][0]), number(&m["to"][1]));
        if number(&m["to"][2]) < -1e-9 {
            assert!((3.0 - 1e-6..=37.0 + 1e-6).contains(&x), "{m}");
            assert!((3.0 - 1e-6..=27.0 + 1e-6).contains(&y), "{m}");
        }
    }
}

#[test]
fn stock_contours_is_refused_where_the_part_stands_without_islands_and_off_a_pocket() {
    // The block stands to its top all round the sketched "boss".
    let mut doc = block();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [14, 10], "width": 12, "height": 10},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "pocket"}, "tool": 1, "stock_contours": true,
            "inputs": [{"kind": "region", "sketch": "F4", "region": R}],
            "depths": {"bottom": -2}}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("failed"), "{op}");
    assert!(
        op["error"]
            .as_str()
            .unwrap()
            .contains("stands above the bottom"),
        "{op}"
    );

    // No islands: the boss's own outline picked.
    let mut doc = boss_part();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "pocket"}, "tool": 1, "stock_contours": true,
            "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
            "depths": {"bottom": -4}}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("failed"), "{op}");
    assert!(
        op["error"]
            .as_str()
            .unwrap()
            .contains("Nothing of the part stands"),
        "{op}"
    );

    let refused = refusal(&mut doc, &outside(json!({"stock_contours": true})));
    assert!(
        refused.contains("Stock Contours is for pockets and adaptive clearing."),
        "{refused}"
    );
}

/// A 40 x 30 base 6 high with walls 10 high standing on it (bodies of
/// their own) at the left (X0 to 8), the right (X32 to 40) and the back
/// (Y22 to 30): an open pocket X8 to 32 by Y0 to 22, open at the front;
/// its floor (the base's top) at Z-4. Sketch F9 is that floor.
fn open_pocket_part() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let body = |sketch: &str, corner: [f64; 2], size: [f64; 2], height: f64| {
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner,
             "width": size[0], "height": size[1]},
            {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": sketch, "region": R}],
                "extent": {"type": "distance", "distance": height}, "operation": "new_body"}}
        ])
    };
    command(&mut doc, body("F1", [0.0, 0.0], [40.0, 30.0], 6.0));
    command(&mut doc, body("F3", [0.0, 0.0], [8.0, 30.0], 10.0));
    command(&mut doc, body("F5", [32.0, 0.0], [8.0, 30.0], 10.0));
    command(&mut doc, body("F7", [8.0, 22.0], [24.0, 8.0], 10.0));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F9", "corner": [8, 0], "width": 24, "height": 22},
        ]),
    );
    tools_and_setup(&mut doc);
    doc
}

#[test]
fn stock_contours_cuts_an_open_pocket_from_its_open_side_by_each_extension_method() {
    for method in ["tangent", "closest_boundary", "parallel"] {
        let mut doc = open_pocket_part();
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "pocket"}, "tool": 1, "stock_contours": true,
                "extension_method": method,
                "inputs": [{"kind": "region", "sketch": "F9", "region": R}],
                "depths": {"bottom": -4, "step_down": 2}}}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("up_to_date"), "{method}: {op}");
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let mut at = [0.0, 0.0, 100.0];
        let mut downs = 0;
        for m in paths["operations"][0]["toolpath"]["moves"]
            .as_array()
            .unwrap()
        {
            let to = [
                number(&m["to"][0]),
                number(&m["to"][1]),
                number(&m["to"][2]),
            ];
            if m["kind"] != json!("rapid") && to[2] < at[2] - 1e-9 {
                downs += 1;
                assert!(
                    to[1] <= -3.0 + 1e-6,
                    "{method}: down in the stock at {to:?}"
                );
            }
            if to[2] < -1e-9 {
                assert!(
                    to[0] >= 11.0 - 1e-6 && to[0] <= 29.0 + 1e-6 && to[1] <= 19.0 + 1e-6,
                    "{method}: into a wall at {to:?}"
                );
            }
            at = to;
        }
        assert_eq!(downs, 2, "{method}: one way down a depth");
        let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
        assert_eq!(
            sim["rapid_cuts"],
            json!([]),
            "{method}: {}",
            sim["rapid_cuts"]
        );
    }
}

/// The open pocket of [`open_pocket_part`] with its back wall moved back
/// to Y26 to 30: behind the pocket (X8 to 32 by Y0 to 22) a channel Y22
/// to 26 at the floor's height, closed round by the walls. The pocket's
/// floor is open at the front (to the outside) and at the back (into the
/// channel, no way out). With `front`, a wall 10 high closes the front
/// (Y0 to 4) and the floor is X8 to 32 by Y4 to 22. The floor's sketch
/// is the last feature.
fn pocket_with_channel_part(front: bool) -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    let mut uid = 1;
    let mut body = |doc: &mut Document<MockKernel>,
                    corner: [f64; 2],
                    size: [f64; 2],
                    height: f64| {
        let sketch = format!("F{uid}");
        uid += 2;
        command(
            doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner,
                 "width": size[0], "height": size[1]},
                {"cmd": "add_feature", "def": {"type": "extrude",
                    "profiles": [{"sketch": sketch, "region": R}],
                    "extent": {"type": "distance", "distance": height}, "operation": "new_body"}}
            ]),
        );
        format!("F{uid}")
    };
    body(&mut doc, [0.0, 0.0], [40.0, 30.0], 6.0);
    body(&mut doc, [0.0, 0.0], [8.0, 30.0], 10.0);
    body(&mut doc, [32.0, 0.0], [8.0, 30.0], 10.0);
    let mut floor = body(&mut doc, [8.0, 26.0], [24.0, 4.0], 10.0);
    if front {
        floor = body(&mut doc, [8.0, 0.0], [24.0, 4.0], 10.0);
    }
    let y0 = if front { 4 } else { 0 };
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": floor, "corner": [8, y0],
             "width": 24, "height": 22 - y0},
        ]),
    );
    tools_and_setup(&mut doc);
    (doc, floor)
}

#[test]
fn stock_contours_keeps_an_open_side_with_no_way_out_as_a_wall() {
    for method in ["tangent", "closest_boundary", "parallel"] {
        let (mut doc, floor) = pocket_with_channel_part(false);
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "pocket"}, "tool": 1, "stock_contours": true,
                "extension_method": method,
                "inputs": [{"kind": "region", "sketch": floor, "region": R}],
                "depths": {"bottom": -4, "step_down": 2}}}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("up_to_date"), "{method}: {op}");
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let mut at = [0.0, 0.0, 100.0];
        let mut downs = 0;
        for m in paths["operations"][0]["toolpath"]["moves"]
            .as_array()
            .unwrap()
        {
            let to = [
                number(&m["to"][0]),
                number(&m["to"][1]),
                number(&m["to"][2]),
            ];
            if m["kind"] != json!("rapid") && to[2] < at[2] - 1e-9 {
                downs += 1;
                assert!(
                    to[1] <= -3.0 + 1e-6,
                    "{method}: down in the stock at {to:?}"
                );
            }
            // The back is a wall now: the tool stays off the channel.
            if to[2] < -1e-9 {
                assert!(
                    to[0] >= 11.0 - 1e-6 && to[0] <= 29.0 + 1e-6 && to[1] <= 19.0 + 1e-6,
                    "{method}: past the floor at {to:?}"
                );
            }
            at = to;
        }
        assert_eq!(downs, 2, "{method}: one way down a depth");
        let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
        assert_eq!(
            sim["rapid_cuts"],
            json!([]),
            "{method}: {}",
            sim["rapid_cuts"]
        );
    }
    // With the front closed too, no open side is a way in: refused as
    // before.
    for method in ["tangent", "closest_boundary", "parallel"] {
        let (mut doc, floor) = pocket_with_channel_part(true);
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "pocket"}, "tool": 1, "stock_contours": true,
                "extension_method": method,
                "inputs": [{"kind": "region", "sketch": floor, "region": R}],
                "depths": {"bottom": -4}}}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("failed"), "{method}: {op}");
        assert!(
            op["error"].as_str().unwrap().contains(
                "The part stands above the bottom inside the area Stock Contours would clear"
            ),
            "{method}: {op}"
        );
    }
}

/// The keys every field of GitHub #1109 is saved under.
const NEW_KEYS: [&str; 7] = [
    "finishing_stepdowns",
    "finish_only_at_final_depth",
    "order_by_depth",
    "order_by_step",
    "axial_stock_to_leave",
    "stock_contours",
    "extension_method",
];

#[test]
fn every_new_field_is_saved_and_reopened_unchanged_and_left_out_unset() {
    let mut doc = block();
    let region = json!([{"kind": "region", "sketch": "F3", "region": R}]);
    // A Contour and a Pocket with every new field set, and one of each
    // with none of them.
    let mut ids = Vec::new();
    for operation in [
        outside(json!({
            "finishing_passes": {"count": 2, "stepover": 0.5},
            "finishing_stepdowns": {"count": 2, "stepdown": 0.5},
            "finish_only_at_final_depth": true, "order_by_depth": true,
            "axial_stock_to_leave": 0.2})),
        json!({"kind": {"type": "pocket"}, "tool": 1, "inputs": region, "depths": {"bottom": -2},
               "finishing_passes": {"count": 1, "stepover": 0.5}, "finish_feedrate": 400,
               "repeat_finishing_pass": true, "finishing_overlap": 2,
               "finishing_stepdowns": {"count": 1, "stepdown": 0.5},
               "order_by_step": true, "order_by_depth": true, "axial_stock_to_leave": 0.2,
               "stock_contours": true, "extension_method": "closest_boundary"}),
        outside(json!({})),
        json!({"kind": {"type": "pocket"}, "tool": 1, "inputs": region, "depths": {"bottom": -2}}),
    ] {
        let added = command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
        ids.push(added["operation"].clone());
    }
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let ops = file["cam"]["setups"][0]["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 4);
    let contour = &ops[0];
    assert_eq!(
        contour["finishing_stepdowns"],
        json!({"count": 2, "stepdown": 0.5}),
        "{contour}"
    );
    assert_eq!(contour["finish_only_at_final_depth"], json!(true));
    assert_eq!(contour["order_by_depth"], json!(true));
    assert_eq!(contour["axial_stock_to_leave"], json!(0.2));
    let pocket = &ops[1];
    for (key, want) in [
        ("finishing_passes", json!({"count": 1, "stepover": 0.5})),
        ("finish_feedrate", json!(400.0)),
        ("repeat_finishing_pass", json!(true)),
        ("finishing_overlap", json!(2.0)),
        ("finishing_stepdowns", json!({"count": 1, "stepdown": 0.5})),
        ("order_by_step", json!(true)),
        ("order_by_depth", json!(true)),
        ("axial_stock_to_leave", json!(0.2)),
        ("stock_contours", json!(true)),
        ("extension_method", json!("closest_boundary")),
    ] {
        assert_eq!(pocket[key], want, "{key}: {pocket}");
    }
    // Unset, none of them is in the file: an older design's operations
    // are saved as before.
    for plain in &ops[2..] {
        for key in NEW_KEYS {
            assert!(plain.get(key).is_none(), "{key}: {plain}");
        }
    }

    // Opened again: the same file.
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);

    // Cleared by an edit, they leave the file again.
    let id = ids[1].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
            "finishing_stepdowns": null, "order_by_step": false, "order_by_depth": false,
            "axial_stock_to_leave": null, "stock_contours": false, "extension_method": null}}),
    );
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let pocket = &file["cam"]["setups"][0]["operations"][1];
    for key in NEW_KEYS {
        assert!(pocket.get(key).is_none(), "{key}: {pocket}");
    }
}

/// Stock Contours with Adaptive Clearing: round the boss, and into the
/// open pocket by each Extension Method, from outside the stock in. Each
/// depth's way down is outside the stock (no other way down comes into
/// the open pockets' stock; round the boss only onto ground cut); nothing
/// comes into the boss or the walls; the simulation finds no rapid
/// through stock.
#[test]
fn stock_contours_with_adaptive_clearing_comes_in_from_outside_the_stock() {
    let point = |m: &Value| {
        [
            number(&m["to"][0]),
            number(&m["to"][1]),
            number(&m["to"][2]),
        ]
    };
    // (part, sketch, method, first way down outside, nowhere near).
    type Test = fn([f64; 3]) -> bool;
    type Case = (
        fn() -> Document<MockKernel>,
        &'static str,
        Option<&'static str>,
        Test,
        Test,
    );
    let cases: [Case; 4] = [
        (
            boss_part,
            "F5",
            None,
            |to| to[0] <= -3.0 || to[0] >= 43.0 || to[1] <= -3.0 || to[1] >= 33.0,
            |to| {
                let dx = (14.0 - to[0]).max(to[0] - 26.0).max(0.0);
                let dy = (10.0 - to[1]).max(to[1] - 20.0).max(0.0);
                dx.hypot(dy) >= 3.0 - 1e-6
            },
        ),
        (
            open_pocket_part,
            "F9",
            Some("tangent"),
            |to| to[1] <= -3.0 + 1e-6,
            open_clear,
        ),
        (
            open_pocket_part,
            "F9",
            Some("closest_boundary"),
            |to| to[1] <= -3.0 + 1e-6,
            open_clear,
        ),
        (
            open_pocket_part,
            "F9",
            Some("parallel"),
            |to| to[1] <= -3.0 + 1e-6,
            open_clear,
        ),
    ];
    fn open_clear(to: [f64; 3]) -> bool {
        to[0] >= 11.0 - 1e-6 && to[0] <= 29.0 + 1e-6 && to[1] <= 19.0 + 1e-6
    }
    for (part, sketch, method, outside_stock, clear) in cases {
        let mut doc = part();
        let mut op = json!({
            "kind": {"type": "adaptive", "transition_type": "smooth"}, "tool": 1,
            "stock_contours": true,
            "inputs": [{"kind": "region", "sketch": sketch, "region": R}],
            "depths": {"bottom": -4, "step_down": 2}});
        if let Some(m) = method {
            op["extension_method"] = json!(m);
        }
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": op}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("up_to_date"), "{method:?}: {op}");
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let mut at = [0.0, 0.0, 100.0];
        let mut floors: Vec<u64> = Vec::new();
        let mut inside_downs = 0;
        for m in paths["operations"][0]["toolpath"]["moves"]
            .as_array()
            .unwrap()
        {
            let to = point(m);
            if m["kind"] != json!("rapid") && to[2] < at[2] - 1e-9 && to[2] < -1e-9 {
                if !floors.contains(&to[2].to_bits()) {
                    floors.push(to[2].to_bits());
                    assert!(outside_stock(to), "{method:?}: first way down at {to:?}");
                } else if !outside_stock(to) {
                    inside_downs += 1;
                }
            }
            if to[2] < -1e-9 {
                assert!(clear(to), "{method:?}: into the part at {to:?}");
            }
            at = to;
        }
        assert_eq!(floors.len(), 2, "{method:?}: two depths");
        // Into the open pockets no way down comes inside the stock. Round
        // the boss the fronts split and the tool may go up and come down
        // again on ground cut at that depth (the engine refuses one onto
        // material; its own test replays every way down).
        if method.is_some() {
            assert_eq!(inside_downs, 0, "{method:?}: ways down inside the stock");
        } else {
            assert!(
                inside_downs <= 4,
                "{method:?}: {inside_downs} ways down inside the stock"
            );
        }
        let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
        assert_eq!(
            sim["rapid_cuts"],
            json!([]),
            "{method:?}: {}",
            sim["rapid_cuts"]
        );
    }
}

/// Adaptive Clearing without Stock Contours: the open pocket's floor,
/// open at the front on the stock's own edge, is also planned from the
/// air past that side in (the same material, no helix into it). With a
/// Minimum Ramp Diameter no helix in the pocket can have, the plan from a
/// helix is refused and the one from the air is taken: every way down is
/// outside the stock, nothing comes into the walls, and the simulation
/// finds no rapid through stock. With the front closed by a wall (the
/// floor open only into a channel, not on the stock's edge) there is no
/// way in from the air: refused as before. The same with the floor's
/// back corners rounded (arcs in its outline): still from the air.
#[test]
fn adaptive_clearing_comes_in_from_an_open_side_on_the_stock_edge() {
    for (closed, rounded) in [(false, false), (false, true), (true, false)] {
        let (mut doc, sketch) = if closed {
            pocket_with_channel_part(true)
        } else {
            (open_pocket_part(), "F9".to_owned())
        };
        if rounded {
            for (a, b) in [("c2", "c3"), ("c3", "c4")] {
                command(
                    &mut doc,
                    json!({"cmd": "sketch.fillet", "sketch": "F9", "a": a, "b": b, "radius": 3}),
                );
            }
        }
        // The floor's region (its key names the fillets' arcs too).
        let region = if rounded {
            let drawn = query(&doc, json!({"query": "sketch", "uid": "F9"}));
            let regions = drawn["regions"].as_array().unwrap();
            assert_eq!(regions.len(), 1, "{drawn}");
            regions[0]["key"].as_str().unwrap().to_owned()
        } else {
            R.to_owned()
        };
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "adaptive", "min_ramp_diameter": "40 mm"}, "tool": 1,
                "entry": {"kind": "helix", "radius": 20, "angle": 2},
                "inputs": [{"kind": "region", "sketch": sketch, "region": region}],
                "depths": {"bottom": -4, "step_down": 2}}}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        if closed {
            assert_eq!(op["state"], json!("failed"), "closed: {op}");
            assert!(
                op["error"]
                    .as_str()
                    .unwrap()
                    .contains("Minimum Ramp Diameter"),
                "closed: {op}"
            );
            continue;
        }
        assert_eq!(op["state"], json!("up_to_date"), "rounded {rounded}: {op}");
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let mut at = [0.0, 0.0, 100.0];
        let mut outside = 0;
        for m in paths["operations"][0]["toolpath"]["moves"]
            .as_array()
            .unwrap()
        {
            let to = [
                number(&m["to"][0]),
                number(&m["to"][1]),
                number(&m["to"][2]),
            ];
            if m["kind"] != json!("rapid") && to[2] < at[2] - 1e-9 && to[2] < -1e-9 {
                assert!(to[1] <= -3.0 + 1e-6, "down in the stock at {to:?}");
                outside += 1;
            }
            if to[2] < -1e-9 {
                assert!(
                    to[0] >= 11.0 - 1e-6 && to[0] <= 29.0 + 1e-6 && to[1] <= 19.0 + 1e-6,
                    "into a wall at {to:?}"
                );
            }
            at = to;
        }
        assert!(outside >= 2, "{outside} ways down outside the stock");
        let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
        assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);
    }
}

/// Pocket Selection by a chain: the open pocket's three walls
/// picked as an open chain of sketch lines is an open pocket open between
/// the chain's ends, cleared from outside the stock in by the Pocket and
/// by Adaptive Clearing, as its floor's face is; with a Stock Offset the
/// tool comes down that much farther out. Without Stock Contours the open
/// chain is refused in words.
#[test]
fn an_open_chain_is_an_open_pocket_cleared_from_outside_the_stock() {
    for (kind, offset) in [
        (json!({"type": "pocket"}), None),
        (json!({"type": "adaptive"}), None),
        (json!({"type": "pocket"}), Some(4.0)),
        (
            json!({"type": "adaptive", "transition_type": "smooth"}),
            Some(4.0),
        ),
    ] {
        let mut doc = open_pocket_part();
        command(&mut doc, json!({"cmd": "sketch.create"}));
        let curves: Vec<Value> = [[[8, 0], [8, 22]], [[8, 22], [32, 22]], [[32, 22], [32, 0]]]
            .iter()
            .map(|[a, b]| {
                command(
                    &mut doc,
                    json!({"cmd": "sketch.add_line", "sketch": "F10", "start": a, "end": b}),
                )["made"][0]
                    .clone()
            })
            .collect();
        let mut op = json!({
            "kind": kind, "tool": 1, "stock_contours": true,
            "inputs": [{"kind": "curves", "sketch": "F10", "curves": curves}],
            "depths": {"bottom": -4, "step_down": 2}});
        if let Some(o) = offset {
            op["stock_offset"] = json!(o);
        }
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": op}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("up_to_date"), "{kind} {offset:?}: {op}");
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let out = -3.0 - offset.unwrap_or(0.0);
        let mut at = [0.0, 0.0, 100.0];
        let mut floors: Vec<u64> = Vec::new();
        for m in paths["operations"][0]["toolpath"]["moves"]
            .as_array()
            .unwrap()
        {
            let to = [
                number(&m["to"][0]),
                number(&m["to"][1]),
                number(&m["to"][2]),
            ];
            if m["kind"] != json!("rapid")
                && to[2] < at[2] - 1e-9
                && to[2] < -1e-9
                && !floors.contains(&to[2].to_bits())
            {
                floors.push(to[2].to_bits());
                assert!(to[1] <= out + 1e-6, "{kind} {offset:?}: down at {to:?}");
            }
            if to[2] < -1e-9 {
                assert!(
                    to[0] >= 11.0 - 1e-6 && to[0] <= 29.0 + 1e-6 && to[1] <= 19.0 + 1e-6,
                    "{kind} {offset:?}: into a wall at {to:?}"
                );
            }
            at = to;
        }
        assert_eq!(floors.len(), 2, "{kind} {offset:?}");
        let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
        assert_eq!(sim["rapid_cuts"], json!([]), "{kind} {offset:?}");

        // Without Stock Contours: the Pocket refused in words; Adaptive
        // Clearing still from outside the stock in.
        let id = op["id"].clone();
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": id,
                   "changes": {"stock_contours": false, "stock_offset": null}}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        if kind["type"] == json!("pocket") {
            assert!(
                op["error"]
                    .as_str()
                    .unwrap_or("")
                    .contains("tick Stock Contours"),
                "{op}"
            );
            continue;
        }
        assert_eq!(op["state"], json!("up_to_date"), "{kind} unticked: {op}");
        assert!(op["notes"].to_string().contains(FROM_OUTSIDE), "{op}");
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let downs = ways_down(&paths["operations"][0]);
        assert!(!downs.is_empty(), "{kind} unticked");
        for to in downs {
            assert!(to[1] <= -3.0 + 1e-6, "{kind} unticked: down at {to:?}");
        }
        // The Stock Offset is kept to without the tick.
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": id,
                   "changes": {"stock_offset": 5}}),
        );
        command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let downs = ways_down(&paths["operations"][0]);
        assert!(!downs.is_empty(), "{kind} unticked, offset");
        for to in downs {
            assert!(to[1] <= -8.0 + 1e-6, "{kind} unticked, offset: {to:?}");
        }
    }
}

/// The ways down into the material (below Z0) of an operation's toolpath,
/// cuts going down, not rapids.
fn ways_down(op: &Value) -> Vec<[f64; 3]> {
    let mut at = [0.0, 0.0, 100.0];
    let mut downs = Vec::new();
    for m in op["toolpath"]["moves"].as_array().unwrap() {
        let to = [
            number(&m["to"][0]),
            number(&m["to"][1]),
            number(&m["to"][2]),
        ];
        if m["kind"] != json!("rapid") && to[2] < at[2] - 1e-9 && to[2] < -1e-9 {
            downs.push(to);
        }
        at = to;
    }
    downs
}

/// Adaptive Clearing without Stock Contours also plans an open
/// pocket run out to the stock and cleared from outside the stock in, whatever the stock's margin: [`open_pocket_part`]
/// (open at the front) with the stock 8 mm beyond the part and flush with
/// it. The run-out is kept wherever it plans (outside wins), the same plan as
/// the pick with Stock Contours ticked, so
/// never slower than that. Where the run-out is kept every way
/// down is outside the stock and, with the margin, the strip between the
/// part and the stock's edge in front of the pocket is cleared; else every
/// way down is inside the floor. Nothing comes into the walls; the
/// simulation finds no rapid through stock. With a boss standing in that
/// strip (outside the picked floor) the run-out would cut into it: no
/// refusal, the floor is cleared as picked (from a way down inside it)
/// and nothing comes into the boss.
#[test]
fn adaptive_clearing_runs_an_open_pocket_out_to_the_stock_without_stock_contours() {
    for (margin, boss) in [(8.0, false), (0.0, false), (8.0, true)] {
        let mut doc = open_pocket_part();
        if boss {
            command(
                &mut doc,
                json!([
                    {"cmd": "sketch.create"},
                    {"cmd": "sketch.add_rectangle", "sketch": "F10", "corner": [16, -6],
                     "width": 8, "height": 4},
                    {"cmd": "add_feature", "def": {"type": "extrude",
                        "profiles": [{"sketch": "F10", "region": R}],
                        "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
                ]),
            );
        }
        command(
            &mut doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
                "stock": {"kind": "around_bodies", "side": margin, "top": 0}}}),
        );
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "adaptive"}, "tool": 1,
                "inputs": [{"kind": "region", "sketch": "F9", "region": R}],
                "depths": {"bottom": -4, "step_down": 2}}}),
        );
        let case = format!("margin {margin}, boss {boss}");
        let inside = mitcad_model::cam::planned_inside_on_this_thread;
        let before = inside();
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        // Planned from a way down inside only where nothing plans from
        // outside, never to be thrown away.
        assert_eq!(inside() > before, boss, "{case}");
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("up_to_date"), "{case}: {op}");
        // Told where it comes down beside the stock, and only there.
        let told = op["notes"].to_string().contains(FROM_OUTSIDE);
        assert_eq!(told, !boss, "{case}: {op}");
        let kept = number(&op["duration"]);
        if !boss {
            // The run-out alone: the same pick with Stock Contours.
            let id = op["id"].clone();
            let edit = |on: bool| {
                json!({"cmd": "cam_operation_edit", "operation": id.clone(),
                       "changes": {"stock_contours": on}})
            };
            command(&mut doc, edit(true));
            let ticked = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
            // (Asked for with the tick: not told.)
            assert!(!ticked.to_string().contains(FROM_OUTSIDE), "{ticked}");
            let run_out = number(&ticked["setups"][0]["operations"][0]["duration"]);
            assert!(kept <= run_out + 1e-9, "{case}: {kept} > {run_out}");
            command(&mut doc, edit(false));
            command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        }
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let path = &paths["operations"][0];
        // The work origin is the stock's corner: the part's coordinates
        // are the toolpath's less the margin (and the boss's 6 in front,
        // when there is one: the stock is round it too). The stock's front
        // edge in the part's coordinates.
        let shift = [margin, margin + if boss { 6.0 } else { 0.0 }];
        let part = |to: [f64; 3]| [to[0] - shift[0], to[1] - shift[1], to[2]];
        let front = -shift[1];
        let downs: Vec<[f64; 3]> = ways_down(path).into_iter().map(part).collect();
        assert!(downs.len() >= 2, "{case}: {downs:?}");
        let mut strip = false;
        for m in path["toolpath"]["moves"].as_array().unwrap() {
            let to = part([
                number(&m["to"][0]),
                number(&m["to"][1]),
                number(&m["to"][2]),
            ]);
            if to[2] < -1e-9 {
                assert!(
                    to[0] >= 11.0 - 1e-6 && to[0] <= 29.0 + 1e-6 && to[1] <= 19.0 + 1e-6,
                    "{case}: into a wall at {to:?}"
                );
                if boss {
                    let dx = (16.0 - to[0]).max(to[0] - 24.0).max(0.0);
                    let dy = (-6.0 - to[1]).max(to[1] + 2.0).max(0.0);
                    assert!(
                        dx.hypot(dy) >= 3.0 - 1e-6,
                        "{case}: into the boss at {to:?}"
                    );
                }
                if m["kind"] != json!("rapid") && to[1] < -1.0 && to[1] > front + 3.0 {
                    strip = true;
                }
            }
        }
        if boss {
            // Cleared as picked: from a way down inside the floor.
            for to in &downs {
                assert!(to[1] >= 3.0 - 1e-6, "{case}: down at {to:?}");
            }
        } else if downs.iter().all(|to| to[1] <= front - 3.0 + 1e-6) {
            // The run-out kept.
            assert!(
                margin == 0.0 || strip,
                "{case}: the strip in front not cleared"
            );
        } else {
            // A plan from inside the floor, quicker.
            for to in &downs {
                assert!(to[1] >= -1e-6, "{case}: down at {to:?}");
            }
        }
        let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
        assert_eq!(
            sim["rapid_cuts"],
            json!([]),
            "{case}: {}",
            sim["rapid_cuts"]
        );
    }
}

/// An open chain with a boss inside it: the boss's outline picked too (a
/// closed outline inside the open chain) is the open pocket's island, so
/// the Pocket and Adaptive Clearing clear round it from outside the stock
/// in, never into it; Adaptive Clearing without Stock Contours too.
#[test]
fn a_closed_outline_inside_an_open_chain_is_its_island() {
    // Adaptive Clearing also without Stock Contours.
    for (kind, ticked) in [
        (json!({"type": "pocket"}), true),
        (json!({"type": "adaptive"}), true),
        (json!({"type": "adaptive"}), false),
    ] {
        let mut doc = Document::new(MockKernel::default());
        let body = |sketch: &str, corner: [f64; 2], size: [f64; 2], height: f64| {
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner,
                 "width": size[0], "height": size[1]},
                {"cmd": "add_feature", "def": {"type": "extrude",
                    "profiles": [{"sketch": sketch, "region": R}],
                    "extent": {"type": "distance", "distance": height}, "operation": "new_body"}}
            ])
        };
        command(&mut doc, body("F1", [0.0, 0.0], [40.0, 30.0], 6.0));
        command(&mut doc, body("F3", [0.0, 0.0], [8.0, 30.0], 10.0));
        command(&mut doc, body("F5", [32.0, 0.0], [8.0, 30.0], 10.0));
        command(&mut doc, body("F7", [8.0, 22.0], [24.0, 8.0], 10.0));
        command(&mut doc, body("F9", [16.0, 8.0], [8.0, 6.0], 10.0));
        tools_and_setup(&mut doc);
        command(&mut doc, json!({"cmd": "sketch.create"}));
        let mut inputs: Vec<Value> = vec![json!({"kind": "region", "sketch": "F9", "region": R})];
        let curves: Vec<Value> = [[[8, 0], [8, 22]], [[8, 22], [32, 22]], [[32, 22], [32, 0]]]
            .iter()
            .map(|[a, b]| {
                command(
                    &mut doc,
                    json!({"cmd": "sketch.add_line", "sketch": "F11", "start": a, "end": b}),
                )["made"][0]
                    .clone()
            })
            .collect();
        inputs.push(json!({"kind": "curves", "sketch": "F11", "curves": curves}));
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": kind, "tool": 1, "stock_contours": ticked, "inputs": inputs,
                "depths": {"bottom": -4, "step_down": 2}}}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("up_to_date"), "{kind}: {op}");
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let mut near_boss = f64::INFINITY;
        for m in paths["operations"][0]["toolpath"]["moves"]
            .as_array()
            .unwrap()
        {
            let to = [
                number(&m["to"][0]),
                number(&m["to"][1]),
                number(&m["to"][2]),
            ];
            if to[2] < -1e-9 {
                let dx = (16.0 - to[0]).max(to[0] - 24.0).max(0.0);
                let dy = (8.0 - to[1]).max(to[1] - 14.0).max(0.0);
                assert!(
                    dx.hypot(dy) >= 3.0 - 1e-6,
                    "{kind}: into the boss at {to:?}"
                );
                near_boss = near_boss.min(dx.hypot(dy));
            }
        }
        // It goes round the boss, close to it.
        assert!(near_boss < 3.5, "{kind}: {near_boss}");
        let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
        assert_eq!(sim["rapid_cuts"], json!([]), "{kind}");
    }
}

/// The keys of Adaptive Clearing's settings of GitHub #1110 in its kind.
const ADAPTIVE_KIND_KEYS: [&str; 5] = [
    "optimal_load",
    "transition_type",
    "min_cutting_radius",
    "no_engagement_feed",
    "lift_height",
];

/// Adaptive Clearing's settings of GitHub #1110 (Optimal Load, Transition
/// Type, Minimum Cutting Radius, No-Engagement Feedrate, Lift Height, and
/// Stock Contours with its Extension Method and Stock Offset): saved and
/// opened again unchanged, left out of the file unset, and leaving it
/// again when an edit clears them.
#[test]
fn adaptive_clearings_settings_are_saved_and_reopened_and_left_out_unset() {
    let mut doc = boss_part();
    let region = json!([{"kind": "region", "sketch": "F5", "region": R}]);
    let mut ids = Vec::new();
    for operation in [
        json!({"kind": {"type": "adaptive", "optimal_load": 1.2, "transition_type": "smooth",
                        "min_cutting_radius": 1.5, "no_engagement_feed": 2000, "lift_height": 0.5},
               "tool": 1, "inputs": region, "depths": {"bottom": -4, "step_down": 2},
               "stock_contours": true, "extension_method": "parallel", "stock_offset": 2}),
        json!({"kind": {"type": "adaptive"}, "tool": 1, "inputs": region,
               "depths": {"bottom": -4, "step_down": 2}}),
    ] {
        let added = command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
        ids.push(added["operation"].clone());
    }
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let ops = file["cam"]["setups"][0]["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 2);
    let set = &ops[0];
    for (key, want) in [
        ("optimal_load", json!(1.2)),
        ("transition_type", json!("smooth")),
        ("min_cutting_radius", json!(1.5)),
        ("no_engagement_feed", json!(2000.0)),
        ("lift_height", json!(0.5)),
    ] {
        assert_eq!(set["kind"][key], want, "{key}: {set}");
    }
    assert!(set["kind"].get("max_engagement").is_none(), "{set}");
    assert_eq!(set["stock_contours"], json!(true), "{set}");
    assert_eq!(set["extension_method"], json!("parallel"), "{set}");
    assert_eq!(set["stock_offset"], json!(2.0), "{set}");
    // Unset, none of them is in the file: an older design's Adaptive
    // Clearing is saved as before.
    let plain = &ops[1];
    for key in ADAPTIVE_KIND_KEYS {
        assert!(plain["kind"].get(key).is_none(), "{key}: {plain}");
    }
    for key in ["stock_contours", "extension_method", "stock_offset"] {
        assert!(plain.get(key).is_none(), "{key}: {plain}");
    }

    // Opened again: the same file.
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);

    // Cleared by an edit (the panel sends the kind without them), they
    // leave the file again.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": ids[0].clone(), "changes": {
            "kind": {"type": "adaptive"}, "stock_contours": false,
            "extension_method": null, "stock_offset": null}}),
    );
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let cleared = &file["cam"]["setups"][0]["operations"][0];
    for key in ADAPTIVE_KIND_KEYS {
        assert!(cleared["kind"].get(key).is_none(), "{key}: {cleared}");
    }
    for key in ["stock_contours", "extension_method", "stock_offset"] {
        assert!(cleared.get(key).is_none(), "{key}: {cleared}");
    }
}

/// A 40 x 30 plate 6 high (its top the floor, the face picked, with
/// two holes in its outline: A, X4 to 12 by Y4 to 10, empty; B, X4 to 12
/// by Y18 to 26, with a 2 x 2 pin 10 high standing in it at X7 to 9 by
/// Y21 to 23). Hole A goes through the block's mesh as well; B does not,
/// its top there level with the floor.
fn floor_with_holes_part() -> (Document<MockKernel>, String) {
    use mitcad_model::kernel::Curve3;
    use mitcad_model::{EdgeName, FaceName};
    let mut doc = Document::new(MockKernel::default());
    let extrude = |sketch: &str, height: f64| {
        json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": sketch, "region": R}],
            "extent": {"type": "distance", "distance": height}, "operation": "new_body"}})
    };
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            extrude("F1", 6.0),
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [7, 21], "width": 2, "height": 2},
            extrude("F3", 10.0),
        ]),
    );
    let face: FaceName = format!("F2:end({R})").parse().unwrap();
    let edge = EdgeName::new(face.clone(), face.clone());
    let mut boundary = Vec::new();
    for (lo, hi) in [
        ([0.0, 0.0], [40.0, 30.0]),
        ([4.0, 4.0], [12.0, 10.0]),
        ([4.0, 18.0], [12.0, 26.0]),
    ] {
        let p = [
            [lo[0], lo[1], 6.0],
            [hi[0], lo[1], 6.0],
            [hi[0], hi[1], 6.0],
            [lo[0], hi[1], 6.0],
        ];
        for i in 0..4 {
            boundary.push((
                edge.clone(),
                Curve3::Line {
                    start: p[i],
                    end: p[(i + 1) % 4],
                },
            ));
        }
    }
    doc.kernel()
        .face_boundaries
        .borrow_mut()
        .insert(face.to_string(), boundary);
    let body: BodyUid = serde_json::from_value(json!("F2.b0")).unwrap();
    let history = doc.body_shape(body).unwrap().history.clone();
    doc.kernel()
        .shape_meshes
        .borrow_mut()
        .insert(history, plate_with_hole_a());
    tools_and_setup(&mut doc);
    (doc, face.to_string())
}

/// The plate's mesh with hole A through it: the top and the underside in
/// four pieces round the hole, the plate's sides and the hole's walls.
fn plate_with_hole_a() -> TriangleMesh {
    let mut mesh = TriangleMesh::default();
    let mut quad = |p: [[f64; 3]; 4]| {
        let n = mesh.vertices.len() as u32;
        mesh.vertices.extend(p);
        mesh.triangles
            .extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
    };
    for z in [0.0, 6.0] {
        for (lo, hi) in [
            ([0.0, 0.0], [40.0, 4.0]),
            ([0.0, 10.0], [40.0, 30.0]),
            ([0.0, 4.0], [4.0, 10.0]),
            ([12.0, 4.0], [40.0, 10.0]),
        ] {
            quad([
                [lo[0], lo[1], z],
                [hi[0], lo[1], z],
                [hi[0], hi[1], z],
                [lo[0], hi[1], z],
            ]);
        }
    }
    for (lo, hi) in [([0.0, 0.0], [40.0, 30.0]), ([4.0, 4.0], [12.0, 10.0])] {
        let c = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
        for i in 0..4 {
            let (a, b) = (c[i], c[(i + 1) % 4]);
            quad([
                [a[0], a[1], 0.0],
                [b[0], b[1], 0.0],
                [b[0], b[1], 6.0],
                [a[0], a[1], 6.0],
            ]);
        }
    }
    mesh
}

/// Whether a cut at the floor (Z `floor`) of `op`'s toolpath passes over
/// the box `lo`..`hi` (arcs followed along their sweep).
fn cuts_over(op: &Value, floor: f64, lo: [f64; 2], hi: [f64; 2]) -> bool {
    let mut prev: [f64; 3] = [0.0, 0.0, 100.0];
    let mut over = false;
    for m in op["toolpath"]["moves"].as_array().unwrap() {
        let to = [
            number(&m["to"][0]),
            number(&m["to"][1]),
            number(&m["to"][2]),
        ];
        let level = (to[2] - floor).abs() < 1e-9 && (prev[2] - floor).abs() < 1e-9;
        for k in 0..=100 {
            let t = f64::from(k) / 100.0;
            let (x, y) = if m["kind"] == json!("arc") {
                let c = [number(&m["center"][0]), number(&m["center"][1])];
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
                (c[0] + r * a.cos(), c[1] + r * a.sin())
            } else {
                (
                    prev[0] + (to[0] - prev[0]) * t,
                    prev[1] + (to[1] - prev[1]) * t,
                )
            };
            over |= level && x > lo[0] && x < hi[0] && y > lo[1] && y < hi[1];
        }
        prev = to;
    }
    over
}

/// Adaptive Clearing without Stock Contours cuts over a picked
/// face's holes where nothing of the part stands in them (hole A), and
/// keeps a hole with something standing in it (B, the pin) as an island,
/// as Stock Contours does: the tool crosses A, never comes into B. A
/// Pocket on the same face does the same. Inside the
/// plate's edges or its sketch profile the pin is found and gone round
/// (2b); an outline across the pin is refused in words with the place.
#[test]
fn adaptive_clearing_cuts_over_a_faces_holes_but_not_one_with_a_pin() {
    for kind in ["adaptive", "pocket"] {
        let (mut doc, face) = floor_with_holes_part();
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": kind}, "tool": 1,
                "inputs": [{"kind": "face", "body": "F2.b0", "face": face}],
                "depths": {"step_down": 4}}}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("up_to_date"), "{kind}: {op}");
        assert!(
            op["notes"].to_string().contains(
                "Holes in the floor are cleared over: nothing may stand in them, no clamping \
                 screw either."
            ),
            "{op}"
        );
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let path = &paths["operations"][0];
        // The floor: the plate's top, 4 under the pin's.
        let floor = -4.0;
        assert!(
            cuts_over(path, floor, [6.0, 5.5], [10.0, 8.5]),
            "{kind}: hole A"
        );
        for m in path["toolpath"]["moves"].as_array().unwrap() {
            let to = [number(&m["to"][0]), number(&m["to"][1])];
            if number(&m["to"][2]) < -1e-9 {
                let dx = (4.0 - to[0]).max(to[0] - 12.0).max(0.0);
                let dy = (18.0 - to[1]).max(to[1] - 26.0).max(0.0);
                assert!(dx.hypot(dy) >= 3.0 - 1e-6, "{kind}: into hole B at {to:?}");
            }
        }
        let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
        assert_eq!(sim["rapid_cuts"], json!([]), "{kind}");
    }
    // The plate's own top edges picked as a closed chain, or the
    // plate's sketch profile: the pin standing inside is found and gone
    // round (its footprint an island), hole A cut over. An outline
    // crossing the pin is refused in words with the place.
    let plate = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]];
    let across = [[0.0, 0.0], [8.0, 0.0], [8.0, 30.0], [0.0, 30.0]];
    for (case, corners) in [("edges", plate), ("sketch", plate), ("across", across)] {
        let (mut doc, face) = floor_with_holes_part();
        let input = if case == "sketch" {
            json!({"kind": "region", "sketch": "F1", "region": R})
        } else {
            json!({"kind": "edges", "body": "F2.b0", "edges": top_edges(&doc, &face, corners)})
        };
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "adaptive"}, "tool": 1, "inputs": [input],
                "depths": {"bottom": -4, "step_down": 4}}}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        if case == "across" {
            assert_eq!(op["state"], json!("failed"), "{op}");
            let error = op["error"].as_str().unwrap_or("");
            assert!(
                error.contains("The part stands above the bottom inside the picked edges' outline"),
                "{op}"
            );
            assert!(error.contains("[placed:"), "{op}");
            continue;
        }
        assert_eq!(op["state"], json!("up_to_date"), "{case}: {op}");
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let path = &paths["operations"][0];
        assert!(
            cuts_over(path, -4.0, [6.0, 5.5], [10.0, 8.5]),
            "{case}: hole A"
        );
        for m in path["toolpath"]["moves"].as_array().unwrap() {
            let to = [number(&m["to"][0]), number(&m["to"][1])];
            if number(&m["to"][2]) < -1e-9 {
                let dx = (7.0 - to[0]).max(to[0] - 9.0).max(0.0);
                let dy = (21.0 - to[1]).max(to[1] - 23.0).max(0.0);
                assert!(dx.hypot(dy) >= 3.0 - 1e-6, "{case}: into the pin at {to:?}");
            }
        }
        assert!(
            // Every point of this box is within 2√2 of the pin: under the tool.
            !cuts_over(path, -4.0, [5.0, 19.0], [11.0, 25.0]),
            "{case}: over the pin"
        );
        let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
        assert_eq!(sim["rapid_cuts"], json!([]), "{case}");
    }
}

/// Pockets of a saved design (mitcad#7120): one on a picked face generated
/// by another MitCad opens out of date, and Generate then tells of the
/// holes; opened as it was saved, it and one on a sketch profile are up to
/// date. (Which operations have the word for it in their fingerprint:
/// `stock_contours_tests.rs`.)
#[test]
fn a_saved_pocket_over_a_faces_holes_is_generated_again_with_the_note() {
    let (mut doc, face) = floor_with_holes_part();
    for input in [
        json!({"kind": "face", "body": "F2.b0", "face": face}),
        json!({"kind": "region", "sketch": "F1", "region": R}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "pocket"}, "tool": 1, "inputs": [input],
                "depths": {"bottom": -4, "step_down": 4}}}),
        );
    }
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let states = |doc: &Document<MockKernel>| -> Vec<Value> {
        query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["state"].clone())
            .collect()
    };
    assert_eq!(states(&doc), ["up_to_date", "up_to_date"]);
    let reopened = |file: &str| {
        let kernel = MockKernel::default();
        *kernel.face_boundaries.borrow_mut() = doc.kernel().face_boundaries.borrow().clone();
        *kernel.shape_meshes.borrow_mut() = doc.kernel().shape_meshes.borrow().clone();
        let mut reopened = Document::from_json(file, kernel).unwrap();
        reopened.recompute();
        reopened
    };
    let saved = doc.to_json();
    assert_eq!(states(&reopened(&saved)), ["up_to_date", "up_to_date"]);

    let mut file: Value = serde_json::from_str(&saved).unwrap();
    file["cam"]["setups"][0]["operations"][0]["generated"] =
        json!("0123456789abcdef0123456789abcdef");
    let mut older = reopened(&file.to_string());
    assert_eq!(states(&older), ["out_of_date", "up_to_date"]);
    let generated = command(&mut older, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(states(&older), ["up_to_date", "up_to_date"]);
    let op = &generated["setups"][0]["operations"][0];
    assert!(
        op["notes"]
            .to_string()
            .contains("Holes in the floor are cleared over"),
        "{op}"
    );
}

/// The closed chain of edges at the plate's top (Z 6) through `corners`,
/// as the mock kernel's named curves: their names.
fn top_edges(doc: &Document<MockKernel>, face: &str, corners: [[f64; 2]; 4]) -> Vec<String> {
    use mitcad_model::kernel::Curve3;
    use mitcad_model::{EdgeName, FaceName};
    (0..4)
        .map(|i| {
            let level: FaceName = face.parse().unwrap();
            let wall: FaceName = format!("F2:side{i}").parse().unwrap();
            let name = EdgeName::new(level, wall).to_string();
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            doc.kernel().named_curves.borrow_mut().insert(
                name.clone(),
                Curve3::Line {
                    start: [a[0], a[1], 6.0],
                    end: [b[0], b[1], 6.0],
                },
            );
            name
        })
        .collect()
}

/// What an Adaptive Clearing without Stock Contours tells where it is
/// cleared from outside the stock.
const FROM_OUTSIDE: &str =
    "Cleared from outside the stock on its open side: keep jaws and clamps clear of it.";

/// A sketched area's Adaptive Clearing goes round the boss that stands in
/// it, and is out of date once the boss is somewhere else: generated again,
/// it goes round the new place.
#[test]
fn an_adaptive_clearing_follows_the_boss_in_its_area() {
    let boss = |x: f64| {
        json!({"type": "box", "plane": "xy", "corner": [x, 10], "length": 12, "width": 10,
               "height": 10, "operation": "new_body"})
    };
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": R}],
                "extent": {"type": "distance", "distance": 6}, "operation": "new_body"}},
            {"cmd": "add_feature", "def": boss(16.0)},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [0, 0], "width": 40, "height": 30}
        ]),
    );
    tools_and_setup(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "adaptive"}, "tool": 1,
            "inputs": [{"kind": "region", "sketch": "F4", "region": R}],
            "depths": {"bottom": -4, "step_down": 2}}}),
    );
    let state = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["state"].clone()
    };
    for x in [16.0, 12.0] {
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": "F3", "def": boss(x)}),
        );
        assert_ne!(state(&doc), json!("up_to_date"), "boss at {x}");
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        assert_eq!(state(&doc), json!("up_to_date"), "boss at {x}: {generated}");
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let mut low = 0;
        for m in paths["operations"][0]["toolpath"]["moves"]
            .as_array()
            .unwrap()
        {
            let to = [number(&m["to"][0]), number(&m["to"][1])];
            if number(&m["to"][2]) < -1e-9 {
                low += 1;
                let dx = (x - to[0]).max(to[0] - x - 12.0).max(0.0);
                let dy = (10.0 - to[1]).max(to[1] - 20.0).max(0.0);
                assert!(dx.hypot(dy) >= 3.0 - 1e-6, "into the boss at {to:?}");
            }
        }
        assert!(low > 10, "boss at {x}: {low}");
    }
}
