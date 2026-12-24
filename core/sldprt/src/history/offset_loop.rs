// SPDX-License-Identifier: MIT
//! The offsets of a feature stream's sketch's own curves (kind 47) that
//! keep no chains of segment ids, named by the points their loop data
//! stores (mitcad#5509).
//!
//! An offset's data keeps, before its profile data (`sgPGMProfileData_c`,
//! `sgPGMLoopOffsetData_c`, an `sgPGMLoopOffsetEdgeData_c` per source
//! curve): a u32 count of the offset's source curves and as many ids
//! counting up by one (the offset's own numbering, not the sketch's segment
//! ids), 8 bytes, the signed distance (a double, metres), a point on one of
//! the results and that point's foot on its source (three doubles each, in
//! the sketch's coordinates, z 0), and `02 00` ([`loop_data_at`]). The
//! sources are a chain of the stored count of curves joined end to end
//! through the stored source point, the results such a chain through the
//! stored result point ([`paths`]), paired one to one at the distance as
//! the replay pairs them (`dims::offset_pairs`), the results' free ends at
//! the distance from the sources' ([`fits`]): the one such pair of chains
//! the sketch holds (mitcad#5509, mitcad#5533). Where no one chain of
//! sources has the stored count, several do: each a whole chain of the
//! sketch, paired with one of the results' ([`several`]).
//!
//! The profile data tells more (mitcad#6101): which curves make each chain,
//! the way it runs and the side it is offset to, and with them which of two
//! chains is the source ([`profile`]). The rules above are for data without
//! it.
//!
//! The chains are walked over the sketch's curves as one would see them
//! drawn ([`View`]): a curve drawn over another (a drawn copy of a
//! construction curve, a line drawn over a model edge's) counts once, the
//! sketch's own drawn one; construction and drawn curves join each other
//! (NIST's CTC 5: its sources are a drawn line between two construction
//! lines); splines count where their points lie at the distance within
//! the import's 0.01 mm.
//!
//! *(The private corpus and NIST's models: every one of the 587 copies of
//! such data found keeps the count, the ids counting up, the distance and
//! the two points so; on the sketches read, the result point lies on a
//! curve of the offset's results and the source point on the curve it is
//! an offset of, as the chains of the offsets mitcad#5462 reads show (NIST's
//! CTC 2: its 8 mm offset's results and sources). The compressed block that
//! follows the data in a compound file (an XT body whose edges carry an
//! `EDGE_ID_` attribute) holds the outline of the face the sketch lies on,
//! not the offset's loop, and is followed by references to the body's edges
//! of that face; in the record container the data is followed by the
//! sketch's closed loops, each a list of handles by line and circle place,
//! then the chains of the contours a feature chose.)*

use super::archive::{f64_at, find, u32_at};
use super::sketch::{Curve, Point, Sketch, Spline};

mod profile;
#[cfg(test)]
mod profile_tests;

/// How near a stored point lies to a curve, and two curves' ends to each
/// other, to count as on it or joined (metres): the dimensions' 0.01 µm.
const ON: f64 = 1e-8;

/// The most source curves an offset's data is read with.
const MOST: usize = 1000;

/// How near a result's points lie at the distance from its sources, and
/// its free ends at the distance from theirs, where a spline is among them
/// or the ends are compared (metres): the import's geometric tolerance,
/// 0.01 mm (mitcad#224). A spline's offset is kept as a spline near it.
const NEAR: f64 = 1e-5;

/// The most steps the walks for one offset's chains take; an offset whose
/// sketch branches so often that they run out is left out.
const STEPS: usize = 20_000;

/// The most ways of making up several chains' sources looked at.
const WAYS: usize = 50;

/// How many points of each result are checked to lie at the distance from
/// the sources where a spline is among them.
const SAMPLES: usize = 16;

/// Each chain of an offset: its sources and their results.
pub(super) type Chains = Vec<(Vec<usize>, Vec<usize>)>;

/// An offset's loop data ([`loop_data_at`]).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LoopData {
    /// The signed distance (metres).
    pub distance: f64,
    /// A point on one of the offset's results; where the two points lie on
    /// splines, on the source ([`profile`], mitcad#6101).
    pub result: Point,
    /// That point's foot on the result's source; where the two points lie
    /// on splines, the point of the result square to it.
    pub source: Point,
    /// The counts the data can be read with: the id lists that end 8 bytes
    /// before the distance (a u32 count, the ids counting up by one). One
    /// in all the data seen; more where an id equals a shorter count.
    pub counts: Vec<usize>,
}

/// An offset's loop data whose distance is at `q` (see the module docs);
/// None where `d` is not laid out so there.
pub(super) fn loop_data_at(d: &[u8], q: usize) -> Option<LoopData> {
    let distance = f64_at(d, q)?;
    if !distance.is_finite() || d.get(q + 56..q + 58)? != [2, 0] {
        return None;
    }
    let point = |at: usize| -> Option<Point> {
        let (x, y, z) = (f64_at(d, at)?, f64_at(d, at + 8)?, f64_at(d, at + 16)?);
        (x.is_finite() && y.is_finite() && z == 0.0).then_some(Point { x, y })
    };
    let result = point(q + 8)?;
    let source = point(q + 32)?;
    let end = q.checked_sub(8)?;
    let counts: Vec<usize> = (1..=MOST)
        .filter(|&n| {
            let Some(at) = end.checked_sub(4 * n + 4) else {
                return false;
            };
            u32_at(d, at).and_then(|c| usize::try_from(c).ok()) == Some(n)
                && u32_at(d, at + 4).is_some_and(|first| {
                    (1..n).all(|i| {
                        u32_at(d, at + 4 + 4 * i)
                            .is_some_and(|id| u64::from(id) == u64::from(first) + i as u64)
                    })
                })
        })
        .collect();
    (!counts.is_empty()).then_some(LoopData {
        distance,
        result,
        source,
        counts,
    })
}

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// A circle's or arc's centre and radius.
fn round(s: &Sketch, k: usize) -> Option<(Point, f64)> {
    let (rim, center) = match s.curves.get(k)? {
        Curve::Arc { start, center, .. } => (*start, *center),
        Curve::Circle { center, seam } => (*seam, *center),
        _ => return None,
    };
    let c = *s.points.get(center)?;
    Some((c, distance(*s.points.get(rim)?, c)))
}

/// How far the point `p` lies from the curve `k` of `s`: from a line
/// between its ends, a circle, an arc within its sweep (counter-clockwise
/// from its start to its end) or a spline; past a line's or an arc's ends,
/// from the nearer end. None for a curve of points the sketch lacks.
fn foot_distance(s: &Sketch, k: usize, p: Point) -> Option<f64> {
    match *s.curves.get(k)? {
        Curve::Line { start, end } => {
            let (a, b) = (*s.points.get(start)?, *s.points.get(end)?);
            let len = distance(a, b);
            if len <= ON {
                return Some(distance(a, p));
            }
            let (ux, uy) = ((b.x - a.x) / len, (b.y - a.y) / len);
            let along = (p.x - a.x) * ux + (p.y - a.y) * uy;
            Some(if along < 0.0 {
                distance(a, p)
            } else if along > len {
                distance(b, p)
            } else {
                ((p.x - a.x) * uy - (p.y - a.y) * ux).abs()
            })
        }
        Curve::Circle { .. } => round(s, k).map(|(c, r)| (distance(p, c) - r).abs()),
        Curve::Arc { start, end, .. } => {
            let (c, r) = round(s, k)?;
            let (a, b) = (*s.points.get(start)?, *s.points.get(end)?);
            let turn = std::f64::consts::TAU;
            let angle = |q: Point| (q.y - c.y).atan2(q.x - c.x);
            let sweep = (angle(b) - angle(a)).rem_euclid(turn);
            let at = (angle(p) - angle(a)).rem_euclid(turn);
            let slack = ON / r.max(ON);
            Some(if at <= sweep + slack || at >= turn - slack {
                (distance(p, c) - r).abs()
            } else {
                distance(p, a).min(distance(p, b))
            })
        }
        Curve::Spline { index, .. } => {
            let sp = spline(s, index)?;
            // The nearest of its points at even parameter steps, then a
            // search between that point's neighbours.
            const STEPS_ON: usize = 400;
            let at = |t: f64| distance(sp.point(t), p);
            let best = (0..=STEPS_ON).min_by(|&i, &j| {
                at(i as f64 / STEPS_ON as f64).total_cmp(&at(j as f64 / STEPS_ON as f64))
            })?;
            let mut lo = best.saturating_sub(1) as f64 / STEPS_ON as f64;
            let mut hi = (best + 1).min(STEPS_ON) as f64 / STEPS_ON as f64;
            for _ in 0..60 {
                let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                if at(m1) < at(m2) {
                    hi = m2;
                } else {
                    lo = m1;
                }
            }
            Some(at((lo + hi) / 2.0))
        }
    }
}

