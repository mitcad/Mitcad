// SPDX-License-Identifier: MIT
//! The tool against fixtures (FX2): what cuts beside them is clear, what
//! only touches them is no hit, and each part that reaches one is told
//! once with its place, the same as the collision check finds it.

use serde_json::json;

use super::super::{CollisionOptions, Obstacle, check_collisions};
use super::*;
use crate::machine::Spindle;
use crate::spindle::PartKind;
use crate::tool::Tool;

/// A 6 mm end mill with 15 mm flutes, 20 mm out of the spindle.
fn program(safe_z: f64, operations: &[(&str, Vec<Move>)]) -> Program {
    let mut tool = Tool::flat_end_mill(1, 6.0);
    tool.flute_length = 15.0;
    tool.length = 20.0;
    let mut p = Program::new("Test", safe_z);
    for (name, moves) in operations {
        p.operations.push(
            serde_json::from_value(json!({"name": name, "tool": tool, "spindle_rpm": 18000.0,
                                          "toolpath": {"moves": moves}}))
            .unwrap(),
        );
    }
    p
}

/// A spindle nose 40 mm across and 60 mm long.
fn nose() -> Vec<SpindleModel> {
    let spindle: Spindle = serde_json::from_value(json!({
        "min_rpm": 100.0, "max_rpm": 10000.0, "nose_diameter": 40.0, "nose_length": 60.0,
    }))
    .unwrap();
    vec![SpindleModel::from_nose(&spindle)]
}

fn rapid(x: f64, y: f64, z: f64) -> Move {
    Move::Rapid { to: [x, y, z] }
}

fn line(x: f64, y: f64, z: f64) -> Move {
    Move::Line {
        to: [x, y, z],
        feed: 600.0,
    }
}

fn block(name: &str, min: P3, max: P3) -> Fixture {
    let corner = |i: usize| -> P3 {
        std::array::from_fn(|k| if (i >> k) & 1 == 1 { max[k] } else { min[k] })
    };
    let quads: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    Fixture {
        name: name.to_owned(),
        mesh: TriMesh {
            vertices: (0..8).map(corner).collect(),
            triangles: quads
                .iter()
                .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
                .collect(),
        },
    }
}

/// A jaw along X, its near face at Y 0 and its top at Z -10.
fn jaw() -> Fixture {
    block("Vise", [0.0, -40.0, -60.0], [150.0, 0.0, -10.0])
}

fn along(name: &str, y: f64, z: f64) -> (&str, Vec<Move>) {
    (
        name,
        vec![
            rapid(20.0, y, 15.0),
            line(20.0, y, z),
            line(80.0, y, z),
            rapid(80.0, y, 15.0),
        ],
    )
}

#[test]
fn a_cut_that_only_touches_a_fixture_is_no_hit() {
    // Level with the jaw's top over it, and flush beside its face below.
    let p = program(
        15.0,
        &[
            along("Facing 1", -20.0, -10.0),
            along("Contour 1", 3.0, -14.0),
        ],
    );
    assert_eq!(fixture_collisions(&p, &nose(), &[jaw()]), []);
    // A twentieth deeper, or nearer, it is in the steel.
    let p = program(
        15.0,
        &[
            along("Facing 1", -20.0, -10.05),
            along("Contour 1", 2.95, -14.0),
        ],
    );
    let hits = fixture_collisions(&p, &nose(), &[jaw()]);
    let told: Vec<&str> = hits.iter().map(|h| h.message.as_str()).collect();
    assert_eq!(
        told,
        [
            "Facing 1: the cutter runs into the fixture Vise.",
            "Contour 1: the cutter runs into the fixture Vise."
        ]
    );
    assert!((hits[0].at[2] + 10.01).abs() < 1e-3, "{:?}", hits[0].at);
    assert_eq!((hits[0].move_index, hits[0].rapid), (1, false));
}

#[test]
fn the_spindle_over_a_jaw_is_told_where_it_comes_down_on_it() {
    // 10 mm off the jaw: the 20 mm of stick-out reach 30 mm under its top
    // only with the nose in it.
    let p = program(15.0, &[along("Pocket 1", 10.0, -35.0)]);
    let hits = fixture_collisions(&p, &nose(), &[jaw()]);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(
        hits[0].message,
        "Pocket 1: the spindle runs into the fixture Vise."
    );
    assert_eq!(hits[0].part, PartKind::Spindle);
    assert!((hits[0].at[2] + 30.01).abs() < 1e-3, "{:?}", hits[0].at);
}

