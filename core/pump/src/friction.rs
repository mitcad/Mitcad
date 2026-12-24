// SPDX-License-Identifier: MIT
//! Friction and diffusion coefficients of the channels, as Zhang and Li
//! use them (Physics of Fluids 35, 2023, 077104, eq. A22 to A26 and A31).

/// The friction factor of a smooth pipe (A23) and 1/√λ.
fn smooth(reynolds: f64) -> f64 {
    let mut x = 6.0;
    for _ in 0..60 {
        let next = 2.0 * (reynolds / x).log10() - 0.8;
        if (next - x).abs() < 1e-14 {
            break;
        }
        x = next;
    }
    1.0 / (x * x)
}

/// Colebrook's friction factor (A24), whose limit at high Reynolds numbers
/// is the rough pipe's (A25).
fn colebrook(reynolds: f64, roughness: f64) -> f64 {
    let mut x = 6.0;
    for _ in 0..60 {
        let next = 1.74 - 2.0 * (2.0 * roughness + 18.7 * x / reynolds).log10();
        if (next - x).abs() < 1e-14 {
            break;
        }
        x = next;
    }
    1.0 / (x * x)
}

/// The turbulent friction factor: the smooth pipe's while the roughness k
/// is hidden in the layer δ = 14.1 D / (Re √λ) at the wall, Colebrook's
/// from k = 2 δ on, evenly in between: the source steps at k = δ, and a
/// result must not jump when an input changes a little.
fn turbulent(reynolds: f64, roughness: f64) -> f64 {
    let hidden = smooth(reynolds);
    let ratio = roughness * reynolds * hidden.sqrt() / 14.1;
    if ratio <= 1.0 {
        return hidden;
    }
    let share = (ratio - 1.0).min(1.0);
    (1.0 - share) * hidden + share * colebrook(reynolds, roughness)
}

/// The pipe friction factor λ at a Reynolds number and a relative
/// roughness k/D: 64/Re (A22) up to 2000, the turbulent one from 2300 on
/// (where the source steps), evenly in between.
pub fn pipe(reynolds: f64, roughness: f64) -> f64 {
    const LAMINAR: f64 = 2000.0;
    const TURBULENT: f64 = 2300.0;
    let reynolds = reynolds.max(1.0);
    if reynolds <= LAMINAR {
        return 64.0 / reynolds;
    }
    let share = ((reynolds - LAMINAR) / (TURBULENT - LAMINAR)).min(1.0);
    (1.0 - share) * 64.0 / reynolds + share * turbulent(reynolds, roughness)
}

/// The loss coefficient of a widening channel by its opening angle
/// (degrees) and Reynolds number (A26). The fit is of cones; below about 6°
/// it would turn negative and is 0.
pub fn diffuser(angle: f64, reynolds: f64) -> f64 {
    let t = angle.clamp(0.0, 60.0);
    let fit = -2e-7 * t.powi(4) + 4e-5 * t.powi(3) - 2.9e-3 * t * t + 0.1096 * t - 0.586;
    let thick = 0.0131 * (4e5 / reynolds.max(1.0)).ln();
    fit.max(0.0) + thick.max(0.0)
}

/// The mean friction coefficient of a disk or a wall beside it at
/// Re = R₂ u₂ / ν and relative sand roughness k/R₂ (A31).
pub fn wall(reynolds: f64, roughness: f64) -> f64 {
    const CRITICAL: f64 = 48068.0;
    let re = reynolds.max(1.0);
    if re <= CRITICAL {
        2.65 / re.powf(0.875) - 2.0 / (8.0 * re + 0.016 / re) + 1.328 / re.sqrt()
    } else {
        0.136 / (-(0.2 * roughness + 12.5 / re).log10()).powf(2.15)
    }
}
