// SPDX-License-Identifier: MIT
//! The `dependencies` query (mitcad#5752, GitHub mitcad/Mitcad#1809):
//! what a design object is made from and what is made from it, both ways,
//! and what a deletion of it may affect.
//!
//! A master sketch whose width is a user parameter in component A, A's
//! own extrusion of it, a sketch of component B on that extrusion's face
//! at A's first occurrence with a pocket in B's block, and a joint in the
//! root that places both occurrences on the extrusion's face: the master
//! sketch's children are all of them and not a later unrelated feature of
//! A; the pocket's parents lead back to the master sketch; A placed again
//! is told apart from the placement the sketch was made at. A failed
//! fillet's parents lead through its extrusion and sketch to the lost
//! projection and the master sketch. A joint on the pocket that places
//! the occurrence the pocket's sketch is on closes a circle, which stops
//! where it comes back; a shared input reached twice is no circle.
//! Inspecting changes nothing.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::allow_attachments;
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

/// The first face of `role` (`end`, `start`, `side`) of a body.
fn face(doc: &Document<MockKernel>, body: BodyUid, role: &str) -> String {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == role)
        .map(ToString::to_string)
        .unwrap_or_else(|| panic!("{body} has no {role} face"))
}

/// A sketch on `plane` with a rectangle at `corner`, extruded by 5 as a
/// new body in the active component: the sketch, the region, the extrude.
fn block_on(
    doc: &mut Document<MockKernel>,
    plane: SketchPlane,
    corner: [f64; 2],
    width: &ValueInput,
) -> (FeatureUid, String, FeatureUid) {
    let sketch = doc.add_sketch(plane).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, corner, width, &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (sketch, region.to_string(), uid)
}

/// The master-sketch design of the module documentation.
struct Master {
    doc: Document<MockKernel>,
    a: ComponentUid,
    o1: OccurrenceUid,
    o2: OccurrenceUid,
    master: FeatureUid,
    extrusion: FeatureUid,
    block: FeatureUid,
    on_face: FeatureUid,
    pocket: FeatureUid,
    joint: Option<FeatureUid>,
    unrelated: FeatureUid,
    unrelated_sketch: FeatureUid,
}

fn master(with_joint: bool) -> Master {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "spacing", "expression": "10 mm"}),
    );
    // A: the master sketch and its own extrusion.
    let (a, o1) = doc
        .create_component(Some("A"), shift(100.0, 0.0, 10.0), true)
        .unwrap();
    let (master, _, extrusion) = block_on(
        &mut doc,
        SketchPlane::Xy,
        [0.0, 0.0],
        &ValueInput::Name("spacing".to_owned()),
    );
    let extruded = BodyUid::new(extrusion, 0);
    let top = face(&doc, extruded, "end");
    // B: a block of its own, a sketch on A's extrusion at A:1 and a
    // pocket of it in the block.
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, o2) = doc
        .create_component(Some("B"), shift(0.0, 50.0, -3.0), true)
        .unwrap();
    allow_attachments(&mut doc);
    let (_, _, block) = block_on(&mut doc, SketchPlane::Xy, [0.0, 0.0], &num(20.0));
    let on_face: FeatureUid = command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": top, "body": extruded},
               "occurrence": o1.to_string()}),
    )["uid"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let region = doc
        .add_rectangle(on_face, [2.0, 2.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    let pocket = doc
        .add_feature(
            &extrude(on_face, &[&region], 2.0, "cut", &[BodyUid::new(block, 0)]),
            None,
        )
        .unwrap()
        .uid;
    // The root: a joint that places B's block on A's extrusion.
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let joint = with_joint.then(|| {
        let block_top = face(&doc, BodyUid::new(block, 0), "end");
        let extruded_top = face(&doc, extruded, "end");
        let placed = command(
            &mut doc,
            json!({"cmd": "add_joint", "kind": "rigid", "component": "C0",
                   "a": {"occurrence": o2.to_string(),
                         "geometry": {"body": BodyUid::new(block, 0), "face": block_top}},
                   "b": {"occurrence": o1.to_string(),
                         "geometry": {"body": extruded, "face": extruded_top}}}),
        );
        placed["uid"].as_str().unwrap().parse().unwrap()
    });
    // A later feature of A that uses none of it.
    doc.activate_component(a).unwrap();
    let (unrelated_sketch, _, unrelated) =
        block_on(&mut doc, SketchPlane::Xz, [30.0, 0.0], &num(6.0));
    Master {
        doc,
        a,
        o1,
        o2,
        master,
        extrusion,
        block,
        on_face,
        pocket,
        joint,
        unrelated,
        unrelated_sketch,
    }
}

fn key(uid: FeatureUid) -> String {
    format!("feature:{uid}")
}

/// Every node of a tree, each once.
fn tree_nodes(branches: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for branch in branches.as_array().into_iter().flatten() {
        out.insert(branch["node"].as_str().unwrap().to_owned());
        out.extend(tree_nodes(&branch["branches"]));
    }
    out
}

/// The branch of `node` among `branches`, at the top level.
fn branch<'a>(branches: &'a Value, node: &str) -> &'a Value {
    branches
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["node"] == node)
        .unwrap_or_else(|| panic!("no {node} in {branches}"))
}

