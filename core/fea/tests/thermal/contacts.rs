// SPDX-License-Identifier: MIT
//! Bonded contacts conducting heat (mitcad#3332, mitcad#1335 section 9):
//! two blocks stacked along z, 10 mm each, bonded where they meet, the
//! bottom of the lower one and the top of the upper one held at
//! temperatures. The heat crosses both in series: a perfect contact as one
//! body (the series of the blocks' resistances `L/k`), a contact with a
//! conductance `h` adding its resistance `1/h` and a jump `q/h` between
//! its sides. The temperature depends on z alone and is linear in each
//! block, which the quadratic element holds exactly, on matching and on
//! non-matching meshes alike.
//!
//! Units: millimetres and milliwatts, as `conduction.rs`.

use mitcad_fea::{
    BodySetup, Contact, ContactKind, Control, Mesh, Selection, SolverChoice, SolverSettings,
    ThermalCondition, ThermalKind, ThermalMaterial, ThermalProblem, ThermalSolution, solve_thermal,
};

use super::mesh::{block_at, join, tube};

const SIDE: f64 = 10.0;
const AREA: f64 = SIDE * SIDE;
const COLD: f64 = 0.0;
const HOT: f64 = 100.0;

/// The lower block (body 0, z from 0 to 10) of `lower` cells and the upper
/// one (body 1, z from 10 to 20) of `upper` cells. Tags: 4 the lower
/// block's bottom, 5 its top, 10 the upper block's bottom, 11 its top.
fn blocks(lower: [usize; 3], upper: [usize; 3]) -> Mesh {
    join(vec![
        block_at([0.0; 3], [SIDE; 3], lower),
        block_at([0.0, 0.0, SIDE], [SIDE; 3], upper),
    ])
}

fn fixed(name: &str, face: u32, temperature: f64) -> ThermalCondition {
    ThermalCondition {
        name: name.to_string(),
        kind: ThermalKind::Temperature {
            selection: Selection::faces(&[face]),
            temperature,
        },
    }
}

fn bond(conductance: Option<f64>) -> Contact {
    Contact {
        name: "Glue".to_string(),
        kind: ContactKind::Bonded,
        sides: [vec![5], vec![10]],
        tolerance: 0.1,
        conductance,
    }
}

fn problem(
    mesh: Mesh,
    conductivity: [f64; 2],
    conditions: Vec<ThermalCondition>,
    contacts: Vec<Contact>,
) -> ThermalProblem {
    ThermalProblem {
        mesh,
        bodies: vec![
            BodySetup {
                name: "Lower".to_string(),
                material: 0,
            },
            BodySetup {
                name: "Upper".to_string(),
                material: 1,
            },
        ],
        materials: conductivity
            .iter()
            .enumerate()
            .map(|(i, k)| ThermalMaterial {
                name: format!("Material{}", i + 1),
                conductivity: Some(*k),
            })
            .collect(),
        conditions,
        contacts,
        ..ThermalProblem::default()
    }
}

fn solved(problem: &ThermalProblem, choice: SolverChoice) -> ThermalSolution {
    let settings = SolverSettings {
        choice,
        ..SolverSettings::default()
    };
    solve_thermal(problem, &settings, &Control::none()).expect("solves")
}

/// The largest difference of the nodes' temperatures from `exact` (of the
/// node's body and place).
fn worst(mesh: &Mesh, solution: &ThermalSolution, exact: impl Fn(usize, [f64; 3]) -> f64) -> f64 {
    let bodies = mesh.node_bodies();
    mesh.nodes
        .iter()
        .enumerate()
        .map(|(node, x)| (solution.temperature[node] - exact(bodies[node], *x)).abs())
        .fold(0.0, f64::max)
}

fn close(actual: f64, expected: f64, relative: f64) -> bool {
    (actual - expected).abs() <= relative * expected.abs().max(1e-30)
}

/// Equal conductivities, bonded without a conductance: the two blocks
/// conduct as one 20 mm block (the temperature linear from 0 to 100 °C,
/// the same flux through both ends), on matching meshes and on
/// non-matching ones, with both solvers.
#[test]
fn two_bonded_bodies_conduct_as_one() {
    let k = 50.0;
    let flux = k * (HOT - COLD) / (2.0 * SIDE);
    for upper in [[2, 2, 2], [3, 3, 2]] {
        let problem = problem(
            blocks([2, 2, 2], upper),
            [k, k],
            vec![fixed("Cold", 4, COLD), fixed("Hot", 11, HOT)],
            vec![bond(None)],
        );
        for (choice, tolerance) in [
            (SolverChoice::Direct, 1e-9),
            (SolverChoice::Iterative, 1e-6),
        ] {
            let solution = solved(&problem, choice);
            let error = worst(&problem.mesh, &solution, |_, x| {
                COLD + (HOT - COLD) * x[2] / (2.0 * SIDE)
            });
            assert!(
                error < tolerance * HOT,
                "upper {upper:?}, {choice:?}: {error}"
            );
            assert!(
                close(solution.heat[1].heat, flux * AREA, tolerance),
                "{:?}",
                solution.heat
            );
            assert!(
                close(solution.heat[0].heat, -flux * AREA, tolerance),
                "{:?}",
                solution.heat
            );
            for q in solution.nodal_flux(&problem.mesh) {
                assert!(close(-q[2], flux, tolerance), "{q:?}");
            }
        }
    }
}

