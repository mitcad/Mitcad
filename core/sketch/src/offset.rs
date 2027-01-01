// SPDX-License-Identifier: MIT
//! Sketch offsets (offset constraints): a record per offset with
//! its source chain, its distance (a parameter) and the curves it made.
//!
//! - A chain of lines and arcs, or a circle, is offset exactly: the copies
//!   are ordinary curves held by constraints and dimensions that use the
//!   offset's parameter (`modify.rs`), so they can be constrained further.
//! - A chain with an ellipse, an elliptical arc or a spline is *derived*:
//!   its curves are computed from the solved source after every solve and
//!   are not solver unknowns. Of the constraints only a Coincident of a
//!   point of the sketch with one of their curves, with an end where nothing
//!   follows, a round corner's end or a smooth join, with a round corner arc
//!   or with an arc's centre refers to them: it holds the point on the
//!   exact offset of the source curve in the same solve, the distance a
//!   known value (mitcad#2278, [`crate::offset_hold`]); a drawing tool
//!   started or ended at one of their points gets a point of its own held
//!   there; at a trimmed inner corner it holds the point on both offsets
//!   that cross there (mitcad#5533). A sharp corner past an elliptical
//!   arc's end, an inner control point of a result spline and every other
//!   constraint or dimension stay refused. Lines and arcs offset exactly;
//!   an ellipse or a spline has no exact offset of its kind, so it becomes
//!   a C1 cubic B-spline through Hermite pieces of the exact offset curve,
//!   within [`TOLERANCE`]. Corners where the chain turns away from the
//!   offset side get a round arc about the corner (the exact offset);
//!   corners where it turns toward it are trimmed where the two offset
//!   curves cross. A derived offset with sharp corners
//!   ([`SketchOffset::sharp`], mitcad#3977: an imported offset of a chain
//!   with a spline or an elliptical arc, mitcad#4014) runs the offsets at an outer corner on to where they
//!   cross instead, a spline's or an ellipse's straight along its end
//!   tangent ([`compute_derived`]); where they do not cross however far
//!   they run on (a line's offset passing a small arc's circle), the corner
//!   stays round (mitcad#4016: an imported offset of lines and arcs with
//!   both kinds of outer corner). The kind of each corner and the pieces of
//!   each spline are fixed when the offset is made, so the curves keep
//!   their ids and names; an edit that changes a corner's kind fails. A
//!   drag or a move of what it computes moves the source chain by the same
//!   motion ([`SketchEdit::moved_points`]): the offset keeps its distance
//!   and follows the pointer.
//! - What vanishes at the distance is left out, in both kinds (mitcad#1234):
//!   an arc whose offset radius is not above zero, a curve whose offset
//!   folds over or turns inside out because its neighbours' offsets cross
//!   beyond it. The offsets of the curves on either side are cut or run on
//!   to where they cross, so that the overlap on the source's side is
//!   trimmed away and the outer outline is kept (a hexagon with 2 mm
//!   corner arcs offset 2 mm or more inward is a sharp hexagon). Where
//!   they do not cross (parallel lines) the offset fails naming the curve.
//!   The record lists those curves as `dropped`; an edit after which other
//!   curves vanish (the distance, or the source, changed) makes the offset
//!   again ([`SketchEdit::settle_offsets`]): the curves of source curves
//!   kept before and after keep their ids, one that comes back gets a new
//!   id, and the user's constraints on the results go with them, but for
//!   those on a curve that vanished, which a warning names. A parameter
//!   set outside the sketch or a linked projection that follows its source
//!   makes the offset again at the sketch's evaluation the same way
//!   ([`retrim_for_evaluation`]). Curves whose offsets lie wholly in the
//!   overlap on the source's side (`buried`: walls of a neck whose
//!   offsets pass each other) are left out as well.
//! - What is left may fall into several closed outlines, or leave two
//!   lines on one line (mitcad#1244). Across a waist narrower than twice
//!   the distance, the offsets of the curves on either side of it do not
//!   meet; each meets the offset of a curve on the other side of the waist
//!   instead, so the outline is split into two, which the record lists in
//!   `outlines`. Two lines whose offsets lie on one line across what
//!   vanished (a notch the offset closes, a wall on either side of a waist)
//!   are one result, that of the first ([`OffsetMerge`]): the later line is
//!   listed in `dropped` and in `merged`. An offset of an offset's results
//!   is made again after it when it is made again
//!   ([`SketchEdit::remake_offset`]), from the results it has then.
//! - An offset of a derived offset's curves, alone or in a chain with others
//!   (mitcad#6368), is derived whatever their kinds: the solver knows none
//!   of them. Its sources are the curves the first offset computes, so the
//!   offsets are computed in the definition's order ([`regenerate`],
//!   [`SketchEdit::refit_offsets`]). A spline result with corners is cut
//!   there; toward the outside of such a corner the offset is refused. A
//!   point held on it is solved on the exact offset of the first source
//!   by both distances ([`crate::offset_hold`]), and a drag of it moves
//!   the first source chain.
//! - Open chains and loops that cross (mitcad#1246): an open chain falls
//!   into parts the same way, and where the offsets on either side of what
//!   vanished do not meet at all, it ends there on both sides when those
//!   ends are clear of the chain (`ends` lists the last result of each open
//!   outline). Two arcs on one circle across what vanished are one result,
//!   as two lines on one line are; one left alone runs round its whole
//!   circle (a circle with a notch the offset closes). Two offsets that
//!   cross each other on the outline's way, at a point of the offset, split
//!   the outline there as a waist does: the loop on the source's side is
//!   trimmed as above (a tapered waist). An outline too small to keep any
//!   curve of its own (a lobe narrower than twice the distance) is left out,
//!   and a note says so, when the rest is kept.
//! - Curves that fold over in places (mitcad#1938): a spline or ellipse
//!   whose radius of curvature on the offset's side is below the distance
//!   only in places is cut into parts there (`split_folds` of
//!   `mitcad_geom2d::offset`, where the offset's curves are computed,
//!   mitcad#4730); the
//!   stretches that fold over vanish and the parts meet where their
//!   offsets cross, as whole curves do. What is left of the curve is its
//!   one result, a spline with a corner (a triple knot, [`Made::Spline`])
//!   where its parts meet.
//! - Free ends (mitcad#2277): the ends of an exact offset's results that
//!   no corner of the offset, no constraint and no dimension holds (an
//!   open chain's first and last result ends) are free to the solve and
//!   can be dragged; a dragged one stays where it is dragged. Every solve
//!   starts the results where the offset of the source is ([`seed`],
//!   mitcad#641), each free end where its source's end is and then by the
//!   shift a drag stored for it ([`OffsetShift`], [`record_shifts`]): an
//!   arc's end by an angle from its source end's angle, a line's end by a
//!   distance along the line. An end nobody dragged has none and follows
//!   its source's end, also when the source's span changes: a source the
//!   solve itself moves (a parameter) left a free end behind, so after the
//!   solve the ends are placed again from the solved source and the
//!   sketch solved once more when one lagged ([`place_free_ends`]).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::edit::SketchEdit;
use super::geometry::{
    Curve2, Nurbs, P2, add, angle_after, cross, dist, dot, norm, perp, scale, sub, unit,
};
use super::solve::Solved;
use super::{
    ConstraintKind, ConstraintUid, DimensionKind, Entity, EntityIndex, EntityKind, Ref, is_false,
};
use crate::ids::EntityUid;
use crate::parameters::ParamId;
use crate::values::ValueInput;
use mitcad_model_base::internal::ids::curve_serde;
use mitcad_model_base::internal::values::resolve_value;

// The offset's geometry (mitcad#4730): the chain's curves offset, trimmed
// and joined, in `mitcad-geom2d`, under the paths it has always had.
pub use mitcad_geom2d::offset::{
    Computed, Join, Made, Structure, TOLERANCE, compute, compute_derived, compute_sharp,
    made_curve, spline_nurbs,
};
pub(crate) use mitcad_geom2d::offset::{Refused, Vanishing, exact_vanishing, linked, listed};
use mitcad_geom2d::offset::{chain_size, join_kind, pieces_of};

/// A seeded offset corner where a line and a circle, or two circles, come
/// within this much (relative to the radius, at least 1 mm) of touching is a
/// tangent corner, put where they touch (mitcad#641).
const TOUCH: f64 = 1e-9;

/// A round corner of a derived offset: the arc between the offsets of
/// curves `join` and `join + 1` (of the last and the first for `join =
/// n - 1` of a closed chain).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffsetCorner {
    pub join: u32,
    #[serde(with = "curve_serde")]
    pub arc: EntityUid,
}

/// A source curve whose offset runs on along the result of another
/// (mitcad#1244): two lines whose offsets lie on one line across what
/// vanished (a notch the offset closes) have one result, `into`'s, held by
/// `into`'s constraints. `curve` is listed in `dropped` as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffsetMerge {
    #[serde(with = "curve_serde")]
    pub curve: EntityUid,
    #[serde(with = "curve_serde")]
    pub into: EntityUid,
}

/// How far a free end of an exact offset's result lies from where the
/// offset of its source's end is (mitcad#2277): an arc's end by an angle
/// (radians, counter-clockwise) from its source end's angle, a line's end
/// by a distance along the source line's direction (millimetres). Only a
/// drag of the end sets it; [`seed`] applies it after moving the result
/// with its source, so that a dragged end stays where it was dragged and
/// an end nobody dragged (none listed, 0) follows its source's end.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffsetShift {
    #[serde(with = "super::point_serde")]
    pub point: EntityUid,
    pub by: f64,
}

/// Outlines as lists of curve names (`[["c20", "c21"], ["c22", "c23"]]`).
mod outlines_serde {
    use serde::{Deserialize, Serialize};

    use crate::ids::EntityUid;

    pub fn serialize<S: serde::Serializer>(
        outlines: &[Vec<EntityUid>],
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let names: Vec<Vec<String>> = outlines
            .iter()
            .map(|o| o.iter().map(|id| format!("c{}", id.0)).collect())
            .collect();
        names.serialize(s)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Vec<Vec<EntityUid>>, D::Error> {
        Vec::<Vec<String>>::deserialize(d)?
            .iter()
            .map(|o| {
                o.iter()
                    .map(|n| EntityUid::parse_curve(n).map_err(serde::de::Error::custom))
                    .collect()
            })
            .collect()
    }
}

/// An offset of a sketch, `k<n>` (sharing the numbers of constraints).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchOffset<P> {
    pub id: ConstraintUid,
    /// The source chain in order.
    #[serde(with = "super::curves_serde")]
    pub curves: Vec<EntityUid>,
    /// The distance, not negative; `left` tells the side.
    pub distance: P,
    /// To the left of the chain's direction (a negative distance in the
    /// command); right by default.
    #[serde(default, skip_serializing_if = "is_false")]
    pub left: bool,
    /// The offset of each source curve, in chain order, but for those in
    /// `dropped`.
    #[serde(with = "super::curves_serde")]
    pub results: Vec<EntityUid>,
    /// The source curves that vanish at the distance (mitcad#1234): an arc
    /// whose offset radius is not above zero, a curve whose offset folds
    /// over or turns inside out between its neighbours'. They have no
    /// result; the results of the curves on either side meet where their
    /// offset curves cross. Also the curves in `merged`.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "super::curves_serde"
    )]
    pub dropped: Vec<EntityUid>,
    /// The curves of `dropped` whose offset runs on along another curve's
    /// result (mitcad#1244), with that curve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged: Vec<OffsetMerge>,
    /// The results of each closed outline in order, when the offset falls
    /// into more than one (mitcad#1244: across a waist narrower than twice
    /// the distance); empty for one outline or an open chain, whose results
    /// follow each other in `results`' order. The corners of a derived
    /// offset count their `join` by the result before them in `results`.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "outlines_serde"
    )]
    pub outlines: Vec<Vec<EntityUid>>,
    /// The last result of each open outline in `outlines` (mitcad#1246: an
    /// open chain that falls into parts, each ending where the offset ends
    /// on either side of what vanished); an outline whose last result is
    /// not listed closes on its first. Empty when every outline is closed.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "super::curves_serde"
    )]
    pub ends: Vec<EntityUid>,
    /// Round corners of a derived offset, `join` counted between the
    /// results.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corners: Vec<OffsetCorner>,
    /// The construction lines an exact offset of arcs and circles holds
    /// its distance with (across the gap, on a radius; mitcad#358), with
    /// the points they join: edits that make the offset again remove them
    /// with the results.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "super::curves_serde"
    )]
    pub helpers: Vec<EntityUid>,
    /// Computed after every solve (chains with ellipses or splines).
    #[serde(default, skip_serializing_if = "is_false")]
    pub derived: bool,
    /// Corners: Round (mitcad#1774), of an offset made by constraints: at
    /// each corner where two curves of the chain meet at an angle (two
    /// lines, a line and an arc or two arcs, mitcad#1786) and the chain
    /// turns away from the offset, an arc in `corners` about the source's
    /// corner point (its centre is that point) joins the two results,
    /// tangent to both (the offset's own tangencies, [`tangent_corners`]);
    /// its radius is the distance, as the curves it touches are at the
    /// distance, so it has no dimension of its own and follows Edit Offset.
    /// Corners the chain turns toward the offset at stay trimmed; tangent
    /// joins stay shared. False: Sharp, the results meet where they cross.
    /// A derived offset rounds its outer corners whatever this says
    /// (unless `sharp`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub round: bool,
    /// Of a derived offset (mitcad#3977): its outer corners sharp, as an
    /// imported offset of a chain with a spline or an elliptical arc
    /// (mitcad#4014) has them. Where the chain
    /// turns away from the offset, the offsets on either side run on to
    /// where they cross, a line's along itself, an arc's round its circle
    /// and a spline's or an ellipse's straight along its end tangent (the
    /// result spline takes that straight run as a piece of its own), with
    /// no arc in `corners`; an outer corner whose offsets do not cross
    /// however far they run on keeps its round arc in `corners`
    /// (mitcad#4016: an imported offset of lines and arcs where a line's
    /// offset passes a small arc's circle). False (left out): round outer
    /// corners, as before. An offset made by constraints uses `round`
    /// instead.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sharp: bool,
    /// The free ends of the results (of an offset made by constraints) a
    /// drag put off their source's ends, with how far (mitcad#2277,
    /// [`OffsetShift`]). A free end is one no corner of the offset, no
    /// constraint and no dimension holds: an open chain's first and last
    /// result ends.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shifts: Vec<OffsetShift>,
    /// The offset on the other side of the same source, made with this one
    /// (mitcad#3215, Direction: Two Sides or Symmetric); each names the
    /// other. Edit Offset edits the two together
    /// ([`SketchEdit::edit_offset_sides`]); otherwise each is an offset of
    /// its own. One whose other side is gone is an offset to one side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair: Option<ConstraintUid>,
    /// With `pair`: Symmetric, the two use one parameter as their distance.
    #[serde(default, skip_serializing_if = "is_false")]
    pub symmetric: bool,
    /// Maintain Source Construction Mode (mitcad#3835): each result made
    /// is a construction curve when its source curve is (with those whose
    /// offset runs on along it, `merged`), a corner arc when the sources
    /// of both results it joins are; a result kept when the offset is made
    /// again keeps its flag, also one set by hand (the module
    /// `offset_construction`). False (left out): every result is
    /// an ordinary curve when made, as before.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_construction: bool,
    /// Evaluated source joins, rebuilt from the projection links.
    #[serde(skip)]
    pub point_aliases: std::sync::Arc<crate::OffsetPointAliases>,
}

impl<P> SketchOffset<P> {
    fn source_ends(
        &self,
        index: &EntityIndex<'_>,
        id: EntityUid,
    ) -> Option<(EntityUid, EntityUid)> {
        let (start, end) = index.get(id)?.kind.ends()?;
        let canonical = |p| self.point_aliases.get(&p).copied().unwrap_or(p);
        Some((canonical(start), canonical(end)))
    }

    pub(crate) fn directions(&self, index: &EntityIndex<'_>) -> Vec<bool> {
        chain_directions(&self.curves, |id| self.source_ends(index, id))
    }

    /// How far a drag put the free end `point` off its source's end
    /// ([`OffsetShift`]); 0 when it was not dragged.
    pub fn shift(&self, point: EntityUid) -> f64 {
        self.shifts
            .iter()
            .find(|s| s.point == point)
            .map_or(0.0, |s| s.by)
    }

    pub fn slot(&self) -> String {
        format!("offsets[{}].distance", self.id)
    }

    pub fn map_value<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SketchOffset<Q>, E> {
        Ok(SketchOffset {
            id: self.id,
            curves: self.curves.clone(),
            distance: f(&self.slot(), &self.distance)?,
            left: self.left,
            results: self.results.clone(),
            dropped: self.dropped.clone(),
            merged: self.merged.clone(),
            outlines: self.outlines.clone(),
            ends: self.ends.clone(),
            corners: self.corners.clone(),
            helpers: self.helpers.clone(),
            derived: self.derived,
            round: self.round,
            sharp: self.sharp,
            shifts: self.shifts.clone(),
            pair: self.pair,
            symmetric: self.symmetric,
            keep_construction: self.keep_construction,
            point_aliases: Default::default(),
        })
    }

    /// The curves it made: results and corner arcs.
    pub fn made(&self) -> Vec<EntityUid> {
        let mut made = self.results.clone();
        made.extend(self.corners.iter().map(|c| c.arc));
        made
    }

    /// The source curves that have a result, in chain order.
    pub fn kept(&self) -> Vec<EntityUid> {
        self.curves
            .iter()
            .copied()
            .filter(|c| !self.dropped.contains(c))
            .collect()
    }

    /// Each source curve that has a result, with its result.
    pub fn pairs(&self) -> Vec<(EntityUid, EntityUid)> {
        self.kept()
            .into_iter()
            .zip(self.results.iter().copied())
            .collect()
    }

    /// Whether every source curve has its result or vanishes (the user may
    /// have deleted a result of an offset made by constraints).
    pub fn whole(&self) -> bool {
        self.results.len() + self.dropped.len() == self.curves.len()
    }

    /// The indices in `curves` of those that vanish.
    pub fn dropped_indices(&self) -> Vec<usize> {
        (0..self.curves.len())
            .filter(|i| self.dropped.contains(&self.curves[*i]))
            .collect()
    }

    /// The position in `results` of the result after each along its
    /// outline: the next one (the first after the last of a `closed`
    /// chain), or as `outlines` link them (mitcad#1244); None at an open
    /// chain's end, or an open outline's (`ends`, mitcad#1246).
    pub fn links(&self, closed: bool) -> Vec<Option<usize>> {
        let m = self.results.len();
        if self.outlines.is_empty() {
            return (0..m)
                .map(|k| {
                    if k + 1 < m {
                        Some(k + 1)
                    } else if closed && m > 1 {
                        Some(0)
                    } else {
                        None
                    }
                })
                .collect();
        }
        let mut out = vec![None; m];
        for outline in &self.outlines {
            let at: Vec<usize> = outline
                .iter()
                .filter_map(|r| self.results.iter().position(|x| x == r))
                .collect();
            for (t, &k) in at.iter().enumerate() {
                out[k] = if self.ends.contains(&self.results[k]) {
                    None
                } else {
                    Some(at[(t + 1) % at.len()])
                };
            }
        }
        out
    }

    /// A source curve's name by its index in `curves`, for messages.
    pub fn namer(&self) -> impl Fn(usize) -> String + '_ {
        move |i| {
            self.curves
                .get(i)
                .map_or_else(|| format!("curve {}", i + 1), |c| format!("c{}", c.0))
        }
    }

    pub fn check(&self, index: &EntityIndex<'_>) -> Result<(), String> {
        let what = self.id.to_string();
        if self.curves.is_empty() {
            return Err(format!("{what}: no curves to offset"));
        }
        if self.derived && !self.whole() {
            return Err(format!("{what}: one result per curve that does not vanish"));
        }
        if self.pair == Some(self.id) {
            return Err(format!("{what}: an offset is not its own other side"));
        }
        if let Some(c) = self.dropped.iter().find(|c| !self.curves.contains(c)) {
            return Err(format!("{what}: c{} vanishes but is not offset", c.0));
        }
        for m in &self.merged {
            if !self.dropped.contains(&m.curve) || !self.kept().contains(&m.into) {
                return Err(format!(
                    "{what}: c{} runs on along c{}, which is not a kept curve of the offset",
                    m.curve.0, m.into.0
                ));
            }
        }
        if !self.outlines.is_empty() {
            let listed: Vec<EntityUid> = self.outlines.iter().flatten().copied().collect();
            let once = listed.len() == self.results.len()
                && self.results.iter().all(|r| listed.contains(r));
            if !once {
                return Err(format!("{what}: the outlines do not list each result once"));
            }
        }
        let last = |c: &EntityUid| self.outlines.iter().any(|o| o.last() == Some(c));
        if let Some(c) = self.ends.iter().find(|c| !last(c)) {
            return Err(format!("{what}: c{} ends no outline of the offset", c.0));
        }
        for id in self.curves.iter().chain(&self.made()) {
            match index.get(*id) {
                Some(e) if !e.is_point() => {}
                _ => return Err(format!("{what}: curve c{} does not exist", id.0)),
            }
        }
        Ok(())
    }
}