/// Whether any branch of the tree is a cycle back to `node`.
fn cycles_to(branches: &Value, node: &str) -> bool {
    branches.as_array().into_iter().flatten().any(|b| {
        (b["node"] == node && b["cycle"] == json!(true)) || cycles_to(&b["branches"], node)
    })
}

#[test]
fn a_master_sketchs_children_and_its_deletions_impact_leave_an_unrelated_feature_out() {
    let m = master(true);
    let joint = m.joint.expect("the joint");
    let before = query(&m.doc, json!({"query": "document"}));
    let answer = query(
        &m.doc,
        json!({"query": "dependencies", "of": {"feature": m.master}, "impact": "delete"}),
    );
    assert_eq!(answer["of"], json!([key(m.master)]), "{answer}");
    let children = tree_nodes(&answer["children"]);
    for uid in [m.extrusion, m.on_face, m.pocket, joint] {
        assert!(children.contains(&key(uid)), "{uid} missing: {answer}");
    }
    for uid in [m.unrelated, m.unrelated_sketch, m.block] {
        assert!(!children.contains(&key(uid)), "{uid} listed: {answer}");
    }
    // The extrusion takes the master sketch's profile; the sketch of B is
    // on the extrusion's face at A:1, seen from B:1.
    let extrusion = branch(&answer["children"], &key(m.extrusion));
    assert_eq!(extrusion["reason"], "profile", "{answer}");
    let on_face = branch(&extrusion["branches"], &key(m.on_face));
    assert_eq!(on_face["reason"], "plane", "{answer}");
    assert_eq!(on_face["source"], m.o1.to_string(), "{answer}");
    assert_eq!(on_face["target"], m.o2.to_string(), "{answer}");
    assert_eq!(
        branch(&on_face["branches"], &key(m.pocket))["reason"],
        "profile"
    );
    // The joint places both occurrences.
    let placed = branch(&extrusion["branches"], &key(joint));
    assert_eq!(placed["reason"], "input", "{answer}");
    let occurrences = tree_nodes(&placed["branches"]);
    assert!(
        occurrences.contains(&format!("occurrence:{}", m.o1)),
        "{answer}"
    );
    assert!(
        occurrences.contains(&format!("occurrence:{}", m.o2)),
        "{answer}"
    );
    // Its parents: the user parameter of its width and the origin plane.
    let parents = tree_nodes(&answer["parents"]);
    assert!(parents.contains("parameter:spacing"), "{answer}");
    assert!(parents.contains(&format!("origin:{}:xy", m.a)), "{answer}");
    // The nodes say what each is.
    assert_eq!(answer["nodes"][key(m.pocket)]["type"], "extrude");
    assert_eq!(answer["nodes"][key(m.pocket)]["component_name"], "B");
    assert_eq!(answer["nodes"][key(m.master)]["component_name"], "A");

    // Deleting it: the extrusion loses its input, the rest may change;
    // nothing fails now and nothing was tried; A and B are affected.
    let impact = &answer["impact"];
    assert_eq!(impact["change"], "delete");
    assert_eq!(impact["tried"], false);
    let items = impact["items"].as_array().unwrap();
    let item = |uid: FeatureUid| {
        items
            .iter()
            .find(|i| i["node"] == key(uid))
            .unwrap_or_else(|| panic!("{uid} not affected: {impact}"))
    };
    assert_eq!(item(m.extrusion)["loses_input"], true);
    assert_eq!(item(m.extrusion)["depth"], 1);
    for uid in [m.on_face, m.pocket, joint] {
        assert_eq!(item(uid)["loses_input"], false, "{impact}");
        assert_eq!(item(uid)["failing_now"], false, "{impact}");
        assert_eq!(item(uid)["trial"], "not_tried", "{impact}");
    }
    assert_eq!(
        item(m.pocket)["via"],
        json!([key(m.extrusion), key(m.on_face)]),
        "{impact}"
    );
    assert!(
        items
            .iter()
            .all(|i| i["node"] != key(m.unrelated) && i["node"] != key(m.unrelated_sketch)),
        "{impact}"
    );
    let components: Vec<&str> = impact["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(
        components.contains(&"A") && components.contains(&"B"),
        "{impact}"
    );

    // The parameter's children are the master sketch's and the sketch.
    let spacing = query(
        &m.doc,
        json!({"query": "dependencies", "of": {"parameter": "spacing"}, "direction": "children"}),
    );
    assert_eq!(spacing["of"], json!(["parameter:spacing"]));
    let reached = tree_nodes(&spacing["children"]);
    assert!(
        reached.contains(&key(m.master)) && reached.contains(&key(m.pocket)),
        "{spacing}"
    );
    assert!(spacing.get("parents").is_none(), "{spacing}");

    // Inspection changed nothing: no undo step, the same revision.
    let after = query(&m.doc, json!({"query": "document"}));
    assert_eq!(after["revision"], before["revision"]);
    assert_eq!(after["undo"], before["undo"]);
}

