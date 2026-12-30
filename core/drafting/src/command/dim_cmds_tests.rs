// SPDX-License-Identifier: MIT
//! Tests of the dimension commands (mitcad#4745) through the command line:
//! each kind made by its alias, its points tied to what they were given
//! on, the dimension following a move, a stretch and a grip; Baseline,
//! Continue, Dimension Style and Dimension Override.

use std::f64::consts::FRAC_PI_2;

use mitcad_geom2d::geometry::P2;

use super::super::{Ask, CommandLine, Ending, Input, Registry, Response};
use crate::dimension::style::{DimVars, dimension_of, overrides};
use crate::dimension::value::{measure, measure_arc};
use crate::entity::{Arc, Circle, Common, DimKind, Dimension, EntityKind, Line, LinkAt};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

const MODEL: SpaceId = SpaceId::Model;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * (1.0 + a.abs().max(b.abs()))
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
        self.cl.input(&mut self.d, &MODEL, input)
    }

    fn typed(&mut self, t: &str) -> Response {
        self.give(Input::Text {
            text: t.to_string(),
            cursor: None,
        })
    }

    /// Types each text in turn; the last response.
    fn typed_all(&mut self, texts: &[&str]) -> Response {
        let mut last = None;
        for t in texts {
            let r = self.typed(t);
            assert!(r.message.is_none(), "“{t}” was refused: {:?}", r.message);
            last = Some(r);
        }
        last.expect("something typed")
    }

    fn option(&mut self, id: &str) -> Response {
        let r = self.give(Input::Option { id: id.to_string() });
        assert!(r.message.is_none(), "{id}: {:?}", r.message);
        r
    }

    /// The topmost entity.
    fn last(&self) -> (Handle, EntityKind) {
        let e = self
            .d
            .model
            .iter()
            .fold(None, |_, e| Some(e))
            .expect("an entity");
        (e.handle, e.kind.clone())
    }

    fn dimension(&self, h: Handle) -> Dimension {
        let e = self.d.model.get(h).expect("in the model");
        dimension_of(&e.kind).expect("a dimension").clone()
    }
}

fn prompt(r: &Response) -> &str {
    r.prompt.as_ref().map_or("", |p| p.prompt.as_str())
}

fn finished(r: &Response) {
    assert_eq!(r.ended, Some(Ending::Finished), "{:?}", r.message);
    assert!(r.before.is_some(), "one undo step");
}

/// Linear measures horizontally or vertically as its line's place
/// chooses, or along Rotated; Aligned along its points.
#[test]
fn linear_and_aligned_measure_their_ways() {
    let mut b = Bench::new();
    b.typed_all(&["dli", "0,0", "3,4"]);
    finished(&b.typed("10,2"));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert!(near(d.rotation, FRAC_PI_2), "beside them: vertical");
    assert!(near(measure(&d).unwrap(), 4.0));

    b.typed_all(&["dli", "0,0", "3,4", "Rotated", "0"]);
    finished(&b.typed("1,-5"));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert!(near(measure(&d).unwrap(), 3.0));

    let r = b.typed_all(&["dal", "0,0", "3,4"]);
    assert_eq!(r.command.as_deref(), Some("dim_aligned"));
    let r = b.typed("Text");
    assert_eq!(r.prompt.as_ref().unwrap().ask, Ask::Text);
    b.typed("<> TYP");
    finished(&b.typed("-2,3"));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert_eq!(d.kind, DimKind::Aligned);
    assert_eq!(d.text, "<> TYP");
    assert!(near(measure(&d).unwrap(), 5.0));

    // Enter at the first point: an object's ends.
    let l = line(&mut b.d, [20.0, 0.0], [20.0, 7.0]);
    let r = b.typed("dli");
    assert!(r.message.is_none());
    let r = b.give(Input::Enter);
    assert_eq!(prompt(&r), "Object to dimension");
    b.give(Input::Pick {
        handle: l,
        at: [20.0, 3.0],
    });
    finished(&b.typed("25,3"));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert!(near(measure(&d).unwrap(), 7.0));
    assert_eq!(d.links.len(), 2);
}

