// SPDX-License-Identifier: MIT
//! A drawing's hatch choices and its links between views follow the moves
//! and renames of what they name (mitcad#6508), with the mock kernel: a
//! block placed in a unit, with a hatch spacing chosen for its body, its
//! occurrence not sectioned, and a linked leader to an edge of it. The unit
//! goes into another component, the block's features go into a new one, and
//! the unit is replaced with a link to a design of its own. Flatten, which
//! takes an occurrence that is not sectioned, leaves a linked component of
//! it as it was hatched (mitcad#6651).

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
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

/// The first sheet of the only drawing, as the design keeps it.
fn sheet(doc: &Doc) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(file["drawings"].as_array().map(Vec::len), Some(1));
    file["drawings"][0]["sheets"][0].clone()
}

struct Rig {
    doc: Doc,
    /// The unit, placed in the root, and the block, placed in the unit.
    unit: (ComponentUid, OccurrenceUid),
    block: (ComponentUid, OccurrenceUid),
    made: FeatureUid,
}

/// The unit and its block, in the design's drawing or (`own`) in one of the
/// unit's.
fn rig(own: bool) -> Rig {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().lists_geometry.set(true);
    let unit = doc
        .create_component(Some("Unit"), Transform::IDENTITY, true)
        .unwrap();
    let aside = Transform::translation([10.0, 0.0, 0.0]);
    let block = doc.create_component(Some("Block"), aside, true).unwrap();
    let made = run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
            "length": 40, "width": 30, "height": 20, "operation": "new_body"}}),
    );
    let made: FeatureUid = made["uid"].as_str().unwrap().parse().unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let mut drawing = json!({"cmd": "add_drawing", "size": "A3"});
    let at = if own {
        drawing["component"] = json!(unit.0);
        block.1.to_string()
    } else {
        format!("{}/{}", unit.1, block.1)
    };
    let body = format!("{made}.b0");
    for command in [
        drawing,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "direction": "front", "at": [100, 120], "scale": "1:1"}),
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 1, "body": body,
               "occurrence": at, "spacing": 4}),
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 1, "occurrence": at,
               "sectioned": false}),
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "leader",
               "first": {"view": 1, "pick": {"body": body, "occurrence": at,
                                             "edge": format!("E{{{made}:side0|{made}:side3}}")}},
               "second": {"at": [200, 200]}, "text": "Grain up"}),
    ] {
        run(&mut doc, command);
    }
    let rig = Rig {
        doc,
        unit,
        block,
        made,
    };
    rig.check(&at, &at);
    rig
}

impl Rig {
    /// Asserts that the body's hatch choice and the leader are on the
    /// block's body at `body_at`, and the occurrence's choice at `at`.
    #[track_caller]
    fn check(&self, body_at: &str, at: &str) {
        let sheet = sheet(&self.doc);
        let body = format!("{}.b0", self.made);
        assert_eq!(
            sheet["hatches"],
            json!([{"body": body, "occurrence": body_at, "spacing": 4.0},
                   {"occurrence": at, "sectioned": false}])
        );
        let pick = &sheet["links"][0]["first"]["pick"];
        assert_eq!(pick["body"], json!(body), "{sheet}");
        assert_eq!(pick["occurrence"], json!(body_at), "{sheet}");
    }

    /// Where the leader's ends are on the sheet.
    #[track_caller]
    fn ends(&self) -> Vec<f64> {
        let listed = query(
            &self.doc,
            json!({"query": "drawing_links", "drawing": "D1", "sheet": 0}),
        );
        let mut out = Vec::new();
        for end in listed["links"][0]["ends"].as_array().unwrap() {
            let end = end.as_array().unwrap_or_else(|| panic!("{listed}"));
            out.extend(end.iter().map(|v| v.as_f64().unwrap()));
        }
        assert_eq!(out.len(), 4, "{listed}");
        out
    }

    /// Saves the unit as a design of its own and replaces it with a link;
    /// the link's body.
    fn replace(&mut self, name: &str) -> String {
        let dir = unique_temp_dir(name);
        run(
            &mut self.doc,
            json!({"cmd": "save_component_as_design", "component": "Unit",
                   "path": dir.join("Unit.mitcad"), "base": dir, "replace": true}),
        );
        let _ = std::fs::remove_dir_all(&dir);
        let bodies = self.doc.component_bodies(self.unit.0);
        assert_eq!(bodies.len(), 1, "{bodies:?}");
        bodies[0].to_string()
    }
}

