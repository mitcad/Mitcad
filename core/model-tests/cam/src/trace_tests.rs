// SPDX-License-Identifier: MIT
//! Trace through the model, on the mock kernel (its installed font's
//! letters are blocks, an outline font's):
//!
//! - An open sketch line and a circle with a 3 mm end mill: the center on
//!   them, 0.2 mm below the top with nothing given; an Axial Offset; Bottom;
//!   passes from the stock's top.
//! - A V-bit's Line Width sets its depth by its cone, 0.3 mm wide with
//!   nothing given; refused for an end mill and beside a Bottom.
//! - Beside an edge (Sideways Compensation) by the tool's radius.
//! - A whole sketch with its open curves, its construction lines left out.
//! - A text of a single-line font, its strokes drawn out and back: each cut
//!   once, whole and typed; an outline font's outlines with a note.
//! - It saves and reopens as it was; what it refuses, in words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;

use crate::chamfer_2d_tests::gouging;
use crate::v_carve_5836_tests::{
    add, command, cuts, design, last_feature, last_toolpath, query, refusal,
};

/// The design with a 3 mm end mill (1) as well.
fn mill_design() -> Document<MockKernel> {
    let mut doc = design();
    let mut machine = query(&doc, json!({"query": "cam_machines"}))["machines"][0].clone();
    let tools = machine["tools"]["tools"].as_array_mut().unwrap();
    tools.insert(
        0,
        json!({"number": 1, "name": "3 mm end mill", "shape": {"kind": "flat"},
               "diameter": 3, "flute_length": 12, "length": 30,
               "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}}),
    );
    let mut put = serde_json::Map::new();
    for key in ["id", "machine", "tools"] {
        put.insert(key.to_owned(), machine[key].clone());
    }
    command(&mut doc, json!({"cmd": "cam_machine_put", "machine": put}));
    doc
}

/// A sketch on the block's top.
fn new_sketch(doc: &mut Document<MockKernel>) -> String {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 10}}}),
    );
    let plane = last_feature(doc);
    command(doc, json!({"cmd": "sketch.create", "plane": plane}));
    last_feature(doc)
}

/// A line in `sketch`; its curve.
fn line(doc: &mut Document<MockKernel>, sketch: &str, a: [f64; 2], b: [f64; 2]) -> String {
    command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": a, "end": b}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned()
}

fn trace(tool: u32, inputs: Value, kind: Value, more: Value) -> Value {
    let mut op = json!({"kind": {"type": "trace"}, "tool": tool, "inputs": inputs});
    for (k, v) in kind.as_object().unwrap() {
        op["kind"][k] = v.clone();
    }
    for (k, v) in more.as_object().unwrap() {
        op[k] = v.clone();
    }
    op
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn lowest(cuts: &[[f64; 3]]) -> f64 {
    cuts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min)
}

/// The cuts across of the setup's last operation, start and end: not the
/// rapid ways between lines, nor what goes down or up in place.
fn moves_across(doc: &Document<MockKernel>) -> Vec<[[f64; 3]; 2]> {
    let mut at = [f64::NAN; 3];
    let mut out = Vec::new();
    for m in last_toolpath(doc)["toolpath"]["moves"].as_array().unwrap() {
        let to: [f64; 3] = std::array::from_fn(|i| m["to"][i].as_f64().unwrap());
        let level = (to[2] - at[2]).abs() < 1e-9;
        if m["kind"] != json!("rapid") && level && to != at {
            out.push([at, to]);
        }
        at = to;
    }
    out
}

/// Where the cuts across end.
fn across(doc: &Document<MockKernel>) -> Vec<[f64; 3]> {
    moves_across(doc).iter().map(|m| m[1]).collect()
}

/// How far the tool cuts across, straight lines only.
fn cut_across(doc: &Document<MockKernel>) -> f64 {
    moves_across(doc)
        .iter()
        .map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1]))
        .sum()
}

