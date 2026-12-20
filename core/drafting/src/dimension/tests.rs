// SPDX-License-Identifier: MIT
//! Tests of the dimensions (mitcad#4745): each kind measured and written
//! by its style and overrides; its grips; following its entities after a
//! move and a stretch; Baseline's and Continue's next dimension; the
//! layout's input.

use std::f64::consts::{FRAC_PI_2, PI};

use mitcad_geom2d::geometry::P2;

use super::follow::{refit, tie_points};
use super::layout::{DimShape, input, shape_of, value_of};
use super::make;
use super::style::{DimVars, dimension_of, overrides, set_override, variable_code};
use super::value::{measure, measure_arc, number};
use super::*;
use crate::entity::{Common, DimKind, Entity, EntityKind, Line, LinkAt};
use crate::grips::{GripKind, grips, stretch};
use crate::handle::Handle;
use crate::raw::Attached;
use crate::space::{Drafting, SpaceId};
use crate::tables::DxfValue;

const MODEL: SpaceId = SpaceId::Model;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * (1.0 + a.abs().max(b.abs()))
}

fn near_p(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

/// A new drawing's dimension style.
fn style(d: &Drafting) -> Handle {
    d.tables.current_dim_style
}

fn entity(kind: EntityKind) -> Entity {
    Entity::new(Handle(0x100), Common::on(Handle(0x10)), kind)
}

fn text_of(d: &Drafting, kind: EntityKind) -> String {
    let e = entity(kind);
    let vars = DimVars::of_entity(d, &e).unwrap();
    value_of(&e, &vars).unwrap().text()
}

#[test]
fn each_kind_is_measured_and_written() {
    let d = Drafting::new();
    let s = style(&d);
    let dim = |x: Dimension| EntityKind::Dimension(Box::new(x));

    let linear = make::linear([0.0, 0.0], [30.0, 40.0], [0.0, 50.0], Some(0.0), s);
    assert!(near(measure(&linear).unwrap(), 30.0));
    let aligned = make::linear([0.0, 0.0], [30.0, 40.0], [-10.0, 10.0], None, s);
    assert_eq!(aligned.kind, DimKind::Aligned);
    assert!(near(measure(&aligned).unwrap(), 50.0));
    assert_eq!(text_of(&d, dim(aligned)), "50");

    let angular = make::angular(
        [[0.0, 0.0], [10.0, 0.0]],
        [[0.0, 0.0], [10.0, 10.0]],
        [5.0, 2.0],
        s,
    );
    assert!(near(measure(&angular).unwrap(), PI / 4.0));
    assert_eq!(text_of(&d, dim(angular)), "45°");
    let three = make::angular_3([0.0, 0.0], [10.0, 0.0], [0.0, 10.0], [3.0, 3.0], s);
    assert!(near(measure(&three).unwrap(), FRAC_PI_2));

    let radius = make::round([0.0, 0.0], 12.5, [20.0, 5.0], false, s);
    assert!(near(measure(&radius).unwrap(), 12.5));
    assert_eq!(text_of(&d, dim(radius)), "R12.5");
    let diameter = make::round([0.0, 0.0], 12.5, [20.0, 5.0], true, s);
    assert!(near(measure(&diameter).unwrap(), 25.0));
    assert_eq!(text_of(&d, dim(diameter)), "Ø25");

    let ordinate = make::ordinate([0.0, 0.0], [-7.5, 3.0], [-7.5, 20.0], true, s);
    assert!(near(measure(&ordinate).unwrap(), -7.5));
    // Written without its sign.
    assert_eq!(text_of(&d, dim(ordinate)), "7.5");

    let arc = make::arc_length([0.0, 0.0], 10.0, 0.0, PI, [0.0, 12.0], s);
    assert!(near(measure_arc(&arc).unwrap(), 10.0 * PI));
    assert_eq!(
        text_of(&d, EntityKind::ArcDimension(Box::new(arc))),
        "\u{2312}31.42"
    );
}

#[test]
fn numbers_and_own_texts_follow_the_variables() {
    assert_eq!(number(12.5, 2, 8, '.'), "12.5");
    assert_eq!(number(12.5, 2, 0, ','), "12,50");
    assert_eq!(number(0.25, 2, 4, '.'), ".25");
    let d = Drafting::new();
    let mut lin = make::linear([0.0, 0.0], [10.0, 0.0], [5.0, 5.0], Some(0.0), style(&d));
    lin.text = "<> TYP".to_string();
    assert_eq!(
        text_of(&d, EntityKind::Dimension(Box::new(lin.clone()))),
        "10 TYP"
    );
    lin.text = " ".to_string();
    assert_eq!(
        text_of(&d, EntityKind::Dimension(Box::new(lin.clone()))),
        ""
    );
    lin.text = "%%c<>".to_string();
    assert_eq!(text_of(&d, EntityKind::Dimension(Box::new(lin))), "Ø10");
}

/// An override written into the ACAD extended data's DSTYLE is read back,
/// changed and cleared; the variables follow it.
#[test]
fn overrides_are_set_read_and_cleared() {
    let d = Drafting::new();
    let mut attached = Attached::default();
    let dec = variable_code("dimdec").unwrap();
    let txt = variable_code("DIMTXT").unwrap();
    set_override(&mut attached, dec, Some(&DxfValue::Int(4)));
    set_override(&mut attached, txt, Some(&DxfValue::Real(5.0)));
    assert_eq!(overrides(&attached).len(), 2);
    let vars = DimVars::of(&d, style(&d), &attached);
    assert_eq!(vars.decimals, 4);
    assert!(near(vars.text_height, 5.0));
    set_override(&mut attached, dec, Some(&DxfValue::Int(1)));
    assert_eq!(overrides(&attached).len(), 2);
    assert_eq!(DimVars::of(&d, style(&d), &attached).decimals, 1);
    set_override(&mut attached, dec, None);
    set_override(&mut attached, txt, None);
    assert!(overrides(&attached).is_empty());
    assert!(variable_code("DIMNOTHING").is_none());
}

/// Its grips are its points and its text; dragging the text moves it
/// from its own place, dragging the dimension line takes the text along.
#[test]
fn grips_move_its_points_and_its_text() {
    let d = Drafting::new();
    let lin = make::linear([0.0, 0.0], [10.0, 0.0], [5.0, 5.0], Some(0.0), style(&d));
    let e = entity(EntityKind::Dimension(Box::new(lin)));
    let g = grips(&e);
    assert_eq!(g.len(), 4);
    assert_eq!(g[3].kind, GripKind::Text);
    assert_eq!(g[2].kind, GripKind::Definition);

    // The line moved: the text along with it.
    let moved = stretch(&e, 2, [5.0, 9.0]).unwrap();
    let m = dimension_of(&moved.kind).unwrap();
    assert!(near(m.definition[1], 9.0));
    assert!(near(m.text_at[1], 9.0), "{:?}", m.text_at);
    assert!(!m.text_moved);

    // The text moved: from its own place.
    let moved = stretch(&e, 3, [20.0, 7.0]).unwrap();
    let m = dimension_of(&moved.kind).unwrap();
    assert!(near_p(m.text_at, [20.0, 7.0]));
    assert!(m.text_moved);

    // An extension line's origin: measured again.
    let moved = stretch(&e, 1, [14.0, 0.0]).unwrap();
    let m = dimension_of(&moved.kind).unwrap();
    assert_eq!(m.measurement, Some(14.0));
    assert!(m.block.is_none());
}

fn line(d: &mut Drafting, a: P2, b: P2) -> Handle {
    let layer = d.tables.current_layer;
    d.add(
        &MODEL,
        Common::on(layer),
        EntityKind::Line(Line { start: a, end: b }),
    )
    .unwrap()
}

fn set_line(d: &mut Drafting, h: Handle, a: P2, b: P2) {
    d.space_mut(&MODEL).unwrap().modify(h, |e| {
        e.kind = EntityKind::Line(Line { start: a, end: b });
    });
}

/// Tied to a line's ends, a dimension follows the line moved (keeping its
/// offset) and stretched (keeping its line); a tie to an erased entity is
/// let go.
#[test]
fn a_tied_dimension_follows_a_move_and_a_stretch() {
    let mut d = Drafting::new();
    let l = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let s = style(&d);
    let lin = make::linear([0.0, 0.0], [10.0, 0.0], [5.0, 6.0], Some(0.0), s);
    let layer = d.tables.current_layer;
    let h = d
        .add(
            &MODEL,
            Common::on(layer),
            EntityKind::Dimension(Box::new(lin)),
        )
        .unwrap();
    tie_points(
        &mut d,
        &MODEL,
        h,
        &[(13, l, LinkAt::Start), (14, l, LinkAt::End)],
    );
    assert!(
        d.model
            .get(l)
            .unwrap()
            .common
            .attached
            .reactors
            .contains(&h)
    );

    // Moved by 3, 4.
    set_line(&mut d, l, [3.0, 4.0], [13.0, 4.0]);
    follow::follow_edited(&mut d, &MODEL, &[l], &[]);
    let m = dimension_of(&d.model.get(h).unwrap().kind).unwrap().clone();
    assert!(near_p(m.p13.unwrap(), [3.0, 4.0]));
    assert!(near_p(m.p14.unwrap(), [13.0, 4.0]));
    assert!(
        near(m.definition[1], 10.0),
        "kept 6 off: {:?}",
        m.definition
    );
    assert_eq!(m.measurement, Some(10.0));

    // Stretched: its end only, found by what the edit changed (as the
    // model's drawing edits find it).
    let before = d.clone();
    set_line(&mut d, l, [3.0, 4.0], [20.0, 4.0]);
    let followed = follow::follow(&before, &d);
    assert_eq!(followed.len(), 1);
    let m = dimension_of(&followed[0].1.kind).unwrap();
    assert_eq!(m.measurement, Some(17.0));
    assert!(near_p(m.p13.unwrap(), [3.0, 4.0]));
    assert!(follow::follow(&d, &d).is_empty(), "nothing changed");

    // Erased: let go.
    d.space_mut(&MODEL).unwrap().remove(l);
    let e = d.model.get(h).unwrap();
    let fitted = refit(e, d.space(&MODEL).unwrap()).expect("its ties let go");
    assert!(dimension_of(&fitted.kind).unwrap().links.is_empty());
}

/// Baseline steps out by the style's spacing from its base's first point;
/// Continue goes on from its base's second point on the same line.
#[test]
fn baseline_and_continue_make_the_next_dimension() {
    let d = Drafting::new();
    let base = make::linear([0.0, 0.0], [10.0, 0.0], [5.0, 8.0], Some(0.0), style(&d));
    let next = make::next_from(&base, [25.0, 0.0], true, 3.75).unwrap();
    assert!(near_p(next.p13.unwrap(), [0.0, 0.0]));
    assert!(near(next.definition[1], 11.75));
    assert!(near(measure(&next).unwrap(), 25.0));
    let next = make::next_from(&base, [25.0, 0.0], false, 3.75).unwrap();
    assert!(near_p(next.p13.unwrap(), [10.0, 0.0]));
    assert!(near(next.definition[1], 8.0));
    assert!(near(measure(&next).unwrap(), 15.0));
    let round = make::round([0.0, 0.0], 5.0, [9.0, 0.0], false, style(&d));
    assert!(make::next_from(&round, [1.0, 1.0], true, 1.0).is_none());
}

/// The layout's input: the shape in the drawing's coordinates, the paper
/// millimetres a drawing unit is laid out at (DIMSCALE), the text height
/// and gap in paper millimetres.
#[test]
fn the_layout_takes_the_shape_and_the_scale() {
    let mut d = Drafting::new();
    let s = style(&d);
    let lin = make::linear([0.0, 0.0], [10.0, 0.0], [5.0, 5.0], Some(0.0), s);
    let e = entity(EntityKind::Dimension(Box::new(lin)));
    match shape_of(&e.kind).unwrap() {
        DimShape::Linear { a, b, angle, .. } => {
            assert!(near_p(a, [0.0, 0.0]) && near_p(b, [10.0, 0.0]) && near(angle, 0.0));
        }
        other => panic!("{other:?}"),
    }
    let one = input(&d, &MODEL, &e, None).unwrap();
    let text = d.tables.dim_styles.get(s).unwrap().text_height;
    assert!(near(one.text_height, text * d.mm_per_unit(&MODEL)));
    // DIMSCALE 50: laid out at a fiftieth.
    d.tables_mut().dim_styles.get_mut(s).unwrap().scale = 50.0;
    let fifty = input(&d, &MODEL, &e, None).unwrap();
    assert!(near(fifty.paper_per_unit * 50.0, one.paper_per_unit));
    assert!(near(fifty.text_height, one.text_height));
    // Without a layout installed, nothing is drawn.
    if layout::installed().is_none() {
        assert!(layout::drawn(&d, &MODEL, &e, None).is_none());
    }
}

/// A dimension's points by kind and a moved text's grip.
#[test]
fn points_name_each_kind_s_grips() {
    let d = Drafting::new();
    let s = style(&d);
    let ord = make::ordinate([0.0, 0.0], [5.0, 5.0], [5.0, 20.0], true, s);
    let codes: Vec<u8> = points(&EntityKind::Dimension(Box::new(ord)))
        .into_iter()
        .map(|(c, ..)| c)
        .collect();
    assert_eq!(codes, vec![13, 14, TEXT]);
    let mut kind =
        EntityKind::Dimension(Box::new(make::round([0.0, 0.0], 5.0, [9.0, 0.0], true, s)));
    assert!(set_point(&mut kind, 15, [6.0, 0.0]));
    assert!(near(measure(dimension_of(&kind).unwrap()).unwrap(), 11.0));
    assert!(!set_point(&mut kind, 17, [0.0, 0.0]));
}

/// DIMLUNIT writes a length as the drawing writes it in that form (feet
/// and inches in the drawing's unit, DIMDEC the precision) and DIMAUNIT
/// an angle in gradians or radians (mitcad#4745).
#[test]
fn lengths_and_angles_are_written_in_the_style_s_units() {
    let mut d = Drafting::new();
    d.header_mut().units = crate::units::DrawingUnits::of(crate::units::Units::Inches);
    let s = style(&d);
    let lin = make::linear([0.0, 0.0], [15.5, 0.0], [5.0, 5.0], Some(0.0), s);
    let written = |d: &Drafting, kind: EntityKind, vars: &[(&str, DxfValue)]| {
        let mut e = entity(kind);
        for (name, value) in vars {
            set_override(
                &mut e.common.attached,
                variable_code(name).unwrap(),
                Some(value),
            );
        }
        let vars = DimVars::of_entity(d, &e).unwrap();
        value_of(&e, &vars).unwrap().text()
    };
    let lin_kind = EntityKind::Dimension(Box::new(lin));
    let four = ("DIMDEC", DxfValue::Int(4));
    assert_eq!(
        written(
            &d,
            lin_kind.clone(),
            &[("DIMLUNIT", DxfValue::Int(4)), four.clone()]
        ),
        "1'-3 1/2\""
    );
    assert_eq!(
        written(
            &d,
            lin_kind.clone(),
            &[("DIMLUNIT", DxfValue::Int(5)), four.clone()]
        ),
        "15 1/2"
    );
    assert_eq!(
        written(
            &d,
            lin_kind.clone(),
            &[("DIMLUNIT", DxfValue::Int(3)), four]
        ),
        "1'-3.5000\""
    );
    // Decimal stays decimal.
    assert_eq!(
        written(&d, lin_kind, &[("DIMLUNIT", DxfValue::Int(2))]),
        "15.5"
    );
    let angular = EntityKind::Dimension(Box::new(make::angular(
        [[0.0, 0.0], [10.0, 0.0]],
        [[0.0, 0.0], [10.0, 10.0]],
        [5.0, 2.0],
        s,
    )));
    assert_eq!(
        written(
            &d,
            angular.clone(),
            &[
                ("DIMAUNIT", DxfValue::Int(2)),
                ("DIMADEC", DxfValue::Int(0))
            ]
        ),
        "50g"
    );
    assert_eq!(
        written(
            &d,
            angular,
            &[
                ("DIMAUNIT", DxfValue::Int(3)),
                ("DIMADEC", DxfValue::Int(4))
            ]
        ),
        "0.7854r"
    );
}

/// A dimension tied to a line's ends.
fn tied_dimension(d: &mut Drafting, l: Handle) -> Handle {
    let s = style(d);
    let lin = make::linear([0.0, 0.0], [10.0, 0.0], [5.0, 6.0], Some(0.0), s);
    let layer = d.tables.current_layer;
    let h = d
        .add(
            &MODEL,
            Common::on(layer),
            EntityKind::Dimension(Box::new(lin)),
        )
        .unwrap();
    tie_points(
        d,
        &MODEL,
        h,
        &[(13, l, LinkAt::Start), (14, l, LinkAt::End)],
    );
    h
}

fn links_of(d: &Drafting, h: Handle) -> Vec<Handle> {
    let e = d.model.get(h).expect("in the model");
    dimension_of(&e.kind)
        .unwrap()
        .links
        .iter()
        .map(|l| l.entity)
        .collect()
}

fn reactors_of(d: &Drafting, h: Handle) -> Vec<Handle> {
    d.model.get(h).unwrap().common.attached.reactors.clone()
}

/// Copied with its line, a dimension is tied to the copy and follows it;
/// copied alone or moved without it, it lets the line go; pasted, the
/// same; taken into a block, only what the block takes stays tied
/// (mitcad#4745).
#[test]
fn copies_are_tied_to_the_copies() {
    use crate::blocks::Originals;
    use crate::clipboard;
    use crate::modify::transform;
    use crate::transform::Similarity;

    let mut d = Drafting::new();
    let l = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let h = tied_dimension(&mut d, l);

    // Copied with its line.
    let up = Similarity::translation([0.0, 20.0]);
    let made = transform(&mut d, &MODEL, &[l, h], &up, true).unwrap();
    assert_eq!(made.len(), 2);
    let (l2, h2) = (made[0], made[1]);
    assert_eq!(links_of(&d, h2), [l2, l2]);
    assert_eq!(reactors_of(&d, l2), [h2]);
    assert_eq!(links_of(&d, h), [l, l], "the original keeps its line");
    assert_eq!(reactors_of(&d, l), [h]);
    // The copy follows its own line; the original stays.
    set_line(&mut d, l2, [0.0, 20.0], [16.0, 20.0]);
    follow::follow_edited(&mut d, &MODEL, &[l2], &[]);
    let copy = dimension_of(&d.model.get(h2).unwrap().kind)
        .unwrap()
        .clone();
    assert!(near(measure(&copy).unwrap(), 16.0));
    let original = dimension_of(&d.model.get(h).unwrap().kind).unwrap().clone();
    assert!(near(measure(&original).unwrap(), 10.0));

    // Copied alone: tied to nothing.
    let alone = transform(&mut d, &MODEL, &[h], &up, true).unwrap()[0];
    assert!(links_of(&d, alone).is_empty());
    assert_eq!(reactors_of(&d, l), [h]);

    // Pasted with its line, and alone.
    let clip = clipboard::copy(&d, &MODEL, &[l, h], [0.0, 0.0]).unwrap();
    let pasted = clipboard::paste(&mut d, &MODEL, &clip, [100.0, 0.0]).unwrap();
    let (pl, ph) = (pasted[0], pasted[1]);
    assert_eq!(links_of(&d, ph), [pl, pl]);
    assert_eq!(reactors_of(&d, pl), [ph]);
    let clip = clipboard::copy(&d, &MODEL, &[h], [0.0, 0.0]).unwrap();
    let pasted = clipboard::paste(&mut d, &MODEL, &clip, [100.0, 50.0]).unwrap();
    assert!(links_of(&d, pasted[0]).is_empty());

    // Moved without its line: lets it go, and the line forgets it.
    transform(&mut d, &MODEL, &[h2], &up, false).unwrap();
    assert!(links_of(&d, h2).is_empty());
    assert!(reactors_of(&d, l2).is_empty());
    // Moved with it: still tied.
    transform(&mut d, &MODEL, &[l, h], &up, false).unwrap();
    assert_eq!(links_of(&d, h), [l, l]);

    // Its line taken into a block without it: let go.
    d.define_block(&MODEL, "B", [0.0, 0.0], &[pl], Originals::Delete)
        .unwrap();
    assert!(links_of(&d, ph).is_empty());
}
