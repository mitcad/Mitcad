// SPDX-License-Identifier: MIT
//! The modify commands (mitcad#4742) driven through the command line as a
//! person types and clicks: lines, arcs, circles and polylines with arcs
//! and widths.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::sync::Arc;

use mitcad_geom2d::bulge::{arc_center, bulge_of, segment_point, sweep_of};
use mitcad_geom2d::geometry::{P2, dist};

use super::super::{CommandLine, Ending, Input, Registry, Response};
use super::setting;
use crate::entity::{
    Arc as ArcEntity, Circle, Common, Entity, EntityKind, Insert, Line, Polyline, Vertex,
};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::tables::BlockDef;

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn pick(handle: Handle, at: P2) -> Input {
    Input::Pick { handle, at }
}

fn add(d: &mut Drafting, kind: EntityKind) -> Handle {
    let common = d.new_common();
    d.add(&SpaceId::Model, common, kind).unwrap()
}

fn line(a: P2, b: P2) -> EntityKind {
    EntityKind::Line(Line { start: a, end: b })
}

fn vertex(at: P2, bulge: f64, widths: [f64; 2]) -> Vertex {
    Vertex {
        at,
        bulge,
        start_width: widths[0],
        end_width: widths[1],
    }
}

fn polyline(vertices: Vec<Vertex>, closed: bool) -> EntityKind {
    EntityKind::Polyline(Polyline {
        vertices,
        closed,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    })
}

/// Gives the inputs in order to a new command line; every one taken
/// without a refusal. The last response.
fn run(d: &mut Drafting, inputs: &[Input]) -> Response {
    let mut line = CommandLine::new(Registry::standard());
    let mut last = None;
    for input in inputs {
        let r = line.input(d, &SpaceId::Model, input.clone());
        if let Some(message) = &r.message {
            panic!("{input:?} refused: {message}");
        }
        last = Some(r);
    }
    last.unwrap()
}

/// The refusal of the last input.
fn refused(d: &mut Drafting, inputs: &[Input]) -> String {
    let mut line = CommandLine::new(Registry::standard());
    let mut last = None;
    for input in inputs {
        last = Some(line.input(d, &SpaceId::Model, input.clone()));
    }
    last.unwrap().message.expect("a refusal")
}

fn kind(d: &Drafting, h: Handle) -> EntityKind {
    d.model.get(h).unwrap().kind.clone()
}

/// The entities' kinds in draw order.
fn kinds(d: &Drafting) -> Vec<EntityKind> {
    d.model.iter().map(|e| e.kind.clone()).collect()
}

fn close(a: P2, b: P2) -> bool {
    dist(a, b) < 1e-6
}

fn line_ends(k: &EntityKind) -> (P2, P2) {
    match k {
        EntityKind::Line(l) => (l.start, l.end),
        other => panic!("not a line: {other:?}"),
    }
}

fn arc_of(k: &EntityKind) -> ArcEntity {
    match k {
        EntityKind::Arc(a) => a.clone(),
        other => panic!("not an arc: {other:?}"),
    }
}

fn polyline_of(k: &EntityKind) -> Polyline {
    match k {
        EntityKind::Polyline(p) => p.clone(),
        other => panic!("not a polyline: {other:?}"),
    }
}

fn same_angle(a: f64, b: f64) -> bool {
    let d = (a - b).rem_euclid(TAU);
    d < 1e-9 || TAU - d < 1e-9
}

/// Trim with every entity as an edge: the piece between two cuts goes,
/// the line split in two (the second piece above the first); an end
/// piece goes; a line no edge crosses is erased. With an edge picked the
/// piece beyond it goes, and an object it does not cross is refused.
#[test]
fn trim_takes_the_piece_between_the_cuts() {
    let mut d = Drafting::new();
    let h = add(&mut d, line([0.0, 0.0], [30.0, 0.0]));
    add(&mut d, line([10.0, -5.0], [10.0, 5.0]));
    add(&mut d, line([20.0, -5.0], [20.0, 5.0]));
    let lonely = add(&mut d, line([0.0, 50.0], [5.0, 50.0]));
    let r = run(
        &mut d,
        &[
            text("tr"),
            Input::Enter,
            pick(h, [15.0, 0.0]),
            // A typed point picks the object nearest to it.
            text("2,50"),
            Input::Enter,
        ],
    );
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(close(line_ends(&kind(&d, h)).1, [10.0, 0.0]));
    let all = kinds(&d);
    assert_eq!(all.len(), 4, "{all:?}");
    // The second piece right above the first in the draw order.
    let (a, b) = line_ends(&all[1]);
    assert!(close(a, [20.0, 0.0]) && close(b, [30.0, 0.0]));
    assert!(d.model.get(lonely).is_none(), "nothing crosses it: erased");

    let mut d = Drafting::new();
    let h = add(&mut d, line([0.0, 0.0], [30.0, 0.0]));
    let edge = add(&mut d, line([10.0, -5.0], [10.0, 5.0]));
    add(&mut d, line([20.0, -5.0], [20.0, 5.0]));
    let other = add(&mut d, line([0.0, 50.0], [5.0, 50.0]));
    run(
        &mut d,
        &[
            text("trim"),
            Input::Selection {
                handles: vec![edge],
            },
            pick(h, [5.0, 0.0]),
        ],
    );
    assert!(close(line_ends(&kind(&d, h)).0, [10.0, 0.0]));
    let message = refused(
        &mut d,
        &[
            text("trim"),
            Input::Selection {
                handles: vec![edge],
            },
            pick(other, [2.0, 50.0]),
        ],
    );
    assert!(message.contains("No cutting edge"), "{message}");
    assert!(d.model.get(other).is_some());
}

