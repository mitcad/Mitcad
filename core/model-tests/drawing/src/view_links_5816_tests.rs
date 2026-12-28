// SPDX-License-Identifier: MIT
//! Drafted symbols and plans placed, pointed at and held against design
//! views on a sheet (mitcad#5816), through the commands:
//!
//! - a model space view placed by a point of its drafting (`anchor`): an
//!   off-centre point of a block reference lands on a design view's pick
//!   at two scales, and the view can be moved freely afterwards;
//! - a linked leader from a block reference's point in a model space view
//!   to an arrowhead on a design view's edge: both ends follow their views
//!   in the `drawing` query's groups and in the exported sheet, without
//!   text too;
//! - offsets from a plan (a model space view at 1:10) to a component's
//!   view: 1000 mm of the plan is 100 mm on paper; two offsets hold the
//!   view in both directions; edited, the plan moved and its scale
//!   changed, the view follows with its other offset kept; undo, redo,
//!   saving and opening keep it; the reverse (a plan held to the
//!   component's view) and an offset to the sheet; a view kept in line
//!   with its parent and a second offset along one axis are refused in
//!   words (a circle of offsets: the model's `view_link_5816_tests`); a
//!   removed view leaves its offset lost,
//!   nothing moved; a dimension between views moves nothing;
//! - an offset's distance as its space writes it and a typed one as it
//!   reads it (mitcad#6174, `drawing_link_distance`): a plan's in feet and
//!   inches, a design view's in the design's unit and Length Display, the
//!   sheet's in its paper unit.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::drawing::trim_number;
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

fn point(v: &Value) -> [f64; 2] {
    [
        v[0].as_f64().unwrap_or_else(|| panic!("{v}")),
        v[1].as_f64().unwrap_or_else(|| panic!("{v}")),
    ]
}

#[track_caller]
fn near(a: [f64; 2], b: [f64; 2]) {
    assert!(
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6,
        "{a:?} is not {b:?}"
    );
}

fn view_place(doc: &Document<MockKernel>, id: u32) -> [f64; 2] {
    let drawing = doc.find_drawing("D1").unwrap();
    drawing
        .find_view(id)
        .map(|(_, v)| v.place)
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The sheet's links as `drawing_links` lists them.
fn links(doc: &Document<MockKernel>) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drawing_links", "drawing": "D1", "sheet": 0}),
    )["links"]
        .as_array()
        .unwrap()
        .clone()
}

fn link(doc: &Document<MockKernel>, id: u64) -> Value {
    links(doc)
        .into_iter()
        .find(|l| l["id"] == id)
        .unwrap_or_else(|| panic!("no link {id}"))
}

/// A link's two points on the sheet.
#[track_caller]
fn ends(doc: &Document<MockKernel>, id: u64) -> ([f64; 2], [f64; 2]) {
    let l = link(doc, id);
    (point(&l["ends"][0]), point(&l["ends"][1]))
}

/// The first sheet as the `drawing` query draws it.
fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

/// A linked leader's group: its line's two ends and its arrowhead's tip.
#[track_caller]
fn leader(doc: &Document<MockKernel>, id: u64) -> ([f64; 2], [f64; 2], [f64; 2]) {
    let groups = sheet(doc)["groups"].clone();
    let group = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("L{id}"))
        .cloned()
        .unwrap_or_else(|| panic!("no group of link {id}"));
    let items = group["items"].as_array().unwrap();
    let line = items
        .iter()
        .find_map(|i| i["line"].as_array().cloned())
        .unwrap();
    let tip = items
        .iter()
        .find_map(|i| i["fill"].as_array().cloned())
        .unwrap();
    (point(&line[0]), point(&line[1]), point(&tip[0]))
}

/// The edge names of the block: two vertical edges at x 0 and x 40.
type Edges = [String; 2];

