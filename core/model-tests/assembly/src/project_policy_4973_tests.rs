// SPDX-License-Identifier: MIT
//! A project's design policy in an open design (mitcad#4973): soft, only
//! the template of new designs; enforced, the root held within the allowed
//! presets on every route (a loosening `set_policy` refused with the reason
//! and nothing changed, a stricter one and a component's own change
//! accepted); a design that does not match left as it is and accepting
//! only changes toward the policy; own presets, stored in the project by
//! value and the user's own, applied by name, renamed and deleted.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::expr::LengthUnit;
use mitcad_model::ids::ComponentUid;
use mitcad_model::policy::{DesignPreset, Policy};
use mitcad_model::project_policy::{
    OwnPreset, ProjectPolicy, StartPreset, check_preset_name, set_own_presets, start_preset,
};
use mitcad_model::testing::MockKernel;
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

fn design(preset: DesignPreset) -> Document<MockKernel> {
    Document::new_design_from_preset(MockKernel::default(), LengthUnit::Millimetre, preset)
}

/// A sheet-metal-like own preset: sketches and features, no components,
/// and no links in either direction (none of the built-in presets).
fn sealed() -> Policy {
    Policy {
        components: false,
        attach_to_others: false,
        attachments_from_others: false,
        first_sketch_attaches: false,
        first_sketch_attachments_from_others: false,
        reference_others: false,
        references_from_others: false,
        ..Policy::GENERAL
    }
}

#[test]
fn a_soft_policy_is_only_the_template_of_new_designs() {
    let mut doc = design(DesignPreset::Assembly);
    let answer = command(
        &mut doc,
        json!({"cmd": "set_project_policy", "policy": {"default": "assembly"}}),
    );
    assert_eq!(answer["policy"]["enforced"], false);
    assert_eq!(answer["policy"]["summary"], "Assembly (soft)");
    assert_eq!(answer["preset"], "assembly");
    assert_eq!(answer["fits"], true);
    // Not an undo step, nothing in the design changed.
    assert_eq!(doc.undo_depth(), 0);
    assert!(!doc.is_modified());
    // Its policies are changed freely.
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "hybrid"}),
    );
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::GENERAL);
    assert!(doc.fits_project_policy());
}

#[test]
fn an_enforced_policy_refuses_a_loosened_root_with_the_reason() {
    let mut doc = design(DesignPreset::Assembly);
    command(
        &mut doc,
        json!({"cmd": "set_project_policy", "policy": {
            "default": "assembly", "enforced": true, "allowed": ["assembly", "part"]}}),
    );
    assert_eq!(
        query(&doc, json!({"query": "project_policy"}))["policy"]["summary"],
        "Assembly, enforced: Assembly or Component"
    );
    let depth = doc.undo_depth();
    let refusal = rejected(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "hybrid"}),
    );
    assert!(
        refusal.contains(
            "The project's design policy allows only designs of the Assembly or Component presets"
        ),
        "{refusal}"
    );
    assert!(refusal.contains("sketches in the root"), "{refusal}");
    assert!(!refusal.contains("C0"), "no ids: {refusal}");
    // The design is unchanged.
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::ASSEMBLY);
    assert_eq!(doc.undo_depth(), depth);
    // One setting loosened is refused too, naming it.
    let refusal = rejected(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "policy": {"sketches": true}}),
    );
    assert!(refusal.contains("sketches in the root"), "{refusal}");
    // The dialog sees it before OK: the policy query of the root.
    let report = query(
        &doc,
        json!({"query": "policy", "component": "C0", "preset": "hybrid"}),
    );
    assert!(report["project_policy"]["refusal"].is_string(), "{report}");
    assert_eq!(report["project_policy"]["enforced"], true);
    let presets = report["presets"].as_array().unwrap();
    let allowed = |name: &str| {
        presets.iter().find(|p| p["preset"] == name).unwrap()["project_allowed"].clone()
    };
    assert_eq!(allowed("hybrid"), false);
    assert_eq!(allowed("part"), true);
    assert_eq!(allowed("assembly"), true);

    // A stricter root is accepted.
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "policy": {"reference_others": false}}),
    );
    assert!(!doc.policy(ComponentUid::ROOT).reference_others);
    // Another allowed preset too.
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "part"}),
    );
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::PART);
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "assembly"}),
    );

    // A component inside keeps a policy of its own: loosening it is
    // accepted.
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    );
    let component = made["component"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": component, "preset": "part"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": component, "preset": "hybrid"}),
    );
    assert_eq!(
        query(&doc, json!({"query": "policy", "component": component}))["policy"]["preset"],
        "hybrid"
    );
    // No project policy shown for a component.
    assert!(
        query(&doc, json!({"query": "policy", "component": component}))
            .get("project_policy")
            .is_none()
    );

    // Outside the project (the policy taken away) nothing is held.
    command(
        &mut doc,
        json!({"cmd": "set_project_policy", "policy": null}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "hybrid"}),
    );
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::GENERAL);
}

