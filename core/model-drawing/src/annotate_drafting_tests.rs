// SPDX-License-Identifier: MIT
//! Tests of the sheets' dimension drawing for the 2D drafting
//! (mitcad#4745): a drafting dimension at 1:1 is drawn as the same
//! dimension of a sheet's view at 1:1, line for line; at DIMSCALE 50 as
//! the 1:1 one grown fifty times; each kind is drawn; the drafting draws
//! through it once installed.

use mitcad_model::drafting::dimension::{layout, make};
use mitcad_model::drafting::entity::{Common, Entity, EntityKind};
use mitcad_model::drafting::handle::Handle;
use mitcad_model::drafting::space::{Drafting, SpaceId};

use super::*;
use crate::annotate::placed_at;

fn value(text: &str) -> DimValue {
    DimValue {
        main: text.to_string(),
        upper: None,
        lower: None,
        after: String::new(),
    }
}

fn input(shape: DimShape, paper_per_unit: f64) -> DimInput {
    DimInput {
        shape,
        value: value("40"),
        paper_per_unit,
        text_height: 3.5,
        extension_gap: 1.0,
        // The sheets' own sizes, so that a 1:1 dimension is a sheet's.
        arrow_size: ARROW_LENGTH,
        text_gap: TEXT_GAP,
        extension_beyond: EXTENSION_BEYOND,
        oblique: 0.0,
        horizontal_text: false,
        comma: false,
        text_at: None,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * (1.0 + a.abs().max(b.abs()))
}

fn near_p(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

/// The same lines, arcs, arrowheads and texts, `k` times the size.
fn same_picture(a: &Drawn, b: &Drawn, k: f64) {
    assert_eq!(a.lines.len(), b.lines.len(), "lines");
    for (x, y) in a.lines.iter().zip(&b.lines) {
        assert!(
            near_p(mul2(x[0], k), y[0]) && near_p(mul2(x[1], k), y[1]),
            "{x:?} {y:?}"
        );
    }
    assert_eq!(a.arcs.len(), b.arcs.len(), "arcs");
    assert_eq!(a.fills.len(), b.fills.len(), "arrowheads");
    for (x, y) in a.fills.iter().zip(&b.fills) {
        for (p, q) in x.iter().zip(y) {
            assert!(near_p(mul2(*p, k), *q), "{p:?} {q:?}");
        }
    }
    assert_eq!(a.texts.len(), b.texts.len(), "texts");
    for (x, y) in a.texts.iter().zip(&b.texts) {
        assert_eq!(x.text, y.text);
        assert!(near_p(mul2(x.at, k), y.at), "{:?} {:?}", x.at, y.at);
        assert!(near(x.height * k, y.height));
        assert!(near(x.angle, y.angle));
    }
}

/// A linear dimension of the drafting at 1:1 is the sheet's linear
/// dimension of a 1:1 view through the same points, line for line.
#[test]
fn a_drafting_dimension_at_one_to_one_looks_as_a_sheet_s() {
    let shape = DimShape::Linear {
        a: [0.0, 0.0],
        b: [40.0, 0.0],
        line_at: [20.0, 10.0],
        angle: 0.0,
    };
    let drafting = lay_out_drafting(&input(shape, 1.0)).expect("laid out");

    let map = ViewMap::new(1.0, [0.0, 0.0], [0.0, 0.0]);
    let frame = Frame {
        map: &map,
        view_box: Bounds::empty(),
        text: 3.5,
        standard: Standard::Iso,
        separator: DecimalSeparator::Point,
        extension_gap: 1.0,
        marks: &[],
    };
    let mut annotation = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
    annotation.along = Some(Along::Horizontal);
    let seen = [Seen::Point([0.0, 0.0]), Seen::Point([40.0, 0.0])];
    // Placed through the same point.
    placed_at(&mut annotation, &seen, &frame, [20.0, 10.0]);
    let words = ValueText {
        text: "40".to_string(),
        main: "40".to_string(),
        ..ValueText::default()
    };
    let sheet = lay_out(&annotation, &seen, &frame, Some(&words), &[]).unwrap();
    same_picture(&drafting, &drawn_of(&sheet.group, 1.0), 1.0);
    assert!(!drafting.lines.is_empty() && drafting.fills.len() == 2);
    assert!(drafting.texts.iter().any(|t| t.text == "40"));
}

/// At DIMSCALE 50 (a fiftieth of a paper millimetre to a unit) the same
/// dimension is drawn fifty times the size.
#[test]
fn at_a_fiftieth_it_is_fifty_times_the_size() {
    let shape = |k: f64| DimShape::Linear {
        a: [0.0, 0.0],
        b: [40.0 * k, 0.0],
        line_at: [20.0 * k, 10.0 * k],
        angle: 0.0,
    };
    let one = lay_out_drafting(&input(shape(1.0), 1.0)).unwrap();
    let fifty = lay_out_drafting(&input(shape(50.0), 1.0 / 50.0)).unwrap();
    same_picture(&one, &fifty, 50.0);
}

/// Every kind is drawn, under ISO and with its texts horizontal.
#[test]
fn every_kind_is_drawn() {
    let shapes = [
        DimShape::Linear {
            a: [0.0, 0.0],
            b: [30.0, 40.0],
            line_at: [-10.0, 10.0],
            angle: (40.0f64).atan2(30.0),
        },
        DimShape::Angular {
            first: [[0.0, 0.0], [10.0, 0.0]],
            second: [[0.0, 0.0], [10.0, 10.0]],
            arc_at: [8.0, 3.0],
        },
        DimShape::Round {
            center: [0.0, 0.0],
            radius: 10.0,
            diameter: true,
        },
        DimShape::Round {
            center: [0.0, 0.0],
            radius: 10.0,
            diameter: false,
        },
        DimShape::Ordinate {
            origin: [0.0, 0.0],
            feature: [12.0, 5.0],
            leader_end: [12.0, 30.0],
            x: true,
        },
        DimShape::ArcLength {
            center: [0.0, 0.0],
            from: [10.0, 0.0],
            to: [0.0, 10.0],
            arc_at: [9.0, 9.0],
        },
    ];
    for horizontal in [false, true] {
        for shape in &shapes {
            let mut i = input(shape.clone(), 1.0);
            i.horizontal_text = horizontal;
            if matches!(shape, DimShape::Round { .. }) {
                i.text_at = Some([20.0, 8.0]);
            }
            let drawn = lay_out_drafting(&i).unwrap_or_else(|| panic!("{shape:?}"));
            assert!(!drawn.texts.is_empty(), "{shape:?} without its value");
            assert!(
                !drawn.lines.is_empty() || !drawn.arcs.is_empty(),
                "{shape:?} without lines"
            );
        }
    }
    // An arc length's arc and arrows.
    let arc = lay_out_drafting(&input(shapes[5].clone(), 1.0)).unwrap();
    assert_eq!(arc.arcs.len(), 1);
    assert!(near(arc.arcs[0].radius, 9.0 * 2f64.sqrt()));
    assert_eq!(arc.fills.len(), 2);
    // Parallel lines make no angle.
    let parallel = DimShape::Angular {
        first: [[0.0, 0.0], [10.0, 0.0]],
        second: [[0.0, 5.0], [10.0, 5.0]],
        arc_at: [5.0, 3.0],
    };
    assert!(lay_out_drafting(&input(parallel, 1.0)).is_none());
}

/// Installed, it draws the drafting's dimensions: a new one, which has
/// no block, with its value as its style writes it.
#[test]
fn installed_it_draws_the_drafting_s_dimensions() {
    install();
    let d = Drafting::new();
    let style = d.tables.current_dim_style;
    let dim = make::linear([0.0, 0.0], [25.0, 0.0], [12.5, 8.0], Some(0.0), style);
    let e = Entity::new(
        Handle(0x100),
        Common::on(d.tables.current_layer),
        EntityKind::Dimension(Box::new(dim)),
    );
    let drawn = layout::drawn(&d, &SpaceId::Model, &e, None).expect("drawn");
    assert!(
        drawn.texts.iter().any(|t| t.text == "25"),
        "{:?}",
        drawn.texts
    );
    assert!(drawn.bounds().is_some());
    assert!(!drawn.entities(d.tables.current_text_style).is_empty());
}

fn linear_40() -> DimShape {
    DimShape::Linear {
        a: [0.0, 0.0],
        b: [40.0, 0.0],
        line_at: [20.0, 10.0],
        angle: 0.0,
    }
}

/// An arrowhead's length along its line: its points' greatest distance
/// apart.
fn arrow_length_of(fill: &[P2]) -> f64 {
    let mut most = 0.0f64;
    for p in fill {
        for q in fill {
            most = most.max(len2(sub2(*p, *q)));
        }
    }
    most
}

/// How high its lines reach.
fn top(drawn: &Drawn) -> f64 {
    drawn
        .lines
        .iter()
        .flatten()
        .map(|p| p[1])
        .fold(f64::MIN, f64::max)
}

/// DIMASZ, DIMGAP and DIMEXE size its arrows, its text's gap off its
/// line and its extension lines' run past it (mitcad#4745); the sheets'
/// sizes come back after.
#[test]
fn the_style_s_sizes_drive_arrows_gap_and_extensions() {
    let plain = lay_out_drafting(&input(linear_40(), 1.0)).unwrap();
    let mut big = input(linear_40(), 1.0);
    big.arrow_size = 6.0;
    big.text_gap = 3.0;
    big.extension_beyond = 5.0;
    let sized = lay_out_drafting(&big).unwrap();
    assert_eq!(sized.fills.len(), 2);
    for (a, b) in plain.fills.iter().zip(&sized.fills) {
        let (a, b) = (arrow_length_of(a), arrow_length_of(b));
        assert!(near(b / a, 2.0), "{a} {b}");
    }
    // The extension lines run 5 past the line at 10, not 2.
    assert!(
        near(top(&plain), 10.0 + EXTENSION_BEYOND),
        "{}",
        top(&plain)
    );
    assert!(near(top(&sized), 15.0), "{}", top(&sized));
    // The text 3 off its line, not 1.
    let rise = |d: &Drawn| d.texts[0].at[1];
    assert!(near(rise(&sized) - rise(&plain), 2.0));
    // Laid out again with the sheet's sizes.
    let again = lay_out_drafting(&input(linear_40(), 1.0)).unwrap();
    same_picture(&plain, &again, 1.0);
}

/// An oblique linear dimension (DXF 52) has its extension lines at its
/// angle, its line between where they cross it.
#[test]
fn an_oblique_dimension_slants_its_extension_lines() {
    let mut i = input(linear_40(), 1.0);
    i.oblique = std::f64::consts::FRAC_PI_3;
    let drawn = lay_out_drafting(&i).unwrap();
    let e = [i.oblique.cos(), i.oblique.sin()];
    let slanted: Vec<_> = drawn
        .lines
        .iter()
        .filter(|[p, q]| {
            let v = sub2(*q, *p);
            len2(v) > 1e-9 && (v[0] * e[1] - v[1] * e[0]).abs() < 1e-9 * len2(v)
        })
        .collect();
    assert_eq!(slanted.len(), 2, "{:?}", drawn.lines);
    // Along x per unit up: cot 60 degrees.
    let k = 1.0 / 3f64.sqrt();
    let level: Vec<_> = drawn
        .lines
        .iter()
        .filter(|[p, q]| near(p[1], 10.0) && near(q[1], 10.0))
        .flat_map(|l| [l[0][0], l[1][0]])
        .collect();
    assert!(!level.is_empty());
    let low = level.iter().copied().fold(f64::MAX, f64::min);
    let high = level.iter().copied().fold(f64::MIN, f64::max);
    assert!(near(low, 10.0 * k), "{low}");
    assert!(near(high, 40.0 + 10.0 * k), "{high}");
    // The arrows at the feet moved with them.
    for fill in &drawn.fills {
        assert!(
            fill.iter()
                .all(|p| p[0] > 10.0 * k - 1e-9 && p[0] < 40.0 + 10.0 * k + 1e-9)
        );
    }
}

/// A text moved from its place on an angle and an ordinate is drawn with
/// its middle where it was moved to (mitcad#4745).
#[test]
fn moved_texts_of_angles_and_ordinates_go_where_moved() {
    let shapes = [
        DimShape::Angular {
            first: [[0.0, 0.0], [10.0, 0.0]],
            second: [[0.0, 0.0], [10.0, 10.0]],
            arc_at: [8.0, 3.0],
        },
        DimShape::Ordinate {
            origin: [0.0, 0.0],
            feature: [12.0, 5.0],
            leader_end: [12.0, 30.0],
            x: true,
        },
    ];
    for shape in shapes {
        for horizontal in [false, true] {
            let mut i = input(shape.clone(), 1.0);
            i.horizontal_text = horizontal;
            let to = [30.0, 25.0];
            i.text_at = Some(to);
            let drawn = lay_out_drafting(&i).unwrap();
            let t = &drawn.texts[0];
            // Its baseline's middle half a letter below where it went.
            let up = [-t.angle.sin(), t.angle.cos()];
            let middle = add2(t.at, mul2(up, t.height / 2.0));
            let width = crate::sheet::text_width(&t.text, t.height);
            let along = [t.angle.cos(), t.angle.sin()];
            let middle = match t.anchor {
                layout::TextAnchor::Start => add2(middle, mul2(along, width / 2.0)),
                layout::TextAnchor::End => sub2(middle, mul2(along, width / 2.0)),
                _ => middle,
            };
            assert!(
                len2(sub2(middle, to)) < 1e-6,
                "{shape:?}: {middle:?} {:?}",
                t
            );
        }
    }
}

/// Written as DXF, a dimension without a block gets a `*D` block of its
/// picture (its lines, arrowheads and value), and an annotative one a
/// block more for each of its scales, named by its context data; read
/// back, each names its block (mitcad#4745, mitcad#4748).
#[test]
fn written_as_dxf_a_dimension_gets_its_blocks() {
    use mitcad_model::drafting::annotation::{AnnoScale, Annotative, ScaleRep};
    use mitcad_model::drafting::dxf::{WriteOptions, read, write_bytes};

    install();
    let mut d = Drafting::new();
    let style = d.tables.current_dim_style;
    let plain = make::linear([0.0, 0.0], [40.0, 0.0], [20.0, 10.0], Some(0.0), style);
    let layer = d.tables.current_layer;
    let h = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            EntityKind::Dimension(Box::new(plain)),
        )
        .unwrap();
    let mut common = Common::on(layer);
    common.annotative = Some(Box::new(Annotative {
        scales: vec![
            ScaleRep::new(AnnoScale::new("1:1", 1.0, 1.0)),
            ScaleRep::new(AnnoScale::new("1:10", 1.0, 10.0)),
        ],
    }));
    let scaled = make::linear([0.0, 50.0], [40.0, 50.0], [20.0, 60.0], Some(0.0), style);
    let a = d
        .add(
            &SpaceId::Model,
            common,
            EntityKind::Dimension(Box::new(scaled)),
        )
        .unwrap();

    let bytes = write_bytes(&d, &WriteOptions::default());
    let back = read(&bytes)
        .unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&bytes)))
        .drafting;
    let block_of = |h: Handle| {
        let e = back.model.get(h).expect("the dimension");
        match &e.kind {
            EntityKind::Dimension(x) => x.block.expect("its block"),
            other => panic!("{other:?}"),
        }
    };
    let b = back.tables.blocks.get(block_of(h)).expect("the block");
    assert!(b.name.starts_with("*D"), "{}", b.name);
    let kinds: Vec<&str> = b.entities.iter().map(|e| e.kind.dxf_name()).collect();
    assert!(kinds.contains(&"LINE"), "{kinds:?}");
    assert_eq!(
        kinds.iter().filter(|k| **k == "SOLID").count(),
        2,
        "{kinds:?}"
    );
    assert!(
        b.entities
            .iter()
            .any(|e| matches!(&e.kind, EntityKind::Text(t) if t.text == "40")),
        "{kinds:?}"
    );
    // The annotative one: its own block and one per scale, the 1:10 one
    // ten times the size.
    let e = back.model.get(a).unwrap();
    let reps = &e.common.annotative.as_deref().expect("annotative").scales;
    assert_eq!(reps.len(), 2);
    let height = |block: Handle| {
        back.tables
            .blocks
            .get(block)
            .unwrap()
            .entities
            .iter()
            .find_map(|e| match &e.kind {
                EntityKind::Text(t) => Some(t.height),
                _ => None,
            })
            .expect("its value")
    };
    let one = reps[0].block.expect("the 1:1 block");
    let ten = reps[1].block.expect("the 1:10 block");
    assert_ne!(one, ten);
    assert!(
        near(height(ten), 10.0 * height(one)),
        "{} {}",
        height(one),
        height(ten)
    );
    let _ = block_of(a);
    // Written again, it keeps its blocks and makes no more.
    let again = write_bytes(&back, &WriteOptions::default());
    let third = read(&again).unwrap().drafting;
    assert_eq!(third.tables.blocks.len(), back.tables.blocks.len());
}