/// A kernel storing the same geometry as `doc`'s, to open its saved
/// design on (a fresh mock kernel knows no edge's curve).
fn same_geometry(doc: &Document<MockKernel>) -> MockKernel {
    let kernel = MockKernel::default();
    kernel.lists_geometry.set(true);
    *kernel.edge_curves.borrow_mut() = doc.kernel().edge_curves.borrow().clone();
    *kernel.drawn_curves.borrow_mut() = doc.kernel().drawn_curves.borrow().clone();
    kernel
}

/// A block 40 x 30 x 20 (F2.b0, the "fitting") with two vertical edges at
/// x 0 and x 40; a drawing with its front view at 1:2 (view 1) and the
/// view above it (view 2, kept in line with view 1 along x). In the
/// drafting's model space a symbol, block "Valve" (two lines from its base
/// point: 20 along x, then 10 up), referenced at (500, 300): its connection
/// point, the first line's end, lies at (520, 300), off the reference's
/// middle; and a plan, a rectangle 2000 by 1000 from (0, 0).
fn layout() -> (Document<MockKernel>, Edges, String) {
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
    assert!(names.len() >= 2, "{names:?}");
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
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:2"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    let symbol = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [20, 0]},
            {"type": "LINE", "start": [20, 0], "end": [20, 10]}
        ]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_define_block", "drawing": "D1", "name": "Valve",
               "base": [0, 0], "handles": symbol["handles"], "originals": "delete"}),
    );
    let insert = command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "Valve",
               "at": [500, 300]}),
    )["handle"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [2000, 0]},
            {"type": "LINE", "start": [2000, 0], "end": [2000, 1000]},
            {"type": "LINE", "start": [2000, 1000], "end": [0, 1000]},
            {"type": "LINE", "start": [0, 1000], "end": [0, 0]}
        ]}),
    );
    (doc, [names[0].clone(), names[1].clone()], insert)
}

/// The pick of an edge's lower end on the front view.
fn foot(edges: &Edges, k: usize) -> Value {
    json!({"body": "F2.b0", "edge": edges[k], "point": "start"})
}

/// Where a design view's pick lies on the sheet: a leader's first point,
/// the leader taken away again.
fn pick_point(doc: &mut Document<MockKernel>, view: u32, pick: &Value) -> [f64; 2] {
    let made = command(
        doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "leader",
               "first": {"view": view, "pick": pick}, "second": {"at": [10, 10]}}),
    );
    let at = point(&made["entry"]["ends"][0]);
    command(
        doc,
        json!({"cmd": "delete_drawing_link", "drawing": "D1", "link": made["link"]}),
    );
    at
}

/// A model space view of the symbol (window round it) at `scale`, placed by
/// its connection point on `at`; its view id.
fn symbol_view(doc: &mut Document<MockKernel>, scale: f64, at: [f64; 2]) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[470, 280], [560, 330]], "scale": scale,
               "anchor": {"model": [520, 300], "at": at}}),
    );
    added["view"].as_u64().unwrap()
}

#[test]
fn a_symbol_s_point_lands_on_a_design_view_s_point_at_two_scales() {
    let (mut doc, edges, insert) = layout();
    let target = pick_point(&mut doc, 1, &foot(&edges, 1));
    // What a click there picks is that point too.
    let picked = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "sheet": 0, "view": 1, "at": target}),
    );
    near(point(&picked["at"]), target);
    for scale in [0.5, 2.0] {
        let view = symbol_view(&mut doc, scale, target);
        // The connection point of the block reference is where the view
        // puts it, though its view's middle lies elsewhere.
        let snapped = query(
            &doc,
            json!({"query": "drafting_viewport_snap", "drawing": "D1", "view": view, "at": target}),
        );
        assert_eq!(snapped["entity"], insert.as_str(), "{snapped}");
        near(point(&snapped["point"]), [520.0, 300.0]);
        near(point(&snapped["at"]), target);
        let middle = view_place(&doc, u32::try_from(view).unwrap());
        assert!(
            (middle[0] - target[0]).hypot(middle[1] - target[1]) > 1.0,
            "the view's middle is off the point"
        );
        // A snap alone places once: the view moves freely afterwards.
        command(
            &mut doc,
            json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": view,
                   "place": [300, 200]}),
        );
        near(
            view_place(&doc, u32::try_from(view).unwrap()),
            [300.0, 200.0],
        );
        // And edited by its point again.
        command(
            &mut doc,
            json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": view,
                   "anchor": {"model": [520, 300], "at": target}}),
        );
        let again = query(
            &doc,
            json!({"query": "drafting_viewport_snap", "drawing": "D1", "view": view, "at": target}),
        );
        near(point(&again["at"]), target);
    }
    // Placed by its middle and by a point at once is refused in words.
    let error = refused(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[470, 280], [560, 330]], "scale": 1, "place": [10, 10],
               "anchor": {"model": [520, 300], "at": target}}),
    );
    assert!(error.contains("not by both"), "{error}");
}

