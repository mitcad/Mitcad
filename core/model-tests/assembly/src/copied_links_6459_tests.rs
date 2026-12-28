// SPDX-License-Identifier: MIT
//! Copies of features that refer to other components (mitcad#6459), with
//! the mock kernel. In an assembly whose parts are copied with it, a weld,
//! a hub's spline mated with the shaft's, a reference of another part's
//! faces and a 3D sketch (an attachment, a reference curve, a point on a
//! face, a relation with a face's plane; one converted from a planar
//! sketch with the plane and the projection it keeps) refer to the copied
//! parts at the copied occurrences: each copied definition is the original
//! one with every feature and occurrence renamed to its copy, and it
//! builds. Copied without the part it refers to, a feature keeps the
//! original's geometry where it was picked.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, EntityUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::sketch::Ref;
use mitcad_model::test_support::{allow_attachments, def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{FaceName, SegmentKey};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

fn all_ok(doc: &Document<MockKernel>) {
    for f in doc.features() {
        assert_eq!(
            doc.status(f.uid),
            Some(&FeatureStatus::Ok),
            "{} ({})",
            f.name,
            f.def.type_name()
        );
    }
}

/// The active assembly component O1 of the root, empty.
fn assembly(doc: &mut Document<MockKernel>) -> (ComponentUid, OccurrenceUid) {
    doc.create_component(Some("Assembly"), Transform::IDENTITY, true)
        .unwrap()
}

/// A component placed at `at` in `parent`, active.
fn part(
    doc: &mut Document<MockKernel>,
    parent: ComponentUid,
    name: &str,
    at: Transform,
) -> (ComponentUid, OccurrenceUid) {
    doc.activate_component(parent).unwrap();
    doc.create_component(Some(name), at, true).unwrap()
}

/// The names the features of `components` get when they are copied now:
/// the next feature ids, in the timeline's order.
fn names_of_copies(
    doc: &Document<MockKernel>,
    components: &[ComponentUid],
) -> BTreeMap<String, String> {
    let next = doc.features().map(|f| f.uid.0).max().unwrap_or(0) + 1;
    doc.features()
        .filter(|f| components.contains(&f.component))
        .zip(next..)
        .map(|(f, copy)| (f.uid.to_string(), FeatureUid(copy).to_string()))
        .collect()
}

/// `value` with every feature and occurrence id renamed as `names` says.
/// A definition's own parameters (`d5`) are other ones in a copy: only
/// that there is one is kept.
fn renamed(value: &Value, names: &BTreeMap<String, String>) -> Value {
    let text = value.to_string();
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    for c in text.chars().chain([' ']) {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        let number = word.strip_prefix('d').unwrap_or_default();
        if let Some(name) = names.get(&word) {
            out.push_str(name);
        } else if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
            out.push('d');
        } else {
            out.push_str(&word);
        }
        word.clear();
        out.push(c);
    }
    serde_json::from_str(&out).unwrap()
}

fn stored(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))["def"].clone()
}

/// Pastes the assembly `occurrence` holds as a new one in the root, and
/// adds the copied occurrences to `names`: the assembly's, then those of
/// its parts in their order.
fn paste(
    doc: &mut Document<MockKernel>,
    occurrence: OccurrenceUid,
    names: &mut BTreeMap<String, String>,
) -> ComponentUid {
    let original = doc.assembly().occurrence(occurrence).unwrap().component;
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (copy, placed) = doc
        .paste_new(occurrence, Some(shift(0.0, 1000.0, 0.0)))
        .unwrap();
    names.insert(occurrence.to_string(), placed.to_string());
    let children = |c: ComponentUid| -> Vec<String> {
        doc.assembly()
            .children(c)
            .map(|o| o.uid.to_string())
            .collect()
    };
    names.extend(children(original).into_iter().zip(children(copy)));
    copy
}

/// Each original's copy is the original renamed, and everything builds.
fn assert_copied(doc: &Document<MockKernel>, names: &BTreeMap<String, String>) {
    for (original, copy) in names.iter().filter(|(uid, _)| uid.starts_with('F')) {
        assert_eq!(
            renamed(&stored(doc, copy), &BTreeMap::new()),
            renamed(&stored(doc, original), names),
            "{original} copied as {copy}"
        );
    }
    all_ok(doc);
}

