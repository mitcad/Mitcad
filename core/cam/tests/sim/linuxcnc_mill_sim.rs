// SPDX-License-Identifier: MIT
//! The LinuxCNC milling post's selection of the next tool ahead of its
//! change (mitcad#3014) run through LinuxCNC's own interpreter `rs274`
//! (`MITCAD_LINUXCNC_SIM`, the same run as `linuxcnc_lathe_sim.rs`'s):
//! a program of tools 1, 1 and 2 for a machine whose controller changes
//! the tools. Checked in the canonical calls the interpreter makes: tool
//! 1 changed, its length offset applied from the tool table (G43 H1), then
//! tool 2 selected (`SELECT_TOOL`) before the next motion; no selection
//! after the last change; with the length offsets off the selection right
//! after the change; with the setting off none. Every block accepted. The
//! interpreter is a GPL program run apart, never linked; the test is
//! ignored in `core.cam` and run by the ctest `core.cam_linuxcnc_sim`,
//! which prints "simulator: skipped" without the variable.

use mitcad_cam::machine::{Bounds, Spindle};
use mitcad_cam::post::LinuxCnc;
use mitcad_cam::{
    Coolant, Machine, Move, PostSettings, Program, ProgramOp, SpindleDirection, Tool, ToolChanger,
    Toolpath, post,
};

use crate::controller_sim::simulator;
use crate::linuxcnc_lathe_sim::{Call, run_interpreter};

/// One cut per tool number of `tools`, in that order.
fn program(tools: &[u32]) -> Program {
    let mut p = Program::new("Preload", 15.0);
    for (i, &number) in tools.iter().enumerate() {
        p.operations.push(ProgramOp {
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
        },
        max_feed: 5000.0,
        rapid_feed: 8000.0,
        zones: vec![],
        tool_changer: ToolChanger::Controller,
        park: None,
        lathe: None,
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
}
