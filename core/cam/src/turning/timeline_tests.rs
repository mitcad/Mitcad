// SPDX-License-Identifier: MIT
//! The turning timeline: each operation's time is its toolpath's (feeds
//! per revolution at the spindle's speed there), the change position and
//! the turret's changes as the post writes them, threads and spin-up.

use super::*;
use crate::turning::tests::{lathe, shaft, shaft_program};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn each_operations_time_is_its_toolpaths_duration() {
    let part = shaft();
    let program = shaft_program(&part);
    let mut machine = lathe();
    machine.spindle.spin_up_seconds = 1.5;
    let t = timeline(&program, Some(&machine));
    let ops: Vec<_> = program
        .operations
        .iter()
        .filter(|o| !o.path.moves.is_empty())
        .collect();
    assert_eq!(t.operations.len(), ops.len());
    for (timed, op) in t.operations.iter().zip(&ops) {
        let want = op
            .path
            .duration(machine.rapid_feed, |x| op.spindle.rpm_at(x))
            * 60.0;
        assert!(
            near(timed.duration, want),
            "{}: {} against {want}",
            timed.name,
            timed.duration
        );
        assert_eq!(timed.moves.len(), op.path.moves.len());
        // The moves in the X-Z plane, one after another.
        for w in timed.moves.windows(2) {
            assert!(near(w[1].start, w[0].start + w[0].duration));
            assert_eq!(w[1].to[1], 0.0);
        }
    }
    // Feeds per revolution carry the speed they were timed at.
    let cut = t.operations[0]
        .moves
        .iter()
        .find(|m| m.kind != MoveKind::Rapid)
        .unwrap();
    let (rpm, per_rev) = (cut.rpm.unwrap(), cut.per_rev.unwrap());
    assert!(near(cut.feed, rpm * per_rev));
    assert!(
        t.operations[0]
            .moves
            .iter()
            .all(|m| (m.kind == MoveKind::Rapid) == m.rpm.is_none())
    );
    // The thread's passes.
    assert!(
        t.operations
            .iter()
            .flat_map(|o| &o.moves)
            .any(|m| m.kind == MoveKind::Thread)
    );
    // Everything adds up.
    let moves: f64 = t.operations.iter().map(|o| o.link + o.duration).sum();
    let events: f64 = t.events.iter().map(Event::duration).sum();
    assert!(near(t.total, moves + events));
}

#[test]
fn the_turret_changes_at_the_change_position_and_the_spindle_starts_again() {
    let part = shaft();
    let program = shaft_program(&part);
    let mut machine = lathe();
    machine.spindle.spin_up_seconds = 1.5;
    let t = timeline(&program, Some(&machine));
    // Every change: a reposition to the change position just before it,
    // then the spindle's start; the program ends at the change position.
    let mut changes = 0;
    for (k, e) in t.events.iter().enumerate() {
        if let Event::ToolChange { change, .. } = e {
            changes += 1;
            assert_eq!(
                *change,
                ChangeKind::Controller,
                "a turret, not the operator"
            );
            assert!(
                matches!(t.events[k - 1], Event::Reposition { .. }),
                "{:?}",
                t.events[k - 1]
            );
            assert!(
                matches!(t.events[k + 1], Event::SpinUp { .. }),
                "{:?}",
                t.events[k + 1]
            );
        }
    }
    assert_eq!(changes, t.tool_changes);
    assert_eq!(t.operator_stops, 0);
    let c = program.change_position;
    match t.events.last() {
        Some(Event::Reposition { to, duration, .. }) => {
            assert_eq!(*to, [c[0], 0.0, c[1]]);
            assert!(*duration > 0.0);
        }
        other => panic!("{other:?}"),
    }
    // The first reposition: already at the change position, no time.
    assert!(matches!(t.events[0], Event::Reposition { duration, .. } if duration == 0.0));
    // Without a machine: rapids at 5000, no spin-up.
    let bare = timeline(&program, None);
    assert!(
        bare.events
            .iter()
            .all(|e| !matches!(e, Event::SpinUp { .. }))
    );
}
