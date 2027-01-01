// SPDX-License-Identifier: MIT
//! Linked designs read again (mitcad#1416) with the mock kernel: a holder
//! and the design it links, both saved in a project (version 3, their
//! B-rep data in the project's store, the holder in a folder of the
//! project as a design of the project is), the linked design changed and
//! saved after the holder. Opened from its file, the holder takes the
//! changed design's bodies with a load warning naming the file; while it is
//! open, the `links` query says which linked file changed, and
//! `update_link` reads it again as one undo step (Update Link) or every
//! linked design (Update All Links).

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::features::{SketchPlane, ValueInput};
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

/// A block of 10 × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// A design of `blocks` blocks 20 mm apart.
fn design(blocks: usize) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for i in 0..blocks {
        block(&mut doc, 20.0 * i as f64);
    }
    doc
}

/// The design file at `path` opened as the application opens it: read
/// with its project's store, its links followed from its folder.
fn open(path: &Path) -> (Document<MockKernel>, Vec<String>) {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    let messages = doc.update_links(path.parent()).unwrap();
    doc.recompute();
    (doc, messages)
}

/// The project: `parts/electronics.mitcad` (one block) linked into
/// `designs/holder.mitcad` as the component `electronics`, and
/// `parts/cover.mitcad` (one block) linked as `cover`; both saved as the
/// project saves them.
struct Pair {
    dir: std::path::PathBuf,
    holder: std::path::PathBuf,
    linked: std::path::PathBuf,
    cover: std::path::PathBuf,
    electronics: ComponentUid,
    cover_component: ComponentUid,
}

fn pair(name: &str) -> Pair {
    let dir = mitcad_model::testing::unique_temp_path(name);
    let project = dir.join("project");
    mitcad_model::Project::init(&project).unwrap();
    let designs = project.join("designs");
    let parts = project.join("parts");
    std::fs::create_dir_all(&designs).unwrap();
    std::fs::create_dir_all(&parts).unwrap();
    let linked = parts.join("electronics.mitcad");
    design(1).save_file(&linked, FileFormat::Project).unwrap();
    let cover = parts.join("cover.mitcad");
    design(1).save_file(&cover, FileFormat::Project).unwrap();
    let mut holder = Document::new(MockKernel::default());
    let options = InsertOptions {
        base: Some(designs.clone()),
        ..InsertOptions::default()
    };
    let (electronics, _) = holder
        .insert_component(linked.to_str().unwrap(), &options)
        .unwrap();
    let (cover_component, _) = holder
        .insert_component(cover.to_str().unwrap(), &options)
        .unwrap();
    let path = designs.join("holder.mitcad");
    let saved = holder.save_file(&path, FileFormat::Project).unwrap();
    // Version 3: the linked bodies are in the project's store.
    let value: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(value["version"], json!(3), "{saved}");
    Pair {
        dir,
        holder: path,
        linked,
        cover,
        electronics,
        cover_component,
    }
}

