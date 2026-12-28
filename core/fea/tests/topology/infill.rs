// SPDX-License-Identifier: MIT
//! A printed part's infill and wall loops optimised (mitcad#6068,
//! `mitcad_fea::topology::infill`), on bars 10 × 10 mm with walls of
//! 0.5 mm lines and top and bottom layers of 0.5 mm together: a cantilever's
//! zones denser at its root and stiffer than the uniform infill of the same
//! mass, the wall search, and what is refused.

use mitcad_fea::printed::{PrintLayout, PrintedBody, PrintedSolid};
use mitcad_fea::topology::infill::lightest::LightestPrint;
use mitcad_fea::topology::infill::{
    InfillResults, InfillSettings, SHELL, TrialOutcome, optimise_infill,
};
use mitcad_fea::topology::lightest::{Found, Lightest, LightestEnd, Round, Wanted};
use mitcad_fea::{Control, FeaError, Load, LoadKind, StaticProblem, SupportKind};

use crate::common::{box_problem, face_force, on_faces};

const E: f64 = 3000.0;

fn body() -> PrintedBody {
    PrintedBody {
        solid: PrintedSolid {
            modulus: E,
            modulus_z: E,
            poisson: 0.3,
        },
        tensile: 50.0,
        tensile_z: 25.0,
        shear_z: 15.0,
        density: 1.2,
    }
}

/// One wall loop of 0.5 mm, two layers of 0.25 mm on top and bottom.
fn layout(infill: f64) -> PrintLayout {
    PrintLayout {
        layer_height: 0.25,
        line_width: 0.5,
        wall_loops: 1,
        top_layers: 2,
        bottom_layers: 2,
        infill_density: infill,
        infill_pattern: "gyroid".to_owned(),
        build: [0.0, 0.0, 1.0],
    }
}

/// A bar 40 × 10 × 10 fixed at x = 0 with `force` on its end.
fn cantilever(force: [f64; 3]) -> StaticProblem {
    let mut problem = box_problem([40.0, 10.0, 10.0], [8, 2, 2]);
    problem.supports = vec![on_faces("Wall", &[0], SupportKind::Fixed)];
    problem.loads = vec![face_force("Tip", &[1], force)];
    problem
}

fn settings(layout: &PrintLayout, loops: [u32; 2]) -> InfillSettings {
    InfillSettings {
        wall_loops: loops,
        voxel_size: Some(1.0),
        max_iterations: 40,
        ..InfillSettings::of(layout)
    }
}

fn run(
    problem: &StaticProblem,
    layout: &PrintLayout,
    settings: &InfillSettings,
) -> Result<InfillResults, FeaError> {
    let mut checked = 0;
    let results = optimise_infill(
        problem,
        layout,
        &body(),
        settings,
        &Control::none(),
        &mut |print| {
            checked += 1;
            // Its infill by place is given with each count's print.
            assert_eq!(print.field.is_none(), checked == 1);
            Ok((2.0, 3.0))
        },
        &|_| {},
    )?;
    let solved = results
        .trials
        .iter()
        .filter(|t| t.outcome == TrialOutcome::Solved)
        .count();
    assert_eq!(checked, solved + 1, "the uniform print and each count");
    Ok(results)
}

