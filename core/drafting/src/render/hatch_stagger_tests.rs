// SPDX-License-Identifier: MIT
//! Tests of a staggered hatch pattern as the renderer draws it
//! (mitcad#6483): the dashes of each line of a family start at the line's
//! own origin, so a brick bond's joints stand half a brick apart from
//! course to course, in the whole hatch, zoomed in on a part of a large
//! one, and turned in a mirrored block reference.

use std::collections::{BTreeSet, HashSet};
use std::f64::consts::FRAC_PI_6;
use std::sync::Arc;

use super::*;
use crate::entity::{Boundary, Common, HatchLoop, PatternLine, Vertex};
use crate::hatch::pat;
use crate::tables::BlockDef;

/// Courses 8 high of bricks 16 long: the joints of each course half a
/// brick from the next one's.
const BOND: &str = "*BOND, Bricks\n90, 0,0, 8,8, 8,-8\n";

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The lines of the one pattern of `text`, turned and scaled.
fn pattern(text: &str, angle: f64, scale: f64) -> Vec<PatternLine> {
    let file = pat::parse(text);
    assert!(file.problems.is_empty(), "{:?}", file.problems);
    file.patterns[0].pattern_lines(angle, scale)
}

/// A hatch of the rectangle from `min` to `max`.
fn hatch(pattern_lines: Vec<PatternLine>, min: P2, max: P2) -> EntityKind {
    EntityKind::Hatch(Hatch {
        pattern: "BOND".to_string(),
        solid: false,
        associative: false,
        style: 0,
        pattern_type: 2,
        angle: 0.0,
        scale: 1.0,
        double: false,
        loops: vec![HatchLoop {
            flags: 1,
            boundary: Boundary::Polyline {
                vertices: vec![
                    Vertex::at(min),
                    Vertex::at([max[0], min[1]]),
                    Vertex::at(max),
                    Vertex::at([min[0], max[1]]),
                ],
                closed: true,
            },
            sources: Vec::new(),
        }],
        pattern_lines,
        seeds: Vec::new(),
        gradient: None,
    })
}

