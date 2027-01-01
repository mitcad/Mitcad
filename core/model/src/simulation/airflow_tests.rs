// SPDX-License-Identifier: MIT
//! Airflow studies without a kernel (mitcad#6076): the file form of the
//! wind, the checks in words, the fluids, the results key, and the curves
//! around a section and along a path of a known flow (mitcad#8145).

use mitcad_flow::When;
use mitcad_flow::along::{PathPlace, along};
use mitcad_flow::around::around;
use mitcad_flow::field::Field;
use mitcad_flow::problem::Frame;
use mitcad_flow::surface::Surface;
use serde_json::json;

use super::airflow::{NamedFluid, StudyFluid, airflow_key};
use super::*;
use crate::transform::Transform;

fn study() -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Airflow1",
        "kind": "airflow",
        "bodies": [{"body": "F1.b0"}],
        "airflow": {"direction": [0, 1, 0], "speed": 20, "detail": "quick", "ground": 30}
    }))
    .unwrap()
}

#[test]
fn checks_refuse_in_words() {
    let refused = |change: &dyn Fn(&mut SimulationStudy)| {
        let mut study = study();
        change(&mut study);
        study.check().unwrap_err()
    };
    assert_eq!(
        refused(&|s| s.airflow.direction = [0.0; 3]),
        "Airflow1: the flow needs a direction"
    );
    assert_eq!(
        refused(&|s| s.airflow.speed = -1.0),
        "Airflow1: the flow's speed must be positive"
    );
    assert_eq!(
        refused(&|s| s.airflow.cell_size = Some(0.0)),
        "Airflow1: the cell size must be positive"
    );
    assert_eq!(
        refused(&|s| s.airflow.ground = Some(-2.0)),
        "Airflow1: the gap to the ground must be positive"
    );
    assert_eq!(
        refused(&|s| s.kind = StudyKind::Static),
        "Airflow1: only an external flow study takes an incoming flow"
    );
    // What the wind alone keeps from being solved.
    let mut fast = study();
    fast.airflow.speed = 150.0;
    fast.check().unwrap();
    assert!(fast.airflow.problems()[0].contains("one density"));
    let mut hot = study();
    hot.airflow.fluid = StudyFluid::Named(NamedFluid::Water);
    hot.airflow.temperature = 120.0;
    assert!(hot.airflow.problems()[0].contains("the water's temperature"));
}

/// The wind, the bodies' shapes and their places make the key; the name
/// and what another kind of study takes do not.
#[test]
fn the_key_follows_the_wind_and_the_bodies() {
    let study = study();
    let body = study.bodies[0].body;
    let here = [Transform::IDENTITY];
    let key = airflow_key(&study, &[(body, 7)], &here);
    let mut renamed = study.clone();
    renamed.name = "Tunnel".to_owned();
    renamed.contact_tolerance = 3.0;
    assert_eq!(airflow_key(&renamed, &[(body, 7)], &here), key);
    let mut faster = study.clone();
    faster.airflow.speed = 21.0;
    assert_ne!(airflow_key(&faster, &[(body, 7)], &here), key);
    assert_ne!(airflow_key(&study, &[(body, 8)], &here), key);
    let mut moved = Transform::IDENTITY;
    moved.translation = [0.0, 0.0, 5.0];
    assert_ne!(airflow_key(&study, &[(body, 7)], &[moved]), key);
}

/// The twelve triangles of a block, outwards; `cavity`: into it.
fn block(low: [f64; 3], high: [f64; 3], cavity: bool) -> Vec<[[f64; 3]; 3]> {
    let mut out = Vec::new();
    for d in 0..3 {
        for far in [false, true] {
            let corner = |u: bool, v: bool| {
                let mut p = [0.0; 3];
                p[d] = if far { high[d] } else { low[d] };
                let (e, f) = ((d + 1) % 3, (d + 2) % 3);
                p[e] = if u { high[e] } else { low[e] };
                p[f] = if v { high[f] } else { low[f] };
                p
            };
            let [a, b, c, e] = [
                corner(false, false),
                corner(true, false),
                corner(true, true),
                corner(false, true),
            ];
            for [p, q, r] in [[a, b, c], [a, c, e]] {
                out.push(if far != cavity { [p, q, r] } else { [p, r, q] });
            }
        }
    }
    out
}

const AXES: Frame = Frame {
    origin: [0.0; 3],
    axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
};

/// A pressure that falls upwards and rises along the flow.
fn known(p: [f64; 3]) -> f64 {
    0.02 * p[0] - 0.1 * p[2]
}

