// SPDX-License-Identifier: MIT
//! Design presets at creation and after (mitcad#3547): a new Component
//! design is the root alone, active, with the Component policy, its first
//! sketch, feature and body the root's own and no component taken; a design
//! of the earlier Component layout keeps its active owner, contents and
//! policies; the preset a design is, live (`design_preset`, the `components`
//! query's `design_preset`) and from a closed file
//! (`file::design_preset_of_text`); and the `policy` query's `presets`,
//! what each preset would conflict with, for the Browser Root's preset icon.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::expr::LengthUnit;
use mitcad_model::features::SketchPlane;
use mitcad_model::file::design_preset_of_text;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::policy::{DesignPreset, Policy};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string()).unwrap_err().to_string()
}

/// A 10 x 10 x 5 block in the active component: its sketch's and its
/// extrude's owners and its body.
fn block(doc: &mut Document<MockKernel>) -> (ComponentUid, ComponentUid, BodyUid) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let feature = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let owner = |uid: FeatureUid| doc.features().find(|f| f.uid == uid).unwrap().component;
    (owner(sketch), owner(feature), BodyUid::new(feature, 0))
}

/// The `policy` query's `presets` entry of `preset` for `component`: the
/// conflicting settings with their counts.
fn conflicts(doc: &Document<MockKernel>, component: &str, preset: &str) -> Vec<(String, u64)> {
    let report = query(doc, json!({"query": "policy", "component": component}));
    let entry = report["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["preset"] == preset)
        .unwrap()
        .clone();
    entry["conflicts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["setting"].as_str().unwrap().to_owned(),
                c["count"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_new_component_design_is_the_root_alone_with_the_component_policy() {
    let mut doc = Document::new_design_from_preset(
        MockKernel::default(),
        LengthUnit::Inch,
        DesignPreset::Component,
    );
    assert!(!doc.is_modified());
    assert_eq!(doc.undo_depth(), 0);
    assert_eq!(doc.active_component(), ComponentUid::ROOT);
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::PART);
    assert!(doc.assembly().components.is_empty());
    assert!(doc.assembly().occurrences.is_empty());
    assert_eq!(doc.design_preset(), Some(DesignPreset::Component));
    let components = query(&doc, json!({"query": "components"}));
    assert_eq!(components["design_preset"], "part");
    assert_eq!(components["active"], "C0");
    assert_eq!(components["occurrences"], json!([]));
    // The default units given, as for any new design.
    assert_eq!(
        query(&doc, json!({"query": "document"}))["units"]["length"],
        "in"
    );
    // Still empty for an import: it takes a file as it is, unwrapped.
    assert!(!doc.has_content());
    assert!(!doc.import_wraps_by_default("part.step"));

    // The first sketch, feature and body are the root's own.
    let (sketch_owner, feature_owner, body) = block(&mut doc);
    assert_eq!(sketch_owner, ComponentUid::ROOT);
    assert_eq!(feature_owner, ComponentUid::ROOT);
    assert!(
        doc.component_bodies(ComponentUid::ROOT).contains(&body),
        "{:?}",
        doc.component_bodies(ComponentUid::ROOT)
    );
    // The root's policy takes no components: a new one is refused, and
    // nothing changes.
    let depth = doc.undo_depth();
    let refusal = rejected(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    );
    assert!(refusal.contains("does not allow components"), "{refusal}");
    assert_eq!(doc.undo_depth(), depth);
    assert!(doc.assembly().components.is_empty());
    // Still the Component preset with its geometry in the root.
    assert_eq!(doc.design_preset(), Some(DesignPreset::Component));

    // Saved and opened again: the same root, policy and owner, in inches.
    let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(opened.active_component(), ComponentUid::ROOT);
    assert_eq!(opened.policy(ComponentUid::ROOT), Policy::PART);
    assert!(opened.assembly().components.is_empty());
    assert!(opened.features().all(|f| f.component.is_root()));
    assert_eq!(opened.design_preset(), Some(DesignPreset::Component));
    assert_eq!(
        query(&opened, json!({"query": "document"}))["units"]["length"],
        "in"
    );
    assert_eq!(
        design_preset_of_text(&doc.to_json()),
        Ok(Some(DesignPreset::Component))
    );
}

#[test]
fn the_file_of_a_new_component_design_is_the_projects_one() {
    // The projects' new_design writes what the document starts as.
    let text = mitcad_model::file::empty_design_from_preset(
        LengthUnit::Millimetre,
        DesignPreset::Component,
    );
    let opened = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(opened.active_component(), ComponentUid::ROOT);
    assert_eq!(opened.policy(ComponentUid::ROOT), Policy::PART);
    assert!(opened.assembly().is_empty());
    assert_eq!(
        design_preset_of_text(&text),
        Ok(Some(DesignPreset::Component))
    );
}

#[test]
fn hybrid_and_assembly_start_as_before() {
    let hybrid = Document::new_design_from_preset(
        MockKernel::default(),
        LengthUnit::Millimetre,
        DesignPreset::Hybrid,
    );
    assert_eq!(hybrid.active_component(), ComponentUid(1));
    assert_eq!(hybrid.assembly().components.len(), 1);
    assert_eq!(hybrid.assembly().occurrences.len(), 1);
    assert_eq!(hybrid.design_preset(), Some(DesignPreset::Hybrid));
    assert!(!hybrid.has_content());
    let assembly = Document::new_design_from_preset(
        MockKernel::default(),
        LengthUnit::Millimetre,
        DesignPreset::Assembly,
    );
    assert_eq!(assembly.active_component(), ComponentUid::ROOT);
    assert_eq!(assembly.policy(ComponentUid::ROOT), Policy::ASSEMBLY);
    assert!(assembly.assembly().is_empty());
    assert_eq!(assembly.design_preset(), Some(DesignPreset::Assembly));
    // A design made without a preset is a Hybrid one, as before.
    let plain = Document::new_design(MockKernel::default());
    assert_eq!(plain.design_preset(), Some(DesignPreset::Hybrid));
    assert_eq!(plain.to_json(), hybrid.to_json());
}

/// A design of the Component layout before mitcad#3547: a Hybrid root and
/// Component1, active, with the Component policy, holding a block.
fn legacy_component_design() -> String {
    let mut doc = Document::new_design(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "Component1", "preset": "part"}),
    );
    block(&mut doc);
    doc.to_json()
}

#[test]
fn a_design_of_the_earlier_component_layout_opens_as_saved() {
    let text = legacy_component_design();
    let opened = Document::from_json(&text, MockKernel::default()).unwrap();
    // Its active owner, contents and policies as saved.
    assert_eq!(opened.active_component(), ComponentUid(1));
    assert_eq!(opened.policy(ComponentUid::ROOT), Policy::GENERAL);
    assert_eq!(opened.policy(ComponentUid(1)), Policy::PART);
    assert_eq!(opened.assembly().components.len(), 1);
    assert_eq!(opened.assembly().occurrences.len(), 1);
    assert!(opened.features().all(|f| f.component == ComponentUid(1)));
    assert_eq!(opened.to_json(), text);
    // Recognised as a Component design, live and from its file.
    assert_eq!(opened.design_preset(), Some(DesignPreset::Component));
    assert_eq!(
        query(&opened, json!({"query": "components"}))["design_preset"],
        "part"
    );
    assert_eq!(
        design_preset_of_text(&text),
        Ok(Some(DesignPreset::Component))
    );
}

#[test]
fn closed_designs_are_recognised_from_their_files() {
    let mut hybrid = Document::new_design(MockKernel::default());
    assert_eq!(
        design_preset_of_text(&hybrid.to_json()),
        Ok(Some(DesignPreset::Hybrid))
    );
    // A Hybrid design with components of its own stays Hybrid.
    hybrid
        .create_component(Some("Second"), Transform::IDENTITY, false)
        .unwrap();
    assert_eq!(
        design_preset_of_text(&hybrid.to_json()),
        Ok(Some(DesignPreset::Hybrid))
    );
    let assembly = Document::new_design_from_preset(
        MockKernel::default(),
        LengthUnit::Millimetre,
        DesignPreset::Assembly,
    );
    assert_eq!(
        design_preset_of_text(&assembly.to_json()),
        Ok(Some(DesignPreset::Assembly))
    );
    // A root of its own settings: custom.
    let mut custom = Document::new_design(MockKernel::default());
    command(
        &mut custom,
        json!({"cmd": "set_policy", "component": "C0", "policy": {"reference_others": false}}),
    );
    assert_eq!(custom.design_preset(), None);
    assert_eq!(design_preset_of_text(&custom.to_json()), Ok(None));
    assert_eq!(
        query(&custom, json!({"query": "components"}))["design_preset"],
        Value::Null
    );
    // A Component root that holds a component: custom too.
    let mut crowded = Document::new_design_from_preset(
        MockKernel::default(),
        LengthUnit::Millimetre,
        DesignPreset::Component,
    );
    crowded
        .create_component(Some("Inside"), Transform::IDENTITY, false)
        .unwrap();
    assert_eq!(crowded.design_preset(), None);
    assert_eq!(design_preset_of_text(&crowded.to_json()), Ok(None));
    // A file before components (the root alone, its defaults): Hybrid.
    let older = r#"{"format": "mitcad", "version": 2, "units": {"length": "mm", "angle": "deg"},
                    "parameters": [], "features": []}"#;
    assert_eq!(design_preset_of_text(older), Ok(Some(DesignPreset::Hybrid)));
    // Not a design file, or no JSON: an error, not a preset.
    assert!(design_preset_of_text(r#"{"format": "other"}"#).is_err());
    assert!(design_preset_of_text("not json").is_err());
    assert!(design_preset_of_text(r#"{"format": "mitcad", "components": 3}"#).is_err());
    assert!(
        mitcad_model::file::design_preset_of_file(std::path::Path::new("no/such/design.mitcad"))
            .is_err()
    );
}

#[test]
fn a_hybrid_root_with_its_own_geometry_switches_to_component_in_one_step() {
    // The root alone with a block of its own (a Hybrid root, no component).
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc);
    assert_eq!(doc.design_preset(), Some(DesignPreset::Hybrid));
    // Component fits it as it is; Assembly would block its sketch and
    // feature.
    assert_eq!(conflicts(&doc, "C0", "part"), vec![]);
    assert_eq!(conflicts(&doc, "C0", "hybrid"), vec![]);
    assert_eq!(
        conflicts(&doc, "C0", "assembly"),
        vec![("sketches".to_owned(), 1), ("features".to_owned(), 1)]
    );
    let depth = doc.undo_depth();
    let before = doc.to_json();
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "part"}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.design_preset(), Some(DesignPreset::Component));
    assert_eq!(
        query(&doc, json!({"query": "components"}))["design_preset"],
        "part"
    );
    // One undo step back to Hybrid, the design as it was.
    doc.undo().unwrap();
    assert_eq!(doc.design_preset(), Some(DesignPreset::Hybrid));
    assert_eq!(doc.to_json(), before);
    doc.redo().unwrap();
    assert_eq!(doc.design_preset(), Some(DesignPreset::Component));
}

#[test]
fn a_hybrid_design_with_components_does_not_fit_component() {
    let mut doc = Document::new_design(MockKernel::default());
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Second"), Transform::IDENTITY, false)
        .unwrap();
    // Two components placed directly in the root: Component conflicts with
    // both, its structure as it is.
    assert_eq!(
        conflicts(&doc, "C0", "part"),
        vec![("components".to_owned(), 2)]
    );
    assert_eq!(conflicts(&doc, "C0", "assembly"), vec![]);
    assert_eq!(doc.assembly().occurrences.len(), 2);
    assert_eq!(doc.design_preset(), Some(DesignPreset::Hybrid));
}
