// SPDX-License-Identifier: MIT
//! An offset's profile data (`sgPGMProfileData_c`), which follows its loop
//! data ([`super::loop_data_at`]) and tells which way each of its chains
//! runs and to which side it is offset (mitcad#6101).
//!
//! After the loop data's `02 00`: a class tag and a u16 count of loops; per
//! loop (`sgPGMLoopOffsetData_c`) a class tag, the first and the last of
//! the offset's ids it takes (u32 each) and a u16 count of its edges, the
//! loop's source curves in the order it runs through them; per edge
//! (`sgPGMLoopOffsetEdgeData_c`, on a spline
//! `sgPGMSectionedOffsetEdgeData_c`) a class tag and a u32 word, on a spline
//! then a u16 count of section handles, each a class tag, a class tag, a
//! u16, -1 and eight zero bytes. Last a u16 (`45 02` or `41 02`) and the
//! distance again, signed against the loops' direction. A class tag is
//! `ff ff`, a u16 schema, a u16 length and the class's name where the class
//! is new to the stream, else a u16 with its top bit set, or `ff 7f` and a
//! u32 past 32,767 classes and objects.
//!
//! What they say *(the private corpus and NIST's models: 560 offsets, every
//! profile laid out so, its edges as many as the loop data's count)*:
//!
//! - **An edge's word.** The bits `0x480` on an edge that runs the way its
//!   curve is kept (a line or a spline from its record's start to its end, an
//!   arc or a circle counter-clockwise), `0x900` on one that runs against
//!   it; the bit `0x20` on the last edge of an open loop, and on a circle.
//! - **The side.** An open loop's results lie to the left of its run where
//!   the last distance is negative, to the right where it is positive. A
//!   closed loop's lie outside it where the distance is positive, inside
//!   where it is negative, whichever way it runs. The loop data's own
//!   distance has the other sign on 32 offsets, and does not tell the side.
//! - **The two stored points.** Of a loop whose stored points lie on
//!   splines the first is on the source, the second on the result: the
//!   line between them is square to the first one's curve (within 1e-9, on
//!   294 of 295; the last one's points are 29 mm apart on a 9 mm offset)
//!   and 2e-6 to 8e-4 off square to the second's, which is the file's
//!   approximation of the offset. Of any other loop the first is on the
//!   result and the second on the source.
//! - **The results are younger.** The records of an offset's results have
//!   higher numbers than their sources' ([`Sketch::numbers`]), but on 53
//!   offsets of four parts, whose sources have the higher ones.

use super::super::archive::{f64_at, u16_at, u32_at};
use super::super::sketch::{Curve, Point, Sketch};
use super::{
    Chains, LoopData, MOST, NEAR, ON, Pairs, SAMPLES, STEPS, View, WAYS, add, chain, construction,
    ends, ends_square, fits, foot_distance, free_ends, joined, paths, reach, round, samples,
    spline,
};

/// The most steps the walks for the chains of an offset's other loops take:
/// they start from every curve of the sketch.
const OTHER_STEPS: usize = 200_000;

/// The most section handles read on one edge.
const HANDLES: u16 = 0xff;

/// A source curve in its loop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Edge {
    /// Whether the loop runs through it the way the curve is kept.
    pub forward: bool,
    /// Whether it ends an open loop (or is a circle).
    pub last: bool,
    /// Whether it is a spline.
    pub spline: bool,
}

/// An offset's profile data ([`profile_at`]).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Profile {
    /// Each loop's edges, in the order it runs through them.
    pub loops: Vec<Vec<Edge>>,
    /// The distance signed against the loops' direction (metres).
    pub distance: f64,
}

/// The end of the class tag at `p`; None where there is none.
fn class_tag(d: &[u8], p: usize) -> Option<usize> {
    match u16_at(d, p)? {
        0xffff => Some(p + 6 + usize::from(u16_at(d, p + 4)?)),
        0x7fff => Some(p + 6),
        t if t & 0x8000 != 0 => Some(p + 2),
        _ => None,
    }
}

