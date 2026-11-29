// SPDX-License-Identifier: MIT
//! Weld (mitcad#2644; commands.md "Weld"; the Build tab's Weld command): a
//! weld between two parts as a feature of the 3D model. The first part
//! (`body`) meets the second (`other`) along joint edges: edges of the
//! first part that lie on the second (within the import's geometric
//! tolerance, 0.01 mm), where the first part's contact face lies against
//! the second part's material. The edges are those picked (`edges`), or
//! when none are picked found on the parts as they are now: so the weld
//! follows the parts when they change or move.
//!
//! At a joint edge the first part's contact face meets its side face; `d1`
//! runs from the edge along the second part's face, away from the first
//! part, `d2` up the side face, away from the second part. The kinds:
//!
//! - **Fillet**: a triangular bead in the corner between the parts, its
//!   legs `size` along `d1` and `d2`. Without edges picked every joint
//!   edge where a fillet fits is welded (all round a profile's end; an edge
//!   facing into a hollow the part closes round, such as a tube's bore, is
//!   left out). A continuous fillet round a convex corner of the joint is
//!   wrapped round it, as a welder lays it.
//! - **Groove** (a butt joint): the preparation, a V of the included
//!   `angle` (default 60°; 0 for a square groove) opened by the `root_gap`
//!   (default 0), `size` deep from the side face's surface, centred on the
//!   contact face. A solid groove weld cuts the preparation out of both
//!   parts, which must then both be bodies of the weld's own component,
//!   and the bead fills it. Without edges picked it runs along the joint's
//!   longest edge.
//! - **Spot**: resistance spot welds on a lap joint, nuggets `size` across
//!   and half as high centred on the faying surface, one diameter in from
//!   the joint edge, `pitch` apart (default four diameters) and centred
//!   along it, at least one diameter from its ends.
//! - **Stake**: a weld through the second part into the first (a web
//!   welded through a flange from the far side): `size` wide, centred on the
//!   first part's thickness at the joint, through the second part and
//!   `size` into the first.
//!
//! `length` and `pitch` make a fillet, groove or stake weld intermittent:
//! welds `length` long, their middles `pitch` apart, centred along each
//! joint edge. `side` is the side of the joint welded: the picked edges
//! (`arrow`), the edges across the first part from them (`other`) or both;
//! a groove on both sides is a double groove, each `size` deep. With no
//! edges picked a fillet welds every joint edge and `side` only says how
//! its weld symbol reads; another kind starts from the joint's longest
//! edge. `process` (an ISO 4063 number or a word) goes to the symbol's
//! tail.
//!
//! The bead (`bead`) is a solid body of the weld's component (default) or
//! cosmetic: the weld's runs drawn as curves, no body, no part changed.
//! A weld never changes the parts but a solid groove weld's preparation.
//!
//! Joint edges are straight lines or circular arcs (a round tube's end):
//! a straight weld is its section extruded along the edge, a round one the
//! section revolved about the circle's axis. What the Welds panel, the
//! parts list, the cut list and drawings read of a weld is in its result's
//! inputs ([`WeldRuns`]).
//!
//! Face names: piece `k` (from 0) of the bead has the curves `10 k + 1` on;
//! a corner wrap after the pieces likewise.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use mitcad_vec3::{add, cross, distance, dot, norm, scale, sub, unit};

use super::base::apply_tool;
use super::face_refs::kernel_error;
use super::inputs::FeatureInputs;
use super::mapping::map_params;
use super::mortise_tenon::{curve, extrude};
use super::{
    BodyChange, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
};
use crate::assembly::inverse;
use crate::datum::CurveGeometry;
use crate::ids::BodyUid;
use crate::kernel::{Axis, BooleanOp, Curve3, Kernel, RevolveSpec};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
use crate::sweeps::PathCurve;
use crate::topo::{EdgeName, FaceName, RegionKey, SegmentKey};
use crate::transform::Transform;

type V3 = [f64; 3];

/// The largest weld size, mm.
pub const MAX_SIZE: f64 = 1000.0;
/// The most welds (pieces and spots) of one feature.
pub const MAX_PIECES: usize = 10_000;
/// The longest process text, characters.
pub const MAX_PROCESS: usize = 200;
/// A groove's default included angle: 60°.
pub const DEFAULT_ANGLE: f64 = std::f64::consts::FRAC_PI_3;
/// The largest groove angle: 170°.
pub const MAX_ANGLE: f64 = 170.0 * std::f64::consts::PI / 180.0;
/// Spots' default pitch, in spot diameters.
pub const SPOT_PITCH: f64 = 4.0;

/// How far (mm) a point may lie off a part's face and still lie on it: the
/// import's geometric tolerance (mitcad#224).
const ON_PART: f64 = 0.01;
/// How far (mm) probes step off a joint edge into the parts.
const STEP: f64 = 0.05;
/// Two points nearer than this (mm) are one.
const SAME_POINT: f64 = 1e-3;
/// How far apart the curve ids of two pieces are.
const CURVE_STRIDE: u32 = 10;
/// The angle step (radians) of an arc's polyline.
const ARC_STEP: f64 = std::f64::consts::PI / 18.0;

/// The kind of weld.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeldType {
    /// A triangular bead in the corner between the parts.
    Fillet,
    /// A butt joint's preparation filled.
    Groove,
    /// Resistance spot welds on a lap joint.
    Spot,
    /// A weld through the second part into the first.
    Stake,
}

impl WeldType {
    /// Its name in definitions and answers.
    pub fn key(self) -> &'static str {
        match self {
            WeldType::Fillet => "fillet",
            WeldType::Groove => "groove",
            WeldType::Spot => "spot",
            WeldType::Stake => "stake",
        }
    }

    /// Whether it lays filler metal: a spot or stake weld only fuses the
    /// parts.
    pub fn fills(self) -> bool {
        matches!(self, WeldType::Fillet | WeldType::Groove)
    }
}

/// The side of the joint welded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeldSides {
    /// The picked edges' side (a weld symbol's arrow side).
    #[default]
    Arrow,
    /// The other side of the first part.
    Other,
    /// Both sides.
    Both,
}

impl WeldSides {
    pub fn key(self) -> &'static str {
        match self {
            WeldSides::Arrow => "arrow",
            WeldSides::Other => "other",
            WeldSides::Both => "both",
        }
    }
}

fn is_arrow(side: &WeldSides) -> bool {
    *side == WeldSides::Arrow
}

/// How the bead is modelled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeldBead {
    /// A solid body of the weld's component.
    #[default]
    Solid,
    /// The weld's runs drawn as curves; no body.
    Cosmetic,
}

impl WeldBead {
    pub fn key(self) -> &'static str {
        match self {
            WeldBead::Solid => "solid",
            WeldBead::Cosmetic => "cosmetic",
        }
    }
}

fn is_solid(bead: &WeldBead) -> bool {
    *bead == WeldBead::Solid
}

/// A weld between `body` and `other` (see the module's documentation).
/// Lengths in millimetres, the groove's angle in radians.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct WeldDef<P = ParamId> {
    pub kind: WeldType,
    /// The part whose edges are welded.
    pub body: BodyUid,
    /// The part it is welded to.
    pub other: BodyUid,
    /// Joint edges of `body`; the joint's own when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeName>,
    /// Where each part of another component and the weld's component are
    /// seen; a part without a link is one of the weld's own component.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    /// A fillet's leg, a groove's depth, a spot's diameter, a stake weld's
    /// width.
    pub size: P,
    /// A groove's included angle; default 60°.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    /// A groove's root gap; default 0.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub root_gap: Option<P>,
    /// An intermittent weld's each weld's length.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub length: Option<P>,
    /// An intermittent weld's pitch (middle to middle); spots' pitch.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub pitch: Option<P>,
    #[serde(default, skip_serializing_if = "is_arrow")]
    pub side: WeldSides,
    /// The welding process (an ISO 4063 number or a word).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
    #[serde(default, skip_serializing_if = "is_solid")]
    pub bead: WeldBead,
}

