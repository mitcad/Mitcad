// SPDX-License-Identifier: MIT
//! A Curve on Face over two faces (mitcad#4640) carried through the edits
//! that carry its one face (mitcad#4725), with the mock kernel: the top and
//! a side of a 10 mm cube, three points, and a Sweep along the curve. The cube is either in the curve's
//! own component or in Drum, linked through Drum's occurrence (`links`).
//! After each edit the definition's `face` and `faces` name the faces of
//! the body the curve now reads (its own copy's, the linked one's, a frozen
//! copy's, the replacement's), the kernel makes the curve on both, and the
//! Sweep along it builds:
//!
//! - Copy (Paste New) of the component holding the cube and the curve, and
//!   of the component whose curve links Drum's cube;
//! - Move Features into a Component, into a new component and into an
//!   existing one placed elsewhere;
//! - Save Component as Design, the cube inside (kept) or outside (frozen);
//! - Reparent of Drum:1 and of Avant:1 into another component;
//! - Replace Component of the linked cube's component;
//! - Reorient Design, the cube in the curve's component and linked.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::reorient::{Turn, TurnAxis};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::TopoName;
use mitcad_model::transform::Transform;
use mitcad_model::{CutKind, Document, FeatureStatus, SaveComponentOptions};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

fn specs(doc: &Document<MockKernel>, prefix: &str) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(prefix))
        .cloned()
        .collect()
}

/// The square's region in each sketch of a cube (its own curves c1..c4).
const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The curve's fit points in the cube's coordinates: two on its top (z 10),
/// one on its front (y 0). (The mock keeps the curve within the body's box
/// and does not ask which face a point is on.)
const POINTS: [[f64; 3]; 3] = [[5.0, 5.0, 10.0], [5.0, 2.0, 10.0], [5.0, 0.0, 5.0]];

/// The face `role` of the cube made by `extrude`, as the model writes it.
fn face_name(extrude: &str, role: &str) -> String {
    format!("{extrude}:{role}")
        .parse::<TopoName>()
        .unwrap()
        .to_string()
}

/// The top and a side of the cube that `extrude` made (the curve's `face`
/// and its one further face): its second and third faces as the kernel
/// lists them (the mock's: the bottom, the top, then the sides), which meet
/// at an edge. The mock reads a frozen copy back with each face meeting the
/// next in that list, so the two meet on a frozen copy too.
fn top_and_side(doc: &Document<MockKernel>, extrude: &str) -> [String; 2] {
    let shape = doc
        .body_shape(BodyUid::new(uid(extrude), 0))
        .unwrap_or_else(|| panic!("{extrude} made no body"));
    let names: Vec<String> = shape.faces.iter().map(ToString::to_string).collect();
    assert_eq!(names.len(), 6, "{names:?}");
    assert_eq!(names[1], face_name(extrude, &format!("end({REGION})")));
    assert!(
        names[2].starts_with(&format!("{extrude}:side(")),
        "{names:?}"
    );
    [names[1].clone(), names[2].clone()]
}

/// A 10 mm cube at the origin of the active component; its Extrude.
fn cube(doc: &mut Document<MockKernel>) -> String {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .expect("a sketch")
        .to_owned();
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 10,
               "height": 10}),
    );
    let extrude = add(
        doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": REGION}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}),
    );
    assert_eq!(status(doc, &extrude), FeatureStatus::Ok);
    extrude
}

/// In the active component: the Curve on Face over the top and the side
/// ([`top_and_side`]) of `extrude`'s cube through [`POINTS`], linked by `link` when the cube is
/// another component's, and a Sweep of a 1 mm circle along it. Returns the
/// curve and the Sweep.
fn curve_and_sweep(
    doc: &mut Document<MockKernel>,
    extrude: &str,
    link: Option<Value>,
) -> (String, String) {
    let body = format!("{extrude}.b0");
    let [top, front] = top_and_side(doc, extrude);
    let mut def = json!({"type": "curve_on_face", "face": {"body": body, "face": top},
                         "faces": [{"body": body, "face": front}], "points": POINTS});
    if let Some(link) = link {
        def["links"] = json!({body: link});
    }
    let curve = add(doc, def);
    assert_eq!(status(doc, &curve), FeatureStatus::Ok);
    let sketch = command(doc, json!({"cmd": "sketch.create", "plane": "yz"}))["uid"]
        .as_str()
        .expect("a sketch")
        .to_owned();
    let circle = command(
        doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": [0, 0], "diameter": 1}),
    );
    let region = circle["region"].as_str().expect("a region").to_owned();
    let sweep = add(
        doc,
        json!({"type": "sweep", "profiles": [{"sketch": sketch, "region": region}],
               "path": {"feature": curve}, "operation": "new_body"}),
    );
    assert_eq!(status(doc, &sweep), FeatureStatus::Ok);
    (curve, sweep)
}

