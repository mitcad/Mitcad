// SPDX-License-Identifier: MIT
//! FieldCraft's coarsening and its improvement of the worst elements, with
//! what each point, edge and element asks for found on several cores
//! (mitcad#7201).
//!
//! The improvement (`tet::improve::improve`) is up to ten passes, each of
//! which smooths every point of an element below 40°, tries to take out the
//! edges and faces of each such element, and tries new points in up to 2 000
//! of the worst, each of them smoothed with its neighbours and undone when
//! it betters nothing. On a lattice of 760 000 elements nearly every point is
//! smoothed in every pass, one after another. Here the smoothing is
//! [`crate::smoothing`]'s, the tries are [`crate::removals`]' and the
//! elements are measured in parallel, once for all that read them. The steps,
//! their order and their limits are FieldCraft's, so the mesh is the same to
//! the bit.
//!
//! The schedule and the insertion of a point are
//! `third_party/fieldcraft/crates/mesh/src/tet/improve.rs` of the vendored
//! FieldCraft and [`coarsen`] is its `refine::coarsen` (MIT OR Apache-2.0,
//! used under MIT, Copyright (c) 2026 FieldCraft contributors), written
//! again since the parts are private and the files are not changed. When the
//! vendored copy is updated, they are compared; the tests below hold them to
//! the same mesh.

use fieldcraft_mesh::Result;
use fieldcraft_mesh::predicates::Point3;
use fieldcraft_mesh::tet::complex::{
    EDGES, IdMap, NONE, Step, TetComplex, VertexKind, Walk, face_toward, sorted2, sorted4,
};
use fieldcraft_mesh::tet::improve::{
    ImproveOptions, ImproveStats, MAX_INSERTION_LIST, SIN_40, SIN_DEG,
};
use fieldcraft_mesh::tet::measure;
use fieldcraft_mesh::tet::ops::{self, Site};
use fieldcraft_mesh::tet::refine::{Context, MIN_GAP};
use fieldcraft_model::progress;
use mitcad_vec3::{self as v3, Vec3};

use crate::smoothing::{Ground, Measured, smooth_vertex, worst_pass};
use crate::{removals, stages};

/// The edges one task measures.
const MEASURED: usize = 512;

/// The elements tried between two looks at a cancel.
const TRIES: usize = 32;

/// The most steps from an element to a point beside it.
const WALK: usize = 1 << 12;

/// The least length of the sum of two faces' unit normals for the edge
/// between them to be nearly flat (25°).
const NEARLY_FLAT: f64 = 1.952;

/// The limits of [`coarsen`], against the size: edges shorter than `short`
/// go, the new ones stay below `long`; the worst element round them stays
/// above `floor` or what it was; in at most `passes` passes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Coarsening {
    pub short: f64,
    pub long: f64,
    pub floor: f64,
    pub passes: usize,
}

/// The middle of two points.
fn middle(a: Vec3, b: Vec3) -> Vec3 {
    v3::scale(v3::add(a, b), 0.5)
}

/// Takes out the edges too short for the size, the shortest against it
/// first (`refine::coarsen`): the edges taken out.
pub(crate) fn coarsen(
    cx: &mut TetComplex,
    ground: &Ground<'_>,
    limits: Coarsening,
) -> Result<usize> {
    let context = ground.context();
    let mut done = 0;
    for _ in 0..limits.passes {
        progress::check()?;
        let mut edges: Vec<(u32, u32)> = cx
            .live_tets()
            .flat_map(|(_, corners)| EDGES.map(|(i, j)| sorted2(corners[i], corners[j])))
            .collect();
        edges.sort_unstable();
        edges.dedup();
        let shares = {
            let cx = &*cx;
            fieldcraft_parallel::map_grained(edges.len(), MEASURED, |i| -> Result<Option<f64>> {
                let (a, b) = edges[i];
                let (a, b) = (cx.xyz(a)?, cx.xyz(b)?);
                let length = v3::distance(a, b);
                let h = ground.context().h(middle(a, b), length);
                Ok((length < limits.short * h).then(|| length / h))
            })
        };
        let mut short = Vec::new();
        for (&(a, b), share) in edges.iter().zip(shares) {
            if let Some(share) = share? {
                short.push((share, a, b));
            }
        }
        short.sort_by(|x: &(f64, u32, u32), y| {
            x.0.total_cmp(&y.0).then((x.1, x.2).cmp(&(y.1, y.2)))
        });
        let mut changed = 0;
        for (i, (_, a, b)) in short.into_iter().enumerate() {
            if i.is_multiple_of(MEASURED) {
                progress::check()?;
            }
            if !cx.is_used(a) || !cx.is_used(b) {
                continue;
            }
            let (pa, pb) = (cx.xyz(a)?, cx.xyz(b)?);
            let longest = limits.long * context.h(middle(pa, pb), v3::distance(pa, pb));
            if ops::collapse(cx, a, b, longest, limits.floor)?
                || ops::collapse(cx, b, a, longest, limits.floor)?
            {
                changed += 1;
            }
        }
        done += changed;
        if changed == 0 {
            break;
        }
    }
    Ok(done)
}

