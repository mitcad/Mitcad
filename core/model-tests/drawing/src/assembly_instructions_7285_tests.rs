// SPDX-License-Identifier: MIT
//! Assembly instructions (mitcad#7285) of a small cabinet with screws, on
//! the mock kernel: the pages and what is on them, the parts page beside
//! the Bill of Materials, fasteners at 1:1; the pages after the design and
//! its exploded view change, with what the user did on them; undo and redo;
//! saved and opened again.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::file::MemoryStore;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::def::{Drawing, DrawingSheet, ViewKind};
use mitcad_model_drawing::instructions_def::{InstructionPage, PageKind};

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const V1: &str = "1111111111111111111111111111111111111111";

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
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A sketch's rectangle extruded into a new body in the active component.
fn solid(doc: &mut Document<MockKernel>, size: [f64; 3]) {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(
        doc,
        json!([
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": size[0],
             "height": size[1]},
            {"cmd": "add_feature", "def": {"type": "extrude",
              "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": size[2]}, "operation": "new_body"}},
        ]),
    );
}

fn board(doc: &mut Document<MockKernel>, name: &str, at: [f64; 3], size: [f64; 3]) {
    command(
        doc,
        json!({"cmd": "create_component", "name": name, "transform": {"translation": at}}),
    );
    solid(doc, size);
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
}

/// A library of one screw, 8 x 8 x 30 mm, a standard part.
struct Screws(String);

impl LinkResolver for Screws {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        Ok(LibrarySource {
            text: self.0.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-screws".to_owned(),
            url: "https://example.org/screws.git".to_owned(),
            library_name: "Test screws".to_owned(),
            component: request.component.clone(),
            authors: Vec::new(),
            path: "screws/screw.mitcad".to_owned(),
            name: "Screw".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Screw 5 x 30".to_owned(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: true,
            parts: Vec::new(),
        })
    }
}

/// A cabinet of two sides (one component), a shelf and a top held by four
/// screws, taken apart in the order the screws, the top, the shelf and the
/// second side: the instructions start with that side and end with the
/// screws.
fn cabinet() -> Document<MockKernel> {
    let mut screw = Document::new(MockKernel::default());
    solid(&mut screw, [8.0, 8.0, 30.0]);
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Screws(screw.to_json()))));
    board(&mut doc, "Side", [0.0; 3], [18.0, 300.0, 700.0]);
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "Side:1",
               "transform": {"translation": [582, 0, 0]}}),
    );
    board(&mut doc, "Shelf", [18.0, 0.0, 341.0], [564.0, 300.0, 18.0]);
    board(&mut doc, "Top", [0.0, 0.0, 700.0], [600.0, 300.0, 18.0]);
    let inserted = command(
        &mut doc,
        json!({"cmd": "insert_component", "transform": {"translation": [5, 50, 690]},
               "library": {"id": "test-screws", "url": "https://example.org/screws.git",
                           "rev": V1, "component": "screw"}}),
    );
    let first = inserted["occurrence"].as_str().unwrap().to_owned();
    let mut screws = vec![first.clone()];
    for at in [[5, 240, 690], [587, 50, 690], [587, 240, 690]] {
        let copy = command(
            &mut doc,
            json!({"cmd": "copy_occurrence", "occurrence": first,
                   "transform": {"translation": at}}),
        );
        screws.push(copy["occurrence"].as_str().unwrap().to_owned());
    }
    command(
        &mut doc,
        json!({"cmd": "add_explode_view", "steps": [
            {"name": "Fasten the top", "occurrences": screws, "distance": 100, "direction": "z",
             "note": "Tighten by hand first."},
            {"name": "Top:1", "occurrences": ["Top:1"], "distance": 200, "direction": "z"},
            {"occurrences": ["Shelf:1"], "distance": 400, "direction": "-y"},
            {"occurrences": ["Side:2"], "distance": 300, "direction": "x"}]}),
    );
    doc
}

fn make(doc: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut out = json!({"cmd": "add_assembly_instructions", "explode": "Explode1"});
    for (k, v) in fields.as_object().unwrap() {
        out[k] = v.clone();
    }
    command(doc, out)
}

fn edit(doc: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut out = json!({"cmd": "edit_explode_view", "name": "Explode1"});
    for (k, v) in fields.as_object().unwrap() {
        out[k] = v.clone();
    }
    command(doc, out)
}

fn drawing(doc: &Document<MockKernel>) -> &Drawing {
    doc.find_drawing("D1").unwrap()
}

