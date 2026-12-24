// SPDX-License-Identifier: MIT
//! Sketch Mode on the Model tab (mitcad#5926) through the JSON commands:
//! Sketch Dimension (`sketch_dimension` on `drafting_command_line`) sets a
//! line's length as an annotational dimensional constraint where its label
//! was clicked; the line moved with Move keeps it, its value edited
//! changes the line; one undo step each, redone, saved and opened again.
//! Shown on a sheet at 1:2 by a model space view of a window (Plot to
//! Sheet's `drafting_add_viewport`) and at 2:1 by a model space view
//! (`add_drawing_view`), the 40 mm line is 20 mm and 80 mm on the paper,
//! and each view draws its dimension once, in the annotational
//! constraints' tile, without the constraints' marks; an edited value is
//! shown by both. An expression stays the label's text at both scales.
//! The exported PDF, read back, draws the line 20 mm and 80 mm long, its
//! value once in each view, and nothing of a geometric constraint on it
//! (mitcad#6203).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::SpaceId;
use mitcad_model::drafting::constraint::marks::dimension_entity;
use mitcad_model::drafting::entity::EntityKind;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn line_input(doc: &mut Document<MockKernel>, input: Value) -> Value {
    let r = command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
    );
    // A `message` while the command still runs is a refused input; the
    // command that ended with this input leaves its note there instead
    // (the degrees of freedom left by a constraint).
    assert!(r["error"].is_null(), "{input}: {r}");
    assert!(
        r.get("ended").is_some() || r.get("message").is_none(),
        "{input}: {r}"
    );
    r
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    line_input(doc, json!({"input": "text", "text": text}))
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A line's ends, by its handle.
fn line(doc: &Document<MockKernel>, handle: &Value) -> ([f64; 2], [f64; 2]) {
    let r = query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    );
    let e = r["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["handle"] == *handle)
        .unwrap_or_else(|| panic!("no {handle} in {r}"))
        .clone();
    let p = |v: &Value| [number(&v[0]), number(&v[1])];
    (p(&e["start"]), p(&e["end"]))
}

fn length((a, b): ([f64; 2], [f64; 2])) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The drawing's one dimensional constraint, as listed.
fn dimensional(doc: &Document<MockKernel>) -> Value {
    let r = query(
        doc,
        json!({"query": "drafting_constraints", "drawing": "D1"}),
    );
    let listed: Vec<Value> = r["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c.get("dimensional").is_some())
        .cloned()
        .collect();
    assert_eq!(listed.len(), 1, "{r}");
    listed[0].clone()
}

/// A design with drawing D1 (A3) and a 30 mm line in its model space; the
/// line's handle.
fn drawing() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [30, 0]}
        ]}),
    );
    let a = r["handles"][0].clone();
    (doc, a)
}

/// Sketch Dimension on the line: picked, its label clicked above it, the
/// value typed.
fn dimension_line(doc: &mut Document<MockKernel>, a: &Value, value: &str) {
    typed(doc, "sketch_dimension");
    line_input(doc, json!({"input": "pick", "handle": a, "at": [15, 0]}));
    line_input(doc, json!({"input": "point", "at": [15, 8]}));
    let r = typed(doc, value);
    assert_eq!(r["ended"], "finished", "{r}");
}

/// The view of a model space view of sheet 0: its scale on the paper, the
/// annotational constraints' tiles' entities, and whether it has the
/// constraints' marks.
fn shown(doc: &Document<MockKernel>, view: &Value) -> (f64, u64, bool) {
    let r = query(
        doc,
        json!({"query": "drafting_view", "drawing": "D1", "sheet": 0, "view": view,
               "pixel": 0.1}),
    );
    let drawn: u64 = r["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| {
            t["token"]
                .as_str()
                .is_some_and(|t| t.starts_with("constraints-"))
        })
        .map(|t| t["entities"].as_u64().unwrap())
        .sum();
    (
        number(&r["viewport"]["scale"]),
        drawn,
        r.get("constraints").is_some(),
    )
}

/// The window -10,-10 to 50,20 of the model space on sheet 0 by both ways
/// of placing it: Plot to Sheet's at 1:2 about 100,100 and a model space
/// view at 2:1 about 250,150; the two views.
fn shown_at_both_scales(doc: &mut Document<MockKernel>) -> (Value, Value) {
    // Plot to Sheet's path: a window at 1:2.
    let half = command(
        doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[-10, -10], [50, 20]], "place": [100, 100], "scale": 0.5}),
    )["view"]
        .clone();
    // A model space view of the drawing at 2:1.
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "model_space",
                           "window": {"min": [-10.0, -10.0], "max": [50.0, 20.0]},
                           "scale": 2.0},
               "at": [250, 150]}),
    );
    // The sheet's model space views by id.
    let views: Vec<Value> = doc.find_drawing("D1").unwrap().sheets[0]
        .views
        .iter()
        .filter(|v| v.subject.as_ref().and_then(|s| s.model_space()).is_some())
        .map(|v| json!(v.id))
        .collect();
    assert_eq!(views.len(), 2, "{views:?}");
    let double = views.iter().find(|v| **v != half).unwrap().clone();
    (half, double)
}

