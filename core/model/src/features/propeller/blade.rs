// SPDX-License-Identifier: MIT
//! A propeller's blade in numbers (mitcad#7254): the definition's values
//! checked, the section at every place of the blade, and the net of
//! control points of its faces. Pure geometry, no kernel.
//!
//! **Coordinates.** Of the first blade: `r` from the propeller's axis along
//! the blade's own axis, `x` square to it in the plane of rotation, away
//! from the way the blade moves, and `y` along the propeller's axis, the way
//! it pulls. Every section is flat and square to the blade's axis. Its chord
//! lies at the blade angle β to the plane of rotation, the leading edge ahead
//! both ways: a point `a` along the chord from the twist axis and `b` across
//! it, on the upper side, is at `x = a cos β + b sin β`,
//! `y = b cos β - a sin β`. A wind turbine's sections are the profiles' with
//! the camber turned over (mitcad#8139); the wind comes from where `y` goes.
//!
//! **Between the stations** the chord follows [`Monotone`], the twist
//! [`Twist`], and the shape on a chord of 1 goes from one station's
//! [`Outline`] to the next one's by the share `3 t² - 2 t³`, so that it is
//! still at each station. Within the first station and beyond the last one
//! chord and shape stay.
//!
//! **The tip** begins where the diameter less its length says, and shortens
//! the chord about its reference point: by `cos φ` with `r` going out by
//! `sin φ` (elliptical), the same with less taken off (rounded), or by the
//! square of the way (raked, pointed). The place `v` along the blade is `r`
//! up to the tip, and in the first two tips the arc's angle times the
//! length, by which they are smooth to the end.
//!
//! **The diameter** is the one the blade sweeps: its farthest point from the
//! propeller's axis, a corner of a flat tip or a place on a round one, is on
//! it. [`Blade::new`] finds the end of the blade's axis from that.
//!
//! **The net.** The sections are cubic curves on the same knots, so the
//! blade's faces are cubic along the chord, and only each control point's
//! way along the blade is left to follow. That is the cubic with the way's
//! own points and derivatives at [`Blade::nodes`], which are added until
//! it lies within [`NET_TOLERANCE`] of the widest chord.
//!
//! **The shank** is the blade's round root, from its buried end to the last
//! of the circles and ellipses the stations begin with ([`Blade::shank`]).
//! It has faces of its own: along it the two surfaces and the closing curve's
//! face run into each other smoothly, farther out they meet at the trailing
//! edge's corners. An edge that did both would be a sharp one to a rounding
//! round the blade's foot, which would stop there and make a corner where
//! the foot is smooth.

use std::f64::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

use super::PropellerDef;
use super::definition::{BladeSection, BladeTip, MAX_STATIONS, PropellerUse};
use super::laws::{Monotone, Rate, Twist, TwistLaw, smooth_step};
use super::outline::{Outline, Round};
use super::shapes::{Shape, TurnedOver, Varying};
use crate::notice::said;
use crate::sketch::airfoil::{
    AirfoilProfile, CurvedPlate, MOST_PLATE_THICKNESS, Surfaces, TrailingEdge, UnitSection,
    UnitTrailingEdge,
};
use crate::sketch::geometry::P2;

/// The most blades of a propeller.
pub const MAX_BLADES: u32 = 60;

/// How far the blade's faces may be from its sections, as a share of the
/// widest chord.
pub(super) const NET_TOLERANCE: f64 = 5e-6;

/// The most nodes along one blade.
const MAX_NODES: usize = 400;

/// The least distance of two stations, as a share of the outer radius.
const APART: f64 = 1e-3;

/// How far out of the hub's radius the blade's buried end reaches.
pub(super) const BURIED: f64 = 0.98;

/// How far a blade that is cut by the cylinder of its diameter reaches past
/// it, as a share of the radius.
const OVER: f64 = 0.02;

/// Pieces of a span of the outline's curves where it is sampled.
const PIECES: usize = 6;

/// The twist axis of a propeller that names none, and the tip's reference.
const QUARTER: f64 = 0.25;
const MIDDLE: f64 = 0.5;

/// A point as `[r, x, y]` (see the module).
pub(in crate::features) type Place = [f64; 3];

/// A station with its values worked out.
#[derive(Debug, Clone)]
struct Station {
    radius: f64,
    size: f64,
    angle: Option<f64>,
    circle: bool,
    /// A circle or an ellipse.
    round: bool,
    sweep: f64,
    lean: f64,
}

/// How the tip shortens the chord.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Closing {
    Flat,
    Cylindrical,
    Rounded,
    Elliptical,
    Raked { slope: f64, end: f64 },
    Pointed,
}

/// The tip's values.
#[derive(Debug, Clone, Copy)]
struct Tip {
    closing: Closing,
    length: f64,
    /// Its reference point from the twist axis, on a chord of 1.
    reference: f64,
}

/// What depends on where the blade ends.
#[derive(Debug, Clone)]
struct Layout {
    /// The stations' radii, the last one no farther than the tip's start.
    at: Vec<f64>,
    size: Monotone,
    /// Where the tip starts, and the chord there with its derivative.
    start: f64,
    tip_chord: Rate,
    /// The sweep and the lean along the blade; none where every station has
    /// neither.
    shift: Option<[Monotone; 2]>,
}

/// One place along the blade: everything a point of its section needs, each
/// value with its derivative by the place `v`.
struct Spot {
    r: Rate,
    size: Rate,
    /// The chord's share the tip leaves.
    left: Rate,
    /// The rake's way back along the chord.
    back: Rate,
    angle: Rate,
    /// Between which stations, and how far.
    from: usize,
    to: usize,
    share: Rate,
    /// The sweep and the lean.
    shift: [Rate; 2],
}

/// See the module.
#[derive(Debug, Clone)]
pub(in crate::features) struct Blade {
    /// The propeller's outer radius, the hub's and half the hub's length.
    pub(in crate::features) radius: f64,
    pub(in crate::features) hub_radius: f64,
    half_length: f64,
    pub(in crate::features) count: u32,
    /// +1 turning clockwise (seen from behind), -1 counterclockwise.
    pub(in crate::features) hand: f64,
    stations: Vec<Station>,
    sections: Vec<UnitSection>,
    pub(super) outlines: Vec<Outline>,
    /// Points round every station's outline, the same places on each, and
    /// the leading edge's place among them.
    round: Vec<Vec<P2>>,
    pub(super) leading: usize,
    twist: Twist,
    tip: Tip,
    /// The transition's length and growth.
    transition: Option<[f64; 2]>,
    layout: Layout,
    /// Where the blade begins inside the hub.
    pub(super) begin: f64,
    /// The sections by the chord, where their shape depends on it.
    varying: Option<Varying>,
}

/// The section somewhere along the blade, millimeters and radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BladeAt {
    pub radius: f64,
    pub chord: f64,
    /// The greatest one, square to the chord.
    pub thickness: f64,
    /// Of the chord to the plane of rotation.
    pub blade_angle: f64,
    /// How far the section lies back and along the shaft.
    pub sweep: f64,
    pub lean: f64,
}

