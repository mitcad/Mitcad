// SPDX-License-Identifier: MIT
//! Square plates under uniform pressure, MITC4 shells against the plate
//! theories: a thin simply supported plate (Kirchhoff, Navier's series),
//! a thick one (Mindlin: Navier's series with the shear term), a thin
//! clamped one (Timoshenko and Woinowsky-Krieger's 0.00126 q a⁴ / D),
//! each converging as the mesh is refined; the bending stress on both
//! faces.

use mitcad_fea::{ShellBody, ShellElement, StructuralLoad, StructuralProblem, StructuralSupport};

use crate::common::{E, NU, relative, shear_modulus, solve, steel};

/// An `a` by `a` plate of `n` by `n` elements in the XY plane, its top
/// facing +Z; also its nodes' grid indices.
fn plate(a: f64, thickness: f64, n: usize) -> StructuralProblem {
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        shell_bodies: vec![ShellBody {
            name: "Plate".to_owned(),
            material: 0,
            thickness,
        }],
        ..StructuralProblem::default()
    };
    for j in 0..=n {
        for i in 0..=n {
            problem
                .nodes
                .push([a * i as f64 / n as f64, a * j as f64 / n as f64, 0.0]);
        }
    }
    let index = |i: usize, j: usize| i + (n + 1) * j;
    for j in 0..n {
        for i in 0..n {
            problem.shells.push(ShellElement {
                nodes: [
                    index(i, j),
                    index(i + 1, j),
                    index(i + 1, j + 1),
                    index(i, j + 1),
                ],
                body: 0,
            });
        }
    }
    problem
}

/// Simple supports (w held, the rotation that tilts the edge held, the
/// in-plane displacements held) or clamps on every edge, and a pressure.
fn load_plate(problem: &mut StructuralProblem, a: f64, clamped: bool, pressure: f64) {
    let edge = |p: f64| p.abs() < 1e-9 || (p - a).abs() < 1e-9;
    let mut x_edges = Vec::new();
    let mut y_edges = Vec::new();
    for (i, p) in problem.nodes.iter().enumerate() {
        if edge(p[0]) {
            x_edges.push(i);
        }
        if edge(p[1]) {
            y_edges.push(i);
        }
    }
    let support = |name: &str, nodes: Vec<usize>, rotation: usize| {
        let mut values = [Some(0.0), Some(0.0), Some(0.0), None, None, None];
        if clamped {
            values = [Some(0.0); 6];
        } else {
            values[3 + rotation] = Some(0.0);
        }
        StructuralSupport::Nodes {
            name: name.to_owned(),
            nodes,
            values,
        }
    };
    // An edge along Y (x = 0 or a) holds the rotation about X.
    problem.supports = vec![
        support("Edges along Y", x_edges, 0),
        support("Edges along X", y_edges, 1),
    ];
    problem.loads = vec![StructuralLoad::ShellPressure {
        name: "Pressure".to_owned(),
        elements: (0..problem.shells.len()).collect(),
        pressure,
    }];
}

/// Navier's series for a simply supported square plate's centre: the
/// deflection (Kirchhoff's, plus Mindlin's shear term when `shear`) and
/// the bending moment M_x.
fn navier(a: f64, thickness: f64, pressure: f64, shear: bool) -> (f64, f64) {
    let pi = std::f64::consts::PI;
    let d = E * thickness.powi(3) / (12.0 * (1.0 - NU * NU));
    let gt = 5.0 / 6.0 * shear_modulus(NU) * thickness;
    let (mut w, mut mx) = (0.0, 0.0);
    for m in (1..400).step_by(2) {
        for n in (1..400).step_by(2) {
            let (mf, nf) = (m as f64, n as f64);
            let q = 16.0 * pressure / (pi * pi * mf * nf);
            let (alpha, beta) = (mf * pi / a, nf * pi / a);
            let lambda2 = alpha * alpha + beta * beta;
            let sign = ((mf * pi / 2.0).sin()) * ((nf * pi / 2.0).sin());
            let bending = q / (d * lambda2 * lambda2);
            w += sign * (bending + if shear { q / (gt * lambda2) } else { 0.0 });
            mx += sign * d * bending * (alpha * alpha + NU * beta * beta);
        }
    }
    (w, mx)
}

