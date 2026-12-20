// SPDX-License-Identifier: MIT
//! Tests of a drawing's units (mitcad#4900): typed lengths with feet and
//! inches and fractions, typed angles in every format with the base angle
//! and direction, every format shown and read again, and the conversion
//! to millimetres.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use super::*;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn some_close(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| close(a, b))
}

#[test]
fn units_have_names_and_millimetres() {
    for code in 0..=24 {
        let unit = Units::from_code(code).unwrap();
        assert_eq!(unit_by_name(unit_name(unit)), Some(unit), "{code}");
    }
    assert_eq!(unit_name(Units::Inches), "inches");
    assert_eq!(unit_by_name("Millimeters"), Some(Units::Millimeters));
    assert_eq!(unit_by_name("furlongs"), None);
    let inches = DrawingUnits::of(Units::Inches);
    assert_eq!(inches.mm_per_unit(), Some(25.4));
    assert!(close(inches.to_mm(2.0), 50.8));
    assert!(close(inches.from_mm(50.8), 2.0));
    let meters = DrawingUnits::of(Units::Meters);
    assert!(close(meters.to_mm(1.5), 1500.0));
    // Unitless: taken as millimetres where it meets them.
    let unitless = DrawingUnits::of(Units::Unitless);
    assert_eq!(unitless.mm_per_unit(), None);
    assert!(close(unitless.to_mm(7.0), 7.0));
    assert_eq!(DrawingUnits::default().unit, Units::Millimeters);
}

#[test]
fn lengths_are_typed_as_numbers_fractions_and_feet_and_inches() {
    let mm = DrawingUnits::default();
    assert_eq!(mm.parse_length("12.5"), Some(12.5));
    assert_eq!(mm.parse_length("1.25E+01"), Some(12.5));
    assert_eq!(mm.parse_length("3/4"), Some(0.75));
    assert_eq!(mm.parse_length("1-3/4"), Some(1.75));
    assert_eq!(mm.parse_length("1 3/4"), Some(1.75));
    assert_eq!(mm.parse_length("-1-1/2"), Some(-1.5));
    assert_eq!(mm.parse_length("-3/4"), Some(-0.75));
    // Feet and inches in a millimetre drawing: 6" is 152.4 mm.
    assert!(some_close(mm.parse_length("6\""), 152.4));

    let inches = DrawingUnits::of(Units::Inches);
    for (typed, want) in [
        ("12'6\"", 150.0),
        ("12'-6\"", 150.0),
        ("12'6", 150.0),
        ("12'", 144.0),
        ("6\"", 6.0),
        ("6.5\"", 6.5),
        ("1'6-1/2\"", 18.5),
        ("1'-6 1/2\"", 18.5),
        ("-1'6\"", -18.0),
        ("1/2\"", 0.5),
        ("1.5'", 18.0),
        ("10", 10.0),
    ] {
        assert!(some_close(inches.parse_length(typed), want), "{typed}");
    }
    // A foot drawing takes 12'6" as 12.5 feet; a unitless one as inches.
    let feet = DrawingUnits::of(Units::Feet);
    assert!(some_close(feet.parse_length("12'6\""), 12.5));
    let unitless = DrawingUnits::of(Units::Unitless);
    assert!(some_close(unitless.parse_length("1'"), 12.0));
    for bad in [
        "",
        "x",
        "1/0",
        "1/",
        "'",
        "\"",
        "1''",
        "1'2'",
        "--1",
        "1 / 2 / 3",
        "1-",
        "3/-4",
    ] {
        assert_eq!(inches.parse_length(bad), None, "{bad:?}");
    }
}

