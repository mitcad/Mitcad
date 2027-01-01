// SPDX-License-Identifier: MIT
//! The offset of a chain of curves (mitcad#4730: moved here from the
//! sketch): each curve offset by a distance to one side, with the corners
//! where the chain turns away from that side rounded (or run on sharp to
//! where the offsets cross), those where it turns toward it trimmed, and
//! what vanishes at the distance left out. Lines and arcs offset exactly;
//! an ellipse or a spline becomes a C1 cubic B-spline through Hermite
//! pieces of the exact offset curve, within [`TOLERANCE`]. The sketch's
//! offsets (`mitcad_sketch::offset`) keep their records, constraints and
//! ids around these computations.

use super::geometry::{
    Curve2, Nurbs, P2, add, angle_after, cross, dist, dot, norm, perp, scale, sub, unit,
};
use super::intersect::intersections;

/// The largest distance between a spline offset and the exact offset
/// curve, millimetres.
pub const TOLERANCE: f64 = 1e-4;

/// The most pieces a spline offset is made of.
const MAX_PIECES: usize = 512;

/// One source curve in chain direction, offset by `d` to its right; or a
/// part of one between the places where its offset folds over
/// (mitcad#1938, [`split_folds`]). Opaque outside this module: the
/// sketch only hands pieces from [`pieces_of`] to [`join_kind`] and
/// [`chain_size`].
#[derive(Debug, Clone)]
pub struct Piece {
    curve: Curve2,
    forward: bool,
    /// Signed distance along the source curve's left normal.
    left: f64,
    /// The source parameters it runs over, lower first: the curve's whole
    /// domain, or a part of it.
    span: (f64, f64),
    /// A part of a source curve (mitcad#1938): its offset may meet another
    /// part's where the two cross away from their ends.
    part: bool,
    /// A part whose offset folds over (the distance passes its radius of
    /// curvature on that side): it vanishes.
    folded: bool,
    /// The offset of a spline or an ellipse that runs on straight along
    /// its end tangents past its ends (mitcad#3977: a derived offset with
    /// sharp outer corners, the sketch's `SketchOffset::sharp`); chain parameters
    /// below 0 and above 1 lie on those straight runs.
    run_on: bool,
}

impl Piece {
    /// The source parameter at chain parameter `u` in [0, 1].
    fn t(&self, u: f64) -> f64 {
        let (lo, hi) = self.span;
        if self.forward {
            lo + u * (hi - lo)
        } else {
            hi - u * (hi - lo)
        }
    }

    /// The exact offset point and its derivative by `u`; past the ends of a
    /// piece that runs on ([`Piece::run_on`]), on the straight run along
    /// the end tangent.
    fn eval(&self, u: f64) -> (P2, P2) {
        if self.run_on && !(0.0..=1.0).contains(&u) {
            let end = if u < 0.0 { 0.0 } else { 1.0 };
            let (q, dq) = self.exact(end);
            return (add(q, scale(dq, u - end)), dq);
        }
        self.exact(u)
    }

    /// The exact offset point and its derivative by `u`.
    fn exact(&self, u: f64) -> (P2, P2) {
        let (lo, hi) = self.span;
        let dt = if self.forward { hi - lo } else { lo - hi };
        let [c, d1, d2] = self.curve.eval(self.t(u));
        let speed = norm(d1);
        let n = scale(perp(d1), 1.0 / speed);
        let dn = sub(
            scale(perp(d2), 1.0 / speed),
            scale(perp(d1), dot(d1, d2) / (speed * speed * speed)),
        );
        (
            add(c, scale(n, self.left)),
            scale(add(d1, scale(dn, self.left)), dt),
        )
    }

    /// The source point and the chain's unit tangent there.
    fn source(&self, u: f64) -> (P2, P2) {
        let [c, d1, _] = self.curve.eval(self.t(u));
        (c, unit(if self.forward { d1 } else { scale(d1, -1.0) }))
    }

    fn is_line(&self) -> bool {
        matches!(self.curve, Curve2::Line { .. })
    }

    fn is_arc(&self) -> bool {
        matches!(self.curve, Curve2::Arc { .. })
    }

    /// An arc's offset radius: its radius less the distance toward its
    /// centre (the left of its own counter-clockwise direction).
    fn offset_radius(&self) -> Option<f64> {
        match self.curve {
            Curve2::Arc { radius, .. } => Some(radius - self.left),
            _ => None,
        }
    }

    /// Whether its offset may run on past its ends to meet a neighbour's: a
    /// line along itself, an arc round its circle, a piece that runs on
    /// along its end tangents ([`Piece::run_on`]).
    fn extends(&self) -> bool {
        self.run_on || matches!(self.curve, Curve2::Line { .. } | Curve2::Arc { .. })
    }

    /// About the length of its offset on chain parameters `[u0, u1]`.
    fn length(&self, u0: f64, u1: f64) -> f64 {
        let steps = if self.is_line() { 1 } else { 8 };
        (0..steps)
            .map(|k| {
                let at = |k: usize| u0 + (u1 - u0) * k as f64 / steps as f64;
                dist(self.eval(at(k)).0, self.eval(at(k + 1)).0)
            })
            .sum()
    }