#[test]
fn the_pockets_parents_lead_back_to_the_master_sketch() {
    let m = master(true);
    let answer = query(
        &m.doc,
        json!({"query": "dependencies", "of": {"feature": m.pocket}, "direction": "parents"}),
    );
    assert!(answer.get("children").is_none(), "{answer}");
    let on_face = branch(&answer["parents"], &key(m.on_face));
    assert_eq!(on_face["reason"], "profile", "{answer}");
    let extrusion = branch(&on_face["branches"], &key(m.extrusion));
    assert_eq!(extrusion["reason"], "plane", "{answer}");
    let master = branch(&extrusion["branches"], &key(m.master));
    assert_eq!(master["reason"], "profile", "{answer}");
    assert!(
        tree_nodes(&master["branches"]).contains("parameter:spacing"),
        "{answer}"
    );
    // The pocket also cuts B's block.
    assert!(
        tree_nodes(&answer["parents"]).contains(&key(m.block)),
        "{answer}"
    );
    assert!(
        !tree_nodes(&answer["parents"]).contains(&key(m.unrelated)),
        "{answer}"
    );
}

#[test]
fn of_two_placements_of_a_the_one_the_sketch_was_made_at_has_it() {
    let mut m = master(false);
    // A placed again (A:2), at another place.
    let o3 = m
        .doc
        .add_occurrence(m.a, ComponentUid::ROOT, shift(140.0, 0.0, 10.0))
        .unwrap();
    let at = |doc: &Document<MockKernel>, o: OccurrenceUid| {
        let answer = query(
            doc,
            json!({"query": "dependencies", "of": {"occurrence": o.to_string()},
                   "direction": "children"}),
        );
        assert_eq!(answer["placement"], o.to_string(), "{answer}");
        tree_nodes(&answer["children"])
    };
    assert!(at(&m.doc, m.o1).contains(&key(m.on_face)));
    assert!(!at(&m.doc, o3).contains(&key(m.on_face)));
    // The master sketch is a shared definition: both placements take a
    // change of it.
    let answer = query(
        &m.doc,
        json!({"query": "dependencies", "of": {"feature": m.master}, "direction": "children"}),
    );
    assert_eq!(answer["nodes"][key(m.master)]["placements"], 2, "{answer}");
    // The component's definition: its occurrences and what uses it.
    let component = query(
        &m.doc,
        json!({"query": "dependencies", "of": {"component": m.a.to_string()},
               "direction": "children"}),
    );
    let reached = tree_nodes(&component["children"]);
    assert!(reached.contains(&format!("occurrence:{o3}")), "{component}");
    assert!(reached.contains(&key(m.on_face)), "{component}");
    // A body stands for the feature that made it.
    let body = query(
        &m.doc,
        json!({"query": "dependencies", "of": {"body": BodyUid::new(m.extrusion, 0)},
               "direction": "parents"}),
    );
    assert_eq!(body["of"], json!([key(m.extrusion)]), "{body}");
}