/// Angular of two lines and of a vertex and two points; Radius and
/// Diameter of a circle, which they follow; Arc Length of an arc.
#[test]
fn angular_round_and_arc_length_dimensions() {
    let mut b = Bench::new();
    let l1 = line(&mut b.d, [0.0, 0.0], [10.0, 0.0]);
    let l2 = line(&mut b.d, [0.0, 0.0], [0.0, 10.0]);
    let r = b.typed("dan");
    assert_eq!(r.command.as_deref(), Some("dim_angular"));
    b.give(Input::Pick {
        handle: l1,
        at: [5.0, 0.0],
    });
    let r = b.give(Input::Pick {
        handle: l2,
        at: [0.0, 5.0],
    });
    assert_eq!(prompt(&r), "Dimension arc line location");
    finished(&b.typed("4,4"));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert_eq!(d.kind, DimKind::Angular);
    assert!(near(measure(&d).unwrap(), FRAC_PI_2));

    b.typed("dan");
    let r = b.give(Input::Enter);
    assert_eq!(prompt(&r), "Angle vertex");
    b.typed_all(&["0,0", "10,0", "10,10"]);
    finished(&b.typed("6,2"));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert_eq!(d.kind, DimKind::Angular3Point);
    assert!(near(measure(&d).unwrap(), std::f64::consts::FRAC_PI_4));

    let c = add(
        &mut b.d,
        EntityKind::Circle(Circle {
            center: [50.0, 0.0],
            radius: 5.0,
        }),
    );
    let r = b.typed("dra");
    assert_eq!(r.command.as_deref(), Some("dim_radius"));
    b.give(Input::Pick {
        handle: c,
        at: [55.0, 0.0],
    });
    finished(&b.typed("60,5"));
    let (radius, kind) = b.last();
    let d = dimension_of(&kind).unwrap().clone();
    assert_eq!(d.kind, DimKind::Radius);
    assert!(near(measure(&d).unwrap(), 5.0));
    assert!(d.links.iter().any(|k| k.at == LinkAt::Center));

    let r = b.typed("ddi");
    assert_eq!(r.command.as_deref(), Some("dim_diameter"));
    b.give(Input::Pick {
        handle: c,
        at: [45.0, 0.0],
    });
    finished(&b.typed("40,-5"));
    let (diameter, kind) = b.last();
    let d = dimension_of(&kind).unwrap().clone();
    assert_eq!(d.kind, DimKind::Diameter);
    assert!(near(measure(&d).unwrap(), 10.0));

    // The circle moved: both follow it.
    b.typed("m");
    b.give(Input::Selection { handles: vec![c] });
    b.typed("0,0");
    finished(&b.typed("0,20"));
    let d = b.dimension(radius);
    assert!(near_p(d.definition, [50.0, 20.0]), "{:?}", d.definition);
    assert!(near(measure(&d).unwrap(), 5.0));
    let d = b.dimension(diameter);
    let (p, q) = (d.p15.unwrap(), d.definition);
    let middle = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    assert!(near_p(middle, [50.0, 20.0]), "{middle:?}");
    assert!(near(measure(&d).unwrap(), 10.0));

    let a = add(
        &mut b.d,
        EntityKind::Arc(Arc {
            center: [100.0, 0.0],
            radius: 10.0,
            start_angle: 0.0,
            end_angle: FRAC_PI_2,
        }),
    );
    let r = b.typed("dar");
    assert_eq!(r.command.as_deref(), Some("dim_arc"));
    b.give(Input::Pick {
        handle: a,
        at: [107.0, 7.0],
    });
    finished(&b.typed("110,10"));
    match b.last().1 {
        EntityKind::ArcDimension(x) => {
            assert!(near(measure_arc(&x).unwrap(), 10.0 * FRAC_PI_2));
            assert_eq!(x.dimension.links.len(), 3);
        }
        other => panic!("{other:?}"),
    }
}

