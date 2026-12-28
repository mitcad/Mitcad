// SPDX-License-Identifier: MIT
//! Live previews (mitcad#5542): for each command family, what the running
//! command's next step would add, change and remove with the pointer, and
//! that the drawing and the command line stay as they were.

use mitcad_geom2d::geometry::P2;

use super::*;
use crate::entity::{Circle, Common, EntityKind, Line};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

const MODEL: SpaceId = SpaceId::Model;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn near_p(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn add(d: &mut Drafting, kind: EntityKind) -> Handle {
    let layer = d.tables.current_layer;
    d.add(&MODEL, Common::on(layer), kind)
        .expect("the model space")
}

fn line(d: &mut Drafting, a: P2, b: P2) -> Handle {
    add(d, EntityKind::Line(Line { start: a, end: b }))
}

/// A command line on a drawing.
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

    fn give(&mut self, input: Input) -> Response {
        let r = self.cl.input(&mut self.d, &MODEL, input.clone());
        assert!(r.message.is_none(), "{input:?} refused: {:?}", r.message);
        r
    }

    fn typed(&mut self, t: &str) -> Response {
        self.give(Input::Text {
            text: t.to_string(),
            cursor: None,
        })
    }

    fn typed_all(&mut self, texts: &[&str]) {
        for t in texts {
            self.typed(t);
        }
    }

    fn select(&mut self, handles: &[Handle]) -> Response {
        self.give(Input::Selection {
            handles: handles.to_vec(),
        })
    }

    /// The preview at `at`, checked to change neither the drawing nor
    /// what the command line asks.
    fn preview_at(&self, at: P2, handle: Option<Handle>) -> Preview {
        let before = self.d.clone();
        let asked = self.cl.state(&self.d).prompt;
        let preview = self.cl.preview(&self.d, &MODEL, at, handle);
        assert_eq!(self.d, before, "the drawing stays");
        assert_eq!(self.cl.state(&self.d).prompt, asked, "the step stays");
        preview
    }

    fn preview(&self, at: P2) -> Preview {
        self.preview_at(at, None)
    }
}

/// The kind of an entity of the preview's drawing.
fn after_kind(p: &Preview, h: Handle) -> EntityKind {
    let after = p.after.as_ref().expect("previewed");
    after.model.get(h).expect("in the preview").kind.clone()
}

/// The one entity the preview adds.
fn added_one(p: &Preview) -> EntityKind {
    assert!(p.previewed(), "previewed: {:?}", p.message);
    assert_eq!(p.added.len(), 1, "one added: {p:?}");
    assert!(p.changed.is_empty() && p.removed.is_empty(), "{p:?}");
    after_kind(p, p.added[0])
}

fn line_ends(k: &EntityKind) -> (P2, P2) {
    match k {
        EntityKind::Line(l) => (l.start, l.end),
        other => panic!("not a line: {}", other.dxf_type()),
    }
}

// --- Draw commands ---------------------------------------------------------------

#[test]
fn line_previews_its_segment_from_the_last_point() {
    let mut b = Bench::new();
    b.typed("line");
    // The first point draws nothing yet; the step asks a point.
    let p = b.preview([1.0, 1.0]);
    assert_eq!(p.command, Some("line"));
    assert_eq!(p.ask, Some(Ask::Point));
    assert!(p.previewed() && p.added.is_empty());
    b.typed("0,0");
    let p = b.preview([10.0, 5.0]);
    assert_eq!(p.base, Some([0.0, 0.0]), "the rubber band's start");
    let (a, e) = line_ends(&added_one(&p));
    assert!(near_p(a, [0.0, 0.0]) && near_p(e, [10.0, 5.0]));
    // After a segment the next one starts at its end; the drawn one is
    // no change.
    b.typed("10,0");
    let p = b.preview([10.0, 10.0]);
    let (a, e) = line_ends(&added_one(&p));
    assert!(near_p(a, [10.0, 0.0]) && near_p(e, [10.0, 10.0]));
    // The preview is the step's alone: Back and the next value still work.
    b.typed("10,10");
    assert_eq!(b.d.model.len(), 2);
}

