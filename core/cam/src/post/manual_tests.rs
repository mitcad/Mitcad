// SPDX-License-Identifier: MIT
//! Manual G-code in a mill program (PT4): where a block is written, the
//! state before and after it, and the posts that refuse it.

use super::tests::program;
use super::*;
use crate::turning::ManualBlock;

fn block(name: &str, at: usize, lines: &[&str]) -> ManualBlock {
    ManualBlock {
        name: name.to_owned(),
        at,
        lines: lines.iter().map(|l| (*l).to_owned()).collect(),
    }
}

fn post_as(id: &str, p: &Program) -> Result<String, CamError> {
    let d = dialect(id).expect("a dialect");
    post(p, d.as_ref(), &PostSettings::default(), None)
}

/// The lines from `from` (its first line) to the next `to` (included).
fn between<'a>(text: &'a str, from: &str, to: &str) -> Vec<&'a str> {
    let lines: Vec<&str> = text.lines().collect();
    let a = lines
        .iter()
        .position(|l| l.starts_with(from))
        .expect("from");
    let b = a + lines[a..]
        .iter()
        .position(|l| l.starts_with(to))
        .expect("to");
    lines[a..=b].to_vec()
}

#[test]
fn a_block_between_two_operations_is_written_in_a_known_state() {
    let mut p = program();
    p.manual.push(block(
        "Clamp change",
        1,
        &["M0 (move the clamp)", "  ", "G4 P1"],
    ));
    let text = post_as("linuxcnc", &p).unwrap();
    // After the contour's last move: the spindle and the coolant off, up to
    // the safe Z, the block, then the modes again and the drill from its
    // tool change on.
    assert_eq!(
        between(&text, "G1 X20", "G0 X5 Y5"),
        [
            "G1 X20",
            "G0 Z15",
            "M5",
            "M9",
            "(MANUAL CODE BEGIN: Clamp change, not simulated or read back)",
            "M0 (move the clamp)",
            "G4 P1",
            "(MANUAL CODE END)",
            "G17 G90 G94 G40 G80",
            "G21",
            "G64 P0.01",
            "G54",
            "(Drill)",
            // No Z move in the work offset between the modes and the
            // offset (G43): up in machine coordinates, where no offset
            // counts, then across first after the change.
            "G53 G0 Z0",
            "T2 M6",
            "G43 H2",
            "S10000 M3",
            "M8",
            "G0 X5 Y5",
        ]
    );
}

#[test]
fn a_block_after_the_last_operation_comes_before_the_end() {
    let mut p = program();
    p.manual.push(block("Blow off", 2, &["M7", "G4 P3", "M9"]));
    let text = post_as("linuxcnc", &p).unwrap();
    let tail: Vec<&str> = text
        .lines()
        .rev()
        .take(14)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    assert!(tail.contains(&"(MANUAL CODE BEGIN: Blow off, not simulated or read back)"));
    let end = tail.iter().position(|l| *l == "(MANUAL CODE END)").unwrap();
    assert_eq!(&tail[tail.len() - 2..], ["M2", "%"]);
    assert!(end < tail.len() - 2);
    // No G0 Z of the work offset after the block, which may have changed
    // the length offset (the tip could go down by the tool's length): up in
    // machine coordinates, where no offset counts.
    let after: Vec<&str> = tail[end + 1..].to_vec();
    assert_eq!(
        after,
        [
            "G17 G90 G94 G40 G80",
            "G21",
            "G64 P0.01",
            "G54",
            "G53 G0 Z0",
            "M2",
            "%"
        ]
    );
}

#[test]
fn no_z_move_is_written_without_the_length_offset_after_a_block() {
    let mut p = program();
    p.manual.push(block("Stop", 1, &["M0"]));
    p.manual.push(block("End", 2, &["M0"]));
    let text = post_as("linuxcnc", &p).unwrap();
    // From the first tool's offset on (the program's start is as without
    // blocks).
    let lines: Vec<&str> = text.lines().skip_while(|l| !l.starts_with("G43")).collect();
    let mut offset = true;
    for line in lines {
        if line.contains("G49") {
            offset = false;
        }
        if line.starts_with("G43") {
            offset = true;
        }
        assert!(
            offset || !line.starts_with("G0 Z"),
            "{line} without the length offset in\n{text}"
        );
    }
}

