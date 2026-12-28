// SPDX-License-Identifier: MIT
//! The strips brought to their sections' own lift.
//!
//! A flat lattice lifts by 2π for each radian without end. Each strip gets
//! one unknown, a turn of its panels, so that its lift becomes what its
//! section gives at the strip's own effective angle and Reynolds number:
//! camber, a thinner lift slope, a control surface and stall all come in
//! by it. After Mukherjee and Gopalarathnam, "Poststall Prediction of
//! Multiple-Lifting-Surface Configurations Using a Decambering Approach",
//! Journal of Aircraft 43(3), 2006.
//!
//! In the plane across a strip's swept quarter-chord line, with `k` the
//! cosine of the sweep and `δ` the turn: the lattice gives `cl = 2Γ / (V
//! c)`, the flow meets the section at `sin αe = cl / (2π k) − δ`, and
//! wanted is `cl = k² · section(αe / k)`. The unknowns are found by
//! Newton's method, each angle from the solution of the one before.
//!
//! **Past stall** the lift falls with the angle and the strips have many
//! solutions, saw-toothed along the span (as every lifting line does). A
//! smoothing term `2π μ d²δ/dy²` keeps the smooth one (the idea of Chattot's
//! artificial viscosity). It acts on the turn beyond the one the section
//! needs without stall, which is flat along the span until a strip stalls:
//! so neither the tips nor the ends of an aileron are smeared, and attached
//! lift changes by less than 0.02 %. Its size: a wave of wave number `q` in
//! the circulation makes the downwash `q Γ / 4`, which a section whose
//! circulation falls by `g = ½ c |dcl/dα|` answers with `g q Γ / 4`; the
//! wave dies out for every `q` when `μ > g² / 64`. Twice that is taken, `g`
//! from how the strip's own section falls over the first 5° past stall. A
//! fixed `μ` for each strip keeps the equations smooth; one that followed
//! the slope at hand stopped Newton's method at the highest lift.

use std::f64::consts::PI;

use mitcad_airfoil::Air;
use mitcad_airfoil::polar::Reading;
use mitcad_airfoil::section::SectionData;
use mitcad_vec3::{Vec3, add_scaled, distance, dot, norm, sub};

use crate::control::Control;
use crate::dense::Factors;
use crate::error::AeroError;
use crate::lattice::{Lattice, Motion};
use crate::surface::Strip;

/// The largest rest of a strip's lift coefficient.
const SETTLED: f64 = 1e-11;
/// Steps tried before giving up.
const MOST_STEPS: usize = 80;
/// A larger turn than this in one step is shortened (radians).
const LONGEST_STEP: f64 = 0.12;
/// The angle a section's slope is read over (radians).
const SLOPE_STEP: f64 = 1e-4;
/// The smoothing over its smallest sufficient size.
const SMOOTHING: f64 = 2.0;
/// The way past stall a section's fall is read over (radians).
const FALL: f64 = 5.0 * PI / 180.0;
/// The steepest fall counted, per radian.
const STEEPEST: f64 = 4.0;

/// A strip in a solved flow.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StripState {
    /// The speed across the strip's span (m/s).
    pub speed: f64,
    /// The section's effective angle of attack (radians).
    pub alpha: f64,
    pub reynolds: f64,
    /// The control surface's deflection there (radians).
    pub deflection: f64,
    /// The lift coefficient, by the speed and the chord along the flow.
    pub lift: f64,
    /// The section's reading at the angle.
    pub reading: Reading,
    /// The part of the highest lift in use: 1 at stall, above it past
    /// stall.
    pub used: f64,
}

/// The strips' solution in a motion.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coupled {
    /// Each strip's turn: the start for the next motion.
    pub turn: Vec<f64>,
    pub strips: Vec<StripState>,
    /// The Newton steps it took.
    pub steps: usize,
}

/// The lattice with its sections in air.
pub struct Coupling<'a> {
    pub lattice: &'a Lattice,
    pub sections: &'a [Box<dyn SectionData>],
    pub air: Air,
}

/// One evaluation of the strips' equations.
struct Balance {
    rest: Vec<f64>,
    largest: f64,
    /// The sum of the squares.
    size: f64,
    states: Vec<StripState>,
}

