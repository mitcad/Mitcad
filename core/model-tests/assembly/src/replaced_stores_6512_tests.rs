// SPDX-License-Identifier: MIT
//! Isolate, the light bulbs of Display States, analyses, explode views and
//! contact sets follow Save Component as Design with Replace, and an
//! annotation on a part placed outside the replaced component stays on it
//! (mitcad#6512), with the mock kernel. A sub-assembly of a post and a rail
//! is placed twice, the second time turned a quarter; what goes with it is
//! about the link's bodies afterwards, at the same placement, and geometry
//! of its parts that directions were taken from is fixed where it was.
//! (Simulation studies: `studies_follow_6512_tests.rs`; image references,
//! gravity and masses: `placed_stores_6507_tests.rs`.)

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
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

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn body(feature: FeatureUid) -> BodyUid {
    BodyUid::new(feature, 0)
}

/// The face `role` of a box, on its own body.
fn face(of: FeatureUid, role: &str) -> Value {
    json!({"body": body(of), "face": format!("{of}:{role}")})
}

/// The numbers in a value, in its order.
fn numbers(value: &Value, out: &mut Vec<f64>) {
    match value {
        Value::Number(n) => out.extend(n.as_f64()),
        Value::Array(items) => items.iter().for_each(|v| numbers(v, out)),
        Value::Object(fields) => fields.values().for_each(|v| numbers(v, out)),
        _ => {}
    }
}

#[track_caller]
fn same_numbers(now: &Value, was: &Value) {
    let [mut a, mut b] = [Vec::new(), Vec::new()];
    numbers(now, &mut a);
    numbers(was, &mut b);
    assert!(
        !b.is_empty() && a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6),
        "{now} is not {was}"
    );
}

/// The texts of a list's items, sorted: for lists with an order of their
/// own.
fn sorted(items: &Value) -> Vec<String> {
    let mut texts: Vec<String> = list(items).iter().map(Value::to_string).collect();
    texts.sort();
    texts
}

/// A post and a rail in `Sub`, placed at the origin and, turned a quarter,
/// 1000 along y.
struct Rig {
    doc: Doc,
    places: [OccurrenceUid; 2],
    post: (OccurrenceUid, FeatureUid),
    rail: (OccurrenceUid, FeatureUid),
    /// Where the link's design is saved.
    dir: PathBuf,
}

/// The link's bodies.
struct Linked {
    base: FeatureUid,
    post: BodyUid,
    rail: BodyUid,
}