#[test]
fn a_linked_leader_follows_the_fitting_s_view_and_the_symbol_s_view() {
    let (mut doc, edges, _) = layout();
    let symbol = symbol_view(&mut doc, 1.0, [300.0, 200.0]);
    let made = command(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "leader",
               "first": {"view": 1, "pick": {"body": "F2.b0", "edge": edges[0]}},
               "second": {"view": symbol, "at": [300.5, 200.4]}, "text": "V1"}),
    );
    assert_eq!(undo_label(&doc), "Add Linked Leader");
    let id = made["link"].as_u64().unwrap();
    let (tip, tail) = ends(&doc, id);
    // The second end took the symbol's connection point.
    near(tail, [300.0, 200.0]);
    let (from, _, arrow) = leader(&doc, id);
    near(from, tail);
    near(arrow, tip);
    // The fitting's view moved: the arrowhead with it, the other end stays.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [15, -5]}),
    );
    let (from, _, arrow) = leader(&doc, id);
    near(arrow, [tip[0] + 15.0, tip[1] - 5.0]);
    near(from, tail);
    // The symbol's view moved: the other end with it.
    let was = view_place(&doc, u32::try_from(symbol).unwrap());
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": symbol,
               "place": [was[0] - 40.0, was[1] + 30.0]}),
    );
    let (from, _, arrow) = leader(&doc, id);
    near(from, [tail[0] - 40.0, tail[1] + 30.0]);
    near(arrow, [tip[0] + 15.0, tip[1] - 5.0]);
    // Without its text it is drawn still.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_link", "drawing": "D1", "link": id, "text": ""}),
    );
    assert!(link(&doc, id).get("text").is_none());
    leader(&doc, id);
    // The exported sheet draws it where the sheet does.
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("test-folders")
        .join(format!("view-links-5816-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": symbol,
               "place": [200, 230]}),
    );
    let (from, to, _) = leader(&doc, id);
    near(from, [200.0 + tail[0] - was[0], 230.0 + tail[1] - was[1]]);
    let path = dir.join("moved.svg");
    command(
        &mut doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
    );
    let svg = std::fs::read_to_string(path).unwrap();
    let start = svg
        .find(&format!(r#"id="L{id}">"#))
        .expect("the leader's group");
    let group = &svg[start..start + svg[start..].find("</g>").unwrap()];
    // An A3 sheet, its y down in SVG.
    let n = |v: f64| trim_number(v, 3);
    let line = format!(
        r#"<line x1="{}" y1="{}" x2="{}" y2="{}""#,
        n(from[0]),
        n(297.0 - from[1]),
        n(to[0]),
        n(297.0 - to[1])
    );
    assert!(
        group.contains(&line),
        "the exported leader follows the symbol: {line} in {group}"
    );
    // Its symbol's view gone, it is lost: kept, said, not drawn.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": symbol}),
    );
    let lost = link(&doc, id);
    assert_eq!(lost["held"], false, "{lost}");
    assert!(lost["error"].as_str().unwrap().contains("gone"), "{lost}");
    let drawn = query(&doc, json!({"query": "drawing", "drawing": "D1"})).to_string();
    assert!(drawn.contains("a linked leader on the sheet"), "{drawn}");
    assert!(
        !drawn.contains(&format!("\"L{id}\"")),
        "a lost leader is not drawn"
    );
}

