// SPDX-License-Identifier: MIT
//! A project's design policy (mitcad#4973): a shared setting, recorded as
//! a version and kept by a clone; the template of new designs (`new_design`
//! without a preset starts with its default, an enforced policy refuses a
//! preset it does not allow); its own presets stored by value, so that a
//! design made and opened where the preset is not installed has it; the
//! designs that do not match an enforced policy reported and left as they
//! are; and an opened design held by it.

use std::fs;

use serde_json::{Value, json};

use super::remote::{AUTHOR, run, system_git};
use super::*;
use crate::remote::clone_project;
use mitcad_model::file::settings::ProjectSettings;
use mitcad_model::ids::ComponentUid;
use mitcad_model::policy::Policy;
use mitcad_model::project_policy::root_policy_of_text;

/// The root's policy of a design file of the project.
fn root_policy(repo: &ProjectRepo, path: &str) -> Policy {
    root_policy_of_text(&fs::read_to_string(repo.root().join(path)).unwrap()).unwrap()
}

/// A command the project refuses: its message.
fn refused(repo: &ProjectRepo, command: Value) -> String {
    repo.command(&command.to_string()).unwrap_err().to_string()
}

/// No links in or out, no components: none of the built-in presets.
fn sealed() -> Value {
    json!({"components": false, "attach_to_others": false, "attachments_from_others": false,
           "first_sketch_attaches": false, "first_sketch_attachments_from_others": false,
           "reference_others": false, "references_from_others": false})
}

#[test]
fn new_designs_start_with_the_project_policy_and_enforced_refuses_other_presets() {
    let scratch = Scratch::new("design-policy-new");
    let (repo, _, _) = project(&scratch);

    // No policy: an empty design is Hybrid, as before.
    run(
        &repo,
        json!({"cmd": "new_design", "path": "plain.mitcad", "author": AUTHOR}),
    );
    assert_eq!(root_policy(&repo, "plain.mitcad"), Policy::GENERAL);

    // Soft: the default preset is the template; another is allowed.
    let answer = run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"design_policy": {"default": "part"}}}),
    );
    assert_eq!(
        answer["shared"]["design_policy"]["default"], "part",
        "{answer}"
    );
    assert!(answer["commit"].is_string(), "{answer}");
    run(
        &repo,
        json!({"cmd": "new_design", "path": "soft.mitcad", "author": AUTHOR}),
    );
    assert_eq!(root_policy(&repo, "soft.mitcad"), Policy::PART);
    run(
        &repo,
        json!({"cmd": "new_design", "path": "hybrid.mitcad", "preset": "hybrid",
               "author": AUTHOR}),
    );
    assert_eq!(root_policy(&repo, "hybrid.mitcad"), Policy::GENERAL);
    // A design given whole keeps its own policy.
    let text = fs::read_to_string(repo.root().join("hybrid.mitcad")).unwrap();
    run(
        &repo,
        json!({"cmd": "new_design", "path": "given.mitcad", "text": text, "author": AUTHOR}),
    );
    assert_eq!(root_policy(&repo, "given.mitcad"), Policy::GENERAL);

    // Enforced with two allowed presets.
    run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"design_policy": {"default": "part", "enforced": true,
                                            "allowed": ["part", "assembly"]}}}),
    );
    let refusal = refused(
        &repo,
        json!({"cmd": "new_design", "path": "no.mitcad", "preset": "hybrid", "author": AUTHOR}),
    );
    assert!(
        refusal.contains(
            "The project's design policy allows only designs of the Component or Assembly \
             presets: a new design cannot start as Hybrid."
        ),
        "{refusal}"
    );
    assert!(!repo.root().join("no.mitcad").exists());
    run(
        &repo,
        json!({"cmd": "new_design", "path": "assembly.mitcad", "preset": "assembly",
               "author": AUTHOR}),
    );
    assert_eq!(root_policy(&repo, "assembly.mitcad"), Policy::ASSEMBLY);
    run(
        &repo,
        json!({"cmd": "new_design", "path": "enforced.mitcad", "author": AUTHOR}),
    );
    assert_eq!(root_policy(&repo, "enforced.mitcad"), Policy::PART);
    let unknown = refused(
        &repo,
        json!({"cmd": "new_design", "path": "no.mitcad", "preset": "Nothing", "author": AUTHOR}),
    );
    assert!(unknown.contains("no preset Nothing"), "{unknown}");
}

