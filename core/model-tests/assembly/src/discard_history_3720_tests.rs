// SPDX-License-Identifier: MIT
//! Discard History (mitcad#3720) on the mock kernel: a component's bodies
//! as its timeline leaves them become base-feature bodies and the features
//! that made them go, in one undo step; what other components refer to
//! follows the new bodies' faces; a linked component is left alone; and
//! Flatten takes the bodies of the occurrences inside, placed as they are.
//! A body's stored properties follow it to its new body (mitcad#3764), and
//! so do the material and the look a component inside gave it (mitcad#7696).
//! A feature with picks in two places follows each by its own path
//! (mitcad#7756). A joint of the design between two parts that Flatten takes
//! changes their new bodies once, and a change from outside that cannot
//! follow to them is refused (mitcad#7759). A cut of the design leaves alone
//! the new bodies of what it left alone, and a Combine of the design keeps
//! the tool it uses up (mitcad#7767). A body of a hidden part that a feature
//! outside names is kept for it, hidden (mitcad#7773). A cut that machines
//! one placement of a part keeps doing so or Flatten is refused (mitcad#7774).
//! It is refused where a feature outside that only reads a body would read a
//! later one, but not for a change that leaves the faces it is on
//! (mitcad#7776); a joint that the component itself keeps is asked the same
//! (mitcad#7786). So it is where a part that Flatten leaves placed was moved
//! after a feature that uses its body, or after a cut that changed it
//! (mitcad#7795).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Curve3, Kernel, Plane};
use mitcad_model::properties::{PropertyOwner, PropertyValue};
use mitcad_model::test_support::{allow_attachments, def, num};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::topo::FaceName;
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

