// SPDX-License-Identifier: MIT
//! Symmetry Check kept in the document (mitcad#3867, GitHub
//! mitcad/Mitcad#1328), with the mock kernel: its definition with the
//! defaults and `Symmetry<n>` names, the plane from one reference, two
//! faces (either order, coplanar, not parallel, not planar) or two points
//! (either order, coincident), refused tolerances, the `symmetry_check`
//! query's classes, areas, shares and status on the mock kernel's box
//! meshes (one body and two of different areas), a lost body or face and
//! faces no longer parallel said in words and recovered, a failed
//! computation said by the query and the analysis, explicit membership,
//! show, hide, edit, rename, delete, undo, and the analysis saved and read
//! back.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::notice::FeatureError;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// The front face of the block: line c1 between c4 and c2.
const FRONT: &str = "F2:side(c1[c4,c2])";
const TOL: f64 = 1e-6;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query_error(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn analyses(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "analyses"}))
        .as_array()
        .unwrap()
        .clone()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn close(value: &Value, expected: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|actual| (actual - expected).abs() <= TOL)
}

/// The words of an error a person reads.
fn words(error: &Value) -> String {
    FeatureError::from_text(
        error
            .as_str()
            .unwrap_or_else(|| panic!("no error: {error}")),
    )
    .message
}

/// A `size` cube (F2.b0) on a square on XY from the origin.
fn block(size: f64) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": size, "height": size},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": size}, "operation": "new_body"}},
        ]),
    );
    doc
}

fn top() -> Value {
    json!({"body": "F2.b0", "face": format!("F2:end({R})")})
}

fn bottom() -> Value {
    json!({"body": "F2.b0", "face": format!("F2:start({R})")})
}

fn front() -> Value {
    json!({"body": "F2.b0", "face": FRONT})
}

/// The plane through the middle of the 20 mm block square to X, by two
/// points.
fn middle_x() -> Value {
    json!([{"point": [0.0, 10.0, 10.0]}, {"point": [20.0, 10.0, 10.0]}])
}

/// The classes of the faces of a body of an answer.
fn classes(body: &Value) -> Vec<String> {
    let mut found: Vec<String> = body["faces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["class"].as_str().unwrap().to_owned())
        .collect();
    found.sort();
    found
}

#[test]
fn a_symmetry_check_takes_the_defaults_and_symmetry_names() {
    let mut doc = block(20.0);
    let added = command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "symmetry", "bodies": ["F2.b0"], "references": ["yz"]}}),
    );
    assert_eq!(added["name"], "Symmetry1");
    assert_eq!(added["recomputed"], 0, "an analysis changes no geometry");
    assert_eq!(undo_label(&doc), "Add Symmetry1");
    let first = &analyses(&doc)[0];
    assert_eq!(first["type"], "symmetry");
    assert_eq!(first["visible"], true);
    assert_eq!(first["bodies"], json!(["F2.b0"]));
    assert_eq!(first["mode"], "reference");
    assert_eq!(first["references"], json!(["yz"]));
    assert!(first.get("occurrences").is_none(), "{first}");
    assert_eq!(first["tolerance"], 0.01);
    assert_eq!(
        first["plane"],
        json!({"origin": [0.0, 0.0, 0.0], "normal": [1.0, 0.0, 0.0]})
    );
    assert!(first.get("error").is_none(), "{first}");

    // Numbering per type; one shown at a time with the other analyses.
    let added = command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "symmetry", "bodies": ["F2.b0"],
               "mode": "points", "references": middle_x(), "tolerance": 0.05}}),
    );
    assert_eq!(added["name"], "Symmetry2");
    let second = &analyses(&doc)[1];
    assert_eq!(
        second["plane"],
        json!({"origin": [10.0, 10.0, 10.0], "normal": [1.0, 0.0, 0.0]})
    );
    let shown: Vec<bool> = analyses(&doc)
        .iter()
        .map(|a| a["visible"].as_bool().unwrap())
        .collect();
    assert_eq!(shown, [false, true]);
}

