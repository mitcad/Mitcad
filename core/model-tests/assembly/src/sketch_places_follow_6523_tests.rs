// SPDX-License-Identifier: MIT
//! A sketch is drawn where it was made (`set_sketch_place`, mitcad#4478)
//! after Make Unique, Reparent Occurrence and Move Features into a
//! Component (mitcad#6523), with the mock kernel. A sub-assembly of a post
//! and a rail is placed twice.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A sketch with a circle in the active component.
fn sketch(doc: &mut Doc) -> FeatureUid {
    let made = run(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    run(
        doc,
        json!({"cmd": "sketch.add_circle", "sketch": made, "center": [0, 0], "diameter": 6}),
    );
    made.as_str().unwrap().parse().unwrap()
}

fn keep_place(doc: &mut Doc, sketch: FeatureUid, at: &str) {
    run(
        doc,
        json!({"cmd": "set_sketch_place", "sketch": sketch, "occurrence": at}),
    );
}

/// The places the file keeps.
fn kept(doc: &Doc) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["display"]["sketch_places"].clone()
}

/// The place of every sketch as the timeline gives it to the application.
fn places(doc: &Doc) -> Value {
    let answer = doc.query(r#"{"query": "timeline"}"#).unwrap();
    let timeline: Value = serde_json::from_str(&answer).unwrap();
    let mut found = json!({});
    for feature in timeline["features"].as_array().unwrap() {
        if let Some(place) = feature.get("place") {
            found[feature["uid"].as_str().unwrap()] = place.clone();
        }
    }
    found
}

/// The places kept now, all of them given to the application.
#[track_caller]
fn assert_places(doc: &Doc, wanted: &[(FeatureUid, String)]) {
    let mut expected = json!({});
    for (sketch, place) in wanted {
        expected[sketch.to_string()] = json!(place);
    }
    assert_eq!(kept(doc), expected);
    assert_eq!(places(doc), expected);
}

/// A sketch in the sub-assembly and one in its post, made at the second
/// placement, and one in its rail, made at the first.
struct Rig {
    doc: Doc,
    places: [OccurrenceUid; 2],
    own: FeatureUid,
    post: (OccurrenceUid, FeatureUid),
    rail: (OccurrenceUid, FeatureUid),
}

impl Rig {
    fn new() -> Self {
        let mut doc = Document::new(MockKernel::default());
        let (sub, first) = doc
            .create_component(Some("Sub"), Transform::IDENTITY, true)
            .unwrap();
        let own = sketch(&mut doc);
        let mut part = |name: &str, x: f64| {
            doc.activate_component(sub).unwrap();
            let placed = Transform::translation([x, 0.0, 0.0]);
            let (_, occurrence) = doc.create_component(Some(name), placed, true).unwrap();
            (occurrence, sketch(&mut doc))
        };
        let (post, rail) = (part("Post", 100.0), part("Rail", 200.0));
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let beside = Transform::translation([0.0, 1000.0, 0.0]);
        let second = doc.copy_occurrence(first, Some(beside)).unwrap();
        let mut rig = Self {
            doc,
            places: [first, second],
            own,
            post,
            rail,
        };
        keep_place(&mut rig.doc, own, &second.to_string());
        keep_place(&mut rig.doc, post.1, &format!("{second}/{}", post.0));
        let on_rail = rig.on_rail();
        keep_place(&mut rig.doc, rail.1, &on_rail.1);
        rig
    }

    /// The rail's sketch and its place, which nothing here changes.
    fn on_rail(&self) -> (FeatureUid, String) {
        (self.rail.1, format!("{}/{}", self.places[0], self.rail.0))
    }
}

/// The sketches made in the occurrence are the copy's there; the original's
/// are drawn at another of its placements.
#[test]
fn a_sketch_stays_where_it_was_made_when_that_is_made_unique() {
    let mut rig = Rig::new();
    let was = kept(&rig.doc);
    let second = rig.places[1];
    let (_, copy) = rig.doc.make_unique(second).unwrap();
    let post = copy.occurrences[&rig.post.0];
    assert_places(
        &rig.doc,
        &[
            (copy.features[&rig.own], second.to_string()),
            (copy.features[&rig.post.1], format!("{second}/{post}")),
            rig.on_rail(),
        ],
    );
    rig.doc.undo().unwrap();
    assert_eq!(kept(&rig.doc), was);
    assert_eq!(places(&rig.doc), was);
}

#[test]
fn a_sketch_stays_where_it_was_made_when_that_goes_elsewhere() {
    let mut rig = Rig::new();
    let above = Transform::translation([0.0, 0.0, 50.0]);
    let (_, cell) = rig
        .doc
        .create_component(Some("Cell"), above, false)
        .unwrap();
    let was = kept(&rig.doc);
    let second = rig.places[1];
    let done = run(
        &mut rig.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": second, "parent": cell}),
    );
    let name = |sketch: FeatureUid| json!(rig.doc.feature(sketch).unwrap().name);
    let updated = done["updated"].as_array().unwrap();
    for sketch in [rig.own, rig.post.1] {
        assert!(updated.contains(&name(sketch)), "{done}");
    }
    assert!(!updated.contains(&name(rig.rail.1)), "{done}");
    assert_places(
        &rig.doc,
        &[
            (rig.own, format!("{cell}/{second}")),
            (rig.post.1, format!("{cell}/{second}/{}", rig.post.0)),
            rig.on_rail(),
        ],
    );
    rig.doc.undo().unwrap();
    assert_eq!(kept(&rig.doc), was);
}

/// The post's features go into a component placed in it, so into both
/// placements of the post.
#[test]
fn a_sketch_stays_where_it_was_made_when_its_features_go_into_a_child() {
    let mut rig = Rig::new();
    let was = kept(&rig.doc);
    let post = rig.doc.feature(rig.post.1).unwrap().component;
    let done = run(
        &mut rig.doc,
        json!({"cmd": "move_to_component", "component": post}),
    );
    let new = done["components"][0]["occurrence"].as_str().unwrap();
    let second = rig.places[1];
    assert_places(
        &rig.doc,
        &[
            (rig.own, second.to_string()),
            (rig.post.1, format!("{second}/{}/{new}", rig.post.0)),
            rig.on_rail(),
        ],
    );
    rig.doc.undo().unwrap();
    assert_eq!(kept(&rig.doc), was);
}

/// A chosen destination takes the features of a component placed once: into
/// a component made in the root, an existing one, and the root itself, whose
/// sketches have no place.
#[test]
fn a_sketch_stays_where_it_was_made_when_it_goes_to_a_chosen_destination() {
    let mut doc = Document::new(MockKernel::default());
    let (arm_component, arm) = doc
        .create_component(Some("Arm"), Transform::IDENTITY, true)
        .unwrap();
    let made = sketch(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let beside = Transform::translation([30.0, 0.0, 0.0]);
    let (bin_component, bin) = doc.create_component(Some("Bin"), beside, false).unwrap();
    keep_place(&mut doc, made, &arm.to_string());
    let was = kept(&doc);
    for (destination, root) in [
        (
            json!({"kind": "new", "parent": "C0", "parent_occurrence": "", "name": "Moved"}),
            false,
        ),
        (
            json!({"kind": "existing", "component": bin_component, "occurrence": bin}),
            false,
        ),
        (
            json!({"kind": "existing", "component": "C0", "occurrence": ""}),
            true,
        ),
    ] {
        let done = run(
            &mut doc,
            json!({"cmd": "move_to_component", "component": arm_component, "features": [made],
                   "source_occurrence": arm, "destination": destination}),
        );
        if root {
            assert_eq!(kept(&doc), Value::Null, "{done}");
            assert_eq!(places(&doc), json!({}), "{done}");
        } else {
            let at = done["components"][0]["occurrence"].as_str().unwrap();
            assert_ne!(at, arm.to_string());
            assert_places(&doc, &[(made, at.to_owned())]);
        }
        doc.undo().unwrap();
        assert_eq!(kept(&doc), was);
    }
}