/// An edge from its word; None for a word of other bits than those seen.
fn edge(word: u32, spline: bool) -> Option<Edge> {
    const RUN: u32 = 0xd80;
    const LAST: u32 = 0x20;
    let forward = match word & RUN {
        0x480 => true,
        0x900 => false,
        _ => return None,
    };
    let last = match word & !RUN {
        0x244 => false,
        w if w == 0x240 | LAST => true,
        _ => return None,
    };
    Some(Edge {
        forward,
        last,
        spline,
    })
}

/// The profile data after the loop data whose distance is at `q` (see the
/// module docs); None where `d` is not laid out so there.
pub(super) fn profile_at(d: &[u8], q: usize) -> Option<Profile> {
    let size = f64_at(d, q)?.abs();
    let mut p = class_tag(d, q + 58)?;
    let count = u16_at(d, p)?;
    p += 2;
    let mut loops = Vec::new();
    for _ in 0..count {
        p = class_tag(d, p)?;
        let (first, last, n) = (u32_at(d, p)?, u32_at(d, p + 4)?, u16_at(d, p + 8)?);
        if n == 0 || usize::from(n) > MOST || u64::from(last) + 1 != u64::from(first) + u64::from(n)
        {
            return None;
        }
        p += 10;
        let mut edges = Vec::with_capacity(usize::from(n));
        for _ in 0..n {
            p = class_tag(d, p)?;
            let word = u32_at(d, p)?;
            p += 4;
            // A spline's edge keeps a count of section handles; after
            // another's comes a class tag or the end's `45 02`.
            let handles = u16_at(d, p).filter(|h| (1..=HANDLES).contains(h));
            if let Some(n) = handles {
                p += 2;
                for _ in 0..n {
                    p = class_tag(d, class_tag(d, p)?)?;
                    if d.get(p + 2..p + 14)? != [255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0] {
                        return None;
                    }
                    p += 14;
                }
            }
            edges.push(edge(word, handles.is_some())?);
        }
        loops.push(edges);
    }
    let distance = f64_at(d, p + 2)?;
    (!loops.is_empty() && matches!(u16_at(d, p)?, 0x245 | 0x241) && distance.abs() == size)
        .then_some(Profile { loops, distance })
}

/// A chain as a loop runs through it: its curves in order, each with
/// whether it is run the way it is kept.
type Run = Vec<(usize, bool)>;

/// The chain `c` (its curves in their order) run from its first curve to
/// its last. None where two neighbours share no end.
fn run(s: &Sketch, c: &[usize]) -> Option<Run> {
    let Some((&first, rest)) = c.split_first() else {
        return Some(Vec::new());
    };
    let Some(&next) = rest.first() else {
        return Some(vec![(first, true)]);
    };
    let e = ends(s, first)?;
    let n = ends(s, next)?;
    let forward = n.iter().any(|&q| joined(s, e[1], q));
    let mut at = if forward { e[1] } else { e[0] };
    let mut out = vec![(first, forward)];
    for &k in rest {
        let e = ends(s, k)?;
        let forward = joined(s, e[0], at);
        if !forward && !joined(s, e[1], at) {
            return None;
        }
        at = if forward { e[1] } else { e[0] };
        out.push((k, forward));
    }
    Some(out)
}

/// The ways the loop `edges` runs through the chain `c`: from either end,
/// a closed one from each of its curves, where each curve is of the edge's
/// kind and run as it says. A curve drawn over another that runs the other
/// way counts both ways ([`View::either`]).
fn runs(v: &View, edges: &[Edge], c: &[usize], closed: bool) -> Vec<Run> {
    let s = v.s;
    if c.len() != edges.len() || c.is_empty() {
        return Vec::new();
    }
    let spline = |k: usize| matches!(s.curves.get(k), Some(Curve::Spline { .. }));
    if c.len() == 1 {
        // The word tells the way; a circle has none.
        if spline(c[0]) != edges[0].spline {
            return Vec::new();
        }
        let mut ways = vec![vec![(c[0], edges[0].forward)]];
        if v.either[c[0]] {
            ways.push(vec![(c[0], !edges[0].forward)]);
        }
        return ways;
    }
    if edges[edges.len() - 1].last == closed {
        return Vec::new();
    }
    let back: Vec<usize> = c.iter().rev().copied().collect();
    let starts = if closed { c.len() } else { 1 };
    let mut out = Vec::new();
    for c in [c, &back[..]] {
        for from in 0..starts {
            let turned: Vec<usize> = c[from..].iter().chain(&c[..from]).copied().collect();
            let Some(way) = run(s, &turned) else {
                continue;
            };
            if way.iter().zip(edges).all(|(&(k, forward), e)| {
                spline(k) == e.spline && (forward == e.forward || v.either[k])
            }) {
                out.push(way);
            }
        }
    }
    out
}

