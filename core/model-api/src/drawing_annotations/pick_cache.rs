// SPDX-License-Identifier: MIT
//! What a view's picks are found among, kept between picks (mitcad#4888).
//!
//! An annotation tool asks `drawing_pick` after each rest of the pointer
//! over a view and again on its click. Each query worked out everything a
//! click could pick on the view anew (every edge, round face and silhouette
//! of every body it shows), and where an edge near the click lay on no line
//! the view draws, the whole view projected again with its hidden and
//! tangent lines (mitcad#3499): on a view of 70 bodies, seconds on every
//! pick, and again on every pick where that projection failed.
//!
//! - The candidates and the silhouettes ([`PickCandidates`]) are kept in
//!   the drawing cache by [`pick_key`]: the view's bodies (their shape
//!   versions, placements and occurrences), its spec, scale and place, a detail's
//!   circle, its breaks and the projection it draws. A second pick on an
//!   unchanged view works them out no more.
//! - The hidden and tangent lines near a pick ([`lines_near`]) come from a
//!   projection of only the bodies whose boxes in the view reach the
//!   points asked about: a line near a point is of a body whose box holds
//!   it, and only such a body can hide it, so they are the lines the whole
//!   view's projection has there. Kept apart from the views' projections
//!   by those bodies; one that fails is not asked again. A click asks once
//!   for the bodies near all the edges near it that the view does not
//!   draw, and each of them finds its own lines in that projection: one
//!   projection of a few bodies per click, not one per edge (on a view of
//!   70 bodies, twenty projections of a second each on a click's first
//!   hover).
//! - That projection's lines near an edge's points ([`LinesNear`]) are
//!   found on a grid, not by measuring each line for each edge.
//! - Points that lie on one another ([`PointCells`]) are found by where
//!   they lie, not by measuring every pair: the extreme points of a view's
//!   thousands of silhouettes against its tens of thousands of candidates
//!   took seconds on every pick.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use mitcad_model::Document;
use mitcad_model::drawing::{ViewEdge, ViewEdgeKind, ViewProjection};
use mitcad_model::internal::fingerprint::Fingerprint;
use mitcad_model::kernel::{Kernel, KernelError};
use mitcad_model_drawing::annotate::ViewPick;
use mitcad_model_drawing::{P2, ViewCurve, ViewSpec};

use super::super::drawing_flat::DrawingFlatOps;
use super::super::drawing_silhouettes::SeenOutline;
use super::super::drawings::{Shown, cache_only, tracing, view_key};
use super::super::prelude::*;
use super::line_ends::LinePoints;
use super::{Candidate, ViewAt};

/// A projection of the bodies near points a query asked about, with their
/// indices among the view's bodies; None when it cannot be made.
pub(super) type NearLines = (Vec<usize>, Option<Arc<LinesNear>>);

/// The lines of a projection of the bodies near a pick ([`lines_near`]) by
/// where they lie: each edge near a click asks which of them lie near its
/// points, and measuring every line of a projection of a dozen bodies of
/// threads for each took a second on every pick (mitcad#4888). The lines
/// whose boxes come near a point are those measured, so a point is near
/// the same lines as when each is measured.
pub(super) struct LinesNear {
    projection: Arc<ViewProjection>,
    grid: super::NearLines,
    /// The view's bodies it was projected of (indices among the view's, in
    /// the order projected): a line's `source` indexes this.
    bodies: Vec<usize>,
}

impl LinesNear {
    fn new(projection: Arc<ViewProjection>, bodies: Vec<usize>) -> Self {
        let grid = super::NearLines::every(&projection.edges);
        LinesNear {
            projection,
            grid,
            bodies,
        }
    }

    /// The body of the view (its index among the view's) a line of it is
    /// of, when known (mitcad#5158: hidden and tangent lines per body).
    pub(super) fn body_of(&self, edge: &ViewEdge) -> Option<usize> {
        edge.source.and_then(|k| self.bodies.get(k).copied())
    }