/// `value` above zero, else `message`.
fn above_zero(value: f64, message: &str) -> Result<f64, String> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(message.to_owned())
    }
}

/// `value` on the chord, else `message`.
fn on_chord(value: Option<f64>, or: f64, message: &str) -> Result<f64, String> {
    let value = value.unwrap_or(or);
    if (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(message.to_owned())
    }
}

/// The blade count's value as a number of blades.
pub(super) fn blade_count(value: f64) -> Result<u32, String> {
    let whole = value.round();
    if (value - whole).abs() < 1e-9 && whole >= 1.0 && whole <= f64::from(MAX_BLADES) {
        Ok(whole as u32)
    } else {
        Err(format!(
            "the number of blades must be a whole number from 1 to {MAX_BLADES}"
        ))
    }
}

impl Blade {
    /// The blade of a definition with its values (millimeters, radians,
    /// fractions), refused in words where it makes no propeller.
    pub(in crate::features) fn new(def: &PropellerDef<f64>) -> Result<Self, String> {
        Self::within(def, FRAC_PI_2)
    }

    /// Vanes that stand still (mitcad#8138): their chord may lie along the
    /// shaft too, at 90 degrees, and a little past it.
    pub(in crate::features) fn vanes(def: &PropellerDef<f64>) -> Result<Self, String> {
        Self::within(def, 1.2 * FRAC_PI_2)
    }

    /// Of blade angles under `steepest`.
    fn within(def: &PropellerDef<f64>, steepest: f64) -> Result<Self, String> {
        let count = blade_count(def.count)?;
        let radius = 0.5
            * above_zero(
                def.diameter,
                "the propeller's diameter must be greater than zero",
            )?;
        let hub_radius = 0.5
            * above_zero(
                def.hub_diameter,
                "the hub's diameter must be greater than zero",
            )?;
        if hub_radius >= radius {
            return Err("the hub must be smaller than the propeller's diameter".to_owned());
        }
        let half_length =
            0.5 * above_zero(def.hub_length, "the hub's length must be greater than zero")?;
        if let Some(bore) = def.bore_diameter {
            above_zero(bore, "the bore's diameter must be greater than zero")?;
            if bore >= 2.0 * BURIED * hub_radius {
                return Err(
                    "the bore is too large for the hub: leave a wall between them".to_owned(),
                );
            }
        }
        if let Some(blend) = def.blend_radius {
            above_zero(
                blend,
                "the blend radius at the hub must be greater than zero",
            )?;
        }
        let axis = on_chord(
            def.twist_axis_ratio,
            QUARTER,
            "the twist axis must lie on the chord, from 0 % at the leading edge to 100 % at the \
             trailing edge",
        )?;
        let stations = stations(def, radius)?;
        let tip = tip(def, axis)?;
        let twist = twist(def, &stations, steepest)?;
        let Sections {
            sections,
            outlines,
            varying,
        } = sections(def, &stations, axis, &tip)?;
        let sampled: Vec<(Vec<P2>, usize)> = outlines.iter().map(|o| o.round(PIECES)).collect();
        let leading = sampled[0].1;
        let last = stations[stations.len() - 1].radius;
        if last > radius - tip.length + 1e-9 * radius {
            return Err(said(
                if last > radius {
                    "the last station lies outside the propeller's diameter"
                } else {
                    "the last station lies in the tip: use a shorter tip or move the station inward"
                },
                format!(
                    "the last station is at {last} mm; the tip starts {} mm from the axis",
                    radius - tip.length
                ),
            ));
        }
        let transition = match &def.transition {
            Some(transition) => Some([
                above_zero(
                    transition.length,
                    "the length of the transition at the hub must be greater than zero",
                )?,
                if (1.0..=3.0).contains(&transition.growth_ratio) {
                    transition.growth_ratio
                } else {
                    return Err(
                        "the growth of the transition at the hub must be from 1 to 3 times the \
                         section"
                            .to_owned(),
                    );
                },
            ]),
            None => None,
        };
        let layout = Layout {
            at: Vec::new(),
            size: Monotone::new(vec![0.0], vec![0.0]),
            start: 0.0,
            tip_chord: [0.0; 2],
            shift: None,
        };
        let mut blade = Self {
            radius,
            hub_radius,
            half_length,
            count,
            hand: def.rotation.sign(),
            stations,
            sections,
            outlines,
            round: sampled.into_iter().map(|(points, _)| points).collect(),
            leading,
            twist,
            tip,
            transition,
            layout,
            begin: 0.0,
            varying,
        };
        blade.reach_out()?;
        blade.check_angles(steepest)?;
        blade.check_blends()?;
        blade.check_least(def.least_thickness)?;
        blade.bury()?;
        if let Some(blend) = def.blend_radius {
            blade.check_hub_blend(blend)?;
        }
        Ok(blade)
    }

    // Along the blade.