fn centre_deflection(n: usize, a: f64, thickness: f64, clamped: bool, pressure: f64) -> (f64, f64) {
    let mut problem = plate(a, thickness, n);
    load_plate(&mut problem, a, clamped, pressure);
    let solution = solve(&problem);
    let case = &solution.cases[0];
    let centre = n / 2 + (n + 1) * (n / 2);
    let stress = case.shell_node_stress(&problem)[centre].expect("a shell node");
    (-case.nodes[centre][2], stress[0].0[0])
}

/// A thin plate (a / t = 100): the centre's deflection within 1 % of
/// Kirchhoff's on 16 × 16 elements, the error falling with the mesh;
/// the bottom face's stress 6 M / t² within 3 %, the top's its opposite.
#[test]
fn thin_simply_supported_plate() {
    let (a, t, p): (f64, f64, f64) = (1000.0, 10.0, 0.01);
    let (expected, moment) = navier(a, t, p, false);
    let errors: Vec<f64> = [4, 8, 16]
        .iter()
        .map(|&n| relative(centre_deflection(n, a, t, false, p).0, expected))
        .collect();
    assert!(errors[2] < 0.01, "errors {errors:?}");
    assert!(
        errors[0] > errors[1] && errors[1] > errors[2],
        "errors {errors:?}"
    );
    let mut problem = plate(a, t, 16);
    load_plate(&mut problem, a, false, p);
    let solution = solve(&problem);
    let centre = 8 + 17 * 8;
    let stress = solution.cases[0].shell_node_stress(&problem)[centre].expect("a shell node");
    let nominal = 6.0 * moment / (t * t);
    assert!(
        relative(stress[0].0[0], nominal) < 0.03,
        "bottom stress {} against {nominal}",
        stress[0].0[0]
    );
    assert!(relative(stress[1].0[0], -nominal) < 0.03);
    // The edges carry the pressure.
    let total: f64 = solution.cases[0].reactions.iter().map(|r| r.force[2]).sum();
    assert!(relative(total, p * a * a) < 1e-9, "reactions {total}");
}

/// A thick plate (a / t = 5): within 1 % of Mindlin's deflection, which
/// lies well above Kirchhoff's (the shear); the error falling with the
/// mesh.
#[test]
fn thick_simply_supported_plate() {
    let (a, t, p): (f64, f64, f64) = (1000.0, 200.0, 1.0);
    let (mindlin, _) = navier(a, t, p, true);
    let (kirchhoff, _) = navier(a, t, p, false);
    assert!(mindlin > 1.1 * kirchhoff);
    let errors: Vec<f64> = [4, 8, 16]
        .iter()
        .map(|&n| relative(centre_deflection(n, a, t, false, p).0, mindlin))
        .collect();
    assert!(errors[2] < 0.01, "errors {errors:?}");
    assert!(errors[0] > errors[2], "errors {errors:?}");
}

/// A thin clamped plate: 0.00126532 q a⁴ / D within 1 %.
#[test]
fn thin_clamped_plate() {
    let (a, t, p): (f64, f64, f64) = (1000.0, 10.0, 0.01);
    let d = E * t.powi(3) / (12.0 * (1.0 - NU * NU));
    let expected = 0.001_265_32 * p * a.powi(4) / d;
    let errors: Vec<f64> = [4, 8, 16]
        .iter()
        .map(|&n| relative(centre_deflection(n, a, t, true, p).0, expected))
        .collect();
    assert!(errors[2] < 0.01, "errors {errors:?}");
    assert!(errors[0] > errors[2], "errors {errors:?}");
}

/// A plate turned out of the XY plane gives the same deflection along
/// its normal: the element does not depend on its placement.
#[test]
fn turned_plate() {
    let (a, t, p): (f64, f64, f64) = (1000.0, 10.0, 0.01);
    let mut problem = plate(a, t, 8);
    load_plate(&mut problem, a, true, p);
    let flat = solve(&problem).cases[0].nodes[4 + 9 * 4][2];
    // Turn everything about X by 40°: z' = y sin + z cos.
    let (s, c) = 40f64.to_radians().sin_cos();
    for node in &mut problem.nodes {
        let (y, z) = (node[1], node[2]);
        *node = [node[0], c * y - s * z, s * y + c * z];
    }
    let solution = solve(&problem);
    let u = solution.cases[0].nodes[4 + 9 * 4];
    let along_normal = -s * u[1] + c * u[2];
    assert!(
        relative(along_normal, flat) < 1e-9,
        "{along_normal} against {flat}"
    );
}
