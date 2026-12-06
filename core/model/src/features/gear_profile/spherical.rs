// SPDX-License-Identifier: MIT
//! Bevel gears' teeth on the spherical involute, and spiral bevel gears
//! (mitcad#2607), worked out without a geometry kernel.
//!
//! A bevel gear's teeth are cones through its apex, so its tooth form is a
//! curve on a sphere about the apex; on the sphere through the heel's pitch
//! circle (radius R_e, the outer cone distance) angles stand for lengths of
//! R_e times them. The flank is the spherical involute of the base cone
//! (sin δ_b = sin δ cos α): the curve a point of a plane through the apex
//! draws as the plane rolls on the base cone. Two such gears with the same
//! pressure angle at their common pitch cone line mesh exactly (the plane
//! is their line of action), as two involute spur gears do.
//!
//! The root is generated as a spur gear's is by its rack: the generating
//! crown gear (pitch angle 90 degrees, teeth of the basic rack's heights,
//! spherical involute flanks of the base cone 90° - α) rolls on the
//! pitch cone, and the circle of its tip fillet (0.38 m, smaller where its
//! tooth has no room for it) leaves its envelope below the flank, which
//! also cuts the undercut of small tooth counts into the flank. The tooth is
//! the same on every sphere about the apex, scaled: its heights fall to the
//! toe as its other sizes do.
//!
//! A spiral bevel gear's teeth turn about its axis along the face: on the
//! sphere of radius R by tan β ln(R / R_m) / sin δ (β the spiral angle,
//! R_m the mean cone distance), so that they run at the spiral angle to
//! the pitch cone's generators everywhere (a logarithmic spiral on the
//! developed pitch cone). On each sphere a spiral pair is the straight pair
//! turned by angles that roll on each other when the hands are opposite,
//! so it meshes as exactly as the straight pair does. A left-hand spiral
//! turns counterclockwise from the toe to the heel seen from the apex.
//!
//! Units: angles on the unit sphere about the apex in the tooth's own
//! right-handed frame, z along the gear's axis from the apex towards the
//! heel, the tooth's middle on the x axis, this half on the -y side.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mitcad_vec3::{add, combine, cross, dot, norm, scale, sub};

use super::{
    ADDENDUM, Bevel, BevelSection, DEDENDUM, FIT_TOLERANCE, NamedSegment, ROOT_FILLET, Tooth, fit,
    named, rotate,
};
use crate::profile::SegmentGeometry;

type V3 = [f64; 3];

/// How far a spiral bevel gear's teeth turn at most between two of the
/// sections they are lofted through (radians).
pub const SPIRAL_STEP: f64 = 0.05;

/// The fewest and the most sections a spiral bevel gear is lofted through.
pub const MIN_SPIRAL_SECTIONS: usize = 4;
pub const MAX_SPIRAL_SECTIONS: usize = 41;

/// The largest spiral angle (degrees, not included).
pub const MAX_SPIRAL_DEGREES: f64 = 60.0;

/// The azimuth a spherical involute of the base cone of half-angle `base`
/// has turned through at the polar angle `polar` (from the axis), from
/// where it leaves the base cone: the analogue of inv(a) = tan(a) - a.
pub fn spherical_involute(base: f64, polar: f64) -> f64 {
    let xi = (polar.cos() / base.cos()).clamp(-1.0, 1.0).acos();
    roll_azimuth(base, xi)
}

/// The same by the angle `xi` the generating plane has rolled the point
/// away from the base cone (in the plane: cos(polar) = cos(xi) cos(base)).
fn roll_azimuth(base: f64, xi: f64) -> f64 {
    let sin_b = base.sin();
    xi / sin_b - xi.sin().atan2(xi.cos() * sin_b)
}

/// `v` turned by `angle` right-handed about the unit `axis`.
fn rotate_about(v: V3, axis: V3, angle: f64) -> V3 {
    let (s, c) = angle.sin_cos();
    add(
        add(scale(v, c), scale(cross(axis, v), s)),
        scale(axis, dot(axis, v) * (1.0 - c)),
    )
}

fn rotate_z(v: V3, angle: f64) -> V3 {
    let (s, c) = angle.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}

fn unit(v: V3) -> V3 {
    scale(v, 1.0 / norm(v))
}

/// The angle between two directions.
fn angle_between(a: V3, b: V3) -> f64 {
    norm(cross(a, b)).atan2(dot(a, b))
}

/// A direction's polar angle from the axis.
pub fn polar_of(p: V3) -> f64 {
    p[2].clamp(-1.0, 1.0).acos()
}

/// A direction's angle from the tooth's middle towards -y.
pub fn half_angle_of(p: V3) -> f64 {
    (-p[1]).atan2(p[0])
}

