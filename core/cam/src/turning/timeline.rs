// SPDX-License-Identifier: MIT
//! A turning program's timeline (docs/cam.md "Simulation timeline"), as
//! [`crate::timeline`] gives a milling program's and in its types: every
//! move with its start, duration, kind (`rapid`, `line`, `arc`, `thread`),
//! feed and end (`[x, 0, z]`, x a radius), and what the post writes
//! between the operations: the rapid to the tool change position before a
//! change and at the end (`reposition`), the turret's tool change (the
//! controller's), and the spindle's start when its speed changes.
//!
//! A feed is per revolution: a move takes its length at the feed times the
//! spindle's speed at its mean radius (a constant surface speed under its
//! limit), as `TurnPath::duration`, so an operation's `duration` is
//! `cam_generate`'s. A thread's pass at its lead per revolution.
//!
//! For now the programs of two axes (`playback::two_axis`); live tools and
//! the sub-spindle come with mill-turn.

use super::{PXZ, TurnMove, TurnSpindle, TurningProgram, move_length};
use crate::machine::Machine;
use crate::timeline::{
    ChangeKind, Event, MoveKind, TimedMove, TimedOperation, Timeline, tool_times,
};

fn work(p: PXZ) -> [f64; 3] {
    [p[0], 0.0, p[1]]
}

fn seconds(length: f64, rate: f64) -> f64 {
    if rate > 0.0 && length > 0.0 {
        length / rate * 60.0
    } else {
        0.0
    }
}

/// The program's timeline on `machine` (its rapid rate and spin-up; none:
/// rapids at 5000 mm/min, no spin-up).
pub fn timeline(program: &TurningProgram, machine: Option<&Machine>) -> Timeline {
    let rapid = machine.map_or(5000.0, |m| m.rapid_feed);
    let spin_up = machine.map_or(0.0, |m| m.spindle.spin_up_seconds.max(0.0));
    let change = program.change_position;
    let mut now = 0.0;
    // The program starts at the change position.
    let mut at = change;
    let mut events = Vec::new();
    let mut operations = Vec::new();
    let mut tool: Option<&super::tool::TurningTool> = None;
    let mut speed: Option<TurnSpindle> = None;
    let mut tool_changes = 0;

    let reposition = |now: &mut f64, at: &mut PXZ, events: &mut Vec<Event>| {
        let duration = seconds((change[0] - at[0]).hypot(change[1] - at[1]), rapid);
        events.push(Event::Reposition {
            start: *now,
            duration,
            to: work(change),
        });
        *now += duration;
        *at = change;
    };

    for (index, op) in program.operations.iter().enumerate() {
        if op.path.moves.is_empty() {
            continue;
        }
        // As the post: to the change position and the turret's change
        // when the tool is another; the spindle started again after it.
        if tool != Some(&op.tool) {
            reposition(&mut now, &mut at, &mut events);
            tool_changes += 1;
            events.push(Event::ToolChange {
                start: now,
                duration: 0.0,
                tool: op.tool.number,
                name: op.tool.name.clone(),
                previous: tool.map(|t| t.number),
                change: ChangeKind::Controller,
            });
            tool = Some(&op.tool);
            speed = None;
        }
        if speed != Some(op.spindle) {
            if spin_up > 0.0 {
                let first = op
                    .path
                    .moves
                    .iter()
                    .find(|m| m.feed().is_some())
                    .map_or(at, TurnMove::to);
                events.push(Event::SpinUp {
                    start: now,
                    duration: spin_up,
                    rpm: op.spindle.rpm_at(first[0]),
                });
                now += spin_up;
            }
            speed = Some(op.spindle);
        }
        let start = now;
        let mut moves = Vec::with_capacity(op.path.moves.len());
        let (mut link, mut duration) = (0.0, 0.0);
        for (i, m) in op.path.moves.iter().enumerate() {
            let to = m.to();
            let length = move_length(at, m);
            let (kind, rate, rpm, per_rev) = match *m {
                TurnMove::Rapid { .. } => (MoveKind::Rapid, rapid, None, None),
                TurnMove::Line { feed, .. }
                | TurnMove::Arc { feed, .. }
                | TurnMove::Thread { lead: feed, .. }
                | TurnMove::Tap { pitch: feed, .. } => {
                    let rpm = op.spindle.rpm_at(0.5 * (at[0] + to[0]).abs());
                    let kind = match m {
                        TurnMove::Arc { .. } => MoveKind::Arc,
                        TurnMove::Thread { .. } | TurnMove::Tap { .. } => MoveKind::Thread,
                        _ => MoveKind::Line,
                    };
                    (kind, feed * rpm, Some(rpm), Some(feed))
                }
            };
            let took = seconds(length, rate);
            if i == 0 {
                link = took;
            } else {
                duration += took;
            }
            moves.push(TimedMove {
                start: now,
                duration: took,
                kind,
                feed: rate,
                to: work(to),
                rpm,
                per_rev,
            });
            now += took;
            at = to;
        }
        operations.push(TimedOperation {
            index,
            name: op.name.clone(),
            tool: op.tool.number,
            tool_name: op.tool.name.clone(),
            spindle_rpm: op.spindle.rpm_at(0.0),
            start,
            link,
            duration,
            moves,
        });
    }
    if !operations.is_empty() {
        reposition(&mut now, &mut at, &mut events);
    }
    let tools = tool_times(&operations);
    Timeline {
        total: now,
        tool_changes,
        operator_stops: 0,
        operations,
        events,
        tools,
    }
}

#[cfg(test)]
#[path = "timeline_tests.rs"]
mod tests;
