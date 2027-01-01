// SPDX-License-Identifier: MIT
//! Milling posts of the user's own (mitcad#2838): a copy writes as the
//! dialect it was copied from for every changer, the options and the
//! units; a copy saved earlier keeps writing what it wrote when the
//! dialect changes; explicit edits change what they say; what does not
//! hold together is refused in words; and the changed lines of two
//! programs. The turning copies: `turning/my_post_tests.rs`.

use serde_json::json;

use super::*;
use crate::gcode::ToolWord;
use crate::machine::{Bounds, MacroChanger, RackSlot, Spindle, ToolChanger};
use crate::post::{
    Grbl, Job, Output, PostProcessor, PostSettings, ToolChange, Units, dialect, dialects, post,
};
use crate::program::{Coolant, Program, ProgramOp, SpindleDirection};
use crate::tool::Tool;
use crate::toolpath::{CycleKind, Move, Toolpath};
use crate::{CamError, Machine};

/// Two operations: a circle cut with tool 1 and a hole with tool 2 under
/// `coolant`.
fn program(coolant: Coolant) -> Program {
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
                Move::Rapid {
                    to: [10.0, 0.0, 15.0],
                },
            ],
            ..Toolpath::default()
        },
        notes: String::new(),
    });
    p.operations.push(ProgramOp {
        copy: None,
        name: "Drill (5 mm)".into(),
        tool: Tool::flat_end_mill(2, 3.0),
        spindle_rpm: 10000.0,
        spindle: SpindleDirection::Cw,
        coolant,
        toolpath: Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [5.0, 5.0, 2.0],
                },
                Move::Line {
                    to: [5.0, 5.0, -5.125],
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
        max_feed_z: None,
        acceleration_z: None,
    }
}

/// The machines the copies are posted for: none, a manual change, the
/// controller's changer, a rack with a slot for tool 1 only (tool 2 by
/// hand: the post's pause).
fn machines() -> Vec<Option<Machine>> {
    let rack = ToolChanger::Macro(MacroChanger {
        slots: vec![RackSlot {
            tool: 1,
            position: [20.0, 780.0, -90.0],
        }],
        safe_z: -5.0,
        unload: vec!["G53 G0 X{x} Y{y}".into()],
        load: vec!["G53 G0 X{x} Y{y}".into(), "M65 P0 (clamp {name})".into()],
    });
    vec![
        None,
        Some(machine(ToolChanger::Manual)),
        Some(machine(ToolChanger::Controller)),
        Some(machine(rack)),
    ]
}

/// The setups' options the copies are posted with.
fn options() -> Vec<PostSettings> {
    vec![
        PostSettings::default(),
        PostSettings {
            units: Units::Inches,
            line_numbers: true,
            ..PostSettings::default()
        },
        PostSettings {
            comments: false,
            tool_length_offset: Some(true),
            ..PostSettings::default()
        },
        PostSettings {
            arcs: false,
            arc_tolerance: 0.05,
            canned_cycles: true,
            tool_length_offset: Some(false),
            ..PostSettings::default()
        },
    ]
}

fn copy_of(id: &str) -> MillTemplate {
    MyPost::from_builtin(id, "")
        .unwrap_or_else(|e| panic!("{id}: {e}"))
        .milling
        .expect("a milling post")
}

/// A program as a result both posts can be compared by: the text, or that
/// it was refused.
fn outcome(r: Result<String, CamError>) -> Result<String, ()> {
    r.map_err(|_| ())
}

#[test]
fn every_copy_writes_as_its_dialect() {
    let copied: Vec<&str> = dialects()
        .iter()
        .map(|d| d.id())
        .filter(|id| MyPost::from_builtin(id, "").is_ok())
        .collect();
    // Every milling dialect, MillenniumOS and Estlcam too (mitcad#2880),
    // MASSO G3 with its dwell in milliseconds (mitcad#5414), RichAuto DSP
    // with what it refuses (inches, a second tool by hand; mitcad#6457),
    // but the
    // classic Haas control's (mitcad#2901): its moves across in X
    // and Y together as G1 and its dwell's decimal point are more than a
    // post of your own holds.
    assert_eq!(
        copied,
        dialects()
            .iter()
            .map(|d| d.id())
            .filter(|id| *id != "haas_pre_ngc")
            .collect::<Vec<_>>()
    );
    assert_eq!(
        MyPost::from_builtin("haas_pre_ngc", "").unwrap_err(),
        "MitCad cannot yet copy the post for Haas pre-NGC into a post of your own: it writes \
         more of its program than a post of your own holds."
    );
    assert_eq!(
        copied,
        [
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
            "masso",
            "richauto_dsp",
            "twotrees_ttc6050",
            "centroid"
        ]
    );
    // The options, and probing the work zero (MillenniumOS' G6600).
    let mut settings_list = options();
    for units in [Units::Millimetres, Units::Inches] {
        settings_list.push(PostSettings {
            units,
            probe_work_zero: true,
            ..PostSettings::default()
        });
    }
    settings_list.push(PostSettings {
        probe_work_zero: true,
        comments: false,
        line_numbers: true,
        ..PostSettings::default()
    });
    // The next tool selected ahead of its change, off and asked for
    // (mitcad#3014: LinuxCNC's, refused by the others).
    for preload in [false, true] {
        settings_list.push(PostSettings {
            preload_next_tool: Some(preload),
            ..PostSettings::default()
        });
    }
    for id in copied {
        let builtin = dialect(id).unwrap();
        let copy = copy_of(id);
        assert_eq!(copy.extension, builtin.extension(), "{id}");
        // A copy saved and read back writes as the copy.
        let saved = serde_json::to_string(&MyPost::from_builtin(id, "").unwrap()).unwrap();
        assert_eq!(
            MyPost::parse_text(&saved).unwrap().milling.unwrap(),
            copy,
            "{id}"
        );
        for coolant in [Coolant::Flood, Coolant::Mist, Coolant::Air] {
            for machine in machines() {
                for settings in &settings_list {
                    // G54, and another work offset (Estlcam has one work
                    // zero).
                    for work_offset in [1, 3] {
                        let mut p = program(coolant);
                        p.work_offset = work_offset;
                        let expected =
                            outcome(post(&p, builtin.as_ref(), settings, machine.as_ref()));
                        let got = outcome(post_milling(&p, &copy, settings, machine.as_ref()));
                        assert_eq!(
                            got,
                            expected,
                            "{id}, {coolant:?}, {settings:?}, G{}, {:?}",
                            53 + work_offset,
                            machine.as_ref().map(|m| &m.tool_changer)
                        );
                    }
                }
            }
        }
    }
    // Centroid CNC12: the machine's Tool Change Height, a pattern's copy in a
    // work offset of its own, tapping, and a tool number, also a rack's, that
    // the control's library does not have.
    let builtin = dialect("centroid").unwrap();
    let copy = copy_of("centroid");
    let mut cases = 0;
    for machine in machines().into_iter().flatten() {
        for (change_z, mm, inch) in [(None, "0", "0"), (Some(-2.0), "-2", "-0.0787")] {
            let mut machine = machine.clone();
            machine.tool_change_z = change_z;
            machine.park = None;
            for settings in options() {
                let up = if settings.units == Units::Inches {
                    format!("G53 G0 Z{inch}\n")
                } else {
                    format!("G53 G0 Z{mm}\n")
                };
                for p in centroid_programs() {
                    let expected = outcome(post(&p, builtin.as_ref(), &settings, Some(&machine)));
                    let got = outcome(post_milling(&p, &copy, &settings, Some(&machine)));
                    assert_eq!(got, expected, "{}, {settings:?}, {machine:?}", p.name);
                    if let Ok(text) = got {
                        assert!(text.contains(&up), "{up}{text}");
                        cases += 1;
                    }
                }
            }
        }
    }
    // The pattern and both taps on every machine, with every option.
    assert!(cases >= 3 * 2 * 4 * 3, "{cases}");
}

