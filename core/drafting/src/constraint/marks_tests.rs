// SPDX-License-Identifier: MIT
//! Tests of what a view draws of the constraints (mitcad#4753): the
//! symbols beside each object, only in the window and only while shown;
//! the dynamic dimensional constraints with their labels and shapes; the
//! fully constrained entities' outlines; a group that does not hold on its
//! geometry marked conflicting; the annotational ones as dimensions in a
//! tile of their own; the display setting saved with the header.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

use mitcad_expr::Quantity;
use mitcad_geom2d::geometry::P2;

use super::*;
use crate::constraint::{NewConstraint, add, keep_counted, unsolved_message};
use crate::entity::{Circle, EntityKind, Line};
use crate::header::Header;
use crate::render::{CONSTRAINTS_TOKEN, ViewSpec, render_view};

const MODEL: SpaceId = SpaceId::Model;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6 * (1.0 + a.abs().max(b.abs()))
}

fn near_p(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn no_parameters() -> BTreeMap<String, Quantity> {
    BTreeMap::new()
}

fn line(d: &mut Drafting, start: P2, end: P2) -> Handle {
    let common = d.new_common();
    d.add(&MODEL, common, EntityKind::Line(Line { start, end }))
        .unwrap()
}

fn circle(d: &mut Drafting, center: P2, radius: f64) -> Handle {
    let common = d.new_common();
    d.add(
        &MODEL,
        common,
        EntityKind::Circle(Circle { center, radius }),
    )
    .unwrap()
}

fn constrain(d: &mut Drafting, kind: Kind, refs: Vec<Ref>) -> Handle {
    add(d, &MODEL, NewConstraint::new(kind, refs), &no_parameters()).unwrap()
}

fn dimension(
    d: &mut Drafting,
    kind: Kind,
    refs: Vec<Ref>,
    expression: Option<&str>,
    form: Form,
) -> Handle {
    let mut new = NewConstraint::new(kind, refs);
    new.expression = expression.map(str::to_owned);
    new.form = form;
    add(d, &MODEL, new, &no_parameters()).unwrap()
}

fn everything() -> Rect {
    Rect::new([-1000.0, -1000.0], [1000.0, 1000.0])
}

fn marks_of(d: &Drafting, window: &Rect) -> Marks {
    marks(d, &MODEL, window, 0.01).expect("the space has constraints")
}

#[test]
fn a_space_without_constraints_has_no_marks() {
    let mut d = Drafting::new();
    line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    assert!(marks(&d, &MODEL, &everything(), 0.01).is_none());
}

#[test]
fn a_geometric_constraint_has_a_symbol_beside_each_object_it_holds() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [0.0, 5.0], [10.0, 6.0]);
    let c = constrain(&mut d, Kind::Parallel, vec![Ref::whole(a), Ref::whole(b)]);
    let m = marks_of(&d, &everything());
    assert!(m.symbols_shown && m.dynamic_shown);
    assert_eq!(m.groups, 1);
    assert_eq!(m.unmet, 0);
    assert_eq!(m.symbols.len(), 2);
    for s in &m.symbols {
        assert_eq!(s.constraint, c);
        assert_eq!(s.kind, Kind::Parallel);
        assert_eq!(s.state, None);
    }
    // By the middle of each line.
    for h in [a, b] {
        let s = m.symbols.iter().find(|s| s.entity == h).unwrap();
        let EntityKind::Line(l) = &d.model.get(h).unwrap().kind else {
            unreachable!()
        };
        let middle = [(l.start[0] + l.end[0]) / 2.0, (l.start[1] + l.end[1]) / 2.0];
        assert!(near_p(s.at, middle));
    }
    // A window round the first line alone: its symbol, not the other's.
    let m = marks_of(&d, &Rect::new([-1.0, -1.0], [11.0, 1.0]));
    assert_eq!(m.symbols.len(), 1);
    assert_eq!(m.symbols[0].entity, a);
    // A window of nothing: no group looked into.
    let m = marks_of(&d, &Rect::new([500.0, 500.0], [600.0, 600.0]));
    assert_eq!(m.groups, 0);
    assert!(m.symbols.is_empty());
}

#[test]
fn a_point_constraint_is_drawn_by_its_point() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [10.0, 0.0], [10.0, 8.0]);
    constrain(
        &mut d,
        Kind::Coincident,
        vec![Ref::new(a, Part::End), Ref::new(b, Part::Start)],
    );
    let m = marks_of(&d, &everything());
    assert_eq!(m.symbols.len(), 2);
    assert!(m.symbols.iter().all(|s| near_p(s.at, [10.0, 0.0])));
}

