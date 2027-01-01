// SPDX-License-Identifier: MIT
//! The component links of a project's closed designs when a linked file
//! moves: in MitCad (`move` rewrites them, mitcad#168) and outside it
//! (`repair_links`, mitcad#7826), each recorded as one version, and the
//! refusals, which name the design.

use serde_json::{Value, json};

use super::project_files::refused;
use super::remote::{AUTHOR, run};
use super::*;

/// A project with `parts/pin.mitcad` and two designs that link it,
/// `frames/a.mitcad` and `b.mitcad`, all recorded.
fn linked_project(scratch: &Scratch) -> ProjectRepo {
    let (repo, _, _) = project(scratch);
    let root = repo.root().to_path_buf();
    fs::create_dir_all(root.join("parts")).unwrap();
    fs::create_dir_all(root.join("frames")).unwrap();
    fs::rename(root.join("part.mitcad"), root.join("parts/pin.mitcad")).unwrap();
    let mut files = vec![root.join("parts/pin.mitcad")];
    for design in ["frames/a.mitcad", "b.mitcad"] {
        files.push(holder(&root, design, &["parts/pin.mitcad"]));
    }
    repo.commit(&files, "Designs", &author()).unwrap();
    repo
}

/// A design at `design` that links the designs `linked`, all by their paths
/// in the project; its file.
fn holder(root: &Path, design: &str, linked: &[&str]) -> PathBuf {
    let file = root.join(design);
    let options = mitcad_model::InsertOptions {
        link: true,
        base: file.parent().map(Path::to_path_buf),
        ..mitcad_model::InsertOptions::default()
    };
    let mut doc = Document::new(MockKernel::default());
    for path in linked {
        doc.insert_component(&root.join(path).to_string_lossy(), &options)
            .unwrap();
    }
    doc.save_file(&file, FileFormat::Auto).unwrap();
    file
}

/// The paths a design file's components link.
fn links(repo: &ProjectRepo, design: &str) -> Vec<String> {
    mitcad_model::file::linked_paths(&fs::read_to_string(repo.root().join(design)).unwrap())
}

/// Runs a write that must record exactly one version.
fn one_version(repo: &ProjectRepo, mut command: Value) -> Value {
    command["author"] = json!(AUTHOR);
    let before = repo.head_commit().unwrap().unwrap();
    let answer = run(repo, command);
    assert_eq!(answer["error"], Value::Null, "{answer}");
    let head = repo.head_commit().unwrap().unwrap();
    let parents: Vec<_> = repo
        .repo
        .find_commit(head)
        .unwrap()
        .parent_ids()
        .map(|id| id.detach())
        .collect();
    assert_eq!(parents, [before], "{answer}");
    answer
}

fn error_text(answer: &Value) -> &str {
    answer["error"]["message"].as_str().unwrap()
}

#[test]
fn a_move_in_the_project_rewrites_the_links_of_closed_designs() {
    let scratch = Scratch::new("moved-links");
    let repo = linked_project(&scratch);
    // An open design that would change is named, nothing changes.
    let open = repo.root().join("b.mitcad");
    let answer = refused(
        &repo,
        json!({"cmd": "move", "from": "parts/pin.mitcad", "to": "parts/bolt.mitcad",
               "open_designs": [open], "modified_designs": []}),
        "local_changes",
    );
    assert!(error_text(&answer).contains("b.mitcad"), "{answer}");
    // So is a design of a newer MitCad, whose links are not known.
    let root = repo.root();
    let pin = fs::read_to_string(root.join("parts/pin.mitcad")).unwrap();
    let mut newer: Value = serde_json::from_str(&pin).unwrap();
    newer["version"] = json!(1_000_000);
    let file = root.join("newer.mitcad");
    fs::write(&file, newer.to_string()).unwrap();
    let answer = refused(
        &repo,
        json!({"cmd": "move", "from": "parts/pin.mitcad", "to": "parts/bolt.mitcad"}),
        "local_changes",
    );
    assert!(error_text(&answer).contains("newer.mitcad"), "{answer}");
    fs::remove_file(file).unwrap();

    // Only the designs that link the moved one are read whole: the others
    // are megabytes each in a real project (mitcad#8188).
    fs::write(root.join("c.mitcad"), &pin).unwrap();
    repo.whole_reads.set(0);
    let answer = one_version(
        &repo,
        json!({"cmd": "move", "from": "c.mitcad", "to": "d.mitcad"}),
    );
    assert_eq!(answer["links_updated"], json!([]));
    assert_eq!(repo.whole_reads.take(), 0);

    let answer = one_version(
        &repo,
        json!({"cmd": "move", "from": "parts/pin.mitcad", "to": "parts/bolt.mitcad"}),
    );
    assert_eq!(
        answer["links_updated"],
        json!(["b.mitcad", "frames/a.mitcad"])
    );
    assert_eq!(repo.whole_reads.take(), 2);
    assert_eq!(links(&repo, "frames/a.mitcad"), ["../parts/bolt.mitcad"]);
    one_version(
        &repo,
        json!({"cmd": "move", "from": "parts", "to": "stock"}),
    );
    assert_eq!(links(&repo, "frames/a.mitcad"), ["../stock/bolt.mitcad"]);
    assert_eq!(links(&repo, "b.mitcad"), ["stock/bolt.mitcad"]);

    // The component is not renamed with the file, but still follows its
    // design's component name once that has one (mitcad#7917).
    let b = root.join("b.mitcad");
    let name = |doc: &Document<MockKernel>| doc.assembly().name("C1".parse().unwrap());
    let mut opened = Document::load_design(&b, MockKernel::default()).unwrap();
    opened.update_links(Some(root)).unwrap();
    assert_eq!(name(&opened), "pin");
    let bolt = root.join("stock/bolt.mitcad");
    let mut source = Document::load_design(&bolt, MockKernel::default()).unwrap();
    source
        .rename_component(mitcad_model::ids::ComponentUid::ROOT, "Shoulder bolt")
        .unwrap();
    source.save_file(&bolt, FileFormat::Auto).unwrap();
    opened.update_links(Some(root)).unwrap();
    assert_eq!(name(&opened), "Shoulder bolt");
}