/// The shared program with a copy of its contour in G56, a rigid left-hand
/// tap, a floating right-hand one with a dwell, and tool 201.
fn centroid_programs() -> Vec<Program> {
    use crate::ops::drill::{DrillOp, Tapping, drill};
    use crate::ops::{Depths, Heights};
    let mut pattern = program(Coolant::Mist);
    pattern.name = "Pattern".into();
    let mut second = pattern.operations[0].clone();
    second.name = "Contour 1 copy".into();
    second.toolpath = crate::pattern::shifted(&second.toolpath, [40.0, 0.0]);
    second.copy = Some(crate::pattern::ProgramCopy {
        work_offset: 3,
        shift: [40.0, 0.0],
    });
    pattern.operations.insert(1, second);
    let tapped = |left_hand: bool, rigid: bool| {
        let mut p = program(Coolant::Off);
        p.name = format!("Tap, left {left_hand}, rigid {rigid}");
        let op = &mut p.operations[1];
        op.spindle_rpm = 300.0;
        op.spindle = if left_hand {
            SpindleDirection::Ccw
        } else {
            SpindleDirection::Cw
        };
        let hole = DrillOp {
            points: vec![[10.0, 0.0], [30.0, 0.0]],
            depths: Depths {
                top: 0.0,
                bottom: -12.0,
                step_down: 3.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            peck: false,
            chip_break: false,
            canned_cycle: true,
            cutting: crate::tool::Cutting {
                spindle_rpm: 300.0,
                feed: 200.0,
                plunge_feed: 150.0,
                ramp_feed: None,
            },
            dwell: if rigid { 0.0 } else { 0.3 },
            peck_reduction: 0.0,
            min_peck: 0.0,
            order: Default::default(),
            tap: Some(Tapping {
                pitch: 1.25,
                left_hand,
                rigid,
            }),
            bore: None,
        };
        op.toolpath = drill(&hole, &op.tool).unwrap();
        p
    };
    let mut numbered = program(Coolant::Off);
    numbered.name = "Tool 201".into();
    numbered.operations[1].tool.number = 201;
    vec![pattern, tapped(true, true), tapped(false, false), numbered]
}

#[test]
fn a_change_height_stands_on_a_g53_line_and_dwell_limits_run_upwards() {
    let mut copy = copy_of("centroid");
    copy.first_retract = vec!["G0 Z{change_z}".into()];
    let e = copy.validate().unwrap_err();
    assert!(e.contains("start that line with G53"), "{e}");
    let mut copy = copy_of("centroid");
    copy.dwell_limits = Some([5.0, 0.01]);
    let e = copy.validate().unwrap_err();
    assert!(e.contains("from the shortest to the longest"), "{e}");
}

/// The MillenniumOS and Estlcam copies (mitcad#2880) in exact G-code:
/// the tool table and the probing in the header, the notices by the units
/// written even with comments off, the one work zero refused in words.
#[test]
fn the_millenniumos_and_estlcam_copies_write_their_own_parts() {
    let millennium = copy_of("millenniumos");
    let probe = PostSettings {
        probe_work_zero: true,
        ..PostSettings::default()
    };
    let mut p = program(Coolant::Air);
    p.operations[0].tool.name = "6 mm \"flat\" end mill".into();
    p.work_offset = 2;
    let text = post_milling(&p, &millennium, &probe, None).unwrap();
    assert!(
        text.contains(
            "\nG90 G21 G94\nM4000 P1 R3 S\"6 mm \"\"flat\"\" end mill\"\nM4000 P2 R1.5 \
             S\"3 mm flat end mill\"\nG28\n; Probe the work zero\nG6600 W2\nG55\n"
        ),
        "{text}"
    );
    assert!(text.contains("\nM3.9 S18000\n"), "{text}");
    assert!(text.contains("\nM7.1\n"), "{text}");
    assert!(text.ends_with("\nG0 Z15\nM5.9\nM9\nG27\nM0\n"), "{text}");
    // Without probing: no G6600.
    let plain = post_milling(&p, &millennium, &PostSettings::default(), None).unwrap();
    assert!(plain.contains("\nG28\nG55\n"), "{plain}");
    // A copy without the probing's lines refuses the setup's probing.
    let mut without = millennium.clone();
    without.probe.clear();
    let e = post_milling(&p, &without, &probe, None).unwrap_err();
    assert_eq!(
        e.message,
        "This post has no command for probing the work zero."
    );

    let estlcam = copy_of("estlcam");
    let inches = PostSettings {
        units: Units::Inches,
        comments: false,
        ..PostSettings::default()
    };
    let text = post_milling(&program(Coolant::Flood), &estlcam, &inches, None).unwrap();
    assert!(
        text.contains(
            "\n(Units: inches, feeds in inches per minute.)\n(Set Estlcam to these units before \
             running it.)\nG20\n"
        ),
        "{text}"
    );
    assert!(text.contains("\nM06\n"), "{text}");
    assert!(!text.contains("(Change to tool"), "{text}");
    let mut p = program(Coolant::Flood);
    p.work_offset = 2;
    let e = post_milling(&p, &estlcam, &PostSettings::default(), None).unwrap_err();
    assert_eq!(
        e.message,
        "This post has one work zero, set in its controller; choose G54 as the setup's work \
         offset."
    );
    // The other copies' files do not name the new settings, so that they
    // stay as they were written.
    let grbl = serde_json::to_value(MyPost::from_builtin("grbl", "").unwrap()).unwrap();
    for key in [
        "tool_table",
        "probe",
        "one_work_zero",
        "notices_mm",
        "notices_inch",
    ] {
        assert!(grbl["milling"].get(key).is_none(), "{key}");
    }
}

/// grbl as it would write after a revision of its post: the end M2 in
/// place of M30, a stop before every tool change.
struct RevisedGrbl;

impl PostProcessor for RevisedGrbl {
    fn id(&self) -> &'static str {
        "grbl"
    }
    fn label(&self) -> &'static str {
        "grbl"
    }
    fn stream_commands(&self) -> &'static str {
        Grbl.stream_commands()
    }
    fn coolant(&self, out: &mut Output, coolant: Coolant) -> Result<(), CamError> {
        Grbl.coolant(out, coolant)
    }
    fn header(&self, out: &mut Output, job: &Job) -> Result<(), CamError> {
        Grbl.header(out, job)
    }
    fn footer(&self, out: &mut Output, _job: &Job) {
        out.line("M2");
    }
    fn tool_change(&self, out: &mut Output, change: &ToolChange) -> Result<(), CamError> {
        out.line("M0");
        Grbl.tool_change(out, change)
    }
    fn length_offset(&self, out: &mut Output, tool: &Tool) -> Result<(), CamError> {
        Grbl.length_offset(out, tool)
    }
}

#[test]
fn a_saved_copy_keeps_writing_what_it_wrote_when_its_dialect_changes() {
    // Saved as a file, read back as a later MitCad reads it.
    let saved = serde_json::to_string_pretty(&MyPost::from_builtin("grbl", "Router grbl").unwrap())
        .unwrap();
    let copy = MyPost::parse_text(&saved).unwrap();
    assert_eq!(copy.name, "Router grbl");
    assert_eq!(copy.base, "grbl");
    let copy = copy.milling.unwrap();
    for machine in machines() {
        for settings in options() {
            let p = program(Coolant::Flood);
            let before = post(&p, &Grbl, &settings, machine.as_ref()).unwrap();
            let revised = post(&p, &RevisedGrbl, &settings, machine.as_ref()).unwrap();
            let mine = post_milling(&p, &copy, &settings, machine.as_ref()).unwrap();
            assert_ne!(revised, before);
            assert_eq!(mine, before);
        }
    }
}