/// Ordinate by its leader's longer way; Baseline and Continue from a
/// linear dimension.
#[test]
fn ordinate_baseline_and_continue() {
    let mut b = Bench::new();
    let r = b.typed("dor");
    assert_eq!(r.command.as_deref(), Some("dim_ordinate"));
    b.typed("30,10");
    finished(&b.typed("30,40"));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert_eq!(d.kind, DimKind::Ordinate);
    assert!(d.ordinate_x, "a vertical leader: the x datum");
    assert!(near(measure(&d).unwrap(), 30.0));

    b.typed_all(&["dli", "0,0", "10,0"]);
    finished(&b.typed("5,10"));
    let (base, _) = b.last();
    let r = b.typed("dba");
    assert_eq!(r.command.as_deref(), Some("dim_baseline"));
    assert_eq!(prompt(&r), "Base dimension");
    b.give(Input::Pick {
        handle: base,
        at: [5.0, 10.0],
    });
    b.typed("25,0");
    let (first, kind) = b.last();
    assert_ne!(first, base);
    let d = dimension_of(&kind).unwrap().clone();
    assert!(near(measure(&d).unwrap(), 25.0));
    assert!(d.definition[1] > 10.0, "stepped out: {:?}", d.definition);
    let r = b.give(Input::Enter);
    assert!(r.ended.is_some());

    let r = b.typed("dco");
    assert_eq!(r.command.as_deref(), Some("dim_continue"));
    b.give(Input::Pick {
        handle: base,
        at: [5.0, 10.0],
    });
    b.typed("18,0");
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert!(near_p(d.p13.unwrap(), [10.0, 0.0]), "{:?}", d.p13);
    assert!(near(measure(&d).unwrap(), 8.0));
    assert!(near(d.definition[1], 10.0), "on the base's line");
    b.give(Input::Enter);
}

/// Dimension Style saves and restores; Dimension Override sets and clears
/// a variable on the dimensions selected.
#[test]
fn dimension_style_and_override() {
    let mut b = Bench::new();
    let first = b.d.tables.current_dim_style;
    let r = b.typed("d");
    assert_eq!(r.command.as_deref(), Some("dim_style"));
    b.option("save");
    finished(&b.typed("Fine"));
    let fine = b.d.tables.current_dim_style;
    assert_ne!(fine, first);
    assert_eq!(b.d.tables.dim_styles.get(fine).unwrap().name, "Fine");

    b.typed_all(&["dli", "0,0", "10,0"]);
    finished(&b.typed("5,5"));
    let (h, kind) = b.last();
    assert_eq!(dimension_of(&kind).unwrap().style, fine);

    let r = b.typed("dov");
    assert_eq!(r.command.as_deref(), Some("dim_override"));
    b.typed("DIMDEC");
    b.typed("3");
    finished(&b.give(Input::Selection { handles: vec![h] }));
    let e = b.d.model.get(h).unwrap();
    assert_eq!(DimVars::of_entity(&b.d, e).unwrap().decimals, 3);
    assert_eq!(overrides(&e.common.attached).len(), 1);

    b.typed("dov");
    b.option("clear");
    finished(&b.give(Input::Selection { handles: vec![h] }));
    let e = b.d.model.get(h).unwrap();
    assert!(overrides(&e.common.attached).is_empty());

    let r = b.typed("dov");
    assert!(r.message.is_none());
    let r = b.typed("NOTAVARIABLE");
    assert!(r.message.is_some(), "no such variable");
}

/// An ordinate measures from the current UCS's origin (mitcad#4745).
#[test]
fn an_ordinate_measures_from_the_ucs_origin() {
    use crate::command::Ucs;
    use crate::ucs::{UcsPlace, UcsSet};

    let mut b = Bench::new();
    let place = UcsPlace::of(&MODEL, None);
    b.d.header_mut()
        .ucs
        .set(&place, UcsSet::unnamed(Ucs::new([10.0, 5.0], 0.0)));
    b.typed("dor");
    b.give(Input::Point { at: [25.0, 8.0] });
    finished(&b.give(Input::Point { at: [25.0, 30.0] }));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert_eq!(d.kind, DimKind::Ordinate);
    assert!(near_p(d.definition, [10.0, 5.0]), "{:?}", d.definition);
    assert!(near(measure(&d).unwrap(), 15.0));
}

/// The ties of a dimension: (point, entity, place), sorted by point.
fn ties(d: &Dimension) -> Vec<(u8, Handle, LinkAt)> {
    let mut out: Vec<(u8, Handle, LinkAt)> =
        d.links.iter().map(|l| (l.point, l.entity, l.at)).collect();
    out.sort_by_key(|t| t.0);
    out
}

