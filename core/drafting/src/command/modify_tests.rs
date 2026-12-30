// SPDX-License-Identifier: MIT
//! Tests of the modify commands of the transform group (mitcad#4741)
//! through the command line: each typed by its alias, given its
//! selection, points, values and options, ending as one undo step;
//! refusals, Copy, Reference and the arrays.

use std::f64::consts::FRAC_PI_4;

use mitcad_geom2d::geometry::P2;

use super::*;
use crate::entity::{Common, EntityKind, Line};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

const MODEL: SpaceId = SpaceId::Model;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn near_p(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn select(handles: &[Handle]) -> Input {
    Input::Selection {
        handles: handles.to_vec(),
    }
}

fn line(d: &mut Drafting, a: P2, b: P2) -> Handle {
    let layer = d.tables.current_layer;
    d.add(
        &MODEL,
        Common::on(layer),
        EntityKind::Line(Line { start: a, end: b }),
    )
    .expect("the model space")
}

fn lines(d: &Drafting) -> Vec<(P2, P2)> {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Line(l) => Some((l.start, l.end)),
            _ => None,
        })
        .collect()
}

fn line_of(d: &Drafting, h: Handle) -> (P2, P2) {
    match &d.model.get(h).expect("in the model").kind {
        EntityKind::Line(l) => (l.start, l.end),
        other => panic!("not a line: {}", other.dxf_type()),
    }
}

/// A command line on a drawing of one line from 0,0 to 10,0.
struct Bench {
    d: Drafting,
    cl: CommandLine,
    a: Handle,
}

impl Bench {
    fn new() -> Bench {
        let mut d = Drafting::new();
        let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
        Bench {
            d,
            cl: CommandLine::new(Registry::standard()),
            a,
        }
    }

    fn give(&mut self, input: Input) -> Response {
        self.cl.input(&mut self.d, &MODEL, input)
    }

    fn typed(&mut self, t: &str) -> Response {
        self.give(text(t))
    }

    /// Starts the command and gives it `handles` as its selection.
    fn start_on(&mut self, command: &str, handles: &[Handle]) -> Response {
        let r = self.typed(command);
        assert!(r.message.is_none(), "{command}: {:?}", r.message);
        assert_eq!(r.prompt.as_ref().unwrap().ask, Ask::Selection);
        let r = self.give(select(handles));
        assert!(r.message.is_none(), "{:?}", r.message);
        r
    }

    fn prompt(r: &Response) -> &str {
        r.prompt.as_ref().map_or("", |p| p.prompt.as_str())
    }
}

/// Ended, as one undo step.
fn finished(r: &Response) {
    assert_eq!(r.ended, Some(Ending::Finished), "{:?}", r.message);
    assert!(r.before.is_some(), "one undo step");
}

#[test]
fn move_takes_a_displacement() {
    // Typed after the Displacement option.
    let mut b = Bench::new();
    b.start_on("m", &[b.a]);
    let r = b.typed("d");
    assert_eq!(Bench::prompt(&r), "Displacement");
    finished(&b.typed("2,-1"));
    assert_eq!(line_of(&b.d, b.a), ([2.0, -1.0], [12.0, -1.0]));
    // The base point taken as one with Enter at the second point.
    let mut b = Bench::new();
    b.start_on("m", &[b.a]);
    b.typed("3,4");
    finished(&b.give(Input::Enter));
    assert_eq!(line_of(&b.d, b.a), ([3.0, 4.0], [13.0, 4.0]));
}

#[test]
fn rotate_copy_keeps_the_source() {
    let mut b = Bench::new();
    b.start_on("ro", &[b.a]);
    b.typed("0,0");
    let r = b.typed("c");
    let ids: Vec<&str> = r
        .prompt
        .as_ref()
        .unwrap()
        .options
        .iter()
        .map(|o| o.id.as_str())
        .collect();
    assert_eq!(ids, ["reference"], "Copy once");
    finished(&b.typed("180"));
    let all = lines(&b.d);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0], ([0.0, 0.0], [10.0, 0.0]));
    assert!(near_p(all[1].1, [-10.0, 0.0]));
    // Copy goes on until Enter, each copy from the source.
    let mut b = Bench::new();
    b.start_on("co", &[b.a]);
    b.typed("0,0");
    b.typed("0,10");
    b.typed("0,20");
    finished(&b.give(Input::Enter));
    assert_eq!(
        lines(&b.d),
        [
            ([0.0, 0.0], [10.0, 0.0]),
            ([0.0, 10.0], [10.0, 10.0]),
            ([0.0, 20.0], [10.0, 20.0]),
        ]
    );
}

