// SPDX-License-Identifier: MIT
//! Tests of the modify commands' transforms (mitcad#4741): every entity
//! kind moved and moved back, the places of the kinds drawn by their
//! geometry turned, scaled and mirrored with them, and each kind's own
//! rules (arcs' angles, ellipses' parameters, bulges, text by
//! `$MIRRTEXT`, block references' scale, viewports, extended data).

use std::f64::consts::{FRAC_PI_2, PI};

use serde_json::Value as Json;

use super::*;
use crate::entity::*;
use crate::entity_tests::{Names, every_kind};
use crate::handle::Handle;
use crate::raw::XData;
use crate::rect::Rect;
use crate::store::StoreItem;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn near_p(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn names() -> Names {
    Names {
        layer: Handle(0x10),
        text_style: Handle(0x11),
        dim_style: Handle(0x12),
        block: Handle(0x13),
    }
}

/// Two saved forms alike, their numbers within 1e-9.
fn near_json(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Number(x), Json::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() <= 1e-9 * x.abs().max(1.0),
            _ => x == y,
        },
        (Json::Array(x), Json::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| near_json(x, y))
        }
        (Json::Object(x), Json::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| near_json(v, w)))
        }
        _ => a == b,
    }
}

fn json(kind: &EntityKind) -> Json {
    serde_json::to_value(kind).expect("an entity kind is written")
}

fn mapped_rect(m: &Similarity, r: Rect) -> Rect {
    Rect::of_points(r.corners().map(|p| m.apply(p))).expect("four corners")
}

fn near_rect(a: Rect, b: Rect) -> bool {
    let tolerance = 1e-9 * a.size().max(1.0);
    (0..2).all(|i| {
        (a.min[i] - b.min[i]).abs() <= tolerance && (a.max[i] - b.max[i]).abs() <= tolerance
    })
}

/// Every kind but a region and an unknown entity moves exactly and back;
/// those two are refused and stay.
#[test]
fn every_kind_moves_and_moves_back() {
    let there = Similarity::translation([16.5, -8.25]);
    let back = Similarity::translation([-16.5, 8.25]);
    for e in every_kind(0x100, &names()) {
        let before = json(&e.kind);
        let mut kind = e.kind.clone();
        if matches!(kind, EntityKind::Region(_) | EntityKind::Unknown(_)) {
            assert!(kind.refuses(&there).is_some(), "{}", kind.dxf_type());
            assert!(!kind.transform(&there, false));
            assert_eq!(json(&kind), before);
            continue;
        }
        assert!(kind.refuses(&there).is_none(), "{}", kind.dxf_type());
        assert!(kind.transform(&there, false), "{}", kind.dxf_type());
        assert!(
            !near_json(&json(&kind), &before),
            "{} moved",
            kind.dxf_type()
        );
        assert!(kind.transform(&back, false));
        assert!(
            near_json(&json(&kind), &before),
            "{} back where it was",
            kind.dxf_type()
        );
    }
}

/// The kinds placed by their geometry alone: their extent goes with a
/// quarter turn, a scale and (text left out, it stays readable) a mirror.
#[test]
fn the_geometry_of_each_kind_goes_with_the_transform() {
    let turn = Similarity::rotation([3.0, 4.0], FRAC_PI_2);
    let grow = Similarity::scaling([1.0, -2.0], 2.5);
    let mirror = Similarity::mirror([2.0, 0.0], [2.0, 1.0]).unwrap();
    let flip = Similarity::mirror([0.0, -1.0], [1.0, -1.0]).unwrap();
    let mut checked = 0;
    for e in every_kind(0x100, &names()) {
        let text = matches!(
            e.kind,
            EntityKind::Text(_) | EntityKind::MText(_) | EntityKind::AttDef(_)
        );
        let geometric = matches!(
            e.kind,
            EntityKind::Line(_)
                | EntityKind::Polyline(_)
                | EntityKind::Circle(_)
                | EntityKind::Arc(_)
                | EntityKind::Ellipse(_)
                | EntityKind::Spline(_)
                | EntityKind::Point(_)
                | EntityKind::Hatch(_)
                | EntityKind::Leader(_)
                | EntityKind::Wipeout(_)
                | EntityKind::Solid(_)
                | EntityKind::Trace(_)
                | EntityKind::Image(_)
        );
        if !geometric && !text {
            continue;
        }
        let Some(before) = e.extent().rect() else {
            continue;
        };
        let maps: Vec<&Similarity> = if text {
            vec![&turn, &grow]
        } else {
            vec![&turn, &grow, &mirror, &flip]
        };
        for m in maps {
            let mut moved = e.clone();
            assert!(moved.kind.transform(m, false));
            let after = moved
                .extent()
                .rect()
                .expect("a bounded entity stays bounded");
            assert!(
                near_rect(after, mapped_rect(m, before)),
                "{} by {m:?}: {after:?}",
                e.kind.dxf_type()
            );
        }
        checked += 1;
    }
    assert!(checked >= 15, "{checked} kinds checked");
}