/// The value with a tolerance or limits (mitcad#5031): its parts by text.
fn toleranced(main: &str, upper: Option<&str>, lower: Option<&str>) -> Drawn {
    let mut i = input(linear_40(), 1.0);
    i.value = DimValue {
        main: main.to_string(),
        upper: upper.map(str::to_string),
        lower: lower.map(str::to_string),
        after: String::new(),
    };
    lay_out_drafting(&i).expect("laid out")
}

fn text_of<'a>(drawn: &'a Drawn, text: &str) -> &'a DrawnText {
    drawn
        .texts
        .iter()
        .find(|t| t.text == text)
        .unwrap_or_else(|| panic!("{text}: {:?}", drawn.texts))
}

/// A toleranced linear dimension (mitcad#5031): unequal deviations are
/// drawn after the value, stacked at 0.7 of its height, the upper over the
/// lower at the same place along the line, the stack's middle level with
/// the value's letters; equal ones are one text with ±; limits are the
/// stack alone.
#[test]
fn a_toleranced_dimension_is_drawn_with_its_stack() {
    let drawn = toleranced("40", Some("+0.20"), Some("-0.10"));
    assert_eq!(drawn.texts.len(), 3, "{:?}", drawn.texts);
    let (main, upper, lower) = (
        text_of(&drawn, "40"),
        text_of(&drawn, "+0.20"),
        text_of(&drawn, "-0.10"),
    );
    for part in [upper, lower] {
        assert!(near(part.height, 0.7 * main.height), "{part:?}");
        assert!(near(part.angle, main.angle));
    }
    let along = [main.angle.cos(), main.angle.sin()];
    let up = [-along[1], along[0]];
    // After the value along the line.
    assert!(dot2(sub2(upper.at, main.at), along) > 0.0);
    assert!(near(dot2(sub2(upper.at, lower.at), along), 0.0));
    // The upper above the lower, the stack centred on the value's letters.
    let rise = |t: &DrawnText| dot2(sub2(t.at, main.at), up);
    assert!(rise(upper) > rise(lower) + lower.height);
    let middle = (rise(lower) + rise(upper) + upper.height) / 2.0;
    assert!(near(middle, main.height / 2.0), "{middle}");
    assert!(!drawn.lines.is_empty() && !drawn.fills.is_empty());

    // Equal deviations: one text.
    let equal = toleranced("40 ±0.10", None, None);
    assert_eq!(equal.texts.len(), 1, "{:?}", equal.texts);
    assert_eq!(equal.texts[0].text, "40 ±0.10");

    // Limits: the upper limit over the lower one, no value.
    let limits = toleranced("", Some("40.2"), Some("39.9"));
    assert_eq!(limits.texts.len(), 2, "{:?}", limits.texts);
    let (high, low) = (text_of(&limits, "40.2"), text_of(&limits, "39.9"));
    assert!(near(dot2(sub2(high.at, low.at), along), 0.0));
    assert!(dot2(sub2(high.at, low.at), up) > low.height);
}

