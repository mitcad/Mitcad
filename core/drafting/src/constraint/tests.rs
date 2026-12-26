// SPDX-License-Identifier: MIT
//! Tests of the optional constraints (mitcad#4753): adding each kind,
//! refusing conflicting and redundant ones, the groups, the status, the
//! polyline's vertices and segments, following edits (moves dragging what
//! is joined, a fixed entity staying, erased entities taking their
//! constraints along), the expressions and the design's parameters, the
//! saved form, an associative dimension converted.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI};

use mitcad_expr::Quantity;
use mitcad_geom2d::geometry::P2;

use super::build::{bulge_center, part_position};
use super::*;
use crate::entity::{Arc as ArcEntity, Circle, EntityKind, Line, Point, Polyline, Vertex};
use crate::handle::Handle;
use crate::save::{MemoryChunkStore, SaveCache, load, save, save_inline};
use crate::space::{Drafting, SpaceId};

const MODEL: SpaceId = SpaceId::Model;
const EPS: f64 = 1e-6;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < EPS * (1.0 + a.abs().max(b.abs()))
}

fn near_p(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn no_parameters() -> BTreeMap<String, Quantity> {
    BTreeMap::new()
}

fn add_kind(d: &mut Drafting, kind: EntityKind) -> Handle {
    let common = d.new_common();
    d.add(&MODEL, common, kind).unwrap()
}

fn line(d: &mut Drafting, start: P2, end: P2) -> Handle {
    add_kind(d, EntityKind::Line(Line { start, end }))
}

fn line_of(d: &Drafting, h: Handle) -> Line {
    match &d.model.get(h).unwrap().kind {
        EntityKind::Line(l) => l.clone(),
        other => panic!("not a line: {other:?}"),
    }
}

fn length(l: &Line) -> f64 {
    (l.end[0] - l.start[0]).hypot(l.end[1] - l.start[1])
}

fn constrain(d: &mut Drafting, kind: Kind, refs: Vec<Ref>) -> Result<Handle, String> {
    add(d, &MODEL, NewConstraint::new(kind, refs), &no_parameters())
}

fn dimension(
    d: &mut Drafting,
    kind: Kind,
    refs: Vec<Ref>,
    expression: &str,
    parameters: &BTreeMap<String, Quantity>,
) -> Result<Handle, String> {
    let mut new = NewConstraint::new(kind, refs);
    new.expression = Some(expression.to_owned());
    add(d, &MODEL, new, parameters)
}

/// Moves an entity's geometry as an edit does, then keeps the
/// constraints; how many the edit removed.
fn edit(d: &mut Drafting, h: Handle, f: impl FnOnce(&mut EntityKind)) -> usize {
    let before = d.clone();
    d.model.modify(h, |e| f(&mut e.kind));
    keep(&before, d)
}

fn erase(d: &mut Drafting, handles: &[Handle]) -> usize {
    let before = d.clone();
    d.model.remove_many(handles);
    keep(&before, d)
}

// --- Parts and kinds --------------------------------------------------------------

#[test]
fn parts_and_kinds_read_back_from_their_texts() {
    for part in [
        Part::Whole,
        Part::Start,
        Part::End,
        Part::Middle,
        Part::Center,
        Part::Vertex(3),
        Part::Segment(12),
    ] {
        assert_eq!(Part::parse(&part.text()), Some(part));
        let json = serde_json::to_string(&part).unwrap();
        assert_eq!(serde_json::from_str::<Part>(&json).unwrap(), part);
    }
    assert_eq!(Part::parse("Vertex 2"), Some(Part::Vertex(2)));
    assert_eq!(Part::parse("vertex"), None);
    assert_eq!(Part::parse("side"), None);
    for kind in Kind::ALL {
        assert_eq!(Kind::of_id(kind.id()), Some(kind));
        let json = serde_json::to_string(&kind).unwrap();
        assert_eq!(json, format!("\"{}\"", kind.id()));
        assert_eq!(kind.is_dimensional(), !kind.name_prefix().is_empty());
    }
}

// --- Adding constraints -------------------------------------------------------------

#[test]
fn a_horizontal_constraint_levels_a_line_and_links_it() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 1.0]);
    let c = constrain(&mut d, Kind::Horizontal, vec![Ref::whole(a)]).unwrap();
    let l = line_of(&d, a);
    assert!(near(l.start[1], l.end[1]), "level: {l:?}");
    assert_eq!(d.model.get(a).unwrap().constrained_by, vec![c]);
    assert_eq!(on_entity(&d, &MODEL, a), vec![c]);
    let constraint = d.constraints.get(c).unwrap();
    assert_eq!(constraint.kind, Kind::Horizontal);
    assert!(constraint.dimensional.is_none());
    assert!(constraint.is_in(&MODEL));
}

