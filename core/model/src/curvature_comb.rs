// SPDX-License-Identifier: MIT
//! Curvature combs of curves (mitcad#2520): along a curve, at points
//! equally far apart along it, a tooth at right angles to the curve whose
//! length is the curvature there times a scale, on the curve's outer side
//! (away from the centre of curvature); the teeth's tips make the comb's
//! envelope. Where the curve's bend turns from one side to the other (an
//! inflection), the comb changes sides; those points are found to the
//! parameter.
//!
//! Sketch curves ([`sketch_curve_comb`], in sketch coordinates) and the
//! curves of edges and 3D sketches ([`curve3_comb`], [`Curve3`]) are
//! evaluated here with their first and second derivatives; a straight
//! curve has no comb. The `curvature_comb` query (`model-api`) places the
//! combs in the design and scales them.
//!
//! The bend analyses of mitcad#3636 read the curve itself, never its teeth,
//! so that neither the comb's density nor its scale changes them
//! ([`Bendable`]): the tightest bend of a curve ([`Bendable::tightest`]:
//! the largest curvature, refined from a fixed walk along each span between
//! knots, the ends, the knots from either side and a closed curve's seam
//! included), the portions whose radius is under a limit
//! ([`Bendable::under`]: where the curvature's magnitude exceeds the
//! limit's reciprocal, the crossings refined), and the radius at one
//! place with its osculating circle ([`Bendable::reading`]). Measure and
//! any other command that wants a curve's radius take these.

use mitcad_model_base::kernel::Curve3;
use mitcad_sketch::geometry::{Curve2, Nurbs};
use mitcad_vec3::{Vec3, add, add_scaled, cross, distance, dot, norm, scale, sub, unit};

/// Teeth per curve when nothing else is asked for.
pub const DEFAULT_TEETH: usize = 50;
/// The fewest and the most teeth per curve a comb takes.
pub const MIN_TEETH: usize = 2;
pub const MAX_TEETH: usize = 1000;

/// One tooth: where it stands on the curve, the curve's parameter there,
/// the unit direction it points to (at right angles to the curve, away from
/// the centre of curvature; zero where the curve is straight) and the
/// curvature there (1/mm, never negative).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tooth {
    pub t: f64,
    pub point: Vec3,
    pub normal: Vec3,
    pub curvature: f64,
    /// Its radius is under the radius limit asked for (mitcad#3636,
    /// [`Comb::limit_by`]); false without a limit.
    pub under: bool,
}

impl Tooth {
    /// The tooth's free end at a scale (mm per 1/mm): `curvature × scale`
    /// from the curve.
    pub fn tip(&self, scale_by: f64) -> Vec3 {
        add_scaled(self.point, self.normal, self.curvature * scale_by)
    }

    /// The tooth's length at a scale.
    pub fn length(&self, scale_by: f64) -> f64 {
        self.curvature * scale_by
    }
}

/// Where the curve's bend changes sides: its parameter and point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inflection {
    pub t: f64,
    pub point: Vec3,
}

/// A curve's comb before it is scaled.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Comb {
    /// Along the curve, equally far apart; none for a straight curve.
    pub teeth: Vec<Tooth>,
    /// In the order of the parameter.
    pub inflections: Vec<Inflection>,
    /// A closed curve's last tooth is followed by its first.
    pub closed: bool,
    /// The largest curvature along the curve (1/mm); 0 when straight. The
    /// refined tightest bend's when there is one (mitcad#3636).
    pub max_curvature: f64,
    /// The curve's length (mm), measured on a fine polyline.
    pub length: f64,
    /// Where the curve bends most (mitcad#3636); none when straight.
    pub tightest: Option<Tightest>,
    /// The portions whose radius is under the radius limit asked for
    /// (mitcad#3636, [`Comb::limit_by`]), in the order of the parameter.
    pub under: Vec<Portion>,
    /// The curvature is not defined somewhere along the curve
    /// (mitcad#3702, [`Bendable::undefined`]): the curve stands still
    /// there, so no smallest radius can be told of it.
    pub undefined: bool,
}

/// Where a curve bends most (mitcad#3636): the parameter, the point and
/// the curvature there (1/mm, more than 0); its radius is the curve's
/// smallest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tightest {
    pub t: f64,
    pub point: Vec3,
    pub curvature: f64,
}

impl Tightest {
    pub fn radius(&self) -> f64 {
        1.0 / self.curvature
    }
}

/// A portion of a curve whose radius is under a limit (mitcad#3636): from
/// parameter `start` to `end` (the refined crossings, or the curve's ends
/// and knots), and points along it to draw it by.
#[derive(Debug, Clone, PartialEq)]
pub struct Portion {
    pub start: f64,
    pub end: f64,
    pub points: Vec<Vec3>,
}

/// The radius at one place of a curve (mitcad#3636, Read Radius).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub t: f64,
    pub point: Vec3,
    /// The unit direction along the curve; none where it stands still.
    pub tangent: Option<Vec3>,
    pub bend: ReadBend,
}

/// What the curvature is at a reading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReadBend {
    /// Bent: the curvature (1/mm, more than 0), the osculating circle's
    /// centre and the unit normal of its plane (along d1 × d2).
    Bent {
        curvature: f64,
        center: Vec3,
        axis: Vec3,
    },
    /// Straight there: zero curvature, an infinite radius.
    Straight,
    /// No curvature can be told: the curve stands still there (zero
    /// speed) or its derivatives are not numbers.
    Undefined,
}

impl Comb {
    /// Whether the curve is straight (no teeth).
    pub fn is_straight(&self) -> bool {
        self.teeth.is_empty()
    }

    /// The curve's radius limit (mm, mitcad#3636): the portions of
    /// `curve` (the curve this comb is of) whose radius is under it, and
    /// its teeth there marked. The radius' magnitude counts, whichever way
    /// the curve bends; a radius equal to the limit is not under it.
    pub fn limit_by(&mut self, curve: &Bendable, limit: f64) {
        self.under = curve.under(limit);
        let threshold = under_threshold(limit);
        for tooth in &mut self.teeth {
            tooth.under = tooth.curvature > threshold;
        }
    }

