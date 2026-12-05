// SPDX-License-Identifier: MIT
//! Annotations scoped to the model view (mitcad#3248, GitHub
//! mitcad/Mitcad#891): each entry of the `annotations` query names the
//! features its picks are on (`features`) and says when the bodies it
//! points at are not shown (`geometry_hidden`: a body's light bulb, an
//! occurrence's, Isolate), its own light bulb as it is. Two bodies with a
//! note on each, a dimension across both with a frame under it, an
//! annotation on the origin's planes alone, notes on two placements of one
//! component, and an edit's roll-back.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn annotation(doc: &Document<MockKernel>, name: &str) -> Value {
    let answer: Value =
        serde_json::from_str(&doc.query(r#"{"query": "annotations"}"#).unwrap()).unwrap();
    answer
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {name}"))
}

/// Whether the model view leaves the annotation out for its bodies.
fn geometry_hidden(doc: &Document<MockKernel>, name: &str) -> bool {
    let found = annotation(doc, name);
    match found.get("geometry_hidden") {
        None => false,
        Some(Value::Bool(true)) => true,
        Some(other) => panic!("{name}: geometry_hidden {other} in {found}"),
    }
}

fn features(doc: &Document<MockKernel>, name: &str) -> Vec<String> {
    let found = annotation(doc, name);
    found["features"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: no features in {found}"))
        .iter()
        .map(|f| f.as_str().unwrap().to_owned())
        .collect()
}

fn top(body: &str) -> Value {
    let feature = body.split('.').next().unwrap();
    json!({"body": body, "face": format!("{feature}:end({R})")})
}

/// Two 20 mm blocks: Body1 (F2.b0) at the origin, Body2 (F4.b0) 40 mm
/// along X; a note on each one's top, Note1 and Note2.
fn two_bodies() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [40, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "add_annotation", "a": top("F2.b0"), "text": "Deburr", "at": [5, 5, 20],
               "name": "Note1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_annotation", "a": top("F4.b0"), "text": "Polish", "at": [45, 5, 20],
               "name": "Note2"}),
    );
    doc
}

#[test]
fn a_note_follows_its_bodys_light_bulb_and_isolate() {
    let mut doc = two_bodies();
    for name in ["Note1", "Note2"] {
        let note = annotation(&doc, name);
        assert!(note.get("error").is_none(), "{note}");
        assert!(!geometry_hidden(&doc, name), "{note}");
    }
    // The features the notes are on: the edit of either shows its own.
    assert!(features(&doc, "Note1").contains(&"F2".to_owned()));
    assert!(!features(&doc, "Note1").contains(&"F4".to_owned()));
    assert!(features(&doc, "Note2").contains(&"F4".to_owned()));
    assert!(!features(&doc, "Note2").contains(&"F2".to_owned()));

    // Body2 hidden: its note goes from the view, its light bulb stays on.
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F4.b0", "visible": false}),
    );
    assert!(geometry_hidden(&doc, "Note2"));
    assert_eq!(annotation(&doc, "Note2")["visible"], true);
    assert!(!geometry_hidden(&doc, "Note1"));
    // Shown again: back.
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F4.b0", "visible": true}),
    );
    assert!(!geometry_hidden(&doc, "Note2"));

    // Body1 isolated: Body2's note goes; Unisolate brings it back.
    command(
        &mut doc,
        json!({"cmd": "set_isolation", "items": [{"body": "F2.b0"}]}),
    );
    assert!(geometry_hidden(&doc, "Note2"));
    assert!(!geometry_hidden(&doc, "Note1"));
    command(&mut doc, json!({"cmd": "set_isolation", "items": []}));
    assert!(!geometry_hidden(&doc, "Note1") && !geometry_hidden(&doc, "Note2"));

    // A note's own light bulb is its own: off, its body shown, nothing
    // said of its geometry; its body hidden as well, both said.
    command(
        &mut doc,
        json!({"cmd": "edit_annotation", "name": "Note1", "visible": false}),
    );
    assert!(!geometry_hidden(&doc, "Note1"));
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F2.b0", "visible": false}),
    );
    let note = annotation(&doc, "Note1");
    assert_eq!(note["visible"], false, "{note}");
    assert_eq!(note["geometry_hidden"], true, "{note}");
}

