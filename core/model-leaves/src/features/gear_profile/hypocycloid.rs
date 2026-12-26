// SPDX-License-Identifier: MIT
//! Hypocycloid discs (mitcad#2607): the disc of a cycloidal drive and the
//! ring of pins it rolls in, worked out without a geometry kernel.
//!
//! A disc of `lobes` z rolls in a ring of N = z + 1 round pins of
//! `pin_diameter` on the pin circle (radius R = m N / 2, the module's
//! circular pitch pi m between the pins, as a lantern gear's of N pins).
//! Its centre lies the eccentricity e from the ring's: as that point
//! circles the ring's axis once (the crank angle phi), the disc turns back
//! by phi / z, so the disc's pitch circle (radius e z) rolls inside the
//! ring's (radius e N). Relative to the disc a pin's centre then traces the
//! curtate epitrochoid
//!
//! P(t) = R (cos t, sin t) - e (cos N t, sin N t)
//!
//! (a valley of the disc on +x at t = 0, a lobe's tip at t = pi / z), and
//! every pin traces the same curve. The disc's outline is what the pins
//! leave: the parallel curve of P inside it at the pins' radius (half the
//! pin's diameter and half the backlash). The epitrochoid is curtate while
//! e N < R, that is e < m / 2; its parallel curve keeps clear of cusps
//! while the pins are rounder than its tightest convex bend.
//!
//! Profiles are laid out as `gear_profile`'s: the disc's centre at the
//! origin, lobe 1's tip at `phase`, lobe k at `phase + (k - 1) 2 pi / z`.
//! Segment names: `flank_a(k)` from the valley before lobe k up to its tip,
//! `flank_b(k)` from its tip down to the next valley, the output holes
//! `hole(k)` (hole 1 on lobe 1's direction); the pin ring's `pin(k)` (the
//! pins' halves standing out of it, pin 1 at its own phase) and `seat(k)`
//! (its inside between pin k and the next), `ring` its outside.

use std::f64::consts::{PI, TAU};

use super::lantern::Lantern;
use super::{FIT_TOLERANCE, MIN_TEETH, NamedSegment, fit, named, placed};
use crate::profile::SegmentGeometry;

/// The eccentricity without one given (modules): the lobes 0.7 as deep
/// as the pin circle allows (e N / R = 0.7).
pub const ECCENTRICITY: f64 = 0.35;

/// How far a pin ring's inside keeps clear of the disc's lobes where they
/// reach past the pin circle (modules).
pub const RING_CLEARANCE: f64 = 0.25;

/// The eccentricity without one given.
pub fn default_eccentricity(module: f64) -> f64 {
    ECCENTRICITY * module
}

/// A length for a message: at most four decimals, no trailing zeros.
fn mm(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A hypocycloid disc's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Disc {
    /// The pins' module: the pin circle's diameter is m (z + 1).
    pub module: f64,
    /// The number of lobes z (whole).
    pub lobes: f64,
    pub pin_diameter: f64,
    pub eccentricity: f64,
    pub backlash: f64,
}

/// A disc's output holes: `count` holes on a circle of `circle_radius`,
/// each the output pin's diameter and twice the eccentricity across, so
/// that the pins of a part turning about the ring's axis roll round their
/// insides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Holes {
    pub count: f64,
    pub circle_radius: f64,
    pub pin_diameter: f64,
}

impl Disc {
    /// The number of pins N = z + 1.
    pub fn pins(&self) -> f64 {
        self.lobes.round() + 1.0
    }

    /// The pin circle's radius R.
    pub fn pitch_radius(&self) -> f64 {
        self.module * self.pins() / 2.0
    }

    /// The pins as a lantern gear's: its pins on the pin circle.
    pub fn lantern(&self) -> Lantern {
        Lantern {
            module: self.module,
            pins: self.pins(),
            pin_diameter: self.pin_diameter,
        }
    }

    pub fn pin_radius(&self) -> f64 {
        self.pin_diameter / 2.0
    }

    /// The radius of the pins' circles the outline keeps clear of: the
    /// pin's and half the backlash.
    pub fn clear_radius(&self) -> f64 {
        self.pin_diameter / 2.0 + self.backlash / 2.0
    }

