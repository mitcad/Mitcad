// SPDX-License-Identifier: MIT
//! Head, efficiency and power over the flow, by the normalised off-design
//! shapes of Veres, NASA TM-106745, 1994: the impeller's efficiency (eq.
//! 29), the slip (eq. 35) and the casing's loss by its loading (eq. 38 and
//! 39). Each is taken over its own value at the design flow, so that the
//! curve passes through the design point exactly.

use crate::GRAVITY;
use crate::control::Control;
use crate::error::PumpError;
use crate::losses::{self, Balance, Velocities};
use crate::pump::{Casing, Pump};
use crate::suction::{self, SuctionHead};

/// The range of the design flow in which the shapes agree with measured
/// pumps (the crate's README); past it they are too kind.
pub const CURVE_FROM: f64 = 0.5;
pub const CURVE_TO: f64 = 1.25;
/// The points of a curve, evenly spaced by 0.025 of the design flow, which
/// is one of them.
pub const CURVE_POINTS: usize = 31;

/// The pump at one flow of the curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurvePoint {
    pub flow: f64,
    pub head: f64,
    pub shaft_power: f64,
    pub efficiency: f64,
    pub suction: SuctionHead,
}

/// Eq. 29.
fn impeller_efficiency_shape(f: f64) -> f64 {
    0.86387 + 0.3096 * f - 0.14086 * f * f - 0.029265 * f * f * f
}

/// Eq. 35.
fn slip_shape(f: f64) -> f64 {
    1.534988 - 0.6681668 * f + 0.077472 * f * f + 0.0571508 * f * f * f
}

/// Eq. 39.
fn casing_loss_shape(loading: f64) -> f64 {
    1.8151 - 1.83527 * loading + 0.8798 * loading * loading + 0.18765 * loading.powi(3)
}

/// The liquid's speed behind the impeller.
fn outlet_speed(v: &Velocities) -> f64 {
    v.circumferential_outlet.hypot(v.meridional_outlet)
}

/// The throat's speed over the liquid's behind the impeller (eq. 38).
fn loading(casing: &Casing, flow: f64, v: &Velocities) -> f64 {
    flow / casing.throat_area / outlet_speed(v)
}

/// The pump at `share` times the design flow, whose balance is `best`.
pub fn at_share(
    pump: &Pump,
    casing: &Casing,
    best: &Balance,
    share: f64,
) -> Result<CurvePoint, PumpError> {
    let flow = share * best.flow;
    let sigma = best.slip_factor * slip_shape(share) / slip_shape(1.0);
    let impeller_efficiency = (1.0 - best.impeller_loss() / best.blade_head)
        * impeller_efficiency_shape(share)
        / impeller_efficiency_shape(1.0);
    // The casing's loss over the square of the speed behind the impeller.
    let casing_factor = best.casing_loss()
        / outlet_speed(&best.velocities).powi(2)
        / casing_loss_shape(loading(casing, best.flow, &best.velocities));
    let volute_speed = losses::volute_speed(casing, flow);
    let (mut front, mut all) = (best.front_leakage, best.leakage);
    for _ in 0..losses::ROUNDS {
        let v = losses::velocities(pump, flow + all, sigma);
        let blade_head = v.blade_outlet * v.circumferential_outlet / GRAVITY;
        let casing_loss =
            casing_factor * casing_loss_shape(loading(casing, flow, &v)) * outlet_speed(&v).powi(2);
        let head = impeller_efficiency * blade_head - casing_loss;
        if head.is_nan() || head <= 0.0 || blade_head <= 0.0 {
            return Err(PumpError::NoHead { speed: pump.rpm() });
        }
        let (next_front, next_all) = losses::leaks(pump, head, volute_speed);
        if (next_all - all).abs() <= 1e-11 * (flow + next_all) {
            let weight = pump.liquid.density * GRAVITY;
            let shaft_power =
                weight * (flow + all) * blade_head + losses::faces_power(pump, casing, front, all);
            return Ok(CurvePoint {
                flow,
                head,
                shaft_power,
                efficiency: weight * flow * head / shaft_power,
                suction: suction::needed(pump, flow + all),
            });
        }
        front = 0.5 * (front + next_front);
        all = 0.5 * (all + next_all);
    }
    Err(PumpError::NotSettled)
}

/// The curve around the design flow. It ends before [`CURVE_TO`] where the
/// losses eat the whole head.
pub fn around(
    pump: &Pump,
    casing: &Casing,
    best: &Balance,
    control: &Control,
) -> Result<Vec<CurvePoint>, PumpError> {
    let mut out = Vec::with_capacity(CURVE_POINTS);
    for i in 0..CURVE_POINTS {
        control.check()?;
        let part = i as f64 / (CURVE_POINTS - 1) as f64;
        let share = CURVE_FROM + (CURVE_TO - CURVE_FROM) * part;
        match at_share(pump, casing, best, share) {
            Ok(point) => out.push(point),
            Err(PumpError::NoHead { .. }) if share > 1.0 => break,
            Err(other) => return Err(other),
        }
        control.report(0.3 + 0.7 * part);
    }
    Ok(out)
}
