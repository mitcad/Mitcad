// SPDX-License-Identifier: MIT
//! Tests of Match Properties' special properties (mitcad#5228).

use super::*;
use crate::entity::{Color, Common, MText, Polyline, Vertex};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

fn polyline(width: f64) -> EntityKind {
    EntityKind::Polyline(Polyline {
        vertices: vec![Vertex::at([0.0, 0.0]), Vertex::at([10.0, 0.0])],
        closed: false,
        width,
        linetype_gen: false,
        curve: None,
    })
}

fn mtext(style: Handle, height: f64) -> EntityKind {
    EntityKind::MText(MText {
        at: [0.0, 10.0],
        height,
        width: 0.0,
        attachment: 1,
        rotation: 0.0,
        style,
        text: "Note".to_string(),
        line_spacing: 1.0,
        ..MText::default()
    })
}

fn entity(d: &Drafting, h: Handle) -> Entity {
    (**d.space(&SpaceId::Model).unwrap().get(h).unwrap()).clone()
}

#[test]
fn a_polyline_takes_the_width_only_with_its_setting() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let mut red = Common::on(layer);
    red.color = Color::Index(1);
    let source = d.add(&SpaceId::Model, red, polyline(2.0)).unwrap();
    let target = d
        .add(&SpaceId::Model, Common::on(layer), polyline(0.0))
        .unwrap();
    let from = entity(&d, source);
    let mut to = entity(&d, target);
    match_entity(&from, &mut to, &MatchProperty::ALL, &d.tables);
    assert_eq!(to.common.color, Color::Index(1));
    assert!(matches!(&to.kind, EntityKind::Polyline(p) if p.width == 0.0));
    match_entity(&from, &mut to, &[MatchProperty::Polyline], &d.tables);
    assert!(matches!(&to.kind, EntityKind::Polyline(p) if p.width == 2.0));
}

#[test]
fn a_text_takes_the_style_and_height_and_other_kinds_nothing() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let style = d.tables.current_text_style;
    let source = d
        .add(&SpaceId::Model, Common::on(layer), mtext(style, 5.0))
        .unwrap();
    let target = d
        .add(&SpaceId::Model, Common::on(layer), mtext(Handle::NONE, 2.5))
        .unwrap();
    let line = d
        .add(&SpaceId::Model, Common::on(layer), polyline(1.0))
        .unwrap();
    let from = entity(&d, source);
    let mut to = entity(&d, target);
    match_entity(&from, &mut to, &MatchProperty::EVERY, &d.tables);
    assert!(matches!(&to.kind, EntityKind::MText(t) if t.height == 5.0 && t.style == style));
    let mut other = entity(&d, line);
    let before = other.kind.clone();
    match_entity(&from, &mut other, &MatchProperty::EVERY, &d.tables);
    assert_eq!(other.kind, before);
}

#[test]
fn every_property_has_an_id_and_a_name() {
    for p in MatchProperty::EVERY {
        assert!(!p.id().is_empty() && !p.name().is_empty());
        let json = serde_json::to_value(p).unwrap();
        assert_eq!(json, serde_json::json!(p.id()));
    }
}

#[test]
fn copies_tells_which_kinds_take_a_special_property() {
    let style = Handle::NONE;
    let (text, line) = (mtext(style, 2.5), polyline(1.0));
    assert!(copies(MatchProperty::Text, &text, &text));
    assert!(!copies(MatchProperty::Text, &text, &line));
    assert!(copies(MatchProperty::Polyline, &line, &line));
    assert!(!copies(MatchProperty::Hatch, &line, &line));
    for general in MatchProperty::ALL {
        assert!(copies(general, &text, &line), "{general:?}");
    }
}
