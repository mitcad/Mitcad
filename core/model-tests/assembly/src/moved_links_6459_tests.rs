// SPDX-License-Identifier: MIT
//! What a feature refers to in another component, followed by every
//! command that moves it (mitcad#6459), with the mock kernel: a hub's
//! spline whose shaft goes into a chosen component; a 3D sketch (a
//! reference curve, a point on a face, a relation with a face's plane)
//! and a projection with Projection Link off whose source goes into a new
//! or a chosen component, or whose component is reparented; a weld whose
//! part is reparented; the 3D sketch and a reference of faces frozen when
//! their component is saved as a design; and the design policy, which
//! counts the plane a 3D sketch converted from a planar one lies on. Such a
//! sketch at its face's center stays there when it is saved (mitcad#6467).

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, EntityUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Axis, Curve3, Cylinder};
use mitcad_model::test_support::{allow_attachments, def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, SegmentKey};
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

/// A component placed at `at` in the root, active.
fn part(
    doc: &mut Document<MockKernel>,
    name: &str,
    at: Transform,
) -> (ComponentUid, OccurrenceUid) {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some(name), at, true).unwrap()
}

/// The source paths of the links in the stored definition of `uid`, each
/// once. A link is an object of `source`, `target` and `position` only; a
/// path that is the root is left out of it.
fn sources(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<String> {
    fn walk(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::Object(fields) => {
                let is_link = !fields.is_empty()
                    && fields.iter().all(|(key, v)| match key.as_str() {
                        "source" | "target" => v.is_string(),
                        "position" => v.is_u64(),
                        _ => false,
                    });
                if is_link {
                    let source = fields.get("source").and_then(Value::as_str);
                    out.push(source.unwrap_or_default().to_owned());
                }
                fields.values().for_each(|v| walk(v, out));
            }
            Value::Array(items) => items.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let stored = query(doc, json!({"query": "feature", "uid": uid}));
    let mut out = Vec::new();
    walk(&stored["def"], &mut out);
    out.sort();
    out.dedup();
    out
}

/// The path of the occurrence that shows `body`.
fn place_of(doc: &Document<MockKernel>, body: BodyUid) -> String {
    let instance = doc
        .instances()
        .into_iter()
        .find(|i| i.body == body)
        .expect("the body is shown");
    let path: Vec<String> = instance.path.iter().map(ToString::to_string).collect();
    path.join("/")
}

/// The features of `component` into the one placed at `destination` (O<n>
/// of the root), or into a new one without.
fn move_features(
    doc: &mut Document<MockKernel>,
    component: ComponentUid,
    destination: Option<(ComponentUid, OccurrenceUid)>,
) {
    let features: Vec<FeatureUid> = doc
        .features()
        .filter(|f| f.component == component)
        .map(|f| f.uid)
        .collect();
    let mut value =
        json!({"cmd": "move_to_component", "component": component, "features": features});
    if let Some((into, at)) = destination {
        value["destination"] =
            json!({"kind": "existing", "component": into, "occurrence": at.to_string()});
    }
    command(doc, value);
}

#[test]
fn a_hub_keeps_its_mate_when_the_shaft_goes_into_a_chosen_component() {
    let bar = |doc: &mut Document<MockKernel>, diameter: f64, length: f64| {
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
        (BodyUid::new(bar, 0), side)
    };
    for chosen in [true, false] {
        let mut doc = Document::new(MockKernel::default());
        let holder = part(&mut doc, "Holder", Transform::IDENTITY);
        let (shaft, shaft_at) = part(&mut doc, "Shaft", Transform::IDENTITY);
        let (shaft_body, side) = bar(&mut doc, 62.5, 40.0);
        let outside = add(
            &mut doc,
            json!({"type": "shaft_spline", "body": shaft_body, "face": side,
                   "standard": "iso_4156", "module": 2.5, "teeth": 24, "fit": "f"}),
        );
        let (_, hub_at) = part(&mut doc, "Hub", shift(0.0, 0.0, 10.0));
        let (hub_body, wall) = bar(&mut doc, 80.0, 20.0);
        doc.kernel().face_cylinders.borrow_mut().insert(
            wall.to_string(),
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
        let inside = add(
            &mut doc,
            json!({"type": "shaft_spline", "body": hub_body, "face": wall, "mate": outside,
                   "mate_link": {"source": shaft_at.to_string(), "target": hub_at.to_string()}}),
        );
        all_ok(&doc);

        move_features(&mut doc, shaft, chosen.then_some(holder));
        let now = place_of(&doc, shaft_body);
        assert_ne!(now, shaft_at.to_string());
        assert_eq!(sources(&doc, inside), [now]);
        all_ok(&doc);
    }
}

/// A source component S with a 60 x 40 x 20 block and a spline, an empty
/// one H, placed in the root as S is (construction points move only
/// between equal placements), and a reader R with a 3D sketch on S and a
/// planar one that remembers a projection of the block's top.
struct Design {
    doc: Document<MockKernel>,
    source: ComponentUid,
    source_at: OccurrenceUid,
    holder: (ComponentUid, OccurrenceUid),
    reader: ComponentUid,
    body: BodyUid,
    top: FaceName,
    spatial: FeatureUid,
    unlinked: FeatureUid,
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    let holder = part(&mut doc, "Holder", shift(0.0, 0.0, 30.0));
    let (source, source_at) = part(&mut doc, "Source", shift(0.0, 0.0, 30.0));
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(40.0))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 20.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let (body, top) = (BodyUid::new(block, 0), FaceName::end(block, region));
    // A spline through three points.
    let through: Vec<Value> = [[0, 0, 0], [20, 10, 5], [40, 0, 0]]
        .into_iter()
        .map(|[x, y, z]| {
            let point = add(
                &mut doc,
                json!({"type": "construction_point",
                       "definition": {"type": "coordinates", "frame": "origin",
                                      "x": x, "y": y, "z": z}}),
            );
            json!({"at": point.to_string()})
        })
        .collect();
    let spline = add(
        &mut doc,
        json!({"type": "curve_through_points", "points": through}),
    );
    let (reader, reader_at) = part(&mut doc, "Reader", Transform::IDENTITY);
    allow_attachments(&mut doc);
    let link = json!({"source": source_at.to_string(), "target": reader_at.to_string()});
    let spatial = add(
        &mut doc,
        json!({"type": "spatial_sketch", "support": "xy",
               "points": [{"id": "p1", "at": [9, 9, 45]}, {"id": "p2", "at": [20, 5, 48]}],
               "curves": [{"id": "c3", "type": "reference",
                           "source": {"feature": spline, "link": link}}],
               "constraints": [
                   {"id": "k4", "type": "on_face", "point": "p1",
                    "source": {"body": body, "face": top, "link": link}},
                   {"id": "k5", "type": "on_plane", "points": ["p2"],
                    "plane": {"face": {"body": body, "face": top, "link": link}}}]}),
    );
    // A projection with Projection Link off, which remembers its source.
    *doc.kernel().curves.borrow_mut() = vec![Curve3::Line {
        start: [0.0, 0.0, 20.0],
        end: [60.0, 0.0, 20.0],
    }];
    let unlinked = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": unlinked, "source": top, "body": body,
               "linked": false, "keep_source": true, "occurrence": source_at.to_string()}),
    );
    assert_eq!(sources(&doc, spatial), [source_at.to_string()]);
    assert_eq!(sources(&doc, unlinked), [source_at.to_string()]);
    all_ok(&doc);
    Design {
        doc,
        source,
        source_at,
        holder,
        reader,
        body,
        top,
        spatial,
        unlinked,
    }
}