impl Rig {
    fn new(name: &str) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let kernel = doc.kernel();
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        kernel.box_face_outlines.set(true);
        kernel.measures_selections.set(true);
        kernel.lists_geometry.set(true);
        let (sub, first) = doc
            .create_component(Some("Sub"), Transform::IDENTITY, true)
            .unwrap();
        let mut part = |name: &str, x: f64, size: [f64; 3]| {
            doc.activate_component(sub).unwrap();
            let placed = Transform::translation([x, 0.0, 0.0]);
            let (_, occurrence) = doc.create_component(Some(name), placed, true).unwrap();
            let made = run(
                &mut doc,
                json!({"cmd": "add_feature", "def": {
                    "type": "box", "plane": "xy", "corner": [0, 0], "length": size[0],
                    "width": size[1], "height": size[2], "operation": "new_body"}}),
            );
            (occurrence, made["uid"].as_str().unwrap().parse().unwrap())
        };
        let post = part("Post", 100.0, [40.0, 40.0, 500.0]);
        let rail = part("Rail", 140.0, [420.0, 30.0, 30.0]);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let turned = Transform {
            linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [0.0, 1000.0, 0.0],
        };
        let second = doc.copy_occurrence(first, Some(turned)).unwrap();
        // What tells the link's body of the post from the rail's.
        run(
            &mut doc,
            json!({"cmd": "override_mass_properties", "body": body(post.1), "mass": 9}),
        );
        Self {
            doc,
            places: [first, second],
            post,
            rail,
            dir: unique_temp_dir(name),
        }
    }

    fn component(&self, part: OccurrenceUid) -> ComponentUid {
        self.doc.assembly().occurrence(part).unwrap().component
    }

    /// Where the post and the rail are seen through a placement.
    fn seen(&self, placement: usize) -> [String; 2] {
        let sub = self.places[placement];
        [self.post.0, self.rail.0].map(|part| format!("{sub}/{part}"))
    }

    fn file(&self) -> Value {
        serde_json::from_str(&self.doc.to_json()).unwrap()
    }

    /// Saves the sub-assembly as a design of its own and replaces it with a
    /// link to that: the answer and the link's bodies.
    fn replace(&mut self) -> (Value, Linked) {
        let saved = run(
            &mut self.doc,
            json!({"cmd": "save_component_as_design", "component": "Sub",
                   "path": self.dir.join("Sub.mitcad"), "base": self.dir, "replace": true}),
        );
        assert_eq!(saved["replaced"], true, "{saved}");
        let sub = self.component(self.places[0]);
        let link = self.doc.assembly().component(sub).unwrap().link.as_ref();
        let base = link.unwrap().feature;
        let bodies = self.doc.component_bodies(sub);
        assert_eq!(bodies.len(), 2, "{bodies:?}");
        let weighed = |of: &BodyUid| self.doc.mass_override(&MassTarget::Body(*of)).is_some();
        let post = *bodies.iter().find(|b| weighed(b)).unwrap();
        let rail = *bodies.iter().find(|b| !weighed(b)).unwrap();
        (saved, Linked { base, post, rail })
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A body isolated at one placement and an occurrence isolated whole, in a
/// Display State and in the display: the link's bodies at that placement.
#[test]
fn isolate_shows_the_same_parts_of_the_link() {
    let mut rig = Rig::new("6512-isolate");
    let [on_post, on_rail] = rig.seen(1);
    let [on_first_post, _] = rig.seen(0);
    let post = body(rig.post.1);
    run(
        &mut rig.doc,
        json!({"cmd": "set_isolation", "items": [
            {"body": post, "occurrence": on_post}, {"occurrence": on_rail}]}),
    );
    run(
        &mut rig.doc,
        json!({"cmd": "add_display_state", "name": "Pair"}),
    );
    run(
        &mut rig.doc,
        json!({"cmd": "set_isolation", "items": [{"occurrence": on_first_post}]}),
    );
    let was = rig.file();
    let (_, link) = rig.replace();
    let [first, second] = rig.places;
    let now = rig.file();
    assert_eq!(
        sorted(&now["display_states"][0]["isolated"]),
        sorted(&json!([{"body": link.post, "occurrence": second},
                       {"body": link.rail, "occurrence": second}]))
    );
    assert_eq!(
        now["display"]["isolated"],
        json!([{"body": link.post, "occurrence": first}])
    );
    let shown: Vec<_> = rig.doc.shown_instances();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(
        (shown[0].body, &shown[0].path[..]),
        (link.post, &[first][..])
    );

    rig.doc.undo().unwrap();
    let undone = rig.file();
    for store in ["display", "display_states"] {
        assert_eq!(undone[store], was[store], "{store}");
    }
}

/// States that hide the rail by its body's light bulb, by its occurrence's
/// and by its Bodies folder hide the link's body of it, and only that.
#[test]
fn display_states_hide_the_same_parts_of_the_link() {
    let mut rig = Rig::new("6512-bulbs");
    let rail = rig.rail;
    let folder = rig.component(rail.0);
    let bulb = |visible: bool| {
        [
            json!({"cmd": "set_body_visible", "uid": body(rail.1), "visible": visible}),
            json!({"cmd": "set_occurrence_visible", "occurrence": rail.0, "visible": visible}),
            json!({"cmd": "set_folder_visible", "component": folder, "folder": "bodies",
                   "visible": visible}),
        ]
    };
    let names = ["Body", "Occurrence", "Folder"];
    for (name, (off, on)) in names.iter().zip(bulb(false).into_iter().zip(bulb(true))) {
        run(&mut rig.doc, off);
        run(
            &mut rig.doc,
            json!({"cmd": "add_display_state", "name": name}),
        );
        run(&mut rig.doc, on);
    }
    let states = rig.file()["display_states"].clone();
    let (_, link) = rig.replace();
    for name in names {
        let shown: Vec<(BodyUid, OccurrenceUid)> = rig
            .doc
            .display_state_instances(name)
            .unwrap()
            .into_iter()
            .filter(|i| i.visible)
            .map(|i| (i.body, i.path[0]))
            .collect();
        let wanted = rig.places.map(|at| (link.post, at));
        assert_eq!(shown, wanted, "the state {name}");
    }
    rig.doc.undo().unwrap();
    assert_eq!(rig.file()["display_states"], states);
}

/// Analyses of faces, bodies and whole occurrences name the link's; a
/// section on an origin plane or on construction geometry of a part that
/// goes is where it was.
#[test]
fn analyses_read_the_same_places_of_the_link() {
    let mut rig = Rig::new("6512-analyses");
    let rail_component = rig.component(rig.rail.0);
    rig.doc.activate_component(rail_component).unwrap();
    let plane = run(
        &mut rig.doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "yz", "distance": 25}}}),
    )["uid"]
        .clone();
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    let (post, rail) = (rig.post.1, rig.rail.1);
    let [on_post, on_rail] = rig.seen(1);
    let [on_first_post, _] = rig.seen(0);
    let defs = [
        json!({"type": "section", "plane": "xz", "occurrence": on_rail, "offset": 5}),
        json!({"type": "section", "plane": plane, "occurrence": on_rail}),
        json!({"type": "section", "plane": face(post, "top"), "occurrence": on_post}),
        json!({"type": "minimum_distance", "first": [{"occurrence": on_rail}],
               "second": [{"body": body(post), "occurrence": on_first_post}]}),
        json!({"type": "interference", "bodies": [
            {"body": body(post), "occurrence": on_post},
            {"body": body(rail), "occurrence": on_rail}]}),
        json!({"type": "draft", "bodies": [body(post)], "pull": plane, "occurrence": on_rail}),
    ];
    for def in defs {
        run(&mut rig.doc, json!({"cmd": "add_analysis", "def": def}));
    }
    let shown = |rig: &Rig| query(&rig.doc, json!({"query": "analyses"}));
    let (was, before) = (rig.file()["analyses"].clone(), shown(&rig));
    for analysis in list(&before) {
        assert_eq!(analysis["error"], Value::Null, "{analysis}");
    }

    let (_, link) = rig.replace();
    let (now, after) = (rig.file()["analyses"].clone(), shown(&rig));
    let second = rig.places[1];
    for on_plane in [0, 1] {
        assert_eq!(now[on_plane]["occurrence"], json!(second), "{now}");
        assert_eq!(after[on_plane]["error"], Value::Null, "{after}");
        same_numbers(&after[on_plane]["section"], &before[on_plane]["section"]);
    }
    let top = &now[2];
    assert_eq!(top["occurrence"], json!(second), "{top}");
    assert_eq!(top["plane"]["body"], json!(link.post), "{top}");
    let name = top["plane"]["face"].as_str().unwrap();
    assert!(name.starts_with(&format!("{}:import(", link.base)), "{top}");
    assert_eq!(
        now[3]["first"],
        json!([{"body": link.rail, "occurrence": second}])
    );
    assert_eq!(
        now[3]["second"],
        json!([{"body": link.post, "occurrence": rig.places[0]}])
    );
    assert_eq!(
        now[4]["bodies"],
        json!([{"body": link.post, "occurrence": second},
               {"body": link.rail, "occurrence": second}])
    );
    assert_eq!(now[5]["bodies"], json!([link.post]));
    same_numbers(&after[5]["pull_direction"], &before[5]["pull_direction"]);

    rig.doc.undo().unwrap();
    assert_eq!(rig.file()["analyses"], was);
}