/// Points along the curve `k` of `s`, each with the unit direction the
/// curve is kept in there.
fn directions(s: &Sketch, k: usize) -> Vec<(Point, Point)> {
    let unit = |x: f64, y: f64| {
        let len = x.hypot(y);
        (len > 0.0).then(|| Point {
            x: x / len,
            y: y / len,
        })
    };
    let points = samples(s, k);
    let along = |i: usize, p: Point| match s.curves.get(k)? {
        Curve::Line { start, end } => {
            let (a, b) = (s.points.get(*start)?, s.points.get(*end)?);
            unit(b.x - a.x, b.y - a.y)
        }
        Curve::Arc { .. } | Curve::Circle { .. } => {
            let (c, _) = round(s, k)?;
            unit(c.y - p.y, p.x - c.x)
        }
        Curve::Spline { index, .. } => {
            const HAIR: f64 = 1e-4;
            let sp = spline(s, *index)?;
            let at = (i + 1) as f64 / SAMPLES as f64;
            let (a, b) = (sp.point(at - HAIR), sp.point(at + HAIR));
            unit(b.x - a.x, b.y - a.y)
        }
    };
    points
        .iter()
        .enumerate()
        .filter_map(|(i, &p)| Some((p, along(i, p)?)))
        .collect()
}

/// Whether the results `res` lie to the left of the open chain run `way`,
/// `gap` from it: by more of the points along it that have a result square
/// to them on one side only. None where none tells.
fn left_of(s: &Sketch, way: &Run, res: &[usize], gap: f64) -> Option<bool> {
    let mut left = 0i32;
    for &(k, forward) in way {
        for (p, u) in directions(s, k).into_iter().step_by(3) {
            let near = |side: f64| {
                let q = Point {
                    x: p.x - u.y * side * gap,
                    y: p.y + u.x * side * gap,
                };
                res.iter()
                    .filter_map(|&r| foot_distance(s, r, q))
                    .any(|d| d <= NEAR)
            };
            match (near(1.0), near(-1.0)) {
                (true, false) => left += if forward { 1 } else { -1 },
                (false, true) => left -= if forward { 1 } else { -1 },
                _ => {}
            }
        }
    }
    (left != 0).then_some(left > 0)
}

/// Different chains walked, each with whether it is closed ([`paths`]).
type Walked = Vec<(Vec<usize>, bool)>;

/// The chains of `n` curves through the curves `from`, each once. None
/// where the walks run out of steps.
fn walked(v: &View, from: &[usize], n: usize, steps: &mut usize) -> Option<Walked> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for &k in from {
        for (c, closed) in paths(v, k, n, steps)? {
            let mut key = c.clone();
            key.sort_unstable();
            if seen.insert(key) {
                out.push((c, closed));
            }
        }
    }
    Some(out)
}

/// A chain of sources and its results.
type Pair = (Vec<usize>, Vec<usize>);

