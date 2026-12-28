// SPDX-License-Identifier: MIT
//! Discard History (mitcad#3720) on the mock kernel: a component's bodies
//! as its timeline leaves them become base-feature bodies and the features
//! that made them go, in one undo step; what other components refer to
//! follows the new bodies' faces; a linked component is left alone; and
//! Flatten takes the bodies of the occurrences inside, placed as they are.
//! A body's stored properties follow it to its new body (mitcad#3764).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::properties::{PropertyOwner, PropertyValue};
use mitcad_model::test_support::{allow_attachments, def, num};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(answer) => serde_json::from_str(&answer).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

fn add(doc: &mut Document<MockKernel>, definition: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(definition), None).unwrap().uid;
    assert!(
        doc.status(uid).is_some_and(|s| s.is_ok()),
        "{:?}",
        doc.status(uid)
    );
    uid
}

/// A 10 mm block in the active component: its body and top face.
fn block(doc: &mut Document<MockKernel>) -> (BodyUid, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = add(
        doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body",
               "participants": []}),
    );
    (BodyUid::new(uid, 0), format!("{uid}:end({region})"))
}

/// A mesh body of a base feature in the active component (the mock
/// kernel's mesh of it is a 10 mm box).
fn add_mesh(doc: &mut Document<MockKernel>, name: &str) -> BodyUid {
    doc.add_base_feature(BaseInput {
        name: Some(name.to_owned()),
        ..BaseInput::new(vec![ImportBody {
            name: Some(name.to_owned()),
            color: None,
            shape: MockShape::imported("mesh", 1),
            face_colors: Vec::new(),
        }])
    })
    .unwrap()
    .bodies[0]
        .uid
}

fn all_ok(doc: &Document<MockKernel>) {
    for f in doc.features() {
        assert!(
            doc.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            doc.status(f.uid)
        );
    }
}

fn types(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<&'static str> {
    doc.features()
        .filter(|f| f.component == component)
        .map(|f| f.def.type_name())
        .collect()
}

/// The component's bodies by name: whether each is shown, and its box.
fn bodies_of(
    doc: &Document<MockKernel>,
    component: ComponentUid,
) -> BTreeMap<String, (bool, String)> {
    doc.component_bodies(component)
        .into_iter()
        .map(|b| {
            let bounds = doc.body_shape(b).unwrap().bounds;
            (
                doc.body_name(b),
                (doc.body_attributes(b).visible, format!("{bounds:?}")),
            )
        })
        .collect()
}

/// The boxes of the visible bodies as placed in the design, sorted.
fn boxes(doc: &Document<MockKernel>) -> Vec<String> {
    let mut out: Vec<String> = doc
        .instances()
        .into_iter()
        .filter(|i| i.visible)
        .map(|i| {
            let shape = doc.body_shape(i.body).unwrap();
            let placed = doc
                .kernel()
                .transform_shape(shape, &i.transform, None)
                .unwrap();
            let b = placed.bounds.unwrap();
            let r = |v: f64| (v * 1000.0).round() / 1000.0;
            format!(
                "{:?}",
                [b.min[0], b.min[1], b.min[2], b.max[0], b.max[1], b.max[2]].map(r)
            )
        })
        .collect();
    out.sort();
    out
}

/// Scan:1 (O1) holds a mesh cut by two planes, its pieces combined, and a
/// block; Holder:1 (O2) a block of its own, joined to the top of Scan's
/// block by a joint of the root, and a sketch on that face.
struct Scan {
    doc: Document<MockKernel>,
    scan: ComponentUid,
    holder: ComponentUid,
    joint: FeatureUid,
    on_face: FeatureUid,
    extrude: FeatureUid,
}

