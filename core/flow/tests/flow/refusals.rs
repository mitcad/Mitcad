// SPDX-License-Identifier: MIT
//! What the solver refuses, in words, before it lays anything out.

use std::sync::atomic::AtomicBool;

use mitcad_flow::{Compute, Control, Detail, FlowError, Problem, Travel, Tunnel, solve_with};

use crate::common::{block, wind};

fn cube() -> Problem {
    wind(block([0.0; 3], [100.0; 3]), 100.0, 100.0, 10.0)
}

fn refusal(change: impl Fn(&mut Problem)) -> String {
    let mut problem = cube();
    change(&mut problem);
    match Tunnel::new(&problem) {
        Err(FlowError::Setup(text)) => text,
        Err(other) => panic!("refused otherwise: {other}"),
        Ok(_) => panic!("not refused"),
    }
}

#[test]
fn a_set_up_that_cannot_be_solved_says_why() {
    assert!(Tunnel::new(&cube()).is_ok());
    for (change, words) in [
        (
            Box::new(|p: &mut Problem| p.speed = 150.0) as Box<dyn Fn(&mut Problem)>,
            "one density",
        ),
        (Box::new(|p| p.speed = 0.0), "speed must be positive"),
        (Box::new(|p| p.direction = [0.0; 3]), "direction"),
        (Box::new(|p| p.fluid.viscosity = 1e4), "too slow and sticky"),
        (Box::new(|p| p.fluid.density = 0.0), "density"),
        (Box::new(|p| p.bodies.clear()), "no body"),
        (
            Box::new(|p| {
                p.bodies[0].iter_mut().for_each(|t| t.swap(0, 1));
            }),
            "enclose a volume",
        ),
        (Box::new(|p| p.bodies[0][0][0][0] = f64::NAN), "not finite"),
        (Box::new(|p| p.detail = Detail::Cell(20.0)), "too large"),
        (Box::new(|p| p.detail = Detail::Cell(0.1)), "too small"),
        (Box::new(|p| p.detail = Detail::Cell(-1.0)), "positive"),
        (Box::new(|p| p.ground = Some(5.0)), "two cells"),
        (
            Box::new(|p| {
                p.ground = Some(50.0);
                p.direction = [0.0, 0.0, 1.0];
            }),
            "ground",
        ),
    ] {
        let text = refusal(change);
        assert!(text.contains(words), "{text:?} without {words:?}");
    }
}

/// A solve too large for the memory speaks of the flow of any fluid, in a
/// cooling study of its air; the other refusals are the same in both
/// (mitcad#7164).
#[test]
fn a_cooling_keeps_its_own_words_of_the_memory() {
    let memory = FlowError::Memory {
        needed: 5 << 20,
        limit: 2 << 20,
    };
    for (error, starts) in [
        (memory, "needs 5 MiB of memory and 2 MiB may be used"),
        (FlowError::TooLarge, "does not fit in memory"),
    ] {
        assert!(error.to_string().starts_with(&format!("the flow {starts}")));
        assert!(error.of_air().starts_with(&format!("the airflow {starts}")));
    }
    assert_eq!(
        FlowError::Cancelled.of_air(),
        FlowError::Cancelled.to_string()
    );
}

#[test]
fn a_solve_that_does_not_fit_or_is_cancelled_says_so() {
    let problem = cube();
    let small = Control::none().with_memory(1 << 20);
    let plan = Travel::default();
    assert!(matches!(
        solve_with(&problem, &small, &plan, Compute::Cpu),
        Err(FlowError::Memory { .. })
    ));
    let stop = AtomicBool::new(true);
    let cancelled = Control::none().with_cancel(&stop);
    assert_eq!(
        solve_with(&problem, &cancelled, &plan, Compute::Cpu).err(),
        Some(FlowError::Cancelled)
    );
    let no_gpu = Control::none().with_gpu(false);
    assert_eq!(
        solve_with(&problem, &no_gpu, &plan, Compute::Gpu).err(),
        Some(FlowError::NoGpu)
    );
}
