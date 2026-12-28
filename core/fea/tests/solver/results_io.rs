// SPDX-License-Identifier: MIT
//! Solved results kept and shown (mitcad#1335): the results file of the
//! cache read back the same and damaged files refused, probes at points of
//! the mesh, and the fields drawn on it.

use crate::support;

use mitcad_fea::probe::{locate, values_at};
use mitcad_fea::store::{BLOCK, StoredResults, decode, encode, encode_to};
use mitcad_fea::{
    BodySetup, Control, FeaError, Load, LoadKind, Material, Selection, SolverSettings,
    StaticProblem, Support, SupportKind, solve_static,
};
use support::block;

/// A bar held by three symmetry planes and pulled by 50 MPa: uniform
/// stress, linear displacement.
fn solved() -> StoredResults {
    let mesh = block([20.0, 10.0, 10.0], [2, 1, 1]);
    let plane = |name: &str, face| Support {
        name: name.to_string(),
        selection: Selection::faces(&[face]),
        kind: SupportKind::Frictionless,
    };
    let problem = StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Bar".to_string(),
            material: 0,
        }],
        materials: vec![Material {
            name: "Steel".to_string(),
            youngs_modulus: Some(210_000.0),
            poisson_ratio: Some(0.3),
            density: None,
            yield_strength: None,
        }],
        supports: vec![plane("X", 0), plane("Y", 2), plane("Z", 4)],
        loads: vec![Load {
            name: "Pull".to_string(),
            kind: LoadKind::Pressure {
                faces: vec![1],
                pressure: -50.0,
            },
        }],
        load_cases: Vec::new(),
        contacts: Vec::new(),
    };
    let solution =
        solve_static(&problem, &SolverSettings::default(), &Control::none()).expect("solves");
    StoredResults {
        key: "k1".to_string(),
        mesh: problem.mesh,
        bodies: vec!["Bar".to_string()],
        mesh_info: r#"{"bodies":[{"name":"Bar","elements":4}]}"#.to_string(),
        solution,
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: None,
        topology: None,
        printed: None,
        vibration: None,
        impact: None,
    }
}

#[test]
fn results_file_round_trip() {
    let results = solved();
    let bytes = encode(&results);
    assert_eq!(decode(&bytes).expect("reads"), results);
    // Cut short anywhere, or changed in its magic or version: refused.
    for cut in [0, 5, 20, bytes.len() / 2, bytes.len() - 1] {
        assert!(
            matches!(decode(&bytes[..cut]), Err(FeaError::Damaged(_))),
            "cut at {cut}"
        );
    }
    let mut wrong = bytes.clone();
    wrong[0] = b'X';
    assert!(matches!(decode(&wrong), Err(FeaError::Damaged(_))));
    let mut newer = bytes.clone();
    newer[9] = 99;
    match decode(&newer) {
        Err(FeaError::Damaged(text)) => assert!(text.contains("version 99"), "{text}"),
        other => panic!("{other:?}"),
    }
    let mut longer = bytes;
    longer.push(0);
    assert!(matches!(decode(&longer), Err(FeaError::Damaged(_))));
}

/// A large file comes in blocks, and none comes after a refused one: a
/// cancel is looked at between two of them (mitcad#6426).
#[test]
fn a_results_file_is_made_in_blocks() {
    let mut results = solved();
    results.mesh_info = "x".repeat(200);
    let node = results.mesh.nodes[0];
    results.mesh.nodes.resize(3 * BLOCK / 24, node);
    let mut blocks = Vec::new();
    encode_to(&results, &mut |block| {
        blocks.push(block.to_vec());
        Ok(())
    })
    .expect("every block is taken");
    assert!(blocks.len() >= 4, "{} blocks", blocks.len());
    assert!(blocks.iter().all(|b| b.len() < BLOCK + 256));
    assert_eq!(blocks.concat(), encode(&results));

    let mut given = 0;
    let refused = encode_to(&results, &mut |_| {
        given += 1;
        if given == 2 {
            Err(std::io::Error::other("stopped"))
        } else {
            Ok(())
        }
    });
    assert_eq!(
        refused.expect_err("the second is refused").to_string(),
        "stopped"
    );
    assert_eq!(given, 2);
}

