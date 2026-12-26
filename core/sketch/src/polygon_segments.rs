// SPDX-License-Identifier: MIT
//! Constraints and dimensions on the control polygon segments of control
//! point splines (mitcad#4706, GitHub mitcad/Mitcad#1584).
//!
//! A segment ([`SegmentRef`], `"c7:p3-p4"`) is the straight span between
//! two consecutive control points of a spline by control points: its
//! spline and the ids of its two points, `a` before `b` in the spline's
//! control list. It is no entity of its own: the constraints
//! (`segment_horizontal`, `segment_vertical`, `segment_parallel`,
//! `segment_perpendicular`, `segment_equal`, and with mitcad#6573, GitHub
//! mitcad/Mitcad#1920, `segment_coincident`, `segment_midpoint` and
//! `segment_collinear`) and dimensions
//! (`segment_length`, `segment_angle`) of a planar sketch, and the
//! relations (`segment_align`, `segment_align_along`, `segment_parallel`,
//! `segment_perpendicular`, `segment_equal`) and dimensions
//! (`segment_length`, `segment_angle`) of a 3D sketch, hold it as a line
//! from `a` to `b`. The solve moves those control points, so a driving
//! value reshapes the curve.
//!
//! - A segment names its spline and both points: deleting either point or
//!   the spline takes its constraints and dimensions with it.
//! - An edit that leaves the two points no longer next to each other in
//!   the spline's control list (Insert Point puts a point between them)
//!   removes the segment, and its constraints and dimensions go in the
//!   same edit ([`lost_segments`]). One whose points are still consecutive
//!   stays; a reference is never moved to another segment.
//! - What a relation refers to ([`SegmentTo`]) is a line of the sketch (a
//!   sketch axis is one) or another segment; in a 3D sketch Parallel,
//!   Perpendicular and Angle also take an arc's or circle's normal, as
//!   their line relations do.
//! - Lengths are in sketch millimetres; a planar angle goes from the
//!   segment's direction (`a` to `b`) to the other's (start to end,
//!   reversed with `reverse`), 0 to 180 degrees.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::ids::{EntityUid, IdError};

/// A control polygon segment: the span from control point `a` to the next
/// one `b` of the spline `curve`. Written `"c7:p3-p4"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SegmentRef {
    pub curve: EntityUid,
    pub a: EntityUid,
    pub b: EntityUid,
}

impl fmt::Display for SegmentRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:p{}-p{}", self.curve.curve_name(), self.a.0, self.b.0)
    }
}

impl FromStr for SegmentRef {
    type Err = IdError;

    fn from_str(text: &str) -> Result<Self, IdError> {
        let bad = || IdError::new("segment", text, "c<number>:p<number>-p<number>");
        let (curve, span) = text.split_once(':').ok_or_else(bad)?;
        let (a, b) = span.split_once('-').ok_or_else(bad)?;
        let curve = EntityUid::parse_curve(curve).map_err(|_| bad())?;
        let a = crate::point_serde::parse(a).map_err(|_| bad())?;
        let b = crate::point_serde::parse(b).map_err(|_| bad())?;
        Ok(Self { curve, a, b })
    }
}

impl Serialize for SegmentRef {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for SegmentRef {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text: String = Deserialize::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

impl SegmentRef {
    /// The same segment on the copies of its spline and points.
    pub fn remapped(self, map: impl Fn(EntityUid) -> EntityUid) -> Self {
        Self {
            curve: map(self.curve),
            a: map(self.a),
            b: map(self.b),
        }
    }

    /// Whether `control` (its spline's control points in order) still has
    /// it: `a` right before `b`, two different points.
    pub fn is_in(self, control: &[EntityUid]) -> bool {
        self.a != self.b && control.windows(2).any(|w| w[0] == self.a && w[1] == self.b)
    }
}

/// What a segment relation refers to: a curve (a line; in a 3D sketch's
/// Parallel, Perpendicular and Angle also an arc's or circle's normal) or
/// another segment. Written as its id: `"c5"` or `"c7:p3-p4"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentTo {
    Curve(EntityUid),
    Segment(SegmentRef),
}

impl fmt::Display for SegmentTo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Curve(curve) => f.write_str(&curve.curve_name()),
            Self::Segment(s) => s.fmt(f),
        }
    }
}

impl FromStr for SegmentTo {
    type Err = IdError;

