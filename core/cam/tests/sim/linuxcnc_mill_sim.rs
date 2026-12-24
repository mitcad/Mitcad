// SPDX-License-Identifier: MIT
//! The LinuxCNC milling post's selection of the next tool ahead of its
//! change (mitcad#3014) run through LinuxCNC's own interpreter `rs274`
//! (`MITCAD_LINUXCNC_SIM`, the same run as `linuxcnc_lathe_sim.rs`'s):
//! a program of tools 1, 1 and 2 for a machine whose controller changes
//! the tools. Checked in the canonical calls the interpreter makes: tool
//! 1 changed, its length offset applied from the tool table (G43 H1), then
//! tool 2 selected (`SELECT_TOOL`) before the next motion; no selection
//! after the last change; with the length offsets off the selection right
//! after the change; with the setting off none. Every block accepted.
//! Also a contour with three finishing passes, a Finish Feedrate, the
//! repeat and an overlap (mitcad#3109, of mitcad#3020): every block
//! accepted, the passes beside the wall at the cutting feed and only the
//! wall pass, round twice and on past its start, at the Finish Feedrate.
//! The interpreter is a GPL program run apart, never linked; the tests are
//! ignored in `core.cam` and run by the ctest `core.cam_linuxcnc_sim`,
//! which prints "simulator: skipped" without the variable.

use mitcad_cam::machine::{Bounds, Spindle};
use mitcad_cam::ops::contour::FinishingPasses;
use mitcad_cam::ops::{self, ContourOp, Depths, Direction, Entry, Heights, Side};
use mitcad_cam::post::LinuxCnc;
use mitcad_cam::{
    Contour, Coolant, Cutting, Machine, Move, PostSettings, Program, ProgramOp, SpindleDirection,
    Tool, ToolChanger, Toolpath, post,
};

use crate::controller_sim::simulator;
use crate::linuxcnc_lathe_sim::{Call, run_interpreter};

/// One cut per tool number of `tools`, in that order.
fn program(tools: &[u32]) -> Program {
    let mut p = Program::new("Preload", 15.0);
    for (i, &number) in tools.iter().enumerate() {
        p.operations.push(ProgramOp {
            copy: None,
            name: format!("Cut {}", i + 1),
            tool: Tool::flat_end_mill(number, f64::from(number) * 2.0),
            spindle_rpm: 18000.0,
            spindle: SpindleDirection::Cw,
            coolant: Coolant::Off,
            toolpath: Toolpath {
                moves: vec![
                    Move::Rapid {
                        to: [10.0, 0.0, 5.0],
                    },
                    Move::Line {
                        to: [10.0, 0.0, -2.0],
                        feed: 300.0,
                    },
                    Move::Line {
                        to: [20.0, 0.0, -2.0],
                        feed: 1000.0,
                    },
                    Move::Rapid {
                        to: [20.0, 0.0, 15.0],
                    },
                ],
                ..Toolpath::default()
            },
            notes: String::new(),
        });
    }
    p
}

/// A mill whose controller changes the tools (`T M6`).
fn carousel_mill() -> Machine {
    Machine {
        name: "Carousel mill".into(),
        controller: "linuxcnc".into(),
        travel: Bounds {
            min: [0.0, 0.0, -150.0],
            max: [800.0, 800.0, 0.0],
        },
        spindle: Spindle {
            min_rpm: 8000.0,
            max_rpm: 24000.0,
            spin_up_seconds: 0.0,
            nose_diameter: 40.0,
            nose_length: 60.0,
            power_kw: None,
        },
        max_feed: 5000.0,
        rapid_feed: 8000.0,
        rigidity: None,
        zones: vec![],
        tool_changer: ToolChanger::Controller,
        park: None,
        table: None,
        lathe: None,
        tool_change_z: None,
        acceleration: None,
        corner_tolerance: None,
    }
}

/// The tool table: tool n with a length offset of 10 n mm.
const TABLE: &str = "T1 P1 Z10 D2 ;tool 1\nT2 P2 Z20 D4 ;tool 2\n";

/// What the interpreter did with the tools, from the first selection to
/// the program's end: `S<n>` a selection, `C<n>` a change (to the tool
/// selected), `O<z>` a length offset applied (its Z, mm), `M` one or more
/// motions.
fn tool_events(calls: &[Call]) -> Vec<String> {
    let mut events: Vec<String> = Vec::new();
    let mut selected: Option<u32> = None;
    for c in calls {
        let event = match c.name.as_str() {
            "SELECT_TOOL" => {
                let n = c.num(0) as u32;
                selected = Some(n);
                format!("S{n}")
            }
            "CHANGE_TOOL" => format!("C{}", selected.expect("a tool selected before M6")),
            "USE_TOOL_LENGTH_OFFSET" => format!("O{}", c.num(2)),
            "STRAIGHT_TRAVERSE" | "STRAIGHT_FEED" | "ARC_FEED" => "M".to_owned(),
            "PROGRAM_END" => break,
            _ => continue,
        };
        if selected.is_none() || (event == "M" && events.last().is_some_and(|e| e == "M")) {
            continue;
        }
        events.push(event);
    }
    events
}

