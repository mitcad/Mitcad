// SPDX-License-Identifier: MIT
//! Quick Select and Select Similar through the model API (mitcad#5216):
//! `drafting_select` with `how` `filter` (a type, a property, an operator,
//! a value; include, exclude and append; the whole space or the
//! selection) and `similar` (by handles or the selection, the properties
//! compared), never an entity on a locked layer, no undo step; Previous
//! gives the found selection back, a command started takes it.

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(r) => panic!("{command} was taken: {r}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn select(doc: &mut Document<MockKernel>, mut fields: Value) -> Value {
    fields["cmd"] = json!("drafting_select");
    fields["drawing"] = json!("D1");
    command(doc, fields)
}

fn selected(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drafting_selection", "drawing": "D1"}))["handles"]
        .as_array()
        .unwrap()
        .clone()
}

/// The handles of D1's entities.
struct Drawing {
    doc: Document<MockKernel>,
    /// Circles on Holes, radius 5 and 10, the second red.
    holes: [Value; 2],
    /// A circle on layer 0, radius 10.
    circle0: Value,
    /// A line on Holes.
    line: Value,
    /// A circle on the locked layer Locked.
    locked: Value,
    /// Two references of the block Bolt on layer 0, one of Nut.
    bolts: [Value; 2],
    nut: Value,
}

fn drawing() -> Drawing {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    for name in ["Holes", "Locked"] {
        command(
            &mut doc,
            json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": name}),
        );
    }
    // The blocks' contents, defined and taken away.
    for (name, at) in [("Bolt", 500.0), ("Nut", 600.0)] {
        let added = command(
            &mut doc,
            json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
                {"type": "LINE", "start": [at, 0], "end": [at + 5.0, 0], "layer": "0"}
            ]}),
        );
        command(
            &mut doc,
            json!({"cmd": "drafting_define_block", "drawing": "D1", "name": name,
                   "base": [at, 0], "handles": added["handles"], "originals": "delete"}),
        );
    }
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "CIRCLE", "center": [0, 0], "radius": 5, "layer": "Holes"},
            {"type": "CIRCLE", "center": [30, 0], "radius": 10, "layer": "Holes", "color": 1},
            {"type": "CIRCLE", "center": [60, 0], "radius": 10, "layer": "0"},
            {"type": "LINE", "start": [0, 30], "end": [50, 30], "layer": "Holes"},
            {"type": "CIRCLE", "center": [90, 0], "radius": 10, "layer": "Locked"}
        ]}),
    );
    let h = added["handles"].as_array().unwrap().clone();
    let mut insert = |block: &str, at: [f64; 2]| {
        command(
            &mut doc,
            json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": block, "at": at}),
        )["handle"]
            .clone()
    };
    let bolts = [insert("Bolt", [0.0, 100.0]), insert("Bolt", [50.0, 100.0])];
    let nut = insert("Nut", [100.0, 100.0]);
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Locked", "locked": true}),
    );
    Drawing {
        doc,
        holes: [h[0].clone(), h[1].clone()],
        circle0: h[2].clone(),
        line: h[3].clone(),
        locked: h[4].clone(),
        bolts,
        nut,
    }
}

#[test]
fn a_filter_selects_by_type_property_and_operator() {
    let mut d = drawing();
    let before = undo_label(&d.doc);
    // The circles on Holes: not the line on it, not the locked circle.
    let r = select(
        &mut d.doc,
        json!({"how": "filter", "filter": {"type": "CIRCLE", "property": "layer",
               "operator": "equals", "value": "holes"}}),
    );
    assert_eq!(r["found"], 2, "{r}");
    assert_eq!(selected(&d.doc), d.holes.to_vec());
    // A number by its own property: the radius above 7, the locked
    // circle left out.
    let r = select(
        &mut d.doc,
        json!({"how": "filter", "filter": {"type": "circle", "property": "radius",
               "operator": "greater_than", "value": 7}}),
    );
    assert_eq!(r["found"], 2, "{r}");
    assert_eq!(
        selected(&d.doc),
        vec![d.holes[1].clone(), d.circle0.clone()]
    );
    // A color typed by its name.
    select(
        &mut d.doc,
        json!({"how": "filter", "filter": {"type": "CIRCLE", "property": "color",
               "value": "red"}}),
    );
    assert_eq!(selected(&d.doc), vec![d.holes[1].clone()]);
    // Every type: the wildcard on layer names.
    select(
        &mut d.doc,
        json!({"how": "filter", "filter": {"property": "layer", "operator": "wildcard",
               "value": "H*"}}),
    );
    assert_eq!(
        selected(&d.doc),
        vec![d.holes[0].clone(), d.holes[1].clone(), d.line.clone()]
    );
    // A block reference's name.
    select(
        &mut d.doc,
        json!({"how": "filter", "filter": {"type": "INSERT", "property": "name",
               "operator": "not_equal", "value": "Bolt"}}),
    );
    assert_eq!(selected(&d.doc), vec![d.nut.clone()]);
    // Selecting makes no undo step.
    assert_eq!(undo_label(&d.doc), before);
    assert!(!selected(&d.doc).contains(&d.locked));
}

