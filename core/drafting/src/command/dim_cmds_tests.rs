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

#[test]
fn the_dimension_commands_are_registered_with_their_aliases() {
    let registry = Registry::standard();
    for (alias, id) in [
        ("dli", "dim_linear"),
        ("dal", "dim_aligned"),
        ("dan", "dim_angular"),
        ("dra", "dim_radius"),
        ("ddi", "dim_diameter"),
        ("dor", "dim_ordinate"),
        ("dba", "dim_baseline"),
        ("dco", "dim_continue"),
        ("dar", "dim_arc"),
        ("d", "dim_style"),
        ("dov", "dim_override"),
    ] {
        assert_eq!(registry.find(alias).map(|d| d.id), Some(id), "{alias}");
    }
}

/// Linear on a line's ends: tied to them, it follows the line moved and
/// stretched.
#[test]
fn a_linear_dimension_follows_its_line_moved_and_stretched() {
    let mut b = Bench::new();
    let l = line(&mut b.d, [0.0, 0.0], [10.0, 0.0]);
    let r = b.typed("dli");
    assert_eq!(r.command.as_deref(), Some("dim_linear"));
    assert_eq!(prompt(&r), "First extension line origin or pick an object");
    b.typed_all(&["0,0", "10,0"]);
    let r = b.typed("5,8");
    finished(&r);
    let (h, kind) = b.last();
    let d = dimension_of(&kind).unwrap().clone();
    assert_eq!(d.kind, DimKind::Linear);
    assert!(near(d.rotation, 0.0));
    assert_eq!(d.measurement, Some(10.0));
    assert_eq!(d.links.len(), 2);
    assert!(d.links.iter().all(|k| k.entity == l));
    assert!(
        b.d.model
            .get(l)
            .unwrap()
            .common
            .attached
            .reactors
            .contains(&h),
        "named among the line's reactors"
    );

    // Moved: its points with the line's ends, its line along.
    b.typed("m");
    b.give(Input::Selection { handles: vec![l] });
    b.typed("0,0");
    finished(&b.typed("0,5"));
    let d = b.dimension(h);
    assert!(near_p(d.p13.unwrap(), [0.0, 5.0]), "{:?}", d.p13);
    assert!(near_p(d.p14.unwrap(), [10.0, 5.0]), "{:?}", d.p14);
    assert!(near(d.definition[1], 13.0), "{:?}", d.definition);
    assert!(near(measure(&d).unwrap(), 10.0));

    // Stretched: its second point with the line's end.
    b.typed("s");
    b.typed("8,4");
    b.typed("12,6");
    b.typed("0,0");
    finished(&b.typed("5,0"));
    let d = b.dimension(h);
    assert!(near_p(d.p14.unwrap(), [15.0, 5.0]), "{:?}", d.p14);
    assert!(near(measure(&d).unwrap(), 15.0));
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

/// Dimension Style sets a variable of the current style by its option
/// Variable, the variable's DXF name and then its value (mitcad#5031), as
/// one undo step: the style's dimensions are drawn with it, one with an
/// override of it keeps its own; a value the variable cannot take is
/// refused, the step kept. A variable's name typed in place of a style's
/// goes on to its value too.
#[test]
fn dimension_style_sets_a_variable_of_the_current_style() {
    let mut b = Bench::new();
    let style = b.d.tables.current_dim_style;
    b.typed_all(&["dli", "0,0", "10,0"]);
    finished(&b.typed("5,5"));
    let (plain, _) = b.last();
    b.typed_all(&["dli", "0,20", "10,20"]);
    finished(&b.typed("5,25"));
    let (own, _) = b.last();
    b.typed_all(&["dov", "DIMTXT", "5"]);
    finished(&b.give(Input::Selection { handles: vec![own] }));

    let r = b.typed("d");
    let options: Vec<&str> = r.prompt.as_ref().map_or(Vec::new(), |p| {
        p.options.iter().map(|o| o.name.as_str()).collect()
    });
    assert_eq!(options, ["Save", "Variable"]);
    let r = b.typed("variable");
    assert!(r.message.is_none(), "{:?}", r.message);
    assert_eq!(prompt(&r), "Dimension variable to set");
    let r = b.typed("dimtxt");
    assert!(r.message.is_none(), "{:?}", r.message);
    assert_eq!(prompt(&r), "Its value");
    let default = r.prompt.as_ref().and_then(|p| p.default.clone());
    let own_height = b.d.tables.dim_styles.get(style).unwrap().text_height;
    assert_eq!(
        default.and_then(|t| t.parse::<f64>().ok()),
        Some(own_height),
        "the style's own value as the default"
    );
    finished(&b.typed("3.5"));
    assert_eq!(b.d.tables.current_dim_style, style, "still current");
    let height = |b: &Bench, h: Handle| {
        let e = b.d.model.get(h).unwrap();
        DimVars::of_entity(&b.d, e).unwrap().text_height
    };
    assert!(near(height(&b, plain), 3.5));
    assert!(near(height(&b, own), 5.0));

    // A tolerance by variables the style has no field for: by the
    // option's link, its typed name, and the variable's name alone.
    b.typed("d");
    b.option("variable");
    b.typed("DIMTOL");
    finished(&b.typed("1"));
    b.typed_all(&["d", "Variable", "DIMTP"]);
    finished(&b.typed("0.1"));
    b.typed_all(&["d", "DIMTM"]);
    finished(&b.typed("0.1"));
    let e = b.d.model.get(plain).unwrap();
    let vars = DimVars::of_entity(&b.d, e).unwrap();
    assert!(vars.tolerance && near(vars.plus, 0.1) && near(vars.minus, 0.1));

    // DIMTXT 0 is refused; the value's step stays.
    b.typed_all(&["d", "DIMTXT"]);
    let r = b.typed("0");
    assert!(r.message.is_some(), "DIMTXT 0 refused");
    assert_eq!(prompt(&r), "Its value");
    b.give(Input::Cancel);
    assert!(near(
        b.d.tables.dim_styles.get(style).unwrap().text_height,
        3.5
    ));

    // A name that is neither a style nor a variable is refused.
    b.typed("d");
    let r = b.typed("Nothing");
    assert!(r.message.is_some(), "no such style or variable");
    b.give(Input::Cancel);

    // Variable takes no style's name: refused, its step kept.
    b.typed_all(&["d", "variable"]);
    let r = b.typed("Standard");
    assert!(r.message.is_some(), "no such variable");
    assert_eq!(prompt(&r), "Dimension variable to set");
    b.give(Input::Cancel);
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

/// The same box of four lines and of a closed polyline drawn segment by
/// segment: corners snapped and sides picked tie the dimensions, which
/// follow the box stretched (mitcad#5346).
#[test]
fn boxes_of_lines_and_of_a_polyline_are_dimensioned_and_followed() {
    let mut b = Bench::new();
    let bottom = line(&mut b.d, [0.0, 0.0], [30.0, 0.0]);
    line(&mut b.d, [30.0, 0.0], [30.0, 15.0]);
    line(&mut b.d, [30.0, 15.0], [0.0, 15.0]);
    line(&mut b.d, [0.0, 15.0], [0.0, 0.0]);
    b.typed_all(&["dli", "0,0", "30,15"]);
    finished(&b.typed("15,-6"));
    let (lines_dim, kind) = b.last();
    assert_eq!(ties(dimension_of(&kind).unwrap()).len(), 2);
    b.typed("dal");
    b.give(Input::Enter);
    b.give(Input::Pick {
        handle: bottom,
        at: [10.0, 0.0],
    });
    finished(&b.typed("10,-12"));
    let (aligned, _) = b.last();
    b.typed("s");
    b.typed("28,-2");
    b.typed("35,20");
    b.typed("0,0");
    finished(&b.typed("5,0"));
    assert!(near(measure(&b.dimension(lines_dim)).unwrap(), 35.0));
    assert!(near(measure(&b.dimension(aligned)).unwrap(), 35.0));

    let mut b = Bench::new();
    b.typed_all(&["pl", "0,0", "30,0", "30,15", "0,15"]);
    finished(&b.option("close"));
    let (pl, kind) = b.last();
    assert!(matches!(kind, EntityKind::Polyline(ref p) if p.closed));
    b.typed_all(&["dli", "30,0", "30,15"]);
    finished(&b.typed("40,7"));
    let (right, kind) = b.last();
    assert!(
        ties(dimension_of(&kind).unwrap())
            .iter()
            .all(|(_, h, _)| *h == pl)
    );
    // The closing side (from the last vertex back to the first) picked.
    b.typed("dli");
    b.give(Input::Enter);
    let r = b.give(Input::Pick {
        handle: pl,
        at: [0.0, 5.0],
    });
    assert!(r.message.is_none(), "{:?}", r.message);
    finished(&b.typed("-10,7"));
    let (closing, kind) = b.last();
    assert!(near(measure(dimension_of(&kind).unwrap()).unwrap(), 15.0));
    b.typed("s");
    b.typed("-2,13");
    b.typed("35,20");
    b.typed("0,0");
    finished(&b.typed("0,5"));
    assert!(near(measure(&b.dimension(right)).unwrap(), 20.0));
    assert!(near(measure(&b.dimension(closing)).unwrap(), 20.0));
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

/// mitcad#5351: a box's sides that have dimensions already, picked again
/// for Angular. The dimensions' boxes lie over the sides, but each pick
/// step names what it takes (its prompt's `types`), and the pick takes
/// the side: a pick given on the side's dimension (as a click finds it
/// first) and coordinates typed on the bottom under its dimension.
#[test]
fn a_dimensioned_side_is_picked_again_for_an_angular_dimension() {
    let mut b = Bench::new();
    b.typed_all(&["rec", "0,0"]);
    finished(&b.typed("40,20"));
    let (rect, _) = b.last();
    b.typed_all(&["dli", "40,0", "40,20"]);
    finished(&b.typed("48,10"));
    let (side, _) = b.last();
    b.typed_all(&["dli", "0,0", "40,0"]);
    finished(&b.typed("20,-8"));
    let (bottom, _) = b.last();

    let r = b.typed("dan");
    assert_eq!(prompt(&r), "Arc, circle or line");
    assert_eq!(
        r.prompt.as_ref().unwrap().types,
        ["ARC", "CIRCLE", "LINE", "LWPOLYLINE"]
    );
    let r = b.give(Input::Pick {
        handle: side,
        at: [40.0, 10.0],
    });
    assert_eq!(prompt(&r), "Second line", "{:?}", r.message);
    assert_eq!(r.prompt.as_ref().unwrap().types, ["LINE", "LWPOLYLINE"]);
    let r = b.typed("20,0");
    assert_eq!(prompt(&r), "Dimension arc line location", "{:?}", r.message);
    finished(&b.typed("35,5"));
    let (angular, kind) = b.last();
    let d = dimension_of(&kind).unwrap().clone();
    assert_eq!(d.kind, DimKind::Angular);
    assert!(near(measure(&d).unwrap(), FRAC_PI_2));
    let t = ties(&d);
    assert_eq!(t.len(), 4, "{t:?}");
    assert!(t.iter().all(|(_, h, _)| *h == rect), "{t:?}");
    // The dimensions picked over stay as they were.
    assert!(near(measure(&b.dimension(side)).unwrap(), 20.0));
    assert!(near(measure(&b.dimension(bottom)).unwrap(), 40.0));

    // A step that asks for a dimension still takes one in its box:
    // Continue's base.
    let r = b.typed("dco");
    assert_eq!(r.prompt.as_ref().unwrap().types, ["DIMENSION"]);
    let r = b.give(Input::Pick {
        handle: bottom,
        at: [20.0, -4.0],
    });
    assert!(r.message.is_none(), "{:?}", r.message);
    assert_eq!(prompt(&r), "Second extension line origin");
    assert_eq!(b.last().0, angular, "nothing made yet");
}

/// mitcad#5562: Linear's and Aligned's first extension line origin takes
/// the object clicked away from a snap point (the view's click gives it as
/// a pick there): its ends become the origins and the dimension line's
/// location is asked at once. A line's middle gives its length; a box's
/// side drawn by Rectangle its side's; an arc its chord (Linear: across,
/// Aligned: along). A point clicked (an end snapped) and coordinates typed
/// stay points; Enter and Object still ask for the object.
#[test]
fn a_click_on_a_line_at_the_first_origin_dimensions_it() {
    let mut b = Bench::new();
    let l = line(&mut b.d, [0.0, 0.0], [30.0, 0.0]);
    let r = b.typed("dli");
    assert_eq!(prompt(&r), "First extension line origin or pick an object");
    let p = r.prompt.as_ref().unwrap();
    assert_eq!(p.ask, Ask::Point);
    assert_eq!(p.types, ["LINE", "ARC", "LWPOLYLINE"]);
    assert!(
        p.options.iter().any(|o| o.id == "object"),
        "{:?}",
        p.options
    );

    // The line's middle clicked: straight to its place.
    let r = b.give(Input::Pick {
        handle: l,
        at: [12.0, 0.0],
    });
    assert!(r.message.is_none(), "{:?}", r.message);
    assert_eq!(prompt(&r), "Dimension line location");
    finished(&b.typed("15,8"));
    let (h, kind) = b.last();
    let d = dimension_of(&kind).unwrap().clone();
    assert_eq!(d.kind, DimKind::Linear);
    assert!(near(measure(&d).unwrap(), 30.0));
    let t = ties(&d);
    assert_eq!(t.len(), 2, "{t:?}");
    assert!(t.iter().all(|(_, e, _)| *e == l), "{t:?}");
    assert!(b.d.model.contains(h));

    // A point clicked on its end (as the snap gives it) stays a point.
    b.typed("dli");
    let r = b.give(Input::Point { at: [0.0, 0.0] });
    assert_eq!(
        prompt(&r),
        "Second extension line origin",
        "{:?}",
        r.message
    );
    b.give(Input::Cancel);
    // Coordinates typed on the line's middle: a point too.
    b.typed("dli");
    let r = b.typed("12,0");
    assert_eq!(
        prompt(&r),
        "Second extension line origin",
        "{:?}",
        r.message
    );
    b.give(Input::Cancel);
    // Enter, then the object picked, as before.
    b.typed("dal");
    let r = b.give(Input::Enter);
    assert_eq!(prompt(&r), "Object to dimension");
    let r = b.give(Input::Pick {
        handle: l,
        at: [20.0, 0.0],
    });
    assert_eq!(prompt(&r), "Dimension line location", "{:?}", r.message);
    finished(&b.typed("20,-6"));
    assert!(near(
        measure(dimension_of(&b.last().1).unwrap()).unwrap(),
        30.0
    ));

    // A rectangle's right side clicked: the side's length, tied to it.
    let mut b = Bench::new();
    b.typed_all(&["rec", "0,0"]);
    finished(&b.typed("40,20"));
    let (rect, _) = b.last();
    b.typed("dli");
    let r = b.give(Input::Pick {
        handle: rect,
        at: [40.0, 7.0],
    });
    assert_eq!(prompt(&r), "Dimension line location", "{:?}", r.message);
    finished(&b.typed("50,10"));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert!(near(measure(&d).unwrap(), 20.0));
    assert!(near(d.rotation, FRAC_PI_2), "vertical");
    let t = ties(&d);
    assert_eq!(t.len(), 2, "{t:?}");
    assert!(
        t.iter()
            .all(|(_, h, at)| *h == rect && matches!(at, LinkAt::Vertex(_))),
        "{t:?}"
    );
    // Its top side with Aligned.
    b.typed("dal");
    let r = b.give(Input::Pick {
        handle: rect,
        at: [13.0, 20.0],
    });
    assert_eq!(prompt(&r), "Dimension line location", "{:?}", r.message);
    finished(&b.typed("20,28"));
    assert!(near(
        measure(dimension_of(&b.last().1).unwrap()).unwrap(),
        40.0
    ));

    // A quarter arc: Linear across its chord, Aligned along it.
    let mut b = Bench::new();
    let a = add(
        &mut b.d,
        EntityKind::Arc(Arc {
            center: [0.0, 0.0],
            radius: 10.0,
            start_angle: 0.0,
            end_angle: FRAC_PI_2,
        }),
    );
    let on = [10.0 * (0.3f64).cos(), 10.0 * (0.3f64).sin()];
    b.typed("dli");
    let r = b.give(Input::Pick { handle: a, at: on });
    assert_eq!(prompt(&r), "Dimension line location", "{:?}", r.message);
    finished(&b.typed("5,15"));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert!(near(d.rotation, 0.0), "placed above: horizontal");
    assert!(near(measure(&d).unwrap(), 10.0));
    b.typed("dal");
    b.give(Input::Pick { handle: a, at: on });
    finished(&b.typed("12,12"));
    let d = dimension_of(&b.last().1).unwrap().clone();
    assert!(near(measure(&d).unwrap(), 200.0f64.sqrt()), "the chord");

    // A circle is no object of Linear's: refused in words, the step stays.
    let c = add(
        &mut b.d,
        EntityKind::Circle(Circle {
            center: [50.0, 0.0],
            radius: 5.0,
        }),
    );
    let r = b.typed("dli");
    let first = prompt(&r).to_string();
    let r = b.give(Input::Pick {
        handle: c,
        at: [55.0, 0.0],
    });
    assert!(r.message.is_some(), "a circle refused");
    assert_eq!(prompt(&r), first);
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

/// mitcad#5562: the live preview at Linear's first origin with the object
/// under the pointer given: the step takes it (the dimension line's place
/// comes next, nothing drawn yet) and the preview names what a click
/// picks, a polyline's side alone, to highlight it.
#[test]
fn the_object_under_the_pointer_is_previewed_as_picked() {
    let mut b = Bench::new();
    b.typed_all(&["rec", "0,0"]);
    finished(&b.typed("40,20"));
    let (rect, _) = b.last();
    b.typed("dli");
    let p = b.cl.preview(&b.d, &MODEL, [40.0, 7.0], Some(rect));
    assert!(p.previewed(), "{:?}", p.message);
    assert!(p.added.is_empty(), "nothing drawn before its place");
    let (h, holding) = p.picked.expect("the side picked");
    assert_eq!(h, rect);
    let EntityKind::Polyline(side) = &holding.model.get(rect).unwrap().kind else {
        panic!("a polyline");
    };
    assert_eq!(side.vertices.len(), 2, "the side alone");
    assert!(!side.closed);
    let ends: Vec<P2> = side.vertices.iter().map(|v| v.at).collect();
    assert!(
        ends.iter().any(|e| near_p(*e, [40.0, 0.0]))
            && ends.iter().any(|e| near_p(*e, [40.0, 20.0])),
        "{ends:?}"
    );
    // The drawing itself keeps its rectangle.
    let EntityKind::Polyline(whole) = &b.d.model.get(rect).unwrap().kind else {
        panic!("a polyline");
    };
    assert_eq!(whole.vertices.len(), 4);
    // Without an object under the pointer: the point, nothing picked.
    let p = b.cl.preview(&b.d, &MODEL, [40.0, 7.0], None);
    assert!(p.picked.is_none());
    // The command line is as it was: a click still gives the object.
    let r = b.give(Input::Pick {
        handle: rect,
        at: [40.0, 7.0],
    });
    assert_eq!(prompt(&r), "Dimension line location", "{:?}", r.message);
}
