// SPDX-License-Identifier: MIT
//! A bar in tension past yield (mitcad#1335 section 16, phase 5): a
//! prescribed stretch of 1 % on a steel bar with bilinear hardening, its
//! sides free to contract (three symmetry planes), so the stress is
//! uniaxial and the same everywhere. Every load step's reaction, stress
//! and equivalent plastic strain against the bilinear law, with small
//! displacements (the small strain) and with large ones (the logarithmic
//! strain `ln l` and the true stress, on a section that shrinks as the
//! volume stays: the force is `s A₀ / l`). The uniform field is exact on any
//! mesh, so the convergence test is that two meshes and two step sizes give
//! the same values. Pulled by a force beyond its limit load a perfectly
//! plastic bar stops there, and a bar that hardens at its largest force
//! (Considère).

use crate::common::{E, GLOBAL, YIELD, close, direct, load, problem, support};
use crate::support::block;

use mitcad_fea::{
    Control, Hardening, LoadKind, NonlinearSettings, StaticProblem, SupportKind, Target,
    solve_nonlinear,
};

pub const LENGTH: f64 = 100.0;
pub const SIDE: f64 = 10.0;
const TANGENT: f64 = 2000.0;
/// The far end's stretch at the full load (mm).
const PULL: f64 = 1.0;

/// The bar held on three symmetry planes (its end x = 0 and its sides
/// y = 0 and z = 0).
pub fn held_bar(n: [usize; 3]) -> StaticProblem {
    let mut setup = problem(block([LENGTH, SIDE, SIDE], n), "Bar");
    setup.supports = vec![
        support("End", &[0], SupportKind::Frictionless),
        support("Side Y", &[2], SupportKind::Frictionless),
        support("Side Z", &[4], SupportKind::Frictionless),
    ];
    setup
}

/// The bar stretched at its far end.
fn stretched_bar(n: [usize; 3]) -> StaticProblem {
    let mut setup = held_bar(n);
    setup.supports.push(support(
        "Pull",
        &[1],
        SupportKind::Displacement {
            axes: GLOBAL,
            values: [Some(PULL), None, None],
        },
    ));
    setup
}

/// The bar pulled at its far end by a force.
pub fn pulled_bar(n: [usize; 3], force: f64) -> StaticProblem {
    let mut setup = held_bar(n);
    setup.loads = vec![load(
        "Pull",
        LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [force, 0.0, 0.0],
        },
    )];
    setup
}

pub fn bilinear(tangent_modulus: f64) -> Vec<Option<Hardening>> {
    vec![Some(Hardening::Bilinear {
        yield_strength: YIELD,
        tangent_modulus,
    })]
}

/// The bilinear law in tension: the stress and the plastic strain at a
/// strain.
fn uniaxial(strain: f64) -> (f64, f64) {
    let yield_strain = YIELD / E;
    if strain <= yield_strain {
        (E * strain, 0.0)
    } else {
        let stress = YIELD + TANGENT * (strain - yield_strain);
        (stress, strain - stress / E)
    }
}

fn check_bar(large: bool) {
    let area = SIDE * SIDE;
    for (n, steps) in [([1, 1, 1], 10), ([4, 2, 2], 10), ([4, 2, 2], 5)] {
        let setup = stretched_bar(n);
        let settings = NonlinearSettings {
            large_displacements: large,
            steps,
            ..NonlinearSettings::default()
        };
        let solution = solve_nonlinear(
            &setup,
            &bilinear(TANGENT),
            &settings,
            &direct(),
            &Control::none(),
        )
        .expect("the bar solves");
        let summary = &solution.summary;
        assert!(summary.stopped.is_none(), "{:?}", summary.stopped);
        assert_eq!(summary.factors.len(), steps);
        assert_eq!(solution.steps.cases.len(), steps);
        assert_eq!(solution.plastic_strain.len(), steps);
        assert!(summary.increments.iter().all(|i| i.converged));
        let mut yielded = false;
        for (step, case) in solution.steps.cases.iter().enumerate() {
            let factor = summary.factors[step];
            assert!(close(factor, (step + 1) as f64 / steps as f64, 1e-12));
            // The engineering strain along the bar, and the strain the
            // material law takes.
            let stretch = PULL / LENGTH * factor;
            let measure = if large { stretch.ln_1p() } else { stretch };
            let (stress, plastic) = uniaxial(measure);
            yielded |= plastic > 0.0;
            // Large: the true stress on the section A0 / l.
            let expected = if large {
                stress * area / (1.0 + stretch)
            } else {
                stress * area
            };
            let pull = case
                .reactions
                .iter()
                .find(|r| r.support == "Pull")
                .expect("the pull's reaction");
            assert!(
                close(pull.force[0], expected, 1e-5),
                "n {n:?}, step {step}: reaction {} N, expected {expected} N",
                pull.force[0]
            );
            let end = case
                .reactions
                .iter()
                .find(|r| r.support == "End")
                .expect("the end's reaction");
            assert!(close(end.force[0], -expected, 1e-5));
            if !large {
                for tensor in case.stress.iter().flatten() {
                    assert!(close(tensor.0[0], stress, 1e-5), "{tensor:?}, {stress}");
                    assert!(tensor.0[1].abs() < 1e-5 * stress, "{tensor:?}");
                }
            }
            for value in solution.plastic_strain[step].iter().flatten() {
                assert!(
                    (value - plastic).abs() < 1e-6,
                    "n {n:?}, step {step}: equivalent plastic strain {value}, expected {plastic}"
                );
            }
        }
        assert!(yielded);
    }
}

