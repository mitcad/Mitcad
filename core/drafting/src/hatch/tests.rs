// SPDX-License-Identifier: MIT
//! Tests of hatching (mitcad#4746): pattern files and the library, a
//! picked point's boundary with its islands, selected objects' loops, an
//! associative hatch after a stretch and after an erase, and after Move and
//! a grip's stretch of its boundary (the transforms' hook), the Hatch and
//! Gradient commands through the command line, the DXF reader's hatches
//! (and the 2D DXF corpus's, `MITCAD_DXF2D_CORPUS`) and the renderer's
//! gradients.

use std::collections::HashSet;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::path::PathBuf;

use mitcad_geom2d::geometry::{P2, polygon_area};

use super::boundary::{Islands, LOOP_EXTERNAL, NOT_CLOSED, NOTHING_CLOSED, loops_at, loops_of};
use super::follow::{apply, follow, link_sources};
use super::library;
use super::pat::parse;
use crate::command::{CommandLine, Ending, Input, Registry, Response};
use crate::entity::{
    Boundary, Circle, Color, Common, EntityKind, Hatch, HatchEdge, HatchLoop, Line, Polyline,
    Vertex,
};
use crate::handle::Handle;
use crate::outline::{chain_runs, loop_curves};
use crate::query::Spatial;
use crate::rect::Rect;
use crate::render::{ViewSpec, render_view};
use crate::space::{Drafting, SpaceId};

const MODEL: SpaceId = SpaceId::Model;

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn line(d: &mut Drafting, start: P2, end: P2) -> Handle {
    let layer = d.tables.current_layer;
    d.add(
        &MODEL,
        Common::on(layer),
        EntityKind::Line(Line { start, end }),
    )
    .unwrap()
}

fn circle(d: &mut Drafting, center: P2, radius: f64) -> Handle {
    let layer = d.tables.current_layer;
    d.add(
        &MODEL,
        Common::on(layer),
        EntityKind::Circle(Circle { center, radius }),
    )
    .unwrap()
}

/// A rectangle of four lines: bottom, right, top, left, counter-clockwise.
fn rectangle(d: &mut Drafting, min: P2, max: P2) -> [Handle; 4] {
    [
        line(d, min, [max[0], min[1]]),
        line(d, [max[0], min[1]], max),
        line(d, max, [min[0], max[1]]),
        line(d, [min[0], max[1]], min),
    ]
}

fn solid(loops: Vec<HatchLoop>) -> Hatch {
    Hatch {
        pattern: library::SOLID.to_string(),
        solid: true,
        associative: true,
        style: 0,
        pattern_type: 1,
        angle: 0.0,
        scale: 1.0,
        double: false,
        loops,
        pattern_lines: Vec::new(),
        seeds: Vec::new(),
        gradient: None,
    }
}

/// An associative solid hatch of these loops, linked to its sources.
fn add_hatch(d: &mut Drafting, loops: Vec<HatchLoop>) -> Handle {
    let layer = d.tables.current_layer;
    let h = d
        .add(&MODEL, Common::on(layer), EntityKind::Hatch(solid(loops)))
        .unwrap();
    link_sources(d, &MODEL, h);
    h
}

fn inside(d: &Drafting, h: Handle, p: P2) -> bool {
    d.model.get(h).unwrap().distance(p) == 0.0
}

/// The area a loop closes.
fn loop_area(l: &HatchLoop) -> f64 {
    let ring = chain_runs(
        loop_curves(&l.boundary)
            .iter()
            .map(|c| {
                let (t0, t1) = c.domain();
                c.sample(t0, t1)
            })
            .collect(),
    );
    polygon_area(&ring).abs()
}

fn hatches(d: &Drafting) -> Vec<Hatch> {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Hatch(h) => Some(h.clone()),
            _ => None,
        })
        .collect()
}

fn sorted(mut handles: Vec<Handle>) -> Vec<Handle> {
    handles.sort();
    handles
}

// --- Patterns ------------------------------------------------------------------------

#[test]
fn a_pattern_file_reads_and_says_what_it_cannot() {
    let file = parse(
        "; a comment\n\
         *STRIPES, Two families\n\
         0, 0,0, 0,2\n\
         90, 1,0, 1,4, 2,-1,0,-1 ; dashes\n\
         0, 0,0\n\
         *EMPTY\n\
         *FLAT, lines on each other\n\
         45, 0,0, 1,0\n",
    );
    assert_eq!(file.patterns.len(), 1);
    let stripes = &file.patterns[0];
    assert_eq!(stripes.name, "STRIPES");
    assert_eq!(stripes.description, "Two families");
    assert_eq!(stripes.lines.len(), 2);
    assert_eq!(stripes.lines[1].dashes, vec![2.0, -1.0, 0.0, -1.0]);
    assert_eq!(file.problems.len(), 4, "{:?}", file.problems);
    assert!(file.problems[0].starts_with("Line 5 "));
    // Turned a quarter and scaled by 2: the next line's offset is in the
    // drawing's directions.
    let lines = stripes.pattern_lines(FRAC_PI_2, 2.0);
    assert!(near(lines[0].angle, FRAC_PI_2, 1e-12));
    assert!(near(lines[0].offset[0], -4.0, 1e-12) && near(lines[0].offset[1], 0.0, 1e-12));
    assert!(near(lines[1].base[0], 0.0, 1e-12) && near(lines[1].base[1], 2.0, 1e-12));
    assert_eq!(lines[1].dashes, vec![4.0, -2.0, 0.0, -2.0]);
}

