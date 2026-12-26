// SPDX-License-Identifier: MIT
//! A block sliding with friction (mitcad#1335 section 16, phase 4): a
//! slider pressed onto a fixed base and pushed along it by a prescribed
//! displacement of its top. Sliding, the push needs exactly the friction
//! force μ N (N the pressing load); a push too small to slide sticks (the
//! force below μ N). A frictionless contact needs no push; a separating
//! one (no sliding while touching) holds the slider like a bonded one.
//! The friction force is exact on every mesh; the refined mesh shows it.

use mitcad_fea::contact_analysis::ContactSolution;
use mitcad_fea::{
    ContactKind, ContactSettings, Control, Load, LoadKind, LoopProgress, Stage, StaticProblem,
    SupportKind, solve_contact_static,
};

use crate::blocks::{block, join};
use crate::setup::{STEEL_E, contact, direct, displacement, material, problem, relative, support};

const MU: f64 = 0.3;
const PRESSURE: f64 = 10.0;
/// The slider's 10 × 10 bottom.
const AREA: f64 = 100.0;

/// The base 20 × 20 × 5 fixed at z = 0 (tags 0 to 5); the slider
/// x, y ∈ [5, 15], z ∈ [5, 7] on it (tags 6 to 11), its top pressed and
/// pushed `push` along X (held along Y).
fn slider(kind: ContactKind, push: f64, fine: bool) -> StaticProblem {
    let k = if fine { 2 } else { 1 };
    let mesh = join(vec![
        block([0.0, 0.0, 0.0], [20.0, 20.0, 5.0], [2 * k, 2 * k, k]),
        block([5.0, 5.0, 5.0], [10.0, 10.0, 2.0], [2 * k, 2 * k, k]),
    ]);
    let mut setup = problem(
        mesh,
        &[("Base", 0), ("Slider", 0)],
        vec![material("Steel", STEEL_E, 0.3)],
    );
    setup.supports = vec![
        support("Ground", &[4], SupportKind::Fixed),
        support("Drive", &[11], displacement([Some(push), Some(0.0), None])),
    ];
    setup.loads = vec![Load {
        name: "Press".to_string(),
        kind: LoadKind::Pressure {
            faces: vec![11],
            pressure: PRESSURE,
        },
    }];
    setup.contacts = vec![contact("Slide", kind, &[10], &[5], 0.01)];
    setup
}

fn solve(setup: &StaticProblem) -> ContactSolution {
    solve_contact_static(
        setup,
        &[],
        None,
        &ContactSettings::default(),
        &direct(),
        &Control::none(),
    )
    .expect("solves")
}

/// The push's reaction along X and the contact's summary.
fn pushed(solved: &ContactSolution) -> (f64, mitcad_fea::ContactSummary) {
    let case = &solved.solution.cases[0];
    let drive = case
        .reactions
        .iter()
        .find(|r| r.support == "Drive")
        .expect("the drive's reaction");
    (drive.force[0], solved.contact.cases[0].contacts[0].clone())
}

#[test]
fn block_sliding_with_friction_needs_mu_n() {
    let normal = PRESSURE * AREA;
    for fine in [false, true] {
        let solved = solve(&slider(
            ContactKind::Friction { coefficient: MU },
            0.2,
            fine,
        ));
        let (push, summary) = pushed(&solved);
        assert!(
            relative(push, MU * normal) < 1e-4,
            "pushing force {push}, μN {}",
            MU * normal
        );
        assert!(relative(summary.normal_force, normal) < 1e-6);
        assert!(relative(summary.friction_force, MU * normal) < 1e-4);
        // All of it that touches slides (nearly all of it touches), about
        // the push far.
        assert!(
            relative(summary.sliding_area, summary.touching_area) < 1e-9,
            "{summary:?}"
        );
        assert!(summary.touching_area > 0.9 * AREA, "{summary:?}");
        let case = &solved.contact.cases[0];
        let slid = case
            .nodes
            .iter()
            .filter(|n| n.pressure > 0.0)
            .map(|n| n.sliding)
            .fold(0.0, f64::max);
        assert!(relative(slid, 0.2) < 0.01, "slid {slid}");
        // Path dependent: in load steps.
        assert_eq!(case.steps, 4);
    }
}

#[test]
fn block_pushed_too_little_sticks() {
    let normal = PRESSURE * AREA;
    let solved = solve(&slider(
        ContactKind::Friction { coefficient: MU },
        2e-5,
        false,
    ));
    let (push, summary) = pushed(&solved);
    assert!(push > 0.0 && push < MU * normal, "pushing force {push}");
    let sticking = summary.touching_area - summary.sliding_area;
    assert!(sticking > 0.5 * AREA, "{summary:?}");
}

#[test]
fn frictionless_and_separating_contacts() {
    let normal = PRESSURE * AREA;
    // Frictionless: the slider slides with no push.
    let solved = solve(&slider(ContactKind::Frictionless, 0.2, false));
    let (push, summary) = pushed(&solved);
    assert!(push.abs() < 1e-6 * normal, "pushing force {push}");
    assert!(relative(summary.normal_force, normal) < 1e-6);
    // Separating: touching, it does not slide; a push that would slide it
    // with a coefficient of 0.05 (the blocks' shear stiffness, about 1 to
    // 4 MN/mm, gives 100 to 400 N for 0.1 µm, above 0.05 N = 50 N) only
    // shears the blocks. The push stays below what would lift the slider's
    // trailing edge (its moment at the 2 high top within N L / 6), so the
    // whole face stays pressed.
    let solved = solve(&slider(ContactKind::Separating, 1e-4, false));
    let (push, summary) = pushed(&solved);
    assert!(push > 0.05 * normal, "pushing force {push}");
    assert!(summary.sliding_area < 1e-12, "{summary:?}");
    assert!(summary.touching_area > 0.9 * AREA, "{summary:?}");
}

/// Each step and iteration of the contacts' solve is told (mitcad#6789),
/// not the assembly's and the linear solver's stages in it.
#[test]
fn the_steps_and_iterations_are_told() {
    let told = std::cell::RefCell::new(Vec::new());
    let on_loop = |progress: LoopProgress| told.borrow_mut().push(progress);
    let on_stage = |stage: Stage, _: f64| {
        assert!(!matches!(stage, Stage::Assembly | Stage::Factorisation));
    };
    let control = Control::none()
        .with_progress(&on_stage)
        .with_loops(&on_loop);
    let solved = solve_contact_static(
        &slider(ContactKind::Friction { coefficient: MU }, 0.2, false),
        &[],
        None,
        &ContactSettings::default(),
        &direct(),
        &control,
    )
    .expect("solves");
    let mut told = told.into_inner();
    assert_eq!(told.pop(), Some(LoopProgress::Done));
    // The last iteration of each of the four steps.
    let mut last = [0; 4];
    for progress in told {
        let LoopProgress::Contact(at) = progress else {
            panic!("{progress:?}");
        };
        let case = &solved.contact.cases[0];
        assert_eq!(at.steps, 4);
        assert_eq!(at.load_case.as_ref(), Some(&case.load_case));
        let so_far = &mut last[at.step - 1];
        // The step's start and its first iteration are one.
        assert!(at.iteration == *so_far + 1 || (at.iteration, *so_far) == (1, 1));
        *so_far = at.iteration;
    }
    assert_eq!(
        last.iter().sum::<usize>(),
        solved.contact.cases[0].iterations
    );
}
