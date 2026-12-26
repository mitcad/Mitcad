// SPDX-License-Identifier: MIT
//! Drop studies without a kernel (mitcad#6432): the file form, the checks in
//! words, the bodies' laws from their materials, the way down from what hits
//! first, the ball's place, a plain-data mesh dropped through `mitcad-fea`,
//! what its results warn of, and the results key.

use serde_json::json;

use super::cache::{KeyBody, results_key};
use super::drop::*;
use super::mesher::AnalysisBody;
use super::problem::{BodyInput, join_bodies};
use super::tests::body_input;
use super::*;
use crate::material::MaterialProperties;
use mitcad_fea::{BoundaryEdge, Control, Hardening, TaggedVertex};
use mitcad_tetmesh::{LocalRegion, MeshSizes, SurfaceMesh, Triangulation};

const SIZE: [f64; 3] = [40.0, 10.0, 10.0];

/// A block that falls a meter onto its left end, in its file form.
fn study_json() -> serde_json::Value {
    json!({
        "name": "Case",
        "kind": "drop",
        "bodies": [{"body": "F1.b0"}],
        "drop": {
            "height": 1000.0,
            "first": {"faces": ["F1:left"]},
            "friction": 0.2,
            "bodies": [{"body": "F1.b0", "tangent_modulus": 500.0}]
        }
    })
}

fn study() -> SimulationStudy {
    serde_json::from_value(study_json()).unwrap()
}

fn with(drop: serde_json::Value) -> SimulationStudy {
    let mut value = study_json();
    value["drop"] = drop;
    serde_json::from_value(value).unwrap()
}

/// The block with a corner at the origin and the edge from it along Y named.
fn block() -> BodyInput {
    let mut body = body_input("Block", SIZE);
    let at = |body: &BodyInput, p: [f64; 3]| {
        body.mesh
            .mesh
            .nodes
            .iter()
            .position(|n| mitcad_vec3::distance(*n, p) < 1e-9)
            .expect("a node there")
    };
    let nodes = [
        at(&body, [0.0; 3]),
        at(&body, [0.0, 5.0, 0.0]),
        at(&body, [0.0, 10.0, 0.0]),
    ];
    body.mesh.mesh.edges = vec![BoundaryEdge { nodes, edge: 0 }];
    body.mesh.mesh.vertices = vec![TaggedVertex {
        node: nodes[0],
        vertex: 0,
    }];
    body.mesh.edges = vec!["E{F1:bottom|F1:left}".parse().unwrap()];
    body.mesh.vertices = vec!["V{F1:bottom|F1:front|F1:left}".parse().unwrap()];
    body
}

fn problem_of(study: &SimulationStudy) -> Result<mitcad_fea::ImpactProblem, String> {
    drop_problem(study, join_bodies(vec![block()])?)
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    mitcad_vec3::distance(a, b) < 1e-9 * (1.0 + mitcad_vec3::norm(b))
}

#[test]
fn the_file_form_reads_and_writes_back() {
    let study = study();
    study.check().unwrap();
    assert_eq!(study.kind, StudyKind::Drop);
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(written["drop"], study_json()["drop"]);
    let again: SimulationStudy = serde_json::from_value(written).unwrap();
    assert_eq!(again, study);
    let plain = SimulationStudy::new("Plain", study.bodies.clone());
    assert!(serde_json::to_value(&plain).unwrap().get("drop").is_none());
    // v = √(2 g h), in m/s.
    let speed = study.drop.impact_speed().unwrap();
    assert!((speed - 4.428_69).abs() < 1e-4, "{speed}");
}

#[test]
fn checks_refuse_in_words() {
    let refused = |drop: serde_json::Value| with(drop).check().unwrap_err();
    assert_eq!(
        refused(json!({"height": 10.0, "speed": 1.0})),
        "Case: give the height or the speed of the impact, not both"
    );
    assert_eq!(
        refused(json!({"height": 0.0})),
        "Case: the height must be above 0"
    );
    assert_eq!(
        refused(json!({"speed": 1200.0})),
        "Case: the impact is faster than 1000 m/s"
    );
    assert_eq!(
        refused(json!({"direction": [0, 0, -1], "first": {"faces": ["F1:left"]}})),
        "Case: give the way down or what hits first, not both"
    );
    assert_eq!(
        refused(json!({"first": {"faces": ["F1:left", "F1:top"]}})),
        "Case: one face, edge or corner hits the floor first; pick only one"
    );
    assert_eq!(
        refused(json!({"ball": {"mass": 0.0}})),
        "Case: the ball's mass must be above 0"
    );
    assert_eq!(
        refused(json!({"frames": 0})),
        "Case: a drop study keeps 1 to 400 moments"
    );
    assert_eq!(
        refused(json!({"bodies": [{"body": "F1.b7"}]})),
        "Case: body F1.b7 has a law but is not in the study"
    );
    assert_eq!(
        refused(json!({"bodies": [{"body": "F1.b0", "elastic": true, "breaking_strain": 0.1}]})),
        "Case: body F1.b0: a body that stays elastic neither yields nor breaks"
    );
}

