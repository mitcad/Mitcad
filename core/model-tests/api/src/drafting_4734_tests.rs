// SPDX-License-Identifier: MIT
//! A drawing's model space and its sheets' paper spaces (mitcad#4734):
//! `drafting_add`, `drafting_modify` and `drafting_erase` one undo step
//! each, `drafting_pick` and `drafting_query` by the space's index; a
//! model space viewport saved and read again, in a design of one file and
//! in a project's chunk files; a sheet's lines and arcs of a design of
//! before moved into its paper space, looking the same, its text notes
//! left as they are (a sheet never kept texts or hatches of its own).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::MemoryStore;
use mitcad_model::drafting::save::ChunkStore;
use mitcad_model::file::drafting_references;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// A design with one drawing, D1, and no 3D view.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// The entities of a space (the model space without `sheet`) in a large
/// window, by handle.
fn entities(doc: &Document<MockKernel>, sheet: Option<usize>) -> Vec<Value> {
    let mut q = json!({"query": "drafting_query", "drawing": "D1",
                       "window": [[-1000, -1000], [1000, 1000]]});
    if let Some(si) = sheet {
        q["sheet"] = json!(si);
    }
    query(doc, q)["entities"].as_array().unwrap().clone()
}

fn entity(doc: &Document<MockKernel>, handle: &Value) -> Value {
    entities(doc, None)
        .into_iter()
        .find(|e| e["handle"] == *handle)
        .unwrap_or_else(|| panic!("no entity {handle}"))
}

#[test]
fn drafting_commands_are_one_undo_step_each() {
    let mut doc = drawing();
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "CIRCLE", "layer": "0", "center": [50, 20], "radius": 10}
        ]}),
    );
    let handles = added["handles"].as_array().unwrap().clone();
    assert_eq!(handles.len(), 2, "{added}");
    assert_ne!(handles[0], handles[1]);
    assert_eq!(
        undo_label(&doc),
        "Add 2 entities to the model space of Drawing1"
    );
    assert_eq!(entities(&doc, None).len(), 2);
    assert_eq!(entity(&doc, &handles[0])["type"], "LINE");
    assert_eq!(entity(&doc, &handles[1])["type"], "CIRCLE");

    // Picked by the index: the line near its middle, nothing far away.
    let picked = query(
        &doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [50, 0.2], "tolerance": 0.5}),
    );
    assert_eq!(picked["entity"]["handle"], handles[0], "{picked}");
    assert!(picked["distance"].as_f64().unwrap() <= 0.5);
    let none = query(
        &doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [500, 500], "tolerance": 0.5}),
    );
    assert!(none["entity"].is_null(), "{none}");
    // A window inside the circle's box, across its top, finds the circle
    // crossing it only. (One wholly inside the circle crosses none of its
    // curve, and so finds nothing.)
    let window = json!({"query": "drafting_query", "drawing": "D1",
                        "window": [[45, 25], [55, 30]]});
    assert_eq!(query(&doc, window.clone())["entities"], json!([]));
    let mut crossing = window;
    crossing["crossing"] = json!(true);
    let crossed = query(&doc, crossing)["entities"].clone();
    assert_eq!(crossed.as_array().unwrap().len(), 1, "{crossed}");
    assert_eq!(crossed[0]["handle"], handles[1]);

    command(
        &mut doc,
        json!({"cmd": "drafting_modify", "drawing": "D1", "entities": [
            {"handle": handles[0], "type": "LINE", "start": [0, 0], "end": [50, 0]}
        ]}),
    );
    assert_eq!(
        undo_label(&doc),
        "Edit an entity of the model space of Drawing1"
    );
    assert_eq!(entity(&doc, &handles[0])["end"], json!([50.0, 0.0]));
    // The layer it had is kept.
    assert_eq!(
        entity(&doc, &handles[0])["layer"],
        entity(&doc, &handles[1])["layer"]
    );

    let erased = command(
        &mut doc,
        json!({"cmd": "drafting_erase", "drawing": "D1", "handles": [handles[1]]}),
    );
    assert_eq!(erased["erased"], 1);
    assert_eq!(
        undo_label(&doc),
        "Erase an entity of the model space of Drawing1"
    );
    assert_eq!(entities(&doc, None).len(), 1);

    // Each was one step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(entities(&doc, None).len(), 2);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(entity(&doc, &handles[0])["end"], json!([100.0, 0.0]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(entities(&doc, None).is_empty());
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(entities(&doc, None).len(), 2);
}

