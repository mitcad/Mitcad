// SPDX-License-Identifier: MIT
//! Rubber in a simulation study through the api on the mock kernel
//! (mitcad#6434): a material's rubber given, tried with `rubber_fit` and
//! kept; what a linear study says of it; a cube pulled to 1.5 times its
//! length in a nonlinear study with its stretch, its force over the
//! movement, the warning past the measured range, the results out of date
//! when a constant changes, and the report. The mock kernel's triangles of a
//! box are the box's, so the solve is real.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::MeshTolerance;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The nominal stress of a neo-Hookean bar of C10 0.5 MPa.
fn stress(stretch: f64) -> f64 {
    stretch - stretch.powi(-2)
}

/// A curve such a bar was measured with, to a stretch of 1.4.
fn curve() -> Value {
    let points: Vec<[f64; 2]> = [1.0, 1.1, 1.25, 1.4]
        .into_iter()
        .map(|l| [l, stress(l)])
        .collect();
    json!(points)
}

/// A 10 mm cube of a rubber measured so, pulled 5 mm longer in the study
/// Pull, which has the kind and the nonlinear settings given.
fn pulled(kind: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
               "corner": [0, 0], "length": 10, "width": 10, "height": 10, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "strip", "name": "Strip", "density": 1.1,
               "class": "fdm_plastic", "properties": {"rubber": {"law": "neo_hookean", "curve": curve()}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "strip"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "Pull", "kind": kind, "bodies": ["F1.b0"],
               "supports": [{"name": "X", "faces": ["F1:side3"], "type": "frictionless"},
                            {"name": "Y", "faces": ["F1:side0"], "type": "frictionless"},
                            {"name": "Z", "faces": ["F1:bottom"], "type": "frictionless"},
                            {"name": "Grip", "faces": ["F1:side1"], "type": "displacement", "x": 5}],
               "loads": [{"name": "Weight", "type": "gravity"}],
               "mesh": {"max_size": 6}}),
    );
    doc
}

fn check(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "simulation_check", "study": "Pull"}))
}

fn close(value: &Value, right: f64, share: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|v| (v - right).abs() <= share * right.abs())
}

/// The mock kernel's triangles of a box lie on the faces it says they do
/// (mitcad#6902: the grip's were on the side beside its own, where they met
/// a support that holds that side still).
#[test]
fn the_cubes_faces_are_meshed_where_they_are() {
    let doc = pulled("nonlinear");
    let shape = doc.body_shape("F1.b0".parse().unwrap()).unwrap();
    let kernel = doc.kernel();
    let tolerance = MeshTolerance {
        deviation: 0.1,
        angle: 0.5,
        face_triangles: 0,
        max_edge: 0.0,
    };
    let faced = kernel.triangle_mesh_faces(shape, &tolerance).unwrap();
    let apart = kernel.face_meshes(shape, &tolerance).unwrap();
    let faces = kernel.faces(shape).unwrap();
    assert_eq!(faces.len(), 6);
    assert_eq!(faced.faces.len(), 12);
    assert_eq!(apart.face_triangles, [2; 6]);
    for (index, face) in faces.iter().enumerate() {
        let name = &face.names[0];
        let plane = kernel.face_plane(shape, &name.parse().unwrap()).unwrap();
        let on_it = |p: [f64; 3]| {
            let off = mitcad_vec3::dot(mitcad_vec3::sub(p, plane.origin), plane.normal);
            assert!(off.abs() < 1e-9, "{name}: {p:?} is {off} mm off");
        };
        let of_face = (0..12).filter(|&t| faced.faces[t] as usize == index);
        let mut found = 0;
        for triangle in of_face {
            found += 1;
            for corner in faced.mesh.triangles[triangle] {
                on_it(faced.mesh.vertices[corner as usize]);
            }
        }
        assert_eq!(found, 2, "{name}");
        for triangle in &apart.triangles[2 * index..2 * index + 2] {
            for &corner in triangle {
                on_it(apart.vertices[corner as usize]);
                assert_eq!(apart.normals[corner as usize], plane.normal, "{name}");
            }
        }
    }
}

