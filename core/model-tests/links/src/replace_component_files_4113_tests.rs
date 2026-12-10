// SPDX-License-Identifier: MIT
//! Replace Component with a STEP, IGES or `.kicad_pcb` file (mitcad#4113)
//! with the mock kernel, through `replace_component`:
//!
//! - a component imported from a STEP file (Import's New Component), a
//!   joint on its top face, replaced by a copy of the file written again
//!   with the part moved 10 mm along x and its faces listed in another
//!   order: the replacement comes in as a copy (no link), takes the old
//!   component's name, and the joint stays on the top face, matched by
//!   place (the face of its old name is the bottom one now); one undo step
//!   takes it back; asked to link the STEP file, the command is refused;
//! - a board inserted with options of its own, a joint on its board body,
//!   replaced by the same `.kicad_pcb` in another folder: it keeps its
//!   options, its name and the joint, and its link follows the new path;
//!   asked for a copy of the board, the command is refused.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::exchange::ImportBody;
use mitcad_model::features::{FeatureDef, GeomRef};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, MockShape};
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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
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

fn plane(origin: [f64; 3], normal: [f64; 3]) -> SurfaceGeometry {
    SurfaceGeometry::Plane { origin, normal }
}

/// The six sides of a 10 mm cube from (`x`, 0, 0): bottom, top, -x, +x,
/// -y, +y.
fn cube_sides(x: f64) -> [SurfaceGeometry; 6] {
    [
        plane([x + 5.0, 5.0, 0.0], [0.0, 0.0, -1.0]),
        plane([x + 5.0, 5.0, 10.0], [0.0, 0.0, 1.0]),
        plane([x, 5.0, 5.0], [-1.0, 0.0, 0.0]),
        plane([x + 10.0, 5.0, 5.0], [1.0, 0.0, 0.0]),
        plane([x + 5.0, 0.0, 5.0], [0.0, -1.0, 0.0]),
        plane([x + 5.0, 10.0, 5.0], [0.0, 1.0, 0.0]),
    ]
}

/// A STEP file the mock kernel reads as one body of six faces.
fn step_file(doc: &Document<MockKernel>, path: &str, name: &str) {
    doc.kernel().files.borrow_mut().insert(
        path.to_owned(),
        vec![ImportBody {
            name: Some(name.to_owned()),
            color: None,
            shape: MockShape::imported(name, 6),
            face_colors: Vec::new(),
        }],
    );
}

/// The mock's surface for `face` (a face of the feature `old`) as a face
/// of every feature made after `old`: the replacement's face of the same
/// name.
fn later_surface(
    doc: &Document<MockKernel>,
    old: FeatureUid,
    face: &str,
    surface: &SurfaceGeometry,
) {
    let prefix = format!("{old}:");
    assert!(face.starts_with(&prefix), "{face} is no face of {old}");
    let mut surfaces = doc.kernel().surfaces.borrow_mut();
    for n in old.0 + 1..old.0 + 80 {
        surfaces.insert(
            face.replacen(&prefix, &format!("F{n}:"), 1),
            surface.clone(),
        );
    }
}

/// A rigid joint of the root from a face of `occurrence` to a point.
fn joint(
    doc: &mut Document<MockKernel>,
    occurrence: OccurrenceUid,
    body: BodyUid,
    face: &str,
    point: [f64; 3],
) -> FeatureUid {
    let reply = run(
        doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": occurrence.to_string(),
                     "geometry": {"body": body, "face": face}},
               "b": {"geometry": {"point": point}}}),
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

/// The one base feature of a component.
fn base_feature(doc: &Document<MockKernel>, component: ComponentUid) -> FeatureUid {
    doc.features()
        .find(|f| f.component == component && matches!(f.def, FeatureDef::Base(_)))
        .map(|f| f.uid)
        .unwrap_or_else(|| panic!("{component} has no base feature"))
}

