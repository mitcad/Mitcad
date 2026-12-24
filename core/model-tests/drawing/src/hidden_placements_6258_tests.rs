// SPDX-License-Identifier: MIT
//! Bodies and components a drawing's view alone hides (mitcad#6258, GitHub
//! mitcad/Mitcad#1876) on the mock kernel: Hide Component and Hide Body in
//! this view, in all views and in all other views, on every sheet; Show
//! Hidden's names, one shown again and Show All, one undo step each; kept
//! in the file, through Update from Model and out of the out-of-date
//! check; the Bill of Materials and its balloons as they were; the exports;
//! a section, a detail and an explode view; what lies under a point of a
//! view (`drawing_body_at`); refusals.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::BodyUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.lists_geometry.set(true);
    kernel
}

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

fn undo(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "undo"}));
}

/// A sheet of D1 in the `drawing` query that draws it.
fn sheet(doc: &Document<MockKernel>, sheet: usize) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": sheet}),
    )["sheets"][sheet]
        .clone()
}

fn view(doc: &Document<MockKernel>, on: usize, id: u32) -> Value {
    sheet(doc, on)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id} on sheet {on}"))
}

/// An `edit_drawing_view` of D1's view `id` with these fields.
fn edit(id: u32, fields: Value) -> Value {
    let mut out = json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id});
    for (k, v) in fields.as_object().unwrap() {
        out[k] = v.clone();
    }
    out
}

/// A model point on the sheet (mm) as view `id` sees it.
fn on_sheet(doc: &Document<MockKernel>, on: usize, id: u32, p: [f64; 3]) -> [f64; 2] {
    let drawing = doc.find_drawing("D1").unwrap();
    let sheet = &drawing.sheets[on];
    let v = sheet.spec(id).unwrap().project(p);
    let place = sheet.view(id).unwrap().place;
    let scale = sheet.scale(id);
    [place[0] + scale * v[0], place[1] + scale * v[1]]
}

/// The box on the sheet of a model box as view `id` sees it.
fn sheet_box(doc: &Document<MockKernel>, on: usize, id: u32, b: [[f64; 3]; 2]) -> [[f64; 2]; 2] {
    let mut out = [[f64::MAX; 2], [f64::MIN; 2]];
    for i in 0..8 {
        let p = std::array::from_fn(|k| b[(i >> k) & 1][k]);
        let s = on_sheet(doc, on, id, p);
        for k in 0..2 {
            out[0][k] = out[0][k].min(s[k]);
            out[1][k] = out[1][k].max(s[k]);
        }
    }
    out
}

/// The lines the sheet's views draw, each as its points on the sheet (mm).
fn view_lines(doc: &Document<MockKernel>, on: usize) -> Vec<Vec<[f64; 2]>> {
    sheet(doc, on)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "view")
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i.get("line").or_else(|| i.get("polyline")).cloned())
        .map(|points| serde_json::from_value(points).unwrap())
        .collect()
}

fn inside(line: &[[f64; 2]], b: [[f64; 2]; 2]) -> bool {
    line.iter()
        .all(|p| (0..2).all(|k| p[k] > b[0][k] - 1e-6 && p[k] < b[1][k] + 1e-6))
}

/// The parts in the model, apart from one another along x and along y, so
/// that each has a place of its own in the top, front and right views.
const PLATE_1: [[f64; 3]; 2] = [[0.0, 0.0, 0.0], [40.0, 30.0, 5.0]];
const PLATE_2: [[f64; 3]; 2] = [[50.0, 60.0, 0.0], [90.0, 90.0, 5.0]];
const PIN: [[f64; 3]; 2] = [[100.0, 40.0, 0.0], [110.0, 50.0, 20.0]];
/// The pin's component's second body, added later by `later_body`.
const CAP: [[f64; 3]; 2] = [[120.0, 100.0, 0.0], [130.0, 110.0, 5.0]];

/// Which of the first plate, the second and the pin view `id` draws.
fn parts(doc: &Document<MockKernel>, on: usize, id: u32) -> [bool; 3] {
    let lines = view_lines(doc, on);
    [PLATE_1, PLATE_2, PIN].map(|b| {
        let b = sheet_box(doc, on, id, b);
        lines.iter().any(|l| inside(l, b))
    })
}

