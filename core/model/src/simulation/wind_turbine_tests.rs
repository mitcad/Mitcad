// SPDX-License-Identifier: MIT
//! Wind turbine studies without a kernel (mitcad#8139): the checks and the
//! keys; a modelled turbine read, its wind side found and turned round,
//! solved, compared and kept in the results folder; and the document's side
//! with the mock kernel, whose body is no rotor.

use mitcad_airfoil::Outline;
use mitcad_propeller::{Control, WindSide};
use mitcad_tetmesh::Triangulation;
use mitcad_vec3 as v3;
use serde_json::json;

use super::blades::BladeSurface;
use super::cache::ResultsFolder;
use super::kept::Snapshot;
use super::propeller_tests::modelled;
use super::rotor_study::RotorStudy;
use super::wind_turbine::*;
use super::*;
use crate::Document;
use crate::document::PreparedWindTurbine;
use crate::testing::{MockKernel, unique_temp_dir};
use crate::transform::Transform;

fn turbine_study() -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "WindTurbine1", "kind": "wind_turbine", "bodies": [{"body": "F3.b0"}],
        "wind_turbine": {"wind_speed": 8, "rotation_speed": 900}
    }))
    .unwrap()
}

/// A rotor of 1 m about z whose leading edges are turned toward +z, twisted
/// for a tip speed ratio of 6. A wind turbine's camber is negative: seen as a
/// propeller it is bent the other way.
fn surface(camber: f64) -> BladeSurface {
    let mesh = modelled::Modelled {
        blades: 3,
        radius: 500.0,
        hub: 60.0,
        bore: 10.0,
        chord: |r| 75.0 - 0.09 * r,
        twist: |r| (500.0 / (9.0 * r)).atan() - 0.06,
        section: Outline::naca4(camber, 0.4, 0.12),
        ahead: true,
        up: true,
    }
    .mesh();
    let body = Triangulation {
        faces: vec![0; mesh.triangles.len()],
        points: mesh.points,
        triangles: mesh.triangles,
    };
    BladeSurface::of(&[body], &[])
}

#[test]
fn checks_refuse_in_words() {
    let refused = |values: serde_json::Value| {
        let mut study = turbine_study();
        study.wind_turbine = serde_json::from_value(values).unwrap();
        study.check().unwrap_err()
    };
    assert_eq!(
        refused(json!({"wind_speed": -1})),
        "WindTurbine1: the wind speed must be from 0 to 100 m/s"
    );
    assert_eq!(
        refused(json!({"rotation_speed": 1e6})),
        "WindTurbine1: the rotation speed must be from 0 to 200000 rpm"
    );
    assert_eq!(
        refused(json!({"blade_start": 0})),
        "WindTurbine1: the blades must begin at a distance above 0"
    );
    let mut plain = turbine_study();
    plain.kind = StudyKind::Propeller;
    assert_eq!(
        plain.check().unwrap_err(),
        "WindTurbine1: only a wind turbine study takes a wind turbine's operating point"
    );
    // The keys: the blades are read once for every operating point and for
    // both sides of the wind, the results are not.
    let values = turbine_study().wind_turbine;
    let mut turned = values.clone();
    turned.wind_from_other_side = true;
    turned.wind_speed = 9.0;
    let bodies = [(7, Transform::IDENTITY)];
    assert_eq!(values.blade_key(&bodies), turned.blade_key(&bodies));
    assert_ne!(values.key(&bodies), turned.key(&bodies));
}