fn notes(doc: &mut Document<MockKernel>) -> Vec<String> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    ops.last().unwrap()["notes"]
        .as_array()
        .map(|n| n.iter().map(|n| n.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

fn auto(doc: &Document<MockKernel>, operation: Value) -> Value {
    query(
        doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": operation}),
    )["values"]
        .clone()
}

#[test]
fn an_open_line_and_a_circle_are_cut_on_their_center() {
    let mut doc = mill_design();
    let sketch = new_sketch(&mut doc);
    let l = line(&mut doc, &sketch, [10.0, 10.0], [40.0, 10.0]);
    let c = command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": [70, 30], "diameter": 16}),
    )["curves"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let picks = json!([{"kind": "curves", "sketch": sketch, "curves": [l, c]}]);
    let id = add(&mut doc, trace(1, picks.clone(), json!({}), json!({})));
    let made = cuts(&doc).unwrap();
    assert!(close(lowest(&made), -0.2), "{made:?}");
    assert!(made.contains(&[10.0, 10.0, -0.2]) && made.contains(&[40.0, 10.0, -0.2]));
    for p in made.iter().filter(|p| p[0] > 50.0) {
        assert!(close((p[0] - 70.0).hypot(p[1] - 30.0), 8.0), "{p:?}");
    }
    assert_eq!(notes(&mut doc), Vec::<String>::new());
    // Its name, and the values its panel shows.
    let op = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0].clone();
    assert_eq!(op["name"], "Trace 1");
    let values = auto(&doc, json!(id));
    assert_eq!(
        values["trace_axial_offset"],
        json!({"value": -0.2, "source": "default"})
    );
    assert_eq!(values["bottom"], json!({"value": -0.2, "source": "lines"}));
    assert!(values.get("stepover").is_none() && values.get("stock_to_leave").is_none());
    // An Axial Offset, in passes, back and forth.
    let changes =
        json!({"kind": {"type": "trace", "axial_offset": -1.5}, "depths": {"step_down": 0.5}});
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": changes}),
    );
    let ends: Vec<_> = across(&doc).into_iter().filter(|p| p[0] < 50.0).collect();
    assert_eq!(
        ends,
        [[40.0, 10.0, -0.5], [10.0, 10.0, -1.0], [40.0, 10.0, -1.5]]
    );
    // A Bottom typed.
    let changes = json!({"kind": {"type": "trace"}, "depths": {"bottom": -0.7}});
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": changes}),
    );
    assert!(close(lowest(&cuts(&doc).unwrap()), -0.7));
    // A line lower than the top, as a slot's bottom has it: the tip on it.
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let low = last_feature(&doc);
    let l = line(&mut doc, &low, [10.0, 40.0], [40.0, 40.0]);
    let picks = json!([{"kind": "curves", "sketch": low, "curves": [l]}]);
    add(&mut doc, trace(1, picks, json!({}), json!({})));
    assert!(close(lowest(&cuts(&doc).unwrap()), -10.0));
    // Saved and opened again as it was.
    let before = cuts(&doc).unwrap();
    let mut again = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    again.recompute();
    assert_eq!(cuts(&again).unwrap(), before);
}