#[test]
fn a_step_copy_moved_in_its_file_keeps_the_joint_on_the_same_face_by_place() {
    let dir = mitcad_model::testing::unique_temp_dir("4113-step");
    let first = text(&dir.join("part.step"));
    let moved = text(&dir.join("part_moved.step"));
    let mut doc = Document::new(MockKernel::default());
    step_file(&doc, &first, "part");
    step_file(&doc, &moved, "part");
    // Imported into a component of its own, as Import's New Component.
    let imported = run(
        &mut doc,
        json!({"cmd": "import_file", "path": first, "wrap": true}),
    );
    let old: ComponentUid = uid(&imported["component"]["uid"]);
    let occurrence: OccurrenceUid = uid(&imported["component"]["occurrence"]);
    let old_feature = base_feature(&doc, old);
    let body = BodyUid::new(old_feature, 0);
    let faces: Vec<String> = doc
        .body_shape(body)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(faces.len(), 6, "{faces:?}");
    // The file's cube, and the copy's: moved 10 mm along x, its faces
    // written in another order (top first, each pair the other way round).
    let here = cube_sides(0.0);
    let there = cube_sides(10.0);
    let order = [1, 0, 3, 2, 5, 4];
    for (i, face) in faces.iter().enumerate() {
        doc.kernel()
            .surfaces
            .borrow_mut()
            .insert(face.clone(), here[i].clone());
        later_surface(&doc, old_feature, face, &there[order[i]]);
    }
    let top = faces[1].clone();
    let held = joint(&mut doc, occurrence, body, &top, [5.0, 5.0, 10.0]);

    // A STEP file is copied, never linked.
    let linked = command(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": moved, "link": true}),
    );
    let refused = linked.expect_err("a linked STEP file was taken");
    assert!(refused.contains("copy"), "{refused}");
    assert!(doc.assembly().exists(old));

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": moved}),
    );
    assert_eq!(reply["unmatched"], 0, "{reply}");
    let references = reply["references"].as_array().unwrap();
    assert_eq!(references.len(), 1, "{reply}");
    assert_eq!(references[0]["feature"], held.to_string(), "{reply}");
    assert_eq!(references[0]["matched"], "geometry", "{reply}");
    // A copy in a component that took the old one's name; the old one went.
    let new: ComponentUid = uid(&reply["component"]);
    assert_eq!(reply["name"], "part", "{reply}");
    assert_eq!(reply["inserted_name"], "part_moved", "{reply}");
    assert_eq!(reply["removed"], true, "{reply}");
    assert!(!doc.assembly().exists(old));
    let component = doc.assembly().component(new).unwrap();
    assert!(component.link.is_none(), "the STEP copy is linked");
    assert_eq!(
        doc.assembly().occurrence(occurrence).unwrap().component,
        new
    );
    // The joint stays on the top face: the copy's first face now, not the
    // one of its old name (the bottom).
    let new_feature = base_feature(&doc, new);
    assert_eq!(
        side_a(&doc, held),
        (
            occurrence.to_string(),
            BodyUid::new(new_feature, 0),
            format!("{new_feature}:import(0)")
        )
    );
    // One undo step takes it all back.
    run(&mut doc, json!({"cmd": "undo"}));
    assert!(doc.assembly().exists(old));
    assert_eq!(side_a(&doc, held), (occurrence.to_string(), body, top));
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
fn a_board_replaced_by_its_file_in_another_folder_keeps_options_joints_and_follows_the_path() {
    let dir: PathBuf = mitcad_model::testing::unique_temp_dir("4113-board");
    let mut doc = Document::new(MockKernel::default());
    board_folder(&doc, &dir);
    board_folder(&doc, &dir.join("moved"));
    let base = text(&dir);
    let inserted = run(
        &mut doc,
        json!({"cmd": "insert_board", "path": "sample.kicad_pcb", "base": base,
               "holes": "mounting", "stand_ins": false}),
    );
    let old: ComponentUid = uid(&inserted["component"]);
    let occurrence: OccurrenceUid = uid(&inserted["occurrence"]);
    let options = query(
        &doc,
        json!({"query": "board_options", "component": "sample"}),
    );
    assert_eq!(options["holes"], "mounting", "{options}");
    let old_options = doc.board_options(old).expect("a board");
    // A joint on a face of the board's body.
    let old_feature = doc
        .assembly()
        .component(old)
        .and_then(|c| c.link.as_ref())
        .map(|l| l.feature)
        .expect("a linked board");
    let body = BodyUid::new(old_feature, 0);
    let face = doc.body_shape(body).expect("the board's body").faces[0].to_string();
    let surface = plane([0.0, 0.0, 1.6], [0.0, 0.0, 1.0]);
    doc.kernel()
        .surfaces
        .borrow_mut()
        .insert(face.clone(), surface.clone());
    later_surface(&doc, old_feature, &face, &surface);
    let held = joint(&mut doc, occurrence, body, &face, [0.0, 0.0, 1.6]);

    // A board stays linked to its file.
    let copied = command(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "moved/sample.kicad_pcb", "base": base, "link": false}),
    );
    let refused = copied.expect_err("a copy of a board was taken");
    assert!(refused.contains("linked"), "{refused}");

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "moved/sample.kicad_pcb", "base": base}),
    );
    assert_eq!(reply["unmatched"], 0, "{reply}");
    let references = reply["references"].as_array().unwrap();
    assert_eq!(references.len(), 1, "{reply}");
    assert_eq!(references[0]["matched"], "name", "{reply}");
    let new: ComponentUid = uid(&reply["component"]);
    assert_eq!(reply["name"], "sample", "{reply}");
    assert!(!doc.assembly().exists(old));
    // Its options kept, linked to the file in the other folder.
    assert_eq!(doc.board_options(new), Some(old_options));
    let options = query(
        &doc,
        json!({"query": "board_options", "component": "sample"}),
    );
    assert_eq!(options["holes"], "mounting", "{options}");
    assert_eq!(options["stand_ins"], false, "{options}");
    assert_eq!(options["file"], "sample.kicad_pcb", "{options}");
    let path = options["path"].as_str().unwrap().replace('\\', "/");
    assert_eq!(path, "moved/sample.kicad_pcb", "{options}");
    let links = query(&doc, json!({"query": "links", "base": base}));
    assert_eq!(links["links"][0]["changed"], false, "{links}");
    // The joint stays, on the new board's face of the same name.
    let new_feature = doc
        .assembly()
        .component(new)
        .and_then(|c| c.link.as_ref())
        .map(|l| l.feature)
        .expect("a linked board");
    assert_eq!(
        side_a(&doc, held),
        (
            occurrence.to_string(),
            BodyUid::new(new_feature, 0),
            face.replacen(&format!("{old_feature}:"), &format!("{new_feature}:"), 1)
        )
    );
}
