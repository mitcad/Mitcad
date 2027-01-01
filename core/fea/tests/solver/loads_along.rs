// SPDX-License-Identifier: MIT
//! The loads of a body that turns or flies (mitcad#6074): rotation against the
//! closed form of a spinning disk (Timoshenko and Goodier, "Theory of
//! Elasticity", 3rd ed. 1970, article 32), and the load along blades keeping
//! every strip's force and moment on meshes that do not follow the strips.

use crate::support;

use std::f64::consts::PI;

use mitcad_fea::loads::nodal_forces;
use mitcad_fea::{
    AlongPart, Axis, BodySetup, Control, FeaError, LineStrip, Load, LoadKind, LoadLine, Material,
    Mesh, Selection, SolverSettings, StaticProblem, Support, SupportKind, solve_static,
};
use mitcad_vec3::{self as v3, Vec3};
use support::{MidNodes, block, face_nodes, mapped, tube};

const E: f64 = 210_000.0;
const NU: f64 = 0.3;
/// Steel, tonnes per cubic millimeter.
const RHO: f64 = 7.85e-9;

fn problem(mesh: Mesh, supports: &[(&str, &[u32])], kind: LoadKind) -> StaticProblem {
    StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Body".to_string(),
            material: 0,
        }],
        materials: vec![Material {
            name: "Steel".to_string(),
            youngs_modulus: Some(E),
            poisson_ratio: Some(NU),
            density: Some(RHO),
            yield_strength: None,
        }],
        supports: supports
            .iter()
            .map(|(name, faces)| Support {
                name: name.to_string(),
                selection: Selection::faces(faces),
                kind: SupportKind::Frictionless,
            })
            .collect(),
        loads: vec![load(kind)],
        ..StaticProblem::default()
    }
}

fn load(kind: LoadKind) -> Load {
    Load {
        name: "Turning".to_string(),
        kind,
    }
}

fn about_z(speed: f64) -> LoadKind {
    LoadKind::Rotation {
        axis: Axis {
            origin: [0.0; 3],
            direction: [0.0, 0.0, 2.0],
        },
        speed,
    }
}

fn close(value: f64, expected: f64, share: f64, what: &str) {
    assert!(
        (value - expected).abs() <= share * expected.abs(),
        "{what}: {value}, expected {expected}"
    );
}

/// A thin disk with a hole: the hoop stress is largest at the hole,
/// `(3 + ν)/4 · ρ ω² (b² + (1 − ν)/(3 + ν) · a²)`.
#[test]
fn a_spinning_disk() {
    let (inner, outer, speed) = (10.0, 40.0, 2000.0);
    let setup = problem(
        tube(inner, outer, PI / 2.0, 1.0, [24, 10, 1]),
        &[("Symmetry", &[2, 3]), ("Bottom", &[4])],
        about_z(speed),
    );
    let solution =
        solve_static(&setup, &SolverSettings::default(), &Control::none()).expect("solves");
    let result = &solution.cases[0];
    let hoop = (3.0 + NU) / 4.0
        * RHO
        * speed
        * speed
        * (outer * outer + (1.0 - NU) / (3.0 + NU) * inner * inner);
    let stress = result.nodal_stress(&setup.mesh);
    for node in face_nodes(&setup.mesh, 0) {
        let x = setup.mesh.nodes[node];
        let around = [-x[1] / inner, x[0] / inner, 0.0];
        let m = stress[node].matrix();
        let at_hole: f64 = (0..9).map(|k| around[k / 3] * m[k] * around[k % 3]).sum();
        close(at_hole, hoop, 0.03, "the hole's hoop stress");
        // The hole has no radial stress: it widens by σ a / E.
        let u = result.displacement[node];
        close(
            (u[0] * x[0] + u[1] * x[1]) / inner,
            hoop * inner / E,
            0.01,
            "the hole's growth",
        );
    }
}

/// Two blades of a bar through the axis (Z), `count` strips each from
/// radius 5 to 50, with forces and moments that differ from strip to strip.
fn two_blades(count: usize) -> Vec<LoadLine> {
    let step = 45.0 / count as f64;
    [1.0, -1.0]
        .map(|way| LoadLine {
            origin: [0.0; 3],
            direction: [way, 0.0, 0.0],
            about: Some([0.0, 0.0, 1.0]),
            strips: (0..count)
                .map(|k| {
                    let from = 5.0 + step * k as f64;
                    let middle = from + step / 2.0;
                    LineStrip {
                        from,
                        to: from + step,
                        point: [way * middle, 1.5 * way, 0.4],
                        force: [0.01 * middle, -0.1 * way * middle, 0.3 * middle],
                        moment: [0.2 * middle * way, 0.0, 0.05 * middle],
                    }
                })
                .collect(),
        })
        .to_vec()
}

/// The sum of forces at places and of their moments about the origin.
fn total(forces: impl Iterator<Item = (Vec3, Vec3)>) -> (Vec3, Vec3) {
    forces.fold(([0.0; 3], [0.0; 3]), |(force, moment), (place, f)| {
        (v3::add(force, f), v3::add(moment, v3::cross(place, f)))
    })
}

