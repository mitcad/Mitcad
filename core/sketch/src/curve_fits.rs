// SPDX-License-Identifier: MIT
//! Linked Convert to Curve (mitcad#4153, GitHub mitcad/Mitcad#1372): the
//! splines of a conversion made with Keep Originals and Linked follow their
//! original pieces.
//!
//! - **The record** (`curve_fits` of the sketch, [`SketchCurveFit`], `k<n>`
//!   sharing the numbers of constraints): the whole path in order with each
//!   piece's direction, the settings (a Tolerance or Maximum Control Points
//!   left on Auto stays Auto), the splines with the pieces each one was
//!   fitted to, and its state: current, or out of date with the reason.
//! - **The refit** ([`refit`]): after every solve the splines are fitted
//!   again from the solved pieces with the stored settings, by Convert to
//!   Curve's own fit ([`crate::to_curve::fit_stretch`]), all of them or
//!   none. Their inner control points are computed, not solver variables
//!   (as a derived offset's curves are); their first and last control
//!   points are the pieces' own points, which the solve places. An edit
//!   stores the refit splines, keeping their ids (an inner control point
//!   added or removed when the fit needs more or fewer).
//! - **Out of date:** when the refit fails, the pieces no longer join into
//!   the path, or Keep Sharp Corners would group them into other splines,
//!   the edit stays; the splines keep their last inner control points (their
//!   ends on the pieces' points as they are now), the record says why
//!   (`state` `out_of_date`, `reason`), and the next good refit clears it.
//! - **On a spline that follows its pieces:** a drag or a move moves the
//!   pieces' points instead (each once); Insert Point, Remove Point, a drag
//!   of an inner control point, a constraint or a dimension on the spline or
//!   its inner control points are refused ([`FOLLOWS`]); Trim, Extend,
//!   Fillet, Chamfer and Split unlink it first ([`UNLINKED`] as the edit's
//!   note); deleting it deletes the record and its other splines.
//! - **On a piece:** Delete, Trim, Split, Fillet and Chamfer unlink the
//!   records that use it first; drags, constraints and dimensions refit.
//! - **Unlink** ([`SketchEdit::unlink_curve_fit`], Convert to Unlinked
//!   Sketch Geometry): the record goes; its splines stay as ordinary
//!   splines with their ids, control points and shared end points.
//! - **Edit Convert to Curve** ([`SketchEdit::edit_convert_to_curve`]):
//!   other settings, refused with nothing changed when the fit fails or
//!   would group the pieces into other splines.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::edit::SketchEdit;
use super::geometry::{Curve2, Nurbs, P2, dist};
use super::solve::Solved;
use super::to_curve::{
    ConvertOptions, EndCondition, StretchFit, corner_stretches, curve_length, default_tolerance,
    fit_stretch,
};
use super::{Constraint, ConstraintUid, Dimension, Entity, EntityIndex, EntityKind, Ref, is_false};
use crate::ids::EntityUid;
use mitcad_model_base::internal::ids::curve_serde;

/// What is refused on a spline that follows its original pieces.
pub const FOLLOWS: &str = "the spline follows its original pieces: edit them, or unlink it";

/// The note of an edit that unlinked a spline from its original pieces.
pub const UNLINKED: &str = "the spline is no longer linked to its original pieces";

/// The sketch's warning about the record `id` that is out of date with
/// `reason` (a refusal of [`refit`]): a person reads that the spline no
/// longer follows its pieces and why; agents the record's id.
pub fn out_of_date_warning(id: ConstraintUid, reason: &str) -> String {
    mitcad_model_base::notice::said_around(
        |why| {
            format!(
                "a spline made by Convert to Curve no longer follows its original pieces: {why}"
            )
        },
        &format!("curve fit {id}: "),
        reason,
    )
}

/// One original piece of a linked conversion, in path order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitSource {
    #[serde(with = "curve_serde")]
    pub curve: EntityUid,
    /// It runs against its own direction along the path.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reversed: bool,
}

/// One spline of a linked conversion and the pieces it was fitted to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitResult {
    #[serde(with = "curve_serde")]
    pub spline: EntityUid,
    #[serde(with = "super::curves_serde")]
    pub pieces: Vec<EntityUid>,
}