#[test]
fn the_plane_comes_from_two_faces_in_either_order() {
    let mut doc = block(20.0);
    let plane_of = |doc: &mut Document<MockKernel>, references: Value| -> Value {
        command(
            doc,
            json!({"cmd": "add_analysis", "name": "Check", "def": {"type": "symmetry",
                   "bodies": ["F2.b0"], "mode": "faces", "references": references}}),
        );
        let plane = analyses(doc)[0]["plane"].clone();
        command(doc, json!({"cmd": "delete_analysis", "name": "Check"}));
        plane
    };
    // The top and the bottom: the plane half way up, whichever comes first
    // and whichever way their normals point.
    let middle = json!({"origin": [10.0, 10.0, 10.0], "normal": [0.0, 0.0, 1.0]});
    assert_eq!(plane_of(&mut doc, json!([top(), bottom()])), middle);
    assert_eq!(plane_of(&mut doc, json!([bottom(), top()])), middle);
    // One face twice (coplanar): their common plane.
    assert_eq!(
        plane_of(&mut doc, json!([top(), top()])),
        json!({"origin": [10.0, 10.0, 20.0], "normal": [0.0, 0.0, 1.0]})
    );
    // The query gives the same plane, the classes of the box about it.
    let answer = query(
        &doc,
        json!({"query": "symmetry_check", "bodies": ["F2.b0"], "mode": "faces",
               "references": [bottom(), top()], "triangles": false}),
    );
    assert_eq!(answer["plane"], middle);
    assert_eq!(answer["symmetric"], true, "{answer}");

    // Faces that are not parallel, or not planar, give no plane.
    doc.kernel().surfaces.borrow_mut().insert(
        FRONT.to_owned(),
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 0.0],
            normal: [0.0, -1.0, 0.0],
        },
    );
    let add = |references: Value| {
        json!({"cmd": "add_analysis", "def": {"type": "symmetry", "bodies": ["F2.b0"],
               "mode": "faces", "references": references}})
    };
    let error = refused(&mut doc, add(json!([top(), front()])));
    assert!(error.contains("not parallel"), "{error}");
    doc.kernel().surfaces.borrow_mut().insert(
        FRONT.to_owned(),
        SurfaceGeometry::Cylinder {
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 5.0,
        },
    );
    let error = refused(&mut doc, add(json!([top(), front()])));
    assert!(error.contains("the second face"), "{error}");
    // A plane is no face.
    let error = refused(&mut doc, add(json!(["xy", top()])));
    assert!(error.contains("not a planar face"), "{error}");
    let error = refused(&mut doc, add(json!([top()])));
    assert!(error.contains("two planar faces"), "{error}");
    assert!(analyses(&doc).is_empty());
}

#[test]
fn the_plane_comes_from_two_points_in_either_order() {
    let mut doc = block(20.0);
    let answer = |references: Value| {
        query(
            &doc,
            json!({"query": "symmetry_check", "bodies": ["F2.b0"], "mode": "points",
                   "references": references, "triangles": false}),
        )
    };
    let forward = answer(middle_x());
    let backward = answer(json!([{"point": [20, 10, 10]}, {"point": [0, 10, 10]}]));
    assert_eq!(
        forward["plane"],
        json!({"origin": [10.0, 10.0, 10.0], "normal": [1.0, 0.0, 0.0]})
    );
    assert_eq!(forward, backward);
    assert_eq!(forward["symmetric"], true);
    // The same plane by a fixed plane.
    let by_plane = query(
        &doc,
        json!({"query": "symmetry_check", "bodies": ["F2.b0"],
               "references": [{"origin": [10, 0, 0], "normal": [-1, 0, 0]}], "triangles": false}),
    );
    assert_eq!(by_plane["plane"]["normal"], json!([1.0, 0.0, 0.0]));
    assert_eq!(by_plane["symmetric"], true);

    // Points at one place give no plane, in words.
    let same = answer(json!([{"point": [5, 5, 5]}, {"point": [5, 5, 5]}]));
    assert!(words(&same["error"]).contains("same place"), "{same}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "symmetry", "bodies": ["F2.b0"],
               "mode": "points", "references": [{"point": [5, 5, 5]}, {"point": [5, 5, 5]}]}}),
    );
    assert!(error.contains("same place"), "{error}");
    // A face is no point.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "symmetry", "bodies": ["F2.b0"],
               "mode": "points", "references": [top(), {"point": [5, 5, 5]}]}}),
    );
    assert!(error.contains("not a vertex"), "{error}");
}