/// A plan of view `id` at 1:10 put on the sheet by its middle.
fn plan_view(doc: &mut Document<MockKernel>) -> u64 {
    command(
        doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[-100, -100], [2100, 1100]], "scale": 0.1, "place": [250, 150]}),
    )["view"]
        .as_u64()
        .unwrap()
}

#[test]
fn offsets_from_a_plan_hold_the_component_s_view_in_paper_lengths() {
    let (mut doc, edges, _) = layout();
    let plan = plan_view(&mut doc);
    // The plan's corner at (0, 0) to the fitting's left edge's foot: 1000 mm
    // of the plan along x is 100 mm on paper at 1:10.
    // The plan's (0, 0) lies at (150, 100) on the sheet: its window's
    // middle (1000, 500) at the view's place, at 1:10.
    let handle = query(
        &doc,
        json!({"query": "drafting_viewport_snap", "drawing": "D1", "view": plan,
               "at": [150.5, 100.5]}),
    );
    assert!(handle["entity"].is_string(), "{handle}");
    near(point(&handle["at"]), [150.0, 100.0]);
    let corner = json!({"view": plan, "entity": handle["entity"], "point": [0, 0]});
    let along_x = command(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset",
               "first": corner, "second": {"view": 1, "pick": foot(&edges, 0)},
               "axis": "x", "distance": 1000}),
    );
    assert_eq!(undo_label(&doc), "Add Offset");
    let x = along_x["link"].as_u64().unwrap();
    let (a, b) = ends(&doc, x);
    assert!((b[0] - a[0] - 100.0).abs() < 1e-6, "{a:?} {b:?}");
    let entry = link(&doc, x);
    assert_eq!(entry["held"], true, "{entry}");
    assert!((entry["paper"].as_f64().unwrap() - 100.0).abs() < 1e-9);
    assert!((entry["measured"].as_f64().unwrap() - 1000.0).abs() < 1e-6);
    // A second one along y holds the view in place: 500 mm down.
    let along_y = command(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset",
               "first": corner, "second": {"view": 1, "pick": foot(&edges, 0)},
               "axis": "y", "distance": -500}),
    );
    let y = along_y["link"].as_u64().unwrap();
    let (a, b) = ends(&doc, y);
    assert!((b[1] - a[1] + 50.0).abs() < 1e-6, "{a:?} {b:?}");
    // The view above the component's goes with it.
    let above = view_place(&doc, 2);
    assert!((above[0] - view_place(&doc, 1)[0]).abs() < 1e-9);

    // The offset changed: the view follows, its other offset kept.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_link", "drawing": "D1", "link": x, "distance": 1200}),
    );
    assert_eq!(undo_label(&doc), "Edit Offset");
    let (a, b) = ends(&doc, x);
    assert!((b[0] - a[0] - 120.0).abs() < 1e-6, "{a:?} {b:?}");
    assert!((b[1] - a[1] + 50.0).abs() < 1e-6, "{a:?} {b:?}");

    // The plan moved: the component follows in the same undo step.
    let component = view_place(&doc, 1);
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": plan,
               "place": [270, 180]}),
    );
    assert_eq!(undo_label(&doc), "Edit Model Space View");
    near(
        view_place(&doc, 1),
        [component[0] + 20.0, component[1] + 30.0],
    );
    let moved = view_place(&doc, 1);
    command(&mut doc, json!({"cmd": "undo"}));
    near(view_place(&doc, 1), component);
    command(&mut doc, json!({"cmd": "redo"}));
    near(view_place(&doc, 1), moved);

    // The component dragged by hand stays held where the offsets hold it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [30, 30]}),
    );
    near(view_place(&doc, 1), moved);

    // The plan's scale changed: its 1200 mm is 240 mm on paper at 1:5.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": plan, "scale": 0.2}),
    );
    let (a, b) = ends(&doc, x);
    assert!((b[0] - a[0] - 240.0).abs() < 1e-6, "{a:?} {b:?}");
    assert!((b[1] - a[1] + 100.0).abs() < 1e-6, "{a:?} {b:?}");

    // Saved and opened again: the same links, held.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, same_geometry(&doc)).unwrap();
    assert_eq!(loaded.to_json(), saved);
    // Opened, its bodies are built again before its views can be drawn.
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(links(&loaded), links(&doc));

    // Removed: the view stays where it is.
    let held = view_place(&doc, 1);
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_link", "drawing": "D1", "link": x}),
    );
    assert_eq!(undo_label(&doc), "Delete Offset");
    near(view_place(&doc, 1), held);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [10, 10]}),
    );
    // Free along x now, held along y still.
    near(view_place(&doc, 1), [held[0] + 10.0, held[1]]);

    // The plan removed: its offset is lost, nothing jumps.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": plan}),
    );
    let place = view_place(&doc, 1);
    let lost = link(&doc, y);
    assert_eq!(lost["held"], false, "{lost}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [0, 7]}),
    );
    near(view_place(&doc, 1), [place[0], place[1] + 7.0]);
}

