// SPDX-License-Identifier: MIT
//! Setback distances per corner (mitcad#3952, GitHub mitcad/Mitcad#1364),
//! with the mock kernel: a Fillet's or a Chamfer's `setbacks` list, a
//! vertex and a distance each. The panel's preview reports the corners the
//! feature sets back with their worked-out distances (`setback_corners`);
//! a listed corner goes to the kernel with its distance, a literal, a
//! parameter or an expression; parameter changes, edits, Undo and Redo,
//! and saving and opening again keep it; commands with a distance that is
//! no length above zero, a corner listed twice, another field or a corner
//! type that sets no corner back are refused with the document unchanged;
//! a vertex that is no corner of the feature fails it in words. The
//! geometry is `geometry.fillet_setback_distances` and
//! `cli.fillet_setback_distances`.

use serde_json::{Value, json};

use mitcad_model::test_support::{Block, block, corner, top_edge};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// The block's body and the three edges of its corner at the end of its
/// first two sides: where they meet, the feature sets a corner back.
struct Corner {
    body: String,
    edges: Vec<String>,
}

impl Corner {
    fn of(b: &Block) -> Self {
        Self {
            body: b.body.to_string(),
            edges: vec![
                corner(b.extrude, 1, 1).to_string(),
                top_edge(b.extrude, 1, &b.region, 0).to_string(),
                top_edge(b.extrude, 1, &b.region, 1).to_string(),
            ],
        }
    }

    /// A 2 mm fillet of the corner's edges with setback corners,
    /// `setbacks` listed.
    fn fillet(&self, setbacks: Value) -> Value {
        json!({"type": "fillet", "body": self.body,
               "sets": [{"edges": self.edges, "size": {"type": "constant", "radius": 2.0}}],
               "rolling_ball_corners": false, "setbacks": setbacks})
    }