#[test]
fn a_length_set_in_sketch_mode_is_kept_through_a_move_undo_and_a_reopen() {
    let (mut doc, a) = drawing();
    dimension_line(&mut doc, &a, "40");
    assert!(near(length(line(&doc, &a)), 40.0));
    let c = dimensional(&doc);
    assert_eq!(c["kind"], "aligned", "{c}");
    assert_eq!(c["dimensional"]["form"], "annotational", "{c}");
    assert_eq!(c["dimensional"]["expression"], "40", "{c}");
    assert_eq!(c["dimensional"]["text_at"], json!([15.0, 8.0]), "{c}");

    // One undo step, redone.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(near(length(line(&doc, &a)), 30.0));
    command(&mut doc, json!({"cmd": "redo"}));
    assert!(near(length(line(&doc, &a)), 40.0));
    assert_eq!(dimensional(&doc)["dimensional"]["form"], "annotational");

    // Moved in Drafting: the length stays.
    let (s0, e0) = line(&doc, &a);
    typed(&mut doc, "move");
    line_input(&mut doc, json!({"input": "selection", "handles": [a]}));
    typed(&mut doc, "0,0");
    let r = typed(&mut doc, "5,20");
    assert_eq!(r["ended"], "finished", "{r}");
    let (s, e) = line(&doc, &a);
    assert!(
        near(s[0], s0[0] + 5.0) && near(s[1], s0[1] + 20.0) && near(e[1], e0[1] + 20.0),
        "{s0:?} {e0:?} moved to {s:?} {e:?}"
    );
    assert!(near(length((s, e)), 40.0));

    // Its value edited again: the line follows.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_constraint", "drawing": "D1", "constraint": "d1",
               "expression": "45"}),
    );
    assert!(near(length(line(&doc, &a)), 45.0));

    // Saved and opened again: the same constraint, the same line.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(dimensional(&loaded), dimensional(&doc));
    assert!(near(length(line(&loaded, &a)), 45.0));
}

#[test]
fn a_sketch_mode_length_prints_once_in_each_model_space_view_at_its_scale() {
    let (mut doc, a) = drawing();
    dimension_line(&mut doc, &a, "40");
    let (half, double) = shown_at_both_scales(&mut doc);

    // The line is 20 mm and 80 mm on the paper; each view draws the one
    // dimension, and no constraint mark.
    let (scale, drawn, marks) = shown(&doc, &half);
    assert!(near(40.0 * scale, 20.0), "{scale}");
    assert_eq!(drawn, 1);
    assert!(!marks);
    let (scale, drawn, marks) = shown(&doc, &double);
    assert!(near(40.0 * scale, 80.0), "{scale}");
    assert_eq!(drawn, 1);
    assert!(!marks);
    // The dimension measures the line's true length, at any scale.
    let d = doc
        .find_drawing("D1")
        .unwrap()
        .drafting
        .get()
        .unwrap()
        .clone();
    let c = d.constraints.iter().next().unwrap().clone();
    let EntityKind::Dimension(dim) = dimension_entity(&d, &SpaceId::Model, &c).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(dim.text, "d1=<>");
    let p13 = dim.p13.unwrap();
    let p14 = dim.p14.unwrap();
    assert!(near((p14[0] - p13[0]).hypot(p14[1] - p13[1]), 40.0));

    // A formula: the line 12 mm, the label keeps the formula, both views
    // show the change.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_constraint", "drawing": "D1", "constraint": "d1",
               "expression": "2*6"}),
    );
    assert!(near(length(line(&doc, &a)), 12.0));
    let d = doc
        .find_drawing("D1")
        .unwrap()
        .drafting
        .get()
        .unwrap()
        .clone();
    let c = d.constraints.iter().next().unwrap().clone();
    let EntityKind::Dimension(dim) = dimension_entity(&d, &SpaceId::Model, &c).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(dim.text, "d1=2*6");
    assert_eq!(shown(&doc, &half).1, 1);
    assert_eq!(shown(&doc, &double).1, 1);
}

