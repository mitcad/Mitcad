// SPDX-License-Identifier: MIT
//! The numbers of an impeller read off its bodies (mitcad#6075).
//!
//! Circles around the axis tell the blades from the hub and the shroud
//! ([`crate::ring_cut`]): a circle through the channels crosses as many
//! arcs as there are blades, one in the hub's or the shroud's plate is all
//! in the material. From that come, by radius, the channels' two walls;
//! the radius where the blades end; the radii where they begin, over the
//! channel's height (an inlet edge may slant); and along the channel's
//! middle the blades' angle and thickness.
//!
//! Lengths are in the points' own unit.

use std::f64::consts::{PI, TAU};

use mitcad_vec3::Vec3;

use crate::control::Control;
use crate::error::PumpError;
use crate::impeller::{BladeEdge, Impeller};
use crate::ring_cut::{Body, Ring, RingCut, SpinFrame, frame_angle};

/// The steepest outlet the calculation takes as radial, from the plane of
/// rotation.
const STEEPEST_OUTLET: f64 = PI / 6.0;

/// Where a blade begins or ends, and the directions the liquid's speed is
/// given in there: along the channel and around the axis with the
/// rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BladeEnd {
    pub at: Vec3,
    pub along: Vec3,
    pub around: Vec3,
}

/// An impeller read off its bodies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImpellerReading {
    pub impeller: Impeller,
    /// Whether a shroud covers the blades.
    pub closed: bool,
    /// The direction out of the suction opening, against the entering
    /// liquid.
    pub suction: Vec3,
    /// Whether it turns clockwise seen from the suction side; none when the
    /// blades stand so straight that they tell no direction.
    pub clockwise: Option<bool>,
    /// The shroud's outer diameter at the suction opening, where the wear
    /// ring runs; none without a shroud.
    pub ring_diameter: Option<f64>,
    /// The least and the largest diameter of the blades' inlet edge.
    pub inlet_edge: [f64; 2],
    /// One blade's ends at the channel's middle.
    pub inlet_end: BladeEnd,
    pub outlet_end: BladeEnd,
    /// The axis (unit) about which the blades' angles are given, by the
    /// right-hand rule.
    pub spin: Vec3,
    /// The diameter at which every second blade begins; none when all begin
    /// together.
    pub splitters: Option<f64>,
}

impl ImpellerReading {
    /// The impeller turning about `axis`: against [`Self::spin`] its blades
    /// lean the other way. Splitters count among the blades by the share of
    /// the others' span that they have.
    pub fn turning(&self, axis: Vec3) -> Impeller {
        let mut impeller = self.impeller;
        if mitcad_vec3::dot(axis, self.spin) < 0.0 {
            impeller.inlet.angle = PI - impeller.inlet.angle;
            impeller.outlet.angle = PI - impeller.outlet.angle;
        }
        if let Some(from) = self.splitters {
            let whole = f64::from(impeller.blades / 2);
            let (inlet, outlet) = (impeller.inlet.diameter, impeller.outlet.diameter);
            let share = ((outlet - from) / (outlet - inlet)).clamp(0.0, 1.0);
            impeller.blades = (whole * (1.0 + share)).round() as u32;
        }
        impeller
    }

    /// The axis about which it turns when its blades lean back at the
    /// outlet; none when they stand too straight there to tell.
    pub fn leaning_back(&self) -> Option<Vec3> {
        let lean = 0.5 * PI - self.impeller.outlet.angle;
        (lean.abs() > 5f64.to_radians()).then(|| mitcad_vec3::scale(self.spin, lean.signum()))
    }
}

fn refuse<T>(text: &str) -> Result<T, PumpError> {
    Err(PumpError::Value(text.to_owned()))
}

/// The straight line through points by least squares: its slope and its
/// value at 0.
fn line(points: &[(f64, f64)]) -> (f64, f64) {
    let n = points.len().max(1) as f64;
    let x = points.iter().map(|p| p.0).sum::<f64>() / n;
    let y = points.iter().map(|p| p.1).sum::<f64>() / n;
    let square: f64 = points.iter().map(|p| (p.0 - x).powi(2)).sum();
    let product: f64 = points.iter().map(|p| (p.0 - x) * (p.1 - y)).sum();
    let slope = if square > 0.0 { product / square } else { 0.0 };
    (slope, y - slope * x)
}

