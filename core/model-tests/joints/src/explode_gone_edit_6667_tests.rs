// SPDX-License-Identifier: MIT
//! Edits of an explode view one of whose steps takes its direction or axis
//! from an occurrence that is gone (mitcad#6667), with the mock kernel: the
//! edits of the rest of the view are done and the step stays as it was; a
//! step given such a direction or axis is refused in words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::explode::{AXIS_ELSEWHERE, DIRECTION_ELSEWHERE};
use mitcad_model::features::{OccurrencePath, SketchPlane};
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

/// A 10 x 10 x 5 block in the active component.
fn block_in(doc: &mut Doc) -> FeatureUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid
}

/// A component with a block placed at `at` in the active component, which
/// stays active.
fn part(doc: &mut Doc, name: &str, at: [f64; 3]) -> OccurrenceUid {
    let active = doc.assembly().active;
    let (_, occurrence) = doc
        .create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    block_in(doc);
    doc.activate_component(active).unwrap();
    occurrence
}

fn views(doc: &Doc) -> Value {
    query(doc, json!({"query": "explode_views"}))
}

/// The steps of the design's one view, as kept.
fn steps(doc: &Doc) -> Vec<Value> {
    views(doc)[0]["steps"].as_array().unwrap().clone()
}

fn step(doc: &Doc, name: &str) -> Value {
    steps(doc)
        .into_iter()
        .find(|s| s["name"] == name)
        .unwrap_or_else(|| panic!("no step {name} in {}", views(doc)))
}

/// What the explode says of the view's steps, without the view's name.
fn said(doc: &Doc, view: &str) -> Vec<String> {
    let shown = query(doc, json!({"query": "explode_view", "name": view}));
    shown["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            let text = w.as_str().unwrap();
            text.strip_prefix(&format!("{view}, "))
                .unwrap_or_else(|| panic!("not of {view}: {text}"))
                .to_owned()
        })
        .collect()
}

/// The z axis of an occurrence's component.
fn z_of(occurrence: &str) -> Value {
    json!({"occurrence": occurrence, "geometry": "z"})
}

#[test]
fn a_view_is_edited_after_the_occurrence_of_a_steps_axis_is_deleted() {
    let mut doc = Document::new(MockKernel::default());
    part(&mut doc, "Plate", [0.0, 0.0, 0.0]);
    part(&mut doc, "Lid", [0.0, 0.0, 30.0]);
    let wall = part(&mut doc, "Wall", [22.0, 0.0, 5.0]);
    command(
        &mut doc,
        json!({"cmd": "add_explode_view", "name": "Apart", "steps": [
            {"name": "Along", "occurrences": ["Lid:1"], "distance": 10, "direction": z_of("Wall:1")},
            {"name": "About", "occurrences": ["Lid:1"], "angle": 90, "axis": z_of("Wall:1")},
            {"name": "Side", "occurrences": ["Plate:1"], "distance": 7, "direction": "y"}]}),
    );
    assert!(said(&doc, "Apart").is_empty(), "{:?}", said(&doc, "Apart"));

    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": wall.to_string()}),
    );
    let gone = said(&doc, "Apart");
    assert_eq!(gone.len(), 2, "{gone:?}");
    assert!(
        gone[0].starts_with("Along: its direction cannot be found ("),
        "{gone:?}"
    );
    assert!(
        gone[1].starts_with("About: its axis cannot be found ("),
        "{gone:?}"
    );
    let direction = step(&doc, "Along")["direction"].clone();
    let axis = step(&doc, "About")["axis"].clone();
    assert_eq!(direction["geometry"], "z", "{direction}");

    // Each edit is done as one undo step; the two steps keep what they had
    // and say what they said.
    let edit = |doc: &mut Doc, view: &str, edit: Value| {
        let depth = doc.undo_depth();
        let result = command(doc, edit.clone());
        assert_eq!(doc.undo_depth(), depth + 1, "{edit}");
        assert_eq!(said(doc, view), gone, "{edit}");
        let (along, about) = (step(doc, "Along"), step(doc, "About"));
        assert_eq!(along["direction"], direction, "{edit}");
        assert_eq!(along["distance"], "10 mm", "{edit}");
        assert_eq!(about["axis"], axis, "{edit}");
        assert_eq!(about["angle"], "90 deg", "{edit}");
        result
    };

    edit(
        &mut doc,
        "Shown",
        json!({"cmd": "edit_explode_view", "name": "Apart", "new_name": "Shown"}),
    );
    assert_eq!(views(&doc)[0]["name"], "Shown");

    edit(
        &mut doc,
        "Shown",
        json!({"cmd": "edit_explode_view", "name": "Shown", "trails": false}),
    );
    assert!(steps(&doc).iter().all(|s| s["trails"] == false));

    edit(
        &mut doc,
        "Shown",
        json!({"cmd": "edit_explode_view", "name": "Shown", "step": 2, "set": {"distance": 12}}),
    );
    assert_eq!(step(&doc, "Side")["distance"], "12 mm");

    edit(
        &mut doc,
        "Shown",
        json!({"cmd": "edit_explode_view", "name": "Shown", "add_step":
            {"name": "Up", "occurrences": ["Lid:1"], "distance": 5, "direction": "z"}}),
    );
    assert_eq!(steps(&doc).len(), 4);

    edit(
        &mut doc,
        "Shown",
        json!({"cmd": "edit_explode_view", "name": "Shown", "move_step": 3, "to": 0}),
    );
    assert_eq!(steps(&doc)[0]["name"], "Up");

    let before = steps(&doc);
    let made = edit(
        &mut doc,
        "Shown",
        json!({"cmd": "auto_explode", "name": "Shown", "append": true}),
    );
    let after = steps(&doc);
    assert_eq!(made["steps"], after.len());
    assert!(after.len() > before.len(), "{after:?}");
    // The steps it had, as they were. Their numbers in the assembly
    // instructions, whose first step is the view's last, move on by the
    // added steps (mitcad#7285).
    let mut had = before;
    for (i, step) in had.iter_mut().enumerate() {
        assert_eq!(after[i]["instruction"], after.len() - i, "{after:?}");
        step["instruction"] = after[i]["instruction"].clone();
    }
    assert_eq!(after[..had.len()], had[..]);

    // The gone axis is the steps' own: another step does not get it.
    let mut copied = doc.explode_view("Shown").unwrap().steps.clone();
    copied.push(copied[1].clone());
    let error = doc
        .edit_explode_view("Shown", None, Some(copied))
        .unwrap_err()
        .to_string();
    assert!(error.contains(DIRECTION_ELSEWHERE), "{error}");
    assert_eq!(steps(&doc), after);
}