#[test]
fn a_line_width_sets_a_v_bits_depth() {
    let mut doc = mill_design();
    let sketch = new_sketch(&mut doc);
    let l = line(&mut doc, &sketch, [10.0, 10.0], [40.0, 10.0]);
    let picks = json!([{"kind": "curves", "sketch": sketch, "curves": [l]}]);
    // 90 degrees, a sharp tip: 0.3 mm wide by default, 0.15 mm deep.
    let id = add(&mut doc, trace(2, picks.clone(), json!({}), json!({})));
    assert!(close(lowest(&cuts(&doc).unwrap()), -0.15));
    let values = auto(&doc, json!(id));
    assert_eq!(
        values["trace_line_width"],
        json!({"value": 0.3, "source": "default"})
    );
    // 1 mm wide, 0.5 mm deep; moved down by an Axial Offset.
    add(
        &mut doc,
        trace(2, picks.clone(), json!({"line_width": 1}), json!({})),
    );
    assert!(close(lowest(&cuts(&doc).unwrap()), -0.5));
    add(
        &mut doc,
        trace(
            2,
            picks.clone(),
            json!({"line_width": 1, "axial_offset": -0.1}),
            json!({}),
        ),
    );
    assert!(close(lowest(&cuts(&doc).unwrap()), -0.6));
    // A flat tip 2 mm wide: 2.1 mm by default, 3 mm wide is 0.5 mm deep.
    add(&mut doc, trace(3, picks.clone(), json!({}), json!({})));
    assert!(close(lowest(&cuts(&doc).unwrap()), -0.05));
    add(
        &mut doc,
        trace(3, picks.clone(), json!({"line_width": 3}), json!({})),
    );
    assert!(close(lowest(&cuts(&doc).unwrap()), -0.5));
    // Narrower than the tip, or with an end mill: why.
    add(
        &mut doc,
        trace(3, picks.clone(), json!({"line_width": 1}), json!({})),
    );
    let e = cuts(&doc).unwrap_err();
    assert!(e.contains("flat tip is 2 mm wide"), "{e}");
    add(
        &mut doc,
        trace(1, picks.clone(), json!({"line_width": 1}), json!({})),
    );
    let e = cuts(&doc).unwrap_err();
    assert!(e.contains("needs an engraving cutter"), "{e}");
    let both = trace(
        2,
        picks,
        json!({"line_width": 1}),
        json!({"depths": {"bottom": -1}}),
    );
    let e = refusal(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": both}),
    );
    assert!(e.contains("leave Bottom empty"), "{e}");
}

#[test]
fn an_engraving_into_the_part_is_no_gouge() {
    let mut doc = mill_design();
    let sketch = new_sketch(&mut doc);
    let curve = line(&mut doc, &sketch, [10.0, 15.0], [30.0, 15.0]);
    let inputs = json!([{"kind": "curves", "sketch": sketch, "curves": [curve]}]);
    let depths = json!({"depths": {"bottom": -0.4}});
    add(&mut doc, trace(1, inputs.clone(), json!({}), depths));
    add(
        &mut doc,
        trace(2, inputs, json!({"line_width": 1}), json!({})),
    );
    assert_eq!(gouging(&doc), Vec::<u64>::new());
    // Nor are lines at the block's foot, engraved in its top.
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let foot = last_feature(&doc);
    let mut at_foot = |y: f64, top: f64| {
        let curve = line(&mut doc, &foot, [10.0, y], [30.0, y]);
        let inputs = json!([{"kind": "curves", "sketch": foot, "curves": [curve]}]);
        let depths = json!({"depths": {"top": top, "bottom": -0.4}});
        let made = add(&mut doc, trace(1, inputs, json!({}), depths));
        (u64::from(made), gouging(&doc))
    };
    assert_eq!(at_foot(45.0, 0.0).1, Vec::<u64>::new());
    // The part is looked at all the same: over a Trace's own Top, and where
    // a facing pass goes into it.
    let (low, found) = at_foot(50.0, -0.3);
    assert!(!found.is_empty() && found.iter().all(|o| *o == low));
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": low}),
    );
    let face = add(
        &mut doc,
        json!({"kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -0.8}}),
    );
    let found = gouging(&doc);
    assert!(!found.is_empty() && found.iter().all(|o| *o == u64::from(face)));
}

/// Through the block a Trace is told, unless its Bottom says so.
#[test]
fn through_the_stock_it_is_told_unless_its_bottom_is_typed() {
    let mut doc = mill_design();
    let sketch = new_sketch(&mut doc);
    let curve = line(&mut doc, &sketch, [10.0, 15.0], [30.0, 15.0]);
    let inputs = json!([{"kind": "curves", "sketch": sketch, "curves": [curve]}]);
    for (kind, more, told) in [
        (json!({"axial_offset": -9}), json!({}), false),
        (json!({"axial_offset": -10.5}), json!({}), true),
        (json!({}), json!({"depths": {"bottom": -10.5}}), false),
    ] {
        let made = add(&mut doc, trace(1, inputs.clone(), kind.clone(), more));
        assert!(lowest(&cuts(&doc).unwrap()) < -8.9);
        let found = gouging(&doc);
        assert_eq!(!found.is_empty(), told, "{kind}: {found:?}");
        assert!(found.iter().all(|o| *o == u64::from(made)), "{found:?}");
        command(
            &mut doc,
            json!({"cmd": "cam_operation_delete", "operation": made}),
        );
    }
}

/// A sketch at the block's foot, the block the stock and no part in it: no
/// check for gouges sees that the Trace cuts through, a note tells it.
#[test]
fn a_trace_at_the_foot_of_a_stock_without_a_part_is_told() {
    let mut doc = mill_design();
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let sketch = last_feature(&doc);
    let curve = line(&mut doc, &sketch, [10.0, 15.0], [30.0, 15.0]);
    let inputs = json!([{"kind": "curves", "sketch": sketch, "curves": [curve]}]);
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
            "stock": {"kind": "body", "body": "F2.b0"}}}),
    );
    for (more, told) in [
        (json!({}), true),
        (json!({"depths": {"bottom": -1}}), false),
    ] {
        let made = add(&mut doc, trace(1, inputs.clone(), json!({}), more));
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
        let notes = op["notes"].to_string();
        assert_eq!(notes.contains("cuts through the stock"), told, "{op}");
        command(
            &mut doc,
            json!({"cmd": "cam_operation_delete", "operation": made}),
        );
    }
}