#[test]
fn a_coincident_constraint_joins_two_lines() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [10.5, 0.3], [20.0, 5.0]);
    constrain(
        &mut d,
        Kind::Coincident,
        vec![Ref::new(a, Part::End), Ref::new(b, Part::Start)],
    )
    .unwrap();
    assert!(near_p(line_of(&d, a).end, line_of(&d, b).start));
    let groups = groups_of(&d, &MODEL, &[a]);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].entities.len(), 2);
}

#[test]
fn a_point_on_a_line_by_coincident() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let p = add_kind(
        &mut d,
        EntityKind::Point(Point {
            at: [4.0, 2.0],
            angle: 0.0,
        }),
    );
    constrain(&mut d, Kind::Coincident, vec![Ref::whole(p), Ref::whole(a)]).unwrap();
    let at = part_position(&d.model.get(p).unwrap().kind, Part::Whole).unwrap();
    let l = line_of(&d, a);
    let cross = (l.end[0] - l.start[0]) * (at[1] - l.start[1])
        - (l.end[1] - l.start[1]) * (at[0] - l.start[0]);
    assert!(cross.abs() < 1e-6, "on the line");
}

#[test]
fn parallel_perpendicular_and_equal_lines() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [0.0, 5.0], [8.0, 6.0]);
    let c = line(&mut d, [20.0, 0.0], [21.0, 7.0]);
    constrain(&mut d, Kind::Parallel, vec![Ref::whole(a), Ref::whole(b)]).unwrap();
    constrain(
        &mut d,
        Kind::Perpendicular,
        vec![Ref::whole(a), Ref::whole(c)],
    )
    .unwrap();
    constrain(&mut d, Kind::Equal, vec![Ref::whole(a), Ref::whole(c)]).unwrap();
    let (la, lb, lc) = (line_of(&d, a), line_of(&d, b), line_of(&d, c));
    let dir = |l: &Line| [l.end[0] - l.start[0], l.end[1] - l.start[1]];
    let (u, v, w) = (dir(&la), dir(&lb), dir(&lc));
    assert!((u[0] * v[1] - u[1] * v[0]).abs() < 1e-6, "parallel");
    assert!((u[0] * w[0] + u[1] * w[1]).abs() < 1e-6, "perpendicular");
    assert!(near(length(&la), length(&lc)), "equal");
}

#[test]
fn concentric_and_tangent_circles_and_arcs() {
    let mut d = Drafting::new();
    let c1 = add_kind(
        &mut d,
        EntityKind::Circle(Circle {
            center: [0.0, 0.0],
            radius: 5.0,
        }),
    );
    let c2 = add_kind(
        &mut d,
        EntityKind::Circle(Circle {
            center: [1.0, 0.5],
            radius: 8.0,
        }),
    );
    let arc = add_kind(
        &mut d,
        EntityKind::Arc(ArcEntity {
            center: [30.0, 0.0],
            radius: 4.0,
            start_angle: 0.0,
            end_angle: PI,
        }),
    );
    let l = line(&mut d, [20.0, 10.0], [40.0, 11.0]);
    constrain(
        &mut d,
        Kind::Concentric,
        vec![Ref::whole(c1), Ref::whole(c2)],
    )
    .unwrap();
    constrain(&mut d, Kind::Tangent, vec![Ref::whole(l), Ref::whole(arc)]).unwrap();
    let centers = |h| part_position(&d.model.get(h).unwrap().kind, Part::Center).unwrap();
    assert!(near_p(centers(c1), centers(c2)));
    let EntityKind::Arc(a) = &d.model.get(arc).unwrap().kind else {
        panic!("an arc")
    };
    let ln = line_of(&d, l);
    let dir = [ln.end[0] - ln.start[0], ln.end[1] - ln.start[1]];
    let off = [a.center[0] - ln.start[0], a.center[1] - ln.start[1]];
    let distance = (dir[0] * off[1] - dir[1] * off[0]).abs() / dir[0].hypot(dir[1]);
    assert!(near(distance, a.radius), "tangent: {distance} {}", a.radius);
}