#[test]
fn a_rapid_between_operations_of_one_tool_through_a_clamp_is_told() {
    let clamp = block("Clamp", [45.0, -10.0, 0.0], [55.0, 40.0, 25.0]);
    let side = |name, x: f64| {
        (
            name,
            vec![
                rapid(x, 20.0, 15.0),
                line(x, 20.0, -5.0),
                rapid(x, 20.0, 15.0),
            ],
        )
    };
    // Each is clear of the clamp; the way from one to the next at Z 15 is
    // not.
    for clear in [side("Drill 1", 10.0), side("Drill 2", 90.0)] {
        assert_eq!(
            fixture_collisions(
                &program(15.0, &[clear]),
                &nose(),
                std::slice::from_ref(&clamp)
            ),
            []
        );
    }
    let p = program(15.0, &[side("Drill 1", 10.0), side("Drill 2", 90.0)]);
    let hits = fixture_collisions(&p, &nose(), std::slice::from_ref(&clamp));
    assert_eq!(hits[0].operation, 1);
    assert!(hits[0].rapid && hits[0].move_index == 0, "{:?}", hits[0]);
    // Above it nothing meets.
    let p = program(26.0, &[along("Facing 1", 20.0, 26.0)]);
    assert_eq!(fixture_collisions(&p, &nose(), &[clamp]), []);
}

#[test]
fn an_operation_that_starts_inside_a_fixture_is_told() {
    let big = block("Plate", [-200.0, -200.0, -100.0], [200.0, 200.0, 300.0]);
    let p = program(15.0, &[along("Pocket 1", 10.0, -5.0)]);
    let hits = fixture_collisions(&p, &nose(), &[big]);
    assert_eq!(hits.len(), 3, "{hits:?}");
    assert!(hits.iter().all(|h| h.move_index == 0));
}

/// Posts all round a pocket's helix and arcs: the tree finds just what the
/// whole check finds against the same meshes, parts told alike.
#[test]
fn the_hits_are_the_collision_checks() {
    let mut fixtures = Vec::new();
    for k in 0..40 {
        let angle = f64::from(k) * 0.7;
        let r = 11.5 + f64::from(k % 7) * 2.6;
        let (x, y) = (r * angle.cos(), r * angle.sin());
        let top = -17.6 + f64::from(k % 5) * 7.0;
        fixtures.push(block(
            &format!("Post {k}"),
            [x - 1.0, y - 1.5, -40.0],
            [x + 1.3, y + 1.2, top],
        ));
    }
    let arc = |x: f64, z: f64| Move::Arc {
        to: [x, 0.0, z],
        center: [0.0, 0.0],
        ccw: true,
        feed: 500.0,
    };
    let p = program(
        20.0,
        &[(
            "Pocket 1",
            vec![
                rapid(8.0, 0.0, 20.0),
                line(8.0, 0.0, 2.0),
                arc(8.0, -6.0),
                arc(8.0, -12.0),
                line(13.0, 0.0, -12.0),
                arc(13.0, -12.0),
                rapid(13.0, 0.0, 20.0),
            ],
        )],
    );
    let hits = fixture_collisions(&p, &nose(), &fixtures);
    let obstacles: Vec<Obstacle> = fixtures
        .iter()
        .map(|f| Obstacle::fixture(&f.name, f.mesh.clone()))
        .collect();
    let whole = check_collisions(&p, &nose()[0], &obstacles, &CollisionOptions::default());
    let key = |c: &Collision| (c.obstacle_index, c.part.words(), c.move_index);
    let mut a: Vec<_> = hits.iter().map(key).collect();
    let mut b: Vec<_> = whole.collisions.iter().map(key).collect();
    a.sort_unstable();
    b.sort_unstable();
    assert!(a.len() > 10 && a.len() < 120, "{}", a.len());
    assert_eq!(a, b);
}

/// A thread mill is in the program without its teeth: beside a fixture it
/// is as wide as it is.
#[test]
fn a_thread_mill_is_held_against_a_fixture_with_its_teeth() {
    // The core, 3 mm in radius, passes the jaw 1 mm off.
    let mut p = program(15.0, &[along("Thread Milling 1", 4.0, -14.0)]);
    assert_eq!(fixture_collisions(&p, &nose(), &[jaw()]), []);
    p.own_diameters.push((1, 9.8));
    let hits = fixture_collisions(&p, &nose(), &[jaw()]);
    assert_eq!(
        hits[0].message,
        "Thread Milling 1: the cutter runs into the fixture Vise."
    );
}