/// The design's view moves the link where a step moved everything in the
/// component, by a direction still where it was; a step that moved only the
/// rail moves the link's body of it there (mitcad#6653). A view of the
/// component moves the link's body in place of the post's occurrence.
#[test]
fn explode_views_move_the_link_and_its_bodies() {
    let mut rig = Rig::new("6512-explode");
    let [on_post, on_rail] = rig.seen(1);
    let (post, rail) = (rig.post, rig.rail);
    run(
        &mut rig.doc,
        json!({"cmd": "add_explode_view", "name": "Apart", "steps": [
            {"occurrences": [on_post, on_rail], "distance": 40,
             "direction": {"occurrence": on_rail, "geometry": "y"}},
            {"occurrences": [on_rail], "distance": 10, "direction": "z"},
            {"occurrences": [rig.places[0]], "distance": 20,
             "direction": {"occurrence": on_post, "geometry": face(post.1, "top")}}]}),
    );
    run(
        &mut rig.doc,
        json!({"cmd": "add_explode_view", "name": "Inside", "component": "Sub", "steps": [
            {"occurrences": [post.0], "distance": 30,
             "direction": {"occurrence": rail.0, "geometry": "x"}}]}),
    );
    let along = |doc: &Doc, view: usize| {
        let view = &doc.explode_views()[view];
        let axis = view.steps[0].direction.as_ref().unwrap();
        json!(doc.explode_axis(view.component, axis).unwrap().1)
    };
    let was = rig.file()["explode_views"].clone();
    let before = [along(&rig.doc, 0), along(&rig.doc, 1)];

    let (saved, link) = rig.replace();
    let now = rig.file()["explode_views"].clone();
    let [first, second] = rig.places;
    let steps = &now[0]["steps"];
    assert_eq!(steps[0]["occurrences"], json!([second]), "{now}");
    assert_eq!(steps[0]["direction"]["occurrence"], json!(second), "{now}");
    assert!(list(&steps[1]["occurrences"]).is_empty(), "{now}");
    assert_eq!(
        steps[1]["placed_bodies"],
        json!([{"body": link.rail, "occurrence": second}]),
        "{now}"
    );
    assert_eq!(steps[2]["occurrences"], json!([first]), "{now}");
    let direction = &steps[2]["direction"];
    assert_eq!(direction["occurrence"], json!(second), "{now}");
    assert_eq!(direction["geometry"]["body"], json!(link.post), "{now}");
    let inside = &now[1]["steps"][0];
    assert!(list(&inside["occurrences"]).is_empty(), "{now}");
    assert_eq!(inside["bodies"], json!([link.post]), "{now}");
    assert!(inside["direction"].get("occurrence").is_none(), "{now}");
    for (view, before) in before.iter().enumerate() {
        same_numbers(&along(&rig.doc, view), before);
    }
    let mut told = list(&saved["warnings"]).iter();
    assert!(
        !told.any(|text| text.as_str().is_some_and(|t| t.contains("explode view"))),
        "{saved}"
    );

    rig.doc.undo().unwrap();
    assert_eq!(rig.file()["explode_views"], was);
}

