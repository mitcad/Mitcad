// SPDX-License-Identifier: MIT
//! The components inside a replaced component (mitcad#4154) with the mock
//! kernel, through `replace_component`:
//!
//! - a board with a joint on its board body and one on a face of its
//!   header's footprint (J1), replaced by the same `.kicad_pcb` in another
//!   folder: the footprints keep their names (`J1`, not `J1 (1)`), the
//!   joint on the board body stays on the new board, the one on J1 on the
//!   new board's J1, matched by the footprint's reference; one undo step
//!   brings back the old board, its footprints and both joints;
//! - a design linked with its components (Base and Key), a joint on a face
//!   of its Key, replaced by a copy of itself in another file: its
//!   components keep their names (`Key`, not `Key (1)`) and the joint is
//!   on the copy's Key; a name still used elsewhere keeps its number;
//! - (mitcad#4178) a sketch of the root on a face of J1 and a drawing's
//!   dimension between two faces of J1's body follow the board's
//!   replacement by the same `.kicad_pcb` in another folder to the new J1's
//!   faces of the same names, through the new J1, and one undo brings them
//!   back; replaced by a design without components inside, both stay as
//!   they were (the sketch marked) and are listed as unmatched.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::drawing::def::Drawing;
use mitcad_model::exchange::ImportBody;
use mitcad_model::features::{FeatureDef, GeomRef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::transform::Transform;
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

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn uid<T: std::str::FromStr>(value: &Value) -> T
where
    T::Err: std::fmt::Debug,
{
    value
        .as_str()
        .unwrap_or_else(|| panic!("no uid: {value}"))
        .parse()
        .unwrap()
}

/// The component named `name`.
fn named(doc: &Document<MockKernel>, name: &str) -> ComponentUid {
    doc.assembly()
        .components
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no component {name}"))
        .uid
}

/// The names of the components placed in `parent`, sorted.
fn names_in(doc: &Document<MockKernel>, parent: ComponentUid) -> Vec<String> {
    let a = doc.assembly();
    let mut names: Vec<String> = a.children(parent).map(|o| a.name(o.component)).collect();
    names.sort();
    names
}

/// The one occurrence of `component`.
fn occurrence_of(doc: &Document<MockKernel>, component: ComponentUid) -> OccurrenceUid {
    let mut found = doc.assembly().occurrences_of(component).map(|o| o.uid);
    let uid = found.next().expect("an occurrence");
    assert!(
        found.next().is_none(),
        "{component} is placed more than once"
    );
    uid
}

/// The first body of a component and the name of its first face.
fn first_face(doc: &Document<MockKernel>, component: ComponentUid) -> (BodyUid, String) {
    let mut bodies = doc.component_bodies(component);
    bodies.sort();
    let body = *bodies.first().expect("a body");
    let face = doc.body_shape(body).expect("its shape").faces[0].to_string();
    (body, face)
}

/// The mock's plane through `origin` facing up for `face` of `body`, and
/// for the face of the same name of every feature made after it (the
/// replacement's).
fn plane_at(doc: &Document<MockKernel>, body: BodyUid, face: &str, origin: [f64; 3]) {
    let surface = SurfaceGeometry::Plane {
        origin,
        normal: [0.0, 0.0, 1.0],
    };
    let old = body.feature;
    let mut surfaces = doc.kernel().surfaces.borrow_mut();
    surfaces.insert(face.to_owned(), surface.clone());
    for n in old.0 + 1..old.0 + 80 {
        surfaces.insert(
            same_face(face, body, BodyUid::new(FeatureUid(n), 0)),
            surface.clone(),
        );
    }
}

/// A rigid joint of the root from a face along `path` (its plane through
/// `point`) to `point` of `to` (an occurrence's path; the root's when
/// empty).
fn joint(
    doc: &mut Document<MockKernel>,
    path: &str,
    body: BodyUid,
    face: &str,
    to: &str,
    point: [f64; 3],
) -> FeatureUid {
    plane_at(doc, body, face, point);
    let b = if to.is_empty() {
        json!({"geometry": {"point": point}})
    } else {
        json!({"occurrence": to, "geometry": {"point": [0.0, 0.0, 0.0]}})
    };
    let reply = run(
        doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": path, "geometry": {"body": body, "face": face}},
               "b": b}),
    );
    uid(&reply["uid"])
}