/// A sheet metal face at (100, 0) in the active component, which Flatten then
/// leaves placed.
fn sheet(doc: &mut Document<MockKernel>) {
    let rules = add(
        doc,
        json!({"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
               "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
               "bend_relief": {"type": "round", "width": 1, "depth": 3},
               "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [100.0, 0.0], &num(20.0), &num(20.0))
        .unwrap()
        .region;
    add(
        doc,
        json!({"type": "sheet_face", "rules": rules,
               "profiles": [{"sketch": sketch, "region": region}]}),
    );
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

/// The component's bodies by their material: the appearance each shows and
/// the colour it is painted in.
fn looks(
    doc: &Document<MockKernel>,
    component: ComponentUid,
) -> BTreeMap<String, (Option<String>, [f64; 3])> {
    doc.component_bodies(component)
        .into_iter()
        .map(|b| {
            (
                doc.body_material(b, None).0.id.clone(),
                (
                    doc.shown_appearance(b).map(str::to_owned),
                    doc.body_display_colors(b).0,
                ),
            )
        })
        .collect()
}

#[test]
fn flatten_keeps_the_look_chosen_with_the_material_of_a_component_inside() {
    let mut doc = Document::new(MockKernel::default());
    let (sub, _) = doc
        .create_component(Some("Sub"), shift(100.0, 0.0, 0.0), true)
        .unwrap();
    let (pin, _) = doc
        .create_component(Some("Pin"), shift(20.0, 0.0, 5.0), true)
        .unwrap();
    // One body of Pin's default material, and an imported blue one with a
    // material of its own and no appearance.
    let (plain, _) = block(&mut doc);
    let blue = [0.0, 0.25, 1.0];
    let imported = doc
        .add_base_feature(BaseInput::new(vec![ImportBody {
            name: Some("Clip".to_owned()),
            color: Some(blue),
            shape: MockShape::imported("clip", 2),
            face_colors: Vec::new(),
        }]))
        .unwrap()
        .bodies[0]
        .uid;
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": imported, "material": "brass",
               "appearance": "keep"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": pin, "material": "pla",
               "appearance_id": "paint_red"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    all_ok(&doc);
    let red = doc.appearance("paint_red").unwrap().display_color();
    let before = looks(&doc, pin);
    assert_eq!(
        before,
        BTreeMap::from([
            ("brass".to_owned(), (None, blue)),
            ("pla".to_owned(), (Some("paint_red".to_owned()), red)),
        ])
    );
    let faces = doc.body_shape(plain).unwrap().faces.len();

    command(
        &mut doc,
        json!({"cmd": "discard_history", "component": "Sub", "flatten": true}),
    );
    assert!(doc.assembly().component(pin).is_none());
    assert_eq!(looks(&doc, sub), before);
    doc.undo().unwrap();
    assert_eq!(looks(&doc, pin), before);

    // As one body: red on the faces of the first only.
    command(
        &mut doc,
        json!({"cmd": "discard_history", "component": "Sub", "flatten": true,
               "one_body_per_component": true}),
    );
    let [one] = doc.component_bodies(sub)[..] else {
        panic!("one body: {:?}", doc.component_bodies(sub));
    };
    assert_eq!(doc.body_material(one, None).0.id, "pla");
    let painted: BTreeMap<usize, [f64; 3]> = (0..faces).map(|i| (i, red)).collect();
    assert_eq!(doc.body_display_colors(one), (blue, painted));
    all_ok(&doc);
}

/// A Combine in a component with a body of the design as its tool names only
/// where the Combine itself is seen (mitcad#7702): the tool is the design's
/// new body once its history is discarded.
#[test]
fn a_combine_keeps_its_tool_from_the_design_that_loses_its_history() {
    let mut doc = Document::new(MockKernel::default());
    let (tool, _) = block(&mut doc);
    let (_, plate_at) = doc
        .create_component(Some("Plate"), shift(5.0, 0.0, 0.0), true)
        .unwrap();
    let (target, _) = block(&mut doc);
    let combine = add(
        &mut doc,
        json!({"type": "combine", "target": target, "operation": "join", "keep_tools": true,
               "one_body": true, "tools": [{"body": tool, "context": plate_at}]}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    command(&mut doc, json!({"cmd": "discard_history"}));
    all_ok(&doc);
    let new = doc.component_bodies(ComponentUid::ROOT);
    assert_eq!(new.len(), 1);
    assert_ne!(new[0], tool);
    let feature = query(&doc, json!({"query": "feature", "uid": combine}));
    assert_eq!(
        feature["def"]["tools"],
        json!([{"body": new[0], "context": plate_at}])
    );
}

/// The mock kernel reads every face of a base feature as this rectangle: it
/// knows the planes of a box and an extrusion by their faces' names only.
fn base_faces_lie_on(doc: &Document<MockKernel>, plane: Plane, corners: [[f64; 3]; 4]) {
    let kernel = doc.kernel();
    kernel.measures_selections.set(true);
    let outline: Vec<Curve3> = (0..4)
        .map(|i| Curve3::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        })
        .collect();
    for face in (1..=40).flat_map(|f| (0..=40).map(move |i| format!("F{f}:import({i})"))) {
        let mut outlines = kernel.face_outlines.borrow_mut();
        outlines.insert(face.clone(), outline.clone());
        kernel.side_planes.borrow_mut().insert(face, plane);
    }
}

/// The body of the component whose box starts at `value` along `axis`.
fn starting_at(
    doc: &Document<MockKernel>,
    component: ComponentUid,
    axis: usize,
    value: f64,
) -> BodyUid {
    let bodies = doc.component_bodies(component);
    let there = |body: &&BodyUid| {
        let min = doc.body_shape(**body).unwrap().bounds.unwrap().min;
        (min[axis] - value).abs() < 1e-6
    };
    let found: Vec<&BodyUid> = bodies.iter().filter(there).collect();
    assert_eq!(found.len(), 1, "one body at {value}: {bodies:?}");
    *found[0]
}

/// Where a face is among those of its body: a base feature's faces are in
/// the order of the body it was made of.
fn place_of(doc: &Document<MockKernel>, body: BodyUid, face: &str) -> usize {
    let face: FaceName = face.parse().unwrap();
    let faces = &doc.body_shape(body).unwrap().faces;
    faces.iter().position(|f| *f == face).unwrap()
}

fn face_at(doc: &Document<MockKernel>, body: BodyUid, place: usize) -> String {
    doc.body_shape(body).unwrap().faces[place].to_string()
}

fn stored(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))["def"].clone()
}

/// A move's two points each follow by the path of their own (mitcad#7756):
/// from the moved body to a face in a flattened component, and between two
/// placements of that component.
#[test]
fn flatten_follows_both_points_of_a_move_each_by_its_own_path() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().adopts_bounds.set(true);
    let (sub, sub_at) = doc
        .create_component(Some("Sub"), Transform::IDENTITY, true)
        .unwrap();
    let (_, first) = doc
        .create_component(Some("Pin"), shift(100.0, 0.0, 0.0), true)
        .unwrap();
    let (pin, pin_top) = block(&mut doc);
    doc.activate_component(sub).unwrap();
    let second = doc
        .copy_occurrence(first, Some(shift(100.0, 300.0, 0.0)))
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, plate_at) = doc
        .create_component(Some("Plate"), shift(0.0, 50.0, 0.0), true)
        .unwrap();
    let (plate, plate_top) = block(&mut doc);
    let on_pin = json!({"body": pin, "face": pin_top});
    let on_plate = json!({"body": plate, "face": plate_top});
    let [at_first, at_second] = [first, second].map(|o| format!("{sub_at}/{o}"));
    let mut moved = |from: &Value, from_at: &str| {
        add(
            &mut doc,
            json!({"type": "move", "bodies": [plate], "transform": {"type": "point_to_point",
                   "from": from, "from_occurrence": from_at,
                   "to": on_pin, "to_occurrence": at_second}}),
        )
    };
    let onto = moved(&on_plate, &plate_at.to_string());
    let between = moved(&on_pin, &at_first);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    all_ok(&doc);
    let on_plate = stored(&doc, onto)["transform"]["from"].clone();
    let top = place_of(&doc, pin, &pin_top);
    let plane = Plane {
        origin: [5.0, 5.0, 10.0],
        normal: [0.0, 0.0, 1.0],
    };
    let corners = [
        [0.0, 0.0, 10.0],
        [10.0, 0.0, 10.0],
        [10.0, 10.0, 10.0],
        [0.0, 10.0, 10.0],
    ];
    base_faces_lie_on(&doc, plane, corners);

    command(
        &mut doc,
        json!({"cmd": "discard_history", "component": "Sub", "flatten": true}),
    );
    all_ok(&doc);
    let [new_first, new_second] = [0.0, 300.0].map(|y| {
        let body = starting_at(&doc, sub, 1, y);
        json!({"body": body, "face": face_at(&doc, body, top)})
    });
    assert_ne!(new_first["face"], new_second["face"]);
    for (uid, from, from_at) in [(onto, on_plate, plate_at), (between, new_first, sub_at)] {
        let transform = stored(&doc, uid)["transform"].clone();
        assert_eq!(transform["from"], from, "{transform}");
        assert_eq!(transform["from_occurrence"], json!(from_at), "{transform}");
        assert_eq!(transform["to"], new_second, "{transform}");
        assert_eq!(transform["to_occurrence"], json!(sub_at), "{transform}");
    }
}

/// A post and a rail that meets it with its end, in a component Sub.
struct Timbers {
    doc: Document<MockKernel>,
    sub: ComponentUid,
    sub_at: OccurrenceUid,
    /// The rail's component, its occurrence, its body and the path to it.
    rail_in: ComponentUid,
    rail_occurrence: OccurrenceUid,
    rail: BodyUid,
    rail_at: String,
    post: BodyUid,
    post_at: String,
}

/// Each timber in a component of its own, or both in one.
fn timbers(together: bool) -> Timbers {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().adopts_bounds.set(true);
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    let (sub, sub_at) = doc
        .create_component(Some("Sub"), Transform::IDENTITY, true)
        .unwrap();
    let mut part = |name: Option<&str>, corner: [f64; 2], size: [f64; 3]| {
        let placed = name.map(|name| {
            doc.activate_component(sub).unwrap();
            doc.create_component(Some(name), Transform::IDENTITY, true)
                .unwrap()
        });
        let made = add(
            &mut doc,
            json!({"type": "box", "plane": "xy", "corner": corner, "length": size[0],
                   "width": size[1], "height": size[2], "operation": "new_body"}),
        );
        (BodyUid::new(made, 0), placed)
    };
    let (post, post_placed) = part(Some("Post"), [0.0, -10.0], [40.0, 40.0, 100.0]);
    let (rail, rail_placed) = part(
        (!together).then_some("Rail"),
        [-100.0, 0.0],
        [100.0, 20.0, 60.0],
    );
    let (_, post_occurrence) = post_placed.unwrap();
    let (rail_in, rail_occurrence) = rail_placed.or(post_placed).unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    Timbers {
        doc,
        sub,
        sub_at,
        rail_in,
        rail_occurrence,
        rail,
        rail_at: format!("{sub_at}/{rail_occurrence}"),
        post,
        post_at: format!("{sub_at}/{post_occurrence}"),
    }
}

impl Timbers {
    /// The face of the rail that meets the post.
    fn end(&self) -> String {
        format!("{}:side1", self.rail.feature)
    }

    /// Adds `joint` of the design between the rail and the post, which it
    /// names in the fields `other` and `other_at`.
    fn join(&mut self, mut joint: Value, other: &str, other_at: &str) -> FeatureUid {
        joint["body"] = json!(self.rail);
        joint["face"] = json!(self.end());
        joint["body_occurrence"] = json!(self.rail_at);
        joint[other] = json!(self.post);
        joint[other_at] = json!(self.post_at);
        add(&mut self.doc, joint)
    }

    fn tenon(&mut self) -> FeatureUid {
        let tenon = json!({"type": "mortise_tenon", "width": 40, "thickness": 8, "length": 25});
        self.join(tenon, "mortise_body", "mortise_occurrence")
    }
}

/// A joint of wood names its two parts and the end face of the first
/// (mitcad#7756): with both in a flattened component, the face follows by
/// the path of the body it is on, and the other part by its own. The joint
/// stays, so the new bodies are the parts as they were before it: each has
/// its faces of the joint once (mitcad#7759). A hidden part is kept for the
/// joint, hidden (mitcad#7773).
#[test]
fn flatten_follows_both_parts_of_a_wood_joint_each_by_its_own_path() {
    let wood = json!({"type": "wood_joint", "kind": "dado", "depth": 6});
    let tenon = json!({"type": "mortise_tenon", "width": 40, "thickness": 8, "length": 25});
    for (joint, other, other_at, hidden) in [
        (wood, "other", "other_occurrence", false),
        (tenon, "mortise_body", "mortise_occurrence", true),
    ] {
        let mut timbers = timbers(false);
        let count = |doc: &Document<MockKernel>, body| doc.body_shape(body).unwrap().faces.len();
        let bare = count(&timbers.doc, timbers.post);
        let joint = timbers.join(joint, other, other_at);
        let end = timbers.end();
        let Timbers {
            mut doc,
            sub,
            sub_at,
            rail,
            rail_occurrence,
            post,
            ..
        } = timbers;
        doc.set_occurrence_visible(rail_occurrence, !hidden)
            .unwrap();
        let faces = [rail, post].map(|body| count(&doc, body));
        assert!(faces[1] > bare, "the joint cuts the post");
        let placed = boxes(&doc);
        let end = place_of(&doc, rail, &end);
        let plane = Plane {
            origin: [0.0, 10.0, 30.0],
            normal: [1.0, 0.0, 0.0],
        };
        let corners = [
            [0.0, 0.0, 0.0],
            [0.0, 20.0, 0.0],
            [0.0, 20.0, 60.0],
            [0.0, 0.0, 60.0],
        ];
        base_faces_lie_on(&doc, plane, corners);

        command(
            &mut doc,
            json!({"cmd": "discard_history", "component": "Sub", "flatten": true}),
        );
        all_ok(&doc);
        assert_eq!(doc.component_bodies(sub).len(), 2);
        let new_rail = starting_at(&doc, sub, 0, -100.0);
        let new_post = doc
            .component_bodies(sub)
            .into_iter()
            .find(|b| *b != new_rail)
            .unwrap();
        let joint = stored(&doc, joint);
        assert_eq!(joint["body"], json!(new_rail), "{joint}");
        assert_eq!(
            joint["face"],
            json!(face_at(&doc, new_rail, end)),
            "{joint}"
        );
        assert_eq!(joint["body_occurrence"], json!(sub_at), "{joint}");
        assert_eq!(joint[other], json!(new_post), "{joint}");
        assert_eq!(joint[other_at], json!(sub_at), "{joint}");
        let again = [new_rail, new_post].map(|body| count(&doc, body));
        assert_eq!(again, faces, "the joint's faces are there once");
        assert_eq!(doc.body_attributes(new_rail).visible, !hidden);
        assert_eq!(boxes(&doc), placed);
    }
}

/// Where a change from outside cannot follow to the new bodies, Flatten is
/// refused and changes nothing (mitcad#7759): a cut that finds its bodies by
/// their components, a joint whose part was changed or moved after it, and
/// one whose parts would become one body. So it is where a feature outside
/// would lose or change what it reads (mitcad#7773): a hidden tool moved after
/// it, one that a feature inside uses up after it, and a component that another
/// is the mirror image of.
#[test]
fn flatten_is_refused_where_a_change_from_outside_would_apply_twice() {
    let blocked = |doc: &Document<MockKernel>, one_body: bool| {
        let plan = query(
            doc,
            json!({"query": "discard_history", "component": "Sub", "flatten": true,
                   "one_body_per_component": one_body}),
        );
        plan["blocked"].is_string()
    };
    let refused = |doc: &mut Document<MockKernel>, one_body: bool, what: &str| {
        assert!(blocked(doc, one_body), "{what}");
        let before = doc.to_json();
        let flatten = json!({"cmd": "discard_history", "component": "Sub", "flatten": true,
                             "one_body_per_component": one_body});
        assert!(doc.command(&flatten.to_string()).is_err(), "{what}");
        assert_eq!(doc.to_json(), before, "{what}");
    };
    // A block of 10 mm at the origin of the active component, cut out or
    // joined.
    let extrude = |doc: &mut Document<MockKernel>, more: Value| {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [-5.0, 0.0], &num(10.0), &num(10.0))
            .unwrap()
            .region;
        let mut definition = json!({"type": "extrude",
            "profiles": [{"sketch": sketch, "region": region}],
            "extent": {"type": "distance", "distance": 10}});
        for (key, value) in more.as_object().unwrap() {
            definition[key] = value.clone();
        }
        add(doc, definition);
    };

    let mut cut = timbers(false);
    assert!(!blocked(&cut.doc, false));
    let across = json!({"operation": "cut",
        "cut_scope": {"context": {"component": "C0", "occurrence": ""},
                      "targets": {"type": "explicit", "included": [
                          {"component": cut.rail_in, "occurrence": cut.rail_at}]}}});
    extrude(&mut cut.doc, across);
    refused(&mut cut.doc, false, "a cut across components");

    let mut changed = timbers(false);
    changed.tenon();
    assert!(!blocked(&changed.doc, false));
    changed.doc.activate_component(changed.rail_in).unwrap();
    let onto = json!({"operation": "join", "participants": [changed.rail]});
    extrude(&mut changed.doc, onto);
    refused(&mut changed.doc, false, "a part changed after the joint");

    let mut moved = timbers(false);
    moved.tenon();
    moved.doc.activate_component(moved.sub).unwrap();
    add(
        &mut moved.doc,
        json!({"type": "move_occurrence", "occurrences": [moved.rail_occurrence],
               "transform": {"type": "translate_xyz", "x": -50, "y": 0, "z": 0}}),
    );
    refused(&mut moved.doc, false, "a part moved after the joint");

    let mut hidden = timbers(false);
    let (target, _) = block(&mut hidden.doc);
    add(
        &mut hidden.doc,
        json!({"type": "combine", "target": target, "operation": "join", "keep_tools": true,
               "one_body": true,
               "tools": [{"body": hidden.rail, "occurrence": hidden.rail_at}]}),
    );
    let rail = hidden.rail_occurrence;
    hidden.doc.set_occurrence_visible(rail, false).unwrap();
    assert!(!blocked(&hidden.doc, false));
    hidden.doc.activate_component(hidden.sub).unwrap();
    add(
        &mut hidden.doc,
        json!({"type": "move_occurrence", "occurrences": [rail],
               "transform": {"type": "translate_xyz", "x": -50, "y": 0, "z": 0}}),
    );
    refused(&mut hidden.doc, false, "a hidden tool moved after its use");

    let mut spent = timbers(true);
    let (target, _) = block(&mut spent.doc);
    add(
        &mut spent.doc,
        json!({"type": "combine", "target": target, "operation": "join", "keep_tools": true,
               "one_body": true,
               "tools": [{"body": spent.rail, "occurrence": spent.rail_at}]}),
    );
    let both = spent.rail_occurrence;
    spent.doc.set_occurrence_visible(both, false).unwrap();
    assert!(!blocked(&spent.doc, false));
    spent.doc.activate_component(spent.rail_in).unwrap();
    add(
        &mut spent.doc,
        json!({"type": "combine", "target": spent.post, "operation": "join",
               "one_body": true, "tools": [spent.rail]}),
    );
    assert!(
        spent.doc.body_shape(spent.rail).is_none(),
        "the rail is used up"
    );
    refused(&mut spent.doc, false, "a hidden tool used up after its use");

    // As the mirror image of the rail's component has its bodies.
    let mut mirrored = timbers(false);
    add(
        &mut mirrored.doc,
        json!({"type": "derive", "bodies": [mirrored.rail],
               "from_component": mirrored.rail_in}),
    );
    refused(&mut mirrored.doc, false, "a mirrored component");

    let mut together = timbers(true);
    together.tenon();
    assert!(!blocked(&together.doc, false));
    refused(&mut together.doc, true, "both parts as one body");
}

