// SPDX-License-Identifier: MIT
//! Reference Geometry curves kept through Detach from Source (mitcad#3475,
//! the rest of mitcad#3441), with the mock kernel:
//!
//! - A detached Reference Geometry body keeps its curves' own names beside
//!   its faces' (`DetachedFaces::curves`), so a sweep along a curve of it
//!   and a linked projection of the curve still find it after Detach, while
//!   the source changes, through undo and redo, and after saving and
//!   reopening; Link to Source reads the source again.
//! - A body of curves only keeps them too.
//! - A file written before keeps working: without the names, the detached
//!   body still builds (its curves without names); names that do not match
//!   the kept shape's curves fail the reference in words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::features::reference_geometry::curve_edge;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::{Curve3, Kernel};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn uid_of(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// A 10 x 10 x 5 block: its extrude, body and top face.
fn block(doc: &mut Document<MockKernel>) -> (FeatureUid, BodyUid, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (uid, BodyUid::new(uid, 0), format!("{uid}:end({region})"))
}

/// An edge of the body's top face, by its two faces.
fn top_edge(doc: &Document<MockKernel>, body: BodyUid) -> EdgeName {
    let shape = doc.body_shape(body).unwrap();
    let (a, b) = shape
        .edges
        .iter()
        .find(|(a, b)| a.to_string().contains(":end(") || b.to_string().contains(":end("))
        .expect("an edge of the top face")
        .clone();
    EdgeName::new(a, b)
}

fn distance_of(doc: &Document<MockKernel>, extrude: FeatureUid) -> String {
    let def = query(doc, json!({"query": "feature", "uid": extrude.to_string()}));
    def["def"]["extent"]["distance"]
        .as_str()
        .or_else(|| def["def"]["distance"].as_str())
        .unwrap_or_else(|| panic!("no distance parameter: {def}"))
        .to_owned()
}

/// The points of a sketch's entities, sorted.
fn points(doc: &Document<MockKernel>, sketch: FeatureUid) -> Vec<[f64; 2]> {
    let s = query(doc, json!({"query": "sketch", "uid": sketch.to_string()}));
    let mut at: Vec<[f64; 2]> = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "point")
        .map(|e| [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()])
        .collect();
    at.sort_by(|a, b| a.partial_cmp(b).unwrap());
    at
}

/// The curve's line, which the mock kernel gives for its name.
fn give_line(kernel: &MockKernel, curve: &EdgeName) {
    kernel.named_curves.borrow_mut().insert(
        curve.to_string(),
        Curve3::Line {
            start: [0.0, 0.0, 5.0],
            end: [10.0, 0.0, 5.0],
        },
    );
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert!(
        doc.status(uid).is_some_and(|s| s.is_ok()),
        "{uid}: {:?}",
        doc.status(uid)
    );
}

fn source_link(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let timeline = query(doc, json!({"query": "timeline"}));
    timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(uid.to_string()))
        .map(|f| f["source_link"].clone())
        .unwrap_or(Value::Null)
}

fn curve_count(doc: &Document<MockKernel>, body: BodyUid, curve: &EdgeName) -> usize {
    doc.kernel()
        .count_edges(doc.body_shape(body).unwrap(), curve)
}

fn sweeps(doc: &Document<MockKernel>, sweep: FeatureUid) -> usize {
    doc.bodies()
        .iter()
        .filter(|b| b.uid.feature == sweep)
        .count()
}

/// What [`design`] made: the block's extrude, the reference, its body, the
/// curve's name, the sweep, the sketch and the projected points.
struct Picks {
    block: FeatureUid,
    reference: FeatureUid,
    body: BodyUid,
    curve: EdgeName,
    sweep: FeatureUid,
    sketch: FeatureUid,
    projected: Vec<[f64; 2]>,
}