/// The entities derived offsets compute: their curves and those curves'
/// points.
pub fn derived_entities<P>(
    offsets: &[SketchOffset<P>],
    index: &EntityIndex<'_>,
) -> BTreeSet<EntityUid> {
    let mut out = BTreeSet::new();
    for offset in offsets.iter().filter(|o| o.derived) {
        for curve in offset.made() {
            out.insert(curve);
            if let Some(e) = index.get(curve) {
                out.extend(e.kind.points());
            }
        }
    }
    out
}

/// The direction of each curve of a stored chain: forward when it runs
/// from its start to its end along the chain.
fn chain_directions(
    curves: &[EntityUid],
    ends: impl Fn(EntityUid) -> Option<(EntityUid, EntityUid)>,
) -> Vec<bool> {
    let n = curves.len();
    let mut out = Vec::with_capacity(n);
    let Some((s0, e0)) = curves.first().and_then(|c| ends(*c)) else {
        return vec![true; n];
    };
    // The first runs toward the second, as the chain was ordered.
    let first = n == 1 || ends(curves[1]).is_some_and(|(a, b)| e0 == a || e0 == b);
    out.push(first);
    let mut at = if first { e0 } else { s0 };
    for c in &curves[1..] {
        let forward = match ends(*c) {
            Some((s, e)) => {
                let forward = s == at;
                at = if forward { e } else { s };
                forward
            }
            None => true,
        };
        out.push(forward);
    }
    out
}

/// Where an offset runs from its source (mitcad#3215), as Edit Offset sets
/// it ([`SketchEdit::edit_offset_sides`], mitcad#3374): to one side, or to
/// both sides as a pair, each side by a distance of its own (Two Sides) or
/// by one distance (Symmetric).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffsetSides {
    OneSide,
    TwoSides,
    Symmetric,
}

/// A failure of one side of a Two Sides or Symmetric offset (mitcad#3215),
/// saying which: the first (the side of its first distance) or the second.
/// Its places stay (mitcad#8031).
pub(crate) fn on_side(second: bool, error: String) -> String {
    let inner = mitcad_model_base::notice::FeatureError::from_text(&error);
    let (message, detail) = if second {
        (
            format!("the second side cannot be offset: {}", inner.message),
            format!("the second side cannot be offset: {}", inner.agent_text()),
        )
    } else {
        (
            format!("the first side cannot be offset: {}", inner.message),
            format!("the first side cannot be offset: {}", inner.agent_text()),
        )
    };
    mitcad_model_base::notice::said_at(message, detail, inner.places)
}

/// What is said of an offset made by constraints that is refused
/// (mitcad#8031): that nothing is left, in words, or why it cannot be made;
/// agents read the reason with the curves' names in both cases.
pub(crate) fn refused_text(refused: &Refused) -> String {
    if refused.nothing_left {
        crate::said(
            "nothing is left of the outline at this distance",
            format!(
                "nothing is left of the outline at this distance: {}",
                refused.reason
            ),
        )
    } else {
        refused.reason.clone()
    }
}

/// The results of each outline of an offset whose curves follow each other
/// as `next` says ([`Computed::next`]), when there are several (mitcad#1244),
/// with the last result of each open one (mitcad#1246: an open chain's
/// parts); empty for one outline that is open or closed as the chain is,
/// and for one curve alone. Each open outline is listed from its first
/// result, a closed one from its first in `results`; the outlines in the
/// order of their first in `results`.
pub(crate) fn outlines_of(
    next: &[Option<usize>],
    results: &[EntityUid],
    closed: bool,
) -> (Vec<Vec<EntityUid>>, Vec<EntityUid>) {
    let m = next.len();
    if m != results.len() || next.iter().flatten().any(|k| *k >= m) {
        return (Vec::new(), Vec::new());
    }
    let mut first = vec![true; m];
    for k in next.iter().flatten() {
        first[*k] = false;
    }
    // Open outlines from their first curve, then the closed ones.
    let starts: Vec<usize> = (0..m).filter(|k| first[*k]).chain(0..m).collect();
    let mut seen = vec![false; m];
    let mut parts: Vec<(Vec<usize>, bool)> = Vec::new();
    for start in starts {
        let mut part = Vec::new();
        let mut open = false;
        let mut k = start;
        while !seen[k] {
            seen[k] = true;
            part.push(k);
            match next[k] {
                Some(after) => k = after,
                None => open = true,
            }
        }
        if !part.is_empty() {
            parts.push((part, open));
        }
    }
    parts.sort_by_key(|(part, _)| part.iter().min().copied());
    let single = match parts.as_slice() {
        [(part, open)] => part.len() == 1 || *open != closed,
        _ => false,
    };
    if parts.len() < 2 && (parts.is_empty() || single) {
        return (Vec::new(), Vec::new());
    }
    let ends = parts
        .iter()
        .filter(|(_, open)| *open)
        .filter_map(|(part, _)| part.last().map(|k| results[*k]))
        .collect();
    let outlines = parts
        .into_iter()
        .map(|(part, _)| part.iter().map(|k| results[*k]).collect())
        .collect();
    (outlines, ends)
}

/// Positions of points by id, and a circle's radius.
type Positions = (Vec<(EntityUid, P2)>, Option<f64>);

/// The positions a made curve gives the points of its entity (points in
/// the entity's order), and a circle's radius.
fn positions(made: &Made, kind: &EntityKind) -> Result<Positions, String> {
    let mismatch = || "an offset curve was changed; offset again".to_owned();
    Ok(match (made, kind) {
        (Made::Line(a, b), EntityKind::Line { start, end, .. }) => {
            (vec![(*start, *a), (*end, *b)], None)
        }
        (
            Made::Arc {
                center: c,
                start: s,
                end: e,
            },
            EntityKind::Arc { center, start, end },
        ) => (vec![(*center, *c), (*start, *s), (*end, *e)], None),
        (Made::Circle { center: c, radius }, EntityKind::Circle { center, .. }) => {
            (vec![(*center, *c)], Some(*radius))
        }
        (Made::Spline { control, .. }, EntityKind::Spline { control: ids, .. })
            if ids.len() == control.len() =>
        {
            (
                ids.iter().copied().zip(control.iter().copied()).collect(),
                None,
            )
        }
        _ => return Err(mismatch()),
    })
}

/// The distinct knots of a stored spline result, scaled to [0, 1]; an
/// inner triple knot, a corner, twice ([`Made::Spline`], mitcad#1938).
pub(crate) fn stored_knots(kind: &EntityKind) -> Option<Vec<f64>> {
    let EntityKind::Spline { knots, .. } = kind else {
        return None;
    };
    let (first, last) = (knots.first()?, knots.last()?);
    let mut distinct: Vec<f64> = Vec::new();
    let mut run = 0;
    for k in knots {
        if distinct.last() == Some(k) {
            run += 1;
            if run == 3 && k != first && k != last {
                distinct.push(*k);
            }
        } else {
            distinct.push(*k);
            run = 1;
        }
    }
    Some(distinct)
}

/// The chain of an offset's source curves with their solved geometry.
fn sources(
    offset: &SketchOffset<ParamId>,
    index: &EntityIndex<'_>,
    curves: &std::collections::BTreeMap<EntityUid, Curve2>,
) -> Result<(Vec<(Curve2, bool)>, bool), String> {
    let forward = offset.directions(index);
    let mut out = Vec::new();
    for (id, fwd) in offset.curves.iter().zip(forward.iter().copied()) {
        let c = curves
            .get(id)
            .cloned()
            .ok_or_else(|| format!("{}: c{} has no geometry", offset.id, id.0))?;
        out.push((c, fwd));
    }
    // Ends that merely lie at the same place do not close the chain.
    let end = |curve: EntityUid, forward: bool, last: bool| {
        offset
            .source_ends(index, curve)
            .map(|(s, e)| if forward != last { s } else { e })
    };
    let closed = match (offset.curves.first(), offset.curves.last()) {
        (Some(first), Some(last)) if offset.curves.len() > 1 => {
            let (ff, fl) = (forward[0], forward[offset.curves.len() - 1]);
            let (start, finish) = (end(*first, ff, false), end(*last, fl, true));
            start.is_some() && start == finish
        }
        _ => false,
    };
    Ok((out, closed))
}

/// A derived offset computed from its sources' geometry `curves` at the
/// signed distance `d` (to the right of the chain), with the structure it
/// has stored: its results' knots, its corners' kinds, what vanishes and
/// what follows what.
pub(crate) fn compute_stored(
    offset: &SketchOffset<ParamId>,
    index: &EntityIndex<'_>,
    curves: &BTreeMap<EntityUid, Curve2>,
    d: f64,
) -> Result<Computed, String> {
    let (chain, closed) = sources(offset, index, curves)?;
    let kinds: Vec<EntityKind> = offset
        .results
        .iter()
        .map(|r| {
            index
                .get(*r)
                .map(|e| e.kind.clone())
                .ok_or("an offset curve is gone")
        })
        .collect::<Result<_, _>>()?;
    let structure = Structure {
        knots: kinds.iter().map(stored_knots).collect(),
        joins: stored_joins(offset, &chain, closed, d),
        dropped: offset.dropped_indices(),
        next: offset.links(closed),
    };
    compute_derived(
        &chain,
        d,
        closed,
        Some(&structure),
        offset.sharp,
        &offset.namer(),
    )
    .map_err(|e| format!("offset {}: {e}", offset.id))
}

/// A derived offset computed at the signed distance `d` with the structure
/// it has stored but its splines' knots, which are fitted again to the
/// sources' geometry `curves`.
fn compute_refitted(
    offset: &SketchOffset<ParamId>,
    index: &EntityIndex<'_>,
    curves: &BTreeMap<EntityUid, Curve2>,
    d: f64,
) -> Result<Computed, String> {
    let (chain, closed) = sources(offset, index, curves)?;
    let structure = Structure {
        knots: Vec::new(),
        joins: stored_joins(offset, &chain, closed, d),
        dropped: offset.dropped_indices(),
        next: offset.links(closed),
    };
    compute_derived(
        &chain,
        d,
        closed,
        Some(&structure),
        offset.sharp,
        &offset.namer(),
    )
    .map_err(|e| format!("offset {}: {e}", offset.id))
}

/// Puts the curves a derived offset computes into `curves`, for the offsets
/// of them (mitcad#6368).
fn put_made(
    offset: &SketchOffset<ParamId>,
    computed: &Computed,
    curves: &mut BTreeMap<EntityUid, Curve2>,
) {
    for (made, curve) in computed.made.iter().zip(&offset.results) {
        curves.insert(*curve, made_curve(made));
    }
    for (join, made) in &computed.corners {
        if let Some(c) = offset.corners.iter().find(|c| c.join as usize == *join) {
            curves.insert(c.arc, made_curve(made));
        }
    }
}

/// Computes every derived offset from the solved geometry and puts its
/// curves and points into `solved`, in order, so that an offset of a derived
/// offset's curves (mitcad#6368) is computed from those. `value` gives a
/// parameter's value.
pub fn regenerate(
    offsets: &[SketchOffset<ParamId>],
    entities: &[Entity],
    solved: &mut Solved,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
) -> Result<(), String> {
    let index = EntityIndex::new(entities);
    for offset in offsets.iter().filter(|o| o.derived) {
        let d = value(offset.distance)?;
        let d = if offset.left { -d } else { d };
        let computed = compute_stored(offset, &index, &solved.curves, d)?;
        let mut write = |made: &Made, curve: EntityUid| -> Result<(), String> {
            let kind = &index.get(curve).ok_or("an offset curve is gone")?.kind;
            let (points, radius) =
                positions(made, kind).map_err(|e| format!("offset {}: {e}", offset.id))?;
            for (p, at) in points {
                solved.points.insert(p, at);
            }
            if let Some(r) = radius {
                solved.radii.insert(curve, r);
            }
            solved.curves.insert(curve, made_curve(made));
            Ok(())
        };
        for (made, curve) in computed.made.iter().zip(&offset.results) {
            write(made, *curve)?;
        }
        for (join, made) in &computed.corners {
            let arc = offset
                .corners
                .iter()
                .find(|c| c.join as usize == *join)
                .map(|c| c.arc)
                .ok_or_else(|| format!("offset {}: a corner arc is gone", offset.id))?;
            write(made, arc)?;
        }
    }
    Ok(())
}

/// An arc or circle of an offset's chain, as [`seed`] places its helper:
/// the centre, the source's radius, the result's, and an arc's angles.
type Round = (P2, f64, f64, Option<(f64, f64)>);

/// The helper line's end that is an end of the arc `source` itself, with
/// the helper's other end, or None (mitcad#5704): Trim and Break make a
/// trimmed circle's arc end at the point where its helper meets it, and the
/// shared end replaces the helper's point-on-curve. Such an end is where
/// the arc ends; neither [`seed`] nor the solve ([`independent`]) may put
/// it at the arc's middle.
fn helper_on_source_end(
    index: &EntityIndex<'_>,
    source: EntityUid,
    start: EntityUid,
    end: EntityUid,
) -> Option<(EntityUid, EntityUid)> {
    let Some(EntityKind::Arc {
        start: s, end: e, ..
    }) = index.get(source).map(|x| &x.kind)
    else {
        return None;
    };
    let ends = [*s, *e];
    if ends.contains(&start) {
        Some((start, end))
    } else if ends.contains(&end) {
        Some((end, start))
    } else {
        None
    }
}

/// Puts the curves of each offset made by constraints where the offset of
/// its source is now, as the solve's start (mitcad#641). The solver keeps a
/// distance dimension on the side its curves start on: when the source has
/// moved by more than the distance before the solve (a linked projection
/// that followed its face a grid cell, 28 mm, with a 2 mm offset), the
/// stale results lay on the other side of the moved source and were solved
/// there, mirrored. Each result goes where the offset of its source curve
/// is (a line moved along its normal, an arc or circle about its centre,
/// an arc's ends at its source's angles); a corner two results share where
/// their offset curves cross (two lines, a line and an arc's circle, or
/// two arcs' circles; else between their ends), so that an offset already
/// in place stays as it is; the rest is left to the solve, whose
/// constraints join the results. An offset whose results are not of their sources' kinds keeps
/// its stored positions. Offsets in order, so that an offset of an offset starts from
/// its source's new place.
///
/// A free end of a result (mitcad#2277: no corner of the offset, nothing
/// in `held` and no fixing holds it; [`held_points`]) goes where the
/// offset of its source's end is, then by the shift a drag stored for it
/// ([`OffsetShift`]): an end nobody dragged follows its source's end, also
/// when the source's span changes with a parameter, and a dragged one
/// keeps its place relative to it. Without the shift the next solve put a
/// dragged end back on its source's end, so that the end the solve counts
/// free could not be dragged. Such an end that something in `held` names
/// starts where it is stored, moved onto its result's line or circle
/// (mitcad#4497): the solve that holds it starts from its place.
pub fn seed(
    offsets: &[SketchOffset<ParamId>],
    entities: &mut [Entity],
    held: &BTreeSet<EntityUid>,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
) {
    let users = users_of(entities);
    // The offsets' own points placed, and by how much each moved
    // ([`carry_attached`]).
    let mut placed: BTreeSet<EntityUid> = BTreeSet::new();
    let mut moved: BTreeMap<EntityUid, P2> = BTreeMap::new();
    for offset in offsets.iter().filter(|o| !o.derived) {
        let Some(d) = signed_distance(offset, value) else {
            continue;
        };
        let Some(Placement {
            mut points,
            radii,
            free,
        }) = placement(offset, entities, &users, held, d)
        else {
            continue;
        };
        // The free ends a drag put off their source's ends (mitcad#2277).
        for (id, end) in &free {
            let by = offset.shift(*id);
            if by != 0.0
                && let Some(p) = points.iter_mut().find(|(q, _)| q == id)
            {
                p.1 = end.at(by);
            }
        }
        for entity in entities.iter_mut() {
            match &mut entity.kind {
                EntityKind::Point { at } => {
                    if let Some((_, p)) = points.iter().find(|(id, _)| *id == entity.id) {
                        placed.insert(entity.id);
                        let by = sub(*p, *at);
                        if norm(by) > SHIFT_ROUNDING {
                            moved.insert(entity.id, by);
                        }
                        *at = *p;
                    }
                }
                EntityKind::Circle { radius, .. } => {
                    if let Some((_, r)) = radii.iter().find(|(id, _)| *id == entity.id) {
                        *radius = *r;
                    }
                }
                _ => {}
            }
        }
    }
    carry_attached(offsets, entities, &users, &placed, &moved);
}

/// How far apart (millimetres) the shifts of two placed points may be and
/// still move the geometry between them as one ([`carry_attached`]).
const SAME_SHIFT: f64 = 1e-9;

/// Whether [`seed`] leaves a solution (`entities`, as solved) where it is
/// (mitcad#6627): the next solve then starts from the solution and stays
/// there. Not where a free end lags behind its solved source: one that a
/// curve of the user's joins, which [`place_free_ends`] leaves to the next
/// solve, or one within [`LAGGING`].
pub(crate) fn seeds_in_place(
    offsets: &[SketchOffset<ParamId>],
    entities: &[Entity],
    held: &BTreeSet<EntityUid>,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
) -> bool {
    let mut seeded = entities.to_vec();
    seed(offsets, &mut seeded, held, value);
    entities
        .iter()
        .zip(&seeded)
        .all(|(a, b)| match (&a.kind, &b.kind) {
            (EntityKind::Point { at: p }, EntityKind::Point { at: q }) => {
                dist(*p, *q) <= SAME_SHIFT
            }
            (EntityKind::Circle { radius: r, .. }, EntityKind::Circle { radius: s, .. }) => {
                (r - s).abs() <= SAME_SHIFT
            }
            _ => true,
        })
}

/// The user's geometry that hangs on a point of an offset's results which
/// [`seed`] moved, moved along by the same shift as the solve's start
/// (mitcad#3554). The points reached from that point through the user's
/// curves (their ends, centres), up to the offsets' own points, form a
/// piece; when every placed point the piece reaches moved by the same
/// shift and none of its curves or points is fixed or a reference, the
/// piece is moved by it. Without it a piece the offset's corner carries (a
/// vise's rectangle standing 1 mm on the groove's offset, its height a
/// distance from that corner) stayed where it was while the corner moved
/// 2 mm up past it, and the solve met the distance with the rectangle
/// below the corner, mirrored. The solve then decides the geometry as
/// before; only its start is the moved one.
fn carry_attached(
    offsets: &[SketchOffset<ParamId>],
    entities: &mut [Entity],
    users: &BTreeMap<EntityUid, Vec<EntityUid>>,
    placed: &BTreeSet<EntityUid>,
    moved: &BTreeMap<EntityUid, P2>,
) {
    if moved.is_empty() {
        return;
    }
    // The offsets' own curves: their results, corner arcs and helpers.
    let own: BTreeSet<EntityUid> = offsets
        .iter()
        .filter(|o| !o.derived)
        .flat_map(|o| {
            o.results
                .iter()
                .copied()
                .chain(o.corners.iter().map(|c| c.arc))
                .chain(o.helpers.iter().copied())
        })
        .collect();
    let index: BTreeMap<EntityUid, usize> = entities
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id, i))
        .collect();
    let pinned = |e: &Entity| e.fixed || e.reference;
    let mut carried: BTreeMap<EntityUid, P2> = BTreeMap::new();
    for (&anchor, &shift) in moved {
        let mut piece: BTreeSet<EntityUid> = BTreeSet::new();
        let mut seen: BTreeSet<EntityUid> = BTreeSet::new();
        let mut queue = vec![anchor];
        let mut whole = true;
        while let Some(p) = queue.pop() {
            for &c in users.get(&p).into_iter().flatten() {
                if own.contains(&c) || !seen.insert(c) {
                    continue;
                }
                let Some(curve) = index.get(&c).map(|&i| &entities[i]) else {
                    continue;
                };
                if pinned(curve) {
                    whole = false;
                    continue;
                }
                for q in curve.kind.points() {
                    if q == p || piece.contains(&q) {
                        continue;
                    }
                    if placed.contains(&q) {
                        let same = moved
                            .get(&q)
                            .is_some_and(|s| norm(sub(*s, shift)) <= SAME_SHIFT);
                        whole &= same;
                        continue;
                    }
                    if index.get(&q).is_none_or(|&i| pinned(&entities[i])) {
                        whole = false;
                        continue;
                    }
                    piece.insert(q);
                    queue.push(q);
                }
            }
        }
        if whole {
            for q in piece {
                carried.entry(q).or_insert(shift);
            }
        }
    }
    for entity in entities.iter_mut() {
        if let (Some(by), EntityKind::Point { at }) = (carried.get(&entity.id), &mut entity.kind) {
            *at = add(*at, *by);
        }
    }
}

/// The points an active constraint or driving dimension names (mitcad#2277:
/// a result's end among them is not free; [`seed`] leaves it to them).
pub fn held_points<P>(
    constraints: &[super::Constraint],
    dimensions: &[super::Dimension<P>],
) -> BTreeSet<EntityUid> {
    constraints
        .iter()
        .filter(|c| c.active)
        .flat_map(|c| c.kind.refs())
        .chain(
            dimensions
                .iter()
                .filter(|d| d.active && d.value.is_some())
                .flat_map(|d| d.kind.refs()),
        )
        .filter_map(Ref::point)
        .collect()
}

