// SPDX-License-Identifier: MIT
//! Surface Type Analysis kept in the document (mitcad#5960), with the mock
//! kernel: its definition with `SurfaceType<n>` names, one shown at a time
//! with the other analyses, refused fields, a lost face said in words,
//! saved and read back, and the `surface_type_analysis` query on two
//! blocks whose faces the mock kernel takes for every type: the first's
//! sides a cylinder, a cone, a sphere and a torus, its ends a free-form
//! spline and a surface of revolution; the second's faces planes but one
//! side, a spline lying on a cylinder. Each class' faces, spline faces,
//! area, share and triangles per body and in total; a face picked alone.
//! The real kernel's types are the geometry test's
//! (`geometry/tests/test_surface_type.cpp`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const TOL: f64 = 1e-9;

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

fn close(value: &Value, expected: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|actual| (actual - expected).abs() <= TOL)
}

/// Two 40 x 30 x 20 blocks (F2.b0 and F4.b0) on rectangles on XY, 100 mm
/// apart: their faces all planes.
fn blocks() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [100, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc
}

/// A block's faces, in the order the kernel lists them.
fn faces(doc: &Document<MockKernel>, feature: u64) -> Vec<String> {
    doc.body_shape(BodyUid::new(FeatureUid(feature), 0))
        .expect("the block")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The name of a block's face that starts with `prefix`.
fn face_named(doc: &Document<MockKernel>, feature: u64, prefix: &str) -> String {
    faces(doc, feature)
        .into_iter()
        .find(|f| f.starts_with(prefix))
        .unwrap_or_else(|| panic!("no face {prefix}…"))
}

/// A block's two end faces (those that are not sides).
fn ends(doc: &Document<MockKernel>, feature: u64) -> Vec<String> {
    let side = format!("F{feature}:side");
    faces(doc, feature)
        .into_iter()
        .filter(|f| !f.starts_with(&side))
        .collect()
}

fn axis_z() -> [f64; 3] {
    [0.0, 0.0, 1.0]
}

/// The blocks with the first one's sides taken for a cylinder, a cone, a
/// sphere and a torus and its ends for a free-form spline and a surface
/// of revolution, and the second's side c1 for a spline on a cylinder;
/// every face of the first 10 mm² more than the one before it (10 to 60),
/// every face of the second 5 mm². Returns the first block's cylinder face
/// and the second's spline face.
fn typed_blocks() -> (Document<MockKernel>, String, String) {
    let doc = blocks();
    let kernel = doc.kernel();
    let cylinder = face_named(&doc, 2, "F2:side(c1");
    let surfaces = [
        (
            cylinder.clone(),
            SurfaceGeometry::Cylinder {
                origin: [0.0; 3],
                axis: axis_z(),
                radius: 5.0,
            },
        ),
        (
            face_named(&doc, 2, "F2:side(c2"),
            SurfaceGeometry::Cone {
                origin: [0.0; 3],
                axis: axis_z(),
                radius: 5.0,
                half_angle: 0.2,
            },
        ),
        (
            face_named(&doc, 2, "F2:side(c3"),
            SurfaceGeometry::Sphere {
                center: [0.0; 3],
                radius: 5.0,
            },
        ),
        (
            face_named(&doc, 2, "F2:side(c4"),
            SurfaceGeometry::Torus {
                center: [0.0; 3],
                axis: axis_z(),
                major_radius: 10.0,
                minor_radius: 2.0,
            },
        ),
    ];
    for (name, surface) in surfaces {
        kernel.surfaces.borrow_mut().insert(name, surface);
    }
    let first_ends = ends(&doc, 2);
    assert_eq!(first_ends.len(), 2, "{first_ends:?}");
    for (name, kind) in first_ends.iter().zip(["bspline", "revolution"]) {
        kernel.surfaces.borrow_mut().insert(
            name.clone(),
            SurfaceGeometry::Other {
                kind: kind.to_owned(),
            },
        );
    }
    let on_cylinder = face_named(&doc, 4, "F4:side(c1");
    kernel.surfaces.borrow_mut().insert(
        on_cylinder.clone(),
        SurfaceGeometry::Cylinder {
            origin: [100.0, 0.0, 0.0],
            axis: axis_z(),
            radius: 20.0,
        },
    );
    kernel.spline_faces.borrow_mut().insert(on_cylinder.clone());
    for (i, name) in faces(&doc, 2).into_iter().enumerate() {
        kernel
            .face_areas
            .borrow_mut()
            .insert(name, 10.0 * (i + 1) as f64);
    }
    for name in faces(&doc, 4) {
        kernel.face_areas.borrow_mut().insert(name, 5.0);
    }
    (doc, cylinder, on_cylinder)
}

/// The class entry named `class` of an answer (a body's or the total's).
fn class<'a>(entry: &'a Value, class: &str) -> &'a Value {
    entry["classes"]
        .as_array()
        .expect("classes")
        .iter()
        .find(|c| c["class"] == class)
        .unwrap_or_else(|| panic!("no class {class} in {entry}"))
}

