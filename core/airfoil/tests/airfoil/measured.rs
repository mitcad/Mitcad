// SPDX-License-Identifier: MIT
//! The estimate against measured airfoils: NACA Report 586 (Jacobs and
//! Sherman, 1937), table I, read from the page's picture, and NACA
//! Technical Note 626 (Knight and Hefner, 1937), table V. The estimate was
//! fitted to the first; these tests keep the scatter it was accepted with.

use mitcad_airfoil::{Outline, estimate};

/// NACA four digits, effective Reynolds number in millions, highest lift,
/// lowest drag.
const REPORT_586: &[(&str, f64, f64, f64)] = &[
    ("0009", 1.76, 0.88, 0.0060),
    ("0009", 0.882, 0.86, 0.0049),
    ("0009", 0.446, 0.85, 0.0065),
    ("0009", 0.223, 0.83, 0.0131),
    ("0009", 0.112, 0.78, 0.0135),
    ("0012", 1.74, 1.18, 0.0075),
    ("0012", 0.871, 0.91, 0.0065),
    ("0012", 0.449, 0.89, 0.0105),
    ("0015", 1.73, 1.28, 0.0088),
    ("0015", 0.874, 1.09, 0.0084),
    ("0015", 0.438, 0.98, 0.0079),
    ("0015", 0.222, 0.89, 0.0149),
    ("0015", 0.113, 0.90, 0.0158),
    ("0018", 1.73, 1.26, 0.0100),
    ("0018", 0.866, 1.15, 0.0102),
    ("0018", 0.430, 1.03, 0.0127),
    ("0018", 0.214, 0.96, 0.0179),
    ("0018", 0.109, 0.86, 0.0297),
    ("2412", 1.73, 1.33, 0.0089),
    ("2412", 0.879, 1.16, 0.0085),
    ("2412", 0.438, 1.08, 0.0067),
    ("2412", 0.218, 1.08, 0.0159),
    ("2412", 0.110, 1.03, 0.0227),
    ("4409", 1.70, 1.29, 0.0084),
    ("4409", 0.869, 1.26, 0.0080),
    ("4409", 0.438, 1.23, 0.0097),
    ("4409", 0.218, 1.21, 0.0096),
    ("4409", 0.110, 1.09, 0.0189),
    ("4412", 1.68, 1.46, 0.0095),
    ("4412", 0.874, 1.36, 0.0091),
    ("4412", 0.433, 1.31, 0.0109),
    ("4412", 0.219, 1.32, 0.0194),
    ("4412", 0.111, 1.20, 0.0276),
    ("4415", 1.73, 1.48, 0.0099),
    ("4415", 0.882, 1.41, 0.0103),
    ("4415", 0.431, 1.35, 0.0123),
    ("4415", 0.219, 1.34, 0.0198),
    ("4415", 0.110, 1.34, 0.0269),
    ("6412", 1.70, 1.54, 0.0104),
    ("6412", 0.882, 1.48, 0.0096),
    ("6412", 0.441, 1.47, 0.0129),
    ("6412", 0.219, 1.46, 0.0205),
    ("6412", 0.110, 1.45, 0.0160),
];

/// The section of four digits.
fn section(digits: &str) -> Outline {
    let number: f64 = digits.parse().expect("four digits");
    let (camber, rest) = ((number / 1000.0).floor(), number % 1000.0);
    Outline::naca4(
        camber / 100.0,
        (rest / 100.0).floor().max(1.0) / 10.0,
        (rest % 100.0) / 100.0,
    )
}

#[test]
fn highest_lift_and_lowest_drag_of_the_report_are_met() {
    let (mut lift, mut drag) = (Vec::new(), Vec::new());
    for &(digits, millions, highest, lowest) in REPORT_586 {
        let outline = section(digits);
        let polar = estimate::estimate(&outline, 60.0).expect("data");
        let (mut most, mut least) = (f64::NEG_INFINITY, f64::INFINITY);
        for i in -80..=100 {
            let read = polar.at(f64::from(i) * 0.0035, 1e6 * millions);
            most = most.max(read.cl);
            least = least.min(read.cd);
        }
        println!("{digits} {millions}: lift {most:.2}/{highest} drag {least:.4}/{lowest}");
        lift.push(most - highest);
        drag.push((least / lowest).ln());
    }
    let count = lift.len() as f64;
    let mean = |list: &[f64]| list.iter().sum::<f64>() / count;
    let scatter = |list: &[f64]| (list.iter().map(|v| v * v).sum::<f64>() / count).sqrt();
    println!(
        "lift: mean {:.3}, scatter {:.3}",
        mean(&lift),
        scatter(&lift)
    );
    println!(
        "drag: mean {:.3}, scatter {:.3}",
        mean(&drag),
        scatter(&drag)
    );
    assert!(mean(&lift).abs() < 0.03 && scatter(&lift) < 0.08);
    assert!(mean(&drag).abs() < 0.08 && scatter(&drag) < 0.21);
}

/// The NACA 0015 at a Reynolds number of 242,000: angle, lift, drag. The
/// curve's shape between the stalls.
#[test]
fn the_curve_of_the_note_is_met() {
    let polar = estimate::estimate(&section("0015"), 12.0).expect("data");
    for (degrees, cl, cd) in [
        (1.95f64, 0.185, 0.0113),
        (3.65, 0.351, 0.0131),
        (5.30, 0.534, 0.0172),
        (6.95, 0.711, 0.0222),
        (8.70, 0.830, 0.0284),
        (10.60, 0.899, 0.0383),
    ] {
        let read = polar.at(degrees.to_radians(), 242_000.0);
        println!(
            "{degrees}: lift {:.3}/{cl} drag {:.4}/{cd}",
            read.cl, read.cd
        );
        assert!((read.cl - cl).abs() < 0.06, "{degrees}: {}", read.cl);
        assert!((read.cd / cd - 1.0).abs() < 0.35, "{degrees}: {}", read.cd);
        assert!(!read.stalled);
    }
}