/// After a drag (mitcad#2277): each free end of an offset's results among
/// `dragged` keeps how far it now lies from where the offset of its
/// source's end is ([`OffsetShift`]); an end back within rounding of it
/// loses its shift. `entities` are as the drag solved them. Shifts of
/// points that are no longer ends of the offset's results go. Nothing
/// else changes: an end that was not dragged keeps its shift, so that it
/// follows its source as before.
pub fn record_shifts(
    offsets: &mut [SketchOffset<ParamId>],
    entities: &[Entity],
    held: &BTreeSet<EntityUid>,
    dragged: &BTreeSet<EntityUid>,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
) {
    let users = users_of(entities);
    let index = EntityIndex::new(entities);
    let at = |p: EntityUid| match index.get(p).map(|e| &e.kind) {
        Some(EntityKind::Point { at }) => Some(*at),
        _ => None,
    };
    for offset in offsets.iter_mut().filter(|o| !o.derived) {
        let ends: BTreeSet<EntityUid> = offset
            .results
            .iter()
            .filter_map(|r| index.get(*r))
            .flat_map(|e| e.kind.points())
            .collect();
        offset.shifts.retain(|s| ends.contains(&s.point));
        if !ends.iter().any(|p| dragged.contains(p)) {
            continue;
        }
        let Some(d) = signed_distance(offset, value) else {
            continue;
        };
        let Some(placed) = placement(offset, entities, &users, held, d) else {
            continue;
        };
        for (id, end) in placed.free.iter().filter(|(id, _)| dragged.contains(id)) {
            let Some(by) = at(*id).and_then(|p| end.shift_to(p)) else {
                continue;
            };
            offset.shifts.retain(|s| s.point != *id);
            if by.abs() > SHIFT_ROUNDING {
                offset.shifts.push(OffsetShift { point: *id, by });
            }
        }
        offset.shifts.sort_by_key(|s| s.point);
    }
}

/// A shift this small (radians or millimetres) is the solve's rounding: the
/// end is on its source's end (mitcad#2277).
const SHIFT_ROUNDING: f64 = 1e-10;

/// A free end this far (millimetres) from where its solved source puts it
/// lags behind the source (mitcad#2277, [`place_free_ends`]).
const LAGGING: f64 = 1e-7;

/// After a solve (mitcad#2277): each free end of an offset's results that
/// no curve of the user's joins, where its solved source's end puts it, by
/// its shift. [`seed`] placed it by the source as stored before the solve;
/// a source the solve moved (a parameter changed its span) left the end
/// behind, as nothing in the solve ties a free end to it. `entities` are
/// as solved; whether an end moved by more than [`LAGGING`], so that the
/// caller solves again from here. Offsets in order, so that an offset of an
/// offset's results follows them.
pub fn place_free_ends(
    offsets: &[SketchOffset<ParamId>],
    entities: &mut [Entity],
    held: &BTreeSet<EntityUid>,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
) -> bool {
    let users = users_of(entities);
    let mut moved = false;
    for offset in offsets.iter().filter(|o| !o.derived) {
        let Some(d) = signed_distance(offset, value) else {
            continue;
        };
        let Some(placed) = placement(offset, entities, &users, held, d) else {
            continue;
        };
        let made: BTreeSet<EntityUid> = made_and_helpers(offset).into_iter().collect();
        for (id, end) in placed.free {
            if users
                .get(&id)
                .is_some_and(|curves| curves.iter().any(|c| !made.contains(c)))
            {
                continue;
            }
            let to = end.at(offset.shift(id));
            if let Some(e) = entities.iter_mut().find(|e| e.id == id)
                && let EntityKind::Point { at } = &mut e.kind
                && dist(*at, to) > LAGGING
            {
                *at = to;
                moved = true;
            }
        }
    }
    moved
}

/// The curves through each point (mitcad#1774).
fn users_of(entities: &[Entity]) -> BTreeMap<EntityUid, Vec<EntityUid>> {
    let mut users: BTreeMap<EntityUid, Vec<EntityUid>> = BTreeMap::new();
    for e in entities.iter().filter(|e| !e.is_point()) {
        for p in e.kind.points() {
            users.entry(p).or_default().push(e.id);
        }
    }
    users
}

/// An offset's distance signed by its side (negative to the left), when
/// its parameter has a value above zero.
fn signed_distance(
    offset: &SketchOffset<ParamId>,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
) -> Option<f64> {
    let d = value(offset.distance).ok()?;
    if !(d.is_finite() && d > 0.0) {
        return None;
    }
    Some(if offset.left { -d } else { d })
}

/// Where the offset of its source's end puts a free end of a result
/// (mitcad#2277), and how a shift moves it from there.
#[derive(Debug, Clone, Copy)]
enum FreeEnd {
    /// On the result's circle, at the source end's angle.
    Arc { center: P2, radius: f64, angle: f64 },
    /// At the offset of the source line's end, shifted along the source
    /// line's direction (`along`, a unit vector).
    Line { at: P2, along: P2 },
}

impl FreeEnd {
    /// The end shifted by `by` (radians on an arc, millimetres on a line).
    fn at(&self, by: f64) -> P2 {
        match *self {
            Self::Arc {
                center,
                radius,
                angle,
            } => {
                let t = angle + by;
                add(center, [radius * t.cos(), radius * t.sin()])
            }
            Self::Line { at, along } => add(at, scale(along, by)),
        }
    }

    /// The shift that puts the end at `p`: an arc's angle within half a
    /// turn either way; None for a point on an arc's centre.
    fn shift_to(&self, p: P2) -> Option<f64> {
        match *self {
            Self::Arc { center, angle, .. } => {
                let v = sub(p, center);
                if norm(v) == 0.0 {
                    return None;
                }
                let turn = std::f64::consts::TAU;
                let mut by = (v[1].atan2(v[0]) - angle).rem_euclid(turn);
                if by > turn / 2.0 {
                    by -= turn;
                }
                Some(by)
            }
            Self::Line { at, along } => Some(dot(sub(p, at), along)),
        }
    }
}

/// Where [`seed`] starts an offset's points and its results' circles, and
/// its results' free ends without their shifts.
struct Placement {
    points: Vec<(EntityUid, P2)>,
    radii: Vec<(EntityUid, f64)>,
    free: Vec<(EntityUid, FreeEnd)>,
}

/// [`seed`]'s places of one offset at the signed distance `d`; None when
/// its results cannot be placed (their kinds do not match their sources',
/// a radius not above zero), and it keeps its stored positions.
fn placement(
    offset: &SketchOffset<ParamId>,
    entities: &[Entity],
    users: &BTreeMap<EntityUid, Vec<EntityUid>>,
    held: &BTreeSet<EntityUid>,
    d: f64,
) -> Option<Placement> {
    // Whether a curve the offset did not make goes through a point.
    let made: BTreeSet<EntityUid> = made_and_helpers(offset).into_iter().collect();
    let joined_elsewhere = |p: EntityUid| {
        users
            .get(&p)
            .is_some_and(|curves| curves.iter().any(|c| !made.contains(c)))
    };
    // Each result end that may be free, where its source's end puts it.
    let mut ends: Vec<(EntityUid, FreeEnd)> = Vec::new();
    let index = EntityIndex::new(entities);
    let at = |p: EntityUid| match index.get(p).map(|e| &e.kind) {
        Some(EntityKind::Point { at }) => Some(*at),
        _ => None,
    };
    let mut curves = std::collections::BTreeMap::new();
    for id in &offset.curves {
        let curve = match index.get(*id).map(|e| &e.kind) {
            Some(EntityKind::Line { start, end, .. }) => {
                let (Some(a), Some(b)) = (at(*start), at(*end)) else {
                    continue;
                };
                Curve2::Line { a, b }
            }
            Some(EntityKind::Arc { center, start, end }) => {
                let (Some(c), Some(a), Some(b)) = (at(*center), at(*start), at(*end)) else {
                    continue;
                };
                let (va, vb) = (sub(a, c), sub(b, c));
                let start = va[1].atan2(va[0]);
                Curve2::Arc {
                    center: c,
                    radius: norm(va),
                    start,
                    end: angle_after(start, vb[1].atan2(vb[0])),
                }
            }
            Some(EntityKind::Circle {
                center,
                radius,
                start,
            }) => {
                let Some(c) = at(*center) else { continue };
                Curve2::Circle {
                    center: c,
                    radius: *radius,
                    start: *start,
                }
            }
            _ => continue,
        };
        curves.insert(*id, curve);
    }
    // Each source curve with the direction it runs along the chain:
    // by its shared points, else (a chain joined at coincident ends,
    // as an import's offset of an offset is) where its ends meet.
    let chain = match sources(offset, &index, &curves) {
        Ok((chain, _)) => chain,
        Err(_) => {
            let listed: Option<Vec<(Curve2, bool)>> = offset
                .curves
                .iter()
                .map(|id| curves.get(id).map(|c| (c.clone(), true)))
                .collect();
            joined_by_ends(&listed?).0
        }
    };
    // The curves that have a result (mitcad#1234: the results on
    // either side of one that vanished share their corner, which is
    // placed below where their offset curves cross).
    let chain: Vec<(Curve2, bool)> = chain
        .into_iter()
        .zip(&offset.curves)
        .filter(|(_, c)| !offset.dropped.contains(c))
        .map(|(piece, _)| piece)
        .collect();
    if chain.len() != offset.results.len() {
        return None;
    }
    // Each result where the offset of its own source curve is: the
    // offset's joins are its constraints', which the solve keeps. A
    // point two results share (a corner) takes where their offset
    // lines meet, else the middle of their ends.
    let mut points: Vec<(EntityUid, P2)> = Vec::new();
    let mut lines: Vec<(EntityUid, P2, P2)> = Vec::new();
    let mut radii: Vec<(EntityUid, f64)> = Vec::new();
    let mut circles: Vec<(EntityUid, P2, f64)> = Vec::new();
    // The arcs and circles in chain order: centre, the source's
    // radius and the result's, and an arc's range of angles.
    let mut rounds: Vec<Round> = Vec::new();
    // The source curve of each of `rounds`, in the same order.
    let mut round_sources: Vec<EntityUid> = Vec::new();
    let mut fits = true;
    let kept = offset.kept();
    for (((curve, forward), result), source) in chain.iter().zip(&offset.results).zip(&kept) {
        // Along the left normal of the curve's own direction, as
        // `compute` offsets a piece.
        let left = if *forward { -d } else { d };
        match (curve, index.get(*result).map(|e| &e.kind)) {
            (Curve2::Line { a, b }, Some(EntityKind::Line { start, end, .. })) => {
                let length = norm(sub(*b, *a));
                if !(length.is_finite() && length > 0.0) {
                    fits = false;
                    continue;
                }
                let along = unit(sub(*b, *a));
                let n = perp(along);
                let (a, b) = (add(*a, scale(n, left)), add(*b, scale(n, left)));
                // Over the lines that run on along it too
                // (mitcad#1244): an open chain's end is free.
                let (a, b) = offset
                    .merged
                    .iter()
                    .filter(|m| m.into == *source)
                    .filter_map(|m| match curves.get(&m.curve) {
                        Some(Curve2::Line { a, b }) => Some([*a, *b]),
                        _ => None,
                    })
                    .flatten()
                    .map(|q| add(q, scale(n, left)))
                    .fold((a, b), |(a, b), q| {
                        let t = dot(sub(q, a), along);
                        if t < 0.0 {
                            (q, b)
                        } else if t > dot(sub(b, a), along) {
                            (a, q)
                        } else {
                            (a, b)
                        }
                    });
                // The result keeps its own direction.
                let stored = at(*start).zip(at(*end)).map(|(s, e)| sub(e, s));
                let (a, b) = match stored {
                    Some(v) if dot(v, along) < 0.0 => (b, a),
                    _ => (a, b),
                };
                // An end the user joined a curve of their own to
                // (an arc that rounds a corner, mitcad#1774) starts
                // where it is along the line, so that a drag that
                // moved it along there (the arc's radius) stays.
                let on_line = |p: EntityUid, end: P2| match at(p) {
                    Some(q) if joined_elsewhere(p) => add(a, scale(along, dot(sub(q, a), along))),
                    _ => end,
                };
                let (pa, pb) = (on_line(*start, a), on_line(*end, b));
                // An end no curve of the user's joins may be free,
                // shifted along the source's direction.
                for (p, base) in [(*start, a), (*end, b)] {
                    if !joined_elsewhere(p) {
                        ends.push((p, FreeEnd::Line { at: base, along }));
                    }
                }
                points.extend([(*start, pa), (*end, pb)]);
                lines.extend([(*start, a, b), (*end, a, b)]);
            }
            (
                Curve2::Arc {
                    center,
                    radius,
                    start: s,
                    end: e,
                },
                Some(EntityKind::Arc {
                    center: c,
                    start,
                    end,
                }),
            ) => {
                let r = radius - left;
                if !(r.is_finite() && r > 0.0) {
                    fits = false;
                    continue;
                }
                // The ends at the source's angles (a free end where
                // the source's is, even where the source turned, or
                // where the arcs that run on along it end,
                // mitcad#1246); a corner is placed below, where the
                // curves cross.
                let run_on = offset
                    .merged
                    .iter()
                    .rev()
                    .filter(|m| m.into == *source)
                    .find_map(|m| match curves.get(&m.curve) {
                        Some(Curve2::Arc { start, end, .. }) => Some((*start, *end)),
                        _ => None,
                    });
                let (s0, e0) = match run_on {
                    Some((ms, _)) if !*forward => (ms, *e),
                    Some((_, me)) => (*s, me),
                    None => (*s, *e),
                };
                let on = |t: f64| add(*center, [r * t.cos(), r * t.sin()]);
                // Either end may be free, turned about the centre.
                for (p, angle) in [(*start, s0), (*end, e0)] {
                    let center = *center;
                    ends.push((
                        p,
                        FreeEnd::Arc {
                            center,
                            radius: r,
                            angle,
                        },
                    ));
                }
                points.extend([(*c, *center), (*start, on(s0)), (*end, on(e0))]);
                circles.extend([(*start, *center, r), (*end, *center, r)]);
                rounds.push((*center, *radius, r, Some((*s, *e))));
                round_sources.push(*source);
            }
            // An arc whose offset runs round its whole circle
            // (mitcad#1246): its helper across the arc's middle.
            (
                Curve2::Arc {
                    center,
                    radius,
                    start: s,
                    end: e,
                },
                Some(EntityKind::Circle { center: c, .. }),
            ) => {
                let r = radius - left;
                if !(r.is_finite() && r > 0.0) {
                    fits = false;
                    continue;
                }
                points.push((*c, *center));
                radii.push((*result, r));
                rounds.push((*center, *radius, r, Some((*s, *e))));
                round_sources.push(*source);
            }
            (Curve2::Circle { center, radius, .. }, Some(EntityKind::Circle { center: c, .. })) => {
                let r = radius - left;
                if !(r.is_finite() && r > 0.0) {
                    fits = false;
                    continue;
                }
                points.push((*c, *center));
                radii.push((*result, r));
                rounds.push((*center, *radius, r, None));
                round_sources.push(*source);
            }
            _ => fits = false,
        }
    }
    if !fits {
        return None;
    }
    // The construction line each arc or circle holds its distance
    // with (one per arc, in chain order, from a point on the source
    // to one on the result through the centre) goes along with it:
    // left where it was when its arc had moved, it started a solve of
    // its own once the corners were held where the curves touch
    // (mitcad#890), and that solve did not find the arc again from
    // 17 mm away. It goes where the solve holds it (mitcad#1171,
    // [`independent`]): across an arc's middle, level with a
    // circle's centre on the side it is on.
    if offset.helpers.len() == rounds.len() {
        for ((helper, (center, from, to, range)), source) in
            offset.helpers.iter().zip(&rounds).zip(&round_sources)
        {
            let Some(EntityKind::Line { start, end, .. }) = index.get(*helper).map(|e| &e.kind)
            else {
                continue;
            };
            let (Some(p0), Some(p1)) = (at(*start), at(*end)) else {
                continue;
            };
            // A helper end that is an end of its arc source (mitcad#5704:
            // Trim or Break cut the source's circle where the helper
            // meets it, and the shared end replaced the helper's
            // point-on-curve) is the arc's own end: it stays where it is,
            // and the helper's other end goes out along the radius
            // through it. Put across the arc's middle, it moved the
            // arc's end there, and the trimmed arc lost the piece the
            // trim had kept.
            if let Some((on_source, on_result)) =
                helper_on_source_end(&index, *source, *start, *end)
            {
                if let Some(q) = at(on_source) {
                    let out = sub(q, *center);
                    let length = norm(out);
                    if length > 0.0 {
                        points.push((on_result, add(*center, scale(out, *to / length))));
                    }
                }
                continue;
            }
            // Out from the centre along the helper, the way the
            // result lies from the source.
            let along = sub(p1, p0);
            let length = norm(along);
            let mut radial = if length > 0.0 {
                scale(along, if to > from { 1.0 } else { -1.0 } / length)
            } else {
                [1.0, 0.0]
            };
            match range {
                Some((s, e)) => {
                    let middle = (s + e) / 2.0;
                    radial = [middle.cos(), middle.sin()];
                }
                None => radial = [radial[0].signum(), 0.0],
            }
            points.push((*start, add(*center, scale(radial, *from))));
            points.push((*end, add(*center, scale(radial, *to))));
        }
    }
    // Corners: each point once.
    let mut placed: Vec<(EntityUid, P2)> = Vec::new();
    for (id, p) in &points {
        if placed.iter().any(|(q, _)| q == id) {
            continue;
        }
        let all: Vec<P2> = points
            .iter()
            .filter(|(q, _)| q == id)
            .map(|(_, p)| *p)
            .collect();
        if all.len() == 1 {
            placed.push((*id, *p));
            continue;
        }
        let through: Vec<(P2, P2)> = lines
            .iter()
            .filter(|(q, _, _)| q == id)
            .map(|(_, a, b)| (*a, *b))
            .collect();
        let round: Vec<(P2, f64)> = circles
            .iter()
            .filter(|(q, _, _)| q == id)
            .map(|(_, c, r)| (*c, *r))
            .collect();
        let middle = scale(
            all.iter().fold([0.0, 0.0], |s, p| add(s, *p)),
            1.0 / all.len() as f64,
        );
        let meet = match (through.as_slice(), round.as_slice()) {
            ([(a1, b1), (a2, b2)], []) => {
                let (u, v) = (sub(*b1, *a1), sub(*b2, *a2));
                let den = cross(u, v);
                (den.abs() > 1e-9 * norm(u) * norm(v))
                    .then(|| add(*a1, scale(u, cross(sub(*a2, *a1), v) / den)))
            }
            // A line meeting an arc: their crossing nearest the
            // middle of the two ends; a line touching the circle
            // (within rounding, a tangent corner) at the point it
            // touches, as the two crossings' distance from it is the
            // square root of the rounding and would move the corner.
            ([(a, b)], [(c, r)]) => {
                let u = unit(sub(*b, *a));
                let foot = add(*a, scale(u, dot(sub(*c, *a), u)));
                let h = norm(sub(foot, *c));
                if (r - h).abs() <= TOUCH * r.max(1.0) {
                    Some(foot)
                } else {
                    (h < *r).then(|| {
                        let s = (r * r - h * h).sqrt();
                        let (p, q) = (add(foot, scale(u, s)), add(foot, scale(u, -s)));
                        if norm(sub(p, middle)) <= norm(sub(q, middle)) {
                            p
                        } else {
                            q
                        }
                    })
                }
            }
            // Two arcs: their circles' crossing nearest the middle
            // of the two ends; circles touching (within rounding) at
            // the point they touch. Circles whose centres lie within
            // rounding of each other (one circle split into two arcs
            // with a centre point each, as a projection makes them)
            // neither cross nor touch at a point: their "touching
            // point" fell near the centre, far off the circle, and
            // the solve started from there lost the profile
            // (mitcad#709). Their corner is the middle of the ends.
            ([], [(c1, r1), (c2, r2)]) => {
                let d = norm(sub(*c2, *c1));
                let touch = TOUCH * (r1 + r2).max(1.0);
                (d > touch && d <= r1 + r2 + touch && d >= (r1 - r2).abs() - touch).then(|| {
                    let u = scale(sub(*c2, *c1), 1.0 / d);
                    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
                    let foot = add(*c1, scale(u, a));
                    if (d - (r1 + r2)).abs() <= touch || (d - (r1 - r2).abs()).abs() <= touch {
                        return foot;
                    }
                    let h = (r1 * r1 - a * a).max(0.0).sqrt();
                    let (p, q) = (add(foot, scale(perp(u), h)), add(foot, scale(perp(u), -h)));
                    if norm(sub(p, middle)) <= norm(sub(q, middle)) {
                        p
                    } else {
                        q
                    }
                })
            }
            _ => None,
        };
        placed.push((*id, meet.unwrap_or(middle)));
    }
    // The free ends: placed once (not a corner two results share), not on
    // a round corner's arc, and neither fixed nor named by a constraint or
    // dimension.
    let on_corners: BTreeSet<EntityUid> = offset
        .corners
        .iter()
        .filter_map(|c| index.get(c.arc))
        .flat_map(|e| e.kind.points())
        .collect();
    let (held_ends, free): (Vec<_>, Vec<_>) = ends
        .into_iter()
        .filter(|(p, _)| points.iter().filter(|(q, _)| q == p).count() == 1)
        .filter(|(p, _)| !on_corners.contains(p))
        .filter(|(p, _)| !index.get(*p).is_some_and(|e| e.fixed))
        .partition(|(p, _)| held.contains(p));
    // An end that would be free but a constraint or dimension holds
    // (mitcad#4497) starts where it is stored, moved onto its result's
    // line or circle: where the solve last put it, or where its shift had
    // it when the constraint was just added. Put on its source's end
    // instead, the top end of a line a Coincident then held on a circle
    // the line crosses twice started halfway between the two crossings,
    // and the solve took the far one.
    for (id, end) in &held_ends {
        let Some(to) = at(*id).and_then(|q| end.shift_to(q)).map(|by| end.at(by)) else {
            continue;
        };
        if let Some(p) = placed.iter_mut().find(|(q, _)| q == id) {
            p.1 = to;
        }
    }
    Some(Placement {
        points: placed,
        radii,
        free,
    })
}