    /// The angle from one lobe to the next.
    pub fn step(&self) -> f64 {
        TAU / self.lobes.round()
    }

    /// The disc's own rolling circle's radius e z (its "pitch" radius as a
    /// gear in the ring's of radius e N).
    pub fn rolling_radius(&self) -> f64 {
        self.eccentricity * self.lobes.round()
    }

    /// The radius at the lobes' tips.
    pub fn tip_radius(&self) -> f64 {
        self.pitch_radius() + self.eccentricity - self.clear_radius()
    }

    /// The radius at the valleys between the lobes.
    pub fn root_radius(&self) -> f64 {
        self.pitch_radius() - self.eccentricity - self.clear_radius()
    }

    /// A pin's centre relative to the disc at t.
    pub fn centre(&self, t: f64) -> [f64; 2] {
        let (r, e, n) = (self.pitch_radius(), self.eccentricity, self.pins());
        [
            r * t.cos() - e * (n * t).cos(),
            r * t.sin() - e * (n * t).sin(),
        ]
    }

    fn velocity(&self, t: f64) -> [f64; 2] {
        let (r, e, n) = (self.pitch_radius(), self.eccentricity, self.pins());
        [
            -r * t.sin() + e * n * (n * t).sin(),
            r * t.cos() - e * n * (n * t).cos(),
        ]
    }

    fn acceleration(&self, t: f64) -> [f64; 2] {
        let (r, e, n) = (self.pitch_radius(), self.eccentricity, self.pins());
        [
            -r * t.cos() + e * n * n * (n * t).cos(),
            -r * t.sin() + e * n * n * (n * t).sin(),
        ]
    }

    /// The pin path's curvature at t, positive where it bends towards the
    /// disc's centre (a lobe's convex side).
    fn curvature(&self, t: f64) -> f64 {
        let v = self.velocity(t);
        let a = self.acceleration(t);
        (v[0] * a[1] - v[1] * a[0]) / v[0].hypot(v[1]).powi(3)
    }

    /// The tightest convex bend of the pin's path: its greatest curvature
    /// over half a lobe (the path is symmetric about each valley and tip).
    fn most_curvature(&self) -> f64 {
        let half = self.step() / 2.0;
        const SAMPLES: usize = 512;
        let mut best = (0.0, f64::NEG_INFINITY);
        for i in 0..=SAMPLES {
            let t = half * i as f64 / SAMPLES as f64;
            let k = self.curvature(t);
            if k > best.1 {
                best = (t, k);
            }
        }
        // Golden section about the best sample.
        let h = half / SAMPLES as f64;
        let (mut a, mut b) = ((best.0 - h).max(0.0), (best.0 + h).min(half));
        let g = (5f64.sqrt() - 1.0) / 2.0;
        for _ in 0..100 {
            let c = b - g * (b - a);
            let d = a + g * (b - a);
            if self.curvature(c) > self.curvature(d) {
                b = d;
            } else {
                a = c;
            }
        }
        self.curvature((a + b) / 2.0).max(best.1)
    }

    /// The outline's point at t: the pin's circle's point on the disc's
    /// side of its path (the path's left: it runs counter-clockwise).
    pub fn point(&self, t: f64) -> [f64; 2] {
        let p = self.centre(t);
        let v = self.velocity(t);
        let length = v[0].hypot(v[1]);
        let rho = self.clear_radius();
        [p[0] - rho * v[1] / length, p[1] + rho * v[0] / length]
    }

