// SPDX-License-Identifier: MIT
//! The five-digit, modified four-digit, 6-series and 6A-series profiles
//! (mitcad#6187) against published coordinates, their designations, their
//! inputs as parameters and what is refused.
//!
//! The published rows were read on 2026-12-22 from the documents each table
//! here names. The tolerance of each is what its own rounding and its known
//! departure from the definition need, given beside it.

use std::f64::consts::PI;

use mitcad_model_base::notice::user_text_leaks;

use super::six_series::uniform_load;
use super::*;
use crate::expr::Unit;
use crate::geometry::{Curve2, dist};
use crate::ids::FeatureUid;
use crate::parameters::{ParamId, Parameters};
use crate::values::ValueInput;

const OWNER: FeatureUid = FeatureUid(1);
const DEFINED: UnitTrailingEdge = UnitTrailingEdge::AsDefined;

/// A station and both surfaces' points: x, then the upper and the lower
/// surface's x and y.
type Row = (f64, [f64; 4]);

fn naca(code: &str) -> AirfoilProfile<f64> {
    AirfoilProfile::from_designation(code).unwrap()
}

/// The surfaces are at the rows within `within`, and the curves within the
/// fit's tolerance more. The rows are in `unit`: 1, or 0.01 for percent.
fn check_rows(code: &str, rows: &[Row], unit: f64, within: f64) {
    let profile = naca(code);
    let surfaces = profile.surfaces(DEFINED).unwrap();
    let curves = UnitSection::new(&profile, DEFINED).unwrap();
    for (x, row) in rows {
        let [xu, yu, xl, yl] = row.map(|v| unit * v);
        for (side, curve, at) in [
            (Side::Upper, &curves.upper, [xu, yu]),
            (Side::Lower, &curves.lower, [xl, yl]),
        ] {
            let exact = surfaces.at(side, (unit * x).sqrt()).at;
            assert!(
                dist(exact, at) <= within,
                "{code} {side:?} at {x}: {exact:?}, not {at:?}"
            );
            let away = Curve2::Nurbs(curve.clone()).closest(at).1;
            assert!(
                away <= FIT_TOLERANCE + within,
                "{code} {side:?} at {x}: {away}"
            );
        }
    }
}

/// The curves pass the points `[x, upper y, lower y]`, in `unit`, within
/// `within`: a table by the abscissa of the surfaces.
fn check_points(code: &str, points: &[[f64; 3]], unit: f64, within: f64) {
    let curves = UnitSection::new(&naca(code), DEFINED).unwrap();
    let (upper, lower) = (Curve2::Nurbs(curves.upper), Curve2::Nurbs(curves.lower));
    for row in points {
        let [x, yu, yl] = row.map(|v| unit * v);
        for (curve, at) in [(&upper, [x, yu]), (&lower, [x, yl])] {
            let away = curve.closest(at).1;
            assert!(away <= within, "{code} at {at:?}: {away}");
        }
    }
}

// ---- Published coordinates ----

// The output of the public domain program naca456 1.0 for 23012,
// https://www.pdas.com/output/naca23012.txt ("COMBINED THICKNESS AND
// CAMBER"), six decimals.
const PDAS_23012: [Row; 10] = [
    (0.0001, [-0.000417, 0.001727, 0.000617, -0.001666]),
    (0.005, [0.001606, 0.013218, 0.008394, -0.010246]),
    (0.05, [0.044262, 0.046635, 0.055738, -0.023526]),
    (0.1, [0.097113, 0.063761, 0.102887, -0.029716]),
    (0.14, [0.139524, 0.070732, 0.140476, -0.034023]),
    (0.3, [0.301326, 0.075471, 0.298674, -0.044534]),
    (0.5, [0.501170, 0.063976, 0.498830, -0.041878]),
    (0.7, [0.700809, 0.043259, 0.699191, -0.030001]),
    (0.95, [0.950178, 0.009169, 0.949822, -0.006959]),
    (1.0, [1.000028, 0.001260, 0.999972, -0.001260]),
];

#[test]
fn a_23012_is_the_published_one() {
    // The program does not take the report's rounded factor 15.957 of the
    // mean line but one 0.06 % greater, 0.0012 % of the chord in the camber.
    check_rows("23012", &PDAS_23012, 1.0, 1.3e-5);
}

// NACA Report 537 (https://www.pdas.com/refs/rep537.pdf), figure 8: the
// reflexed 23112, in percent of the chord with two decimals.
#[allow(
    clippy::approx_constant,
    reason = "6.28 is an ordinate of the report's table, not 2 pi"
)]
const REPORT_537_23112: [[f64; 3]; 17] = [
    [1.25, 2.76, -1.19],
    [2.5, 3.72, -1.67],
    [5.0, 5.07, -2.11],
    [7.5, 6.01, -2.45],
    [10.0, 6.65, -2.72],
    [15.0, 7.43, -3.26],
    [20.0, 7.71, -3.77],
    [25.0, 7.74, -4.13],
    [30.0, 7.64, -4.37],
    [40.0, 7.10, -4.52],
    [50.0, 6.28, -4.33],
    [60.0, 5.25, -3.90],
    [70.0, 4.08, -3.23],
    [80.0, 2.85, -2.42],
    [90.0, 1.52, -1.39],
    [95.0, 0.83, -0.78],
    [100.0, 0.13, -0.13],
];
// The reflexed mean line 231 for a lift coefficient of 0.3: x and the
// height in percent with four decimals, and the slope
// (https://www.pdas.com/meanlines.html).
const PDAS_231: [[f64; 3]; 11] = [
    [0.0, 0.0, 0.3364],
    [0.5, 0.1639, 0.3195],
    [2.5, 0.7380, 0.2556],
    [5.0, 1.2865, 0.1848],
    [10.0, 1.9136, 0.0726],
    [15.0, 2.0788, 0.0],
    [20.0, 1.9794, -0.0332],
    [30.0, 1.6272, -0.0351],
    [50.0, 0.9576, -0.0312],
    [70.0, 0.4090, -0.0230],
    [90.0, 0.0669, -0.0105],
];