#[test]
fn a_cube_pulled_past_its_data_says_so() {
    let mut doc = pulled("nonlinear");
    let checked = check(&doc);
    assert_eq!(checked["ready"], json!(true), "{checked}");
    // It is an FDM plastic: calculated as solid.
    let notes = checked["notes"].to_string();
    assert!(notes.contains("infill, walls and layers"), "{notes}");
    assert!(!notes.contains("a small stretch"), "{notes}");

    let solved = command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "Pull", "gpu": false}),
    );
    let results = query(
        &doc,
        json!({"query": "simulation_results", "study": "Pull"}),
    );
    assert_eq!(results["nonlinear"], solved["nonlinear"]);
    assert_eq!(results["nonlinear"]["completed"], json!(true), "{results}");
    let last = &results["nonlinear"]["steps"][9];
    assert!(close(&last["max_stretch"]["value"], 1.5, 1e-3), "{last}");
    let squeeze = &results["nonlinear"]["squeeze"][0];
    assert_eq!(squeeze["support"], json!("Grip"));
    let points = squeeze["points"].as_array().unwrap();
    assert_eq!(points.len(), 10);
    for point in points {
        let distance = point["distance"].as_f64().unwrap();
        let right = 100.0 * stress(1.0 + distance / 10.0);
        assert!(close(&point["force"], right, 0.01), "{point}, not {right}");
    }
    // Measured to 1.4, stretched to 1.5.
    let warnings = results["warnings"].to_string();
    assert!(
        warnings.contains("stretches to 1.5 times its length")
            && warnings.contains("data reaches 1.4"),
        "{warnings}"
    );
    let field = query(
        &doc,
        json!({"query": "simulation_field", "study": "Pull", "quantity": "stretch"}),
    );
    assert_eq!(field["unit"], json!(""));
    assert!(close(&field["max"], 1.5, 1e-3), "{}", field["max"]);

    let report = query(
        &doc,
        json!({"query": "simulation_report", "study": "Pull", "units": "inch"}),
    )
    .to_string();
    for said in [
        "Measured curve and the fitted law: Strip",
        "Holds to a stretch of",
        "Force over the movement: Grip",
        "Force, lbf",
        "Nominal stress, psi",
        "polyline",
    ] {
        assert!(report.contains(said), "{said}");
    }

    // A stiffer rubber: the results are of the last one, and so is the way
    // the support moved.
    command(
        &mut doc,
        json!({"cmd": "edit_material", "id": "strip",
               "properties": {"rubber": {"law": "neo_hookean", "c10": 0.8, "max_stretch": 2}}}),
    );
    let results = query(
        &doc,
        json!({"query": "simulation_results", "study": "Pull"}),
    );
    assert_eq!(results["current"], json!(false));
    assert_eq!(results["nonlinear"]["squeeze"], json!([]));
}

#[test]
fn a_linear_study_of_rubber_holds_for_a_small_stretch() {
    let doc = pulled("static");
    let checked = check(&doc);
    assert_eq!(checked["ready"], json!(true), "{checked}");
    let notes = checked["notes"].to_string();
    assert!(notes.contains("a small stretch"), "{notes}");
    assert!(
        notes.contains("a nonlinear study follows its law"),
        "{notes}"
    );
}

#[test]
fn what_a_nonlinear_study_needs_of_rubber_is_in_its_check() {
    let mut doc = pulled("nonlinear");
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Pull",
               "nonlinear": {"large_displacements": false,
                             "plastic": [{"body": "F1.b0", "tangent_modulus": 0, "yield_strength": 1}]}}),
    );
    let checked = check(&doc);
    assert_eq!(checked["ready"], json!(false));
    let problems = checked["problems"].to_string();
    assert!(problems.contains("needs large displacements"), "{problems}");
    assert!(problems.contains("cannot be plastic too"), "{problems}");
}

#[test]
fn a_rubber_is_tried_before_a_material_takes_it() {
    let mut doc = pulled("nonlinear");
    // The material's own, and the same values given.
    let own = query(&doc, json!({"query": "rubber_fit", "material": "strip"}));
    let given = query(
        &doc,
        json!({"query": "rubber_fit", "rubber": {"curve": curve()}}),
    );
    assert_eq!(own, given);
    assert_eq!(own["source"], json!("curve"));
    assert_eq!(own["unit"], json!("MPa"));
    assert!(close(&own["constants"]["c10"], 0.5, 1e-9), "{own}");
    assert_eq!(own["range"], json!([1.0, 1.4]));
    assert_eq!(own["measured"], curve());
    assert_eq!(own["fitted"].as_array().unwrap().len(), 61);
    let laws = own["laws"].as_array().unwrap();
    assert_eq!(laws.len(), 3);
    // In an inch design's unit: 0.5 MPa is 72.52 psi.
    let inch = query(
        &doc,
        json!({"query": "rubber_fit", "material": "strip", "units": "imperial"}),
    );
    assert_eq!(inch["unit"], json!("psi"));
    assert!(close(&inch["constants"]["c10"], 72.519, 1e-4), "{inch}");
    // A hardness is marked as an estimate, with its source.
    let shore = query(
        &doc,
        json!({"query": "rubber_fit", "rubber": {"shore_a": 70}}),
    );
    assert_eq!(shore["estimate"], json!(true));
    assert!(shore["estimate_source"].to_string().contains("Gent"));
    assert_eq!(shore["range"], Value::Null);
    let refused = |request: Value| doc.query(&request.to_string()).unwrap_err().to_string();
    assert!(
        refused(json!({"query": "rubber_fit", "material": "steel"}))
            .contains("gives no rubber law")
    );
    assert!(refused(json!({"query": "rubber_fit"})).contains("one of the two"));
    // Values tried that give no law, in the words of a material's refusal.
    let why = refused(json!({"query": "rubber_fit", "rubber": {"shore_a": 98}}));
    assert!(
        why.contains("The rubber's values cannot be used: the Shore A hardness must be from 20"),
        "{why}"
    );
    // A material refuses what cannot be calculated by, and keeps its own.
    let why = doc
        .command(
            &json!({"cmd": "edit_material", "id": "strip",
                    "properties": {"rubber": {"law": "yeoh", "c10": 1}}})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(why.contains("the Yeoh law takes the constants"), "{why}");
    assert_eq!(
        query(&doc, json!({"query": "rubber_fit", "material": "strip"})),
        own
    );
}