fn names(doc: &Document<MockKernel>) -> Vec<&str> {
    let sheets = drawing(doc).sheets.iter();
    sheets.map(|s| s.name.as_str()).collect()
}

fn page(sheet: &DrawingSheet) -> &InstructionPage {
    sheet.page.as_ref().unwrap()
}

/// A text of a page as it stands on the sheet, by its key.
fn text<'a>(sheet: &'a DrawingSheet, key: &str) -> Option<&'a str> {
    let id = page(sheet).texts.iter().find(|t| t.key == key)?.id;
    let note = sheet.notes.iter().find(|n| n.id == id)?;
    Some(note.text.as_str())
}

/// The texts of a page whose key ends so, sorted.
fn texts<'a>(sheet: &'a DrawingSheet, what: &str) -> Vec<&'a str> {
    let keys = page(sheet).texts.iter().map(|t| t.key.as_str());
    let mut out: Vec<&str> = keys
        .filter(|k| k.ends_with(what))
        .filter_map(|k| text(sheet, k))
        .collect();
    out.sort_unstable();
    out
}

/// The identity of the explode view's step at an index.
fn id(doc: &Document<MockKernel>, index: usize) -> u32 {
    doc.explode_view("Explode1").unwrap().steps[index].id
}

/// A note of the user's own on a sheet; its id.
fn add_note(doc: &mut Document<MockKernel>, sheet: usize, words: &str) -> u64 {
    command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "sheet": sheet,
               "at": [30, 40], "text": words}),
    )["annotation"]
        .as_u64()
        .unwrap()
}

/// The name of the sheet a note is on.
fn sheet_of(doc: &Document<MockKernel>, note: u64) -> Option<&str> {
    let sheets = &drawing(doc).sheets;
    let sheet = sheets
        .iter()
        .find(|s| s.notes.iter().any(|n| u64::from(n.id) == note))?;
    Some(sheet.name.as_str())
}

#[test]
fn a_cabinets_instructions_have_a_cover_its_parts_and_a_page_a_step() {
    let mut doc = cabinet();
    let depth = doc.undo_depth();
    let made = make(&mut doc, json!({}));
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(made["drawing"], "D1");
    let name = made["name"].as_str().unwrap();
    assert!(name.ends_with(" Instructions"), "{made}");
    assert_eq!(
        names(&doc),
        [
            "Cover",
            "Parts needed",
            "Step 1",
            "Step 2",
            "Step 3",
            "Step 4"
        ]
    );
    let kinds: Vec<&str> = made["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["page"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["cover", "parts", "steps", "steps", "steps", "steps"]
    );

    // Each step with what it adds, the last thing taken apart first.
    let adds: Vec<String> = made["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let parts = s["components"].as_array().unwrap().iter();
            let parts: Vec<String> = parts
                .map(|c| format!("{} {}", c["count"], c["name"].as_str().unwrap()))
                .collect();
            format!("{} on {}: {}", s["step"], s["sheet"], parts.join(", "))
        })
        .collect();
    assert_eq!(adds[0], "1 on 2: 1 Side");
    assert_eq!(adds[1], "2 on 3: 1 Shelf");
    assert_eq!(adds[2], "3 on 4: 1 Top");
    assert!(adds[3].starts_with("4 on 5: 4 Screw"), "{adds:?}");

    // A4 portrait pages without a frame, a title block or dimensions, each
    // with its number.
    let query = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    assert_eq!(query["instructions"]["explode"], "Explode1");
    for (i, sheet) in query["sheets"].as_array().unwrap().iter().enumerate() {
        assert_eq!(
            (&sheet["width"], &sheet["height"]),
            (&json!(210.0), &json!(297.0))
        );
        assert_eq!(sheet["template"]["show_title_block"], false);
        assert_eq!(sheet["template"]["show_frame"], false);
        assert_eq!(
            text(&drawing(&doc).sheets[i], "page"),
            Some("Page {sheet_number}")
        );
    }
    assert_eq!(
        query["sheets"][2]["page"],
        json!({"kind": "steps", "steps": [1], "gone": false})
    );

    // The screws' page: their name and note; the step of the top alone,
    // named as its component, has no name.
    let steps = &drawing(&doc).sheets[2..];
    let key = |index: usize, what: &str| format!("step/{}/{what}", id(&doc, index));
    assert_eq!(text(&steps[3], &key(0, "number")), Some("Step 4"));
    assert_eq!(text(&steps[3], &key(0, "name")), Some("Fasten the top"));
    assert_eq!(
        text(&steps[3], &key(0, "note")),
        Some("Tighten by hand first.")
    );
    assert_eq!(text(&steps[2], &key(1, "name")), None);
    assert_eq!(texts(&steps[3], "/count"), ["4 x"]);
    assert_eq!(page(&steps[3]).boxes.len(), 1);

    // Every picture one direction and one scale; a detail where the parts
    // are small on paper, and only there.
    let mut scales = Vec::new();
    for sheet in steps {
        let made = &page(sheet).views[0];
        let view = sheet.view(made.id).unwrap();
        assert!(matches!(view.kind, ViewKind::Base { .. }));
        scales.push(view.scale.unwrap());
        let details = page(sheet)
            .views
            .iter()
            .filter(|v| v.key.ends_with("/detail"));
        let details: Vec<f64> = details.map(|v| v.scale).collect();
        assert_eq!(
            details.len(),
            usize::from(sheet.name == "Step 4"),
            "{}",
            sheet.name
        );
        assert!(details.iter().all(|s| *s > view.scale.unwrap()));
    }
    assert!(scales.iter().all(|s| *s == scales[0]), "{scales:?}");

    // No picture has its scale written under it, over the texts there: a
    // detail has its letter alone.
    for sheet in &drawing(&doc).sheets {
        for view in &sheet.views {
            let label = sheet.label(view.id);
            match &view.kind {
                ViewKind::Detail { letter, .. } => assert_eq!(label.as_ref(), Some(letter)),
                _ => assert_eq!(label, None, "{}", sheet.name),
            }
        }
    }

    // Undone in one step, and made again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(doc.drawings().is_empty());
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(names(&doc).len(), 6);
}

