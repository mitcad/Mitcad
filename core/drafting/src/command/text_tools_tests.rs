// SPDX-License-Identifier: MIT
//! Tests of Text Style and Edit Text (mitcad#4744).

use super::super::{CommandLine, Ending, Input, Registry, Response};
use crate::entity::{EntityKind, Line, MText};
use crate::handle::Handle;
use crate::kinds::{TableCell, TableEntity};
use crate::space::{Drafting, SpaceId};

fn typed(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn prompt(r: &Response) -> &str {
    r.prompt.as_ref().map_or("", |p| p.prompt.as_str())
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// Text Style: a new style, its font, height, width factor and oblique
/// angle, made current; a refused value leaves it as it was.
#[test]
fn text_style_makes_and_changes_a_style() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, typed("st"));
    assert_eq!(r.command.as_deref(), Some("text_style"));
    assert_eq!(
        r.prompt.as_ref().unwrap().default.as_deref(),
        Some("Standard")
    );
    let r = line.input(&mut d, &model, typed("Titles"));
    assert_eq!(prompt(&r), "Change");
    line.input(&mut d, &model, typed("f"));
    line.input(&mut d, &model, typed("DejaVu Sans"));
    line.input(&mut d, &model, typed("h"));
    line.input(&mut d, &model, typed("5"));
    line.input(&mut d, &model, typed("w"));
    let r = line.input(&mut d, &model, typed("200"));
    assert!(r.message.is_some(), "a width factor over 100");
    line.input(&mut d, &model, typed("0.8"));
    line.input(&mut d, &model, typed("o"));
    line.input(&mut d, &model, typed("15"));
    line.input(&mut d, &model, typed("c"));
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    let handle = d.tables.text_style_named("titles").unwrap();
    assert_eq!(d.tables.current_text_style, handle);
    let style = d.tables.text_style_for(handle);
    assert_eq!(
        (style.name.as_str(), style.font.as_str()),
        ("Titles", "DejaVu Sans")
    );
    assert!(near(style.height, 5.0) && near(style.look.width_factor, 0.8));
    assert!(near(style.look.oblique, 15f64.to_radians()));
    // Undone as one step.
    assert!(
        r.before
            .is_some_and(|b| b.tables.text_style_named("Titles").is_none())
    );
}

fn add(d: &mut Drafting, kind: EntityKind) -> Handle {
    let common = d.new_common();
    d.add(&SpaceId::Model, common, kind).unwrap()
}

/// Edit Text: a multiline text's new text, its old one the default.
#[test]
fn edit_text_changes_a_multiline_text() {
    let mut d = Drafting::new();
    let style = d.tables.current_text_style;
    let h = add(
        &mut d,
        EntityKind::MText(MText {
            at: [0.0, 0.0],
            height: 2.5,
            width: 0.0,
            attachment: 1,
            rotation: 0.0,
            style,
            text: "One\\PTwo".to_string(),
            line_spacing: 1.0,
            ..Default::default()
        }),
    );
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, typed("ed"));
    assert_eq!(r.command.as_deref(), Some("text_edit"));
    assert_eq!(prompt(&r), "Select a text");
    let r = line.input(&mut d, &model, Input::Selection { handles: vec![h] });
    assert_eq!(prompt(&r), "New text");
    assert_eq!(
        r.prompt.as_ref().unwrap().default.as_deref(),
        Some("One\nTwo")
    );
    let r = line.input(&mut d, &model, typed("One\n{\\LTwo}"));
    assert_eq!(r.ended, Some(Ending::Finished));
    let EntityKind::MText(m) = &d.model.get(h).unwrap().kind else {
        panic!();
    };
    assert_eq!(m.text, "One\\P{\\LTwo}");
}

/// Edit Text in a table: the cell by a point in it.
#[test]
fn edit_text_changes_a_table_cell() {
    let mut d = Drafting::new();
    let cell = TableCell {
        kind: 1,
        text: String::new(),
        span: [1, 1],
        merged: false,
        block: None,
        rotation: 0.0,
    };
    let h = add(
        &mut d,
        EntityKind::Table(Box::new(TableEntity {
            block: None,
            at: [0.0, 20.0],
            direction: [1.0, 0.0],
            style: Handle::NONE,
            row_heights: vec![10.0, 10.0],
            column_widths: vec![30.0, 20.0],
            cells: vec![cell; 4],
            extra: Vec::new(),
        })),
    );
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.input(&mut d, &model, typed("ed"));
    let r = line.input(&mut d, &model, Input::Selection { handles: vec![h] });
    assert_eq!(prompt(&r), "Point in the cell");
    let r = line.input(&mut d, &model, typed("100,100"));
    assert!(r.message.is_some(), "outside the table");
    // Row 2, column 2.
    line.input(&mut d, &model, typed("40,5"));
    line.input(&mut d, &model, typed("12"));
    let EntityKind::Table(t) = &d.model.get(h).unwrap().kind else {
        panic!();
    };
    assert_eq!(t.cells[3].text, "12");
    assert!(t.cells[..3].iter().all(|c| c.text.is_empty()));
}

/// Edit Text refuses a line break in a single-line text and other
/// entities.
#[test]
fn edit_text_refusals() {
    let mut d = Drafting::new();
    let style = d.tables.current_text_style_use();
    let text = add(
        &mut d,
        EntityKind::Text(style.text([0.0, 0.0], 2.5, 0.0, "A")),
    );
    let other = add(
        &mut d,
        EntityKind::Line(Line {
            start: [0.0, 10.0],
            end: [10.0, 10.0],
        }),
    );
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.input(&mut d, &model, typed("ed"));
    let r = line.input(
        &mut d,
        &model,
        Input::Selection {
            handles: vec![other],
        },
    );
    assert_eq!(
        r.message.as_deref(),
        Some("Select a text, a multiline text, a multileader or a table.")
    );
    assert_eq!(prompt(&r), "Select a text");
    let r = line.input(
        &mut d,
        &model,
        Input::Selection {
            handles: vec![text],
        },
    );
    assert_eq!(prompt(&r), "New text");
    let r = line.input(&mut d, &model, typed("B\nC"));
    assert!(r.message.is_some());
    let r = line.input(&mut d, &model, typed("B"));
    assert_eq!(r.ended, Some(Ending::Finished));
    let EntityKind::Text(t) = &d.model.get(text).unwrap().kind else {
        panic!();
    };
    assert_eq!(t.text, "B");
}