/// The spline `index` of `s` where its knots and control points make a
/// curve ([`Spline::point`] is defined on it).
fn spline(s: &Sketch, index: usize) -> Option<&Spline> {
    s.splines
        .get(index)
        .filter(|sp| sp.poles.len() > sp.degree && sp.knots.len() == sp.poles.len() + sp.degree + 1)
}

/// Whether the point `p` lies on the curve `k` of `s` (within [`ON`]).
fn holds(s: &Sketch, k: usize, p: Point) -> bool {
    foot_distance(s, k, p).is_some_and(|d| d <= ON)
}

/// A line's, arc's or spline's end points; none for circles.
fn ends(s: &Sketch, k: usize) -> Option<[usize; 2]> {
    match s.curves.get(k)? {
        Curve::Line { start, end }
        | Curve::Arc { start, end, .. }
        | Curve::Spline { start, end, .. } => Some([*start, *end]),
        Curve::Circle { .. } => None,
    }
}

/// Whether the points numbered `a` and `b` are one (by number or within
/// [`ON`]).
fn joined(s: &Sketch, a: usize, b: usize) -> bool {
    a == b
        || matches!((s.points.get(a), s.points.get(b)),
            (Some(&p), Some(&q)) if distance(p, q) <= ON)
}

/// Whether the curves `i` and `j` are drawn over each other: of one kind,
/// their ends at one place (an arc's in its sense, about one centre), a
/// circle's centre and radius one, a spline's curve one.
fn same_place(s: &Sketch, i: usize, j: usize) -> bool {
    let at = |p: usize| s.points.get(p).copied();
    let near = |a: Option<Point>, b: Option<Point>| match (a, b) {
        (Some(a), Some(b)) => distance(a, b) <= ON,
        _ => false,
    };
    match (s.curves.get(i), s.curves.get(j)) {
        (Some(&Curve::Line { start: a, end: b }), Some(&Curve::Line { start: c, end: d })) => {
            (near(at(a), at(c)) && near(at(b), at(d))) || (near(at(a), at(d)) && near(at(b), at(c)))
        }
        (
            Some(&Curve::Arc {
                start: a,
                end: b,
                center: o,
            }),
            Some(&Curve::Arc {
                start: c,
                end: d,
                center: q,
            }),
        ) => near(at(a), at(c)) && near(at(b), at(d)) && near(at(o), at(q)),
        (Some(Curve::Circle { .. }), Some(Curve::Circle { .. })) => {
            matches!((round(s, i), round(s, j)),
                (Some((c, r)), Some((d, q))) if distance(c, d) <= ON && (r - q).abs() <= ON)
        }
        (
            Some(&Curve::Spline {
                start: a,
                end: b,
                index: x,
            }),
            Some(&Curve::Spline {
                start: c,
                end: d,
                index: y,
            }),
        ) => {
            let (Some(p), Some(q)) = (s.splines.get(x), s.splines.get(y)) else {
                return false;
            };
            (near(at(a), at(c)) && near(at(b), at(d)) && same_curve(p, q))
                || (near(at(a), at(d)) && near(at(b), at(c)) && same_curve(p, &q.reversed()))
        }
        _ => false,
    }
}

/// Whether two splines are one curve run one way: their control points one
/// by one within [`ON`], their knots at the same parts of their ranges. (A
/// spline written twice keeps its values within rounding.)
fn same_curve(p: &Spline, q: &Spline) -> bool {
    if p.degree != q.degree
        || p.poles.len() != q.poles.len()
        || p.knots.len() != q.knots.len()
        || !p.valid()
    {
        return false;
    }
    let part = |sp: &Spline, i: usize| {
        let (lo, hi) = sp.range();
        (sp.knots[i] - lo) / (hi - lo)
    };
    p.poles
        .iter()
        .zip(&q.poles)
        .all(|(&a, &b)| distance(a, b) <= ON)
        && (0..p.knots.len()).all(|i| (part(p, i) - part(q, i)).abs() <= 1e-9)
}

/// Whether the curves `i` and `j`, drawn over each other, run opposite
/// ways: a line's or a spline's start at the other's end.
fn opposite(s: &Sketch, i: usize, j: usize) -> bool {
    matches!((ends(s, i), ends(s, j)), (Some(a), Some(b)) if !joined(s, a[0], b[0]))
}

/// Whether the curve `k` is construction geometry.
fn construction(s: &Sketch, k: usize) -> bool {
    s.construction.get(k).copied().unwrap_or(false)
}

/// Whether the curve `k` is projected or converted from a reference.
fn projected(s: &Sketch, k: usize) -> bool {
    s.projected.get(k).copied().unwrap_or(false)
}

/// The replay's pairing of an offset's results with its sources at a
/// distance (`dims::offset_pairs`).
pub(super) type Pairs = fn(&Sketch, &[usize], &[usize], f64) -> bool;

/// A sketch's curves as one sees them drawn: of the curves drawn over each
/// other ([`same_place`]) one, the sketch's own before one projected or
/// converted from a reference, a drawn one before construction, else the
/// first.
struct View<'a> {
    s: &'a Sketch,
    /// The curves taken, by number, in order.
    taken: Vec<usize>,
    /// Per curve of the sketch: whether it is taken.
    kept: Vec<bool>,
    /// Per curve taken: whether one drawn over it runs the other way.
    either: Vec<bool>,
}

impl<'a> View<'a> {
    fn new(s: &'a Sketch) -> Self {
        let mut order: Vec<usize> = (0..s.curves.len()).collect();
        order.sort_by_key(|&k| (projected(s, k), construction(s, k), k));
        let mut taken: Vec<usize> = Vec::new();
        let mut either = vec![false; s.curves.len()];
        for k in order {
            match taken.iter().find(|&&j| same_place(s, k, j)) {
                Some(&j) => either[j] |= opposite(s, k, j),
                None => taken.push(k),
            }
        }
        taken.sort_unstable();
        let mut kept = vec![false; s.curves.len()];
        for &k in &taken {
            kept[k] = true;
        }
        View {
            s,
            taken,
            kept,
            either,
        }
    }

    /// The curves taken that hold the point `p`.
    fn holders(&self, p: Point) -> Vec<usize> {
        self.taken
            .iter()
            .copied()
            .filter(|&k| holds(self.s, k, p))
            .collect()
    }

    /// The curves taken other than `k` with an end at the point numbered
    /// `at` ([`joined`]), each with that end (0 its start, 1 its end); only
    /// those of the construction kind `kind` where it is given.
    fn meeting(&self, k: usize, at: usize, kind: Option<bool>) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for &j in &self.taken {
            if j == k || kind.is_some_and(|c| construction(self.s, j) != c) {
                continue;
            }
            let Some(e) = ends(self.s, j) else {
                continue;
            };
            for (side, &q) in e.iter().enumerate() {
                if joined(self.s, q, at) {
                    out.push((j, side));
                }
            }
        }
        out
    }
}