#[test]
fn a_line_turns_about_the_base_point() {
    let mut kind = EntityKind::Line(Line {
        start: [1.0, 0.0],
        end: [11.0, 0.0],
    });
    kind.transform(&Similarity::rotation([1.0, 0.0], FRAC_PI_2), false);
    let EntityKind::Line(l) = kind else {
        unreachable!()
    };
    assert!(near_p(l.start, [1.0, 0.0]));
    assert!(near_p(l.end, [1.0, 10.0]));
}

/// A mirror swaps an arc's ends, so that it still runs counter-clockwise.
#[test]
fn an_arc_keeps_its_sense_in_a_mirror() {
    let mut kind = EntityKind::Arc(Arc {
        center: [2.0, 0.0],
        radius: 1.0,
        start_angle: 0.0,
        end_angle: FRAC_PI_2,
    });
    kind.transform(&Similarity::mirror([0.0, 0.0], [0.0, 1.0]).unwrap(), false);
    let EntityKind::Arc(a) = kind else {
        unreachable!()
    };
    assert!(near_p(a.center, [-2.0, 0.0]));
    assert!(near(a.start_angle, FRAC_PI_2), "{}", a.start_angle);
    assert!(near(a.end_angle, PI), "{}", a.end_angle);
    // Scaled: the radius with it, the angles kept.
    let mut kind = EntityKind::Arc(a);
    kind.transform(&Similarity::scaling([0.0, 0.0], 3.0), false);
    let EntityKind::Arc(a) = kind else {
        unreachable!()
    };
    assert!(near(a.radius, 3.0));
    assert!(near(a.start_angle, FRAC_PI_2));
}

/// A mirrored elliptical arc runs over the mirrored parameters.
#[test]
fn an_elliptical_arc_mirrors_its_parameters() {
    let e = Ellipse {
        center: [0.0, 0.0],
        major_axis: [4.0, 0.0],
        ratio: 0.5,
        start: 0.25,
        end: 1.5,
    };
    let mut kind = EntityKind::Ellipse(e.clone());
    kind.transform(&Similarity::mirror([0.0, 0.0], [1.0, 0.0]).unwrap(), false);
    let EntityKind::Ellipse(m) = kind else {
        unreachable!()
    };
    assert!(near_p(m.major_axis, [4.0, 0.0]));
    assert!(near(m.ratio, 0.5));
    // Over the x axis: the point at t goes to the point at -t.
    assert!(near(m.start, norm_angle(-1.5)));
    assert!(near(m.end, norm_angle(-0.25)));
    // A whole ellipse stays whole.
    let mut whole = EntityKind::Ellipse(Ellipse {
        start: 0.0,
        end: std::f64::consts::TAU,
        ..e
    });
    whole.transform(&Similarity::mirror([0.0, 0.0], [1.0, 0.0]).unwrap(), false);
    let EntityKind::Ellipse(w) = whole else {
        unreachable!()
    };
    assert!(near(w.start, 0.0) && near(w.end, std::f64::consts::TAU));
}

