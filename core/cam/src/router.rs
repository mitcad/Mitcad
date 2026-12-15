// SPDX-License-Identifier: MIT
//! Router bits (mitcad#2604; docs/cam.md, "Router bits"): the profiles of
//! woodworking router bits, as the CAM tool library keeps them and as
//! Router Edge cuts them in the model.
//!
//! A router bit is a body of revolution. Its cutting edge is a half
//! profile in (r, h): r the distance from the bit's axis, h the height
//! above the cutter's lowest point (the bottom of the cutting edge; a
//! bearing, when the bit has one, turns below it and does not cut). The
//! profiles:
//!
//! - **Straight**: `diameter`, cutting `length`: r = diameter / 2.
//! - **Dovetail**: widest at the bottom, its sides `angle` (degrees) from
//!   the axis, narrowing upwards over the cutting `length`.
//! - **Chamfer**: a cone from the bearing's radius (or the tip's) at the
//!   bottom out to `diameter`, its side `angle` (degrees) from the axis.
//! - **Roundover**: a concave quarter circle of `radius` from the bearing
//!   out: it leaves a convex round on the edge.
//! - **Cove**: a convex quarter circle of `radius`: it leaves a concave
//!   cove.
//! - **Ogee**: a roundover then a cove, both of `radius`, `2 radius` high.
//! - **Bead**: a roundover with a `quirk`: a step of that size into both
//!   faces beside the round.
//! - **Custom**: `points` (r, h) of the cutting edge from the bottom up,
//!   joined by straight lines.
//!
//! Lengths are millimetres, angles degrees, as the tool library's.

use serde::{Deserialize, Serialize};

/// The most points of a custom profile.
pub const MAX_POINTS: usize = 200;

/// The kind of a router bit's profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouterProfile {
    #[default]
    Straight,
    Dovetail,
    Chamfer,
    Roundover,
    Cove,
    Ogee,
    Bead,
    Custom,
}

impl RouterProfile {
    /// The kind in words, for a tool's default name.
    pub fn words(self) -> &'static str {
        match self {
            RouterProfile::Straight => "straight router bit",
            RouterProfile::Dovetail => "dovetail bit",
            RouterProfile::Chamfer => "chamfer bit",
            RouterProfile::Roundover => "roundover bit",
            RouterProfile::Cove => "cove bit",
            RouterProfile::Ogee => "ogee bit",
            RouterProfile::Bead => "beading bit",
            RouterProfile::Custom => "profile bit",
        }
    }

    /// Whether the profile's size is its `radius` (and the cutting
    /// diameter follows from it and the bearing).
    pub fn sized_by_radius(self) -> bool {
        matches!(
            self,
            RouterProfile::Roundover
                | RouterProfile::Cove
                | RouterProfile::Ogee
                | RouterProfile::Bead
        )
    }
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// A router bit: its profile and sizes (the module's documentation). The
/// sizes a profile does not use are left at zero.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RouterBit {
    pub profile: RouterProfile,
    /// The largest cutting diameter of a straight, dovetail or chamfer bit.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub diameter: f64,
    /// The radius of a roundover, cove, ogee (each of its arcs) or bead.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub radius: f64,
    /// A dovetail's or chamfer's side from the axis, degrees.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: f64,
    /// The cutting length of a straight or dovetail bit; of the others,
    /// when more than their profile is high, the full diameter goes on
    /// up to it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub length: f64,
    /// A bead's step into the faces beside its round.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub quirk: f64,
    /// The cutting diameter at the bottom of a chamfer or radius-sized
    /// profile. On older bits the cutting edge starts at the bearing
    /// (one quirk farther out on a bead).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip_diameter: Option<f64>,
    /// The bearing's diameter; zero: no bearing.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bearing: f64,
    /// A custom profile's points (r, h) from the bottom up.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
}

/// A piece of a bit's cutting edge in (r, h).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BitSegment {
    Line {
        start: [f64; 2],
        end: [f64; 2],
    },
    /// From `start` to `end` about `center`, counter-clockwise (r to the
    /// right, h up) when `ccw`; a quarter turn or less.
    Arc {
        start: [f64; 2],
        end: [f64; 2],
        center: [f64; 2],
        ccw: bool,
    },
}

impl BitSegment {
    pub fn start(&self) -> [f64; 2] {
        match *self {
            BitSegment::Line { start, .. } | BitSegment::Arc { start, .. } => start,
        }
    }

