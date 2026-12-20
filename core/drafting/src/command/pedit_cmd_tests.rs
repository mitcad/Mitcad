// SPDX-License-Identifier: MIT
//! Edit Polyline (mitcad#5221) driven through the command line as a
//! person types and clicks: each option, a line turned into a polyline,
//! Multiple with a fuzz distance, Edit vertex's edits with its mark, fit,
//! spline fit and decurve, Undo, and the polyline grips' Add Vertex,
//! Remove Vertex and Convert to Arc / Line.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_8};

use mitcad_geom2d::geometry::{P2, dist};

use super::{CommandLine, Ending, Input, Registry, Response};
use crate::entity::{Arc as ArcEntity, EntityKind, Line, Polyline, PolylineFit, Vertex};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn option(id: &str) -> Input {
    Input::Option { id: id.to_string() }
}

fn pick(handle: Handle, at: P2) -> Input {
    Input::Pick { handle, at }
}

fn point(at: P2) -> Input {
    Input::Point { at }
}

fn add(d: &mut Drafting, kind: EntityKind) -> Handle {
    let common = d.new_common();
    d.add(&SpaceId::Model, common, kind).unwrap()
}

fn open_polyline(points: &[P2]) -> EntityKind {
    EntityKind::Polyline(Polyline::new(
        points.iter().map(|p| Vertex::at(*p)).collect(),
        false,
    ))
}

fn poly(d: &Drafting, h: Handle) -> Polyline {
    match &d.model.get(h).expect("the entity").kind {
        EntityKind::Polyline(p) => p.clone(),
        other => panic!("not a polyline: {other:?}"),
    }
}

fn points(p: &Polyline) -> Vec<P2> {
    p.vertices.iter().map(|v| v.at).collect()
}

fn near(a: P2, b: P2) -> bool {
    dist(a, b) < 1e-9
}

fn same_points(got: &[P2], want: &[P2]) -> bool {
    got.len() == want.len() && got.iter().zip(want).all(|(a, b)| near(*a, *b))
}

/// Gives the inputs in order; every one taken without a refusal. The
/// last response.
fn run(line: &mut CommandLine, d: &mut Drafting, inputs: &[Input]) -> Response {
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

fn prompt(r: &Response) -> String {
    r.prompt
        .as_ref()
        .map(|p| p.prompt.clone())
        .unwrap_or_default()
}

fn option_ids(r: &Response) -> Vec<String> {
    r.prompt
        .as_ref()
        .map(|p| p.options.iter().map(|o| o.id.clone()).collect())
        .unwrap_or_default()
}

fn mark(r: &Response) -> Option<P2> {
    r.prompt.as_ref().and_then(|p| p.mark)
}

/// Close, Open and Width on one polyline, typed by their first letters;
/// the command one undo step at its end.
#[test]
fn close_open_and_width_are_one_undo_step() {
    let mut d = Drafting::new();
    let h = add(
        &mut d,
        open_polyline(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]),
    );
    let mut line = CommandLine::new(Registry::standard());
    let r = run(&mut line, &mut d, &[text("pe")]);
    assert_eq!(prompt(&r), "Select a polyline");
    assert!(option_ids(&r).contains(&"multiple".to_string()));
    let r = run(&mut line, &mut d, &[pick(h, [5.0, 0.0])]);
    assert_eq!(prompt(&r), "Enter an option");
    let ids = option_ids(&r);
    assert!(ids.contains(&"close".to_string()) && !ids.contains(&"open".to_string()));
    assert!(
        !ids.contains(&"undo".to_string()),
        "nothing to take back yet"
    );
    let r = run(&mut line, &mut d, &[text("c")]);
    assert!(poly(&d, h).closed);
    let ids = option_ids(&r);
    assert!(ids.contains(&"open".to_string()) && ids.contains(&"undo".to_string()));
    let r = run(&mut line, &mut d, &[text("w")]);
    assert_eq!(prompt(&r), "New width for all segments");
    run(&mut line, &mut d, &[text("2")]);
    assert_eq!(poly(&d, h).width, 2.0);
    run(&mut line, &mut d, &[text("o")]);
    assert!(!poly(&d, h).closed);
    let r = run(&mut line, &mut d, &[Input::Enter]);
    assert_eq!(r.ended, Some(Ending::Finished), "{r:?}");
    assert!(r.before.is_some(), "one undo step");
    let before = r.before.unwrap();
    match &before.model.get(h).unwrap().kind {
        EntityKind::Polyline(p) => assert!(!p.closed && p.width == 0.0),
        other => panic!("{other:?}"),
    }
}