#[test]
fn conflicting_and_redundant_constraints_are_refused_unchanged() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 1.0]);
    let b = line(&mut d, [0.0, 5.0], [10.0, 6.0]);
    constrain(&mut d, Kind::Fix, vec![Ref::whole(a)]).unwrap();
    constrain(&mut d, Kind::Horizontal, vec![Ref::whole(b)]).unwrap();
    let before = d.clone();
    // A fixed slanted line cannot be level.
    let err = constrain(&mut d, Kind::Horizontal, vec![Ref::whole(a)]).unwrap_err();
    assert!(err.contains("cannot"), "{err}");
    assert!(d == before, "nothing changed");
    let err = constrain(&mut d, Kind::Horizontal, vec![Ref::whole(b)]).unwrap_err();
    assert!(err.contains("held already"), "{err}");
    assert!(d == before, "nothing changed");
}

#[test]
fn parts_an_entity_lacks_and_wrong_counts_are_refused_in_words() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let c = add_kind(
        &mut d,
        EntityKind::Circle(Circle {
            center: [0.0, 0.0],
            radius: 3.0,
        }),
    );
    let err = constrain(&mut d, Kind::Fix, vec![Ref::new(c, Part::Start)]).unwrap_err();
    assert_eq!(err, "A circle has no such part to constrain.");
    let err = constrain(&mut d, Kind::Parallel, vec![Ref::whole(a)]).unwrap_err();
    assert_eq!(err, "Parallel holds 2 objects or points.");
    let err = constrain(&mut d, Kind::Horizontal, vec![Ref::whole(c)]).unwrap_err();
    assert!(err.contains("Horizontal cannot hold"), "{err}");
    assert!(d.constraints.is_empty());
    assert!(d.model.get(c).unwrap().constrained_by.is_empty());
}

// --- Dimensional constraints and expressions ----------------------------------------

#[test]
fn a_dimensional_constraint_is_named_and_drives_its_value() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let c = dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(a)],
        "25",
        &no_parameters(),
    )
    .unwrap();
    assert!(near(length(&line_of(&d, a)), 25.0));
    let dim = d.constraints.get(c).unwrap().dimensional.clone().unwrap();
    assert_eq!(dim.name, "d1");
    assert_eq!(dim.expression, "25");
    assert_eq!(dim.form, Form::Dynamic);
    // Without an expression it keeps what it measures.
    let b = line(&mut d, [0.0, 10.0], [7.5, 10.0]);
    let c2 = constrain(&mut d, Kind::Aligned, vec![Ref::whole(b)]).unwrap();
    let dim2 = d.constraints.get(c2).unwrap().dimensional.clone().unwrap();
    assert_eq!(dim2.name, "d2");
    assert_eq!(dim2.expression, "7.5");
    assert!(near(length(&line_of(&d, b)), 7.5));
    // A new value moves the geometry.
    set_expression(&mut d, c2, "12", &no_parameters()).unwrap();
    assert!(near(length(&line_of(&d, b)), 12.0));
    let err = set_expression(&mut d, c2, "-3", &no_parameters()).unwrap_err();
    assert_eq!(err, "The value must be more than zero.");
}