#[test]
fn a_failed_fillet_leads_back_through_its_sketch_to_the_lost_projection_and_master_sketch() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "width", "expression": "10 mm"}),
    );
    let (master, region, first) = block_on(
        &mut doc,
        SketchPlane::Xy,
        [0.0, 0.0],
        &ValueInput::Name("width".to_owned()),
    );
    let first_body = BodyUid::new(first, 0);
    let top = format!("{first}:end({region})");
    // A sketch that projects the block's top face, linked.
    let sketch: FeatureUid = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let square: Vec<Curve3> = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
        .iter()
        .zip([[10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 0.0]])
        .map(|(a, b)| Curve3::Line {
            start: [a[0], a[1], 5.0],
            end: [b[0], b[1], 5.0],
        })
        .collect();
    *doc.kernel().curves.borrow_mut() = square;
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": top, "body": first_body,
               "linked": true}),
    );
    let regions = query(&doc, json!({"query": "sketch", "uid": sketch}));
    let key_of_region = regions["regions"][0]["key"].as_str().unwrap().to_owned();
    let second = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": key_of_region}],
               "extent": {"type": "distance", "distance": 3}, "operation": "new_body"}}),
    )["uid"]
        .as_str()
        .unwrap()
        .parse::<FeatureUid>()
        .unwrap();
    let second_body = BodyUid::new(second, 0);
    let (a, b) = doc.body_shape(second_body).unwrap().edges[0].clone();
    let fillet = doc
        .add_feature(
            &def(json!({"type": "fillet", "body": second_body,
                        "edges": [format!("E{{{a}|{b}}}")], "radius": 1})),
            None,
        )
        .unwrap()
        .uid;
    // The master sketch changes; the projected face is gone; the fillet
    // fails.
    doc.kernel().curves.borrow_mut().clear();
    doc.kernel().fail.borrow_mut().insert("fillet");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "width", "value": 12}),
    );
    assert!(
        matches!(doc.status(fillet), Some(s) if !s.is_ok()),
        "{:?}",
        doc.status(fillet)
    );

    let answer = query(
        &doc,
        json!({"query": "dependencies", "of": {"feature": fillet}, "direction": "parents"}),
    );
    let failed = &answer["nodes"][key(fillet)];
    assert_eq!(failed["status"], "error", "{answer}");
    assert!(
        failed["message"].as_str().is_some_and(|m| !m.is_empty()),
        "{answer}"
    );
    let extrusion = branch(&answer["parents"], &key(second));
    assert_eq!(extrusion["reason"], "input", "{answer}");
    let projecting = branch(&extrusion["branches"], &key(sketch));
    assert_eq!(projecting["reason"], "profile", "{answer}");
    let projected = branch(&projecting["branches"], &key(first));
    assert_eq!(projected["reason"], "projection", "{answer}");
    // The projected face is gone: the reference no longer holds.
    assert_ne!(projected["state"], "ok", "{answer}");
    let source = branch(&projected["branches"], &key(master));
    assert_eq!(source["reason"], "profile", "{answer}");
    assert!(
        tree_nodes(&source["branches"]).contains("parameter:width"),
        "{answer}"
    );
    // Down from the master sketch, the fillet is affected and fails now.
    let impact = query(
        &doc,
        json!({"query": "dependencies", "of": {"feature": master}, "direction": "children",
               "impact": "edit"}),
    );
    let item = impact["impact"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["node"] == key(fillet))
        .cloned()
        .unwrap_or_else(|| panic!("the fillet: {impact}"));
    assert_eq!(item["failing_now"], true, "{impact}");
    // No preview was held: only the path is known, never a success.
    assert_eq!(item["trial"], "not_tried", "{impact}");
    assert_eq!(item["loses_input"], false, "{impact}");
}