impl<P> WeldDef<P> {
    pub const TYPE: &'static str = "weld";
    pub const BASE_NAME: &'static str = "Weld";

    map_params! {
        WeldDef {
            kind: copy,
            body: copy,
            other: copy,
            edges: clone,
            links: clone,
            size: param,
            angle: option,
            root_gap: option,
            length: option,
            pitch: option,
            side: copy,
            process: clone,
            bead: copy,
        }
    }

    /// Refuses fields the kind does not use and fields that do not go
    /// together.
    fn check_fields(&self) -> Result<(), String> {
        if self.kind != WeldType::Groove && self.angle.is_some() {
            return Err("only a groove weld has an angle".to_owned());
        }
        if self.kind != WeldType::Groove && self.root_gap.is_some() {
            return Err("only a groove weld has a root gap".to_owned());
        }
        if self.kind == WeldType::Spot {
            if self.length.is_some() {
                return Err("a spot weld has no length; its pitch spaces the spots".to_owned());
            }
        } else if self.length.is_some() != self.pitch.is_some() {
            return Err("an intermittent weld needs both its length and its pitch".to_owned());
        }
        if matches!(self.kind, WeldType::Spot | WeldType::Stake) && self.side != WeldSides::Arrow {
            return Err("a spot or stake weld has no other side".to_owned());
        }
        if let Some(process) = &self.process
            && (process.trim().is_empty()
                || process.trim() != process.as_str()
                || process.chars().count() > MAX_PROCESS)
        {
            return Err(format!(
                "a weld's process is a text of 1 to {MAX_PROCESS} characters"
            ));
        }
        Ok(())
    }
}

/// The definition's values, mm and radians (defaults filled in).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Values {
    pub(crate) kind: WeldType,
    pub(crate) size: f64,
    pub(crate) angle: f64,
    pub(crate) gap: f64,
    /// An intermittent weld's length and pitch.
    pub(crate) intermittent: Option<(f64, f64)>,
    /// The spots' pitch.
    pub(crate) spot_pitch: f64,
}

impl Values {
    pub(crate) fn new(
        def: &WeldDef,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
    ) -> Result<Self, String> {
        let size = value(def.size)?;
        let mut optional = |id: Option<ParamId>| -> Result<Option<f64>, String> {
            id.map(&mut *value).transpose()
        };
        let angle = optional(def.angle)?.unwrap_or(DEFAULT_ANGLE);
        let gap = optional(def.root_gap)?.unwrap_or(0.0);
        let length = optional(def.length)?;
        let pitch = optional(def.pitch)?;
        let values = Values {
            kind: def.kind,
            size,
            angle,
            gap,
            intermittent: match (def.kind, length, pitch) {
                (WeldType::Spot, _, _) => None,
                (_, Some(l), Some(p)) => Some((l, p)),
                _ => None,
            },
            spot_pitch: if def.kind == WeldType::Spot {
                pitch.unwrap_or(SPOT_PITCH * size)
            } else {
                0.0
            },
        };
        values.check()?;
        Ok(values)
    }

    fn check(&self) -> Result<(), String> {
        let n = super::bearing_sizes::short_number;
        if !(self.size.is_finite() && self.size > 0.0 && self.size <= MAX_SIZE) {
            return Err(format!(
                "the weld's size must be greater than zero and at most {} mm, got {}",
                n(MAX_SIZE),
                n(self.size)
            ));
        }
        if self.kind == WeldType::Groove {
            if !(self.angle.is_finite() && (0.0..=MAX_ANGLE).contains(&self.angle)) {
                return Err(format!(
                    "the groove's angle must be from 0 to 170 degrees, got {}",
                    n(self.angle.to_degrees())
                ));
            }
            if !(self.gap.is_finite() && self.gap >= 0.0 && self.gap <= MAX_SIZE) {
                return Err(format!(
                    "the groove's root gap must not be negative, got {}",
                    n(self.gap)
                ));
            }
            if self.angle <= 0.0 && self.gap <= 0.0 {
                return Err("a square groove (an angle of 0) needs a root gap".to_owned());
            }
        }
        if let Some((length, pitch)) = self.intermittent {
            if !(length.is_finite() && length > 0.0) {
                return Err(format!(
                    "each weld's length must be greater than zero, got {}",
                    n(length)
                ));
            }
            if !(pitch.is_finite() && pitch > length) {
                return Err(format!(
                    "an intermittent weld's pitch ({} mm) must be more than each weld's length \
                     ({} mm)",
                    n(pitch),
                    n(length)
                ));
            }
        }
        if self.kind == WeldType::Spot
            && !(self.spot_pitch.is_finite() && self.spot_pitch > self.size)
        {
            return Err(format!(
                "the spots' pitch ({} mm) must be more than their size ({} mm)",
                n(self.spot_pitch),
                n(self.size)
            ));
        }
        Ok(())
    }
}

/// What the Welds panel, the lists and drawings read of a weld, in its
/// result's inputs ([`FeatureInputs::weld`]): its joint edges, its welds
/// along them and their totals.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WeldRuns {
    /// The joint edges welded (names on the first part), each once, in the
    /// order welded.
    pub edges: Vec<String>,
    /// The welds along them (a spot is one too), in order.
    pub pieces: Vec<WeldPiece>,
    /// The welds' total length along the joint, mm (spots: 0).
    pub length: f64,
    /// The bead's section, mm² (a spot's: its nugget's round section).
    pub section: f64,
    /// The filler metal's volume, mm³: the bead's (a solid bead as the
    /// kernel measures it, a cosmetic one its section along its length and
    /// round its corners); 0 for spot and stake welds, which lay none.
    pub volume: f64,
    /// The number of spots of a spot weld.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub spots: usize,
    /// Whether the joint edges close a loop: welded all around.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub closed: bool,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// One weld (or spot) along a joint edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeldPiece {
    /// Its joint edge, by its index in [`WeldRuns::edges`].
    pub edge: usize,
    /// Its length along the edge, mm (a spot's 0).
    pub length: f64,
    /// Its middle, in the weld's component's coordinates.
    pub at: [f64; 3],
}

impl FeatureInfo for WeldDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        references.body(self.other);
        references.edges(&self.edges);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        ctx.body(self.other)?;
        if self.other == self.body {
            return Err("the weld needs two different parts".to_owned());
        }
        if !self.edges.is_empty() {
            ctx.edges(&self.edges)?;
        }
        if let Some(stray) = self
            .links
            .keys()
            .find(|b| **b != self.body && **b != self.other)
        {
            return Err(format!("body {stray} is linked but not welded"));
        }
        self.check_fields()
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        Values::new(self, &mut |id| Ok(value(id))).map(|_| ())
    }

    fn creates_bodies(&self) -> bool {
        true
    }
}

// --- Geometry --------------------------------------------------------------

/// A part as the weld sees it: its shape in its own component's
/// coordinates and the transforms between those and the weld's.
struct Part<S> {
    uid: BodyUid,
    shape: S,
    /// From the part's coordinates into the weld's.
    out: Transform,
    /// From the weld's coordinates into the part's.
    into: Transform,
    /// A part of another component.
    linked: bool,
}

impl<S> Part<S> {
    fn read<K: Kernel<Shape = S>>(
        ctx: &mut EvalContext<'_, K>,
        uid: BodyUid,
        link: Option<&OccurrenceLink>,
    ) -> Result<Self, String> {
        let (shape, out) = match link {
            Some(link) => {
                let (component, transform) = ctx.linked(link)?;
                let shape = ctx.body_in(component, uid)?;
                ctx.require_surfaces(uid, &shape)?;
                (shape, transform)
            }
            None => (ctx.surface_body(uid)?, Transform::IDENTITY),
        };
        Ok(Part {
            uid,
            shape,
            into: inverse(&out),
            out,
            linked: link.is_some(),
        })
    }

