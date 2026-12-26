// SPDX-License-Identifier: MIT
//! Lantern gears (mitcad#2607): a lantern gear's pins and the teeth of the
//! spur gear that drives it, worked out without a geometry kernel.
//!
//! A lantern gear has `pins` round pins of `pin_diameter` on its pitch
//! circle (radius R = m z / 2, the module's circular pitch pi m between
//! them), held between two discs. The gear that drives it is a spur gear
//! of the same module whose teeth (`tooth_form: lantern`) are made for
//! those pins: as the two pitch circles roll on each other a pin's centre
//! traces, relative to the driver, the epicycloid of the lantern's pitch
//! circle rolling outside the driver's (radius r), from the driver's pitch
//! circle at the line of centres outwards. The driver's flank is what that
//! pin leaves: the parallel curve of the epicycloid at the pin's radius
//! (half the pin's diameter and half the backlash), the envelope of the
//! pin's circles along its path. Each space between two teeth takes one
//! pin; both sides are the same, so either gear may drive.
//!
//! Near the pitch circle the epicycloid turns more tightly than the pin is
//! round (its radius of curvature 4 R (r + R) / (r + 2 R) sin(r t / 2 R)
//! is less than the pin's radius for small t): there the parallel curve
//! loops back on itself, and the pin is clear of the tooth by a few
//! micrometres. The space is cut there as a slot of straight sides the
//! pin's radius from its middle (the pin's own width at the line of
//! centres), down to a root circle a quarter module below the pin, and
//! the flank starts where the regular part of the parallel curve leaves
//! the slot. The teeth run out to where they are [`TOP_LAND`] modules
//! wide; the pins stay in contact with a tooth from the line of centres
//! until it reaches the tip, a contact ratio that must be at least one.
//!
//! Profiles are laid out as `gear_profile`'s: the centre at the origin,
//! tooth 1 (pin 1) centred at `phase`, tooth k at `phase + (k - 1) 2 pi /
//! z`. Segment names: `foot_a(k)` (the slot's side), `flank_a(k)` on the
//! clockwise side of tooth k, `tip(k)`, `flank_b(k)` and `foot_b(k)` on its
//! other side, `root(k)` after it; a lantern gear's pins `pin(k)`.

use std::f64::consts::{PI, TAU};

use super::{FIT_TOLERANCE, MIN_TEETH, NamedSegment, fit, named, placed, rotate};
use crate::profile::SegmentGeometry;

/// The width a driver's tooth keeps at its tip (modules).
pub const TOP_LAND: f64 = 0.25;

/// How far a driver's roots lie below a pin at the line of centres
/// (modules).
pub const CLEARANCE: f64 = 0.25;

/// How far a lantern gear's discs reach outside its pins (modules).
pub const DISC_MARGIN: f64 = 1.0;

/// A pin's diameter without one given: half the circular pitch.
pub fn default_pin_diameter(module: f64) -> f64 {
    PI * module / 2.0
}

/// A length for a message: at most four decimals, no trailing zeros.
fn mm(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A lantern gear's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lantern {
    pub module: f64,
    /// The number of pins z (whole).
    pub pins: f64,
    pub pin_diameter: f64,
}

impl Lantern {
    /// The pins' circle's radius.
    pub fn pitch_radius(&self) -> f64 {
        self.module * self.pins / 2.0
    }

    /// The circular pitch.
    pub fn pitch(&self) -> f64 {
        PI * self.module
    }

    /// The angle from one pin to the next.
    pub fn step(&self) -> f64 {
        TAU / self.pins.round()
    }

    pub fn pin_radius(&self) -> f64 {
        self.pin_diameter / 2.0
    }

    /// The discs' radius: a module outside the pins.
    pub fn disc_radius(&self) -> f64 {
        self.pitch_radius() + self.pin_radius() + DISC_MARGIN * self.module
    }

    /// The radius inside the pins.
    pub fn inner_radius(&self) -> f64 {
        self.pitch_radius() - self.pin_radius()
    }

