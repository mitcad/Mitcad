// SPDX-License-Identifier: MIT
//! What the cases share: simple sections, the velocity of a horseshoe
//! vortex, wings made of strips and the reading of a swing.

use std::f64::consts::{FRAC_PI_2, PI};

use mitcad_airfoil::{Air, Reading, SectionData};
use mitcad_flight::{Aircraft, Influence, Mass, Strip, StripModel};
use mitcad_vec3::{Vec3, add, add_scaled, cross, dot, norm, scale, sub, unit};

/// Sea level, 15 °C (kg/m³).
pub const DENSITY: f64 = 1.225;
pub const AIR: Air = Air {
    density: DENSITY,
    viscosity: 1.789e-5,
    sound: 340.3,
};

/// A section made for the tests: thin-section lift up to the stall, then
/// within `fade` radians down to a flat plate's over the whole circle.
#[derive(Clone, Copy)]
pub struct TestSection {
    pub slope: f64,
    pub zero_lift: f64,
    pub stall: f64,
    pub fade: f64,
    pub drag: f64,
    pub moment: f64,
    /// Radians of the zero lift angle per radian of deflection.
    pub flap: f64,
}

impl Default for TestSection {
    fn default() -> Self {
        Self {
            slope: 2.0 * PI,
            zero_lift: 0.0,
            stall: 12.0_f64.to_radians(),
            fade: 8.0_f64.to_radians(),
            drag: 0.012,
            moment: 0.0,
            flap: 0.5,
        }
    }
}

impl SectionData for TestSection {
    fn at(&self, alpha: f64, _reynolds: f64, deflection: f64) -> Reading {
        let mut a = alpha - self.zero_lift + self.flap * deflection;
        a = (a + PI).rem_euclid(2.0 * PI) - PI;
        // Backwards the trailing edge leads.
        let small = if a.abs() > FRAC_PI_2 {
            a - PI * a.signum()
        } else {
            a
        };
        let past = ((small.abs() - self.stall) / self.fade).clamp(0.0, 1.0);
        let plate = past * past * (3.0 - 2.0 * past);
        let attached = self.slope * small;
        let flat = 1.1 * (2.0 * small).sin();
        let sin = small.sin();
        Reading {
            cl: attached + plate * (flat - attached),
            cd: self.drag * (1.0 + 20.0 * small * small * (1.0 - plate)) + plate * 1.9 * sin * sin,
            cm: self.moment * (1.0 - plate) - plate * 0.25 * 1.9 * sin * sin.abs(),
            attached_lift: self.slope * sin,
            stalled: a.abs() > self.stall,
        }
    }

    fn stall(&self, _reynolds: f64, deflection: f64) -> (f64, f64) {
        let zero = self.zero_lift - self.flap * deflection;
        (zero - self.stall, zero + self.stall)
    }

    fn trusts(&self, _reynolds: f64) -> bool {
        true
    }
}

/// The velocity at `p` by a straight vortex of 1 m²/s from `a` to `b` (the
/// law of Biot and Savart), nothing on its own line.
fn segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let (r1, r2) = (sub(p, a), sub(p, b));
    let along = cross(r1, r2);
    let square = dot(along, along);
    let (n1, n2) = (norm(r1), norm(r2));
    if square < 1e-14 * n1 * n1 * n2 * n2 || n1 == 0.0 || n2 == 0.0 {
        return [0.0; 3];
    }
    let r0 = sub(b, a);
    let k = dot(r0, sub(scale(r1, 1.0 / n1), scale(r2, 1.0 / n2))) / (4.0 * PI * square);
    scale(along, k)
}

/// The velocity at `p` by a vortex of 1 m²/s from `a` to infinity along the
/// unit vector `along`.
fn half_line(p: Vec3, a: Vec3, along: Vec3) -> Vec3 {
    let r = sub(p, a);
    let c = cross(along, r);
    let n = norm(r);
    let below = n * (n - dot(along, r));
    if below < 1e-14 {
        return [0.0; 3];
    }
    scale(c, 1.0 / (4.0 * PI * below))
}

/// The influence of the strips' horseshoes on each other, their legs
/// straight back, written beside the aerodynamics study's own function: the
/// lifting line's closed solutions hold it.
pub fn influence(strips: &[Strip]) -> Influence {
    let back = [-1.0, 0.0, 0.0];
    let mut out = Vec::with_capacity(strips.len() * strips.len());
    for at in strips {
        for of in strips {
            let across = cross(of.forward, of.up);
            let left = add_scaled(of.at, across, -0.5 * of.width);
            let right = add_scaled(of.at, across, 0.5 * of.width);
            out.push(add(
                segment(at.at, left, right),
                sub(half_line(at.at, right, back), half_line(at.at, left, back)),
            ));
        }
    }
    Influence {
        velocity: out,
        ..Influence::default()
    }
}

/// A flat wing from tip to tip across `x`, `z`; the chord by the share of
/// the half span. Strips narrow towards the tips (half cosine).
pub struct Wing {
    pub span: f64,
    pub chord: fn(f64) -> f64,
    pub strips: usize,
    /// Of the quarter-chord line, from the centre of mass.
    pub at: Vec3,
    /// Nose up (radians).
    pub incidence: f64,
    pub section: usize,
    pub surface: usize,
    /// For a full elevator, ailerons (outer half, right side) and rudder.
    pub elevator: f64,
    pub ailerons: f64,
    pub dihedral: f64,
}

impl Default for Wing {
    fn default() -> Self {
        Self {
            span: 1.6,
            chord: |_| 0.16,
            strips: 20,
            at: [0.0; 3],
            incidence: 0.0,
            section: 0,
            surface: 0,
            elevator: 0.0,
            ailerons: 0.0,
            dihedral: 0.0,
        }
    }
}

