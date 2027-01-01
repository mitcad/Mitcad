// SPDX-License-Identifier: MIT
//! Paste New of components copied from another design (mitcad#8101) on the
//! mock kernel: `copy_components` takes them as they are, unsaved edits
//! included, and `paste_components` makes independent copies with their
//! nested components, placements, features and parameters in one undo step.
//! The first test is the reported case. Bodies alone:
//! `body_paste_4094_tests.rs`; through the application:
//! `tools/ui-body-paste-test.sh`.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, RecomputeMonitor};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn query(doc: &Doc, query: Value) -> Value {
    let text = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&text).unwrap()
}

fn try_command(doc: &mut Doc, command: &Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn command(doc: &mut Doc, command: Value) -> Value {
    try_command(doc, &command).unwrap_or_else(|e| panic!("{command}: {e}"))
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

fn new_design() -> Doc {
    Document::new(MockKernel::default())
}

/// A block of 10 × 10 × `height` in the active component, made by
/// `operation`: its extrude.
fn block(doc: &mut Doc, height: f64, operation: &str) -> FeatureUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], height, operation, &[]), None)
        .unwrap()
        .uid
}

/// A new component placed in `parent`, active.
fn part(
    doc: &mut Doc,
    parent: ComponentUid,
    name: &str,
    at: Transform,
) -> (ComponentUid, OccurrenceUid) {
    doc.activate_component(parent).unwrap();
    doc.create_component(Some(name), at, true).unwrap()
}

fn copy(doc: &Doc, occurrences: &[String]) -> Value {
    query(
        doc,
        json!({"query": "copy_components", "occurrences": occurrences}),
    )
}

fn paste(copied: &Value) -> Value {
    json!({"cmd": "paste_components", "copied": copied})
}

/// The pasted components, by the answer.
fn made(answer: &Value) -> Vec<(ComponentUid, OccurrenceUid)> {
    answer["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["component"].as_str().unwrap().parse().unwrap(),
                c["occurrence"].as_str().unwrap().parse().unwrap(),
            )
        })
        .collect()
}

/// Every occurrence placed below `component`, at any depth.
fn below(doc: &Doc, component: ComponentUid) -> usize {
    doc.assembly()
        .children(component)
        .map(|o| 1 + below(doc, o.component))
        .sum()
}

/// The bodies shown below the occurrences whose path begins with `top`: by
/// the path of their owner, how many, and where each is placed.
fn shown(doc: &Doc, top: &str) -> BTreeMap<String, Vec<Transform>> {
    let mut shown: BTreeMap<String, Vec<Transform>> = BTreeMap::new();
    for i in doc.instances() {
        if i.path_name == top || i.path_name.starts_with(&format!("{top}/")) {
            shown.entry(i.path_name).or_default().push(i.transform);
        }
    }
    shown
}

/// Nothing failed, and no feature refers to an occurrence that is not there.
fn whole(doc: &Doc) {
    for f in doc.features() {
        assert!(doc.status(f.uid).is_some_and(|s| s.is_ok()), "{}", f.name);
        for o in mitcad_model::joints::referenced_occurrences(&f.def) {
            assert!(doc.assembly().occurrence(o).is_some(), "{}: {o}", f.name);
        }
    }
}

/// The height of a body.
fn height(doc: &Doc, body: BodyUid) -> f64 {
    let bounds = doc.body_shape(body).unwrap().bounds.unwrap();
    (bounds.max[2] - bounds.min[2]).round()
}

