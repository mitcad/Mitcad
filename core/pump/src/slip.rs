// SPDX-License-Identifier: MIT
//! How much less the liquid turns than the blades would turn it.

use crate::impeller::Impeller;

/// Wiesner's slip factor σ (J. Eng. Power 89, 1967, 558–572): the
/// circumferential speed at the outlet is σ u₂ − c₂ₘ / tan β₂. For blades
/// that begin far out (D₁/D₂ above ε) it is lowered as Wiesner gives.
pub fn wiesner(impeller: &Impeller) -> f64 {
    let blades = f64::from(impeller.blades);
    let sigma = 1.0 - impeller.outlet.angle.sin().sqrt() / blades.powf(0.7);
    let limit = limiting_ratio(impeller);
    let ratio = impeller.inlet.diameter / impeller.outlet.diameter;
    if ratio <= limit {
        return sigma;
    }
    sigma * (1.0 - ((ratio - limit) / (1.0 - limit)).powi(3))
}

/// The diameter ratio ε = exp(−8.16 sin β₂ / Z) up to which the slip does
/// not depend on where the blades begin.
pub fn limiting_ratio(impeller: &Impeller) -> f64 {
    (-8.16 * impeller.outlet.angle.sin() / f64::from(impeller.blades)).exp()
}
