// SPDX-License-Identifier: MIT
//! What is made unselectable and the shown origins of occurrences stay on
//! the same parts through Make Unique, Reparent Occurrence, Move Features
//! into a Component, Save Component as Design with Replace and Discard
//! History, and the last two show the bodies shown before when a Bodies
//! folder is closed (mitcad#6520), with the mock kernel. A sub-assembly of a
//! post and a rail is placed twice, the second time turned a quarter.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, MockShape, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, MassTarget};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn display(doc: &Doc) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["display"].clone()
}

fn add_box(doc: &mut Doc) -> BodyUid {
    let made = run(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": "xy", "corner": [0, 0], "length": 40, "width": 30,
            "height": 20, "operation": "new_body"}}),
    );
    BodyUid::new(made["uid"].as_str().unwrap().parse().unwrap(), 0)
}

fn unselectable(doc: &mut Doc, mut item: Value) {
    item["cmd"] = json!("set_selectable");
    item["selectable"] = json!(false);
    run(doc, item);
}

fn show_origin(doc: &mut Doc, occurrence: &str) {
    run(
        doc,
        json!({"cmd": "set_occurrence_origin_visible", "occurrence": occurrence,
               "visible": true}),
    );
}

/// The items of a list by their texts, in one order.
fn sorted(items: &Value) -> Vec<String> {
    let items = items.as_array().unwrap_or_else(|| panic!("{items}"));
    let mut texts: Vec<String> = items.iter().map(Value::to_string).collect();
    texts.sort();
    texts
}

/// Asserts what the view does not pick and the origins shown now.
#[track_caller]
fn assert_kept(doc: &Doc, items: &Value, origins: &Value) {
    assert_eq!(sorted(&json!(doc.unselectable())), sorted(items));
    assert_eq!(
        sorted(&json!(doc.occurrence_origins_shown())),
        sorted(origins)
    );
}

/// The bodies shown, each with the first occurrence of its path.
fn visible(doc: &Doc) -> Vec<(BodyUid, OccurrenceUid)> {
    let instances = doc.instances();
    let shown = instances.into_iter().filter(|i| i.visible);
    shown.map(|i| (i.body, i.path[0])).collect()
}

/// A post, with a sketch of its own, and a rail in `Sub`.
struct Rig {
    doc: Doc,
    sub: ComponentUid,
    places: [OccurrenceUid; 2],
    post: (OccurrenceUid, BodyUid),
    sketch: FeatureUid,
    rail: (OccurrenceUid, BodyUid),
    /// Where the link's design is saved.
    dir: PathBuf,
}