    /// Fails where the offset folds over (the distance passes the radius of
    /// curvature on its side).
    fn check_fit(&self) -> Result<(), String> {
        if self.is_line() {
            return Ok(());
        }
        let (lo, hi) = self.span;
        for t in self.curve.sample_params(lo, hi) {
            if self.stretch(t) < FOLD {
                return Err(
                    "the offset is larger than a curve's radius of curvature on that side"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }

    /// How the offset's length runs against the source's at source
    /// parameter `t`: 1 less the distance times the curvature toward the
    /// offset's side. At zero or below the offset folds over (it runs
    /// backward).
    fn stretch(&self, t: f64) -> f64 {
        let [_, d1, d2] = self.curve.eval(t);
        let speed = norm(d1);
        let curvature = cross(d1, d2) / (speed * speed * speed);
        1.0 - self.left * curvature
    }

    /// The same source curve over source parameters `span`.
    fn over(&self, span: (f64, f64), folded: bool) -> Self {
        Self {
            curve: self.curve.clone(),
            forward: self.forward,
            left: self.left,
            span,
            part: true,
            folded,
            run_on: false,
        }
    }
}

/// Where the offset of a curve counts as folding over: its length runs
/// below this share of the source's ([`Piece::stretch`]).
const FOLD: f64 = 0.02;

/// Where a part of a curve that folds over ends (mitcad#1938): a little
/// past [`FOLD`], so that the parts on either side do not fold over.
const FOLD_EDGE: f64 = 0.03;

/// The stretches of a curve (not a line, an arc or a circle) whose offset
/// folds over (mitcad#1938), as source parameters, lower first: each a run
/// of [`Piece::stretch`] below [`FOLD_EDGE`] that dips below [`FOLD`].
fn fold_zones(piece: &Piece) -> Vec<(f64, f64)> {
    if piece.is_line()
        || piece.is_arc()
        || matches!(piece.curve, Curve2::Circle { .. })
        || piece.left == 0.0
    {
        return Vec::new();
    }
    let (lo, hi) = piece.span;
    // The curve's own samples, and a fine even spread: a tight bend of a
    // long curve is short.
    let mut ts = piece.curve.sample_params(lo, hi);
    ts.extend((0..=400).map(|k| lo + (hi - lo) * f64::from(k) / 400.0));
    ts.sort_by(f64::total_cmp);
    ts.dedup_by(|a, b| (*a - *b).abs() <= 1e-12 * (hi - lo));
    let g: Vec<f64> = ts.iter().map(|t| piece.stretch(*t)).collect();
    // Where the stretch crosses `FOLD_EDGE` between two samples.
    let edge = |a: f64, b: f64| {
        let (mut inside, mut outside) = if piece.stretch(a) < FOLD_EDGE {
            (a, b)
        } else {
            (b, a)
        };
        for _ in 0..60 {
            let mid = 0.5 * (inside + outside);
            if piece.stretch(mid) < FOLD_EDGE {
                inside = mid;
            } else {
                outside = mid;
            }
        }
        outside
    };
    let mut zones = Vec::new();
    let mut k = 0;
    while k < ts.len() {
        if g[k] >= FOLD_EDGE {
            k += 1;
            continue;
        }
        let first = k;
        let mut deepest = g[k];
        while k + 1 < ts.len() && g[k + 1] < FOLD_EDGE {
            k += 1;
            deepest = deepest.min(g[k]);
        }
        if deepest < FOLD {
            let start = if first == 0 {
                lo
            } else {
                edge(ts[first - 1], ts[first])
            };
            let end = if k + 1 == ts.len() {
                hi
            } else {
                edge(ts[k], ts[k + 1])
            };
            zones.push((start, end));
        }
        k += 1;
    }
    zones
}

/// The pieces of a chain with each curve whose offset folds over in places
/// (mitcad#1938) cut into parts: the stretches that fold over
/// ([`fold_zones`], [`Piece::folded`]: they vanish) and those between them,
/// in chain order, with the index of each one's source curve. The parts on
/// either side of a fold meet where their offsets cross ([`trim`]), as the
/// offsets of two curves on either side of one that vanishes do; what is
/// left of one curve is its one result, with a corner where its parts meet.
/// The one stretch left of a single closed curve is cut in two halves, so
/// that it can meet itself (also one that does not fold over but has a
/// corner where it closes, mitcad#6368).
fn split_folds(pieces: Vec<Piece>, single_closed: bool) -> (Vec<Piece>, Vec<usize>) {
    let mut out = Vec::with_capacity(pieces.len());
    let mut owner = Vec::with_capacity(pieces.len());
    for (i, piece) in pieces.into_iter().enumerate() {
        let zones = fold_zones(&piece);
        if zones.is_empty() && !single_closed {
            out.push(piece);
            owner.push(i);
            continue;
        }
        let (lo, hi) = piece.span;
        let tiny = 1e-9 * (hi - lo);
        let mut spans: Vec<((f64, f64), bool)> = Vec::new();
        let mut at = lo;
        for (start, end) in zones {
            if start - at > tiny {
                spans.push(((at, start), false));
            }
            spans.push(((start.max(at), end), true));
            at = end;
        }
        if hi - at > tiny {
            spans.push(((at, hi), false));
        }
        let good: Vec<usize> = (0..spans.len()).filter(|k| !spans[*k].1).collect();
        if single_closed && let [only] = good.as_slice() {
            let ((a, b), _) = spans[*only];
            let mid = 0.5 * (a + b);
            spans.splice(*only..=*only, [((a, mid), false), ((mid, b), false)]);
        }
        if !piece.forward {
            spans.reverse();
        }
        for (span, folded) in spans {
            out.push(piece.over(span, folded));
            owner.push(i);
        }
    }
    (out, owner)
}

// Offsets of curves an offset made (mitcad#6368).

/// A spline an offset made turns by more than this (radians) at a triple
/// knot, or where it closes: a corner there (mitcad#6368).
const CORNER: f64 = 1e-4;

/// The fewest double knots each stretch of a spline an offset made has
/// between its corners ([`adaptive_knots`] starts with four pieces).
const MADE_KNOTS: usize = 3;

/// The parts between the corners of a spline an offset made where its
/// source folds over ([`Made::Spline`], mitcad#1938), each a spline of its
/// own over its share of the parameters, for an offset of that offset
/// (mitcad#6368): the offsets of the curves on either side of a corner
/// leave a gap or cross, as those of two curves of a chain do. One part
/// for a closed one whose only corner is where it closes. None for every
/// other spline: one that has no corner, and one no offset made (told by
/// its knots: cubic, not rational, double and triple inner knots only, a
/// triple one at least, and between those the double ones of the pieces
/// that approximate an offset).
fn made_parts(n: &Nurbs) -> Option<Vec<Nurbs>> {
    if n.degree != 3 || !n.weights.is_empty() || n.control.len() < 4 {
        return None;
    }
    let inner = n.knots.get(4..n.knots.len().checked_sub(4)?)?;
    // Where each triple knot starts in `knots`, and the double ones since
    // the last.
    let mut triples: Vec<usize> = Vec::new();
    let mut doubles = 0;
    let mut k = 0;
    while k < inner.len() {
        let run = inner[k..].iter().take_while(|x| **x == inner[k]).count();
        match run {
            2 => doubles += 1,
            3 if doubles >= MADE_KNOTS => {
                triples.push(k + 4);
                doubles = 0;
            }
            _ => return None,
        }
        k += run;
    }
    if triples.is_empty() || doubles < MADE_KNOTS {
        return None;
    }
    let turns = |a: P2, b: P2| cross(a, b).atan2(dot(a, b)).abs() > CORNER;
    let c = &n.control;
    // The curve passes through the control point before a triple knot's
    // second one.
    let cuts: Vec<usize> = triples
        .into_iter()
        .filter(|&i| turns(sub(c[i - 1], c[i - 2]), sub(c[i], c[i - 1])))
        .collect();
    let last = c.len() - 1;
    let closes = n.is_closed() && turns(sub(c[last], c[last - 1]), sub(c[1], c[0]));
    if cuts.is_empty() && !closes {
        return None;
    }
    let bounds: Vec<Option<usize>> = std::iter::once(None)
        .chain(cuts.into_iter().map(Some))
        .chain(std::iter::once(None))
        .collect();
    let part = |w: &[Option<usize>]| {
        let (from, to) = (w[0], w[1]);
        let mut knots = Vec::new();
        if let Some(i) = from {
            knots.extend([n.knots[i]; 4]);
        }
        knots.extend(&n.knots[from.map_or(0, |i| i + 3)..to.unwrap_or(n.knots.len())]);
        if let Some(i) = to {
            knots.extend([n.knots[i]; 4]);
        }
        Nurbs {
            degree: 3,
            control: c[from.map_or(0, |i| i - 1)..=to.map_or(last, |i| i - 1)].to_vec(),
            weights: Vec::new(),
            knots,
        }
    };
    Some(bounds.windows(2).map(part).collect())
}

/// The pieces of a chain with each curve an offset made cut at its corners
/// ([`made_parts`], mitcad#6368), in chain order, with the index of each
/// one's source curve, and whether any was cut (or has a corner where it
/// closes).
fn split_corners(pieces: Vec<Piece>) -> (Vec<Piece>, Vec<usize>, bool) {
    let mut out = Vec::with_capacity(pieces.len());
    let mut owner = Vec::with_capacity(pieces.len());
    let mut cut = false;
    for (i, piece) in pieces.into_iter().enumerate() {
        let parts = match &piece.curve {
            Curve2::Nurbs(n) => made_parts(n),
            _ => None,
        };
        let Some(mut parts) = parts else {
            out.push(piece);
            owner.push(i);
            continue;
        };
        cut = true;
        if !piece.forward {
            parts.reverse();
        }
        for part in parts {
            out.push(Piece {
                span: part.domain(),
                curve: Curve2::Nurbs(part),
                part: true,
                ..piece.clone()
            });
            owner.push(i);
        }
    }
    (out, owner, cut)
}

/// How the offsets of two curves meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Join {
    /// They meet already (a smooth join).
    Shared,
    /// They cross: both are trimmed there.
    Trim,
    /// They leave a gap: a round arc about the corner closes it.
    Round,
}

/// The computed offset of one source curve.
#[derive(Debug, Clone, PartialEq)]
pub enum Made {
    Line(P2, P2),
    /// Counter-clockwise from `start` to `end` about `center`.
    Arc {
        center: P2,
        start: P2,
        end: P2,
    },
    Circle {
        center: P2,
        radius: f64,
    },
    /// A cubic B-spline with double interior knots (C1): `knots` are the
    /// distinct ones on [0, 1], two control points per knot. A knot listed
    /// twice in a row is a corner (mitcad#1938: where the parts of a curve
    /// on either side of a fold meet): a triple knot with one control
    /// point, the corner.
    Spline {
        knots: Vec<f64>,
        control: Vec<P2>,
    },
}

/// A derived offset computed: one curve per source curve that does not
/// vanish, in chain order, with its start and end in chain direction, the
/// position of the curve after each along its outline (`next`: the next
/// one, the first after the last of a closed chain, or across a split,
/// mitcad#1244; None at an open chain's end), the joins' kinds (after each
/// curve that has one after it) and round corner arcs (by join), the
/// indices of the source curves that have no curve of their own
/// (mitcad#1234), and of those the ones whose offset runs on along
/// another's, with that other (mitcad#1244), and the ones left out as a
/// part too small for the distance (mitcad#1246). The joins follow the
/// links in the order of the curves that have one ([`linked`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Computed {
    pub made: Vec<Made>,
    pub ends: Vec<(P2, P2)>,
    pub next: Vec<Option<usize>>,
    pub joins: Vec<Join>,
    pub corners: Vec<(usize, Made)>,
    pub closed: bool,
    pub dropped: Vec<usize>,
    pub merged: Vec<(usize, usize)>,
    pub left: Vec<usize>,
    /// The source parameters each curve's offset runs over (mitcad#2278):
    /// per curve, each part of it in chain order as the index of its source
    /// curve and the source parameters at the part's start and end in chain
    /// direction (the curve's whole domain, or what is left of it where it
    /// is cut, or between the stretches that fold over).
    pub spans: Vec<Vec<(usize, f64, f64)>>,
}

/// Each position of a curve that has one after it along its outline, with
/// that one's (`next`, [`Computed::next`]): in order, as the joins are.
pub fn linked(next: &[Option<usize>]) -> Vec<(usize, usize)> {
    next.iter()
        .enumerate()
        .filter_map(|(j, after)| Some((j, (*after)?)))
        .collect()
}

/// What a recomputation keeps from when the offset was made.
pub struct Structure {
    /// The distinct knots of each spline result (None for other curves).
    pub knots: Vec<Option<Vec<f64>>>,
    pub joins: Vec<Join>,
    /// The indices of the source curves that vanish.
    pub dropped: Vec<usize>,
    /// The position of the result after each (the sketch's
    /// `SketchOffset::links`).
    pub next: Vec<Option<usize>>,
}

/// How near zero, relative to the chain's size, an arc's offset radius or
/// the length of a curve's offset counts as nothing: the curve vanishes
/// (mitcad#1234).
const VANISH: f64 = 1e-7;

/// Why the offset of a chain cannot leave out what vanishes (mitcad#1234),
/// by the indices of the source curves.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Vanish {
    /// Every curve vanishes.
    All,
    /// Every curve of a closed chain but one vanishes.
    Alone(usize),
    /// The curves `between` vanish, and the offsets of those on either
    /// side do not meet (parallel lines).
    Apart {
        before: usize,
        after: usize,
        between: Vec<usize>,
    },
    /// The offsets of two neighbours do not meet at their corner.
    NoCorner(usize, usize),
    /// A curve's offset folds over and what is left of it would not be
    /// clear of the others: the distance is larger than its radius of
    /// curvature on that side.
    Folds(usize),
    /// The outline still crosses itself after it was split where its
    /// offsets cross (mitcad#1246).
    Tangled,
}

impl Vanish {
    fn message(&self, name: &dyn Fn(usize) -> String) -> String {
        match self {
            Self::All => "every curve of the chain vanishes at this distance".to_owned(),
            Self::Alone(i) => format!(
                "every curve of the chain but {} vanishes at this distance",
                name(*i)
            ),
            Self::Apart {
                before,
                after,
                between,
            } => format!(
                "{} {} at this distance, and the offsets of {} and {} on either side do not \
                 meet",
                listed(&between.iter().map(|i| name(*i)).collect::<Vec<_>>()),
                if between.len() == 1 {
                    "vanishes"
                } else {
                    "vanish"
                },
                name(*before),
                name(*after)
            ),
            Self::NoCorner(a, b) => format!(
                "the offsets of {} and {} do not meet at their corner",
                name(*a),
                name(*b)
            ),
            Self::Folds(i) => format!(
                "the offset is larger than {}'s radius of curvature on that side",
                name(*i)
            ),
            Self::Tangled => {
                "the offset's outline crosses itself where it cannot be trimmed at this distance"
                    .to_owned()
            }
        }
    }
}

/// `c2`, `c2 and c4`, `c2, c4 and c6`.
pub fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A chain's offset with what vanishes left out: the kept curves' indices
/// in chain order, the position (in `kept`) of the curve after each along
/// its outline (None at an open chain's end), each curve's range of chain
/// parameters, the join after each kept curve that has one after it, the
/// curves whose offset runs on along another's, with that other
/// (mitcad#1244), the arcs whose offset runs round its whole circle and the
/// curves left out as a part too small for the distance (mitcad#1246).
struct Trimmed {
    kept: Vec<usize>,
    next: Vec<Option<usize>>,
    range: Vec<(f64, f64)>,
    joins: Vec<Join>,
    merged: Vec<(usize, usize)>,
    whole: Vec<usize>,
    left: Vec<usize>,
}

/// Two kept curves that follow each other along an outline, and the
/// curves that vanished between them.
#[derive(Debug, Clone)]
struct Link {
    from: usize,
    to: usize,
    passed: Vec<usize>,
}

impl Link {
    /// Whether the two curves are neighbours in a chain of `n` (they share
    /// their corner).
    fn adjacent(&self, n: usize) -> bool {
        self.passed.is_empty() && (self.from + 1) % n == self.to
    }
}

/// The first kept curve after `i` along `after` (the chain's order, or its
/// links across a split), and the curves passed on the way; None at an
/// open chain's end.
fn following(after: &[Option<usize>], kept: &[bool], i: usize) -> Option<(usize, Vec<usize>)> {
    let mut passed = Vec::new();
    let mut at = after[i]?;
    while !kept[at] {
        passed.push(at);
        if passed.len() > after.len() {
            return None;
        }
        at = after[at]?;
    }
    Some((at, passed))
}

/// Whether two pieces are lines whose offsets lie on one line and run the
/// same way, `b` on from `a` (mitcad#1244: the sides of a notch the offset
/// closes).
fn collinear(a: &Piece, b: &Piece, size: f64) -> bool {
    if !(a.is_line() && b.is_line()) {
        return false;
    }
    let (a0, a1) = (a.eval(0.0).0, a.eval(1.0).0);
    let (b0, b1) = (b.eval(0.0).0, b.eval(1.0).0);
    let (ua, ub) = (unit(sub(a1, a0)), unit(sub(b1, b0)));
    let off = |p: P2| cross(ua, sub(p, a0)).abs();
    dot(ua, ub) > 0.0
        && off(b0) <= 1e-7 * size
        && off(b1) <= 1e-7 * size
        && dot(sub(b0, a0), ua) > 0.0
}

/// Whether two pieces are arcs whose offsets lie on one circle and run the
/// same way round it (mitcad#1246: the arcs on either side of a notch the
/// offset closes).
fn concentric(a: &Piece, b: &Piece, size: f64) -> bool {
    match (&a.curve, &b.curve, a.offset_radius(), b.offset_radius()) {
        (Curve2::Arc { center: ca, .. }, Curve2::Arc { center: cb, .. }, Some(ra), Some(rb)) => {
            a.forward == b.forward
                && dist(*ca, *cb) <= 1e-7 * size
                && (ra - rb).abs() <= 1e-7 * size
        }
        _ => false,
    }
}