/// A contact set of the post at one placement and the rail at the other is
/// of the link's two placements.
#[test]
fn contact_sets_name_the_link_s_placements() {
    let mut rig = Rig::new("6512-contacts");
    let [on_post, _] = rig.seen(1);
    let [_, on_rail] = rig.seen(0);
    run(
        &mut rig.doc,
        json!({"cmd": "add_contact_set", "occurrences": [on_post, on_rail]}),
    );
    let was = rig.file()["contact_sets"].clone();
    rig.replace();
    let [first, second] = rig.places;
    assert_eq!(
        rig.file()["contact_sets"][0]["occurrences"],
        json!([second, first])
    );
    rig.doc.undo().unwrap();
    assert_eq!(rig.file()["contact_sets"], was);
}

/// The post is also placed beside the sub-assembly: a dimension on it there
/// stays as it is, and one on the post in the sub-assembly is on the link.
#[test]
fn an_annotation_on_a_part_placed_outside_stays_on_it() {
    let mut rig = Rig::new("6512-annotation");
    let beside = Transform::translation([0.0, -500.0, 0.0]);
    let alone = rig.doc.copy_occurrence(rig.post.0, Some(beside)).unwrap();
    let post = rig.post.1;
    let [on_post, _] = rig.seen(0);
    for at in [alone.to_string(), on_post] {
        let on = |role: &str| {
            let mut pick = face(post, role);
            pick["occurrence"] = json!(at);
            pick
        };
        run(
            &mut rig.doc,
            json!({"cmd": "add_annotation", "kind": "distance", "a": on("bottom"),
                   "b": on("top")}),
        );
    }
    let kept = |rig: &Rig| {
        let mut file = rig.file();
        // (Annotations of the oldest form are kept under their old name.)
        match file["annotations"].take() {
            Value::Null => file["measurements"].take(),
            found => found,
        }
    };
    let shown = |rig: &Rig| query(&rig.doc, json!({"query": "annotations"}))[0].clone();
    let (was, before) = (kept(&rig), shown(&rig));
    assert_eq!(before["value"], 500.0, "{before}");

    let (_, link) = rig.replace();
    let now = kept(&rig);
    assert_eq!(now[0], was[0], "the one outside");
    let after = shown(&rig);
    assert_eq!(after["value"], before["value"], "{after}");
    assert_eq!(after["error"], Value::Null, "{after}");
    for end in ["a", "b"] {
        let pick = &now[1][end];
        assert_eq!(pick["body"], json!(link.post), "{pick}");
        assert_eq!(pick["occurrence"], json!(rig.places[0]), "{pick}");
        let name = pick["face"].as_str().unwrap();
        assert!(
            name.starts_with(&format!("{}:import(", link.base)),
            "{pick}"
        );
    }

    rig.doc.undo().unwrap();
    assert_eq!(kept(&rig), was);
}