#[test]
fn radius_diameter_angle_and_distances() {
    let mut d = Drafting::new();
    let circle = add_kind(
        &mut d,
        EntityKind::Circle(Circle {
            center: [0.0, 0.0],
            radius: 5.0,
        }),
    );
    let arc = add_kind(
        &mut d,
        EntityKind::Arc(ArcEntity {
            center: [20.0, 0.0],
            radius: 4.0,
            start_angle: 0.0,
            end_angle: FRAC_PI_2,
        }),
    );
    let a = line(&mut d, [0.0, 20.0], [10.0, 20.0]);
    let b = line(&mut d, [0.0, 20.0], [10.0, 25.0]);
    let p = no_parameters();
    let r = dimension(&mut d, Kind::Radius, vec![Ref::whole(circle)], "7", &p).unwrap();
    dimension(&mut d, Kind::Diameter, vec![Ref::whole(arc)], "10", &p).unwrap();
    constrain(
        &mut d,
        Kind::Coincident,
        vec![Ref::new(a, Part::Start), Ref::new(b, Part::Start)],
    )
    .unwrap();
    let ang = dimension(
        &mut d,
        Kind::Angular,
        vec![Ref::whole(a), Ref::whole(b)],
        "30",
        &p,
    )
    .unwrap();
    assert_eq!(d.constraints.get(r).unwrap().name(), Some("rad1"));
    assert_eq!(d.constraints.get(ang).unwrap().name(), Some("ang1"));
    let EntityKind::Circle(c) = &d.model.get(circle).unwrap().kind else {
        panic!()
    };
    assert!(near(c.radius, 7.0));
    let EntityKind::Arc(k) = &d.model.get(arc).unwrap().kind else {
        panic!()
    };
    assert!(near(k.radius, 5.0));
    let (la, lb) = (line_of(&d, a), line_of(&d, b));
    let u = [la.end[0] - la.start[0], la.end[1] - la.start[1]];
    let v = [lb.end[0] - lb.start[0], lb.end[1] - lb.start[1]];
    let angle = ((u[0] * v[0] + u[1] * v[1]) / (u[0].hypot(u[1]) * v[0].hypot(v[1]))).acos();
    assert!(near(angle, 30f64.to_radians()), "{}", angle.to_degrees());
    let value = d
        .constraints
        .get(ang)
        .unwrap()
        .dimensional
        .as_ref()
        .unwrap()
        .value;
    assert!(near(value, 30f64.to_radians()), "kept in radians");

    // Horizontal and vertical distances between points.
    let e = line(&mut d, [50.0, 0.0], [53.0, 4.0]);
    dimension(
        &mut d,
        Kind::HorizontalDistance,
        vec![Ref::whole(e)],
        "6",
        &p,
    )
    .unwrap();
    dimension(
        &mut d,
        Kind::VerticalDistance,
        vec![Ref::new(e, Part::Start), Ref::new(e, Part::End)],
        "8",
        &p,
    )
    .unwrap();
    let l = line_of(&d, e);
    assert!(near((l.end[0] - l.start[0]).abs(), 6.0));
    assert!(near((l.end[1] - l.start[1]).abs(), 8.0));
}

#[test]
fn expressions_use_the_design_parameters_and_other_constraints() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [0.0, 10.0], [10.0, 10.0]);
    let mut parameters = BTreeMap::new();
    parameters.insert("width".to_owned(), Quantity::length(30.0));
    let ca = dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(a)],
        "width * 2",
        &parameters,
    )
    .unwrap();
    assert!(near(length(&line_of(&d, a)), 60.0));
    dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(b)],
        "d1 / 3",
        &parameters,
    )
    .unwrap();
    assert!(near(length(&line_of(&d, b)), 20.0));

    // Unknown names and its own name are refused.
    let err = set_expression(&mut d, ca, "height", &parameters).unwrap_err();
    assert!(err.starts_with("“height” gives no value"), "{err}");
    let err = set_expression(&mut d, ca, "d1 + 1", &parameters).unwrap_err();
    assert_eq!(err, "A constraint's expression cannot use its own name.");

    // The parameter changes: both follow, the second through the first.
    parameters.insert("width".to_owned(), Quantity::length(45.0));
    let next = follow_parameters(&d, &parameters).unwrap();
    assert!(near(length(&line_of(&next, a)), 90.0));
    assert!(near(length(&line_of(&next, b)), 30.0));
    assert!(
        follow_parameters(&next, &parameters).is_none(),
        "nothing more"
    );

    // Renamed: the expressions follow.
    let mut renamed = next.clone();
    assert!(rename_parameter(&mut renamed, "width", "span"));
    let dim = renamed
        .constraints
        .get(ca)
        .unwrap()
        .dimensional
        .clone()
        .unwrap();
    assert_eq!(dim.expression, "span * 2");
    assert!(
        !rename_parameter(&mut renamed, "width", "span"),
        "no longer used"
    );

    // A constraint renamed: the expressions that use it follow.
    rename(&mut renamed, ca, "base").unwrap();
    let b_constraint = renamed
        .constraints
        .iter()
        .find(|c| c.name() == Some("d2"))
        .unwrap()
        .clone();
    assert_eq!(
        b_constraint.dimensional.as_ref().unwrap().expression,
        "base / 3"
    );
    let err = rename(&mut renamed, ca, "d2").unwrap_err();
    assert_eq!(err, "Another constraint is named “d2”.");
}

#[test]
fn a_constraint_of_the_name_is_not_the_design_parameter() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [0.0, 10.0], [10.0, 10.0]);
    let mut parameters = BTreeMap::new();
    parameters.insert("width".to_owned(), Quantity::length(30.0));
    dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(a)],
        "width * 2",
        &parameters,
    )
    .unwrap();
    assert!(uses_parameter(&d, "width"));
    assert!(!uses_parameter(&d, "wid"), "part of a name");
    let cb = dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(b)],
        "20",
        &parameters,
    )
    .unwrap();
    rename(&mut d, cb, "width").unwrap();
    assert!(!uses_parameter(&d, "width"), "the drawing's own");
}