#[test]
fn bar_past_yield_small_displacements() {
    check_bar(false);
}

#[test]
fn bar_past_yield_large_displacements() {
    check_bar(true);
}

/// A stress–strain curve of two points is the bilinear law.
#[test]
fn curve_of_two_points_is_bilinear() {
    let yield_strain = YIELD / E;
    let far = 0.02;
    let curve = vec![Some(Hardening::Curve(vec![
        [yield_strain, YIELD],
        [far, YIELD + TANGENT * (far - yield_strain)],
    ]))];
    let setup = stretched_bar([2, 1, 1]);
    let settings = NonlinearSettings {
        large_displacements: false,
        steps: 4,
        ..NonlinearSettings::default()
    };
    let by_curve = solve_nonlinear(&setup, &curve, &settings, &direct(), &Control::none())
        .expect("solves by the curve");
    let by_line = solve_nonlinear(
        &setup,
        &bilinear(TANGENT),
        &settings,
        &direct(),
        &Control::none(),
    )
    .expect("solves bilinear");
    for (a, b) in by_curve.steps.cases.iter().zip(&by_line.steps.cases) {
        let (fa, fb) = (a.reactions[3].force[0], b.reactions[3].force[0]);
        assert!(close(fa, fb, 1e-8), "{fa} {fb}");
    }
}

/// How far a force of `force` N is carried by a bar with `law`, large
/// displacements.
fn carried(force: f64, law: Hardening) -> (f64, Option<String>) {
    let solution = solve_nonlinear(
        &pulled_bar([1, 1, 1], force),
        &[Some(law)],
        &NonlinearSettings::default(),
        &direct(),
        &Control::none(),
    )
    .expect("the steps before the limit are kept");
    let summary = solution.summary;
    (*summary.factors.last().expect("a step"), summary.stopped)
}

/// A perfectly plastic bar (250 MPa on 100 mm²) carries 25 000 N and no
/// more: 1.5 times that stops at 66.7 % of it, not at the full load with a
/// bar grown thick with stress.
#[test]
fn a_plastic_bar_stops_at_its_limit_load() {
    let limit = YIELD * SIDE * SIDE;
    let perfectly_plastic = Hardening::Bilinear {
        yield_strength: YIELD,
        tangent_modulus: 0.0,
    };
    let (reached, stopped) = carried(1.5 * limit, perfectly_plastic);
    assert!(stopped.is_some(), "it carried 1.5 times its limit load");
    assert!(close(reached, 1.0 / 1.5, 3e-3), "carried {reached}");
}

/// Considère: a bar of true stress `s(ε)` carries at most the largest
/// `s(ε) e^−ε` on its first section. Of `s = 500 ε^0.15` MPa that is
/// `500 · 0.15^0.15 · e^−0.15` = 323.8 MPa, at a strain of 0.15. The curve
/// begins where the elastic line meets it: a flat part after a yield point of
/// 250 MPa (250.6 MPa at a strain of 0.01) would have a largest force of its
/// own, 249.7 MPa, and the bar would stop there.
#[test]
fn a_hardening_bar_has_a_largest_force() {
    let stress = |strain: f64| 500.0 * strain.powf(0.15);
    let elastic = (500.0 / E).powf(1.0 / 0.85);
    let mut points = vec![[elastic, stress(elastic)]];
    points.extend((1..=30).map(|k| {
        let strain = 0.01 * f64::from(k);
        [strain, stress(strain)]
    }));
    let largest = stress(0.15) * (-0.15f64).exp();
    let (reached, stopped) = carried(400.0 * SIDE * SIDE, Hardening::Curve(points));
    assert!(stopped.is_some(), "it carried more than its largest force");
    assert!(
        close(reached * 400.0, largest, 5e-3),
        "carried {} MPa, right {largest} MPa",
        reached * 400.0
    );
}
