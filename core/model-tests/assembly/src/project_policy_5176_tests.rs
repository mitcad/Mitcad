// SPDX-License-Identifier: MIT
//! Undo and redo under a project's enforced design policy, and
//! `create_component` with the presets the project stores (mitcad#5176,
//! next to mitcad#4973's `project_policy_4973_tests`): a step that would
//! loosen an enforced root is refused with the reason and nothing changes;
//! steps toward the policy, steps that do not touch the root's policy, and
//! a design that did not match from the start going back to how it was are
//! taken; outside a project and under a soft policy nothing changes.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::expr::LengthUnit;
use mitcad_model::ids::ComponentUid;
use mitcad_model::policy::{DesignPreset, Policy};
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

fn root_preset(doc: &mut Document<MockKernel>, preset: &str) {
    command(
        doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": preset}),
    );
}

fn enforce(doc: &mut Document<MockKernel>, policy: Value) {
    command(doc, json!({"cmd": "set_project_policy", "policy": policy}));
}

fn assembly_or_component() -> Value {
    json!({"default": "assembly", "enforced": true, "allowed": ["assembly", "part"]})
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
fn an_undo_that_would_loosen_an_enforced_root_is_refused_with_the_reason() {
    // The design was Hybrid once and brought to Assembly before its project
    // enforced the policy: its undo steps reach the looser root.
    let mut doc = design(DesignPreset::Assembly);
    root_preset(&mut doc, "hybrid");
    root_preset(&mut doc, "assembly");
    enforce(&mut doc, assembly_or_component());
    assert!(doc.fits_project_policy());
    let (undo, redo) = (doc.undo_depth(), doc.redo_label().map(str::to_owned));

    let refusal = rejected(&mut doc, json!({"cmd": "undo"}));
    assert!(
        refusal.contains(
            "The project's design policy allows only designs of the Assembly or Component \
             presets: undoing this step would allow sketches in the root"
        ),
        "{refusal}"
    );
    assert!(!refusal.contains("C0"), "no ids: {refusal}");
    assert!(!refusal.contains("does not match"), "{refusal}");
    // The design and both stacks stay as they are.
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::ASSEMBLY);
    assert_eq!(doc.undo_depth(), undo);
    assert_eq!(doc.redo_label().map(str::to_owned), redo);
    assert!(doc.undo_label().is_some());
    assert!(doc.undo().is_none());
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::ASSEMBLY);

    // Outside the project the same undo is taken.
    enforce(&mut doc, Value::Null);
    assert!(doc.undo().is_some());
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::GENERAL);
}

#[test]
fn a_redo_that_would_loosen_an_enforced_root_is_refused_with_the_reason() {
    // Hybrid, undone back to Assembly, before the project enforced it.
    let mut doc = design(DesignPreset::Assembly);
    root_preset(&mut doc, "hybrid");
    assert!(doc.undo().is_some());
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::ASSEMBLY);
    enforce(&mut doc, json!({"default": "assembly", "enforced": true}));
    let (undo, redo) = (doc.undo_depth(), doc.redo_label().map(str::to_owned));
    assert!(redo.is_some());

    let refusal = rejected(&mut doc, json!({"cmd": "redo"}));
    assert!(
        refusal.contains(
            "The project's design policy allows only designs of the Assembly preset: redoing \
             this step would allow sketches in the root"
        ),
        "{refusal}"
    );
    assert!(
        refusal.contains("which the Assembly preset does not."),
        "{refusal}"
    );
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::ASSEMBLY);
    assert_eq!(doc.undo_depth(), undo);
    assert_eq!(doc.redo_label().map(str::to_owned), redo);

    // A soft policy holds nothing: the redo is taken.
    enforce(&mut doc, json!({"default": "assembly"}));
    assert!(doc.redo().is_some());
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::GENERAL);
}

#[test]
fn steps_toward_the_policy_and_steps_that_leave_the_root_alone_undo_and_redo() {
    let mut doc = design(DesignPreset::Assembly);
    enforce(&mut doc, assembly_or_component());
    // A component's own policy, loosened: not the root's.
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket", "policy": "part"}),
    );
    let component = made["component"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": component, "preset": "hybrid"}),
    );
    // A stricter root, and the allowed preset again.
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "policy": {"reference_others": false}}),
    );
    assert!(!doc.policy(ComponentUid::ROOT).reference_others);
    root_preset(&mut doc, "assembly");

    // Every step undoes, back to the start, and redoes again.
    let steps = doc.undo_depth();
    assert!(steps >= 4, "{steps}");
    for _ in 0..steps {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    assert_eq!(doc.undo_depth(), 0);
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::ASSEMBLY);
    for _ in 0..steps {
        command(&mut doc, json!({"cmd": "redo"}));
    }
    assert_eq!(doc.undo_depth(), steps);
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::ASSEMBLY);
    assert_eq!(
        query(&doc, json!({"query": "policy", "component": component}))["policy"]["preset"],
        "hybrid"
    );
}

#[test]
fn a_design_that_did_not_match_from_the_start_may_go_back_to_how_it_was() {
    // A Hybrid design in a project that allows Component designs only.
    let mut doc = design(DesignPreset::Hybrid);
    let policy = json!({"default": "part", "enforced": true});
    enforce(&mut doc, policy.clone());
    assert!(!doc.fits_project_policy());
    // Brought toward the policy, then to it.
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "policy": {"components": false}}),
    );
    root_preset(&mut doc, "part");
    assert!(doc.fits_project_policy());
    // The application gives the same policy again (it follows its
    // project): how the design was stays known.
    enforce(&mut doc, policy);

    // Undone back to how it was, step by step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(!doc.policy(ComponentUid::ROOT).components);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::GENERAL);
    assert!(!doc.fits_project_policy());
    // Redone toward the policy again.
    command(&mut doc, json!({"cmd": "redo"}));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::PART);

    // A changed policy starts from the design as it is then: Component
    // fits it, and the undo back to the looser root is refused.
    enforce(
        &mut doc,
        json!({"default": "part", "enforced": true, "allowed": ["part", "assembly"]}),
    );
    let refusal = rejected(&mut doc, json!({"cmd": "undo"}));
    assert!(
        refusal.contains("undoing this step would allow"),
        "{refusal}"
    );
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::PART);
}

#[test]
fn create_component_takes_a_preset_the_project_stores() {
    // The preset is only in the project's policy, not among the user's.
    let mut doc = design(DesignPreset::Hybrid);
    let unknown = rejected(
        &mut doc,
        json!({"cmd": "create_component", "name": "Cover", "policy": "Sealed parts"}),
    );
    assert!(unknown.contains("unknown preset"), "{unknown}");
    enforce(
        &mut doc,
        json!({"default": "Sealed parts",
               "presets": [{"name": "Sealed parts", "policy": sealed()}]}),
    );

    // By its name, in any case, as set_policy and new_design take it.
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Cover", "policy": "sealed parts"}),
    );
    let component = made["component"].as_str().unwrap().to_owned();
    let report = query(&doc, json!({"query": "policy", "component": component}));
    assert_eq!(report["policy"]["own_preset"], "Sealed parts");
    assert_eq!(report["policy"]["components"], false);
    assert_eq!(report["policy"]["references_from_others"], false);
    assert_eq!(report["policy"]["sketches"], true);
    // Undone and redone as any new component.
    assert!(doc.undo().is_some());
    assert!(doc.redo().is_some());
    let report = query(&doc, json!({"query": "policy", "component": component}));
    assert_eq!(report["policy"]["own_preset"], "Sealed parts");
}