#[test]
fn a_cantilever_is_denser_at_its_root_and_stiffer_for_the_same_mass() {
    let layout = layout(0.25);
    let problem = cantilever([0.0, 0.0, -20.0]);
    let results = run(&problem, &layout, &settings(&layout, [1, 1])).expect("optimises");
    // A fixed count is kept.
    assert_eq!(results.wall_loops, 1);
    assert_eq!(results.trials.len(), 1);
    assert!(
        results.stiffness_gain() > 0.05,
        "{}",
        results.stiffness_gain()
    );
    // The budget by hand: the interior 39 × 9 × 9 at 25 %, the rest solid.
    let interior = 39.0 * 81.0;
    let mass = (4000.0 - interior + 0.25 * interior) * 1.2e-3;
    assert!(
        (results.budget - mass).abs() < 0.01 * mass,
        "{} against {mass}",
        results.budget
    );
    // The whole part's mass within 1 % of the budget, and no more than it.
    let trial = &results.trials[0];
    assert!(trial.mass <= results.budget * (1.0 + 1e-9));
    assert!(
        (trial.mass - results.budget).abs() < 0.01 * results.budget,
        "{} against {}",
        trial.mass,
        results.budget
    );
    assert!((results.uniform.mass - results.budget).abs() < 1e-9);
    // Ascending zones from the floor within the cap, their shares whole.
    let zones = &results.zones;
    assert!((2..=3).contains(&zones.len()), "{zones:?}");
    assert_eq!(zones[0].density, 0.1);
    assert!(zones.windows(2).all(|p| p[0].density < p[1].density));
    assert!(zones.last().is_some_and(|z| z.density <= 0.7));
    assert!((zones.iter().map(|z| z.share).sum::<f64>() - 1.0).abs() < 1e-9);
    // The root's half against the tip's.
    let mean = |range: std::ops::Range<usize>| {
        let inside: Vec<f64> = (0..results.level.len())
            .filter(|&c| {
                results.level[c] < SHELL && range.contains(&results.grid.cell_coords(c)[0])
            })
            .map(|c| zones[usize::from(results.level[c])].density)
            .collect();
        inside.iter().sum::<f64>() / inside.len() as f64
    };
    let (root, tip) = (mean(0..20), mean(20..40));
    assert!(root > 1.3 * tip, "{root} at the root, {tip} at the tip");
    // The compliance falls from the uniform start.
    let first = results.history[0];
    assert!(results.history.last().is_some_and(|c| *c < first));
}

#[test]
fn a_bar_bent_sideways_takes_more_walls_and_less_infill() {
    // Bent in the layers' plane, the walls lie where the bending is. With
    // infill of at most 50 % (a third of the solid's stiffness) one wall's
    // section reaches (10⁴ − 9⁴ + 0.333 · 9⁴) / 12 = 469 mm⁴ only when all of
    // it is that dense, far over the budget; two walls, 0.946 mm together
    // (mitcad#6645), with the infill that is left, 20 % even, have (10⁴ −
    // 0.91 · 9 · 8.11³) / 12 = 469 mm⁴ and more with it where the bending is.
    let layout = layout(0.3);
    let problem = cantilever([0.0, -20.0, 0.0]);
    let mut settings = settings(&layout, [1, 4]);
    settings.cap = 0.5;
    settings.max_iterations = 25;
    let results = run(&problem, &layout, &settings).expect("optimises");
    assert!(results.wall_loops > 1, "{:?}", results.trials);
    let chosen = results.chosen().expect("a count chosen");
    assert!(chosen.mean < 0.25, "{chosen:?}");
    assert!(chosen.compliance < results.trials[0].compliance);
    assert!((chosen.mass - results.budget).abs() < 0.01 * results.budget);
    // Four walls leave 36.3 × 6.3 × 9 inside: 1933 + 0.1 · 2067 mm³
    // against the budget's 841 + 0.3 · 3159: left out.
    assert_eq!(results.trials[3].outcome, TrialOutcome::TooHeavy);
    assert!(results.trials[3].mass > results.budget);
}

