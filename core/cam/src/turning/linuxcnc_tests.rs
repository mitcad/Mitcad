// SPDX-License-Identifier: MIT
//! LinuxCNC on a lathe (mitcad#2425): a reference program in exact G-code
//! (facing, a roughing pass, finishing with a corner radius, a thread in
//! two passes, two tools, one with an offset number of its own), read back
//! as LinuxCNC reads it; inches with line numbers and a remapped M6;
//! canned cycles asked for and written as moves; a tapered thread's K;
//! what it does not write, refused in words; and the reader refusing what
//! a Fanuc lathe control would take.

use super::*;
use crate::post::{PostSettings, Units};

fn tool(number: u32, offset: u32, name: &str, kind: TurningToolKind) -> TurningTool {
    TurningTool {
        number,
        offset,
        name: name.into(),
        kind,
        nose_radius: 0.4,
        max_depth: 4.0,
        back_angle: None,
    }
}

fn op(
    name: &str,
    tool: &TurningTool,
    spindle: TurnSpindle,
    moves: Vec<TurnMove>,
) -> TurningProgramOp {
    TurningProgramOp {
        name: name.into(),
        tool: tool.clone(),
        spindle,
        direction: SpindleDirection::Cw,
        coolant: Coolant::Flood,
        path: TurnPath { moves, cycle: None },
        live: None,
        sub: false,
    }
}

fn rapid(x: f64, z: f64) -> TurnMove {
    TurnMove::Rapid { to: [x, z] }
}

fn line(x: f64, z: f64, feed: f64) -> TurnMove {
    TurnMove::Line { to: [x, z], feed }
}

fn thread_pass(x: f64, z: f64, lead: f64) -> TurnMove {
    TurnMove::Thread { to: [x, z], lead }
}

fn css(surface_speed: f64, max_rpm: f64) -> TurnSpindle {
    TurnSpindle::Css {
        surface_speed,
        max_rpm,
    }
}

/// The reference program: a 16 mm pin faced, roughed, finished with a
/// 1 mm corner radius at its face, and an M16x1.5 thread cut in two
/// passes with tool 3 on offset 13.
pub(super) fn reference() -> TurningProgram {
    let turning = tool(1, 0, "Turning tool", TurningToolKind::Turning);
    let threading = tool(
        3,
        13,
        "Threading tool",
        TurningToolKind::Threading {
            angle: 60.0,
            inside: false,
        },
    );
    let mut program = TurningProgram::new("Reference", [50.0, 100.0]);
    program.operations = vec![
        op(
            "Face",
            &turning,
            css(200.0, 3000.0),
            vec![
                rapid(16.0, 2.0),
                rapid(16.0, 0.0),
                line(0.0, 0.0, 0.15),
                rapid(0.0, 2.0),
                rapid(16.0, 2.0),
            ],
        ),
        op(
            "Turn",
            &turning,
            css(200.0, 3000.0),
            vec![
                rapid(12.0, 2.0),
                line(12.0, -20.0, 0.25),
                line(14.0, -20.0, 0.25),
                rapid(14.0, 2.0),
            ],
        ),
        op(
            "Finish",
            &turning,
            css(250.0, 3500.0),
            vec![
                rapid(0.0, 2.0),
                line(0.0, 0.0, 0.1),
                line(7.0, 0.0, 0.1),
                TurnMove::Arc {
                    to: [8.0, -1.0],
                    center: [7.0, -1.0],
                    cw: false,
                    feed: 0.1,
                },
                line(8.0, -20.0, 0.1),
                line(16.0, -20.0, 0.1),
                rapid(16.0, 2.0),
            ],
        ),
        op(
            "Thread",
            &threading,
            TurnSpindle::Rpm { rpm: 796.0 },
            vec![
                rapid(9.0, 4.0),
                rapid(7.5, 4.0),
                thread_pass(7.5, -15.0, 1.5),
                rapid(9.0, -15.0),
                rapid(9.0, 4.0),
                rapid(7.08, 4.0),
                thread_pass(7.08, -15.0, 1.5),
                rapid(9.0, -15.0),
                rapid(9.0, 4.0),
            ],
        ),
    ];
    program
}

