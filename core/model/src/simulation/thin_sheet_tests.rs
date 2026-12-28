// SPDX-License-Identifier: MIT
//! Thin sheet on the mesher's own mesh of the default size (mitcad#6634): a
//! 200 mm square of steel sheet, simply supported all round and pushed along
//! one side. Its critical stress is Bryan's (1891), `4 π² D / (b² t)`, and
//! its first frequency Kirchhoff's, `(π / b²) √(D / ρt)`, with `D = E t³ /
//! 12 (1 − ν²)`.
//!
//! A quarter of it on its two planes of symmetry, as the first shape is the
//! same in all four. A mesh errs upward (Rayleigh and Ritz), so nothing may
//! lie below but what the plate's theory leaves out ([`BELOW`]). The upper
//! bounds are a program's apart, on an even mesh whose elements are longer
//! (squares cut along 20.2 mm, every cut the stiffest way) than any of the
//! mesher's, which splits what is longer than 4/3 of the size, 18.9 mm. Most
//! of the mesher's are much shorter: it refines an element flat across the
//! wall until its circumscribed radius is half the size, then puts up to
//! 1 000 more points on the sheet's faces, where that opens the flat angles.

use std::f64::consts::PI;

use mitcad_fea::mesh::TET10_EDGES;
use mitcad_fea::{
    BodySetup, BucklingSettings, Control, Load, LoadKind, Mesh, ModalSettings, ModeRequest,
    Selection, SolverSettings, StaticProblem, Support, SupportKind, quality, solve_buckling,
    solve_modal,
};
use mitcad_vec3 as v3;

use super::mesher;
use super::tests::{box_analysis, steel};

const SIDE: f64 = 200.0;

/// How far below the plate's theory the first frequency and the critical
/// stress of the solid may lie (shares).
///
/// The shear through the thickness is worth 0.06 % of the stiffness here
/// (Mindlin) and the sides' freedom to turn along themselves 0.9 % (`4 · 0.315
/// t (1 − ν) / b`, as at a flat bar's edges in torsion): half a percent of the
/// frequency.
///
/// The critical stress has more. The supports hold the sides' whole height, so
/// the push squeezes the pushed side against them, by `ν σ` through the
/// thickness. No plate has that stress; the side leans as it buckles, and the
/// squeeze leans with it and pushes on. One element through the sheet spreads
/// it over a third of an element: 1.9 to 3.7 % of the critical stress on meshes
/// of 8 to 17 mm in the program apart, which without that stress lies 0.5 to
/// 4.7 % above the theory and with it from 1.7 % below to 1.5 % above.
const BELOW: [f64; 2] = [0.015, 0.02];

/// The mesher's mesh of a square of the sheet, `side` long, at the size a
/// study gives the whole sheet by itself: a twentieth of its box's diagonal.
fn meshed(side: f64, thickness: f64) -> Mesh {
    let size = (2.0 * SIDE * SIDE + thickness * thickness).sqrt() / 20.0;
    let body = box_analysis([side, side, thickness], size);
    let (mesh, _) =
        mesher::mesh_analysis_body(&body, &mitcad_tetmesh::MeshControl::new()).expect("meshes");
    mesh.mesh
}

/// Whether a sheet's mesh is said to be thin for its elements, and the share
/// of its volume in elements over 8 times as long (the mean of their edges)
/// as the sheet is thick.
fn said_and_long(mesh: &Mesh, thickness: f64) -> (bool, f64) {
    let (mut long, mut whole) = (0.0, 0.0);
    for tet in &mesh.elements {
        let [a, b, c, d] = [0, 1, 2, 3].map(|k| mesh.nodes[tet.nodes[k]]);
        let own = v3::dot(v3::sub(b, a), v3::cross(v3::sub(c, a), v3::sub(d, a))).abs();
        let edges: f64 = TET10_EDGES
            .iter()
            .map(|&[p, q]| v3::distance(mesh.nodes[tet.nodes[p]], mesh.nodes[tet.nodes[q]]))
            .sum();
        whole += own;
        if edges / 6.0 > 8.0 * thickness {
            long += own;
        }
    }
    (!quality::thin_for_elements(mesh).is_empty(), long / whole)
}

