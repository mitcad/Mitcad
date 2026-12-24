// SPDX-License-Identifier: MIT
//! Elastic supports, masses at points, liquid pressure and loads on a part
//! of a face (mitcad#6151) against hand calculations: a block sinking by
//! F / k, a bar and a column on a spring (`x tan x = k L / E A`), a
//! cantilever carrying a mass at its tip, the weight and pull of a mass, a
//! tank wall's force and its height, a round area's force and moment on
//! meshes that do not follow it.

use crate::support;

use std::f64::consts::PI;

use mitcad_fea::loads::nodal_forces;
use mitcad_fea::nonlinear::{NonlinearSettings, solve_nonlinear};
use mitcad_fea::{
    Axis, BodySetup, BucklingSettings, Control, EigenSolution, FeaError, Liquid, Load, LoadArea,
    LoadKind, Material, Mesh, ModalSettings, ModeRequest, PartLoad, Selection, SolverSettings,
    StaticProblem, StaticResult, Support, SupportKind, Target, solve_buckling, solve_modal,
    solve_static,
};
use mitcad_vec3::{self as v3, Vec3};
use support::block;

const E: f64 = 210_000.0;
/// Steel, tonnes per cubic millimeter.
const RHO: f64 = 7.85e-9;
/// Standard gravity.
const G: f64 = 9806.65;
/// The first root of `x tan x = 1`.
const HALF_HELD: f64 = 0.860_333_589;

fn problem(
    mesh: Mesh,
    supports: &[(&str, u32, SupportKind)],
    loads: Vec<LoadKind>,
) -> StaticProblem {
    StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Body".to_string(),
            material: 0,
        }],
        materials: vec![Material {
            name: "Steel".to_string(),
            youngs_modulus: Some(E),
            poisson_ratio: Some(0.3),
            density: Some(RHO),
            yield_strength: None,
        }],
        supports: supports
            .iter()
            .map(|(name, face, kind)| Support {
                name: name.to_string(),
                selection: Selection::faces(&[*face]),
                kind: kind.clone(),
            })
            .collect(),
        loads: loads
            .into_iter()
            .enumerate()
            .map(|(index, kind)| Load {
                name: format!("Load {}", index + 1),
                kind,
            })
            .collect(),
        ..StaticProblem::default()
    }
}

fn elastic(stiffness: f64, per_area: bool, every_direction: bool) -> SupportKind {
    SupportKind::Elastic {
        stiffness,
        per_area,
        every_direction,
    }
}

fn force(face: u32, force: Vec3) -> LoadKind {
    LoadKind::Force {
        target: Target::Faces(vec![face]),
        force,
    }
}

fn mass_at(face: u32, point: Vec3, mass: f64) -> LoadKind {
    LoadKind::PointMass {
        faces: vec![face],
        point,
        mass,
        inertia: [[0.0; 3]; 3],
    }
}

fn solve(setup: &StaticProblem) -> StaticResult {
    solve_static(setup, &SolverSettings::default(), &Control::none())
        .expect("solves")
        .cases
        .remove(0)
}

fn modal(setup: &StaticProblem, count: usize) -> EigenSolution {
    let settings = ModalSettings {
        modes: ModeRequest::Lowest(count),
        prestress: None,
    };
    solve_modal(
        setup,
        &settings,
        &SolverSettings::default(),
        &Control::none(),
    )
    .expect("solves")
}

fn close(value: f64, expected: f64, share: f64, what: &str) {
    assert!(
        (value - expected).abs() <= share * expected.abs(),
        "{what}: {value}, expected {expected}"
    );
}

/// The sum of nodal forces and of their moments about the origin.
fn total(mesh: &Mesh, forces: &[Vec3]) -> (Vec3, Vec3) {
    mesh.nodes
        .iter()
        .zip(forces)
        .fold(([0.0; 3], [0.0; 3]), |(f, m), (place, force)| {
            (v3::add(f, *force), v3::add(m, v3::cross(*place, *force)))
        })
}

fn no_density(_: usize) -> Result<f64, FeaError> {
    Err(FeaError::Setup("no density is needed".to_string()))
}

