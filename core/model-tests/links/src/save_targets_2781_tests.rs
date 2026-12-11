// SPDX-License-Identifier: MIT
//! Design presets and save targets with a shared source (mitcad#2781),
//! with the mock kernel:
//!
//! - two assemblies share the drawer slide of `link_tree_options_tests`:
//!   the first, an Assembly preset, places it twice, moves one placement to
//!   another row and drives the other's slider; saving it leaves the
//!   slide's file as it was, and both placements, the second assembly and
//!   the file read back as they were made;
//! - an assembly cut machines one placement of a linked part only after
//!   the Assembly preset's root is allowed sketches and machining; the
//!   permission is saved with the assembly, the part's file and another
//!   assembly that links it stay as they were;
//! - Edit in Place is refused, in words, for a configured flat component
//!   and for the root of a configured linked subassembly: the user edits
//!   the placement's options, or opens the shared source;
//! - Save Component as Design brings the parameters a nested link's
//!   options are bound to, so the new design reads the link in the same
//!   values and follows the parameter.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::expr::LengthUnit;
use mitcad_model::features::{SketchPlane, ValueInput};
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::policy::{DesignPreset, Policy};
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions, SaveComponentOptions};
use mitcad_model_api::{DocumentApi, begin_edit_in_place};

use crate::link_tree_options_tests::{feature, insert, listed, own_tx, saved, travel};

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    let answer = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The design file at `path` opened as the application opens it: read,
/// its links followed from its folder, computed.
fn open(path: &Path, kernel: MockKernel) -> Document<MockKernel> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, kernel).unwrap();
    doc.update_links(path.parent()).unwrap();
    doc.recompute();
    doc.mark_saved();
    doc
}

/// A new design of the Assembly preset: the root alone, active, taking
/// components only.
fn assembly(kernel: MockKernel) -> Document<MockKernel> {
    let doc =
        Document::new_design_from_preset(kernel, LengthUnit::Millimetre, DesignPreset::Assembly);
    assert_eq!(doc.active_component(), ComponentUid::ROOT);
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::ASSEMBLY);
    doc
}

/// The component an occurrence places.
fn placed(doc: &Document<MockKernel>, occurrence: OccurrenceUid) -> ComponentUid {
    doc.assembly()
        .occurrence(occurrence)
        .unwrap_or_else(|| panic!("no occurrence {occurrence}"))
        .component
}

#[test]
fn holder_operations_on_a_shared_slide_change_only_the_assembly_being_edited() {
    let dir = saved("2781-two-assemblies", None);
    let source = dir.join("slide.mitcad");
    let before = std::fs::read(&source).unwrap();

    // The first assembly places the slide twice in its row L450.
    let mut first = assembly(MockKernel::default());
    let (long, one) = insert(&mut first, &dir, json!({"config": "L450"}));
    let (again, other) = insert(
        &mut first,
        &dir,
        json!({"config": "L450", "transform": {"translation": [0, 200, 0]}}),
    );
    assert_eq!(long, again, "one row, one shared component");
    assert_eq!(travel(&first, long), 400.0);

    // A flexible placement's own slider position is the holder's.
    let joint = feature(&first, long, "Joint1");
    first.set_occurrence_flexible(one, true).unwrap();
    run(
        &mut first,
        json!({"cmd": "drive_joint", "joint": "Joint1", "occurrence": one.to_string(),
               "values": {"tx": 350}}),
    );
    assert_eq!(own_tx(&first, one, joint), Some(350.0));

    // The other placement alone takes the row L350 (the occurrence scope).
    let changed = run(
        &mut first,
        json!({"cmd": "set_component_parameters", "occurrence": other.to_string(),
               "config": "L350"}),
    );
    let other: OccurrenceUid = changed["occurrence"]
        .as_str()
        .unwrap_or_else(|| panic!("{changed}"))
        .parse()
        .unwrap();
    let short = placed(&first, other);
    assert_ne!(short, long, "{changed}");
    assert_eq!(placed(&first, one), long);
    assert_eq!(travel(&first, short), 300.0);
    assert_eq!(travel(&first, long), 400.0);
    assert_eq!(own_tx(&first, one, joint), Some(350.0));
    assert_eq!(std::fs::read(&source).unwrap(), before);

    // The second assembly links the slide in its default row.
    let mut second = Document::new(MockKernel::default());
    let (plain, _) = insert(&mut second, &dir, json!({}));
    assert_eq!(travel(&second, plain), 300.0);
    let second_path = dir.join("second.mitcad");
    second.save_file(&second_path, FileFormat::Single).unwrap();

    // The holder's Save writes the holder only.
    let first_path = dir.join("first.mitcad");
    first.save_file(&first_path, FileFormat::Single).unwrap();
    assert_eq!(
        std::fs::read(&source).unwrap(),
        before,
        "saving the assembly leaves the shared slide's file as it was"
    );

    // Closed and opened again: both placements as they were made, the
    // preset's policy kept, the second assembly and the file unchanged.
    let reopened = open(&first_path, MockKernel::default());
    assert_eq!(reopened.policy(ComponentUid::ROOT), Policy::ASSEMBLY);
    let (long, short) = (placed(&reopened, one), placed(&reopened, other));
    assert_ne!(long, short);
    assert_eq!(travel(&reopened, long), 400.0);
    assert_eq!(travel(&reopened, short), 300.0);
    assert_eq!(own_tx(&reopened, one, joint), Some(350.0));
    assert_eq!(own_tx(&reopened, other, joint), None);
    let reopened_second = open(&second_path, MockKernel::default());
    assert_eq!(travel(&reopened_second, plain), 300.0);
    assert_eq!(std::fs::read(&source).unwrap(), before);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The mock cuts only what the tool overlaps by its bounds.
fn cutting_kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.cuts_by_bounds.set(true);
    kernel
}

