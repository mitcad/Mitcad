// SPDX-License-Identifier: MIT
//! Trim and Split Face by a curve feature's curve (mitcad#5358, GitHub
//! mitcad/Mitcad#1727) with the mock kernel: a Curve on Face drawn on a
//! surface body's wall trims it (the kernel's `TrimTool::OnSurface`, no
//! sweep), an Offset Curve on a block's face splits that face
//! (`split_faces_along_curves`); both are references of the curve feature,
//! made again when it changes, kept through save and reopen, failing in
//! words when it is suppressed or lies off the surface, and refusing an
//! offset, a direction and a feature that makes no curve. The timeline
//! marks both curve features `curve_feature`, which the application's
//! Construction folder, its picks and its curve inputs follow. The geometry
//! is checked with OCCT by `geometry/tests/test_surface_modelling.cpp`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::TopoName;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// Whether a saved file holds a `trim_surface` definition with this tool.
fn has_trim_tool(value: &Value, tool: &Value) -> bool {
    match value {
        Value::Object(map) => {
            (map.get("type") == Some(&json!("trim_surface")) && map.get("tool") == Some(tool))
                || map.values().any(|v| has_trim_tool(v, tool))
        }
        Value::Array(items) => items.iter().any(|v| has_trim_tool(v, tool)),
        _ => false,
    }
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.command(&value.to_string()) {
        Ok(result) => panic!("{value} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn ok(doc: &Document<MockKernel>, feature: &str) {
    assert_eq!(status(doc, feature), FeatureStatus::Ok, "{feature}");
}

/// The failure's message a person reads.
fn failure(doc: &Document<MockKernel>, feature: &str) -> String {
    match status(doc, feature) {
        FeatureStatus::Failed(error) => error.message.clone(),
        other => panic!("expected a failure of {feature}, got {other:?}"),
    }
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

fn references(doc: &Document<MockKernel>, feature: &str, of: &str) -> bool {
    doc.feature(uid(feature))
        .unwrap()
        .def
        .references()
        .features
        .contains(&uid(of))
}

const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The face of `feature`'s profile over c1 (a block's side, a wall).
fn side(feature: &str) -> String {
    format!("{feature}:side(c1[c4,c2])")
        .parse::<TopoName>()
        .unwrap()
        .to_string()
}

/// Sketch1 (F1), a 60 x 40 rectangle on XY, and a 60 x 40 block 20 high
/// (Extrude1, F2, body F2.b0) and its walls as a surface 10 high
/// (Extrude2, F3, body F3.b0).
fn block_and_walls() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60,
               "height": 40}),
    );
    for (surface, height) in [(false, 20), (true, 10)] {
        let made = add(
            &mut doc,
            json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": REGION}],
                   "extent": {"type": "distance", "distance": height}, "operation": "new_body",
                   "surface": surface}),
        );
        ok(&doc, &made);
    }
    doc
}

fn curve_on_face(body: &str, face: &str, points: Value) -> Value {
    json!({"type": "curve_on_face", "face": {"body": body, "face": face}, "points": points})
}

/// The features the timeline marks `curve_feature`.
fn curve_features(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f.get("curve_feature") == Some(&json!(true)))
        .map(|f| f["uid"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_curve_on_face_trims_the_surface_it_lies_on() {
    let mut doc = block_and_walls();
    // Across the wall at y = 0 from its bottom edge to its top edge.
    let curve = add(
        &mut doc,
        curve_on_face(
            "F3.b0",
            &side("F3"),
            json!([[20, 0, 0], [30, 0, 5], [40, 0, 10]]),
        ),
    );
    assert_eq!(curve, "F4");
    ok(&doc, &curve);
    let trim = add(
        &mut doc,
        json!({"type": "trim_surface", "body": "F3.b0", "tool": {"feature": curve},
               "keep": [[5, 0, 5]]}),
    );
    ok(&doc, &trim);
    assert_eq!(
        specs(&doc, "trim_surface").last().map(String::as_str),
        Some("trim_surface(curves on the surface c1, 1 keep points, extend true)")
    );
    assert!(references(&doc, &trim, &curve));
    // Not extended: the spec says so.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": trim, "def": {"type": "trim_surface",
               "body": "F3.b0", "tool": {"feature": curve}, "extend": false,
               "keep": [[5, 0, 5]]}}),
    );
    ok(&doc, &trim);
    assert_eq!(
        specs(&doc, "trim_surface").last().map(String::as_str),
        Some("trim_surface(curves on the surface c1, 1 keep points, extend false)")
    );

    // The curve edited: the trim made again from it.
    let before = specs(&doc, "trim_surface").len();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve,
               "def": curve_on_face("F3.b0", &side("F3"), json!([[25, 0, 0], [35, 0, 10]]))}),
    );
    ok(&doc, &curve);
    ok(&doc, &trim);
    assert!(specs(&doc, "trim_surface").len() > before);

    // Saved and reopened: the same definition, the trim made again.
    // The design file is written pretty-printed: the trim's tool is looked
    // for in the parsed file, not as a compact substring.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert!(
        has_trim_tool(&file, &json!({"feature": curve.as_str()})),
        "{saved}"
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    ok(&loaded, &trim);

    // Suppressed, the curve feature has no curve: the trim says so.
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": curve, "suppressed": true}),
    );
    let message = failure(&doc, &trim);
    assert!(message.contains("has no curve"), "{message}");
}

