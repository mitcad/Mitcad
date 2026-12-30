// SPDX-License-Identifier: MIT
//! Openings that make a rib lighter (`docs/wings.md`, "Lightening
//! openings"): what is free in a rib between its outline, the openings for
//! the spars and the joiners, and the places that are to stay whole, and an
//! opening in each free bay.
//!
//! Every limit holds for what is made: `edge` is the least distance to the
//! rib's outline and `web` that to any other opening. An opening that does
//! not fit is left out and told, never made with less.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mitcad_model_base::profile::SegmentGeometry;
use mitcad_model_base::segments::NamedSegment;
use mitcad_vec3::vec2::{self, Vec2};

use crate::checks::{Finding, FindingKind};
use crate::envelope::RibOutline;
use crate::fit::{fit, line, segment};
use crate::planar::Outline;
use crate::refusal::Refusal;
use crate::spec::RibKey;

/// What a limit is kept with on top, mm: the outline is looked at as a
/// polyline a few thousandths from its curves.
const MORE: f64 = 0.01;

/// How near an opening's curved side is to the line it follows, mm: less
/// than [`MORE`].
const FOLLOWS: f64 = 0.005;

/// A side shorter than this is left out, mm.
const NO_SIDE: f64 = 1e-4;

/// The most openings of one definition in a rib.
const MOST: usize = 50;

/// What the openings look like.
#[derive(Debug, Clone, PartialEq)]
pub enum HoleShape {
    Round,
    /// Its axis along the chord.
    Ellipse,
    RoundedRectangle {
        corner_radius: f64,
    },
    /// Between two upright sides, along the rib's outline.
    Outline {
        corner_radius: f64,
    },
    /// The caller's closed outline, its segments one after the other.
    Sketch(Vec<NamedSegment>),
}

/// The box round a closed outline, its segments one after the other.
pub fn bounds(segments: &[NamedSegment]) -> [Vec2; 2] {
    let outline = Outline::either_way(segments);
    [outline.low, outline.high]
}

#[derive(Debug, Clone, PartialEq)]
pub struct LighteningSpec {
    pub number: u32,
    pub shape: HoleShape,
    /// The part of the chord they are in.
    pub chord: [f64; 2],
    /// Parts of the chord that stay whole.
    pub kept: Vec<[f64; 2]>,
    /// The least distance to the rib's outline.
    pub edge: f64,
    /// The least distance to any other opening.
    pub web: f64,
    /// Along the chord and up; None: as large as fits.
    pub largest: [Option<f64>; 2],
    /// One that would be smaller in either direction is left out.
    pub smallest: f64,
}

/// One opening.
#[derive(Debug, Clone, PartialEq)]
pub struct Hole {
    /// The number of its definition.
    pub of: u32,
    /// From 1, from the nose.
    pub n: u32,
    /// Closed, counter-clockwise, in the rib's plane.
    pub outline: Vec<NamedSegment>,
    pub width: f64,
    pub height: f64,
}

impl LighteningSpec {
    pub fn check(&self) -> Result<(), Refusal> {
        let about = |why: &str| Refusal::part(why.to_owned(), 'l', self.number);
        let least = |v: f64| v.is_finite() && v >= 0.0;
        let above = |v: f64| v.is_finite() && v > 0.0;
        if !(above(self.edge) && above(self.web)) {
            return Err(about(
                "the least edge and web widths of lightening openings must be greater than zero",
            ));
        }
        if !(least(self.smallest) && self.largest.iter().flatten().all(|v| above(*v))) {
            return Err(about(
                "the sizes of lightening openings must be greater than zero",
            ));
        }
        let radius = match &self.shape {
            HoleShape::RoundedRectangle { corner_radius }
            | HoleShape::Outline { corner_radius } => Some(*corner_radius),
            _ => None,
        };
        if radius.is_some_and(|r| !above(r)) {
            return Err(about(
                "the corner radius of lightening openings must be greater than zero",
            ));
        }
        let ranges = self.kept.iter().chain([&self.chord]);
        for [from, to] in ranges {
            if !(*from >= 0.0 && from < to && *to <= 1.0) {
                return Err(about(
                    "a part of the chord for lightening openings must start before it ends, \
                     between 0 % and 100 %",
                ));
            }
        }
        Ok(())
    }
}

