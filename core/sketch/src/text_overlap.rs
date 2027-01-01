// SPDX-License-Identifier: MIT
//! A glyph's overlapping strokes merged into the outline of the area the
//! font fills (mitcad#3465, GitHub mitcad/Mitcad#1175).
//!
//! A font may draw a letter as strokes that overlap: a T as its bar and a
//! stem reaching into it, an R as a stem, a bowl and a leg, each its own
//! contour. The font fills a glyph by the nonzero rule (a point is ink when
//! the contours wind round it a nonzero number of times), so the overlaps
//! are ink like the rest. Given to the profile arrangement as they are, the
//! contours cut the letter into pieces along every stroke inside it, and
//! the counters the strokes close between them were not holes of one
//! letter region. Here each glyph's contours, as placed in the sketch, are
//! replaced by the boundary of the area they fill before the arrangement
//! sees them:
//!
//! 1. Every piece of the glyph (a line or a Bézier curve) is intersected
//!    with every other ([`crate::intersect`]): crossings, an end of one on
//!    another, the ends of stretches where they lie on each other. Pieces
//!    of one contour that share an end (neighbours, or the pieces on either
//!    side of one of no length) meet there as the contour runs, which is
//!    no contact. Where they cross again beyond that end, however near it
//!    (a corner whose curves double back, mitcad#8065), is one, found from
//!    the end itself ([`crossings_past_shared_ends`]).
//! 2. Without any such contact the contours are the font's own, each kept
//!    as it is, unless the area is ink on both sides of it or on neither (a
//!    contour inside another drawn the same way round).
//! 3. Otherwise the pieces are cut at the contacts, exactly (de Casteljau),
//!    and cut points within ten tolerances are one vertex. Cut pieces
//!    between the same vertices that lie on each other are one, and two with
//!    only a speck between them ([`SPECK`]: the loop from a corner to the
//!    crossing beside it) and the same on both sides of the pair go. Another
//!    cut piece stays when the area is ink on one
//!    side of it and not on the other: the winding numbers of two points just beside its middle,
//!    summed exactly over the glyph's pieces (a piece whose control points
//!    the point lies outside of sweeps the angle of its chord, others are
//!    halved until they do).
//! 4. The kept pieces, ink on their left, are joined into loops: at a
//!    vertex a loop goes on along the contour it came on where that is
//!    kept, else along the piece that turns most to the left. Pieces of
//!    one font piece that follow each other are one again; a loop runs the
//!    way the font's contours ran. A cut loop round no more than a speck is
//!    left out.
//! 5. A loop that is a contour of the font, whole, keeps that contour as it
//!    was: its id, its pieces, its start. Another loop is named after the
//!    first contour it has pieces of, the largest such loop first; the
//!    others take the numbers after the glyph's own contours. Only
//!    geometry of the glyph is used, so the names are the same at every
//!    evaluation.
//!
//! The pieces keep their geometry: lines stay lines, a curve's part is the
//! same curve between the cut points. Different characters are not merged:
//! letters placed over each other stay letters of their own, as before.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use super::geometry::{Curve2, P2, add, cross, dist, dot, norm, perp, scale, sub, unit};
use super::intersect::intersections;
use super::text::{PlacedContour, bezier, piece};
use crate::topo::CurveId;

/// A piece of the glyph: its contour, its index there and its Bézier
/// control points.
struct Piece {
    contour: usize,
    index: usize,
    ctrl: Vec<P2>,
}

/// A piece cut at its vertices: `piece` between `t0 < t1`.
#[derive(Debug, Clone, Copy)]
struct Cut {
    piece: usize,
    t0: f64,
    t1: f64,
    v0: usize,
    v1: usize,
}

/// A kept cut piece in a loop, ink on its left: `forward` when it runs as
/// the font's piece does; it goes from vertex `from` to `to`.
#[derive(Debug, Clone, Copy)]
struct Step {
    piece: usize,
    t0: f64,
    t1: f64,
    forward: bool,
    from: usize,
    to: usize,
}

