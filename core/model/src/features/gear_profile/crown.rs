// SPDX-License-Identifier: MIT
//! Crown (face) gears (mitcad#2607): the teeth of a face gear that meshes
//! with a straight spur pinion whose axis crosses its own at 90 degrees,
//! worked out without a geometry kernel as planar sections a Gear feature
//! lofts.
//!
//! The crown's teeth are what the pinion leaves as the two turn together
//! (the pinion's z1 teeth against the crown's z2, its pitch radius r1 = m
//! z1 / 2 rolling on the crown's pitch plane at the crown's pitch radius
//! R2 = m z2 / 2). In the pinion's transverse plane at a distance c from
//! the crown's axis the two roll as a rack on a gear of rolling radius rho
//! = c z1 / z2: the contact lies on the line through the pitch point
//! (rho below the pinion's axis) tangent to the pinion's base circle rb,
//! at the angle alpha_c of cos alpha_c = rb / rho, and a point there at a
//! distance mu from the tangent point touches the pinion's involute when
//! the pinion has turned phi1 = (alpha_c - pi / 2) - psi0 - mu / rb (psi0
//! where the involute leaves the base circle). Turned back by the crown's
//! phi2 = phi1 z1 / z2, that point is a point of the crown's flank: an
//! exact closed form in (c, mu) ([`Crown::flank_point`]). At c = R2 it is
//! the basic rack's flank; nearer the axis the flank stands steeper and
//! the tooth wider, further out it leans and the tooth narrows to a point.
//!
//! Heights are from the crown's pitch plane, where the pinion's pitch
//! circle touches it: the crown's tips at the addendum 1 m (0.25 m below
//! the pinion's roots), its roots at the dedendum 1.25 m (0.25 m below the
//! pinion's tips). Below where the pinion's tips end their contact the
//! flank goes straight down to the roots, clear of the tips' path.
//!
//! The teeth run from the inner radius ([`Crown::limits`]), where the
//! crown's tips meet the pinion's flanks no lower than its involute's
//! start (its root fillet below), outwards by the face width; they must not
//! come to a point before their outer end (a top land of
//! [`MIN_TOP_LAND`] modules). The crown's tooth thickness at its pitch
//! circle is half the pitch less half the backlash; the pinion is the
//! basic rack's spur gear of the same module and pressure angle, without
//! profile shift.
//!
//! A section is the plane at right angles to a tooth's middle at the
//! distance x from the axis; in its coordinates (u along the crown's turn,
//! v the height from the pitch plane) the tooth's loop runs `base(k)`
//! below the roots (inside the blank), `foot_b(k)`, `flank_b(k)` up the
//! tooth's counter-clockwise side, `tip(k)`, `flank_a(k)` down its
//! clockwise side (seen along the axis) and `foot_a(k)`.

use std::f64::consts::{PI, TAU};

use super::{
    ADDENDUM, DEDENDUM, FIT_TOLERANCE, MIN_TEETH, NamedSegment, Tooth, external_half, fit,
    involute, named,
};
use crate::profile::SegmentGeometry;

/// The least top land a crown's tooth keeps at its outer end (modules).
pub const MIN_TOP_LAND: f64 = 0.1;

/// How far the sections reach past the teeth's ends, cut off there by
/// the cylinders of the inner and outer radii (modules).
pub const END_MARGIN: f64 = 0.02;

/// How far above the pinion's form circle the crown's tips touch its
/// flanks at the teeth's inner end (modules).
const FORM_MARGIN: f64 = 0.002;

/// A crown gear's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crown {
    /// The module m (mm).
    pub module: f64,
    /// The crown's teeth z2.
    pub teeth: f64,
    /// The pinion's teeth z1.
    pub pinion_teeth: f64,
    /// The pressure angle (radians).
    pub pressure_angle: f64,
    /// At the crown's pitch circle (mm): its teeth thinner by half of it.
    pub backlash: f64,
    /// The teeth's length along the radius (mm).
    pub face_width: f64,
}