/// What a sheet's exported PDF draws of its model space views: each view's
/// content, the part clipped to its frame, in the order it is written. The
/// page's units are checked to be millimeters of the paper.
fn exported_views(doc: &mut Document<MockKernel>) -> Vec<String> {
    let dir = mitcad_model::testing::unique_temp_dir("sketch-mode-pdf");
    let path = dir.join("sheet.pdf");
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
    );
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = String::from_utf8_lossy(&bytes);
    let units: Vec<&str> = text.lines().filter(|l| l.ends_with(" cm")).collect();
    assert_eq!(units.len(), 1, "{units:?}");
    let scale: f64 = units[0].split(' ').next().unwrap().parse().unwrap();
    assert!((scale * 25.4 / 72.0 - 1.0).abs() < 1e-3, "{units:?}");

    let mut views = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if !line.ends_with(" re W n") {
            continue;
        }
        // To the end of the graphics state the clip is set in.
        let mut depth = 1;
        let mut view = String::new();
        for line in lines.by_ref() {
            match line {
                "Q" => depth -= 1,
                l if l == "q" || l.starts_with("q ") => depth += 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            view.push_str(line);
            view.push('\n');
        }
        views.push(view);
    }
    views
}

/// The straight strokes of two points a view's PDF content draws.
fn strokes(view: &str) -> Vec<([f64; 2], [f64; 2])> {
    let point = |line: &str, operator: &str| -> Option<[f64; 2]> {
        let mut words = line.split(' ');
        let p = [words.next()?.parse().ok()?, words.next()?.parse().ok()?];
        (words.next() == Some(operator) && words.next().is_none()).then_some(p)
    };
    let lines: Vec<&str> = view.lines().collect();
    lines
        .windows(3)
        .filter(|w| w[2] == "S")
        .filter_map(|w| Some((point(w[0], "m")?, point(w[1], "l")?)))
        .collect()
}

/// The texts a view's PDF content shows, joined.
fn texts(view: &str) -> String {
    view.lines()
        .filter(|l| l.starts_with("BT "))
        .flat_map(|l| l.split(") Tj").filter_map(|part| part.split_once('(')))
        .map(|(_, shown)| shown)
        .collect()
}

#[test]
fn the_exported_pdf_draws_the_line_at_each_scale_with_its_value_once() {
    let (mut doc, a) = drawing();
    typed(&mut doc, "geometric_constraint");
    typed(&mut doc, "horizontal");
    let r = line_input(
        &mut doc,
        json!({"input": "pick", "handle": a, "at": [15, 0]}),
    );
    assert_eq!(r["ended"], "finished", "{r}");
    dimension_line(&mut doc, &a, "40");
    shown_at_both_scales(&mut doc);
    // The Model tab shows the constraint's symbol; the sheet must not.
    let model = query(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1", "window": [[-10, -10], [50, 20]],
               "pixel": 0.1}),
    );
    let symbols = model["constraints"]["symbols"].as_array().unwrap();
    assert_eq!(symbols.len(), 1, "{model}");
    assert_eq!(symbols[0]["kind"], "horizontal", "{model}");

    let views = exported_views(&mut doc);
    assert_eq!(views.len(), 2, "{views:?}");
    let (start, end) = line(&doc, &a);
    assert!(near(length((start, end)), 40.0));
    for (view, scale, place, long) in [
        (&views[0], 0.5, [100.0, 100.0], 20.0),
        (&views[1], 2.0, [250.0, 150.0], 80.0),
    ] {
        // The window's middle, 20,5, lies at the view's place.
        let on_paper = |p: [f64; 2]| {
            [
                place[0] + (p[0] - 20.0) * scale,
                place[1] + (p[1] - 5.0) * scale,
            ]
        };
        let (from, to) = (on_paper(start), on_paper(end));
        let at = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 0.01;
        let drawn: Vec<_> = strokes(view)
            .into_iter()
            .filter(|(p, q)| (at(*p, from) && at(*q, to)) || (at(*p, to) && at(*q, from)))
            .collect();
        assert_eq!(drawn.len(), 1, "from {from:?} to {to:?} in {view}");
        assert!((length(drawn[0]) - long).abs() < 0.01, "{drawn:?}");
        // The dimension's text, the true length, and no other text.
        assert_eq!(texts(view), "d1=40", "{view}");
    }

    // Without the geometric constraint the views are drawn the same: they
    // drew nothing of it.
    let listed = query(
        &doc,
        json!({"query": "drafting_constraints", "drawing": "D1"}),
    );
    let horizontal = listed["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "horizontal")
        .unwrap_or_else(|| panic!("{listed}"))["handle"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "drafting_delete_constraints", "drawing": "D1",
               "constraints": [horizontal]}),
    );
    assert_eq!(exported_views(&mut doc), views);
}

#[test]
fn a_dimensional_constraint_of_dcon_stays_dynamic() {
    let (mut doc, a) = drawing();
    typed(&mut doc, "dcon");
    typed(&mut doc, "aligned");
    typed(&mut doc, "object");
    line_input(
        &mut doc,
        json!({"input": "pick", "handle": a, "at": [15, 0]}),
    );
    typed(&mut doc, "40");
    let c = dimensional(&doc);
    assert!(c["dimensional"].get("form").is_none(), "{c}");
}