    fn local(&self, points: &[V3]) -> Vec<V3> {
        points.iter().map(|p| self.into.apply_point(*p)).collect()
    }

    /// Each point's distance from the part's faces.
    fn distances<K: Kernel<Shape = S>>(&self, k: &K, points: &[V3]) -> Result<Vec<f64>, String> {
        k.boundary_distances(&self.shape, &self.local(points))
            .map_err(kernel_error)
    }

    /// Whether every point lies on the part's faces.
    fn on<K: Kernel<Shape = S>>(&self, k: &K, points: &[V3]) -> Result<bool, String> {
        Ok(self.distances(k, points)?.iter().all(|d| *d <= ON_PART))
    }

    /// Whether each point lies inside the part's material.
    fn inside<K: Kernel<Shape = S>>(&self, k: &K, points: &[V3]) -> Result<Vec<bool>, String> {
        k.points_inside(&self.shape, &self.local(points))
            .map_err(kernel_error)
    }

    /// Where the segment from `from` to `to` crosses the part's faces: the
    /// fraction of the way and whether it enters there.
    fn crossings<K: Kernel<Shape = S>>(
        &self,
        k: &K,
        from: V3,
        to: V3,
    ) -> Result<Vec<(f64, bool)>, String> {
        k.segment_crossings(
            &self.shape,
            self.into.apply_point(from),
            self.into.apply_point(to),
        )
        .map_err(kernel_error)
    }

    /// The outward normal of `face` at the point nearest `near`.
    fn normal<K: Kernel<Shape = S>>(&self, k: &K, face: &FaceName, near: V3) -> Option<V3> {
        let found = k
            .face_point_normal(&self.shape, face, self.into.apply_point(near))
            .ok()?;
        unit(self.out.apply_vector(found.normal))
    }

    /// The edge's curve in the weld's coordinates.
    fn curve<K: Kernel<Shape = S>>(&self, k: &K, edge: &EdgeName) -> Result<CurveGeometry, String> {
        let curve = k.edge_geometry(&self.shape, edge).map_err(kernel_error)?;
        let p = |q: V3| self.out.apply_point(q);
        Ok(match curve {
            CurveGeometry::Line { start, end } => CurveGeometry::Line {
                start: p(start),
                end: p(end),
            },
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                start,
                end,
            } => CurveGeometry::Circle {
                center: p(center),
                normal: self.out.apply_vector(normal),
                radius,
                start: p(start),
                end: p(end),
            },
            CurveGeometry::Other { kind, start, end } => CurveGeometry::Other {
                kind,
                start: p(start),
                end: p(end),
            },
        })
    }

    /// The farthest the part reaches from `from`, mm (for rays).
    fn reach<K: Kernel<Shape = S>>(&self, k: &K, from: V3) -> f64 {
        let local = self.into.apply_point(from);
        match k.bounding_box(&self.shape) {
            Ok(Some(b)) => b.corners().map(|c| distance(c, local)).fold(0.0, f64::max) + 1.0,
            _ => 10.0 * MAX_SIZE,
        }
    }
}

/// A joint edge's path in the weld's coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Path {
    Line {
        start: V3,
        end: V3,
    },
    /// Counter-clockwise about `axis` from `start` by `sweep` radians.
    Arc {
        center: V3,
        axis: V3,
        radius: f64,
        start: V3,
        sweep: f64,
    },
}

impl Path {
    /// The path of an edge's curve; None for a curve neither straight nor
    /// circular.
    fn of(curve: &CurveGeometry) -> Option<Self> {
        match *curve {
            CurveGeometry::Line { start, end } => {
                (distance(start, end) > SAME_POINT).then_some(Path::Line { start, end })
            }
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                start,
                end,
            } => {
                let axis = unit(normal)?;
                let sweep = arc_sweep(center, axis, start, end);
                (radius > SAME_POINT).then_some(Path::Arc {
                    center,
                    axis,
                    radius,
                    start,
                    sweep,
                })
            }
            CurveGeometry::Other { .. } => None,
        }
    }

    pub(crate) fn length(&self) -> f64 {
        match *self {
            Path::Line { start, end } => distance(start, end),
            Path::Arc { radius, sweep, .. } => radius * sweep,
        }
    }

    /// Whether it is a whole circle.
    fn whole(&self) -> bool {
        matches!(*self, Path::Arc { sweep, .. } if sweep >= std::f64::consts::TAU - 1e-9)
    }

    /// The motion that takes the path's start to `s` mm along it, the
    /// section turned with it.
    fn motion(&self, s: f64) -> Transform {
        match *self {
            Path::Line { start, end } => {
                let t = unit(sub(end, start)).unwrap_or([1.0, 0.0, 0.0]);
                Transform::translation(scale(t, s))
            }
            Path::Arc {
                center,
                axis,
                radius,
                ..
            } => Transform::rotation(center, axis, s / radius).unwrap_or(Transform::IDENTITY),
        }
    }

    pub(crate) fn point(&self, s: f64) -> V3 {
        let start = match *self {
            Path::Line { start, .. } | Path::Arc { start, .. } => start,
        };
        self.motion(s).apply_point(start)
    }

    /// The unit tangent at `s`.
    fn tangent(&self, s: f64) -> V3 {
        match *self {
            Path::Line { start, end } => unit(sub(end, start)).unwrap_or([1.0, 0.0, 0.0]),
            Path::Arc { center, axis, .. } => {
                let p = self.point(s);
                unit(cross(axis, sub(p, center))).unwrap_or([1.0, 0.0, 0.0])
            }
        }
    }

    /// Points from `from` to `to` mm along it: a line's ends, an arc every
    /// 10 degrees.
    fn points(&self, from: f64, to: f64) -> Vec<V3> {
        match *self {
            Path::Line { .. } => vec![self.point(from), self.point(to)],
            Path::Arc { radius, .. } => {
                let steps = (((to - from) / radius) / ARC_STEP).ceil().max(1.0) as usize;
                (0..=steps)
                    .map(|i| self.point(from + (to - from) * i as f64 / steps as f64))
                    .collect()
            }
        }
    }

    /// Its piece from `from` to `to` mm along it as a curve.
    fn curve(&self, from: f64, to: f64) -> Curve3 {
        match *self {
            Path::Line { .. } => Curve3::Line {
                start: self.point(from),
                end: self.point(to),
            },
            Path::Arc {
                center,
                axis,
                radius,
                start,
                ..
            } => {
                let x_axis = unit(sub(start, center)).unwrap_or([1.0, 0.0, 0.0]);
                let closed = (to - from) >= std::f64::consts::TAU * radius - 1e-9;
                Curve3::Conic {
                    center,
                    normal: axis,
                    x_axis,
                    major: radius,
                    minor: radius,
                    start: from / radius,
                    end: to / radius,
                    closed,
                }
            }
        }
    }

    /// Its two ends.
    fn ends(&self) -> (V3, V3) {
        (self.point(0.0), self.point(self.length()))
    }
}

/// The angle (radians, in (0, 2π]) counter-clockwise about `axis` from
/// `start` to `end` round `center`; a whole turn when they are one point.
fn arc_sweep(center: V3, axis: V3, start: V3, end: V3) -> f64 {
    if distance(start, end) <= SAME_POINT {
        return std::f64::consts::TAU;
    }
    let (u, v) = (sub(start, center), sub(end, center));
    let angle = dot(cross(u, v), axis).atan2(dot(u, v));
    if angle <= 0.0 {
        angle + std::f64::consts::TAU
    } else {
        angle
    }
}

/// `v` without its component along the unit `n`, made a unit vector.
fn across(v: V3, n: V3) -> Option<V3> {
    unit(sub(v, scale(n, dot(v, n))))
}