/// Where a crown's teeth lie along the radius (mm): from `inner` to
/// `outer`, the sections from `first` to `last` (the margins past them),
/// and the longest face width the teeth can have before their top land
/// gets narrower than [`MIN_TOP_LAND`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub inner: f64,
    pub outer: f64,
    pub first: f64,
    pub last: f64,
    pub max_face_width: f64,
}

/// One planar section of a crown's tooth: `x` from the axis along the
/// tooth's middle, the right (counter-clockwise) flank from below the
/// roots to the tips in (u, v) coordinates, and its half widths.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub x: f64,
    /// The flank from where the pinion's tips end their contact up to the
    /// tips, u > 0.
    pub flank: SegmentGeometry,
    /// The flank's mirror image, from the tips down.
    pub mirror: SegmentGeometry,
    /// The half width of the foot (u), where it meets the flank (v), and
    /// the half width at the tips and their height (v).
    pub foot: f64,
    pub foot_top: f64,
    pub tip: f64,
    pub top: f64,
}

impl Crown {
    pub fn pitch_radius(&self) -> f64 {
        self.module * self.teeth / 2.0
    }

    /// The pinion it meshes with: the basic rack's spur gear of the same
    /// module and pressure angle (without backlash: the crown takes it).
    pub fn pinion(&self) -> Tooth {
        Tooth {
            module: self.module,
            teeth: self.pinion_teeth,
            pressure_angle: self.pressure_angle,
            helix_angle: 0.0,
            shift: 0.0,
            backlash: 0.0,
        }
    }

    /// The pinion's turn per turn of the crown's: z1 / z2.
    fn ratio(&self) -> f64 {
        self.pinion_teeth / self.teeth
    }

    fn pinion_radius(&self) -> f64 {
        self.module * self.pinion_teeth / 2.0
    }

    fn base_radius(&self) -> f64 {
        self.pinion_radius() * self.pressure_angle.cos()
    }

    /// The tips' and the roots' heights from the pitch plane.
    pub fn tip_height(&self) -> f64 {
        ADDENDUM * self.module
    }

    pub fn root_height(&self) -> f64 {
        -DEDENDUM * self.module
    }

    /// The thickness of the crown's tooth at its pitch circle.
    pub fn thickness(&self) -> f64 {
        PI * self.module / 2.0 - self.backlash / 2.0
    }

    /// cos alpha_c in the pinion's plane at c: below 1 where the pinion's
    /// involute meshes there.
    fn cos_contact(&self, c: f64) -> f64 {
        self.base_radius() / (self.ratio() * c)
    }

    /// The point of the crown's right flank that the pinion touches in its
    /// plane at `c` at the height `z` (from the pitch plane): its radius,
    /// its angle in the crown's frame (from the tooth's middle) and mu,
    /// the contact's distance from the base circle's tangent point (the
    /// pinion's radius there is hypot(rb, mu)). None where the pinion's
    /// involute does not mesh (c too near the axis).
    pub fn flank_point(&self, c: f64, z: f64) -> Option<(f64, f64, f64)> {
        let ca = self.cos_contact(c);
        if !(ca > 0.0 && ca < 1.0) {
            return None;
        }
        let (rb, r1, q) = (self.base_radius(), self.pinion_radius(), self.ratio());
        let alpha = ca.acos();
        let sa = alpha.sin();
        let mu = (r1 - rb * ca - z) / sa;
        let y = rb * sa - mu * ca;
        let radius = c.hypot(y);
        let angle = y.atan2(c)
            + q * (mu / rb - alpha - involute(self.pressure_angle))
            + self.thickness() / (2.0 * self.pitch_radius());
        Some((radius, angle, mu))
    }

    /// The height where the pinion's tips end their contact in its plane
    /// at `c`: mu at the tip circle.
    fn contact_end(&self, c: f64) -> Option<f64> {
        let ca = self.cos_contact(c);
        if !(ca > 0.0 && ca < 1.0) {
            return None;
        }
        let (rb, r1) = (self.base_radius(), self.pinion_radius());
        let tip = self.pinion().tip_radius();
        let mu = (tip * tip - rb * rb).sqrt();
        Some(r1 - rb * ca - mu * (1.0 - ca * ca).sqrt())
    }