#[test]
fn the_library_has_the_standard_names_and_the_users_own() {
    let names = library::names();
    for name in [
        "SOLID",
        "_USER",
        "ANSI31",
        "ANSI38",
        "ISO02W100",
        "ISO15W100",
        "BRICK",
    ] {
        assert!(names.iter().any(|n| n == name), "{name}");
    }
    // ANSI31: one family at 45°, 1/8 inch apart, in millimetres; an inch
    // drawing's in inches.
    let lines = library::pattern_lines("ansi31", 0.0, 1.0, 1.0).unwrap();
    assert_eq!(lines.len(), 1);
    assert!(near(lines[0].angle, FRAC_PI_4, 1e-12));
    let spacing = lines[0].offset[0].hypot(lines[0].offset[1]);
    assert!(near(spacing, 3.175, 1e-9));
    let inch = library::pattern_lines("ANSI31", 0.0, 1.0, 25.4).unwrap();
    assert!(near(
        inch[0].offset[0].hypot(inch[0].offset[1]),
        0.125,
        1e-9
    ));
    assert!(library::pattern_lines("NO_SUCH_PATTERN", 0.0, 1.0, 1.0).is_none());
    // A user-defined pattern: crossed lines 5 apart.
    let user = library::user_lines(0.0, 5.0, true);
    assert_eq!(user.len(), 2);
    assert!(near(user[1].offset[0], -5.0, 1e-12));
    // The user's own file: its pattern found, a name of its own added.
    let problems =
        library::set_user_patterns("*MITCAD_TEST_4746, a test pattern\n0, 0,0, 0,7\nnot a line\n");
    assert_eq!(problems.len(), 1);
    let (def, custom) = library::find("mitcad_test_4746").unwrap();
    assert!(custom);
    assert_eq!(def.lines[0].delta, [0.0, 7.0]);
    assert!(library::names().iter().any(|n| n == "MITCAD_TEST_4746"));
}

// --- Boundaries ------------------------------------------------------------------

#[test]
fn a_picked_point_finds_its_boundary_and_its_islands() {
    let mut d = Drafting::new();
    let rect = rectangle(&mut d, [0.0, 0.0], [100.0, 60.0]);
    let outer_island = circle(&mut d, [50.0, 30.0], 10.0);
    let inner_island = circle(&mut d, [50.0, 30.0], 5.0);
    let loops = loops_at(&d, &MODEL, [10.0, 10.0], Islands::Normal).unwrap();
    assert_eq!(loops.len(), 3);
    assert_eq!(loops[0].flags & LOOP_EXTERNAL, LOOP_EXTERNAL);
    assert_eq!(sorted(loops[0].sources.clone()), sorted(rect.to_vec()));
    assert!(near(loop_area(&loops[0]), 6000.0, 1e-6));
    assert!(loops[1..].iter().any(|l| l.sources == vec![outer_island]));
    assert!(loops[1..].iter().any(|l| l.sources == vec![inner_island]));
    // The hatch fills the area and the inner island, not the ring between.
    let h = add_hatch(&mut d, loops);
    assert!(inside(&d, h, [10.0, 10.0]));
    assert!(!inside(&d, h, [50.0, 37.0]));
    assert!(inside(&d, h, [50.0, 30.0]));
    // The outermost islands only, and none.
    let outer = loops_at(&d, &MODEL, [10.0, 10.0], Islands::Outer).unwrap();
    assert_eq!(outer.len(), 2);
    assert_eq!(outer[1].sources, vec![outer_island]);
    let whole = loops_at(&d, &MODEL, [10.0, 10.0], Islands::Ignore).unwrap();
    assert_eq!(whole.len(), 1);
    // Between the circles: the outer one, the inner one its island.
    let ring = loops_at(&d, &MODEL, [50.0, 37.0], Islands::Normal).unwrap();
    assert_eq!(ring.len(), 2);
    assert_eq!(ring[0].sources, vec![outer_island]);
    assert_eq!(ring[1].sources, vec![inner_island]);
    // Inside the inner one: it alone.
    let disc = loops_at(&d, &MODEL, [50.0, 30.0], Islands::Normal).unwrap();
    assert_eq!(disc.len(), 1);
    assert!(near(loop_area(&disc[0]), 25.0 * PI, 0.01 * 25.0 * PI));
    // Outside everything: refused in words.
    assert_eq!(
        loops_at(&d, &MODEL, [200.0, 200.0], Islands::Normal).unwrap_err(),
        NOT_CLOSED
    );
}