#[test]
fn the_parts_page_counts_as_the_bill_of_materials() {
    let mut doc = cabinet();
    make(&mut doc, json!({}));
    let bom = query(&doc, json!({"query": "parts_list", "view": "parts"}));
    let mut rows = 0;
    let sheet = &drawing(&doc).sheets[1];
    for row in bom["rows"].as_array().unwrap() {
        let key = |what: &str| format!("part/{}/{what}", row["component"].as_str().unwrap());
        let count = format!("{} x", row["quantity"]);
        assert_eq!(text(sheet, &key("count")), Some(count.as_str()), "{row}");
        let number = format!("No. {}", row["item"].as_str().unwrap());
        assert_eq!(text(sheet, &key("number")), Some(number.as_str()), "{row}");
        rows += 1;
    }
    assert_eq!(rows, 4);
    assert_eq!(texts(sheet, "/count"), ["1 x", "1 x", "2 x", "4 x"]);
    assert_eq!(text(sheet, "heading"), Some("Parts needed"));

    // The screw as large as it is, and the page says so; the boards not.
    assert!(text(sheet, "actual").unwrap().contains("1:1"));
    let actual = page(sheet).views.iter().filter(|v| v.scale == 1.0);
    let actual: Vec<&str> = actual.map(|v| v.key.as_str()).collect();
    assert_eq!(actual.len(), 1, "{actual:?}");
    let component: String = actual[0].trim_start_matches("part/").to_owned();
    let screw = doc
        .assembly()
        .component(component.parse().unwrap())
        .unwrap();
    assert!(screw.library.as_ref().unwrap().not_sectioned);
}

#[test]
fn several_steps_go_on_a_page_without_the_cover_and_the_parts() {
    let mut doc = cabinet();
    let made = make(
        &mut doc,
        json!({"name": "Booklet", "steps_per_page": 4, "cover": false, "parts_page": false,
               "size": "A3", "orientation": "landscape",
               "words": {"step": "Schritt {n}", "count": "{n} Stk."}}),
    );
    assert_eq!(made["name"], "Booklet");
    assert_eq!(names(&doc), ["Schritt 1-4"]);
    let sheet = &drawing(&doc).sheets[0];
    assert_eq!(page(sheet).kind, PageKind::Steps);
    assert_eq!(page(sheet).boxes.len(), 4);
    assert_eq!(
        texts(sheet, "/number")
            .into_iter()
            .filter(|t| t.starts_with("Schritt"))
            .collect::<Vec<_>>(),
        ["Schritt 1", "Schritt 2", "Schritt 3", "Schritt 4"]
    );
    // A word left out is in English.
    assert_eq!(text(sheet, "page"), Some("Page {sheet_number}"));
}

