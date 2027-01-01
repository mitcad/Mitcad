// SPDX-License-Identifier: MIT
//! Publishing a design with or without the instructions for AI assistants
//! (mitcad#5776): the design's and the project's instructions go only when
//! the publisher chose them, each on its own; the left-out text is in
//! neither the copy's design file nor its marker; the source design and
//! project stay as they are; and no approval goes with the copy. The
//! design's Notebook goes the same way (mitcad#8137).

use serde_json::{Value, json};

use super::{cmd, files_under, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded};
use crate::workcopy::without_unchosen;

const DESIGN_TEXT: &str = "Keep the bench's slats 20 mm apart.";
const PROJECT_TEXT: &str = "Use metric sizes and name every sketch.";

/// A design goes without its Notebook unless the publisher includes it
/// (mitcad#8137): no page, name, picture or file of it is left, nor a frame of
/// a sheet that shows a page; the to-dos go as the comments do, each still on
/// its component.
#[test]
fn a_notebook_goes_with_a_published_design_only_when_chosen() {
    let mut design: Value =
        serde_json::from_str(&mitcad_model::file::empty_design()).expect("design");
    design["notebook"] = json!({
        "pages": [{"id": 1, "name": "Secret plan", "text": "- [ ] Make it 3 mm ^C1\nThe customer waits"}],
        "folders": [{"path": "Secret folder"}],
        "places": [{"id": 1, "name": "Secret seat"}],
        "files": [{"id": 1, "name": "secret.png", "data": "AA=="}],
        "component_todos": [{"todo": 1, "component": "C2"}],
        "next_page": 2,
    });
    design["comments"] = json!([{"id": 1, "text": "Make it 3 mm"}]);
    design["drawings"] = json!([{"sheets": [{"notes": [
        {"id": 1, "text": "Break all edges"},
        {"id": 2, "text": "", "notebook_page": {"page": 1, "section": "Secret section"}},
    ]}]}]);
    let text = design.to_string();
    assert_eq!(without_unchosen(&text, false, true).expect("JSON"), None);

    let copy = without_unchosen(&text, true, false)
        .expect("JSON")
        .expect("another text");
    assert!(!copy.to_lowercase().contains("secret"), "{copy}");
    let copy: Value = serde_json::from_str(&copy).expect("JSON");
    assert_eq!(copy["comments"], design["comments"]);
    assert_eq!(
        copy["notebook"],
        json!({"component_todos": [{"todo": 1, "component": "C2"}], "next_page": 2})
    );
    assert_eq!(
        copy["drawings"][0]["sheets"][0]["notes"],
        json!([{"id": 1, "text": "Break all edges"}])
    );
}

/// The fields of the JSON file at `path`.
fn json_file(path: &std::path::Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).expect("file")).expect("JSON")
}

#[test]
fn instructions_go_with_a_published_design_only_when_chosen() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let browse = ok(json!({"cmd": "browse", "service": fake.address}));
    let personal = browse["spaces"][0]["root_id"].clone();

    // A project with instructions of its own and a design with its own.
    let source = scratch("instructions-5776-source").within("Garden");
    let author = mitcad_vcs::Identity::new("Ada Example", "ada@example.invalid").expect("author");
    let (repo, _) = mitcad_vcs::ProjectRepo::init(&source, Some(&author)).expect("project");
    let (mut settings, _) = mitcad_model::file::settings::ProjectSettings::read(&source);
    settings.shared.instructions = PROJECT_TEXT.to_owned();
    mitcad_model::file::settings::write_shared(&source, &settings.shared).expect("marker");
    let mut bench: Value =
        serde_json::from_str(&mitcad_model::file::empty_design()).expect("design");
    bench["design_instructions"] = json!(DESIGN_TEXT);
    let design = source.join("bench.mitcad");
    std::fs::write(&design, bench.to_string()).expect("design");
    repo.commit(
        &[design.clone(), source.join(".mitcad/project.json")],
        "Garden",
        &author,
    )
    .expect("commit");
    let before = files_under(&source);

    for (name, with_design, with_project) in [
        ("Neither", false, false),
        ("DesignOnly", true, false),
        ("ProjectOnly", false, true),
        ("Both", true, true),
    ] {
        let dir = scratch(&format!("instructions-5776-{name}")).within(name);
        let mut command = json!({"cmd": "create_project", "service": fake.address,
                                 "parent_id": personal, "name": name,
                                 "dir": dir.to_string_lossy(),
                                 "design": design.to_string_lossy(),
                                 "design_instructions": with_design});
        if with_project {
            // The text the publisher saw in the preview.
            command["project_instructions"] = json!(PROJECT_TEXT);
        }
        let made = ok(command);
        assert_eq!(
            made["uploaded"]["sent"],
            json!([".mitcad/project.json", "bench.mitcad"]),
            "{name}: {made}"
        );

        // The design's instructions are in the copy only when chosen; the
        // rest of the design is as saved.
        let copy = json_file(&dir.join("bench.mitcad"));
        if with_design {
            assert_eq!(
                std::fs::read(dir.join("bench.mitcad")).expect("copy"),
                bench.to_string().into_bytes(),
                "{name}"
            );
        } else {
            assert!(copy.get("design_instructions").is_none(), "{name}: {copy}");
            let mut without = bench.clone();
            without
                .as_object_mut()
                .expect("design")
                .remove("design_instructions");
            assert_eq!(copy, without, "{name}");
        }
        let text = std::fs::read_to_string(dir.join("bench.mitcad")).expect("copy");
        assert_eq!(text.contains(DESIGN_TEXT), with_design, "{name}");

        // The project's instructions are in the new marker only when
        // chosen.
        let marker = std::fs::read_to_string(dir.join(".mitcad/project.json")).expect("marker");
        assert_eq!(
            marker.contains(PROJECT_TEXT),
            with_project,
            "{name}: {marker}"
        );
        let (copied, _) = mitcad_model::file::settings::ProjectSettings::read(&dir);
        assert_eq!(
            copied.shared.instructions,
            if with_project { PROJECT_TEXT } else { "" },
            "{name}"
        );

        // No approval goes with the copy: approvals are the user's own,
        // kept outside every project.
        for (path, _) in files_under(&dir) {
            assert!(!path.contains("agent-approvals"), "{name}: {path}");
        }
    }

    // The source design and project are untouched.
    assert_eq!(files_under(&source), before);

    // The project's instructions go only with a published design.
    let dir = scratch("instructions-5776-refused");
    let refused = cmd(json!({"cmd": "create_project", "service": fake.address,
                             "parent_id": personal, "name": "Empty",
                             "dir": dir.join("Empty").to_string_lossy(),
                             "project_instructions": PROJECT_TEXT}));
    assert_eq!(refused["error"]["class"], "invalid", "{refused}");
    assert!(!fake.world().state_has_project("Empty"));
}