#[test]
fn a_fixed_line_is_fully_constrained_and_outlined() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    line(&mut d, [0.0, 5.0], [10.0, 5.0]);
    constrain(&mut d, Kind::Fix, vec![Ref::whole(a)]);
    let m = marks_of(&d, &everything());
    assert_eq!(m.fully, 1);
    assert_eq!(m.fully_constrained, vec![vec![0.0, 0.0, 10.0, 0.0]]);
    assert_eq!(m.symbols.len(), 1);
    assert_eq!(m.symbols[0].kind, Kind::Fix);
    // A free one is not outlined.
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 1.0]);
    constrain(&mut d, Kind::Horizontal, vec![Ref::whole(a)]);
    let m = marks_of(&d, &everything());
    assert_eq!(m.fully, 0);
    assert!(m.fully_constrained.is_empty());
}

#[test]
fn a_circle_outline_closes_within_the_tolerance() {
    let lines = outline(
        &EntityKind::Circle(Circle {
            center: [0.0, 0.0],
            radius: 10.0,
        }),
        0.01,
    );
    assert_eq!(lines.len(), 1);
    let flat = &lines[0];
    let n = flat.len();
    assert!(near(flat[0], flat[n - 2]) && near(flat[1], flat[n - 1]));
    for p in flat.chunks(2) {
        assert!(near(p[0].hypot(p[1]), 10.0));
    }
    // A chord is farthest inside the circle at its middle.
    let points: Vec<P2> = flat.chunks(2).map(|p| [p[0], p[1]]).collect();
    for w in points.windows(2) {
        let middle = [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0];
        let from_center = middle[0].hypot(middle[1]);
        assert!(from_center >= 10.0 - 0.01 - 1e-6, "{from_center}");
    }
}

#[test]
fn a_group_that_does_not_hold_as_drawn_is_marked_conflicting() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 1.0]);
    constrain(&mut d, Kind::Horizontal, vec![Ref::whole(a)]);
    assert_eq!(marks_of(&d, &everything()).unmet, 0);
    // Changed without following the constraints (a parameter change the
    // group could not reach leaves it so too).
    d.model.modify(a, |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            l.end = [10.0, 4.0];
        }
    });
    let m = marks_of(&d, &everything());
    assert_eq!(m.unmet, 1);
    assert_eq!(m.symbols[0].state, Some(MarkState::Conflicting));
    assert_eq!(m.fully, 0);
}

#[test]
fn an_edit_that_every_group_follows_counts_none_unsolved() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 1.0]);
    let b = line(&mut d, [10.0, 0.0], [10.0, 8.0]);
    constrain(
        &mut d,
        Kind::Coincident,
        vec![Ref::new(a, Part::End), Ref::new(b, Part::Start)],
    );
    let before = d.clone();
    d.model.modify(a, |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            l.end = [12.0, 2.0];
        }
    });
    let kept = keep_counted(&before, &mut d);
    assert_eq!(kept.removed, 0);
    assert_eq!(kept.unsolved, 0);
    assert_eq!(unsolved_message(0), None);
    assert_eq!(
        unsolved_message(2).as_deref(),
        Some(
            "2 groups of constrained objects cannot follow the edit: their constraints are \
             marked as conflicting."
        )
    );
    assert!(unsolved_message(1).is_some());
}

#[test]
fn dynamic_dimensional_constraints_have_their_label_and_shape() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let e = line(&mut d, [50.0, 0.0], [60.0, 0.0]);
    let f = line(&mut d, [50.0, 0.0], [50.0, 10.0]);
    let c = circle(&mut d, [30.0, 0.0], 4.0);
    let length = dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(a)],
        Some("25"),
        Form::Dynamic,
    );
    dimension(
        &mut d,
        Kind::Angular,
        vec![Ref::whole(e), Ref::whole(f)],
        None,
        Form::Dynamic,
    );
    dimension(
        &mut d,
        Kind::Radius,
        vec![Ref::whole(c)],
        Some("d1/5"),
        Form::Dynamic,
    );
    let m = marks_of(&d, &everything());
    assert_eq!(m.dynamic.len(), 3);
    let by_name = |name: &str| m.dynamic.iter().find(|x| x.name == name).unwrap();
    let d1 = by_name("d1");
    assert_eq!(d1.constraint, length);
    assert_eq!(d1.text, "d1=25");
    match &d1.shape {
        MarkShape::Linear { a: p, b: q, angle } => {
            assert!(near((q[0] - p[0]).hypot(q[1] - p[1]), 25.0));
            assert!(near(*angle, 0.0));
        }
        other => panic!("{other:?}"),
    }
    let ang1 = by_name("ang1");
    assert_eq!(ang1.text, "ang1=90\u{b0}");
    match &ang1.shape {
        MarkShape::Angular {
            center,
            start,
            sweep,
            ..
        } => {
            assert!(near_p(*center, [50.0, 0.0]));
            assert!(near(*start, 0.0));
            assert!(near(*sweep, FRAC_PI_2));
        }
        other => panic!("{other:?}"),
    }
    let rad1 = by_name("rad1");
    assert_eq!(rad1.text, "rad1=d1/5");
    match &rad1.shape {
        MarkShape::Round {
            radius, diameter, ..
        } => {
            assert!(near(*radius, 5.0));
            assert!(!diameter);
        }
        other => panic!("{other:?}"),
    }
    // Annotational ones are no marks: they are drawn as dimensions.
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(a)],
        None,
        Form::Annotational,
    );
    assert!(marks_of(&d, &everything()).dynamic.is_empty());
}

