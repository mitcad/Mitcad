// SPDX-License-Identifier: MIT
//! Split Body keeping only some pieces (mitcad#2504) with the mock kernel,
//! its pieces measured by their bounds: a 30 x 20 x 10 box split by the yz
//! plane moved by a parameter. A side kept stays the kept side after the
//! plane moves; a piece to keep
//! that is gone warns, none left fails; the preview lists every piece with
//! a point inside it and what keeps it, which no other evaluation makes.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A box F1 of 30 x 20 x 10 from the origin (body F1.b0) and the
/// parameter `cut` = 10, where the split's plane lies along x.
fn box_document() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.measures.set(true);
    // A plane square to an axis cuts the box's bounds; the bounds tell
    // inside from outside.
    kernel.split_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 30, "width": 20, "height": 10, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "cut", "expression": "10"}),
    );
    doc
}

fn split(keep: Value) -> Value {
    json!({"type": "split_body", "bodies": ["F1.b0"], "tool": "yz", "offset": "cut",
           "keep": keep})
}

/// The bodies' x extents: [min x, max x] of each, in the order the model
/// lists them.
fn extents(doc: &Document<MockKernel>) -> Vec<[f64; 2]> {
    query(doc, json!({"query": "bodies", "bbox": true}))
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            [
                b["bbox"]["min"][0].as_f64().unwrap(),
                b["bbox"]["max"][0].as_f64().unwrap(),
            ]
        })
        .collect()
}

/// A construction plane across the box's width, the xz plane moved to
/// y = 10 (a reference to an origin plane takes no offset of its own); its
/// uid, the further tool of a split.
fn across_plane(doc: &mut Document<MockKernel>) -> Value {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xz", "distance": 10}}}),
    );
    added["uid"].clone()
}

fn feature(doc: &Document<MockKernel>, uid: &Value) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))
}

#[test]
fn a_kept_side_stays_kept_after_the_plane_moves() {
    let mut doc = box_document();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": split(json!([{"side": "front"}]))}),
    );
    assert_eq!(feature(&doc, &added["uid"])["status"], "ok", "{added}");
    // One body: the piece in front of the plane, keeping the body's id.
    let bodies = query(&doc, json!({"query": "bodies"}));
    assert_eq!(bodies.as_array().unwrap().len(), 1, "{bodies}");
    assert_eq!(bodies[0]["uid"], "F1.b0");
    assert_eq!(extents(&doc), vec![[10.0, 30.0]]);
    // The plane moves past where the kept piece's middle was: the front
    // is still kept.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "cut", "value": 25}),
    );
    assert_eq!(feature(&doc, &added["uid"])["status"], "ok");
    assert_eq!(extents(&doc), vec![[25.0, 30.0]]);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "cut", "value": 2}),
    );
    assert_eq!(extents(&doc), vec![[2.0, 30.0]]);
}

#[test]
fn a_gone_piece_warns_and_none_left_fails() {
    let mut doc = box_document();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature",
               "def": split(json!([{"point": [5, 10, 5]}, {"point": [100, 10, 5]}]))}),
    );
    // Built, with a warning.
    let state = feature(&doc, &added["uid"]);
    assert_eq!(state["status"], "warning", "{state}");
    let warnings = state["warnings"].to_string();
    assert!(
        warnings.contains("a piece to keep is gone (no piece holds point 2 (100, 10, 5))"),
        "{state}"
    );
    assert_eq!(extents(&doc), vec![[0.0, 10.0]]);
    // No piece holds any point: the split says so and fails.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": added["uid"],
               "def": split(json!([{"point": [100, 10, 5]}]))}),
    );
    let state = feature(&doc, &added["uid"]);
    assert_eq!(state["status"], "error", "{state}");
    assert!(
        state["error"]
            .to_string()
            .contains("none of the pieces to keep is left"),
        "{state}"
    );
    // The preview of the failing edit still lists both pieces to pick from.
    let edit = json!({"cmd": "edit_feature", "uid": added["uid"],
                      "def": split(json!([{"point": [100, 10, 5]}]))});
    listed(&mut doc, &edit, 0);
}