/// A speck: less area than this times the square of the glyph's size. The
/// points of a font lie on a grid of 1,000 to 2,048 units to the em, on which
/// the smallest triangle has half a square unit, 1e-7 em² and more; what
/// crossing curves close in less is how their points were rounded, and
/// nothing that was drawn (mitcad#8065: the loop between a corner and the
/// crossing beside it).
const SPECK: f64 = 5e-8;

/// The glyph's contours with its strokes merged; None when they stay as
/// the font gives them. `count` is the number of the glyph's contours (the
/// dropped ones included), from which new contours are numbered.
pub(crate) fn merge(contours: &[PlacedContour], count: u32) -> Option<Vec<PlacedContour>> {
    let mut pieces = Vec::new();
    for (c, contour) in contours.iter().enumerate() {
        for (k, part) in contour.parts.iter().enumerate() {
            let ctrl = bezier(part);
            if !(2..=4).contains(&ctrl.len()) {
                return None;
            }
            pieces.push(Piece {
                contour: c,
                index: k,
                ctrl,
            });
        }
    }
    if pieces.is_empty() {
        return None;
    }
    let (lo, hi) = bounds(pieces.iter().flat_map(|p| p.ctrl.iter()));
    let size = dist(lo, hi);
    if !(size.is_finite() && size > 0.0) {
        return None;
    }
    let tol = (1e-8 * size).max(1e-12);
    let near = 10.0 * tol;
    let largest = [lo[0], lo[1], hi[0], hi[1]]
        .iter()
        .fold(0.0_f64, |m, x| m.max(x.abs()));
    let rounding = (1e-12 * size).max(8.0 * f64::EPSILON * largest);
    let speck = SPECK * size * size;
    let curves: Vec<Curve2> = pieces
        .iter()
        .map(|p| piece(&p.ctrl))
        .collect::<Option<_>>()?;
    let boxes: Vec<(P2, P2)> = pieces.iter().map(|p| bounds(p.ctrl.iter())).collect();
    let sizes: Vec<usize> = contours.iter().map(|c| c.parts.len()).collect();
    // 1. The contacts.
    let mut cuts: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; pieces.len()];
    let mut contact = false;
    for a in 0..pieces.len() {
        for b in a + 1..pieces.len() {
            if !boxes_meet(boxes[a], boxes[b], near) {
                continue;
            }
            let mut known = shared_ends(&pieces, a, b, near);
            for (ta, tb) in crossings_past_shared_ends(&pieces[a], &pieces[b], near, tol, rounding)
            {
                contact = true;
                cuts[a].push(ta);
                cuts[b].push(tb);
                known.push(point_at(&pieces[a].ctrl, ta));
            }
            for hit in intersections(&curves[a], &curves[b], tol) {
                if known.iter().any(|s| dist(*s, hit.point) <= near) {
                    continue;
                }
                contact = true;
                cuts[a].push(hit.ta.clamp(0.0, 1.0));
                cuts[b].push(hit.tb.clamp(0.0, 1.0));
            }
        }
    }
    let all: Vec<&[P2]> = pieces.iter().map(|p| p.ctrl.as_slice()).collect();
    let probe = |ctrl: &[P2], t0: f64, t1: f64| -> (i32, i32) {
        let part = sub_piece(ctrl, t0, t1);
        let mid = point_at(&part, 0.5);
        let mut d = derivative(&part, 0.5);
        if norm(d) <= 1e-300 {
            d = sub(part[part.len() - 1], part[0]);
        }
        let n = unit(perp(d));
        let length: f64 = part.windows(2).map(|w| dist(w[0], w[1])).sum();
        let eps = (0.05 * length).min(1e-3 * size).max(2.0 * tol);
        (
            winding(&all, add(mid, scale(n, eps))),
            winding(&all, sub(mid, scale(n, eps))),
        )
    };
    let ink_boundary = |(left, right): (i32, i32)| (left != 0) != (right != 0);
    // 2. Contours that meet nothing: each kept whole or left out.
    if !contact {
        let first = |c: usize| pieces.iter().position(|p| p.contour == c);
        let kept: Vec<PlacedContour> = contours
            .iter()
            .enumerate()
            .filter(|(c, _)| {
                first(*c).is_some_and(|i| ink_boundary(probe(&pieces[i].ctrl, 0.0, 1.0)))
            })
            .map(|(_, contour)| contour.clone())
            .collect();
        return (kept.len() != contours.len()).then_some(kept);
    }
    // 3. Vertices and cut pieces.
    let mut vertices: Vec<(P2, bool)> = Vec::new();
    let mut vertex = |p: P2, exact: bool| -> usize {
        if let Some(i) = vertices.iter().position(|(v, _)| dist(*v, p) <= near) {
            if exact && !vertices[i].1 {
                vertices[i] = (p, true);
            }
            return i;
        }
        vertices.push((p, exact));
        vertices.len() - 1
    };
    let mut pieces_cut: Vec<Cut> = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        let params = &mut cuts[i];
        params.sort_by(f64::total_cmp);
        params.dedup();
        // Cut points at one vertex with nothing between them are one, the
        // piece's own end where it is one of them.
        let mut at: Vec<(f64, usize)> = Vec::new();
        for &t in params.iter() {
            let v = if t <= 0.0 {
                vertex(p.ctrl[0], true)
            } else if t >= 1.0 {
                vertex(p.ctrl[p.ctrl.len() - 1], true)
            } else {
                vertex(point_at(&p.ctrl, t), false)
            };
            if let Some(last) = at.last_mut()
                && last.1 == v
                && extent(&sub_piece(&p.ctrl, last.0, t)) <= near
            {
                if t >= 1.0 {
                    last.0 = 1.0;
                }
                continue;
            }
            at.push((t, v));
        }
        for w in at.windows(2) {
            let ((t0, v0), (t1, v1)) = (w[0], w[1]);
            if t1 > t0 {
                pieces_cut.push(Cut {
                    piece: i,
                    t0,
                    t1,
                    v0,
                    v1,
                });
            }
        }
    }
    let positions: Vec<P2> = vertices.iter().map(|(p, _)| *p).collect();
    // Cut pieces that lie on each other are one: the first of them.
    let mut groups: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    let mut reps: Vec<usize> = Vec::new();
    for (i, cut) in pieces_cut.iter().enumerate() {
        let key = (cut.v0.min(cut.v1), cut.v0.max(cut.v1));
        let same = groups.get(&key).is_some_and(|list| {
            list.iter().any(|&r| {
                let rep = &pieces_cut[r];
                let mid = point_at(&sub_piece(&pieces[cut.piece].ctrl, cut.t0, cut.t1), 0.5);
                piece(&sub_piece(&pieces[rep.piece].ctrl, rep.t0, rep.t1))
                    .is_some_and(|c| c.closest(mid).1 <= 10.0 * near)
            })
        });
        if !same {
            groups.entry(key).or_default().push(i);
            reps.push(i);
        }
    }
    // Two with only a speck between them, and ink on both sides of the pair or
    // on neither, bound nothing. Each side is seen from the piece on it, by the
    // same small step as everywhere: a wider one may cross the letter's own
    // edge, which runs close by in a crotch.
    let mut idle = vec![false; pieces_cut.len()];
    for list in groups.values() {
        for (n, &a) in list.iter().enumerate() {
            for &b in &list[n + 1..] {
                let (one, two) = (&pieces_cut[a], &pieces_cut[b]);
                if idle[a] || idle[b] || one.v0 == one.v1 {
                    continue;
                }
                let area = area_between(one, two, &pieces);
                if area.abs() >= speck {
                    continue;
                }
                let ink_beyond = |cut: &Cut, speck_on_left: bool| {
                    let (left, right) = probe(&pieces[cut.piece].ctrl, cut.t0, cut.t1);
                    (if speck_on_left { right } else { left }) != 0
                };
                let back = two.v0 == one.v1;
                if ink_beyond(one, area > 0.0) == ink_beyond(two, (area > 0.0) == back) {
                    idle[a] = true;
                    idle[b] = true;
                }
            }
        }
    }
    // The cut pieces on the ink's boundary, ink on their left.
    let mut steps: Vec<Step> = Vec::new();
    for &r in &reps {
        if idle[r] {
            continue;
        }
        let cut = pieces_cut[r];
        let sides = probe(&pieces[cut.piece].ctrl, cut.t0, cut.t1);
        if !ink_boundary(sides) {
            continue;
        }
        let forward = sides.0 != 0;
        let (from, to) = if forward {
            (cut.v0, cut.v1)
        } else {
            (cut.v1, cut.v0)
        };
        steps.push(Step {
            piece: cut.piece,
            t0: cut.t0,
            t1: cut.t1,
            forward,
            from,
            to,
        });
    }
    // 4. Loops.
    let loops = trace(&steps, &pieces, &sizes, &positions)?;
    let loops: Vec<Vec<Step>> = loops.into_iter().map(|l| join(&steps, &l)).collect();
    // 5. Contours and their names.
    let whole = |l: &[Step]| -> Option<usize> {
        let c = pieces[l[0].piece].contour;
        let n = sizes[c];
        if l.len() != n
            || l.iter()
                .any(|s| !s.forward || s.t0 != 0.0 || s.t1 != 1.0 || pieces[s.piece].contour != c)
        {
            return None;
        }
        // In the contour's order from some piece on.
        let start = pieces[l[0].piece].index;
        l.iter()
            .enumerate()
            .all(|(k, s)| pieces[s.piece].index == (start + k) % n)
            .then_some(c)
    };
    let mut out: Vec<PlacedContour> = Vec::new();
    let mut fresh: Vec<(usize, f64, Vec<Step>)> = Vec::new();
    let mut specks = false;
    for l in loops {
        if let Some(c) = whole(&l) {
            out.push(contours[c].clone());
            continue;
        }
        let area = loop_area(&l, &pieces);
        if area.abs() < speck {
            specks = true;
            continue;
        }
        let back = l.iter().filter(|s| !s.forward).count();
        let mut l = if 2 * back > l.len() { reversed(&l) } else { l };
        // From its first piece in the font's order.
        let first = (0..l.len())
            .min_by(|&a, &b| {
                let key = |s: &Step| (pieces[s.piece].contour, pieces[s.piece].index);
                key(&l[a])
                    .cmp(&key(&l[b]))
                    .then(l[a].t0.total_cmp(&l[b].t0))
            })
            .unwrap_or(0);
        l.rotate_left(first);
        let owner = l.iter().map(|s| pieces[s.piece].contour).min().unwrap_or(0);
        fresh.push((owner, area.abs(), l));
    }
    if fresh.is_empty() && (out.len() == contours.len() || (specks && out.is_empty())) {
        return None;
    }
    fresh.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    let template = contours.first().map(|c| c.id.clone())?;
    let mut used: Vec<u32> = out.iter().filter_map(|c| contour_index(&c.id)).collect();
    let mut next = count;
    for (owner, _, l) in fresh {
        let own = contour_index(&contours[owner].id).unwrap_or(next);
        let number = if used.contains(&own) {
            while used.contains(&next) {
                next += 1;
            }
            next
        } else {
            own
        };
        used.push(number);
        let mut ctrls: Vec<Vec<P2>> = l
            .iter()
            .map(|s| {
                let ctrl = &pieces[s.piece].ctrl;
                let mut part = if s.t0 == 0.0 && s.t1 == 1.0 {
                    ctrl.clone()
                } else {
                    sub_piece(ctrl, s.t0, s.t1)
                };
                if !s.forward {
                    part.reverse();
                }
                let last = part.len() - 1;
                part[0] = positions[s.from];
                part[last] = positions[s.to];
                part
            })
            .collect();
        // A contour is two pieces at least (`text::composite`).
        if let [one] = &ctrls[..] {
            let (a, b) = split(one, 0.5);
            ctrls = vec![a, b];
        }
        let parts = ctrls
            .iter()
            .map(|c| piece(c))
            .collect::<Option<Vec<Curve2>>>()?;
        out.push(PlacedContour {
            id: renumbered(&template, number),
            parts,
            edges: Vec::new(),
            stroke: false,
        });
    }
    out.sort_by_key(|c| contour_index(&c.id));
    Some(out)
}

