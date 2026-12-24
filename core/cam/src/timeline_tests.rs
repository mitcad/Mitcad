// SPDX-License-Identifier: MIT
//! The program's timeline: move times, the links, the post's retracts,
//! tool changes and spin-up, and the totals.

use std::f64::consts::PI;

use super::*;
use crate::machine::{Bounds, Spindle};
use crate::program::{Coolant, ProgramOp, SpindleDirection};
use crate::tool::Tool;
use crate::toolpath::Toolpath;

fn machine(changer: ToolChanger) -> Machine {
    Machine {
        name: "Mill".into(),
        controller: "linuxcnc".into(),
        travel: Bounds {
            min: [0.0, 0.0, -300.0],
            max: [600.0, 400.0, 0.0],
        },
        spindle: Spindle {
            min_rpm: 100.0,
            max_rpm: 10000.0,
            spin_up_seconds: 2.0,
            nose_diameter: 60.0,
            nose_length: 80.0,
            power_kw: None,
        },
        max_feed: 6000.0,
        rapid_feed: 6000.0,
        rigidity: None,
        zones: vec![],
        tool_changer: changer,
        park: None,
        table: None,
        lathe: None,
        tool_change_z: None,
        // Far beyond any machine's: the feeds alone (the machine time's
        // slowing has its own test).
        acceleration: Some(1e12),
        corner_tolerance: None,
    }
}

fn op(name: &str, tool: u32, rpm: f64, moves: Vec<Move>) -> ProgramOp {
    ProgramOp {
        copy: None,
        name: name.into(),
        tool: Tool::flat_end_mill(tool, 6.0),
        spindle_rpm: rpm,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: Toolpath {
            moves,
            ..Default::default()
        },
        notes: String::new(),
    }
}