#[test]
fn circle_previews_its_radius_from_the_center() {
    let mut b = Bench::new();
    b.typed_all(&["circle", "5,5"]);
    let p = b.preview([8.0, 9.0]);
    assert_eq!(p.ask, Some(Ask::Distance));
    assert_eq!(p.base, Some([5.0, 5.0]));
    match added_one(&p) {
        EntityKind::Circle(c) => {
            assert!(near_p(c.center, [5.0, 5.0]) && near(c.radius, 5.0), "{c:?}")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn rectangle_previews_its_other_corner() {
    let mut b = Bench::new();
    b.typed_all(&["rectangle", "0,0"]);
    match added_one(&b.preview([20.0, 10.0])) {
        EntityKind::Polyline(pl) => {
            assert!(pl.closed);
            assert_eq!(pl.vertices.len(), 4);
            assert!(pl.vertices.iter().any(|v| near_p(v.at, [20.0, 10.0])));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn polyline_previews_its_next_segment() {
    let mut b = Bench::new();
    b.typed_all(&["polyline", "0,0", "10,0"]);
    let p = b.preview([10.0, 10.0]);
    assert!(p.previewed());
    // The polyline drawn so far grows by the pointer's vertex.
    let h = *p.added.first().or(p.changed.first()).expect("the polyline");
    match after_kind(&p, h) {
        EntityKind::Polyline(pl) => {
            assert!(near_p(pl.vertices.last().unwrap().at, [10.0, 10.0]))
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn polygon_previews_its_radius() {
    let mut b = Bench::new();
    b.typed_all(&["polygon", "6", "0,0", "i"]);
    match added_one(&b.preview([10.0, 0.0])) {
        EntityKind::Polyline(pl) => {
            assert_eq!(pl.vertices.len(), 6);
            // Inscribed: every corner as far from the center as the pointer.
            assert!(
                pl.vertices
                    .iter()
                    .all(|v| near(v.at[0].hypot(v.at[1]), 10.0)),
                "{pl:?}"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn text_previews_a_placeholder_at_its_point() {
    let mut b = Bench::new();
    b.typed("text");
    match added_one(&b.preview([3.0, 4.0])) {
        EntityKind::Text(t) => {
            assert!(near_p(t.at, [3.0, 4.0]), "{:?}", t.at);
            assert!(!t.text.is_empty());
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn multiline_text_previews_its_box() {
    let mut b = Bench::new();
    b.typed_all(&["mtext", "0,20"]);
    match added_one(&b.preview([30.0, 0.0])) {
        EntityKind::MText(t) => {
            assert!(near_p(t.at, [0.0, 20.0]) && near(t.width, 30.0), "{t:?}")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn leader_previews_through_its_points_and_the_pointer() {
    // Its own preview: the leader is drawn only at Enter.
    let mut b = Bench::new();
    b.typed_all(&["leader", "0,0"]);
    let p = b.preview([10.0, 5.0]);
    assert_eq!(p.base, Some([0.0, 0.0]));
    match added_one(&p) {
        EntityKind::Leader(l) => {
            assert_eq!(l.vertices.len(), 2);
            assert!(near_p(l.vertices[1], [10.0, 5.0]));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_multileader_previews_at_its_landing() {
    let mut b = Bench::new();
    b.typed_all(&["mleader", "0,0"]);
    match added_one(&b.preview([10.0, 5.0])) {
        EntityKind::MLeader(l) => {
            assert!(near_p(l.leaders[0].landing, [10.0, 5.0]), "{l:?}")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_table_previews_at_its_corner() {
    let mut b = Bench::new();
    b.typed("table");
    match added_one(&b.preview([0.0, 50.0])) {
        EntityKind::Table(t) => assert!(near_p(t.at, [0.0, 50.0]), "{:?}", t.at),
        other => panic!("{other:?}"),
    }
}

// --- Modify commands -------------------------------------------------------------

/// A drawing of one line from 0,0 to 10,0 and a command line.
fn with_line() -> (Bench, Handle) {
    let mut b = Bench::new();
    let h = line(&mut b.d, [0.0, 0.0], [10.0, 0.0]);
    (b, h)
}

#[test]
fn move_previews_the_selection_at_the_pointer() {
    let (mut b, h) = with_line();
    b.typed("move");
    b.select(&[h]);
    b.typed("0,0");
    let p = b.preview([5.0, 5.0]);
    assert_eq!(p.base, Some([0.0, 0.0]));
    assert!(p.previewed() && p.added.is_empty() && p.removed.is_empty());
    assert_eq!(p.changed, [h]);
    let (a, e) = line_ends(&after_kind(&p, h));
    assert!(near_p(a, [5.0, 5.0]) && near_p(e, [15.0, 5.0]));
}

#[test]
fn copy_previews_a_copy() {
    let (mut b, h) = with_line();
    b.typed("copy");
    b.select(&[h]);
    b.typed("0,0");
    let (a, _) = line_ends(&added_one(&b.preview([0.0, 3.0])));
    assert!(near_p(a, [0.0, 3.0]));
}

#[test]
fn rotate_previews_the_angle_of_the_pointer() {
    let (mut b, h) = with_line();
    b.typed("rotate");
    b.select(&[h]);
    b.typed("0,0");
    let p = b.preview([0.0, 7.0]);
    assert_eq!(p.ask, Some(Ask::Angle));
    assert_eq!(p.changed, [h]);
    let (_, e) = line_ends(&after_kind(&p, h));
    assert!(near_p(e, [0.0, 10.0]), "{e:?}");
}

#[test]
fn scale_and_mirror_preview_their_results() {
    let (mut b, h) = with_line();
    b.typed("scale");
    b.select(&[h]);
    b.typed("0,0");
    let p = b.preview([2.0, 0.0]);
    let (_, e) = line_ends(&after_kind(&p, h));
    assert!(near_p(e, [20.0, 0.0]), "{e:?}");
    b.give(Input::Cancel);

    // Mirror's copy, as Enter keeps the source.
    b.typed("mirror");
    b.select(&[h]);
    b.typed("0,5");
    let (a, e) = line_ends(&added_one(&b.preview([1.0, 5.0])));
    assert!(
        near_p(a, [0.0, 10.0]) && near_p(e, [10.0, 10.0]),
        "{a:?} {e:?}"
    );
}

#[test]
fn a_grip_edit_previews_the_stretched_grip() {
    let (mut b, h) = with_line();
    b.cl.selection_mut().set([h]);
    b.typed("grip_edit");
    b.give(Input::Point { at: [10.0, 0.0] });
    let p = b.preview([15.0, 3.0]);
    assert_eq!(p.base, Some([10.0, 0.0]));
    assert_eq!(p.changed, [h], "{p:?}");
    let (a, e) = line_ends(&after_kind(&p, h));
    assert!(
        near_p(a, [0.0, 0.0]) && near_p(e, [15.0, 3.0]),
        "{a:?} {e:?}"
    );
}

#[test]
fn offset_previews_the_side_of_the_pointer() {
    let (mut b, h) = with_line();
    b.typed_all(&["offset", "2"]);
    b.give(Input::Pick {
        handle: h,
        at: [5.0, 0.0],
    });
    let (a, e) = line_ends(&added_one(&b.preview([5.0, -4.0])));
    assert!(
        near_p(a, [0.0, -2.0]) && near_p(e, [10.0, -2.0]),
        "{a:?} {e:?}"
    );
}

#[test]
fn trim_previews_the_piece_under_the_pointer() {
    let (mut b, h) = with_line();
    line(&mut b.d, [4.0, -5.0], [4.0, 5.0]);
    b.typed("trim");
    b.give(Input::Enter);
    // The pick step: the entity under the pointer, given or found.
    for handle in [Some(h), None] {
        let p = b.preview_at([8.0, 0.0], handle);
        assert_eq!(p.ask, Some(Ask::Entity));
        assert_eq!(p.changed, [h], "{p:?}");
        let (a, e) = line_ends(&after_kind(&p, h));
        assert!(
            near_p(a, [0.0, 0.0]) && near_p(e, [4.0, 0.0]),
            "{a:?} {e:?}"
        );
    }
}

#[test]
fn erase_through_trim_shows_what_goes() {
    // A line no edge crosses is erased by Trim: removed.
    let mut b = Bench::new();
    let lonely = line(&mut b.d, [0.0, 50.0], [5.0, 50.0]);
    b.typed("trim");
    b.give(Input::Enter);
    let p = b.preview_at([2.0, 50.0], Some(lonely));
    assert!(p.previewed(), "{:?}", p.message);
    assert_eq!(p.removed, [lonely]);
    assert!(p.added.is_empty() && p.changed.is_empty());
}

#[test]
fn fillet_previews_the_second_pick() {
    let mut b = Bench::new();
    let a = line(&mut b.d, [0.0, 0.0], [10.0, 0.0]);
    let c = line(&mut b.d, [12.0, 2.0], [12.0, 10.0]);
    b.typed("fillet");
    b.give(Input::Pick {
        handle: a,
        at: [5.0, 0.0],
    });
    let p = b.preview_at([12.0, 6.0], Some(c));
    assert!(p.previewed(), "{:?}", p.message);
    assert!(p.changed.contains(&a) && p.changed.contains(&c), "{p:?}");
}

#[test]
fn a_refused_pointer_previews_nothing_and_says_why() {
    let (mut b, h) = with_line();
    b.typed_all(&["offset", "2"]);
    b.give(Input::Pick {
        handle: h,
        at: [5.0, 0.0],
    });
    // On the line itself: no side.
    let p = b.preview([5.0, 0.0]);
    assert!(!p.previewed());
    assert!(p.message.is_some());
}

// --- Dimensions, blocks, hatches ------------------------------------------------

#[test]
fn a_linear_dimension_previews_at_its_line_location() {
    let (mut b, h) = with_line();
    b.typed_all(&["dli", "0,0", "10,0"]);
    let p = b.preview([5.0, 8.0]);
    assert!(p.previewed(), "{:?}", p.message);
    // The line the dimension is tied to is drawn alike: no change.
    assert!(p.changed.is_empty(), "{p:?}");
    assert!(!p.added.contains(&h));
    let kind = added_one(&p);
    let d = crate::dimension::style::dimension_of(&kind).expect("a dimension");
    assert_eq!(d.measurement, Some(10.0));
    // Its line runs through the pointer.
    assert!(near(d.definition[1], 8.0), "{:?}", d.definition);
}

#[test]
fn insert_block_previews_the_reference_at_the_pointer() {
    let (mut b, h) = with_line();
    b.typed_all(&["block", "B", "0,0"]);
    b.select(&[h]);
    b.typed("keep");
    b.typed_all(&["insert", "B"]);
    let p = b.preview([40.0, 30.0]);
    assert_eq!(p.ask, Some(Ask::Point));
    match added_one(&p) {
        EntityKind::Insert(i) => assert!(near_p(i.at, [40.0, 30.0]), "{:?}", i.at),
        other => panic!("{other:?}"),
    }
    // Nothing of the block is defined again.
    assert_eq!(
        p.after.as_ref().unwrap().tables.blocks.len(),
        b.d.tables.blocks.len()
    );
}

#[test]
fn hatch_previews_the_area_under_the_pointer() {
    let mut b = Bench::new();
    for x in [0.0, 30.0] {
        add(
            &mut b.d,
            EntityKind::Circle(Circle {
                center: [x, 0.0],
                radius: 10.0,
            }),
        );
    }
    b.typed("hatch");
    match added_one(&b.preview([1.0, 1.0])) {
        EntityKind::Hatch(_) => {}
        other => panic!("{other:?}"),
    }
    // A second area: the hatch made by the first pick grows.
    b.typed("1,1");
    let hatch =
        b.d.model
            .iter()
            .find(|e| matches!(e.kind, EntityKind::Hatch(_)))
            .expect("the hatch")
            .handle;
    let p = b.preview([31.0, 1.0]);
    assert!(p.previewed(), "{:?}", p.message);
    assert_eq!(p.changed, [hatch], "{p:?}");
    assert!(p.added.is_empty());
}

// --- Without a preview ----------------------------------------------------------

#[test]
fn commands_acting_outside_the_drawing_make_none() {
    for id in NO_PREVIEW {
        assert!(Registry::standard().find(id).is_some(), "{id} is a command");
        let def = Registry::standard().find(id).copied().unwrap();
        assert!(!def.previews(), "{id}");
    }
    assert!(Registry::standard().find("line").unwrap().previews());
    // A command that makes none answers its step without a drawing.
    let mut b = Bench::new();
    b.typed("zoom");
    let p = b.preview([1.0, 1.0]);
    assert_eq!(p.command, Some("zoom"));
    assert!(!p.previewed() && p.added.is_empty());
}

#[test]
fn steps_without_a_pointer_and_other_spaces_make_none() {
    let (mut b, h) = with_line();
    // No command running.
    assert!(b.preview([0.0, 0.0]).command.is_none());
    // A selection step.
    b.typed("move");
    let p = b.preview([0.0, 0.0]);
    assert_eq!(p.ask, Some(Ask::Selection));
    assert!(!p.previewed());
    b.select(&[h]);
    // Another space than the command's.
    let p =
        b.cl.preview(&b.d, &SpaceId::Paper("S1".into()), [1.0, 1.0], None);
    assert!(p.command.is_none() && !p.previewed());
    // A point modifier taking its points.
    b.typed("from");
    assert!(!b.preview([1.0, 1.0]).previewed());
}
