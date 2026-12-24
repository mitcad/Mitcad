// SPDX-License-Identifier: MIT
//! The loads of a body that turns or flies (mitcad#6074): rotation against
//! the closed forms of a spinning bar and a spinning disk (Timoshenko and
//! Goodier, "Theory of Elasticity", 3rd ed. 1970, article 32), and the
//! load along blades keeping every strip's force and moment on meshes that
//! do not follow the strips.

use crate::support;

use std::f64::consts::PI;

use mitcad_fea::loads::nodal_forces;
use mitcad_fea::{
    Axis, BodySetup, Control, FeaError, LineStrip, Load, LoadKind, LoadLine, Material, Mesh,
    Selection, SolverSettings, StaticProblem, Support, SupportKind, solve_static,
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

/// A slender bar turning about one end: `σ = ½ ρ ω² (L² − x²)`, its tip
/// moving out by `ρ ω² L³ / 3 E`, the end holding `½ ρ ω² A L²`.
#[test]
fn a_spinning_bar() {
    let (length, width, speed) = (100.0, 2.0, 1000.0);
    let setup = problem(
        block([length, width, width], [20, 1, 1]),
        &[("Axis", &[0]), ("Side", &[2]), ("Bottom", &[4])],
        about_z(speed),
    );
    let solution =
        solve_static(&setup, &SolverSettings::default(), &Control::none()).expect("solves");
    let result = &solution.cases[0];
    let pull = RHO * speed * speed;
    // The end's force is the whole bar's, on any mesh.
    close(
        -result.reactions[0].force[0],
        pull * width * width * length * length / 2.0,
        1e-8,
        "the held end's force",
    );
    for node in face_nodes(&setup.mesh, 1) {
        close(
            result.displacement[node][0],
            pull * length.powi(3) / (3.0 * E),
            2e-3,
            "the tip",
        );
    }
    let stress = result.nodal_stress(&setup.mesh);
    for (node, place) in setup.mesh.nodes.iter().enumerate() {
        // Inside, away from the ends' one-sided averages.
        if place[0] < 10.0 || place[0] > 60.0 {
            continue;
        }
        let expected = pull * (length * length - place[0] * place[0]) / 2.0;
        close(stress[node].matrix()[0], expected, 0.01, "along the bar");
    }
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
        faces: ALL.to_vec(),
        lines,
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

/// One blade alone: it carries its own load, the other blade's is not
/// there.
#[test]
fn a_blade_analysed_alone_carries_its_own_load() {
    let mesh = block([50.0, 10.0, 2.0], [20, 3, 1]);
    let lines = two_blades(9);
    let (force, _) = total(lines[0].strips.iter().map(|s| (s.point, s.force)));
    let forces = nodal_forces(&mesh, &load(along(lines)), &none).expect("a load");
    let (f, _) = total(mesh.nodes.iter().copied().zip(forces));
    assert!(v3::distance(f, force) < 1e-9 * v3::norm(force), "{f:?}");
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
}

#[test]
fn loads_that_cannot_be_applied_are_refused() {
    let refusal = |mesh: &Mesh, kind: LoadKind| {
        nodal_forces(mesh, &load(kind), &none)
            .expect_err("refused")
            .to_string()
    };
    let mesh = block([20.0, 5.0, 5.0], [4, 1, 1]);
    assert!(refusal(&mesh, about_z(10.0)).contains("density asked for"));
    let axis = Axis {
        origin: [0.0; 3],
        direction: [0.0; 3],
    };
    assert!(refusal(&mesh, LoadKind::Rotation { axis, speed: 1.0 }).contains("no direction"));
    // Inside the hub, and a few points of one side past it.
    let hub = block([3.0, 3.0, 3.0], [1, 1, 1]);
    assert!(refusal(&hub, along(two_blades(5))).contains("none of its strips has a face"));
    let end = LoadKind::Along {
        faces: vec![3],
        lines: two_blades(1),
    };
    let short = block([6.0, 2.0, 2.0], [1, 1, 1]);
    assert!(refusal(&short, end).contains("too few triangles"));
    assert!(refusal(&mesh, along(Vec::new())).contains("nothing to apply"));
    let mut gap = two_blades(5);
    gap[0].strips.remove(2);
    assert!(refusal(&mesh, along(gap)).contains("follow one another"));
}