    /// The values a lantern gear can be made with.
    pub fn check(&self) -> Result<(), String> {
        if ![self.module, self.pins, self.pin_diameter]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err("the lantern gear's values must be finite numbers".to_owned());
        }
        if self.module <= 0.0 {
            return Err(format!(
                "the module must be greater than zero, got {}",
                self.module
            ));
        }
        if self.pins < MIN_TEETH {
            return Err(format!(
                "a lantern gear needs at least {MIN_TEETH} pins, got {}",
                self.pins
            ));
        }
        if self.pin_diameter <= 0.0 {
            return Err(format!(
                "the pins' diameter must be greater than zero, got {}",
                self.pin_diameter
            ));
        }
        // The pins clear of each other, with room for a tooth between.
        let apart = 2.0 * self.pitch_radius() * (PI / self.pins.round()).sin();
        if self.pin_diameter >= apart {
            return Err(format!(
                "the pins touch each other: their diameter must be less than {} mm (the distance between their centres), got {}",
                mm(apart),
                mm(self.pin_diameter)
            ));
        }
        Ok(())
    }

    /// Pin k's centre (from 1), pin 1 at `phase`.
    pub fn pin_centre(&self, phase: f64, k: usize) -> [f64; 2] {
        let a = phase + self.step() * (k - 1) as f64;
        let r = self.pitch_radius();
        [r * a.cos(), r * a.sin()]
    }

    /// Pin k's circle (from 1), pin 1 at `phase`, named `pin(k)`.
    pub fn pin(&self, phase: f64, k: usize) -> Vec<NamedSegment> {
        vec![named(
            "pin",
            k,
            SegmentGeometry::Circle {
                center: self.pin_centre(phase, k),
                radius: self.pin_radius(),
                start: 0.0,
            },
        )]
    }
}

/// The spur gear that drives a lantern gear: its own module and teeth,
/// the lantern's pins and their diameter, the backlash.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Driver {
    pub module: f64,
    pub teeth: f64,
    /// The lantern gear's pins.
    pub pins: f64,
    pub pin_diameter: f64,
    pub backlash: f64,
}

/// Where a driver's tooth runs, worked out by [`Driver::shape`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DriverShape {
    /// The parameter (the line of centres' angle from the space's middle)
    /// where the flank leaves the slot's side, and where it reaches the
    /// tip.
    pub flank_start: f64,
    pub flank_end: f64,
    pub root_radius: f64,
    pub tip_radius: f64,
    /// The turn of the driver while a pin touches a tooth, in pitches.
    pub contact_ratio: f64,
}

impl Driver {
    pub fn pitch_radius(&self) -> f64 {
        self.module * self.teeth / 2.0
    }

    /// The lantern gear's pitch radius.
    pub fn lantern_radius(&self) -> f64 {
        self.module * self.pins / 2.0
    }

    /// The radius of the pins' circles a flank keeps clear of: the pin's
    /// and half the backlash.
    pub fn clear_radius(&self) -> f64 {
        self.pin_diameter / 2.0 + self.backlash / 2.0
    }

    /// The angle from one tooth to the next.
    pub fn step(&self) -> f64 {
        TAU / self.teeth.round()
    }

    /// The lantern gear it drives.
    pub fn lantern(&self) -> Lantern {
        Lantern {
            module: self.module,
            pins: self.pins,
            pin_diameter: self.pin_diameter,
        }
    }

    /// A pin's centre relative to the driver at the parameter t (the line
    /// of centres turned by t from the space's middle on +x): the
    /// epicycloid of the lantern's pitch circle rolling outside the
    /// driver's, from (r, 0).
    fn centre(&self, t: f64) -> [f64; 2] {
        let (r, big) = (self.pitch_radius(), self.lantern_radius());
        let k = (r + big) / big;
        [
            (r + big) * t.cos() - big * (k * t).cos(),
            (r + big) * t.sin() - big * (k * t).sin(),
        ]
    }

