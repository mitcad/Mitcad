// SPDX-License-Identifier: MIT
//! A dimension and notes on what Move Features into a Component moves show
//! what they showed (mitcad#6523), with the mock kernel: a dimension from a
//! body that moves to one that stays, and notes on its face, on its
//! sketch's line and on a construction plane, into a new component placed in
//! the source, into one placed in the root and into an existing one placed
//! otherwise. There the point a note was picked at and the directions of an
//! annotation's plane, kept in the component's coordinates, are written in
//! the destination's. From an occurrence, and from the root, where a pick
//! gives no occurrence.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A box in the active component: its sketch and its body.
fn extrude(doc: &mut Doc, x: f64, height: f64) -> (FeatureUid, BodyUid) {
    let sketch = run(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    run(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 0],
               "width": 20, "height": 20}),
    );
    let made = run(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
            "extent": {"type": "distance", "distance": height}, "operation": "new_body"}}),
    );
    let uid = |value: &Value| value.as_str().unwrap().parse().unwrap();
    (uid(&sketch), BodyUid::new(uid(&made["uid"]), 0))
}

fn top(body: BodyUid) -> Value {
    json!({"body": body, "face": format!("{}:end({R})", body.feature)})
}

/// The annotations as the file keeps them.
fn kept(doc: &Doc) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["annotations"].clone()
}

/// What each annotation shows: its value and where it is drawn.
fn shown(doc: &Doc) -> Vec<Value> {
    let answer = doc.query(r#"{"query": "annotations"}"#).unwrap();
    let annotations: Vec<Value> = serde_json::from_str(&answer).unwrap();
    annotations
        .iter()
        .map(|annotation| {
            assert_eq!(annotation["error"], Value::Null, "{annotation}");
            assert!(annotation["drawing"].is_object(), "{annotation}");
            json!([annotation["value"], annotation["drawing"]])
        })
        .collect()
}

/// The same but for the rounding of numbers.
fn same(now: &Value, was: &Value) -> bool {
    match (now, was) {
        (Value::Number(now), Value::Number(was)) => {
            (now.as_f64().unwrap() - was.as_f64().unwrap()).abs() < 1e-6
        }
        (Value::Array(now), Value::Array(was)) => {
            now.len() == was.len() && now.iter().zip(was).all(|(now, was)| same(now, was))
        }
        (Value::Object(now), Value::Object(was)) => {
            now.len() == was.len()
                && now
                    .iter()
                    .all(|(key, now)| was.get(key).is_some_and(|was| same(now, was)))
        }
        _ => now == was,
    }
}

#[track_caller]
fn assert_shown(doc: &Doc, was: &[Value], case: &str) {
    let now = shown(doc);
    assert_eq!(now.len(), was.len(), "{case}");
    for (now, was) in now.iter().zip(was) {
        assert!(same(now, was), "{case}: {now} is not {was}");
    }
}

/// A block of 20 mm with a construction plane 30 above its bottom, in
/// `Arm`, 50 up, or in the root; a wall in the root, 60 high, that it stands
/// above or beside; `Bin`, turned a quarter about Z.
struct Rig {
    doc: Doc,
    source: (ComponentUid, Option<OccurrenceUid>),
    bin: (ComponentUid, OccurrenceUid),
    block: BodyUid,
    /// The block's features and the plane.
    features: Vec<FeatureUid>,
}

impl Rig {
    fn new(in_root: bool) -> Self {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().measures_selections.set(true);
        let source = if in_root {
            (ComponentUid::ROOT, None)
        } else {
            let above = Transform::translation([0.0, 0.0, 50.0]);
            let (arm, occurrence) = doc.create_component(Some("Arm"), above, true).unwrap();
            (arm, Some(occurrence))
        };
        let (sketch, block) = extrude(&mut doc, 0.0, 20.0);
        let plane = run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_plane",
                   "definition": {"type": "offset", "plane": "xy", "distance": 30}}}),
        );
        let plane: FeatureUid = plane["uid"].as_str().unwrap().parse().unwrap();
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (_, wall) = extrude(&mut doc, 15.0, 60.0);
        let quarter = Transform {
            linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [100.0, 0.0, 0.0],
        };
        let bin = doc.create_component(Some("Bin"), quarter, false).unwrap();

        let at = |mut pick: Value| {
            if let Some(occurrence) = source.1 {
                pick["occurrence"] = json!(occurrence);
            }
            pick
        };
        for mut command in [
            json!({"kind": "distance", "a": at(top(block)), "b": top(wall),
                   "plane": {"normal": [1, 0, 0]}, "line_offset": 8, "text_offset": [1, 2]}),
            json!({"text": "Face", "a": at(top(block)), "at": [5, 15, 20],
                   "plane": {"normal": [0, 0, 1], "x": [0, 1, 0]}, "text_offset": [12, 6]}),
            json!({"text": "Line", "a": at(json!({"sketch": sketch, "curve": "c1"})),
                   "at": [7, -3, 0], "plane": {"normal": [0, -1, 0], "x": [1, 0, 0]},
                   "text_offset": [12, 6]}),
            json!({"text": "Plane", "a": at(json!({"datum": plane})), "at": [3, 4, 30],
                   "plane": {"pick": at(json!({"datum": plane}))}, "text_offset": [12, 6]}),
        ] {
            command["cmd"] = json!("add_annotation");
            run(&mut doc, command);
        }
        Self {
            doc,
            source,
            bin,
            block,
            features: vec![sketch, block.feature, plane],
        }
    }

    fn move_into(&mut self, into: &str) {
        let mut command = json!({"cmd": "move_to_component", "component": self.source.0,
                                 "features": self.features});
        let destination = match into {
            "new" => json!({"kind": "new", "parent": "C0", "parent_occurrence": "",
                            "name": "Moved"}),
            "existing" => json!({"kind": "existing", "component": self.bin.0,
                                 "occurrence": self.bin.1}),
            _ => Value::Null,
        };
        if !destination.is_null() {
            let source = self.source.1.map(|o| o.to_string());
            command["source_occurrence"] = json!(source.unwrap_or_default());
            command["destination"] = destination;
        }
        run(&mut self.doc, command);
    }

    /// The path that places the block, its only one.
    fn block_at(&self) -> String {
        let component = self.doc.body_component(self.block).unwrap();
        assert_ne!(component, self.source.0);
        let paths = self.doc.assembly().paths_to(component);
        assert_eq!(paths.len(), 1, "{paths:?}");
        let steps: Vec<String> = paths[0].iter().map(ToString::to_string).collect();
        steps.join("/")
    }
}