/// A mirror turns a polyline's bulges over; a scale scales its widths.
#[test]
fn a_polyline_keeps_its_arcs_and_widths() {
    let polyline = Polyline {
        vertices: vec![
            Vertex {
                at: [0.0, 0.0],
                bulge: 0.5,
                start_width: 0.25,
                end_width: 0.5,
            },
            Vertex::at([10.0, 0.0]),
        ],
        closed: false,
        width: 1.0,
        linetype_gen: false,
        curve: None,
    };
    let mut kind = EntityKind::Polyline(polyline);
    kind.transform(&Similarity::mirror([0.0, 0.0], [0.0, 1.0]).unwrap(), false);
    kind.transform(&Similarity::scaling([0.0, 0.0], 2.0), false);
    let EntityKind::Polyline(p) = kind else {
        unreachable!()
    };
    assert!(near(p.vertices[0].bulge, -0.5));
    assert!(near(p.vertices[0].start_width, 0.5));
    assert!(near(p.vertices[0].end_width, 1.0));
    assert!(near(p.width, 2.0));
    assert!(near_p(p.vertices[1].at, [-20.0, 0.0]));
}

fn text(at: P2, rotation: f64) -> Text {
    let mut t = every_kind(0x100, &names())
        .into_iter()
        .find_map(|e| match e.kind {
            EntityKind::Text(t) => Some(t),
            _ => None,
        })
        .expect("every_kind has a text");
    t.at = at;
    t.align_at = None;
    t.rotation = rotation;
    t.flags = 0;
    t
}

/// `$MIRRTEXT` 0: a mirrored text reads left to right at its mirrored
/// place; 1: it is mirrored, backwards or upside down.
#[test]
fn text_in_a_mirror_follows_mirrtext() {
    let across_y = Similarity::mirror([0.0, 0.0], [0.0, 1.0]).unwrap();
    let across_x = Similarity::mirror([0.0, 0.0], [1.0, 0.0]).unwrap();

    let mut kind = EntityKind::Text(text([10.0, 5.0], 0.0));
    kind.transform(&across_y, false);
    let EntityKind::Text(t) = kind else {
        unreachable!()
    };
    assert!(near_p(t.at, [-10.0, 5.0]));
    assert!(near(t.rotation, 0.0), "readable: {}", t.rotation);
    assert_eq!(t.flags, 0);

    let mut kind = EntityKind::Text(text([10.0, 5.0], 0.0));
    kind.transform(&across_y, true);
    let EntityKind::Text(t) = kind else {
        unreachable!()
    };
    assert!(near(t.rotation, 0.0));
    assert_eq!(t.flags, 2, "backwards");

    let mut kind = EntityKind::Text(text([10.0, 5.0], 0.0));
    kind.transform(&across_x, true);
    let EntityKind::Text(t) = kind else {
        unreachable!()
    };
    assert!(near_p(t.at, [10.0, -5.0]));
    assert!(near(t.rotation, 0.0));
    assert_eq!(t.flags, 4, "upside down");

    // A text at a slant, kept readable: along the mirrored baseline.
    let mut kind = EntityKind::Text(text([0.0, 0.0], 0.5));
    kind.transform(&across_x, false);
    let EntityKind::Text(t) = kind else {
        unreachable!()
    };
    assert!(near(t.rotation, norm_angle(-0.5)));
    assert_eq!(t.flags, 0);

    // Turned: the rotation turns, nothing else changes.
    let mut kind = EntityKind::Text(text([1.0, 0.0], 0.0));
    kind.transform(&Similarity::rotation([0.0, 0.0], FRAC_PI_2), true);
    let EntityKind::Text(t) = kind else {
        unreachable!()
    };
    assert!(near(t.rotation, FRAC_PI_2));
    assert!(near_p(t.at, [0.0, 1.0]));
    assert_eq!(t.flags, 0);
}

