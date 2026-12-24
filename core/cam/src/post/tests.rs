// SPDX-License-Identifier: MIT
//! Golden G-code of each dialect, and the post run's options.

use super::*;
use crate::machine::{Bounds, MacroChanger, RackSlot, Spindle};
use crate::program::ProgramOp;
use crate::toolpath::Toolpath;

/// Two operations: a circle cut with tool 1 and a hole with tool 2 under
/// flood coolant.
pub(super) fn program() -> Program {
    let mut p = Program::new("Bracket", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Contour 1".into(),
        tool: Tool::flat_end_mill(1, 6.0),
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
                Move::Arc {
                    to: [-10.0, 0.0, -2.0],
                    center: [0.0, 0.0],
                    ccw: true,
                    feed: 1000.0,
                },
                Move::Arc {
                    to: [10.0, 0.0, -2.0],
                    center: [0.0, 0.0],
                    ccw: true,
                    feed: 1000.0,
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
    p.operations.push(ProgramOp {
        copy: None,
        name: "Drill".into(),
        tool: Tool::flat_end_mill(2, 3.0),
        spindle_rpm: 10000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Flood,
        toolpath: Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [5.0, 5.0, 15.0],
                },
                Move::Rapid {
                    to: [5.0, 5.0, 2.0],
                },
                Move::Line {
                    to: [5.0, 5.0, -5.0],
                    feed: 200.0,
                },
                Move::Rapid {
                    to: [5.0, 5.0, 15.0],
                },
            ],
            ..Toolpath::default()
        },
        notes: String::new(),
    });
    p
}

/// The moves of the first operation as every dialect writes them.
const CIRCLE: &str = "\
G0 X10 Y0
G0 Z5
G1 Z-2 F300
G3 X-10 Y0 I-10 J0 F1000
G3 X10 Y0 I10 J0
G1 X20
G0 Z15";

/// The moves of the second operation.
const HOLE: &str = "\
G0 X5 Y5
G0 Z2
G1 Z-5 F200
G0 Z15";

/// The notice every program starts with (mitcad#1013), in parentheses.
const NOTICE: &str = "\
(WARNING: MitCad CAM is highly experimental.)
(Treat this machine code with caution. Check every toolpath)
(in a simulator, then run it first without stock, at a low)
(feed, with a hand on the emergency stop, before cutting.)";

/// The notice after semicolons.
const NOTICE_SEMICOLON: &str = "\
; WARNING: MitCad CAM is highly experimental.
; Treat this machine code with caution. Check every toolpath
; in a simulator, then run it first without stock, at a low
; feed, with a hand on the emergency stop, before cutting.";

fn run(id: &str) -> String {
    let d = dialect(id).expect("a dialect");
    post(
        &program_for(id),
        d.as_ref(),
        &PostSettings::default(),
        machine_for(id).as_ref(),
    )
    .unwrap()
}

/// The machine the shared program needs on a dialect: the controller's own
/// changer where the program cannot stop for the second tool (RichAuto
/// DSP, mitcad#6457), none on the others.
fn machine_for(id: &str) -> Option<Machine> {
    (id == "richauto_dsp").then(|| Machine {
        controller: id.into(),
        spindle: Spindle {
            spin_up_seconds: 0.0,
            ..machine(ToolChanger::Controller).spindle
        },
        park: None,
        ..machine(ToolChanger::Controller)
    })
}

/// The shared program for a dialect: air blast instead of flood coolant
/// on the machines that have only air (the Carvera and the Carvera Air).
fn program_for(id: &str) -> Program {
    let mut p = program();
    if id.starts_with("carvera") {
        p.operations[1].coolant = Coolant::Air;
    }
    p
}

#[test]
fn every_dialect_is_listed_once_by_its_id() {
    let ids: Vec<&str> = dialects().iter().map(|d| d.id()).collect();
    assert_eq!(
        ids,
        vec![
            "grbl",
            "grblhal",
            "reprapfirmware",
            "millenniumos",
            "mach3",
            "mach4",
            "linuxcnc",
            "carvera",
            "carvera_air",
            "estlcam",
            "haas_pre_ngc",
            "masso",
            "richauto_dsp"
        ]
    );
    assert!(dialect("fanuc").is_none());
}

#[test]
fn grbl_stops_for_a_manual_change_after_the_first_tool() {
    let expected = format!(
        "\
{NOTICE}
(Bracket)
(T1 6 mm flat end mill, D6 mm)
(T2 3 mm flat end mill, D3 mm)
G90 G94 G17
G21
G54
G0 Z15
(Contour 1)
(Tool 1: 6 mm flat end mill)
G0 Z15
S18000 M3
{CIRCLE}
(Drill)
M5
(Change to tool 2: 3 mm flat end mill, then set its Z zero)
M0
G0 Z15
S10000 M3
M8
{HOLE}
M5
M9
M30
"
    );
    assert_eq!(run("grbl"), expected);
}

#[test]
fn grblhal_changes_tools_with_m6() {
    let expected = format!(
        "\
{NOTICE}
(Bracket)
(T1 6 mm flat end mill, D6 mm)
(T2 3 mm flat end mill, D3 mm)
G90 G94 G17
G21
G54
G0 Z15
(Contour 1)
T1 M6
G0 Z15
S18000 M3
{CIRCLE}
(Drill)
M5
T2 M6
G0 Z15
S10000 M3
M8
{HOLE}
M5
M9
M30
"
    );
    assert_eq!(run("grblhal"), expected);
}

#[test]
fn reprapfirmware_selects_tools_and_asks_for_manual_changes() {
    let expected = format!(
        "\
{NOTICE_SEMICOLON}
; Bracket
; T1 6 mm flat end mill, D6 mm
; T2 3 mm flat end mill, D3 mm
G90
G21
G17
G54
G0 Z15
; Contour 1
T1
G0 Z15
M3 S18000
{CIRCLE}
; Drill
M5
M291 P\"Change to tool 2: 3 mm flat end mill\" R\"Tool change\" S2
T2
G0 Z15
M3 S10000
M8
{HOLE}
M5
M9
M0
"
    );
    assert_eq!(run("reprapfirmware"), expected);
}

#[test]
fn millenniumos_defines_its_tools_and_waits_for_the_spindle() {
    let expected = format!(
        "\
{NOTICE_SEMICOLON}
; Bracket
; T1 6 mm flat end mill, D6 mm
; T2 3 mm flat end mill, D3 mm
G90 G21 G94
M4000 P1 R3 S\"6 mm flat end mill\"
M4000 P2 R1.5 S\"3 mm flat end mill\"
G28
G54
G0 Z15
; Contour 1
T1
G0 Z15
M3.9 S18000
{CIRCLE}
; Drill
M5.9
T2
G0 Z15
M3.9 S10000
M8
{HOLE}
M5.9
M9
G27
M0
"
    );
    assert_eq!(run("millenniumos"), expected);
}

/// Up in machine coordinates before every tool change and at the end;
/// after a change across first, then down (2026-12-13).
fn mach_like(header: &str, footer: &str) -> String {
    format!(
        "\
{header}
G53 G0 Z0
(Contour 1)
T1 M6
G43 H1
S18000 M3
{CIRCLE}
(Drill)
M5
G53 G0 Z0
T2 M6
G43 H2
S10000 M3
M8
G0 X5 Y5
G0 Z15
G0 Z2
G1 Z-5 F200
G0 Z15
M5
M9
G53 G0 Z0
{footer}
"
    )
}

#[test]
fn mach3_and_mach4_change_tools_with_m6_and_the_length_offset() {
    let header = format!(
        "\
{NOTICE}
(Bracket)
(T1 6 mm flat end mill, D6 mm)
(T2 3 mm flat end mill, D3 mm)
G90 G94 G91.1 G40 G49 G17
G21
G54"
    );
    assert_eq!(run("mach3"), mach_like(&header, "M30"));
    assert_eq!(run("mach4"), mach_like(&header, "M30"));
    assert_eq!(dialect("mach3").unwrap().extension(), "tap");
}