/// Cuts of the design that stay name after Flatten what they named before
/// (mitcad#7767). An automatic one leaves out a part by name and one placed
/// twice by itself, and did not have a part made after it; an explicit one
/// includes a part it does not reach. None changes a new body, nor a part
/// that is placed once afterwards, as its other placement was in the
/// flattened component.
#[test]
fn flatten_leaves_alone_what_a_cut_of_the_design_left_alone() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().adopts_bounds.set(true);
    doc.kernel().cuts_by_bounds.set(true);
    let (plate, _) = block(&mut doc);
    let (sub, sub_at) = doc
        .create_component(Some("Sub"), Transform::IDENTITY, true)
        .unwrap();
    let part = |doc: &mut Document<MockKernel>, name: &str, x: f64| {
        doc.activate_component(sub).unwrap();
        let made = doc
            .create_component(Some(name), shift(x, 0.0, 0.0), true)
            .unwrap();
        block(doc);
        made
    };
    let (left, left_at) = part(&mut doc, "Left", 0.0);
    let (_, twice_at) = part(&mut doc, "Twice", 0.0);
    doc.activate_component(sub).unwrap();
    doc.copy_occurrence(twice_at, Some(shift(100.0, 0.0, 0.0)))
        .unwrap();
    let (far, far_at) = part(&mut doc, "Far", 50.0);
    let (shared, shared_at) = part(&mut doc, "Shared", 0.0);
    let shared_body = doc.component_bodies(shared)[0];
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let outside_at = doc
        .copy_occurrence(shared_at, Some(Transform::IDENTITY))
        .unwrap();
    let cut = |doc: &mut Document<MockKernel>, targets: Value| {
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [3.0, 3.0], &num(4.0), &num(4.0))
            .unwrap()
            .region;
        add(
            doc,
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                   "extent": {"type": "distance", "distance": 10}, "operation": "cut",
                   "cut_scope": {"context": {"component": "C0", "occurrence": ""},
                                 "targets": targets}}),
        )
    };
    let automatic = cut(
        &mut doc,
        json!({"type": "automatic", "excluded": [
            {"component": left, "occurrence": format!("{sub_at}/{left_at}")}]}),
    );
    let explicit = cut(
        &mut doc,
        json!({"type": "explicit", "included": [
            {"component": "C0", "occurrence": ""},
            {"component": far, "occurrence": format!("{sub_at}/{far_at}")}]}),
    );
    part(&mut doc, "Later", 0.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    all_ok(&doc);
    let placed = boxes(&doc);
    let history = |doc: &Document<MockKernel>, body| doc.body_shape(body).unwrap().history.clone();
    let plate_was = history(&doc, plate);

    command(
        &mut doc,
        json!({"cmd": "discard_history", "component": "Sub", "flatten": true}),
    );
    all_ok(&doc);
    assert_eq!(boxes(&doc), placed);
    assert_eq!(
        history(&doc, plate),
        plate_was,
        "the plate is cut as before"
    );
    let new = doc.component_bodies(sub);
    assert_eq!(new.len(), 6);
    for body in new.iter().chain([&shared_body]) {
        let history = history(&doc, *body);
        assert!(!history.starts_with("cut("), "{body}: {history}");
    }
    let far = starting_at(&doc, sub, 0, 50.0);
    let but_far: Vec<Value> = new
        .iter()
        .filter(|body| **body != far)
        .map(|body| json!({"component": sub, "occurrence": sub_at, "body": body}))
        .collect();
    let targets = |uid| stored(&doc, uid)["cut_scope"]["targets"].clone();
    let found = targets(automatic);
    assert_eq!(
        found["excluded"],
        json!([{"component": shared, "occurrence": outside_at}]),
        "{found}"
    );
    assert_eq!(found["excluded_bodies"], json!(but_far), "{found}");
    let found = targets(explicit);
    assert_eq!(
        found["included"],
        json!([{"component": "C0", "occurrence": ""},
               {"component": sub, "occurrence": sub_at}]),
        "{found}"
    );
    assert_eq!(found["excluded_bodies"], json!(but_far), "{found}");
}