#[test]
fn curves_crossing_split_the_area_into_faces() {
    let mut d = Drafting::new();
    rectangle(&mut d, [0.0, 0.0], [100.0, 60.0]);
    // A line across the rectangle and past it: its loose ends are left out.
    let across = line(&mut d, [40.0, -10.0], [40.0, 70.0]);
    let left = loops_at(&d, &MODEL, [20.0, 30.0], Islands::Normal).unwrap();
    assert_eq!(left.len(), 1);
    assert!(near(loop_area(&left[0]), 2400.0, 1e-6));
    assert!(left[0].sources.contains(&across));
    let right = loops_at(&d, &MODEL, [70.0, 30.0], Islands::Normal).unwrap();
    assert!(near(loop_area(&right[0]), 3600.0, 1e-6));
    // A circle cut by a line: each half by its arc and line.
    let mut d = Drafting::new();
    circle(&mut d, [0.0, 0.0], 10.0);
    line(&mut d, [-20.0, 0.0], [20.0, 0.0]);
    for at in [[0.0, 5.0], [0.0, -5.0]] {
        let half = loops_at(&d, &MODEL, at, Islands::Normal).unwrap();
        assert_eq!(half.len(), 1);
        let Boundary::Edges { edges } = &half[0].boundary else {
            panic!("edges");
        };
        assert_eq!(edges.len(), 2);
        assert!(edges.iter().any(|e| matches!(e, HatchEdge::Arc { .. })));
        assert!(near(loop_area(&half[0]), 50.0 * PI, 0.01 * 50.0 * PI));
        let h = add_hatch(&mut d, half);
        assert!(inside(&d, h, at));
        assert!(!inside(&d, h, [0.0, -at[1]]));
    }
}

#[test]
fn a_far_point_s_search_grows_until_its_area_is_found() {
    // A big area with many small ones beside it: the search starts small
    // around the point and grows.
    let mut d = Drafting::new();
    rectangle(&mut d, [0.0, 0.0], [10_000.0, 10_000.0]);
    for i in 0..50 {
        let x = 20_000.0 + 30.0 * f64::from(i);
        rectangle(&mut d, [x, 0.0], [x + 10.0, 10.0]);
    }
    let loops = loops_at(&d, &MODEL, [5000.0, 5000.0], Islands::Normal).unwrap();
    assert_eq!(loops.len(), 1);
    assert!(near(loop_area(&loops[0]), 1e8, 1e-3));
}

#[test]
fn selected_objects_give_their_loops() {
    let mut d = Drafting::new();
    let rect = rectangle(&mut d, [0.0, 0.0], [100.0, 60.0]);
    let island = circle(&mut d, [50.0, 30.0], 10.0);
    let mut selected = rect.to_vec();
    selected.push(island);
    let loops = loops_of(&d, &MODEL, &selected, Islands::Normal).unwrap();
    assert_eq!(loops.len(), 2);
    let outer = loops.iter().find(|l| l.flags & LOOP_EXTERNAL != 0).unwrap();
    assert!(near(loop_area(outer), 6000.0, 1e-6));
    let ignored = loops_of(&d, &MODEL, &selected, Islands::Ignore).unwrap();
    assert_eq!(ignored.len(), 1);
    let open = line(&mut d, [200.0, 0.0], [300.0, 0.0]);
    assert_eq!(
        loops_of(&d, &MODEL, &[open], Islands::Normal).unwrap_err(),
        NOTHING_CLOSED
    );
}

// --- Associativity ---------------------------------------------------------------

#[test]
fn an_associative_hatch_follows_its_stretched_boundary() {
    let mut d = Drafting::new();
    let [bottom, right, top, left] = rectangle(&mut d, [0.0, 0.0], [100.0, 60.0]);
    let loops = loops_at(&d, &MODEL, [10.0, 10.0], Islands::Normal).unwrap();
    let h = add_hatch(&mut d, loops);
    for source in [bottom, right, top, left] {
        let reactors = &d.model.get(source).unwrap().common.attached.reactors;
        assert_eq!(reactors, &vec![h]);
    }
    // A stretch of the right side to x = 150: its line moves, the ends of
    // the bottom and top lines with it.
    let before = d.clone();
    d.model.modify(right, |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            l.start[0] = 150.0;
            l.end[0] = 150.0;
        }
    });
    d.model.modify(bottom, |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            l.end[0] = 150.0;
        }
    });
    d.model.modify(top, |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            l.start[0] = 150.0;
        }
    });
    let updates = follow(&before, &d);
    assert_eq!(updates.len(), 1);
    apply(&mut d, updates);
    assert!(inside(&d, h, [140.0, 30.0]));
    let hatch = &hatches(&d)[0];
    assert!(hatch.associative);
    assert!(near(loop_area(&hatch.loops[0]), 9000.0, 1e-6));
    assert_eq!(
        sorted(hatch.loops[0].sources.clone()),
        sorted(vec![bottom, right, top, left])
    );
    // No edit: nothing follows.
    assert!(follow(&d, &d.clone()).is_empty());
    // A source erased: the hatch keeps its loops and is no longer
    // associative.
    let before = d.clone();
    assert!(d.model.remove(left).is_some());
    let updates = follow(&before, &d);
    assert_eq!(updates.len(), 1);
    apply(&mut d, updates);
    let hatch = &hatches(&d)[0];
    assert!(!hatch.associative);
    assert!(near(loop_area(&hatch.loops[0]), 9000.0, 1e-6));
}

