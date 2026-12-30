// SPDX-License-Identifier: MIT
//! New Bodies and New Components of Extrude and Revolve (mitcad#7513), with
//! the mock kernel fusing touching areas as the geometry does: a body or a
//! component of its own for each selected area, touching ones too; which one
//! is whose when profiles are added, removed or reordered, when a line cuts
//! an area and when the operation changes; one timeline item, one undo step
//! and one evaluation however many there are.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::{Document, FeatureDef, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn try_command(doc: &mut Document<MockKernel>, command: &Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    try_command(doc, &value).unwrap_or_else(|e| panic!("{value}: {e}"))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn uid(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// The middles of the five areas of [`sheet`]: the first two touch.
const AREAS: [[f64; 2]; 5] = [
    [15.0, 5.0],
    [25.0, 5.0],
    [42.0, 2.0],
    [52.0, 2.0],
    [62.0, 2.0],
];

/// Sketch1 (F1) with a 20 x 10 rectangle that a line parts into two areas
/// and three 5 x 5 squares apart.
fn sheet() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().fuses_regions.set(true);
    command(&mut doc, json!({"cmd": "sketch.create"}));
    for (corner, width, height) in [
        ([10, 0], 20, 10),
        ([40, 0], 5, 5),
        ([50, 0], 5, 5),
        ([60, 0], 5, 5),
    ] {
        command(
            &mut doc,
            json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": corner,
                   "width": width, "height": height}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [20, 0], "end": [20, 10]}),
    );
    doc
}

/// The profile that holds a point of Sketch1.
fn profile(doc: &Document<MockKernel>, point: [f64; 2]) -> Value {
    let found = query(
        doc,
        json!({"query": "profiles", "sketch": "F1", "point": point}),
    );
    json!({"sketch": "F1", "region": found[0]["region"]})
}

fn profiles(doc: &Document<MockKernel>, which: &[usize]) -> Value {
    which.iter().map(|i| profile(doc, AREAS[*i])).collect()
}

fn extrude(profiles: &Value, operation: &str) -> Value {
    json!({"type": "extrude", "profiles": profiles, "operation": operation,
           "extent": {"type": "distance", "distance": 4}})
}

fn add(doc: &mut Document<MockKernel>, def: &Value) -> Value {
    let answer = command(doc, json!({"cmd": "add_feature", "def": def}));
    ok(doc, uid(&answer));
    answer
}

fn edit(doc: &mut Document<MockKernel>, feature: FeatureUid, def: &Value) -> Value {
    let answer = command(
        doc,
        json!({"cmd": "edit_feature", "uid": feature, "def": def}),
    );
    ok(doc, feature);
    answer
}

fn ok(doc: &Document<MockKernel>, feature: FeatureUid) {
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok), "{feature}");
}

fn body_count(doc: &Document<MockKernel>) -> usize {
    doc.bodies().len()
}

/// The components' names, in the order they were made.
fn components(doc: &Document<MockKernel>) -> Vec<String> {
    let made = &doc.assembly().components;
    made.iter().map(|c| c.name.clone()).collect()
}

/// The body and the component the answer gives for the area `i` of
/// [`AREAS`].
fn made_of(
    doc: &Document<MockKernel>,
    answer: &Value,
    i: usize,
) -> (BodyUid, Option<ComponentUid>) {
    let region = profile(doc, AREAS[i])["region"].clone();
    let row = answer["areas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["profiles"][0]["region"] == region)
        .unwrap_or_else(|| panic!("no area {i} in {answer}"));
    assert_eq!(row["bodies"].as_array().unwrap().len(), 1, "{row}");
    (
        row["bodies"][0].as_str().unwrap().parse().unwrap(),
        row["component"].as_str().map(|c| c.parse().unwrap()),
    )
}

fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.fuses_regions.set(true);
    let mut loaded = Document::from_json(&doc.to_json(), kernel).unwrap();
    loaded.recompute();
    loaded
}