    /// A 1 mm chamfer of the corner's edges with the corner type `corner`,
    /// `setbacks` listed.
    fn chamfer(&self, corner: &str, setbacks: Value) -> Value {
        json!({"type": "chamfer", "body": self.body,
               "sets": [{"edges": self.edges, "size": {"type": "equal_distance", "distance": 1.0}}],
               "corner": corner, "setbacks": setbacks})
    }
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

/// The preview of adding `def`: its report.
fn preview(doc: &mut Document<MockKernel>, def: Value) -> Value {
    let command = json!({"cmd": "add_feature", "def": def});
    serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap()
}

/// The one corner the preview of `def` reports: its vertex and distance.
fn the_corner(doc: &mut Document<MockKernel>, def: Value) -> (String, f64) {
    let report = preview(doc, def);
    let corners = report["setback_corners"]
        .as_array()
        .unwrap_or_else(|| panic!("no setback corners: {report}"));
    assert_eq!(corners.len(), 1, "{report}");
    (
        corners[0]["vertex"].as_str().unwrap().to_owned(),
        corners[0]["distance"].as_f64().unwrap(),
    )
}

/// The feature's definition as the `feature` query returns it.
fn feature_def(doc: &Document<MockKernel>, uid: &str) -> Value {
    let query = json!({"query": "feature", "uid": uid}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    answer["def"].clone()
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    opened
}

#[test]
fn a_fillet_corner_listed_goes_to_the_kernel_with_its_distance() {
    let mut b = block();
    let c = Corner::of(&b);
    // The panel's preview: the corner with its worked-out setback (the
    // mock's 1.5 times the radius); with rolling ball corners there is
    // none to list.
    let (vertex, automatic) = the_corner(&mut b.doc, c.fillet(json!([])));
    assert_eq!(automatic, 3.0);
    let mut rolling = c.fillet(json!([]));
    rolling["rolling_ball_corners"] = json!(true);
    assert!(preview(&mut b.doc, rolling)["setback_corners"].is_null());

    // Listed at a parameter: built with it.
    run(
        &mut b.doc,
        json!({"cmd": "add_parameter", "name": "sb", "expression": "5 mm"}),
    )
    .unwrap();
    let listed = c.fillet(json!([{"vertex": vertex, "distance": "sb"}]));
    let reply = run(&mut b.doc, json!({"cmd": "add_feature", "def": listed})).unwrap();
    let uid = reply["uid"].as_str().expect("uid").to_owned();
    assert_eq!(b.doc.status(uid.parse().unwrap()), Some(&FeatureStatus::Ok));
    let at = |d: &str| format!(",setbacks {vertex}={d})");
    assert!(
        b.history(b.body).contains(&at("5")),
        "{}",
        b.history(b.body)
    );
    // The preview of the feature's edit still reports the worked-out
    // distance, so a row emptied again shows it.
    let edit = json!({"cmd": "edit_feature", "uid": uid, "def": c.fillet(json!([]))});
    let report: Value = serde_json::from_str(&b.doc.preview(&edit.to_string()).unwrap()).unwrap();
    assert_eq!(
        report["setback_corners"][0]["distance"],
        json!(3.0),
        "{report}"
    );

    // The parameter changed, then Undo and Redo.
    run(
        &mut b.doc,
        json!({"cmd": "set_parameter", "name": "sb", "expression": "7 mm"}),
    )
    .unwrap();
    assert!(
        b.history(b.body).contains(&at("7")),
        "{}",
        b.history(b.body)
    );
    run(&mut b.doc, json!({"cmd": "undo"})).unwrap();
    assert!(
        b.history(b.body).contains(&at("5")),
        "{}",
        b.history(b.body)
    );
    run(&mut b.doc, json!({"cmd": "redo"})).unwrap();
    assert!(
        b.history(b.body).contains(&at("7")),
        "{}",
        b.history(b.body)
    );

    // An expression.
    let expression = c.fillet(json!([{"vertex": vertex, "distance": "sb + 1 mm"}]));
    run(
        &mut b.doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": expression}),
    )
    .unwrap();
    assert!(
        b.history(b.body).contains(&at("8")),
        "{}",
        b.history(b.body)
    );

    // Saved and opened again: the same list, the same body.
    let history = b.history(b.body);
    let opened = reopened(&b.doc);
    assert_eq!(
        opened.body_shape(b.body).map(|s| s.history.clone()),
        Some(history)
    );
    let setbacks = &feature_def(&opened, &uid)["setbacks"];
    assert_eq!(setbacks.as_array().map(Vec::len), Some(1), "{setbacks}");
    assert_eq!(setbacks[0]["vertex"], json!(vertex), "{setbacks}");

    // The row removed: every corner worked out again.
    run(
        &mut b.doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": c.fillet(json!([]))}),
    )
    .unwrap();
    assert!(
        !b.history(b.body).contains("setbacks"),
        "{}",
        b.history(b.body)
    );
    assert!(feature_def(&b.doc, &uid).get("setbacks").is_none());
    run(&mut b.doc, json!({"cmd": "undo"})).unwrap();
    assert!(
        b.history(b.body).contains(&at("8")),
        "{}",
        b.history(b.body)
    );
}

#[test]
fn setbacks_refused_leave_the_document_unchanged() {
    let mut b = block();
    let c = Corner::of(&b);
    let (vertex, _) = the_corner(&mut b.doc, c.fillet(json!([])));
    let reply = run(
        &mut b.doc,
        json!({"cmd": "add_feature", "def": c.fillet(json!([]))}),
    )
    .unwrap();
    let uid = reply["uid"].as_str().expect("uid").to_owned();
    let saved = b.doc.to_json();
    let history = b.history(b.body);

    let mut rolling = c.fillet(json!([{"vertex": vertex, "distance": 4.0}]));
    rolling["rolling_ball_corners"] = json!(true);
    for (def, expected) in [
        (
            c.fillet(json!([{"vertex": vertex, "distance": 0.0}])),
            "greater than zero",
        ),
        (
            c.fillet(json!([{"vertex": vertex, "distance": -1.0}])),
            "greater than zero",
        ),
        (
            c.fillet(
                json!([{"vertex": vertex, "distance": 4.0}, {"vertex": vertex, "distance": 5.0}]),
            ),
            "listed twice",
        ),
        (
            c.fillet(json!([{"vertex": vertex, "distance": 4.0, "edge": c.edges[0]}])),
            "unknown field",
        ),
        (rolling, "sets no corner back"),
    ] {
        // Neither an edit nor a new feature.
        let edit = json!({"cmd": "edit_feature", "uid": uid, "def": def.clone()});
        let error = run(&mut b.doc, edit.clone()).unwrap_err();
        assert!(error.contains(expected), "{edit}: {error}");
        assert_eq!(b.doc.to_json(), saved, "{edit}");
        assert_eq!(b.history(b.body), history, "{edit}");
        let features = b.doc.features().count();
        let add = json!({"cmd": "add_feature", "def": def});
        let error = run(&mut b.doc, add.clone()).unwrap_err();
        assert!(error.contains(expected), "{add}: {error}");
        assert_eq!(b.doc.features().count(), features, "{add}");
        assert_eq!(b.history(b.body), history, "{add}");
    }

    // A vertex where the fillet sets no corner back (the block's corner at
    // the other end of the edge along its sides): the fillet fails, and
    // Undo takes the edit back.
    let other = vertex.replace(":end(", ":start(");
    assert_ne!(other, vertex);
    let foreign = c.fillet(json!([{"vertex": other, "distance": 4.0}]));
    run(
        &mut b.doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": foreign}),
    )
    .unwrap();
    assert!(
        matches!(
            b.doc.status(uid.parse().unwrap()),
            Some(FeatureStatus::Failed(_))
        ),
        "{:?}",
        b.doc.status(uid.parse().unwrap())
    );
    run(&mut b.doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(b.doc.status(uid.parse().unwrap()), Some(&FeatureStatus::Ok));
    assert_eq!(b.history(b.body), history);
}

#[test]
fn a_chamfer_blend_corner_listed_goes_to_the_kernel_with_its_distance() {
    let mut b = block();
    let c = Corner::of(&b);
    // The mock's worked-out blend setback: twice the distance.
    let (vertex, automatic) = the_corner(&mut b.doc, c.chamfer("blend", json!([])));
    assert_eq!(automatic, 2.0);
    assert!(preview(&mut b.doc, c.chamfer("miter", json!([])))["setback_corners"].is_null());

    let listed = c.chamfer("blend", json!([{"vertex": vertex, "distance": 3.0}]));
    let reply = run(&mut b.doc, json!({"cmd": "add_feature", "def": listed})).unwrap();
    let uid = reply["uid"].as_str().expect("uid").to_owned();
    assert_eq!(b.doc.status(uid.parse().unwrap()), Some(&FeatureStatus::Ok));
    assert!(
        b.history(b.body)
            .contains(&format!(",setbacks {vertex}=3)")),
        "{}",
        b.history(b.body)
    );
    let opened = reopened(&b.doc);
    let setbacks = &feature_def(&opened, &uid)["setbacks"];
    assert_eq!(setbacks.as_array().map(Vec::len), Some(1), "{setbacks}");
    assert_eq!(setbacks[0]["vertex"], json!(vertex), "{setbacks}");

    // Another corner type sets no corner back: refused, nothing changed.
    let saved = b.doc.to_json();
    let miter = c.chamfer("miter", json!([{"vertex": vertex, "distance": 3.0}]));
    let error = run(
        &mut b.doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": miter}),
    )
    .unwrap_err();
    assert!(error.contains("sets no corner back"), "{error}");
    assert_eq!(b.doc.to_json(), saved);
}
