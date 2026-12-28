// SPDX-License-Identifier: MIT
//! The color of a shaded section view ends exactly at the section's depth,
//! at its plane and at the ends of a line it is limited to, also in the
//! middle of a flat face of two triangles (mitcad#7142).
//!
//! One body whose bounds are x -20 to 80, y 0 to 40, z 0 to 40, and one
//! inclined flat face of it, from z 0 at x 0 up to z 40 at x 80 (z is half
//! of x), lit differently at its foot and at its top. The section along x 20
//! looks along +x: y from the far end at its left, z up. So a stretch of the
//! face along x is one of the view's height, half as long.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::FaceMeshes;
use mitcad_model::ids::BodyUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::shade::Gradient;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The section's line (the front view's x and z) past all of the body's
/// height, one from z 5 to 15 only, and one before the inclined face.
const LINE: [[f64; 2]; 2] = [[20.0, -5.0], [20.0, 45.0]];
const SHORT: [[f64; 2]; 2] = [[20.0, 5.0], [20.0, 15.0]];
const BEFORE: [[f64; 2]; 2] = [[-10.0, -5.0], [-10.0, 45.0]];

/// How wide the face is in the view.
const WIDTH: f64 = 40.0;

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// The face's two triangles.
fn slope() -> FaceMeshes {
    let foot = [-1.0, 0.0, 0.0];
    let top = [-0.6, 0.0, 0.8];
    FaceMeshes {
        vertices: vec![
            [0.0, 0.0, 0.0],
            [80.0, 0.0, 40.0],
            [80.0, 40.0, 40.0],
            [0.0, 40.0, 0.0],
        ],
        normals: vec![foot, top, top, foot],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        face_triangles: vec![2],
        ..FaceMeshes::default()
    }
}

/// The body, and a drawing with its front view (view 1) and its shaded view
/// from the left (view 2), which looks as the section does.
fn drawn() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-20, 0],
             "width": 100, "height": 40},
            {"cmd": "add_feature", "def": {"type": "extrude",
              "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 40}, "operation": "new_body"}},
        ]),
    );
    let body: BodyUid = "F2.b0".parse().unwrap();
    let history = doc.body_shape(body).unwrap().history.clone();
    let kernel = doc.kernel();
    kernel.cuts_sections.set(true);
    kernel
        .shape_face_meshes
        .borrow_mut()
        .insert(history, slope());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 200], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "left",
               "at": [100, 100], "scale": "1:1", "style": {"shaded": true}}),
    );
    doc
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// A shaded section of the front view along this line, limited to it or
/// not, this deep; its id.
fn section(
    doc: &mut Document<MockKernel>,
    line: [[f64; 2]; 2],
    bounded: bool,
    depth: Option<f64>,
) -> u64 {
    let place = point(&view(doc, 1)["place"]);
    let line = line.map(|c| [place[0] + c[0], place[1] + c[1]]);
    let mut add = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section",
                         "parent": 1, "at": [300, 150], "line": line, "bounded": bounded,
                         "style": {"shaded": true}});
    if let Some(depth) = depth {
        add["depth"] = json!(depth);
    }
    command(doc, add)["view"].as_u64().unwrap()
}

/// The colored polygons of a view, each with its gradient, measured from
/// where the view has the model's origin.
fn colored(doc: &Document<MockKernel>, id: u64) -> Vec<(Vec<[f64; 2]>, Gradient)> {
    let shown = view(doc, id);
    let place = point(&shown["place"]);
    let from_place = |p: &Value| {
        let p = point(p);
        [p[0] - place[0], p[1] - place[1]]
    };
    let groups = sheet(doc)["groups"].clone();
    let group = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == "view" && g["id"] == shown["group"])
        .unwrap_or_else(|| panic!("no group of view {id}"));
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item.get("shade").is_some())
        .map(|item| {
            let points = item["shade"].as_array().unwrap();
            let gradient = Gradient {
                from: from_place(&item["from"]),
                to: from_place(&item["to"]),
                colors: serde_json::from_value(item["colors"].clone()).unwrap(),
            };
            (points.iter().map(from_place).collect(), gradient)
        })
        .collect()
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

/// The light of the face where nothing cuts it, which changes with the
/// height alone.
fn light(doc: &Document<MockKernel>) -> Gradient {
    colored(doc, 2)[0].1
}