/// Where a solved point of a 3D sketch is, in its component.
fn point(doc: &Document<MockKernel>, sketch: FeatureUid, id: u32) -> [f64; 3] {
    let output = doc.spatial_sketch(sketch).expect("evaluated");
    output.point(EntityUid(id)).expect("solved")
}

/// The links lead to where the block is now, and the points are at its
/// top as before.
fn assert_followed(design: &Design) {
    let Design {
        doc,
        source_at,
        body,
        spatial,
        unlinked,
        ..
    } = design;
    let now = place_of(doc, *body);
    assert_ne!(now, source_at.to_string());
    assert_eq!(
        sources(doc, *spatial),
        std::slice::from_ref(&now),
        "the 3D sketch"
    );
    assert_eq!(sources(doc, *unlinked), [now], "the remembered projection");
    all_ok(doc);
    for id in [1, 2] {
        let at = point(doc, *spatial, id);
        assert!((at[2] - 50.0).abs() < 1e-6, "p{id}: {at:?}");
    }
}

#[test]
fn a_3d_sketch_and_a_remembered_projection_follow_features_into_a_new_component() {
    let mut design = design();
    move_features(&mut design.doc, design.source, None);
    assert_followed(&design);
}

#[test]
fn a_3d_sketch_and_a_remembered_projection_follow_features_into_a_chosen_component() {
    let mut design = design();
    move_features(&mut design.doc, design.source, Some(design.holder));
    assert_followed(&design);
}