#[test]
fn an_island_follows_its_circle() {
    let mut d = Drafting::new();
    rectangle(&mut d, [0.0, 0.0], [100.0, 60.0]);
    let island = circle(&mut d, [50.0, 30.0], 10.0);
    let loops = loops_at(&d, &MODEL, [10.0, 10.0], Islands::Normal).unwrap();
    let h = add_hatch(&mut d, loops);
    assert!(!inside(&d, h, [50.0, 30.0]));
    let before = d.clone();
    d.model.modify(island, |e| {
        if let EntityKind::Circle(c) = &mut e.kind {
            c.center = [20.0, 30.0];
        }
    });
    let updates = follow(&before, &d);
    apply(&mut d, updates);
    assert!(inside(&d, h, [50.0, 30.0]));
    assert!(!inside(&d, h, [20.0, 30.0]));
}

/// Move (the modify commands' transform) makes an associative hatch
/// follow its boundary circle; moved together with it, the hatch is moved
/// once, by the transform.
#[test]
fn an_associative_hatch_follows_its_circle_moved_by_move() {
    let mut d = Drafting::new();
    let c = circle(&mut d, [0.0, 0.0], 10.0);
    let loops = loops_of(&d, &MODEL, &[c], Islands::Normal).unwrap();
    let h = add_hatch(&mut d, loops);
    assert!(inside(&d, h, [0.0, 0.0]));
    let mut line = CommandLine::new(Registry::standard());
    give(&mut line, &mut d, typed("move"));
    give(&mut line, &mut d, Input::Selection { handles: vec![c] });
    give(&mut line, &mut d, typed("0,0"));
    let r = give(&mut line, &mut d, typed("50,0"));
    assert_eq!(r.ended, Some(Ending::Finished), "{:?}", r.message);
    assert!(inside(&d, h, [50.0, 0.0]));
    assert!(!inside(&d, h, [0.0, 0.0]));
    assert!(hatches(&d)[0].associative);

    // The circle and its hatch moved together.
    give(&mut line, &mut d, typed("move"));
    give(
        &mut line,
        &mut d,
        Input::Selection {
            handles: vec![c, h],
        },
    );
    give(&mut line, &mut d, typed("0,0"));
    let r = give(&mut line, &mut d, typed("0,50"));
    assert_eq!(r.ended, Some(Ending::Finished), "{:?}", r.message);
    assert!(inside(&d, h, [50.0, 50.0]));
    assert!(!inside(&d, h, [50.0, 0.0]));
    let hatch = &hatches(&d)[0];
    assert!(hatch.associative);
    assert!(near(loop_area(&hatch.loops[0]), PI * 100.0, 3.0));
}

/// A grip of the boundary polyline dragged: the hatch follows it.
#[test]
fn an_associative_hatch_follows_its_polyline_under_a_grip_stretch() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let p = d
        .add(
            &MODEL,
            Common::on(layer),
            EntityKind::Polyline(Polyline {
                vertices: vec![
                    Vertex::at([0.0, 0.0]),
                    Vertex::at([100.0, 0.0]),
                    Vertex::at([100.0, 60.0]),
                    Vertex::at([0.0, 60.0]),
                ],
                closed: true,
                width: 0.0,
                linetype_gen: false,
                curve: None,
            }),
        )
        .unwrap();
    let loops = loops_of(&d, &MODEL, &[p], Islands::Normal).unwrap();
    let h = add_hatch(&mut d, loops);
    assert!(!inside(&d, h, [140.0, 55.0]));
    let mut line = CommandLine::new(Registry::standard());
    line.selection_mut().set([p]);
    give(&mut line, &mut d, typed("grip_edit"));
    give(&mut line, &mut d, Input::Point { at: [100.0, 60.0] });
    let r = give(&mut line, &mut d, Input::Point { at: [150.0, 60.0] });
    assert_eq!(r.ended, Some(Ending::Finished), "{:?}", r.message);
    // The corner dragged to 150,60: the hatch reaches it.
    assert!(inside(&d, h, [140.0, 55.0]));
    let hatch = &hatches(&d)[0];
    assert!(hatch.associative);
    assert!(hatch.loops[0].sources.contains(&p));
    assert!(near(loop_area(&hatch.loops[0]), 7500.0, 1e-6));
}