/// The room between the rib's outline and a distance from it.
struct Room<'a> {
    rib: &'a Outline,
    /// The outline's lines above and below its middle, by where along the
    /// chord they start: only those near a place are looked at.
    sides: [Vec<[Vec2; 2]>; 2],
    /// How far along the chord the longest of them goes.
    widest: f64,
}

/// Where a line starts along the chord, whichever way it runs.
fn front([a, b]: &[Vec2; 2]) -> f64 {
    a[0].min(b[0])
}

impl<'a> Room<'a> {
    /// `middle` tells the two sides apart.
    fn new(rib: &'a Outline, middle: &dyn Fn(f64) -> f64) -> Self {
        let mut sides = [Vec::new(), Vec::new()];
        let mut widest = 0.0f64;
        for [a, b] in rib.edges() {
            let half = vec2::lerp(a, b, 0.5);
            let over = half[1] - middle(half[0]);
            widest = widest.max((b[0] - a[0]).abs());
            if over > 0.0 {
                sides[0].push([a, b]);
            } else if over < 0.0 {
                sides[1].push([a, b]);
            }
        }
        for side in &mut sides {
            side.sort_by(|a, b| front(a).total_cmp(&front(b)));
        }
        Self { rib, sides, widest }
    }

    /// The highest (`up`) or the lowest place over `x` that is `away` from
    /// everything of the outline on that side: seen from inside, the outline
    /// moved in by `away`.
    fn limit(&self, x: f64, away: f64, up: bool) -> Option<f64> {
        let sign = if up { 1.0 } else { -1.0 };
        let mut best: Option<f64> = None;
        let mut take = |y: f64| {
            let y = sign * y;
            best = Some(best.map_or(y, |b: f64| b.min(y)));
        };
        let side = &self.sides[usize::from(!up)];
        let first = side.partition_point(|line| front(line) < x - away - self.widest);
        let near = side[first..]
            .iter()
            .take_while(|line| front(line) <= x + away);
        for [a, b] in near.copied() {
            for p in [a, b] {
                let off = x - p[0];
                if off.abs() < away {
                    take(p[1] - sign * (away * away - off * off).sqrt());
                }
            }
            let Some(way) = vec2::unit(vec2::sub(b, a)) else {
                continue;
            };
            if way[0].abs() < 1e-9 {
                continue;
            }
            // The line beside the edge, where its foot is on the edge.
            let slope = way[1] / way[0];
            let y = a[1] + slope * (x - a[0]) - sign * away / way[0].abs();
            let foot = vec2::dot(vec2::sub([x, y], a), way);
            if foot >= 0.0 && foot <= vec2::distance(a, b) {
                take(y);
            }
        }
        best.map(|y| sign * y)
    }

    /// The outline's point nearest to `p`.
    fn nearest(&self, p: Vec2) -> Vec2 {
        let mut best = (f64::INFINITY, p);
        for [a, b] in self.rib.edges() {
            let run = vec2::sub(b, a);
            let long = vec2::dot(run, run);
            let share = if long > 0.0 {
                (vec2::dot(vec2::sub(p, a), run) / long).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = vec2::lerp(a, b, share);
            let far = vec2::distance(p, q);
            if far < best.0 {
                best = (far, q);
            }
        }
        best.1
    }
}

/// Where the rib is over each place of its chord: its middle.
fn middles(rib: &Outline) -> impl Fn(f64) -> f64 + '_ {
    move |x: f64| {
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        let at = x.clamp(rib.low[0], rib.high[0]);
        for [a, b] in rib.edges() {
            if (a[0] - at) * (b[0] - at) <= 0.0 {
                let share = if a[0] == b[0] {
                    0.5
                } else {
                    (at - a[0]) / (b[0] - a[0])
                };
                let y = a[1] + share * (b[1] - a[1]);
                (low, high) = (low.min(y), high.max(y));
            }
        }
        0.5 * (low + high)
    }
}

