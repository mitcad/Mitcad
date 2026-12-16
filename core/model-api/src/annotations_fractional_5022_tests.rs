// SPDX-License-Identifier: MIT
//! A drawing dimension's lengths as fractions (mitcad#5022, GitHub #1675),
//! with no kernel: a drawing's Length Display and Fraction Precision on an
//! inch sheet, a dimension's own display or unit over them, its alternate
//! units after its value, and what stays as it was (metric sheets, angles,
//! tolerance deviations, decimals).

use mitcad_model::expr::LengthUnit;
use mitcad_model_drawing::def::DrawingDefaults;
use mitcad_model_drawing::{Standard, Units as Sheet};
use serde_json::json;

use super::*;

const INCH: f64 = 25.4;

/// A sheet's units under a drawing of this display, precision and
/// standard.
fn sheet(symbol: &str, display: LengthDisplay, precision: Option<u8>, standard: Standard) -> Units {
    let defaults = DrawingDefaults {
        length_display: display,
        fraction_precision: precision,
        standard,
        ..DrawingDefaults::default()
    };
    Units::of_sheet(Sheet::by_symbol(symbol).unwrap().for_drawing(&defaults))
}

fn inches(display: LengthDisplay, precision: Option<u8>) -> Units {
    sheet("in", display, precision, Standard::Iso)
}

/// A length's words as the sheet writes them.
fn words(format: &AnnotationFormat, tolerance: Option<Tolerance>, mm: f64, units: Units) -> String {
    value_text(MeasureKind::Distance, format, tolerance.as_ref(), mm, units)
        .0
        .text
}

fn plain(mm: f64, units: Units) -> String {
    words(&AnnotationFormat::default(), None, mm, units)
}

fn own(
    display: Option<DimensionDisplay>,
    precision: Option<u8>,
    alternate: Option<DimensionDisplay>,
) -> AnnotationFormat {
    AnnotationFormat {
        length_display: display,
        fraction_precision: precision,
        alternate_units: alternate,
        ..AnnotationFormat::default()
    }
}

const FRACTIONAL: DimensionDisplay = DimensionDisplay::Display(LengthDisplay::FractionalInches);

/// The reported length on an inch sheet: `122.5 in` as before with
/// Decimals, `122 1/2"` with Fractional Inches, `10' 2 1/2"` with Feet and
/// Fractional Inches, under ISO and ASME alike; 1.6 inches at 1/16 and at
/// 1/2.
#[test]
fn an_inch_sheet_writes_its_lengths_in_the_drawings_display() {
    let length = 122.5 * INCH;
    assert_eq!(
        plain(length, inches(LengthDisplay::Decimal, None)),
        "122.5 in"
    );
    assert_eq!(
        plain(length, inches(LengthDisplay::FractionalInches, None)),
        "122 1/2\""
    );
    assert_eq!(
        plain(length, inches(LengthDisplay::FeetInches, None)),
        "10' 2 1/2\""
    );
    let asme = sheet("in", LengthDisplay::FractionalInches, None, Standard::Asme);
    assert_eq!(plain(length, asme), "122 1/2\"");
    let feet = sheet("ft", LengthDisplay::FeetInches, None, Standard::Iso);
    assert_eq!(plain(length, feet), "10' 2 1/2\"");
    // Each precision.
    assert_eq!(
        plain(
            1.6 * INCH,
            inches(LengthDisplay::FractionalInches, Some(16))
        ),
        "1 5/8\""
    );
    assert_eq!(
        plain(1.6 * INCH, inches(LengthDisplay::FractionalInches, Some(2))),
        "1 1/2\""
    );
    // A dimension's own precision over its drawing's.
    let sixteenths = inches(LengthDisplay::FractionalInches, Some(16));
    assert_eq!(
        words(&own(None, Some(2), None), None, 1.6 * INCH, sixteenths),
        "1 1/2\""
    );
    // With its prefix and own texts.
    let mut diameter = own(None, None, None);
    diameter.before = "2x".to_owned();
    let diameter_words = value_text(
        MeasureKind::Diameter,
        &diameter,
        None,
        0.75 * INCH,
        sixteenths,
    )
    .0
    .text;
    assert_eq!(diameter_words, "2x Ø3/4\"");
    // A hole callout's and a table's lengths: the sheet's length writes
    // them so too.
    assert_eq!(sixteenths.drawing().length(length), "122 1/2\"");
    assert_eq!(
        inches(LengthDisplay::Decimal, None)
            .drawing()
            .length(length),
        "122.5"
    );
}