const ALL: [bool; 3] = [true, true, true];
const NO_PIN: [bool; 3] = [true, true, false];

/// The parts of views 1, 2 and 3 of the first sheet and of view 4 of the
/// second.
fn four(doc: &Document<MockKernel>) -> [[bool; 3]; 4] {
    [
        parts(doc, 0, 1),
        parts(doc, 0, 2),
        parts(doc, 0, 3),
        parts(doc, 1, 4),
    ]
}

/// A body in the active component: `size` high boxes on a rectangle.
fn body(doc: &mut Document<MockKernel>, sketch: &str, corner: [f64; 2], size: [f64; 3]) {
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner,
             "width": size[0], "height": size[1]},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": size[2]}, "operation": "new_body"}},
        ]),
    );
}

fn activate_root(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
}

/// Plate (F2.b0) placed twice and Pin (F4.b0) once: the document and the
/// occurrences of the first plate, the second and the pin.
fn design() -> (Document<MockKernel>, [String; 3]) {
    let mut doc = Document::new(kernel());
    let occurrence = |v: &Value| v["occurrence"].as_str().unwrap().to_owned();
    let plate = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    );
    body(&mut doc, "F1", [0.0, 0.0], [40.0, 30.0, 5.0]);
    activate_root(&mut doc);
    let second = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": plate["occurrence"],
               "transform": {"translation": [50, 60, 0]}}),
    );
    let pin = command(&mut doc, json!({"cmd": "create_component", "name": "Pin"}));
    body(&mut doc, "F3", [100.0, 40.0], [10.0, 10.0, 20.0]);
    activate_root(&mut doc);
    let occurrences = [occurrence(&plate), occurrence(&second), occurrence(&pin)];
    (doc, occurrences)
}

fn add_view(doc: &mut Document<MockKernel>, fields: Value) -> u32 {
    let mut c = json!({"cmd": "add_drawing_view", "drawing": "D1"});
    for (k, v) in fields.as_object().unwrap() {
        c[k] = v.clone();
    }
    u32::try_from(command(doc, c)["view"].as_u64().unwrap()).unwrap()
}

/// The reporter's drawing: Sheet1 a top view (1) of the assembly with its
/// front (2) and right (3) views, and a second sheet with a top view (4).
fn assembly() -> (Document<MockKernel>, [String; 3]) {
    let (mut doc, occurrences) = design();
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let top = json!({"type": "base", "direction": "top", "at": [130, 180], "scale": "1:1"});
    assert_eq!(add_view(&mut doc, top.clone()), 1);
    for (id, side) in [(2, "below"), (3, "right")] {
        let projected = json!({"type": "projected", "parent": 1, "side": side});
        assert_eq!(add_view(&mut doc, projected), id);
    }
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    let mut second = top;
    second["sheet"] = json!(1);
    assert_eq!(add_view(&mut doc, second), 4);
    assert_eq!(four(&doc), [ALL; 4]);
    (doc, occurrences)
}