/// Conductivities 10 and 40 mW/(mm·K), bonded: the series of the blocks'
/// resistances, `q = ΔT / (L/k1 + L/k2)`, and the interface at
/// `(k1 T0 + k2 T1) / (k1 + k2)`, 80 °C, on both sides.
#[test]
fn bonded_bodies_of_two_materials_conduct_in_series() {
    let (k1, k2) = (10.0, 40.0);
    let flux = (HOT - COLD) / (SIDE / k1 + SIDE / k2);
    let interface = (k1 * COLD + k2 * HOT) / (k1 + k2);
    let problem = problem(
        blocks([2, 2, 2], [3, 3, 2]),
        [k1, k2],
        vec![fixed("Cold", 4, COLD), fixed("Hot", 11, HOT)],
        vec![bond(None)],
    );
    let solution = solved(&problem, SolverChoice::Direct);
    let error = worst(&problem.mesh, &solution, |body, x| {
        if body == 0 {
            COLD + (interface - COLD) * x[2] / SIDE
        } else {
            interface + (HOT - interface) * (x[2] - SIDE) / SIDE
        }
    });
    assert!(error < 1e-9 * HOT, "{error}");
    assert!(close(interface, 80.0, 1e-12));
    assert!(close(solution.heat[1].heat, flux * AREA, 1e-9));
    assert!(close(solution.heat[0].heat, -flux * AREA, 1e-9));
}

/// A contact conductance h = 4 mW/(mm²·K) between the blocks of
/// conductivities 10 and 40: its resistance `1/h` in series,
/// `q = ΔT / (L/k1 + 1/h + L/k2)`, and the jump `q/h` between the sides
/// (66.7 °C below, 83.3 °C above); the heat balance of the ends.
#[test]
fn a_contact_conductance_adds_its_series_resistance() {
    let (k1, k2, h) = (10.0, 40.0, 4.0);
    let flux = (HOT - COLD) / (SIDE / k1 + 1.0 / h + SIDE / k2);
    let below = COLD + flux * SIDE / k1;
    let above = HOT - flux * SIDE / k2;
    for upper in [[2, 2, 2], [3, 3, 2]] {
        let problem = problem(
            blocks([2, 2, 2], upper),
            [k1, k2],
            vec![fixed("Cold", 4, COLD), fixed("Hot", 11, HOT)],
            vec![bond(Some(h))],
        );
        let solution = solved(&problem, SolverChoice::Direct);
        let error = worst(&problem.mesh, &solution, |body, x| {
            if body == 0 {
                COLD + (below - COLD) * x[2] / SIDE
            } else {
                above + (HOT - above) * (x[2] - SIDE) / SIDE
            }
        });
        assert!(error < 1e-9 * HOT, "upper {upper:?}: {error}");
        assert!(close(above - below, flux / h, 1e-12));
        assert!(
            close(solution.heat[1].heat, flux * AREA, 1e-9),
            "{:?}",
            solution.heat
        );
        assert!(
            close(solution.heat[0].heat, -flux * AREA, 1e-9),
            "{:?}",
            solution.heat
        );
    }
}

/// The upper block has no condition of its own: the contact makes its
/// temperature determined. A heat flux into its top leaves through the
/// lower block's held bottom, `T = 20 + q z / k1` below and
/// `T(10) + q (z − 10) / k2` above.
#[test]
fn a_body_bonded_to_a_held_one_has_its_temperature_determined() {
    let (k1, k2, q, held) = (10.0, 40.0, 2.0, 20.0);
    let problem = problem(
        blocks([2, 2, 2], [3, 3, 2]),
        [k1, k2],
        vec![
            fixed("Held", 4, held),
            ThermalCondition {
                name: "Heater".to_string(),
                kind: ThermalKind::HeatFlux {
                    faces: vec![11],
                    flux: q,
                },
            },
        ],
        vec![bond(None)],
    );
    let solution = solved(&problem, SolverChoice::Direct);
    let interface = held + q * SIDE / k1;
    let error = worst(&problem.mesh, &solution, |body, x| {
        if body == 0 {
            held + q * x[2] / k1
        } else {
            interface + q * (x[2] - SIDE) / k2
        }
    });
    assert!(error < 1e-9 * interface, "{error}");
    assert!(close(solution.heat[0].heat, -q * AREA, 1e-9));
    assert!(close(solution.heat[1].heat, q * AREA, 1e-12));
    // Without the contact the upper block's temperature is not determined.
    let mut alone = problem.clone();
    alone.contacts.clear();
    let error =
        solve_thermal(&alone, &SolverSettings::default(), &Control::none()).expect_err("refused");
    assert_eq!(
        error.to_string(),
        "body Upper has no fixed temperature, convection or radiation, so its temperature is not determined"
    );
}

