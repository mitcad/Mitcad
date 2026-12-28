// SPDX-License-Identifier: MIT
//! The stress the lightest shape is held under is the highest in its voxels
//! (mitcad#6645): a bar bent by a pure moment, 2, 3, 4 and 8 voxels thick,
//! has M·c/I at its surface. And what is said of a search whose rounds end
//! before a body holds, or before the design has settled.

use mitcad_fea::topology::lightest::{Found, LightestEnd, Wanted};
use mitcad_fea::topology::lightest_shape::{AnalysedShape, optimise_lightest};
use mitcad_fea::topology::voxel_model;
use mitcad_fea::{
    Axis, BodySetup, Control, FeaError, Load, LoadKind, Selection, StaticProblem, Support,
    SupportKind, TopologyResult, TopologySettings,
};

use crate::mesh::{body, side, steel};

const H: f64 = 2.0;
const LENGTH: usize = 12;
const WIDTH: usize = 3;
const MOMENT: f64 = 10_000.0;

/// A bar held so that it bends freely: its left end slides in its plane, its
/// back face is a symmetry plane, an edge holds its height.
fn bent_bar(thickness: usize) -> StaticProblem {
    let support = |name: &str, selection: Selection, kind: SupportKind| Support {
        name: name.to_owned(),
        selection,
        kind,
    };
    StaticProblem {
        mesh: body([LENGTH, thickness, WIDTH], H, &|_| true, &|_, at| side(at)),
        bodies: vec![BodySetup {
            name: "Bar".to_owned(),
            material: 0,
        }],
        materials: vec![steel(1e4)],
        supports: vec![
            support("End", Selection::faces(&[0]), SupportKind::Frictionless),
            support("Middle", Selection::faces(&[4]), SupportKind::Frictionless),
            support(
                "Edge",
                Selection {
                    edges: vec![0],
                    ..Selection::default()
                },
                SupportKind::Displacement {
                    axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                    values: [None, Some(0.0), None],
                },
            ),
        ],
        loads: vec![Load {
            name: "Moment".to_owned(),
            kind: LoadKind::Moment {
                faces: vec![1],
                axis: Axis {
                    origin: [0.0, 0.5 * H * thickness as f64, 0.0],
                    direction: [0.0, 0.0, 1.0],
                },
                moment: MOMENT,
            },
        }],
        ..StaticProblem::default()
    }
}

/// The search on a bar with one iteration a round, every body of which has
/// the safety factor `factor`.
fn searched(thickness: usize, factor: f64) -> TopologyResult {
    let settings = TopologySettings {
        voxel_size: Some(H),
        max_iterations: 1,
        ..TopologySettings::default()
    };
    let model = voxel_model(&bent_bar(thickness), &settings, &[]).expect("a voxel model");
    let wanted = Wanted {
        safety_factor: 2.0,
        max_displacement: None,
    };
    let mut check = |result: &TopologyResult| -> Result<AnalysedShape<()>, FeaError> {
        let found = Found {
            amount: result.volume_fraction(),
            factor,
            layer_factor: None,
            kept_factor: None,
            displacement: 0.1,
        };
        // No nodes: its surface has nothing to grow by.
        Ok(AnalysedShape {
            found,
            nodes: Vec::new(),
            factors: Vec::new(),
            moved: Vec::new(),
            kept: (),
        })
    };
    let (result, _) = optimise_lightest(
        &model,
        &settings,
        wanted,
        &Control::none(),
        None,
        &mut check,
    )
    .expect("searches");
    result
}

#[test]
fn a_bent_bars_highest_stress_is_its_surfaces() {
    for thickness in [2, 3, 4, 8] {
        // The first design analysed is the full bar.
        let found = searched(thickness, 3.0).history[0].stress;
        let (width, height) = (H * WIDTH as f64, H * thickness as f64);
        let exact = 6.0 * MOMENT / (width * height * height);
        assert!(
            (found / exact - 1.0).abs() < 0.10,
            "{thickness} voxels: {found} MPa, M·c/I {exact} MPa"
        );
    }
}

#[test]
fn out_of_rounds_it_does_not_hold_and_says_so() {
    let search = searched(4, 1.2).lightest.expect("a search");
    assert_eq!(search.rounds.len(), 5);
    assert_eq!(search.end, LightestEnd::NotHeld);
    assert!(!search.holds());
    let said = search.message(false);
    assert!(
        said.starts_with(
            "the shape does not hold: its lowest safety factor is 1.2 of the 2 wanted"
        ),
        "{said}"
    );
}

#[test]
fn a_design_that_did_not_settle_is_not_said_to_have() {
    let search = searched(4, 3.0).lightest.expect("a search");
    assert_eq!(search.end, LightestEnd::Rounds);
    assert!(search.holds());
    assert!(search.rounds.iter().all(|round| !round.settled));
    let said = search.message(false);
    assert!(said.contains("more iterations"), "{said}");
}
