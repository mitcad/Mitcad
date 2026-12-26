// SPDX-License-Identifier: MIT
//! Timeline entries (mitcad#6671): when a component was made empty, pasted,
//! pasted as new or moved into, in the `timeline` answer. A feature added
//! with the marker between two pastes stays between them, also in the
//! saved design; the entries follow renames, go with their occurrences,
//! keep their places when features move or go, come back with Undo and
//! Redo, and an edit's roll-back returns to its side of them. Designs
//! without entries get none.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn query(doc: &Doc, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Doc, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn at(x: f64) -> Option<Transform> {
    Some(Transform::translation([x, 0.0, 0.0]))
}

/// A feature of the active component: a sketch.
fn sketch(doc: &mut Doc) -> FeatureUid {
    doc.add_sketch(SketchPlane::Xy).unwrap().uid
}

/// A 10 x 10 x 5 block (a sketch and an extrude) in the active component.
fn block(doc: &mut Doc) -> (FeatureUid, FeatureUid) {
    let sketch = sketch(doc);
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let body = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (sketch, body)
}

/// An empty component in the active one.
fn empty(doc: &mut Doc, name: &str, activate: bool) -> OccurrenceUid {
    doc.create_component(Some(name), Transform::IDENTITY, activate)
        .unwrap()
        .1
}

fn to_root(doc: &mut Doc) {
    doc.activate_component(ComponentUid::ROOT).unwrap();
}

/// The marker to `position` features and `entries` of the entries there.
fn marker(doc: &mut Doc, position: usize, entries: usize) {
    command(
        doc,
        json!({"cmd": "set_marker", "position": position, "entries": entries}),
    );
}

/// The timeline as the application shows it, from the `timeline` answer:
/// the features' uids, the entries ("paste Block:2") and the marker ("|").
fn shown(doc: &Doc) -> Vec<String> {
    let timeline = query(doc, json!({"query": "timeline"}));
    let features = timeline["features"].as_array().unwrap();
    let marker = timeline["marker"].as_u64().unwrap() as usize;
    let none = Vec::new();
    let entries = timeline["entries"].as_array().unwrap_or(&none);
    let mut out = Vec::new();
    let mut marked = false;
    for position in 0..=features.len() {
        let mut before = 0;
        for e in entries.iter().filter(|e| e["position"] == json!(position)) {
            if e["before_marker"] == json!(true) {
                assert!(!marked, "{timeline}");
                before += 1;
            } else if !marked {
                assert_eq!(position, marker, "{timeline}");
                assert_eq!(timeline["marker_entries"], json!(before), "{timeline}");
                out.push("|".to_owned());
                marked = true;
            }
            out.push(format!(
                "{} {}",
                e["kind"].as_str().unwrap(),
                e["name"].as_str().unwrap()
            ));
        }
        if position == marker && !marked {
            out.push("|".to_owned());
            marked = true;
        }
        if let Some(feature) = features.get(position) {
            out.push(feature["uid"].as_str().unwrap().to_owned());
        }
    }
    out
}

/// [`shown`] after saving and opening the design again.
fn reopened(doc: &Doc) -> Vec<String> {
    let text = doc.to_json();
    let mut loaded = Document::from_json(&text, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), text);
    shown(&loaded)
}

/// The reproduction: a feature in the root, Block made empty and modelled
/// later, placed twice more with Paste, copied with Paste New, and another
/// root feature.
struct Copies {
    doc: Doc,
    block1: OccurrenceUid,
    block2: OccurrenceUid,
    /// The features: the first, Block's two, the copy's two and the last.
    features: Vec<FeatureUid>,
}

fn copies() -> Copies {
    let mut doc = Document::new(MockKernel::default());
    sketch(&mut doc);
    let block1 = empty(&mut doc, "Block", true);
    block(&mut doc);
    to_root(&mut doc);
    let block2 = doc.copy_occurrence(block1, at(20.0)).unwrap();
    doc.copy_occurrence(block1, at(40.0)).unwrap();
    doc.paste_new(block1, at(60.0)).unwrap();
    sketch(&mut doc);
    let features: Vec<FeatureUid> = doc.features().map(|f| f.uid).collect();
    assert_eq!(features.len(), 6);
    Copies {
        doc,
        block1,
        block2,
        features,
    }
}

/// The expected timeline: `#n` is the n-th of `features`.
fn line(features: &[FeatureUid], items: &[&str]) -> Vec<String> {
    items
        .iter()
        .map(|item| match item.strip_prefix('#') {
            Some(n) => features[n.parse::<usize>().unwrap()].to_string(),
            None => (*item).to_owned(),
        })
        .collect()
}