/// The tangent corners of the offsets made by constraints, as solver
/// bindings (mitcad#890). Two results of such an offset share their corner
/// point and are held only by their own constraints (a line parallel to its
/// source at the distance, an arc about its source's centre); where the
/// source curves touch at their corner, the results touch there too, and the
/// corner is where the result line touches the result circle. That point is
/// fixed only to the second order: the corner slides along the line by the
/// square root of the solve's rounding (2e-5 mm for 1.6e-11 mm on a 12 mm
/// arc), so the arc ended past the touching point, the profile turned there
/// by 1.6e-6 rad, and a sweep along the extruded outline and its cut came out
/// in pieces after a grid design was widened. The binding holds the corner
/// where the curves touch (the solver's tangency at a shared point, which is
/// of the first order). A source corner touches by its definition: the two
/// source curves are tangent by a constraint, or both are fixed (projected
/// edges) and touch at their shared point, or they are results of an offset
/// whose corner is bound so. A corner of free curves that only happen to
/// touch is not bound: it may part when they move.
pub fn tangent_corners(
    offsets: &[SketchOffset<ParamId>],
    entities: &[Entity],
    constraints: &[super::Constraint],
) -> Vec<super::pattern::Binding> {
    use super::pattern::{Binding, BindingKind};
    let index = EntityIndex::new(entities);
    let pair = |a: EntityUid, b: EntityUid| if a <= b { (a, b) } else { (b, a) };
    let mut touching: BTreeSet<(EntityUid, EntityUid)> = constraints
        .iter()
        .filter(|c| c.active)
        .filter_map(|c| match c.kind {
            ConstraintKind::Tangent { a, b, .. } | ConstraintKind::Smooth { a, b, .. } => {
                Some(pair(a, b))
            }
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    for offset in offsets.iter().filter(|o| !o.derived) {
        // Corners: Round (mitcad#1774): each corner arc touches the two
        // results it joins at their ends (lines or arcs, mitcad#1786).
        for corner in &offset.corners {
            let Some((start, end)) = index.get(corner.arc).and_then(|e| e.kind.ends()) else {
                continue;
            };
            for at in [start, end] {
                let result = offset.results.iter().copied().find(|r| {
                    index
                        .get(*r)
                        .and_then(|e| e.kind.ends())
                        .is_some_and(|(s, e)| s == at || e == at)
                });
                if let Some(result) = result
                    && touching.insert(pair(result, corner.arc))
                {
                    out.push(Binding {
                        owner: offset.id,
                        kind: BindingKind::TangentAt {
                            a: result,
                            b: corner.arc,
                            at,
                        },
                    });
                }
            }
        }
        let n = offset.curves.len();
        if n < 2 || !offset.whole() {
            continue;
        }
        let forward = offset.directions(&index);
        let end = |curve: EntityUid, forward: bool, last: bool| {
            offset
                .source_ends(&index, curve)
                .map(|(s, e)| if forward != last { s } else { e })
        };
        let closed = {
            let (start, finish) = (
                end(offset.curves[0], forward[0], false),
                end(offset.curves[n - 1], forward[n - 1], true),
            );
            start.is_some() && start == finish
        };
        // The curves that have a result, with their directions: across one
        // that vanished (mitcad#1234) the sources share no point, and the
        // corner is not held.
        let kept: Vec<(EntityUid, bool, EntityUid)> = offset
            .curves
            .iter()
            .zip(&forward)
            .filter(|(c, _)| !offset.dropped.contains(c))
            .zip(&offset.results)
            .map(|((c, f), r)| (*c, *f, *r))
            .collect();
        let m = kept.len();
        let corners = if closed { m } else { m.saturating_sub(1) };
        for i in 0..corners {
            let ((s1, f1, r1), (s2, f2, r2)) = (kept[i], kept[(i + 1) % m]);
            // The point the sources share, and the one the results share.
            let Some(at) = end(s1, f1, true).filter(|p| end(s2, f2, false) == Some(*p)) else {
                continue;
            };
            let Some(corner) = shared_end(&index, r1, r2) else {
                continue;
            };
            let by_definition = touching.contains(&pair(s1, s2))
                || (fixed(&index, s1) && fixed(&index, s2) && touch_at(&index, s1, s2, at));
            // (Two lines touch only along each other: no corner. Results
            // tangent by a constraint of their own need no binding.)
            if by_definition
                && (round(&index, r1) || round(&index, r2))
                && touching.insert(pair(r1, r2))
            {
                out.push(Binding {
                    owner: offset.id,
                    kind: BindingKind::TangentAt {
                        a: r1,
                        b: r2,
                        at: corner,
                    },
                });
            }
        }
    }
    out
}

/// The helper line of a result arc or circle (mitcad#358) as
/// [`independent`] finds it by its constraints.
struct Helper {
    line: EntityUid,
    /// The source's (and the result's) centre.
    center: EntityUid,
    /// The end on the source and its point-on-curve constraint; None when
    /// the end is an end of the arc source itself (mitcad#5704,
    /// [`helper_on_source_end`]), which holds it there.
    on_source: EntityUid,
    held_on_source: Option<ConstraintUid>,
    /// The end on the result.
    on_result: EntityUid,
    /// The driving length that holds the result's radius.
    length: Option<ConstraintUid>,
}

/// What the solve holds the offsets made by constraints with besides their
/// stored constraints, and which of those it leaves out (mitcad#1171), so
/// that an offset adds no constraint that follows from the others and no
/// degree of freedom its shape does not have. `corners` are the offsets'
/// tangent corners ([`tangent_corners`]). Of a tangent chain each corner was
/// held three times (the line at its distance, the arc's radius by its
/// helper, the tangency), half of an offset's dimensions were reported
/// redundant, and each helper slid along its arc.
///
/// - A result line that touches a result arc at a held corner is placed by
///   that arc's circle (about the source's centre, its radius held): its
///   distance dimension is left out. One held so at both ends is the
///   tangent of two circles: its parallel is left out too.
/// - A result arc that touches the previous result arc at a held corner
///   takes its radius from it: its helper's length is left out (along the
///   chain from an arc whose own helper holds its radius; a closed chain of
///   arcs alone keeps its first arc's length only). Such a chain's arcs and
///   corners close the loop by themselves (their equations depend on each
///   other once); the solve does not report that, as it is the offset's own
///   ([`crate::solve::Extra::restating`]).
/// - A result after a round corner's arc (mitcad#1774, mitcad#1786) is
///   placed by that arc: a line's distance, an arc's helper length is left
///   out. An outline whose every result is placed by its neighbour keeps
///   its first result's own dimension; the loop that closes on it is the
///   offset's own.
/// - Each helper's end on an arc source is held at the arc's middle (in
///   place of its point-on-curve), the one on a circle level with the
///   centre, so that the helper does not slide. A helper something else
///   constrains too is left as it is, and so is one whose end on the
///   source is an end of the arc itself (mitcad#5704: a trimmed source's
///   shared end in place of the point-on-curve), which the arc holds.
///
/// Nothing is stored: the stored constraints stay as they are, and older
/// designs solve the same way. Where a source's corner no longer touches by
/// its definition (no binding), the line keeps its own constraints.
pub fn independent<P>(
    offsets: &[SketchOffset<ParamId>],
    entities: &[Entity],
    constraints: &[super::Constraint],
    dimensions: &[super::Dimension<P>],
    corners: &[super::pattern::Binding],
) -> (Vec<super::pattern::Binding>, BTreeSet<ConstraintUid>) {
    use super::pattern::{Binding, BindingKind};
    let index = EntityIndex::new(entities);
    let kind = |id: EntityUid| index.get(id).map(|e| &e.kind);
    let pair = |a: EntityUid, b: EntityUid| if a <= b { (a, b) } else { (b, a) };
    let active: Vec<&super::Constraint> = constraints.iter().filter(|c| c.active).collect();
    let mut on: BTreeMap<(EntityUid, EntityUid), ConstraintUid> = BTreeMap::new();
    let mut parallels: BTreeMap<(EntityUid, EntityUid), ConstraintUid> = BTreeMap::new();
    for c in &active {
        match c.kind {
            ConstraintKind::Coincident {
                point: Ref::Point(point),
                entity: Ref::Curve(curve),
            } => {
                on.insert((point, curve), c.id);
            }
            ConstraintKind::Parallel { a, b } => {
                parallels.insert(pair(a, b), c.id);
            }
            _ => {}
        }
    }
    let mut distances: BTreeMap<(EntityUid, EntityUid), ConstraintUid> = BTreeMap::new();
    let mut lengths: BTreeMap<EntityUid, ConstraintUid> = BTreeMap::new();
    for d in dimensions.iter().filter(|d| d.active && d.value.is_some()) {
        match d.kind {
            DimensionKind::LineDistance { a, b } => {
                distances.insert(pair(a, b), d.id);
            }
            DimensionKind::Length { line } => {
                lengths.insert(line, d.id);
            }
            _ => {}
        }
    }
    // How many active constraints and dimensions name each entity.
    let mut uses: BTreeMap<Ref, usize> = BTreeMap::new();
    let refs = active.iter().flat_map(|c| c.kind.refs()).chain(
        dimensions
            .iter()
            .filter(|d| d.active)
            .flat_map(|d| d.kind.refs()),
    );
    for r in refs {
        *uses.entry(r).or_default() += 1;
    }
    let used = |r: Ref| uses.get(&r).copied().unwrap_or(0);
    let mut bindings = Vec::new();
    let mut left_out = BTreeSet::new();
    for offset in offsets.iter().filter(|o| !o.derived) {
        // The curves that have a result (mitcad#1234).
        let sources = offset.kept();
        let n = sources.len();
        if n == 0 || !offset.whole() {
            continue;
        }
        let helper = |source: EntityUid, result: EntityUid| -> Option<Helper> {
            let center = match kind(source)? {
                EntityKind::Arc { center, .. } | EntityKind::Circle { center, .. } => *center,
                _ => return None,
            };
            offset.helpers.iter().find_map(|&line| {
                let Some(EntityKind::Line { start, end, .. }) = kind(line) else {
                    return None;
                };
                if !on.contains_key(&(center, line)) {
                    return None;
                }
                // `a` on the source, `b` on the result: held on the source
                // by a point-on-curve, or an end of the arc source itself
                // (mitcad#5704: Trim or Break cut the source's circle at the
                // helper, and the shared end replaced the point-on-curve).
                let shared = helper_on_source_end(&index, source, *start, *end);
                let held = |a: EntityUid, b: EntityUid| {
                    if !on.contains_key(&(b, result)) {
                        return None;
                    }
                    if shared.is_some_and(|(p, _)| p == a) {
                        return Some(None);
                    }
                    on.get(&(a, source)).copied().map(Some)
                };
                let (on_source, on_result, held_on_source) =
                    match (held(*start, *end), held(*end, *start)) {
                        (Some(k), _) => (*start, *end, k),
                        (None, Some(k)) => (*end, *start, k),
                        (None, None) => return None,
                    };
                Some(Helper {
                    line,
                    center,
                    on_source,
                    held_on_source,
                    on_result,
                    length: lengths.get(&line).copied(),
                })
            })
        };
        let helpers: Vec<Option<Helper>> = sources
            .iter()
            .zip(&offset.results)
            .map(|(&s, &r)| helper(s, r))
            .collect();
        // Whose radius is held: by its helper's length, or by the arc
        // before it at a held corner.
        let mut held: Vec<bool> = helpers
            .iter()
            .map(|h| h.as_ref().is_some_and(|h| h.length.is_some()))
            .collect();
        let bound: BTreeSet<(EntityUid, EntityUid)> = corners
            .iter()
            .filter(|b| b.owner == offset.id)
            .filter_map(|b| match b.kind {
                BindingKind::TangentAt { a, b, .. } => Some(pair(a, b)),
                _ => None,
            })
            .collect();
        let results = &offset.results;
        let arcs_touch = |i: usize| {
            let j = (i + 1) % n;
            round(&index, results[i])
                && round(&index, results[j])
                && bound.contains(&pair(results[i], results[j]))
        };
        // (Two curves share both their ends only where they close a chain
        // of two, which has no tangent corners.)
        let closed = n > 2 && shared_end(&index, results[n - 1], results[0]).is_some();
        // A closed chain of arcs alone has one family of offsets: its
        // corners pass the radius all the way round, so one arc's own
        // length holds them all, from it round to the arc before it.
        let order: Vec<usize> = if closed {
            match (0..n).find(|&i| !arcs_touch(i)) {
                Some(k) => (1..=n).map(|t| (k + t) % n).collect(),
                None => match (0..n).find(|&i| held[i]) {
                    Some(k) => (0..n - 1).map(|t| (k + t) % n).collect(),
                    None => Vec::new(),
                },
            }
        } else {
            (0..n - 1).collect()
        };
        for i in order {
            let j = (i + 1) % n;
            if arcs_touch(i) && held[i] {
                if let Some(length) = helpers[j].as_ref().and_then(|h| h.length) {
                    left_out.insert(length);
                }
                held[j] = true;
            }
        }
        // The dimension that holds each result at the distance by itself:
        // a line's distance from its source, an arc's (or circle's) helper
        // length.
        let own_dims: Vec<Option<ConstraintUid>> = (0..n)
            .map(|k| match kind(results[k]) {
                Some(EntityKind::Line { .. }) => {
                    distances.get(&pair(sources[k], results[k])).copied()
                }
                _ => helpers[k].as_ref().and_then(|h| h.length),
            })
            .collect();
        // Corners: Round (mitcad#1774): the curve after each corner arc is
        // placed by the arc (about the source's corner, its radius that of
        // the curve before through their tangency), so its own dimension is
        // left out: a line's distance, an arc's helper length (mitcad#1786:
        // the arc's circle then goes through the arc's end, where it touches
        // the corner arc); held at its distance too, the arc's ends met each
        // line at a double point. An outline whose every result is so placed
        // keeps its first one's below.
        for corner in &offset.corners {
            let Some((start, end)) = kind(corner.arc).and_then(|k| k.ends()) else {
                continue;
            };
            let before = results.get(corner.join as usize).copied();
            let after = results.iter().position(|r| {
                Some(*r) != before
                    && kind(*r).and_then(|k| k.ends()).is_some_and(|(s, e)| {
                        [start, end].contains(&s) || [start, end].contains(&e)
                    })
            });
            if let Some(k) = after.and_then(|after| own_dims[after]) {
                left_out.insert(k);
            }
        }
        // Lines placed by the circles they touch.
        for (&source, &result) in sources.iter().zip(results) {
            if !matches!(kind(result), Some(EntityKind::Line { .. })) {
                continue;
            }
            let touching = results
                .iter()
                .zip(&held)
                .filter(|&(&other, &h)| {
                    h && round(&index, other) && bound.contains(&pair(result, other))
                })
                .count();
            let key = pair(source, result);
            if touching >= 1
                && let Some(&k) = distances.get(&key)
            {
                left_out.insert(k);
            }
            if touching >= 2
                && let Some(&k) = parallels.get(&key)
            {
                left_out.insert(k);
            }
        }
        // An outline whose every result is placed by its neighbour through a
        // round corner or a tangent one (a closed chain rounded at every
        // corner, mitcad#1774, or rounded and tangent all round,
        // mitcad#1786) would hold no distance at all: its first result keeps
        // its own dimension, and the loop of tangencies that closes on it is
        // the offset's own (`Extra::restating`).
        if !offset.corners.is_empty() {
            let outlines: Vec<Vec<usize>> = if offset.outlines.is_empty() {
                vec![(0..n).collect()]
            } else {
                offset
                    .outlines
                    .iter()
                    .map(|o| {
                        o.iter()
                            .filter_map(|r| results.iter().position(|x| x == r))
                            .collect()
                    })
                    .collect()
            };
            for outline in outlines {
                let held_by_own = outline
                    .iter()
                    .any(|&k| own_dims[k].is_some_and(|c| !left_out.contains(&c)));
                if !held_by_own && let Some(c) = outline.iter().find_map(|&k| own_dims[k]) {
                    left_out.remove(&c);
                }
            }
        }
        // Helpers held in place.
        for (h, &source) in helpers.iter().zip(&sources) {
            let Some(h) = h else { continue };
            // An end of its arc source stays where the arc ends
            // (mitcad#5704): held at the arc's middle as well, the arc
            // would shrink to nothing; the helper turns with that end.
            let Some(held_on_source) = h.held_on_source else {
                continue;
            };
            let own = 1 + usize::from(h.length.is_some());
            if used(Ref::Curve(h.line)) != own
                || used(Ref::Point(h.on_source)) != 1
                || used(Ref::Point(h.on_result)) != 1
            {
                continue;
            }
            let anchor = match kind(source) {
                Some(EntityKind::Arc { .. }) => {
                    left_out.insert(held_on_source);
                    BindingKind::Midpoint {
                        point: h.on_source,
                        curve: source,
                    }
                }
                Some(EntityKind::Circle { .. }) => BindingKind::HorizontalPoints {
                    a: h.center,
                    b: h.on_source,
                },
                _ => continue,
            };
            bindings.push(Binding {
                owner: offset.id,
                kind: anchor,
            });
        }
    }
    (bindings, left_out)
}

/// The constraints and dimensions an offset made by constraints holds its
/// results with (`modify.rs`): each line's parallel and distance to its
/// source, each helper's point-on-curve constraints and length; the
/// offset's own id for its tangent corners and helper anchors (mitcad#1171:
/// a warning about redundant constraints names the offset they come from).
pub fn constraints_of<P>(
    offset: &SketchOffset<ParamId>,
    entities: &[Entity],
    constraints: &[super::Constraint],
    dimensions: &[super::Dimension<P>],
) -> BTreeSet<ConstraintUid> {
    let index = EntityIndex::new(entities);
    let pairs: BTreeSet<(EntityUid, EntityUid)> = offset
        .pairs()
        .into_iter()
        .flat_map(|(s, r)| [(s, r), (r, s)])
        .collect();
    let ends: BTreeSet<EntityUid> = offset
        .helpers
        .iter()
        .filter_map(|h| index.get(*h)?.kind.ends())
        .flat_map(|(a, b)| [a, b])
        .collect();
    let mut out: BTreeSet<ConstraintUid> = constraints
        .iter()
        .filter(|c| match c.kind {
            ConstraintKind::Parallel { a, b } => pairs.contains(&(a, b)),
            ConstraintKind::Coincident {
                point: Ref::Point(point),
                entity: Ref::Curve(curve),
            } => {
                offset.helpers.contains(&curve)
                    || (ends.contains(&point)
                        && (offset.curves.contains(&curve) || offset.results.contains(&curve)))
            }
            _ => false,
        })
        .map(|c| c.id)
        .collect();
    out.extend(
        dimensions
            .iter()
            .filter(|d| match d.kind {
                DimensionKind::LineDistance { a, b } => pairs.contains(&(a, b)),
                DimensionKind::Length { line } => offset.helpers.contains(&line),
                _ => false,
            })
            .map(|d| d.id),
    );
    out.insert(offset.id);
    out
}

/// The source curves of an offset that vanish at the signed distance `d`
/// with the sources' geometry `curves` (mitcad#1234), or None when that
/// cannot be told (a result the user deleted, a chain that does not offset
/// now: the solve says why). An error where an offset made by constraints
/// has no right outline at the distance (mitcad#8031): its curves would
/// solve to one that is turned over. Of an offset whose user deleted a
/// result that is told only where nothing at all is left.
fn vanishing_at(
    offset: &SketchOffset<ParamId>,
    entities: &[Entity],
    curves: &std::collections::BTreeMap<EntityUid, Curve2>,
    d: f64,
) -> Result<Option<Vec<EntityUid>>, String> {
    let whole = offset.whole();
    if !whole && offset.derived {
        return Ok(None);
    }
    let index = EntityIndex::new(entities);
    // A chain joined at coincident ends rather than shared points (an
    // import's offset of an offset) runs as its ends meet, as `seed` takes
    // it.
    let joined = offset.curves.windows(2).all(|w| {
        offset
            .source_ends(&index, w[0])
            .zip(offset.source_ends(&index, w[1]))
            .is_some_and(|((a, b), (c, d))| a == c || a == d || b == c || b == d)
    });
    let (chain, closed) = if joined {
        match sources(offset, &index, curves) {
            Ok(found) => found,
            Err(_) => return Ok(None),
        }
    } else {
        let listed: Option<Vec<(Curve2, bool)>> = offset
            .curves
            .iter()
            .map(|id| curves.get(id).map(|c| (c.clone(), true)))
            .collect();
        match listed {
            Some(listed) => joined_by_ends(&listed),
            None => return Ok(None),
        }
    };
    let dropped = if offset.derived {
        match compute_derived(&chain, d, closed, None, offset.sharp, &offset.namer()) {
            Ok(computed) => computed.dropped,
            Err(_) => return Ok(None),
        }
    } else if chain.len() > 1 {
        match exact_vanishing(&chain, d, closed, !offset.round, &offset.namer()) {
            Ok(vanishing) => vanishing.dropped,
            Err(refused) if whole || refused.nothing_left => return Err(refused_text(&refused)),
            Err(_) => return Ok(None),
        }
    } else {
        Vec::new()
    };
    Ok(whole.then(|| dropped.iter().map(|i| offset.curves[*i]).collect()))
}

/// Whether an offset of `def` no longer has the curves that vanish at its
/// distance, with the geometry `solved` (mitcad#1234): a parameter set
/// outside the sketch, or a linked projection that followed its source; or
/// has no right outline at it (mitcad#8031).
/// `value` gives a parameter's value.
pub fn stale_in(
    def: &crate::def::SketchDef,
    solved: &Solved,
    value: &mut dyn FnMut(ParamId) -> Option<f64>,
) -> bool {
    def.offsets.iter().any(|o| {
        let Some(d) = value(o.distance) else {
            return false;
        };
        let d = if o.left { -d } else { d };
        match vanishing_at(o, &def.entities, &solved.curves, d) {
            Ok(now) => now.is_some_and(|now| now != o.dropped),
            Err(_) => true,
        }
    })
}

/// A sketch whose offsets an evaluation made again (mitcad#1234): the
/// definition with them, its solution, and what an edit would have said.
#[derive(Debug)]
pub struct Retrimmed {
    pub def: crate::def::SketchDef,
    pub solved: Solved,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
}

/// Makes again, as an edit of the sketch does
/// ([`SketchEdit::settle_offsets`]), the offsets of `def` whose curves that
/// vanish at their distances changed outside the sketch: a parameter set
/// elsewhere, a linked projection that followed its source (mitcad#1234).
/// The results of source curves kept before and after keep their ids, so
/// the profile regions and the features that name them keep working. The
/// evaluation shows this definition; the stored one keeps the offsets as the
/// last edit made them until the sketch is edited, which starts from this
/// one. `solved` is the evaluation's solve of `def` when it solved, else the
/// sources are solved without the offsets' curves; `params` are the values
/// it used (copied: nothing is made in them). `space` is where the sketch
/// lies, for the places of an error. None when no offset is to be made
/// again, or it cannot be and the evaluation's own error stands. An error
/// where an offset has no right outline at its distance (mitcad#8031), or
/// where the sketch solved and an offset of it cannot be made again: its
/// curves as solved are no right outline.
pub fn retrim_for_evaluation(
    def: &crate::def::SketchDef,
    params: &crate::parameters::Parameters,
    owner: crate::ids::FeatureUid,
    solved: Option<&Solved>,
    point_aliases: std::sync::Arc<crate::OffsetPointAliases>,
    space: (
        crate::profile::SketchFrame,
        Option<std::sync::Arc<mitcad_model_base::developed::Development>>,
    ),
) -> Result<Option<Retrimmed>, String> {
    if def.offsets.is_empty() {
        return Ok(None);
    }
    let mut params = params.clone();
    let mut edit = SketchEdit::new(def.clone(), &mut params, owner, "");
    edit.set_offset_point_aliases(point_aliases);
    edit.set_space(space.0, space.1);
    let sources = match solved {
        Some(solved) => solved.clone(),
        None => match edit
            .sources_solved(false)
            .or_else(|_| edit.sources_solved(true))
        {
            Ok(solved) => solved,
            Err(_) => return Ok(None),
        },
    };
    if solved.is_none() {
        edit.stale_offsets(&sources)?;
    }
    match edit.retrim_offsets(&sources) {
        Ok(true) => {}
        Ok(false) => return Ok(None),
        Err(error) if solved.is_some() => return Err(error),
        Err(_) => return Ok(None),
    }
    if edit.refit_offsets(&sources).is_err() {
        return Ok(None);
    }
    let Ok(solved) = edit.solved() else {
        return Ok(None);
    };
    let mut def = edit.def;
    solved.store(&mut def.entities);
    Ok(Some(Retrimmed {
        def,
        solved,
        warnings: edit.report.warnings,
        notes: edit.report.notes,
    }))
}

/// Whether every entity `refs` names is in the sketch.
fn all_exist(def: &crate::def::SketchDef, refs: &[Ref]) -> bool {
    refs.iter().all(|r| def.entity(r.uid()).is_some())
}

/// The end point two curves share.
fn shared_end(index: &EntityIndex<'_>, a: EntityUid, b: EntityUid) -> Option<EntityUid> {
    let (a0, a1) = index.get(a)?.kind.ends()?;
    let (b0, b1) = index.get(b)?.kind.ends()?;
    [a0, a1].into_iter().find(|p| *p == b0 || *p == b1)
}

/// Whether a curve is fixed (a projected edge).
fn fixed(index: &EntityIndex<'_>, id: EntityUid) -> bool {
    index.get(id).is_some_and(|e| e.fixed)
}

/// Whether a curve is an arc or a circle.
fn round(index: &EntityIndex<'_>, id: EntityUid) -> bool {
    matches!(
        index.get(id).map(|e| &e.kind),
        Some(EntityKind::Arc { .. } | EntityKind::Circle { .. })
    )
}

/// Whether a line and an arc, or two arcs, touch at their shared point `at`:
/// the line runs along the circle's tangent there, or the two centres lie on
/// one line with it, within the angle at which a line [`TOUCH`]es a circle
/// (the square root of twice that, relative to the radius).
fn touch_at(index: &EntityIndex<'_>, a: EntityUid, b: EntityUid, at: EntityUid) -> bool {
    let point = |id: EntityUid| index.point(id);
    // An arc's centre, when its ends lie on one circle (fixed geometry that
    // contradicts itself, a projection followed past where its curves still
    // meet, is no corner to hold: the solve says what contradicts).
    let circle = |id: EntityUid| match index.get(id).map(|e| &e.kind) {
        Some(EntityKind::Arc { center, start, end }) => {
            let (c, s, e) = (point(*center)?, point(*start)?, point(*end)?);
            let (rs, re) = (norm(sub(s, c)), norm(sub(e, c)));
            ((rs - re).abs() <= TOUCH * rs.max(1.0)).then_some(c)
        }
        _ => None,
    };
    let line = |id: EntityUid| match index.get(id).map(|e| &e.kind) {
        Some(EntityKind::Line { start, end, .. }) => point(*start).zip(point(*end)),
        _ => None,
    };
    let Some(p) = point(at) else {
        return false;
    };
    // The sine of the angle the curves meet at, against the tangent's for
    // the smaller radius.
    let within = |sine: f64, r: f64| r > 0.0 && sine.abs() <= (2.0 * TOUCH * r.max(1.0) / r).sqrt();
    match (line(a).or(line(b)), circle(a), circle(b)) {
        (Some((s, e)), Some(c), None) | (Some((s, e)), None, Some(c)) => {
            let (u, v) = (sub(e, s), sub(p, c));
            let (lu, lv) = (norm(u), norm(v));
            lu > 0.0 && within(dot(u, v) / (lu * lv), lv)
        }
        // Two arcs of one circle (centres within rounding of each other,
        // mitcad#709) are no corner that touching holds.
        (None, Some(c1), Some(c2)) => {
            let (v1, v2) = (sub(p, c1), sub(p, c2));
            let (l1, l2) = (norm(v1), norm(v2));
            l1 > 0.0
                && l2 > 0.0
                && norm(sub(c2, c1)) > TOUCH * (l1 + l2).max(1.0)
                && within(cross(v1, v2) / (l1 * l2), l1.min(l2))
        }
        _ => false,
    }
}

/// A chain's curves (in its order) each running towards the next where
/// their ends meet, and whether the last meets the first: for a chain whose
/// curves meet at coincident ends, not shared points.
fn joined_by_ends(chain: &[(Curve2, bool)]) -> (Vec<(Curve2, bool)>, bool) {
    let ends = |c: &Curve2| {
        let (lo, hi) = c.domain();
        (c.eval(lo)[0], c.eval(hi)[0])
    };
    let near = |p: P2, c: &Curve2| {
        let (a, b) = ends(c);
        dist(p, a).min(dist(p, b))
    };
    let n = chain.len();
    let mut out = Vec::with_capacity(n);
    for (i, (curve, forward)) in chain.iter().enumerate() {
        let (start, end) = ends(curve);
        let forward = if n < 2 {
            *forward
        } else if i + 1 < n {
            let next = &chain[i + 1].0;
            near(end, next) <= near(start, next)
        } else {
            let previous = &chain[i - 1].0;
            near(start, previous) <= near(end, previous)
        };
        out.push((curve.clone(), forward));
    }
    let closed = n > 1 && {
        let size = chain
            .iter()
            .map(|(c, _)| {
                let (lo, hi) = c.bounds();
                dist(lo, hi)
            })
            .fold(1.0, f64::max);
        let (first, last) = (&out[0], &out[n - 1]);
        let start = if first.1 {
            ends(&first.0).0
        } else {
            ends(&first.0).1
        };
        let finish = if last.1 {
            ends(&last.0).1
        } else {
            ends(&last.0).0
        };
        dist(start, finish) <= (1e-6 * size).max(TOLERANCE)
    };
    (out, closed)
}

/// The joins as the offset was made, between the curves that have a result
/// (mitcad#1234): round where it has a corner arc, else shared where the
/// offsets of the two curves meet at their shared point, by the very test
/// that made the join ([`join_kind`], mitcad#1314: a near-smooth corner
/// judged by its angle alone was trimmed here although it was shared when
/// made), else trimmed (always across a curve that vanished). `d` is the
/// signed distance the offset is computed with.
fn stored_joins(
    offset: &SketchOffset<ParamId>,
    chain: &[(Curve2, bool)],
    closed: bool,
    d: f64,
) -> Vec<Join> {
    let n = chain.len();
    let dropped = offset.dropped_indices();
    let kept: Vec<usize> = (0..n).filter(|i| !dropped.contains(i)).collect();
    let pieces = pieces_of(chain, d);
    let size = chain_size(&pieces);
    // Along the results' links (mitcad#1244: across a split).
    offset
        .links(closed)
        .into_iter()
        .enumerate()
        .filter_map(|(j, after)| Some((j, after?)))
        .filter(|&(j, after)| j < kept.len() && after < kept.len())
        .map(|(j, after)| {
            if offset.corners.iter().any(|c| c.join as usize == j) {
                return Join::Round;
            }
            let (i, k) = (kept[j], kept[after]);
            if (i + 1) % n != k {
                return Join::Trim;
            }
            if join_kind(&pieces[i], &pieces[k], d, size) == Join::Shared {
                Join::Shared
            } else {
                Join::Trim
            }
        })
        .collect()
}

/// An offset taken out of the sketch to be made again
/// ([`SketchEdit::remake_offset`]): its record, each source curve with
/// whether it ran from its start to its end along the chain, the points of
/// each curve it made in their order, the user's constraints and
/// dimensions on those, and the construction flags of its results and
/// corner arcs (mitcad#3835).
struct TornDown {
    offset: SketchOffset<ParamId>,
    forward: Vec<(EntityUid, bool)>,
    points: Vec<(EntityUid, Vec<EntityUid>)>,
    constraints: Vec<super::Constraint>,
    dimensions: Vec<super::Dimension<ParamId>>,
    flags: super::offset_construction::MadeFlags,
    /// The construction flag of each curve it made, and whether all of
    /// them had it (mitcad#3860): a curve made again with its id keeps its
    /// own, a new one (a corner arc) gets the whole offset's.
    construction: (BTreeMap<EntityUid, bool>, bool),
}

/// An offset made again: its record before and after.
type Remade = (SketchOffset<ParamId>, SketchOffset<ParamId>);

/// The curves an offset made: its results, corner arcs and helpers.
fn made_and_helpers(offset: &SketchOffset<ParamId>) -> Vec<EntityUid> {
    let mut made = offset.made();
    made.extend(offset.helpers.iter().copied());
    made
}

/// The curves an offset of offsets' results takes after those were made
/// again (mitcad#1244, `remade` in order), and the results it took that
/// vanished. It keeps its other curves and the results kept; the result of
/// a curve whose offset now runs on along another's becomes that one's;
/// an offset of all of an offset's results takes all of its new ones,
/// those that came back too. A derived offset's round corner becomes the
/// one after the result of the same source curve (mitcad#6368).
fn carried(curves: &[EntityUid], remade: &[Remade]) -> (Vec<EntityUid>, Vec<EntityUid>) {
    let mut out: Vec<EntityUid> = curves.to_vec();
    let mut lost = Vec::new();
    for (old, new) in remade {
        let gone: BTreeSet<EntityUid> = made_and_helpers(old).into_iter().collect();
        if !out.iter().any(|c| gone.contains(c)) {
            continue;
        }
        let whole = old.made().iter().all(|c| out.contains(c));
        let before = old.pairs();
        let after: BTreeMap<EntityUid, EntityUid> = new.pairs().into_iter().collect();
        let into = |s: EntityUid| {
            new.merged
                .iter()
                .find(|m| m.curve == s)
                .map_or(s, |m| m.into)
        };
        // The source curve before each round corner, by its arc.
        let round = |o: &SketchOffset<ParamId>| -> Vec<(EntityUid, EntityUid)> {
            let pairs = o.pairs();
            o.corners
                .iter()
                .filter(|_| o.derived)
                .filter_map(|c| Some((pairs.get(c.join as usize)?.0, c.arc)))
                .collect()
        };
        let (rounds, now_round) = (round(old), round(new));
        let corner = |c: EntityUid| {
            let (s, _) = rounds.iter().find(|(_, arc)| *arc == c)?;
            Some(now_round.iter().find(|(t, _)| t == s)?.1)
        };
        let mut taken: Vec<EntityUid> = Vec::new();
        for c in &out {
            let took = if !gone.contains(c) {
                Some(*c)
            } else if whole {
                continue;
            } else {
                before
                    .iter()
                    .find(|(_, r)| r == c)
                    .and_then(|(s, _)| after.get(&into(*s)).copied())
                    .or_else(|| corner(*c))
            };
            match took {
                Some(r) if !taken.contains(&r) => taken.push(r),
                Some(_) => {}
                None => lost.push(*c),
            }
        }
        if whole {
            for r in new.made() {
                if !taken.contains(&r) {
                    taken.push(r);
                }
            }
        }
        out = taken;
    }
    (out, lost)
}

impl SketchEdit<'_> {
    /// The derived offset of a chain with ellipses or splines (see the
    /// module). `curves` are in chain order with their directions; `sharp`:
    /// its outer corners sharp ([`SketchOffset::sharp`]).
    pub(crate) fn derived_offset(
        &mut self,
        chain: &[(EntityUid, bool)],
        closed: bool,
        distance: &ValueInput,
        d: f64,
        sharp: bool,
    ) -> Result<(ConstraintUid, Vec<EntityUid>), String> {
        let solved = self.offset_solve()?;
        let mut sources = Vec::new();
        for (id, forward) in chain {
            let c = solved
                .curves
                .get(id)
                .cloned()
                .ok_or("a curve without geometry")?;
            sources.push((c, *forward));
        }
        let name = |i: usize| format!("c{}", chain[i].0.0);
        let computed = compute_derived(&sources, d, closed, None, sharp, &name)
            .map_err(|e| self.outlined(&e, sources.iter().map(|(c, _)| c)))?;
        // The curves that do not vanish (mitcad#1234).
        let kept: Vec<(EntityUid, bool)> = chain
            .iter()
            .enumerate()
            .filter(|(i, _)| !computed.dropped.contains(i))
            .map(|(_, c)| *c)
            .collect();
        let dropped: Vec<EntityUid> = computed.dropped.iter().map(|i| chain[*i].0).collect();
        let n = computed.made.len();
        // Curve ids first (results, then corner arcs), so that names do not
        // depend on how many points the splines take.
        let ids = self.result_ids(&kept);
        let arc_ids = self.ids(computed.corners.len());
        // Points: shared at smooth and trimmed joins, own at round corners.
        let mut starts: Vec<Option<EntityUid>> = vec![None; n];
        let mut ends: Vec<Option<EntityUid>> = vec![None; n];
        for (&(j, next), join) in linked(&computed.next).iter().zip(&computed.joins) {
            if *join != Join::Round {
                let p = self.add_point(computed.ends[j].1);
                ends[j] = Some(p);
                starts[next] = Some(p);
            }
        }
        let mut corner_points: Vec<(usize, EntityUid, EntityUid)> = Vec::new();
        for (j, _) in &computed.corners {
            let Some(next) = computed.next[*j] else {
                continue;
            };
            let a = self.add_point(computed.ends[*j].1);
            let b = self.add_point(computed.ends[next].0);
            ends[*j] = Some(a);
            starts[next] = Some(b);
            corner_points.push((*j, a, b));
        }
        let single_closed = sources.len() == 1 && sources[0].0.is_closed();
        for i in 0..n {
            if matches!(computed.made[i], Made::Circle { .. }) {
                continue;
            }
            if starts[i].is_none() {
                starts[i] = Some(self.add_point(computed.ends[i].0));
            }
            if ends[i].is_none() {
                ends[i] = Some(if single_closed {
                    starts[i].expect("made above")
                } else {
                    self.add_point(computed.ends[i].1)
                });
            }
        }
        for (i, m) in computed.made.iter().enumerate() {
            let (s, e) = (starts[i], ends[i]);
            let kind = match m {
                Made::Line(..) => EntityKind::Line {
                    start: s.expect("a start"),
                    end: e.expect("an end"),
                    centerline: false,
                },
                Made::Arc { center, .. } => {
                    let c = self.add_point(*center);
                    // Arcs run counter-clockwise; a backward piece's chain
                    // end is its start.
                    let (s, e) = if kept[i].1 { (s, e) } else { (e, s) };
                    EntityKind::Arc {
                        center: c,
                        start: s.expect("a start"),
                        end: e.expect("an end"),
                    }
                }
                Made::Circle { center, radius } => EntityKind::Circle {
                    center: self.add_point(*center),
                    radius: *radius,
                    start: 0.0,
                },
                Made::Spline { knots, control } => {
                    let last = control.len() - 1;
                    let mut ids = Vec::with_capacity(control.len());
                    for (k, p) in control.iter().enumerate() {
                        ids.push(match k {
                            0 => s.expect("a start"),
                            k if k == last => e.expect("an end"),
                            _ => self.add_point(*p),
                        });
                    }
                    EntityKind::Spline {
                        degree: 3,
                        control: ids,
                        weights: Vec::new(),
                        knots: spline_nurbs(knots, control).knots,
                    }
                }
            };
            self.push(Entity::new(ids[i], kind));
        }
        let mut corners = Vec::new();
        for (((j, made), (_, a, b)), arc) in
            computed.corners.iter().zip(&corner_points).zip(arc_ids)
        {
            let Made::Arc { center, start, .. } = made else {
                continue;
            };
            let c = self.add_point(*center);
            // `a` ends the curve before the corner, `b` starts the next.
            let at_a = self.at(*a)?;
            let (s, e) = if dist(at_a, *start) < dist(self.at(*b)?, *start) {
                (*a, *b)
            } else {
                (*b, *a)
            };
            self.push(Entity::new(
                arc,
                EntityKind::Arc {
                    center: c,
                    start: s,
                    end: e,
                },
            ));
            corners.push(OffsetCorner {
                join: *j as u32,
                arc,
            });
        }
        let id = self.constraint_id();
        let param = self.offset_param(id, distance, None)?;
        let merged: Vec<OffsetMerge> = computed
            .merged
            .iter()
            .map(|&(curve, into)| OffsetMerge {
                curve: chain[curve].0,
                into: chain[into].0,
            })
            .collect();
        let (outlines, open) = outlines_of(&computed.next, &ids, closed);
        let small: Vec<EntityUid> = computed.left.iter().map(|i| chain[*i].0).collect();
        self.note_trimmed(&dropped, &merged, &small, outlines.len());
        self.def.offsets.push(SketchOffset {
            id,
            curves: chain.iter().map(|(c, _)| *c).collect(),
            distance: param,
            left: d < 0.0,
            results: ids.clone(),
            dropped,
            merged,
            outlines,
            ends: open,
            corners,
            helpers: Vec::new(),
            derived: true,
            round: false,
            sharp,
            shifts: Vec::new(),
            pair: None,
            symmetric: false,
            keep_construction: false,
            point_aliases: self.offset_point_aliases.clone(),
        });
        self.report.constraints.push(id);
        Ok((id, ids))
    }

    /// Notes what of an offset's chain is left out (mitcad#1234,
    /// mitcad#1244): the curves that vanish, those whose offset runs on
    /// along another's (`c13's offset runs on along c1's at this distance`),
    /// those left out as a part too small for the distance (mitcad#1246:
    /// `the offset leaves out c5, a part too small for this distance`) and
    /// the number of outlines it falls into when more than one.
    pub(crate) fn note_trimmed(
        &mut self,
        dropped: &[EntityUid],
        merged: &[OffsetMerge],
        left: &[EntityUid],
        outlines: usize,
    ) {
        let vanished: Vec<EntityUid> = dropped
            .iter()
            .copied()
            .filter(|c| !merged.iter().any(|m| m.curve == *c) && !left.contains(c))
            .collect();
        self.note_vanished(&vanished);
        for m in merged {
            self.report.notes.push(crate::said(
                "a curve's offset runs on along its neighbor's at this distance",
                format!(
                    "c{}'s offset runs on along c{}'s at this distance",
                    m.curve.0, m.into.0
                ),
            ));
        }
        if !left.is_empty() {
            let names: Vec<String> = left.iter().map(|c| format!("c{}", c.0)).collect();
            let part = if names.len() == 1 {
                "a part too small for this distance".to_owned()
            } else {
                format!("{} parts too small for this distance", names.len())
            };
            self.report.notes.push(crate::said(
                format!("the offset leaves out {part}"),
                format!(
                    "the offset leaves out {}, a part too small for this distance",
                    listed(&names)
                ),
            ));
        }
        if outlines > 1 {
            self.report.notes.push(format!(
                "the offset falls into {outlines} outlines at this distance"
            ));
        }
    }

    /// Ids for the results of source curves in chain order: the one a
    /// curve had before an offset is made again (mitcad#1234), else a new
    /// one.
    pub(crate) fn result_ids(&mut self, sources: &[(EntityUid, bool)]) -> Vec<EntityUid> {
        sources
            .iter()
            .map(|(source, _)| {
                let reused = self.reuse_results.get(source).copied();
                reused.unwrap_or_else(|| self.id())
            })
            .collect()
    }

    /// Says which curves of a chain vanish at the offset's distance
    /// (mitcad#1234), as a note: "corner arcs c4 and c7 vanish at this
    /// distance".
    pub(crate) fn note_vanished(&mut self, dropped: &[EntityUid]) {
        if dropped.is_empty() {
            return;
        }
        let kind = |id: &EntityUid| self.def.entity(*id).map(|e| e.kind.type_name());
        let what = if dropped.iter().all(|c| kind(c) == Some("arc")) {
            "corner arc"
        } else if dropped.iter().all(|c| kind(c) == Some("line")) {
            "line"
        } else {
            "curve"
        };
        let names: Vec<String> = dropped.iter().map(|c| format!("c{}", c.0)).collect();
        // Whole messages for each kind and number (mitcad#1284: no plural
        // ending put on a value), in plain words with the names as agent
        // detail (mitcad#1612).
        let one = names.len() == 1;
        let plain = match (what, one) {
            ("corner arc", true) => "a corner arc vanishes at this distance".to_owned(),
            ("corner arc", false) => format!("{} corner arcs vanish at this distance", names.len()),
            ("line", true) => "a line vanishes at this distance".to_owned(),
            ("line", false) => format!("{} lines vanish at this distance", names.len()),
            (_, true) => "a curve vanishes at this distance".to_owned(),
            (_, false) => format!("{} curves vanish at this distance", names.len()),
        };
        let named = match (what, one) {
            ("corner arc", true) => format!("corner arc {} vanishes at this distance", names[0]),
            ("corner arc", false) => {
                format!("corner arcs {} vanish at this distance", listed(&names))
            }
            ("line", true) => format!("line {} vanishes at this distance", names[0]),
            ("line", false) => format!("lines {} vanish at this distance", listed(&names)),
            (_, true) => format!("curve {} vanishes at this distance", names[0]),
            (_, false) => format!("curves {} vanish at this distance", listed(&names)),
        };
        let note = crate::said(plain, named);
        self.report.notes.push(note);
    }

    /// The parameter of an offset's distance (its magnitude).
    pub(crate) fn offset_param(
        &mut self,
        id: ConstraintUid,
        distance: &ValueInput,
        old: Option<ParamId>,
    ) -> Result<ParamId, String> {
        let value = match distance {
            ValueInput::Number(v) => ValueInput::Number(v.abs()),
            other => other.clone(),
        };
        let slot = format!("offsets[{id}].distance");
        let comment = format!("{} offset", self.owner_name());
        let owner = self.owner();
        let (param, created) =
            resolve_value(self.params, &slot, &value, owner, &comment, old.as_ref())
                .map_err(|e| e.to_string())?;
        self.report.parameters.extend(created);
        Ok(param)
    }

    /// Finds an exact offset's distance dimensions from its curve pairs.
    /// Older designs have the same structure, without stored dimension ids.
    fn offset_dimensions(&self, offset: &SketchOffset<ParamId>) -> BTreeSet<ConstraintUid> {
        let on = |point, curve| {
            self.def
                .constraints
                .iter()
                .any(|c| c.kind == ConstraintKind::coincident(point, Ref::Curve(curve)))
        };
        self.def
            .dimensions
            .iter()
            .filter(|d| {
                offset.pairs().into_iter().any(|(a, b)| match d.kind {
                    DimensionKind::LineDistance { a: x, b: y } => {
                        (x == a && y == b) || (x == b && y == a)
                    }
                    DimensionKind::Length { line } => {
                        let Some(e) = self.def.entity(line) else {
                            return false;
                        };
                        let EntityKind::Line { start, end, .. } = e.kind else {
                            return false;
                        };
                        let Some(
                            EntityKind::Arc { center, .. } | EntityKind::Circle { center, .. },
                        ) = self.def.entity(a).map(|e| &e.kind)
                        else {
                            return false;
                        };
                        on(*center, line)
                            && ((on(start, a) && on(end, b)) || (on(end, a) && on(start, b)))
                    }
                    _ => false,
                })
            })
            .map(|d| d.id)
            .collect()
    }

    /// Changes an offset's distance (a number or an expression sets its
    /// parameter, a name uses that parameter) or side. An offset made by
    /// constraints whose curves that vanish change at the new distance is
    /// made again at once, from where its sources are (mitcad#1234); the
    /// others when the edit finishes ([`SketchEdit::settle_offsets`]).
    pub fn edit_offset(
        &mut self,
        id: ConstraintUid,
        distance: Option<&ValueInput>,
        flip: bool,
    ) -> Result<(), String> {
        self.edit_offset_with(id, distance, flip, true)
    }

    /// [`SketchEdit::edit_offset`]; a number or an expression sets the
    /// offset's own parameter with `shared` (the one it has, also when the
    /// other side of a Symmetric offset uses it), else a new one of its own
    /// (a Symmetric offset made Two Sides, mitcad#3215).
    fn edit_offset_with(
        &mut self,
        id: ConstraintUid,
        distance: Option<&ValueInput>,
        flip: bool,
        shared: bool,
    ) -> Result<(), String> {
        let i = self
            .def
            .offsets
            .iter()
            .position(|o| o.id == id)
            .ok_or_else(|| format!("offset {id} does not exist"))?;
        let offset = self.def.offsets[i].clone();
        if let Some(v) = distance {
            if let ValueInput::Number(n) = v
                && *n < 0.0
            {
                return Err("the offset distance is not negative; flip the side instead".to_owned());
            }
            let old = shared.then_some(offset.distance);
            let param = self.offset_param(id, v, old)?;
            if param != offset.distance && !offset.derived {
                // Other dimensions may deliberately share the old parameter.
                let dimensions = self.offset_dimensions(&offset);
                for d in &mut self.def.dimensions {
                    if dimensions.contains(&d.id) && d.value == Some(offset.distance) {
                        d.value = Some(param);
                    }
                }
            }
            self.def.offsets[i].distance = param;
        }
        if flip {
            // The corners change kind: made again, on the other side.
            return self.remake_offset(id, true, false).map(|_| ());
        }
        if distance.is_some() && !offset.derived {
            // Before the solve: an offset that no longer fits its distance
            // may not solve, or pull a free source out of place.
            let offset = self.def.offsets[i].clone();
            let stale = self
                .stored_sources(&offset)
                // Refused only by the sources as the edit's solve leaves them
                // (settle_offsets).
                .and_then(|curves| self.vanishing(&offset, &curves).ok().flatten())
                .is_some_and(|now| now != offset.dropped);
            if stale {
                self.remake_offset(id, false, true)?;
            }
        }
        Ok(())
    }

    /// Makes an offset's corners round or sharp (mitcad#1774, Edit Offset's
    /// Corners; [`SketchOffset::round`]): the offset is made again with
    /// them, where its sources are, and the user's constraints on its curves
    /// go along (those on a corner arc that goes are removed with a
    /// warning). A derived offset rounds its outer corners anyway, and an
    /// offset whose corners are already so is left as it is.
    /// The other side of a Two Sides or Symmetric offset (mitcad#3215) has
    /// them too.
    pub fn set_offset_corners(&mut self, id: ConstraintUid, round: bool) -> Result<(), String> {
        let other = self.other_side(id);
        self.set_corners_of(id, round)?;
        match other {
            Some(other) => self.set_corners_of(other, round),
            None => Ok(()),
        }
    }

    fn set_corners_of(&mut self, id: ConstraintUid, round: bool) -> Result<(), String> {
        let i = self
            .def
            .offsets
            .iter()
            .position(|o| o.id == id)
            .ok_or_else(|| format!("offset {id} does not exist"))?;
        let offset = &self.def.offsets[i];
        if offset.derived || offset.round == round {
            return Ok(());
        }
        self.def.offsets[i].round = round;
        self.remake_offset(id, false, true).map(|_| ())
    }

    /// The offset on the other side of `id`'s source made with it
    /// (mitcad#3215, [`SketchOffset::pair`]), while it is there.
    pub fn other_side(&self, id: ConstraintUid) -> Option<ConstraintUid> {
        let pair = self.def.offsets.iter().find(|o| o.id == id)?.pair?;
        self.def
            .offsets
            .iter()
            .any(|o| o.id == pair && o.pair == Some(id))
            .then_some(pair)
    }

    /// Unlinks the offsets whose other side is gone (mitcad#3215): its
    /// curves removed, or freed from the source; what is left is an offset
    /// to one side.
    pub(crate) fn unpair_gone(&mut self) {
        let linked: BTreeSet<(ConstraintUid, ConstraintUid)> = self
            .def
            .offsets
            .iter()
            .filter_map(|o| Some((o.id, o.pair?)))
            .collect();
        for o in &mut self.def.offsets {
            if let Some(pair) = o.pair
                && !linked.contains(&(pair, o.id))
            {
                o.pair = None;
                o.symmetric = false;
            }
        }
    }

    /// Removes `other`, the other side of the pair `id` (mitcad#3374, Edit
    /// Offset made One Side): its record and the curves it made, with the
    /// points only they use, as deleting those curves does (an offset of
    /// them goes with them, its curves stay). `id` runs to one side.
    fn remove_other_side(&mut self, id: ConstraintUid, other: ConstraintUid) {
        if let Some(record) = self.def.offsets.iter().find(|o| o.id == other) {
            let made: BTreeSet<EntityUid> = made_and_helpers(record).into_iter().collect();
            let doomed = self.with_their_own_points(&made);
            self.drop_entities(&doomed);
            self.drop_constraints(&BTreeSet::from([other]));
        }
        if let Some(o) = self.def.offsets.iter_mut().find(|o| o.id == id) {
            o.pair = None;
            o.symmetric = false;
        }
    }

    /// Edit Offset of an offset and of the one on the other side of its
    /// source made with it (mitcad#3215, Direction: Two Sides or
    /// Symmetric; an offset to one side as [`SketchEdit::edit_offset`]).
    /// `distance` is `id`'s, `distance2` the other side's (Two Sides);
    /// `direction` Some changes the direction: Symmetric gives the other
    /// side `id`'s parameter, Two Sides a parameter of its own (`distance2`,
    /// or the value it has). The distance of a Symmetric pair is set through
    /// either side and is both sides'; `flip` turns both to the other side.
    ///
    /// The direction also changes between one side and a pair
    /// (mitcad#3374): an offset to one side made Two Sides or Symmetric is
    /// edited as it is and gets its other side as Offset makes it
    /// ([`SketchEdit::add_other_side`]; Two Sides needs `distance2`), and a
    /// pair made One Side keeps `id`, edited, and loses the other side with
    /// its curves.
    pub fn edit_offset_sides(
        &mut self,
        id: ConstraintUid,
        distance: Option<&ValueInput>,
        distance2: Option<&ValueInput>,
        direction: Option<OffsetSides>,
        flip: bool,
    ) -> Result<(), String> {
        let offset = self
            .def
            .offsets
            .iter()
            .find(|o| o.id == id)
            .cloned()
            .ok_or_else(|| format!("offset {id} does not exist"))?;
        let first = |e: String| on_side(false, e);
        let second = |e: String| on_side(true, e);
        let only_two_sides =
            || "distance2 is the other side's distance of two_sides only".to_owned();
        let Some(other) = self.other_side(id) else {
            let symmetric = match direction {
                None if distance2.is_some() => {
                    return Err(crate::said(
                        "the offset runs to one side only: it has no second distance or direction",
                        format!(
                            "offset {id} runs to one side only: it has no second distance or \
                             direction"
                        ),
                    ));
                }
                Some(OffsetSides::OneSide) if distance2.is_some() => return Err(only_two_sides()),
                None | Some(OffsetSides::OneSide) => {
                    return self.edit_offset(id, distance, flip);
                }
                Some(OffsetSides::TwoSides) => false,
                Some(OffsetSides::Symmetric) => true,
            };
            // Made a pair (mitcad#3374): this side as edited, then the other.
            self.edit_offset(id, distance, flip).map_err(first)?;
            return self.add_other_side(id, distance2, symmetric).map(|_| ());
        };
        if direction == Some(OffsetSides::OneSide) {
            // Made One Side (mitcad#3374): this side kept, as edited.
            if distance2.is_some() {
                return Err(only_two_sides());
            }
            self.remove_other_side(id, other);
            return self.edit_offset(id, distance, flip);
        }
        let symmetric = direction.map_or(offset.symmetric, |d| d == OffsetSides::Symmetric);
        if symmetric && distance2.is_some() {
            return Err(
                "a symmetric offset has one distance for both sides; leave out the second"
                    .to_owned(),
            );
        }
        self.edit_offset(id, distance, false).map_err(first)?;
        let param = self
            .def
            .offsets
            .iter()
            .find(|o| o.id == id)
            .map(|o| o.distance)
            .ok_or_else(|| format!("offset {id} does not exist"))?;
        if symmetric {
            // One parameter for both sides.
            let shared = ValueInput::Name(self.params.name(param));
            self.edit_offset(other, Some(&shared), false)
                .map_err(second)?;
        } else if offset.symmetric {
            // Made Two Sides: the other side's own parameter.
            let value = match distance2 {
                Some(v) => v.clone(),
                None => ValueInput::Number(
                    self.params
                        .value(param)
                        .ok_or("the offset's parameter is gone")?,
                ),
            };
            self.edit_offset_with(other, Some(&value), false, false)
                .map_err(second)?;
        } else {
            self.edit_offset(other, distance2, false).map_err(second)?;
        }
        for (i, k) in [(id, other), (other, id)] {
            if let Some(o) = self.def.offsets.iter_mut().find(|o| o.id == i) {
                o.pair = Some(k);
                o.symmetric = symmetric;
            }
        }
        if flip {
            self.edit_offset(id, None, true).map_err(first)?;
            self.edit_offset(other, None, true).map_err(second)?;
        }
        Ok(())
    }

    /// The solve that finishes an edit, with every offset fitted to the
    /// geometry first (mitcad#1234): an offset whose curves that vanish at
    /// its distance are no longer those it has is made again, and derived
    /// offsets fit their spline pieces again ([`SketchEdit::refit_offsets`]).
    /// The sources' geometry comes from the solve itself where it can (one
    /// solve when nothing changes), else from a solve of the sketch without
    /// the offsets' curves: a derived offset that no longer fits refuses the
    /// solve, and so may one made by constraints.
    pub(crate) fn settle_offsets(&mut self) -> Result<Solved, String> {
        if self.def.offsets.is_empty() {
            return self.solved();
        }
        if !self.def.offsets.iter().any(|o| o.derived) {
            return match self.solved() {
                Ok(solved) => {
                    if self.retrim_offsets(&solved)? {
                        self.solved()
                    } else {
                        Ok(solved)
                    }
                }
                Err(error) => {
                    let Ok(sources) = self.sources_solved(true) else {
                        return Err(error);
                    };
                    if self.retrim_offsets(&sources)? {
                        self.solved()
                    } else {
                        Err(error)
                    }
                }
            };
        }
        let sources = match self.sources_solved(false) {
            Ok(solved) => solved,
            Err(error) => self.sources_solved(true).map_err(|_| error)?,
        };
        self.retrim_offsets(&sources)?;
        self.refit_offsets(&sources)?;
        self.solved()
    }

    /// The sketch solved without derived offsets' curves (and with `all`,
    /// without any offset's curves and helpers and what refers to them): the
    /// sources' geometry, which those curves follow.
    fn sources_solved(&mut self, all: bool) -> Result<Solved, String> {
        let mut def = self.def.clone();
        let computed = derived_entities(&def.offsets, &EntityIndex::new(&def.entities));
        let mut gone = {
            let index = EntityIndex::new(&def.entities);
            let mut gone = computed.clone();
            if all {
                for offset in &def.offsets {
                    for curve in offset.made().iter().chain(&offset.helpers) {
                        gone.insert(*curve);
                        if let Some(e) = index.get(*curve) {
                            gone.extend(e.kind.points());
                        }
                    }
                }
            }
            gone
        };
        // Never the points the sources use (an arc result's centre), but for
        // sources that are computed themselves (mitcad#6368).
        for offset in &def.offsets {
            for curve in offset.curves.iter().filter(|c| !computed.contains(c)) {
                if let Some(e) = def.entity(*curve) {
                    for p in e.kind.points() {
                        gone.remove(&p);
                    }
                }
            }
        }
        def.offsets.retain(|o| !all && !o.derived);
        def.entities.retain(|e| !gone.contains(&e.id));
        let touches = |refs: Vec<Ref>| refs.iter().any(|r| gone.contains(&r.uid()));
        def.constraints.retain(|c| !touches(c.kind.refs()));
        def.dimensions.retain(|d| !touches(d.kind.refs()));
        // Solved as the edit's own definition is, whose last solve stays
        // the one kept (mitcad#6627).
        let edited = std::mem::replace(&mut self.def, def);
        let solved = self
            .solve_def(&self.def)
            .map_err(|e| self.refusal(&e, false));
        self.def = edited;
        solved
    }

    /// Makes again each offset whose curves that vanish at its distance are
    /// no longer those it has, by the sources in `solved` (mitcad#1234).
    /// Whether any was. An error where one has no right outline at its
    /// distance (mitcad#8031).
    fn retrim_offsets(&mut self, solved: &Solved) -> Result<bool, String> {
        let completed = self.with_offset_sources(solved);
        let solved = completed.as_ref().unwrap_or(solved);
        let stale = self.stale_offsets(solved)?;
        if stale.is_empty() {
            return Ok(false);
        }
        // Made from these sources: the sketch with another stale offset
        // in it may not solve.
        self.known_sources = Some(solved.clone());
        // An offset of an offset is made again with it (mitcad#1244), and
        // not again from the sources found before.
        let mut done: BTreeSet<ConstraintUid> = BTreeSet::new();
        let remade = stale.iter().try_for_each(|id| {
            if !done.contains(id) {
                done.extend(self.remake_offset(*id, false, true)?);
            }
            Ok::<(), String>(())
        });
        self.known_sources = None;
        remade.map(|()| true)
    }

    /// `solved` with the curves of derived offsets that other offsets are
    /// made of, where it lacks them (mitcad#6368: the sources solved without
    /// the offsets, [`SketchEdit::sources_solved`]); None when it lacks
    /// none. A derived offset that does not fit its sources now is left out:
    /// it is made again, and the offsets of its curves with it
    /// ([`SketchEdit::remake_offset`]).
    fn with_offset_sources(&self, solved: &Solved) -> Option<Solved> {
        let offsets = &self.def.offsets;
        let lacks = |o: &SketchOffset<ParamId>| {
            o.derived
                && o.made().iter().any(|c| {
                    !solved.curves.contains_key(c) && offsets.iter().any(|k| k.curves.contains(c))
                })
        };
        if !offsets.iter().any(lacks) {
            return None;
        }
        let index = EntityIndex::new(&self.def.entities);
        let mut out = solved.clone();
        for offset in offsets.iter().filter(|o| lacks(o)) {
            let Some(d) = self.params.value(offset.distance) else {
                continue;
            };
            let d = if offset.left { -d } else { d };
            if let Ok(computed) = compute_refitted(offset, &index, &out.curves, d) {
                put_made(offset, &computed, &mut out.curves);
            }
        }
        Some(out)
    }

    /// The solve an offset is made from: the sources' geometry while
    /// offsets are made again (mitcad#1234), else the sketch solved now.
    pub(crate) fn offset_solve(&self) -> Result<Solved, String> {
        match &self.known_sources {
            Some(solved) => Ok(solved.clone()),
            None => self.solved(),
        }
    }

    /// The offsets whose curves that vanish at their distance are no longer
    /// those they have, by the sources in `solved`. An error where one has no
    /// right outline at its distance (mitcad#8031).
    fn stale_offsets(&self, solved: &Solved) -> Result<Vec<ConstraintUid>, String> {
        let mut stale = Vec::new();
        for offset in &self.def.offsets {
            match self.vanishing(offset, &solved.curves) {
                Ok(Some(now)) if now != offset.dropped => stale.push(offset.id),
                Ok(_) => {}
                Err(error) => return Err(self.refused_offset(offset, &error, solved)),
            }
        }
        Ok(stale)
    }

    /// Whether an offset is to be made again for the geometry `solved`
    /// (mitcad#1234), or has no right outline there (mitcad#8031).
    pub(crate) fn offsets_stale(&self, solved: &Solved) -> bool {
        !self.def.offsets.is_empty()
            && self
                .stale_offsets(solved)
                .map_or(true, |stale| !stale.is_empty())
    }

    /// The source curves of an offset that vanish at its distance with the
    /// sources' geometry `curves`, None when that cannot be told, an error
    /// when it has no right outline there ([`vanishing_at`]).
    fn vanishing(
        &self,
        offset: &SketchOffset<ParamId>,
        curves: &std::collections::BTreeMap<EntityUid, Curve2>,
    ) -> Result<Option<Vec<EntityUid>>, String> {
        let Some(d) = self.params.value(offset.distance) else {
            return Ok(None);
        };
        let d = if offset.left { -d } else { d };
        vanishing_at(offset, &self.def.entities, curves, d)
    }

    /// The failure `error` of an offset with its outline, the source curves
    /// `chain`, as its places (mitcad#8031), painted while the pointer is
    /// over the message: straight pieces, an arc's (and on a curved face a
    /// line's too) short enough to look like it.
    pub(crate) fn outlined<'c>(
        &self,
        error: &str,
        chain: impl IntoIterator<Item = &'c Curve2>,
    ) -> String {
        let curved = self.on_curved_face();
        let mut places = Vec::new();
        for curve in chain {
            let (t0, t1) = curve.domain();
            let steps: u32 = match curve {
                Curve2::Line { .. } if !curved => 1,
                Curve2::Line { .. } => 8,
                _ => 24,
            };
            let at = |k: u32| {
                self.space_point(curve.point(t0 + (t1 - t0) * f64::from(k) / f64::from(steps)))
            };
            places.extend(
                (0..steps)
                    .map(|k| mitcad_model_base::notice::NoticePlace::segment(at(k), at(k + 1))),
            );
        }
        mitcad_model_base::notice::FeatureError::from_text(error)
            .with_places(places)
            .text()
    }

    /// The refusal `error` of `offset` ([`SketchEdit::vanishing`]), with its
    /// source outline in `solved` as its places and, of a pair, its side.
    fn refused_offset(
        &self,
        offset: &SketchOffset<ParamId>,
        error: &str,
        solved: &Solved,
    ) -> String {
        let chain = offset.curves.iter().filter_map(|c| solved.curves.get(c));
        let text = self.outlined(error, chain);
        // The side made first has the lower number (mitcad#3215).
        let text = match offset.pair {
            Some(other) => on_side(other < offset.id, text),
            None => text,
        };
        mitcad_model_base::notice::said_after("", &format!("offset {}: ", offset.id), &text)
    }

    /// The source curves of an offset made by constraints where their
    /// points are stored (lines, arcs and circles), or None.
    fn stored_sources(
        &self,
        offset: &SketchOffset<ParamId>,
    ) -> Option<std::collections::BTreeMap<EntityUid, Curve2>> {
        let at = |p: EntityUid| match self.def.entity(p).map(|e| &e.kind) {
            Some(EntityKind::Point { at }) => Some(*at),
            _ => None,
        };
        let mut out = std::collections::BTreeMap::new();
        for id in &offset.curves {
            out.insert(*id, self.curve_placed(*id, &at)?);
        }
        Some(out)
    }

    /// Makes an offset again from its sources at its distance (mitcad#1234),
    /// on the other side with `flip`. The result of a source curve that has
    /// one before and after keeps its id, one that comes back gets a new
    /// id. With `keep`, the user's constraints and dimensions on the results
    /// and their points go with them (onto the points made again in the same
    /// place of their curves; those on the result of a curve whose offset
    /// now runs on along another's onto that one's result, mitcad#1244);
    /// those on a curve that vanished are removed, and a warning names them.
    ///
    /// The offsets of its results (an offset of an offset, and theirs) are
    /// made again after it from the results it has then (mitcad#1244): from
    /// those it kept, and, for an offset of all of its results, from all of
    /// them, those that came back too; one whose curves all vanished is
    /// removed with a warning. The offsets made again, this one first.
    fn remake_offset(
        &mut self,
        id: ConstraintUid,
        flip: bool,
        keep: bool,
    ) -> Result<Vec<ConstraintUid>, String> {
        let dependents = self.dependents(id);
        // Taken out first, the last made first: their sources go with this
        // offset's curves.
        let mut torn: Vec<TornDown> = Vec::new();
        for dependent in dependents.iter().rev() {
            torn.push(self.tear_down(*dependent, true)?);
        }
        torn.reverse();
        let own = self.tear_down(id, keep)?;
        let mut map: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
        let curves = own.offset.curves.clone();
        let made = self.build_again(&own, &curves, flip, &mut map)?;
        let mut remade: Vec<Remade> = vec![(own.offset.clone(), made)];
        let mut done = vec![id];
        let known = self.known_sources.clone();
        for t in &torn {
            let (curves, mut lost) = carried(&t.offset.curves, &remade);
            // (Results of an offset removed before it are gone too.)
            let (curves, gone): (Vec<EntityUid>, Vec<EntityUid>) = curves
                .into_iter()
                .partition(|c| self.def.entity(*c).is_some());
            lost.extend(gone);
            if curves.is_empty() {
                self.report.removed.push(t.offset.id.to_string());
                self.report.warnings.push(crate::said(
                    "an offset is removed: the curves it offset vanish at this distance",
                    format!(
                        "offset {} is removed: the curves it offset vanish at this distance",
                        t.offset.id
                    ),
                ));
                continue;
            }
            // From the curves just made, where their points were placed.
            let fresh: BTreeSet<EntityUid> =
                remade.iter().flat_map(|(_, new)| new.made()).collect();
            let geometry = self.placed(&curves, &fresh, known.as_ref());
            let ordered = self.ordered_like(&curves, &t.forward, &geometry)?;
            self.known_sources = Some(geometry);
            let built = self.build_again(t, &ordered, false, &mut map);
            self.known_sources = known.clone();
            let built = built?;
            if !lost.is_empty() {
                let names: Vec<String> = lost.iter().map(|c| format!("c{}", c.0)).collect();
                // Whole messages for one and for several (mitcad#1284: no
                // word ending put on a value).
                let (plain, vanish) = if names.len() == 1 {
                    (
                        "an offset is made again without a curve, which vanishes at this distance"
                            .to_owned(),
                        "vanishes",
                    )
                } else {
                    (
                        format!(
                            "an offset is made again without {} curves, which vanish at this \
                             distance",
                            names.len()
                        ),
                        "vanish",
                    )
                };
                self.report.notes.push(crate::said(
                    plain,
                    format!(
                        "offset {} is made again without {}, which {vanish} at this distance",
                        t.offset.id,
                        listed(&names),
                    ),
                ));
            }
            remade.push((t.offset.clone(), built));
            done.push(t.offset.id);
        }
        // The user's constraints and dimensions back on what they were on.
        let mut constraints = Vec::new();
        let mut dimensions = Vec::new();
        for t in std::iter::once(own).chain(torn) {
            constraints.extend(t.constraints);
            dimensions.extend(t.dimensions);
        }
        self.restore_on(constraints, dimensions, &map);
        // What is there again was not removed.
        let present: BTreeSet<String> = self
            .def
            .entities
            .iter()
            .map(|e| e.as_ref().to_string())
            .chain(self.def.constraints.iter().map(|c| c.id.to_string()))
            .chain(self.def.dimensions.iter().map(|d| d.id.to_string()))
            .chain(self.def.offsets.iter().map(|o| o.id.to_string()))
            .collect();
        self.report.removed.retain(|r| !present.contains(r));
        Ok(done)
    }

    /// The offsets of an offset's results and helpers, and of theirs
    /// (mitcad#1244), in the definition's order.
    fn dependents(&self, id: ConstraintUid) -> Vec<ConstraintUid> {
        let mut made: BTreeSet<EntityUid> = self
            .def
            .offsets
            .iter()
            .filter(|o| o.id == id)
            .flat_map(made_and_helpers)
            .collect();
        let mut found: BTreeSet<ConstraintUid> = BTreeSet::new();
        loop {
            let more: Vec<&SketchOffset<ParamId>> = self
                .def
                .offsets
                .iter()
                .filter(|o| o.id != id && !found.contains(&o.id))
                .filter(|o| o.curves.iter().any(|c| made.contains(c)))
                .collect();
            if more.is_empty() {
                break;
            }
            for o in more {
                found.insert(o.id);
                made.extend(made_and_helpers(o));
            }
        }
        self.def
            .offsets
            .iter()
            .map(|o| o.id)
            .filter(|k| found.contains(k))
            .collect()
    }

    /// Takes an offset out of the sketch to be made again: its record, the
    /// curves it made with the points only they use and, with `keep`, the
    /// user's constraints and dimensions on them (not the offset's own),
    /// which are kept.
    fn tear_down(&mut self, id: ConstraintUid, keep: bool) -> Result<TornDown, String> {
        let offset = self
            .def
            .offsets
            .iter()
            .find(|o| o.id == id)
            .cloned()
            .ok_or_else(|| format!("offset {id} does not exist"))?;
        let forward: Vec<(EntityUid, bool)> = {
            let index = EntityIndex::new(&self.def.entities);
            let directions = offset.directions(&index);
            offset.curves.iter().copied().zip(directions).collect()
        };
        let made: BTreeSet<EntityUid> = made_and_helpers(&offset).into_iter().collect();
        // The points of each result and corner arc, in their order.
        let points: Vec<(EntityUid, Vec<EntityUid>)> = offset
            .made()
            .iter()
            .filter_map(|c| Some((*c, self.def.entity(*c)?.kind.points())))
            .collect();
        // What the user put on them: not the offset's own constraints.
        let mut constraints = Vec::new();
        let mut dimensions = Vec::new();
        if keep {
            let own = constraints_of(
                &offset,
                &self.def.entities,
                &self.def.constraints,
                &self.def.dimensions,
            );
            let mut on = made.clone();
            for (_, list) in &points {
                for p in list {
                    let elsewhere = self
                        .def
                        .entities
                        .iter()
                        .any(|e| !made.contains(&e.id) && e.kind.points().contains(p));
                    if !elsewhere {
                        on.insert(*p);
                    }
                }
            }
            let touches = |refs: Vec<Ref>| refs.iter().any(|r| on.contains(&r.uid()));
            let (taken, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.def.constraints)
                .into_iter()
                .partition(|c| !own.contains(&c.id) && touches(c.kind.refs()));
            self.def.constraints = rest;
            constraints = taken;
            let (taken, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.def.dimensions)
                .into_iter()
                .partition(|d| !own.contains(&d.id) && touches(d.kind.refs()));
            self.def.dimensions = rest;
            dimensions = taken;
        }
        let flags = self.made_flags(&offset);
        let construction = (
            offset
                .made()
                .iter()
                .filter_map(|c| Some((*c, self.def.entity(*c)?.construction)))
                .collect(),
            self.offset_all_construction(id),
        );
        self.drop_offset_curves(&made);
        self.def.offsets.retain(|o| o.id != id);
        Ok(TornDown {
            offset,
            forward,
            points,
            constraints,
            dimensions,
            flags,
            construction,
        })
    }

    /// Makes an offset taken out ([`SketchEdit::tear_down`]) again of
    /// `curves` (in chain order) at its distance, on the other side with
    /// `flip`, with its id and the ids of the results of the source curves
    /// it had results of. Adds to `map` the points made again in the same
    /// place of the same curve, and the result of a curve whose offset now
    /// runs on along another's (mitcad#1244) with its far end, onto that
    /// one's. The offset as made.
    fn build_again(
        &mut self,
        t: &TornDown,
        curves: &[EntityUid],
        flip: bool,
        map: &mut BTreeMap<EntityUid, EntityUid>,
    ) -> Result<SketchOffset<ParamId>, String> {
        let offset = &t.offset;
        let name = self.params.name(offset.distance);
        let value = self
            .params
            .value(offset.distance)
            .ok_or("the offset's parameter is gone")?;
        let left = offset.left != flip;
        let sign = if left { -1.0 } else { 1.0 };
        self.reuse_results = offset.pairs().into_iter().collect();
        let remade = if offset.derived {
            let forward = chain_directions(curves, |id| self.offset_ends(id));
            let chain: Vec<(EntityUid, bool)> = curves.iter().copied().zip(forward).collect();
            let closed = self.chain_closed(&chain);
            self.derived_offset(
                &chain,
                closed,
                &ValueInput::Name(name),
                sign * value,
                offset.sharp,
            )
        } else {
            self.offset_with(curves, &ValueInput::Name(name), sign * value, offset.round)
        };
        self.reuse_results.clear();
        self.renumber_offset(remade?.0, offset.id);
        // Still the other side's pair (mitcad#3215), and its construction
        // flags as they were (mitcad#3835).
        if let Some(o) = self.def.offsets.iter_mut().find(|o| o.id == offset.id) {
            o.pair = offset.pair;
            o.symmetric = offset.symmetric;
            o.keep_construction = offset.keep_construction;
        }
        self.mark_offset_construction(offset.id, &t.flags);
        // Construction geometry stays so (mitcad#3860): each curve made
        // again with its id as it was, a new one as the whole offset was.
        let again: Vec<EntityUid> = self
            .def
            .offsets
            .iter()
            .find(|o| o.id == offset.id)
            .map(SketchOffset::made)
            .unwrap_or_default();
        let (flags, all) = &t.construction;
        for c in again {
            let on = flags.get(&c).copied().unwrap_or(*all);
            if on && let Some(e) = self.def.entity_mut(c) {
                e.construction = true;
                if let EntityKind::Line { centerline, .. } = &mut e.kind {
                    *centerline = false;
                }
            }
        }
        let mut made = self
            .def
            .offsets
            .iter()
            .find(|o| o.id == offset.id)
            .cloned()
            .ok_or_else(|| format!("offset {} was not made again", offset.id))?;
        // The points made again in the same place of the same curve.
        for (curve, old) in &t.points {
            if let Some(e) = self.def.entity(*curve) {
                let new = e.kind.points();
                if new.len() == old.len() {
                    map.extend(old.iter().copied().zip(new).filter(|(a, b)| a != b));
                }
            }
        }
        // A result whose source now runs on along another's: that one's
        // result, its end (along the chain, where both end) that one's end.
        let before: BTreeMap<EntityUid, EntityUid> = offset.pairs().into_iter().collect();
        let after: BTreeMap<EntityUid, EntityUid> = made.pairs().into_iter().collect();
        for m in &made.merged {
            let (Some(old), Some(into)) = (before.get(&m.curve), after.get(&m.into)) else {
                continue;
            };
            map.insert(*old, *into);
            // An arc's end along the chain is its start where the chain runs
            // clockwise round it (mitcad#1246: arcs on one circle; both run
            // the same way).
            let forward = !t.forward.contains(&(m.into, false));
            let old_end =
                t.points
                    .iter()
                    .find(|(c, _)| c == old)
                    .and_then(|(_, p)| match p.as_slice() {
                        [_, start, _] if !forward => Some(*start),
                        _ => p.last().copied(),
                    });
            let new_end = match self.def.entity(*into).map(|e| &e.kind) {
                Some(EntityKind::Line { end, .. }) => Some(*end),
                Some(EntityKind::Arc { end, .. }) if forward => Some(*end),
                Some(EntityKind::Arc { start, .. }) => Some(*start),
                _ => None,
            };
            if let (Some(a), Some(b)) = (old_end, new_end) {
                map.entry(a).or_insert(b);
            }
        }
        // The ends a drag put off their source's ends keep their shifts
        // (mitcad#2277), on their points made again.
        let ends: BTreeSet<EntityUid> = made
            .results
            .iter()
            .filter_map(|r| self.def.entity(*r))
            .flat_map(|e| e.kind.points())
            .collect();
        made.shifts = offset
            .shifts
            .iter()
            .map(|s| OffsetShift {
                point: map.get(&s.point).copied().unwrap_or(s.point),
                by: s.by,
            })
            .filter(|s| ends.contains(&s.point))
            .collect();
        made.shifts.sort_by_key(|s| s.point);
        made.shifts.dedup_by_key(|s| s.point);
        if let Some(o) = self.def.offsets.iter_mut().find(|o| o.id == offset.id) {
            o.shifts = made.shifts.clone();
        }
        Ok(made)
    }

    /// Puts back the user's constraints and dimensions taken off offsets
    /// made again, moved by `map` (old ids to new); those on what is gone,
    /// and those whose curves are now one (mitcad#1244: on two results that
    /// became one line), are removed with a warning.
    fn restore_on(
        &mut self,
        constraints: Vec<super::Constraint>,
        dimensions: Vec<super::Dimension<ParamId>>,
        map: &BTreeMap<EntityUid, EntityUid>,
    ) {
        let distinct = |refs: &[Ref]| refs.iter().map(|r| r.uid()).collect::<BTreeSet<_>>().len();
        // Each removed one, and whether its curves are now one.
        let mut lost: Vec<(ConstraintUid, Vec<Ref>, bool)> = Vec::new();
        for mut c in constraints {
            let before = distinct(&c.kind.refs());
            super::modify::remap(&mut c.kind, map);
            let refs = c.kind.refs();
            if !all_exist(&self.def, &refs) {
                lost.push((c.id, refs, false));
            } else if distinct(&refs) < before {
                lost.push((c.id, refs, true));
            } else {
                self.def.constraints.push(c);
            }
        }
        for mut d in dimensions {
            let before = distinct(&d.kind.refs());
            super::cleanup::remap_dimension(&mut d.kind, map);
            let refs = d.kind.refs();
            if !all_exist(&self.def, &refs) {
                lost.push((d.id, refs, false));
            } else if distinct(&refs) < before {
                lost.push((d.id, refs, true));
            } else {
                self.def.dimensions.push(d);
            }
        }
        for (k, refs, one) in lost {
            self.report.removed.push(k.to_string());
            if one {
                self.report.warnings.push(crate::said(
                    "a constraint is removed: the curves it was on are one line at this distance",
                    format!("{k} is removed: the curves it was on are one line at this distance"),
                ));
                continue;
            }
            let gone: Vec<String> = refs
                .iter()
                .filter(|r| self.def.entity(r.uid()).is_none())
                .map(ToString::to_string)
                .collect();
            let on = if gone.len() == 1 {
                "a curve, which vanishes".to_owned()
            } else {
                format!("{} curves, which vanish", gone.len())
            };
            self.report.warnings.push(crate::said(
                format!("a constraint is removed: it was on {on} at this distance"),
                format!(
                    "{k} is removed: it was on {}, which vanishes at this distance",
                    listed(&gone)
                ),
            ));
        }
    }

    /// The geometry an offset of `curves` is made from while offsets are
    /// made again (mitcad#1244): the sources' (`known`, else the sketch
    /// solved now), with the curves just made (`fresh`) and any curve that
    /// geometry lacks where their points are placed (lines, arcs, circles and
    /// the splines a derived offset made).
    fn placed(
        &self,
        curves: &[EntityUid],
        fresh: &BTreeSet<EntityUid>,
        known: Option<&Solved>,
    ) -> Solved {
        let mut solved = match known {
            Some(solved) => solved.clone(),
            None => match self.solved() {
                Ok(solved) => return solved,
                Err(_) => Solved::default(),
            },
        };
        let stored = |p: EntityUid| match self.def.entity(p).map(|e| &e.kind) {
            Some(EntityKind::Point { at }) => Some(*at),
            _ => None,
        };
        for c in curves {
            if !fresh.contains(c) && solved.curves.contains_key(c) {
                continue;
            }
            // Its points where they are placed, but those the geometry has
            // (a centre a result shares with its source).
            let points = self.def.entity(*c).map(|e| e.kind.points());
            for p in points.unwrap_or_default() {
                if !solved.points.contains_key(&p)
                    && let Some(at) = stored(p)
                {
                    solved.points.insert(p, at);
                }
            }
            let curve = self.curve_placed(*c, &|p| solved.points.get(&p).copied());
            if let Some(curve) = curve {
                solved.curves.insert(*c, curve);
            }
        }
        solved
    }

    /// `curves` in the order of the chain they make, running the way the
    /// curves they share with `before` (each with whether it ran from its
    /// start to its end) ran: an offset made again keeps its side.
    fn ordered_like(
        &self,
        curves: &[EntityUid],
        before: &[(EntityUid, bool)],
        geometry: &Solved,
    ) -> Result<Vec<EntityUid>, String> {
        let chain = self.chain_order(curves, geometry)?;
        let turned = chain
            .iter()
            .find_map(|(c, forward)| {
                before
                    .iter()
                    .find(|(b, _)| b == c)
                    .map(|(_, was)| was != forward)
            })
            .unwrap_or(false);
        let mut out: Vec<EntityUid> = chain.into_iter().map(|(c, _)| c).collect();
        if turned {
            out.reverse();
        }
        Ok(out)
    }

    /// A line, arc, circle or spline of the sketch with its points where
    /// `at` puts them.
    fn curve_placed(&self, id: EntityUid, at: &dyn Fn(EntityUid) -> Option<P2>) -> Option<Curve2> {
        Some(match &self.def.entity(id)?.kind {
            EntityKind::Line { start, end, .. } => Curve2::Line {
                a: at(*start)?,
                b: at(*end)?,
            },
            EntityKind::Arc { center, start, end } => {
                let (c, a, b) = (at(*center)?, at(*start)?, at(*end)?);
                let (va, vb) = (sub(a, c), sub(b, c));
                let start = va[1].atan2(va[0]);
                Curve2::Arc {
                    center: c,
                    radius: norm(va),
                    start,
                    end: angle_after(start, vb[1].atan2(vb[0])),
                }
            }
            EntityKind::Circle {
                center,
                radius,
                start,
            } => Curve2::Circle {
                center: at(*center)?,
                radius: *radius,
                start: *start,
            },
            EntityKind::Spline {
                degree,
                control,
                weights,
                knots,
            } => Curve2::Nurbs(Nurbs {
                degree: *degree as usize,
                control: control.iter().map(|p| at(*p)).collect::<Option<_>>()?,
                weights: weights.clone(),
                knots: knots.clone(),
            }),
            _ => return None,
        })
    }

    /// Fits the pieces of derived spline offsets to the sources' geometry
    /// `solved` again (every edit does): a source that changed shape may
    /// need more or fewer control points. Only inner control points change;
    /// the curves keep their ids.
    pub(crate) fn refit_offsets(&mut self, solved: &Solved) -> Result<(), String> {
        if !self.def.offsets.iter().any(|o| o.derived) {
            return Ok(());
        }
        let mut updates: Vec<(EntityUid, Vec<f64>, Vec<P2>)> = Vec::new();
        {
            let index = EntityIndex::new(&self.def.entities);
            // Each offset's curves as fitted now, for the offsets of them
            // after it (mitcad#6368).
            let mut curves = solved.curves.clone();
            for offset in self.def.offsets.iter().filter(|o| o.derived) {
                let d = self
                    .params
                    .value(offset.distance)
                    .ok_or("the offset's parameter is gone")?;
                let d = if offset.left { -d } else { d };
                let computed = compute_refitted(offset, &index, &curves, d)?;
                put_made(offset, &computed, &mut curves);
                for (made, curve) in computed.made.iter().zip(&offset.results) {
                    if let Made::Spline { knots, control } = made {
                        updates.push((*curve, knots.clone(), control.clone()));
                    }
                }
            }
        }
        for (curve, knots, control) in updates {
            let Some(EntityKind::Spline {
                control: ids,
                knots: old_knots,
                ..
            }) = self.def.entity(curve).map(|e| e.kind.clone())
            else {
                continue;
            };
            let full = spline_nurbs(&knots, &control).knots;
            if ids.len() == control.len() && old_knots == full {
                continue;
            }
            let (first, last) = (ids[0], ids[ids.len() - 1]);
            let old_inner = &ids[1..ids.len() - 1];
            let wanted = control.len() - 2;
            let mut inner: Vec<EntityUid> = old_inner.iter().copied().take(wanted).collect();
            for p in &control[1 + inner.len()..control.len() - 1] {
                inner.push(self.add_point(*p));
            }
            let surplus: BTreeSet<EntityUid> = old_inner.iter().copied().skip(wanted).collect();
            for p in &surplus {
                self.report.removed.push(format!("p{}", p.0));
            }
            self.def.entities.retain(|e| !surplus.contains(&e.id));
            let mut all = vec![first];
            all.extend(inner);
            all.push(last);
            if let Some(EntityKind::Spline { control, knots, .. }) =
                self.def.entity_mut(curve).map(|e| &mut e.kind)
            {
                *control = all;
                *knots = full;
            }
        }
        Ok(())
    }

    /// Gives a remade offset its old id.
    fn renumber_offset(&mut self, new: ConstraintUid, old: ConstraintUid) {
        if let Some(o) = self.def.offsets.iter_mut().find(|o| o.id == new) {
            o.id = old;
        }
        self.report.constraints.retain(|c| *c != new);
    }

    /// Removes an offset's curves with the points only they use.
    fn drop_offset_curves(&mut self, curves: &BTreeSet<EntityUid>) {
        let doomed = self.with_their_own_points(curves);
        // Keep the record while its curves go.
        let saved = std::mem::take(&mut self.def.offsets);
        self.drop_entities(&doomed);
        self.def.offsets = saved;
    }

    /// `curves` and the points no other curve uses.
    fn with_their_own_points(&self, curves: &BTreeSet<EntityUid>) -> BTreeSet<EntityUid> {
        let mut doomed = curves.clone();
        for c in curves {
            if let Some(e) = self.def.entity(*c) {
                for p in e.kind.points() {
                    let used = self
                        .def
                        .entities
                        .iter()
                        .any(|o| !curves.contains(&o.id) && o.kind.points().contains(&p));
                    if !used {
                        doomed.insert(p);
                    }
                }
            }
        }
        doomed
    }

    /// Whether a chain in order ends where it starts.
    pub(crate) fn chain_closed(&self, chain: &[(EntityUid, bool)]) -> bool {
        if chain.len() < 2 {
            return false;
        }
        let end = |(id, forward): (EntityUid, bool), last: bool| {
            self.offset_ends(id)
                .map(|(s, e)| if forward != last { s } else { e })
        };
        end(chain[0], false) == end(chain[chain.len() - 1], true)
    }

    /// The derived offset that computes an entity (one of its curves or
    /// their points), if any.
    pub(crate) fn computing_offset(&self, id: EntityUid) -> Option<&SketchOffset<ParamId>> {
        let index = EntityIndex::new(&self.def.entities);
        self.def
            .offsets
            .iter()
            .filter(|o| o.derived)
            .find(|o| derived_entities(std::slice::from_ref(*o), &index).contains(&id))
    }

    /// The points a drag or a move of an entity pulls: a point itself, a
    /// curve's points. Of what a derived offset computes, the points of the
    /// offset's whole source chain: the curves follow their source at the
    /// offset's distance, so the source moves by the same motion and the
    /// offset goes with the pointer, as an exact offset's copy does with
    /// its distance dimension driving. The distance (a parameter) changes
    /// only in Edit Offset.
    ///
    /// Where that source chain has curves another derived offset computes
    /// (mitcad#6368), the points of the first sources.
    pub(crate) fn moved_points(&self, id: EntityUid) -> Result<Vec<EntityUid>, String> {
        if let Some(offset) = self.computing_offset(id) {
            let mut points = BTreeSet::new();
            let mut seen = BTreeSet::new();
            let mut chain = offset.curves.clone();
            while let Some(c) = chain.pop() {
                if !seen.insert(c) {
                    continue;
                }
                match self.computing_offset(c) {
                    Some(first) => chain.extend(&first.curves),
                    None => points.extend(self.curve(c)?.kind.points()),
                }
            }
            return Ok(points.into_iter().collect());
        }
        // A spline that follows its original pieces moves them
        // (mitcad#4153).
        if let Some(points) = self.fit_moved_points(id)? {
            return Ok(points);
        }
        match self.def.entity(id) {
            Some(e) if e.is_point() => Ok(vec![id]),
            Some(e) => Ok(e.kind.points()),
            None => Err(format!("entity {} does not exist", id.0)),
        }
    }

    /// Refuses a change of the shape of a curve a derived offset computes
    /// and of a projected one (mitcad#357): a
    /// trim, an extension, a fillet or a chamfer would stretch it back to
    /// its source at the next evaluation or leave a fixed piece. Convert to
    /// Unlinked Sketch Geometry frees it first.
    pub(crate) fn shape_editable(&self, id: EntityUid) -> Result<(), String> {
        self.editable(id)?;
        // A spline that follows its original pieces (mitcad#4153).
        self.fit_editable(id)?;
        // An airfoil follows its values (mitcad#6184).
        self.airfoil_editable(id)?;
        // A block instance keeps its block's shape (mitcad#2110).
        self.block_editable(id)?;
        let Some(e) = self.def.entity(id) else {
            return Ok(());
        };
        let listed = self
            .def
            .projections
            .iter()
            .any(|p| p.entities.contains(&Ref::Curve(id)));
        if e.reference || listed {
            return Err(format!(
                "{} is projected and keeps the shape of its source; use Convert to \
                 Unlinked Sketch Geometry first",
                e.as_ref()
            ));
        }
        Ok(())
    }

    /// Refuses an edit of a curve or point a derived offset computes.
    pub(crate) fn editable(&self, id: EntityUid) -> Result<(), String> {
        let index = EntityIndex::new(&self.def.entities);
        for offset in self.def.offsets.iter().filter(|o| o.derived) {
            let made = derived_entities(std::slice::from_ref(offset), &index);
            if made.contains(&id) {
                return Err(format!(
                    "{} follows offset {}; change its source or the offset",
                    self.def
                        .entity(id)
                        .map_or_else(|| format!("{}", id.0), |e| e.as_ref().to_string()),
                    offset.id
                ));
            }
        }
        Ok(())
    }
}