/// Why an edge is no joint edge for the weld, or the weld does not fit it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Miss {
    /// Neither straight nor a circular arc.
    Curved,
    /// It does not lie on the other part.
    NotOnOther,
    /// The parts do not meet face to face there.
    NoContact,
    /// The other part's face does not reach under a fillet's toe.
    NoFace,
    /// The part's side face is shorter than the leg.
    NoSide,
    /// The bead would lie inside a part.
    NotOutside,
    /// It faces into a hollow the part closes round.
    Enclosed,
    /// The groove is deeper than the parts.
    TooDeep,
    /// A spot lies off the parts' overlap.
    SpotOff,
    /// The parts' thickness there cannot be found.
    NoThickness,
    /// There is no edge on its other side.
    NoOtherSide,
}

impl Miss {
    /// The words a person reads.
    pub(crate) fn words(self) -> &'static str {
        match self {
            Miss::Curved => "a weld runs only along straight or circular joint edges",
            Miss::NotOnOther => "the edge does not lie on the other part",
            Miss::NoContact => "the parts do not meet face to face at the edge",
            Miss::NoFace => {
                "the other part's face does not reach under the weld's toe; a fillet weld needs a \
                 corner between the parts"
            }
            Miss::NoSide => "the part's face at the edge is shorter than the weld's leg",
            Miss::NotOutside => "the weld would lie inside a part",
            Miss::Enclosed => "the edge faces into a hollow the part closes round",
            Miss::TooDeep => "the groove is deeper than the parts",
            Miss::SpotOff => "a spot lies off where the parts overlap",
            Miss::NoThickness => "the parts' thickness at the joint cannot be found",
            Miss::NoOtherSide => "the joint has no edge on its other side",
        }
    }
}

/// A joint edge: where the first part's contact face (normal `nf`, into
/// the other part) meets its side face (normal `ng`), the normals at the
/// path's start.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Joint {
    pub(crate) edge: EdgeName,
    pub(crate) path: Path,
    pub(crate) contact: FaceName,
    pub(crate) nf: V3,
    pub(crate) ng: V3,
}

impl Joint {
    /// Along the other part's face, away from the first part.
    fn d1(&self) -> V3 {
        across(self.ng, self.nf).unwrap_or(self.ng)
    }

    /// Up the side face, away from the other part.
    fn d2(&self) -> V3 {
        across(scale(self.nf, -1.0), self.ng).unwrap_or(scale(self.nf, -1.0))
    }

    /// The point, the unit vectors `d1`, `d2`, `nf` and the tangent `s` mm
    /// along the path.
    fn at(&self, s: f64) -> (V3, V3, V3, V3, V3) {
        let motion = self.path.motion(s);
        (
            self.path.point(s),
            motion.apply_vector(self.d1()),
            motion.apply_vector(self.d2()),
            motion.apply_vector(self.nf),
            self.path.tangent(s),
        )
    }
}

/// The joint edge `edge` of `part` on `other`, or why it is none.
fn joint_of<K: Kernel>(
    k: &K,
    part: &Part<K::Shape>,
    other: &Part<K::Shape>,
    edge: &EdgeName,
    other_box: Option<(V3, V3)>,
) -> Result<Result<Joint, Miss>, String> {
    let [f0, f1] = edge.faces();
    if f0 == f1 {
        return Ok(Err(Miss::NoContact));
    }
    let Some(path) = Path::of(&part.curve(k, edge)?) else {
        return Ok(Err(Miss::Curved));
    };
    let length = path.length();
    let samples: Vec<V3> = [0.0, 0.25, 0.5, 0.75, 1.0]
        .iter()
        .map(|f| path.point(f * length))
        .collect();
    // Quickly: every point within the other part's box.
    if let Some((low, high)) = other_box {
        let local = other.local(&samples);
        let within = local
            .iter()
            .all(|p| (0..3).all(|i| p[i] >= low[i] - ON_PART && p[i] <= high[i] + ON_PART));
        if !within {
            return Ok(Err(Miss::NotOnOther));
        }
    }
    if !other.on(k, &samples)? {
        return Ok(Err(Miss::NotOnOther));
    }
    // The normals in the middle, turned back to the start.
    let middle = samples[2];
    let (Some(n0), Some(n1)) = (part.normal(k, f0, middle), part.normal(k, f1, middle)) else {
        return Ok(Err(Miss::NoContact));
    };
    let probes = [
        add(middle, sub(scale(n0, STEP), scale(n1, STEP))),
        add(middle, sub(scale(n1, STEP), scale(n0, STEP))),
    ];
    let inside = other.inside(k, &probes)?;
    let (contact, nf, ng) = match (inside[0], inside[1]) {
        (true, false) => (f0.clone(), n0, n1),
        (false, true) => (f1.clone(), n1, n0),
        _ => return Ok(Err(Miss::NoContact)),
    };
    let back = path.motion(length / 2.0);
    let back = inverse(&back);
    Ok(Ok(Joint {
        edge: edge.clone(),
        path,
        contact,
        nf: unit(back.apply_vector(nf)).unwrap_or(nf),
        ng: unit(back.apply_vector(ng)).unwrap_or(ng),
    }))
}

/// A weld's section at a path's start: its frame and its outline there.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Section {
    pub(crate) frame: SketchFrame,
    pub(crate) outline: Vec<[f64; 2]>,
}

impl Section {
    /// The outline's area.
    pub(crate) fn area(&self) -> f64 {
        polygon_area(&self.outline).abs()
    }

    /// The outline's centroid in the weld's coordinates.
    fn centroid(&self) -> V3 {
        self.frame.point(polygon_centroid(&self.outline))
    }

    /// The section moved by `motion`.
    fn moved(&self, motion: &Transform) -> Section {
        Section {
            frame: SketchFrame {
                origin: motion.apply_point(self.frame.origin),
                x_axis: motion.apply_vector(self.frame.x_axis),
                y_axis: motion.apply_vector(self.frame.y_axis),
            },
            outline: self.outline.clone(),
        }
    }
}

/// The signed area of a closed polygon (positive counter-clockwise).
pub(crate) fn polygon_area(points: &[[f64; 2]]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// The centroid of a closed polygon.
pub(crate) fn polygon_centroid(points: &[[f64; 2]]) -> [f64; 2] {
    let n = points.len();
    let area = polygon_area(points);
    if area.abs() < 1e-12 {
        let k = n.max(1) as f64;
        return [
            points.iter().map(|p| p[0]).sum::<f64>() / k,
            points.iter().map(|p| p[1]).sum::<f64>() / k,
        ];
    }
    let (mut x, mut y) = (0.0, 0.0);
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        let c = a[0] * b[1] - b[0] * a[1];
        x += (a[0] + b[0]) * c;
        y += (a[1] + b[1]) * c;
    }
    [x / (6.0 * area), y / (6.0 * area)]
}

/// A fillet's outline in its frame (x along `d1`, y across it towards
/// `d2`): the corner, the toe on the other part, the toe on the side face.
pub(crate) fn fillet_outline(leg: f64, d1: V3, d2: V3) -> Option<(V3, Vec<[f64; 2]>)> {
    let y = across(d2, d1)?;
    let (c, s) = (dot(d2, d1), dot(d2, y));
    (s > 1e-6).then(|| (y, vec![[0.0, 0.0], [leg, 0.0], [leg * c, leg * s]]))
}

/// A groove's outline in its frame (x along `nf`, across the joint; y
/// into the depth): the V of `angle` opened by `gap`, `depth` deep.
pub(crate) fn groove_outline(depth: f64, angle: f64, gap: f64) -> Vec<[f64; 2]> {
    let top = gap / 2.0 + depth * (angle / 2.0).tan();
    let root = gap / 2.0;
    if root <= 1e-9 {
        vec![[-top, 0.0], [top, 0.0], [0.0, depth]]
    } else {
        vec![[-top, 0.0], [top, 0.0], [root, depth], [-root, depth]]
    }
}