/// Refused in words: a contact whose faces lie apart, with and without a
/// conductance, and a conductance that is not positive.
#[test]
fn heat_contacts_are_refused_in_words() {
    let apart = join(vec![
        block_at([0.0; 3], [SIDE; 3], [1, 1, 1]),
        block_at([0.0, 0.0, SIDE + 1.0], [SIDE; 3], [1, 1, 1]),
    ]);
    for conductance in [None, Some(4.0)] {
        let problem = problem(
            apart.clone(),
            [10.0, 10.0],
            vec![fixed("Cold", 4, COLD), fixed("Hot", 11, HOT)],
            vec![bond(conductance)],
        );
        let error = solve_thermal(&problem, &SolverSettings::default(), &Control::none())
            .expect_err("refused");
        assert_eq!(
            error.to_string(),
            "the faces of contact Glue do not touch within its tolerance"
        );
    }
    let problem = problem(
        blocks([1, 1, 1], [1, 1, 1]),
        [10.0, 10.0],
        vec![fixed("Cold", 4, COLD), fixed("Hot", 11, HOT)],
        vec![bond(Some(-1.0))],
    );
    let error =
        solve_thermal(&problem, &SolverSettings::default(), &Control::none()).expect_err("refused");
    assert_eq!(
        error.to_string(),
        "the contact conductance of Glue must be positive"
    );
}

/// Two bodies made to heat evenly (their conductivity so high that each is
/// at one temperature) with 10 W generated in them, everything about them
/// in the surroundings at 20 °C by `kind` of every face's tag.
fn heated(mesh: Mesh, volume: f64, contact: Contact, kind: ThermalKind) -> ThermalProblem {
    problem(
        mesh,
        [1e6, 1e6],
        vec![
            ThermalCondition {
                name: "Heater".to_string(),
                kind: ThermalKind::HeatGeneration {
                    bodies: vec![0, 1],
                    power: POWER / volume,
                },
            },
            ThermalCondition {
                name: "Air".to_string(),
                kind,
            },
        ],
        vec![contact],
    )
}

/// 10 W in mW.
const POWER: f64 = 10_000.0;
const AMBIENT: f64 = 20.0;

/// Still air, 10 W/(m²·K), on every face of both bodies.
fn air() -> ThermalKind {
    ThermalKind::Convection {
        faces: (0..12).collect(),
        coefficient: 0.01,
        ambient: AMBIENT,
    }
}

/// Two plates 100 x 100 x 5 mm, one on the other.
fn plates(upper: [usize; 3]) -> Mesh {
    join(vec![
        block_at([0.0; 3], [100.0, 100.0, 5.0], [4, 4, 1]),
        block_at([0.0, 0.0, 5.0], [100.0, 100.0, 5.0], upper),
    ])
}

/// The air passes the plates' outside only, not the faces inside their
/// joint: by Newton's law of cooling the rise is `P / (h A)` with `A` the
/// 0.024 m² outside, 41.67 °C (with the joint's two faces, 0.044 m², it was
/// 22.7 °C), whether the meshes match or not and whether the contact is
/// perfect or has a conductance. The air takes the whole 10 W.
#[test]
fn air_does_not_cool_the_faces_inside_a_joint() {
    let rise = 10.0 / (10.0 * 0.024);
    for (upper, conductance) in [
        ([4, 4, 1], None),
        ([5, 3, 1], None),
        ([5, 3, 1], Some(50.0)),
    ] {
        let problem = heated(plates(upper), 100_000.0, bond(conductance), air());
        let solution = solved(&problem, SolverChoice::Direct);
        let error = worst(&problem.mesh, &solution, |_, _| AMBIENT + rise);
        assert!(
            error < 1e-3 * rise,
            "upper {upper:?}, conductance {conductance:?}: {error}"
        );
        assert!(
            close(solution.heat[1].heat, -POWER, 1e-6),
            "{:?}",
            solution.heat
        );
    }
}

