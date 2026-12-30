// SPDX-License-Identifier: MIT
//! Save Component as Design (mitcad#1057) with the mock kernel: a component
//! with sketches, a feature, a component inside it and a parameter of the
//! design is written as a design of its own and opened again to the same
//! bodies; its projection of another component's face and its sketch on that
//! face are listed and frozen, and so are a move's and a point pattern's
//! points picked on another component (mitcad#1069); Replace with a Link keeps
//! the design's bodies, their names (mitcad#7723) and placements in one undo
//! step. Review fixes (mitcad#1150): links inside an unsaved design are recorded from the
//! command's folder; a component placed twice inside refuses Replace;
//! annotations on the replaced bodies follow the base feature. A sketch at the
//! center of another component's face stays in its place in the saved design
//! (mitcad#6661). A later sketch's projections follow the faces' new names of
//! the link (mitcad#6460), and so do the painted faces of a body made
//! outside the component and the face settings of the bodies its features
//! make of it (mitcad#7676). A component replaced by its link keeps its
//! painted faces, also those of a feature and with the look of another
//! body, which follow the file, and the relief of a body made outside stays
//! on its face (mitcad#7681).

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::{FeatureDef, OccurrencePath, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Curve3, Kernel};
use mitcad_model::test_support::{allow_attachments, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::transform::Transform;
use mitcad_model::{
    Annotation, Document, FaceMaterial, FileFormat, InsertOptions, MeasureKind, MeasurePick,
};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

/// A 10 x 10 block as high as the design's parameter `height` in the
/// active component: its body and top face.
fn block(doc: &mut Document<MockKernel>) -> (BodyUid, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let extrude = def(json!({"type": "extrude",
        "profiles": [{"sketch": sketch, "region": region}],
        "extent": {"type": "distance", "distance": "height"},
        "operation": "new_body", "participants": []}));
    let uid = doc.add_feature(&extrude, None).unwrap().uid;
    (BodyUid::new(uid, 0), format!("{uid}:end({region})"))
}

/// Root with A:1 (O1) at (100, 0, 10) holding a block, and Box:1 (O2) at
/// (0, 50, -3) holding a block, Pin:1 (O3, a block of its own, where Box
/// is) and two sketches on A's top face: a linked projection of it
/// (`projected`) and a sketch on it (`on_face`). The blocks are as high as
/// the parameter `height` (10). Box is active.
struct Design {
    doc: Document<MockKernel>,
    component: ComponentUid,
    projected: FeatureUid,
    on_face: FeatureUid,
    /// Box's block: its body and top face.
    box_block: (BodyUid, String),
    /// Pin's block: its body and top face.
    pin_block: (BodyUid, String),
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("height", 10.0, "").unwrap();
    doc.create_component(Some("A"), shift(100.0, 0.0, 10.0), true)
        .unwrap();
    let (body, face) = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (component, _) = doc
        .create_component(Some("Box"), shift(0.0, 50.0, -3.0), true)
        .unwrap();
    let box_block = block(&mut doc);
    doc.create_component(Some("Pin"), Transform::IDENTITY, true)
        .unwrap();
    let pin_block = block(&mut doc);
    doc.activate_component(component).unwrap();
    allow_attachments(&mut doc);
    // A's top face's edges in A's coordinates.
    let square: Vec<Curve3> = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
        .iter()
        .zip([[10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 0.0]])
        .map(|(a, b)| Curve3::Line {
            start: [a[0], a[1], 10.0],
            end: [b[0], b[1], 10.0],
        })
        .collect();
    *doc.kernel().curves.borrow_mut() = square;
    let projected = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": projected, "source": face, "body": body,
               "linked": true, "occurrence": "O1"}),
    );
    let on_face = command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": face, "body": body},
               "occurrence": "O1"}),
    )["uid"]
        .clone();
    let uid = |v: &Value| -> FeatureUid { v.as_str().unwrap().parse().unwrap() };
    let design = Design {
        projected: uid(&projected),
        on_face: uid(&on_face),
        doc,
        component,
        box_block,
        pin_block,
    };
    for f in design.doc.features() {
        assert!(
            design.doc.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            design.doc.status(f.uid)
        );
    }
    design
}