/// How good a mesh is: its worst element, and the means of the elements'
/// quality cut off at each of [`SIN_DEG`].
#[derive(Clone, Copy, Debug)]
struct Indicators {
    worst: f64,
    means: [f64; SIN_DEG.len()],
}

impl Indicators {
    fn new(measured: &Measured) -> Self {
        let mut worst = f64::INFINITY;
        let mut means = [0.0; SIN_DEG.len()];
        for &q in &measured.quality {
            worst = worst.min(q);
            for (mean, most) in means.iter_mut().zip(SIN_DEG) {
                *mean += q.min(most);
            }
        }
        let count = measured.quality.len().max(1) as f64;
        Self {
            worst,
            means: means.map(|m| m / count),
        }
    }

    fn progressed(&self, before: &Self) -> bool {
        let mut means = self.means.iter().zip(before.means);
        self.worst > before.worst || means.any(|(now, before)| *now >= before + 1e-4)
    }
}

/// The improvement (`improve::improve`).
pub(crate) fn improve(
    cx: &mut TetComplex,
    ground: &Ground<'_>,
    options: &ImproveOptions,
) -> Result<ImproveStats> {
    let mut stats = ImproveStats::default();
    // The mesh as it is, measured: what a pass ends with the next begins with.
    let measured = Measured::new(cx)?;
    let mut now = smooth_and_flip(cx, ground, options, &measured, &mut stats)?;
    let mut failed = 0;
    while failed < 3 {
        if stats.passes >= options.max_passes {
            let passes = options.max_passes;
            stats.stopped = Some(format!("improvement stopped after {passes} passes"));
            break;
        }
        stats.passes += 1;
        progress::stage("Improvement pass", Some(options.max_passes as f64), "");
        progress::count(stats.passes as f64);
        progress::check()?;
        let before = Indicators::new(&now);
        now = smooth_and_flip(cx, ground, options, &now, &mut stats)?;
        // New points where that was not enough, or left an element below
        // the target.
        let between = Indicators::new(&now);
        let wanted = !between.progressed(&before) || between.worst < options.target;
        if wanted && stats.inserted < options.max_insertions {
            let list = worst_elements(&now, failed == 1);
            let budget = options.max_insertions - stats.inserted;
            let _piece = stages::piece("insertions");
            stats.inserted += insertion_pass(cx, ground, &list, budget, options.good)?;
            now = Measured::new(cx)?;
        }
        let after = Indicators::new(&now);
        stats.worst.push(after.worst);
        if after.progressed(&before) {
            failed = 0;
        } else {
            failed += 1;
        }
    }
    if stats.stopped.is_none() && stats.inserted >= options.max_insertions {
        let most = options.max_insertions;
        stats.stopped = Some(format!("improvement stopped at {most} inserted vertices"));
    }
    Ok(stats)
}

/// Smooths the points of the elements below the threshold and tries to take
/// out the edges and faces of those still below it; the mesh measured after
/// that.
fn smooth_and_flip(
    cx: &mut TetComplex,
    ground: &Ground<'_>,
    options: &ImproveOptions,
    measured: &Measured,
    stats: &mut ImproveStats,
) -> Result<Measured> {
    {
        let _piece = stages::piece("smoothing");
        stats.smoothed += worst_pass(cx, ground, measured, options.good)?;
    }
    let _piece = stages::piece("flips");
    let smoothed = Measured::new(cx)?;
    let changes = removals::pass(cx, &smoothed.below(options.good))?;
    stats.topological += changes;
    if changes == 0 {
        return Ok(smoothed);
    }
    Measured::new(cx)
}

/// The elements new points are tried in, the worst first: the worst 3.5 %,
/// or every one below 40° when a pass has failed already.
fn worst_elements(measured: &Measured, failed: bool) -> Vec<u32> {
    let mut scored: Vec<(f64, u32)> = measured.iter().map(|(tet, _, q)| (q, tet)).collect();
    scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let count = if failed {
        MAX_INSERTION_LIST
    } else {
        (scored.len() * 35)
            .div_ceil(1000)
            .clamp(1, MAX_INSERTION_LIST)
    };
    scored
        .iter()
        .filter(|s| !failed || s.0 < SIN_40)
        .take(count)
        .map(|s| s.1)
        .collect()
}