/// The settings of a linked conversion, as Convert to Curve took them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitSettings {
    /// The tolerance (mm); `"auto"`: 5 % of the median piece length,
    /// worked out again at each refit.
    #[serde(default, with = "auto_serde")]
    pub tolerance: Option<f64>,
    /// Maximum Control Points; `"auto"`: the pieces' need plus three.
    #[serde(default, with = "auto_serde")]
    pub max_control_points: Option<usize>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_corners: bool,
    /// The corner angle in degrees; none: the default, 30.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_angle: Option<f64>,
    /// The end conditions at the path's start and end (an open path).
    #[serde(default)]
    pub start: EndCondition,
    #[serde(default)]
    pub end: EndCondition,
}

/// Whether the splines meet the record's settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FitState {
    #[default]
    Current,
    /// The last refit failed: the splines keep their last inner control
    /// points.
    OutOfDate,
}

/// A linked Convert to Curve: see the module documentation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchCurveFit {
    pub id: ConstraintUid,
    /// The whole path, in order.
    pub sources: Vec<FitSource>,
    /// A closed loop.
    #[serde(default, skip_serializing_if = "is_false")]
    pub closed: bool,
    pub settings: FitSettings,
    /// The splines in path order; the pieces left as they are between sharp
    /// corners have none.
    pub results: Vec<FitResult>,
    #[serde(default)]
    pub state: FitState,
    /// Why it is out of date (a message as the refit refused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// `"auto"` or a number.
mod auto_serde {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<T: Serialize, S: Serializer>(
        value: &Option<T>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(v) => v.serialize(s),
            None => s.serialize_str("auto"),
        }
    }

    pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<T>, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Either<T> {
            Text(String),
            Value(T),
        }
        match Option::<Either<T>>::deserialize(d)? {
            None => Ok(None),
            Some(Either::Text(t)) if t == "auto" => Ok(None),
            Some(Either::Text(t)) => Err(serde::de::Error::custom(format!(
                "\"auto\" or a number, got \"{t}\""
            ))),
            Some(Either::Value(v)) => Ok(Some(v)),
        }
    }
}

impl SketchCurveFit {
    /// Whether `curve` is one of its splines.
    pub fn has_result(&self, curve: EntityUid) -> bool {
        self.results.iter().any(|r| r.spline == curve)
    }

    /// Whether `curve` is one of its original pieces.
    pub fn has_source(&self, curve: EntityUid) -> bool {
        self.sources.iter().any(|s| s.curve == curve)
    }

    /// Its splines in path order.
    pub fn splines(&self) -> Vec<EntityUid> {
        self.results.iter().map(|r| r.spline).collect()
    }

    /// The settings as Convert to Curve's options.
    pub fn options(&self) -> ConvertOptions {
        ConvertOptions {
            tolerance: self.settings.tolerance,
            keep_originals: true,
            max_control_points: self.settings.max_control_points,
            keep_corners: self.settings.keep_corners,
            corner_angle: self.settings.corner_angle,
            endpoint_conditions: Vec::new(),
            linked: true,
        }
    }

    /// Checks the record against the sketch's entities: its pieces are
    /// curves, its splines splines by control points.
    pub fn check(&self, index: &EntityIndex<'_>) -> Result<(), String> {
        let what = format!("curve fit {}", self.id);
        if self.sources.len() < 2 || self.results.is_empty() {
            return Err(format!("{what}: it needs two pieces or more and a spline"));
        }
        for s in &self.sources {
            match index.get(s.curve) {
                Some(e) if !e.is_point() => {}
                _ => return Err(format!("{what}: piece c{} is not a curve", s.curve.0)),
            }
        }
        for r in &self.results {
            match index.get(r.spline).map(|e| &e.kind) {
                Some(EntityKind::Spline { control, .. }) if control.len() >= 2 => {}
                _ => {
                    return Err(format!(
                        "{what}: c{} is not a spline by control points",
                        r.spline.0
                    ));
                }
            }
            if r.pieces.iter().any(|p| !self.has_source(*p)) {
                return Err(format!(
                    "{what}: c{} lists a piece that is not on the path",
                    r.spline.0
                ));
            }
        }
        self.options().check()
    }
}