impl Coupling<'_> {
    fn read(&self, strip: &Strip, alpha: f64, reynolds: f64, deflection: f64) -> Reading {
        let [a, b] = strip.sections;
        let first = self.sections[a].at(alpha, reynolds, deflection);
        if a == b || strip.blend == 0.0 {
            return first;
        }
        first.blend(
            &self.sections[b].at(alpha, reynolds, deflection),
            strip.blend,
        )
    }

    fn stall(&self, strip: &Strip, reynolds: f64, deflection: f64) -> (f64, f64) {
        let [a, b] = strip.sections;
        let first = self.sections[a].stall(reynolds, deflection);
        let second = self.sections[b].stall(reynolds, deflection);
        let mix = |p: f64, q: f64| p + strip.blend * (q - p);
        (mix(first.0, second.0), mix(first.1, second.1))
    }

    /// The air that meets a strip across its span.
    fn wind(&self, strip: usize, motion: &Motion) -> Vec3 {
        let wind = motion.at(self.lattice.place(strip));
        let along = self.lattice.strips()[strip].along();
        add_scaled(wind, along, -dot(wind, along))
    }

    /// The part of the highest lift a reading is, 1 at stall.
    fn used(&self, strip: &Strip, state: &StripState) -> f64 {
        let (low, high) = self.stall(strip, state.reynolds, state.deflection);
        let end = if state.reading.cl >= 0.0 || state.alpha > high {
            high
        } else {
            low
        };
        if state.alpha > high || state.alpha < low {
            return 1.0 + (state.alpha - end).abs() / end.abs().max(1e-3);
        }
        let most = self.read(strip, end, state.reynolds, state.deflection).cl;
        (state.reading.cl / most).clamp(0.0, 1.0)
    }

    /// The strips' lift for a circulation.
    fn lifts(&self, circulation: &[f64], speeds: &[f64]) -> Vec<f64> {
        circulation
            .iter()
            .zip(speeds)
            .zip(self.lattice.strips())
            .map(|((g, v), s)| 2.0 * g / (v * s.chord))
            .collect()
    }

    /// The velocities across the strips' panels beside the motion's own.
    pub fn wash(&self, motion: &Motion, turn: &[f64], strips: &[StripState]) -> Vec<f64> {
        turn.iter()
            .zip(strips)
            .enumerate()
            .map(|(i, (t, s))| self.lattice.twist_wash(i, motion) + s.speed * t)
            .collect()
    }

    /// The strips beside a strip on its surface with the distances to them.
    fn neighbors(&self, i: usize) -> [Option<(usize, f64)>; 2] {
        let strips = self.lattice.strips();
        let place = self.lattice.place(i);
        let joined = |a: &Strip, b: &Strip| {
            // Each strip's own twist lowers its ends: on a twisted wing those
            // of two neighbors do not meet, but for a place another surface
            // stands on.
            let apart = distance(a.untwisted_end(1), b.untwisted_end(0))
                .min(distance(a.ends[1], b.ends[0]));
            a.surface == b.surface && apart < 1e-6 * a.chord
        };
        let left = (i > 0 && joined(&strips[i - 1], &strips[i])).then(|| i.wrapping_sub(1));
        let right = (i + 1 < strips.len() && joined(&strips[i], &strips[i + 1])).then_some(i + 1);
        [left, right].map(|n| n.map(|j| (j, norm(sub(self.lattice.place(j), place)))))
    }

    /// Solves the strips in a motion with the control surfaces turned,
    /// from the turns `start`.
    pub fn solve(
        &self,
        motion: &Motion,
        deflections: &[f64],
        start: Option<&[f64]>,
        control: &Control,
    ) -> Result<Coupled, AeroError> {
        let strips = self.lattice.strips();
        let n = strips.len();
        let cos: Vec<f64> = strips.iter().map(|s| s.sweep.cos()).collect();
        let speeds: Vec<f64> = (0..n).map(|i| norm(self.wind(i, motion))).collect();
        if speeds.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err(AeroError::Input(
                "a part of the wing does not move through the air".to_owned(),
            ));
        }
        let base: Vec<StripState> = (0..n)
            .map(|i| StripState {
                speed: speeds[i],
                reynolds: self
                    .air
                    .reynolds(speeds[i] * cos[i], strips[i].chord * cos[i]),
                deflection: strips[i].control.map_or(0.0, |(k, sign)| {
                    sign * deflections.get(k).copied().unwrap_or(0.0)
                }),
                ..StripState::default()
            })
            .collect();
        // What strip j's turn changes in strip i's lift.
        let mut response = self.lattice.turn_responses(motion);
        for (k, value) in response.iter_mut().enumerate() {
            let (i, j) = (k / n, k % n);
            *value *= 2.0 * speeds[j] / (speeds[i] * strips[i].chord);
        }
        let still: Vec<f64> = self.lifts(
            &self
                .lattice
                .circulation(motion, &self.wash(motion, &vec![0.0; n], &base)),
            &speeds,
        );
        let slope = |i: usize, s: &StripState| {
            let up = self.read(&strips[i], s.alpha + SLOPE_STEP, s.reynolds, s.deflection);
            let down = self.read(&strips[i], s.alpha - SLOPE_STEP, s.reynolds, s.deflection);
            (up.cl - down.cl) / (2.0 * SLOPE_STEP)
        };
        // The turn each section needs without stall: its camber and its
        // control surface.
        let attached: Vec<f64> = base
            .iter()
            .zip(strips)
            .map(|(s, strip)| {
                let zero = self.read(strip, 0.0, s.reynolds, s.deflection);
                zero.attached_lift / (2.0 * PI)
            })
            .collect();
        // The smoothing: each strip's neighbors with their shares.
        let weights: Vec<[(usize, f64); 2]> = (0..n)
            .map(|i| {
                let (s, strip) = (&base[i], &strips[i]);
                let stall = self.stall(strip, s.reynolds, s.deflection).1;
                let lift = |a: f64| self.read(strip, a, s.reynolds, s.deflection).cl;
                let fall = ((lift(stall) - lift(stall + FALL)) / FALL).clamp(0.0, STEEPEST);
                let g = 0.5 * strip.chord * fall;
                let size = 2.0 * PI * SMOOTHING * g * g / 64.0;
                let beside = self.neighbors(i);
                let total: f64 = beside.iter().flatten().map(|(_, d)| d).sum();
                beside.map(|n| n.map_or((i, 0.0), |(j, d)| (j, 2.0 * size / (total * d))))
            })
            .collect();
        let balance = |turn: &[f64]| -> Balance {
            let lifts: Vec<f64> = still
                .iter()
                .zip(response.chunks_exact(n))
                .map(|(s, row)| s + row.iter().zip(turn).map(|(r, t)| r * t).sum::<f64>())
                .collect();
            let states: Vec<StripState> = (0..n)
                .map(|i| {
                    let sine = lifts[i] / (2.0 * PI * cos[i]) - turn[i];
                    let alpha = sine.clamp(-1.0, 1.0).asin() / cos[i];
                    let reading =
                        self.read(&strips[i], alpha, base[i].reynolds, base[i].deflection);
                    StripState {
                        alpha,
                        lift: lifts[i],
                        reading,
                        ..base[i]
                    }
                })
                .collect();
            let beyond = |i: usize| turn[i] - attached[i];
            let rest: Vec<f64> = (0..n)
                .map(|i| {
                    let smooth: f64 = weights[i]
                        .iter()
                        .map(|&(j, w)| w * (beyond(j) - beyond(i)))
                        .sum();
                    lifts[i] - cos[i] * cos[i] * states[i].reading.cl - smooth
                })
                .collect();
            let largest = rest.iter().fold(0.0_f64, |m, r| {
                if r.is_nan() {
                    f64::INFINITY
                } else {
                    m.max(r.abs())
                }
            });
            let size = rest.iter().map(|r| r * r).sum::<f64>();
            Balance {
                rest,
                largest,
                size,
                states,
            }
        };
        let mut turn = match start {
            Some(start) if start.len() == n => start.to_vec(),
            _ => attached.clone(),
        };
        let mut now = balance(&turn);
        // Newton's method. A step after which the rest is not smaller is
        // taken again with `shift` added to the matrix' diagonal: shorter,
        // and turned toward the rest itself.
        let mut shift = 0.0_f64;
        for step in 0..MOST_STEPS {
            if now.largest < SETTLED {
                let mut states = now.states;
                for (state, strip) in states.iter_mut().zip(strips) {
                    state.used = self.used(strip, state);
                }
                return Ok(Coupled {
                    turn,
                    strips: states,
                    steps: step,
                });
            }
            control.check()?;
            let mut rows = vec![0.0; n * n];
            for i in 0..n {
                let s = &now.states[i];
                // d alpha / d sine, and k² of the section's lift.
                let sine = (s.alpha * cos[i]).cos().max(0.05);
                let gain = cos[i] * slope(i, s) / sine;
                let row = &mut rows[i * n..(i + 1) * n];
                for (value, r) in row.iter_mut().zip(&response[i * n..(i + 1) * n]) {
                    *value = r - gain * r / (2.0 * PI * cos[i]);
                }
                row[i] += gain + shift;
                for (j, w) in weights[i] {
                    row[j] -= w;
                    row[i] += w;
                }
            }
            let Ok(factors) = Factors::new(n, rows, control) else {
                control.check()?;
                shift = (4.0 * shift).max(0.25);
                continue;
            };
            let change = factors.solve(&now.rest);
            let longest = change.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
            let share = (LONGEST_STEP / longest).min(1.0);
            let next: Vec<f64> = turn
                .iter()
                .zip(&change)
                .map(|(t, c)| t - share * c)
                .collect();
            let found = balance(&next);
            if longest.is_finite() && found.size < now.size {
                turn = next;
                now = found;
                shift = if shift > 0.05 { shift / 6.0 } else { 0.0 };
            } else {
                shift = (4.0 * shift).max(0.25);
            }
        }
        Err(AeroError::NotSettled)
    }
}