/// The block, a Reference Geometry of its top face (with `faces`) and one
/// edge, a sweep along the curve and a linked projection of it.
fn design(faces: bool) -> (Document<MockKernel>, Picks) {
    let mut doc = Document::new(MockKernel::default());
    let (block_uid, block_body, top) = block(&mut doc);
    let edge = top_edge(&doc, block_body);
    let source = if faces {
        json!({"body": block_body, "faces": [top], "edges": [edge.to_string()]})
    } else {
        json!({"body": block_body, "edges": [edge.to_string()]})
    };
    let reference = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "reference_faces", "sources": [source]}}),
    ));
    ok(&doc, reference);
    let body = BodyUid::new(reference, 0);
    let curve = curve_edge(reference, 0, &edge);
    assert_eq!(curve_count(&doc, body, &curve), 1);
    give_line(doc.kernel(), &curve);

    let profile = doc.add_sketch(SketchPlane::Yz).unwrap().uid;
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": profile, "center": [0, 0], "diameter": 2}),
    );
    let sweep = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sweep",
               "profiles": [{"sketch": profile, "region": "r{c1}"}],
               "path": {"body": body, "edges": [curve.to_string()]},
               "operation": "new_body"}}),
    ));
    ok(&doc, sweep);
    assert_eq!(sweeps(&doc, sweep), 1);

    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": curve.to_string(),
               "body": body, "linked": true}),
    );
    ok(&doc, sketch);
    let projected = points(&doc, sketch);
    assert!(projected.contains(&[0.0, 0.0]), "{projected:?}");
    assert!(projected.contains(&[10.0, 0.0]), "{projected:?}");
    (
        doc,
        Picks {
            block: block_uid,
            reference,
            body,
            curve,
            sweep,
            sketch,
            projected,
        },
    )
}

/// The sweep along the curve and the projection of it both stand.
fn follows(doc: &Document<MockKernel>, d: &Picks) {
    ok(doc, d.reference);
    assert_eq!(curve_count(doc, d.body, &d.curve), 1);
    ok(doc, d.sweep);
    assert_eq!(sweeps(doc, d.sweep), 1);
    ok(doc, d.sketch);
    assert_eq!(points(doc, d.sketch), d.projected);
    let s = query(doc, json!({"query": "sketch", "uid": d.sketch.to_string()}));
    assert_eq!(
        s["projections"][0]["source"],
        json!(d.curve.to_string()),
        "{s}"
    );
}

#[test]
fn a_detached_reference_geometry_keeps_its_curves_names_for_a_sweep_and_a_projection() {
    let (mut doc, d) = design(true);
    follows(&doc, &d);
    let faces = doc.body_shape(d.body).unwrap().faces.clone();

    // Detached: the curve's own name is kept beside the faces' names, and
    // the body comes back with both.
    let answer = command(
        &mut doc,
        json!({"cmd": "detach_reference", "feature": d.reference}),
    );
    assert_eq!(answer["linked"], json!(false));
    assert_eq!(source_link(&doc, d.reference), json!("detached"));
    let def = query(
        &doc,
        json!({"query": "feature", "uid": d.reference.to_string()}),
    );
    let own = d.curve.faces()[0].to_string();
    assert_eq!(def["def"]["detached"]["curves"], json!([own]), "{def}");
    let kept = doc.body_shape(d.body).unwrap().clone();
    assert!(kept.history.starts_with("import("), "{}", kept.history);
    assert_eq!(kept.faces, faces);
    follows(&doc, &d);

    // The source made higher: the kept body stays, and so do the sweep and
    // the projection.
    let distance = distance_of(&doc, d.block);
    doc.set_parameter(&distance, 8.0).unwrap();
    assert_eq!(doc.body_shape(d.body).unwrap(), &kept);
    follows(&doc, &d);

    // Undo and redo the edit and the detach.
    doc.undo();
    follows(&doc, &d);
    assert_eq!(doc.undo().as_deref(), Some("Detach ReferenceFaces1"));
    assert_eq!(source_link(&doc, d.reference), json!("linked"));
    follows(&doc, &d);
    assert_eq!(doc.redo().as_deref(), Some("Detach ReferenceFaces1"));
    assert_eq!(source_link(&doc, d.reference), json!("detached"));
    follows(&doc, &d);
    doc.redo();
    assert_eq!(doc.body_shape(d.body).unwrap(), &kept);
    follows(&doc, &d);

    // Saved and reopened: still detached, the curve named as it was.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    give_line(loaded.kernel(), &d.curve);
    loaded.recompute();
    assert_eq!(source_link(&loaded, d.reference), json!("detached"));
    follows(&loaded, &d);
    assert_eq!(loaded.to_json(), saved);

    // Linked again: it reads the higher source, the curve keeps its name.
    command(
        &mut loaded,
        json!({"cmd": "link_reference", "feature": d.reference}),
    );
    assert_eq!(source_link(&loaded, d.reference), json!("linked"));
    assert_ne!(loaded.body_shape(d.body).unwrap(), &kept);
    follows(&loaded, &d);
}

