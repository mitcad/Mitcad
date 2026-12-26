// SPDX-License-Identifier: MIT
//! Rectangular Pattern of components with Distance Type To Object
//! (mitcad#6559, GitHub mitcad/Mitcad#1914): measured from a face of the
//! occurrence it repeats (`from_occurrence`) to a plane, a point or a face
//! anywhere in the assembly (`to_occurrence`), the copies spread evenly and
//! spaced again when the object, the component's size or the quantity
//! changes. With the mock kernel, whose box faces lie on their bounds
//! (`side1` the +X side, `side3` the -X side).
//!
//! The assembly: Part, a 10 mm cube at the origin; Rail at x = 90 with the
//! construction plane Stop 12 mm along its X axis, at x = 102 in the design.
//! From Part's +X side (x = 10) it is 92 mm, less an offset of 2 mm 90.

use std::f64::consts::FRAC_PI_2;

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(
        &doc.command(&value.to_string())
            .unwrap_or_else(|e| panic!("{value}: {e}")),
    )
    .unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.add_feature(&def(value.clone()), None) {
        Ok(added) => panic!("{} added: {value}", added.uid),
        Err(error) => error.to_string(),
    }
}

fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_face_outlines.set(true);
    kernel
}

fn block(length: f64) -> Value {
    json!({"type":"box", "plane":"xy", "corner":[0,0], "length":length,
        "width":10, "height":10, "operation":"new_body"})
}

fn stop_at(distance: f64) -> Value {
    json!({"type":"construction_plane",
        "definition":{"type":"offset", "plane":"yz", "distance":distance}})
}

fn along_x(x: f64) -> Transform {
    Transform::translation([x, 0.0, 0.0])
}

/// A side of a block, as a reference.
fn side(block: FeatureUid, side: &str) -> Value {
    json!({"body":BodyUid::new(block, 0).to_string(), "face":format!("{block}:{side}")})
}

/// A component placed in `parent` with one feature, `parent` active after.
fn component(
    doc: &mut Document<MockKernel>,
    parent: ComponentUid,
    name: &str,
    at: Transform,
    feature: Value,
) -> (ComponentUid, OccurrenceUid, FeatureUid) {
    doc.activate_component(parent).unwrap();
    let (component, occurrence) = doc.create_component(Some(name), at, true).unwrap();
    let uid = add(doc, feature);
    doc.activate_component(parent).unwrap();
    (component, occurrence, uid)
}

/// The assembly's parts.
struct Parts {
    part: ComponentUid,
    source: OccurrenceUid,
    cube: FeatureUid,
    rail: ComponentUid,
    placed_rail: OccurrenceUid,
    stop: FeatureUid,
}

fn design() -> (Document<MockKernel>, Parts) {
    let mut doc = Document::new(kernel());
    let root = ComponentUid::ROOT;
    let (part, source, cube) = component(&mut doc, root, "Part", Transform::IDENTITY, block(10.0));
    let (rail, placed_rail, stop) = component(&mut doc, root, "Rail", along_x(90.0), stop_at(12.0));
    let parts = Parts {
        part,
        source,
        cube,
        rail,
        placed_rail,
        stop,
    };
    (doc, parts)
}

impl Parts {
    /// Along X from the cube's +X side to Stop, 2 mm before it.
    fn direction(&self, quantity: u32) -> Value {
        json!({"axis":"x", "quantity":quantity,
               "from":side(self.cube, "side1"), "from_occurrence":self.source.to_string(),
               "to":self.stop.to_string(), "to_occurrence":self.placed_rail.to_string(),
               "offset":2})
    }

    fn pattern(&self, direction1: Value) -> Value {
        json!({"type":"rectangular_pattern",
            "objects":{"type":"components", "occurrences":[self.source.to_string()]},
            "direction1":direction1, "distance_type":"to_object"})
    }
}

/// Where the component's instances are along X, sorted; none lies off it.
fn places(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<f64> {
    let mut out: Vec<f64> = doc
        .instances()
        .into_iter()
        .filter(|i| i.component == component)
        .map(|i| {
            let [x, y, z] = i.transform.translation;
            assert!(y.abs() < 1e-6 && z.abs() < 1e-6, "off X: {:?}", i.transform);
            x
        })
        .collect();
    out.sort_by(f64::total_cmp);
    out
}

fn assert_places(doc: &Document<MockKernel>, component: ComponentUid, wanted: &[f64], what: &str) {
    let found = places(doc, component);
    assert!(
        found.len() == wanted.len() && found.iter().zip(wanted).all(|(f, w)| (f - w).abs() < 1e-6),
        "{what}: {found:?}, expected {wanted:?}"
    );
}

fn assert_ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
}

