// SPDX-License-Identifier: MIT
//! Tests of the values Quick Select's dialog offers (mitcad#5453): the
//! drawing's layers and line types, the standard line weights and colors
//! with the other colors of the entities looked at, a type's names and
//! styles, none for a typed property, and each value read back by Quick
//! Select.

use super::super::{Filter, Operator, parse_color, parse_lineweight, quick_select};
use super::*;
use crate::entity::{Circle, Common, Line};
use crate::layers::LayerEdit;

const MODEL: SpaceId = SpaceId::Model;

fn layer(d: &mut Drafting, name: &str) -> Handle {
    let Drafting { tables, seed, .. } = d;
    let tables = std::sync::Arc::make_mut(tables);
    let h = tables.add_layer(seed, name).unwrap();
    tables.edit_layer(h, &LayerEdit::default()).unwrap();
    h
}

fn circle(d: &mut Drafting, common: Common, x: f64) -> Handle {
    d.add(
        &MODEL,
        common,
        EntityKind::Circle(Circle {
            center: [x, 0.0],
            radius: 1.0,
        }),
    )
    .unwrap()
}

/// Layers Holes and walls; circles on Holes (one of color 30, one of a true
/// color), a line of color 200 on walls.
struct Plan {
    d: Drafting,
    coloured: Handle,
    true_colour: Handle,
    line: Handle,
}

fn plan() -> Plan {
    let mut d = Drafting::new();
    let holes = layer(&mut d, "Holes");
    let walls = layer(&mut d, "walls");
    let mut c30 = Common::on(holes);
    c30.color = Color::Index(30);
    let coloured = circle(&mut d, c30, 0.0);
    let mut rgb = Common::on(holes);
    rgb.color = Color::Rgb([255, 128, 0]);
    let true_colour = circle(&mut d, rgb, 10.0);
    let mut c200 = Common::on(walls);
    c200.color = Color::Index(200);
    let line = d
        .add(
            &MODEL,
            c200,
            EntityKind::Line(Line {
                start: [0.0, 10.0],
                end: [10.0, 10.0],
            }),
        )
        .unwrap();
    Plan {
        d,
        coloured,
        true_colour,
        line,
    }
}

#[test]
fn layers_are_the_drawings_by_name() {
    let p = plan();
    assert_eq!(
        values(&p.d, &MODEL, Some("CIRCLE"), "layer", None),
        vec!["0", "Holes", "walls"]
    );
}

#[test]
fn line_types_and_weights_start_with_by_layer_and_by_block() {
    let p = plan();
    let linetypes = values(&p.d, &MODEL, None, "linetype", None);
    assert_eq!(&linetypes[..2], ["ByLayer", "ByBlock"]);
    // Each name once, whatever case the table gives ByLayer and ByBlock.
    let by_layer = linetypes
        .iter()
        .filter(|l| l.eq_ignore_ascii_case("bylayer"))
        .count();
    assert_eq!(by_layer, 1, "{linetypes:?}");
    let weights = values(&p.d, &MODEL, None, "lineweight", None);
    assert_eq!(&weights[..3], ["ByLayer", "ByBlock", "Default"]);
    assert!(weights.contains(&"0.35 mm".to_string()), "{weights:?}");
    // Each read back as a line weight.
    for w in &weights {
        assert!(parse_lineweight(w).is_some(), "{w}");
    }
    assert_eq!(
        values(&p.d, &MODEL, None, "transparency", None),
        vec!["ByLayer", "ByBlock"]
    );
}

#[test]
fn colors_are_the_standard_ones_and_those_the_entities_have() {
    let p = plan();
    let every = values(&p.d, &MODEL, None, "color", None);
    assert_eq!(
        every,
        vec![
            "ByLayer",
            "ByBlock",
            "Red",
            "Yellow",
            "Green",
            "Cyan",
            "Blue",
            "Magenta",
            "White",
            "Color 30",
            "Color 200",
            "#ff8000"
        ]
    );
    for c in &every {
        assert!(parse_color(c).is_some(), "{c}");
    }
    // Of the circles only: not the line's color.
    let circles = values(&p.d, &MODEL, Some("CIRCLE"), "color", None);
    assert!(!circles.contains(&"Color 200".to_string()), "{circles:?}");
    // Among a selection only.
    let within = values(&p.d, &MODEL, None, "color", Some(&[p.line]));
    assert_eq!(within.last().map(String::as_str), Some("Color 200"));
    assert!(!within.contains(&"#ff8000".to_string()), "{within:?}");
}

#[test]
fn a_color_offered_selects_what_has_it() {
    let p = plan();
    let found = |value: &str| {
        let f = Filter {
            kind: Some("CIRCLE".to_string()),
            property: Some("color".to_string()),
            operator: Operator::Equals,
            value: value.to_string(),
            ..Filter::default()
        };
        quick_select(&p.d, &MODEL, &f, &[]).unwrap()
    };
    assert_eq!(found("Color 30"), vec![p.coloured]);
    assert_eq!(found("#ff8000"), vec![p.true_colour]);
}

#[test]
fn typed_properties_offer_no_values() {
    let p = plan();
    assert!(values(&p.d, &MODEL, Some("CIRCLE"), "radius", None).is_empty());
    assert!(values(&p.d, &MODEL, None, "linetype_scale", None).is_empty());
    // A name of a type that has none.
    assert!(values(&p.d, &MODEL, Some("CIRCLE"), "name", None).is_empty());
}

#[test]
fn names_and_styles_are_the_types_own() {
    let mut p = plan();
    let l0 = p.d.tables.layers.by_name("0").unwrap().handle;
    let c = circle(&mut p.d, Common::on(l0), 50.0);
    p.d.define_block(
        &MODEL,
        "Bolt",
        [50.0, 0.0],
        &[c],
        crate::blocks::Originals::Delete,
    )
    .unwrap();
    let names = values(&p.d, &MODEL, Some("INSERT"), "name", None);
    assert_eq!(names, vec!["Bolt"]);
    let styles = values(&p.d, &MODEL, Some("TEXT"), "style", None);
    assert!(
        styles.iter().any(|s| s.eq_ignore_ascii_case("standard")),
        "{styles:?}"
    );
    assert!(values(&p.d, &MODEL, Some("LINE"), "style", None).is_empty());
}