#[test]
fn a_plan_held_to_a_component_s_view_and_to_the_sheet() {
    let (mut doc, edges, _) = layout();
    let plan = plan_view(&mut doc);
    // The reverse: the plan's corner 40 model mm right of the fitting's
    // edge at 1:2, 20 mm on paper; the plan moves.
    let snapped = query(
        &doc,
        json!({"query": "drafting_viewport_snap", "drawing": "D1", "view": plan,
               "at": [150, 100]}),
    );
    let corner = json!({"view": plan, "entity": snapped["entity"], "point": [0, 0]});
    let made = command(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset",
               "first": {"view": 1, "pick": foot(&edges, 0)}, "second": corner,
               "axis": "x", "distance": 40}),
    );
    let id = made["link"].as_u64().unwrap();
    let (a, b) = ends(&doc, id);
    assert!((b[0] - a[0] - 20.0).abs() < 1e-6, "{a:?} {b:?}");
    // The component moved: the plan follows.
    let before = view_place(&doc, u32::try_from(plan).unwrap());
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [12, 0]}),
    );
    near(
        view_place(&doc, u32::try_from(plan).unwrap()),
        [before[0] + 12.0, before[1]],
    );
    // Its frame follows it.
    let frame = query(
        &doc,
        json!({"query": "drawing_links", "drawing": "D1", "sheet": 0}),
    );
    assert_eq!(frame["links"][0]["held"], true, "{frame}");
    // An offset to the sheet, along y in paper millimetres.
    let to_sheet = command(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset",
               "first": {"at": [20, 20]}, "second": corner, "axis": "y", "distance": 15}),
    );
    let s = to_sheet["link"].as_u64().unwrap();
    let (a, b) = ends(&doc, s);
    near(a, [20.0, 20.0]);
    assert!((b[1] - 35.0).abs() < 1e-6, "{b:?}");
    // Dropped in place: an offset without a distance keeps the one there.
    let place = view_place(&doc, 1);
    let dropped = command(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset",
               "first": {"at": [0, 0]}, "second": {"view": 1, "pick": foot(&edges, 1)},
               "axis": "y"}),
    );
    near(view_place(&doc, 1), place);
    assert!(dropped["entry"]["distance"].as_f64().is_some(), "{dropped}");
}