#[test]
fn a_design_that_does_not_match_is_left_as_it_is_and_accepts_only_changes_toward_it() {
    // A Hybrid design in a project that allows Component designs only.
    let mut doc = design(DesignPreset::Hybrid);
    let answer = command(
        &mut doc,
        json!({"cmd": "set_project_policy", "policy": {
            "default": "part", "enforced": true}}),
    );
    assert_eq!(answer["fits"], false);
    assert_eq!(answer["preset"], "hybrid");
    assert_eq!(answer["policy"]["allowed"], json!(["part"]));
    // Nothing rewritten.
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::GENERAL);
    assert_eq!(doc.undo_depth(), 0);
    // A change toward the policy is accepted: the root takes no components.
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "policy": {"components": false}}),
    );
    assert!(!doc.policy(ComponentUid::ROOT).components);
    assert!(!doc.fits_project_policy());
    // Back again is refused, saying why.
    let refusal = rejected(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "policy": {"components": true}}),
    );
    assert!(refusal.contains("components in the root"), "{refusal}");
    assert!(
        refusal.contains("does not match the policy yet"),
        "{refusal}"
    );
    assert!(!doc.policy(ComponentUid::ROOT).components);
    // A swap that is no nearer is refused too.
    let refusal = rejected(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0",
               "policy": {"components": true, "reference_others": false}}),
    );
    assert!(refusal.contains("components in the root"), "{refusal}");
    // Brought to the allowed preset by its user: it matches from then on.
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "part"}),
    );
    assert!(doc.fits_project_policy());
    assert_eq!(
        query(&doc, json!({"query": "project_policy"}))["fits"],
        true
    );
    // Undo takes the design back as it was.
    assert!(doc.undo().is_some());
}

#[test]
fn a_project_policy_needs_its_default_among_the_allowed_presets() {
    let error = ProjectPolicy::from_json(&json!({
        "default": "hybrid", "enforced": true, "allowed": ["part"]}))
    .unwrap_err();
    assert!(
        error.contains("must be one of the allowed presets"),
        "{error}"
    );
    let error = ProjectPolicy::from_json(&json!({"default": "No such preset"})).unwrap_err();
    assert!(error.contains("No such preset"), "{error}");
    // Soft keeps no list; own presets nothing names are not kept.
    let policy = ProjectPolicy::from_json(&json!({
        "default": "defaults", "allowed": ["part"],
        "presets": [{"name": "Unused", "policy": {"components": false}}]}))
    .unwrap();
    assert_eq!(policy.default, "hybrid");
    assert!(policy.allowed.is_empty());
    assert!(policy.presets.is_empty());
    // A built-in preset's name is not an own preset's.
    assert!(check_preset_name("Component").is_err());
    assert!(check_preset_name("hybrid").is_err());
    assert!(check_preset_name("  ").is_err());
    assert_eq!(check_preset_name(" Sheet parts ").unwrap(), "Sheet parts");
}