/// A grbl copy as revision 1 saved it, with the user's edits: a header
/// line of its own, the move to G30 before a tool change, its own manual
/// change, M2 at the end and a tape mark after it, line numbers from 100
/// by 5, three decimals in inches and a point in every number.
const EDITED: &str = r#"{
  "format": "mitcad-cam-post",
  "revision": 1,
  "version": 4,
  "name": "Shop grbl",
  "base": "grbl",
  "milling": {
    "extension": "gc",
    "comment_style": "parentheses",
    "realtime_commands": true,
    "arcs": true,
    "full_circles": true,
    "canned_cycles": "none",
    "tool_length_offset": false,
    "tool_numbers": null,
    "start": [],
    "header": ["G90 G94 G17 G40", "{units}", "{work_offset}", "(Program {program})"],
    "tool_change": ["T{tool} M6"],
    "manual_first": ["(Tool {tool}: {name})"],
    "manual_change": ["(Load T{tool}: {name})", "M0 (wait)"],
    "change_position": {"kind": "g30"},
    "length_offset": ["G43.1 Z{length}"],
    "pause": ["({message})", "M0"],
    "spindle_cw": "S{rpm} M3",
    "spindle_ccw": "S{rpm} M4",
    "spindle_off": ["M5"],
    "spindle_waits": false,
    "coolant_off": "M9",
    "flood": "M8",
    "mist": null,
    "air": null,
    "dwell": "G4 P{seconds}",
    "park": ["G53 G0 Z{z}", "G53 G0 X{x} Y{y}"],
    "program_end": ["M2"],
    "footer": ["%"],
    "comments": null,
    "line_numbers": true,
    "line_number_start": 100,
    "line_number_step": 5,
    "numbers": {"length_mm": 3, "length_inch": 3, "feed_mm": 1, "feed_inch": 2, "point": true}
  }
}"#;

#[test]
fn a_copy_writes_the_edits_it_holds() {
    let post = MyPost::parse_text(EDITED).unwrap();
    assert_eq!(post.version, 4);
    assert_eq!(post.extension(), "gc");
    let copy = post.milling.unwrap();
    let text = post_milling(
        &program(Coolant::Flood),
        &copy,
        &PostSettings::default(),
        None,
    )
    .unwrap();
    let expected = "\
(WARNING: MitCad CAM is highly experimental.)
(Treat this machine code with caution. Check every toolpath)
(in a simulator, then run it first without stock, at a low)
(feed, with a hand on the emergency stop, before cutting.)
(Bracket)
(T1 6 mm flat end mill, D6 mm)
(T2 3 mm flat end mill, D3 mm)
N100 G90 G94 G17 G40
N105 G21
N110 G54
(Program Bracket)
N115 G0 Z15.
(Contour 1)
(Tool 1: 6 mm flat end mill)
N120 G0 Z15.
N125 S18000 M3
N130 G0 X10. Y0.
N135 G0 Z5.
N140 G1 Z-2. F300.
N145 G3 X-10. Y0. I-10. J0. F1000.
N150 G3 X10. Y0. I10. J0.
N155 G0 Z15.
(Drill [5 mm])
N160 M5
N165 G30
(Load T2: 3 mm flat end mill)
N170 M0 (wait)
N175 G0 Z15.
N180 S10000 M3
N185 M8
N190 G0 X5. Y5.
N195 G0 Z2.
N200 G1 Z-5.125 F200.
N205 G0 Z15.
N210 M5
N215 M9
N220 M2
%
";
    assert_eq!(text, expected);
    // Inches with three decimals; comments off take the one inside a line
    // too.
    let inches = post_milling(
        &program(Coolant::Flood),
        &copy,
        &PostSettings {
            units: Units::Inches,
            comments: false,
            ..PostSettings::default()
        },
        None,
    )
    .unwrap();
    assert!(inches.contains("N200 G1 Z-0.202 F7.87\n"), "{inches}");
    assert!(inches.contains("N170 M0\n"), "{inches}");
    assert!(!inches.contains("(Load"), "{inches}");
    // The notice that CAM is highly experimental stays, comments or not.
    assert!(inches.starts_with("(WARNING: MitCad CAM is highly experimental.)\n"));
}

#[test]
fn a_post_that_does_not_hold_together_is_refused_in_words() {
    let good: Value = serde_json::from_str(EDITED).unwrap();
    let with = |change: &dyn Fn(&mut Value)| {
        let mut value = good.clone();
        change(&mut value);
        MyPost::parse(&value).unwrap_err()
    };
    assert_eq!(
        with(&|v| v["revision"] = json!(POST_REVISION + 1)),
        "This post was saved by a newer MitCad, which writes programs in ways this MitCad \
         does not know: it refuses to post with it rather than write the program differently."
    );
    assert_eq!(
        with(&|v| v["milling"]["coolant_through_spindle"] = json!("M88")),
        "This post holds settings this MitCad does not know or cannot read: it refuses to post \
         with it rather than write the program differently."
    );
    assert_eq!(
        with(&|v| v["format"] = json!("mitcad-cam-machine")),
        "This is not a post of your own."
    );
    assert_eq!(
        with(&|v| v["milling"]["header"] = json!(["G90", "{spindle}"])),
        "A line of the post's header names a value in braces that this part does not have."
    );
    assert_eq!(
        with(&|v| v["milling"]["tool_change"] = json!(["T{tool M6"])),
        "A line of the post has a brace that is not closed. (tool change)"
    );
    assert_eq!(
        with(&|v| v["milling"]["program_end"] = json!(["M30 %"])),
        "A line of the post's program end has a tape mark (%), which only stands alone on a line."
    );
    assert_eq!(
        with(&|v| v["milling"]["footer"] = json!(["M30 \u{e9}"])),
        "A line of the post's footer has a character a controller does not read (only \
         printable ASCII, no tabs)."
    );
    assert_eq!(
        with(&|v| v["name"] = json!("  ")),
        "A post of your own needs a name of at most 120 characters."
    );
    assert_eq!(
        with(&|v| v["turning"] = json!({})),
        "This post holds settings this MitCad does not know or cannot read: it refuses to post \
         with it rather than write the program differently."
    );
}

#[test]
fn the_changed_lines_of_two_programs() {
    let old = "%\nG21\nT1 M6\nG0 Z15\nM30\n%\n";
    let new = "%\nG21\nG30\nT1 M6\nG0 Z15\nM2\n%\n";
    let c = compare_lines(old, new);
    assert_eq!(c.changed, 2);
    assert_eq!((c.removed, c.added), (1, 2));
    assert!(c.complete);
    assert_eq!(
        c.changes,
        [
            LineChange {
                old_line: 3,
                new_line: 3,
                old: vec![],
                new: vec!["G30".to_owned()],
            },
            LineChange {
                old_line: 5,
                new_line: 6,
                old: vec!["M30".to_owned()],
                new: vec!["M2".to_owned()],
            },
        ]
    );
    let same = compare_lines(old, old);
    assert_eq!(same.changed, 0);
    assert!(same.changes.is_empty());
    // More lines than are carried: the counts stay whole.
    let many_old: String = (0..3000).map(|i| format!("G1 X{i}\n")).collect();
    let many_new: String = (0..3000).map(|i| format!("G1 X{i}.5\n")).collect();
    let c = compare_lines(&many_old, &many_new);
    assert_eq!(c.changed, 3000);
    assert_eq!((c.removed, c.added), (3000, 3000));
    assert!(!c.complete);
    let carried: usize = c.changes.iter().map(|l| l.old.len() + l.new.len()).sum();
    assert_eq!(carried, super::compare::MAX_SHOWN);
}