/// The contour's index of a glyph contour's name.
pub(crate) fn contour_index(id: &CurveId) -> Option<u32> {
    match id {
        CurveId::Glyph { contour, .. } => Some(*contour),
        _ => None,
    }
}

/// A glyph contour's name with another contour index.
pub(crate) fn renumbered(id: &CurveId, number: u32) -> CurveId {
    match id {
        CurveId::Glyph { text, glyph, .. } => CurveId::Glyph {
            text: *text,
            glyph: *glyph,
            contour: number,
        },
        other => other.clone(),
    }
}

/// The ends that pieces `a` and `b` of one contour share (within `near`):
/// where neighbours meet, or pieces on either side of a piece of no length.
/// None for pieces of different contours.
fn shared_ends(pieces: &[Piece], a: usize, b: usize, near: f64) -> Vec<P2> {
    let (pa, pb) = (&pieces[a], &pieces[b]);
    if pa.contour != pb.contour {
        return Vec::new();
    }
    let ends = |p: &Piece| [p.ctrl[0], p.ctrl[p.ctrl.len() - 1]];
    ends(pa)
        .into_iter()
        .filter(|e| ends(pb).iter().any(|f| dist(*e, *f) <= near))
        .collect()
}

/// Where pieces `a` and `b` of one contour cross again beyond an end they
/// share (parameters on each): a letter's corner whose curves double back
/// (the crotch of an h or an r, mitcad#8065) may have them cross a second
/// time a hair from where they meet. The area between the two points is then
/// narrower than [`intersections`] tells from the curves touching once, so
/// it is looked for here from the shared end, whatever its width.
fn crossings_past_shared_ends(
    a: &Piece,
    b: &Piece,
    near: f64,
    tol: f64,
    rounding: f64,
) -> Vec<(f64, f64)> {
    let mut found = Vec::new();
    if a.contour != b.contour {
        return found;
    }
    let leaving = |p: &Piece, back: bool| -> Vec<P2> {
        let mut ctrl = p.ctrl.clone();
        if back {
            ctrl.reverse();
        }
        ctrl
    };
    let along = |t: f64, back: bool| if back { 1.0 - t } else { t };
    for a_back in [false, true] {
        let from_a = leaving(a, a_back);
        for b_back in [false, true] {
            let from_b = leaving(b, b_back);
            if dist(from_a[0], from_b[0]) > near {
                continue;
            }
            for (u, v) in crossings_from_corner(&from_a, &from_b, near, rounding) {
                let (ta, tb) = (along(u, a_back), along(v, b_back));
                if dist(point_at(&a.ctrl, ta), point_at(&b.ctrl, tb)) <= tol {
                    found.push((ta, tb));
                }
            }
        }
    }
    found
}

