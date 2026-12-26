// SPDX-License-Identifier: MIT
//! Display States follow Make Unique and the moves, and the kinds View ›
//! Show hides in an occurrence follow Save Component as Design with Replace
//! (mitcad#6508), with the mock kernel. A sub-assembly is placed twice; a
//! state that hides its parts hides the parts of the copy that Make Unique
//! gives one placement, and a state isolated to a part finds it where it
//! went.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, MockShape, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn file(doc: &Doc) -> Value {
    serde_json::from_str(&doc.to_json()).unwrap()
}

fn add(doc: &mut Doc, def: Value) -> FeatureUid {
    let made = run(doc, json!({"cmd": "add_feature", "def": def}));
    made["uid"].as_str().unwrap().parse().unwrap()
}

fn add_box(doc: &mut Doc) -> BodyUid {
    let made = add(
        doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
               "length": 40, "width": 30, "height": 20, "operation": "new_body"}),
    );
    BodyUid::new(made, 0)
}

/// A surface body in the active component.
fn add_surface(doc: &mut Doc) -> BodyUid {
    let surface = ImportBody {
        name: Some("Surface".to_owned()),
        color: None,
        shape: MockShape::imported("sheet", 4),
        face_colors: Vec::new(),
    };
    let made = doc.add_base_feature(BaseInput::new(vec![surface])).unwrap();
    made.bodies[0].uid
}

/// A component placed in `parent`, active.
fn place(doc: &mut Doc, parent: ComponentUid, name: &str) -> (ComponentUid, OccurrenceUid) {
    doc.activate_component(parent).unwrap();
    doc.create_component(Some(name), Transform::IDENTITY, true)
        .unwrap()
}

/// Sub placed twice.
fn sub_twice(doc: &mut Doc, first: OccurrenceUid) -> [OccurrenceUid; 2] {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let aside = Transform::translation([0.0, 1000.0, 0.0]);
    [first, doc.copy_occurrence(first, Some(aside)).unwrap()]
}

/// The first occurrence and the names of the bodies' components shown, by
/// `shown`'s instances.
fn visible(doc: &Doc, state: Option<&str>) -> Vec<(OccurrenceUid, String)> {
    let instances = match state {
        Some(name) => doc.display_state_instances(name).unwrap(),
        None => doc.instances(),
    };
    instances
        .into_iter()
        .filter(|i| i.visible)
        .map(|i| {
            let placed = doc.assembly().occurrence(*i.path.last().unwrap()).unwrap();
            (i.path[0], doc.assembly().name(placed.component))
        })
        .collect()
}