#[test]
fn linuxcnc_is_between_percent_signs_and_blends_paths() {
    let header = format!(
        "\
%
{NOTICE}
(Bracket)
(T1 6 mm flat end mill, D6 mm)
(T2 3 mm flat end mill, D3 mm)
G17 G90 G94 G40 G80
G21
G64 P0.01
G54"
    );
    // Up in machine coordinates, which no tool length offset changes.
    assert_eq!(run("linuxcnc"), mach_like(&header, "M2\n%"));
    assert_eq!(dialect("linuxcnc").unwrap().extension(), "ngc");
}

/// The shared program on a Carvera machine, with `announce` before each
/// tool change.
fn carvera_like(announce: [&str; 2]) -> String {
    let [first, second] = announce;
    format!(
        "\
{NOTICE}
(Bracket)
(T1 6 mm flat end mill, D6 mm)
(T2 3 mm flat end mill, D3 mm)
G90 G94
G17
G21
G54
G0 Z15
(Contour 1)
{first}M6 T1
G0 Z15
M3 S18000
{CIRCLE}
(Drill)
M5
{second}M6 T2
G0 Z15
M3 S10000
M7
{HOLE}
M5
M9
G28
M30
"
    )
}

#[test]
fn carvera_changes_tools_with_m6_and_ends_at_the_clearance_position() {
    assert_eq!(run("carvera"), carvera_like(["", ""]));
    assert_eq!(dialect("carvera").unwrap().extension(), "cnc");
}

#[test]
fn carvera_air_announces_each_manual_change_before_m6() {
    assert_eq!(
        run("carvera_air"),
        carvera_like([
            "(Change to tool 1: 6 mm flat end mill)\n",
            "(Change to tool 2: 3 mm flat end mill)\n",
        ])
    );
    assert_eq!(dialect("carvera_air").unwrap().extension(), "cnc");
}

#[test]
fn carvera_refuses_what_the_machines_have_no_command_for() {
    let settings = PostSettings::default();
    for d in [&Carvera as &dyn PostProcessor, &CarveraAir] {
        // Flood and mist coolant: the machines have air blast only.
        for c in [Coolant::Flood, Coolant::Mist] {
            let mut p = program();
            p.operations[1].coolant = c;
            assert_eq!(
                post(&p, d, &settings, None).unwrap_err().message,
                format!("{} has no flood or mist coolant; use air blast.", d.label())
            );
        }
        // A counter-clockwise spindle: not wired.
        let mut p = program_for(d.id());
        p.operations[0].spindle = SpindleDirection::Ccw;
        assert_eq!(
            post(&p, d, &settings, None).unwrap_err().message,
            format!(
                "{} has no command for a counter-clockwise spindle.",
                d.label()
            )
        );
        // Tool 0 is the probe.
        let mut p = program_for(d.id());
        p.operations[0].tool.number = 0;
        assert_eq!(
            post(&p, d, &settings, None).unwrap_err().message,
            format!(
                "{} uses tool 0 for its probe; give 6 mm flat end mill another number.",
                d.label()
            )
        );
    }
    // The Carvera's changer holds six tools; the Air's are changed by hand.
    let mut p = program_for("carvera");
    p.operations[1].tool.number = 7;
    assert_eq!(
        post(&p, &Carvera, &settings, None).unwrap_err().message,
        "Makera Carvera's tool changer holds tools 1 to 6; give 3 mm flat end mill a number from 1 to 6."
    );
    let air = post(&p, &CarveraAir, &settings, None).unwrap();
    assert!(
        air.contains("\n(Change to tool 7: 3 mm flat end mill)\nM6 T7\n"),
        "{air}"
    );
}

#[test]
fn carvera_measures_the_tool_itself_and_parks_at_its_clearance_position() {
    // M6 measures the tool and sets its length offset: none is written,
    // even when asked for; the park position gives way to G28.
    let settings = PostSettings {
        tool_length_offset: Some(true),
        ..PostSettings::default()
    };
    let g = post(
        &program_for("carvera"),
        &Carvera,
        &settings,
        Some(&machine(ToolChanger::Controller)),
    )
    .unwrap();
    assert!(!g.contains("G43") && !g.contains("G53"), "{g}");
    // The spin-up dwell is G4 P in seconds.
    assert!(g.contains("\nM6 T1\nG0 Z15\nM3 S18000\nG4 P2.5\n"), "{g}");
    assert!(g.ends_with("\nM9\nG28\nM30\n"), "{g}");
    // A tool a program-driven changer has no slot for: M600 waits for the
    // operator.
    let changer = ToolChanger::Macro(MacroChanger {
        slots: vec![RackSlot {
            tool: 1,
            position: [20.0, 780.0, -90.0],
        }],
        safe_z: -5.0,
        unload: vec![],
        load: vec!["G53 G0 X{x} Y{y}".into()],
    });
    let g = post(
        &program_for("carvera"),
        &Carvera,
        &PostSettings::default(),
        Some(&machine(changer)),
    )
    .unwrap();
    assert!(
        g.contains("\n(Drill)\nM5\n(Change to tool 2: 3 mm flat end mill)\nM600\nG0 Z15\n"),
        "{g}"
    );
}

#[test]
fn inches_convert_lengths_and_feeds_but_not_speeds() {
    let settings = PostSettings {
        units: Units::Inches,
        ..PostSettings::default()
    };
    let g = post(&program(), &GrblHal, &settings, None).unwrap();
    assert!(g.contains("\nG20\n"));
    assert!(g.contains("\nG0 Z0.5906\n"));
    assert!(g.contains("\nG0 X0.3937 Y0\n"));
    assert!(g.contains("\nG1 Z-0.0787 F11.81\n"));
    assert!(g.contains("\nG3 X-0.3937 Y0 I-0.3937 J0 F39.37\n"));
    assert!(g.contains("\nS18000 M3\n"));
}

#[test]
fn arcs_become_lines_within_the_tolerance_when_turned_off() {
    let settings = PostSettings {
        arcs: false,
        arc_tolerance: 0.05,
        ..PostSettings::default()
    };
    let g = post(&program(), &LinuxCnc, &settings, None).unwrap();
    assert!(
        !g.lines()
            .any(|l| l.starts_with("G2 ") || l.starts_with("G3 "))
    );
    let lines = g.lines().filter(|l| l.starts_with("G1 X")).count();
    // A 10 mm radius half circle at 0.05 mm is 16 chords of 0.2 radians.
    assert_eq!(lines, 2 * 16 + 1);
    assert!(g.contains("G64 P0.05"));
}

#[test]
fn a_long_tool_only_moves_in_machine_coordinates_before_the_first_length_offset() {
    let mut job = program();
    job.operations[0].tool.length = 100.0;
    for id in ["linuxcnc", "mach3", "mach4"] {
        let postprocessor = dialect(id).unwrap();
        let g = post(&job, postprocessor.as_ref(), &PostSettings::default(), None).unwrap();
        let (start, _) = g.split_once("G43 H1").expect("first tool length offset");
        let moves: Vec<_> = start
            .lines()
            .filter(|line| !line.starts_with('('))
            .filter(|line| {
                line.split_whitespace()
                    .any(|word| word.starts_with(['X', 'Y', 'Z']))
            })
            .collect();
        assert_eq!(moves, ["G53 G0 Z0"], "{id}: {g}");
    }
}