impl Rig {
    fn new(name: &str) -> Self {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().box_faces.set(true);
        doc.kernel().box_edges.set(true);
        doc.kernel().box_face_outlines.set(true);
        let (sub, first) = doc
            .create_component(Some("Sub"), Transform::IDENTITY, true)
            .unwrap();
        let mut part = |name: &str, x: f64| {
            doc.activate_component(sub).unwrap();
            let placed = Transform::translation([x, 0.0, 0.0]);
            let (_, occurrence) = doc.create_component(Some(name), placed, true).unwrap();
            let body = add_box(&mut doc);
            let sketch = run(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
            ((occurrence, body), sketch)
        };
        let (post, sketch) = part("Post", 100.0);
        let (rail, _) = part("Rail", 200.0);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let turned = Transform {
            linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [0.0, 1000.0, 0.0],
        };
        let second = doc.copy_occurrence(first, Some(turned)).unwrap();
        // What tells the new body of the post from the rail's.
        run(
            &mut doc,
            json!({"cmd": "override_mass_properties", "body": post.1, "mass": 9}),
        );
        Self {
            doc,
            sub,
            places: [first, second],
            post,
            sketch: sketch.as_str().unwrap().parse().unwrap(),
            rail,
            dir: unique_temp_dir(name),
        }
    }

    /// Where the post and the rail are seen through a placement.
    fn seen(&self, placement: usize) -> [String; 2] {
        let sub = self.places[placement];
        [self.post.0, self.rail.0].map(|part| format!("{sub}/{part}"))
    }

    /// Unselectable: the post's body and sketch and the whole rail through
    /// the second placement, the rail's body through the first. Shown: the
    /// origins of the rail through the second, of the post through the
    /// first and of the second placement itself.
    fn with_items(name: &str) -> Self {
        let mut rig = Self::new(name);
        for item in [rig.elsewhere(), rig.through(&rig.seen(1))].concat() {
            unselectable(&mut rig.doc, item);
        }
        let [on_first_post, _] = rig.seen(0);
        let [_, on_rail] = rig.seen(1);
        for at in [on_first_post, on_rail, rig.places[1].to_string()] {
            show_origin(&mut rig.doc, &at);
        }
        rig
    }

    /// The items through the second placement, the parts seen at `at`.
    fn through(&self, at: &[String; 2]) -> Vec<Value> {
        vec![
            json!({"body": self.post.1, "occurrence": at[0]}),
            json!({"sketch": self.sketch, "occurrence": at[0]}),
            json!({"occurrence": at[1]}),
        ]
    }

    /// The item through the first placement.
    fn elsewhere(&self) -> Vec<Value> {
        vec![json!({"body": self.rail.1, "occurrence": self.seen(0)[1]})]
    }

    fn replace(&mut self) {
        let saved = run(
            &mut self.doc,
            json!({"cmd": "save_component_as_design", "component": "Sub",
                   "path": self.dir.join("Sub.mitcad"), "base": self.dir, "replace": true}),
        );
        assert_eq!(saved["replaced"], true, "{saved}");
    }

    fn flatten(&mut self, one_body_per_component: bool) {
        run(
            &mut self.doc,
            json!({"cmd": "discard_history", "component": "Sub", "flatten": true,
                   "one_body_per_component": one_body_per_component}),
        );
    }

    /// Whether a body is the one the post's mass was measured for.
    fn is_post(&self, body: BodyUid) -> bool {
        self.doc.mass_override(&MassTarget::Body(body)).is_some()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn items_stay_on_the_parts_of_an_occurrence_made_unique() {
    let mut rig = Rig::with_items("6520-unique");
    let was = display(&rig.doc);
    let second = rig.places[1];
    let (_, copy) = rig.doc.make_unique(second).unwrap();
    let [post, rail] =
        [rig.post.0, rig.rail.0].map(|o| format!("{second}/{}", copy.occurrences[&o]));
    let copied = copy.features[&rig.post.1.feature];
    let items = [
        rig.elsewhere(),
        vec![
            json!({"body": BodyUid::new(copied, 0), "occurrence": post}),
            json!({"sketch": copy.features[&rig.sketch], "occurrence": post}),
            json!({"occurrence": rail}),
        ],
    ]
    .concat();
    let origins = json!([rig.seen(0)[0], rail, second]);
    assert_kept(&rig.doc, &json!(items), &origins);
    rig.doc.undo().unwrap();
    assert_eq!(display(&rig.doc), was);
}

#[test]
fn items_stay_on_the_parts_of_an_occurrence_that_goes_elsewhere() {
    let mut rig = Rig::with_items("6520-reparent");
    let above = Transform::translation([0.0, 0.0, 50.0]);
    let (_, cell) = rig
        .doc
        .create_component(Some("Cell"), above, false)
        .unwrap();
    let was = display(&rig.doc);
    let second = rig.places[1];
    let done = run(
        &mut rig.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": second, "parent": cell}),
    );
    let updated = done["updated"].as_array().unwrap();
    for name in ["Selectable", "Origins"] {
        assert!(updated.contains(&json!(name)), "{name} in {done}");
    }
    let at = rig.seen(1).map(|at| format!("{cell}/{at}"));
    let items = [rig.elsewhere(), rig.through(&at)].concat();
    let origins = json!([rig.seen(0)[0], at[1], format!("{cell}/{second}")]);
    assert_kept(&rig.doc, &json!(items), &origins);
    rig.doc.undo().unwrap();
    assert_eq!(display(&rig.doc), was);
}

/// A sub-assembly is unselectable whole. The part that leaves it, and the
/// body and the sketch that go into another component, are not picked there
/// either; what went into a component placed in it needs no entry.
#[test]
fn what_leaves_an_unselectable_occurrence_is_still_not_picked() {
    let mut doc = Document::new(MockKernel::default());
    let (cell_component, cell) = doc
        .create_component(Some("Cell"), Transform::IDENTITY, true)
        .unwrap();
    let block = add_box(&mut doc);
    let (_, part) = doc
        .create_component(Some("Part"), Transform::IDENTITY, true)
        .unwrap();
    add_box(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (bin_component, bin) = doc
        .create_component(Some("Bin"), Transform::IDENTITY, false)
        .unwrap();
    unselectable(&mut doc, json!({"occurrence": cell}));
    let whole = json!({"occurrence": cell});
    let none = json!([]);
    let moved = |destination: Value| {
        json!({"cmd": "move_to_component", "component": cell_component,
               "features": [block.feature], "source_occurrence": cell,
               "destination": destination})
    };

    run(
        &mut doc,
        json!({"cmd": "reparent_occurrence", "occurrence": format!("{cell}/{part}"),
               "parent": ""}),
    );
    assert_kept(&doc, &json!([whole, {"occurrence": part}]), &none);
    doc.undo().unwrap();
    assert_kept(&doc, &json!([whole]), &none);

    run(
        &mut doc,
        moved(json!({"kind": "existing", "component": bin_component, "occurrence": bin})),
    );
    assert_kept(
        &doc,
        &json!([whole, {"body": block, "occurrence": bin}]),
        &none,
    );
    doc.undo().unwrap();

    run(
        &mut doc,
        moved(
            json!({"kind": "new", "parent": cell_component, "parent_occurrence": cell,
                     "name": "Inner"}),
        ),
    );
    assert_ne!(doc.body_component(block), Some(cell_component));
    assert_kept(&doc, &json!([whole]), &none);
}

/// The post's features go into a component placed in it, and those of a
/// block into an existing component.
#[test]
fn items_stay_on_moved_features() {
    let mut rig = Rig::with_items("6520-features");
    let was = display(&rig.doc);
    let post = rig.doc.body_component(rig.post.1).unwrap();
    run(
        &mut rig.doc,
        json!({"cmd": "move_to_component", "component": post}),
    );
    let into = rig.doc.body_component(rig.post.1).unwrap();
    assert_ne!(into, post);
    let placed = &rig.doc.assembly().occurrences;
    let new = placed.iter().find(|o| o.component == into).unwrap().uid;
    let [on_post, on_rail] = rig.seen(1);
    let at = [format!("{on_post}/{new}"), on_rail.clone()];
    let items = [rig.elsewhere(), rig.through(&at)].concat();
    let origins = json!([rig.seen(0)[0], on_rail, rig.places[1]]);
    assert_kept(&rig.doc, &json!(items), &origins);
    rig.doc.undo().unwrap();
    assert_eq!(display(&rig.doc), was);

    let mut doc = Document::new(MockKernel::default());
    let (arm_component, arm) = doc
        .create_component(Some("Arm"), Transform::IDENTITY, true)
        .unwrap();
    let sketch = run(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    let block = add_box(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (bin_component, bin) = doc
        .create_component(Some("Bin"), Transform::IDENTITY, false)
        .unwrap();
    unselectable(&mut doc, json!({"body": block, "occurrence": arm}));
    unselectable(&mut doc, json!({"sketch": sketch, "occurrence": arm}));
    show_origin(&mut doc, &arm.to_string());
    run(
        &mut doc,
        json!({"cmd": "move_to_component", "component": arm_component,
               "features": [sketch, block.feature], "source_occurrence": arm,
               "destination": {"kind": "existing", "component": bin_component,
                               "occurrence": bin}}),
    );
    assert_kept(
        &doc,
        &json!([{"body": block, "occurrence": bin}, {"sketch": sketch, "occurrence": bin}]),
        &json!([arm]),
    );
}

/// The component's bodies are its own after Replace with a Link and after
/// Discard History with Flatten: those the parts gave are not picked where
/// the parts were not, and are at the other placement. The origins of the
/// parts are gone, and the component's is not shown for them.
#[test]
fn items_stay_on_the_bodies_a_component_takes_in() {
    for flatten in [false, true] {
        let mut rig = Rig::with_items("6520-taken-in");
        let was = display(&rig.doc);
        if flatten {
            rig.flatten(false);
        } else {
            rig.replace();
        }
        let bodies = rig.doc.component_bodies(rig.sub);
        assert_eq!(bodies.len(), 2, "{bodies:?}");
        let post = *bodies.iter().find(|b| rig.is_post(**b)).unwrap();
        let rail = *bodies.iter().find(|b| !rig.is_post(**b)).unwrap();
        let [first, second] = rig.places;
        let items = json!([
            {"body": rail, "occurrence": first},
            {"body": post, "occurrence": second},
            {"body": rail, "occurrence": second},
        ]);
        assert_kept(&rig.doc, &items, &json!([second]));
        rig.doc.undo().unwrap();
        assert_eq!(display(&rig.doc), was);
    }
}

/// Without Flatten the parts stay, and the component's own body has a new
/// name.
#[test]
fn items_stay_on_a_component_whose_history_is_discarded() {
    let mut rig = Rig::with_items("6520-discard");
    let post = rig.doc.body_component(rig.post.1).unwrap();
    run(
        &mut rig.doc,
        json!({"cmd": "discard_history", "component": post}),
    );
    let bodies = rig.doc.component_bodies(post);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    assert_ne!(bodies[0], rig.post.1);
    let [on_post, on_rail] = rig.seen(1);
    // (The sketch is gone.)
    let items = [
        rig.elsewhere(),
        vec![
            json!({"body": bodies[0], "occurrence": on_post}),
            json!({"occurrence": on_rail}),
        ],
    ]
    .concat();
    let origins = json!([rig.seen(0)[0], on_rail, rig.places[1]]);
    assert_kept(&rig.doc, &json!(items), &origins);
}

/// The sub-assembly has a body of its own and an imported one, which its
/// closed Bodies folder hides, and the post's folder is closed too: the rail
/// alone is shown, and its body alone is afterwards, also by a Display State
/// saved before.
#[test]
fn a_closed_bodies_folder_does_not_hide_the_parts_taken_in() {
    for flatten in [false, true] {
        let mut rig = Rig::new("6520-folder");
        rig.doc.activate_component(rig.sub).unwrap();
        add_box(&mut rig.doc);
        let surface = ImportBody {
            name: Some("Surface".to_owned()),
            color: None,
            shape: MockShape::imported("sheet", 4),
            face_colors: Vec::new(),
        };
        let input = BaseInput::new(vec![surface]);
        rig.doc.add_base_feature(input).unwrap();
        rig.doc.activate_component(ComponentUid::ROOT).unwrap();
        // What tells the rail's new body from the others.
        run(
            &mut rig.doc,
            json!({"cmd": "override_mass_properties", "body": rig.rail.1, "mass": 5}),
        );
        let post = rig.doc.body_component(rig.post.1).unwrap();
        for component in [rig.sub, post] {
            run(
                &mut rig.doc,
                json!({"cmd": "set_folder_visible", "component": component,
                       "folder": "bodies", "visible": false}),
            );
        }
        run(
            &mut rig.doc,
            json!({"cmd": "add_display_state", "name": "Closed"}),
        );
        let on_rail = rig.places.map(|at| (rig.rail.1, at));
        assert_eq!(visible(&rig.doc), on_rail);
        let was = display(&rig.doc);

        if flatten {
            rig.flatten(false);
        } else {
            rig.replace();
        }
        let shown = visible(&rig.doc);
        assert_eq!(shown.len(), 2, "flatten {flatten}: {shown:?}");
        assert_eq!([shown[0].1, shown[1].1], rig.places);
        for (body, _) in &shown {
            let weighed = rig.doc.mass_override(&MassTarget::Body(*body));
            let mass = weighed.map(|kept| kept.mass);
            assert_eq!(mass, Some(5.0), "flatten {flatten}: not the rail");
        }
        let state = rig.doc.display_state_instances("Closed").unwrap();
        let state: Vec<_> = state.into_iter().filter(|i| i.visible).collect();
        assert_eq!(state.len(), 2, "flatten {flatten}: {state:?}");
        assert!(state.iter().all(|i| i.body == shown[0].0), "{state:?}");

        rig.doc.undo().unwrap();
        assert_eq!(display(&rig.doc), was);
        assert_eq!(visible(&rig.doc), on_rail);
    }
}

/// One body per component: a part whose first body is hidden gives a body
/// that is shown, as its second was.
#[test]
fn a_body_made_of_a_hidden_and_a_shown_one_is_shown() {
    let mut rig = Rig::new("6520-compound");
    let post = rig.doc.body_component(rig.post.1).unwrap();
    rig.doc.activate_component(post).unwrap();
    add_box(&mut rig.doc);
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    run(
        &mut rig.doc,
        json!({"cmd": "set_body_visible", "uid": rig.post.1, "visible": false}),
    );
    assert_eq!(visible(&rig.doc).len(), 4);
    rig.flatten(true);
    assert_eq!(rig.doc.component_bodies(rig.sub).len(), 2);
    assert_eq!(visible(&rig.doc).len(), 4);
}