/// A modal analysis' values (mitcad#3276) read back the same; a file
/// whose modes and shapes differ in number is refused.
#[test]
fn results_file_with_modes_round_trip() {
    use mitcad_fea::{EigenKind, EigenSummary, ModeInfo};
    let mut results = solved();
    results.eigen = Some(EigenSummary {
        kind: EigenKind::Modal,
        modes: vec![ModeInfo {
            eigenvalue: 1.25e7,
            rigid: false,
            participation: [0.1, -0.2, 0.3, 4.0, -5.0, 6.0],
            effective_mass: [0.01, 0.04, 0.09, 16.0, 25.0, 36.0],
        }],
        total_mass: [1.0, 1.0, 1.0, 100.0, 200.0, 300.0],
        centre: [1.0, 2.0, 3.0],
        load_case: Some("Preload".to_string()),
        stress: Vec::new(),
    });
    let bytes = encode(&results);
    assert_eq!(decode(&bytes).expect("reads"), results);
    for cut in [bytes.len() - 1, bytes.len() - 20] {
        assert!(matches!(decode(&bytes[..cut]), Err(FeaError::Damaged(_))));
    }
    let mut two_modes = results.clone();
    if let Some(eigen) = &mut two_modes.eigen {
        eigen.modes.push(eigen.modes[0].clone());
    }
    match decode(&encode(&two_modes)) {
        Err(FeaError::Damaged(text)) => assert!(text.contains("modes"), "{text}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn probe_inside_and_outside() {
    let results = solved();
    let case = &results.solution.cases[0];
    let point = [13.0, 4.0, 7.0];
    let location = locate(&results.mesh, point).expect("inside the bar");
    let values = values_at(&results.mesh, case, location);
    let strain = 50.0 / 210_000.0;
    let expected = [
        strain * point[0],
        -0.3 * strain * point[1],
        -0.3 * strain * point[2],
    ];
    for (k, want) in expected.iter().enumerate() {
        assert!((values.displacement[k] - want).abs() < 1e-9, "{values:?}");
    }
    assert!((values.stress.0[0] - 50.0).abs() < 1e-6);
    assert!((values.strain.0[0] - strain).abs() < 1e-12);
    assert_eq!(locate(&results.mesh, [30.0, 5.0, 5.0]), None);
}

/// The bar's other quantities (mitcad#5178): its stress components, the
/// middle principal stress, the strains (the shear ones engineering), the
/// equivalent strain, an iso-surface across it and its outline.
#[test]
fn components_strains_iso_surfaces_and_the_outline() {
    use mitcad_fea::iso::{area, iso_surface};
    use mitcad_fea::surface::{Quantity, drawn_places, node_values, outline, surface_field};
    let results = solved();
    let mesh = &results.mesh;
    let case = &results.solution.cases[0];
    let near = |field: &mitcad_fea::surface::SurfaceField, value: f64| {
        (field.min - value).abs() < 1e-6 && (field.max - value).abs() < 1e-6
    };
    let named = |name: &str| Quantity::named(name).expect(name);
    // Pulled along X by 50 MPa: σxx 50, the rest 0.
    assert!(near(
        &surface_field(mesh, case, named("stress_xx"), 0.0),
        50.0
    ));
    assert!(near(
        &surface_field(mesh, case, named("stress_yy"), 0.0),
        0.0
    ));
    assert!(near(
        &surface_field(mesh, case, named("stress_zx"), 0.0),
        0.0
    ));
    assert!(near(
        &surface_field(mesh, case, named("mid_principal"), 0.0),
        0.0
    ));
    // εxx = σ/E, εyy = −ν σ/E, no shear; the equivalent strain of a
    // uniaxial stress is ⅔ (1 + ν) εxx.
    let strain = 50.0 / 210_000.0;
    let field = |name: &str| surface_field(mesh, case, named(name), 0.0);
    let close = |f: &mitcad_fea::surface::SurfaceField, value: f64| {
        (f.min - value).abs() < 1e-9 && (f.max - value).abs() < 1e-9
    };
    assert!(close(&field("strain_xx"), strain));
    assert!(close(&field("strain_yy"), -0.3 * strain));
    assert!(close(&field("strain_xy"), 0.0));
    assert!(close(&field("equivalent_strain"), 2.0 / 3.0 * 1.3 * strain));
    assert_eq!(named("strain_zx").unit(), "");
    assert_eq!(named("stress_xy").unit(), "MPa");
    assert_eq!(Quantity::named("stress_xz"), None);
    // The displacement along X is strain × x: its iso-surface at x = 7.5
    // is the bar's 10 × 10 mm cross-section.
    let values = node_values(mesh, case, Quantity::DisplacementComponent(0));
    let places = drawn_places(mesh, None, 0.0);
    let cut = iso_surface(mesh, &values, &places, strain * 7.5);
    assert!((area(&cut) - 100.0).abs() < 1e-6, "{}", area(&cut));
    assert!(cut.iter().flatten().all(|p| (p[0] - 7.5).abs() < 1e-6));
    // The block's outline: its twelve edges, cut where the nodes lie
    // (every segment along an edge of the box).
    let lines = outline(&surface_field(mesh, case, Quantity::VonMises, 0.0), 30.0);
    let length: f64 = lines
        .iter()
        .map(|[a, b]| mitcad_vec3::distance(*a, *b))
        .sum();
    assert!(
        (length - 4.0 * (20.0 + 10.0 + 10.0)).abs() < 1e-6,
        "{length}"
    );
}