#[test]
fn linuxcnc_never_moves_z_in_the_work_offset_before_the_first_tool_offset() {
    for units in [Units::Millimetres, Units::Inches] {
        for tool_length_offset in [None, Some(true), Some(false)] {
            let settings = PostSettings {
                units,
                tool_length_offset,
                ..PostSettings::default()
            };
            let g = post(&program(), &LinuxCnc, &settings, None).unwrap();
            let before: Vec<&str> = g.lines().take_while(|l| !l.ends_with("M6")).collect();
            let moves: Vec<&&str> = before.iter().filter(|l| l.contains("G0")).collect();
            assert_eq!(moves, [&"G53 G0 Z0"], "{g}");
            // Written without offsets: the one left over is cancelled, once
            // the spindle is up and before the change.
            let cancels = tool_length_offset == Some(false);
            assert_eq!(before.last() == Some(&"G49"), cancels, "{g}");
            assert_eq!(g.matches("G49").count(), usize::from(cancels), "{g}");
        }
    }
}

#[test]
fn mach_never_moves_z_in_the_work_offset_before_the_first_tool_offset() {
    for id in ["mach3", "mach4"] {
        let g = run(id);
        let start: Vec<&str> = g.lines().take_while(|l| !l.starts_with("G43")).collect();
        let moves: Vec<&&str> = start.iter().filter(|l| l.contains("G0")).collect();
        assert_eq!(moves, [&"G53 G0 Z0"], "{g}");
    }
}

#[test]
fn line_numbers_skip_the_tape_marks_and_comments_can_be_left_out() {
    let settings = PostSettings {
        line_numbers: true,
        comments: false,
        ..PostSettings::default()
    };
    let g = post(&program(), &LinuxCnc, &settings, None).unwrap();
    let lines: Vec<&str> = g.lines().collect();
    assert_eq!(lines[0], "%");
    // The notice stays, unnumbered; every other comment is left out.
    let notice: Vec<&str> = NOTICE.lines().collect();
    assert_eq!(lines[1..=notice.len()], notice[..]);
    assert_eq!(lines[notice.len() + 1], "N10 G17 G90 G94 G40 G80");
    assert_eq!(*lines.last().unwrap(), "%");
    assert_eq!(g.matches('(').count(), notice.len());
}

#[test]
fn every_program_starts_with_the_notice_that_cam_is_experimental() {
    for d in dialects() {
        for comments in [true, false] {
            let settings = PostSettings {
                comments,
                line_numbers: true,
                ..PostSettings::default()
            };
            let m = machine_for(d.id());
            let g = post(&program_for(d.id()), d.as_ref(), &settings, m.as_ref()).unwrap();
            let body = g.strip_prefix("%\n").unwrap_or(&g);
            // The classic Haas control's program number after the tape mark.
            let body = body.strip_prefix("O1000\n").unwrap_or(body);
            let notice = match d.comment_style() {
                CommentStyle::Parentheses => NOTICE,
                CommentStyle::Semicolon => NOTICE_SEMICOLON,
            };
            assert!(
                body.starts_with(&format!("{notice}\n")),
                "{} comments {comments}: {g}",
                d.id()
            );
        }
    }
    // Nothing in it a controller acts on, nothing a cleaning changes, no
    // line LinuxCNC reads as a command.
    let out = Output::new(&PostSettings::default(), CommentStyle::Parentheses);
    for line in EXPERIMENTAL_NOTICE {
        assert!(
            !line.contains(['?', '~', '!', '(', ')', ';', '%']),
            "{line}"
        );
        assert_eq!(out.clean(line), *line);
        let upper = line.to_ascii_uppercase();
        for word in ["MSG", "DEBUG", "PRINT", "LOG", "PROBE"] {
            assert!(!upper.starts_with(word), "{line}");
        }
    }
}

#[test]
fn comments_lose_what_the_controller_cannot_read() {
    let mut p = program();
    p.operations[0].name = "Pocket (rough) \u{2013} \u{e4}".into();
    let g = post(&p, &Mach3, &PostSettings::default(), None).unwrap();
    assert!(g.contains("\n(Pocket [rough] ? ?)\n"));
    let r = post(&p, &RepRapFirmware, &PostSettings::default(), None).unwrap();
    assert!(r.contains("\n; Pocket (rough) ? ?\n"));
}

fn machine(changer: ToolChanger) -> Machine {
    Machine {
        name: "Router".into(),
        controller: "grbl".into(),
        travel: Bounds {
            min: [0.0, 0.0, -150.0],
            max: [800.0, 800.0, 0.0],
        },
        spindle: Spindle {
            min_rpm: 8000.0,
            max_rpm: 24000.0,
            spin_up_seconds: 2.5,
            nose_diameter: 40.0,
            nose_length: 60.0,
            power_kw: None,
        },
        max_feed: 5000.0,
        rapid_feed: 8000.0,
        rigidity: None,
        zones: vec![],
        tool_changer: changer,
        park: Some([5.0, 790.0, -2.0]),
        table: None,
        lathe: None,
        tool_change_z: None,
        acceleration: None,
        corner_tolerance: None,
    }
}

#[test]
fn a_macro_changer_puts_the_tool_away_and_takes_the_next_from_the_rack() {
    let changer = ToolChanger::Macro(MacroChanger {
        slots: vec![
            RackSlot {
                tool: 1,
                position: [20.0, 780.0, -90.0],
            },
            RackSlot {
                tool: 2,
                position: [60.0, 780.0, -90.5],
            },
        ],
        safe_z: -5.0,
        unload: vec![
            "G53 G0 Z{safe_z}".into(),
            "G53 G0 X{x} Y{y}".into(),
            "G53 G1 Z{z} F500".into(),
            "M64 P0 (release T{tool})".into(),
            "G53 G0 Z{safe_z}".into(),
        ],
        load: vec![
            "G53 G0 X{x} Y{y}".into(),
            "G53 G1 Z{z} F500".into(),
            "M65 P0 (clamp {name})".into(),
            "G53 G0 Z{safe_z}".into(),
        ],
    });
    let g = post(
        &program(),
        &Grbl,
        &PostSettings::default(),
        Some(&machine(changer)),
    )
    .unwrap();
    let expected_change = "\
(Drill)
M5
G53 G0 Z-5
G53 G0 X20 Y780
G53 G1 Z-90 F500
M64 P0 (release T1)
G53 G0 Z-5
G53 G0 X60 Y780
G53 G1 Z-90.5 F500
M65 P0 (clamp 3 mm flat end mill)
G53 G0 Z-5
G0 Z15
S10000 M3
G4 P2.5
M8
";
    assert!(g.contains(expected_change), "{g}");
    // The first tool is only taken, nothing is put away.
    assert!(g.contains("(Contour 1)\nG53 G0 X20 Y780\n"));
    // The end parks the spindle in machine coordinates.
    assert!(g.ends_with("M9\nG53 G0 Z-2\nG53 G0 X5 Y790\nM30\n"), "{g}");
}

#[test]
fn a_tool_without_a_rack_slot_is_changed_by_hand() {
    let changer = ToolChanger::Macro(MacroChanger {
        slots: vec![RackSlot {
            tool: 1,
            position: [20.0, 780.0, -90.0],
        }],
        safe_z: -5.0,
        unload: vec!["G53 G0 X{x} Y{y}".into()],
        load: vec!["G53 G0 X{x} Y{y}".into()],
    });
    let g = post(
        &program(),
        &LinuxCnc,
        &PostSettings::default(),
        Some(&machine(changer)),
    )
    .unwrap();
    assert!(
        g.contains(
            "(Drill)\nM5\nG53 G0 Z0\nG53 G0 X20 Y780\n(Change to tool 2: 3 mm flat end mill)\nM0\nG43 H2\n"
        ),
        "{g}"
    );
}

#[test]
fn an_unknown_name_in_the_changer_lines_is_refused() {
    let changer = ToolChanger::Macro(MacroChanger {
        slots: vec![RackSlot {
            tool: 1,
            position: [20.0, 780.0, -90.0],
        }],
        safe_z: -5.0,
        unload: vec![],
        load: vec!["G53 G0 X{slot_x}".into()],
    });
    let e = post(
        &program(),
        &Grbl,
        &PostSettings::default(),
        Some(&machine(changer)),
    )
    .unwrap_err();
    assert!(e.message.contains("does not know"));
}

