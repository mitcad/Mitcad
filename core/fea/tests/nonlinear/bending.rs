// SPDX-License-Identifier: MIT
//! A bar bent past yield (mitcad#6634): the stress is not the same
//! everywhere, so the plastic zone grows through the elements.

use crate::bar::{LENGTH, SIDE, bilinear};
use crate::common::{E, GLOBAL, NU, YIELD, close, direct, load, node_at, problem, support};
use crate::support::block;

use mitcad_fea::{
    Control, LoadKind, NonlinearSettings, Selection, Support, SupportKind, Target, solve_nonlinear,
};

/// A cantilever of square section and a perfectly plastic material carries
/// 1.4 times the tip force that first yields it (1.5 times is its collapse).
/// By beam theory a section under `m` times its yield moment bends
/// `1 / √(3 − 2 m)` times as much as at first yield, and so the tip sinks
/// `(5 − (3 + f) √(3 − 2 f)) / f²` times as far as there, `f` the force over
/// the first yield's: 1.547 at 1.4, where an elastic bar has 1.4. The shear
/// adds `6/5 P L / (G A)`.
///
/// The wall holds the section's length alone: one that holds its height too
/// keeps it from thinning where it yields and makes the bar 6 % stiffer than
/// a beam, which does not know of it. So the shear goes into the wall's face
/// as a load, and its lower edge (tag 14), which then carries nothing, holds
/// the height. An own solve of this mesh, written apart, sinks 0.3 % less
/// than the beam at step 4 and 2.6 % less at the end.
#[test]
fn a_cantilever_past_yield_sinks_as_beam_theory_says() {
    let past = 1.4_f64;
    let first = YIELD * SIDE.powi(3) / 6.0 / LENGTH;
    let force = past * first;
    let mut setup = problem(block([LENGTH, SIDE, SIDE], [16, 1, 4]), "Bar");
    setup.supports = vec![
        support(
            "Wall",
            &[0],
            SupportKind::Displacement {
                axes: GLOBAL,
                values: [Some(0.0), None, None],
            },
        ),
        support("Side", &[2], SupportKind::Frictionless),
        Support {
            name: "Height".to_string(),
            selection: Selection {
                edges: vec![14],
                ..Selection::default()
            },
            kind: SupportKind::Displacement {
                axes: GLOBAL,
                values: [None, None, Some(0.0)],
            },
        },
    ];
    let shear = |name: &str, face: u32, force: f64| {
        load(
            name,
            LoadKind::Force {
                target: Target::Faces(vec![face]),
                force: [0.0, 0.0, force],
            },
        )
    };
    setup.loads = vec![shear("Tip", 1, -force), shear("Wall's shear", 0, force)];
    let settings = NonlinearSettings {
        large_displacements: false,
        steps: 7,
        ..NonlinearSettings::default()
    };
    let solution = solve_nonlinear(
        &setup,
        &bilinear(0.0),
        &settings,
        &direct(),
        &Control::none(),
    )
    .expect("the bar solves");
    assert!(solution.summary.stopped.is_none());
    let [wall, tip] = [0.0, LENGTH].map(|x| node_at(&setup.mesh, [x, 0.5 * SIDE, 0.5 * SIDE]));
    let sunk = |step: usize| {
        let moved = &solution.steps.cases[step].displacement;
        moved[wall][2] - moved[tip][2]
    };
    let elastic = first * LENGTH.powi(3) / (3.0 * E * SIDE.powi(4) / 12.0);
    let shear = 1.2 * first * LENGTH / (E / (2.0 * (1.0 + NU)) * SIDE * SIDE);
    // Step 4 is 0.8 of the first yield's force: straight on the line.
    assert!(close(sunk(3), 0.8 * (elastic + shear), 0.02), "{}", sunk(3));
    let bent = (5.0 - (3.0 + past) * (3.0 - 2.0 * past).sqrt()) / (past * past);
    let right = bent * elastic + past * shear;
    assert!(close(sunk(6), right, 0.035), "{} for {right}", sunk(6));
}