#[test]
fn hidden_symbols_and_dynamic_constraints_are_left_out() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 1.0]);
    constrain(&mut d, Kind::Horizontal, vec![Ref::whole(a)]);
    dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(a)],
        None,
        Form::Dynamic,
    );
    d.header_mut().constraint_display.symbols = false;
    let m = marks_of(&d, &everything());
    assert!(!m.symbols_shown && m.symbols.is_empty());
    assert_eq!(m.dynamic.len(), 1);
    d.header_mut().constraint_display = ConstraintDisplay {
        symbols: true,
        dynamic: false,
    };
    let m = marks_of(&d, &everything());
    assert!(!m.dynamic_shown && m.dynamic.is_empty());
    assert_eq!(m.symbols.len(), 1);
    // The status stays: the group is still counted.
    assert_eq!(m.groups, 1);
}

#[test]
fn the_display_setting_is_saved_with_the_header_and_old_headers_show_all() {
    let shown = serde_json::to_value(Header::default()).unwrap();
    assert!(shown.get("constraint_display").is_none());
    let mut header = Header::default();
    header.constraint_display.dynamic = false;
    let json = serde_json::to_value(&header).unwrap();
    assert_eq!(
        json["constraint_display"],
        serde_json::json!({"dynamic": false})
    );
    let back: Header = serde_json::from_value(json).unwrap();
    assert_eq!(back.constraint_display, header.constraint_display);
    let old: Header = serde_json::from_str("{}").unwrap();
    assert_eq!(old.constraint_display, ConstraintDisplay::default());
}

#[test]
fn an_annotational_constraint_is_drawn_as_a_dimension_of_its_style() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let h = dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(a)],
        None,
        Form::Annotational,
    );
    let c = d.constraints.get(h).unwrap().clone();
    let e = dimension_entity(&d, &MODEL, &c).unwrap();
    assert_eq!(e.handle, h);
    let EntityKind::Dimension(dim) = &e.kind else {
        panic!("{:?}", e.kind);
    };
    assert_eq!(dim.text, "d1=<>");
    assert_eq!(dim.style, d.tables.current_dim_style);
    assert!(near_p(dim.p13.unwrap(), [0.0, 0.0]));
    assert!(near_p(dim.p14.unwrap(), [10.0, 0.0]));
    // Its line above the line measured, off it.
    assert!(dim.definition[1] > 0.0);
    // An expression is written as typed.
    crate::constraint::set_expression(&mut d, h, "2*6", &no_parameters()).unwrap();
    let c = d.constraints.get(h).unwrap().clone();
    let EntityKind::Dimension(dim) = dimension_entity(&d, &MODEL, &c).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(dim.text, "d1=2*6");
    // In the window, or not.
    assert_eq!(annotational(&d, &MODEL, &everything()).len(), 1);
    assert!(annotational(&d, &MODEL, &Rect::new([500.0, 500.0], [600.0, 600.0])).is_empty());
    // A dynamic one is no dimension.
    let b = line(&mut d, [0.0, 20.0], [10.0, 20.0]);
    let dynamic = dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(b)],
        None,
        Form::Dynamic,
    );
    let c = d.constraints.get(dynamic).unwrap().clone();
    assert!(dimension_entity(&d, &MODEL, &c).is_none());
    assert_eq!(annotational(&d, &MODEL, &everything()).len(), 1);
}

#[test]
fn the_view_draws_the_annotational_constraints_in_a_tile_of_their_own() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let spec = ViewSpec {
        window: everything(),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let none = |_: &Entity| false;
    let tiles = render_view(&d, &MODEL, &spec, &Default::default(), &none).unwrap();
    assert!(
        !tiles
            .chunks
            .iter()
            .any(|t| t.starts_with(CONSTRAINTS_TOKEN))
    );
    dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(a)],
        None,
        Form::Annotational,
    );
    let tiles = render_view(&d, &MODEL, &spec, &Default::default(), &none).unwrap();
    // Its token is the word and a number (mitcad#5132).
    assert!(
        tiles
            .chunks
            .last()
            .is_some_and(|t| t.starts_with(CONSTRAINTS_TOKEN))
    );
    let tile = tiles
        .tiles
        .iter()
        .find(|t| t.token.starts_with(CONSTRAINTS_TOKEN))
        .unwrap();
    assert_eq!(tile.entities, 1);
    // A dynamic one draws no tile.
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(a)],
        None,
        Form::Dynamic,
    );
    let tiles = render_view(&d, &MODEL, &spec, &Default::default(), &none).unwrap();
    assert!(
        !tiles
            .chunks
            .iter()
            .any(|t| t.starts_with(CONSTRAINTS_TOKEN))
    );
}