#[test]
fn a_reflexed_23112_is_the_published_one() {
    // The report's ordinates were worked out by hand: they lie up to
    // 0.03 % of the chord off its own formula, most of them under 0.02 %.
    check_points("23112", &REPORT_537_23112, 0.01, 3e-4);
    // The mean line, which is what differs from the 23012, to the last
    // decimal of a table made by a computer.
    let AirfoilProfile::NacaFiveDigit(five) = naca("23112") else {
        panic!("not a five-digit profile");
    };
    assert!(five.reflexed);
    for [x, height, slope] in PDAS_231 {
        let [y, dy, _] = five.shape().mean_line(0.01 * x);
        assert!((100.0 * y - height).abs() < 1e-4, "{x}: {y}");
        assert!((dy - slope).abs() < 1e-4, "{x}: {dy}");
    }
}

// NACA Report 492 (https://www.pdas.com/refs/rep492.pdf), table I: half the
// thickness of the 0012-63, four decimals.
const REPORT_492_0012_63: [[f64; 2]; 17] = [
    [0.0, 0.0],
    [0.0125, 0.0191],
    [0.025, 0.0265],
    [0.05, 0.0362],
    [0.075, 0.0428],
    [0.1, 0.0476],
    [0.15, 0.0541],
    [0.2, 0.0579],
    [0.3, 0.0600],
    [0.4, 0.0585],
    [0.5, 0.0541],
    [0.6, 0.0472],
    [0.7, 0.0381],
    [0.8, 0.0272],
    [0.9, 0.0148],
    [0.95, 0.0081],
    [1.0, 0.0012],
];
/// Table II of the same report: the coefficients a0 to a3 of the front of
/// the sections 20 % thick, six decimals.
const REPORT_492_FRONT: [(&str, [f64; 4]); 3] = [
    ("0020-63", [0.296900, -0.096082, -0.543310, 0.559395]),
    ("0020-65", [0.296900, -0.310275, 0.341700, -0.321820]),
    ("0020-33", [0.148450, 0.412103, -1.672610, 1.688690]),
];

#[test]
fn a_0012_63_is_the_published_one() {
    let points = REPORT_492_0012_63.map(|[x, y]| [x, y, -y]);
    // Half a unit of the last decimal, and at 20 % the report's 0.0579 for
    // its formula's 0.05802.
    check_points("0012-63", &points, 1.0, 1.25e-4);
    for (code, front) in REPORT_492_FRONT {
        let AirfoilProfile::NacaFourDigitModified(modified) = naca(code) else {
            panic!("not a modified four-digit profile");
        };
        for (a, b) in modified.shape().front.into_iter().zip(front) {
            // The report's sixth decimals are rounded on the way.
            assert!((a - b).abs() < 5e-6, "{code}: {a}, not {b}");
        }
    }
}

// NACA Report 824 (https://ntrs.nasa.gov/citations/19930090976), page 103:
// NACA 63₁-212, in percent with three decimals. The stations are those of
// the basic thickness form.
const REPORT_824_63_212: [Row; 26] = [
    (0.0, [0.0, 0.0, 0.0, 0.0]),
    (0.5, [0.417, 1.032, 0.583, -0.932]),
    (0.75, [0.657, 1.260, 0.843, -1.120]),
    (1.25, [1.145, 1.622, 1.355, -1.408]),
    (2.5, [2.378, 2.284, 2.622, -1.912]),
    (5.0, [4.863, 3.238, 5.137, -2.606]),
    (7.5, [7.358, 3.963, 7.642, -3.115]),
    (10.0, [9.859, 4.554, 10.141, -3.520]),
    (15.0, [14.868, 5.470, 15.132, -4.124]),
    (20.0, [19.882, 6.137, 20.118, -4.545]),
    (25.0, [24.900, 6.606, 25.100, -4.816]),
    (30.0, [29.920, 6.901, 30.080, -4.957]),
    (35.0, [34.941, 7.030, 35.059, -4.970]),
    (40.0, [39.962, 6.991, 40.038, -4.849]),
    (45.0, [44.982, 6.799, 45.018, -4.609]),
    (50.0, [50.000, 6.473, 50.000, -4.267]),
    (55.0, [55.016, 6.030, 54.984, -3.840]),
    (60.0, [60.029, 5.491, 59.971, -3.349]),
    (65.0, [65.038, 4.870, 64.962, -2.810]),
    (70.0, [70.043, 4.182, 69.957, -2.238]),
    (75.0, [75.045, 3.451, 74.955, -1.661]),
    (80.0, [80.042, 2.698, 79.958, -1.106]),
    (85.0, [85.035, 1.947, 84.965, -0.601]),
    (90.0, [90.025, 1.224, 89.975, -0.190]),
    (95.0, [95.012, 0.566, 94.988, 0.066]),
    (100.0, [100.0, 0.0, 100.0, 0.0]),
];

#[test]
fn a_63_212_is_the_published_one() {
    // Three decimals of a percent, and ordinates of the time that are up to
    // 0.004 % off a smooth curve.
    check_rows("63-212", &REPORT_824_63_212, 0.01, 4e-5);
}

// NACA Report 824 (https://ntrs.nasa.gov/citations/19930090976), pages 83 and
// 86, basic thickness forms, in percent of the chord: the station and half
// the thickness of the 65-012 and the 66-012.
const REPORT_824_THICKNESS: [[f64; 3]; 25] = [
    [0.5, 0.923, 0.906],
    [0.75, 1.109, 1.087],
    [1.25, 1.387, 1.358],
    [2.5, 1.875, 1.808],
    [5.0, 2.606, 2.496],
    [7.5, 3.172, 3.037],
    [10.0, 3.647, 3.496],
    [15.0, 4.402, 4.234],
    [20.0, 4.975, 4.801],
    [25.0, 5.406, 5.238],
    [30.0, 5.716, 5.568],
    [35.0, 5.912, 5.803],
    [40.0, 5.997, 5.947],
    [45.0, 5.949, 6.0],
    [50.0, 5.757, 5.965],
    [55.0, 5.412, 5.836],
    [60.0, 4.943, 5.588],
    [65.0, 4.381, 5.139],
    [70.0, 3.743, 4.515],
    [75.0, 3.059, 3.767],
    [80.0, 2.345, 2.944],
    [85.0, 1.63, 2.083],
    [90.0, 0.947, 1.234],
    [95.0, 0.356, 0.474],
    [100.0, 0.0, 0.0],
];