/// The generating crown gear's tip fillet: in the world frame at the roll
/// 0 (the gear's frame then), its circle's centre and radius. The crown
/// turns by -phi sin δ about its axis while the gear turns by phi about z.
#[derive(Debug, Clone, Copy)]
struct Generator {
    sin_d: f64,
    axis: V3,
    pitch_point: V3,
    center: V3,
    radius: f64,
}

impl Generator {
    /// A point of the crown gear where the gear has turned by `phi`.
    fn tool(&self, p: V3, phi: f64) -> V3 {
        rotate_about(p, self.axis, -phi * self.sin_d)
    }

    /// The point the fillet cuts at the roll `phi`, in the gear's frame:
    /// the normal at the contact passes through the pitch line, on the
    /// fillet's side away from it.
    fn envelope(&self, phi: f64) -> V3 {
        let c = self.tool(self.center, phi);
        let toward = unit(sub(self.pitch_point, scale(c, dot(self.pitch_point, c))));
        let q = combine(c, self.radius.cos(), toward, -self.radius.sin());
        rotate_z(q, -phi)
    }
}

/// A bevel gear's tooth on the spherical involute, on the unit sphere.
#[derive(Debug, Clone)]
pub struct SphericalTooth {
    pub pitch_angle: f64,
    /// The base cone's half-angle δ_b.
    pub base_angle: f64,
    /// The tooth's half-angle about the axis at the pitch cone.
    pub half_pitch: f64,
    /// The polar angles of the tip, the root and where the involute starts.
    pub tip: f64,
    pub root: f64,
    pub form: f64,
    /// The half-angle of the fillet's start on the root cone, and of the
    /// flank's end on the tip cone.
    pub root_angle: f64,
    pub tip_angle: f64,
    /// The generating fillet cuts into the involute.
    pub undercut: bool,
    generator: Generator,
    /// The roll from the fillet's start on the root cone to its joint with
    /// the flank.
    fillet_range: (f64, f64),
    /// The flank's roll angles from the form cone to the tip cone.
    flank_range: (f64, f64),
}

