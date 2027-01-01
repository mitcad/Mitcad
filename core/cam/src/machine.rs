// SPDX-License-Identifier: MIT
//! The machine model: travel, spindle, feeds, the zones the tool and the
//! spindle must keep out of (clamps, a vise, a tool rack, the gantry's
//! parts), and the tool changer, with the check of a program against it
//! (docs/cam.md, "Machine model").
//!
//! Machine coordinates are the controller's: the controlled point is the
//! spindle's gauge line (the end of the spindle nose, where a tool's
//! length is measured from), so a tool's tip is `length` below it.

use serde::{Deserialize, Serialize};

use crate::program::Program;
use crate::stock::rapid_legs;
use crate::tool::Tool;
use crate::toolpath::{Motion, Move, P3, move_points, vertical_feed};

/// A box in machine coordinates (mm).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub min: P3,
    pub max: P3,
}

impl Bounds {
    pub fn contains(&self, p: P3) -> bool {
        (0..3).all(|k| p[k] >= self.min[k] - 1e-9 && p[k] <= self.max[k] + 1e-9)
    }
}

/// A part of the machine or the fixture the tool and the spindle must
/// not touch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub name: String,
    pub bounds: Bounds,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spindle {
    pub min_rpm: f64,
    pub max_rpm: f64,
    /// The wait after starting the spindle before cutting (seconds).
    #[serde(default)]
    pub spin_up_seconds: f64,
    /// The diameter of the collet nut or holder and the spindle body
    /// above the tool, as one cylinder (mm).
    pub nose_diameter: f64,
    /// How far that cylinder reaches up from the gauge line (mm).
    pub nose_length: f64,
    /// The spindle motor's power (kW), for the speeds and feeds
    /// calculator's power check; none: not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_kw: Option<f64>,
}

/// A tool's place in a rack, in machine coordinates: where the gauge line
/// is when the tool sits in its slot.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RackSlot {
    pub tool: u32,
    pub position: P3,
}

/// A tool changer the program drives itself: a rack of slots and the
/// G-code that puts a tool away and takes one (docs/cam.md, "Tool
/// changers"). In the lines, `{tool}` is the tool's number, `{x}`, `{y}`,
/// `{z}` its slot (machine coordinates, in the program's units),
/// `{safe_z}` the machine's safe Z for the moves to the rack, `{name}` the
/// tool's name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MacroChanger {
    pub slots: Vec<RackSlot>,
    /// Machine Z the spindle moves at to and from the rack.
    pub safe_z: f64,
    /// Puts the tool in the spindle away into its slot.
    pub unload: Vec<String>,
    /// Takes the next tool from its slot.
    pub load: Vec<String>,
}

impl MacroChanger {
    pub fn slot(&self, tool: u32) -> Option<&RackSlot> {
        self.slots.iter().find(|s| s.tool == tool)
    }
}

/// How tools are changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolChanger {
    /// The operator changes the tool when the program stops for it.
    #[default]
    Manual,
    /// The controller's own changer: its tool change command runs the
    /// controller's macro or changer (a DIY changer configured in the
    /// controller).
    Controller,
    /// A DIY changer driven by the program's own moves.
    Macro(MacroChanger),
}