    pub fn end(&self) -> [f64; 2] {
        match *self {
            BitSegment::Line { end, .. } | BitSegment::Arc { end, .. } => end,
        }
    }

    /// The point at `t` from 0 (start) to 1 (end).
    pub fn at(&self, t: f64) -> [f64; 2] {
        match *self {
            BitSegment::Line { start, end } => [
                start[0] + t * (end[0] - start[0]),
                start[1] + t * (end[1] - start[1]),
            ],
            BitSegment::Arc { .. } => {
                let (center, radius, a0, sweep) = self.arc_angles();
                let a = a0 + t * sweep;
                [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
            }
        }
    }

    /// An arc's centre, radius, start angle and signed sweep (radians,
    /// counter-clockwise positive); a line's are zero.
    pub fn arc_angles(&self) -> ([f64; 2], f64, f64, f64) {
        match *self {
            BitSegment::Line { .. } => ([0.0; 2], 0.0, 0.0, 0.0),
            BitSegment::Arc {
                start,
                end,
                center,
                ccw,
            } => {
                let angle = |p: [f64; 2]| (p[1] - center[1]).atan2(p[0] - center[0]);
                let radius = (start[0] - center[0]).hypot(start[1] - center[1]);
                let a0 = angle(start);
                let mut sweep = angle(end) - a0;
                let tau = std::f64::consts::TAU;
                if ccw {
                    while sweep <= 0.0 {
                        sweep += tau;
                    }
                } else {
                    while sweep >= 0.0 {
                        sweep -= tau;
                    }
                }
                (center, radius, a0, sweep)
            }
        }
    }

    /// The piece from its start to `t` (0 to 1).
    fn up_to(&self, t: f64) -> BitSegment {
        match *self {
            BitSegment::Line { start, .. } => BitSegment::Line {
                start,
                end: self.at(t),
            },
            BitSegment::Arc {
                start, center, ccw, ..
            } => BitSegment::Arc {
                start,
                end: self.at(t),
                center,
                ccw,
            },
        }
    }

    /// Moved by `dr` along r.
    pub fn shifted(&self, dr: f64) -> BitSegment {
        let m = |p: [f64; 2]| [p[0] + dr, p[1]];
        match *self {
            BitSegment::Line { start, end } => BitSegment::Line {
                start: m(start),
                end: m(end),
            },
            BitSegment::Arc {
                start,
                end,
                center,
                ccw,
            } => BitSegment::Arc {
                start: m(start),
                end: m(end),
                center: m(center),
                ccw,
            },
        }
    }

    /// Mirrored about the axis (r to -r) and run the other way.
    pub fn mirrored_back(&self) -> BitSegment {
        let m = |p: [f64; 2]| [-p[0], p[1]];
        match *self {
            BitSegment::Line { start, end } => BitSegment::Line {
                start: m(end),
                end: m(start),
            },
            // Mirroring turns the sense, running back turns it again.
            BitSegment::Arc {
                start,
                end,
                center,
                ccw,
            } => BitSegment::Arc {
                start: m(end),
                end: m(start),
                center: m(center),
                ccw,
            },
        }
    }
}

/// How close two points of a profile may be and still be one, mm.
const SAME: f64 = 1e-9;

/// How many radii [`RouterBit::heights_below`] gives.
pub const BELOW_SAMPLES: usize = 32;

/// The lowest height at which the cutting edge (from the bottom up) is
/// `r` or more from the axis; the top of the edge when it never is.
fn first_reach(edge: &[BitSegment], r: f64) -> f64 {
    for segment in edge {
        let (start, end) = (segment.start(), segment.end());
        if start[0] >= r - SAME {
            return start[1];
        }
        let reaches = match segment {
            BitSegment::Line { .. } => end[0] >= r - SAME,
            BitSegment::Arc { .. } => {
                (0..=32).any(|k| segment.at(f64::from(k) / 32.0)[0] >= r - SAME)
            }
        };
        if !reaches {
            continue;
        }
        // The first point along the piece that far out: a line's exactly,
        // an arc's by halving from the first sample past it.
        return match segment {
            BitSegment::Line { .. } => {
                let t = ((r - start[0]) / (end[0] - start[0])).clamp(0.0, 1.0);
                start[1] + t * (end[1] - start[1])
            }
            BitSegment::Arc { .. } => {
                let k = (1..=32)
                    .find(|&k| segment.at(f64::from(k) / 32.0)[0] >= r - SAME)
                    .unwrap_or(32);
                let (mut lo, mut hi) = (f64::from(k - 1) / 32.0, f64::from(k) / 32.0);
                for _ in 0..48 {
                    let mid = (lo + hi) / 2.0;
                    if segment.at(mid)[0] >= r {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                segment.at(hi)[1]
            }
        };
    }
    edge.last().map_or(0.0, |s| s.end()[1])
}

/// A sampled cutter's height above its tip at `r` from the axis
/// ([`RouterBit::heights_below`], the last sample at `radius`), between the
/// samples on the straight line.
pub fn height_below(below: &[f32; BELOW_SAMPLES], radius: f64, r: f64) -> f64 {
    if radius <= 0.0 {
        return 0.0;
    }
    let x = (r / radius).clamp(0.0, 1.0) * (BELOW_SAMPLES - 1) as f64;
    let i = (x.floor() as usize).min(BELOW_SAMPLES - 2);
    let t = x - i as f64;
    f64::from(below[i]) + t * f64::from(below[i + 1] - below[i])
}

/// How far from its axis a sampled cutter reaches at `h` above its tip:
/// the widest sample at or below `h`.
pub fn reach_below(below: &[f32; BELOW_SAMPLES], radius: f64, h: f64) -> f64 {
    (0..BELOW_SAMPLES)
        .rev()
        .find(|&i| f64::from(below[i]) <= h + 1e-6)
        .map_or(0.0, |i| radius * i as f64 / (BELOW_SAMPLES - 1) as f64)
}

/// `value` above zero, else `refusal`: a whole message per size, chosen by
/// the caller (mitcad#4798).
fn positive(value: f64, refusal: &str) -> Result<(), String> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(refusal.to_owned())
    }
}

const DIAMETER: &str = "The router bit's diameter must be above zero.";
const CUTTING_LENGTH: &str = "The router bit's cutting length must be above zero.";
const RADIUS: &str = "The router bit's radius must be above zero.";

impl RouterBit {
    /// The bearing's radius (zero without one).
    pub fn bearing_radius(&self) -> f64 {
        self.bearing.max(0.0) / 2.0
    }