// --- The commands ----------------------------------------------------------------

fn typed(text: &str) -> Input {
    Input::Text {
        text: text.to_string(),
        cursor: None,
    }
}

fn give(line: &mut CommandLine, d: &mut Drafting, input: Input) -> Response {
    line.input(d, &MODEL, input)
}

#[test]
fn hatch_hatches_by_a_picked_point() {
    let mut d = Drafting::new();
    rectangle(&mut d, [0.0, 0.0], [100.0, 60.0]);
    circle(&mut d, [50.0, 30.0], 10.0);
    let mut line = CommandLine::new(Registry::standard());
    let r = give(&mut line, &mut d, typed("h"));
    assert_eq!(r.command.as_deref(), Some("hatch"));
    assert_eq!(r.prompt.unwrap().prompt, "Pick an internal point");
    let r = give(&mut line, &mut d, Input::Point { at: [200.0, 200.0] });
    assert_eq!(r.message.as_deref(), Some(NOT_CLOSED));
    let r = give(&mut line, &mut d, Input::Point { at: [10.0, 10.0] });
    assert!(r.message.is_none(), "{:?}", r.message);
    let r = give(&mut line, &mut d, Input::Point { at: [12.0, 10.0] });
    assert!(r.message.is_some(), "a point already hatched");
    let r = give(&mut line, &mut d, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    let all = hatches(&d);
    assert_eq!(all.len(), 1);
    let h = &all[0];
    assert_eq!(h.pattern, "ANSI31");
    assert!(h.associative && !h.solid);
    assert_eq!(h.loops.len(), 2);
    assert_eq!(h.pattern_lines.len(), 1);
    assert_eq!(h.seeds, vec![[10.0, 10.0]]);
    // Behind the lines it fills between.
    assert!(matches!(
        d.model.iter().next().unwrap().kind,
        EntityKind::Hatch(_)
    ));
}

#[test]
fn hatch_takes_its_options_and_gradient_fills() {
    let mut d = Drafting::new();
    rectangle(&mut d, [0.0, 0.0], [100.0, 60.0]);
    let island = circle(&mut d, [50.0, 30.0], 10.0);
    let mut line = CommandLine::new(Registry::standard());
    // A gradient inside the circle.
    give(&mut line, &mut d, typed("gd"));
    give(&mut line, &mut d, Input::Point { at: [50.0, 30.0] });
    give(&mut line, &mut d, Input::Enter);
    let gradient = hatches(&d)
        .into_iter()
        .find(|h| h.gradient.is_some())
        .unwrap();
    assert!(gradient.solid);
    assert_eq!(gradient.gradient.unwrap().name, "LINEAR");
    // A solid fill of the selected circle.
    give(&mut line, &mut d, typed("hatch"));
    give(&mut line, &mut d, typed("pattern"));
    let r = give(&mut line, &mut d, typed("NOPE"));
    assert!(r.message.unwrap().contains("NOPE"));
    give(&mut line, &mut d, typed("solid"));
    let r = give(&mut line, &mut d, typed("sel"));
    assert_eq!(r.prompt.unwrap().prompt, "Select objects");
    let r = give(
        &mut line,
        &mut d,
        Input::Selection {
            handles: vec![island],
        },
    );
    assert!(r.message.is_none(), "{:?}", r.message);
    give(&mut line, &mut d, Input::Enter);
    let solid = hatches(&d)
        .into_iter()
        .find(|h| h.solid && h.gradient.is_none())
        .unwrap();
    assert_eq!(solid.loops.len(), 1);
    // A user-defined pattern: crossed lines 5 apart, at 30°, ignoring the
    // island.
    give(&mut line, &mut d, typed("hatch"));
    give(&mut line, &mut d, typed("pattern"));
    give(&mut line, &mut d, typed("u"));
    give(&mut line, &mut d, typed("5"));
    give(&mut line, &mut d, typed("yes"));
    give(&mut line, &mut d, typed("angle"));
    give(&mut line, &mut d, typed("30"));
    give(&mut line, &mut d, typed("islands"));
    give(&mut line, &mut d, typed("ignore"));
    let r = give(&mut line, &mut d, Input::Point { at: [10.0, 10.0] });
    assert!(r.message.is_none(), "{:?}", r.message);
    give(&mut line, &mut d, Input::Enter);
    let user = hatches(&d)
        .into_iter()
        .find(|h| h.pattern == library::USER)
        .unwrap();
    assert_eq!(user.pattern_type, 0);
    assert!(user.double);
    assert_eq!(user.style, 2);
    assert_eq!(user.loops.len(), 1);
    assert_eq!(user.pattern_lines.len(), 2);
    assert!(near(user.angle, PI / 6.0, 1e-9));
    let off = user.pattern_lines[0].offset;
    assert!(near(off[0].hypot(off[1]), 5.0, 1e-9));
}

// --- DXF -------------------------------------------------------------------------

/// A DXF file from `code|value|…` (newlines between groups ignored).
fn dxf(text: &str) -> Vec<u8> {
    let flat: String = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("|");
    let parts: Vec<&str> = flat.split('|').collect();
    assert!(parts.len().is_multiple_of(2), "groups come in pairs");
    let (pairs, _) = parts.as_chunks::<2>();
    let mut out = String::new();
    for [code, value] in pairs {
        out.push_str(code);
        out.push('\n');
        out.push_str(value);
        out.push('\n');
    }
    out.into_bytes()
}

#[test]
fn the_dxf_reader_reads_hatches() {
    let text = "0|SECTION|2|ENTITIES
        0|HATCH|5|30|8|0|100|AcDbEntity|100|AcDbHatch|10|0|20|0|30|0
        210|0|220|0|230|1|2|ANSI31|70|0|71|1|91|2
        92|7|72|1|73|1|93|4|10|0|20|0|10|10|20|0|42|0.5|10|10|20|10|10|0|20|10|97|1|330|2A
        92|1|93|2|72|1|10|2|20|2|11|4|21|2|72|2|10|3|20|2|40|1|50|0|51|180|73|0|97|0
        75|1|76|1|52|0|41|2|77|0|78|1|53|45|43|0|44|0|45|-2.245064|46|2.245064|79|2|49|1|49|-0.5
        47|0.1|98|1|10|5|20|5
        450|1|451|0|452|0|453|2|463|0|63|5|421|255|463|1|63|2|460|0.5|461|0|462|0|470|CYLINDER
        0|HATCH|8|0|2|ANSI37|70|0|71|0|91|0|75|0|76|1|52|0|41|1|98|0
        0|HATCH|8|0|2|SOLID|70|1
        0|ENDSEC|0|EOF";
    let read = crate::dxf::read(&dxf(text)).unwrap();
    assert_eq!(read.read.get("HATCH"), Some(&3), "{:?}", read.defects);
    assert!(read.not_read.is_empty() && read.defects.is_empty());
    let all = hatches(&read.drafting);
    let h = &all[0];
    assert_eq!(h.pattern, "ANSI31");
    assert!(h.associative && !h.solid);
    assert_eq!(h.style, 1);
    assert_eq!(h.scale, 2.0);
    assert_eq!(h.loops.len(), 2);
    let Boundary::Polyline { vertices, closed } = &h.loops[0].boundary else {
        panic!("a polyline loop");
    };
    assert!(*closed);
    assert_eq!(vertices.len(), 4);
    assert_eq!(vertices[1].bulge, 0.5);
    assert_eq!(h.loops[0].sources, vec![Handle(0x2A)]);
    let Boundary::Edges { edges } = &h.loops[1].boundary else {
        panic!("an edge loop");
    };
    // The clockwise arc from (4, 2) under its center to (2, 2): its own
    // angles.
    match &edges[1] {
        HatchEdge::Arc {
            start_angle,
            end_angle,
            ccw,
            ..
        } => {
            assert!(!ccw);
            assert!(near(*start_angle, TAU, 1e-12) && near(*end_angle, PI, 1e-12));
        }
        other => panic!("{other:?}"),
    }
    // The half disc under the line, and nothing above it.
    assert!(near(loop_area(&h.loops[1]), FRAC_PI_2, 0.02));
    assert_eq!(h.pattern_lines.len(), 1);
    assert!(near(h.pattern_lines[0].angle, FRAC_PI_4, 1e-12));
    assert_eq!(h.pattern_lines[0].dashes, vec![1.0, -0.5]);
    assert_eq!(h.seeds, vec![[5.0, 5.0]]);
    let g = h.gradient.as_ref().unwrap();
    assert_eq!(g.name, "CYLINDER");
    assert_eq!(g.angle, 0.5);
    assert_eq!(g.colors, vec![Color::Rgb([0, 0, 255]), Color::Index(2)]);
    // A predefined pattern without its lines takes the library's.
    assert_eq!(all[1].pattern_lines.len(), 2);
    // A solid fill without loops.
    assert!(all[2].solid && all[2].loops.is_empty());
}

/// A spline edge without fit points may still give their count (97, the
/// same group as the count of the loop's boundary objects): it is read
/// past before another edge, before the end tangents and after the last
/// edge, and every loop keeps its edges and its boundary objects
/// (mitcad#6546).
#[test]
fn a_spline_edge_s_count_of_no_fit_points_is_read_past() {
    const LINE: &str = "72|1|10|0|20|0|11|10|21|0";
    const SPLINE: &str = "72|4|94|3|73|0|74|0|95|8|96|4
        40|0|40|0|40|0|40|0|40|1|40|1|40|1|40|1
        10|10|20|0|10|7.5|20|5|10|2.5|20|5|10|0|20|0";
    let text = format!(
        "0|SECTION|2|ENTITIES
        0|HATCH|5|30|8|0|100|AcDbEntity|100|AcDbHatch|10|0|20|0|30|0
        210|0|220|0|230|1|2|SOLID|70|1|71|1|91|4
        92|1|93|2|{SPLINE}|97|0|{LINE}|97|1|330|2A
        92|1|93|2|{SPLINE}|97|0|12|-2.5|22|5|13|-2.5|23|-5|{LINE}|97|1|330|2B
        92|1|93|2|{LINE}|{SPLINE}|97|0|97|2|330|2A|330|2B
        92|1|93|2|{LINE}|{SPLINE}|97|0
        75|1|76|1|98|1|10|5|20|2
        0|ENDSEC|0|EOF"
    );
    let read = crate::dxf::read(&dxf(&text)).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    assert_eq!(read.read.get("HATCH"), Some(&1), "{:?}", read.not_read);
    let line = HatchEdge::Line {
        start: [0.0, 0.0],
        end: [10.0, 0.0],
    };
    let spline = HatchEdge::Spline {
        degree: 3,
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        control: vec![[10.0, 0.0], [7.5, 5.0], [2.5, 5.0], [0.0, 0.0]],
        weights: Vec::new(),
    };
    let first = [spline.clone(), line.clone()];
    let last = [line, spline];
    let (a, b) = (Handle(0x2A), Handle(0x2B));
    let want = [
        (&first, vec![a]),
        (&first, vec![b]),
        (&last, vec![a, b]),
        (&last, Vec::new()),
    ];
    let h = &hatches(&read.drafting)[0];
    assert_eq!(h.loops.len(), want.len());
    for (k, (l, (edges, sources))) in h.loops.iter().zip(want).enumerate() {
        let Boundary::Edges { edges: got } = &l.boundary else {
            panic!("loop {k}: an edge loop");
        };
        assert_eq!(got.as_slice(), edges.as_slice(), "loop {k}");
        assert_eq!(l.sources, sources, "loop {k}");
    }
    // What follows the loops is read too.
    assert_eq!(h.style, 1);
    assert_eq!(h.seeds, vec![[5.0, 2.0]]);
}

/// A hatch the boundary search made reads back from the groups DXF
/// writes for it (a clockwise arc's angles turned), the same: an island
/// of a circle cut by a chord runs clockwise around the circle's arcs.
#[test]
fn a_made_hatch_s_edges_read_back_from_their_dxf_groups() {
    let mut d = Drafting::new();
    rectangle(&mut d, [-30.0, -30.0], [30.0, 30.0]);
    circle(&mut d, [0.0, 0.0], 10.0);
    line(&mut d, [-10.0, 0.0], [10.0, 0.0]);
    let loops = loops_at(&d, &MODEL, [-25.0, -25.0], Islands::Normal).unwrap();
    assert_eq!(loops.len(), 2);
    let island = &loops[1];
    let Boundary::Edges { edges } = &island.boundary else {
        panic!("edges");
    };
    assert!(
        edges
            .iter()
            .any(|e| matches!(e, HatchEdge::Arc { ccw: false, .. }))
    );
    let mut groups = format!(
        "0|SECTION|2|ENTITIES|0|HATCH|8|0|2|SOLID|70|1|71|0|91|1|92|4|93|{}",
        edges.len()
    );
    for e in edges {
        match e {
            HatchEdge::Line { start, end } => groups.push_str(&format!(
                "|72|1|10|{}|20|{}|11|{}|21|{}",
                start[0], start[1], end[0], end[1]
            )),
            HatchEdge::Arc {
                center,
                radius,
                start_angle,
                end_angle,
                ccw,
            } => {
                let written = |a: f64| {
                    if *ccw {
                        a.to_degrees()
                    } else {
                        360.0 - a.to_degrees()
                    }
                };
                groups.push_str(&format!(
                    "|72|2|10|{}|20|{}|40|{}|50|{}|51|{}|73|{}",
                    center[0],
                    center[1],
                    radius,
                    written(*start_angle),
                    written(*end_angle),
                    u8::from(*ccw)
                ));
            }
            other => panic!("{other:?}"),
        }
    }
    groups.push_str("|97|0|75|0|76|1|98|0|0|ENDSEC|0|EOF");
    let read = crate::dxf::read(&dxf(&groups)).unwrap();
    let back = &hatches(&read.drafting)[0].loops[0];
    let Boundary::Edges { edges: again } = &back.boundary else {
        panic!("edges");
    };
    assert_eq!(again.len(), edges.len());
    for (a, b) in again.iter().zip(edges) {
        match (a, b) {
            (
                HatchEdge::Arc {
                    start_angle: s0,
                    end_angle: e0,
                    ccw: c0,
                    ..
                },
                HatchEdge::Arc {
                    start_angle: s1,
                    end_angle: e1,
                    ccw: c1,
                    ..
                },
            ) => {
                assert_eq!(c0, c1);
                let same = |x: f64, y: f64| {
                    near(
                        (x - y).rem_euclid(TAU).min((y - x).rem_euclid(TAU)),
                        0.0,
                        1e-9,
                    )
                };
                assert!(same(*s0, *s1) && same(*e0, *e1), "{a:?} {b:?}");
            }
            (HatchEdge::Line { .. }, HatchEdge::Line { .. }) => {}
            _ => panic!("{a:?} {b:?}"),
        }
    }
    assert!(near(loop_area(back), loop_area(island), 1e-6));
    assert!(near(loop_area(back), 100.0 * PI, PI));
}

/// The 2D DXF corpus's sample bracket has four hatches: all read, each
/// with its loop and its pattern's lines. Skipped when
/// `MITCAD_DXF2D_CORPUS` is unset or the file is not there.
#[test]
fn the_corpus_bracket_s_hatches_read() {
    let Some(root) = std::env::var_os("MITCAD_DXF2D_CORPUS") else {
        eprintln!("MITCAD_DXF2D_CORPUS is not set: the bracket's hatches are skipped");
        return;
    };
    let root = PathBuf::from(root);
    let Some(path) = [
        root.join("sample-bracket.dxf"),
        root.join("dxf-2d").join("sample-bracket.dxf"),
    ]
    .into_iter()
    .find(|p| p.exists()) else {
        eprintln!(
            "sample-bracket.dxf is not under {}: skipped",
            root.display()
        );
        return;
    };
    let read = crate::dxf::read_file(&path).unwrap();
    assert_eq!(read.read.get("HATCH"), Some(&4), "{:?}", read.not_read);
    assert!(!read.not_read.contains_key("HATCH"));
    assert!(
        read.defects.iter().all(|d| d.kind != "HATCH"),
        "{:?}",
        read.defects
    );
    let all = hatches(&read.drafting);
    assert_eq!(all.len(), 4);
    for h in &all {
        assert!(!h.loops.is_empty());
        assert!(!h.pattern_lines.is_empty());
        assert!(loop_area(&h.loops[0]) > 0.0);
    }
    // They draw: their pattern's lines.
    let window = read.drafting.model.bounds().unwrap();
    let spec = ViewSpec {
        window,
        pixel: window.size() / 4000.0,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let tiles = render_view(&read.drafting, &MODEL, &spec, &HashSet::new(), &|_| false).unwrap();
    let lines: usize = tiles
        .tiles
        .iter()
        .flat_map(|t| &t.groups)
        .map(|g| g.lines.len())
        .sum();
    assert!(lines > 0);
}

// --- Drawing ---------------------------------------------------------------------

#[test]
fn a_gradient_is_drawn_as_its_area_and_colors() {
    let mut d = Drafting::new();
    let rect = rectangle(&mut d, [0.0, 0.0], [10.0, 10.0]);
    let loops = loops_of(&d, &MODEL, &rect, Islands::Normal).unwrap();
    let mut hatch = solid(loops);
    hatch.gradient = Some(crate::entity::Gradient {
        name: "SPHERICAL".to_string(),
        angle: 0.0,
        shift: 0.0,
        one_color: true,
        tint: 1.0,
        colors: vec![Color::Rgb([0, 0, 255])],
    });
    let layer = d.tables.current_layer;
    d.add(&MODEL, Common::on(layer), EntityKind::Hatch(hatch));
    let spec = ViewSpec {
        window: Rect::new([-1.0, -1.0], [11.0, 11.0]),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let tiles = render_view(&d, &MODEL, &spec, &HashSet::new(), &|_| false).unwrap();
    let gradients: Vec<_> = tiles
        .tiles
        .iter()
        .flat_map(|t| &t.groups)
        .flat_map(|g| &g.gradients)
        .collect();
    assert_eq!(gradients.len(), 1);
    let g = gradients[0];
    assert_eq!(g.kind, "spherical");
    assert_eq!(g.rings.len(), 1);
    // One color: blue to its lightest tint, white.
    assert_eq!(
        g.colors,
        vec![Some("#0000ff".to_string()), Some("#ffffff".to_string())]
    );
    let fills: usize = tiles
        .tiles
        .iter()
        .flat_map(|t| &t.groups)
        .map(|g| g.fills.len())
        .sum();
    assert_eq!(fills, 0);
}

#[test]
fn a_loop_s_edges_join_whichever_way_they_run() {
    // The second run listed against the loop's direction.
    let ring = chain_runs(vec![
        vec![[0.0, 0.0], [1.0, 0.0]],
        vec![[1.0, 1.0], [1.0, 0.0]],
        vec![[1.0, 1.0], [0.0, 1.0]],
    ]);
    assert_eq!(ring, vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    // The first run too.
    let ring = chain_runs(vec![
        vec![[1.0, 0.0], [0.0, 0.0]],
        vec![[1.0, 0.0], [1.0, 1.0]],
    ]);
    assert_eq!(ring, vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]);
}