/// A box drawn by Rectangle (a closed polyline, mitcad#5346) dimensioned
/// as a user does: between two corners snapped, by its side picked
/// (Linear's Object), between its sides' middles, at an angle between two
/// sides, by an ordinate from a corner and by Continue from a corner.
/// Every one is tied to the box and follows it stretched.
#[test]
fn a_rectangle_is_dimensioned_by_its_corners_and_sides_and_followed() {
    let mut b = Bench::new();
    b.typed_all(&["rec", "0,0"]);
    finished(&b.typed("40,20"));
    let (rect, kind) = b.last();
    assert!(matches!(kind, EntityKind::Polyline(ref p) if p.closed && p.vertices.len() == 4));

    // Two corners snapped.
    b.typed_all(&["dli", "0,0", "40,0"]);
    finished(&b.typed("20,-8"));
    let (corners, kind) = b.last();
    let d = dimension_of(&kind).unwrap().clone();
    assert!(near(measure(&d).unwrap(), 40.0));
    let t = ties(&d);
    assert_eq!(t.len(), 2, "both corners tied: {t:?}");
    assert!(
        t.iter()
            .all(|(_, h, at)| *h == rect && matches!(at, LinkAt::Vertex(_)))
    );

    // Its right side picked: Object, as the command line shows it.
    let r = b.typed("dli");
    let options: Vec<&str> = r
        .prompt
        .as_ref()
        .unwrap()
        .options
        .iter()
        .map(|o| o.id.as_str())
        .collect();
    assert!(options.contains(&"object"), "{options:?}");
    let r = b.option("object");
    assert_eq!(prompt(&r), "Object to dimension");
    let r = b.give(Input::Pick {
        handle: rect,
        at: [40.0, 12.0],
    });
    assert!(r.message.is_none(), "a polyline's side: {:?}", r.message);
    finished(&b.typed("50,10"));
    let (side, kind) = b.last();
    let d = dimension_of(&kind).unwrap().clone();
    assert!(near(measure(&d).unwrap(), 20.0));
    assert!(near(d.rotation, FRAC_PI_2), "vertical");
    assert_eq!(ties(&d).len(), 2);

    // Its width between its sides' middles.
    b.typed_all(&["dli", "0,10", "40,10"]);
    finished(&b.typed("20,30"));
    let (middles, kind) = b.last();
    let d = dimension_of(&kind).unwrap().clone();
    assert!(near(measure(&d).unwrap(), 40.0));
    let t = ties(&d);
    assert_eq!(t.len(), 2, "{t:?}");
    assert!(
        t.iter()
            .all(|(_, h, at)| *h == rect && matches!(at, LinkAt::SegmentMiddle(_)))
    );

    // The angle between two sides.
    b.typed("dan");
    b.give(Input::Pick {
        handle: rect,
        at: [20.0, 0.0],
    });
    let r = b.give(Input::Pick {
        handle: rect,
        at: [40.0, 10.0],
    });
    assert_eq!(prompt(&r), "Dimension arc line location", "{:?}", r.message);
    finished(&b.typed("35,5"));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert!(near(measure(&d).unwrap(), FRAC_PI_2));
    assert_eq!(ties(&d).len(), 4);

    // An ordinate from its top right corner; a corner to the bottom's
    // middle continued to the next corner.
    b.typed_all(&["dor", "40,20"]);
    finished(&b.typed("40,35"));
    let (ordinate, kind) = b.last();
    assert_eq!(ties(dimension_of(&kind).unwrap()).len(), 1);
    b.typed_all(&["dli", "0,0", "20,0"]);
    finished(&b.typed("10,-16"));
    let (half, _) = b.last();
    b.typed("dco");
    b.give(Input::Pick {
        handle: half,
        at: [10.0, -16.0],
    });
    b.typed("40,0");
    let (continued, kind) = b.last();
    let d = dimension_of(&kind).unwrap().clone();
    assert!(near(measure(&d).unwrap(), 20.0));
    assert_eq!(
        ties(&d).len(),
        2,
        "from the middle it starts at to the corner given"
    );
    b.give(Input::Enter);

    // Stretched 10 to the right by its right side's corners.
    b.typed("s");
    b.typed("38,-2");
    b.typed("45,25");
    b.typed("0,0");
    finished(&b.typed("10,0"));
    let measured = |b: &Bench, h: Handle| measure(&b.dimension(h)).unwrap();
    assert!(
        near(measured(&b, corners), 50.0),
        "{}",
        measured(&b, corners)
    );
    assert!(
        near(measured(&b, middles), 50.0),
        "{}",
        measured(&b, middles)
    );
    assert!(near(measured(&b, side), 20.0));
    let d = b.dimension(side);
    assert!(
        near(d.p13.unwrap()[0], 50.0),
        "the side's dimension moved with it: {:?}",
        d.p13
    );
    assert!(
        near(measured(&b, ordinate), 50.0),
        "{}",
        measured(&b, ordinate)
    );
    assert!(near(measured(&b, half), 25.0), "{}", measured(&b, half));
    assert!(
        near(measured(&b, continued), 25.0),
        "{}",
        measured(&b, continued)
    );
}