/// Asserts that `curve` lies on the top and the side of the cube that
/// `extrude` made ([`top_and_side`]: `face` and `faces`, of its body), that
/// the kernel made it on both, and that `sweep` along it builds.
fn assert_on_cube(doc: &Document<MockKernel>, curve: &str, extrude: &str, sweep: &str) {
    let [top, front] = top_and_side(doc, extrude);
    assert_on_faces(doc, curve, &format!("{extrude}.b0"), &top, &front, sweep);
}

/// Asserts that `curve` lies on `top` and `front` of `body` (its `face`
/// and `faces`), that the kernel made it on both, and that `sweep` along it
/// builds.
fn assert_on_faces(
    doc: &Document<MockKernel>,
    curve: &str,
    body: &str,
    top: &str,
    front: &str,
    sweep: &str,
) {
    let def = query(doc, json!({"query": "feature", "uid": curve}))["def"].clone();
    assert_eq!(def["face"], json!({"body": body, "face": top}), "{def}");
    assert_eq!(
        def["faces"],
        json!([{"body": body, "face": front}]),
        "{def}"
    );
    assert_eq!(status(doc, curve), FeatureStatus::Ok, "{curve}");
    let made = specs(
        doc,
        &format!("curve_on_faces {top}+{front} through 3 points: "),
    );
    assert!(!made.is_empty(), "{:?}", specs(doc, "curve_on_faces "));
    let pieces = doc.feature_curve(uid(curve)).expect("a curve");
    assert_eq!(pieces.len(), 1);
    assert_eq!(pieces[0].name, format!("{curve}:curve1"));
    assert_eq!(status(doc, sweep), FeatureStatus::Ok, "{sweep}");
    let path = query(doc, json!({"query": "feature", "uid": sweep}))["def"]["path"].clone();
    assert_eq!(path["feature"], json!(curve), "{path}");
}

/// The poles of the curve's B-spline of degree 1 (the mock's curve).
fn poles(doc: &Document<MockKernel>, curve: &str) -> Vec<[f64; 3]> {
    let pieces = doc.feature_curve(uid(curve)).expect("a curve");
    let Curve3::BSpline { degree, poles, .. } = &pieces[0].curve else {
        panic!("not a B-spline: {:?}", pieces[0].curve);
    };
    assert_eq!(*degree, 1);
    poles.clone()
}

fn assert_near(got: &[[f64; 3]], want: &[[f64; 3]], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}: {got:?}, expected {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(
            (0..3).all(|k| (g[k] - w[k]).abs() < 1e-6),
            "{what}: {got:?}, expected {want:?}"
        );
    }
}

/// `points` moved by `offset`.
fn moved(points: &[[f64; 3]], offset: [f64; 3]) -> Vec<[f64; 3]> {
    points
        .iter()
        .map(|p| [p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]])
        .collect()
}

/// The definition's fit points, as the api shows them.
fn kept_points(doc: &Document<MockKernel>, curve: &str) -> Vec<[f64; 3]> {
    let def = query(doc, json!({"query": "feature", "uid": curve}))["def"].clone();
    serde_json::from_value(def["points"].clone()).unwrap_or_else(|e| panic!("{def}: {e}"))
}

/// The only feature of `component` that `is` takes.
fn feature_of(
    doc: &Document<MockKernel>,
    component: ComponentUid,
    is: fn(&FeatureDef) -> bool,
) -> String {
    let found: Vec<String> = doc
        .features()
        .filter(|f| f.component == component && is(&f.def))
        .map(|f| f.uid.to_string())
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found[0].clone()
}

fn is_curve(def: &FeatureDef) -> bool {
    matches!(def, FeatureDef::CurveOnFace(_))
}

fn is_extrude(def: &FeatureDef) -> bool {
    matches!(def, FeatureDef::Extrude(_))
}

fn is_sweep(def: &FeatureDef) -> bool {
    matches!(def, FeatureDef::Sweep(_))
}