#[test]
fn angles_are_typed_in_every_format() {
    let degrees = DrawingUnits::default();
    assert!(some_close(degrees.parse_angle("90"), FRAC_PI_2));
    assert!(some_close(degrees.parse_angle("45°"), FRAC_PI_4));
    assert!(some_close(
        degrees.parse_angle("45d30'"),
        45.5f64.to_radians()
    ));
    assert!(some_close(
        degrees.parse_angle("10d0'36\""),
        10.01f64.to_radians()
    ));
    assert!(some_close(
        degrees.parse_angle("-30d"),
        -(30f64.to_radians())
    ));
    assert!(some_close(degrees.parse_angle("100g"), FRAC_PI_2));
    assert!(some_close(degrees.parse_angle("3.14159265358979r"), PI));
    // Bearings: the compass's, whatever the base.
    assert!(some_close(degrees.parse_angle("N"), FRAC_PI_2));
    assert!(some_close(degrees.parse_angle("w"), PI));
    assert!(some_close(degrees.parse_angle("N45dE"), FRAC_PI_4));
    assert!(some_close(degrees.parse_angle("N30W"), 120f64.to_radians()));
    assert!(some_close(
        degrees.parse_angle("S30dE"),
        300f64.to_radians()
    ));
    assert!(some_close(degrees.parse_angle("S30W"), 240f64.to_radians()));
    for bad in ["", "x", "N95E", "NE", "45d30", "g", "1e", "N45dQ"] {
        assert_eq!(degrees.parse_angle(bad), None, "{bad:?}");
    }

    // A plain number is in the drawing's angle unit.
    let grads = DrawingUnits {
        angle_format: AngleFormat::Gradians,
        ..DrawingUnits::default()
    };
    assert!(some_close(grads.parse_angle("50"), FRAC_PI_4));
    assert!(some_close(grads.parse_angle("45d"), FRAC_PI_4));
    let radians = DrawingUnits {
        angle_format: AngleFormat::Radians,
        ..DrawingUnits::default()
    };
    assert!(some_close(radians.parse_angle("1"), 1.0));

    // The base angle and the direction: 0 is north, clockwise (a compass).
    let compass = DrawingUnits {
        angle_base: FRAC_PI_2,
        angle_clockwise: true,
        ..DrawingUnits::default()
    };
    assert!(some_close(compass.parse_angle("0"), FRAC_PI_2));
    assert!(some_close(compass.parse_angle("90"), 0.0));
    // A bearing stays the compass's.
    assert!(some_close(compass.parse_angle("E"), 0.0));
    assert!(close(compass.to_user_angle(0.0), FRAC_PI_2));
    assert!(close(compass.to_user_angle(PI), 3.0 * FRAC_PI_2));
}

#[test]
fn every_format_shows_lengths_and_reads_them_again() {
    let mut units = DrawingUnits::of(Units::Inches);
    let shown = |units: &DrawingUnits, v: f64| units.show_length(v);
    assert_eq!(shown(&units, 12.5), "12.5000");
    assert_eq!(shown(&units, -0.00001), "0.0000");
    units.length_format = LengthFormat::Scientific;
    assert_eq!(shown(&units, 12.5), "1.2500E+01");
    assert_eq!(shown(&units, 0.0125), "1.2500E-02");
    assert_eq!(shown(&units, 9.99999), "1.0000E+01");
    units.length_format = LengthFormat::Engineering;
    units.length_precision = 2;
    assert_eq!(shown(&units, 15.5), "1'-3.50\"");
    assert_eq!(shown(&units, -150.0), "-12'-6.00\"");
    units.length_format = LengthFormat::Architectural;
    units.length_precision = 4;
    assert_eq!(shown(&units, 15.5), "1'-3 1/2\"");
    assert_eq!(shown(&units, 150.0), "12'-6\"");
    assert_eq!(shown(&units, 0.0625), "0'-0 1/16\"");
    assert_eq!(shown(&units, 0.0), "0'-0\"");
    units.length_format = LengthFormat::Fractional;
    assert_eq!(shown(&units, 12.75), "12 3/4");
    assert_eq!(shown(&units, -0.5), "-1/2");
    assert_eq!(shown(&units, 3.0), "3");

    // What is shown reads back to the value (at the format's precision).
    for format in [
        LengthFormat::Scientific,
        LengthFormat::Decimal,
        LengthFormat::Engineering,
        LengthFormat::Architectural,
        LengthFormat::Fractional,
    ] {
        let units = DrawingUnits {
            length_format: format,
            length_precision: 4,
            ..DrawingUnits::of(Units::Inches)
        };
        for v in [0.0, 1.5, -18.25, 150.0, 1234.5] {
            let text = units.show_length(v);
            assert!(
                some_close(units.parse_length(&text), v),
                "{format:?} {v} shown as {text}"
            );
        }
    }
    // Feet and inches of a millimetre drawing: 304.8 mm is a foot.
    let mm = DrawingUnits {
        length_format: LengthFormat::Engineering,
        length_precision: 1,
        ..DrawingUnits::default()
    };
    assert_eq!(mm.show_length(304.8), "1'-0.0\"");
}