/// Discard History with Flatten: Isolate and a Display State are about the
/// component's new bodies at the placement they were about.
#[test]
fn flattened_parts_stay_isolated_and_hidden() {
    let mut rig = Rig::new("6512-flatten");
    let [_, on_rail] = rig.seen(1);
    let hide = |visible: bool| json!({"cmd": "set_occurrence_visible", "occurrence": rig.rail.0, "visible": visible});
    let (off, on) = (hide(false), hide(true));
    run(&mut rig.doc, off);
    run(
        &mut rig.doc,
        json!({"cmd": "add_display_state", "name": "Bare"}),
    );
    run(&mut rig.doc, on);
    // Only now: a state keeps what the view is isolated to.
    run(
        &mut rig.doc,
        json!({"cmd": "set_isolation", "items": [{"occurrence": on_rail}]}),
    );
    run(
        &mut rig.doc,
        json!({"cmd": "discard_history", "component": "Sub", "flatten": true}),
    );
    let shown = rig.doc.shown_instances();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(shown[0].path, [rig.places[1]]);
    let rail = shown[0].body;
    let bare = rig.doc.display_state_instances("Bare").unwrap();
    let bare: Vec<_> = bare.into_iter().filter(|i| i.visible).collect();
    assert_eq!(bare.len(), 2, "{bare:?}");
    assert!(bare.iter().all(|i| i.body != rail), "{bare:?}");
}
