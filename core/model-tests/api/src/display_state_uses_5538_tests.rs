// SPDX-License-Identifier: MIT
//! A Display State chosen for a render, a drawing view or an export without
//! applying it (mitcad#5538, follow-up of mitcad#5530, GitHub
//! mitcad/Mitcad#1759), on the mock kernel: the `instances` query's
//! `display_state` lists what the state shows (what `mitcad-cli render`
//! renders), `export`'s `display_state` writes it, and a render shot keeps
//! one by name; the design's own display stays as it is and no undo step is
//! made. Renaming the state carries the shots along; deleting it leaves
//! them its name, with a warning. The drawing views' side is in
//! `core/model-tests/drawing` (`display_state_view_5538_tests.rs`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn query_refusal(doc: &Document<MockKernel>, query: Value) -> String {
    doc.query(&query.to_string())
        .expect_err("refused")
        .to_string()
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
/// with a solid of its own (Clip); a Display State "Solids" that hides the
/// surface bodies (View › Show) and Bracket (its light bulb), saved while
/// they were hidden; then everything shown again.
struct Design {
    doc: Document<MockKernel>,
    solid: String,
    surface: String,
    clip: String,
    bracket: OccurrenceUid,
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    let root = doc
        .add_base_feature(BaseInput::new(vec![
            body("Solid", "solid"),
            body("Surface", "sheet"),
        ]))
        .unwrap();
    let (solid, surface) = (
        root.bodies[0].uid.to_string(),
        root.bodies[1].uid.to_string(),
    );
    let (_, bracket) = doc
        .create_component(Some("Bracket"), Transform::IDENTITY, true)
        .unwrap();
    let clip = doc
        .add_base_feature(BaseInput::new(vec![body("Clip", "clip")]))
        .unwrap()
        .bodies[0]
        .uid
        .to_string();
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
    Design {
        doc,
        solid,
        surface,
        clip,
        bracket,
    }
}

/// The bodies of the `instances` query's answer, in its order.
fn bodies_of(answer: &Value) -> Vec<String> {
    answer
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["body"].as_str().unwrap().to_owned())
        .collect()
}

/// What the design's own display is: the `document` query's `display`,
/// the light bulbs of the bodies and the occurrences, and the undo depth.
fn own_display(doc: &Document<MockKernel>) -> (Value, Value, Value, usize) {
    let document = query(doc, json!({"query": "document"}));
    (
        document["display"].clone(),
        query(doc, json!({"query": "bodies"})),
        query(doc, json!({"query": "components"}))["occurrences"].clone(),
        doc.undo_depth(),
    )
}

#[test]
fn a_display_state_lists_and_exports_its_bodies_without_being_applied() {
    let Design {
        mut doc,
        solid,
        surface,
        clip,
        bracket,
    } = design();
    let before = own_display(&doc);
    // The design shows every body; the state its solid alone: the surface
    // hidden by View › Show, Bracket by its light bulb.
    let shown = query(&doc, json!({"query": "instances", "shown": true}));
    assert_eq!(
        bodies_of(&shown),
        [solid.clone(), surface.clone(), clip.clone()]
    );
    let by_state = query(
        &doc,
        json!({"query": "instances", "display_state": "Solids"}),
    );
    assert_eq!(
        bodies_of(&by_state),
        std::slice::from_ref(&solid),
        "{by_state}"
    );
    assert_eq!(by_state[0]["visible"], true);
    // Exactly what applying it shows.
    let mut applied = design().doc;
    command(
        &mut applied,
        json!({"cmd": "apply_display_state", "name": "Solids"}),
    );
    assert_eq!(
        bodies_of(&query(
            &applied,
            json!({"query": "instances", "shown": true})
        )),
        bodies_of(&by_state)
    );

    // Export's Visible bodies by the state: the solid alone, at its one
    // placement; `display_state` stands for `visible`.
    for export in [
        json!({"cmd": "export", "path": "state.obj", "display_state": "Solids"}),
        json!({"cmd": "export", "path": "state.obj", "visible": true, "display_state": "Solids"}),
    ] {
        let result = command(&mut doc, export);
        assert_eq!(result["bodies"], json!([solid]), "{result}");
    }
    let written = doc
        .kernel()
        .written_placements
        .borrow()
        .last()
        .cloned()
        .unwrap();
    assert_eq!(written.len(), 1, "{written:?}");
    // The design's own Visible bodies are all three.
    let result = command(
        &mut doc,
        json!({"cmd": "export", "path": "visible.obj", "visible": true}),
    );
    assert_eq!(result["bodies"], json!([solid, surface, clip]), "{result}");

    // Nothing of the design's display changed, and no undo step.
    assert_eq!(own_display(&doc), before);

    // A state the design does not have, and what does not go with it.
    let refused = query_refusal(&doc, json!({"query": "instances", "display_state": "Nope"}));
    assert!(
        refused.contains("there is no display state Nope"),
        "{refused}"
    );
    let refused = query_refusal(
        &doc,
        json!({"query": "instances", "display_state": "Solids", "hidden": true}),
    );
    assert!(refused.contains("not both"), "{refused}");
    let refused = refusal(
        &mut doc,
        json!({"cmd": "export", "path": "nope.obj", "display_state": "Nope"}),
    );
    assert!(
        refused.contains("there is no display state Nope"),
        "{refused}"
    );
    let refused = refusal(
        &mut doc,
        json!({"cmd": "export", "path": "listed.obj", "display_state": "Solids",
               "bodies": [surface]}),
    );
    assert!(refused.contains("give the bodies or visible"), "{refused}");

    // The state follows its own update: saved again with Bracket shown,
    // Clip is among its bodies; the surface stays hidden by it.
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
    let by_state = query(
        &doc,
        json!({"query": "instances", "display_state": "Solids"}),
    );
    assert_eq!(bodies_of(&by_state), [solid, clip], "{by_state}");
    assert_eq!(by_state[1]["path"], json!([bracket.to_string()]));
}

