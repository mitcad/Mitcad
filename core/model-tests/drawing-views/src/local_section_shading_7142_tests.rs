// SPDX-License-Identifier: MIT
//! The color of a shaded view with a local section ends along the section's
//! boundary and where a face passes its plane, also in the middle of a flat
//! face of two triangles (mitcad#7142): inside the boundary what lies nearer
//! than the plane has no color, round it the face keeps all of its own.
//!
//! A block x 0 to 40, y 0 to 30, z 0 to 20, its shaded front view at 1:1:
//! the model's x and z on the sheet from the view's place, the front (y 0)
//! nearest the eye.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{FaceMeshes, ImportBody};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::BoundingBox;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::{LocalCut, polygon_contains};

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// Boundaries, their corners in the view's x and y.
const SQUARE: &[[f64; 2]] = &[[10.0, 5.0], [30.0, 5.0], [30.0, 15.0], [10.0, 15.0]];
const CORNERED: &[[f64; 2]] = &[
    [5.0, 5.0],
    [30.0, 5.0],
    [30.0, 10.0],
    [15.0, 10.0],
    [15.0, 15.0],
    [5.0, 15.0],
];
const BESIDE: &[[f64; 2]] = &[[32.0, 4.0], [38.0, 4.0], [38.0, 16.0], [32.0, 16.0]];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    answer["sheets"][0].clone()
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// The block and its front view; `mesh` in place of the block's own faces.
fn front_view(mesh: Option<FaceMeshes>) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
             "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude",
              "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    if let Some(mesh) = mesh {
        mesh_body(&doc, "F2.b0", mesh);
    }
    draw_front(&mut doc);
    doc
}

/// A body meshes as `mesh` from now on.
fn mesh_body(doc: &Document<MockKernel>, uid: &str, mesh: FaceMeshes) {
    let body: BodyUid = uid.parse().unwrap();
    let history = doc.body_shape(body).unwrap().history.clone();
    doc.kernel()
        .shape_face_meshes
        .borrow_mut()
        .insert(history, mesh);
}

/// One flat face over x 0 to 40 and z 0 to 20, y from 0 to `back` along x.
fn face(back: f64) -> FaceMeshes {
    let length = f64::hypot(40.0, back);
    FaceMeshes {
        vertices: vec![
            [0.0, 0.0, 0.0],
            [40.0, back, 0.0],
            [40.0, back, 20.0],
            [0.0, 0.0, 20.0],
        ],
        normals: vec![[back / length, -40.0 / length, 0.0]; 4],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        face_triangles: vec![2],
        ..FaceMeshes::default()
    }
}

/// A drawing with the bodies' shaded front view.
fn draw_front(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1", "style": {"shaded": true}}),
    );
}

/// A local section 10 deep within this boundary, its corners joined so.
fn cut(doc: &mut Document<MockKernel>, boundary: &[[f64; 2]], shape: &str) {
    let place = point(&sheet(doc)["views"][0]["place"]);
    let boundary: Vec<[f64; 2]> = boundary
        .iter()
        .map(|p| [place[0] + p[0], place[1] + p[1]])
        .collect();
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": boundary, "shape": shape, "depth": 10}}),
    );
}

/// The colored polygons of the view, from its place.
fn colored(doc: &Document<MockKernel>) -> Vec<Vec<[f64; 2]>> {
    let sheet = sheet(doc);
    let place = point(&sheet["views"][0]["place"]);
    let group = sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == "view" && g["id"] == sheet["views"][0]["group"])
        .unwrap();
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item.get("shade"))
        .map(|polygon| {
            let points = polygon.as_array().unwrap().iter().map(point);
            points.map(|p| [p[0] - place[0], p[1] - place[1]]).collect()
        })
        .collect()
}

/// The local sections the kernel cut the view with, their boundaries as
/// closed polygons in the view's coordinates.
fn cuts(doc: &Document<MockKernel>) -> Vec<LocalCut> {
    let given = doc.kernel().projected_locals.borrow();
    given.last().cloned().unwrap_or_default()
}