#[test]
fn a_65_012_and_a_66_012_are_the_published_ones() {
    for (column, code) in [(1, "65-012"), (2, "66-012")] {
        let surfaces = naca(code).surfaces(DEFINED).unwrap();
        for row in REPORT_824_THICKNESS {
            let [x, y] = [0.01 * row[0], 0.01 * row[column]];
            let at = surfaces.at(Side::Upper, x.sqrt()).at[1];
            // Most rows within 0.0035 %; the nose of the 65-012 and the row
            // at 65 % of the 66-012, which its neighbours do not follow,
            // within 0.01 %.
            assert!((at - y).abs() < 1e-4, "{code} {x}: {at}, not {y}");
        }
    }
}

// NASA TM 4741 (https://ntrs.nasa.gov/citations/19970008124), table I: half
// the thickness of the 64-012 by a program of NASA that shares nothing with
// the one the coefficients were fitted to; six decimals.
const TM_4741_64_012: [[f64; 2]; 14] = [
    [0.0005, 0.003153],
    [0.001, 0.004446],
    [0.005, 0.009758],
    [0.0125, 0.014909],
    [0.025, 0.020338],
    [0.05, 0.028084],
    [0.2, 0.051721],
    [0.3, 0.058400],
    [0.4, 0.059772],
    [0.6, 0.045476],
    [0.7, 0.033499],
    [0.8, 0.020294],
    [0.9, 0.007864],
    [0.95, 0.002884],
];

#[test]
fn a_6_series_thickness_is_that_of_another_program() {
    let surfaces = naca("64-012").surfaces(DEFINED).unwrap();
    for [x, y] in TM_4741_64_012 {
        let at = surfaces.at(Side::Upper, f64::sqrt(x)).at;
        // Both programs' own fits.
        assert!((at[1] - y).abs() < 6e-6, "{x}: {}, not {y}", at[1]);
        assert!((at[0] - x).abs() < 1e-15);
    }
}

// The output of naca456 1.0 for 63A010,
// https://www.pdas.com/output/naca63a010.txt: half the thickness, six
// decimals. Behind 95 % the program closes the section, which the definition
// does not.
const PDAS_63A010: [[f64; 2]; 14] = [
    [0.005, 0.008245],
    [0.0075, 0.009925],
    [0.0125, 0.012577],
    [0.025, 0.017425],
    [0.05, 0.024184],
    [0.1, 0.033290],
    [0.2, 0.044025],
    [0.3, 0.049154],
    [0.35, 0.049963],
    [0.5, 0.046109],
    [0.6, 0.039371],
    [0.7, 0.030403],
    [0.8, 0.020387],
    [0.9, 0.010302],
];
// The same for 63A409, https://www.pdas.com/output/naca63a409.txt.
const PDAS_63A409: [Row; 12] = [
    (0.005, [0.003604, 0.008468, 0.006396, -0.006219]),
    (0.0125, [0.010724, 0.013647, 0.014276, -0.008822]),
    (0.05, [0.047648, 0.028867, 0.052352, -0.014442]),
    (0.1, [0.097538, 0.041773, 0.102462, -0.017932]),
    (0.2, [0.197872, 0.058143, 0.202128, -0.020939]),
    (0.35, [0.348832, 0.069423, 0.351168, -0.020466]),
    (0.5, [0.499899, 0.068156, 0.500101, -0.014953]),
    (0.7, [0.700945, 0.051103, 0.699055, -0.003798]),
    (0.8, [0.801326, 0.037074, 0.798674, 0.000313]),
    (0.85, [0.851295, 0.028242, 0.848705, 0.000613]),
    (0.9, [0.900910, 0.019082, 0.899090, 0.000535]),
    (0.95, [0.950461, 0.009608, 0.949539, 0.000201]),
];
// NACA Report 903 (https://www.pdas.com/refs/rep903.pdf), in percent of the
// chord: the station and half the thickness of the 63A010 (table I), the
// 64A010 (table III) and the 65A010 (figure 2, basic thickness form). None of
// it was used in the fit of the coefficients.
const REPORT_903_THICKNESS: [[f64; 4]; 25] = [
    [0.5, 0.816, 0.804, 0.765],
    [0.75, 0.983, 0.969, 0.928],
    [1.25, 1.25, 1.225, 1.183],
    [2.5, 1.737, 1.688, 1.623],
    [5.0, 2.412, 2.327, 2.182],
    [7.5, 2.917, 2.805, 2.65],
    [10.0, 3.324, 3.199, 3.04],
    [15.0, 3.95, 3.813, 3.658],
    [20.0, 4.4, 4.272, 4.127],
    [25.0, 4.714, 4.606, 4.483],
    [30.0, 4.913, 4.837, 4.742],
    [35.0, 4.995, 4.968, 4.912],
    [40.0, 4.968, 4.995, 4.995],
    [45.0, 4.837, 4.894, 4.983],
    [50.0, 4.613, 4.684, 4.863],
    [55.0, 4.311, 4.388, 4.632],
    [60.0, 3.943, 4.021, 4.304],
    [65.0, 3.517, 3.597, 3.899],
    [70.0, 3.044, 3.127, 3.432],
    [75.0, 2.545, 2.623, 2.912],
    [80.0, 2.04, 2.103, 2.352],
    [85.0, 1.535, 1.582, 1.771],
    [90.0, 1.03, 1.062, 1.188],
    [95.0, 0.525, 0.541, 0.604],
    [100.0, 0.021, 0.021, 0.021],
];
// Its figure 3: the height in percent and the slope of the mean line a = 0.8
// (modified) for a lift coefficient of 1.
const REPORT_903_LINE: [[f64; 3]; 11] = [
    [1.25, 0.603, 0.39531],
    [5.0, 1.803, 0.27149],
    [10.0, 2.981, 0.20618],
    [20.0, 4.651, 0.13452],
    [50.0, 6.651, 0.00607],
    [70.0, 5.913, -0.08610],
    [75.0, 5.401, -0.12058],
    [80.0, 4.673, -0.18034],
    [85.0, 3.607, -0.23430],
    [90.0, 2.452, -0.24521],
    [95.0, 1.226, -0.24521],
];