/// Where two Bézier pieces that leave one point cross again farther than
/// `near` from it, while both get away from it. At one distance from the
/// corner the points of the two lie on two directions; where the order of
/// these changes, the pieces cross. The directions come from the pieces with
/// their common point divided out ([`directions`]), so they are exact however
/// near the corner they are; pieces less than `rounding` apart are on each
/// other there and tell no order.
fn crossings_from_corner(a: &[P2], b: &[P2], near: f64, rounding: f64) -> Vec<(f64, f64)> {
    let (a, b) = (directions(a), directions(b));
    if directions_apart(&a, &b) {
        return Vec::new();
    }
    let away = |d: &[P2], t: f64| t * norm(point_at(d, t));
    // Parameters by steps of the square root of two, from `near` on to where
    // the piece turns back to the corner, each with its distance from it.
    let steps = |d: &[P2]| -> Vec<(f64, f64)> {
        let mut steps: Vec<(f64, f64)> = (0..200)
            .map(|k| 0.5_f64.powf(f64::from(k) / 2.0))
            .map(|t| (t, away(d, t)))
            .take_while(|&(_, r)| r > near)
            .collect();
        steps.reverse();
        let rising = steps.windows(2).take_while(|w| w[1].1 > w[0].1).count();
        steps.truncate(rising + 1);
        steps
    };
    let (on_a, on_b) = (steps(&a), steps(&b));
    // The parameter on `b` at the distance `r` from the corner.
    let at = |r: f64| -> Option<f64> {
        let i = on_b.iter().position(|&(_, far)| far >= r)?;
        let (mut lo, mut hi) = (if i == 0 { 0.0 } else { on_b[i - 1].0 }, on_b[i].0);
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if away(&b, mid) < r {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(0.5 * (lo + hi))
    };
    // How far `b` lies to the left of `a`'s direction at `u`, as far from
    // the corner; None where it is not on that side of the corner.
    let beside = |u: f64| -> Option<f64> {
        let v = at(away(&a, u))?;
        let (da, db) = (point_at(&a, u), point_at(&b, v));
        (dot(da, db) > 0.0).then(|| v * cross(unit(da), db))
    };
    let mut found = Vec::new();
    let mut last: Option<(f64, bool)> = None;
    for &(u, _) in &on_a {
        let Some(offset) = beside(u) else {
            last = None;
            continue;
        };
        if offset.abs() <= rounding {
            continue;
        }
        let left = offset > 0.0;
        if let Some((before, was_left)) = last
            && was_left != left
        {
            let (mut lo, mut hi) = (before, u);
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if beside(mid).is_some_and(|o| (o > 0.0) == was_left) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let u = 0.5 * (lo + hi);
            if let Some(v) = at(away(&a, u)) {
                found.push((u, v));
            }
        }
        last = Some((u, left));
    }
    found
}

/// The control points of `D` with `B(t) = B(0) + t D(t)`: the direction from
/// the piece's start to each of its points, one degree lower than the piece.
fn directions(ctrl: &[P2]) -> Vec<P2> {
    let degree = (ctrl.len() - 1) as f64;
    ctrl[1..]
        .iter()
        .enumerate()
        .map(|(j, p)| scale(sub(*p, ctrl[0]), degree / (j + 1) as f64))
        .collect()
}

/// Whether a line through the origin has all of `a` on one side and all of
/// `b` on the other: the pieces with these [`directions`] then meet nowhere
/// but at their start.
fn directions_apart(a: &[P2], b: &[P2]) -> bool {
    a.iter().chain(b).filter(|d| norm(**d) > 0.0).any(|d| {
        [perp(*d), scale(perp(*d), -1.0)]
            .iter()
            .any(|n| a.iter().all(|p| dot(*n, *p) >= 0.0) && b.iter().all(|p| dot(*n, *p) <= 0.0))
    })
}

/// The loops of the steps (indices), each closed. None when a loop does
/// not close (no step goes on from a vertex it reached).
fn trace(
    steps: &[Step],
    pieces: &[Piece],
    sizes: &[usize],
    positions: &[P2],
) -> Option<Vec<Vec<usize>>> {
    let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); positions.len()];
    for (i, s) in steps.iter().enumerate() {
        outgoing[s.from].push(i);
    }
    let oriented = |s: &Step| -> Vec<P2> {
        let mut part = sub_piece(&pieces[s.piece].ctrl, s.t0, s.t1);
        if !s.forward {
            part.reverse();
        }
        part
    };
    let leaving = |s: &Step| {
        let part = oriented(s);
        unit(sub(point_at(&part, 1e-3), part[0]))
    };
    let arriving = |s: &Step| {
        let part = oriented(s);
        unit(sub(part[part.len() - 1], point_at(&part, 1.0 - 1e-3)))
    };
    // Whether `b` goes on along the font's contour where `a` ends.
    let goes_on = |a: &Step, b: &Step| {
        let (pa, pb) = (&pieces[a.piece], &pieces[b.piece]);
        if pa.contour != pb.contour || a.forward != b.forward {
            return false;
        }
        let n = sizes[pa.contour];
        if a.forward {
            (a.piece == b.piece && a.t1 == b.t0)
                || (a.t1 == 1.0 && b.t0 == 0.0 && (pa.index + 1) % n == pb.index)
        } else {
            (a.piece == b.piece && a.t0 == b.t1)
                || (a.t0 == 0.0 && b.t1 == 1.0 && (pb.index + 1) % n == pa.index)
        }
    };
    let mut used = vec![false; steps.len()];
    let mut loops = Vec::new();
    for start in 0..steps.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut path = vec![start];
        let mut at = start;
        loop {
            let s = &steps[at];
            let candidates: Vec<usize> = outgoing[s.to]
                .iter()
                .copied()
                .filter(|&e| !used[e] || e == start)
                .collect();
            let next = match candidates.iter().find(|&&e| goes_on(s, &steps[e])) {
                Some(&e) => e,
                None => {
                    let d = arriving(s);
                    *candidates.iter().max_by(|&&x, &&y| {
                        let turn = |e: usize| {
                            let o = leaving(&steps[e]);
                            cross(d, o).atan2(dot(d, o))
                        };
                        turn(x).total_cmp(&turn(y))
                    })?
                }
            };
            if next == start {
                break;
            }
            if path.len() > steps.len() {
                return None;
            }
            used[next] = true;
            path.push(next);
            at = next;
        }
        loops.push(path);
    }
    Some(loops)
}