    /// The radius at which the bottom of the cutting edge starts for
    /// chamfer and radius-sized profiles. The bearing only supplies the
    /// default when the cutter has no separate tip dimension.
    fn tip_radius(&self) -> f64 {
        self.tip_diameter.map_or_else(
            || {
                let quirk = if self.profile == RouterProfile::Bead {
                    self.quirk
                } else {
                    0.0
                };
                self.bearing_radius() + quirk
            },
            |d| d / 2.0,
        )
    }

    /// What is wrong with the bit, in words.
    pub fn check(&self) -> Result<(), String> {
        if !(self.bearing.is_finite() && self.bearing >= 0.0) {
            return Err("The router bit's bearing diameter must be zero or more.".into());
        }
        if let Some(tip) = self.tip_diameter
            && (!tip.is_finite() || tip < 0.0)
        {
            return Err("The router bit's tip diameter must be zero or more.".into());
        }
        let b = self.bearing_radius();
        match self.profile {
            RouterProfile::Straight => {
                positive(self.diameter, DIAMETER)?;
                positive(self.length, CUTTING_LENGTH)?;
            }
            RouterProfile::Dovetail => {
                positive(self.diameter, DIAMETER)?;
                positive(self.length, CUTTING_LENGTH)?;
                if !(self.angle > 0.0 && self.angle < 45.0) {
                    return Err("A dovetail bit's angle must be between 0 and 45 degrees.".into());
                }
                let top = self.diameter / 2.0 - self.length * self.angle.to_radians().tan();
                if top <= 0.0 {
                    return Err(
                        "The dovetail bit's sides meet below its cutting length: make it shorter \
                         or its angle smaller."
                            .into(),
                    );
                }
            }
            RouterProfile::Chamfer => {
                positive(self.diameter, DIAMETER)?;
                if self.tip_diameter.is_some_and(|d| d >= self.diameter) {
                    return Err(
                        "The chamfer bit's tip must be narrower than its cutting diameter.".into(),
                    );
                }
                if !(self.angle > 0.0 && self.angle < 90.0) {
                    return Err("A chamfer bit's angle must be between 0 and 90 degrees.".into());
                }
            }
            RouterProfile::Roundover | RouterProfile::Cove | RouterProfile::Ogee => {
                positive(self.radius, RADIUS)?;
            }
            RouterProfile::Bead => {
                positive(self.radius, RADIUS)?;
                if !(self.quirk.is_finite() && self.quirk >= 0.0) {
                    return Err("A beading bit's quirk must be zero or more.".into());
                }
            }
            RouterProfile::Custom => self.check_points()?,
        }
        if !(self.length.is_finite() && self.length >= 0.0) {
            return Err("The router bit's cutting length must be zero or more.".into());
        }
        // The cutting edge reaches out past the bearing everywhere.
        let inside = self
            .envelope()
            .iter()
            .flat_map(|s| [s.start(), s.end()])
            .any(|p| p[0] < b - 1e-9);
        if inside {
            return Err("The router bit's bearing is wider than its cutter.".into());
        }
        Ok(())
    }