#[test]
fn the_preview_lists_every_piece_with_what_keeps_it() {
    let mut doc = box_document();
    let preview = doc
        .preview(
            &json!({"cmd": "add_feature", "def": split(json!([{"side": "back"}]))}).to_string(),
        )
        .unwrap();
    let preview: Value = serde_json::from_str(&preview).unwrap();
    assert_eq!(preview["status"], "ok", "{preview}");
    assert_eq!(
        preview["piece_choices"],
        json!([
            {"body": "F1.b0", "point": [5.0, 10.0, 5.0], "keep": {"side": "back"}, "kept": true},
            {"body": "F1.b0", "point": [20.0, 10.0, 5.0], "keep": {"side": "front"}, "kept": false},
        ]),
        "{preview}"
    );
    // With further tools there is no single plane: the pieces are kept by
    // their points, four of them, every one kept without `keep`.
    let across = across_plane(&mut doc);
    let preview = doc
        .preview(
            &json!({"cmd": "add_feature", "def": {"type": "split_body", "bodies": ["F1.b0"],
                    "tool": "yz", "offset": "cut", "more_tools": [across]}})
            .to_string(),
        )
        .unwrap();
    let preview: Value = serde_json::from_str(&preview).unwrap();
    let choices = preview["piece_choices"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(choices.len(), 4, "{preview}");
    assert!(
        choices
            .iter()
            .all(|c| c["keep"].get("point").is_some() && c["kept"] == true),
        "{preview}"
    );
}

#[test]
fn a_side_needs_a_single_plane_tool() {
    let mut doc = box_document();
    let across = across_plane(&mut doc);
    let reply = doc.command(
        &json!({"cmd": "add_feature", "def": {"type": "split_body", "bodies": ["F1.b0"],
                "tool": "yz", "more_tools": [across], "keep": [{"side": "front"}]}})
        .to_string(),
    );
    // Refused, or added failing with the reason.
    let text = match reply {
        Ok(reply) => {
            let reply: Value = serde_json::from_str(&reply).unwrap();
            feature(&doc, &reply["uid"]).to_string()
        }
        Err(e) => e.to_string(),
    };
    assert!(
        text.contains("a side of the plane keeps pieces only"),
        "{text}"
    );
}

fn splits(doc: &Document<MockKernel>) -> usize {
    doc.kernel().count("split_body")
}

/// The pieces the preview of `open` lists, `kept` of them marked as kept.
fn listed(doc: &mut Document<MockKernel>, open: &Value, kept: usize) -> Value {
    let preview = doc.preview(&open.to_string()).unwrap();
    let mut preview: Value = serde_json::from_str(&preview).unwrap();
    let choices = preview["piece_choices"].take();
    let marked = |list: &[Value]| list.iter().filter(|c| c["kept"] == true).count();
    let counts = choices.as_array().map(|list| (list.len(), marked(list)));
    assert_eq!(counts, Some((2, kept)), "{open}: {choices}");
    choices
}

#[test]
fn a_split_evaluated_without_its_list_lists_its_pieces_in_the_preview() {
    // A recompute (an import) evaluates the split without the list, which
    // only the command's preview shows (mitcad#5920).
    for (keep, kept) in [(json!([{"side": "back"}]), 1), (json!([]), 2)] {
        let add = json!({"cmd": "add_feature", "def": split(keep.clone())});
        // From the open command: OK takes the preview's result.
        let mut opened = box_document();
        let choices = listed(&mut opened, &add, kept);
        let made = splits(&opened);
        command(&mut opened, add.clone());
        assert_eq!(splits(&opened), made, "{keep}");
        // Without it: the list is no input, so the versions are the same.
        let mut plain = box_document();
        let added = command(&mut plain, add);
        assert_eq!(plain.versions(), opened.versions(), "{keep}");
        // Opening the command makes the same list, once.
        let made = splits(&plain);
        let edit = json!({"cmd": "edit_feature", "uid": added["uid"], "def": split(keep)});
        assert_eq!(listed(&mut plain, &edit, kept), choices);
        assert_eq!(listed(&mut plain, &edit, kept), choices);
        assert_eq!(splits(&plain), made + 1);
    }
}

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// Flat surface bodies of 40 x 30 on the xy plane, all in one place, with the
/// parameter `cut` = 10; their uids.
fn sheets_document(count: usize) -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.measures.set(true);
    kernel.split_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "cut", "expression": "10"}),
    );
    let mut bodies = Vec::new();
    for k in 0..count {
        let sketch = format!("F{}", 2 * k + 1);
        command(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 40, "height": 30},
                {"cmd": "add_feature", "def": {"type": "patch", "profiles": [{"sketch": sketch, "region": R}]}},
            ]),
        );
        bodies.push(format!("F{}.b0", 2 * k + 2));
    }
    (doc, bodies)
}