/// The next tool selected ahead of its change (mitcad#3014): a new
/// LinuxCNC copy has the line (`T{tool}`) and writes it as the dialect
/// does; a copy saved before it has none, writes what it wrote and
/// refuses a setup that asks for it in words; the other copies' files do
/// not name it; its values are a tool change's.
#[test]
fn a_new_linuxcnc_copy_selects_the_next_tool_and_older_copies_keep_none() {
    let copy = copy_of("linuxcnc");
    assert_eq!(copy.preload, ["T{tool}"]);
    let controller = machine(ToolChanger::Controller);
    let p = program(Coolant::Flood);
    let text = post_milling(&p, &copy, &PostSettings::default(), Some(&controller)).unwrap();
    assert!(text.contains("\nT1 M6\nG43 H1\nT2\nS18000 M3\n"), "{text}");
    assert!(text.contains("\nT2 M6\nG43 H2\nS10000 M3\n"), "{text}");
    let off = PostSettings {
        preload_next_tool: Some(false),
        ..PostSettings::default()
    };
    let without = post_milling(&p, &copy, &off, Some(&controller)).unwrap();
    assert_eq!(without, text.replacen("\nG43 H1\nT2\n", "\nG43 H1\n", 1));
    // A copy saved before: its file has no such line.
    let mut saved = serde_json::to_value(MyPost::from_builtin("linuxcnc", "").unwrap()).unwrap();
    assert_eq!(saved["milling"]["preload"], json!(["T{tool}"]));
    saved["milling"].as_object_mut().unwrap().remove("preload");
    let older = MyPost::parse(&saved).unwrap().milling.unwrap();
    assert!(older.preload.is_empty());
    let older_text = post_milling(&p, &older, &PostSettings::default(), Some(&controller)).unwrap();
    assert_eq!(older_text, without);
    let ask = PostSettings {
        preload_next_tool: Some(true),
        ..PostSettings::default()
    };
    assert_eq!(
        post_milling(&p, &older, &ask, Some(&controller))
            .unwrap_err()
            .message,
        "This post has no command for selecting the next tool ahead of its change."
    );
    // Edited: the next tool's own values, in a comment too.
    let mut edited = copy.clone();
    edited.preload = vec!["(Next: {name})".into(), "T{tool}".into()];
    let named = post_milling(&p, &edited, &PostSettings::default(), Some(&controller)).unwrap();
    assert!(
        named.contains("\nG43 H1\n(Next: 3 mm flat end mill)\nT2\nS18000 M3\n"),
        "{named}"
    );
    // A value a tool change does not have is refused in words.
    edited.preload = vec!["T{tool} S{rpm}".into()];
    assert_eq!(
        edited.validate().unwrap_err(),
        "A line of the post's next tool names a value in braces that this part does not have."
    );
    // The other copies' files do not name it.
    for id in ["grbl", "mach3", "mach4", "estlcam", "carvera"] {
        let value = serde_json::to_value(MyPost::from_builtin(id, "").unwrap()).unwrap();
        assert!(value["milling"].get("preload").is_none(), "{id}");
    }
}

#[test]
fn a_new_linuxcnc_copy_starts_at_machine_zero_and_older_copies_write_as_before() {
    let p = program(Coolant::Off);
    let settings = PostSettings::default();
    let copy = MyPost::from_builtin("linuxcnc", "").unwrap();
    let mut saved = serde_json::to_value(&copy).unwrap();
    assert_eq!(saved["milling"]["first_retract"], json!(["G53 G0 Z0"]));
    let text = post_milling(&p, copy.milling.as_ref().unwrap(), &settings, None).unwrap();
    assert!(text.contains("\nG54\nG53 G0 Z0\n"), "{text}");
    // A copy saved before: no such line, and G49 in its header.
    let milling = saved["milling"].as_object_mut().unwrap();
    milling.remove("first_retract");
    milling["header"][0] = json!("G17 G90 G94 G40 G49 G80");
    let older = MyPost::parse(&saved).unwrap().milling.unwrap();
    let text = post_milling(&p, &older, &settings, None).unwrap();
    assert!(text.contains("G40 G49 G80\n"), "{text}");
    assert!(text.contains("\nG54\nG0 Z15\n"), "{text}");
    // It names no values.
    let mut edited = copy.milling.unwrap();
    edited.first_retract = vec!["G53 G0 Z{length}".into()];
    assert_eq!(
        edited.validate().unwrap_err(),
        "A line of the post's first move up names a value in braces that this part does not have."
    );
    for id in ["grbl", "grblhal", "estlcam", "carvera"] {
        let value = serde_json::to_value(MyPost::from_builtin(id, "").unwrap()).unwrap();
        assert!(value["milling"].get("first_retract").is_none(), "{id}");
    }
}

// No first move up, and the first tool's clearance (mitcad#4319).

/// A metric post as reported: the changer's `T M06`, then the length
/// offset at a clearance of 50.8 mm, written as a number (`before`).
fn reported_post() -> MillTemplate {
    let mut post = copy_of("mach3");
    post.first_retract = Vec::new();
    post.tool_change = vec!["T{tool} M06".into()];
    post.length_offset = vec!["G43 H{tool} Z50.8".into()];
    post
}

/// The reported post with the first move up disabled and the length
/// offset's height as `{clearance}`.
fn without_first_move_up() -> MillTemplate {
    let mut post = reported_post();
    post.first_retract_disabled = true;
    post.length_offset = vec!["G43 H{tool} Z{clearance}".into()];
    post.offset_clearance = Some(50.8);
    post
}

/// The reporter's metric example: with the first move up disabled the
/// program writes no move before the first tool change; the change, the
/// length offset at the clearance, the move across to the entry at that
/// height and the descent to the operation's entry height follow in this
/// order, without the two `G0 Z15` the post wrote before (before the
/// change and after the length offset). Later tool changes write what they
/// wrote; in inches the clearance is in inches; without a length offset
/// the first tool goes up to the safe height as before.
#[test]
fn a_disabled_first_move_up_keeps_the_first_tool_s_clearance_to_its_entry() {
    let changer = machine(ToolChanger::Controller);
    let p = program(Coolant::Off);
    let settings = PostSettings::default();
    let old = post_milling(&p, &reported_post(), &settings, Some(&changer)).unwrap();
    assert!(
        old.contains("\nG54\nG0 Z15\n(Contour 1)\nT1 M06\nG43 H1 Z50.8\nG0 Z15\nS18000 M3\n"),
        "{old}"
    );
    let post = without_first_move_up();
    let text = post_milling(&p, &post, &settings, Some(&changer)).unwrap();
    let start: Vec<&str> = text.lines().skip_while(|l| *l != "G54").take(9).collect();
    assert_eq!(
        start,
        [
            "G54",
            "(Contour 1)",
            "T1 M06",
            "G43 H1 Z50.8",
            "S18000 M3",
            "G4 P2.5",
            // Across at the clearance, then down to the entry height.
            "G0 X10 Y0",
            "G0 Z5",
            "G1 Z-2 F300",
        ],
        "{text}"
    );
    let across = text.find("\nG0 X10 Y0\n").unwrap();
    assert!(!text[..across].contains("G0 Z"), "{text}");
    assert!(!text[..across].contains("G53"), "{text}");
    // From the second tool change on, the program is the one written
    // before: up to the safe height after its length offset.
    let from_second = |t: &str| t[t.find("(Drill [5 mm])").unwrap()..].to_owned();
    assert_eq!(from_second(&text), from_second(&old));
    assert!(
        text.contains("\nT2 M06\nG43 H2 Z50.8\nG0 Z15\nS10000 M3\n"),
        "{text}"
    );
    // In inches: the same height in the program's units.
    let inches = PostSettings {
        units: Units::Inches,
        ..PostSettings::default()
    };
    let text = post_milling(&p, &post, &inches, Some(&changer)).unwrap();
    assert!(
        text.contains(
            "\nG54\n(Contour 1)\nT1 M06\nG43 H1 Z2\nS18000 M3\nG4 P2.5\nG0 X0.3937 Y0\nG0 Z0.1969\n"
        ),
        "{text}"
    );
    // No length offset written: no height to keep, up to the safe height
    // after the change; still no move before it.
    let no_offset = PostSettings {
        tool_length_offset: Some(false),
        ..PostSettings::default()
    };
    let text = post_milling(&p, &post, &no_offset, Some(&changer)).unwrap();
    assert!(
        text.contains("\nG54\n(Contour 1)\nT1 M06\nG0 Z15\nS18000 M3\n"),
        "{text}"
    );
    // Each choice alone: disabled with the safe height after the length
    // offset, or the clearance kept after a move up first.
    let mut disabled_only = reported_post();
    disabled_only.first_retract_disabled = true;
    let text = post_milling(&p, &disabled_only, &settings, Some(&changer)).unwrap();
    assert!(
        text.contains("\nG54\n(Contour 1)\nT1 M06\nG43 H1 Z50.8\nG0 Z15\nS18000 M3\n"),
        "{text}"
    );
    let mut clearance_only = without_first_move_up();
    clearance_only.first_retract_disabled = false;
    let text = post_milling(&p, &clearance_only, &settings, Some(&changer)).unwrap();
    assert!(
        text.contains("\nG54\nG0 Z15\n(Contour 1)\nT1 M06\nG43 H1 Z50.8\nS18000 M3\nG4 P2.5\nG0 X10 Y0\nG0 Z5\n"),
        "{text}"
    );
}