/// A block pressed onto an elastic support sinks by F / k at its foot and
/// by F H / E A more at its top, on any mesh; the support carries F.
#[test]
fn a_block_sinks_into_an_elastic_support() {
    let (size, pressed) = ([40.0, 20.0, 10.0], 500.0);
    let area = size[0] * size[1];
    for n in [[2, 1, 1], [5, 3, 2]] {
        for (stiffness, per_area) in [(1000.0, false), (1000.0 / area, true)] {
            let setup = problem(
                block(size, n),
                &[
                    ("Rubber", 4, elastic(stiffness, per_area, false)),
                    ("Side", 0, SupportKind::Frictionless),
                    ("Back", 2, SupportKind::Frictionless),
                ],
                vec![force(5, [0.0, 0.0, -pressed])],
            );
            let result = solve(&setup);
            for (node, place) in setup.mesh.nodes.iter().enumerate() {
                let sunk = pressed / 1000.0 + pressed * place[2] / (E * area);
                close(-result.displacement[node][2], sunk, 1e-6, "sinks");
            }
            let reaction = &result.reactions[0];
            assert_eq!(reaction.support, "Rubber");
            close(reaction.force[2], pressed, 1e-8, "the support's force");
            // At the middle of the foot.
            close(reaction.moment[0], pressed * 10.0, 1e-6, "its moment");
        }
    }
}

/// In every direction it holds the block alone, also sideways and as a
/// large displacement; along the normal only the block would slide.
#[test]
fn an_elastic_support_in_every_direction_holds_alone() {
    let pushed = [30.0, -12.0, 60.0];
    let along = |every_direction| {
        problem(
            block([40.0, 20.0, 10.0], [3, 2, 1]),
            &[("Rubber", 4, elastic(20.0, false, every_direction))],
            vec![force(4, pushed)],
        )
    };
    let setup = along(true);
    let result = solve(&setup);
    // The force acts where the springs do: the block moves as it is.
    for moved in &result.displacement {
        for c in 0..3 {
            close(moved[c], pushed[c] / 20.0, 1e-6, "moves");
        }
    }
    for (c, &push) in pushed.iter().enumerate() {
        close(
            result.reactions[0].force[c],
            -push,
            1e-8,
            "the support's force",
        );
    }
    for large_displacements in [false, true] {
        let settings = NonlinearSettings {
            large_displacements,
            steps: 2,
            ..NonlinearSettings::default()
        };
        let solution = solve_nonlinear(
            &setup,
            &[],
            &settings,
            &SolverSettings::default(),
            &Control::none(),
        )
        .expect("solves");
        let last = solution.steps.cases.last().expect("a step");
        for (c, &push) in pushed.iter().enumerate() {
            close(
                last.displacement[0][c],
                push / 20.0,
                1e-4,
                "moves, nonlinear",
            );
            close(last.reactions[0].force[c], -push, 1e-4, "holds, nonlinear");
        }
    }
    let error = solve_static(&along(false), &SolverSettings::default(), &Control::none())
        .expect_err("slides");
    assert!(error.to_string().contains("Body"), "{error}");
}

/// A bar free at one end on a spring at the other: `x tan x = k L / E A`
/// with `ω = x sqrt(E / ρ) / L`, on two meshes.
#[test]
fn a_bar_vibrates_on_a_spring() {
    let length = 100.0;
    for n in [[10, 1, 1], [20, 2, 2]] {
        let setup = problem(
            block([length, 10.0, 10.0], n),
            &[
                ("Spring", 0, elastic(E / length, true, false)),
                ("Side", 2, SupportKind::Frictionless),
                ("Bottom", 4, SupportKind::Frictionless),
            ],
            Vec::new(),
        );
        let expected = HALF_HELD * (E / RHO).sqrt() / length / (2.0 * PI);
        close(
            modal(&setup, 1).summary.modes[0].frequency(),
            expected,
            0.01,
            "the bar's frequency",
        );
    }
}

