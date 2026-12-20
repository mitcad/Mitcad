// SPDX-License-Identifier: MIT
//! Tests of grips (mitcad#4739): each kind's grips, stretching them, and
//! the move, rotation, scaling and mirror of the hot grip's modes, which
//! are the modify commands' transforms (mitcad#4741): their results are
//! the ones grips' own transforms gave before they were made one.

use std::f64::consts::{FRAC_PI_2, PI};

use super::*;
use crate::entity::{Arc, Circle, Common, Line, Polyline, Text, Vertex};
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

fn mirror_in(a: P2, b: P2) -> Similarity {
    Similarity::mirror(a, b).expect("two points apart")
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
fn the_similarities_move_turn_scale_and_mirror_points() {
    let p = [3.0, 1.0];
    assert!(near(
        Similarity::translation([1.0, 2.0]).apply(p),
        [4.0, 3.0]
    ));
    assert!(near(
        Similarity::rotation([1.0, 1.0], FRAC_PI_2).apply(p),
        [1.0, 3.0]
    ));
    assert!(near(
        Similarity::scaling([1.0, 1.0], 2.0).apply(p),
        [5.0, 1.0]
    ));
    // In the line y = x.
    let m = mirror_in([0.0, 0.0], [1.0, 1.0]);
    assert!(near(m.apply(p), [1.0, 3.0]));
    assert!(near(m.apply([2.0, 2.0]), [2.0, 2.0]));
    // In a vertical line through x = 5.
    let m = mirror_in([5.0, 0.0], [5.0, 7.0]);
    assert!(near(m.apply(p), [7.0, 1.0]));
    assert!((m.factor() - 1.0).abs() < 1e-12);
}

#[test]
fn a_mirrored_arc_runs_from_its_mirrored_end() {
    // A quarter from 0 to π/2 about the origin, mirrored in the y axis:
    // the quarter from π/2 to π.
    let e = entity(EntityKind::Arc(Arc {
        center: [0.0, 0.0],
        radius: 2.0,
        start_angle: 0.0,
        end_angle: FRAC_PI_2,
    }));
    let m = mirror_in([0.0, 0.0], [0.0, 1.0]);
    let EntityKind::Arc(a) = transform(&e, &m).unwrap().kind else {
        panic!("an arc")
    };
    assert!(near(polar(a.center, a.radius, a.start_angle), [0.0, 2.0]));
    assert!(near(polar(a.center, a.radius, a.end_angle), [-2.0, 0.0]));
    let s = sweep(a.start_angle, a.end_angle);
    assert!((s - FRAC_PI_2).abs() < 1e-9, "{s}");
}

#[test]
fn a_rotated_and_scaled_line_and_circle() {
    let r = Similarity::rotation([0.0, 0.0], FRAC_PI_2);
    let (a, b) = ends(&transform(&line([1.0, 0.0], [2.0, 0.0]), &r).unwrap());
    assert!(near(a, [0.0, 1.0]) && near(b, [0.0, 2.0]));
    let c = entity(EntityKind::Circle(Circle {
        center: [1.0, 0.0],
        radius: 1.0,
    }));
    let EntityKind::Circle(c) = transform(&c, &Similarity::scaling([0.0, 0.0], 3.0))
        .unwrap()
        .kind
    else {
        panic!("a circle")
    };
    assert!(near(c.center, [3.0, 0.0]) && (c.radius - 3.0).abs() < 1e-12);
}

#[test]
fn a_mirrored_text_stays_readable() {
    let e = entity(EntityKind::Text(Text {
        at: [1.0, 0.0],
        align_at: None,
        height: 2.5,
        text: "A".to_string(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: Handle(0x11),
        halign: 0,
        valign: 0,
        flags: 0,
    }));
    // Mirrored in the y axis: placed on the other side, still reading
    // from left to right.
    let m = mirror_in([0.0, 0.0], [0.0, 1.0]);
    let EntityKind::Text(t) = transform(&e, &m).unwrap().kind else {
        panic!("a text")
    };
    assert!(near(t.at, [-1.0, 0.0]));
    assert!(t.rotation.sin().abs() < 1e-9 && t.rotation.cos() > 0.0);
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

#[test]
fn a_moved_and_scaled_polyline_keeps_its_bulges_and_scales_its_widths() {
    let e = entity(EntityKind::Polyline(Polyline {
        vertices: vec![
            Vertex {
                at: [0.0, 0.0],
                bulge: 1.0,
                start_width: 0.5,
                end_width: 0.5,
            },
            Vertex::at([2.0, 0.0]),
        ],
        closed: false,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    }));
    let m = Similarity::translation([1.0, 1.0]).then(&Similarity::scaling([1.0, 1.0], 2.0));
    let EntityKind::Polyline(p) = transform(&e, &m).unwrap().kind else {
        panic!("a polyline")
    };
    assert!(near(p.vertices[0].at, [1.0, 1.0]) && near(p.vertices[1].at, [5.0, 1.0]));
    assert!((p.vertices[0].bulge - 1.0).abs() < 1e-12);
    assert!((p.vertices[0].start_width - 1.0).abs() < 1e-12);
    // Mirrored, the bulge changes sign.
    let EntityKind::Polyline(p) = transform(&e, &mirror_in([0.0, 0.0], [1.0, 0.0]))
        .unwrap()
        .kind
    else {
        panic!("a polyline")
    };
    assert!((p.vertices[0].bulge + 1.0).abs() < 1e-12);
}
