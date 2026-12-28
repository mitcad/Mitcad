// SPDX-License-Identifier: MIT
//! The estimate against measured airfoils: NACA Report 586 (Jacobs and
//! Sherman, 1937), table I, read from the page's picture. The estimate was
//! fitted to it; the test keeps the scatter it was accepted with.
//! The trained model was not: its errors told to the user are held to it.

use mitcad_airfoil::{Outline, estimate, trained};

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

/// By how much the real stall speed is higher than the trained model tells
/// it, below 500,000: the root of the told highest lift over the report's.
/// The mean and the largest over the report's points of `sections`.
fn stall_speed_told_too_low(sections: &[&str]) -> (f64, f64) {
    let mut off = Vec::new();
    for digits in sections {
        let polar = trained::polar(&section(digits), 60.0).expect("curves");
        for &(name, millions, highest, _) in REPORT_586 {
            if name != *digits || millions >= 0.5 {
                continue;
            }
            let most = (0..=100)
                .map(|i| polar.at(f64::from(i) * 0.0035, 1e6 * millions).cl)
                .fold(f64::NEG_INFINITY, f64::max);
            println!("{digits} {millions}: lift {most:.2}/{highest}");
            off.push((most / highest).sqrt() - 1.0);
        }
    }
    assert!(off.len() > 9, "{} points", off.len());
    let mean = off.iter().sum::<f64>() / off.len() as f64;
    (mean, off.iter().copied().fold(f64::NEG_INFINITY, f64::max))
}

/// What the results tell of sections with 4 to 6 % camber: a stall speed
/// about 5 % higher in reality. An evaluation of the model written apart
/// gives 4.5 % in the mean of the report's 12 points and 12 % for the worst
/// (NACA 4409 at 110,000); the report prints its lift in steps of 0.01,
/// which is 0.5 % of a speed.
#[test]
fn a_cambered_sections_stall_is_told_as_far_off_as_it_is() {
    let (mean, worst) = stall_speed_told_too_low(&["4409", "4412", "4415", "6412"]);
    println!("mean {mean:.3}, worst {worst:.3}");
    assert!((mean - 0.045).abs() < 0.005, "{mean}");
    assert!((worst - 0.122).abs() < 0.007, "{worst}");
}

/// And of those with little or none: 10 to 15 %. The evaluation apart gives
/// 9.5 % in the mean of 13 points and 14.8 % for the worst (NACA 0018 at
/// 109,000).
#[test]
fn a_flat_sections_stall_is_told_as_far_off_as_it_is() {
    let (mean, worst) = stall_speed_told_too_low(&["0009", "0012", "0015", "0018", "2412"]);
    println!("mean {mean:.3}, worst {worst:.3}");
    assert!((mean - 0.095).abs() < 0.005, "{mean}");
    assert!((worst - 0.148).abs() < 0.007, "{worst}");
}