    /// The c whose point at `height(c)` lies in the section at `x`, by
    /// Newton's method from c = x.
    fn solve(&self, x: f64, height: &dyn Fn(f64) -> Option<f64>) -> Option<f64> {
        let along = |c: f64| {
            let z = height(c)?;
            let (r, a, _) = self.flank_point(c, z)?;
            Some(r * a.cos() - x)
        };
        let mut c = x;
        for _ in 0..100 {
            let g = along(c)?;
            let h = 1.0e-7 * x.max(1.0);
            let slope = (along(c + h)? - g) / h;
            if !(slope.is_finite() && slope > 0.0) {
                return None;
            }
            let step = g / slope;
            c -= step;
            if step.abs() < 1.0e-13 * x.max(1.0) {
                return Some(c);
            }
        }
        None
    }

    /// The right flank's half width (u) at the height `z` in the section
    /// at `x`, on the flank the pinion's involute makes.
    pub fn envelope(&self, x: f64, z: f64) -> Option<f64> {
        let c = self.solve(x, &|_| Some(z))?;
        let (r, a, mu) = self.flank_point(c, z)?;
        // Beyond the base circle's tangent point there is no involute.
        (mu >= 0.0).then(|| r * a.sin())
    }

    /// Where the flank meets its foot in the section at `x`: the half
    /// width and the height where the pinion's tips end their contact.
    fn foot(&self, x: f64) -> Option<(f64, f64)> {
        let c = self.solve(x, &|c| self.contact_end(c))?;
        let z = self.contact_end(c)?;
        let (r, a, _) = self.flank_point(c, z)?;
        Some((r * a.sin(), z))
    }

    /// The half width at the height `z` in the section at `x`: the flank,
    /// straight down from its foot below the pinion's tips' contact.
    pub fn half(&self, x: f64, z: f64) -> Option<f64> {
        let (foot, top) = self.foot(x)?;
        if z <= top {
            Some(foot)
        } else {
            self.envelope(x, z)
        }
    }

    /// The pinion's radius that the crown's tips touch in its plane at
    /// `c` (hypot(rb, mu) at the tip height), or 0 where they reach past
    /// its base circle's tangent point.
    fn tip_contact(&self, c: f64) -> f64 {
        match self.flank_point(c, self.tip_height()) {
            Some((_, _, mu)) if mu >= 0.0 => self.base_radius().hypot(mu),
            _ => 0.0,
        }
    }