// Deleting a derived offset's whole result (mitcad#4525, GitHub
// mitcad/Mitcad#1577).

/// What `sketch.remove` takes of derived offsets ([`SketchEdit::whole_derived`]).
#[derive(Debug, Default)]
pub(crate) struct WholeDerived {
    /// The derived offsets all of whose curves were picked.
    pub offsets: BTreeSet<ConstraintUid>,
    /// Their curves (results and round corners) and helper lines.
    pub curves: BTreeSet<EntityUid>,
    /// The points they compute that were picked with them: they go with
    /// the curves, unless a curve outside the result still uses them.
    pub points: BTreeSet<EntityUid>,
}

impl SketchEdit<'_> {
    /// The derived offsets a deletion of `picked` takes whole (mitcad#4525):
    /// those whose every curve, each result and each round corner, is
    /// picked; their picked points come with them. A curve or point a
    /// derived offset computes picked without all of that offset's curves
    /// is refused (mitcad#361), saying how to delete it: pick the whole
    /// result, or unlink it with Convert to Unlinked Sketch Geometry.
    pub(crate) fn whole_derived(
        &self,
        picked: &BTreeSet<EntityUid>,
    ) -> Result<WholeDerived, String> {
        let index = EntityIndex::new(&self.def.entities);
        let mut out = WholeDerived::default();
        for offset in self.def.offsets.iter().filter(|o| o.derived) {
            let made = offset.made();
            if !made.is_empty() && made.iter().all(|c| picked.contains(c)) {
                out.offsets.insert(offset.id);
                out.curves.extend(made_and_helpers(offset));
                let computed = derived_entities(std::slice::from_ref(offset), &index);
                out.points.extend(computed.into_iter().filter(|id| {
                    picked.contains(id) && index.get(*id).is_some_and(Entity::is_point)
                }));
            }
        }
        for offset in self.def.offsets.iter().filter(|o| o.derived) {
            if out.offsets.contains(&offset.id) {
                continue;
            }
            let computed = derived_entities(std::slice::from_ref(offset), &index);
            if let Some(id) = picked.iter().find(|id| computed.contains(id)) {
                return Err(format!(
                    "{} follows offset {}; select all of the offset's curves to delete them \
                     together, or use Convert to Unlinked Sketch Geometry",
                    self.def
                        .entity(*id)
                        .map_or_else(|| format!("{}", id.0), |e| e.as_ref().to_string()),
                    offset.id
                ));
            }
        }
        Ok(out)
    }
}