    /// The values a disc can be made with; refused in words where the pins
    /// leave no disc.
    pub fn check(&self) -> Result<(), String> {
        if ![
            self.module,
            self.lobes,
            self.pin_diameter,
            self.eccentricity,
            self.backlash,
        ]
        .iter()
        .all(|v| v.is_finite())
        {
            return Err("the hypocycloid disc's values must be finite numbers".to_owned());
        }
        if self.module <= 0.0 {
            return Err(format!(
                "the module must be greater than zero, got {}",
                self.module
            ));
        }
        if self.lobes < MIN_TEETH {
            return Err(format!(
                "a hypocycloid disc needs at least {MIN_TEETH} lobes, got {}",
                self.lobes
            ));
        }
        self.lantern().check()?;
        let pitch = PI * self.module;
        if self.backlash < 0.0 || self.backlash > pitch / 4.0 {
            return Err(format!(
                "the backlash must be between 0 and a quarter of the pitch ({} mm), got {}",
                mm(pitch / 4.0),
                self.backlash
            ));
        }
        let most = self.module / 2.0;
        if !(self.eccentricity > 0.0 && self.eccentricity < most) {
            return Err(format!(
                "the eccentricity must be greater than zero and less than half the module ({} mm), where the lobes would come to points; got {} mm",
                mm(most),
                mm(self.eccentricity)
            ));
        }
        // The pins rounder than the path's tightest convex bend.
        let bend = 1.0 / self.most_curvature();
        let thick = || {
            format!(
                "the pins are too thick for these lobes: the disc's outline would cut into itself; the pins must be less than {} mm across (or make the eccentricity smaller)",
                mm((2.0 * bend - self.backlash).max(0.0))
            )
        };
        if self.clear_radius() >= bend * (1.0 - 1.0e-9) || self.root_radius() <= 0.0 {
            return Err(thick());
        }
        // The outline runs round the centre without turning back.
        const SAMPLES: usize = 512;
        let mut last = 0.0;
        for i in 1..=SAMPLES {
            let p = self.point(self.step() * i as f64 / SAMPLES as f64);
            let angle = p[1].atan2(p[0]).rem_euclid(TAU);
            if angle <= last && i < SAMPLES {
                return Err(thick());
            }
            last = angle;
        }
        Ok(())
    }

    /// The disc's closed outline, lobe 1's tip at `phase`.
    pub fn outline(&self, phase: f64) -> Result<Vec<NamedSegment>, String> {
        self.check()?;
        let z = self.lobes.round() as usize;
        let half = PI / z as f64;
        let up = fit(&|t| self.point(t), 0.0, half, FIT_TOLERANCE);
        let down = fit(&|t| self.point(t), half, 2.0 * half, FIT_TOLERANCE);
        let mut segments = Vec::with_capacity(2 * z);
        for i in 0..z {
            let angle = phase - half + self.step() * i as f64;
            segments.push(named("flank_a", i + 1, placed(&up, angle, false)));
            segments.push(named("flank_b", i + 1, placed(&down, angle, false)));
        }
        Ok(segments)
    }

    /// How far the disc's lobes reach from the ring's axis as it runs: the
    /// farthest point of its outline from there over a pin's pitch of the
    /// crank (the disc's place relative to the crank repeats after it).
    pub fn reach(&self) -> f64 {
        let z = self.lobes.round();
        let e = self.eccentricity;
        let mut most: f64 = 0.0;
        const CRANK: usize = 48;
        const ALONG: usize = 720;
        for i in 0..CRANK {
            let phi = TAU / self.pins() * i as f64 / CRANK as f64;
            // The disc at the crank phi turned back by phi / z.
            let turn = -phi / z;
            let centre = [e * phi.cos(), e * phi.sin()];
            for j in 0..ALONG {
                let p = super::rotate(self.point(TAU * j as f64 / ALONG as f64), turn);
                most = most.max((centre[0] + p[0]).hypot(centre[1] + p[1]));
            }
        }
        most
    }

    /// The radius of a pin ring's inside between its pins: the pin circle,
    /// or clear of the lobes where they reach past it.
    pub fn seat_radius(&self) -> f64 {
        let reach = self.reach() + RING_CLEARANCE * self.module;
        reach.max(self.pitch_radius())
    }

    /// The values a pin ring of its own can be made with: its pins still
    /// stand out of its inside.
    pub fn check_ring(&self) -> Result<(), String> {
        let seat = self.seat_radius();
        let out = self.pitch_radius() + 0.5 * self.pin_radius();
        if seat >= out {
            return Err(format!(
                "the lobes reach past the pins: a pin ring would hold less than half of each pin; give the pins more than {} mm across, or make the eccentricity smaller",
                mm(4.0 * (seat - self.pitch_radius()))
            ));
        }
        Ok(())
    }

