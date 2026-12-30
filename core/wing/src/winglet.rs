// SPDX-License-Identifier: MIT
//! Winglets (`docs/wings.md`, "Winglets"): the wing gone on past its last
//! station round a bend, up or down.
//!
//! **Where the sections are.** `s` is the length from the last station along
//! the quarter chord's line as seen from the front, `J` where the bend ends
//! and `L` the winglet's height. The section at `s` lies in a plane of its
//! own, through that line's point, with the x axis of the root and an axis
//! that is y turned by `ψ` about x. Along the bend, with `t = s / J`,
//!
//! `σ(t) = 3t² − 2t³`
//!
//! turns the plane from the last station's (`ψ = 0`) to the cant and the
//! line's direction from the last panel's dihedral to the cant. Its change
//! starts and ends at zero, so the bend is sharpest in its middle, where its
//! radius is the junction radius: `J = 1.5 r` times the angle.
//!
//! The quarter chord's way aft and the chord have the slopes of the last
//! panel at `s = 0` and even ones after the bend; between, `σ` goes from the
//! one to the other. The incidence goes along a cubic from the last
//! station's to the toe angle, the profile evenly after the bend to that of
//! the tip. At `s = 0` every point of the section therefore leaves the last
//! station along its own line on the last panel: the winglet and the wing
//! have one tangent plane all round the section.
//!
//! **Faces.** One cubic skin through as many exact sections as keep it
//! within the tolerance, and the last section's plane.

use mitcad_sketch::airfoil::{AirfoilSection, UnitSection};
use mitcad_sketch::geometry::P2;
use mitcad_vec3::Vec3;

use crate::flow::PlaceSlope;
use crate::loft::{loft, slope};
use crate::shell::{Cap, GAUSS, Role, in_plane};
use crate::spec::{QUARTER, Side, WingletSpec};
use crate::spline::{eval, greatest};
use crate::tips::{End, ROLES, Tip, check_end, plane_section};
use crate::wing::{MIN_SPAN, Row, StationPlace};

/// A section of a winglet, where it is: in the wing's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct WingletStation {
    /// From the last station along the winglet.
    pub along: f64,
    /// The quarter chord of the chord without its incidence.
    pub point: [f64; 3],
    /// The section's plane: the root's x axis, the direction that is up in
    /// the section, and the plane's normal, which the winglet goes on along.
    pub x_axis: [f64; 3],
    pub y_axis: [f64; 3],
    pub normal: [f64; 3],
    pub chord: f64,
    /// Against `x_axis`, about the normal.
    pub incidence: f64,
    /// The section, closed, from the trailing edge over the upper surface to
    /// the leading edge and back below.
    pub outline: Vec<[f64; 3]>,
}

/// A winglet's stations and lengths, mm.
#[derive(Debug, Clone, PartialEq)]
pub struct Winglet {
    /// Where it starts, where its bend ends (without a bend there is none),
    /// and its tip.
    pub stations: Vec<WingletStation>,
    /// Along it, from the last station to its tip.
    pub developed_length: f64,
    /// The bend's part of that.
    pub junction_length: f64,
    /// How far its tip is outwards of the last station and above it (below
    /// when negative), both of the quarter chord.
    pub projected_span: f64,
    pub projected_height: f64,
}

/// The values along a winglet.
struct Course<'a> {
    spec: &'a WingletSpec,
    /// The last station, and its values' slopes along the winglet.
    from: &'a StationPlace,
    slopes: PlaceSlope,
    /// The section there on a chord of 1, how its poles go on along the
    /// winglet and the section at the tip.
    unit: &'a UnitSection,
    turning: UnitSection,
    end: &'a UnitSection,
    /// The dihedral at the last station.
    rise: f64,
    /// The bend's length; 0 without one.
    bend: f64,
    /// Where the bend ends, from the last station: up and outwards.
    after: P2,
}

/// Where the section at a place is.
struct Pose {
    /// The quarter chord.
    at: Vec3,
    chord: f64,
    incidence: f64,
    pivot_ratio: f64,
    /// Of the section's plane.
    turn: f64,
    /// Of the line, and how fast the plane turns along it.
    way: f64,
    turning: f64,
    /// The parts of the tip's section, and of the last station's slope.
    part: f64,
    kept: f64,
}

/// `σ` at a place, its integral from the last station, its slope, and the
/// cubic that starts with the slope 1 and is gone, with its slope, at the
/// end of the bend.
struct Ramp {
    value: f64,
    sum: f64,
    slope: f64,
    kept: f64,
}