#[test]
fn opening_the_holder_takes_a_linked_design_changed_since() {
    let pair = pair("1416-open");
    // Opened as saved: nothing changed, nothing is taken.
    let (unchanged, messages) = open(&pair.holder);
    assert!(messages.is_empty(), "{messages:?}");
    assert_eq!(unchanged.component_bodies(pair.electronics).len(), 1);

    // The linked design gets a second block and is saved after the holder.
    design(2)
        .save_file(&pair.linked, FileFormat::Project)
        .unwrap();
    let (opened, messages) = open(&pair.holder);
    assert_eq!(
        messages,
        ["electronics is updated from ../parts/electronics.mitcad"],
        "{messages:?}"
    );
    assert_eq!(opened.component_bodies(pair.electronics).len(), 2);
    assert_eq!(opened.component_bodies(pair.cover_component).len(), 1);
    // As a load warning, which names the file.
    assert!(
        opened
            .load_warnings()
            .iter()
            .any(|w| w.contains("electronics.mitcad")),
        "{:?}",
        opened.load_warnings()
    );
    // Opened as read: no undo step.
    assert_eq!(opened.undo_depth(), 0);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn update_link_reads_a_changed_linked_design_as_one_undo_step() {
    let pair = pair("1416-update");
    let (mut doc, messages) = open(&pair.holder);
    assert!(messages.is_empty(), "{messages:?}");
    let base = pair.holder.parent().unwrap().to_string_lossy().to_string();

    // Nothing changed: the query says so, Update Link changes nothing.
    let links = query(&doc, json!({"query": "links", "base": base}));
    let rows = links["links"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{links}");
    assert_eq!(rows[0]["component"], json!(pair.electronics), "{links}");
    assert_eq!(rows[0]["path"], json!("../parts/electronics.mitcad"));
    assert_eq!(rows[0]["changed"], json!(false), "{links}");
    assert_eq!(rows[0]["problem"], Value::Null, "{links}");
    let file = rows[0]["file"].as_str().unwrap();
    assert!(file.ends_with("electronics.mitcad"), "{file}");
    let done = command(
        &mut doc,
        json!({"cmd": "update_link", "component": pair.electronics.to_string(), "base": base}),
    )
    .unwrap();
    assert_eq!(done["updated"], json!([]), "{done}");
    assert_eq!(
        done["messages"],
        json!(["electronics is up to date with ../parts/electronics.mitcad"]),
        "{done}"
    );
    assert_eq!(doc.undo_depth(), 0);

    // Both linked designs change on disk while the holder is open.
    design(2)
        .save_file(&pair.linked, FileFormat::Project)
        .unwrap();
    design(3)
        .save_file(&pair.cover, FileFormat::Project)
        .unwrap();
    // The base defaults to the folder the design was read from.
    let links = query(&doc, json!({"query": "links"}));
    let changed: Vec<&Value> = links["links"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["changed"] == json!(true))
        .collect();
    assert_eq!(changed.len(), 2, "{links}");
    // Nothing is taken on its own.
    assert_eq!(doc.component_bodies(pair.electronics).len(), 1);

    // Update Link: that component only, one undo step.
    let done = command(
        &mut doc,
        json!({"cmd": "update_link", "component": "electronics", "base": base}),
    )
    .unwrap();
    assert_eq!(done["updated"], json!([pair.electronics]), "{done}");
    assert_eq!(
        done["messages"],
        json!(["electronics is updated from ../parts/electronics.mitcad"]),
        "{done}"
    );
    assert_eq!(doc.component_bodies(pair.electronics).len(), 2);
    assert_eq!(doc.component_bodies(pair.cover_component).len(), 1);
    assert_eq!(doc.undo_depth(), 1);
    let links = query(&doc, json!({"query": "links", "base": base}));
    assert_eq!(links["links"][0]["changed"], json!(false), "{links}");
    assert_eq!(links["links"][1]["changed"], json!(true), "{links}");
    // Undone in one step: the old bodies and the link changed again.
    doc.undo();
    assert_eq!(doc.component_bodies(pair.electronics).len(), 1);
    let links = query(&doc, json!({"query": "links", "base": base}));
    assert_eq!(links["links"][0]["changed"], json!(true), "{links}");

    // Update All Links: both, one undo step.
    let done = command(&mut doc, json!({"cmd": "update_link", "base": base})).unwrap();
    assert_eq!(
        done["updated"],
        json!([pair.electronics, pair.cover_component]),
        "{done}"
    );
    assert_eq!(doc.component_bodies(pair.electronics).len(), 2);
    assert_eq!(doc.component_bodies(pair.cover_component).len(), 3);
    assert_eq!(doc.undo_depth(), 1);
    doc.undo();
    assert_eq!(doc.component_bodies(pair.electronics).len(), 1);
    assert_eq!(doc.component_bodies(pair.cover_component).len(), 1);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn update_link_refuses_what_is_no_linked_design_and_keeps_an_unreadable_one() {
    let pair = pair("1416-refused");
    let (mut doc, _) = open(&pair.holder);
    let base = pair.holder.parent().unwrap().to_string_lossy().to_string();
    let error = command(
        &mut doc,
        json!({"cmd": "update_link", "component": "C0", "base": base}),
    )
    .unwrap_err();
    assert!(error.contains("is not a linked design"), "{error}");
    // A file gone: the query names the problem, Update Link keeps the
    // bodies and says why.
    std::fs::remove_file(&pair.linked).unwrap();
    let links = query(&doc, json!({"query": "links", "base": base}));
    let problem = links["links"][0]["problem"].as_str().unwrap_or_default();
    assert!(problem.contains("cannot read"), "{links}");
    assert_eq!(links["links"][0]["changed"], json!(false), "{links}");
    let done = command(
        &mut doc,
        json!({"cmd": "update_link", "component": "electronics", "base": base}),
    )
    .unwrap();
    assert_eq!(done["updated"], json!([]), "{done}");
    let message = done["messages"][0].as_str().unwrap();
    assert!(
        message.contains("cannot read") && message.contains("keeps the bodies"),
        "{done}"
    );
    // The file looked for, whole, with its line (mitcad#7827); none for a
    // link that is read.
    let looked_for = pair.linked.to_string_lossy();
    assert_eq!(
        done["unread_files"],
        json!([{"message": message, "path": looked_for}]),
        "{done}"
    );
    let cover = command(
        &mut doc,
        json!({"cmd": "update_link", "component": pair.cover_component, "base": base}),
    )
    .unwrap();
    assert_eq!(cover["unread_files"], json!([]), "{cover}");
    assert_eq!(doc.component_bodies(pair.electronics).len(), 1);
    assert_eq!(doc.undo_depth(), 0);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

/// `part.mitcad`, linked into `asm1`, that into `asm2` and that into `asm3`
/// (mitcad#8206), each saved once in a folder of its own; `asm1` has a
/// component of its own too. With `options`, `asm1` is linked with a value of
/// its parameter.
struct Chain {
    dir: std::path::PathBuf,
    part: std::path::PathBuf,
    asm1: std::path::PathBuf,
    asm2: std::path::PathBuf,
    asm3: std::path::PathBuf,
}

fn chain(name: &str, options: bool) -> Chain {
    let dir = mitcad_model::testing::unique_temp_path(name);
    let project = dir.join("project");
    mitcad_model::Project::init(&project).unwrap();
    let file = |name: &str| {
        let folder = project.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder.join(format!("{name}.mitcad"))
    };
    let files = Chain {
        part: file("part"),
        asm1: file("asm1"),
        asm2: file("asm2"),
        asm3: file("asm3"),
        dir,
    };
    design(1)
        .save_file(&files.part, FileFormat::Project)
        .unwrap();
    let mut asm1 = Document::new(MockKernel::default());
    command(
        &mut asm1,
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"}),
    )
    .unwrap();
    asm1.create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut asm1, 50.0);
    asm1.activate_component(ComponentUid::ROOT).unwrap();
    link(&mut asm1, &files.asm1, &files.part, false);
    let mut asm2 = Document::new(MockKernel::default());
    let linked = link(&mut asm2, &files.asm2, &files.asm1, options);
    let tree = asm2.assembly().component(linked).unwrap().link.clone();
    let tree = tree.unwrap().tree.expect("linked with its components");
    assert_eq!(tree.options.is_some(), options);
    link(
        &mut Document::new(MockKernel::default()),
        &files.asm3,
        &files.asm2,
        false,
    );
    files
}

/// Links `inner` into `doc`, which is then saved at `file`.
fn link(doc: &mut Document<MockKernel>, file: &Path, inner: &Path, options: bool) -> ComponentUid {
    let options = InsertOptions {
        base: file.parent().map(Path::to_path_buf),
        parameters: options
            .then(|| BTreeMap::from([("Depth".to_owned(), ValueInput::Name("8 mm".to_owned()))])),
        ..InsertOptions::default()
    };
    let (component, _) = doc
        .insert_component(inner.to_str().unwrap(), &options)
        .unwrap();
    doc.save_file(file, FileFormat::Project).unwrap();
    component
}

/// The reported case: only the part is changed and saved; the assembly at the
/// top is told of it and takes it, by Update Link, Update All Links and being
/// opened, through assemblies whose files stay as they are.
#[test]
fn a_part_saved_alone_reaches_the_top_through_every_assembly_between() {
    for options in [false, true] {
        let files = chain("8206-chain", options);
        let (mut top, messages) = open(&files.asm3);
        assert!(messages.is_empty(), "{messages:?}");
        assert_eq!(top.instances().len(), 2, "the part and Frame");
        let asm2 = top.link_states(None)[0].component;
        assert!(!top.link_states(None)[0].changed);

        design(2)
            .save_file(&files.part, FileFormat::Project)
            .unwrap();
        let between = || [&files.asm1, &files.asm2].map(|f| std::fs::read(f).unwrap());
        let saved = between();
        let links = query(&top, json!({"query": "links"}));
        let part = json!(files.part.to_string_lossy());
        assert_eq!(links["links"][0]["changed"], json!(true), "{links}");
        assert_eq!(links["links"][0]["changed_files"], json!([part]), "{links}");
        let below = links["files_below"].as_array().unwrap();
        assert_eq!(below.len(), 2, "asm1 and the part: {links}");
        assert!(below.contains(&part), "{links}");

        for component in [Some(asm2), None] {
            let preview = top.link_update_preview(component, None).unwrap();
            assert_eq!(top.instances().len(), 2);
            let done = top.update_link(component, None).unwrap();
            assert_eq!(done, preview);
            assert_eq!(done.updated, [asm2], "{done:?}");
            assert_eq!(top.instances().len(), 3, "options {options}: {done:?}");
            assert_eq!(top.undo_depth(), 1);
            // Another revision, or a caller with the last would not ask.
            let now = query(&top, json!({"query": "links", "since": links["revision"]}));
            assert_eq!(now["links"][0]["changed"], json!(false), "{now}");
            let again = top.update_link(component, None).unwrap();
            assert!(again.updated.is_empty(), "{again:?}");
            assert_eq!(top.undo_depth(), 1);
            top.undo();
            assert_eq!(top.instances().len(), 2);
            assert!(top.link_states(None)[0].changed);
        }

        let (opened, messages) = open(&files.asm3);
        assert_eq!(
            opened.instances().len(),
            3,
            "options {options}: {messages:?}"
        );
        assert_eq!(opened.undo_depth(), 0);
        assert!(
            messages.contains(&"asm2 is updated from ../asm2/asm2.mitcad".to_owned()),
            "{messages:?}"
        );
        assert_eq!(between(), saved, "no file between is written");
        // Saved, it has the change and nothing more to take.
        opened.save_file(&files.asm3, FileFormat::Project).unwrap();
        let (opened, messages) = open(&files.asm3);
        assert_eq!(opened.instances().len(), 3);
        assert!(messages.is_empty(), "{messages:?}");
        let _ = std::fs::remove_dir_all(&files.dir);
    }
}

/// Opening an assembly whose linked designs link a file that is gone, or link
/// one another, ends, keeps what was saved there and names the design.
#[test]
fn opening_names_a_link_below_that_is_gone_or_goes_round() {
    let files = chain("8206-gone", false);
    std::fs::remove_file(&files.part).unwrap();
    let (mut top, messages) = open(&files.asm3);
    assert_eq!(top.instances().len(), 2);
    let line = messages
        .iter()
        .find(|m| m.starts_with("in asm1.mitcad, part: cannot read ../part/part.mitcad"))
        .unwrap_or_else(|| panic!("{messages:?}"));
    let asm2 = top.link_states(None)[0].component;
    let done = top.update_link(Some(asm2), None).unwrap();
    assert!(done.updated.is_empty(), "{done:?}");
    let unread = &done.unread_files;
    assert_eq!((&unread[0].message, &unread[0].path), (line, &files.part));
    assert!(!top.link_states(None)[0].changed);

    let ring = |name: &str| files.part.with_file_name(name);
    let (a, b) = (ring("a.mitcad"), ring("b.mitcad"));
    let mut first = design(1);
    first.save_file(&a, FileFormat::Project).unwrap();
    link(&mut Document::new(MockKernel::default()), &b, &a, false);
    link(&mut first, &a, &b, false);
    // b gets a block of its own, its link to a not read again.
    let text = std::fs::read_to_string(&b).unwrap();
    let mut second = Document::from_json_at(&text, &b, MockKernel::default()).unwrap();
    second.recompute();
    block(&mut second, 40.0);
    second.save_file(&b, FileFormat::Project).unwrap();
    let (opened, messages) = open(&a);
    assert_eq!(opened.instances().len(), 3, "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|m| m.starts_with("in b.mitcad, a: ") && m.contains("links b.mitcad in turn")),
        "{messages:?}"
    );
    let _ = std::fs::remove_dir_all(&files.dir);
}