#[test]
fn a_detached_body_of_curves_only_keeps_its_curves_names() {
    let (mut doc, d) = design(false);
    // A mesh file holds no curves: the body alone is refused in words, and
    // the whole design is written without it, the block and the sweep.
    let alone = json!({"cmd": "export", "path": "curves.obj", "bodies": [d.body]});
    let refused = doc.command(&alone.to_string()).unwrap_err().to_string();
    assert!(refused.contains("holds only curves"), "{refused}");
    command(&mut doc, json!({"cmd": "export", "path": "design.obj"}));
    let written = doc.kernel().written.borrow().last().cloned().unwrap();
    assert_eq!(written.2.len(), 2, "{written:?}");

    command(
        &mut doc,
        json!({"cmd": "detach_reference", "feature": d.reference}),
    );
    let def = query(
        &doc,
        json!({"query": "feature", "uid": d.reference.to_string()}),
    );
    assert_eq!(def["def"]["detached"]["faces"], json!([]), "{def}");
    assert_eq!(
        def["def"]["detached"]["curves"],
        json!([d.curve.faces()[0].to_string()]),
        "{def}"
    );
    follows(&doc, &d);

    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    give_line(loaded.kernel(), &d.curve);
    loaded.recompute();
    follows(&loaded, &d);
    assert_eq!(
        loaded
            .kernel()
            .free_curve_count(loaded.body_shape(d.body).unwrap())
            .unwrap(),
        1
    );
}

/// The saved design with the detached reference's kept curve names
/// replaced by `curves` (absent for none).
fn with_curves(saved: &str, curves: Option<Value>) -> String {
    let mut file: Value = serde_json::from_str(saved).unwrap();
    let mut found = false;
    replace_curves(&mut file, curves.as_ref(), &mut found);
    assert!(found, "no detached reference in {saved}");
    file.to_string()
}

/// [`with_curves`] in `value` and everything in it.
fn replace_curves(value: &mut Value, curves: Option<&Value>, found: &mut bool) {
    match value {
        Value::Object(map) => {
            if let Some(Value::Object(detached)) = map.get_mut("detached")
                && detached.contains_key("brep")
            {
                match curves {
                    Some(curves) => {
                        detached.insert("curves".to_owned(), curves.clone());
                    }
                    None => {
                        detached.remove("curves");
                    }
                }
                *found = true;
            }
            for child in map.values_mut() {
                replace_curves(child, curves, found);
            }
        }
        Value::Array(items) => {
            for child in items {
                replace_curves(child, curves, found);
            }
        }
        _ => {}
    }
}

#[test]
fn a_file_without_the_curves_names_still_builds_and_wrong_names_are_refused() {
    let (mut doc, d) = design(true);
    command(
        &mut doc,
        json!({"cmd": "detach_reference", "feature": d.reference}),
    );
    let saved = doc.to_json();

    // Written before mitcad#3475: the detached body builds, its curve
    // there but without its name, which nothing finds on it any more.
    let old = with_curves(&saved, None);
    let mut loaded = Document::from_json(&old, MockKernel::default()).unwrap();
    loaded.recompute();
    ok(&loaded, d.reference);
    let shape = loaded.body_shape(d.body).unwrap();
    assert_eq!(loaded.kernel().count_edges(shape, &d.curve), 0);
    assert_eq!(loaded.kernel().free_curve_count(shape).unwrap(), 1);
    assert_eq!(loaded.kernel().free_curve_names(shape).unwrap(), vec![None]);

    // Two names for one curve: the reference fails, saying so in words.
    let own = d.curve.faces()[0].to_string();
    let wrong = with_curves(&saved, Some(json!([own, null])));
    let mut loaded = Document::from_json(&wrong, MockKernel::default()).unwrap();
    loaded.recompute();
    let status = format!("{:?}", loaded.status(d.reference));
    assert!(
        status.contains("does not match its curve names"),
        "{status}"
    );
}