fn same(a: &TurnMove, b: &TurnMove) -> bool {
    let close = |p: PXZ, q: PXZ| (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9;
    let near = |f: f64, g: f64| (f - g).abs() < 1e-9;
    match (*a, *b) {
        (TurnMove::Rapid { to: p }, TurnMove::Rapid { to: q }) => close(p, q),
        (TurnMove::Line { to: p, feed: f }, TurnMove::Line { to: q, feed: g }) => {
            close(p, q) && near(f, g)
        }
        (
            TurnMove::Arc {
                to: p,
                center: c,
                cw,
                feed: f,
            },
            TurnMove::Arc {
                to: q,
                center: d,
                cw: dw,
                feed: g,
            },
        ) => close(p, q) && close(c, d) && cw == dw && near(f, g),
        (TurnMove::Thread { to: p, lead: f }, TurnMove::Thread { to: q, lead: g }) => {
            close(p, q) && near(f, g)
        }
        _ => false,
    }
}

#[test]
fn the_reference_program_posts_for_linuxcnc_longhand() {
    let program = reference();
    let dialect = turning_dialect("linuxcnc_turning").expect("the LinuxCNC turning dialect");
    assert_eq!(dialect.label(), "LinuxCNC (turning)");
    assert_eq!(dialect.extension(), "ngc");
    assert_eq!(dialect.control(), Control::LinuxCnc);
    let text = turning_post(&program, &LinuxCncTurning, &PostSettings::default()).unwrap();
    let expected = "\
%
(WARNING: MITCAD CAM IS HIGHLY EXPERIMENTAL.)
(TREAT THIS MACHINE CODE WITH CAUTION. CHECK EVERY TOOLPATH)
(IN A SIMULATOR, THEN RUN IT FIRST WITHOUT STOCK, AT A LOW)
(FEED, WITH A HAND ON THE EMERGENCY STOP, BEFORE CUTTING.)
(REFERENCE)
(T1 TURNING TOOL)
(T3 H13 THREADING TOOL)
G21 G18 G7 G90 G91.1 G40 G80 G95
G64 P0.01
G54
(FACE)
G0 X100. Z100.
T1 M6 G43
G96 D3000 S200 M3
M8
G0 X32. Z2.
Z0.
G1 X0. F0.15
G0 Z2.
X32.
(TURN)
X24.
G1 Z-20. F0.25
X28.
G0 Z2.
(FINISH)
G96 D3500 S250 M3
X0.
G1 Z0. F0.1
X14.
G3 X16. Z-1. I0. K-1.
G1 Z-20.
X32.
G0 Z2.
(THREAD)
M9
G0 X100. Z100.
T3 M6 G43 H13
G97 S796 M3
M8
G0 X18. Z4.
X15.
G33 Z-15. K1.5
G0 X18.
Z4.
X14.16
G33 Z-15. K1.5
G0 X18.
Z4.
M9
X100. Z100.
M5
G97
M2
%
";
    assert_eq!(text, expected);

    // Read back as LinuxCNC reads it: the moves are the program's, the
    // change position's rapids around the tool changes, X a diameter.
    let read = check_program_as(&text, &MillTurn::default(), Control::LinuxCnc).unwrap();
    assert!(read.cycles.is_empty());
    assert!(read.diameter_mode);
    assert_eq!(read.css_lines, vec![15, 28]);
    let change = rapid(50.0, 100.0);
    let ops = &program.operations;
    let mut wanted = vec![change];
    wanted.extend(ops[0].path.moves.iter().copied());
    wanted.extend(ops[1].path.moves.iter().copied());
    wanted.extend(ops[2].path.moves.iter().copied());
    wanted.push(change);
    wanted.extend(ops[3].path.moves.iter().copied());
    wanted.push(change);
    assert_eq!(read.moves.len(), wanted.len(), "{:?}", read.moves);
    for (got, want) in read.moves.iter().zip(&wanted) {
        assert!(
            same(&got.motion, want),
            "line {}: {:?} against {want:?}",
            got.line,
            got.motion
        );
    }
    // A Fanuc control's reading refuses it: G7 is not one of its codes.
    let fanuc = check_program(&text).unwrap_err();
    assert_eq!(fanuc.message, "Line 9: G7 is not a command it reads.");
}

/// The last operation at a constant surface speed (mitcad#2803): after
/// the coolant off, the change position and the spindle stop, the program
/// states G97 itself before M2 rather than relying on what M2 resets, and
/// reads back as LinuxCNC reads it; with line numbers too.
#[test]
fn a_constant_surface_speed_to_the_end_goes_back_to_a_constant_speed() {
    let mut program = reference();
    program.operations.truncate(3);
    assert!(matches!(
        program.operations.last().unwrap().spindle,
        TurnSpindle::Css { .. }
    ));
    let text = turning_post(&program, &LinuxCncTurning, &PostSettings::default()).unwrap();
    assert!(
        text.ends_with("G1 Z-20.\nX32.\nG0 Z2.\nM9\nX100. Z100.\nM5\nG97\nM2\n%\n"),
        "{text}"
    );
    // A single G97, the last spindle mode: no other constant speed.
    assert_eq!(text.matches("G97").count(), 1, "{text}");

    let read = check_program_as(&text, &MillTurn::default(), Control::LinuxCnc).unwrap();
    assert!(read.cycles.is_empty());
    // Both constant surface speeds read (Face and Turn share the first),
    // the line numbers counted from 1.
    let lines: Vec<&str> = text.lines().collect();
    let css: Vec<usize> = (1..=lines.len())
        .filter(|&n| lines[n - 1].starts_with("G96 D"))
        .collect();
    assert_eq!(css.len(), 2, "{text}");
    assert_eq!(read.css_lines, css);
    // G97 after the last of them, between the spindle stop and the end.
    let g97 = lines.iter().position(|l| *l == "G97").unwrap() + 1;
    assert!(g97 > css[1], "{text}");
    assert_eq!(lines[g97 - 2], "M5", "{text}");
    assert_eq!(lines[g97], "M2", "{text}");
    let change = rapid(50.0, 100.0);
    let mut wanted = vec![change];
    for o in &program.operations {
        wanted.extend(o.path.moves.iter().copied());
    }
    wanted.push(change);
    assert_eq!(read.moves.len(), wanted.len(), "{:?}", read.moves);
    for (got, want) in read.moves.iter().zip(&wanted) {
        assert!(
            same(&got.motion, want),
            "line {}: {:?} against {want:?}",
            got.line,
            got.motion
        );
    }

    // Numbered, G97 is a block of its own between the spindle stop and M2.
    let numbered = PostSettings {
        line_numbers: true,
        ..PostSettings::default()
    };
    let text = turning_post(&program, &LinuxCncTurning, &numbered).unwrap();
    let tail: Vec<&str> = text.lines().rev().take(4).collect();
    assert_eq!(tail[0], "%", "{text}");
    for (line, code) in tail[1..].iter().zip(["M2", "G97", "M5"]) {
        let (number, rest) = line.split_once(' ').unwrap();
        assert!(number.starts_with('N'), "{text}");
        assert_eq!(rest, code, "{text}");
    }
    check_program_as(&text, &MillTurn::default(), Control::LinuxCnc).unwrap();
}

#[test]
fn inches_line_numbers_and_a_remapped_tool_change() {
    let program = reference();
    let settings = PostSettings {
        units: Units::Inches,
        line_numbers: true,
        tool_length_offset: Some(false),
        ..PostSettings::default()
    };
    let text = turning_post(&program, &LinuxCncTurning, &settings).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "%");
    assert!(
        lines.contains(&"N10 G20 G18 G7 G90 G91.1 G40 G80 G95"),
        "{text}"
    );
    // The blend within 0.01 mm, in inches.
    assert!(lines.contains(&"N20 G64 P0.0004"), "{text}");
    // Only T M6: the remapped M6 applies the offset itself.
    assert!(lines.iter().any(|l| l.ends_with(" T1 M6")), "{text}");
    assert!(lines.iter().any(|l| l.ends_with(" T3 M6")), "{text}");
    assert!(!text.contains("G43"), "{text}");
    // 200 m/min is 656 ft/min; the limit stays in rpm.
    assert!(
        lines.iter().any(|l| l.ends_with(" G96 D3000 S656 M3")),
        "{text}"
    );
    // The lead in inches per revolution.
    assert!(
        lines.iter().any(|l| l.ends_with(" G33 Z-0.5906 K0.059055")),
        "{text}"
    );
    let read = check_program_as(&text, &MillTurn::default(), Control::LinuxCnc).unwrap();
    let first_thread = read
        .moves
        .iter()
        .find_map(|m| match m.motion {
            TurnMove::Thread { to, lead } => Some((to, lead)),
            _ => None,
        })
        .unwrap();
    assert!((first_thread.0[0] - 7.5).abs() < 2e-3, "{first_thread:?}");
    assert!((first_thread.0[1] + 15.0).abs() < 2e-3, "{first_thread:?}");
    assert!((first_thread.1 - 1.5).abs() < 1e-4, "{first_thread:?}");
}