#[test]
fn each_area_makes_a_body_or_a_component_of_its_own() {
    // (operation, bodies, components): New Body joins the two that touch.
    for (operation, bodies, made) in [
        ("new_body", 4, 0),
        ("new_bodies", 5, 0),
        ("new_component", 4, 1),
        ("new_components", 5, 5),
    ] {
        let mut doc = sheet();
        let picked = profiles(&doc, &[0, 1, 2, 3, 4]);
        let depth = doc.undo_depth();
        let answer = add(&mut doc, &extrude(&picked, operation));
        assert_eq!(body_count(&doc), bodies, "{operation}");
        let names: Vec<String> = (1..=made).map(|n| format!("Component{n}")).collect();
        assert_eq!(components(&doc), names, "{operation}");
        // One undo step, one item of the timeline that names what it made.
        assert_eq!(doc.undo_depth(), depth + 1);
        let timeline = query(&doc, json!({"query": "timeline"}));
        let items = timeline["features"].as_array().unwrap();
        assert_eq!(items.len(), 2, "{operation}");
        let listed = items[1]["made_components"].as_array().map_or(0, Vec::len);
        assert_eq!(listed, made, "{operation}");
        assert_eq!(
            items[1].get("made_component").is_some(),
            made == 1,
            "{operation}"
        );
        if bodies == 5 {
            let mut each: Vec<_> = (0..5).map(|i| made_of(&doc, &answer, i)).collect();
            for (body, component) in &each {
                let owner = component.unwrap_or(ComponentUid::ROOT);
                assert_eq!(doc.body_component(*body), Some(owner), "{operation}");
            }
            each.dedup();
            assert_eq!(each.len(), 5, "{operation}");
        }
        let after = reopened(&doc);
        assert_eq!(
            (body_count(&after), components(&after)),
            (bodies, names.clone())
        );
        doc.undo();
        assert_eq!(
            (body_count(&doc), components(&doc).len()),
            (0, 0),
            "{operation}"
        );
        doc.redo();
        assert_eq!(
            (body_count(&doc), components(&doc)),
            (bodies, names),
            "{operation}"
        );
    }
}

#[test]
fn an_area_keeps_its_hole_and_a_text_is_one_area() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 20, "height": 20}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [10, 10], "diameter": 6}),
    );
    let text = command(
        &mut doc,
        json!({"cmd": "sketch.add_text", "sketch": "F1", "value": "'IO'", "at": [40, 0],
               "height": 10}),
    );
    let text = text["texts"][0].as_str().unwrap().to_owned();
    let picked = json!([profile(&doc, [2.0, 2.0]),
                        {"sketch": "F1", "region": format!("r{{{text}}}")}]);
    let made = uid(&add(&mut doc, &extrude(&picked, "new_components")));
    // The frame with its hole (five walls and two caps), and the two letters
    // in one component.
    let of = |doc: &Document<MockKernel>, n: usize| {
        let component = doc.assembly().components[n].uid;
        doc.component_bodies(component)
    };
    assert_eq!(components(&doc).len(), 2);
    let frame = of(&doc, 0);
    assert_eq!(frame.len(), 1);
    assert_eq!(doc.body_shape(frame[0]).unwrap().faces.len(), 7);
    assert_eq!(of(&doc, 1).len(), 2);
    edit(&mut doc, made, &extrude(&picked, "new_bodies"));
    assert_eq!((body_count(&doc), components(&doc).len()), (3, 0));
}

#[test]
fn what_an_area_made_stays_when_other_profiles_change() {
    let mut doc = sheet();
    let picked = profiles(&doc, &[0, 1, 2, 3]);
    let first = add(&mut doc, &extrude(&picked, "new_components"));
    let made = uid(&first);
    let before: Vec<_> = (0..4).map(|i| made_of(&doc, &first, i)).collect();
    let (body, component) = (before[3].0, before[3].1.unwrap());
    command(
        &mut doc,
        json!({"cmd": "rename_component", "component": component, "name": "Clip"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": body, "material": "aluminum"}),
    );
    let joint = command(
        &mut doc,
        json!({"cmd": "add_as_built_joint", "kind": "rigid", "a": "Clip:1", "b": "Component1:1"}),
    );
    // The second goes, the fifth comes, and the order is another.
    let depth = doc.undo_depth();
    let picked = profiles(&doc, &[4, 3, 0, 2]);
    let second = edit(&mut doc, made, &extrude(&picked, "new_components"));
    assert_eq!(doc.undo_depth(), depth + 1);
    for i in [0, 2, 3] {
        assert_eq!(made_of(&doc, &second, i), before[i], "area {i}");
    }
    let (new_body, new_component) = made_of(&doc, &second, 4);
    assert!(
        before
            .iter()
            .all(|(b, c)| *b != new_body && *c != new_component)
    );
    assert!(!doc.assembly().exists(before[1].1.unwrap()));
    assert_eq!(doc.assembly().name(component), "Clip");
    let bodies = query(&doc, json!({"query": "bodies"}));
    let kept = bodies
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == json!(body))
        .unwrap();
    assert_eq!(kept["material"], json!("aluminum"), "{kept}");
    ok(&doc, uid(&joint));
    // The second picked again is a new area.
    let picked = profiles(&doc, &[0, 1, 2, 3]);
    let third = edit(&mut doc, made, &extrude(&picked, "new_components"));
    assert_ne!(made_of(&doc, &third, 1).0, before[1].0);
}

#[test]
fn a_component_that_holds_something_refuses_to_lose_its_profile() {
    let mut doc = sheet();
    let picked = profiles(&doc, &[2, 3]);
    let made = uid(&add(&mut doc, &extrude(&picked, "new_components")));
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "Component2"}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let left = extrude(&profiles(&doc, &[2]), "new_components");
    let refused = try_command(
        &mut doc,
        &json!({"cmd": "edit_feature", "uid": made, "def": left}),
    );
    let said = refused.unwrap_err();
    assert!(
        said.contains("Component2") && said.contains("its profile"),
        "{said}"
    );
    assert_eq!(body_count(&doc), 2);
}