/// A circle keeps the piece from the cut after the pick round to the cut
/// before it: picked at its top, the lower half stays as an arc.
#[test]
fn trim_cuts_a_circle_into_an_arc() {
    let mut d = Drafting::new();
    let c = add(
        &mut d,
        EntityKind::Circle(Circle {
            center: [0.0, 0.0],
            radius: 10.0,
        }),
    );
    add(&mut d, line([-20.0, 0.0], [20.0, 0.0]));
    run(&mut d, &[text("tr"), Input::Enter, pick(c, [0.0, 10.0])]);
    let a = arc_of(&kind(&d, c));
    assert!((a.radius - 10.0).abs() < 1e-9);
    assert!(same_angle(a.start_angle, PI), "{a:?}");
    assert!(same_angle(a.end_angle, 0.0), "{a:?}");
}

/// A polyline of lines and a half circle, with widths, trimmed at an edge
/// across it: the start piece goes, the segment cut keeps its width where
/// it is cut, the arc stays.
#[test]
fn trim_keeps_a_polylines_arcs_and_widths() {
    let mut d = Drafting::new();
    let p = add(
        &mut d,
        polyline(
            vec![
                vertex([0.0, 0.0], 0.0, [2.0, 4.0]),
                vertex([20.0, 0.0], 1.0, [0.0, 0.0]),
                vertex([20.0, 20.0], 0.0, [0.0, 0.0]),
                vertex([0.0, 20.0], 0.0, [0.0, 0.0]),
            ],
            false,
        ),
    );
    add(&mut d, line([10.0, -5.0], [10.0, 25.0]));
    run(&mut d, &[text("tr"), Input::Enter, pick(p, [5.0, 0.0])]);
    let kept = polyline_of(&kind(&d, p));
    assert_eq!(kept.vertices.len(), 4, "{kept:?}");
    assert!(close(kept.vertices[0].at, [10.0, 0.0]));
    assert!((kept.vertices[0].start_width - 3.0).abs() < 1e-9);
    assert!((kept.vertices[0].end_width - 4.0).abs() < 1e-9);
    assert!((kept.vertices[1].bulge - 1.0).abs() < 1e-9);
    assert!(close(kept.vertices[3].at, [0.0, 20.0]));
}