/// A joint's side a: its occurrence path and its face.
fn side_a(doc: &Document<MockKernel>, joint: FeatureUid) -> (String, BodyUid, String) {
    let entry = doc
        .features()
        .find(|f| f.uid == joint)
        .unwrap_or_else(|| panic!("{joint} was deleted"));
    let FeatureDef::Joint(def) = &entry.def else {
        panic!("{joint} is no joint");
    };
    match &def.a.geometry {
        GeomRef::Face { body, face } => (def.a.occurrence.to_string(), *body, face.to_string()),
        other => panic!("not a face: {other:?}"),
    }
}

/// `face`, a face of `from`'s first body, as the same face of `to`'s.
fn same_face(face: &str, from: BodyUid, to: BodyUid) -> String {
    face.replacen(
        &format!("{}:", from.feature),
        &format!("{}:", to.feature),
        1,
    )
}

/// The sample board and its header's model in `dir`, the model's file
/// read by the mock kernel.
fn board_folder(doc: &Document<MockKernel>, dir: &Path) {
    std::fs::create_dir_all(dir.join("3d")).unwrap();
    std::fs::write(dir.join("sample.kicad_pcb"), mitcad_pcb::SAMPLE_BOARD).unwrap();
    std::fs::write(dir.join("3d").join("PinHeader_1x02.step"), "a model").unwrap();
    let model = format!("{}/3d/PinHeader_1x02.step", text(dir)).replace('\\', "/");
    doc.kernel().files.borrow_mut().insert(
        model,
        vec![ImportBody {
            name: Some("Header".to_owned()),
            color: None,
            shape: MockShape::imported("header", 6),
            face_colors: Vec::new(),
        }],
    );
}

#[test]
fn a_replaced_board_s_footprints_keep_their_names_and_the_joint_on_one() {
    let dir = mitcad_model::testing::unique_temp_dir("4154-board");
    let mut doc = Document::new(MockKernel::default());
    board_folder(&doc, &dir);
    board_folder(&doc, &dir.join("moved"));
    let base = text(&dir);
    let inserted = run(
        &mut doc,
        json!({"cmd": "insert_board", "path": "sample.kicad_pcb", "base": base}),
    );
    let old: ComponentUid = uid(&inserted["component"]);
    let board: OccurrenceUid = uid(&inserted["occurrence"]);
    let footprints = names_in(&doc, old);
    assert!(footprints.contains(&"J1".to_owned()), "{footprints:?}");
    // A joint on the board's body, one on a face of the header (J1).
    let (board_body, board_face) = first_face(&doc, old);
    let on_board = joint(
        &mut doc,
        &board.to_string(),
        board_body,
        &board_face,
        "",
        [0.0, 0.0, 1.6],
    );
    // The header joined to a bracket of the design's own.
    doc.create_component(Some("Bracket"), Transform::IDENTITY, true)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let old_j1 = named(&doc, "J1");
    let old_header = occurrence_of(&doc, old_j1);
    let (header_body, header_face) = first_face(&doc, old_j1);
    let header_path = format!("{board}/{old_header}");
    let on_header = joint(
        &mut doc,
        &header_path,
        header_body,
        &header_face,
        "Bracket:1",
        [10.0, 12.0, 0.0],
    );
    let depth = doc.undo_depth();

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": board.to_string(),
               "path": "moved/sample.kicad_pcb", "base": base}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(reply["unmatched"], 0, "{reply}");
    let references = reply["references"].as_array().unwrap();
    assert_eq!(references.len(), 2, "{reply}");
    for row in references {
        assert_eq!(row["matched"], "name", "{reply}");
    }
    let new: ComponentUid = uid(&reply["component"]);
    assert!(!doc.assembly().exists(old));
    assert_eq!(reply["name"], "sample", "{reply}");
    // The footprints keep their names, none numbered.
    assert_eq!(names_in(&doc, new), footprints);
    // The joint on the board's body stays on the new board's.
    let (new_board_body, _) = first_face(&doc, new);
    assert_eq!(
        side_a(&doc, on_board),
        (
            board.to_string(),
            new_board_body,
            same_face(&board_face, board_body, new_board_body)
        )
    );
    // The one on J1 is on the new board's J1, on its face of the same name.
    let new_j1 = named(&doc, "J1");
    assert_ne!(new_j1, old_j1);
    assert_eq!(doc.assembly().occurrence(board).unwrap().component, new);
    let new_header = occurrence_of(&doc, new_j1);
    assert_eq!(doc.assembly().occurrence(new_header).unwrap().parent, new);
    let (new_header_body, _) = first_face(&doc, new_j1);
    assert_eq!(
        side_a(&doc, on_header),
        (
            format!("{board}/{new_header}"),
            new_header_body,
            same_face(&header_face, header_body, new_header_body)
        )
    );

    // One undo step brings back the old board, its footprints and joints.
    run(&mut doc, json!({"cmd": "undo"}));
    assert!(doc.assembly().exists(old));
    assert!(!doc.assembly().exists(new));
    assert_eq!(names_in(&doc, old), footprints);
    assert_eq!(named(&doc, "J1"), old_j1);
    assert_eq!(
        side_a(&doc, on_board),
        (board.to_string(), board_body, board_face)
    );
    assert_eq!(
        side_a(&doc, on_header),
        (header_path, header_body, header_face)
    );
}

