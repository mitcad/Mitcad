// SPDX-License-Identifier: MIT
//! Tests of Leader, Multileader and Table (mitcad#4744).

use super::super::{CommandLine, Ending, Input, Registry, Response};
use crate::entity::{Entity, EntityKind};
use crate::kinds::MLeaderContent;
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

fn all(d: &Drafting) -> Vec<Entity> {
    d.model.iter().map(|e| (**e).clone()).collect()
}

/// Leader: points until Enter, then a text it points from.
#[test]
fn leader_points_from_its_text() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, typed("LE"));
    assert_eq!(r.command.as_deref(), Some("leader"));
    assert_eq!(prompt(&r), "Arrowhead point");
    line.input(&mut d, &model, typed("0,0"));
    let r = line.input(&mut d, &model, Input::Enter);
    assert!(r.message.is_some(), "one point is no leader");
    line.input(&mut d, &model, typed("10,10"));
    line.input(&mut d, &model, typed("15,10"));
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(prompt(&r), "Annotation text");
    let r = line.input(&mut d, &model, typed("See note"));
    assert_eq!(r.ended, Some(Ending::Finished));
    let e = all(&d);
    assert_eq!(e.len(), 2);
    let EntityKind::Leader(l) = &e[0].kind else {
        panic!("{:?}", e[0].kind);
    };
    assert_eq!(l.vertices, vec![[0.0, 0.0], [10.0, 10.0], [15.0, 10.0]]);
    assert_eq!(l.annotation, Some(e[1].handle));
    assert_eq!(l.style, d.tables.current_dim_style);
    let EntityKind::MText(m) = &e[1].kind else {
        panic!("{:?}", e[1].kind);
    };
    assert_eq!((m.text.as_str(), m.attachment), ("See note", 4));
    assert!(m.at[0] > 15.0 && (m.at[1] - 10.0).abs() < 1e-9);
}

/// Multileader: arrowhead, landing, text; to the left it lands leftwards.
#[test]
fn multileader_lands_its_text() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, typed("mld"));
    assert_eq!(r.command.as_deref(), Some("mleader"));
    line.input(&mut d, &model, typed("20,0"));
    let r = line.input(&mut d, &model, typed("10,5"));
    assert_eq!(prompt(&r), "Text");
    let r = line.input(&mut d, &model, typed("Weld"));
    assert_eq!(r.ended, Some(Ending::Finished));
    let e = all(&d);
    let EntityKind::MLeader(m) = &e[0].kind else {
        panic!("{:?}", e[0].kind);
    };
    assert_eq!(m.leaders.len(), 1);
    assert_eq!(m.leaders[0].landing, [10.0, 5.0]);
    assert_eq!(m.leaders[0].direction, [-1.0, 0.0]);
    assert_eq!(m.leaders[0].lines, vec![vec![[20.0, 0.0]]]);
    match &m.content {
        MLeaderContent::Text {
            text,
            at,
            attachment,
            height,
            ..
        } => {
            assert_eq!(text, "Weld");
            assert!(at[0] < 10.0 && (at[1] - 5.0).abs() < 1e-9);
            assert_eq!(*attachment, 6);
            assert!((height - 2.5).abs() < 1e-9);
        }
        other => panic!("{other:?}"),
    }
    // It draws: lines, an arrowhead and its text.
    assert!(m.arrow_size > 0.0);
}

/// Table: corner, columns, rows, then the cells' texts in turn.
#[test]
fn table_fills_its_cells() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, typed("tb"));
    assert_eq!(r.command.as_deref(), Some("table"));
    line.input(&mut d, &model, typed("0,100"));
    let r = line.input(&mut d, &model, typed("2"));
    assert_eq!(prompt(&r), "Rows");
    let r = line.input(&mut d, &model, typed("0"));
    assert!(r.message.is_some(), "no rows");
    let r = line.input(&mut d, &model, typed("2"));
    assert_eq!(prompt(&r), "Text of row 1, column 1");
    line.input(&mut d, &model, typed("Part"));
    line.input(&mut d, &model, typed("Count"));
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(prompt(&r), "Text of row 2, column 2");
    let r = line.input(&mut d, &model, typed("4"));
    assert_eq!(r.ended, Some(Ending::Finished));
    let e = all(&d);
    let EntityKind::Table(t) = &e[0].kind else {
        panic!("{:?}", e[0].kind);
    };
    assert_eq!(t.at, [0.0, 100.0]);
    assert_eq!((t.row_heights.len(), t.column_widths.len()), (2, 2));
    let texts: Vec<&str> = t.cells.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["Part", "Count", "", "4"]);
    // Its cells' texts are a third of its rows.
    assert!((t.row_heights[0] - 7.5).abs() < 1e-9);
}