#[test]
fn links_to_a_file_moved_outside_mitcad_are_repaired_in_closed_designs() {
    let scratch = Scratch::new("repaired-links");
    let repo = linked_project(&scratch);
    let root = repo.root().to_path_buf();
    fs::rename(root.join("parts"), root.join("stock")).unwrap();
    fs::rename(
        root.join("stock/pin.mitcad"),
        root.join("stock/bolt.mitcad"),
    )
    .unwrap();
    let command = |more: Value| {
        let mut command = json!({"cmd": "repair_links",
            "links": [{"from": root.join("parts/pin.mitcad"), "to": "stock/bolt.mitcad"}]});
        for (key, value) in more.as_object().unwrap() {
            command[key] = value.clone();
        }
        command["author"] = json!(AUTHOR);
        command
    };
    // Refused as a move is: the design is named, nothing changes.
    let design = root.join("b.mitcad");
    for state in ["open_designs", "modified_designs"] {
        let mut asked = command(json!({}));
        asked[state] = json!([design]);
        let answer = refused(&repo, asked, "local_changes");
        assert!(error_text(&answer).contains("b.mitcad"), "{answer}");
    }
    // A dry run says which designs would change; the open design, whose
    // links the model repairs, is left out.
    let before = super::project_files::files_of(&root);
    let mut asked = command(json!({"dry_run": true}));
    asked.as_object_mut().unwrap().remove("author");
    let planned = run(&repo, asked);
    assert_eq!(
        planned["links_updated"],
        json!(["b.mitcad", "frames/a.mitcad"]),
        "{planned}"
    );
    assert_eq!(planned["commit"], Value::Null, "{planned}");
    assert_eq!(super::project_files::files_of(&root), before);

    let answer = one_version(
        &repo,
        command(json!({"skip": [design], "open_designs": [design], "modified_designs": [design]})),
    );
    assert_eq!(answer["links_updated"], json!(["frames/a.mitcad"]));
    assert_eq!(links(&repo, "frames/a.mitcad"), ["../stock/bolt.mitcad"]);
    assert_eq!(links(&repo, "b.mitcad"), ["parts/pin.mitcad"]);
    // The repaired design follows its link again.
    let opened =
        Document::load_design(&root.join("frames/a.mitcad"), MockKernel::default()).unwrap();
    assert!(opened.missing_links(None).is_empty());

    // The other one next; then nothing is left to repair, and no version.
    one_version(&repo, command(json!({})));
    assert_eq!(links(&repo, "b.mitcad"), ["stock/bolt.mitcad"]);
    let head = repo.head_commit().unwrap();
    let answer = run(&repo, command(json!({})));
    assert_eq!(answer["links_updated"], json!([]), "{answer}");
    assert_eq!(repo.head_commit().unwrap(), head);
}

#[test]
fn several_repaired_links_make_a_loop_only_where_one_leads_back() {
    // sub links the pin and b, which links the pin; c links the nut.
    let scratch = Scratch::new("repaired-several");
    let repo = linked_project(&scratch);
    let root = repo.root().to_path_buf();
    fs::copy(root.join("parts/pin.mitcad"), root.join("parts/nut.mitcad")).unwrap();
    let files = [
        root.join("parts/nut.mitcad"),
        holder(&root, "c.mitcad", &["parts/nut.mitcad"]),
        holder(&root, "parts/sub.mitcad", &["parts/pin.mitcad", "b.mitcad"]),
    ];
    repo.commit(&files, "More designs", &author()).unwrap();
    for (from, to) in [("pin", "bolt"), ("nut", "washer"), ("sub", "group")] {
        fs::rename(
            root.join(format!("parts/{from}.mitcad")),
            root.join(format!("parts/{to}.mitcad")),
        )
        .unwrap();
    }
    // b would link c and c b: a loop of repaired links alone.
    let answer = refused(
        &repo,
        json!({"cmd": "repair_links", "links": [
            {"from": "parts/pin.mitcad", "to": "c.mitcad"},
            {"from": "parts/nut.mitcad", "to": "b.mitcad"}]}),
        "invalid_path",
    );
    assert!(error_text(&answer).contains("b.mitcad"), "{answer}");

    // The group found too links b and is repaired itself: b gets the bolt
    // only, so there is no loop.
    let answer = one_version(
        &repo,
        json!({"cmd": "repair_links", "links": [
            {"from": "parts/pin.mitcad", "to": "parts/bolt.mitcad"},
            {"from": "parts/sub.mitcad", "to": "parts/group.mitcad"}]}),
    );
    assert_eq!(
        answer["links_updated"],
        json!(["b.mitcad", "frames/a.mitcad", "parts/group.mitcad"])
    );
    assert_eq!(links(&repo, "b.mitcad"), ["parts/bolt.mitcad"]);
    assert_eq!(
        links(&repo, "parts/group.mitcad"),
        ["bolt.mitcad", "../b.mitcad"]
    );
}