/// The inner control points of a spline by control points: all but its
/// first and last.
pub(crate) fn inner_points(kind: &EntityKind) -> Vec<EntityUid> {
    match kind {
        EntityKind::Spline { control, .. } if control.len() > 2 => {
            let (first, last) = (control[0], control[control.len() - 1]);
            control[1..control.len() - 1]
                .iter()
                .copied()
                .filter(|p| *p != first && *p != last)
                .collect()
        }
        _ => Vec::new(),
    }
}

/// What the records compute: their splines and the splines' inner control
/// points. The solve leaves them out and puts them in after it
/// ([`regenerate`]).
pub fn fitted_entities(fits: &[SketchCurveFit], index: &EntityIndex<'_>) -> BTreeSet<EntityUid> {
    let mut out = BTreeSet::new();
    for fit in fits {
        for r in &fit.results {
            out.insert(r.spline);
            if let Some(e) = index.get(r.spline) {
                out.extend(inner_points(&e.kind));
            }
        }
    }
    out
}

/// Refuses a constraint or a dimension on what the records compute (a
/// spline that follows its pieces, or one of its inner control points).
pub fn check_fitted<P>(
    constraints: &[Constraint],
    dimensions: &[Dimension<P>],
    fitted: &BTreeSet<EntityUid>,
) -> Result<(), String> {
    if fitted.is_empty() {
        return Ok(());
    }
    let refused = |k: ConstraintUid, r: Ref| {
        crate::said(
            FOLLOWS,
            format!("{k} names {r}, which a linked Convert to Curve computes"),
        )
    };
    for c in constraints {
        if let Some(r) = c
            .kind
            .refs()
            .into_iter()
            .find(|r| fitted.contains(&r.uid()))
        {
            return Err(refused(c.id, r));
        }
    }
    for d in dimensions {
        if let Some(r) = d
            .kind
            .refs()
            .into_iter()
            .find(|r| fitted.contains(&r.uid()))
        {
            return Err(refused(d.id, r));
        }
    }
    Ok(())
}

/// A record's splines fitted again: the tolerance used and each spline's
/// fit, in the order of its `results`.
#[derive(Debug, Clone, PartialEq)]
pub struct Refit {
    pub tolerance: f64,
    pub fits: Vec<StretchFit>,
}