#[test]
fn a_dimension_across_two_bodies_needs_both_and_the_origin_none() {
    let mut doc = two_bodies();
    // Body1's top to Body2's bottom, 20 mm apart.
    let bottom = json!({"body": "F4.b0", "face": format!("F4:start({R})")});
    command(
        &mut doc,
        json!({"cmd": "add_annotation", "a": top("F2.b0"), "b": bottom, "name": "Gap"}),
    );
    let gap = annotation(&doc, "Gap");
    assert!(gap.get("error").is_none(), "{gap}");
    command(
        &mut doc,
        json!({"cmd": "add_annotation", "a": top("F2.b0"), "on": "Gap", "name": "GapFrame",
               "frame": {"characteristic": "flatness", "value": 0.03}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_annotation", "a": {"datum": "xy"}, "b": {"datum": "yz"},
               "name": "Planes"}),
    );
    for name in ["Gap", "GapFrame", "Planes"] {
        assert!(!geometry_hidden(&doc, name), "{name}");
    }
    // Both bodies' features; the frame's are its dimension's too.
    for name in ["Gap", "GapFrame"] {
        let named = features(&doc, name);
        assert!(
            named.contains(&"F2".to_owned()) && named.contains(&"F4".to_owned()),
            "{name}: {named:?}"
        );
    }
    // On the origin's planes alone: no feature, no body.
    assert!(features(&doc, "Planes").is_empty());

    // Either body hidden: the dimension and the frame under it go, the
    // frame also when its own pick's body is the one shown.
    for hidden in ["F2.b0", "F4.b0"] {
        command(
            &mut doc,
            json!({"cmd": "set_body_visible", "uid": hidden, "visible": false}),
        );
        assert!(geometry_hidden(&doc, "Gap"), "{hidden}");
        assert!(geometry_hidden(&doc, "GapFrame"), "{hidden}");
        assert!(!geometry_hidden(&doc, "Planes"), "{hidden}");
        command(
            &mut doc,
            json!({"cmd": "set_body_visible", "uid": hidden, "visible": true}),
        );
        assert!(!geometry_hidden(&doc, "Gap") && !geometry_hidden(&doc, "GapFrame"));
    }
    // Everything isolated away from the origin: the planes' annotation
    // stays.
    command(
        &mut doc,
        json!({"cmd": "set_isolation", "items": [{"body": "F4.b0"}]}),
    );
    assert!(geometry_hidden(&doc, "Gap") && geometry_hidden(&doc, "Note1"));
    assert!(!geometry_hidden(&doc, "Planes") && !geometry_hidden(&doc, "Note2"));
}

#[test]
fn notes_on_two_placements_of_a_component_follow_their_own() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Block"}),
    );
    let first = made["occurrence"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    let copied = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first,
               "transform": {"translation": [100, 0, 0]}}),
    );
    let second = copied["occurrence"].as_str().unwrap().to_owned();
    for (name, occurrence) in [("OnFirst", &first), ("OnSecond", &second)] {
        let mut pick = top("F2.b0");
        pick["occurrence"] = json!(occurrence);
        command(
            &mut doc,
            json!({"cmd": "add_annotation", "a": pick, "text": name, "at": [5, 5, 20],
                   "name": name}),
        );
        let note = annotation(&doc, name);
        assert!(note.get("error").is_none(), "{note}");
        assert!(!geometry_hidden(&doc, name), "{note}");
    }

    // The second placement hidden: only its note goes.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_visible", "occurrence": second, "visible": false}),
    );
    assert!(geometry_hidden(&doc, "OnSecond"));
    assert!(!geometry_hidden(&doc, "OnFirst"));
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_visible", "occurrence": second, "visible": true}),
    );
    assert!(!geometry_hidden(&doc, "OnSecond"));

    // The first placement isolated, then the body at the second.
    command(
        &mut doc,
        json!({"cmd": "set_isolation", "items": [{"occurrence": first}]}),
    );
    assert!(geometry_hidden(&doc, "OnSecond") && !geometry_hidden(&doc, "OnFirst"));
    command(
        &mut doc,
        json!({"cmd": "set_isolation", "items": [{"body": "F2.b0", "occurrence": second}]}),
    );
    assert!(geometry_hidden(&doc, "OnFirst") && !geometry_hidden(&doc, "OnSecond"));
    command(&mut doc, json!({"cmd": "set_isolation", "items": []}));
    assert!(!geometry_hidden(&doc, "OnFirst") && !geometry_hidden(&doc, "OnSecond"));

    // The body's own light bulb hides it at every placement.
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F2.b0", "visible": false}),
    );
    assert!(geometry_hidden(&doc, "OnFirst") && geometry_hidden(&doc, "OnSecond"));
}

#[test]
fn an_edits_roll_back_keeps_the_features_a_note_is_on() {
    // Editing Body2's extrusion rolls the timeline back to just before it:
    // its note is rolled back with it and still names it, so that the
    // application shows that note (as it was drawn) and leaves Body1's
    // out while the edit is open.
    let mut doc = two_bodies();
    command(&mut doc, json!({"cmd": "set_marker", "position": 3}));
    let rolled = annotation(&doc, "Note2");
    assert_eq!(rolled["rolled_back"], true, "{rolled}");
    assert!(features(&doc, "Note2").contains(&"F4".to_owned()));
    let other = annotation(&doc, "Note1");
    assert!(other.get("error").is_none(), "{other}");
    assert!(!features(&doc, "Note1").contains(&"F4".to_owned()));
    // The edit ended: as before, nothing stored changed.
    command(&mut doc, json!({"cmd": "set_marker", "position": 4}));
    for name in ["Note1", "Note2"] {
        let note = annotation(&doc, name);
        assert!(note.get("rolled_back").is_none(), "{note}");
        assert!(!geometry_hidden(&doc, name), "{note}");
        assert_eq!(note["visible"], true, "{note}");
    }
}