/// The free parts of `[from, to]` between the obstacles, from the nose.
fn bays([from, to]: [f64; 2], mut taken: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    taken.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut free = Vec::new();
    let mut at = from;
    for [low, high] in taken {
        if low > at {
            free.push([at, low.min(to)]);
        }
        at = at.max(high);
    }
    if to > at {
        free.push([at, to]);
    }
    free.retain(|[a, b]| b > a);
    free
}

/// Why an opening is not there.
enum Skipped {
    Small,
    Corner,
    Outside,
}

impl Skipped {
    fn message(&self) -> &'static str {
        match self {
            Self::Small => {
                "A lightening opening is left out: there is less room for it than its least size."
            }
            Self::Corner => {
                "A lightening opening is left out: its corners do not fit into the room there is."
            }
            Self::Outside => {
                "A lightening opening is left out: the sketched outline does not fit into the room \
                 there is."
            }
        }
    }
}

/// The openings of a definition in a rib. `outline` is the rib's own less
/// what a skin takes of it, `taken` the outlines of all that goes through it
/// or is to stay whole.
pub fn holes(
    key: RibKey,
    outline: &RibOutline,
    taken: &[Vec<NamedSegment>],
    spec: &LighteningSpec,
) -> Result<(Vec<Hole>, Vec<Finding>), Refusal> {
    spec.check()?;
    let rib = Outline::of(&outline.segments);
    let middle = middles(&rib);
    let room = Room::new(&rib, &middle);
    let (low, high) = (rib.low[0], rib.high[0]);
    let at = |share: f64| low + share * (high - low);
    let (edge, web) = (spec.edge + MORE, spec.web + MORE);
    let mut blocked: Vec<[f64; 2]> = taken
        .iter()
        .map(|one| Outline::either_way(one))
        .filter(|one| one.near(&rib, 0.0))
        .map(|one| [one.low[0] - web, one.high[0] + web])
        .collect();
    blocked.extend(spec.kept.iter().map(|[a, b]| [at(*a), at(*b)]));
    let range = [
        at(spec.chord[0]).max(low + edge),
        at(spec.chord[1]).min(high - edge),
    ];
    let mut out: Vec<Hole> = Vec::new();
    let mut findings = Vec::new();
    for [a, b] in bays(range, blocked) {
        let count = match spec.largest[0] {
            Some(most) => (((b - a + web) / (most + web)) - 1e-9).ceil().max(1.0) as usize,
            None => 1,
        };
        if out.len() + count > MOST {
            return Err(Refusal::part(
                "there are more than 50 lightening openings in one rib: use larger ones".to_owned(),
                'l',
                spec.number,
            ));
        }
        let width = (b - a - (count - 1) as f64 * web) / count as f64;
        for i in 0..count {
            let from = a + i as f64 * (width + web);
            match opening(&room, [from, from + width], edge, spec) {
                Ok((segments, width, height)) => out.push(Hole {
                    of: spec.number,
                    n: out.len() as u32 + 1,
                    outline: segments,
                    width,
                    height,
                }),
                Err(why) => {
                    let x = from + 0.5 * width;
                    findings.push(Finding {
                        kind: FindingKind::OpeningSkipped,
                        rib: Some(key),
                        spars: Vec::new(),
                        parts: vec![('l', spec.number)],
                        message: why.message().to_owned(),
                        points: vec![outline.plane.point([x, middle(x)])],
                        amount: None,
                    });
                }
            }
        }
    }
    Ok((out, findings))
}

type Made = (Vec<NamedSegment>, f64, f64);

