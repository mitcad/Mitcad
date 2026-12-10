// SPDX-License-Identifier: MIT
//! A sketch Rectangular Pattern's Distance Type (mitcad#3957): per
//! direction, its value is the Spacing from one instance to the next, the
//! Extent from the first instance position to the last (Quantity minus one
//! steps), or the extent to Fit to Extent: as many complete instances of
//! the originals as the extent holds, each the originals' width along the
//! direction plus the Minimum Gap from the next, the originals included in
//! the computed quantity.
//!
//! The width is measured in the pattern's placement basis: along the first
//! direction the originals' range of the coordinate a move along it
//! changes and a move along the second direction does not, and the other
//! way round, so a grid at any angle (mitcad#1969) packs its parallelogram
//! cells. Curves are measured exactly (lines, circles, arcs, ellipses and
//! their arcs at their extremes), splines by dense samples, fit point
//! splines by their fit points. The quantity of a Fit to Extent direction
//! is computed when the patterns are synced ([`SketchEdit::sync_patterns`])
//! and stored with the pattern; the solve places the copies with the width
//! measured where the originals are, so an edit whose solve changes their
//! width syncs and solves once more ([`SketchEdit::refit_solved`]), and an
//! evaluation with new parameter values does the same on a copy of the
//! definition ([`refit_for_evaluation`]).

use serde::{Deserialize, Serialize};

use super::def::SketchDef;
use super::edit::SketchEdit;
use super::geometry::{Curve2, P2, angle_after, dot, perp, scale};
use super::pattern::{PatternKind, SketchPattern};
use super::solve::Solved;
use super::{EntityIndex, EntityKind, Ref};
use crate::ids::FeatureUid;
use crate::parameters::{ParamId, Parameters};

/// How a rectangular pattern's direction reads its value (mitcad#3957).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternDistance {
    /// From one instance position to the next (the default, and every
    /// pattern made before mitcad#3957).
    #[default]
    Spacing,
    /// From the first instance position to the last: Quantity minus one
    /// steps; a symmetric direction's two outer positions.
    Extent,
    /// Fit to Extent: the quantity is as many complete instances as the
    /// extent holds, from the near edge of the first to the far edge of
    /// the last, each the originals' width plus the Minimum Gap apart.
    Fit,
}

/// Both directions by spacing: `distance_type` is not written.
pub(crate) fn all_spacing(d: &[PatternDistance; 2]) -> bool {
    d.iter().all(|k| *k == PatternDistance::Spacing)
}

/// The most instances a pattern makes (as [`SketchPattern::check`] has
/// it).
const MOST: u32 = 1000;

/// How much (millimetres) an extent may fall short of the instances it
/// fits: rounded stored values still fit exactly.
const FIT_TOLERANCE: f64 = 1e-9;

/// The range of `dot(p, w)` over the curve's points: `w` need not be a
/// unit vector (a placement basis's dual vector, see the module
/// documentation). Exact for lines, circles, arcs, ellipses and elliptical
/// arcs; a spline by dense samples.
pub fn curve_range(curve: &Curve2, w: P2) -> (f64, f64) {
    let (t0, t1) = curve.domain();
    let mut params = vec![t0, t1];
    // Where the curve's tangent is at right angles to `w`.
    let extremes: Vec<f64> = match curve {
        Curve2::Line { .. } => Vec::new(),
        Curve2::Circle { .. } | Curve2::Arc { .. } => {
            let t = w[1].atan2(w[0]);
            vec![t, t + std::f64::consts::PI]
        }
        Curve2::Ellipse {
            major,
            minor,
            rotation,
            ..
        }
        | Curve2::EllipticalArc {
            major,
            minor,
            rotation,
            ..
        } => {
            let (rs, rc) = rotation.sin_cos();
            let along = dot(w, [rc, rs]);
            let across = dot(w, [-rs, rc]);
            let t = (minor * across).atan2(major * along);
            vec![t, t + std::f64::consts::PI]
        }
        Curve2::Nurbs(_) => {
            params = curve.sample_params(t0, t1);
            Vec::new()
        }
    };
    for t in extremes {
        if curve.is_periodic() {
            params.push(t);
        } else {
            let s = angle_after(t0 - 1e-12, t);
            if s <= t1 {
                params.push(s);
            }
        }
    }
    params
        .into_iter()
        .map(|t| dot(curve.point(t), w))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        })
}

