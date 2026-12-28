// SPDX-License-Identifier: MIT
//! Thread Symbols, each drawing view's own (mitcad#4690, cloud report
//! 1841), on the mock kernel. A new view draws its threads by ISO 6410
//! unless it is isometric (a base view from a corner, a projected view at
//! a corner of its parent) or shaded: those start with the symbols off and
//! draw the kernel's lines as they are, a cosmetic thread's shaft with its
//! own outline, a modelled thread's projected geometry. Each view keeps its
//! own choice through its parent's, its children's and its siblings'
//! edits, its own style and orientation edits, undo and redo, saving and
//! opening again; a view of a design file written before draws its
//! threads as it did. The export draws what the sheet draws.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::{Axis, Cylinder, Kernel};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// The block's side that stands for a shaft of 10 along x, about the axis
/// at y 30, z 52, from x 0 to 40.
const SHAFT: &str = "F2:side(c1[c4,c2])";

/// The unshaded front base view, its group.
const FRONT: &str = "view-front";
/// The shaded front base view (view 4), its group.
const SHADED: &str = "view-V4";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    serde_json::from_str::<Value>(&answer).unwrap()["sheets"][0].clone()
}

/// A view of the sheet in the `drawing` query.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// Whether view `id` draws its thread symbols, as the `drawing` query says.
fn symbols(doc: &Document<MockKernel>, id: u64) -> bool {
    view(doc, id)["thread_symbols"]
        .as_bool()
        .unwrap_or_else(|| panic!("no thread_symbols in {}", view(doc, id)))
}

/// The items the view group `group` draws.
fn items(doc: &Document<MockKernel>, group: &str) -> Vec<Value> {
    let items: Vec<Value> = sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "view" && g["id"] == group)
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .collect();
    assert!(!items.is_empty(), "the group {group} draws nothing");
    items
}

/// How many thin straight lines the view group `group` draws: a thread's
/// roots seen from the side.
fn thin_lines(doc: &Document<MockKernel>, group: &str) -> usize {
    items(doc, group)
        .iter()
        .filter(|i| i["pen"] == "thin" && i.get("line").is_some())
        .count()
}

/// View `id`'s Thread Symbols set by its panel's check box.
fn set_symbols(doc: &mut Document<MockKernel>, id: u64, on: bool) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "thread_symbols": on}),
    );
}

/// The mock kernel with the shaft: its face a cylinder of 10 along x, its
/// outlines along x the kernel's projection gives (z 47 and 57), clear of
/// the block's edges.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.lists_geometry.set(true);
    kernel.surfaces.borrow_mut().insert(
        SHAFT.to_owned(),
        SurfaceGeometry::Cylinder {
            origin: [0.0, 30.0, 52.0],
            axis: [1.0, 0.0, 0.0],
            radius: 5.0,
        },
    );
    kernel.face_cylinders.borrow_mut().insert(
        SHAFT.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [0.0, 30.0, 52.0],
                direction: [1.0, 0.0, 0.0],
            },
            radius: 5.0,
            length: 40.0,
            internal: false,
        },
    );
    for z in [57.0, 47.0] {
        kernel
            .drawn_curves
            .borrow_mut()
            .push(vec![[0.0, 30.0, z], [40.0, 30.0, z]]);
    }
    kernel
}

/// The shaft's M10x1.5 (F3): cosmetic, or modelled when `modeled`.
fn shaft_thread(modeled: bool) -> Value {
    json!({"type": "thread", "faces": [{"body": "F2.b0", "face": SHAFT}],
           "thread": {"designation": "M10x1.5", "class": "6g"}, "modeled": modeled})
}

/// A 100 x 60 x 60 block (F2.b0) whose side `SHAFT` stands for a shaft of
/// 10, with `thread` made after it (none: the face plain), and an A3
/// drawing with, on its sheet, at 1:1: view 1 the front (unshaded), view 2
/// an isometric base view, view 3 projected at view 1's upper right corner,
/// view 4 the front shaded, view 5 projected to view 1's right and view 6
/// a detail of view 1.
fn drawing(thread: Option<Value>) -> Document<MockKernel> {
    drawing_with(thread, false)
}

/// [`drawing`], the shaft's round face bounded by its end circles at x 0
/// and 40 when `ends` (its own edges, which a dimension on the face reads
/// to see it from the side).
fn drawing_with(thread: Option<Value>, ends: bool) -> Document<MockKernel> {
    drawing_on(kernel(), thread, ends)
}

