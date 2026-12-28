// SPDX-License-Identifier: MIT
//! Copies round an axis (mitcad#7227): where they are, their stock, and
//! their toolpaths, every kind of move compared point by point with the
//! original turned; the program of a turned pocket.

use crate::geom::{Contour, Region};
use crate::ops::{
    ContourOp, Depths, Direction, DrillOp, Entry, Heights, Lead, LeadKind, PocketOp, Side, contour,
    drill, pocket,
};
use crate::pattern::*;
use crate::post::{PostSettings, dialect, post};
use crate::program::{Coolant, Program, ProgramOp, SpindleDirection};
use crate::tool::{Cutting, Tool};
use crate::toolpath::{CycleKind, DrillCycle, Dwell, Move, Toolpath, arc_sweep};

/// How far a copy may be from the original turned (mm).
const EXACT: f64 = 1e-6;

const HEIGHTS: Heights = Heights {
    clearance: 10.0,
    retract: 2.0,
    feed: None,
};

fn circular(center: [f64; 2], count: u32, angle: f64) -> Pattern {
    Pattern {
        kind: PatternKind::Circular {
            center,
            count,
            angle,
            rotate: true,
            about: [0.0, 0.0],
        },
        order: PatternOrder::ByOperation,
        skipped: Vec::new(),
        work_offsets: false,
    }
}

fn moved_only(center: [f64; 2], count: u32, angle: f64, about: [f64; 2]) -> Pattern {
    Pattern {
        kind: PatternKind::Circular {
            center,
            count,
            angle,
            rotate: false,
            about,
        },
        ..circular(center, count, angle)
    }
}

/// A point turned about `center`, by the textbook's formula.
fn turned(p: [f64; 2], center: [f64; 2], degrees: f64) -> [f64; 2] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let d = [p[0] - center[0], p[1] - center[1]];
    [
        center[0] + cos * d[0] - sin * d[1],
        center[1] + sin * d[0] + cos * d[1],
    ]
}

fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Sixteen points along a move from `from`, evenly apart.
fn along(from: [f64; 3], m: &Move) -> Vec<[f64; 3]> {
    (1..=16)
        .map(|i| {
            let t = f64::from(i) / 16.0;
            let to = m.to();
            let z = from[2] + (to[2] - from[2]) * t;
            match *m {
                Move::Rapid { .. } | Move::Line { .. } => [
                    from[0] + (to[0] - from[0]) * t,
                    from[1] + (to[1] - from[1]) * t,
                    z,
                ],
                Move::Arc { center, ccw, .. } => {
                    let sweep = arc_sweep([from[0], from[1]], [to[0], to[1]], center, ccw);
                    let radius = apart([from[0], from[1]], center);
                    let start = (from[1] - center[1]).atan2(from[0] - center[0]);
                    let at = start + sweep * t;
                    [
                        center[0] + radius * at.cos(),
                        center[1] + radius * at.sin(),
                        z,
                    ]
                }
            }
        })
        .collect()
}

/// The area the cuts of a toolpath go round, counter-clockwise above zero:
/// its sign says which side of the tool the material is on.
fn area_round(path: &Toolpath) -> f64 {
    let mut at = path.moves[0].to();
    let mut area = 0.0;
    for m in &path.moves {
        let mut before = at;
        for p in along(at, m) {
            if !matches!(m, Move::Rapid { .. }) {
                area += (before[0] * p[1] - p[0] * before[1]) / 2.0;
            }
            before = p;
        }
        at = m.to();
    }
    area
}