#[test]
fn a_line_across_an_area_keeps_its_one_component() {
    let mut doc = sheet();
    let picked = profiles(&doc, &[2, 3]);
    let first = add(&mut doc, &extrude(&picked, "new_components"));
    let before = made_of(&doc, &first, 3);
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [42, 0], "end": [42, 5]}),
    );
    ok(&doc, uid(&first));
    assert_eq!((body_count(&doc), components(&doc).len()), (2, 2));
    assert_eq!(doc.body_component(before.0), before.1);
}

/// The edge between two side walls of a body that no other body has.
fn own_corner(doc: &Document<MockKernel>, body: BodyUid, other: BodyUid) -> EdgeName {
    let shared = &doc.body_shape(other).unwrap().faces;
    let (a, b) = doc
        .body_shape(body)
        .unwrap()
        .edges
        .iter()
        .find(|(a, b)| {
            [a, b]
                .iter()
                .all(|f| f.role == "side" && !shared.contains(f))
        })
        .unwrap()
        .clone();
    EdgeName::new(a, b)
}

#[test]
fn a_later_fillet_follows_every_change_of_operation() {
    let mut doc = sheet();
    let base = json!([profile(&doc, AREAS[4])]);
    let base = BodyUid::new(uid(&add(&mut doc, &extrude(&base, "new_body"))), 0);
    let picked = profiles(&doc, &[0, 1, 2]);
    let first = add(&mut doc, &extrude(&picked, "new_bodies"));
    let made = uid(&first);
    let each: Vec<BodyUid> = (0..3).map(|i| made_of(&doc, &first, i).0).collect();
    let corners = [
        own_corner(&doc, each[1], each[0]),
        own_corner(&doc, each[2], each[0]),
    ];
    let mut fillets = Vec::new();
    for (body, edge) in [each[1], each[2]].into_iter().zip(&corners) {
        let fillet = json!({"type": "fillet", "body": body, "edges": [edge], "radius": 1});
        fillets.push(uid(&add(&mut doc, &fillet)));
    }
    let joined = |doc: &mut Document<MockKernel>, operation: &str| {
        let mut def = extrude(&picked, operation);
        if operation == "join" {
            def["participants"] = json!([base]);
        }
        edit(doc, made, &def);
        fillets.iter().for_each(|f| ok(doc, *f));
    };
    // Every operation from the one before it, and back. New Body and Join
    // have the touching areas in one body.
    let steps = [
        ("new_body", [each[0], each[2]]),
        ("new_bodies", [each[1], each[2]]),
        ("new_components", [each[1], each[2]]),
        ("new_component", [each[0], each[2]]),
        ("new_components", [each[1], each[2]]),
        ("join", [base, base]),
        ("new_components", [each[1], each[2]]),
        ("new_body", [each[0], each[2]]),
        ("join", [base, base]),
        ("new_bodies", [each[1], each[2]]),
    ];
    for (n, (operation, on)) in steps.into_iter().enumerate() {
        joined(&mut doc, operation);
        for (fillet, body) in fillets.iter().zip(on) {
            let entry = doc.feature(*fillet).unwrap();
            let FeatureDef::Fillet(def) = &entry.def else {
                panic!("step {n} {operation}: not a fillet");
            };
            assert_eq!(def.body, body, "step {n} {operation}");
            assert_eq!(
                Some(entry.component),
                doc.body_component(body),
                "step {n} {operation}"
            );
        }
        let made = match operation {
            "new_components" => 3,
            "new_component" => 1,
            _ => 0,
        };
        assert_eq!(components(&doc).len(), made, "step {n} {operation}");
    }
}