#[test]
fn a_component_is_hidden_in_this_view_in_the_others_and_in_all_and_shown_again() {
    let (mut doc, [_, _, pin]) = assembly();
    let target = json!([{"occurrence": pin}]);
    let before = undo_label(&doc);

    // Hide Component > In This View on a projected view: that view alone,
    // not its parent, not the other projected view, not the second sheet.
    let answer = command(&mut doc, edit(2, json!({"hide_placements": target})));
    assert_eq!(answer["hidden_placements"], target, "{answer}");
    assert_eq!(answer["changed_views"], json!([2]), "{answer}");
    assert_eq!(four(&doc), [ALL, NO_PIN, ALL, ALL]);
    assert_eq!(undo_label(&doc), "Hide a component in view 2 of Drawing1");
    assert_eq!(view(&doc, 0, 2)["hidden_placements"], target);
    assert_eq!(view(&doc, 0, 1)["hidden_placements"], json!([]));
    undo(&mut doc);
    assert_eq!(four(&doc), [ALL; 4]);
    assert_eq!(undo_label(&doc), before);

    // In This View on the base view: its projected views keep the pin.
    command(&mut doc, edit(1, json!({"hide_placements": target})));
    assert_eq!(four(&doc), [NO_PIN, ALL, ALL, ALL]);
    undo(&mut doc);

    // In All Other Views: only the view clicked draws it, on every sheet.
    let answer = command(
        &mut doc,
        edit(3, json!({"hide_placements": target, "in_views": "others"})),
    );
    assert_eq!(answer["changed_views"], json!([1, 2, 4]), "{answer}");
    assert_eq!(answer["hidden_placements"], json!([]), "{answer}");
    assert_eq!(four(&doc), [NO_PIN, NO_PIN, ALL, NO_PIN]);
    assert_eq!(
        undo_label(&doc),
        "Hide a component in all views but view 3 of Drawing1"
    );
    undo(&mut doc);
    assert_eq!(four(&doc), [ALL; 4]);
    assert_eq!(undo_label(&doc), before);

    // In All Views: nowhere, in one step.
    let hide_all = edit(1, json!({"hide_placements": target, "in_views": "all"}));
    let answer = command(&mut doc, hide_all.clone());
    assert_eq!(answer["changed_views"], json!([1, 2, 3, 4]), "{answer}");
    assert_eq!(four(&doc), [NO_PIN; 4]);
    assert_eq!(
        undo_label(&doc),
        "Hide a component in all views of Drawing1"
    );
    // Hidden everywhere already: nothing changes, no step.
    let depth = doc.undo_depth();
    let answer = command(&mut doc, hide_all);
    assert_eq!(answer["changed_views"], json!([]), "{answer}");
    assert_eq!(doc.undo_depth(), depth);

    // Show Hidden names it and shows it again in that view.
    assert_eq!(
        view(&doc, 0, 2)["hidden_placement_names"],
        json!([{"name": null, "occurrence_name": "Pin:1", "gone": false}])
    );
    command(&mut doc, edit(2, json!({"show_placements": target})));
    assert_eq!(four(&doc), [NO_PIN, ALL, NO_PIN, NO_PIN]);
    assert_eq!(undo_label(&doc), "Show a component in view 2 of Drawing1");
    undo(&mut doc);
    assert_eq!(four(&doc), [NO_PIN; 4]);
    undo(&mut doc);
    assert_eq!(four(&doc), [ALL; 4]);
    assert_eq!(undo_label(&doc), before);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(four(&doc), [NO_PIN; 4]);
    // Shown again in every view at once.
    let answer = command(
        &mut doc,
        edit(1, json!({"show_placements": target, "in_views": "all"})),
    );
    assert_eq!(answer["changed_views"], json!([1, 2, 3, 4]), "{answer}");
    assert_eq!(four(&doc), [ALL; 4]);
}

#[test]
fn bodies_are_hidden_where_they_are_placed_and_show_all_brings_them_back() {
    let (mut doc, [plate, second, pin]) = assembly();
    let first_plate = json!({"body": "F2.b0", "occurrence": plate});
    // One placement of the plate's body: the other plate stays.
    command(&mut doc, edit(2, json!({"hide_placements": [first_plate]})));
    assert_eq!(four(&doc), [ALL, [false, true, true], ALL, ALL]);
    assert_eq!(undo_label(&doc), "Hide a body in view 2 of Drawing1");
    let body_name = doc.body_name("F2.b0".parse::<BodyUid>().unwrap());
    assert_eq!(
        view(&doc, 0, 2)["hidden_placement_names"],
        json!([{"name": body_name, "occurrence_name": "Plate:1", "gone": false}])
    );
    // Its component hidden takes the body's place in the list.
    command(
        &mut doc,
        edit(
            2,
            json!({"hide_placements": [{"occurrence": plate}, {"occurrence": pin}]}),
        ),
    );
    assert_eq!(undo_label(&doc), "Hide components in view 2 of Drawing1");
    assert_eq!(
        view(&doc, 0, 2)["hidden_placements"],
        json!([{"occurrence": plate}, {"occurrence": pin}])
    );
    assert_eq!(parts(&doc, 0, 2), [false, true, false]);
    // The body alone is not shown under its hidden component.
    let error = refused(&mut doc, edit(2, json!({"show_placements": [first_plate]})));
    assert!(error.contains("show the component"), "{error}");

    // Show All: one step, undone in one.
    command(&mut doc, edit(2, json!({"hidden_placements": []})));
    assert_eq!(four(&doc), [ALL; 4]);
    assert_eq!(
        undo_label(&doc),
        "Show all bodies and components in view 2 of Drawing1"
    );
    undo(&mut doc);
    assert_eq!(parts(&doc, 0, 2), [false, true, false]);

    // A view that hides all it would draw keeps a box where its menu opens.
    command(
        &mut doc,
        edit(2, json!({"hide_placements": [{"occurrence": second}]})),
    );
    assert_eq!(parts(&doc, 0, 2), [false; 3]);
    let empty = view(&doc, 0, 2);
    assert!(empty.get("error").is_none_or(Value::is_null), "{empty}");
    let corner = |i: usize, k: usize| empty["box"][i][k].as_f64().unwrap();
    assert!((corner(1, 0) - corner(0, 0) - 30.0).abs() < 1e-6, "{empty}");
    assert!((corner(1, 1) - corner(0, 1) - 30.0).abs() < 1e-6, "{empty}");
}