    fn check_points(&self) -> Result<(), String> {
        let points = &self.points;
        if points.len() < 2 {
            return Err("A custom profile needs two points or more.".into());
        }
        if points.len() > MAX_POINTS {
            return Err(format!(
                "A custom profile may have at most {MAX_POINTS} points."
            ));
        }
        if points
            .iter()
            .any(|p| !(p[0].is_finite() && p[1].is_finite()) || p[0] < 0.0)
        {
            return Err(
                "A custom profile's points must be at zero or more from the bit's axis.".into(),
            );
        }
        if points[0][1].abs() > SAME {
            return Err(
                "A custom profile starts at the bottom of the cutter, at height zero.".into(),
            );
        }
        for pair in points.windows(2) {
            if pair[1][1] < pair[0][1] {
                return Err("A custom profile's points must rise from the bottom up.".into());
            }
            if (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]) <= SAME {
                return Err("A custom profile has two points in one place.".into());
            }
        }
        if points.last().is_some_and(|p| p[1] <= SAME) {
            return Err("A custom profile must rise above its bottom.".into());
        }
        Ok(())
    }

    /// How high the profile is: where it reaches its full diameter (a
    /// straight or dovetail bit's cutting length).
    pub fn profile_height(&self) -> f64 {
        let b = self.tip_radius();
        match self.profile {
            RouterProfile::Straight | RouterProfile::Dovetail => self.length,
            RouterProfile::Chamfer => {
                (self.diameter / 2.0 - b).max(0.0) / self.angle.to_radians().tan()
            }
            RouterProfile::Roundover | RouterProfile::Cove => self.radius,
            RouterProfile::Ogee => 2.0 * self.radius,
            RouterProfile::Bead => self.radius + self.quirk,
            RouterProfile::Custom => self.points.last().map_or(0.0, |p| p[1]),
        }
    }

    /// The highest the bit cuts: its cutting length, at least its
    /// profile's height.
    pub fn cutting_length(&self) -> f64 {
        self.length.max(self.profile_height())
    }

    /// How deep the bit goes by default: its profile's height.
    pub fn default_depth(&self) -> f64 {
        self.profile_height()
    }

    /// The cutting diameter: the widest the cutting edge reaches.
    pub fn cutting_diameter(&self) -> f64 {
        2.0 * self
            .envelope()
            .iter()
            .flat_map(|s| [s.start(), s.end()])
            .fold(0.0, |m: f64, p| m.max(p[0]))
    }

