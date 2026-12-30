// SPDX-License-Identifier: MIT
//! A base view of a sheet-metal body's Flat Pattern (mitcad#2280) on the
//! mock kernel: a sheet Face of `w` x 20 (1 mm thick, no bends: the mock
//! kernel develops flat panels only) seen square on along its pattern's
//! frame whatever direction is given, its blank's size following the
//! sketch, its bend notes turned off and on, no projected view from it,
//! and the view kept with the reason in words while the pattern cannot be
//! made. One of a body in a component placed in the assembly, on the root's
//! drawing (mitcad#7661), is the view the component's own drawing has. The
//! pattern's other side and the design file round trip:
//! `flat_pattern_flip_4696_tests`. The bend lines of real bends (up and
//! down in their two patterns, their notes and a dimension on the view)
//! are checked through OCCT by the CLI script
//! `drawing_flat_pattern_view.json`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::user_message;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn near(a: &Value, b: f64) -> bool {
    a.as_f64().is_some_and(|a| (a - b).abs() < 1e-6)
}

/// The view of this id as the `drawing` query gives it.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The blank's size in the view, as the query gives it.
fn size(view: &Value) -> [f64; 2] {
    let size = &view["flat_pattern"]["size"];
    [
        size[0].as_f64().unwrap_or(f64::NAN),
        size[1].as_f64().unwrap_or(f64::NAN),
    ]
}

fn assert_axes(view: &Value, eye: [f64; 3], x: [f64; 3]) {
    let direction = &view["direction"];
    for k in 0..3 {
        assert!(near(&direction["toward_eye"][k], eye[k]), "{direction}");
        assert!(near(&direction["x_axis"][k], x[k]), "{direction}");
    }
}

/// Sheet rules F1, Sketch F2 with a `w` x 20 rectangle at the origin, the
/// sheet Face F3 (F3.b0) on it, and an A3 drawing D1.
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "w", "value": 40},
            {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
              "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
              "bend_relief": {"type": "round", "width": 1, "depth": 3},
              "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": "w", "height": 20},
            {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
              "profiles": [{"sketch": "F2", "region": R}]}},
            {"cmd": "add_drawing", "size": "A3"},
        ]),
    );
    doc
}

#[test]
fn a_flat_pattern_view_shows_the_blank_square_on_and_follows_it() {
    let mut doc = plate();
    // Placed with the Front direction: the blank is seen along its frame
    // all the same (the pattern's own settings, a new item's here).
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "subject": {"type": "flat_pattern", "body": "F3.b0"}, "at": [150, 150],
               "scale": "1:1"}),
    );
    let id = added["view"].as_u64().unwrap();
    let shown = view(&doc, id);
    assert_eq!(
        shown["subject"],
        json!({"type": "flat_pattern", "body": "F3.b0"}),
        "{shown}"
    );
    // Seen from its front, below the Face (mitcad#4967).
    assert_axes(&shown, [0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]);
    let [w, h] = size(&shown);
    assert!(
        (w - 40.0).abs() < 1e-6 && (h - 20.0).abs() < 1e-6,
        "{shown}"
    );
    assert_eq!(shown["flat_pattern"]["body"], "F3.b0", "{shown}");
    assert_eq!(shown["flat_pattern"]["bends"], 0, "{shown}");
    assert_eq!(shown["flat_pattern"]["bend_lines"], json!([]), "{shown}");
    assert_eq!(shown["flat_pattern"]["bend_notes"], true, "{shown}");
    // A blank with no bends has no tangent lines (mitcad#5719), Tangent
    // Edges on or off.
    assert_eq!(shown["flat_pattern"]["tangent_lines"], json!([]), "{shown}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "style": {"tangent_edges": true}}),
    );
    let tangent = view(&doc, id);
    assert_eq!(tangent["flat_pattern"]["tangent_edges"], true, "{tangent}");
    assert_eq!(
        tangent["flat_pattern"]["tangent_lines"],
        json!([]),
        "{tangent}"
    );
    assert!(shown.get("error").is_none(), "{shown}");

    // Its orientation is the pattern's: a direction given is refused.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "direction": "top"}),
    );
    assert!(error.contains("Flat Pattern"), "{error}");
    // No views from its sides.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": id,
               "side": "right"}),
    );
    assert!(
        error.contains("no projected, auxiliary or section views"),
        "{error}"
    );
    // Turned on the sheet as any view.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "rotation": 90}),
    );
    let turned = view(&doc, id);
    assert!(near(&turned["rotation"], 90.0), "{turned}");
    let [w, h] = size(&turned);
    assert!(
        (w - 20.0).abs() < 1e-6 && (h - 40.0).abs() < 1e-6,
        "{turned}"
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "rotation": 0}),
    );

    // The bend notes off and on again; only a Flat Pattern view has them.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "bend_notes": false}),
    );
    let quiet = view(&doc, id);
    assert_eq!(quiet["subject"]["bend_notes"], false, "{quiet}");
    assert_eq!(quiet["flat_pattern"]["bend_notes"], false, "{quiet}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "bend_notes": true}),
    );
    assert!(view(&doc, id)["subject"].get("bend_notes").is_none());
    let folded = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "subject": {"type": "bodies", "bodies": [{"body": "F3.b0"}]}, "at": [300, 150],
               "scale": "1:1"}),
    )["view"]
        .as_u64()
        .unwrap();
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": folded, "bend_notes": false}),
    );
    assert!(error.contains("bend notes"), "{error}");
    assert!(view(&doc, folded).get("flat_pattern").is_none());

    // A wider sketch widens the blank.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "w", "value": 50}),
    );
    let [w, h] = size(&view(&doc, id));
    assert!((w - 50.0).abs() < 1e-6 && (h - 20.0).abs() < 1e-6);

    // A scale leaves the body no sheet metal: the view stays, not drawn,
    // with the reason in words; it comes back with the pattern.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "scale", "bodies": ["F3.b0"],
               "point": {"type": "origin"}, "scale": {"type": "uniform", "factor": 2}}}),
    );
    let broken = view(&doc, id);
    assert_eq!(broken["broken"], true, "{broken}");
    let error = user_message(broken["error"].as_str().unwrap());
    assert!(
        error.contains("Flat Pattern") && error.contains("no longer sheet metal"),
        "{error}"
    );
    assert!(!error.contains("F3"), "in words: {error}");
    command(&mut doc, json!({"cmd": "undo"}));
    let again = view(&doc, id);
    assert!(again.get("broken").is_none(), "{again}");
    assert!((size(&again)[0] - 50.0).abs() < 1e-6, "{again}");
}