fn area(polygon: &[[f64; 2]]) -> f64 {
    let n = polygon.len();
    (0..n)
        .map(|i| {
            let (p, q) = (polygon[i], polygon[(i + 1) % n]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

/// That the color covers the block's front but for what is `taken`, `gone`
/// square millimetres of it, and nothing twice.
fn assert_colored(doc: &Document<MockKernel>, taken: impl Fn([f64; 2]) -> bool, gone: f64) {
    let polygons = colored(doc);
    let covered: f64 = polygons.iter().map(|p| area(p)).sum();
    assert!(
        (covered - (800.0 - gone)).abs() < 1e-3,
        "{covered} colored with {gone} of 800 gone"
    );
    for i in 0..80 {
        for j in 0..40 {
            let p = [f64::from(i) * 0.5 + 0.231, f64::from(j) * 0.5 + 0.273];
            let color = polygons.iter().any(|polygon| polygon_contains(polygon, p));
            assert_eq!(color, !taken(p), "at {p:?}");
        }
    }
}

#[test]
fn color_ends_along_a_local_sections_boundary() {
    for (boundary, shape) in [
        (SQUARE, "straight"),
        (CORNERED, "straight"),
        (SQUARE, "freehand"),
        (SQUARE, "spline"),
    ] {
        let mut doc = front_view(None);
        assert_colored(&doc, |_| false, 0.0);
        cut(&mut doc, boundary, shape);
        let color = colored(&doc);
        let cuts = cuts(&doc);
        assert_eq!(cuts.len(), 1, "{shape}: {color:?}");
        let gone = area(&cuts[0].boundary);
        assert!(gone > 100.0, "{shape}: {gone}");
        assert_colored(&doc, |p| cuts[0].contains(p), gone);
    }
}

#[test]
fn color_ends_along_each_of_two_local_sections() {
    let mut doc = front_view(None);
    cut(&mut doc, CORNERED, "straight");
    cut(&mut doc, BESIDE, "straight");
    assert_colored(
        &doc,
        |p| polygon_contains(CORNERED, p) || polygon_contains(BESIDE, p),
        175.0 + 72.0,
    );
}

#[test]
fn color_ends_where_a_face_passes_a_local_sections_plane() {
    // One face running back from y 0 at x 0 to y 30 at x 40: 10 deep at a
    // third of the way.
    let mut doc = front_view(Some(face(30.0)));
    cut(&mut doc, SQUARE, "straight");
    let end = 40.0 / 3.0;
    assert_colored(
        &doc,
        |p| polygon_contains(SQUARE, p) && p[0] < end,
        (end - 10.0) * 10.0,
    );
}

#[test]
fn a_body_a_local_section_leaves_whole_keeps_its_color() {
    let mut doc = front_view(None);
    cut(&mut doc, SQUARE, "straight");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 1, "body": "F2.b0",
               "sectioned": false}),
    );
    assert_colored(&doc, |_| false, 0.0);
}

#[test]
fn a_body_of_mesh_faces_keeps_its_color() {
    // The kernel does not cut one in a local section, so its lines stay too.
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().adopts_bounds.set(true);
    let mut shape = MockShape::imported("mesh", 6);
    shape.bounds = Some(BoundingBox {
        min: [0.0; 3],
        max: [40.0, 30.0, 20.0],
    });
    let scan = ImportBody {
        name: Some("scan".to_owned()),
        color: None,
        shape,
        face_colors: Vec::new(),
    };
    let files = &doc.kernel().files;
    files.borrow_mut().insert("scan.stl".to_owned(), vec![scan]);
    command(&mut doc, json!({"cmd": "import_file", "path": "scan.stl"}));
    mesh_body(&doc, "F1.b0", face(0.0));
    draw_front(&mut doc);
    cut(&mut doc, SQUARE, "straight");
    assert_colored(&doc, |_| false, 0.0);
}
