// SPDX-License-Identifier: MIT
//! Tests of Sketch Mode's Dimension (mitcad#5926) through the command
//! line: a line's length, a circle's diameter, an arc's radius, the angle
//! of a second line clicked where the label would go, and Points; each an
//! annotational dimensional constraint placed where clicked, driven by the
//! value or the expression typed; Enter keeps the value as drawn.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

use mitcad_expr::Quantity;

use mitcad_geom2d::geometry::P2;

use super::{CommandLine, Ending, Input, Registry, Response};
use crate::constraint::marks::{dimension_entity, marks};
use crate::constraint::{self, Constraint, Form, Kind, Part};
use crate::entity::{Arc, Circle, Common, EntityKind, Line};
use crate::handle::Handle;
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};

const MODEL: SpaceId = SpaceId::Model;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6 * (1.0 + a.abs().max(b.abs()))
}

struct Bench {
    d: Drafting,
    cl: CommandLine,
}

impl Bench {
    fn new() -> Bench {
        Bench {
            d: Drafting::new(),
            cl: CommandLine::new(Registry::standard()),
        }
    }

    fn add(&mut self, kind: EntityKind) -> Handle {
        let layer = self.d.tables.current_layer;
        self.d.add(&MODEL, Common::on(layer), kind).unwrap()
    }

    fn line(&mut self, a: P2, b: P2) -> Handle {
        self.add(EntityKind::Line(Line { start: a, end: b }))
    }

    fn line_of(&self, h: Handle) -> Line {
        match &self.d.model.get(h).unwrap().kind {
            EntityKind::Line(l) => l.clone(),
            other => panic!("not a line: {other:?}"),
        }
    }

    fn give(&mut self, input: Input) -> Response {
        self.cl.input(&mut self.d, &MODEL, input)
    }

    fn typed(&mut self, t: &str) -> Response {
        self.give(Input::Text {
            text: t.to_string(),
            cursor: None,
        })
    }

    fn pick(&mut self, handle: Handle, at: P2) -> Response {
        self.give(Input::Pick { handle, at })
    }

    fn click(&mut self, at: P2) -> Response {
        self.give(Input::Point { at })
    }

    fn last(&self) -> Constraint {
        self.d
            .constraints
            .iter()
            .last()
            .map(|c| (**c).clone())
            .unwrap()
    }
}

fn prompt(r: &Response) -> &str {
    r.prompt.as_ref().map_or("", |p| p.prompt.as_str())
}

fn finished(r: &Response) {
    assert_eq!(r.ended, Some(Ending::Finished), "{r:?}");
}

fn length(l: &Line) -> f64 {
    (l.end[0] - l.start[0]).hypot(l.end[1] - l.start[1])
}

#[test]
fn a_line_picked_takes_its_length_annotational_where_clicked() {
    let mut b = Bench::new();
    let a = b.line([0.0, 0.0], [40.0, 0.0]);
    let r = b.typed("sketch_dimension");
    assert_eq!(prompt(&r), "Select a line, a circle or an arc");
    let r = b.pick(a, [20.0, 0.0]);
    assert_eq!(
        prompt(&r),
        "Click where the dimension goes, or select a second line for an angle"
    );
    let r = b.click([20.0, 8.0]);
    assert_eq!(prompt(&r), "Value or expression");
    assert_eq!(r.prompt.as_ref().unwrap().default.as_deref(), Some("40"));
    finished(&b.give(Input::Enter));
    let c = b.last();
    assert_eq!(c.kind, Kind::Aligned);
    assert_eq!(c.refs.len(), 1);
    assert_eq!(c.refs[0].entity, a);
    let dim = c.dimensional.as_ref().unwrap();
    assert_eq!((dim.name.as_str(), dim.expression.as_str()), ("d1", "40"));
    // The form Sketch Mode gives: a dimension that is plotted.
    assert_eq!(dim.form, Form::Annotational);
    assert_eq!(dim.text_at, Some([20.0, 8.0]));
    assert!(near(length(&b.line_of(a)), 40.0));
    let EntityKind::Dimension(drawn) = dimension_entity(&b.d, &MODEL, &c).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(drawn.text, "d1=<>");
    // The view's marks: no dynamic value, its label where it is picked
    // and edited.
    let window = Rect::new([-100.0, -100.0], [100.0, 100.0]);
    let shown = marks(&b.d, &MODEL, &window, 0.1).unwrap();
    assert!(shown.dynamic.is_empty());
    assert_eq!(shown.labels.len(), 1);
    assert_eq!(shown.labels[0].constraint, c.handle);
    assert_eq!(shown.labels[0].name, "d1");
    assert_eq!(shown.labels[0].at, drawn.text_at);
}