    /// Where the teeth lie along the radius.
    pub fn limits(&self) -> Result<Limits, String> {
        let m = self.module;
        // The width the teeth have between the two ends depends on the
        // pinion's teeth, not on the ratio: too few of them (about eight at
        // 20 degrees) leave none, also where the pinion has no involute
        // flank at all.
        let no_room = || {
            "a crown gear for so few pinion teeth has no room for its teeth: its pinion's undercut reaches where its teeth come to a point (give the pinion more teeth)"
                .to_owned()
        };
        let form = external_half(&self.pinion())
            .map_err(|_| no_room())?
            .form_radius
            + FORM_MARGIN * m;
        let (rb, q) = (self.base_radius(), self.ratio());
        // The tips touch the pinion's flanks higher further out.
        let mut lo = rb / q * (1.0 + 1.0e-9);
        let mut hi = 4.0 * self.pitch_radius();
        if self.tip_contact(hi) < form {
            return Err(no_room());
        }
        for _ in 0..100 {
            let mid = (lo + hi) / 2.0;
            if self.tip_contact(mid) < form {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let (r, a, _) = self
            .flank_point(hi, self.tip_height())
            .ok_or_else(no_room)?;
        let first = r * a.cos();
        let (foot, _) = self.foot(first).ok_or_else(no_room)?;
        let inner = first.hypot(foot) + END_MARGIN * m;
        // Out to where the top land is MIN_TOP_LAND.
        let land = |x: f64| {
            self.envelope(x, self.tip_height())
                .map_or(f64::NEG_INFINITY, |half| 2.0 * half - MIN_TOP_LAND * m)
        };
        if land(first) <= 0.0 {
            return Err(no_room());
        }
        let (mut lo, mut hi) = (first, first + m);
        while land(hi) > 0.0 {
            lo = hi;
            hi += m;
            if hi > 4.0 * self.pitch_radius() {
                break;
            }
        }
        for _ in 0..100 {
            let mid = (lo + hi) / 2.0;
            if land(mid) > 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let max_face_width = lo - END_MARGIN * m - inner;
        if max_face_width <= 0.0 {
            return Err(no_room());
        }
        let outer = inner + self.face_width;
        Ok(Limits {
            inner,
            outer,
            first,
            last: outer + END_MARGIN * m,
            max_face_width,
        })
    }

    /// The values a crown gear can be made with.
    pub fn check(&self) -> Result<Limits, String> {
        let finite = [
            self.module,
            self.teeth,
            self.pinion_teeth,
            self.pressure_angle,
            self.backlash,
            self.face_width,
        ]
        .iter()
        .all(|v| v.is_finite());
        if !finite {
            return Err("the crown gear's values must be finite numbers".to_owned());
        }
        self.pinion().check()?;
        if self.pinion_teeth < MIN_TEETH {
            return Err(format!(
                "a crown gear's pinion needs at least {MIN_TEETH} teeth, got {}",
                self.pinion_teeth
            ));
        }
        if self.teeth <= self.pinion_teeth {
            return Err(format!(
                "a crown gear needs more teeth than its pinion ({}), got {}",
                self.pinion_teeth, self.teeth
            ));
        }
        let pitch = PI * self.module;
        if self.backlash < 0.0 || self.backlash > pitch / 4.0 {
            return Err(format!(
                "the backlash must be between 0 and a quarter of the pitch ({:.4} mm), got {}",
                pitch / 4.0,
                self.backlash
            ));
        }
        if self.face_width <= 0.0 {
            return Err(format!(
                "the crown gear's face width must be greater than zero, got {}",
                self.face_width
            ));
        }
        let limits = self.limits()?;
        if self.face_width > limits.max_face_width + 1.0e-9 {
            return Err(format!(
                "the crown gear's teeth come to a point within its face width: make the face width at most {:.4} mm",
                limits.max_face_width
            ));
        }
        // The spaces stay open at the roots.
        for x in [limits.first, limits.last] {
            let foot = self.half(x, self.root_height()).unwrap_or(f64::INFINITY);
            if foot >= x * (PI / self.teeth).sin() {
                return Err(
                    "the spaces between the crown gear's teeth close above their roots: give the crown gear more teeth"
                        .to_owned(),
                );
            }
        }
        Ok(limits)
    }

    /// The section at `x` (between the limits' `first` and `last`).
    pub fn section(&self, x: f64) -> Result<Section, String> {
        let failed = || "the crown gear's teeth could not be worked out".to_owned();
        let (foot, top) = self.foot(x).ok_or_else(failed)?;
        let tip_height = self.tip_height();
        let span = tip_height - top;
        // Every point of the flank is worked out (a NaN would show in the
        // fit): check them on the way.
        for i in 0..=16 {
            let z = top + span * f64::from(i) / 16.0;
            self.envelope(x, z).ok_or_else(failed)?;
        }
        let up = |s: f64| {
            let z = top + span * s;
            [self.envelope(x, z).unwrap_or(f64::NAN), z]
        };
        let down = |s: f64| {
            let z = tip_height - span * s;
            [-self.envelope(x, z).unwrap_or(f64::NAN), z]
        };
        let flank = fit(&up, 0.0, 1.0, FIT_TOLERANCE);
        let mirror = fit(&down, 0.0, 1.0, FIT_TOLERANCE);
        let tip = self.envelope(x, tip_height).ok_or_else(failed)?;
        Ok(Section {
            x,
            flank,
            mirror,
            foot,
            foot_top: top,
            tip,
            top: tip_height,
        })
    }

    /// The sections a tooth is lofted through, from `first` to `last`:
    /// about two a module, at least five.
    pub fn sections(&self, limits: &Limits) -> Result<Vec<Section>, String> {
        let length = limits.last - limits.first;
        let count = ((2.0 * length / self.module).ceil() as usize + 1).clamp(5, 33);
        (0..count)
            .map(|i| {
                let x = limits.first + length * i as f64 / (count - 1) as f64;
                self.section(x)
            })
            .collect()
    }
}

impl Section {
    /// Tooth `k`'s closed loop in the section's (u, v) coordinates, its
    /// base at the height `bottom` (below the roots).
    pub fn outline(&self, k: usize, bottom: f64) -> Vec<NamedSegment> {
        let line = |start: [f64; 2], end: [f64; 2]| SegmentGeometry::Line { start, end };
        vec![
            named("base", k, line([-self.foot, bottom], [self.foot, bottom])),
            named(
                "foot_b",
                k,
                line([self.foot, bottom], [self.foot, self.foot_top]),
            ),
            named("flank_b", k, self.flank.clone()),
            named("tip", k, line([self.tip, self.top], [-self.tip, self.top])),
            named("flank_a", k, self.mirror.clone()),
            named(
                "foot_a",
                k,
                line([-self.foot, self.foot_top], [-self.foot, bottom]),
            ),
        ]
    }
}

/// The angle between neighbouring teeth.
pub fn step(teeth: f64) -> f64 {
    TAU / teeth.round()
}

#[cfg(test)]
mod tests {
    use super::super::{bspline_point, bspline_range, half_angle_of, involute_half, radius_of};
    use super::*;

    fn crown(teeth: f64, pinion: f64, degrees: f64, width: f64) -> Crown {
        Crown {
            module: 1.0,
            teeth,
            pinion_teeth: pinion,
            pressure_angle: degrees.to_radians(),
            backlash: 0.0,
            face_width: width,
        }
    }

    #[test]
    fn at_the_pitch_circle_the_flank_is_the_basic_racks() {
        let g = crown(40.0, 20.0, 20.0, 1.5);
        let alpha = g.pressure_angle;
        let r2 = g.pitch_radius();
        // In the pinion's plane at R2 the pitch point is at height 0 and
        // half the tooth thickness from the tooth's middle.
        let mu = g.pinion_radius() * alpha.sin();
        let z = g.pinion_radius() - g.base_radius() * alpha.cos() - mu * alpha.sin();
        assert!(z.abs() < 1.0e-12);
        let (r, a, _) = g.flank_point(r2, 0.0).unwrap();
        assert!((r - r2).abs() < 1.0e-12);
        assert!((a * r2 - g.thickness() / 2.0).abs() < 1.0e-12);
        // Up and down the flank the rack's pressure angle: the width
        // changes by tan(alpha) per height, the angle measured as an arc.
        for dz in [-0.5, 0.5] {
            let (r, a, _) = g.flank_point(r2, dz).unwrap();
            let arc = a * r;
            let rack = g.thickness() / 2.0 - dz * alpha.tan();
            assert!((arc - rack).abs() < 2.0e-2, "{dz}: {arc} {rack}");
        }
    }

    #[test]
    fn crown_teeth_lie_between_the_undercut_and_the_point() {
        let g = crown(40.0, 20.0, 20.0, 1.5);
        let limits = g.check().unwrap();
        assert!(limits.inner > g.pitch_radius() - 1.0, "{limits:?}");
        assert!(limits.max_face_width > 1.5 && limits.max_face_width < 5.0);
        // Narrower outwards, the top land at least MIN_TOP_LAND.
        let inner = g.section(limits.first).unwrap();
        let outer = g.section(limits.last).unwrap();
        assert!(inner.tip > outer.tip);
        assert!(2.0 * outer.tip >= MIN_TOP_LAND - 1.0e-9);
        // The sections close.
        for section in [&inner, &outer] {
            let outline = section.outline(1, -1.5);
            let n = outline.len();
            for i in 0..n {
                let a = super::super::ends(&outline[i].geometry);
                let b = super::super::ends(&outline[(i + 1) % n].geometry);
                let gap = (a[1][0] - b[0][0]).hypot(a[1][1] - b[0][1]);
                assert!(gap < 1.0e-6, "{} and the next: {gap}", outline[i].name);
            }
        }
        // Too long a face, too few pinion teeth, too few crown teeth.
        let message = crown(40.0, 20.0, 20.0, 9.0).check().unwrap_err();
        assert!(message.contains("make the face width at most"), "{message}");
        // A pinion of six teeth: even with the crown's tips down to its base
        // circle the teeth come to a point at their inner end.
        let message = crown(40.0, 6.0, 20.0, 1.0).check().unwrap_err();
        assert!(message.contains("has no room for its teeth"), "{message}");
        let message = crown(20.0, 20.0, 20.0, 1.0).check().unwrap_err();
        assert!(message.contains("more teeth than its pinion"), "{message}");
    }

    // -----------------------------------------------------------------
    // Meshing: the crown's axis z, its pitch plane z = 0; the pinion's axis
    // along x at the height r1, a space of the pinion straight below it and
    // the crown's tooth 1 on the x axis at the start. Both turn through a
    // pitch of the pinion at zero backlash: no point of either lies inside
    // the other.

    /// The pinion's transverse profile: half-angles of its teeth by radius.
    struct PinionProfile {
        tooth: Tooth,
        form: f64,
        fillet: Vec<(f64, f64)>,
        tip: f64,
        root: f64,
    }

    impl PinionProfile {
        fn new(tooth: Tooth) -> Self {
            let half = external_half(&tooth).unwrap();
            let (a, b) = bspline_range(&half.fillet).unwrap();
            let mut fillet: Vec<(f64, f64)> = (0..=4000)
                .map(|i| {
                    let p = bspline_point(&half.fillet, a + (b - a) * i as f64 / 4000.0).unwrap();
                    (radius_of(p), half_angle_of(p))
                })
                .collect();
            fillet.sort_by(|x, y| x.0.total_cmp(&y.0));
            Self {
                tooth,
                form: half.form_radius,
                fillet,
                tip: tooth.tip_radius(),
                root: tooth.root_radius(),
            }
        }

        fn half(&self, r: f64) -> f64 {
            if r >= self.form {
                return involute_half(
                    self.tooth.thickness() / (2.0 * self.tooth.pitch_radius()),
                    self.tooth.pressure_angle,
                    self.tooth.base_radius(),
                    r,
                );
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
    }

    /// The deepest point of either part in the other.
    fn crown_mesh(g: &Crown) -> f64 {
        let limits = g.check().unwrap();
        let pinion = PinionProfile::new(g.pinion());
        let r1 = g.pinion_radius();
        let q = g.ratio();
        let p1 = TAU / g.pinion_teeth;
        let p2 = TAU / g.teeth;
        let (tip, root) = (g.tip_height(), g.root_height());
        let nearest = |angle: f64, step: f64| angle - (angle / step).round() * step;
        // The crown's half width at a point of its own frame (its tooth
        // nearest), > 0 inside.
        let in_crown = |p: [f64; 3]| {
            let r = p[0].hypot(p[1]);
            if p[2] > tip || p[2] < root || r < limits.inner || r > limits.outer {
                return f64::NEG_INFINITY;
            }
            let a = nearest(p[1].atan2(p[0]), p2);
            let (x, u) = (r * a.cos(), r * a.sin());
            g.half(x, p[2]).unwrap() - u.abs()
        };
        // The pinion's material at a point of the fixed frame with the
        // pinion turned by phi1, > 0 inside.
        let in_pinion = |p: [f64; 3], phi1: f64| {
            let (v, w) = (p[1], r1 - p[2]);
            let r = v.hypot(w);
            if r >= pinion.tip {
                return pinion.tip - r;
            }
            if r <= pinion.root {
                return pinion.root - r;
            }
            // From straight down towards +y, from tooth 1's middle.
            let a = nearest(v.atan2(w) - phi1 - p1 / 2.0, p1);
            r * (pinion.half(r) - a.abs())
        };
        let mut deepest = f64::NEG_INFINITY;
        let reach = limits.outer - limits.inner;
        for i in 0..=40 {
            let phi1 = p1 * (f64::from(i) / 40.0 - 0.5);
            let phi2 = q * phi1;
            let (s2, c2) = phi2.sin_cos();
            // The pinion's flanks, fillets and tips in planes across the
            // teeth, into the crown's frame.
            for j in 0..=12 {
                let c = limits.inner + reach * f64::from(j) / 12.0;
                for k in -2..=2 {
                    let middle = p1 / 2.0 + p1 * f64::from(k) + phi1;
                    let mut put = |r: f64, angle: f64| {
                        let (y, z) = (r * angle.sin(), r1 - r * angle.cos());
                        let p = [c * c2 + y * s2, -c * s2 + y * c2, z];
                        deepest = deepest.max(in_crown(p));
                    };
                    for n in 0..=60 {
                        let r = pinion.root + (pinion.tip - pinion.root) * f64::from(n) / 60.0;
                        let h = pinion.half(r);
                        put(r, middle - h);
                        put(r, middle + h);
                    }
                    let h = pinion.half(pinion.tip);
                    for n in 0..=8 {
                        put(pinion.tip, middle - h + 2.0 * h * f64::from(n) / 8.0);
                    }
                }
            }
            // The crown's flanks and tips, into the fixed frame.
            for j in 0..=12 {
                let x = limits.first + (limits.last - limits.first) * f64::from(j) / 12.0;
                for k in -1..=1 {
                    let turn = p2 * f64::from(k) + phi2;
                    let mut put = |u: f64, z: f64| {
                        let r = x.hypot(u);
                        if r < limits.inner || r > limits.outer {
                            return;
                        }
                        let a = u.atan2(x) + turn;
                        let p = [r * a.cos(), r * a.sin(), z];
                        deepest = deepest.max(in_pinion(p, phi1));
                    };
                    for n in 0..=40 {
                        let z = root + (tip - root) * f64::from(n) / 40.0;
                        let half = g.half(x, z).unwrap();
                        put(half, z);
                        put(-half, z);
                    }
                    let half = g.half(x, tip).unwrap();
                    for n in 0..=8 {
                        put(-half + 2.0 * half * f64::from(n) / 8.0, tip);
                    }
                }
            }
        }
        deepest
    }

    #[test]
    fn a_crown_gear_and_its_pinion_mesh_without_interference() {
        for (teeth, pinion, degrees, width) in [
            (40.0, 20.0, 20.0, 1.8),
            (30.0, 15.0, 20.0, 1.0),
            (40.0, 18.0, 25.0, 1.8),
        ] {
            let g = crown(teeth, pinion, degrees, width);
            let deepest = crown_mesh(&g);
            assert!(
                deepest < 1.0e-5,
                "{teeth} and {pinion} teeth: {deepest} mm deep"
            );
            assert!(
                deepest > -5.0e-2,
                "{teeth} and {pinion} teeth: {deepest} mm apart"
            );
        }
    }

    #[test]
    fn crown_sections_follow_the_flank() {
        let g = crown(40.0, 20.0, 20.0, 1.5);
        let limits = g.check().unwrap();
        for section in g.sections(&limits).unwrap() {
            let (a, b) = bspline_range(&section.flank).unwrap();
            for i in 0..=20 {
                let p = bspline_point(&section.flank, a + (b - a) * f64::from(i) / 20.0).unwrap();
                let off = (p[0] - g.envelope(section.x, p[1]).unwrap()).abs();
                assert!(off < 1.0e-5, "{}: {off} mm off", section.x);
            }
            assert!(section.foot > section.tip);
        }
    }
}