/// The boxes of the visible bodies whose occurrence path starts with
/// `under`, moved by `moved` after their placement, sorted.
fn boxes(doc: &Document<MockKernel>, under: &[OccurrenceUid], moved: Transform) -> Vec<[f64; 6]> {
    let mut out: Vec<[f64; 6]> = doc
        .instances()
        .into_iter()
        .filter(|i| i.visible && i.path.starts_with(under))
        .map(|i| {
            let shape = doc.body_shape(i.body).unwrap();
            let placed = doc
                .kernel()
                .transform_shape(shape, &moved.after(&i.transform), None)
                .unwrap();
            let b = placed.bounds.unwrap();
            [b.min[0], b.min[1], b.min[2], b.max[0], b.max[1], b.max[2]]
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

fn same_boxes(a: &[[f64; 6]], b: &[[f64; 6]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.iter().zip(y).all(|(p, q)| (p - q).abs() <= 1e-6))
}

fn named(doc: &Document<MockKernel>, name: &str) -> FeatureUid {
    doc.features()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .uid
}

#[test]
fn a_component_saved_as_a_design_opens_to_the_same_bodies() {
    let dir = mitcad_model::testing::unique_temp_dir("1057-save");
    let Design {
        mut doc,
        component,
        projected,
        on_face,
        ..
    } = design();
    let projected_name = doc.feature(projected).unwrap().name.clone();
    let on_face_name = doc.feature(on_face).unwrap().name.clone();

    // The root and a linked component are not offered.
    let root = query(
        &doc,
        json!({"query": "save_component_as_design", "component": "C0"}),
    );
    assert!(
        root["blocked"]
            .as_str()
            .is_some_and(|b| b.contains("the design itself")),
        "{root}"
    );

    // The dialog lists the references outside Box before saving: both on
    // A:1, frozen.
    let listed = query(
        &doc,
        json!({"query": "save_component_as_design", "component": "Box"}),
    );
    assert_eq!(listed["blocked"], Value::Null, "{listed}");
    let references = listed["references"].as_array().unwrap();
    let kinds: Vec<&str> = references
        .iter()
        .map(|r| r["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["projection", "sketch_plane"], "{listed}");
    for r in references {
        assert_eq!(r["target"], "A:1", "{r}");
        assert_eq!(r["frozen"], true, "{r}");
    }
    assert_eq!(
        references[0]["message"],
        format!("{projected_name}: its projection of A:1, frozen at its current geometry")
    );

    let before = doc.to_json();
    let path = dir.join("Box.mitcad");
    let saved = command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": component,
               "path": path, "base": dir}),
    );
    assert_eq!(saved["replaced"], false);
    assert_eq!(saved["link"], Value::Null);
    assert_eq!(saved["references"].as_array().unwrap().len(), 2);
    // The design does not change.
    assert_eq!(doc.to_json(), before);

    // Opened again: Box is the root, Pin a component in it, the parameter
    // the design's own, and every feature builds.
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    for f in opened.features() {
        assert!(
            opened.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            opened.status(f.uid)
        );
        assert!(f.component.is_root() || opened.assembly().name(f.component) == "Pin");
    }
    let names: Vec<&str> = opened
        .assembly()
        .components
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["Pin"]);
    assert!(opened.parameters().find("height").is_some());

    // The same bodies, in Box's coordinates, within 1e-6 mm.
    let original = boxes(&doc, &[OccurrenceUid(2)], shift(0.0, -50.0, 3.0));
    let reopened = boxes(&opened, &[], Transform::IDENTITY);
    assert_eq!(original.len(), 2);
    assert!(
        same_boxes(&original, &reopened),
        "{original:?} != {reopened:?}"
    );

    // The projection is frozen: its curves where A's face is now (A's
    // (0, 0) at (100, -50) in Box), no longer linked.
    let sketch = named(&opened, &projected_name);
    let s = query(&opened, json!({"query": "sketch", "uid": sketch}));
    assert!(
        s["projections"].as_array().is_none_or(|p| p.is_empty()),
        "{s}"
    );
    let mut corners: Vec<[f64; 2]> = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "point")
        .map(|e| [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()])
        .collect();
    corners.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(corners.len(), 4, "{s}");
    assert!((corners[0][0] - 100.0).abs() < 1e-6 && (corners[0][1] + 50.0).abs() < 1e-6);
    // The sketch on A's face lies where the face is now: z = 10 + 10 in the
    // design, 23 in Box.
    let sketch = named(&opened, &on_face_name);
    let s = query(&opened, json!({"query": "sketch", "uid": sketch}));
    assert_eq!(s["plane_link"], Value::Null, "{s}");
    let origin: Vec<f64> = s["frame"]["origin"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert!(
        origin
            .iter()
            .zip([0.0, 0.0, 23.0])
            .all(|(a, b)| (a - b).abs() < 1e-6),
        "{s}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A move and a point pattern of Box take their points from a vertex of
/// A:1 (mitcad#1069): saved, both are listed as cut references, frozen
/// where the vertex is now, and the new design opens to the same bodies.
#[test]
fn points_picked_on_another_component_are_frozen() {
    let dir = mitcad_model::testing::unique_temp_dir("1069-points");
    let mut doc = Document::new(MockKernel::default());
    let (_, a) = doc
        .create_component(Some("A"), shift(100.0, 0.0, 10.0), true)
        .unwrap();
    let corner = doc
        .add_feature(
            &def(
                json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                        "width": 10, "height": 10, "operation": "new_body"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    // A's vertex at (10, 0, 10) in A: (110, 0, 20) in the design, and
    // (110, -50, 23) in Box.
    let vertex = format!("V{{{corner}:side0|{corner}:side1|{corner}:top}}")
        .parse::<mitcad_model::topo::VertexName>()
        .unwrap()
        .to_string();
    doc.kernel()
        .vertex_points
        .borrow_mut()
        .insert(vertex.clone(), [10.0, 0.0, 10.0]);
    let point = json!({"body": BodyUid::new(corner, 0), "vertex": vertex});
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (component, _) = doc
        .create_component(Some("Box"), shift(0.0, 50.0, -3.0), true)
        .unwrap();
    let body = BodyUid::new(
        doc.add_feature(
            &def(
                json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 4,
                        "width": 4, "height": 4, "operation": "new_body"}),
            ),
            None,
        )
        .unwrap()
        .uid,
        0,
    );
    let moved = doc
        .add_feature(
            &def(json!({"type": "move", "bodies": [body],
                "transform": {"type": "point_to_point", "from": {"point": [0, 0, 0]},
                    "to": point, "to_occurrence": a.to_string()}})),
            None,
        )
        .unwrap()
        .uid;
    let pattern = doc
        .add_feature(
            &def(json!({"type": "pattern_at_points",
                "objects": {"type": "bodies", "bodies": [body]},
                "targets": [{"point": point, "occurrence": a.to_string()}]})),
            None,
        )
        .unwrap()
        .uid;
    for f in doc.features() {
        assert!(
            doc.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            doc.status(f.uid)
        );
    }
    let move_name = doc.feature(moved).unwrap().name.clone();
    let pattern_name = doc.feature(pattern).unwrap().name.clone();

    // Listed before saving, not refused.
    let listed = query(
        &doc,
        json!({"query": "save_component_as_design", "component": "Box"}),
    );
    assert_eq!(listed["blocked"], Value::Null, "{listed}");
    let references = listed["references"].as_array().unwrap();
    let features: Vec<&str> = references
        .iter()
        .map(|r| r["feature_name"].as_str().unwrap())
        .collect();
    assert_eq!(features, [move_name.as_str(), pattern_name.as_str()]);
    for r in references {
        assert_eq!(r["kind"], "point", "{r}");
        assert_eq!(r["target"], "A:1", "{r}");
        assert_eq!(r["frozen"], true, "{r}");
    }
    assert_eq!(
        references[0]["message"],
        format!("{move_name}: its point on A:1, frozen at its current geometry")
    );

    let before = doc.to_json();
    let path = dir.join("Box.mitcad");
    let saved = command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": component,
               "path": path, "base": dir}),
    );
    assert_eq!(saved["references"], listed["references"], "{saved}");
    assert_eq!(doc.to_json(), before);

    // Opened again: every feature builds, to the same bodies in Box's
    // coordinates within 1e-6 mm.
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    for f in opened.features() {
        assert!(
            opened.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            opened.status(f.uid)
        );
    }
    let original = boxes(&doc, &[OccurrenceUid(2)], shift(0.0, -50.0, 3.0));
    let reopened = boxes(&opened, &[], Transform::IDENTITY);
    assert_eq!(original.len(), 2);
    assert!(
        same_boxes(&original, &reopened),
        "{original:?} != {reopened:?}"
    );
    // The move's point is a fixed one where A's vertex is in Box.
    let frozen = opened.feature(named(&opened, &move_name)).unwrap();
    let mitcad_model::features::FeatureDef::Move(m) = &frozen.def else {
        panic!("{:?}", frozen.def);
    };
    let mitcad_model::features::moves::MoveSpec::PointToPoint {
        to: mitcad_model::features::GeomRef::FixedPoint(to),
        to_occurrence: None,
        ..
    } = &m.transform
    else {
        panic!("{:?}", m.transform);
    };
    assert!(
        to.iter()
            .zip([110.0, -50.0, 23.0])
            .all(|(p, q)| (p - q).abs() <= 1e-6),
        "{to:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The bodies show the same painted faces too, a feature's and a face's
/// own with its filament material, and they follow the file when the link is
/// read again (mitcad#7681, mitcad#7687).
#[test]
fn replace_with_a_link_keeps_the_bodies_and_placements() {
    let dir = mitcad_model::testing::unique_temp_dir("1057-replace");
    let Design {
        mut doc,
        component,
        box_block,
        pin_block,
        ..
    } = design();
    // Two bodies with names, one in the component inside it, and one with
    // a generated name (mitcad#7723).
    let (unnamed, _) = block(&mut doc);
    let (lid, hinge) = (box_block.0, pin_block.0);
    doc.rename_body(lid, "Lid").unwrap();
    doc.rename_body(hinge, "Hinge").unwrap();
    let generated = doc.body_name(unnamed);
    doc.set_occurrence_grounded(OccurrenceUid(2), true).unwrap();
    doc.set_feature_appearance(&[box_block.0.feature], Some("paint_green"))
        .unwrap();
    doc.set_face_appearance_with(
        pin_block.0,
        &[pin_block.1],
        Some("paint_red"),
        FaceMaterial::Set("pla"),
    )
    .unwrap();
    let painted = [box_block.0, pin_block.0].map(|b| shown_faces(&doc, b));
    let count = painted.each_ref().map(|b| b.iter().flatten().count());
    assert_eq!(count, [6, 1]);
    let all = boxes(&doc, &[], Transform::IDENTITY);
    let placed = doc.assembly().occurrence(OccurrenceUid(2)).unwrap().clone();

    let path = dir.join("Box.mitcad");
    let saved = command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Box",
               "path": path, "base": dir, "replace": true}),
    );
    assert_eq!(saved["replaced"], true, "{saved}");
    assert_eq!(saved["link"], "Box.mitcad");

    // Box is a linked component of the file now: a base feature, no
    // features or components of its own; its occurrence stays where it
    // was, grounded.
    let link = doc
        .assembly()
        .component(component)
        .unwrap()
        .link
        .clone()
        .unwrap();
    assert_eq!(link.path, "Box.mitcad");
    let own: Vec<&str> = doc
        .features()
        .filter(|f| f.component == component)
        .map(|f| f.def.type_name())
        .collect();
    assert_eq!(own, ["base"]);
    assert!(!doc.assembly().components.iter().any(|c| c.name == "Pin"));
    let now = doc.assembly().occurrence(OccurrenceUid(2)).unwrap();
    assert_eq!(now.transform, placed.transform);
    assert!(now.grounded);
    for f in doc.features() {
        assert!(
            doc.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            doc.status(f.uid)
        );
    }
    // The design's bodies and positions are the same as before.
    let after = boxes(&doc, &[], Transform::IDENTITY);
    assert!(same_boxes(&all, &after), "{all:?} != {after:?}");
    let linked = doc.component_bodies(component);
    // Box's block and Pin's, by the names given above; the third body has
    // no looks.
    let shown = |doc: &Document<MockKernel>| -> Vec<_> {
        ["Lid", "Hinge"]
            .iter()
            .map(|name| {
                let body = linked.iter().find(|b| doc.body_name(**b) == *name);
                shown_faces(doc, *body.expect("the linked body"))
            })
            .collect()
    };
    assert_eq!(shown(&doc), painted);

    // The linked bodies have their names at once, and Update All Links
    // finds nothing to take from the unchanged file (mitcad#7723).
    let mut linked: Vec<String> = doc
        .component_bodies(component)
        .into_iter()
        .map(|b| doc.body_name(b))
        .collect();
    linked.sort();
    assert_eq!(linked.len(), 3, "{linked:?}");
    assert!(linked[0].starts_with("Body"), "{linked:?}");
    assert_eq!(linked[1..], ["Hinge", "Lid"]);
    let before = doc.to_json();
    let done = doc.update_link(None, Some(&dir)).unwrap();
    assert!(done.updated.is_empty(), "{:?}", done.messages);
    assert_eq!(done.messages, ["Every linked design is up to date"]);
    assert_eq!(doc.to_json(), before);

    // The link is followed when the design opens: the file is as saved.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let messages = reopened.update_links(Some(&dir)).unwrap();
    assert!(messages.is_empty(), "{messages:?}");
    reopened.recompute();
    assert_eq!(shown(&reopened), painted);

    // Pin's face is painted otherwise in the file.
    let text = std::fs::read_to_string(&path).unwrap();
    let mut file = Document::from_json(&text, MockKernel::default()).unwrap();
    file.recompute();
    let pin = file.component_bodies(component_named(&file, "Pin"))[0];
    let face = file.face_appearances(pin).pop().unwrap().face;
    file.set_face_appearance(pin, &[face], Some("paint_yellow"))
        .unwrap();
    file.save_file(&path, FileFormat::Auto).unwrap();
    let messages = reopened.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 1, "{messages:?}");
    let mut repainted = painted[1].clone();
    for (look, _) in repainted.iter_mut().flatten() {
        *look = "paint_yellow".to_owned();
    }
    assert_eq!(shown(&reopened), [painted[0].clone(), repainted]);

    // One undo step brings Box's features back, and its bodies' names.
    assert_eq!(
        doc.undo().as_deref(),
        Some("Replace Box with a Link to Box.mitcad")
    );
    assert!(doc.assembly().component(component).unwrap().link.is_none());
    assert!(doc.assembly().components.iter().any(|c| c.name == "Pin"));
    assert_eq!(
        [lid, hinge, unnamed].map(|b| doc.body_name(b)),
        ["Lid", "Hinge", generated.as_str()]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The features of `doc` of the component `component` and type `kind`.
fn features_of(doc: &Document<MockKernel>, component: ComponentUid, kind: &str) -> Vec<FeatureUid> {
    doc.features()
        .filter(|f| f.component == component && f.def.type_name() == kind)
        .map(|f| f.uid)
        .collect()
}

fn component_named(doc: &Document<MockKernel>, name: &str) -> ComponentUid {
    doc.assembly()
        .components
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no component {name}"))
        .uid
}

/// A design never saved has no folder of its own: the links of the
/// linked components inside the saved one are read from the folder the
/// command gives, as the replace link is (mitcad#1150), and recorded
/// relative to the new file.
#[test]
fn links_inside_an_unsaved_design_are_read_from_the_given_folder() {
    let dir = mitcad_model::testing::unique_temp_dir("1150-base");
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    let mut part = Document::new(MockKernel::default());
    part.add_feature(
        &def(
            json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 4,
                    "width": 4, "height": 4, "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    std::fs::write(dir.join("parts").join("Pin.mitcad"), part.to_json()).unwrap();

    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("height", 10.0, "").unwrap();
    let (component, _) = doc
        .create_component(Some("Box"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc);
    let options = InsertOptions {
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };
    let (pin, _) = doc.insert_component("parts/Pin.mitcad", &options).unwrap();
    let recorded = |doc: &Document<MockKernel>, pin: ComponentUid| {
        doc.assembly()
            .component(pin)
            .unwrap()
            .link
            .as_ref()
            .unwrap()
            .path
            .clone()
    };
    assert_eq!(recorded(&doc, pin), "parts/Pin.mitcad");

    let path = dir.join("Box.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": component,
               "path": path, "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let opened = Document::from_json(&text, MockKernel::default()).unwrap();
    let copied = component_named(&opened, "Pin");
    assert_eq!(recorded(&opened, copied), "parts/Pin.mitcad");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Pin placed twice in Box: its two placements' bodies are one body, which
/// the outer references name without the placement, so Replace with a
/// Link is refused with Pin named, before anything is written
/// (mitcad#1150).
#[test]
fn replace_is_refused_while_a_component_is_placed_twice_inside() {
    let dir = mitcad_model::testing::unique_temp_dir("1150-twice");
    let Design {
        mut doc, component, ..
    } = design();
    let pin = component_named(&doc, "Pin");
    doc.add_occurrence(pin, component, shift(20.0, 0.0, 0.0))
        .unwrap();
    let before = doc.to_json();
    let path = dir.join("Box.mitcad");
    let error = doc
        .command(
            &json!({"cmd": "save_component_as_design", "component": "Box",
                    "path": path, "base": dir, "replace": true})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("Pin is placed in it more than once"),
        "{error}"
    );
    assert!(!path.exists());
    assert_eq!(doc.to_json(), before);
    // Saved without Replace, it is a design of its own as before.
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Box",
               "path": path, "base": dir}),
    );
    assert!(path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A distance from a face of Box's block to Pin's body inside Box: after
/// Replace with a Link both picks name the base feature's bodies, the face
/// one of its faces, Pin's seen at Box's occurrence (mitcad#1150).
#[test]
fn annotations_on_a_replaced_component_follow_its_base_feature() {
    let dir = mitcad_model::testing::unique_temp_dir("1150-annotation");
    let Design {
        mut doc, component, ..
    } = design();
    let pin = component_named(&doc, "Pin");
    let box_body = BodyUid::new(features_of(&doc, component, "extrude")[0], 0);
    let pin_body = BodyUid::new(features_of(&doc, pin, "extrude")[0], 0);
    let face = doc.body_shape(box_body).unwrap().faces[0].clone();
    let mut gap = Annotation::new(
        "Gap",
        MeasureKind::Distance,
        "",
        MeasurePick {
            body: Some(box_body),
            face: Some(face.clone()),
            occurrence: Some(OccurrencePath(vec![OccurrenceUid(2)])),
            ..MeasurePick::default()
        },
    );
    gap.b = Some(MeasurePick {
        body: Some(pin_body),
        occurrence: Some(OccurrencePath(vec![OccurrenceUid(2), OccurrenceUid(3)])),
        ..MeasurePick::default()
    });
    doc.add_annotation(gap).unwrap();

    let path = dir.join("Box.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Box",
               "path": path, "base": dir, "replace": true}),
    );
    let base = doc
        .assembly()
        .component(component)
        .unwrap()
        .link
        .as_ref()
        .unwrap()
        .feature;
    let gap = doc.annotations().iter().find(|a| a.name == "Gap").unwrap();
    let a = gap.a.body.unwrap();
    let b = gap.b.as_ref().unwrap().body.unwrap();
    for body in [a, b] {
        assert_eq!(body.feature, base, "{gap:?}");
        assert!(doc.body_shape(body).is_some(), "{body} is not there");
    }
    assert_ne!(a, b);
    let renamed = gap.a.face.as_ref().unwrap();
    assert_eq!(renamed.feature, base, "{gap:?}");
    assert_ne!(*renamed, face);
    assert_eq!(
        gap.a.occurrence,
        Some(OccurrencePath(vec![OccurrenceUid(2)]))
    );
    assert_eq!(
        gap.b.as_ref().unwrap().occurrence,
        Some(OccurrencePath(vec![OccurrenceUid(2)])),
        "Pin's placement inside Box is gone"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every feature of the design builds.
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

/// An extrusion in the root up to `face` of `body`, read in the occurrence
/// `source` (`object_links`, mitcad#104): its uid.
fn extrude_up_to(
    doc: &mut Document<MockKernel>,
    body: BodyUid,
    face: &str,
    source: &str,
) -> FeatureUid {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(2.0), &num(2.0))
        .unwrap()
        .region;
    let links = json!({body.to_string(): {"source": source}});
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "to_object",
                          "object": {"type": "face", "body": body, "face": face}},
               "object_links": links, "operation": "new_body"}}),
    );
    let uid: FeatureUid = added["uid"].as_str().unwrap().parse().unwrap();
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    uid
}