fn failed(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => error.message.clone(),
        other => panic!("{uid} did not fail: {other:?}"),
    }
}

fn occurrences(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<OccurrenceUid> {
    let mut found: Vec<_> = doc
        .assembly()
        .occurrences_of(component)
        .map(|o| o.uid)
        .collect();
    found.sort();
    found
}

/// The report: four copies up to 2 mm before a construction plane of
/// another component, spaced again when the plane, its component, the
/// patterned component's width or the quantity changes.
#[test]
fn components_reach_a_plane_of_another_component_and_follow_every_change() {
    let (mut doc, d) = design();
    let uid = add(&mut doc, d.pattern(d.direction(4)));
    assert_ok(&doc, uid);
    // The last copy's +X side at 90 + 10 = 100, 2 mm before the plane.
    assert_places(&doc, d.part, &[0.0, 30.0, 60.0, 90.0], "to the plane");
    let before = occurrences(&doc, d.part);

    // The plane 30 mm farther.
    doc.edit_feature(d.stop, &def(stop_at(42.0))).unwrap();
    assert_places(&doc, d.part, &[0.0, 40.0, 80.0, 120.0], "the plane moved");
    assert_eq!(
        occurrences(&doc, d.part),
        before,
        "the copies keep their occurrences"
    );
    doc.edit_feature(d.stop, &def(stop_at(12.0))).unwrap();
    // The occurrence that places it 30 mm farther.
    doc.set_occurrence_transform(d.placed_rail, along_x(120.0), false)
        .unwrap();
    assert_places(&doc, d.part, &[0.0, 40.0, 80.0, 120.0], "Rail moved");
    doc.set_occurrence_transform(d.placed_rail, along_x(90.0), false)
        .unwrap();
    // The component 40 mm wide: 102 - 40 - 2 = 60 mm.
    doc.edit_feature(d.cube, &def(block(40.0))).unwrap();
    assert_places(&doc, d.part, &[0.0, 20.0, 40.0, 60.0], "a wider part");
    doc.edit_feature(d.cube, &def(block(10.0))).unwrap();
    // Seven of them.
    doc.edit_feature(uid, &def(d.pattern(d.direction(7))))
        .unwrap();
    assert_places(
        &doc,
        d.part,
        &[0.0, 15.0, 30.0, 45.0, 60.0, 75.0, 90.0],
        "seven",
    );

    // Saved with the occurrences, and opened again.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "rectangular_pattern")
        .expect("the pattern");
    let stored = &stored["direction1"];
    assert_eq!(stored["from_occurrence"], d.source.to_string(), "{stored}");
    assert_eq!(
        stored["to_occurrence"],
        d.placed_rail.to_string(),
        "{stored}"
    );
    let mut opened = Document::from_json(&saved, kernel()).unwrap();
    opened.recompute();
    assert_ok(&opened, uid);
    assert_eq!(opened.instances(), doc.instances());
}

#[test]
fn symmetric_two_sides_and_the_kinds_of_objects() {
    let (mut doc, d) = design();
    // Symmetric: the outermost copies 90 mm away on both sides.
    let mut both_ways = d.direction(5);
    both_ways["symmetric"] = json!(true);
    let mut uid = add(&mut doc, d.pattern(both_ways));
    assert_ok(&doc, uid);
    assert_places(&doc, d.part, &[-90.0, -45.0, 0.0, 45.0, 90.0], "symmetric");
    doc.delete_feature(uid, false).unwrap();

    // Two Sides: the second run from the cube's -X side (x = 0) to a
    // construction point of a third component, at x = -70 + 10 = -60.
    let root = ComponentUid::ROOT;
    let point = json!({"type":"construction_point",
        "definition":{"type":"fixed", "point":[10, 5, 5]}});
    let (_, post, peg) = component(&mut doc, root, "Post", along_x(-70.0), point);
    let mut two_sided = d.pattern(d.direction(4));
    two_sided["layout"] = json!("two_sided");
    two_sided["direction2"] = json!({"axis":"x", "quantity":3,
        "from":side(d.cube, "side3"), "from_occurrence":d.source.to_string(),
        "to":peg.to_string(), "to_occurrence":post.to_string()});
    uid = add(&mut doc, two_sided);
    assert_ok(&doc, uid);
    assert_places(
        &doc,
        d.part,
        &[-60.0, -30.0, 0.0, 30.0, 60.0, 90.0],
        "two sides",
    );

    // The other kinds of objects in another component, each at x = 102:
    // Wall turned a quarter round Z, so that its own XZ plane lies square
    // to the design's X; a corner of a sketch; a side of a body.
    let quarter = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap();
    let turned = along_x(102.0).after(&quarter);
    let (_, wall, _) = component(&mut doc, root, "Wall", turned, block(5.0));
    let (_, end, face) = component(&mut doc, root, "End", along_x(102.0), block(8.0));
    doc.activate_component(d.rail).unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.add_rectangle(sketch, [12.0, 3.0], &num(6.0), &num(4.0))
        .unwrap();
    doc.activate_component(root).unwrap();
    // (Its corners are the points after its four lines.)
    let corner = json!({"sketch":sketch.to_string(), "point":"p5"});
    for (to, occurrence, what) in [
        (json!("xz"), wall, "an origin plane of a turned component"),
        (corner, d.placed_rail, "a sketch point"),
        (side(face, "side3"), end, "a body's face"),
    ] {
        // Added again, after the features it names.
        doc.delete_feature(uid, false).unwrap();
        let mut direction = d.direction(4);
        direction["to"] = to;
        direction["to_occurrence"] = json!(occurrence.to_string());
        uid = add(&mut doc, d.pattern(direction));
        assert_ok(&doc, uid);
        assert_places(&doc, d.part, &[0.0, 30.0, 60.0, 90.0], what);
    }
}

/// A pattern in a sub-assembly, to a plane of the design's root (the path
/// `""`): the copies stay in the sub-assembly and are spaced again when it
/// moves.
#[test]
fn a_pattern_in_a_sub_assembly_reaches_a_plane_of_the_root() {
    let mut doc = Document::new(kernel());
    let limit = add(&mut doc, stop_at(112.0));
    let (frame, holder) = doc
        .create_component(Some("Frame"), along_x(10.0), true)
        .unwrap();
    let (part, source, cube) = component(&mut doc, frame, "Part", Transform::IDENTITY, block(10.0));
    let path = format!("{holder}/{source}");
    let uid = add(
        &mut doc,
        json!({"type":"rectangular_pattern",
            "objects":{"type":"components", "occurrences":[path]},
            "direction1":{"axis":"x", "quantity":4,
                "from":side(cube, "side1"), "from_occurrence":path,
                "to":limit.to_string(), "to_occurrence":"", "offset":2},
            "distance_type":"to_object"}),
    );
    assert_ok(&doc, uid);
    // In the design: Part at 10, its side at 20, 90 mm to go.
    assert_places(&doc, part, &[10.0, 40.0, 70.0, 100.0], "in the frame");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_transform(holder, along_x(40.0), false)
        .unwrap();
    assert_places(&doc, part, &[40.0, 60.0, 80.0, 100.0], "the frame moved");
}

/// A copy of an assembly (Paste New) whose pattern measures from its own
/// part to a plane of another placement of the assembly: the copy measures
/// from the copied part, and still to the plane where it was picked, not to
/// the copy's own plane.
#[test]
fn a_pasted_assembly_measures_to_the_plane_that_was_picked() {
    let mut doc = Document::new(kernel());
    let root = ComponentUid::ROOT;
    // Frame at 0 and at 90, its Stop at 12: the second one's at 102.
    let (frame, first, stop) =
        component(&mut doc, root, "Frame", Transform::IDENTITY, stop_at(12.0));
    let second = doc.add_occurrence(frame, root, along_x(90.0)).unwrap();
    let (_, source, cube) = component(&mut doc, frame, "Part", Transform::IDENTITY, block(10.0));
    let path = format!("{first}/{source}");
    let uid = add(
        &mut doc,
        json!({"type":"rectangular_pattern",
            "objects":{"type":"components", "occurrences":[path]},
            "context":first.to_string(),
            "direction1":{"axis":"x", "quantity":4,
                "from":side(cube, "side1"), "from_occurrence":path,
                "to":stop.to_string(), "to_occurrence":second.to_string(), "offset":2},
            "distance_type":"to_object"}),
    );
    assert_ok(&doc, uid);
    doc.activate_component(root).unwrap();
    let (_, pasted) = doc.paste_new(first, Some(along_x(-30.0))).unwrap();
    for f in doc.features() {
        assert_eq!(doc.status(f.uid), Some(&FeatureStatus::Ok), "{}", f.name);
    }
    let under = |top: OccurrenceUid| {
        let mut out: Vec<i64> = doc
            .instances()
            .into_iter()
            .filter(|i| i.path.first() == Some(&top))
            .map(|i| i.transform.translation[0].round() as i64)
            .collect();
        out.sort_unstable();
        out
    };
    assert_eq!(under(first), [0, 30, 60, 90], "the original");
    // Its side at -20: 120 mm to 2 mm before the plane, in three steps.
    assert_eq!(under(pasted), [-30, 10, 50, 90], "the copy");
}

/// Replace Component and Make Unique: the object measured from is the new
/// component's face, so its copies are spaced by its width.
#[test]
fn a_replaced_or_unique_component_is_spaced_by_its_own_width() {
    let (mut doc, d) = design();
    let root = ComponentUid::ROOT;
    let (wide, spare, _) = component(&mut doc, root, "Wide", Transform::IDENTITY, block(25.0));
    let uid = add(&mut doc, d.pattern(d.direction(4)));
    assert_places(&doc, d.part, &[0.0, 30.0, 60.0, 90.0], "Part");
    let saved = doc.to_json();

    let reply = command(
        &mut doc,
        json!({"cmd":"replace_component", "occurrence":d.source.to_string(),
               "with":wide.to_string()}),
    );
    assert_eq!(reply["unmatched"], 0, "{reply}");
    assert_ok(&doc, uid);
    doc.delete_occurrence(spare).unwrap();
    // 102 - 25 - 2 = 75 mm in three steps.
    assert_places(&doc, wide, &[0.0, 25.0, 50.0, 75.0], "Wide");

    // Made unique, then wider: measured from its own block.
    let mut doc = Document::from_json(&saved, kernel()).unwrap();
    doc.recompute();
    let (own, copy) = doc.make_unique(d.source).unwrap();
    assert_ok(&doc, uid);
    assert_places(&doc, own, &[0.0, 30.0, 60.0, 90.0], "made unique");
    doc.edit_feature(copy.features[&d.cube], &def(block(40.0)))
        .unwrap();
    assert_places(&doc, own, &[0.0, 20.0, 40.0, 60.0], "the unique one wider");
}

#[test]
fn what_is_missing_or_picked_elsewhere_is_said_in_words() {
    let (mut doc, d) = design();
    // A plane of Rail given as the root's own.
    let mut elsewhere = d.direction(4);
    elsewhere.as_object_mut().unwrap().remove("to_occurrence");
    let error = refused(&mut doc, d.pattern(elsewhere));
    assert!(error.contains("the component it is picked on"), "{error}");
    // Spaced, an occurrence of no object.
    let mut spaced = d.pattern(json!({"axis":"x", "quantity":3, "distance":20,
        "to_occurrence":d.placed_rail.to_string()}));
    spaced["distance_type"] = json!("spacing");
    let error = refused(&mut doc, spaced);
    assert!(error.contains("only a pattern to an object"), "{error}");
    // Occurrences are for patterns of components, not of bodies.
    let mut bodies = d.pattern(json!({"axis":"x", "quantity":3,
        "from":side(d.cube, "side1"), "from_occurrence":d.source.to_string(),
        "to":{"point":[100, 0, 0]}}));
    bodies["objects"] = json!({"type":"bodies", "bodies":[BodyUid::new(d.cube, 0).to_string()]});
    doc.activate_component(d.part).unwrap();
    let error = refused(&mut doc, bodies);
    assert!(error.contains("patterns of components"), "{error}");
    doc.activate_component(ComponentUid::ROOT).unwrap();

    // The plane suppressed: the pattern says which object and keeps no
    // copies; back again, they are too.
    let uid = add(&mut doc, d.pattern(d.direction(4)));
    assert_eq!(places(&doc, d.part).len(), 4);
    doc.set_suppressed(d.stop, true).unwrap();
    let message = failed(&doc, uid);
    assert!(message.contains("the object to pattern to"), "{message}");
    assert_places(&doc, d.part, &[0.0], "no stale copies");
    doc.set_suppressed(d.stop, false).unwrap();
    assert_places(&doc, d.part, &[0.0, 30.0, 60.0, 90.0], "back");
    // The block measured from gone.
    doc.set_suppressed(d.cube, true).unwrap();
    let message = failed(&doc, uid);
    assert!(
        message.contains("the object to measure from is no longer in the design"),
        "{message}"
    );
}