#[test]
fn refused_inputs_are_said_in_words() {
    let mut doc = block(20.0);
    let add = |def: Value| json!({"cmd": "add_analysis", "def": def});
    for (def, says) in [
        (
            json!({"type": "symmetry", "bodies": [], "references": ["yz"]}),
            "needs a solid body",
        ),
        (
            json!({"type": "symmetry", "bodies": ["F2.b0", "F2.b0"], "references": ["yz"]}),
            "more than once",
        ),
        (
            json!({"type": "symmetry", "bodies": ["F2.b0"], "references": []}),
            "one plane or planar face",
        ),
        (
            json!({"type": "symmetry", "bodies": ["F2.b0"], "references": ["yz"], "tolerance": 0}),
            "tolerance",
        ),
        (
            json!({"type": "symmetry", "bodies": ["F2.b0"], "references": ["yz"], "tolerance": -0.01}),
            "tolerance",
        ),
        (
            json!({"type": "symmetry", "bodies": ["F2.b0"], "references": ["yz"], "tolerance": 0.00001}),
            "at least",
        ),
        (
            json!({"type": "symmetry", "bodies": ["F9.b0"], "references": ["yz"]}),
            "F9.b0",
        ),
        (
            json!({"type": "symmetry", "bodies": ["F2.b0"], "references": ["yz"], "pull": "x"}),
            "pull",
        ),
    ] {
        let error = refused(&mut doc, add(def.clone()));
        assert!(error.contains(says), "{def}: {error}");
    }
    assert!(analyses(&doc).is_empty());
    // The query refuses tolerances the same way.
    let error = query_error(
        &doc,
        json!({"query": "symmetry_check", "references": ["yz"], "tolerance": 0}),
    );
    assert!(error.contains("tolerance"), "{error}");
    let error = query_error(
        &doc,
        json!({"query": "symmetry_check", "references": ["yz"], "deviation": 0}),
    );
    assert!(error.contains("deviation"), "{error}");
}

#[test]
fn the_query_classes_the_box_and_sums_the_areas() {
    let doc = block(20.0);
    // About its middle: every face symmetric.
    let middle = query(
        &doc,
        json!({"query": "symmetry_check", "bodies": ["F2.b0"], "mode": "points",
               "references": middle_x()}),
    );
    assert_eq!(middle["tolerance"], 0.01);
    assert_eq!(middle["symmetric"], true);
    assert!(close(&middle["area"], 2400.0), "{middle}");
    assert!(close(&middle["symmetric_area"], 2400.0), "{middle}");
    assert!(close(&middle["symmetric_share"], 1.0), "{middle}");
    let body = &middle["bodies"][0];
    assert_eq!(body["body"], "F2.b0");
    assert!(body["name"].is_string());
    assert_eq!(body["symmetric"], true);
    assert_eq!(classes(body), vec!["symmetric"; 6]);
    for face in body["faces"].as_array().unwrap() {
        assert!(close(&face["area"], 400.0), "{face}");
        assert!(face["face"].is_string(), "{face}");
    }
    assert_eq!(body["triangles"]["symmetric"].as_array().unwrap().len(), 12);

    // About its face x = 0: that face symmetric, x = 20 unique, the sides
    // asymmetric; whole faces' areas, adding up to the body's.
    let outer = query(
        &doc,
        json!({"query": "symmetry_check", "bodies": ["F2.b0"], "references": ["yz"]}),
    );
    assert_eq!(outer["symmetric"], false);
    let body = &outer["bodies"][0];
    assert_eq!(body["symmetric"], false);
    assert_eq!(
        classes(body),
        [
            "asymmetric",
            "asymmetric",
            "asymmetric",
            "asymmetric",
            "symmetric",
            "unique"
        ]
    );
    assert!(close(&body["symmetric_area"], 400.0), "{body}");
    assert!(close(&body["asymmetric_area"], 1600.0), "{body}");
    assert!(close(&body["unique_area"], 400.0), "{body}");
    assert!(close(&body["asymmetric_share"], 2.0 / 3.0), "{body}");
    let sum = ["symmetric", "asymmetric", "unique"]
        .iter()
        .map(|c| body[format!("{c}_area")].as_f64().unwrap())
        .sum::<f64>();
    assert!(close(&json!(sum), body["area"].as_f64().unwrap()));
    let count = |class: &str| body["triangles"][class].as_array().unwrap().len();
    assert_eq!(
        (count("symmetric"), count("asymmetric"), count("unique")),
        (2, 8, 2)
    );

    // The mirror images exactly the tolerance off match; a little more do
    // not.
    let at = |x: f64| {
        query(
            &doc,
            json!({"query": "symmetry_check", "bodies": ["F2.b0"], "triangles": false,
                   "references": [{"origin": [x, 0, 0], "normal": [1, 0, 0]}]}),
        )
    };
    assert_eq!(at(10.0025)["symmetric"], true);
    assert_eq!(at(10.005)["symmetric"], true);
    assert_eq!(at(10.01)["symmetric"], false);
    // Without triangles; with every body at the marker.
    let all = query(
        &doc,
        json!({"query": "symmetry_check", "references": ["yz"], "triangles": false}),
    );
    assert!(all["bodies"][0].get("triangles").is_none(), "{all}");
    assert_eq!(all["bodies"][0]["body"], "F2.b0");
}

