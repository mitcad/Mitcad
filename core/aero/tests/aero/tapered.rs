// SPDX-License-Identifier: MIT
//! Seven tapered and twisted wings against their measurements: Neely,
//! Bollech, Westrick and Graham, "Experimental and Calculated
//! Characteristics of Several NACA 44-Series Wings with Aspect Ratios of 8,
//! 10, and 12 and Taper Ratios of 2.5 and 3.5", NACA TN 1270 (1947), tables
//! I and II, read from the pages' pictures. The section data are the
//! trained model's and the estimate's, neither fitted to them.
//!
//! The report's own lifting line with measured sections came within 0.08 in
//! highest lift and 7 % in lift-to-drag ratio. The estimate reaches that in
//! highest lift for the two wings whose root is no thicker than the
//! sections it was fitted to (18 %); thicker roots come out too high, and
//! the drag too high for all. The trained model puts the highest lift 0.1 to
//! 0.3 too high, the more the thicker the root, and the drag 5 to 15 % too
//! low. These tests keep the deviations written down in the crate's README.

use mitcad_aero::{Aircraft, Control, Division, Model, Role, Station, Surface};
use mitcad_airfoil::{Air, Outline, Section, Source};

struct Wing {
    taper: f64,
    aspect: f64,
    /// Of the root section; the tip's is 0.12.
    thickness: f64,
    mean_chord: f64,
    /// Degrees at the tip.
    washout: f64,
    reynolds: f64,
    highest: f64,
    ratio: f64,
    slope: f64,
}

const fn wing(shape: [f64; 6], measured: [f64; 3]) -> Wing {
    let [taper, aspect, thickness, mean_chord, washout, reynolds] = shape;
    let [highest, ratio, slope] = measured;
    Wing {
        taper,
        aspect,
        thickness,
        mean_chord,
        washout,
        reynolds,
        highest,
        ratio,
        slope,
    }
}

/// Lengths in feet, as printed: only their ratios count.
const WINGS: [Wing; 7] = [
    wing([2.5, 8.04, 0.16, 1.990, 4.5, 4.32e6], [1.54, 27.8, 0.0820]),
    wing([2.5, 10.05, 0.20, 1.592, 3.5, 3.49e6], [1.43, 31.6, 0.0860]),
    wing([2.5, 12.06, 0.24, 1.328, 3.0, 2.87e6], [1.27, 33.4, 0.0870]),
    wing([2.5, 8.04, 0.24, 1.990, 2.4, 4.32e6], [1.37, 26.1, 0.0795]),
    wing([3.5, 8.03, 0.147, 2.070, 3.0, 4.00e6], [1.54, 29.5, 0.0812]),
    wing(
        [3.5, 10.04, 0.184, 1.656, 3.0, 4.00e6],
        [1.45, 31.1, 0.0852],
    ),
    wing(
        [3.5, 12.06, 0.221, 1.390, 3.0, 4.00e6],
        [1.33, 33.0, 0.0870],
    ),
];
const SPAN: f64 = 15.0;