/// Whether the offset of `b` runs on along that of `a`: lines on one line
/// ([`collinear`]), arcs on one circle ([`concentric`]).
fn runs_on(a: &Piece, b: &Piece, size: f64) -> bool {
    collinear(a, b, size) || concentric(a, b, size)
}

/// The chain parameter on `a` of the point of `b`'s offset at chain
/// parameter `v`, where `b`'s offset runs on along `a`'s ([`runs_on`]): along
/// a line, or round an arc's circle past `a`'s end.
fn along(a: &Piece, b: &Piece, v: f64) -> f64 {
    if !(a.is_arc() && b.is_arc()) {
        let (a0, a1) = (a.eval(0.0).0, a.eval(1.0).0);
        let line = sub(a1, a0);
        return dot(sub(b.eval(v).0, a0), line) / dot(line, line);
    }
    let (lo, hi) = a.curve.domain();
    let turn = 2.0 * std::f64::consts::PI;
    let t = b.t(v);
    if a.forward {
        (hi + (t - hi).rem_euclid(turn) - lo) / (hi - lo)
    } else {
        (hi - (lo - (lo - t).rem_euclid(turn))) / (hi - lo)
    }
}

/// The kept curve a merged one runs on along (through those merged before
/// it), when it is `kept`.
fn merged_into(merged: &[(usize, usize)], curve: usize, kept: &[bool]) -> Option<usize> {
    let mut at = curve;
    for _ in 0..=merged.len() {
        at = merged.iter().find(|(c, _)| *c == at)?.1;
        if kept[at] {
            return Some(at);
        }
    }
    None
}

/// Whether the whole circle of an arc's offset lies no nearer any curve of
/// the chain than the distance (mitcad#1246: an arc left alone runs round
/// it).
fn round_clear(pieces: &[Piece], i: usize, d: f64, size: f64) -> bool {
    let Curve2::Arc { center, .. } = pieces[i].curve else {
        return false;
    };
    let r = pieces[i].offset_radius().unwrap_or(0.0);
    let turn = 2.0 * std::f64::consts::PI;
    (0..64).all(|k| {
        let a = turn * k as f64 / 64.0;
        let at = add(center, [r * a.cos(), r * a.sin()]);
        clear(pieces, at, d, size)
    })
}

/// Whether a point lies no nearer any curve of the chain than the distance:
/// a point of the offset.
fn clear(pieces: &[Piece], at: P2, d: f64, size: f64) -> bool {
    pieces
        .iter()
        .all(|p| p.curve.closest(at).1 >= d.abs() - 1e-6 * size)
}

/// How the offsets of two neighbouring pieces meet.
pub fn join_kind(a: &Piece, b: &Piece, d: f64, size: f64) -> Join {
    let (end_a, _) = a.eval(1.0);
    let (start_b, _) = b.eval(0.0);
    let (_, ta) = a.source(1.0);
    let (_, tb) = b.source(0.0);
    if dist(end_a, start_b) <= 1e-7 * size {
        Join::Shared
    } else if cross(ta, tb) * d < 0.0 {
        // Turning toward the offset side (right for a positive d).
        Join::Trim
    } else {
        Join::Round
    }
}

/// Leaves out what of a chain's offset vanishes at the distance
/// (mitcad#1234). An arc whose offset radius is not above zero collapses,
/// a curve of another kind whose offset folds over (the distance passes its
/// radius of curvature) goes too; then, as long as any is left, a curve
/// whose trimmed range is empty (its neighbours' offsets cross beyond it,
/// so that its offset would run backwards: a loop on the source's side) is
/// left out, and its neighbours meet where their offsets cross, cut or run
/// on. Loops away from the joins go as well: a curve whose offset lies
/// wholly nearer the source than the distance ([`buried`], the overlap on
/// the source's side: the walls of a neck narrower than twice the distance,
/// whose offsets pass each other) is left out where two neighbours do not
/// meet, and when everything else meets. The point where two curves meet
/// across what vanished must lie at least the distance from it, or what is
/// left out would still reach the offset (a spline only partly folded
/// over): the distance is too large there. Curves that end an open chain
/// keep their free ends. With `sharp` (an offset made by constraints), the
/// offsets of neighbours that leave a gap run on to where they cross as
/// well, instead of a round corner. With `round_apart` too (a derived
/// offset's sharp corners, mitcad#4016), such a corner whose offsets do
/// not cross however far they run on (a line's offset passing a small
/// arc's circle) keeps its round corner, and those that cross are
/// [`Join::Trim`].
///
/// Two lines whose offsets lie on one line across what vanished are one
/// (mitcad#1244, [`collinear`]): the later runs on along the first's. Where
/// the neighbours across what vanished do not meet in two places (a waist
/// narrower than twice the distance), and each meets the other's neighbour
/// instead ([`split`]), the outline falls into two there.
///
/// Open chains and loops that cross (mitcad#1246): an open chain falls into
/// parts the same way, and where the neighbours across what vanished do not
/// meet and nothing else applies, it ends on both sides when those ends are
/// points of the offset ([`open_end`]). Two arcs whose offsets lie on one
/// circle across what vanished are one ([`concentric`]); an arc left alone
/// in its outline runs round its whole circle when that lies clear of the
/// chain ([`round_clear`]). Where the offsets of two curves that do not
/// follow each other cross at a point of the offset ([`crossed`]: the walls
/// of a tapered waist, whose offsets cross on the source's side), the
/// outline is split there as across a waist, and the loop on the source's
/// side is trimmed in the rounds after. An outline left with one curve that
/// cannot close, or a part between two neighbours that do not meet which
/// cannot close on its own while the curves on either side of it meet
/// ([`lobe`]), is left out when anything else is left: a lobe narrower than
/// twice the distance.
fn trim(
    pieces: &[Piece],
    d: f64,
    closed: bool,
    size: f64,
    sharp: bool,
    round_apart: bool,
) -> Result<Trimmed, Vanish> {
    let n = pieces.len();
    let nothing = VANISH * size;
    let folds: Vec<bool> = pieces
        .iter()
        .map(|p| {
            p.folded || (p.offset_radius().is_none() && !p.is_line() && p.check_fit().is_err())
        })
        .collect();
    let mut kept: Vec<bool> = pieces
        .iter()
        .zip(&folds)
        .map(|(p, fold)| match p.offset_radius() {
            Some(r) => r > nothing,
            None => !fold,
        })
        .collect();
    // The curve after each along its outline: the chain's next, until a
    // split links curves across (mitcad#1244) or an open chain ends on
    // either side of what vanished (mitcad#1246).
    let mut after: Vec<Option<usize>> = (0..n)
        .map(|i| {
            if i + 1 < n {
                Some(i + 1)
            } else if closed {
                Some(0)
            } else {
                None
            }
        })
        .collect();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    // The curves left out as parts too small for the distance.
    let mut left: Vec<usize> = Vec::new();
    // The fewest curves an offset is left with.
    let fewest = if closed && n > 1 { 2 } else { 1 };
    // Whether the offset keeps an outline without the curves `gone`: as
    // many curves as it needs, or one arc whose offset may run round its
    // whole circle.
    let enough = |kept: &[bool], gone: &[usize]| {
        let rest: Vec<usize> = (0..n).filter(|i| kept[*i] && !gone.contains(i)).collect();
        rest.len() >= fewest || (rest.len() == 1 && pieces[rest[0]].is_arc())
    };
    // Each round leaves out, joins or links something anew; splits where
    // offsets cross might undo each other, so the rounds are bounded.
    for _ in 0..8 * n + 16 {
        let idx: Vec<usize> = (0..n).filter(|&i| kept[i]).collect();
        let m = idx.len();
        if m == 0 {
            // A curve that folds over says so.
            let fold = (0..n).find(|&g| folds[g]);
            return Err(fold.map_or(Vanish::All, Vanish::Folds));
        }
        if m == 1 && closed && n > 1 && !pieces[idx[0]].is_arc() {
            return Err(Vanish::Alone(idx[0]));
        }
        let mut links = Vec::with_capacity(m);
        // Arcs alone in their outline whose offset runs round the whole
        // circle, and other curves alone in theirs.
        let mut whole = Vec::new();
        let mut alone = Vec::new();
        for &i in &idx {
            let Some((to, passed)) = following(&after, &kept, i) else {
                continue;
            };
            if to != i {
                links.push(Link {
                    from: i,
                    to,
                    passed,
                });
            } else if pieces[i].is_arc() && round_clear(pieces, i, d, size) {
                whole.push(i);
            } else {
                alone.push(i);
            }
        }
        // An outline of one curve that cannot close: a part too small for
        // the distance, left out when anything else is left.
        if let Some(&i) = alone.first() {
            if alone.len() == m {
                return Err(Vanish::Alone(i));
            }
            for g in alone {
                kept[g] = false;
                left.push(g);
            }
            continue;
        }
        // Lines on one line, or arcs on one circle, across what vanished:
        // the later runs on along the first's (one at a time, as the links
        // change).
        let joined = links
            .iter()
            .find(|l| !l.adjacent(n) && runs_on(&pieces[l.from], &pieces[l.to], size));
        if let Some(link) = joined {
            kept[link.to] = false;
            merged.push((link.to, link.from));
            continue;
        }
        let Meeting {
            mut range,
            joins,
            failures,
        } = meeting(pieces, &links, &merged, &kept, d, size, sharp, round_apart);
        if let Some(failure) = failures.first() {
            // Two neighbours that do not meet: the curves whose whole
            // offset is in the overlap go, and those on either side of
            // them meet instead; else (nothing would be left, or nothing
            // lies in the overlap) the outline may fall into two where
            // neighbours on either side of a waist do not meet, a part
            // between two such that cannot close on its own is left out,
            // or an open chain ends on either side; else the offset fails.
            let gone: Vec<usize> = idx
                .iter()
                .copied()
                .filter(|&i| buried(pieces, i, (0.0, 1.0), d, size))
                .collect();
            if !gone.is_empty() && enough(&kept, &gone) {
                for i in gone {
                    kept[i] = false;
                }
                continue;
            }
            if let Some([i, l, k, j]) = split(pieces, &failures, d, size) {
                after[i] = Some(l);
                after[k] = Some(j);
                continue;
            }
            if let Some(run) = lobe(pieces, &failures, &after, &kept, d, size)
                && enough(&kept, &run)
            {
                for g in run {
                    kept[g] = false;
                    left.push(g);
                }
                continue;
            }
            if !closed && let Some(i) = open_end(pieces, &failures, &range, d, size) {
                after[i] = None;
                continue;
            }
            return Err(failure.clone());
        }
        let inverted: Vec<usize> = idx
            .iter()
            .copied()
            .filter(|&i| {
                let (u0, u1) = range[i];
                u1 <= u0 || pieces[i].length(u0, u1) <= nothing
            })
            .collect();
        if !inverted.is_empty() {
            for i in inverted {
                kept[i] = false;
            }
            continue;
        }
        // A loop away from the joins: its curves lie in the overlap.
        let gone: Vec<usize> = idx
            .iter()
            .copied()
            .filter(|&i| buried(pieces, i, range[i], d, size))
            .collect();
        if !gone.is_empty() && enough(&kept, &gone) {
            for i in gone {
                kept[i] = false;
            }
            continue;
        }
        // Two offsets that cross at a point of the offset: the outline is
        // split there, and the loop on the source's side is trimmed in the
        // rounds after.
        if let Some([p, q, k, j]) = crossed(pieces, &links, &range, d, size) {
            after[p] = Some(q);
            after[k] = Some(j);
            continue;
        }
        for link in &links {
            let corner = pieces[link.from].eval(range[link.from].1).0;
            for &g in &link.passed {
                let reach = pieces[g].curve.closest(corner).1;
                if reach < d.abs() - 1e-6 * size {
                    return Err(Vanish::Folds(g));
                }
            }
        }
        // A curve that folds over at an open chain's end has nothing to
        // trim it.
        let end = |g: usize| !closed && (g < idx[0] || g > idx[m - 1]);
        if let Some(g) = (0..n).find(|&g| folds[g] && end(g)) {
            return Err(Vanish::Folds(g));
        }
        let position = |piece: usize| idx.iter().position(|&i| i == piece);
        let mut next = vec![None; m];
        for link in &links {
            if let Some(k) = position(link.from) {
                next[k] = position(link.to);
            }
        }
        // Each merged curve with the kept one it runs on along (through
        // those merged before it).
        let merged: Vec<(usize, usize)> = merged
            .iter()
            .filter_map(|&(curve, _)| Some((curve, merged_into(&merged, curve, &kept)?)))
            .collect();
        // The last curve of an open outline runs on to the end of those
        // that run on along it.
        for &(curve, into) in &merged {
            if links.iter().all(|l| l.from != into) && !whole.contains(&into) {
                let reach = along(&pieces[into], &pieces[curve], 1.0);
                range[into].1 = range[into].1.max(reach);
            }
        }
        return Ok(Trimmed {
            kept: idx,
            next,
            range,
            joins,
            merged,
            whole,
            left,
        });
    }
    Err(Vanish::Tangled)
}