/// The reported design: EixoX (O1) with a sketch and an extrude, and EixoZ:1
/// with seven components, five of them with two more in each; 15 of the 17
/// hold a base feature, with 164 bodies in all. Move1 moves a nested one, and
/// Joint1 joins it to EixoX.
fn spindle() -> (Doc, OccurrenceUid) {
    let mut library = new_design();
    let screw = BodyUid::new(block(&mut library, 5.0, "new_body"), 0);
    let screw = query(
        &library,
        json!({"query": "copy_bodies", "bodies": [{"body": screw.to_string()}]}),
    )["bodies"][0]
        .clone();
    let bodies = |doc: &mut Doc, count: usize| {
        command(
            doc,
            json!({"cmd": "paste_bodies", "bodies": vec![screw.clone(); count]}),
        );
    };
    let mut doc = new_design();
    let (_, eixo_x) = part(
        &mut doc,
        ComponentUid::ROOT,
        "EixoX",
        shift(500.0, 0.0, 0.0),
    );
    block(&mut doc, 20.0, "new_body");
    let (eixo_z, top) = part(
        &mut doc,
        ComponentUid::ROOT,
        "EixoZ",
        shift(0.0, 0.0, 100.0),
    );
    let mut bases = 0;
    let mut last = Vec::new();
    for i in 0..7 {
        let at = shift(10.0 * f64::from(i), 0.0, 0.0);
        let (group, held) = part(&mut doc, eixo_z, &format!("Group {i}"), at);
        // The first two hold only components.
        if i >= 2 {
            bodies(&mut doc, if i == 2 { 10 } else { 11 });
            bases += 1;
        }
        for k in 0..(if i < 5 { 2 } else { 0 }) {
            let at = shift(0.0, 5.0 * f64::from(k), 1.0);
            let (_, inner) = part(&mut doc, group, &format!("Part {i}.{k}"), at);
            bodies(&mut doc, 11);
            bases += 1;
            last = vec![(group, held, inner)];
        }
    }
    assert_eq!(bases, 15);
    let (group, held, inner) = last[0];
    command(
        &mut doc,
        json!({"cmd": "add_feature", "component": group.to_string(), "def":
               {"type": "move_occurrence", "occurrences": [inner],
                "transform": {"type": "translate_xyz", "x": 3, "y": 0, "z": 0}}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "component": ComponentUid::ROOT.to_string(), "def":
               {"type": "as_built_joint", "kind": "rigid",
                "a": format!("{top}/{held}/{inner}"), "b": eixo_x.to_string()}}),
    );
    whole(&doc);
    (doc, top)
}

#[test]
fn a_subassembly_pasted_new_into_another_design_keeps_its_components_and_base_features() {
    let (source, top) = spindle();
    let before = source.to_json();
    let copied = copy(&source, &[top.to_string()]);
    assert_eq!(copied["names"], json!(["EixoZ:1"]));
    assert!(copied.get("notes").is_none(), "{copied}");
    assert_eq!(source.to_json(), before, "Copy changes nothing");

    let mut doc = new_design();
    block(&mut doc, 30.0, "new_body");
    let depth = doc.undo_depth();
    let answer = command(&mut doc, paste(&copied));
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    let [(eixo_z, occurrence)] = made(&answer)[..] else {
        panic!("{answer}");
    };
    let a = doc.assembly();
    assert_eq!(a.name(eixo_z), "EixoZ");
    assert_eq!(a.children(ComponentUid::ROOT).count(), 1, "EixoX stays out");
    assert_eq!(a.occurrence(occurrence).unwrap().parent, ComponentUid::ROOT);
    assert_eq!(a.children(eixo_z).count(), 7);
    assert_eq!(below(&doc, eixo_z), 17);
    assert_eq!(a.components.len(), 18, "no other component is left behind");
    let kinds: Vec<&str> = doc
        .features()
        .filter(|f| !f.component.is_root())
        .map(|f| f.def.type_name())
        .collect();
    assert_eq!(kinds.iter().filter(|k| **k == "base").count(), 15);
    assert_eq!(kinds.iter().filter(|k| **k == "move_occurrence").count(), 1);
    assert_eq!(kinds.len(), 16, "Joint1 stays out: {kinds:?}");
    // Each body in its component, where it was.
    let there = shown(&doc, "EixoZ:1");
    assert_eq!(there.values().map(Vec::len).sum::<usize>(), 164);
    assert_eq!(there, shown(&source, "EixoZ:1"));
    whole(&doc);
}

/// Arm, placed twice, with a Plate placed twice in it, and a Cover that
/// holds the same Plate.
fn arms() -> (Doc, [String; 3]) {
    let mut doc = new_design();
    let (arm, arm1) = part(&mut doc, ComponentUid::ROOT, "Arm", shift(100.0, 0.0, 0.0));
    let (_, plate1) = part(&mut doc, arm, "Plate", shift(0.0, 0.0, 10.0));
    block(&mut doc, 5.0, "new_body");
    doc.activate_component(arm).unwrap();
    doc.copy_occurrence(plate1, Some(shift(0.0, 0.0, 20.0)))
        .unwrap();
    part(
        &mut doc,
        ComponentUid::ROOT,
        "Cover",
        shift(0.0, 300.0, 0.0),
    );
    doc.copy_occurrence(plate1, Some(shift(0.0, 0.0, 1.0)))
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let arm2 = doc
        .copy_occurrence(arm1, Some(shift(200.0, 0.0, 0.0)))
        .unwrap();
    let cover = doc
        .assembly()
        .children(ComponentUid::ROOT)
        .nth(1)
        .unwrap()
        .uid;
    (doc, [arm1, arm2, cover].map(|o| o.to_string()))
}