fn scan() -> Scan {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().adopts_bounds.set(true);
    allow_attachments(&mut doc);
    let (scan, scan_at) = doc
        .create_component(Some("Scan"), shift(100.0, 0.0, 0.0), true)
        .unwrap();
    let mesh = add_mesh(&mut doc, "scan");
    let below = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 5}}),
    );
    let cut1 = add(
        &mut doc,
        json!({"type": "mesh_plane_cut", "body": mesh.to_string(), "plane": below.to_string()}),
    );
    let across = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "yz", "distance": 5}}),
    );
    let cut2 = add(
        &mut doc,
        json!({"type": "mesh_plane_cut", "body": BodyUid::new(cut1, 0).to_string(),
               "plane": across.to_string()}),
    );
    add(
        &mut doc,
        json!({"type": "mesh_combine", "target": BodyUid::new(cut2, 0).to_string(),
               "tools": [BodyUid::new(cut1, 1).to_string()], "operation": "merge"}),
    );
    let (scan_block, scan_top) = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (holder, holder_at) = doc
        .create_component(Some("Holder"), shift(0.0, 50.0, 0.0), true)
        .unwrap();
    let (holder_block, holder_top) = block(&mut doc);
    // A sketch of Holder on the top of Scan's block.
    let on_face = command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": scan_top, "body": scan_block},
               "occurrence": scan_at.to_string()}),
    )["uid"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let joint = add(
        &mut doc,
        json!({"type": "joint", "kind": "rigid",
               "a": {"occurrence": scan_at.to_string(),
                     "geometry": {"body": scan_block, "face": scan_top}},
               "b": {"occurrence": holder_at.to_string(),
                     "geometry": {"body": holder_block, "face": holder_top}}}),
    );
    all_ok(&doc);
    // The mock kernel knows the plane of a block's top by its role only:
    // the faces of a base feature (`<feature>:import(<n>)`) lie on the same
    // plane as the top of Scan's block, so that the joint and the sketch
    // keep their frames once they stand on the base feature's face.
    for feature in 1..=80 {
        for index in 0..=40 {
            doc.kernel().surfaces.borrow_mut().insert(
                format!("F{feature}:import({index})"),
                SurfaceGeometry::Plane {
                    origin: [5.0, 5.0, 10.0],
                    normal: [0.0, 0.0, 1.0],
                },
            );
        }
    }
    Scan {
        doc,
        scan,
        holder,
        joint,
        on_face,
        extrude: scan_block.feature,
    }
}

#[test]
fn a_meshed_component_keeps_its_final_bodies_without_its_history() {
    let Scan {
        mut doc,
        scan,
        holder,
        joint,
        on_face,
        extrude,
    } = scan();
    let before = bodies_of(&doc, scan);
    // The mesh, its two pieces of each cut and the combined one (the cut
    // and combined pieces hidden), and the block.
    assert_eq!(before.len(), 7, "{before:?}");
    let placed = boxes(&doc);
    let holder_types = types(&doc, holder);

    // The plan says what goes, nothing changed.
    let plan = query(
        &doc,
        json!({"query": "discard_history", "component": "Scan"}),
    );
    assert_eq!(plan["blocked"], Value::Null, "{plan}");
    assert_eq!(plan["features"], 4, "{plan}");
    assert_eq!(plan["sketches"], 1, "{plan}");
    assert_eq!(plan["construction"], 2, "{plan}");
    assert_eq!(plan["suppressed"], 0, "{plan}");
    assert_eq!(plan["after_marker"], 0, "{plan}");
    // The imported mesh no feature changed stays as it is.
    assert_eq!(plan["kept_bodies"], 1, "{plan}");
    assert_eq!(plan["new_bodies"], 6, "{plan}");
    let lost = plan["lost"].as_str().unwrap();
    assert!(
        lost.starts_with("Removed: features (4), sketches (1)"),
        "{lost}"
    );
    assert!(!lost.contains("F1") && !lost.contains(".b"), "{lost}");
    assert_eq!(bodies_of(&doc, scan), before);

    let done = command(
        &mut doc,
        json!({"cmd": "discard_history", "component": "Scan"}),
    );
    assert_eq!(done["new_bodies"], 6, "{done}");
    // Scan holds the imported mesh's base feature and the new one only.
    assert_eq!(types(&doc, scan), ["base", "base"]);
    assert!(
        doc.features().all(|f| f.component != scan
            || !matches!(f.def.type_name(), "sketch" | "construction_plane"))
    );
    // The same bodies, shown and hidden as before, where they were.
    assert_eq!(bodies_of(&doc, scan), before);
    assert_eq!(boxes(&doc), placed);
    // The joint and Holder's sketch hold, on the new base feature's face.
    all_ok(&doc);
    assert_eq!(types(&doc, holder), holder_types);
    for uid in [joint, on_face] {
        let text =
            query(&doc, json!({"query": "feature", "uid": uid.to_string()}))["def"].to_string();
        assert!(!text.contains(&format!("{extrude}:")), "{text}");
        assert!(text.contains(":import("), "{text}");
    }

    // One undo brings the history back.
    assert_eq!(doc.undo().as_deref(), Some("Discard History of Scan"));
    assert!(types(&doc, scan).contains(&"mesh_plane_cut"));
    assert!(types(&doc, scan).contains(&"construction_plane"));
    assert!(doc.feature(extrude).is_some());
    assert_eq!(bodies_of(&doc, scan), before);
    all_ok(&doc);
}