/// Fits the record's splines again from the solved geometry `solved` with
/// its settings: refused in words (the reason it is out of date) when a
/// piece has no solved geometry, the pieces no longer join into the path,
/// Keep Sharp Corners would group them into other splines, or a spline
/// misses the tolerance. Changes nothing.
pub fn refit(
    fit: &SketchCurveFit,
    index: &EntityIndex<'_>,
    solved: &Solved,
) -> Result<Refit, String> {
    let mut geometry: Vec<(Curve2, bool)> = Vec::with_capacity(fit.sources.len());
    for s in &fit.sources {
        let curve = solved.curves.get(&s.curve).ok_or_else(|| {
            crate::said(
                "an original piece of the spline is gone",
                format!("{} has no solved geometry", Ref::Curve(s.curve)),
            )
        })?;
        geometry.push((curve.clone(), s.reversed));
    }
    // The pieces still join end to end, in the stored order.
    let ends: Vec<(P2, P2)> = geometry
        .iter()
        .map(|(g, reversed)| {
            let (lo, hi) = g.domain();
            let (a, b) = (g.point(lo), g.point(hi));
            if *reversed { (b, a) } else { (a, b) }
        })
        .collect();
    let lengths: Vec<f64> = geometry.iter().map(|(g, _)| curve_length(g)).collect();
    let size: f64 = lengths.iter().sum::<f64>().max(1.0);
    let near = 1e-6 * size;
    let mut joins: Vec<(P2, P2)> = ends.windows(2).map(|w| (w[0].1, w[1].0)).collect();
    if fit.closed {
        joins.push((ends[ends.len() - 1].1, ends[0].0));
    }
    if let Some((a, b)) = joins.iter().find(|(a, b)| dist(*a, *b) > near) {
        return Err(crate::said(
            "the original pieces no longer join into the path the spline was fitted to",
            format!(
                "a join of curve fit {} is {} mm apart",
                fit.id,
                dist(*a, *b)
            ),
        ));
    }
    // The stretches between kept corners, as they were.
    let stretches: Vec<(usize, usize)> = if fit.settings.keep_corners {
        let angle = fit
            .settings
            .corner_angle
            .unwrap_or(crate::to_curve::DEFAULT_CORNER_ANGLE)
            .to_radians();
        corner_stretches(&geometry, angle)
    } else {
        vec![(0, geometry.len())]
    };
    let grouped: Vec<Vec<EntityUid>> = stretches
        .iter()
        .filter(|(_, n)| *n >= 2)
        .map(|(f, n)| fit.sources[*f..f + n].iter().map(|s| s.curve).collect())
        .collect();
    let stored: Vec<Vec<EntityUid>> = fit.results.iter().map(|r| r.pieces.clone()).collect();
    if grouped != stored {
        return Err(crate::said(
            "the corners of the original pieces changed: they would make other splines",
            format!(
                "curve fit {}: the pieces group as {grouped:?}, the splines were fitted to \
                 {stored:?}",
                fit.id
            ),
        ));
    }
    let tolerance = match fit.settings.tolerance {
        Some(t) => t,
        None => default_tolerance(&lengths).ok_or_else(|| {
            crate::said(
                "the original pieces have no length",
                format!("every piece of curve fit {} has zero length", fit.id),
            )
        })?,
    };
    let position = |p: EntityUid| -> Result<P2, String> {
        solved
            .points
            .get(&p)
            .copied()
            .or_else(|| index.point(p))
            .ok_or_else(|| format!("{} has no position", Ref::Point(p)))
    };
    let last_stretch = stretches.len() - 1;
    let mut fits = Vec::with_capacity(fit.results.len());
    let mut result = fit.results.iter();
    for (k, (first, count)) in stretches.iter().enumerate() {
        if *count < 2 {
            continue;
        }
        let r = result.next().expect("one result per converted stretch");
        let (start, end) = match index.get(r.spline).map(|e| &e.kind) {
            Some(EntityKind::Spline { control, .. }) if control.len() >= 2 => {
                (control[0], control[control.len() - 1])
            }
            _ => {
                return Err(crate::said(
                    "a spline of the conversion is gone",
                    format!("c{} is not a spline by control points", r.spline.0),
                ));
            }
        };
        let start_tangent = k > 0 || fit.settings.start == EndCondition::Tangent;
        let end_tangent = k < last_stretch || fit.settings.end == EndCondition::Tangent;
        fits.push(fit_stretch(
            &geometry[*first..first + count],
            position(start)?,
            position(end)?,
            fit.closed,
            start_tangent,
            end_tangent,
            tolerance,
            fit.settings.max_control_points,
        )?);
    }
    Ok(Refit { tolerance, fits })
}

/// The spline `kind` (by control points) with its points where `at` puts
/// them.
fn spline_curve(kind: &EntityKind, at: &dyn Fn(EntityUid) -> Option<P2>) -> Option<Curve2> {
    let EntityKind::Spline {
        degree,
        control,
        weights,
        knots,
    } = kind
    else {
        return None;
    };
    let control: Option<Vec<P2>> = control.iter().map(|p| at(*p)).collect();
    Some(Curve2::Nurbs(Nurbs {
        degree: *degree as usize,
        control: control?,
        weights: weights.clone(),
        knots: knots.clone(),
    }))
}

