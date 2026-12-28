// SPDX-License-Identifier: MIT
//! A Combine Cut of Target Bodies picked one by one (mitcad#3230) with the
//! mock kernel: one tool body of the root cuts the bodies its explicit
//! scope names, each where it was picked: a part placed twice at the
//! picked occurrence only (machined in this assembly, mitcad#2131), a
//! solid of the root in its definition. A body the tool reaches that is
//! not picked, the other occurrence of the shared part and the tool itself
//! keep their geometry; a picked body the tool misses is said; a picked
//! target whose cut fails fails the whole cut before anything changes,
//! its row saying why. The scope comes back after saving and opening again.

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::features::combine::TARGET_IS_TOOL;
use mitcad_model::features::extrude_scope::{
    PICKED_GONE, PICKED_NOT_INCLUDED, PICKED_ONE_UNREACHED, PICKED_TWICE,
};
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::{Document, FeatureStatus, Transform};

/// The mock cuts only what the tool overlaps by its bounds.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.cuts_by_bounds.set(true);
    kernel
}

/// A block of 10 × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64) -> BodyUid {
    let uid = doc
        .add_feature(
            &def(json!({"type":"box", "plane":"xy", "corner":[x, 0],
                "length":10, "width":10, "height":5, "operation":"new_body"})),
            None,
        )
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

fn is_cut(shape: &MockShape) -> bool {
    shape.history.starts_with("cut(")
}

fn shown_bodies(doc: &Document<MockKernel>, path: &[OccurrenceUid]) -> Vec<BodyUid> {
    doc.instances()
        .into_iter()
        .filter(|i| i.path == path)
        .map(|i| i.body)
        .collect()
}

/// The design: a plate placed twice (at the origin and 12 mm along X),
/// two solids of the root and a tool of the root over x and y in [3, 17],
/// 10 high, which reaches both plates and both solids. A third solid of
/// the root lies far away.
struct Design {
    doc: Document<MockKernel>,
    plate: ComponentUid,
    first: OccurrenceUid,
    second: OccurrenceUid,
    plate_body: BodyUid,
    solid: BodyUid,
    other: BodyUid,
    far: BodyUid,
    tool: BodyUid,
}