    /// The values that depend on the end of the blade's axis at `end`.
    fn lay_out(&mut self, end: f64) -> Result<(), String> {
        let start = end - self.tip.length;
        let least = self.hub_radius + self.transition.map_or(0.0, |[length, _]| length);
        if start <= least + APART * self.radius {
            return Err(if self.transition.is_some() {
                "the transition at the hub and the tip leave no blade between them: make them \
                 shorter"
            } else {
                "the tip leaves no blade outside the hub: make it shorter"
            }
            .to_owned());
        }
        let last = self.stations.len() - 1;
        let mut at: Vec<f64> = self.stations.iter().map(|s| s.radius).collect();
        at[last] = at[last].min(start);
        if last > 0 && at[last] - at[last - 1] < APART * self.radius {
            return Err(
                "the last two stations are too close to each other at the blade's end: move the \
                 inner one inward"
                    .to_owned(),
            );
        }
        let mut places = vec![0.0];
        places.extend_from_slice(&at);
        let mut sizes = vec![self.stations[0].size];
        sizes.extend(self.stations.iter().map(|s| s.size));
        if start > at[last] {
            places.push(start);
            sizes.push(self.stations[last].size);
        }
        let size = Monotone::new(places, sizes);
        let tip_chord = size.eval(start);
        let moved = self
            .stations
            .iter()
            .any(|s| s.sweep != 0.0 || s.lean != 0.0);
        let shift = moved.then(|| {
            [|s: &Station| s.sweep, |s: &Station| s.lean]
                .map(|of| Monotone::new(at.clone(), self.stations.iter().map(of).collect()))
        });
        self.layout = Layout {
            at,
            size,
            start,
            tip_chord,
            shift,
        };
        if self.tip.closing == Closing::Rounded && 2.0 * self.tip.length >= tip_chord[0] {
            return Err(
                "the rounded tip is too long for the chord there: its length must be less than \
                 half the chord, or use an elliptical tip"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// Where the tip starts, from the propeller's axis.
    pub(super) fn tip_start(&self) -> f64 {
        self.layout.start.min(self.radius)
    }

    /// Whether the blade ends on the cylinder of the diameter: it is laid
    /// out [`OVER`] it and cut there.
    pub(super) fn is_trimmed(&self) -> bool {
        self.tip.closing == Closing::Cylindrical
    }

    /// The stations' radii as the blade has them.
    pub(super) fn station_radii(&self) -> &[f64] {
        &self.layout.at
    }

    /// The last place along the blade.
    pub(in crate::features) fn end(&self) -> f64 {
        self.layout.start
            + match self.tip.closing {
                Closing::Flat | Closing::Cylindrical => 0.0,
                Closing::Rounded | Closing::Elliptical => self.tip.length * FRAC_PI_2,
                Closing::Raked { .. } | Closing::Pointed => self.tip.length,
            }
    }

    /// Whether the blade ends in a point.
    pub(super) fn is_pointed(&self) -> bool {
        matches!(self.tip.closing, Closing::Elliptical | Closing::Pointed)
    }

    fn spot(&self, v: f64) -> Spot {
        let Layout {
            at,
            size,
            start,
            tip_chord,
            shift,
        } = &self.layout;
        let (mut r, mut left, mut back) = ([v, 1.0], [1.0, 0.0], [0.0, 0.0]);
        let chord = if v <= *start {
            let mut chord = size.eval(v);
            if let Some([length, growth]) = self.transition {
                let [step, rise] = smooth_step(v - self.hub_radius, length);
                let grown = [growth + (1.0 - growth) * step, (1.0 - growth) * rise];
                chord = [
                    chord[0] * grown[0],
                    chord[1] * grown[0] + chord[0] * grown[1],
                ];
            }
            chord
        } else {
            let length = self.tip.length;
            let part = (v - start) / length;
            match self.tip.closing {
                Closing::Flat | Closing::Cylindrical => {}
                Closing::Rounded | Closing::Elliptical => {
                    // The very end to the last bit.
                    let (sin, cos) = if v >= self.end() {
                        (1.0, 0.0)
                    } else {
                        part.sin_cos()
                    };
                    r = [start + length * sin, cos];
                    let taken = if self.tip.closing == Closing::Elliptical {
                        1.0
                    } else {
                        2.0 * length / tip_chord[0]
                    };
                    left = [1.0 - taken * (1.0 - cos), -taken * sin / length];
                }
                Closing::Raked { slope, end } => {
                    left = [
                        1.0 - (1.0 - end) * part * part,
                        -2.0 * (1.0 - end) * part / length,
                    ];
                    back = [0.5 * slope * length * part * part, slope * part];
                }
                Closing::Pointed => {
                    let part = if v >= self.end() { 1.0 } else { part };
                    left = [1.0 - part * part, -2.0 * part / length];
                }
            }
            // The chord goes on as it comes in and is still at the end.
            let way = (r[0] - start) / length;
            let trend = tip_chord[1] / tip_chord[0];
            let value = tip_chord[0] * (trend * length * (way - 0.5 * way * way)).exp();
            [value, value * trend * (1.0 - way) * r[1]]
        };
        let last = at.len() - 1;
        let i = at.partition_point(|a| *a <= r[0]);
        let (from, to, share) = if i == 0 {
            (0, 0, [0.0; 2])
        } else if i > last {
            (last, last, [0.0; 2])
        } else {
            (i - 1, i, smooth_step(r[0] - at[i - 1], at[i] - at[i - 1]))
        };
        let [angle, turn] = self.twist.eval(r[0]);
        let shift = shift.as_ref().map_or([[0.0; 2]; 2], |laws| {
            [0, 1].map(|k| {
                let [value, slope] = laws[k].eval(r[0]);
                [value, slope * r[1]]
            })
        });
        Spot {
            r,
            size: chord,
            left,
            back,
            angle: [angle, turn * r[1]],
            from,
            to,
            share,
            shift,
        }
    }

    /// The point of `spot`'s section that is `from` on the outline of the
    /// station before it and `to` on the next one's, with its derivative.
    fn place(&self, spot: &Spot, from: P2, to: P2) -> [Place; 2] {
        let [share, moving] = spot.share;
        let unit = [0, 1].map(|k| from[k] + share * (to[k] - from[k]));
        let unit_rate = [0, 1].map(|k| moving * (to[k] - from[k]));
        let [size, size_rate] = spot.size;
        let [left, left_rate] = spot.left;
        let reference = self.tip.reference;
        let along = unit[0] * left + reference * (1.0 - left);
        let along_rate = unit_rate[0] * left + (unit[0] - reference) * left_rate;
        let (across, across_rate) = (unit[1] * left, unit_rate[1] * left + unit[1] * left_rate);
        let a = [
            size * along + spot.back[0],
            size_rate * along + size * along_rate + spot.back[1],
        ];
        let b = [size * across, size_rate * across + size * across_rate];
        let (sin, cos) = spot.angle[0].sin_cos();
        let (x, y) = (cos * a[0] + sin * b[0], cos * b[0] - sin * a[0]);
        let [sweep, lean] = spot.shift;
        [
            [spot.r[0], x + sweep[0], y + lean[0]],
            [
                spot.r[1],
                cos * a[1] + sin * b[1] + spot.angle[1] * y + sweep[1],
                cos * b[1] - sin * a[1] - spot.angle[1] * x + lean[1],
            ],
        ]
    }

    /// The outline of `spot`'s section on a chord of 1.
    fn outline_at(&self, spot: &Spot) -> Outline {
        let (from, to, share) = (spot.from, spot.to, spot.share[0]);
        let Some(varying) = &self.varying else {
            return self.outlines[from].between(&self.outlines[to], share);
        };
        let chord = spot.size[0] * spot.left[0];
        let first = varying.outline(from, chord, &self.outlines[from]);
        if from == to {
            first
        } else {
            first.between(&varying.outline(to, chord, &self.outlines[to]), share)
        }
    }

    /// The points `of` the section's outline at the place `v`.
    fn points_at(&self, v: f64, of: impl Fn(&Outline) -> Vec<P2>) -> Vec<Place> {
        let spot = self.spot(v);
        of(&self.outline_at(&spot))
            .into_iter()
            .map(|p| self.place(&spot, p, p)[0])
            .collect()
    }

    /// The control points of the section at the place `v`, each with its
    /// derivative; `control` has every station's.
    fn control_row(&self, v: f64, control: &[Vec<P2>]) -> Vec<[Place; 2]> {
        if self.varying.is_none() {
            return self.row(v, control);
        }
        // The shape goes with the chord through the fit of its curves: the
        // derivative by differences, at the blade's end from inside.
        let step = 1e-6 * self.radius;
        let at = |v: f64| self.points_at(v, Outline::control);
        let here = at(v);
        let slopes: Vec<Place> = if v + step > self.end() {
            let (near, far) = (at(v - step), at(v - 2.0 * step));
            (0..here.len())
                .map(|i| {
                    [0, 1, 2]
                        .map(|k| (3.0 * here[i][k] - 4.0 * near[i][k] + far[i][k]) / (2.0 * step))
                })
                .collect()
        } else {
            let (before, after) = (at(v - step), at(v + step));
            (0..here.len())
                .map(|i| [0, 1, 2].map(|k| (after[i][k] - before[i][k]) / (2.0 * step)))
                .collect()
        };
        here.into_iter().zip(slopes).map(|(p, d)| [p, d]).collect()
    }

    /// Every point of `points` (a list for each station, the same places on
    /// each) at the place `v`, with its derivative.
    fn row(&self, v: f64, points: &[Vec<P2>]) -> Vec<[Place; 2]> {
        let spot = self.spot(v);
        points[spot.from]
            .iter()
            .zip(&points[spot.to])
            .map(|(a, b)| self.place(&spot, *a, *b))
            .collect()
    }

    /// Points round the section at the place `v`, the leading edge's at
    /// [`Blade::leading`].
    pub(in crate::features) fn round_at(&self, v: f64) -> Vec<Place> {
        if self.varying.is_some() {
            return self.points_at(v, |outline| outline.round(PIECES).0);
        }
        self.row(v, &self.round).into_iter().map(|p| p[0]).collect()
    }

    /// How far the section at `v` reaches from the plane through the two
    /// axes.
    fn half_width(&self, v: f64) -> f64 {
        let points = self.round_at(v);
        let widths: Vec<f64> = points.iter().map(|p| p[1].abs()).collect();
        let mut best = 0;
        for (i, width) in widths.iter().enumerate() {
            if *width > widths[best] {
                best = i;
            }
        }
        let top = widths[best];
        // The corners of the trailing edge are what they are; between the
        // samples elsewhere the outline is round, and so its farthest place
        // the top of the parabola through three.
        if best == 0 || best == 2 * self.leading {
            return top;
        }
        let n = widths.len();
        // Its slope to the neighbor `i` and the way there.
        let to = |i: usize| {
            let way = (points[i][1] - points[best][1]).hypot(points[i][2] - points[best][2]);
            ((widths[i] - top) / way, way)
        };
        let ((before, back), (after, on)) = (to((best + n - 1) % n), to((best + 1) % n));
        let bend = (before + after) / (back + on);
        // Not of a section that has shrunk to a point.
        if bend < 0.0 && bend.is_finite() {
            top - (after - bend * on).powi(2) / (4.0 * bend)
        } else {
            top
        }
    }

    /// The squared distance of the section's farthest point at `v` from the
    /// propeller's axis.
    fn far(&self, v: f64) -> f64 {
        self.spot(v).r[0].powi(2) + self.half_width(v).powi(2)
    }

    /// The farthest any point of the blade is from the propeller's axis.
    pub(super) fn reach(&self) -> f64 {
        const ALONG: usize = 96;
        const IN_TIP: usize = 48;
        const NARROWER: usize = 40;
        let (start, end) = (self.layout.start, self.end());
        let mut places: Vec<f64> = (0..=ALONG)
            .map(|i| self.hub_radius + (start - self.hub_radius) * i as f64 / ALONG as f64)
            .collect();
        if end > start {
            places.extend((1..=IN_TIP).map(|i| start + (end - start) * i as f64 / IN_TIP as f64));
        }
        let far: Vec<f64> = places.iter().map(|v| self.far(*v)).collect();
        let mut best = 0;
        for (i, value) in far.iter().enumerate() {
            if *value > far[best] {
                best = i;
            }
        }
        // Between the two places next to it, by golden sections.
        let mut low = places[best.saturating_sub(1)];
        let mut high = places[(best + 1).min(places.len() - 1)];
        let golden = 0.5 * (5.0f64.sqrt() - 1.0);
        let mut found = far[best];
        for _ in 0..NARROWER {
            let (a, b) = (high - golden * (high - low), low + golden * (high - low));
            let (fa, fb) = (self.far(a), self.far(b));
            found = found.max(fa).max(fb);
            if fa > fb {
                high = b;
            } else {
                low = a;
            }
        }
        found.sqrt()
    }

    /// Lays the blade out so that it reaches the propeller's radius and no
    /// farther.
    fn reach_out(&mut self) -> Result<(), String> {
        const TRIES: usize = 80;
        if self.is_trimmed() {
            // A point of a section is never nearer to the shaft than the
            // section is: all of the last one lies outside the cylinder.
            return self.lay_out((1.0 + OVER) * self.radius);
        }
        let mut end = self.radius;
        self.lay_out(end)?;
        for _ in 0..TRIES {
            let reach = self.reach();
            if (reach - self.radius).abs() <= 1e-8 * self.radius {
                return Ok(());
            }
            let next = end * end + self.radius * self.radius - reach * reach;
            if next.is_nan() || next <= self.hub_radius * self.hub_radius {
                break;
            }
            end = next.sqrt();
            // Drawn in that far, the blade no longer has its stations: it is
            // its width that does not fit.
            if self.lay_out(end).is_err() {
                break;
            }
        }
        Err(
            "the blade is too wide for the propeller's diameter: use narrower chords or a larger \
             diameter"
                .to_owned(),
        )
    }

    /// The chord never stands along the propeller's axis or turns over.
    fn check_angles(&self, steepest: f64) -> Result<(), String> {
        const PLACES: usize = 200;
        let (low, high) = (BURIED * self.hub_radius, self.radius);
        for i in 0..=PLACES {
            let r = low + (high - low) * i as f64 / PLACES as f64;
            if self.twist.eval(r)[0].abs() >= steepest {
                return Err(
                    "the blade angles turn the blade past 90 degrees between its stations or \
                     towards an end: use smaller steps between them"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }

    /// Two different sections go over into each other without crossing.
    fn check_blends(&self) -> Result<(), String> {
        const BETWEEN: usize = 16;
        for pair in self.sections.windows(2) {
            if pair[0] == pair[1] {
                continue;
            }
            for i in 1..BETWEEN {
                pair[0]
                    .between(&pair[1], i as f64 / BETWEEN as f64)?
                    .check_crossing()
                    .map_err(|_| {
                        "two neighboring sections of the blade are too different: its surfaces \
                         cross between them"
                            .to_owned()
                    })?;
            }
        }
        Ok(())
    }

    /// The least thickness is one the blade can hold everywhere: it has a
    /// chord to its end, its round sections are thicker, and no chord is too
    /// narrow for a nose.
    fn check_least(&self, least: Option<f64>) -> Result<(), String> {
        const PLACES: usize = 64;
        let Some(least) = least else {
            return Ok(());
        };
        if self.is_pointed() {
            return Err(
                "a blade that ends in a point cannot keep a least thickness there: choose a flat, \
                 cylindrical, rounded or raked tip"
                    .to_owned(),
            );
        }
        let (begin, end) = (self.hub_radius, self.end());
        for i in 0..=PLACES {
            let spot = self.spot(begin + (end - begin) * i as f64 / PLACES as f64);
            let chord = spot.size[0] * spot.left[0];
            if least > MOST_PLATE_THICKNESS * chord {
                return Err(said(
                    "the blade is too narrow for its least thickness: use a longer chord there or \
                     a smaller thickness",
                    format!("the chord {} mm from the axis is {chord} mm", spot.r[0]),
                ));
            }
        }
        Ok(())
    }

    /// Finds where the blade begins: as far out as its whole section lies
    /// within the hub.
    fn bury(&mut self) -> Result<(), String> {
        const PLACES: usize = 64;
        let within = BURIED * self.hub_radius;
        let inside = |v: f64| self.far(v) <= within * within;
        let step = within / PLACES as f64;
        let Some(first) = (1..PLACES).find(|i| inside(within - *i as f64 * step)) else {
            return Err(
                "the blade's root is too wide for the hub: use a larger hub or a narrower root"
                    .to_owned(),
            );
        };
        let (mut low, mut high) = (
            within - first as f64 * step,
            within - (first - 1) as f64 * step,
        );
        for _ in 0..40 {
            let middle = 0.5 * (low + high);
            if inside(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        self.begin = low;
        for i in 0..=8 {
            let v = low + (self.hub_radius - low) * f64::from(i) / 8.0;
            if self
                .round_at(v)
                .iter()
                .any(|p| p[2].abs() >= self.half_length)
            {
                return Err(
                    "the hub is too short for the blade's root: use a longer hub, a smaller root \
                     or a smaller angle there"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }

    /// The hub is long enough for a blend of `radius` at its edge with the
    /// blades. The ball that rolls along the edge touches the hub at least
    /// its radius past the root's highest point, and has to touch it there
    /// all the way round. (Said here at once: the kernel's fillet takes long
    /// to give up on it.)
    fn check_hub_blend(&self, radius: f64) -> Result<(), String> {
        const PLACES: usize = 8;
        // The least the root reaches along the shaft where the ball may
        // touch it, so that nothing with room is refused.
        let root = (0..=PLACES)
            .map(|i| {
                let v = self.hub_radius + radius * i as f64 / PLACES as f64;
                self.round_at(v.min(self.layout.start))
                    .iter()
                    .fold(0.0, |far: f64, p| far.max(p[2].abs()))
            })
            .fold(f64::INFINITY, f64::min);
        if root + radius >= self.half_length {
            return Err(said(
                "the hub is too short for the blend at the blades' roots: use a smaller blend \
                 radius, a longer hub or a smaller root",
                format!(
                    "a blend of {radius} mm reaches {} mm from the middle of the hub, whose half \
                     length is {} mm",
                    root + radius,
                    self.half_length
                ),
            ));
        }
        Ok(())
    }

    // What the blade is at a radius.

    /// The section where the blade's axis is `radius` from the propeller's,
    /// between the hub and the tip's start.
    pub(in crate::features) fn at(&self, radius: f64) -> BladeAt {
        let spot = self.spot(radius);
        let unit: Vec<P2> = if self.varying.is_some() {
            self.outline_at(&spot).round(PIECES).0
        } else {
            self.round[spot.from]
                .iter()
                .zip(&self.round[spot.to])
                .map(|(a, b)| [0, 1].map(|k| a[k] + spot.share[0] * (b[k] - a[k])))
                .collect()
        };
        BladeAt {
            radius,
            chord: spot.size[0] * spot.left[0],
            thickness: spot.size[0] * spot.left[0] * self.thickness(&unit),
            blade_angle: spot.angle[0],
            sweep: spot.shift[0][0],
            lean: spot.shift[1][0],
        }
    }

    /// The greatest height of an outline's upper surface over its lower one.
    fn thickness(&self, unit: &[P2]) -> f64 {
        // From the trailing edge to the leading one.
        let lower = &unit[..=self.leading];
        let height = |x: f64| {
            let i = lower
                .partition_point(|p| p[0] > x)
                .clamp(1, lower.len() - 1);
            let ([xa, ya], [xb, yb]) = (lower[i - 1], lower[i]);
            if xa > xb {
                ya + (yb - ya) * ((xa - x) / (xa - xb)).clamp(0.0, 1.0)
            } else {
                ya
            }
        };
        unit[self.leading..]
            .iter()
            .take(self.leading + 1)
            .map(|p| p[1] - height(p[0]))
            .fold(0.0, f64::max)
    }

    /// The widest section outside the hub.
    pub(super) fn widest(&self) -> BladeAt {
        const PLACES: usize = 400;
        let (low, high) = (self.hub_radius, self.tip_start());
        let mut best = self.at(low);
        let even = (1..=PLACES).map(|i| low + (high - low) * i as f64 / PLACES as f64);
        for r in even.chain(self.layout.at.iter().copied().filter(|r| *r > low)) {
            let here = self.at(r);
            if here.chord > best.chord {
                best = here;
            }
        }
        best
    }

    // The faces.

    /// The places along the blade its faces' cubics go through.
    pub(super) fn nodes(&self) -> Result<Vec<f64>, String> {
        let end = self.end();
        let near = 1e-9 * self.radius;
        let mut breaks = vec![self.hub_radius, self.layout.start];
        if let Some([length, _]) = self.transition {
            breaks.push(self.hub_radius + length);
        }
        breaks.extend_from_slice(&self.layout.at);
        breaks.retain(|v| *v > self.begin + near && *v < end - near);
        breaks.sort_by(f64::total_cmp);
        breaks.dedup_by(|b, a| *b - *a < near);
        let mut nodes = vec![self.begin];
        nodes.extend(breaks);
        nodes.push(end);
        let control: Vec<Vec<P2>> = self.outlines.iter().map(Outline::control).collect();
        let widest = self.stations.iter().map(|s| s.size).fold(0.0, f64::max);
        let tolerance = NET_TOLERANCE * widest;
        let mut rows: Vec<Vec<[Place; 2]>> = nodes
            .iter()
            .map(|v| self.control_row(*v, &control))
            .collect();
        let mut i = 0;
        while i + 1 < nodes.len() {
            let (a, b) = (nodes[i], nodes[i + 1]);
            let close = [0.25, 0.5, 0.75].iter().all(|t| {
                self.control_row(a + (b - a) * t, &control)
                    .iter()
                    .zip(rows[i].iter().zip(&rows[i + 1]))
                    .all(|(exact, (from, to))| {
                        let cubic = cubic(from, to, b - a, *t);
                        let off = [0, 1, 2].map(|k| exact[0][k] - cubic[k]);
                        // Not a number is never within the tolerance.
                        off[0].hypot(off[1]).hypot(off[2]) <= tolerance
                    })
            });
            if close {
                i += 1;
                continue;
            }
            if nodes.len() >= MAX_NODES {
                return Err(
                    "the blade turns or changes too fast along its length to be modeled: use a \
                     longer transition or smaller steps between the stations"
                        .to_owned(),
                );
            }
            let middle = 0.5 * (a + b);
            nodes.insert(i + 1, middle);
            rows.insert(i + 1, self.control_row(middle, &control));
        }
        Ok(nodes)
    }

    /// The rows of control points along the blade, each every curve's of
    /// [`Outline::control`]: two at every node, the ways' own points at the
    /// two ends.
    pub(super) fn net(&self, nodes: &[f64]) -> Vec<Vec<Place>> {
        let control: Vec<Vec<P2>> = self.outlines.iter().map(Outline::control).collect();
        let last = nodes.len() - 1;
        let mut net = Vec::with_capacity(2 * nodes.len());
        for (i, v) in nodes.iter().enumerate() {
            let row = self.control_row(*v, &control);
            let moved = |by: f64| -> Vec<Place> {
                row.iter()
                    .map(|[p, d]| [0, 1, 2].map(|k| p[k] + by * d[k]))
                    .collect()
            };
            net.push(if i == 0 {
                moved(0.0)
            } else {
                moved((nodes[i - 1] - v) / 3.0)
            });
            net.push(if i == last {
                moved(0.0)
            } else {
                moved((nodes[i + 1] - v) / 3.0)
            });
        }
        net
    }

    /// The node where the shank's faces end and the others begin (see the
    /// module); none where the stations begin with an airfoil or no round one
    /// lies outside the hub.
    pub(super) fn shank(&self, nodes: &[f64]) -> Option<usize> {
        let rounds = self.stations.iter().take_while(|s| s.round).count();
        let end = *self.layout.at.get(rounds.checked_sub(1)?)?;
        if end - self.hub_radius < APART * self.radius {
            return None;
        }
        // Every station is a node, but for one at the blade's very end.
        let near = 2e-9 * self.radius;
        let node = nodes.iter().position(|v| (v - end).abs() < near)?;
        (node > 0 && node + 1 < nodes.len()).then_some(node)
    }

    /// The volume of the blade from its buried end to its tip, mm³: the
    /// sections' areas over the way out, by three Gauss points between
    /// every two nodes.
    pub(super) fn volume(&self, nodes: &[f64]) -> f64 {
        let outer = 0.6f64.sqrt();
        let gauss = [(-outer, 5.0 / 9.0), (0.0, 8.0 / 9.0), (outer, 5.0 / 9.0)];
        nodes
            .windows(2)
            .map(|w| {
                let (middle, half) = (0.5 * (w[0] + w[1]), 0.5 * (w[1] - w[0]));
                gauss
                    .iter()
                    .map(|(x, weight)| {
                        let spot = self.spot(middle + half * x);
                        let area = self.outline_at(&spot).area();
                        let scale = spot.size[0] * spot.left[0];
                        weight * half * area * scale * scale * spot.r[1]
                    })
                    .sum::<f64>()
            })
            .sum()
    }

    /// The blades, at `angles`, keep clear of each other: of the cuts by
    /// cylinders round the propeller's axis no two blades' cross.
    pub(super) fn check_clearance(&self, angles: &[f64]) -> Result<(), String> {
        const RADII: usize = 40;
        const ALONG: usize = 160;
        if angles.len() < 2 {
            return Ok(());
        }
        // How far each blade is ahead of each other one, once each.
        let mut turns: Vec<f64> = angles
            .iter()
            .flat_map(|a| angles.iter().map(move |b| (b - a).rem_euclid(TAU)))
            .filter(|turn| *turn > 1e-9 && *turn < TAU - 1e-9)
            .collect();
        turns.sort_by(f64::total_cmp);
        turns.dedup_by(|b, a| *b - *a < 1e-9);
        let (begin, end) = (self.begin, self.end());
        let rows: Vec<Vec<Place>> = (0..=ALONG)
            .map(|i| self.round_at(begin + (end - begin) * i as f64 / ALONG as f64))
            .collect();
        let around = |p: &Place| p[0].hypot(p[1]);
        let reached = |row: &[Place], pick: fn(f64, f64) -> f64, or: f64| {
            row.iter().map(around).fold(or, pick)
        };
        // The cylinders that cut the blade all round.
        let low = reached(&rows[0], f64::max, 0.0);
        let high = reached(&rows[ALONG], f64::min, f64::INFINITY).min(self.radius);
        let points = rows[0].len();
        for i in 0..RADII {
            let cylinder = low + (high - low) * i as f64 / RADII as f64;
            let mut cut: Vec<P2> = Vec::with_capacity(points);
            for j in 0..points {
                let Some(k) = (1..rows.len()).find(|k| around(&rows[*k][j]) >= cylinder) else {
                    continue;
                };
                let (a, b) = (rows[k - 1][j], rows[k][j]);
                let (ra, rb) = (around(&a), around(&b));
                let part = if rb > ra {
                    ((cylinder - ra) / (rb - ra)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let p = [0, 1, 2].map(|m| a[m] + part * (b[m] - a[m]));
                cut.push([p[1].atan2(p[0]), p[2]]);
            }
            if meets_a_copy(&cut, &turns) {
                return Err(
                    "the blades run into each other: use fewer or narrower blades, a larger hub \
                     or a steeper angle"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }
}

/// Whether a blade's cut crosses the cut of another blade, one of `turns`
/// (rising) ahead of it.
fn meets_a_copy(cut: &[P2], turns: &[f64]) -> bool {
    let n = cut.len();
    let (low, high) = cut
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p[0]), b.max(p[0]))
        });
    turns.iter().take_while(|by| **by <= high - low).any(|by| {
        let copy = |i: usize| [cut[i % n][0] + by, cut[i % n][1]];
        (0..n).any(|i| {
            let a = [cut[i], cut[(i + 1) % n]];
            // Only what the copy has beside it can meet it.
            a[0][0].max(a[1][0]) >= low + by && (0..n).any(|j| cross(a, [copy(j), copy(j + 1)]))
        })
    })
}

/// The cubic through two points with their derivatives, `step` apart, at the
/// share `t` between them.
fn cubic(a: &[Place; 2], b: &[Place; 2], step: f64, t: f64) -> Place {
    let (t2, t3) = (t * t, t * t * t);
    [0, 1, 2].map(|k| {
        (2.0 * t3 - 3.0 * t2 + 1.0) * a[0][k]
            + (t3 - 2.0 * t2 + t) * step * a[1][k]
            + (3.0 * t2 - 2.0 * t3) * b[0][k]
            + (t3 - t2) * step * b[1][k]
    })
}

/// Whether two pieces of a line cross.
fn cross(a: [P2; 2], b: [P2; 2]) -> bool {
    let side =
        |[p, q]: [P2; 2], r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    side(a, b[0]) * side(a, b[1]) < 0.0 && side(b, a[0]) * side(b, a[1]) < 0.0
}

/// The stations' values, from the hub outward.
fn stations(def: &PropellerDef<f64>, radius: f64) -> Result<Vec<Station>, String> {
    if def.stations.len() > MAX_STATIONS {
        return Err(format!("a blade has at most {MAX_STATIONS} stations"));
    }
    let mut stations: Vec<Station> = Vec::with_capacity(def.stations.len());
    for station in &def.stations {
        let id = &station.id;
        let r = match (station.radius, station.radius_ratio) {
            (Some(r), None) => r,
            (None, Some(ratio)) => ratio * radius,
            _ => return Err(super::ONE_RADIUS.to_owned()),
        };
        if !(r.is_finite() && r > 0.0) {
            return Err(said(
                "a station's radius must be greater than zero",
                format!("station {id}: radius {r} mm"),
            ));
        }
        if let Some(before) = stations.last()
            && r - before.radius < APART * radius
        {
            return Err(said(
                if r < before.radius {
                    "the stations are not in order: each must lie farther out than the one before"
                } else {
                    "two stations lie at the same radius: move them apart or remove one"
                },
                format!(
                    "station {id}: radius {r} mm after one at {} mm",
                    before.radius
                ),
            ));
        }
        let (size, what) = match &station.section {
            BladeSection::Circle { diameter } => (
                *diameter,
                "a round station's diameter must be greater than zero",
            ),
            BladeSection::Ellipse { chord, thickness } => {
                if !(thickness.is_finite() && *thickness > 0.0 && *thickness <= 5.0 * *chord) {
                    return Err(said(
                        "an elliptical station's thickness must be greater than zero and at most \
                         five times its chord",
                        format!("station {id}: thickness {thickness} mm, chord {chord} mm"),
                    ));
                }
                (*chord, "a station's chord must be greater than zero")
            }
            BladeSection::Airfoil { chord, .. } | BladeSection::Plate { chord, .. } => {
                (*chord, "a station's chord must be greater than zero")
            }
        };
        let (sweep, lean) = (station.sweep.unwrap_or(0.0), station.lean.unwrap_or(0.0));
        if !(sweep.abs() < radius && lean.abs() < 2.0 * radius) {
            return Err(said(
                "a station's sweep must be less than the outer radius and its lean less than the \
                 diameter",
                format!("station {id}: sweep {sweep} mm, lean {lean} mm"),
            ));
        }
        above_zero(size, what).map_err(|e| said(e, format!("station {id}: {size} mm")))?;
        stations.push(Station {
            radius: r,
            size,
            angle: station.blade_angle,
            circle: station.section.is_circle(),
            round: station.section.is_round(),
            sweep,
            lean,
        });
    }
    Ok(stations)
}

fn tip(def: &PropellerDef<f64>, axis: f64) -> Result<Tip, String> {
    let (closing, length, reference) = match &def.tip {
        BladeTip::Flat => {
            return Ok(Tip {
                closing: Closing::Flat,
                length: 0.0,
                reference: 0.0,
            });
        }
        BladeTip::Cylindrical => {
            return Ok(Tip {
                closing: Closing::Cylindrical,
                length: 0.0,
                reference: 0.0,
            });
        }
        BladeTip::Rounded {
            length,
            chord_reference_ratio,
        } => (Closing::Rounded, *length, *chord_reference_ratio),
        BladeTip::Elliptical {
            length,
            chord_reference_ratio,
        } => (Closing::Elliptical, *length, *chord_reference_ratio),
        BladeTip::Raked {
            length,
            rake_angle,
            end_chord_ratio,
            chord_reference_ratio,
        } => {
            if !(rake_angle.is_finite() && rake_angle.to_degrees().abs() <= 75.0) {
                return Err("the tip's rake angle must be at most 75 degrees either way".to_owned());
            }
            if !(*end_chord_ratio >= 0.05 && *end_chord_ratio <= 1.0) {
                return Err(
                    "the raked tip's end chord must be from 5 % to 100 % of the chord it starts \
                     with"
                        .to_owned(),
                );
            }
            (
                Closing::Raked {
                    slope: rake_angle.tan(),
                    end: *end_chord_ratio,
                },
                *length,
                *chord_reference_ratio,
            )
        }
        BladeTip::Pointed {
            length,
            chord_reference_ratio,
        } => (Closing::Pointed, *length, *chord_reference_ratio),
    };
    Ok(Tip {
        closing,
        length: above_zero(length, "the tip's length must be greater than zero")?,
        reference: on_chord(
            reference,
            MIDDLE,
            "the tip's chord reference must lie on the chord, from 0 % at the leading edge to \
             100 % at the trailing edge",
        )? - axis,
    })
}

fn twist(def: &PropellerDef<f64>, stations: &[Station], steepest: f64) -> Result<Twist, String> {
    let law = match def.pitch {
        Some(pitch) => TwistLaw::Pitch(above_zero(
            pitch,
            "the propeller's pitch must be greater than zero",
        )?),
        None => {
            let (mut at, mut angles) = (Vec::new(), Vec::new());
            for station in stations.iter().filter(|s| !s.circle) {
                let angle = station.angle.ok_or_else(|| super::NO_ANGLE.to_owned())?;
                if !(angle.is_finite() && angle.abs() < steepest) {
                    return Err(
                        "a station's blade angle must be less than 90 degrees either way"
                            .to_owned(),
                    );
                }
                at.push(station.radius);
                angles.push(angle);
            }
            TwistLaw::Angles(Monotone::new(at, angles))
        }
    };
    let shank = stations
        .iter()
        .rposition(|s| s.circle)
        .and_then(|i| Some([stations[i].radius, stations.get(i + 1)?.radius]));
    Ok(Twist { law, shank })
}

/// A net of [`Blade::net`] over `nodes` as two that meet at the node `at`, in
/// the ways' own points there: the same surface in two pieces.
pub(super) fn split_net(net: &[Vec<Place>], nodes: &[f64], at: usize) -> [Vec<Vec<Place>>; 2] {
    let (before, after) = (nodes[at] - nodes[at - 1], nodes[at + 1] - nodes[at]);
    let share = before / (before + after);
    let seam: Vec<Place> = net[2 * at]
        .iter()
        .zip(&net[2 * at + 1])
        .map(|(p, q)| [0, 1, 2].map(|k| p[k] + share * (q[k] - p[k])))
        .collect();
    let mut inner = net[..=2 * at].to_vec();
    inner.push(seam.clone());
    let mut outer = vec![seam];
    outer.extend_from_slice(&net[2 * at + 1..]);
    [inner, outer]
}

/// The stations' sections on a chord of 1, all on the same knots.
struct Sections {
    /// Each on its own station's chord.
    sections: Vec<UnitSection>,
    outlines: Vec<Outline>,
    /// Where they depend on the chord.
    varying: Option<Varying>,
}

/// The profile of an airfoil station, a wind turbine's turned over, with its
/// trailing edge on the chord `size`; with a `least` thickness never sharp, as a point has no direction
/// to be thick in.
fn airfoil(
    def: &PropellerDef<f64>,
    profile: Option<&AirfoilProfile<f64>>,
    size: f64,
) -> Result<Box<dyn Surfaces>, String> {
    let edge = def.trailing_edge.on_unit_chord(size)?;
    let profile = profile.unwrap_or(&def.profile);
    let made = |edge| -> Result<Box<dyn Surfaces>, String> {
        let surfaces = profile.surfaces(edge)?;
        Ok(match def.used_as {
            PropellerUse::Propeller => surfaces,
            PropellerUse::WindTurbine => Box::new(TurnedOver(surfaces)),
        })
    };
    let surfaces = made(edge)?;
    let Some(least) = def.least_thickness else {
        return Ok(surfaces);
    };
    if matches!(def.trailing_edge, TrailingEdge::Sharp) {
        return Err(
            "a sharp trailing edge has no thickness: choose another trailing edge, or no least \
             thickness"
                .to_owned(),
        );
    }
    if UnitSection::fit(&[&*surfaces])?[0].is_sharp() {
        return made(UnitTrailingEdge::Thick(1e-3 * least / size));
    }
    Ok(surfaces)
}

/// The least and the greatest chord the blade has near each station, and the
/// station's own between them: the chords go through the stations' without
/// passing them, but for the growth at the hub and the tip.
fn chords_near(def: &PropellerDef<f64>, stations: &[Station], tip: &Tip) -> Vec<[f64; 3]> {
    let grown = def.transition.as_ref().map_or(1.0, |t| t.growth_ratio);
    let last = stations.len() - 1;
    let left = match tip.closing {
        Closing::Rounded => (1.0 - 2.0 * tip.length / stations[last].size).max(0.1),
        Closing::Raked { end, .. } => end,
        _ => 1.0,
    };
    (0..=last)
        .map(|i| {
            let near = &stations[i.saturating_sub(1)..=(i + 1).min(last)];
            let own = stations[i].size;
            let least = near.iter().map(|s| s.size).fold(own, f64::min);
            let most = near.iter().map(|s| s.size).fold(own, f64::max);
            [
                if i == last { least * left } else { least },
                own,
                most * grown,
            ]
        })
        .collect()
}

fn sections(
    def: &PropellerDef<f64>,
    stations: &[Station],
    axis: f64,
    tip: &Tip,
) -> Result<Sections, String> {
    if let Some(least) = def.least_thickness {
        above_zero(
            least,
            "the least thickness of the blade must be greater than zero",
        )?;
    }
    // The airfoils first: whether they are sharp decides how the round
    // sections are closed. A plate never is.
    let mut airfoils: Vec<Option<Rc<dyn Surfaces>>> = Vec::with_capacity(stations.len());
    let mut sharp: Option<bool> = None;
    let mut plates = false;
    for (station, values) in def.stations.iter().zip(stations) {
        let BladeSection::Airfoil { profile, .. } = &station.section else {
            if let BladeSection::Plate { .. } = &station.section {
                plates = true;
            }
            airfoils.push(None);
            continue;
        };
        let surfaces = airfoil(def, profile.as_deref(), values.size).map_err(|e| {
            if profile.is_some() {
                said(e.clone(), format!("station {}: {e}", station.id))
            } else {
                e
            }
        })?;
        let ends = UnitSection::fit(&[&*surfaces])?[0].is_sharp();
        if *sharp.get_or_insert(ends) != ends {
            return Err(
                "one station's airfoil has a sharp trailing edge and another's does not: choose \
                 a sharp or a custom trailing edge for the propeller"
                    .to_owned(),
            );
        }
        airfoils.push(Some(Rc::from(surfaces)));
    }
    if plates && sharp == Some(true) {
        return Err(
            "a curved plate's trailing edge is as thick as the plate, and the airfoils' is sharp: \
             choose a custom trailing edge for the propeller"
                .to_owned(),
        );
    }
    let sharp = sharp.unwrap_or(false);
    let shapes: Vec<Shape> = def
        .stations
        .iter()
        .zip(airfoils)
        .map(|(station, airfoil)| {
            Ok(match (&station.section, airfoil) {
                (_, Some(airfoil)) => Shape::Airfoil(airfoil),
                (BladeSection::Circle { diameter }, _) => {
                    thick_enough(&station.id, *diameter, def.least_thickness)?;
                    Shape::Round(Round::new(1.0, sharp))
                }
                (BladeSection::Ellipse { chord, thickness }, _) => {
                    thick_enough(&station.id, *thickness, def.least_thickness)?;
                    Shape::Round(Round::new(thickness / chord, sharp))
                }
                (
                    BladeSection::Plate {
                        chord,
                        thickness,
                        camber_ratio,
                        camber_position_ratio,
                    },
                    _,
                ) => {
                    let camber = camber_ratio.unwrap_or(0.0);
                    let position = camber_position_ratio.unwrap_or(MIDDLE);
                    // Said with the station's name, before any fit.
                    CurvedPlate::new(thickness / chord, camber, position)
                        .map_err(|e| said(e, format!("station {}", station.id)))?;
                    Shape::Plate {
                        thickness: *thickness,
                        camber,
                        position,
                        turned_over: def.used_as == PropellerUse::WindTurbine,
                    }
                }
                (BladeSection::Airfoil { .. }, None) => {
                    return Err("the blade's sections could not be made".to_owned());
                }
            })
        })
        .collect::<Result<_, String>>()?;
    let rounds: Vec<Option<Round>> = shapes
        .iter()
        .map(|shape| match shape {
            Shape::Round(round) => Some(*round),
            _ => None,
        })
        .collect();
    let varying = if plates || def.least_thickness.is_some() {
        let chords = chords_near(def, stations, tip);
        Some(Varying::new(
            shapes.clone(),
            def.least_thickness,
            axis,
            &chords,
        )?)
    } else {
        None
    };
    let sections = match &varying {
        Some(varying) => stations
            .iter()
            .enumerate()
            .map(|(i, station)| varying.section(i, station.size))
            .collect::<Result<_, _>>()?,
        None => {
            let surfaces: Vec<&dyn Surfaces> = shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Airfoil(airfoil) => Some(&**airfoil),
                    Shape::Round(round) => Some(round as &dyn Surfaces),
                    Shape::Plate { .. } => None,
                })
                .collect();
            UnitSection::fit(&surfaces)?
        }
    };
    let outlines = sections
        .iter()
        .zip(&rounds)
        .map(|(section, round)| {
            Outline::new(section, if round.is_some() { MIDDLE } else { axis }, *round)
        })
        .collect();
    Ok(Sections {
        sections,
        outlines,
        varying,
    })
}

/// A round section is as thick as the blade has to be.
fn thick_enough(id: &str, thickness: f64, least: Option<f64>) -> Result<(), String> {
    match least {
        Some(least) if thickness < least => Err(said(
            "a round station is thinner than the blade's least thickness",
            format!("station {id}: {thickness} mm, not {least} mm"),
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