#[test]
fn the_6a_series_is_the_published_one() {
    let half = |code: &str, x: f64| {
        let surfaces = naca(code).surfaces(DEFINED).unwrap();
        surfaces.at(Side::Upper, x.sqrt()).at[1]
    };
    // The coefficients' own fit: this program made the tables they are from.
    for [x, y] in PDAS_63A010 {
        let at = half("63A010", x);
        assert!((at - y).abs() < 1.6e-5, "{x}: {at}, not {y}");
    }
    // The report prints three decimals of a percent; its nose is up to
    // 0.012 % thinner than that of the later programs' mapping.
    for [station, rows @ ..] in REPORT_903_THICKNESS {
        let within = if station < 2.5 { 1.25e-4 } else { 7e-5 };
        for (code, y) in ["63A010", "64A010", "65A010"].into_iter().zip(rows) {
            let at = half(code, 0.01 * station);
            assert!((at - 0.01 * y).abs() < within, "{code} {station}: {at}");
        }
    }
    // At 95 % the program has begun to close the section: 0.0025 %.
    check_rows("63A409", &PDAS_63A409, 1.0, 2.7e-5);

    let AirfoilProfile::NacaSixASeries(mut six) = naca("63A409") else {
        panic!("not a 6A-series profile");
    };
    six.design_lift_coefficient = 1.0;
    for [x, height, slope] in REPORT_903_LINE {
        let [y, dy, _] = six.shape().mean_line(0.01 * x);
        assert!((100.0 * y - height).abs() < 1.1e-3, "{x}: {y}");
        assert!((dy - slope).abs() < 2e-5, "{x}: {dy}");
    }
}

// ---- Properties of the definitions ----

/// The lift coefficient a mean line is designed for and its moment about
/// the quarter chord, by thin airfoil theory from its slope.
fn lift_and_moment(slope: impl Fn(f64) -> f64) -> [f64; 2] {
    const PIECES: usize = 2000;
    let mut waves = [0.0; 2];
    for i in 0..PIECES {
        let angle = (i as f64 + 0.5) * PI / PIECES as f64;
        let slope = slope(0.5 * (1.0 - angle.cos()));
        waves[0] += 2.0 * slope * angle.cos() / PIECES as f64;
        waves[1] += 2.0 * slope * (2.0 * angle).cos() / PIECES as f64;
    }
    [PI * waves[0], 0.25 * PI * (waves[1] - waves[0])]
}

#[test]
fn a_mean_line_has_its_design_lift() {
    for a in [0.0, 0.3, 0.5, 0.8, 1.0] {
        let [lift, _] = lift_and_moment(|x| uniform_load(a, x)[1]);
        assert!((lift - 1.0).abs() < 1e-3, "a = {a}: {lift}");
    }
    // Between the places of the codes too, and the greatest camber is where
    // the profile says.
    for (place, reflexed) in [
        (0.05, false),
        (0.08, false),
        (0.15, false),
        (0.22, false),
        (0.25, false),
        (0.10, true),
        (0.12, true),
        (0.15, true),
        (0.23, true),
        (0.25, true),
    ] {
        let line = NacaFiveDigit {
            design_lift_coefficient: 0.6,
            camber_position_ratio: place,
            reflexed,
            thickness_ratio: 0.12,
        }
        .shape();
        let [lift, moment] = lift_and_moment(|x| line.mean_line(x)[1]);
        // The published factors are a little rounded, those of the places
        // at the front by up to 3 %.
        assert!((lift / 0.6 - 1.0).abs() < 0.03, "{place}: {lift}");
        if reflexed {
            assert!(moment.abs() < 3e-3, "{place}: {moment}");
        } else {
            assert!(moment < -0.005, "{place}: {moment}");
        }
        assert!(line.mean_line(place)[1].abs() < 2e-3, "{place}");
        assert!(line.mean_line(1.0)[0].abs() < 1e-15);
    }
}

#[test]
fn the_greatest_thickness_is_the_one_entered() {
    for code in [
        "63-006", "64-021", "65-018", "66-230", "63A010", "64A215", "65A106", "2412-34",
    ] {
        let profile = naca(code);
        let surfaces = profile.surfaces(DEFINED).unwrap();
        let mut entered = 0.0;
        profile
            .map_params("", &mut |field, value| {
                if field == "thickness_ratio" {
                    entered = *value;
                }
                Ok::<(), String>(())
            })
            .unwrap();
        let greatest = (1..500)
            .map(|i| f64::from(i) / 500.0)
            .map(|s| {
                dist(
                    surfaces.at(Side::Upper, s).at,
                    surfaces.at(Side::Lower, s).at,
                )
            })
            .fold(0.0, f64::max);
        assert!((greatest - entered).abs() < 1e-5, "{code}: {greatest}");
    }
}

#[test]
fn another_thickness_is_the_familys_own_and_not_a_scaled_one() {
    // Half the thickness at 0.5 % of the chord, in percent, by the thickness
    // forms of https://www.pdas.com/profiles.html: the 63-021 has 3.14 times
    // that of the 63-006, not 3.5 times.
    for (code, half) in [("63-006", 0.5039), ("63-021", 1.5829)] {
        let surfaces = naca(code).surfaces(DEFINED).unwrap();
        let at = 100.0 * surfaces.at(Side::Upper, 0.005f64.sqrt()).at[1];
        assert!((at - half).abs() < 1e-3, "{code}: {at}, not {half}");
    }
}

