// SPDX-License-Identifier: MIT
//! Rubber (mitcad#6434) against closed forms: a bar stretched to twice its
//! length and a sheet stretched both ways for each law, a tube under inner
//! pressure (Rivlin 1949), a long strip glued between plates (Gent and
//! Lindley 1959), at Poisson's ratio 0.4995 on two meshes each, and what
//! is refused.

use std::cell::RefCell;

use crate::common::{GLOBAL, close, direct, load, problem, support};
use crate::support::{block, tube};

use mitcad_fea::{
    BodyLaws, ContactRound, Control, FeaError, LoadKind, NonlinearSettings, NonlinearSolution,
    Rubber, RubberLaw, SolverChoice, SolverSettings, StaticProblem, SupportKind,
    solve_nonlinear_laws,
};

pub const LAWS: [RubberLaw; 3] = [
    RubberLaw::NeoHookean { c10: 0.5 },
    RubberLaw::MooneyRivlin {
        c10: 0.35,
        c01: 0.15,
    },
    RubberLaw::Yeoh {
        c10: 0.5,
        c20: -0.03,
        c30: 0.004,
    },
];

/// The law as a rubber of Poisson's ratio 0.4995 at small strains.
pub fn rubber(law: RubberLaw) -> Rubber {
    Rubber {
        law,
        bulk_modulus: Rubber::bulk_of(law, 0.4995),
    }
}

pub fn steps(steps: usize) -> NonlinearSettings {
    NonlinearSettings {
        steps,
        ..NonlinearSettings::default()
    }
}

/// `setup` solved with its bodies' rubber.
pub fn solve(
    setup: &mut StaticProblem,
    rubber: &[Option<Rubber>],
    settings: &NonlinearSettings,
) -> NonlinearSolution {
    // The contacts' rounds of the last increment tried.
    let rounds: RefCell<Vec<ContactRound>> = RefCell::new(Vec::new());
    let on_round = |round: ContactRound| {
        let mut rounds = rounds.borrow_mut();
        if round.round == 1 {
            rounds.clear();
        }
        rounds.push(round);
    };
    let control = Control::none().with_rounds(&on_round);
    let solution = tried(setup, rubber, settings, &control).expect("the rubber solves");
    if let Some(why) = &solution.summary.stopped {
        let stopped = where_it_stopped(setup, &solution);
        panic!("{why}\n{stopped}{}", how_it_went(&rounds.borrow()));
    }
    solution
}

/// `setup` solved with its bodies' rubber as far as it goes.
pub fn tried(
    setup: &mut StaticProblem,
    rubber: &[Option<Rubber>],
    settings: &NonlinearSettings,
    control: &Control,
) -> Result<NonlinearSolution, FeaError> {
    for (body, rubber) in setup.bodies.iter().zip(rubber) {
        if let Some(rubber) = rubber {
            let (e, nu) = rubber.small_strain();
            let material = &mut setup.materials[body.material];
            material.name = "Rubber".to_string();
            material.youngs_modulus = Some(e);
            material.poisson_ratio = Some(nu);
        }
    }
    let laws = BodyLaws {
        rubber,
        ..BodyLaws::default()
    };
    solve_nonlinear_laws(setup, &laws, settings, &direct(), control)
}

/// The last rounds before a study stopped (mitcad#7034): how far out of balance
/// each fresh pairing was, and the corners that press with what each is paired
/// with, its pressure before and after the round and its gap.
fn how_it_went(rounds: &[ContactRound]) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    for round in &rounds[rounds.len().saturating_sub(12)..] {
        let _ = writeln!(
            text,
            "round {} of {} to {}: out of balance by {:.2e}, paired at {:.3} of the way, moved {:.2e}",
            round.round, round.from, round.to, round.imbalance, round.share, round.moved
        );
        for corner in &round.corners {
            let _ = writeln!(
                text,
                "  {} on {:?}: {:.5} to {:.5}, gap {:.2e}",
                corner.corner, corner.other_side, corner.was, corner.pressure, corner.gap
            );
        }
    }
    text
}