/// An opening between two places of the chord.
fn opening(
    room: &Room<'_>,
    [a, b]: [f64; 2],
    edge: f64,
    spec: &LighteningSpec,
) -> Result<Made, Skipped> {
    if b - a < spec.smallest.max(NO_SIDE) {
        return Err(Skipped::Small);
    }
    let tallest = spec.largest[1].unwrap_or(f64::INFINITY);
    let x = 0.5 * (a + b);
    let between = |x: f64| -> Option<[f64; 2]> {
        let low = room.limit(x, edge, false)?;
        let high = room.limit(x, edge, true)?;
        (high > low).then_some([low, high])
    };
    let sampled = || (0..=64).map(|i| a + (b - a) * f64::from(i) / 64.0);
    let made = match &spec.shape {
        HoleShape::Round => {
            let [low, high] = between(x).ok_or(Skipped::Small)?;
            let center = [x, 0.5 * (low + high)];
            let free = vec2::distance(center, room.nearest(center)) - edge;
            let radius = free.min(0.5 * (b - a)).min(0.5 * tallest);
            if radius <= 0.0 {
                return Err(Skipped::Small);
            }
            let circle = NamedSegment {
                name: "round".to_owned(),
                geometry: SegmentGeometry::Circle {
                    center,
                    radius,
                    start: 0.0,
                },
            };
            (vec![circle], 2.0 * radius, 2.0 * radius)
        }
        HoleShape::Ellipse => {
            let [low, high] = between(x).ok_or(Skipped::Small)?;
            let center = [x, 0.5 * (low + high)];
            let half = 0.5 * (b - a);
            // The tallest one that stays between the two lines.
            let mut tall = 0.5 * (high - low).min(tallest);
            for at in sampled() {
                let off = (at - x) / half;
                let part = (1.0 - off * off).max(0.0).sqrt();
                if part < 1e-6 {
                    // Its two ends: only a point high.
                    let [low, high] = between(at).ok_or(Skipped::Small)?;
                    if center[1] < low || center[1] > high {
                        return Err(Skipped::Small);
                    }
                    continue;
                }
                let [low, high] = between(at).ok_or(Skipped::Small)?;
                tall = tall.min((high - center[1]).min(center[1] - low) / part);
            }
            // Between two samples the lines bend by less than this.
            tall -= MORE;
            if tall <= 0.0 {
                return Err(Skipped::Small);
            }
            let (major, minor, rotation) = if half >= tall {
                (half, tall, 0.0)
            } else {
                (tall, half, FRAC_PI_2)
            };
            let ellipse = NamedSegment {
                name: "round".to_owned(),
                geometry: if (major - minor).abs() < 1e-9 {
                    SegmentGeometry::Circle {
                        center,
                        radius: minor,
                        start: 0.0,
                    }
                } else {
                    SegmentGeometry::Ellipse {
                        center,
                        major_radius: major,
                        minor_radius: minor,
                        rotation,
                    }
                },
            };
            (vec![ellipse], 2.0 * half, 2.0 * tall)
        }
        HoleShape::RoundedRectangle { corner_radius } => {
            let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
            for at in sampled() {
                let [under, over] = between(at).ok_or(Skipped::Small)?;
                (low, high) = (low.max(under), high.min(over));
            }
            (low, high) = (low + MORE, high - MORE);
            if high - low > tallest {
                let middle = 0.5 * (low + high);
                (low, high) = (middle - 0.5 * tallest, middle + 0.5 * tallest);
            }
            if high - low <= 0.0 {
                return Err(Skipped::Small);
            }
            let r = *corner_radius;
            if 2.0 * r > (b - a).min(high - low) + 1e-9 {
                return Err(Skipped::Corner);
            }
            let round = [
                ([b - r, low + r], -FRAC_PI_2, 0.0),
                ([b - r, high - r], 0.0, FRAC_PI_2),
                ([a + r, high - r], FRAC_PI_2, PI),
                ([a + r, low + r], PI, 1.5 * PI),
            ];
            (
                rounded(&round, r, &["rear", "upper", "front", "lower"]),
                b - a,
                high - low,
            )
        }
        HoleShape::Outline { corner_radius } => {
            followed(room, [a, b], edge, *corner_radius, tallest)?
        }
        HoleShape::Sketch(own) => {
            let shape = Outline::either_way(own);
            let [low, high] = between(x).ok_or(Skipped::Outside)?;
            let center = vec2::lerp(shape.low, shape.high, 0.5);
            let by = vec2::sub([x, 0.5 * (low + high)], center);
            let size = vec2::sub(shape.high, shape.low);
            let fits = size[0] <= b - a + 1e-9
                && size[1] <= tallest + 1e-9
                && shape.points.iter().all(|p| {
                    let p = vec2::add(*p, by);
                    room.rib.contains(p) && vec2::distance(p, room.nearest(p)) >= edge - MORE
                });
            if !fits {
                return Err(Skipped::Outside);
            }
            let placed = own
                .iter()
                .map(|s| NamedSegment {
                    name: s.name.clone(),
                    geometry: s.geometry.translated(by),
                })
                .collect();
            (placed, size[0], size[1])
        }
    };
    if made.1.min(made.2) < spec.smallest {
        return Err(Skipped::Small);
    }
    Ok(made)
}