/// The area the first block's face gets (`typed_blocks`).
fn area_of(doc: &Document<MockKernel>, name: &str) -> f64 {
    let i = faces(doc, 2).iter().position(|f| f == name).unwrap();
    10.0 * (i + 1) as f64
}

fn face_ref(body: &str, name: &str) -> Value {
    json!({"body": body, "face": name})
}

#[test]
fn a_surface_type_analysis_is_kept_with_its_names() {
    let (mut doc, cylinder, _) = typed_blocks();
    let added = command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "surface_type", "bodies": ["F2.b0"]}}),
    );
    assert_eq!(added["name"], "SurfaceType1");
    assert_eq!(added["recomputed"], 0, "an analysis changes no geometry");
    let first = &analyses(&doc)[0];
    assert_eq!(first["type"], "surface_type");
    assert_eq!(first["visible"], true);
    assert_eq!(first["bodies"], json!(["F2.b0"]));
    assert!(first.get("faces").is_none(), "{first}");
    assert!(first.get("error").is_none(), "{first}");

    // A face of a body; one shown at a time.
    let added = command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "surface_type",
               "faces": [face_ref("F2.b0", &cylinder)]}}),
    );
    assert_eq!(added["name"], "SurfaceType2");
    let all = analyses(&doc);
    assert_eq!(all[1]["faces"], json!([face_ref("F2.b0", &cylinder)]));
    assert_eq!(all[1]["bodies"], json!([]));
    assert_eq!(
        all.iter().map(|a| a["visible"].clone()).collect::<Vec<_>>(),
        [false, true]
    );
    command(
        &mut doc,
        json!({"cmd": "edit_analysis", "name": "SurfaceType1", "def": {"type": "surface_type",
               "bodies": ["F2.b0", "F4.b0"]}, "visible": true}),
    );
    assert_eq!(analyses(&doc)[0]["bodies"], json!(["F2.b0", "F4.b0"]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(analyses(&doc)[0]["bodies"], json!(["F2.b0"]));
}

#[test]
fn a_surface_type_analysis_refuses_what_it_cannot_keep() {
    let (mut doc, cylinder, _) = typed_blocks();
    let add = |def: Value| json!({"cmd": "add_analysis", "def": def});
    let error = refused(&mut doc, add(json!({"type": "surface_type"})));
    assert!(error.contains("needs a body or a face"), "{error}");
    let error = refused(
        &mut doc,
        add(json!({"type": "surface_type", "faces": ["xy"]})),
    );
    assert!(error.contains("faces of bodies only"), "{error}");
    let error = refused(
        &mut doc,
        add(json!({"type": "surface_type", "bodies": ["F9.b0"]})),
    );
    assert!(error.contains("does not exist"), "{error}");
    let error = refused(
        &mut doc,
        add(json!({"type": "surface_type", "faces": [face_ref("F2.b0", "F2:side(c9[c8,c7])")]})),
    );
    assert!(error.contains("has no face"), "{error}");
    let error = refused(
        &mut doc,
        add(json!({"type": "surface_type", "bodies": ["F2.b0"], "limit": 2})),
    );
    assert!(error.contains("limit"), "{error}");
    assert!(analyses(&doc).is_empty());

    // A face kept and then lost (the analysis stays, saying why).
    command(
        &mut doc,
        add(json!({"type": "surface_type", "faces": [face_ref("F2.b0", &cylinder)]})),
    );
    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F2"}));
    let lost = &analyses(&doc)[0];
    assert!(
        lost["error"].as_str().is_some_and(|e| e.contains("F2.b0")),
        "{lost}"
    );
    let answer = query(
        &doc,
        json!({"query": "surface_type_analysis", "faces": [face_ref("F2.b0", &cylinder)]}),
    );
    assert!(answer["error"].is_string(), "{answer}");
}

#[test]
fn surface_type_analyses_are_saved_and_read_back() {
    let (mut doc, cylinder, _) = typed_blocks();
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "surface_type", "bodies": ["F2.b0"]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "surface_type",
               "faces": [face_ref("F2.b0", &cylinder)]}}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["analyses"],
        json!([
            {"name": "SurfaceType1", "visible": false, "type": "surface_type", "bodies": ["F2.b0"]},
            {"name": "SurfaceType2", "type": "surface_type", "bodies": [],
             "faces": [face_ref("F2.b0", &cylinder)]}
        ])
    );
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
}