/// The coefficient around a section (mitcad#8145): the outer outlines alone,
/// front to end on two sides, each body by its own length.
#[test]
fn a_section_gives_the_pressure_around_each_body() {
    let within = |p: [f64; 3], low: [f64; 3], high: [f64; 3]| {
        (0..3).all(|d| p[d] > low[d] && p[d] < high[d])
    };
    let first = ([-10.0, -4.0, -4.0], [6.0, 4.0, 4.0]);
    let second = ([10.0, -4.0, -2.0], [14.0, 4.0, 2.0]);
    let beside = ([-10.0, 8.0, -4.0], [6.0, 12.0, 4.0]);
    // Over a part of the first body the cells see nothing.
    let gap = ([-4.0, -20.0, 4.0], [0.0, 20.0, 8.0]);
    let field = Field::sampled(40, 1.0, |p| {
        let solid = [first, second, beside, gap]
            .iter()
            .any(|(low, high)| within(p, *low, *high));
        (!solid).then(|| ([1.0, 0.0, 0.0], known(p)))
    });
    let mut hollow = block(first.0, first.1, false);
    hollow.extend(block([-8.0, -2.0, -2.0], [4.0, 2.0, 2.0], true));
    let surface = Surface::of(
        &[
            hollow,
            block(second.0, second.1, false),
            block(beside.0, beside.1, false),
        ],
        1.0,
    );
    let cut = |origin, normal| around(&surface, &field, &AXES, When::Mean, origin, normal);

    let outlines = cut([0.0, 0.5, 0.0], [0.0, 1.0, 0.0]).expect("along the flow");
    assert_eq!(outlines.iter().map(|o| o.body).collect::<Vec<_>>(), [0, 1]);
    for (outline, (low, high)) in outlines.iter().zip([first, second]) {
        assert_eq!(outline.sides.each_ref().map(|s| s.name), ["upper", "lower"]);
        for (side, z) in outline.sides.iter().zip([high[2], low[2]]) {
            assert_eq!(side.runs.len(), 1, "the cavity counts");
            let run = &side.runs[0];
            assert_eq!((run[0].along, run[run.len() - 1].along), (0.0, 1.0));
            assert!(run.windows(2).all(|w| w[0].along <= w[1].along));
            for place in run {
                let x = low[0] + place.along * (high[0] - low[0]);
                assert!((place.point[0] - x).abs() < 1e-9 && (place.point[1] - 0.5).abs() < 1e-9);
                if x < low[0] + 2.1 || x > high[0] - 2.1 {
                    continue; // the normals turn there
                }
                assert_eq!(place.point[2], z);
                // The colors are those of the flow a cell off the surface.
                let expected = known([x, 0.5, z + z.signum()]);
                match place.pressure {
                    Some(value) => assert!((value - expected).abs() < 0.012, "{x}: {value}"),
                    None => assert!(z == 4.0 && (-6.1..2.1).contains(&x), "{x} at {z}"),
                }
            }
        }
    }
    // The gap breaks the upper side alone.
    let missing = |side: usize| {
        outlines[0].sides[side].runs[0]
            .iter()
            .filter(|p| p.pressure.is_none())
            .count()
    };
    assert!(missing(0) > 0);
    assert_eq!(missing(1), 0);

    // A plane that lies flat has no upper side; one that misses cuts nothing,
    // and one square to the flow has no front.
    let flat = cut([0.0; 3], [0.0, 0.0, -1.0]).expect("along the flow");
    assert_eq!(flat.len(), 3);
    assert_eq!(flat[0].sides.each_ref().map(|s| s.name), ["+y", "-y"]);
    assert!(flat[0].sides[0].runs[0].iter().any(|p| p.point[1] == 4.0));
    assert_eq!(cut([0.0, 17.0, 0.0], [0.0, 1.0, 0.0]), Some(Vec::new()));
    assert_eq!(cut([0.0; 3], [1.0, 0.0, 0.0]), None);
}

/// The values along a path (mitcad#8145): the body's colors on its edge, the
/// cells' own in the open flow, nothing in a body, also in one that is too
/// thin for the cells.
#[test]
fn a_path_reads_the_surface_and_the_flow() {
    let (low, high) = ([-6.0, -4.0, -4.0], [6.0, 4.0, 4.0]);
    let field = Field::sampled(40, 1.0, |p| {
        let solid = (0..3).all(|d| p[d] > low[d] && p[d] < high[d]);
        (!solid).then(|| ([1.0 + 0.01 * p[2], 0.0, 0.0], known(p)))
    });
    let surface = Surface::of(
        &[
            block(low, high, false),
            block([-6.0, -4.0, 9.0], [6.0, 4.0, 9.2], false),
        ],
        1.0,
    );
    let read = |point: [f64; 3], edge: bool| {
        along(&surface, &field, When::Mean, &[PathPlace { point, edge }])
            .remove(0)
            .map(|read| read.value(|at| at.pressure))
    };
    let colors = surface.beside(&field, When::Mean);
    let mut edge = 0;
    for (p, color) in surface.points.iter().zip(&colors) {
        if p[1] == 4.0 && p[2] == 4.0 {
            edge += 1;
            // The triangles deviate from a round body's edge.
            let value = read([p[0], p[1] + 0.1, p[2]], true).expect("a color");
            assert!((value - color.expect("a flow").pressure).abs() < 1e-9);
        }
    }
    assert!(edge > 5);
    for point in [[-12.0, 0.3, 1.0], [15.0, -7.0, 2.2], [0.0, 0.0, 5.7]] {
        let own = field.at(point, When::Mean).expect("a flow").pressure;
        assert_eq!(read(point, false), Some(own));
        assert!((own - known(point)).abs() < 1e-3);
    }
    assert_eq!(read([0.0, 0.0, 0.0], false), None);
    assert!(field.at([0.3, 0.2, 9.1], When::Mean).is_some());
    assert_eq!(read([0.3, 0.2, 9.1], false), None);
    assert_eq!(read([30.0, 0.0, 0.0], false), None);
}