    /// The cutting edge from the bottom (h = 0) up to the cutting length,
    /// in order. Arcs are a quarter turn or less, and h never falls along
    /// it.
    pub fn envelope(&self) -> Vec<BitSegment> {
        let b = self.tip_radius();
        let rho = self.radius;
        let line = |start: [f64; 2], end: [f64; 2]| BitSegment::Line { start, end };
        let mut out = match self.profile {
            RouterProfile::Straight => {
                let r = self.diameter / 2.0;
                vec![line([r, 0.0], [r, self.length])]
            }
            RouterProfile::Dovetail => {
                let r = self.diameter / 2.0;
                let top = r - self.length * self.angle.to_radians().tan();
                vec![line([r, 0.0], [top, self.length])]
            }
            RouterProfile::Chamfer => {
                let r = self.diameter / 2.0;
                vec![line([b, 0.0], [r, self.profile_height()])]
            }
            RouterProfile::Roundover => vec![BitSegment::Arc {
                start: [b, 0.0],
                end: [b + rho, rho],
                center: [b + rho, 0.0],
                ccw: false,
            }],
            RouterProfile::Cove => vec![BitSegment::Arc {
                start: [b, 0.0],
                end: [b + rho, rho],
                center: [b, rho],
                ccw: true,
            }],
            RouterProfile::Ogee => vec![
                BitSegment::Arc {
                    start: [b, 0.0],
                    end: [b + rho, rho],
                    center: [b + rho, 0.0],
                    ccw: false,
                },
                BitSegment::Arc {
                    start: [b + rho, rho],
                    end: [b + 2.0 * rho, 2.0 * rho],
                    center: [b + rho, 2.0 * rho],
                    ccw: true,
                },
            ],
            RouterProfile::Bead => {
                let q = self.quirk;
                let mut pieces = vec![BitSegment::Arc {
                    start: [b, 0.0],
                    end: [b + rho, rho],
                    center: [b + rho, 0.0],
                    ccw: false,
                }];
                if q > 0.0 {
                    pieces.push(line([b + rho, rho], [b + rho, rho + q]));
                }
                pieces
            }
            RouterProfile::Custom => self
                .points
                .windows(2)
                .map(|pair| line(pair[0], pair[1]))
                .collect(),
        };
        // The full diameter on up to a cutting length above the profile.
        let height = self.profile_height();
        if self.length > height + SAME
            && let Some(last) = out.last().map(BitSegment::end)
        {
            out.push(line(last, [last[0], self.length]));
        }
        out
    }

    /// The cutting edge from the bottom up to `top`: cut there when the
    /// edge goes higher, continued straight up at its top's radius when
    /// it ends lower (the part of a cut above the work, where nothing is
    /// left to cut).
    pub fn envelope_to(&self, top: f64) -> Vec<BitSegment> {
        let mut out = Vec::new();
        for segment in self.envelope() {
            let (h0, h1) = (segment.start()[1], segment.end()[1]);
            if h1 <= top {
                out.push(segment);
                continue;
            }
            if h0 < top {
                // h rises along the piece: where it reaches top, a line's
                // exactly, an arc's by halving.
                let t = match segment {
                    BitSegment::Line { .. } => (top - h0) / (h1 - h0),
                    BitSegment::Arc { .. } => {
                        let (mut lo, mut hi) = (0.0, 1.0);
                        for _ in 0..64 {
                            let mid = (lo + hi) / 2.0;
                            if segment.at(mid)[1] < top {
                                lo = mid;
                            } else {
                                hi = mid;
                            }
                        }
                        hi
                    }
                };
                let mut piece = segment.up_to(t);
                // Exactly at the top.
                match &mut piece {
                    BitSegment::Line { end, .. } | BitSegment::Arc { end, .. } => end[1] = top,
                }
                out.push(piece);
            }
            break;
        }
        if let Some(last) = out.last().map(BitSegment::end)
            && last[1] < top - SAME
        {
            out.push(BitSegment::Line {
                start: last,
                end: [last[0], top],
            });
        }
        out
    }

    /// The widest the cutting edge reaches up to `top`.
    pub fn reach_to(&self, top: f64) -> f64 {
        let mut widest = 0.0_f64;
        for segment in self.envelope_to(top) {
            widest = widest.max(segment.start()[0]).max(segment.end()[0]);
            if let BitSegment::Arc { .. } = segment {
                for i in 1..16 {
                    widest = widest.max(segment.at(f64::from(i) / 16.0)[0]);
                }
            }
        }
        widest
    }

    /// Whether the cutting edge never comes in towards the axis going up:
    /// then the bit raised cuts within what it cuts lower down, and a cut
    /// may be made in passes; a bit that narrows going up (a dovetail)
    /// cuts in one pass at its full depth.
    pub fn widens_upwards(&self) -> bool {
        let mut widest = 0.0_f64;
        for segment in self.envelope() {
            for k in 0..=16 {
                let r = segment.at(f64::from(k) / 16.0)[0];
                if r < widest - 1e-9 {
                    return false;
                }
                widest = widest.max(r);
            }
        }
        true
    }