#[test]
fn what_cannot_be_optimised_is_refused_in_words() {
    let layout = layout(0.2);
    let mut problem = cantilever([0.0, 0.0, -20.0]);
    // Twelve loops of 0.5 mm fill the bar, 0.446 mm apart (mitcad#6645); the
    // study's own count does not.
    let results = run(&problem, &layout, &settings(&layout, [12, 12]));
    assert!(
        matches!(&results, Err(FeaError::Setup(text)) if text.contains("no interior is left for infill")),
        "{results:?}"
    );
    let results = run(&problem, &layout, &settings(&layout, [4, 5]));
    assert!(
        matches!(&results, Err(FeaError::Setup(text)) if text.contains("weighs more than the budget")),
        "{results:?}"
    );
    problem.loads.push(Load {
        name: "Weight".to_owned(),
        kind: LoadKind::Gravity {
            acceleration: [0.0, 0.0, -9810.0],
        },
    });
    let results = run(&problem, &layout, &settings(&layout, [1, 1]));
    assert!(
        matches!(&results, Err(FeaError::Setup(text)) if text.starts_with("load Weight: gravity is not taken")),
        "{results:?}"
    );
    // The same for a body that turns (mitcad#6074).
    problem.loads.pop();
    problem.loads.push(Load {
        name: "Spin".to_owned(),
        kind: LoadKind::Rotation {
            axis: mitcad_fea::Axis {
                origin: [0.0; 3],
                direction: [0.0, 0.0, 1.0],
            },
            speed: 100.0,
        },
    });
    let results = run(&problem, &layout, &settings(&layout, [1, 1]));
    assert!(
        matches!(&results, Err(FeaError::Setup(text)) if text.starts_with("load Spin: rotation is not taken")),
        "{results:?}"
    );
}

#[test]
fn the_results_file_keeps_the_search() {
    let layout = layout(0.25);
    let problem = cantilever([0.0, 0.0, -20.0]);
    let mut settings = settings(&layout, [1, 4]);
    settings.voxel_size = Some(2.0);
    settings.max_iterations = 5;
    let found = run(&problem, &layout, &settings).expect("optimises");
    let field = found.zone_field();
    let (law, _) = mitcad_fea::printed::infill_law(&layout.infill_pattern);
    let infills = mitcad_fea::printed::element_infills(&problem.mesh, law, &|p| field.at(p));
    let (_, mut printed) =
        mitcad_fea::printed::zoned_materials(&problem.mesh, &layout, &[body()], &infills)
            .expect("materials");
    // The elements' infill is within the zones' densities.
    assert_eq!(printed.infill.len(), problem.mesh.elements.len());
    assert!(printed.infill.iter().all(|d| (0.1..=0.7).contains(d)));
    printed.optimised = Some(Box::new(found));
    let stored = mitcad_fea::store::StoredResults {
        key: "infill".to_string(),
        mesh: problem.mesh.clone(),
        bodies: vec!["Bar".to_string()],
        mesh_info: String::new(),
        solution: mitcad_fea::StaticSolution {
            cases: Vec::new(),
            method: mitcad_fea::Method::Direct,
            dofs: 0,
            memory: 0,
            device: "CPU".to_owned(),
            gpu_full: None,
        },
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: None,
        topology: None,
        printed: Some(printed),
        vibration: None,
        impact: None,
    };
    let kept = |stored: &mitcad_fea::store::StoredResults| {
        let bytes = mitcad_fea::store::encode(stored);
        assert_eq!(
            &mitcad_fea::store::decode(&bytes).expect("read back"),
            stored
        );
    };
    kept(&stored);
    // The lightest print's search and the study's own print (mitcad#6645).
    let mut searched = stored;
    let optimised = searched
        .printed
        .as_mut()
        .and_then(|p| p.optimised.as_mut())
        .expect("the search");
    optimised.trials[0].outcome = TrialOutcome::TooWeak;
    optimised.trials[1].outcome = TrialOutcome::NotLighter;
    optimised.lightest = Some(LightestPrint {
        search: Lightest {
            wanted: Wanted {
                safety_factor: 2.0,
                max_displacement: None,
            },
            rounds: vec![Round {
                iterations: 0,
                settled: true,
                share: 0.1,
                found: Ok(Found {
                    amount: 1.9,
                    factor: 4.0,
                    layer_factor: Some(3.0),
                    kept_factor: None,
                    displacement: 0.1,
                }),
            }],
            chosen: Some(0),
            end: LightestEnd::Least,
            buckling: Vec::new(),
        },
        own: optimised.uniform.clone(),
    });
    kept(&searched);
}