    /// Whether it was projected from a triangulation.
    pub(super) fn polygonal(&self) -> bool {
        self.projection.polygonal
    }

    /// Visits the lines within `near` (view mm) of `p` until one matches.
    pub(super) fn any_within_matching(
        &self,
        p: P2,
        near: f64,
        matches: impl FnMut(&ViewEdge) -> bool,
    ) -> bool {
        self.grid
            .any_within_matching(&self.projection.edges, p, near, matches)
    }

    /// Whether a line lies within `near` (view mm) of `p`.
    pub(super) fn any_within(&self, p: P2, near: f64) -> bool {
        self.grid.any_within(&self.projection.edges, p, near)
    }
}

/// A view's picks worked out once (mitcad#4888): what
/// `candidates_and_outlines` gives, and its bodies' boxes as the view sees
/// them when a pick first needs them.
pub(super) struct PickCandidates {
    pub(super) candidates: Vec<Candidate>,
    pub(super) outlines: Vec<(ViewPick, SeenOutline)>,
    /// The ends and the middles of the lines it draws for circles seen edge
    /// on and round faces seen from the side (mitcad#7745).
    pub(super) lines: LinePoints,
    /// Each body's box in the view (view mm, its lowest and highest
    /// corner), by its index among the bodies the view shows; None where
    /// the kernel gives none, taken to reach everywhere.
    boxes: OnceLock<Vec<Option<(P2, P2)>>>,
    /// The view's visible lines by where they lie ([`super::NearLines`]),
    /// made when a pick first asks (mitcad#5041: every pick made them
    /// again, of a view of tens of thousands of lines).
    visible: OnceLock<Arc<super::NearLines>>,
    /// Its hidden lines by where they lie, the same way (mitcad#5041: each
    /// edge near a click measured every one).
    hidden: OnceLock<Arc<super::NearLines>>,
    /// The parts of the view's automatic centre marks
    /// (`automatic_mark_parts`), worked out when a pick first asks
    /// (mitcad#5041: from every body of the view, two or three times on
    /// each pick near a centre).
    marks: OnceLock<super::MarkParts>,
    /// The extreme points of the outlines along the view's axes, as a pick
    /// without a first pick finds them (mitcad#5041: worked out again on
    /// every pick).
    extremes: OnceLock<Vec<Candidate>>,
}

impl PickCandidates {
    pub(super) fn new(
        candidates: Vec<Candidate>,
        outlines: Vec<(ViewPick, SeenOutline)>,
        lines: LinePoints,
    ) -> Self {
        Self {
            candidates,
            outlines,
            lines,
            boxes: OnceLock::new(),
            visible: OnceLock::new(),
            hidden: OnceLock::new(),
            marks: OnceLock::new(),
            extremes: OnceLock::new(),
        }
    }

    /// The outlines' extreme points along the view's axes, worked out by
    /// `work` when first asked.
    pub(super) fn plain_extremes(&self, work: impl FnOnce() -> Vec<Candidate>) -> &[Candidate] {
        self.extremes.get_or_init(work)
    }

    /// The boxes of the view's bodies, worked out when first asked.
    fn boxes<K: Kernel>(&self, doc: &Document<K>, view: &ViewAt<'_>) -> &[Option<(P2, P2)>] {
        self.boxes
            .get_or_init(|| view.shown.iter().map(|s| body_box(doc, view, s)).collect())
    }

    /// The view's visible lines by where they lie, of `edges` (its
    /// projection's, which its key holds) when first asked.
    pub(super) fn visible_lines(&self, edges: &[ViewEdge]) -> Arc<super::NearLines> {
        Arc::clone(
            self.visible
                .get_or_init(|| Arc::new(super::NearLines::new(edges))),
        )
    }

    /// The view's hidden lines by where they lie, of `edges` (its
    /// projection's) when first asked.
    pub(super) fn hidden_lines(&self, edges: &[ViewEdge]) -> Arc<super::NearLines> {
        Arc::clone(
            self.hidden
                .get_or_init(|| Arc::new(super::NearLines::hidden(edges))),
        )
    }