/// Both choices are saved and read back as they were; the disabled first
/// move up is stored apart from empty lines (the safe height), and copies
/// saved before (no such keys, or empty lines) write as before; what does
/// not hold together is refused in words.
#[test]
fn the_first_move_up_choices_are_kept_and_refused_when_they_do_not_hold_together() {
    let mut post = MyPost::from_builtin("mach3", "Router").unwrap();
    post.milling = Some(without_first_move_up());
    let saved = serde_json::to_value(&post).unwrap();
    assert_eq!(saved["milling"]["first_retract_disabled"], json!(true));
    assert_eq!(saved["milling"]["offset_clearance"], json!(50.8));
    assert_eq!(
        saved["milling"]["length_offset"],
        json!(["G43 H{tool} Z{clearance}"])
    );
    assert!(saved["milling"].get("first_retract").is_none());
    let text = serde_json::to_string_pretty(&saved).unwrap();
    assert_eq!(MyPost::parse_text(&text).unwrap(), post);
    // Off and none: the keys are left out, as in a copy saved before.
    let copy = serde_json::to_value(MyPost::from_builtin("mach3", "").unwrap()).unwrap();
    assert!(copy["milling"].get("first_retract_disabled").is_none());
    assert!(copy["milling"].get("offset_clearance").is_none());
    // A copy saved before with no first move up, or with empty lines: up to
    // the safe height before the first change.
    let p = program(Coolant::Off);
    let mut older = copy.clone();
    older["milling"]
        .as_object_mut()
        .unwrap()
        .remove("first_retract");
    let mut empty = copy;
    empty["milling"]["first_retract"] = json!([]);
    for value in [older, empty] {
        let milling = MyPost::parse(&value).unwrap().milling.unwrap();
        assert!(!milling.first_retract_disabled);
        assert_eq!(milling.offset_clearance, None);
        let text = post_milling(&p, &milling, &PostSettings::default(), None).unwrap();
        assert!(
            text.contains("\nG54\nG0 Z15\n(Contour 1)\nT1 M6\nG43 H1\nG0 Z15\n"),
            "{text}"
        );
    }
    // Disabled with lines of its own.
    let mut both = without_first_move_up();
    both.first_retract = vec!["G53 G0 Z0".into()];
    assert_eq!(
        both.validate().unwrap_err(),
        "The post's first move up is disabled but has lines: clear its lines or turn Disabled off."
    );
    // {clearance} without a height, or where the length offset is not.
    let mut unset = without_first_move_up();
    unset.offset_clearance = None;
    assert_eq!(
        unset.validate().unwrap_err(),
        "A line of the post's tool length offset names a value in braces that this part does not \
         have."
    );
    let mut elsewhere = without_first_move_up();
    elsewhere.tool_change = vec!["T{tool} M06 Z{clearance}".into()];
    assert_eq!(
        elsewhere.validate().unwrap_err(),
        "A line of the post's tool change names a value in braces that this part does not have."
    );
    // A height its length offset does not go to (a number, or in a comment).
    let not_named = "The post's length offset height is where its tool length offset takes the \
                     tool: name {clearance} in a code line of the tool length offset.";
    for lines in [
        vec!["G43 H{tool} Z50.8"],
        vec!["(Up to {clearance})", "G43 H{tool}"],
    ] {
        let mut edited = without_first_move_up();
        edited.length_offset = lines.iter().map(|l| (*l).to_owned()).collect();
        assert_eq!(edited.validate().unwrap_err(), not_named, "{lines:?}");
    }
    let mut endless = without_first_move_up();
    endless.offset_clearance = Some(f64::INFINITY);
    assert_eq!(
        endless.validate().unwrap_err(),
        "The post's length offset height must be a number."
    );
}

/// What T alone does (mitcad#6883): as the dialect the post was copied from
/// says, else as the post's own tool change does.
#[test]
fn a_copy_knows_whether_t_alone_changes_the_tool() {
    let p = program(Coolant::Off);
    let word = |post: &MillTemplate, base: &str| {
        post_milling_with_lines(
            &p,
            post,
            base,
            &PostSettings::default(),
            Some(&machine(ToolChanger::Controller)),
        )
        .unwrap_or_else(|e| panic!("{base}: {e}"))
        .tool_word
    };
    for d in dialects() {
        let id = d.id();
        // (Nor a post that writes no tool change at all, mitcad#8002.)
        if MyPost::from_builtin(id, "").is_err() || !d.takes_tool_changers() {
            continue;
        }
        assert_eq!(word(&copy_of(id), id), d.tool_word(), "{id}");
        // By its own lines alone, as when its base is not known here.
        assert_eq!(
            word(&copy_of(id), "") != ToolWord::Names,
            d.tool_word() != ToolWord::Names,
            "{id}"
        );
    }
    // The tool change edited: to T alone, to T and M06 on two lines, and
    // away from T on a controller that runs its macros on it.
    let edited = |id: &str, change: &[&str]| {
        let mut post = copy_of(id);
        post.tool_change = change.iter().map(|l| (*l).to_owned()).collect();
        word(&post, id)
    };
    assert_eq!(edited("grbl", &["T{tool} (M6)"]), ToolWord::Changes);
    assert_eq!(edited("grbl", &["T{tool}", "M06"]), ToolWord::Names);
    assert_eq!(
        edited("reprapfirmware", &["M98 P{tool}"]),
        ToolWord::RunsMacros
    );
}