/// The arc dimension made last: its dimension and its arc's angles.
fn last_arc_dimension(b: &Bench) -> (Handle, crate::ArcDimension) {
    match b.last() {
        (h, EntityKind::ArcDimension(a)) => (h, *a),
        other => panic!("not an arc length dimension: {other:?}"),
    }
}

fn arc_dimension(b: &Bench, h: Handle) -> crate::ArcDimension {
    match &b.d.model.get(h).expect("in the model").kind {
        EntityKind::ArcDimension(a) => (**a).clone(),
        other => panic!("not an arc length dimension: {other:?}"),
    }
}

/// A slot drawn by Polyline (a straight side, a half circle by Arc, a
/// straight side and Close) dimensioned by Radius, Diameter and Arc Length
/// picking its arc segment (mitcad#5350): each is tied to the segment
/// (its center, points on it, its vertices) and follows the polyline
/// stretched, the arc's radius doubled. A straight side is refused in
/// words.
#[test]
fn a_polylines_arc_segment_takes_radius_diameter_and_arc_length() {
    use std::f64::consts::PI;

    let mut b = Bench::new();
    b.typed_all(&["pl", "0,0", "20,0"]);
    b.option("arc");
    b.typed_all(&["20,10"]);
    b.option("line");
    b.typed_all(&["0,10"]);
    finished(&b.option("close"));
    let (pl, kind) = b.last();
    let EntityKind::Polyline(p) = kind else {
        panic!("a polyline: {kind:?}");
    };
    assert!(p.closed && p.vertices.len() == 4, "{p:?}");
    assert!(near(p.vertices[1].bulge, 1.0), "a half circle: {p:?}");

    // Radius: a straight side refused, the arc segment taken.
    let r = b.typed("dra");
    assert_eq!(prompt(&r), "Arc, circle or polyline's arc segment");
    // What a click in the view takes.
    assert_eq!(
        r.prompt.expect("a prompt").types,
        ["ARC", "CIRCLE", "LWPOLYLINE"]
    );
    let r = b.give(Input::Pick {
        handle: pl,
        at: [10.0, 0.0],
    });
    assert_eq!(
        r.message.as_deref(),
        Some("Pick an arc, a circle or a polyline's arc segment.")
    );
    let r = b.give(Input::Pick {
        handle: pl,
        at: [25.0, 5.0],
    });
    assert!(r.message.is_none(), "the arc segment: {:?}", r.message);
    assert_eq!(prompt(&r), "Dimension line location");
    finished(&b.typed("30,0"));
    let (radius, kind) = b.last();
    let d = dimension_of(&kind).unwrap().clone();
    assert_eq!(d.kind, DimKind::Radius);
    assert!(near(measure(&d).unwrap(), 5.0));
    assert!(near_p(d.definition, [20.0, 5.0]), "{:?}", d.definition);
    let t = ties(&d);
    assert_eq!(t.len(), 2, "{t:?}");
    assert_eq!((t[0].0, t[0].1, t[0].2), (10, pl, LinkAt::SegmentCenter(1)));
    assert!(matches!(t[1], (15, h, LinkAt::SegmentOnCurve(1, _)) if h == pl));
    assert!(
        b.d.model
            .get(pl)
            .unwrap()
            .common
            .attached
            .reactors
            .contains(&radius),
        "named among the polyline's reactors"
    );

    // Diameter.
    b.typed("ddi");
    b.give(Input::Pick {
        handle: pl,
        at: [25.0, 5.0],
    });
    finished(&b.typed("32,-2"));
    let (diameter, kind) = b.last();
    let d = dimension_of(&kind).unwrap().clone();
    assert_eq!(d.kind, DimKind::Diameter);
    assert!(near(measure(&d).unwrap(), 10.0));
    let t = ties(&d);
    assert_eq!(t.len(), 2, "{t:?}");
    assert!(
        t.iter()
            .all(|(_, h, at)| *h == pl && matches!(at, LinkAt::SegmentOnCurve(1, _)))
    );

    // Arc Length: a straight side refused, the arc segment from its
    // start vertex to its end vertex.
    let r = b.typed("dar");
    assert_eq!(prompt(&r), "Arc or polyline's arc segment");
    assert_eq!(r.prompt.expect("a prompt").types, ["ARC", "LWPOLYLINE"]);
    let r = b.give(Input::Pick {
        handle: pl,
        at: [10.0, 10.0],
    });
    assert_eq!(
        r.message.as_deref(),
        Some("Pick an arc or a polyline's arc segment.")
    );
    let r = b.give(Input::Pick {
        handle: pl,
        at: [25.0, 5.0],
    });
    assert!(r.message.is_none(), "{:?}", r.message);
    finished(&b.typed("30,5"));
    let (arc, a) = last_arc_dimension(&b);
    assert!(near(measure_arc(&a).unwrap(), 5.0 * PI));
    assert!(near_p(a.dimension.p13.unwrap(), [20.0, 0.0]));
    assert!(near_p(a.dimension.p14.unwrap(), [20.0, 10.0]));
    assert_eq!(
        ties(&a.dimension),
        vec![
            (13, pl, LinkAt::Vertex(1)),
            (14, pl, LinkAt::Vertex(2)),
            (15, pl, LinkAt::SegmentCenter(1)),
        ]
    );

    // Stretched 10 up by its top side: the half circle's chord doubles.
    b.typed("s");
    b.typed("-2,9");
    b.typed("25,12");
    b.typed("0,0");
    finished(&b.typed("0,10"));
    let d = b.dimension(radius);
    assert!(near(measure(&d).unwrap(), 10.0), "{:?}", measure(&d));
    assert!(near_p(d.definition, [20.0, 10.0]), "{:?}", d.definition);
    let d = b.dimension(diameter);
    assert!(near(measure(&d).unwrap(), 20.0), "{:?}", measure(&d));
    let (p, q) = (d.p15.unwrap(), d.definition);
    let middle = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    assert!(near_p(middle, [20.0, 10.0]), "{middle:?}");
    let a = arc_dimension(&b, arc);
    assert!(
        near(measure_arc(&a).unwrap(), 10.0 * PI),
        "{:?}",
        measure_arc(&a)
    );
    assert!(near_p(a.dimension.p14.unwrap(), [20.0, 20.0]));
    assert!(near_p(a.dimension.p15.unwrap(), [20.0, 10.0]));
}