#[test]
fn a_project_stores_its_own_preset_by_value_and_works_without_the_user_having_it() {
    // The preset is only in the project's policy, not among the user's.
    let policy = json!({"default": "Sealed parts", "enforced": true,
        "presets": [{"name": "Sealed parts", "policy": sealed()}]});
    let project = ProjectPolicy::from_json(&policy).unwrap();
    assert_eq!(project.allowed, vec!["Sealed parts".to_owned()]);
    assert_eq!(project.default_start(), StartPreset::Own(sealed()));
    assert_eq!(
        start_preset("Sealed parts", Some(&project)),
        Some(StartPreset::Own(sealed()))
    );
    // A new design of it: the root alone with its settings.
    let mut doc = Document::new_design_for(
        MockKernel::default(),
        LengthUnit::Millimetre,
        project.default_start(),
        &Default::default(),
    );
    assert_eq!(doc.policy(ComponentUid::ROOT), sealed());
    assert!(doc.assembly().components.is_empty());
    assert_eq!(doc.active_component(), ComponentUid::ROOT);
    assert!(!doc.is_modified());
    let answer = command(
        &mut doc,
        json!({"cmd": "set_project_policy", "policy": policy}),
    );
    assert_eq!(answer["preset"], "Sealed parts");
    assert_eq!(answer["preset_label"], "Sealed parts");
    assert_eq!(answer["fits"], true);
    let report = query(&doc, json!({"query": "policy", "component": "C0"}));
    assert_eq!(report["policy"]["own_preset"], "Sealed parts");
    assert_eq!(report["policy"]["preset"], Value::Null);
    // Loosened to Component: refused, naming the settings it would allow.
    let refusal = rejected(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "part"}),
    );
    assert!(refusal.contains("Sealed parts preset"), "{refusal}");
    assert!(
        refusal.contains("references from other components to the root"),
        "{refusal}"
    );
    // Applied by its name after a stricter change.
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "policy": {"features": false}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "Sealed parts"}),
    );
    assert_eq!(doc.policy(ComponentUid::ROOT), sealed());
}

#[test]
fn own_presets_of_the_user_are_applied_renamed_and_deleted() {
    // The one test of this crate that sets the user's own presets.
    let preset = |name: &str| OwnPreset {
        name: name.to_owned(),
        policy: Policy {
            reference_others: false,
            references_from_others: false,
            ..Policy::ASSEMBLY
        },
    };
    set_own_presets(vec![preset("Closed assembly")]);
    let mut doc = design(DesignPreset::Hybrid);
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Frame"}),
    );
    let component = made["component"].as_str().unwrap().to_owned();
    let answer = command(
        &mut doc,
        json!({"cmd": "set_policy", "component": component, "preset": "closed assembly"}),
    );
    assert_eq!(answer["policy"]["own_preset"], "Closed assembly");
    assert_eq!(answer["policy"]["reference_others"], false);
    assert_eq!(answer["policy"]["components"], true);
    // The policy query lists it as the user's own.
    let report = query(&doc, json!({"query": "policy", "component": component}));
    let own = report["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["preset"] == "Closed assembly")
        .cloned()
        .unwrap();
    assert_eq!(own["own"], true);
    // A new design of it outside a project.
    assert_eq!(
        start_preset("Closed assembly", None),
        Some(StartPreset::Own(preset("x").policy))
    );
    // A project's policy may name it: stored by value.
    let project = ProjectPolicy::from_json(&json!({"default": "Closed assembly"})).unwrap();
    assert_eq!(project.presets, vec![preset("Closed assembly")]);

    // Renamed: the new name is known, the old one no more.
    set_own_presets(vec![preset("Sealed assembly")]);
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": component, "preset": "hybrid"}),
    );
    let refusal = rejected(
        &mut doc,
        json!({"cmd": "set_policy", "component": component, "preset": "Closed assembly"}),
    );
    assert!(refusal.contains("unknown preset"), "{refusal}");
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": component, "preset": "Sealed assembly"}),
    );
    // The project that stored it by value still has it.
    assert_eq!(
        project.policy_of("Closed assembly"),
        Some(preset("x").policy)
    );

    // Deleted: unknown, and the design keeps its settings.
    set_own_presets(Vec::new());
    assert!(start_preset("Sealed assembly", None).is_none());
    let report = query(&doc, json!({"query": "policy", "component": component}));
    assert_eq!(report["policy"]["own_preset"], Value::Null);
    assert_eq!(report["policy"]["reference_others"], false, "{report}");
    assert_eq!(report["policy"]["sketches"], false, "{report}");
}