    fn velocity(&self, t: f64) -> [f64; 2] {
        let (r, big) = (self.pitch_radius(), self.lantern_radius());
        let k = (r + big) / big;
        [
            -(r + big) * t.sin() + big * k * (k * t).sin(),
            (r + big) * t.cos() - big * k * (k * t).cos(),
        ]
    }

    /// The flank's point at t: the pin's circle's point on the tooth's
    /// side of its path (the path's left), in the space's coordinates.
    pub fn contact(&self, t: f64) -> [f64; 2] {
        let p = self.centre(t);
        let v = self.velocity(t);
        let length = v[0].hypot(v[1]);
        let rho = self.clear_radius();
        [p[0] - rho * v[1] / length, p[1] + rho * v[0] / length]
    }

    /// The tooth's width at the flank's point at t: the arc between it and
    /// the next space's flank at the same radius.
    fn width(&self, t: f64) -> f64 {
        let c = self.contact(t);
        c[0].hypot(c[1]) * (self.step() - 2.0 * c[1].atan2(c[0]))
    }

    /// The driver's own values and its tooth's extent; refused in words
    /// where the pins leave no tooth.
    pub fn shape(&self) -> Result<DriverShape, String> {
        if ![
            self.module,
            self.teeth,
            self.pins,
            self.pin_diameter,
            self.backlash,
        ]
        .iter()
        .all(|v| v.is_finite())
        {
            return Err("the gear's values must be finite numbers".to_owned());
        }
        if self.teeth < MIN_TEETH {
            return Err(format!(
                "a gear needs at least {MIN_TEETH} teeth, got {}",
                self.teeth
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
        let (r, big, rho) = (
            self.pitch_radius(),
            self.lantern_radius(),
            self.clear_radius(),
        );
        let m = self.module;
        let thick = || {
            format!(
                "the pins are too thick for these teeth: a tooth of the driver is narrower than {} mm (give the driver more teeth, or the pins a smaller diameter)",
                mm(TOP_LAND * m)
            )
        };
        // The slot: its sides rho from its middle, its root a clearance
        // below the pin.
        let root = r - rho - CLEARANCE * m;
        if root <= rho || root * (self.step() - 2.0 * (rho / root).asin()) < TOP_LAND * m {
            return Err(thick());
        }
        // Where the parallel curve turns back (its cusp), and where its
        // regular part leaves the slot's side.
        let bend = (rho * (r + 2.0 * big) / (4.0 * big * (r + big))).min(1.0);
        let cusp = 2.0 * big / r * bend.asin();
        let side = |t: f64| self.contact(t)[1] - rho;
        let lost = || "the driver's teeth cannot be shaped for these pins".to_owned();
        if side(cusp) >= 0.0 {
            return Err(lost());
        }
        // The arch of the pin's path reaches its top at t = pi R / r.
        let apex = PI * big / r;
        let mut high = cusp;
        let probe = self.step() / 400.0;
        while side(high) < 0.0 {
            high += probe;
            if high > apex {
                return Err(lost());
            }
        }
        let start = bisect(&side, high - probe, high);
        if self.width(start) <= TOP_LAND * m {
            return Err(thick());
        }
        // Out to where the tooth is a top land wide.
        let land = |t: f64| self.width(t) - TOP_LAND * m;
        let mut end = start;
        while land(end) > 0.0 {
            end += probe;
            if end > apex {
                return Err(lost());
            }
        }
        let end = bisect(&|t| -land(t), end - probe, end);
        // The flank rises steadily from the slot to the tip.
        let radius = |t: f64| {
            let c = self.contact(t);
            c[0].hypot(c[1])
        };
        const STEPS: usize = 64;
        let mut last = radius(start);
        for i in 1..=STEPS {
            let now = radius(start + (end - start) * i as f64 / STEPS as f64);
            if now <= last {
                return Err(lost());
            }
            last = now;
        }
        let tip = radius(end);
        Ok(DriverShape {
            flank_start: start,
            flank_end: end,
            root_radius: root,
            tip_radius: tip,
            contact_ratio: end / self.step(),
        })
    }

    /// The values a driver can be made with: its teeth's shape, and a
    /// contact ratio of one at least.
    pub fn check(&self) -> Result<DriverShape, String> {
        let shape = self.shape()?;
        if shape.contact_ratio < 1.0 {
            return Err(format!(
                "the driver's teeth stay in contact with the pins for less than a pitch ({:.2} of one): give the driver or the lantern gear more teeth, or the pins a smaller diameter",
                shape.contact_ratio
            ));
        }
        Ok(shape)
    }

    /// Half a tooth in the tooth's coordinates (along +x, this side on
    /// -y): the slot's side up from the root and the flank up to the tip.
    fn half(&self, shape: &DriverShape) -> (SegmentGeometry, SegmentGeometry) {
        let rho = self.clear_radius();
        let back = -self.step() / 2.0;
        let root = shape.root_radius;
        let top = self.contact(shape.flank_start);
        let foot = SegmentGeometry::Line {
            start: rotate([(root * root - rho * rho).sqrt(), rho], back),
            end: rotate([top[0], rho], back),
        };
        let flank = fit(
            &|t| rotate(self.contact(t), back),
            shape.flank_start,
            shape.flank_end,
            FIT_TOLERANCE,
        );
        (foot, flank)
    }
}

/// The t in [a, b] where `f` changes from negative to positive.
fn bisect(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    for _ in 0..200 {
        let middle = (a + b) / 2.0;
        if f(middle) < 0.0 {
            a = middle;
        } else {
            b = middle;
        }
        if b - a < 1.0e-15 {
            break;
        }
    }
    b
}

/// The closed outline of a lantern gear's driver, tooth 1 centred at
/// `phase`.
pub fn driver_outline(d: &Driver, phase: f64) -> Result<Vec<NamedSegment>, String> {
    let shape = d.check()?;
    let (foot, flank) = d.half(&shape);
    let step = d.step();
    let rho = d.clear_radius();
    let tip = d.contact(shape.flank_end);
    // The tooth's half-angles at its tip and its root.
    let tip_half = step / 2.0 - tip[1].atan2(tip[0]);
    let root_half = step / 2.0 - (rho / shape.root_radius).asin();
    let z = d.teeth.round() as usize;
    let mut segments = Vec::with_capacity(6 * z);
    for i in 0..z {
        let k = i + 1;
        let a = phase + step * i as f64;
        segments.push(named("foot_a", k, placed(&foot, a, false)));
        segments.push(named("flank_a", k, placed(&flank, a, false)));
        segments.push(named(
            "tip",
            k,
            SegmentGeometry::Arc {
                center: [0.0, 0.0],
                radius: shape.tip_radius,
                start_angle: a - tip_half,
                end_angle: a + tip_half,
            },
        ));
        segments.push(named("flank_b", k, placed(&flank, a, true)));
        segments.push(named("foot_b", k, placed(&foot, a, true)));
        segments.push(named(
            "root",
            k,
            SegmentGeometry::Arc {
                center: [0.0, 0.0],
                radius: shape.root_radius,
                start_angle: a + root_half,
                end_angle: a + step - root_half,
            },
        ));
    }
    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::super::{bspline_point, bspline_range, ends, sample};
    use super::*;

    fn driver(teeth: f64, pins: f64, backlash: f64) -> Driver {
        Driver {
            module: 2.0,
            teeth,
            pins,
            pin_diameter: default_pin_diameter(2.0),
            backlash,
        }
    }

    fn assert_closed(segments: &[NamedSegment]) {
        let n = segments.len();
        for i in 0..n {
            let a = ends(&segments[i].geometry);
            let b = ends(&segments[(i + 1) % n].geometry);
            let gap = a
                .iter()
                .flat_map(|p| b.map(|q| (p[0] - q[0]).hypot(p[1] - q[1])))
                .fold(f64::INFINITY, f64::min);
            assert!(
                gap < 1.0e-6,
                "{} and {} are {gap} apart",
                segments[i].name,
                segments[(i + 1) % n].name
            );
        }
    }

    /// The least distance from `p` to the pin's path (its centre's
    /// epicycloid) near the line of centres.
    fn path_distance(d: &Driver, p: [f64; 2]) -> f64 {
        let apex = PI * d.lantern_radius() / d.pitch_radius();
        let at = |t: f64| {
            let c = d.centre(t);
            (c[0] - p[0]).hypot(c[1] - p[1])
        };
        let n = 4000;
        let mut best = (0.0, f64::INFINITY);
        for i in 0..=n {
            let t = apex * i as f64 / n as f64;
            let distance = at(t);
            if distance < best.1 {
                best = (t, distance);
            }
        }
        // Golden section about the best sample.
        let h = apex / n as f64;
        let (mut a, mut b) = ((best.0 - h).max(0.0), best.0 + h);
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
    fn the_flank_keeps_the_pins_radius_from_its_path() {
        for (teeth, pins) in [(30.0, 10.0), (20.0, 8.0), (60.0, 6.0)] {
            let d = driver(teeth, pins, 0.1);
            let shape = d.check().unwrap();
            assert!(shape.contact_ratio >= 1.0, "{shape:?}");
            let outline = driver_outline(&d, 0.4).unwrap();
            assert_closed(&outline);
            assert_eq!(
                outline.iter().filter(|s| s.name.starts_with("tip")).count(),
                teeth as usize
            );
            // The fitted flank, turned back into the space's coordinates,
            // lies the pin's radius and half the backlash from the pin's
            // path; tooth 1's clockwise flank faces the space before it.
            let segment = &outline
                .iter()
                .find(|s| s.name == "flank_a(1)")
                .unwrap()
                .geometry;
            let (a, b) = bspline_range(segment).unwrap();
            for i in 0..=40 {
                let p = bspline_point(segment, a + (b - a) * i as f64 / 40.0).unwrap();
                let q = rotate(p, -0.4 + d.step() / 2.0);
                let off = path_distance(&d, q) - d.clear_radius();
                assert!(off.abs() < 1.0e-6, "{teeth}/{pins}: {off} mm off");
            }
            // The tip is the top land wide.
            let tip = outline.iter().find(|s| s.name == "tip(2)").unwrap();
            let &SegmentGeometry::Arc {
                radius,
                start_angle,
                end_angle,
                ..
            } = &tip.geometry
            else {
                panic!("an arc");
            };
            assert!((radius * (end_angle - start_angle) - TOP_LAND * 2.0).abs() < 1.0e-9);
        }
    }

    #[test]
    fn pins_and_teeth_that_do_not_fit_are_refused() {
        // Pins as thick as their pitch leave no tooth.
        let thick = Driver {
            pin_diameter: 5.5,
            ..driver(30.0, 10.0, 0.0)
        };
        let message = thick.check().unwrap_err();
        assert!(message.contains("too thick"), "{message}");
        let touching = Lantern {
            module: 2.0,
            pins: 10.0,
            pin_diameter: 6.5,
        };
        let message = touching.check().unwrap_err();
        assert!(message.contains("touch each other"), "{message}");
        // A small driver on a small lantern loses contact.
        let message = driver(12.0, 6.0, 0.0).check().unwrap_err();
        assert!(message.contains("less than a pitch"), "{message}");
        let few = Lantern {
            module: 2.0,
            pins: 4.0,
            pin_diameter: 3.0,
        };
        assert!(few.check().unwrap_err().contains("at least 5 pins"));
    }

    // -----------------------------------------------------------------
    // Meshing: the driver at the origin, the lantern gear at the centre
    // distance along x, placed as the Gear feature places a mesh (the
    // lantern's space between two pins facing the driver's tooth 1),
    // turned through two pitches; no point of either lies in the other.

    /// How deep `p` lies in the driver turned by `turn` (its tooth 1
    /// there); negative outside.
    fn driver_depth(d: &Driver, shape: &DriverShape, turn: f64, p: [f64; 2]) -> f64 {
        let rho = d.clear_radius();
        let radius = p[0].hypot(p[1]);
        if radius >= shape.tip_radius {
            return shape.tip_radius - radius;
        }
        if radius <= shape.root_radius {
            return shape.root_radius - radius;
        }
        let step = d.step();
        // The angle from the nearest space's middle.
        let phi = p[1].atan2(p[0]) - turn - step / 2.0;
        let off = (phi - (phi / step).round() * step).abs();
        // The space's half-angle at this radius: the slot's side, or the
        // flank's angle where it passes this radius.
        let top = d.contact(shape.flank_start);
        let space = if radius <= top[0].hypot(top[1]) {
            (rho / radius).asin()
        } else {
            let at = |t: f64| {
                let c = d.contact(t);
                c[0].hypot(c[1]) - radius
            };
            let t = bisect(&at, shape.flank_start, shape.flank_end);
            let c = d.contact(t);
            c[1].atan2(c[0])
        };
        radius * (off - space)
    }

    /// The deepest point of either gear in the other at zero backlash.
    fn mesh(d: &Driver, offset: f64) -> f64 {
        let shape = d.shape().unwrap();
        let lantern = d.lantern();
        let distance = d.pitch_radius() + d.lantern_radius();
        let (zd, zl) = (d.teeth, d.pins);
        let rho = lantern.pin_radius();
        let outline = driver_outline(d, 0.0).unwrap();
        let points: Vec<[f64; 2]> = outline
            .iter()
            .flat_map(|s| sample(&s.geometry, 60))
            .collect();
        let mut deepest = f64::NEG_INFINITY;
        for i in 0..80 {
            let turn = 2.0 * TAU / zd * i as f64 / 80.0;
            // As `gear::placement` meshes them: the space between two pins
            // faces the driver's tooth 1.
            let phase = PI - PI / zl - turn * zd / zl + offset;
            for k in 1..=zl as usize {
                let c = lantern.pin_centre(phase, k);
                let centre = [c[0] + distance, c[1]];
                if centre[0].hypot(centre[1]) > shape.tip_radius + rho {
                    continue;
                }
                // The pin's circle in the driver.
                for j in 0..720 {
                    let a = TAU * j as f64 / 720.0;
                    let q = [centre[0] + rho * a.cos(), centre[1] + rho * a.sin()];
                    deepest = deepest.max(driver_depth(d, &shape, turn, q));
                }
                // The driver's outline in the pin.
                let back = rotate([centre[0], centre[1]], -turn);
                for p in &points {
                    deepest = deepest.max(rho - (p[0] - back[0]).hypot(p[1] - back[1]));
                }
            }
        }
        deepest
    }

    #[test]
    fn a_lantern_gear_and_its_driver_mesh_without_interference() {
        for (teeth, pins) in [(30.0, 10.0), (20.0, 8.0), (60.0, 6.0), (16.0, 12.0)] {
            let d = driver(teeth, pins, 0.0);
            let deepest = mesh(&d, 0.0);
            assert!(
                deepest < 1.0e-6,
                "{teeth} teeth, {pins} pins: {deepest} mm deep"
            );
            // And they touch: no backlash.
            assert!(
                deepest > -1.0e-3,
                "{teeth} teeth, {pins} pins: {deepest} mm apart"
            );
        }
        // The check finds interference: turned by a quarter of the lantern's
        // pitch, a pin runs into a tooth.
        let wrong = mesh(&driver(30.0, 10.0, 0.0), PI / 20.0);
        assert!(wrong > 0.1, "{wrong}");
    }
}
