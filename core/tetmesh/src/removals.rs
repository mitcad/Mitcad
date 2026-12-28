// SPDX-License-Identifier: MIT
//! FieldCraft's topological pass (edges and faces taken out for better
//! elements) without the tries that cannot succeed (mitcad#7201).
//!
//! `improve::topological_pass` tries an element's six edges and four faces,
//! one after another, on every element below 40°, and nearly every try ends
//! where it finds the new elements no better. Whether one can be better
//! depends on the elements round the edge or the face alone. That is found
//! here without changing the mesh ([`look`]), on several cores for a block of
//! elements; then, in the order of the list, FieldCraft's own pass is asked
//! about each element that may change, and about each one whose surroundings
//! an earlier change of the block has touched. The changes and their order
//! are the old ones, so the mesh is the same to the bit on any number of
//! threads.
//!
//! [`look`] follows `delete_flat` and `collapse_into_crease` of
//! `third_party/fieldcraft/crates/mesh/src/tet/improve.rs` and
//! `remove_edge_at` and `remove_face` of `tet/ops.rs` of the vendored
//! FieldCraft (MIT OR Apache-2.0, used under MIT, Copyright (c) 2026
//! FieldCraft contributors), which can only be asked by letting them change
//! the mesh; whatever it leaves out makes it answer "may change". When the
//! vendored copy is updated, the two are compared; the tests below hold them
//! to the same mesh.

use fieldcraft_mesh::Result;
use fieldcraft_mesh::predicates::Sign;
use fieldcraft_mesh::tet::complex::{EDGES, NONE, Removed, Step, TetComplex, face_toward, sorted2};
use fieldcraft_mesh::tet::{improve, measure, ops};
use fieldcraft_model::progress;
use mitcad_vec3::{self as v3, Vec3};

/// The elements looked at before any of them is changed: few enough that
/// the changes made since touch a small share of them.
const BLOCK: usize = 1 << 13;

/// The elements one task looks at.
const AT_ONCE: usize = 32;

/// The most points round an edge that is taken out, one more at the
/// boundary, and the most faces taken out together.
const RING: usize = ops::MAX_RING + 1;
const FACES: usize = 8;

/// An element of a quality up to this may be taken into a crease.
const CREASE: f64 = 0.1;

/// An element no try changes, with the other points the tries read: it is so
/// for as long as nothing changes round any of them.
struct Quiet {
    corners: [u32; 4],
    others: Vec<u32>,
}

/// The new elements round an edge better than the worst now, for a chain of
/// `count` points round it (Klincsek's table; `quality(i, k, j)` of the two
/// elements of a triangle of the chain). Only what is above `worst` counts,
/// so a part no better ends every triangulation it would be in.
fn chain_improves(count: usize, worst: f64, quality: impl Fn(usize, usize, usize) -> f64) -> bool {
    let mut best = [[f64::INFINITY; RING]; RING];
    for i in (0..count.saturating_sub(2)).rev() {
        for j in i + 2..count {
            let mut most = f64::NEG_INFINITY;
            for k in i + 1..j {
                let parts = best[i][k].min(best[k][j]);
                if parts > worst && parts > most {
                    most = most.max(parts.min(quality(i, k, j)));
                }
            }
            best[i][j] = most;
        }
    }
    count > 2 && best[0][count - 1] > worst
}

/// The elements round an edge and the points they go round it by, in the
/// order of FieldCraft's `EdgeRing`.
struct Ring {
    points: [u32; RING + 1],
    count: usize,
    tets: [u32; RING],
    len: usize,
    closed: bool,
}

/// What goes round an edge.
enum Round {
    Ring(Ring),
    /// More elements than an edge that is taken out has.
    TooMany,
    /// Something FieldCraft must be asked about.
    Ask,
}