/// The slope at `at` of the cubic through points by least squares. (The
/// slope of a parabola, taken at its end, is 3° off on a blade that goes
/// from 24° to 90°.)
fn cubic_slope(points: &[(f64, f64)], at: f64) -> f64 {
    const TERMS: usize = 4;
    if points.len() <= TERMS {
        return line(points).0;
    }
    let middle = points.iter().map(|p| p.0).sum::<f64>() / points.len() as f64;
    let half = points
        .iter()
        .map(|p| (p.0 - middle).abs())
        .fold(0.0, f64::max);
    if half == 0.0 {
        return 0.0;
    }
    // With x from −1 to 1 about its mean the sums stay well-sized. The
    // equations of the terms' shares, each with its right side last.
    let mut rows = [[0.0; TERMS + 1]; TERMS];
    for (px, y) in points {
        let x = (px - middle) / half;
        let terms = [1.0, x, x * x, x * x * x];
        for (row, term) in rows.iter_mut().zip(terms) {
            for (sum, other) in row.iter_mut().zip(terms) {
                *sum += term * other;
            }
            row[TERMS] += term * y;
        }
    }
    // Symmetric and positive: eliminated in order.
    let size = rows[0][0];
    for k in 0..TERMS {
        let pivot = rows[k];
        if pivot[k] < 1e-10 * size {
            return line(points).0;
        }
        for row in rows.iter_mut().skip(k + 1) {
            let by = row[k] / pivot[k];
            for (value, above) in row.iter_mut().zip(pivot).skip(k) {
                *value -= by * above;
            }
        }
    }
    let mut shares = [0.0; TERMS];
    for k in (0..TERMS).rev() {
        let known: f64 = (k + 1..TERMS).map(|j| rows[k][j] * shares[j]).sum();
        shares[k] = (rows[k][TERMS] - known) / rows[k][k];
    }
    let x = (at - middle) / half;
    (shares[1] + x * (2.0 * shares[2] + x * 3.0 * shares[3])) / half
}

/// A wall's height over the radius: between its points as they are, inside
/// the innermost by the line of the last ones, outside the outermost as
/// that one.
struct Wall {
    /// Radius and height, the outermost first.
    points: Vec<(f64, f64)>,
    inward: (f64, f64),
}

impl Wall {
    fn new(points: Vec<(f64, f64)>) -> Self {
        let last = (points.len() / 3).max(4).min(points.len());
        let inward = line(&points[points.len() - last..]);
        Self { points, inward }
    }

    fn at(&self, radius: f64) -> f64 {
        let (Some(outer), Some(inner)) = (self.points.first(), self.points.last()) else {
            return 0.0;
        };
        if radius >= outer.0 {
            return outer.1;
        }
        if radius < inner.0 {
            return self.inward.0 * radius + self.inward.1;
        }
        let i = self
            .points
            .partition_point(|p| p.0 > radius)
            .clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let share = if a.0 > b.0 {
            (a.0 - radius) / (a.0 - b.0)
        } else {
            0.0
        };
        a.1 + share * (b.1 - a.1)
    }

    fn innermost(&self) -> f64 {
        self.points.last().map_or(0.0, |p| p.0)
    }
}

/// The heights at one radius where the circles cross blades, and what lies
/// just past each end.
struct Teeth {
    low: f64,
    high: f64,
    below: Ring,
    above: Ring,
}

struct Reader<'a> {
    cut: RingCut,
    /// The bodies' lowest and highest point.
    low: f64,
    high: f64,
    /// How far beside a wall its own side is asked: past the
    /// triangulation's facets.
    beside: f64,
    /// Whether every second blade may begin further out.
    splitters: bool,
    control: Control<'a>,
}

