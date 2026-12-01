// SPDX-License-Identifier: MIT
//! Worms and worm wheels (mitcad#2607): the worm's section a Gear feature
//! sweeps along its axis, worked out without a geometry kernel, and the
//! wheel's teeth.
//!
//! The worm is an involute helicoid worm (ZI): a helical gear whose teeth
//! are its starts z1 and whose helix angle is 90 degrees less the lead
//! angle gamma. Its `module` is the axial module m (the wheel's transverse
//! module): the axial pitch is pi m, the lead z1 pi m, the pitch radius
//! z1 m / (2 tan gamma), the normal module m cos gamma, the pressure angle
//! the normal one. Its transverse section has involute flanks from the
//! root circle to the tip circle (the thread is half the axial pitch thick
//! at the pitch circle less half the backlash), the tips and the roots
//! arcs; heights in the normal module (addendum 1, dedendum 1.25).
//!
//! The plain-face worm wheel is an involute helical gear of the same
//! normal module and pressure angle with the lead angle as its helix angle
//! and the worm's hand: the pair is a crossed helical pair at 90 degrees,
//! whose involute helicoids are in point contact without interference, at
//! the centre distance r1 + r2 (`gear_profile::external_outline` makes the
//! wheel's teeth).
//!
//! The section is laid out as `gear_profile`'s: the worm's axis at the
//! origin, thread 1 centred at `phase`; segment names `tip(k)`,
//! `flank_a(k)` on the clockwise side of thread k, `flank_b(k)` on its
//! other side, `root(k)` after it.

use std::f64::consts::{PI, TAU};

use super::{ADDENDUM, DEDENDUM, FIT_TOLERANCE, NamedSegment, Tooth, fit, involute, named, placed};
use crate::profile::SegmentGeometry;

/// The most starts a worm may have.
pub const MAX_STARTS: f64 = 8.0;

/// A worm's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Worm {
    /// The axial module m (mm).
    pub module: f64,
    /// The starts z1.
    pub starts: f64,
    /// The normal pressure angle (radians).
    pub pressure_angle: f64,
    /// The lead angle gamma at the pitch circle (radians).
    pub lead_angle: f64,
    pub left_handed: bool,
    /// At the wheel's pitch circle (mm): the thread thinner along the axis
    /// by half of it, the wheel's teeth by the other half.
    pub backlash: f64,
}

impl Worm {
    pub fn normal_module(&self) -> f64 {
        self.module * self.lead_angle.cos()
    }

    pub fn axial_pitch(&self) -> f64 {
        PI * self.module
    }

    pub fn lead(&self) -> f64 {
        self.axial_pitch() * self.starts
    }

    pub fn pitch_radius(&self) -> f64 {
        self.starts * self.module / (2.0 * self.lead_angle.tan())
    }

    pub fn tip_radius(&self) -> f64 {
        self.pitch_radius() + ADDENDUM * self.normal_module()
    }

    pub fn root_radius(&self) -> f64 {
        self.pitch_radius() - DEDENDUM * self.normal_module()
    }

    /// The pitch diameter over the axial module.
    pub fn diameter_factor(&self) -> f64 {
        2.0 * self.pitch_radius() / self.module
    }

    fn hand(&self) -> f64 {
        if self.left_handed { -1.0 } else { 1.0 }
    }

    /// The worm as a helical gear: its starts as teeth, the helix angle 90
    /// degrees less the lead angle (its sweep's twist, its radii).
    pub fn tooth(&self) -> Tooth {
        Tooth {
            module: self.normal_module(),
            teeth: self.starts,
            pressure_angle: self.pressure_angle,
            helix_angle: self.hand() * (PI / 2.0 - self.lead_angle),
            shift: 0.0,
            // Transverse: half of it thins the thread by half the backlash
            // along the axis.
            backlash: self.backlash / self.lead_angle.tan(),
        }
    }