#[test]
fn drafting_commands_refuse_what_the_space_lacks() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 0]}
        ]}),
    );
    for (cmd, words) in [
        (
            json!({"cmd": "drafting_add", "drawing": "D1", "entities": []}),
            "needs entities",
        ),
        (
            json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
                {"type": "LINE", "layer": "No such layer", "start": [0, 0], "end": [1, 0]}
            ]}),
            "no layer",
        ),
        (
            json!({"cmd": "drafting_add", "drawing": "D1", "entities": [{"type": "NO_SUCH"}]}),
            "not an entity",
        ),
        (
            json!({"cmd": "drafting_add", "drawing": "D1", "sheet": 5, "entities": [
                {"type": "LINE", "start": [0, 0], "end": [1, 0]}
            ]}),
            "no sheet 5",
        ),
        (
            json!({"cmd": "drafting_modify", "drawing": "D1", "entities": [
                {"handle": "FFFFF", "type": "LINE", "start": [0, 0], "end": [1, 0]}
            ]}),
            "no entity FFFFF",
        ),
        (
            json!({"cmd": "drafting_erase", "drawing": "D1", "handles": ["FFFFF"]}),
            "no entity FFFFF",
        ),
    ] {
        let error = refusal(&mut doc, cmd);
        assert!(error.contains(words), "{error}");
    }
    // Nothing changed.
    assert_eq!(entities(&doc, None).len(), 1);
}

#[test]
fn a_sheets_lines_are_entities_of_its_paper_space() {
    let mut doc = drawing();
    let line = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "line", "sheet": 0,
               "points": [[20, 20], [60, 20]], "pen": "thick"}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let paper = entities(&doc, Some(0));
    assert_eq!(paper.len(), 1, "{paper:?}");
    assert_eq!(paper[0]["type"], "LINE");
    assert_eq!(paper[0]["handle"], format!("{line:X}").as_str());
    assert_eq!(paper[0]["lineweight"], 35);
    // The model space has none of it.
    assert!(entities(&doc, None).is_empty());
    // One drawn with drafting_add on the sheet is one of its items too.
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "sheet": 0, "entities": [
            {"type": "LINE", "start": [20, 40], "end": [60, 40]}
        ]}),
    );
    assert_eq!(
        undo_label(&doc),
        "Add an entity to the paper space of Sheet1 of Drawing1"
    );
    let id = u64::from_str_radix(added["handles"][0].as_str().unwrap(), 16).unwrap();
    assert_ne!(id, line);
    let answer = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    let groups = answer["sheets"][0]["groups"].as_array().unwrap();
    assert!(
        groups.iter().any(|g| g["id"] == format!("A{id}").as_str()),
        "{groups:?}"
    );
}

