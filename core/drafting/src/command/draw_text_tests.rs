// SPDX-License-Identifier: MIT
//! Tests of Text and Multiline Text (mitcad#4744).

use std::f64::consts::FRAC_PI_2;

use super::super::{CommandLine, Ending, Input, Registry, Response};
use crate::entity::{EntityKind, MText, Text};
use crate::space::{Drafting, SpaceId};
use crate::text::frame::{ColumnKind, SpacingStyle};
use crate::text::layout::LINE_PITCH;
use crate::text::style::TextStyleEdit;

fn typed(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn prompt(r: &Response) -> &str {
    r.prompt.as_ref().map_or("", |p| p.prompt.as_str())
}

fn texts(d: &Drafting) -> Vec<Text> {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Text(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

fn mtexts(d: &Drafting) -> Vec<MText> {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::MText(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

/// Text by its alias: a point, a height, an angle, then a `TEXT` per line
/// a line pitch apart until an empty line.
#[test]
fn text_writes_a_text_per_line() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, typed("DT"));
    assert_eq!(r.command.as_deref(), Some("text"));
    assert_eq!(prompt(&r), "Start point");
    let r = line.input(&mut d, &model, typed("10,20"));
    assert_eq!(prompt(&r), "Height");
    let r = line.input(&mut d, &model, typed("5"));
    assert_eq!(prompt(&r), "Rotation angle");
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(prompt(&r), "Text");
    line.input(&mut d, &model, typed("Hello world"));
    let r = line.input(&mut d, &model, typed("Second"));
    assert_eq!(prompt(&r), "Next line");
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.before.is_some(), "one undo step");
    let t = texts(&d);
    assert_eq!(t.len(), 2);
    assert_eq!(t[0].text, "Hello world");
    assert_eq!(t[0].at, [10.0, 20.0]);
    assert!(near(t[0].height, 5.0) && near(t[0].rotation, 0.0));
    assert_eq!(t[0].style, d.tables.current_text_style);
    assert!(near(t[1].at[1], 20.0 - 5.0 * LINE_PITCH));
}

/// Text in another style with a fixed height (no height asked), centered,
/// turned.
#[test]
fn text_takes_a_style_and_a_justification() {
    let mut d = Drafting::new();
    let notes = {
        let mut seed = d.seed;
        let tables = d.tables_mut();
        let notes = tables.add_text_style(&mut seed, "Notes").unwrap();
        let edit = TextStyleEdit {
            height: Some(3.5),
            width_factor: Some(0.8),
            ..TextStyleEdit::default()
        };
        tables.edit_text_style(notes, &edit).unwrap();
        d.seed = seed;
        notes
    };
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.input(&mut d, &model, typed("text"));
    let r = line.input(&mut d, &model, typed("s"));
    assert_eq!(prompt(&r), "Text style name");
    let r = line.input(&mut d, &model, typed("nope"));
    assert!(r.message.is_some(), "no such style");
    line.input(&mut d, &model, typed("notes"));
    line.input(&mut d, &model, typed("j"));
    let r = line.input(&mut d, &model, typed("c"));
    assert_eq!(prompt(&r), "Center point of the baseline");
    let r = line.input(&mut d, &model, typed("0,0"));
    assert_eq!(prompt(&r), "Rotation angle", "the style's height is fixed");
    line.input(&mut d, &model, typed("90"));
    line.input(&mut d, &model, typed("A"));
    line.input(&mut d, &model, Input::Enter);
    let t = texts(&d);
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].style, notes);
    assert_eq!((t[0].halign, t[0].align_at), (1, Some([0.0, 0.0])));
    assert!(near(t[0].height, 3.5) && near(t[0].width_factor, 0.8));
    assert!(near(t[0].rotation, FRAC_PI_2));
}

/// Multiline Text: a box, then paragraphs, the editor's lines among them.
#[test]
fn mtext_writes_paragraphs_in_its_box() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, typed("T"));
    assert_eq!(r.command.as_deref(), Some("mtext"));
    assert_eq!(prompt(&r), "First corner");
    line.input(&mut d, &model, typed("0,0"));
    let r = line.input(&mut d, &model, typed("0,5"));
    assert!(r.message.is_some(), "a box without a width");
    let r = line.input(&mut d, &model, typed("30,10"));
    assert_eq!(prompt(&r), "Text");
    line.input(&mut d, &model, typed("Line one"));
    let r = line.input(&mut d, &model, typed("two\nthree"));
    assert_eq!(prompt(&r), "Next line");
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    let m = mtexts(&d);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].text, "Line one\\Ptwo\\Pthree");
    assert_eq!(m[0].at, [0.0, 10.0]);
    assert!(near(m[0].width, 30.0) && near(m[0].height, 2.5));
    assert_eq!(m[0].attachment, 1);
}

/// Multiline Text's Height option.
#[test]
fn mtext_takes_a_height() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.input(&mut d, &model, typed("mtext"));
    let r = line.input(&mut d, &model, typed("h"));
    assert_eq!(prompt(&r), "Height");
    line.input(&mut d, &model, typed("7"));
    line.input(&mut d, &model, typed("0,0"));
    line.input(&mut d, &model, typed("20,-10"));
    line.input(&mut d, &model, typed("Big"));
    line.input(&mut d, &model, Input::Enter);
    let m = mtexts(&d);
    assert!(near(m[0].height, 7.0));
    assert_eq!(m[0].at, [0.0, 0.0]);
}