/// A block of 10 × 10 × 5 at the origin in the active component.
fn block(doc: &mut Document<MockKernel>) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// A design of two components, Base at the origin and Key at (0, 0, 10),
/// each with a block.
fn assembly() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (name, z) in [("Base", 0.0), ("Key", 10.0)] {
        doc.create_component(Some(name), Transform::translation([0.0, 0.0, z]), true)
            .unwrap();
        block(&mut doc);
        doc.activate_component(ComponentUid::ROOT).unwrap();
    }
    doc
}

#[test]
fn a_linked_design_replaced_by_its_copy_keeps_its_components_names_and_joint() {
    let dir = mitcad_model::testing::unique_temp_dir("4154-design");
    let design = assembly().to_json();
    std::fs::write(dir.join("Holder.mitcad"), &design).unwrap();
    std::fs::write(dir.join("Holder copy.mitcad"), &design).unwrap();
    let base = text(&dir);
    let mut doc = Document::new(MockKernel::default());
    // A component of this design's own already named Base.
    doc.create_component(Some("Base"), Transform::IDENTITY, true)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let inserted = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "Holder.mitcad", "base": base}),
    );
    let old: ComponentUid = uid(&inserted["component"]);
    let holder: OccurrenceUid = uid(&inserted["occurrence"]);
    // Its Base is numbered; its Key is not.
    assert_eq!(names_in(&doc, old), ["Base (1)", "Key"]);
    let old_key = named(&doc, "Key");
    let key = occurrence_of(&doc, old_key);
    let (key_body, key_face) = first_face(&doc, old_key);
    let on_key = joint(
        &mut doc,
        &format!("{holder}/{key}"),
        key_body,
        &key_face,
        "",
        [5.0, 5.0, 15.0],
    );

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": holder.to_string(),
               "path": "Holder copy.mitcad", "base": base}),
    );
    assert_eq!(reply["unmatched"], 0, "{reply}");
    let references = reply["references"].as_array().unwrap();
    assert_eq!(references.len(), 1, "{reply}");
    assert_eq!(references[0]["matched"], "name", "{reply}");
    let new: ComponentUid = uid(&reply["component"]);
    assert!(!doc.assembly().exists(old));
    assert_eq!(reply["name"], "Holder", "{reply}");
    // Key, not Key (1); Base (1) keeps its number, Base being the
    // design's own.
    assert_eq!(names_in(&doc, new), ["Base (1)", "Key"]);
    // The joint is on the copy's Key, on its face of the same name.
    let new_key = named(&doc, "Key");
    assert_ne!(new_key, old_key);
    let copy_key = occurrence_of(&doc, new_key);
    let (new_key_body, _) = first_face(&doc, new_key);
    assert_eq!(
        side_a(&doc, on_key),
        (
            format!("{holder}/{copy_key}"),
            new_key_body,
            same_face(&key_face, key_body, new_key_body)
        )
    );
    // One undo step: the old design and its names.
    run(&mut doc, json!({"cmd": "undo"}));
    assert!(doc.assembly().exists(old));
    assert_eq!(names_in(&doc, old), ["Base (1)", "Key"]);
    assert_eq!(named(&doc, "Key"), old_key);
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The board with what refers to its header J1 from outside (mitcad#4178).
struct OnHeader {
    base: String,
    board: OccurrenceUid,
    old_j1: ComponentUid,
    /// J1's occurrence in the board.
    header: OccurrenceUid,
    /// J1's body and two of its faces.
    body: BodyUid,
    faces: [String; 2],
    /// The root's sketch on the first face.
    sketch: FeatureUid,
}

/// The sample board inserted from `dir` (and a copy of its folder in
/// `moved`), a sketch of the root on a face of its header J1 through the
/// board's occurrence and J1's, and a drawing of the root (D1) with a
/// linear dimension between two faces of J1's body, picked the same way.
fn on_header(dir: &Path) -> (Document<MockKernel>, OnHeader) {
    let mut doc = Document::new(MockKernel::default());
    board_folder(&doc, dir);
    board_folder(&doc, &dir.join("moved"));
    let base = text(dir);
    let inserted = run(
        &mut doc,
        json!({"cmd": "insert_board", "path": "sample.kicad_pcb", "base": base}),
    );
    let board: OccurrenceUid = uid(&inserted["occurrence"]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let old_j1 = named(&doc, "J1");
    let header = occurrence_of(&doc, old_j1);
    let (body, top) = first_face(&doc, old_j1);
    let side = doc.body_shape(body).expect("its shape").faces[1].to_string();
    plane_at(&doc, body, &top, [10.0, 12.0, 0.0]);
    plane_at(&doc, body, &side, [10.0, 12.0, 2.5]);
    let path = format!("{board}/{header}");
    let sketch: FeatureUid = uid(&run(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": top, "body": body},
               "occurrence": path}),
    )["uid"]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    run(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    run(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:1"}),
    );
    // The dimension as a drawing keeps it, its picks through J1.
    let drawing = doc.drawings()[0].clone();
    let mut value = serde_json::to_value(&drawing).unwrap();
    let pick = |face: &str| json!({"body": body, "occurrence": path, "face": face});
    value["sheets"][0]["views"][0]["annotations"] = json!([
        {"id": 1, "type": "linear", "along": "vertical", "picks": [pick(&top), pick(&side)]}
    ]);
    let dimension: Drawing = serde_json::from_value(value).unwrap();
    doc.set_drawing(drawing.uid, "Add dimension".to_owned(), dimension)
        .unwrap();
    let held = OnHeader {
        base,
        board,
        old_j1,
        header,
        body,
        faces: [top, side],
        sketch,
    };
    (doc, held)
}

/// The dimension's picks in the drawing: their bodies, paths and faces.
fn dimension_picks(doc: &Document<MockKernel>) -> Value {
    let drawing = serde_json::to_value(&doc.drawings()[0]).unwrap();
    let picks = drawing["sheets"][0]["views"][0]["annotations"][0]["picks"]
        .as_array()
        .unwrap_or_else(|| panic!("no dimension: {drawing}"))
        .iter()
        .map(|p| json!({"body": p["body"], "occurrence": p["occurrence"], "face": p["face"]}))
        .collect();
    Value::Array(picks)
}

/// The picks of the dimension on `faces` of `body` through `path`.
fn picks_on(body: BodyUid, path: &str, faces: &[String; 2]) -> Value {
    json!([
        {"body": body, "occurrence": path, "face": faces[0]},
        {"body": body, "occurrence": path, "face": faces[1]},
    ])
}

/// The rows of the answer for the dimension of the drawing D1.
fn drawing_rows(reply: &Value) -> Vec<Value> {
    reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["drawing"] == "D1" && r["slot"] == "view 1, annotation 1")
        .cloned()
        .collect()
}

/// The bodies the drawing's view records it shows through `path`.
fn recorded(doc: &Document<MockKernel>, path: &str) -> Vec<Value> {
    let drawing = serde_json::to_value(&doc.drawings()[0]).unwrap();
    drawing["sheets"][0]["views"][0]["subject"]["bodies"]
        .as_array()
        .map(|bodies| {
            bodies
                .iter()
                .filter(|b| b["occurrence"] == path)
                .map(|b| b["body"].clone())
                .collect()
        })
        .unwrap_or_default()
}

/// The row of the answer for a sketch's plane.
fn plane_row(reply: &Value, sketch: FeatureUid) -> Value {
    reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["feature"] == sketch.to_string() && r["slot"] == "plane")
        .unwrap_or_else(|| panic!("{sketch}'s plane not reported: {reply}"))
        .clone()
}