impl Course<'_> {
    fn ramp(&self, s: f64) -> Ramp {
        let bend = self.bend;
        if s >= bend {
            return Ramp {
                value: 1.0,
                sum: s - 0.5 * bend,
                slope: 0.0,
                kept: 0.0,
            };
        }
        let t = s / bend;
        Ramp {
            value: t * t * (3.0 - 2.0 * t),
            sum: bend * t * t * t * (1.0 - 0.5 * t),
            slope: 6.0 * t * (1.0 - t) / bend,
            kept: s * (1.0 - t) * (1.0 - t),
        }
    }

    /// The line's direction where `σ` is `value`.
    fn way(&self, value: f64) -> f64 {
        self.rise + (self.spec.cant - self.rise) * value
    }

    /// How far up and outwards the line gets in the bend up to `s`.
    fn bent(&self, s: f64) -> P2 {
        const PARTS: usize = 8;
        let step = s / PARTS as f64;
        let mut sum = [0.0; 2];
        for i in 0..PARTS {
            for (place, weight) in GAUSS {
                let at = (i as f64 + 0.5 + 0.5 * place) * step;
                let (up, out) = self.way(self.ramp(at).value).sin_cos();
                sum[0] += 0.5 * weight * step * up;
                sum[1] += 0.5 * weight * step * out;
            }
        }
        sum
    }

    fn pose(&self, s: f64) -> Pose {
        let (spec, from, slopes) = (self.spec, self.from, &self.slopes);
        let ramp = self.ramp(s);
        let whole = self.ramp(spec.height).sum;
        // What a value has gone on by that starts with the slope `start` and
        // has the slope `then` after the bend.
        let gone = |start: f64, then: f64| start * (s - ramp.sum) + then * ramp.sum;
        let chord_after = (spec.chord - from.chord - slopes.chord * (spec.height - whole)) / whole;
        let [up, out] = if s < self.bend {
            self.bent(s)
        } else {
            let (up, out) = spec.cant.sin_cos();
            let left = s - self.bend;
            [self.after[0] + left * up, self.after[1] + left * out]
        };
        let incidence = if self.bend > 0.0 {
            let after = spec.twist / (spec.height - self.bend);
            if s < self.bend {
                let t = s / self.bend;
                from.incidence
                    + (spec.toe - from.incidence) * ramp.value
                    + slopes.incidence * ramp.kept
                    + after * self.bend * t * t * (t - 1.0)
            } else {
                spec.toe + after * (s - self.bend)
            }
        } else {
            from.incidence + (spec.toe + spec.twist - from.incidence) * s / spec.height
        };
        Pose {
            at: [
                from.x + gone(slopes.x, spec.sweep.tan()),
                from.y + up,
                from.z + out,
            ],
            chord: from.chord + gone(slopes.chord, chord_after),
            incidence,
            pivot_ratio: from.pivot_ratio + slopes.pivot_ratio * ramp.kept,
            turn: spec.cant * ramp.value,
            way: self.way(ramp.value),
            turning: spec.cant * ramp.slope,
            part: ramp.sum / whole,
            kept: ramp.kept,
        }
    }

    /// The section on a chord of 1.
    fn unit_at(&self, pose: &Pose) -> UnitSection {
        let mut made = self.unit.clone();
        for (curve, turning, end) in [
            (&mut made.upper, &self.turning.upper, &self.end.upper),
            (&mut made.lower, &self.turning.lower, &self.end.lower),
        ] {
            for ((pole, slope), end) in curve
                .control
                .iter_mut()
                .zip(&turning.control)
                .zip(&end.control)
            {
                for k in 0..2 {
                    pole[k] += pose.part * (end[k] - pole[k]) + pose.kept * slope[k];
                }
            }
        }
        made
    }

    /// The section's poles in its plane, the upper curve's and the lower
    /// one's: from the axis x = 0 of the wing and the line's point.
    fn in_plane(&self, pose: &Pose) -> [Vec<P2>; 2] {
        let unit = self.unit_at(pose);
        let (sin, cos) = pose.incidence.sin_cos();
        let pivot = pose.at[0] + (pose.pivot_ratio - QUARTER) * pose.chord;
        let place = |p: &P2| {
            let (x, y) = (pose.chord * (p[0] - pose.pivot_ratio), pose.chord * p[1]);
            [pivot + cos * x + sin * y, cos * y - sin * x]
        };
        [unit.upper, unit.lower].map(|curve| curve.control.iter().map(place).collect())
    }

    fn row(&self, s: f64) -> Row {
        let pose = self.pose(s);
        let (origin, axes) = plane(&pose);
        let [upper, lower] = self.in_plane(&pose).map(|poles| {
            poles
                .into_iter()
                .map(|p| in_plane(origin, axes, p))
                .collect()
        });
        Row { upper, lower }
    }
}

/// The section's plane: its origin and axes.
fn plane(pose: &Pose) -> (Vec3, [Vec3; 2]) {
    let (sin, cos) = pose.turn.sin_cos();
    (
        [0.0, pose.at[1], pose.at[2]],
        [[1.0, 0.0, 0.0], [0.0, cos, -sin]],
    )
}