/// What [`meeting`] finds: each piece's range of chain parameters, the join
/// after each linked piece, and why the offsets of linked pieces do not
/// meet, where they do not.
struct Meeting {
    range: Vec<(f64, f64)>,
    joins: Vec<Join>,
    failures: Vec<Vanish>,
}

/// The ranges of the linked pieces where their offsets meet their
/// neighbours', and the joins between them, in the links' order. Where an
/// arc runs on along the piece before a link (`merged`, mitcad#1246), the
/// crossing is that of the arc's offset near its end, on the same circle.
/// `sharp` and `round_apart` as for [`trim`].
#[allow(clippy::too_many_arguments)]
fn meeting(
    pieces: &[Piece],
    links: &[Link],
    merged: &[(usize, usize)],
    kept: &[bool],
    d: f64,
    size: f64,
    sharp: bool,
    round_apart: bool,
) -> Meeting {
    let n = pieces.len();
    let mut range = vec![(0.0, 1.0); n];
    let mut joins = Vec::with_capacity(links.len());
    let mut failures = Vec::new();
    for link in links {
        let (i, j) = (link.from, link.to);
        let through = link
            .passed
            .iter()
            .rev()
            .copied()
            .find(|&g| pieces[g].is_arc() && merged_into(merged, g, kept) == Some(i));
        let (a, b) = (through.map_or(&pieces[i], |g| &pieces[g]), &pieces[j]);
        let adjacent = link.adjacent(n);
        let mut kind = if adjacent {
            join_kind(a, b, d, size)
        } else {
            Join::Trim
        };
        if kind == Join::Trim || (sharp && kind == Join::Round) {
            // Parts of a curve whose offset folds over (mitcad#1938) cross
            // where Newton from their ends may not find it, or may find
            // another crossing further off (mitcad#6368).
            let found = crossing(a, b).or_else(|| beyond(a, b));
            let found = if a.part || b.part {
                nearer_crossing(found, pieces, a, b, d, size)
            } else {
                found
            };
            match found {
                Some((u, v)) => {
                    range[i].1 = through.map_or(u, |g| along(&pieces[i], &pieces[g], u));
                    range[j].0 = v;
                    if round_apart {
                        kind = Join::Trim;
                    }
                }
                // (mitcad#4016) An outer corner whose offsets do not
                // cross keeps its round corner.
                None if adjacent && round_apart && kind == Join::Round => {}
                None if adjacent => failures.push(Vanish::NoCorner(i, j)),
                None => failures.push(Vanish::Apart {
                    before: i,
                    after: j,
                    between: link.passed.clone(),
                }),
            }
        }
        joins.push(kind);
    }
    Meeting {
        range,
        joins,
        failures,
    }
}

/// The links whose offsets do not meet across what vanished, as the curves
/// before and after.
fn apart_links(failures: &[Vanish]) -> Vec<(usize, usize)> {
    failures
        .iter()
        .filter_map(|f| match f {
            Vanish::Apart { before, after, .. } => Some((*before, *after)),
            _ => None,
        })
        .collect()
}

/// Two links whose offsets do not meet, `i` to `j` and `k` to `l`, where
/// the offset of `i` meets that of `l` and the offset of `k` meets that of
/// `j` instead (mitcad#1244): across a waist narrower than twice the
/// distance, the offset falls into two outlines, `i` going on to `l` and
/// `k` to `j`. As `[i, l, k, j]`.
fn split(pieces: &[Piece], failures: &[Vanish], d: f64, size: f64) -> Option<[usize; 4]> {
    let apart = apart_links(failures);
    for (t, &(i, j)) in apart.iter().enumerate() {
        for &(k, l) in &apart[t + 1..] {
            if i == l || k == j {
                continue;
            }
            if meets(pieces, i, l, d, size) && meets(pieces, k, j, d, size) {
                return Some([i, l, k, j]);
            }
        }
    }
    None
}

/// A part of an outline between two links whose offsets do not meet, `i`
/// to `j` and `k` to `l`, that cannot close on its own (one curve, or the
/// offset of `k` does not meet that of `j`) while the offsets of `i` and
/// `l` on either side of it meet (mitcad#1246: what is left of a lobe
/// narrower than twice the distance beyond a waist that vanished): the kept
/// curves from `j` along the outline to `k`.
fn lobe(
    pieces: &[Piece],
    failures: &[Vanish],
    after: &[Option<usize>],
    kept: &[bool],
    d: f64,
    size: f64,
) -> Option<Vec<usize>> {
    let apart = apart_links(failures);
    for &(i, j) in &apart {
        for &(k, l) in &apart {
            if (i, j) == (k, l) || i == l || !meets(pieces, i, l, d, size) {
                continue;
            }
            if j != k && meets(pieces, k, j, d, size) {
                continue;
            }
            let mut run = vec![j];
            let mut at = j;
            while at != k && run.len() <= kept.len() {
                let Some((next, _)) = following(after, kept, at) else {
                    break;
                };
                if next == i || next == l || run.contains(&next) {
                    break;
                }
                run.push(next);
                at = next;
            }
            if at == k {
                return Some(run);
            }
        }
    }
    None
}

/// A link of an open chain whose offsets do not meet, where the outline may
/// end on both sides (mitcad#1246): the end of the offset before it and the
/// start of the one after it are points of the offset ([`clear`]). The
/// curve before it.
fn open_end(
    pieces: &[Piece],
    failures: &[Vanish],
    range: &[(f64, f64)],
    d: f64,
    size: f64,
) -> Option<usize> {
    apart_links(failures).into_iter().find_map(|(i, j)| {
        let ends = (pieces[i].eval(range[i].1).0, pieces[j].eval(range[j].0).0);
        (clear(pieces, ends.0, d, size) && clear(pieces, ends.1, d, size)).then_some(i)
    })
}

/// Two curves that do not follow each other whose offsets, on their
/// ranges, cross at a point of the offset ([`clear`]) away from their ends,
/// and run on past it in the overlap on the source's side ([`buried`])
/// (mitcad#1246: the walls of a tapered waist). As `[p, q, k, j]`: the
/// outline runs along the offset of `p` into the crossing and on along that
/// of `q` (where it turns toward the offset's side), `j` follows `p` and
/// `k` comes before `q`. The outline is split there, `p` going on to `q`
/// and `k` to `j`, as across a waist.
fn crossed(
    pieces: &[Piece],
    links: &[Link],
    range: &[(f64, f64)],
    d: f64,
    size: f64,
) -> Option<[usize; 4]> {
    let after = |i: usize| links.iter().find(|l| l.from == i).map(|l| l.to);
    let before = |i: usize| links.iter().find(|l| l.to == i).map(|l| l.from);
    // Whether `b` comes after `a` along the links.
    let reaches = |a: usize, b: usize| {
        let mut at = a;
        for _ in 0..links.len() {
            match after(at) {
                Some(x) if x == b => return true,
                Some(x) => at = x,
                None => return false,
            }
        }
        false
    };
    let mut curves: Vec<usize> = links.iter().flat_map(|l| [l.from, l.to]).collect();
    curves.sort_unstable();
    curves.dedup();
    let lines: Vec<Vec<(f64, P2)>> = curves
        .iter()
        .map(|&i| polyline(&pieces[i], range[i]))
        .collect();
    let margin = 1e-6 * size;
    for (s, &a) in curves.iter().enumerate() {
        for (t, &b) in curves.iter().enumerate().skip(s + 1) {
            if after(a) == Some(b) || after(b) == Some(a) {
                continue;
            }
            for (u, v) in crossings(&lines[s], &lines[t]) {
                let Some((u, v)) = newton_from(&pieces[a], &pieces[b], u, v) else {
                    continue;
                };
                let at = pieces[a].eval(u).0;
                let ends = [range[a].0, range[a].1].map(|w| pieces[a].eval(w).0);
                let others = [range[b].0, range[b].1].map(|w| pieces[b].eval(w).0);
                let near = ends.iter().chain(&others).any(|e| dist(*e, at) <= margin);
                let inside = range[a].0 < u && u < range[a].1 && range[b].0 < v && v < range[b].1;
                if near || !inside || !clear(pieces, at, d, size) {
                    continue;
                }
                let turn = cross(pieces[a].eval(u).1, pieces[b].eval(v).1);
                let ((p, up), (q, vq)) = if turn * d < 0.0 {
                    ((a, u), (b, v))
                } else {
                    ((b, v), (a, u))
                };
                // What runs on past the crossing lies in the overlap on the
                // source's side (an outline that merely crosses itself, as
                // a stroke's band may, is left as it is).
                let overlap = buried(pieces, p, (up, range[p].1), d, size)
                    && buried(pieces, q, (range[q].0, vq), d, size);
                if overlap
                    && let (Some(j), Some(k)) = (after(p), before(q))
                    && (reaches(p, q) || reaches(q, p))
                {
                    return Some([p, q, k, j]);
                }
            }
        }
    }
    None
}

/// The offset of a piece on chain parameters `range` as a polyline of
/// `(parameter, point)`.
fn polyline(piece: &Piece, range: (f64, f64)) -> Vec<(f64, P2)> {
    let (u0, u1) = range;
    let steps: u32 = if piece.is_line() { 1 } else { 24 };
    (0..=steps)
        .map(|k| {
            let u = u0 + (u1 - u0) * f64::from(k) / f64::from(steps);
            (u, piece.eval(u).0)
        })
        .collect()
}

