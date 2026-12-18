// SPDX-License-Identifier: MIT
//! Move to origin of an import (mitcad#5435, GitHub mitcad/Mitcad#1744):
//! `import_file` with `to_origin` moves what the file brought by one
//! translation, the box's middle to the origin in X and Y and its lowest
//! point to Z = 0, by Move features in the import's undo step; without it
//! the file lands where it lies. With the mock kernel: an STL file of the
//! kernel's files and 3MF files written by `mitcad_3mf::write`, its
//! `adopts_bounds` on so that an imported body keeps the box of its
//! triangles (the mock's B-rep data holds no place).

use serde_json::{Value, json};

use mitcad_3mf::{Mesh, Model, Part, Placement};
use mitcad_model::Document;
use mitcad_model::exchange::ImportBody;
use mitcad_model::kernel::BoundingBox;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The box of the body named `name` in the design's coordinates.
fn bbox_of(doc: &Document<MockKernel>, name: &str) -> ([f64; 3], [f64; 3]) {
    let bodies = query(doc, json!({"query": "bodies", "bbox": true}));
    let body = bodies
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == name)
        .unwrap_or_else(|| panic!("a body {name} in {bodies}"));
    let corner =
        |key: &str| -> [f64; 3] { std::array::from_fn(|i| body["bbox"][key][i].as_f64().unwrap()) };
    (corner("min"), corner("max"))
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// A document on a mock kernel whose bodies added from imported shapes
/// keep those shapes' boxes, as a real kernel keeps the triangles where
/// the file has them; otherwise every imported body has the mock's default
/// box from 0 to 10 mm.
fn mock_document() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    doc.kernel().adopts_bounds.set(true);
    doc
}

/// A mock kernel whose `scan.stl` is one mesh body whose triangles lie
/// around (500, 300, 120) mm: from (480, 290, 100) to (520, 310, 140).
fn scan_document() -> Document<MockKernel> {
    let doc = mock_document();
    let mut shape = MockShape::imported("mesh", 1);
    shape.bounds = Some(BoundingBox {
        min: [480.0, 290.0, 100.0],
        max: [520.0, 310.0, 140.0],
    });
    doc.kernel().files.borrow_mut().insert(
        "scan.stl".to_owned(),
        vec![ImportBody {
            name: Some("scan".to_owned()),
            color: None,
            shape,
            face_colors: Vec::new(),
        }],
    );
    doc
}