/// The ring of the edge `ab` from the element `start` that has it.
fn ring(cx: &TetComplex, start: u32, a: u32, b: u32) -> Result<Round> {
    let corners = cx.tet(start)?;
    let mut others = corners.into_iter().filter(|&v| v != a && v != b);
    let (Some(c), Some(d)) = (others.next(), others.next()) else {
        return Ok(Round::Ask);
    };
    let (c, d) = match cx.orient([a, b, c, d])? {
        Sign::Positive => (c, d),
        Sign::Negative => (d, c),
        Sign::Zero => return Ok(Round::Ask),
    };
    // The element across the face opposite `prev` and its new point, none at
    // the boundary; the point is `NONE` where the mesh has no such.
    let across = |tet: u32, prev: u32, cur: u32| -> Result<Option<(u32, u32)>> {
        let Some(k) = cx.tet(tet)?.iter().position(|&v| v == prev) else {
            return Ok(Some((NONE, NONE)));
        };
        let next = cx.adj(tet)?[k];
        if next == NONE {
            return Ok(None);
        }
        let mut corners = cx.tet(next)?.into_iter();
        let point = corners.find(|&v| v != a && v != b && v != cur);
        Ok(Some((next, point.unwrap_or(NONE))))
    };
    let mut out = Ring {
        points: [NONE; RING + 1],
        count: 2,
        tets: [NONE; RING],
        len: 1,
        closed: false,
    };
    (out.points[0], out.points[1]) = (c, d);
    out.tets[0] = start;
    let (mut tet, mut prev, mut cur) = (start, c, d);
    while let Some((next, point)) = across(tet, prev, cur)? {
        if next == start {
            out.closed = true;
            break;
        }
        if point == NONE {
            return Ok(Round::Ask);
        }
        if out.len == RING {
            return Ok(Round::TooMany);
        }
        out.tets[out.len] = next;
        out.len += 1;
        // The last element of a closed ring comes back to the first point.
        if point != c {
            out.points[out.count] = point;
            out.count += 1;
        }
        (tet, prev, cur) = (next, cur, point);
    }
    if !out.closed {
        // Back from the start to the other face on the boundary.
        let (mut tet, mut prev, mut cur) = (start, d, c);
        while let Some((next, point)) = across(tet, prev, cur)? {
            if point == NONE {
                return Ok(Round::Ask);
            }
            if out.len == RING {
                return Ok(Round::TooMany);
            }
            out.tets.copy_within(0..out.len, 1);
            out.tets[0] = next;
            out.len += 1;
            out.points.copy_within(0..out.count, 1);
            out.points[0] = point;
            out.count += 1;
            (tet, prev, cur) = (next, cur, point);
        }
        // Its direction is judged by its first element.
        if cx.orient([a, b, out.points[0], out.points[1]])? != Sign::Positive {
            return Ok(Round::Ask);
        }
    }
    if out.count != out.len + usize::from(!out.closed) {
        return Ok(Round::Ask);
    }
    Ok(if out.count > ops::MAX_RING + usize::from(!out.closed) {
        Round::TooMany
    } else {
        Round::Ring(out)
    })
}

/// Whether the edge `ab` of the element `tet` may be taken out for better
/// elements (`remove_edge_at`).
fn edge_may_go(cx: &TetComplex, tet: u32, a: u32, b: u32) -> Result<bool> {
    let ring = match ring(cx, tet, a, b)? {
        Round::Ring(ring) => ring,
        Round::TooMany => return Ok(false),
        Round::Ask => return Ok(true),
    };
    let (points, tets) = (&ring.points[..ring.count], &ring.tets[..ring.len]);
    let (xa, xb) = (cx.xyz(a)?, cx.xyz(b)?);
    let mut x = [[0.0; 3]; RING + 1];
    for (x, &v) in x.iter_mut().zip(points) {
        *x = cx.xyz(v)?;
    }
    if !ring.closed {
        // An edge of the boundary goes only between two faces of one face
        // of the body that are nearly flat.
        if cx.curve(a, b).is_some() {
            return Ok(false);
        }
        let last = ring.count - 1;
        let sides = [(tets[0], points[0]), (tets[ring.len - 1], points[last])];
        let mut tags = [NONE; 2];
        for (tag, (tet, v)) in tags.iter_mut().zip(sides) {
            match ops::boundary_tag(cx, tet, [a, b, v])? {
                Some(found) => *tag = found,
                None => return Ok(false),
            }
        }
        let turn = v3::dot(
            measure::triangle_normal(xa, xb, x[0]),
            measure::triangle_normal(xa, x[last], xb),
        );
        if tags[0] != tags[1] || turn.is_nan() || turn < ops::BOUNDARY_FLIP_COS {
            return Ok(false);
        }
    }
    let worst = ops::worst(cx, tets)?;
    Ok(chain_improves(ring.count, worst, |i, k, j| {
        let above = measure::quality(&[x[i], x[j], x[k], xa]);
        if above > worst {
            above.min(measure::quality(&[x[i], x[k], x[j], xb]))
        } else {
            above
        }
    }))
}

