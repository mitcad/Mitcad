// SPDX-License-Identifier: MIT
//! A parts list's missing balloons, added once (mitcad#3646, GitHub
//! mitcad/Mitcad#1240) on the mock kernel: `edit_drawing_annotation` with
//! `add_missing_balloons` after the design gained rows, the existing
//! balloons left where they are and renumbered with their rows; one balloon
//! per uncovered row, none a second time, one undo step; hidden balloons
//! covering their rows, the new circles clear of every other balloon's;
//! a subassembly put in a part's place, grouped rows, a Reference; rows left
//! without one (no edge, another parts list's number) named; refusals.

use serde_json::{Value, json};

use mitcad_model::Document;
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

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    find(doc, id).unwrap_or_else(|| panic!("no annotation {id}"))
}

fn find(doc: &Document<MockKernel>, id: u64) -> Option<Value> {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
}

/// The ids of the sheet's balloons.
fn balloons(doc: &Document<MockKernel>) -> Vec<u64> {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["type"] == "balloon")
        .map(|a| a["id"].as_u64().unwrap())
        .collect()
}

/// A drawn balloon's circle on the sheet: its centre and radius.
fn circle(doc: &Document<MockKernel>, id: u64) -> ([f64; 2], f64) {
    let groups = sheet(doc)["groups"].clone();
    let group = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .unwrap_or_else(|| panic!("no group of annotation {id}"))
        .clone();
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|i| {
            let arc = i.get("arc")?;
            let c = &arc["center"];
            Some((
                [c[0].as_f64().unwrap(), c[1].as_f64().unwrap()],
                arc["radius"].as_f64().unwrap(),
            ))
        })
        .unwrap_or_else(|| panic!("balloon {id} has no circle: {group}"))
}

/// Whether two circles keep clear of each other.
fn apart(a: ([f64; 2], f64), b: ([f64; 2], f64)) -> bool {
    let d = ((a.0[0] - b.0[0]).powi(2) + (a.0[1] - b.0[1]).powi(2)).sqrt();
    d >= a.1 + b.1 - 1e-6
}

/// Every drawn balloon's circle clear of every other's.
fn assert_apart(doc: &Document<MockKernel>, ids: &[u64]) {
    for (i, a) in ids.iter().enumerate() {
        for b in &ids[i + 1..] {
            let (ca, cb) = (circle(doc, *a), circle(doc, *b));
            assert!(apart(ca, cb), "balloons {a} and {b} overlap: {ca:?} {cb:?}");
        }
    }
}

fn fill(doc: &mut Document<MockKernel>, list: u64) -> Value {
    command(
        doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "add_missing_balloons": true}),
    )
}

fn ids(result: &Value) -> Vec<u64> {
    result["balloons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b.as_u64().unwrap())
        .collect()
}

fn edge_of(doc: &Document<MockKernel>, body: &str) -> String {
    let body: BodyUid = body.parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .find_map(|e| e.name)
        .unwrap()
}

/// Plate (40 x 30 x 5, C1) placed twice and Pin (10 x 10 x 20, C2) once,
/// the drawing's top view of the design at 1:1; the edges listed, so that
/// balloons find their lines. The occurrences and the components.
fn assembly() -> (Document<MockKernel>, [String; 3], [String; 2]) {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().lists_geometry.set(true);
    let plate = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    let second = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": plate["occurrence"],
               "transform": {"translation": [50, 0, 0]}}),
    )["occurrence"]
        .as_str()
        .unwrap()
        .to_owned();
    let pin = command(&mut doc, json!({"cmd": "create_component", "name": "Pin"}));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 40], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    let text = |v: &Value, key: &str| v[key].as_str().unwrap().to_owned();
    (
        doc,
        [text(&plate, "occurrence"), second, text(&pin, "occurrence")],
        [text(&plate, "component"), text(&pin, "component")],
    )
}

/// A component of one body (a 10 x 10 x 10 block at `corner`, sketched as
/// `sketch`) made in the active component, then the root active again; its
/// occurrence and component.
fn block(doc: &mut Document<MockKernel>, name: &str, sketch: &str, corner: [f64; 2]) -> Value {
    let made = command(doc, json!({"cmd": "create_component", "name": name}));
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner, "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    made
}

/// The view brings in what the design gained since it was placed
/// (mitcad#1293: Update from Model).
fn update_view(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "subject": {"type": "design"}}),
    );
}