/// A small part 40 x 40 x 10 mm on the plate, its outline across the
/// plate's elements: the plate loses 1600 mm² under it to the joint, the
/// part its bottom, 0.0236 m² are left outside.
#[test]
fn air_cools_a_plate_beside_the_part_on_it() {
    let mesh = join(vec![
        block_at([0.0; 3], [100.0, 100.0, 5.0], [4, 4, 1]),
        block_at([33.0, 27.0, 5.0], [40.0, 40.0, 10.0], [3, 3, 1]),
    ]);
    let problem = heated(mesh, 66_000.0, bond(None), air());
    let solution = solved(&problem, SolverChoice::Direct);
    let rise = 10.0 / (10.0 * 0.0236);
    let error = worst(&problem.mesh, &solution, |_, _| AMBIENT + rise);
    assert!(error < 1e-3 * rise, "{error}");
    assert!(close(solution.heat[1].heat, -POWER, 1e-6));
}

/// Radiation leaves the outside only too: `P = ε σ A (T⁴ − T∞⁴)` with the
/// plates' 0.024 m², ε = 0.8.
#[test]
fn a_joints_faces_do_not_radiate() {
    let problem = heated(
        plates([5, 3, 1]),
        100_000.0,
        bond(None),
        ThermalKind::Radiation {
            faces: (0..12).collect(),
            emissivity: 0.8,
            ambient: AMBIENT,
        },
    );
    let solution = solved(&problem, SolverChoice::Direct);
    let surroundings: f64 = AMBIENT + 273.15;
    let hot = (surroundings.powi(4) + 10.0 / (0.8 * 5.670_374_419e-8 * 0.024)).powf(0.25) - 273.15;
    let error = worst(&problem.mesh, &solution, |_, _| hot);
    assert!(error < 1e-3 * (hot - AMBIENT), "{error} of {hot}");
}

/// Air on the joint's own faces alone cools nothing: no temperature is
/// determined.
#[test]
fn air_on_a_joints_faces_alone_determines_nothing() {
    let problem = heated(
        plates([4, 4, 1]),
        100_000.0,
        bond(None),
        ThermalKind::Convection {
            faces: vec![5, 10],
            coefficient: 0.01,
            ambient: AMBIENT,
        },
    );
    let error =
        solve_thermal(&problem, &SolverSettings::default(), &Control::none()).expect_err("refused");
    assert_eq!(
        error.to_string(),
        "body Lower has no fixed temperature, convection or radiation, so its temperature is not determined"
    );
}

/// A sleeve in a ring (mitcad#6634): the contact lies on the round face
/// between them, at a radius of 10 mm, with 4 elements to the quarter turn on
/// one side and 6 on the other. The inside is held at 100 °C and the outside
/// at 0 °C, so the heat of the quarter is `(π / 2) H ΔT / (ln(b/a) / k1 +
/// 1 / (h b) + ln(c/b) / k2)` (the series of the rings' resistances), without
/// the middle term where the contact is perfect. The contact is integrated on
/// the flat triangles between the corners, whose chords over 22.5 degrees
/// are 0.64 % shorter than the arc: with half the resistance in the contact
/// the heat may be that much of the half too low. The rings' own elements
/// give 0.01 % too much (elements of a program apart).
#[test]
fn a_round_contact_conducts_as_rings_in_series() {
    let (a, b, c, height) = (5.0_f64, 10.0_f64, 20.0_f64, 4.0);
    let (k1, k2) = (20.0, 50.0);
    let quarter = std::f64::consts::FRAC_PI_2;
    let rings = (b / a).ln() / k1 + (c / b).ln() / k2;
    let arc = quarter / 4.0;
    let chord = (0.5 * arc).sin() / (0.5 * arc);
    for conductance in [None, Some(2.0)] {
        let problem = problem(
            join(vec![
                tube(a, b, quarter, height, [3, 4, 1]),
                tube(b, c, quarter, height, [3, 6, 2]),
            ]),
            [k1, k2],
            vec![fixed("Inside", 0, HOT), fixed("Outside", 7, COLD)],
            vec![Contact {
                name: "Fit".to_string(),
                kind: ContactKind::Bonded,
                sides: [vec![1], vec![6]],
                tolerance: 0.3,
                conductance,
            }],
        );
        let solution = solved(&problem, SolverChoice::Direct);
        let heat = |part: f64| {
            let contact = conductance.map_or(0.0, |h| 1.0 / (part * h * b));
            quarter * height * (HOT - COLD) / (rings + contact)
        };
        let (low, high) = (heat(chord) * (1.0 - 1e-3), heat(1.0) * (1.0 + 1e-3));
        let entering = solution.heat[0].heat;
        assert!(
            (low..high).contains(&entering),
            "{conductance:?}: {entering} mW, {low} to {high}"
        );
        assert!(
            close(solution.heat[1].heat, -entering, 1e-8),
            "{:?}",
            solution.heat
        );
    }
}