/// A loop's steps with the parts of one font piece that follow each other
/// joined again.
fn join(steps: &[Step], indices: &[usize]) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    let merged = |a: &Step, b: &Step| -> Option<Step> {
        if a.piece != b.piece || a.forward != b.forward {
            return None;
        }
        if a.forward && a.t1 == b.t0 {
            return Some(Step {
                t1: b.t1,
                to: b.to,
                ..*a
            });
        }
        if !a.forward && a.t0 == b.t1 {
            return Some(Step {
                t0: b.t0,
                to: b.to,
                ..*a
            });
        }
        None
    };
    for &i in indices {
        let s = steps[i];
        match out.last().and_then(|last| merged(last, &s)) {
            Some(m) => *out.last_mut().expect("a last step") = m,
            None => out.push(s),
        }
    }
    if out.len() > 1
        && let Some(m) = merged(&out[out.len() - 1], &out[0])
    {
        out[0] = m;
        out.pop();
    }
    out
}

/// A loop run the other way.
fn reversed(l: &[Step]) -> Vec<Step> {
    l.iter()
        .rev()
        .map(|s| Step {
            forward: !s.forward,
            from: s.to,
            to: s.from,
            ..*s
        })
        .collect()
}

/// The signed area a loop bounds (from points along its pieces).
fn loop_area(l: &[Step], pieces: &[Piece]) -> f64 {
    let mut points = Vec::new();
    for s in l {
        let part = sub_piece(&pieces[s.piece].ctrl, s.t0, s.t1);
        let mut along: Vec<P2> = (0..8)
            .map(|k| point_at(&part, f64::from(k) / 8.0))
            .collect();
        if !s.forward {
            along.push(point_at(&part, 1.0));
            along.reverse();
            along.pop();
        }
        points.extend(along);
    }
    let n = points.len();
    // From a point of the loop: a small one far from the origin keeps its
    // digits.
    (0..n)
        .map(|i| {
            cross(
                sub(points[i], points[0]),
                sub(points[(i + 1) % n], points[0]),
            )
        })
        .sum::<f64>()
        / 2.0
}

