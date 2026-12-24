// SPDX-License-Identifier: MIT
//! The suction head the pump needs (NPSH), for the 3 % head drop.

use std::f64::consts::PI;

use crate::GRAVITY;
use crate::pump::Pump;

/// The factor of the liquid's inlet speed with a straight inlet.
const INLET: f64 = 1.1;
/// The blades' pressure drop over the relative speed's head: usual
/// impellers lie between these.
const BLADES: [f64; 2] = [0.1, 0.3];

/// The suction head needed, as a range, m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SuctionHead {
    pub low: f64,
    pub high: f64,
}

/// λc c²/2g + λw w²/2g with `through` passing the impeller: the usual form of
/// the textbooks on centrifugal pumps, with the liquid's speeds where it meets
/// the blades at the shroud (Gülich, Centrifugal Pumps, on suction
/// capability). Blades that begin outside the suction opening move faster than
/// its edge, and a channel narrower than the opening speeds the liquid up, so
/// the larger value of the two places counts. One number from the usual
/// formula for λw was up to 41 % below a measured pump's, which is the
/// dangerous side, so the range that λw from 0.1 to 0.3 gives is the answer.
pub fn needed(pump: &Pump, through: f64) -> SuctionHead {
    let impeller = &pump.impeller;
    let opening = impeller.eye_diameter;
    let area = PI / 4.0 * (opening * opening - impeller.hub_diameter * impeller.hub_diameter);
    let blades = &impeller.inlet;
    let start = impeller.blade_start.unwrap_or(blades.diameter);
    // Each place: the liquid's speed through it and its diameter.
    let places = [
        (through / area, opening),
        (through / (PI * blades.diameter * blades.width), start),
    ];
    let at = |share: f64| {
        places
            .iter()
            .map(|(inlet, diameter)| {
                let edge = pump.omega * diameter / 2.0;
                let inlet_head = inlet * inlet / (2.0 * GRAVITY);
                let relative_head = inlet_head + edge * edge / (2.0 * GRAVITY);
                INLET * inlet_head + share * relative_head
            })
            .fold(0.0, f64::max)
    };
    SuctionHead {
        low: at(BLADES[0]),
        high: at(BLADES[1]),
    }
}