/// Beside the block's own outline a Trace on its inner side cuts into the
/// part, as a Contour there would, and is told; on its outer side nothing
/// is.
#[test]
fn on_the_wrong_side_of_an_outline_it_is_a_gouge() {
    let mut doc = mill_design();
    let sketch = new_sketch(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
               "width": 100, "height": 60}),
    );
    let mut inner = Vec::new();
    for sideways in ["left", "right"] {
        let made = add(
            &mut doc,
            trace(
                1,
                json!([{"kind": "sketch", "sketch": sketch}]),
                json!({"sideways": sideways}),
                json!({"depths": {"bottom": -4, "step_down": 2}}),
            ),
        );
        let made_cuts = cuts(&doc).unwrap();
        assert!(close(lowest(&made_cuts), -4.0), "{made_cuts:?}");
        let inside = made_cuts.iter().all(|p| p[0] > 1.0 && p[0] < 99.0);
        let found = gouging(&doc);
        assert_eq!(!found.is_empty(), inside, "{sideways}: {found:?}");
        assert!(found.iter().all(|o| *o == u64::from(made)), "{found:?}");
        inner.push(inside);
        command(
            &mut doc,
            json!({"cmd": "cam_operation_delete", "operation": made}),
        );
    }
    assert!(inner[0] != inner[1], "one side is the part's: {inner:?}");
}

#[test]
fn it_runs_beside_a_line_and_on_past_its_ends() {
    let mut doc = mill_design();
    let sketch = new_sketch(&mut doc);
    let l = line(&mut doc, &sketch, [10.0, 10.0], [40.0, 10.0]);
    let picks = json!([{"kind": "curves", "sketch": sketch, "curves": [l]}]);
    for (sideways, y) in [("left", 11.5), ("right", 8.5)] {
        add(
            &mut doc,
            trace(
                1,
                picks.clone(),
                json!({"sideways": sideways}),
                json!({"tangential_extension": 2}),
            ),
        );
        let made = moves_across(&doc);
        assert!(made.iter().flatten().all(|p| close(p[1], y)), "{made:?}");
        assert_eq!(made[0][0], [8.0, y, -0.2], "{sideways}");
        assert_eq!(made[made.len() - 1][1], [42.0, y, -0.2], "{sideways}");
        assert!(close(cut_across(&doc), 34.0), "{made:?}");
    }
    add(
        &mut doc,
        trace(2, picks, json!({"sideways": "left"}), json!({})),
    );
    let e = cuts(&doc).unwrap_err();
    assert!(e.contains("Sideways Compensation to Off"), "{e}");
}