/// A Combine of the design without Keep Tools uses up a body of the
/// component, its own or one of a part inside (mitcad#7767): the body is kept
/// for it as it was, also where the part is hidden. It is refused where the
/// part was moved after the Combine, which would find it at another place.
#[test]
fn a_tool_that_a_combine_of_the_design_uses_up_is_kept_for_it() {
    for (flatten, then) in [(false, ""), (true, ""), (true, "hidden"), (true, "moved")] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        let (target, _) = block(&mut doc);
        let (sub, sub_at) = doc
            .create_component(Some("Sub"), shift(5.0, 0.0, 0.0), true)
            .unwrap();
        let inside = flatten.then(|| {
            doc.create_component(Some("Part"), shift(0.0, 5.0, 0.0), true)
                .unwrap()
                .1
        });
        let (tool, _) = block(&mut doc);
        let tool_at = inside.map_or(sub_at.to_string(), |part| format!("{sub_at}/{part}"));
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let combine = add(
            &mut doc,
            json!({"type": "combine", "target": target, "operation": "join", "one_body": true,
                   "tools": [{"body": tool, "occurrence": tool_at}]}),
        );
        assert!(doc.body_shape(tool).is_none(), "the tool is used up");
        let discard = json!({"cmd": "discard_history", "component": "Sub", "flatten": flatten});
        if then == "hidden" {
            doc.set_occurrence_visible(inside.unwrap(), false).unwrap();
        }
        if then == "moved" {
            doc.activate_component(sub).unwrap();
            add(
                &mut doc,
                json!({"type": "move_occurrence", "occurrences": [inside],
                       "transform": {"type": "translate_xyz", "x": 20, "y": 0, "z": 0}}),
            );
            let before = doc.to_json();
            assert!(doc.command(&discard.to_string()).is_err());
            assert_eq!(doc.to_json(), before);
            continue;
        }
        let joined = boxes(&doc);
        let plan = command(&mut doc, discard);
        assert_eq!(plan["new_bodies"], json!(1), "{plan}");
        all_ok(&doc);
        let base = doc.features().find(|f| f.component == sub).unwrap().uid;
        assert_eq!(
            stored(&doc, combine)["tools"],
            json!([{"body": BodyUid::new(base, 0), "occurrence": sub_at}])
        );
        assert!(
            doc.component_bodies(sub).is_empty(),
            "the Combine uses it up"
        );
        assert_eq!(boxes(&doc), joined);
    }
}