    /// The comb moved by a map of points and one of directions (a sketch's
    /// frame, an occurrence's placement): rigid motions keep the
    /// curvatures, so only the points and the teeth's directions move.
    pub fn moved(&self, point: impl Fn(Vec3) -> Vec3, vector: impl Fn(Vec3) -> Vec3) -> Comb {
        let direction = |v: Vec3| {
            let moved = vector(v);
            let n = norm(moved);
            if n > 0.0 {
                scale(moved, 1.0 / n)
            } else {
                moved
            }
        };
        Comb {
            teeth: self
                .teeth
                .iter()
                .map(|tooth| Tooth {
                    point: point(tooth.point),
                    normal: direction(tooth.normal),
                    ..*tooth
                })
                .collect(),
            inflections: self
                .inflections
                .iter()
                .map(|inflection| Inflection {
                    point: point(inflection.point),
                    ..*inflection
                })
                .collect(),
            tightest: self.tightest.map(|tightest| Tightest {
                point: point(tightest.point),
                ..tightest
            }),
            under: self
                .under
                .iter()
                .map(|portion| Portion {
                    points: portion.points.iter().map(|p| point(*p)).collect(),
                    ..portion.clone()
                })
                .collect(),
            ..self.clone()
        }
    }
}

/// The scale at which the longest tooth of `combs` is `size` times a
/// quarter of the diagonal of the box round their curves' points: what a
/// comb is drawn at unless a scale is given. 0 when every curve is
/// straight.
pub fn auto_scale<'a>(combs: impl IntoIterator<Item = &'a Comb>, size: f64) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut most = 0.0_f64;
    for comb in combs {
        most = most.max(comb.max_curvature);
        for tooth in &comb.teeth {
            lo = std::array::from_fn(|i| lo[i].min(tooth.point[i]));
            hi = std::array::from_fn(|i| hi[i].max(tooth.point[i]));
        }
    }
    if most <= 0.0 || !lo[0].is_finite() {
        return 0.0;
    }
    let diagonal = distance(lo, hi);
    // A comb of one point's size (a tiny circle): its own radius.
    let reach = if diagonal > 0.0 {
        diagonal / 4.0
    } else {
        1.0 / most
    };
    size * reach / most
}

/// A curve's point and its first and second derivatives at a parameter.
pub type Derivatives = [Vec3; 3];

/// The curvature (1/mm) of a curve with these derivatives and the unit
/// direction from the curve away from its centre of curvature; none where
/// the curve stands still or is straight.
fn bend(d: &Derivatives) -> (f64, Option<Vec3>) {
    let [_, d1, d2] = *d;
    let speed = norm(d1);
    if speed <= 0.0 {
        return (0.0, None);
    }
    let curvature = norm(cross(d1, d2)) / (speed * speed * speed);
    // d2 without its part along the curve points to the centre.
    let along = scale(d1, dot(d2, d1) / (speed * speed));
    let inward = sub(d2, along);
    let n = norm(inward);
    if n <= 0.0 || curvature <= 0.0 {
        return (0.0, None);
    }
    (curvature, Some(scale(inward, -1.0 / n)))
}

/// The comb of a curve given by its derivatives over `domain`, with
/// `teeth` teeth (clamped to [`MIN_TEETH`]..=[`MAX_TEETH`]) equally far
/// apart along it; `closed`: the curve ends where it starts, and its last
/// tooth is not repeated at the start.
pub fn comb(
    eval: &dyn Fn(f64) -> Derivatives,
    domain: (f64, f64),
    closed: bool,
    teeth: usize,
) -> Comb {
    Bendable::new(eval, domain, closed, Vec::new()).comb(teeth)
}

/// How many intervals the bend analyses walk a whole curve in, at the
/// least ([`Bendable`]); each span between knots takes its share, and
/// never fewer than [`SPAN_STEPS`].
const WALK_STEPS: usize = 512;
const SPAN_STEPS: usize = 16;
/// Curvatures within this part of each other are equal: a constant-radius
/// curve has one tightest place, the first along it.
const TIE: f64 = 1e-9;

/// The curvature a radius `limit` (mm) is under above: its reciprocal, and
/// a hair more, so that a radius equal to the limit to rounding is not
/// under it.
fn under_threshold(limit: f64) -> f64 {
    (1.0 + TIE) / limit
}

/// A curve as the bend analyses read it (mitcad#3636): its derivatives
/// over `domain`, whether it ends where it starts, and the parameters
/// inside the domain where its derivatives may jump (a B-spline's knots),
/// which the analyses read from either side.
pub struct Bendable<'a> {
    eval: Box<dyn Fn(f64) -> Derivatives + 'a>,
    pub domain: (f64, f64),
    pub closed: bool,
    breaks: Vec<f64>,
}

/// The curvature along a curve, span by span between its knots: the
/// walk's places and the refined peaks, each with its curvature.
struct Profile {
    spans: Vec<Vec<(f64, f64)>>,
    length: f64,
}

impl<'a> Bendable<'a> {
    /// `breaks` outside the open domain, repeated or not numbers are left
    /// out.
    pub fn new(
        eval: impl Fn(f64) -> Derivatives + 'a,
        domain: (f64, f64),
        closed: bool,
        breaks: Vec<f64>,
    ) -> Self {
        let (t0, t1) = domain;
        let mut breaks: Vec<f64> = breaks
            .into_iter()
            .filter(|t| t.is_finite() && *t > t0 && *t < t1)
            .collect();
        breaks.sort_by(f64::total_cmp);
        breaks.dedup_by(|a, b| (*a - *b).abs() <= 1e-12 * (t1 - t0));
        Self {
            eval: Box::new(eval),
            domain,
            closed,
            breaks,
        }
    }

    /// A sketch curve in sketch coordinates (z = 0).
    pub fn of_sketch_curve(curve: &Curve2) -> Self {
        let curve = curve.clone();
        let (domain, closed) = (curve.domain(), curve.is_closed());
        let breaks = match &curve {
            Curve2::Nurbs(n) => n.knots.clone(),
            _ => Vec::new(),
        };
        let eval = move |t: f64| {
            let [p, d1, d2] = curve.eval(t);
            [lift(p), lift(d1), lift(d2)]
        };
        Self::new(eval, domain, closed, breaks)
    }