/// The derivatives a surface gives are those of its points.
#[test]
fn the_derivatives_are_exact() {
    const H: f64 = 1e-6;
    for code in [
        "23012",
        "23112",
        "2412-34",
        "63-412",
        "65-415 a=0.5",
        "63A409",
    ] {
        let surfaces = naca(code).surfaces(DEFINED).unwrap();
        let breaks = surfaces.breaks();
        for side in Side::BOTH {
            for i in 1..60 {
                let s = f64::from(i) / 60.0;
                if breaks.iter().any(|b| (b - s).abs() < 2.0 * H) {
                    continue;
                }
                let (a, b) = (surfaces.at(side, s - H).at, surfaces.at(side, s + H).at);
                let given = surfaces.at(side, s).derivative;
                let found: [f64; 2] = std::array::from_fn(|k| 0.5 * (b[k] - a[k]) / H);
                assert!(
                    dist(given, found) < 1.5e-6,
                    "{code} {side:?} {s}: {given:?}, not {found:?}"
                );
            }
            // The leading edge: one point, the direction from it.
            let nose = surfaces.at(side, 0.0);
            assert_eq!(nose.at, [0.0, 0.0]);
            let next = surfaces.at(side, H).at.map(|v| v / H);
            assert!(dist(next, nose.derivative) < 1.5e-4, "{code}");
        }
        let [up, down] = Side::BOTH.map(|side| surfaces.at(side, 0.0).derivative);
        assert!((up[0] + down[0]).abs() < 1e-15 && (up[1] + down[1]).abs() < 1e-15);
        assert!(up[1] > 0.0);
    }
}

// ---- The curves ----

#[test]
fn the_curves_stay_within_the_tolerance_everywhere() {
    for (code, edges) in [
        ("23012", &[DEFINED, UnitTrailingEdge::Thick(0.0)][..]),
        ("23112", &[DEFINED][..]),
        ("0012-63", &[DEFINED, UnitTrailingEdge::Thick(0.01)][..]),
        ("2409-34", &[DEFINED][..]),
        ("63-212", &[DEFINED, UnitTrailingEdge::Thick(0.004)][..]),
        ("65-415 a=0.5", &[DEFINED][..]),
        ("66-221", &[DEFINED][..]),
        ("63A010", &[DEFINED][..]),
        ("63A409", &[DEFINED, UnitTrailingEdge::Thick(0.0)][..]),
    ] {
        let profile = naca(code);
        for edge in edges {
            let surfaces = profile.surfaces(*edge).unwrap();
            let unit = UnitSection::new(&profile, *edge).unwrap();
            assert!(unit.deviation <= FIT_TOLERANCE);
            assert!(unit.upper.control.len() <= MAX_CONTROL);
            for (side, curve) in [(Side::Upper, &unit.upper), (Side::Lower, &unit.lower)] {
                let curve = Curve2::Nurbs(curve.clone());
                for i in 0..=70 {
                    let s = f64::from(i) / 70.0;
                    let away = curve.closest(surfaces.at(side, s).at).1;
                    // Between the points the fit looks at.
                    assert!(away <= 1.05 * FIT_TOLERANCE, "{code} {side:?} {s}: {away}");
                }
            }
        }
    }
}

fn placed(profile: AirfoilProfile<f64>, edge: TrailingEdge<f64>) -> Result<AirfoilSection, String> {
    AirfoilSection::new(&AirfoilDef {
        profile,
        trailing_edge: edge,
        placement: Placement {
            chord: 300.0,
            incidence_angle: 0.0,
            pivot_ratio: 0.0,
            x: 0.0,
            y: 0.0,
        },
    })
}

#[test]
fn every_family_has_the_three_trailing_edges() {
    // How thick the definition's own is, mm on a chord of 300 mm.
    for (code, standard) in [
        ("23012", 0.756),
        ("0012-63", 0.72),
        ("2412-63", 0.72),
        ("63-212", 0.0),
        ("63-012", 0.0),
        ("63A010", 0.126),
        ("63A409", 0.1134),
    ] {
        let made = placed(naca(code), TrailingEdge::Standard).unwrap();
        let thick = made.trailing_edge.map_or(0.0, |[a, b]| dist(a, b));
        assert!((thick - standard).abs() < 1e-9, "{code}: {thick}");
        // A 6-series section ends in a point, without a closing segment.
        assert_eq!(made.trailing_edge.is_none(), standard == 0.0, "{code}");
        assert_eq!(made.outline().len(), if standard == 0.0 { 2 } else { 3 });

        let sharp = placed(naca(code), TrailingEdge::Sharp).unwrap();
        assert!(sharp.trailing_edge.is_none(), "{code}");
        let end = |n: &crate::geometry::Nurbs| n.control[n.control.len() - 1];
        assert_eq!(end(&sharp.upper), end(&sharp.lower), "{code}");
        assert!(dist(end(&sharp.upper), [300.0, 0.0]) < 1e-9, "{code}");

        let custom = placed(naca(code), TrailingEdge::Custom { thickness: 1.0 }).unwrap();
        let [a, b] = custom.trailing_edge.unwrap();
        assert!((dist(a, b) - 1.0).abs() < 1e-9, "{code}");
    }
}

#[test]
fn a_root_and_a_tip_of_two_families_are_matched() {
    for (root, tip) in [
        ("23012", "63-212"),
        ("63-212", "63A409"),
        ("2412", "0012-63"),
        ("66-215", "65A210"),
    ] {
        let profiles = [naca(root), naca(tip)];
        let edge = UnitTrailingEdge::Thick(0.002);
        let units = UnitSection::matched(&[(&profiles[0], edge), (&profiles[1], edge)]).unwrap();
        assert_eq!(units[0].upper.knots, units[1].lower.knots, "{root} {tip}");
        assert!(units.iter().all(|u| u.deviation <= FIT_TOLERANCE));
        assert!(units[0].between(&units[1], 0.5).is_ok());
    }
}

// ---- Designations ----