#[test]
fn a_linked_component_is_left_alone_and_flatten_keeps_it_placed() {
    let dir = mitcad_model::testing::unique_temp_dir("3720-linked");
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().adopts_bounds.set(true);
    let (part, part_at) = doc
        .create_component(Some("Part"), shift(30.0, 0.0, 0.0), true)
        .unwrap();
    block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Other"), shift(0.0, 40.0, 0.0), true)
        .unwrap();
    block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let saved = command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Part",
               "path": dir.join("Part.mitcad"), "base": dir, "replace": true}),
    );
    assert_eq!(saved["replaced"], true, "{saved}");
    let placed = boxes(&doc);

    // A linked component's history is its file's.
    let plan = query(
        &doc,
        json!({"query": "discard_history", "component": "Part"}),
    );
    let blocked = plan["blocked"].as_str().unwrap_or_default();
    assert!(blocked.contains("linked component is left alone"), "{plan}");
    assert!(
        doc.command(&json!({"cmd": "discard_history", "component": "Part"}).to_string())
            .is_err()
    );

    // Flatten of the design: Other's block comes in, Part stays placed.
    let plan = query(&doc, json!({"query": "discard_history", "flatten": true}));
    assert_eq!(plan["kept_components"], 1, "{plan}");
    assert!(
        plan["left_alone"]
            .as_str()
            .is_some_and(|t| t.starts_with("Left alone:")),
        "{plan}"
    );
    command(&mut doc, json!({"cmd": "discard_history", "flatten": true}));
    let occurrences: Vec<OccurrenceUid> =
        doc.assembly().occurrences.iter().map(|o| o.uid).collect();
    assert_eq!(occurrences, [part_at]);
    assert!(doc.assembly().component(part).unwrap().link.is_some());
    assert!(!doc.assembly().components.iter().any(|c| c.name == "Other"));
    assert_eq!(boxes(&doc), placed);
    all_ok(&doc);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn flatten_of_two_levels_with_a_pattern_of_three_places_the_bodies_in_the_root() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().adopts_bounds.set(true);
    block(&mut doc);
    let (sub, sub_at) = doc
        .create_component(Some("Sub"), shift(100.0, 0.0, 0.0), true)
        .unwrap();
    block(&mut doc);
    let (_, pin_at) = doc
        .create_component(Some("Pin"), shift(20.0, 0.0, 5.0), true)
        .unwrap();
    // Two bodies in Pin, for the option One body per component.
    block(&mut doc);
    block(&mut doc);
    doc.activate_component(sub).unwrap();
    add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "components", "occurrences": [format!("{sub_at}/{pin_at}")]},
               "direction1": {"axis": "x", "quantity": 3, "distance": 60},
               "distance_type": "extent"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    all_ok(&doc);
    let placed = boxes(&doc);
    // The root's block, Sub's and the two of each of three Pins.
    assert_eq!(placed.len(), 8, "{placed:?}");
    let occurrences = doc.assembly().occurrences.len();
    assert_eq!(occurrences, 4);

    let plan = query(&doc, json!({"query": "discard_history", "flatten": true}));
    assert_eq!(plan["blocked"], Value::Null, "{plan}");
    assert_eq!(plan["new_bodies"], 8, "{plan}");
    assert_eq!(plan["components"], 2, "{plan}");
    assert_eq!(plan["occurrences"], 4, "{plan}");
    // One body per component: the two blocks of each Pin become one body.
    let one = query(
        &doc,
        json!({"query": "discard_history", "flatten": true, "one_body_per_component": true}),
    );
    assert_eq!(one["new_bodies"], 5, "{one}");

    command(&mut doc, json!({"cmd": "discard_history", "flatten": true}));
    // The placed bodies in the root, no occurrences or components left.
    assert!(doc.assembly().occurrences.is_empty());
    assert!(doc.assembly().components.is_empty());
    assert_eq!(types(&doc, ComponentUid::ROOT), ["base"]);
    assert_eq!(doc.component_bodies(ComponentUid::ROOT).len(), 8);
    assert_eq!(boxes(&doc), placed);
    all_ok(&doc);

    // One undo brings the assembly back.
    let name = plan["name"].as_str().unwrap().to_owned();
    assert_eq!(
        doc.undo().as_deref(),
        Some(format!("Discard History of {name}").as_str())
    );
    assert_eq!(doc.assembly().occurrences.len(), occurrences);
    assert_eq!(boxes(&doc), placed);

    // With the option each Pin's two blocks, at one place, are one body.
    command(
        &mut doc,
        json!({"cmd": "discard_history", "flatten": true, "one_body_per_component": true}),
    );
    assert_eq!(doc.component_bodies(ComponentUid::ROOT).len(), 5);
    let mut joined = placed;
    joined.dedup();
    assert_eq!(boxes(&doc), joined);
    all_ok(&doc);
}

/// Gives a body the stored property `Pset_Common`/`Reference`.
fn set_reference(doc: &mut Document<MockKernel>, body: BodyUid, value: &str) {
    command(
        doc,
        json!({"cmd": "set_property", "owner": body.to_string(), "set": "Pset_Common",
               "key": "Reference", "value": value}),
    );
}