/// The only path of a component in the design.
fn path_of(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<OccurrenceUid> {
    let paths = doc.assembly().paths_to(component);
    assert_eq!(paths.len(), 1, "{paths:?}");
    paths[0].clone()
}

/// An occurrence path as the api writes it.
fn path_text(path: &[OccurrenceUid]) -> String {
    let names: Vec<String> = path.iter().map(ToString::to_string).collect();
    names.join("/")
}

/// The curve's link of the cube's body, as the api shows it.
fn link_of(doc: &Document<MockKernel>, curve: &str, extrude: &str) -> Value {
    let def = query(doc, json!({"query": "feature", "uid": curve}))["def"].clone();
    def["links"][format!("{extrude}.b0")].clone()
}

fn link(source: &[OccurrenceUid], target: &[OccurrenceUid]) -> Value {
    json!({"source": path_text(source), "target": path_text(target)})
}

/// The design file at `path` opened as the application opens it.
fn open(path: &Path) -> Document<MockKernel> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    doc.update_links(path.parent()).unwrap();
    doc.recompute();
    doc
}

/// Avant (Avant:1, active, placed where the root is) holding the cube, the
/// curve on it and the Sweep.
struct Own {
    doc: Document<MockKernel>,
    avant: ComponentUid,
    avant_occurrence: OccurrenceUid,
    extrude: String,
    curve: String,
    sweep: String,
}

fn own() -> Own {
    let mut doc = Document::new(MockKernel::default());
    let (avant, avant_occurrence) = doc
        .create_component(Some("Avant"), Transform::IDENTITY, true)
        .unwrap();
    let extrude = cube(&mut doc);
    let (curve, sweep) = curve_and_sweep(&mut doc, &extrude, None);
    assert_on_cube(&doc, &curve, &extrude, &sweep);
    assert_near(&poles(&doc, &curve), &POINTS, "as made");
    Own {
        doc,
        avant,
        avant_occurrence,
        extrude,
        curve,
        sweep,
    }
}

/// Drum (Drum:1 at `drum_at`) holding the cube, and Avant (Avant:1, active,
/// placed where the root is) holding the curve on it, linked through
/// Drum:1, and the Sweep.
struct Linked {
    doc: Document<MockKernel>,
    drum: ComponentUid,
    drum_path: Vec<OccurrenceUid>,
    avant: ComponentUid,
    avant_path: Vec<OccurrenceUid>,
    extrude: String,
    curve: String,
    sweep: String,
}