/// The copy is the original turned: move by move the same form, feed and
/// way round, every point where the original's turns to.
fn assert_turned(original: &Toolpath, copy: &Toolpath, center: [f64; 2], degrees: f64) {
    assert_eq!(original.moves.len(), copy.moves.len());
    assert_eq!(original.dwells, copy.dwells);
    let (mut from, mut from_copy) = (original.moves[0].to(), copy.moves[0].to());
    for (i, (a, b)) in original.moves.iter().zip(&copy.moves).enumerate() {
        match (a, b) {
            (Move::Rapid { .. }, Move::Rapid { .. }) => {}
            (Move::Line { feed: f, .. }, Move::Line { feed: g, .. }) => assert_eq!(f, g),
            (
                Move::Arc {
                    center: c,
                    ccw,
                    feed,
                    ..
                },
                Move::Arc {
                    center: d,
                    ccw: round,
                    feed: g,
                    ..
                },
            ) => {
                assert_eq!((ccw, feed), (round, g), "move {i}");
                assert!(apart(turned(*c, center, degrees), *d) <= EXACT, "move {i}");
            }
            _ => panic!("move {i} is {b:?} in the copy, {a:?} in the original"),
        }
        for (p, q) in along(from, a).into_iter().zip(along(from_copy, b)) {
            let expected = turned([p[0], p[1]], center, degrees);
            assert!(
                apart(expected, [q[0], q[1]]) <= EXACT && (p[2] - q[2]).abs() <= EXACT,
                "move {i} at {degrees} degrees: {q:?}, not {expected:?}"
            );
        }
        (from, from_copy) = (a.to(), b.to());
    }
    assert_eq!(original.cycles.len(), copy.cycles.len());
    for (a, b) in original.cycles.iter().zip(&copy.cycles) {
        for (p, q) in a.holes.iter().zip(&b.holes) {
            assert!(apart(turned(*p, center, degrees), *q) <= EXACT);
        }
        // All else as it is: its heights, its pecks, its pitch.
        assert_eq!(
            DrillCycle {
                holes: Vec::new(),
                ..a.clone()
            },
            DrillCycle {
                holes: Vec::new(),
                ..b.clone()
            }
        );
        assert_eq!(a.holes.len(), b.holes.len());
    }
}

/// Every kind of move by hand: rapids, a plunge, a ramp, arcs both ways
/// round, a helix, a full circle, a full turn of a helix; a dwell and a
/// tapping cycle.
fn every_kind() -> Toolpath {
    let feed = 500.0;
    let arc = |to: [f64; 3], center: [f64; 2], ccw: bool| Move::Arc {
        to,
        center,
        ccw,
        feed,
    };
    Toolpath {
        moves: vec![
            Move::Rapid {
                to: [10.0, 0.0, 5.0],
            },
            Move::Line {
                to: [10.0, 0.0, -1.0],
                feed: 100.0,
            },
            Move::Line {
                to: [20.0, 3.0, -2.0],
                feed,
            },
            arc([24.0, 7.0, -2.0], [20.0, 7.0], true),
            arc([28.0, 11.0, -2.0], [28.0, 7.0], false),
            // A helix of half a turn, then full circles, level and down.
            arc([28.0, 3.0, -3.0], [28.0, 7.0], true),
            arc([28.0, 3.0, -3.0], [28.0, 7.0], true),
            arc([28.0, 3.0, -4.0], [28.0, 7.0], false),
            Move::Rapid {
                to: [28.0, 3.0, 5.0],
            },
            Move::Rapid {
                to: [30.0, 9.0, 5.0],
            },
            Move::Line {
                to: [30.0, 9.0, -6.0],
                feed: 150.0,
            },
            Move::Line {
                to: [30.0, 9.0, 5.0],
                feed: 150.0,
            },
        ],
        cycles: vec![DrillCycle {
            first: 10,
            count: 2,
            kind: CycleKind::Tap,
            holes: vec![[30.0, 9.0]],
            clearance: 5.0,
            retract: 2.0,
            bottom: -6.0,
            peck: 0.0,
            feed: 150.0,
            dwell: 0.0,
            pitch: 1.0,
            rigid: true,
        }],
        dwells: vec![Dwell {
            after: 10,
            seconds: 0.5,
        }],
    }
}

fn cutting() -> Cutting {
    Cutting {
        spindle_rpm: 12000.0,
        feed: 800.0,
        plunge_feed: 200.0,
        ramp_feed: None,
    }
}

/// A pocket round an island, entered by a helix.
fn pocketed(tool: &Tool) -> Toolpath {
    pocket(
        &PocketOp {
            region: Region::new(
                Contour::rectangle([20.0, -10.0], [44.0, 10.0]),
                vec![Contour::circle([32.0, 0.0], 3.0)],
            ),
            stepover: None,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -3.0,
                step_down: 1.5,
            },
            heights: HEIGHTS,
            stock_to_leave: 0.0,
            cutting: cutting(),
            entry: Entry::Helix {
                radius: 1.2,
                angle: 5.0,
            },
            adaptive: None,
            finish: Default::default(),
        },
        tool,
    )
    .unwrap()
}

/// The outside of a block climbed, ramped down, with arcs in and out.
fn climbed(tool: &Tool) -> Toolpath {
    contour(
        &ContourOp {
            contours: vec![Contour::rectangle([20.0, -10.0], [44.0, 10.0])],
            side: Side::Outside,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -4.0,
                step_down: 2.0,
            },
            heights: HEIGHTS,
            stock_to_leave: 0.0,
            cutting: cutting(),
            entry: Entry::Ramp { angle: 5.0 },
            tabs: None,
            ramp: None,
            lead: Some(Lead {
                radius: 2.0,
                length: 1.0,
                kind: LeadKind::Arc,
            }),
            extension: 0.0,
            finishing: None,
            finish_feed: None,
            repeat_finishing: false,
            finishing_overlap: 0.0,
            sides: Vec::new(),
            finishing_stepdowns: None,
            finish_at_final_depth: false,
            order_by_depth: false,
            lead_out: None,
            entry_points: Vec::new(),
        },
        tool,
    )
    .unwrap()
}

