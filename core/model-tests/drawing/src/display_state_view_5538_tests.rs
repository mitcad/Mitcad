// SPDX-License-Identifier: MIT
//! A drawing view of a Display State (mitcad#5538, follow-up of
//! mitcad#5530, GitHub mitcad/Mitcad#1759) on the mock kernel: a base
//! view whose subject is `{"type": "display_state", "name": …}` projects
//! the bodies the state shows (its View › Show kinds and light bulbs: here
//! the surface body and an occurrence hidden), worked out whenever it is
//! drawn without applying the state, so that it follows the state when the
//! state is saved again or renamed; a state that is deleted leaves it
//! drawing what the design shows, with a warning. The design's own display
//! stays as it is.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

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

fn body(name: &str, history: &str) -> ImportBody<MockShape> {
    ImportBody {
        name: Some(name.to_owned()),
        color: None,
        shape: MockShape::imported(history, 4),
        face_colors: Vec::new(),
    }
}

/// The root with a solid and a surface body; Bracket placed in the root
/// with a solid (Clip); a Display State "Solids" saved while View › Show
/// hid the surface bodies and Bracket's light bulb was off; then everything
/// shown again; a drawing D1.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.add_base_feature(BaseInput::new(vec![
        body("Solid", "solid"),
        body("Surface", "sheet"),
    ]))
    .unwrap();
    let (_, bracket) = doc
        .create_component(Some("Bracket"), Transform::IDENTITY, true)
        .unwrap();
    doc.add_base_feature(BaseInput::new(vec![body("Clip", "clip")]))
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let occurrence = bracket.to_string();
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "surface_bodies": false}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_visible", "occurrence": occurrence, "visible": false}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_display_state", "name": "Solids"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "surface_bodies": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_visible", "occurrence": occurrence, "visible": true}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// The first view of D1's first sheet in the `drawing` query.
fn first_view(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"][0].clone()
}

/// The shapes the kernel projected last, by their histories: how many,
/// how many surfaces and how many of Bracket's clip.
fn last_projected(doc: &Document<MockKernel>) -> (usize, usize, usize) {
    let projected = doc.kernel().projected.borrow().last().cloned().unwrap();
    let count = |word: &str| projected.iter().filter(|h| h.contains(word)).count();
    (projected.len(), count("sheet"), count("clip"))
}

fn own_display(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["display"].clone()
}

#[test]
fn a_view_of_a_display_state_projects_what_the_state_shows_and_follows_it() {
    let mut doc = design();
    let before = own_display(&doc);
    let view = |state: &str| {
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1",
               "subject": {"type": "display_state", "name": state}})
    };
    let error = refused(&mut doc, view("Nope"));
    assert!(error.contains("there is no display state Nope"), "{error}");

    // The state's bodies alone: the solid, not the surface it hides nor
    // Bracket's clip.
    command(&mut doc, view("Solids"));
    let drawn = first_view(&doc);
    assert_eq!(
        drawn["subject"],
        json!({"type": "display_state", "name": "Solids"}),
        "{drawn}"
    );
    assert_eq!(drawn.get("warnings"), None, "{drawn}");
    assert_eq!(last_projected(&doc), (1, 0, 0));
    // Nothing of the design's display changed: it shows all three.
    assert_eq!(own_display(&doc), before);
    assert_eq!(
        query(&doc, json!({"query": "instances", "shown": true}))
            .as_array()
            .unwrap()
            .len(),
        3
    );

    // The state saved again with Bracket shown: the view follows.
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "surface_bodies": false}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_display_state", "name": "Solids", "replace": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "surface_bodies": true}),
    );
    first_view(&doc);
    assert_eq!(last_projected(&doc), (2, 0, 1));

    // Renamed: the view's subject follows, drawn as before.
    command(
        &mut doc,
        json!({"cmd": "rename_display_state", "name": "Solids", "new_name": "Clean"}),
    );
    let drawn = first_view(&doc);
    assert_eq!(drawn["subject"]["name"], "Clean", "{drawn}");
    assert_eq!(drawn.get("warnings"), None, "{drawn}");
    assert_eq!(
        query(&doc, json!({"query": "display_states"}))[0]["drawing_views"][0]["view"],
        1
    );

    // In the design file, and read back.
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(first_view(&opened)["subject"], drawn["subject"]);

    // Deleted: the view keeps its name and draws what the design shows,
    // with a warning in words; the command lists it.
    let result = command(
        &mut doc,
        json!({"cmd": "delete_display_state", "name": "Clean"}),
    );
    assert_eq!(result["drawing_views"][0]["view"], 1, "{result}");
    let drawn = first_view(&doc);
    assert_eq!(drawn["subject"]["name"], "Clean", "{drawn}");
    let warnings = drawn["warnings"].to_string();
    assert!(warnings.contains("display state is gone"), "{warnings}");
    assert_eq!(last_projected(&doc), (3, 1, 1));

    // Undone: the state is there again and the view shows by it, without
    // the warning.
    doc.undo();
    let drawn = first_view(&doc);
    assert_eq!(drawn.get("warnings"), None, "{drawn}");
    assert_eq!(
        query(&doc, json!({"query": "display_states"}))[0]["drawing_views"][0]["view"],
        1
    );
}