/// Features of the design that name bodies of hidden parts without changing
/// them (mitcad#7773), a Combine with Keep Tools and a sketch on a face named
/// without its body: Flatten keeps these bodies for them, hidden, and no other
/// of a hidden part.
#[test]
fn flatten_keeps_the_hidden_bodies_that_features_outside_name() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().adopts_bounds.set(true);
    allow_attachments(&mut doc);
    let (target, _) = block(&mut doc);
    let (sub, sub_at) = doc
        .create_component(Some("Sub"), shift(5.0, 0.0, 0.0), true)
        .unwrap();
    let mut part = |y: f64| {
        doc.activate_component(sub).unwrap();
        let (_, placed) = doc
            .create_component(Some(&format!("Part {y}")), shift(0.0, y, 0.0), true)
            .unwrap();
        let (body, top) = block(&mut doc);
        doc.set_occurrence_visible(placed, false).unwrap();
        (body, top, format!("{sub_at}/{placed}"))
    };
    let (tool, _, tool_at) = part(5.0);
    let (_, top, top_at) = part(20.0);
    part(40.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let combine = add(
        &mut doc,
        json!({"type": "combine", "target": target, "operation": "join", "keep_tools": true,
               "one_body": true, "tools": [{"body": tool, "occurrence": tool_at}]}),
    );
    let sketch = command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": top}, "occurrence": top_at}),
    );
    let sketch: FeatureUid = sketch["uid"].as_str().unwrap().parse().unwrap();
    all_ok(&doc);
    // The mock kernel knows no plane of a base feature's face.
    for face in (1..=40).flat_map(|f| (0..=40).map(move |i| format!("F{f}:import({i})"))) {
        let plane = SurfaceGeometry::Plane {
            origin: [5.0, 5.0, 10.0],
            normal: [0.0, 0.0, 1.0],
        };
        doc.kernel().surfaces.borrow_mut().insert(face, plane);
    }
    let shown = boxes(&doc);

    let done = command(
        &mut doc,
        json!({"cmd": "discard_history", "component": "Sub", "flatten": true}),
    );
    assert_eq!(done["new_bodies"], json!(2), "{done}");
    all_ok(&doc);
    assert_eq!(boxes(&doc), shown);
    let [new_tool, stood_on] = [5.0, 20.0].map(|y| starting_at(&doc, sub, 1, y));
    for body in [new_tool, stood_on] {
        assert!(!doc.body_attributes(body).visible, "{body} is hidden");
    }
    assert_eq!(
        stored(&doc, combine)["tools"],
        json!([{"body": new_tool, "occurrence": sub_at}])
    );
    let sketch = stored(&doc, sketch);
    let face: FaceName = sketch["plane"]["face"].as_str().unwrap().parse().unwrap();
    assert!(
        doc.body_shape(stood_on).unwrap().faces.contains(&face),
        "{sketch}"
    );
    assert_eq!(sketch["plane_link"]["source"], json!(sub_at), "{sketch}");
}

