// SPDX-License-Identifier: MIT
//! A dimension's arrows inside or outside (mitcad#4120): a diameter of a
//! circle seen end on too small for two arrows inside has them outside the
//! rim, pointing in, the line run on beyond each; a larger one keeps them
//! inside; the annotation's own choice (Inside, Outside) puts them on
//! either side on linear, diameter and angle dimensions; a radius takes no
//! choice.

use super::{
    Along, AnnotationType, ArrowSide, Frame, Seen, ValueText, ViewAnnotation, lay_out, mid,
};
use crate::Standard;
use crate::clip::ViewMap;
use crate::compose::{ARROW_LENGTH, Bounds};
use crate::sheet::{Group, Item};
use mitcad_vec3::vec2::{norm as len2, sub as sub2};

/// View (0, 0) at sheet (100, 100) at this scale.
fn map(scale: f64) -> ViewMap {
    ViewMap::new(scale, [0.0, 0.0], [100.0, 100.0])
}

/// An annotation of this kind with this arrow choice laid out on what its
/// picks are seen as, at this scale and standard; its value `text`.
fn laid(
    kind: AnnotationType,
    seen: &[Seen],
    arrows: Option<ArrowSide>,
    scale: f64,
    standard: Standard,
    text: &str,
) -> Group {
    let mut annotation = ViewAnnotation::new(1, kind, Vec::new());
    if kind == AnnotationType::Linear {
        annotation.along = Some(Along::Horizontal);
    }
    annotation.arrows = arrows;
    let value = ValueText {
        text: text.to_owned(),
        main: text.to_owned(),
        ..ValueText::default()
    };
    let map = map(scale);
    let mut view_box = Bounds::empty();
    view_box.add([100.0, 100.0]);
    view_box.add([100.0 + 40.0 * scale, 100.0 + 20.0 * scale]);
    let frame = Frame {
        map: &map,
        view_box,
        text: 3.5,
        standard,
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    };
    lay_out(&annotation, seen, &frame, Some(&value), &[])
        .unwrap_or_else(|e| panic!("{kind:?}: {e}"))
        .group
}

/// The arrows drawn: each one's tip and its base's middle.
fn arrows(group: &Group) -> Vec<(super::P2, super::P2)> {
    group
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Fill { points } if points.len() == 3 => {
                Some((points[0], mid(points[1], points[2])))
            }
            _ => None,
        })
        .collect()
}

/// Whether the two arrows sit outside, pointing in: each one's base
/// farther from the middle between their tips than its tip. Both on one
/// side.
fn outside(group: &Group, case: &str) -> bool {
    let drawn = arrows(group);
    assert_eq!(drawn.len(), 2, "{case}: two arrows");
    let m = mid(drawn[0].0, drawn[1].0);
    let out: Vec<bool> = drawn
        .iter()
        .map(|(tip, base)| len2(sub2(*base, m)) > len2(sub2(*tip, m)))
        .collect();
    assert_eq!(out[0], out[1], "{case}: the arrows on different sides");
    out[0]
}

/// A hole of this diameter (view mm) seen end on at view (20, 10).
fn hole(diameter: f64) -> Seen {
    Seen::Circle {
        center: [20.0, 10.0],
        radius: diameter / 2.0,
        end_on: true,
        across: [1.0, 0.0],
        arc: None,
    }
}