/// The RichAuto DSP copy (mitcad#6457): the program of its dialect with a
/// helix, a whole turn and a dwell; what the controller does not take
/// refused in words; and each of the three settings an edit can turn off.
#[test]
fn the_richauto_dsp_copy_keeps_what_its_controller_does_not_take() {
    let copy = copy_of("richauto_dsp");
    assert!(copy.millimeters_only && copy.no_manual_change && copy.flat_arcs);
    assert_eq!(copy.dwell.as_deref(), Some("G04 P{milliseconds}"));
    let builtin = dialect("richauto_dsp").unwrap();
    let mut p = program(Coolant::Flood);
    let turn = |z: f64| Move::Arc {
        to: [10.0, 0.0, z],
        center: [0.0, 0.0],
        ccw: true,
        feed: 1000.0,
    };
    p.operations[0].toolpath.moves = vec![
        Move::Rapid {
            to: [10.0, 0.0, 5.0],
        },
        Move::Line {
            to: [10.0, 0.0, 0.0],
            feed: 300.0,
        },
        turn(-2.0),
        turn(-2.0),
        Move::Rapid {
            to: [10.0, 0.0, 15.0],
        },
    ];
    let m = machine(ToolChanger::Controller);
    let settings = PostSettings::default();
    let expected = post(&p, builtin.as_ref(), &settings, Some(&m)).unwrap();
    let got = post_milling(&p, &copy, &settings, Some(&m)).unwrap();
    assert_eq!(got, expected);
    assert!(got.contains("\nM03 S18000\nG04 P2500\n"), "{got}");
    // The turn at one height is two arcs, the one going down is lines.
    assert_eq!(got.matches("\nG3 ").count(), 2, "{got}");
    // Refused in words, as the dialect refuses them.
    let inches = PostSettings {
        units: Units::Inches,
        ..PostSettings::default()
    };
    assert_eq!(
        post_milling(&p, &copy, &inches, Some(&m))
            .unwrap_err()
            .message,
        "This post takes programs in millimeters only: choose Millimeters as the program's units."
    );
    let by_hand = machine(ToolChanger::Manual);
    assert_eq!(
        post_milling(&p, &copy, &settings, Some(&by_hand))
            .unwrap_err()
            .message,
        "This post cannot stop a program for a tool change by hand: post the operations of each \
         tool as a program of their own."
    );
    // Turned off, the copy writes them.
    let mut edited = copy.clone();
    edited.millimeters_only = false;
    edited.no_manual_change = false;
    edited.flat_arcs = false;
    edited.manual_change = vec!["M05".into(), "T{tool}".into()];
    let text = post_milling(&p, &edited, &inches, Some(&by_hand)).unwrap();
    assert!(text.contains("\nG90 G17\nG20\nG54\n"), "{text}");
    assert!(text.contains("\nT2\n"), "{text}");
    assert_eq!(text.matches("\nG3 ").count(), 4, "{text}");
    // The other copies' files do not name the settings.
    let grbl = serde_json::to_value(MyPost::from_builtin("grbl", "").unwrap()).unwrap();
    for key in ["millimeters_only", "no_manual_change", "flat_arcs"] {
        assert!(grbl["milling"].get(key).is_none(), "{key}");
    }
}

/// Two holes at (10, 0) and (30, 0), 12 deep, by a drilling or tapping cycle
/// of `kind` at 300 rpm: 150 mm/min, or a pitch of 1.25 mm. The cycles that
/// need one dwell for half a second, a floating tap for `dwell`.
fn holes(kind: CycleKind, rigid: bool, dwell: f64) -> Program {
    use crate::ops::drill::{BoreOut, DrillOp, Tapping, drill};
    use crate::ops::{Depths, Heights};
    let left_hand = kind == CycleKind::TapLeft;
    let op = DrillOp {
        points: vec![[10.0, 0.0], [30.0, 0.0]],
        depths: Depths {
            top: 0.0,
            bottom: -12.0,
            step_down: 3.0,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        peck: matches!(kind, CycleKind::Peck | CycleKind::ChipBreak),
        chip_break: kind == CycleKind::ChipBreak,
        canned_cycle: true,
        cutting: crate::tool::Cutting {
            spindle_rpm: 300.0,
            feed: 200.0,
            plunge_feed: 150.0,
            ramp_feed: None,
        },
        dwell: match kind {
            CycleKind::Dwell | CycleKind::BoreDwell => 0.5,
            _ if kind.taps() => dwell,
            _ => 0.0,
        },
        peck_reduction: 0.0,
        min_peck: 0.0,
        order: Default::default(),
        tap: kind.taps().then_some(Tapping {
            pitch: 1.25,
            left_hand,
            rigid,
        }),
        bore: matches!(kind, CycleKind::Ream | CycleKind::BoreDwell).then_some(BoreOut::Feed),
    };
    let tool = Tool::flat_end_mill(7, 6.8);
    let mut p = Program::new("Holes", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Holes 1".into(),
        tool: tool.clone(),
        spindle_rpm: 300.0,
        spindle: if left_hand {
            SpindleDirection::Ccw
        } else {
            SpindleDirection::Cw
        },
        coolant: Coolant::Off,
        toolpath: drill(&op, &tool).unwrap(),
        notes: String::new(),
    });
    assert_eq!(p.operations[0].toolpath.cycles[0].kind, kind);
    p
}

/// The programs of every cycle: the drilling ones, and both hands of a tap,
/// floating with and without a dwell, and rigid.
fn cycle_programs() -> Vec<Program> {
    let mut programs: Vec<Program> = [
        CycleKind::Drill,
        CycleKind::Dwell,
        CycleKind::Peck,
        CycleKind::ChipBreak,
        CycleKind::Ream,
        CycleKind::BoreDwell,
    ]
    .into_iter()
    .map(|kind| holes(kind, false, 0.0))
    .collect();
    for kind in [CycleKind::Tap, CycleKind::TapLeft] {
        for (rigid, dwell) in [(false, 0.0), (false, 0.3), (true, 0.0)] {
            programs.push(holes(kind, rigid, dwell));
        }
    }
    programs
}

fn with_cycles(units: Units) -> PostSettings {
    PostSettings {
        units,
        canned_cycles: true,
        ..PostSettings::default()
    }
}

fn texts(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| (*l).to_owned()).collect()
}

/// Every cycle (GitHub #1977): a new copy writes it as its dialect, or
/// refuses the tap its dialect refuses. A copy saved before its cycles had
/// lines writes them as it did and still refuses to tap, also when the
/// editor has filled its lines in.
#[test]
fn a_copy_writes_every_cycle_as_its_dialect_and_an_older_one_as_before() {
    let mut taps = Vec::new();
    for d in dialects() {
        let Ok(copy) = MyPost::from_builtin(d.id(), "") else {
            continue;
        };
        let mut saved = serde_json::to_value(&copy).unwrap();
        saved["revision"] = json!(1);
        for key in ["drilling", "tapping"] {
            saved["milling"].as_object_mut().unwrap().remove(key);
        }
        let older = MyPost::parse(&saved).unwrap();
        let opened = older.clone().completed();
        assert_eq!((older.revision, opened.revision), (1, POST_REVISION));
        let copy = copy.milling.unwrap();
        for settings in [
            with_cycles(Units::Millimetres),
            with_cycles(Units::Inches),
            PostSettings::default(),
        ] {
            for p in cycle_programs() {
                let c = &p.operations[0].toolpath.cycles[0];
                let expected = outcome(post(&p, d.as_ref(), &settings, None));
                let got = outcome(post_milling(&p, &copy, &settings, None));
                assert_eq!(got, expected, "{}, {settings:?}, {c:?}", d.id());
                let before = outcome(post_milling(
                    &p,
                    older.milling.as_ref().unwrap(),
                    &settings,
                    None,
                ));
                let now = outcome(post_milling(
                    &p,
                    opened.milling.as_ref().unwrap(),
                    &settings,
                    None,
                ));
                assert_eq!(now, before, "{}, {settings:?}, {c:?}", d.id());
                if c.kind.taps() {
                    assert!(before.is_err(), "{}", d.id());
                    if got.is_ok() && !taps.contains(&(d.id(), c.rigid)) {
                        taps.push((d.id(), c.rigid));
                    }
                } else if !matches!(c.kind, CycleKind::Ream | CycleKind::BoreDwell) {
                    assert_eq!(before, got, "{}, {settings:?}, {c:?}", d.id());
                }
            }
        }
    }
    taps.sort_unstable();
    assert_eq!(
        taps,
        [
            ("centroid", false),
            ("centroid", true),
            ("linuxcnc", false),
            ("linuxcnc", true),
            ("mach4", false)
        ]
    );
}