/// What tells why a study stopped: the last steps tried with every residual
/// (a contact's rounds one after another: whether they fall slowly, or come
/// back in turn), and the places that touch at the last step kept.
fn where_it_stopped(setup: &StaticProblem, solution: &NonlinearSolution) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    let increments = &solution.summary.increments;
    let skipped = increments.len().saturating_sub(3);
    for increment in &increments[skipped..] {
        let (from, to) = (increment.from, increment.to);
        let _ = write!(text, "{from} to {to}, {}:", increment.converged);
        for residual in &increment.residuals {
            let _ = write!(text, " {residual:.1e}");
        }
        text.push('\n');
    }
    let last = solution.contact.as_ref().and_then(|c| c.cases.last());
    let moved = solution.steps.cases.last().map(|case| &case.displacement);
    if let (Some(contact), Some(moved)) = (last, moved) {
        for value in contact.nodes.iter().filter(|v| v.gap < 0.1) {
            let (at, by) = (setup.mesh.nodes[value.node], moved[value.node]);
            let _ = writeln!(text, "{at:.3?} moved by {by:.3?}: {value:?}");
        }
    }
    text
}

pub fn pulled(name: &str, face: u32, values: [Option<f64>; 3]) -> mitcad_fea::Support {
    support(
        name,
        &[face],
        SupportKind::Displacement {
            axes: GLOBAL,
            values,
        },
    )
}

/// The reaction of support `name` in the last step.
pub fn reaction(solution: &NonlinearSolution, name: &str) -> [f64; 3] {
    let last = solution.steps.cases.last().expect("a step");
    last.reactions
        .iter()
        .find(|r| r.support == name)
        .expect("the support's reaction")
        .force
}

/// A unit cube on three symmetry planes.
fn cube(n: [usize; 3]) -> StaticProblem {
    let mut setup = problem(block([1.0; 3], n), "Block");
    setup.supports = vec![
        support("X", &[0], SupportKind::Frictionless),
        support("Y", &[2], SupportKind::Frictionless),
        support("Z", &[4], SupportKind::Frictionless),
    ];
    setup
}

#[test]
fn a_bar_stretched_to_twice_its_length_follows_each_law() {
    for law in LAWS {
        for n in [[1, 1, 1], [2, 1, 1]] {
            let mut setup = cube(n);
            setup
                .supports
                .push(pulled("Pull", 1, [Some(1.0), None, None]));
            let solution = solve(&mut setup, &[Some(rubber(law))], &steps(5));
            // At every step, on the section of 1 mm².
            for (case, factor) in solution.steps.cases.iter().zip(&solution.summary.factors) {
                let force = case.reactions[3].force[0];
                let right = law.bar_stress(1.0 + factor);
                assert!(close(force, right, 0.01), "{law:?} {n:?}: {force} {right}");
                // The true stress and the stretch where they are read.
                for (stress, strain) in case.stress.iter().zip(&case.strain) {
                    let true_stress = right * (1.0 + factor);
                    assert!(close(stress[0].0[0], true_stress, 0.01));
                    let stretch = (1.0 + 2.0 * strain[0].0[0]).sqrt();
                    assert!(close(stretch, 1.0 + factor, 1e-6));
                }
            }
        }
    }
}

#[test]
fn a_sheet_stretched_both_ways_follows_each_law() {
    for law in LAWS {
        let mut setup = cube([2, 1, 1]);
        setup
            .supports
            .push(pulled("Pull X", 1, [Some(0.5), None, None]));
        setup
            .supports
            .push(pulled("Pull Y", 3, [None, Some(0.5), None]));
        let solution = solve(&mut setup, &[Some(rubber(law))], &steps(5));
        let right = law.sheet_stress(1.5);
        for (name, axis) in [("Pull X", 0), ("Pull Y", 1)] {
            let force = reaction(&solution, name)[axis];
            assert!(close(force, right, 0.01), "{law:?} {name}: {force} {right}");
        }
    }
}

/// The pressure inside a long tube, held at its length, whose inner radius
/// grows from `a0` to `a`: `∫ (σθ − σr) / r dr` with `σθ − σr = μ (λ² − λ⁻²)`
/// for a neo-Hookean and a Mooney–Rivlin rubber alike.
fn rivlin(a0: f64, b0: f64, a: f64, shear: f64) -> f64 {
    let b = (b0 * b0 + a * a - a0 * a0).sqrt();
    let part = |r: f64| {
        let stretch = r / (r * r - a * a + a0 * a0).sqrt();
        shear * (stretch * stretch - 1.0 / (stretch * stretch)) / r
    };
    // Simpson's rule.
    let count = 400;
    let h = (b - a) / f64::from(count);
    let sum: f64 = (0..=count)
        .map(|k| {
            let weight = match k {
                0 => 1.0,
                k if k == count => 1.0,
                k if k % 2 == 1 => 4.0,
                _ => 2.0,
            };
            weight * part(a + h * f64::from(k))
        })
        .sum();
    sum * h / 3.0
}

