// SPDX-License-Identifier: MIT
//! The analysis mesher on bodies whose surfaces the tests build
//! (mitcad#2630): valid tet10 meshes with every face, edge and vertex,
//! the checks after meshing, surfaces refused in words, cancellation, the
//! nodes of a free-form face on its reference, and the solver on the
//! generated meshes: a cantilever within 1 % of Timoshenko's beam theory
//! and Lamé's thick tube.

use crate::support;

use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_2;

use mitcad_fea::{Control, Load, LoadKind, Selection, Support, SupportKind, Target, solve_static};
use mitcad_tetmesh::{FaceSurface, MeshControl, MeshError, MeshSizes, Triangulation, mesh_body};
use support::{E, NU, box_surface, close, direct, face_nodes, problem, quarter_tube};

fn sizes(max: f64) -> MeshSizes {
    MeshSizes {
        max_size: Some(max),
        ..MeshSizes::default()
    }
}

#[test]
fn a_box_meshes_into_valid_tet10_with_its_faces_edges_and_vertices() {
    let surface = box_surface([20.0, 10.0, 5.0]);
    let body = mesh_body(&surface, &sizes(2.5), &MeshControl::new()).expect("meshes");
    body.mesh.validate(1).expect("a valid mesh");
    let info = &body.info;
    assert!(info.elements > 50, "{info:?}");
    assert_eq!(info.nodes, body.mesh.nodes.len());
    // Plane faces: the volume is the box's to rounding, every node on its
    // face, every face present.
    let difference = info.volume_difference().expect("the body's volume");
    assert!(difference.abs() < 1e-9, "volume difference {difference}");
    assert!(
        info.node_distance < 1e-9,
        "node distance {}",
        info.node_distance
    );
    assert!(info.missing_faces.is_empty());
    let faces: BTreeSet<u32> = body.mesh.faces.iter().map(|f| f.face).collect();
    assert_eq!(faces, (0..6).collect());
    // Twelve edges, eight vertices of three faces each.
    assert_eq!(
        body.chains.len(),
        12,
        "{:?}",
        body.chains.iter().map(|c| c.faces).collect::<Vec<_>>()
    );
    assert_eq!(body.corners.len(), 8);
    assert!(body.corners.iter().all(|c| c.faces.len() == 3));
    // Quality: no slivers, the distribution counts every element.
    let quality = &info.quality;
    assert_eq!(quality.radius_ratios.iter().sum::<usize>(), info.elements);
    assert!(quality.min_dihedral > 5.0, "{quality:?}");
    assert!(quality.max_dihedral < 175.0, "{quality:?}");
    // The elements' radius ratio optimised (mitcad#5558): the reference
    // mesher's on blocks is 0.85 mean, 0.45 to 0.52 at worst.
    assert!(quality.mean_radius_ratio > 0.8, "{quality:?}");
    assert!(quality.min_radius_ratio > 0.4, "{quality:?}");
}

/// The comparison's body design-08b70d3a, a 30 x 10 x 10 mm box at 1.7 mm:
/// the mean radius ratio no lower than the reference mesher's 0.8490
/// (0.8447 before the flips and moves for the mean, mitcad#5950).
#[test]
fn a_box_has_the_reference_meshers_mean_radius_ratio() {
    let surface = box_surface([30.0, 10.0, 10.0]);
    let body = mesh_body(&surface, &sizes(1.7), &MeshControl::new()).expect("meshes");
    body.mesh.validate(1).expect("a valid mesh");
    let quality = &body.info.quality;
    assert!(
        quality.mean_radius_ratio >= 0.8490,
        "{} elements, {quality:?}",
        body.info.elements
    );
}

#[test]
fn the_element_size_follows_the_settings() {
    let surface = box_surface([20.0, 10.0, 5.0]);
    let coarse = mesh_body(&surface, &sizes(5.0), &MeshControl::new()).expect("meshes");
    let fine = mesh_body(&surface, &sizes(1.25), &MeshControl::new()).expect("meshes");
    assert!(
        fine.info.elements > 8 * coarse.info.elements,
        "{} against {}",
        fine.info.elements,
        coarse.info.elements
    );
    assert_eq!(coarse.info.size, 5.0);
    // The default: a twentieth of the box's diagonal.
    let default = mesh_body(&surface, &MeshSizes::default(), &MeshControl::new()).expect("meshes");
    let diagonal = (20.0f64 * 20.0 + 10.0 * 10.0 + 5.0 * 5.0).sqrt();
    assert!(close(default.info.size, diagonal / 20.0, 1e-12));
}