    /// A model curve (an edge's, a 3D sketch's) in its coordinates: none
    /// for a point and for a spline or conic that is no curve.
    pub fn of_curve3(curve: &Curve3) -> Option<Self> {
        Some(match curve.clone() {
            Curve3::Point(_) => return None,
            Curve3::Line { start, end } => Self::new(
                move |t: f64| {
                    [
                        add_scaled(start, sub(end, start), t),
                        sub(end, start),
                        [0.0; 3],
                    ]
                },
                (0.0, 1.0),
                false,
                Vec::new(),
            ),
            Curve3::Conic {
                center,
                normal,
                x_axis,
                major,
                minor,
                start,
                end,
                closed,
            } => {
                let y_axis = unit(cross(normal, x_axis))?;
                let at = move |a: f64, b: f64| add(scale(x_axis, a), scale(y_axis, b));
                let eval = move |t: f64| {
                    let (s, c) = t.sin_cos();
                    [
                        add(center, at(major * c, minor * s)),
                        at(-major * s, minor * c),
                        at(-major * c, -minor * s),
                    ]
                };
                let domain = if closed {
                    (start, start + std::f64::consts::TAU)
                } else {
                    (start, end)
                };
                Self::new(eval, domain, closed, Vec::new())
            }
            Curve3::BSpline {
                degree,
                poles,
                weights,
                knots,
            } => {
                let spline = Spline3::new(degree, &poles, &weights, &knots)?;
                let domain = spline.xy.domain();
                let closed = poles.len() > 1
                    && distance(spline.eval(domain.0)[0], spline.eval(domain.1)[0])
                        <= 1e-9 * (1.0 + norm(poles[0]));
                Self::new(move |t| spline.eval(t), domain, closed, knots)
            }
            Curve3::Helix {
                center,
                axis,
                x_axis,
                radius,
                pitch,
                start,
                end,
            } => {
                // Its own radius and pitch: κ = r / (r² + c²), c the rise
                // per radian, the same all along.
                let y_axis = cross(axis, x_axis);
                let rise = pitch / std::f64::consts::TAU;
                let eval = move |t: f64| {
                    let (s, c) = t.sin_cos();
                    let round = |a: f64, b: f64| add(scale(x_axis, a), scale(y_axis, b));
                    [
                        add(
                            add(center, round(radius * c, radius * s)),
                            scale(axis, rise * t),
                        ),
                        add(round(-radius * s, radius * c), scale(axis, rise)),
                        round(-radius * c, -radius * s),
                    ]
                };
                Self::new(eval, (start, end), false, Vec::new())
            }
        })
    }