/// The view of a component that lost its last occurrence, and a step whose
/// body is gone, are edited too.
#[test]
fn a_view_is_edited_after_its_component_lost_its_last_occurrence_and_a_body() {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    let kept = BodyUid::new(block_in(&mut doc), 0);
    let cut = block_in(&mut doc);
    part(&mut doc, "Bolt", [0.0, 0.0, 20.0]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_explode_view", "name": "Inner", "component": "Frame", "steps": [
            {"name": "Along", "bodies": [kept], "distance": 10, "direction": z_of("Bolt:1")},
            {"name": "Side", "bodies": [BodyUid::new(cut, 0)], "distance": 7, "direction": "y"}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "reparent_occurrence", "occurrence": "Frame:1/Bolt:1", "parent": ""}),
    );
    command(&mut doc, json!({"cmd": "delete_feature", "uid": cut}));
    let gone = said(&doc, "Inner");
    assert!(
        gone.iter()
            .any(|w| w.starts_with("Along: its direction cannot be found (")),
        "{gone:?}"
    );
    assert!(
        gone.iter().any(|w| w == "Side: a body it moved is gone"),
        "{gone:?}"
    );

    command(
        &mut doc,
        json!({"cmd": "edit_explode_view", "name": "Inner", "new_name": "Shown",
               "trails": false}),
    );
    assert_eq!(views(&doc)[0]["name"], "Shown");
    assert!(steps(&doc).iter().all(|s| s["trails"] == false));
    assert_eq!(said(&doc, "Shown"), gone);
}

#[test]
fn a_direction_outside_the_views_component_is_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    part(&mut doc, "Bolt", [0.0, 0.0, 20.0]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let pin = part(&mut doc, "Pin", [50.0, 0.0, 0.0]);
    command(
        &mut doc,
        json!({"cmd": "add_explode_view", "name": "Inner", "component": "Frame", "steps": [
            {"occurrences": ["Bolt:1"], "distance": 10, "direction": z_of("Bolt:1")},
            {"occurrences": ["Bolt:1"], "angle": 90, "axis": "z"}]}),
    );
    let before = views(&doc);
    let depth = doc.undo_depth();

    // As the Explode Step panel gives a pick: by its number.
    let outside = z_of(&pin.to_string());
    for (edit, words) in [
        (
            json!({"cmd": "edit_explode_view", "name": "Inner", "step": 0,
                   "set": {"direction": outside}}),
            DIRECTION_ELSEWHERE,
        ),
        (
            json!({"cmd": "edit_explode_view", "name": "Inner", "step": 1,
                   "set": {"axis": outside}}),
            AXIS_ELSEWHERE,
        ),
        (
            json!({"cmd": "edit_explode_view", "name": "Inner", "add_step":
                {"occurrences": ["Bolt:1"], "distance": 5, "direction": outside}}),
            DIRECTION_ELSEWHERE,
        ),
        (
            json!({"cmd": "add_explode_view", "name": "Other", "component": "Frame", "steps": [
                {"occurrences": ["Bolt:1"], "angle": 5, "axis": outside}]}),
            AXIS_ELSEWHERE,
        ),
    ] {
        let error = doc.command(&edit.to_string()).unwrap_err().to_string();
        assert!(error.contains(words), "{edit}: {error}");
        assert!(!error.contains(&pin.to_string()), "{edit}: {error}");
    }

    // The document's own check says the same of a path that is given.
    let mut steps = doc.explode_view("Inner").unwrap().steps.clone();
    steps[0].direction.as_mut().unwrap().occurrence = OccurrencePath(vec![pin]);
    let error = doc
        .edit_explode_view("Inner", None, Some(steps))
        .unwrap_err()
        .to_string();
    assert!(
        error.ends_with(&format!("Inner, Step 1: {DIRECTION_ELSEWHERE}")),
        "{error}"
    );
    assert!(!error.contains(&pin.to_string()), "{error}");

    assert_eq!(views(&doc), before);
    assert_eq!(doc.undo_depth(), depth);
}