/// The load along the blades on a mesh of the bar, 100 × 10 × 2 about the
/// axis: twisted, so that its faces are curved and follow no strip.
fn twisted(n: [usize; 3]) -> Mesh {
    mapped(n, MidNodes::Mapped, |p| {
        let x = 100.0 * p[0] - 50.0;
        let (y, z) = (10.0 * p[1] - 5.0, 2.0 * p[2] - 1.0);
        let (s, c) = (0.01 * x).sin_cos();
        [x, c * y - s * z, s * y + c * z]
    })
}

const ALL: [u32; 6] = [0, 1, 2, 3, 4, 5];

fn along(lines: Vec<LoadLine>) -> LoadKind {
    LoadKind::Along {
        parts: vec![AlongPart {
            faces: ALL.to_vec(),
            lines,
        }],
    }
}

/// No density is asked for by a load that needs none.
fn none(_: usize) -> Result<f64, FeaError> {
    Err(FeaError::Material("density asked for".to_string()))
}

#[test]
fn strips_keep_their_force_and_moment_on_any_mesh() {
    for n in [[7, 1, 1], [16, 3, 1], [40, 4, 2]] {
        for count in [3, 17, 60] {
            let mesh = twisted(n);
            let lines = two_blades(count);
            let (force, moment) = {
                let strips = lines.iter().flat_map(|line| &line.strips);
                let (force, about) = total(strips.clone().map(|s| (s.point, s.force)));
                (force, strips.fold(about, |sum, s| v3::add(sum, s.moment)))
            };
            let forces = nodal_forces(&mesh, &load(along(lines)), &none).expect("a load");
            let (f, m) = total(mesh.nodes.iter().copied().zip(forces));
            let size = v3::norm(force);
            assert!(
                v3::distance(f, force) < 1e-9 * size,
                "{n:?}, {count} strips: force {f:?} of {force:?}"
            );
            assert!(
                v3::distance(m, moment) < 1e-9 * 50.0 * size,
                "{n:?}, {count} strips: moment {m:?} of {moment:?}"
            );
        }
    }
}

/// Each blade carries its own load, and the hub none.
#[test]
fn a_blade_carries_only_its_own_strips() {
    let mesh = twisted([40, 4, 2]);
    let mut lines = two_blades(9);
    for strip in &mut lines[1].strips {
        strip.force = [0.0; 3];
        strip.moment = [0.0; 3];
    }
    let forces = nodal_forces(&mesh, &load(along(lines)), &none).expect("a load");
    let mut loaded = 0;
    for (place, force) in mesh.nodes.iter().zip(forces) {
        // The elements end at x = 0. Those at the axis reach 3.6 from it.
        if place[0] < -1e-9 || place[0].hypot(place[1]) < 1.4 {
            assert_eq!(force, [0.0; 3], "at {place:?}");
        } else {
            loaded += usize::from(force != [0.0; 3]);
        }
    }
    assert!(loaded > 100, "{loaded} nodes loaded");
}

/// A wing's line without an axis: slabs across the span.
#[test]
fn a_line_without_an_axis_measures_along_itself() {
    let mesh = block([100.0, 20.0, 4.0], [20, 4, 1]);
    let strips: Vec<LineStrip> = (0..10)
        .map(|k| LineStrip {
            from: 10.0 * f64::from(k),
            to: 10.0 * f64::from(k + 1),
            point: [10.0 * f64::from(k) + 5.0, 5.0, 2.0],
            force: [0.0, 0.0, 100.0 - 10.0 * f64::from(k)],
            moment: [0.0, 3.0, 0.0],
        })
        .collect();
    let (force, moment) = total(strips.iter().map(|s| (s.point, s.force)));
    let wing = LoadLine {
        origin: [0.0; 3],
        direction: [3.0, 0.0, 0.0],
        about: None,
        strips,
    };
    let forces = nodal_forces(&mesh, &load(along(vec![wing])), &none).expect("a load");
    let (f, m) = total(mesh.nodes.iter().copied().zip(forces));
    assert!(v3::distance(f, force) < 1e-8, "{f:?} of {force:?}");
    let moment = v3::add(moment, [0.0, 30.0, 0.0]);
    assert!(v3::distance(m, moment) < 1e-6, "{m:?} of {moment:?}");
    // Two fins side by side go the same way: each has its own faces' strips.
    let fins = [(5.0, 1.0), (15.0, 4.0)].map(|(beside, lift)| LoadLine {
        origin: [0.0, beside, 0.0],
        direction: [1.0, 0.0, 0.0],
        about: None,
        strips: vec![LineStrip {
            from: 0.0,
            to: 100.0,
            point: [50.0, beside, 2.0],
            force: [0.0, 0.0, lift],
            moment: [0.0; 3],
        }],
    });
    let forces = nodal_forces(&mesh, &load(along(fins.to_vec())), &none).expect("a load");
    let (f, m) = total(mesh.nodes.iter().copied().zip(forces));
    assert!(v3::distance(f, [0.0, 0.0, 5.0]) < 1e-9, "{f:?}");
    assert!((m[0] - 65.0).abs() < 1e-8, "{m:?}");
}
