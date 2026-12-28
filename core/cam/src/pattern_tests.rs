// SPDX-License-Identifier: MIT
//! Toolpath patterns (PT1): the copies and their numbers, the refusals,
//! the shifted toolpaths, the order and links of the expansion, and the
//! post with shifted coordinates and with a work offset per copy.

use crate::ops::drill::{DrillOp, drill};
use crate::ops::{Depths, Heights};
use crate::pattern::*;
use crate::post::{PostSettings, dialect, post};
use crate::program::{Coolant, Program, ProgramOp, SpindleDirection};
use crate::tool::{Cutting, Tool};
use crate::toolpath::{Move, Toolpath};

fn linear(count: u32, spacing: f64) -> Pattern {
    Pattern {
        kind: PatternKind::Linear {
            direction: [1.0, 0.0],
            count,
            spacing,
        },
        order: PatternOrder::ByOperation,
        skipped: Vec::new(),
        work_offsets: false,
    }
}

/// A square of 10 mm at the origin: down at (0, 0), round, up.
fn square(name: &str, tool: u32) -> ProgramOp {
    let feed = 500.0;
    ProgramOp {
        copy: None,
        name: name.into(),
        tool: Tool::flat_end_mill(tool, 6.0),
        spindle_rpm: 10000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [0.0, 0.0, 5.0],
                },
                Move::Line {
                    to: [0.0, 0.0, -1.0],
                    feed,
                },
                Move::Line {
                    to: [10.0, 0.0, -1.0],
                    feed,
                },
                Move::Arc {
                    to: [10.0, 10.0, -1.0],
                    center: [10.0, 5.0],
                    ccw: true,
                    feed,
                },
                Move::Line {
                    to: [0.0, 10.0, -1.0],
                    feed,
                },
                Move::Rapid {
                    to: [0.0, 10.0, 5.0],
                },
            ],
            ..Toolpath::default()
        },
        notes: String::new(),
    }
}

fn names(ops: &[PatternedOp]) -> Vec<String> {
    ops.iter().map(|o| o.op.name.clone()).collect()
}

#[test]
fn linear_and_grid_copies_are_numbered_row_by_row_and_skipped_by_number() {
    let copies = linear(3, 50.0).copies().unwrap();
    assert_eq!(copies.len(), 3);
    assert_eq!(copies[2].number, 3);
    assert_eq!(copies[2].shift, [100.0, 0.0]);
    // A direction of any length is a direction.
    let mut slanted = linear(2, 10.0);
    slanted.kind = PatternKind::Linear {
        direction: [0.0, -4.0],
        count: 2,
        spacing: 10.0,
    };
    assert_eq!(slanted.copies().unwrap()[1].shift, [0.0, -10.0]);
    let grid = Pattern {
        kind: PatternKind::Grid {
            direction: [1.0, 0.0],
            count: 3,
            spacing: 40.0,
            direction2: [0.0, 1.0],
            count2: 2,
            spacing2: 30.0,
        },
        order: PatternOrder::PreserveOrder,
        skipped: vec![2, 6],
        work_offsets: false,
    };
    assert_eq!(grid.count(), 6);
    let numbers: Vec<u32> = grid.copies().unwrap().iter().map(|c| c.number).collect();
    assert_eq!(numbers, vec![1, 3, 4, 5]);
    let four = grid.copies().unwrap()[2];
    assert_eq!(four.shift, [0.0, 30.0]);
}

#[test]
fn bad_patterns_are_refused_in_words() {
    let refused = |p: Pattern| p.validate().unwrap_err().message;
    assert!(refused(linear(0, 10.0)).contains("count must be at least 1"));
    assert!(refused(linear(1001, 10.0)).contains("at most 1000"));
    assert!(refused(linear(2, 0.0)).contains("spacing must be more than zero"));
    assert!(refused(linear(2, 200_000.0)).contains("at most 100 m"));
    let mut zero = linear(2, 10.0);
    zero.kind = PatternKind::Linear {
        direction: [0.0, 0.0],
        count: 2,
        spacing: 10.0,
    };
    assert!(refused(zero).contains("must not be zero"));
    let along = Pattern {
        kind: PatternKind::Grid {
            direction: [1.0, 0.0],
            count: 2,
            spacing: 10.0,
            direction2: [-2.0, 0.001],
            count2: 2,
            spacing2: 10.0,
        },
        ..linear(1, 1.0)
    };
    assert!(refused(along).contains("along each other"));
    let many = Pattern {
        kind: PatternKind::Grid {
            direction: [1.0, 0.0],
            count: 200,
            spacing: 10.0,
            direction2: [0.0, 1.0],
            count2: 60,
            spacing2: 10.0,
        },
        ..linear(1, 1.0)
    };
    assert!(refused(many).contains("at most 10000 copies"));
    let mut none = linear(3, 10.0);
    none.skipped = vec![0];
    assert!(refused(none).contains("no copy 0"));
    // A number past the last copy is kept and leaves nothing out: the count
    // may follow a parameter.
    let mut later = linear(3, 10.0);
    later.skipped = vec![2, 4];
    assert_eq!(later.copies().unwrap().len(), 2);
    let mut all = linear(2, 10.0);
    all.skipped = vec![1, 2];
    assert!(refused(all).contains("keep at least one"));
}