/// A part placed in the flattened component and outside it, where an explicit
/// cut of the design machines it (mitcad#7774). With no other placement
/// outside, the cut would change the part itself afterwards, where the part
/// was moved to since: Flatten is refused. With one more it stays a machined
/// placement, moved, with a joint on its cut face. A cut that names the
/// placement but does not reach it leaves the part alone afterwards too.
#[test]
fn flatten_keeps_a_part_that_a_cut_of_the_design_machines_outside_or_is_refused() {
    for (reached, again) in [(true, false), (true, true), (false, false)] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        doc.kernel().cuts_by_bounds.set(true);
        block(&mut doc);
        let (sub, _) = doc
            .create_component(Some("Sub"), Transform::IDENTITY, true)
            .unwrap();
        let (part, inside_at) = doc
            .create_component(Some("Part"), shift(0.0, 100.0, 0.0), true)
            .unwrap();
        let (body, _) = block(&mut doc);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let place = |doc: &mut Document<MockKernel>, x: f64| {
            doc.copy_occurrence(inside_at, Some(shift(x, 0.0, 0.0)))
                .unwrap()
        };
        // Moved after the cut: off it where it is reached, else into it.
        let (at, to) = if reached { (0.0, 50.0) } else { (50.0, 0.0) };
        let outside_at = place(&mut doc, at);
        if again {
            place(&mut doc, 200.0);
        }
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [3.0, 3.0], &num(4.0), &num(4.0))
            .unwrap()
            .region;
        let cut = add(
            &mut doc,
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                   "extent": {"type": "distance", "distance": 10}, "operation": "cut",
                   "cut_scope": {"context": {"component": "C0", "occurrence": ""},
                                 "targets": {"type": "explicit", "included": [
                                     {"component": "C0", "occurrence": ""},
                                     {"component": part, "occurrence": outside_at}]}}}),
        );
        doc.set_occurrence_transform(outside_at, shift(to, 0.0, 0.0), false)
            .unwrap();
        // The body the placement outside shows, and how it was made.
        let shown = |doc: &Document<MockKernel>| {
            let instances = doc.instances();
            let mut there = instances.iter().filter(|i| i.path == [outside_at]);
            let body = there.next().unwrap().body;
            assert!(there.next().is_none(), "one body");
            (body, doc.body_shape(body).unwrap().history.clone())
        };
        let was = shown(&doc);
        assert_eq!(was.0 != body, reached, "machined where it is reached");
        let joint = reached.then(|| {
            let (_, holder_at) = doc
                .create_component(Some("Holder"), shift(0.0, 300.0, 0.0), true)
                .unwrap();
            let (holder, holder_top) = block(&mut doc);
            doc.activate_component(ComponentUid::ROOT).unwrap();
            add(
                &mut doc,
                json!({"type": "joint", "kind": "rigid",
                       "a": {"occurrence": holder_at,
                             "geometry": {"body": holder, "face": holder_top}},
                       "b": {"occurrence": outside_at,
                             "geometry": {"body": was.0, "face": format!("{cut}:end({region})")}}}),
            )
        });
        all_ok(&doc);
        let placed = boxes(&doc);
        let joined = joint.map(|joint| stored(&doc, joint));
        let flatten = json!({"cmd": "discard_history", "component": "Sub", "flatten": true});
        if reached && !again {
            let before = doc.to_json();
            assert!(doc.command(&flatten.to_string()).is_err());
            assert_eq!(doc.to_json(), before);
            continue;
        }

        command(&mut doc, flatten);
        all_ok(&doc);
        assert_eq!(doc.component_bodies(sub).len(), 1);
        assert_eq!(shown(&doc), was);
        assert_eq!(boxes(&doc), placed);
        assert_eq!(joint.map(|joint| stored(&doc, joint)), joined);
        let included = stored(&doc, cut)["cut_scope"]["targets"]["included"].clone();
        let names_it = included.to_string().contains(&format!("\"{part}\""));
        assert_eq!(names_it, reached, "{included}");
    }
}

/// Whether Discard History of `component` runs; where it does not, the query
/// says why and nothing is changed.
fn discards(doc: &mut Document<MockKernel>, component: &str, flatten: bool) -> bool {
    let plan = query(
        doc,
        json!({"query": "discard_history", "component": component, "flatten": flatten}),
    );
    let before = doc.to_json();
    let discard = json!({"cmd": "discard_history", "component": component, "flatten": flatten});
    let done = doc.command(&discard.to_string()).is_ok();
    assert_eq!(done, plan["blocked"].is_null(), "{plan}");
    assert!(done || doc.to_json() == before, "refused, but changed");
    done
}