#[test]
fn a_controller_changer_on_grbl_writes_m6_for_the_sender() {
    let g = post(
        &program(),
        &Grbl,
        &PostSettings::default(),
        Some(&machine(ToolChanger::Controller)),
    )
    .unwrap();
    assert!(g.contains("(Contour 1)\nT1 M6\n"));
    assert!(!g.contains("M0"));
    let forced = PostSettings {
        tool_length_offset: Some(true),
        ..PostSettings::default()
    };
    let g = post(&program(), &Grbl, &forced, None).unwrap();
    assert!(g.contains("(Tool 1: 6 mm flat end mill)\nG43.1 Z23\n"));
}

#[test]
fn air_blast_and_a_backwards_spindle_are_refused_where_there_is_no_command() {
    let mut p = program();
    p.operations[1].coolant = Coolant::Air;
    assert_eq!(
        post(&p, &Grbl, &PostSettings::default(), None)
            .unwrap_err()
            .message,
        "grbl has no command for air blast."
    );
    assert!(
        post(&p, &MillenniumOs, &PostSettings::default(), None)
            .unwrap()
            .contains("\nM7.1\n")
    );
    let mut q = program();
    q.operations[0].spindle = SpindleDirection::Ccw;
    assert!(
        post(&q, &Mach4, &PostSettings::default(), None)
            .unwrap()
            .contains("\nS18000 M4\n")
    );
    assert!(post(&q, &MillenniumOs, &PostSettings::default(), None).is_err());
}

#[test]
fn reprapfirmware_dwells_in_seconds_with_s() {
    let g = post(
        &program(),
        &RepRapFirmware,
        &PostSettings::default(),
        Some(&machine(ToolChanger::Controller)),
    )
    .unwrap();
    assert!(g.contains("\nM3 S18000\nG4 S2.5\n"));
    let m = post(
        &program(),
        &MillenniumOs,
        &PostSettings::default(),
        Some(&machine(ToolChanger::Controller)),
    )
    .unwrap();
    assert!(!m.contains("G4"), "M3.9 waits for the spindle itself");
    assert!(!m.contains("G53"), "MillenniumOS parks with G27");
}

#[test]
fn an_invalid_program_is_refused_in_words() {
    let mut p = program();
    p.operations[1].tool.number = 1;
    let e = post(&p, &Grbl, &PostSettings::default(), None).unwrap_err();
    assert_eq!(
        e.message,
        "Tool 1 is a different tool in Drill than before; give it its own number."
    );
    let mut q = program();
    q.operations[0].toolpath.moves.remove(0);
    assert!(post(&q, &Grbl, &PostSettings::default(), None).is_err());
}

#[test]
fn numbers_have_no_trailing_zeros_and_no_negative_zero() {
    assert_eq!(number(1.5, 3), "1.5");
    assert_eq!(number(2.0, 3), "2");
    assert_eq!(number(-0.0001, 3), "0");
    assert_eq!(number(-1.23456, 4), "-1.2346");
    assert_eq!(number(18000.4, 0), "18000");
}

/// The golden files of a dialect: the shared program in inches, and peck
/// drilling with canned cycles asked for.
fn golden(id: &str) -> (&'static str, &'static str) {
    match id {
        "grbl" => (
            include_str!("golden/grbl-inch.nc"),
            include_str!("golden/grbl-peck.nc"),
        ),
        "grblhal" => (
            include_str!("golden/grblhal-inch.nc"),
            include_str!("golden/grblhal-peck.nc"),
        ),
        "reprapfirmware" => (
            include_str!("golden/reprapfirmware-inch.gcode"),
            include_str!("golden/reprapfirmware-peck.gcode"),
        ),
        "millenniumos" => (
            include_str!("golden/millenniumos-inch.gcode"),
            include_str!("golden/millenniumos-peck.gcode"),
        ),
        "mach3" => (
            include_str!("golden/mach3-inch.tap"),
            include_str!("golden/mach3-peck.tap"),
        ),
        "mach4" => (
            include_str!("golden/mach4-inch.tap"),
            include_str!("golden/mach4-peck.tap"),
        ),
        "linuxcnc" => (
            include_str!("golden/linuxcnc-inch.ngc"),
            include_str!("golden/linuxcnc-peck.ngc"),
        ),
        "carvera" => (
            include_str!("golden/carvera-inch.cnc"),
            include_str!("golden/carvera-peck.cnc"),
        ),
        "carvera_air" => (
            include_str!("golden/carvera_air-inch.cnc"),
            include_str!("golden/carvera_air-peck.cnc"),
        ),
        "estlcam" => (
            include_str!("golden/estlcam-inch.nc"),
            include_str!("golden/estlcam-peck.nc"),
        ),
        "haas_pre_ngc" => (
            include_str!("golden/haas_pre_ngc-inch.nc"),
            include_str!("golden/haas_pre_ngc-peck.nc"),
        ),
        "masso" => (
            include_str!("golden/masso-inch.nc"),
            include_str!("golden/masso-peck.nc"),
        ),
        // In millimeters: RichAuto DSP takes no inches (mitcad#6457).
        "richauto_dsp" => (
            include_str!("golden/richauto_dsp-mm.cnc"),
            include_str!("golden/richauto_dsp-peck.cnc"),
        ),
        _ => panic!("no golden files for {id}"),
    }
}

fn inches() -> PostSettings {
    PostSettings {
        units: Units::Inches,
        ..PostSettings::default()
    }
}

#[test]
fn every_dialect_writes_inches_with_every_length_and_feed_converted() {
    for d in dialects() {
        if !d.takes_inches() {
            // Refused in words; the golden program is in millimeters.
            let e = post(&program_for(d.id()), d.as_ref(), &inches(), None).unwrap_err();
            assert_eq!(
                e.message,
                format!(
                    "{} takes programs in millimeters only: choose Millimeters as the program's \
                     units.",
                    d.label()
                )
            );
            assert_eq!(run(d.id()), golden(d.id()).0, "{}", d.id());
            continue;
        }
        let g = post(&program_for(d.id()), d.as_ref(), &inches(), None).unwrap();
        assert_eq!(g, golden(d.id()).0, "{}", d.id());
    }
}

fn drill_tool() -> Tool {
    Tool {
        number: 3,
        name: "5 mm drill".into(),
        shape: crate::tool::ToolShape::Drill { point_angle: 118.0 },
        diameter: 5.0,
        flute_length: 30.0,
        length: 40.0,
        flutes: 2,
        cutting: None,
    }
}

/// Two holes 9 mm deep, in pecks of 3 mm (or in one go, or breaking the
/// chips), between a 10 mm clearance and a 2 mm retract height.
fn holes(peck: bool, chip_break: bool) -> Program {
    let op = crate::ops::DrillOp {
        dwell: 0.0,
        min_peck: 0.0,
        peck_reduction: 0.0,
        points: vec![[30.0, 10.0], [10.0, 10.0]],
        depths: crate::ops::Depths {
            top: 0.0,
            bottom: -9.0,
            step_down: 3.0,
        },
        heights: crate::ops::Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        peck,
        chip_break,
        canned_cycle: true,
        cutting: crate::tool::Cutting {
            spindle_rpm: 3000.0,
            feed: 200.0,
            plunge_feed: 150.0,
            ramp_feed: None,
        },
        order: Default::default(),
        tap: None,
        bore: None,
    };
    let mut p = Program::new("Holes", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Drill".into(),
        tool: drill_tool(),
        spindle_rpm: 3000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: crate::ops::drill(&op, &drill_tool()).unwrap(),
        notes: String::new(),
    });
    p
}