#[test]
fn a_sketch_and_a_dimension_on_a_footprint_follow_the_board_s_replacement() {
    let dir = mitcad_model::testing::unique_temp_dir("4178-board");
    let (mut doc, h) = on_header(&dir);
    let old_path = format!("{}/{}", h.board, h.header);
    assert_eq!(dimension_picks(&doc), picks_on(h.body, &old_path, &h.faces));
    // What the view records it shows of J1.
    let shown = recorded(&doc, &old_path).len();
    assert!(shown > 0, "the view records J1's body");

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": h.board.to_string(),
               "path": "moved/sample.kicad_pcb", "base": h.base}),
    );
    assert_eq!(reply["unmatched"], 0, "{reply}");
    let row = plane_row(&reply, h.sketch);
    assert_eq!(row["slot"], "plane", "{reply}");
    assert_eq!(row["matched"], "name", "{reply}");
    // The dimension's two faces, each its row, by the drawing.
    let rows = drawing_rows(&reply);
    assert_eq!(rows.len(), 2, "{reply}");
    for row in &rows {
        assert_eq!(row["feature"], Value::Null, "{reply}");
        assert_eq!(row["feature_name"], "Drawing1", "{reply}");
        assert_eq!(row["slot"], "view 1, annotation 1", "{reply}");
        assert_eq!(row["matched"], "name", "{reply}");
    }

    // The new board's J1, its body and faces of the same names.
    let new_j1 = named(&doc, "J1");
    assert_ne!(new_j1, h.old_j1);
    let new_header = occurrence_of(&doc, new_j1);
    let (new_body, _) = first_face(&doc, new_j1);
    let new_path = format!("{}/{new_header}", h.board);
    let new_faces = [
        same_face(&h.faces[0], h.body, new_body),
        same_face(&h.faces[1], h.body, new_body),
    ];
    // The sketch is on the new J1's face, through the new J1.
    let s = query(&doc, json!({"query": "sketch", "uid": h.sketch}));
    assert_eq!(s["plane"]["face"], new_faces[0], "{s}");
    assert_eq!(s["plane"]["body"], new_body.to_string(), "{s}");
    assert_eq!(s["plane_link"]["source"], new_path, "{s}");
    assert_eq!(s["error"], Value::Null, "{s}");
    // So is the dimension.
    assert_eq!(
        dimension_picks(&doc),
        picks_on(new_body, &new_path, &new_faces)
    );
    // And what the view records it shows, without a row of its own.
    assert!(recorded(&doc, &old_path).is_empty());
    let now = recorded(&doc, &new_path);
    assert_eq!(now.len(), shown, "{reply}");
    let new_bodies: Vec<Value> = doc
        .component_bodies(new_j1)
        .iter()
        .map(|b| json!(b))
        .collect();
    assert!(now.iter().all(|b| new_bodies.contains(b)), "{now:?}");
    let view_rows = reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["slot"] == "view 1")
        .count();
    assert_eq!(view_rows, 0, "{reply}");

    // One undo step brings both back to the old J1.
    run(&mut doc, json!({"cmd": "undo"}));
    let s = query(&doc, json!({"query": "sketch", "uid": h.sketch}));
    assert_eq!(s["plane"]["face"], h.faces[0], "{s}");
    assert_eq!(s["plane_link"]["source"], old_path, "{s}");
    assert_eq!(dimension_picks(&doc), picks_on(h.body, &old_path, &h.faces));
}

