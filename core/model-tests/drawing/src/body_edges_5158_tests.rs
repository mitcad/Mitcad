// SPDX-License-Identifier: MIT
//! Hidden Edges and Tangent Edges per body in a drawing's view
//! (mitcad#5158, `edit_drawing_body_edges`) on the mock kernel, whose
//! boxes are hollow here (`MockKernel::hollow_walls`: each box's cavity
//! edges, hidden from every side, given as hidden lines of that box when a
//! view asks for them) and give one tangent line each when asked for
//! tangent edges (`MockKernel::box_tangent_lines`). Two boxes side by side
//! in a front view: a body's choice draws its hidden (tangent) lines alone
//! whatever the view's switch says; cleared, it drops only its own; the
//! choices are one undo step each, kept in the file, taken by a projected
//! view that takes its parent's style, and drawn in the exported files as
//! on the sheet. A view without choices is projected as before.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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
    serde_json::from_str::<Value>(&answer).unwrap()["sheets"][0].clone()
}

/// A view of the sheet in the `drawing` query.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The lines and polylines of the view group `group` drawn with `pen`,
/// each as its points on the sheet (mm).
fn drawn(doc: &Document<MockKernel>, group: &str, pen: &str) -> Vec<Vec<[f64; 2]>> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["id"] == group)
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter(|i| i["pen"] == pen)
        .filter_map(|i| i.get("line").or_else(|| i.get("polyline")).cloned())
        .map(|points| serde_json::from_value(points).unwrap())
        .collect()
}

/// The box on the sheet (lowest and highest corner, mm) of a model box
/// (`low` to `high`) as view `id` of the first sheet sees it.
fn sheet_box(doc: &Document<MockKernel>, id: u32, low: [f64; 3], high: [f64; 3]) -> [[f64; 2]; 2] {
    let drawing = doc.find_drawing("D1").unwrap();
    let sheet = &drawing.sheets[0];
    let spec = sheet.spec(id).unwrap();
    let place = sheet.view(id).unwrap().place;
    let scale = sheet.scale(id);
    let mut out = [[f64::MAX; 2], [f64::MIN; 2]];
    for i in 0..8 {
        let p: [f64; 3] = std::array::from_fn(|k| if i & (1 << k) == 0 { low[k] } else { high[k] });
        let v = spec.project(p);
        for k in 0..2 {
            let s = place[k] + scale * v[k];
            out[0][k] = out[0][k].min(s);
            out[1][k] = out[1][k].max(s);
        }
    }
    out
}

/// Whether every point of a line lies in a box on the sheet.
fn inside(line: &[[f64; 2]], b: [[f64; 2]; 2]) -> bool {
    line.iter()
        .all(|p| (0..2).all(|k| p[k] > b[0][k] - 1e-6 && p[k] < b[1][k] + 1e-6))
}

/// A kernel whose boxes are hollow with walls 2 thick and give a tangent
/// line each.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.hollow_walls.set(Some(2.0));
    kernel.box_tangent_lines.set(true);
    kernel
}

/// Two hollow 40 x 30 x 20 boxes side by side: F2.b0 at x 0 to 40, F4.b0
/// at x 60 to 100; an A3 drawing with their front view at 1:1 (view 1),
/// Hidden Edges and Tangent Edges off.
fn two_boxes() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [60, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
             "at": [120, 120], "scale": "1:1"},
        ]),
    );
    doc
}

/// The cavities of the two boxes and the boxes themselves, in the model.
const CAVITY_A: [[f64; 3]; 2] = [[2.0, 2.0, 2.0], [38.0, 28.0, 18.0]];
const CAVITY_B: [[f64; 3]; 2] = [[62.0, 2.0, 2.0], [98.0, 28.0, 18.0]];
const BOX_A: [[f64; 3]; 2] = [[0.0, 0.0, 0.0], [40.0, 30.0, 20.0]];
const BOX_B: [[f64; 3]; 2] = [[60.0, 0.0, 0.0], [100.0, 30.0, 20.0]];