/// The wind is found on the side the leading edges are turned to, whichever
/// way the blades are cambered; a wrong camber and the wind from the other
/// side are told and give less.
#[test]
fn a_turbine_is_read_solved_and_kept() {
    let mut values = turbine_study().wind_turbine;
    let blades = values.read(&surface(-0.04), &Control::none()).unwrap();
    let facing = WindFacing::find(&values, &blades, &Control::none()).unwrap();
    assert_eq!(facing.side, WindSide::Front);
    assert!(!facing.bent_wrong);
    let results = values
        .solve("0a1b".to_owned(), &blades, &Control::none())
        .unwrap();
    let shape = &results.shape;
    assert_eq!(shape.blades, 3);
    assert!((shape.radius - 500.0).abs() < 0.2, "{}", shape.radius);
    assert!(v3::dot(shape.wind_direction, [0.0, 0.0, -1.0]) > 0.999_99);
    let best = results.curves.best.expect("a best speed");
    assert!(best.power >= results.performance.power && results.performance.power > 0.0);
    assert!(results.starting_torque > 0.0);
    assert!(results.ring_at([20.0, 0.0, 0.0]).is_none());
    assert_eq!(
        results.ring_at([0.0, 900.0, 0.0]),
        results.performance.rings.last()
    );

    let kept = Snapshot::of(&results);
    assert_eq!(kept.number("power"), Some(results.performance.power));
    assert_eq!(kept.number("best_rotation_speed"), Some(rpm(best.rotation)));
    let of = |name: &str| kept.curves.iter().find(|c| c.name == name).unwrap();
    assert_eq!(of("power_coefficient").over, "tip_speed_ratio");
    assert_eq!(of("power").over_unit, "m/s");

    let folder = ResultsFolder::new(unique_temp_dir("wind-turbine-cache"));
    let path = folder.write_light(&results).unwrap();
    assert!(path.ends_with("0a1b.wind-turbine.json"));
    assert_eq!(
        folder.read_light::<WindTurbineResults>("0a1b").unwrap(),
        Some(results)
    );
    assert_eq!(folder.clear().unwrap(), 1);

    // The wind turned round: the other way down the axis, the rotor seen
    // from its other side, and less power at the same speed.
    values.wind_from_other_side = true;
    let turned = WindFacing::find(&values, &blades, &Control::none()).unwrap();
    assert_eq!(turned.side, WindSide::Behind);
    assert_eq!(turned.direction, v3::scale(facing.direction, -1.0));
    assert_eq!(turned.clockwise, !facing.clockwise);
    assert!(turned.bent_wrong);

    // A propeller's camber in the same blades.
    values.wind_from_other_side = false;
    let blades = values.read(&surface(0.04), &Control::none()).unwrap();
    let facing = WindFacing::find(&values, &blades, &Control::none()).unwrap();
    assert_eq!(facing.side, WindSide::Front);
    let notes = facing.notes(&blades);
    assert!(
        notes.iter().any(|n| n.contains("cambered the wrong way")),
        "{notes:?}"
    );
}

/// The document's side: the study named by its type, what it lacks, and a
/// body that is no rotor, refused in a wind turbine's words by the query and
/// by the solve.
#[test]
fn the_document_keeps_a_wind_turbine_study() {
    let mut doc = Document::new(MockKernel::default());
    let block: crate::features::FeatureDef<crate::ValueInput> = serde_json::from_value(json!({
        "type": "box", "plane": {"type": "origin", "plane": "xy"},
        "corner": [0, 0], "length": 100, "width": 20, "height": 10, "operation": "new_body"
    }))
    .unwrap();
    doc.add_feature(&block, None).unwrap();
    let body = StudyBody {
        body: doc.bodies()[0].uid,
        occurrence: Default::default(),
    };
    let mut study = SimulationStudy::new("", vec![body]);
    study.kind = StudyKind::WindTurbine;
    let name = doc.add_simulation_study(study).unwrap();
    assert_eq!(name, "WindTurbine1");
    assert_eq!(
        doc.simulation_check(&name).unwrap(),
        [
            "there is no wind: the wind speed is not set",
            "the rotation speed is not set"
        ]
    );
    let mut windy = doc.simulation_study(&name).unwrap().clone();
    windy.wind_turbine.wind_speed = 8.0;
    windy.wind_turbine.rotation_speed = 900.0;
    windy.wind_turbine.axis = Some(AxisSpec {
        origin: [0.0, 1000.0, 0.0],
        direction: [1.0, 0.0, 0.0],
    });
    doc.edit_simulation_study(&name, windy).unwrap();
    assert!(doc.simulation_check(&name).unwrap().is_empty());
    let why = doc.simulation_wind(&name).unwrap_err().to_string();
    assert!(
        why.contains("pick the axis the wind turbine turns about"),
        "{why}"
    );
    let job = match doc.prepare_wind_turbine_solve(&name, None) {
        Ok(PreparedWindTurbine::Job(job)) => job,
        _ => panic!("a job"),
    };
    assert_eq!(job.run().unwrap_err(), why);
    assert!(doc.wind_turbine_results(&name).is_none());
    assert!(matches!(
        doc.prepare_simulation_solve(&name, None),
        Err(e) if e.to_string().contains("without a mesh")
    ));
    let not = doc.simulation_blade(&name).unwrap_err().to_string();
    assert_eq!(not, "WindTurbine1 is not a propeller study");
}
