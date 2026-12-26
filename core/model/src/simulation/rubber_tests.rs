// SPDX-License-Identifier: MIT
//! Rubber in a nonlinear study without a kernel (mitcad#6434): a rubber
//! block squeezed under a steel plate that slides on it, through the study
//! and the solver, against the law's own stress; what the study's settings
//! must be, in words; and the material the linear studies calculate with.

use serde_json::json;

use super::contact_tests::{block, faces_of};
use super::problem::{BodyInput, BodyMesh, solver_material};
use super::*;
use crate::material::{Material, built_in_material};
use crate::material_rubber::RubberProperties;
use mitcad_fea::Control;

/// A Mooney–Rivlin rubber of 1 MPa shear modulus.
fn seal() -> Material {
    let mut material = built_in_material("pla")
        .expect("a built-in material")
        .clone();
    material.name = "Seal".to_owned();
    material.properties = serde_json::from_value(json!({
        "poissons_ratio": 0.5,
        "rubber": {"law": "mooney_rivlin", "c10": 0.35, "c01": 0.15}
    }))
    .expect("properties");
    material
}

fn rubber() -> RubberProperties {
    seal().properties.rubber.expect("a rubber")
}

/// A 10 mm rubber cube F1 on three symmetry planes under a steel plate F2,
/// pressed 2 mm down.
fn press() -> SimulationStudy {
    let mut study: SimulationStudy = serde_json::from_value(json!({
        "name": "Press", "kind": "nonlinear",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "supports": [
            {"name": "X", "faces": ["F1:left", "F2:left"], "type": "frictionless"},
            {"name": "Y", "faces": ["F1:front", "F2:front"], "type": "frictionless"},
            {"name": "Table", "faces": ["F1:bottom"], "type": "frictionless"},
            {"name": "Lid", "faces": ["F2:top"], "type": "displacement", "z": -2}
        ],
        "contacts": [{"name": "Top", "type": "frictionless", "sides": [["F1:top"], ["F2:bottom"]]}],
        "auto_contacts": false,
        "nonlinear": {"steps": 4}
    }))
    .expect("a study");
    let resolved = rubber().resolved(Some(0.5)).expect("constants");
    study.nonlinear.rubber = vec![Some(resolved.rubber), None];
    study
}

fn body(name: &str, feature: &str, material: &Material, mesh: mitcad_fea::Mesh) -> BodyInput {
    BodyInput {
        name: name.to_owned(),
        material: solver_material(material),
        mesh: BodyMesh {
            mesh,
            faces: faces_of(feature),
            face_aliases: Vec::new(),
            edges: Vec::new(),
            vertices: Vec::new(),
        },
    }
}

#[test]
fn a_cube_under_a_sliding_plate_has_its_laws_stress() {
    let study = press();
    study.check().expect("a valid study");
    let steel = built_in_material("steel").expect("a built-in steel");
    let results = solve_meshed(
        &study,
        "key".to_owned(),
        vec![
            body("Cube", "F1", &seal(), block([0.0; 3], [10.0; 3], [2, 2, 2])),
            body(
                "Plate",
                "F2",
                steel,
                block([0.0, 0.0, 10.0], [14.0, 14.0, 2.0], [2, 2, 1]),
            ),
        ],
        String::new(),
        &Control::none(),
    )
    .expect("solves");
    let nonlinear = results.nonlinear.as_ref().expect("the steps' section");
    assert_eq!(nonlinear.summary.stopped, None);
    // Squeezed to 0.8 of its height and free to widen, the nominal stress is
    // the law's over the undeformed 100 mm².
    let law = rubber().resolved(None).expect("constants").rubber.law;
    let right = -law.bar_stress(0.8) * 100.0;
    let last = results.solution.cases.last().expect("a step");
    let lid = last
        .reactions
        .iter()
        .find(|r| r.support == "Lid")
        .expect("the lid's reaction");
    assert!(
        (-lid.force[2] / right - 1.0).abs() < 0.01,
        "{} N, by the law {right} N",
        lid.force[2]
    );
    // The results keep the contact of every step, pressing as hard.
    let contact = results.contact.as_ref().expect("contact results");
    assert_eq!(contact.cases.len(), results.solution.cases.len());
    let top = &contact.cases[3].contacts[0];
    assert_eq!(contact.cases[3].load_case, last.load_case);
    assert!((top.normal_force / right - 1.0).abs() < 0.01, "{top:?}");
    // The pressure on the widened face.
    let pressure = -law.bar_stress(0.8) * 0.8;
    assert!(
        (top.max_pressure / pressure - 1.0).abs() < 0.03,
        "{} MPa, by the law {pressure} MPa",
        top.max_pressure
    );
}

#[test]
fn the_settings_rubber_needs_are_said_in_words() {
    let of_rubber = |plastic: bool| [("Cube".to_owned(), plastic)];
    let mut study = press();
    assert!(rubber::problems(&study, &of_rubber(false)).is_empty());
    let said = rubber::problems(&study, &of_rubber(true));
    assert!(said.len() == 1 && said[0].contains("cannot be plastic too"));
    study.nonlinear.large_displacements = false;
    let said = rubber::problems(&study, &of_rubber(false));
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].starts_with("body Cube is of rubber"), "{said:?}");
    assert!(said[1].starts_with("contact Top: "), "{said:?}");
    study.contacts.clear();
    study.nonlinear.large_displacements = true;
    study.solver.method = SolverMethod::Iterative;
    assert!(rubber::problems(&study, &[]).is_empty());
    let said = rubber::problems(&study, &of_rubber(false));
    assert!(said.len() == 1 && said[0].contains("direct solver"));
}

#[test]
fn linear_studies_take_the_stiffness_at_a_small_stretch() {
    let mut material = seal();
    let small = solver_material(&material);
    // A shear modulus of 1 MPa and a bulk modulus of 2000 MPa.
    assert!((small.youngs_modulus.unwrap() - 18_000.0 / 6001.0).abs() < 1e-9);
    assert!((small.poisson_ratio.unwrap() - 5998.0 / 12_002.0).abs() < 1e-12);
    // The material's own values where it gives usable ones.
    material.properties.youngs_modulus = Some(3.5);
    material.properties.poissons_ratio = Some(0.48);
    let own = solver_material(&material);
    assert_eq!(own.youngs_modulus, Some(3.5));
    assert_eq!(own.poisson_ratio, Some(0.48));
}