#[test]
fn a_copied_weld_joins_the_copied_parts() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().copies_by_bounds.set(true);
    let (assembly, occurrence) = assembly(&mut doc);
    // A post and a rail whose end stands against the post's side.
    let (post, post_at) = part(&mut doc, assembly, "Post", shift(100.0, 0.0, 0.0));
    let post_box = add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 40, "width": 40,
               "height": 500, "symmetric": true, "operation": "new_body"}),
    );
    let (rail, rail_at) = part(&mut doc, assembly, "Rail", shift(140.0, 0.0, 0.0));
    let rail_box = add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 5], "length": 420, "width": 30,
               "height": 30, "operation": "new_body"}),
    );
    doc.activate_component(assembly).unwrap();
    let (post_body, rail_body) = (BodyUid::new(post_box, 0), BodyUid::new(rail_box, 0));
    let link = |at: OccurrenceUid| json!({"source": format!("{occurrence}/{at}"), "target": occurrence.to_string()});
    add(
        &mut doc,
        json!({"type": "weld", "kind": "fillet", "body": rail_body, "other": post_body, "size": 4,
               "links": {rail_body.to_string(): link(rail_at), post_body.to_string(): link(post_at)}}),
    );
    // A second rail 2 beyond the first, two copies of one component welded
    // across the gap (mitcad#7511).
    let far_at = doc
        .copy_occurrence(rail_at, Some(shift(562.0, 0.0, 0.0)))
        .unwrap();
    add(
        &mut doc,
        json!({"type": "weld", "kind": "groove", "body": rail_body, "other": rail_body, "size": 4,
               "angle": 0, "links": {rail_body.to_string(): link(far_at)},
               "other_link": link(rail_at)}),
    );
    all_ok(&doc);

    let mut names = names_of_copies(&doc, &[assembly, post, rail]);
    paste(&mut doc, occurrence, &mut names);
    assert_copied(&doc, &names);
    let welds = query(&doc, json!({"query": "welds"}));
    assert_eq!(welds["welds"].as_array().unwrap().len(), 4, "{welds}");
}

/// A round bar on XY about the origin in the active component: its
/// extrusion and the name of its side face.
fn bar(doc: &mut Document<MockKernel>, diameter: f64, length: f64) -> (FeatureUid, FaceName) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let circle = doc.add_circle(sketch, [0.0, 0.0], &num(diameter)).unwrap();
    let bar = doc
        .add_feature(
            &extrude(sketch, &[&circle.region], length, "new_body", &[]),
            None,
        )
        .unwrap()
        .uid;
    let side = FaceName::side(bar, SegmentKey::closed(circle.curves[0]));
    (bar, side)
}

/// The mock kernel's bore of 50 across at a hub's wall `face`.
fn bore(doc: &Document<MockKernel>, face: &str) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [0.0; 3],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 25.0,
            length: 20.0,
            internal: true,
        },
    );
}

#[test]
fn a_copied_hub_mates_the_copied_shaft_and_alone_the_shaft_it_was_made_for() {
    let mut doc = Document::new(MockKernel::default());
    let (assembly, occurrence) = assembly(&mut doc);
    let (shaft, shaft_at) = part(&mut doc, assembly, "Shaft", Transform::IDENTITY);
    let (shaft_bar, side) = bar(&mut doc, 62.5, 40.0);
    let outside = add(
        &mut doc,
        json!({"type": "shaft_spline", "body": BodyUid::new(shaft_bar, 0), "face": side,
               "standard": "iso_4156", "module": 2.5, "teeth": 24, "fit": "f"}),
    );
    let (hub, hub_at) = part(&mut doc, assembly, "Hub", shift(0.0, 0.0, 10.0));
    let (hub_bar, wall) = bar(&mut doc, 80.0, 20.0);
    let wall = wall.to_string();
    bore(&doc, &wall);
    let source = format!("{occurrence}/{shaft_at}");
    let inside = add(
        &mut doc,
        json!({"type": "shaft_spline", "body": BodyUid::new(hub_bar, 0), "face": wall,
               "mate": outside,
               "mate_link": {"source": source, "target": format!("{occurrence}/{hub_at}")}}),
    );
    all_ok(&doc);

    // The whole assembly: the copied hub mates the copied shaft.
    let mut names = names_of_copies(&doc, &[assembly, shaft, hub]);
    let bore_of = |names: &BTreeMap<String, String>| {
        renamed(&json!(wall), names).as_str().unwrap().to_owned()
    };
    bore(&doc, &bore_of(&names));
    paste(&mut doc, occurrence, &mut names);
    assert_copied(&doc, &names);

    // The hub alone: the shaft it was made for, seen from the copy.
    let names = names_of_copies(&doc, &[hub]);
    bore(&doc, &bore_of(&names));
    doc.activate_component(assembly).unwrap();
    let (_, placed) = doc.paste_new(hub_at, None).unwrap();
    let copy = stored(&doc, &names[&inside.to_string()]);
    assert_eq!(copy["mate"], json!(outside), "{copy}");
    assert_eq!(
        copy["mate_link"],
        json!({"source": source, "target": format!("{occurrence}/{placed}")}),
        "{copy}"
    );
    all_ok(&doc);
}

/// A 60 x 40 x 20 block on XY in the active component: its extrusion and
/// the name of its top face.
fn block(doc: &mut Document<MockKernel>) -> (FeatureUid, FaceName) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(40.0))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 20.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (block, FaceName::end(block, region))
}