/// Trim, Extend, Fillet, Chamfer, Break, Lengthen, Offset and Join leave a
/// polyline's line type pattern running on over its vertices, or starting
/// anew at each, as it was (mitcad#6468).
#[test]
fn a_changed_polyline_keeps_its_pattern_over_the_vertices() {
    let commands: [(&str, Vec<Input>); 9] = [
        ("trim", vec![Input::Enter]),
        ("extend", vec![Input::Enter]),
        ("fillet", vec![text("r"), text("2"), text("p")]),
        ("chamfer", vec![text("d"), text("2"), text("2"), text("p")]),
        ("break", vec![]),
        ("break_at_point", vec![]),
        ("lengthen", vec![text("5")]),
        ("offset", vec![text("1")]),
        ("join", vec![]),
    ];
    for on in [true, false] {
        for (command, options) in &commands {
            let mut d = Drafting::new();
            let mut kind = polyline(
                vec![
                    vertex([0.0, 0.0], 0.0, [0.0, 0.0]),
                    vertex([20.0, 0.0], 0.0, [0.0, 0.0]),
                    vertex([20.0, 20.0], 0.0, [0.0, 0.0]),
                ],
                false,
            );
            if let EntityKind::Polyline(p) = &mut kind {
                p.linetype_gen = on;
            }
            let before = kind.clone();
            let p = add(&mut d, kind);
            // Across the first segment, and ahead of its start.
            add(&mut d, line([5.0, -5.0], [5.0, 5.0]));
            add(&mut d, line([-10.0, -5.0], [-10.0, 5.0]));
            let next = add(&mut d, line([20.0, 20.0], [40.0, 20.0]));
            let mut inputs = vec![text(command)];
            inputs.extend(options.iter().cloned());
            if *command == "join" {
                inputs.push(Input::Selection {
                    handles: vec![p, next],
                });
            } else {
                inputs.push(pick(p, [2.0, 0.0]));
            }
            match *command {
                "break" | "break_at_point" => inputs.push(text("10,0")),
                "offset" => inputs.push(text("2,5")),
                _ => {}
            }
            run(&mut d, &inputs);
            let polylines: Vec<Polyline> = kinds(&d)
                .iter()
                .filter_map(|k| match k {
                    EntityKind::Polyline(p) => Some(p.clone()),
                    _ => None,
                })
                .collect();
            assert!(
                polylines.iter().any(|p| *p != polyline_of(&before)),
                "{command} changed nothing"
            );
            assert!(
                polylines.iter().all(|p| p.linetype_gen == on),
                "{command}: {polylines:?}"
            );
        }
    }
}

/// Extend: a line to an edge ahead, an arc round its circle, an open
/// polyline's arc end round its circle; with nothing ahead refused.
#[test]
fn extend_runs_ends_to_the_nearest_edge() {
    let mut d = Drafting::new();
    let h = add(&mut d, line([0.0, 0.0], [5.0, 0.0]));
    add(&mut d, line([10.0, -5.0], [10.0, 5.0]));
    add(&mut d, line([30.0, -5.0], [30.0, 5.0]));
    run(&mut d, &[text("ex"), Input::Enter, pick(h, [4.0, 0.0])]);
    let (a, b) = line_ends(&kind(&d, h));
    assert!(close(a, [0.0, 0.0]) && close(b, [10.0, 0.0]), "{b:?}");

    let mut d = Drafting::new();
    let arc = add(
        &mut d,
        EntityKind::Arc(ArcEntity {
            center: [0.0, 0.0],
            radius: 10.0,
            start_angle: 0.0,
            end_angle: FRAC_PI_4,
        }),
    );
    add(&mut d, line([0.0, 1.0], [0.0, 20.0]));
    run(
        &mut d,
        &[text("extend"), Input::Enter, pick(arc, [7.0, 7.0])],
    );
    let a = arc_of(&kind(&d, arc));
    assert!(same_angle(a.end_angle, FRAC_PI_2), "{a:?}");
    assert!(same_angle(a.start_angle, 0.0));

    // A line, then a quarter circle about 0,10 from 0,0 to 10,10; its end
    // runs on round the circle to y = 15.
    let mut d = Drafting::new();
    let p = add(
        &mut d,
        polyline(
            vec![
                vertex([-10.0, 0.0], 0.0, [1.0, 1.0]),
                vertex([0.0, 0.0], bulge_of(FRAC_PI_2), [1.0, 1.0]),
                vertex([10.0, 10.0], 0.0, [0.0, 0.0]),
            ],
            false,
        ),
    );
    add(&mut d, line([-20.0, 15.0], [20.0, 15.0]));
    run(&mut d, &[text("ex"), Input::Enter, pick(p, [10.0, 9.0])]);
    let ext = polyline_of(&kind(&d, p));
    let end = ext.vertices[2].at;
    assert!(close(end, [10.0 * (PI / 6.0).cos(), 15.0]), "{end:?}");
    assert!((sweep_of(ext.vertices[1].bulge) - 2.0 * PI / 3.0).abs() < 1e-9);
    assert_eq!(ext.vertices[1].start_width, 1.0);

    let mut d = Drafting::new();
    let lonely = add(&mut d, line([0.0, 0.0], [5.0, 0.0]));
    let message = refused(
        &mut d,
        &[text("ex"), Input::Enter, pick(lonely, [4.0, 0.0])],
    );
    assert!(message.contains("No boundary edge"), "{message}");
}