/// A body's stored `Pset_Common`/`Reference`, if it has one.
fn reference(doc: &Document<MockKernel>, body: BodyUid) -> Option<PropertyValue> {
    doc.property_store()
        .get(PropertyOwner::Body(body), "Pset_Common", "Reference")
        .map(|p| p.value.clone())
}

fn text(value: &str) -> Option<PropertyValue> {
    Some(PropertyValue::Text(value.to_owned()))
}

/// The root's bodies' references, sorted (`-` for a body without one).
fn root_references(doc: &Document<MockKernel>) -> Vec<String> {
    let mut out: Vec<String> = doc
        .component_bodies(ComponentUid::ROOT)
        .into_iter()
        .map(|b| match reference(doc, b) {
            Some(PropertyValue::Text(t)) => t,
            Some(other) => format!("{other:?}"),
            None => "-".to_owned(),
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_bodys_properties_follow_it_to_its_new_body_and_undo_brings_them_back() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().adopts_bounds.set(true);
    let (part, _) = doc
        .create_component(Some("Part"), shift(0.0, 40.0, 0.0), true)
        .unwrap();
    let (body, _) = block(&mut doc);
    let (other, _) = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    set_reference(&mut doc, body, "R1");
    assert_eq!(reference(&doc, body), text("R1"));
    // Its name, read before its feature goes.
    let body_name = doc.body_name(body);

    command(
        &mut doc,
        json!({"cmd": "discard_history", "component": "Part"}),
    );
    let new = doc.component_bodies(part);
    assert_eq!(new.len(), 2, "{new:?}");
    assert!(!new.contains(&body) && !new.contains(&other), "{new:?}");
    // The new body of the block with the property has it, the other none;
    // the removed body's entry is gone.
    let carried: Vec<BodyUid> = new
        .iter()
        .copied()
        .filter(|b| reference(&doc, *b) == text("R1"))
        .collect();
    assert_eq!(carried.len(), 1, "{new:?}");
    assert_eq!(doc.body_name(carried[0]), body_name);
    assert_eq!(
        new.iter()
            .filter(|b| reference(&doc, **b).is_none())
            .count(),
        1
    );
    assert_eq!(reference(&doc, body), None);
    // It stays a property of the body as the design keeps it.
    let levels = query(
        &doc,
        json!({"query": "property_sets", "body": carried[0].to_string()}),
    );
    assert!(levels.to_string().contains("R1"), "{levels}");

    // One undo: the old body with its property, the new ones' gone.
    assert_eq!(doc.undo().as_deref(), Some("Discard History of Part"));
    assert_eq!(reference(&doc, body), text("R1"));
    assert_eq!(reference(&doc, other), None);
    for b in &new {
        assert_eq!(reference(&doc, *b), None, "{b}");
    }
}

#[test]
fn flatten_carries_each_placed_bodys_properties_to_each_of_its_new_bodies() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().adopts_bounds.set(true);
    block(&mut doc);
    let (sub, sub_at) = doc
        .create_component(Some("Sub"), shift(100.0, 0.0, 0.0), true)
        .unwrap();
    let (sub_block, _) = block(&mut doc);
    let (_, pin_at) = doc
        .create_component(Some("Pin"), shift(20.0, 0.0, 5.0), true)
        .unwrap();
    let (pin_block, _) = block(&mut doc);
    doc.activate_component(sub).unwrap();
    add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "components", "occurrences": [format!("{sub_at}/{pin_at}")]},
               "direction1": {"axis": "x", "quantity": 3, "distance": 60},
               "distance_type": "extent"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    set_reference(&mut doc, sub_block, "S1");
    set_reference(&mut doc, pin_block, "P1");
    all_ok(&doc);

    for one_body_per_component in [false, true] {
        command(
            &mut doc,
            json!({"cmd": "discard_history", "flatten": true,
                   "one_body_per_component": one_body_per_component}),
        );
        assert!(doc.assembly().occurrences.is_empty());
        // The root's own block has none; Sub's body has Sub's block's, and
        // each of the three placed Pins' bodies has the Pin block's.
        assert_eq!(
            root_references(&doc),
            ["-", "P1", "P1", "P1", "S1"],
            "one body per component: {one_body_per_component}"
        );
        // The bodies they came from are gone, and so are their entries.
        assert_eq!(reference(&doc, sub_block), None);
        assert_eq!(reference(&doc, pin_block), None);

        // One undo: the placed blocks with their own properties again.
        assert!(
            doc.undo()
                .is_some_and(|label| label.starts_with("Discard History of"))
        );
        assert_eq!(doc.assembly().occurrences.len(), 4);
        assert_eq!(reference(&doc, sub_block), text("S1"));
        assert_eq!(reference(&doc, pin_block), text("P1"));
        assert_eq!(root_references(&doc), ["-"]);
        all_ok(&doc);
    }
}