fn check_values(spec: &WingletSpec) -> Result<(), String> {
    use std::f64::consts::FRAC_PI_2;
    let refused = |message: &str| Err(message.to_owned());
    if !(spec.height.is_finite() && spec.height >= MIN_SPAN) {
        return refused("the winglet's height is zero or too short to model");
    }
    if !(spec.cant.is_finite() && spec.cant.abs() <= FRAC_PI_2 + 1e-9) {
        return refused(
            "the winglet's cant must be from 90 degrees down to 90 degrees up: beyond that it \
             leans back over the wing",
        );
    }
    if !(spec.sweep.is_finite() && spec.sweep.abs() < FRAC_PI_2) {
        return refused("the winglet's sweep must be less than 90 degrees either way");
    }
    if ![spec.toe, spec.toe + spec.twist]
        .iter()
        .all(|angle| angle.is_finite() && angle.abs() < FRAC_PI_2)
    {
        return refused(
            "the winglet's toe, and the toe and the twist together, must be less than 90 degrees \
             either way: beyond that its section is the wrong way round",
        );
    }
    if !(spec.junction_radius.is_finite() && spec.junction_radius >= 0.0) {
        return refused("the winglet's junction radius must not be negative");
    }
    Ok(())
}

pub(crate) fn winglet(end: &End<'_>, spec: &WingletSpec) -> Result<Tip, String> {
    /// An angle less than this is none.
    const STRAIGHT: f64 = 1e-9;
    check_values(spec)?;
    let (outwards, own) = end.wing.outward_slopes();
    let rise = outwards.y.atan();
    // Along the winglet instead of along z.
    let along = rise.cos();
    let angle = spec.cant.abs().max((spec.cant - rise).abs());
    let bend = if angle > STRAIGHT {
        1.5 * angle * spec.junction_radius
    } else {
        0.0
    };
    if angle > STRAIGHT && bend < MIN_SPAN {
        return Err(
            "a winglet that turns away from the wing needs a junction radius: without one the \
             wing's section would have to turn on the spot"
                .to_owned(),
        );
    }
    if bend + MIN_SPAN > spec.height {
        return Err(
            "the bend between the wing and the winglet is longer than the whole winglet: use a \
             smaller junction radius or a greater height"
                .to_owned(),
        );
    }
    let place = end.place;
    let slopes = PlaceSlope {
        x: along * outwards.x,
        y: along * outwards.y,
        chord: along * outwards.chord,
        incidence: along * outwards.incidence,
        pivot_ratio: along * outwards.pivot_ratio,
    };
    let unit = end.wing.last_unit();
    // The slope of the section on a chord of 1 from that at its own size.
    let mut turning = own;
    for (curve, at) in [
        (&mut turning.upper, &unit.upper),
        (&mut turning.lower, &unit.lower),
    ] {
        for (pole, at) in curve.control.iter_mut().zip(&at.control) {
            for k in 0..2 {
                pole[k] = (along * pole[k] - slopes.chord * at[k]) / place.chord;
            }
        }
    }
    let mut course = Course {
        spec,
        from: place,
        slopes,
        unit,
        turning,
        end: end.wing.end_unit(),
        rise,
        bend,
        after: [0.0; 2],
    };
    if bend > 0.0 {
        course.after = course.bent(bend);
    }
    check_course(end, &course)?;
    let row = |s: f64| {
        // The last station's own section to the last bit.
        if s <= 0.0 {
            end.row.clone()
        } else {
            course.row(s)
        }
    };
    const STEPS: f64 = 64.0;
    let height = spec.height;
    let (places, first) = if bend > 0.0 {
        (
            vec![0.0, 0.5 * bend, bend, 0.5 * (bend + height), height],
            // The last panel's own lines.
            end.lines
                .with(&end.lines, |line, _| line.map(|v| along * v)),
        )
    } else {
        (
            vec![0.0, 0.5 * height, height],
            slope(&row, 0.0, height / STEPS),
        )
    };
    let last = slope(&row, height, (bend - height) / STEPS);
    let skin = loft(
        places,
        &row,
        &[first, last],
        end.tolerance,
        "the winglet bends too sharply to be drawn within its tolerance: use a larger junction \
         radius, or less twist or a longer chord at its tip",
    )?;
    let pose = course.pose(height);
    let (origin, axes) = plane(&pose);
    let section = section_of(end, course.in_plane(&pose));
    check_end(end, &section)?;
    let cap = Cap::section(Role::Tip, origin, axes, &section);
    let patches = skin.patches(end.wing.knots(), ROLES);
    let mut tip = Tip::new(
        end,
        extension(end, &course, &row),
        patches,
        Some((cap, &section)),
    );
    let mut stations = vec![station(&course, end, 0.0)];
    if bend > 0.0 {
        stations.push(station(&course, end, bend));
    }
    stations.push(station(&course, end, height));
    tip.winglet = Some(Winglet {
        stations,
        developed_length: height,
        junction_length: bend,
        projected_span: pose.at[2] - place.z,
        projected_height: pose.at[1] - place.y,
    });
    Ok(tip)
}