/// Beside a line at the block's foot, its Top 6 mm down: back between the
/// passes over the block, not at the Retract Height inside it. With its Top
/// on the block's the Retract Height is over it.
#[test]
fn beside_a_line_low_in_the_stock_it_goes_back_over_it() {
    let mut doc = mill_design();
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let sketch = last_feature(&doc);
    let l = line(&mut doc, &sketch, [10.0, 40.0], [40.0, 40.0]);
    let picks = json!([{"kind": "curves", "sketch": sketch, "curves": [l]}]);
    let mut back = |depths: Value| -> Vec<f64> {
        let more = json!({"depths": depths});
        add(
            &mut doc,
            trace(1, picks.clone(), json!({"sideways": "left"}), more),
        );
        let made = last_toolpath(&doc)["toolpath"]["moves"].clone();
        let ends: Vec<[f64; 3]> = made
            .as_array()
            .unwrap()
            .iter()
            .map(|m| std::array::from_fn(|i| m["to"][i].as_f64().unwrap()))
            .collect();
        // The ways back, at the height they run at.
        ends.windows(2)
            .filter(|w| w[0][0] - w[1][0] > 1.0)
            .map(|w| w[1][2])
            .collect()
    };
    let low = back(json!({"top": -6, "bottom": -8, "step_down": 1}));
    assert!(low.len() == 1 && low[0] > 2.0, "{low:?}");
    let high = back(json!({"bottom": -2, "step_down": 1}));
    assert!(high.len() == 1 && close(high[0], 2.0), "{high:?}");
}

#[test]
fn a_whole_sketch_is_traced_with_its_open_curves() {
    let mut doc = mill_design();
    let sketch = new_sketch(&mut doc);
    line(&mut doc, &sketch, [10.0, 10.0], [40.0, 10.0]);
    let guide = line(&mut doc, &sketch, [10.0, 50.0], [40.0, 50.0]);
    command(
        &mut doc,
        json!({"cmd": "sketch.set_construction", "sketch": sketch, "curves": [guide]}),
    );
    let picks = json!([{"kind": "sketch", "sketch": sketch}]);
    add(&mut doc, trace(1, picks.clone(), json!({}), json!({})));
    let made = cuts(&doc).unwrap();
    assert!(made.iter().all(|p| p[1] == 10.0), "{made:?}");
    // A line drawn later is cut too, the nearest next.
    line(&mut doc, &sketch, [40.0, 20.0], [10.0, 20.0]);
    let made = across(&doc);
    assert_eq!(made, [[40.0, 10.0, -0.2], [10.0, 20.0, -0.2]]);
}

/// A design with the sketch text "TL" 10 mm high at (10, 20), its letters
/// a single-line font's: each stroke drawn out and back. A `T` 0.7 high
/// and 0.4 wide and an `L` 0.3 wide, in units of the height.
fn single_line_text() -> (Document<MockKernel>, String, String) {
    let mut doc = mill_design();
    let sketch = new_sketch(&mut doc);
    let file = format!(
        "{}/../../model/data/fonts/LiberationSans-Regular.ttf",
        env!("CARGO_MANIFEST_DIR")
    );
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_text", "sketch": sketch, "text": "TL", "at": [10, 20],
               "height": 10, "font_file": file}),
    );
    let text = made["texts"][0].as_str().unwrap().to_owned();
    let mut saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let there_and_back = |points: &[[f64; 2]]| -> Value {
        let n = points.len();
        let pieces: Vec<Value> = (0..n)
            .map(|i| json!([points[i], points[(i + 1) % n]]))
            .collect();
        json!(pieces)
    };
    let t = there_and_back(&[
        [0.2, 0.0],
        [0.2, 0.7],
        [0.0, 0.7],
        [0.2, 0.7],
        [0.4, 0.7],
        [0.2, 0.7],
    ]);
    let l = there_and_back(&[[0.0, 0.7], [0.0, 0.0], [0.3, 0.0], [0.0, 0.0]]);
    let found = glyphs_of(&mut saved).expect("the text's stored letters");
    found[0] = json!({"advance": 0.6, "contours": [t]});
    found[1] = json!({"advance": 0.5, "contours": [l]});
    let mut doc = Document::from_json(&saved.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    (doc, sketch, text)
}