impl Wing {
    pub fn strips(&self) -> Vec<Strip> {
        let edge = |k: usize| -0.5 * self.span * (PI * k as f64 / self.strips as f64).cos();
        (0..self.strips)
            .map(|k| {
                let (left, right) = (edge(k), edge(k + 1));
                let y = 0.5 * (left + right);
                let share = (2.0 * y / self.span).abs();
                let side = if y < 0.0 { -1.0 } else { 1.0 };
                let (sin, cos) = self.incidence.sin_cos();
                let (sd, cd) = (side * self.dihedral).sin_cos();
                let outer = if share > 0.5 { side } else { 0.0 };
                Strip {
                    at: add(self.at, [0.0, y * cd, -y.abs() * self.dihedral.sin()]),
                    forward: [cos, sin * sd, -sin * cd],
                    // Out of the upper side, leaning to the middle.
                    up: [-sin, -sd * cos, -cd * cos],
                    chord: (self.chord)(share),
                    width: right - left,
                    sections: [self.section; 2],
                    blend: 0.0,
                    surface: self.surface,
                    deflection: [self.elevator, -outer * self.ailerons, 0.0],
                }
            })
            .map(|mut s| {
                // Square to rounding.
                s.up = unit(add_scaled(s.up, s.forward, -dot(s.up, s.forward))).expect("up");
                s
            })
            .collect()
    }
}

/// An upright fin of one row of strips.
pub fn fin(at: Vec3, height: f64, chord: f64, surface: usize, rudder: f64) -> Vec<Strip> {
    let count = 4;
    let width = height / f64::from(count);
    (0..count)
        .map(|k| Strip {
            at: add(at, [0.0, 0.0, -(f64::from(k) + 0.5) * width]),
            forward: [1.0, 0.0, 0.0],
            // Its "upper" side is the right one: air from the left lifts it
            // to the right.
            up: [0.0, 1.0, 0.0],
            chord,
            width,
            sections: [1; 2],
            blend: 0.0,
            surface,
            deflection: [0.0, 0.0, -rudder],
        })
        .collect()
}

pub fn model(strips: Vec<Strip>, sections: Vec<TestSection>, downwash: bool) -> StripModel {
    let influence = if downwash {
        influence(&strips)
    } else {
        Influence::default()
    };
    let sections = sections
        .into_iter()
        .map(|s| Box::new(s) as Box<dyn SectionData>)
        .collect();
    StripModel::new(strips, sections, influence, Vec::new()).expect("strips")
}

/// A model glider of 1.6 m span and 0.6 kg with a wing, a tailplane and a
/// fin; its centre of mass `forward` metres ahead of the wing's quarter
/// chord.
pub fn glider(forward: f64, strips: usize) -> Aircraft {
    let wing = Wing {
        strips,
        at: [-forward, 0.0, 0.0],
        incidence: 3.0_f64.to_radians(),
        ailerons: 0.3,
        dihedral: 5.0_f64.to_radians(),
        ..Wing::default()
    };
    let tail = Wing {
        span: 0.45,
        chord: |_| 0.10,
        strips: 8,
        at: [-forward - 0.70, 0.0, -0.02],
        // Balances the wing hands off at about 9 m/s when the centre of
        // mass is 5 % of the wing's chord ahead of the neutral point.
        incidence: 4.0_f64.to_radians(),
        section: 1,
        surface: 1,
        elevator: -0.35,
        ..Wing::default()
    };
    let mut all = wing.strips();
    all.extend(tail.strips());
    all.extend(fin([-forward - 0.72, 0.0, -0.02], 0.18, 0.11, 2, 0.35));
    let cambered = TestSection {
        zero_lift: -2.0_f64.to_radians(),
        moment: -0.04,
        drag: 0.022,
        ..TestSection::default()
    };
    let plain = TestSection {
        drag: 0.02,
        ..TestSection::default()
    };
    let mass = Mass::new(
        0.6,
        [[0.045, 0.0, 0.0], [0.0, 0.032, 0.0], [0.0, 0.0, 0.075]],
    )
    .expect("mass");
    Aircraft::new(mass, Box::new(model(all, vec![cambered, plain], true)), AIR)
}

/// Where a sampled value passes its middle upwards: the times, by a
/// parabola's worth of accuracy from the straight line between samples.
pub fn rises(samples: &[(f64, f64)]) -> Vec<f64> {
    samples
        .windows(2)
        .filter(|w| w[0].1 < 0.0 && w[1].1 >= 0.0)
        .map(|w| w[0].0 + (w[1].0 - w[0].0) * w[0].1 / (w[0].1 - w[1].1))
        .collect()
}

/// The growth (1/s) and frequency (rad/s) of a damped swing about zero from
/// its samples: the crossings give the period, the largest values between
/// them the growth.
pub fn swing(samples: &[(f64, f64)]) -> (f64, f64) {
    let times = rises(samples);
    assert!(times.len() >= 3, "{} swings only", times.len());
    let count = times.len() - 1;
    let period = (times[count] - times[0]) / count as f64;
    let peak = |from: f64, to: f64| {
        samples
            .iter()
            .filter(|(t, _)| (from..to).contains(t))
            .fold(0.0_f64, |m, (_, v)| m.max(v.abs()))
    };
    let first = peak(times[0], times[1]);
    let last = peak(times[count - 1], times[count]);
    let growth = (last / first).ln() / ((count - 1) as f64 * period);
    (growth, 2.0 * PI / period)
}

pub fn near(got: f64, want: f64, within: f64, what: &str) {
    assert!(
        (got - want).abs() <= within,
        "{what}: {got} instead of {want} (within {within})"
    );
}