/// The lines drawn, their ends.
fn lines(group: &Group) -> Vec<(super::P2, super::P2)> {
    group
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line { a, b, .. } => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_small_circles_diameter_has_its_arrows_outside_pointing_in() {
    // Ø13 at 1:2: 6.5 mm across on the sheet, short of two arrows and 1 mm.
    let g = laid(
        AnnotationType::Diameter,
        &[hole(13.0)],
        None,
        0.5,
        Standard::Iso,
        "Ø13",
    );
    let c = map(0.5).at([20.0, 10.0]);
    let r = 3.25;
    for (tip, base) in arrows(&g) {
        assert!(
            (len2(sub2(tip, c)) - r).abs() < 1e-6,
            "tip {tip:?} off the rim"
        );
        assert!(
            (len2(sub2(base, c)) - (r + ARROW_LENGTH)).abs() < 1e-6,
            "base {base:?} not outside the rim"
        );
    }
    assert!(outside(&g, "Ø13 at 1:2"));
    // The line run on beyond the rim opposite the text, past its arrow.
    let reach = r + ARROW_LENGTH + 2.0;
    assert!(
        lines(&g)
            .iter()
            .any(|(a, b)| (len2(sub2(*a, c)) - reach).abs() < 1e-6
                || (len2(sub2(*b, c)) - reach).abs() < 1e-6),
        "no run-on beyond the rim: {:?}",
        lines(&g)
    );
    // ASME the same.
    let g = laid(
        AnnotationType::Diameter,
        &[hole(13.0)],
        None,
        0.5,
        Standard::Asme,
        "Ø13",
    );
    assert!(outside(&g, "Ø13 at 1:2, ASME"));
}

#[test]
fn a_large_circles_diameter_keeps_its_arrows_inside() {
    // Ø40 at 1:1: as before, on the rim pointing out.
    let g = laid(
        AnnotationType::Diameter,
        &[hole(40.0)],
        None,
        1.0,
        Standard::Iso,
        "Ø40",
    );
    let c = map(1.0).at([20.0, 10.0]);
    for (tip, base) in arrows(&g) {
        assert!((len2(sub2(tip, c)) - 20.0).abs() < 1e-6);
        assert!((len2(sub2(base, c)) - (20.0 - ARROW_LENGTH)).abs() < 1e-6);
    }
    assert!(!outside(&g, "Ø40 at 1:1"));
}

#[test]
fn outside_and_inside_force_a_diameters_arrows() {
    for (diameter, scale, choice, out) in [
        (40.0, 1.0, ArrowSide::Outside, true),
        (13.0, 0.5, ArrowSide::Inside, false),
    ] {
        for standard in [Standard::Iso, Standard::Asme] {
            let g = laid(
                AnnotationType::Diameter,
                &[hole(diameter)],
                Some(choice),
                scale,
                standard,
                "Ø",
            );
            assert_eq!(
                outside(&g, &format!("Ø{diameter} {choice:?} {standard:?}")),
                out
            );
        }
    }
    // A round face seen from the side: its linear dimension across it.
    let side = Seen::Circle {
        center: [20.0, 10.0],
        radius: 20.0,
        end_on: false,
        across: [1.0, 0.0],
        arc: None,
    };
    for (choice, out) in [(None, false), (Some(ArrowSide::Outside), true)] {
        let g = laid(
            AnnotationType::Diameter,
            std::slice::from_ref(&side),
            choice,
            1.0,
            Standard::Iso,
            "Ø40",
        );
        assert_eq!(outside(&g, &format!("from the side, {choice:?}")), out);
    }
}

#[test]
fn outside_and_inside_force_a_linear_dimensions_arrows() {
    let sides = |apart: f64| {
        [
            Seen::Line([0.0, 0.0], [0.0, 20.0]),
            Seen::Line([apart, 0.0], [apart, 20.0]),
        ]
    };
    for standard in [Standard::Iso, Standard::Asme] {
        for (apart, choice, out) in [
            // Room enough: inside, as before; outside by choice.
            (40.0, None, false),
            (40.0, Some(ArrowSide::Outside), true),
            // Too short: outside, as before; inside by choice.
            (5.0, None, true),
            (5.0, Some(ArrowSide::Inside), false),
        ] {
            let g = laid(
                AnnotationType::Linear,
                &sides(apart),
                choice,
                1.0,
                standard,
                "40",
            );
            assert_eq!(
                outside(&g, &format!("{apart} apart, {choice:?}, {standard:?}")),
                out
            );
        }
    }
}

#[test]
fn an_angles_arrows_go_outside_by_choice_its_arc_run_on() {
    let edges = [
        Seen::Line([0.0, 0.0], [30.0, 0.0]),
        Seen::Line([0.0, 0.0], [0.0, 30.0]),
    ];
    let arcs = |g: &Group| {
        g.items
            .iter()
            .filter(|i| matches!(i, Item::Arc { .. }))
            .count()
    };
    let g = laid(
        AnnotationType::Angle,
        &edges,
        None,
        1.0,
        Standard::Iso,
        "90°",
    );
    assert!(!outside(&g, "angle, Auto"));
    assert_eq!(arcs(&g), 1);
    let g = laid(
        AnnotationType::Angle,
        &edges,
        Some(ArrowSide::Outside),
        1.0,
        Standard::Iso,
        "90°",
    );
    assert!(outside(&g, "angle, Outside"));
    // The arc and its run-on beyond each end.
    assert_eq!(arcs(&g), 3);
}

#[test]
fn a_radius_takes_no_arrow_choice() {
    let mut annotation = ViewAnnotation::new(1, AnnotationType::Radius, Vec::new());
    annotation.arrows = Some(ArrowSide::Outside);
    let why = annotation
        .check()
        .expect_err("a radius takes no arrow choice");
    assert!(why.contains("arrows inside or outside"), "{why}");
}