/// The letters stored with the first text of a design file.
fn glyphs_of(v: &mut Value) -> Option<&mut Vec<Value>> {
    match v {
        Value::Object(map) => {
            if map
                .get("glyphs")
                .and_then(|g| g.get("glyphs"))
                .is_some_and(Value::is_array)
            {
                return map.get_mut("glyphs")?.get_mut("glyphs")?.as_array_mut();
            }
            map.values_mut().find_map(glyphs_of)
        }
        Value::Array(list) => list.iter_mut().find_map(glyphs_of),
        _ => None,
    }
}

#[test]
fn a_single_line_fonts_strokes_are_cut_once() {
    let (mut doc, sketch, text) = single_line_text();
    let picks = json!([{"kind": "region", "sketch": sketch, "region": format!("r{{{text}}}")}]);
    add(
        &mut doc,
        trace(2, picks, json!({"preserve_order": true}), json!({})),
    );
    let made = cuts(&doc).unwrap();
    // The T's bar and its stem, then the L in one: 4 + 7 + 7 + 3 mm.
    let length = cut_across(&doc);
    assert!((length - 21.0).abs() < 1e-6, "{length}: {made:?}");
    assert!(close(lowest(&made), -0.15));
    assert_eq!(notes(&mut doc), Vec::<String>::new());
    // From stroke to stroke at the retract height, unless a fixture stands
    // there.
    let ways = |doc: &Document<MockKernel>| -> usize {
        let moves = last_toolpath(doc)["toolpath"]["moves"].clone();
        let at = |m: &Value, k: usize| m["to"][k].as_f64().unwrap();
        let moves = moves.as_array().unwrap();
        let low = moves.windows(2).filter(|w| {
            let apart = (at(&w[0], 0) - at(&w[1], 0)).hypot(at(&w[0], 1) - at(&w[1], 1));
            w[1]["kind"] == json!("rapid") && apart > 0.1 && close(at(&w[1], 2), 2.0)
        });
        low.count()
    };
    assert!(ways(&doc) > 0);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [5, 15],
               "length": 30, "width": 30, "height": 40, "operation": "new_body"}}),
    );
    let clamp = format!("{}.b0", last_feature(&doc));
    let with = |doc: &mut Document<MockKernel>, fixtures: Value| {
        command(
            doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"fixtures": fixtures}}),
        );
    };
    with(&mut doc, json!([clamp]));
    assert_eq!(ways(&doc), 0);
    with(&mut doc, json!([]));
    let last = last_feature(&doc);
    command(&mut doc, json!({"cmd": "delete_feature", "uid": last}));
    // Letters as areas: a font of the user's own has none either.
    let picks = json!([{"kind": "region", "sketch": sketch, "region": format!("r{{{text}}}")}]);
    for (kind, tool) in [("v_carve", 2), ("pocket", 1)] {
        let id = add(
            &mut doc,
            trace(tool, picks.clone(), json!({"type": kind}), json!({})),
        );
        let e = cuts(&doc).unwrap_err();
        assert!(e.contains("is a single-line font"), "{kind}: {e}");
        command(
            &mut doc,
            json!({"cmd": "cam_operation_delete", "operation": id}),
        );
    }
    // The whole sketch is that text.
    add(
        &mut doc,
        trace(
            2,
            json!([{"kind": "sketch", "sketch": sketch}]),
            json!({"preserve_order": true}),
            json!({}),
        ),
    );
    assert_eq!(cuts(&doc).unwrap(), made);
    // Letters too small for the line are told.
    add(
        &mut doc,
        trace(
            1,
            json!([{"kind": "sketch", "sketch": sketch}]),
            json!({}),
            json!({}),
        ),
    );
    let told = notes(&mut doc);
    assert!(
        told.iter()
            .any(|n| n.contains("Letters 10 mm high run together")),
        "{told:?}"
    );
}

#[test]
fn an_outline_fonts_letters_are_cut_round_and_told() {
    let mut doc = mill_design();
    let typed = json!([{"kind": "text", "text": {"words": "Mi", "height": 10},
                        "at": {"point": [10, 20, 10]}}]);
    let id = add(&mut doc, trace(2, typed, json!({}), json!({})));
    assert!(close(lowest(&cuts(&doc).unwrap()), -0.15));
    let told = notes(&mut doc);
    assert!(
        told.iter().any(|n| n.contains("is an outline font")),
        "{told:?}"
    );
    // Edit as Sketch keeps the cuts.
    let before = cuts(&doc).unwrap();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_text_to_sketch", "operation": id}),
    );
    let after = cuts(&doc).unwrap();
    assert_eq!(before.len(), after.len());
    for (a, b) in before.iter().zip(&after) {
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-6), "{a:?} {b:?}");
    }
}