/// Puts every record's splines and their inner control points into
/// `solved` after the solve: fitted again from the solved pieces, or, when
/// that fails, as stored with their ends where the solve put the pieces'
/// points, the record then counted out of date in the status with its
/// reason. A spline whose fit has another number of control points than
/// it has keeps its inner control points' stored places (the next edit
/// stores the new ones); its curve is the fit. Splines are as determined as
/// their pieces.
pub fn regenerate(fits: &[SketchCurveFit], entities: &[Entity], solved: &mut Solved) {
    if fits.is_empty() {
        return;
    }
    let index = EntityIndex::new(entities);
    for fit in fits {
        let made = refit(fit, &index, solved);
        let write_stored = |solved: &mut Solved, spline: EntityUid| {
            let Some(e) = index.get(spline) else {
                return;
            };
            for p in inner_points(&e.kind) {
                if let Some(at) = index.point(p) {
                    solved.points.insert(p, at);
                }
            }
            let points = &solved.points;
            let curve = spline_curve(&e.kind, &|p| points.get(&p).copied().or(index.point(p)));
            if let Some(curve) = curve {
                solved.curves.insert(spline, curve);
            }
        };
        match made {
            Ok(made) => {
                for (r, m) in fit.results.iter().zip(&made.fits) {
                    let Some(e) = index.get(r.spline) else {
                        continue;
                    };
                    let control = match &e.kind {
                        EntityKind::Spline { control, .. } => control,
                        _ => continue,
                    };
                    if control.len() == m.control.len() {
                        let inner = inner_points(&e.kind);
                        for (i, p) in control.iter().enumerate() {
                            if inner.contains(p) {
                                solved.points.insert(*p, m.control[i]);
                            }
                        }
                    } else {
                        write_stored(solved, r.spline);
                    }
                    solved.curves.insert(r.spline, Curve2::Nurbs(m.nurbs()));
                }
            }
            Err(reason) => {
                for r in &fit.results {
                    write_stored(solved, r.spline);
                }
                solved.status.out_of_date_fits.insert(fit.id, reason);
            }
        }
        let determined = fit
            .sources
            .iter()
            .all(|s| solved.status.fully_constrained.contains(&s.curve));
        if determined {
            for r in &fit.results {
                solved.status.fully_constrained.insert(r.spline);
                if let Some(e) = index.get(r.spline) {
                    solved
                        .status
                        .fully_constrained
                        .extend(inner_points(&e.kind));
                }
            }
        }
    }
}

/// What Edit Convert to Curve changed (mitcad#4153).
#[derive(Debug, Clone, PartialEq)]
pub struct EditedFit {
    /// The tolerance used (mm): the one stored or Auto's value.
    pub tolerance: f64,
    /// Each spline with its largest distance from its pieces and its
    /// control points, in path order.
    pub splines: Vec<(EntityUid, f64, usize)>,
}

impl EditedFit {
    pub fn deviation(&self) -> f64 {
        self.splines.iter().map(|s| s.1).fold(0.0, f64::max)
    }

    pub fn control_points(&self) -> usize {
        self.splines.iter().map(|s| s.2).max().unwrap_or(0)
    }
}