/// A U channel (two corners bent at 3 inside, 2 thick) rolled along a line
/// of 100, a quarter arc of radius 200 and a line of 100 (Section K-Factor
/// 0.85): the body F4.b0, whose blank is 543.533 x 70.566 with the path
/// arc from 100 to 443.533 along it, and an A3 drawing D1.
fn rolled_channel() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    roll_channel(&mut doc);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// The contour roll of [`rolled_channel`] with this Section K-Factor.
fn contour_roll(factor: f64) -> Value {
    json!({"type": "sheet_contour_roll", "rules": "F1",
           "sketch": "F2", "curves": ["c5", "c6", "c7"],
           "path": {"sketch": "F3", "curves": ["c3", "c6", "c8"]},
           "unroll": "section_k_factor", "section_k_factor": factor})
}

/// [`rolled_channel`]'s body F4.b0 in the active component.
fn roll_channel(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 2, "bend_radius": 3,
              "allowance": {"type": "k_factor", "k": 0.5}, "reference_side": "front",
              "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
              "corner_relief": {"type": "round", "width": 2, "depth": 3}}},
            {"cmd": "add_feature", "def": {"type": "sketch", "plane": "yz", "entities": [
              {"id": "p1", "type": "point", "at": [-15, 0]},
              {"id": "p2", "type": "point", "at": [-15, -20]},
              {"id": "p3", "type": "point", "at": [15, -20]},
              {"id": "p4", "type": "point", "at": [15, 0]},
              {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
              {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
              {"id": "c7", "type": "line", "start": "p3", "end": "p4"}]}},
            {"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
              {"id": "p1", "type": "point", "at": [0, 0]},
              {"id": "p2", "type": "point", "at": [100, 0]},
              {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
              {"id": "p4", "type": "point", "at": [100, 200]},
              {"id": "p5", "type": "point", "at": [300, 200]},
              {"id": "c6", "type": "arc", "center": "p4", "start": "p2", "end": "p5"},
              {"id": "p7", "type": "point", "at": [300, 300]},
              {"id": "c8", "type": "line", "start": "p5", "end": "p7"}]}},
            {"cmd": "add_feature", "def": contour_roll(0.85)},
        ]),
    );
}

