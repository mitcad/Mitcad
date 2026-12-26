// SPDX-License-Identifier: MIT
//! The elements' forces and tangent on several threads, and the one analysis
//! of the tangent's pattern (mitcad#7009): a nonlinear solve evaluates every
//! element and factorises once per iteration.

use super::*;

use crate::material::Material;
use crate::setup::{BodySetup, Selection, Support};

#[path = "../tests/solver/support/mod.rs"]
mod support;

const GLOBAL: [Vec3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A bar of more elements than one batch on three threads, held at its foot,
/// its top pressed down.
fn pressed_bar() -> StaticProblem {
    let held = |name: &str, face: u32, kind: SupportKind| Support {
        name: name.to_string(),
        selection: Selection::faces(&[face]),
        kind,
    };
    StaticProblem {
        mesh: support::block([3.0, 3.0, 20.0], [3, 3, 20]),
        bodies: vec![BodySetup {
            name: "Bar".to_string(),
            material: 0,
        }],
        materials: vec![Material {
            name: "Aluminum".to_string(),
            youngs_modulus: Some(70_000.0),
            poisson_ratio: Some(0.33),
            density: Some(2.7e-9),
            yield_strength: None,
        }],
        supports: vec![
            held("Foot", 4, SupportKind::Fixed),
            held(
                "Top",
                5,
                SupportKind::Displacement {
                    axes: GLOBAL,
                    values: [None, None, Some(-1.0)],
                },
            ),
        ],
        ..StaticProblem::default()
    }
}

/// `f` with the solve of [`pressed_bar`], its material yielding at 50 MPa.
fn on_a_run<T>(f: impl FnOnce(&Run) -> T) -> T {
    let problem = pressed_bar();
    let hardening = [Some(Hardening::Bilinear {
        yield_strength: 50.0,
        tangent_modulus: 700.0,
    })];
    let laws = BodyLaws {
        hardening: &hardening,
        ..BodyLaws::default()
    };
    let settings = NonlinearSettings::default();
    let model = Model::check(&problem, &laws, &settings).expect("a complete study");
    let system = System::of(&problem, &model.checked, true).expect("free nodes");
    let loading = Loading::of(&problem, &model, &settings).expect("no loads");
    let near = analysis::rigid_modes(
        &problem.mesh,
        &system.bases,
        &system.equations,
        system.count,
    );
    f(&Run {
        problem: &problem,
        model: &model,
        system: &system,
        loading: &loading,
        touching: None,
        settings: &settings,
        solver: &SolverSettings::default(),
        near: &near,
        control: &Control::none(),
        plan: OnceCell::new(),
    })
}

#[test]
fn the_forces_and_the_tangent_are_the_same_on_any_number_of_threads() {
    on_a_run(|run| {
        let mesh = run.mesh();
        assert!(mesh.elements.len() > 3 * ELEMENTS_PER_THREAD);
        // A place without a pattern, some of its points past yield.
        let x: Vec<f64> = (0..run.system.count)
            .map(|k| 1e-3 * (k as f64 * 0.7).sin())
            .collect();
        let u = run.system.displacements(&x, 0.01);
        let bases = run.system.bases_at(&x);
        let committed = vec![[PointState::default(); 4]; mesh.elements.len()];
        let on = |workers: usize| {
            run.evaluate_on(workers, &u, &bases, &committed, &[], true, 0.01)
                .ok()
                .expect("no element turns inside out")
        };
        let one = on(1);
        assert!(one.states.iter().flatten().any(|state| state.alpha > 0.0));
        assert!(one.prescribed.iter().any(|value| *value != 0.0));
        let matrix = one.matrix.as_ref().expect("asked for");
        assert!(matrix.diagonal().iter().all(|value| *value != 0.0));
        for workers in [2, 3, 8] {
            let several = on(workers);
            assert!(several.matrix == one.matrix, "{workers} threads");
            assert!(several.internal == one.internal, "{workers} threads");
            assert!(several.prescribed == one.prescribed, "{workers} threads");
            assert!(several.states == one.states, "{workers} threads");
        }
    });
}

#[test]
fn the_tangents_pattern_is_analysed_once() {
    on_a_run(|run| {
        let x = vec![0.0; run.system.count];
        let u = run.system.displacements(&x, 0.0);
        let bases = run.system.bases_at(&x);
        let committed = vec![[PointState::default(); 4]; run.mesh().elements.len()];
        let factor = || {
            let evaluation = run
                .evaluate(&u, &bases, &committed, &[], true, 0.0)
                .ok()
                .expect("nothing has moved");
            let matrix = evaluation.matrix.expect("asked for");
            let mut moved = vec![0.0; run.system.count];
            match run.tangent(matrix, &bases, &u, None, 0.0, &mut moved) {
                Ok(Prepared::Direct(ldlt)) => ldlt,
                Ok(Prepared::Iterative(_)) => panic!("a small system is factorised"),
                Err(e) => panic!("{e}"),
            }
        };
        let (first, second) = (factor(), factor());
        assert!(Arc::ptr_eq(first.symbolic(), second.symbolic()));
    });
}