/// [`drawing_with`] on a kernel that may draw more than the shaft.
fn drawing_on(kernel: MockKernel, thread: Option<Value>, ends: bool) -> Document<MockKernel> {
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 60},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 60}, "operation": "new_body"}},
        ]),
    );
    if ends {
        let body: BodyUid = "F2.b0".parse().unwrap();
        let names: Vec<String> = doc
            .kernel()
            .edges(doc.body_shape(body).unwrap())
            .unwrap()
            .into_iter()
            .filter_map(|e| e.name)
            .collect();
        let find = |end: &str| {
            names
                .iter()
                .find(|n| n.contains(SHAFT) && n.contains(end))
                .cloned()
                .unwrap_or_else(|| panic!("no edge {end} of the shaft: {names:?}"))
        };
        let circle = |x: f64| CurveGeometry::Circle {
            center: [x, 30.0, 52.0],
            normal: [1.0, 0.0, 0.0],
            radius: 5.0,
            start: [x, 30.0, 57.0],
            end: [x, 30.0, 57.0],
        };
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(find(":start("), circle(0.0));
        curves.insert(find(":end("), circle(40.0));
    }
    if let Some(thread) = thread {
        command(&mut doc, json!({"cmd": "add_feature", "def": thread}));
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    for view in [
        json!({"type": "base", "direction": "front", "at": [80, 220], "scale": "1:1"}),
        json!({"type": "base", "direction": "iso", "at": [330, 220], "scale": "1:1"}),
        json!({"type": "projected", "parent": 1, "side": "above_right"}),
        json!({"type": "base", "direction": "front", "at": [80, 80], "scale": "1:1",
               "style": {"shaded": true}}),
        json!({"type": "projected", "parent": 1, "side": "right"}),
        json!({"type": "detail", "parent": 1, "center": [80, 220], "radius": 20}),
    ] {
        let mut add = view;
        add["cmd"] = json!("add_drawing_view");
        add["drawing"] = json!("D1");
        command(&mut doc, add);
    }
    doc
}

#[test]
fn new_views_start_with_thread_symbols_on_unless_isometric_or_shaded() {
    let doc = drawing(Some(shaft_thread(false)));
    // The front and the views made from it square on draw the symbols; the
    // isometric base view, the corner projected view and the shaded front
    // start without them.
    assert!(symbols(&doc, 1), "the unshaded front");
    assert!(!symbols(&doc, 2), "the isometric base view");
    assert!(!symbols(&doc, 3), "the view projected at a corner");
    assert!(!symbols(&doc, 4), "the shaded front");
    assert!(symbols(&doc, 5), "the view projected to the right");
    assert!(symbols(&doc, 6), "the detail of the front");
    // The unshaded front: the thread by ISO 6410, its two roots thin.
    assert_eq!(thin_lines(&doc, FRONT), 2, "{:?}", items(&doc, FRONT));
    // The shaded front: the kernel's lines as they are, as a shaft without
    // a thread draws them.
    let plain = drawing(None);
    assert_eq!(thin_lines(&doc, SHADED), 0, "{:?}", items(&doc, SHADED));
    assert_eq!(items(&doc, SHADED), items(&plain, SHADED));
    // The views of the plain shaft draw no thread whatever their choice.
    assert_eq!(thin_lines(&plain, FRONT), 0);
    // The panel offers the setting where a view sees the thread, on or off
    // (`threaded`), and not in a design without one.
    assert_eq!(view(&doc, 1)["threaded"], true);
    assert_eq!(view(&doc, 4)["threaded"], true, "the shaded front, off");
    assert_eq!(view(&plain, 1)["threaded"], false);
    assert_eq!(view(&plain, 4)["threaded"], false);

    // Given when the view is added, the choice is taken as it is.
    let mut doc = drawing(Some(shaft_thread(false)));
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "iso",
               "at": [330, 80], "scale": "1:1", "thread_symbols": true}),
    )["view"]
        .as_u64()
        .unwrap();
    assert!(symbols(&doc, added));
}