#[test]
fn a_model_space_viewport_is_saved_and_read_again() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "LINE", "start": [-50, 10], "end": [150, 10]},
            {"type": "ARC", "center": [50, 25], "radius": 10,
             "start_angle": 0.0, "end_angle": 3.0}
        ]}),
    );
    let subject = json!({"type": "model_space",
                         "window": {"min": [0.0, -5.0], "max": [100.0, 40.0]},
                         "scale": 0.5});
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": subject.clone(), "at": [200, 150]}),
    );
    // A scale of its own is refused: the subject has it.
    let error = refusal(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": subject.clone(), "scale": "1:1"}),
    );
    assert!(error.contains("subject's `scale`"), "{error}");
    let drawn = query(&doc, json!({"query": "drawing", "drawing": "D1"}));

    // A design of one file: the entities in the file.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["drawings"][0]["sheets"][0]["views"][0]["subject"],
        subject
    );
    let chunks = file["drawings"][0]["drafting"]["model"].as_array().unwrap();
    assert!(
        chunks.iter().all(|c| c["entities"].is_array()),
        "{chunks:?}"
    );
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(
        query(&loaded, json!({"query": "drawing", "drawing": "D1"})),
        drawn
    );

    // In a project: the entities in chunk files, read on open.
    let store = MemoryStore::default();
    let project = doc.to_project_json(&store).unwrap();
    let references = drafting_references(&project).unwrap();
    assert!(!references.is_empty());
    for sha256 in &references {
        assert!(store.drafting().contains(sha256).unwrap(), "{sha256}");
    }
    let file: Value = serde_json::from_str(&project).unwrap();
    let chunks = file["drawings"][0]["drafting"]["model"].as_array().unwrap();
    assert!(
        chunks
            .iter()
            .all(|c| c["sha256"].is_string() && c.get("entities").is_none()),
        "{chunks:?}"
    );
    let opened = Document::from_json_in(&project, &store, MockKernel::default()).unwrap();
    assert_eq!(
        query(&opened, json!({"query": "drawing", "drawing": "D1"})),
        drawn
    );
    assert_eq!(entities(&opened, None).len(), 3);
    // Saved again unchanged: no chunk file written.
    let written = store.drafting().written();
    assert_eq!(opened.to_project_json(&store).unwrap(), project);
    assert_eq!(store.drafting().written(), written);
}

/// A sheet's `groups` in the `drawing` query by annotation id.
fn items(doc: &Document<MockKernel>, id: u64) -> Value {
    let answer = query(doc, json!({"query": "drawing", "drawing": "D1"}));
    answer["sheets"][0]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .unwrap_or_else(|| panic!("no group of {id}: {answer}"))["items"]
        .clone()
}

#[test]
fn a_sheets_lines_and_arcs_of_before_move_into_its_paper_space_and_look_the_same() {
    // Drawn now: the items in the paper space.
    let mut now = drawing();
    let line = command(
        &mut now,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "line", "sheet": 0,
               "points": [[20, 20], [60, 20]], "pen": "thick"}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let arc = command(
        &mut now,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "arc", "sheet": 0,
               "points": [[65, 110], [75, 110], [65, 120]], "pattern": "dashed"}),
    )["annotation"]
        .as_u64()
        .unwrap();

    // The same items in a file of before: in the sheet's sketch.
    let mut old: Value = serde_json::from_str(&drawing().to_json()).unwrap();
    old["drawings"][0]["sheets"][0]["sketch"] = json!([
        {"type": "line", "id": 1, "from": [20.0, 20.0], "to": [60.0, 20.0], "pen": "thick"},
        {"type": "arc", "id": 2, "center": [65.0, 110.0], "radius": 10.0, "start": 0.0,
         "end": std::f64::consts::FRAC_PI_2, "pen": "hidden"}
    ]);
    let upgraded = Document::from_json(&old.to_string(), MockKernel::default()).unwrap();
    assert_eq!(items(&upgraded, 1), items(&now, line));
    assert_eq!(items(&upgraded, 2), items(&now, arc));
    let paper = entities(&upgraded, Some(0));
    let types: Vec<&Value> = paper.iter().map(|e| &e["type"]).collect();
    assert_eq!(types, [&json!("LINE"), &json!("ARC")], "{paper:?}");

    // Written in the paper space, no longer in the sketch; read again the
    // same.
    let saved = upgraded.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert!(file["drawings"][0]["sheets"][0].get("sketch").is_none());
    assert!(file["drawings"][0]["sheets"][0]["paper"].is_string());
    let again = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(again.to_json(), saved);
    assert_eq!(items(&again, 1), items(&now, line));
}

