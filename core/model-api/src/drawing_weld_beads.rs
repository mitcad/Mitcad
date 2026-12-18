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

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::assembly::inverse;
use mitcad_model::datum::Vec3;
use mitcad_model::drawing::{ViewCurve, ViewEdge, ViewEdgeKind};
use mitcad_model::features::{FeatureDef, WeldBead};
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model_drawing::{ViewProjection, ViewSpec};
use mitcad_vec3::{add, distance, dot, scale, sub};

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
/// the drawing's coordinates.
pub(super) fn placed_beads<K: Kernel>(doc: &Document<K>, shown: &[Shown]) -> Vec<Vec<Vec3>> {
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
        let below: Option<&[OccurrenceUid]> = def.links.get(&def.body).map(|link| {
            let (source, target) = (&link.source.0, &link.target.0);
            source
                .strip_prefix(target.as_slice())
                .unwrap_or(source.as_slice())
        });
        for s in shown.iter().filter(|s| !s.flat && s.body == def.body) {
            if below.is_some_and(|below| !s.path.ends_with(below)) {
                continue;
            }
            for line in &runs.bead {
                out.push(line.iter().map(|p| s.transform.apply_point(*p)).collect());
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
}

/// What becomes of a piece of a bead's outline in the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    Visible,
    Hidden,
    /// Cut away by the section.
    Gone,
}

/// The view's projection with the beads' outlines (`beads`, the drawing's
/// coordinates) drawn: before a detail's circle or a break cuts the lines.
pub(super) fn with_beads<K: Kernel>(
    doc: &Document<K>,
    projection: &ViewProjection,
    spec: &ViewSpec,
    shown: &[Shown],
    beads: &[Vec<Vec3>],
) -> ViewProjection {
    let kernel = doc.kernel();
    let blockers: Vec<Blocker<'_, K::Shape>> = shown
        .iter()
        .filter(|s| !s.flat)
        .filter_map(|s| {
            let shape = doc.body_shape(s.body)?;
            let found = kernel.bounding_box(shape).ok().flatten()?;
            Some(Blocker {
                shape,
                into: inverse(&s.transform),
                low: found.min,
                high: found.max,
            })
        })
        .collect();
    let seen = |p: Vec3| -> Seen {
        let mut reach = f64::INFINITY;
        if let Some(cut) = &spec.section {
            let ahead = dot(sub(p, cut.origin), cut.normal);
            let within = cut.bound.is_none_or(|b| {
                let along = dot(sub(p, cut.origin), b.along);
                (b.from..=b.to).contains(&along)
            });
            if within {
                if ahead > OFF {
                    return Seen::Gone;
                }
                // Towards the eye only as far as the cut: what lies
                // beyond it is gone.
                reach = -ahead;
            }
        }
        let hidden = blockers.iter().any(|b| {
            let from = b.into.apply_point(add(p, scale(spec.toward_eye, OFF)));
            let way = b.into.apply_vector(spec.toward_eye);
            // Beyond the body's box.
            let centre = scale(add(b.low, b.high), 0.5);
            let far = distance(from, centre) + distance(b.low, b.high) / 2.0 + 1.0;
            let length = far.min(reach - OFF);
            if length <= 0.0 {
                return false;
            }
            let to = add(from, scale(way, length));
            if !meets_box(from, to, b.low, b.high) {
                return false;
            }
            kernel
                .segment_crossings(b.shape, from, to)
                .is_ok_and(|crossings| !crossings.is_empty())
        });
        if hidden { Seen::Hidden } else { Seen::Visible }
    };
    let step = spec
        .scale
        .filter(|s| s.is_finite() && *s > 0.0)
        .map(|s| SHEET_STEP / s);
    let mut out = projection.clone();
    let mut push = |a: Vec3, b: Vec3, state: Seen| {
        let visible = match state {
            Seen::Visible => true,
            Seen::Hidden if spec.hidden => false,
            _ => return,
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
    for line in beads {
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let length = distance(a, b);
            if length < 1e-9 {
                continue;
            }
            let pieces = match step {
                Some(step) => ((length / step).ceil() as usize).clamp(1, MOST_PIECES),
                None => 16,
            };
            let at = |t: f64| add(a, scale(sub(b, a), t));
            // Runs of pieces seen alike, each drawn as one line.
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
    }
    out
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