/// The chains `from` with the chains `to` that are their offsets at the
/// distance `gap` ([`fits`]), run as the loop `edges` says ([`runs`]) and
/// offset to the side the signed `distance` tells.
fn offsets(
    v: &View,
    edges: &[Edge],
    from: &Walked,
    to: &Walked,
    signed: f64,
    gap: f64,
    pairs: Pairs,
) -> Vec<Pair> {
    let s = v.s;
    let mut out = Vec::new();
    for (src, closed) in from {
        let ways = runs(v, edges, src, *closed);
        if ways.is_empty() {
            continue;
        }
        for (res, other) in to {
            if closed != other
                || (!closed && !ends_square(s, src, res, gap, NEAR))
                || !fits(s, src, res, *closed, gap, pairs)
            {
                continue;
            }
            let right = if *closed {
                (reach(s, res) > reach(s, src)) == (signed > 0.0)
            } else {
                ways.iter()
                    .any(|way| left_of(s, way, res, gap) == Some(signed < 0.0))
            };
            if right {
                out.push((src.clone(), res.clone()));
            }
        }
    }
    out
}

/// Whether the results `res` were made after their sources `src`: of the
/// lines, the splines, and the circles and arcs (each numbered on their
/// own) the sources' lowest number is below the results' ([`Sketch::numbers`]).
fn younger(s: &Sketch, (src, res): &Pair) -> bool {
    let kind = |k: usize| match s.curves.get(k) {
        Some(Curve::Line { .. }) => 0,
        Some(Curve::Spline { .. }) => 1,
        _ => 2,
    };
    let first = |c: &[usize], of: u8| {
        c.iter()
            .filter(|&&k| kind(k) == of)
            .filter_map(|&k| s.numbers.get(k).copied().flatten())
            .min()
    };
    (0..3).all(|of| match (first(src, of), first(res, of)) {
        (Some(a), Some(b)) => a < b,
        (a, b) => a.is_none() && b.is_none(),
    }) && src
        .iter()
        .any(|&k| s.numbers.get(k).copied().flatten().is_some())
}

/// Whether `c` is a whole chain of the view ([`chain`]), not a part of a
/// longer one.
fn whole(v: &View, c: &[usize]) -> bool {
    c.first().is_some_and(|&k| {
        [None, Some(construction(v.s, k))].into_iter().any(|kind| {
            chain(v, k, kind).is_some_and(|w| w.len() == c.len() && w.iter().all(|x| c.contains(x)))
        })
    })
}

/// The choice of one pair of chains for each of an offset's other loops,
/// no curve taken twice.
struct Choice<'p> {
    /// Per loop its pairs.
    lists: &'p [Vec<&'p Pair>],
    /// Per loop how many loops from it on, one after the other, have the
    /// same edges: their pairs are taken in order, as they are the same.
    alike: &'p [usize],
    used: Vec<bool>,
    way: Vec<&'p Pair>,
    ways: Vec<Vec<&'p Pair>>,
    steps: &'p mut usize,
}

impl Choice<'_> {
    /// The pairs of the loops from the `at`-th on, that one's from its
    /// `from`-th pair on; None past [`WAYS`] ways or out of steps.
    fn pick(&mut self, at: usize, from: usize) -> Option<()> {
        *self.steps = self.steps.checked_sub(1)?;
        let lists = self.lists;
        let Some(list) = lists.get(at) else {
            if self.ways.len() >= WAYS {
                return None;
            }
            self.ways.push(self.way.clone());
            return Some(());
        };
        let alike = self.alike[at];
        // As many pairs are kept back as loops of the same edges follow.
        let most = (list.len() + 1).saturating_sub(alike);
        for (i, &pair) in list.iter().enumerate().take(most).skip(from) {
            let mut curves = pair.0.iter().chain(&pair.1);
            if curves.any(|&k| self.used[k]) {
                continue;
            }
            for &k in pair.0.iter().chain(&pair.1) {
                self.used[k] = true;
            }
            self.way.push(pair);
            let next = self.pick(at + 1, if alike > 1 { i + 1 } else { 0 });
            self.way.pop();
            for &k in pair.0.iter().chain(&pair.1) {
                self.used[k] = false;
            }
            next?;
        }
        Some(())
    }
}

/// Of the ways `found` those `test` holds for, where it does for any.
fn prefer(found: Vec<Chains>, test: impl Fn(&Pair) -> bool) -> Vec<Chains> {
    if found.len() < 2 {
        return found;
    }
    let (good, other): (Vec<Chains>, Vec<Chains>) =
        found.into_iter().partition(|way| way.iter().all(&test));
    if good.is_empty() { other } else { good }
}

