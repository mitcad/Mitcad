// SPDX-License-Identifier: MIT
//! Tests of the renderer's texts, multileaders and tables (mitcad#4744).

use std::collections::HashSet;

use super::super::{PenGroup, TextRun, ViewSpec, ViewTiles, render_view};
use super::table_cells;
use crate::entity::{Common, EntityKind, MText, Text};
use crate::handle::Handle;
use crate::kinds::{MLeader, MLeaderBranch, MLeaderContent, TableCell, TableEntity};
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};
use crate::text::fonts::text_width;
use crate::text::style::TextStyleEdit;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn render(d: &Drafting) -> ViewTiles {
    let spec = ViewSpec {
        window: Rect::new([-50.0, -50.0], [150.0, 150.0]),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    render_view(d, &SpaceId::Model, &spec, &HashSet::new(), &|_| false).unwrap()
}

fn groups(v: &ViewTiles) -> Vec<&PenGroup> {
    v.tiles.iter().flat_map(|t| t.groups.iter()).collect()
}

fn texts(v: &ViewTiles) -> Vec<&TextRun> {
    groups(v).into_iter().flat_map(|g| g.texts.iter()).collect()
}

fn add(d: &mut Drafting, kind: EntityKind) {
    let layer = d.tables.current_layer;
    d.add(&SpaceId::Model, Common::on(layer), kind).unwrap();
}

/// A text is drawn in its style's font, slant and mirroring, as wide as
/// its layout; an underline is a line under it.
#[test]
fn texts_take_their_style() {
    let mut d = Drafting::new();
    let style = {
        let mut seed = d.seed;
        let tables = d.tables_mut();
        let style = tables.add_text_style(&mut seed, "Notes").unwrap();
        let edit = TextStyleEdit {
            font: Some("DejaVu Sans".to_string()),
            ..TextStyleEdit::default()
        };
        tables.edit_text_style(style, &edit).unwrap();
        d.seed = seed;
        style
    };
    add(
        &mut d,
        EntityKind::Text(Text {
            at: [0.0, 0.0],
            align_at: None,
            height: 2.0,
            text: "%%uAB".to_string(),
            rotation: 0.0,
            width_factor: 1.0,
            oblique: 0.25,
            style,
            halign: 0,
            valign: 0,
            flags: 2,
        }),
    );
    let v = render(&d);
    let runs = texts(&v);
    assert_eq!(runs.len(), 1);
    let ab = runs[0];
    assert_eq!(ab.font, "DejaVu Sans");
    assert!(near(ab.width, text_width("AB", 2.0)) && near(ab.oblique, 0.25));
    assert_eq!(ab.mirror, 2);
    let lines: usize = groups(&v).iter().map(|g| g.lines.len()).sum();
    assert_eq!(lines, 1);
    // The run's JSON names its font; the sheets' font is left out.
    let json = serde_json::to_value(ab).unwrap();
    assert_eq!(json["font"], "DejaVu Sans");
    assert_eq!(json["mirror"], 2);
}

/// A text in a shape font (mitcad#4903) is drawn as the font's strokes,
/// lines of its pen as wide as its layout, not a run for the app to
/// paint; the font missing from the font folders, MitCad Lines draws it.
#[test]
fn shape_font_texts_are_drawn_as_strokes() {
    let mut d = Drafting::new();
    let style = {
        let mut seed = d.seed;
        let tables = d.tables_mut();
        let style = tables.add_text_style(&mut seed, "Shapes").unwrap();
        let edit = TextStyleEdit {
            font: Some("nofont.shx".to_string()),
            ..TextStyleEdit::default()
        };
        tables.edit_text_style(style, &edit).unwrap();
        d.seed = seed;
        style
    };
    add(
        &mut d,
        EntityKind::Text(Text {
            at: [0.0, 0.0],
            align_at: None,
            height: 5.0,
            text: "HE".to_string(),
            rotation: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            style,
            halign: 0,
            valign: 0,
            flags: 0,
        }),
    );
    let v = render(&d);
    assert!(texts(&v).is_empty(), "no text run for a shape font");
    let lines: Vec<&Vec<f64>> = groups(&v).iter().flat_map(|g| g.lines.iter()).collect();
    assert!(!lines.is_empty());
    let xs = lines.iter().flat_map(|l| l.iter().step_by(2).copied());
    let (low, high) = xs.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
    let width = d.tables.text_style_for(style).metrics.advance('H') * 5.0
        + d.tables.text_style_for(style).metrics.advance('E') * 5.0;
    assert!(low >= -1e-9 && high <= width + 1e-9, "{low} {high} {width}");
    assert!(high > width / 2.0);
}

/// A multiline text: a run per line and per format.
#[test]
fn multiline_texts_by_format() {
    let mut d = Drafting::new();
    let style = d.tables.current_text_style;
    add(
        &mut d,
        EntityKind::MText(MText {
            at: [0.0, 20.0],
            height: 2.0,
            width: 0.0,
            attachment: 1,
            rotation: 0.0,
            style,
            text: "plain {\\fArial|b1;bold}\\Pnext".to_string(),
            line_spacing: 1.0,
            ..Default::default()
        }),
    );
    let v = render(&d);
    let runs = texts(&v);
    let shown: Vec<&str> = runs.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(shown, ["plain", "bold", "next"]);
    assert!(runs[1].bold && runs[1].font == "Arial");
    assert!(near(runs[1].at[0], text_width("plain ", 2.0)));
}

/// A multileader: its line to the landing, an arrowhead at its start, its
/// dogleg and its text.
#[test]
fn multileaders_draw_lines_arrows_and_text() {
    let mut d = Drafting::new();
    let style = d.tables.current_text_style;
    add(
        &mut d,
        EntityKind::MLeader(Box::new(MLeader {
            style: Handle::NONE,
            leader_type: 1,
            landing: true,
            dogleg: true,
            arrow: None,
            arrow_size: 3.0,
            landing_gap: 1.0,
            scale: 1.0,
            content: MLeaderContent::Text {
                text: "Weld".to_string(),
                at: [22.0, 21.0],
                height: 2.5,
                style,
                width: 0.0,
                attachment: 1,
                rotation: 0.0,
            },
            leaders: vec![MLeaderBranch {
                landing: [10.0, 20.0],
                direction: [1.0, 0.0],
                dogleg_length: 10.0,
                lines: vec![vec![[0.0, 0.0]]],
            }],
            extra: Vec::new(),
        })),
    );
    let v = render(&d);
    let g = groups(&v);
    let lines: Vec<&Vec<f64>> = g.iter().flat_map(|g| g.lines.iter()).collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], &vec![0.0, 0.0, 10.0, 20.0]);
    assert_eq!(lines[1], &vec![10.0, 20.0, 20.0, 20.0]);
    let fills: usize = g.iter().map(|g| g.fills.len()).sum();
    assert_eq!(fills, 1);
    // The arrowhead: its tip at the line's start, 3 long along the line.
    let ring = &g.iter().find_map(|g| g.fills.first()).unwrap()[0];
    assert!(near(ring[0], 0.0) && near(ring[1], 0.0), "{ring:?}");
    let base = [(ring[2] + ring[4]) / 2.0, (ring[3] + ring[5]) / 2.0];
    assert!(near(base[0].hypot(base[1]), 3.0), "{ring:?}");
    assert!(near(base[1], 2.0 * base[0]), "{ring:?}");
    let runs = texts(&v);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].text, "Weld");
    assert!(near(runs[0].at[1], 21.0 - 2.5));
}