/// A line and an arc picked become polylines with Yes (the default); No
/// leaves the object as it is and ends.
#[test]
fn a_line_or_an_arc_picked_becomes_a_polyline() {
    let mut d = Drafting::new();
    let l = add(
        &mut d,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        }),
    );
    let mut line = CommandLine::new(Registry::standard());
    let r = run(&mut line, &mut d, &[text("pedit"), pick(l, [5.0, 0.0])]);
    assert_eq!(
        prompt(&r),
        "The object is not a polyline. Turn it into one?"
    );
    let r = run(&mut line, &mut d, &[Input::Enter]);
    assert_eq!(prompt(&r), "Enter an option");
    assert!(same_points(
        &points(&poly(&d, l)),
        &[[0.0, 0.0], [10.0, 0.0]]
    ));
    run(&mut line, &mut d, &[Input::Enter]);

    let a = add(
        &mut d,
        EntityKind::Arc(ArcEntity {
            center: [0.0, 50.0],
            radius: 5.0,
            start_angle: 0.0,
            end_angle: FRAC_PI_2,
        }),
    );
    run(
        &mut line,
        &mut d,
        &[text("pe"), pick(a, [5.0, 50.0]), text("y")],
    );
    let p = poly(&d, a);
    assert!(same_points(&points(&p), &[[5.0, 50.0], [0.0, 55.0]]));
    assert!((p.vertices[0].bulge - FRAC_PI_8.tan()).abs() < 1e-12);
    run(&mut line, &mut d, &[Input::Enter]);

    let k = add(
        &mut d,
        EntityKind::Line(Line {
            start: [0.0, 90.0],
            end: [10.0, 90.0],
        }),
    );
    let r = run(
        &mut line,
        &mut d,
        &[text("pe"), pick(k, [5.0, 90.0]), text("n")],
    );
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(matches!(d.model.get(k).unwrap().kind, EntityKind::Line(_)));
}

/// Multiple: two lines with a gap turned into polylines and joined with a
/// fuzz distance, by Extend (the default) and by Add.
#[test]
fn multiple_joins_with_a_fuzz_distance() {
    let lines = |d: &mut Drafting| {
        let a = add(
            d,
            EntityKind::Line(Line {
                start: [0.0, 0.0],
                end: [10.0, 0.0],
            }),
        );
        let b = add(
            d,
            EntityKind::Line(Line {
                start: [10.5, 0.5],
                end: [10.5, 10.0],
            }),
        );
        (a, b)
    };
    let mut d = Drafting::new();
    let (a, b) = lines(&mut d);
    let mut line = CommandLine::new(Registry::standard());
    let r = run(
        &mut line,
        &mut d,
        &[
            text("pe"),
            text("m"),
            Input::Selection {
                handles: vec![a, b],
            },
        ],
    );
    assert_eq!(prompt(&r), "Turn the lines and arcs into polylines?");
    let r = run(&mut line, &mut d, &[Input::Enter]);
    let ids = option_ids(&r);
    assert!(ids.contains(&"close".to_string()) && ids.contains(&"open".to_string()));
    assert!(!ids.contains(&"edit_vertex".to_string()));
    let r = run(&mut line, &mut d, &[text("j")]);
    assert_eq!(prompt(&r), "Fuzz distance");
    // A gap of about 0.7 is wider than 0.5: nothing joins.
    run(&mut line, &mut d, &[text("0.5")]);
    assert!(d.model.get(b).is_some());
    // Within 1: the two end segments run on to where their lines meet.
    run(&mut line, &mut d, &[text("j"), text("1"), Input::Enter]);
    assert!(d.model.get(b).is_none(), "the second joined into the first");
    assert!(same_points(
        &points(&poly(&d, a)),
        &[[0.0, 0.0], [10.5, 0.0], [10.5, 10.0]]
    ));

    let mut d = Drafting::new();
    let (a, b) = lines(&mut d);
    let mut line = CommandLine::new(Registry::standard());
    let r = run(
        &mut line,
        &mut d,
        &[
            text("pe"),
            text("m"),
            Input::Selection {
                handles: vec![a, b],
            },
            text("y"),
            text("j"),
            text("j"),
        ],
    );
    assert_eq!(prompt(&r), "Join type");
    run(&mut line, &mut d, &[text("a"), text("1"), Input::Enter]);
    assert!(d.model.get(b).is_none());
    assert!(same_points(
        &points(&poly(&d, a)),
        &[[0.0, 0.0], [10.0, 0.0], [10.5, 0.5], [10.5, 10.0]]
    ));
}

