// SPDX-License-Identifier: MIT
//! A driver's values from either side (A2), by the products that tie them
//! (Small, "Direct-Radiator Loudspeaker System Analysis", 1972).

use std::f64::consts::PI;

use mitcad_acoustics::driver::TOLERANCE;
use mitcad_acoustics::{AcousticsError, Air, Driver, DriverValues, Quantity, complete};

use crate::meshes::near;

/// A driver of about 165 mm of our own.
pub fn woofer() -> Driver {
    Driver {
        re: 5.6,
        le: 0.0,
        bl: 6.2,
        mms: 0.0125,
        cms: 1.1e-3,
        rms: 0.9,
        sd: 0.0137,
        xmax: Some(0.005),
        rated_impedance: Some(8.0),
        power: Some(50.0),
    }
}

fn wanted(quantity: Quantity) -> f64 {
    let (d, air) = (woofer(), Air::default());
    let speed = 1.0 / (d.mms * d.cms).sqrt();
    let qms = speed * d.mms / d.rms;
    let qes = speed * d.mms * d.re / (d.bl * d.bl);
    match quantity {
        Quantity::Re => d.re,
        Quantity::Bl => d.bl,
        Quantity::Mms => d.mms,
        Quantity::Cms => d.cms,
        Quantity::Rms => d.rms,
        Quantity::Sd => d.sd,
        Quantity::Fs => speed / (2.0 * PI),
        Quantity::Qms => qms,
        Quantity::Qes => qes,
        Quantity::Qts => qms * qes / (qms + qes),
        Quantity::Vas => 1.204 * 343.0 * 343.0 * d.sd * d.sd * d.cms,
        Quantity::Sensitivity => {
            // By the reference efficiency 4π² Fs³ Vas / (c³ Qes) into half
            // space, for the 2.83 V that give 2.83² / Re watts.
            let fs = speed / (2.0 * PI);
            let vas = air.stiffness() * d.sd * d.sd * d.cms;
            let efficiency = 4.0 * PI * PI * fs.powi(3) * vas / (343f64.powi(3) * qes);
            let power = efficiency * 2.83 * 2.83 / d.re;
            let square = power * 1.204 * 343.0 / (2.0 * PI);
            10.0 * (square / (20e-6 * 20e-6)).log10()
        }
        _ => f64::NAN,
    }
}

const ALL: [Quantity; 12] = [
    Quantity::Re,
    Quantity::Bl,
    Quantity::Mms,
    Quantity::Cms,
    Quantity::Rms,
    Quantity::Sd,
    Quantity::Fs,
    Quantity::Qms,
    Quantity::Qes,
    Quantity::Qts,
    Quantity::Vas,
    Quantity::Sensitivity,
];

fn sheet(of: &[Quantity]) -> DriverValues {
    of.iter()
        .fold(DriverValues::new(), |sheet, q| sheet.with(*q, wanted(*q)))
}

#[test]
fn every_value_follows_from_either_side() {
    use Quantity::*;
    let sheets: [&[Quantity]; 5] = [
        // The physical ones, then what data sheets give.
        &[Re, Bl, Mms, Cms, Rms, Sd],
        &[Re, Fs, Qms, Qes, Vas, Sd],
        &[Re, Fs, Qts, Qms, Vas, Sd],
        &[Re, Fs, Qts, Qes, Mms, Sd],
        // Fs and Mms only together, from two of the products.
        &[Re, Bl, Cms, Rms, Qms, Sd],
    ];
    for given in sheets {
        let found = complete(&sheet(given), &Air::default(), TOLERANCE).expect("a full set");
        assert!(found.contradictions.is_empty(), "{given:?}");
        for quantity in ALL {
            let value = found.values.get(quantity).expect("a value");
            assert!(
                near(value, wanted(quantity), 1e-9),
                "{given:?}: {quantity:?} {value} for {}",
                wanted(quantity)
            );
            assert_eq!(
                found.derived.contains(&quantity),
                !given.contains(&quantity),
                "{quantity:?}"
            );
        }
        let driver = Driver::from_values(&sheet(given), &Air::default()).expect("a driver");
        assert!(near(driver.qts(0.0), wanted(Qts), 1e-9));
    }
}

#[test]
fn a_contradiction_is_named_with_its_difference() {
    use Quantity::*;
    // A sheet whose values are rounded to two digits contradicts nothing.
    let rounded = |v: f64| {
        let unit = 10f64.powf(v.log10().floor() - 1.0);
        (v / unit).round() * unit
    };
    let mut values = DriverValues::new();
    for quantity in &ALL[..11] {
        values.set(*quantity, Some(rounded(wanted(*quantity))));
    }
    let found = complete(&values, &Air::default(), 0.2).expect("a full set");
    assert!(
        found.contradictions.is_empty(),
        "{:?}",
        found.contradictions
    );

    // A quarter too high a resonance.
    let values = sheet(&[Re, Bl, Mms, Cms, Rms, Sd]).with(Fs, 1.25 * wanted(Fs));
    let found = complete(&values, &Air::default(), TOLERANCE).expect("a full set");
    let [one] = found.contradictions[..] else {
        panic!("{:?}", found.contradictions);
    };
    assert_eq!(one.quantity, Fs);
    assert!(near(one.follows, wanted(Fs), 1e-9));
    assert!(near(one.difference(), 0.25, 1e-9));
    // What was given stays.
    assert_eq!(found.values.get(Fs), Some(1.25 * wanted(Fs)));

    // A sensitivity 5 dB too high, told in dB.
    let values = sheet(&[Re, Bl, Mms, Cms, Rms, Sd]).with(Sensitivity, wanted(Sensitivity) + 5.0);
    let found = complete(&values, &Air::default(), TOLERANCE).expect("a full set");
    assert_eq!(found.contradictions.len(), 1);
    assert!(near(found.contradictions[0].difference(), 5.0, 1e-9));

    // A total Q over the motor's own.
    let values = sheet(&[Re, Fs, Qes, Vas, Sd]).with(Qts, 1.3 * wanted(Qes));
    let found = complete(&values, &Air::default(), TOLERANCE).expect("values");
    assert!(found.contradictions.iter().any(|c| c.quantity == Qts));
}

#[test]
fn what_is_missing_or_impossible_is_said() {
    use Quantity::*;
    let few = sheet(&[Re, Fs, Qms, Vas, Sd]);
    let Err(AcousticsError::Setup(text)) = Driver::from_values(&few, &Air::default()) else {
        panic!("a driver without a motor");
    };
    assert!(text.contains(Bl.symbol()), "{text}");
    let none = sheet(&[Re]).with(Mms, 0.0);
    assert!(complete(&none, &Air::default(), TOLERANCE).is_err());
}