#[test]
fn a_designation_is_read_and_given_back() {
    for code in [
        "23012",
        "23112",
        "21012",
        "43018",
        "0012-63",
        "0009-35",
        "2412-34",
        "63-212",
        "63-012",
        "64-006",
        "65-415",
        "66-221",
        "65-415 a=0.5",
        "63A010",
        "63A409",
        "64A212",
        "65A015",
    ] {
        let profile = naca(code);
        assert!(profile.check().is_ok(), "{code}");
        assert_eq!(profile.designation(), Some(format!("NACA {code}")));
    }
    // Other ways to write the same.
    for (text, code) in [
        ("naca 23012", "23012"),
        ("NACA 0012 - 63", "0012-63"),
        ("0012\u{2013}63", "0012-63"),
        ("63₁-212", "63-212"),
        ("631-212", "63-212"),
        ("NACA 63_1-212", "63-212"),
        ("65-415, a = 0.5", "65-415 a=0.5"),
        ("65-415 (a=0,5)", "65-415 a=0.5"),
        ("63-212 a=1", "63-212"),
        ("63a409", "63A409"),
        ("64₁A212", "64A212"),
        ("641A212", "64A212"),
    ] {
        assert_eq!(naca(text), naca(code), "{text}");
    }
}

#[test]
fn a_designation_is_a_preset_of_the_values() {
    let five = AirfoilProfile::NacaFiveDigit(NacaFiveDigit {
        design_lift_coefficient: 0.3,
        camber_position_ratio: 0.15,
        reflexed: true,
        thickness_ratio: 0.12,
    });
    assert_eq!(naca("23112"), five);
    let modified = |index| {
        AirfoilProfile::NacaFourDigitModified(NacaFourDigitModified {
            camber_ratio: 0.02,
            camber_position_ratio: 0.4,
            thickness_ratio: 0.09,
            leading_edge_index: index,
            thickness_position_ratio: 0.4,
        })
    };
    assert_eq!(naca("2409-34"), modified(3.0));
    let six = |a, thickness| {
        AirfoilProfile::NacaSixSeries(NacaSixSeries {
            series: SixSeries::S65,
            design_lift_coefficient: 0.4,
            uniform_load_ratio: a,
            thickness_ratio: thickness,
        })
    };
    assert_eq!(naca("65-415 a=0.5"), six(0.5, 0.15));
    let six_a = AirfoilProfile::NacaSixASeries(NacaSixASeries {
        series: SixASeries::S63A,
        design_lift_coefficient: 0.4,
        thickness_ratio: 0.09,
    });
    assert_eq!(naca("63A409"), six_a);
    // Entered by hand the same profile is the same section.
    assert_eq!(
        placed(six_a, TrailingEdge::Standard),
        placed(naca("63A409"), TrailingEdge::Standard)
    );
    // No code gives these: custom.
    for profile in [
        modified(3.5),
        modified(9.5),
        six(1.0, 0.125),
        six(0.333, 0.15),
    ] {
        assert!(profile.check().is_ok());
        assert_eq!(profile.designation(), None);
    }
    // Every family's first profile has a name.
    for family in AirfoilFamily::ALL {
        assert!(family.start().designation().is_some(), "{}", family.name());
    }
}

/// What is refused says why in plain words.
fn refused<T: std::fmt::Debug>(result: Result<T, String>, part: &str) {
    let error = result.unwrap_err();
    assert!(error.contains(part), "{error}");
    assert_eq!(user_text_leaks(&error), None, "{error}");
}

#[test]
fn unsupported_and_ambiguous_designations_are_refused() {
    for (code, part) in [
        ("03012", "a symmetric airfoil has a four-digit code"),
        ("23212", "simple mean line"),
        ("26012", "the camber position"),
        ("20012", "the camber position"),
        ("21112", "from 10 % to 25 %"),
        ("23000", "cannot be 00"),
        ("23012-64", "modified five-digit"),
        ("0012-03", "sharp leading edge"),
        ("0012-93", "three times"),
        ("0012-67", "from 2 for 20 %"),
        ("0012-6", "two digits after the hyphen"),
        ("0412-63", "symmetric airfoil"),
        ("16-012", "1-series"),
        ("67-015", "families 63, 64, 65 and 66"),
        ("66A010", "63A, 64A and 65A"),
        ("747A315", "7-series"),
        ("65,3-218", "comma"),
        ("65(216)-415", "parentheses"),
        ("63-21", "three digits"),
        ("64A005.92", "three digits"),
        ("63-200", "from 1 % to 30 %"),
        ("63-235", "from 1 % to 30 %"),
        ("63-212 a=1.5", "from 0 to 1"),
        ("63-212 a=", "from 0 to 1"),
        ("63A409 a=0.5", "one mean line"),
        ("2412 a=0.5", "only a 6-series"),
        ("631212", "four digits"),
        ("clark y", "four digits"),
    ] {
        refused(AirfoilProfile::from_designation(code), part);
    }
}

#[test]
fn values_out_of_range_are_refused() {
    let five = |lift, place, reflexed, thickness| {
        NacaFiveDigit {
            design_lift_coefficient: lift,
            camber_position_ratio: place,
            reflexed,
            thickness_ratio: thickness,
        }
        .check()
    };
    assert!(five(0.0, 0.05, false, 0.12).is_ok());
    refused(five(0.3, 15.0, false, 0.12), "15 % or 0.15");
    refused(five(0.3, 0.05, true, 0.12), "reflexed");
    refused(five(-0.1, 0.15, false, 0.12), "design lift");
    refused(five(0.3, 0.15, false, 12.0), "12 % or 0.12");
    refused(five(f64::NAN, 0.15, false, 0.12), "design lift");

    let modified = |index, place| {
        NacaFourDigitModified {
            camber_ratio: 0.0,
            camber_position_ratio: 0.0,
            thickness_ratio: 0.12,
            leading_edge_index: index,
            thickness_position_ratio: place,
        }
        .check()
    };
    refused(modified(0.0, 0.3), "leading edge index");
    refused(modified(11.0, 0.3), "leading edge index");
    refused(modified(6.0, 0.7), "from 20 % to 60 %");

    let six = |lift, a, thickness| {
        NacaSixSeries {
            series: SixSeries::S64,
            design_lift_coefficient: lift,
            uniform_load_ratio: a,
            thickness_ratio: thickness,
        }
        .check()
    };
    // Without lift the load means nothing.
    assert!(six(0.0, 5.0, 0.12).is_ok());
    refused(six(0.2, 5.0, 0.12), "uniform load");
    refused(six(0.2, 0.995, 0.12), "uniform load");
    refused(six(0.0, f64::NAN, 0.12), "uniform load");
    refused(six(3.0, 1.0, 0.12), "design lift");
    refused(six(0.2, 1.0, 0.31), "from 1 % to 30 %");

    // A mean line that turns tighter than the section is thick.
    let folded = AirfoilProfile::NacaFiveDigit(NacaFiveDigit {
        design_lift_coefficient: 1.5,
        camber_position_ratio: 0.05,
        reflexed: false,
        thickness_ratio: 0.21,
    });
    refused(UnitSection::new(&folded, DEFINED), "crosses itself");
}

