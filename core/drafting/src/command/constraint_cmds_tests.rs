// SPDX-License-Identifier: MIT
//! Tests of the constraint commands (mitcad#4753) through the command
//! line: a geometric constraint by its alias and picks, its group's
//! standing said; a dimensional constraint whose value Enter keeps or an
//! expression of the design's parameters drives; the constraints kept
//! through a move and a grip; Erase removing them and saying how many;
//! Delete Constraints; Convert.

use std::collections::BTreeMap;

use mitcad_expr::Quantity;
use mitcad_geom2d::geometry::P2;

use super::super::{CommandLine, Ending, Input, Registry, Response};
use crate::constraint::{Form, Kind, Part};
use crate::entity::{Common, EntityKind, Line, LinkAt};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

const MODEL: SpaceId = SpaceId::Model;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6 * (1.0 + a.abs().max(b.abs()))
}

fn near_p(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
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

    fn line(&mut self, a: P2, b: P2) -> Handle {
        let layer = self.d.tables.current_layer;
        self.d
            .add(
                &MODEL,
                Common::on(layer),
                EntityKind::Line(Line { start: a, end: b }),
            )
            .unwrap()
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
}

fn prompt(r: &Response) -> &str {
    r.prompt.as_ref().map_or("", |p| p.prompt.as_str())
}

fn finished(r: &Response) {
    assert_eq!(r.ended, Some(Ending::Finished), "{r:?}");
}

#[test]
fn geometric_constraints_by_their_picks() {
    let mut b = Bench::new();
    let a = b.line([0.0, 0.0], [10.0, 1.0]);
    let c = b.line([10.5, 0.5], [12.0, 9.0]);
    let r = b.typed("gcon");
    assert_eq!(prompt(&r), "Constraint");
    let r = b.typed("horizontal");
    assert_eq!(prompt(&r), "Select the object");
    let r = b.pick(a, [5.0, 0.5]);
    finished(&r);
    assert_eq!(r.message.as_deref(), Some("3 degrees of freedom."));
    let l = b.line_of(a);
    assert!(near(l.start[1], l.end[1]));

    // Coincident: the end of a nearest the pick and the start of c.
    b.typed("gcon");
    b.typed("coincident");
    let r = b.pick(a, [9.0, 0.5]);
    assert_eq!(prompt(&r), "Select the second point");
    finished(&b.pick(c, [10.6, 0.8]));
    let refs = &b.d.constraints.iter().last().unwrap().refs;
    assert_eq!(refs[0].part, Part::End);
    assert_eq!(refs[1].part, Part::Start);
    assert!(near_p(b.line_of(a).end, b.line_of(c).start));

    // Horizontal by two points (Points).
    let e = b.line([30.0, 0.0], [40.0, 3.0]);
    b.typed("gcon");
    b.typed("horizontal");
    let r = b.typed("points");
    assert_eq!(prompt(&r), "Select the first point");
    b.pick(e, [30.5, 0.0]);
    finished(&b.pick(e, [39.5, 3.0]));
    let l = b.line_of(e);
    assert!(near(l.start[1], l.end[1]));
}

#[test]
fn a_refused_constraint_asks_the_pick_again() {
    let mut b = Bench::new();
    let a = b.line([0.0, 0.0], [10.0, 1.0]);
    b.typed("gcon");
    b.typed("horizontal");
    finished(&b.pick(a, [5.0, 0.5]));
    let before = b.d.clone();
    b.typed("gcon");
    b.typed("horizontal");
    let r = b.pick(a, [5.0, 0.5]);
    assert_eq!(
        r.message.as_deref(),
        Some("The constraint is held already by the constraints there are.")
    );
    assert_eq!(prompt(&r), "Select the object");
    b.give(Input::Cancel);
    assert!(b.d == before);
}

#[test]
fn a_dimensional_constraint_keeps_its_value_by_enter_or_takes_an_expression() {
    let mut b = Bench::new();
    let a = b.line([0.0, 0.0], [10.0, 0.0]);
    let c = b.line([0.0, 10.0], [8.0, 10.0]);
    b.typed("dcon");
    b.typed("aligned");
    let r = b.typed("object");
    assert_eq!(prompt(&r), "Select the line");
    let r = b.pick(a, [5.0, 0.0]);
    assert_eq!(prompt(&r), "Value or expression");
    assert_eq!(r.prompt.as_ref().unwrap().default.as_deref(), Some("10"));
    finished(&b.give(Input::Enter));
    let d1 = b.d.constraints.iter().last().unwrap().clone();
    assert_eq!(d1.kind, Kind::Aligned);
    let dim = d1.dimensional.as_ref().unwrap();
    assert_eq!((dim.name.as_str(), dim.expression.as_str()), ("d1", "10"));
    assert_eq!(dim.form, Form::Dynamic);

    // Two points and an expression of a parameter and d1.
    let mut parameters = BTreeMap::new();
    parameters.insert("gap".to_owned(), Quantity::length(2.0));
    b.cl.set_parameters(parameters);
    b.typed("dcon");
    b.typed("aligned");
    b.pick(c, [0.1, 10.0]);
    b.pick(c, [7.9, 10.0]);
    finished(&b.typed("d1 + gap"));
    let l = b.line_of(c);
    assert!(near(
        (l.end[0] - l.start[0]).hypot(l.end[1] - l.start[1]),
        12.0
    ));

    // A value the expression cannot give is refused and asked again.
    let x = b.line([0.0, 20.0], [5.0, 20.0]);
    b.typed("dcon");
    b.typed("aligned");
    b.typed("object");
    b.pick(x, [2.0, 20.0]);
    let r = b.typed("nothing_named_so");
    assert!(r.message.unwrap().contains("gives no value"));
    finished(&b.typed("4"));
}

#[test]
fn constraints_are_kept_through_a_move_and_erase_says_how_many_went() {
    let mut b = Bench::new();
    let a = b.line([0.0, 0.0], [10.0, 0.0]);
    let c = b.line([10.0, 0.0], [10.0, 10.0]);
    b.typed("gcon");
    b.typed("coincident");
    b.pick(a, [9.5, 0.0]);
    finished(&b.pick(c, [10.0, 0.5]));
    b.typed("gcon");
    b.typed("perpendicular");
    b.pick(a, [5.0, 0.0]);
    finished(&b.pick(c, [10.0, 5.0]));

    // Move a alone: c follows, joined and at right angles.
    b.typed("m");
    b.give(Input::Selection { handles: vec![a] });
    b.typed("0,0");
    finished(&b.typed("0,5"));
    let (la, lc) = (b.line_of(a), b.line_of(c));
    assert!(near_p(la.start, [0.0, 5.0]) && near_p(la.end, [10.0, 5.0]));
    assert!(near_p(lc.start, la.end), "joined: {lc:?}");
    assert!(near(lc.start[0], lc.end[0]), "still at right angles");

    // Erase c: both constraints go, and the message says so.
    b.typed("e");
    let r = b.give(Input::Selection { handles: vec![c] });
    finished(&r);
    assert_eq!(
        r.message.as_deref(),
        Some("2 constraints were removed with what they held.")
    );
    assert!(b.d.constraints.is_empty());
}

#[test]
fn delete_constraints_frees_the_objects_selected() {
    let mut b = Bench::new();
    let a = b.line([0.0, 0.0], [10.0, 1.0]);
    b.typed("gcon");
    b.typed("horizontal");
    finished(&b.pick(a, [5.0, 0.5]));
    b.typed("delcon");
    let r = b.give(Input::Selection { handles: vec![a] });
    finished(&r);
    assert_eq!(r.message.as_deref(), Some("1 constraint deleted."));
    assert!(b.d.constraints.is_empty());
    b.typed("delcon");
    let r = b.give(Input::Selection { handles: vec![a] });
    assert_eq!(
        r.message.as_deref(),
        Some("The selected objects have no constraints.")
    );
}

#[test]
fn convert_turns_an_associative_dimension_into_a_constraint() {
    let mut b = Bench::new();
    let a = b.line([0.0, 0.0], [10.0, 0.0]);
    let style = b.d.tables.current_dim_style;
    let dim = crate::dimension::make::linear([0.0, 0.0], [10.0, 0.0], [5.0, 5.0], None, style);
    let layer = b.d.tables.current_layer;
    let h =
        b.d.add(
            &MODEL,
            Common::on(layer),
            EntityKind::Dimension(Box::new(dim)),
        )
        .unwrap();
    crate::dimension::follow::tie_points(
        &mut b.d,
        &MODEL,
        h,
        &[(13, a, LinkAt::Start), (14, a, LinkAt::End)],
    );
    b.typed("dcon");
    let r = b.typed("convert");
    assert_eq!(prompt(&r), "Select the associative dimensions to convert");
    let r = b.give(Input::Selection { handles: vec![h] });
    finished(&r);
    assert_eq!(r.message.as_deref(), Some("1 dimension converted."));
    let c = b.d.constraints.iter().last().unwrap().clone();
    assert_eq!(c.dimensional.as_ref().unwrap().form, Form::Annotational);
    assert!(b.d.model.get(h).is_none());
}

#[test]
fn constraint_bar_and_dynamic_constraint_display_hide_and_show() {
    let mut b = Bench::new();
    assert!(b.d.header.constraint_display.symbols && b.d.header.constraint_display.dynamic);
    let r = b.typed("cbar");
    assert_eq!(prompt(&r), "Constraint symbols");
    let r = b.typed("hide");
    finished(&r);
    assert!(!b.d.header.constraint_display.symbols);
    assert!(b.d.header.constraint_display.dynamic);
    let r = b.typed("dcdisplay");
    assert_eq!(prompt(&r), "Dynamic constraints");
    let r = b.typed("hide");
    finished(&r);
    assert!(!b.d.header.constraint_display.dynamic);
    b.typed("constraint_bar");
    finished(&b.typed("show"));
    b.typed("dynamic_constraint_display");
    finished(&b.typed("show"));
    assert!(b.d.header.constraint_display.is_default());
}