/// Offset by a distance to a side, through a point, a circle inwards, a
/// closed polyline with a round side outwards keeping its widths; the
/// distance kept as the next run's default.
#[test]
fn offset_copies_at_a_distance_or_through_a_point() {
    let mut d = Drafting::new();
    let h = add(&mut d, line([0.0, 0.0], [10.0, 0.0]));
    let c = add(
        &mut d,
        EntityKind::Circle(Circle {
            center: [50.0, 0.0],
            radius: 10.0,
        }),
    );
    run(
        &mut d,
        &[
            text("o"),
            text("2"),
            pick(h, [5.0, 0.0]),
            text("5,5"),
            pick(c, [60.0, 0.0]),
            text("55,0"),
            Input::Enter,
        ],
    );
    assert_eq!(setting(&d, "$OFFSETDIST"), Some(2.0));
    let all = kinds(&d);
    assert_eq!(all.len(), 4);
    let (a, b) = line_ends(&all[2]);
    assert!(close(a, [0.0, 2.0]) && close(b, [10.0, 2.0]), "{a:?} {b:?}");
    match &all[3] {
        EntityKind::Circle(c) => {
            assert!((c.radius - 8.0).abs() < 1e-9 && close(c.center, [50.0, 0.0]))
        }
        other => panic!("{other:?}"),
    }
    // Enter takes the kept distance; Through passes the copy through a
    // point.
    run(
        &mut d,
        &[text("o"), Input::Enter, pick(h, [5.0, 0.0]), text("5,-5")],
    );
    let (a, _) = line_ends(&kinds(&d)[4]);
    assert!(close(a, [0.0, -2.0]));
    run(
        &mut d,
        &[text("o"), text("t"), pick(h, [5.0, 0.0]), text("3,-4")],
    );
    let (a, b) = line_ends(&kinds(&d)[5]);
    assert!(close(a, [0.0, -4.0]) && close(b, [10.0, -4.0]));
    assert_eq!(setting(&d, "$OFFSETDIST"), Some(-1.0));

    let mut d = Drafting::new();
    let p = add(
        &mut d,
        polyline(
            vec![
                vertex([0.0, 0.0], 0.0, [1.0, 1.0]),
                vertex([10.0, 0.0], 1.0, [0.0, 0.0]),
                vertex([10.0, 10.0], 0.0, [0.0, 0.0]),
                vertex([0.0, 10.0], 0.0, [0.0, 0.0]),
            ],
            true,
        ),
    );
    run(
        &mut d,
        &[text("o"), text("1"), pick(p, [5.0, 0.0]), text("-5,5")],
    );
    let copy = polyline_of(&kinds(&d)[1]);
    assert!(copy.closed);
    assert_eq!(copy.vertices.len(), 4, "{copy:?}");
    assert!(close(copy.vertices[0].at, [-1.0, -1.0]));
    assert_eq!(copy.vertices[0].start_width, 1.0);
    let (_, r) = arc_center(
        copy.vertices[1].at,
        copy.vertices[2].at,
        copy.vertices[1].bulge,
    );
    assert!((r - 6.0).abs() < 1e-9);
}

/// Fillet: two crossing lines with a radius typed by its option, cut back
/// to an arc between them; a radius of 0 runs them to their corner.
#[test]
fn fillet_rounds_two_lines() {
    let mut d = Drafting::new();
    let a = add(&mut d, line([0.0, 0.0], [12.0, 0.0]));
    let b = add(&mut d, line([10.0, -2.0], [10.0, 10.0]));
    let r = run(
        &mut d,
        &[
            text("f"),
            text("r"),
            text("2"),
            pick(a, [5.0, 0.0]),
            pick(b, [10.0, 5.0]),
        ],
    );
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(setting(&d, "$FILLETRAD"), Some(2.0));
    let (s, e) = line_ends(&kind(&d, a));
    assert!(close(s, [0.0, 0.0]) && close(e, [8.0, 0.0]), "{e:?}");
    let (s, e) = line_ends(&kind(&d, b));
    assert!(close(s, [10.0, 2.0]) && close(e, [10.0, 10.0]), "{s:?}");
    let arc = arc_of(&kinds(&d)[2]);
    assert!(close(arc.center, [8.0, 2.0]) && (arc.radius - 2.0).abs() < 1e-9);
    assert!(same_angle(arc.start_angle, -FRAC_PI_2) && same_angle(arc.end_angle, 0.0));

    let mut d = Drafting::new();
    let a = add(&mut d, line([0.0, 0.0], [8.0, 0.0]));
    let b = add(&mut d, line([10.0, 2.0], [10.0, 10.0]));
    run(
        &mut d,
        &[text("fillet"), pick(a, [5.0, 0.0]), pick(b, [10.0, 5.0])],
    );
    assert!(close(line_ends(&kind(&d, a)).1, [10.0, 0.0]));
    assert!(close(line_ends(&kind(&d, b)).0, [10.0, 0.0]));
    assert_eq!(kinds(&d).len(), 2, "no arc at radius 0");
}