/// The weld's pieces along a joint `length` long: (from, to) mm along it.
/// A continuous weld is one; an intermittent one `l` long at `pitch`,
/// centred; spots (`from == to`) `pitch` apart at least `end` from the
/// ends, centred.
pub(crate) fn pieces(
    length: f64,
    intermittent: Option<(f64, f64)>,
    spots: Option<(f64, f64)>,
) -> Vec<(f64, f64)> {
    if let Some((pitch, end)) = spots {
        let usable = length - 2.0 * end;
        let n = if usable < 0.0 {
            1
        } else {
            (usable / pitch + 1e-9).floor() as usize + 1
        };
        let first = length / 2.0 - (n - 1) as f64 * pitch / 2.0;
        return (0..n)
            .map(|k| {
                let s = first + k as f64 * pitch;
                (s, s)
            })
            .collect();
    }
    match intermittent {
        None => vec![(0.0, length)],
        Some((l, _)) if l >= length => vec![(0.0, length)],
        Some((l, pitch)) => {
            let n = ((length - l) / pitch + 1e-9).floor() as usize + 1;
            let span = (n - 1) as f64 * pitch + l;
            let first = (length - span) / 2.0;
            (0..n)
                .map(|k| {
                    let s = first + k as f64 * pitch;
                    (s, s + l)
                })
                .collect()
        }
    }
}

/// Whether the paths' ends close loops (each met by another's, a whole
/// circle by itself).
pub(crate) fn closes(paths: &[Path]) -> bool {
    if paths.is_empty() {
        return false;
    }
    if paths.iter().all(Path::whole) {
        return true;
    }
    let ends: Vec<V3> = paths
        .iter()
        .filter(|p| !p.whole())
        .flat_map(|p| {
            let (a, b) = p.ends();
            [a, b]
        })
        .collect();
    ends.iter().enumerate().all(|(i, p)| {
        let met = ends
            .iter()
            .enumerate()
            .filter(|(j, q)| *j != i && distance(*p, **q) < SAME_POINT)
            .count();
        met % 2 == 1
    })
}

/// A closed polygon of lines `c<first>` … in the frame's coordinates,
/// counter-clockwise.
fn polygon(first: u32, outline: &[[f64; 2]]) -> ProfileRegion {
    let mut points = outline.to_vec();
    if polygon_area(&points) < 0.0 {
        points.reverse();
    }
    let n = points.len() as u32;
    let id = |i: u32| curve(first + (i % n));
    let segments: Vec<ProfileSegment> = (0..n)
        .map(|i| ProfileSegment {
            key: SegmentKey::between(id(i), id(i + n - 1), id(i + 1)),
            geometry: SegmentGeometry::Line {
                start: points[i as usize],
                end: points[((i + 1) % n) as usize],
            },
        })
        .collect();
    let key = RegionKey::new(segments.iter().map(|s| s.key.clone())).expect("a loop has segments");
    ProfileRegion {
        key,
        loops: vec![ProfileLoop { segments }],
    }
}

/// A circle of `diameter` at the frame's origin, the curve `c<first>`.
fn circle(first: u32, diameter: f64) -> ProfileRegion {
    let segment = ProfileSegment {
        key: SegmentKey::closed(curve(first)),
        geometry: SegmentGeometry::Circle {
            center: [0.0, 0.0],
            radius: diameter / 2.0,
            start: 0.0,
        },
    };
    let key = RegionKey::new([segment.key.clone()]).expect("a loop has segments");
    ProfileRegion {
        key,
        loops: vec![ProfileLoop {
            segments: vec![segment],
        }],
    }
}

/// A joint and what of the weld goes along it.
struct Laid {
    joint: Joint,
    /// The section at the path's start (none for spots).
    section: Option<Section>,
}

/// The weld's section at a joint's start, checked against the parts.
fn section_of<K: Kernel>(
    k: &K,
    values: &Values,
    joint: &Joint,
    part: &Part<K::Shape>,
    other: &Part<K::Shape>,
    found: bool,
) -> Result<Result<Option<Section>, Miss>, String> {
    let size = values.size;
    let length = joint.path.length();
    let (m, d1, d2, nf, _) = joint.at(length / 2.0);
    let (p0, d1s, d2s, nfs, _) = joint.at(0.0);
    match values.kind {
        WeldType::Fillet => {
            if dot(d1, d2) < -0.98 {
                return Ok(Err(Miss::NoFace));
            }
            if !other.on(k, &[add(m, scale(d1, size))])? {
                return Ok(Err(Miss::NoFace));
            }
            if !part.on(k, &[add(m, scale(d2, size))])? {
                return Ok(Err(Miss::NoSide));
            }
            let centre = add(m, scale(add(d1, d2), size / 3.0));
            if other.inside(k, &[centre])?[0] || part.inside(k, &[centre])?[0] {
                return Ok(Err(Miss::NotOutside));
            }
            if found {
                // A hollow the part closes round (a tube's bore): a ray from
                // the toe on along d1, just above the other part's face,
                // meets the part again.
                let from = add(add(m, scale(d1, size)), scale(nf, -STEP));
                let reach = part.reach(k, from);
                if !part
                    .crossings(k, from, add(from, scale(d1, reach)))?
                    .is_empty()
                {
                    return Ok(Err(Miss::Enclosed));
                }
            }
            let Some((y, outline)) = fillet_outline(size, d1s, d2s) else {
                return Ok(Err(Miss::NoFace));
            };
            Ok(Ok(Some(Section {
                frame: SketchFrame {
                    origin: p0,
                    x_axis: d1s,
                    y_axis: y,
                },
                outline,
            })))
        }
        WeldType::Groove => {
            let Some(depth_dir) = across(scale(joint.ng, -1.0), joint.nf) else {
                return Ok(Err(Miss::NoContact));
            };
            let motion = joint.path.motion(length / 2.0);
            let y_mid = motion.apply_vector(depth_dir);
            let deep = size - STEP;
            let probes = [
                add(add(m, scale(nf, -STEP)), scale(y_mid, deep)),
                add(add(m, scale(nf, STEP)), scale(y_mid, deep)),
            ];
            if !part.inside(k, &probes[..1])?[0] || !other.inside(k, &probes[1..])?[0] {
                return Ok(Err(Miss::TooDeep));
            }
            Ok(Ok(Some(Section {
                frame: SketchFrame {
                    origin: p0,
                    x_axis: nfs,
                    y_axis: depth_dir,
                },
                outline: groove_outline(size, values.angle, values.gap),
            })))
        }
        WeldType::Spot => {
            // The overlap: the first spot place in from the edge on both
            // parts' faces.
            let c = add(m, scale(d1, -size));
            if !other.on(k, &[c])? || !part.on(k, &[c])? {
                return Ok(Err(Miss::SpotOff));
            }
            Ok(Ok(None))
        }
        WeldType::Stake => {
            // The first part's thickness across the joint, the other's
            // through it.
            let reach = part.reach(k, m).max(other.reach(k, m));
            let into_part = add(add(m, scale(nf, -STEP)), scale(d1, -STEP));
            let width = part
                .crossings(k, into_part, add(into_part, scale(d1, -reach)))?
                .into_iter()
                .find(|(_, enters)| !enters)
                .map(|(t, _)| STEP + t * reach);
            let into_other = add(add(m, scale(nf, STEP)), scale(d1, -STEP));
            let through = other
                .crossings(k, into_other, add(into_other, scale(nf, reach)))?
                .into_iter()
                .find(|(_, enters)| !enters)
                .map(|(t, _)| STEP + t * reach);
            let (Some(width), Some(through)) = (width, through) else {
                return Ok(Err(Miss::NoThickness));
            };
            let u = width / 2.0;
            let half = size / 2.0;
            Ok(Ok(Some(Section {
                frame: SketchFrame {
                    origin: p0,
                    x_axis: scale(d1s, -1.0),
                    y_axis: nfs,
                },
                outline: vec![
                    [u - half, -size],
                    [u + half, -size],
                    [u + half, through],
                    [u - half, through],
                ],
            })))
        }
    }
}