/// Replace with a Link of Box with an extrusion of the root up to a face
/// of a body Box shows (mitcad#1144): the extrusion's link map is keyed by
/// the base feature's body that holds it now, its link's source ends at
/// Box:1, and every feature builds, also when the design is opened again.
fn replace_keeps_the_outer_link(source: &str, block: fn(&Design) -> (BodyUid, String), index: u32) {
    let dir = mitcad_model::testing::unique_temp_dir("1144-links");
    let design = design();
    let (body, face) = block(&design);
    let Design {
        mut doc, component, ..
    } = design;
    let extrusion = extrude_up_to(&mut doc, body, &face, source);

    let saved = command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Box",
               "path": dir.join("Box.mitcad"), "base": dir, "replace": true}),
    );
    assert_eq!(saved["replaced"], true, "{saved}");
    let base: Vec<FeatureUid> = doc
        .features()
        .filter(|f| f.component == component)
        .map(|f| f.uid)
        .collect();
    assert_eq!(base.len(), 1);
    all_ok(&doc);
    let linked = BodyUid::new(base[0], index).to_string();
    let def = query(
        &doc,
        json!({"query": "feature", "uid": extrusion.to_string()}),
    );
    assert_eq!(
        def["def"]["object_links"],
        json!({linked.clone(): {"source": "O2"}}),
        "{def}"
    );
    assert_eq!(
        def["def"]["extent"]["object"]["body"],
        json!(linked),
        "{def}"
    );

    // The design as saved keeps the map: opened again, the extrusion builds.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let messages = reopened.update_links(Some(&dir)).unwrap();
    assert!(messages.is_empty(), "{messages:?}");
    reopened.recompute();
    all_ok(&reopened);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replace_with_a_link_ends_outer_links_through_it_at_its_occurrence() {
    // Pin's block, read through Box:1 in Pin:1: the base feature's second
    // body, read in Box:1.
    replace_keeps_the_outer_link("O2/O3", |d| d.pin_block.clone(), 1);
}