/// A CNC machine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub name: String,
    /// The post-processor's id (`grbl`, `grblhal`, `reprapfirmware`,
    /// `millenniumos`, `mach3`, `mach4`, `linuxcnc`, `carvera`,
    /// `carvera_air`, `estlcam`, `haas_pre_ngc`, `masso`,
    /// `richauto_dsp`, `twotrees_ttc6050`, `centroid`).
    pub controller: String,
    /// Where the gauge line can go.
    pub travel: Bounds,
    pub spindle: Spindle,
    /// The fastest cutting feed (mm/min).
    pub max_feed: f64,
    /// The rapid rate (mm/min), for time estimates.
    pub rapid_feed: f64,
    /// How stiff the machine is: how deep and wide the speeds and feeds
    /// calculator's cuts go; none: not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rigidity: Option<crate::cutting_data::Rigidity>,
    #[serde(default)]
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub tool_changer: ToolChanger,
    /// Where the spindle goes at the end of a program (machine
    /// coordinates), if anywhere.
    #[serde(default)]
    pub park: Option<P3>,
    /// A lathe's own data (mitcad#1869): the machine is a lathe, its
    /// controller a turning dialect, X the distance from the spindle axis
    /// (`turning::lathe`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lathe: Option<crate::turning::Lathe>,
    /// A milling machine's or a router's table, drawn under the stock in
    /// Simulate; none: not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<crate::table::Table>,
    /// The machine Z (G53) the spindle goes straight up to before each
    /// tool change and at the program's end, where the controller's post
    /// writes such a move (LinuxCNC, Mach3, Mach4, Centroid CNC12); none: machine zero.
    /// A little under it (-2) keeps the spindle off the Z home switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_change_z: Option<f64>,
    /// How fast the axes speed up and slow down (mm/s^2), for the machine
    /// time: corners and arcs slow the machine;
    /// none: [`Motion::ACCEL`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceleration: Option<f64>,
    /// How far the controller may leave the path to keep speed round a
    /// corner (mm, LinuxCNC's G64 P), for the machine time; none:
    /// [`Motion::TOLERANCE`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_tolerance: Option<f64>,
    /// The fastest a mill or a router feeds straight up or down (mm/min), on
    /// a ramp or a helix the part of the feed that goes down; none: as fast
    /// as across, `max_feed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_feed_z: Option<f64>,
    /// How fast the Z axis speeds up and slows down (mm/s^2), for the machine
    /// time; none: as the other axes, `acceleration`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceleration_z: Option<f64>,
}

impl Machine {
    /// What its machine time is estimated with: its acceleration, corner
    /// tolerance and rapid rate, the defaults where none is given.
    pub fn motion(&self) -> Motion {
        Motion {
            accel: self
                .acceleration
                .filter(|a| a.is_finite() && *a > 0.0)
                .unwrap_or(Motion::ACCEL),
            accel_z: self.acceleration_z.filter(|a| a.is_finite() && *a > 0.0),
            // 0: exact stops at every corner.
            tolerance: self
                .corner_tolerance
                .filter(|t| t.is_finite() && *t >= 0.0)
                .unwrap_or(Motion::TOLERANCE),
            rapid: self.rapid_feed,
        }
    }
}

/// Where the work offset is on the machine: the machine position of the
/// work coordinates' origin (the point a zero-length tool's tip would be
/// at with the work offset's zero), as the operator sets it up.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub work_origin: P3,
}

/// What was found wrong. `message` is for people, in words; the place is
/// in `at` (work coordinates) and `operation` for tools and agents.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub message: String,
    /// The operation's index in the program.
    pub operation: usize,
    #[serde(default)]
    pub at: Option<P3>,
}

/// Checks a program against the machine: speeds and feeds within its
/// limits, the gauge line within the travel, and the tool and the spindle
/// nose clear of every zone. Moves are sampled at most a quarter of the
/// tool's radius apart (1 mm at most); a zone thinner than that between
/// two samples can be missed. A move between operations with the same
/// tool belongs to the destination operation. One finding per operation
/// and kind.
pub fn check(machine: &Machine, program: &Program, placement: &Placement) -> Vec<Finding> {
    check_with_optional_placement(machine, program, Some(placement))
}

/// Checks the spindle speed and cutting feeds, and checks travel and
/// keep-out zones when the work zero's machine position is known.
pub fn check_with_optional_placement(
    machine: &Machine,
    program: &Program,
    placement: Option<&Placement>,
) -> Vec<Finding> {
    check_with_moves(machine, program, placement)
        .into_iter()
        .map(|placed| placed.finding)
        .collect()
}

/// What a finding of the machine check is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    /// The spindle speed is outside the spindle's.
    Spindle,
    /// A cutting feed is over the machine's fastest.
    Feed,
    /// The gauge line leaves the travel.
    Travel,
    /// The tool or the spindle runs into a keep-out zone.
    Zone,
}

/// A finding of the machine check with what it is about and the move of
/// its operation's toolpath where it is found (simulation S5: its place on
/// the timeline): the first move too fast, the sample out of travel or in
/// a zone; none for the spindle speed (the operation as a whole).
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedFinding {
    pub finding: Finding,
    pub kind: FindingKind,
    pub move_index: Option<usize>,
}