#[test]
fn an_own_preset_is_stored_by_value_and_designs_that_do_not_match_are_reported() {
    let scratch = Scratch::new("design-policy-own");
    let (repo, _, part) = project(&scratch);
    repo.commit(std::slice::from_ref(&part), "First", &author())
        .unwrap();
    let before = fs::read(&part).unwrap();

    // An own preset the user does not have installed: the project gives it
    // by value.
    let answer = run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"design_policy": {
                   "default": "Sealed parts", "enforced": true,
                   "presets": [{"name": "Sealed parts", "policy": sealed()}]}}}),
    );
    assert!(answer["commit"].is_string(), "{answer}");
    let settings = run(&repo, json!({"cmd": "project_settings"}));
    let policy = &settings["shared"]["design_policy"];
    assert_eq!(policy["allowed"], json!(["Sealed parts"]), "{settings}");
    assert_eq!(policy["presets"][0]["policy"]["reference_others"], false);

    // A new design starts with it: the root alone with its settings.
    run(
        &repo,
        json!({"cmd": "new_design", "path": "sealed.mitcad", "author": AUTHOR}),
    );
    let sealed_root = root_policy(&repo, "sealed.mitcad");
    assert!(!sealed_root.references_from_others && sealed_root.sketches);
    let refusal = refused(
        &repo,
        json!({"cmd": "new_design", "path": "no.mitcad", "preset": "part", "author": AUTHOR}),
    );
    assert!(refusal.contains("Sealed parts preset"), "{refusal}");

    // The design made before does not match: reported, not rewritten.
    let report = run(&repo, json!({"cmd": "design_policy_report"}));
    assert_eq!(report["designs"], 2, "{report}");
    assert_eq!(report["not_matching"], 1, "{report}");
    assert_eq!(
        report["designs_not_matching"],
        json!([{"path": "part.mitcad", "preset": "hybrid", "preset_label": "Hybrid"}])
    );
    assert_eq!(fs::read(&part).unwrap(), before);
    let text = repo
        .command_text(&json!({"cmd": "design_policy_report"}).to_string())
        .unwrap();
    assert!(text.contains("1 of 2 designs do not match it"), "{text}");
    assert!(text.contains("part.mitcad (Hybrid)"), "{text}");

    // Opened, it is held by the policy: only changes toward it.
    let mut doc = Document::load_design(&part, MockKernel::default()).unwrap();
    assert!(doc.project_policy().is_some());
    assert!(!doc.fits_project_policy());
    doc.command(r#"{"cmd": "set_policy", "component": "C0", "policy": {"components": false}}"#)
        .unwrap();
    let refusal = doc
        .command(r#"{"cmd": "set_policy", "component": "C0", "preset": "hybrid"}"#)
        .unwrap_err()
        .to_string();
    assert!(
        refusal.contains("does not match the policy yet"),
        "{refusal}"
    );
    // Brought to the preset by its user, saved and opened again: it matches.
    doc.command(r#"{"cmd": "set_policy", "component": "C0", "preset": "Sealed parts"}"#)
        .unwrap();
    doc.save_file(&part, FileFormat::Auto).unwrap();
    let again = Document::load_design(&part, MockKernel::default()).unwrap();
    assert!(again.fits_project_policy());
    assert_eq!(again.policy(ComponentUid::ROOT), sealed_root);
    let report = run(&repo, json!({"cmd": "design_policy_report"}));
    assert_eq!(report["not_matching"], 0, "{report}");

    // Turned off: recorded, and designs start as before.
    let off = run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"design_policy": null}}),
    );
    assert_eq!(off["shared"]["design_policy"], Value::Null, "{off}");
    assert!(off["commit"].is_string(), "{off}");
}

#[test]
fn a_clone_keeps_the_project_policy() {
    let Some(cli) = system_git() else { return };
    let scratch = Scratch::new("design-policy-clone");
    let (repo, _, part) = project(&scratch);
    repo.commit(std::slice::from_ref(&part), "First", &author())
        .unwrap();
    run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"design_policy": {"default": "assembly", "enforced": true,
                                            "allowed": ["assembly", "part"]}}}),
    );
    let clone = scratch.join("clone");
    let mut log = Vec::new();
    clone_project(
        &repo.root().to_string_lossy(),
        &clone,
        Some(&cli),
        None,
        &mut log,
    )
    .unwrap();
    let (settings, problems) = ProjectSettings::read(&clone);
    assert!(problems.is_empty(), "{problems:?}");
    let policy = settings
        .shared
        .design_policy
        .expect("cloned with the project");
    assert!(policy.enforced);
    assert_eq!(
        policy.allowed,
        vec!["assembly".to_owned(), "part".to_owned()]
    );
    // An opened design of the clone is held by it.
    let mut doc = Document::load_design(&clone.join("part.mitcad"), MockKernel::default()).unwrap();
    assert_eq!(
        doc.project_policy().map(|p| p.summary()).as_deref(),
        Some("Assembly, enforced: Assembly or Component")
    );
    doc.command(r#"{"cmd": "set_policy", "component": "C0", "preset": "assembly"}"#)
        .unwrap();
    let refusal = doc
        .command(r#"{"cmd": "set_policy", "component": "C0", "preset": "hybrid"}"#)
        .unwrap_err()
        .to_string();
    assert!(
        refusal.contains("allows only designs of the Assembly or Component presets"),
        "{refusal}"
    );
}