/// Four arcs of one radius one after the other, counter-clockwise, each its
/// center and its two angles, and the straight sides between them; `names`:
/// of the side after each arc.
fn rounded(arcs: &[(Vec2, f64, f64); 4], radius: f64, names: &[&str; 4]) -> Vec<NamedSegment> {
    let on = |center: Vec2, angle: f64| {
        let (sin, cos) = angle.sin_cos();
        vec2::add(center, [radius * cos, radius * sin])
    };
    let mut out = Vec::with_capacity(8);
    for (i, (center, from, to)) in arcs.iter().enumerate() {
        out.push(corner(*center, radius, [*from, *to]));
        let (next, start, _) = arcs[(i + 1) % 4];
        let side = [on(*center, *to), on(next, start)];
        if vec2::distance(side[0], side[1]) > NO_SIDE {
            out.push(line(names[i], side[0], side[1]));
        }
    }
    out
}

fn corner(center: Vec2, radius: f64, [start_angle, end_angle]: [f64; 2]) -> NamedSegment {
    NamedSegment {
        name: "corner".to_owned(),
        geometry: SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        },
    }
}

/// Where a disk of the radius `r` whose center is over `x` touches a line
/// from below (`up`) or from above: its center's height and the touching
/// point.
fn touching(line: &dyn Fn(f64) -> Option<f64>, x: f64, r: f64, up: bool) -> Option<(f64, Vec2)> {
    const STEPS: i32 = 96;
    let sign = if up { 1.0 } else { -1.0 };
    let height =
        |t: f64| -> Option<f64> { Some(sign * line(x + t)? - (r * r - t * t).max(0.0).sqrt()) };
    let mut best = (f64::INFINITY, 0);
    for i in 0..=STEPS {
        let y = height(r * (2.0 * f64::from(i) / f64::from(STEPS) - 1.0))?;
        if y < best.0 {
            best = (y, i);
        }
    }
    let place = |i: i32| r * (2.0 * f64::from(i.clamp(0, STEPS)) / f64::from(STEPS) - 1.0);
    let (mut low, mut high) = (place(best.1 - 1), place(best.1 + 1));
    for _ in 0..60 {
        let third = (high - low) / 3.0;
        if height(low + third)? < height(high - third)? {
            high -= third;
        } else {
            low += third;
        }
    }
    let t = 0.5 * (low + high);
    let center = sign * height(t)?.min(best.0);
    Some((center, [x + t, line(x + t)?]))
}

