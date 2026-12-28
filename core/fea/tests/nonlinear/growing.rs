// SPDX-License-Identifier: MIT
//! A load step that was halved grows back to a whole one once its parts
//! converge easily (mitcad#6954, GitHub mitcad/Mitcad#1989): a leaning strut
//! of the reported lattice, 2.4 mm thick, pressed down far past yield along
//! points of the reported stress–strain curve. In the report a part twice as
//! large failed after every two that converged, a thousand times over, and no
//! load step was ever whole.

use crate::common::{GLOBAL, close, direct, problem, support};
use crate::support::{MidNodes, mapped};

use mitcad_fea::{
    Control, Hardening, Material, NonlinearSettings, NonlinearSolution, StaticProblem, SupportKind,
    solve_nonlinear,
};

const SIDE: f64 = 2.4;
const HEIGHT: f64 = 7.5;
/// How far the top is pressed down (mm), and in how many load steps: each as
/// large as one of the report's hundred (0.1 mm).
const DOWN: f64 = 0.9;
const STEPS: usize = 9;

fn strut() -> StaticProblem {
    let mesh = mapped([2, 2, 6], MidNodes::Straight, |p| {
        [p[0] * SIDE + p[2] * HEIGHT, p[1] * SIDE, p[2] * HEIGHT]
    });
    let mut setup = problem(mesh, "Strut");
    setup.materials = vec![Material {
        name: "Aluminum".to_string(),
        youngs_modulus: Some(70_000.0),
        poisson_ratio: Some(0.33),
        density: Some(2.7e-9),
        yield_strength: None,
    }];
    setup.supports = vec![
        support("Foot", &[4], SupportKind::Fixed),
        support(
            "Top",
            &[5],
            SupportKind::Displacement {
                axes: GLOBAL,
                values: [None, None, Some(-DOWN)],
            },
        ),
    ];
    setup
}

/// The strut pressed with at most `max_iterations` in an increment.
fn pressed(max_iterations: usize) -> NonlinearSolution {
    let curve = Hardening::Curve(vec![
        [0.440933, 47.592701],
        [0.837363, 58.300854],
        [1.254922, 65.237106],
        [1.803063, 71.368614],
    ]);
    let settings = NonlinearSettings {
        steps: STEPS,
        max_iterations,
        max_bisections: 10,
        ..NonlinearSettings::default()
    };
    let solution = solve_nonlinear(
        &strut(),
        &[Some(curve)],
        &settings,
        &direct(),
        &Control::none(),
    )
    .expect("the strut solves");
    let summary = &solution.summary;
    for increment in &summary.increments {
        println!(
            "{:.4} to {:.4}: converged {}, residuals {:.0e}",
            increment.from,
            increment.to,
            increment.converged,
            Residuals(&increment.residuals)
        );
    }
    assert!(summary.stopped.is_none(), "{:?}", summary.stopped);
    assert_eq!(summary.factors.len(), STEPS);
    solution
}

struct Residuals<'a>(&'a [f64]);

impl std::fmt::LowerExp for Residuals<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for value in self.0 {
            std::fmt::LowerExp::fmt(value, f)?;
            f.write_str(" ")?;
        }
        Ok(())
    }
}

/// The first load step, in which a hinge yields through, is too much for six
/// iterations and is halved. Its parts converge easily, so the step grows back
/// and the last load steps are taken whole, none of them failing.
#[test]
fn a_halved_step_grows_back_to_a_whole_one() {
    let solution = pressed(6);
    let increments = &solution.summary.increments;
    let whole = |from: f64, to: f64| close(to - from, 1.0 / STEPS as f64, 1e-9);
    assert!(!increments[0].converged && whole(increments[0].from, increments[0].to));
    let last_failed = increments
        .iter()
        .rposition(|i| !i.converged)
        .expect("the first one failed");
    // A size that failed is not tried again after every two that converge.
    assert!(last_failed < 6, "increment {last_failed} failed");
    assert!(
        increments
            .iter()
            .any(|i| i.converged && !whole(i.from, i.to))
    );
    let tail = increments
        .iter()
        .rev()
        .take_while(|i| i.converged && whole(i.from, i.to))
        .count();
    assert!(tail >= 3, "only the last {tail} load steps were whole");
}