#[test]
fn the_query_classes_every_face_by_its_surface() {
    let (doc, cylinder, _) = typed_blocks();
    let answer = query(
        &doc,
        json!({"query": "surface_type_analysis", "bodies": ["F2.b0", "F4.b0"]}),
    );
    assert!(answer.get("error").is_none(), "{answer}");
    let bodies = answer["bodies"].as_array().unwrap();
    assert_eq!(bodies.len(), 2, "{answer}");

    // The first block: one face of each curved type, its ends a spline and
    // another surface; each face's two triangles in its class.
    let first = &bodies[0];
    assert_eq!(first["body"], "F2.b0");
    assert!(first["name"].is_string(), "{first}");
    assert_eq!(first["faces"], 6);
    assert!(close(&first["area"], 210.0), "{first}");
    let first_ends = ends(&doc, 2);
    for (name, prefix) in [
        ("cylindrical", "F2:side(c1"),
        ("conical", "F2:side(c2"),
        ("spherical", "F2:side(c3"),
        ("toroidal", "F2:side(c4"),
    ] {
        let entry = class(first, name);
        let area = area_of(&doc, &face_named(&doc, 2, prefix));
        assert_eq!(entry["faces"], 1, "{name}: {entry}");
        assert_eq!(entry["spline_faces"], 0, "{name}: {entry}");
        assert!(close(&entry["area"], area), "{name}: {entry}");
        assert!(close(&entry["share"], area / 210.0), "{name}: {entry}");
        assert_eq!(
            first["triangles"][name].as_array().unwrap().len(),
            2,
            "{name}"
        );
    }
    let spline = class(first, "spline");
    assert_eq!(spline["faces"], 1, "{spline}");
    assert!(
        close(&spline["area"], area_of(&doc, &first_ends[0])),
        "{spline}"
    );
    let other = class(first, "other");
    assert_eq!(other["faces"], 1, "{other}");
    assert!(
        close(&other["area"], area_of(&doc, &first_ends[1])),
        "{other}"
    );
    assert_eq!(class(first, "planar")["faces"], 0);
    assert_eq!(first["triangles"]["planar"], json!([]));
    for triangle in first["triangles"]["cylindrical"].as_array().unwrap() {
        assert_eq!(triangle.as_array().unwrap().len(), 9, "{triangle}");
    }

    // The second block: five planes and a spline on a cylinder, counted
    // as cylindrical and said to be a spline.
    let second = &bodies[1];
    assert_eq!(second["body"], "F4.b0");
    assert_eq!(second["faces"], 6);
    assert_eq!(class(second, "planar")["faces"], 5);
    assert_eq!(class(second, "planar")["spline_faces"], 0);
    let on_cylinder = class(second, "cylindrical");
    assert_eq!(on_cylinder["faces"], 1, "{on_cylinder}");
    assert_eq!(on_cylinder["spline_faces"], 1, "{on_cylinder}");
    assert!(close(&on_cylinder["area"], 5.0), "{on_cylinder}");
    assert_eq!(class(second, "spline")["faces"], 0);

    // In total: both blocks' faces.
    assert_eq!(answer["faces"], 12);
    assert!(close(&answer["area"], 240.0), "{answer}");
    let total = class(&answer, "cylindrical");
    assert_eq!(total["faces"], 2, "{total}");
    assert_eq!(total["spline_faces"], 1, "{total}");
    assert!(
        close(&total["area"], area_of(&doc, &cylinder) + 5.0),
        "{total}"
    );
    assert_eq!(class(&answer, "planar")["faces"], 5);
    assert!(answer.get("triangles").is_none(), "{answer}");
    let names: Vec<&str> = answer["classes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["class"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "planar",
            "cylindrical",
            "conical",
            "spherical",
            "toroidal",
            "spline",
            "other"
        ]
    );
}

#[test]
fn the_query_takes_faces_alone_and_every_body_by_default() {
    let (doc, _, on_cylinder) = typed_blocks();
    // A face picked alone: only it.
    let one = query(
        &doc,
        json!({"query": "surface_type_analysis", "faces": [face_ref("F4.b0", &on_cylinder)],
               "triangles": false}),
    );
    assert_eq!(one["faces"], 1, "{one}");
    let entry = class(&one, "cylindrical");
    assert_eq!(entry["faces"], 1, "{one}");
    assert_eq!(entry["spline_faces"], 1, "{one}");
    assert!(close(&entry["share"], 1.0), "{one}");
    assert_eq!(one["bodies"][0]["body"], "F4.b0");
    assert!(one["bodies"][0].get("triangles").is_none(), "{one}");

    // Every body at the marker when none is named.
    let all = query(&doc, json!({"query": "surface_type_analysis"}));
    assert_eq!(all["bodies"].as_array().unwrap().len(), 2, "{all}");
    assert_eq!(all["faces"], 12);

    // Inputs it cannot take are refused as other queries' are.
    let error = query_error(
        &doc,
        json!({"query": "surface_type_analysis", "faces": ["xy"]}),
    );
    assert!(error.contains("not a face"), "{error}");
    let error = query_error(
        &doc,
        json!({"query": "surface_type_analysis", "bodys": ["F2.b0"]}),
    );
    assert!(error.contains("bodys"), "{error}");
}