/// The whole chain through the curve `k` of the view: the curves joined
/// end to end with it, each joint joining exactly two of them (counting
/// only those of the construction kind `kind` where it is given), in their
/// order: `k` alone for a circle, the closed loop or the open chain it lies
/// in otherwise. None where the walk meets a curve twice without closing
/// (a figure eight) or runs past [`MOST`] curves.
fn chain(v: &View, k: usize, kind: Option<bool>) -> Option<Vec<usize>> {
    let s = v.s;
    let Some(first) = ends(s, k) else {
        return Some(vec![k]);
    };
    // The curves from `k` on past its end `side`, and whether they come
    // back to `k` (a closed loop).
    let walk = |side: usize| -> Option<(Vec<usize>, bool)> {
        let mut list: Vec<usize> = Vec::new();
        let mut cur = k;
        let mut at = first[side];
        loop {
            let m = v.meeting(cur, at, kind);
            let [(j, end)] = m[..] else {
                return Some((list, false));
            };
            if j == k {
                return Some((list, true));
            }
            if list.contains(&j) || list.len() >= MOST {
                return None;
            }
            list.push(j);
            cur = j;
            at = ends(s, j)?[1 - end];
        }
    };
    let (forward, closed) = walk(1)?;
    if closed {
        let mut out = vec![k];
        out.extend(forward);
        return Some(out);
    }
    let (backward, _) = walk(0)?;
    let mut out: Vec<usize> = backward.into_iter().rev().collect();
    out.push(k);
    out.extend(forward);
    // An open chain whose two walks met the same curve is no chain.
    let mut sorted = out.clone();
    sorted.sort_unstable();
    sorted.dedup();
    (sorted.len() == out.len()).then_some(out)
}

/// The free ends of the chain `c` (its curves in their order), as point
/// numbers: the first curve's end that does not meet the second, the last
/// one's that does not meet the one before. None for a closed chain (a
/// circle, a loop).
fn free_ends(s: &Sketch, c: &[usize]) -> Option<[usize; 2]> {
    let first = ends(s, *c.first()?)?;
    let last = ends(s, *c.last()?)?;
    let [back, front] = if c.len() == 1 {
        first
    } else {
        let free = |e: [usize; 2], other: usize| -> Option<usize> {
            let o = ends(s, other)?;
            let mut loose = e
                .into_iter()
                .filter(|&p| !o.iter().any(|&q| joined(s, p, q)));
            let p = loose.next()?;
            loose.next().is_none().then_some(p)
        };
        [free(first, c[1])?, free(last, c[c.len() - 2])?]
    };
    (!joined(s, back, front)).then_some([back, front])
}

/// The chains of `n` curves of the view through its curve `k`, each in its
/// order with whether it is closed; a curve may meet several others at a
/// joint (a T, construction and drawn curves together), each way is a
/// chain. None where the walks take more than `steps` steps.
fn paths(v: &View, k: usize, n: usize, steps: &mut usize) -> Option<Vec<(Vec<usize>, bool)>> {
    if n == 0 || !v.kept.get(k).copied().unwrap_or(false) {
        return Some(Vec::new());
    }
    let Some(e) = ends(v.s, k) else {
        return Some(if n == 1 {
            vec![(vec![k], true)]
        } else {
            Vec::new()
        });
    };
    let mut found: Vec<(Vec<usize>, bool)> = Vec::new();
    let mut walk = Walk {
        v,
        n,
        steps: &mut *steps,
        found: &mut found,
    };
    let mut c = std::collections::VecDeque::from([k]);
    walk.front(&mut c, e[0], e[1])?;
    // A closed loop is walked from each of its ends: kept once.
    let mut out: Vec<(Vec<usize>, bool)> = Vec::new();
    let mut keys: Vec<Vec<usize>> = Vec::new();
    for (c, closed) in found {
        let mut key = c.clone();
        key.sort_unstable();
        if !keys.contains(&key) {
            keys.push(key);
            out.push((c, closed));
        }
    }
    Some(out)
}

/// The walks of [`paths`].
struct Walk<'v, 'a, 's> {
    v: &'v View<'a>,
    n: usize,
    steps: &'s mut usize,
    found: &'s mut Vec<(Vec<usize>, bool)>,
}

impl Walk<'_, '_, '_> {
    /// One step less; None where none is left.
    fn step(&mut self) -> Option<()> {
        *self.steps = self.steps.checked_sub(1)?;
        Some(())
    }

    /// The chain `c`, its back end at the point `back` and its front end at
    /// `front`, made longer at its front, and at its back for each length.
    fn front(
        &mut self,
        c: &mut std::collections::VecDeque<usize>,
        back: usize,
        front: usize,
    ) -> Option<()> {
        self.step()?;
        self.back(c, back, front)?;
        if c.len() == self.n {
            return Some(());
        }
        let last = *c.back()?;
        for (j, side) in self.v.meeting(last, front, None) {
            if c.contains(&j) {
                continue;
            }
            let other = ends(self.v.s, j)?[1 - side];
            c.push_back(j);
            self.front(c, back, other)?;
            c.pop_back();
        }
        Some(())
    }

    /// The chain `c` made longer at its back to [`Walk::n`] curves.
    fn back(
        &mut self,
        c: &mut std::collections::VecDeque<usize>,
        back: usize,
        front: usize,
    ) -> Option<()> {
        self.step()?;
        if c.len() == self.n {
            let closed = joined(self.v.s, back, front);
            self.found.push((c.iter().copied().collect(), closed));
            return Some(());
        }
        let first = *c.front()?;
        for (j, side) in self.v.meeting(first, back, None) {
            if c.contains(&j) {
                continue;
            }
            let other = ends(self.v.s, j)?[1 - side];
            c.push_front(j);
            self.back(c, other, front)?;
            c.pop_front();
        }
        Some(())
    }
}

/// Points along the curve `k` of `s` between its ends (a circle's all
/// round), [`SAMPLES`] less one of them.
fn samples(s: &Sketch, k: usize) -> Vec<Point> {
    let m = SAMPLES;
    let along = |i: usize| i as f64 / m as f64;
    match s.curves.get(k) {
        Some(&Curve::Line { start, end }) => match (s.points.get(start), s.points.get(end)) {
            (Some(&a), Some(&b)) => (1..m)
                .map(|i| Point {
                    x: a.x + (b.x - a.x) * along(i),
                    y: a.y + (b.y - a.y) * along(i),
                })
                .collect(),
            _ => Vec::new(),
        },
        Some(&Curve::Spline { index, .. }) => spline(s, index)
            .map(|sp| (1..m).map(|i| sp.point(along(i))).collect())
            .unwrap_or_default(),
        Some(&Curve::Circle { .. }) | Some(&Curve::Arc { .. }) => {
            let Some((c, r)) = round(s, k) else {
                return Vec::new();
            };
            let turn = std::f64::consts::TAU;
            let (a0, sweep) = match s.curves[k] {
                Curve::Arc { start, end, .. } => {
                    let (Some(&a), Some(&b)) = (s.points.get(start), s.points.get(end)) else {
                        return Vec::new();
                    };
                    let a0 = (a.y - c.y).atan2(a.x - c.x);
                    (a0, ((b.y - c.y).atan2(b.x - c.x) - a0).rem_euclid(turn))
                }
                _ => (0.0, turn),
            };
            (1..m)
                .map(|i| {
                    let t = a0 + sweep * along(i);
                    Point {
                        x: c.x + r * t.cos(),
                        y: c.y + r * t.sin(),
                    }
                })
                .collect()
        }
        None => Vec::new(),
    }
}

/// How far the chain `c` reaches: its extent along x and y together, from
/// its curves' ends and points ([`samples`]). Of a closed chain and its
/// offset at a distance, the one outside reaches further.
fn reach(s: &Sketch, c: &[usize]) -> f64 {
    let mut points: Vec<Point> = Vec::new();
    for &k in c {
        points.extend(samples(s, k));
        if let Some(e) = ends(s, k) {
            points.extend(e.iter().filter_map(|&p| s.points.get(p).copied()));
        }
    }
    let extent = |f: fn(&Point) -> f64| {
        let (lo, hi) = points
            .iter()
            .map(f)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
        hi - lo
    };
    extent(|p| p.x) + extent(|p| p.y)
}