/// Canned cycles asked for: LinuxCNC's are not written; the generated
/// facing, roughing and finishing go out as their moves, and the program
/// says so.
#[test]
fn canned_cycles_are_written_as_moves() {
    let part = TurnPart {
        outside: vec![PV::new(0.0, 0.0), PV::new(10.0, 0.0), PV::new(10.0, -20.0)],
        inside: vec![],
        stock_radius: 15.0,
        stock_inner_radius: 0.0,
        stock_face: 1.0,
    };
    let rougher = tool(1, 0, "Turning tool", TurningToolKind::Turning);
    let facing = face(
        &part,
        &FaceOp {
            step: 1.0,
            clearance: 2.0,
            feed: 0.2,
        },
        &rougher,
    )
    .unwrap();
    let roughing = rough(
        &part,
        &RoughOp {
            side: TurnSide::Outside,
            depth: 2.5,
            retract: 0.5,
            allowance_x: 0.2,
            allowance_z: 0.1,
            clearance: 2.0,
            feed: 0.25,
            plunge: 0.0,
        },
        &rougher,
    )
    .unwrap();
    let finishing = finish(
        &part,
        &FinishOp {
            side: TurnSide::Outside,
            clearance: 2.0,
            feed: 0.1,
            plunge: 0.0,
            roughed: false,
        },
        &rougher,
    )
    .unwrap();
    assert!(roughing.cycle.is_some() && finishing.cycle.is_some());
    let mut program = TurningProgram::new("Pin", [50.0, 100.0]);
    for (name, path) in [("Face", facing), ("Rough", roughing), ("Finish", finishing)] {
        let mut o = op(name, &rougher, css(200.0, 3000.0), vec![]);
        o.path = path;
        program.operations.push(o);
    }
    let settings = PostSettings {
        canned_cycles: true,
        ..PostSettings::default()
    };
    let text = turning_post(&program, &LinuxCncTurning, &settings).unwrap();
    assert!(
        text.contains("(TURNING CYCLES ARE WRITTEN AS MOVES FOR THIS CONTROL)\n"),
        "{text}"
    );
    for code in ["G70", "G71", "G76", "G99", "G50"] {
        assert!(!text.contains(code), "{code} in {text}");
    }
    let read = check_program_as(&text, &MillTurn::default(), Control::LinuxCnc).unwrap();
    assert!(read.cycles.is_empty());
    // Every move of the three toolpaths: the program without cycles asked
    // for, and the line that says so.
    let plain = turning_post(&program, &LinuxCncTurning, &PostSettings::default()).unwrap();
    let note = "(TURNING CYCLES ARE WRITTEN AS MOVES FOR THIS CONTROL)\n";
    assert_eq!(text.replacen(note, "", 1), plain);
    // The same settings on a Fanuc control write its cycles.
    let fanuc = turning_post(&program, &FanucTurning, &settings).unwrap();
    assert!(fanuc.contains("G71 ") && fanuc.contains("G70 "), "{fanuc}");
    assert!(!fanuc.contains("WRITTEN AS MOVES"), "{fanuc}");
}