/// The parameters where two polylines of `(parameter, point)` cross, by
/// their segments.
fn crossings(a: &[(f64, P2)], b: &[(f64, P2)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for sa in a.windows(2) {
        for sb in b.windows(2) {
            let (r, s) = (sub(sa[1].1, sa[0].1), sub(sb[1].1, sb[0].1));
            let den = cross(r, s);
            if den.abs() <= 1e-12 * norm(r) * norm(s) {
                continue;
            }
            let w = sub(sb[0].1, sa[0].1);
            let (x, y) = (cross(w, s) / den, cross(w, r) / den);
            if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) {
                let u = sa[0].0 + x * (sa[1].0 - sa[0].0);
                let v = sb[0].0 + y * (sb[1].0 - sb[0].0);
                out.push((u, v));
            }
        }
    }
    out
}

/// Whether the offsets of pieces `a` and `b` can follow each other across
/// what vanished: on one line or circle ([`runs_on`]), or crossing at a
/// point no nearer any curve of the chain than the distance (a point of the
/// offset).
fn meets(pieces: &[Piece], a: usize, b: usize, d: f64, size: f64) -> bool {
    let (pa, pb) = (&pieces[a], &pieces[b]);
    if runs_on(pa, pb, size) {
        return true;
    }
    let Some((u, _)) = crossing(pa, pb).or_else(|| beyond(pa, pb)) else {
        return false;
    };
    clear(pieces, pa.eval(u).0, d, size)
}

/// Whether the offset of piece `i` on chain parameters `range` lies wholly
/// nearer the chain than the distance (inside points, not its ends, where
/// it may meet a neighbour at the distance): it is in the overlap on the
/// source's side. A point of a valid offset lies the distance from its own
/// curve and no nearer any other.
fn buried(pieces: &[Piece], i: usize, range: (f64, f64), d: f64, size: f64) -> bool {
    let limit = d.abs() * (1.0 - 1e-3) - 1e-6 * size;
    let (u0, u1) = range;
    (1..6).all(|k| {
        let at = pieces[i].eval(u0 + (u1 - u0) * k as f64 / 6.0).0;
        pieces.iter().any(|q| q.curve.closest(at).1 < limit)
    })
}

/// The cubic Hermite B-spline of `piece` on chain parameters `[u0, u1]`
/// with distinct knots `w` on [0, 1].
fn hermite(piece: &Piece, u0: f64, u1: f64, w: &[f64]) -> Vec<P2> {
    let at = |wk: f64| {
        let (q, dq) = piece.eval(u0 + wk * (u1 - u0));
        (q, scale(dq, u1 - u0))
    };
    let n = w.len() - 1;
    let mut control = Vec::with_capacity(2 * n + 2);
    for k in 0..=n {
        let (q, dq) = at(w[k]);
        if k > 0 {
            let h = w[k] - w[k - 1];
            control.push(sub(q, scale(dq, h / 3.0)));
        } else {
            control.push(q);
        }
        if k < n {
            let h = w[k + 1] - w[k];
            control.push(add(q, scale(dq, h / 3.0)));
        } else {
            control.push(q);
        }
    }
    control
}

/// The B-spline of a Hermite control polygon (see [`Made::Spline`]).
pub fn spline_nurbs(knots: &[f64], control: &[P2]) -> Nurbs {
    let mut full = vec![knots[0]; 4];
    let inner = &knots[1..knots.len() - 1];
    for (j, k) in inner.iter().enumerate() {
        full.push(*k);
        // The second of a corner's two adds one more (a triple knot).
        if j == 0 || inner[j - 1] != *k {
            full.push(*k);
        }
    }
    full.extend(std::iter::repeat_n(knots[knots.len() - 1], 4));
    Nurbs {
        degree: 3,
        control: control.to_vec(),
        weights: Vec::new(),
        knots: full,
    }
}

/// Knots on [0, 1] for a curve piece: a few per span of the source, split
/// until the Hermite curve is within a quarter of the tolerance of the
/// exact offset (the margin keeps it within the tolerance while the source
/// changes between edits; every sketch edit fits the knots again).
fn adaptive_knots(piece: &Piece, u0: f64, u1: f64) -> Vec<f64> {
    let spans = match &piece.curve {
        Curve2::Nurbs(n) => n.knots.windows(2).filter(|w| w[1] > w[0]).count().max(1),
        _ => 4,
    };
    let start = (spans * 2).clamp(4, MAX_PIECES);
    // A straight run past the curve's ends (mitcad#3977) is one piece of
    // its own: the knots begin where it meets the curve.
    let snap = |c: f64| {
        if c <= 1e-9 {
            0.0
        } else if c >= 1.0 - 1e-9 {
            1.0
        } else {
            c
        }
    };
    let (c0, c1) = if piece.run_on {
        (
            snap(((0.0 - u0) / (u1 - u0)).clamp(0.0, 1.0)),
            snap(((1.0 - u0) / (u1 - u0)).clamp(0.0, 1.0)),
        )
    } else {
        (0.0, 1.0)
    };
    let (c0, c1) = if c1 - c0 > 1e-6 { (c0, c1) } else { (0.0, 1.0) };
    let mut w: Vec<f64> = Vec::with_capacity(start + 3);
    if c0 > 0.0 {
        w.push(0.0);
    }
    w.extend((0..=start).map(|k| c0 + (c1 - c0) * k as f64 / start as f64));
    if c1 < 1.0 {
        w.push(1.0);
    }
    loop {
        let control = hermite(piece, u0, u1, &w);
        let curve = Curve2::Nurbs(spline_nurbs(&w, &control));
        let mut split = Vec::new();
        for k in 0..w.len() - 1 {
            let bad = [0.25, 0.5, 0.75].iter().any(|f| {
                let wk = w[k] + f * (w[k + 1] - w[k]);
                let (exact, _) = piece.eval(u0 + wk * (u1 - u0));
                dist(curve.point(wk), exact) > TOLERANCE / 4.0
            });
            if bad {
                split.push(k);
            }
        }
        if split.is_empty() || w.len() > MAX_PIECES {
            return w;
        }
        for k in split.into_iter().rev() {
            w.insert(k + 1, (w[k] + w[k + 1]) / 2.0);
        }
    }
}

/// Where the offsets of two pieces cross near their join: `u` near the end
/// of `a`, `v` near the start of `b` (Newton from the join).
fn crossing(a: &Piece, b: &Piece) -> Option<(f64, f64)> {
    let (u, v) = newton(a, b)?;
    (u > 0.0 && u <= 1.0 + 1e-9 && (-1e-9..1.0).contains(&v)).then_some((u.min(1.0), v.max(0.0)))
}

/// Where the offsets of two pieces cross within their ranges, found along
/// polylines of both and refined by Newton (mitcad#1938: the parts of a
/// curve on either side of a fold, whose offsets run slowly near the
/// fold, where Newton from their ends wanders): of several, a point of the
/// offset ([`clear`]) before others, then the one nearest the end of `a`.
fn sampled_crossing(
    pieces: &[Piece],
    a: &Piece,
    b: &Piece,
    d: f64,
    size: f64,
) -> Option<(f64, f64)> {
    let line = |p: &Piece| -> Vec<(f64, P2)> {
        let steps: u32 = if p.is_line() { 1 } else { 96 };
        (0..=steps)
            .map(|k| {
                let u = f64::from(k) / f64::from(steps);
                (u, p.eval(u).0)
            })
            .collect()
    };
    let inside = |w: f64| (-1e-9..=1.0 + 1e-9).contains(&w);
    let mut best: Option<(bool, f64, f64)> = None;
    for (u, v) in crossings(&line(a), &line(b)) {
        let Some((u, v)) = newton_from(a, b, u, v) else {
            continue;
        };
        if !(inside(u) && inside(v)) {
            continue;
        }
        let (u, v) = (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
        let point = clear(pieces, a.eval(u).0, d, size);
        let better = match best {
            None => true,
            Some((was, bu, _)) => (point && !was) || (point == was && u > bu),
        };
        if better {
            best = Some((point, u, v));
        }
    }
    best.map(|(_, u, v)| (u, v))
}

/// Where the offsets of two pieces, one at least a part of a curve, cross
/// next to their join: `found`, what Newton from their ends finds, unless
/// [`sampled_crossing`] has a point of the offset that lies nearer the end of
/// `a` and the start of `b` (mitcad#6368). The offsets run slowly next to a
/// fold, so that Newton's first step from there overshoots: the two halves
/// of an ellipse of 30 by 10 mm radii offset 5 mm inward cross at both ends
/// of the lens, and from one end it came to the other, which left nothing
/// of either half.
fn nearer_crossing(
    found: Option<(f64, f64)>,
    pieces: &[Piece],
    a: &Piece,
    b: &Piece,
    d: f64,
    size: f64,
) -> Option<(f64, f64)> {
    let sampled = sampled_crossing(pieces, a, b, d, size);
    let (Some((u, v)), Some((su, sv))) = (found, sampled) else {
        return found.or(sampled);
    };
    let nearer = su > u + 1e-9 && sv < v - 1e-9 && clear(pieces, a.eval(su).0, d, size);
    if nearer { sampled } else { found }
}

/// [`crossing`] where the offsets may run on past their ends to meet
/// ([`Piece::extends`]; another kind within its own range), or cross before
/// them: a curve between two that vanished, or whose own offset vanishes
/// (mitcad#1234).
fn beyond(a: &Piece, b: &Piece) -> Option<(f64, f64)> {
    let (u, v) = newton(a, b)?;
    let fits = |p: &Piece, w: f64| p.extends() || (-1e-9..=1.0 + 1e-9).contains(&w);
    (fits(a, u) && fits(b, v)).then_some((u, v))
}

/// Where the offsets of two pieces cross, by Newton from the end of `a`
/// and the start of `b`.
fn newton(a: &Piece, b: &Piece) -> Option<(f64, f64)> {
    newton_from(a, b, 1.0, 0.0)
}

/// Where the offsets of two pieces cross, by Newton from chain parameters
/// `u` on `a` and `v` on `b`.
fn newton_from(a: &Piece, b: &Piece, u: f64, v: f64) -> Option<(f64, f64)> {
    let (mut u, mut v) = (u, v);
    // Lines extend: start from their exact crossing.
    for _ in 0..60 {
        let (qa, da) = a.eval(u);
        let (qb, db) = b.eval(v);
        let r = sub(qa, qb);
        // [da, -db] [du, dv]^T = -r
        let det = cross(da, scale(db, -1.0));
        if det.abs() < 1e-300 {
            return None;
        }
        let du = cross(scale(r, -1.0), scale(db, -1.0)) / det;
        let dv = cross(da, scale(r, -1.0)) / det;
        u += du;
        v += dv;
        if du.abs() < 1e-14 && dv.abs() < 1e-14 {
            break;
        }
    }
    let (qa, _) = a.eval(u);
    let (qb, _) = b.eval(v);
    let size = 1.0 + norm(qa);
    (u.is_finite() && v.is_finite() && dist(qa, qb) <= 1e-9 * size).then_some((u, v))
}

/// An intersection of the inward offsets of two open curves leaving their
/// shared corner, parameterized from 0 at the corner to 1 at the far end.
/// The polyline only seeds Newton; the returned points are on the exact
/// curves. Used by Sketch Fillet when at least one leg is a conic.
pub fn fillet_crossing(
    a: (Curve2, bool),
    b: (Curve2, bool),
    turn: f64,
    radius: f64,
) -> Option<(P2, [P2; 2], [f64; 2])> {
    let whole = |(curve, forward): (Curve2, bool)| (curve.domain(), curve, forward);
    fillets_between(whole(a), whole(b), turn, radius)
        .into_iter()
        .min_by(|p, q| p.setback.total_cmp(&q.setback))
        .map(|f| (f.center, f.touch, f.along))
}

/// A circle tangent to two curves that leave a shared corner
/// ([`fillets_between`]).
pub(crate) struct Touching {
    pub(crate) center: P2,
    pub(crate) touch: [P2; 2],
    /// How far along each curve's span from the corner it touches it, from
    /// 0 to 1.
    pub(crate) along: [f64; 2],
    /// Whether it lies within each curve's own bend where it touches it: on
    /// a curve's concave side its radius is under the curve's there.
    pub(crate) within: bool,
    /// The distances of the touches from the corner, added up.
    pub(crate) setback: f64,
}

/// The circles of `radius` tangent to two curves between the corner they
/// share and their far ends, on the corner's inner side: each curve with
/// the parameters it runs over, lower first, and whether it leaves the
/// corner from the lower one; `turn` the cross product of the directions
/// they leave it in.
pub(crate) fn fillets_between(
    a: ((f64, f64), Curve2, bool),
    b: ((f64, f64), Curve2, bool),
    turn: f64,
    radius: f64,
) -> Vec<Touching> {
    let offset = |(span, curve, forward): ((f64, f64), Curve2, bool), side: f64| Piece {
        span,
        curve,
        forward,
        left: if forward {
            side * radius
        } else {
            -side * radius
        },
        part: false,
        folded: false,
        run_on: false,
    };
    let a = offset(a, turn.signum());
    let b = offset(b, -turn.signum());
    if [&a, &b]
        .iter()
        .any(|leg| leg.offset_radius().is_some_and(|r| r <= 0.0))
    {
        return Vec::new();
    }
    let sample = |leg: &Piece| -> Vec<_> {
        let steps = if leg.is_line() { 1 } else { 96 };
        (0..=steps)
            .map(|i| {
                let t = f64::from(i) / f64::from(steps);
                (t, leg.eval(t).0)
            })
            .collect()
    };
    let seeds = crossings(&sample(&a), &sample(&b));
    std::iter::once((0.0, 0.0))
        .chain(seeds)
        .filter_map(|(u, v)| {
            let (u, v) = newton_from(&a, &b, u, v)?;
            if !(0.0 < u && u < 1.0 && 0.0 < v && v < 1.0) {
                return None;
            }
            let (ca, cb) = (a.eval(u).0, b.eval(v).0);
            if dist(ca, cb) > 1e-9 * radius.max(1.0) {
                return None;
            }
            let touch = [a.source(u).0, b.source(v).0];
            let setback = dist(a.source(0.0).0, touch[0]) + dist(b.source(0.0).0, touch[1]);
            Some(Touching {
                center: scale(add(ca, cb), 0.5),
                touch,
                along: [u, v],
                within: a.stretch(a.t(u)) > 0.0 && b.stretch(b.t(v)) > 0.0,
                setback,
            })
        })
        .collect()
}

/// The arc about `corner` from `from` to `to`, the short way.
fn round_corner(corner: P2, from: P2, to: P2) -> Made {
    let a0 = sub(from, corner);
    let a1 = sub(to, corner);
    if cross(a0, a1) >= 0.0 {
        Made::Arc {
            center: corner,
            start: from,
            end: to,
        }
    } else {
        Made::Arc {
            center: corner,
            start: to,
            end: from,
        }
    }
}

/// The pieces of a chain offset by `d` to the right of its direction.
pub fn pieces_of(sources: &[(Curve2, bool)], d: f64) -> Vec<Piece> {
    sources
        .iter()
        .map(|(curve, forward)| Piece {
            curve: curve.clone(),
            forward: *forward,
            left: if *forward { -d } else { d },
            span: curve.domain(),
            part: false,
            folded: false,
            run_on: false,
        })
        .collect()
}

/// The size of a chain: its largest curve's diagonal, at least 1 mm.
pub fn chain_size(pieces: &[Piece]) -> f64 {
    pieces
        .iter()
        .map(|p| {
            let (lo, hi) = p.curve.bounds();
            dist(lo, hi)
        })
        .fold(1.0, f64::max)
}

/// What of a chain of lines and arcs offset by constraints vanishes
/// ([`exact_vanishing`]), by the indices of its curves.
#[derive(Debug, Clone, PartialEq)]
pub struct Vanishing {
    /// The curves that have no result of their own.
    pub dropped: Vec<usize>,
    /// Of those, the curves whose offset runs on along another's, with
    /// that other (mitcad#1244).
    pub merged: Vec<(usize, usize)>,
    /// Of those, the curves left out as a part too small for the distance
    /// (mitcad#1246).
    pub left: Vec<usize>,
    /// Where the offsets of the curves on either side of what vanished
    /// meet, by the index of the curve before.
    pub across: Vec<(usize, P2)>,
    /// The position, among the curves that have a result, of the one after
    /// each along its outline (None at the end of an open chain or outline).
    pub next: Vec<Option<usize>>,
    /// Where the offset of a curve that ends an open outline ends when
    /// others run on along it, by its index.
    pub reach: Vec<(usize, P2)>,
    /// The arcs whose offset runs round its whole circle (mitcad#1246).
    pub whole: Vec<usize>,
}

/// Why [`exact_vanishing`] refuses an offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// Nothing is left of the closed chain at the distance
    /// ([`something_left`]).
    pub nothing_left: bool,
    /// The first thing that failed, with the names of the curves.
    pub reason: String,
}

