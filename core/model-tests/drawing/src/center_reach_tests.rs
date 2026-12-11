// SPDX-License-Identifier: MIT
//! A center mark's and a centerline's ends and pattern set by hand
//! (mitcad#3466, GitHub #1169): a straight centerline between parallel
//! edges reaches further at its lower end alone, or at both with Link
//! Ends; a cross's arms each on their own; a pattern of its own, with a
//! color; refused where an end would pass its other end or its center;
//! kept through undo, redo, saving and opening, drawn so on the sheet and
//! in the SVG; what refers to the lines (a dimension, a click) finds them
//! as they are drawn; the drawing's settings give every one without its
//! own a pattern and a further reach.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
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

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// The first sheet as the `drawing` query draws it.
fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// Annotation `id`'s group as the sheet draws it.
fn group(doc: &Document<MockKernel>, id: u64) -> Value {
    let groups = sheet(doc)["groups"].clone();
    groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}"))
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}: {groups}"))
}

/// A group's lines: each one's two ends and its pen.
fn lines(group: &Value) -> Vec<([f64; 2], [f64; 2], String)> {
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i.get("line").is_some())
        .map(|i| {
            (
                point(&i["line"][0]),
                point(&i["line"][1]),
                i["pen"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// A centerline's two ends on the sheet (drawn in pieces, its pattern
/// fitted to it, mitcad#4238: its lowest and its highest point), the
/// lower first.
fn ends(doc: &Document<MockKernel>, id: u64) -> [[f64; 2]; 2] {
    let drawn = lines(&group(doc, id));
    assert!(!drawn.is_empty(), "{drawn:?}");
    let points: Vec<[f64; 2]> = drawn.iter().flat_map(|(a, b, _)| [*a, *b]).collect();
    let low = points.iter().copied().min_by(|p, q| p[1].total_cmp(&q[1]));
    let high = points.iter().copied().max_by(|p, q| p[1].total_cmp(&q[1]));
    [low.unwrap(), high.unwrap()]
}

/// A center mark's arm toward a direction of the sheet: its length, from
/// the centre where its level and its upright lines cross to its
/// farthest piece that way (its lines are drawn in pieces, mitcad#4238).
fn arm(doc: &Document<MockKernel>, id: u64, toward: [f64; 2]) -> f64 {
    let drawn = lines(&group(doc, id));
    let x = drawn
        .iter()
        .find(|(a, b, _)| near(a[0], b[0]))
        .map(|(a, _, _)| a[0])
        .unwrap_or_else(|| panic!("no upright line: {drawn:?}"));
    let y = drawn
        .iter()
        .find(|(a, b, _)| near(a[1], b[1]))
        .map(|(a, _, _)| a[1])
        .unwrap_or_else(|| panic!("no level line: {drawn:?}"));
    drawn
        .iter()
        .flat_map(|(a, b, _)| [*a, *b])
        .map(|p| (p[0] - x) * toward[0] + (p[1] - y) * toward[1])
        .fold(f64::NEG_INFINITY, f64::max)
}

fn edit(doc: &mut Document<MockKernel>, id: u64, fields: Value) -> Value {
    let mut c = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id});
    for (k, v) in fields.as_object().unwrap() {
        c[k] = v.clone();
    }
    command(doc, c)
}

/// A block 40 x 30 x 20 (F2.b0) with a circle of 5 mm radius on its top at
/// (20, 15); a drawing with its front view at 1:1 at [100, 120] (view 1:
/// the block's x 0..40 and z 0..20 on the sheet's 80..120 and 110..130)
/// and the top view above it (view 2); a center mark on the circle (1) and
/// a centerline between the front's upright sides (2), halfway between
/// them at x 100 from 2.5 mm below the block to 2.5 mm above it. Returns
/// the block's edges by name: the sides first, then the circle.
fn plate() -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() >= 3, "{names:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        for (name, x) in [(&names[0], 0.0), (&names[1], 40.0)] {
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [x, 0.0, 0.0],
                    end: [x, 0.0, 20.0],
                },
            );
        }
        curves.insert(
            names[2].clone(),
            CurveGeometry::Circle {
                center: [20.0, 15.0, 20.0],
                normal: [0.0, 0.0, 1.0],
                radius: 5.0,
                start: [25.0, 15.0, 20.0],
                end: [25.0, 15.0, 20.0],
            },
        );
    }
    doc.kernel().drawn_curves.borrow_mut().push(
        (0..=32)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 32.0;
                [20.0 + 5.0 * a.cos(), 15.0 + 5.0 * a.sin(), 20.0]
            })
            .collect(),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    let pick = |edge: &str| json!({"body": "F2.b0", "edge": edge});
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "center_mark",
               "picks": [pick(&names[2])]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "centerline",
               "picks": [pick(&names[0]), pick(&names[1])]}),
    );
    for id in 1..=2 {
        let a = annotation(&doc, id);
        assert_eq!(a["broken"], false, "{a}");
        assert!(a.get("reach").is_none(), "{a}");
        assert!(a.get("pattern").is_none(), "{a}");
    }
    (doc, names)
}