// ---- Inputs, parameters and files ----

fn text(value: &str) -> ValueInput {
    ValueInput::Name(value.to_owned())
}

fn whole_def(profile: AirfoilProfile<ValueInput>) -> AirfoilDef<ValueInput> {
    AirfoilDef {
        profile,
        trailing_edge: TrailingEdge::Standard,
        placement: Placement {
            chord: ValueInput::Number(300.0),
            incidence_angle: ValueInput::Number(0.0),
            pivot_ratio: ValueInput::Number(0.25),
            x: ValueInput::Number(0.0),
            y: ValueInput::Number(0.0),
        },
    }
}

fn stored(
    profile: AirfoilProfile<ValueInput>,
    params: &mut Parameters,
    old: Option<&AirfoilDef<ParamId>>,
) -> AirfoilDef<ParamId> {
    whole_def(profile)
        .resolve(params, OWNER, "Sketch1", "", old)
        .unwrap()
        .def
}

#[test]
fn every_familys_values_are_unitless_parameters() {
    for family in AirfoilFamily::ALL {
        let mut params = Parameters::default();
        let def = stored(family.start().inputs(), &mut params, None);
        let mut count = 0;
        def.profile
            .map_params("", &mut |field, id| {
                assert_eq!(params.get(*id).unwrap().unit(), Unit::NONE, "{field}");
                count += 1;
                Ok::<(), String>(())
            })
            .unwrap();
        assert!(count >= 2, "{}", family.name());
        let values = def.values(&params).unwrap();
        assert_eq!(values.profile, family.start());
    }
}

#[test]
fn every_family_is_saved_and_read_back() {
    for (code, json) in [
        (
            "23012",
            serde_json::json!({"type": "naca_five_digit", "design_lift_coefficient": 0.3,
                "camber_position_ratio": 0.15, "thickness_ratio": 0.12}),
        ),
        (
            "23112",
            serde_json::json!({"type": "naca_five_digit", "design_lift_coefficient": 0.3,
                "camber_position_ratio": 0.15, "reflexed": true, "thickness_ratio": 0.12}),
        ),
        (
            "2409-34",
            serde_json::json!({"type": "naca_four_digit_modified", "camber_ratio": 0.02,
                "camber_position_ratio": 0.4, "thickness_ratio": 0.09,
                "leading_edge_index": 3.0, "thickness_position_ratio": 0.4}),
        ),
        (
            "65-415 a=0.5",
            serde_json::json!({"type": "naca_six_series", "series": "65",
                "design_lift_coefficient": 0.4, "uniform_load_ratio": 0.5,
                "thickness_ratio": 0.15}),
        ),
        (
            "63A409",
            serde_json::json!({"type": "naca_six_a_series", "series": "63A",
                "design_lift_coefficient": 0.4, "thickness_ratio": 0.09}),
        ),
    ] {
        assert_eq!(serde_json::to_value(naca(code)).unwrap(), json, "{code}");
        let read: AirfoilProfile<f64> = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(read, naca(code));
        // Another family's field is refused, not dropped.
        let mut wrong = json;
        wrong["sweep_ratio"] = serde_json::json!(0.1);
        assert!(serde_json::from_value::<AirfoilProfile<f64>>(wrong).is_err());
    }
}

/// A stored 2412 whose thickness and camber are the formulas given, and a
/// parameter of another feature, `Shared`, 0.15.
fn with_formulas(camber: &str, thickness: &str) -> (AirfoilDef<ParamId>, Parameters) {
    let mut params = Parameters::default();
    let shared = params
        .add_dimension("0.15", Unit::NONE, "", Some(FeatureUid(9)))
        .unwrap();
    params.rename(shared, "Shared").unwrap();
    let profile = AirfoilProfile::NacaFourDigit(NacaFourDigit {
        camber_ratio: text(camber),
        camber_position_ratio: text("40 %"),
        thickness_ratio: text(thickness),
    });
    let def = stored(profile, &mut params, None);
    (def, params)
}

#[test]
fn a_preset_of_another_family_keeps_the_formulas_it_can() {
    let (def, mut params) = with_formulas("Shared / 5", "Thick = Shared * 0.6");
    let current = def.profile.inputs_of(&params);
    let apply = |formulas| {
        apply_preset(
            &params,
            Some(OWNER),
            Some(&current),
            &naca("63-212"),
            formulas,
        )
    };
    let applied = apply(Formulas::Keep);
    // The thickness, which both families have, stays a formula, 9 %.
    let kept: Vec<_> = applied.kept.iter().map(|k| k.field.as_str()).collect();
    assert_eq!(kept, ["thickness_ratio"]);
    // The camber has no place in a 6-series profile, and that is said; the
    // camber's place was a plain number, and is not.
    let dropped: Vec<_> = applied.dropped.iter().map(|d| d.field.as_str()).collect();
    assert_eq!(dropped, ["camber_ratio"]);
    let thickness = params.find("Thick").unwrap();
    let edited = stored(applied.profile, &mut params, Some(&def));
    let AirfoilProfile::NacaSixSeries(six) = &edited.profile else {
        panic!("not a 6-series profile");
    };
    assert_eq!(six.thickness_ratio, thickness);
    assert_eq!(params.get(thickness).unwrap().expression(), "Shared * 0.6");
    let values = edited.values(&params).unwrap().profile;
    assert_eq!(values.designation(), Some("NACA 63-209".to_owned()));
    assert_eq!(edited.placement, def.placement);
}