fn cycles() -> PostSettings {
    PostSettings {
        canned_cycles: true,
        ..PostSettings::default()
    }
}

#[test]
fn every_dialect_writes_peck_drilling_as_its_canned_cycle_or_as_moves() {
    for d in dialects() {
        let g = post(&holes(true, false), d.as_ref(), &cycles(), None).unwrap();
        assert_eq!(g, golden(d.id()).1, "{}", d.id());
    }
}

#[test]
fn canned_cycles_are_written_only_when_asked() {
    // Without the setting every controller gets the moves.
    let moves = post(
        &holes(true, false),
        &GrblHal,
        &PostSettings::default(),
        None,
    )
    .unwrap();
    assert_eq!(
        moves.replace("T3 M6", "(Tool 3: 5 mm drill)"),
        golden("grbl").1
    );
    // Drilling in one go and breaking chips.
    let g81 = post(&holes(false, false), &LinuxCnc, &cycles(), None).unwrap();
    assert!(
        g81.contains("\nG98 G81 X10 Y10 Z-9 R2 F150\nX30 Y10\nG80\nM5\n"),
        "{g81}"
    );
    let g73 = post(&holes(true, true), &Mach3, &cycles(), None).unwrap();
    assert!(
        g73.contains("\nG98 G73 X10 Y10 Z-9 R2 Q3 F150\nX30 Y10\nG80\n"),
        "{g73}"
    );
    // In inches.
    let settings = PostSettings {
        units: Units::Inches,
        ..cycles()
    };
    let g = post(&holes(true, false), &LinuxCnc, &settings, None).unwrap();
    assert!(
        g.contains(
            "\nG98 G83 X0.3937 Y0.3937 Z-0.3543 R0.0787 Q0.1181 F5.91\nX1.1811 Y0.3937\nG80\n"
        ),
        "{g}"
    );
    // Moves that are not what the cycle says are written out.
    let mut p = holes(true, false);
    p.operations[0].toolpath.cycles[0].retract = 3.0;
    let g = post(&p, &LinuxCnc, &cycles(), None).unwrap();
    assert!(!g.contains("G83") && g.contains("\nG1 Z-9\n"));
}

#[test]
fn millenniumos_probes_the_work_zero_when_asked_and_the_others_refuse() {
    let settings = PostSettings {
        probe_work_zero: true,
        ..PostSettings::default()
    };
    let mut p = program();
    p.work_offset = 2;
    let g = post(&p, &MillenniumOs, &settings, None).unwrap();
    assert!(
        g.contains("\nG28\n; Probe the work zero\nG6600 W2\nG55\n"),
        "{g}"
    );
    assert!(
        !post(&p, &MillenniumOs, &PostSettings::default(), None)
            .unwrap()
            .contains("G6600")
    );
    for d in dialects().iter().filter(|d| d.id() != "millenniumos") {
        let e = post(&p, d.as_ref(), &settings, None).unwrap_err();
        assert_eq!(
            e.message,
            format!("{} has no command for probing the work zero.", d.label())
        );
    }
}

#[test]
fn settings_without_the_new_fields_still_read() {
    let s: PostSettings = serde_json::from_str("{\"units\":\"inches\"}").unwrap();
    assert!(!s.canned_cycles && !s.probe_work_zero && s.units == Units::Inches);
}

#[test]
fn grbl_comments_and_names_keep_out_the_characters_grbl_acts_on_at_once() {
    // grbl and grblHAL take `?`, `~` and `!` out of the stream wherever
    // they are, a comment too (a status report, a cycle start, a feed
    // hold); found by running the output through grbl
    // (tests/sim/controller_sim.rs).
    let mut p = program();
    p.name = "Bracket! rev ~2?".into();
    p.operations[0].name = "Contour \u{f8}6 (outside)".into();
    for id in ["grbl", "grblhal"] {
        let g = post(
            &p,
            dialect(id).unwrap().as_ref(),
            &PostSettings::default(),
            None,
        )
        .unwrap();
        assert!(
            g.contains(&format!("{NOTICE}\n(Bracket_ rev _2_)\n")),
            "{g}"
        );
        assert!(g.contains("\n(Contour _6 [outside])\n"), "{g}");
        assert!(!g.contains(['?', '~', '!']), "{g}");
    }
    // Other controllers keep them.
    let m = post(&p, &Mach3, &PostSettings::default(), None).unwrap();
    assert!(
        m.contains(&format!("{NOTICE}\n(Bracket! rev ~2?)\n")),
        "{m}"
    );
    assert!(m.contains("\n(Contour ?6 [outside])\n"), "{m}");
    // A name a changer's line takes in is cleaned the same way.
    let changer = ToolChanger::Macro(MacroChanger {
        slots: vec![RackSlot {
            tool: 2,
            position: [60.0, 780.0, -90.0],
        }],
        safe_z: -5.0,
        unload: vec![],
        load: vec!["(clamp {name})".into()],
    });
    let mut q = program();
    q.operations[1].tool.name = "3 mm (new)!".into();
    let g = post(&q, &Grbl, &PostSettings::default(), Some(&machine(changer))).unwrap();
    assert!(g.contains("\n(clamp 3 mm [new]_)\n"), "{g}");
}

#[test]
fn grbl_refuses_mist_coolant_which_its_standard_build_lacks() {
    let mut p = program();
    p.operations[1].coolant = Coolant::Mist;
    assert_eq!(
        post(&p, &Grbl, &PostSettings::default(), None)
            .unwrap_err()
            .message,
        "grbl has no command for mist coolant in its standard build; use flood coolant."
    );
    assert!(
        post(&p, &GrblHal, &PostSettings::default(), None)
            .unwrap()
            .contains("\nM7\n")
    );
}

/// A cut round a circle whose first arc ends a hair from its start (under
/// the last digit in both units), the second a little farther (under an
/// inch's last digit only), then a helix turn that is meant.
fn short_arcs() -> Program {
    let arc = |to: P3| Move::Arc {
        to,
        center: [0.0, 0.0],
        ccw: true,
        feed: 1000.0,
    };
    let mut p = Program::new("Short arcs", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Contour 1".into(),
        tool: Tool::flat_end_mill(1, 6.0),
        spindle_rpm: 18000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [10.0, 0.0, 5.0],
                },
                Move::Line {
                    to: [10.0, 0.0, -1.0],
                    feed: 300.0,
                },
                arc([10.0, 0.0003, -1.0]),
                arc([10.0, 0.001, -1.0]),
                arc([10.0, 0.001, -2.0]),
                Move::Line {
                    to: [20.0, 0.001, -2.0],
                    feed: 1000.0,
                },
                Move::Rapid {
                    to: [20.0, 0.001, 15.0],
                },
            ],
            ..Toolpath::default()
        },
        notes: String::new(),
    });
    p
}

/// The G2 and G3 lines whose X and Y are where the tool already is: a
/// whole turn to the controller.
fn arcs_in_place(g: &str) -> Vec<String> {
    let mut at = [String::new(), String::new()];
    let mut found = Vec::new();
    for l in g.lines() {
        let words: Vec<&str> = l.split_whitespace().collect();
        let Some(&code) = words.first() else {
            continue;
        };
        if !matches!(code, "G0" | "G1" | "G2" | "G3") {
            continue;
        }
        let word = |axis: char| {
            words
                .iter()
                .find_map(|w| w.strip_prefix(axis))
                .map(str::to_string)
        };
        let (x, y) = (word('X'), word('Y'));
        if matches!(code, "G2" | "G3")
            && x.as_deref() == Some(at[0].as_str())
            && y.as_deref() == Some(at[1].as_str())
        {
            found.push(l.to_string());
        }
        if let Some(x) = x {
            at[0] = x;
        }
        if let Some(y) = y {
            at[1] = y;
        }
    }
    found
}

