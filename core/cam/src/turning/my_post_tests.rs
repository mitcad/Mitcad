// SPDX-License-Identifier: MIT
//! Turning posts of the user's own (mitcad#2838): a copy of each lathe
//! dialect writes as the dialect (cycles and moves, inches and line
//! numbers, comments off, the tool change position by G30, live tools,
//! manual G-code, the sub-spindle); a copy saved earlier keeps writing what
//! it wrote when its dialect changes; explicit edits change what they say
//! and the program still reads back.

use super::*;
use crate::my_post::{MyPost, TurnChange, post_turning};
use crate::post::{PostSettings, Units};
use crate::program::{Coolant, SpindleDirection};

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

/// The Fanuc dialect as it would write after a revision of its post: G30
/// with P2, the tool change with M6.
struct RevisedFanuc;

impl TurningPost for RevisedFanuc {
    fn id(&self) -> &'static str {
        "fanuc_turning"
    }
    fn label(&self) -> &'static str {
        "Fanuc (turning)"
    }
    fn start(&self, out: &mut TurnOutput, program: &TurningProgram) {
        FanucTurning.start(out, program);
    }
    fn modes(&self, out: &mut TurnOutput) {
        FanucTurning.modes(out);
    }
    fn footer(&self, out: &mut TurnOutput, program: &TurningProgram) {
        FanucTurning.footer(out, program);
    }
    fn tool_change(&self, out: &mut TurnOutput, tool: &TurningTool) {
        out.line(format!("T{:02}{:02} M6", tool.number, tool.offset_number()));
    }
    fn change_by_g30(&self) -> &'static str {
        "G30 P2 U0. W0."
    }
    fn spindle_limit(&self, out: &mut TurnOutput, rpm: f64) {
        FanucTurning.spindle_limit(out, rpm);
    }
    fn spindle_on(&self, out: &mut TurnOutput, spindle: &TurnSpindle, direction: SpindleDirection) {
        FanucTurning.spindle_on(out, spindle, direction);
    }
    fn has_cycles(&self) -> bool {
        true
    }
    fn rough_cycle(&self, out: &mut TurnOutput, cycle: &TurnCycle, blocks: (u32, u32)) {
        FanucTurning.rough_cycle(out, cycle, blocks);
    }
    fn finish_cycle(&self, out: &mut TurnOutput, blocks: (u32, u32)) {
        FanucTurning.finish_cycle(out, blocks);
    }
    fn thread_cycle(&self, out: &mut TurnOutput, cycle: &TurnCycle) -> bool {
        FanucTurning.thread_cycle(out, cycle)
    }
    fn mills(&self) -> bool {
        true
    }
    fn polar(&self, out: &mut TurnOutput, on: bool) {
        FanucTurning.polar(out, on);
    }
    fn cylindrical(&self, out: &mut TurnOutput, radius: Option<f64>) {
        FanucTurning.cylindrical(out, radius);
    }
    fn drill_cycle_code(&self, diameter: bool) -> Option<&'static str> {
        FanucTurning.drill_cycle_code(diameter)
    }
}

#[test]
fn a_saved_turning_copy_keeps_writing_what_it_wrote_when_its_dialect_changes() {
    let saved =
        serde_json::to_string(&MyPost::from_builtin("fanuc_turning", "Shop lathe").unwrap())
            .unwrap();
    let copy = MyPost::parse_text(&saved).unwrap().turning.unwrap();
    let mut program = super::tests::shaft_program(&super::tests::shaft());
    program.change_g30 = true;
    for settings in options() {
        let before = turning_post(&program, &FanucTurning, &settings).unwrap();
        let revised = turning_post(&program, &RevisedFanuc, &settings).unwrap();
        let mine = post_turning(&program, &copy, &settings).unwrap();
        assert_ne!(revised, before);
        assert_eq!(mine, before);
        assert!(!mine.contains("G30 P2"));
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

#[test]
fn a_turning_copy_refuses_in_words_what_it_cannot_write() {
    let copy = copy_of("fanuc_turning");
    let mut program = super::tests::shaft_program(&super::tests::shaft());
    program.operations[0].coolant = Coolant::Mist;
    let e = post_turning(&program, &copy, &PostSettings::default()).unwrap_err();
    assert_eq!(e.message, "This post has no command for mist coolant.");
    // A value in braces its part does not have: refused before posting.
    let mut wrong = copy.clone();
    wrong.tool_change = "T{station2}{offset2} S{rpm}".into();
    let program = super::tests::shaft_program(&super::tests::shaft());
    let e = post_turning(&program, &wrong, &PostSettings::default()).unwrap_err();
    assert_eq!(
        e.message,
        "A line of the post's tool change names a value in braces that this part does not have."
    );
}