/// Fillet on a polyline: the corner between its line and its arc segment
/// picked, and Polyline rounding every corner of a rectangle; the widths
/// carried over.
#[test]
fn fillet_rounds_polyline_corners() {
    let mut d = Drafting::new();
    let arc_end = [10.0, 10.0];
    let p = add(
        &mut d,
        polyline(
            vec![
                vertex([0.0, 0.0], 0.0, [2.0, 2.0]),
                vertex([10.0, 0.0], -0.5, [2.0, 2.0]),
                vertex(arc_end, 0.0, [0.0, 0.0]),
            ],
            false,
        ),
    );
    let on_arc = segment_point([10.0, 0.0], arc_end, -0.5, 0.5);
    run(
        &mut d,
        &[
            text("f"),
            text("r"),
            text("1"),
            pick(p, [5.0, 0.0]),
            pick(p, on_arc),
        ],
    );
    let round = polyline_of(&kind(&d, p));
    assert_eq!(round.vertices.len(), 4, "{round:?}");
    assert!(round.vertices[1].at[1].abs() < 1e-9, "touches the line");
    let (center, radius) = arc_center([10.0, 0.0], arc_end, -0.5);
    assert!((dist(round.vertices[2].at, center) - radius).abs() < 1e-9);
    assert!(close(round.vertices[3].at, arc_end));
    assert_eq!(round.vertices[1].start_width, 2.0);

    let mut d = Drafting::new();
    let rect = add(
        &mut d,
        polyline(
            vec![
                vertex([0.0, 0.0], 0.0, [0.0, 0.0]),
                vertex([10.0, 0.0], 0.0, [0.0, 0.0]),
                vertex([10.0, 5.0], 0.0, [0.0, 0.0]),
                vertex([0.0, 5.0], 0.0, [0.0, 0.0]),
            ],
            true,
        ),
    );
    run(
        &mut d,
        &[
            text("f"),
            text("r"),
            text("1"),
            text("p"),
            pick(rect, [5.0, 0.0]),
        ],
    );
    let round = polyline_of(&kind(&d, rect));
    assert_eq!(round.vertices.len(), 8);
    assert!(round.closed);
    // Radius 1: four quarter circles bulging out, the first corner's from
    // or to 1,0.
    let quarters = round
        .vertices
        .iter()
        .filter(|v| (v.bulge - bulge_of(FRAC_PI_2)).abs() < 1e-9)
        .count();
    assert_eq!(quarters, 4, "{round:?}");
    assert!(
        round.vertices.iter().any(|v| close(v.at, [1.0, 0.0])),
        "{round:?}"
    );
}

/// Chamfer: two lines cut at two distances with a line between them;
/// Polyline cuts every corner of a rectangle.
#[test]
fn chamfer_cuts_corners() {
    let mut d = Drafting::new();
    let a = add(&mut d, line([0.0, 0.0], [12.0, 0.0]));
    let b = add(&mut d, line([10.0, -2.0], [10.0, 10.0]));
    run(
        &mut d,
        &[
            text("cha"),
            text("d"),
            text("2"),
            text("3"),
            pick(a, [5.0, 0.0]),
            pick(b, [10.0, 5.0]),
        ],
    );
    assert_eq!(setting(&d, "$CHAMFERA"), Some(2.0));
    assert_eq!(setting(&d, "$CHAMFERB"), Some(3.0));
    assert!(close(line_ends(&kind(&d, a)).1, [8.0, 0.0]));
    assert!(close(line_ends(&kind(&d, b)).0, [10.0, 3.0]));
    let (s, e) = line_ends(&kinds(&d)[2]);
    assert!(close(s, [8.0, 0.0]) && close(e, [10.0, 3.0]));

    let rect = add(
        &mut d,
        polyline(
            vec![
                vertex([0.0, 20.0], 0.0, [0.0, 0.0]),
                vertex([10.0, 20.0], 0.0, [0.0, 0.0]),
                vertex([10.0, 25.0], 0.0, [0.0, 0.0]),
                vertex([0.0, 25.0], 0.0, [0.0, 0.0]),
            ],
            true,
        ),
    );
    run(
        &mut d,
        &[
            text("cha"),
            text("d"),
            text("1"),
            text("1"),
            text("p"),
            pick(rect, [5.0, 20.0]),
        ],
    );
    let cut = polyline_of(&kind(&d, rect));
    assert_eq!(cut.vertices.len(), 8);
    // Distances 1 and 1, straight.
    assert!(cut.vertices.iter().all(|v| v.bulge == 0.0), "{cut:?}");
    assert!(
        cut.vertices.iter().any(|v| close(v.at, [1.0, 20.0])),
        "{cut:?}"
    );
    // An arc is no line for a chamfer.
    let arc = add(
        &mut d,
        EntityKind::Arc(ArcEntity {
            center: [50.0, 0.0],
            radius: 5.0,
            start_angle: 0.0,
            end_angle: PI,
        }),
    );
    let message = refused(
        &mut d,
        &[text("cha"), pick(arc, [50.0, 5.0]), pick(b, [10.0, 5.0])],
    );
    assert!(message.contains("two lines"), "{message}");
}