/// That a view's color covers the face at these stretches of its height,
/// from side to side, and nothing else, in the light it has uncut.
fn assert_colored(doc: &Document<MockKernel>, id: u64, wanted: &[[f64; 2]]) {
    let uncut = light(doc);
    let mut covered = vec![0.0; wanted.len()];
    for (polygon, gradient) in colored(doc, id) {
        let of = wanted.iter().position(|[low, high]| {
            polygon.iter().all(|p| {
                p[0] > -WIDTH - 1e-6 && p[0] < 1e-6 && p[1] > low - 1e-6 && p[1] < high + 1e-6
            })
        });
        let Some(of) = of else {
            panic!("color outside {wanted:?}: {polygon:?}");
        };
        covered[of] += area(&polygon);
        for p in &polygon {
            let (got, want) = (gradient.at(*p), uncut.at(*p));
            assert!(
                (0..3).all(|k| near(got[k], want[k])),
                "at {p:?}: {got:?}, not {want:?}"
            );
        }
    }
    for ([low, high], covered) in wanted.iter().zip(&covered) {
        let whole = (high - low) * WIDTH;
        assert!(
            (covered - whole).abs() < 1e-3,
            "{covered} of {whole} from {low} to {high}"
        );
    }
}

#[test]
fn color_ends_at_the_depth_in_the_middle_of_an_inclined_face() {
    let mut doc = drawn();
    // The light changes along the face, so that a piece in another light
    // would show.
    let uncut = light(&doc);
    assert!(!near(uncut.at([0.0, 0.0])[0], uncut.at([0.0, 40.0])[0]));
    // From x 20 to 50.
    let id = section(&mut doc, LINE, false, Some(30.0));
    assert_colored(&doc, id, &[[10.0, 25.0]]);
}

#[test]
fn color_of_a_limited_section_ends_at_its_depth_within_its_line_only() {
    let mut doc = drawn();
    // Between z 5 and 15 from x 20 to 25; below and above nothing is cut.
    let id = section(&mut doc, SHORT, true, Some(5.0));
    assert_colored(&doc, id, &[[0.0, 5.0], [10.0, 12.5], [15.0, 40.0]]);
}

#[test]
fn an_inclined_face_across_the_plane_has_no_color_of_the_part_taken_away() {
    let mut doc = drawn();
    let id = section(&mut doc, LINE, false, None);
    assert_colored(&doc, id, &[[10.0, 40.0]]);
    let id = section(&mut doc, SHORT, true, None);
    assert_colored(&doc, id, &[[0.0, 5.0], [10.0, 40.0]]);
}

#[test]
fn a_face_a_section_does_not_cross_keeps_its_triangles() {
    let mut doc = drawn();
    // A view that is no section paints the two triangles as they are.
    let whole = colored(&doc, 2);
    let expected: [[[f64; 2]; 3]; 2] = [
        [[0.0, 0.0], [0.0, 40.0], [-40.0, 40.0]],
        [[0.0, 0.0], [-40.0, 40.0], [-40.0, 0.0]],
    ];
    assert_eq!(whole.len(), 2, "{whole:?}");
    for corners in expected {
        assert!(
            whole.iter().any(|(polygon, _)| polygon.len() == 3
                && corners
                    .iter()
                    .all(|c| polygon.iter().any(|p| near(p[0], c[0]) && near(p[1], c[1])))),
            "no {corners:?} among {whole:?}"
        );
    }
    // And so does a section in front of the face, as deep as the body and
    // more, across the view or limited to its line.
    for (bounded, depth) in [(false, None), (false, Some(200.0)), (true, Some(200.0))] {
        let id = section(&mut doc, BEFORE, bounded, depth);
        let cut = colored(&doc, id);
        assert_eq!(cut.len(), whole.len(), "{cut:?}");
        for ((got, light), (want, whole_light)) in cut.iter().zip(&whole) {
            let same = |a: &[f64; 2], b: &[f64; 2]| near(a[0], b[0]) && near(a[1], b[1]);
            assert!(
                got.len() == want.len() && got.iter().zip(want).all(|(a, b)| same(a, b)),
                "{got:?}, not {want:?}"
            );
            assert!(
                same(&light.from, &whole_light.from) && same(&light.to, &whole_light.to),
                "{light:?}, not {whole_light:?}"
            );
            assert_eq!(light.colors, whole_light.colors);
        }
    }
}