fn linked(drum_at: Transform) -> Linked {
    let mut doc = Document::new(MockKernel::default());
    let (drum, drum_occurrence) = doc.create_component(Some("Drum"), drum_at, true).unwrap();
    let extrude = cube(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (avant, avant_occurrence) = doc
        .create_component(Some("Avant"), Transform::IDENTITY, true)
        .unwrap();
    let (drum_path, avant_path) = (vec![drum_occurrence], vec![avant_occurrence]);
    let (curve, sweep) = curve_and_sweep(&mut doc, &extrude, Some(link(&drum_path, &avant_path)));
    assert_on_cube(&doc, &curve, &extrude, &sweep);
    // The points in Drum's coordinates, the curve where Drum:1 shows them.
    assert_eq!(kept_points(&doc, &curve), POINTS.to_vec());
    let seen: Vec<[f64; 3]> = POINTS.iter().map(|p| drum_at.apply_point(*p)).collect();
    assert_near(&poles(&doc, &curve), &seen, "as made");
    Linked {
        doc,
        drum,
        drum_path,
        avant,
        avant_path,
        extrude,
        curve,
        sweep,
    }
}

/// Drum:1's place in the design for the tests that move it.
fn drum_at() -> Transform {
    Transform::translation([50.0, 0.0, 0.0])
}

#[test]
fn a_copy_of_the_component_holding_the_cube_reads_its_copy_of_the_faces() {
    let mut p = own();
    // Paste New of Avant, 40 higher: the copy's curve lies on the copy's
    // cube, both faces of it.
    p.doc.activate_component(ComponentUid::ROOT).unwrap();
    let higher = Transform::translation([0.0, 0.0, 40.0]);
    let (copy, _) = p.doc.paste_new(p.avant_occurrence, Some(higher)).unwrap();
    let extrude = feature_of(&p.doc, copy, is_extrude);
    let curve = feature_of(&p.doc, copy, is_curve);
    let sweep = feature_of(&p.doc, copy, is_sweep);
    assert_ne!(extrude, p.extrude);
    assert_on_cube(&p.doc, &curve, &extrude, &sweep);
    assert_near(&poles(&p.doc, &curve), &POINTS, "the copy");
    // The original is untouched.
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
}

#[test]
fn a_copy_of_the_component_whose_curve_links_the_cube_keeps_its_faces() {
    let mut p = linked(drum_at());
    let before = poles(&p.doc, &p.curve);
    // Paste New of Avant, 40 higher: the copy's curve reads Drum's cube
    // through Drum:1, seen from the copy's occurrence, so it lies where
    // the original's does in the design.
    p.doc.activate_component(ComponentUid::ROOT).unwrap();
    let higher = Transform::translation([0.0, 0.0, 40.0]);
    let (copy, occurrence) = p.doc.paste_new(p.avant_path[0], Some(higher)).unwrap();
    let curve = feature_of(&p.doc, copy, is_curve);
    let sweep = feature_of(&p.doc, copy, is_sweep);
    assert_ne!(curve, p.curve);
    assert_on_cube(&p.doc, &curve, &p.extrude, &sweep);
    assert_eq!(
        link_of(&p.doc, &curve, &p.extrude),
        link(&p.drum_path, &[occurrence])
    );
    assert_near(
        &poles(&p.doc, &curve),
        &moved(&before, [0.0, 0.0, -40.0]),
        "the copy",
    );
    // The original is untouched.
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
    assert_eq!(
        link_of(&p.doc, &p.curve, &p.extrude),
        link(&p.drum_path, &p.avant_path)
    );
}

#[test]
fn move_features_into_a_new_component_takes_the_cube_along_or_keeps_the_link() {
    // The curve of Avant's own cube: the cube and the Sweep go with it.
    let mut p = own();
    let moving = json!({"cmd": "move_to_component", "component": p.avant.to_string(),
                        "features": [p.curve]});
    command(&mut p.doc, moving);
    let component = p.doc.feature(uid(&p.curve)).unwrap().component;
    assert_ne!(component, p.avant);
    assert_eq!(p.doc.feature(uid(&p.extrude)).unwrap().component, component);
    assert_eq!(p.doc.feature(uid(&p.sweep)).unwrap().component, component);
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
    assert_near(&poles(&p.doc, &p.curve), &POINTS, "moved with its cube");

    // The curve on Drum's cube: seen from the new component, where it was.
    let mut p = linked(drum_at());
    let before = poles(&p.doc, &p.curve);
    let moving = json!({"cmd": "move_to_component", "component": p.avant.to_string(),
                        "features": [p.curve]});
    command(&mut p.doc, moving);
    let component = p.doc.feature(uid(&p.curve)).unwrap().component;
    assert_ne!(component, p.avant);
    let path = path_of(&p.doc, component);
    assert_eq!(path.len(), 2, "{path:?}");
    assert_eq!(path[0], p.avant_path[0]);
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
    assert_eq!(
        link_of(&p.doc, &p.curve, &p.extrude),
        link(&p.drum_path, &path)
    );
    assert_near(&poles(&p.doc, &p.curve), &before, "moved, linked");
}

#[test]
fn move_features_into_an_existing_component_keeps_the_faces_or_refuses_another_placement() {
    // Holder placed as Avant is: the curve moves into it, its link now
    // seen from Holder:1, on Drum's cube where it was in the design.
    let mut p = linked(drum_at());
    let before = poles(&p.doc, &p.curve);
    p.doc.activate_component(ComponentUid::ROOT).unwrap();
    let (holder, holder_occurrence) = p
        .doc
        .create_component(Some("Holder"), Transform::IDENTITY, false)
        .unwrap();
    let destination = json!({"kind": "existing", "component": holder,
                             "occurrence": holder_occurrence.to_string()});
    let moving = json!({"cmd": "move_to_component", "component": p.avant.to_string(),
                        "features": [p.curve], "destination": destination});
    command(&mut p.doc, moving);
    assert_eq!(p.doc.feature(uid(&p.curve)).unwrap().component, holder);
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
    assert_eq!(
        link_of(&p.doc, &p.curve, &p.extrude),
        link(&p.drum_path, &[holder_occurrence])
    );
    assert_near(&poles(&p.doc, &p.curve), &before, "in Holder");

    // Holder placed elsewhere: a Curve on Face is not yet rebased between
    // placements (move_destination.rs keeps that to sketches, planes,
    // extrudes and edge features), so the move is refused, saying why,
    // and the curve keeps its component, faces and link.
    let mut p = linked(drum_at());
    let before = poles(&p.doc, &p.curve);
    let def = query(&p.doc, json!({"query": "feature", "uid": p.curve}))["def"].clone();
    p.doc.activate_component(ComponentUid::ROOT).unwrap();
    let (holder, holder_occurrence) = p
        .doc
        .create_component(
            Some("Holder"),
            Transform::translation([0.0, -30.0, 12.0]),
            false,
        )
        .unwrap();
    let destination = json!({"kind": "existing", "component": holder,
                             "occurrence": holder_occurrence.to_string()});
    let moving = json!({"cmd": "move_to_component", "component": p.avant.to_string(),
                        "features": [p.curve], "destination": destination});
    let error = p
        .doc
        .command(&moving.to_string())
        .expect_err("refused")
        .to_string();
    assert!(
        error.contains("cannot yet preserve its geometry"),
        "{error}"
    );
    assert_eq!(p.doc.feature(uid(&p.curve)).unwrap().component, p.avant);
    assert_eq!(
        query(&p.doc, json!({"query": "feature", "uid": p.curve}))["def"],
        def
    );
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
    assert_near(&poles(&p.doc, &p.curve), &before, "refused");
}

#[test]
fn save_component_keeps_the_cube_inside_and_freezes_the_one_outside() {
    let dir = mitcad_model::testing::unique_temp_path("4725-save");
    std::fs::create_dir_all(&dir).unwrap();
    let options = SaveComponentOptions::default();

    // Avant saved with its own cube: the new design's curve lies on its
    // cube.
    let mut p = own();
    let path = dir.join("own.mitcad");
    let saved = p
        .doc
        .save_component_as_design(p.avant, &path, &options)
        .unwrap();
    assert!(
        saved.references.iter().all(|r| r.kind != CutKind::Body),
        "{:?}",
        saved.references
    );
    let design = open(&path);
    let extrude = feature_of(&design, ComponentUid::ROOT, is_extrude);
    let curve = feature_of(&design, ComponentUid::ROOT, is_curve);
    let sweep = feature_of(&design, ComponentUid::ROOT, is_sweep);
    assert_on_cube(&design, &curve, &extrude, &sweep);
    assert_near(&poles(&design, &curve), &POINTS, "saved with its cube");

    // Avant saved, its curve on Drum's cube: the cube is frozen into the
    // new design as a hidden copy, and both faces name the copy's faces.
    // (The mock reads a frozen copy back as a 10 mm box at the origin, its
    // faces in their order, each meeting the next: Drum:1 is placed where
    // Avant:1 is, so the points stay where they were.)
    let mut p = linked(Transform::IDENTITY);
    let path = dir.join("linked.mitcad");
    let saved = p
        .doc
        .save_component_as_design(p.avant, &path, &options)
        .unwrap();
    let frozen: Vec<_> = saved
        .references
        .iter()
        .filter(|r| r.kind == CutKind::Body)
        .collect();
    assert_eq!(frozen.len(), 1, "{:?}", saved.references);
    assert!(frozen[0].frozen, "{:?}", frozen[0]);
    assert_eq!(frozen[0].feature, uid(&p.curve));
    // This design is unchanged.
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
    assert_eq!(
        link_of(&p.doc, &p.curve, &p.extrude),
        link(&p.drum_path, &p.avant_path)
    );
    let design = open(&path);
    let copies: Vec<String> = design
        .features()
        .filter(|f| {
            matches!(&f.def, FeatureDef::Base(b)
                if b.source.as_deref().is_some_and(|s| s.contains("reads, frozen")))
        })
        .map(|f| f.uid.to_string())
        .collect();
    assert_eq!(copies.len(), 1, "one frozen copy of Drum's cube");
    let copy = &copies[0];
    let curve = feature_of(&design, ComponentUid::ROOT, is_curve);
    let sweep = feature_of(&design, ComponentUid::ROOT, is_sweep);
    // The copy's faces in the order of Drum's cube's ([`top_and_side`]: the
    // second and the third).
    let top = face_name(copy, "import(1)");
    let front = face_name(copy, "import(2)");
    assert_on_faces(&design, &curve, &format!("{copy}.b0"), &top, &front, &sweep);
    let def = query(&design, json!({"query": "feature", "uid": curve}))["def"].clone();
    assert!(def.get("links").is_none(), "{def}");
    assert_eq!(kept_points(&design, &curve), POINTS.to_vec());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn either_occurrence_reparented_keeps_the_faces_and_the_curve_where_it_is() {
    let mut p = linked(drum_at());
    let before = poles(&p.doc, &p.curve);
    p.doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, holder) = p
        .doc
        .create_component(
            Some("Holder"),
            Transform::translation([0.0, 0.0, 30.0]),
            false,
        )
        .unwrap();
    // Drum:1 into Holder, where it is in the design: the cube is read
    // through its new path.
    p.doc.reparent_occurrence(&p.drum_path, &[holder]).unwrap();
    let drum_path = path_of(&p.doc, p.drum);
    assert_eq!(drum_path[0], holder);
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
    assert_eq!(
        link_of(&p.doc, &p.curve, &p.extrude),
        link(&drum_path, &p.avant_path)
    );
    assert_near(&poles(&p.doc, &p.curve), &before, "Drum:1 moved");
    // Avant:1 into Holder too: the curve sees the cube from there.
    p.doc.reparent_occurrence(&p.avant_path, &[holder]).unwrap();
    let avant_path = path_of(&p.doc, p.avant);
    assert_eq!(avant_path[0], holder);
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
    assert_eq!(
        link_of(&p.doc, &p.curve, &p.extrude),
        link(&drum_path, &avant_path)
    );
    assert_near(&poles(&p.doc, &p.curve), &before, "Avant:1 moved");
    // Undo puts the first paths back.
    p.doc.undo();
    p.doc.undo();
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
    assert_eq!(
        link_of(&p.doc, &p.curve, &p.extrude),
        link(&p.drum_path, &p.avant_path)
    );
}

#[test]
fn replace_component_names_the_replacements_faces() {
    // New (made first) and Old, each holding the same cube; Avant's curve
    // lies on Old's cube through Old:1.
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("New"), Transform::translation([0.0, -80.0, 0.0]), true)
        .unwrap();
    let new_extrude = cube(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, old) = doc.create_component(Some("Old"), drum_at(), true).unwrap();
    let old_extrude = cube(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, avant) = doc
        .create_component(Some("Avant"), Transform::IDENTITY, true)
        .unwrap();
    let picked = link(&[old], &[avant]);
    let (curve, sweep) = curve_and_sweep(&mut doc, &old_extrude, Some(picked.clone()));
    assert_on_cube(&doc, &curve, &old_extrude, &sweep);
    let before = poles(&doc, &curve);
    let replacing = json!({"cmd": "replace_component", "occurrence": old.to_string(),
                           "with": "New"});
    command(&mut doc, replacing);
    // Old:1 shows New now: both faces are New's cube's, by the same link,
    // and the curve stays where it was.
    assert_on_cube(&doc, &curve, &new_extrude, &sweep);
    assert_eq!(link_of(&doc, &curve, &new_extrude), picked);
    assert!(link_of(&doc, &curve, &old_extrude).is_null());
    assert_near(&poles(&doc, &curve), &before, "on New");
}