/// Whether the results `res` are the offset of the sources `src` at the
/// distance `gap`: as many, none of them a source, each line, arc or
/// circle paired with one source as the replay pairs them (`pairs`); where
/// a spline is among them, each result's points within [`NEAR`] of the
/// distance from the sources. Open chains: each free end of the results at
/// the distance from one of the sources' (an open chain's ends move square
/// to it).
fn fits(s: &Sketch, src: &[usize], res: &[usize], closed: bool, gap: f64, pairs: Pairs) -> bool {
    if src.len() != res.len() || src.iter().any(|k| res.contains(k)) {
        return false;
    }
    // An offset keeps each curve's kind: as many lines, arcs, circles and
    // splines on each side.
    let kinds = |c: &[usize]| {
        let mut n = [0usize; 4];
        for &k in c {
            match s.curves.get(k) {
                Some(Curve::Line { .. }) => n[0] += 1,
                Some(Curve::Arc { .. }) => n[1] += 1,
                Some(Curve::Circle { .. }) => n[2] += 1,
                Some(Curve::Spline { .. }) => n[3] += 1,
                None => return None,
            }
        }
        Some(n)
    };
    if kinds(src).is_none() || kinds(src) != kinds(res) {
        return false;
    }
    let plain = src.iter().chain(res).all(|&k| {
        matches!(
            s.curves.get(k),
            Some(Curve::Line { .. } | Curve::Arc { .. } | Curve::Circle { .. })
        )
    });
    let paired = if plain {
        pairs(s, src, res, gap)
    } else {
        res.iter().all(|&r| {
            let points = samples(s, r);
            !points.is_empty()
                && points.iter().all(|&p| {
                    src.iter()
                        .filter_map(|&k| foot_distance(s, k, p))
                        .min_by(f64::total_cmp)
                        .is_some_and(|d| (d - gap).abs() <= NEAR)
                })
        })
    };
    if !paired || closed {
        return paired;
    }
    ends_square(s, src, res, gap, NEAR)
}

/// Whether each free end of the open chain `res` lies at the distance `gap`
/// from one of `src`'s, within `within` (an open chain's ends move square to
/// it).
fn ends_square(s: &Sketch, src: &[usize], res: &[usize], gap: f64, within: f64) -> bool {
    let (Some(a), Some(b)) = (free_ends(s, src), free_ends(s, res)) else {
        return false;
    };
    b.iter().all(|&q| {
        a.iter().any(|&p| {
            matches!((s.points.get(p), s.points.get(q)),
                (Some(&x), Some(&y)) if (distance(x, y) - gap).abs() <= within)
        })
    })
}

/// Adds `chains` to `found` unless an offset of the same sources and
/// results is there.
fn add(found: &mut Vec<Chains>, chains: Chains) {
    let key = |c: &Chains| {
        let mut a: Vec<usize> = c.iter().flat_map(|(s, _)| s.iter().copied()).collect();
        let mut b: Vec<usize> = c.iter().flat_map(|(_, r)| r.iter().copied()).collect();
        a.sort_unstable();
        b.sort_unstable();
        (a, b)
    };
    let k = key(&chains);
    if !found.iter().any(|f| key(f) == k) {
        found.push(chains);
    }
}

/// The offsets one chain of the stored count of curves through a curve
/// that holds the stored source point (`sources`) and one through a curve
/// that holds the result point (`results`) make ([`paths`], [`fits`]).
/// None where the walks run out of steps.
fn one_chain(
    v: &View,
    data: &LoopData,
    sources: &[usize],
    results: &[usize],
    gap: f64,
    pairs: Pairs,
    steps: &mut usize,
) -> Option<Vec<Chains>> {
    let mut found: Vec<Chains> = Vec::new();
    for &n in &data.counts {
        let mut tos = Vec::new();
        for &b in results {
            tos.push((b, paths(v, b, n, steps)?));
        }
        for &a in sources {
            let froms = paths(v, a, n, steps)?;
            for (src, src_closed) in &froms {
                for (b, chains) in &tos {
                    if *b == a {
                        continue;
                    }
                    for (res, res_closed) in chains {
                        if src_closed == res_closed && fits(v.s, src, res, *src_closed, gap, pairs)
                        {
                            add(&mut found, vec![(src.clone(), res.clone())]);
                        }
                    }
                }
            }
        }
    }
    Some(found)
}

/// The offsets of several chains: each a whole chain of the view (of any
/// construction kind, or of its own: [`chain`]) paired at the distance
/// with another ([`fits`]), one of them through a curve that holds the
/// stored source point and its results' through one that holds the result
/// point, the others making up the stored count, closed ones offset to the
/// same side, outwards or inwards ([`reach`]) *(the private corpus: four
/// circles of 7 mm each offset by 28 mm to one about its centre, eight of
/// 17.5 mm by 11 mm inwards; mitcad#5533)*. None where the ways to make up
/// the count run past [`WAYS`] or the steps run out.
fn several(
    v: &View,
    data: &LoopData,
    sources: &[usize],
    results: &[usize],
    gap: f64,
    pairs: Pairs,
    steps: &mut usize,
) -> Option<Vec<Chains>> {
    let s = v.s;
    let mut units: Vec<Vec<usize>> = Vec::new();
    let mut keys: Vec<Vec<usize>> = Vec::new();
    let mut covered = [vec![false; s.curves.len()], vec![false; s.curves.len()]];
    for &k in &v.taken {
        for (i, kind) in [None, Some(construction(s, k))].into_iter().enumerate() {
            if covered[i][k] {
                continue;
            }
            let Some(c) = chain(v, k, kind) else {
                continue;
            };
            for &x in &c {
                covered[i][x] = true;
            }
            let mut key = c.clone();
            key.sort_unstable();
            if !keys.contains(&key) {
                keys.push(key);
                units.push(c);
            }
        }
    }
    // The pairs of whole chains at the distance.
    let mut matched: Vec<(usize, usize)> = Vec::new();
    for (i, u) in units.iter().enumerate() {
        for (j, w) in units.iter().enumerate() {
            if i == j || u.len() != w.len() {
                continue;
            }
            let closed = free_ends(s, u).is_none();
            if closed == free_ends(s, w).is_none() && fits(s, u, w, closed, gap, pairs) {
                matched.push((i, j));
            }
        }
    }
    // Whether a pair of closed chains is offset outwards (its results reach
    // further); None for open ones.
    let outward = |(i, j): (usize, usize)| -> Option<bool> {
        let (u, w) = (&units[i], &units[j]);
        (free_ends(s, u).is_none() && free_ends(s, w).is_none()).then(|| reach(s, w) > reach(s, u))
    };
    let mut found: Vec<Chains> = Vec::new();
    for &n in &data.counts {
        for &(i, j) in &matched {
            let (u, w) = (&units[i], &units[j]);
            if u.len() >= n
                || !u.iter().any(|k| sources.contains(k))
                || !w.iter().any(|k| results.contains(k))
            {
                continue;
            }
            // Closed chains go the way the one through the stored points
            // goes: a circle paired both ways (each the other's offset) is
            // taken one way.
            let side = outward((i, j));
            let rest: Vec<(usize, usize)> = matched
                .iter()
                .copied()
                .filter(|&p| side.is_none() || outward(p).is_none_or(|o| Some(o) == side))
                .collect();
            let mut used = vec![false; s.curves.len()];
            for &k in u.iter().chain(w) {
                used[k] = true;
            }
            let mut ways: Vec<Vec<(usize, usize)>> = Vec::new();
            let mut way = Vec::new();
            let mut pick = Pick {
                units: &units,
                matched: &rest,
                used: &mut used,
                way: &mut way,
                ways: &mut ways,
                steps: &mut *steps,
            };
            pick.from(0, n - u.len())?;
            for way in ways {
                let mut chains = vec![(u.clone(), w.clone())];
                chains.extend(
                    way.iter()
                        .map(|&(a, b)| (units[a].clone(), units[b].clone())),
                );
                add(&mut found, chains);
            }
            if found.len() > WAYS {
                return None;
            }
        }
    }
    Some(found)
}

/// The choice of [`several`]'s other chains.
struct Pick<'p> {
    units: &'p [Vec<usize>],
    matched: &'p [(usize, usize)],
    used: &'p mut [bool],
    way: &'p mut Vec<(usize, usize)>,
    ways: &'p mut Vec<Vec<(usize, usize)>>,
    steps: &'p mut usize,
}

impl Pick<'_> {
    /// The pairs of chains from the `at`-th on, of no curve used, with
    /// `need` sources together; None past [`WAYS`] ways or out of steps.
    fn from(&mut self, at: usize, need: usize) -> Option<()> {
        *self.steps = self.steps.checked_sub(1)?;
        if need == 0 {
            if self.ways.len() >= WAYS {
                return None;
            }
            self.ways.push(self.way.clone());
            return Some(());
        }
        let units = self.units;
        for i in at..self.matched.len() {
            let (a, b) = self.matched[i];
            let (u, w) = (&units[a], &units[b]);
            if u.len() > need || u.iter().chain(w).any(|&k| self.used[k]) {
                continue;
            }
            for &k in u.iter().chain(w) {
                self.used[k] = true;
            }
            self.way.push((a, b));
            let next = self.from(i + 1, need - u.len());
            self.way.pop();
            for &k in u.iter().chain(w) {
                self.used[k] = false;
            }
            next?;
        }
        Some(())
    }
}