#[test]
fn what_is_missing_is_told() {
    assert!(problems(&study()).is_empty());
    assert_eq!(
        problems(&with(json!({}))),
        ["give the height the bodies fall from, or their speed"]
    );
    assert_eq!(
        problems(&with(json!({"ball": {"mass": 0.5}}))),
        [
            "the ball has no speed: give it one, or the height it falls from",
            "pick the place the ball hits"
        ]
    );
    let mut held = study();
    held.supports = vec![
        serde_json::from_value(json!({"name": "Wall", "faces": ["F1:right"], "type": "fixed"}))
            .unwrap(),
    ];
    assert_eq!(
        problems(&held),
        [
            "support Wall: a body that is held does not fall; delete the support, or strike the bodies with a ball"
        ]
    );
    held.drop.first = Entities::default();
    held.drop.ball = Some(DropBall {
        mass: 0.5,
        diameter: None,
        at: Entities {
            faces: vec!["F1:top".parse().unwrap()],
            ..Entities::default()
        },
        point: None,
        direction: None,
    });
    assert!(problems(&held).is_empty());
}

#[test]
fn a_body_takes_its_law_from_its_material() {
    let body = study().bodies[0].body;
    let drop = StudyDrop::default();
    let mut material = MaterialProperties {
        youngs_modulus: Some(2200.0),
        yield_strength: Some(40.0),
        elongation: Some(20.0),
        ..MaterialProperties::default()
    };
    // Without a curve it stays elastic, and nothing breaks.
    let law = law_of(&drop, body, &material);
    assert_eq!((law.law, law.breaking_strain), ("elastic", None));
    assert_eq!(law.problem, None);
    material.stress_strain_curve = vec![[0.02, 40.0], [0.3, 50.0]];
    let law = law_of(&drop, body, &material);
    assert_eq!((law.law, law.from_material), ("curve", true));
    assert!(law.breaking_from_material && !law.rate);
    assert!((law.breaking_strain.unwrap() - 1.2_f64.ln()).abs() < 1e-12);
    // The study's own goes before it.
    let own = StudyDrop {
        bodies: vec![DropBody {
            tangent_modulus: Some(0.0),
            never_breaks: true,
            ..DropBody::new(body)
        }],
        ..StudyDrop::default()
    };
    let law = law_of(&own, body, &material);
    assert_eq!((law.law, law.breaking_strain), ("bilinear", None));
    assert!(law.from_material);
    let resolved = own.body(body).with_material(&material);
    assert_eq!(resolved.yields_at(), Some(40.0));
    material.yield_strength = None;
    assert!(
        law_of(&own, body, &material)
            .problem
            .unwrap()
            .contains("needs a yield strength")
    );
    // A strain at break without a law to yield by.
    let breaks = StudyDrop {
        bodies: vec![DropBody {
            breaking_strain: Some(0.1),
            ..DropBody::new(body)
        }],
        ..StudyDrop::default()
    };
    material.stress_strain_curve.clear();
    assert!(
        law_of(&breaks, body, &material)
            .problem
            .unwrap()
            .starts_with("it must yield before it breaks")
    );
}