#[test]
fn a_feature_added_between_two_pastes_stays_between_them() {
    let mut c = copies();
    let doc = &mut c.doc;
    assert_eq!(
        shown(doc),
        line(
            &c.features,
            &[
                "#0",
                "new_component Block:1",
                "#1",
                "#2",
                "paste Block:2",
                "paste Block:3",
                "paste_new Block (1):1",
                "#3",
                "#4",
                "#5",
                "|",
            ]
        )
    );
    // Its placement: the occurrence, its component and where it is placed.
    let entry = &query(doc, json!({"query": "timeline"}))["entries"][1];
    let block = doc.assembly().occurrence(c.block2).unwrap().component;
    assert_eq!(
        *entry,
        json!({"occurrence": c.block2, "kind": "paste", "name": "Block:2",
               "component": block, "parent": "C0", "position": 3, "before_marker": true})
    );

    // Between the consecutive pastes, and before the component was made.
    marker(doc, 3, 1);
    c.features.push(sketch(doc));
    marker(doc, 1, 0);
    c.features.push(sketch(doc));
    let rolled_back = [
        "#0",
        "#7",
        "|",
        "new_component Block:1",
        "#1",
        "#2",
        "paste Block:2",
        "#6",
        "paste Block:3",
        "paste_new Block (1):1",
        "#3",
        "#4",
        "#5",
    ];
    assert_eq!(shown(doc), line(&c.features, &rolled_back));
    // The marker's side of the entries is in the file too.
    assert_eq!(reopened(doc), line(&c.features, &rolled_back));

    // At the end again, and in the saved design: the same places.
    marker(doc, 8, 0);
    let mut end: Vec<&str> = rolled_back.into_iter().filter(|i| *i != "|").collect();
    end.push("|");
    assert_eq!(shown(doc), line(&c.features, &end));
    assert_eq!(reopened(doc), line(&c.features, &end));
}

#[test]
fn an_empty_component_made_copied_and_moved_into_has_entries() {
    let mut doc = Document::new(MockKernel::default());
    // Nothing but empty components: the marker stops between them.
    let base = empty(&mut doc, "Base", false);
    let base2 = doc.copy_occurrence(base, at(20.0)).unwrap();
    let (_, made) = doc.paste_new(base, at(40.0)).unwrap();
    assert_eq!(
        shown(&doc),
        [
            "new_component Base:1",
            "paste Base:2",
            "paste_new Base (1):1",
            "|"
        ]
    );
    marker(&mut doc, 0, 1);
    let first = sketch(&mut doc).to_string();
    // A component made with the marker rolled back goes there too.
    empty(&mut doc, "Rail", false);
    let expected = [
        "new_component Base:1",
        &first,
        "new_component Rail:1",
        "|",
        "paste Base:2",
        "paste_new Base (1):1",
    ];
    assert_eq!(shown(&doc), expected);
    assert_eq!(reopened(&doc), expected);
    // Deleted, an occurrence takes its own entry along; Undo brings it back.
    doc.delete_occurrence(base2).unwrap();
    doc.delete_occurrence(made).unwrap();
    assert_eq!(
        shown(&doc),
        ["new_component Base:1", &first, "new_component Rail:1", "|"]
    );
    doc.undo().unwrap();
    doc.undo().unwrap();
    assert_eq!(shown(&doc), expected);
}

#[test]
fn nested_placements_name_the_component_they_are_in() {
    let mut doc = Document::new(MockKernel::default());
    let sub = empty(&mut doc, "Sub", true);
    let pin = empty(&mut doc, "Pin", true);
    let (a, b) = block(&mut doc);
    let sub_component = doc.assembly().occurrence(sub).unwrap().component;
    doc.activate_component(sub_component).unwrap();
    let pin2 = doc.copy_occurrence(pin, at(5.0)).unwrap();
    to_root(&mut doc);
    // One entry for the copied subassembly, none for what is in it.
    doc.copy_occurrence(sub, at(50.0)).unwrap();
    assert_eq!(
        shown(&doc),
        [
            "new_component Sub:1".to_owned(),
            "new_component Pin:1".to_owned(),
            a.to_string(),
            b.to_string(),
            "paste Pin:2".to_owned(),
            "paste Sub:2".to_owned(),
            "|".to_owned(),
        ]
    );
    let entries = query(&doc, json!({"query": "timeline"}))["entries"].clone();
    let parents: Vec<&str> = entries
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["parent"].as_str().unwrap())
        .collect();
    let within = sub_component.to_string();
    assert_eq!(parents, ["C0", &within, &within, "C0"]);
    assert_eq!(entries[2]["occurrence"], json!(pin2));
}