#[test]
fn an_expression_drives_the_length_and_stays_on_the_label() {
    let mut b = Bench::new();
    let a = b.line([0.0, 0.0], [10.0, 0.0]);
    b.typed("sketch_dimension");
    b.pick(a, [5.0, 0.0]);
    b.click([5.0, 6.0]);
    finished(&b.typed("2*6"));
    assert!(near(length(&b.line_of(a)), 12.0));
    let c = b.last();
    let dim = c.dimensional.as_ref().unwrap();
    assert_eq!(dim.expression, "2*6");
    assert_eq!(dim.form, Form::Annotational);
    let EntityKind::Dimension(drawn) = dimension_entity(&b.d, &MODEL, &c).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(drawn.text, "d1=2*6");
    // The formula changed: the line follows, the label says the new one.
    constraint::set_expression(
        &mut b.d,
        c.handle,
        "3*5",
        &BTreeMap::<String, Quantity>::new(),
    )
    .unwrap();
    assert!(near(length(&b.line_of(a)), 15.0));
    let c = b.last();
    let EntityKind::Dimension(drawn) = dimension_entity(&b.d, &MODEL, &c).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(drawn.text, "d1=3*5");
}

#[test]
fn a_circle_takes_its_diameter_and_an_arc_its_radius() {
    let mut b = Bench::new();
    let circle = b.add(EntityKind::Circle(Circle {
        center: [0.0, 0.0],
        radius: 5.0,
    }));
    let arc = b.add(EntityKind::Arc(Arc {
        center: [50.0, 0.0],
        radius: 4.0,
        start_angle: 0.0,
        end_angle: FRAC_PI_2,
    }));
    b.typed("sketch_dimension");
    b.pick(circle, [5.0, 0.0]);
    let r = b.click([9.0, 9.0]);
    assert_eq!(prompt(&r), "Value or expression");
    assert_eq!(r.prompt.as_ref().unwrap().default.as_deref(), Some("10"));
    finished(&b.typed("16"));
    let c = b.last();
    assert_eq!(c.kind, Kind::Diameter);
    assert_eq!(c.dimensional.as_ref().unwrap().form, Form::Annotational);
    match &b.d.model.get(circle).unwrap().kind {
        EntityKind::Circle(c) => assert!(near(c.radius, 8.0)),
        other => panic!("{other:?}"),
    }

    b.typed("sketch_dimension");
    b.pick(arc, [50.0 + 4.0 * 0.5f64.sqrt(), 4.0 * 0.5f64.sqrt()]);
    // An arc gives no angle by a second line: its label is placed.
    let r = b.click([60.0, 10.0]);
    assert_eq!(prompt(&r), "Value or expression");
    finished(&b.typed("7"));
    let c = b.last();
    assert_eq!(c.kind, Kind::Radius);
    match &b.d.model.get(arc).unwrap().kind {
        EntityKind::Arc(a) => assert!(near(a.radius, 7.0)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_second_line_clicked_gives_the_angle_between_the_two() {
    let mut b = Bench::new();
    let a = b.line([0.0, 0.0], [10.0, 0.0]);
    let c = b.line([0.0, 0.0], [0.0, 10.0]);
    b.typed("sketch_dimension");
    b.pick(a, [5.0, 0.0]);
    let r = b.pick(c, [0.0, 5.0]);
    assert_eq!(prompt(&r), "Click where the dimension goes");
    let r = b.click([6.0, 6.0]);
    assert_eq!(r.prompt.as_ref().unwrap().default.as_deref(), Some("90"));
    finished(&b.typed("60"));
    let made = b.last();
    assert_eq!(made.kind, Kind::Angular);
    assert_eq!(made.dimensional.as_ref().unwrap().form, Form::Annotational);
    let angle = constraint::measure(&b.d, &MODEL, Kind::Angular, &made.refs).unwrap();
    assert!(near(angle, 60f64.to_radians()), "{angle}");
}

#[test]
fn points_takes_the_distance_between_two_points() {
    let mut b = Bench::new();
    let a = b.line([0.0, 0.0], [10.0, 0.0]);
    let c = b.line([0.0, 5.0], [10.0, 5.0]);
    b.typed("sketch_dimension");
    let r = b.typed("points");
    assert_eq!(prompt(&r), "Select the first point");
    b.pick(a, [0.1, 0.0]);
    let r = b.pick(c, [0.1, 5.0]);
    assert_eq!(prompt(&r), "Click where the dimension goes");
    b.click([-5.0, 2.5]);
    finished(&b.typed("8"));
    let made = b.last();
    assert_eq!(made.kind, Kind::Aligned);
    assert_eq!(made.refs[0].part, Part::Start);
    assert_eq!(made.refs[1].part, Part::Start);
    let distance = constraint::measure(&b.d, &MODEL, Kind::Aligned, &made.refs).unwrap();
    assert!(near(distance, 8.0), "{distance}");
}

#[test]
fn what_cannot_be_dimensioned_is_refused_and_asked_again() {
    let mut b = Bench::new();
    let a = b.line([0.0, 0.0], [10.0, 0.0]);
    b.typed("sketch_dimension");
    b.pick(a, [5.0, 0.0]);
    // The same line again is no angle.
    let r = b.pick(a, [6.0, 0.0]);
    assert!(r.message.is_some(), "{r:?}");
    assert_eq!(
        prompt(&r),
        "Click where the dimension goes, or select a second line for an angle"
    );
    b.click([5.0, 5.0]);
    // A value a length cannot have.
    let r = b.typed("0");
    assert!(r.message.is_some(), "{r:?}");
    assert_eq!(prompt(&r), "Value or expression");
    finished(&b.typed("12"));
    assert!(near(length(&b.line_of(a)), 12.0));
}