#[test]
fn several_bodies_are_checked_each_against_its_own_faces() {
    let mut doc = block(20.0);
    // A 10 mm cube beside it (F4.b0), from z = 0 to 10.
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [40, 0], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    // About z = 10: the block symmetric, the cube's top in the plane, its
    // bottom's image 10 mm above it, its sides half matching.
    let answer = query(
        &doc,
        json!({"query": "symmetry_check", "bodies": ["F2.b0", "F4.b0"], "mode": "points",
               "references": [{"point": [0, 0, 0]}, {"point": [0, 0, 20]}], "triangles": false}),
    );
    let (block, cube) = (&answer["bodies"][0], &answer["bodies"][1]);
    assert_eq!(block["symmetric"], true);
    assert_eq!(cube["symmetric"], false);
    assert_eq!(
        classes(cube),
        [
            "asymmetric",
            "asymmetric",
            "asymmetric",
            "asymmetric",
            "symmetric",
            "unique"
        ]
    );
    // The totals weigh each body by its area: 2400 + 600.
    assert_eq!(answer["symmetric"], false);
    assert!(close(&answer["area"], 3000.0), "{answer}");
    assert!(close(&answer["symmetric_area"], 2500.0), "{answer}");
    assert!(close(&answer["asymmetric_area"], 400.0), "{answer}");
    assert!(close(&answer["unique_area"], 100.0), "{answer}");
    assert!(
        close(&answer["symmetric_share"], 2500.0 / 3000.0),
        "{answer}"
    );
    assert!(close(&answer["unique_share"], 100.0 / 3000.0), "{answer}");

    // Kept, the check keeps its bodies: a body made later is not added.
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "symmetry", "bodies": ["F2.b0"], "references": ["yz"]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F2.b0", "visible": false}),
    );
    assert_eq!(analyses(&doc)[0]["bodies"], json!(["F2.b0"]));
}

#[test]
fn a_lost_body_or_face_is_said_in_words_and_recovers() {
    let mut doc = block(20.0);
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "symmetry", "bodies": ["F2.b0"],
               "mode": "faces", "references": [top(), bottom()]}}),
    );
    assert!(analyses(&doc)[0].get("error").is_none());

    // Rolled back before the block: red with why, no plane.
    command(&mut doc, json!({"cmd": "set_marker", "position": 1}));
    let rolled = &analyses(&doc)[0];
    assert!(rolled.get("plane").is_none(), "{rolled}");
    assert!(
        words(&rolled["error"]).contains("does not exist at the timeline marker"),
        "{rolled}"
    );
    let answer = query(
        &doc,
        json!({"query": "symmetry_check", "bodies": ["F2.b0"], "references": ["yz"]}),
    );
    assert!(
        answer["error"].as_str().unwrap().contains("F2.b0"),
        "{answer}"
    );
    command(&mut doc, json!({"cmd": "set_marker", "position": 2}));
    assert!(analyses(&doc)[0].get("error").is_none());

    // A shell takes the top away: the first face is lost.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "shell", "body": "F2.b0",
               "faces": [format!("F2:end({R})")], "inside": 2}}),
    );
    let lost = &analyses(&doc)[0];
    assert!(lost.get("plane").is_none(), "{lost}");
    assert!(
        words(&lost["error"]).starts_with("the first face: "),
        "{lost}"
    );
    // The definition stays as it was; undone, it is found again.
    assert_eq!(lost["references"], json!([top(), bottom()]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(analyses(&doc)[0].get("error").is_none());

    // The faces' geometry no longer parallel: red; parallel again: back.
    doc.kernel().surfaces.borrow_mut().insert(
        format!("F2:end({R})"),
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 20.0],
            normal: [0.0, 0.6, 0.8],
        },
    );
    let tilted = &analyses(&doc)[0];
    assert!(words(&tilted["error"]).contains("not parallel"), "{tilted}");
    doc.kernel().surfaces.borrow_mut().clear();
    assert!(analyses(&doc)[0].get("error").is_none());

    // Edited to faces that are not parallel: refused, the analysis kept.
    doc.kernel().surfaces.borrow_mut().insert(
        FRONT.to_owned(),
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 0.0],
            normal: [0.0, -1.0, 0.0],
        },
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_analysis", "name": "Symmetry1", "def": {"type": "symmetry",
               "bodies": ["F2.b0"], "mode": "faces", "references": [top(), front()]}}),
    );
    assert!(error.contains("not parallel"), "{error}");
    assert_eq!(analyses(&doc)[0]["references"], json!([top(), bottom()]));
}