/// [`check_with_optional_placement`]'s findings, each placed
/// ([`PlacedFinding`]).
pub fn check_with_moves(
    machine: &Machine,
    program: &Program,
    placement: Option<&Placement>,
) -> Vec<PlacedFinding> {
    let mut out = Vec::new();
    let mut tool_number = None;
    let mut at = None;
    for (i, op) in program.operations.iter().enumerate() {
        if tool_number != Some(op.tool.number) {
            // The post loses its position on a tool change, even if
            // the operation that changes the tool has no moves.
            tool_number = Some(op.tool.number);
            at = None;
        }
        if op.spindle_rpm > 0.0
            && (op.spindle_rpm < machine.spindle.min_rpm
                || op.spindle_rpm > machine.spindle.max_rpm)
        {
            out.push(PlacedFinding {
                finding: Finding {
                    message: format!(
                        "{}: the spindle speed is outside what the spindle can do.",
                        op.name
                    ),
                    operation: i,
                    at: None,
                },
                kind: FindingKind::Spindle,
                move_index: None,
            });
        }
        let too_fast = op.toolpath.moves.iter().position(|m| match *m {
            Move::Line { feed, .. } | Move::Arc { feed, .. } => feed > machine.max_feed,
            Move::Rapid { .. } => false,
        });
        if let Some(first) = too_fast {
            out.push(PlacedFinding {
                finding: Finding {
                    message: format!("{}: a feed is faster than the machine can cut.", op.name),
                    operation: i,
                    at: None,
                },
                kind: FindingKind::Feed,
                move_index: Some(first),
            });
        }
        // Up and down the machine may be slower than across.
        if let Some(most) = machine.max_feed_z {
            let mut from = at;
            let too_fast = op.toolpath.moves.iter().position(|m| {
                let before = from.replace(m.to());
                before.is_some_and(|p| vertical_feed(p, m) > most * (1.0 + 1e-9))
            });
            if let Some(first) = too_fast {
                out.push(PlacedFinding {
                    finding: Finding {
                        message: format!(
                            "{}: a move goes up or down faster than the machine's maximum Z feed.",
                            op.name
                        ),
                        operation: i,
                        at: None,
                    },
                    kind: FindingKind::Feed,
                    move_index: Some(first),
                });
            }
        }
        if let Some(placement) = placement {
            out.extend(check_moves(
                machine,
                i,
                &op.name,
                &op.tool,
                &op.toolpath.moves,
                placement,
                at,
            ));
        }
        if let Some(last) = op.toolpath.moves.last() {
            at = Some(last.to());
        }
    }
    out
}

fn check_moves(
    machine: &Machine,
    i: usize,
    name: &str,
    tool: &Tool,
    moves: &[Move],
    placement: &Placement,
    mut at: Option<P3>,
) -> Vec<PlacedFinding> {
    let mut out = Vec::new();
    let step = (tool.radius() / 4.0).clamp(0.05, 1.0);
    let mut outside = false;
    let mut hit: Vec<bool> = vec![false; machine.zones.len()];
    for (move_index, m) in moves.iter().enumerate() {
        let samples = match at {
            None => vec![m.to()],
            Some(from) => {
                let mut prev = from;
                let mut pts = Vec::new();
                let points = match (move_index, *m) {
                    (0, Move::Rapid { to }) => {
                        let mut ends: Vec<_> = rapid_legs(from, to)
                            .into_iter()
                            .map(|(_, end)| end)
                            .collect();
                        if ends.last() != Some(&to) {
                            ends.push(to);
                        }
                        ends
                    }
                    _ => move_points(from, m, step / 4.0),
                };
                for q in points {
                    let d = ((q[0] - prev[0]).powi(2)
                        + (q[1] - prev[1]).powi(2)
                        + (q[2] - prev[2]).powi(2))
                    .sqrt();
                    let n = ((d / step).ceil() as usize).max(1);
                    for k in 1..=n {
                        let t = k as f64 / n as f64;
                        pts.push([
                            prev[0] + (q[0] - prev[0]) * t,
                            prev[1] + (q[1] - prev[1]) * t,
                            prev[2] + (q[2] - prev[2]) * t,
                        ]);
                    }
                    prev = q;
                }
                pts
            }
        };
        for p in samples {
            let tip = [
                p[0] + placement.work_origin[0],
                p[1] + placement.work_origin[1],
                p[2] + placement.work_origin[2],
            ];
            let gauge = [tip[0], tip[1], tip[2] + tool.length];
            if !outside && !machine.travel.contains(gauge) {
                outside = true;
                out.push(PlacedFinding {
                    finding: Finding {
                        message: format!("{}: the tool goes beyond the machine's travel.", name),
                        operation: i,
                        at: Some(p),
                    },
                    kind: FindingKind::Travel,
                    move_index: Some(move_index),
                });
            }
            for (z, zone) in machine.zones.iter().enumerate() {
                if hit[z] {
                    continue;
                }
                let tool_hits = cylinder_hits_box(tip, tool.radius(), tool.length, &zone.bounds);
                let nose_hits = cylinder_hits_box(
                    gauge,
                    machine.spindle.nose_diameter / 2.0,
                    machine.spindle.nose_length,
                    &zone.bounds,
                );
                if tool_hits || nose_hits {
                    hit[z] = true;
                    let what = if tool_hits { "the tool" } else { "the spindle" };
                    out.push(PlacedFinding {
                        finding: Finding {
                            message: format!("{}: {} runs into {}.", name, what, zone.name),
                            operation: i,
                            at: Some(p),
                        },
                        kind: FindingKind::Zone,
                        move_index: Some(move_index),
                    });
                }
            }
        }
        at = Some(m.to());
    }
    out
}