#[test]
fn a_tube_under_pressure_opens_as_rivlin_says() {
    let (inner, outer, wanted) = (10.0, 20.0, 15.0);
    for (law, n) in [
        (LAWS[0], [2, 4, 1]),
        (LAWS[0], [3, 6, 1]),
        (LAWS[1], [2, 4, 1]),
    ] {
        let mesh = tube(inner, outer, std::f64::consts::FRAC_PI_4, 4.0, n);
        let within = mesh
            .nodes
            .iter()
            .position(|p| (p[0] - inner).abs() < 1e-9 && p[1].abs() < 1e-9)
            .expect("a node on the inner wall");
        let mut setup = problem(mesh, "Tube");
        setup.supports = vec![
            support("Start", &[2], SupportKind::Frictionless),
            support("End", &[3], SupportKind::Frictionless),
            support("Bottom", &[4], SupportKind::Frictionless),
            support("Top", &[5], SupportKind::Frictionless),
        ];
        setup.loads = vec![load(
            "Inside",
            LoadKind::Pressure {
                faces: vec![0],
                pressure: rivlin(inner, outer, wanted, law.shear_modulus()),
            },
        )];
        let solution = solve(&mut setup, &[Some(rubber(law))], &steps(8));
        let last = solution.steps.cases.last().expect("a step");
        let growth = last.displacement[within][0];
        assert!(
            close(growth, wanted - inner, 0.02),
            "{law:?} {n:?}: the wall moved {growth} mm, right {} mm",
            wanted - inner
        );
    }
}

/// A long strip twice as wide as it is high (shape factor 1) glued between
/// plates and pressed a little: `4/3 E (1 + S²)`. A displacement element
/// comes out too stiff here, the more the coarser it is.
#[test]
fn a_glued_strip_has_its_stiffness_on_two_meshes() {
    let (half_width, half_height) = (10.0, 5.0);
    let rubber = rubber(LAWS[0]);
    let (e, _) = rubber.small_strain();
    let press = 1e-3 * half_height;
    let mut found = Vec::new();
    for n in [[4, 2, 1], [8, 4, 1]] {
        let mut setup = problem(block([half_width, half_height, 1.0], n), "Strip");
        setup.supports = vec![
            support("Middle X", &[0], SupportKind::Frictionless),
            support("Middle Y", &[2], SupportKind::Frictionless),
            support("Near", &[4], SupportKind::Frictionless),
            support("Far", &[5], SupportKind::Frictionless),
            pulled("Plate", 3, [Some(0.0), Some(-press), Some(0.0)]),
        ];
        let solution = solve(&mut setup, &[Some(rubber)], &steps(1));
        let force = -reaction(&solution, "Plate")[1];
        found.push(force / half_width / (press / half_height));
    }
    let shape = half_width / (2.0 * half_height);
    let right = 4.0 / 3.0 * e * (1.0 + shape * shape);
    for modulus in &found {
        assert!(close(*modulus, right, 0.02), "{found:?}, right {right}");
    }
    // The coarse mesh is no stiffer than the fine one: no locking.
    assert!(close(found[0], found[1], 0.01), "{found:?}");
}

#[test]
fn what_rubber_needs_is_said_in_words() {
    let mut setup = cube([1, 1, 1]);
    setup
        .supports
        .push(pulled("Pull", 1, [Some(0.1), None, None]));
    let refused = |laws: &[Option<Rubber>], settings, choice| {
        let solver = SolverSettings {
            choice,
            ..SolverSettings::default()
        };
        let laws = BodyLaws {
            rubber: laws,
            ..BodyLaws::default()
        };
        solve_nonlinear_laws(&setup, &laws, &settings, &solver, &Control::none())
            .expect_err("refused")
            .to_string()
    };
    let good = [Some(rubber(LAWS[0]))];
    let small = NonlinearSettings {
        large_displacements: false,
        ..steps(1)
    };
    assert!(refused(&good, small, SolverChoice::Auto).contains("needs large displacements"));
    assert!(refused(&good, steps(1), SolverChoice::Iterative).contains("direct solver"));
    let limp = [Some(Rubber {
        law: RubberLaw::NeoHookean { c10: 0.0 },
        bulk_modulus: 2000.0,
    })];
    assert!(refused(&limp, steps(1), SolverChoice::Auto).contains("give no stiffness"));
}