#[test]
fn what_cannot_be_made_is_refused_in_words() {
    let mut doc = cabinet();
    let error = refused(
        &mut doc,
        json!({"cmd": "add_assembly_instructions", "explode": "Explode1", "steps_per_page": 3}),
    );
    assert!(error.contains("1, 2, 4 or 6"), "{error}");
    command(
        &mut doc,
        json!({"cmd": "add_explode_view", "name": "Empty"}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "add_assembly_instructions", "explode": "Empty"}),
    );
    assert!(error.contains("has no steps yet"), "{error}");
    assert!(doc.drawings().is_empty());
}

#[test]
fn the_pages_follow_the_steps_and_keep_what_the_user_added() {
    let mut doc = cabinet();
    make(&mut doc, json!({}));
    // A note on the top's page, its picture moved.
    let note = add_note(&mut doc, 4, "Mind the edge");
    // A page of the Notebook beside it (mitcad#8137).
    command(
        &mut doc,
        json!({"cmd": "add_page", "name": "Glue", "text": "Let it dry for a day."}),
    );
    let placed = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "notebook_page", "sheet": 4,
               "at": [30, 60], "notebook_page": {"page": "N1"}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let picture = page(&drawing(&doc).sheets[4]).views[0].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": picture.id, "move": [5, -7]}),
    );
    let place = |doc: &Document<MockKernel>| {
        let (sheet, view) = drawing(doc).find_view(picture.id).unwrap();
        let made = page(&drawing(doc).sheets[sheet]).views[0].place;
        [view.place[0] - made[0], view.place[1] - made[1]]
    };
    let moved = |p: [f64; 2]| (p[0] - 5.0).abs() < 1e-6 && (p[1] + 7.0).abs() < 1e-6;
    assert!(moved(place(&doc)));

    // A step added: the back goes in before the top. Its page comes in its
    // place and the numbers after it move on, in one undo step.
    board(&mut doc, "Back", [18.0, 290.0, 0.0], [564.0, 10.0, 700.0]);
    let depth = doc.undo_depth();
    edit(
        &mut doc,
        json!({"add_step": {"occurrences": ["Back:1"], "distance": 300, "direction": "y"},
               "at": 2}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(
        names(&doc)[2..],
        ["Step 1", "Step 2", "Step 3", "Step 4", "Step 5"]
    );
    assert_eq!(sheet_of(&doc, note), Some("Step 4"));
    assert!(moved(place(&doc)));
    let back = &drawing(&doc).sheets[4];
    assert_eq!(page(back).steps, [id(&doc, 2)]);
    assert_eq!(texts(&drawing(&doc).sheets[1], "/count").len(), 5);

    // Undone and done again with the design.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(names(&doc).len(), 6);
    assert_eq!(sheet_of(&doc, note), Some("Step 3"));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(names(&doc).len(), 7);
    assert_eq!(sheet_of(&doc, note), Some("Step 4"));

    // Renamed and given a note: on its page.
    let top = id(&doc, 1);
    edit(
        &mut doc,
        json!({"step": 1, "set": {"name": "Lay the top on", "note": "Flush in front."}}),
    );
    let sheet = &drawing(&doc).sheets[5];
    assert_eq!(
        text(sheet, &format!("step/{top}/name")),
        Some("Lay the top on")
    );
    assert_eq!(
        text(sheet, &format!("step/{top}/note")),
        Some("Flush in front.")
    );

    // Moved to be the first thing put in place: its page goes with it.
    edit(&mut doc, json!({"move_step": 1, "to": 4}));
    assert_eq!(sheet_of(&doc, note), Some("Step 1"));
    assert_eq!(page(&drawing(&doc).sheets[2]).steps, [top]);

    // Another step removed: its page goes, and the note stays.
    edit(&mut doc, json!({"remove_step": 1}));
    assert_eq!(names(&doc)[2..], ["Step 1", "Step 2", "Step 3", "Step 4"]);
    assert_eq!(sheet_of(&doc, note), Some("Step 1"));
    assert_eq!(sheet_of(&doc, placed), Some("Step 1"));

    // Its own step removed: the page with the note stays, marked.
    let index = doc
        .explode_view("Explode1")
        .unwrap()
        .step_index(top)
        .unwrap();
    edit(&mut doc, json!({"remove_step": index}));
    let kept = drawing(&doc)
        .sheets
        .iter()
        .position(|s| page(s).gone)
        .unwrap();
    assert!(sheet_of(&doc, note).is_some());
    let told = query(
        &doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": kept}),
    );
    let told = &told["sheets"][kept];
    assert_eq!(told["page"]["gone"], true);
    let warnings = told["warnings"].to_string();
    assert!(
        warnings.contains("gone from the exploded view"),
        "{warnings}"
    );

    // Saved and opened again as it was, and still following.
    let saved = doc.to_json();
    let mut read = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(read.to_json(), saved);
    let count = drawing(&read).sheets.len();
    edit(&mut read, json!({"remove_step": 0}));
    assert_eq!(drawing(&read).sheets.len(), count - 1);
}

#[test]
fn the_pages_follow_the_design_and_nothing_changes_twice() {
    let mut doc = cabinet();
    make(&mut doc, json!({}));
    let before = drawing(&doc).clone();
    // A command that touches nothing they show leaves them as they are.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "gap", "expression": "2 mm"}),
    );
    assert!(*drawing(&doc) == before);

    // A name and a count.
    command(
        &mut doc,
        json!({"cmd": "rename_component", "component": "Shelf", "name": "Middle"}),
    );
    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": "Side:2"}),
    );
    let sheet = &drawing(&doc).sheets[1];
    assert!(texts(sheet, "/name").contains(&"Middle"));
    assert_eq!(texts(sheet, "/count"), ["1 x", "1 x", "1 x", "4 x"]);

    // Texts written anew stay as they were written.
    let made = page(&drawing(&doc).sheets[5]);
    let number = made
        .texts
        .iter()
        .find(|t| t.key.ends_with("/number"))
        .unwrap()
        .id;
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": number,
               "text": "At last"}),
    );
    command(
        &mut doc,
        json!({"cmd": "rename_component", "component": "Middle", "name": "Shelf"}),
    );
    let sheet = &drawing(&doc).sheets[5];
    assert!(sheet.notes.iter().any(|n| n.text == "At last"));
}