#[test]
fn what_hits_first_tells_the_way_down() {
    let speed = 1000.0 * study().drop.impact_speed().unwrap();
    let down = |drop: serde_json::Value| {
        let problem = problem_of(&with(drop)).unwrap();
        let floor = problem.floor.expect("a floor");
        let down = floor.normal.map(|x| -x);
        assert!(close(problem.gravity, down.map(|x| x * STANDARD_GRAVITY)));
        assert!(close(problem.velocities[0], down.map(|x| x * speed)));
        down
    };
    let corner = json!({"vertices": ["V{F1:bottom|F1:front|F1:left}"]});
    let edge = json!({"edges": ["E{F1:bottom|F1:left}"]});
    assert!(close(
        down(json!({"height": 1000.0, "first": {"faces": ["F1:left"]}})),
        [-1.0, 0.0, 0.0]
    ));
    assert!(close(down(json!({"height": 1000.0})), [0.0, 0.0, -1.0]));
    // From the middle (20, 5, 5) to the corner, and square to the edge.
    let to = |v: [f64; 3]| mitcad_vec3::unit(v).unwrap();
    assert!(close(
        down(json!({"height": 1000.0, "first": corner})),
        to([-20.0, -5.0, -5.0])
    ));
    assert!(close(
        down(json!({"height": 1000.0, "first": edge})),
        to([-20.0, 0.0, -5.0])
    ));
    assert!(close(
        down(json!({"height": 1000.0, "direction": [0, 3, 0]})),
        [0.0, 1.0, 0.0]
    ));
    // The loads are left out, the friction is the study's.
    let mut loaded = with(json!({"height": 1000.0, "friction": 0.2}));
    loaded.loads =
        vec![serde_json::from_value(json!({"name": "Weight", "type": "gravity"})).unwrap()];
    let problem = problem_of(&loaded).unwrap();
    assert_eq!(problem.floor.unwrap().friction, 0.2);
}

#[test]
fn a_ball_flies_square_into_the_surface() {
    let strike = |ball: serde_json::Value| {
        let mut study = with(json!({"speed": 2.0, "ball": ball}));
        study.supports = vec![
            serde_json::from_value(json!({"name": "Wall", "faces": ["F1:left"], "type": "fixed"}))
                .unwrap(),
        ];
        problem_of(&study).unwrap()
    };
    let problem = strike(json!({"mass": 0.5, "at": {"faces": ["F1:top"]}}));
    let ball = problem.ball.unwrap();
    assert!(close(ball.at, [20.0, 5.0, 10.0]), "{:?}", ball.at);
    assert!(close(ball.velocity, [0.0, 0.0, -2000.0]));
    assert!((ball.mass - 5e-4).abs() < 1e-15);
    // Half a kilogram of steel is 49.5 mm across.
    assert!((ball.radius - 24.77).abs() < 0.01, "{}", ball.radius);
    assert!(problem.floor.is_none() && problem.velocities.is_empty());
    assert_eq!(problem.supports.len(), 1);
    // Into a corner: between its three faces.
    let corner = json!({"vertices": ["V{F1:bottom|F1:front|F1:left}"]});
    let ball = strike(json!({"mass": 0.5, "diameter": 8.0, "at": corner}))
        .ball
        .unwrap();
    assert!(close(ball.at, [0.0; 3]));
    assert!(
        ball.velocity.iter().all(|v| *v > 100.0),
        "{:?}",
        ball.velocity
    );
    assert_eq!(ball.radius, 4.0);
    // A point and a direction as they are given.
    let ball = strike(json!({"mass": 0.5, "point": [30, 5, 10], "direction": [1, 0, -1]}))
        .ball
        .unwrap();
    assert!(close(ball.at, [30.0, 5.0, 10.0]));
    assert!(ball.velocity[0] > 0.0 && ball.velocity[2] < 0.0);
}

#[test]
fn a_dropped_block_is_solved_and_warns() {
    let properties = MaterialProperties {
        youngs_modulus: Some(210_000.0),
        yield_strength: Some(250.0),
        ..MaterialProperties::default()
    };
    let mut study = study();
    study.drop.height = None;
    // Three times the speed whose stress ρ c v is the yield strength.
    study.drop.speed = Some(18.0);
    study.drop.time = Some(1e-5);
    study.drop.frames = Some(4);
    let resolved = with_laws(&study, |_| &properties);
    assert_eq!(resolved.drop.bodies[0].yield_strength, Some(250.0));
    let problem = problem_of(&resolved).unwrap();
    assert_eq!(
        problem.laws[0].hardening,
        Some(Hardening::Bilinear {
            yield_strength: 250.0,
            tangent_modulus: 500.0
        })
    );
    let control = Control::none();
    let results = solve_meshed(
        &resolved,
        "k".to_owned(),
        vec![block()],
        String::new(),
        &control,
    )
    .unwrap();
    let impact = results.impact.as_ref().expect("an impact");
    assert_eq!(impact.frames.len(), 5);
    assert!(impact.bodies[0].plastic > 0.0);
    let highest = highest_stresses(&results)[0].expect("a stress");
    assert_eq!(highest.value, impact.highest.value);
    assert_eq!(highest.time, impact.highest.time as f32 as f64);
    let told = warnings(&results, &[[Some(250.0), Some(1e6)]]);
    assert!(
        told.contains(&"Block yields and does not take its shape back.".to_owned()),
        "{told:?}"
    );
    assert!(
        told.iter()
            .any(|w| w.starts_with("The bodies were still touched")),
        "{told:?}"
    );
    let told = warnings(&results, &[[Some(250.0), Some(1.0)]]);
    assert!(told[0].contains("tensile strength"), "{told:?}");
}