/// The pin's component gains a second body, clear of the others.
fn later_body(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "activate_component", "component": "Pin"}),
    );
    body(doc, "F5", [120.0, 100.0], [10.0, 10.0, 5.0]);
    activate_root(doc);
}

/// Whether view `id` draws that body.
fn cap(doc: &Document<MockKernel>, on: usize, id: u32) -> bool {
    let b = sheet_box(doc, on, id, CAP);
    view_lines(doc, on).iter().any(|l| inside(l, b))
}

fn count(value: &Value) -> usize {
    value.as_array().map_or(0, Vec::len)
}

#[test]
fn the_lists_are_kept_in_the_file_and_through_update_from_model() {
    let (mut doc, [_, _, pin]) = assembly();
    // A design that hides nothing says nothing of it.
    assert!(!doc.to_json().contains("hidden_placements"));
    let target = json!([{"occurrence": pin}]);
    command(&mut doc, edit(1, json!({"hide_placements": target})));

    let saved = doc.to_json();
    assert!(saved.contains("hidden_placements"));
    let mut again = Document::from_json(&saved, kernel()).unwrap();
    command(&mut again, json!({"cmd": "recompute"}));
    assert_eq!(view(&again, 0, 1)["hidden_placements"], target);
    assert_eq!(four(&again), [NO_PIN, ALL, ALL, ALL]);

    // A body added to the hidden component is not new to the view that
    // hides it; the second sheet's view is out of date.
    later_body(&mut doc);
    let hiding = view(&doc, 0, 1);
    assert_eq!(hiding["out_of_date"], false, "{hiding}");
    assert_eq!(count(&hiding["missing"]), 0, "{hiding}");
    let other = view(&doc, 1, 4);
    assert_eq!(other["out_of_date"], true, "{other}");
    assert_eq!(count(&other["missing"]), 1, "{other}");

    // Update from Model keeps the list, which hides the later body too; the
    // projected views draw it.
    command(&mut doc, edit(1, json!({"subject": {"type": "design"}})));
    assert_eq!(undo_label(&doc), "Update view 1 of Drawing1");
    assert_eq!(view(&doc, 0, 1)["hidden_placements"], target);
    assert_eq!(four(&doc), [NO_PIN, ALL, ALL, ALL]);
    assert!(!cap(&doc, 0, 1), "the later body hidden with its component");
    assert!(cap(&doc, 0, 2) && cap(&doc, 0, 3));

    // The component deleted: not missed by the view that hides it, whose
    // menu lists it no more.
    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": pin}),
    );
    let hiding = view(&doc, 0, 1);
    assert_eq!(count(&hiding["gone"]), 0, "{hiding}");
    assert_eq!(count(&hiding["warnings"]), 0, "{hiding}");
    assert_eq!(
        hiding["hidden_placement_names"][0]["gone"], true,
        "{hiding}"
    );
    assert!(count(&view(&doc, 1, 4)["gone"]) > 0);
    undo(&mut doc);

    // Shown again, the file says nothing of it.
    command(&mut doc, edit(1, json!({"hidden_placements": []})));
    assert!(!doc.to_json().contains("hidden_placements"));
    assert!(cap(&doc, 0, 1));
}