#[test]
fn an_arc_whose_end_rounds_to_its_start_is_no_whole_turn() {
    for units in [Units::Millimetres, Units::Inches] {
        let settings = PostSettings {
            units,
            ..PostSettings::default()
        };
        for d in dialects() {
            if units == Units::Inches && !d.takes_inches() {
                continue;
            }
            let g = post(&short_arcs(), d.as_ref(), &settings, None).unwrap();
            if !d.supports_arcs() {
                assert!(arcs_in_place(&g).is_empty(), "{} {units:?}", d.id());
                continue;
            }
            let whole = arcs_in_place(&g);
            if !d.full_circles() {
                // The helix turn is two half turns.
                assert!(whole.is_empty(), "{} {units:?}: {whole:?}\n{g}", d.id());
                continue;
            }
            // Only the helix turn ends where it starts, and it goes down.
            assert_eq!(whole.len(), 1, "{} {units:?}: {whole:?}\n{g}", d.id());
            assert!(whole[0].contains(" Z"), "{} {units:?}: {whole:?}", d.id());
        }
    }
    let mm = post(&short_arcs(), &LinuxCnc, &PostSettings::default(), None).unwrap();
    assert!(mm.contains("\nG3 X10 Y0.001 I-10 J0 F1000\n"), "{mm}");
    assert!(mm.contains("\nG3 X10 Y0.001 Z-2 I-10 J-0.001\n"), "{mm}");
    let inch = post(&short_arcs(), &LinuxCnc, &inches(), None).unwrap();
    assert_eq!(
        inch.lines()
            .filter(|l| l.starts_with("G2 ") || l.starts_with("G3 "))
            .collect::<Vec<_>>(),
        vec!["G3 X0.3937 Y0 Z-0.0787 I-0.3937 J0 F39.37"],
        "{inch}"
    );
}

#[test]
fn estlcam_writes_only_the_codes_its_controller_reads() {
    let expected = format!(
        "\
{NOTICE}
(Bracket)
(T1 6 mm flat end mill, D6 mm)
(T2 3 mm flat end mill, D3 mm)
(Units: millimeters, feeds in mm per minute.)
(Set Estlcam to these units before running it.)
G21
G0 Z15
(Contour 1)
(Tool 1: 6 mm flat end mill)
G0 Z15
M03 S18000
{CIRCLE}
(Drill)
M05
(Change to tool 2: 3 mm flat end mill)
M06
G0 Z15
M03 S10000
M08
{HOLE}
M05
M09
"
    );
    let g = run("estlcam");
    assert_eq!(g, expected);
    assert_eq!(dialect("estlcam").unwrap().extension(), "nc");
    // Estlcam reads one G code and one M code a line, the motion on every
    // move line, and nothing of work offsets or machine coordinates.
    for l in g.lines().filter(|l| !l.starts_with('(')) {
        let words: Vec<&str> = l.split_whitespace().collect();
        assert!(
            words.iter().filter(|w| w.starts_with('G')).count() <= 1,
            "{l}"
        );
        assert!(
            words.iter().filter(|w| w.starts_with('M')).count() <= 1,
            "{l}"
        );
        if words.iter().any(|w| w.starts_with(['X', 'Y', 'Z'])) {
            assert!(words[0].starts_with('G'), "{l}");
        }
    }
    // The units stay said when comments are off.
    let quiet = PostSettings {
        comments: false,
        ..PostSettings::default()
    };
    let q = post(&program(), &Estlcam, &quiet, None).unwrap();
    assert!(
        q.contains(&format!(
            "{NOTICE}\n(Units: millimeters, feeds in mm per minute.)\n(Set Estlcam to these units before running it.)\nG21\nG0 Z15\nG0 Z15\nM03 S18000\n"
        )),
        "{q}"
    );
}

#[test]
fn estlcam_changes_tools_with_m06_and_leaves_the_waits_to_its_controller() {
    // The controller's changer: M06 for the first tool too; M06 measures
    // the tool, so no length offset even when asked; the spindle's start
    // delay is the controller's, so no dwell.
    let mut m = machine(ToolChanger::Controller);
    m.park = None;
    let settings = PostSettings {
        tool_length_offset: Some(true),
        ..PostSettings::default()
    };
    let g = post(&program(), &Estlcam, &settings, Some(&m)).unwrap();
    assert!(
        g.contains(
            "\nG0 Z15\n(Contour 1)\n(Change to tool 1: 6 mm flat end mill)\nM06\nG0 Z15\nM03 S18000\nG0 X10 Y0\n"
        ),
        "{g}"
    );
    assert!(
        g.contains("\n(Change to tool 2: 3 mm flat end mill)\nM06\nG0 Z15\nM03 S10000\nM08\n"),
        "{g}"
    );
    for code in ["G4", "G53", "G54", "M30", " T"] {
        assert!(!g.contains(code), "{code}: {g}");
    }
    // A tool a program-driven changer has no slot for: M00 waits for the
    // operator.
    let mut m = machine(ToolChanger::Macro(MacroChanger {
        slots: vec![RackSlot {
            tool: 1,
            position: [20.0, 780.0, -90.0],
        }],
        safe_z: -5.0,
        unload: vec![],
        load: vec!["(clamp {name})".into()],
    }));
    m.park = None;
    let g = post(&program(), &Estlcam, &PostSettings::default(), Some(&m)).unwrap();
    assert!(
        g.contains("\n(Contour 1)\n(clamp 6 mm flat end mill)\nG0 Z15\n"),
        "{g}"
    );
    assert!(
        g.contains("\n(Drill)\nM05\n(Change to tool 2: 3 mm flat end mill)\nM00\nG0 Z15\n"),
        "{g}"
    );
}

#[test]
fn estlcam_refuses_what_its_controller_has_no_command_for() {
    let settings = PostSettings::default();
    let refused =
        |p: &Program, m: Option<&Machine>| post(p, &Estlcam, &settings, m).unwrap_err().message;
    // A counter-clockwise spindle: there is no M04.
    let mut p = program();
    p.operations[0].spindle = SpindleDirection::Ccw;
    assert_eq!(
        refused(&p, None),
        "Estlcam has no command for a counter-clockwise spindle."
    );
    // Mist and air: M08 and M09 switch its one coolant output.
    for c in [Coolant::Mist, Coolant::Air] {
        let mut p = program();
        p.operations[1].coolant = c;
        assert_eq!(
            refused(&p, None),
            "Estlcam switches only one output for coolant; use flood coolant."
        );
    }
    // Work offsets: there is one work zero.
    let mut p = program();
    p.work_offset = 2;
    assert_eq!(
        refused(&p, None),
        "Estlcam has one work zero, set in its controller; choose G54 as the setup's work offset."
    );
    // A park position is in machine coordinates, which Estlcam has not:
    // the program ends at the safe height and says so.
    let g = post(
        &program(),
        &Estlcam,
        &settings,
        Some(&machine(ToolChanger::Manual)),
    )
    .unwrap();
    assert!(
        g.ends_with(
            "\nM05\nM09\n(The machine's park position is not written: Estlcam has no machine coordinates.)\n"
        ),
        "{g}"
    );
    assert!(!g.contains("G53"), "{g}");
}