/// The range of `dot(p, w)` over the originals `entities`, with their
/// points where `index` has them; None when none of them is found.
pub fn range_along(entities: &[Ref], index: &EntityIndex<'_>, w: P2) -> Option<(f64, f64)> {
    let at = |u: crate::ids::EntityUid| index.point(u);
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut take = |(a, b): (f64, f64)| {
        lo = lo.min(a);
        hi = hi.max(b);
    };
    for r in entities {
        let Some(e) = index.get(r.uid()) else {
            continue;
        };
        match &e.kind {
            EntityKind::Point { at: p } => {
                let v = dot(*p, w);
                take((v, v));
            }
            kind => match crate::again::placed(kind, &at) {
                Some(curve) => take(curve_range(&curve, w)),
                // A fit point spline (or a curve missing a point): its
                // points.
                None => {
                    for p in kind.points().into_iter().filter_map(|u| index.point(u)) {
                        let v = dot(p, w);
                        take((v, v));
                    }
                }
            },
        }
    }
    (lo <= hi).then_some((lo, hi))
}

/// How many instances of a set `width` wide, `gap` apart, an extent of
/// `span` holds, the originals included; odd for a symmetric direction
/// (the originals in the middle). A refusal that says why when not even
/// the originals fit, when the pitch is not positive, or when the count
/// passes the limit.
pub fn fit_count(span: f64, width: f64, gap: f64, symmetric: bool) -> Result<u32, String> {
    let pitch = width + gap;
    if !(pitch.is_finite() && pitch > FIT_TOLERANCE) {
        return Err(crate::said(
            "the objects have no width along the pattern direction: enter a Minimum Gap greater \
             than zero",
            format!("Fit to Extent: width {width} mm and gap {gap} mm give no pitch"),
        ));
    }
    if !(span.is_finite() && span + FIT_TOLERANCE >= width) {
        return Err(crate::said(
            "the selected objects do not fit in the extent: enter an extent at least as long as \
             they are wide",
            format!("Fit to Extent: the objects measure {width} mm, the extent {span} mm"),
        ));
    }
    let more = ((span - width + FIT_TOLERANCE) / pitch).floor();
    if more >= MOST as f64 {
        return Err(crate::said(
            "Fit to Extent would make more than 1000 instances: enter a larger Minimum Gap or a \
             shorter extent",
            format!("Fit to Extent: {more} copies after the objects"),
        ));
    }
    let mut count = more as u32 + 1;
    if symmetric && count.is_multiple_of(2) {
        count -= 1;
    }
    Ok(count)
}

impl<P> SketchPattern<P> {
    /// A rectangular pattern's Distance Types (mitcad#3957); a circular
    /// pattern's angle is no distance (both Spacing).
    pub fn distance_types(&self) -> [PatternDistance; 2] {
        match &self.kind {
            PatternKind::Rectangular { distance_type, .. } => *distance_type,
            PatternKind::Circular { .. } => [PatternDistance::Spacing; 2],
        }
    }

    /// Whether a direction fits its quantity to its extent.
    pub fn fits(&self) -> bool {
        self.distance_types().contains(&PatternDistance::Fit)
    }

    /// The slot of the first Minimum Gap: after the spacings and the size
    /// increment's step.
    pub(crate) fn gap_slot(&self) -> usize {
        match &self.kind {
            PatternKind::Rectangular { size_increment, .. } => {
                2 + usize::from(size_increment.is_some())
            }
            PatternKind::Circular { .. } => usize::MAX,
        }
    }