#[test]
fn a_drawing_in_inches_takes_its_numbers_in_inches_and_parameters_in_millimeters() {
    let mut d = Drafting::new_in(
        crate::units::DrawingUnits::of(crate::units::Units::Inches),
        Handle(1),
    );
    let a = line(&mut d, [0.0, 0.0], [1.0, 0.0]);
    let mut parameters = BTreeMap::new();
    parameters.insert("w".to_owned(), Quantity::length(50.8));
    dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(a)],
        "w + 1",
        &parameters,
    )
    .unwrap();
    assert!(near(length(&line_of(&d, a)), 3.0), "2 in and 1 in");
}

// --- Polylines ------------------------------------------------------------------------

fn polyline(d: &mut Drafting, points: &[(P2, f64)], closed: bool) -> Handle {
    add_kind(
        d,
        EntityKind::Polyline(Polyline {
            vertices: points
                .iter()
                .map(|(at, bulge)| Vertex {
                    at: *at,
                    bulge: *bulge,
                    start_width: 0.0,
                    end_width: 0.0,
                })
                .collect(),
            closed,
            width: 0.0,
            linetype_gen: false,
            curve: None,
        }),
    )
}

fn polyline_of(d: &Drafting, h: Handle) -> Polyline {
    match &d.model.get(h).unwrap().kind {
        EntityKind::Polyline(p) => p.clone(),
        other => panic!("not a polyline: {other:?}"),
    }
}

#[test]
fn a_polylines_segments_and_vertices_take_constraints_one_by_one() {
    let mut d = Drafting::new();
    let p = polyline(
        &mut d,
        &[
            ([0.0, 0.0], 0.0),
            ([10.0, 1.0], 0.0),
            ([11.0, 8.0], 0.0),
            ([1.0, 9.0], 0.0),
        ],
        true,
    );
    // Vertex 0 fixed first, where it is: the constraints after it move the
    // other vertices (a solve moves what it holds as little as it can, so a
    // free vertex 0 would leave the origin).
    constrain(&mut d, Kind::Fix, vec![Ref::new(p, Part::Vertex(0))]).unwrap();
    constrain(
        &mut d,
        Kind::Horizontal,
        vec![Ref::new(p, Part::Segment(0))],
    )
    .unwrap();
    constrain(&mut d, Kind::Vertical, vec![Ref::new(p, Part::Segment(1))]).unwrap();
    constrain(
        &mut d,
        Kind::Horizontal,
        vec![Ref::new(p, Part::Segment(2))],
    )
    .unwrap();
    // The closing segment, back to vertex 0.
    constrain(&mut d, Kind::Vertical, vec![Ref::new(p, Part::Segment(3))]).unwrap();
    let v = polyline_of(&d, p).vertices;
    assert!(near_p(v[0].at, [0.0, 0.0]), "fixed");
    assert!(near(v[0].at[1], v[1].at[1]));
    assert!(near(v[1].at[0], v[2].at[0]));
    assert!(near(v[2].at[1], v[3].at[1]));
    assert!(near(v[3].at[0], v[0].at[0]));
    let err = constrain(
        &mut d,
        Kind::Horizontal,
        vec![Ref::new(p, Part::Segment(4))],
    )
    .unwrap_err();
    assert_eq!(err, "A polyline has no such part to constrain.");
}

#[test]
fn a_bulged_segment_is_an_arc_with_a_radius() {
    let mut d = Drafting::new();
    // A half circle up from (0, 0) to (10, 0) clockwise (negative bulge)
    // and back counter-clockwise.
    let p = polyline(&mut d, &[([0.0, 0.0], -1.0), ([10.0, 0.0], 0.5)], true);
    let center = bulge_center([0.0, 0.0], [10.0, 0.0], -1.0);
    assert!(near_p(center, [5.0, 0.0]));
    constrain(&mut d, Kind::Fix, vec![Ref::new(p, Part::Vertex(0))]).unwrap();
    dimension(
        &mut d,
        Kind::Radius,
        vec![Ref::new(p, Part::Segment(0))],
        "8",
        &no_parameters(),
    )
    .unwrap();
    let v = polyline_of(&d, p).vertices;
    assert!(v[0].bulge < 0.0, "still clockwise");
    assert!(v[1].bulge > 0.0, "still counter-clockwise");
    let center = bulge_center(v[0].at, v[1].at, v[0].bulge);
    let radius = (v[0].at[0] - center[0]).hypot(v[0].at[1] - center[1]);
    assert!(near(radius, 8.0), "{radius}");
    let radius_end = (v[1].at[0] - center[0]).hypot(v[1].at[1] - center[1]);
    assert!(near(radius_end, 8.0), "its end on the same arc");
    // The segments stay joined: the second arc starts where the first ends.
    assert!(near_p(v[0].at, [0.0, 0.0]));
}