#[test]
fn include_exclude_append_and_the_selection_it_applies_to() {
    let mut d = drawing();
    let holes = json!({"type": "CIRCLE", "property": "layer", "value": "Holes"});
    // Exclude: the circles not on Holes (the locked one never).
    let mut f = holes.clone();
    f["apply"] = json!("exclude");
    select(&mut d.doc, json!({"how": "filter", "filter": f}));
    assert_eq!(selected(&d.doc), vec![d.circle0.clone()]);
    // Append: the circles on Holes added to it.
    let mut f = holes.clone();
    f["apply"] = json!("append");
    select(&mut d.doc, json!({"how": "filter", "filter": f}));
    assert_eq!(
        selected(&d.doc),
        vec![d.circle0.clone(), d.holes[0].clone(), d.holes[1].clone()]
    );
    // The current selection: of the three, the radius 10 ones.
    select(
        &mut d.doc,
        json!({"how": "filter", "filter": {"scope": "selection", "type": "CIRCLE",
               "property": "radius", "value": "10"}}),
    );
    assert_eq!(
        selected(&d.doc),
        vec![d.circle0.clone(), d.holes[1].clone()]
    );
    // Cleared, Previous gives it back.
    select(&mut d.doc, json!({"how": "clear"}));
    assert!(selected(&d.doc).is_empty());
    select(&mut d.doc, json!({"how": "previous"}));
    assert_eq!(
        selected(&d.doc),
        vec![d.circle0.clone(), d.holes[1].clone()]
    );
    // Select All: every circle that can be selected.
    let r = select(
        &mut d.doc,
        json!({"how": "filter", "filter": {"type": "CIRCLE", "property": "radius",
               "operator": "select_all"}}),
    );
    assert_eq!(r["count"], 3, "{r}");
}

#[test]
fn refused_in_words() {
    let mut d = drawing();
    let fields = |filter: Value| json!({"cmd": "drafting_select", "drawing": "D1", "how": "filter", "filter": filter});
    let e = refused(
        &mut d.doc,
        json!({"cmd": "drafting_select", "drawing": "D1", "how": "filter"}),
    );
    assert!(e.contains("filter"), "{e}");
    // An operator that does not compare the property.
    let e = refused(
        &mut d.doc,
        fields(
            json!({"type": "CIRCLE", "property": "layer", "operator": "greater_than",
                      "value": "Holes"}),
        ),
    );
    assert!(e.contains("does not compare"), "{e}");
    // A property the type has not.
    let e = refused(
        &mut d.doc,
        fields(json!({"type": "LINE", "property": "radius", "value": "5"})),
    );
    assert!(e.contains("no property"), "{e}");
    // No color.
    let e = refused(
        &mut d.doc,
        fields(json!({"type": "CIRCLE", "property": "color", "value": "reddish"})),
    );
    assert!(e.contains("no color"), "{e}");
    // An unknown choice is refused as JSON.
    let e = refused(&mut d.doc, fields(json!({"type": "CIRCLE", "zz": 1})));
    assert!(e.contains("zz"), "{e}");
}