#[test]
fn several_occurrences_pasted_in_one_step_have_an_entry_each() {
    let mut doc = Document::new(MockKernel::default());
    let a = empty(&mut doc, "A", false);
    let b = empty(&mut doc, "B", false);
    let before = shown(&doc);
    // As the application pastes two copied rows: one undo step.
    let depth = doc.undo_depth();
    doc.copy_occurrence(a, at(10.0)).unwrap();
    doc.copy_occurrence(b, at(20.0)).unwrap();
    doc.merge_undo(depth, "Paste 2 Components");
    let both = [
        "new_component A:1",
        "new_component B:1",
        "paste A:2",
        "paste B:2",
        "|",
    ];
    assert_eq!(shown(&doc), both);
    assert_eq!(doc.undo_depth(), depth + 1);
    doc.undo().unwrap();
    assert_eq!(shown(&doc), before);
    doc.redo().unwrap();
    assert_eq!(shown(&doc), both);
}

#[test]
fn a_body_snapshot_has_its_entry_before_it_and_a_maker_stands_for_itself() {
    let mut doc = Document::new(MockKernel::default());
    let (a, b) = block(&mut doc);
    let made = doc.components_from_bodies(&[BodyUid::new(b, 0)]).unwrap();
    let (maker, component) = (made[0].0.uid, made[0].1);
    // Component from Bodies is in the timeline already.
    let own = [a.to_string(), b.to_string(), maker.to_string()];
    assert_eq!(shown(&doc)[..3], own);
    assert_eq!(shown(&doc).len(), 4);
    let placed = doc.assembly().occurrences_of(component).next().unwrap().uid;
    // Pasted as new, it is copied as its bodies.
    let (copy, _) = doc.paste_new(placed, at(30.0)).unwrap();
    let name = doc.assembly().name(copy).to_owned();
    let snapshot = doc.features().last().unwrap().uid;
    assert_ne!(snapshot, maker);
    assert_eq!(
        shown(&doc)[3..],
        [
            format!("paste_new {name}:1"),
            snapshot.to_string(),
            "|".to_owned()
        ]
    );
}

#[test]
fn features_moved_into_a_new_component_leave_an_entry() {
    let mut doc = Document::new(MockKernel::default());
    let (a, b) = block(&mut doc);
    let own = [a.to_string(), b.to_string()];
    // Move Features into a Component.
    command(&mut doc, json!({"cmd": "move_to_component"}));
    assert_eq!(shown(&doc)[..2], own);
    assert_eq!(shown(&doc)[2..], ["move_features Component1:1", "|"]);
    doc.undo().unwrap();
    assert_eq!(shown(&doc).len(), 3);
    // Move to Component with a new destination.
    command(
        &mut doc,
        json!({"cmd": "move_to_component", "bodies": [BodyUid::new(b, 0)],
               "destination": {"kind": "new", "parent": "C0", "parent_occurrence": "",
                               "name": "Moved"}}),
    );
    assert_eq!(shown(&doc)[..2], own);
    assert_eq!(shown(&doc)[2..], ["move_to_component Moved:1", "|"]);
    doc.undo().unwrap();
    // The history moved into the component Component from Bodies made: the
    // entry is where that feature was, with a later one after it.
    let made = doc.components_from_bodies(&[BodyUid::new(b, 0)]).unwrap();
    let last = sketch(&mut doc).to_string();
    command(
        &mut doc,
        json!({"cmd": "move_history_into_component", "feature": made[0].0.uid}),
    );
    let name = doc.assembly().name(made[0].1).to_owned();
    assert_eq!(shown(&doc)[..2], own);
    assert_eq!(
        shown(&doc)[2..],
        [format!("move_features {name}:1"), last, "|".to_owned()]
    );
}