/// A mirrored block reference: its x scale negative, its column spacing
/// with it.
#[test]
fn a_block_reference_takes_the_mirror_in_its_scale() {
    let mut insert = every_kind(0x100, &names())
        .into_iter()
        .find_map(|e| match e.kind {
            EntityKind::Insert(i) => Some(i),
            _ => None,
        })
        .expect("every_kind has a block reference");
    insert.at = [5.0, 0.0];
    insert.scale = [1.0, 2.0];
    insert.rotation = 0.0;
    insert.column_spacing = 3.0;
    insert.row_spacing = 4.0;
    let mut kind = EntityKind::Insert(insert);
    kind.transform(&Similarity::mirror([0.0, 0.0], [0.0, 1.0]).unwrap(), false);
    let EntityKind::Insert(i) = kind else {
        unreachable!()
    };
    assert!(near_p(i.at, [-5.0, 0.0]));
    assert!(near(i.scale[0], -1.0) && near(i.scale[1], 2.0));
    assert!(near(i.rotation.sin(), 0.0) && i.rotation.cos() > 0.0);
    assert!(near(i.column_spacing, -3.0));
    assert!(near(i.row_spacing, 4.0));
    // Turned and scaled.
    let mut kind = EntityKind::Insert(i);
    kind.transform(&Similarity::rotation([0.0, 0.0], FRAC_PI_2), false);
    kind.transform(&Similarity::scaling([0.0, 0.0], 2.0), false);
    let EntityKind::Insert(i) = kind else {
        unreachable!()
    };
    assert!(near(i.rotation, FRAC_PI_2));
    assert!(near(i.scale[0], -2.0) && near(i.scale[1], 4.0));
    assert!(near(i.row_spacing, 8.0));
}

/// A sheet's viewport moves and scales; a turn or a mirror is refused.
#[test]
fn a_viewport_stays_upright() {
    let viewport = every_kind(0x100, &names())
        .into_iter()
        .find(|e| matches!(e.kind, EntityKind::Viewport(_)))
        .expect("every_kind has a viewport");
    let mut kind = viewport.kind;
    assert!(
        kind.refuses(&Similarity::rotation([0.0, 0.0], 0.5))
            .is_some()
    );
    assert!(
        kind.refuses(&Similarity::mirror([0.0, 0.0], [0.0, 1.0]).unwrap())
            .is_some()
    );
    assert!(!kind.transform(&Similarity::rotation([0.0, 0.0], PI), false));
    let EntityKind::Viewport(before) = kind.clone() else {
        unreachable!()
    };
    assert!(kind.transform(&Similarity::scaling([0.0, 0.0], 2.0), false));
    let EntityKind::Viewport(v) = kind else {
        unreachable!()
    };
    // Twice as large, twice as far from the base point; as much of the
    // model in it.
    assert!(near_p(
        v.center,
        [2.0 * before.center[0], 2.0 * before.center[1]]
    ));
    assert!(near(v.width, 2.0 * before.width) && near(v.height, 2.0 * before.height));
    assert!(near(v.view_height, before.view_height));
}

/// A dimension: its points mapped, a length measured scaled, an angle
/// kept; in a mirror its oblique and text angles change sign.
#[test]
fn a_dimension_scales_its_length_and_keeps_its_angle() {
    let dimension = every_kind(0x100, &names())
        .into_iter()
        .find_map(|e| match e.kind {
            EntityKind::Dimension(d) => Some(d),
            _ => None,
        })
        .expect("every_kind has a dimension");
    let mut d = dimension.clone();
    d.measurement = Some(10.0);
    d.oblique = 0.25;
    d.text_rotation = 0.5;
    let definition = d.definition;
    let mut kind = EntityKind::Dimension(d.clone());
    kind.transform(&Similarity::scaling([0.0, 0.0], 2.0), false);
    let EntityKind::Dimension(scaled) = kind else {
        unreachable!()
    };
    assert_eq!(scaled.measurement, Some(20.0));
    assert!(near_p(
        scaled.definition,
        [2.0 * definition[0], 2.0 * definition[1]]
    ));

    let mut angular = d.clone();
    angular.kind = DimKind::Angular;
    let mut kind = EntityKind::Dimension(angular);
    kind.transform(&Similarity::scaling([0.0, 0.0], 2.0), false);
    let EntityKind::Dimension(angular) = kind else {
        unreachable!()
    };
    assert_eq!(angular.measurement, Some(10.0));

    let mut kind = EntityKind::Dimension(d);
    kind.transform(&Similarity::mirror([0.0, 0.0], [0.0, 1.0]).unwrap(), false);
    let EntityKind::Dimension(mirrored) = kind else {
        unreachable!()
    };
    assert!(near(mirrored.oblique, -0.25));
    assert!(near(mirrored.text_rotation, -0.5));
}