// --- Following edits ------------------------------------------------------------------

#[test]
fn moving_a_constrained_line_drags_the_lines_joined_to_it() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [10.0, 0.0], [10.0, 10.0]);
    let free = line(&mut d, [50.0, 50.0], [60.0, 60.0]);
    constrain(
        &mut d,
        Kind::Coincident,
        vec![Ref::new(a, Part::End), Ref::new(b, Part::Start)],
    )
    .unwrap();
    constrain(&mut d, Kind::Vertical, vec![Ref::whole(b)]).unwrap();
    let free_before = d.model.get(free).unwrap().clone();
    // A grip moves a's end.
    let removed = edit(&mut d, a, |k| {
        if let EntityKind::Line(l) = k {
            l.end = [14.0, 2.0];
        }
    });
    assert_eq!(removed, 0);
    let (la, lb) = (line_of(&d, a), line_of(&d, b));
    assert!(near_p(la.end, [14.0, 2.0]), "the grip's point: {la:?}");
    assert!(near_p(lb.start, la.end), "still joined: {lb:?}");
    assert!(near(lb.start[0], lb.end[0]), "still vertical");
    assert!(
        std::sync::Arc::ptr_eq(&free_before, d.model.get(free).unwrap()),
        "an entity without constraints is not touched"
    );
}

#[test]
fn moving_a_whole_group_keeps_it_as_moved() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [10.0, 0.0], [10.0, 10.0]);
    constrain(
        &mut d,
        Kind::Coincident,
        vec![Ref::new(a, Part::End), Ref::new(b, Part::Start)],
    )
    .unwrap();
    constrain(
        &mut d,
        Kind::Perpendicular,
        vec![Ref::whole(a), Ref::whole(b)],
    )
    .unwrap();
    let before = d.clone();
    let shift = |l: &mut Line| {
        l.start[0] += 5.0;
        l.end[0] += 5.0;
        l.start[1] += 3.0;
        l.end[1] += 3.0;
    };
    d.model.modify_many(&[a, b], |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            shift(l);
        }
    });
    let moved = d.clone();
    assert_eq!(keep(&before, &mut d), 0);
    assert!(near_p(line_of(&d, a).start, line_of(&moved, a).start));
    assert!(near_p(line_of(&d, b).end, line_of(&moved, b).end));
}

#[test]
fn a_fixed_line_stays_where_it_is() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    constrain(&mut d, Kind::Fix, vec![Ref::whole(a)]).unwrap();
    edit(&mut d, a, |k| {
        if let EntityKind::Line(l) = k {
            l.start = [3.0, 3.0];
            l.end = [13.0, 3.0];
        }
    });
    let l = line_of(&d, a);
    assert!(
        near_p(l.start, [0.0, 0.0]) && near_p(l.end, [10.0, 0.0]),
        "{l:?}"
    );
}

#[test]
fn erasing_an_entity_removes_its_constraints_and_counts_them() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [10.0, 0.0], [10.0, 10.0]);
    let c = line(&mut d, [20.0, 0.0], [30.0, 0.0]);
    constrain(
        &mut d,
        Kind::Coincident,
        vec![Ref::new(a, Part::End), Ref::new(b, Part::Start)],
    )
    .unwrap();
    constrain(
        &mut d,
        Kind::Perpendicular,
        vec![Ref::whole(a), Ref::whole(b)],
    )
    .unwrap();
    constrain(&mut d, Kind::Horizontal, vec![Ref::whole(c)]).unwrap();
    assert_eq!(erase(&mut d, &[b]), 2);
    assert_eq!(d.constraints.len(), 1, "the one on c stays");
    assert!(
        d.model.get(a).unwrap().constrained_by.is_empty(),
        "unlinked"
    );
    assert_eq!(
        removed_message(2).as_deref(),
        Some("2 constraints were removed with what they held.")
    );
    assert_eq!(
        removed_message(1).as_deref(),
        Some("1 constraint was removed with what it held.")
    );
    assert_eq!(removed_message(0), None);
}