/// A feature of the design that only reads a body comes after the new one
/// (mitcad#7776): a Combine with Keep Tools would join what a later feature
/// made of the component's body, or a part where it was moved to, and a joint
/// would place the parts anew. Discard History is refused. So it is for a part
/// that Flatten leaves placed, a sheet metal one, which is where it was moved to
/// from the start (mitcad#7795); without the move all stays as it is.
#[test]
fn a_body_that_a_feature_outside_read_before_a_change_keeps_its_history() {
    for (flatten, joined, stays) in [
        (false, false, false),
        (true, false, false),
        (true, true, false),
        (true, false, true),
        (true, true, true),
    ] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        let (target, target_top) = block(&mut doc);
        let (sub, sub_at) = doc
            .create_component(Some("Sub"), shift(5.0, 0.0, 0.0), true)
            .unwrap();
        if stays {
            block(&mut doc);
        }
        let inside = flatten.then(|| {
            doc.create_component(Some("Part"), shift(0.0, 5.0, 0.0), true)
                .unwrap()
                .1
        });
        let (tool, tool_top) = block(&mut doc);
        if stays {
            sheet(&mut doc);
        }
        let tool_at = inside.map_or(sub_at.to_string(), |part| format!("{sub_at}/{part}"));
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let reader = if joined {
            json!({"type": "joint", "kind": "rigid",
                   "a": {"occurrence": tool_at, "geometry": {"body": tool, "face": tool_top}},
                   "b": {"occurrence": "", "geometry": {"body": target, "face": target_top}}})
        } else {
            json!({"type": "combine", "target": target, "operation": "join", "keep_tools": true,
                   "one_body": true, "tools": [{"body": tool, "occurrence": tool_at}]})
        };
        add(&mut doc, reader);
        let blocked = |doc: &Document<MockKernel>| {
            let plan = json!({"query": "discard_history", "component": "Sub", "flatten": flatten});
            query(doc, plan)["blocked"].is_string()
        };
        assert!(!blocked(&doc), "nothing changed or moved it yet");

        doc.activate_component(sub).unwrap();
        let later = match inside {
            Some(part) => json!({"type": "move_occurrence", "occurrences": [part],
                "transform": {"type": "translate_xyz", "x": 20, "y": 0, "z": 0}}),
            None => json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 30,
                "width": 10, "height": 10, "operation": "join", "participants": [tool]}),
        };
        add(&mut doc, later);
        assert!(
            !discards(&mut doc, "Sub", flatten),
            "flatten: {flatten}, a joint: {joined}, stays placed: {stays}"
        );
        all_ok(&doc);
        if stays {
            doc.undo();
            let shown = boxes(&doc);
            assert!(discards(&mut doc, "Sub", true), "a joint: {joined}");
            all_ok(&doc);
            assert!(doc.assembly().occurrence(inside.unwrap()).is_some());
            assert_eq!(boxes(&doc), shown, "a joint: {joined}");
        }
    }
}

/// A feature of a part that Flatten leaves placed goes along with it
/// (mitcad#7795): a Combine in it with the body of the part beside it finds that
/// at another place where its own part alone was moved afterwards, and at the
/// same one where both were moved together.
#[test]
fn a_part_that_stays_placed_finds_what_was_moved_along_with_it() {
    for together in [false, true] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        let (sub, sub_at) = doc
            .create_component(Some("Sub"), shift(5.0, 0.0, 0.0), true)
            .unwrap();
        let (_, pin_at) = doc
            .create_component(Some("Pin"), shift(0.0, 5.0, 0.0), true)
            .unwrap();
        let (pin, _) = block(&mut doc);
        doc.activate_component(sub).unwrap();
        let (_, clip_at) = doc
            .create_component(Some("Clip"), Transform::IDENTITY, true)
            .unwrap();
        let (clip, _) = block(&mut doc);
        sheet(&mut doc);
        add(
            &mut doc,
            json!({"type": "combine", "target": clip, "operation": "join", "keep_tools": true,
                   "one_body": true, "tools": [{"body": pin,
                   "occurrence": format!("{sub_at}/{pin_at}"),
                   "context": format!("{sub_at}/{clip_at}")}]}),
        );
        doc.activate_component(sub).unwrap();
        let moved = if together {
            json!([pin_at, clip_at])
        } else {
            json!([clip_at])
        };
        add(
            &mut doc,
            json!({"type": "move_occurrence", "occurrences": moved,
                   "transform": {"type": "translate_xyz", "x": 20, "y": 0, "z": 0}}),
        );
        all_ok(&doc);
        let shown = boxes(&doc);
        assert_eq!(discards(&mut doc, "Sub", true), together);
        all_ok(&doc);
        assert_eq!(boxes(&doc), shown, "together: {together}");
    }
}

/// An automatic cut of the design and a part that Flatten leaves placed, moved
/// after the cut (mitcad#7795). Where the cut changed the part, it would miss it
/// afterwards: refused, but not without the move. Where the part was moved into
/// the cut's reach, the cut leaves it out by name.
#[test]
fn a_cut_of_the_design_does_not_find_a_part_that_stays_placed_elsewhere() {
    for hit in [true, false] {
        let (start, by) = if hit { (0.0, 50.0) } else { (50.0, -50.0) };
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        doc.kernel().cuts_by_bounds.set(true);
        block(&mut doc);
        let (sub, sub_at) = doc
            .create_component(Some("Sub"), Transform::IDENTITY, true)
            .unwrap();
        add(
            &mut doc,
            json!({"type": "box", "plane": "xy", "corner": [200, 0], "length": 10,
                   "width": 10, "height": 10, "operation": "new_body"}),
        );
        let (clip, clip_at) = doc
            .create_component(Some("Clip"), shift(start, 0.0, 0.0), true)
            .unwrap();
        let (body, _) = block(&mut doc);
        sheet(&mut doc);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [3.0, 3.0], &num(4.0), &num(4.0))
            .unwrap()
            .region;
        let cut = add(
            &mut doc,
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                   "extent": {"type": "distance", "distance": 10}, "operation": "cut",
                   "cut_scope": {"context": {"component": "C0", "occurrence": ""},
                                 "targets": {"type": "automatic"}}}),
        );
        let is_cut = |doc: &Document<MockKernel>| {
            let shape = doc.body_shape(body).unwrap();
            shape.history.starts_with("cut(")
        };
        assert_eq!(is_cut(&doc), hit);
        doc.activate_component(sub).unwrap();
        add(
            &mut doc,
            json!({"type": "move_occurrence", "occurrences": [clip_at],
                   "transform": {"type": "translate_xyz", "x": by, "y": 0, "z": 0}}),
        );
        if hit {
            assert!(!discards(&mut doc, "Sub", true), "the cut would miss it");
            doc.undo();
        }
        let shown = boxes(&doc);
        assert!(discards(&mut doc, "Sub", true));
        all_ok(&doc);
        assert_eq!(boxes(&doc), shown);
        assert_eq!(is_cut(&doc), hit, "from {start}");
        let excluded = &stored(&doc, cut)["cut_scope"]["targets"]["excluded"];
        let left_out = json!([{"component": clip, "occurrence": format!("{sub_at}/{clip_at}")}]);
        assert_eq!(*excluded == left_out, !hit, "{excluded}");
    }
}