#[test]
fn the_bill_of_materials_and_its_balloons_stay() {
    let (mut doc, [plate, _, pin]) = assembly();
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "parts_list", "at": [380, 280], "balloons": true}),
    );
    let list = added["annotation"].clone();
    let annotation = |doc: &Document<MockKernel>, id: &Value| {
        sheet(doc, 0)["annotations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == *id)
            .cloned()
            .unwrap_or_else(|| panic!("no annotation {id}"))
    };
    let drawn = |doc: &Document<MockKernel>, id: &Value| {
        let group = format!("A{id}");
        sheet(doc, 0)["groups"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["id"] == group.as_str())
    };
    let balloon = added["balloons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| annotation(&doc, b)["picks"][0]["occurrence"] == pin.as_str())
        .cloned()
        .unwrap_or_else(|| panic!("no balloon on the pin: {added}"));
    let rows = annotation(&doc, &list)["label"].clone();
    assert_eq!(rows, "1 Pin x1; 2 Plate x2");
    let was = annotation(&doc, &balloon);
    assert!(drawn(&doc, &balloon));

    // The pin and one plate hidden in that view: the rows and their
    // numbers as they were; the pin's balloon kept, not broken, not drawn.
    command(
        &mut doc,
        edit(
            1,
            json!({"hide_placements": [{"occurrence": pin}, {"occurrence": plate}]}),
        ),
    );
    assert_eq!(annotation(&doc, &list)["label"], rows);
    let kept = annotation(&doc, &balloon);
    assert_eq!(kept["broken"], false, "{kept}");
    assert_eq!(kept["shown"], false, "{kept}");
    assert_eq!(
        kept["hidden"], false,
        "its own switch is not touched: {kept}"
    );
    assert_eq!(kept["picks"], was["picks"]);
    assert!(!drawn(&doc, &balloon));
    let shown = view(&doc, 0, 1);
    assert_eq!(count(&shown["warnings"]), 0, "{shown}");
    // Nothing new is put on a hidden body.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "balloon",
               "picks": [was["picks"][0]], "at": [250, 250]}),
    );
    assert!(error.contains("the view hides the body"), "{error}");

    // Shown again: the balloon is back as it was.
    command(&mut doc, edit(1, json!({"hidden_placements": []})));
    assert!(drawn(&doc, &balloon));
    let back = annotation(&doc, &balloon);
    assert_eq!((&back["label"], &back["at"]), (&was["label"], &was["at"]));
}