/// A state hides one part of the sub-assembly by its occurrence's light
/// bulb, one by its body's, one by its component's Bodies folder, and a
/// construction plane. With everything shown again, one placement is made
/// unique: the state hides the copy's parts too, and shows the copy's part
/// it showed of the original.
#[test]
fn a_display_state_hides_the_parts_of_an_occurrence_made_unique() {
    let mut doc = Document::new(MockKernel::default());
    let (sub, first) = place(&mut doc, ComponentUid::ROOT, "Sub");
    place(&mut doc, sub, "Shown");
    add_box(&mut doc);
    let (_, by_occurrence) = place(&mut doc, sub, "Hidden");
    add_box(&mut doc);
    place(&mut doc, sub, "Dark");
    let by_body = add_box(&mut doc);
    let (by_folder, _) = place(&mut doc, sub, "Closed");
    add_box(&mut doc);
    let plane = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 10}}),
    );
    let places = sub_twice(&mut doc, first);
    let show = |doc: &mut Doc, visible: bool| {
        for change in [
            json!({"cmd": "set_occurrence_visible", "occurrence": by_occurrence,
                   "visible": visible}),
            json!({"cmd": "set_body_visible", "uid": by_body, "visible": visible}),
            json!({"cmd": "set_folder_visible", "component": by_folder, "folder": "bodies",
                   "visible": visible}),
            json!({"cmd": "set_feature_visible", "uid": plane, "visible": visible}),
        ] {
            run(doc, change);
        }
    };
    show(&mut doc, false);
    run(
        &mut doc,
        json!({"cmd": "add_display_state", "name": "Bare"}),
    );
    show(&mut doc, true);
    let bare = places.map(|at| (at, "Shown".to_owned()));
    assert_eq!(visible(&doc, Some("Bare")), bare);
    assert_eq!(visible(&doc, None).len(), 8);
    let was = file(&doc)["display_states"].clone();

    let (_, copy) = doc.make_unique(places[1]).unwrap();
    assert_eq!(visible(&doc, None).len(), 8, "the design shows everything");
    let shown = visible(&doc, Some("Bare"));
    let at: Vec<OccurrenceUid> = shown.iter().map(|(at, _)| *at).collect();
    assert_eq!(at, places, "one part each: {shown:?}");
    assert!(shown[1].1.starts_with("Shown"), "{shown:?}");

    run(
        &mut doc,
        json!({"cmd": "apply_display_state", "name": "Bare"}),
    );
    assert_eq!(visible(&doc, None), shown);
    let timeline = query(&doc, json!({"query": "timeline"}));
    for uid in [plane, copy.features[&plane]] {
        let mut features = timeline["features"].as_array().unwrap().iter();
        let feature = features.find(|f| f["uid"] == json!(uid)).unwrap();
        assert_eq!(feature["visible"], json!(false), "{feature}");
    }

    doc.undo().unwrap();
    doc.undo().unwrap();
    assert_eq!(file(&doc)["display_states"], was);
}

/// What the state and the display are isolated to.
fn isolated(doc: &Doc) -> [Value; 2] {
    let file = file(doc);
    [
        file["display_states"][0]["isolated"].clone(),
        file["display"]["isolated"].clone(),
    ]
}

/// A state isolated to a body and to an occurrence of the second placement
/// follows that into another component, and the body into a new component,
/// as the display's own Isolate.
#[test]
fn a_display_state_s_isolate_follows_the_moves() {
    let mut doc = Document::new(MockKernel::default());
    let (sub, first) = place(&mut doc, ComponentUid::ROOT, "Sub");
    let (post_component, post) = place(&mut doc, sub, "Post");
    let body = add_box(&mut doc);
    let (_, rail) = place(&mut doc, sub, "Rail");
    add_box(&mut doc);
    let [_, second] = sub_twice(&mut doc, first);
    let (_, cell) = doc
        .create_component(Some("Cell"), Transform::IDENTITY, false)
        .unwrap();
    let on_post = json!({"body": body, "occurrence": format!("{second}/{post}")});
    let on_rail = json!({"occurrence": format!("{second}/{rail}")});
    let isolate = |doc: &mut Doc, items: Value| {
        run(doc, json!({"cmd": "set_isolation", "items": items}));
    };
    isolate(&mut doc, json!([on_post, on_rail]));
    run(
        &mut doc,
        json!({"cmd": "add_display_state", "name": "Pair"}),
    );
    // Only the state is isolated: the answer names Isolate for it.
    isolate(&mut doc, json!([]));
    let result = run(
        &mut doc,
        json!({"cmd": "reparent_occurrence", "occurrence": second.to_string(),
               "parent": cell.to_string()}),
    );
    let updated = result["updated"].as_array().unwrap();
    assert!(updated.contains(&json!("Isolate")), "{result}");
    let on_post = json!({"body": body, "occurrence": format!("{cell}/{second}/{post}")});
    let on_rail = json!({"occurrence": format!("{cell}/{second}/{rail}")});
    let both = |items: &Value| {
        let mut texts: Vec<String> = items
            .as_array()
            .unwrap()
            .iter()
            .map(Value::to_string)
            .collect();
        texts.sort();
        texts
    };
    let wanted = both(&json!([on_post, on_rail]));
    assert_eq!(both(&isolated(&doc)[0]), wanted);

    isolate(&mut doc, json!([on_post, on_rail]));
    run(
        &mut doc,
        json!({"cmd": "move_to_component", "component": post_component}),
    );
    let placed = &doc.assembly().occurrences;
    let new = placed.iter().find(|o| o.parent == post_component).unwrap();
    let at = format!("{cell}/{second}/{post}/{}", new.uid);
    let wanted = both(&json!([{"body": body, "occurrence": at}, on_rail]));
    for items in isolated(&doc) {
        assert_eq!(both(&items), wanted);
    }
}

