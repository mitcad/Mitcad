// SPDX-License-Identifier: MIT
//! The stored direction of horizontal and vertical distances and the
//! angles modulo a whole turn (mitcad#5804), on the definition alone:
//! reading an older file's distances, the plain negative numbers, the
//! solver's value and the measured one.

use std::f64::consts::{FRAC_PI_2, PI};

use super::def::SketchDef;
use super::directions::{absolute_of_negative, applied_value};
use super::solve::measure;
use super::values::ValueInput;
use super::*;

/// A sketch with p1 at the origin and p2 at `at`, with one horizontal
/// distance from p1 to p2 as `fields` give it (an older file's form).
fn read(at: [f64; 2], fields: serde_json::Value) -> SketchDef<String> {
    let mut def: SketchDef<String> = SketchDef::default();
    def.entities.push(Entity::point(EntityUid(1), [0.0, 0.0]));
    def.entities.push(Entity::point(EntityUid(2), at));
    def.dimensions.push(Dimension::new(
        ConstraintUid(1),
        DimensionKind::HorizontalDistance {
            a: Ref::Point(EntityUid(1)),
            b: Ref::Point(EntityUid(2)),
            signed: false,
            reversed: false,
        },
        Some("d1".to_owned()),
    ));
    let mut file = serde_json::to_value(&def).unwrap();
    let dimension = &mut file["dimensions"][0];
    assert!(dimension.get("signed").is_none(), "{dimension}");
    for (key, value) in fields.as_object().unwrap() {
        dimension[key] = value.clone();
    }
    serde_json::from_value(file).unwrap()
}

#[test]
fn an_older_unsigned_distance_takes_its_direction_from_the_saved_positions() {
    let left = read([-30.0, 5.0], serde_json::json!({}));
    assert_eq!(left.dimensions[0].kind.stored_direction(), Some(true));
    let right = read([30.0, 5.0], serde_json::json!({}));
    assert_eq!(right.dimensions[0].kind.stored_direction(), Some(false));
    // Level points measure toward b.
    let level = read([0.0, 5.0], serde_json::json!({}));
    assert_eq!(level.dimensions[0].kind.stored_direction(), Some(false));
    // Written with the direction: read again, it stays.
    let written = serde_json::to_value(&left).unwrap();
    assert_eq!(written["dimensions"][0]["signed"], true, "{written}");
    assert_eq!(written["dimensions"][0]["reversed"], true, "{written}");
    let again: SketchDef<String> = serde_json::from_value(written).unwrap();
    assert_eq!(again.dimensions[0].kind, left.dimensions[0].kind);
}

#[test]
fn an_older_signed_distance_keeps_b_minus_a() {
    let signed = read([-30.0, 5.0], serde_json::json!({"signed": true}));
    assert_eq!(signed.dimensions[0].kind.stored_direction(), Some(false));
    let reversed = read([30.0, 5.0], serde_json::json!({"reversed": true}));
    assert_eq!(reversed.dimensions[0].kind.stored_direction(), Some(true));
}

#[test]
fn every_axis_distance_takes_any_finite_value() {
    for kind in [
        DimensionKind::HorizontalDistance {
            a: Ref::Point(EntityUid(1)),
            b: Ref::Point(EntityUid(2)),
            signed: false,
            reversed: false,
        },
        DimensionKind::VerticalDistance {
            a: Ref::Point(EntityUid(1)),
            b: Ref::Point(EntityUid(2)),
            signed: true,
            reversed: true,
        },
    ] {
        assert_eq!(kind.range(), ValueRange::Signed);
    }
}

#[test]
fn the_measure_follows_the_stored_direction() {
    let mut solved = solve::Solved::default();
    solved.points.insert(EntityUid(1), [0.0, 0.0]);
    solved.points.insert(EntityUid(2), [-30.0, 20.0]);
    let kind = |signed, reversed| DimensionKind::HorizontalDistance {
        a: Ref::Point(EntityUid(1)),
        b: Ref::Point(EntityUid(2)),
        signed,
        reversed,
    };
    assert_eq!(measure(&kind(true, false), &solved), Some(-30.0));
    assert_eq!(measure(&kind(true, true), &solved), Some(30.0));
    // One whose direction is still to be read measures the size.
    assert_eq!(measure(&kind(false, false), &solved), Some(30.0));
}

#[test]
fn a_plain_negative_number_is_its_size_and_an_expression_keeps_its_sign() {
    let name = |text: &str| ValueInput::Name(text.to_owned());
    assert_eq!(
        absolute_of_negative(&ValueInput::Number(-20.0)),
        Some(ValueInput::Number(20.0))
    );
    assert_eq!(absolute_of_negative(&name("-20")), Some(name("20")));
    assert_eq!(
        absolute_of_negative(&name(" -7.5 mm")),
        Some(name("7.5 mm"))
    );
    assert_eq!(absolute_of_negative(&ValueInput::Number(20.0)), None);
    assert_eq!(absolute_of_negative(&name("20 mm")), None);
    for kept in ["-w", "-(2 + 3)", "r * cos(a)", "-r * 2"] {
        assert_eq!(absolute_of_negative(&name(kept)), None, "{kept}");
    }
}

#[test]
fn angles_are_taken_modulo_a_whole_turn() {
    let deg = f64::to_radians;
    let angle = |v: f64| applied_value(ValueRange::Angle, deg(v)).to_degrees();
    for (value, holds) in [
        (45.0, 45.0),
        (180.0, 180.0),
        (270.0, 90.0),
        (315.0, 45.0),
        (-60.0, 60.0),
        (400.0, 40.0),
        (360.0, 0.0),
        (-180.0, 180.0),
    ] {
        assert!(
            (angle(value) - holds).abs() < 1e-9,
            "{value}: {}",
            angle(value)
        );
    }
    let sweep = |v: f64| applied_value(ValueRange::Sweep, deg(v)).to_degrees();
    for (value, holds) in [(90.0, 90.0), (400.0, 40.0), (-30.0, 330.0), (360.0, 0.0)] {
        assert!(
            (sweep(value) - holds).abs() < 1e-9,
            "{value}: {}",
            sweep(value)
        );
    }
    // Other kinds are as they are.
    assert_eq!(applied_value(ValueRange::Signed, -5.0), -5.0);
    assert_eq!(
        applied_value(ValueRange::Positive, 2.0 * PI + FRAC_PI_2),
        2.0 * PI + FRAC_PI_2
    );
}
