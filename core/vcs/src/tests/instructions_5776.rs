// SPDX-License-Identifier: MIT
//! Project Instructions for AI assistants (mitcad#5776): a shared setting
//! in the project's marker, recorded as a version when it changes, read
//! back by a clone of the settings, cleared by empty text or null; never
//! an approval to share them, which is no project setting at all.

use serde_json::json;

use super::remote::{AUTHOR, run};
use super::*;
use mitcad_model::file::settings::ProjectSettings;

#[test]
fn project_instructions_are_set_versioned_and_cleared() {
    let scratch = Scratch::new("project-instructions");
    let (repo, _, _) = project(&scratch);

    let text = "# Modeling conventions\r\n- Fully constrain all sketches.\n\n";
    let set = run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"instructions": text}}),
    );
    // Line ends as \n, the trailing blank lines dropped.
    assert_eq!(
        set["shared"]["instructions"], "# Modeling conventions\n- Fully constrain all sketches.",
        "{set}"
    );
    assert!(set["commit"].is_string(), "a version: {set}");
    let (settings, problems) = ProjectSettings::read(repo.root());
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        settings.shared.instructions,
        "# Modeling conventions\n- Fully constrain all sketches."
    );
    let marker = std::fs::read_to_string(repo.root().join(".mitcad/project.json")).unwrap();
    assert!(marker.contains("\"instructions\""), "{marker}");
    // Nothing of an approval is in the project.
    assert!(!marker.contains("approv"), "{marker}");

    // The same text again: no version.
    let same = run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"instructions": "# Modeling conventions\n- Fully constrain all sketches."}}),
    );
    assert!(same["commit"].is_null(), "{same}");

    // Edited, then cleared with empty text: each a version.
    let edited = run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"instructions": "- Use metric fasteners."}}),
    );
    assert!(edited["commit"].is_string(), "{edited}");
    let cleared = run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"instructions": ""}}),
    );
    assert!(cleared["commit"].is_string(), "{cleared}");
    assert_eq!(cleared["shared"]["instructions"], "", "{cleared}");
    let marker = std::fs::read_to_string(repo.root().join(".mitcad/project.json")).unwrap();
    assert!(!marker.contains("\"instructions\""), "left out: {marker}");

    // Null clears as well; control characters are refused.
    run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"instructions": "- Keep walls 3 mm."}}),
    );
    let nulled = run(
        &repo,
        json!({"cmd": "set_project_settings", "author": AUTHOR,
               "shared": {"instructions": null}}),
    );
    assert_eq!(nulled["shared"]["instructions"], "", "{nulled}");
    let refused = repo
        .command(
            &json!({"cmd": "set_project_settings", "author": AUTHOR,
                    "shared": {"instructions": "bad\u{7}bell"}})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains("control characters"), "{refused}");
}