/// The offset of the loop data `data` and the profile data `p` at the
/// distance `gap`: of the first loop that has them, the chain of its
/// count of curves through a curve that holds the stored source point with
/// one through a curve that holds the result point, run and offset as the
/// loop says ([`offsets`]); for each other loop a chain anywhere in the
/// sketch with its offset, the results younger than their sources where
/// that leaves any ([`younger`]) *(a bar's outlines, each offset by the same
/// distance to both sides: the middle one's offset outwards, and the outer
/// one's back to the middle one, run the same way to the same side)*. Of
/// several ways left, those whose results end square to their sources'
/// ends *(a result the sketch trimmed after the offset, beside its copy as
/// it was offset)*, then those of whole chains *(two circles beside the
/// parallel edges of two outlines)*. None where no way is left, more than
/// one, or the walks run out of steps.
pub(super) fn by_profile(
    v: &View,
    data: &LoopData,
    p: &Profile,
    gap: f64,
    pairs: Pairs,
) -> Option<Chains> {
    let s = v.s;
    let (first, second) = (v.holders(data.result), v.holders(data.source));
    let on_splines = first
        .iter()
        .any(|&k| matches!(s.curves.get(k), Some(Curve::Spline { .. })));
    let (sources, results) = if on_splines {
        (first, second)
    } else {
        (second, first)
    };
    if sources.is_empty() || results.is_empty() {
        return None;
    }
    let mut steps = STEPS;
    let (main, mains) = p.loops.iter().enumerate().find_map(|(i, edges)| {
        let walks = walked(v, &sources, edges.len(), &mut steps).zip(walked(
            v,
            &results,
            edges.len(),
            &mut steps,
        ));
        let Some((from, to)) = walks else {
            // Out of steps: no chain is taken.
            return Some((i, Vec::new()));
        };
        let found = offsets(v, edges, &from, &to, p.distance, gap, pairs);
        (!found.is_empty()).then_some((i, found))
    })?;
    // The other loops' pairs, found once for loops of the same edges.
    let others: Vec<&Vec<Edge>> = p
        .loops
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != main)
        .map(|(_, edges)| edges)
        .collect();
    let mut steps = OTHER_STEPS;
    let mut kinds: Vec<(&Vec<Edge>, Vec<Pair>)> = Vec::new();
    for &edges in &others {
        if !kinds.iter().any(|(e, _)| *e == edges) {
            let all = walked(v, &v.taken, edges.len(), &mut steps)?;
            let found = offsets(v, edges, &all, &all, p.distance, gap, pairs);
            kinds.push((edges, found));
        }
    }
    let alike: Vec<usize> = (0..others.len())
        .map(|i| others[i..].iter().take_while(|&&e| e == others[i]).count())
        .collect();
    let mut found: Vec<Chains> = Vec::new();
    for by_age in [true, false] {
        let lists: Vec<Vec<&Pair>> = others
            .iter()
            .map(|&edges| {
                kinds
                    .iter()
                    .filter(|(e, _)| *e == edges)
                    .flat_map(|(_, found)| found)
                    .filter(|pair| !by_age || younger(s, pair))
                    .collect()
            })
            .collect();
        for main in &mains {
            let mut used = vec![false; s.curves.len()];
            for &k in main.0.iter().chain(&main.1) {
                used[k] = true;
            }
            let mut choice = Choice {
                lists: &lists,
                alike: &alike,
                used,
                way: Vec::new(),
                ways: Vec::new(),
                steps: &mut steps,
            };
            choice.pick(0, 0)?;
            for way in choice.ways {
                let mut chains = vec![main.clone()];
                chains.extend(way.into_iter().cloned());
                add(&mut found, chains);
            }
        }
        if !found.is_empty() || others.is_empty() {
            break;
        }
    }
    let found = prefer(found, |(src, res)| {
        free_ends(s, src).is_none() || ends_square(s, src, res, gap, ON)
    });
    let mut found = prefer(found, |(src, res)| whole(v, src) && whole(v, res));
    match found.len() {
        1 => found.pop(),
        _ => None,
    }
}