#[test]
fn what_cannot_hold_is_refused_in_words() {
    let (mut doc, edges, _) = layout();
    let plan = plan_view(&mut doc);
    let snapped = query(
        &doc,
        json!({"query": "drafting_viewport_snap", "drawing": "D1", "view": plan,
               "at": [150, 100]}),
    );
    let corner = json!({"view": plan, "entity": snapped["entity"], "point": [0, 0]});
    // View 2 keeps in line with view 1 along x.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset",
               "first": corner, "second": {"view": 2, "pick": foot(&edges, 0)}, "axis": "x",
               "distance": 10}),
    );
    assert!(error.contains("in line"), "{error}");
    command(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset",
               "first": corner, "second": {"view": 1, "pick": foot(&edges, 0)},
               "axis": "x", "distance": 100}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset",
               "first": {"at": [5, 5]}, "second": {"view": 1, "pick": foot(&edges, 1)},
               "axis": "x", "distance": 10}),
    );
    assert!(error.contains("already"), "{error}");
    // Nothing of the drafting near a click.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "leader",
               "first": {"view": 1, "pick": foot(&edges, 0)},
               "second": {"view": plan, "at": [250, 150]}}),
    );
    assert!(error.contains("nothing of the drafting"), "{error}");
    // A dimension between views is passive: it moves no view.
    let place = view_place(&doc, 1);
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "picks": [foot(&edges, 0), foot(&edges, 1)], "at": [100, 100]}),
    );
    near(view_place(&doc, 1), place);
}

/// A click on a model space view takes nothing on a layer the view freezes
/// (mitcad#6468): another view of the same drafting does.
#[test]
fn a_view_s_frozen_layer_is_not_snapped_to() {
    let (mut doc, _, _) = layout();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "layer": "Walls", "start": [500, 500], "end": [700, 500]}
        ]}),
    );
    let (frozen, thawed) = (plan_view(&mut doc), plan_view(&mut doc));
    command(
        &mut doc,
        json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": frozen,
               "freeze": ["Walls"]}),
    );
    // (500, 500) of the plans, 50 left of their middle at 1:10.
    let ask = |view: u64| {
        json!({"query": "drafting_viewport_snap", "drawing": "D1", "view": view,
               "at": [200, 150]})
    };
    near(point(&query(&doc, ask(thawed))["point"]), [500.0, 500.0]);
    let nothing = query(&doc, ask(frozen));
    assert_eq!(nothing["entity"], Value::Null, "{nothing}");
}

/// The `drawing_link_distance` answer for the offset from `first` to view
/// 1's left edge's foot along `axis`, with `text` typed.
fn distance_from(
    doc: &Document<MockKernel>,
    first: &Value,
    edges: &Edges,
    axis: &str,
    text: &str,
) -> Value {
    query(
        doc,
        json!({"query": "drawing_link_distance", "drawing": "D1", "sheet": 0, "first": first,
               "second": {"view": 1, "pick": foot(edges, 0)}, "axis": axis, "text": text}),
    )
}

#[track_caller]
fn typed(answer: &Value, want: f64) {
    let got = answer["typed"]
        .as_f64()
        .unwrap_or_else(|| panic!("{answer}"));
    assert!((got - want).abs() < 1e-9, "{answer}: not {want}");
}