fn section_of(end: &End<'_>, [upper, lower]: [Vec<P2>; 2]) -> AirfoilSection {
    plane_section(end.wing.knots(), upper, lower)
}

/// There is a section all along the winglet, it does not cross itself, and
/// each goes on outwards of the one before with every point: the inner side
/// of the bend does not fold over itself or run back into the wing.
fn check_course(end: &End<'_>, course: &Course<'_>) -> Result<(), String> {
    /// Places along the bend and along the rest, and along the section.
    const PLACES: usize = 48;
    const AROUND: usize = 48;
    /// The least of the way outwards that a point has to go for each
    /// millimeter along the winglet.
    const LEAST: f64 = 0.02;
    let (bend, height) = (course.bend, course.spec.height);
    let mut places: Vec<f64> = (1..=PLACES)
        .map(|i| bend * i as f64 / PLACES as f64)
        .filter(|s| *s > 0.0)
        .collect();
    places.extend((1..=PLACES).map(|i| bend + (height - bend) * i as f64 / PLACES as f64));
    let blended = course.unit != course.end
        || course
            .turning
            .upper
            .control
            .iter()
            .chain(&course.turning.lower.control)
            .any(|p| p[0].hypot(p[1]) > 1e-9);
    for (i, s) in places.iter().enumerate() {
        let pose = course.pose(*s);
        if !(pose.chord > 0.0 && pose.incidence.abs() < std::f64::consts::FRAC_PI_2) {
            return Err(
                "the winglet's section is lost in its bend: the last panel tapers or twists so \
                 fast that it runs out there. Use a smaller junction radius, or less taper or \
                 twist in the last panel"
                    .to_owned(),
            );
        }
        if blended && i % 4 == 0 {
            course.unit_at(&pose).check_crossing().map_err(|_| {
                "the profiles of the wing's last station and of the winglet's tip are too \
                 different: the winglet's surfaces cross between them"
                    .to_owned()
            })?;
        }
        let ahead = (pose.way - pose.turn).cos();
        let out = pose.turn.sin();
        for poles in course.in_plane(&pose) {
            for k in 0..=AROUND {
                let u = k as f64 / AROUND as f64;
                let up = eval(&poles, &end.knots, u).0[1];
                let folds = ahead - pose.turning * up < LEAST;
                let back = pose.at[2] - up * out < course.from.z - end.tolerance;
                if folds || back {
                    return Err(
                        "the bend between the wing and the winglet is tighter than the section \
                         is thick, so that its inner side would run into itself: use a larger \
                         junction radius"
                            .to_owned(),
                    );
                }
            }
        }
    }
    Ok(())
}

/// How far the winglet reaches outwards of the last station.
fn extension(end: &End<'_>, course: &Course<'_>, row: &dyn Fn(f64) -> Row) -> f64 {
    const PLACES: usize = 32;
    let height = course.spec.height;
    let mut places: Vec<f64> = (1..=PLACES)
        .map(|i| height * i as f64 / PLACES as f64)
        .collect();
    places.push(course.bend);
    let mut farthest = 0.0f64;
    for s in places {
        let row = row(s);
        for side in [Side::Upper, Side::Lower] {
            let out = |u: f64| eval(row.side(side), &end.knots, u).0[2];
            farthest = farthest.max(greatest(end.wing.knots(), &out) - course.from.z);
        }
    }
    farthest
}

fn station(course: &Course<'_>, end: &End<'_>, s: f64) -> WingletStation {
    const PIECES: usize = 24;
    let pose = course.pose(s);
    let (origin, axes) = plane(&pose);
    let (sin, cos) = pose.turn.sin_cos();
    let [upper, lower] = course.in_plane(&pose);
    let point = |poles: &[P2], i: usize| {
        let at = eval(poles, &end.knots, i as f64 / PIECES as f64).0;
        in_plane(origin, axes, at)
    };
    let mut outline: Vec<Vec3> = (0..=PIECES).rev().map(|i| point(&upper, i)).collect();
    // The leading edge is there already.
    outline.extend((1..=PIECES).map(|i| point(&lower, i)));
    outline.extend(outline.first().copied());
    WingletStation {
        along: s,
        point: pose.at,
        x_axis: axes[0],
        y_axis: axes[1],
        normal: [0.0, sin, cos],
        chord: pose.chord,
        incidence: pose.incidence,
        outline,
    }
}