/// Break: a line between its pick and a second point; First point asks
/// for another first point; a circle loses the stretch counter-clockwise
/// from the first point to the second. Break at Point splits a polyline
/// with an arc in two, keeping the arc and the widths.
#[test]
fn break_takes_away_a_stretch_or_splits() {
    let mut d = Drafting::new();
    let h = add(&mut d, line([0.0, 0.0], [10.0, 0.0]));
    run(&mut d, &[text("br"), pick(h, [2.0, 0.0]), text("6,0")]);
    assert!(close(line_ends(&kind(&d, h)).1, [2.0, 0.0]));
    let (a, b) = line_ends(&kinds(&d)[1]);
    assert!(close(a, [6.0, 0.0]) && close(b, [10.0, 0.0]));

    run(
        &mut d,
        &[
            text("break"),
            pick(h, [1.0, 0.0]),
            text("f"),
            text("0.5,0"),
            text("1.5,0"),
        ],
    );
    assert!(close(line_ends(&kind(&d, h)).1, [0.5, 0.0]));

    let c = add(
        &mut d,
        EntityKind::Circle(Circle {
            center: [50.0, 0.0],
            radius: 10.0,
        }),
    );
    run(&mut d, &[text("br"), pick(c, [60.0, 0.0]), text("50,10")]);
    let a = arc_of(&kind(&d, c));
    assert!(
        same_angle(a.start_angle, FRAC_PI_2) && same_angle(a.end_angle, 0.0),
        "{a:?}"
    );

    let p = add(
        &mut d,
        polyline(
            vec![
                vertex([0.0, 50.0], 0.0, [2.0, 2.0]),
                vertex([10.0, 50.0], 1.0, [0.0, 0.0]),
                vertex([10.0, 60.0], 0.0, [0.0, 0.0]),
            ],
            false,
        ),
    );
    run(
        &mut d,
        &[text("break_at_point"), pick(p, [4.0, 50.0]), text("5,50")],
    );
    let first = polyline_of(&kind(&d, p));
    assert_eq!(first.vertices.len(), 2);
    assert!(close(first.vertices[1].at, [5.0, 50.0]));
    assert_eq!(first.vertices[0].end_width, 2.0);
    let second = polyline_of(kinds(&d).last().unwrap());
    assert_eq!(second.vertices.len(), 3);
    assert!(close(second.vertices[0].at, [5.0, 50.0]));
    assert!((second.vertices[1].bulge - 1.0).abs() < 1e-9);
    // The arc left of the circle (90° round to 0°) split at its end.
    let message = refused(
        &mut d,
        &[text("break_at_point"), pick(c, [50.0, 10.0]), text("60,0")],
    );
    assert!(message.contains("an end"), "{message}");
    let whole = add(
        &mut d,
        EntityKind::Circle(Circle {
            center: [50.0, 100.0],
            radius: 10.0,
        }),
    );
    let message = refused(
        &mut d,
        &[
            text("break_at_point"),
            pick(whole, [60.0, 100.0]),
            text("40,100"),
        ],
    );
    assert!(message.contains("closed"), "{message}");
}