    /// The inside of a pin ring of its own, pin 1 at `phase` from its
    /// centre: each pin's half that stands out of it and the ring's inside
    /// between the pins.
    pub fn ring_inside(&self, phase: f64) -> Result<Vec<NamedSegment>, String> {
        self.check()?;
        self.check_ring()?;
        let (r, rho, seat) = (self.pitch_radius(), self.pin_radius(), self.seat_radius());
        let lantern = self.lantern();
        // Where a pin's circle meets the ring's inside, seen from the ring's
        // centre.
        let delta = ((r * r + seat * seat - rho * rho) / (2.0 * r * seat))
            .clamp(-1.0, 1.0)
            .acos();
        let n = self.pins() as usize;
        let step = TAU / n as f64;
        let mut segments = Vec::with_capacity(2 * n);
        for i in 0..n {
            let beta = phase + step * i as f64;
            let c = lantern.pin_centre(phase, i + 1);
            let at = |a: f64| {
                let x = [seat * a.cos() - c[0], seat * a.sin() - c[1]];
                x[1].atan2(x[0])
            };
            // From where it meets the inside after the pin round towards
            // the centre to where it meets it before.
            let start = at(beta + delta);
            let mut end = at(beta - delta);
            while end <= start {
                end += TAU;
            }
            segments.push(named(
                "pin",
                i + 1,
                SegmentGeometry::Arc {
                    center: c,
                    radius: rho,
                    start_angle: start,
                    end_angle: end,
                },
            ));
            segments.push(named(
                "seat",
                i + 1,
                SegmentGeometry::Arc {
                    center: [0.0, 0.0],
                    radius: seat,
                    start_angle: beta + delta,
                    end_angle: beta + step - delta,
                },
            ));
        }
        Ok(segments)
    }
}

impl Holes {
    /// The holes' radius with the eccentricity `e`.
    pub fn hole_radius(&self, e: f64) -> f64 {
        self.pin_diameter / 2.0 + e
    }

    /// The radius inside the holes.
    pub fn inner_radius(&self, e: f64) -> f64 {
        self.circle_radius - self.hole_radius(e)
    }

    /// The holes a disc can take: whole, round its centre clear of each
    /// other, inside its valleys less a module.
    pub fn check(&self, disc: &Disc) -> Result<(), String> {
        if ![self.count, self.circle_radius, self.pin_diameter]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err("the output holes' values must be finite numbers".to_owned());
        }
        if (self.count - self.count.round()).abs() > 1.0e-9 || self.count < 2.0 {
            return Err(format!(
                "the number of output holes must be whole and at least 2, got {}",
                self.count
            ));
        }
        if self.pin_diameter <= 0.0 {
            return Err(format!(
                "the output pins' diameter must be greater than zero, got {}",
                mm(self.pin_diameter)
            ));
        }
        let e = disc.eccentricity;
        let hole = self.hole_radius(e);
        let limit = disc.root_radius() - disc.module;
        if self.circle_radius - hole <= 0.0 {
            return Err(format!(
                "the output holes reach the disc's centre: their circle must be more than {} mm across",
                mm(2.0 * hole)
            ));
        }
        if self.circle_radius + hole >= limit {
            return Err(format!(
                "the output holes reach the lobes: they must stay within {} mm of the disc's centre (a module inside the valleys)",
                mm(limit)
            ));
        }
        let apart = 2.0 * self.circle_radius * (PI / self.count.round()).sin();
        if 2.0 * hole >= apart {
            return Err(format!(
                "the output holes run into each other: each is the output pin and twice the eccentricity across ({} mm), their centres {} mm apart",
                mm(2.0 * hole),
                mm(apart)
            ));
        }
        Ok(())
    }

    /// The holes' circles, hole 1 at `phase`.
    pub fn loops(&self, e: f64, phase: f64) -> Vec<Vec<NamedSegment>> {
        let n = self.count.round() as usize;
        (0..n)
            .map(|i| {
                let a = phase + TAU * i as f64 / n as f64;
                vec![named(
                    "hole",
                    i + 1,
                    SegmentGeometry::Circle {
                        center: [self.circle_radius * a.cos(), self.circle_radius * a.sin()],
                        radius: self.hole_radius(e),
                        start: 0.0,
                    },
                )]
            })
            .collect()
    }
}