#[test]
fn each_view_turns_its_own_thread_symbols_on_and_off() {
    let mut doc = drawing(Some(shaft_thread(false)));
    let plain = drawing(None);
    let on = items(&doc, FRONT);
    // Off in the front: the shaft's own outline, as without the thread;
    // its children and the other views keep theirs.
    set_symbols(&mut doc, 1, false);
    assert!(!symbols(&doc, 1));
    assert_eq!(thin_lines(&doc, FRONT), 0);
    assert_eq!(items(&doc, FRONT), items(&plain, FRONT));
    for (id, kept) in [(2, false), (3, false), (4, false), (5, true), (6, true)] {
        assert_eq!(symbols(&doc, id), kept, "view {id}");
    }
    // On in the shaded front: the thread's lines return there alone.
    set_symbols(&mut doc, 4, true);
    assert_eq!(thin_lines(&doc, SHADED), 2, "{:?}", items(&doc, SHADED));
    assert!(!symbols(&doc, 1));
    // On in the corner view: its parent stays off.
    set_symbols(&mut doc, 3, true);
    assert!(symbols(&doc, 3));
    assert!(!symbols(&doc, 1));

    // Undo gives the previous choice back, redo the edit again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(!symbols(&doc, 3));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(!symbols(&doc, 4));
    assert_eq!(thin_lines(&doc, SHADED), 0);
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(symbols(&doc, 1));
    assert_eq!(items(&doc, FRONT), on);
    command(&mut doc, json!({"cmd": "redo"}));
    assert!(!symbols(&doc, 1));
    assert_eq!(items(&doc, FRONT), items(&plain, FRONT));
    command(&mut doc, json!({"cmd": "redo"}));
    assert!(symbols(&doc, 4));
    assert_eq!(thin_lines(&doc, SHADED), 2);

    // On again in the front: the convention's lines as before.
    set_symbols(&mut doc, 1, true);
    assert_eq!(items(&doc, FRONT), on);
}

#[test]
fn a_views_choice_stays_through_style_and_orientation_edits() {
    let mut doc = drawing(Some(shaft_thread(false)));
    // The front shaded later: its symbols stay on.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "style": {"shaded": true}}),
    );
    assert!(symbols(&doc, 1));
    assert_eq!(thin_lines(&doc, FRONT), 2);
    // The shaded front's shading turned off: its symbols stay off.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 4, "style": {"shaded": false}}),
    );
    assert!(!symbols(&doc, 4));
    assert_eq!(thin_lines(&doc, SHADED), 0);
    // The isometric base view turned to the top: still off; the front
    // turned to the back: still on.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "direction": "top"}),
    );
    assert!(!symbols(&doc, 2));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "direction": "back"}),
    );
    assert!(symbols(&doc, 1));
}

#[test]
fn the_choice_is_saved_and_a_drawing_saved_before_draws_its_threads_as_it_did() {
    let mut doc = drawing(Some(shaft_thread(false)));
    set_symbols(&mut doc, 5, false);
    let saved = doc.to_json();
    let mut file: Value = serde_json::from_str(&saved).unwrap();
    {
        let stored = file["drawings"][0]["sheets"][0]["views"]
            .as_array()
            .unwrap();
        // Written only where it is off.
        let written: Vec<Option<&Value>> = stored.iter().map(|v| v.get("thread_symbols")).collect();
        let off = json!(false);
        assert_eq!(
            written,
            [None, Some(&off), Some(&off), Some(&off), Some(&off), None]
        );
    }
    // Opened again: each view's choice as it was, drawn so.
    let mut again = Document::from_json(&saved, kernel()).unwrap();
    command(&mut again, json!({"cmd": "recompute"}));
    for (id, on) in [
        (1, true),
        (2, false),
        (3, false),
        (4, false),
        (5, false),
        (6, true),
    ] {
        assert_eq!(symbols(&again, id), on, "view {id}");
    }
    assert_eq!(thin_lines(&again, FRONT), 2);
    assert_eq!(thin_lines(&again, SHADED), 0);

    // A design file written before mitcad#4690: no choice stored, every
    // view, the isometric and the shaded ones too, draws its threads by
    // the convention as it did.
    for v in file["drawings"][0]["sheets"][0]["views"]
        .as_array_mut()
        .unwrap()
    {
        v.as_object_mut().unwrap().remove("thread_symbols");
    }
    let mut old = Document::from_json(&file.to_string(), kernel()).unwrap();
    command(&mut old, json!({"cmd": "recompute"}));
    for id in 1..=6 {
        assert!(symbols(&old, id), "view {id}");
    }
    assert_eq!(thin_lines(&old, FRONT), 2);
    assert_eq!(thin_lines(&old, SHADED), 2);
    // Saved again unchanged, it stays so.
    let resaved: Value = serde_json::from_str(&old.to_json()).unwrap();
    for v in resaved["drawings"][0]["sheets"][0]["views"]
        .as_array()
        .unwrap()
    {
        assert!(v.get("thread_symbols").is_none(), "{v}");
    }
}