fn drilled(tool: &Tool) -> Toolpath {
    drill(
        &DrillOp {
            points: vec![[25.0, 5.0], [35.0, -5.0]],
            depths: Depths {
                top: 0.0,
                bottom: -6.0,
                step_down: 2.0,
            },
            heights: HEIGHTS,
            peck: true,
            chip_break: false,
            canned_cycle: true,
            cutting: cutting(),
            dwell: 0.0,
            peck_reduction: 0.0,
            min_peck: 0.0,
            order: Default::default(),
            tap: None,
            bore: None,
        },
        tool,
    )
    .unwrap()
}

#[test]
fn a_turned_toolpath_is_the_original_turned_move_by_move() {
    let tool = Tool::flat_end_mill(1, 4.0);
    let paths = [
        every_kind(),
        pocketed(&tool),
        climbed(&tool),
        drilled(&tool),
    ];
    assert!(paths[1].moves.iter().any(|m| matches!(m, Move::Arc { .. })));
    assert!(!paths[3].cycles.is_empty());
    let center = [-7.0, 12.5];
    for path in &paths {
        for degrees in [90.0, 37.0, 180.0, -37.0, 360.0] {
            let copy = placed(path, CopyPlace::turned_about(center, degrees));
            assert_turned(path, &copy, center, degrees);
        }
        // Copies all the way round: each where its share of the circle is.
        for (k, copy) in circular(center, 7, 360.0)
            .copies()
            .unwrap()
            .iter()
            .enumerate()
        {
            let degrees = 360.0 * k as f64 / 7.0;
            assert_turned(path, &placed(path, copy.place()), center, degrees);
        }
    }
}

#[test]
fn climb_stays_climb_in_a_turned_copy() {
    let path = climbed(&Tool::flat_end_mill(1, 4.0));
    let area = area_round(&path);
    assert!(area.abs() > 100.0, "{area}");
    for degrees in [90.0, 37.0, 200.0] {
        // About the work zero the sum's origin turns with the path.
        let copy = placed(&path, CopyPlace::turned_about([0.0, 0.0], degrees));
        let round = area_round(&copy);
        assert!((round - area).abs() < 1e-3, "{round}, not {area}");
    }
}

#[test]
fn a_place_goes_back_and_quarter_turns_are_exact() {
    let place = CopyPlace::turned_about([30.0, -4.0], 37.0);
    let p = [12.0, 7.0];
    let again = place.back().at()(place.at()(p));
    assert!(apart(again, p) < 1e-12);
    let quarter = CopyPlace::turned_about([0.0, 0.0], 90.0);
    assert_eq!(quarter.at()([5.0, 0.0]), [0.0, 5.0]);
    assert!(
        CopyPlace::turned_about([1.0, 2.0], 360.0).is_near(&CopyPlace::moved([0.0, 0.0]), 1e-9)
    );
}

#[test]
fn copies_spread_over_the_angle_as_the_designs_circular_pattern() {
    let turns = |p: Pattern| -> Vec<(u32, f64)> {
        p.copies()
            .unwrap()
            .iter()
            .map(|c| (c.number, c.turn))
            .collect()
    };
    // A full circle: evenly, none on the first again.
    assert_eq!(
        turns(circular([0.0, 0.0], 4, 360.0)),
        vec![(1, 0.0), (2, 90.0), (3, 180.0), (4, 270.0)]
    );
    // Part of one: the last copy at the angle.
    assert_eq!(
        turns(circular([0.0, 0.0], 3, 90.0)),
        vec![(1, 0.0), (2, 45.0), (3, 90.0)]
    );
    // Clockwise, numbered the way it goes; a copy skipped, and a number the
    // pattern has no copy of without effect.
    let mut back = circular([0.0, 0.0], 3, -90.0);
    back.skipped = vec![2, 9];
    assert_eq!(turns(back), vec![(1, 0.0), (3, -90.0)]);
    let place = circular([50.0, 0.0], 2, 180.0).copies().unwrap()[1].place();
    assert!(apart(place.at()([0.0, 0.0]), [100.0, 0.0]) < 1e-9);
    // Only moved: the point it goes by goes round, nothing turns.
    let moved = moved_only([50.0, 0.0], 4, 360.0, [10.0, 0.0])
        .copies()
        .unwrap();
    assert!(moved.iter().all(|c| c.turn == 0.0));
    assert!(apart(moved[1].shift, [40.0, -40.0]) < 1e-9);
    assert!(apart(moved[2].shift, [80.0, 0.0]) < 1e-9);
}