/// A construction plane of the root on Box's construction plane
/// (`datum_links`, mitcad#1035) would lose it, since a linked component
/// keeps no construction geometry: Replace with a Link is refused, the
/// plane named, before anything is written (mitcad#1144).
#[test]
fn replace_with_a_link_refuses_outer_datums_on_its_datums() {
    let dir = mitcad_model::testing::unique_temp_dir("1144-datums");
    let Design { mut doc, .. } = design();
    let plane = doc
        .add_feature(
            &def(json!({"type": "construction_plane",
                "definition": {"type": "offset", "plane": "xy", "distance": 20}})),
            None,
        )
        .unwrap()
        .uid;
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let outer = doc
        .add_feature(
            &def(json!({"type": "construction_plane",
                "definition": {"type": "offset", "plane": plane, "distance": 10},
                "datum_links": {plane.to_string(): {"source": "O2"}}})),
            None,
        )
        .unwrap()
        .uid;
    let outer_name = doc.feature(outer).unwrap().name.clone();
    let path = dir.join("Box.mitcad");
    let error = doc
        .command(
            &json!({"cmd": "save_component_as_design", "component": "Box",
                    "path": path, "base": dir, "replace": true})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("cannot be replaced by a link") && error.contains(&outer_name),
        "{error}"
    );
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Whether two placements are the same within 1e-6 mm.
fn same_placement(a: Transform, b: Transform) -> bool {
    let near = |x: &f64, y: &f64| (x - y).abs() <= 1e-6;
    a.linear
        .iter()
        .zip(&b.linear)
        .all(|(ra, rb)| ra.iter().zip(rb).all(|(x, y)| near(x, y)))
        && a.translation
            .iter()
            .zip(&b.translation)
            .all(|(x, y)| near(x, y))
}

/// Box's block is cut with A's, and a later sketch of Box projects the face
/// the cut left, named by A's block, which is painted on Box's block. In
/// the saved design that block is a frozen body, and the projection names
/// its face (mitcad#6460), as does the painted face (mitcad#7676).
#[test]
fn a_projection_of_a_frozen_body_s_face_follows_its_new_name() {
    let dir = mitcad_model::testing::unique_temp_dir("6460-frozen");
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("height", 10.0, "").unwrap();
    doc.create_component(Some("A"), shift(100.0, 0.0, 10.0), true)
        .unwrap();
    let (tool, face) = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (component, _) = doc
        .create_component(Some("Box"), shift(0.0, 50.0, -3.0), true)
        .unwrap();
    let (target, _) = block(&mut doc);
    let link = json!({tool.to_string(): {"source": "O1"}});
    doc.add_feature(
        &def(json!({"type": "combine", "target": target, "tools": [tool],
            "operation": "cut", "keep_tools": true, "tool_links": link})),
        None,
    )
    .unwrap();
    *doc.kernel().curves.borrow_mut() = vec![Curve3::Line {
        start: [0.0, 0.0, 0.0],
        end: [10.0, 0.0, 0.0],
    }];
    let sketch = project(&mut doc, target, &face, None);
    let name = doc.feature(sketch).unwrap().name.clone();
    doc.set_face_appearance(target, std::slice::from_ref(&face), Some("paint_red"))
        .unwrap();
    let painted = shown_faces(&doc, target);
    assert_eq!(painted.iter().flatten().count(), 1);

    let path = dir.join("Box.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": component,
               "path": path, "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    let frozen = features_of(&opened, ComponentUid::ROOT, "base");
    assert_eq!(frozen.len(), 1, "the frozen copy of A's block");
    let made = features_of(&opened, ComponentUid::ROOT, "extrude")[0];
    assert_eq!(shown_faces(&opened, BodyUid::new(made, 0)), painted);
    // The cut's tool, and no part of the new design: hidden.
    let copy = BodyUid::new(frozen[0], 0);
    let combine = features_of(&opened, ComponentUid::ROOT, "combine")[0];
    let FeatureDef::Combine(c) = &opened.feature(combine).unwrap().def else {
        unreachable!();
    };
    assert_eq!(c.tools[0].body, copy);
    let placed = opened.instances().into_iter().find(|i| i.body == copy);
    assert!(!placed.expect("the copy is placed").visible);
    let (source, _) = projection_of(&opened, named(&opened, &name));
    assert!(
        source.starts_with(&format!("{}:import(", frozen[0])),
        "{source}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Cell holds a linked machine and a grounded plate, and a rigid joint
/// from a face of the machine's body to the plate's top. The machine shown
/// by its envelope keeps the joint's frame on that face (mitcad#1276);
/// Cell saved as a design keeps that frame in its copy of the link, named
/// as the copied joint names the face, so the joint places the machine
/// there as in this design (mitcad#1319).
#[test]
fn a_linked_design_shown_by_its_envelope_keeps_its_joint_frames() {
    use mitcad_model::FeatureStatus;
    use mitcad_model::datum::SurfaceGeometry;

    let dir = mitcad_model::testing::unique_temp_dir("1319-envelope-frames");
    let mut machine = Document::new(MockKernel::default());
    machine
        .add_feature(
            &def(
                json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 4,
                        "width": 4, "height": 4, "operation": "new_body"}),
            ),
            None,
        )
        .unwrap();
    std::fs::write(dir.join("Machine.mitcad"), machine.to_json()).unwrap();

    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("height", 10.0, "").unwrap();
    let (cell, _) = doc
        .create_component(Some("Cell"), Transform::IDENTITY, true)
        .unwrap();
    let (_, plate) = doc
        .create_component(Some("Plate"), shift(0.0, 0.0, -50.0), true)
        .unwrap();
    let (plate_body, plate_top) = block(&mut doc);
    doc.activate_component(cell).unwrap();
    doc.set_occurrence_grounded(plate, true).unwrap();
    let options = InsertOptions {
        base: Some(dir.clone()),
        name: Some("Machine".to_owned()),
        ..InsertOptions::default()
    };
    let (linked, placed) = doc.insert_component("Machine.mitcad", &options).unwrap();
    let machine_body = doc
        .bodies()
        .iter()
        .find(|b| doc.body_component(b.uid) == Some(linked))
        .unwrap()
        .uid;
    // A face of the machine's body: a plane at its bottom.
    let machine_face = doc.body_shape(machine_body).unwrap().faces[0].to_string();
    doc.kernel().surfaces.borrow_mut().insert(
        machine_face.clone(),
        SurfaceGeometry::Plane {
            origin: [2.0, 2.0, 0.0],
            normal: [0.0, 0.0, -1.0],
        },
    );
    let joint = command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": placed.to_string(),
                     "geometry": {"body": machine_body, "face": machine_face}},
               "b": {"occurrence": plate.to_string(),
                     "geometry": {"body": plate_body, "face": plate_top}}}),
    );
    assert_eq!(joint["error"], Value::Null, "{joint}");
    let joint: FeatureUid = joint["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.feature(joint).unwrap().component, cell);
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok));
    let joined = doc.placement(placed).unwrap();
    assert!(!same_placement(joined, Transform::IDENTITY));

    // The machine, its component's only occurrence, by its envelope: the
    // link keeps the joint's frame and the joint its placement.
    let shown = command(
        &mut doc,
        json!({"cmd": "set_link_envelope", "occurrence": placed.to_string(),
               "detail": 4, "base": dir}),
    );
    assert_eq!(shown["changed"], json!(true), "{shown}");
    let link = |doc: &Document<MockKernel>, component: ComponentUid| {
        doc.assembly()
            .component(component)
            .and_then(|c| c.link.clone())
            .unwrap()
    };
    assert_eq!(link(&doc, linked).envelope, Some(4.0));
    assert_eq!(link(&doc, linked).frames.len(), 1);
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok));
    assert!(same_placement(doc.placement(placed).unwrap(), joined));

    // Cell saved as a design and opened: its link keeps the frame, on the
    // face the copied joint names, and the joint places the machine there.
    let path = dir.join("Cell.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": cell,
               "path": path, "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    let copied = component_named(&opened, "Machine");
    let kept = link(&opened, copied);
    assert_eq!(kept.envelope, Some(4.0));
    assert_eq!(kept.frames.len(), 1, "{:?}", kept.frames);
    let copied_joint = opened
        .features()
        .find(|f| matches!(f.def, FeatureDef::Joint(_)))
        .unwrap();
    let FeatureDef::Joint(origins) = &copied_joint.def else {
        unreachable!()
    };
    assert!(
        [&origins.a.geometry, &origins.b.geometry].contains(&&kept.frames[0].geometry),
        "{:?} not in {origins:?}",
        kept.frames[0].geometry
    );
    assert_eq!(
        opened.status(copied_joint.uid),
        Some(&FeatureStatus::Ok),
        "{:?}",
        opened.status(copied_joint.uid)
    );
    let occurrence = opened.assembly().occurrences_of(copied).next().unwrap().uid;
    assert!(same_placement(
        opened.placement(occurrence).unwrap(),
        joined
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A sketch at the center of A:1's top face, moved 2 along the face
/// (mitcad#6661): the fixed frame of the saved design lies at the center
/// already, so the origin goes with the link and the move is made once.
#[test]
fn a_sketch_at_the_center_of_another_components_face_stays_in_its_place() {
    use mitcad_model::FeatureStatus;

    let dir = mitcad_model::testing::unique_temp_dir("6661-save");
    let Design {
        mut doc,
        component,
        on_face,
        ..
    } = design();
    let plane = query(&doc, json!({"query": "feature", "uid": on_face}))["def"]["plane"].clone();
    let (face, body) = (plane["face"].as_str().unwrap(), &plane["body"]);
    // The outline of A's top face, in A's coordinates.
    let top: FaceName = face.parse().unwrap();
    let extrude = face.split(':').next().unwrap();
    let sides = ["c1[c4,c2]", "c2[c1,c3]", "c3[c2,c4]", "c4[c3,c1]"];
    let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    let outline = (0..4)
        .map(|i| {
            let side: FaceName = format!("{extrude}:side({})", sides[i]).parse().unwrap();
            let ([x0, y0], [x1, y1]) = (corners[i], corners[(i + 1) % 4]);
            let curve = Curve3::Line {
                start: [x0, y0, 10.0],
                end: [x1, y1, 10.0],
            };
            (EdgeName::new(top.clone(), side), curve)
        })
        .collect();
    doc.kernel()
        .face_boundaries
        .borrow_mut()
        .insert(face.to_owned(), outline);
    let sketch = command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": face, "body": body},
               "occurrence": "O1", "origin": "face_center"}),
    )["uid"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
               "width": 3, "height": 2}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": sketch, "x": 2}),
    );
    let sketch: FeatureUid = sketch.as_str().unwrap().parse().unwrap();
    let stored = query(&doc, json!({"query": "feature", "uid": sketch}));
    assert_eq!(stored["def"]["origin"], "face_center", "{stored}");
    assert!(stored["def"]["plane_link"].is_object(), "{stored}");
    let frame = |doc: &Document<MockKernel>, uid: FeatureUid| -> Vec<f64> {
        let shown = query(doc, json!({"query": "sketch", "uid": uid}));
        ["origin", "x_axis", "y_axis"]
            .into_iter()
            .flat_map(|key| shown["frame"][key].as_array().unwrap().clone())
            .map(|v| v.as_f64().unwrap())
            .collect()
    };
    let same = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
    // The center (5, 5, 10) of A's face in Box's coordinates, moved by 2.
    let before = frame(&doc, sketch);
    assert!(same(&before[..3], &[107.0, -45.0, 23.0]), "{before:?}");
    let name = doc.feature(sketch).unwrap().name.clone();

    let path = dir.join("Box.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": component,
               "path": path, "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    let saved = named(&opened, &name);
    assert_eq!(opened.status(saved), Some(&FeatureStatus::Ok));
    let stored = query(&opened, json!({"query": "feature", "uid": saved}));
    for gone in ["origin", "plane_link"] {
        assert_eq!(stored["def"][gone], Value::Null, "{stored}");
    }
    let now = frame(&opened, saved);
    assert!(same(&now, &before), "{now:?}, was {before:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The source and the body of a sketch's only projection.
fn projection_of(doc: &Document<MockKernel>, sketch: FeatureUid) -> (String, String) {
    let feature = query(doc, json!({"query": "feature", "uid": sketch.to_string()}));
    let projection = &feature["def"]["projections"][0];
    let text = |key: &str| {
        projection[key]
            .as_str()
            .unwrap_or_else(|| panic!("no {key}: {feature}"))
            .to_owned()
    };
    (text("source"), text("body"))
}

/// A linked projection of `face` of `body` in a new sketch of the active
/// component, seen through `occurrence` when given.
fn project(
    doc: &mut Document<MockKernel>,
    body: BodyUid,
    face: &str,
    occurrence: Option<&str>,
) -> FeatureUid {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    let mut projected = json!({"cmd": "sketch.project", "sketch": sketch, "source": face,
                               "body": body, "linked": true});
    if let Some(occurrence) = occurrence {
        projected["occurrence"] = json!(occurrence);
    }
    command(doc, projected);
    sketch.as_str().unwrap().parse().unwrap()
}

/// A sketch of the root projects Box's top face: Replace with a Link gives
/// the face a new name, which the projection takes (mitcad#6460).
#[test]
fn a_projection_of_a_replaced_component_s_face_follows_its_new_name() {
    let dir = mitcad_model::testing::unique_temp_dir("6460-replace");
    let Design {
        mut doc,
        component,
        box_block: (body, face),
        ..
    } = design();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let sketch = project(&mut doc, body, &face, Some("O2"));
    all_ok(&doc);
    assert_eq!(projection_of(&doc, sketch), (face, body.to_string()));
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Box",
               "path": dir.join("Box.mitcad"), "base": dir, "replace": true}),
    );
    let base = features_of(&doc, component, "base")[0];
    let (source, on) = projection_of(&doc, sketch);
    assert!(source.starts_with(&format!("{base}:import(")), "{source}");
    assert_eq!(on, BodyUid::new(base, 0).to_string());
    all_ok(&doc);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What each face of a body shows of its own, in the kernel's order: the
