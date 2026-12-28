// SPDX-License-Identifier: MIT
//! Elastic supports, masses at points, liquids and loads on a part of a
//! face in a study (mitcad#6151): the file form, the checks in words, the
//! solver's problem from them on plain meshes, beams that carry a mass, the
//! results' key and the glyphs. The solver's own hand calculations are in
//! `mitcad-fea`'s tests/solver/conditions.rs, the design's sketches and
//! planes in the ctest cli.simulation_conditions.

use mitcad_fea::{Control, LoadArea};
use mitcad_vec3 as v3;
use serde_json::{Value, json};

use super::conditions::{
    conditions_key, liquid_in_design, notes, problems, refused_by_optimization,
};
use super::glyphs::{GlyphBody, study_glyphs};
use super::structural::{Idealisation, IdealisedBody, solve_structural};
use super::tests::{body_input, box_analysis, steel};
use super::*;

const SIZE: [f64; 3] = [40.0, 10.0, 10.0];
const STEEL_DENSITY: f64 = 7.85e-9;

fn study_of(supports: Value, loads: Value) -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "S", "bodies": [{"body": "F1.b0"}], "supports": supports, "loads": loads
    }))
    .expect("a study")
}

fn wall() -> Value {
    json!([{"name": "Wall", "faces": ["F1:left"], "type": "fixed"}])
}

fn solve(study: &SimulationStudy) -> mitcad_fea::StaticResult {
    solve_meshed(
        study,
        "k".to_owned(),
        vec![body_input("Block", SIZE)],
        String::new(),
        &Control::none(),
    )
    .expect("solves")
    .solution
    .cases
    .remove(0)
}

fn close(value: f64, expected: f64) {
    assert!(
        (value - expected).abs() <= 1e-6 * expected.abs(),
        "{value}, expected {expected}"
    );
}