/// The worst quality of the elements changed since step `len` of the
/// journal, before and now.
fn change_quality(cx: &mut TetComplex, len: usize) -> Result<(f64, f64)> {
    // Where each moved point was, and how often each element was made less
    // how often it was taken out, by its sorted corners.
    let mut first: IdMap<u32, Point3> = IdMap::default();
    let mut net: IdMap<[u32; 4], (i32, [u32; 4])> = IdMap::default();
    for step in cx.journal.steps.get(len..).unwrap_or_default() {
        match step {
            Step::Moved { v, from } => {
                first.entry(*v).or_insert(*from);
            }
            Step::Replaced { removed, added, .. } => {
                for r in removed {
                    net.entry(sorted4(r.vs)).or_insert((0, r.vs)).0 -= 1;
                }
                for &corners in added {
                    net.entry(sorted4(corners)).or_insert((0, corners)).0 += 1;
                }
            }
            Step::Deleted { removed, .. } => {
                net.entry(sorted4(removed.vs)).or_insert((0, removed.vs)).0 -= 1;
            }
            _ => {}
        }
    }
    let quality_before = |cx: &TetComplex, corners: [u32; 4]| -> Result<f64> {
        let mut x = [[0.0; 3]; 4];
        for (x, v) in x.iter_mut().zip(corners) {
            *x = match first.get(&v) {
                Some(p) => p.coords(),
                None => cx.xyz(v)?,
            };
        }
        Ok(measure::quality(&x))
    };
    // The smallest of the elements' does not depend on their order.
    let (mut before, mut after) = (f64::INFINITY, f64::INFINITY);
    for &(count, corners) in net.values() {
        if count < 0 {
            before = before.min(quality_before(cx, corners)?);
        } else if count > 0 {
            after = after.min(ops::tet_quality(cx, corners)?);
        }
    }
    for &v in first.keys() {
        if !cx.is_used(v) {
            continue;
        }
        for tet in cx.star(v)? {
            let corners = cx.tet(tet)?;
            if net.get(&sorted4(corners)).is_some_and(|e| e.0 > 0) {
                continue;
            }
            after = after.min(ops::tet_quality(cx, corners)?);
            before = before.min(quality_before(cx, corners)?);
        }
    }
    Ok((before, after))
}

/// Puts a point in at `p`, smooths it, flips and smooths round it, and keeps
/// that when the worst element changed is better than before; whether it is
/// kept.
fn attempt_insert(
    cx: &mut TetComplex,
    context: &Context<'_>,
    p: Point3,
    kind: VertexKind,
    site: Site,
) -> Result<bool> {
    let recording = std::mem::replace(&mut cx.journal.recording, true);
    let len = cx.journal.steps.len();
    let kept = insert(cx, context, p, kind, site, len);
    if !matches!(kept, Ok(true)) {
        cx.rollback(len)?;
    }
    if !recording {
        cx.journal.steps.truncate(len);
    }
    cx.journal.recording = recording;
    kept
}

fn insert(
    cx: &mut TetComplex,
    context: &Context<'_>,
    p: Point3,
    kind: VertexKind,
    site: Site,
    len: usize,
) -> Result<bool> {
    // Not beside another point, or a stubborn element would draw point after
    // point.
    let gap = MIN_GAP * context.h(p.coords(), 0.0);
    let Some(v) = ops::insert_delaunay_apart(cx, p, kind, site, gap)? else {
        return Ok(false);
    };
    for _ in 0..4 {
        smooth_vertex(cx, context, v)?;
        if !cx.is_used(v) {
            break;
        }
        let star = cx.star(v)?;
        if removals::few(cx, &star)? == 0 {
            break;
        }
    }
    if cx.is_used(v) {
        let mut around = cx.neighbours(v)?;
        around.push(v);
        for u in around {
            smooth_vertex(cx, context, u)?;
        }
    }
    let (before, after) = change_quality(cx, len)?;
    Ok(after > before && after.is_finite())
}

/// Tries a new point in each of the elements `list`, at most `budget` of
/// them kept; the points kept.
fn insertion_pass(
    cx: &mut TetComplex,
    ground: &Ground<'_>,
    list: &[u32],
    budget: usize,
    good: f64,
) -> Result<usize> {
    let context = ground.context();
    let mut kept = 0;
    for (i, &tet) in list.iter().enumerate() {
        if kept >= budget {
            break;
        }
        if i.is_multiple_of(TRIES) {
            progress::check()?;
        }
        if !cx.is_live(tet) || ops::tet_quality(cx, cx.tet(tet)?)? >= good {
            continue;
        }
        kept += usize::from(insert_in(cx, &context, tet)?);
    }
    Ok(kept)
}

