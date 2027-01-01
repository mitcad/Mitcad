// SPDX-License-Identifier: MIT
//! Trace through the model, on the mock kernel (its installed font's
//! letters are blocks, an outline font's):
//!
//! - An open sketch line and a circle with a 3 mm end mill: the center on
//!   them, 0.2 mm below the top with nothing given; an Axial Offset; Bottom;
//!   passes from the stock's top.
//! - A whole sketch with its open curves, its construction lines left out.
//! - A text of a single-line font, its strokes drawn out and back: each cut
//!   once, whole and typed; an outline font's outlines with a note.
//! - It saves and reopens as it was.
//! - Fade In and Fade Out: no gouge, the feeds of the posted program, edits,
//!   notes, and the same moves as before without a length.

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
    // To the line's left by the tool's radius, 2 mm on past its ends.
    let beside = json!([{"kind": "curves", "sketch": sketch, "curves": [l]}]);
    let on = json!({"tangential_extension": 2});
    add(&mut doc, trace(1, beside, json!({"sideways": "left"}), on));
    let ways = moves_across(&doc);
    assert!(ways.iter().flatten().all(|p| close(p[1], 11.5)), "{ways:?}");
    assert_eq!(ways[0][0], [8.0, 11.5, -0.2]);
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
    // Beside a line with its Top 6 mm down it goes back between the passes
    // over the block, not at a Retract Height inside it.
    let curve = line(&mut doc, &foot, [10.0, 40.0], [40.0, 40.0]);
    let inputs = json!([{"kind": "curves", "sketch": foot, "curves": [curve]}]);
    let depths = json!({"depths": {"top": -6, "bottom": -8, "step_down": 1}});
    add(
        &mut doc,
        trace(1, inputs, json!({"sideways": "left"}), depths),
    );
    let moves = last_toolpath(&doc)["toolpath"]["moves"].clone();
    let at = |m: &Value, k: usize| m["to"][k].as_f64().unwrap();
    let back: Vec<f64> = moves
        .as_array()
        .unwrap()
        .windows(2)
        .filter(|w| at(&w[0], 0) - at(&w[1], 0) > 1.0)
        .map(|w| at(&w[1], 2))
        .collect();
    assert!(back.len() == 1 && back[0] > 2.0, "{back:?}");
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
    // An Axial Offset deeper than the block goes through it.
    let curve = line(&mut doc, &sketch, [10.0, 15.0], [30.0, 15.0]);
    let inputs = json!([{"kind": "curves", "sketch": sketch, "curves": [curve]}]);
    let deep = trace(1, inputs, json!({"axial_offset": -10.5}), json!({}));
    let made = add(&mut doc, deep);
    let found = gouging(&doc);
    assert!(
        !found.is_empty() && found.iter().all(|o| *o == u64::from(made)),
        "{found:?}"
    );
}

/// The fastest the posted program (G-code in millimetres, one motion a line)
/// goes down on a feed move, and how many of those also go across.
fn posted_down(text: &str) -> (f64, usize) {
    let mut at = [f64::NAN; 3];
    let (mut motion, mut feed) = (0.0, 0.0);
    let (mut fastest, mut sloping) = (0.0_f64, 0);
    for l in text.lines().filter(|l| !l.starts_with('(')) {
        if l.contains("G53") {
            at = [f64::NAN; 3];
            continue;
        }
        let mut to = at;
        for word in l.split_whitespace() {
            let (letter, number) = word.split_at(1);
            let Ok(number) = number.parse::<f64>() else {
                continue;
            };
            match letter {
                "G" if number <= 3.0 => motion = number,
                "X" => to[0] = number,
                "Y" => to[1] = number,
                "Z" => to[2] = number,
                "F" => feed = number,
                _ => {}
            }
        }
        let across = (to[0] - at[0]).hypot(to[1] - at[1]);
        let down = at[2] - to[2];
        // (Places are written rounded, which counts in the shortest moves.)
        if motion > 0.0 && down > 0.1 {
            fastest = fastest.max(feed * down / across.hypot(down));
            sloping += usize::from(across > 0.0);
        }
        at = to;
    }
    (fastest, sloping)
}