/// The hidden lines of view `id`'s group `group`: how many lie in each
/// box's cavity, and whether every one lies in one of them.
fn hidden_in(doc: &Document<MockKernel>, id: u32, group: &str) -> (usize, usize, bool) {
    let a = sheet_box(doc, id, CAVITY_A[0], CAVITY_A[1]);
    let b = sheet_box(doc, id, CAVITY_B[0], CAVITY_B[1]);
    let lines = drawn(doc, group, "hidden");
    let in_a = lines.iter().filter(|l| inside(l, a)).count();
    let in_b = lines.iter().filter(|l| inside(l, b)).count();
    (in_a, in_b, in_a + in_b == lines.len())
}

#[test]
fn a_body_s_hidden_edges_draw_its_hidden_lines_alone() {
    let mut doc = two_boxes();
    // Hidden Edges off: nothing hidden; the view projected without them.
    assert_eq!(hidden_in(&doc, 1, "view-front"), (0, 0, true));
    assert!(view(&doc, 1)["body_edges"].as_array().unwrap().is_empty());

    // F4.b0's Hidden checked: its cavity's hidden lines alone, the other
    // box hiding nothing of its own.
    let answer = command(
        &mut doc,
        json!({"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1,
               "body": "F4.b0", "hidden": true}),
    );
    assert_eq!(
        answer["body_edges"],
        json!([{"body": "F4.b0", "hidden": true}])
    );
    assert_eq!(view(&doc, 1)["body_edges"], answer["body_edges"]);
    let (in_a, in_b, only) = hidden_in(&doc, 1, "view-front");
    assert_eq!(in_a, 0, "nothing of the other box hidden");
    assert!(in_b > 0, "the chosen box's cavity hidden");
    assert!(only, "nothing else hidden");
    // The view's own switch stays off.
    assert_ne!(view(&doc, 1)["style"]["hidden_lines"], true);

    // One undo step: back to nothing hidden; redone.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(hidden_in(&doc, 1, "view-front"), (0, 0, true));
    assert!(view(&doc, 1)["body_edges"].as_array().unwrap().is_empty());
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(hidden_in(&doc, 1, "view-front").0, 0);
    assert!(hidden_in(&doc, 1, "view-front").1 > 0);

    // Kept in the file: read back, the same choice and the same lines.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert!(saved.contains("\"body_edges\""), "{file}");
    let mut reopened = Document::from_json(&saved, kernel()).unwrap();
    // Loading evaluates nothing: built again as on opening a design.
    command(&mut reopened, json!({"cmd": "recompute"}));
    assert_eq!(view(&reopened, 1)["body_edges"], answer["body_edges"]);
    assert_eq!(
        hidden_in(&reopened, 1, "view-front"),
        hidden_in(&doc, 1, "view-front")
    );

    // A null follows the view again: nothing chosen, nothing hidden.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1,
               "body": "F4.b0", "hidden": null}),
    );
    assert!(view(&doc, 1)["body_edges"].as_array().unwrap().is_empty());
    assert_eq!(hidden_in(&doc, 1, "view-front"), (0, 0, true));
}

#[test]
fn a_body_s_hidden_edges_cleared_drop_its_hidden_lines_only() {
    let mut doc = two_boxes();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"hidden_lines": true}}),
    );
    let (in_a, in_b, only) = hidden_in(&doc, 1, "view-front");
    assert!(in_a > 0 && in_b > 0 && only);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1,
               "body": "F2.b0", "hidden": false}),
    );
    let (in_a, in_b_now, only) = hidden_in(&doc, 1, "view-front");
    assert_eq!(in_a, 0, "the cleared box's hidden lines gone");
    assert_eq!(in_b_now, in_b, "the other box's as they were");
    assert!(only);
    // Use View Style: the view's own again.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1,
               "body": "F2.b0", "reset": true}),
    );
    assert!(hidden_in(&doc, 1, "view-front").0 > 0);
}