/// An annotational dimensional constraint (mitcad#4753) is drawn with its
/// dimension style as a dimension, its label its name and value, and is
/// plotted: its tile is among a plot's; a dynamic one is not.
#[test]
fn annotational_constraints_are_drawn_and_plotted_dynamic_ones_not() {
    use mitcad_model::drafting::constraint::marks::dimension_entity;
    use mitcad_model::drafting::constraint::{self, Form, Kind, NewConstraint, Ref};
    use mitcad_model::drafting::entity::Line;
    use mitcad_model::drafting::plot::{PlotPens, plot_view};
    use mitcad_model::drafting::rect::Rect;
    use mitcad_model::drafting::render::{CONSTRAINTS_TOKEN, ViewSpec};

    install();
    let mut d = Drafting::new();
    let common = d.new_common();
    let line = d
        .add(
            &SpaceId::Model,
            common,
            EntityKind::Line(Line {
                start: [0.0, 0.0],
                end: [25.0, 0.0],
            }),
        )
        .unwrap();
    let add = |d: &mut Drafting, form: Form| {
        let mut new = NewConstraint::new(Kind::Aligned, vec![Ref::whole(line)]);
        new.form = form;
        constraint::add(d, &SpaceId::Model, new, &()).unwrap()
    };
    let spec = ViewSpec {
        window: Rect::new([-100.0, -100.0], [100.0, 100.0]),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let plotted = |d: &Drafting| {
        let pens = PlotPens::new(d, None, true, 1.0);
        let tiles = plot_view(d, &SpaceId::Model, &spec, &pens, &|_| false).unwrap();
        tiles
            .tiles
            .into_iter()
            .find(|t| t.token.starts_with(CONSTRAINTS_TOKEN))
    };

    // Dynamic: no tile, nothing plotted.
    let mut dynamic = d.clone();
    add(&mut dynamic, Form::Dynamic);
    assert!(plotted(&dynamic).is_none());

    let h = add(&mut d, Form::Annotational);
    let c = d.constraints.get(h).unwrap().clone();
    let e = dimension_entity(&d, &SpaceId::Model, &c).expect("a dimension");
    let drawn = layout::drawn(&d, &SpaceId::Model, &e, None).expect("drawn");
    assert!(
        drawn.texts.iter().any(|t| t.text == "d1=25"),
        "{:?}",
        drawn.texts
    );
    assert!(!drawn.lines.is_empty() && !drawn.fills.is_empty());
    let tile = plotted(&d).expect("plotted");
    assert_eq!(tile.entities, 1);
    let texts: Vec<&str> = tile
        .groups
        .iter()
        .flat_map(|g| g.texts.iter().map(|t| t.text.as_str()))
        .collect();
    assert!(texts.contains(&"d1=25"), "{texts:?}");
    assert!(tile.groups.iter().any(|g| !g.lines.is_empty()));
}
