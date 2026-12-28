// SPDX-License-Identifier: MIT
//! A Combine Cut across the components of an assembly (mitcad#3176) with
//! the mock kernel: one tool body of the root cuts the occurrences its
//! scope selects, each where it is: a component placed once in its
//! definition, one placed twice at the selected occurrence only (machined
//! in this assembly, mitcad#2131); an occurrence left out and the other
//! occurrence of the shared part keep their geometry, the tool is consumed,
//! and the scope and the walls chosen for sheet metal come back after
//! saving and opening again. With walls square to the sheet, a target whose
//! sheet an earlier join took away is named on its row of the Affected
//! components and said in the preview's warning before the cut is made.
//! The geometry of the square walls is `cli.combine_sheet_assembly_cut`'s
//! (the OCCT kernel).

use serde_json::{Value, json};

use mitcad_model::features::combine::{NO_TARGET, SCOPE_AND_TARGET, SCOPE_CUT_ONLY};
use mitcad_model::features::extrude_scope::TargetScope;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::{Document, FeatureStatus, Transform};
use mitcad_model_api::DocumentApi;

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

/// The tool: a box of the root over x and y in [3, 17], 10 high.
fn tool(doc: &mut Document<MockKernel>) -> BodyUid {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let uid = doc
        .add_feature(
            &def(json!({"type":"box", "plane":"xy", "corner":[3, 3],
                "length":14, "width":14, "height":10, "operation":"new_body"})),
            None,
        )
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// A Combine Cut of the root by `tool` across the occurrences `included`.
fn combine(tool: BodyUid, included: &[(ComponentUid, OccurrenceUid)], walls: &str) -> Value {
    let included: Vec<Value> = included
        .iter()
        .map(|(c, o)| json!({"component": c, "occurrence": o.to_string()}))
        .collect();
    json!({"type":"combine", "tools":[tool], "operation":"cut",
        "cut_scope":{"context":{"component":"C0","occurrence":""},
            "targets":{"type":"explicit","included":included}},
        "sheet_walls": walls})
}

fn shown_bodies(doc: &Document<MockKernel>, path: &[OccurrenceUid]) -> Vec<BodyUid> {
    doc.instances()
        .into_iter()
        .filter(|i| i.path == path)
        .map(|i| i.body)
        .collect()
}

#[test]
fn one_tool_cuts_the_selected_occurrences_each_where_it_is() {
    let mut doc = Document::new(kernel());
    // A plate placed twice: the tool reaches the first occurrence.
    let (plate, first) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let plate_body = block(&mut doc, 0.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .copy_occurrence(first, Some(Transform::translation([100.0, 0.0, 0.0])))
        .unwrap();
    // A bracket placed once, beside it.
    let (bracket, bracket_at) = doc
        .create_component(
            Some("Bracket"),
            Transform::translation([12.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let bracket_body = block(&mut doc, 0.0);
    // A spare part the tool reaches too, which the scope leaves out.
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(
        Some("Spare"),
        Transform::translation([0.0, 12.0, 0.0]),
        true,
    )
    .unwrap();
    let spare_body = block(&mut doc, 0.0);
    let tool = tool(&mut doc);

    let value = combine(tool, &[(plate, first), (bracket, bracket_at)], "cutter");
    let uid = doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));

    // The plate's first occurrence is machined there only: its definition
    // and its second occurrence stay as they are.
    let machined = doc.machined_occurrences().at(&[first]).expect("machined");
    assert_eq!(machined.component, plate);
    assert_eq!(machined.cuts, vec![uid]);
    assert!(!is_cut(doc.body_shape(plate_body).unwrap()));
    let pieces = shown_bodies(&doc, &[first]);
    assert_eq!(pieces.len(), 1);
    assert_eq!(pieces[0].feature, uid, "a piece is the combine's");
    assert!(is_cut(doc.body_shape(pieces[0]).unwrap()));
    assert_eq!(shown_bodies(&doc, &[second]), vec![plate_body]);
    assert!(doc.machined_occurrences().at(&[second]).is_none());
    // The bracket, placed once, is cut in its definition.
    assert!(is_cut(doc.body_shape(bracket_body).unwrap()));
    assert_eq!(doc.body_component(bracket_body), Some(bracket));
    // The spare part the scope leaves out keeps its geometry.
    assert!(!is_cut(doc.body_shape(spare_body).unwrap()));
    // The tool is consumed; it is no target of its own cut.
    assert!(doc.body_shape(tool).is_none());

    // Saved and opened again: the same scope, walls and result.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, kernel()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(loaded.to_json(), saved);
    let FeatureDef::Combine(c) = &loaded.feature(uid).unwrap().def else {
        panic!("a combine");
    };
    assert!(c.target.is_none());
    let TargetScope::Explicit { included, .. } = &c.cut_scope.as_ref().unwrap().targets else {
        panic!("an explicit scope");
    };
    assert_eq!(included.len(), 2);
    assert_eq!(
        c.sheet_walls,
        Some(mitcad_model::features::extrude::SheetWalls::Cutter)
    );
    assert!(is_cut(loaded.body_shape(bracket_body).unwrap()));
    assert!(!is_cut(loaded.body_shape(spare_body).unwrap()));
    assert_eq!(shown_bodies(&loaded, &[second]), vec![plate_body]);

    // Undone, every occurrence is its definition again.
    doc.undo();
    assert!(doc.machined_occurrences().is_empty());
    assert!(!is_cut(doc.body_shape(bracket_body).unwrap()));
    assert!(doc.body_shape(tool).is_some());
}

#[test]
fn a_scope_is_for_a_cut_without_a_target_body() {
    let mut doc = Document::new(kernel());
    let (plate, first) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let plate_body = block(&mut doc, 0.0);
    let tool = tool(&mut doc);
    let mut join = combine(tool, &[(plate, first)], "square");
    join["operation"] = json!("join");
    join.as_object_mut().unwrap().remove("sheet_walls");
    let error = doc.add_feature(&def(join), None).unwrap_err();
    assert!(error.to_string().contains(SCOPE_CUT_ONLY), "{error}");
    let mut both = combine(tool, &[(plate, first)], "square");
    both["target"] = json!(plate_body);
    let error = doc.add_feature(&def(both), None).unwrap_err();
    assert!(error.to_string().contains(SCOPE_AND_TARGET), "{error}");
    let mut neither = combine(tool, &[(plate, first)], "square");
    neither.as_object_mut().unwrap().remove("cut_scope");
    let error = doc.add_feature(&def(neither), None).unwrap_err();
    assert!(error.to_string().contains(NO_TARGET), "{error}");
}

fn rules() -> Value {
    json!({"type":"sheet_rules","thickness":1,"bend_radius":2,
        "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":3},
        "corner_relief":{"type":"rectangular","width":1,"depth":3}})
}

/// A sheet face of `width` × `height` at (`x`, 0) in the active component.
fn sheet(
    doc: &mut Document<MockKernel>,
    rules: FeatureUid,
    x: f64,
    width: f64,
    height: f64,
) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(width), &num(height))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(
            &def(json!({"type":"sheet_face","rules":rules,
                "profiles":[{"sketch":sketch,"region":region}]})),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    BodyUid::new(uid, 0)
}

fn sheet_status(doc: &Document<MockKernel>, body: BodyUid) -> Value {
    let state: Value = serde_json::from_str(
        &doc.query(&json!({"query":"sheet_state","body":body}).to_string())
            .unwrap(),
    )
    .unwrap();
    state["status"].clone()
}

#[test]
fn a_fused_weldment_is_named_before_the_square_cut_is_made() {
    let mut doc = Document::new(kernel());
    let rules = doc.add_feature(&def(rules()), None).unwrap().uid;
    // A weldment of two sheets fused into one body: its sheet regions and
    // thickness are gone.
    let (weldment, at) = doc
        .create_component(Some("Weldment"), Transform::IDENTITY, true)
        .unwrap();
    let base = sheet(&mut doc, rules, 0.0, 20.0, 20.0);
    let web = sheet(&mut doc, rules, 15.0, 10.0, 30.0);
    let fused = doc
        .add_feature(
            &def(json!({"type":"combine","target":base,"tools":[web],"operation":"join"})),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(doc.status(fused), Some(&FeatureStatus::Ok));
    assert_eq!(sheet_status(&doc, base), json!("invalid"));
    let tool = tool(&mut doc);

    let value = combine(tool, &[(weldment, at)], "square");
    let preview = doc.preview_add(&def(value.clone()), None).unwrap();
    assert_eq!(preview.status, FeatureStatus::Ok);
    assert!(
        preview
            .warnings
            .iter()
            .any(|w| w.contains("no longer sheet metal") && w.contains("tool's own walls")),
        "{:?}",
        preview.warnings
    );
    let targets = preview.cut_targets.expect("its Affected components");
    let row = targets
        .rows
        .iter()
        .find(|r| r.component == weldment)
        .expect("the weldment's row");
    assert!(row.checked);
    assert!(
        row.walls
            .as_deref()
            .is_some_and(|w| w.starts_with("No longer sheet metal")),
        "{:?}",
        row.walls
    );
    doc.clear_preview();

    // Made all the same: the tool's own walls are cut there.
    let uid = doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(
        doc.warnings(uid)
            .iter()
            .any(|w| w.contains("no longer sheet metal"))
    );
    assert!(is_cut(doc.body_shape(base).unwrap()));
}
