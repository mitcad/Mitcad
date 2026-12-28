// SPDX-License-Identifier: MIT
//! A design whose root holds nothing but one component, linked with the
//! sketch it shows (mitcad#7255), with the mock kernel: its threaded rod
//! comes in in that component's coordinates, and so do the thread its body
//! records and the direction it is printed in, wherever the root places the
//! component. Beside its tapped hole it is a threaded joint; a link made
//! before takes both when its unchanged file is next read, and a print
//! direction set here stays. The volumes with the kernel are
//! `cli.interference_cosmetic_threads`.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::assembly::inverse;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{
    Document, FeatureStatus, FileFormat, InsertOptions, PrintDown, PrintOrientation,
};
use mitcad_model_api::DocumentApi;

/// What the plate and the rod share by the mock's boxes, mm³: the mock
/// reads a linked body from its data with a box from the origin to 10, 10,
/// 10 whatever the body, 5 of its height in the plate. So the boxes always
/// overlap here, and where the thread lies tells a joint from a clash.
const OVERLAP: f64 = 10.0 * 10.0 * 5.0;

/// The direction the rod is printed in, in its component.
const DOWN: [f64; 3] = [1.0, 0.0, 0.0];

/// The mock with the plate's top as a plane, which the hole is put on, and
/// the rod's side about its real axis (the mock's own is the middle of the
/// rod's box, off the hole's): the design that links the rod evaluates its
/// design again.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_interferences.set(true);
    kernel.rings_take_overlaps.set(true);
    kernel.box_faces.set(true);
    kernel.face_cylinders.borrow_mut().insert(
        "F2:side0".to_owned(),
        Cylinder {
            axis: Axis {
                origin: [0.0, 0.0, -10.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 5.0,
            length: 20.0,
            internal: false,
        },
    );
    kernel
}

/// Away from the root's origin, the rod's Z along the root's X.
fn away() -> Transform {
    Transform::translation([30.0, -12.0, 8.0]).after(
        &Transform::rotation([0.0; 3], [0.0, 1.0, 0.0], std::f64::consts::FRAC_PI_2).unwrap(),
    )
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// Runs `definition` as the feature `uid`, which must build.
fn add(doc: &mut Document<MockKernel>, uid: &str, definition: Value) {
    let added = command(doc, json!({"cmd": "add_feature", "def": definition}));
    assert_eq!(added["uid"], uid);
    assert_eq!(
        doc.status(uid.parse().unwrap()),
        Some(&FeatureStatus::Ok),
        "{added}"
    );
}

/// `rod.mitcad` in `dir`: a new design whose one component, placed at
/// `place`, holds a sketch no feature uses, which is shown (F1), and a rod
/// 10 across and 20 long about its Z (F2) with a cosmetic thread (F3).
fn save_rod(dir: &Path, place: Transform) {
    let mut design = Document::new_design(kernel());
    let sketch = command(&mut design, json!({"cmd": "sketch.create", "plane": "xy"}));
    assert_eq!(sketch["uid"], "F1");
    command(
        &mut design,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [30, 0]}),
    );
    add(
        &mut design,
        "F2",
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10, "height": 20,
               "symmetric": true, "operation": "new_body"}),
    );
    add(
        &mut design,
        "F3",
        json!({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side0"}],
               "thread": {"designation": "M10x1.5", "class": "6g"}}),
    );
    command(
        &mut design,
        json!({"cmd": "set_print_orientation", "uid": "F2.b0", "down": DOWN}),
    );
    let only = design
        .assembly()
        .children(ComponentUid::ROOT)
        .next()
        .expect("a new design has one component")
        .uid;
    design.set_occurrence_transform(only, place, false).unwrap();
    design
        .save_file(&dir.join("rod.mitcad"), FileFormat::Auto)
        .unwrap();
}

/// A 40 x 40 x 5 plate with a tapped M10x1.5 6H hole at its middle, and the
/// rod's design linked beside it; the rod's body. An insert places the one
/// component where its design's root does (`place`) and moves it from there:
/// here back to the origin, where the rod is in the hole.
fn joint(dir: &Path, place: &Transform) -> (Document<MockKernel>, BodyUid) {
    let mut doc = Document::new(kernel());
    add(
        &mut doc,
        "F1",
        json!({"type": "box", "plane": "xy", "corner": [-20, -20], "length": 40, "width": 40,
               "height": 5, "operation": "new_body"}),
    );
    add(
        &mut doc,
        "F2",
        json!({"type": "hole", "diameter": 8.5, "extent": {"type": "through_all"},
               "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": [[0, 0, 5]]},
               "thread": {"designation": "M10x1.5", "class": "6H"}}),
    );
    let options = InsertOptions {
        link: true,
        transform: inverse(place),
        base: Some(dir.to_path_buf()),
        ..InsertOptions::default()
    };
    let (linked, _) = doc.insert_component("rod.mitcad", &options).unwrap();
    let link = doc
        .assembly()
        .component(linked)
        .and_then(|c| c.link.clone())
        .expect("a linked component");
    let references = link.references.expect("linked with its sketch");
    assert!(references.top, "linked as its one component");
    assert_eq!(references.items.len(), 1);
    let bodies = doc.component_bodies(linked);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    (doc, bodies[0])
}