#[test]
fn a_centerline_reaches_further_at_its_lower_end_alone_or_at_both_linked() {
    let (mut doc, _) = plate();
    // As always: 2.5 mm beyond the block's bottom and top, long dash
    // dotted.
    let [low, high] = ends(&doc, 2);
    assert!(near(low[0], 100.0) && near(low[1], 107.5), "{low:?}");
    assert!(near(high[0], 100.0) && near(high[1], 132.5), "{high:?}");
    assert!(
        lines(&group(&doc, 2))
            .iter()
            .all(|(_, _, pen)| pen == "chain")
    );

    // The lower end alone, 4 mm further down: the upper one stays.
    edit(&mut doc, 2, json!({"reach": {"start": 4}}));
    assert_eq!(undo_label(&doc), "Edit centreline 2 of Drawing1");
    assert_eq!(annotation(&doc, 2)["reach"], json!({"start": 4.0}));
    let [low, high] = ends(&doc, 2);
    assert!(near(low[1], 103.5), "{low:?}");
    assert!(near(high[1], 132.5), "{high:?}");

    // Link Ends: an edit of the upper end moves the lower one by as much.
    edit(&mut doc, 2, json!({"reach": {"linked": true, "end": 2}}));
    assert_eq!(
        annotation(&doc, 2)["reach"],
        json!({"start": 6.0, "end": 2.0, "linked": true})
    );
    let [low, high] = ends(&doc, 2);
    assert!(near(low[1], 101.5), "{low:?}");
    assert!(near(high[1], 134.5), "{high:?}");
    // Shorter at the top, linked: the bottom shortens by as much.
    edit(&mut doc, 2, json!({"reach": {"end": -1}}));
    let [low, high] = ends(&doc, 2);
    assert!(near(low[1], 104.5), "{low:?}");
    assert!(near(high[1], 131.5), "{high:?}");

    // Undone and redone.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(near(ends(&doc, 2)[1][1], 134.5));
    command(&mut doc, json!({"cmd": "redo"}));
    assert!(near(ends(&doc, 2)[1][1], 131.5));

    // Past its other end: refused in words, nothing changed.
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 2,
               "reach": {"linked": false, "start": -40}}),
    );
    assert!(why.contains("past one another"), "{why}");
    assert!(near(ends(&doc, 2)[0][1], 104.5));

    // Back where it always ended: Link Ends off, nothing written.
    edit(&mut doc, 2, json!({"reach": null}));
    assert!(annotation(&doc, 2).get("reach").is_none());
    let [low, high] = ends(&doc, 2);
    assert!(near(low[1], 107.5) && near(high[1], 132.5));
}

#[test]
fn a_center_marks_arms_reach_each_on_their_own_or_in_pairs() {
    let (mut doc, _) = plate();
    // A 5 mm circle: each arm 7.5 mm from the center.
    for toward in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
        assert!(near(arm(&doc, 1, toward), 7.5), "{toward:?}");
    }
    edit(&mut doc, 1, json!({"reach": {"right": 3}}));
    assert!(near(arm(&doc, 1, [1.0, 0.0]), 10.5));
    assert!(near(arm(&doc, 1, [-1.0, 0.0]), 7.5));
    assert!(near(arm(&doc, 1, [0.0, 1.0]), 7.5));
    // The upright pair, linked: the bottom arm follows the top one.
    edit(&mut doc, 1, json!({"reach": {"linked": true, "top": -2}}));
    assert!(near(arm(&doc, 1, [0.0, 1.0]), 5.5));
    assert!(near(arm(&doc, 1, [0.0, -1.0]), 5.5));
    assert!(near(arm(&doc, 1, [1.0, 0.0]), 10.5));
    // An arm shortened past the center: refused in words.
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "reach": {"left": -8}}),
    );
    assert!(why.contains("past its center"), "{why}");
    assert!(near(arm(&doc, 1, [-1.0, 0.0]), 7.5));
    // Undone: the upright pair as it was.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(near(arm(&doc, 1, [0.0, 1.0]), 7.5));
    assert!(near(arm(&doc, 1, [0.0, -1.0]), 7.5));
}