    /// The originals' widths in the placement basis (see the module
    /// documentation): along the first direction and along the second.
    /// None for a circular pattern.
    pub fn basis_widths(&self, index: &EntityIndex<'_>) -> Option<[f64; 2]> {
        let PatternKind::Rectangular {
            direction,
            direction2,
            ..
        } = &self.kind
        else {
            return None;
        };
        let d1 = *direction;
        let d2 = direction2.unwrap_or_else(|| perp(d1));
        // The dual vectors: w1 · d1 = 1, w1 · d2 = 0, and w2 likewise.
        let n2 = perp(d2);
        let n1 = perp(d1);
        let w1 = scale(n2, 1.0 / dot(d1, n2));
        let w2 = scale(n1, 1.0 / dot(d2, n1));
        let width = |w| range_along(&self.entities, index, w).map_or(0.0, |(lo, hi)| hi - lo);
        Some([width(w1), width(w2)])
    }

    /// The values the copies are placed with (slot order): a rectangular
    /// pattern's first two are the steps from one instance to the next
    /// each direction's Distance Type gives (mitcad#3957), the others as
    /// they are. `values` are the slots' values, `index` has the
    /// originals' points where they are.
    pub fn placement_values(&self, values: &[f64], index: &EntityIndex<'_>) -> Vec<f64> {
        let mut out = values.to_vec();
        let PatternKind::Rectangular {
            count,
            distance_type,
            ..
        } = &self.kind
        else {
            return out;
        };
        if all_spacing(distance_type) || out.len() < 2 {
            return out;
        }
        let widths = self.basis_widths(index).unwrap_or([0.0; 2]);
        let gap = self.gap_slot();
        for k in 0..2 {
            let v = values[k];
            out[k] = match distance_type[k] {
                PatternDistance::Spacing => v,
                PatternDistance::Extent if count[k] > 1 => v / (count[k] - 1) as f64,
                PatternDistance::Extent => 0.0,
                PatternDistance::Fit => {
                    let g = values.get(gap + k).copied().unwrap_or(0.0);
                    v.signum() * (widths[k] + g)
                }
            };
        }
        out
    }
}

/// The widths of the originals of every pattern that fits to its extent,
/// in pattern order, where the definition has its points now; empty
/// without such a pattern.
pub fn fit_widths(def: &SketchDef) -> Vec<[f64; 2]> {
    if !def.patterns.iter().any(SketchPattern::fits) {
        return Vec::new();
    }
    let index = EntityIndex::new(&def.entities);
    def.patterns
        .iter()
        .filter(|p| p.fits())
        .map(|p| p.basis_widths(&index).unwrap_or([0.0; 2]))
        .collect()
}

/// Whether two lists of [`fit_widths`] agree within the import's
/// geometric noise (a micrometre's thousandth).
fn same_widths(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| (0..2).all(|k| (x[k] - y[k]).abs() <= 1e-9))
}

/// The counts of every pattern, in order.
fn counts(def: &SketchDef) -> Vec<Option<[u32; 2]>> {
    def.patterns
        .iter()
        .map(|p| match &p.kind {
            PatternKind::Rectangular { count, .. } => Some(*count),
            PatternKind::Circular { .. } => None,
        })
        .collect()
}

/// How often an edit or evaluation syncs and solves again for Fit to
/// Extent widths that the solve changed.
const REFITS: usize = 3;