    /// The same curve moved by a rigid motion: a map of points and one of
    /// directions (a sketch's frame, an occurrence's placement), which keep
    /// its curvature.
    pub fn placed(
        self,
        point: impl Fn(Vec3) -> Vec3 + 'a,
        vector: impl Fn(Vec3) -> Vec3 + 'a,
    ) -> Bendable<'a> {
        let Self {
            eval,
            domain,
            closed,
            breaks,
        } = self;
        Bendable {
            eval: Box::new(move |t| {
                let [p, d1, d2] = eval(t);
                [point(p), vector(d1), vector(d2)]
            }),
            domain,
            closed,
            breaks,
        }
    }

    /// The point and its first and second derivatives at `t`.
    pub fn eval(&self, t: f64) -> Derivatives {
        (self.eval)(t)
    }

    fn curvature(&self, t: f64) -> f64 {
        let c = bend(&self.eval(t)).0;
        if c.is_finite() { c } else { 0.0 }
    }

    /// Whether the curve stands still at `t` (zero speed, as
    /// [`Bendable::reading`] tells it) or its derivatives are not numbers
    /// there.
    fn still_at(&self, t: f64) -> bool {
        let d = self.eval(t);
        let [p, d1, _] = d;
        let (t0, t1) = self.domain;
        !d.iter().flatten().all(|v| v.is_finite())
            || norm(d1) * (t1 - t0) <= 1e-12 * (1.0 + norm(p))
    }

    /// Whether the curvature is undefined somewhere along the curve
    /// (mitcad#3702): it stands still, or its derivatives are not numbers,
    /// at an end, at a knot (read exactly there) or at a place of the walk.
    /// There the curvature has no value to compare, so the curve's
    /// smallest radius cannot be told (Measure shows it unavailable). A
    /// domain that is no interval is undefined too.
    pub fn undefined(&self) -> bool {
        let (t0, t1) = self.domain;
        if !t0.is_finite() || !t1.is_finite() || t1 <= t0 {
            return true;
        }
        std::iter::once(t0)
            .chain(self.breaks.iter().copied())
            .chain(std::iter::once(t1))
            .chain(self.walk().into_iter().flatten())
            .any(|t| self.still_at(t))
    }

    /// The walk's parameters, span by span between the knots: equally
    /// apart in each, a knot's side a hair inside its span, so that the
    /// derivatives on either side of it are read.
    fn walk(&self) -> Vec<Vec<f64>> {
        let (t0, t1) = self.domain;
        if !t0.is_finite() || !t1.is_finite() || t1 <= t0 {
            return Vec::new();
        }
        let mut ends = Vec::with_capacity(self.breaks.len() + 2);
        ends.push(t0);
        ends.extend(&self.breaks);
        ends.push(t1);
        ends.windows(2)
            .map(|span| {
                let (a, b) = (span[0], span[1]);
                let steps =
                    ((WALK_STEPS as f64 * (b - a) / (t1 - t0)).ceil() as usize).max(SPAN_STEPS);
                let inset = 1e-9 * (b - a);
                let lo = if a > t0 { a + inset } else { a };
                let hi = if b < t1 { b - inset } else { b };
                (0..=steps)
                    .map(|k| lo + (hi - lo) * k as f64 / steps as f64)
                    .collect()
            })
            .collect()
    }

    /// The curvature along the walk with each peak between its places
    /// refined (the largest curvature near a place larger than both its
    /// neighbours), and the curve's length on the walk's polyline.
    fn profile(&self) -> Profile {
        let mut spans = Vec::new();
        let mut length = 0.0;
        let mut last: Option<Vec3> = None;
        for walk in self.walk() {
            let places: Vec<(f64, f64)> = walk
                .iter()
                .map(|&t| {
                    let d = self.eval(t);
                    if let Some(before) = last {
                        length += distance(before, d[0]);
                    }
                    last = Some(d[0]);
                    let c = bend(&d).0;
                    (t, if c.is_finite() { c } else { 0.0 })
                })
                .collect();
            let mut refined = Vec::with_capacity(places.len());
            for k in 0..places.len() {
                refined.push(places[k]);
                if k == 0 || k + 1 == places.len() {
                    continue;
                }
                let (before, here, after) = (places[k - 1].1, places[k].1, places[k + 1].1);
                let peak = here > 0.0
                    && here >= before * (1.0 - 1e-12)
                    && here >= after * (1.0 - 1e-12)
                    && (here > before * (1.0 + 1e-12) || here > after * (1.0 + 1e-12));
                if !peak {
                    continue;
                }
                let (t, c) = golden(
                    |t| self.curvature(t),
                    places[k - 1].0,
                    places[k + 1].0,
                    true,
                );
                if c > here && t != places[k].0 {
                    // In the order of the parameter, beside its place.
                    if t < places[k].0 {
                        let at = refined.len() - 1;
                        refined.insert(at, (t, c));
                    } else {
                        refined.push((t, c));
                    }
                }
            }
            spans.push(refined);
        }
        Profile { spans, length }
    }

    /// Where the curve bends most (mitcad#3636): the largest curvature of
    /// the walk and its refined peaks, the ends and either side of each
    /// knot included; of places within [`TIE`] of it the first along the
    /// curve. None for a straight curve (to rounding).
    pub fn tightest(&self) -> Option<Tightest> {
        let profile = self.profile();
        let mut best: Option<(f64, f64)> = None;
        for &(t, c) in profile.spans.iter().flatten() {
            if best.is_none_or(|(_, most)| c > most * (1.0 + TIE)) {
                best = Some((t, c));
            }
        }
        let (t, curvature) = best?;
        if profile.length.is_nan() || curvature * profile.length <= 1e-9 {
            return None;
        }
        Some(Tightest {
            t,
            point: self.eval(t)[0],
            curvature,
        })
    }

    /// The portions whose radius is under `limit` (mm, mitcad#3636): where
    /// the curvature's magnitude is more than the limit's reciprocal (a
    /// radius equal to it to rounding is not under it), each end refined
    /// to where it crosses that, or at the curve's end or a knot where it
    /// jumps there. A portion between two places of the walk is found by
    /// its refined peak. None for a limit that is not a positive length.
    pub fn under(&self, limit: f64) -> Vec<Portion> {
        if !(limit > 0.0 && limit.is_finite()) {
            return Vec::new();
        }
        let threshold = under_threshold(limit);
        let inside = |c: f64| c > threshold;
        let profile = self.profile();
        let (t0, t1) = self.domain;
        let mut ranges: Vec<(f64, f64)> = Vec::new();
        let mut open: Option<f64> = None;
        let span_ends: Vec<f64> = self.breaks.iter().copied().chain([t1]).collect();
        for (span, places) in profile.spans.iter().enumerate() {
            let Some(&(_, first)) = places.first() else {
                continue;
            };
            let start_of_span = if span == 0 { t0 } else { self.breaks[span - 1] };
            match (open, inside(first)) {
                (None, true) => open = Some(start_of_span),
                (Some(from), false) => {
                    ranges.push((from, start_of_span));
                    open = None;
                }
                _ => {}
            }
            for pair in places.windows(2) {
                let ((a, ca), (b, cb)) = (pair[0], pair[1]);
                if inside(ca) == inside(cb) {
                    continue;
                }
                let crossing = cross_at(|t| self.curvature(t) - threshold, a, b);
                match open.take() {
                    Some(from) => ranges.push((from, crossing)),
                    None => open = Some(crossing),
                }
            }
            if let (Some(from), Some(&(_, last))) = (open, places.last())
                && !inside(last)
            {
                // Closed by rounding at the span's end.
                ranges.push((from, span_ends[span]));
                open = None;
            }
        }
        if let Some(from) = open {
            ranges.push((from, t1));
        }
        ranges
            .into_iter()
            .filter(|(a, b)| b > a)
            .map(|(start, end)| {
                let steps = ((128.0 * (end - start) / (t1 - t0)).ceil() as usize).clamp(2, 128);
                Portion {
                    start,
                    end,
                    points: (0..=steps)
                        .map(|k| self.eval(start + (end - start) * k as f64 / steps as f64)[0])
                        .collect(),
                }
            })
            .collect()
    }

    /// The parameter of the curve's point nearest `point` (mitcad#3636:
    /// where Read Radius was clicked).
    pub fn nearest(&self, point: Vec3) -> f64 {
        let away = |t: f64| {
            let d = sub(self.eval(t)[0], point);
            dot(d, d)
        };
        let mut best = (self.domain.0, f64::INFINITY);
        for walk in self.walk() {
            for k in 0..walk.len() {
                let d = away(walk[k]);
                if d < best.1 {
                    let lo = walk[k.saturating_sub(1)];
                    let hi = walk[(k + 1).min(walk.len() - 1)];
                    best = (walk[k], d);
                    let (t, refined) = golden(away, lo, hi, false);
                    if refined < best.1 {
                        best = (t, refined);
                    }
                }
            }
        }
        best.0
    }

    /// The radius at `t` (mitcad#3636, Read Radius): bent there with its
    /// osculating circle, straight (zero curvature, as a straight curve's
    /// test: curvature × length to 1e-9), or undefined where the curve
    /// stands still or its derivatives are not numbers.
    pub fn reading(&self, t: f64) -> Reading {
        let d = self.eval(t);
        let [p, d1, d2] = d;
        let (t0, t1) = self.domain;
        let speed = norm(d1);
        let finite = d.iter().flatten().all(|v| v.is_finite());
        let still = speed * (t1 - t0) <= 1e-12 * (1.0 + norm(p));
        let tangent = if finite && !still { unit(d1) } else { None };
        let Some(tangent) = tangent else {
            return Reading {
                t,
                point: p,
                tangent: None,
                bend: ReadBend::Undefined,
            };
        };
        let curvature = norm(cross(d1, d2)) / (speed * speed * speed);
        let length = self.profile().length;
        let inward = unit(sub(d2, scale(tangent, dot(d2, tangent))));
        let axis = unit(cross(d1, d2));
        let bend = match (inward, axis) {
            (Some(inward), Some(axis)) if curvature * length > 1e-9 => ReadBend::Bent {
                curvature,
                center: add_scaled(p, inward, 1.0 / curvature),
                axis,
            },
            _ => ReadBend::Straight,
        };
        Reading {
            t,
            point: p,
            tangent: Some(tangent),
            bend,
        }
    }

    /// The comb of the curve with `teeth` teeth (clamped to
    /// [`MIN_TEETH`]..=[`MAX_TEETH`]) equally far apart along it; a closed
    /// curve's last tooth is not repeated at its start. Its tightest bend
    /// is the curve's ([`Bendable::tightest`]), whatever the teeth.
    pub fn comb(&self, teeth: usize) -> Comb {
        let eval = |t: f64| self.eval(t);
        let closed = self.closed;
        let teeth = teeth.clamp(MIN_TEETH, MAX_TEETH);
        let (t0, t1) = self.domain;
        if !t0.is_finite() || !t1.is_finite() || t1 <= t0 {
            return Comb {
                undefined: true,
                ..Comb::default()
            };
        }
        // A fine walk along the curve: its length, its largest curvature
        // and where the bend changes sides. Only the teeth's spacing reads
        // it; the tightest bend is the curve's own (Bendable::tightest).
        let fine = (teeth * 8).max(400);
        let at = |k: usize| t0 + (t1 - t0) * k as f64 / fine as f64;
        let samples: Vec<(f64, Derivatives)> = (0..=fine).map(|k| (at(k), eval(at(k)))).collect();
        let mut lengths = Vec::with_capacity(samples.len());
        let mut length = 0.0;
        let mut most = 0.0_f64;
        for (k, (_, d)) in samples.iter().enumerate() {
            if k > 0 {
                length += distance(samples[k - 1].1[0], d[0]);
            }
            lengths.push(length);
            most = most.max(bend(d).0);
        }
        // Straight (to rounding): no comb.
        if length.is_nan() || length <= 0.0 || most * length <= 1e-9 {
            return Comb {
                closed,
                length,
                undefined: self.undefined(),
                ..Comb::default()
            };
        }
        let significant = most * 1e-9;
        // The bend's side: d1 × d2 against the last one seen with a bend.
        let mut inflections = Vec::new();
        let mut last: Option<(f64, Vec3)> = None;
        for (t, d) in &samples {
            if bend(d).0 <= significant {
                continue;
            }
            let side = cross(d[1], d[2]);
            if let Some((before, reference)) = last
                && dot(side, reference) < 0.0
            {
                let t = refine(&eval, before, *t, reference);
                inflections.push(Inflection {
                    t,
                    point: eval(t)[0],
                });
            }
            let n = norm(side);
            last = Some((*t, scale(side, 1.0 / n)));
        }
        // The teeth, equally far apart along the curve.
        let count = if closed { teeth } else { teeth - 1 };
        let mut made = Vec::with_capacity(teeth);
        let mut j = 0;
        for k in 0..teeth {
            let target = length * k as f64 / count as f64;
            while j + 1 < lengths.len() - 1 && lengths[j + 1] < target {
                j += 1;
            }
            let (a, b) = (lengths[j], lengths[j + 1]);
            let f = if b > a {
                ((target - a) / (b - a)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let t = samples[j].0 + (samples[j + 1].0 - samples[j].0) * f;
            let d = eval(t);
            let (curvature, outward) = bend(&d);
            made.push(Tooth {
                t,
                point: d[0],
                normal: outward.unwrap_or([0.0; 3]),
                curvature: if outward.is_some() { curvature } else { 0.0 },
                under: false,
            });
        }
        let tightest = self.tightest();
        Comb {
            teeth: made,
            inflections,
            closed,
            max_curvature: tightest.map_or(most, |t| t.curvature.max(most)),
            length,
            tightest,
            under: Vec::new(),
            undefined: self.undefined(),
        }
    }
}

/// The parameter in [`lo`, `hi`] where `f` is largest (`largest`) or
/// smallest, and its value there, by golden-section search: `f` is taken
/// to have one peak (or one dip) there.
fn golden(f: impl Fn(f64) -> f64, lo: f64, hi: f64, largest: bool) -> (f64, f64) {
    let g = |t: f64| if largest { -f(t) } else { f(t) };
    let ratio = (5f64.sqrt() - 1.0) / 2.0;
    let (mut a, mut b) = (lo, hi);
    let mut c = b - ratio * (b - a);
    let mut d = a + ratio * (b - a);
    let (mut fc, mut fd) = (g(c), g(d));
    for _ in 0..100 {
        if (b - a).abs() <= 1e-14 * (1.0 + a.abs().max(b.abs())) {
            break;
        }
        if fc < fd {
            b = d;
            d = c;
            fd = fc;
            c = b - ratio * (b - a);
            fc = g(c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + ratio * (b - a);
            fd = g(d);
        }
    }
    let t = 0.5 * (a + b);
    (t, f(t))
}

/// Where `f` crosses zero between `lo` and `hi` (its signs differ there),
/// by halving.
fn cross_at(f: impl Fn(f64) -> f64, lo: f64, hi: f64) -> f64 {
    let positive_at_lo = f(lo) > 0.0;
    let (mut lo, mut hi) = (lo, hi);
    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        if mid <= lo || mid >= hi {
            break;
        }
        if (f(mid) > 0.0) == positive_at_lo {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// The parameter between `lo` and `hi` where the bend changes sides: where
/// d1 × d2 turns from along `reference` (at `lo`) to against it (at `hi`),
/// by halving.
fn refine(eval: &dyn Fn(f64) -> Derivatives, lo: f64, hi: f64, reference: Vec3) -> f64 {
    let side = |t: f64| {
        let d = eval(t);
        dot(cross(d[1], d[2]), reference)
    };
    let (mut lo, mut hi) = (lo, hi);
    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        if mid <= lo || mid >= hi {
            break;
        }
        let s = side(mid);
        if s == 0.0 {
            return mid;
        }
        if s > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

fn lift(p: [f64; 2]) -> Vec3 {
    [p[0], p[1], 0.0]
}

/// A sketch curve's comb in sketch coordinates (z = 0): none for a line.
pub fn sketch_curve_comb(curve: &Curve2, teeth: usize) -> Comb {
    if let Curve2::Line { .. } = curve {
        return Comb::default();
    }
    Bendable::of_sketch_curve(curve).comb(teeth)
}

/// A 3D B-spline's derivatives, as two plane NURBS of the same weights and
/// knots (x and y, then z): a rational curve's coordinates are each their
/// own sum over the same weight function.
struct Spline3 {
    xy: Nurbs,
    z: Nurbs,
}

impl Spline3 {
    fn new(degree: u32, poles: &[[f64; 3]], weights: &[f64], knots: &[f64]) -> Option<Self> {
        let degree = degree as usize;
        if degree == 0 || poles.len() <= degree || knots.len() != poles.len() + degree + 1 {
            return None;
        }
        let make = |control: Vec<[f64; 2]>| Nurbs {
            degree,
            control,
            weights: weights.to_vec(),
            knots: knots.to_vec(),
        };
        Some(Self {
            xy: make(poles.iter().map(|p| [p[0], p[1]]).collect()),
            z: make(poles.iter().map(|p| [p[2], 0.0]).collect()),
        })
    }

    fn eval(&self, t: f64) -> Derivatives {
        let xy = self.xy.eval(t);
        let z = self.z.eval(t);
        std::array::from_fn(|k| [xy[k][0], xy[k][1], z[k][0]])
    }
}

/// The comb of an edge's curve, in the curve's coordinates: none for a
/// point, an empty one for a line.
pub fn curve3_comb(curve: &Curve3, teeth: usize) -> Option<Comb> {
    match curve {
        Curve3::Point(_) => None,
        Curve3::Line { .. } => Some(Comb::default()),
        _ => Bendable::of_curve3(curve).map(|curve| curve.comb(teeth)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    #[test]
    fn a_circle_has_teeth_of_one_length_outside_it() {
        let circle = Curve2::Circle {
            center: [3.0, -2.0],
            radius: 8.0,
            start: 0.0,
        };
        let comb = sketch_curve_comb(&circle, 36);
        assert_eq!(comb.teeth.len(), 36);
        assert!(comb.closed);
        assert!(comb.inflections.is_empty(), "{:?}", comb.inflections);
        for tooth in &comb.teeth {
            assert!(close(tooth.curvature, 1.0 / 8.0, 1e-9), "{tooth:?}");
            assert!(close(tooth.length(40.0), 5.0, 1e-9));
            // Outward: the tip is 8 + 5 from the centre.
            assert!(close(
                distance(tooth.tip(40.0), [3.0, -2.0, 0.0]),
                13.0,
                1e-9
            ));
        }
        // Equally far apart along it.
        let gaps: Vec<f64> = comb
            .teeth
            .windows(2)
            .map(|w| distance(w[0].point, w[1].point))
            .collect();
        for gap in &gaps {
            assert!(close(*gap, gaps[0], 1e-3), "{gaps:?}");
        }
    }

    #[test]
    fn a_line_has_no_comb() {
        let line = Curve2::Line {
            a: [0.0, 0.0],
            b: [10.0, 5.0],
        };
        let comb = sketch_curve_comb(&line, 20);
        assert!(comb.is_straight());
        assert!(comb.inflections.is_empty());
        // Nor a spline whose control points lie on a line.
        let straight = Curve2::Nurbs(Nurbs {
            degree: 3,
            control: vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0], [3.0, 3.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        });
        assert!(sketch_curve_comb(&straight, 20).is_straight());
        assert_eq!(
            curve3_comb(
                &Curve3::Line {
                    start: [0.0; 3],
                    end: [1.0, 2.0, 3.0]
                },
                20
            ),
            Some(Comb::default())
        );
    }

    /// The cubic Bezier (0, 0), (1, 1), (2, −1), (3, 0): x′ = 3 and
    /// x′y″ − y′x″ = 54 (2t − 1), so it bends one way before t = 0.5 and
    /// the other way after.
    fn s_curve() -> Nurbs {
        Nurbs {
            degree: 3,
            control: vec![[0.0, 0.0], [1.0, 1.0], [2.0, -1.0], [3.0, 0.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        }
    }

    #[test]
    fn an_s_curve_has_one_inflection_where_its_bend_changes_sides() {
        let comb = sketch_curve_comb(&Curve2::Nurbs(s_curve()), 40);
        assert_eq!(comb.inflections.len(), 1, "{:?}", comb.inflections);
        let inflection = comb.inflections[0];
        assert!(close(inflection.t, 0.5, 1e-9), "{inflection:?}");
        assert!(
            distance(inflection.point, [1.5, 0.0, 0.0]) < 1e-9,
            "{inflection:?}"
        );
        // The teeth stand on the outer side: above the curve where it bends
        // down (before the inflection, y″ < 0), below it after.
        let first = comb.teeth.first().unwrap();
        let last = comb.teeth.last().unwrap();
        assert!(
            first.normal[1] > 0.0 && last.normal[1] < 0.0,
            "{first:?} {last:?}"
        );
        // Curvature at t = 0: |x′y″ − y′x″| / |d1|³ = 54 / (3² + 3²)^1.5.
        assert!(
            close(first.curvature, 54.0 / 18f64.powf(1.5), 1e-9),
            "{first:?}"
        );
    }

    #[test]
    fn an_edge_s_curve_in_space_and_a_circle_edge() {
        // The S curve stood up in the XZ plane, as an edge's B-spline.
        let s = s_curve();
        let poles: Vec<[f64; 3]> = s.control.iter().map(|p| [p[0], 5.0, p[1]]).collect();
        let edge = Curve3::BSpline {
            degree: 3,
            poles,
            weights: Vec::new(),
            knots: s.knots.clone(),
        };
        let comb = curve3_comb(&edge, 30).unwrap();
        assert!(!comb.closed);
        assert_eq!(comb.teeth.len(), 30);
        assert_eq!(comb.inflections.len(), 1);
        assert!(close(comb.inflections[0].t, 0.5, 1e-9));
        assert!(distance(comb.inflections[0].point, [1.5, 5.0, 0.0]) < 1e-9);
        // A circle edge of radius 4 tilted out of the XY plane.
        let circle = Curve3::Conic {
            center: [1.0, 2.0, 3.0],
            normal: [0.0, 0.6, 0.8],
            x_axis: [1.0, 0.0, 0.0],
            major: 4.0,
            minor: 4.0,
            start: 0.0,
            end: 0.0,
            closed: true,
        };
        let comb = curve3_comb(&circle, 24).unwrap();
        assert!(comb.closed);
        assert!(comb.inflections.is_empty());
        for tooth in &comb.teeth {
            assert!(close(tooth.length(10.0), 2.5, 1e-9), "{tooth:?}");
            assert!(close(distance(tooth.tip(10.0), [1.0, 2.0, 3.0]), 6.5, 1e-9));
        }
    }

    #[test]
    fn a_helix_bends_one_way_all_along() {
        let helix = Curve3::Helix {
            center: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            radius: 5.0,
            pitch: 2.0,
            start: 0.0,
            end: 4.0 * std::f64::consts::PI,
        };
        let comb = curve3_comb(&helix, 20).unwrap();
        assert!(comb.inflections.is_empty());
        // κ = r / (r² + c²), c the rise per radian.
        let c = 2.0 / std::f64::consts::TAU;
        for tooth in &comb.teeth {
            assert!(
                close(tooth.curvature, 5.0 / (25.0 + c * c), 1e-9),
                "{tooth:?}"
            );
        }
    }

    #[test]
    fn the_auto_scale_makes_the_longest_tooth_a_quarter_of_the_box() {
        let circle = Curve2::Circle {
            center: [0.0, 0.0],
            radius: 10.0,
            start: 0.0,
        };
        let comb = sketch_curve_comb(&circle, 4);
        // Teeth at the four quarter points: a 20 × 20 box.
        let scale_by = auto_scale([&comb], 1.0);
        let diagonal = 20.0 * std::f64::consts::SQRT_2;
        assert!(close(comb.teeth[0].length(scale_by), diagonal / 4.0, 1e-9));
        assert!(close(auto_scale([&comb], 2.0), 2.0 * scale_by, 1e-12));
        assert_eq!(auto_scale([&Comb::default()], 1.0), 0.0);
    }

    #[test]
    fn a_moved_comb_keeps_its_curvatures() {
        let comb = sketch_curve_comb(&Curve2::Nurbs(s_curve()), 10);
        // Into a frame with x along Y and y along Z, at (0, 0, 7).
        let moved = comb.moved(|p| [0.0, p[0], p[1] + 7.0], |v| [0.0, v[0], v[1]]);
        assert_eq!(moved.teeth.len(), comb.teeth.len());
        assert_eq!(moved.teeth[3].curvature, comb.teeth[3].curvature);
        assert!(distance(moved.inflections[0].point, [0.0, 1.5, 7.0]) < 1e-9);
        assert!(close(norm(moved.teeth[0].normal), 1.0, 1e-12));
    }

    // mitcad#3636: the tightest bend, the radius limit and Read Radius.

    /// y = x² for x from −1 to 1 as a quadratic Bezier: x = 2t − 1; its
    /// curvature 2 / (1 + 4x²)^1.5 is largest at the vertex, t = 0.5.
    fn parabola() -> Curve2 {
        Curve2::Nurbs(Nurbs {
            degree: 2,
            control: vec![[-1.0, 1.0], [0.0, -1.0], [1.0, 1.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        })
    }

    /// The largest curvature of a dense walk, for comparison.
    fn brute_most(curve: &Bendable) -> f64 {
        let (t0, t1) = curve.domain;
        (0..=100_000)
            .map(|k| curve.curvature(t0 + (t1 - t0) * k as f64 / 100_000.0))
            .fold(0.0, f64::max)
    }

    #[test]
    fn the_tightest_bend_is_refined_whatever_the_density() {
        let curve = parabola();
        // Four teeth stand nowhere near the vertex.
        let sparse = sketch_curve_comb(&curve, 4);
        let dense = sketch_curve_comb(&curve, 999);
        let tightest = sparse.tightest.expect("a bend");
        assert!(close(tightest.t, 0.5, 1e-9), "{tightest:?}");
        assert!(close(tightest.radius(), 0.5, 1e-9), "{tightest:?}");
        assert!(distance(tightest.point, [0.0, 0.0, 0.0]) < 1e-9);
        assert_eq!(sparse.tightest, dense.tightest);
        assert_eq!(sparse.max_curvature, tightest.curvature);
        assert!(sparse.teeth.iter().all(|t| t.curvature < 1.9), "{sparse:?}");
    }

    #[test]
    fn the_tightest_bend_at_an_end_a_seam_and_on_a_circle() {
        // y = x² from x = 0 to 1: tightest at its start.
        let half = Curve2::Nurbs(Nurbs {
            degree: 2,
            control: vec![[0.0, 0.0], [0.5, 0.0], [1.0, 1.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        });
        let at_end = Bendable::of_sketch_curve(&half).tightest().unwrap();
        assert_eq!(at_end.t, 0.0);
        assert!(close(at_end.curvature, 2.0, 1e-9), "{at_end:?}");
        // An ellipse 8 × 4 bends most at its major axis' ends, t = 0 (its
        // seam) and t = π: the first of the two.
        let ellipse = Curve2::Ellipse {
            center: [0.0, 0.0],
            major: 4.0,
            minor: 2.0,
            rotation: 0.0,
        };
        let seam = Bendable::of_sketch_curve(&ellipse).tightest().unwrap();
        assert!(close(seam.t, 0.0, 1e-9), "{seam:?}");
        assert!(close(seam.radius(), 1.0, 1e-9), "{seam:?}");
        // A circle: one radius all along, the first place taken.
        let circle = Curve2::Circle {
            center: [3.0, -2.0],
            radius: 8.0,
            start: 0.0,
        };
        let round = Bendable::of_sketch_curve(&circle).tightest().unwrap();
        assert_eq!(round.t, 0.0);
        assert!(close(round.radius(), 8.0, 1e-9));
        // A straight curve has none.
        let line = Curve3::Line {
            start: [0.0; 3],
            end: [3.0, 4.0, 0.0],
        };
        assert_eq!(Bendable::of_curve3(&line).unwrap().tightest(), None);
    }

    #[test]
    fn the_tightest_bend_reads_knots_from_either_side() {
        // A quadratic spline straight on its first span (three points on a
        // line) and bent on its second: the curvature jumps at the knot.
        let kinked = Curve2::Nurbs(Nurbs {
            degree: 2,
            control: vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [2.5, 1.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0],
        });
        let s = Curve2::Nurbs(s_curve());
        for curve in [&kinked, &s, &parabola()] {
            let bendable = Bendable::of_sketch_curve(curve);
            let tightest = bendable.tightest().unwrap();
            assert!(
                tightest.curvature >= brute_most(&bendable) * (1.0 - 1e-7),
                "{curve:?}: {tightest:?}"
            );
        }
        // The helix's own radius and pitch.
        let helix = Curve3::Helix {
            center: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            radius: 5.0,
            pitch: 2.0,
            start: 0.0,
            end: 4.0 * std::f64::consts::PI,
        };
        let c = 2.0 / std::f64::consts::TAU;
        let tightest = Bendable::of_curve3(&helix).unwrap().tightest().unwrap();
        assert!(close(tightest.curvature, 5.0 / (25.0 + c * c), 1e-12));
    }

    #[test]
    fn a_radius_limit_marks_the_portions_under_it_with_refined_ends() {
        let curve = parabola();
        let bendable = Bendable::of_sketch_curve(&curve);
        // Radius under 0.6 where 2 / (1 + 4x²)^1.5 > 1/0.6.
        let x = ((1.2f64).powf(2.0 / 3.0) - 1.0).sqrt() / 2.0;
        let under = bendable.under(0.6);
        assert_eq!(under.len(), 1, "{under:?}");
        assert!(close(under[0].start, 0.5 - x / 2.0, 1e-9), "{under:?}");
        assert!(close(under[0].end, 0.5 + x / 2.0, 1e-9), "{under:?}");
        assert!(under[0].points.len() >= 3);
        // Equal to the smallest radius: nothing is under it.
        assert!(bendable.under(0.5).is_empty());
        // The comb's teeth there are marked, whatever their number.
        let mut comb = bendable.comb(3);
        comb.limit_by(&bendable, 0.6);
        assert_eq!(comb.under, under);
        assert_eq!(
            comb.teeth.iter().map(|t| t.under).collect::<Vec<_>>(),
            [false, true, false]
        );
        // A circle of radius 8: a limit of 8 marks nothing, a hair more
        // all of it.
        let circle = Curve2::Circle {
            center: [0.0, 0.0],
            radius: 8.0,
            start: 0.0,
        };
        let round = Bendable::of_sketch_curve(&circle);
        assert!(round.under(8.0).is_empty());
        let all = round.under(8.000_001);
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].start, all[0].end), round.domain);
    }

    #[test]
    fn a_short_bump_under_the_limit_is_found_without_a_tooth_on_it() {
        // y = h·exp(−(t/σ)²): a bump 0.02 wide whose peak curvature is
        // 2h/σ² = 0.5, flat elsewhere; no walk place on its top.
        let (h, sigma) = (1e-4, 0.02);
        let eval = move |t: f64| {
            let u = t / sigma;
            let e = h * (-u * u).exp();
            [
                [t, e, 0.0],
                [1.0, e * (-2.0 * u / sigma), 0.0],
                [0.0, e * ((4.0 * u * u - 2.0) / (sigma * sigma)), 0.0],
            ]
        };
        let bump = Bendable::new(eval, (-1.0, 1.003), false, Vec::new());
        let tightest = bump.tightest().unwrap();
        assert!(close(tightest.curvature, 0.5, 1e-6), "{tightest:?}");
        // Radius under 2.5: curvature over 0.4, on the bump alone.
        let under = bump.under(2.5);
        assert_eq!(under.len(), 1, "{under:?}");
        let portion = &under[0];
        assert!(portion.end - portion.start < 0.02, "{portion:?}");
        assert!(portion.start < 0.0 && portion.end > 0.0, "{portion:?}");
        for end in [portion.start, portion.end] {
            assert!(close(bump.curvature(end), 0.4, 1e-6), "{end}");
        }
        // Two teeth, both at the ends: none under, the portion still is.
        let mut comb = bump.comb(2);
        comb.limit_by(&bump, 2.5);
        assert!(comb.teeth.iter().all(|t| !t.under));
        assert_eq!(comb.under.len(), 1);
    }

    #[test]
    fn opposite_bends_of_the_same_radius_are_alike() {
        // The S curve is symmetric through its middle: whatever is under a
        // limit on one bend is under it on the other.
        let s = Curve2::Nurbs(s_curve());
        let bendable = Bendable::of_sketch_curve(&s);
        let most = bendable.tightest().unwrap().curvature;
        let under = bendable.under(1.0 / (0.8 * most));
        assert_eq!(under.len(), 2, "{under:?}");
        assert!(close(under[0].start, 1.0 - under[1].end, 1e-9), "{under:?}");
        assert!(close(under[0].end, 1.0 - under[1].start, 1e-9), "{under:?}");
    }

    #[test]
    fn read_radius_bent_straight_and_undefined() {
        let circle = Curve2::Circle {
            center: [3.0, -2.0],
            radius: 8.0,
            start: 0.0,
        };
        let round = Bendable::of_sketch_curve(&circle);
        // Clicked beside the circle's point at angle 0.
        let t = round.nearest([12.0, -2.0, 0.0]);
        assert!(
            close(t, 0.0, 1e-9) || close(t, std::f64::consts::TAU, 1e-9),
            "{t}"
        );
        let reading = round.reading(std::f64::consts::FRAC_PI_2);
        assert!(distance(reading.point, [3.0, 6.0, 0.0]) < 1e-9);
        match reading.bend {
            ReadBend::Bent {
                curvature,
                center,
                axis,
            } => {
                assert!(close(curvature, 1.0 / 8.0, 1e-12));
                assert!(distance(center, [3.0, -2.0, 0.0]) < 1e-9, "{center:?}");
                assert!(distance(axis, [0.0, 0.0, 1.0]) < 1e-12, "{axis:?}");
            }
            other => panic!("{other:?}"),
        }
        // A line: straight, an infinite radius.
        let line = Curve3::Line {
            start: [0.0; 3],
            end: [3.0, 4.0, 0.0],
        };
        let line = Bendable::of_curve3(&line).unwrap();
        assert_eq!(line.reading(0.3).bend, ReadBend::Straight);
        // The S curve's inflection: straight there.
        let s = Curve2::Nurbs(s_curve());
        assert_eq!(
            Bendable::of_sketch_curve(&s).reading(0.5).bend,
            ReadBend::Straight
        );
        // A spline whose first two control points coincide stands still at
        // its start: no curvature can be told there.
        let still = Curve2::Nurbs(Nurbs {
            degree: 3,
            control: vec![[0.0, 0.0], [0.0, 0.0], [1.0, 1.0], [2.0, 0.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        });
        let reading = Bendable::of_sketch_curve(&still).reading(0.0);
        assert_eq!(reading.bend, ReadBend::Undefined);
        assert_eq!(reading.tangent, None);
    }

    #[test]
    fn a_curve_that_stands_still_has_undefined_curvature() {
        // mitcad#3702: Measure's Smallest radius of curvature is
        // unavailable where the curve stands still, at an end or at a knot.
        let at_start = Curve2::Nurbs(Nurbs {
            degree: 3,
            control: vec![[0.0, 0.0], [0.0, 0.0], [1.0, 1.0], [2.0, 0.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        });
        let comb = sketch_curve_comb(&at_start, 20);
        assert!(comb.undefined, "{comb:?}");
        assert!(Bendable::of_sketch_curve(&at_start).undefined());
        // A quadratic with its middle control point doubled stands still
        // at its inner knot.
        let at_knot = Curve2::Nurbs(Nurbs {
            degree: 2,
            control: vec![[0.0, 0.0], [1.0, 1.0], [1.0, 1.0], [2.0, 0.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0],
        });
        assert!(Bendable::of_sketch_curve(&at_knot).undefined());
        // Curves that move all along are defined, bent or straight.
        for defined in [
            Curve2::Nurbs(s_curve()),
            parabola(),
            Curve2::Circle {
                center: [0.0, 0.0],
                radius: 4.0,
                start: 0.0,
            },
        ] {
            let comb = sketch_curve_comb(&defined, 20);
            assert!(!comb.undefined, "{defined:?}");
            assert!(comb.tightest.is_some());
        }
        let straight = Curve2::Nurbs(Nurbs {
            degree: 3,
            control: vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0], [3.0, 3.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        });
        let comb = sketch_curve_comb(&straight, 20);
        assert!(comb.is_straight() && !comb.undefined, "{comb:?}");
    }

    #[test]
    fn a_placed_curve_keeps_its_bends() {
        let curve = parabola();
        let placed = Bendable::of_sketch_curve(&curve)
            .placed(|p| [p[2] + 5.0, p[0], p[1]], |v| [v[2], v[0], v[1]]);
        let tightest = placed.tightest().unwrap();
        assert!(close(tightest.radius(), 0.5, 1e-9));
        assert!(distance(tightest.point, [5.0, 0.0, 0.0]) < 1e-9);
    }
}
