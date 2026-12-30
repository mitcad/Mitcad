// SPDX-License-Identifier: MIT
//! Tests of a multiline text as the in-place editor shows and gives it
//! back (mitcad#5222).

use super::codes::parse_mtext;
use super::frame::SpacingStyle;
use super::rich::{RichParagraph, RichSpan, from_rich, to_rich};

/// The codes again from the editor's paragraphs read as the same
/// paragraphs: their properties, spans and formats.
fn same_after_the_editor(codes: &str) {
    let again = from_rich(&to_rich(codes));
    assert_eq!(parse_mtext(&again), parse_mtext(codes), "{codes} → {again}");
}

/// A list's paragraphs keep their indents and stops; spans their fonts,
/// heights, colors and lines; stacks their kind; a column break its
/// place.
#[test]
fn the_codes_come_back_from_the_editor() {
    for codes in [
        "plain",
        "{\\pxi-3,l3,t3;1.^IOne\\P2.^ITwo}\\PAfter",
        "{\\fArial|b1|i0;Bold} {\\H2x;big} {\\C1;red} {\\c16744448;orange}",
        "{\\W0.8;\\Q15;\\T1.2;\\L\\O\\Kall}",
        "x \\S1/2; \\S1#2; \\A0;\\S+0.1^-0.2;",
        "{\\pxb1,a2,se1.5,qc,tr10,c20,d30;^Iab^Icd^I1.25}",
        "one\\Ntwo",
        "a\\\\b\\{c\\}",
    ] {
        same_after_the_editor(codes);
    }
}

/// Paragraphs the editor made: what is typed into a span stays as typed
/// (codes stay codes), a tab is `^I`, each span's format in braces of its
/// own, each paragraph's properties in its own.
#[test]
fn the_editor_s_paragraphs_as_codes() {
    let ps = vec![
        RichParagraph {
            spans: vec![
                RichSpan {
                    text: "1.\t".to_string(),
                    ..RichSpan::default()
                },
                RichSpan {
                    text: "Bold".to_string(),
                    bold: true,
                    height: 1.5,
                    ..RichSpan::default()
                },
            ],
            first: -3.0,
            left: 3.0,
            ..RichParagraph::default()
        },
        RichParagraph {
            spans: vec![RichSpan {
                text: "{\\L under}".to_string(),
                ..RichSpan::default()
            }],
            spacing: Some(super::rich::RichSpacing {
                style: SpacingStyle::Exactly,
                factor: 2.0,
            }),
            column_break: true,
            ..RichParagraph::default()
        },
    ];
    assert_eq!(
        from_rich(&ps),
        "{\\pxi-3,l3;1.^I{\\f|b1|i0;\\H1.5x;Bold}}\\N{\\pxse2;{\\L under}}"
    );
    let back = parse_mtext(&from_rich(&ps));
    assert!(back[1].spans[0].format.underline, "typed codes stay codes");
}