/// Whether an upright cylinder from `base` up by `height` with `radius`
/// overlaps the box (touching is not overlapping).
fn cylinder_hits_box(base: P3, radius: f64, height: f64, b: &Bounds) -> bool {
    let (z0, z1) = (base[2], base[2] + height);
    if z1 <= b.min[2] + 1e-9 || z0 >= b.max[2] - 1e-9 {
        return false;
    }
    let cx = base[0].clamp(b.min[0], b.max[0]);
    let cy = base[1].clamp(b.min[1], b.max[1]);
    (base[0] - cx).hypot(base[1] - cy) < radius - 1e-9
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::{Coolant, ProgramOp, SpindleDirection};
    use crate::toolpath::{Toolpath, dist3};

    fn router() -> Machine {
        Machine {
            name: "Router".into(),
            controller: "grblhal".into(),
            travel: Bounds {
                min: [0.0, 0.0, -200.0],
                max: [800.0, 800.0, 0.0],
            },
            spindle: Spindle {
                min_rpm: 8000.0,
                max_rpm: 24000.0,
                spin_up_seconds: 3.0,
                nose_diameter: 40.0,
                nose_length: 60.0,
                power_kw: None,
            },
            max_feed: 5000.0,
            rapid_feed: 8000.0,
            rigidity: None,
            zones: vec![Zone {
                name: "the front clamp".into(),
                bounds: Bounds {
                    min: [90.0, 40.0, -200.0],
                    max: [130.0, 60.0, -150.0],
                },
            }],
            tool_changer: ToolChanger::Manual,
            park: Some([0.0, 780.0, 0.0]),
            table: None,
            lathe: None,
            tool_change_z: None,
            acceleration: None,
            corner_tolerance: None,
            max_feed_z: None,
            acceleration_z: None,
        }
    }

    fn program(moves: Vec<Move>, rpm: f64) -> Program {
        let mut p = Program::new("test", 10.0);
        p.operations.push(ProgramOp {
            copy: None,
            name: "Contour 1".into(),
            tool: Tool::flat_end_mill(1, 6.0),
            spindle_rpm: rpm,
            spindle: SpindleDirection::Cw,
            coolant: Coolant::Off,
            toolpath: Toolpath {
                moves,
                ..Toolpath::default()
            },
            notes: String::new(),
        });
        p
    }

    // The work origin 100 mm in from the corner, the stock's top 160 mm
    // below the gauge line's top: the clamp's top is 10 mm below the
    // work's zero.
    const AT: Placement = Placement {
        work_origin: [100.0, 100.0, -140.0],
    };

    #[test]
    fn a_cut_into_a_clamp_is_found_once_in_words() {
        // Down at 20 mm below zero across the clamp (y -60..-40 in work).
        let p = program(
            vec![
                Move::Rapid {
                    to: [10.0, -30.0, 5.0],
                },
                Move::Line {
                    to: [10.0, -30.0, -20.0],
                    feed: 300.0,
                },
                Move::Line {
                    to: [10.0, -80.0, -20.0],
                    feed: 1000.0,
                },
                Move::Line {
                    to: [15.0, -80.0, -20.0],
                    feed: 1000.0,
                },
            ],
            18000.0,
        );
        let f = check(&router(), &p, &AT);
        assert_eq!(f.len(), 1);
        assert_eq!(
            f[0].message,
            "Contour 1: the tool runs into the front clamp."
        );
        let at = f[0].at.unwrap();
        assert!(at[1] <= -40.0 + 3.0 + 0.3 && at[1] >= -40.0);
    }

    #[test]
    fn the_spindle_nose_is_checked_above_the_tool() {
        // High above the clamp the tool clears it but the 40 mm nose does
        // not reach down to it either; low beside it the nose catches it.
        let mut m = router();
        m.zones[0].bounds = Bounds {
            min: [90.0, 40.0, -200.0],
            max: [130.0, 60.0, -100.0],
        };
        // Tool tip 18 mm beside the clamp's edge: the 3 mm radius tool
        // clears it, the 20 mm radius nose 23 mm above the tip does not.
        let p = program(
            vec![
                Move::Rapid {
                    to: [10.0, -22.0, 5.0],
                },
                Move::Line {
                    to: [10.0, -22.0, -5.0],
                    feed: 300.0,
                },
            ],
            18000.0,
        );
        let f = check(&m, &p, &AT);
        assert_eq!(f.len(), 1);
        assert_eq!(
            f[0].message,
            "Contour 1: the spindle runs into the front clamp."
        );
    }

    #[test]
    fn travel_speed_and_feed_limits_are_found() {
        let p = program(
            vec![
                Move::Rapid {
                    to: [0.0, 0.0, 10.0],
                },
                Move::Line {
                    to: [750.0, 0.0, 10.0],
                    feed: 9000.0,
                },
            ],
            30000.0,
        );
        let f = check(&router(), &p, &AT);
        let messages: Vec<&str> = f.iter().map(|x| x.message.as_str()).collect();
        assert_eq!(
            messages,
            vec![
                "Contour 1: the spindle speed is outside what the spindle can do.",
                "Contour 1: a feed is faster than the machine can cut.",
                "Contour 1: the tool goes beyond the machine's travel.",
            ]
        );
        assert_eq!(check_with_optional_placement(&router(), &p, None), f[..2]);
    }

    /// A Z axis slower than X and Y (mitcad#8003): a plunge, a tap's way out,
    /// a ramp and a helix are found by how fast they go up or down, with and
    /// without a placement; a cut across may use the whole feed.
    #[test]
    fn a_move_up_or_down_is_checked_against_the_z_feed() {
        type MoveAt<'a> = &'a dyn Fn(f64) -> Move;
        let mut slow = router();
        slow.max_feed_z = Some(400.0);
        let from = [10.0, 0.0, 0.0];
        let found = |machine: &Machine, to: &dyn Fn(f64) -> Move, feed: f64| {
            let p = program(vec![Move::Rapid { to: from }, to(feed)], 10000.0);
            [None, Some(&AT)].map(|placement| {
                check_with_moves(machine, &p, placement)
                    .iter()
                    .filter(|f| f.kind == FindingKind::Feed)
                    .map(|f| f.move_index)
                    .collect::<Vec<_>>()
            })
        };
        let line = |to: P3| move |feed: f64| Move::Line { to, feed };
        // 45 degrees down in one turn.
        let helix = |feed: f64| Move::Arc {
            to: [10.0, 0.0, -20.0 * std::f64::consts::PI],
            center: [0.0, 0.0],
            ccw: true,
            feed,
        };
        let cases: [(MoveAt<'_>, f64, f64); 5] = [
            (&line([10.0, 0.0, -5.0]), 400.0, 401.0),
            (&line([10.0, 0.0, 5.0]), 400.0, 401.0),
            // 3 across for 4 down.
            (&line([40.0, 0.0, -40.0]), 500.0, 502.0),
            (&helix, 565.0, 567.0),
            (&line([60.0, 0.0, 0.0]), 5000.0, 5001.0),
        ];
        for (k, (to, right, over)) in cases.into_iter().enumerate() {
            assert_eq!(found(&slow, to, right), [vec![], vec![]], "case {k}");
            let one = vec![Some(1)];
            assert_eq!(found(&slow, to, over), [one.clone(), one], "case {k}");
            // Without a Z feed of its own the machine is as before.
            assert_eq!(found(&router(), to, right), [vec![], vec![]], "case {k}");
        }
        assert_eq!(found(&router(), cases[0].0, 4000.0), [vec![], vec![]]);
    }

    #[test]
    fn each_finding_has_the_move_it_is_found_at() {
        // The spindle speed is the operation's; the feed too fast first at
        // move 2; the travel left at move 3; the clamp hit at move 5.
        let p = program(
            vec![
                Move::Rapid {
                    to: [10.0, -30.0, 5.0],
                },
                Move::Line {
                    to: [10.0, -30.0, -20.0],
                    feed: 300.0,
                },
                Move::Line {
                    to: [10.0, -20.0, -20.0],
                    feed: 6000.0,
                },
                Move::Line {
                    to: [750.0, -20.0, -20.0],
                    feed: 1000.0,
                },
                Move::Line {
                    to: [10.0, -20.0, -20.0],
                    feed: 1000.0,
                },
                Move::Line {
                    to: [10.0, -80.0, -20.0],
                    feed: 1000.0,
                },
            ],
            30000.0,
        );
        let found = check_with_moves(&router(), &p, Some(&AT));
        let places: Vec<(FindingKind, Option<usize>)> =
            found.iter().map(|f| (f.kind, f.move_index)).collect();
        use FindingKind::*;
        assert_eq!(
            places,
            vec![
                (Spindle, None),
                (Feed, Some(2)),
                (Travel, Some(3)),
                (Zone, Some(5))
            ],
            "{found:?}"
        );
        // The same findings as the check without the moves.
        let plain: Vec<Finding> = found.into_iter().map(|f| f.finding).collect();
        assert_eq!(plain, check(&router(), &p, &AT));
    }

    const DRILL_PLACEMENT: Placement = Placement {
        work_origin: [100.0, 100.0, -70.0],
    };

    fn clamp_between_holes() -> Machine {
        let mut machine = router();
        machine.zones[0] = Zone {
            name: "the middle clamp".into(),
            bounds: Bounds {
                min: [125.0, 110.0, -80.0],
                max: [135.0, 130.0, -45.0],
            },
        };
        machine.spindle.nose_diameter = 20.0;
        machine.park = None;
        machine
    }

    fn drilling(name: &str, points: Vec<[f64; 2]>) -> ProgramOp {
        use crate::ops::{Depths, DrillOp, Heights, drill};
        use crate::tool::{Cutting, ToolShape};

        let mut tool = Tool::flat_end_mill(1, 3.0);
        tool.shape = ToolShape::Drill { point_angle: 118.0 };
        let drill_op = DrillOp {
            dwell: 0.0,
            min_peck: 0.0,
            peck_reduction: 0.0,
            points,
            depths: Depths {
                top: 0.0,
                bottom: -3.0,
                step_down: 3.0,
            },
            heights: Heights {
                clearance: 15.0,
                retract: 2.0,
                feed: None,
            },
            peck: false,
            chip_break: false,
            canned_cycle: false,
            cutting: Cutting {
                spindle_rpm: 10000.0,
                feed: 150.0,
                plunge_feed: 150.0,
                ramp_feed: None,
            },
            order: Default::default(),
            tap: None,
            bore: None,
        };
        ProgramOp {
            copy: None,
            name: name.into(),
            toolpath: drill(&drill_op, &tool).unwrap(),
            tool,
            spindle_rpm: drill_op.cutting.spindle_rpm,
            spindle: SpindleDirection::Cw,
            coolant: Coolant::Off,
            notes: String::new(),
        }
    }

    fn split_drilling() -> Program {
        let mut program = Program::new("Two holes", 15.0);
        program.operations = vec![
            drilling("Drill left", vec![[5.0, 20.0]]),
            drilling("Drill right", vec![[55.0, 20.0]]),
        ];
        program
    }

    #[test]
    fn one_or_two_drilling_operations_find_the_same_clamp_crossing() {
        use crate::post::{PostSettings, dialect, post};

        let mut machine = clamp_between_holes();
        let split = split_drilling();
        let mut single = Program::new("Two holes", 15.0);
        single.operations = vec![drilling("Drill both", vec![[5.0, 20.0], [55.0, 20.0]])];
        let settings = PostSettings {
            comments: false,
            ..PostSettings::default()
        };
        let controller = dialect(&machine.controller).unwrap();
        let single_code = post(&single, controller.as_ref(), &settings, Some(&machine)).unwrap();
        let split_code = post(&split, controller.as_ref(), &settings, Some(&machine)).unwrap();
        assert_eq!(single_code, split_code);
        assert!(split_code.contains("G0 Z15\nG0 X55\n"));

        let single_findings = check(&machine, &single, &DRILL_PLACEMENT);
        let split_findings = check(&machine, &split, &DRILL_PLACEMENT);
        assert_eq!(single_findings.len(), 1);
        assert_eq!(split_findings.len(), 1);
        let single_hit = &single_findings[0];
        let split_hit = &split_findings[0];
        assert_eq!(single_hit.operation, 0);
        assert_eq!(split_hit.operation, 1);
        assert_eq!(
            single_hit.message,
            "Drill both: the tool runs into the middle clamp."
        );
        assert_eq!(
            split_hit.message,
            "Drill right: the tool runs into the middle clamp."
        );
        let hit = split_hit.at.unwrap();
        assert!((23.5..=24.0).contains(&hit[0]));
        assert!(dist3(hit, [hit[0], 20.0, 15.0]) <= 1e-6);
        assert!(dist3(hit, single_hit.at.unwrap()) <= 1e-6);

        machine.zones[0].bounds.max[2] = -56.0;
        assert!(check(&machine, &split, &DRILL_PLACEMENT).is_empty());
    }

    #[test]
    fn travel_is_sampled_before_the_destination_endpoint() {
        let mut machine = clamp_between_holes();
        machine.zones.clear();
        machine.travel.max[0] = 145.0;
        let findings = check(&machine, &split_drilling(), &DRILL_PLACEMENT);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].operation, 1);
        assert!(findings[0].message.contains("beyond the machine's travel"));
        let hit = findings[0].at.unwrap();
        assert!((45.0..=45.375).contains(&hit[0]));
        assert!(dist3(hit, [hit[0], 20.0, 15.0]) <= 1e-6);
    }

    #[test]
    fn the_spindle_follows_the_posted_rapid_height_between_operations() {
        let mut machine = clamp_between_holes();
        machine.spindle.nose_length = 20.0;
        machine.zones[0].bounds.min[2] = -24.0;
        machine.zones[0].bounds.max[2] = -20.0;
        let mut program = split_drilling();
        let low_left = Move::Rapid {
            to: [5.0, 20.0, -5.0],
        };
        let high_right = Move::Rapid {
            to: [55.0, 20.0, 15.0],
        };
        // A diagonal between the same endpoints passes below the zone.
        for (start, end) in [(low_left, high_right), (high_right, low_left)] {
            program.operations[0].toolpath.moves = vec![start];
            program.operations[1].toolpath.moves = vec![end];
            let findings = check(&machine, &program, &DRILL_PLACEMENT);
            assert_eq!(findings.len(), 1);
            assert_eq!(findings[0].operation, 1);
            assert_eq!(
                findings[0].message,
                "Drill right: the spindle runs into the middle clamp."
            );
            assert!((findings[0].at.unwrap()[2] - 15.0).abs() <= 1e-6);
        }
    }

    #[test]
    fn the_first_position_is_unknown_until_a_move_places_the_tool() {
        let mut machine = clamp_between_holes();
        // The zone would also catch a move from an assumed work origin.
        machine.zones[0].bounds.min[1] = 100.0;
        let mut initial = Program::new("First hole", 15.0);
        assert!(check(&machine, &initial, &DRILL_PLACEMENT).is_empty());

        initial.operations = vec![drilling("Drill right", vec![[55.0, 20.0]])];
        assert!(check(&machine, &initial, &DRILL_PLACEMENT).is_empty());

        initial.operations = vec![drilling("Drill at clamp", vec![[30.0, 20.0]])];
        let findings = check(&machine, &initial, &DRILL_PLACEMENT);
        assert_eq!(findings.len(), 1);
        assert!(dist3(findings[0].at.unwrap(), [30.0, 20.0, 15.0]) <= 1e-6);
    }
}
