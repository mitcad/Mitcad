// SPDX-License-Identifier: MIT
//! A design linked with its components and options (mitcad#2695) with the
//! mock kernel: a drawer slide (a grounded Rail as long as its option
//! Pituus, a Slide on it, a Cage that a motion link moves at half the
//! Slide's travel, a Ball shown when Pituus is over 400 mm, and a closed
//! table with the rows L350 and L450 that set the Slide's travel) inserted
//! linked in a row, with values bound to the design's parameters, shared
//! by two inserts in one row, changed in place and read again; read at
//! rest whatever drive the file was saved with. Also the copies' fix of
//! the ticket: occurrences keep their visibility conditions. A placement's
//! own value of a joint that the new options leave out is dropped with
//! Update Link's line, in the answer of Edit Options and of the parameter
//! edit that moves a bound value (mitcad#4253).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::Motion;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, InsertOptions, ValueInput};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

/// A block `width` (a length or a parameter's name) × 10 × 5 at the
/// origin in the active component.
fn block_of(doc: &mut Document<MockKernel>, width: ValueInput) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &width, &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

fn block(doc: &mut Document<MockKernel>) -> BodyUid {
    block_of(doc, num(10.0))
}

/// A component `name` placed in the root at `at`, with a block.
fn part(doc: &mut Document<MockKernel>, name: &str, at: Vec3) -> OccurrenceUid {
    let (_, occurrence) = doc
        .create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    block(doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    occurrence
}

fn show_when(doc: &mut Document<MockKernel>, occurrence: OccurrenceUid, condition: &str) {
    run(
        doc,
        json!({"cmd": "set_occurrence_visible", "occurrence": occurrence.to_string(),
               "expression": condition}),
    );
}

fn visible(doc: &Document<MockKernel>, occurrence: OccurrenceUid) -> bool {
    doc.assembly().occurrence(occurrence).unwrap().visible
}

/// The drawer slide: Rail:1 (Pituus long, grounded), Slide:1 at (0, 0,
/// 10) on Joint1 (along x, 0 to Travel), Cage:1 at (0, 20, 10) on Joint2
/// (along x), a motion link moving the Cage half as far as the Slide, and
/// Ball:1 at (0, 40, 10), grounded, shown when Pituus > 400 mm. The
/// closed table's rows L350 (the default; Travel 300 mm) and L450 (Travel
/// 400 mm). With `drive`, Joint1 saved driven to it.
fn slide(drive: Option<f64>) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("Pituus", "350 mm"), ("Travel", "300 mm")] {
        run(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    let (_, rail) = doc
        .create_component(Some("Rail"), Transform::IDENTITY, true)
        .unwrap();
    block_of(&mut doc, ValueInput::Name("Pituus".into()));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(rail, true).unwrap();
    part(&mut doc, "Slide", [0.0, 0.0, 10.0]);
    part(&mut doc, "Cage", [0.0, 20.0, 10.0]);
    let ball = part(&mut doc, "Ball", [0.0, 40.0, 10.0]);
    doc.set_occurrence_grounded(ball, true).unwrap();
    for joint in [
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": "Slide:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Rail:1", "geometry": {"point": [0, 0, 10]}},
               "limits": {"tx": {"min": 0, "max": "Travel"}}}),
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": "Cage:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Rail:1", "geometry": {"point": [0, 20, 10]}}}),
    ] {
        let added = run(&mut doc, joint);
        assert_eq!(added["solved"], true, "{added}");
    }
    let coupling = run(
        &mut doc,
        json!({"cmd": "add_motion_link",
               "a": {"joint": "Joint1", "motion": "tx"}, "b": {"joint": "Joint2", "motion": "tx"},
               "coupling": {"type": "ratio", "ratio": 0.5}}),
    );
    assert_eq!(coupling["solved"], true, "{coupling}");
    show_when(&mut doc, ball, "Pituus > 400 mm");
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Pituus"], "closed": true, "parameters": ["Travel"],
            "default": "L350",
            "rows": [{"name": "L350", "values": {"Pituus": "350 mm", "Travel": "300 mm"}},
                     {"name": "L450", "values": {"Pituus": "450 mm", "Travel": "400 mm"}}]}}),
    );
    if let Some(tx) = drive {
        run(
            &mut doc,
            json!({"cmd": "drive_joint", "joint": "Joint1", "values": {"tx": tx}}),
        );
    }
    doc
}