#[test]
fn a_feature_of_two_of_the_components_stays_and_says_why() {
    let mut doc = sheet();
    let picked = profiles(&doc, &[2, 3]);
    let first = add(&mut doc, &extrude(&picked, "new_bodies"));
    let (a, b) = (made_of(&doc, &first, 2).0, made_of(&doc, &first, 3).0);
    let combine = json!({"type": "combine", "target": a, "tools": [b], "operation": "join"});
    let combine = uid(&add(&mut doc, &combine));
    edit(&mut doc, uid(&first), &extrude(&picked, "new_components"));
    assert_eq!(doc.feature(combine).unwrap().component, ComponentUid::ROOT);
    let Some(FeatureStatus::Failed(error)) = doc.status(combine) else {
        panic!("the combine needs both bodies");
    };
    let said = error.agent_text();
    assert!(said.contains("belongs to Component1"), "{said}");
}

#[test]
fn copies_are_a_body_of_each_area_again() {
    let mut doc = sheet();
    let picked = profiles(&doc, &[0, 1, 2]);
    let made = uid(&add(&mut doc, &extrude(&picked, "new_bodies")));
    add(
        &mut doc,
        &json!({"type": "rectangular_pattern", "objects": {"type": "features", "features": [made]},
                "direction1": {"axis": {"type": "origin", "axis": "y"}, "quantity": 3,
                               "distance": 20},
                "distance_type": "spacing"}),
    );
    assert_eq!(body_count(&doc), 9);
    add(
        &mut doc,
        &json!({"type": "mirror", "objects": {"type": "features", "features": [made]},
                "plane": {"type": "fixed", "origin": [0, 0, 0], "normal": [1, 0, 0]}}),
    );
    assert_eq!(body_count(&doc), 12);
}

#[test]
fn one_of_the_components_is_pasted_and_deleted_alone() {
    let mut doc = sheet();
    let picked = profiles(&doc, &[2, 3, 4]);
    let made = uid(&add(&mut doc, &extrude(&picked, "new_components")));
    let copy = command(
        &mut doc,
        json!({"cmd": "paste_new", "occurrence": "Component2:1"}),
    );
    assert_eq!((body_count(&doc), components(&doc).len()), (4, 4));
    let copied: ComponentUid = copy["component"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.component_bodies(copied).len(), 1);
    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": "Component2:1"}),
    );
    assert_eq!((body_count(&doc), components(&doc).len()), (3, 3));
    ok(&doc, made);
    // The feature with all that is left of it, in one step.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": made}));
    assert_eq!((body_count(&doc), components(&doc).len()), (1, 1));
}

fn revolve(source: (&str, Value), operation: &str) -> Value {
    let mut def = json!({"type": "revolve", "axis": "y", "extent": {"type": "full"},
                         "operation": operation});
    def[source.0] = source.1;
    def
}

#[test]
fn a_revolve_turns_each_area_by_itself() {
    let mut doc = sheet();
    let picked = profiles(&doc, &[0, 1, 2]);
    let made = uid(&add(
        &mut doc,
        &revolve(("profiles", picked.clone()), "new_body"),
    ));
    assert_eq!(body_count(&doc), 2);
    edit(
        &mut doc,
        made,
        &revolve(("profiles", picked.clone()), "new_bodies"),
    );
    assert_eq!((body_count(&doc), components(&doc).len()), (3, 0));
    let all = edit(
        &mut doc,
        made,
        &revolve(("profiles", picked), "new_components"),
    );
    assert_eq!((body_count(&doc), components(&doc).len()), (3, 3));
    // The one in the middle goes; the others stay what they were.
    let left = profiles(&doc, &[0, 2]);
    let after = edit(
        &mut doc,
        made,
        &revolve(("profiles", left), "new_components"),
    );
    for i in [0, 2] {
        assert_eq!(made_of(&doc, &after, i), made_of(&doc, &all, i));
    }
    assert_eq!((body_count(&doc), components(&doc).len()), (2, 2));
    add(
        &mut doc,
        &json!({"type": "rectangular_pattern", "objects": {"type": "features", "features": [made]},
                "direction1": {"axis": {"type": "origin", "axis": "y"}, "quantity": 2,
                               "distance": 20},
                "distance_type": "spacing"}),
    );
    assert_eq!(body_count(&doc), 4);
}