/// The unit normal of the face opposite corner `k`, into the element.
fn face_normal(cx: &TetComplex, corners: [u32; 4], k: usize) -> Result<Vec3> {
    let [a, b, c] = face_toward(corners, k);
    Ok(measure::triangle_normal(cx.xyz(a)?, cx.xyz(b)?, cx.xyz(c)?))
}

/// Tries new points in one element, until one is kept.
fn insert_in(cx: &mut TetComplex, context: &Context<'_>, tet: u32) -> Result<bool> {
    let corners = cx.tet(tet)?;
    let (beside, tags) = (cx.adj(tet)?, cx.tags(tet)?);
    // Between two faces of the boundary that meet nearly flat, a point
    // inside off their edge: the element is flat however its corners move.
    let open: Vec<usize> = (0..4).filter(|&k| beside[k] == NONE).collect();
    if let [i, j] = open[..] {
        let edge: Vec<u32> = (0..4)
            .filter(|&k| k != i && k != j)
            .map(|k| corners[k])
            .collect();
        let inward = v3::add(face_normal(cx, corners, i)?, face_normal(cx, corners, j)?);
        let length = v3::norm(inward);
        let (pa, pb) = (cx.xyz(edge[0])?, cx.xyz(edge[1])?);
        if length > NEARLY_FLAT {
            let off = v3::scale(inward, 0.4 * v3::distance(pa, pb) / length);
            if let Ok(p) = Point3::try_from(v3::add(middle(pa, pb), off))
                && let Some(Walk::Inside(at)) = cx.walk(tet, &p, WALK)?
                && attempt_insert(cx, context, p, VertexKind::Interior, Site::Interior(at))?
            {
                return Ok(true);
            }
        }
    }
    // The middles of its faces on the boundary.
    for k in 0..4 {
        if beside[k] != NONE || tags[k] == NONE {
            continue;
        }
        let [a, b, c] = face_toward(corners, k);
        let sum = v3::add(v3::add(cx.xyz(a)?, cx.xyz(b)?), cx.xyz(c)?);
        let kind = VertexKind::Face(tags[k]);
        if let Some(p) = context.place(kind, v3::scale(sum, 1.0 / 3.0))
            && cx.is_live(tet)
            && attempt_insert(cx, context, p, kind, Site::Face(tet, k))?
        {
            return Ok(true);
        }
    }
    // Its own middle.
    if cx.is_live(tet)
        && cx.tet(tet)? == corners
        && let Ok(p) = Point3::try_from(measure::centroid(&cx.coords(corners)?))
        && attempt_insert(cx, context, p, VertexKind::Interior, Site::Interior(tet))?
    {
        return Ok(true);
    }
    // The middles of its edges on the boundary.
    if cx.is_live(tet) && cx.tet(tet)? == corners {
        for (i, j) in EDGES {
            let (a, b) = (corners[i], corners[j]);
            let Some(kind) = boundary_edge(cx, a, b)? else {
                continue;
            };
            let at = middle(cx.xyz(a)?, cx.xyz(b)?);
            if let Some(p) = context.place(kind, at)
                && attempt_insert(cx, context, p, kind, Site::Edge(a, b))?
            {
                return Ok(true);
            }
            if !cx.is_live(tet) {
                break;
            }
        }
    }
    Ok(false)
}

/// What a point on the edge `ab` of the boundary is: on its curve or on its
/// face; none for an edge inside the mesh.
fn boundary_edge(cx: &mut TetComplex, a: u32, b: u32) -> Result<Option<VertexKind>> {
    let Some(ring) = cx.edge_ring(a, b)?.filter(|ring| !ring.closed) else {
        return Ok(None);
    };
    if let Some(curve) = cx.curve(a, b) {
        return Ok(Some(VertexKind::Curve(curve)));
    }
    let Some(&first) = ring.tets.first() else {
        return Ok(None);
    };
    let corners = cx.tet(first)?;
    let (beside, tags) = (cx.adj(first)?, cx.tags(first)?);
    let on = |k: &usize| {
        let face = face_toward(corners, *k);
        beside[*k] == NONE && face.contains(&a) && face.contains(&b)
    };
    let tag = (0..4).find(on).map(|k| tags[k]);
    Ok(tag.filter(|&tag| tag != NONE).map(VertexKind::Face))
}

#[cfg(test)]
mod tests;