#[test]
fn ends_and_a_pattern_are_a_center_lines_alone() {
    let (mut doc, names) = plate();
    let pick = |edge: &str| json!({"body": "F2.b0", "edge": edge});
    let dimension = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "horizontal", "picks": [pick(&names[0]), pick(&names[1])],
               "at": [100, 100]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": dimension,
               "reach": {"start": 2}}),
    );
    assert!(why.contains("only a center mark or a centerline"), "{why}");
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": dimension,
               "pattern": "dashed"}),
    );
    assert!(why.contains("drawn from its picks"), "{why}");
}

#[test]
fn a_center_lines_pattern_and_color_are_kept_and_exported() {
    let (mut doc, _) = plate();
    edit(
        &mut doc,
        2,
        json!({"reach": {"start": 4}, "pattern": "phantom", "color": "red"}),
    );
    let drawn = group(&doc, 2);
    assert_eq!(drawn["color"], "#ff0000", "{drawn}");
    assert!(
        lines(&drawn).iter().all(|(_, _, pen)| pen == "phantom"),
        "{drawn}"
    );
    // A small circle's cross takes the pattern too.
    edit(&mut doc, 1, json!({"pattern": "dashed"}));
    assert!(
        lines(&group(&doc, 1))
            .iter()
            .all(|(_, _, pen)| pen == "hidden")
    );
    // Auto: as always.
    edit(&mut doc, 1, json!({"pattern": null}));
    assert!(
        lines(&group(&doc, 1))
            .iter()
            .all(|(_, _, pen)| pen == "chain")
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(
        lines(&group(&doc, 1))
            .iter()
            .all(|(_, _, pen)| pen == "hidden")
    );
    command(&mut doc, json!({"cmd": "redo"}));

    // Saved and opened again: the ends and the pattern kept, drawn so.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"][0];
    assert_eq!(stored["reach"], json!({"start": 4.0}), "{stored}");
    assert_eq!(stored["pattern"], "phantom", "{stored}");
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(annotation(&loaded, 2)["pattern"], "phantom");

    // The SVG draws it so: red, long dash double dotted (six dashes and
    // gaps).
    let dir = own_folder("center-reach");
    let path = dir.join("Drawing1.svg").to_string_lossy().into_owned();
    command(
        &mut doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path}),
    );
    let svg = std::fs::read_to_string(&path).unwrap();
    let start = svg.find(r#"id="A2">"#).expect("the centerline's group");
    let end = svg[start..].find("</g>").unwrap() + start;
    let own = &svg[start..end];
    assert!(own.contains(r##"stroke="#ff0000""##), "{own}");
    let dashes = own
        .split(r#"stroke-dasharray=""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| panic!("no dashes: {own}"));
    assert_eq!(dashes.split_whitespace().count(), 6, "{own}");
    std::fs::remove_dir_all(&dir).ok();
}

/// A fresh folder of a test's own beside the test program in the build
/// tree, not in the system's temporary folder.
fn own_folder(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn what_refers_to_a_center_line_finds_it_as_drawn() {
    let (mut doc, names) = plate();
    edit(&mut doc, 2, json!({"reach": {"start": 3}}));
    // Its middle 1.5 mm below the side's: a vertical dimension between the
    // centerline's line and the side measures it.
    let mut line = json!({"body": "F2.b0", "edge": names[0]});
    line["drawn"] = json!({"kind": "centerline", "centerline": 2});
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "vertical", "picks": [line, {"body": "F2.b0", "edge": names[0]}],
               "at": [60, 120]}),
    );
    let id = added["annotation"].as_u64().unwrap();
    assert_eq!(annotation(&doc, id)["label"], "1.5");
    // Its ends moved: the dimension follows.
    edit(&mut doc, 2, json!({"reach": {"start": 0, "end": 4}}));
    assert_eq!(annotation(&doc, id)["label"], "2");
    // A straight edge's click (an angle's: the pick that takes the center
    // lines a view draws as lines, mitcad#1693) on the line where it now
    // reaches, 7 mm past where it used to end, picks it.
    edit(&mut doc, 2, json!({"reach": {"start": 10, "end": 0}}));
    let click = json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                       "at": [100, 100.5], "type": "angle"});
    let hit = query(&doc, click.clone());
    let mut listed = click.clone();
    listed["choices"] = json!(true);
    assert_eq!(
        hit["pick"]["drawn"]["kind"],
        "centerline",
        "{hit}; within reach: {}; the centerline drawn: {}",
        query(&doc, listed.clone()),
        group(&doc, 2)
    );
    // Where it ended before: nothing there to pick once it is shortened
    // again.
    edit(&mut doc, 2, json!({"reach": {"start": 0}}));
    let missed = query(&doc, click);
    assert!(
        missed["pick"].is_null(),
        "{missed}; within reach: {}",
        query(&doc, listed)
    );
    // A center mark's arm reached further: a horizontal dimension between
    // its left and right arms measures their middles' distance, 3.75 and
    // 5.25 mm from the center.
    edit(&mut doc, 1, json!({"reach": {"right": 3}}));
    let mut right = json!({"body": "F2.b0", "edge": names[2]});
    right["drawn"] = json!({"kind": "center_mark", "arm": "right"});
    let mut left = json!({"body": "F2.b0", "edge": names[2]});
    left["drawn"] = json!({"kind": "center_mark", "arm": "left"});
    let arms = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "linear",
               "along": "horizontal", "picks": [left, right]}),
    );
    let arms = arms["annotation"].as_u64().unwrap();
    assert_eq!(annotation(&doc, arms)["label"], "9");
}