fn parts_list(doc: &mut Document<MockKernel>, extra: Value) -> Value {
    let mut c = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                       "type": "parts_list", "at": [300, 280]});
    for (k, v) in extra.as_object().unwrap() {
        c[k] = v.clone();
    }
    command(doc, c)
}

#[test]
fn rows_added_later_get_one_balloon_each_once_in_one_undo_step() {
    // The reporter's steps: a parts list placed with its balloons, then
    // the design gains a part. Bracket sorts first, so the rows the
    // balloons show are renumbered under them (live), and the new row is
    // item 1.
    let (mut doc, _, _) = assembly();
    let added = parts_list(&mut doc, json!({"balloons": true}));
    let list = added["annotation"].as_u64().unwrap();
    let placed = ids(&added);
    assert_eq!(placed.len(), 2, "{added}");
    let kept: Vec<(Value, Value)> = placed
        .iter()
        .map(|b| {
            let a = annotation(&doc, *b);
            (a["at"].clone(), a["text_offset"].clone())
        })
        .collect();
    block(&mut doc, "Bracket", "F5", [0.0, 60.0]);
    update_view(&mut doc);
    assert_eq!(
        annotation(&doc, list)["label"],
        "1 Bracket x1; 2 Pin x1; 3 Plate x2"
    );
    let mut shown: Vec<String> = placed
        .iter()
        .map(|b| annotation(&doc, *b)["label"].as_str().unwrap().to_owned())
        .collect();
    shown.sort();
    assert_eq!(shown, ["2", "3"], "the balloons follow their rows");

    // One balloon, on Bracket's row, in one undo step.
    let depth = doc.undo_depth();
    let result = fill(&mut doc, list);
    let new = ids(&result);
    assert_eq!(new.len(), 1, "{result}");
    assert_eq!(result["unfilled"], json!([]), "{result}");
    assert_eq!(result["annotation"], list);
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(
        undo_label(&doc),
        format!("Add missing balloon {} to Drawing1", new[0])
    );
    let balloon = annotation(&doc, new[0]);
    assert_eq!(balloon["type"], "balloon");
    assert_eq!(balloon["label"], "1", "{balloon}");
    assert_ne!(balloon["broken"], true, "{balloon}");
    // The others where they were, their numbers kept.
    for (b, (at, offset)) in placed.iter().zip(&kept) {
        let a = annotation(&doc, *b);
        assert_eq!((&a["at"], &a["text_offset"]), (at, offset), "{a}");
    }
    assert_apart(&doc, &balloons(&doc));

    // Every row covered: a second time adds none and changes nothing.
    let again = fill(&mut doc, list);
    assert_eq!(ids(&again), Vec::<u64>::new(), "{again}");
    assert_eq!(again["unfilled"], json!([]), "{again}");
    assert_eq!(doc.undo_depth(), depth + 1);

    // Undone: the new balloon alone goes; redone: it is back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(find(&doc, new[0]).is_none());
    assert_eq!(balloons(&doc).len(), 2);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(annotation(&doc, new[0])["label"], "1");
    assert_eq!(balloons(&doc).len(), 3);
}

#[test]
fn an_empty_column_is_filled_as_the_list_places_its_balloons() {
    // On a list without balloons the fill places them where `balloons`
    // would have: the same picks and places.
    let (mut doc, _, _) = assembly();
    let list = parts_list(&mut doc, json!({}))["annotation"]
        .as_u64()
        .unwrap();
    let result = fill(&mut doc, list);
    assert_eq!(ids(&result).len(), 2, "{result}");
    assert_eq!(undo_label(&doc), "Add 2 missing balloons to Drawing1");
    let filled = placed_balloons(&doc, &ids(&result));
    let (mut other, _, _) = assembly();
    let added = parts_list(&mut other, json!({"balloons": true}));
    assert_eq!(filled, placed_balloons(&other, &ids(&added)));
}

/// Balloons' picks and places (`at`, `text_offset`), in one order.
fn placed_balloons(doc: &Document<MockKernel>, ids: &[u64]) -> Vec<String> {
    let mut placed: Vec<String> = ids
        .iter()
        .map(|b| {
            let a = annotation(doc, *b);
            json!([a["picks"], a["at"], a["text_offset"]]).to_string()
        })
        .collect();
    placed.sort();
    placed
}