#[test]
fn a_failed_computation_is_said_by_the_query_and_the_analysis() {
    let mut doc = block(20.0);
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "symmetry", "bodies": ["F2.b0"], "references": ["yz"]}}),
    );
    doc.kernel().fail_text.borrow_mut().insert(
        "symmetry_faces",
        "the check could not establish whether a face's mirror image lies within the tolerance of the body"
            .to_owned(),
    );
    let answer = query(
        &doc,
        json!({"query": "symmetry_check", "bodies": ["F2.b0"], "references": ["yz"]}),
    );
    assert!(
        answer["error"]
            .as_str()
            .unwrap()
            .contains("could not establish"),
        "{answer}"
    );
    assert!(
        answer.get("bodies").is_none(),
        "no result as current: {answer}"
    );
    // The kept analysis is red with the same reason, its plane still found.
    let kept = &analyses(&doc)[0];
    assert!(
        kept["error"]
            .as_str()
            .unwrap()
            .contains("could not establish"),
        "{kept}"
    );
    assert!(kept["plane"].is_object(), "{kept}");

    // A larger tolerance, once the kernel manages: computed, no longer red.
    doc.kernel().fail_text.borrow_mut().clear();
    command(
        &mut doc,
        json!({"cmd": "edit_analysis", "name": "Symmetry1", "def": {"type": "symmetry",
               "bodies": ["F2.b0"], "references": ["yz"], "tolerance": 0.02}}),
    );
    let answer = query(
        &doc,
        json!({"query": "symmetry_check", "bodies": ["F2.b0"], "references": ["yz"], "tolerance": 0.02}),
    );
    assert!(answer.get("error").is_none(), "{answer}");
    assert!(analyses(&doc)[0].get("error").is_none());
}

#[test]
fn symmetry_checks_are_shown_hidden_renamed_deleted_and_undone() {
    let mut doc = block(20.0);
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "symmetry", "bodies": ["F2.b0"], "references": ["yz"]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_analysis_visible", "name": "Symmetry1", "visible": false}),
    );
    assert_eq!(undo_label(&doc), "Hide Symmetry1");
    assert_eq!(analyses(&doc)[0]["visible"], false);
    command(
        &mut doc,
        json!({"cmd": "edit_analysis", "name": "Symmetry1", "def": {"type": "symmetry",
               "bodies": ["F2.b0"], "mode": "points", "references": middle_x()}, "visible": true}),
    );
    assert_eq!(undo_label(&doc), "Edit Symmetry1");
    assert_eq!(analyses(&doc)[0]["mode"], "points");
    assert_eq!(analyses(&doc)[0]["visible"], true);
    command(
        &mut doc,
        json!({"cmd": "rename_analysis", "name": "Symmetry1", "new_name": "Mid plane"}),
    );
    command(
        &mut doc,
        json!({"cmd": "delete_analysis", "name": "Mid plane"}),
    );
    assert!(analyses(&doc).is_empty());
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(analyses(&doc)[0]["name"], "Symmetry1");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(analyses(&doc)[0]["mode"], "reference");
}

#[test]
fn symmetry_checks_are_saved_and_read_back() {
    let mut doc = block(20.0);
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "symmetry", "bodies": ["F2.b0"],
               "mode": "faces", "references": [top(), bottom()], "tolerance": 0.02}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "name": "Points", "def": {"type": "symmetry",
               "bodies": ["F2.b0"], "mode": "points", "references": middle_x(),
               "occurrences": [null, null]}}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["analyses"],
        json!([
            {"name": "Symmetry1", "visible": false, "type": "symmetry", "bodies": ["F2.b0"],
             "mode": "faces", "references": [top(), bottom()], "tolerance": 0.02},
            {"name": "Points", "type": "symmetry", "bodies": ["F2.b0"], "mode": "points",
             "references": middle_x(), "tolerance": 0.01}
        ])
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(analyses(&loaded), analyses(&doc));
    assert_eq!(
        analyses(&loaded)[0]["plane"],
        json!({"origin": [10.0, 10.0, 10.0], "normal": [0.0, 0.0, 1.0]})
    );
    let unknown = saved.replace("\"tolerance\": 0.02", "\"tolerence\": 0.02");
    assert_ne!(unknown, saved);
    let Err(error) = Document::from_json(&unknown, MockKernel::default()) else {
        panic!("an unknown field was read");
    };
    assert!(error.to_string().contains("analyses[0]"), "{error}");
}