/// What does not change: a metric sheet stays decimal whatever the
/// drawing's display, an angle stays in degrees, deviations and symmetric
/// tolerances stay decimals of the sheet's unit; Limits sizes are written
/// as fractions.
#[test]
fn metric_sheets_angles_and_tolerances_stay_decimal() {
    let metric = sheet(
        "mm",
        LengthDisplay::FractionalInches,
        Some(2),
        Standard::Iso,
    );
    assert_eq!(plain(12.0, metric), "12");
    assert_eq!(metric.drawing().length(12.0), "12");
    let fractional = inches(LengthDisplay::FractionalInches, Some(16));
    let angle = value_text(
        MeasureKind::Angle,
        &own(Some(FRACTIONAL), None, Some(FRACTIONAL)),
        None,
        std::f64::consts::FRAC_PI_4,
        fractional,
    )
    .0
    .text;
    assert_eq!(angle, "45°");
    let symmetric = Tolerance::Symmetric {
        value: 0.005 * INCH,
    };
    assert_eq!(
        words(
            &AnnotationFormat::default(),
            Some(symmetric),
            1.625 * INCH,
            fractional
        ),
        "1 5/8\" ±0.005"
    );
    let deviations = Tolerance::Deviations {
        upper: 0.01 * INCH,
        lower: -0.005 * INCH,
    };
    let (shown, _) = value_text(
        MeasureKind::Distance,
        &AnnotationFormat::default(),
        Some(&deviations),
        1.625 * INCH,
        fractional,
    );
    assert_eq!(shown.main, "1 5/8\"");
    assert_eq!(shown.upper.as_deref(), Some("+0.010"));
    assert_eq!(shown.lower.as_deref(), Some("-0.005"));
    let limits = Tolerance::Limits {
        upper: 0.0625 * INCH,
        lower: 0.0,
    };
    let (shown, _) = value_text(
        MeasureKind::Distance,
        &AnnotationFormat::default(),
        Some(&limits),
        1.6 * INCH,
        fractional,
    );
    assert_eq!(shown.upper.as_deref(), Some("1 11/16\""));
    assert_eq!(shown.lower.as_deref(), Some("1 5/8\""));
}

/// One dimension set to mm on a fractional inch sheet writes `12` while
/// the others stay fractional; with alternate units on it writes both,
/// `12 mm / 1/2"` at 1/2 and `12 mm / .47 in` with decimals (ASME drops the
/// inch value's leading zero, ISO keeps it).
#[test]
fn a_dimensions_own_unit_and_its_alternate_units() {
    let halves = inches(LengthDisplay::FractionalInches, Some(2));
    let mm = DimensionDisplay::Unit(LengthUnit::Millimetre);
    let inch = DimensionDisplay::Unit(LengthUnit::Inch);
    assert_eq!(words(&own(Some(mm), None, None), None, 12.0, halves), "12");
    assert_eq!(plain(12.0, halves), "1/2\"");
    assert_eq!(
        words(&own(Some(mm), None, Some(FRACTIONAL)), None, 12.0, halves),
        "12 mm / 1/2\""
    );
    let asme = sheet(
        "in",
        LengthDisplay::FractionalInches,
        Some(2),
        Standard::Asme,
    );
    assert_eq!(
        words(&own(Some(mm), None, Some(inch)), None, 12.0, asme),
        "12 mm / .47 in"
    );
    assert_eq!(
        words(&own(Some(mm), None, Some(inch)), None, 12.0, halves),
        "12 mm / 0.47 in"
    );
    // On a metric sheet as the reporter wrote it.
    let metric = Units::of_sheet(Sheet::MM.under(Standard::Asme));
    assert_eq!(
        words(&own(None, None, Some(inch)), None, 12.0, metric),
        "12 mm / .47 in"
    );
    assert_eq!(
        words(&own(None, Some(2), Some(FRACTIONAL)), None, 12.0, metric),
        "12 mm / 1/2\""
    );
    // Decimals of the sheet's unit on a fractional sheet, and a dimension
    // in feet and fractional inches on a metric sheet.
    let decimal = DimensionDisplay::Display(LengthDisplay::Decimal);
    assert_eq!(
        words(&own(Some(decimal), None, None), None, 1.6 * INCH, halves),
        "1.6 in"
    );
    let feet = DimensionDisplay::Display(LengthDisplay::FeetInches);
    assert_eq!(
        words(&own(Some(feet), None, None), None, 122.5 * INCH, metric),
        "10' 2 1/2\""
    );
    // Its own decimals in its own unit; the alternate's up to two.
    let mut centimetres = own(
        Some(DimensionDisplay::Unit(LengthUnit::Centimetre)),
        None,
        Some(inch),
    );
    centimetres.decimals = Some(2);
    assert_eq!(words(&centimetres, None, 12.0, halves), "1.20 cm / 0.47 in");
    // No alternate after a value replaced by a text.
    let mut replaced = own(None, None, Some(inch));
    replaced.replace = Some("SEE NOTE".to_owned());
    assert_eq!(words(&replaced, None, 12.0, metric), "SEE NOTE");
}

/// The panel's format edits: each field set, and `null` back to its
/// drawing's, its sheet's, none.
#[test]
fn a_format_edit_sets_and_clears_the_display_fields() {
    let edit = |value: serde_json::Value| -> FormatEdit { serde_json::from_value(value).unwrap() };
    let mut format = AnnotationFormat::default();
    edit(json!({"length_display": "mm", "fraction_precision": 16, "alternate_units": "fractional_inches"}))
        .apply(&mut format);
    assert_eq!(
        format.length_display,
        Some(DimensionDisplay::Unit(LengthUnit::Millimetre))
    );
    assert_eq!(format.fraction_precision, Some(16));
    assert_eq!(format.alternate_units, Some(FRACTIONAL));
    // Kept in the file by name.
    let saved = serde_json::to_value(&format).unwrap();
    assert_eq!(saved["length_display"], "mm");
    assert_eq!(saved["alternate_units"], "fractional_inches");
    // Another edit leaves them.
    edit(json!({"decimals": 2})).apply(&mut format);
    assert_eq!(format.fraction_precision, Some(16));
    edit(json!({"length_display": null, "fraction_precision": null, "alternate_units": null}))
        .apply(&mut format);
    assert_eq!(format.length_display, None);
    assert_eq!(format.fraction_precision, None);
    assert_eq!(format.alternate_units, None);
    assert!(serde_json::from_value::<FormatEdit>(json!({"length_display": "yd"})).is_err());
}