#[test]
fn without_a_counterpart_the_sketch_and_the_dimension_are_listed_unmatched() {
    let dir = mitcad_model::testing::unique_temp_dir("4178-unmatched");
    let (mut doc, h) = on_header(&dir);
    // A plate of one block: nothing inside it for J1.
    let mut plate = Document::new(MockKernel::default());
    block(&mut plate);
    std::fs::write(dir.join("Plate.mitcad"), plate.to_json()).unwrap();

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": h.board.to_string(),
               "path": "Plate.mitcad", "base": h.base}),
    );
    assert_eq!(reply["removed"], true, "{reply}");
    // The sketch's plane and the dimension's two faces, none matched.
    let references = reply["references"].as_array().unwrap();
    assert!(references.len() >= 3, "{reply}");
    assert_eq!(reply["unmatched"], references.len(), "{reply}");
    let row = plane_row(&reply, h.sketch);
    assert_eq!(row["matched"], Value::Null, "{reply}");
    let message = row["message"].as_str().unwrap();
    assert!(message.contains("inside the replaced one"), "{message}");
    let rows = drawing_rows(&reply);
    assert_eq!(rows.len(), 2, "{reply}");
    for row in &rows {
        assert_eq!(row["matched"], Value::Null, "{reply}");
        let message = row["message"].as_str().unwrap();
        assert!(message.contains("no counterpart"), "{message}");
        assert!(message.contains("not found"), "{message}");
        assert!(!message.contains("import("), "{message}");
    }
    // The sketch stays, marked on the plate, read through the occurrence
    // that places it.
    assert!(doc.features().any(|f| f.uid == h.sketch));
    let s = query(&doc, json!({"query": "sketch", "uid": h.sketch}));
    assert_eq!(s["plane_link"]["source"], h.board.to_string(), "{s}");
    // The dimension keeps its picks; the drawing reports them as not found.
    assert_eq!(
        dimension_picks(&doc),
        picks_on(h.body, &format!("{}/{}", h.board, h.header), &h.faces)
    );
}