    /// The parts of the view's automatic centre marks, worked out by
    /// `work` when first asked.
    pub(super) fn mark_parts(&self, work: impl FnOnce() -> super::MarkParts) -> super::MarkParts {
        self.marks.get_or_init(work).clone()
    }
}

/// A view's picks worked out so far when a cancel stopped them
/// (mitcad#5041: the prepare job gives way to a click, and everything it
/// had worked out was lost; the click then worked out the whole view
/// again). The next build of the same view goes on from here.
pub(super) struct PartialPicks {
    /// How many of the view's bodies are done.
    pub(super) bodies: usize,
    pub(super) candidates: Vec<Candidate>,
    /// A section's cut lines' ends, which the build adds last.
    pub(super) ends: Vec<Candidate>,
    pub(super) outlines: Vec<(ViewPick, SeenOutline)>,
    pub(super) lines: LinePoints,
    /// Whether every body's geometry was there so far.
    pub(super) complete: bool,
}

/// The key a cancelled build of the view kept by `key` is kept by.
pub(super) fn partial_key(key: u128) -> u128 {
    let mut fp = Fingerprint::new("drawing-pick-partial-v1");
    fp.u128(key);
    fp.finish()
}

/// The key a view's picks are kept by (mitcad#4888): its bodies' shape
/// versions, placements and occurrences (a Flat Pattern's blank by what it
/// is made of), its spec, scale and place, a detail's circle, its breaks, and the
/// projection it draws (whether a round face's lines are drawn, the lines
/// a pick on a visible line is found on).
pub(super) fn pick_key<K: Kernel>(doc: &Document<K>, view: &ViewAt<'_>) -> u128 {
    let placed = view.placed;
    let keyed: Vec<_> = view
        .shown
        .iter()
        .map(|s| (s.body, doc.shown_version(s), s.transform))
        .collect();
    let mut fp = Fingerprint::new("drawing-pick-candidates-v1");
    fp.u128(view_key("drawing-pick-candidates-v1", &keyed, &placed.spec));
    for s in &view.shown {
        fp.bool(s.flat).u64(s.path.len() as u64);
        for occurrence in &s.path {
            fp.u32(occurrence.0);
        }
    }
    fp.option(placed.spec.scale, |fp, scale| {
        fp.f64(scale);
    });
    // Where it lies on the sheet too, which the view's points are worked
    // out from.
    let map = &placed.map;
    fp.f64(map.scale)
        .f64(map.anchor[0])
        .f64(map.anchor[1])
        .f64(map.place[0])
        .f64(map.place[1]);
    fp.option(view.circle, |fp, (center, radius)| {
        fp.f64(center[0]).f64(center[1]).f64(radius);
    });
    fp.u64(placed.map.breaks.len() as u64);
    for band in &placed.map.breaks {
        fp.u64(band.axis as u64)
            .f64(band.from)
            .f64(band.to)
            .f64(band.gap);
    }
    projection_print(&mut fp, &placed.projection);
    fp.finish()
}

/// Writes a projection's lines and cut faces into a fingerprint.
fn projection_print(fp: &mut Fingerprint, projection: &ViewProjection) {
    let point = |fp: &mut Fingerprint, p: &P2| {
        fp.f64(p[0]).f64(p[1]);
    };
    fp.bool(projection.polygonal)
        .u64(projection.edges.len() as u64);
    for edge in &projection.edges {
        fp.bool(edge.visible)
            .u8(kind_code(edge.kind))
            .u64(edge.source.map_or(u64::MAX, |s| s as u64));
        match &edge.curve {
            ViewCurve::Line(a, b) => {
                fp.u8(0);
                point(fp, a);
                point(fp, b);
            }
            ViewCurve::Arc {
                center,
                radius,
                start,
                end,
            } => {
                fp.u8(1);
                point(fp, center);
                fp.f64(*radius).f64(*start).f64(*end);
            }
            ViewCurve::Polyline(points) => {
                fp.u8(2).u64(points.len() as u64);
                for p in points {
                    point(fp, p);
                }
            }
            ViewCurve::Spline(spline) => {
                fp.u8(3).u32(spline.degree).u64(spline.points.len() as u64);
                for p in &spline.points {
                    point(fp, p);
                }
            }
        }
    }
    fp.u64(projection.cuts.len() as u64);
    for face in &projection.cuts {
        fp.u64(face.len() as u64);
        for lp in face {
            fp.u64(lp.len() as u64);
            for p in lp {
                point(fp, p);
            }
        }
    }
}

