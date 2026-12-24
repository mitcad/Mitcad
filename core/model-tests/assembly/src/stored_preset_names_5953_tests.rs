// SPDX-License-Identifier: MIT
//! Own presets stored under a name a built-in preset has taken since
//! (mitcad#5953, follow-up of mitcad#5815, which added the built-in
//! Drawing Only preset, id `drawing`): a project's design policy and the
//! user's own presets, written before, each holding an own preset named
//! "Drawing" or "Drawing Only". Reading them loses neither the policy nor
//! the other presets: the preset is kept as "<name> (own)", which the
//! policy's default and allowed presets then name, it is said once what
//! happened, and the preset still starts designs with its settings. A name
//! typed now is still refused.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::file::settings::SharedSettings;
use mitcad_model::policy::{DesignPreset, Policy};
use mitcad_model::project_policy::{
    ProjectPolicy, RenamedPreset, StartPreset, check_preset_name, presets_from_any, start_preset,
    stored_presets_from_any,
};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// An own preset of sketches and features, no components: none of the
/// built-in presets.
fn parts() -> Policy {
    Policy {
        components: false,
        ..Policy::GENERAL
    }
}

/// A schematic-like own preset of an older version: no sketches, no
/// features.
fn sheets() -> Policy {
    Policy {
        sketches: false,
        features: false,
        ..Policy::GENERAL
    }
}

/// The policy's object of settings as an older version stored it.
fn stored(policy: &Policy) -> Value {
    let mut object = mitcad_model::project_policy::policy_object(policy);
    // An older version wrote no `drawing_only`.
    object.remove("drawing_only");
    Value::Object(object)
}

#[test]
fn the_users_own_presets_keep_one_named_as_a_built_in_preset_under_a_new_name() {
    // As the application saved them before Drawing Only was built in.
    let saved = json!([
        {"name": "Sheet parts", "policy": stored(&parts())},
        {"name": "Drawing", "policy": stored(&sheets())},
        {"name": "Drawing Only", "policy": stored(&sheets())},
        // Taken already: the second rename goes on to the next free name.
        {"name": "Drawing Only (own)", "policy": stored(&parts())},
    ]);
    // Read as names typed now: refused, the whole list with it.
    let error = presets_from_any(&saved).unwrap_err();
    assert!(
        error.contains("is the name of a built-in preset"),
        "{error}"
    );

    // Read as stored: every preset kept, in its order, two renamed.
    let (presets, renamed) = stored_presets_from_any(&json!({"presets": saved})).unwrap();
    let names: Vec<&str> = presets.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Sheet parts",
            "Drawing (own)",
            "Drawing Only (own 2)",
            "Drawing Only (own)"
        ]
    );
    assert_eq!(presets[0].policy, parts());
    assert_eq!(presets[1].policy, sheets());
    assert_eq!(
        renamed,
        vec![
            RenamedPreset {
                from: "Drawing".to_owned(),
                to: "Drawing (own)".to_owned()
            },
            RenamedPreset {
                from: "Drawing Only".to_owned(),
                to: "Drawing Only (own 2)".to_owned()
            },
        ]
    );
    // Said once in words.
    assert_eq!(
        renamed[0].notice(),
        "the own preset Drawing is now named Drawing (own): Drawing is the name of a built-in \
         preset"
    );
    // The new names are names typed now too: saved back, the list reads
    // again as it is, nothing renamed a second time.
    for preset in &presets {
        assert_eq!(check_preset_name(&preset.name).unwrap(), preset.name);
    }
    let again = json!(
        presets
            .iter()
            .map(|p| json!({"name": p.name, "policy": stored(&p.policy)}))
            .collect::<Vec<_>>()
    );
    assert_eq!(presets_from_any(&again).unwrap(), presets);
    let (_, none) = stored_presets_from_any(&again).unwrap();
    assert!(none.is_empty(), "{none:?}");

    // What else is wrong in a stored list still refuses it.
    let error = stored_presets_from_any(&json!([{"name": "  ", "policy": {}}])).unwrap_err();
    assert!(error.contains("needs a name"), "{error}");
}

#[test]
fn a_projects_stored_policy_keeps_its_preset_named_as_a_built_in_preset() {
    // An enforced policy of an older version: its default and allowed
    // presets name its own presets "Drawing" (in another case) and "Sheet
    // parts", and the built-in Assembly.
    let policy = json!({
    "default": "drawing", "enforced": true,
    "allowed": ["drawing", "Sheet parts", "assembly"],
    "presets": [
        {"name": "Drawing", "policy": stored(&sheets())},
        {"name": "Sheet parts", "policy": stored(&parts())},
    ]});
    // A policy typed now is refused as before.
    let error = ProjectPolicy::from_json(&policy).unwrap_err();
    assert!(
        error.contains("is the name of a built-in preset"),
        "{error}"
    );
    assert!(
        SharedSettings::from_json(&json!({"design_policy": policy}), true).is_err(),
        "a command's settings are checked strictly"
    );

    // As the project's marker stores it: the policy kept, the preset under
    // its new name, the references following it, the built-in Drawing Only
    // not taken for it.
    let (project, renamed) = ProjectPolicy::from_stored_json(&policy).unwrap();
    assert_eq!(project.default, "Drawing (own)");
    assert!(project.enforced);
    assert_eq!(
        project.allowed,
        vec![
            "Drawing (own)".to_owned(),
            "Sheet parts".to_owned(),
            "assembly".to_owned()
        ]
    );
    let names: Vec<&str> = project.presets.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Drawing (own)", "Sheet parts"]);
    assert_eq!(renamed.len(), 1, "{renamed:?}");
    assert_eq!(renamed[0].from, "Drawing");

    // Usable under the new name; the built-in one is told apart.
    assert_eq!(project.default_start(), StartPreset::Own(sheets()));
    assert_eq!(
        start_preset("Drawing (own)", Some(&project)),
        Some(StartPreset::Own(sheets()))
    );
    assert_eq!(
        start_preset("drawing", Some(&project)),
        Some(StartPreset::BuiltIn(DesignPreset::DrawingOnly))
    );
    assert_eq!(
        project.summary(),
        "Drawing (own), enforced: Drawing (own), Sheet parts or Assembly"
    );

    // The project's settings as read from the marker: the policy there,
    // what happened said once among what the read reports.
    let (settings, problems) =
        SharedSettings::from_json(&json!({"design_policy": policy}), false).unwrap();
    assert_eq!(settings.design_policy.as_ref(), Some(&project));
    assert_eq!(
        problems,
        vec![
            "in the design policy, the own preset Drawing is now named Drawing (own): Drawing \
             is the name of a built-in preset"
                .to_owned()
        ]
    );
    // Saved again (set_project_settings merges into what was read and
    // checks strictly): the new name is stored, nothing is said any more.
    let written = settings.to_json();
    let (again, problems) = SharedSettings::from_json(&written, true).unwrap();
    assert_eq!(again.design_policy.as_ref(), Some(&project));
    assert!(problems.is_empty(), "{problems:?}");

    // An open design given the stored policy (set_project_policy): held by
    // it under the new name.
    let mut doc = Document::new_design_from_preset(
        MockKernel::default(),
        mitcad_model::expr::LengthUnit::Millimetre,
        DesignPreset::Assembly,
    );
    let answer: Value = serde_json::from_str(
        &doc.command(&json!({"cmd": "set_project_policy", "policy": policy}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(answer["policy"]["default"], "Drawing (own)", "{answer}");
    assert_eq!(answer["preset"], "assembly", "{answer}");
    assert_eq!(answer["fits"], true, "{answer}");
}