/// Highest lift, best lift-to-drag ratio, lift slope per degree.
fn computed(wing: &Wing, source: Source) -> [f64; 3] {
    let root = 2.0 * SPAN / (wing.aspect * (1.0 + 1.0 / wing.taper));
    let tip = root / wing.taper;
    // Straight lines from the root section to the tip section: thickness
    // and twist follow the chords.
    let count = 6;
    let mut stations = Vec::new();
    let mut sections: Vec<Box<dyn mitcad_airfoil::SectionData>> = Vec::new();
    for i in 0..=count {
        let out = f64::from(i) / f64::from(count);
        let chord = root + (tip - root) * out;
        let thickness = (root * wing.thickness * (1.0 - out) + tip * 0.12 * out) / chord;
        let outline = Outline::naca4(0.04, 0.4, thickness);
        let section =
            Section::from_outline(source, &outline, 60.0, None, false).expect("section data");
        sections.push(Box::new(section));
        stations.push(Station {
            leading: [-0.25 * chord, 0.5 * SPAN * out, 0.0],
            chord,
            twist: -wing.washout.to_radians() * tip * out / chord,
            section: i as usize,
        });
    }
    // An air that makes the report's Reynolds number at 100 m/s.
    let air = Air {
        density: 1.0,
        viscosity: 100.0 * wing.mean_chord / wing.reynolds,
        sound: 1000.0,
    };
    let aircraft = Aircraft {
        surfaces: vec![Surface {
            name: "Wing".to_owned(),
            role: Role::Wing,
            stations,
            mirrored: true,
        }],
        controls: Vec::new(),
        sections,
        fuselage: None,
        mass: None,
        extra_drag_area: 0.0,
        air,
    };
    let division = |_: &Surface| Division {
        strips: 30,
        panels: 2,
    };
    let model = Model::divided(aircraft, &division, &Control::none()).expect("a model");
    let rows = model.angles(100.0, &Control::none()).expect("curves");
    let most = |value: fn(&mitcad_aero::results::AngleRow) -> f64| {
        rows.iter().map(value).fold(f64::NEG_INFINITY, f64::max)
    };
    // The curve goes two rows past its highest lift: one that stops before,
    // as a wing that does not settle past stall, tells a lift too low.
    let top = rows
        .iter()
        .rposition(|r| r.lift == most(|r| r.lift))
        .expect("a highest lift");
    let last = rows[rows.len() - 1].angle;
    assert_eq!(rows.len() - 1 - top, 2, "the curve ends at {last}°");
    let at = |degrees: f64| {
        rows.iter()
            .find(|r| (r.angle - degrees).abs() < 0.01)
            .expect("a row")
            .lift
    };
    [
        most(|r| r.lift),
        most(|r| r.lift_to_drag),
        (at(4.0) - at(0.0)) / 4.0,
    ]
}

#[test]
fn the_trained_model_keeps_its_deviations() {
    // From a separate calculation: highest lift, lift-to-drag ratio, slope.
    let apart = [
        [1.67, 30.8, 0.0806],
        [1.63, 33.7, 0.0809],
        [1.56, 35.6, 0.0793],
        [1.60, 30.1, 0.0740],
        [1.65, 31.0, 0.0804],
        [1.64, 34.0, 0.0822],
        [1.62, 36.5, 0.0807],
    ];
    for (wing, apart) in WINGS.iter().zip(apart) {
        let found = computed(wing, Source::Model);
        println!("{found:.4?}, apart {apart:?}");
        assert!((found[0] - apart[0]).abs() < 0.04, "{found:?}");
        assert!((found[1] / apart[1] - 1.0).abs() < 0.03, "{found:?}");
        assert!((found[2] / apart[2] - 1.0).abs() < 0.03, "{found:?}");
        let (off, share) = (found[0] - wing.highest, found[1] / wing.ratio);
        assert!((0.05..0.34).contains(&off), "{off}");
        assert!((1.0..1.19).contains(&share), "{share}");
    }
}

#[test]
fn the_wings_of_the_note_keep_their_deviations() {
    for wing in &WINGS {
        let [highest, ratio, slope] = computed(wing, Source::Estimate);
        println!(
            "taper {} aspect {} root {}: highest lift {highest:.2}/{}, lift-to-drag {ratio:.1}/{}, slope {slope:.4}/{}",
            wing.taper, wing.aspect, wing.thickness, wing.highest, wing.ratio, wing.slope
        );
        assert!((slope / wing.slope - 1.0).abs() < 0.10, "{slope}");
        // The estimate's drag is the higher one, never the lower.
        let share = ratio / wing.ratio;
        assert!((0.70..1.0).contains(&share), "{share}");
        let off = highest - wing.highest;
        if wing.thickness < 0.18 {
            assert!(off.abs() < 0.08, "{off}");
        } else {
            assert!((0.0..0.47).contains(&off), "{off}");
        }
    }
}
