// SPDX-License-Identifier: MIT
//! A program's timeline (docs/cam.md "Simulation timeline"): every move
//! with its start time and duration, its kind, feed and end point, and
//! what the post writes between the operations (the retract before a
//! tool change, the change, the spindle's spin-up, the rapid into each
//! operation and the retract at the end), so that a playback can run in
//! machine time and seek by time.
//!
//! **Time model** (as `Toolpath::machine_duration`): the machine time, each move at its feed (a rapid at the
//! machine's rapid rate) but slowed where the controller slows: arcs,
//! corners (the blend its corner tolerance allows) and the speeding up and
//! slowing down at the machine's acceleration, the defaults of
//! [`Motion`] where the machine gives none. Each operation's own time leaves out its
//! first move, the rapid from wherever the tool is, so that it equals the
//! operation's `duration` of `cam_generate`; that rapid is the
//! operation's **link**, counted in the total (after a tool change, from
//! above the operation's first point at the safe height, as the stock
//! simulation takes it). A tool change takes no
//! time yet (counted, and a change by hand is an operator stop); the
//! spindle's spin-up takes the machine's spin-up time.

use serde::Serialize;

use crate::machine::{Machine, ToolChanger};
use crate::program::Program;
use crate::toolpath::{Motion, Move, Toolpath};

pub type P3 = [f64; 3];

/// What a move is, for the readouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveKind {
    Rapid,
    /// A straight feed move.
    Line,
    /// A straight feed move straight down (X and Y unchanged).
    Plunge,
    /// An arc or a helix.
    Arc,
    /// A turning thread's pass, synchronised with the spindle.
    Thread,
}

/// A move of an operation on the timeline.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TimedMove {
    /// When it starts, seconds from the program's start.
    pub start: f64,
    /// How long it takes, seconds (0 for a first rapid from a place not
    /// known).
    pub duration: f64,
    pub kind: MoveKind,
    /// mm/min: the move's feed, a rapid's the machine's rapid rate.
    pub feed: f64,
    /// Where it ends, work coordinates (mm).
    pub to: P3,
    /// The spindle's speed during it (rpm) when the feed is per
    /// revolution (turning: at the move's mean radius, a constant surface
    /// speed under its limit); none for a rapid and in milling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rpm: Option<f64>,
    /// The feed per revolution (mm/rev; a thread's lead) in turning.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub per_rev: Option<f64>,
}

/// How a tool is changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    /// The operator changes it: the program stops.
    Manual,
    /// The controller's changer.
    Controller,
    /// The program's own changer moves (a rack).
    Program,
}

/// What happens between the moves of the operations.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// Up to the safe height before a tool change or at the end.
    Retract {
        start: f64,
        duration: f64,
        /// The safe height, work Z.
        z: f64,
    },
    /// A tool change (no time yet: counted).
    ToolChange {
        start: f64,
        duration: f64,
        tool: u32,
        name: String,
        /// The tool taken out; none at the first change.
        previous: Option<u32>,
        change: ChangeKind,
    },
    /// The spindle reaching its speed.
    SpinUp { start: f64, duration: f64, rpm: f64 },
    /// To the machine's park position at the end (time known only with
    /// the work zero's machine position).
    Park { start: f64, duration: f64 },
    /// A rapid to a place the post goes to by itself: a lathe's tool change
    /// position before a change and at the end (`to`, work coordinates).
    Reposition { start: f64, duration: f64, to: P3 },
}

impl Event {
    pub fn duration(&self) -> f64 {
        match *self {
            Event::Retract { duration, .. }
            | Event::ToolChange { duration, .. }
            | Event::SpinUp { duration, .. }
            | Event::Park { duration, .. }
            | Event::Reposition { duration, .. } => duration,
        }
    }
}