#[test]
fn what_a_trace_cannot_do_is_refused_in_words() {
    let mut doc = mill_design();
    let sketch = new_sketch(&mut doc);
    let l = line(&mut doc, &sketch, [10.0, 10.0], [40.0, 10.0]);
    let picks = json!([{"kind": "curves", "sketch": sketch, "curves": [l]}]);
    for (kind, more, why) in [
        (
            json!({}),
            json!({"entry": {"kind": "helix", "angle": 3}}),
            "no room for a helix",
        ),
        (json!({}), json!({"stock_to_leave": 0.2}), "Stock to Leave"),
        (json!({"repeat": 50}), json!({}), "Repeat Passes"),
        (
            json!({}),
            json!({"tabs": {"count": 2, "width": 5, "height": 1}}),
            "Holding tabs are for contours",
        ),
    ] {
        let e = refusal(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1,
                   "operation": trace(1, picks.clone(), kind, more)}),
        );
        assert!(e.contains(why), "{e}");
    }
    add(&mut doc, trace(1, json!([]), json!({}), json!({})));
    let e = cuts(&doc).unwrap_err();
    assert!(e.contains("The trace has no lines"), "{e}");
    add(
        &mut doc,
        trace(1, picks, json!({"axial_offset": 1}), json!({})),
    );
    let e = cuts(&doc).unwrap_err();
    assert!(e.contains("cuts nothing"), "{e}");
}

/// The bundled single-line font, typed in the operation and in a sketch:
/// the strokes as the font has them, each cut once, and no note of an
/// outline font.
#[test]
fn the_bundled_single_line_font_is_cut_in_lines() {
    let mut doc = mill_design();
    let typed = |words: &str| {
        json!([{"kind": "text", "text": {"words": words, "height": 10,
                "font": "Relief SingleLine CAD"}, "at": {"point": [10, 20, 10]}}])
    };
    let id = add(
        &mut doc,
        trace(2, typed("LT"), json!({"preserve_order": true}), json!({})),
    );
    let made = cuts(&doc).unwrap();
    let length = cut_across(&doc);
    // The L 6.7 up and 3.18 along, the T's stem 6.7 and its bar 4.4.
    assert!((length - 20.98).abs() < 1e-6, "{length}: {made:?}");
    assert!(close(lowest(&made), -0.15));
    assert_eq!(notes(&mut doc), Vec::<String>::new());
    command(
        &mut doc,
        json!({"cmd": "cam_operation_text_to_sketch", "operation": id}),
    );
    let after = cuts(&doc).unwrap();
    assert_eq!(made.len(), after.len());
    // An i: its stem 5.55, its dot 1.07 once, without the tick on its end.
    add(&mut doc, trace(2, typed("i"), json!({}), json!({})));
    let length = cut_across(&doc);
    assert!((length - 6.62).abs() < 1e-6, "{length}");
    // Letters as areas: it has none, only an o's ring; typed, or picked as
    // the sketch text the first one became.
    let picked =
        query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["inputs"]
            .clone();
    assert_ne!(picked, typed("LT"));
    for inputs in [typed("o1"), picked] {
        add(
            &mut doc,
            trace(2, inputs, json!({"type": "v_carve"}), json!({})),
        );
        let e = cuts(&doc).unwrap_err();
        assert!(e.contains("is a single-line font"), "{e}");
    }
    // Curves too, and rings: all of it lines, none cut round.
    add(
        &mut doc,
        trace(2, typed("MitCad 1234567890"), json!({}), json!({})),
    );
    assert!(!cuts(&doc).unwrap().is_empty());
    assert!(
        !notes(&mut doc).iter().any(|n| n.contains("outline font")),
        "{:?}",
        notes(&mut doc)
    );
}