/// How much too high the first frequency and the critical stress of the
/// sheet come out (shares), by a quarter's `mesh`.
fn too_high(mesh: Mesh, thickness: f64) -> (f64, f64) {
    // The box's faces: x = 0, x = 100, y = 0, y = 100, z = 0, z = t.
    let setup = StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Sheet".to_owned(),
            material: 0,
        }],
        materials: vec![steel()],
        supports: vec![
            Support {
                name: "Symmetry".to_owned(),
                selection: Selection::faces(&[0, 2]),
                kind: SupportKind::Frictionless,
            },
            Support {
                name: "Sides".to_owned(),
                selection: Selection::faces(&[1, 3]),
                kind: SupportKind::Displacement {
                    axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                    values: [None, None, Some(0.0)],
                },
            },
        ],
        loads: vec![Load {
            name: "Push".to_owned(),
            kind: LoadKind::Pressure {
                faces: vec![1],
                pressure: 1.0,
            },
        }],
        ..StaticProblem::default()
    };
    let solver = SolverSettings::default();
    let modes = solve_modal(
        &setup,
        &ModalSettings {
            modes: ModeRequest::Lowest(1),
            prestress: None,
        },
        &solver,
        &Control::none(),
    )
    .expect("the frequencies");
    let buckles = solve_buckling(
        &setup,
        &BucklingSettings {
            modes: 1,
            load_case: 0,
        },
        &solver,
        &Control::none(),
    )
    .expect("the multipliers");
    let steel = steel();
    let (e, nu, rho) = (
        steel.youngs_modulus.unwrap(),
        steel.poisson_ratio.unwrap(),
        steel.density.unwrap(),
    );
    let stiffness = e * thickness.powi(3) / (12.0 * (1.0 - nu * nu));
    let frequency = PI / (SIDE * SIDE) * (stiffness / (rho * thickness)).sqrt();
    // The multiplier of 1 MPa.
    let critical = 4.0 * PI * PI * stiffness / (SIDE * SIDE * thickness);
    (
        modes.summary.modes[0].frequency() / frequency - 1.0,
        buckles.summary.modes[0].eigenvalue / critical - 1.0,
    )
}

/// 2 mm: the size is seven times the thickness, so nothing is said. 1 mm:
/// fourteen times, but how long the elements are is the mesher's own choice:
/// it is said unless hardly any is over 8 times the thickness.
#[test]
fn a_thin_sheet_on_the_default_mesh() {
    for (thickness, most) in [(2.0, [0.022, 0.015]), (1.0, [0.071, 0.115])] {
        let mesh = meshed(SIDE / 2.0, thickness);
        let (said, long) = said_and_long(&mesh, thickness);
        let (frequency, critical) = too_high(mesh, thickness);
        let found = format!(
            "{thickness} mm: frequency {frequency}, critical stress {critical}, \
             long elements {long}, said {said}"
        );
        assert!((-BELOW[0]..most[0]).contains(&frequency), "{found}");
        assert!((-BELOW[1]..most[1]).contains(&critical), "{found}");
        assert!(said || long <= 0.1, "{found}");
        assert!(!said || thickness < 2.0, "{found}");
    }
}

/// The whole sheet at 0.5 mm: 28 times the thickness by its size, and long
/// for the wall also as the mesher refines it (2 000 triangles on each face
/// would still have edges of over 6 mm). It is said.
#[test]
fn a_sheet_far_thinner_than_its_elements_is_said() {
    let (said, long) = said_and_long(&meshed(SIDE, 0.5), 0.5);
    assert!(said && long > 0.1, "long elements {long}, said {said}");
}
