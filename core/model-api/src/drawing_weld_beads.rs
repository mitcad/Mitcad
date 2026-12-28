// SPDX-License-Identifier: MIT
//! Cosmetic weld beads on drawing views (mitcad#2745; reference/solid-features.md "weld"):
//! a Weld whose bead is cosmetic has no body for the kernel to project, so
//! a view draws its bead's outline as the model's weld keeps it
//! ([`mitcad_model::features::WeldRuns::bead`]: each corner of a weld's
//! section along it, the section at its ends, the corners' wraps, the
//! spots' circles), as a solid bead's edges are drawn: visible lines with
//! the visible pen, hidden ones dashed where the view shows hidden lines
//! and left out where it does not, and what a section view cuts away left
//! out.
//!
//! A bead is drawn wherever the view shows the weld's first part: placed as
//! that part is (its outline is kept in the part's own coordinates). A
//! weld whose first part is of another component (read through a link) is
//! drawn on that part where the view shows it through the occurrences the
//! link names below the weld's component.
//!
//! Visibility is the kernel's: each piece of a line (at most
//! [`SHEET_STEP`] on the sheet) is hidden when the segment from its middle
//! towards the eye crosses a shown body's faces (a face it only touches is
//! not crossed, so a toe lying on a part's face facing the eye is
//! visible). Bodies whose box the segment misses are not asked.
//!
//! A section view cuts the lines to what it shows of the bead's body
//! ([`Places`]), on a line of any number of legs: each leg, a straight
//! section's its plane, draws the pieces of the lines it shows, cut exactly
//! where it cuts them (mitcad#7142), an angled one's turned about its bends
//! (mitcad#6999), and a bead on a body the section leaves whole is drawn
//! whole with it, in front of the planes too (mitcad#7008). What hides them
//! is looked for where the view draws it, a body left whole on both sides of
//! the planes; one the section takes all away has no bead and hides none.

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::assembly::inverse;
use mitcad_model::datum::Vec3;
use mitcad_model::drawing::{ViewCurve, ViewEdge, ViewEdgeKind};
use mitcad_model::features::{FeatureDef, WeldBead};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model_drawing::{LegPart, ViewProjection, ViewSpec, segment_pieces};
use mitcad_vec3::{add, distance, scale, sub};

use super::drawing_annotations::leaves_some;
use super::drawings::Shown;

/// The longest piece (mm on the sheet) whose visibility is judged by its
/// middle.
pub(super) const SHEET_STEP: f64 = 1.0;
/// The most pieces one segment of a bead's outline is cut into.
const MOST_PIECES: usize = 256;
/// How far (mm) the segment towards the eye starts off the line: off the
/// face a toe lies on.
const OFF: f64 = 1e-3;

/// The outlines of the cosmetic beads of the welds built whose first part
/// the view shows (`shown`, without Flat Patterns' blanks), polylines in
/// the drawing's coordinates, each with that part's index among `shown`.
pub(super) fn placed_beads<K: Kernel>(
    doc: &Document<K>,
    shown: &[Shown],
) -> Vec<(usize, Vec<Vec3>)> {
    let mut out = Vec::new();
    for entry in doc.features() {
        let FeatureDef::Weld(def) = &entry.def else {
            continue;
        };
        if def.bead != WeldBead::Cosmetic
            || !matches!(doc.status(entry.uid), Some(FeatureStatus::Ok))
        {
            continue;
        }
        let Some(runs) = doc.feature_inputs(entry.uid).and_then(|i| i.weld.as_ref()) else {
            continue;
        };
        if runs.bead.is_empty() {
            continue;
        }
        // A part of another component: where it is seen below the weld's
        // component.
        let below = def.first_below();
        for (index, s) in shown.iter().enumerate() {
            if s.flat || s.body != def.body {
                continue;
            }
            if below.is_some_and(|below| !s.path.ends_with(below)) {
                continue;
            }
            for line in &runs.bead {
                let placed = line.iter().map(|p| s.transform.apply_point(*p));
                out.push((index, placed.collect()));
            }
        }
    }
    out
}