/// A clockwise arc segment (a negative bulge): Arc Length runs from its
/// end vertex to its start vertex and follows the segment's end moved; a
/// radius on it converts into a constraint on the segment (mitcad#5350).
#[test]
fn a_clockwise_arc_segment_is_measured_and_converted() {
    use std::f64::consts::PI;

    use crate::entity::{Polyline, Vertex};

    let mut b = Bench::new();
    let pl = add(
        &mut b.d,
        EntityKind::Polyline(Polyline::new(
            vec![
                Vertex {
                    bulge: -1.0,
                    ..Vertex::at([100.0, 0.0])
                },
                Vertex::at([100.0, 10.0]),
            ],
            false,
        )),
    );
    b.typed("dar");
    let r = b.give(Input::Pick {
        handle: pl,
        at: [95.0, 5.0],
    });
    assert!(r.message.is_none(), "{:?}", r.message);
    finished(&b.typed("90,5"));
    let (arc, a) = last_arc_dimension(&b);
    assert!(near(measure_arc(&a).unwrap(), 5.0 * PI));
    assert_eq!(
        ties(&a.dimension),
        vec![
            (13, pl, LinkAt::Vertex(1)),
            (14, pl, LinkAt::Vertex(0)),
            (15, pl, LinkAt::SegmentCenter(0)),
        ]
    );

    b.typed("s");
    b.typed("98,8");
    b.typed("102,12");
    b.typed("0,0");
    finished(&b.typed("0,10"));
    let a = arc_dimension(&b, arc);
    assert!(
        near(measure_arc(&a).unwrap(), 10.0 * PI),
        "{:?}",
        measure_arc(&a)
    );
    assert!(near_p(a.dimension.p13.unwrap(), [100.0, 20.0]));

    // A radius on the segment becomes a radius constraint on it.
    b.typed("dra");
    b.give(Input::Pick {
        handle: pl,
        at: [90.0, 10.0],
    });
    finished(&b.typed("80,10"));
    let (radius, kind) = b.last();
    assert!(near(measure(dimension_of(&kind).unwrap()).unwrap(), 10.0));
    let none = std::collections::BTreeMap::<String, mitcad_expr::Quantity>::new();
    let c = crate::constraint::from_dimension(&mut b.d, &MODEL, radius, &none)
        .expect("a radius on a polyline's arc segment converts");
    let c = b.d.constraints.get(c).expect("the constraint");
    assert_eq!(c.kind, crate::constraint::Kind::Radius);
    assert_eq!(
        c.refs,
        vec![crate::constraint::Ref::new(
            pl,
            crate::constraint::Part::Segment(0)
        )]
    );
    assert!(near(c.dimensional.as_ref().unwrap().value, 10.0));
}