/// An operation on the timeline.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TimedOperation {
    /// Its index in the program.
    pub index: usize,
    pub name: String,
    pub tool: u32,
    pub tool_name: String,
    pub spindle_rpm: f64,
    /// When its first move starts, seconds.
    pub start: f64,
    /// Its first move from where the tool was, seconds.
    pub link: f64,
    /// Its moves after the first, seconds: `cam_generate`'s `duration`.
    pub duration: f64,
    pub moves: Vec<TimedMove>,
}

/// A tool's share of the program.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ToolTime {
    pub tool: u32,
    pub name: String,
    /// Its operations' links and moves, seconds.
    pub duration: f64,
    pub operations: usize,
}

/// A program's timeline.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Timeline {
    /// Seconds, everything counted.
    pub total: f64,
    /// Tool changes (the first tool's load included).
    pub tool_changes: usize,
    /// Of them, the ones the operator makes (the program stops).
    pub operator_stops: usize,
    pub operations: Vec<TimedOperation>,
    /// Between and around the operations, in time order.
    pub events: Vec<Event>,
    pub tools: Vec<ToolTime>,
}

/// mm at mm/min, in seconds.
fn seconds(length: f64, rate: f64) -> f64 {
    if rate > 0.0 && length > 0.0 {
        length / rate * 60.0
    } else {
        0.0
    }
}

/// What a move is, from where the tool was (not known before the first).
pub fn kind_of(from: Option<P3>, m: &Move) -> MoveKind {
    match *m {
        Move::Rapid { .. } => MoveKind::Rapid,
        Move::Arc { .. } => MoveKind::Arc,
        Move::Line { to, .. } => match from {
            Some(f)
                if (to[0] - f[0]).abs() < 1e-9 && (to[1] - f[1]).abs() < 1e-9 && to[2] < f[2] =>
            {
                MoveKind::Plunge
            }
            _ => MoveKind::Line,
        },
    }
}

/// The settings the timeline needs besides the program.
#[derive(Clone, Copy, Debug, Default)]
pub struct TimelineSettings<'a> {
    /// The machine (rapid rate, spin-up, changer, park); none: rapids at
    /// 5000 mm/min, no spin-up, changes by hand.
    pub machine: Option<&'a Machine>,
    /// The work zero's machine position, for the park move.
    pub work_origin: Option<P3>,
}