/// The edited lines of each drilling cycle, in the post's own style; a cycle
/// without a line is written out as its moves, and the feed after a line
/// without the plain F word is written again.
#[test]
fn a_copy_writes_its_own_drilling_lines() {
    let settings = with_cycles(Units::Millimetres);
    let mut copy = copy_of("grblhal");
    let lines = copy.drilling.as_mut().unwrap();
    lines.drill = texts(&["G181 X{x} Y{y} R{retract} Z{z} F{feed}"]);
    lines.dwell = texts(&["G182 X{x} Y{y} Z{z} R{retract} F{feed} H{dwell}"]);
    lines.peck = texts(&["G183 Z{z} R{retract} D{peck} F{feed}", "X{x} Y{y} D{peck}"]);
    lines.chip_break = texts(&["G173 X{x} Y{y} Z{z} D{peck} F{feed}"]);
    let mut per_hole = copy.clone();
    per_hole.canned_cycles = CycleMark::PerHole;
    for (kind, modal, whole) in [
        (
            CycleKind::Drill,
            "G98 G181 X10 Y0 R2 Z-12 F150\nX30 Y0\nG80\n",
            "G181 X10 Y0 R2 Z-12 F150\nG0 Z10\nG0 X30 Y0\nG181 X30 Y0 R2 Z-12 F150\nG0 Z10\n",
        ),
        (
            CycleKind::Dwell,
            "G98 G182 X10 Y0 Z-12 R2 F150 H0.5\nX30 Y0\nG80\n",
            "G182 X10 Y0 Z-12 R2 F150 H0.5\nG0 Z10\nG0 X30 Y0\nG182 X30 Y0 Z-12 R2 F150 H0.5\n",
        ),
        (
            CycleKind::Peck,
            "G98 G183 Z-12 R2 D3 F150\nX30 Y0 D3\nG80\n",
            "G183 Z-12 R2 D3 F150\nG0 Z10\nG0 X30 Y0\nG183 Z-12 R2 D3 F150\nG0 Z10\n",
        ),
        (
            CycleKind::ChipBreak,
            "G98 G173 X10 Y0 Z-12 D3 F150\nX30 Y0\nG80\n",
            "G173 X10 Y0 Z-12 D3 F150\nG0 Z10\nG0 X30 Y0\nG173 X30 Y0 Z-12 D3 F150\nG0 Z10\n",
        ),
    ] {
        let p = holes(kind, false, 0.0);
        let text = post_milling(&p, &copy, &settings, None).unwrap();
        assert!(text.contains(modal), "{text}");
        let text = post_milling(&p, &per_hole, &settings, None).unwrap();
        assert!(text.contains(whole), "{text}");
    }
    // Without a line for it: the moves.
    copy.drilling.as_mut().unwrap().drill.clear();
    let mut p = holes(CycleKind::Drill, false, 0.0);
    let text = post_milling(&p, &copy, &settings, None).unwrap();
    assert!(
        text.contains("G1 Z-12 F150\n") && !text.contains("G80\n"),
        "{text}"
    );
    // A cut at the cycle's feed after it: known to be in force only where
    // the line says so.
    p.operations.push(ProgramOp {
        toolpath: Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [50.0, 0.0, 10.0],
                },
                Move::Line {
                    to: [50.0, 0.0, -1.0],
                    feed: 150.0,
                },
                Move::Rapid {
                    to: [50.0, 0.0, 10.0],
                },
            ],
            ..Toolpath::default()
        },
        ..p.operations[0].clone()
    });
    for (line, cut) in [
        ("G81 Z{z} F{feed}", "\nG1 Z-1\n"),
        ("G81 Z{z} F{feed}. (", ""),
        ("G81 Z{z} E{feed}", "\nG1 Z-1 F150\n"),
    ] {
        copy.drilling.as_mut().unwrap().drill = texts(&[line]);
        match post_milling(&p, &copy, &settings, None) {
            Ok(text) => assert!(!cut.is_empty() && text.contains(cut), "{line}: {text}"),
            Err(e) => assert!(cut.is_empty() && e.message.contains("a comment"), "{e}"),
        }
    }
}

/// Tapping lines by hand and holder: modal with the pitch at every hole, a
/// whole line per hole on a post without modal cycles, whatever the setup's
/// Canned Cycles say. What has no line is refused, and so is a wait that the
/// line would lose.
#[test]
fn a_copy_taps_by_its_own_lines() {
    let mut copy = copy_of("mach3");
    let settings = PostSettings::default();
    let refusal = |p: &Program, copy: &MillTemplate| {
        post_milling(p, copy, &settings, None).unwrap_err().message
    };
    let right = holes(CycleKind::Tap, false, 0.3);
    assert!(
        refusal(&right, &copy).contains("This post has no floating holder tapping"),
        "{}",
        refusal(&right, &copy)
    );
    copy.tapping = TapLines {
        right: texts(&["G84 X{x} Y{y} Z{depth} R{retract} P{dwell} F{feed}"]),
        left: texts(&["G74 X{x} Y{y} Z{depth} R{retract} K{pitch}"]),
        rigid_left: texts(&[
            "G74.2 X{x} Y{y} Z{depth} R{retract} P{dwell} Q{pitch} S{rpm} F{feed}",
            "X{x} Y{y} Q{pitch}",
        ]),
        ..TapLines::default()
    };
    let mut whole = copy.clone();
    whole.canned_cycles = CycleMark::None;
    for (p, modal, per_hole) in [
        (
            holes(CycleKind::Tap, false, 0.0),
            "G98 G84 X10 Y0 Z-12 R2 F375\nX30 Y0\nG80\n",
            "G84 X10 Y0 Z-12 R2 F375\nG0 Z10\nG0 X30 Y0\nG84 X30 Y0 Z-12 R2 F375\nG0 Z10\n",
        ),
        (
            right.clone(),
            "G98 G84 X10 Y0 Z-12 R2 P0.3 F375\nX30 Y0\nG80\n",
            "G84 X30 Y0 Z-12 R2 P0.3 F375\nG0 Z10\n",
        ),
        (
            holes(CycleKind::TapLeft, false, 0.0),
            "G98 G74 X10 Y0 Z-12 R2 K1.25\nX30 Y0\nG80\n",
            "G74 X30 Y0 Z-12 R2 K1.25\nG0 Z10\n",
        ),
        (
            holes(CycleKind::TapLeft, true, 0.0),
            "G98 G74.2 X10 Y0 Z-12 R2 Q1.25 S300 F375\nX30 Y0 Q1.25\nG80\n",
            "G74.2 X30 Y0 Z-12 R2 Q1.25 S300 F375\nG0 Z10\n",
        ),
    ] {
        let text = post_milling(&p, &copy, &settings, None).unwrap();
        assert!(text.contains(modal), "{text}");
        let text = post_milling(&p, &whole, &settings, None).unwrap();
        assert!(text.contains(per_hole) && !text.contains("G98"), "{text}");
    }
    // Words written together: a tap that does not wait loses the dwell's only.
    let mut joined = copy.clone();
    for (line, first) in [
        (
            "G84 X{x} Y{y} Z{depth}R{retract}P{dwell} F{feed}",
            "G98 G84 X10 Y0 Z-12R2 F375",
        ),
        (
            "G84X{x}Y{y}Z{depth}R{retract}P{dwell}F{feed}",
            "G98 G84X10Y0Z-12R2F375",
        ),
        (
            "G84 X{x} Y{y} Z{depth} R{retract} P [{dwell} * 1000] F{feed}",
            "G98 G84 X10 Y0 Z-12 R2 F375",
        ),
    ] {
        joined.tapping.right = texts(&[line]);
        let p = holes(CycleKind::Tap, false, 0.0);
        let text = post_milling(&p, &joined, &settings, None).unwrap();
        assert!(text.contains(&format!("{first}\nX30 Y0\nG80\n")), "{text}");
    }
    // A wait in the later holes' line only: the first hole would not wait.
    joined.tapping.right = texts(&[
        "G84 X{x} Y{y} Z{depth} R{retract} F{feed}",
        "X{x} Y{y} P{dwell}",
    ]);
    let e = refusal(&right, &joined);
    assert!(e.contains("first tapping line has no {dwell}"), "{e}");
    // Never the floating lines for a rigid tap, nor the other hand's.
    let e = refusal(&holes(CycleKind::Tap, true, 0.0), &copy);
    assert!(
        e.contains("no right-hand rigid tapping") && e.contains("untick Rigid Tapping"),
        "{e}"
    );
    let e = refusal(&holes(CycleKind::TapLeft, false, 0.3), &copy);
    assert!(
        e.contains("the post's first tapping line has no {dwell}"),
        "{e}"
    );
    // From hole to hole along the retract height.
    let wall = |x: f64| vec![[[x, -5.0, 5.0], [x, 5.0, 5.0], [x + 1.0, 0.0, 5.0]]];
    let tool = Tool::flat_end_mill(7, 6.8);
    let model = crate::spindle::SpindleModel::default();
    let check = crate::ops::drill::HopCheck::new(wall(400.0), &model, &tool);
    let hop = crate::ops::drill::DrillOp {
        points: vec![[10.0, 0.0], [30.0, 0.0]],
        depths: crate::ops::Depths {
            top: 0.0,
            bottom: -12.0,
            step_down: 3.0,
        },
        heights: crate::ops::Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        peck: false,
        chip_break: false,
        canned_cycle: true,
        cutting: crate::tool::Cutting {
            spindle_rpm: 300.0,
            feed: 200.0,
            plunge_feed: 150.0,
            ramp_feed: None,
        },
        dwell: 0.0,
        peck_reduction: 0.0,
        min_peck: 0.0,
        order: Default::default(),
        tap: Some(crate::ops::drill::Tapping {
            pitch: 1.25,
            left_hand: false,
            rigid: false,
        }),
        bore: None,
    };
    let mut p = right;
    p.operations[0].toolpath = crate::ops::drill::drill_with(&hop, &tool, Some(&check)).unwrap();
    let text = post_milling(&p, &whole, &settings, None).unwrap();
    assert!(
        text.contains("G84 X10 Y0 Z-12 R2 F375\nG0 X30 Y0\nG84 X30 Y0 Z-12 R2 F375\nG0 Z10\n"),
        "{text}"
    );
}