#[test]
fn estlcam_cuts_a_whole_turn_as_two_half_turns() {
    // Estlcam takes no arc that ends where it starts: the helix turn of
    // the short arcs goes halfway round and down, then the rest.
    let mm = post(&short_arcs(), &Estlcam, &PostSettings::default(), None).unwrap();
    assert!(
        mm.contains(
            "\nG3 X10 Y0.001 I-10 J0 F1000\nG3 X-10 Y-0.001 Z-1.5 I-10 J-0.001\nG3 X10 Y0.001 Z-2 I10 J0.001\nG1 X20\n"
        ),
        "{mm}"
    );
    let inch = post(&short_arcs(), &Estlcam, &inches(), None).unwrap();
    assert_eq!(
        inch.lines()
            .filter(|l| l.starts_with("G2 ") || l.starts_with("G3 "))
            .collect::<Vec<_>>(),
        vec![
            "G3 X-0.3937 Y0 Z-0.0591 I-0.3937 J0 F39.37",
            "G3 X0.3937 Y0 Z-0.0787 I0.3937 J0"
        ],
        "{inch}"
    );
    // A whole turn without Z, clockwise.
    let mut p = program();
    p.operations[0].toolpath.moves[2] = Move::Arc {
        to: [10.0, 0.0, -2.0],
        center: [0.0, 0.0],
        ccw: false,
        feed: 1000.0,
    };
    p.operations[0].toolpath.moves.remove(3);
    let g = post(&p, &Estlcam, &PostSettings::default(), None).unwrap();
    assert!(
        g.contains("\nG1 Z-2 F300\nG2 X-10 Y0 I-10 J0 F1000\nG2 X10 Y0 I10 J0\nG1 X20\n"),
        "{g}"
    );
    // The other controllers keep it one arc.
    let l = post(&p, &LinuxCnc, &PostSettings::default(), None).unwrap();
    assert!(
        l.contains("\nG1 Z-2 F300\nG2 X10 Y0 I-10 J0 F1000\nG1 X20\n"),
        "{l}"
    );
}