/// A column whose foot turns on an elastic support, `κ I = E I / L`
/// against its turning: `P = x² E I / L²` with `x tan x = 1`.
#[test]
fn a_column_buckles_on_an_elastic_support() {
    let (length, side): (f64, f64) = (400.0, 10.0);
    let setup = problem(
        block([length, side, side], [40, 2, 2]),
        &[("Foot", 0, elastic(E / length, true, true))],
        vec![force(1, [-1.0, 0.0, 0.0])],
    );
    let solution = solve_buckling(
        &setup,
        &BucklingSettings {
            modes: 1,
            load_case: 0,
        },
        &SolverSettings::default(),
        &Control::none(),
    )
    .expect("solves");
    let inertia = side.powi(4) / 12.0;
    close(
        solution.summary.modes[0].eigenvalue,
        HALF_HELD * HALF_HELD * E * inertia / (length * length),
        0.01,
        "the buckling load",
    );
}

/// The first root of a cantilever with `ratio` of its own mass at its tip:
/// `1 + cos x cosh x + ratio x (cos x sinh x − sin x cosh x) = 0`.
fn tip_mass_root(ratio: f64) -> f64 {
    let f =
        |x: f64| 1.0 + x.cos() * x.cosh() + ratio * x * (x.cos() * x.sinh() - x.sin() * x.cosh());
    let (mut low, mut high) = (1e-3, 1.875_104);
    for _ in 0..60 {
        let middle = (low + high) / 2.0;
        if f(middle) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// A cantilever carrying twice its own mass at its tip: its bending
/// frequency, and its tip's deflection under gravity,
/// `ρ A g L⁴ / 8 E I + m g L³ / 3 E I`.
#[test]
fn a_cantilever_carries_a_mass_at_its_tip() {
    let (length, side): (f64, f64) = (400.0, 10.0);
    let own = RHO * length * side * side;
    let mass = 2.0 * own;
    let inertia = side.powi(4) / 12.0;
    let mut setup = problem(
        block([length, side, side], [40, 2, 2]),
        &[("Wall", 0, SupportKind::Fixed)],
        vec![mass_at(1, [length, side / 2.0, side / 2.0], mass)],
    );
    let solution = modal(&setup, 2);
    let root = tip_mass_root(2.0);
    let expected =
        root * root * (E * inertia / (own / length * length.powi(4))).sqrt() / (2.0 * PI);
    for mode in &solution.summary.modes {
        close(mode.frequency(), expected, 0.01, "the bending frequency");
    }
    close(solution.summary.total_mass[0], own + mass, 1e-9, "the mass");
    close(
        solution.summary.centre[0],
        length * 2.5 / 3.0,
        1e-9,
        "the center",
    );

    setup.loads.push(Load {
        name: "Gravity".to_string(),
        kind: LoadKind::Gravity {
            acceleration: [0.0, 0.0, -G],
        },
    });
    let result = solve(&setup);
    let sunk = own * G * length.powi(3) / (8.0 * E * inertia)
        + mass * G * length.powi(3) / (3.0 * E * inertia);
    let tip = support::face_nodes(&setup.mesh, 1);
    let mean = tip
        .iter()
        .map(|node| -result.displacement[*node][2])
        .sum::<f64>()
        / tip.len() as f64;
    close(mean, sunk, 0.01, "the tip's deflection");
    close(
        result.reactions[0].force[2],
        (own + mass) * G,
        1e-8,
        "the wall's force",
    );
}

/// A free block with a mass at its center: six rigid modes, and the mass'
/// own moment of inertia about each axis counted once.
#[test]
fn a_free_block_moves_with_its_mass() {
    let size = [40.0, 20.0, 10.0];
    let own = RHO * size[0] * size[1] * size[2];
    let turning = [3e-3, 4e-3, 5e-3];
    let setup = problem(
        block(size, [3, 2, 1]),
        &[],
        vec![LoadKind::PointMass {
            faces: vec![0, 1, 4],
            point: [20.0, 10.0, 5.0],
            mass: 3.0 * own,
            inertia: [
                [turning[0], 0.0, 0.0],
                [0.0, turning[1], 0.0],
                [0.0, 0.0, turning[2]],
            ],
        }],
    );
    let summary = modal(&setup, 7).summary;
    assert!(summary.modes[..6].iter().all(|mode| mode.rigid));
    assert!(!summary.modes[6].rigid);
    for (d, across) in [(0, [1, 2]), (1, [0, 2]), (2, [0, 1])] {
        close(summary.total_mass[d], 4.0 * own, 1e-8, "the mass");
        let block = own * (size[across[0]].powi(2) + size[across[1]].powi(2)) / 12.0;
        close(
            summary.total_mass[3 + d],
            block + turning[d],
            1e-8,
            "the inertia",
        );
        let moving: f64 = summary.modes[..6]
            .iter()
            .map(|mode| mode.effective_mass[d])
            .sum();
        close(moving, 4.0 * own, 1e-6, "the rigid modes' mass");
    }
}

/// A mass on a turning body pulls outward with m ω² r at its point.
#[test]
fn a_mass_is_pulled_out_by_rotation() {
    let speed = 100.0;
    let (length, mass) = (50.0, 1e-3);
    let setup = problem(
        block([length, 4.0, 4.0], [4, 1, 1]),
        &[("Hub", 0, SupportKind::Fixed)],
        vec![
            LoadKind::Rotation {
                axis: Axis {
                    origin: [0.0, 2.0, 0.0],
                    direction: [0.0, 0.0, 1.0],
                },
                speed,
            },
            mass_at(1, [length + 10.0, 2.0, 2.0], mass),
        ],
    );
    let own = RHO * 16.0 * length * length / 2.0;
    close(
        -solve(&setup).reactions[0].force[0],
        speed * speed * (own + mass * (length + 10.0)),
        1e-8,
        "the hub's force",
    );
}

/// A tank's wall with the liquid standing part of the way up it: the force
/// ρ g h² b / 2 at a third of the depth, whatever the mesh. In a closed tank
/// the gas on the surface presses alike on all the wall (Pascal), so its
/// pressure adds p times the whole wall at half its height: 61 083 N on a
/// wall of 1000 by 600 with the liquid 470 deep under 0.1 MPa, and 100 kN on
/// a lid of 1000 by 1000 the liquid does not touch.
#[test]
fn a_tank_wall_under_a_liquid() {
    let (width, height, deep) = (1000.0, 600.0, 470.0);
    let per_depth = 1e-9 * G;
    for n in [[1, 2, 2], [1, 5, 7]] {
        let mesh = block([5.0, width, height], n);
        for pressure in [0.0, 0.1] {
            let wet = Load {
                name: "Water".to_string(),
                kind: LoadKind::OnPart {
                    faces: vec![1],
                    area: None,
                    load: PartLoad::Pressure {
                        pressure,
                        liquid: Some(Liquid {
                            surface: [300.0, 0.0, deep],
                            down: [0.0, 0.0, -G],
                            per_depth,
                        }),
                    },
                },
            };
            let forces = nodal_forces(&mesh, &wet, &no_density).expect("loads");
            let (force, moment) = total(&mesh, &forces);
            let growing = per_depth * deep * deep * width / 2.0;
            let even = pressure * height * width;
            close(-force[0], growing + even, 1e-9, "the wall's force");
            assert!(force[1].abs() + force[2].abs() < 1e-9 * force[0].abs());
            // About Y: z times the force along X.
            close(
                -moment[1],
                growing * deep / 3.0 + even * height / 2.0,
                1e-9,
                "its height",
            );
        }
    }
    let lid = Load {
        name: "Water".to_string(),
        kind: LoadKind::OnPart {
            faces: vec![4],
            area: None,
            load: PartLoad::Pressure {
                pressure: 0.1,
                liquid: Some(Liquid {
                    surface: [0.0, 0.0, deep - height],
                    down: [0.0, 0.0, -G],
                    per_depth,
                }),
            },
        },
    };
    let mesh = block([1000.0, 1000.0, 5.0], [2, 2, 1]);
    let forces = nodal_forces(&mesh, &lid, &no_density).expect("loads");
    close(total(&mesh, &forces).0[2], 1e5, 1e-9, "the lid's force");
    let dry = Load {
        name: "Water".to_string(),
        kind: LoadKind::OnPart {
            faces: vec![1],
            area: None,
            load: PartLoad::Pressure {
                pressure: 0.0,
                liquid: Some(Liquid {
                    surface: [0.0, 0.0, -1.0],
                    down: [0.0, 0.0, -1.0],
                    per_depth,
                }),
            },
        },
    };
    let error =
        nodal_forces(&block([5.0, width, height], [1, 2, 2]), &dry, &no_density).expect_err("dry");
    assert!(error.to_string().contains("does not reach"), "{error}");
}

/// The area of a circle in the plane z = `z`.
fn round(center: [f64; 2], radius: f64, z: f64) -> LoadArea {
    let outline = (0..180)
        .map(|k| {
            let angle = f64::from(k) * PI / 90.0;
            [
                center[0] + radius * angle.cos(),
                center[1] + radius * angle.sin(),
            ]
        })
        .collect();
    LoadArea::new(
        [0.0, 0.0, z],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        &[outline],
        0.01,
    )
    .expect("an area")
}

/// A force on a round area of a plate keeps its size and its moment on
/// three meshes, and a pressure there its size times the area; off the
/// plate it is refused.
#[test]
fn a_force_on_a_round_area() {
    let pushed = [10.0, -4.0, -500.0];
    let center = [37.0, 52.0, 5.0];
    let area = round([center[0], center[1]], 13.0, 5.0);
    let on = |area: &LoadArea, load| Load {
        name: "Foot".to_string(),
        kind: LoadKind::OnPart {
            faces: vec![5],
            area: Some(area.clone()),
            load,
        },
    };
    for n in [2, 5, 12] {
        let mesh = block([100.0, 100.0, 5.0], [n, n, 1]);
        let forces =
            nodal_forces(&mesh, &on(&area, PartLoad::Force(pushed)), &no_density).expect("loads");
        let (sum, moment) = total(&mesh, &forces);
        let expected = v3::cross(center, pushed);
        for c in 0..3 {
            close(sum[c], pushed[c], 1e-9, "the force");
            assert!(
                (moment[c] - expected[c]).abs() < 1e-9 * v3::norm(expected),
                "{moment:?}, expected {expected:?}"
            );
        }
        let pressed = on(
            &area,
            PartLoad::Pressure {
                pressure: 2.0,
                liquid: None,
            },
        );
        let forces = nodal_forces(&mesh, &pressed, &no_density).expect("loads");
        close(
            -total(&mesh, &forces).0[2],
            2.0 * area.area(),
            1e-9,
            "the pressure",
        );
    }
    // An outline of 180 sides holds the circle's area within 0.03 %.
    close(area.area(), PI * 169.0, 3e-4, "the area");
    let mesh = block([100.0, 100.0, 5.0], [2, 2, 1]);
    let off = round([37.0, 52.0], 13.0, 6.0);
    let error = nodal_forces(&mesh, &on(&off, PartLoad::Force(pushed)), &no_density)
        .expect_err("off the face");
    assert!(error.to_string().contains("does not lie on"), "{error}");
}

/// Values that mean nothing are refused in words.
#[test]
fn conditions_that_cannot_be_applied_are_refused() {
    let refusal = |support: SupportKind, load: LoadKind| {
        let setup = problem(
            block([10.0, 10.0, 10.0], [1, 1, 1]),
            &[("Foot", 0, support)],
            vec![load],
        );
        solve_static(&setup, &SolverSettings::default(), &Control::none())
            .expect_err("refused")
            .to_string()
    };
    let push = || force(1, [1.0, 0.0, 0.0]);
    let soft = refusal(elastic(0.0, false, true), push());
    assert!(soft.contains("stiffness must be positive"), "{soft}");
    let empty = refusal(SupportKind::Fixed, mass_at(1, [0.0; 3], 0.0));
    assert!(empty.contains("a positive mass"), "{empty}");
    let nowhere = refusal(SupportKind::Fixed, mass_at(77, [0.0; 3], 1.0));
    assert!(nowhere.contains("selects nothing"), "{nowhere}");
}