/// How many turns of the modelled thread's crest the kernel draws.
const TURNS: usize = 24;

/// The crest of the shaft's M10x1.5 as the kernel's projection of a
/// modelled thread has it: from x 2, the half of each turn in front.
fn crests() -> Vec<Vec<[f64; 3]>> {
    (0..TURNS)
        .map(|turn| {
            (0..=12)
                .map(|i| {
                    let a = f64::from(i) / 12.0 * std::f64::consts::PI;
                    let x = 2.0 + 1.5 * (turn as f64 + a / std::f64::consts::TAU);
                    [x, 30.0 - 5.0 * a.sin(), 52.0 + 5.0 * a.cos()]
                })
                .collect()
        })
        .collect()
}

/// How many of the thread's half turns the view group `group` draws: its
/// polylines of more than two points (the shaft's outlines have two).
fn half_turns(doc: &Document<MockKernel>, group: &str) -> usize {
    items(doc, group)
        .iter()
        .filter_map(|i| i["polyline"].as_array())
        .filter(|points| points.len() > 2)
        .count()
}

#[test]
fn a_modelled_thread_keeps_its_projected_geometry_with_the_symbols_off() {
    let kernel = kernel();
    kernel.drawn_curves.borrow_mut().extend(crests());
    let mut doc = drawing_on(kernel, Some(shaft_thread(true)), false);
    // On by the convention, as before: its roots thin, its turns gone.
    assert!(symbols(&doc, 1));
    assert_eq!(thin_lines(&doc, FRONT), 2, "{:?}", items(&doc, FRONT));
    assert_eq!(half_turns(&doc, FRONT), 0, "{:?}", items(&doc, FRONT));
    // The shaded front: the kernel's lines, every turn of the thread.
    assert!(!symbols(&doc, 4));
    assert_eq!(thin_lines(&doc, SHADED), 0);
    assert_eq!(half_turns(&doc, SHADED), TURNS);
    // Off in the front too: its projected geometry, not the convention's.
    set_symbols(&mut doc, 1, false);
    assert_eq!(thin_lines(&doc, FRONT), 0);
    assert_eq!(half_turns(&doc, FRONT), TURNS);
    set_symbols(&mut doc, 1, true);
    assert_eq!(thin_lines(&doc, FRONT), 2);
    assert_eq!(half_turns(&doc, FRONT), 0);
}

#[test]
fn the_thread_stays_the_annotations_with_the_symbols_off() {
    let mut doc = drawing_with(Some(shaft_thread(false)), true);
    set_symbols(&mut doc, 1, false);
    // Auto on the shaft's round face: the thread's diameter, written as
    // its designation, as with the symbols on.
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "dimension",
               "picks": [{"body": "F2.b0", "face": SHAFT}], "at": [150, 240]}),
    );
    let entry = sheet(&doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == added["annotation"])
        .cloned()
        .unwrap();
    assert_eq!(entry["broken"], false, "{entry}");
    assert_eq!(entry["type"], "diameter", "{entry}");
    assert_eq!(entry["label"], "M10x1.5", "{entry}");
}

#[test]
fn the_export_draws_each_views_thread_symbols_as_the_sheet_does() {
    let mut doc = drawing(Some(shaft_thread(false)));
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("thread-symbols-4690-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let export = |doc: &mut Document<MockKernel>, name: &str| {
        let path = dir.join(name);
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
        std::fs::read(path).unwrap()
    };
    let on = export(&mut doc, "on.svg");
    set_symbols(&mut doc, 1, false);
    let off = export(&mut doc, "off.svg");
    assert_ne!(on, off, "the front's roots are left out of the export");
    set_symbols(&mut doc, 1, true);
    assert_eq!(export(&mut doc, "on-again.svg"), on);
    mitcad_model::testing::remove_temp(&dir);
}