/// A shown body that may hide a bead: its shape, the map into its
/// coordinates and its box there.
struct Blocker<'a, S> {
    shape: &'a S,
    into: Transform,
    low: Vec3,
    high: Vec3,
    /// Whether the section leaves it whole.
    whole: bool,
}

/// A place a view draws bodies in: a leg of an angled section
/// (mitcad#6999), the one place of any other view.
struct Place {
    /// From where the model lies to where the view draws it, and back.
    turn: Transform,
    back: Transform,
    /// What the view shows there, where the model lies.
    parts: Vec<LegPart>,
}

impl Place {
    fn new(turn: Transform, parts: Vec<LegPart>) -> Self {
        Self {
            back: inverse(&turn),
            turn,
            parts,
        }
    }
}

/// The places of a view: its section's legs', and that of the bodies the
/// section leaves whole; a view without a section shows all of both.
struct Places {
    cut: Vec<Place>,
    whole: [Place; 1],
}

impl Places {
    fn of(spec: &ViewSpec) -> Self {
        Self {
            cut: (0..spec.turned_legs())
                .map(|leg| Place::new(spec.leg_turn(leg), spec.leg_parts(leg, true)))
                .collect(),
            whole: [Place::new(Transform::IDENTITY, spec.whole_parts())],
        }
    }

    /// Those of a body.
    fn of_body(&self, whole: bool) -> &[Place] {
        if whole { &self.whole } else { &self.cut }
    }

    /// Whether a body hides the point drawn at `drawn`: the segment from
    /// there towards the eye crosses its faces in what a place shows of it.
    fn hidden<K: Kernel>(
        &self,
        kernel: &K,
        body: &Blocker<'_, K::Shape>,
        eye: Vec3,
        drawn: Vec3,
    ) -> bool {
        self.of_body(body.whole).iter().any(|place| {
            let from = place.back.apply_point(add(drawn, scale(eye, OFF)));
            let way = place.back.apply_vector(eye);
            // Beyond the body's box.
            let centre = scale(add(body.low, body.high), 0.5);
            let far = distance(body.into.apply_point(from), centre)
                + distance(body.low, body.high) / 2.0
                + 1.0;
            let to = add(from, scale(way, far));
            segment_pieces(&place.parts, from, to)
                .into_iter()
                .any(|(start, end)| {
                    // As far as the piece's end: a face on the cut hides
                    // nothing.
                    let (start, end) = (start * far, end * far - OFF);
                    if end <= start {
                        return false;
                    }
                    let a = body.into.apply_point(add(from, scale(way, start)));
                    let b = body.into.apply_point(add(from, scale(way, end)));
                    meets_box(a, b, body.low, body.high)
                        && kernel
                            .segment_crossings(body.shape, a, b)
                            .is_ok_and(|crossings| !crossings.is_empty())
                })
        })
    }
}

/// What becomes of a piece of a bead's outline in the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    Visible,
    Hidden,
}