/// Join of one polyline: a line meeting its end joined onto it.
#[test]
fn join_grows_one_polyline() {
    let mut d = Drafting::new();
    let h = add(&mut d, open_polyline(&[[0.0, 0.0], [10.0, 0.0]]));
    let l = add(
        &mut d,
        EntityKind::Line(Line {
            start: [10.0, 10.0],
            end: [10.0, 0.0],
        }),
    );
    let mut line = CommandLine::new(Registry::standard());
    let r = run(
        &mut line,
        &mut d,
        &[text("pe"), pick(h, [5.0, 0.0]), text("j")],
    );
    assert_eq!(prompt(&r), "Objects to join");
    run(
        &mut line,
        &mut d,
        &[Input::Selection { handles: vec![l] }, Input::Enter],
    );
    assert!(d.model.get(l).is_none());
    assert!(same_points(
        &points(&poly(&d, h)),
        &[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]
    ));
}

/// Edit vertex: the current vertex marked, Next, Insert, Move and Width
/// of a segment, eXit typed by its key letter.
#[test]
fn edit_vertex_inserts_moves_and_widens() {
    let mut d = Drafting::new();
    let h = add(
        &mut d,
        open_polyline(&[[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]]),
    );
    let mut line = CommandLine::new(Registry::standard());
    let r = run(
        &mut line,
        &mut d,
        &[text("pe"), pick(h, [5.0, 0.0]), text("e")],
    );
    assert_eq!(prompt(&r), "Enter a vertex editing option");
    assert_eq!(mark(&r), Some([0.0, 0.0]));
    let r = run(&mut line, &mut d, &[Input::Enter]);
    assert_eq!(mark(&r), Some([10.0, 0.0]), "Enter is Next");
    let r = run(&mut line, &mut d, &[text("i")]);
    assert_eq!(prompt(&r), "Location of the new vertex");
    let r = run(&mut line, &mut d, &[text("15,5")]);
    assert!(same_points(
        &points(&poly(&d, h)),
        &[[0.0, 0.0], [10.0, 0.0], [15.0, 5.0], [20.0, 0.0]]
    ));
    assert_eq!(
        mark(&r),
        Some([15.0, 5.0]),
        "the new vertex is the current one"
    );
    run(&mut line, &mut d, &[text("m"), text("15,6")]);
    assert!(near(poly(&d, h).vertices[2].at, [15.0, 6.0]));
    let r = run(&mut line, &mut d, &[text("w")]);
    assert_eq!(prompt(&r), "Starting width for the next segment");
    let r = run(&mut line, &mut d, &[text("1")]);
    assert_eq!(prompt(&r), "Ending width for the next segment");
    run(&mut line, &mut d, &[text("3")]);
    let v = &poly(&d, h).vertices[2];
    assert_eq!((v.start_width, v.end_width), (1.0, 3.0));
    let r = run(&mut line, &mut d, &[text("p")]);
    assert_eq!(mark(&r), Some([10.0, 0.0]), "Previous");
    let r = run(&mut line, &mut d, &[text("x")]);
    assert_eq!(prompt(&r), "Enter an option");
    let r = run(&mut line, &mut d, &[Input::Enter]);
    assert_eq!(r.ended, Some(Ending::Finished));
}