/// Multiline Text's options at the corners (mitcad#5222): Justify, Line
/// spacing, Rotation and Width; its text asked for the editor's
/// formatting.
#[test]
fn mtext_takes_its_options() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, typed("mtext"));
    let ids: Vec<&str> = r
        .prompt
        .as_ref()
        .unwrap()
        .options
        .iter()
        .map(|o| o.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "height",
            "justify",
            "line_spacing",
            "rotation",
            "style",
            "width",
            "columns"
        ]
    );
    let r = line.input(&mut d, &model, typed("j"));
    assert_eq!(prompt(&r), "Justification");
    line.input(&mut d, &model, typed("mc"));
    let r = line.input(&mut d, &model, typed("l"));
    assert_eq!(prompt(&r), "Line spacing type");
    let r = line.input(&mut d, &model, typed("e"));
    assert_eq!(prompt(&r), "Line spacing factor");
    let r = line.input(&mut d, &model, typed("9"));
    assert!(r.message.is_some(), "a factor from 0.25 to 4");
    line.input(&mut d, &model, typed("1.5"));
    let r = line.input(&mut d, &model, typed("r"));
    assert_eq!(prompt(&r), "Rotation angle");
    line.input(&mut d, &model, typed("90"));
    let r = line.input(&mut d, &model, typed("0,0"));
    assert_eq!(prompt(&r), "Opposite corner");
    let r = line.input(&mut d, &model, typed("w"));
    assert_eq!(prompt(&r), "Width");
    let r = line.input(&mut d, &model, typed("40"));
    assert_eq!(prompt(&r), "Text");
    assert!(
        r.prompt.as_ref().unwrap().rich,
        "the editor shows it formatted"
    );
    line.input(&mut d, &model, typed("Hello"));
    line.input(&mut d, &model, Input::Enter);
    let m = &mtexts(&d)[0];
    assert_eq!(m.attachment, 5);
    assert!(near(m.rotation, FRAC_PI_2));
    assert!(near(m.line_spacing, 1.5));
    assert_eq!(m.spacing_style, SpacingStyle::Exactly);
    assert!(near(m.width, 40.0));
    assert_eq!(m.at, [20.0, 0.0], "the box's top middle");
}

/// Multiline Text's Columns: static ones share the box's width less their
/// gutters, dynamic ones are each as wide as the box and as tall as asked;
/// a box too narrow for its columns is refused.
#[test]
fn mtext_takes_columns() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.input(&mut d, &model, typed("t"));
    let r = line.input(&mut d, &model, typed("c"));
    assert_eq!(prompt(&r), "Column type");
    let r = line.input(&mut d, &model, typed("s"));
    assert_eq!(prompt(&r), "Number of columns");
    let r = line.input(&mut d, &model, typed("1"));
    assert!(r.message.is_some(), "two columns at least");
    let r = line.input(&mut d, &model, typed("3"));
    assert_eq!(prompt(&r), "Gutter width");
    let r = line.input(&mut d, &model, typed("2"));
    assert_eq!(prompt(&r), "Column height");
    line.input(&mut d, &model, typed("a"));
    line.input(&mut d, &model, typed("0,0"));
    line.input(&mut d, &model, typed("62,-20"));
    line.input(&mut d, &model, typed("One\nTwo\nThree"));
    line.input(&mut d, &model, Input::Enter);
    let m = &mtexts(&d)[0];
    let c = m.columns.as_deref().unwrap();
    assert_eq!((c.kind, c.count), (ColumnKind::Static, 3));
    assert!(near(c.width, (62.0 - 4.0) / 3.0) && near(c.gutter, 2.0));
    assert!(near(m.defined_height, 0.0) && near(m.width, c.width));

    let mut d = Drafting::new();
    line.input(&mut d, &model, typed("t"));
    line.input(&mut d, &model, typed("c"));
    let r = line.input(&mut d, &model, typed("d"));
    assert_eq!(prompt(&r), "Gutter width");
    line.input(&mut d, &model, typed("1"));
    line.input(&mut d, &model, typed("30"));
    line.input(&mut d, &model, typed("0,0"));
    line.input(&mut d, &model, typed("20,-5"));
    line.input(&mut d, &model, typed("Flowing"));
    line.input(&mut d, &model, Input::Enter);
    let m = &mtexts(&d)[0];
    let c = m.columns.as_deref().unwrap();
    assert_eq!(c.kind, ColumnKind::Dynamic);
    assert!(c.auto_height && near(c.width, 20.0) && near(m.defined_height, 30.0));

    let mut d = Drafting::new();
    for t in ["t", "c", "s", "3", "10", "a", "0,0", "15,-5"] {
        line.input(&mut d, &model, typed(t));
    }
    let r = line.input(&mut d, &model, typed("Narrow"));
    assert!(r.message.is_some(), "too narrow for its columns");
    assert!(mtexts(&d).is_empty());
}