/// The view's projection with the beads' outlines (`beads`, the drawing's
/// coordinates, [`placed_beads`]) drawn: before a detail's circle or a break
/// cuts the lines. `whole` tells which of `shown` the section leaves whole.
pub(super) fn with_beads<K: Kernel>(
    doc: &Document<K>,
    projection: &ViewProjection,
    spec: &ViewSpec,
    shown: &[Shown],
    whole: &[bool],
    beads: &[(usize, Vec<Vec3>)],
) -> ViewProjection {
    let kernel = doc.kernel();
    let left_whole = |index: usize| whole.get(index).copied().unwrap_or_default();
    // Those left whole that lie wholly where the section takes the model
    // away: not drawn (mitcad#7008).
    let left = spec.left_parts();
    let gone: Vec<bool> = shown
        .iter()
        .enumerate()
        .map(|(index, s)| left_whole(index) && !leaves_some(doc, &left, s))
        .collect();
    let blockers: Vec<Blocker<'_, K::Shape>> = shown
        .iter()
        .enumerate()
        .filter(|(index, s)| !s.flat && !gone[*index])
        .filter_map(|(index, s)| {
            let shape = doc.body_shape(s.body)?;
            let found = kernel.bounding_box(shape).ok().flatten()?;
            Some(Blocker {
                shape,
                into: inverse(&s.transform),
                low: found.min,
                high: found.max,
                whole: left_whole(index),
            })
        })
        .collect();
    let step = spec
        .scale
        .filter(|s| s.is_finite() && *s > 0.0)
        .map(|s| SHEET_STEP / s);
    let mut out = projection.clone();
    let mut push = |a: Vec3, b: Vec3, state: Seen| {
        let visible = match state {
            Seen::Visible => true,
            Seen::Hidden if spec.hidden => false,
            Seen::Hidden => return,
        };
        let (pa, pb) = (spec.project(a), spec.project(b));
        if (pa[0] - pb[0]).hypot(pa[1] - pb[1]) < 1e-9 {
            return;
        }
        out.edges.push(ViewEdge {
            visible,
            kind: ViewEdgeKind::Sharp,
            curve: ViewCurve::Line(pa, pb),
            source: None,
        });
    };
    let places = Places::of(spec);
    let state = |p: Vec3| {
        let hides = |b: &Blocker<'_, K::Shape>| places.hidden(kernel, b, spec.toward_eye, p);
        if blockers.iter().any(hides) {
            Seen::Hidden
        } else {
            Seen::Visible
        }
    };
    for (index, line) in beads {
        if gone.get(*index).copied().unwrap_or_default() {
            continue;
        }
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            for place in places.of_body(left_whole(*index)) {
                for (from, to) in segment_pieces(&place.parts, a, b) {
                    let drawn = |t: f64| place.turn.apply_point(add(a, scale(sub(b, a), t)));
                    push_runs(drawn(from), drawn(to), step, state, &mut push);
                }
            }
        }
    }
    out
}

/// The segment from `a` to `b` in runs of pieces (of at most `step`) that
/// `seen` tells alike, each pushed as one line.
fn push_runs(
    a: Vec3,
    b: Vec3,
    step: Option<f64>,
    seen: impl Fn(Vec3) -> Seen,
    push: &mut impl FnMut(Vec3, Vec3, Seen),
) {
    let length = distance(a, b);
    if length < 1e-9 {
        return;
    }
    let pieces = match step {
        Some(step) => ((length / step).ceil() as usize).clamp(1, MOST_PIECES),
        None => 16,
    };
    let at = |t: f64| add(a, scale(sub(b, a), t));
    let mut run_start = 0.0;
    let mut run_state = seen(at(0.5 / pieces as f64));
    for i in 1..pieces {
        let state = seen(at((i as f64 + 0.5) / pieces as f64));
        if state != run_state {
            let t = i as f64 / pieces as f64;
            push(at(run_start), at(t), run_state);
            run_start = t;
            run_state = state;
        }
    }
    push(at(run_start), b, run_state);
}

/// Whether the segment from `from` to `to` meets the box from `low` to
/// `high` (within a micrometre).
fn meets_box(from: Vec3, to: Vec3, low: Vec3, high: Vec3) -> bool {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for i in 0..3 {
        let d = to[i] - from[i];
        let (lo, hi) = (low[i] - 1e-3, high[i] + 1e-3);
        if d.abs() < 1e-12 {
            if from[i] < lo || from[i] > hi {
                return false;
            }
            continue;
        }
        let (a, b) = ((lo - from[i]) / d, (hi - from[i]) / d);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segment_meets_a_box_it_passes_through_or_starts_in() {
        let (low, high) = ([0.0; 3], [10.0; 3]);
        assert!(meets_box([-5.0, 5.0, 5.0], [15.0, 5.0, 5.0], low, high));
        assert!(meets_box([5.0, 5.0, 5.0], [5.0, 5.0, 50.0], low, high));
        assert!(!meets_box([-5.0, 5.0, 5.0], [-1.0, 5.0, 5.0], low, high));
        assert!(!meets_box([-5.0, 20.0, 5.0], [15.0, 20.0, 5.0], low, high));
    }
}