fn table() -> TableEntity {
    let cell = |text: &str| TableCell {
        kind: 1,
        text: text.to_string(),
        span: [1, 1],
        merged: false,
        block: None,
        rotation: 0.0,
    };
    let mut title = cell("Parts");
    title.span = [2, 1];
    let mut covered = cell("");
    covered.merged = true;
    TableEntity {
        block: None,
        at: [0.0, 100.0],
        direction: [1.0, 0.0],
        style: Handle::NONE,
        row_heights: vec![10.0, 8.0],
        column_widths: vec![30.0, 20.0],
        cells: vec![title, covered, cell("Bolt"), cell("4")],
        extra: Vec::new(),
    }
}

/// A table without a block: its cells' borders and texts, a merged cell
/// left out under the one spanning it.
#[test]
fn tables_draw_their_cells() {
    let d = Drafting::new();
    let cells = table_cells(&table(), &d.tables);
    assert_eq!(cells.len(), 3);
    assert_eq!(
        cells[0].corners,
        [[0.0, 100.0], [50.0, 100.0], [50.0, 90.0], [0.0, 90.0]]
    );
    let bolt = cells[1].text.as_ref().unwrap();
    assert_eq!(bolt.text, "Bolt");
    // Top left inside the margins, a third of the row high without a
    // style.
    assert!(near(bolt.at[0], 1.5) && near(bolt.at[1], 88.5));
    assert!(near(bolt.height, 8.0 / 3.0));

    let mut d = Drafting::new();
    add(&mut d, EntityKind::Table(Box::new(table())));
    let v = render(&d);
    let lines: usize = groups(&v).iter().map(|g| g.lines.len()).sum();
    assert_eq!(lines, 3);
    let shown: Vec<&str> = texts(&v).iter().map(|r| r.text.as_str()).collect();
    assert_eq!(shown, ["Parts", "Bolt", "4"]);
}