/// The occurrence of each pick on what moves.
fn moved_picks(annotations: &Value) -> Vec<Value> {
    let mut picks: Vec<Value> = (0..4)
        .map(|i| annotations[i]["a"]["occurrence"].clone())
        .collect();
    picks.push(annotations[3]["plane"]["pick"]["occurrence"].clone());
    picks
}

#[test]
fn annotations_on_moved_features_show_what_they_showed() {
    for in_root in [false, true] {
        for into in ["child", "new", "existing"] {
            let case = format!("{into}, from the root: {in_root}");
            let mut rig = Rig::new(in_root);
            let (was, before) = (kept(&rig.doc), shown(&rig.doc));
            let up = if in_root { 0.0 } else { 50.0 };
            let distance = if in_root { 40.0 } else { 10.0 };
            assert!(same(&before[0][0], &json!(distance)), "{before:?}");
            let tip = &before[1][1]["arrows"][0]["tip"];
            assert!(same(tip, &json!([5.0, 15.0, up + 20.0])), "{tip}");

            rig.move_into(into);
            let now = kept(&rig.doc);
            let wanted = match rig.source.1 {
                Some(_) => json!(rig.block_at()),
                None => Value::Null,
            };
            assert_eq!(moved_picks(&now), vec![wanted; 5], "{case}: {now}");
            assert_eq!(now[0]["b"], was[0]["b"], "{case}");
            // Written in the coordinates of a component placed otherwise.
            let rewritten = now[1]["at"] != was[1]["at"] && now[0]["plane"] != was[0]["plane"];
            assert_eq!(rewritten, into == "existing", "{case}: {now}");
            assert_shown(&rig.doc, &before, &case);

            rig.doc.undo().unwrap();
            assert_eq!(kept(&rig.doc), was, "{case}");
            assert_shown(&rig.doc, &before, &case);
        }
    }
}