#[test]
fn an_stl_moved_to_the_origin_has_its_middle_at_the_origin_and_its_bottom_on_xy() {
    let mut doc = scan_document();
    let result = command(
        &mut doc,
        json!({"cmd": "import_file", "path": "scan.stl", "to_origin": true}),
    )
    .unwrap();
    assert_eq!(
        result["to_origin"]["offset"],
        json!([-500.0, -300.0, -100.0]),
        "{result}"
    );
    // The box's X/Y middle at 0,0 and its lowest point at Z = 0.
    let (min, max) = bbox_of(&doc, "scan");
    assert!(close(min, [-20.0, -10.0, 0.0]), "{min:?}");
    assert!(close(max, [20.0, 10.0, 40.0]), "{max:?}");
    // The timeline shows the move: a Move along the model axes of the
    // mesh body.
    let features = result["to_origin"]["features"].as_array().unwrap();
    assert_eq!(features.len(), 1, "{result}");
    assert_eq!(features[0]["name"], "Move1", "{result}");
    let uid = features[0]["uid"].as_str().unwrap();
    let feature = query(&doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(feature["def"]["type"], "move", "{feature}");
    assert_eq!(feature["def"]["bodies"], json!(["F1.b0"]), "{feature}");
    assert_eq!(
        feature["def"]["transform"]["type"], "translate_xyz",
        "{feature}"
    );
    // The body keeps its id, so that Convert to solid finds it.
    assert_eq!(result["bodies"][0]["uid"], "F1.b0", "{result}");
    // One undo step takes the import and the move back together.
    assert_eq!(doc.undo_label(), Some("Import scan.stl"));
    doc.undo();
    assert!(doc.bodies().is_empty());
    assert_eq!(doc.features().count(), 0);
}

#[test]
fn without_move_to_origin_the_mesh_lands_where_the_file_has_it() {
    let mut doc = scan_document();
    let result = command(&mut doc, json!({"cmd": "import_file", "path": "scan.stl"})).unwrap();
    assert!(result.get("to_origin").is_none(), "{result}");
    let (min, max) = bbox_of(&doc, "scan");
    assert!(close(min, [480.0, 290.0, 100.0]), "{min:?}");
    assert!(close(max, [520.0, 310.0, 140.0]), "{max:?}");
    assert_eq!(doc.features().count(), 1);
}

#[test]
fn a_mesh_at_the_origin_already_gets_no_move() {
    let mut doc = mock_document();
    let mut shape = MockShape::imported("mesh", 1);
    shape.bounds = Some(BoundingBox {
        min: [-5.0, -5.0, 0.0],
        max: [5.0, 5.0, 3.0],
    });
    doc.kernel().files.borrow_mut().insert(
        "centred.stl".to_owned(),
        vec![ImportBody {
            name: Some("centred".to_owned()),
            color: None,
            shape,
            face_colors: Vec::new(),
        }],
    );
    let result = command(
        &mut doc,
        json!({"cmd": "import_file", "path": "centred.stl", "to_origin": true}),
    )
    .unwrap();
    assert_eq!(result["to_origin"]["features"], json!([]), "{result}");
    assert_eq!(doc.features().count(), 1);
}

#[test]
fn move_to_origin_with_find_repeated_parts_is_refused_in_words() {
    let mut doc = scan_document();
    let error = command(
        &mut doc,
        json!({"cmd": "import_file", "path": "scan.stl", "to_origin": true,
               "repeated_parts": true}),
    )
    .unwrap_err();
    assert!(
        error.contains("Move to origin and Find Repeated Parts"),
        "{error}"
    );
    assert!(doc.bodies().is_empty());
}

/// `data` written as `name` into a folder of its own (the tests run on
/// several threads of one process).
fn written(data: &[u8], name: &str) -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("mitcad-to-origin-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, data).unwrap();
    path.to_string_lossy().into_owned()
}

/// A cube of side `size` from the origin, its triangles facing outwards.
fn cube(size: f64) -> Mesh {
    let vertices = (0..8)
        .map(|i| {
            [
                size * f64::from(i & 1),
                size * f64::from((i >> 1) & 1),
                size * f64::from((i >> 2) & 1),
            ]
        })
        .collect();
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    Mesh {
        vertices,
        triangles: quads
            .iter()
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .collect(),
        triangle_colors: Vec::new(),
        triangle_paint: Vec::new(),
    }
}

fn at(translation: [f64; 3]) -> Placement {
    Placement {
        translation,
        ..Placement::IDENTITY
    }
}

fn part(name: &str, size: f64, placements: Vec<Placement>) -> Part {
    Part {
        name: name.to_owned(),
        color: None,
        mesh: cube(size),
        placements,
        metadata: Vec::new(),
    }
}

#[test]
fn two_parts_of_a_3mf_move_as_one_and_keep_their_distance() {
    // Two cubes far from the origin and apart: a 10 mm one at
    // (200, 100, 50) and a 4 mm one at (260, 130, 52).
    let model = Model {
        name: "Pair".to_owned(),
        parts: vec![
            part("Big", 10.0, vec![at([200.0, 100.0, 50.0])]),
            part("Small", 4.0, vec![at([260.0, 130.0, 52.0])]),
        ],
        ..Model::default()
    };
    let path = written(&mitcad_3mf::write(&model).unwrap(), "pair.3mf");
    let mut doc = mock_document();
    let result = command(
        &mut doc,
        json!({"cmd": "import_file", "path": path, "to_origin": true}),
    )
    .unwrap();
    // The box of both runs from (200, 100, 50) to (264, 134, 60): its
    // middle (232, 117) and its bottom 50 go to the origin.
    assert_eq!(
        result["to_origin"]["offset"],
        json!([-232.0, -117.0, -50.0]),
        "{result}"
    );
    let features = result["to_origin"]["features"].as_array().unwrap();
    assert_eq!(features.len(), 1, "one move of both bodies: {result}");
    let (big_min, big_max) = bbox_of(&doc, "Big");
    let (small_min, small_max) = bbox_of(&doc, "Small");
    assert!(close(big_min, [-32.0, -17.0, 0.0]), "{big_min:?}");
    assert!(close(big_max, [-22.0, -7.0, 10.0]), "{big_max:?}");
    // The distance between them kept: the small one 60, 30, 2 mm from the
    // big one, as in the file.
    assert!(close(small_min, [28.0, 13.0, 2.0]), "{small_min:?}");
    assert!(close(small_max, [32.0, 17.0, 6.0]), "{small_max:?}");
    // The import and the move are one undo step.
    assert_eq!(doc.undo_label(), Some("Import pair.3mf"));
    doc.undo();
    assert!(doc.bodies().is_empty());
}

#[test]
fn a_3mf_part_placed_twice_moves_with_the_bodies_by_a_move_of_its_occurrences() {
    // A 10 mm plate at (100, 100, 20) and a 2 mm pin placed twice on it:
    // the pin a component with two occurrences.
    let model = Model {
        name: "Fixture".to_owned(),
        parts: vec![
            part("Plate", 10.0, vec![at([100.0, 100.0, 20.0])]),
            part(
                "Pin",
                2.0,
                vec![at([102.0, 103.0, 30.0]), at([106.0, 103.0, 30.0])],
            ),
        ],
        ..Model::default()
    };
    let path = written(&mitcad_3mf::write(&model).unwrap(), "fixture.3mf");
    let mut doc = mock_document();
    let result = command(
        &mut doc,
        json!({"cmd": "import_file", "path": path, "to_origin": true}),
    )
    .unwrap();
    assert_eq!(result["structure"], "components", "{result}");
    // The box of the plate and both pins: (100, 100, 20) to (110, 110, 32).
    assert_eq!(
        result["to_origin"]["offset"],
        json!([-105.0, -105.0, -20.0]),
        "{result}"
    );
    // A Move of the plate's body and a Move of the pin's occurrences.
    let features = result["to_origin"]["features"].as_array().unwrap();
    assert_eq!(features.len(), 2, "{result}");
    let types: Vec<Value> = features
        .iter()
        .map(|f| query(&doc, json!({"query": "feature", "uid": f["uid"]}))["def"]["type"].clone())
        .collect();
    assert_eq!(types, [json!("move"), json!("move_occurrence")]);
    let (plate_min, plate_max) = bbox_of(&doc, "Plate");
    assert!(close(plate_min, [-5.0, -5.0, 0.0]), "{plate_min:?}");
    assert!(close(plate_max, [5.0, 5.0, 10.0]), "{plate_max:?}");
    // The pins where the file put them on the plate.
    let pin = doc
        .assembly()
        .components
        .iter()
        .find(|c| c.name == "Pin")
        .map(|c| c.uid)
        .unwrap();
    let occurrences: Vec<_> = doc.assembly().occurrences_of(pin).map(|o| o.uid).collect();
    let places: Vec<[f64; 3]> = occurrences
        .iter()
        .map(|o| doc.placement(*o).unwrap().translation)
        .collect();
    assert_eq!(places.len(), 2);
    assert!(close(places[0], [-3.0, -2.0, 10.0]), "{places:?}");
    assert!(close(places[1], [1.0, -2.0, 10.0]), "{places:?}");
    // One undo step.
    assert_eq!(doc.undo_label(), Some("Import fixture.3mf"));
    doc.undo();
    assert!(doc.bodies().is_empty());
    assert!(doc.assembly().components.is_empty());
}