/// The name of the parameter that gives an extrude its height.
fn height_parameter(doc: &Doc) -> String {
    doc.parameters()
        .iter()
        .find(|p| p.comment() == "Extrude1 distance")
        .unwrap()
        .name()
        .to_owned()
}

#[test]
fn pasted_components_share_their_parts_and_are_edited_on_their_own() {
    let (mut source, [arm1, arm2, cover]) = arms();
    // An edit that is not saved, and the design closed after Copy.
    let parameter = height_parameter(&source);
    source.set_parameter(&parameter, 9.0).unwrap();
    let plate_in_arm = {
        let a = source.assembly();
        let arm = a.children(ComponentUid::ROOT).next().unwrap().component;
        format!("{arm1}/{}", a.children(arm).next().unwrap().uid)
    };
    // Plate:1 is inside Arm:1, and comes once with it.
    let copied = copy(&source, &[arm1, plate_in_arm, arm2, cover]);
    drop(source);

    let mut doc = new_design();
    let own = BodyUid::new(block(&mut doc, 30.0, "new_body"), 0);
    let before = doc.to_json();
    let depth = doc.undo_depth();
    let answer = command(&mut doc, paste(&copied));
    let pasted = made(&answer);
    let a = doc.assembly();
    let names: Vec<String> = pasted.iter().map(|(_, o)| a.occurrence_name(*o)).collect();
    assert_eq!(names, ["Arm:1", "Arm:2", "Cover:1"]);
    assert_eq!(pasted[0].0, pasted[1].0, "one Arm, placed twice");
    assert_eq!(a.components.len(), 3, "one Plate for Arm and Cover");
    let plate = a.children(pasted[2].0).next().unwrap().component;
    assert_eq!(a.children(pasted[0].0).count(), 2);
    assert!(a.children(pasted[0].0).all(|o| o.component == plate));
    let body = doc.component_bodies(plate)[0];
    assert_eq!(height(&doc, body), 9.0, "the edit not saved comes along");
    whole(&doc);

    // Placed by Move/Copy: one step with the paste.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": pasted[2].1.to_string(),
               "transform": {"translation": [7, 0, 0]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Paste New"}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    let placed = doc.assembly().clone();
    doc.undo().unwrap();
    assert_eq!(doc.to_json(), before);
    doc.redo().unwrap();
    assert_eq!(doc.assembly().occurrences, placed.occurrences);

    // Saved and opened again, a copied dimension changes the copy alone.
    let mut doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let maker = doc.feature(body.feature).unwrap().name.clone();
    let owned = doc
        .parameters()
        .iter()
        .filter(|p| p.comment() == format!("{maker} distance"))
        .map(|p| p.name().to_owned())
        .collect::<Vec<_>>();
    let copied = owned.last().unwrap();
    doc.set_parameter(copied, 12.0).unwrap();
    assert_eq!((height(&doc, body), height(&doc, own)), (12.0, 30.0));
    whole(&doc);
}

#[test]
fn a_cancelled_or_refused_paste_of_components_leaves_the_design_as_it_was() {
    let (source, chosen) = arms();
    let copied = copy(&source, &chosen);
    let mut doc = new_design();
    block(&mut doc, 30.0, "new_body");
    let before = (doc.to_json(), doc.undo_depth());
    let monitor = Arc::new(RecomputeMonitor::new());
    doc.set_monitor(Some(Arc::clone(&monitor)));
    monitor.cancel_after(1);
    assert!(try_command(&mut doc, &paste(&copied)).is_err());
    assert_eq!((doc.to_json(), doc.undo_depth()), before);
    doc.set_monitor(None);
    let broken = json!({"design": "{}", "names": ["Arm:1"]});
    let refused = try_command(&mut doc, &paste(&broken)).unwrap_err();
    assert!(refused.contains("copy them again"), "{refused}");
    assert_eq!((doc.to_json(), doc.undo_depth()), before);
}

/// Frame with Rail and Clamp in it; Clamp's block is cut by Rail's.
fn clamped() -> (Doc, String, String) {
    let mut doc = new_design();
    let (frame, frame1) = part(&mut doc, ComponentUid::ROOT, "Frame", shift(0.0, 50.0, 0.0));
    let (_, rail) = part(&mut doc, frame, "Rail", shift(5.0, 0.0, 0.0));
    let tool = BodyUid::new(block(&mut doc, 4.0, "new_body"), 0);
    let (_, clamp) = part(&mut doc, frame, "Clamp", shift(0.0, 0.0, 0.0));
    let target = BodyUid::new(block(&mut doc, 8.0, "new_body"), 0);
    let link = json!({"source": format!("{frame1}/{rail}"), "target": format!("{frame1}/{clamp}")});
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def":
               {"type": "combine", "target": target, "tools": [tool], "operation": "cut",
                "keep_tools": true, "tool_links": {tool.to_string(): link}}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    whole(&doc);
    (doc, format!("{frame1}/{rail}"), format!("{frame1}/{clamp}"))
}

#[test]
fn a_reference_between_copied_components_stays_and_one_to_a_part_left_out_makes_bodies() {
    let (source, rail, clamp) = clamped();
    // Both: Clamp is still cut by the copy of Rail.
    let both = copy(&source, &[rail, clamp.clone()]);
    assert!(both.get("notes").is_none(), "{both}");
    let mut doc = new_design();
    block(&mut doc, 30.0, "new_body");
    let pasted = made(&command(&mut doc, paste(&both)));
    let a = doc.assembly();
    assert_eq!(a.name(pasted[1].0), "Clamp");
    assert_eq!(a.children(ComponentUid::ROOT).count(), 2, "without Frame");
    let kinds = |doc: &Doc, component: ComponentUid| -> Vec<String> {
        doc.features()
            .filter(|f| f.component == component)
            .map(|f| f.def.type_name().to_owned())
            .collect()
    };
    assert_eq!(kinds(&doc, pasted[1].0), ["sketch", "extrude", "combine"]);
    let tool = doc.component_bodies(pasted[0].0)[0];
    let cut = doc
        .features()
        .find(|f| f.component == pasted[1].0 && f.def.type_name() == "combine")
        .unwrap();
    let links = cut.def.links();
    assert_eq!(links[0].link.source.0, [pasted[0].1]);
    assert!(cut.def.references().features.contains(&tool.feature));
    whole(&doc);

    // Clamp alone: its cut body, and the answer says so.
    let alone = copy(&source, &[clamp]);
    let mut doc = new_design();
    let answer = command(&mut doc, paste(&alone));
    let pasted = made(&answer);
    assert_eq!(kinds(&doc, pasted[0].0), ["base"]);
    assert_eq!(doc.component_bodies(pasted[0].0).len(), 1);
    let said = answer["link_messages"].to_string();
    assert!(said.contains("Clamp"), "{answer}");
    whole(&doc);
}

#[test]
fn a_component_made_by_an_extrude_brings_the_extrude_and_its_sketch() {
    let mut source = new_design();
    let maker = block(&mut source, 6.0, "new_component");
    let component = source.assembly().created_by(maker).unwrap();
    let occurrence = source
        .assembly()
        .occurrences_of(component)
        .next()
        .unwrap()
        .uid;
    let copied = copy(&source, &[occurrence.to_string()]);
    assert!(copied.get("notes").is_none(), "{copied}");
    let mut doc = new_design();
    block(&mut doc, 30.0, "new_body");
    let [(pasted, _)] = made(&command(&mut doc, paste(&copied)))[..] else {
        panic!("one component");
    };
    let made_by = doc.assembly().component(pasted).unwrap().created_by;
    let extrude = doc.feature(made_by.unwrap()).unwrap();
    assert_eq!(extrude.def.type_name(), "extrude");
    assert!(extrude.component.is_root(), "in the active component");
    assert_eq!(height(&doc, doc.component_bodies(pasted)[0]), 6.0);
    whole(&doc);
}
