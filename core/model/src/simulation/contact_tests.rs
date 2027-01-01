// SPDX-License-Identifier: MIT
//! A study's contacts without a kernel (mitcad#1335 section 7.4,
//! mitcad#3283): the rows' file form and checks, a fresh detection merged
//! into the rows, and a study of two bodies bonded by a contact row solved
//! as one body (plain-data meshes through `mitcad-fea`).

use serde_json::json;

use super::contacts::{ContactType, StudyContact, merge_found};
use super::problem::{BodyInput, BodyMesh, build_problem, solver_settings};
use super::*;
use crate::topo::FaceName;
use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_fea::{BoundaryFace, Control, Material, Mesh, Tet10, solve_static};

pub(super) fn face(text: &str) -> FaceName {
    text.parse().expect("a face name")
}

/// The six faces of body `f`'s box in the order of the mesh's tags
/// (x = low, x = high, y = low, y = high, z = low, z = high).
pub(super) fn faces_of(feature: &str) -> Vec<FaceName> {
    ["left", "right", "front", "back", "bottom", "top"]
        .iter()
        .map(|side| face(&format!("{feature}:{side}")))
        .collect()
}

/// A straight-sided tet10 mesh of a box from `origin` to `origin + size`,
/// `n` cells of six tetrahedra, its boundary triangles tagged by face.
pub(super) fn block(origin: [f64; 3], size: [f64; 3], n: [usize; 3]) -> Mesh {
    let count = [2 * n[0] + 1, 2 * n[1] + 1, 2 * n[2] + 1];
    let index = |p: [usize; 3]| p[0] + count[0] * (p[1] + count[1] * p[2]);
    let mut nodes = vec![[0.0; 3]; count[0] * count[1] * count[2]];
    for k in 0..count[2] {
        for j in 0..count[1] {
            for i in 0..count[0] {
                let p = [i, j, k];
                nodes[index(p)] =
                    [0, 1, 2].map(|a| origin[a] + p[a] as f64 / (2 * n[a]) as f64 * size[a]);
            }
        }
    }
    let mut elements = Vec::new();
    let mut faces = Vec::new();
    for c in 0..n[2] {
        for b in 0..n[1] {
            for a in 0..n[0] {
                for order in [
                    [0, 1, 2],
                    [0, 2, 1],
                    [1, 0, 2],
                    [1, 2, 0],
                    [2, 0, 1],
                    [2, 1, 0],
                ] {
                    let mut corners = [[2 * a, 2 * b, 2 * c]; 4];
                    for step in 0..3 {
                        corners[step + 1] = corners[step];
                        corners[step + 1][order[step]] += 2;
                    }
                    let x = corners.map(|p| nodes[index(p)]);
                    let d = |i: usize| [0, 1, 2].map(|k| x[i][k] - x[0][k]);
                    let (u, v, w) = (d(1), d(2), d(3));
                    let volume = u[0] * (v[1] * w[2] - v[2] * w[1])
                        - u[1] * (v[0] * w[2] - v[2] * w[0])
                        + u[2] * (v[0] * w[1] - v[1] * w[0]);
                    if volume < 0.0 {
                        corners.swap(1, 2);
                    }
                    let mut element = [0; 10];
                    for (local, p) in corners.iter().enumerate() {
                        element[local] = index(*p);
                    }
                    for (edge, [p, q]) in TET10_EDGES.iter().enumerate() {
                        element[4 + edge] =
                            index([0, 1, 2].map(|k| (corners[*p][k] + corners[*q][k]) / 2));
                    }
                    let number = elements.len();
                    elements.push(Tet10 {
                        nodes: element,
                        body: 0,
                    });
                    for (local, side) in TET10_FACES.iter().enumerate() {
                        for axis in 0..3 {
                            for (end, value) in [(0, 0), (1, 2 * n[axis])] {
                                if side[..3]
                                    .iter()
                                    .all(|&corner| corners[corner][axis] == value)
                                {
                                    faces.push(BoundaryFace {
                                        element: number,
                                        local,
                                        face: (2 * axis + end) as u32,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Mesh {
        nodes,
        elements,
        faces,
        ..Mesh::default()
    }
}

fn steel() -> Material {
    Material {
        name: "Steel".to_owned(),
        youngs_modulus: Some(210_000.0),
        poisson_ratio: Some(0.3),
        density: Some(7.85e-9),
        yield_strength: Some(250.0),
    }
}

fn body(name: &str, feature: &str, origin: [f64; 3], size: [f64; 3], n: [usize; 3]) -> BodyInput {
    BodyInput {
        name: name.to_owned(),
        material: steel(),
        mesh: BodyMesh {
            mesh: block(origin, size, n),
            faces: faces_of(feature),
            face_aliases: Vec::new(),
            edges: Vec::new(),
            vertices: Vec::new(),
        },
    }
}

/// A cantilever study: the wall on `wall`, a tip force on `tip`.
fn cantilever(wall: &str, tip: &str, contacts: serde_json::Value) -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Beam",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "supports": [{"name": "Wall", "faces": [wall], "type": "fixed"}],
        "loads": [{"name": "Tip", "faces": [tip], "type": "force", "force": [0.0, 0.0, -1000.0]}],
        "contacts": contacts,
    }))
    .expect("a study")
}

/// The mean Z displacement of the nodes at x = 40.
fn tip_deflection(study: &SimulationStudy, bodies: Vec<BodyInput>) -> f64 {
    let problem = build_problem(study, bodies).expect("a problem");
    let solution =
        solve_static(&problem, &solver_settings(study), &Control::none()).expect("solves");
    let result = &solution.cases[0];
    let tip: Vec<usize> = (0..problem.mesh.nodes.len())
        .filter(|&node| (problem.mesh.nodes[node][0] - 40.0).abs() < 1e-9)
        .collect();
    tip.iter()
        .map(|&node| result.displacement[node][2])
        .sum::<f64>()
        / tip.len() as f64
}

#[test]
fn contact_rows_read_and_write_back() {
    let study = cantilever(
        "F1:left",
        "F2:right",
        json!([
            {"name": "Joint", "type": "bonded", "sides": [["F1:right"], ["F2:left"]], "automatic": true},
            {"name": "Glue", "sides": [["F1:top"], ["F2:top"]], "suppressed": true, "tolerance": 0.5}
        ]),
    );
    study.check().expect("valid");
    assert_eq!(study.contacts.len(), 2);
    assert_eq!(study.contacts[1].kind, ContactType::Bonded);
    assert!(study.auto_contacts);
    let back = serde_json::to_value(&study).expect("serializes");
    assert_eq!(
        back["contacts"][0],
        json!({"name": "Joint", "type": "bonded", "sides": [["F1:right"], ["F2:left"]], "automatic": true})
    );
    assert_eq!(back["contacts"][1]["suppressed"], json!(true));
    assert!(
        back.get("auto_contacts").is_none(),
        "the default is left out"
    );
    // A study without contacts writes none (older files' keys stay).
    let plain = cantilever("F1:left", "F2:right", json!([]));
    assert!(
        serde_json::to_value(&plain)
            .unwrap()
            .get("contacts")
            .is_none()
    );
}

#[test]
fn contact_rows_are_checked_in_words() {
    let twice = cantilever(
        "F1:left",
        "F2:right",
        json!([
            {"name": "Joint", "sides": [["F1:right"], ["F2:left"]]},
            {"name": "Joint", "sides": [["F1:top"], ["F2:top"]]}
        ]),
    );
    assert_eq!(
        twice.check().unwrap_err(),
        "Beam: contact Joint is listed more than once"
    );
    let one_sided = cantilever(
        "F1:left",
        "F2:right",
        json!([{"name": "Joint", "sides": [["F1:right"], []]}]),
    );
    assert_eq!(
        one_sided.check().unwrap_err(),
        "Beam: contact Joint needs faces on both sides"
    );
    let negative = cantilever(
        "F1:left",
        "F2:right",
        json!([{"name": "Joint", "sides": [["F1:right"], ["F2:left"]], "tolerance": -1.0}]),
    );
    assert_eq!(
        negative.check().unwrap_err(),
        "Beam: contact Joint: its tolerance must not be negative"
    );
}

/// A study of one body in a contact with itself (mitcad#8099).
fn folding(contact: serde_json::Value) -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Fold", "kind": "nonlinear",
        "bodies": [{"body": "F1.b0"}],
        "supports": [{"name": "Wall", "faces": ["F1:left"], "type": "fixed"}],
        "contacts": [contact],
    }))
    .expect("a study")
}

#[test]
fn a_body_touches_itself_with_every_outer_face() {
    let whole = folding(json!({"name": "Self", "type": "frictionless", "itself": "F1.b0"}));
    whole.check().expect("valid");
    let kept = serde_json::to_value(&whole).expect("serializes");
    assert_eq!(kept["contacts"][0]["itself"], json!("F1.b0"));
    let back: SimulationStudy = serde_json::from_value(kept).expect("reads back");
    assert_eq!(back, whole);
    // The solver has what it has with every face picked on both sides.
    let every: Vec<String> = faces_of("F1").iter().map(ToString::to_string).collect();
    let picked = folding(json!({"name": "Self", "type": "frictionless", "sides": [every, every]}));
    let sides = |study: &SimulationStudy| {
        let block = body("Block", "F1", [0.0; 3], [4.0, 2.0, 1.0], [2, 1, 1]);
        let problem = build_problem(study, vec![block]).expect("a problem");
        problem.contacts[0].sides.clone().map(|mut faces| {
            faces.sort_unstable();
            faces
        })
    };
    assert_eq!(sides(&whole)[0].len(), 6);
    assert_eq!(sides(&whole), sides(&picked));
}

#[test]
fn a_body_that_cannot_touch_itself_is_said_in_words() {
    let refused = |contact: serde_json::Value| folding(contact).check().unwrap_err();
    let glued = refused(json!({"name": "Self", "itself": "F1.b0"}));
    assert!(glued.contains("cannot be bonded"), "{glued}");
    let foreign = refused(json!({"name": "Self", "type": "frictionless", "itself": "F2.b0"}));
    assert!(
        foreign.contains("not one of the study's bodies"),
        "{foreign}"
    );
    let both = refused(
        json!({"name": "Self", "type": "frictionless", "itself": "F1.b0",
                              "sides": [["F1:top"], ["F1:top"]]}),
    );
    assert!(both.contains("not both"), "{both}");
    // Settings that do not solve it: the same words for picked faces.
    for contact in [
        json!({"name": "Self", "type": "frictionless", "itself": "F1.b0"}),
        json!({"name": "Self", "type": "frictionless", "sides": [["F1:top"], ["F1:top"]]}),
    ] {
        let mut study = folding(contact);
        assert!(rubber::problems(&study, &[]).is_empty());
        study.nonlinear.large_displacements = false;
        let said = rubber::problems(&study, &[]);
        assert!(
            said.len() == 1
                && said[0].contains("turn on Large Displacements in Nonlinear Settings"),
            "{said:?}"
        );
    }
    let mut linear = folding(json!({"name": "Self", "type": "frictionless", "itself": "F1.b0"}));
    assert!(contacts::itself_problems(&linear).is_empty());
    linear.kind = StudyKind::Static;
    assert_eq!(contacts::itself_problems(&linear).len(), 1);
}

#[test]
fn a_fresh_detection_keeps_names_suppression_and_hand_made_rows() {
    let row = |name: &str, a: &str, b: &str, automatic: bool, suppressed: bool| StudyContact {
        name: name.to_owned(),
        kind: ContactType::Bonded,
        sides: [vec![face(a)], vec![face(b)]],
        itself: None,
        automatic,
        suppressed,
        tolerance: None,
        conductance: None,
        friction: None,
    };
    let rows = vec![
        row("Contact1", "F1:right", "F2:left", true, true),
        row("Glue", "F1:top", "F3:bottom", false, false),
        row("Contact2", "F2:top", "F3:left", true, false),
    ];
    // Found now: the first pair again (with one more face, the other way
    // round) and a new pair; the third automatic row is not found.
    let found = vec![
        [
            vec![face("F2:left")],
            vec![face("F1:right"), face("F1:back")],
        ],
        [vec![face("F1:front")], vec![face("F4:back")]],
    ];
    let merged = merge_found(&rows, found);
    let names: Vec<&str> = merged.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Glue", "Contact1", "Contact2"]);
    assert!(merged[1].suppressed, "the row's suppression is kept");
    assert_eq!(merged[1].sides[1].len(), 2, "with the faces found now");
    assert!(merged[2].automatic && !merged[2].suppressed);
    assert_eq!(merged[2].sides[1], vec![face("F4:back")]);
}

#[test]
fn a_bar_of_two_bonded_bodies_solves_as_one_body() {
    // One body, 40 × 10 × 10.
    let one = {
        let mut study = cantilever("F1:left", "F1:right", json!([]));
        study.bodies.truncate(1);
        tip_deflection(
            &study,
            vec![body("Beam", "F1", [0.0; 3], [40.0, 10.0, 10.0], [8, 2, 2])],
        )
    };
    // Two bodies meeting at x = 20, bonded by a contact row; the second
    // one meshed finer, so the meshes do not match.
    let joint = json!([{"name": "Joint", "sides": [["F1:right"], ["F2:left"]]}]);
    let study = cantilever("F1:left", "F2:right", joint);
    let two = tip_deflection(
        &study,
        vec![
            body("Root", "F1", [0.0; 3], [20.0, 10.0, 10.0], [4, 2, 2]),
            body("Tip", "F2", [20.0, 0.0, 0.0], [20.0, 10.0, 10.0], [6, 3, 3]),
        ],
    );
    assert!(one < 0.0);
    assert!(
        ((two - one) / one).abs() < 0.02,
        "two bonded bodies {two} against one {one}"
    );
    // Suppressed, the contact holds nothing: the tip body is free.
    let mut loose = study.clone();
    loose.contacts[0].suppressed = true;
    let problem = build_problem(
        &loose,
        vec![
            body("Root", "F1", [0.0; 3], [20.0, 10.0, 10.0], [4, 2, 2]),
            body("Tip", "F2", [20.0, 0.0, 0.0], [20.0, 10.0, 10.0], [6, 3, 3]),
        ],
    )
    .expect("a problem");
    assert!(problem.contacts.is_empty());
    let refused = mitcad_fea::precheck(&problem).unwrap_err().to_string();
    assert!(refused.starts_with("body Tip can move"), "{refused}");
}
