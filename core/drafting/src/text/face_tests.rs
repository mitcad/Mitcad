// SPDX-License-Identifier: MIT
//! Tests of a text's box in its style's font and look (mitcad#5015): a
//! text in a shape font style with width factor 0.7 and oblique 15° is
//! picked and windowed by the box it is drawn in, a multiline text takes
//! its style's look, the box follows a change of the style, and what a
//! text keeps of its style is saved.

use crate::entity::{EntityKind, MText, TextFace};
use crate::handle::Handle;
use crate::outline::{Outline, convex_hull};
use crate::query::Spatial;
use crate::rect::Rect;
use crate::save::{load, save_inline};
use crate::shx::{BUILTIN_FILE, FontLibrary};
use crate::space::{Drafting, SpaceId};
use crate::text::fonts::shape_metrics;
use crate::text::layout::measure;
use crate::text::style::TextStyleEdit;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// A drawing whose style `Lines` is in a shape font (MitCad's own, as the
/// shared font library finds it), width factor 0.7 and oblique 15°; and
/// the style's handle.
fn lines_style() -> (Drafting, Handle) {
    let mut d = Drafting::new();
    let mut seed = d.seed;
    let style = d.tables_mut().add_text_style(&mut seed, "Lines").unwrap();
    d.seed = seed;
    d.edit_text_style(
        style,
        &TextStyleEdit {
            font: Some(BUILTIN_FILE.to_string()),
            width_factor: Some(0.7),
            oblique: Some(15f64.to_radians()),
            ..TextStyleEdit::default()
        },
    )
    .unwrap();
    (d, style)
}

fn corners(outline: &Outline) -> Vec<[f64; 2]> {
    match outline {
        Outline::Polygon(points) => points.clone(),
        other => panic!("no box: {other:?}"),
    }
}

#[test]
fn a_slanted_shape_font_text_is_found_by_the_box_it_is_drawn_in() {
    let (mut d, style) = lines_style();
    let text = d
        .tables
        .text_style_for(style)
        .text([0.0, 0.0], 10.0, 0.0, "MITCAD");
    assert!(near(text.width_factor, 0.7) && near(text.oblique, 15f64.to_radians()));
    let common = d.new_common();
    let h = d
        .add(&SpaceId::Model, common, EntityKind::Text(text))
        .unwrap();
    let e = d.model.get(h).unwrap().clone();
    let face = e.text_face.as_deref().expect("its style's font kept");
    assert_eq!(face.font, BUILTIN_FILE);

    // The shape font's widths at width factor 0.7, the letters slanted by
    // 15° over their height: a parallelogram.
    let found = shape_metrics(FontLibrary::shared(), BUILTIN_FILE, "", None);
    let metrics = found.expect("a shape font");
    let w = measure("MITCAD", &*metrics, 10.0, 0.7);
    let s = 10.0 * 15f64.to_radians().tan();
    let drawn = corners(&e.outline());
    let want = [[0.0, 0.0], [w, 0.0], [w + s, 10.0], [s, 10.0]];
    assert_eq!(drawn.len(), 4, "{drawn:?}");
    for (got, want) in drawn.iter().zip(want) {
        assert!(near(got[0], want[0]) && near(got[1], want[1]), "{drawn:?}");
    }

    // Picked in the slanted top right corner, past the upright box; not
    // left of the slanted side.
    let store = &d.model;
    let right = [w + 0.9 * s, 9.5];
    assert_eq!(store.pick(right, 0.01).map(|p| p.handle), Some(h));
    assert_eq!(e.distance(right), 0.0);
    assert!(store.pick([0.5 * s, 9.5], 0.01).is_none());
    // A window around the slanted box takes it, one around the upright
    // box does not; the index has the slanted box's extent.
    let around = Rect::new([-0.1, -0.1], [w + s + 0.1, 10.1]);
    assert_eq!(store.window(&around), vec![h]);
    let upright = Rect::new([-0.1, -0.1], [w + 0.1, 10.1]);
    assert!(store.window(&upright).is_empty());
}

#[test]
fn a_multiline_text_takes_its_styles_look_and_follows_the_style() {
    let (mut d, style) = lines_style();
    let mtext = MText {
        at: [0.0, 50.0],
        height: 5.0,
        width: 0.0,
        attachment: 1,
        rotation: 0.0,
        style,
        text: "TWO\\PLINES".to_string(),
        line_spacing: 1.0,
        ..Default::default()
    };
    let common = d.new_common();
    let m = d
        .add(&SpaceId::Model, common, EntityKind::MText(mtext.clone()))
        .unwrap();
    let text = d
        .tables
        .text_style_for(style)
        .text([0.0, 0.0], 10.0, 0.0, "MITCAD");
    let common = d.new_common();
    let t = d
        .add(&SpaceId::Model, common, EntityKind::Text(text))
        .unwrap();
    let face = d.model.get(m).unwrap().text_face.clone().unwrap();
    assert_eq!(
        *face,
        TextFace {
            font: BUILTIN_FILE.to_string(),
            big_font: String::new(),
            width_factor: 0.7,
            oblique: 15f64.to_radians(),
        }
    );
    // Its box ends at the wider line's width in the shape font at width
    // factor 0.7, and past it by the lean of that line's letters.
    let e = d.model.get(m).unwrap().clone();
    let slanted = e.outline().extent().rect().unwrap();
    let found = shape_metrics(FontLibrary::shared(), BUILTIN_FILE, "", None);
    let metrics = found.expect("a shape font");
    let w = f64::max(
        measure("TWO", &*metrics, 5.0, 0.7),
        measure("LINES", &*metrics, 5.0, 0.7),
    );
    let right = w + 5.0 * 15f64.to_radians().tan();
    assert!(
        (slanted.max[0] - right).abs() < 1e-6,
        "{slanted:?}, not {right}"
    );

    // What is kept goes through a save.
    let saved = save_inline(&d);
    let json = serde_json::to_string(&saved).unwrap();
    let back = load(&serde_json::from_str(&json).unwrap(), None, None).unwrap();
    assert_eq!(back.model.get(m).unwrap().text_face, Some(face));

    // The style in the sheets' font: the text measures in it (its own
    // width factor and slant), the multiline text keeps the style's look.
    d.edit_text_style(
        style,
        &TextStyleEdit {
            font: Some(String::new()),
            ..TextStyleEdit::default()
        },
    )
    .unwrap();
    assert_eq!(d.model.get(t).unwrap().text_face, None);
    let face = d.model.get(m).unwrap().text_face.clone().unwrap();
    assert_eq!((face.font.as_str(), face.width_factor), ("", 0.7));
    // Upright again at width factor 1: nothing kept.
    d.edit_text_style(
        style,
        &TextStyleEdit {
            width_factor: Some(1.0),
            oblique: Some(0.0),
            ..TextStyleEdit::default()
        },
    )
    .unwrap();
    assert_eq!(d.model.get(m).unwrap().text_face, None);
}

#[test]
fn a_hull_is_counter_clockwise_without_inner_points() {
    let hull = convex_hull(vec![
        [0.0, 0.0],
        [2.0, 0.0],
        [1.0, 1.0],
        [2.0, 2.0],
        [0.0, 2.0],
        [0.0, 0.0],
    ]);
    assert_eq!(hull, vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]);
}