/// The slide written to `slide.mitcad` in a folder of its own.
pub(crate) fn saved(name: &str, drive: Option<f64>) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    write_source(&dir, &slide(drive));
    dir
}

fn write_source(dir: &Path, doc: &Document<MockKernel>) {
    std::fs::write(dir.join("slide.mitcad"), doc.to_json()).unwrap();
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// The slide inserted linked with `more` (`config`, `parameters`): its
/// component and occurrence.
pub(crate) fn insert(
    doc: &mut Document<MockKernel>,
    dir: &Path,
    more: Value,
) -> (ComponentUid, OccurrenceUid) {
    let mut cmd = json!({"cmd": "insert_component", "path": "slide.mitcad", "base": base(dir)});
    for (key, value) in more.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    let reply = run(doc, cmd);
    (
        reply["component"].as_str().unwrap().parse().unwrap(),
        reply["occurrence"].as_str().unwrap().parse().unwrap(),
    )
}

/// The occurrence in `linked` made for the slide's component `name`.
fn made(doc: &Document<MockKernel>, linked: ComponentUid, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    let tree = a
        .component(linked)
        .and_then(|c| c.link.clone())
        .and_then(|l| l.tree)
        .expect("linked with its components");
    let component = tree
        .components
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no {name} in {tree:?}"))
        .component;
    a.children(linked)
        .find(|o| o.component == component)
        .unwrap_or_else(|| panic!("no {name} in {}", a.name(linked)))
        .uid
}

/// Where the origin of the slide's `name` is through `linked`.
fn at(
    doc: &Document<MockKernel>,
    occurrence: OccurrenceUid,
    linked: ComponentUid,
    name: &str,
) -> Vec3 {
    let part = made(doc, linked, name);
    doc.path_transform(&[occurrence, part])
        .apply_point([0.0; 3])
}

/// The linked component's feature made for the slide's `name`.
pub(crate) fn feature(doc: &Document<MockKernel>, linked: ComponentUid, name: &str) -> FeatureUid {
    doc.features()
        .find(|f| f.component == linked && f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .uid
}

/// The greatest tx of the linked component's Joint1, as the joints query
/// gives it.
pub(crate) fn travel(doc: &Document<MockKernel>, linked: ComponentUid) -> f64 {
    let uid = feature(doc, linked, "Joint1");
    let joints = query(doc, json!({"query": "joints"}));
    joints["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["uid"] == json!(uid.to_string()))
        .and_then(|j| j["limits"]["tx"]["max"].as_f64())
        .unwrap_or_else(|| panic!("{joints}"))
}

/// The `components` query's row of a component.
pub(crate) fn listed(doc: &Document<MockKernel>, uid: ComponentUid) -> Value {
    query(doc, json!({"query": "components"}))["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["uid"] == json!(uid.to_string()))
        .cloned()
        .unwrap()
}

/// The flexible occurrence's own value of a joint's tx.
pub(crate) fn own_tx(
    doc: &Document<MockKernel>,
    occurrence: OccurrenceUid,
    joint: FeatureUid,
) -> Option<f64> {
    let flex = doc
        .assembly()
        .occurrence(occurrence)
        .unwrap()
        .flexible
        .clone()?;
    flex.position.get(&joint)?.get(&Motion::Tx).copied()
}

#[test]
fn copies_keep_the_visibility_conditions_of_occurrences() {
    // Paste New: the copy of Frame:1 shows its Ball under the same
    // condition, of the design's own parameter.
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Pituus", "expression": "350 mm"}),
    );
    let (_, frame) = doc
        .create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc);
    let (_, ball) = doc
        .create_component(Some("Ball"), Transform::translation([0.0, 20.0, 0.0]), true)
        .unwrap();
    block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    show_when(&mut doc, ball, "Pituus > 400 mm");
    assert!(!visible(&doc, ball));
    let reply = run(
        &mut doc,
        json!({"cmd": "paste_new", "occurrence": frame.to_string()}),
    );
    let copy: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let copied = doc.assembly().children(copy).next().unwrap().uid;
    assert_ne!(copied, ball);
    assert_eq!(doc.occurrence_visible_when(copied), Some("Pituus > 400 mm"));
    assert!(!visible(&doc, copied));
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Pituus", "expression": "450 mm"}),
    );
    assert!(visible(&doc, ball) && visible(&doc, copied));

    // Insert Component as Copy: the condition follows the copied
    // parameter, renamed beside this design's own Pituus.
    let mut source = Document::new(MockKernel::default());
    run(
        &mut source,
        json!({"cmd": "add_parameter", "name": "Pituus", "expression": "350 mm"}),
    );
    // The root's own body: the design comes in with its root (mitcad#2429).
    block(&mut source);
    let ball = part(&mut source, "Ball", [0.0, 20.0, 0.0]);
    show_when(&mut source, ball, "Pituus > 400 mm");
    let dir = mitcad_model::testing::unique_temp_dir("2695-copy");
    let path = dir.join("frame.mitcad");
    std::fs::write(&path, source.to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Pituus", "expression": "500 mm"}),
    );
    let (inserted, _) = doc
        .insert_component(
            path.to_str().unwrap(),
            &InsertOptions {
                link: false,
                ..InsertOptions::default()
            },
        )
        .unwrap();
    let copied = doc.assembly().children(inserted).next().unwrap().uid;
    assert_eq!(
        doc.occurrence_visible_when(copied),
        Some("Pituus_1 > 400 mm")
    );
    assert!(!visible(&doc, copied));
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Pituus_1", "expression": "450 mm"}),
    );
    assert!(visible(&doc, copied));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn motion_links_come_along_and_move_with_their_joints() {
    let dir = saved("2695-motion", None);
    let mut doc = Document::new(MockKernel::default());
    let (linked, occurrence) = insert(&mut doc, &dir, json!({}));
    let tree = doc
        .assembly()
        .component(linked)
        .unwrap()
        .link
        .clone()
        .unwrap()
        .tree
        .unwrap();
    let coupling = doc
        .features()
        .find(|f| f.component == linked && matches!(f.def, FeatureDef::MotionLink(_)))
        .expect("the motion link came along")
        .uid;
    assert!(tree.made(coupling), "{tree:?}");
    assert_near(
        at(&doc, occurrence, linked, "Slide"),
        [0.0, 0.0, 10.0],
        "Slide",
    );
    assert_near(
        at(&doc, occurrence, linked, "Cage"),
        [0.0, 20.0, 10.0],
        "Cage",
    );
    // Read only, as the joints.
    let refused = command(
        &mut doc,
        json!({"cmd": "delete_feature", "uid": coupling.to_string()}),
    )
    .unwrap_err();
    assert!(refused.contains("linked from"), "{refused}");

    // Flexible: the Slide driven, the Cage follows at half.
    doc.set_occurrence_flexible(occurrence, true).unwrap();
    run(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "occurrence": occurrence.to_string(),
               "values": {"tx": 100}}),
    );
    assert_near(
        at(&doc, occurrence, linked, "Slide"),
        [100.0, 0.0, 10.0],
        "driven",
    );
    assert_near(
        at(&doc, occurrence, linked, "Cage"),
        [50.0, 20.0, 10.0],
        "followed",
    );

    // Read again: the same motion link and joints, the own value kept.
    let joint = feature(&doc, linked, "Joint1");
    let mut source = slide(None);
    run(
        &mut source,
        json!({"cmd": "add_parameter", "name": "Extra", "expression": "1 mm"}),
    );
    write_source(&dir, &source);
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": linked.to_string(), "base": base(&dir)}),
    );
    assert_eq!(reply["updated"], json!([linked.to_string()]), "{reply}");
    assert!(
        doc.feature(coupling).is_some(),
        "the motion link's uid stays"
    );
    assert_eq!(feature(&doc, linked, "Joint1"), joint);
    assert_eq!(own_tx(&doc, occurrence, joint), Some(100.0));
    assert_near(
        at(&doc, occurrence, linked, "Cage"),
        [50.0, 20.0, 10.0],
        "still followed",
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_drive_saved_in_the_file_moves_no_link() {
    // Inserted from a file saved driven: at rest.
    let dir = saved("2695-rest", Some(120.0));
    let mut doc = Document::new(MockKernel::default());
    let (linked, occurrence) = insert(&mut doc, &dir, json!({}));
    assert_near(
        at(&doc, occurrence, linked, "Slide"),
        [0.0, 0.0, 10.0],
        "Slide",
    );
    assert_near(
        at(&doc, occurrence, linked, "Cage"),
        [0.0, 20.0, 10.0],
        "Cage",
    );
    let joint = doc
        .feature(feature(&doc, linked, "Joint1"))
        .unwrap()
        .clone();
    let FeatureDef::Joint(def) = &joint.def else {
        panic!("Joint1 is not a joint")
    };
    assert!(def.position.is_empty(), "driven");
    assert_eq!(def.start.get(&Motion::Tx), Some(&0.0));

    // The file driven again and read again: still at rest.
    write_source(&dir, &slide(Some(200.0)));
    run(
        &mut doc,
        json!({"cmd": "update_link", "component": linked.to_string(), "base": base(&dir)}),
    );
    assert_near(
        at(&doc, occurrence, linked, "Slide"),
        [0.0, 0.0, 10.0],
        "Slide after",
    );
    assert_near(
        at(&doc, occurrence, linked, "Cage"),
        [0.0, 20.0, 10.0],
        "Cage after",
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_insert_in_a_row_takes_its_bodies_limits_and_visibility() {
    let dir = saved("2695-row", None);
    let mut doc = Document::new(MockKernel::default());
    let (short, _) = insert(&mut doc, &dir, json!({}));
    let (long, _) = insert(&mut doc, &dir, json!({"config": "L450"}));
    assert_ne!(short, long);
    // Named after the file, the second after its row too.
    assert_eq!(doc.assembly().name(short), "slide");
    assert_eq!(doc.assembly().name(long), "slide (L450)");
    assert_eq!(travel(&doc, short), 300.0);
    assert_eq!(travel(&doc, long), 400.0);
    assert!(!visible(&doc, made(&doc, short, "Ball")));
    assert!(visible(&doc, made(&doc, long, "Ball")));
    // The rows' bodies differ in size: the mock kernel's linked bodies keep
    // no size, so the UI test ui-macos-linked-subassembly-row checks their
    // volumes with the real kernel.

    // The queries: the options of the one, none of the other.
    let options = listed(&doc, long)["link_options"].clone();
    assert_eq!(options["config"], "L450", "{options}");
    assert_eq!(options["row"], "L450", "{options}");
    assert_eq!(options["error"], Value::Null, "{options}");
    // Only these rows: its rows are no presets (mitcad#2691).
    assert_eq!(options["closed"], true, "{options}");
    assert_eq!(listed(&doc, short)["link_options"], Value::Null);
    let configure = query(
        &doc,
        json!({"query": "configure", "component": long.to_string()}),
    );
    assert_eq!(configure["rows"], json!(["L350", "L450"]), "{configure}");
    assert_eq!(configure["config"], "L450");
    assert_eq!(configure["default_row"], "L350");
    assert_eq!(configure["closed"], true);
    // Another row tried: nothing changes.
    let tried = query(
        &doc,
        json!({"query": "configure", "component": long.to_string(), "config": "L350"}),
    );
    assert_eq!(tried["row"], "L350", "{tried}");
    assert_eq!(travel(&doc, long), 400.0);
    let parts = query(
        &doc,
        json!({"query": "link_parts", "path": "slide.mitcad", "base": base(&dir)}),
    );
    assert_eq!(parts["rows"], json!(["L350", "L450"]), "{parts}");
    assert_eq!(parts["default_row"], "L350");
    assert_eq!(parts["closed"], true);
    // An unknown row: refused with the rows.
    let refused = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "slide.mitcad", "base": base(&dir),
               "config": "L999"}),
    )
    .unwrap_err();
    assert!(
        refused.contains("L999") && refused.contains("L450"),
        "{refused}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn two_inserts_in_one_row_share_a_component() {
    let dir = saved("2695-share", None);
    let mut doc = Document::new(MockKernel::default());
    let (first, one) = insert(&mut doc, &dir, json!({"config": "L450"}));
    let (second, two) = insert(
        &mut doc,
        &dir,
        json!({"config": "L450", "transform": {"translation": [0, 200, 0]}}),
    );
    assert_eq!(first, second);
    assert_ne!(one, two);
    assert_eq!(doc.assembly().occurrences_of(first).count(), 2);
    let (other, _) = insert(&mut doc, &dir, json!({"config": "L350"}));
    assert_ne!(other, first);
    assert_eq!(doc.assembly().name(other), "slide (L350)");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn other_options_update_the_tree_in_place() {
    let dir = saved("2695-change", None);
    let mut doc = Document::new(MockKernel::default());
    let (linked, occurrence) = insert(&mut doc, &dir, json!({"config": "L450"}));
    let joint = feature(&doc, linked, "Joint1");
    let ball = made(&doc, linked, "Ball");
    doc.set_occurrence_flexible(occurrence, true).unwrap();
    run(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "occurrence": occurrence.to_string(),
               "values": {"tx": 350}}),
    );
    let reply = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": "slide", "config": "L350"}),
    );
    assert_eq!(reply["refused"], Value::Null, "{reply}");
    assert_eq!(reply["component"], json!(linked.to_string()));
    assert_eq!(doc.undo_label(), Some("Change Options of slide"));
    // In place: the same joint and parts; the own value within the new
    // limits; the Ball hidden as the row has it.
    assert_eq!(feature(&doc, linked, "Joint1"), joint);
    assert_eq!(made(&doc, linked, "Ball"), ball);
    assert_eq!(travel(&doc, linked), 300.0);
    assert_eq!(own_tx(&doc, occurrence, joint), Some(300.0));
    assert!(!visible(&doc, ball));
    assert_eq!(listed(&doc, linked)["link_options"]["row"], "L350");
    // A null drops an own value; none to drop is no error.
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": "slide",
               "parameters": {"Pituus": null}}),
    );
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(travel(&doc, linked), 400.0);
    assert!(visible(&doc, ball));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_joint_of_the_parent_on_a_part_holds_through_other_options() {
    let dir = saved("2695-parent", None);
    let mut doc = Document::new(MockKernel::default());
    let (linked, occurrence) = insert(&mut doc, &dir, json!({"config": "L450"}));
    doc.set_occurrence_flexible(occurrence, true).unwrap();
    doc.set_occurrence_grounded(occurrence, true).unwrap();
    let slide_part = made(&doc, linked, "Slide");
    let held = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "ball",
               "a": {"occurrence": format!("{occurrence}/{slide_part}"),
                     "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [15, 0, 10]}}}),
    );
    assert_eq!(held["solved"], true, "{held}");
    let held: FeatureUid = held["uid"].as_str().unwrap().parse().unwrap();
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": "slide", "config": "L350"}),
    );
    assert!(doc.feature(held).is_some());
    assert_eq!(made(&doc, linked, "Slide"), slide_part);
    assert_near(
        at(&doc, occurrence, linked, "Slide"),
        [15.0, 0.0, 10.0],
        "held",
    );
    assert_near(
        at(&doc, occurrence, linked, "Cage"),
        [7.5, 20.0, 10.0],
        "followed",
    );
    let joints = query(&doc, json!({"query": "joints"}));
    for j in joints["joints"].as_array().unwrap() {
        assert_eq!(j["solved"], true, "{joints}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_bound_value_follows_the_parameter_and_one_outside_the_table_errs() {
    let dir = saved("2695-bound", None);
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Drawer", "expression": "350 mm"}),
    );
    let (linked, _) = insert(&mut doc, &dir, json!({"parameters": {"Pituus": "Drawer"}}));
    let ball = made(&doc, linked, "Ball");
    let joint = feature(&doc, linked, "Joint1");
    assert!(!visible(&doc, ball));
    assert_eq!(travel(&doc, linked), 300.0);
    let options = listed(&doc, linked)["link_options"].clone();
    assert_eq!(
        options["parameters"],
        json!({"Pituus": "Drawer"}),
        "{options}"
    );
    assert_eq!(options["row"], "L350");

    // The parameter changed: the tree follows in that undo step.
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Drawer", "expression": "450 mm"}),
    );
    assert!(visible(&doc, ball));
    assert_eq!(
        travel(&doc, linked),
        400.0,
        "the row's other parameters go with it"
    );
    assert_eq!(feature(&doc, linked, "Joint1"), joint);
    assert_eq!(listed(&doc, linked)["link_options"]["row"], "L450");

    // A value of no row: the change goes through, the tree stays as it
    // was, the options give the closed table's rule.
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Drawer", "expression": "400 mm"}),
    );
    assert_eq!(
        doc.parameters()
            .find("Drawer")
            .and_then(|id| doc.parameters().value(id)),
        Some(400.0)
    );
    assert!(visible(&doc, ball));
    assert_eq!(travel(&doc, linked), 400.0);
    let error = listed(&doc, linked)["link_options"]["error"].clone();
    assert!(error.as_str().is_some_and(|e| !e.is_empty()), "{error}");
    let configure = query(
        &doc,
        json!({"query": "configure", "component": linked.to_string()}),
    );
    assert_eq!(configure["error"], error, "{configure}");

    // Back to a row: read again, the error gone.
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Drawer", "expression": "350 mm"}),
    );
    assert!(!visible(&doc, ball));
    assert_eq!(listed(&doc, linked)["link_options"]["error"], Value::Null);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn renaming_a_parent_parameter_preserves_linked_options() {
    let dir = saved("2754-renamed-option", None);
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Drawer", "expression": "300 mm"}),
    );
    let (linked, _) = insert(
        &mut doc,
        &dir,
        json!({"parameters": {"Pituus": "Length = Drawer + 50 mm"}}),
    );
    assert_eq!(travel(&doc, linked), 300.0);
    run(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "Drawer", "new_name": "Cabinet"}),
    );
    let options = listed(&doc, linked)["link_options"].clone();
    assert_eq!(options["error"], Value::Null);
    assert_eq!(
        options["parameters"],
        json!({"Pituus": "Length = Cabinet + 50 mm"})
    );
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Cabinet", "expression": "400 mm"}),
    );
    assert_eq!(travel(&doc, linked), 400.0);
    assert!(visible(&doc, made(&doc, linked, "Ball")));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_linked_option_recovers_at_its_previous_value() {
    let dir = saved("2754-recovered-option", None);
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Divisor", "expression": "1", "unit": ""}),
    );
    let (linked, _) = insert(
        &mut doc,
        &dir,
        json!({"parameters": {"Pituus": "350 mm / Divisor"}}),
    );
    let joint = feature(&doc, linked, "Joint1");
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Divisor", "expression": "0"}),
    );
    assert!(listed(&doc, linked)["link_options"]["error"].is_string());
    assert_eq!(travel(&doc, linked), 300.0);
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Divisor", "expression": "1"}),
    );
    assert_eq!(listed(&doc, linked)["link_options"]["error"], Value::Null);
    assert_eq!(feature(&doc, linked, "Joint1"), joint);
    assert_eq!(travel(&doc, linked), 300.0);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The slide whose row L450 has no Joint1 (mitcad#4253): Joint1 and the
/// motion link on it suppressed while Pituus is over 400 mm.
fn slide_lacking_joint1_in_l450() -> Document<MockKernel> {
    let mut doc = slide(None);
    let link = doc
        .features()
        .find(|f| matches!(f.def, FeatureDef::MotionLink(_)))
        .expect("the motion link")
        .uid;
    let joint = doc
        .features()
        .find(|f| f.name == "Joint1")
        .expect("Joint1")
        .uid;
    for uid in [link, joint] {
        run(
            &mut doc,
            json!({"cmd": "suppress_feature", "uid": uid.to_string(),
                   "expression": "Pituus > 400 mm"}),
        );
    }
    doc
}

/// The lines of a reply's `key` that drop a placement's own value.
fn dropped_lines(reply: &Value, key: &str) -> Vec<String> {
    reply[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|line| line.contains("its own value of"))
        .map(str::to_owned)
        .collect()
}

/// The slide inserted in L350 into `doc`, flexible, its Joint1 driven to
/// 100 mm as the placement's own value: the component, the occurrence and
/// the joint.
fn flexible_in_l350(
    doc: &mut Document<MockKernel>,
    dir: &Path,
    more: Value,
) -> (ComponentUid, OccurrenceUid, FeatureUid) {
    let (linked, occurrence) = insert(doc, dir, more);
    let joint = feature(doc, linked, "Joint1");
    doc.set_occurrence_flexible(occurrence, true).unwrap();
    run(
        doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "occurrence": occurrence.to_string(),
               "values": {"tx": 100}}),
    );
    assert_eq!(own_tx(doc, occurrence, joint), Some(100.0));
    (linked, occurrence, joint)
}

