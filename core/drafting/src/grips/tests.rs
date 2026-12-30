// SPDX-License-Identifier: MIT
//! Tests of grips (mitcad#4739): each kind's grips and stretching them.

use std::f64::consts::PI;

use super::*;
use crate::entity::{Arc, Circle, Common, Line, Polyline, Vertex};
use crate::handle::Handle;
use crate::transform::Similarity;

/// An entity as a hot grip's mode maps it (`$MIRRTEXT` 0, the default).
fn transform(e: &Entity, m: &Similarity) -> Result<Entity, String> {
    let mut out = e.clone();
    if out.transform(m, false) {
        Ok(out)
    } else {
        Err(out.kind.refuses(m).unwrap_or("refused").to_string())
    }
}

fn entity(kind: EntityKind) -> Entity {
    Entity::new(Handle(0x100), Common::on(Handle(0x10)), kind)
}

fn near(a: P2, b: P2) -> bool {
    dist(a, b) < 1e-9
}

fn line(a: P2, b: P2) -> Entity {
    entity(EntityKind::Line(Line { start: a, end: b }))
}

fn ends(e: &Entity) -> (P2, P2) {
    match &e.kind {
        EntityKind::Line(l) => (l.start, l.end),
        other => panic!("not a line: {other:?}"),
    }
}

#[test]
fn a_line_has_its_ends_and_middle() {
    let e = line([0.0, 0.0], [10.0, 0.0]);
    let g = grips(&e);
    assert_eq!(g.len(), 3);
    assert!(near(g[0].at, [0.0, 0.0]) && g[0].kind == GripKind::End);
    assert!(near(g[1].at, [5.0, 0.0]) && g[1].kind == GripKind::Mid);
    assert!(near(g[2].at, [10.0, 0.0]) && g[2].kind == GripKind::End);
    assert_eq!(grip_at(&e, [9.9, 0.05], 0.5), Some(2));
    assert_eq!(grip_at(&e, [7.5, 0.0], 0.5), None);
}

#[test]
fn stretching_a_line_s_end_moves_that_end_and_its_middle_moves_it() {
    let e = line([0.0, 0.0], [10.0, 0.0]);
    let (a, b) = ends(&stretch(&e, 2, [15.0, 0.0]).unwrap());
    assert!(near(a, [0.0, 0.0]) && near(b, [15.0, 0.0]));
    let (a, b) = ends(&stretch(&e, 1, [5.0, 3.0]).unwrap());
    assert!(near(a, [0.0, 3.0]) && near(b, [10.0, 3.0]));
    assert!(stretch(&e, 7, [0.0, 0.0]).is_err());
}

#[test]
fn a_circle_s_quadrant_sets_its_radius_and_its_center_moves_it() {
    let e = entity(EntityKind::Circle(Circle {
        center: [1.0, 1.0],
        radius: 2.0,
    }));
    let g = grips(&e);
    assert_eq!(g.len(), 5);
    assert!(near(g[2].at, [1.0, 3.0]));
    let EntityKind::Circle(c) = stretch(&e, 1, [1.0, 6.0]).unwrap().kind else {
        panic!("a circle")
    };
    assert!((c.radius - 5.0).abs() < 1e-12 && near(c.center, [1.0, 1.0]));
    let EntityKind::Circle(c) = stretch(&e, 0, [4.0, 4.0]).unwrap().kind else {
        panic!("a circle")
    };
    assert!(near(c.center, [4.0, 4.0]) && c.radius == 2.0);
    assert!(stretch(&e, 1, [1.0, 1.0]).is_err());
}

#[test]
fn an_arc_s_grip_gives_the_arc_through_the_other_two() {
    // A half circle over the x axis, from 0 to π.
    let e = entity(EntityKind::Arc(Arc {
        center: [0.0, 0.0],
        radius: 1.0,
        start_angle: 0.0,
        end_angle: PI,
    }));
    let g = grips(&e);
    assert!(near(g[0].at, [1.0, 0.0]));
    assert!(near(g[1].at, [0.0, 1.0]));
    assert!(near(g[2].at, [-1.0, 0.0]));
    // The middle dragged up: a flatter arc through both ends.
    let EntityKind::Arc(a) = stretch(&e, 1, [0.0, 0.5]).unwrap().kind else {
        panic!("an arc")
    };
    let start = polar(a.center, a.radius, a.start_angle);
    let end = polar(a.center, a.radius, a.end_angle);
    let mid = polar(a.center, a.radius, (a.start_angle + a.end_angle) / 2.0);
    assert!(near(start, [1.0, 0.0]) && near(end, [-1.0, 0.0]));
    assert!(near(mid, [0.0, 0.5]));
    // The middle dragged below the chord: the arc goes the other way round.
    let EntityKind::Arc(a) = stretch(&e, 1, [0.0, -0.5]).unwrap().kind else {
        panic!("an arc")
    };
    let mid = polar(a.center, a.radius, (a.start_angle + a.end_angle) / 2.0);
    assert!(near(mid, [0.0, -0.5]), "{mid:?}");
    // The three points on one line are refused.
    assert!(stretch(&e, 1, [0.0, 0.0]).is_err());
}

#[test]
fn a_polyline_s_vertex_moves_alone() {
    let e = entity(EntityKind::Polyline(Polyline {
        vertices: vec![
            Vertex::at([0.0, 0.0]),
            Vertex::at([10.0, 0.0]),
            Vertex::at([10.0, 10.0]),
        ],
        closed: false,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    }));
    // Its three vertices and the middles of its two segments (mitcad#5221).
    assert_eq!(grips(&e).len(), 5);
    let EntityKind::Polyline(p) = stretch(&e, 1, [12.0, 1.0]).unwrap().kind else {
        panic!("a polyline")
    };
    assert!(near(p.vertices[0].at, [0.0, 0.0]));
    assert!(near(p.vertices[1].at, [12.0, 1.0]));
    assert!(near(p.vertices[2].at, [10.0, 10.0]));
}

#[test]
fn kinds_the_transforms_keep_are_refused_in_words() {
    let e = entity(EntityKind::Unknown(crate::raw::RawEntity {
        dxf_type: "ACAD_PROXY_ENTITY".to_string(),
        groups: Vec::new(),
        followers: Vec::new(),
    }));
    let err = transform(&e, &Similarity::translation([1.0, 0.0])).unwrap_err();
    assert!(err.starts_with("An entity MitCad does not read"), "{err}");
    assert!(grips(&e).is_empty());
}
