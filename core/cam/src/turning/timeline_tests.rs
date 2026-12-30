// SPDX-License-Identifier: MIT
//! The turning timeline: the change position and the turret's changes as
//! the post writes them, threads and spin-up.

use super::*;
use crate::turning::tests::{lathe, shaft, shaft_program};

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