/// The refusal of an offset that [`trim`] cannot trim.
fn refusal(
    pieces: &[Piece],
    d: f64,
    closed: bool,
    size: f64,
    error: &Vanish,
    name: &dyn Fn(usize) -> String,
) -> Refused {
    Refused {
        nothing_left: closed && pieces.len() > 1 && !something_left(pieces, d, size),
        reason: error.message(name),
    }
}

/// The offset of a line's or an arc's piece on chain parameters `range` as a
/// curve; None for another kind, and for an arc whose offset radius is not
/// above zero.
fn rim(piece: &Piece, range: (f64, f64)) -> Option<Curve2> {
    match piece.curve {
        Curve2::Line { .. } => Some(Curve2::Line {
            a: piece.eval(range.0).0,
            b: piece.eval(range.1).0,
        }),
        Curve2::Arc {
            center, start, end, ..
        } => {
            let radius = piece.offset_radius().filter(|r| *r > 0.0)?;
            let (from, to) = if piece.forward {
                range
            } else {
                (1.0 - range.1, 1.0 - range.0)
            };
            let sweep = end - start;
            Some(Curve2::Arc {
                center,
                radius,
                start: start + sweep * from,
                end: start + sweep * to,
            })
        }
        _ => None,
    }
}

/// The arc about the corner between two neighbours whose offsets leave a gap
/// there ([`Join::Round`]), counter-clockwise; None where it has no length.
fn corner_rim(a: &Piece, b: &Piece, d: f64) -> Option<Curve2> {
    let center = a.source(1.0).0;
    let angle = |p: P2| {
        let r = sub(p, center);
        r[1].atan2(r[0])
    };
    // An offset to the right of a chain that turns left runs on
    // counter-clockwise round the corner, one to the left clockwise.
    let (mut start, mut end) = (angle(a.eval(1.0).0), angle(b.eval(0.0).0));
    if d < 0.0 {
        std::mem::swap(&mut start, &mut end);
    }
    let sweep = (end - start).rem_euclid(2.0 * std::f64::consts::PI);
    (sweep > 1e-12).then_some(Curve2::Arc {
        center,
        radius: d.abs(),
        start,
        end: start + sweep,
    })
}

/// Whether anything is left of a closed chain of lines and arcs at the
/// distance `d`: an area no nearer any of its curves. The border of such an
/// area is made of the curves' offsets and of the arcs about the corners
/// between them; so it has a corner where two of these cross that lies no
/// nearer the chain than the distance ([`clear`]), or it is one arc's whole
/// circle. Asked a little past the distance (a hundred thousandth of the
/// size, more than [`clear`] allows), so that an area shrunk to a point or a
/// line counts as nothing. True for a chain with a curve of another kind,
/// where this cannot be told.
fn something_left(pieces: &[Piece], d: f64, size: f64) -> bool {
    if !pieces.iter().all(|p| p.is_line() || p.is_arc()) {
        return true;
    }
    let past = d + 1e-5 * size * d.signum();
    let pieces: Vec<Piece> = pieces
        .iter()
        .map(|p| Piece {
            left: p.left * past / d,
            ..p.clone()
        })
        .collect();
    let n = pieces.len();
    let mut rims: Vec<Curve2> = pieces.iter().filter_map(|p| rim(p, (0.0, 1.0))).collect();
    for i in 0..n {
        let (a, b) = (&pieces[i], &pieces[(i + 1) % n]);
        if join_kind(a, b, past, size) == Join::Round {
            rims.extend(corner_rim(a, b, past));
        }
    }
    let crossed = rims.iter().enumerate().any(|(k, a)| {
        rims[k + 1..].iter().any(|b| {
            intersections(a, b, 1e-9 * size)
                .iter()
                .any(|hit| clear(&pieces, hit.point, past, size))
        })
    });
    crossed
        || (0..n).any(|i| {
            pieces[i].offset_radius().is_some_and(|r| r > 0.0)
                && round_clear(&pieces, i, past, size)
        })
}

/// The chain parameter of a line's or an arc's piece at the point `at` of
/// its offset run on past its ends, the one nearest `near` on an arc's
/// circle.
fn parameter_at(piece: &Piece, at: P2, near: f64) -> f64 {
    if let Curve2::Arc {
        center, start, end, ..
    } = piece.curve
    {
        let r = sub(at, center);
        let own = (r[1].atan2(r[0]) - start) / (end - start);
        let u = if piece.forward { own } else { 1.0 - own };
        let turn = 2.0 * std::f64::consts::PI / (end - start);
        return u + turn * ((near - u) / turn).round();
    }
    let (a, b) = (piece.eval(0.0).0, piece.eval(1.0).0);
    let run = sub(b, a);
    dot(sub(at, a), run) / dot(run, run)
}

/// Where the offsets of two neighbours cross, the nearest to the end of the
/// first: each runs on along its line (ten times its length either way) or
/// round its circle, as the sketch's offset makes its corners.
fn corner_of(a: &Piece, b: &Piece, size: f64) -> Option<P2> {
    let whole = |p: &Piece| match p.curve {
        Curve2::Arc { center, .. } => Some(Curve2::Circle {
            center,
            radius: p.offset_radius().filter(|r| *r > 0.0)?,
            start: 0.0,
        }),
        _ => rim(p, (-10.0, 11.0)),
    };
    let near = a.eval(1.0).0;
    intersections(&whole(a)?, &whole(b)?, 1e-7 * size)
        .into_iter()
        .map(|hit| hit.point)
        .min_by(|p, q| dist(*p, near).total_cmp(&dist(*q, near)))
}