#[test]
fn a_3d_sketch_follows_a_reparented_component() {
    let mut design = design();
    command(
        &mut design.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": design.source_at.to_string(),
               "parent": design.holder.1.to_string()}),
    );
    assert_followed(&design);
}

#[test]
fn a_weld_follows_a_reparented_part() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().copies_by_bounds.set(true);
    let (_, holder) = part(&mut doc, "Holder", Transform::IDENTITY);
    let (_, post_at) = part(&mut doc, "Post", shift(100.0, 0.0, 0.0));
    let post = add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 40, "width": 40,
               "height": 500, "symmetric": true, "operation": "new_body"}),
    );
    let (_, rail_at) = part(&mut doc, "Rail", shift(140.0, 0.0, 0.0));
    let rail = add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 5], "length": 420, "width": 30,
               "height": 30, "operation": "new_body"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (post, rail) = (BodyUid::new(post, 0), BodyUid::new(rail, 0));
    let weld = add(
        &mut doc,
        json!({"type": "weld", "kind": "fillet", "body": rail, "other": post, "size": 4,
               "links": {rail.to_string(): {"source": rail_at.to_string(), "target": ""},
                         post.to_string(): {"source": post_at.to_string(), "target": ""}}}),
    );
    all_ok(&doc);
    let length = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "welds"}))["welds"][0]["length"]
            .as_f64()
            .unwrap()
    };
    let before = length(&doc);
    command(
        &mut doc,
        json!({"cmd": "reparent_occurrence", "occurrence": rail_at.to_string(),
               "parent": holder.to_string()}),
    );
    let mut wanted = vec![post_at.to_string(), format!("{holder}/{rail_at}")];
    wanted.sort();
    assert_eq!(sources(&doc, weld), wanted);
    all_ok(&doc);
    assert!((length(&doc) - before).abs() < 1e-6);
}