/// The program's timeline, in the order the post writes it.
pub fn timeline(program: &Program, settings: &TimelineSettings) -> Timeline {
    let machine = settings.machine;
    let rapid = machine.map_or(5000.0, |m| m.rapid_feed);
    let motion = machine.map_or(Motion::at_rapid(rapid), Machine::motion);
    let spin_up = machine.map_or(0.0, |m| m.spindle.spin_up_seconds.max(0.0));
    let safe = program.safe_z;
    let mut now = 0.0;
    let mut at: Option<P3> = None;
    let mut events = Vec::new();
    let mut operations = Vec::new();
    let mut tool: Option<u32> = None;
    let mut spindle: Option<f64> = None;
    let mut tool_changes = 0;
    let mut operator_stops = 0;

    // Up to the safe height: its time when the tool's place is known.
    let retract = |now: &mut f64, at: &mut Option<P3>, events: &mut Vec<Event>| {
        let duration = at.map_or(0.0, |p| seconds((safe - p[2]).abs(), rapid));
        events.push(Event::Retract {
            start: *now,
            duration,
            z: safe,
        });
        *now += duration;
        if let Some(p) = at {
            p[2] = safe;
        }
    };

    for (index, op) in program.operations.iter().enumerate() {
        if tool != Some(op.tool.number) {
            spindle = None;
            // Before the first tool the place is not known: no time.
            if tool.is_some() {
                retract(&mut now, &mut at, &mut events);
            }
            let change = match machine.map(|m| &m.tool_changer) {
                Some(ToolChanger::Controller) => ChangeKind::Controller,
                Some(ToolChanger::Macro(mc)) if mc.slot(op.tool.number).is_some() => {
                    ChangeKind::Program
                }
                _ => ChangeKind::Manual,
            };
            tool_changes += 1;
            if change == ChangeKind::Manual {
                operator_stops += 1;
            }
            events.push(Event::ToolChange {
                start: now,
                duration: 0.0,
                tool: op.tool.number,
                name: op.tool.name.clone(),
                previous: tool,
                change,
            });
            // After the change the tool is taken as above the operation's
            // first point at the safe height, as the stock simulation and
            // the collision check take it (where the change left it in X
            // and Y is the controller's).
            if let Some(first) = op.toolpath.moves.first() {
                let to = first.to();
                at = Some([to[0], to[1], to[2].max(safe)]);
            }
            tool = Some(op.tool.number);
        }
        let wanted = (op.spindle_rpm > 0.0).then_some(op.spindle_rpm);
        if wanted != spindle {
            if let Some(rpm) = wanted
                && spin_up > 0.0
            {
                events.push(Event::SpinUp {
                    start: now,
                    duration: spin_up,
                    rpm,
                });
                now += spin_up;
            }
            spindle = wanted;
        }

        let start = now;
        let mut moves = Vec::with_capacity(op.toolpath.moves.len());
        let mut link = 0.0;
        let mut duration = 0.0;
        // The machine time of each move: the operation's from a stop at its
        // first point (its `cam_generate` duration), the link into it on
        // its own, from where the tool is.
        let mut times = op.toolpath.machine_move_times(motion);
        if let (Some(p), Some(first)) = (at, op.toolpath.moves.first()) {
            let link = Toolpath {
                moves: vec![Move::Rapid { to: p }, *first],
                ..Toolpath::default()
            };
            times[0] = link.machine_move_times(motion)[1];
        }
        for (i, m) in op.toolpath.moves.iter().enumerate() {
            let feed = match *m {
                Move::Rapid { .. } => rapid,
                Move::Line { feed, .. } | Move::Arc { feed, .. } => feed,
            };
            let took = times[i];
            if i == 0 {
                link = took;
            } else {
                duration += took;
            }
            moves.push(TimedMove {
                start: now,
                duration: took,
                kind: kind_of(at, m),
                feed,
                to: m.to(),
                rpm: None,
                per_rev: None,
            });
            now += took;
            at = Some(m.to());
        }
        operations.push(TimedOperation {
            index,
            name: op.name.clone(),
            tool: op.tool.number,
            tool_name: op.tool.name.clone(),
            spindle_rpm: op.spindle_rpm,
            start,
            link,
            duration,
            moves,
        });
    }
    if !program.operations.is_empty() {
        retract(&mut now, &mut at, &mut events);
        if let Some(park) = machine.and_then(|m| m.park) {
            let duration = match (settings.work_origin, at) {
                (Some(o), Some(p)) => {
                    let from = [p[0] + o[0], p[1] + o[1], p[2] + o[2]];
                    let d = ((park[0] - from[0]).powi(2)
                        + (park[1] - from[1]).powi(2)
                        + (park[2] - from[2]).powi(2))
                    .sqrt();
                    seconds(d, rapid)
                }
                _ => 0.0,
            };
            events.push(Event::Park {
                start: now,
                duration,
            });
            now += duration;
        }
    }

    let tools = tool_times(&operations);
    Timeline {
        total: now,
        tool_changes,
        operator_stops,
        operations,
        events,
        tools,
    }
}

/// Each tool's share: its operations' links and moves, in the order the
/// tools come.
pub(crate) fn tool_times(operations: &[TimedOperation]) -> Vec<ToolTime> {
    let mut tools: Vec<ToolTime> = Vec::new();
    for op in operations {
        let time = op.link + op.duration;
        match tools.iter_mut().find(|t| t.tool == op.tool) {
            Some(t) => {
                t.duration += time;
                t.operations += 1;
            }
            None => tools.push(ToolTime {
                tool: op.tool,
                name: op.tool_name.clone(),
                duration: time,
                operations: 1,
            }),
        }
    }
    tools
}

#[cfg(test)]
#[path = "timeline_tests.rs"]
mod tests;