/// The output holes worked out where not given: their circle a little over
/// halfway out to a module inside the valleys, the output pins leaving a
/// hole 0.7 of the room there (between neighbours and to the edge).
pub fn default_holes(disc: &Disc, count: f64, circle: Option<f64>, pin: Option<f64>) -> Holes {
    let outer = disc.root_radius() - disc.module;
    let circle_radius = circle.map_or(0.55 * outer, |d| d / 2.0);
    let pin_diameter = pin.unwrap_or_else(|| {
        let n = count.round().max(2.0);
        let room = (2.0 * (outer - circle_radius)).min(2.0 * circle_radius * (PI / n).sin());
        0.7 * room - 2.0 * disc.eccentricity
    });
    Holes {
        count,
        circle_radius,
        pin_diameter,
    }
}

/// The disc's turn (lobe 1's tip) in the ring of pins whose pin 1 lies at
/// `pins_phase` from the ring's centre, the disc's centre the eccentricity
/// from it in the direction `crank`: as the crank turns from pin 1's
/// direction the disc turns back by that over z, a valley facing pin 1
/// when the crank points at it.
pub fn disc_phase(disc: &Disc, pins_phase: f64, crank: f64) -> f64 {
    let z = disc.lobes.round();
    pins_phase - (crank - pins_phase) / z + PI / z
}

/// The ring's turn (pin 1's direction from its centre) for a disc turned
/// to `phase` (lobe 1's tip) whose centre lies the eccentricity from the
/// ring's in the direction `crank`: [`disc_phase`] solved for the pins.
pub fn pins_phase(disc: &Disc, phase: f64, crank: f64) -> f64 {
    let z = disc.lobes.round();
    (z * (phase - PI / z) + crank) / (z + 1.0)
}

#[cfg(test)]
mod tests {
    use super::super::{bspline_point, bspline_range, sample};
    use super::*;

    fn disc(lobes: f64, eccentricity: f64, backlash: f64) -> Disc {
        Disc {
            module: 2.0,
            lobes,
            pin_diameter: super::super::lantern::default_pin_diameter(2.0),
            eccentricity,
            backlash,
        }
    }

    fn assert_closed(segments: &[NamedSegment]) {
        let n = segments.len();
        for i in 0..n {
            let a = sample(&segments[i].geometry, 1);
            let b = sample(&segments[(i + 1) % n].geometry, 1);
            let gap = [a[0], a[a.len() - 1]]
                .iter()
                .flat_map(|p| [b[0], b[b.len() - 1]].map(|q| (p[0] - q[0]).hypot(p[1] - q[1])))
                .fold(f64::INFINITY, f64::min);
            assert!(
                gap < 1.0e-6,
                "{} and {} are {gap} apart",
                segments[i].name,
                segments[(i + 1) % n].name
            );
        }
    }

    /// The least distance from `p` to the pin's path over a whole turn.
    fn path_distance(d: &Disc, p: [f64; 2]) -> f64 {
        let at = |t: f64| {
            let c = d.centre(t);
            (c[0] - p[0]).hypot(c[1] - p[1])
        };
        let n = 20000;
        let mut best = (0.0, f64::INFINITY);
        for i in 0..n {
            let t = TAU * i as f64 / n as f64;
            let distance = at(t);
            if distance < best.1 {
                best = (t, distance);
            }
        }
        let h = TAU / n as f64;
        let (mut a, mut b) = (best.0 - h, best.0 + h);
        let g = (5f64.sqrt() - 1.0) / 2.0;
        for _ in 0..100 {
            let c = b - g * (b - a);
            let e = a + g * (b - a);
            if at(c) < at(e) {
                b = e;
            } else {
                a = c;
            }
        }
        at((a + b) / 2.0)
    }