impl Reader<'_> {
    /// Whether a circle that crosses `teeth` arcs lies between `blades`
    /// blades, or between those without the splitters.
    fn counts(&self, teeth: usize, blades: usize) -> bool {
        teeth == blades || (self.splitters && 2 * teeth == blades && teeth > 1)
    }

    /// The longest stretch of heights at a radius whose circles cross
    /// `blades` arcs (any number when none), looked for in `steps` steps.
    fn teeth(
        &self,
        radius: f64,
        blades: Option<usize>,
        steps: usize,
    ) -> Result<Option<Teeth>, PumpError> {
        self.control.check()?;
        let cylinder = self.cut.at(radius);
        let crosses = |height: f64| {
            let teeth = cylinder.ring(height).teeth();
            blades.map_or(teeth > 0, |b| self.counts(teeth, b))
        };
        let step = (self.high - self.low) / steps as f64;
        // Off the middle, so that no height meets a wall by design.
        let height = |i: usize| self.low + step * (i as f64 + 0.4637);
        let found: Vec<bool> = (0..steps).map(|i| crosses(height(i))).collect();
        let mut best: Option<(usize, usize)> = None;
        let mut i = 0;
        while i < steps {
            if !found[i] {
                i += 1;
                continue;
            }
            let first = i;
            while i < steps && found[i] {
                i += 1;
            }
            if best.is_none_or(|(a, b)| i - 1 - first > b - a) {
                best = Some((first, i - 1));
            }
        }
        let Some((first, last)) = best else {
            return Ok(None);
        };
        let edge = |mut inside: f64, mut outside: f64| {
            for _ in 0..24 {
                let middle = 0.5 * (inside + outside);
                if crosses(middle) {
                    inside = middle;
                } else {
                    outside = middle;
                }
            }
            inside
        };
        let low = edge(height(first), height(first) - step);
        let high = edge(height(last), height(last) + step);
        Ok(Some(Teeth {
            low,
            high,
            below: cylinder.ring(low - self.beside),
            above: cylinder.ring(high + self.beside),
        }))
    }
}

