// SPDX-License-Identifier: MIT
//! A linked design's copies keep the look they take from their body, and
//! its bodies keep their names (mitcad#3623), with the mock kernel: a
//! design of a painted Shutter, its copy made by Move/Copy (no appearance
//! of its own) and a Louver, inserted linked from its file. The copy shows
//! the Shutter's appearance and every body its name in the design, as a
//! flat link, twice (the same names in two components), with its
//! components (mitcad#2209) and as chosen parts (mitcad#2130: two bodies
//! of one name in one component get a numbered one). Reading the file
//! again, the bodies follow the design's new appearance and names, an
//! appearance and a name given in the assembly stay; saved and opened
//! again they keep them, and a link saved with generated body names takes
//! the design's names at the next Update All Links although the file is
//! unchanged.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FileFormat;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const FILE: &str = "window.mitcad";

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    let reply = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&reply).unwrap()
}

/// A block of 10 × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// A copy of `body` made by Move/Copy, 30 mm along y, in the active
/// component.
fn copy_of(doc: &mut Document<MockKernel>, body: BodyUid) -> BodyUid {
    let added = run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "move", "bodies": [body.to_string()],
               "copy": true,
               "transform": {"type": "translate_xyz", "x": 0, "y": 30, "z": 0}}}),
    );
    let feature = added["uid"].as_str().unwrap();
    let copy: BodyUid = format!("{feature}.b0").parse().unwrap();
    // The copy takes its body's look in the design itself (mitcad#3103).
    assert_eq!(doc.made_from(copy), Some(body));
    copy
}

/// The bodies of the design to link.
struct Window {
    shutter: BodyUid,
    copy: BodyUid,
    louver: BodyUid,
}

/// The design: the Shutter painted green, its copy Left Shutter with no
/// appearance of its own, and the Louver; with `component`, the Shutter
/// and its copy in a component of that name, the Louver in the root.
fn window(component: Option<&str>) -> (Document<MockKernel>, Window) {
    let mut doc = Document::new(MockKernel::default());
    let louver = block(&mut doc, 40.0);
    if let Some(name) = component {
        doc.create_component(Some(name), Transform::IDENTITY, true)
            .unwrap();
    }
    let shutter = block(&mut doc, 0.0);
    let copy = copy_of(&mut doc, shutter);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.rename_body(shutter, "Shutter").unwrap();
    doc.rename_body(copy, "Left Shutter").unwrap();
    doc.rename_body(louver, "Louver").unwrap();
    doc.set_body_appearance(shutter, Some("paint_green"))
        .unwrap();
    assert_eq!(doc.body_appearance(copy), Some("paint_green"));
    assert!(doc.body_attributes(copy).appearance.is_none());
    (
        doc,
        Window {
            shutter,
            copy,
            louver,
        },
    )
}

fn write_source(dir: &Path, doc: &Document<MockKernel>) {
    std::fs::write(dir.join(FILE), doc.to_json()).unwrap();
}

fn folder(name: &str, source: &Document<MockKernel>) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    write_source(&dir, source);
    dir
}

/// The design inserted linked, with `parts` unless null: its component.
fn insert(doc: &mut Document<MockKernel>, dir: &Path, parts: Value) -> ComponentUid {
    let mut cmd = json!({"cmd": "insert_component", "path": FILE,
                         "base": dir.to_string_lossy()});
    if !parts.is_null() {
        cmd["parts"] = parts;
    }
    let reply = run(doc, cmd);
    reply["component"].as_str().unwrap().parse().unwrap()
}

/// The component of `doc` named `name`.
fn named(doc: &Document<MockKernel>, name: &str) -> ComponentUid {
    doc.assembly()
        .components
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no component {name}"))
        .uid
}