/// Other applications' world points, displacements, directions,
/// distances and scale factors follow DXF's rules; other groups stay.
#[test]
fn extended_data_follows_its_group_codes() {
    let mut attached = crate::raw::Attached {
        xdata: vec![XData {
            app: "APP".to_string(),
            groups: vec![
                RawGroup(1000, "1.5".to_string()),
                RawGroup(1011, "1".to_string()),
                RawGroup(1021, "0".to_string()),
                RawGroup(1012, "1".to_string()),
                RawGroup(1022, "0".to_string()),
                RawGroup(1013, "2".to_string()),
                RawGroup(1023, "0".to_string()),
                RawGroup(1041, "3".to_string()),
                RawGroup(1042, "0.5".to_string()),
                RawGroup(1040, "7".to_string()),
            ],
        }],
        ..Default::default()
    };
    let m = Similarity::rotation([0.0, 0.0], FRAC_PI_2)
        .then(&Similarity::scaling([0.0, 0.0], 2.0))
        .then(&Similarity::translation([10.0, 0.0]));
    transform_xdata(&mut attached, &m);
    let values: Vec<f64> = attached.xdata[0]
        .groups
        .iter()
        .map(|g| g.1.parse::<f64>().unwrap())
        .collect();
    let expected = [1.5, 10.0, 2.0, 0.0, 2.0, 0.0, 1.0, 6.0, 1.0, 7.0];
    for (got, want) in values.iter().zip(expected) {
        assert!(near(*got, want), "{values:?}");
    }
    // A move leaves displacements, directions and distances.
    let before = attached.clone();
    transform_xdata(&mut attached, &Similarity::translation([1.0, 1.0]));
    assert_eq!(attached.xdata[0].groups[3], before.xdata[0].groups[3]);
    assert_eq!(attached.xdata[0].groups[7], before.xdata[0].groups[7]);
    assert_ne!(attached.xdata[0].groups[1], before.xdata[0].groups[1]);
}

/// The similarities themselves: composed in order, a mirror over a line,
/// angles mapped and kept from 0 to a whole turn.
#[test]
fn similarities_compose_and_map_angles() {
    let m = Similarity::translation([1.0, 0.0]).then(&Similarity::rotation([0.0, 0.0], FRAC_PI_2));
    assert!(near_p(m.apply([0.0, 0.0]), [0.0, 1.0]));
    assert!(!m.mirrors());
    assert!(near(m.factor(), 1.0));
    let mirror = Similarity::mirror([0.0, 1.0], [1.0, 2.0]).unwrap();
    assert!(mirror.mirrors());
    assert!(near_p(mirror.apply([0.0, 1.0]), [0.0, 1.0]));
    assert!(near_p(mirror.apply([1.0, 0.0]), [-1.0, 2.0]));
    assert!(near(mirror.angle(0.0), FRAC_PI_2));
    assert!(Similarity::mirror([1.0, 1.0], [1.0, 1.0]).is_none());
    let grow = Similarity::scaling([1.0, 1.0], 3.0);
    assert!(near(grow.factor(), 3.0));
    assert!(near_p(grow.apply([2.0, 1.0]), [4.0, 1.0]));
    assert!(near(norm_angle(-FRAC_PI_2), 3.0 * FRAC_PI_2));
    assert!(Similarity::translation([2.0, 3.0]).is_translation());
    assert!(!grow.is_translation());
}