#[test]
fn hidden_balloons_cover_their_rows_and_new_circles_keep_clear() {
    // The column's top place, where a lone new balloon goes first, holds
    // Pin's balloon placed by hand, then hidden: it still covers Pin's row,
    // and Plate's new balloon goes clear of its circle (the reporter's two
    // balloons stacked on one another).
    let (mut doc, [_, second, pin], _) = assembly();
    let list = parts_list(&mut doc, json!({}))["annotation"]
        .as_u64()
        .unwrap();
    let result = fill(&mut doc, list);
    let (taken, _) = ids(&result)
        .iter()
        .map(|b| circle(&doc, *b))
        .max_by(|a, b| a.0[1].total_cmp(&b.0[1]))
        .unwrap_or_else(|| panic!("no balloons: {result}"));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(balloons(&doc).is_empty());

    let edge = edge_of(&doc, "F4.b0");
    let by_hand = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "balloon",
               "picks": [{"body": "F4.b0", "occurrence": pin, "edge": edge}], "at": taken}),
    )["annotation"]
        .as_u64()
        .unwrap();
    assert_eq!(annotation(&doc, by_hand)["label"], "1");
    let pin_circle = circle(&doc, by_hand);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": by_hand,
               "hidden": true}),
    );
    let result = fill(&mut doc, list);
    let new = ids(&result);
    assert_eq!(
        new.len(),
        1,
        "Pin's hidden balloon covers its row: {result}"
    );
    assert_eq!(annotation(&doc, new[0])["label"], "2");
    let plate_circle = circle(&doc, new[0]);
    assert!(
        apart(plate_circle, pin_circle),
        "{plate_circle:?} on {pin_circle:?}"
    );
    // Still hidden, where it was put.
    let kept = annotation(&doc, by_hand);
    assert_eq!(kept["hidden"], true, "{kept}");

    // A balloon by hand on Plate's other placement covers its row too.
    command(&mut doc, json!({"cmd": "undo"}));
    let edge = edge_of(&doc, "F2.b0");
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "balloon",
               "picks": [{"body": "F2.b0", "occurrence": second, "edge": edge}]}),
    );
    let none = fill(&mut doc, list);
    assert_eq!(ids(&none), Vec::<u64>::new(), "{none}");
}

#[test]
fn a_subassembly_in_a_parts_place_gets_one_balloon_on_its_bodies() {
    // The reporter's hinges made subassemblies: Hinge holds Leaf twice. At
    // the first level Hinge is one row, its balloon on a Leaf's body
    // through Hinge; listing components only, Leaf is one row of two.
    let (mut doc, _, _) = assembly();
    let list = parts_list(&mut doc, json!({"balloons": true}))["annotation"]
        .as_u64()
        .unwrap();
    let hinge = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Hinge"}),
    );
    // Made while Hinge is active: inside it.
    let leaf = block(&mut doc, "Leaf", "F5", [0.0, 70.0]);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": hinge["component"]}),
    );
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": leaf["occurrence"],
               "transform": {"translation": [20, 0, 0]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    update_view(&mut doc);
    assert_eq!(
        annotation(&doc, list)["label"],
        "1 Hinge x1; 2 Pin x1; 3 Plate x2"
    );
    let result = fill(&mut doc, list);
    let new = ids(&result);
    assert_eq!(new.len(), 1, "{result}");
    let balloon = annotation(&doc, new[0]);
    assert_eq!(balloon["label"], "1", "{balloon}");
    let through = balloon["picks"][0]["occurrence"].as_str().unwrap();
    assert!(
        through.starts_with(hinge["occurrence"].as_str().unwrap()),
        "on a body inside Hinge: {balloon}"
    );
    assert_eq!(ids(&fill(&mut doc, list)), Vec::<u64>::new());

    // Components only, without Hinge's balloon: Leaf is a row of its own,
    // filled once for its two placements.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(find(&doc, new[0]).is_none());
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "table": {"levels": "parts"}}),
    );
    assert_eq!(
        annotation(&doc, list)["label"],
        "1 Leaf x2; 2 Pin x1; 3 Plate x2"
    );
    let result = fill(&mut doc, list);
    let new = ids(&result);
    assert_eq!(
        new.len(),
        1,
        "one balloon for Leaf's two placements: {result}"
    );
    assert_eq!(annotation(&doc, new[0])["label"], "1");
    assert_apart(&doc, &balloons(&doc));
}