/// The hatch's dashes in a view of `window`, each from its start to its
/// end; none of it filled.
fn dashes(d: &Drafting, window: Rect) -> Vec<(P2, P2)> {
    let spec = ViewSpec {
        window,
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let view = render_view(d, &SpaceId::Model, &spec, &HashSet::new(), &|_| false).unwrap();
    let groups: Vec<&PenGroup> = view.tiles.iter().flat_map(|t| t.groups.iter()).collect();
    assert!(groups.iter().all(|g| g.fills.is_empty()), "filled");
    groups
        .iter()
        .flat_map(|g| g.lines.iter())
        .map(|l| ([l[0], l[1]], [l[l.len() - 2], l[l.len() - 1]]))
        .collect()
}

/// The brick bond in the rectangle from `min` to `max`, by itself.
fn bond(min: P2, max: P2) -> Drafting {
    let mut d = Drafting::new();
    let common = Common::on(d.tables.current_layer);
    d.add(
        &SpaceId::Model,
        common,
        hatch(pattern(BOND, 0.0, 1.0), min, max),
    )
    .unwrap();
    d
}

/// The joint a dash of the bond draws: its column (8 wide) and its course
/// (8 high), upright and within that one course.
fn joint((a, b): (P2, P2)) -> (i64, i64) {
    let column = (a[0] / 8.0).round();
    assert!(
        near(a[0], column * 8.0) && near(b[0], a[0]),
        "{a:?} to {b:?}"
    );
    let course = ((a[1] + b[1]) / 16.0).floor();
    assert!(
        a[1] >= course * 8.0 - 1e-6 && b[1] <= course * 8.0 + 8.0 + 1e-6,
        "the joint {a:?} to {b:?} runs on over its course"
    );
    (column as i64, course as i64)
}

/// The joints of alternate courses stand half a brick apart: the even
/// courses' at even columns, the odd ones' at odd columns.
#[test]
fn a_brick_bonds_joints_are_half_a_brick_apart() {
    let d = bond([4.0, 4.0], [60.0, 36.0]);
    let drawn = dashes(&d, Rect::new([0.0, 0.0], [64.0, 40.0]));
    let mut expected = BTreeSet::new();
    for course in 0..=4_i64 {
        for column in (1..=7_i64).filter(|c| (c - course) % 2 == 0) {
            expected.insert((column, course));
        }
    }
    assert_eq!(drawn.len(), expected.len(), "{drawn:?}");
    let joints: BTreeSet<(i64, i64)> = drawn.iter().map(|s| joint(*s)).collect();
    assert_eq!(joints, expected);
    // Each as high as its course, those at the hatch's sides cut there.
    for (a, b) in &drawn {
        let (_, course) = joint((*a, *b));
        let low = (course as f64 * 8.0).max(4.0);
        let high = (course as f64 * 8.0 + 8.0).min(36.0);
        assert!(near(a[1], low) && near(b[1], high), "{a:?} to {b:?}");
    }
}

/// Zoomed in on a part of a large hatch, far from the pattern's origin,
/// the joints stand where the whole hatch has them.
#[test]
fn a_part_of_a_large_brick_bond_keeps_its_joints() {
    let d = bond([4.0, 4.0], [2004.0, 2004.0]);
    let window = Rect::new([1002.0, 1002.0], [1058.0, 1042.0]);
    let drawn = dashes(&d, window);
    let joints: BTreeSet<(i64, i64)> = drawn.iter().map(|s| joint(*s)).collect();
    // Every joint made, seen or not, is one of the bond's.
    for (column, course) in &joints {
        assert_eq!((column - course) % 2, 0, "column {column} course {course}");
    }
    // Those wholly in the window: columns 126 to 132, courses 126 to 129.
    for course in 126..=129_i64 {
        for column in (126..=132_i64).filter(|c| (c - course) % 2 == 0) {
            let (x, y) = (column as f64 * 8.0, course as f64 * 8.0);
            assert!(
                drawn.iter().any(|(a, b)| near(a[0], x)
                    && near(b[0], x)
                    && near(a[1], y)
                    && near(b[1], y + 8.0)),
                "no joint in column {column} of course {course}"
            );
        }
    }
}

/// A stagger of a third of the pattern, turned and scaled, in a mirrored
/// block reference: line `k`'s dashes start `k` times the stagger along it.
#[test]
fn a_turned_and_mirrored_stagger_keeps_its_steps() {
    let lines = pattern("*THIRD, Thirds\n0, 0,0, 4,5, 9,-3\n", FRAC_PI_6, 2.0);
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let block = d.next_handle();
    let inside = d.next_handle();
    let mut def = BlockDef::new(block, "B", [0.0, 0.0]);
    def.entities.push(Entity::new(
        inside,
        Common::on(layer),
        hatch(lines, [0.0, 0.0], [100.0, 100.0]),
    ));
    Arc::make_mut(&mut d.tables).blocks.insert(def);
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::Insert(Insert {
            block,
            at: [200.0, 50.0],
            scale: [1.0, -1.0],
            rotation: 0.0,
            columns: 1,
            rows: 1,
            column_spacing: 0.0,
            row_spacing: 0.0,
            attributes: Vec::new(),
            extent: None,
        }),
    )
    .unwrap();
    let drawn = dashes(&d, Rect::new([190.0, -60.0], [310.0, 60.0]));
    let (s, c) = FRAC_PI_6.sin_cos();
    // Back to the pattern's own directions and lengths.
    let back = |p: P2| {
        let (x, y) = (p[0] - 200.0, 50.0 - p[1]);
        [(x * c + y * s) / 2.0, (y * c - x * s) / 2.0]
    };
    let mut rows = BTreeSet::new();
    let mut whole = 0;
    for (a, b) in drawn {
        let (a, b) = (back(a), back(b));
        let k = (a[1] / 5.0).round();
        assert!(near(a[1], k * 5.0) && near(b[1], a[1]), "{a:?} to {b:?}");
        // The hatch's sides cut the others.
        if !near(b[0] - a[0], 9.0) {
            continue;
        }
        let periods = (a[0] - 4.0 * k) / 12.0;
        assert!(
            near(periods, periods.round()),
            "line {k}: a dash from {}",
            a[0]
        );
        rows.insert(k as i64);
        whole += 1;
    }
    assert!(whole > 15 && rows.len() >= 6, "{whole} dashes on {rows:?}");
}