    /// The plain-face wheel of `teeth` that meshes with the worm.
    pub fn wheel(&self, teeth: f64) -> Tooth {
        Tooth {
            module: self.normal_module(),
            teeth,
            pressure_angle: self.pressure_angle,
            helix_angle: self.hand() * self.lead_angle,
            shift: 0.0,
            backlash: self.backlash,
        }
    }

    fn transverse_pressure_angle(&self) -> f64 {
        (self.pressure_angle.tan() / self.lead_angle.sin()).atan()
    }

    fn base_radius(&self) -> f64 {
        self.pitch_radius() * self.transverse_pressure_angle().cos()
    }

    /// From one thread to the next in the section.
    fn step(&self) -> f64 {
        TAU / self.starts.round()
    }

    /// The thread's half-angle in the section at radius `r` (from its
    /// middle), on the involute.
    pub fn half_angle(&self, r: f64) -> f64 {
        let half = PI / (2.0 * self.starts) * (1.0 - self.backlash / self.axial_pitch());
        let alpha = self.transverse_pressure_angle();
        half + involute(alpha) - involute((self.base_radius() / r).min(1.0).acos())
    }

    /// The values a worm can be made with.
    pub fn check(&self) -> Result<(), String> {
        let finite = [
            self.module,
            self.starts,
            self.pressure_angle,
            self.lead_angle,
            self.backlash,
        ]
        .iter()
        .all(|v| v.is_finite());
        if !finite {
            return Err("the worm's values must be finite numbers".to_owned());
        }
        if self.module <= 0.0 {
            return Err(format!(
                "the module must be greater than zero, got {}",
                self.module
            ));
        }
        if (self.starts - self.starts.round()).abs() > 1.0e-9
            || !(1.0..=MAX_STARTS).contains(&self.starts.round())
        {
            return Err(format!(
                "the worm's starts must be a whole number from 1 to {MAX_STARTS}, got {}",
                self.starts
            ));
        }
        let lead = self.lead_angle.to_degrees();
        if !(1.0..=45.0).contains(&lead) {
            return Err(format!(
                "the worm's lead angle must be between 1 and 45 degrees, got {lead:.4} degrees"
            ));
        }
        let degrees = self.pressure_angle.to_degrees();
        if !(10.0..=35.0).contains(&degrees) {
            return Err(format!(
                "the pressure angle must be between 10 and 35 degrees, got {degrees:.4} degrees"
            ));
        }
        if self.backlash < 0.0 || self.backlash > self.axial_pitch() / 4.0 {
            return Err(format!(
                "the backlash must be between 0 and a quarter of the pitch ({:.4} mm), got {}",
                self.axial_pitch() / 4.0,
                self.backlash
            ));
        }
        if self.root_radius() <= self.base_radius() + 1.0e-9 {
            return Err(
                "the worm's thread flanks would reach below their base circle: make the lead angle smaller"
                    .to_owned(),
            );
        }
        if self.half_angle(self.tip_radius()) <= 1.0e-9 {
            return Err(
                "the worm's threads come to a point below its outside diameter: make the pressure angle smaller"
                    .to_owned(),
            );
        }
        if self.half_angle(self.root_radius()) >= self.step() / 2.0 - 1.0e-9 {
            return Err(
                "the spaces between the worm's threads close above their roots: make the pressure angle smaller"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// The worm's closed section, thread 1 centred at `phase`.
    pub fn outline(&self, phase: f64) -> Result<Vec<NamedSegment>, String> {
        self.check()?;
        let (tip, root) = (self.tip_radius(), self.root_radius());
        let point = |r: f64| {
            let h = self.half_angle(r);
            [r * h.cos(), -r * h.sin()]
        };
        let flank = fit(&point, root, tip, FIT_TOLERANCE);
        let (tip_angle, root_angle) = (self.half_angle(tip), self.half_angle(root));
        let z = self.starts.round() as usize;
        let step = self.step();
        let mut segments = Vec::with_capacity(4 * z);
        for i in 0..z {
            let k = i + 1;
            let a = phase + step * i as f64;
            segments.push(named("flank_a", k, placed(&flank, a, false)));
            segments.push(named(
                "tip",
                k,
                SegmentGeometry::Arc {
                    center: [0.0, 0.0],
                    radius: tip,
                    start_angle: a - tip_angle,
                    end_angle: a + tip_angle,
                },
            ));
            segments.push(named("flank_b", k, placed(&flank, a, true)));
            segments.push(named(
                "root",
                k,
                SegmentGeometry::Arc {
                    center: [0.0, 0.0],
                    radius: root,
                    start_angle: a + root_angle,
                    end_angle: a + step - root_angle,
                },
            ));
        }
        Ok(segments)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        bspline_point, bspline_range, ends, external_half, half_angle_of, involute_half, radius_of,
        sample,
    };
    use super::*;

    fn worm(starts: f64, lead_degrees: f64, left_handed: bool) -> Worm {
        Worm {
            module: 2.0,
            starts,
            pressure_angle: 20f64.to_radians(),
            lead_angle: lead_degrees.to_radians(),
            left_handed,
            backlash: 0.0,
        }
    }

    #[test]
    fn a_worm_has_its_standard_sizes() {
        // One start, the lead angle of a diameter factor of 10.
        let w = worm(1.0, (0.1f64).atan().to_degrees(), false);
        assert!((w.diameter_factor() - 10.0).abs() < 1.0e-9);
        assert!((w.pitch_radius() - 10.0).abs() < 1.0e-9);
        assert!((w.lead() - 2.0 * PI).abs() < 1.0e-12);
        let t = w.tooth();
        // As a helical gear: the same pitch radius, the lead its lead.
        assert!((t.pitch_radius() - w.pitch_radius()).abs() < 1.0e-9);
        assert!((t.lead() - w.lead()).abs() < 1.0e-9);
        // Its wheel's transverse module is the axial module.
        let wheel = w.wheel(30.0);
        assert!((wheel.pitch_radius() - 30.0).abs() < 1.0e-9);
        assert!((wheel.transverse_module() - 2.0).abs() < 1.0e-12);
        // The thread is half the axial pitch thick at the pitch circle.
        let half = w.half_angle(w.pitch_radius());
        assert!((half * w.lead() / TAU - w.axial_pitch() / 4.0).abs() < 1.0e-12);
        w.check().unwrap();
    }

    #[test]
    fn worm_sections_close_and_follow_the_involute() {
        for (starts, lead) in [(1.0, 5.0), (2.0, 11.0), (4.0, 21.8)] {
            let w = Worm {
                backlash: 0.1,
                ..worm(starts, lead, false)
            };
            let outline = w.outline(0.2).unwrap();
            let n = outline.len();
            assert_eq!(n, 4 * starts as usize);
            for i in 0..n {
                let a = ends(&outline[i].geometry);
                let b = ends(&outline[(i + 1) % n].geometry);
                let gap = a
                    .iter()
                    .flat_map(|p| b.map(|q| (p[0] - q[0]).hypot(p[1] - q[1])))
                    .fold(f64::INFINITY, f64::min);
                assert!(gap < 1.0e-6, "{} and the next: {gap}", outline[i].name);
            }
            let flank = &outline[0].geometry;
            let (a, b) = bspline_range(flank).unwrap();
            for i in 0..=50 {
                let p = bspline_point(flank, a + (b - a) * i as f64 / 50.0).unwrap();
                let r = radius_of(p);
                let off = r * (0.2 - p[1].atan2(p[0]) - w.half_angle(r)).abs();
                assert!(off < 1.0e-5, "{starts} starts: {off} mm off");
            }
            let tip = &outline[1].geometry;
            let p = sample(tip, 2)[1];
            assert!((radius_of(p) - w.tip_radius()).abs() < 1.0e-9);
        }
    }

    #[test]
    fn worms_refuse_values_that_make_no_threads() {
        let message = worm(1.5, 5.0, false).check().unwrap_err();
        assert!(
            message.contains("starts must be a whole number"),
            "{message}"
        );
        let message = worm(1.0, 50.0, false).check().unwrap_err();
        assert!(message.contains("lead angle must be between"), "{message}");
        // Four starts at a large lead angle: the roots below the base circle.
        let message = worm(4.0, 40.0, false).check().unwrap_err();
        assert!(message.contains("below their base circle"), "{message}");
    }

    // -----------------------------------------------------------------
    // Meshing: the wheel's axis z (its teeth from z = 0 to its face width),
    // the worm's axis along y through (a, 0, b / 2); both turned through a
    // pitch of the wheel at zero backlash. No point of either surface lies
    // inside the other.

    /// The wheel's transverse profile: half-angles by radius.
    struct WheelProfile {
        tooth: Tooth,
        involute: (f64, f64, f64),
        form: f64,
        fillet: Vec<(f64, f64)>,
        tip: f64,
        root: f64,
    }

    impl WheelProfile {
        fn new(tooth: Tooth) -> Self {
            let half = external_half(&tooth).unwrap();
            let (a, b) = bspline_range(&half.fillet).unwrap();
            let mut fillet: Vec<(f64, f64)> = (0..=2000)
                .map(|i| {
                    let p = bspline_point(&half.fillet, a + (b - a) * i as f64 / 2000.0).unwrap();
                    (radius_of(p), half_angle_of(p))
                })
                .collect();
            fillet.sort_by(|x, y| x.0.total_cmp(&y.0));
            Self {
                tooth,
                involute: (
                    tooth.thickness() / (2.0 * tooth.pitch_radius()),
                    tooth.transverse_pressure_angle(),
                    tooth.base_radius(),
                ),
                form: half.form_radius,
                fillet,
                tip: tooth.tip_radius(),
                root: tooth.root_radius(),
            }
        }

        fn half(&self, r: f64) -> f64 {
            if r >= self.form {
                let (half, alpha, base) = self.involute;
                return involute_half(half, alpha, base, r);
            }
            let i = self
                .fillet
                .partition_point(|p| p.0 < r)
                .clamp(1, self.fillet.len() - 1);
            let (p, q) = (self.fillet[i - 1], self.fillet[i]);
            let f = if q.0 > p.0 {
                (r - p.0) / (q.0 - p.0)
            } else {
                0.0
            };
            p.1 + (q.1 - p.1) * f.clamp(0.0, 1.0)
        }

        fn step(&self) -> f64 {
            TAU / self.tooth.teeth
        }
    }

    /// The deepest point of either part in the other.
    fn worm_mesh(w: &Worm, teeth: f64, width: f64) -> f64 {
        let wheel = WheelProfile::new(w.wheel(teeth));
        let (r1, r2) = (w.pitch_radius(), wheel.tooth.pitch_radius());
        let a = r1 + r2;
        let mid = width / 2.0;
        let hand = w.hand();
        let lead = w.lead();
        let px = w.axial_pitch();
        let twist = |z: f64| hand * w.lead_angle.tan() * z / r2;
        let wheel_step = wheel.step();
        let worm_step = w.step();
        let nearest = |angle: f64, step: f64| (angle - (angle / step).round() * step).abs();
        let mut deepest = f64::NEG_INFINITY;
        for i in 0..20 {
            let alpha = wheel_step * i as f64 / 20.0;
            // The wheel's tooth on the line of centres (angle 0) turned by
            // alpha in its middle plane; the worm's space there, its
            // thread's middle in the section at y turned by
            // phase + hand 2 pi y / lead.
            let wheel_phase = alpha - twist(mid);
            let worm_phase = -hand * TAU * (r2 * alpha + px / 2.0) / lead;
            let in_wheel = |p: [f64; 3]| {
                if p[2] < 0.0 {
                    return p[2];
                }
                if p[2] > width {
                    return width - p[2];
                }
                let r = p[0].hypot(p[1]);
                if r >= wheel.tip {
                    return wheel.tip - r;
                }
                if r <= wheel.root {
                    return wheel.root - r;
                }
                let delta = nearest(p[1].atan2(p[0]) - wheel_phase - twist(p[2]), wheel_step);
                r * (wheel.half(r) - delta)
            };
            let in_worm = |p: [f64; 3]| {
                // The worm's section coordinates: x towards the wheel's
                // axis, y along the wheel's axis.
                let (x, y, s) = (a - p[0], p[2] - mid, p[1]);
                let r = x.hypot(y);
                let (tip, root) = (w.tip_radius(), w.root_radius());
                if r >= tip {
                    return tip - r;
                }
                if r <= root {
                    return root - r;
                }
                let delta = nearest(y.atan2(x) - worm_phase - hand * TAU * s / lead, worm_step);
                r * (w.half_angle(r) - delta)
            };
            // The wheel's flanks, tips and roots near the worm.
            for j in 0..=24 {
                let z = width * j as f64 / 24.0;
                let turn = wheel_phase + twist(z);
                for k in -4..=4 {
                    let middle = turn + wheel_step * k as f64;
                    let mut put = |r: f64, angle: f64| {
                        deepest = deepest.max(in_worm([r * angle.cos(), r * angle.sin(), z]));
                    };
                    for m in 0..=80 {
                        let r = wheel.root + (wheel.tip - wheel.root) * m as f64 / 80.0;
                        let h = wheel.half(r);
                        put(r, middle - h);
                        put(r, middle + h);
                    }
                    let (h_tip, h_root) = (wheel.half(wheel.tip), wheel.half(wheel.root));
                    for m in 0..=6 {
                        let f = m as f64 / 6.0;
                        put(wheel.tip, middle - h_tip + 2.0 * h_tip * f);
                        put(
                            wheel.root,
                            middle + h_root + (wheel_step - 2.0 * h_root) * f,
                        );
                    }
                }
            }
            // The worm's flanks, tips and roots along the wheel's width.
            let reach = mid + 2.0 * px;
            for j in 0..=300 {
                let s = -reach + 2.0 * reach * j as f64 / 300.0;
                let turn = worm_phase + hand * TAU * s / lead;
                let (tip, root) = (w.tip_radius(), w.root_radius());
                for k in 0..w.starts.round() as usize {
                    let middle = turn + worm_step * k as f64;
                    let mut put = |r: f64, angle: f64| {
                        let p = [a - r * angle.cos(), s, mid + r * angle.sin()];
                        if p[2] > -0.5 && p[2] < width + 0.5 && p[0].hypot(p[1]) < wheel.tip + 0.5 {
                            deepest = deepest.max(in_wheel(p));
                        }
                    };
                    for m in 0..=40 {
                        let r = root + (tip - root) * m as f64 / 40.0;
                        let h = w.half_angle(r);
                        put(r, middle - h);
                        put(r, middle + h);
                    }
                    let (h_tip, h_root) = (w.half_angle(tip), w.half_angle(root));
                    for m in 0..=12 {
                        let f = m as f64 / 12.0;
                        put(tip, middle - h_tip + 2.0 * h_tip * f);
                        put(root, middle + h_root + (worm_step - 2.0 * h_root) * f);
                    }
                }
            }
        }
        deepest
    }

    #[test]
    fn a_worm_and_its_wheel_mesh_without_interference() {
        for (starts, lead, teeth, hand) in [
            (1.0, (0.1f64).atan().to_degrees(), 30.0, false),
            (2.0, 11.0, 40.0, true),
            (4.0, 21.8, 41.0, false),
        ] {
            let w = worm(starts, lead, hand);
            // The face width of a plain-face wheel: half the worm's
            // outside diameter.
            let width = w.tip_radius();
            let deepest = worm_mesh(&w, teeth, width);
            assert!(
                deepest < 1.0e-6,
                "{starts} starts, {teeth} teeth: {deepest} mm deep"
            );
            assert!(
                deepest > -5.0e-2,
                "{starts} starts, {teeth} teeth: {deepest} mm apart"
            );
        }
    }
}