/// Whether a chain of lines and arcs that [`trim`] cannot trim still has a
/// right offset with every curve in its place: each two neighbours meet at
/// their corner (`sharp`, else round at the outer ones), no curve is turned
/// over between its corners, and the outline crosses itself nowhere.
fn untrimmed_holds(pieces: &[Piece], d: f64, closed: bool, size: f64, sharp: bool) -> bool {
    let n = pieces.len();
    let mut range = vec![(0.0, 1.0); n];
    let mut made: Vec<Curve2> = Vec::new();
    for i in 0..if closed { n } else { n.saturating_sub(1) } {
        let j = (i + 1) % n;
        let (a, b) = (&pieces[i], &pieces[j]);
        match join_kind(a, b, d, size) {
            Join::Shared => {}
            Join::Round if !sharp => made.extend(corner_rim(a, b, d)),
            _ => {
                let Some(at) = corner_of(a, b, size) else {
                    return false;
                };
                range[i].1 = parameter_at(a, at, 1.0);
                range[j].0 = parameter_at(b, at, 0.0);
            }
        }
    }
    for (p, &(u0, u1)) in pieces.iter().zip(&range) {
        if u1 <= u0 || p.length(u0, u1) <= VANISH * size {
            return false;
        }
        if let Curve2::Arc { start, end, .. } = p.curve
            && (u1 - u0) * (end - start) >= 2.0 * std::f64::consts::PI
        {
            return false;
        }
        let Some(curve) = rim(p, (u0, u1)) else {
            return false;
        };
        made.push(curve);
    }
    let ends = |c: &Curve2| {
        let (t0, t1) = c.domain();
        [c.point(t0), c.point(t1)]
    };
    made.iter().enumerate().all(|(k, a)| {
        made[k + 1..].iter().all(|b| {
            // Neighbours share an end, near which two that touch there
            // may be found to cross.
            let shared: Vec<P2> = ends(a)
                .into_iter()
                .filter(|p| ends(b).iter().any(|q| dist(*p, *q) <= 1e-6 * size))
                .collect();
            intersections(a, b, 1e-9 * size)
                .iter()
                .all(|hit| shared.iter().any(|p| dist(*p, hit.point) <= 1e-3 * size))
        })
    })
}

impl Vanishing {
    /// Nothing vanishes from a chain of `n` curves.
    pub fn none(n: usize, closed: bool) -> Self {
        Self {
            dropped: Vec::new(),
            merged: Vec::new(),
            left: Vec::new(),
            across: Vec::new(),
            reach: Vec::new(),
            whole: Vec::new(),
            next: (0..n)
                .map(|k| {
                    if k + 1 < n {
                        Some(k + 1)
                    } else if closed && n > 1 {
                        Some(0)
                    } else {
                        None
                    }
                })
                .collect(),
        }
    }
}

/// The curves of a chain of lines and arcs that vanish when it is offset
/// by constraints by `d` (mitcad#1234, see [`trim`]; its corners `sharp`,
/// else round at the outer corners, mitcad#1786, as a derived offset's),
/// where the offsets of the curves on either side of them meet, the lines
/// and arcs whose offsets run on along another's and how the curves left
/// follow each other (mitcad#1244, mitcad#1246: the outline may fall into
/// several, open ones too). Where the offset cannot be trimmed it is refused
/// (mitcad#8031), unless no arc collapses and every curve's offset is right
/// in its place ([`untrimmed_holds`]): then nothing is left out.
pub fn exact_vanishing(
    sources: &[(Curve2, bool)],
    d: f64,
    closed: bool,
    sharp: bool,
    name: &dyn Fn(usize) -> String,
) -> Result<Vanishing, Refused> {
    let pieces = pieces_of(sources, d);
    let n = pieces.len();
    let size = chain_size(&pieces);
    let trimmed = match trim(&pieces, d, closed, size, sharp, false) {
        Ok(trimmed) => trimmed,
        Err(error) => {
            let collapses = pieces
                .iter()
                .any(|p| p.offset_radius().is_some_and(|r| r <= VANISH * size));
            let refused = refusal(&pieces, d, closed, size, &error, name);
            if collapses
                || refused.nothing_left
                || !untrimmed_holds(&pieces, d, closed, size, sharp)
            {
                return Err(refused);
            }
            return Ok(Vanishing::none(n, closed));
        }
    };
    let kept = &trimmed.kept;
    let dropped: Vec<usize> = (0..n).filter(|i| !kept.contains(i)).collect();
    let mut across = Vec::new();
    let mut reach = Vec::new();
    for (k, next) in trimmed.next.iter().enumerate() {
        let i = kept[k];
        let end = trimmed.range[i].1;
        let Some(after) = next else {
            if end > 1.0 && !trimmed.whole.contains(&i) {
                reach.push((i, pieces[i].eval(end).0));
            }
            continue;
        };
        if (i + 1) % n != kept[*after] {
            across.push((i, pieces[i].eval(end).0));
        }
    }
    Ok(Vanishing {
        dropped,
        merged: trimmed.merged,
        left: trimmed.left,
        across,
        next: trimmed.next,
        reach,
        whole: trimmed.whole,
    })
}

/// What a chain's offset trimmed over the parts of its curves
/// ([`split_folds`]) is per source curve ([`collapse`], mitcad#1938): the
/// pieces of each result in order (one, or the parts of a curve that folds
/// over, which meet at corners), the result after each along its outline,
/// the joins between results, and the source curves that vanish, run on
/// along another's or are left out as a part too small.
struct Collapsed {
    results: Vec<Vec<usize>>,
    next: Vec<Option<usize>>,
    joins: Vec<Join>,
    dropped: Vec<usize>,
    merged: Vec<(usize, usize)>,
    left: Vec<usize>,
}

/// [`Collapsed`] from what [`trim`] keeps of the pieces whose source curves
/// are `owner` (of `n`). The parts of one curve that are kept must follow
/// each other along one outline, or its offset falls apart. `alone`: the
/// parts of a single closed curve, whose result closes on itself.
/// `cornered`: some curves are cut at their corners ([`split_corners`]); one
/// result has no arc to go round the outside of such a corner with.
fn collapse(
    trimmed: &Trimmed,
    owner: &[usize],
    n: usize,
    alone: bool,
    cornered: bool,
    name: &dyn Fn(usize) -> String,
) -> Result<Collapsed, String> {
    let kept = &trimmed.kept;
    let m = kept.len();
    // The result of each kept piece (by its position), and where each
    // result's pieces start.
    let mut of = vec![0; m];
    let mut results: Vec<Vec<usize>> = Vec::new();
    let mut firsts: Vec<usize> = Vec::new();
    for (k, &p) in kept.iter().enumerate() {
        if k == 0 || owner[kept[k - 1]] != owner[p] {
            results.push(Vec::new());
            firsts.push(k);
        }
        of[k] = results.len() - 1;
        results.last_mut().expect("a result").push(p);
    }
    let apart = |k: usize| {
        crate::said(
            "the offset of a curve whose radius of curvature is smaller than the distance falls \
             apart where it folds over",
            format!(
                "the offset of {} falls apart where it folds over at this distance",
                name(owner[kept[k]])
            ),
        )
    };
    let outside = |k: usize| {
        crate::said(
            "the curve has a corner that this offset would have to go round; offset the curve it \
             was made from instead",
            format!(
                "{} has a corner that this offset would have to go round; offset the curve it was \
                 made from instead",
                name(owner[kept[k]])
            ),
        )
    };
    let last_of = |k: usize| k + 1 == m || of[k + 1] != of[k];
    // Each result's parts follow each other.
    for k in 0..m {
        if !last_of(k) && trimmed.next[k] != Some(k + 1) {
            return Err(apart(k));
        }
    }
    let mut next = vec![None; results.len()];
    let mut joins_of: Vec<Option<Join>> = vec![None; results.len()];
    for ((k, after), join) in linked(&trimmed.next)
        .into_iter()
        .zip(trimmed.joins.iter().copied())
    {
        let (g, h) = (of[k], of[after]);
        if cornered && join == Join::Round && (alone || !last_of(k)) {
            return Err(outside(k));
        }
        if !last_of(k) {
            // Two parts of one curve meet at a corner of its result.
            if join == Join::Round {
                return Err(apart(k));
            }
            continue;
        }
        if after != firsts[h] || (g == h && !alone) {
            return Err(apart(k));
        }
        if !alone {
            next[g] = Some(h);
            joins_of[g] = Some(join);
        }
    }
    if alone && m > 0 && trimmed.next[m - 1] != Some(0) {
        return Err(apart(m - 1));
    }
    let joins = joins_of.into_iter().flatten().collect();
    let dropped: Vec<usize> = (0..n)
        .filter(|s| !results.iter().any(|r| owner[r[0]] == *s))
        .collect();
    let merged = trimmed
        .merged
        .iter()
        .map(|&(curve, into)| (owner[curve], owner[into]))
        .collect();
    let mut left: Vec<usize> = Vec::new();
    for s in trimmed.left.iter().map(|p| owner[*p]) {
        if dropped.contains(&s) && !left.contains(&s) {
            left.push(s);
        }
    }
    Ok(Collapsed {
        results,
        next,
        joins,
        dropped,
        merged,
        left,
    })
}

/// The knots and Hermite control points of the spline result of the
/// pieces `parts` on their ranges (mitcad#1938: the parts of a curve that
/// folds over, with a corner where each two meet, [`Made::Spline`]), from
/// the stored knots when given. Each part takes a share of [0, 1] by its
/// length.
fn joined_spline(
    pieces: &[Piece],
    parts: &[usize],
    range: &[(f64, f64)],
    stored: Option<Vec<f64>>,
) -> Result<(Vec<f64>, Vec<P2>), String> {
    let (knots, locals): (Vec<f64>, Vec<Vec<f64>>) = match stored {
        Some(stored) => {
            // A knot listed twice in a row starts the next part.
            let mut segments: Vec<Vec<f64>> = vec![Vec::new()];
            for (j, k) in stored.iter().enumerate() {
                if j > 0 && stored[j - 1] == *k {
                    segments.push(Vec::new());
                }
                segments.last_mut().expect("a segment").push(*k);
            }
            let fits = segments.len() == parts.len()
                && segments
                    .iter()
                    .all(|s| s.len() >= 2 && s[s.len() - 1] > s[0]);
            if !fits {
                return Err(crate::said(
                    "the offset no longer fits: where a curve's offset folds over changed; an \
                     edit of the sketch makes it again",
                    format!(
                        "the offset no longer fits: a curve's offset has {} parts now and its \
                         stored knots {}",
                        parts.len(),
                        segments.len()
                    ),
                ));
            }
            let locals = segments
                .iter()
                .map(|s| {
                    let (a, b) = (s[0], s[s.len() - 1]);
                    s.iter().map(|w| (w - a) / (b - a)).collect()
                })
                .collect();
            (stored, locals)
        }
        None => {
            let locals: Vec<Vec<f64>> = parts
                .iter()
                .map(|&p| adaptive_knots(&pieces[p], range[p].0, range[p].1))
                .collect();
            let lengths: Vec<f64> = parts
                .iter()
                .map(|&p| pieces[p].length(range[p].0, range[p].1).max(1e-12))
                .collect();
            let total: f64 = lengths.iter().sum();
            let mut knots = Vec::new();
            let mut at = 0.0;
            for (t, local) in locals.iter().enumerate() {
                let end = if t + 1 == locals.len() {
                    1.0
                } else {
                    at + lengths[t] / total
                };
                let last = local.len() - 1;
                for (j, w) in local.iter().enumerate() {
                    // The ends exactly, so that a corner is one knot twice.
                    knots.push(match j {
                        0 => at,
                        j if j == last => end,
                        _ => at + w * (end - at),
                    });
                }
                at = end;
            }
            (knots, locals)
        }
    };
    let mut control: Vec<P2> = Vec::new();
    for (&p, local) in parts.iter().zip(&locals) {
        let (u0, u1) = range[p];
        let mut more = hermite(&pieces[p], u0, u1, local);
        if let Some(end) = control.last_mut() {
            // The corner where the two parts' offsets meet: one control
            // point (a triple knot).
            *end = scale(add(*end, more[0]), 0.5);
            more.remove(0);
        }
        control.extend(more);
    }
    Ok((knots, control))
}