fn design() -> Design {
    let mut doc = Document::new(kernel());
    let (plate, first) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let plate_body = block(&mut doc, 0.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .copy_occurrence(first, Some(Transform::translation([12.0, 0.0, 0.0])))
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let solid = block(&mut doc, 5.0);
    let other = block(&mut doc, -5.0);
    let far = block(&mut doc, 50.0);
    let uid = doc
        .add_feature(
            &def(json!({"type":"box", "plane":"xy", "corner":[3, 3],
                "length":14, "width":14, "height":10, "operation":"new_body"})),
            None,
        )
        .unwrap()
        .uid;
    Design {
        doc,
        plate,
        first,
        second,
        plate_body,
        solid,
        other,
        far,
        tool: BodyUid::new(uid, 0),
    }
}

/// A Combine Cut of the root by `tool` of the bodies `picked`, each with
/// its component and occurrence ("" for the root), their occurrences
/// included.
fn cut(tool: BodyUid, picked: &[(ComponentUid, String, BodyUid)]) -> Value {
    let mut included: Vec<Value> = Vec::new();
    let mut bodies: Vec<Value> = Vec::new();
    for (component, occurrence, body) in picked {
        let target = json!({"component": component, "occurrence": occurrence});
        if !included.contains(&target) {
            included.push(target);
        }
        bodies.push(json!({"component": component, "occurrence": occurrence, "body": body}));
    }
    json!({"type":"combine", "tools":[tool], "operation":"cut", "sheet_walls":"square",
        "cut_scope":{"context":{"component":"C0","occurrence":""},
            "targets":{"type":"explicit","included":included,"bodies":bodies}}})
}

fn root(body: BodyUid) -> (ComponentUid, String, BodyUid) {
    (ComponentUid::ROOT, String::new(), body)
}

#[test]
fn one_tool_cuts_the_picked_bodies_each_where_it_was_picked() {
    let mut d = design();
    let value = cut(
        d.tool,
        &[(d.plate, d.first.to_string(), d.plate_body), root(d.solid)],
    );
    let uid = d.doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(d.doc.status(uid), Some(&FeatureStatus::Ok));

    // The plate is machined at the picked occurrence only: its definition
    // and its other occurrence stay as they are.
    let machined = d
        .doc
        .machined_occurrences()
        .at(&[d.first])
        .expect("machined");
    assert_eq!(machined.component, d.plate);
    assert!(!is_cut(d.doc.body_shape(d.plate_body).unwrap()));
    let pieces = shown_bodies(&d.doc, &[d.first]);
    assert_eq!(pieces.len(), 1);
    assert!(is_cut(d.doc.body_shape(pieces[0]).unwrap()));
    assert_eq!(shown_bodies(&d.doc, &[d.second]), vec![d.plate_body]);
    // The picked solid of the root is cut; the one the tool reaches but
    // that is not picked keeps its geometry, as does the far one.
    assert!(is_cut(d.doc.body_shape(d.solid).unwrap()));
    assert!(!is_cut(d.doc.body_shape(d.other).unwrap()));
    assert!(!is_cut(d.doc.body_shape(d.far).unwrap()));
    assert!(d.doc.remarks(uid).is_empty());
    // The tool is consumed.
    assert!(d.doc.body_shape(d.tool).is_none());

    // Saved and opened again: the same cutter, bodies, walls and result.
    let saved = d.doc.to_json();
    let mut loaded = Document::from_json(&saved, kernel()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(loaded.to_json(), saved);
    let FeatureDef::Combine(c) = &loaded.feature(uid).unwrap().def else {
        panic!("a combine");
    };
    assert!(c.target.is_none());
    assert_eq!(c.tool_bodies().collect::<Vec<_>>(), vec![d.tool]);
    let scope = c.cut_scope.as_ref().unwrap();
    let picked: Vec<BodyUid> = scope.picked_bodies().iter().map(|b| b.body).collect();
    assert_eq!(picked, vec![d.plate_body, d.solid]);
    assert_eq!(
        c.sheet_walls,
        Some(mitcad_model::features::extrude::SheetWalls::Square)
    );
    assert!(is_cut(loaded.body_shape(d.solid).unwrap()));
    assert!(!is_cut(loaded.body_shape(d.other).unwrap()));
    assert_eq!(shown_bodies(&loaded, &[d.second]), vec![d.plate_body]);

    // Undone, everything is as it was.
    d.doc.undo();
    assert!(d.doc.machined_occurrences().is_empty());
    assert!(!is_cut(d.doc.body_shape(d.solid).unwrap()));
    assert!(d.doc.body_shape(d.tool).is_some());
}

#[test]
fn the_picked_occurrence_of_a_shared_part_is_the_one_cut() {
    let mut d = design();
    let mut value = cut(d.tool, &[(d.plate, d.second.to_string(), d.plate_body)]);
    value["keep_tools"] = json!(true);
    let uid = d.doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(d.doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(d.doc.machined_occurrences().at(&[d.second]).is_some());
    assert!(d.doc.machined_occurrences().at(&[d.first]).is_none());
    assert_eq!(shown_bodies(&d.doc, &[d.first]), vec![d.plate_body]);
    // The kept tool is no target of its own cut.
    assert!(!is_cut(d.doc.body_shape(d.tool).unwrap()));
    assert!(!is_cut(d.doc.body_shape(d.solid).unwrap()));
}

#[test]
fn a_picked_body_the_tool_misses_is_said_and_left_as_it_is() {
    let mut d = design();
    let value = cut(d.tool, &[root(d.solid), root(d.far)]);
    let preview = d.doc.preview_add(&def(value.clone()), None).unwrap();
    assert_eq!(preview.status, FeatureStatus::Ok);
    assert!(
        preview
            .remarks
            .iter()
            .any(|(m, _)| m == PICKED_ONE_UNREACHED),
        "{:?}",
        preview.remarks
    );
    d.doc.clear_preview();
    let uid = d.doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(d.doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(is_cut(d.doc.body_shape(d.solid).unwrap()));
    assert!(!is_cut(d.doc.body_shape(d.far).unwrap()));
}

#[test]
fn a_failing_target_fails_the_cut_before_anything_changes() {
    let mut d = design();
    let history = d.doc.body_shape(d.solid).unwrap().history.clone();
    d.doc
        .kernel()
        .boolean_fail_targets
        .borrow_mut()
        .insert(history);
    let value = cut(
        d.tool,
        &[(d.plate, d.first.to_string(), d.plate_body), root(d.solid)],
    );
    // The preview names the failing target's occurrence and says why.
    let preview = d.doc.preview_add(&def(value.clone()), None).unwrap();
    assert!(
        matches!(preview.status, FeatureStatus::Failed(_)),
        "{:?}",
        preview.status
    );
    let targets = preview.cut_targets.expect("the targets' rows");
    assert!(!targets.can_commit);
    let row = targets
        .rows
        .iter()
        .find(|r| r.component == ComponentUid::ROOT)
        .expect("the root's row");
    assert!(!row.eligible);
    assert!(
        row.reason
            .as_deref()
            .is_some_and(|r| r.contains("target Boolean failed")),
        "{:?}",
        row.reason
    );
    d.doc.clear_preview();
    // Made all the same, it changes no target: the plate is not machined.
    if let Ok(added) = d.doc.add_feature(&def(value), None) {
        assert!(matches!(
            d.doc.status(added.uid),
            Some(FeatureStatus::Failed(_))
        ));
    }
    assert!(d.doc.machined_occurrences().is_empty());
    assert!(!is_cut(d.doc.body_shape(d.solid).unwrap()));
    assert!(d.doc.body_shape(d.tool).is_some());
}

#[test]
fn target_bodies_refused_in_words() {
    let mut d = design();
    // A tool among the targets.
    let both = cut(d.tool, &[root(d.solid), root(d.tool)]);
    let error = d.doc.add_feature(&def(both), None).unwrap_err();
    assert!(error.to_string().contains(TARGET_IS_TOOL), "{error}");
    // A body named twice.
    let twice = cut(d.tool, &[root(d.solid), root(d.solid)]);
    let error = d.doc.add_feature(&def(twice), None).unwrap_err();
    assert!(error.to_string().contains(PICKED_TWICE), "{error}");
    // A body whose occurrence the scope does not include.
    let mut outside = cut(d.tool, &[root(d.solid)]);
    outside["cut_scope"]["targets"]["bodies"]
        .as_array_mut()
        .unwrap()
        .push(
            json!({"component": d.plate, "occurrence": d.first.to_string(),
            "body": d.plate_body}),
        );
    let error = d.doc.add_feature(&def(outside), None).unwrap_err();
    assert!(error.to_string().contains(PICKED_NOT_INCLUDED), "{error}");
    // A body that is not where it was picked: the cut fails, in words,
    // naming the target's occurrence first (mitcad#3486: Combine's Target
    // Bodies show no rows that would say which).
    let gone = cut(d.tool, &[(d.plate, d.first.to_string(), d.solid)]);
    let preview = d.doc.preview_add(&def(gone), None).unwrap();
    match &preview.status {
        FeatureStatus::Failed(error) => {
            assert!(error.message.contains(PICKED_GONE), "{error:?}");
            assert!(
                error
                    .message
                    .contains(&format!("Root / Plate:1: {PICKED_GONE}")),
                "{error:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    d.doc.clear_preview();
    assert!(!is_cut(d.doc.body_shape(d.solid).unwrap()));
}