    /// Whether `other` cuts as this bit does: the same profile and
    /// the sizes that profile has (within a micrometre, a thousandth of a
    /// degree); the cutting length may differ, as long as each reaches the
    /// depth of the cut.
    pub fn same_cutter(&self, other: &RouterBit) -> bool {
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-3;
        let sizes = match self.profile {
            RouterProfile::Straight => same(self.diameter, other.diameter),
            RouterProfile::Dovetail | RouterProfile::Chamfer => {
                same(self.diameter, other.diameter) && same(self.angle, other.angle)
            }
            RouterProfile::Roundover | RouterProfile::Cove | RouterProfile::Ogee => {
                same(self.radius, other.radius)
            }
            RouterProfile::Bead => same(self.radius, other.radius) && same(self.quirk, other.quirk),
            RouterProfile::Custom => {
                self.points.len() == other.points.len()
                    && self
                        .points
                        .iter()
                        .zip(&other.points)
                        .all(|(a, b)| same(a[0], b[0]) && same(a[1], b[1]))
            }
        };
        self.profile == other.profile
            && sizes
            && (!(self.profile.sized_by_radius() || self.profile == RouterProfile::Chamfer)
                || same(self.tip_radius() * 2.0, other.tip_radius() * 2.0))
    }

    /// Whether the tool can follow the modelled centre line: an equal
    /// cutting profile and no bearing protruding beyond the modelled guide.
    pub fn can_machine_with(&self, tool: &RouterBit) -> bool {
        self.same_cutter(tool) && tool.bearing <= self.bearing + 1e-3
    }

    /// The cutter seen from below (mitcad#2604, step 7): at each of
    /// [`BELOW_SAMPLES`] radii evenly from the axis (the first) out to the
    /// cutting radius (the last), how high above the cutter's lowest point
    /// its cutting edge first reaches that far out; zero inside where the
    /// edge starts. What a height map of the stock sees of the bit sweeping
    /// over it (`ToolShape::Router`): an undercut (a dovetail's, a cove's)
    /// is under the cutter and not seen from above.
    pub fn heights_below(&self) -> [f32; BELOW_SAMPLES] {
        let edge = self.envelope();
        let reach = self.cutting_diameter() / 2.0;
        let mut out = [0.0; BELOW_SAMPLES];
        for (i, h) in out.iter_mut().enumerate() {
            let r = reach * i as f64 / (BELOW_SAMPLES - 1) as f64;
            *h = first_reach(&edge, r) as f32;
        }
        out
    }