#[test]
fn a_render_shot_keeps_its_display_state_through_a_rename_and_a_delete() {
    let Design { mut doc, solid, .. } = design();
    let shot = |state: Value| {
        json!({"cmd": "add_render_shot", "name": "Hero", "eye": [300, -300, 200],
               "target": [0, 0, 0], "display_state": state})
    };
    let refused = refusal(&mut doc, shot(json!("Nope")));
    assert!(
        refused.contains("there is no display state Nope"),
        "{refused}"
    );
    let id = command(&mut doc, shot(json!("Solids")))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let shots = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "render_settings"}))["shots"].clone()
    };
    assert_eq!(shots(&doc)[0]["display_state"], "Solids");
    assert_eq!(
        query(&doc, json!({"query": "display_states"}))[0]["shots"],
        json!(["Hero"])
    );
    // What a render through the shot shows: the state's bodies
    // (`mitcad-cli render --shot Hero`).
    assert_eq!(
        bodies_of(&query(
            &doc,
            json!({"query": "instances", "display_state": shots(&doc)[0]["display_state"]}),
        )),
        [solid]
    );

    // Renamed: the shot follows.
    command(
        &mut doc,
        json!({"cmd": "rename_display_state", "name": "Solids", "new_name": "Clean"}),
    );
    assert_eq!(shots(&doc)[0]["display_state"], "Clean");

    // In the design file, and read back.
    let text = doc.to_json();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        file["render"]["shots"][0]["display_state"], "Clean",
        "{}",
        file["render"]
    );
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(
        query(&opened, json!({"query": "render_settings"}))["shots"],
        shots(&doc)
    );

    // Deleted: the shot keeps its name and the command says so.
    let result = command(
        &mut doc,
        json!({"cmd": "delete_display_state", "name": "Clean"}),
    );
    assert_eq!(result["shots"], json!(["Hero"]), "{result}");
    let warning = result["warnings"][0].as_str().unwrap();
    assert!(
        warning.contains("used the deleted display state"),
        "{warning}"
    );
    assert_eq!(shots(&doc)[0]["display_state"], "Clean");
    // Its camera still moves; another state that is not there is refused;
    // null leaves it showing the design's display.
    command(
        &mut doc,
        json!({"cmd": "edit_render_shot", "id": id, "eye": [200, -300, 200]}),
    );
    let refused = refusal(
        &mut doc,
        json!({"cmd": "edit_render_shot", "id": id, "display_state": "Gone"}),
    );
    assert!(
        refused.contains("there is no display state Gone"),
        "{refused}"
    );
    command(
        &mut doc,
        json!({"cmd": "edit_render_shot", "id": id, "display_state": null}),
    );
    assert_eq!(shots(&doc)[0].get("display_state"), None, "{}", shots(&doc));
    // Undone back to the state there and the shot by it.
    doc.undo();
    doc.undo();
    doc.undo();
    assert_eq!(
        query(&doc, json!({"query": "display_states"}))[0]["shots"],
        json!(["Hero"])
    );
}