impl SketchEdit<'_> {
    /// The record whose spline (or one of whose splines' inner control
    /// points) `id` is.
    pub fn fit_of_entity(&self, id: EntityUid) -> Option<&SketchCurveFit> {
        self.def.curve_fits.iter().find(|fit| {
            fit.has_result(id)
                || fit.results.iter().any(|r| {
                    self.def
                        .entity(r.spline)
                        .is_some_and(|e| inner_points(&e.kind).contains(&id))
                })
        })
    }

    /// Refuses an edit of the shape of a spline that follows its original
    /// pieces, or of one of its inner control points.
    pub(crate) fn fit_editable(&self, id: EntityUid) -> Result<(), String> {
        match self.fit_of_entity(id) {
            Some(fit) => Err(crate::said(
                FOLLOWS,
                format!(
                    "{} follows its original pieces (curve fit {})",
                    self.def
                        .entity(id)
                        .map_or_else(|| format!("{}", id.0), |e| e.as_ref().to_string()),
                    fit.id
                ),
            )),
            None => Ok(()),
        }
    }

    /// The points a drag or a move of a spline that follows its original
    /// pieces pulls: those of all its pieces, each once; None for anything
    /// else.
    pub(crate) fn fit_moved_points(&self, id: EntityUid) -> Result<Option<Vec<EntityUid>>, String> {
        let Some(fit) = self.fit_of_entity(id) else {
            return Ok(None);
        };
        let mut points = BTreeSet::new();
        for s in &fit.sources {
            points.extend(self.curve(s.curve)?.kind.points());
        }
        Ok(Some(points.into_iter().collect()))
    }

    /// The records that use any of `curves` as a spline, or (with
    /// `sources`) as an original piece.
    pub(crate) fn fits_using(&self, curves: &[EntityUid], sources: bool) -> Vec<ConstraintUid> {
        self.def
            .curve_fits
            .iter()
            .filter(|fit| {
                curves
                    .iter()
                    .any(|c| fit.has_result(*c) || (sources && fit.has_source(*c)))
            })
            .map(|fit| fit.id)
            .collect()
    }

    /// Unlinks the records that use any of `curves` (as a spline, or with
    /// `sources` as an original piece) and says so in a note: Trim, Split,
    /// Fillet and Chamfer (and Extend of a spline) first unlink, so that
    /// the edit is not undone by the next refit. The records unlinked.
    pub(crate) fn free_curve_fits_of(
        &mut self,
        curves: &[EntityUid],
        sources: bool,
    ) -> Result<Vec<ConstraintUid>, String> {
        let ids = self.fits_using(curves, sources);
        for id in &ids {
            self.unlink_curve_fit(*id)?;
        }
        Ok(ids)
    }

    /// Convert to Unlinked Sketch Geometry of a linked conversion: its
    /// record goes, with a note; its splines stay as ordinary splines with
    /// their ids, their control points as they are now (the stale ones of
    /// an out-of-date record) and their shared end points. The splines.
    pub fn unlink_curve_fit(&mut self, id: ConstraintUid) -> Result<Vec<EntityUid>, String> {
        let at = self
            .def
            .curve_fits
            .iter()
            .position(|f| f.id == id)
            .ok_or_else(|| format!("curve fit {id} does not exist"))?;
        let fit = self.def.curve_fits.remove(at);
        self.report.notes.push(crate::said(
            UNLINKED,
            format!("curve fit {id} is no longer linked to its original pieces"),
        ));
        Ok(fit.splines())
    }

    /// When an edit removes `entities` (and everything on them): a record
    /// one of whose splines goes takes its other splines along (`entities`
    /// grows by them and their inner control points), and goes itself; one
    /// that loses an original piece is unlinked, its splines kept.
    pub(crate) fn forget_in_curve_fits(&mut self, entities: &mut BTreeSet<EntityUid>) {
        if self.def.curve_fits.is_empty() {
            return;
        }
        let mut gone = Vec::new();
        for fit in &self.def.curve_fits {
            if fit.results.iter().any(|r| entities.contains(&r.spline)) {
                for r in &fit.results {
                    entities.insert(r.spline);
                    if let Some(e) = self.def.entity(r.spline) {
                        entities.extend(inner_points(&e.kind));
                    }
                }
                gone.push(fit.id);
            }
        }
        self.def.curve_fits.retain(|f| !gone.contains(&f.id));
        let unlinked: Vec<ConstraintUid> = self
            .def
            .curve_fits
            .iter()
            .filter(|f| f.sources.iter().any(|s| entities.contains(&s.curve)))
            .map(|f| f.id)
            .collect();
        for id in unlinked {
            let _ = self.unlink_curve_fit(id);
        }
    }

    /// Stores every record's splines fitted again from the solved geometry
    /// `solved` (the edit's last solve), keeping their ids, or marks the
    /// record out of date with the reason, its splines as they are.
    pub(crate) fn settle_curve_fits(&mut self, solved: &Solved) {
        let ids: Vec<ConstraintUid> = self.def.curve_fits.iter().map(|f| f.id).collect();
        for id in ids {
            let Some(fit) = self.def.curve_fits.iter().find(|f| f.id == id).cloned() else {
                continue;
            };
            let made = {
                let index = EntityIndex::new(&self.def.entities);
                refit(&fit, &index, solved)
            };
            let (state, reason) = match made {
                Ok(made) => {
                    self.store_fits(&fit, &made);
                    (FitState::Current, None)
                }
                Err(reason) => (FitState::OutOfDate, Some(reason)),
            };
            if let Some(record) = self.def.curve_fits.iter_mut().find(|f| f.id == id) {
                record.state = state;
                record.reason = reason;
            }
        }
    }

    /// Writes refit splines into the definition: each keeps its id and its
    /// end points; its inner control points are reused in order, added or
    /// removed to the fit's number, and placed.
    fn store_fits(&mut self, fit: &SketchCurveFit, made: &Refit) {
        for (r, m) in fit.results.iter().zip(&made.fits) {
            let Some(kind) = self.def.entity(r.spline).map(|e| e.kind.clone()) else {
                continue;
            };
            let EntityKind::Spline { control, .. } = &kind else {
                continue;
            };
            let (first, last) = (control[0], control[control.len() - 1]);
            let mut spare: Vec<EntityUid> = inner_points(&kind);
            spare.reverse();
            let n = m.control.len();
            let mut list = Vec::with_capacity(n);
            for (i, at) in m.control.iter().enumerate() {
                let p = if i == 0 {
                    first
                } else if i == n - 1 {
                    last
                } else {
                    match spare.pop() {
                        Some(p) => {
                            if let Some(EntityKind::Point { at: own }) =
                                self.def.entity_mut(p).map(|e| &mut e.kind)
                            {
                                *own = *at;
                            }
                            p
                        }
                        None => self.add_point(*at),
                    }
                };
                list.push(p);
            }
            // Inner control points the fit no longer needs go.
            if !spare.is_empty() {
                let surplus: BTreeSet<EntityUid> = spare.into_iter().collect();
                self.def.entities.retain(|e| !surplus.contains(&e.id));
                for p in &surplus {
                    self.report.removed.push(Ref::Point(*p).to_string());
                }
            }
            if let Some(e) = self.def.entity_mut(r.spline) {
                e.kind = EntityKind::Spline {
                    degree: crate::bspline::DEGREE as u32,
                    control: list,
                    weights: Vec::new(),
                    knots: m.knots.clone(),
                };
            }
        }
    }

    /// Edit Convert to Curve (mitcad#4153): the record `id` takes the
    /// settings `settings` and its splines are fitted again with them,
    /// keeping their ids; an out-of-date record becomes current. Refused
    /// with nothing changed when the record does not exist, a value is out
    /// of range, an end condition is given to a closed loop, or the fit
    /// with the new settings fails or would group the pieces into other
    /// splines.
    pub fn edit_convert_to_curve(
        &mut self,
        id: ConstraintUid,
        settings: FitSettings,
    ) -> Result<EditedFit, String> {
        let fit = self
            .def
            .curve_fits
            .iter()
            .find(|f| f.id == id)
            .cloned()
            .ok_or_else(|| {
                crate::said(
                    "the spline no longer follows its original pieces",
                    format!("curve fit {id} does not exist"),
                )
            })?;
        let mut changed = fit.clone();
        changed.settings = settings;
        changed.options().check()?;
        if fit.closed
            && (changed.settings.start != EndCondition::Position
                || changed.settings.end != EndCondition::Position)
        {
            return Err(crate::said(
                "a closed loop has no ends to give end conditions to",
                format!("curve fit {id} is a closed loop"),
            ));
        }
        if fit.closed && changed.settings.keep_corners {
            return Err(crate::said(
                "Keep Sharp Corners takes an open path: turn it off to convert a closed loop",
                format!("curve fit {id} is a closed loop"),
            ));
        }
        let solved = self.solved()?;
        let made = {
            let index = EntityIndex::new(&self.def.entities);
            refit(&changed, &index, &solved)?
        };
        self.store_fits(&changed, &made);
        if let Some(record) = self.def.curve_fits.iter_mut().find(|f| f.id == id) {
            record.settings = changed.settings;
            record.state = FitState::Current;
            record.reason = None;
        }
        Ok(EditedFit {
            tolerance: made.tolerance,
            splines: changed
                .results
                .iter()
                .zip(&made.fits)
                .map(|(r, m)| (r.spline, m.deviation, m.control.len()))
                .collect(),
        })
    }
}