/// A tapered thread's pass: K is the lead along the move, read back as
/// the lead along the longer axis.
#[test]
fn a_tapered_thread_pass_carries_its_lead_along_the_move() {
    let threading = tool(
        2,
        0,
        "Threading tool",
        TurningToolKind::Threading {
            angle: 60.0,
            inside: false,
        },
    );
    let mut program = TurningProgram::new("Taper", [50.0, 100.0]);
    program.operations.push(op(
        "Taper thread",
        &threading,
        TurnSpindle::Rpm { rpm: 500.0 },
        vec![
            rapid(9.0, 2.0),
            rapid(8.0, 2.0),
            thread_pass(7.0, -8.0, 1.5),
            rapid(9.0, -8.0),
            rapid(9.0, 2.0),
        ],
    ));
    let text = turning_post(&program, &LinuxCncTurning, &PostSettings::default()).unwrap();
    // 1.5 along Z over 10 mm, the move 10.0499 long.
    assert!(text.contains("\nG33 X14. Z-8. K1.5075\n"), "{text}");
    let read = check_program_as(&text, &MillTurn::default(), Control::LinuxCnc).unwrap();
    let lead = read
        .moves
        .iter()
        .find_map(|m| match m.motion {
            TurnMove::Thread { lead, .. } => Some(lead),
            _ => None,
        })
        .unwrap();
    assert!((lead - 1.5).abs() < 1e-4, "{lead}");
}

/// What LinuxCNC's dialect does not write is refused in words; mist
/// coolant is M7 there.
#[test]
fn what_it_does_not_write_is_refused() {
    let mut program = reference();
    program.operations[0].coolant = Coolant::Air;
    let e = turning_post(&program, &LinuxCncTurning, &PostSettings::default()).unwrap_err();
    assert_eq!(
        e.message,
        "LinuxCNC (turning) has flood and mist coolant here, no air blast."
    );

    let mut program = reference();
    program.operations[0].coolant = Coolant::Mist;
    let text = turning_post(&program, &LinuxCncTurning, &PostSettings::default()).unwrap();
    assert!(text.contains("G96 D3000 S200 M3\nM7\n"), "{text}");

    // The sub-spindle's hand-over.
    let mut program = reference();
    program.operations.truncate(2);
    program.operations[1].name = "Back face".into();
    program.operations[1].sub = true;
    program.hand_over = Some(HandOver {
        grip_z: -30.0,
        withdraw: 5.0,
        rpm: 500.0,
        feed: 1000.0,
        work_offset: 2,
        back_z: -20.0,
    });
    let e = turning_post(&program, &LinuxCncTurning, &PostSettings::default()).unwrap_err();
    assert_eq!(
        e.message,
        "Back face: LinuxCNC (turning) has no sub-spindle here."
    );

    // Probing the work zero.
    let settings = PostSettings {
        probe_work_zero: true,
        ..PostSettings::default()
    };
    let e = turning_post(&reference(), &LinuxCncTurning, &settings).unwrap_err();
    assert_eq!(
        e.message,
        "LinuxCNC (turning) has no probing of the work zero here."
    );
}