#[track_caller]
fn same_ends(now: &[f64], was: &[f64]) {
    let near = now.iter().zip(was).all(|(a, b)| (a - b).abs() < 1e-6);
    assert!(near, "{now:?} is not {was:?}");
}

#[test]
fn hatches_and_a_linked_leader_follow_an_occurrence_into_another_component() {
    let mut rig = rig(false);
    let ends = rig.ends();
    let above = Transform::translation([0.0, 0.0, 50.0]);
    let (_, cell) = rig
        .doc
        .create_component(Some("Cell"), above, false)
        .unwrap();
    let unit = rig.unit.1;
    let result = run(
        &mut rig.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": unit.to_string(),
               "parent": cell.to_string()}),
    );
    let updated = result["updated"].as_array().unwrap();
    assert!(updated.contains(&json!("Drawing1")), "{result}");
    let at = format!("{cell}/{unit}/{}", rig.block.1);
    rig.check(&at, &at);
    same_ends(&rig.ends(), &ends);

    rig.doc.undo().unwrap();
    let at = format!("{unit}/{}", rig.block.1);
    rig.check(&at, &at);
}

/// A hatch choice left on a sheet without its view does not keep an
/// occurrence in the component the drawing is of: it stays as it was,
/// without effect.
#[test]
fn a_hatch_choice_does_not_keep_an_occurrence_in_a_drawn_component() {
    let mut rig = rig(true);
    let id = sheet(&rig.doc)["links"][0]["id"].clone();
    for command in [
        json!({"cmd": "delete_drawing_link", "drawing": "D1", "link": id}),
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": 1}),
    ] {
        run(&mut rig.doc, command);
    }
    let was = sheet(&rig.doc)["hatches"].clone();
    let at = format!("{}/{}", rig.unit.1, rig.block.1);
    run(
        &mut rig.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": at, "parent": ""}),
    );
    assert_eq!(sheet(&rig.doc)["hatches"], was);
}

/// The block's features go into a new component placed in the block: its
/// body's choice and the leader go along, the block's own choice stays.
#[test]
fn hatches_and_a_linked_leader_follow_features_into_a_new_component() {
    let mut rig = rig(false);
    let ends = rig.ends();
    let block = rig.block;
    run(
        &mut rig.doc,
        json!({"cmd": "move_to_component", "component": block.0}),
    );
    let placed = &rig.doc.assembly().occurrences;
    let new = placed.iter().find(|o| o.parent == block.0).unwrap().uid;
    let at = format!("{}/{}", rig.unit.1, block.1);
    rig.check(&format!("{at}/{new}"), &at);
    same_ends(&rig.ends(), &ends);
}

/// The unit replaced with a link: what was chosen for the block, whose
/// occurrence goes, is chosen for its body in the link.
#[test]
fn hatches_and_a_linked_leader_follow_a_component_into_its_own_design() {
    for own in [false, true] {
        let mut rig = rig(own);
        let body = rig.replace(if own { "6508-unit" } else { "6508-design" });
        let sheet = sheet(&rig.doc);
        let mut choice = json!({"body": body, "spacing": 4.0, "sectioned": false});
        if !own {
            choice["occurrence"] = json!(rig.unit.1);
        }
        assert_eq!(sheet["hatches"], json!([choice]));
        let pick = &sheet["links"][0]["first"]["pick"];
        assert_eq!(pick["body"], json!(body), "{sheet}");
        let at = pick["occurrence"].as_str().unwrap();
        let wanted = if own {
            String::new()
        } else {
            rig.unit.1.to_string()
        };
        assert_eq!(at, wanted, "{sheet}");
        let feature = body.split('.').next().unwrap();
        let edge = pick["edge"].as_str().unwrap();
        assert!(edge.starts_with(&format!("E{{{feature}:import(")), "{edge}");
    }
}

/// The bodies the section (view 2) hatches, each with where it is placed.
fn hatched(doc: &Doc) -> BTreeSet<(String, String)> {
    let drawing = query(doc, json!({"query": "drawing", "drawing": "D1"}));
    let groups = drawing["sheets"][0]["groups"].as_array().unwrap();
    let items = groups
        .iter()
        .filter(|group| group["id"] == "view-section")
        .flat_map(|group| group["items"].as_array().unwrap());
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    items
        .filter(|item| item["pen"] == "hatch")
        .map(|item| {
            let end = |i: usize, k: usize| item["line"][i][k].as_f64().unwrap();
            let middle = [0, 1].map(|k| (end(0, k) + end(1, k)) / 2.0);
            let found = query(
                doc,
                json!({"query": "drawing_hatch", "drawing": "D1", "view": 2, "at": middle}),
            );
            (text(&found["body"]), text(&found["occurrence"]))
        })
        .collect()
}