fn run(sim: &std::path::Path, name: &str, settings: &PostSettings) -> (String, Vec<String>) {
    let machine = carousel_mill();
    let text = post(&program(&[1, 1, 2]), &LinuxCnc, settings, Some(&machine)).unwrap();
    let calls = run_interpreter(sim, name, &text, TABLE).unwrap_or_else(|e| panic!("{e}"));
    let events = tool_events(&calls);
    (text, events)
}

/// The events after the last change: no selection there.
fn after_last_change(events: &[String]) -> &[String] {
    let last = events
        .iter()
        .rposition(|e| e.starts_with('C'))
        .expect("a change");
    &events[last + 1..]
}

fn changes(events: &[String]) -> Vec<&str> {
    events
        .iter()
        .filter(|e| e.starts_with('C'))
        .map(String::as_str)
        .collect()
}

/// The block the finishing program cuts round: 40 × 20 mm from the origin.
const BLOCK: [f64; 2] = [40.0, 20.0];
/// The finishing program's feeds (mm/min): cutting, plunge and finish.
const CUTTING_FEED: f64 = 1000.0;
const PLUNGE_FEED: f64 = 200.0;
const FINISH_FEED: f64 = 300.0;

/// The block cut outside with a 6 mm end mill, 6 mm deep in two levels:
/// three finishing passes 0.5 mm apart, the Finish Feedrate 300 mm/min,
/// the wall pass repeated and run on 2 mm past its start (GitHub
/// mitcad/Mitcad#1031's settings, mitcad#3109). The program and the
/// contour's toolpath.
fn finishing_program() -> (Program, Toolpath) {
    let tool = Tool::flat_end_mill(1, 6.0);
    let toolpath = ops::contour(
        &ContourOp {
            contours: vec![Contour::rectangle([0.0, 0.0], BLOCK)],
            side: Side::Outside,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -6.0,
                step_down: 3.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            stock_to_leave: 0.0,
            cutting: Cutting {
                spindle_rpm: 18000.0,
                feed: CUTTING_FEED,
                plunge_feed: PLUNGE_FEED,
                ramp_feed: None,
            },
            entry: Entry::Plunge,
            tabs: None,
            ramp: None,
            lead: None,
            extension: 0.0,
            sides: Vec::new(),
            finishing: Some(FinishingPasses {
                passes: 3,
                stepover: 0.5,
            }),
            finish_feed: Some(FINISH_FEED),
            repeat_finishing: true,
            finishing_overlap: 2.0,
            finishing_stepdowns: None,
            finish_at_final_depth: false,
            order_by_depth: false,
            lead_out: None,
            entry_points: Vec::new(),
        },
        &tool,
    )
    .unwrap_or_else(|e| panic!("finishing passes: {}", e.message));
    let mut p = Program::new("Finishing passes", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Contour".into(),
        tool,
        spindle_rpm: 18000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: toolpath.clone(),
        notes: String::new(),
    });
    (p, toolpath)
}

/// A feed motion the interpreter made (lines and arcs): where it started
/// and ended (X, Y, Z) and its feed.
#[derive(Debug)]
struct FeedMotion {
    from: [f64; 3],
    to: [f64; 3],
    feed: f64,
}

/// The interpreter's feed motions, each with the feed set before it.
fn feed_motions(calls: &[Call]) -> Vec<FeedMotion> {
    let mut at: Option<[f64; 3]> = None;
    let mut feed = 0.0;
    let mut out = Vec::new();
    for c in calls {
        let to = match c.name.as_str() {
            "SET_FEED_RATE" => {
                feed = c.num(0);
                continue;
            }
            "STRAIGHT_TRAVERSE" => {
                at = Some([c.num(0), c.num(1), c.num(2)]);
                continue;
            }
            "STRAIGHT_FEED" => [c.num(0), c.num(1), c.num(2)],
            // In the XY plane: the end's X and Y, then the centre's, the
            // turn, and the end's Z.
            "ARC_FEED" => [c.num(0), c.num(1), c.num(5)],
            _ => continue,
        };
        if let Some(from) = at {
            out.push(FeedMotion { from, to, feed });
        }
        at = Some(to);
    }
    out
}

/// How far `p` lies from the block (outside it; 0 on it or inside).
fn off_block(p: [f64; 3]) -> f64 {
    let dx = (-p[0]).max(p[0] - BLOCK[0]).max(0.0);
    let dy = (-p[1]).max(p[1] - BLOCK[1]).max(0.0);
    dx.hypot(dy)
}

/// The level cuts at `z` of the contour's toolpath at `feed`: how many.
fn level_cuts(toolpath: &Toolpath, z: f64, feed: f64) -> usize {
    let mut at = [0.0, 0.0, f64::INFINITY];
    let mut n = 0;
    for m in &toolpath.moves {
        let to = m.to();
        let f = match m {
            Move::Line { feed, .. } | Move::Arc { feed, .. } => Some(*feed),
            Move::Rapid { .. } => None,
        };
        if f == Some(feed) && (at[2] - z).abs() < 1e-9 && (to[2] - z).abs() < 1e-9 {
            n += 1;
        }
        at = to;
    }
    n
}