    fn from_str(text: &str) -> Result<Self, IdError> {
        if text.contains(':') {
            text.parse().map(Self::Segment)
        } else {
            EntityUid::parse_curve(text)
                .map(Self::Curve)
                .map_err(|_| IdError::new("line or segment", text, "c<number> or a segment"))
        }
    }
}

impl Serialize for SegmentTo {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for SegmentTo {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text: String = Deserialize::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

impl SegmentTo {
    /// The same reference on copies.
    pub fn remapped(self, map: impl Fn(EntityUid) -> EntityUid) -> Self {
        match self {
            Self::Curve(curve) => Self::Curve(map(curve)),
            Self::Segment(s) => Self::Segment(s.remapped(map)),
        }
    }

    /// The segment it is, if it is one.
    pub fn segment(self) -> Option<SegmentRef> {
        match self {
            Self::Segment(s) => Some(s),
            Self::Curve(_) => None,
        }
    }

    /// Its ids: the curve, or the segment's spline and points.
    pub fn uids(self) -> Vec<EntityUid> {
        match self {
            Self::Curve(curve) => vec![curve],
            Self::Segment(s) => vec![s.curve, s.a, s.b],
        }
    }
}

/// Checks a segment against its spline (`what` names the relation or
/// dimension, `kind` is the curve's type name, `control` its control
/// points when it is a spline by control points).
pub(crate) fn check_segment_of(
    what: &str,
    s: SegmentRef,
    kind: Option<&str>,
    control: Option<&[EntityUid]>,
) -> Result<(), String> {
    let curve = s.curve.curve_name();
    if kind.is_none() {
        return Err(format!("{what}: {curve} does not exist"));
    }
    // Whole messages, without the curve's kind as a value (mitcad#4840).
    let Some(control) = control else {
        return Err(format!("{what}: {curve} is not a spline by control points"));
    };
    if s.is_in(control) {
        return Ok(());
    }
    if s.a != s.b && control.windows(2).any(|w| w[0] == s.b && w[1] == s.a) {
        return Err(format!(
            "{what}: {s} runs against the control points' order: write it c{}:p{}-p{}",
            s.curve.0, s.b.0, s.a.0
        ));
    }
    Err(format!(
        "{what}: p{} and p{} are not consecutive control points of {curve}",
        s.a.0, s.b.0
    ))
}

/// [`check_segment_of`] in a planar sketch.
pub(crate) fn check_segment(
    index: &crate::EntityIndex<'_>,
    what: &str,
    s: SegmentRef,
) -> Result<(), String> {
    let e = index.get(s.curve);
    let control = match e.map(|e| &e.kind) {
        Some(crate::EntityKind::Spline { control, .. }) => Some(control.as_slice()),
        _ => None,
    };
    check_segment_of(what, s, e.map(|e| e.kind.type_name()), control)
}

/// Checks what a planar segment relation refers to: a line or another
/// segment, not the same one.
pub(crate) fn check_segment_to(
    index: &crate::EntityIndex<'_>,
    what: &str,
    segment: SegmentRef,
    to: SegmentTo,
) -> Result<(), String> {
    match to {
        SegmentTo::Curve(line) => {
            let name = line.curve_name();
            let e = index
                .get(line)
                .ok_or_else(|| format!("{what}: {name} does not exist"))?;
            if !matches!(e.kind, crate::EntityKind::Line { .. }) {
                return Err(format!("{what}: {name} is not a line"));
            }
            Ok(())
        }
        SegmentTo::Segment(other) => {
            check_segment(index, what, other)?;
            check_two(what, segment, other)
        }
    }
}

/// Refuses a relation between a segment and itself.
pub(crate) fn check_two(what: &str, a: SegmentRef, b: SegmentRef) -> Result<(), String> {
    if a == b {
        return Err(format!("{what}: an entity is constrained to itself"));
    }
    Ok(())
}

/// Checks the segments of a planar segment constraint (`what` names it)
/// against the sketch. Nothing for another kind.
pub(crate) fn check_constraint(
    index: &crate::EntityIndex<'_>,
    what: &str,
    kind: &crate::ConstraintKind,
) -> Result<(), String> {
    use crate::ConstraintKind as K;
    match kind {
        K::SegmentHorizontal { segment } | K::SegmentVertical { segment } => {
            check_segment(index, what, *segment)
        }
        K::SegmentParallel { segment, to }
        | K::SegmentPerpendicular { segment, to }
        | K::SegmentEqual { segment, to }
        | K::SegmentCollinear { segment, to } => {
            check_segment(index, what, *segment)?;
            check_segment_to(index, what, *segment, *to)
        }
        // Not one of the segment's own two control points (mitcad#6573).
        K::SegmentCoincident { point, segment } => {
            check_segment(index, what, *segment)?;
            check_not_own(what, *point, *segment)
        }
        K::SegmentMidpoint { point, segment } => {
            check_segment(index, what, *segment)?;
            check_not_own(what, crate::Ref::Point(*point), *segment)
        }
        _ => Ok(()),
    }
}

/// Refuses a point held on a segment that ends at it (mitcad#6573).
fn check_not_own(what: &str, point: crate::Ref, s: SegmentRef) -> Result<(), String> {
    if point == crate::Ref::Point(s.a) || point == crate::Ref::Point(s.b) {
        return Err(format!("{what}: an entity is constrained to itself"));
    }
    Ok(())
}

/// Whether a constraint or dimension with these references, naming these
/// segments or these tangent handles, names one item twice (mitcad#6573).
/// Without either, any id twice. With segments, the same segment twice, a
/// segment whose two points are one, or a point besides the segments that
/// is one of their control points; two different segments share their
/// spline and maybe a control point. With handles, two at one fit point
/// ([`crate::spline_handles::share_fit_point`], mitcad#6584).
pub(crate) fn names_twice(
    refs: &[crate::Ref],
    segments: &[SegmentRef],
    handles: &[crate::spline_handles::HandleRef],
) -> bool {
    if !handles.is_empty() {
        return crate::spline_handles::share_fit_point(handles);
    }
    if segments.is_empty() {
        let ids: std::collections::BTreeSet<EntityUid> = refs.iter().map(|r| r.uid()).collect();
        return ids.len() < refs.len();
    }
    if segments.iter().any(|s| s.a == s.b) || segments.windows(2).any(|w| w[0] == w[1]) {
        return true;
    }
    refs.iter().filter(|r| r.is_point()).any(|r| {
        let named = refs.iter().filter(|other| *other == r).count();
        let ends = segments
            .iter()
            .filter(|s| s.a == r.uid() || s.b == r.uid())
            .count();
        named > ends.max(1)
    })
}

/// [`check_constraint`] for a planar segment dimension.
pub(crate) fn check_dimension(
    index: &crate::EntityIndex<'_>,
    what: &str,
    kind: &crate::DimensionKind,
) -> Result<(), String> {
    use crate::DimensionKind as D;
    match kind {
        D::SegmentLength { segment } => check_segment(index, what, *segment),
        D::SegmentAngle { segment, to, .. } => {
            check_segment(index, what, *segment)?;
            check_segment_to(index, what, *segment, *to)
        }
        _ => Ok(()),
    }
}

/// The segments of `segments` that `control_of` (a spline's control points
/// by its id, none for a curve that is no spline by control points or is
/// gone) no longer has.
pub fn lost_segments<'a>(
    segments: impl IntoIterator<Item = SegmentRef>,
    control_of: impl Fn(EntityUid) -> Option<&'a [EntityUid]>,
) -> Vec<SegmentRef> {
    segments
        .into_iter()
        .filter(|s| !control_of(s.curve).is_some_and(|control| s.is_in(control)))
        .collect()
}

impl crate::edit::SketchEdit<'_> {
    /// Drops the constraints and dimensions that name a control polygon
    /// segment the sketch no longer has (see the module documentation):
    /// its two points are no longer next to each other in its spline's
    /// control list, or the curve is no spline by control points now.
    pub(crate) fn drop_lost_segments(&mut self) {
        let named: Vec<(crate::ConstraintUid, Vec<SegmentRef>)> = self
            .def
            .constraints
            .iter()
            .map(|c| (c.id, c.kind.segments()))
            .chain(
                self.def
                    .dimensions
                    .iter()
                    .map(|d| (d.id, d.kind.segments())),
            )
            .filter(|(_, segments)| !segments.is_empty())
            .collect();
        if named.is_empty() {
            return;
        }
        let index = crate::EntityIndex::new(&self.def.entities);
        let control_of = |curve: EntityUid| match index.get(curve).map(|e| &e.kind) {
            Some(crate::EntityKind::Spline { control, .. }) => Some(control.as_slice()),
            _ => None,
        };
        let lost: std::collections::BTreeSet<crate::ConstraintUid> = named
            .into_iter()
            .filter(|(_, segments)| !lost_segments(segments.iter().copied(), control_of).is_empty())
            .map(|(id, _)| id)
            .collect();
        if !lost.is_empty() {
            self.drop_constraints(&lost);
        }
    }
}