/// The offset whose loop data is `data` and distance `gap`, named by the
/// stored points (see the module docs): the one offset of one chain
/// ([`one_chain`]), else of several ([`several`]). None where there is
/// none, more than one, or the walks run out of steps.
fn by_points(v: &View, data: &LoopData, gap: f64, pairs: Pairs) -> Option<Chains> {
    let sources = v.holders(data.source);
    let results = v.holders(data.result);
    if sources.is_empty() || results.is_empty() {
        return None;
    }
    let mut steps = STEPS;
    let mut found = one_chain(v, data, &sources, &results, gap, pairs, &mut steps)?;
    if found.is_empty() {
        found = several(v, data, &sources, &results, gap, pairs, &mut steps)?;
    }
    match found.len() {
        1 => found.pop(),
        _ => None,
    }
}

/// The chains of sources and results of an offset of the sketch's own
/// curves whose distance is `value` (metres), named by its loop data in
/// `d[from..to]` (see the module docs): the first loop data of that
/// distance whose profile data and stored points name one offset
/// ([`profile::by_profile`]; [`by_points`] where no profile data follows)
/// that an offset already given (`given`, `dims::offset_key`) does not take. None
/// where no data is so.
pub(super) fn named(
    d: &[u8],
    from: usize,
    to: usize,
    s: &Sketch,
    value: f64,
    given: &[Vec<usize>],
    pairs: Pairs,
) -> Option<Chains> {
    let to = to.min(d.len());
    let mut view: Option<View> = None;
    for sign in [1.0, -1.0] {
        let key = (sign * value).to_le_bytes();
        let mut at = from;
        while let Some(q) = find(&d[..to], &key, at) {
            at = q + 1;
            let Some(data) = loop_data_at(d, q).filter(|x| x.distance.abs() == value) else {
                continue;
            };
            let v = view.get_or_insert_with(|| View::new(s));
            let chains = match profile::profile_at(d, q) {
                Some(p) => profile::by_profile(v, &data, &p, value, pairs),
                None => by_points(v, &data, value, pairs),
            };
            let Some(chains) = chains else {
                continue;
            };
            if !given.contains(&super::dims::offset_key(&chains)) {
                return Some(chains);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::archive::Node;
    use super::super::dims::{HandleTags, feature_sketch};
    use super::*;
    use serde_json::json;

    /// Bytes from their hex digits.
    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("hex digits"))
            .collect()
    }

    /// A sketch of the points `points` and the curves `lines` (pairs of
    /// point numbers), `construction` marking which are construction lines.
    fn sketch(points: &[(f64, f64)], lines: &[(usize, usize)], construction: &[bool]) -> Sketch {
        Sketch {
            points: points.iter().map(|&(x, y)| Point { x, y }).collect(),
            curves: lines
                .iter()
                .map(|&(start, end)| Curve::Line { start, end })
                .collect(),
            construction: construction.to_vec(),
            ..Sketch::default()
        }
    }

    /// A part of the private corpus saved in a compound file: the node of
    /// its sketch offset `D8` (kind 47, 8 mm), from 8 bytes before its
    /// class tag.
    const COMPOUND_NODE: &str = "7444696d0000000023815b80fffeff02440038000000000000000040ffffffff000000000000fca9f1d24d62803f0000005900000000000000000000000000000000002f000000020000000000000000000000010003000000000000000000ffffffff0000000000000000000000";

    /// The same part's loop data of that offset: the count 5 and the ids 5
    /// to 9, the distance (-8 mm), the result point (-80.249, 21.782) mm
    /// and its foot (-72.249, 21.782) mm, the profile data with its five
    /// edges' data, and the distance again with `45 02`. No chain follows.
    const COMPOUND_LOOP: &str = "0500000005000000060000000700000008000000090000000000000000000000fca9f1d24d6280bf7c5a6d662e8bb4bf74b2bedc254e963f00000000000000003c250face47eb2bf74b2bedc254e963f00000000000000000200ffff01001200736750474d50726f66696c65446174615f630100ffff01001500736750474d4c6f6f704f6666736574446174615f6305000000090000000500ffff01001900736750474d4c6f6f704f666673657445646765446174615f63c40600006485c40600006485c40600006485c40600006485e00600004502fca9f1d24d6280bf";

    /// The same part's sketch: its 19 points (metres, as stored) and its
    /// ten lines (segment ids 8, 10, 11, 12 and 14, an open chain of five,
    /// and 15 to 19, the same chain 8 mm outwards); the lines it projects
    /// from the body's edges are not read.
    fn compound_sketch() -> Sketch {
        let points = [
            (-0.07224873734152922, 0.0),
            (-0.07224873734152922, 0.04025126265847088),
            (-0.1, 0.0),
            (0.0, 0.0),
            (-0.043000000000000003, 0.065),
            (-0.0475, 0.065),
            (-0.03850000000000001, 0.065),
            (-0.013751262658471148, 0.040251262658470885),
            (0.0, 0.0),
            (8.251512482762589e-34, 0.08800000000000001),
            (-0.010000000000000009, 0.07300000000000001),
            (-0.010000000000000009, 0.06775000000000002),
            (-0.08024873734152921, 0.0),
            (1.887123842462092e-34, 0.04025126265847089),
            (-0.08024873734152921, 0.04356497115745564),
            (-0.05081370849898484, 0.07300000000000001),
            (-0.03518629150101524, 0.07300000000000001),
            (-0.010437554159486368, 0.04825126265847088),
            (0.0, 0.04825126265847088),
        ];
        let lines = [
            (0, 1),
            (1, 5),
            (5, 6),
            (6, 7),
            (7, 13),
            (12, 14),
            (14, 15),
            (15, 16),
            (16, 17),
            (17, 18),
        ];
        let mut s = sketch(&points, &lines, &[false; 10]);
        s.segment_ids = [8, 10, 11, 12, 14, 15, 16, 17, 18, 19]
            .iter()
            .map(|&id| vec![id])
            .collect();
        s
    }

    /// The loop data's layout (mitcad#5509) on the compound part's bytes:
    /// its count, distance and two points.
    #[test]
    fn an_offset_s_loop_data() {
        let d = hex(COMPOUND_LOOP);
        let data = loop_data_at(&d, 32).expect("loop data");
        assert_eq!(data.counts, [5]);
        assert!((data.distance + 0.008).abs() < 1e-15);
        assert!((data.result.x + 0.08024873734152921).abs() < 1e-15);
        assert!((data.source.x + 0.07224873734152922).abs() < 1e-15);
        assert!((data.result.y - data.source.y).abs() < 1e-15);
        // Not at the distance after the profile data (no points there), nor
        // one byte off.
        assert!(loop_data_at(&d, d.len() - 8).is_none());
        assert!(loop_data_at(&d, 33).is_none());
    }

    /// An offset of five lines by 8 mm whose loop data keeps no chain
    /// (mitcad#5509), on a corpus part saved in a compound file: its node
    /// and loop data with the sketch's ten lines. The stored result point
    /// lies on the first result line, its foot on the first source line;
    /// the open chains through them have five lines each, the stored
    /// count, each result 8 mm from one source: it comes in as an offset
    /// held by its dimension. With a result line missing, or the chains of
    /// four lines where five are stored, it is left out.
    #[test]
    fn an_offset_named_by_its_stored_points() {
        let mut d = hex(COMPOUND_NODE);
        d.extend_from_slice(&hex(COMPOUND_LOOP));
        let node = Node {
            name: "D8".to_owned(),
            class: None,
            reference: None,
            start: 8,
            end: 20,
            code: 0,
            id: u32::MAX,
        };
        let s = compound_sketch();
        let (dims, constraints) = feature_sketch(
            &d,
            &HandleTags::default(),
            std::slice::from_ref(&node),
            0,
            d.len(),
            &s,
            "Sketch5",
        );
        assert_eq!(dims.len(), 1, "{dims:?}");
        assert_eq!(dims[0]["type"], "SketchOffsetCurvesDimension");
        assert_eq!(dims[0]["isDriving"], true);
        assert!((dims[0]["value"].as_f64().expect("a value") - 0.8).abs() < 1e-12);
        assert_eq!(dims[0]["parameter"]["name"], "D8@Sketch5");
        assert_eq!(constraints.len(), 1, "{constraints:?}");
        let c = &constraints[0];
        assert_eq!(c["type"], "OffsetConstraint");
        assert_eq!(
            c["props"]["parentCurves"],
            json!(["c0", "c1", "c2", "c3", "c4"])
        );
        assert_eq!(
            c["props"]["childCurves"],
            json!(["c5", "c6", "c7", "c8", "c9"])
        );
        assert_eq!(c["props"]["dimension"], "d0");
        // A result line missing: the results' chain has four lines.
        let mut fewer = compound_sketch();
        fewer.curves.truncate(9);
        fewer.construction.truncate(9);
        let (dims, constraints) = feature_sketch(
            &d,
            &HandleTags::default(),
            std::slice::from_ref(&node),
            0,
            d.len(),
            &fewer,
            "S",
        );
        assert!(dims.is_empty() && constraints.is_empty());
        // Both chains cut after four lines (the fifth of each moved off its
        // neighbour's end): four where the data stores five.
        let mut cut = compound_sketch();
        cut.points.push(Point { x: 0.0, y: 0.03 });
        cut.points.push(Point { x: 0.0, y: 0.04 });
        cut.curves[4] = Curve::Line { start: 19, end: 13 };
        cut.curves[9] = Curve::Line { start: 20, end: 18 };
        assert_eq!(
            chain(&View::new(&cut), 0, Some(false)).map(|c| c.len()),
            Some(4)
        );
        let (dims, _) = feature_sketch(&d, &HandleTags::default(), &[node], 0, d.len(), &cut, "S");
        assert!(dims.is_empty());
    }

    /// A part of the private corpus saved in the record container: the
    /// loop data of its offset of 2 mm (count 4, ids 5 to 8; the result
    /// point (7, -142.5) mm and its foot (5, -142.5) mm).
    const RECORD_LOOP: &str = "04000000050000000600000007000000080000000000000000000000fca9f1d24d6260bf5ee9263108ac7c3f3e0ad7a3703dc2bf00000000000000006014ae47e17a743f3e0ad7a3703dc2bf000000000000000002006a8101006c81050000000800000004006e81c40600006e81c40600006e81440b00006e81440b00004502fca9f1d24d6260bf";

    /// An offset of a rectangle of construction lines by 2 mm inwards
    /// (mitcad#5509), on a corpus part saved in the record container: the
    /// four construction lines through the stored source point make a
    /// closed loop, the four drawn lines through the result point another,
    /// each 2 mm from one source; the sketch's two circles (single loops)
    /// stay out. The construction lines count only with each other: the
    /// drawn lines' loop is not theirs.
    #[test]
    fn an_offset_of_construction_lines_by_its_stored_points() {
        let points = [
            (0.004999999999999977, -0.18500000000000003),
            (0.2, -0.1),
            (0.004999999999999977, -0.1),
            (0.2, -0.18500000000000003),
            (0.2, -0.08500000000000002),
            (0.19999999999999998, -0.18500000000000003),
            (0.004999999999999977, -0.18500000000000003),
            (0.004999999999999977, -0.1),
            (0.09999999999999999, -0.10000000000000002),
            (0.16499999999999998, -0.15000000000000002),
            (0.15599999999999997, -0.15000000000000002),
            (0.06499999999999997, -0.15000000000000002),
            (0.07399999999999998, -0.15000000000000002),
            (0.1736067428036673, -0.14736865465749538),
            (0.0736067428036673, -0.14736865465749538),
            (0.006999999999999977, -0.18300000000000002),
            (0.006999999999999977, -0.10200000000000001),
            (0.198, -0.10200000000000001),
            (0.198, -0.18300000000000002),
        ];
        let lines = [
            (0, 3),
            (0, 2),
            (2, 1),
            (3, 1),
            (15, 16),
            (16, 17),
            (18, 17),
            (15, 18),
        ];
        let construction = [true, true, true, true, false, false, false, false];
        let mut s = sketch(&points, &lines, &construction);
        s.curves.push(Curve::Circle {
            center: 9,
            seam: 13,
        });
        s.curves.push(Curve::Circle {
            center: 11,
            seam: 14,
        });
        s.construction.extend([false, false]);
        let d = hex(RECORD_LOOP);
        let chains = named(&d, 0, d.len(), &s, 0.002, &[], PAIRS).expect("an offset");
        assert_eq!(sorted(&chains), [(vec![0, 1, 2, 3], vec![4, 5, 6, 7])]);
        let pairs = PAIRS;
        // Given already: not again.
        assert!(named(&d, 0, d.len(), &s, 0.002, &[(0..8).collect()], pairs).is_none());
        // Another distance: none.
        assert!(named(&d, 0, d.len(), &s, 0.003, &[], pairs).is_none());
        // The sources drawn, not construction: their loop and the results'
        // share no joint, and the offset still comes in.
        let mut drawn = s.clone();
        for c in drawn.construction.iter_mut().take(4) {
            *c = false;
        }
        assert!(named(&d, 0, d.len(), &drawn, 0.002, &[], pairs).is_some());
    }

    /// The replay's pairing.
    const PAIRS: Pairs = super::super::dims::offset_pairs;

    /// Each chain's sources and results sorted, the chains in order.
    fn sorted(chains: &Chains) -> Vec<(Vec<usize>, Vec<usize>)> {
        let mut out: Vec<(Vec<usize>, Vec<usize>)> = chains
            .iter()
            .map(|(a, b)| {
                let (mut a, mut b) = (a.clone(), b.clone());
                a.sort_unstable();
                b.sort_unstable();
                (a, b)
            })
            .collect();
        out.sort();
        out
    }

    /// The curves a stored point lies on: one along a line, both at a
    /// joint, none off them; on an arc within its sweep only. Of a line
    /// drawn over another, the view takes one: the drawn one over a
    /// construction one, the sketch's own over a converted one.
    #[test]
    fn the_curves_a_stored_point_lies_on() {
        let mut s = sketch(
            &[(0.0, 0.0), (0.01, 0.0), (0.01, 0.01), (0.0, 0.01)],
            &[(0, 1), (1, 2)],
            &[false, false],
        );
        let v = View::new(&s);
        assert_eq!(v.holders(Point { x: 0.005, y: 0.0 }), [0]);
        assert_eq!(v.holders(Point { x: 0.01, y: 0.0 }), [0, 1]);
        assert!(v.holders(Point { x: 0.005, y: 1e-6 }).is_empty());
        // The first line again, as construction and as converted from a
        // model edge, its ends the other way round.
        s.curves.push(Curve::Line { start: 1, end: 0 });
        s.curves.push(Curve::Line { start: 0, end: 1 });
        s.construction.extend([true, true]);
        s.projected = vec![false, false, false, true];
        s.converted = s.projected.clone();
        let v = View::new(&s);
        assert_eq!(v.taken, [0, 1]);
        assert_eq!(v.holders(Point { x: 0.005, y: 0.0 }), [0]);
        // A quarter arc about (0, 0) from (0.01, 0) to (0, 0.01).
        s.curves = vec![Curve::Arc {
            start: 1,
            end: 3,
            center: 0,
        }];
        s.construction = vec![false];
        s.projected.clear();
        s.converted.clear();
        let v = View::new(&s);
        let h = std::f64::consts::FRAC_1_SQRT_2 * 0.01;
        assert_eq!(v.holders(Point { x: h, y: h }), [0]);
        assert!(v.holders(Point { x: -h, y: -h }).is_empty());
    }

    /// NIST's public test model CTC 5 (mitcad#5533): the loop data of its
    /// sketch's 29.21 mm offset (count 3, ids 1 to 3; the result point
    /// (-54.61, 0) mm and its foot (-25.4, 0) mm) and its profile data (one
    /// open loop of three, run against the first and last), from its count
    /// to the profile data's end.
    const CTC_5_LOOP: &str = "0300000001000000020000000300000000000000000000000c59ddea39e99dbfd8b11188d7f5abbf00000000000000000000000000000000a40a462575029abf000000000000000000000000000000000200ffff01001200736750474d50726f66696c65446174615f630100ffff01001500736750474d4c6f6f704f6666736574446174615f6301000000030000000300ffff01001900736750474d4c6f6f704f666673657445646765446174615f63440b00002784c40600002784600b000045020c59ddea39e99dbf";

    /// CTC 5's sketch as read (metres, as stored): the lines y = ±69.85
    /// mm drawn from x = -44.77 to -25.4 mm (0, 2), a model edge's line
    /// converted at x = -25.4 mm (1), the drawn line x = -25.4 mm between
    /// y = ±69.85 mm over it (3), construction lines y = ±69.85 mm from
    /// x = -158.73 to -25.4 mm (6, 9) and the U of construction lines
    /// 29.21 mm inside them and the drawn line (4, 7, 8), a drawn line at
    /// x = -54.61 mm over the U's bottom (5) and two drawn arcs about
    /// (146.05, 0) mm (10, 11), which close a loop of six with 0, 3, 2 and
    /// 5.
    fn ctc_5_sketch() -> Sketch {
        let points = [
            (0.14605, 0.0),
            (-0.15873442898331203, 0.06985),
            (-0.054609999999999936, -0.04064000000000002),
            (-0.0254, -0.09283821613430551),
            (-0.025400000000000013, 0.06985000000000001),
            (-0.15873442898331203, -0.06985000000000004),
            (-0.0254, 0.09283821613430555),
            (0.0, 0.0),
            (-0.025399999999999933, -0.06985000000000002),
            (-0.15873442898331203, -0.04064000000000002),
            (-0.054609999999999936, 0.040639999999999996),
            (-0.15873442898331203, 0.040639999999999996),
            (0.14605, 0.0),
            (-0.04476723585672232, 0.06985000000000001),
            (-0.05460999999999999, -0.03202818134081289),
            (-0.05460999999999999, 0.03202818134081289),
            (-0.044767235856722314, -0.06985),
        ];
        let lines = [
            (13, 4),
            (3, 6),
            (8, 16),
            (8, 4),
            (2, 10),
            (14, 15),
            (1, 4),
            (2, 9),
            (11, 10),
            (8, 5),
        ];
        let construction = [
            false, true, false, false, true, false, true, true, true, true,
        ];
        let mut s = sketch(&points, &lines, &construction);
        s.curves.push(Curve::Arc {
            start: 13,
            end: 15,
            center: 12,
        });
        s.curves.push(Curve::Arc {
            start: 14,
            end: 16,
            center: 12,
        });
        s.construction.extend([false, false]);
        s.projected = vec![false; 12];
        s.projected[1] = true;
        s.converted = s.projected.clone();
        s
    }

    /// NIST's CTC 5's 29.21 mm offset (mitcad#5533) comes in with its
    /// sources read: the stored source point lies on the converted model
    /// edge and on the drawn line over it; only the drawn line's chains
    /// pair. Its sources are that line between the two construction lines
    /// y = ±69.85 mm (a chain across construction and drawn curves, the
    /// stored count of 3 of the curves meeting at its joints), its results
    /// the U 29.21 mm inside, whose free ends lie 29.21 mm from the
    /// sources'. The drawn lines y = ±69.85 mm meet the same joints and
    /// are as far from the U's sides, but their ends are not: no second
    /// offset. The loop of six through the drawn line at x = -54.61 mm
    /// (over the U's bottom, the other curve the result point lies on)
    /// pairs with none.
    #[test]
    fn ctc_5_s_offset_comes_in_with_its_sources() {
        let s = ctc_5_sketch();
        let d = hex(CTC_5_LOOP);
        let data = loop_data_at(&d, 24).expect("loop data");
        assert_eq!(data.counts, [3]);
        let chains = named(&d, 0, d.len(), &s, 0.02921, &[], PAIRS).expect("the offset");
        assert_eq!(sorted(&chains), [(vec![3, 6, 9], vec![4, 7, 8])]);
        // The sources a chain in order: the drawn line between the two
        // construction lines.
        assert_eq!(chains[0].0[1], 3);
        // Without the converted edge the same.
        let mut own = ctc_5_sketch();
        own.curves.remove(1);
        own.construction.remove(1);
        own.projected.remove(1);
        own.converted.remove(1);
        let chains = named(&d, 0, d.len(), &own, 0.02921, &[], PAIRS).expect("the offset");
        assert_eq!(sorted(&chains), [(vec![2, 5, 8], vec![3, 6, 7])]);
        // The construction line y = 69.85 mm drawn only to x = -60 mm: the
        // sources' free end no longer 29.21 mm from the U's: none.
        let mut short = ctc_5_sketch();
        short.points.push(Point {
            x: -0.06,
            y: 0.06985,
        });
        short.curves[6] = Curve::Line { start: 17, end: 4 };
        assert!(named(&d, 0, d.len(), &short, 0.02921, &[], PAIRS).is_none());
    }

    /// A part of the private corpus (mitcad#5533): the loop data of an
    /// offset of four circles by 28 mm outwards (count 4, ids 4 to 7), with
    /// its profile data (four loops of one).
    const CIRCLES_LOOP: &str = "0400000004000000050000000600000007000000000000000000000060e9263108ac9c3f27d29da12300edbffb50d52bb1c5074000000000000000000d3ccdc53343edbfd85547c987fc0740000000000000000002006a8104006c81040000000400000001006e81e00600006c81050000000500000001006e81e00600006c81060000000600000001006e81e00600006c81070000000700000001006e81e0060000450260e9263108ac9c3f";

    /// The same part's sketch: four circles of 7 mm converted from the
    /// body's edges (0, 1, 4, 5), the four drawn over them (2, 3, 6, 7),
    /// and four of 35 mm about the same centres (8 to 11).
    fn circles_sketch() -> Sketch {
        let points = [
            (-0.9165, 3.005000000000002),
            (-0.9165, 2.998000000000002),
            (-1.0915, 3.005000000000002),
            (-1.0915, 3.0120000000000022),
            (-0.9098058667082586, 3.0070466019330615),
            (-1.0848058667082585, 3.0070466019330615),
            (1.0915, 3.005000000000002),
            (1.0915, 2.998000000000002),
            (0.9165, 3.005000000000002),
            (0.9165, 3.0120000000000022),
            (1.0981941332917413, 3.0070466019330615),
            (0.9231941332917414, 3.0070466019330615),
            (-0.9165, 3.005000000000002),
            (-0.8830293335412938, 3.0152330096652977),
            (-1.0915, 3.005000000000002),
            (-1.0580293335412938, 3.0152330096652977),
            (1.0915, 3.005000000000002),
            (1.124970666458706, 3.0152330096652977),
            (0.9165, 3.005000000000002),
            (0.9499706664587062, 3.0152330096652977),
        ];
        // Each circle's seam and centre.
        let circles = [
            (1, 0),
            (3, 2),
            (4, 0),
            (5, 2),
            (7, 6),
            (9, 8),
            (10, 6),
            (11, 8),
            (13, 12),
            (15, 14),
            (17, 16),
            (19, 18),
        ];
        let converted = [
            true, true, false, false, true, true, false, false, false, false, false, false,
        ];
        Sketch {
            points: points.iter().map(|&(x, y)| Point { x, y }).collect(),
            curves: circles
                .iter()
                .map(|&(seam, center)| Curve::Circle { center, seam })
                .collect(),
            construction: converted.to_vec(),
            projected: converted.to_vec(),
            converted: converted.to_vec(),
            ..Sketch::default()
        }
    }

    /// An offset of four separate circles by 28 mm (mitcad#5533), on a
    /// corpus part: no one chain has the stored count of four; the circle
    /// the source point lies on (the drawn one over a converted edge's) and
    /// its offset about the same centre, with the other three drawn
    /// circles' offsets outwards like it, make it up: four chains, one
    /// relation each. Each small circle is also 28 mm from its big one the
    /// other way (the big one's offset inwards), which is not taken. With
    /// one big circle missing, the count is not made up: none.
    #[test]
    fn an_offset_of_several_circles() {
        let s = circles_sketch();
        let d = hex(CIRCLES_LOOP);
        let data = loop_data_at(&d, 28).expect("loop data");
        assert_eq!(data.counts, [4]);
        // The dimension's value, as stored (a hair under 28 mm).
        let value = data.distance.abs();
        assert!((value - 0.028).abs() < 1e-15);
        let chains = named(&d, 0, d.len(), &s, value, &[], PAIRS).expect("the offset");
        assert_eq!(
            sorted(&chains),
            [
                (vec![2], vec![8]),
                (vec![3], vec![9]),
                (vec![6], vec![10]),
                (vec![7], vec![11]),
            ]
        );
        let mut fewer = circles_sketch();
        for list in [
            &mut fewer.construction,
            &mut fewer.projected,
            &mut fewer.converted,
        ] {
            list.truncate(11);
        }
        fewer.curves.truncate(11);
        assert!(named(&d, 0, d.len(), &fewer, value, &[], PAIRS).is_none());
    }

    /// A part of the private corpus (mitcad#5533): the loop data of an
    /// offset of one spline by 2 mm (count 1, id 8), with its profile data.
    const SPLINE_LOOP: &str = "01000000080000000000000000000000fca9f1d24d6260bf0dde944d6c4bafbf8f4b02355dd7903f0000000000000000e5150d8ad84dafbf1bc4db33a1e3923f00000000000000000200ffff01001200736750474d50726f66696c65446174615f630100ffff01001500736750474d4c6f6f704f6666736574446174615f6308000000080000000100ffff01001e00736750474d53656374696f6e65644f666673657445646765446174615f63e00600000100ffff01001500736750474d53656374696f6e48616e646c65735f6352810300ffffffff00000000000000004502fca9f1d24d6260bf";

    /// The same part's sketch: a drawn spline of 6 control points (2), its
    /// copy kept by its two ends only (1, construction), and the
    /// construction spline 2 mm from it (0). (Point 5 is kept as read.)
    fn spline_sketch() -> Sketch {
        let at = |x: f64, y: f64| Point { x, y };
        let points = vec![
            at(-0.113, 0.01313467972436836),
            at(-0.00899999999999999, 0.013134679724368374),
            at(-0.10025001754416066, 0.01646598217237577),
            at(-0.021964390596952182, 0.016795455357446972),
            at(-0.10006919348861898, 0.014474173280705452),
            at(0.0, 0.0),
            at(-0.021964390596952182, 0.016795455357446972),
            at(-0.022167977585139272, 0.014805844255182875),
        ];
        let result = Spline {
            degree: 3,
            knots: vec![
                0.1246603984682371,
                0.1246603984682371,
                0.1246603984682371,
                0.1246603984682371,
                0.4971822677782775,
                0.8727690103978845,
                0.8727690103978845,
                0.8727690103978845,
                0.8727690103978845,
            ],
            poles: vec![
                at(-0.10006919348844862, 0.01447417328072079),
                at(-0.08717298572603169, 0.015644940515696235),
                at(-0.0611866370011218, 0.017002216786811276),
                at(-0.0351560744859751, 0.016134851480416837),
                at(-0.022167977585137878, 0.014805844255185656),
            ],
        };
        let ends_only = Spline {
            degree: 1,
            knots: vec![0.0, 0.0, 1.0, 1.0],
            poles: vec![
                at(-0.10025001754416066, 0.01646598217237577),
                at(-0.021964390596952182, 0.016795455357446972),
            ],
        };
        let source = Spline {
            degree: 3,
            knots: vec![
                0.1246603984665973,
                0.1246603984665973,
                0.1246603984665973,
                0.1246603984665973,
                0.49871470443224086,
                0.6857418574150627,
                0.8727690103978845,
                0.8727690103978845,
                0.8727690103978845,
                0.8727690103978845,
            ],
            poles: vec![
                at(-0.10025001754416066, 0.01646598217237577),
                at(-0.08725036420344243, 0.017646140593967196),
                at(-0.06768040052187717, 0.018665610797555826),
                at(-0.04153825298447826, 0.01834799196051096),
                at(-0.028471356980154607, 0.017461280797743384),
                at(-0.021964390596952182, 0.016795455357446972),
            ],
        };
        Sketch {
            points,
            curves: vec![
                Curve::Spline {
                    start: 4,
                    end: 7,
                    index: 0,
                },
                Curve::Spline {
                    start: 2,
                    end: 3,
                    index: 1,
                },
                Curve::Spline {
                    start: 2,
                    end: 3,
                    index: 2,
                },
            ],
            construction: vec![true, true, false],
            splines: vec![result, ends_only, source],
            ..Sketch::default()
        }
    }

    /// An offset of a spline by 2 mm (mitcad#5533), on a corpus part: the
    /// first stored point lies on the construction spline, the second on
    /// the drawn one; the splines' points lie 2 mm apart within the
    /// import's 0.01 mm, and so do their free ends: it comes in. The drawn
    /// one is the result: the distance, -2 mm, puts it to the left of the
    /// construction one's run (mitcad#6101; read the other way round
    /// before). At 3 mm it is not the offset: none.
    #[test]
    fn an_offset_of_a_spline() {
        let s = spline_sketch();
        let d = hex(SPLINE_LOOP);
        let data = loop_data_at(&d, 16).expect("loop data");
        assert_eq!(data.counts, [1]);
        let v = View::new(&s);
        assert_eq!(v.holders(data.result), [0]);
        assert_eq!(v.holders(data.source), [2]);
        let chains = named(&d, 0, d.len(), &s, 0.002, &[], PAIRS).expect("the offset");
        assert_eq!(chains, [(vec![0], vec![2])]);
        // Without the profile data after the points, as they are named.
        let chains = named(&d[..74], 0, 74, &s, 0.002, &[], PAIRS).expect("the offset");
        assert_eq!(chains, [(vec![2], vec![0])]);
        let mut steps = STEPS;
        assert!(
            one_chain(&v, &data, &[2], &[0], 0.003, PAIRS, &mut steps)
                .expect("walked")
                .is_empty()
        );
    }

    /// The loop data of a 9 mm offset of the corpus part of
    /// `sketch::trim_tests` (one source curve, its id 2), with its profile
    /// data: the first point (-305.48, 35.89) mm on the outer spline from 2
    /// to 3, the source's, the second (-305.40, 26.89) mm on the inner one
    /// from 4 (mitcad#6101).
    const TRIMMED_LOOP: &str = "010000000200000000000000000000003bdf4f8d976e82bfe6765395048dd3bf67961cd5c25fa23f000000000000000091bdc214b68bd3bf2284339a51889b3f00000000000000000200ffff01001200736750474d50726f66696c65446174615f630100ffff01001500736750474d4c6f6f704f6666736574446174615f6302000000020000000100ffff01001e00736750474d53656374696f6e65644f666673657445646765446174615f63e00600000100ffff01001500736750474d53656374696f6e48616e646c65735f6327810500ffffffff000000000000000045023bdf4f8d976e82bf";

    /// An offset of a spline whose result the sketch trims (mitcad#5539),
    /// read from the corpus part's records: the second stored point lies on
    /// the trimmed spline's curve, which the reader left out before (its
    /// segment ends 61 mm before its curve), and on the copy the sketch keeps
    /// of it, which it read as a straight line between its ends: on no curve
    /// read. Now it lies on both; the outer spline lies 9 mm from the copy's
    /// curve, the record's whole curve, and its free ends 9 mm from the
    /// copy's, not from the trimmed part's: the copy is the offset's result
    /// as it was made, the outer spline its source (mitcad#6101; read the
    /// other way round before).
    #[test]
    fn an_offset_of_a_spline_the_sketch_trims() {
        let bytes = super::super::sketch::trim_tests::offset_sketch_bytes();
        let s = super::super::sketch::read(&bytes, 0, bytes.len());
        assert_eq!(s.curves.len(), 3, "{s:?}");
        let d = hex(TRIMMED_LOOP);
        let data = loop_data_at(&d, 16).expect("loop data");
        assert_eq!(data.counts, [1]);
        assert_eq!(data.distance, -0.009);
        let v = View::new(&s);
        assert_eq!(v.holders(data.result), [0]);
        assert_eq!(v.holders(data.source), [1, 2]);
        let chains = named(&d, 0, d.len(), &s, 0.009, &[], PAIRS).expect("the offset");
        assert_eq!(chains, [(vec![0], vec![1])]);
        // The trimmed part alone does not pair with the outer spline, which
        // runs on past its end.
        let mut steps = STEPS;
        assert!(
            one_chain(&v, &data, &[2], &[0], 0.009, PAIRS, &mut steps)
                .expect("walked")
                .is_empty()
        );
    }
}