#[test]
fn picked_curves_make_a_body_of_each_area_they_bound() {
    // The four sides of each of two squares, picked in turn.
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let mut sides = Vec::new();
    for x in [10, 30] {
        let made = command(
            &mut doc,
            json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [x, 0],
                   "width": 5, "height": 5}),
        );
        sides.push(made["curves"].as_array().unwrap().clone());
    }
    let picks: Vec<Value> = (0..4)
        .flat_map(|i| [sides[0][i].clone(), sides[1][i].clone()])
        .collect();
    let curves = json!([{"sketch": "F1", "curves": picks}]);
    let made = add(
        &mut doc,
        &revolve(("profile_curves", curves), "new_components"),
    );
    let areas = made["areas"].as_array().unwrap();
    assert_eq!(areas.len(), 2, "{made}");
    assert!(
        areas
            .iter()
            .all(|a| a["curves"].as_array().unwrap().len() == 4),
        "{made}"
    );
    assert_eq!((body_count(&doc), components(&doc).len()), (2, 2));
    // The curves of the first left out: the second keeps its body.
    let curves = json!([{"sketch": "F1", "curves": sides[1]}]);
    let left = edit(
        &mut doc,
        uid(&made),
        &revolve(("profile_curves", curves), "new_components"),
    );
    assert_eq!(left["areas"][0]["bodies"], areas[1]["bodies"], "{left}");
    assert_eq!(
        left["areas"][0]["component"], areas[1]["component"],
        "{left}"
    );
}

#[test]
fn other_commands_refuse_the_two_in_words() {
    let mut doc = sheet();
    let def = json!({"type": "box", "size": [1, 1, 1], "operation": "new_bodies"});
    let refused = try_command(&mut doc, &json!({"cmd": "add_feature", "def": def}));
    let said = refused.unwrap_err();
    assert!(
        said.contains("only Extrude and Revolve have the operation New Bodies"),
        "{said}"
    );
    let mut face = extrude(&json!([]), "new_bodies");
    let base = extrude(&profiles(&doc, &[2]), "new_body");
    let base = BodyUid::new(uid(&add(&mut doc, &base)), 0);
    let top = doc.body_shape(base).unwrap().faces[1].to_string();
    face["profile_face"] = json!({"body": base, "face": top});
    let refused = try_command(&mut doc, &json!({"cmd": "add_feature", "def": face}));
    assert!(refused.unwrap_err().contains("a body face is one area"));
}

#[test]
fn two_hundred_areas_are_one_step_and_one_evaluation() {
    let mut doc = Document::new(MockKernel::default());
    let mut entities = Vec::new();
    for i in 0..200 {
        let (point, circle) = (2 * i + 1, 2 * i + 2);
        entities.push(json!({"id": format!("p{point}"), "type": "point", "at": [10 * i, 0]}));
        entities.push(json!({"id": format!("c{circle}"), "type": "circle",
                             "center": format!("p{point}"), "radius": 2}));
    }
    let sketch = json!({"type": "sketch", "plane": "xy", "entities": entities});
    command(&mut doc, json!({"cmd": "add_feature", "def": sketch}));
    let found = query(&doc, json!({"query": "profiles"}));
    let picked: Value = found
        .as_array()
        .unwrap()
        .iter()
        .map(|p| json!({"sketch": "F1", "region": p["region"]}))
        .collect();
    let (depth, revision) = (doc.undo_depth(), doc.revision());
    let made = uid(&add(&mut doc, &extrude(&picked, "new_components")));
    assert_eq!((body_count(&doc), components(&doc).len()), (200, 200));
    // One step, one change of the design, the feature evaluated once and
    // each area swept once.
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.revision(), revision + 1);
    assert_eq!(doc.stats().evaluated, [made]);
    assert_eq!(doc.kernel().calls.borrow()["extrude"], 200);
    let timeline = query(&doc, json!({"query": "timeline"}));
    assert_eq!(timeline["features"].as_array().unwrap().len(), 2);
}