/// LinuxCNC's reading refuses what would cut other than meant there: a
/// Fanuc control's codes, X before diameter mode, a surface speed without
/// its limit, a thread without its K or with an F.
#[test]
fn the_linuxcnc_reading_refuses_fanuc_codes() {
    let refused = |text: &str| {
        check_program_as(text, &MillTurn::default(), Control::LinuxCnc)
            .unwrap_err()
            .message
    };
    assert_eq!(
        refused("O1000 (PIN)\nG21 G18 G7 G95\n"),
        "Line 1: an O word, which calls a subroutine on this control."
    );
    assert_eq!(
        refused("G21 G18 G90 G95\nG0 X20. Z2.\n"),
        "Line 2: a move in X before the program sets diameter mode (G7)."
    );
    assert_eq!(
        refused("G21 G18 G7 G8 G95\n"),
        "Line 1: radius mode (G8), but the program writes X as a diameter."
    );
    assert_eq!(
        refused("G21 G18 G7 G99\n"),
        "Line 1: G99 sets the cycles' return level on this control; feeds per minute and per revolution are G94 and G95."
    );
    assert_eq!(
        refused("G21 G18 G7 G95\nG50 S3000\n"),
        "Line 2: G50 is not a command it reads on this control."
    );
    assert_eq!(
        refused("G21 G18 G7 G95\nG96 S200 M3\n"),
        "Line 2: a constant surface speed without a spindle limit (D) in its block."
    );
    assert_eq!(
        refused("G21 G18 G7 G95\nG97 S500 M3 D3000\n"),
        "Line 2: D without G96 to use it."
    );
    let threading = "G21 G18 G7 G95\nG97 S500 M3\nG0 X20. Z2.\n";
    assert_eq!(
        refused(&format!("{threading}G33 Z-10.\n")),
        "Line 4: G33 without its lead (K)."
    );
    assert_eq!(
        refused(&format!("{threading}G33 Z-10. K1.5 F1.5\n")),
        "Line 4: F with G33, whose lead is its K word."
    );
    assert_eq!(
        refused(&format!("{threading}G32 Z-10. F1.5\n")),
        "Line 4: G32 is not a command it reads on this control."
    );
    assert_eq!(
        refused(&format!("{threading}G0 X20. C90.\n")),
        "Line 4: the C word, an axis the program does not drive on this control."
    );
    // A tool change stops the spindle there: a cut after it without
    // starting the spindle again.
    assert_eq!(
        refused("G21 G18 G7 G95\nG97 S500 M3\nG0 X20. Z2.\nT2 M6 G43\nG1 Z-10. F0.1\n"),
        "Line 5: a cut with the main spindle stopped before the feeds are per minute (G94)."
    );
    // The Fanuc reading of a Fanuc program is unchanged.
    let fanuc = "G21 G18 G40 G99\nG50 S3000\nG96 S200 M3\nG0 X20. Z2.\nG1 Z-10. F0.1\n";
    assert!(check_program(fanuc).is_ok());
    assert_eq!(
        check_program_as(fanuc, &MillTurn::default(), Control::LinuxCnc)
            .unwrap_err()
            .message,
        "Line 1: G99 sets the cycles' return level on this control; feeds per minute and per revolution are G94 and G95."
    );
}