/// Lines at the start and the end of each operation with their values; the
/// next move writes its words again after code of the user's own, and
/// comments alone change nothing else. A line that moves the tool is refused.
#[test]
fn a_copy_writes_its_own_lines_around_each_operation() {
    let p = program(Coolant::Off);
    let settings = PostSettings::default();
    let plain = copy_of("grbl");
    let before = post_milling(&p, &plain, &settings, None).unwrap();
    let mut copy = plain.clone();
    copy.operation_start = texts(&[
        "(Start {operation}: T{tool} {name}, D{diameter})",
        "M100 S{rpm} (for {operation})",
    ]);
    copy.operation_end = texts(&["M101 P{tool}"]);
    let text = post_milling(&p, &copy, &settings, None).unwrap();
    assert!(
        text.contains(
            "S18000 M3\n(Start Contour 1: T1 6 mm flat end mill, D6)\nM100 S18000 (for Contour \
             1)\nG0 X10 Y0\nG0 Z5\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("G0 Z15\nM101 P1\n(Drill [5 mm])\nM5\nG0 Z15\n"),
        "{text}"
    );
    assert!(
        text.contains("M100 S10000 (for Drill [5 mm])\nG0 X5 Y5\nG0 Z2\n"),
        "{text}"
    );
    assert!(text.contains("G0 Z15\nM101 P2\nM5\n"), "{text}");
    copy.operation_end = Vec::new();
    copy.operation_start.truncate(1);
    let commented = post_milling(&p, &copy, &settings, None).unwrap();
    let rest: Vec<&str> = commented
        .lines()
        .filter(|l| !l.starts_with("(Start "))
        .collect();
    assert_eq!(rest, before.lines().collect::<Vec<_>>());
    for line in ["G0 X0", "G91 G28", "G53G0Z0", "G0 z[#5 + 1]"] {
        copy.operation_start = texts(&[line]);
        assert!(
            copy.validate()
                .unwrap_err()
                .contains("operation start moves the tool"),
            "{line}"
        );
    }
    for line in [
        "M291 P\"X1 {operation_q}\" S2",
        "(X10 Y10)",
        "G64 P0.01",
        "#<depth_z> = 1",
        "EXEC X_ON",
    ] {
        copy.operation_start = texts(&[line]);
        assert_eq!(copy.validate(), Ok(()), "{line}");
    }
}

/// A cycle's lines that would cut a hole wrong, or that MitCad writes around
/// it itself, are refused; and the generic post is a plain one to start from.
#[test]
fn cycle_lines_are_checked_and_the_generic_post_starts_plain() {
    let refused = |change: &dyn Fn(&mut MillTemplate)| {
        let mut copy = copy_of("mach4");
        change(&mut copy);
        copy.validate().unwrap_err()
    };
    let drill = |line: &str| {
        let lines = texts(&[line]);
        refused(&move |c| c.drilling.as_mut().unwrap().drill = lines.clone())
    };
    assert_eq!(
        drill("G81 X{x} Y{y} R{retract} F{feed}"),
        "The post's drilling cycle does not name {z}: without it the hole would be cut wrong."
    );
    for line in [
        "G98 G81 Z{z} F{feed}",
        "G98G81 Z{z} F{feed}",
        "G81 Z{z} F{feed}g099",
    ] {
        assert!(drill(line).contains("which MitCad writes itself"), "{line}");
    }
    for line in [
        "G84{dwell} Z{depth} F{feed}",
        "G84 Z{depth}+{dwell} F{feed}",
    ] {
        assert!(
            refused(&|c| c.tapping.right = texts(&[line])).contains("joins {dwell} to another"),
            "{line}"
        );
    }
    assert!(drill("G81 Z{z} Q{peck} F{feed}").contains("this part does not have"));
    assert!(
        refused(&|c| c.drilling.as_mut().unwrap().peck = texts(&["G83 Z{z} F{feed}"]))
            .contains("does not name {peck}")
    );
    assert_eq!(
        refused(&|c| c.tapping.right = texts(&["G84 Z{depth} R{retract}"])),
        "The post's right-hand tapping does not name {feed} or {pitch}: without it the hole \
         would be cut wrong."
    );
    assert!(
        refused(&|c| {
            c.tapping.synchronised = true;
            c.tapping.rigid_right = texts(&["G84 Z{depth} F{feed}"]);
        })
        .contains("taps rigid with G33.1 but has lines")
    );
    let generic = MyPost::from_builtin(GENERIC, "").unwrap();
    assert_eq!(
        (generic.name.as_str(), generic.base.as_str()),
        ("My Generic G-code", "generic")
    );
    assert_eq!(MyPost::parse_text(&generic.text()), Ok(generic.clone()));
    let text = post_milling(
        &program(Coolant::Flood),
        generic.milling.as_ref().unwrap(),
        &PostSettings::default(),
        Some(&machine(ToolChanger::Controller)),
    )
    .unwrap();
    assert!(
        text.contains("\nG90 G94 G17\nG21\nG54\nG0 Z15\n(Contour 1)\nT1 M6\n"),
        "{text}"
    );
    assert!(text.ends_with("\nM30\n"), "{text}");
    // Turning posts have not changed: an earlier MitCad reads a new one.
    let turning = MyPost::from_builtin("fanuc_turning", "").unwrap();
    assert_eq!((turning.revision, generic.revision), (1, POST_REVISION));
}