#[test]
fn an_offset_curve_splits_the_face_it_lies_on() {
    let mut doc = block_and_walls();
    let source = add(
        &mut doc,
        curve_on_face(
            "F2.b0",
            &side("F2"),
            json!([[10, 0, 5], [30, 0, 10], [50, 0, 15]]),
        ),
    );
    let offset = add(
        &mut doc,
        json!({"type": "offset_curve", "source": {"feature": source},
               "face": {"body": "F2.b0", "face": side("F2")}, "distance": 2}),
    );
    ok(&doc, &offset);
    let split = add(
        &mut doc,
        json!({"type": "split_face", "body": "F2.b0", "faces": [side("F2")],
               "tool": {"feature": offset}}),
    );
    ok(&doc, &split);
    assert_eq!(
        specs(&doc, "split_faces_along_curves")
            .last()
            .map(String::as_str),
        Some(&*format!(
            "split_faces_along_curves({} by c1, extend true)",
            side("F2")
        ))
    );
    assert!(references(&doc, &split, &offset));
    // The face in two pieces, `#0` and `#1`.
    let pieces = doc
        .body_shape("F2.b0".parse().unwrap())
        .unwrap()
        .faces
        .iter()
        .filter(|f| f.to_string().starts_with(&format!("{}#", side("F2"))))
        .count();
    assert_eq!(pieces, 2);

    // Saved and reopened with the same tool.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    ok(&loaded, &split);

    // Both curve features are marked for the application.
    let marked = curve_features(&doc);
    assert!(
        marked.contains(&source) && marked.contains(&offset),
        "{marked:?}"
    );
    assert!(!marked.contains(&"F2".to_owned()), "{marked:?}");
}

#[test]
fn a_curve_tool_refuses_what_a_curve_cannot_do() {
    let mut doc = block_and_walls();
    let curve = add(
        &mut doc,
        curve_on_face("F3.b0", &side("F3"), json!([[20, 0, 0], [40, 0, 10]])),
    );
    // A curve has no plane to offset and no direction to sweep along.
    for (extra, expected) in [
        (json!({"offset": 2}), "only a plane can be offset"),
        (
            json!({"direction": [0, 0, 1]}),
            "a direction applies to sketch curves",
        ),
    ] {
        let mut def = json!({"type": "trim_surface", "body": "F3.b0",
                             "tool": {"feature": curve}, "keep": [[5, 0, 5]]});
        for (key, value) in extra.as_object().unwrap() {
            def[key] = value.clone();
        }
        let error = refused(&mut doc, json!({"cmd": "add_feature", "def": def}));
        assert!(error.contains(expected), "{error}");
    }
    // A feature that makes no curve.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "split_face", "body": "F2.b0",
               "faces": [side("F2")], "tool": {"feature": "F2"}}}),
    );
    assert!(error.contains("makes no curve"), "{error}");
    // A curve that does not lie on the surface: a Curve on Face on the
    // block's side above the walls (z 15 to 18; the walls end at z 10) is
    // refused in words by the kernel, for a trim and for a split.
    let away = add(
        &mut doc,
        curve_on_face("F2.b0", &side("F2"), json!([[20, 0, 15], [40, 0, 18]])),
    );
    ok(&doc, &away);
    let trim = add(
        &mut doc,
        json!({"type": "trim_surface", "body": "F3.b0", "tool": {"feature": away},
               "keep": [[5, 0, 5]]}),
    );
    let message = failure(&doc, &trim);
    assert!(message.contains("does not lie on the surface"), "{message}");
    let split = add(
        &mut doc,
        json!({"type": "split_face", "body": "F3.b0", "faces": [side("F3")],
               "tool": {"feature": away}}),
    );
    let message = failure(&doc, &split);
    assert!(message.contains("does not lie on the surface"), "{message}");
}
