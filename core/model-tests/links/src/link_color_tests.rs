// SPDX-License-Identifier: MIT
//! A chosen component color through Update Link and Update All Links
//! (mitcad#3170, follow-up of mitcad#3134), with the mock kernel: a design
//! with a Base and a Key inserted linked with its components; a color is
//! chosen on the linked component and on its Key (the Browser offers Color
//! on both), the file changes, and Update Link and Update All Links keep
//! both colors, the Base staying automatic; Undo of an update gives the
//! colors back as they were. The Key gone from the file drops its
//! component and with it its color; Undo brings both back.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    doc.command(&text)
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// A block of 10 × 10 × `height` at the origin in the active component.
fn block(doc: &mut Document<MockKernel>, height: f64) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], height, "new_body", &[]), None)
        .unwrap();
}

/// The design to link: Base:1, grounded, with a block `height` mm high,
/// and, with `key`, Key:1 at (0, 0, 10) with a block of 5 mm.
fn design(height: f64, key: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let (_, base) = doc
        .create_component(Some("Base"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc, height);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(base, true).unwrap();
    if key {
        doc.create_component(Some("Key"), Transform::translation([0.0, 0.0, 10.0]), true)
            .unwrap();
        block(&mut doc, 5.0);
        doc.activate_component(ComponentUid::ROOT).unwrap();
    }
    doc
}

fn write_source(dir: &Path, doc: &Document<MockKernel>) {
    std::fs::write(dir.join("fixture.mitcad"), doc.to_json()).unwrap();
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// The occurrence named `name` (`Key:1`).
fn named(doc: &Document<MockKernel>, name: &str) -> Option<OccurrenceUid> {
    let a = doc.assembly();
    a.occurrences
        .iter()
        .find(|o| a.occurrence_name(o.uid) == name)
        .map(|o| o.uid)
}

/// The component placed by the occurrence named `name`.
fn component_of(doc: &Document<MockKernel>, name: &str) -> ComponentUid {
    let occurrence = named(doc, name).unwrap_or_else(|| panic!("no occurrence {name}"));
    doc.assembly().occurrence(occurrence).unwrap().component
}

/// The color the `components` query lists for `uid`, None when automatic.
fn color(doc: &Document<MockKernel>, uid: ComponentUid) -> Option<u64> {
    let components: Value = serde_json::from_str(
        &doc.query(&json!({"query": "components"}).to_string())
            .unwrap(),
    )
    .unwrap();
    let entry = components["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["uid"] == json!(uid))
        .cloned()
        .unwrap_or_else(|| panic!("no component {uid}"));
    entry.get("color").and_then(Value::as_u64)
}

fn choose(doc: &mut Document<MockKernel>, uid: ComponentUid, slot: u8) {
    run(
        doc,
        json!({"cmd": "set_component_color", "component": uid.to_string(), "color": slot}),
    );
}

/// The fixture inserted linked as `Fixture` with its components, a color
/// chosen on it (2) and on its Key (6): the folder, the linked component,
/// its Base's and its Key's components.
fn linked_with_colors(
    name: &str,
) -> (
    PathBuf,
    Document<MockKernel>,
    ComponentUid,
    ComponentUid,
    ComponentUid,
) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    write_source(&dir, &design(5.0, true));
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "fixture.mitcad", "base": base(&dir),
               "name": "Fixture"}),
    );
    let linked: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    assert!(
        doc.assembly()
            .component(linked)
            .and_then(|c| c.link.as_ref())
            .is_some_and(|l| l.tree.is_some()),
        "linked with its components"
    );
    let base_part = component_of(&doc, "Base:1");
    let key = component_of(&doc, "Key:1");
    assert_eq!(doc.assembly().linked_in(key), Some(linked));
    choose(&mut doc, linked, 2);
    choose(&mut doc, key, 6);
    assert_eq!(color(&doc, linked), Some(2));
    assert_eq!(color(&doc, key), Some(6));
    assert_eq!(color(&doc, base_part), None);
    (dir, doc, linked, base_part, key)
}

#[test]
fn update_link_and_update_all_links_keep_the_chosen_colors() {
    let (dir, mut doc, linked, base_part, key) = linked_with_colors("3170-update");

    // Update Link: the Base's block higher in the file; the same
    // components, with the colors chosen on them.
    write_source(&dir, &design(8.0, true));
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": "Fixture", "base": base(&dir)}),
    );
    assert_eq!(reply["updated"], json!([linked.to_string()]), "{reply}");
    assert_eq!(doc.undo_label(), Some("Update Link Fixture"));
    assert_eq!(component_of(&doc, "Key:1"), key);
    assert_eq!(component_of(&doc, "Base:1"), base_part);
    assert_eq!(color(&doc, linked), Some(2));
    assert_eq!(color(&doc, key), Some(6));
    assert_eq!(color(&doc, base_part), None);

    // Update All Links: the file changed again; the colors stay.
    write_source(&dir, &design(12.0, true));
    let reply = run(&mut doc, json!({"cmd": "update_link", "base": base(&dir)}));
    assert_eq!(reply["updated"], json!([linked.to_string()]), "{reply}");
    assert_eq!(doc.undo_label(), Some("Update All Links"));
    assert_eq!(component_of(&doc, "Key:1"), key);
    assert_eq!(color(&doc, linked), Some(2));
    assert_eq!(color(&doc, key), Some(6));
    assert_eq!(color(&doc, base_part), None);

    // A color chosen after an update, then Undo of the next update: the
    // colors as they were before it.
    choose(&mut doc, base_part, 4);
    write_source(&dir, &design(15.0, true));
    run(&mut doc, json!({"cmd": "update_link", "base": base(&dir)}));
    assert_eq!(color(&doc, base_part), Some(4));
    doc.undo();
    assert_eq!(doc.undo_label(), Some("Color of Base"));
    assert_eq!(color(&doc, linked), Some(2));
    assert_eq!(color(&doc, key), Some(6));
    assert_eq!(color(&doc, base_part), Some(4));

    // The design file keeps them after the updates.
    let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(color(&opened, linked), Some(2));
    assert_eq!(color(&opened, key), Some(6));
    assert_eq!(color(&opened, base_part), Some(4));
}

#[test]
fn a_component_the_update_drops_loses_its_color_and_undo_gives_it_back() {
    let (dir, mut doc, linked, base_part, key) = linked_with_colors("3170-dropped");

    // The Key gone from the file: its component goes with its color; the
    // kept ones keep theirs.
    write_source(&dir, &design(5.0, false));
    run(
        &mut doc,
        json!({"cmd": "update_link", "component": "Fixture", "base": base(&dir)}),
    );
    assert!(named(&doc, "Key:1").is_none());
    assert!(!doc.assembly().exists(key));
    assert_eq!(color(&doc, linked), Some(2));
    assert_eq!(color(&doc, base_part), None);

    // Undo of the update: the Key back, with its color.
    doc.undo();
    assert_eq!(component_of(&doc, "Key:1"), key);
    assert_eq!(color(&doc, key), Some(6));
    assert_eq!(color(&doc, linked), Some(2));

    // Redo, then the Key back in the file: a new component for it, with
    // the automatic color.
    doc.redo();
    assert!(!doc.assembly().exists(key));
    write_source(&dir, &design(5.0, true));
    run(&mut doc, json!({"cmd": "update_link", "base": base(&dir)}));
    let again = component_of(&doc, "Key:1");
    assert_ne!(again, key);
    assert_eq!(color(&doc, again), None);
    assert_eq!(color(&doc, linked), Some(2));
}
