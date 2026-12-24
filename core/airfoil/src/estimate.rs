// SPDX-License-Identifier: MIT
//! A section's lift and drag estimated from its outline: the angle without
//! lift and the moment from thin airfoil theory, the lift slope, highest
//! lift and drag from formulas fitted to measured airfoils.
//!
//! Fitted to Jacobs and Sherman, "Airfoil Section Characteristics as
//! Affected by Variations of the Reynolds Number", NACA Report 586 (1937),
//! table I: ten sections 9 to 18 % thick with camber up to 6 %, 78 points
//! at effective Reynolds numbers from 109,000 to 8.6 million. The curve's
//! rounding toward stall and the drag's growth with the lift are shaped
//! after the NACA 0015 of Knight and Hefner, NACA Technical Note 626
//! (1937), table V. `tests/airfoil/measured.rs` holds both and the
//! deviations. No propeller or aircraft was used for the fit.
//!
//! The report calls its drag below an effective Reynolds number of 800,000
//! relatively inaccurate, and below 109,000 nothing was measured there: the
//! estimate goes on with a laminar layer's law, and [`TRUSTED`] says so.

use std::f64::consts::PI;

use crate::outline::Outline;
use crate::polar::{Curve, Point, Polar};

/// The Reynolds numbers between which the estimate rests on measurements.
pub const TRUSTED: (f64, f64) = (100_000.0, 9_000_000.0);
/// The Reynolds numbers a curve is made for.
const REYNOLDS: [f64; 13] = [
    1.0e4, 2.0e4, 3.5e4, 5.0e4, 7.5e4, 1.1e5, 1.6e5, 2.5e5, 4.0e5, 8.0e5, 1.6e6, 3.2e6, 8.0e6,
];
/// The lift slope, per radian: the mean of the report's sections, a tenth
/// below thin airfoil theory.
const SLOPE: f64 = 0.9 * 2.0 * PI;
/// The lift follows the slope up to this share of the highest lift; from
/// there a parabola rounds it, level at the highest lift.
const ROUNDED_FROM: f64 = 0.7;
/// Where the parabola is level: the attached lift by the highest one.
const LEVEL_AT: f64 = 2.0 - ROUNDED_FROM;
/// The points a curve keeps between the two stalls.
const POINTS: usize = 61;

/// The skin friction of a flat plate, one side: laminar (Blasius), beyond
/// the change to turbulence Prandtl and Schlichting's law with a laminar
/// front.
fn friction(reynolds: f64) -> f64 {
    let laminar = 1.328 / reynolds.sqrt();
    let turbulent = 0.455 / reynolds.log10().powf(2.58) - 2370.0 / reynolds;
    (laminar.powi(8) + turbulent.max(0.0).powi(8)).powf(0.125)
}

/// The lowest drag of a section: the friction on both sides, a factor for
/// the thickness, and what the flow coming off its rear adds at small
/// Reynolds numbers.
pub fn lowest_drag(reynolds: f64, thickness: f64, camber: f64) -> f64 {
    let form = 1.0 + 2.0 * thickness + 60.0 * thickness.powi(4);
    let shape = (1.0 + 18.9 * camber.abs()) * (thickness / 0.12).powf(1.18);
    let separated = 0.783 * shape / (1.0 + (reynolds / 1.09e6).powf(1.54));
    2.0 * friction(reynolds) * form * (1.0 + separated)
}

/// The highest lift of a section; a negative camber gives that of its lower
/// side.
pub fn highest_lift(reynolds: f64, thickness: f64, camber: f64) -> f64 {
    // The fit ends at 2 million; sections there reach more.
    let decades = (reynolds / 2.0e5).log10().clamp(-0.6, 1.0);
    let thin = thickness.clamp(0.04, 0.24) - 0.12;
    let lift = 0.851 + 10.12 * camber + 0.175 * decades + 0.107 * decades * decades
        - 2.33 * camber * decades
        + (1.88 + 1.58 * decades) * thin;
    lift.clamp(0.4, 1.9)
}

/// The lift at which the drag is lowest.
fn best_lift(reynolds: f64, camber: f64) -> f64 {
    camber * (13.5 - 5.2 * (reynolds / 2.0e5).log10().clamp(-0.6, 1.6))
}

/// The lift by the highest one at an attached lift by the highest one.
fn rounded(ratio: f64) -> f64 {
    if ratio <= ROUNDED_FROM {
        ratio
    } else {
        1.0 - (LEVEL_AT - ratio.min(LEVEL_AT)).powi(2) / (4.0 * (1.0 - ROUNDED_FROM))
    }
}

/// One curve of the estimate.
fn curve(outline: &Outline, reynolds: f64, aspect: f64) -> Result<Curve, String> {
    let (thickness, camber) = (outline.thickness(), outline.camber());
    let (zero_lift, moment) = (outline.zero_lift(), outline.moment());
    let high = highest_lift(reynolds, thickness, camber);
    let low = -highest_lift(reynolds, thickness, -camber);
    let lowest = lowest_drag(reynolds, thickness, camber);
    let best = best_lift(reynolds, camber).clamp(0.6 * low, 0.6 * high);
    let first = zero_lift + LEVEL_AT * low / SLOPE;
    let last = zero_lift + LEVEL_AT * high / SLOPE;
    let points: Vec<Point> = (0..POINTS)
        .map(|i| {
            let alpha = first + (last - first) * i as f64 / (POINTS - 1) as f64;
            let attached = SLOPE * (alpha - zero_lift);
            let limit = if attached >= 0.0 { high } else { low };
            let cl = limit * rounded(attached / limit);
            // How far the lift is from the best one to the highest.
            let toward = if cl >= best { high } else { low };
            let way = (cl - best) / (toward - best);
            Point {
                alpha,
                cl,
                cd: lowest * (1.0 + 1.55 * way * way + 0.9 * way.powi(16)),
                cm: moment,
            }
        })
        .collect();
    Curve::from_points(&points, aspect)
}

/// The estimate of a section on a blade or wing of an aspect ratio.
pub fn estimate(outline: &Outline, aspect: f64) -> Result<Polar, String> {
    outline.check_airfoil()?;
    let curves = REYNOLDS
        .iter()
        .map(|&re| Ok((re, curve(outline, re, aspect)?)))
        .collect::<Result<Vec<_>, String>>()?;
    Polar::new(curves, TRUSTED)
}