/// The square from 10 to 20 along X and 2 to 8 along Y on the block's top.
fn square() -> LoadArea {
    LoadArea::new(
        [0.0, 0.0, 10.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        &[vec![[10.0, 2.0], [20.0, 2.0], [20.0, 8.0], [10.0, 8.0]]],
        0.01,
    )
    .expect("an area")
}

#[test]
fn the_conditions_are_read_and_written_back() {
    let supports = json!([
        {"name": "Rubber", "faces": ["F1:bottom"], "type": "elastic", "stiffness": 200.0},
        {"name": "Soil", "faces": ["F1:left"], "type": "elastic", "stiffness": 0.5,
         "per_area": true, "along": "all"}
    ]);
    let loads = json!([
        {"name": "Motor", "faces": ["F1:right"], "type": "point_mass",
         "point": [50.0, 5.0, 5.0], "mass": 1.5, "inertia": [10.0, 20.0, 30.0]},
        {"name": "Water", "faces": ["F1:left"], "type": "pressure", "pressure": 0.0,
         "liquid": {"density": 1.0, "height": 120.0}},
        {"name": "Oil", "faces": ["F1:left"], "type": "pressure", "pressure": 0.1,
         "liquid": {"density": 0.87, "surface": "xy"}},
        {"name": "Foot", "type": "force", "force": [0.0, 0.0, -5.0],
         "area": {"sketch": "F3", "regions": ["r{c1}"]}}
    ]);
    let study = study_of(supports.clone(), loads.clone());
    study.check().expect("a good study");
    let written = serde_json::to_value(&study).expect("writes");
    assert_eq!(written["supports"], supports);
    assert_eq!(written["loads"][0], loads[0]);
    assert_eq!(written["loads"][1], loads[1]);
    assert_eq!(written["loads"][2], loads[2]);
    assert_eq!(written["loads"][3], loads[3]);
    let again: SimulationStudy = serde_json::from_value(written).expect("reads");
    assert_eq!(again, study);
    // Water is the liquid when none is given.
    let plain = study_of(
        json!([]),
        json!([{"name": "Water", "faces": ["F1:left"], "type": "pressure",
                "liquid": {"height": 1.0}}]),
    );
    match &plain.loads[0].kind {
        LoadSpec::Pressure {
            pressure,
            liquid: Some(liquid),
        } => assert_eq!((*pressure, liquid.density), (0.0, 1.0)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_cannot_be_kept_is_refused_in_words() {
    let support = |support: Value| study_of(json!([support]), json!([])).check().unwrap_err();
    let load = |load: Value| study_of(wall(), json!([load])).check().unwrap_err();
    assert_eq!(
        support(
            json!({"name": "R", "edges": ["E{F1:left|F1:top}"], "type": "elastic",
                       "stiffness": 1.0})
        ),
        "S: support R: an elastic support takes faces only"
    );
    assert_eq!(
        support(json!({"name": "R", "faces": ["F1:left"], "type": "elastic", "stiffness": 0.0})),
        "S: support R: its stiffness must be positive"
    );
    assert_eq!(
        load(
            json!({"name": "M", "faces": ["F1:left"], "type": "point_mass",
                    "point": [0, 0, 0], "mass": -1.0})
        ),
        "S: load M: its mass must be positive"
    );
    assert_eq!(
        load(json!({"name": "M", "type": "point_mass", "point": [0, 0, 0], "mass": 1.0})),
        "S: load M: it takes faces only"
    );
    assert_eq!(
        load(json!({"name": "W", "faces": ["F1:left"], "type": "pressure", "liquid": {}})),
        "S: load W: pick the liquid's surface, a flat face or a plane, or give its height"
    );
    let area = json!({"sketch": "F3", "regions": ["r{c1}"]});
    assert_eq!(
        load(
            json!({"name": "A", "faces": ["F1:left"], "type": "point_mass", "mass": 1.0,
                    "point": [0, 0, 0], "area": area})
        ),
        "S: load A: only a force or a pressure acts on an area"
    );
    assert_eq!(
        load(
            json!({"name": "A", "edges": ["E{F1:left|F1:top}"], "type": "force",
                    "force": [1, 0, 0], "area": area})
        ),
        "S: load A: an area lies on faces; pick no edges or vertices with it"
    );
    let mut cased = study_of(
        wall(),
        json!([{"name": "M", "faces": ["F1:left"], "type": "point_mass",
                "point": [0, 0, 0], "mass": 1.0}]),
    );
    assert_eq!(problems(&cased).len(), 1, "nothing pulls it");
    assert_eq!(notes(&cased).len(), 1);
    cased.load_cases = vec![StudyLoadCase {
        name: "One".to_owned(),
        loads: vec![("M".to_owned(), 1.0)],
    }];
    assert!(
        cased
            .check()
            .unwrap_err()
            .contains("point mass M is in every load case")
    );
    // Topology studies and infill optimizations take neither.
    let mut both = study_of(
        json!([{"name": "R", "faces": ["F1:left"], "type": "elastic", "stiffness": 1.0}]),
        json!([{"name": "M", "faces": ["F1:left"], "type": "point_mass",
                "point": [0, 0, 0], "mass": 1.0}]),
    );
    assert_eq!(
        refused_by_optimization(&both, "a topology optimization"),
        [
            "support R: a topology optimization takes no elastic support; hold the faces instead",
            "load M: a topology optimization takes no point mass, as it takes no gravity and no rotation",
        ]
    );
    both.kind = StudyKind::Topology;
    assert_eq!(
        topology::problems(&both)
            .iter()
            .filter(|p| p.contains("a topology optimization takes no"))
            .count(),
        2
    );
}

/// The block on rubber sinks by its weight and the motor's over the
/// stiffness, and the rubber carries both.
#[test]
fn a_block_with_a_motor_on_rubber() {
    let study = study_of(
        json!([{"name": "Rubber", "faces": ["F1:bottom"], "type": "elastic",
                "stiffness": 10.0, "along": "all"}]),
        json!([
            {"name": "Motor", "faces": ["F1:top"], "type": "point_mass",
             "point": [20.0, 5.0, 25.0], "mass": 2.0},
            {"name": "Weight", "type": "gravity"}
        ]),
    );
    let result = solve(&study);
    let weight = (STEEL_DENSITY * SIZE[0] * SIZE[1] * SIZE[2] + 2e-3) * STANDARD_GRAVITY;
    close(result.reactions[0].force[2], weight);
    let (_, largest) = result.max_displacement();
    assert!(
        (largest - weight / 10.0).abs() < 1e-3 * largest,
        "{largest}"
    );
}

/// Water up to the middle of the block's end presses `ρ g h² b / 2` on it;
/// a force on a square of its top keeps its size and its lever.
#[test]
fn water_and_a_square_on_a_block() {
    let mut study = study_of(
        json!([{"name": "Wall", "faces": ["F1:right"], "type": "fixed"}]),
        json!([
            {"name": "Water", "faces": ["F1:left"], "type": "pressure",
             "liquid": {"density": 1000.0, "height": 5.0}},
            {"name": "Foot", "faces": ["F1:top"], "type": "force", "force": [0.0, 0.0, -30.0],
             "area": {"sketch": "F3", "regions": ["r{c1}"]}}
        ]),
    );
    // What the document finds in the design is not there yet.
    let missing = solve_meshed(
        &study,
        "k".to_owned(),
        vec![body_input("Block", SIZE)],
        String::new(),
        &Control::none(),
    )
    .unwrap_err();
    assert!(missing.contains("Water"), "{missing}");
    let before = conditions_key("base", &study);
    let gravity = [0.0, 0.0, -STANDARD_GRAVITY];
    if let LoadSpec::Pressure {
        liquid: Some(liquid),
        ..
    } = &mut study.loads[0].kind
    {
        liquid.applied = Some(liquid_in_design(liquid, None, gravity).expect("a level"));
        let leaning = liquid_in_design(liquid, Some(([0.0; 3], [0.1, 0.0, 1.0])), gravity);
        assert!(leaning.unwrap_err().contains("not level"));
    }
    if let Some(area) = &mut study.loads[1].area {
        area.applied = Some(square());
    }
    assert_ne!(conditions_key("base", &study), before);
    assert_eq!(conditions_key("base", &study_of(wall(), json!([]))), "base");
    let result = solve(&study);
    let pushed = 1000.0 * 1e-9 * STANDARD_GRAVITY * 25.0 * SIZE[1] / 2.0;
    close(-result.reactions[0].force[0], pushed);
    close(result.reactions[0].force[2], 30.0);
    // About Y at the origin: z F_x − x F_z of the loads, reversed; the
    // water a third of its depth up, the square's middle at x = 15.
    let moment = pushed * 5.0 / 3.0 + 15.0 * 30.0;
    close(-result.reactions[0].moment[1], moment);
}

fn arm(supports: Value, loads: Value) -> Result<f64, String> {
    let mut study = study_of(supports, loads);
    study.idealisations =
        serde_json::from_value(json!([{"body": "F1.b0", "as": "beam"}])).expect("a beam");
    study.check()?;
    let body = IdealisedBody {
        name: "Arm".to_owned(),
        material: steel(),
        analysis: box_analysis([1000.0, 20.0, 40.0], 100.0),
        kind: Idealisation::Beam {
            pinned: false,
            elements: 10,
        },
        sheet: None,
        joints: Vec::new(),
    };
    let results = solve_structural(
        &study,
        "key".to_owned(),
        Vec::new(),
        vec![body],
        String::new(),
        Vec::new(),
        &Control::none(),
    )?;
    let members = &results.structural.as_ref().expect("beam results").members;
    Ok(members[0].cases[0]
        .iter()
        .map(|station| -station.displacement[2])
        .fold(0.0, f64::max))
}

/// A beam carries a motor on its end: `ρ A g L⁴ / 8 E I + m g L³ / 3 E I`;
/// an elastic support, a liquid and an area on it are refused in words.
#[test]
fn a_beam_carries_a_motor() {
    let gravity = json!({"name": "Weight", "type": "gravity"});
    let sunk = arm(
        wall(),
        json!([gravity, {"name": "Motor", "faces": ["F1:right"], "type": "point_mass",
                         "point": [1000.0, 10.0, 20.0], "mass": 5.0}]),
    )
    .expect("solves");
    let stiffness = 210_000.0 * 20.0 * 40f64.powi(3) / 12.0;
    let own = STEEL_DENSITY * 800.0 * STANDARD_GRAVITY * 1000f64.powi(4) / (8.0 * stiffness);
    let motor = 5e-3 * STANDARD_GRAVITY * 1000f64.powi(3) / (3.0 * stiffness);
    assert!(
        (sunk - own - motor).abs() < 0.01 * (own + motor),
        "sinks {sunk}, beam theory {}",
        own + motor
    );
    let refused = [
        arm(
            json!([{"name": "Rubber", "faces": ["F1:left"], "type": "elastic", "stiffness": 9.0}]),
            json!([gravity]),
        ),
        arm(
            wall(),
            json!([{"name": "Water", "faces": ["F1:right"], "type": "pressure",
                    "liquid": {"height": 5.0}}]),
        ),
        arm(
            wall(),
            json!([{"name": "Foot", "faces": ["F1:top"], "type": "force", "force": [0, 0, -1],
                    "area": {"sketch": "F3", "regions": ["r{c1}"]}}]),
        ),
    ];
    for outcome in refused {
        let why = outcome.unwrap_err();
        assert!(why.contains("solid bodies only"), "{why}");
    }
}

/// One square face, the block's top: a force on its area hatches the area
/// only, a motor has its point and lines to its face, a liquid's hatching
/// ends at its surface unless a gas presses on it.
#[test]
fn the_glyphs_of_the_conditions() {
    let mut study = study_of(
        json!([{"name": "Rubber", "faces": ["F1:top"], "type": "elastic", "stiffness": 9.0}]),
        json!([
            {"name": "Foot", "faces": ["F1:top"], "type": "force", "force": [0.0, 0.0, -30.0],
             "area": {"sketch": "F3", "regions": ["r{c1}"]}},
            {"name": "Motor", "faces": ["F1:top"], "type": "point_mass",
             "point": [20.0, 5.0, 25.0], "mass": 2.0},
            {"name": "Water", "faces": ["F1:top"], "type": "pressure",
             "liquid": {"height": 12.0}},
            {"name": "Weight", "type": "gravity"}
        ]),
    );
    if let Some(area) = &mut study.loads[0].area {
        area.applied = Some(square());
    }
    // Along X, so that the surface crosses the face at x = 12.
    if let LoadSpec::Pressure {
        liquid: Some(liquid),
        ..
    } = &mut study.loads[2].kind
    {
        liquid.applied =
            Some(liquid_in_design(liquid, None, [-STANDARD_GRAVITY, 0.0, 0.0]).expect("a level"));
    }
    let body = GlyphBody {
        points: vec![
            [0.0, 0.0, 10.0],
            [40.0, 0.0, 10.0],
            [40.0, 10.0, 10.0],
            [0.0, 10.0, 10.0],
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        faces: vec![0, 0],
        face_names: vec![vec!["F1:top".parse().expect("a face name")]],
        vertices: Vec::new(),
    };
    let glyphs = study_glyphs(&study, std::slice::from_ref(&body));
    let named = |name: &str| {
        glyphs
            .iter()
            .find(|g| g.name == name)
            .unwrap_or_else(|| panic!("no glyph {name}"))
    };
    let covered = |name: &str| -> f64 {
        named(name)
            .triangles
            .iter()
            .map(|[a, b, c]| {
                ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0
            })
            .sum()
    };
    let rubber = named("Rubber");
    assert_eq!(rubber.type_name, "elastic");
    assert!(!rubber.anchors.is_empty() && !rubber.hatched);
    let foot = named("Foot");
    assert!(foot.hatched && !foot.arrows.is_empty());
    assert!((covered("Foot") - 60.0).abs() < 1e-9);
    assert!(
        foot.arrows
            .iter()
            .all(|a| (9.999..=20.001).contains(&a.at[0]))
    );
    let motor = named("Motor");
    assert_eq!(motor.type_name, "point_mass");
    assert_eq!(motor.points, [[20.0, 5.0, 25.0]]);
    // Lines to places all over the face (mitcad#6728).
    assert_eq!((motor.segments.len(), motor.arrows.len()), (12, 1));
    let water = named("Water");
    assert!(water.hatched);
    assert!((covered("Water") - 120.0).abs() < 1e-9);
    assert!(water.arrows.iter().all(|a| a.at[0] < 12.0));
    // A gas on the water: the whole face.
    if let LoadSpec::Pressure { pressure, .. } = &mut study.loads[2].kind {
        *pressure = 0.1;
    }
    let glyphs = study_glyphs(&study, &[body]);
    let water = glyphs.iter().find(|g| g.name == "Water").expect("a glyph");
    let whole: f64 = water
        .triangles
        .iter()
        .map(|[a, b, c]| v3::norm(v3::cross(v3::sub(*b, *a), v3::sub(*c, *a))) / 2.0)
        .sum();
    assert!((whole - 400.0).abs() < 1e-9);
    assert!(water.arrows.iter().any(|a| a.at[0] > 12.0));
}

/// A liquid takes the first gravity load only: a second one, or a factor on
/// it in a load case, is noted, since the liquid's pressure does not grow.
#[test]
fn a_liquid_and_more_gravity_than_it_sees_are_noted() {
    let water = json!({"name": "Water", "faces": ["F1:left"], "type": "pressure",
                       "liquid": {"height": 5.0}});
    let down = json!({"name": "Down", "type": "gravity"});
    let braking = json!({"name": "Braking", "type": "gravity", "acceleration": [4903.0, 0.0, 0.0]});
    let told = |loads: Value, cases: Value| -> usize {
        let mut study = study_of(json!([]), loads);
        study.load_cases = serde_json::from_value(cases).expect("load cases");
        let told = notes(&study);
        assert!(
            told.iter().all(|n| n.starts_with("load Water: ")),
            "{told:?}"
        );
        told.len()
    };
    assert_eq!(told(json!([water, down]), json!([])), 0);
    assert_eq!(told(json!([water, down, braking]), json!([])), 1);
    let case = |factor: f64| json!([{"name": "C", "loads": [["Water", 1.0], ["Down", factor]]}]);
    assert_eq!(told(json!([water, down]), case(1.0)), 0);
    assert_eq!(told(json!([water, down]), case(1.5)), 1);
    assert_eq!(told(json!([down, braking]), case(1.5)), 0);
}