#[test]
fn similar_by_handles_or_the_selection_and_the_properties_compared() {
    let mut d = drawing();
    // One bolt: both bolts (the same type, layer and block), not the nut.
    let r = select(
        &mut d.doc,
        json!({"how": "similar", "handles": [d.bolts[0]]}),
    );
    assert_eq!(r["found"], 2, "{r}");
    assert_eq!(selected(&d.doc), d.bolts.to_vec());
    // The type only: every reference.
    select(
        &mut d.doc,
        json!({"how": "similar", "handles": [d.bolts[0]], "compare": []}),
    );
    assert_eq!(
        selected(&d.doc),
        vec![d.bolts[0].clone(), d.bolts[1].clone(), d.nut.clone()]
    );
    // From the selection: a circle on Holes, compared by layer and color,
    // gives itself only; by layer, both circles on Holes.
    select(&mut d.doc, json!({"how": "set", "handles": [d.holes[0]]}));
    select(
        &mut d.doc,
        json!({"how": "similar", "compare": ["layer", "color"]}),
    );
    assert_eq!(selected(&d.doc), vec![d.holes[0].clone()]);
    select(&mut d.doc, json!({"how": "similar", "compare": ["layer"]}));
    assert_eq!(selected(&d.doc), d.holes.to_vec());
    // Compared by color only, the circles of layer 0 and Holes that are
    // ByLayer, never the locked one.
    select(&mut d.doc, json!({"how": "set", "handles": [d.circle0]}));
    select(&mut d.doc, json!({"how": "similar", "compare": ["color"]}));
    assert_eq!(
        selected(&d.doc),
        vec![d.holes[0].clone(), d.circle0.clone()]
    );
    // Nothing selected and no handles: refused.
    select(&mut d.doc, json!({"how": "clear"}));
    let e = refused(
        &mut d.doc,
        json!({"cmd": "drafting_select", "drawing": "D1", "how": "similar"}),
    );
    assert!(e.contains("Select an entity"), "{e}");
}

#[test]
fn a_command_takes_what_was_found() {
    let mut d = drawing();
    select(
        &mut d.doc,
        json!({"how": "filter", "filter": {"type": "CIRCLE", "property": "layer",
               "value": "Holes"}}),
    );
    // Noun-verb: Erase takes the two circles.
    let r = command(
        &mut d.doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": "erase"}}),
    );
    assert!(r.get("message").is_none(), "{r}");
    let picked = |doc: &Document<MockKernel>, at: [f64; 2]| {
        query(
            doc,
            json!({"query": "drafting_pick", "drawing": "D1", "at": at, "tolerance": 0.01}),
        )["entity"]["handle"]
            .clone()
    };
    let left: Vec<Value> = [[5.0, 0.0], [40.0, 0.0], [70.0, 0.0]]
        .iter()
        .map(|at| picked(&d.doc, *at))
        .collect();
    assert!(left[0].is_null() && left[1].is_null(), "{left:?}");
    assert_eq!(left[2], d.circle0);
    // Verb-noun: at Erase's selection prompt a filter gives it the bolts.
    command(
        &mut d.doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": "erase"}}),
    );
    let r = select(
        &mut d.doc,
        json!({"how": "similar", "handles": [d.bolts[1]]}),
    );
    assert_eq!(r["selecting"], true, "{r}");
    let r = command(
        &mut d.doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}),
    );
    assert_eq!(r["ended"], "finished", "{r}");
    assert!(picked(&d.doc, [0.0, 100.0]).is_null());
    assert!(picked(&d.doc, [50.0, 100.0]).is_null());
    assert_eq!(picked(&d.doc, [100.0, 100.0]), d.nut);
}

#[test]
fn erase_after_quick_select_on_the_command_line_is_one_named_step() {
    let mut d = drawing();
    for t in [
        "qselect", "drawing", "circle", "layer", "=", "Holes", "include",
    ] {
        command(
            &mut d.doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1",
                   "input": {"input": "text", "text": t}}),
        );
    }
    assert_eq!(selected(&d.doc).len(), 2);
    // Erase takes the selection and ends where it started: its undo step
    // is named for it.
    let r = command(
        &mut d.doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": "erase"}}),
    );
    assert_eq!(r["ended"], "finished", "{r}");
    let undo = r["undo"].as_str().unwrap_or_default();
    assert!(undo.starts_with("Erase in the model space of "), "{r}");
    assert_eq!(undo_label(&d.doc), json!(undo));
    assert!(selected(&d.doc).is_empty());
}