impl SphericalTooth {
    /// The tooth of `tooth` (its module and backlash at the heel) on the
    /// pitch cone `pitch_angle` of the outer cone distance `cone_distance`.
    pub fn new(tooth: &Tooth, pitch_angle: f64, cone_distance: f64) -> Result<Self, String> {
        let delta = pitch_angle;
        let (sin_d, cos_d) = delta.sin_cos();
        let mu = tooth.module / cone_distance;
        let alpha = tooth.pressure_angle;
        let base = (sin_d * alpha.cos()).asin();
        let half_pitch = tooth.thickness() / (2.0 * tooth.pitch_radius());
        let tip = delta + ADDENDUM * mu;
        let root = delta - DEDENDUM * mu;
        if root <= 0.0 {
            return Err("the bevel gear's roots reach its axis: it needs more teeth".to_owned());
        }
        if tip >= FRAC_PI_2 - 1.0e-6 {
            return Err(
                "the bevel gear's teeth reach past square to its axis: make its pitch angle smaller (fewer teeth than its mate, or a smaller shaft angle)"
                    .to_owned(),
            );
        }
        let inv = |polar: f64| spherical_involute(base, polar);
        let half_at = |polar: f64| half_pitch + inv(delta) - inv(polar);

        // The generating crown gear: its axis square to the pitch point's
        // line, its pitch cone the plane through that line; its frame e1
        // (the pitch point), e2, e3 (its axis).
        let e1 = [sin_d, 0.0, cos_d];
        let e3 = [cos_d, 0.0, -sin_d];
        let e2 = cross(e3, e1);
        let crown_point = |polar: f64, azimuth: f64| {
            let (sp, cp) = polar.sin_cos();
            add(
                combine(e1, sp * azimuth.cos(), e2, sp * azimuth.sin()),
                scale(e3, cp),
            )
        };
        // Its tooth beside the gear tooth's -y flank: centred at `middle`,
        // its flank through the pitch cone where the gear tooth's is, a
        // spherical involute of the base cone 90° - α about its axis, its
        // tip at the gear's root.
        let tool_base = FRAC_PI_2 - alpha;
        let flank_at_pitch = tooth.thickness() / (2.0 * cone_distance);
        let middle = PI * mu / 2.0;
        let half_tool = middle - flank_at_pitch;
        let inv_square = spherical_involute(tool_base, FRAC_PI_2);
        let tool_azimuth =
            |polar: f64| middle - (half_tool + inv_square - spherical_involute(tool_base, polar));
        let tool_tip = FRAC_PI_2 + DEDENDUM * mu;
        if tool_azimuth(tool_tip) >= middle {
            return Err(
                "the bevel gear's generating teeth are pointed: use a smaller pressure angle"
                    .to_owned(),
            );
        }
        let flank_point = |polar: f64| crown_point(polar, tool_azimuth(polar));
        let lowest = (FRAC_PI_2 - 2.0 * mu).max(tool_base + 1.0e-6);
        // The point of the generating flank nearest to `p`, and how far.
        let closest = |p: V3| -> (f64, V3) {
            let ratio = (5f64.sqrt() - 1.0) / 2.0;
            let (mut a, mut b) = (lowest, tool_tip);
            let chord = |x: f64| norm(sub(p, flank_point(x)));
            let mut x1 = b - ratio * (b - a);
            let mut x2 = a + ratio * (b - a);
            let (mut f1, mut f2) = (chord(x1), chord(x2));
            for _ in 0..100 {
                if f1 < f2 {
                    b = x2;
                    x2 = x1;
                    f2 = f1;
                    x1 = b - ratio * (b - a);
                    f1 = chord(x1);
                } else {
                    a = x1;
                    x1 = x2;
                    f1 = f2;
                    x2 = a + ratio * (b - a);
                    f2 = chord(x2);
                }
            }
            let q = flank_point((a + b) / 2.0);
            (angle_between(p, q), q)
        };
        // The fillet circle of radius `rho` against the tip and the flank:
        // its centre's azimuth and the point where it meets the flank.
        let fillet_of = |rho: f64| -> (f64, V3) {
            let polar = tool_tip - rho;
            let start = tool_azimuth(polar);
            let (mut lo, mut hi) = (start, start + 4.0 * rho / polar.sin() + 1.0e-12);
            for _ in 0..80 {
                let mid = (lo + hi) / 2.0;
                if closest(crown_point(polar, mid)).0 < rho {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let azimuth = (lo + hi) / 2.0;
            (azimuth, closest(crown_point(polar, azimuth)).1)
        };
        // The basic rack's fillet, or the largest that fits the generating
        // tooth's tip (two fillets meeting in its middle).
        let mut radius = ROOT_FILLET * mu;
        let (mut azimuth, mut touch) = fillet_of(radius);
        if azimuth > middle {
            let (mut lo, mut hi) = (0.0, radius);
            for _ in 0..60 {
                let mid = (lo + hi) / 2.0;
                if fillet_of(mid).0 > middle {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            radius = lo;
            (azimuth, touch) = fillet_of(radius);
        }
        if radius <= 1.0e-6 * mu {
            return Err(
                "the bevel gear's generating teeth have no room for their root fillet".to_owned(),
            );
        }
        let generator = Generator {
            sin_d,
            axis: e3,
            pitch_point: e1,
            center: crown_point(tool_tip - radius, azimuth),
            radius,
        };
        // The roll where the fillet starts cutting the root (its centre
        // over the pitch line's meridian), and where it meets the flank
        // (the pitch line on the great circle through its centre and the
        // flank's point).
        let start = azimuth / sin_d;
        let normal = cross(generator.center, touch);
        let mut meet = (-dot(e1, normal)).atan2(dot(e2, normal));
        while meet - azimuth > FRAC_PI_2 {
            meet -= PI;
        }
        while azimuth - meet > FRAC_PI_2 {
            meet += PI;
        }
        let end = meet / sin_d;
        // Undercut: the generating flank's last contact lies on the line of
        // action beyond the base cone's.
        let last = generator.tool(touch, end);
        let to_base = (cos_d / base.cos()).clamp(-1.0, 1.0).acos();
        let undercut = angle_between(e1, last) > to_base + 1.0e-12;
        let gap = |phi: f64| {
            let p = generator.envelope(phi);
            let polar = polar_of(p);
            if polar < base {
                -1.0
            } else {
                half_angle_of(p) - half_at(polar)
            }
        };
        let crossing = if undercut {
            // The fillet's envelope cuts the involute: where it reaches it
            // first from the root.
            const STEPS: usize = 2000;
            let mut previous = start;
            let mut found = None;
            for i in 1..=STEPS {
                let phi = start + (end - start) * i as f64 / STEPS as f64;
                if gap(phi) >= 0.0 {
                    found = Some((previous, phi));
                    break;
                }
                previous = phi;
            }
            let (mut lo, mut hi) = found
                .ok_or("the undercut of so few teeth leaves the bevel gear no involute flank")?;
            for _ in 0..200 {
                let mid = (lo + hi) / 2.0;
                if gap(mid) >= 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            hi
        } else {
            end
        };
        let form = polar_of(generator.envelope(crossing));
        if form >= tip {
            return Err("the bevel gear's teeth have no involute flank below their tip".to_owned());
        }
        // The fillet's points climb from the root to the joint.
        let mut last_polar = 0.0;
        for i in 0..=64 {
            let polar = polar_of(generator.envelope(start + (crossing - start) * i as f64 / 64.0));
            if polar < last_polar - 1.0e-12 {
                return Err(
                    "the bevel gear's root fillet folds over: the gear has too few teeth"
                        .to_owned(),
                );
            }
            last_polar = polar;
        }
        let tip_angle = half_at(tip);
        if tip_angle <= 0.0 {
            return Err("the bevel gear's teeth are pointed below their tips".to_owned());
        }
        let roll = |polar: f64| (polar.cos() / base.cos()).clamp(-1.0, 1.0).acos();
        Ok(Self {
            pitch_angle: delta,
            base_angle: base,
            half_pitch,
            tip,
            root,
            form,
            root_angle: start,
            tip_angle,
            undercut,
            generator,
            fillet_range: (start, crossing),
            flank_range: (roll(form), roll(tip)),
        })
    }

    /// The tooth's half-angle about the axis on the flank at `polar` (from
    /// the form cone to the tip cone).
    pub fn flank_half_angle(&self, polar: f64) -> f64 {
        let inv = |p: f64| spherical_involute(self.base_angle, p);
        self.half_pitch + inv(self.pitch_angle) - inv(polar)
    }

    /// A point of the root fillet by its roll (between the ends of
    /// [`Self::fillet_range`]).
    pub fn fillet_point(&self, phi: f64) -> V3 {
        self.generator.envelope(phi)
    }

    pub fn fillet_range(&self) -> (f64, f64) {
        self.fillet_range
    }

    /// A point of the flank by the angle its generating plane has rolled
    /// (between the ends of [`Self::flank_range`]).
    pub fn flank_point(&self, xi: f64) -> V3 {
        let base = self.base_angle;
        let polar = (xi.cos() * base.cos()).clamp(-1.0, 1.0).acos();
        let h =
            self.half_pitch + spherical_involute(base, self.pitch_angle) - roll_azimuth(base, xi);
        let s = polar.sin();
        [s * h.cos(), -s * h.sin(), polar.cos()]
    }

    pub fn flank_range(&self) -> (f64, f64) {
        self.flank_range
    }

    /// The gear's outline of `teeth` teeth, tooth 1 centred at `phase`, on
    /// the plane square to the axis `distance` from the apex: each point
    /// of the teeth's cones where it meets the plane, turned about the axis
    /// by `twist` of its distance from the apex (a spiral bevel gear's,
    /// right-handed about the plane's normal towards the apex).
    pub fn outline(
        &self,
        teeth: usize,
        phase: f64,
        distance: f64,
        twist: &dyn Fn(f64) -> f64,
    ) -> Vec<NamedSegment> {
        let step = TAU / teeth as f64;
        // In the plane's coordinates the tooth's -y half is on its
        // clockwise side about the normal, as the involute form's.
        let plane = |p: V3, c: f64, mirror: bool| {
            let k = distance / p[2];
            let y = if mirror { -p[1] } else { p[1] };
            rotate([k * p[0], k * y], c + twist(k))
        };
        let arc = |polar: f64, from: f64, to: f64| {
            let turn = twist(distance / polar.cos());
            SegmentGeometry::Arc {
                center: [0.0, 0.0],
                radius: distance * polar.tan(),
                start_angle: from + turn,
                end_angle: to + turn,
            }
        };
        let (f0, f1) = self.fillet_range;
        let (x0, x1) = self.flank_range;
        let mut outline = Vec::with_capacity(6 * teeth);
        for i in 0..teeth {
            let k = i + 1;
            let c = phase + step * i as f64;
            let fillet = |mirror: bool| {
                fit(
                    &|phi| plane(self.fillet_point(phi), c, mirror),
                    f0,
                    f1,
                    FIT_TOLERANCE,
                )
            };
            let flank = |mirror: bool| {
                fit(
                    &|xi| plane(self.flank_point(xi), c, mirror),
                    x0,
                    x1,
                    FIT_TOLERANCE,
                )
            };
            outline.push(named("fillet_a", k, fillet(false)));
            outline.push(named("flank_a", k, flank(false)));
            outline.push(named(
                "tip",
                k,
                arc(self.tip, c - self.tip_angle, c + self.tip_angle),
            ));
            outline.push(named("flank_b", k, flank(true)));
            outline.push(named("fillet_b", k, fillet(true)));
            let (from, to) = (self.root_angle, step - self.root_angle);
            if to - from > 1.0e-9 {
                outline.push(named("root", k, arc(self.root, c + from, c + to)));
            }
        }
        outline
    }
}

/// One of the planar sections a spiral bevel gear's teeth are lofted
/// through: its plane `height` above the heel section's, towards the apex.
#[derive(Debug, Clone)]
pub struct SpiralSection {
    pub height: f64,
    pub outline: Vec<NamedSegment>,
}

impl Bevel {
    /// Whether the teeth lie on the spherical involute: asked for, or a
    /// spiral bevel gear's.
    pub fn spherical_teeth(&self) -> bool {
        self.spherical || self.spiral_angle != 0.0
    }

    /// The mean cone distance R_m, where a spiral bevel gear's teeth are
    /// not turned.
    pub fn mean_cone_distance(&self) -> f64 {
        self.cone_distance() - self.face_width / 2.0
    }

    /// How far a spiral bevel gear's teeth are turned about its axis at
    /// `distance` from its apex, right-handed about the axis towards the
    /// apex (counterclockwise seen from the apex: a left-hand spiral turns
    /// so from the toe to the heel); 0 for straight teeth.
    pub fn spiral_twist(&self, distance: f64) -> f64 {
        if self.spiral_angle == 0.0 {
            return 0.0;
        }
        let hand = if self.left_handed { 1.0 } else { -1.0 };
        hand * self.spiral_angle.tan() * (distance / self.mean_cone_distance()).ln()
            / self.pitch_angle.sin()
    }

    /// The values spherical involute and spiral teeth need besides the
    /// others ([`Bevel::check`]).
    pub(super) fn check_spherical(&self) -> Result<(), String> {
        let degrees = self.spiral_angle.to_degrees();
        if !(self.spiral_angle.is_finite() && (0.0..MAX_SPIRAL_DEGREES).contains(&degrees)) {
            return Err(format!(
                "the spiral angle must be at least 0 and less than {MAX_SPIRAL_DEGREES} degrees, got {degrees:.4} degrees"
            ));
        }
        if self.left_handed && self.spiral_angle == 0.0 {
            return Err("a bevel gear has no hand without a spiral angle".to_owned());
        }
        if self.spherical_teeth() && self.tooth.shift != 0.0 {
            return Err(if self.spiral_angle != 0.0 {
                "a spiral bevel gear has no profile shift".to_owned()
            } else {
                "a bevel gear with spherical involute teeth has no profile shift".to_owned()
            });
        }
        Ok(())
    }

    /// The heel section of teeth on the spherical involute, and a spiral
    /// bevel gear's sections from the heel to the toe.
    pub(super) fn spherical_section(&self, phase: f64) -> Result<BevelSection, String> {
        let t = &self.tooth;
        let re = self.cone_distance();
        let delta = self.pitch_angle;
        let tooth = SphericalTooth::new(t, delta, re)?;
        let m = t.module;
        let mu = m / re;
        // Heights along the axis from the apex of the back cone's points.
        let height = |polar: f64| re * polar.cos() / (polar - delta).cos();
        let toe = (re - self.face_width) / re;
        // The section planes: past every point of the heel and the toe.
        let margin = 0.05 * m;
        let section = height(tooth.root) + margin;
        let toe_section = toe * height(tooth.tip) - margin;
        if toe_section <= 0.0 {
            return Err("the bevel gear's teeth reach its apex".to_owned());
        }
        let z = t.teeth.round() as usize;
        let outline = tooth.outline(z, phase, section, &|_| 0.0);
        // The blank about the axis, as the involute form's: between the
        // back cone through the heel and the front cone through the toe,
        // out past the tips. (radius, height above the section plane
        // towards the apex.)
        let back_apex = re / delta.cos();
        let out = (tooth.tip + 2.0 * mu).min((tooth.tip + FRAC_PI_2) / 2.0);
        let r_out = re / (out - delta).cos();
        let point = |s: f64| [s * r_out * out.sin(), section - s * r_out * out.cos()];
        let back_axis = [0.0, section - back_apex];
        let front_axis = [0.0, section - toe * back_apex];
        let line = |name: &str, start: [f64; 2], end: [f64; 2]| NamedSegment {
            name: name.to_owned(),
            geometry: SegmentGeometry::Line { start, end },
        };
        let blank = vec![
            line("back_cone", back_axis, point(1.0)),
            line("outside", point(1.0), point(toe)),
            line("front_cone", point(toe), front_axis),
            line("axis", front_axis, back_axis),
        ];
        let toe_scale = toe_section / section;
        let spiral = if self.spiral_angle == 0.0 {
            Vec::new()
        } else {
            // As many sections as keep the turn between two small.
            let turn = self.spiral_angle.tan() * (1.0 / toe_scale).ln() / delta.sin();
            let count = ((turn / SPIRAL_STEP).ceil() as usize + 1)
                .clamp(MIN_SPIRAL_SECTIONS, MAX_SPIRAL_SECTIONS);
            (0..count)
                .map(|i| {
                    let s = 1.0 - (1.0 - toe_scale) * i as f64 / (count - 1) as f64;
                    SpiralSection {
                        height: section * (1.0 - s),
                        outline: tooth.outline(z, phase, s * section, &|r| self.spiral_twist(r)),
                    }
                })
                .collect()
        };
        Ok(BevelSection {
            outline,
            apex: section,
            scale: toe_scale,
            blank,
            spiral,
        })
    }

    /// The outside radius at the heel: where the tips meet the back cone.
    pub fn outside_radius(&self) -> f64 {
        let t = &self.tooth;
        let delta = self.pitch_angle;
        if self.spherical_teeth() {
            let re = self.cone_distance();
            let tip = delta + ADDENDUM * t.module / re;
            re * tip.sin() / (tip - delta).cos()
        } else {
            t.pitch_radius() + t.module * delta.cos()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::sample;
    use super::*;

    fn tooth(teeth: f64) -> Tooth {
        Tooth {
            module: 2.0,
            teeth,
            pressure_angle: 20f64.to_radians(),
            helix_angle: 0.0,
            shift: 0.0,
            backlash: 0.0,
        }
    }

    fn bevel(teeth: f64, mate: f64, spiral_degrees: f64, left_handed: bool) -> Bevel {
        Bevel {
            tooth: tooth(teeth),
            pitch_angle: Bevel::pitch_angle_of(teeth, mate, FRAC_PI_2),
            face_width: 8.0,
            spherical: true,
            spiral_angle: spiral_degrees.to_radians(),
            left_handed,
        }
    }

    /// The fillet's points as (polar angle, half-angle), from the root up.
    fn fillet_table(t: &SphericalTooth) -> Vec<(f64, f64)> {
        let (a, b) = t.fillet_range();
        (0..=400)
            .map(|i| {
                let p = t.fillet_point(a + (b - a) * i as f64 / 400.0);
                (polar_of(p), half_angle_of(p))
            })
            .collect()
    }

    /// The tooth's half-angle about the axis at `polar`, on the flank or
    /// on the fillet below it (`points`, its [`fillet_table`]); None outside
    /// the root and the tip.
    fn half_angle(t: &SphericalTooth, points: &[(f64, f64)], polar: f64) -> Option<f64> {
        if polar < t.root || polar > t.tip {
            return None;
        }
        if polar >= t.form {
            return Some(t.flank_half_angle(polar));
        }
        if polar <= points[0].0 {
            return Some(points[0].1);
        }
        points.windows(2).find_map(|w| {
            let ((p0, h0), (p1, h1)) = (w[0], w[1]);
            if polar >= p0 && polar <= p1 && p1 > p0 {
                Some(h0 + (h1 - h0) * (polar - p0) / (p1 - p0))
            } else {
                None
            }
        })
    }

    #[test]
    fn the_spherical_involute_starts_on_the_base_cone_and_turns_away() {
        let base = 0.6;
        assert!(spherical_involute(base, base).abs() < 1.0e-12);
        let a = spherical_involute(base, 0.7);
        let b = spherical_involute(base, 0.8);
        assert!(a > 0.0 && b > a, "{a} {b}");
        // Small angles: the plane involute's inv(a) = tan(a) - a of the
        // base circle sin(base) wide.
        let base: f64 = 1.0e-3;
        let polar: f64 = 1.2e-3;
        let plane = (base / polar).acos();
        let flat = plane.tan() - plane;
        let spherical = spherical_involute(base, polar);
        assert!(
            (spherical - flat).abs() < 1.0e-6 * flat,
            "{spherical} against {flat}"
        );
    }

    #[test]
    fn spherical_teeth_have_the_basic_racks_heights_and_thickness() {
        let b = bevel(20.0, 30.0, 0.0, false);
        let re = b.cone_distance();
        let t = SphericalTooth::new(&b.tooth, b.pitch_angle, re).unwrap();
        let mu = 2.0 / re;
        assert!((t.tip - (b.pitch_angle + mu)).abs() < 1.0e-12);
        assert!((t.root - (b.pitch_angle - 1.25 * mu)).abs() < 1.0e-12);
        // Half a pitch thick at the pitch cone (the pitch circle's arc).
        let half = t.flank_half_angle(b.pitch_angle);
        assert!((half - PI / 40.0).abs() < 1.0e-12, "{half}");
        assert!(!t.undercut);
        // The fillet starts on the root cone and meets the flank where the
        // involute starts.
        let (a, joint) = t.fillet_range();
        assert!((polar_of(t.fillet_point(a)) - t.root).abs() < 1.0e-9);
        let p = t.fillet_point(joint);
        assert!((polar_of(p) - t.form).abs() < 1.0e-9);
        assert!(
            (half_angle_of(p) - t.flank_half_angle(t.form)).abs() < 1.0e-7,
            "{} {}",
            half_angle_of(p),
            t.flank_half_angle(t.form)
        );
        let (x0, x1) = t.flank_range();
        assert!((polar_of(t.flank_point(x0)) - t.form).abs() < 1.0e-9);
        assert!((polar_of(t.flank_point(x1)) - t.tip).abs() < 1.0e-9);
        assert!(t.form >= t.base_angle && t.form < b.pitch_angle);
    }

    #[test]
    fn few_teeth_are_undercut_by_the_generating_fillet() {
        let b = bevel(8.0, 40.0, 0.0, false);
        let t = SphericalTooth::new(&b.tooth, b.pitch_angle, b.cone_distance()).unwrap();
        assert!(t.undercut);
        assert!(t.form > t.base_angle && t.form < t.tip);
    }

    #[test]
    fn spherical_sections_close_and_scale_to_the_toe() {
        for b in [bevel(20.0, 20.0, 0.0, false), bevel(20.0, 30.0, 35.0, true)] {
            let section = b.section(0.25).unwrap();
            assert!(section.scale > 0.0 && section.scale < 1.0);
            let outlines =
                std::iter::once(&section.outline).chain(section.spiral.iter().map(|s| &s.outline));
            for outline in outlines {
                assert_eq!(outline.len(), 6 * 20);
                let n = outline.len();
                for i in 0..n {
                    let a = sample(&outline[i].geometry, 8);
                    let b = sample(&outline[(i + 1) % n].geometry, 8);
                    let ends = [a[0], a[a.len() - 1]];
                    let next = [b[0], b[b.len() - 1]];
                    let gap = ends
                        .iter()
                        .flat_map(|p| next.map(|q| (p[0] - q[0]).hypot(p[1] - q[1])))
                        .fold(f64::INFINITY, f64::min);
                    assert!(
                        gap < 1.0e-6,
                        "{} and {} are {gap} apart",
                        outline[i].name,
                        outline[(i + 1) % n].name
                    );
                }
            }
        }
    }

    #[test]
    fn spiral_sections_turn_by_the_spiral_from_the_heel_to_the_toe() {
        let b = bevel(20.0, 30.0, 35.0, true);
        let section = b.section(0.0).unwrap();
        let spiral = &section.spiral;
        assert!(spiral.len() >= MIN_SPIRAL_SECTIONS);
        assert!(spiral[0].height.abs() < 1.0e-12);
        let last = spiral.last().unwrap();
        assert!((section.apex - last.height - section.scale * section.apex).abs() < 1.0e-9);
        // Tooth 1's tip arc on every section: turned by the twist at its
        // distance from the apex, counterclockwise outwards (left hand).
        let tip_start = |outline: &[NamedSegment]| match &outline[2].geometry {
            SegmentGeometry::Arc {
                radius,
                start_angle,
                ..
            } => (*radius, *start_angle),
            other => panic!("{other:?}"),
        };
        let (r0, a0) = tip_start(&section.outline);
        let mut previous = f64::NEG_INFINITY;
        for s in spiral.iter().rev() {
            let (r, a) = tip_start(&s.outline);
            let d = section.apex - s.height;
            let turn = b.spiral_twist(d.hypot(r));
            assert!((a - a0 - turn).abs() < 1.0e-12, "{a} {a0} {turn}");
            assert!((r / d - r0 / section.apex).abs() < 1.0e-12);
            assert!(turn > previous);
            previous = turn;
        }
        // Not turned at the mean cone distance; a right hand turns the
        // other way.
        assert!(b.spiral_twist(b.mean_cone_distance()).abs() < 1.0e-15);
        let right = Bevel {
            left_handed: false,
            ..b
        };
        assert!(
            (right.spiral_twist(b.cone_distance()) + b.spiral_twist(b.cone_distance())).abs()
                < 1.0e-15
        );
        assert!(b.spiral_twist(b.cone_distance()) > 0.0);
    }

    /// How deep `b`'s teeth reach into `a`'s at most while `a` turns
    /// through two pitches (an arc on the unit sphere about their common
    /// apex, negative for the least gap between them), the shaft angle 90
    /// degrees, each gear also turned by its spiral at the sphere of radius
    /// `distance`.
    fn mesh(a: &Bevel, b: &Bevel, distance: f64) -> f64 {
        let re = a.cone_distance();
        assert!((b.cone_distance() - re).abs() < 1.0e-9);
        let ta = SphericalTooth::new(&a.tooth, a.pitch_angle, re).unwrap();
        let tb = SphericalTooth::new(&b.tooth, b.pitch_angle, re).unwrap();
        let fillet_a = fillet_table(&ta);
        let (za, zb) = (a.tooth.teeth.round(), b.tooth.teeth.round());
        let (step_a, step_b) = (TAU / za, TAU / zb);
        // Gear a's axis along z, b's at the shaft angle in the xz plane,
        // their pitch cones touching along the x side; each one's x axis
        // towards that line.
        let shaft = a.pitch_angle + b.pitch_angle;
        let axis_b = [shaft.sin(), 0.0, shaft.cos()];
        let pitch = [a.pitch_angle.sin(), 0.0, a.pitch_angle.cos()];
        let x_b = unit(sub(pitch, scale(axis_b, dot(pitch, axis_b))));
        let y_b = cross(axis_b, x_b);
        // A spiral turns right-handed about the axis towards the apex: the
        // other way about the axis towards the heel.
        let spiral_a = -a.spiral_twist(distance);
        let spiral_b = -b.spiral_twist(distance);
        // Gear b's teeth near the pitch line in its own frame (it turns a
        // pitch at most): centred half a pitch from it (a's tooth 1 is on
        // it).
        let mut outline = Vec::new();
        let (f0, f1) = tb.fillet_range();
        let (x0, x1) = tb.flank_range();
        for k in -3..3 {
            let c = step_b * (f64::from(k) + 0.5);
            for mirror in [false, true] {
                for i in 0..=40 {
                    let t = i as f64 / 40.0;
                    for p in [
                        tb.fillet_point(f0 + (f1 - f0) * t),
                        tb.flank_point(x0 + (x1 - x0) * t),
                    ] {
                        let p = if mirror { [p[0], -p[1], p[2]] } else { p };
                        outline.push(rotate_z(p, c));
                    }
                }
            }
            for i in 0..=20 {
                let h = -tb.tip_angle + 2.0 * tb.tip_angle * i as f64 / 20.0;
                let s = tb.tip.sin();
                outline.push(rotate_z([s, 0.0, tb.tip.cos()], c + h));
            }
        }
        let mut deepest = f64::NEG_INFINITY;
        for i in 0..=200 {
            let turn_a = -step_a + 2.0 * step_a * i as f64 / 200.0;
            // The pitch cones roll: b turns the other way, by the ratio.
            let turn_b = -turn_a * a.pitch_angle.sin() / b.pitch_angle.sin();
            for p in &outline {
                let q = rotate_z(*p, turn_b + spiral_b);
                let world = add(combine(x_b, q[0], y_b, q[1]), scale(axis_b, q[2]));
                let local = rotate_z(world, -(turn_a + spiral_a));
                let polar = polar_of(local);
                let Some(half) = half_angle(&ta, &fillet_a, polar) else {
                    continue;
                };
                let azimuth = local[1].atan2(local[0]);
                let off = azimuth - (azimuth / step_a).round() * step_a;
                deepest = deepest.max((half - off.abs()) * polar.sin());
            }
        }
        deepest
    }

    /// Neither gear's teeth reach into the other's, and they touch.
    fn assert_meshes(a: &Bevel, b: &Bevel, distance: f64) {
        for (first, second) in [(a, b), (b, a)] {
            let deepest = mesh(first, second, distance);
            let (za, zb) = (first.tooth.teeth, second.tooth.teeth);
            assert!(deepest < 1.0e-9, "{za}:{zb} at {distance}: {deepest} deep");
            assert!(
                deepest > -1.0e-4,
                "{za}:{zb} at {distance}: the teeth do not touch ({deepest})"
            );
        }
    }

    #[test]
    fn spherical_bevel_pairs_mesh_without_interference_at_zero_backlash() {
        for (za, zb) in [(20.0, 30.0), (24.0, 24.0), (18.0, 36.0)] {
            let (a, b) = (bevel(za, zb, 0.0, false), bevel(zb, za, 0.0, false));
            assert_meshes(&a, &b, a.cone_distance());
        }
    }

    #[test]
    fn spiral_bevel_pairs_of_opposite_hands_mesh_on_every_sphere() {
        let a = bevel(20.0, 30.0, 35.0, true);
        let b = bevel(30.0, 20.0, 35.0, false);
        let re = a.cone_distance();
        for distance in [re - a.face_width, a.mean_cone_distance(), re] {
            assert_meshes(&a, &b, distance);
        }
        // The same hands do not mesh: on the sphere where b would have to
        // turn a quarter of its pitch the other way.
        let same = bevel(30.0, 20.0, 35.0, true);
        let quarter = TAU / 30.0 / 4.0;
        let distance = a.mean_cone_distance()
            * (quarter * b.pitch_angle.sin() / (2.0 * 35f64.to_radians().tan())).exp();
        assert!(distance < re);
        let deepest = mesh(&a, &same, distance);
        assert!(deepest > 1.0e-3, "{deepest}");
    }
}