#[test]
fn a_dimension_dragged_is_previewed_where_it_goes() {
    let (mut doc, names) = plate();
    let pick = |edge: &str| json!({"body": "F2.b0", "edge": edge});
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "horizontal", "picks": [pick(&names[0]), pick(&names[1])],
               "at": [100, 100]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let before = group(&doc, id);
    // Dragged 7 mm down, free: the dimension itself laid out there, its
    // group as the sheet will draw it and its box.
    let moved = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                       "move": [0, -7]});
    let snap = query(
        &doc,
        json!({"query": "drawing_snap", "command": moved, "free": true}),
    );
    let preview = &snap["preview"];
    assert_eq!(preview["group"]["id"], format!("A{id}"), "{snap}");
    assert!(preview["box"].is_array(), "{snap}");
    assert_ne!(preview["group"], before, "{snap}");
    // Dropped there: the sheet draws what the preview showed.
    command(&mut doc, moved);
    assert_eq!(group(&doc, id)["items"], preview["group"]["items"]);
}

#[test]
fn the_drawing_settings_give_center_lines_without_their_own_a_pattern_and_reach() {
    let (mut doc, _) = plate();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "center_pattern": "dashed",
               "center_reach": 1}),
    );
    assert_eq!(undo_label(&doc), "Edit Drawing1");
    let drawing = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    assert_eq!(drawing["center_pattern"], "dashed");
    assert_eq!(drawing["center_reach"], 1.0);
    assert!(
        lines(&group(&doc, 2))
            .iter()
            .all(|(_, _, pen)| pen == "hidden")
    );
    let [low, high] = ends(&doc, 2);
    assert!(
        near(low[1], 106.5) && near(high[1], 133.5),
        "{low:?} {high:?}"
    );
    // Its own wins; the drawing's reach adds to its own.
    edit(
        &mut doc,
        2,
        json!({"pattern": "phantom", "reach": {"start": 2}}),
    );
    assert!(
        lines(&group(&doc, 2))
            .iter()
            .all(|(_, _, pen)| pen == "phantom")
    );
    assert!(near(ends(&doc, 2)[0][1], 104.5));
    // The automatic center marks and the other annotations stay as they
    // were; the defaults back: as before.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "center_pattern": null,
               "center_reach": null}),
    );
    let drawing = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    assert!(drawing["center_pattern"].is_null());
    assert!(drawing["center_reach"].is_null());
    assert!(near(ends(&doc, 2)[0][1], 105.5));
    // Out of range: refused.
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "center_reach": 500}),
    );
    assert!(why.contains("at most"), "{why}");
}