/// Reference: from a reference angle (typed or by two points) to a new
/// angle.
#[test]
fn rotate_reference_turns_from_one_angle_to_another() {
    let mut b = Bench::new();
    b.start_on("ro", &[b.a]);
    b.typed("0,0");
    let r = b.typed("r");
    assert_eq!(Bench::prompt(&r), "Reference angle");
    b.typed("45");
    let r = b.typed("90");
    finished(&r);
    let (_, e) = line_of(&b.d, b.a);
    let turned = [10.0 * FRAC_PI_4.cos(), 10.0 * FRAC_PI_4.sin()];
    assert!(near_p(e, turned), "{e:?}");

    let mut b = Bench::new();
    b.start_on("ro", &[b.a]);
    b.typed("0,0");
    b.typed("r");
    let r = b.typed("p");
    assert_eq!(Bench::prompt(&r), "First point of the reference");
    b.typed("0,0");
    let r = b.typed("0,0");
    assert!(r.message.is_some(), "two different points");
    b.typed("10,10");
    finished(&b.typed("90"));
    let (_, e) = line_of(&b.d, b.a);
    assert!(near_p(e, turned), "{e:?}");
}

#[test]
fn scale_takes_a_factor_or_a_reference() {
    let mut b = Bench::new();
    b.start_on("sc", &[b.a]);
    let r = b.typed("0,0");
    assert_eq!(Bench::prompt(&r), "Scale factor");
    let r = b.typed("-2");
    assert!(r.message.is_some(), "a factor is more than 0");
    finished(&b.typed("2"));
    assert_eq!(line_of(&b.d, b.a), ([0.0, 0.0], [20.0, 0.0]));

    // Reference: 10 to 5.
    let mut b = Bench::new();
    b.start_on("sc", &[b.a]);
    b.typed("10,0");
    let r = b.typed("r");
    assert_eq!(Bench::prompt(&r), "Reference length");
    b.typed("10");
    let r = b.typed("5");
    finished(&r);
    let (s, e) = line_of(&b.d, b.a);
    assert!(near_p(s, [5.0, 0.0]) && near_p(e, [10.0, 0.0]), "{s:?}");

    // Copy and a reference by two points.
    let mut b = Bench::new();
    b.start_on("sc", &[b.a]);
    b.typed("0,0");
    b.typed("c");
    b.typed("r");
    b.typed("p");
    b.typed("0,0");
    b.typed("10,0");
    finished(&b.typed("30"));
    let all = lines(&b.d);
    assert_eq!(all.len(), 2);
    assert!(near_p(all[1].1, [30.0, 0.0]));
}

/// Mirror keeps the source by default (Enter); Yes erases it.
#[test]
fn mirror_keeps_or_erases_the_source() {
    let mut b = Bench::new();
    b.start_on("mi", &[b.a]);
    b.typed("-1,0");
    let r = b.typed("-1,0");
    assert!(r.message.is_some(), "two different points");
    let r = b.typed("-1,5");
    assert_eq!(Bench::prompt(&r), "Erase the source entities?");
    assert_eq!(r.prompt.as_ref().unwrap().ask, Ask::Choice);
    finished(&b.give(Input::Enter));
    let all = lines(&b.d);
    assert_eq!(all.len(), 2);
    assert!(near_p(all[1].0, [-2.0, 0.0]) && near_p(all[1].1, [-12.0, 0.0]));

    let mut b = Bench::new();
    b.start_on("mi", &[b.a]);
    b.typed("0,1");
    b.typed("10,1");
    finished(&b.typed("y"));
    let all = lines(&b.d);
    assert_eq!(all.len(), 1);
    let (s, e) = line_of(&b.d, b.a);
    assert!(near_p(s, [0.0, 2.0]) && near_p(e, [10.0, 2.0]));
}

#[test]
fn stretch_moves_what_the_window_crosses() {
    let mut b = Bench::new();
    let r = b.typed("s");
    assert_eq!(r.command.as_deref(), Some("stretch"));
    assert_eq!(Bench::prompt(&r), "First corner of the crossing window");
    b.typed("20,20");
    let r = b.typed("30,30");
    assert!(r.message.is_some(), "the window crosses nothing");
    let r = b.give(Input::Back);
    assert_eq!(Bench::prompt(&r), "First corner of the crossing window");
    b.typed("8,-1");
    let r = b.typed("12,1");
    assert_eq!(Bench::prompt(&r), "Base point");
    b.typed("0,0");
    finished(&b.typed("5,0"));
    assert_eq!(line_of(&b.d, b.a), ([0.0, 0.0], [15.0, 0.0]));
}