mod linuxcnc_sim {
    use super::*;

    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn the_next_tool_is_selected_after_the_first_change_and_its_offset() {
        let Some(sim) = simulator("MITCAD_LINUXCNC_SIM") else {
            return;
        };
        let (text, events) = run(&sim, "mill-preload", &PostSettings::default());
        // T1 M6, G43 H1 (tool 1's offset), then T2 before the next motion.
        assert_eq!(
            events[..5],
            ["S1", "C1", "O10", "S2", "M"],
            "{events:?}\n{text}"
        );
        assert_eq!(changes(&events), ["C1", "C2"], "{events:?}\n{text}");
        let tail = after_last_change(&events);
        assert_eq!(
            tail.first().map(String::as_str),
            Some("O20"),
            "{events:?}\n{text}"
        );
        assert!(
            !tail.iter().any(|e| e.starts_with('S')),
            "{events:?}\n{text}"
        );
    }

    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn without_length_offsets_the_next_tool_follows_the_change() {
        let Some(sim) = simulator("MITCAD_LINUXCNC_SIM") else {
            return;
        };
        let settings = PostSettings {
            tool_length_offset: Some(false),
            ..PostSettings::default()
        };
        let (text, events) = run(&sim, "mill-preload-no-offset", &settings);
        assert_eq!(events[..4], ["S1", "C1", "S2", "M"], "{events:?}\n{text}");
        assert_eq!(changes(&events), ["C1", "C2"], "{events:?}\n{text}");
        assert!(
            !events.iter().any(|e| e.starts_with('O')),
            "{events:?}\n{text}"
        );
        let tail = after_last_change(&events);
        assert!(
            !tail.iter().any(|e| e.starts_with('S')),
            "{events:?}\n{text}"
        );
    }

    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn with_the_setting_off_no_tool_is_selected_ahead() {
        let Some(sim) = simulator("MITCAD_LINUXCNC_SIM") else {
            return;
        };
        let settings = PostSettings {
            preload_next_tool: Some(false),
            ..PostSettings::default()
        };
        let (text, events) = run(&sim, "mill-preload-off", &settings);
        assert_eq!(events[..4], ["S1", "C1", "O10", "M"], "{events:?}\n{text}");
        assert_eq!(changes(&events), ["C1", "C2"], "{events:?}\n{text}");
        // Tool 2 selected only in its own change's block.
        let first_change = events.iter().position(|e| e == "C1").unwrap();
        let second_change = events.iter().position(|e| e == "C2").unwrap();
        assert!(
            !events[first_change + 1..second_change - 1]
                .iter()
                .any(|e| e.starts_with('S')),
            "{events:?}\n{text}"
        );
    }

    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn three_finishing_passes_run_with_only_the_wall_at_the_finish_feed() {
        let Some(sim) = simulator("MITCAD_LINUXCNC_SIM") else {
            return;
        };
        let (program, toolpath) = finishing_program();
        let text = post(
            &program,
            &LinuxCnc,
            &PostSettings::default(),
            Some(&carousel_mill()),
        )
        .unwrap();
        // Every block accepted, no error, to the program's end.
        let calls = run_interpreter(&sim, "mill-finishing-passes", &text, TABLE)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(calls.iter().any(|c| c.name == "PROGRAM_END"), "{text}");
        let motions = feed_motions(&calls);
        // The level cuts at the bottom (the deepest Z the tool feeds to,
        // in the interpreter's coordinates).
        let bottom = motions
            .iter()
            .map(|m| m.to[2])
            .fold(f64::INFINITY, f64::min);
        let level: Vec<&FeedMotion> = motions
            .iter()
            .filter(|m| (m.from[2] - bottom).abs() < 1e-3 && (m.to[2] - bottom).abs() < 1e-3)
            .collect();
        // Each ends on one of the passes: the wall's 3 mm (the tool's
        // radius) from the block, the others 3.5 and 4 mm; the wall pass
        // at the Finish Feedrate and last, the others at the cutting feed.
        let mut on_pass = [0usize; 3];
        let mut wall_reached = false;
        for m in &level {
            let off = off_block(m.to);
            let pass = (0..3)
                .find(|&k| (off - (3.0 + 0.5 * k as f64)).abs() < 2e-3)
                .unwrap_or_else(|| panic!("off every pass: {m:?}\n{text}"));
            on_pass[pass] += 1;
            let wall = pass == 0;
            assert!(
                wall || !wall_reached,
                "a pass after the wall: {m:?}\n{text}"
            );
            wall_reached |= wall;
            let feed = if wall { FINISH_FEED } else { CUTTING_FEED };
            assert!((m.feed - feed).abs() < 1e-6, "{m:?}\n{text}");
        }
        assert!(on_pass.iter().all(|&n| n > 0), "{on_pass:?}\n{text}");
        // The wall round twice and on past its start: every level cut of
        // the toolpath's wall pass, more than two laps of four sides and
        // four corners.
        let wall = level_cuts(&toolpath, -6.0, FINISH_FEED);
        assert!(wall > 16, "{wall}");
        assert_eq!(on_pass[0], wall, "{text}");
    }
}