/// The entities of a DXF: its records (group code 0, read in pairs) that
/// are no section, table or block bookkeeping.
fn dxf_lines(text: &str) -> usize {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let bookkeeping = [
        "SECTION", "ENDSEC", "TABLE", "ENDTAB", "BLOCK", "ENDBLK", "EOF", "SEQEND",
    ];
    lines
        .chunks(2)
        .filter(|pair| pair.len() == 2 && pair[0] == "0" && !bookkeeping.contains(&pair[1]))
        .count()
}

/// The reporter's Flat Pattern view of a path-rolled blank (mitcad#5719):
/// with Tangent Edges each interior tangent line once (the path arc's two
/// limits across the blank, the section bends' four along it), none with
/// it off; Flip, shading, Bend Notes off and a reopened design keep them,
/// the bend lines and their notes keep their places and counts, and the
/// DXF export draws them.
#[test]
fn a_flat_pattern_view_draws_its_bends_tangent_lines_with_tangent_edges() {
    let mut doc = rolled_channel();
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "flat_pattern", "body": "F4.b0"}, "at": [210, 150],
               "scale": "1:2"}),
    )["view"]
        .as_u64()
        .unwrap();
    let style = |doc: &mut Document<MockKernel>, style: Value| {
        command(
            doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "style": style}),
        );
    };
    let lines = |shown: &Value| {
        shown["flat_pattern"]["tangent_lines"]
            .as_array()
            .unwrap()
            .len()
    };
    // Tangent Edges off: no tangent lines; the bend lines of the path arc
    // and the section's two bends with their notes.
    style(&mut doc, json!({"tangent_edges": false}));
    let off = view(&doc, id);
    assert!(off.get("error").is_none(), "{off}");
    assert_eq!(off["flat_pattern"]["tangent_edges"], false, "{off}");
    assert_eq!(lines(&off), 0, "{off}");
    let bend_lines = off["flat_pattern"]["bend_lines"].clone();
    assert_eq!(bend_lines.as_array().unwrap().len(), 3, "{off}");
    // On: each tangent line once, thin.
    style(&mut doc, json!({"tangent_edges": true}));
    let on = view(&doc, id);
    assert_eq!(on["flat_pattern"]["tangent_edges"], true, "{on}");
    assert_eq!(lines(&on), 6, "{on}");
    assert_eq!(on["flat_pattern"]["bend_lines"], bend_lines, "{on}");
    for line in on["flat_pattern"]["tangent_lines"].as_array().unwrap() {
        assert_eq!(
            line["pen"], on["flat_pattern"]["tangent_lines"][0]["pen"],
            "{on}"
        );
    }
    // The path arc's limits across the blank, 343.533 apart at 1:2.
    let ends = |line: &Value| -> [[f64; 2]; 2] {
        std::array::from_fn(|k| std::array::from_fn(|i| line["line"][k][i].as_f64().unwrap()))
    };
    let tangent_lines: Vec<[[f64; 2]; 2]> = on["flat_pattern"]["tangent_lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(ends)
        .collect();
    let length = |[a, b]: &[[f64; 2]; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let width = 58.0 + 4.0 * std::f64::consts::PI;
    let blank = 200.0 + std::f64::consts::FRAC_PI_2 * (200.0 + 0.85 * 22.0);
    let short = tangent_lines
        .iter()
        .filter(|l| (length(l) - width / 2.0).abs() < 1e-6)
        .count();
    let long = tangent_lines
        .iter()
        .filter(|l| (length(l) - blank / 2.0).abs() < 1e-6)
        .count();
    assert_eq!((short, long), (2, 4), "{tangent_lines:?}");
    // Bend Notes off, Flip and shading keep them; the bend lines stay.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "bend_notes": false}),
    );
    let quiet = view(&doc, id);
    assert_eq!(lines(&quiet), 6, "{quiet}");
    assert_eq!(
        quiet["flat_pattern"]["bend_lines"]
            .as_array()
            .unwrap()
            .len(),
        3,
        "{quiet}"
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "bend_notes": true}),
    );
    let flipped = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "flat_pattern", "body": "F4.b0", "flipped": true},
               "at": [210, 250], "scale": "1:2",
               "style": {"tangent_edges": true}}),
    )["view"]
        .as_u64()
        .unwrap();
    let other = view(&doc, flipped);
    assert_eq!(other["flat_pattern"]["flipped"], true, "{other}");
    assert_eq!(lines(&other), 6, "{other}");
    style(&mut doc, json!({"tangent_edges": true, "shaded": true}));
    assert_eq!(lines(&view(&doc, id)), 6);
    style(&mut doc, json!({"tangent_edges": true}));
    // Reopened, the same.
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    let reopened = view(&opened, id);
    assert_eq!(lines(&reopened), 6, "{reopened}");
    assert_eq!(
        reopened["flat_pattern"]["bend_lines"], bend_lines,
        "{reopened}"
    );
    // The DXF draws the six lines more with Tangent Edges than without.
    let dir = mitcad_model::testing::unique_temp_dir("flat-pattern-tangents");
    let export = |doc: &mut Document<MockKernel>, name: &str| {
        let path = dir.join(name);
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
        dxf_lines(&std::fs::read_to_string(&path).unwrap())
    };
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": flipped,
               "style": {"tangent_edges": false}}),
    );
    let with = export(&mut doc, "with.dxf");
    style(&mut doc, json!({"tangent_edges": false}));
    let without = export(&mut doc, "without.dxf");
    assert!(with >= without + 6, "{with} lines with, {without} without");
}