/// Align: one pair moves; two pairs turn, and scale when asked.
#[test]
fn align_moves_turns_and_scales() {
    let mut b = Bench::new();
    let r = b.start_on("al", &[b.a]);
    assert_eq!(r.command.as_deref(), Some("align"));
    b.typed("0,0");
    b.typed("5,5");
    let r = b.typed("10,0");
    assert_eq!(Bench::prompt(&r), "Second destination point");
    b.typed("5,25");
    let r = b.give(Input::Enter);
    finished(&r);
    let (s, e) = line_of(&b.d, b.a);
    assert!(near_p(s, [5.0, 5.0]) && near_p(e, [5.0, 15.0]), "{e:?}");

    let mut b = Bench::new();
    b.start_on("al", &[b.a]);
    b.typed("0,0");
    b.typed("5,5");
    b.typed("10,0");
    b.typed("5,25");
    finished(&b.typed("y"));
    let (_, e) = line_of(&b.d, b.a);
    assert!(near_p(e, [5.0, 25.0]), "{e:?}");

    // One pair: moved only.
    let mut b = Bench::new();
    b.start_on("al", &[b.a]);
    b.typed("0,0");
    b.typed("1,2");
    finished(&b.give(Input::Enter));
    assert_eq!(line_of(&b.d, b.a), ([1.0, 2.0], [11.0, 2.0]));
}

#[test]
fn a_rectangular_array_copies_in_rows_and_columns() {
    let mut b = Bench::new();
    let r = b.start_on("ar", &[b.a]);
    assert_eq!(r.command.as_deref(), Some("array"));
    assert_eq!(Bench::prompt(&r), "Array type");
    b.typed("r");
    b.typed("2");
    let r = b.typed("3");
    assert_eq!(Bench::prompt(&r), "Distance between rows");
    b.typed("5");
    let r = b.typed("20");
    finished(&r);
    let all = lines(&b.d);
    assert_eq!(all.len(), 6);
    assert!(all.contains(&([40.0, 5.0], [50.0, 5.0])));
    assert!(all.contains(&([20.0, 0.0], [30.0, 0.0])));
    // Too many items is refused before anything is made.
    let mut b = Bench::new();
    b.start_on("ar", &[b.a]);
    b.typed("r");
    b.typed("1000");
    let r = b.typed("1000");
    assert!(r.message.is_some(), "a million entities");
    let r = b.typed("1.5");
    assert!(r.message.is_some(), "a whole number");
    // One row of one column is no array.
    let mut b = Bench::new();
    b.start_on("ar", &[b.a]);
    b.typed("r");
    b.typed("1");
    let r = b.typed("1");
    assert!(r.message.is_some(), "two items at least");
}

#[test]
fn a_polar_array_fills_a_turn_or_an_angle() {
    let mut b = Bench::new();
    b.start_on("ar", &[b.a]);
    b.typed("polar");
    let r = b.typed("0,0");
    assert_eq!(Bench::prompt(&r), "Number of items");
    b.typed("4");
    let r = b.give(Input::Enter);
    assert_eq!(Bench::prompt(&r), "Rotate the items as they are copied?");
    finished(&b.give(Input::Enter));
    let all = lines(&b.d);
    assert_eq!(all.len(), 4);
    for want in [[10.0, 0.0], [0.0, 10.0], [-10.0, 0.0], [0.0, -10.0]] {
        assert!(all.iter().any(|(_, e)| near_p(*e, want)), "{want:?}");
    }

    // Over 90 degrees, three items, moved only: the first and the last at
    // the ends, the middle of the line going round.
    let mut b = Bench::new();
    b.start_on("ar", &[b.a]);
    b.typed("polar");
    b.typed("-5,0");
    b.typed("3");
    b.typed("90");
    finished(&b.typed("n"));
    let all = lines(&b.d);
    assert_eq!(all.len(), 3);
    // The middle [5, 0] turned a quarter about [-5, 0] is [-5, 10].
    assert!(near_p(all[2].0, [-10.0, 10.0]) && near_p(all[2].1, [0.0, 10.0]));
}

/// Along a path that turns, aligned copies turn with it.
#[test]
fn a_path_array_turns_the_copies_with_the_path() {
    let mut b = Bench::new();
    let layer = b.d.tables.current_layer;
    let path =
        b.d.add(
            &MODEL,
            Common::on(layer),
            EntityKind::Polyline(crate::entity::Polyline {
                vertices: vec![
                    crate::entity::Vertex::at([0.0, 20.0]),
                    crate::entity::Vertex::at([20.0, 20.0]),
                    crate::entity::Vertex::at([20.0, 40.0]),
                ],
                closed: false,
                width: 0.0,
                linetype_gen: false,
                curve: None,
            }),
        )
        .unwrap();
    b.start_on("ar", &[b.a]);
    b.typed("path");
    b.give(select(&[path]));
    b.typed("0,0");
    b.typed("3");
    finished(&b.typed("y"));
    let all = lines(&b.d);
    assert_eq!(all.len(), 4, "{all:?}");
    // The last place, at the path's end, goes up: the copy turned a
    // quarter.
    let (s, e) = all[3];
    assert!(
        near_p(s, [20.0, 40.0]) && near_p(e, [20.0, 50.0]),
        "{all:?}"
    );
}