/// A sheet's own items of before were lines and arcs only: a text on a
/// sheet has been one of its notes and a hatch an item of a view since
/// they came (mitcad#729, mitcad#3323), and a sheet that kept one was
/// refused. Such a file is refused as before, with the same words, its
/// items left where they were; a design of before with a sheet's lines,
/// arcs and a text note opens with the note where it was and the lines and
/// arcs in the paper space, looking the same as one drawn now.
#[test]
fn a_sheet_of_before_kept_lines_and_arcs_its_texts_were_notes() {
    for (item, words) in [
        (
            json!({"type": "text", "id": 3, "text": "NOTE", "at": [10.0, 10.0]}),
            "a text on the sheet is one of its notes",
        ),
        (
            json!({"type": "hatch", "id": 3, "at": [10.0, 10.0]}),
            "a hatch is drawn in a view",
        ),
    ] {
        let mut old: Value = serde_json::from_str(&drawing().to_json()).unwrap();
        old["drawings"][0]["sheets"][0]["sketch"] = json!([
            {"type": "line", "id": 1, "from": [20.0, 20.0], "to": [60.0, 20.0]},
            item
        ]);
        let error = Document::from_json(&old.to_string(), MockKernel::default())
            .err()
            .unwrap_or_else(|| panic!("a sheet's {words}: not refused"))
            .to_string();
        assert!(error.contains(words), "{error}");
    }

    // Drawn now: a line, an arc and a text note on the sheet.
    let mut now = drawing();
    let note = json!({"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 0,
                      "items": {"notes": [{"id": 9, "text": "KEEP CLEAR", "at": [80, 60]}],
                                "anchor": [80, 60]},
                      "at": [80, 60]});
    command(&mut now, note.clone());
    let line = command(
        &mut now,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "line", "sheet": 0,
               "points": [[20, 20], [60, 20]], "pen": "thick"}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let arc = command(
        &mut now,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "arc", "sheet": 0,
               "points": [[65, 110], [75, 110], [65, 120]], "pattern": "dashed"}),
    )["annotation"]
        .as_u64()
        .unwrap();

    // The same in a file of before: the note as it is, the lines and arcs
    // in the sheet's sketch, with the numbers they have when drawn now.
    let mut base = drawing();
    command(&mut base, note);
    let mut old: Value = serde_json::from_str(&base.to_json()).unwrap();
    old["drawings"][0]["sheets"][0]["sketch"] = json!([
        {"type": "line", "id": line, "from": [20.0, 20.0], "to": [60.0, 20.0], "pen": "thick"},
        {"type": "arc", "id": arc, "center": [65.0, 110.0], "radius": 10.0, "start": 0.0,
         "end": std::f64::consts::FRAC_PI_2, "pen": "hidden"}
    ]);
    let upgraded = Document::from_json(&old.to_string(), MockKernel::default()).unwrap();
    assert_eq!(items(&upgraded, line), items(&now, line));
    assert_eq!(items(&upgraded, arc), items(&now, arc));
    // The note is a note of the sheet in both, drawn the same; only the
    // lines and arcs are entities of the paper space.
    let notes = |doc: &Document<MockKernel>| -> Vec<Value> {
        let answer = query(doc, json!({"query": "drawing", "drawing": "D1"}));
        answer["sheets"][0]["groups"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g.to_string().contains("KEEP CLEAR"))
            .map(|g| g["items"].clone())
            .collect()
    };
    assert_eq!(notes(&upgraded).len(), 1);
    assert_eq!(notes(&upgraded), notes(&now));
    let paper = entities(&upgraded, Some(0));
    let types: Vec<&Value> = paper.iter().map(|e| &e["type"]).collect();
    assert_eq!(types, [&json!("LINE"), &json!("ARC")], "{paper:?}");
}