fn kind_code(kind: ViewEdgeKind) -> u8 {
    match kind {
        ViewEdgeKind::Sharp => 0,
        ViewEdgeKind::Smooth => 1,
        ViewEdgeKind::Outline => 2,
        ViewEdgeKind::ThreadRoot => 3,
        ViewEdgeKind::Trail => 4,
        ViewEdgeKind::Bend { up: false } => 5,
        ViewEdgeKind::Bend { up: true } => 6,
        ViewEdgeKind::LocalBoundary => 7,
        ViewEdgeKind::TrailArrow => 8,
    }
}

/// A body's box as the view sees it (view mm): the corners of a box that
/// holds it where the view places it, seen along the view. None where the
/// kernel gives no box.
fn body_box<K: Kernel>(doc: &Document<K>, view: &ViewAt<'_>, s: &Shown) -> Option<(P2, P2)> {
    let flat;
    let shape = if s.flat {
        flat = doc.shown_shape(s).ok()?;
        &flat
    } else {
        doc.body_shape(s.body)?
    };
    let kernel = doc.kernel();
    let bounds = match kernel.enclosing_box(shape) {
        Ok(bounds) => bounds,
        Err(_) => kernel.bounding_box(shape).ok()?,
    }?;
    let spec = &view.placed.spec;
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    // On an angled section, the box of what every leg draws of it
    // (mitcad#6999).
    for placing in view.placings(s) {
        for corner in bounds.corners() {
            let p = spec.project(placing.transform.apply_point(corner));
            for k in 0..2 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
    }
    (low[0] <= high[0] && low[1] <= high[1]).then_some((low, high))
}

/// The indices of the view's bodies whose boxes hold the view point `q`
/// (mitcad#6258), by the boxes its picks keep.
pub(super) fn bodies_at<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    picks: &PickCandidates,
    q: P2,
) -> Vec<usize> {
    bodies_reaching(picks.boxes(doc, view), &[q], 0.0)
}

/// The view's lines with its hidden and tangent ones too (mitcad#3499)
/// where they lie within `near` (view mm) of `points` (mitcad#4888): the
/// projection of the bodies whose boxes reach there, made once for those
/// bodies (kept in the drawing cache, and in the view for the rest of the
/// query). None when it cannot be made (a drawing drawn from the cache
/// only, a projection that fails).
pub(super) fn lines_near<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    picks: &PickCandidates,
    points: &[P2],
    near: f64,
) -> Option<Arc<LinesNear>> {
    let spec = &view.placed.spec;
    let every = ViewSpec {
        hidden: true,
        smooth: true,
        ..spec.clone()
    };
    let chosen = bodies_reaching(picks.boxes(doc, view), points, near);
    if chosen.is_empty() {
        // No body reaches there: no line lies there.
        return Some(Arc::new(LinesNear::new(
            Arc::new(ViewProjection::default()),
            Vec::new(),
        )));
    }
    // One made of more bodies serves too (mitcad#4888: the click's of all
    // the edges near it): a body whose box does not reach the points cannot
    // hide or draw a line near them, so near them the lines are the same.
    // The indices are in order. One that could not be made is asked again
    // of fewer bodies.
    if let Some((_, kept)) = view.near_lines.borrow().iter().find(|(bodies, kept)| {
        *bodies == chosen
            || (kept.is_some() && chosen.iter().all(|i| bodies.binary_search(i).is_ok()))
    }) {
        return kept.clone();
    }
    let started = std::time::Instant::now();
    let (made, how) = near_projection(doc, view, &chosen, every);
    if tracing() {
        eprintln!(
            "drawing-trace: pick's hidden and tangent lines: {} of {} bodies, {}, {:.1} ms",
            chosen.len(),
            view.shown.len(),
            match how {
                Came::WholeView => "the whole view",
                Came::Cache => "from the cache",
                Came::FailedBefore => "failed before",
                Came::NotCached => "not in the cache",
                Came::Projected => "projected",
                Came::Failed => "failed",
            },
            started.elapsed().as_secs_f64() * 1e3
        );
    }
    view.near_lines.borrow_mut().push((chosen, made.clone()));
    made
}