#[test]
fn a_dropped_own_value_is_reported_by_edit_options_and_a_parameter_edit() {
    let dir = mitcad_model::testing::unique_temp_dir("4253-dropped");
    write_source(&dir, &slide_lacking_joint1_in_l450());

    // Edit Options: the row without the joint drops the placement's own
    // value of it, and the answer says so.
    let mut doc = Document::new(MockKernel::default());
    let (_, occurrence, joint) = flexible_in_l350(&mut doc, &dir, json!({"config": "L350"}));
    let reply = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": "slide", "config": "L450"}),
    );
    assert_eq!(reply["refused"], Value::Null, "{reply}");
    assert!(doc.feature(joint).is_none(), "the row has no Joint1");
    assert_eq!(own_tx(&doc, occurrence, joint), None);
    let by_options = dropped_lines(&reply, "link_messages");
    assert_eq!(by_options.len(), 1, "{reply}");
    assert!(
        by_options[0].contains("its own value of Joint1 is dropped"),
        "{by_options:?}"
    );
    // Undone: the value is back, and the undo says nothing of it.
    let undone = run(&mut doc, json!({"cmd": "undo"}));
    assert!(undone.get("link_messages").is_none(), "{undone}");
    assert_eq!(own_tx(&doc, occurrence, joint), Some(100.0));

    // The bound parameter changed to the row without the joint: the same
    // line in the parameter edit's answer.
    let mut bound = Document::new(MockKernel::default());
    run(
        &mut bound,
        json!({"cmd": "add_parameter", "name": "Drawer", "expression": "350 mm"}),
    );
    let (linked, occurrence, joint) = flexible_in_l350(
        &mut bound,
        &dir,
        json!({"parameters": {"Pituus": "Drawer"}}),
    );
    let reply = run(
        &mut bound,
        json!({"cmd": "set_parameter", "name": "Drawer", "expression": "450 mm"}),
    );
    assert_eq!(listed(&bound, linked)["link_options"]["row"], "L450");
    assert!(bound.feature(joint).is_none(), "the row has no Joint1");
    assert_eq!(
        dropped_lines(&reply, "link_messages"),
        by_options,
        "{reply}"
    );
    // Back in the row with the joint: nothing is dropped, no line.
    let reply = run(
        &mut bound,
        json!({"cmd": "set_parameter", "name": "Drawer", "expression": "350 mm"}),
    );
    assert!(reply.get("link_messages").is_none(), "{reply}");
    assert_eq!(own_tx(&bound, occurrence, joint), None);

    // Update Link gives the same line when the file loses the joint.
    let mut updated = Document::new(MockKernel::default());
    flexible_in_l350(&mut updated, &dir, json!({"config": "L350"}));
    let mut source = slide_lacking_joint1_in_l450();
    let gone: Vec<FeatureUid> = source
        .features()
        .filter(|f| matches!(f.def, FeatureDef::MotionLink(_)) || f.name == "Joint1")
        .map(|f| f.uid)
        .collect();
    for uid in gone.iter().rev() {
        run(
            &mut source,
            json!({"cmd": "delete_feature", "uid": uid.to_string()}),
        );
    }
    write_source(&dir, &source);
    let reply = run(
        &mut updated,
        json!({"cmd": "update_link", "component": "slide", "base": base(&dir)}),
    );
    assert_eq!(dropped_lines(&reply, "messages"), by_options, "{reply}");
    std::fs::remove_dir_all(dir).unwrap();
}