/// The area between two cut pieces that run between the same two vertices,
/// positive where it lies on the left of `a`.
fn area_between(a: &Cut, b: &Cut, pieces: &[Piece]) -> f64 {
    let there = Step {
        piece: a.piece,
        t0: a.t0,
        t1: a.t1,
        forward: true,
        from: a.v0,
        to: a.v1,
    };
    let back = Step {
        piece: b.piece,
        t0: b.t0,
        t1: b.t1,
        forward: b.v0 == a.v1,
        from: a.v1,
        to: a.v0,
    };
    loop_area(&[there, back], pieces)
}

/// How many times the pieces (closed contours together) wind round `p`,
/// counter-clockwise positive.
fn winding(pieces: &[&[P2]], p: P2) -> i32 {
    let total: f64 = pieces.iter().map(|ctrl| swept(ctrl, p, 0)).sum();
    (total / TAU).round() as i32
}

/// The angle a Bézier piece sweeps about `p`. Outside its control points'
/// box (so outside their hull) the piece and its chord sweep the same
/// angle; otherwise its halves are summed.
fn swept(ctrl: &[P2], p: P2, depth: u32) -> f64 {
    let chord = || {
        let a = sub(ctrl[0], p);
        let b = sub(ctrl[ctrl.len() - 1], p);
        cross(a, b).atan2(dot(a, b))
    };
    if ctrl.len() <= 2 || depth >= 48 {
        return chord();
    }
    let (lo, hi) = bounds(ctrl.iter());
    if p[0] < lo[0] || p[0] > hi[0] || p[1] < lo[1] || p[1] > hi[1] {
        return chord();
    }
    let (left, right) = split(ctrl, 0.5);
    swept(&left, p, depth + 1) + swept(&right, p, depth + 1)
}