#[test]
fn every_format_shows_angles_and_reads_them_again() {
    let mut units = DrawingUnits::default();
    assert_eq!(units.show_angle(FRAC_PI_4), "45");
    assert_eq!(units.show_angle(-FRAC_PI_2), "270");
    units.angle_precision = 2;
    assert_eq!(units.show_angle(0.5f64.to_radians()), "0.50");
    units.angle_format = AngleFormat::DegreesMinutesSeconds;
    units.angle_precision = 4;
    assert_eq!(units.show_angle(45.5f64.to_radians()), "45d30'0\"");
    units.angle_precision = 2;
    assert_eq!(units.show_angle(45.5f64.to_radians()), "45d30'");
    units.angle_format = AngleFormat::Gradians;
    assert_eq!(units.show_angle(FRAC_PI_2), "100.00g");
    units.angle_format = AngleFormat::Radians;
    units.angle_precision = 4;
    assert_eq!(units.show_angle(1.0), "1.0000r");
    units.angle_format = AngleFormat::Surveyor;
    units.angle_precision = 0;
    assert_eq!(units.show_angle(FRAC_PI_4), "N45dE");
    assert_eq!(units.show_angle(FRAC_PI_2), "N");
    assert_eq!(units.show_angle(240f64.to_radians()), "S30dW");

    for format in [
        AngleFormat::Degrees,
        AngleFormat::DegreesMinutesSeconds,
        AngleFormat::Gradians,
        AngleFormat::Radians,
        AngleFormat::Surveyor,
    ] {
        for clockwise in [false, true] {
            let units = DrawingUnits {
                angle_format: format,
                angle_precision: 8,
                angle_base: 0.3,
                angle_clockwise: clockwise,
                ..DrawingUnits::default()
            };
            for deg in [0.0, 10.0, 45.0, 135.0, 200.0, 300.0] {
                let a = f64::to_radians(deg);
                let text = units.show_angle(a);
                let back = units.parse_angle(&text).expect(&text);
                let turn = (back - a).rem_euclid(TAU);
                assert!(
                    turn < 1e-6 || TAU - turn < 1e-6,
                    "{format:?} {clockwise} {deg}° shown as {text}"
                );
            }
        }
    }
}

#[test]
fn the_formats_have_their_dxf_codes() {
    for code in 1..=5 {
        assert_eq!(LengthFormat::from_code(code).unwrap().code(), code);
    }
    assert_eq!(LengthFormat::from_code(6), None);
    for code in 0..=4 {
        assert_eq!(AngleFormat::from_code(code).unwrap().code(), code);
    }
    assert_eq!(AngleFormat::from_code(5), None);
    let json = serde_json::to_value(DrawingUnits::of(Units::Feet)).unwrap();
    assert_eq!(json["unit"], "feet");
    assert_eq!(json["length_format"], "decimal");
    let back: DrawingUnits = serde_json::from_value(json).unwrap();
    assert_eq!(back, DrawingUnits::of(Units::Feet));
    // Left out: a new drawing's.
    let empty: DrawingUnits = serde_json::from_str("{}").unwrap();
    assert_eq!(empty, DrawingUnits::default());
    assert!(serde_json::from_str::<DrawingUnits>(r#"{"unit": "cubits"}"#).is_err());
}