/// A flute from the block's top down and up again, at the ends as drawn: its
/// cut is meant, its feeds stand in the program, and it is kept, edited and
/// refused as the other values are.
#[test]
fn a_line_that_fades_is_cut_checked_posted_and_kept() {
    let mut doc = mill_design();
    let sketch = new_sketch(&mut doc);
    let l = line(&mut doc, &sketch, [10.0, 10.0], [60.0, 10.0]);
    let picks = json!([{"kind": "curves", "sketch": sketch, "curves": [l]}]);
    let deep = json!({"axial_offset": -2});
    let passes = json!({"depths": {"step_down": 0.7}});
    let id = add(&mut doc, trace(1, picks, deep, passes));
    let plain = cuts(&doc).unwrap();
    let edit = |id: u32, kind: Value| {
        let mut changes = json!({"kind": {"type": "trace", "axial_offset": -2}});
        for (k, v) in kind.as_object().unwrap() {
            changes["kind"][k] = v.clone();
        }
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": changes})
    };
    let state = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0].clone()
    };
    assert_eq!(notes(&mut doc), Vec::<String>::new());
    assert_eq!(state(&doc)["state"], "up_to_date");
    let faded = json!({"fade_in": "3 mm + 2 mm", "fade_out": 30, "fade_shape": "smooth"});
    command(&mut doc, edit(id, faded));
    assert_eq!(state(&doc)["state"], "out_of_date");
    assert_eq!(notes(&mut doc), Vec::<String>::new());
    assert_eq!(state(&doc)["state"], "up_to_date");
    let made = cuts(&doc).unwrap();
    assert!(close(lowest(&made), -2.0), "{made:?}");
    // From the top at both ends, at the full depth 5 mm and 30 mm in.
    for x in [10.0, 60.0] {
        let end = made.iter().filter(|p| close(p[0], x));
        assert!(end.map(|p| p[2]).all(|z| close(z, 0.0)), "{made:?}");
    }
    let floor = made.iter().filter(|p| close(p[2], -2.0)).map(|p| p[0]);
    assert!(close(floor.clone().fold(f64::INFINITY, f64::min), 15.0));
    assert!(close(floor.fold(0.0, f64::max), 30.0));
    assert_eq!(gouging(&doc), Vec::<u64>::new());
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let (fastest, sloping) = posted_down(post["text"].as_str().unwrap());
    assert!(
        fastest <= 200.0 * 1.01 && sloping > 1,
        "{fastest} {sloping}"
    );
    // Saved and opened again as it was.
    let mut again = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    again.recompute();
    assert_eq!(cuts(&again).unwrap(), made);
    assert_eq!(state(&again)["kind"], state(&doc)["kind"]);
    assert_eq!(state(&again)["kind"]["fade_shape"], "smooth");
    // Longer than the line they meet; a closed line has none.
    let c = command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": [70, 30], "diameter": 16}),
    )["curves"][0]
        .clone();
    let both = json!([{"kind": "curves", "sketch": sketch, "curves": [l, c]}]);
    let mut longer = edit(id, json!({"fade_in": 60, "fade_out": 40}));
    longer["changes"]["inputs"] = both;
    command(&mut doc, longer);
    let told = notes(&mut doc);
    assert!(
        told.iter().any(|n| n.starts_with("1 closed line")),
        "{told:?}"
    );
    assert!(
        told.iter()
            .any(|n| n.contains("30 mm") && n.contains("20 mm")),
        "{told:?}"
    );
    assert_eq!(gouging(&doc), Vec::<u64>::new());
    let wrong = refusal(&mut doc, edit(id, json!({"fade_in": -1})));
    assert!(wrong.contains("Fade In must be zero or more"), "{wrong}");
    // Without a length it is cut as one that never had any.
    let mut none = edit(id, json!({"fade_in": 0, "fade_shape": "smooth"}));
    none["changes"]["inputs"] = json!([{"kind": "curves", "sketch": sketch, "curves": [l]}]);
    command(&mut doc, none);
    assert_eq!(cuts(&doc).unwrap(), plain);
    // Beside the block's edge on its inner side it still cuts into the part.
    let edge = line(&mut doc, &sketch, [20.0, 0.0], [80.0, 0.0]);
    let inputs = json!([{"kind": "curves", "sketch": sketch, "curves": [edge]}]);
    let kind = json!({"sideways": "left", "axial_offset": -2, "fade_in": 10, "fade_out": 10});
    let beside = add(&mut doc, trace(1, inputs, kind, json!({})));
    let found = gouging(&doc);
    assert!(
        !found.is_empty() && found.iter().all(|o| *o == u64::from(beside)),
        "{found:?}"
    );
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