#[test]
fn the_key_follows_the_fall_and_the_law() {
    let study = study();
    let body = |study: &SimulationStudy| KeyBody {
        body: study.bodies[0].body,
        version: 1,
        material: super::tests::steel(),
    };
    let key = |study: &SimulationStudy| results_key(study, &[body(study)]);
    let first = key(&study);
    let mut higher = study.clone();
    higher.drop.height = Some(1200.0);
    assert_ne!(key(&higher), first);
    let mut tougher = study.clone();
    tougher.drop.bodies[0].breaking_strain = Some(0.4);
    assert_ne!(key(&tougher), first);
    let mut probed = study.clone();
    probed.probes = vec![StudyProbe {
        name: "P".to_owned(),
        at: [0.0; 3],
    }];
    assert_eq!(key(&probed.solved_part()), first);
}

/// The top of a body 40 mm square, of two triangles, and one below it.
fn plate() -> AnalysisBody {
    let points = vec![
        [0.0, 0.0, 5.0],
        [40.0, 0.0, 5.0],
        [40.0, 40.0, 5.0],
        [0.0, 40.0, 5.0],
        [0.0, 0.0, 0.0],
        [40.0, 40.0, 0.0],
        [40.0, 0.0, 0.0],
    ];
    AnalysisBody {
        surface: SurfaceMesh {
            triangulation: Triangulation {
                points,
                triangles: vec![[0, 1, 2], [0, 2, 3], [4, 5, 6]],
                faces: vec![0, 0, 1],
            },
            surfaces: Vec::new(),
            reference: None,
            volume: Some(8000.0),
        },
        faces: vec![
            vec!["F1:top".parse().unwrap()],
            vec!["F1:bottom".parse().unwrap()],
        ],
        edges: Vec::new(),
        sizes: MeshSizes::default(),
    }
}

#[test]
fn the_mesh_is_finer_where_the_ball_hits() {
    let mut body = plate();
    let strike = |ball: serde_json::Value| with(json!({"speed": 2.0, "ball": ball}));
    let hit = strike(json!({"mass": 0.1, "diameter": 16.0, "at": {"faces": ["F1:top"]}}));
    finer_where_hit(&hit, &mut body);
    let [local] = body.sizes.local.as_slice() else {
        panic!("one local size: {:?}", body.sizes.local);
    };
    assert_eq!(local.size, 2.0);
    let LocalRegion::Box { low, high } = &local.region else {
        panic!("a box: {:?}", local.region);
    };
    assert!(close(*low, [16.0, 16.0, 1.0]) && close(*high, [24.0, 24.0, 9.0]));
    // Not when another body is hit, nor when nothing is.
    for other in [
        strike(json!({"mass": 0.1, "at": {"faces": ["F2:top"]}})),
        strike(json!({"mass": 0.1, "diameter": 16.0, "point": [90, 0, 5]})),
        study(),
    ] {
        let mut body = plate();
        finer_where_hit(&other, &mut body);
        assert!(body.sizes.local.is_empty());
    }
}

#[test]
fn a_finer_mesh_is_told_to_take_longer() {
    let body = plate();
    let outline = |elements: f64, smallest: f64| {
        Outline::of(&body, elements, Some(smallest), super::tests::steel())
    };
    let study = study();
    let coarse = estimate(&study, &[outline(500.0, 5.0)]).expect("an estimate");
    let fine = estimate(&study, &[outline(4000.0, 2.5)]).expect("an estimate");
    assert_eq!(coarse.end, fine.end);
    assert!(fine.steps > 1.5 * coarse.steps);
    // More threads take part in the larger one.
    assert!(fine.seconds > coarse.seconds);
    // Nothing to tell without a speed.
    assert_eq!(estimate(&with(json!({})), &[outline(500.0, 5.0)]), None);
    assert!(memory(&study, 4000.0, 6000.0) > memory(&study, 500.0, 800.0));
}