/// mitcad#5562: where a click at a point step that takes an object too
/// takes the object (`object_at`, as `drafting_snap` asks it): away from
/// any object snap point near the pointer, within a pick's reach of an
/// object of the step's types; a point snapped near the pointer, the
/// object snaps off, or nothing of those types there give the point.
#[test]
fn a_click_takes_the_object_away_from_snap_points() {
    use crate::command::Ucs;
    use crate::command::pick::object_at;
    use crate::snap::{SnapAsk, SnapSettings, snap};

    let mut d = Drafting::new();
    let l = line(&mut d, [0.0, 0.0], [40.0, 0.0]);
    let a = add(
        &mut d,
        EntityKind::Arc(Arc {
            center: [100.0, 0.0],
            radius: 20.0,
            start_angle: 0.0,
            end_angle: FRAC_PI_2,
        }),
    );
    let types = ["LINE", "ARC", "LWPOLYLINE"];
    let settings = SnapSettings::default();
    let aperture = 2.0;
    let object = |d: &Drafting, at: P2, settings: &SnapSettings, on: bool, types: &[&str]| {
        let snapped = snap(
            &d.model,
            &SnapAsk {
                cursor: at,
                aperture,
                base: None,
                only: None,
                acquired: &[],
                ucs: Ucs::WORLD,
                settings,
            },
        );
        object_at(d, &MODEL, &snapped, at, aperture, types, on)
    };
    // The line's middle part: the line.
    assert_eq!(object(&d, [17.0, 0.4], &settings, true, &types), Some(l));
    // Near its end the endpoint snap holds: the point.
    assert_eq!(object(&d, [0.6, 0.3], &settings, true, &types), None);
    // On the arc's curve the centre snap may hold, far from the pointer:
    // the arc.
    let t = 0.6f64;
    let on_arc = [100.0 + 20.0 * t.cos(), 20.0 * t.sin()];
    assert_eq!(object(&d, on_arc, &settings, true, &types), Some(a));
    // Too far from anything: none.
    assert_eq!(object(&d, [20.0, 5.0], &settings, true, &types), None);
    // The object snaps off (or an override typed): the point.
    assert_eq!(object(&d, [17.0, 0.4], &settings, false, &types), None);
    // A step that takes no object: none.
    assert_eq!(object(&d, [17.0, 0.4], &settings, true, &[]), None);
    // Other types only: none.
    assert_eq!(object(&d, [17.0, 0.4], &settings, true, &["CIRCLE"]), None);
}