/// The indices of the bodies whose boxes (`boxes`, view mm, None for a
/// body without one, taken to reach everywhere) reach within `near` of one
/// of `points` at least, in order: only such a body can draw or hide a line
/// near one of them. Each point is asked about alone (mitcad#5262): the box
/// around all the points a click asks about, a round face's outlines along
/// its whole length among them, took in every body of an exploded view
/// that lay between them, each projected with its hidden lines on the
/// click's first hover.
fn bodies_reaching(boxes: &[Option<(P2, P2)>], points: &[P2], near: f64) -> Vec<usize> {
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for p in points {
        for k in 0..2 {
            low[k] = low[k].min(p[k] - near);
            high[k] = high[k].max(p[k] + near);
        }
    }
    // Whether the box from `l` to `h` overlaps the one from `a` to `b`.
    let overlaps = |l: P2, h: P2, a: P2, b: P2| (0..2).all(|k| l[k] <= b[k] && h[k] >= a[k]);
    boxes
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            b.is_none_or(|(l, h)| {
                // The box around them all first, then each point.
                overlaps(l, h, low, high)
                    && points.iter().any(|p| {
                        overlaps(l, h, [p[0] - near, p[1] - near], [p[0] + near, p[1] + near])
                    })
            })
        })
        .map(|(i, _)| i)
        .collect()
}

/// How the lines near a pick came, for the trace.
#[derive(Debug, Clone, Copy)]
enum Came {
    /// The whole view's projection, every body of it near.
    WholeView,
    Cache,
    /// The kernel failed it before.
    FailedBefore,
    /// Not in the cache, and the drawing is drawn from the cache only.
    NotCached,
    Projected,
    Failed,
}

/// The lines of a projection of the bodies `chosen` (indices among the
/// view's) with every line (`every`) by where they lie, from the drawing
/// cache, else of the kernel's projection; with how it came, for the
/// trace. Kept with their grid (mitcad#5041: a pick asked again made the
/// grid of a projection of a dozen bodies of threads again, a second on a
/// loaded machine).
fn near_projection<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    chosen: &[usize],
    mut every: ViewSpec,
) -> (Option<Arc<LinesNear>>, Came) {
    let whole = chosen.len() == view.shown.len();
    let shown: Vec<Shown> = chosen.iter().map(|&i| view.shown[i].clone()).collect();
    // The bodies a section leaves whole, by their indices among these.
    every.uncut = every
        .uncut
        .iter()
        .filter_map(|i| chosen.iter().position(|j| j == i))
        .collect();
    let keyed: Vec<_> = shown
        .iter()
        .map(|s| (s.body, doc.shown_version(s), s.transform))
        .collect();
    let mut fp = Fingerprint::new("drawing-near-lines-v2");
    fp.u128(view_key("drawing-near-lines-v2", &keyed, &every))
        .option(every.quick_deviation(), |fp, d| {
            fp.f64(d);
        });
    let key = fp.finish();
    let cache = doc.drawing_cache();
    if let Some(kept) = cache
        .near_lines(key)
        .and_then(|kept| kept.downcast::<LinesNear>().ok())
    {
        return (Some(kept), Came::Cache);
    }
    let keep = |projection: Arc<ViewProjection>| {
        // Its lines' bodies by their indices among the view's (mitcad#5158).
        let lines = Arc::new(LinesNear::new(projection, chosen.to_vec()));
        cache.keep_near_lines(
            key,
            Arc::clone(&lines) as Arc<mitcad_model_drawing::PickData>,
        );
        lines
    };
    if whole {
        // All of them: the whole view's, kept with the views' projections.
        let made = doc.projected(&view.shown, &every).ok().map(keep);
        return (made, Came::WholeView);
    }
    if cache.failed_projection(key).is_some() {
        return (None, Came::FailedBefore);
    }
    if cache_only() {
        return (None, Came::NotCached);
    }
    match doc.project_now(&shown, &every) {
        Ok(projection) => (Some(keep(Arc::new(projection))), Came::Projected),
        Err(why) => {
            // A cancelled one is asked again, and one that ran out of
            // memory.
            if !doc.monitor().is_some_and(|m| m.is_cancelled())
                && !KernelError::is_out_of_memory(&why)
            {
                cache.keep_failed_projection(key, why);
            }
            (None, Came::Failed)
        }
    }
}