/// The joint edge across the first part from `joint`: of `candidates`
/// (the part's joint edges), one on the same contact face running the
/// same way, its `d1` the opposite, nearest to it.
fn opposite<'j>(joint: &Joint, candidates: &'j [Joint]) -> Option<&'j Joint> {
    let length = joint.path.length();
    let (m, d1, _, _, t) = joint.at(length / 2.0);
    candidates
        .iter()
        .filter(|c| c.edge != joint.edge && c.contact == joint.contact)
        .filter(|c| {
            let (_, d1c, _, _, tc) = c.at(c.path.length() / 2.0);
            dot(d1c, d1) < -0.9 && dot(tc, t).abs() > 0.99
        })
        .min_by(|a, b| {
            let da = distance(a.path.point(a.path.length() / 2.0), m);
            let db = distance(b.path.point(b.path.length() / 2.0), m);
            da.total_cmp(&db)
        })
}

/// The part's joint edges on the other part (each with why it is none).
fn all_joints<K: Kernel>(
    k: &K,
    part: &Part<K::Shape>,
    other: &Part<K::Shape>,
) -> Result<Vec<Result<Joint, Miss>>, String> {
    let other_box = k
        .bounding_box(&other.shape)
        .ok()
        .flatten()
        .map(|b| (b.min, b.max));
    let mut out = Vec::new();
    for info in k.edges(&part.shape).map_err(kernel_error)? {
        let Some(name) = info.name else {
            continue;
        };
        let Ok(edge) = name.parse::<EdgeName>() else {
            continue;
        };
        out.push(joint_of(k, part, other, &edge, other_box)?);
    }
    Ok(out)
}

/// A refusal at an edge: the words a person reads with the edge's place,
/// and the agents' detail naming it.
fn refused(miss: Miss, body: BodyUid, edge: &EdgeName) -> String {
    crate::notice::placed(
        miss.words(),
        crate::notice::NoticePlace::edge(edge.to_string()).in_body(&body.to_string()),
        format!("edge {edge} of {body}: {}", miss.words()),
    )
}

impl<K: Kernel> Evaluate<K> for WeldDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let values = Values::new(self, &mut |id| ctx.param(id))?;
        let part = Part::read(ctx, self.body, self.links.get(&self.body))?;
        let other = Part::read(ctx, self.other, self.links.get(&self.other))?;
        let k = ctx.kernel;
        let found = self.edges.is_empty();
        let solid = self.bead == WeldBead::Solid;
        if self.kind == WeldType::Groove && solid && (part.linked || other.linked) {
            return Err(
                "a solid groove weld cuts its preparation into both parts, so both must be \
                 parts of the weld's own component"
                    .to_owned(),
            );
        }
        // The joint edges.
        let candidates = all_joints(k, &part, &other)?;
        let usable: Vec<Joint> = candidates.iter().filter_map(|c| c.clone().ok()).collect();
        // The edges the weld's side starts from: those picked, or found.
        let picked: Vec<Joint> = if found {
            let mut ok: Vec<Joint> = Vec::new();
            let mut first_miss = None;
            for candidate in &candidates {
                match candidate {
                    Ok(j) => match section_of(k, &values, j, &part, &other, true)? {
                        Ok(_) => ok.push(j.clone()),
                        Err(miss) => {
                            first_miss.get_or_insert(miss);
                        }
                    },
                    Err(miss) if *miss != Miss::NotOnOther => {
                        first_miss.get_or_insert(*miss);
                    }
                    Err(_) => {}
                }
            }
            if ok.is_empty() {
                let why = match first_miss {
                    Some(miss) if miss != Miss::Enclosed => format!(": {}", miss.words()),
                    _ => String::new(),
                };
                return Err(format!(
                    "no edge of the part lies on the other part where this weld fits{why}"
                ));
            }
            if self.kind == WeldType::Fillet {
                ok
            } else {
                // The joint's longest edge.
                let longest = ok
                    .iter()
                    .max_by(|a, b| a.path.length().total_cmp(&b.path.length()))
                    .cloned()
                    .expect("one at least");
                vec![longest]
            }
        } else {
            let names = ctx.edges_on(self.body, &part.shape, &self.edges)?;
            let other_box = k
                .bounding_box(&other.shape)
                .ok()
                .flatten()
                .map(|b| (b.min, b.max));
            let mut picked = Vec::with_capacity(names.len());
            for name in &names {
                match joint_of(k, &part, &other, name, other_box)? {
                    Ok(joint) => picked.push(joint),
                    Err(miss) => return Err(refused(miss, self.body, name)),
                }
            }
            picked
        };
        // A found fillet welds every joint edge; otherwise the side picks.
        let sided = found && self.kind == WeldType::Fillet;
        let mut joints = Vec::with_capacity(picked.len());
        for joint in picked {
            let far = if sided || self.side == WeldSides::Arrow {
                None
            } else {
                Some(
                    opposite(&joint, &usable)
                        .cloned()
                        .ok_or_else(|| refused(Miss::NoOtherSide, self.body, &joint.edge))?,
                )
            };
            if sided || self.side != WeldSides::Other {
                joints.push(joint);
            }
            joints.extend(far);
        }
        let mut unique: Vec<Joint> = Vec::with_capacity(joints.len());
        for joint in joints {
            if !unique.iter().any(|u| u.edge == joint.edge) {
                unique.push(joint);
            }
        }
        let joints = unique;
        // Each joint's section, checked.
        let mut laid = Vec::with_capacity(joints.len());
        for joint in joints {
            let section = match section_of(k, &values, &joint, &part, &other, false)? {
                Ok(section) => section,
                Err(miss) => return Err(refused(miss, self.body, &joint.edge)),
            };
            laid.push(Laid { joint, section });
        }
        // The pieces along each joint.
        let spots = (values.kind == WeldType::Spot).then_some((values.spot_pitch, values.size));
        let mut runs = WeldRuns {
            edges: laid.iter().map(|l| l.joint.edge.to_string()).collect(),
            closed: closes(&laid.iter().map(|l| l.joint.path).collect::<Vec<_>>()),
            ..WeldRuns::default()
        };
        let mut placed: Vec<(usize, f64, f64)> = Vec::new();
        for (i, l) in laid.iter().enumerate() {
            for (from, to) in pieces(l.joint.path.length(), values.intermittent, spots) {
                placed.push((i, from, to));
            }
        }
        if placed.len() > MAX_PIECES {
            return Err(format!(
                "the weld has {} welds or spots, more than {MAX_PIECES}; make its pitch larger",
                placed.len()
            ));
        }
        // The shapes, their curves and the totals.
        let mut shapes: Vec<K::Shape> = Vec::new();
        let mut curves: Vec<Curve3> = Vec::new();
        let mut lines: Vec<Vec<V3>> = Vec::new();
        let mut volume = 0.0;
        for (n, (i, from, to)) in placed.iter().copied().enumerate() {
            let l = &laid[i];
            let path = l.joint.path;
            let first = 1 + CURVE_STRIDE * n as u32;
            if values.kind == WeldType::Spot {
                let (p, d1, _, nf, t) = l.joint.at(from);
                let c = add(p, scale(d1, -values.size));
                runs.pieces.push(WeldPiece {
                    edge: i,
                    length: 0.0,
                    at: c,
                });
                runs.spots += 1;
                let radius = values.size / 2.0;
                runs.section = std::f64::consts::PI * radius * radius;
                curves.push(Curve3::Conic {
                    center: c,
                    normal: nf,
                    x_axis: d1,
                    major: radius,
                    minor: radius,
                    start: 0.0,
                    end: std::f64::consts::TAU,
                    closed: true,
                });
                lines.push(
                    Path::of(&CurveGeometry::Circle {
                        center: c,
                        normal: nf,
                        radius,
                        start: add(c, scale(d1, radius)),
                        end: add(c, scale(d1, radius)),
                    })
                    .map_or_else(Vec::new, |p| p.points(0.0, p.length())),
                );
                if solid {
                    // Its normal along `nf`: the kernel starts an extrusion
                    // along the sketch's normal.
                    let (frame, _) = facing(
                        SketchFrame {
                            origin: c,
                            x_axis: d1,
                            y_axis: t,
                        },
                        &[],
                        nf,
                    );
                    let height = values.size / 2.0;
                    shapes.push(extrude(
                        ctx,
                        frame,
                        &[circle(first, values.size)],
                        nf,
                        -height / 2.0,
                        height,
                    )?);
                }
                continue;
            }
            let section = l
                .section
                .as_ref()
                .expect("a section of a weld along a joint");
            let length = to - from;
            runs.pieces.push(WeldPiece {
                edge: i,
                length,
                at: path.point((from + to) / 2.0),
            });
            runs.length += length;
            curves.push(path.curve(from, to));
            lines.push(path.points(from, to));
            let area = section.area();
            runs.section = area;
            volume += match path {
                Path::Line { .. } => area * length,
                Path::Arc {
                    center,
                    axis,
                    radius,
                    ..
                } => {
                    // Pappus: the centroid's way round the axis.
                    area * off_axis(section.centroid(), center, axis) * length / radius
                }
            };
            if solid {
                let here = section.moved(&path.motion(from));
                let (frame, outline) = facing(here.frame, &here.outline, path.tangent(from));
                let region = polygon(first, &outline);
                let shape = match path {
                    Path::Line { .. } => {
                        extrude(ctx, frame, &[region], path.tangent(from), 0.0, length)?
                    }
                    Path::Arc {
                        center,
                        axis,
                        radius,
                        ..
                    } => k
                        .revolve(&RevolveSpec {
                            feature: ctx.uid,
                            frame,
                            regions: &[region],
                            axis: Axis {
                                origin: center,
                                direction: axis,
                            },
                            angle1: length / radius,
                            angle2: None,
                            target: None,
                        })
                        .map_err(kernel_error)?,
                };
                shapes.push(shape);
            }
        }
        // A continuous fillet wrapped round the joint's convex corners.
        if values.kind == WeldType::Fillet && values.intermittent.is_none() {
            let mut n = placed.len();
            for (a, la) in laid.iter().enumerate() {
                for lb in laid.iter().skip(a + 1) {
                    let Some(wrap) = corner_wrap(la, lb) else {
                        continue;
                    };
                    volume += wrap.volume;
                    if solid {
                        let region = polygon(1 + CURVE_STRIDE * n as u32, &wrap.section.outline);
                        n += 1;
                        shapes.push(
                            k.revolve(&RevolveSpec {
                                feature: ctx.uid,
                                frame: wrap.section.frame,
                                regions: &[region],
                                axis: wrap.axis,
                                angle1: wrap.angle,
                                angle2: None,
                                target: None,
                            })
                            .map_err(kernel_error)?,
                        );
                    }
                }
            }
        }
        let mut changes = Vec::new();
        if solid && !shapes.is_empty() {
            let bead = if shapes.len() == 1 {
                shapes.remove(0)
            } else {
                let refs: Vec<&K::Shape> = shapes.iter().collect();
                k.unite(&refs).map_err(kernel_error)?
            };
            if let Ok(measured) = k.mass_properties(&bead)
                && measured.volume.is_finite()
                && measured.volume > 0.0
                && values.kind.fills()
            {
                volume = measured.volume;
            }
            if values.kind == WeldType::Groove {
                // The preparation out of both parts.
                changes.extend(apply_tool(
                    ctx,
                    BooleanOp::Cut,
                    &[
                        (part.uid, part.shape.clone()),
                        (other.uid, other.shape.clone()),
                    ],
                    &bead,
                    "weld",
                )?);
            }
            changes.push(BodyChange::Set(ctx.new_body(), bead));
        }
        runs.volume = if values.kind.fills() { volume } else { 0.0 };
        let uid = ctx.uid;
        let curve = (!solid).then(|| {
            curves
                .into_iter()
                .enumerate()
                .map(|(i, curve)| PathCurve {
                    name: format!("{uid}:curve{}", i + 1),
                    curve,
                })
                .collect()
        });
        Ok(FeatureOutput {
            changes,
            curve,
            inputs: Some(FeatureInputs {
                edges: lines,
                weld: Some(runs),
            }),
            ..FeatureOutput::default()
        })
    }
}