    /// The default name of a tool with this bit: `6 mm roundover bit`,
    /// `12 mm straight router bit`.
    pub fn default_name(&self) -> String {
        let size = if self.profile.sized_by_radius() {
            self.radius
        } else {
            self.cutting_diameter()
        };
        format!("{} mm {}", crate::tool::fmt_mm(size), self.profile.words())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn cnc_bits_match_the_modelled_cutting_edge_without_a_guide_bearing() {
        for profile in [
            RouterProfile::Chamfer,
            RouterProfile::Roundover,
            RouterProfile::Cove,
            RouterProfile::Ogee,
            RouterProfile::Bead,
        ] {
            let model = RouterBit {
                profile,
                diameter: 30.0,
                radius: 5.0,
                angle: 45.0,
                quirk: 1.0,
                bearing: 10.0,
                ..RouterBit::default()
            };
            let cnc = RouterBit {
                tip_diameter: Some(model.envelope()[0].start()[0] * 2.0),
                bearing: 0.0,
                ..model.clone()
            };
            cnc.check().unwrap();
            assert!(model.can_machine_with(&cnc), "{profile:?}");
            assert_eq!(cnc.envelope(), model.envelope());
            assert_eq!(cnc.heights_below(), model.heights_below());
            assert!(!cnc.can_machine_with(&model));
        }
    }

    #[test]
    fn a_roundover_is_a_quarter_circle_out_from_the_bearing() {
        let bit = RouterBit {
            profile: RouterProfile::Roundover,
            radius: 6.0,
            bearing: 12.7,
            ..RouterBit::default()
        };
        bit.check().unwrap();
        assert!(close(bit.profile_height(), 6.0));
        assert!(close(bit.cutting_diameter(), 12.7 + 12.0));
        let pieces = bit.envelope();
        assert_eq!(pieces.len(), 1);
        // Halfway round the arc it is at 45 degrees from its centre.
        let mid = pieces[0].at(0.5);
        let s = std::f64::consts::FRAC_1_SQRT_2 * 6.0;
        assert!(close(mid[0], 6.35 + 6.0 - s) && close(mid[1], s), "{mid:?}");
        assert_eq!(bit.default_name(), "6 mm roundover bit");
    }

    #[test]
    fn an_ogee_is_two_arcs_rising_twice_its_radius() {
        let bit = RouterBit {
            profile: RouterProfile::Ogee,
            radius: 4.0,
            bearing: 10.0,
            ..RouterBit::default()
        };
        bit.check().unwrap();
        let pieces = bit.envelope();
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0].end(), pieces[1].start());
        assert_eq!(pieces[1].end(), [13.0, 8.0]);
        assert!(close(bit.cutting_diameter(), 26.0));
        // h rises all along it.
        let mut h = 0.0;
        for piece in &pieces {
            for i in 0..=8 {
                let p = piece.at(f64::from(i) / 8.0);
                assert!(p[1] >= h - 1e-12);
                h = p[1];
            }
        }
    }

    #[test]
    fn the_envelope_is_cut_at_a_height_and_continued_above_its_top() {
        let bit = RouterBit {
            profile: RouterProfile::Chamfer,
            diameter: 30.0,
            angle: 45.0,
            bearing: 10.0,
            ..RouterBit::default()
        };
        bit.check().unwrap();
        assert!(close(bit.profile_height(), 10.0));
        let low = bit.envelope_to(4.0);
        assert_eq!(low.len(), 1);
        assert!(close(low[0].end()[0], 9.0) && close(low[0].end()[1], 4.0));
        assert!(close(bit.reach_to(4.0), 9.0));
        let high = bit.envelope_to(12.0);
        assert_eq!(high.len(), 2);
        assert_eq!(high[1].end(), [15.0, 12.0]);
        // A roundover cut halfway up its arc.
        let round = RouterBit {
            profile: RouterProfile::Roundover,
            radius: 6.0,
            ..RouterBit::default()
        };
        let cut = round.envelope_to(3.0);
        let end = cut[0].end();
        assert!(close(end[1], 3.0), "{end:?}");
        assert!(
            (end[0] - (6.0 - (36.0_f64 - 9.0).sqrt())).abs() < 1e-9,
            "{end:?}"
        );
    }

    #[test]
    fn a_dovetail_narrows_upwards() {
        let bit = RouterBit {
            profile: RouterProfile::Dovetail,
            diameter: 14.0,
            angle: 14.0,
            length: 12.0,
            ..RouterBit::default()
        };
        bit.check().unwrap();
        let piece = bit.envelope()[0];
        assert_eq!(piece.start(), [7.0, 0.0]);
        assert!(close(piece.end()[0], 7.0 - 12.0 * 14f64.to_radians().tan()));
        assert!(close(bit.cutting_diameter(), 14.0));
        let mut steep = bit.clone();
        steep.length = 40.0;
        assert!(steep.check().unwrap_err().contains("sides meet"));
    }

    #[test]
    fn refusals_say_what_is_wrong() {
        let wide_bearing = RouterBit {
            profile: RouterProfile::Straight,
            diameter: 10.0,
            length: 20.0,
            bearing: 12.0,
            ..RouterBit::default()
        };
        assert_eq!(
            wide_bearing.check().unwrap_err(),
            "The router bit's bearing is wider than its cutter."
        );
        let no_radius = RouterBit {
            profile: RouterProfile::Cove,
            ..RouterBit::default()
        };
        assert_eq!(
            no_radius.check().unwrap_err(),
            "The router bit's radius must be above zero."
        );
        let falling = RouterBit {
            profile: RouterProfile::Custom,
            points: vec![[3.0, 0.0], [5.0, 4.0], [6.0, 2.0]],
            ..RouterBit::default()
        };
        assert!(falling.check().unwrap_err().contains("rise"));
        let custom = RouterBit {
            profile: RouterProfile::Custom,
            points: vec![[3.0, 0.0], [5.0, 4.0], [5.0, 8.0]],
            ..RouterBit::default()
        };
        custom.check().unwrap();
        assert!(close(custom.profile_height(), 8.0));
        assert!(close(custom.cutting_diameter(), 10.0));
    }

    #[test]
    fn the_bit_round_trips_as_json() {
        let bit = RouterBit {
            profile: RouterProfile::Bead,
            radius: 5.0,
            quirk: 1.5,
            bearing: 12.7,
            ..RouterBit::default()
        };
        let json = serde_json::to_string(&bit).unwrap();
        assert_eq!(
            json,
            r#"{"profile":"bead","radius":5.0,"quirk":1.5,"bearing":12.7}"#
        );
        let back: RouterBit = serde_json::from_str(&json).unwrap();
        assert_eq!(back, bit);
        assert!(close(bit.profile_height(), 6.5));
        assert_eq!(bit.envelope().len(), 2);
    }

    #[test]
    fn mirrored_pieces_run_back_down_the_other_side() {
        let arc = BitSegment::Arc {
            start: [2.0, 0.0],
            end: [4.0, 2.0],
            center: [4.0, 0.0],
            ccw: false,
        };
        let back = arc.mirrored_back();
        assert_eq!(back.start(), [-4.0, 2.0]);
        assert_eq!(back.end(), [-2.0, 0.0]);
        // The middle stays on the mirrored arc.
        let a = arc.at(0.5);
        let b = back.at(0.5);
        assert!(close(a[0], -b[0]) && close(a[1], b[1]), "{a:?} {b:?}");
        let shifted = arc.shifted(-2.0);
        assert_eq!(shifted.start(), [0.0, 0.0]);
    }

    #[test]
    fn the_cutter_seen_from_below_follows_its_edge() {
        // A 6 mm roundover on a 12.7 mm bearing: flat out to the bearing,
        // then up the quarter circle to 6 at the cutting radius.
        let roundover = RouterBit {
            profile: RouterProfile::Roundover,
            radius: 6.0,
            bearing: 12.7,
            ..RouterBit::default()
        };
        let below = roundover.heights_below();
        let reach = roundover.cutting_diameter() / 2.0;
        assert_eq!(below[0], 0.0);
        assert!(
            (f64::from(below[BELOW_SAMPLES - 1]) - 6.0).abs() < 1e-5,
            "{below:?}"
        );
        assert!(below.windows(2).all(|w| w[1] >= w[0] - 1e-12));
        // Well inside the bearing (both samples beside 5 mm within it).
        assert!(height_below(&below, reach, 5.0).abs() < 1e-12);
        // Halfway out the round (3 past the bearing) the edge is at
        // sqrt(36 - (6 - 3)^2) above the tip, on the quarter circle about
        // (6.35 + 6, 0); between the samples within 0.05.
        let h = height_below(&below, reach, 6.35 + 3.0);
        assert!((h - 27f64.sqrt()).abs() < 0.05, "{h}");
        assert!(close(reach_below(&below, reach, 6.0), reach));
        assert!(reach_below(&below, reach, 0.0) <= 6.35 + 1e-9);
        // A dovetail is widest at its bottom: flat all the way out.
        let dovetail = RouterBit {
            profile: RouterProfile::Dovetail,
            diameter: 14.0,
            angle: 14.0,
            length: 12.0,
            ..RouterBit::default()
        };
        assert!(dovetail.heights_below().iter().all(|h| *h == 0.0));
        // A chamfer bit without a bearing: a cone from its tip.
        let chamfer = RouterBit {
            profile: RouterProfile::Chamfer,
            diameter: 20.0,
            angle: 45.0,
            ..RouterBit::default()
        };
        let below = chamfer.heights_below();
        assert!((height_below(&below, 10.0, 4.0) - 4.0).abs() < 1e-5);
    }

    #[test]
    fn passes_need_a_bit_that_widens_going_up_and_the_same_cutter() {
        let roundover = RouterBit {
            profile: RouterProfile::Roundover,
            radius: 6.0,
            bearing: 12.7,
            ..RouterBit::default()
        };
        assert!(roundover.widens_upwards());
        let dovetail = RouterBit {
            profile: RouterProfile::Dovetail,
            diameter: 14.0,
            angle: 14.0,
            length: 12.0,
            ..RouterBit::default()
        };
        assert!(!dovetail.widens_upwards());
        // A longer dovetail bit of the same sizes cuts the same; another
        // angle does not.
        let longer = RouterBit {
            length: 20.0,
            ..dovetail.clone()
        };
        assert!(dovetail.same_cutter(&longer));
        let steeper = RouterBit {
            angle: 10.0,
            ..dovetail.clone()
        };
        assert!(!dovetail.same_cutter(&steeper));
        // Sizes a profile does not have do not count; the bearing does.
        let with_diameter = RouterBit {
            diameter: 30.0,
            ..roundover.clone()
        };
        assert!(roundover.same_cutter(&with_diameter));
        let other_bearing = RouterBit {
            bearing: 9.5,
            ..roundover.clone()
        };
        assert!(!roundover.same_cutter(&other_bearing));
    }
}