/// The size of a [`PointCells`] cell, view mm: larger than the distance
/// within which its callers take two points as one (at most a micrometre),
/// so that such points lie in the same cell or in neighbouring ones.
const POINT_CELL: f64 = 1e-3;

/// Indices of points by the square cell of the view they lie in
/// (mitcad#4888): the points near a point are among those of its cell and
/// the eight around it, which the caller measures exactly.
#[derive(Default)]
pub(super) struct PointCells {
    cells: HashMap<(i64, i64), Vec<usize>>,
}

impl PointCells {
    fn cell(p: P2) -> (i64, i64) {
        // A cast saturates; a point that is not finite is never near.
        (
            (p[0] / POINT_CELL).floor() as i64,
            (p[1] / POINT_CELL).floor() as i64,
        )
    }

    /// Keeps index `i` at `p`.
    pub(super) fn add(&mut self, i: usize, p: P2) {
        self.cells.entry(Self::cell(p)).or_default().push(i);
    }

    /// The indices kept within a cell of `p` (each once per time kept),
    /// among them every one within [`POINT_CELL`] of it.
    pub(super) fn near(&self, p: P2) -> impl Iterator<Item = usize> + '_ {
        let (x, y) = Self::cell(p);
        (-1i64..=1)
            .flat_map(move |dx| {
                (-1i64..=1).map(move |dy| (x.saturating_add(dx), y.saturating_add(dy)))
            })
            .filter_map(|key| self.cells.get(&key))
            .flatten()
            .copied()
    }
}

#[cfg(test)]
mod bodies_reaching_tests {
    use super::bodies_reaching;

    /// The bodies whose lines a click's hidden and tangent lines come from
    /// (mitcad#5262): those whose boxes reach one of the points asked
    /// about, not every one inside the box around them all.
    #[test]
    fn only_the_bodies_near_a_point_asked_about_are_chosen() {
        let boxes = vec![
            // Around the first point.
            Some(([-1.0, -1.0], [1.0, 1.0])),
            // Between the two points, inside the box around both, near
            // neither: an exploded view's part between a round face's
            // outlines' ends.
            Some(([40.0, 40.0], [60.0, 60.0])),
            // Its edge within reach of the second point.
            Some(([100.2, 90.0], [120.0, 99.8])),
            // No box: taken to reach everywhere.
            None,
            // Beyond the reach of either.
            Some(([100.6, 90.0], [120.0, 99.8])),
        ];
        let points = [[0.0, 0.0], [100.0, 100.0]];
        assert_eq!(bodies_reaching(&boxes, &points, 0.5), vec![0, 2, 3]);
        // A point there too: the body between them chosen.
        let points = [[0.0, 0.0], [50.0, 50.0], [100.0, 100.0]];
        assert_eq!(bodies_reaching(&boxes, &points, 0.5), vec![0, 1, 2, 3]);
        // Nothing asked about: only the body without a box.
        assert_eq!(bodies_reaching(&boxes, &[], 0.5), vec![3]);
    }
}