#[test]
fn a_preset_of_another_family_replaces_formulas_when_asked() {
    let (def, mut params) = with_formulas("Shared / 5", "Shared * 0.6");
    let current = def.profile.inputs_of(&params);
    let applied = apply_preset(
        &params,
        Some(OWNER),
        Some(&current),
        &naca("63-212"),
        Formulas::Replace,
    );
    // The camber's formula has no field in the family: it is told all the
    // same.
    assert!(applied.kept.is_empty());
    let dropped = |formulas: &[DroppedFormula]| -> Vec<(String, String)> {
        formulas
            .iter()
            .map(|d| (d.field.clone(), d.formula.clone()))
            .collect()
    };
    let camber = [("camber_ratio".to_owned(), "Shared / 5".to_owned())];
    assert_eq!(dropped(&applied.dropped), camber);
    let mut replaced = params.clone();
    let edited = stored(applied.profile, &mut replaced, Some(&def));
    assert_eq!(edited.values(&replaced).unwrap().profile, naca("63-212"));

    // The family alone: the thickness is the number its formula gives, 9 %.
    let changed = change_family(
        &params,
        Some(OWNER),
        &current,
        AirfoilFamily::NacaSixSeries,
        Formulas::Replace,
    );
    assert!(changed.kept.is_empty());
    assert_eq!(dropped(&changed.dropped), camber);
    let edited = stored(changed.profile, &mut params, Some(&def));
    let AirfoilProfile::NacaSixSeries(ids) = &edited.profile else {
        panic!("not a 6-series profile");
    };
    let expression = params.get(ids.thickness_ratio).unwrap().expr();
    assert!(expression.is_plain_number());
    assert_eq!(
        edited.values(&params).unwrap().profile.designation(),
        Some("NACA 63-209".to_owned())
    );
}

/// A camber and its place of 0 % are two numbers, not one parameter; an
/// empty field is no formula.
#[test]
fn equal_numbers_and_an_empty_field_are_no_formulas() {
    let params = Parameters::default();
    let current = AirfoilProfile::NacaFourDigit(NacaFourDigit {
        camber_ratio: text("0 %"),
        camber_position_ratio: text("0 %"),
        thickness_ratio: text(""),
    });
    let applied = apply_preset(&params, None, Some(&current), &naca("2412"), Formulas::Keep);
    assert!(applied.kept.is_empty() && applied.dropped.is_empty());
    assert_eq!(
        applied.profile,
        AirfoilProfile::NacaFourDigit(NacaFourDigit {
            camber_ratio: ValueInput::Number(0.02),
            camber_position_ratio: ValueInput::Number(0.4),
            thickness_ratio: ValueInput::Number(0.12),
        })
    );
    let changed = change_family(
        &params,
        None,
        &current,
        AirfoilFamily::NacaSixSeries,
        Formulas::Keep,
    );
    assert!(changed.dropped.is_empty());
}

#[test]
fn another_family_keeps_the_inputs_both_have() {
    let (def, mut params) = with_formulas("0.03", "Shared * 0.6");
    let current = def.profile.inputs_of(&params);
    let change = |family| change_family(&params, Some(OWNER), &current, family, Formulas::Keep);

    // Five-digit: the thickness stays a formula; the place of the camber,
    // 40 %, is none a five-digit profile has.
    let five = change(AirfoilFamily::NacaFiveDigit);
    assert!(five.kept.is_empty() && five.dropped.is_empty());
    // Modified four-digit: all three stay.
    let modified = change(AirfoilFamily::NacaFourDigitModified);
    let edited = stored(five.profile, &mut params.clone(), Some(&def));
    let AirfoilProfile::NacaFiveDigit(ids) = &edited.profile else {
        panic!("not a five-digit profile");
    };
    let AirfoilProfile::NacaFourDigit(before) = &def.profile else {
        panic!("not a four-digit profile");
    };
    assert_eq!(ids.thickness_ratio, before.thickness_ratio);

    let edited = stored(modified.profile, &mut params, Some(&def));
    let AirfoilProfile::NacaFourDigitModified(ids) = &edited.profile else {
        panic!("not a modified four-digit profile");
    };
    assert_eq!(ids.camber_ratio, before.camber_ratio);
    assert_eq!(ids.camber_position_ratio, before.camber_position_ratio);
    assert_eq!(ids.thickness_ratio, before.thickness_ratio);
    let AirfoilProfile::NacaFourDigitModified(values) = edited.values(&params).unwrap().profile
    else {
        panic!("not a modified four-digit profile");
    };
    assert!((values.camber_ratio - 0.03).abs() < 1e-12);
    assert!((values.thickness_ratio - 0.09).abs() < 1e-12);
    assert_eq!(values.leading_edge_index, 6.0);
}

#[test]
fn a_family_change_says_what_it_drops_and_keeps_names() {
    let params = Parameters::default();
    // Typed in a panel, not stored yet.
    let current = AirfoilProfile::NacaFourDigit(NacaFourDigit {
        camber_ratio: text("Height / 100 mm"),
        camber_position_ratio: text("Place = 40 %"),
        thickness_ratio: text("Thick = 15 %"),
    });
    let made = change_family(
        &params,
        None,
        &current,
        AirfoilFamily::NacaFiveDigit,
        Formulas::Keep,
    );
    let AirfoilProfile::NacaFiveDigit(five) = made.profile else {
        panic!("not a five-digit profile");
    };
    assert_eq!(five.thickness_ratio, text("Thick = 15 %"));
    // Out of the family's range: the first profile's value, by its name.
    assert_eq!(five.camber_position_ratio, text("Place = 0.15"));
    assert_eq!(five.design_lift_coefficient, ValueInput::Number(0.3));
    assert_eq!(
        made.dropped,
        [DroppedFormula {
            field: "camber_ratio".to_owned(),
            formula: "Height / 100 mm".to_owned(),
        }]
    );
}