/// Edit vertex: Straighten to a vertex marked with Next, Break at one
/// vertex into two polylines, a Tangent kept for a fit.
#[test]
fn edit_vertex_straightens_breaks_and_sets_a_tangent() {
    let mut d = Drafting::new();
    let h = add(
        &mut d,
        open_polyline(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]),
    );
    let mut line = CommandLine::new(Registry::standard());
    let r = run(
        &mut line,
        &mut d,
        &[text("pe"), pick(h, [5.0, 0.0]), text("e"), text("s")],
    );
    assert_eq!(mark(&r), Some([0.0, 0.0]));
    let r = run(&mut line, &mut d, &[Input::Enter, Input::Enter]);
    assert_eq!(
        mark(&r),
        Some([10.0, 10.0]),
        "the vertex Straighten goes to"
    );
    let r = run(&mut line, &mut d, &[text("g")]);
    assert_eq!(prompt(&r), "Enter a vertex editing option");
    assert!(same_points(
        &points(&poly(&d, h)),
        &[[0.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
    ));
    // A tangent at the current vertex (the first), then Break at the
    // second vertex.
    run(&mut line, &mut d, &[text("t"), text("90")]);
    let t = crate::pedit::tangent(&poly(&d, h), 0).expect("a tangent");
    assert!((t - FRAC_PI_2).abs() < 1e-12, "{t}");
    run(&mut line, &mut d, &[text("n"), text("b"), text("g")]);
    assert!(same_points(
        &points(&poly(&d, h)),
        &[[0.0, 0.0], [10.0, 10.0]]
    ));
    let polylines: Vec<Polyline> = d
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Polyline(p) => Some(p.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(polylines.len(), 2);
    assert!(same_points(
        &points(&polylines[1]),
        &[[10.0, 10.0], [0.0, 10.0]]
    ));
    run(&mut line, &mut d, &[text("x"), Input::Enter]);
}

/// Fit, Spline and Decurve keep and give back the frame; Undo takes the
/// last edit back.
#[test]
fn fit_spline_decurve_and_undo() {
    let mut d = Drafting::new();
    let frame = [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0]];
    let h = add(&mut d, open_polyline(&frame));
    let mut line = CommandLine::new(Registry::standard());
    run(
        &mut line,
        &mut d,
        &[text("pe"), pick(h, [0.0, 0.0]), text("f")],
    );
    let p = poly(&d, h);
    assert_eq!(crate::pedit::fit_of(&p), Some(PolylineFit::Curve));
    assert!(same_points(
        &crate::pedit::frame(&p)
            .iter()
            .map(|v| v.at)
            .collect::<Vec<_>>(),
        &frame
    ));
    // Two arcs to a frame segment, through the frame's vertices.
    assert_eq!(p.vertices.len(), 5);
    assert!(near(p.vertices[2].at, [10.0, 10.0]));
    assert!(p.vertices.iter().take(4).all(|v| v.bulge != 0.0));

    run(&mut line, &mut d, &[text("s")]);
    let p = poly(&d, h);
    assert_eq!(crate::pedit::fit_of(&p), Some(PolylineFit::Cubic));
    // 8 points to a frame segment, from the first frame vertex to the
    // last.
    assert_eq!(p.vertices.len(), 17);
    assert!(near(p.vertices[0].at, [0.0, 0.0]) && near(p.vertices[16].at, [20.0, 0.0]));

    run(&mut line, &mut d, &[text("d")]);
    let p = poly(&d, h);
    assert!(same_points(&points(&p), &frame));
    assert!(p.curve.is_none() && p.vertices.iter().all(|v| v.bulge == 0.0));

    let r = run(&mut line, &mut d, &[text("u")]);
    assert_eq!(prompt(&r), "Enter an option");
    let p = poly(&d, h);
    assert_eq!(crate::pedit::fit_of(&p), Some(PolylineFit::Cubic));
    assert_eq!(p.vertices.len(), 17);
    run(&mut line, &mut d, &[Input::Enter]);
}

/// Ltype gen and Reverse.
#[test]
fn ltype_gen_and_reverse() {
    let mut d = Drafting::new();
    let h = add(
        &mut d,
        EntityKind::Polyline(Polyline::new(
            vec![
                Vertex {
                    bulge: 0.5,
                    ..Vertex::at([0.0, 0.0])
                },
                Vertex::at([10.0, 0.0]),
            ],
            false,
        )),
    );
    let mut line = CommandLine::new(Registry::standard());
    let r = run(
        &mut line,
        &mut d,
        &[text("pe"), pick(h, [0.0, 0.0]), text("l")],
    );
    assert_eq!(prompt(&r), "Line type pattern over the vertices");
    run(&mut line, &mut d, &[text("on")]);
    assert!(poly(&d, h).linetype_gen);
    run(&mut line, &mut d, &[text("r"), Input::Enter]);
    let p = poly(&d, h);
    assert!(same_points(&points(&p), &[[10.0, 0.0], [0.0, 0.0]]));
    assert_eq!(p.vertices[0].bulge, -0.5);
}

/// The polyline grips: a segment's middle grip Add Vertex and Convert to
/// Arc / Line, a vertex grip Remove Vertex, offered as the hot grip's
/// options.
#[test]
fn polyline_grips_add_and_remove_vertices() {
    let mut d = Drafting::new();
    let h = add(
        &mut d,
        open_polyline(&[[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]]),
    );
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.selection_mut().set([h]);
    let r = run(&mut line, &mut d, &[text("grip_edit"), point([5.0, 0.0])]);
    let ids = option_ids(&r);
    assert!(
        ids.contains(&"add_vertex".to_string()) && ids.contains(&"convert_arc".to_string()),
        "{ids:?}"
    );
    let r = run(&mut line, &mut d, &[option("add_vertex")]);
    assert_eq!(prompt(&r), "Point of the new vertex");
    let r = run(&mut line, &mut d, &[point([5.0, 3.0])]);
    assert_eq!(r.ended, Some(Ending::Finished), "{r:?}");
    assert!(r.before.is_some());
    assert!(same_points(
        &points(&poly(&d, h)),
        &[[0.0, 0.0], [5.0, 3.0], [10.0, 0.0], [20.0, 0.0]]
    ));

    // The new vertex's grip removes it.
    let r = run(&mut line, &mut d, &[text("grip_edit"), point([5.0, 3.0])]);
    let ids = option_ids(&r);
    assert!(ids.contains(&"remove_vertex".to_string()), "{ids:?}");
    run(&mut line, &mut d, &[option("remove_vertex")]);
    assert!(same_points(
        &points(&poly(&d, h)),
        &[[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]]
    ));

    // The second segment an arc through 15,5, then a line again.
    run(
        &mut line,
        &mut d,
        &[
            text("grip_edit"),
            point([15.0, 0.0]),
            option("convert_arc"),
            point([15.0, 5.0]),
        ],
    );
    let p = poly(&d, h);
    let middle = crate::pedit::segment_middle(&p, 1).unwrap();
    assert!(dist(middle, [15.0, 5.0]) < 1e-9, "{middle:?}");
    assert!((p.vertices[1].bulge.abs() - 1.0).abs() < 1e-9);
    let r = run(&mut line, &mut d, &[text("grip_edit"), point(middle)]);
    assert!(option_ids(&r).contains(&"convert_line".to_string()));
    run(&mut line, &mut d, &[option("convert_line")]);
    assert_eq!(poly(&d, h).vertices[1].bulge, 0.0);

    // A vertex of an open polyline's end grip runs it on.
    run(
        &mut line,
        &mut d,
        &[
            text("grip_edit"),
            point([20.0, 0.0]),
            option("add_vertex"),
            point([30.0, 0.0]),
        ],
    );
    assert!(same_points(
        &points(&poly(&d, h)),
        &[[0.0, 0.0], [10.0, 0.0], [20.0, 0.0], [30.0, 0.0]]
    ));
    // A polyline keeps two vertices.
    let mut two = Drafting::new();
    let t = add(&mut two, open_polyline(&[[0.0, 0.0], [10.0, 0.0]]));
    let mut line = CommandLine::new(Registry::standard());
    line.selection_mut().set([t]);
    line.input(&mut two, &model, text("grip_edit"));
    line.input(&mut two, &model, point([0.0, 0.0]));
    let r = line.input(&mut two, &model, option("remove_vertex"));
    assert!(
        r.message
            .as_deref()
            .is_some_and(|m| m.contains("two vertices")),
        "{r:?}"
    );
}