/// appearance and the filament material.
fn shown_faces(doc: &Document<MockKernel>, body: BodyUid) -> Vec<Option<(String, Option<String>)>> {
    let faces = doc.kernel().faces(doc.body_shape(body).unwrap()).unwrap();
    let mut shown = vec![None; faces.len()];
    for look in doc.face_appearances(body) {
        for (face, shown) in faces.iter().zip(&mut shown) {
            if face.names.iter().any(|name| look.faces.contains(name)) {
                *shown = Some((look.appearance.clone(), look.material.clone()));
            }
        }
    }
    shown
}

/// A block painted by its extrusion, its bottom by itself and in a filament
/// material of its own, is made a component and split there. The new piece
/// is printed on the block's top, and a side of the block and the cut are
/// painted on it. The saved design's bodies show and print the same.
#[test]
fn faces_of_a_body_made_outside_keep_what_they_have_in_the_saved_design() {
    let dir = mitcad_model::testing::unique_temp_dir("7676-made");
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("height", 10.0, "").unwrap();
    let (body, top) = block(&mut doc);
    let names: Vec<String> = doc
        .kernel()
        .faces(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .map(|face| face.names[0].clone())
        .collect();
    let at = |role: &str| names.iter().position(|n| n.contains(role)).unwrap();
    let (bottom, side) = (names[at(":start(")].clone(), names[at(":side(")].clone());
    doc.set_feature_appearance(&[body.feature], Some("paint_blue"))
        .unwrap();
    doc.set_face_appearance_with(body, &[bottom], Some("paint_red"), FaceMaterial::Set("pla"))
        .unwrap();

    let component = doc.components_from_bodies(&[body]).unwrap()[0].1;
    doc.activate_component(component).unwrap();
    let split = doc
        .add_feature(
            &def(json!({"type": "split_body", "bodies": [body], "tool": "yz", "offset": 5})),
            None,
        )
        .unwrap()
        .uid;
    all_ok(&doc);
    let piece = doc
        .bodies()
        .iter()
        .map(|b| b.uid)
        .find(|b| b.feature == split)
        .expect("the new piece");
    doc.set_face_appearance_with(piece, &[side], Some("paint_red"), FaceMaterial::Set("abs"))
        .unwrap();
    doc.set_face_appearance(piece, &[format!("{split}:split")], Some("paint_red"))
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_print_orientation", "uid": piece, "face": top}),
    );
    let down = |doc: &Document<MockKernel>, body| doc.print_bed_down(body).unwrap().unwrap().down;
    assert_eq!(down(&doc, piece), [0.0, 0.0, 1.0]);
    let before = [body, piece].map(|b| shown_faces(&doc, b));
    // Every face but the cut of the piece that kept the block's id.
    let painted = before.each_ref().map(|b| b.iter().flatten().count());
    assert_eq!(painted, [names.len(), names.len() + 1]);

    let path = dir.join("Block.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": component,
               "path": path, "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    all_ok(&opened);
    let base = features_of(&opened, ComponentUid::ROOT, "base")[0];
    // The copy's faces are in the block's order; only its top points up.
    for i in 0..names.len() {
        let up = if i == at(":end(") { 1.0 } else { -1.0 };
        opened.kernel().surfaces.borrow_mut().insert(
            format!("{base}:import({i})"),
            SurfaceGeometry::Plane {
                origin: [0.0; 3],
                normal: [0.0, 0.0, up],
            },
        );
    }
    let split = features_of(&opened, ComponentUid::ROOT, "split_body")[0];
    let bodies = [BodyUid::new(base, 0), BodyUid::new(split, piece.index)];
    assert_eq!(bodies.map(|b| shown_faces(&opened, b)), before);
    assert_eq!(down(&opened, bodies[1]), [0.0, 0.0, 1.0]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A block with a hole is made a component and shelled there, which takes
/// its bottom away: its other faces have other places than on the block. It
/// has relief on a side and on the wall's inside along it. In the saved
/// design the same faces have it, and the hole's are known as such, though
/// the Hole feature stays behind (mitcad#7681).
#[test]
fn the_relief_of_a_body_made_outside_stays_on_its_faces_in_the_saved_design() {
    let dir = mitcad_model::testing::unique_temp_dir("7681-relief");
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("height", 10.0, "").unwrap();
    let (body, top) = block(&mut doc);
    let faces = doc.kernel().faces(doc.body_shape(body).unwrap()).unwrap();
    let (bottom, side) = (faces[0].names[0].clone(), faces[5].names[0].clone());
    assert!(bottom.contains(":start(") && side.contains(":side("));
    doc.add_feature(
        &def(json!({"type": "hole",
            "placement": {"type": "face", "body": body, "face": top, "points": [[5, 5, 10]]},
            "diameter": 3, "extent": {"type": "through_all"}})),
        None,
    )
    .unwrap();
    let component = doc.components_from_bodies(&[body]).unwrap()[0].1;
    doc.activate_component(component).unwrap();
    let shell = doc
        .add_feature(
            &def(json!({"type": "shell", "body": body, "faces": [bottom], "inside": 1})),
            None,
        )
        .unwrap()
        .uid;
    all_ok(&doc);
    command(
        &mut doc,
        json!({"cmd": "set_print_appearance", "uid": body, "setting":
               {"depth": 0.5, "scope": "only",
                "faces": [side, format!("{shell}:offset({side})")]}}),
    );
    // Which faces have relief, and what made each, in the kernel's order.
    let relief = |doc: &Document<MockKernel>, body: BodyUid| {
        let (setting, inherited) = doc.print_appearance(body).unwrap();
        let faces = doc
            .print_appearance_faces(body, setting, inherited)
            .unwrap();
        (faces.picked, faces.kinds)
    };
    let before = relief(&doc, body);
    assert_eq!(before.0.iter().filter(|picked| **picked).count(), 2);
    assert!(before.1.iter().any(|kinds| !kinds.is_empty()));

    let path = dir.join("Block.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": component,
               "path": path, "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    all_ok(&opened);
    assert!(features_of(&opened, ComponentUid::ROOT, "hole").is_empty());
    let base = features_of(&opened, ComponentUid::ROOT, "base")[0];
    assert_eq!(relief(&opened, BodyUid::new(base, 0)), before);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A black block cut into a white one with Keep Appearances leaves black
/// faces. They are black in the component replaced by its link, and still
/// when the file changed otherwise and the link was read again
/// (mitcad#7681).
#[test]
fn faces_that_keep_their_look_stay_so_in_the_link_of_a_replaced_component() {
    let dir = mitcad_model::testing::unique_temp_dir("7681-kept");
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("height", 10.0, "").unwrap();
    let (component, _) = doc
        .create_component(Some("Box"), Transform::IDENTITY, true)
        .unwrap();
    let (white, _) = block(&mut doc);
    let (black, _) = block(&mut doc);
    doc.set_body_appearance(white, Some("paint_white")).unwrap();
    doc.set_body_appearance(black, Some("paint_black")).unwrap();
    doc.add_feature(
        &def(json!({"type": "combine", "target": white, "tools": [black],
            "operation": "cut", "keep_appearances": true})),
        None,
    )
    .unwrap();
    all_ok(&doc);
    let kept: Vec<(usize, String)> = doc
        .kept_face_looks(white)
        .into_iter()
        .map(|look| (look.index, look.appearance))
        .collect();
    assert!(!kept.is_empty() && kept.iter().all(|(_, look)| look == "paint_black"));

    let path = dir.join("Box.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": component,
               "path": path, "base": dir, "replace": true}),
    );
    let linked = doc.component_bodies(component)[0];
    let painted = |doc: &Document<MockKernel>| -> Vec<(usize, String)> {
        shown_faces(doc, linked)
            .into_iter()
            .enumerate()
            .filter_map(|(i, look)| Some((i, look?.0)))
            .collect()
    };
    assert_eq!(painted(&doc), kept);

    let text = std::fs::read_to_string(&path).unwrap();
    let mut file = Document::from_json(&text, MockKernel::default()).unwrap();
    file.recompute();
    file.add_parameter("unused", 1.0, "").unwrap();
    file.save_file(&path, FileFormat::Auto).unwrap();
    let messages = doc.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(painted(&doc), kept);
    let _ = std::fs::remove_dir_all(&dir);
}