// Offset copies freed from their source (mitcad#1755).
impl SketchEdit<'_> {
    /// The offsets that made any of `curves` (a result or a corner arc), in
    /// the definition's order.
    pub(crate) fn offsets_making(&self, curves: &[EntityUid]) -> Vec<ConstraintUid> {
        self.def
            .offsets
            .iter()
            .filter(|o| o.made().iter().any(|c| curves.contains(c)))
            .map(|o| o.id)
            .collect()
    }

    /// Frees the offsets that made any of `curves` ([`SketchEdit::free_offset`])
    /// and says so in a note: Trim, Extend, Sketch Fillet and Chamfer change
    /// the shape of an offset's curve this way, which the offset would
    /// otherwise make again from its source, or (a derived offset's) refuse.
    /// The offsets freed.
    pub(crate) fn free_offsets_of(
        &mut self,
        curves: &[EntityUid],
    ) -> Result<Vec<ConstraintUid>, String> {
        let ids = self.offsets_making(curves);
        for id in &ids {
            self.free_offset(*id)?;
        }
        self.note_freed(&ids);
        Ok(ids)
    }

    /// The note that offsets were freed, one for each: in words, the
    /// offset's id as the agents' detail (mitcad#1612).
    pub(crate) fn note_freed(&mut self, ids: &[ConstraintUid]) {
        for id in ids {
            self.report.notes.push(crate::said(
                "the offset is no longer linked to its source",
                format!("offset {id} is no longer linked to its source"),
            ));
        }
    }

    /// Turns the curves an offset made into plain sketch geometry
    /// (mitcad#1755): its record goes, with what ties its curves to the
    /// source (each line's parallel and distance, the helper lines that
    /// hold the arcs' radii with their points and dimensions); a result arc
    /// or circle about its source's centre gets a centre point of its own
    /// at the same place. The curves keep their shapes and ids, the points
    /// they share and the user's constraints; a tangent corner the solve
    /// held while the offset was there becomes a `tangent` constraint of its
    /// own. The source is left as it is. An offset of these curves stays an
    /// offset of them, about the same new centre. The offset is not made
    /// again afterwards: nothing records it.
    pub(crate) fn free_offset(&mut self, id: ConstraintUid) -> Result<(), String> {
        self.free_offset_with(id, true)
    }

    /// Ends the record of offset `id` and leaves its curves held to their
    /// source by what the sketch stores of it (mitcad#6919): the parallels,
    /// distances and helper lines, as constraints and dimensions of their
    /// own. The tangent corners the solve held for the offset become
    /// `tangent` constraints; what they place already, which the solve left
    /// out for the offset ([`independent`]), goes. A derived offset's curves
    /// have no such constraints and stay as plain curves.
    pub(crate) fn settle_offset(&mut self, id: ConstraintUid) {
        use super::pattern::BindingKind;
        let Some(offset) = self.def.offsets.iter().find(|o| o.id == id).cloned() else {
            return;
        };
        let offset = std::slice::from_ref(&offset);
        let corners = tangent_corners(offset, &self.def.entities, &self.def.constraints);
        let (_, left_out) = independent(
            offset,
            &self.def.entities,
            &self.def.constraints,
            &self.def.dimensions,
            &corners,
        );
        // A helper's end stays on its source: what the solve held it with
        // instead is not stored.
        let on_curve: BTreeSet<ConstraintUid> = self
            .def
            .constraints
            .iter()
            .filter(|c| matches!(c.kind, ConstraintKind::Coincident { .. }))
            .map(|c| c.id)
            .collect();
        let mut gone: BTreeSet<ConstraintUid> = left_out.difference(&on_curve).copied().collect();
        gone.insert(id);
        self.drop_constraints(&gone);
        for corner in corners {
            if let BindingKind::TangentAt { a, b, .. } = corner.kind {
                self.add_constraint(ConstraintKind::Tangent { a, b, at: None });
            }
        }
    }

    /// Offset's Constrain to Source off (mitcad#3860): the offsets `ids`
    /// this edit has just made become plain sketch geometry in the same
    /// step, as [`SketchEdit::free_offset`] makes them but without the
    /// `tangent` constraints at their corners, so that nothing the offset
    /// would have generated stays: no record, no dimension, no helper line,
    /// no constraint. The curves of each chain keep the points they share;
    /// a result arc or circle about its source's centre gets a centre of
    /// its own. What the edit's report lists as made and then removed here
    /// is taken out of both lists, with the parameters made for their
    /// distances (the document removes those, now unused).
    pub fn unlink_new_offsets(&mut self, ids: &[ConstraintUid]) -> Result<(), String> {
        let params: BTreeSet<String> = self
            .def
            .offsets
            .iter()
            .filter(|o| ids.contains(&o.id))
            .map(|o| self.params.name(o.distance))
            .collect();
        let made_before: BTreeSet<String> = self
            .report
            .entities
            .iter()
            .map(ToString::to_string)
            .chain(self.report.constraints.iter().map(ToString::to_string))
            .chain(self.report.dimensions.iter().map(ToString::to_string))
            .collect();
        for id in ids {
            self.free_offset_with(*id, false)?;
        }
        let def = &self.def;
        self.report
            .entities
            .retain(|r| def.entity(r.uid()).is_some());
        let present = |k: &ConstraintUid| {
            def.constraints.iter().any(|c| c.id == *k)
                || def.dimensions.iter().any(|d| d.id == *k)
                || def.offsets.iter().any(|o| o.id == *k)
        };
        self.report.constraints.retain(present);
        self.report.dimensions.retain(present);
        self.report.removed.retain(|r| !made_before.contains(r));
        self.report.parameters.retain(|p| !params.contains(p));
        Ok(())
    }

    /// [`SketchEdit::free_offset`], with the tangent corners kept as
    /// `tangent` constraints when `tangents`.
    fn free_offset_with(&mut self, id: ConstraintUid, tangents: bool) -> Result<(), String> {
        use super::pattern::BindingKind;
        let offset = self
            .def
            .offsets
            .iter()
            .find(|o| o.id == id)
            .cloned()
            .ok_or_else(|| format!("offset {id} does not exist"))?;
        // Before the record goes: the offsets of its curves, and the corners
        // where its curves touch by their sources' definition.
        let dependents = self.dependents(id);
        let corners = tangent_corners(
            std::slice::from_ref(&offset),
            &self.def.entities,
            &self.def.constraints,
        );
        // Its own constraints and dimensions, with the record.
        let own = constraints_of(
            &offset,
            &self.def.entities,
            &self.def.constraints,
            &self.def.dimensions,
        );
        self.drop_constraints(&own);
        // The helper lines with the points only they use.
        let helpers: BTreeSet<EntityUid> = offset
            .helpers
            .iter()
            .copied()
            .filter(|h| self.def.entity(*h).is_some())
            .collect();
        let mut gone = helpers.clone();
        for h in &helpers {
            let points = self
                .def
                .entity(*h)
                .map(|e| e.kind.points())
                .unwrap_or_default();
            for p in points {
                let elsewhere = self
                    .def
                    .entities
                    .iter()
                    .any(|e| !helpers.contains(&e.id) && e.kind.points().contains(&p));
                if !elsewhere {
                    gone.insert(p);
                }
            }
        }
        self.drop_entities(&gone);
        // A centre of its own for each result arc or circle that shares its
        // source's; the offsets of its curves go round the new one too.
        let made: BTreeSet<EntityUid> = offset
            .made()
            .into_iter()
            .filter(|c| self.def.entity(*c).is_some())
            .collect();
        let mut moving = made.clone();
        let mut owned: BTreeSet<ConstraintUid> = BTreeSet::new();
        for d in &dependents {
            if let Some(o) = self.def.offsets.iter().find(|o| o.id == *d) {
                moving.extend(o.made());
                owned.extend(constraints_of(
                    o,
                    &self.def.entities,
                    &self.def.constraints,
                    &self.def.dimensions,
                ));
            }
        }
        let center_of = |kind: &EntityKind| match kind {
            EntityKind::Arc { center, .. } | EntityKind::Circle { center, .. } => Some(*center),
            _ => None,
        };
        let mut centers: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
        for c in &made {
            let Some(center) = self.def.entity(*c).and_then(|e| center_of(&e.kind)) else {
                continue;
            };
            if centers.contains_key(&center) {
                continue;
            }
            let shared = self
                .def
                .entities
                .iter()
                .any(|e| !moving.contains(&e.id) && e.kind.points().contains(&center));
            if shared {
                let at = self.at(center)?;
                let new = self.add_point(at);
                centers.insert(center, new);
            }
        }
        if !centers.is_empty() {
            for e in &mut self.def.entities {
                if moving.contains(&e.id)
                    && let Some(center) = center_of(&e.kind)
                    && let Some(new) = centers.get(&center)
                {
                    e.kind.replace_point(center, *new);
                }
            }
            for c in &mut self.def.constraints {
                if owned.contains(&c.id) {
                    super::modify::remap(&mut c.kind, &centers);
                }
            }
        }
        // The tangent corners as constraints between its curves.
        let corners = if tangents { corners } else { Vec::new() };
        for corner in corners {
            if let BindingKind::TangentAt { a, b, .. } = corner.kind
                && self.def.entity(a).is_some()
                && self.def.entity(b).is_some()
            {
                self.add_constraint(ConstraintKind::Tangent { a, b, at: None });
            }
        }
        Ok(())
    }
}

// Offset's Constrain to Source and Geometry Type: curves unlinked in the
// same step, and construction results that leave the face outline's
// profiles as they were (mitcad#3860).
#[cfg(test)]
#[path = "offset_kind_3860_tests.rs"]
mod offset_kind_3860_tests;