#[test]
fn bad_circles_are_refused_in_words() {
    let refused = |p: Pattern| p.validate().unwrap_err().message;
    assert!(refused(circular([0.0, 0.0], 0, 360.0)).contains("count must be at least 1"));
    assert!(refused(circular([0.0, 0.0], 3, 0.0)).contains("angle must not be zero"));
    assert!(refused(circular([0.0, 0.0], 3, 361.0)).contains("at most a full circle"));
    assert!(refused(circular([f64::NAN, 0.0], 3, 90.0)).contains("axis cannot be found"));
    let mut offsets = circular([0.0, 0.0], 3, 360.0);
    offsets.work_offsets = true;
    assert!(refused(offsets).contains("cannot turn a copy"));
    // Copies that only move take a work offset each.
    let mut moved = moved_only([50.0, 0.0], 3, 360.0, [0.0, 0.0]);
    moved.work_offsets = true;
    assert!(moved.validate().is_ok());
}

#[test]
fn turned_stock_overlaps_by_its_outline_and_not_by_its_box() {
    let at = |turn: f64, shift: [f64; 2]| {
        let copies = [
            PatternCopy {
                number: 1,
                shift: [0.0, 0.0],
                turn: 0.0,
            },
            PatternCopy {
                number: 2,
                shift,
                turn,
            },
        ];
        stock_overlaps(&copies, [-5.0, -5.0], [5.0, 5.0])
    };
    // Side by side they touch, which is no overlap.
    assert!(!at(0.0, [10.0, 0.0]));
    assert!(at(0.0, [9.9, 0.0]));
    // A copy on its corner reaches farther out to the side ...
    assert!(at(45.0, [11.0, 0.0]));
    assert!(!at(45.0, [12.1, 0.0]));
    // ... and past the corner it is clear though the boxes round them meet.
    assert!(!at(45.0, [9.0, 9.0]));
    assert!(at(45.0, [8.0, 8.0]));
}

fn operation(name: &str, tool: &Tool, toolpath: Toolpath) -> ProgramOp {
    ProgramOp {
        copy: None,
        name: name.into(),
        tool: tool.clone(),
        spindle_rpm: 12000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath,
        notes: String::new(),
    }
}

#[test]
fn a_turned_pocket_is_posted_with_its_arcs_and_linked_at_the_safe_height() {
    let tool = Tool::flat_end_mill(1, 4.0);
    let member = operation("Pocket 1", &tool, pocketed(&tool));
    let pattern = circular([0.0, 0.0], 3, 360.0);
    let ops = expand(std::slice::from_ref(&member), &pattern, 25.0, 1).unwrap();
    assert_eq!(ops.len(), 3);
    // Up where copy 1 ended, across to above where the turned copy starts.
    let end = ops[0].op.toolpath.moves.last().unwrap().to();
    let start = member.toolpath.moves[0].to();
    let to = turned([start[0], start[1]], [0.0, 0.0], 120.0);
    let link = &ops[1].op.toolpath.moves;
    assert_eq!(
        link[0],
        Move::Rapid {
            to: [end[0], end[1], 25.0]
        }
    );
    let Move::Rapid { to: across } = link[1] else {
        panic!("{:?}", link[1]);
    };
    assert!(apart([across[0], across[1]], to) <= EXACT && across[2] == 25.0);
    let mut program = Program::new("Round", 25.0);
    program.operations = ops.into_iter().map(|o| o.op).collect();
    let d = dialect("linuxcnc").unwrap();
    let text = post(&program, d.as_ref(), &PostSettings::default(), None).unwrap();
    let arcs: Vec<usize> = text
        .split("(Pocket 1, copy ")
        .skip(1)
        .map(|part| {
            part.lines()
                .filter(|l| l.split_whitespace().any(|w| w == "G2" || w == "G3"))
                .count()
        })
        .collect();
    let drawn = member
        .toolpath
        .moves
        .iter()
        .filter(|m| matches!(m, Move::Arc { .. }))
        .count();
    assert!(drawn > 4, "{drawn}");
    // (A post may write a whole turn as two arcs, in every copy.)
    assert_eq!(arcs, vec![arcs[0]; 3], "{text}");
    assert!(arcs[0] >= drawn, "{arcs:?}, {drawn}");
}