#[test]
fn a_body_s_tangent_edges_draw_its_tangent_lines_alone() {
    let mut doc = two_boxes();
    let a = sheet_box(&doc, 1, BOX_A[0], BOX_A[1]);
    let b = sheet_box(&doc, 1, BOX_B[0], BOX_B[1]);
    // Thin lines are the tangent lines here: none with Tangent Edges off.
    assert!(drawn(&doc, "view-front", "thin").is_empty());
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1,
               "body": "F2.b0", "tangent": true}),
    );
    let thin = drawn(&doc, "view-front", "thin");
    assert!(!thin.is_empty());
    assert!(thin.iter().all(|l| inside(l, a)), "{thin:?}");
    assert!(!thin.iter().any(|l| inside(l, b)));
    // Nothing hidden came with it.
    assert_eq!(hidden_in(&doc, 1, "view-front"), (0, 0, true));

    // Tangent Edges on with F2.b0's cleared: the other box's alone.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"tangent_edges": true}}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1,
               "body": "F2.b0", "tangent": false}),
    );
    let thin = drawn(&doc, "view-front", "thin");
    assert!(!thin.is_empty());
    assert!(thin.iter().all(|l| inside(l, b)), "{thin:?}");
}

#[test]
fn a_projected_view_with_its_parent_s_style_takes_its_body_choices() {
    let mut doc = two_boxes();
    let top = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    )["view"]
        .as_u64()
        .unwrap();
    assert_eq!(
        view(&doc, top)["own_style"],
        false,
        "it takes its parent's style"
    );
    assert_eq!(hidden_in(&doc, top as u32, "view-top"), (0, 0, true));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1,
               "body": "F4.b0", "hidden": true}),
    );
    let (in_a, in_b, only) = hidden_in(&doc, top as u32, "view-top");
    assert_eq!(in_a, 0);
    assert!(in_b > 0);
    assert!(only);
    // Its own choices go in its parent while it takes its parent's style.
    let refused = doc
        .command(
            &json!({"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": top,
                    "body": "F2.b0", "hidden": true})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains("parent view"), "{refused}");
}

#[test]
fn a_body_the_view_does_not_show_is_refused_and_exports_follow_the_sheet() {
    let mut doc = two_boxes();
    let refused = doc
        .command(
            &json!({"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1,
                    "body": "F9.b0", "hidden": true})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("the view does not show a body"),
        "{refused}"
    );
    let refused = doc
        .command(
            &json!({"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1,
                    "body": "F2.b0"})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains("give hidden or tangent"), "{refused}");

    // The SVG and the DXF draw the chosen body's hidden lines as the sheet
    // does: dashed in the SVG, on the DXF's HIDDEN layer; none before.
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("test-folders")
        .join(format!("body-edges-5158-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let export = |doc: &mut Document<MockKernel>, name: &str| {
        let path = dir.join(name);
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
        path
    };
    let dashes = |svg: &str| svg.matches("stroke-dasharray").count();
    let hidden_layer = |path: std::path::PathBuf| {
        mitcad_dxf::read_file(path)
            .unwrap()
            .on_layers(&["HIDDEN".to_owned()])
            .entities
            .len()
    };
    let svg_before = dashes(&std::fs::read_to_string(export(&mut doc, "before.svg")).unwrap());
    let dxf_before = hidden_layer(export(&mut doc, "before.dxf"));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1,
               "body": "F4.b0", "hidden": true}),
    );
    let svg_after = dashes(&std::fs::read_to_string(export(&mut doc, "after.svg")).unwrap());
    let dxf_after = hidden_layer(export(&mut doc, "after.dxf"));
    assert!(svg_after > svg_before, "{svg_before} -> {svg_after}");
    assert_eq!(dxf_before, 0);
    assert!(dxf_after > 0);
    std::fs::remove_dir_all(&dir).ok();
}