#[test]
fn a_saved_component_freezes_its_3d_sketch_and_its_reference() {
    let dir = mitcad_model::testing::unique_temp_dir("6459-save");
    let mut design = design();
    let (reader, reader_at) = (design.reader, {
        let doc = &design.doc;
        let mut placed = doc.assembly().occurrences_of(design.reader);
        placed.next().unwrap().uid
    });
    let doc = &mut design.doc;
    doc.activate_component(reader).unwrap();
    let link = json!({"source": design.source_at.to_string(), "target": reader_at.to_string()});
    let reference = add(
        doc,
        json!({"type": "reference_faces", "sources": [
            {"body": design.body, "link": link, "faces": [design.top]}]}),
    );
    all_ok(doc);
    let name = |doc: &Document<MockKernel>, uid: FeatureUid| doc.feature(uid).unwrap().name.clone();
    let (spatial_name, reference_name) = (name(doc, design.spatial), name(doc, reference));
    let before: Vec<[f64; 3]> = [1, 2].map(|id| point(doc, design.spatial, id)).to_vec();

    // Both are listed as cut from the rest of the design, all frozen.
    let listed = query(
        doc,
        json!({"query": "save_component_as_design", "component": reader}),
    );
    assert_eq!(listed["blocked"], Value::Null, "{listed}");
    for name in [&spatial_name, &reference_name] {
        let lines: Vec<&Value> = listed["references"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["message"].as_str().is_some_and(|m| m.starts_with(name)))
            .collect();
        assert!(!lines.is_empty(), "{name}: {listed}");
        assert!(lines.iter().all(|r| r["frozen"] == true), "{listed}");
    }

    let path = dir.join("Reader.mitcad");
    command(
        doc,
        json!({"cmd": "save_component_as_design", "component": reader, "path": path,
               "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    let uid = |name: &str| opened.features().find(|f| f.name == name).unwrap().uid;
    let (spatial, reference) = (uid(&spatial_name), uid(&reference_name));
    // The block's top, 50 up, is a face of the frozen copy of the block;
    // the mock kernel is told its plane.
    let stored = query(&opened, json!({"query": "feature", "uid": spatial}));
    let on_face = &stored["def"]["constraints"][0];
    assert_eq!(on_face["type"], "on_face", "{stored}");
    let face = on_face["source"]["face"].as_str().unwrap().to_owned();
    assert_ne!(face, design.top.to_string());
    opened.kernel().surfaces.borrow_mut().insert(
        face,
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 50.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    opened.recompute();
    all_ok(&opened);
    assert_eq!(sources(&opened, spatial), Vec::<String>::new());
    assert_eq!(sources(&opened, reference), Vec::<String>::new());
    // The points are where they were.
    for (id, at) in [1, 2].into_iter().zip(before) {
        let now = point(&opened, spatial, id);
        assert!(
            (0..3).all(|k| (now[k] - at[k]).abs() < 1e-6),
            "p{id}: {now:?}, was {at:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_policy_counts_the_plane_of_a_converted_3d_sketch() {
    let mut design = design();
    let doc = &mut design.doc;
    let sketch = command(
        doc,
        json!({"cmd": "sketch.create", "plane": {"body": design.body, "face": design.top},
               "occurrence": design.source_at.to_string()}),
    )["uid"]
        .as_str()
        .unwrap()
        .parse::<FeatureUid>()
        .unwrap();
    doc.add_rectangle(sketch, [0.0, 0.0], &num(20.0), &num(10.0))
        .unwrap();
    command(
        doc,
        json!({"cmd": "set_policy", "component": design.reader,
               "policy": {"attach_to_others": false}}),
    );
    let attached = |doc: &Document<MockKernel>| -> Vec<String> {
        let report = query(doc, json!({"query": "policy", "component": design.reader}));
        report["settings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["setting"] == "attach_to_others")
            .unwrap()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["uid"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(attached(doc), [sketch.to_string()], "as a planar sketch");
    doc.convert_sketch_to_spatial(sketch).unwrap();
    assert_eq!(attached(doc), [sketch.to_string()], "as a 3D sketch");
}

/// The frame a 3D sketch converted from a planar one is fixed at already
/// lies at the origin chosen on its plane: the origin goes with the link
/// and does not move the sketch again (mitcad#6467).
#[test]
fn a_saved_component_keeps_a_converted_3d_sketch_at_its_chosen_origin() {
    let dir = mitcad_model::testing::unique_temp_dir("6467-save");
    let mut design = design();
    let doc = &mut design.doc;
    doc.activate_component(design.reader).unwrap();
    // The outline of the block's top, whose center is the origin.
    let block = design.body.feature;
    let sides = ["c1[c4,c2]", "c2[c1,c3]", "c3[c2,c4]", "c4[c3,c1]"];
    let corners = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];
    let outline = (0..4)
        .map(|i| {
            let side: FaceName = format!("{block}:side({})", sides[i]).parse().unwrap();
            let ([x0, y0], [x1, y1]) = (corners[i], corners[(i + 1) % 4]);
            let curve = Curve3::Line {
                start: [x0, y0, 20.0],
                end: [x1, y1, 20.0],
            };
            (EdgeName::new(design.top.clone(), side), curve)
        })
        .collect();
    doc.kernel()
        .face_boundaries
        .borrow_mut()
        .insert(design.top.to_string(), outline);
    let sketch = command(
        doc,
        json!({"cmd": "sketch.create", "plane": {"body": design.body, "face": design.top},
               "occurrence": design.source_at.to_string(), "origin": "face_center"}),
    )["uid"]
        .as_str()
        .unwrap()
        .parse::<FeatureUid>()
        .unwrap();
    doc.add_rectangle(sketch, [0.0, 0.0], &num(20.0), &num(10.0))
        .unwrap();
    doc.convert_sketch_to_spatial(sketch).unwrap();
    all_ok(doc);
    let origin = |doc: &Document<MockKernel>, uid: FeatureUid| -> Vec<f64> {
        let shown = query(doc, json!({"query": "sketch3d", "uid": uid}));
        shown["frame"]["origin"]
            .as_array()
            .unwrap_or_else(|| panic!("no frame: {shown}"))
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect()
    };
    let before = origin(doc, sketch);
    assert!(
        before
            .iter()
            .zip([30.0, 20.0, 50.0])
            .all(|(a, b)| (a - b).abs() < 1e-6),
        "{before:?}"
    );
    let name = doc.feature(sketch).unwrap().name.clone();

    let path = dir.join("Reader.mitcad");
    command(
        doc,
        json!({"cmd": "save_component_as_design", "component": design.reader, "path": path,
               "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    let saved = opened.features().find(|f| f.name == name).unwrap().uid;
    assert_eq!(opened.status(saved), Some(&FeatureStatus::Ok));
    assert_eq!(sources(&opened, saved), Vec::<String>::new());
    let now = origin(&opened, saved);
    assert!(
        now.iter().zip(&before).all(|(a, b)| (a - b).abs() < 1e-6),
        "{now:?}, was {before:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