/// Whether the face opposite corner `k` of the element `tet`, with others
/// beside it between the same two points or alone, may be taken out for
/// better elements (`remove_face`). The points it reads besides the
/// element's own are added to `others`.
fn face_may_go(cx: &TetComplex, tet: u32, k: usize, others: &mut Vec<u32>) -> Result<bool> {
    let (corners, beside) = (cx.tet(tet)?, cx.adj(tet)?);
    let across = beside[k];
    if across == NONE {
        return Ok(false);
    }
    let a = corners[k];
    let face = face_toward(corners, k);
    let mut beyond = cx.tet(across)?.into_iter();
    let Some(b) = beyond.find(|v| !face.contains(v)) else {
        return Ok(false);
    };
    others.push(b);
    // Never where the mesh has the line between the two points already, as
    // it does round an edge of the face with three elements.
    for next in beside {
        if next != NONE && next != across && cx.tet(next)?.contains(&b) {
            return Ok(false);
        }
    }
    // Each face with its element on the side of `a`.
    let mut faces: Vec<([u32; 3], u32)> = vec![(face, tet)];
    let mut worst = ops::worst(cx, &[tet, across])?;
    loop {
        // The edges of one face alone, each as its face has it.
        let mut edges: Vec<(u32, u32, u32, usize)> = Vec::with_capacity(3 * faces.len());
        for &([p, q, r], from) in &faces {
            for (p, q) in [(p, q), (q, r), (r, p)] {
                let same = |e: &&mut (u32, u32, u32, usize)| sorted2(e.0, e.1) == sorted2(p, q);
                match edges.iter_mut().find(same) {
                    Some(edge) => edge.3 += 1,
                    None => edges.push((p, q, from, 1)),
                }
            }
        }
        edges.retain(|e| e.3 == 1);
        edges.sort_unstable();
        let mut improves = true;
        for &(p, q, ..) in &edges {
            let mut new = [p, q, b, a];
            if cx.orient(new)? != Sign::Positive {
                new = [q, p, b, a];
            }
            if ops::tet_quality(cx, new)? <= worst {
                improves = false;
                break;
            }
        }
        if improves {
            return Ok(true);
        }
        if faces.len() == FACES {
            return Ok(false);
        }
        // The first edge with another face between `a` and `b` beyond it.
        let mut grown = None;
        for &(p, q, from, _) in &edges {
            if let Some(next) = face_beyond(cx, [a, b], [p, q], from)? {
                grown = Some(next);
                break;
            }
        }
        let Some((x, above, below)) = grown else {
            return Ok(false);
        };
        others.push(x.1);
        faces.push((x.0, above));
        worst = worst.min(ops::worst(cx, &[above, below])?);
    }
}

/// A face between two points: its corners and the new one of them.
type Beyond = ([u32; 3], u32);

/// The face beside the edge `pq` between the points `a` and `b`, beyond the
/// one whose element on the side of `a` is `from`, with its elements on the
/// sides of `a` and `b` (`sandwiched_across`).
fn face_beyond(
    cx: &TetComplex,
    [a, b]: [u32; 2],
    [p, q]: [u32; 2],
    from: u32,
) -> Result<Option<(Beyond, u32, u32)>> {
    let not = |tet: u32, known: [u32; 3]| -> Result<Option<usize>> {
        let corners = cx.tet(tet)?;
        Ok(corners.iter().position(|v| !known.contains(v)))
    };
    let Some(third) = not(from, [a, p, q])? else {
        return Ok(None);
    };
    let above = cx.adj(from)?[third];
    if above == NONE {
        return Ok(None);
    }
    let Some(at) = not(above, [a, p, q])? else {
        return Ok(None);
    };
    let corners = cx.tet(above)?;
    let x = corners[at];
    let Some(k) = corners.iter().position(|&v| v == a).filter(|_| x != b) else {
        return Ok(None);
    };
    let below = cx.adj(above)?[k];
    if below == NONE || !cx.tet(below)?.contains(&b) {
        return Ok(None);
    }
    Ok(Some((([p, q, x], x), above, below)))
}