#[test]
fn grouped_rows_and_references_are_filled_by_their_numbers() {
    // PlateCopy is identical to Plate: grouped, they are one row and get
    // one balloon. Pin made a Reference is listed without a number: not
    // missing.
    let (mut doc, _, [_, pin]) = assembly();
    doc.kernel().measures.set(true);
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "PlateCopy"}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [60, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": R}],
                "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"}
        ]),
    );
    update_view(&mut doc);
    let list = parts_list(&mut doc, json!({"table": {"group_identical": true}}))["annotation"]
        .as_u64()
        .unwrap();
    assert_eq!(annotation(&doc, list)["label"], "1 Pin x1; 2 Plate x3");
    let result = fill(&mut doc, list);
    let mut numbers: Vec<String> = ids(&result)
        .iter()
        .map(|b| annotation(&doc, *b)["label"].as_str().unwrap().to_owned())
        .collect();
    numbers.sort();
    assert_eq!(numbers, ["1", "2"], "one balloon per row: {result}");
    command(&mut doc, json!({"cmd": "undo"}));

    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": pin, "set": "Bill of Materials",
               "key": "BOM Structure", "value": "Reference"}),
    );
    let result = fill(&mut doc, list);
    let new = ids(&result);
    assert_eq!(new.len(), 1, "the Reference is not missing: {result}");
    assert_eq!(result["unfilled"], json!([]), "{result}");
    assert_eq!(annotation(&doc, new[0])["label"], "1");
}

#[test]
fn rows_left_without_a_balloon_are_named() {
    // Without the bodies' edges no row has a line to point at.
    let (mut doc, _, _) = assembly();
    doc.kernel().lists_geometry.set(false);
    let list = parts_list(&mut doc, json!({}))["annotation"]
        .as_u64()
        .unwrap();
    let depth = doc.undo_depth();
    let result = fill(&mut doc, list);
    assert_eq!(ids(&result), Vec::<u64>::new(), "{result}");
    assert_eq!(
        result["unfilled"],
        json!([{"item": 1, "reason": "no_edge"}, {"item": 2, "reason": "no_edge"}])
    );
    assert_eq!(doc.undo_depth(), depth);

    // Two parts lists on one view: Sub's (first level) before the
    // components'. A balloon on a Plate inside Sub shows Sub's number, so
    // the second list's Plate row is named, not filled.
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().lists_geometry.set(true);
    let sub = command(&mut doc, json!({"cmd": "create_component", "name": "Sub"}));
    assert!(sub["component"].is_string(), "{sub}");
    // Made while Sub is active: inside it.
    block(&mut doc, "Plate", "F1", [0.0, 0.0]);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    let first = parts_list(&mut doc, json!({}))["annotation"]
        .as_u64()
        .unwrap();
    let second = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "parts_list", "at": [300, 200], "table": {"levels": "parts"}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    assert_eq!(annotation(&doc, first)["label"], "1 Sub x1");
    assert_eq!(annotation(&doc, second)["label"], "1 Plate x1");
    let result = fill(&mut doc, second);
    assert_eq!(ids(&result), Vec::<u64>::new(), "{result}");
    assert_eq!(
        result["unfilled"],
        json!([{"item": 1, "reason": "other_list"}])
    );
    // The first list's row is filled; the second's stays named.
    assert_eq!(ids(&fill(&mut doc, first)).len(), 1);
    let result = fill(&mut doc, second);
    assert_eq!(
        result["unfilled"],
        json!([{"item": 1, "reason": "other_list"}])
    );
}

#[test]
fn missing_balloons_are_asked_of_a_parts_list_alone() {
    let (mut doc, _, _) = assembly();
    let added = parts_list(&mut doc, json!({"balloons": true}));
    let list = added["annotation"].as_u64().unwrap();
    let balloon = added["balloons"][0].as_u64().unwrap();
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": balloon,
               "add_missing_balloons": true}),
    );
    assert!(error.contains("only a parts list adds"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "add_missing_balloons": true, "move": [5, 0]}),
    );
    assert!(error.contains("given alone"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 99,
               "add_missing_balloons": true}),
    );
    assert!(error.contains("has no annotation 99"), "{error}");
    // On a hidden view: shown first.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "hidden": true}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "add_missing_balloons": true}),
    );
    assert!(error.contains("hidden"), "{error}");
    // Off, an edit as any other.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "hidden": false}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "add_missing_balloons": false, "move": [5, 0]}),
    );
    assert_eq!(
        undo_label(&doc),
        format!("Move parts list {list} of Drawing1")
    );
}