#[test]
fn a_vertex_taken_away_takes_its_constraint_along() {
    let mut d = Drafting::new();
    let p = polyline(
        &mut d,
        &[([0.0, 0.0], 0.0), ([10.0, 0.0], 0.0), ([10.0, 10.0], 0.0)],
        false,
    );
    constrain(&mut d, Kind::Fix, vec![Ref::new(p, Part::Vertex(2))]).unwrap();
    let removed = edit(&mut d, p, |k| {
        if let EntityKind::Polyline(pl) = k {
            pl.vertices.pop();
        }
    });
    assert_eq!(removed, 1);
    assert!(d.constraints.is_empty());
}

#[test]
fn an_edit_without_constraints_is_left_alone() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let before = d.clone();
    d.model.modify(a, |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            l.end = [3.0, 3.0];
        }
    });
    let edited = d.clone();
    assert_eq!(keep(&before, &mut d), 0);
    assert!(d == edited);
    assert!(follow(&before, &edited).is_empty());
}

#[test]
fn removing_constraints_unlinks_their_entities() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 1.0]);
    let c = constrain(&mut d, Kind::Horizontal, vec![Ref::whole(a)]).unwrap();
    assert_eq!(remove(&mut d, &[c]), 1);
    assert!(d.constraints.is_empty());
    assert!(d.model.get(a).unwrap().constrained_by.is_empty());
    assert_eq!(remove(&mut d, &[c]), 0, "already gone");
}

// --- Groups and status ----------------------------------------------------------------

#[test]
fn groups_are_found_from_their_entities_and_reported() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 1.0]);
    let b = line(&mut d, [20.0, 0.0], [30.0, 1.0]);
    let lone = line(&mut d, [40.0, 0.0], [50.0, 1.0]);
    constrain(&mut d, Kind::Horizontal, vec![Ref::whole(a)]).unwrap();
    constrain(&mut d, Kind::Fix, vec![Ref::whole(b)]).unwrap();
    assert_eq!(all_groups(&d, &MODEL).len(), 2);
    assert!(groups_of(&d, &MODEL, &[lone]).is_empty());
    let report = status(&d, &MODEL, Some(&[a][..]));
    assert_eq!(report.len(), 1);
    // A level line: its start (2), its length (1).
    assert_eq!(report[0].dof, 3);
    assert!(report[0].solved);
    assert!(report[0].fully_constrained.is_empty());
    let fixed = status(&d, &MODEL, Some(&[b][..]));
    assert_eq!(fixed[0].dof, 0);
    assert_eq!(fixed[0].fully_constrained, vec![b]);
    assert!(fixed[0].redundant.is_empty() && fixed[0].conflicting.is_empty());
}

#[test]
fn a_space_with_many_groups_solves_only_the_group_edited() {
    let mut d = Drafting::new();
    let mut lines = Vec::new();
    for i in 0..200 {
        let y = i as f64 * 10.0;
        let a = line(&mut d, [0.0, y], [10.0, y]);
        let b = line(&mut d, [10.0, y], [10.0, y + 5.0]);
        constrain(
            &mut d,
            Kind::Coincident,
            vec![Ref::new(a, Part::End), Ref::new(b, Part::Start)],
        )
        .unwrap();
        lines.push((a, b));
    }
    let (a, b) = lines[100];
    let others = d.clone();
    edit(&mut d, a, |k| {
        if let EntityKind::Line(l) = k {
            l.end[0] += 1.0;
        }
    });
    assert!(near_p(line_of(&d, b).start, line_of(&d, a).end));
    for (i, (x, y)) in lines.iter().enumerate() {
        if i != 100 {
            assert!(std::sync::Arc::ptr_eq(
                others.model.get(*x).unwrap(),
                d.model.get(*x).unwrap()
            ));
            assert!(std::sync::Arc::ptr_eq(
                others.model.get(*y).unwrap(),
                d.model.get(*y).unwrap()
            ));
        }
    }
}

// --- Saved form -------------------------------------------------------------------------