/// The bodies of a component by their names, each with its appearance
/// (its own, or that of the body it was made from), sorted by name.
fn shown(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<(String, Option<String>)> {
    let mut bodies: Vec<(String, Option<String>)> = doc
        .component_bodies(component)
        .into_iter()
        .map(|b| (doc.body_name(b), doc.body_appearance(b).map(str::to_owned)))
        .collect();
    bodies.sort();
    bodies
}

/// The body of a component named `name`.
fn body_named(doc: &Document<MockKernel>, component: ComponentUid, name: &str) -> BodyUid {
    doc.component_bodies(component)
        .into_iter()
        .find(|b| doc.body_name(*b) == name)
        .unwrap_or_else(|| panic!("no body {name} in {:?}", shown(doc, component)))
}

fn entry(name: &str, look: Option<&str>) -> (String, Option<String>) {
    (name.to_owned(), look.map(str::to_owned))
}

fn reopened(doc: &Document<MockKernel>, dir: &Path) -> Document<MockKernel> {
    let saved = dir.join("holder.mitcad");
    doc.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut again = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    again.recompute();
    again
}

#[test]
fn a_flat_link_keeps_the_copys_look_and_the_body_names() {
    let (mut source, ids) = window(None);
    let dir = folder("linked-names-looks-flat", &source);
    let mut doc = Document::new(MockKernel::default());
    let first = insert(&mut doc, &dir, Value::Null);
    let second = insert(&mut doc, &dir, Value::Null);
    let wanted = vec![
        entry("Left Shutter", Some("paint_green")),
        entry("Louver", None),
        entry("Shutter", Some("paint_green")),
    ];
    // Two links of the design: the same names in each component.
    assert_eq!(shown(&doc, first), wanted);
    assert_eq!(shown(&doc, second), wanted);
    // An appearance and a name given in the assembly.
    let copy = body_named(&doc, second, "Left Shutter");
    doc.set_body_appearance(copy, Some("paint_blue")).unwrap();
    let louver = body_named(&doc, second, "Louver");
    doc.rename_body(louver, "Slats").unwrap();

    // The design paints the Shutter red and renames the Louver.
    source
        .set_body_appearance(ids.shutter, Some("paint_red"))
        .unwrap();
    source.rename_body(ids.louver, "Slat Row").unwrap();
    write_source(&dir, &source);
    let messages = doc.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert_eq!(
        shown(&doc, first),
        vec![
            entry("Left Shutter", Some("paint_red")),
            entry("Shutter", Some("paint_red")),
            entry("Slat Row", None),
        ]
    );
    assert_eq!(
        shown(&doc, second),
        vec![
            entry("Left Shutter", Some("paint_blue")),
            entry("Shutter", Some("paint_red")),
            entry("Slats", None),
        ]
    );
    // The design's own copy is what it was.
    assert_eq!(source.body_appearance(ids.copy), Some("paint_red"));

    // Saved and opened again: as they were, and nothing to read again.
    let mut again = reopened(&doc, &dir);
    assert_eq!(shown(&again, first), shown(&doc, first));
    assert_eq!(shown(&again, second), shown(&doc, second));
    let messages = again.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn a_saved_link_with_generated_names_takes_the_designs_names() {
    let (source, _) = window(None);
    let dir = folder("linked-names-looks-saved", &source);
    let mut doc = Document::new(MockKernel::default());
    let linked = insert(&mut doc, &dir, Value::Null);
    // As a link saved before its bodies took their names shows them.
    let bodies = doc.component_bodies(linked);
    assert_eq!(bodies.len(), 3);
    for (body, name) in bodies.iter().zip(["Body41", "Body42", "Body43"]) {
        doc.rename_body(*body, name).unwrap();
    }
    let mut again = reopened(&doc, &dir);
    let messages = again.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].contains("takes the body names of"),
        "{messages:?}"
    );
    assert_eq!(
        shown(&again, linked),
        vec![
            entry("Left Shutter", Some("paint_green")),
            entry("Louver", None),
            entry("Shutter", Some("paint_green")),
        ]
    );
    // Once: then it is up to date.
    let messages = again.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn a_link_with_its_components_keeps_the_copys_look_and_the_body_names() {
    let (mut source, ids) = window(Some("Shutters"));
    let dir = folder("linked-names-looks-tree", &source);
    let mut doc = Document::new(MockKernel::default());
    let linked = insert(&mut doc, &dir, Value::Null);
    let shutters = named(&doc, "Shutters");
    assert_eq!(
        shown(&doc, shutters),
        vec![
            entry("Left Shutter", Some("paint_green")),
            entry("Shutter", Some("paint_green")),
        ]
    );
    assert_eq!(shown(&doc, linked), vec![entry("Louver", None)]);

    // Read again: the copy follows the Shutter's new appearance, and a
    // name given in the assembly stays.
    let shutter = body_named(&doc, shutters, "Shutter");
    doc.rename_body(shutter, "Right Shutter").unwrap();
    source
        .set_body_appearance(ids.shutter, Some("paint_red"))
        .unwrap();
    source.rename_body(ids.copy, "Shutter Outline").unwrap();
    write_source(&dir, &source);
    doc.update_link(Some(linked), Some(&dir)).unwrap();
    assert_eq!(
        shown(&doc, shutters),
        vec![
            entry("Right Shutter", Some("paint_red")),
            entry("Shutter Outline", Some("paint_red")),
        ]
    );
    let again = reopened(&doc, &dir);
    assert_eq!(shown(&again, shutters), shown(&doc, shutters));
}

#[test]
fn chosen_parts_keep_the_copys_look_and_number_a_name_taken() {
    // The Louver of the root and a Louver of the Frame component.
    let (mut source, ids) = window(None);
    let (_, frame): (ComponentUid, OccurrenceUid) = source
        .create_component(
            Some("Frame"),
            Transform::translation([0.0, 60.0, 0.0]),
            true,
        )
        .unwrap();
    let frame_louver = block(&mut source, 0.0);
    source.activate_component(ComponentUid::ROOT).unwrap();
    source.rename_body(frame_louver, "Louver").unwrap();
    let dir = folder("linked-names-looks-parts", &source);
    let mut doc = Document::new(MockKernel::default());
    let linked = insert(
        &mut doc,
        &dir,
        json!({"bodies": [ids.copy.to_string(), ids.louver.to_string()],
               "occurrences": [frame.to_string()]}),
    );
    assert_eq!(
        shown(&doc, linked),
        vec![
            entry("Left Shutter", Some("paint_green")),
            entry("Louver", None),
            entry("Louver (2)", None),
        ]
    );
    // An explicit name stays when the design is read again.
    let copy = body_named(&doc, linked, "Left Shutter");
    doc.rename_body(copy, "Outline").unwrap();
    source
        .set_body_appearance(ids.shutter, Some("paint_red"))
        .unwrap();
    write_source(&dir, &source);
    doc.update_link(Some(linked), Some(&dir)).unwrap();
    assert_eq!(
        shown(&doc, linked),
        vec![
            entry("Louver", None),
            entry("Louver (2)", None),
            entry("Outline", Some("paint_red")),
        ]
    );
}