/// The one pair of the interference check.
fn pair(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "interference"}).to_string())
        .unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(answer["pairs"].as_array().unwrap().len(), 1, "{answer}");
    let pair = answer["pairs"][0].clone();
    let volume = pair["volume"].as_f64().unwrap();
    assert!((volume - OVERLAP).abs() < 1e-6, "{pair}");
    pair
}

fn is_threaded_joint(doc: &Document<MockKernel>) {
    let pair = pair(doc);
    assert_eq!(pair["kind"], "thread", "{pair}");
    assert_eq!(pair["remaining_volume"], 0.0, "{pair}");
    assert_eq!(pair["threads"].as_array().unwrap().len(), 1, "{pair}");
    assert_eq!(pair["threads"][0]["status"], "matching", "{pair}");
    assert_eq!(pair["threads"][0]["external"]["designation"], "M10x1.5");
    assert!(pair.get("diagnostics").is_none(), "{pair}");
}

fn is_printed(doc: &Document<MockKernel>, body: BodyUid, wanted: [f64; 3]) {
    match doc.print_orientation(body) {
        Some(PrintOrientation::Down(down)) => assert!(
            mitcad_vec3::distance(down, wanted) < 1e-9,
            "{down:?}, not {wanted:?}"
        ),
        other => panic!("not a direction: {other:?}"),
    }
}

#[test]
fn a_linked_rod_is_a_threaded_joint_wherever_its_design_places_its_component() {
    for (name, place) in [
        ("placed-rod-at-origin", Transform::IDENTITY),
        ("placed-rod-away", away()),
    ] {
        let dir = mitcad_model::testing::unique_temp_dir(name);
        std::fs::create_dir_all(&dir).unwrap();
        save_rod(&dir, place);
        let (doc, rod) = joint(&dir, &place);
        is_threaded_joint(&doc);
        is_printed(&doc, rod, DOWN);
        mitcad_model::testing::remove_temp(&dir);
    }
}

/// The document as it was linked before: the rod's thread and print
/// direction where its design's root has them, the direction set here
/// instead when `set` is given.
fn linked_before(
    doc: &Document<MockKernel>,
    rod: BodyUid,
    set: Option<[f64; 3]>,
) -> Document<MockKernel> {
    let mut state = doc.state().clone();
    for feature in &mut state.features {
        if let FeatureDef::Base(base) = &mut Arc::make_mut(feature).def {
            for source in base.bodies.iter_mut().filter_map(|b| b.source.as_mut()) {
                let threads = source.threads.as_mut().expect("a record of its threads");
                threads.revision = 3;
                assert_eq!(threads.cosmetic.len(), 1);
                threads.cosmetic[0] = threads.cosmetic[0].placed(&away()).unwrap();
            }
        }
    }
    let attributes = state.body_attributes.get_mut(&rod).unwrap();
    attributes.print_down = PrintDown::of(set.unwrap_or_else(|| away().apply_vector(DOWN)));
    let mut old = Document::from_state(kernel(), state);
    old.recompute();
    old
}

#[test]
fn a_link_made_before_takes_the_thread_and_the_print_direction_once() {
    let dir = mitcad_model::testing::unique_temp_dir("placed-rod-before");
    std::fs::create_dir_all(&dir).unwrap();
    save_rod(&dir, away());
    let (doc, rod) = joint(&dir, &away());

    let mut old = linked_before(&doc, rod, None);
    let before = pair(&old);
    assert_eq!(before["kind"], "solid", "{before}");
    is_printed(&old, rod, [0.0, 0.0, -1.0]);
    let messages = old.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
    is_threaded_joint(&old);
    is_printed(&old, rod, DOWN);

    // A direction set on the body here stays, and so does the one the older
    // link took, set here since: the design read again, its component
    // placed elsewhere, turned as before.
    let set = [0.0, 1.0, 0.0];
    let mut own = linked_before(&doc, rod, Some(set));
    own.update_links(Some(&dir)).unwrap();
    is_threaded_joint(&own);
    is_printed(&own, rod, set);
    command(
        &mut old,
        json!({"cmd": "set_print_orientation", "uid": rod, "down": [0, 0, -1]}),
    );
    save_rod(&dir, Transform::translation([0.0, 0.0, 5.0]).after(&away()));
    let messages = old.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 1, "{messages:?}");
    is_threaded_joint(&old);
    is_printed(&old, rod, [0.0, 0.0, -1.0]);
    mitcad_model::testing::remove_temp(&dir);
}