/// The radius between `inside`, where `holds`, and `outside`, where it does
/// not.
fn halve(mut inside: f64, mut outside: f64, holds: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..24 {
        let middle = 0.5 * (inside + outside);
        if holds(middle) {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    inside
}

/// What the blades show at one radius of the channel's middle.
#[derive(Clone, Copy)]
struct Station {
    radius: f64,
    height: f64,
    /// The first blade's middle, followed from radius to radius, and the
    /// blades' width, rad.
    angle: f64,
    width: f64,
}

/// The blades' angle from the circumference where they turn by `turn` over
/// the natural logarithm of the radius, along a channel that rises by
/// `rise` over the radius: tan β = dm / (r dθ).
fn blade_angle(turn: f64, rise: f64) -> f64 {
    1.0f64.hypot(rise).atan2(turn.abs())
}

/// Reads an impeller off its bodies about an axis. Refuses in words what is
/// no radial impeller with blades that are alike.
pub fn read_impeller(
    bodies: &[Body],
    frame: &SpinFrame,
    control: &Control,
) -> Result<ImpellerReading, PumpError> {
    read(bodies, frame, control, false)
}

/// Reads a fan's radial wheel: as [`read_impeller`], and every second blade
/// may begin further out than the others.
pub fn read_wheel(
    bodies: &[Body],
    frame: &SpinFrame,
    control: &Control,
) -> Result<ImpellerReading, PumpError> {
    read(bodies, frame, control, true)
}

fn read(
    bodies: &[Body],
    frame: &SpinFrame,
    control: &Control,
    splitters: bool,
) -> Result<ImpellerReading, PumpError> {
    let cut = RingCut::new(bodies, frame);
    let [low, high] = cut.heights();
    let largest = cut.radius();
    if !(largest.is_finite() && largest > 0.0 && high > low) {
        return refuse("the bodies have no volume");
    }
    let reader = Reader {
        cut,
        low,
        high,
        beside: 1e-3 * largest,
        splitters,
        control: *control,
    };
    let cut = &reader.cut;

    // The outermost radius with blades between the walls.
    const OUTERMOST: f64 = 0.9973;
    const SEARCH_STEP: f64 = 0.012;
    let mut outer = None;
    for i in 0..58 {
        let radius = largest * (OUTERMOST - SEARCH_STEP * f64::from(i));
        if let Some(teeth) = reader.teeth(radius, None, 60)?
            && teeth.high - teeth.low > 0.004 * largest
        {
            outer = Some(radius);
            break;
        }
    }
    let no_blades = "no blades were found around the axis";
    let Some(found) = outer else {
        return refuse(no_blades);
    };
    // A little further in the blades are whole: their count.
    let Some(teeth) = reader.teeth(0.93 * found, None, 60)? else {
        return refuse(no_blades);
    };
    let middle = 0.5 * (teeth.low + teeth.high);
    let blades = cut.ring(0.93 * found, middle).teeth();
    let shows = |radius: f64, height: f64| reader.counts(cut.ring(radius, height).teeth(), blades);
    let Some(teeth) = reader.teeth(found, Some(blades), 60)? else {
        return refuse(
            "the blades are not alike: their number changes between the inlet and the outlet",
        );
    };
    let middle = 0.5 * (teeth.low + teeth.high);
    let outside = (found + 1.05 * SEARCH_STEP * largest).min(1.0001 * largest);
    let outlet = halve(found, outside, |r| shows(r, middle));

    // The channel's walls by radius, from the outlet inward to where the
    // blades end.
    const RADII: usize = 64;
    let radius_at = |i: usize| outlet * (0.995 - 0.945 * i as f64 / (RADII - 1) as f64);
    let mut rows: Vec<(f64, Teeth)> = Vec::new();
    for i in 0..RADII {
        control.report(0.6 * i as f64 / RADII as f64);
        match reader.teeth(radius_at(i), Some(blades), 40)? {
            Some(teeth) => rows.push((radius_at(i), teeth)),
            None => break,
        }
    }
    const OUTER_ROWS: usize = 8;
    if rows.len() < OUTER_ROWS {
        return refuse("the blades are too short to be read");
    }
    let outer_walls = |of: fn(&Teeth) -> &Ring| {
        rows.iter()
            .take(OUTER_ROWS + 2)
            .filter(|(_, teeth)| *of(teeth) == Ring::Full)
            .count()
            >= OUTER_ROWS
    };
    let (below, above) = (outer_walls(|t| &t.below), outer_walls(|t| &t.above));
    if !below && !above {
        return refuse(
            "the blades stand on no plate: the calculation holds for an impeller with a hub plate behind its blades",
        );
    }
    let closed = below && above;
    // The suction side: without a shroud the open one; with one the side
    // that the channel opens to near the axis.
    let up = if !closed {
        below
    } else if let Some((_, teeth)) = rows
        .iter()
        .find(|(_, t)| (t.below == Ring::Full) != (t.above == Ring::Full))
    {
        teeth.below == Ring::Full
    } else {
        // The blades begin outside the opening, where both walls still
        // stand: on the way inward the shroud ends first, at the opening.
        let (last, teeth) = &rows[rows.len() - 1];
        let mut radius = 0.95 * last;
        loop {
            control.check()?;
            let cylinder = cut.at(radius);
            let walled = |from: f64, to: f64| {
                const HEIGHTS: usize = 120;
                (0..HEIGHTS).any(|i| {
                    let height = from + (to - from) * i as f64 / HEIGHTS as f64;
                    cylinder.ring(height) == Ring::Full
                })
            };
            let below = walled(teeth.low - reader.beside, low);
            let above = walled(teeth.high + reader.beside, high);
            if below != above {
                break below;
            }
            radius *= 0.97;
            if radius < 0.02 * outlet {
                return refuse(
                    "the suction opening was not found: both sides of the blades are alike near the axis",
                );
            }
        }
    };
    let hub_side = |t: &Teeth| {
        if up {
            (t.low, t.below == Ring::Full)
        } else {
            (t.high, t.above == Ring::Full)
        }
    };
    let top_side = |t: &Teeth| {
        if up {
            (t.high, t.above == Ring::Full)
        } else {
            (t.low, t.below == Ring::Full)
        }
    };
    let innermost = rows[rows.len() - 1].0;
    let hub = Wall::new(
        rows.iter()
            .filter(|(_, t)| hub_side(t).1)
            .map(|(r, t)| (*r, hub_side(t).0))
            .collect(),
    );
    // Without a shroud a slanted inlet edge cannot be told from the blades'
    // tops; the outer half's tops are continued inward.
    let top = Wall::new(
        rows.iter()
            .filter(|(r, t)| {
                if closed {
                    top_side(t).1
                } else {
                    *r > 0.5 * (outlet + innermost)
                }
            })
            .map(|(r, t)| (*r, top_side(t).0))
            .collect(),
    );
    let height = |radius: f64, share: f64| {
        let base = hub.at(radius);
        base + share * (top.at(radius) - base)
    };
    let width = |radius: f64| (top.at(radius) - hub.at(radius)).abs();

    // Where the blades begin, by the share of the channel's height.
    let tooth = |radius: f64, share: f64| {
        shows(radius, height(radius, share)) || shows(radius, height(radius, share + 0.013))
    };
    let begin = |share: f64| -> Result<f64, PumpError> {
        control.check()?;
        let mut inside = 0.98 * outlet;
        loop {
            let next = inside - outlet / 60.0;
            if next <= 0.03 * outlet {
                return Ok(inside);
            }
            if !tooth(next, share) {
                return Ok(halve(inside, next, |r| tooth(r, share)));
            }
            inside = next;
        }
    };
    let mut edge = [0.0; 5];
    for (radius, share) in edge.iter_mut().zip([0.1, 0.3, 0.5, 0.7, 0.9]) {
        *radius = begin(share)?;
    }
    let inlet = edge.iter().sum::<f64>() / edge.len() as f64;
    let tip = begin(0.95)?;
    let from = edge[2];
    control.report(0.8);

    // The blades along the channel's middle.
    const STATIONS: usize = 81;
    let unlike = "the blades are not alike or not evenly spaced around the axis";
    let pitch = TAU / blades as f64;
    let mut stations: Vec<Station> = Vec::with_capacity(STATIONS);
    // The last radius without the splitters and the first with them.
    let (mut without, mut with) = (None, None);
    for i in 0..STATIONS {
        control.check()?;
        let share = 0.004 + 0.992 * i as f64 / (STATIONS - 1) as f64;
        let radius = from + (outlet - from) * share;
        let at = height(radius, 0.5);
        let Ring::Arcs(arcs) = cut.ring(radius, at) else {
            continue;
        };
        if !reader.counts(arcs.len(), blades) {
            continue;
        }
        if arcs.len() == blades {
            with = with.or(Some(radius));
        } else {
            without = Some(radius);
        }
        let apart = TAU / arcs.len() as f64;
        // Each blade's middle less its share of the turn: the same for all
        // when they are evenly spaced.
        let turned: Vec<f64> = arcs
            .iter()
            .enumerate()
            .map(|(k, arc)| 0.5 * (arc[0] + arc[1]) - apart * k as f64)
            .collect();
        let widths: Vec<f64> = arcs.iter().map(|arc| arc[1] - arc[0]).collect();
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let spread = |v: &[f64]| {
            v.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - v.iter().copied().fold(f64::INFINITY, f64::min)
        };
        let differ = |turned: &[f64], widths: &[f64]| {
            spread(turned) > 0.05 * pitch || spread(widths) > 0.1 * mean(widths) + 2e-3
        };
        if differ(&turned, &widths) {
            // Where the splitters begin, their rounded edge is narrower than
            // the blades beside it: every second one is alike there. (Blades of
            // two kinds all the way are refused below: no station is left.)
            let every_second = |v: &[f64], from: usize| -> Vec<f64> {
                v.iter().skip(from).step_by(2).copied().collect()
            };
            if splitters
                && arcs.len() == blades
                && blades.is_multiple_of(2)
                && [0, 1]
                    .iter()
                    .all(|&k| !differ(&every_second(&turned, k), &every_second(&widths, k)))
            {
                continue;
            }
            return refuse(unlike);
        }
        let mut angle = mean(&turned);
        if let Some(before) = stations.last() {
            // The same blade as at the radius before.
            angle =
                before.angle + (angle - before.angle + pitch / 2.0).rem_euclid(pitch) - pitch / 2.0;
        }
        stations.push(Station {
            radius,
            height: at,
            angle,
            width: mean(&widths),
        });
    }
    if stations.len() < STATIONS / 2 {
        return refuse(unlike);
    }
    control.report(0.9);

    // Over the logarithm of the radius a blade of constant angle is a
    // straight line.
    let turning = |of: &[Station]| -> Vec<(f64, f64)> {
        of.iter().map(|s| (s.radius.ln(), s.angle)).collect()
    };
    let half = stations.len() / 2;
    let near = &stations[half - 8..=half + 8];
    let thickness_there = stations[half].width
        * stations[half].radius
        * blade_angle(line(&turning(near)).0, 0.0).sin();
    // The rounded or cut ends of the blades are left out of the fits.
    let span = outlet - from;
    let end = (1.3 * thickness_there / span).max(0.03);
    if end > 0.3 {
        return refuse("the blades are too short for their thickness to be read");
    }
    let between = |a: f64, b: f64| -> Vec<Station> {
        stations
            .iter()
            .filter(|s| (a..=b).contains(&((s.radius - from) / span)))
            .copied()
            .collect()
    };
    // The blades' turn, the channel's rise and the blades' thickness at an
    // end from the stations beside it, by this share of the span.
    const BESIDE: f64 = 0.4;
    let at_end = |angle_from: Vec<Station>, thickness_from: Vec<Station>, radius: f64| {
        let turn = cubic_slope(&turning(&angle_from), radius.ln());
        let heights: Vec<(f64, f64)> = angle_from.iter().map(|s| (s.radius, s.height)).collect();
        let rise = line(&heights).0;
        let points = turning(&angle_from);
        let thickness = thickness_from
            .iter()
            .map(|s| {
                let there = blade_angle(cubic_slope(&points, s.radius.ln()), rise);
                s.width * s.radius * there.sin()
            })
            .sum::<f64>()
            / thickness_from.len().max(1) as f64;
        (turn, rise, thickness)
    };
    let (turn_in, rise_in, thick_in) =
        at_end(between(end, end + BESIDE), between(end, end + 0.1), from);
    let (turn_out, rise_out, thick_out) = at_end(
        between(1.0 - end - BESIDE, 1.0 - end),
        between(0.9 - end, 1.0 - end),
        outlet,
    );
    if rise_out.atan().abs() > STEEPEST_OUTLET {
        return Err(PumpError::Value(format!(
            "the channels leave the impeller {:.0}° out of the plane of rotation; the calculation holds for radial impellers",
            rise_out.atan().abs().to_degrees()
        )));
    }
    let angle_in = blade_angle(turn_in, rise_in);
    let mut angle_out = blade_angle(turn_out, rise_out);
    if turn_in * turn_out < 0.0 {
        // Bent the other way at the outlet: leaning forward there.
        angle_out = PI - angle_out;
    }
    let length: f64 = stations
        .windows(2)
        .map(|w| {
            let radius = 0.5 * (w[0].radius + w[1].radius);
            (w[1].radius - w[0].radius)
                .hypot(w[1].height - w[0].height)
                .hypot(radius * (w[1].angle - w[0].angle))
        })
        .sum::<f64>()
        / 0.992;
    let across = |rise: f64| 1.0 / 1.0f64.hypot(rise);
    let outlet_widths: Vec<(f64, f64)> = [0.95, 0.97, 0.99]
        .iter()
        .map(|f| (outlet * f, width(outlet * f)))
        .collect();
    let (slope, base) = line(&outlet_widths);

    // The suction opening, the hub in it and the ring around it.
    let outward = if up { 1.0 } else { -1.0 };
    let end_height = if up { high } else { low };
    let (eye, eye_height, ring) = if closed {
        // The heights on the suction side of the channel whose circles lie
        // in the shroud.
        let shroud = |radius: f64| -> Vec<f64> {
            let wall = top.at(radius.max(top.innermost()));
            (1..25)
                .map(|i| wall + (end_height - wall) * f64::from(i) / 25.0)
                .filter(|z| cut.ring(radius, *z) == Ring::Full)
                .collect()
        };
        let mut inside = top.points[top.points.len() / 2].0;
        let mut next = inside;
        while next > 0.05 * outlet && !shroud(next).is_empty() {
            control.check()?;
            inside = next;
            next *= 0.97;
        }
        let eye = halve(inside, next, |r| !shroud(r).is_empty());
        let mut there = shroud(1.002 * eye);
        if there.is_empty() {
            there = shroud(1.01 * eye);
        }
        let furthest = there
            .into_iter()
            .max_by(|a, b| (a * outward).total_cmp(&(b * outward)))
            .unwrap_or_else(|| top.at(eye));
        let mut ring = eye;
        for i in 0..240 {
            let radius = 1.001 * eye + (outlet - 1.001 * eye) * f64::from(i) / 239.0;
            if cut.ring(radius, furthest) != Ring::Full {
                break;
            }
            ring = radius;
        }
        (eye, furthest, Some(ring))
    } else {
        (tip, top.at(tip), None)
    };
    let mut hub_radius: f64 = 0.0;
    for i in 0..60 {
        let radius = 0.02 * outlet + (0.98 * eye - 0.02 * outlet) * f64::from(i) / 59.0;
        if radius > 0.0 && cut.ring(radius, eye_height) == Ring::Full {
            hub_radius = radius;
        }
    }

    // It turns so that the blades lean back from the rotation: against the
    // way they turn as the radius grows.
    let tells = angle_in < 85f64.to_radians();
    let spin = if turn_in > 0.0 { -1.0 } else { 1.0 };
    let place = |radius: f64, angle: f64, rise: f64| {
        let angle = frame_angle(angle);
        let along = mitcad_vec3::combine(
            frame.outward(angle),
            across(rise),
            frame.z,
            rise * across(rise),
        );
        BladeEnd {
            at: frame.point(radius, angle, height(radius, 0.5)),
            along,
            around: mitcad_vec3::scale(frame.around(angle), spin),
        }
    };
    let (first, last) = (stations[0], stations[stations.len() - 1]);
    control.report(1.0);
    Ok(ImpellerReading {
        impeller: Impeller {
            blades: blades as u32,
            inlet: BladeEdge {
                diameter: 2.0 * inlet,
                width: width(inlet) * across(rise_in),
                angle: angle_in,
                thickness: thick_in,
            },
            outlet: BladeEdge {
                diameter: 2.0 * outlet,
                width: (slope * outlet + base) * across(rise_out),
                angle: angle_out,
                thickness: thick_out,
            },
            eye_diameter: 2.0 * eye,
            hub_diameter: 2.0 * hub_radius,
            blade_length: Some(length),
            blade_start: Some(2.0 * edge.iter().copied().fold(0.0, f64::max)),
        },
        closed,
        suction: mitcad_vec3::scale(frame.z, outward),
        // Seen against the axis' direction growing angles run
        // counter-clockwise.
        clockwise: tells.then_some(spin * outward < 0.0),
        ring_diameter: ring.map(|r| 2.0 * r),
        inlet_edge: [
            2.0 * edge.iter().copied().fold(f64::INFINITY, f64::min),
            2.0 * edge.iter().copied().fold(0.0, f64::max),
        ],
        inlet_end: place(first.radius, first.angle, rise_in),
        outlet_end: place(last.radius, last.angle, rise_out),
        spin: mitcad_vec3::scale(frame.z, spin),
        splitters: without.zip(with).map(|(a, b)| a + b),
    })
}