/// `text` with each line that is one of `rapids` replaced by `block`.
fn with_block(text: &str, rapids: &[&str], block: &str) -> String {
    text.lines()
        .map(|l| {
            if rapids.contains(&l) {
                format!("{block}\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect()
}

/// The first line after each `block` that names X or Z (comments left
/// out).
fn first_moves_after<'a>(text: &'a str, block: &str) -> Vec<&'a str> {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| **l == block)
        .filter_map(|(i, _)| {
            lines[i + 1..]
                .iter()
                .find(|l| !l.starts_with('(') && (l.contains('X') || l.contains('Z')))
                .copied()
        })
        .collect()
}

/// The tool change position by the controller's own G30
/// (`TurningProgram::change_g30`, mitcad#2765): off, the program as
/// before; on, `G30` on LinuxCNC and `G30 U0. W0.` on a Fanuc control in
/// place of each rapid to the change position (before each tool change
/// and at the end), the program otherwise the same, the next move with
/// its motion and both axes; each reads back as its control reads it,
/// the toolpaths' moves without the change position's rapids.
#[test]
fn the_tool_change_position_by_g30() {
    let mut program = reference();
    let settings = PostSettings::default();
    let rapids = ["G0 X100. Z100.", "X100. Z100."];
    let plain_lcnc = turning_post(&program, &LinuxCncTurning, &settings).unwrap();
    let plain_fanuc = turning_post(&program, &FanucTurning, &settings).unwrap();
    assert!(!plain_lcnc.contains("G30"), "{plain_lcnc}");
    assert!(!plain_fanuc.contains("G30"), "{plain_fanuc}");
    assert_eq!(plain_lcnc.matches("X100. Z100.").count(), 3, "{plain_lcnc}");
    // Off, the program's JSON does not name it.
    let json = serde_json::to_value(&program).unwrap();
    assert!(json.get("change_g30").is_none(), "{json}");

    program.change_g30 = true;
    let text = turning_post(&program, &LinuxCncTurning, &settings).unwrap();
    assert_eq!(text, with_block(&plain_lcnc, &rapids, "G30"));
    assert_eq!(text.matches("\nG30\n").count(), 3, "{text}");
    assert!(text.contains("(FACE)\nG30\nT1 M6 G43\n"), "{text}");
    assert!(text.contains("M9\nG30\nT3 M6 G43 H13\n"), "{text}");
    assert!(text.ends_with("M9\nG30\nM5\nG97\nM2\n%\n"), "{text}");
    assert_eq!(
        first_moves_after(&text, "G30"),
        vec!["G0 X32. Z2.", "G0 X18. Z4."]
    );
    let read = check_program_as(&text, &MillTurn::default(), Control::LinuxCnc).unwrap();
    let wanted: Vec<TurnMove> = program
        .operations
        .iter()
        .flat_map(|o| o.path.moves.iter().copied())
        .collect();
    assert_eq!(read.moves.len(), wanted.len(), "{:?}", read.moves);
    for (got, want) in read.moves.iter().zip(&wanted) {
        assert!(
            same(&got.motion, want),
            "line {}: {:?} against {want:?}",
            got.line,
            got.motion
        );
    }

    let fanuc = turning_post(&program, &FanucTurning, &settings).unwrap();
    assert_eq!(fanuc, with_block(&plain_fanuc, &rapids, "G30 U0. W0."));
    assert_eq!(fanuc.matches("\nG30 U0. W0.\n").count(), 3, "{fanuc}");
    assert!(fanuc.ends_with("M9\nG30 U0. W0.\nM5\nM30\n%\n"), "{fanuc}");
    let firsts = first_moves_after(&fanuc, "G30 U0. W0.");
    assert_eq!(firsts.len(), 2, "{fanuc}");
    assert!(
        firsts
            .iter()
            .all(|l| l.starts_with("G0 X") && l.contains(" Z")),
        "{firsts:?}"
    );
    let before = check_program(&plain_fanuc).unwrap();
    let read = check_program(&fanuc).unwrap();
    let change = rapid(50.0, 100.0);
    let kept: Vec<TurnMove> = before
        .moves
        .iter()
        .map(|m| m.motion)
        .filter(|m| *m != change)
        .collect();
    let got: Vec<TurnMove> = read.moves.iter().map(|m| m.motion).collect();
    assert_eq!(got, kept);

    // On, the program's JSON names it and reads back.
    let json = serde_json::to_value(&program).unwrap();
    assert_eq!(json["change_g30"], true);
    let back: TurningProgram = serde_json::from_value(json).unwrap();
    assert_eq!(back, program);
}

/// The lathe keeps the choice (mitcad#2765): written only when set, read
/// back as it was, off when a lathe does not name it.
#[test]
fn the_lathe_keeps_its_tool_change_position_by_g30() {
    let json = serde_json::to_value(Lathe::default()).unwrap();
    assert!(json.get("change_g30").is_none(), "{json}");
    let back: Lathe = serde_json::from_value(json).unwrap();
    assert!(!back.change_g30);
    let lathe = Lathe {
        change_g30: true,
        ..Lathe::default()
    };
    let json = serde_json::to_value(&lathe).unwrap();
    assert_eq!(json["change_g30"], true);
    assert_eq!(serde_json::from_value::<Lathe>(json).unwrap(), lathe);
}

/// Only a G30 that goes straight to the tool change position in both axes
/// is read (mitcad#2765): on a Fanuc control `G30 U0. W0.` (P2 or no P),
/// on LinuxCNC `G30` alone, nothing else in its block, not in
/// interpolation; the move after it writes both X and Z. What would go
/// elsewhere first, move one axis only, or go to another reference point
/// is refused in words.
#[test]
fn only_a_g30_straight_to_the_tool_change_position_is_read() {
    let fanuc = |g30: &str| {
        format!(
            "%\nO1000\nG21 G18 G40 G99\nG54\n{g30}\nT0101\nG50 S3000\nG96 S200 M3\nG0 X20. Z2.\nG1 Z-10. F0.1\n{g30}\nM5\nM30\n%\n"
        )
    };
    let read = check_program(&fanuc("G30 U0. W0.")).unwrap();
    assert_eq!(
        read.moves.first().map(|m| (m.line, m.motion)),
        Some((9, rapid(10.0, 2.0)))
    );
    check_program(&fanuc("G30 P2 U0. W0.")).unwrap();
    let refused = |text: &str| check_program(text).unwrap_err().message;
    let straight = "Line 5: G30 needs U0. and W0. here, to go straight to the tool change position in both axes.";
    assert_eq!(
        refused(&fanuc("G30 X200. Z100.")),
        "Line 5: G30 goes to the tool change position here: no X or Z with it."
    );
    assert_eq!(
        refused(&fanuc("G30 U0. W0. X200.")),
        "Line 5: G30 goes to the tool change position here: no X or Z with it."
    );
    assert_eq!(refused(&fanuc("G30")), straight);
    assert_eq!(refused(&fanuc("G30 U0.")), straight);
    assert_eq!(refused(&fanuc("G30 U10. W0.")), straight);
    assert_eq!(
        refused(&fanuc("G30 P3 U0. W0.")),
        "Line 5: G30 goes to the second reference point here (P2 or no P)."
    );
    let alone = "Line 5: G30 goes to the tool change position here: nothing else in its block.";
    assert_eq!(refused(&fanuc("G30 U0. W0. T0101")), alone);
    assert_eq!(refused(&fanuc("G0 G30 U0. W0.")), alone);
    assert_eq!(
        refused(&fanuc("G30.1")),
        "Line 5: G30.1 is not a command it reads."
    );
    assert_eq!(
        refused(&fanuc("G30 U0. W0.").replace("G0 X20. Z2.", "G0 X20.")),
        "Line 9: the move after G30 must write both X and Z."
    );
    assert_eq!(
        refused("%\nO1000\nG21 G18 G40 G98\nG54\nG17\nG12.1\nG30 U0. W0.\n"),
        "Line 7: G30 in polar coordinate interpolation."
    );

    let lcnc = |g30: &str| {
        format!(
            "%\nG21 G18 G7 G90 G91.1 G40 G80 G95\nG54\n{g30}\nT1 M6 G43\nG96 D3000 S200 M3\nG0 X20. Z2.\nG1 Z-10. F0.1\n{g30}\nM5\nM2\n%\n"
        )
    };
    let read = |text: &str| check_program_as(text, &MillTurn::default(), Control::LinuxCnc);
    read(&lcnc("G30")).unwrap();
    let refused = |text: &str| read(text).unwrap_err().message;
    assert_eq!(
        refused(&lcnc("G30 U0. W0.")),
        "Line 4: G30 stands alone on this control, where U and W are axes."
    );
    assert_eq!(
        refused(&lcnc("G30 X100.")),
        "Line 4: G30 goes to the tool change position here: no X or Z with it."
    );
    assert_eq!(
        refused(&lcnc("G30 Z0.")),
        "Line 4: G30 goes to the tool change position here: no X or Z with it."
    );
    assert_eq!(
        refused(&lcnc("G30 P2")),
        "Line 4: G30 goes to the tool change position here: nothing else in its block."
    );
    assert_eq!(
        refused(&lcnc("G30.1")),
        "Line 4: G30.1 is not a command it reads on this control."
    );
    assert_eq!(
        refused(&lcnc("G30").replace("G0 X20. Z2.", "G0 Z2.")),
        "Line 7: the move after G30 must write both X and Z."
    );
}

// ---------------------------------------------------------------------------
// LinuxCNC with a remapped T word (mitcad#2804).

/// The plain LinuxCNC program with its tool changes and tool list as a
/// remapped T word writes them: the turning tool (station 1, no offset
/// number of its own) as `turning`, the threading tool (station 3 on
/// offset 13) as `threading`, the T word alone: no M6, no G43.
fn as_remapped(plain: &str, turning: &str, threading: &str) -> String {
    plain
        .replace("(T1 TURNING TOOL)", &format!("({turning} TURNING TOOL)"))
        .replace(
            "(T3 H13 THREADING TOOL)",
            &format!("({threading} THREADING TOOL)"),
        )
        .replace("T1 M6 G43\n", &format!("{turning}\n"))
        .replace("T3 M6 G43 H13\n", &format!("{threading}\n"))
}

/// Both orders of a remapped T word: listed after `linuxcnc_turning`,
/// the same program as LinuxCNC's with each tool change the T word in its
/// order and no G43 (whatever the tool length offset setting says), the
/// tools listed by the same word, unequal station and offset numbers told
/// apart (`T0313` against `T1303`), read back move for move as the plain
/// program; G30 to the tool change position, mist and the refusals as
/// LinuxCNC's, naming the dialect.
#[test]
fn a_remapped_t_word_in_either_order() {
    let ids: Vec<&str> = turning_dialects().iter().map(|d| d.id()).collect();
    assert_eq!(
        ids,
        [
            "fanuc_turning",
            "linuxcnc_turning",
            "linuxcnc_turning_t_station_offset",
            "linuxcnc_turning_t_offset_station"
        ]
    );
    let settings = PostSettings::default();
    let program = reference();
    let plain = turning_post(&program, &LinuxCncTurning, &settings).unwrap();
    let mut g30 = reference();
    g30.change_g30 = true;
    let plain_g30 = turning_post(&g30, &LinuxCncTurning, &settings).unwrap();
    let cases = [
        (
            TRemap::StationOffset,
            "linuxcnc_turning_t_station_offset",
            "LinuxCNC (turning, T remap: station, offset)",
            "T0313",
        ),
        (
            TRemap::OffsetStation,
            "linuxcnc_turning_t_offset_station",
            "LinuxCNC (turning, T remap: offset, station)",
            "T1303",
        ),
    ];
    for (order, id, label, threading) in cases {
        let dialect = turning_dialect(id).expect("the remapped T dialect");
        assert_eq!(dialect.label(), label);
        assert_eq!(dialect.extension(), "ngc");
        assert_eq!(dialect.control(), Control::LinuxCnc);
        let remap = LinuxCncTurningRemappedT(order);
        assert_eq!(remap.id(), id);
        let text = turning_post(&program, &remap, &settings).unwrap();
        let expected = as_remapped(&plain, "T0101", threading);
        assert_ne!(expected, plain);
        assert_eq!(text, expected, "{id}");
        assert!(!text.contains("G43") && !text.contains("M6"), "{text}");
        assert!(
            text.contains(&format!("({threading} THREADING TOOL)")),
            "{text}"
        );
        assert!(
            text.contains(&format!("M9\nG0 X100. Z100.\n{threading}\nG97 S796 M3\n")),
            "{text}"
        );
        // The same moves read back as the plain dialect's.
        let read = check_program_as(&text, &MillTurn::default(), Control::LinuxCnc).unwrap();
        let read_plain = check_program_as(&plain, &MillTurn::default(), Control::LinuxCnc).unwrap();
        assert_eq!(read.moves.len(), read_plain.moves.len());
        for (a, b) in read.moves.iter().zip(&read_plain.moves) {
            assert!(same(&a.motion, &b.motion), "line {}", a.line);
        }
        assert_eq!(read.css_lines, read_plain.css_lines);
        // The tool length offset setting does not change it: the remap
        // applies the offsets.
        let off = PostSettings {
            tool_length_offset: Some(false),
            ..PostSettings::default()
        };
        assert_eq!(turning_post(&program, &remap, &off).unwrap(), text);
        // G30 to the tool change position as LinuxCNC's: `G30` alone.
        let text = turning_post(&g30, &remap, &settings).unwrap();
        assert_eq!(text, as_remapped(&plain_g30, "T0101", threading));
        assert!(text.contains("(FACE)\nG30\nT0101\n"), "{text}");
        assert!(text.contains(&format!("M9\nG30\n{threading}\n")), "{text}");
        assert!(text.ends_with("M9\nG30\nM5\nG97\nM2\n%\n"), "{text}");
        check_program_as(&text, &MillTurn::default(), Control::LinuxCnc).unwrap();
        // Mist is M7; air blast and the sub-spindle refused, naming it.
        let mut mist = reference();
        mist.operations[0].coolant = Coolant::Mist;
        let text = turning_post(&mist, &remap, &settings).unwrap();
        assert!(text.contains("G96 D3000 S200 M3\nM7\n"), "{text}");
        let mut air = reference();
        air.operations[0].coolant = Coolant::Air;
        assert_eq!(
            turning_post(&air, &remap, &settings).unwrap_err().message,
            format!("{label} has flood and mist coolant here, no air blast.")
        );
        let mut back = reference();
        back.operations.truncate(2);
        back.operations[1].name = "Back face".into();
        back.operations[1].sub = true;
        back.hand_over = Some(HandOver {
            grip_z: -30.0,
            withdraw: 5.0,
            rpm: 500.0,
            feed: 1000.0,
            work_offset: 2,
            back_z: -20.0,
        });
        assert_eq!(
            turning_post(&back, &remap, &settings).unwrap_err().message,
            format!("Back face: {label} has no sub-spindle here.")
        );
    }
    // The stock dialects' tool changes stay as they were.
    assert!(plain.contains("T1 M6 G43\n") && plain.contains("T3 M6 G43 H13\n"));
    let fanuc = turning_post(&program, &FanucTurning, &settings).unwrap();
    assert!(
        fanuc.contains("\nT0101\n") && fanuc.contains("\nT0313\n"),
        "{fanuc}"
    );
}

/// A remapped T word holds two digits each: a station or an offset number
/// outside 1 to 99 is refused in words before anything is written; a tool
/// without an offset number of its own takes its station's.
#[test]
fn a_remapped_t_word_refuses_numbers_it_cannot_hold() {
    for order in [TRemap::StationOffset, TRemap::OffsetStation] {
        let remap = LinuxCncTurningRemappedT(order);
        let why = "the tool's turret station and offset number must each be from 1 to 99 to \
                   fit the remapped T word.";
        let with =
            |number: u32, offset: u32| tool(number, offset, "Tool", TurningToolKind::Turning);
        assert_eq!(remap.tool_refusal(&with(1, 0)), None);
        assert_eq!(remap.tool_refusal(&with(99, 99)), None);
        assert_eq!(remap.tool_refusal(&with(100, 0)).as_deref(), Some(why));
        assert_eq!(remap.tool_refusal(&with(3, 100)).as_deref(), Some(why));
        assert_eq!(remap.tool_refusal(&with(0, 5)).as_deref(), Some(why));
        assert_eq!(remap.t_word(&with(12, 0)), "T1212");
        assert_eq!(
            remap.t_word(&with(7, 45)),
            match order {
                TRemap::StationOffset => "T0745",
                TRemap::OffsetStation => "T4507",
            }
        );
        // The post refuses them before writing.
        let mut program = reference();
        program.operations[3].tool.offset = 100;
        let e = turning_post(&program, &remap, &PostSettings::default()).unwrap_err();
        assert_eq!(e.message, "Tool 3's offset number must be from 1 to 99.");
        let mut program = reference();
        program.operations[3].tool.number = 100;
        let e = turning_post(&program, &remap, &PostSettings::default()).unwrap_err();
        assert_eq!(e.message, "A turret station must be from 1 to 99.");
    }
    // The stock dialects have no such refusal of their own.
    let big = tool(3, 99, "Tool", TurningToolKind::Turning);
    assert_eq!(LinuxCncTurning.tool_refusal(&big), None);
    assert_eq!(FanucTurning.tool_refusal(&big), None);
}