#[test]
fn entries_follow_renames_and_keep_their_places_when_features_go_or_move() {
    let mut c = copies();
    let doc = &mut c.doc;
    marker(doc, 3, 1);
    c.features.push(sketch(doc));
    marker(doc, 7, 0);
    let block = doc.assembly().occurrence(c.block1).unwrap().component;
    command(
        doc,
        json!({"cmd": "rename_component", "component": block.to_string(), "name": "Brick"}),
    );
    let with = [
        "#0",
        "new_component Brick:1",
        "#1",
        "#2",
        "paste Brick:2",
        "#6",
        "paste Brick:3",
        "paste_new Block (1):1",
        "#3",
        "#4",
        "#5",
        "|",
    ];
    assert_eq!(shown(doc), line(&c.features, &with));
    // The feature between them deleted: the pastes stay in their order.
    doc.delete_feature(c.features[6], false).unwrap();
    let without: Vec<&str> = with.into_iter().filter(|i| *i != "#6").collect();
    assert_eq!(shown(doc), line(&c.features, &without));
    doc.undo().unwrap();
    assert_eq!(shown(doc), line(&c.features, &with));

    // The last feature moved between the two pastes, before the other one
    // there, then after both and the copy's own entry.
    let last = c.features[5];
    command(
        doc,
        json!({"cmd": "reorder_feature", "uid": last, "index": 3, "entries": 1}),
    );
    assert_eq!(
        shown(doc),
        line(
            &c.features,
            &[
                "#0",
                "new_component Brick:1",
                "#1",
                "#2",
                "paste Brick:2",
                "#5",
                "#6",
                "paste Brick:3",
                "paste_new Block (1):1",
                "#3",
                "#4",
                "|",
            ]
        )
    );
    command(
        doc,
        json!({"cmd": "reorder_feature", "uid": last, "index": 4}),
    );
    let after = [
        "#0",
        "new_component Brick:1",
        "#1",
        "#2",
        "paste Brick:2",
        "#6",
        "paste Brick:3",
        "paste_new Block (1):1",
        "#5",
        "#3",
        "#4",
        "|",
    ];
    assert_eq!(shown(doc), line(&c.features, &after));
    assert_eq!(reopened(doc), line(&c.features, &after));
    // Undo and Redo.
    doc.undo().unwrap();
    doc.undo().unwrap();
    assert_eq!(shown(doc), line(&c.features, &with));
    doc.redo().unwrap();
    doc.redo().unwrap();
    assert_eq!(shown(doc), line(&c.features, &after));
}

#[test]
fn an_edit_that_rolls_back_returns_to_its_side_of_the_entries() {
    let mut c = copies();
    let doc = &mut c.doc;
    marker(doc, 3, 1);
    let between = shown(doc);
    let depth = doc.undo_depth();
    // A command's preview rolled back and cancelled; the command names only
    // the position.
    for position in [1, 3] {
        command(
            doc,
            json!({"cmd": "set_marker", "position": position, "temporary": true}),
        );
    }
    assert_eq!(shown(doc), between);
    assert_eq!(doc.undo_depth(), depth);
    // An edit saved: the marker rolled back and moved back as a step.
    doc.set_marker(1).unwrap();
    doc.set_marker(3).unwrap();
    assert_eq!(shown(doc), between);
    // Undone to the end, a position alone is after every entry there.
    while doc.undo_depth() >= depth {
        doc.undo().unwrap();
    }
    doc.set_marker(3).unwrap();
    assert_eq!(
        query(doc, json!({"query": "timeline"}))["marker_entries"],
        json!(3)
    );
    // More entries than there are, and a side for a preview, are refused.
    for refused in [
        json!({"cmd": "set_marker", "position": 3, "entries": 4}),
        json!({"cmd": "set_marker", "position": 1, "entries": 0, "temporary": true}),
    ] {
        assert!(doc.command(&refused.to_string()).is_err(), "{refused}");
    }
}

#[test]
fn a_design_saved_before_has_no_entries_and_gets_none() {
    let c = copies();
    let mut saved: Value = serde_json::from_str(&c.doc.to_json()).unwrap();
    assert_eq!(saved["timeline_entries"].as_array().unwrap().len(), 4);
    let mut unknown = saved.clone();
    let fields = saved.as_object_mut().unwrap();
    fields.remove("timeline_entries");
    fields.remove("marker_before_entry");
    let old = Document::from_json(&saved.to_string(), MockKernel::default()).unwrap();
    let timeline = query(&old, json!({"query": "timeline"}));
    assert!(timeline.get("entries").is_none(), "{timeline}");
    assert!(timeline.get("marker_entries").is_none(), "{timeline}");
    let again: Value = serde_json::from_str(&old.to_json()).unwrap();
    assert!(again.get("timeline_entries").is_none());
    // An entry of an occurrence the design does not have is refused.
    unknown["timeline_entries"][0]["occurrence"] = json!("O99");
    assert!(Document::from_json(&unknown.to_string(), MockKernel::default()).is_err());
}