/// Computes the offset of a chain of solved curves: `d` to the right of
/// the chain's direction (negative to the left), with what vanishes at the
/// distance left out ([`trim`], mitcad#1234); `name` names a source curve
/// by its index for the errors. With a structure, the joins, the curves
/// that vanish and the spline knots are those of the structure, and a join
/// of another kind or another set of curves vanishing now is an error.
///
/// A curve whose offset folds over in places (its radius of curvature on
/// that side is smaller than the distance: a tight bend of a spline, an
/// ellipse's ends) is cut into parts there ([`split_folds`], mitcad#1938):
/// the stretches that fold over vanish, and the parts on either side meet
/// where their offsets cross, or vanish in turn, as whole curves do. What is
/// left of a curve is its one result, with a corner where its parts meet;
/// a single closed curve so cut is trimmed as a closed chain of its parts.
/// A source that is itself such a result (an offset of an offset,
/// mitcad#6368) is cut at its corners the same way ([`split_corners`]):
/// toward the inside of a corner its parts meet where their offsets cross,
/// toward the outside the offset is refused.
pub fn compute(
    sources: &[(Curve2, bool)],
    d: f64,
    closed: bool,
    structure: Option<&Structure>,
    name: &dyn Fn(usize) -> String,
) -> Result<Computed, String> {
    computed(sources, d, closed, structure, false, false, name)
}

/// [`compute`] with the outer corners sharp, as an offset of lines and
/// arcs made with Corners Sharp joins them (mitcad#1774): where the chain
/// turns away from the offset, the offsets on either side run on to where
/// they cross (along their lines and circles), with no arc about the
/// corner; those joins are [`Join::Trim`] and `corners` is empty. What
/// vanishes is left out as with [`compute`]. A rib grown Normal to Curves
/// takes its far side so (mitcad#2398).
pub fn compute_sharp(
    sources: &[(Curve2, bool)],
    d: f64,
    closed: bool,
    name: &dyn Fn(usize) -> String,
) -> Result<Computed, String> {
    computed(sources, d, closed, None, true, false, name)
}

/// A derived offset computed as the sketch's `SketchOffset::sharp` has it
/// (mitcad#3977): with `sharp`, its outer corners sharp, where the offset
/// of a spline or an ellipse runs on straight along its end tangent to
/// meet its neighbour's (a line's along itself, an arc's round its
/// circle), as [`compute_sharp`] otherwise; but an outer corner whose
/// offsets do not cross however far they run on (a line's offset passing
/// a small arc's circle) keeps its round corner arc (mitcad#4016: an
/// imported offset of lines and arcs has its outer corners so). Without
/// `sharp`, as [`compute`].
pub fn compute_derived(
    sources: &[(Curve2, bool)],
    d: f64,
    closed: bool,
    structure: Option<&Structure>,
    sharp: bool,
    name: &dyn Fn(usize) -> String,
) -> Result<Computed, String> {
    computed(sources, d, closed, structure, sharp, sharp, name)
}

/// [`compute`], its outer corners `sharp` or round; with `run_on`, the
/// offsets of whole splines and ellipses run on along their end tangents
/// ([`Piece::run_on`]).
fn computed(
    sources: &[(Curve2, bool)],
    d: f64,
    closed: bool,
    structure: Option<&Structure>,
    sharp: bool,
    run_on: bool,
    name: &dyn Fn(usize) -> String,
) -> Result<Computed, String> {
    let whole_pieces = pieces_of(sources, d);
    let n = whole_pieces.len();
    let size = chain_size(&whole_pieces);
    let single_closed = n == 1 && sources[0].0.is_closed();
    // Curves another offset made, cut at their corners (mitcad#6368).
    let (cut_pieces, cut_owner, cornered) = split_corners(whole_pieces);
    // A single closed curve whose offset folds over in places (mitcad#1938)
    // or that has corners.
    let alone = single_closed && (cornered || !fold_zones(&cut_pieces[0]).is_empty());
    let closed = closed && !single_closed;
    let (mut pieces, owner) = if single_closed && !alone {
        (cut_pieces, vec![0])
    } else {
        let one = alone && cut_pieces.len() == 1;
        let (pieces, of) = split_folds(cut_pieces, one);
        (pieces, of.into_iter().map(|i| cut_owner[i]).collect())
    };
    // The whole curves that may run on along their end tangents (a curve
    // cut where its offset folds over keeps its parts' ends).
    if run_on && !single_closed {
        for p in pieces.iter_mut().filter(|p| !p.part && !p.extends()) {
            p.run_on = true;
        }
    }
    let trimmed = if single_closed && !alone {
        for p in &pieces {
            p.check_fit()?;
        }
        Trimmed {
            kept: vec![0],
            next: vec![None],
            range: vec![(0.0, 1.0)],
            joins: Vec::new(),
            merged: Vec::new(),
            whole: Vec::new(),
            left: Vec::new(),
        }
    } else {
        let named = |i: usize| name(owner[i]);
        // A derived offset's sharp corners (`run_on`) keep their round
        // corner where the offsets do not cross (mitcad#4016); trim makes
        // those that cross trimmed joins itself.
        let mut trimmed =
            trim(&pieces, d, closed || alone, size, sharp, run_on).map_err(|error| {
                let refused = refusal(&pieces, d, closed || alone, size, &error, &named);
                if refused.nothing_left {
                    format!(
                        "nothing is left of the outline at this distance: {}",
                        refused.reason
                    )
                } else {
                    refused.reason
                }
            })?;
        if sharp && !run_on {
            // The offsets at an outer corner run on to where they cross
            // (trim found it): a corner they share, as at an inner one.
            for join in &mut trimmed.joins {
                if *join == Join::Round {
                    *join = Join::Trim;
                }
            }
        }
        trimmed
    };
    let Collapsed {
        results,
        next,
        joins,
        dropped,
        merged,
        left,
    } = if single_closed && !alone {
        Collapsed {
            results: vec![vec![0]],
            next: vec![None],
            joins: Vec::new(),
            dropped: Vec::new(),
            merged: Vec::new(),
            left: Vec::new(),
        }
    } else {
        collapse(&trimmed, &owner, n, alone, cornered, name)?
    };
    let Trimmed { range, whole, .. } = trimmed;
    // The joins follow the links of the curves that have one after them.
    let links = linked(&next);
    if let Some(s) = structure {
        if s.dropped != dropped {
            let names = |list: &[usize]| {
                let all: Vec<String> = list.iter().map(|i| name(*i)).collect();
                if all.is_empty() {
                    "none".to_owned()
                } else {
                    listed(&all)
                }
            };
            return Err(format!(
                "the offset no longer fits: the curves that vanish at this distance changed \
                 ({} before, {} now); an edit of the sketch makes it again",
                names(&s.dropped),
                names(&dropped)
            ));
        }
        if s.next != next {
            return Err(
                "the offset no longer fits: the curves that follow each other changed (it falls \
                 into other outlines); an edit of the sketch makes it again"
                    .to_owned(),
            );
        }
        // A smooth join and a trimmed one both share a point; only a round
        // corner has a curve of its own (a part of a curve that folds over
        // ends where it is trimmed, mitcad#1938).
        for (j, kind) in joins.iter().enumerate() {
            let round = |join: &Join| *join == Join::Round;
            if s.joins.get(j).map(round) != Some(round(kind)) {
                return Err(format!(
                    "the offset no longer fits: the corner at join {j} changed from {:?} to \
                     {kind:?} (round, trimmed or smooth); offset again",
                    s.joins.get(j)
                ));
            }
        }
    }
    let m = results.len();
    // Round corners about the source's corner.
    let mut corners = Vec::new();
    for (&(j, after), join) in links.iter().zip(&joins) {
        if *join == Join::Round {
            let last = *results[j].last().expect("a piece");
            let (a, b) = (&pieces[last], &pieces[results[after][0]]);
            let (corner, _) = a.source(1.0);
            corners.push((j, round_corner(corner, a.eval(1.0).0, b.eval(0.0).0)));
        }
    }
    // Each result in chain direction: start and end, then its curve.
    let mut ends: Vec<(P2, P2)> = Vec::with_capacity(m);
    for parts in &results {
        for p in parts {
            let (u0, u1) = range[*p];
            if u1 <= u0 {
                return Err(format!(
                    "the offset is larger than {} of the chain",
                    name(owner[*p])
                ));
            }
        }
        let (first, last) = (parts[0], *parts.last().expect("a piece"));
        ends.push((
            pieces[first].eval(range[first].0).0,
            pieces[last].eval(range[last].1).0,
        ));
    }
    // Pieces that meet share one point exactly.
    for (&(j, after), join) in links.iter().zip(&joins) {
        if *join != Join::Round {
            let p = scale(add(ends[j].1, ends[after].0), 0.5);
            ends[j].1 = p;
            ends[after].0 = p;
        }
    }
    let mut made = Vec::with_capacity(m);
    for (k, parts) in results.iter().enumerate() {
        let i = &parts[0];
        let p = &pieces[*i];
        let (from, to) = ends[k];
        made.push(match &p.curve {
            Curve2::Line { .. } => Made::Line(from, to),
            // Round its whole circle (mitcad#1246).
            Curve2::Arc { center, .. } if whole.contains(i) => Made::Circle {
                center: *center,
                radius: p.offset_radius().unwrap_or(0.0),
            },
            Curve2::Circle { center, radius, .. } if single_closed => {
                // Its radius less the distance toward its centre.
                let r = radius - p.left;
                if r <= 0.0 {
                    return Err("the offset is larger than the circle's radius".to_owned());
                }
                Made::Circle {
                    center: *center,
                    radius: r,
                }
            }
            Curve2::Arc { center, .. } => {
                if p.forward {
                    Made::Arc {
                        center: *center,
                        start: from,
                        end: to,
                    }
                } else {
                    Made::Arc {
                        center: *center,
                        start: to,
                        end: from,
                    }
                }
            }
            _ => {
                let stored = structure.and_then(|s| s.knots.get(k).cloned().flatten());
                let (knots, mut control) = joined_spline(&pieces, parts, &range, stored)?;
                let last = control.len() - 1;
                control[0] = from;
                control[last] = if single_closed { from } else { to };
                Made::Spline { knots, control }
            }
        });
    }
    // What of its sources each curve runs over (mitcad#2278).
    let spans = results
        .iter()
        .map(|parts| {
            parts
                .iter()
                .map(|p| {
                    let (u0, u1) = range[*p];
                    // A straight run past a curve's end runs over no more
                    // of its source (mitcad#3977).
                    let (u0, u1) = if pieces[*p].run_on {
                        (u0.clamp(0.0, 1.0), u1.clamp(0.0, 1.0))
                    } else {
                        (u0, u1)
                    };
                    (owner[*p], pieces[*p].t(u0), pieces[*p].t(u1))
                })
                .collect()
        })
        .collect();
    Ok(Computed {
        made,
        ends,
        next,
        joins,
        corners,
        closed,
        dropped,
        merged,
        left,
        spans,
    })
}

/// The curve of a made offset.
pub fn made_curve(made: &Made) -> Curve2 {
    match made {
        Made::Line(a, b) => Curve2::Line { a: *a, b: *b },
        Made::Arc { center, start, end } => {
            let (vs, ve) = (sub(*start, *center), sub(*end, *center));
            let a0 = vs[1].atan2(vs[0]);
            Curve2::Arc {
                center: *center,
                radius: norm(vs),
                start: a0,
                end: angle_after(a0, ve[1].atan2(ve[0])),
            }
        }
        Made::Circle { center, radius } => Curve2::Circle {
            center: *center,
            radius: *radius,
            start: 0.0,
        },
        Made::Spline { knots, control } => Curve2::Nurbs(spline_nurbs(knots, control)),
    }
}