#[test]
fn constraints_are_saved_and_loaded_with_the_drawing() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 1.0]);
    let b = line(&mut d, [10.0, 1.0], [12.0, 9.0]);
    constrain(&mut d, Kind::Horizontal, vec![Ref::whole(a)]).unwrap();
    constrain(
        &mut d,
        Kind::Coincident,
        vec![Ref::new(a, Part::End), Ref::new(b, Part::Start)],
    )
    .unwrap();
    let mut new = NewConstraint::new(Kind::Aligned, vec![Ref::whole(b)]);
    new.expression = Some("8".to_owned());
    new.form = Form::Annotational;
    add(&mut d, &MODEL, new, &no_parameters()).unwrap();

    let inline = save_inline(&d);
    assert_eq!(inline.constraints.len(), 1);
    let json = serde_json::to_string(&inline).unwrap();
    let back: crate::save::SavedDrafting = serde_json::from_str(&json).unwrap();
    assert!(load(&back, None, None).unwrap() == d);

    let store = MemoryChunkStore::default();
    let mut cache = SaveCache::new();
    let (saved, _) = save(&d, &store, &mut cache).unwrap();
    assert!(saved.constraints[0].sha256.is_some());
    assert!(!saved.is_inline());
    let loaded = load(&saved, Some(&store), None).unwrap();
    assert!(loaded == d);
    // Unchanged constraints write nothing again.
    let (_, report) = save(&loaded, &store, &mut cache).unwrap();
    assert_eq!(report.written, 0);
}

#[test]
fn an_older_saved_form_loads_without_constraints() {
    let mut d = Drafting::new();
    line(&mut d, [0.0, 0.0], [10.0, 1.0]);
    let mut value = serde_json::to_value(save_inline(&d)).unwrap();
    assert!(value.get("constraints").is_none(), "left out when empty");
    value["version"] = serde_json::json!(3);
    let old: crate::save::SavedDrafting = serde_json::from_value(value).unwrap();
    let back = load(&old, None, None).unwrap();
    assert!(back.constraints.is_empty());
    assert!(back == d);
}

// --- Dimensions converted ---------------------------------------------------------------

#[test]
fn an_associative_dimension_converts_into_an_annotational_constraint() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let style = d.tables.current_dim_style;
    let dim = crate::dimension::make::linear([0.0, 0.0], [10.0, 0.0], [5.0, 5.0], None, style);
    let text_at = dim.text_at;
    let h = add_kind(&mut d, EntityKind::Dimension(Box::new(dim)));
    crate::dimension::follow::tie_points(
        &mut d,
        &MODEL,
        h,
        &[
            (13, a, crate::entity::LinkAt::Start),
            (14, a, crate::entity::LinkAt::End),
        ],
    );
    let c = from_dimension(&mut d, &MODEL, h, &no_parameters()).unwrap();
    assert!(d.model.get(h).is_none(), "the dimension is gone");
    assert!(
        !d.model
            .get(a)
            .unwrap()
            .common
            .attached
            .reactors
            .contains(&h),
        "no reactor left"
    );
    let constraint = d.constraints.get(c).unwrap();
    assert_eq!(constraint.kind, Kind::Aligned);
    let dim = constraint.dimensional.as_ref().unwrap();
    assert_eq!(dim.form, Form::Annotational);
    assert_eq!(dim.style, Some(style));
    assert_eq!(dim.text_at, Some(text_at));
    assert!(near(dim.value, 10.0));

    // A dimension tied to nothing is refused.
    let loose = crate::dimension::make::linear([0.0, 0.0], [3.0, 0.0], [1.0, 2.0], None, style);
    let loose = add_kind(&mut d, EntityKind::Dimension(Box::new(loose)));
    let err = from_dimension(&mut d, &MODEL, loose, &no_parameters()).unwrap_err();
    assert!(err.starts_with("Only a dimension tied"), "{err}");
}

// --- Tables of the design (mitcad#6715) ------------------------------------------------

#[test]
fn a_drawing_reads_the_tables_its_expressions_look_values_up_in() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let parameters = BTreeMap::from([("width".to_owned(), Quantity::length(30.0))]);
    let c = dimension(
        &mut d,
        Kind::Aligned,
        vec![Ref::whole(a)],
        "width",
        &parameters,
    )
    .unwrap();
    // A parameter's name is no table's.
    assert!(!reads_table(&d, &|_| true));

    d.constraints.modify_many(&[c], |c| {
        if let Some(dim) = c.dimensional.as_mut() {
            dim.expression = "2 * INDEX(Sizes.Value; 1) + width".to_owned();
        }
    });
    assert!(reads_table(&d, &|name| name == "Sizes"));
    assert!(!reads_table(&d, &|name| name == "Spare"));
    assert!(!reads_table(&d, &|name| name == "Value"));
}
