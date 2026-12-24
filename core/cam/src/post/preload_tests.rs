// SPDX-License-Identifier: MIT
//! The next tool selected ahead of its change (mitcad#3014): after a
//! change by the controller's own changer and its tool length offset, the
//! next different tool of the program on a line of its own (LinuxCNC's
//! `T2` after `T1 M6`, `G43 H1`); none after the last tool's change, none
//! where the program's macro loads the tools or the operator changes them,
//! none with the setup's setting off; refused in words where the dialect
//! has no such command; the other dialects' defaults as they were.

use super::*;
use crate::machine::{Bounds, MacroChanger, RackSlot, Spindle};
use crate::program::ProgramOp;
use crate::toolpath::Toolpath;

/// One cut per tool number of `tools`, in that order.
fn program(tools: &[u32]) -> Program {
    let mut p = Program::new("Bracket", 15.0);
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

fn machine(changer: ToolChanger) -> Machine {
    Machine {
        name: "Mill".into(),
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
        tool_changer: changer,
        park: None,
        table: None,
        lathe: None,
        tool_change_z: None,
        acceleration: None,
        corner_tolerance: None,
    }
}

/// A rack the program's macro loads tools 1 to 3 from.
fn rack() -> ToolChanger {
    ToolChanger::Macro(MacroChanger {
        slots: (1..=3)
            .map(|tool| RackSlot {
                tool,
                position: [20.0 * f64::from(tool), 780.0, -90.0],
            })
            .collect(),
        safe_z: -5.0,
        unload: vec!["G53 G0 X{x} Y{y}".into()],
        load: vec!["G53 G0 X{x} Y{y}".into()],
    })
}

fn settings(preload: Option<bool>, length_offset: Option<bool>) -> PostSettings {
    PostSettings {
        preload_next_tool: preload,
        tool_length_offset: length_offset,
        ..PostSettings::default()
    }
}

fn linuxcnc(tools: &[u32], s: &PostSettings, changer: Option<ToolChanger>) -> String {
    let m = changer.map(machine);
    post(&program(tools), &LinuxCnc, s, m.as_ref()).unwrap()
}

/// The lines of a T word alone (`T2`): the selections ahead.
fn selections(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| {
            l.strip_prefix('T')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .collect()
}

#[test]
fn t1_t1_t2_selects_t2_after_the_first_offset_and_none_after_the_last_change() {
    let on = linuxcnc(
        &[1, 1, 2],
        &PostSettings::default(),
        Some(ToolChanger::Controller),
    );
    assert!(
        on.contains("\n(Cut 1)\nT1 M6\nG43 H1\nT2\nS18000 M3\n"),
        "{on}"
    );
    // The repeated tool changes nothing; the last change selects none.
    assert!(on.contains("\n(Cut 2)\nG0 X10"), "{on}");
    assert!(
        on.contains("\n(Cut 3)\nM5\nG53 G0 Z0\nT2 M6\nG43 H2\nS18000 M3\n"),
        "{on}"
    );
    assert_eq!(selections(&on), ["T2"], "{on}");
    // Without the length offsets: right after the change.
    let no_offset = linuxcnc(
        &[1, 1, 2],
        &settings(None, Some(false)),
        Some(ToolChanger::Controller),
    );
    assert!(
        no_offset.contains("\nT1 M6\nT2\nS18000 M3\n"),
        "{no_offset}"
    );
    assert!(no_offset.contains("\nT2 M6\nS18000 M3\n"), "{no_offset}");
    assert_eq!(selections(&no_offset), ["T2"], "{no_offset}");
    // Asked for explicitly: the same.
    assert_eq!(
        linuxcnc(
            &[1, 1, 2],
            &settings(Some(true), None),
            Some(ToolChanger::Controller)
        ),
        on
    );
}

#[test]
fn the_setting_off_leaves_the_selection_out() {
    let on = linuxcnc(
        &[1, 1, 2],
        &PostSettings::default(),
        Some(ToolChanger::Controller),
    );
    let off = linuxcnc(
        &[1, 1, 2],
        &settings(Some(false), None),
        Some(ToolChanger::Controller),
    );
    // The one line less, nothing else.
    assert_eq!(off, on.replacen("\nG43 H1\nT2\n", "\nG43 H1\n", 1));
    assert!(selections(&off).is_empty(), "{off}");
    let off_no_offset = linuxcnc(
        &[1, 1, 2],
        &settings(Some(false), Some(false)),
        Some(ToolChanger::Controller),
    );
    assert!(
        off_no_offset.contains("\nT1 M6\nS18000 M3\n"),
        "{off_no_offset}"
    );
    assert!(selections(&off_no_offset).is_empty(), "{off_no_offset}");
}

#[test]
fn each_change_selects_the_next_different_tool_in_the_program_s_order() {
    // Back to an earlier tool: T2 after T1, T1 after T2, none after the
    // last change.
    let t = linuxcnc(
        &[1, 2, 2, 1],
        &PostSettings::default(),
        Some(ToolChanger::Controller),
    );
    assert!(t.contains("\nT1 M6\nG43 H1\nT2\nS18000 M3\n"), "{t}");
    assert!(t.contains("\nT2 M6\nG43 H2\nT1\nS18000 M3\n"), "{t}");
    let last = &t[t.find("(Cut 4)").expect("the last cut")..];
    assert!(
        last.starts_with("(Cut 4)\nM5\nG53 G0 Z0\nT1 M6\nG43 H1\nS18000 M3\n"),
        "{t}"
    );
    assert_eq!(selections(&t), ["T2", "T1"], "{t}");
    // Three tools: each change the following one, past the repeats.
    let three = linuxcnc(
        &[1, 1, 2, 3, 3],
        &PostSettings::default(),
        Some(ToolChanger::Controller),
    );
    assert!(three.contains("\nG43 H1\nT2\n"), "{three}");
    assert!(three.contains("\nG43 H2\nT3\n"), "{three}");
    assert!(three.contains("\nG43 H3\nS18000 M3\n"), "{three}");
    assert_eq!(selections(&three), ["T2", "T3"], "{three}");
    // One tool, used again and again: no following change, none.
    for tools in [&[1][..], &[1, 1, 1]] {
        let one = linuxcnc(
            tools,
            &PostSettings::default(),
            Some(ToolChanger::Controller),
        );
        assert!(selections(&one).is_empty(), "{one}");
        assert!(one.contains("\nT1 M6\nG43 H1\nS18000 M3\n"), "{one}");
    }
}

#[test]
fn no_selection_at_a_manual_change_or_where_the_program_s_macro_loads_the_tools() {
    for s in [PostSettings::default(), settings(Some(true), None)] {
        for changer in [None, Some(ToolChanger::Manual), Some(rack())] {
            let what = format!("{changer:?} {:?}", s.preload_next_tool);
            let text = linuxcnc(&[1, 1, 2, 3], &s, changer);
            assert!(selections(&text).is_empty(), "{what}\n{text}");
        }
    }
    // A machine without a changer of its own writes as before: the
    // golden program has no selection.
    let golden = post(&program(&[1, 2]), &LinuxCnc, &PostSettings::default(), None).unwrap();
    assert!(golden.contains("\nT1 M6\nG43 H1\nS18000 M3\n"), "{golden}");
}

#[test]
fn the_other_dialects_select_none_and_refuse_the_setting_in_words() {
    for d in dialects().into_iter().filter(|d| d.id() != "linuxcnc") {
        assert!(!d.preloads_next_tool(), "{}", d.id());
        let p = program(&[1, 1, 2]);
        let m = machine(ToolChanger::Controller);
        let plain = post(&p, d.as_ref(), &PostSettings::default(), Some(&m)).unwrap();
        // Off asked for: the same program.
        let off = post(&p, d.as_ref(), &settings(Some(false), None), Some(&m)).unwrap();
        assert_eq!(off, plain, "{}", d.id());
        let e = post(&p, d.as_ref(), &settings(Some(true), None), Some(&m)).unwrap_err();
        assert_eq!(
            e.message,
            format!(
                "{} has no command for selecting the next tool ahead of its change.",
                d.label()
            )
        );
    }
}

#[test]
fn the_setting_is_left_out_of_the_saved_settings_until_it_is_given() {
    let plain = serde_json::to_value(PostSettings::default()).unwrap();
    assert!(plain.get("preload_next_tool").is_none(), "{plain}");
    let read: PostSettings = serde_json::from_value(serde_json::json!({})).unwrap();
    assert_eq!(read.preload_next_tool, None);
    let off: PostSettings =
        serde_json::from_value(serde_json::json!({"preload_next_tool": false})).unwrap();
    assert_eq!(off.preload_next_tool, Some(false));
    assert_eq!(
        serde_json::to_value(&off).unwrap()["preload_next_tool"],
        serde_json::json!(false)
    );
}