/// Join: lines on one line into one, arcs of one circle into one arc and
/// into the circle, a line, an arc and a polyline with a width meeting end
/// to end into one closed polyline.
#[test]
fn join_makes_one_object() {
    let mut d = Drafting::new();
    let a = add(&mut d, line([0.0, 0.0], [5.0, 0.0]));
    let b = add(&mut d, line([7.0, 0.0], [10.0, 0.0]));
    run(
        &mut d,
        &[
            text("j"),
            Input::Selection {
                handles: vec![a, b],
            },
        ],
    );
    assert_eq!(line_ends(&kind(&d, a)), ([0.0, 0.0], [10.0, 0.0]));
    assert!(d.model.get(b).is_none());

    let arc = |start: f64, end: f64| {
        EntityKind::Arc(ArcEntity {
            center: [50.0, 0.0],
            radius: 5.0,
            start_angle: start,
            end_angle: end,
        })
    };
    let a = add(&mut d, arc(0.0, FRAC_PI_2));
    let b = add(&mut d, arc(FRAC_PI_2, PI));
    run(
        &mut d,
        &[
            text("join"),
            Input::Selection {
                handles: vec![a, b],
            },
        ],
    );
    let joined = arc_of(&kind(&d, a));
    assert!(same_angle(joined.start_angle, 0.0) && same_angle(joined.end_angle, PI));
    let c = add(&mut d, arc(PI, TAU));
    run(
        &mut d,
        &[
            text("j"),
            Input::Selection {
                handles: vec![a, c],
            },
        ],
    );
    assert!(matches!(kind(&d, a), EntityKind::Circle(_)));

    let mut d = Drafting::new();
    let l1 = add(&mut d, line([0.0, 0.0], [10.0, 0.0]));
    let half = add(
        &mut d,
        EntityKind::Arc(ArcEntity {
            center: [10.0, 5.0],
            radius: 5.0,
            start_angle: -FRAC_PI_2,
            end_angle: FRAC_PI_2,
        }),
    );
    let l2 = add(&mut d, line([10.0, 10.0], [0.0, 10.0]));
    let wide = add(
        &mut d,
        EntityKind::Polyline(Polyline {
            vertices: vec![Vertex::at([0.0, 0.0]), Vertex::at([0.0, 10.0])],
            closed: false,
            width: 1.0,
            linetype_gen: false,
            curve: None,
        }),
    );
    run(
        &mut d,
        &[
            text("j"),
            Input::Selection {
                handles: vec![l1, half, l2, wide],
            },
        ],
    );
    let all = kinds(&d);
    assert_eq!(all.len(), 1, "{all:?}");
    let p = polyline_of(&all[0]);
    assert!(p.closed);
    assert_eq!(p.vertices.len(), 4, "{p:?}");
    assert!((p.vertices[1].bulge - 1.0).abs() < 1e-9);
    assert_eq!(p.vertices[3].start_width, 1.0);
    assert_eq!(d.model.handles(), vec![l1], "the first keeps its handle");

    let mut d = Drafting::new();
    let a = add(&mut d, line([0.0, 0.0], [5.0, 0.0]));
    let b = add(&mut d, line([7.0, 1.0], [10.0, 3.0]));
    let message = refused(
        &mut d,
        &[
            text("j"),
            Input::Selection {
                handles: vec![a, b],
            },
        ],
    );
    assert!(message.contains("end to end"), "{message}");
}

/// Explode: a polyline with an arc into lines and an arc in its place; a
/// block reference turned, scaled and arrayed into its block's copies.
#[test]
fn explode_takes_polylines_and_blocks_apart() {
    let mut d = Drafting::new();
    let before = add(&mut d, line([0.0, -10.0], [1.0, -10.0]));
    let p = add(
        &mut d,
        polyline(
            vec![
                vertex([0.0, 0.0], 0.0, [1.0, 1.0]),
                vertex([10.0, 0.0], 1.0, [0.0, 0.0]),
                vertex([10.0, 10.0], 0.0, [0.0, 0.0]),
                vertex([0.0, 10.0], 0.0, [0.0, 0.0]),
            ],
            false,
        ),
    );
    let after = add(&mut d, line([0.0, 20.0], [1.0, 20.0]));
    run(&mut d, &[text("x"), Input::Selection { handles: vec![p] }]);
    assert!(d.model.get(p).is_none());
    let all = kinds(&d);
    assert_eq!(all.len(), 5);
    assert_eq!(d.model.handles()[0], before);
    assert_eq!(d.model.handles()[4], after, "the parts in its place");
    assert!(matches!(all[1], EntityKind::Line(_)));
    let a = arc_of(&all[2]);
    assert!(close(a.center, [10.0, 5.0]) && (a.radius - 5.0).abs() < 1e-9);
    assert!(matches!(all[3], EntityKind::Line(_)));

    let mut d = Drafting::new();
    let block = d.next_handle();
    let mut def = BlockDef::new(block, "B", [1.0, 0.0]);
    def.entities.push(Entity::new(
        d.next_handle(),
        Common::on(d.tables.current_layer),
        line([1.0, 0.0], [3.0, 0.0]),
    ));
    def.entities.push(Entity::new(
        d.next_handle(),
        Common::on(d.tables.current_layer),
        EntityKind::Circle(Circle {
            center: [1.0, 1.0],
            radius: 1.0,
        }),
    ));
    Arc::make_mut(&mut d.tables).blocks.insert(def);
    let insert = add(
        &mut d,
        EntityKind::Insert(Insert {
            block,
            at: [100.0, 0.0],
            scale: [2.0, 2.0],
            rotation: FRAC_PI_2,
            columns: 2,
            rows: 1,
            column_spacing: 10.0,
            row_spacing: 0.0,
            attributes: Vec::new(),
            extent: None,
        }),
    );
    run(
        &mut d,
        &[
            text("explode"),
            Input::Selection {
                handles: vec![insert],
            },
        ],
    );
    let all = kinds(&d);
    assert_eq!(all.len(), 4, "{all:?}");
    // The block's line from its base 4 long along +y after the turn.
    let (s, e) = line_ends(&all[0]);
    assert!(
        close(s, [100.0, 0.0]) && close(e, [100.0, 4.0]),
        "{s:?} {e:?}"
    );
    match &all[1] {
        EntityKind::Circle(c) => {
            assert!(close(c.center, [98.0, 0.0]) && (c.radius - 2.0).abs() < 1e-9)
        }
        other => panic!("{other:?}"),
    }
    // The second column 10 further along the block's x axis: +y.
    let (s, _) = line_ends(&all[2]);
    assert!(close(s, [100.0, 10.0]), "{s:?}");
}