#[test]
fn what_the_user_deletes_stays_deleted() {
    let mut doc = cabinet();
    make(&mut doc, json!({}));
    // The cover, the shelf's page, and the name of the last step.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_sheet", "drawing": "D1", "sheet": 3}),
    );
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    assert_eq!(names(&doc), ["Parts needed", "Step 1", "Step 3", "Step 4"]);
    let last = &drawing(&doc).sheets[3];
    let named = page(last)
        .texts
        .iter()
        .find(|t| t.key.ends_with("/name"))
        .unwrap()
        .id;
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": named}),
    );
    command(
        &mut doc,
        json!({"cmd": "rename_component", "component": "Top", "name": "Lid"}),
    );
    assert_eq!(names(&doc), ["Parts needed", "Step 1", "Step 3", "Step 4"]);
    assert!(
        !drawing(&doc).sheets[3]
            .notes
            .iter()
            .any(|n| n.text == "Fasten the top")
    );
}

#[test]
fn a_view_turned_on_its_page_keeps_its_direction() {
    let mut doc = cabinet();
    make(&mut doc, json!({}));
    let view = page(&drawing(&doc).sheets[3]).views[0].id;
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": view, "direction": "iso_top_left"}),
    );
    let turned = drawing(&doc).find_view(view).unwrap().1.kind.clone();
    edit(&mut doc, json!({"step": 2, "set": {"distance": 450}}));
    assert_eq!(drawing(&doc).find_view(view).unwrap().1.kind, turned);
    // The other pages look as they did.
    let other = page(&drawing(&doc).sheets[4]).views[0].id;
    assert_ne!(drawing(&doc).find_view(other).unwrap().1.kind, turned);
}

#[test]
fn a_component_no_step_moves_is_told_of_and_shown_from_the_start() {
    let mut doc = cabinet();
    make(&mut doc, json!({}));
    board(&mut doc, "Foot", [0.0, 0.0, -20.0], [40.0, 40.0, 20.0]);
    let warnings = |doc: &Document<MockKernel>| {
        let drawn = query(
            doc,
            json!({"query": "drawing", "drawing": "D1", "sheet": 2}),
        );
        drawn["sheets"][2]["warnings"].to_string()
    };
    assert!(
        warnings(&doc).contains("moved by no step"),
        "{}",
        warnings(&doc)
    );
    assert_eq!(texts(&drawing(&doc).sheets[1], "/count").len(), 5);
    // Once a step moves it, all is well.
    edit(
        &mut doc,
        json!({"add_step": {"occurrences": ["Foot:1"], "distance": 100, "direction": "-z"}}),
    );
    assert!(!warnings(&doc).contains("moved by no step"));
    // The command that adds one says so.
    let copied = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "Foot:1",
               "transform": {"translation": [560, 0, -20]}}),
    );
    let told = copied["warnings"].to_string();
    assert!(told.contains("moved by no step"), "{copied}");
}
