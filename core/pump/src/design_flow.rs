// SPDX-License-Identifier: MIT
//! The flow an impeller was made for, and the casing that suits it.

use std::f64::consts::PI;

use crate::error::PumpError;
use crate::losses;
use crate::pump::{Casing, Pump};

/// How much steeper than the flow the blades stand at the inlet at the
/// design flow: designers leave 0° to 4° (rad).
pub const USUAL_INCIDENCE: f64 = 2.0 * PI / 180.0;
/// The throat's speed over the liquid's speed around the axis behind the
/// impeller at which a casing loses least (Veres, NASA TM-106745, 1994,
/// figure 8 and eq. 39).
pub const BEST_LOADING: f64 = 0.8;

/// The search for the best flow in a given casing: from this share of the
/// impeller's own flow, in steps of it, to at most this many times that flow.
const SEARCH_STEP: f64 = 0.05;
const SEARCH_TO: f64 = 5.0;

/// The design flow with its range, m³/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DesignFlow {
    pub flow: f64,
    /// Where the blades stand 4° steeper than the flow, and where the flow
    /// meets them straight.
    pub low: f64,
    pub high: f64,
    /// The throat of a casing that suits the impeller, m²: the given one's
    /// to compare with.
    pub suiting_throat: f64,
}

/// The flow through the impeller at which the liquid meets the blades
/// `incidence` flatter than they stand.
pub fn through_at(pump: &Pump, incidence: f64) -> f64 {
    let impeller = &pump.impeller;
    let speed = pump.omega * impeller.inlet.diameter / 2.0;
    speed * (impeller.inlet.angle - incidence).tan() * impeller.inlet.area(impeller.blades)
}

/// The throat of a casing that suits the impeller when it delivers `flow`
/// and `through` passes the impeller.
pub fn suiting_throat(pump: &Pump, flow: f64, through: f64) -> Result<f64, PumpError> {
    let v = losses::velocities(pump, through, losses::slip(pump, through).1);
    if v.circumferential_outlet.is_nan() || v.circumferential_outlet <= 0.0 {
        return Err(PumpError::NoHead { speed: pump.rpm() });
    }
    Ok(flow / (BEST_LOADING * v.circumferential_outlet))
}

/// The flow at which the efficiency of the losses' balance in `casing` is
/// highest; `own` is the impeller's own flow. The efficiency rises to one
/// top and falls again: walked up in steps, then narrowed by the golden
/// section.
fn most_efficient(pump: &Pump, casing: &Casing, own: f64) -> Result<f64, PumpError> {
    // None where the losses eat the whole head.
    let efficiency = |flow: f64| match losses::at_flow(pump, casing, flow) {
        Ok(balance) => Ok(Some(balance.efficiency)),
        Err(PumpError::NoHead { .. }) => Ok(None),
        Err(other) => Err(other),
    };
    let step = SEARCH_STEP * own;
    let mut top: Option<(f64, f64)> = None;
    for k in 1..=(SEARCH_TO / SEARCH_STEP) as usize {
        let flow = k as f64 * step;
        match (efficiency(flow)?, top) {
            (Some(value), Some((_, best))) if value <= best => {
                // Where the friction turns turbulent it can dip a little on
                // the way up.
                if value < 0.9 * best {
                    break;
                }
            }
            (Some(value), _) => top = Some((flow, value)),
            (None, Some(_)) => break,
            (None, None) => {}
        }
    }
    let Some((middle, _)) = top else {
        return Err(PumpError::NoHead { speed: pump.rpm() });
    };
    let share = 0.5 * (5f64.sqrt() - 1.0);
    let (mut low, mut high) = (middle - step, middle + step);
    // To a millionth of the step: the top is flat.
    for _ in 0..30 {
        let reach = share * (high - low);
        let (a, b) = (high - reach, low + reach);
        if efficiency(a)? > efficiency(b)? {
            high = b;
        } else {
            low = a;
        }
    }
    Ok(0.5 * (low + high))
}

/// The design flow and the casing. Without a casing given the impeller's own
/// flow in one that suits it. With one the flow at which that casing's
/// balance is the most efficient: a small throat's speed, and with it the
/// loss in the volute, grows so fast that no fixed power of its area tells
/// the flow (pump F of the README). What leaks depends on the head, and the
/// head on the flow delivered: repeated until they settle.
pub fn find(pump: &Pump) -> Result<(DesignFlow, Casing), PumpError> {
    let through = through_at(pump, USUAL_INCIDENCE);
    let mut flow = through;
    for _ in 0..losses::ROUNDS {
        let suiting = Casing::around(&pump.impeller, suiting_throat(pump, flow, through)?);
        let leakage = losses::at_flow(pump, &suiting, flow)?.leakage;
        let next = through - leakage;
        if next <= 0.05 * through {
            return Err(PumpError::NoHead { speed: pump.rpm() });
        }
        if (next - flow).abs() <= 1e-10 * through {
            let (casing, moved) = match pump.casing {
                None => (suiting, 1.0),
                Some(casing) => {
                    let best = most_efficient(pump, &casing, next)
                        .map_err(|e| wrong_throat(pump, suiting.throat_area, e))?;
                    (casing, best / next)
                }
            };
            // The range with the leakage of the design flow.
            let delivered =
                |incidence: f64| moved * (through_at(pump, incidence) - leakage).max(0.0);
            let range = DesignFlow {
                flow: moved * next,
                low: delivered(2.0 * USUAL_INCIDENCE),
                high: delivered(0.0),
                suiting_throat: suiting.throat_area,
            };
            return Ok((range, casing));
        }
        flow = next;
    }
    Err(PumpError::NotSettled)
}

/// Why a pump was refused, by its throat when that is less than half or more
/// than twice the suiting one: the rest of the pump is then not the cause to
/// look for first.
pub(crate) fn wrong_throat(pump: &Pump, suiting: f64, error: PumpError) -> PumpError {
    let Some(given) = pump.casing.map(|casing| casing.throat_area) else {
        return error;
    };
    let by_throat = matches!(
        error,
        PumpError::NoHead { .. } | PumpError::SpecificSpeed(_)
    );
    if by_throat && !(0.5..=2.0).contains(&(given / suiting)) {
        PumpError::Throat { given, suiting }
    } else {
        error
    }
}