    #[test]
    fn the_outline_keeps_the_pins_radius_from_their_path() {
        for (lobes, e) in [(11.0, 0.7), (9.0, 0.5), (19.0, 0.9), (5.0, 0.35)] {
            let d = disc(lobes, e, 0.1);
            d.check().unwrap();
            let outline = d.outline(0.3).unwrap();
            assert_eq!(outline.len(), 2 * lobes as usize);
            assert_closed(&outline);
            // The fitted flanks, turned back into the disc's own
            // coordinates (a valley on +x), lie the pin's radius and half
            // the backlash from the pin's path.
            for name in ["flank_a(2)", "flank_b(2)"] {
                let segment = &outline.iter().find(|s| s.name == name).unwrap().geometry;
                let (a, b) = bspline_range(segment).unwrap();
                for i in 0..=40 {
                    let p = bspline_point(segment, a + (b - a) * i as f64 / 40.0).unwrap();
                    let q = super::super::rotate(p, -0.3 + PI / lobes - d.step());
                    let off = path_distance(&d, q) - d.clear_radius();
                    assert!(off.abs() < 1.0e-6, "{lobes}/{e} {name}: {off} mm off");
                }
            }
            // Lobe 1's tip on its phase at the tip radius; a valley half a
            // lobe before it at the root radius.
            let tip = sample(&outline[0].geometry, 8);
            let top = tip[tip.len() - 1];
            assert!(
                (top[0].hypot(top[1]) - d.tip_radius()).abs() < 1.0e-9,
                "{top:?}"
            );
            assert!((top[1].atan2(top[0]) - 0.3).abs() < 1.0e-9, "{top:?}");
            let low = tip[0];
            assert!(
                (low[0].hypot(low[1]) - d.root_radius()).abs() < 1.0e-9,
                "{low:?}"
            );
        }
    }

    #[test]
    fn discs_that_cannot_be_made_are_refused() {
        // At half the module the lobes come to points.
        let message = disc(11.0, 1.0, 0.0).check().unwrap_err();
        assert!(
            message.contains("less than half the module (1 mm)"),
            "{message}"
        );
        assert!(disc(11.0, 0.0, 0.0).check().is_err());
        // Pins rounder than the lobes' tips bend.
        let thick = Disc {
            pin_diameter: 5.5,
            ..disc(30.0, 0.95, 0.0)
        };
        let message = thick.check().unwrap_err();
        assert!(
            message.contains("too thick") || message.contains("touch each other"),
            "{message}"
        );
        let few = disc(4.0, 0.5, 0.0);
        assert!(few.check().unwrap_err().contains("at least 5 lobes"));
        // Holes into the lobes, into each other, into the centre.
        let d = disc(11.0, 0.7, 0.0);
        let holes = |count: f64, circle: f64, pin: f64| Holes {
            count,
            circle_radius: circle,
            pin_diameter: pin,
        };
        assert!(holes(6.0, 4.0, 1.0).check(&d).is_ok());
        assert!(
            holes(6.0, 7.0, 2.0)
                .check(&d)
                .unwrap_err()
                .contains("reach the lobes")
        );
        assert!(
            holes(12.0, 4.0, 2.0)
                .check(&d)
                .unwrap_err()
                .contains("run into each other")
        );
        assert!(
            holes(3.0, 1.0, 1.0)
                .check(&d)
                .unwrap_err()
                .contains("reach the disc's centre")
        );
        assert!(
            holes(1.0, 4.0, 1.0)
                .check(&d)
                .unwrap_err()
                .contains("at least 2")
        );
        // The default holes fit.
        let auto = default_holes(&d, 6.0, None, None);
        auto.check(&d).unwrap();
        assert!(auto.pin_diameter > 0.0, "{auto:?}");
    }

    // -----------------------------------------------------------------
    // Meshing: the ring of pins at the origin, pin 1 at `gamma`, the disc's
    // centre the eccentricity out at the crank angle, turned as the Gear
    // feature turns it ([`disc_phase`]); through a whole lobe's turn of the
    // disc no pin lies in it, and some pin touches it.

    /// Whether `p` lies inside the closed polygon `points`.
    fn inside(points: &[[f64; 2]], p: [f64; 2]) -> bool {
        let mut inside = false;
        let n = points.len();
        for i in 0..n {
            let (a, b) = (points[i], points[(i + 1) % n]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
                inside = !inside;
            }
        }
        inside
    }