/// The section's frame and outline turned, when need be, so that the
/// frame's normal runs along `along`: the kernel offsets an extrusion's
/// start along the sketch's normal. Its y axis and the outline's y are
/// then reversed: the same section in space.
fn facing(frame: SketchFrame, outline: &[[f64; 2]], along: V3) -> (SketchFrame, Vec<[f64; 2]>) {
    if dot(frame.normal(), along) >= 0.0 {
        return (frame, outline.to_vec());
    }
    (
        SketchFrame {
            y_axis: scale(frame.y_axis, -1.0),
            ..frame
        },
        outline.iter().map(|p| [p[0], -p[1]]).collect(),
    )
}

/// The distance of `point` from the axis through `origin` along the unit
/// `axis`.
fn off_axis(point: V3, origin: V3, axis: V3) -> f64 {
    let v = sub(point, origin);
    norm(sub(v, scale(axis, dot(v, axis))))
}

/// A fillet's bead revolved round a convex corner of the joint.
struct Wrap {
    section: Section,
    axis: Axis,
    angle: f64,
    volume: f64,
}

/// The wrap round the corner where straight joints `a` and `b` meet, when
/// it is convex and both side faces stand alike on the other part.
fn corner_wrap(a: &Laid, b: &Laid) -> Option<Wrap> {
    let (Path::Line { .. }, Path::Line { .. }) = (a.joint.path, b.joint.path) else {
        return None;
    };
    let (sa, sb) = (a.section.as_ref()?, b.section.as_ref()?);
    let la = a.joint.path.length();
    let (a0, a1) = a.joint.path.ends();
    let (b0, b1) = b.joint.path.ends();
    let (ta, tb) = (a.joint.path.tangent(0.0), b.joint.path.tangent(0.0));
    let (minus_a, minus_b) = (scale(ta, -1.0), scale(tb, -1.0));
    // The shared corner, where along `a` it is, and from it the way back
    // along each joint.
    let (corner, sa_at, back_a, back_b) = if distance(a1, b0) < SAME_POINT {
        (a1, la, minus_a, tb)
    } else if distance(a0, b1) < SAME_POINT {
        (a0, 0.0, ta, minus_b)
    } else if distance(a1, b1) < SAME_POINT {
        (a1, la, minus_a, minus_b)
    } else if distance(a0, b0) < SAME_POINT {
        (a0, 0.0, ta, tb)
    } else {
        return None;
    };
    let (d1a, d1b) = (a.joint.d1(), b.joint.d1());
    // Convex: each bead turns away from the other joint.
    if dot(d1b, back_a) >= -1e-6 || dot(d1a, back_b) >= -1e-6 {
        return None;
    }
    let turn = cross(d1a, d1b);
    let axis = unit(turn)?;
    if dot(sa.frame.y_axis, axis).abs() < 0.999 || dot(sb.frame.y_axis, axis).abs() < 0.999 {
        return None;
    }
    let angle = dot(d1a, d1b).clamp(-1.0, 1.0).acos();
    if angle < 1e-6 {
        return None;
    }
    let section = sa.moved(&a.joint.path.motion(sa_at));
    let r = off_axis(section.centroid(), corner, axis);
    Some(Wrap {
        volume: section.area() * r * angle,
        section,
        axis: Axis {
            origin: corner,
            direction: axis,
        },
        angle,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn a_right_fillet_is_half_its_leg_squared() {
        let (y, outline) = fillet_outline(5.0, [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]).unwrap();
        assert_eq!(y, [0.0, 0.0, 1.0]);
        assert!(near(polygon_area(&outline).abs(), 12.5));
        let c = polygon_centroid(&outline);
        assert!(near(c[0], 5.0 / 3.0) && near(c[1], 5.0 / 3.0));
        // Faces in line: no corner.
        assert!(fillet_outline(5.0, [0.0, -1.0, 0.0], [0.0, -1.0, 0.0]).is_none());
    }

    #[test]
    fn a_groove_is_its_v_opened_by_the_gap() {
        // 60°, 6 deep, no gap: a triangle 2 6 tan 30° wide.
        let v = groove_outline(6.0, DEFAULT_ANGLE, 0.0);
        assert_eq!(v.len(), 3);
        let top = 6.0 * (30f64).to_radians().tan();
        assert!(near(polygon_area(&v).abs(), top * 6.0));
        // A 2 mm gap: a trapezoid.
        let v = groove_outline(6.0, DEFAULT_ANGLE, 2.0);
        assert_eq!(v.len(), 4);
        assert!(near(
            polygon_area(&v).abs(),
            (2.0 * (top + 1.0) + 2.0) / 2.0 * 6.0
        ));
        // A square groove: the gap's rectangle.
        let v = groove_outline(6.0, 0.0, 2.0);
        assert!(near(polygon_area(&v).abs(), 12.0));
    }

    #[test]
    fn a_section_faces_the_way_it_is_extruded() {
        // x along -y, y along -x: the normal is -z, against an extrusion up z.
        let frame = SketchFrame {
            origin: [0.0, -5.0, 0.0],
            x_axis: [0.0, -1.0, 0.0],
            y_axis: [-1.0, 0.0, 0.0],
        };
        let outline = vec![[0.0, 0.0], [5.0, 0.0], [0.0, 5.0]];
        let (turned, mirrored) = facing(frame, &outline, [0.0, 0.0, 1.0]);
        assert_eq!(turned.y_axis, [1.0, -0.0, -0.0]);
        assert!(dot(turned.normal(), [0.0, 0.0, 1.0]) > 0.0);
        // The same points in space.
        for (a, b) in outline.iter().zip(&mirrored) {
            assert!(distance(frame.point(*a), turned.point(*b)) < 1e-12);
        }
        // Already along it: as it was.
        let (same, kept) = facing(frame, &outline, [0.0, 0.0, -1.0]);
        assert_eq!((same, kept), (frame, outline));
    }

    #[test]
    fn intermittent_welds_and_spots_are_centred() {
        assert_eq!(pieces(100.0, None, None), vec![(0.0, 100.0)]);
        // 30 long at 50: 100 takes two, 80 apart in all, from 10.
        assert_eq!(
            pieces(100.0, Some((30.0, 50.0)), None),
            vec![(10.0, 40.0), (60.0, 90.0)]
        );
        // A joint shorter than a weld is welded whole.
        assert_eq!(pieces(20.0, Some((30.0, 50.0)), None), vec![(0.0, 20.0)]);
        // Spots 20 apart at least 5 from the ends of 100: 5 spots, 80
        // apart in all, centred.
        let s = pieces(100.0, None, Some((20.0, 5.0)));
        assert_eq!(s.len(), 5);
        assert!(near(s[0].0, 10.0) && near(s[4].0, 90.0));
        // Too short for two: one in the middle.
        assert_eq!(pieces(8.0, None, Some((20.0, 5.0))), vec![(4.0, 4.0)]);
    }

    #[test]
    fn loops_close_and_arcs_sweep() {
        let line = |a: V3, b: V3| Path::Line { start: a, end: b };
        let square = [
            line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            line([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
            line([10.0, 10.0, 0.0], [0.0, 10.0, 0.0]),
            line([0.0, 10.0, 0.0], [0.0, 0.0, 0.0]),
        ];
        assert!(closes(&square));
        assert!(!closes(&square[..3]));
        let z = [0.0, 0.0, 1.0];
        assert!(near(
            arc_sweep([0.0; 3], z, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            std::f64::consts::FRAC_PI_2
        ));
        assert!(near(
            arc_sweep([0.0; 3], z, [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            3.0 * std::f64::consts::FRAC_PI_2
        ));
        let ring = Path::Arc {
            center: [0.0; 3],
            axis: z,
            radius: 10.0,
            start: [10.0, 0.0, 0.0],
            sweep: std::f64::consts::TAU,
        };
        assert!(closes(&[ring]));
        assert!(near(ring.length(), 20.0 * std::f64::consts::PI));
        let quarter = ring.point(5.0 * std::f64::consts::PI);
        assert!(distance(quarter, [0.0, 10.0, 0.0]) < 1e-9);
    }

    #[test]
    fn a_square_posts_corner_is_wrapped_by_a_quarter_cone() {
        // A post's two bottom edges meeting at (15, -15, 0): along +x at
        // y = -15 (its bead towards -y) and along +y at x = 15 (towards +x).
        let joint = |start: V3, end: V3, ng: V3| Laid {
            section: {
                let d1 = ng;
                let (y, outline) = fillet_outline(5.0, d1, [0.0, 0.0, 1.0]).unwrap();
                Some(Section {
                    frame: SketchFrame {
                        origin: start,
                        x_axis: d1,
                        y_axis: y,
                    },
                    outline,
                })
            },
            joint: Joint {
                edge: EdgeName::new(
                    "F1:side0".parse().unwrap(),
                    format!("F1:side{}", if ng[0] > 0.0 { 1 } else { 3 })
                        .parse()
                        .unwrap(),
                ),
                path: Path::Line { start, end },
                contact: "F1:bottom".parse().unwrap(),
                nf: [0.0, 0.0, -1.0],
                ng,
            },
        };
        let a = joint([-15.0, -15.0, 0.0], [15.0, -15.0, 0.0], [0.0, -1.0, 0.0]);
        let b = joint([15.0, -15.0, 0.0], [15.0, 15.0, 0.0], [1.0, 0.0, 0.0]);
        let wrap = corner_wrap(&a, &b).expect("a convex corner");
        assert!(near(wrap.angle, std::f64::consts::FRAC_PI_2));
        assert_eq!(wrap.axis.origin, [15.0, -15.0, 0.0]);
        assert!(distance(wrap.axis.direction, [0.0, 0.0, 1.0]) < 1e-12);
        // A quarter of a cone 5 across and 5 high.
        assert!((wrap.volume - std::f64::consts::PI * 125.0 / 12.0).abs() < 1e-9);
        // An inside corner (the beads turned towards each other) is not.
        let c = joint([15.0, -15.0, 0.0], [15.0, 15.0, 0.0], [-1.0, 0.0, 0.0]);
        assert!(corner_wrap(&a, &c).is_none());
    }

    #[test]
    fn fields_are_checked_against_the_kind() {
        let def = |more: serde_json::Value| -> WeldDef<f64> {
            let mut value = serde_json::json!({
                "kind": "fillet", "body": "F1.b0", "other": "F2.b0", "size": 5
            });
            for (key, v) in more.as_object().unwrap() {
                value[key] = v.clone();
            }
            serde_json::from_value(value).unwrap()
        };
        assert!(def(serde_json::json!({})).check_fields().is_ok());
        assert_eq!(
            def(serde_json::json!({"angle": 1.0}))
                .check_fields()
                .unwrap_err(),
            "only a groove weld has an angle"
        );
        assert_eq!(
            def(serde_json::json!({"length": 30}))
                .check_fields()
                .unwrap_err(),
            "an intermittent weld needs both its length and its pitch"
        );
        assert_eq!(
            def(serde_json::json!({"kind": "spot", "side": "both"}))
                .check_fields()
                .unwrap_err(),
            "a spot or stake weld has no other side"
        );
        assert_eq!(
            def(serde_json::json!({"process": " 135"}))
                .check_fields()
                .unwrap_err(),
            "a weld's process is a text of 1 to 200 characters"
        );
    }
}