#[test]
fn reorient_design_turns_the_points_and_keeps_the_faces() {
    let turn = Turn::about(TurnAxis::X, 1);
    let turned: Vec<[f64; 3]> = POINTS.iter().map(|p| turn.vector(*p)).collect();
    let reorient = json!({"cmd": "reorient_design", "axis": "x", "degrees": 90});

    // The cube in the curve's component: its points turn with the design.
    let mut p = own();
    command(&mut p.doc, reorient.clone());
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
    assert_near(&kept_points(&p.doc, &p.curve), &turned, "kept, own cube");
    assert_near(&poles(&p.doc, &p.curve), &turned, "made, own cube");
    p.doc.undo();
    assert_near(&kept_points(&p.doc, &p.curve), &POINTS, "undone");

    // The cube linked from Drum, which turns too: the points turn with it.
    let mut p = linked(Transform::IDENTITY);
    command(&mut p.doc, reorient);
    assert_on_cube(&p.doc, &p.curve, &p.extrude, &p.sweep);
    assert_eq!(
        link_of(&p.doc, &p.curve, &p.extrude),
        link(&p.drum_path, &p.avant_path)
    );
    assert_near(&kept_points(&p.doc, &p.curve), &turned, "kept, linked");
    assert_near(&poles(&p.doc, &p.curve), &turned, "made, linked");
}