#[test]
fn a_surface_that_is_not_closed_or_faces_inwards_is_refused_in_words() {
    let mut open = box_surface([10.0, 10.0, 10.0]);
    open.triangulation.triangles.pop();
    open.triangulation.faces.pop();
    let error = mesh_body(&open, &sizes(2.0), &MeshControl::new()).unwrap_err();
    assert_eq!(
        error,
        MeshError::Surface(
            "its surface cannot be meshed: it is not closed: 3 edges of its surface have a \
             triangle on one side only"
                .to_owned()
        )
    );
    let mut inwards = box_surface([10.0, 10.0, 10.0]);
    for triangle in &mut inwards.triangulation.triangles {
        triangle.swap(1, 2);
    }
    let error = mesh_body(&inwards, &sizes(2.0), &MeshControl::new()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "its surface cannot be meshed: its surface faces inwards"
    );
    let mut turned = box_surface([10.0, 10.0, 10.0]);
    turned.triangulation.triangles[0].swap(1, 2);
    let error = mesh_body(&turned, &sizes(2.0), &MeshControl::new()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("3 edges of its surface have triangles facing opposite ways"),
        "{error}"
    );
}

#[test]
fn a_cancelled_meshing_stops_in_words() {
    let control = MeshControl::new();
    control.cancel();
    let error = mesh_body(&box_surface([10.0, 10.0, 10.0]), &sizes(1.0), &control).unwrap_err();
    assert_eq!(error, MeshError::Cancelled);
    assert_eq!(error.to_string(), "the meshing was canceled");
}

/// Bodies meshed at the same time have a control each, so that each tells
/// its own step, and one cancel stops them all (mitcad#6747).
#[test]
fn a_cancel_reaches_the_control_of_every_body() {
    let run = MeshControl::new();
    let (first, second) = (run.for_body(), run.for_body());
    let surface = box_surface([10.0, 10.0, 10.0]);
    mesh_body(&surface, &sizes(5.0), &first).expect("meshes");
    assert_ne!(first.step(), second.step(), "the second has not begun");
    run.cancel();
    assert!(first.is_cancelled() && second.is_cancelled());
    assert!(run.for_body().is_cancelled(), "one made after it too");
    let error = mesh_body(&surface, &sizes(5.0), &second).unwrap_err();
    assert_eq!(error, MeshError::Cancelled);
}

#[test]
fn a_quarter_tube_keeps_its_curved_faces_and_edges() {
    let surface = quarter_tube(10.0, 20.0, 5.0, [2, 6, 1]);
    let body = mesh_body(&surface, &sizes(2.0), &MeshControl::new()).expect("meshes");
    body.mesh.validate(1).expect("a valid mesh");
    // Nodes on the cylinders' exact surfaces (the mesher may leave a node
    // short of it where moving it would spoil an element: then within a
    // thousandth of a millimetre).
    assert!(
        body.info.node_distance < 1e-3,
        "{}",
        body.info.node_distance
    );
    for node in face_nodes(&body.mesh, 0) {
        let p = body.mesh.nodes[node];
        assert!(close(p[0].hypot(p[1]), 10.0, 1e-4), "bore node {p:?}");
    }
    // The volume within the curved elements' error of the quarter tube's.
    let difference = body.info.volume_difference().expect("the body's volume");
    assert!(difference.abs() < 1e-3, "volume difference {difference}");
    assert_eq!(body.chains.len(), 12);
    assert_eq!(body.corners.len(), 8);
}

