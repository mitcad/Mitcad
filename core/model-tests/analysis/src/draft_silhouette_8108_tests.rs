// SPDX-License-Identifier: MIT
//! Silhouette Curve from a Draft Analysis (mitcad#8108): the curve that the
//! `draft_silhouette` query gives is asked of the kernel along the pull the
//! analysis has, in the coordinates of the bodies' component, however the
//! component is placed and whatever the pull was picked on; and why there is
//! none is said rather than a direction guessed.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::ImportBody;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn silhouette(doc: &Document<MockKernel>, fields: Value) -> Value {
    let mut query = json!({"query": "draft_silhouette", "bodies": ["F2.b0"]});
    for (key, value) in fields.as_object().unwrap() {
        query[key] = value.clone();
    }
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A 20 mm block (F2.b0) in Block (C1), which O1 turns `degrees` about X,
/// with the root active.
fn placed(degrees: f64) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "create_component", "name": "Block", "transform": {"translation": [100, 20, 30],
                "rotation": {"axis": [1, 0, 0], "angle": degrees.to_radians()}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
                "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    // The curve the mock kernel finds, whatever it is asked for.
    doc.kernel().silhouettes.borrow_mut().insert(
        format!("F2:end({R})"),
        vec![Curve3::Line {
            start: [0.0, 0.0, 20.0],
            end: [20.0, 0.0, 20.0],
        }],
    );
    doc
}

fn top() -> Value {
    json!({"body": "F2.b0", "face": format!("F2:end({R})")})
}

/// The direction the kernel is asked for by the curve of an answer, made in
/// the component the answer names.
fn along(doc: &mut Document<MockKernel>, answer: &Value) -> String {
    command(
        doc,
        json!({"cmd": "activate_component", "component": answer["component"]}),
    );
    command(
        doc,
        json!({"cmd": "add_feature", "def": answer["definition"]}),
    );
    let spec = doc
        .kernel()
        .specs
        .borrow()
        .iter()
        .rfind(|s| s.starts_with("isoclines "))
        .cloned()
        .unwrap_or_default();
    command(doc, json!({"cmd": "undo"}));
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
    spec
}

#[test]
fn the_curve_runs_along_the_analysis_pull_where_the_component_is_placed() {
    // Turned a quarter about X, the design's +Z is the component's +Y, and
    // its own +Z, the top's outward normal, the design's -Y.
    for (fields, direction, expected) in [
        (json!({}), json!("y"), "0,1,0"),
        (json!({"flip": true}), json!("y"), "0,-1,0"),
        // The root's own axis, and the component's by its occurrence.
        (json!({"pull": "y"}), json!("z"), "0,0,-1"),
        (
            json!({"pull": "y", "occurrence": "O1"}),
            json!("y"),
            "0,1,0",
        ),
        // A planar face: outward in the analysis, into the material in the
        // curve.
        (json!({"pull": top(), "occurrence": "O1"}), top(), "0,0,1"),
        (
            json!({"pull": top(), "occurrence": "O1", "flip": true}),
            top(),
            "0,0,-1",
        ),
    ] {
        // A document for each: a definition it had before is not computed
        // again, so the kernel would not be asked.
        let mut doc = placed(90.0);
        let answer = silhouette(&doc, fields.clone());
        assert_eq!(answer["component"], "C1", "{fields}: {answer}");
        assert_eq!(answer["left_out"], json!([]), "{fields}: {answer}");
        assert_eq!(
            answer["definition"]["direction"], direction,
            "{fields}: {answer}"
        );
        assert_eq!(
            along(&mut doc, &answer),
            format!("isoclines all along {expected} at 0"),
            "{fields}: {answer}"
        );
    }

    // Turned by 30 degrees nothing the component has by itself is along the
    // design's Z: said, not rounded to the nearest axis. Its face still is
    // along itself.
    let mut doc = placed(30.0);
    let answer = silhouette(&doc, json!({}));
    assert_eq!(answer, json!({"left_out": [], "reason": "no_direction"}));
    let answer = silhouette(&doc, json!({"pull": top()}));
    assert_eq!(
        along(&mut doc, &answer),
        "isoclines all along 0,0,1 at 0",
        "{answer}"
    );
}

#[test]
fn mesh_bodies_are_left_out_and_several_components_have_no_one_curve() {
    let mut doc = placed(0.0);
    // A solid and a mesh body in the root.
    for (path, history, faces) in [("plate.step", "plate", 6), ("scan.stl", "mesh", 1)] {
        doc.kernel().files.borrow_mut().insert(
            path.to_owned(),
            vec![ImportBody {
                name: None,
                color: None,
                shape: MockShape::imported(history, faces),
                face_colors: Vec::new(),
            }],
        );
        // Into the root itself: a STEP file has a component of its own else.
        command(
            &mut doc,
            json!({"cmd": "import_file", "path": path, "wrap": false}),
        );
    }
    let (plate, scan) = ("F3.b0", "F4.b0");
    assert_eq!(
        silhouette(&doc, json!({"bodies": [scan, plate]})),
        json!({"component": "C0", "left_out": [scan],
               "definition": {"type": "silhouette_curve", "bodies": [plate], "direction": "z"}})
    );
    assert_eq!(
        silhouette(&doc, json!({"bodies": [scan]})),
        json!({"left_out": [scan], "reason": "no_solid"})
    );
    assert_eq!(
        silhouette(&doc, json!({"bodies": ["F2.b0", plate, scan]})),
        json!({"left_out": [scan], "reason": "several_components"})
    );
    // A body that is gone is the analysis' own error.
    assert!(silhouette(&doc, json!({"bodies": ["F9.b0"]}))["error"].is_string());
}