    /// The deepest a pin reaches into the disc (negative: the least gap),
    /// with the disc turned `offset` more than its mesh turns it.
    fn mesh(d: &Disc, gamma: f64, offset: f64) -> (f64, f64) {
        let lantern = d.lantern();
        let rho = lantern.pin_radius();
        let (mut deepest, mut nearest) = (f64::NEG_INFINITY, f64::INFINITY);
        let z = d.lobes;
        for i in 0..60 {
            let crank = gamma + TAU * (z + 1.0) / z * i as f64 / 60.0 / (z + 1.0);
            let phase = disc_phase(d, gamma, crank) + offset;
            let centre = [d.eccentricity * crank.cos(), d.eccentricity * crank.sin()];
            let outline: Vec<[f64; 2]> = d
                .outline(phase)
                .unwrap()
                .iter()
                .flat_map(|s| sample(&s.geometry, 120))
                .map(|p| [p[0] + centre[0], p[1] + centre[1]])
                .collect();
            let mut least = f64::INFINITY;
            for k in 1..=lantern.pins as usize {
                let c = lantern.pin_centre(gamma, k);
                let gap = outline
                    .iter()
                    .map(|p| (p[0] - c[0]).hypot(p[1] - c[1]))
                    .fold(f64::INFINITY, f64::min)
                    - rho;
                let gap = if inside(&outline, c) {
                    -rho - gap.abs()
                } else {
                    gap
                };
                deepest = deepest.max(-gap);
                least = least.min(gap);
            }
            nearest = nearest.min(least);
            // Some pin touches the disc in every position.
            if offset == 0.0 {
                assert!(
                    least < 1.0e-3,
                    "crank {crank}: the nearest pin {least} mm off"
                );
            }
        }
        (deepest, nearest)
    }

    #[test]
    fn a_disc_rolls_in_its_pins_without_interference() {
        for (lobes, e, gamma) in [
            (11.0, 0.7, 0.0),
            (9.0, 0.5, 0.4),
            (19.0, 0.9, -1.0),
            (5.0, 0.35, 2.0),
        ] {
            let d = disc(lobes, e, 0.0);
            let (deepest, _) = mesh(&d, gamma, 0.0);
            assert!(deepest < 1.0e-6, "{lobes} lobes: {deepest} mm deep");
        }
        // The check finds interference: the disc turned by a quarter lobe
        // runs into a pin.
        let (wrong, _) = mesh(&disc(11.0, 0.7, 0.0), 0.0, PI / 22.0);
        assert!(wrong > 0.1, "{wrong}");
    }

    #[test]
    fn the_pins_phase_undoes_the_discs() {
        let d = disc(11.0, 0.7, 0.0);
        for (gamma, crank) in [(0.0, 0.0), (0.3, 1.2), (-2.0, 4.0)] {
            let phase = disc_phase(&d, gamma, crank);
            let back = pins_phase(&d, phase, crank);
            let step = TAU / d.pins();
            let off = (back - gamma) / step;
            assert!(
                (off - off.round()).abs() < 1.0e-9,
                "{gamma} {crank}: {back}"
            );
        }
    }

    #[test]
    fn a_pin_ring_holds_the_pins_clear_of_the_lobes() {
        for (lobes, e) in [(11.0, 0.7), (19.0, 0.5), (9.0, 0.35)] {
            let d = disc(lobes, e, 0.0);
            d.check_ring().unwrap();
            let inside = d.ring_inside(0.2).unwrap();
            assert_eq!(inside.len(), 2 * d.pins() as usize);
            assert_closed(&inside);
            // The lobes never reach the ring's inside between the pins.
            assert!(d.seat_radius() >= d.reach() + RING_CLEARANCE * d.module - 1.0e-9);
            assert!(d.seat_radius() >= d.pitch_radius());
        }
        // Thin pins on deep lobes: the lobes pass the pins.
        let thin = Disc {
            pin_diameter: 0.6,
            ..disc(11.0, 0.9, 0.0)
        };
        if thin.check().is_ok() {
            assert!(
                thin.check_ring()
                    .unwrap_err()
                    .contains("reach past the pins")
            );
        }
    }
}
