// SPDX-License-Identifier: MIT
//! Turning posts of the user's own (mitcad#2838): a copy of each lathe
//! dialect writes as the dialect (cycles and moves, inches and line
//! numbers, comments off, the tool change position by G30, live tools,
//! manual G-code, the sub-spindle); explicit edits change what they say and
//! the program still reads back.

use super::*;
use crate::my_post::{MyPost, TurnChange, post_turning};
use crate::post::{PostSettings, Units};

/// Every program of the turning tests the copies are posted with, each
/// with and without the tool change position by G30.
fn programs() -> Vec<TurningProgram> {
    let mut manual = super::manual_tests::bar_job();
    manual.manual = vec![super::manual_tests::bar_pull(2)];
    let base = vec![
        super::tests::shaft_program(&super::tests::shaft()),
        super::linuxcnc_tests::reference(),
        super::live_tests::flange_program(),
        manual,
        super::axes_tests::hand_over_program(),
        super::sub_live_tests::sub_program(),
    ];
    let mut all = Vec::new();
    for program in base {
        let mut by_g30 = program.clone();
        by_g30.change_g30 = true;
        all.push(program);
        all.push(by_g30);
    }
    all
}

fn options() -> Vec<PostSettings> {
    vec![
        PostSettings::default(),
        PostSettings {
            canned_cycles: true,
            ..PostSettings::default()
        },
        PostSettings {
            units: Units::Inches,
            line_numbers: true,
            canned_cycles: true,
            ..PostSettings::default()
        },
        PostSettings {
            comments: false,
            tool_length_offset: Some(false),
            ..PostSettings::default()
        },
    ]
}

fn copy_of(id: &str) -> crate::my_post::TurnTemplate {
    MyPost::from_builtin(id, "")
        .unwrap_or_else(|e| panic!("{id}: {e}"))
        .turning
        .expect("a turning post")
}

#[test]
fn every_turning_copy_writes_as_its_dialect() {
    for dialect in turning_dialects() {
        let id = dialect.id();
        let copy = copy_of(id);
        assert_eq!(copy.extension, dialect.extension(), "{id}");
        assert_eq!(copy.control, dialect.control(), "{id}");
        for (k, program) in programs().iter().enumerate() {
            for settings in options() {
                let expected = turning_post(program, dialect.as_ref(), &settings).map_err(|_| ());
                let got = post_turning(program, &copy, &settings).map_err(|_| ());
                assert_eq!(got, expected, "{id}, program {k}, {settings:?}");
            }
        }
    }
}

#[test]
fn explicit_edits_change_what_a_turning_copy_writes_and_it_still_reads_back() {
    let program = super::tests::shaft_program(&super::tests::shaft());
    assert!(!program.change_g30);
    let mut copy = copy_of("fanuc_turning");
    let settings = PostSettings {
        canned_cycles: true,
        ..PostSettings::default()
    };
    let before = post_turning(&program, &copy, &settings).unwrap();
    assert!(!before.contains("G30"));
    // The tool change position by G30, whatever the lathe says; the program
    // end with a spindle stop of its own; two decimals in millimetres.
    copy.change_position = TurnChange::G30;
    copy.program_end = vec!["M05".into(), "M30".into()];
    copy.numbers.length_mm = 2;
    copy.line_numbers = Some(true);
    let text = post_turning(&program, &copy, &settings).unwrap();
    assert!(text.contains(" G30 U0. W0.\n"), "{text}");
    assert!(text.contains(" M05\nN"), "{text}");
    assert!(text.ends_with(" M30\n%\n"), "{text}");
    assert!(text.lines().any(|l| l.starts_with("N10 ")), "{text}");
    // No length with three decimals.
    for word in text.split_whitespace() {
        if word.starts_with(['X', 'Z']) && word.contains('.') {
            let decimals = word.split('.').nth(1).unwrap_or("");
            assert!(decimals.len() <= 2, "{word} in {text}");
        }
    }
    // Read back as a Fanuc control reads it.
    check_program_as(&text, &program.mill_turn, Control::Fanuc).unwrap();
    // Comments off take the program's name off its number's line.
    copy.comments = Some(false);
    let quiet = post_turning(&program, &copy, &settings).unwrap();
    let number_line = quiet.lines().nth(1).unwrap();
    assert!(
        number_line.starts_with('O') && !number_line.contains('('),
        "{quiet}"
    );
}