/// Whether the pass would leave the element `tet` as it is; none when it may
/// change something, or when there is no such element.
fn look(cx: &TetComplex, tet: u32) -> Result<Option<Quiet>> {
    if !cx.is_live(tet) {
        return Ok(None);
    }
    let corners = cx.tet(tet)?;
    let (beside, tags) = (cx.adj(tet)?, cx.tags(tet)?);
    // An element with two faces on the boundary: a flat one on one face of
    // the body goes, and a flat one at a crease into it.
    let mut open = (0..4).filter(|&k| beside[k] == NONE);
    if let (Some(i), Some(j), None) = (open.next(), open.next(), open.next()) {
        let normal = |k: usize| -> Result<Vec3> {
            let [a, b, c] = face_toward(corners, k);
            Ok(measure::triangle_normal(cx.xyz(a)?, cx.xyz(b)?, cx.xyz(c)?))
        };
        let may = if tags[i] == tags[j] {
            v3::dot(normal(i)?, normal(j)?) >= ops::BOUNDARY_FLIP_COS
        } else {
            ops::tet_quality(cx, corners)? <= CREASE
        };
        if may {
            return Ok(None);
        }
    }
    for (i, j) in EDGES {
        if edge_may_go(cx, tet, corners[i], corners[j])? {
            return Ok(None);
        }
    }
    let mut others = Vec::new();
    for k in 0..4 {
        if face_may_go(cx, tet, k, &mut others)? {
            return Ok(None);
        }
    }
    Ok(Some(Quiet { corners, others }))
}

/// The pass over a few elements, one after another: the changes made.
pub(crate) fn few(cx: &mut TetComplex, list: &[u32]) -> Result<usize> {
    let mut changes = 0;
    for &tet in list {
        if cx.is_live(tet) && look(cx, tet)?.is_none() {
            changes += improve::topological_pass(cx, &[tet])?;
        }
    }
    Ok(changes)
}

/// The pass over the elements `list` (see the module): the changes made.
pub(crate) fn pass(cx: &mut TetComplex, list: &[u32]) -> Result<usize> {
    let mut changes = 0;
    // The last block in which something changed round each point, from 1.
    let mut touched = vec![0; cx.point_count()];
    for (block, tets) in (1u32..).zip(list.chunks(BLOCK)) {
        progress::check()?;
        let looks = {
            let cx = &*cx;
            fieldcraft_parallel::map_grained(tets.len(), AT_ONCE, |i| look(cx, tets[i]))
        };
        for (&tet, quiet) in tets.iter().zip(looks) {
            let as_seen = |v: &u32| touched[*v as usize] != block;
            if quiet?.is_some_and(|q| q.corners.iter().chain(&q.others).all(as_seen)) {
                continue;
            }
            changes += change(cx, tet, &mut touched, block)?;
        }
    }
    Ok(changes)
}

/// Asks FieldCraft's pass about one element, and notes in `touched` the
/// points of the elements it takes out and makes.
fn change(cx: &mut TetComplex, tet: u32, touched: &mut [u32], block: u32) -> Result<usize> {
    let recording = std::mem::replace(&mut cx.journal.recording, true);
    let before = cx.journal.steps.len();
    let made = improve::topological_pass(cx, &[tet]);
    for step in &cx.journal.steps[before..] {
        let (gone, new): (&[Removed], &[[u32; 4]]) = match step {
            Step::Replaced { removed, added, .. } => (removed.as_slice(), added.as_slice()),
            Step::Deleted { removed, .. } => (std::slice::from_ref(removed), &[][..]),
            _ => continue,
        };
        for &v in gone.iter().map(|r| &r.vs).chain(new).flatten() {
            touched[v as usize] = block;
        }
    }
    if !recording {
        cx.journal.steps.truncate(before);
    }
    cx.journal.recording = recording;
    made
}

#[cfg(test)]
mod tests;