/// A block of 10 × 10 × 5 at the origin in the active component.
fn plate_block(doc: &mut Document<MockKernel>) {
    doc.add_feature(
        &def(json!({"type": "box", "plane": "xy", "corner": [0, 0],
                    "length": 10, "width": 10, "height": 5, "operation": "new_body"})),
        None,
    )
    .unwrap();
}

/// An assembly cut of a 4 × 4 square at (3, 3) in the root's XY plane,
/// 10 mm up, machining the placement `occurrence` of `component` only.
fn cut_one(
    doc: &mut Document<MockKernel>,
    component: ComponentUid,
    occurrence: OccurrenceUid,
) -> Value {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [3.0, 3.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    json!({"type": "extrude",
        "profiles": [{"sketch": sketch, "region": region}],
        "extent": {"type": "distance", "distance": 10}, "operation": "cut",
        "cut_scope": {"context": {"component": "C0", "occurrence": ""},
            "targets": {"type": "explicit",
                "included": [{"component": component, "occurrence": occurrence.to_string()}]}}})
}

#[test]
fn machining_one_placement_is_the_assembly_s_and_needs_its_permission() {
    let dir = mitcad_model::testing::unique_temp_dir("2781-machining");
    let plate = dir.join("plate.mitcad");
    let mut part = Document::new(cutting_kernel());
    plate_block(&mut part);
    part.save_file(&plate, FileFormat::Single).unwrap();
    let before = std::fs::read(&plate).unwrap();
    let options = InsertOptions {
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };

    // The first assembly places the plate twice.
    let mut first = assembly(cutting_kernel());
    let (component, one) = first
        .insert_component(plate.to_str().unwrap(), &options)
        .unwrap();
    let two = first
        .copy_occurrence(one, Some(Transform::translation([100.0, 0.0, 0.0])))
        .unwrap();

    // The Assembly preset's root takes no sketch or machining until the
    // assembly allows it (the application offers that at the first one).
    // The policy is checked while a JSON command runs.
    let refused = first
        .command(&json!({"cmd": "sketch.create", "plane": "xy"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("does not allow sketches"), "{refused}");
    run(
        &mut first,
        json!({"cmd": "set_policy", "component": "C0",
               "policy": {"sketches": true, "features": true}}),
    );
    // Allowed now, by the same command.
    run(&mut first, json!({"cmd": "sketch.create", "plane": "xy"}));
    let value = cut_one(&mut first, component, one);
    let cut = first.add_feature(&def(value), None).unwrap().uid;
    let machined = first.machined_occurrences().at(&[one]).expect("machined");
    assert_eq!(machined.cuts, vec![cut]);
    assert!(first.machined_occurrences().at(&[two]).is_none());

    // Another assembly links the same plate.
    let mut second = Document::new(cutting_kernel());
    second
        .insert_component(plate.to_str().unwrap(), &options)
        .unwrap();
    let second_path = dir.join("second.mitcad");
    second.save_file(&second_path, FileFormat::Single).unwrap();

    // Saved: the plate's file as it was; opened again, the permission and
    // the one machined placement kept, the other assembly without a cut.
    let first_path = dir.join("first.mitcad");
    first.save_file(&first_path, FileFormat::Single).unwrap();
    assert_eq!(std::fs::read(&plate).unwrap(), before);
    let reopened = open(&first_path, cutting_kernel());
    let root = reopened.policy(ComponentUid::ROOT);
    assert!(
        root.sketches && root.features && root.components,
        "{root:?}"
    );
    let machined = reopened
        .machined_occurrences()
        .at(&[one])
        .expect("machined");
    assert_eq!(machined.cuts, vec![cut]);
    assert!(reopened.machined_occurrences().at(&[two]).is_none());
    let reopened_second = open(&second_path, cutting_kernel());
    assert!(reopened_second.machined_occurrences().is_empty());
    for body in reopened_second.bodies() {
        assert!(
            !body.shape.history.starts_with("cut("),
            "the other assembly is not machined"
        );
    }
    let reopened_part = open(&plate, cutting_kernel());
    for body in reopened_part.bodies() {
        assert!(
            !body.shape.history.starts_with("cut("),
            "the part opens without the cut"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// A design without components whose block is `Length` wide: inserted
/// with `parameters`, a configured flat component.
fn board(path: &Path) {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Length", "expression": "100 mm"}),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("Length".into()),
            &num(10.0),
        )
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    std::fs::write(path, doc.to_json()).unwrap();
}

#[test]
fn edit_in_place_on_a_configured_link_is_refused_in_words() {
    let dir = saved("2781-configured-in-place", None);
    board(&dir.join("board.mitcad"));
    let mut holder = assembly(MockKernel::default());
    // The root of a configured linked subassembly.
    let (tree, _) = insert(&mut holder, &dir, json!({"config": "L450"}));
    // A configured flat component.
    let (flat, _) = insert(
        &mut holder,
        &dir,
        json!({"path": "board.mitcad", "parameters": {"Length": "200 mm"}}),
    );
    assert_ne!(tree, flat);
    for (component, file) in [(tree, "slide.mitcad"), (flat, "board.mitcad")] {
        let path = dir.join(file);
        let mut linked = open(&path, MockKernel::default());
        let request = json!({"component": component.to_string(), "holder": "holder.mitcad"});
        let refused = begin_edit_in_place(&mut linked, &holder, &request.to_string())
            .unwrap_err()
            .to_string();
        assert!(
            refused.contains("is linked with options")
                && refused.contains("open the shared source design"),
            "{file}: {refused}"
        );
        assert!(linked.in_place_mode().is_none(), "{file}");
        assert!(!linked.is_modified(), "{file}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_component_saved_as_a_design_keeps_the_parameter_its_link_is_bound_to() {
    let dir = saved("2781-save-component", None);
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Drawer", "expression": "450 mm"}),
    );
    let (cabinet, _) = doc
        .create_component(Some("Cabinet"), Transform::IDENTITY, true)
        .unwrap();
    let (linked, occurrence) = insert(&mut doc, &dir, json!({"parameters": {"Pituus": "Drawer"}}));
    assert_eq!(
        doc.assembly().occurrence(occurrence).unwrap().parent,
        cabinet
    );
    assert_eq!(travel(&doc, linked), 400.0);

    let path = dir.join("cabinet.mitcad");
    doc.save_component_as_design(
        cabinet,
        &path,
        &SaveComponentOptions {
            base: Some(dir.clone()),
            ..SaveComponentOptions::default()
        },
    )
    .unwrap();

    // Opened on its own and its link read again: the parameter came along
    // with its value, and the link is read in it.
    let mut design = open(&path, MockKernel::default());
    let drawer = design
        .parameters()
        .find("Drawer")
        .expect("the parameter the option is bound to comes along");
    assert_eq!(design.parameters().value(drawer), Some(450.0));
    let slide = design
        .assembly()
        .components
        .iter()
        .find(|c| {
            c.link
                .as_ref()
                .and_then(|l| l.tree.as_ref())
                .is_some_and(|t| t.options.is_some())
        })
        .expect("the slide linked with its options")
        .uid;
    let options = listed(&design, slide)["link_options"].clone();
    assert_eq!(
        options["parameters"],
        json!({"Pituus": "Drawer"}),
        "{options}"
    );
    assert_eq!(options["error"], Value::Null, "{options}");
    assert_eq!(travel(&design, slide), 400.0);
    design.update_links(Some(&dir)).unwrap();
    assert_eq!(listed(&design, slide)["link_options"]["error"], Value::Null);

    // The parameter changed there: the link follows it.
    run(
        &mut design,
        json!({"cmd": "set_parameter", "name": "Drawer", "expression": "350 mm"}),
    );
    assert_eq!(travel(&design, slide), 300.0);
    std::fs::remove_dir_all(dir).unwrap();
}