/// T1: a rapid to (0, 0, 5), down 7 mm at 300, 60 mm at 600, a half
/// circle of radius 10 at 600, up to 5 at the rapid rate. T1 again,
/// then T2: a rapid to (100, 0, 5) and down 5 at 300.
fn program() -> Program {
    let mut p = Program::new("Part", 15.0);
    p.operations.push(op(
        "Contour 1",
        1,
        9000.0,
        vec![
            Move::Rapid {
                to: [0.0, 0.0, 5.0],
            },
            Move::Line {
                to: [0.0, 0.0, -2.0],
                feed: 300.0,
            },
            Move::Line {
                to: [60.0, 0.0, -2.0],
                feed: 600.0,
            },
            Move::Arc {
                to: [60.0, 20.0, -2.0],
                center: [60.0, 10.0],
                ccw: true,
                feed: 600.0,
            },
            Move::Rapid {
                to: [60.0, 20.0, 5.0],
            },
        ],
    ));
    p.operations.push(op(
        "Contour 2",
        1,
        9000.0,
        vec![
            Move::Rapid {
                to: [60.0, 50.0, 5.0],
            },
            Move::Line {
                to: [60.0, 50.0, -1.0],
                feed: 300.0,
            },
        ],
    ));
    p.operations.push(op(
        "Drill 1",
        2,
        3000.0,
        vec![
            Move::Rapid {
                to: [100.0, 0.0, 5.0],
            },
            Move::Line {
                to: [100.0, 0.0, 0.0],
                feed: 300.0,
            },
        ],
    ));
    p
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn each_operations_time_is_its_toolpaths_duration() {
    let m = machine(ToolChanger::Controller);
    let p = program();
    let t = timeline(
        &p,
        &TimelineSettings {
            machine: Some(&m),
            work_origin: None,
        },
    );
    for (timed, op) in t.operations.iter().zip(&p.operations) {
        assert!(
            near(
                timed.duration,
                op.toolpath.machine_duration(m.motion()) * 60.0
            ),
            "{}: {} s",
            timed.name,
            timed.duration
        );
        assert_eq!(timed.moves.len(), op.toolpath.moves.len());
    }
}

#[test]
fn moves_take_their_length_at_their_feed() {
    let m = machine(ToolChanger::Controller);
    let t = timeline(
        &program(),
        &TimelineSettings {
            machine: Some(&m),
            work_origin: None,
        },
    );
    let c1 = &t.operations[0];
    // After the first change the tool is above the first point at the
    // safe height 15: down 10 mm at 6000 mm/min, 0.1 s.
    assert_eq!(c1.moves[0].kind, MoveKind::Rapid);
    assert!(near(c1.moves[0].duration, 0.1));
    assert!(near(c1.link, 0.1));
    // 7 mm down at 300 mm/min: 1.4 s, a plunge.
    assert_eq!(c1.moves[1].kind, MoveKind::Plunge);
    assert!(near(c1.moves[1].duration, 1.4));
    // 60 mm at 600: 6 s.
    assert_eq!(c1.moves[2].kind, MoveKind::Line);
    assert!(near(c1.moves[2].duration, 6.0));
    // Half a circle of radius 10 at 600: 10 pi mm, pi s.
    assert_eq!(c1.moves[3].kind, MoveKind::Arc);
    assert!(near(c1.moves[3].duration, PI));
    // 7 mm up at the 6000 mm/min rapid rate: 0.07 s.
    assert!(near(c1.moves[4].duration, 0.07));
    assert_eq!(c1.moves[4].feed, 6000.0);
    // Start times follow each other.
    for w in c1.moves.windows(2) {
        assert!(near(w[1].start, w[0].start + w[0].duration));
    }
    assert!(near(c1.duration, 1.4 + 6.0 + PI + 0.07));
}

#[test]
fn the_same_tool_links_straight_and_a_new_one_retracts_changes_and_spins_up() {
    let m = machine(ToolChanger::Controller);
    let t = timeline(
        &program(),
        &TimelineSettings {
            machine: Some(&m),
            work_origin: None,
        },
    );
    // Contour 2 with the same tool: no change, no spin-up; its link is
    // the straight rapid from (60, 20, 5) to (60, 50, 5): 30 mm, 0.3 s.
    let c2 = &t.operations[1];
    assert!(near(c2.link, 0.3), "{}", c2.link);
    // The events: T1's change, its spin-up; then before T2 the retract
    // from -1 to the safe 15 (16 mm: 0.16 s), the change, the spin-up;
    // the retract at the end from 0 to 15 (0.15 s).
    let kinds: Vec<&str> = t
        .events
        .iter()
        .map(|e| match e {
            Event::Retract { .. } => "retract",
            Event::ToolChange { .. } => "change",
            Event::SpinUp { .. } => "spin_up",
            Event::Park { .. } => "park",
            Event::Reposition { .. } => "reposition",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "change", "spin_up", "retract", "change", "spin_up", "retract"
        ]
    );
    assert!(near(t.events[2].duration(), 0.16));
    assert!(near(t.events[5].duration(), 0.15));
    match &t.events[3] {
        Event::ToolChange {
            tool,
            previous,
            change,
            ..
        } => {
            assert_eq!(
                (*tool, *previous, *change),
                (2, Some(1), ChangeKind::Controller)
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!((t.tool_changes, t.operator_stops), (2, 0));
    // Drill 1's link: from above its first point at 15 down to 5: 0.1 s.
    let d1 = &t.operations[2];
    assert!(near(d1.link, 0.1), "{}", d1.link);
    // The total is everything: moves, links, retracts, spin-ups.
    let moves: f64 = t.operations.iter().map(|o| o.link + o.duration).sum();
    let events: f64 = t.events.iter().map(Event::duration).sum();
    assert!(near(t.total, moves + events));
    assert!(near(events, 2.0 + 0.16 + 2.0 + 0.15));
    // Per tool: T1's two operations, T2's one.
    assert_eq!(t.tools.len(), 2);
    assert_eq!((t.tools[0].tool, t.tools[0].operations), (1, 2));
    assert!(near(
        t.tools[0].duration,
        t.operations[0].link + t.operations[0].duration + c2.link + c2.duration
    ));
}

#[test]
fn a_change_by_hand_is_an_operator_stop_and_parking_needs_the_work_zero() {
    let mut m = machine(ToolChanger::Manual);
    m.park = Some([10.0, 390.0, 0.0]);
    let t = timeline(
        &program(),
        &TimelineSettings {
            machine: Some(&m),
            work_origin: None,
        },
    );
    assert_eq!((t.tool_changes, t.operator_stops), (2, 2));
    // Without the work zero's machine position the park takes no time.
    assert!(matches!(t.events.last(), Some(Event::Park { duration, .. }) if *duration == 0.0));
    // With it: from (100, 0, 15) + (200, 100, -50) = (300, 100, -35) to
    // (10, 390, 0).
    let t = timeline(
        &program(),
        &TimelineSettings {
            machine: Some(&m),
            work_origin: Some([200.0, 100.0, -50.0]),
        },
    );
    let d = (290.0_f64.powi(2) + 290.0_f64.powi(2) + 35.0_f64.powi(2)).sqrt() / 6000.0 * 60.0;
    match t.events.last() {
        Some(Event::Park { duration, .. }) => assert!(near(*duration, d)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn without_a_machine_rapids_are_5000_and_no_spin_up() {
    let t = timeline(&program(), &TimelineSettings::default());
    assert!(t.events.iter().all(|e| !matches!(e, Event::SpinUp { .. })));
    assert_eq!(t.operations[0].moves[4].feed, 5000.0);
    assert_eq!(t.operator_stops, 2);
}

#[test]
fn the_machine_time_slows_for_the_acceleration() {
    let mut m = machine(ToolChanger::Controller);
    let p = program();
    let at = |m: &Machine| {
        timeline(
            &p,
            &TimelineSettings {
                machine: Some(m),
                work_origin: None,
            },
        )
        .total
    };
    let quick = at(&m);
    m.acceleration = None;
    let slow = at(&m);
    assert!(slow > quick + 0.01, "{slow} s at 600 mm/s^2, {quick} s");
}