#[test]
fn a_joint_on_the_pocket_that_places_its_sketchs_occurrence_closes_a_circle() {
    let mut m = master(false);
    // The pocket's floor in B's block.
    let block = BodyUid::new(m.block, 0);
    let pocket = m.pocket.to_string();
    let floor = m
        .doc
        .body_shape(block)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .find(|f| f.starts_with(&format!("{pocket}:")))
        .unwrap_or_else(|| panic!("no face of the pocket"));
    m.doc.activate_component(ComponentUid::ROOT).unwrap();
    let extruded = BodyUid::new(m.extrusion, 0);
    let top = face(&m.doc, extruded, "end");
    let placed = command(
        &mut m.doc,
        json!({"cmd": "add_joint", "kind": "rigid", "component": "C0",
               "a": {"occurrence": m.o1.to_string(),
                     "geometry": {"body": extruded, "face": top}},
               "b": {"occurrence": m.o2.to_string(),
                     "geometry": {"body": block, "face": floor}}}),
    );
    let joint: FeatureUid = placed["uid"].as_str().unwrap().parse().unwrap();
    // Down from the sketch on A's face: the pocket, the joint on it, the
    // occurrence it places and back to the sketch, where it stops.
    let answer = query(
        &m.doc,
        json!({"query": "dependencies", "of": {"feature": m.on_face}, "impact": "edit"}),
    );
    assert!(cycles_to(&answer["children"], &key(m.on_face)), "{answer}");
    assert!(
        tree_nodes(&answer["children"]).contains(&key(joint)),
        "{answer}"
    );
    // And up from it: the joint again, back to the sketch.
    assert!(cycles_to(&answer["parents"], &key(m.on_face)), "{answer}");
    // The impact lists each object once, the selection never.
    let items = answer["impact"]["items"].as_array().unwrap();
    let listed: Vec<&str> = items.iter().map(|i| i["node"].as_str().unwrap()).collect();
    let unique: BTreeSet<&str> = listed.iter().copied().collect();
    assert_eq!(listed.len(), unique.len(), "{answer}");
    assert!(!unique.contains(key(m.on_face).as_str()), "{answer}");
    // The extrusion is the joint's and the sketch's input both: reached
    // twice up from the joint, it is a repeat, no circle.
    let up = query(
        &m.doc,
        json!({"query": "dependencies", "of": {"feature": joint}, "direction": "parents"}),
    );
    assert!(
        tree_nodes(&up["parents"]).contains(&key(m.extrusion)),
        "{up}"
    );
    assert!(!cycles_to(&up["parents"], &key(m.extrusion)), "{up}");
}

#[test]
fn an_unknown_object_is_refused_in_words() {
    let m = master(false);
    let error = m
        .doc
        .query(&json!({"query": "dependencies", "of": {"feature": "F999"}}).to_string())
        .expect_err("no such feature");
    assert!(
        error.to_string().contains("feature F999 does not exist"),
        "{error}"
    );
    let error = m
        .doc
        .query(
            &json!({"query": "dependencies", "of": {"feature": m.master, "parameter": "spacing"}})
                .to_string(),
        )
        .expect_err("two objects");
    assert!(error.to_string().contains("one object"), "{error}");
}