/// Two surface bodies split by one plane (mitcad#8127, GitHub #2146) list four
/// pieces, each with a point on it and the body it is of: the bodies lie on
/// each other, and the pieces picked are those of the bodies picked on.
#[test]
fn pieces_of_surface_bodies_are_kept_on_their_own_body() {
    let (mut doc, bodies) = sheets_document(2);
    let split = |keep: Value| {
        json!({"cmd": "add_feature", "def": {"type": "split_body", "bodies": bodies,
               "tool": "yz", "offset": "cut", "keep": keep}})
    };
    let preview = doc.preview(&split(json!([])).to_string()).unwrap();
    let preview: Value = serde_json::from_str(&preview).unwrap();
    let choice = |body: &String, x: f64| {
        json!({"body": body, "point": [x, 15.0, 0.0],
               "keep": {"on": {"body": body, "point": [x, 15.0, 0.0]}}, "kept": true})
    };
    let choices = &preview["piece_choices"];
    assert_eq!(
        *choices,
        json!([
            choice(&bodies[0], 5.0),
            choice(&bodies[0], 25.0),
            choice(&bodies[1], 5.0),
            choice(&bodies[1], 25.0),
        ]),
        "{preview}"
    );
    let added = command(
        &mut doc,
        split(json!([choices[0]["keep"], choices[3]["keep"]])),
    );
    assert_eq!(feature(&doc, &added["uid"])["status"], "ok", "{added}");
    assert_eq!(extents(&doc), vec![[0.0, 10.0], [10.0, 40.0]]);
    // The plane moves: the same pieces of the same bodies.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "cut", "value": 12}),
    );
    assert_eq!(extents(&doc), vec![[0.0, 12.0], [12.0, 40.0]]);
    // On the cut itself the first point is on neither piece: said, as a point
    // on a solid's faces.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "cut", "value": 5}),
    );
    let state = feature(&doc, &added["uid"]);
    assert_eq!(state["status"], "warning", "{state}");
    assert!(
        state["warnings"]
            .to_string()
            .contains("no piece holds point 1 (5, 15, 0)"),
        "{state}"
    );
    assert_eq!(extents(&doc), vec![[5.0, 40.0]]);
}

/// The pieces of a surface body are remembered by their areas: the front one
/// stays the body it was when the other is no longer kept.
#[test]
fn a_piece_of_a_surface_body_keeps_its_id() {
    let (mut doc, bodies) = sheets_document(1);
    let def = |keep: Value| {
        json!({"type": "split_body", "bodies": bodies, "tool": "yz", "offset": "cut",
               "keep": keep})
    };
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": def(json!([]))}),
    );
    let uid = added["uid"].as_str().unwrap();
    let uids = |doc: &Document<MockKernel>| -> Vec<Value> {
        let listed = query(doc, json!({"query": "bodies"}));
        let listed = listed.as_array().unwrap();
        listed.iter().map(|b| b["uid"].clone()).collect()
    };
    let front = format!("{uid}.b0");
    assert_eq!(uids(&doc), [json!(bodies[0]), json!(front)]);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": def(json!([{"side": "front"}]))}),
    );
    assert_eq!(uids(&doc), [json!(front)]);
    assert_eq!(extents(&doc), vec![[10.0, 40.0]]);
}