/// An opening along the rib's outline between two upright sides, its corners
/// rounded by a disk that touches a side and the line along the outline.
fn followed(
    room: &Room<'_>,
    [a, b]: [f64; 2],
    edge: f64,
    r: f64,
    tallest: f64,
) -> Result<Made, Skipped> {
    if 2.0 * r > b - a {
        return Err(Skipped::Corner);
    }
    let bounds = |x: f64| -> Option<[f64; 2]> {
        let low = room.limit(x, edge, false)?;
        let high = room.limit(x, edge, true)?;
        let center = 0.5 * (low + high);
        Some([
            low.max(center - 0.5 * tallest),
            high.min(center + 0.5 * tallest),
        ])
    };
    let mut height = 0.0f64;
    for i in 0..=64 {
        let [low, high] = bounds(a + (b - a) * f64::from(i) / 64.0).ok_or(Skipped::Small)?;
        if high <= low {
            return Err(Skipped::Small);
        }
        height = height.max(high - low);
    }
    let floor = |x: f64| bounds(x).map(|y| y[0]);
    let ceiling = |x: f64| bounds(x).map(|y| y[1]);
    let disk = |x: f64, up: bool| {
        let line: &dyn Fn(f64) -> Option<f64> = if up { &ceiling } else { &floor };
        touching(line, x, r, up).ok_or(Skipped::Corner)
    };
    let [front, rear] = [a + r, b - r];
    let (lower_front, upper_front) = (disk(front, false)?, disk(front, true)?);
    let (lower_rear, upper_rear) = (disk(rear, false)?, disk(rear, true)?);
    // The two disks of a side lie one above the other, and those of a line
    // beside each other.
    let sides = upper_front.0 - lower_front.0 >= 0.0 && upper_rear.0 - lower_rear.0 >= 0.0;
    let lines = lower_rear.1[0] - lower_front.1[0] > NO_SIDE
        && upper_rear.1[0] - upper_front.1[0] > NO_SIDE;
    if !(sides && lines) {
        return Err(Skipped::Corner);
    }
    let curve = |name: &str,
                 from: Vec2,
                 to: Vec2,
                 line: &dyn Fn(f64) -> Option<f64>|
     -> Result<NamedSegment, Skipped> {
        let at = |t: f64| -> Result<Vec2, String> {
            let x = from[0] + t * (to[0] - from[0]);
            line(x)
                .map(|y| [x, y])
                .ok_or_else(|| "an opening leaves the rib".to_owned())
        };
        let stations = (0..=4).map(|i| f64::from(i) / 4.0).collect();
        let mut splines = fit(&[&at], stations, FOLLOWS).map_err(|_| Skipped::Corner)?;
        let mut spline = splines.pop().ok_or(Skipped::Corner)?;
        spline.control[0] = from;
        if let Some(last) = spline.control.last_mut() {
            *last = to;
        }
        Ok(segment(name.to_owned(), &spline))
    };
    let angle = |center: Vec2, p: Vec2| (p[1] - center[1]).atan2(p[0] - center[0]);
    let mut out = Vec::with_capacity(8);
    let arc = |center: Vec2, from: f64, to: f64| {
        if (to - from) * r > NO_SIDE {
            Some(corner(center, r, [from, to]))
        } else {
            None
        }
    };
    let c = [rear, lower_rear.0];
    out.extend(arc(c, angle(c, lower_rear.1), 0.0));
    if upper_rear.0 - lower_rear.0 > NO_SIDE {
        out.push(line("rear", [b, lower_rear.0], [b, upper_rear.0]));
    }
    let c = [rear, upper_rear.0];
    out.extend(arc(c, 0.0, angle(c, upper_rear.1)));
    out.push(curve("upper", upper_rear.1, upper_front.1, &ceiling)?);
    let c = [front, upper_front.0];
    out.extend(arc(c, angle(c, upper_front.1), PI));
    if upper_front.0 - lower_front.0 > NO_SIDE {
        out.push(line("front", [a, upper_front.0], [a, lower_front.0]));
    }
    let c = [front, lower_front.0];
    out.extend(arc(c, PI, angle(c, lower_front.1) + TAU));
    out.push(curve("lower", lower_front.1, lower_rear.1, &floor)?);
    Ok((out, b - a, height))
}