#[test]
fn a_display_state_s_isolate_follows_a_body_into_an_existing_component() {
    let mut doc = Document::new(MockKernel::default());
    let (arm_component, arm) = place(&mut doc, ComponentUid::ROOT, "Arm");
    let body = add_box(&mut doc);
    let (bin_component, bin) = place(&mut doc, ComponentUid::ROOT, "Bin");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    run(
        &mut doc,
        json!({"cmd": "set_isolation", "items": [{"body": body, "occurrence": arm}]}),
    );
    run(
        &mut doc,
        json!({"cmd": "add_display_state", "name": "Block"}),
    );
    run(
        &mut doc,
        json!({"cmd": "move_to_component", "component": arm_component,
               "features": [body.feature], "source_occurrence": arm,
               "destination": {"kind": "existing", "component": bin_component, "occurrence": bin}}),
    );
    for items in isolated(&doc) {
        assert_eq!(items, json!([{"body": body, "occurrence": bin}]));
    }
}

/// Surface bodies hidden in a part at one placement of the sub-assembly,
/// in the design and in a state; `own`: the sub-assembly has a surface
/// body of its own, which stays shown. Replaced with a link, the part's
/// surface is one of the link's: hidden at that placement still when all
/// of the link's surfaces were, and never the shown one with it.
fn replaced_surfaces(own: bool) {
    let dir = unique_temp_dir(if own { "6508-own" } else { "6508-surfaces" });
    let mut doc = Document::new(MockKernel::default());
    let (sub, first) = place(&mut doc, ComponentUid::ROOT, "Sub");
    add_box(&mut doc);
    if own {
        add_surface(&mut doc);
    }
    let (_, skin) = place(&mut doc, sub, "Skin");
    add_surface(&mut doc);
    let [_, second] = sub_twice(&mut doc, first);
    run(
        &mut doc,
        json!({"cmd": "set_view_show", "surface_bodies": false,
               "occurrence": format!("{second}/{skin}")}),
    );
    run(
        &mut doc,
        json!({"cmd": "add_display_state", "name": "Open"}),
    );
    let through = |doc: &Doc, at: OccurrenceUid| {
        let shown = doc.instances().into_iter();
        shown.filter(|i| i.visible && i.path[0] == at).count()
    };
    let all = if own { 3 } else { 2 };
    assert_eq!(
        [through(&doc, first), through(&doc, second)],
        [all, all - 1]
    );

    run(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Sub",
               "path": dir.join("Sub.mitcad"), "base": dir, "replace": true}),
    );
    let file = file(&doc);
    let scopes = [&file["display"], &file["display_states"][0]].map(|d| d.get("scoped").cloned());
    if own {
        assert_eq!(scopes, [None, None]);
        assert_eq!([through(&doc, first), through(&doc, second)], [3, 3]);
    } else {
        let hidden = json!({second.to_string(): {"surface_bodies": true}});
        assert_eq!(scopes, [Some(hidden.clone()), Some(hidden)]);
        assert_eq!([through(&doc, first), through(&doc, second)], [2, 1]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn surfaces_hidden_in_a_part_stay_hidden_in_the_link() {
    replaced_surfaces(false);
}

#[test]
fn a_shown_surface_of_the_link_stays_shown_beside_a_hidden_one() {
    replaced_surfaces(true);
}