/// What a drawing's first sheet shows of its views and annotations, as the
/// `drawing` query gives it.
fn shown_on(doc: &Document<MockKernel>, drawing: &str) -> Value {
    let sheet = query(
        doc,
        json!({"query": "drawing", "drawing": drawing, "geometry": false}),
    )["sheets"][0]
        .clone();
    let pick = |items: &Value, keys: &[&str]| -> Vec<Value> {
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|item| keys.iter().map(|k| item[*k].clone()).collect())
            .collect()
    };
    json!({
        "views": pick(
            &sheet["views"],
            &["id", "type", "box", "flat_pattern", "circle", "breaks", "broken", "error"],
        ),
        "annotations": pick(
            &sheet["annotations"],
            &["id", "type", "value", "at", "cells", "broken"],
        ),
    })
}

/// Whether two answers are the same but for the occurrence they name, their
/// numbers to a millionth.
fn alike(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(_), Value::Number(_)) => near(a, b.as_f64().unwrap()),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| alike(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| k == "occurrence" || b.get(k).is_some_and(|w| alike(v, w)))
        }
        _ => a == b,
    }
}

/// A Flat Pattern view of a body in a component (mitcad#7661): Bracket in
/// Frame, both turned and far from the design's origin. On the root's
/// drawing it is, with everything put on it, the view the component's own
/// drawing has of the body, whatever is done to either: flipped, seen from
/// the other side, the occurrence moved, the body edited, its pattern lost
/// and the design opened again.
#[test]
fn a_flat_pattern_in_an_occurrence_is_the_view_of_the_components_own_drawing() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "create_component", "name": "Frame", "transform":
              {"translation": [900, -400, 250], "rotation": {"axis": [0, 0, 1], "angle": 0.6}}},
            {"cmd": "create_component", "name": "Bracket", "transform":
              {"translation": [30, 700, 0], "rotation": {"axis": [1, 0, 0], "angle": 1.1}}},
        ]),
    );
    roll_channel(&mut doc);
    let mut drawings: Vec<String> = Vec::new();
    for (component, occurrence) in [("C0", Some("O1/O2")), ("C2", None)] {
        let drawing = command(
            &mut doc,
            json!({"cmd": "add_drawing", "component": component, "size": "A3"}),
        )["drawing"]
            .as_str()
            .unwrap()
            .to_owned();
        let of_body = |mut value: Value| {
            if let Some(path) = occurrence {
                value["occurrence"] = json!(path);
            }
            value
        };
        // The view, its detail, a dimension of a bend line, the bend table
        // and a break.
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": drawing, "type": "base",
                   "subject": of_body(json!({"type": "flat_pattern", "body": "F4.b0"})),
                   "at": [210, 150], "scale": "1:2"}),
        );
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": drawing, "type": "detail", "parent": 1,
                   "center": [300, 150], "radius": 12, "at": [100, 60]}),
        );
        let bend = shown_on(&doc, &drawing)["views"][0][3]["bend_lines"][0].clone();
        command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": drawing, "view": 1,
                   "type": "dimension",
                   "picks": [of_body(json!({"body": "F4.b0",
                     "bend": {"bend": bend["bend"], "piece": bend["piece"]}}))],
                   "at": [250, 200]}),
        );
        command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": drawing, "view": 1,
                   "type": "bend_table", "at": [100, 250]}),
        );
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": drawing, "view": 1,
                   "add_break": {"direction": "horizontal", "from": [180, 150], "to": [200, 150]}}),
        );
        drawings.push(drawing);
    }
    let same = |doc: &Document<MockKernel>, why: &str| -> Value {
        let (root, own) = (shown_on(doc, &drawings[0]), shown_on(doc, &drawings[1]));
        assert!(alike(&root, &own), "{why}:\n{root}\n{own}");
        root
    };
    let placed = same(&doc, "placed");
    let flat = |shown: &Value| shown["views"][0][3].clone();
    assert_eq!(flat(&placed)["occurrence"], "O1/O2", "{placed}");
    assert_eq!(
        flat(&placed)["bend_lines"].as_array().unwrap().len(),
        3,
        "{placed}"
    );
    // The dimension found its bend line, the table its bends.
    assert_eq!(placed["annotations"][0][5], false, "{placed}");
    assert!(
        !placed["annotations"][1][4].as_array().unwrap().is_empty(),
        "{placed}"
    );

    // Flip, of each view; the body's Seen From, of both at once.
    for on in [true, false] {
        for drawing in &drawings {
            command(
                &mut doc,
                json!({"cmd": "edit_drawing_view", "drawing": drawing, "view": 1, "flipped": on}),
            );
        }
        let flipped = same(&doc, "flipped");
        assert_eq!(flat(&flipped)["flipped"], on, "{flipped}");
    }
    command(
        &mut doc,
        json!({"cmd": "set_flat_pattern", "body": "F4.b0", "reference_side": "back"}),
    );
    let back = same(&doc, "seen from the back");
    assert_eq!(flat(&back)["seen_from"], "back", "{back}");

    // Frame moved in the assembly: nothing on the sheet changes.
    let moved = json!({"cmd": "set_occurrence_transform", "occurrence": "O1", "transform":
        {"translation": [-500, 80, 0], "rotation": {"axis": [0, 1, 0], "angle": 0.9}}});
    command(&mut doc, moved.clone());
    assert!(alike(&same(&doc, "moved"), &back));
    command(&mut doc, json!({"cmd": "undo"}));

    // A view oriented in the assembly, as those of a design file without
    // the choice, goes with the occurrence; oriented in the component its
    // detail keeps showing the same place of the blank.
    let follows = command(
        &mut doc,
        json!({"cmd": "add_drawing", "size": "A3", "name": "Follows"}),
    )["drawing"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!([
            {"cmd": "add_drawing_view", "drawing": follows, "type": "base", "frame": "assembly",
             "subject": {"type": "flat_pattern", "body": "F4.b0", "occurrence": "O1/O2"},
             "at": [210, 150], "scale": "1:2"},
            {"cmd": "add_drawing_view", "drawing": follows, "type": "detail", "parent": 1,
             "center": [300, 150], "radius": 12, "at": [100, 60]},
        ]),
    );
    // Where the blank lies on the sheet: its first bend line's start (its
    // box is no measure: the mock kernel's is wider for a turned blank).
    let bend_start = |shown: &Value| -> [f64; 2] {
        let start = &shown["views"][0][3]["bend_lines"][0]["line"][0];
        std::array::from_fn(|k| start[k].as_f64().unwrap())
    };
    // Where the detail's circle lies from there.
    let circle = |shown: &Value| -> [f64; 2] {
        let center = &shown["views"][1][4]["center"];
        std::array::from_fn(|k| center[k].as_f64().unwrap() - bend_start(shown)[k])
    };
    let apart = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let before = shown_on(&doc, &follows);
    command(&mut doc, moved);
    let after = shown_on(&doc, &follows);
    assert!(
        apart(bend_start(&before), bend_start(&after)) > 1.0,
        "{before}\n{after}"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": follows, "view": 1, "frame": "component"}),
    );
    let turned = shown_on(&doc, &follows);
    assert!(
        apart(circle(&before), circle(&turned)) < 1e-6,
        "{before}\n{turned}"
    );

    // An edit of the body: a shorter blank.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F4", "def": contour_roll(0.4)}),
    );
    let edited = same(&doc, "edited");
    assert!(
        !alike(&flat(&edited)["size"], &flat(&back)["size"]),
        "{edited}"
    );

    // Its pattern lost: the reason on both, and both back.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "scale", "bodies": ["F4.b0"],
               "point": {"type": "origin"}, "scale": {"type": "uniform", "factor": 2}}}),
    );
    let lost = same(&doc, "no longer sheet metal");
    let error = user_message(lost["views"][0][7].as_str().unwrap());
    assert!(error.contains("no longer sheet metal"), "{lost}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(alike(&same(&doc, "sheet metal again"), &edited));

    // Saved and opened again.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert!(alike(&same(&opened, "opened again"), &edited));
}