/// The bore declared a free-form face with a finer triangulation of the
/// tube as its reference: the boundary mid-edge nodes on it go onto the
/// reference, within its own distance from the cylinder.
#[test]
fn the_nodes_of_a_free_form_face_go_onto_its_reference() {
    let mut surface = quarter_tube(10.0, 20.0, 5.0, [2, 6, 1]);
    surface.surfaces[0] = FaceSurface::Other;
    let fine = quarter_tube(10.0, 20.0, 5.0, [2, 96, 4]);
    surface.reference = Some(fine.triangulation.clone());
    let body = mesh_body(&surface, &sizes(2.0), &MeshControl::new()).expect("meshes");
    body.mesh.validate(1).expect("a valid mesh");
    // The fine reference's chords lie within r (1 - cos(dθ / 2)) of the
    // cylinder.
    let sagitta = 10.0 * (1.0 - (FRAC_PI_2 / 96.0 / 2.0).cos());
    let coarse_sagitta = 10.0 * (1.0 - (FRAC_PI_2 / 6.0 / 2.0).cos());
    let bore: Vec<usize> = body
        .mesh
        .faces
        .iter()
        .filter(|f| f.face == 0)
        .flat_map(|f| {
            let element = &body.mesh.elements[f.element];
            mitcad_fea::mesh::TET10_FACES[f.local][3..]
                .iter()
                .map(|&l| element.nodes[l])
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(!bore.is_empty());
    let worst = bore
        .iter()
        .map(|&n| {
            let p = body.mesh.nodes[n];
            (p[0].hypot(p[1]) - 10.0).abs()
        })
        .fold(0.0, f64::max);
    assert!(
        worst <= sagitta * 1.01 + 1e-9,
        "the bore's mid nodes are up to {worst} off the cylinder (reference {sagitta}, start {coarse_sagitta})"
    );
    assert!(
        body.info.node_distance <= coarse_sagitta,
        "{}",
        body.info.node_distance
    );
}

/// A 30 x 10 x 10 box at 1.7 mm, a body of the comparison with the
/// reference mesher: its worst element stayed at a radius ratio of 0.4998
/// through every flip, split and smoothing, the reference's is 0.5244
/// (mitcad#5949). Its smallest dihedral angle no smaller either (28.98°):
/// raised by the radius ratio alone, the worst reached 0.5696 and that angle
/// 23.76°; with every place's own angles kept, 36.38° and 0.4367. The checks
/// also say where the worst ones lie.
#[test]
fn the_worst_element_of_a_box_is_no_worse_than_the_reference_meshers() {
    let surface = box_surface([30.0, 10.0, 10.0]);
    let body = mesh_body(&surface, &sizes(1.7), &MeshControl::new()).expect("meshes");
    let quality = &body.info.quality;
    let weakest = &body.info.weakest;
    assert!((3..=4).contains(&weakest.len()), "{weakest:?}");
    assert!(
        (weakest[0].radius_ratio - quality.min_radius_ratio).abs() < 1e-9,
        "{weakest:?}"
    );
    for w in weakest {
        assert_eq!(
            w.edges_inside + w.edges_on_face + w.edges_between_faces,
            6,
            "{w:?}"
        );
        assert_eq!(w.edges_kept_straight, 0, "{w:?}");
        assert_eq!((w.at.len(), w.off.as_slice()), (4, &[0.0; 4][..]), "{w:?}");
    }
    assert!(quality.min_radius_ratio > 0.5243, "{quality:?} {weakest:?}");
    assert!(quality.min_dihedral > 28.97, "{quality:?} {weakest:?}");
    assert!(body.info.poor.is_empty(), "{:?}", body.info.poor);
}

/// A body's own triangulation as `Triangulation` round trip: the
/// enclosed volume of a box.
#[test]
fn the_enclosed_volume_of_a_box_is_its_volume() {
    let surface = box_surface([3.0, 4.0, 5.0]);
    let t: &Triangulation = &surface.triangulation;
    assert!(close(t.enclosed_volume(), 60.0, 1e-12));
    assert!(close(t.diagonal(), (9.0f64 + 16.0 + 25.0).sqrt(), 1e-12));
}

fn support(name: &str, faces: &[u32], kind: SupportKind) -> Support {
    Support {
        name: name.to_owned(),
        selection: Selection::faces(faces),
        kind,
    }
}

/// A cantilever 100 x 10 x 10 meshed by the mesher, clamped at x = 0 and
/// loaded at its tip: the tip's mean deflection within 1 % of Timoshenko's
/// beam theory (F L³ / 3 E I + F L / κ G A), the wall carrying the load.
#[test]
fn a_cantilever_on_the_generated_mesh_is_within_one_percent_of_timoshenko() {
    let (force, length, width, height): (f64, f64, f64, f64) = (100.0, 100.0, 10.0, 10.0);
    let surface = box_surface([length, width, height]);
    let body = mesh_body(&surface, &sizes(2.5), &MeshControl::new()).expect("meshes");
    let mut setup = problem(body.mesh);
    setup.supports = vec![support("Wall", &[0], SupportKind::Fixed)];
    setup.loads = vec![Load {
        name: "Tip".to_owned(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0, 0.0, -force],
        },
    }];
    let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    let result = &solution.cases[0];
    let tip = face_nodes(&setup.mesh, 1);
    let deflection =
        -tip.iter().map(|&n| result.displacement[n][2]).sum::<f64>() / tip.len() as f64;
    let inertia = width * height.powi(3) / 12.0;
    let shear_modulus = E / (2.0 * (1.0 + NU));
    let kappa = 10.0 * (1.0 + NU) / (12.0 + 11.0 * NU);
    let expected = force * length.powi(3) / (3.0 * E * inertia)
        + force * length / (kappa * shear_modulus * width * height);
    assert!(
        close(deflection, expected, 0.01),
        "tip deflection {deflection}, Timoshenko {expected}"
    );
    let reaction = result.reactions[0].force;
    assert!(close(reaction[2], force, 1e-8), "wall force {reaction:?}");
}

/// Lamé's thick tube under internal pressure in plane strain on the
/// mesher's quarter tube (frictionless cuts and ends): the bore's radial
/// displacement within 1 %, the hoop stress there within 3 %.
#[test]
fn lames_tube_on_the_generated_mesh() {
    let (inner, outer, pressure) = (10.0, 20.0, 100.0);
    let surface = quarter_tube(inner, outer, 5.0, [2, 6, 1]);
    let body = mesh_body(&surface, &sizes(1.5), &MeshControl::new()).expect("meshes");
    let mut setup = problem(body.mesh);
    setup.supports = vec![
        support("Symmetry", &[2, 3], SupportKind::Frictionless),
        support("Ends", &[4, 5], SupportKind::Frictionless),
    ];
    setup.loads = vec![Load {
        name: "Bore".to_owned(),
        kind: LoadKind::Pressure {
            faces: vec![0],
            pressure,
        },
    }];
    let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    let result = &solution.cases[0];
    let a = pressure * inner * inner / (outer * outer - inner * inner);
    let b = a * outer * outer;
    let hoop = a + b / (inner * inner);
    let radial = a - b / (inner * inner);
    let expected_u = inner / E * (1.0 + NU) * ((1.0 - NU) * hoop - NU * radial);
    let stress = result.nodal_stress(&setup.mesh);
    let bore = face_nodes(&setup.mesh, 0);
    let (mut u_sum, mut hoop_sum) = (0.0, 0.0);
    for &node in &bore {
        let x = setup.mesh.nodes[node];
        let r = x[0].hypot(x[1]);
        let e_r = [x[0] / r, x[1] / r, 0.0];
        let e_t = [-e_r[1], e_r[0], 0.0];
        let u = result.displacement[node];
        let u_r = u[0] * e_r[0] + u[1] * e_r[1];
        assert!(
            close(u_r, expected_u, 0.01),
            "node {node}: radial {u_r}, Lamé {expected_u}"
        );
        let m = stress[node].matrix();
        let s_t = (0..3)
            .map(|i| (0..3).map(|j| e_t[i] * m[3 * i + j] * e_t[j]).sum::<f64>())
            .sum::<f64>();
        u_sum += u_r;
        hoop_sum += s_t;
    }
    let mean_hoop = hoop_sum / bore.len() as f64;
    assert!(
        close(mean_hoop, hoop, 0.03),
        "hoop stress {mean_hoop}, Lamé {hoop}"
    );
    assert!(close(u_sum / bore.len() as f64, expected_u, 0.01));
    // The pressure's total on the quarter bore balances the supports.
    let total: f64 = result.reactions.iter().map(|r| r.force[0]).sum();
    assert!(
        close(-total, pressure * inner * 5.0, 1e-6),
        "reactions {total}"
    );
}