/// Lengthen by a length, by a percentage at the start, to a total on an
/// arc, and an open polyline's arc end; shrinking to nothing refused.
#[test]
fn lengthen_changes_ends() {
    let mut d = Drafting::new();
    let h = add(&mut d, line([0.0, 0.0], [10.0, 0.0]));
    run(&mut d, &[text("len"), text("5"), pick(h, [9.0, 0.0])]);
    assert!(close(line_ends(&kind(&d, h)).1, [15.0, 0.0]));
    run(
        &mut d,
        &[text("len"), text("p"), text("50"), pick(h, [1.0, 0.0])],
    );
    let (s, e) = line_ends(&kind(&d, h));
    assert!(close(s, [7.5, 0.0]) && close(e, [15.0, 0.0]), "{s:?}");

    let arc = add(
        &mut d,
        EntityKind::Arc(ArcEntity {
            center: [50.0, 0.0],
            radius: 10.0,
            start_angle: 0.0,
            end_angle: FRAC_PI_4,
        }),
    );
    run(
        &mut d,
        &[
            text("lengthen"),
            text("t"),
            text(&format!("{}", 10.0 * FRAC_PI_2)),
            pick(arc, [57.0, 7.0]),
        ],
    );
    assert!(same_angle(arc_of(&kind(&d, arc)).end_angle, FRAC_PI_2));

    let p = add(
        &mut d,
        polyline(
            vec![
                vertex([-10.0, 100.0], 0.0, [0.0, 0.0]),
                vertex([0.0, 100.0], bulge_of(FRAC_PI_2), [0.0, 0.0]),
                vertex([10.0, 110.0], 0.0, [0.0, 0.0]),
            ],
            false,
        ),
    );
    run(
        &mut d,
        &[
            text("len"),
            text(&format!("{}", 10.0 * PI / 6.0)),
            pick(p, [10.0, 109.0]),
        ],
    );
    let longer = polyline_of(&kind(&d, p));
    assert!(close(
        longer.vertices[2].at,
        [10.0 * (PI / 6.0).cos(), 115.0]
    ));

    let message = refused(&mut d, &[text("len"), text("-20"), pick(h, [14.0, 0.0])]);
    assert!(message.contains("nothing"), "{message}");
}

/// A pick goes where it is asked for: at a point prompt its point, at a
/// selection prompt its entity; a typed point at an entity prompt with
/// nothing near is refused.
#[test]
fn a_pick_answers_point_selection_and_entity_steps() {
    let mut d = Drafting::new();
    let h = add(&mut d, line([0.0, 0.0], [10.0, 0.0]));
    run(
        &mut d,
        &[text("l"), pick(h, [3.0, 0.0]), text("3,5"), Input::Enter],
    );
    let (s, e) = line_ends(&kinds(&d)[1]);
    assert_eq!((s, e), ([3.0, 0.0], [3.0, 5.0]));
    let edge = d.model.handles()[1];
    run(
        &mut d,
        &[
            text("tr"),
            // The pick is the whole selection of the edges step.
            pick(edge, [3.0, 2.0]),
            pick(h, [8.0, 0.0]),
        ],
    );
    assert!(close(line_ends(&kind(&d, h)).1, [3.0, 0.0]));
    let message = refused(&mut d, &[text("tr"), Input::Enter, text("500,500")]);
    assert!(message.contains("No object"), "{message}");
}