/// A sketch and construction geometry read only the faces they are on
/// (mitcad#7776): a later change elsewhere on the body leaves them where they
/// are, and Discard History runs. A plane stands on the face's surface, a
/// sketch has its outline too, so it is refused where that has changed.
#[test]
fn a_change_beside_the_faces_that_features_outside_are_on_does_not_matter() {
    for (sketched, kept) in [("side3", true), ("bottom", false)] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        doc.kernel().box_faces.set(true);
        doc.kernel().box_face_outlines.set(true);
        let block = |corner: [f64; 2], length: f64| {
            json!({"type": "box", "plane": "xy", "corner": corner, "length": length,
                   "width": 30, "height": 20, "operation": "new_body"})
        };
        let (part, part_at) = doc
            .create_component(Some("Part"), Transform::IDENTITY, true)
            .unwrap();
        let made = add(&mut doc, block([0.0, 0.0], 40.0));
        let body = BodyUid::new(made, 0);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (_, other_at) = doc
            .create_component(Some("Other"), Transform::IDENTITY, true)
            .unwrap();
        allow_attachments(&mut doc);
        let mut link = json!({});
        link[body.to_string()] = json!({"source": part_at, "target": other_at});
        let bottom = json!({"body": body, "face": format!("{made}:bottom")});
        let plane = add(
            &mut doc,
            json!({"type": "construction_plane", "links": link,
                   "definition": {"type": "offset", "plane": bottom, "distance": 5}}),
        );
        let face = json!({"body": body, "face": format!("{made}:{sketched}")});
        let sketch = command(
            &mut doc,
            json!({"cmd": "sketch.create", "plane": face, "occurrence": part_at}),
        );
        let sketch: FeatureUid = sketch["uid"].as_str().unwrap().parse().unwrap();

        // The body made longer at its other end.
        doc.activate_component(part).unwrap();
        let mut longer = block([40.0, 0.0], 10.0);
        longer["operation"] = json!("join");
        longer["participants"] = json!([body]);
        add(&mut doc, longer);
        // The mock kernel knows no plane of a base feature's face.
        for face in (1..=40).flat_map(|f| (0..=40).map(move |i| format!("F{f}:import({i})"))) {
            let plane = SurfaceGeometry::Plane {
                origin: [0.0, 0.0, 0.0],
                normal: [0.0, 0.0, -1.0],
            };
            doc.kernel().surfaces.borrow_mut().insert(face, plane);
        }
        all_ok(&doc);

        assert_eq!(discards(&mut doc, "Part", false), kept, "{sketched}");
        all_ok(&doc);
        if kept {
            let new = doc.component_bodies(part)[0];
            assert_ne!(new, body);
            assert_eq!(stored(&doc, sketch)["plane"]["body"], json!(new));
            let plane = stored(&doc, plane);
            assert_eq!(plane["definition"]["plane"]["body"], json!(new), "{plane}");
        }
    }
}

/// A joint of the component between its own body's face and a part placed in
/// it stays, after the new body (mitcad#7786): where a later feature moved the
/// face, the part would go along, so Discard History is refused. A change
/// elsewhere on the body is no matter, and the part stays where it is.
#[test]
fn a_joint_the_component_keeps_leaves_its_part_where_it_is() {
    for (side, kept) in [("side3", true), ("side1", false)] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        doc.kernel().box_faces.set(true);
        doc.kernel().box_face_outlines.set(true);
        let block = |corner: [f64; 2], length: f64| {
            json!({"type": "box", "plane": "xy", "corner": corner, "length": length,
                   "width": 30, "height": 20, "operation": "new_body"})
        };
        let (part, _) = doc
            .create_component(Some("Part"), Transform::IDENTITY, true)
            .unwrap();
        let made = add(&mut doc, block([0.0, 0.0], 40.0));
        let body = BodyUid::new(made, 0);
        let start = shift(0.0, 100.0, 0.0);
        let (_, pin_at) = doc.create_component(Some("Pin"), start, true).unwrap();
        let pin = add(&mut doc, block([0.0, 0.0], 5.0));
        doc.activate_component(part).unwrap();
        let joint = add(
            &mut doc,
            json!({"type": "joint", "kind": "rigid",
                   "a": {"occurrence": pin_at, "geometry":
                         {"body": BodyUid::new(pin, 0), "face": format!("{pin}:bottom")}},
                   "b": {"occurrence": "", "geometry":
                         {"body": body, "face": format!("{made}:{side}")}}}),
        );

        // The body made longer: side1 is at that end, side3 at the other.
        let mut longer = block([40.0, 0.0], 10.0);
        longer["operation"] = json!("join");
        longer["participants"] = json!([body]);
        add(&mut doc, longer);
        // The mock kernel knows no plane of a base feature's face: side3's.
        for face in (1..=40).flat_map(|f| (0..=40).map(move |i| format!("F{f}:import({i})"))) {
            let plane = SurfaceGeometry::Plane {
                origin: [0.0, 15.0, 10.0],
                normal: [-1.0, 0.0, 0.0],
            };
            doc.kernel().surfaces.borrow_mut().insert(face, plane);
        }
        all_ok(&doc);
        let placed = doc.placement(pin_at);
        assert_ne!(placed, Some(start), "the joint placed the pin");

        assert_eq!(discards(&mut doc, "Part", false), kept, "{side}");
        all_ok(&doc);
        assert_eq!(doc.placement(pin_at), placed, "{side}");
        if kept {
            let new = doc.component_bodies(part)[0];
            assert_ne!(new, body);
            let joint = stored(&doc, joint);
            assert_eq!(joint["b"]["geometry"]["body"], json!(new), "{joint}");
        }
    }
}