#[test]
fn a_shifted_toolpath_moves_its_arcs_cycles_and_keeps_its_dwells() {
    let tool = Tool::flat_end_mill(3, 5.0);
    let holes = drill(
        &DrillOp {
            points: vec![[5.0, 5.0], [15.0, 5.0]],
            depths: Depths {
                top: 0.0,
                bottom: -4.0,
                step_down: 2.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            peck: false,
            chip_break: false,
            canned_cycle: true,
            cutting: Cutting {
                spindle_rpm: 3000.0,
                feed: 200.0,
                plunge_feed: 100.0,
                ramp_feed: None,
            },
            dwell: 0.5,
            peck_reduction: 0.0,
            min_peck: 0.0,
            order: Default::default(),
            tap: None,
            bore: None,
        },
        &tool,
    )
    .unwrap();
    let moved = shifted(&holes, [100.0, -20.0]);
    assert_eq!(moved.moves.len(), holes.moves.len());
    for (a, b) in holes.moves.iter().zip(&moved.moves) {
        let (p, q) = (a.to(), b.to());
        assert_eq!([q[0] - p[0], q[1] - p[1], q[2] - p[2]], [100.0, -20.0, 0.0]);
    }
    assert_eq!(moved.cycles[0].holes, vec![[105.0, -15.0], [115.0, -15.0]]);
    assert_eq!(moved.dwells, holes.dwells);
    let arc = shifted(&square("S", 1).toolpath, [3.0, 4.0]);
    assert!(matches!(arc.moves[3], Move::Arc { center, .. } if center == [13.0, 9.0]));
}

#[test]
fn by_operation_cuts_each_member_on_every_copy_and_links_copies_at_the_safe_height() {
    let members = [square("Contour 1", 1), square("Pocket 1", 2)];
    let ops = expand(&members, &linear(3, 50.0), 25.0, 1).unwrap();
    assert_eq!(
        names(&ops),
        vec![
            "Contour 1, copy 1 of 3",
            "Contour 1, copy 2 of 3",
            "Contour 1, copy 3 of 3",
            "Pocket 1, copy 1 of 3",
            "Pocket 1, copy 2 of 3",
            "Pocket 1, copy 3 of 3",
        ]
    );
    // Copy 1 is the member as it is.
    assert_eq!(ops[0].op.toolpath, members[0].toolpath);
    // Copy 2 with the same tool: up where copy 1 ended, across at the safe
    // height, then the copy's own moves 50 mm along X.
    let link = &ops[1].op.toolpath.moves;
    assert_eq!(
        link[0],
        Move::Rapid {
            to: [0.0, 10.0, 25.0]
        }
    );
    assert_eq!(
        link[1],
        Move::Rapid {
            to: [50.0, 0.0, 25.0]
        }
    );
    assert_eq!(
        link[2],
        Move::Rapid {
            to: [50.0, 0.0, 5.0]
        }
    );
    // Another tool: the tool change goes up already, no link.
    assert_eq!(ops[3].op.toolpath, members[1].toolpath);
    assert!(ops.iter().all(|o| o.op.copy.is_none()));
}

#[test]
fn preserve_order_cuts_every_member_on_one_copy_before_the_next_and_skips() {
    let members = [square("Contour 1", 1), square("Pocket 1", 2)];
    let mut p = linear(3, 50.0);
    p.order = PatternOrder::PreserveOrder;
    p.skipped = vec![2];
    let ops = expand(&members, &p, 25.0, 1).unwrap();
    assert_eq!(
        names(&ops),
        vec![
            "Contour 1, copy 1 of 3",
            "Pocket 1, copy 1 of 3",
            "Contour 1, copy 3 of 3",
            "Pocket 1, copy 3 of 3",
        ]
    );
    let copies: Vec<(usize, u32)> = ops.iter().map(|o| (o.member, o.copy)).collect();
    assert_eq!(copies, vec![(0, 1), (1, 1), (0, 3), (1, 3)]);
    // Copy 3 is 100 mm along.
    assert_eq!(
        ops[2].op.toolpath.moves[0],
        Move::Rapid {
            to: [100.0, 0.0, 5.0]
        }
    );
}

#[test]
fn a_link_keeps_the_drilling_cycles_and_dwells_on_their_moves() {
    let mut a = square("Drill 1", 4);
    a.toolpath.cycles.push(crate::toolpath::DrillCycle {
        first: 1,
        count: 2,
        kind: crate::toolpath::CycleKind::Drill,
        holes: vec![[0.0, 0.0]],
        clearance: 5.0,
        retract: 2.0,
        bottom: -1.0,
        peck: 0.0,
        feed: 500.0,
        dwell: 0.0,
        pitch: 0.0,
        rigid: false,
    });
    a.toolpath.dwells.push(crate::toolpath::Dwell {
        after: 1,
        seconds: 1.0,
    });
    let ops = expand(&[a], &linear(2, 30.0), 25.0, 1).unwrap();
    let second = &ops[1].op.toolpath;
    assert_eq!(second.cycles[0].first, 3);
    assert_eq!(second.cycles[0].holes, vec![[30.0, 0.0]]);
    assert_eq!(second.dwells[0].after, 3);
}

fn program_of(ops: Vec<PatternedOp>) -> Program {
    let mut p = Program::new("Plates", 25.0);
    p.operations = ops.into_iter().map(|o| o.op).collect();
    p
}

fn posted(id: &str, p: &Program) -> Result<String, String> {
    let d = dialect(id).unwrap();
    post(p, d.as_ref(), &PostSettings::default(), None).map_err(|e| e.message)
}

#[test]
fn shifted_coordinates_post_the_copies_in_the_setups_work_offset() {
    let p = program_of(expand(&[square("Contour 1", 1)], &linear(2, 50.0), 25.0, 1).unwrap());
    let text = posted("linuxcnc", &p).unwrap();
    assert!(!text.contains("G55"), "{text}");
    assert_eq!(text.matches("T1 M6").count(), 1, "{text}");
    assert!(text.contains("(Contour 1, copy 2 of 2)"), "{text}");
    // Up, across at the safe height, down, then copy 2's cut 50 mm along.
    assert!(
        text.contains("G0 Z25\nG0 X50 Y0\nG0 Z5\nG1 Z-1\nG1 X60"),
        "{text}"
    );
}

#[test]
fn a_work_offset_per_copy_writes_g55_and_the_moves_of_copy_1() {
    let mut p = linear(3, 50.0);
    p.work_offsets = true;
    p.skipped = vec![2];
    let ops = expand(&[square("Contour 1", 1)], &p, 25.0, 1).unwrap();
    assert_eq!(ops[1].op.copy.map(|c| c.work_offset), Some(3));
    // The moves stay where they cut (simulation, checks) ...
    assert_eq!(
        ops[1].op.toolpath.moves[0],
        Move::Rapid {
            to: [100.0, 0.0, 25.0]
        }
    );
    assert_eq!(
        ops[1].op.toolpath.moves[1],
        Move::Rapid {
            to: [100.0, 0.0, 5.0]
        }
    );
    let program = program_of(ops);
    let text = posted("linuxcnc", &program).unwrap();
    // ... the post writes them in G56, back where copy 1's are, after going
    // up in G54; and G54 again at the end.
    let at = text.find("(Contour 1, copy 3 of 3)").unwrap();
    let rest = &text[at..];
    assert!(
        rest.contains("G0 Z25\nG56\nG0 Z25\nG0 X0 Y0\nG0 Z5\nG1 Z-1 F500\nG1 X10"),
        "{text}"
    );
    assert!(rest.contains("G0 Z25\nG54\n"), "{text}");
    // Past G59: refused in words.
    let mut far = linear(4, 50.0);
    far.work_offsets = true;
    let e = expand(&[square("Contour 1", 1)], &far, 25.0, 4).unwrap_err();
    assert!(e.message.contains("past G59"), "{}", e.message);
    // A post that changes no work offset refuses the program.
    let e = posted("estlcam", &program).unwrap_err();
    assert!(e.contains("does not change the work offset"), "{e}");
}