/// A drilling operation with the 5 mm drill between a 15 mm clearance and
/// a 2 mm retract height: in one go 5 mm deep, or in pecks of 3 mm 9 mm
/// deep.
fn drilling(name: &str, points: Vec<[f64; 2]>, peck: bool, chip_break: bool) -> ProgramOp {
    let op = crate::ops::DrillOp {
        dwell: 0.0,
        min_peck: 0.0,
        peck_reduction: 0.0,
        points,
        depths: crate::ops::Depths {
            top: 0.0,
            bottom: if peck { -9.0 } else { -5.0 },
            step_down: 3.0,
        },
        heights: crate::ops::Heights {
            clearance: 15.0,
            retract: 2.0,
            feed: None,
        },
        peck,
        chip_break,
        canned_cycle: true,
        cutting: crate::tool::Cutting {
            spindle_rpm: 3000.0,
            feed: 200.0,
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
        tool: drill_tool(),
        spindle_rpm: 3000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: crate::ops::drill(&op, &drill_tool()).unwrap(),
        notes: String::new(),
    }
}

/// The reported setup: two holes drilled in one go (G81), then two pecked
/// (G83), clearance 15, retract 2, the program's safe height 25.
fn two_drillings() -> Program {
    let mut p = Program::new("Cycles", 25.0);
    p.operations.push(drilling(
        "Drill two holes",
        vec![[15.0, 20.0], [40.0, 10.0]],
        false,
        false,
    ));
    p.operations.push(drilling(
        "Peck two holes",
        vec![[50.0, 10.0], [50.0, 30.0]],
        true,
        false,
    ));
    p
}

/// A move across: from (`None` before the first position), to, the lowest
/// height it was at.
type Across = (Option<[f64; 2]>, [f64; 2], f64);

/// A cycle's way down to R: where the tool was, the cycle's hole.
type Down = ([f64; 2], [f64; 2]);

/// Where the tool goes across in MillenniumOS G-code, read in the order
/// MillenniumOS's cycle macros (G81, G83, G73) move: a rapid down to the
/// R plane where the tool is, then across to the cycle's X and Y there,
/// then the hole, ending at R. Returns every move across and every
/// cycle's way down to R.
fn millenniumos_travel(g: &str) -> (Vec<Across>, Vec<Down>) {
    let mut xy: [Option<f64>; 2] = [None, None];
    let mut z: Option<f64> = None;
    let mut across = Vec::new();
    let mut down = Vec::new();
    for line in g.lines() {
        let code = line.split(';').next().unwrap_or("").trim();
        let Some(first) = code.split_whitespace().next() else {
            continue;
        };
        let word = |letter: char| {
            code.split_whitespace()
                .skip(1)
                .find(|w| w.starts_with(letter))
                .map(|w| w[1..].parse::<f64>().unwrap())
        };
        let to_xy = [word('X').or(xy[0]), word('Y').or(xy[1])];
        let now = xy.map(|v| v.unwrap_or(f64::NAN));
        let target = to_xy.map(|v| v.unwrap_or(f64::NAN));
        let moved = (0..2).any(|k| (now[k] - target[k]).abs() > 1e-9 || now[k].is_nan());
        let from = xy[0].zip(xy[1]).map(|(x, y)| [x, y]);
        match first {
            "G0" | "G1" => {
                let to_z = word('Z').or(z);
                if to_xy[0].is_some() && to_xy[1].is_some() && moved {
                    let low = z
                        .unwrap_or(f64::NEG_INFINITY)
                        .min(to_z.unwrap_or(f64::NEG_INFINITY));
                    across.push((from, target, low));
                }
                xy = to_xy;
                z = to_z;
            }
            "G81" | "G83" | "G73" => {
                let r = word('R').unwrap();
                // G0 Z<R> where the tool is, then across at R.
                down.push((now, target));
                if moved {
                    across.push((from, target, r));
                }
                xy = to_xy;
                z = Some(r);
            }
            _ => {}
        }
    }
    (across, down)
}

#[test]
fn millenniumos_cycles_cross_between_holes_at_the_clearance_height() {
    let g = post(&two_drillings(), &MillenniumOs, &cycles(), None).unwrap();
    assert!(
        g.contains(
            "\nG0 X15 Y20\nG0 Z15\nG81 X15 Y20 Z-5 R2 F150\nG0 Z15\nG0 X40 Y10\n\
             G81 X40 Y10 Z-5 R2 F150\nG0 Z15\n; Peck two holes\n"
        ),
        "{g}"
    );
    assert!(
        g.contains(
            "\nG83 X50 Y10 Z-9 R2 Q3 F150\nG0 Z15\nG0 X50 Y30\n\
             G83 X50 Y30 Z-9 R2 Q3 F150\nG0 Z15\n"
        ),
        "{g}"
    );
    let (across, down) = millenniumos_travel(&g);
    let ends: Vec<([f64; 2], f64)> = across.iter().map(|a| (a.1, a.2)).collect();
    assert_eq!(
        ends,
        vec![
            ([15.0, 20.0], 25.0),
            ([40.0, 10.0], 15.0),
            ([50.0, 10.0], 15.0),
            ([50.0, 30.0], 15.0),
        ],
        "{g}"
    );
    // Each cycle goes down to R at its own hole.
    assert_eq!(down.len(), 4, "{g}");
    for (at, hole) in &down {
        assert_eq!(at, hole, "{g}");
    }
    // Drilling in one go, pecking and breaking chips, from the 10 mm
    // clearance height of the shared holes.
    for (peck, chip_break, code) in [
        (false, false, "G81"),
        (true, false, "G83"),
        (true, true, "G73"),
    ] {
        let g = post(&holes(peck, chip_break), &MillenniumOs, &cycles(), None).unwrap();
        assert_eq!(g.matches(code).count(), 2, "{g}");
        let (across, down) = millenniumos_travel(&g);
        assert!(across.len() >= 2, "{g}");
        for a in &across {
            assert!(a.2 >= 10.0 - 1e-9, "{code}: across at Z{}: {g}", a.2);
        }
        assert!(
            across.iter().any(|a| a.0 == Some([10.0, 10.0])
                && a.1 == [30.0, 10.0]
                && (a.2 - 10.0).abs() <= 1e-9),
            "{g}"
        );
        assert_eq!(down.len(), 2, "{g}");
        for (at, hole) in &down {
            assert_eq!(at, hole, "{g}");
        }
    }
}

#[test]
fn millenniumos_cycle_lines_stand_for_their_moves() {
    let p = two_drillings();
    let posted = post_with_lines(&p, &MillenniumOs, &cycles(), None).unwrap();
    let text: Vec<&str> = posted.text.lines().collect();
    let lines_of = |op: usize, mv: usize| -> Vec<&str> {
        let s = posted.moves[op][mv];
        text[s.first - 1..s.first - 1 + s.count].to_vec()
    };
    // Up, across, down to R and the hole, back up: the drilling's moves
    // 1 to 9 (move 0 brings the tool above the first hole).
    let moves = &p.operations[0].toolpath.moves;
    assert_eq!(moves.len(), 10);
    assert_eq!(lines_of(0, 0), vec!["G0 X15 Y20", "G0 Z15"]);
    assert_eq!(lines_of(0, 1), vec!["G81 X15 Y20 Z-5 R2 F150"]);
    assert!(lines_of(0, 2).is_empty() && lines_of(0, 3).is_empty());
    assert_eq!(moves[4].to(), [15.0, 20.0, 15.0]);
    assert_eq!(lines_of(0, 4), vec!["G0 Z15"]);
    assert_eq!(moves[5].to(), [40.0, 10.0, 15.0]);
    assert_eq!(lines_of(0, 5), vec!["G0 X40 Y10"]);
    assert_eq!(lines_of(0, 6), vec!["G81 X40 Y10 Z-5 R2 F150"]);
    assert!(lines_of(0, 7).is_empty() && lines_of(0, 8).is_empty());
    assert_eq!(lines_of(0, 9), vec!["G0 Z15"]);
    // Without cycles the moves are written as they are.
    let plain = post(&p, &MillenniumOs, &PostSettings::default(), None).unwrap();
    assert!(!plain.contains("G81") && !plain.contains("G83"), "{plain}");
    assert!(
        plain.contains("\nG0 Z15\nG0 X40 Y10\nG0 Z2\nG1 Z-5"),
        "{plain}"
    );
}

#[test]
fn a_program_written_anyway_lists_its_failed_checks_after_the_notice() {
    let checks = vec![
        "Pocket 1, move 12: a rapid move cuts 2.5 mm into the stock (at X10 Y5).".to_owned(),
        "Contour 2; the holder touches the stock! 100% sure?".to_owned(),
    ];
    for d in dialects() {
        for comments in [true, false] {
            let settings = PostSettings {
                comments,
                ..PostSettings::default()
            };
            let m = machine_for(d.id());
            let clean = post(&program_for(d.id()), d.as_ref(), &settings, m.as_ref()).unwrap();
            let mut program = program_for(d.id());
            program.failed_checks = checks.clone();
            let g = post(&program, d.as_ref(), &settings, m.as_ref()).unwrap();
            let notice = match d.comment_style() {
                CommentStyle::Parentheses => NOTICE,
                CommentStyle::Semicolon => NOTICE_SEMICOLON,
            };
            let at = g.find(notice).unwrap() + notice.len() + 1;
            let added: Vec<&str> = g[at..].lines().take(5).collect();
            let wrap = |t: &str| match d.comment_style() {
                CommentStyle::Parentheses => format!("({t})"),
                CommentStyle::Semicolon => format!("; {t}"),
            };
            assert_eq!(
                added,
                [
                    wrap("WARNING: written although these safety checks failed."),
                    wrap("Find each in Simulate before running this program."),
                    wrap("- Pocket 1, move 12: a rapid move cuts 2.5 mm into the stock"),
                    wrap("  [at X10 Y5]."),
                    wrap("- Contour 2 the holder touches the stock 100 sure"),
                ],
                "{} comments {comments}",
                d.id()
            );
            // Nothing else changes: the same program without the lines.
            let mut rest: Vec<&str> = g.lines().collect();
            let start = rest
                .iter()
                .position(|l| l.contains("WARNING: written"))
                .unwrap();
            rest.drain(start..start + 5);
            assert_eq!(rest.join("\n") + "\n", clean, "{}", d.id());
        }
    }
}

#[test]
fn the_failed_checks_notice_is_short_and_safe() {
    assert!(checks_notice(&[]).is_empty());
    // Many checks: at most MAX_CHECK_LINES lines, the rest counted.
    let many: Vec<String> = (1..=40)
        .map(|k| format!("Pocket {k}, move 3: the holder touches the stock."))
        .collect();
    let lines = checks_notice(&many);
    assert_eq!(lines.len(), MAX_CHECK_LINES);
    assert_eq!(lines.last().unwrap(), "- and 19 more.");
    // Exactly as many as fit: no count line.
    let fit: Vec<String> = many[..MAX_CHECK_LINES - 2].to_vec();
    let lines = checks_notice(&fit);
    assert_eq!(lines.len(), MAX_CHECK_LINES);
    assert!(lines.last().unwrap().starts_with("- Pocket 22"));
    let out = Output::new(&PostSettings::default(), CommentStyle::Parentheses);
    for line in checks_notice(&["MSG, (probe) ; 50% ~ ! ? é".to_owned(), "x".repeat(70)]) {
        assert!(
            !line.contains(['?', '~', '!', '(', ')', ';', '%']),
            "{line}"
        );
        assert_eq!(out.clean(&line), line);
        let upper = line.to_ascii_uppercase();
        for word in ["MSG", "DEBUG", "PRINT", "LOG", "PROBE"] {
            assert!(!upper.starts_with(word), "{line}");
        }
    }
}

/// The machine's Tool Change Height (2026-12-13): LinuxCNC and Mach go
/// straight up to it in machine coordinates before every tool change and
/// at the end; after a change the tool moves across at that height first,
/// then down to the operation's clearance, never down at the change's
/// place. A park at the end goes up by itself.
#[test]
fn every_change_and_the_end_go_up_to_the_machine_s_tool_change_height() {
    for id in ["linuxcnc", "mach3", "mach4"] {
        let mut m = machine(ToolChanger::Controller);
        m.tool_change_z = Some(-2.0);
        m.park = None;
        let d = dialect(id).unwrap();
        let g = post(&program(), d.as_ref(), &PostSettings::default(), Some(&m)).unwrap();
        let lines: Vec<&str> = g.lines().collect();
        assert_eq!(
            lines.iter().filter(|l| **l == "G53 G0 Z-2").count(),
            3,
            "{id}: {g}"
        );
        assert!(g.contains("\nM5\nG53 G0 Z-2\nT2 M6\nG43 H2\n"), "{id}: {g}");
        assert!(g.contains("\nG0 X5 Y5\nG0 Z15\nG0 Z2\n"), "{id}: {g}");
        assert!(g.contains("\nM9\nG53 G0 Z-2\nM"), "{id}: {g}");
        assert!(!g.contains("G53 G0 Z0"), "{id}: {g}");
        // Never a Z move between a change and the first move across.
        for (i, l) in lines.iter().enumerate() {
            if l.ends_with(" M6") {
                let next_move = lines[i + 1..]
                    .iter()
                    .find(|n| n.starts_with("G0") || n.starts_with("G1"))
                    .unwrap();
                assert!(next_move.contains('X'), "{id}: {next_move} after {l}");
            }
        }
        // With a park, the park's own rise ends the program.
        m.park = Some([5.0, 790.0, -2.0]);
        let parked = post(&program(), d.as_ref(), &PostSettings::default(), Some(&m)).unwrap();
        assert!(
            parked.contains("\nM9\nG53 G0 Z-2\nG53 G0 X5 Y790\nM"),
            "{id}: {parked}"
        );
    }
    // The other controllers are as they were: up to the safe height.
    let grbl = post(
        &program(),
        dialect("grbl").unwrap().as_ref(),
        &PostSettings::default(),
        None,
    )
    .unwrap();
    assert!(!grbl.contains("G53"), "{grbl}");
}