#[test]
fn a_plan_s_offset_is_typed_and_shown_in_feet_and_inches() {
    let (mut doc, edges, _) = layout();
    command(
        &mut doc,
        json!({"cmd": "drafting_units", "drawing": "D1", "unit": "inches",
               "length_format": "architectural", "length_precision": 4}),
    );
    // The plan at 1:100: its corner (0, 0) at (-4, 23) on the sheet.
    let plan = command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[-100, -100], [2100, 1100]], "scale": 0.01, "place": [250, 150]}),
    )["view"]
        .as_u64()
        .unwrap();
    let snapped = query(
        &doc,
        json!({"query": "drafting_viewport_snap", "drawing": "D1", "view": plan, "at": [-4, 23]}),
    );
    let corner = json!({"view": plan, "entity": snapped["entity"], "point": [0, 0]});
    let now = distance_from(&doc, &corner, &edges, "x", "12'6\"");
    assert_eq!(now["unit"], "inches", "{now}");
    typed(&now, 150.0);
    // The distance there is now, in paper millimetres over 0.254 an inch.
    let at = pick_point(&mut doc, 1, &foot(&edges, 0));
    let expected = (at[0] + 4.0) / 0.254;
    assert!(
        (now["distance"].as_f64().unwrap() - expected).abs() < 1e-6,
        "{now}: not {expected}"
    );
    // What is shown can be typed again, to the format's 1/16 inch.
    let shown = now["shown"].as_str().unwrap().to_owned();
    assert!(shown.contains("'-") && shown.ends_with('"'), "{shown}");
    let again = distance_from(&doc, &corner, &edges, "x", &shown);
    assert!(
        (again["typed"].as_f64().unwrap() - expected).abs() <= 1.0 / 32.0 + 1e-9,
        "{again}"
    );
    // A plain number is inches; words are no distance.
    typed(&distance_from(&doc, &corner, &edges, "x", "10"), 10.0);
    typed(
        &distance_from(&doc, &corner, &edges, "x", "-1'-6 1/2\""),
        -18.5,
    );
    for text in ["far", "", "12 mm"] {
        let answer = distance_from(&doc, &corner, &edges, "x", text);
        assert!(answer["typed"].is_null(), "{text}: {answer}");
    }

    // Held at the distance typed, the offset gives it back.
    let made = command(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset",
               "first": corner, "second": {"view": 1, "pick": foot(&edges, 0)},
               "axis": "x", "distance": now["typed"]}),
    );
    let held = query(
        &doc,
        json!({"query": "drawing_link_distance", "drawing": "D1", "link": made["link"]}),
    );
    assert_eq!(held["shown"], "12'-6\"", "{held}");
    assert_eq!(held["distance"], 150.0, "{held}");
    assert!(held.get("typed").is_none(), "{held}");

    // A leader has none.
    let leader = command(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "leader",
               "first": {"view": 1, "pick": foot(&edges, 0)}, "second": {"at": [10, 10]}}),
    );
    let error = doc
        .query(
            &json!({"query": "drawing_link_distance", "drawing": "D1", "link": leader["link"]})
                .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("no distance"), "{error}");
}

#[test]
fn a_design_view_s_and_the_sheet_s_offsets_use_the_model_s_and_the_paper_s_units() {
    let (mut doc, edges, _) = layout();
    // From view 1's own right edge: 40 model millimetres at 1:2.
    let edge = json!({"view": 1, "pick": foot(&edges, 1)});
    let now = distance_from(&doc, &edge, &edges, "x", "12.5");
    assert_eq!(now["unit"], "millimeters", "{now}");
    assert_eq!(now["shown"], "-40", "{now}");
    typed(&now, 12.5);
    typed(&distance_from(&doc, &edge, &edges, "x", "1'"), 304.8);

    // The design in inches: its own unit, then its Length Display.
    command(&mut doc, json!({"cmd": "set_units", "length": "in"}));
    let now = distance_from(&doc, &edge, &edges, "x", "2");
    assert_eq!(now["unit"], "inches", "{now}");
    assert_eq!(now["shown"], "-1.574803", "{now}");
    typed(&now, 50.8);
    command(
        &mut doc,
        json!({"cmd": "set_length_display", "display": "feet_inches"}),
    );
    let now = distance_from(&doc, &edge, &edges, "x", "1' 6 1/2\"");
    assert_eq!(now["shown"], "-1 37/64\"", "{now}");
    typed(&now, 469.9);

    // The sheet's point: the design's unit, the sheet's own, the drawing's
    // Paper Units, in decimals; the distance itself in paper millimetres.
    let point = json!({"at": [0, 0]});
    let on_paper = distance_from(&doc, &point, &edges, "y", "2");
    assert_eq!(on_paper["unit"], "inches", "{on_paper}");
    typed(&on_paper, 50.8);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0, "units": "cm"}),
    );
    let on_paper = distance_from(&doc, &point, &edges, "y", "2");
    assert_eq!(on_paper["unit"], "centimeters", "{on_paper}");
    typed(&on_paper, 20.0);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "paper_units": "mm"}),
    );
    let on_paper = distance_from(&doc, &point, &edges, "y", "2");
    assert_eq!(on_paper["unit"], "millimeters", "{on_paper}");
    typed(&on_paper, 2.0);
}