#[test]
fn exports_leave_out_what_a_view_hides() {
    let (mut doc, [_, _, pin]) = assembly();
    let dir = mitcad_model::testing::unique_temp_dir("hidden-placements-6258");
    // The lines each kind of file draws of the first sheet.
    let exported = |doc: &mut Document<MockKernel>, name: &str| -> [usize; 3] {
        ["svg", "dxf", "pdf"].map(|kind| {
            let path = dir.join(format!("{name}.{kind}"));
            command(
                doc,
                json!({"cmd": "export_drawing", "drawing": "D1", "sheet": 0,
                       "path": path.to_string_lossy()}),
            );
            match kind {
                "svg" => {
                    let svg = std::fs::read_to_string(&path).unwrap();
                    svg.matches("<line ").count() + svg.matches("<polyline ").count()
                }
                "dxf" => mitcad_dxf::read_file(&path)
                    .unwrap()
                    .on_layers(&["VISIBLE".to_owned()])
                    .entities
                    .len(),
                _ => String::from_utf8_lossy(&std::fs::read(&path).unwrap())
                    .matches(" l")
                    .count(),
            }
        })
    };
    let before = exported(&mut doc, "before");
    command(
        &mut doc,
        edit(2, json!({"hide_placements": [{"occurrence": pin}]})),
    );
    let one = exported(&mut doc, "one");
    command(
        &mut doc,
        edit(
            2,
            json!({"hide_placements": [{"occurrence": pin}], "in_views": "all"}),
        ),
    );
    let all = exported(&mut doc, "all");
    for k in 0..3 {
        assert!(
            before[k] > one[k] && one[k] > all[k] && all[k] > 0,
            "{before:?} {one:?} {all:?}"
        );
    }
    command(
        &mut doc,
        edit(
            2,
            json!({"show_placements": [{"occurrence": pin}], "in_views": "all"}),
        ),
    );
    assert_eq!(exported(&mut doc, "back"), before);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn sections_and_details_hide_on_their_own() {
    let (mut doc, [_, _, pin]) = design();
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    add_view(
        &mut doc,
        json!({"type": "base", "direction": "top", "at": [130, 200], "scale": "1:1"}),
    );
    // A section through the pin along x, and a detail of the pin.
    let [a, b] = [[-10.0, 45.0, 0.0], [120.0, 45.0, 0.0]].map(|p| on_sheet(&doc, 0, 1, p));
    let section = add_view(
        &mut doc,
        json!({"type": "section", "parent": 1, "line": [a, b]}),
    );
    let center = on_sheet(&doc, 0, 1, [105.0, 45.0, 0.0]);
    let at = [340.0, 220.0];
    let detail = add_view(
        &mut doc,
        json!({"type": "detail", "parent": 1, "center": center, "radius": 8, "at": at}),
    );
    let in_section = |doc: &Document<MockKernel>| parts(doc, 0, section)[2];
    let round = [[at[0] - 40.0, at[1] - 40.0], [at[0] + 40.0, at[1] + 40.0]];
    let in_detail =
        |doc: &Document<MockKernel>| view_lines(doc, 0).iter().any(|l| inside(l, round));
    assert!(in_section(&doc) && in_detail(&doc) && parts(&doc, 0, 1)[2]);

    let target = json!({"hide_placements": [{"occurrence": pin}]});
    command(&mut doc, edit(section, target.clone()));
    assert!(!in_section(&doc) && in_detail(&doc) && parts(&doc, 0, 1)[2]);
    undo(&mut doc);
    command(&mut doc, edit(detail, target.clone()));
    assert!(in_section(&doc) && !in_detail(&doc) && parts(&doc, 0, 1)[2]);
    undo(&mut doc);
    // Hidden in the view they are made from, they still draw it.
    command(&mut doc, edit(1, target));
    assert!(in_section(&doc) && in_detail(&doc) && !parts(&doc, 0, 1)[2]);
}

#[test]
fn an_exploded_part_hidden_takes_its_trail_with_it() {
    let (mut doc, [_, _, pin]) = design();
    command(
        &mut doc,
        json!({"cmd": "add_explode_view", "steps": [
            {"occurrences": ["Pin:1"], "distance": 60, "direction": "x"}]}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    add_view(
        &mut doc,
        json!({"type": "base", "direction": "top", "at": [150, 180], "scale": "1:1",
               "explode": "Explode1"}),
    );
    let trails = |doc: &Document<MockKernel>| {
        sheet(doc, 0)["groups"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["class"] == "view")
            .flat_map(|g| g["items"].as_array().unwrap().clone())
            .filter(|i| i["pen"] == "phantom")
            .count()
    };
    assert_eq!(trails(&doc), 1);
    command(
        &mut doc,
        edit(1, json!({"hide_placements": [{"occurrence": pin}]})),
    );
    assert_eq!(trails(&doc), 0);
    assert_eq!(parts(&doc, 0, 1), NO_PIN);
    undo(&mut doc);
    assert_eq!(trails(&doc), 1);
}

#[test]
fn the_body_under_a_point_is_named_with_its_component() {
    let (mut doc, [plate, _, pin]) = assembly();
    let at = |doc: &Document<MockKernel>, p: [f64; 3], picked: Value| {
        query(
            doc,
            json!({"query": "drawing_body_at", "drawing": "D1", "view": 1,
                   "at": on_sheet(doc, 0, 1, p), "picked": picked}),
        )
    };
    let own = json!({"body": "F4.b0", "occurrence": pin});
    let plate_body = json!({"body": "F2.b0", "occurrence": plate});
    // Beside the pin's side.
    let found = at(&doc, [109.5, 45.0, 20.0], json!([]));
    assert_eq!(found["body"], "F4.b0", "{found}");
    assert_eq!(found["occurrence"], pin.as_str(), "{found}");
    assert_eq!(found["occurrence_name"], "Pin:1", "{found}");
    assert_eq!(
        found["name"],
        doc.body_name("F4.b0".parse::<BodyUid>().unwrap()),
        "{found}"
    );
    assert_eq!(found["bodies"], json!([own]), "{found}");
    assert_eq!(found["components"], json!([{"occurrence": pin}]), "{found}");
    assert_eq!(
        found["other_views"],
        json!({"bodies": 3, "components": 3}),
        "{found}"
    );
    // In the middle of the plate's face, clear of its edges.
    let found = at(&doc, [20.0, 15.0, 5.0], json!([]));
    assert_eq!(found["body"], "F2.b0", "{found}");
    assert_eq!(found["occurrence"], plate.as_str(), "{found}");
    // Clear of every part.
    assert_eq!(at(&doc, [20.0, 45.0, 0.0], json!([]))["body"], Value::Null);
    // One of several picked bodies: all of them; another body: itself.
    let picked = json!([plate_body, own, own]);
    let found = at(&doc, [109.5, 45.0, 20.0], picked);
    assert_eq!(found["bodies"], json!([plate_body, own]), "{found}");
    assert_eq!(
        found["components"],
        json!([{"occurrence": plate}, {"occurrence": pin}]),
        "{found}"
    );
    let found = at(&doc, [109.5, 45.0, 20.0], json!([plate_body]));
    assert_eq!(found["bodies"], json!([own]), "{found}");

    // Hidden in every other view: none of them shows it.
    command(
        &mut doc,
        edit(
            1,
            json!({"hide_placements": [{"occurrence": pin}], "in_views": "others"}),
        ),
    );
    let found = at(&doc, [109.5, 45.0, 20.0], json!([]));
    assert_eq!(
        found["other_views"],
        json!({"bodies": 0, "components": 0}),
        "{found}"
    );
    // Hidden here: nothing lies there.
    command(
        &mut doc,
        edit(1, json!({"hide_placements": [{"occurrence": pin}]})),
    );
    let found = at(&doc, [109.5, 45.0, 20.0], json!([]));
    assert_eq!(found["body"], Value::Null, "{found}");
}

#[test]
fn what_cannot_be_hidden_or_shown_is_refused_in_words() {
    let (mut doc, [_, _, pin]) = assembly();
    let depth = doc.undo_depth();
    for (fields, words) in [
        (
            json!({"hide_placements": [{"body": "F9.b0"}]}),
            "the view does not show that body",
        ),
        (
            json!({"hide_placements": [{"occurrence": "O99"}]}),
            "the view does not show that component",
        ),
        (
            json!({"show_placements": [{"occurrence": pin}]}),
            "the view does not hide that component",
        ),
        (json!({"hide_placements": [{}]}), "a body or an occurrence"),
        (
            json!({"in_views": "all"}),
            "with what to hide or show in them",
        ),
        (
            json!({"hidden_placements": [], "hide_placements": [{"occurrence": pin}]}),
            "not both",
        ),
    ] {
        let error = refused(&mut doc, edit(1, fields.clone()));
        assert!(error.contains(words), "{fields}: {error}");
    }
    assert_eq!(doc.undo_depth(), depth);
    assert_eq!(four(&doc), [ALL; 4]);
}

#[test]
fn a_flat_pattern_s_view_hides_no_bodies() {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
              "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
              "bend_relief": {"type": "round", "width": 1, "depth": 3},
              "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 40, "height": 20},
            {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
              "profiles": [{"sketch": "F2", "region": R}]}},
            {"cmd": "add_drawing", "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
             "subject": {"type": "flat_pattern", "body": "F3.b0"}, "at": [150, 150], "scale": "1:1"},
        ]),
    );
    let error = refused(
        &mut doc,
        edit(1, json!({"hide_placements": [{"body": "F3.b0"}]})),
    );
    assert!(error.contains("a view of a Flat Pattern"), "{error}");
    let found = query(
        &doc,
        json!({"query": "drawing_body_at", "drawing": "D1", "view": 1, "at": [150, 150]}),
    );
    assert_eq!(found["body"], Value::Null, "{found}");
}