#[test]
fn a_copied_reference_reads_the_copied_part_and_alone_the_one_it_was_made_of() {
    let mut doc = Document::new(MockKernel::default());
    let (assembly, occurrence) = assembly(&mut doc);
    let (source, source_at) = part(&mut doc, assembly, "Source", shift(0.0, 0.0, 30.0));
    let (made, top) = block(&mut doc);
    let (reader, reader_at) = part(&mut doc, assembly, "Reader", Transform::IDENTITY);
    let link = json!({"source": format!("{occurrence}/{source_at}"),
                      "target": format!("{occurrence}/{reader_at}")});
    let reference = add(
        &mut doc,
        json!({"type": "reference_faces", "sources": [
            {"body": BodyUid::new(made, 0), "link": link, "faces": [top]}]}),
    );
    all_ok(&doc);

    let mut names = names_of_copies(&doc, &[assembly, source, reader]);
    paste(&mut doc, occurrence, &mut names);
    assert_copied(&doc, &names);

    // The reader alone.
    let names = names_of_copies(&doc, &[reader]);
    doc.activate_component(assembly).unwrap();
    let (_, placed) = doc.paste_new(reader_at, None).unwrap();
    let mut wanted = stored(&doc, &reference.to_string());
    wanted["sources"][0]["link"]["target"] = json!(format!("{occurrence}/{placed}"));
    assert_eq!(stored(&doc, &names[&reference.to_string()]), wanted);
    all_ok(&doc);
}

#[test]
fn a_copied_3d_sketch_refers_to_the_copied_part() {
    let mut doc = Document::new(MockKernel::default());
    let (assembly, occurrence) = assembly(&mut doc);
    let (source, source_at) = part(&mut doc, assembly, "Source", shift(0.0, 0.0, 30.0));
    let (made, top) = block(&mut doc);
    let body = BodyUid::new(made, 0);
    let helix = add(
        &mut doc,
        json!({"type": "helix_curve", "axis": {"origin": [10, 0, 0], "direction": [0, 0, 1]},
               "radius": 5, "pitch": 4, "revolutions": 3}),
    );
    let datum = add(
        &mut doc,
        json!({"type": "construction_point",
               "definition": {"type": "coordinates", "frame": "origin", "x": 1, "y": 2, "z": 3}}),
    );
    // Two upright lines that cross the plane of the block's top.
    let upright = doc.add_sketch(SketchPlane::Xz).unwrap().uid;
    let lines = doc
        .add_rectangle(upright, [0.0, -30.0], &num(30.0), &num(60.0))
        .unwrap()
        .curves;
    doc.activate_component(assembly).unwrap();
    allow_attachments(&mut doc);
    let path = format!("{occurrence}/{source_at}");
    let link = json!({"source": path, "target": occurrence.to_string()});
    let sketch = add(
        &mut doc,
        json!({"type": "spatial_sketch", "support": "xy",
               "points": [{"id": "p1", "at": [1, 2, 30]}, {"id": "p2", "at": [9, 9, 45]},
                          {"id": "p3", "at": [20, 5, 48]}],
               "curves": [{"id": "c4", "type": "reference",
                           "source": {"feature": helix, "link": link}}],
               "constraints": [
                   {"id": "k5", "type": "attach", "point": "p1",
                    "source": {"datum": datum, "link": link}},
                   {"id": "k6", "type": "on_face", "point": "p2",
                    "source": {"body": body, "face": top, "link": link}},
                   {"id": "k7", "type": "on_plane", "points": ["p3"],
                    "plane": {"face": {"body": body, "face": top, "link": link}}}]}),
    );
    // One converted from a planar sketch on the block's top, with the
    // points where its plane crosses the upright lines.
    let planar = command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"body": body, "face": top}, "occurrence": path}),
    )["uid"]
        .as_str()
        .unwrap()
        .parse::<FeatureUid>()
        .unwrap();
    doc.project_sketch_geometry(
        planar,
        upright,
        Some(&[Ref::Curve(lines[1]), Ref::Curve(lines[3])]),
        true,
        Some(&[occurrence, source_at]),
        None,
        true,
        false,
    )
    .unwrap();
    doc.convert_sketch_to_spatial(planar).unwrap();
    let FeatureDef::SpatialSketch(converted) = &doc.feature(planar).unwrap().def else {
        panic!("a 3D sketch");
    };
    assert!(converted.planar.plane_link.is_some());
    assert!(!converted.planar.projections.is_empty());
    all_ok(&doc);

    let mut names = names_of_copies(&doc, &[assembly, source]);
    paste(&mut doc, occurrence, &mut names);
    assert_copied(&doc, &names);

    // The copied part raised by 5: the copy's points on its face and on
    // that face's plane go up with it, the original's stay.
    let copy: FeatureUid = names[&sketch.to_string()].parse().unwrap();
    let height = |doc: &Document<MockKernel>, sketch: FeatureUid, point: u32| {
        let output = doc.spatial_sketch(sketch).expect("evaluated");
        output.point(EntityUid(point)).expect("solved")[2]
    };
    let raised: OccurrenceUid = names[&source_at.to_string()].parse().unwrap();
    doc.set_occurrence_transform(raised, shift(0.0, 0.0, 35.0), false)
        .unwrap();
    all_ok(&doc);
    for point in [2, 3] {
        assert!((height(&doc, copy, point) - 55.0).abs() < 1e-6);
        assert!((height(&doc, sketch, point) - 50.0).abs() < 1e-6);
    }
}
