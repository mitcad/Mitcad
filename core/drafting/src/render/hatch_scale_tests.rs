// SPDX-License-Identifier: MIT
//! Tests of a dashed hatch pattern in a block reference of unequal X and Y
//! scales (mitcad#6492): each family's dashes are as long as the reference
//! makes lengths along that family's lines, so a brick pattern's joints
//! stay as high as their courses.

use std::collections::{BTreeMap, HashSet};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_6};
use std::sync::Arc;

use super::*;
use crate::entity::{Boundary, Common, HatchLoop, Vertex};
use crate::hatch::library;
use crate::tables::BlockDef;

/// The library's BRICK: courses this high, joints this far apart and this
/// long with gaps as long between them.
const COURSE: f64 = 6.35;
/// The hatch's rectangle in the pattern's own directions.
const MIN: P2 = [1.0, 1.0];
const MAX: P2 = [60.0, 40.0];
/// Where the block reference stands.
const AT: P2 = [10.0, 20.0];

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn turned(p: P2, angle: f64) -> P2 {
    let (s, c) = angle.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

/// BRICK turned by `turn` in a rectangle turned with it.
fn bricks(turn: f64) -> EntityKind {
    let corners = [MIN, [MAX[0], MIN[1]], MAX, [MIN[0], MAX[1]]];
    EntityKind::Hatch(Hatch {
        pattern: "BRICK".to_string(),
        solid: false,
        associative: false,
        style: 0,
        pattern_type: 1,
        angle: turn,
        scale: 1.0,
        double: false,
        loops: vec![HatchLoop {
            flags: 1,
            boundary: Boundary::Polyline {
                vertices: corners
                    .iter()
                    .map(|p| Vertex::at(turned(*p, turn)))
                    .collect(),
                closed: true,
            },
            sources: Vec::new(),
        }],
        pattern_lines: library::pattern_lines("BRICK", turn, 1.0, 1.0).unwrap(),
        seeds: Vec::new(),
        gradient: None,
    })
}

/// What is drawn of the bricks turned by `turn` in a block reference of
/// `scale` and `rotation`, taken back to the pattern's own directions and
/// lengths: the heights of the courses' lines, and the joints by their
/// column, each from its low to its high end, upwards.
fn drawn(turn: f64, scale: P2, rotation: f64) -> (Vec<f64>, BTreeMap<i64, Vec<P2>>) {
    let mut d = Drafting::new();
    let common = Common::on(d.tables.current_layer);
    let block = d.next_handle();
    let inside = d.next_handle();
    let mut def = BlockDef::new(block, "WALL", [0.0, 0.0]);
    def.entities
        .push(Entity::new(inside, common.clone(), bricks(turn)));
    Arc::make_mut(&mut d.tables).blocks.insert(def);
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::Insert(Insert {
            block,
            at: AT,
            scale,
            rotation,
            columns: 1,
            rows: 1,
            column_spacing: 0.0,
            row_spacing: 0.0,
            attributes: Vec::new(),
            extent: None,
        }),
    )
    .unwrap();
    let spec = ViewSpec {
        window: Rect::new([-300.0, -300.0], [300.0, 300.0]),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let view = render_view(&d, &SpaceId::Model, &spec, &HashSet::new(), &|_| false).unwrap();
    let back = |x: f64, y: f64| {
        let p = turned([x - AT[0], y - AT[1]], -rotation);
        turned([p[0] / scale[0], p[1] / scale[1]], -turn)
    };
    let mut courses = Vec::new();
    let mut joints: BTreeMap<i64, Vec<P2>> = BTreeMap::new();
    for group in view.tiles.iter().flat_map(|t| t.groups.iter()) {
        assert!(group.fills.is_empty(), "filled");
        for l in &group.lines {
            let (a, b) = (back(l[0], l[1]), back(l[l.len() - 2], l[l.len() - 1]));
            if near(a[1], b[1]) {
                // A course's line, whole from side to side.
                let (low, high) = (a[0].min(b[0]), a[0].max(b[0]));
                assert!(near(low, MIN[0]) && near(high, MAX[0]), "{a:?} to {b:?}");
                courses.push(a[1]);
                continue;
            }
            let column = (a[0] / COURSE).round();
            assert!(
                near(a[0], column * COURSE) && near(b[0], a[0]),
                "{a:?} to {b:?}"
            );
            let ends = [a[1].min(b[1]), a[1].max(b[1])];
            joints.entry(column as i64).or_default().push(ends);
        }
    }
    courses.sort_by(f64::total_cmp);
    for column in joints.values_mut() {
        column.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    (courses, joints)
}

/// Each joint runs from one course's line to the next one's, whichever of
/// the two scales is the larger, the pattern upright or turned a quarter,
/// the reference mirrored and turned: the hatch's sides alone cut one.
#[test]
fn brick_joints_are_as_high_as_their_courses_in_unequal_scales() {
    for (turn, scale, rotation) in [
        // The joints along the smaller scale: too long by the larger one.
        (0.0, [2.0, 1.0], 0.0),
        (FRAC_PI_2, [1.0, 2.0], 0.0),
        (0.0, [-3.0, 1.0], FRAC_PI_6),
        // Along the larger one.
        (0.0, [1.0, 2.0], 0.0),
    ] {
        let case = format!("turned {turn}, scales {scale:?}, reference turned {rotation}");
        let (courses, joints) = drawn(turn, scale, rotation);
        assert_eq!(courses.len(), 6, "{case}: {courses:?}");
        for (i, y) in courses.iter().enumerate() {
            assert!(near(*y, (i + 1) as f64 * COURSE), "{case}: {courses:?}");
        }
        let columns: Vec<i64> = joints.keys().copied().collect();
        assert_eq!(columns, (1..=9).collect::<Vec<i64>>(), "{case}");
        for (column, ends) in &joints {
            // Every other course of the seven, cut ones among them.
            assert!(ends.len() >= 3, "{case}: column {column}: {ends:?}");
            let mut before: Option<i64> = None;
            for [low, high] in ends {
                let course = ((low + high) / 2.0 / COURSE).floor();
                assert!(
                    near(*low, (course * COURSE).max(MIN[1]))
                        && near(*high, ((course + 1.0) * COURSE).min(MAX[1])),
                    "{case}: column {column}: a joint from {low} to {high}"
                );
                let course = course as i64;
                assert!(
                    before.is_none_or(|b| course == b + 2),
                    "{case}: column {column}: {ends:?}"
                );
                before = Some(course);
            }
        }
    }
}

/// Lines at a slant to both scales take neither: their dashes and gaps are
/// as long as the reference makes lengths in the lines' direction.
#[test]
fn slanted_dashes_take_the_scale_along_their_own_line() {
    let (_, joints) = drawn(FRAC_PI_6, [2.0, 1.0], 0.0);
    assert_eq!(joints.len(), 9);
    for (column, ends) in &joints {
        let mut whole = 0;
        for [low, high] in ends {
            // The hatch's sides cut the others.
            if !near(*low, MIN[1]) && !near(*high, MAX[1]) {
                assert!(near(high - low, COURSE), "column {column}: {ends:?}");
                whole += 1;
            }
        }
        assert!(whole >= 2, "column {column}: {ends:?}");
        for pair in ends.windows(2) {
            assert!(
                near(pair[1][0] - pair[0][1], COURSE),
                "column {column}: {ends:?}"
            );
        }
    }
}