/// The point at `t` of a Bézier piece (de Casteljau).
fn point_at(ctrl: &[P2], t: f64) -> P2 {
    let mut v = ctrl.to_vec();
    for n in (1..v.len()).rev() {
        for i in 0..n {
            v[i] = add(v[i], scale(sub(v[i + 1], v[i]), t));
        }
    }
    v[0]
}

/// The derivative at `t` of a Bézier piece.
fn derivative(ctrl: &[P2], t: f64) -> P2 {
    let n = ctrl.len() - 1;
    if n == 0 {
        return [0.0, 0.0];
    }
    let hodograph: Vec<P2> = ctrl
        .windows(2)
        .map(|w| scale(sub(w[1], w[0]), n as f64))
        .collect();
    point_at(&hodograph, t)
}

/// A Bézier piece split at `t` into its two parts (de Casteljau).
fn split(ctrl: &[P2], t: f64) -> (Vec<P2>, Vec<P2>) {
    let mut v = ctrl.to_vec();
    let mut left = vec![v[0]];
    let mut right = vec![v[v.len() - 1]];
    for n in (1..v.len()).rev() {
        for i in 0..n {
            v[i] = add(v[i], scale(sub(v[i + 1], v[i]), t));
        }
        left.push(v[0]);
        right.push(v[n - 1]);
    }
    right.reverse();
    (left, right)
}

/// The part of a Bézier piece between `t0 < t1`, the same curve there.
fn sub_piece(ctrl: &[P2], t0: f64, t1: f64) -> Vec<P2> {
    let head = if t1 < 1.0 {
        split(ctrl, t1).0
    } else {
        ctrl.to_vec()
    };
    if t0 > 0.0 && t1 > 0.0 {
        split(&head, (t0 / t1).min(1.0)).1
    } else {
        head
    }
}

/// The lowest and highest x and y of points.
fn bounds<'a>(points: impl Iterator<Item = &'a P2>) -> (P2, P2) {
    points.fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            )
        },
    )
}

/// The size of a piece's control points' box.
fn extent(ctrl: &[P2]) -> f64 {
    let (lo, hi) = bounds(ctrl.iter());
    dist(lo, hi)
}

/// Whether two boxes come within `gap` of each other.
fn boxes_meet(a: (P2, P2), b: (P2, P2), gap: f64) -> bool {
    a.0[0] <= b.1[0] + gap
        && b.0[0] <= a.1[0] + gap
        && a.0[1] <= b.1[1] + gap
        && b.0[1] <= a.1[1] + gap
}