#[test]
fn blocks_one_after_another_or_at_the_start_get_no_z_move_between_them() {
    let mut p = program();
    for (name, at) in [("A", 0), ("B", 0), ("C", 1), ("D", 1), ("E", 2), ("F", 2)] {
        p.manual.push(block(name, at, &["M0"]));
    }
    for id in ["linuxcnc", "mach3", "mach4", "haas_pre_ngc"] {
        let text = post_as(id, &p).unwrap();
        // The offset is on from a tool's G43 to the next block.
        let mut offset = false;
        for line in text.lines() {
            if line.starts_with("G43") {
                offset = true;
            }
            if line.contains("MANUAL CODE BEGIN") {
                offset = false;
            }
            assert!(
                offset || !line.starts_with("G0 Z"),
                "{id}: {line} without the length offset in\n{text}"
            );
        }
        // A to the safe height before C and E only, where a tool is on.
        let ups = |from: &str, to: &str| between(&text, from, to).join("\n").contains("G0 Z");
        assert!(
            !ups("(MANUAL CODE BEGIN: C", "(MANUAL CODE BEGIN: D"),
            "{text}"
        );
        assert!(
            !ups("(MANUAL CODE BEGIN: E", "(MANUAL CODE BEGIN: F"),
            "{text}"
        );
    }
}

#[test]
fn a_block_at_the_start_comes_before_the_first_tool_change() {
    let mut p = program();
    p.manual.push(block("Warm up", 0, &["G4 P2"]));
    let text = post_as("linuxcnc", &p).unwrap();
    let begin = text.find("(MANUAL CODE BEGIN: Warm up").unwrap();
    assert!(begin < text.find("T1 M6").unwrap());
    // The first tool's change is still the first: the same lines as without.
    let plain = post_as("linuxcnc", &program()).unwrap();
    let from_change = |t: &str| t[t.find("T1 M6").unwrap()..].to_owned();
    assert_eq!(from_change(&text), from_change(&plain));
}

#[test]
fn a_program_without_blocks_is_written_as_before() {
    // The fingerprint's serialisation leaves the empty list out.
    let p = program();
    let json = serde_json::to_value(&p).unwrap();
    assert!(json.get("manual").is_none());
}

#[test]
fn a_line_the_control_would_not_run_is_refused_in_words() {
    let mut p = program();
    p.manual.push(block("Bad", 1, &["G4 P1", "M30"]));
    let e = post_as("linuxcnc", &p).unwrap_err();
    assert!(
        e.message
            .starts_with("The manual G-code Bad cannot be written for LinuxCNC: its line 2 has"),
        "{}",
        e.message
    );
    let mut p = program();
    p.manual.push(block("Numbered", 1, &["N100 M0"]));
    assert!(post_as("haas_pre_ngc", &p).is_err());
    // Lower case: fine on LinuxCNC, refused on a Fanuc-like control.
    let mut p = program();
    p.manual.push(block("Lower", 1, &["m0"]));
    assert!(post_as("linuxcnc", &p).is_ok());
    assert!(post_as("mach4", &p).is_err());
}

#[test]
fn posts_whose_start_is_more_than_modes_refuse_blocks() {
    let mut p = program();
    p.manual.push(block("Clamp change", 1, &["M0"]));
    for id in ["estlcam", "millenniumos"] {
        let e = post_as(id, &p).unwrap_err();
        assert!(
            e.message.contains("does not write manual G-code here"),
            "{id}: {}",
            e.message
        );
    }
    for id in [
        "linuxcnc",
        "haas_pre_ngc",
        "mach3",
        "mach4",
        "grbl",
        "grblhal",
        "reprapfirmware",
    ] {
        assert!(post_as(id, &p).is_ok(), "{id}");
    }
    let mut air = p.clone();
    air.operations[1].coolant = Coolant::Air;
    for id in ["carvera", "carvera_air"] {
        assert!(post_as(id, &air).is_ok(), "{id}");
    }
}

#[test]
fn a_block_past_the_end_or_without_code_is_refused() {
    let mut p = program();
    p.manual.push(block("Far", 3, &["M0"]));
    assert!(
        post_as("linuxcnc", &p)
            .unwrap_err()
            .message
            .contains("after the program's end")
    );
    let mut p = program();
    p.manual.push(block("Empty", 1, &["  "]));
    assert!(
        post_as("linuxcnc", &p)
            .unwrap_err()
            .message
            .contains("has no code")
    );
}