impl SketchEdit<'_> {
    /// Sets the quantity of each Fit to Extent direction of `pattern` from
    /// its extent and Minimum Gap and the originals' width where they are
    /// now, and checks the instances in all (mitcad#3957). Nothing for a
    /// pattern without one.
    pub(crate) fn fit_pattern_counts(
        &self,
        pattern: &mut SketchPattern<ParamId>,
    ) -> Result<(), String> {
        if !pattern.fits() {
            return Ok(());
        }
        let values = self.pattern_values(pattern)?;
        let index = EntityIndex::new(&self.def.entities);
        let widths = pattern.basis_widths(&index).unwrap_or([0.0; 2]);
        let gap = pattern.gap_slot();
        let PatternKind::Rectangular {
            count,
            symmetric,
            distance_type,
            guide,
            size_increment,
            ..
        } = &mut pattern.kind
        else {
            return Ok(());
        };
        if guide.is_some() || size_increment.is_some() {
            return Err(fit_refusal());
        }
        for k in 0..2 {
            if distance_type[k] == PatternDistance::Fit {
                let span = values.get(k).copied().unwrap_or(0.0).abs();
                let g = values.get(gap + k).copied().unwrap_or(0.0);
                count[k] = fit_count(span, widths[k], g, symmetric[k])?;
            }
        }
        let total = count[0] as u64 * count[1] as u64;
        if total < 2 {
            return Err(crate::said(
                "the extent holds only the selected objects: there is no room for a copy",
                format!("pattern {}: Fit to Extent makes {count:?}", pattern.id),
            ));
        }
        if total > MOST as u64 {
            return Err(crate::said(
                "the pattern would make more than 1000 instances",
                format!("pattern {}: Fit to Extent makes {count:?}", pattern.id),
            ));
        }
        Ok(())
    }

    /// After an edit's solve stored `solved`: while a Fit to Extent
    /// pattern's originals measure otherwise than where the solve started
    /// (`started`, [`fit_widths`] before it), the patterns are synced with
    /// the solved widths and solved again (mitcad#3957).
    pub(crate) fn refit_solved(
        &mut self,
        mut started: Vec<[f64; 2]>,
        mut solved: Solved,
    ) -> Result<Solved, String> {
        for _ in 0..REFITS {
            let now = fit_widths(&self.def);
            if same_widths(&now, &started) && !self.counts_stale() {
                break;
            }
            self.sync_patterns()?;
            started = fit_widths(&self.def);
            solved = self.settle_offsets()?;
            solved.store(&mut self.def.entities);
        }
        Ok(solved)
    }

    /// Whether a Fit to Extent pattern's stored quantity differs from the
    /// one its extent, gap and the originals where they are now give: a
    /// definition changed without a sync (its originals resized before
    /// the edit began) still has the old one. A quantity that cannot be
    /// computed counts as stale, so that the sync gives the reason.
    fn counts_stale(&self) -> bool {
        self.def.patterns.iter().filter(|p| p.fits()).any(|p| {
            let mut fitted = p.clone();
            self.fit_pattern_counts(&mut fitted).is_err() || fitted.kind != p.kind
        })
    }
}

/// Why Fit to Extent is refused with a guide curve or a size increment.
pub(crate) fn fit_refusal() -> String {
    crate::said(
        "Fit to Extent does not work with a Guide Curve or a Size Increment, which change the \
         size of each copy: use Spacing or Extent",
        "Fit to Extent with a guide or a size increment",
    )
}

/// A sketch's definition for one evaluation (mitcad#3957) when a Fit to
/// Extent pattern's quantity or the originals' width changed with the
/// parameters since its last edit: `def` solved (`solved`, with `value`'s
/// values), its patterns synced where the solve put the originals, and
/// solved again, as often as that changes them. None when nothing changed
/// (or the sketch has no such pattern). `params` are the design's,
/// `owner` the sketch. A quantity the values make impossible is refused
/// with the reason.
pub fn refit_for_evaluation(
    def: &SketchDef,
    solved: &Solved,
    params: &Parameters,
    owner: FeatureUid,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
    name: &dyn Fn(ParamId) -> String,
) -> Result<Option<(SketchDef, Solved)>, String> {
    let mut started = fit_widths(def);
    if started.is_empty() {
        return Ok(None);
    }
    let mut current = def.clone();
    let mut solved = solved.clone();
    let mut changed = false;
    for _ in 0..REFITS {
        let mut placed = current.clone();
        solved.store(&mut placed.entities);
        let mut copy = params.clone();
        let mut edit = SketchEdit::new(placed, &mut copy, owner, "");
        edit.sync_patterns()?;
        let synced = edit.def;
        let now = fit_widths(&synced);
        if same_widths(&now, &started) && counts(&synced) == counts(&current) {
            break;
        }
        solved = synced.solve_with(value, name).map_err(|e| e.message)?;
        started = now;
        current = synced;
        changed = true;
    }
    Ok(changed.then_some((current, solved)))
}