/// Discard History with Flatten of a machine whose frame is not sectioned
/// and holds a linked motor (mitcad#6651): the frame goes, and the motor,
/// placed in the machine now, is not sectioned either. A hatching of the
/// motor's own stays, with what the frame's adds to it.
#[test]
fn a_linked_component_keeps_the_hatches_of_the_occurrence_flatten_takes() {
    for own in [false, true] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().cuts_sections.set(true);
        doc.kernel().adopts_bounds.set(true);
        // The machine's block, the frame's and the motor's side by side
        // along x, 10 apart, each component placed in the one before it.
        // All are 10 deep: the replaced motor's body is read from its data,
        // which the mock gives as a cube of 10 at the motor's origin, so
        // the section along the middle cuts it as well.
        let mut place = |name: &str, x: f64| {
            let at = Transform::translation([x, 0.0, 0.0]);
            let made = doc.create_component(Some(name), at, true).unwrap();
            run(
                &mut doc,
                json!({"cmd": "add_feature", "def": {
                    "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
                    "length": 40, "width": 10, "height": 20, "operation": "new_body"}}),
            );
            made
        };
        let machine = place("Machine", 0.0);
        let frame = place("Frame", 50.0);
        let motor = place("Motor", 50.0);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let dir = unique_temp_dir("6651-motor");
        let saved = run(
            &mut doc,
            json!({"cmd": "save_component_as_design", "component": "Motor",
                   "path": dir.join("Motor.mitcad"), "base": dir, "replace": true}),
        );
        assert_eq!(saved["replaced"], true, "{saved}");
        let in_frame = format!("{}/{}", machine.1, frame.1);
        let in_motor = format!("{in_frame}/{}", motor.1);
        for command in [
            json!({"cmd": "add_drawing", "size": "A3"}),
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                   "direction": "top", "at": [150, 80], "scale": "1:1"}),
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
                   "line": [[60, 80], [240, 80]], "at": [150, 200]}),
        ] {
            run(&mut doc, command);
        }
        let all = hatched(&doc);
        assert_eq!(all.len(), 3, "all three are cut: {all:?}");
        run(
            &mut doc,
            json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2,
                   "occurrence": in_frame, "spacing": 4, "sectioned": false}),
        );
        if own {
            run(
                &mut doc,
                json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2,
                       "occurrence": in_motor, "angle": 135}),
            );
        }
        // The machine's own block alone.
        let on_machine = machine.1.to_string();
        let cut = |doc: &Doc| {
            let mut cut = hatched(doc).into_iter();
            let (body, at) = cut.next().expect("the machine's block is cut");
            assert_eq!(at, on_machine);
            assert_eq!(cut.next(), None, "only the machine's block is cut");
            body
        };
        cut(&doc);

        run(
            &mut doc,
            json!({"cmd": "discard_history", "component": "Machine", "flatten": true}),
        );
        let placed: Vec<OccurrenceUid> =
            doc.assembly().children(machine.0).map(|o| o.uid).collect();
        assert_eq!(placed, [motor.1], "the motor stays, in the machine");
        let block = cut(&doc);
        let bodies = doc.component_bodies(machine.0);
        assert_eq!(bodies.len(), 2, "{bodies:?}");
        let of_frame = bodies.iter().find(|body| body.to_string() != block);
        let sheet = sheet(&doc);
        let hatches = sheet["hatches"].as_array().unwrap();
        let (of_bodies, of_occurrences): (Vec<&Value>, Vec<&Value>) = hatches
            .iter()
            .partition(|choice| choice.get("body").is_some());
        assert_eq!(
            of_bodies,
            [
                &json!({"body": of_frame, "occurrence": on_machine, "spacing": 4.0,
                     "sectioned": false})
            ]
        );
        let mut wanted = json!({"occurrence": format!("{on_machine}/{}", motor.1),
                                "spacing": 4.0, "sectioned": false});
        if own {
            wanted["angle"] = json!(135);
        }
        assert_eq!(of_occurrences, [&wanted]);
        remove_temp(&dir);
    }
}
