// SPDX-License-Identifier: MIT
//! Joint features (mitcad#55): timeline features that connect occurrences
//! and place them (see `crate::joints` for the kinematics and what
//! recompute does with them).
//!
//! - `joint`: origin `a` on geometry of one occurrence joined to origin
//!   `b` on another's, with a kind ([`JointKind`]: its free motions), an
//!   offset along and an angle about the joint's z axis, a flip, limits
//!   of the free motions and the values they are driven to (its
//!   position);
//! - `as_built_joint`: two occurrences joined where they are: the relative
//!   placement recorded when it was made, with an optional origin that
//!   sets the frame of the free motions;
//! - `joint_origin`: a frame on geometry of the feature's component (a
//!   construction feature; its datum is a plane with that frame), for
//!   joints to use;
//! - `rigid_group`: occurrences that move as one, held where they were
//!   when it was made (mitcad#2946).
//!
//! Occurrence paths are relative to the feature's component (`O1/O4`; the
//! empty path is that component's own geometry). A joint's geometry is in
//! the component its path ends in.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::construction::datum_kind;
use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::pattern::none;
use super::{
    CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References, ValueInput,
    is_false,
};
use crate::datum::{Datum, DatumPlane, Vec3};
use crate::ids::OccurrenceUid;
use crate::joints::{self, JointKind, Motion, SlideAxis};
use crate::kernel::Kernel;
use crate::parameters::{ParamId, Parameters};
use crate::transform::Transform;

pub use mitcad_model_base::occurrence::OccurrencePath;

/// Parts of a joint origin's frame given instead of the resolved ones, in
/// the component's coordinates (mm, directions); `shift` then moves the
/// origin along the frame's own axes as they are after the override (mm),
/// so it follows geometry that moves (BUILD's corner on a profile's end,
/// mitcad#417).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_axis: Option<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis: Option<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<Vec3>,
    /// The origin and the axes in the resolved frame's own axes instead
    /// (mitcad#2286), so that they move and turn with the plane or face
    /// the frame is on; given, it takes the place of `origin`, `z_axis`
    /// and `x_axis`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative: Option<RelativeFrame>,
}

/// A frame override's origin and axes in the resolved frame's own axes
/// (mitcad#2286: BUILD's parts on a plane or a face): `origin` (mm),
/// `z_axis` and `x_axis` (directions) as [`FrameOverride`]'s, measured from
/// the resolved frame, or with `nearest` from the point of its x-y plane
/// nearest to the component's origin (with the frame's axes), which stays
/// where it is when a planar face, whose frame is at its middle, grows in
/// its plane.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelativeFrame {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_axis: Option<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis: Option<Vec3>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub nearest: bool,
}

impl FrameOverride {
    fn check(&self) -> Result<(), String> {
        let relative = self.relative.unwrap_or_default();
        let numbers: Vec<f64> = [
            self.origin,
            self.z_axis,
            self.x_axis,
            self.shift,
            relative.origin,
            relative.z_axis,
            relative.x_axis,
        ]
        .into_iter()
        .flatten()
        .flatten()
        .collect();
        if !numbers.iter().all(|v| v.is_finite()) {
            return Err("the frame override's numbers must be finite".to_owned());
        }
        let zero = |a: Option<Vec3>, b: Option<Vec3>| {
            [a, b]
                .into_iter()
                .flatten()
                .any(|v| mitcad_vec3::unit(v).is_none())
        };
        if zero(self.z_axis, relative.z_axis) {
            return Err("the frame override's z axis is zero".to_owned());
        }
        if zero(self.x_axis, relative.x_axis) {
            return Err("the frame override's x axis is zero".to_owned());
        }
        Ok(())
    }
}

/// Where one side of a joint is: geometry of the component an occurrence
/// path ends in, and optionally parts of the frame given directly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JointOrigin {
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    pub geometry: GeomRef,
    /// The z axis of an origin on a point, along other geometry of the
    /// same component (mitcad#3185); the frame's x axis is then the
    /// default for that z. Applied before `frame_override`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<OriginDirection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_override: Option<FrameOverride>,
}

/// The direction of a joint origin on a point (mitcad#3185, GitHub
/// mitcad/Mitcad#1044): a straight edge, an axis (origin, construction or
/// fixed), a sketch line, a circular edge's or a face's axis of the
/// component the origin's path ends in, as a reference, so that the frame
/// turns when that geometry turns. The frame's z axis points along it (a
/// straight edge's from its start to its end), the other way with
/// `reverse`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OriginDirection {
    pub geometry: GeomRef,
    #[serde(default, skip_serializing_if = "is_false")]
    pub reverse: bool,
}

impl OriginDirection {
    /// Fails, in words, when its geometry is gone (mitcad#3388): Replace
    /// Component found nothing on the replacement that matches it, or a
    /// linked design read again no longer has its face, and marked it on a
    /// face no face is ([`crate::topo::FaceName::replaced`]).
    pub(crate) fn kept(&self) -> Result<(), String> {
        if marked(&self.geometry) {
            return Err(
                "the geometry its direction was along is gone: its component was \
                        replaced or its file changed, and nothing there matches it; pick a new \
                        direction in Edit Joint"
                    .to_owned(),
            );
        }
        Ok(())
    }
}

/// Geometry on a face no face is, as Replace Component and a linked
/// design read again mark what they find no match for (mitcad#3388).
fn marked(geometry: &GeomRef) -> bool {
    use crate::topo::{FaceName, REPLACED_ROLE};
    let marked = |face: &FaceName| face.role == REPLACED_ROLE;
    match geometry {
        GeomRef::Face { face, .. } => marked(face),
        GeomRef::Edge { edge, .. } => edge.faces().iter().any(marked),
        GeomRef::Vertex { vertex, .. } => vertex.faces().iter().any(marked),
        _ => false,
    }
}

impl JointOrigin {
    pub(crate) fn add_references(&self, references: &mut References) {
        self.geometry.add_to(references);
        if let Some(d) = &self.direction {
            d.geometry.add_to(references);
        }
    }

    /// The origin's geometry and its direction's: what follows the
    /// component's geometry when it is copied, replaced or moved.
    pub fn geometries_mut(&mut self) -> impl Iterator<Item = &mut GeomRef> {
        std::iter::once(&mut self.geometry).chain(self.direction.as_mut().map(|d| &mut d.geometry))
    }

    pub(crate) fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_geometry(ctx, &self.geometry)?;
        if let Some(d) = &self.direction {
            check_direction(ctx, &self.geometry, &d.geometry)?;
        }
        if let Some(o) = &self.frame_override {
            o.check()?;
        }
        Ok(())
    }

    /// Refuses a direction where only a joint's origin takes one: the
    /// references of constraints and motion links.
    pub(crate) fn check_undirected(&self) -> Result<(), String> {
        match self.direction {
            Some(_) => Err("only a joint's origin on a point takes a direction".to_owned()),
            None => Ok(()),
        }
    }
}

/// Checks a joint origin's direction (mitcad#3185): the origin is on a
/// point (a vertex, a sketch point, a fixed point, the origin point or a
/// construction point), and the direction is geometry with an axis.
fn check_direction(
    ctx: &CheckContext<'_>,
    origin: &GeomRef,
    direction: &GeomRef,
) -> Result<(), String> {
    use crate::datum::DatumKind;
    let on_point = match origin {
        GeomRef::Vertex { .. } | GeomRef::SketchPoint { .. } | GeomRef::FixedPoint(_) => true,
        GeomRef::Origin(o) => o.kind() == DatumKind::Point,
        GeomRef::Datum(uid) => datum_kind(&ctx.feature(*uid)?.def) == Some(DatumKind::Point),
        // A point Replace Component found no match for, marked on a face
        // no face is (mitcad#3388): the joint keeps its direction and
        // fails on the point until it is given a new one.
        GeomRef::Face { .. } => marked(origin),
        _ => false,
    };
    if !on_point {
        return Err("a direction is only for an origin on a point".to_owned());
    }
    direction
        .check(ctx, Want::Axis)
        .map_err(|e| format!("direction: {e}"))
}

/// Checks that a joint origin's geometry can give a frame (only
/// evaluation can tell whether a face is planar or an edge circular).
fn check_geometry(ctx: &CheckContext<'_>, geometry: &GeomRef) -> Result<(), String> {
    match geometry {
        GeomRef::Body(_) => Err(format!(
            "{geometry} gives no frame for a joint (a face, an edge, a point, a plane or an axis)"
        )),
        GeomRef::Datum(uid) => {
            let entry = ctx.feature(*uid)?;
            if datum_kind(&entry.def).is_some() {
                Ok(())
            } else {
                Err(format!(
                    "{} ({uid}) is not construction geometry",
                    entry.name
                ))
            }
        }
        GeomRef::Face { .. } => geometry.check(ctx, Want::Face),
        GeomRef::Edge { .. } => geometry.check(ctx, Want::EdgeOrFace),
        GeomRef::SketchCurves { sketch, curves } => {
            let (entry, def) = ctx.sketch(*sketch)?;
            match curves.as_slice() {
                [curve] if def.entity(*curve).is_some_and(|e| !e.is_point()) => Ok(()),
                [curve] => Err(format!(
                    "{} has no curve {}",
                    entry.name,
                    curve.curve_name()
                )),
                _ => Err(format!("a joint origin is one curve of {}", entry.name)),
            }
        }
        GeomRef::FixedPlane { .. } => geometry.check(ctx, Want::Plane),
        GeomRef::FixedAxis { .. } => geometry.check(ctx, Want::Axis),
        GeomRef::Origin(_) => Ok(()),
        GeomRef::Mount { .. } => geometry.check(ctx, Want::Plane),
        GeomRef::Vertex { .. } | GeomRef::SketchPoint { .. } | GeomRef::FixedPoint(_) => {
            geometry.check(ctx, Want::Point)
        }
    }
}

/// The limits of one free motion: values (expressions allowed). Rest is
/// the value the motion is held at unless the joint's position gives
/// another; without either the motion is free.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit<P> {
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub min: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub max: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub rest: Option<P>,
    /// The motion goes back to its rest value when a drag of the
    /// occurrences lets go (mitcad#2812): it follows the drag within its
    /// limits, and the drag keeps no position for it (it takes away one
    /// the joint had). Needs a rest value; a joint's limits only, not a
    /// constraint set's.
    #[serde(default, skip_serializing_if = "is_false")]
    pub return_on_release: bool,
}

pub type Limits<P> = BTreeMap<Motion, Limit<P>>;

/// The values free motions are driven to (mm, radians; expressions
/// allowed), each within its limits.
pub type JointPosition<P> = BTreeMap<Motion, P>;

/// Slot names of a position: `position.tz.position`, a rotation's
/// `position.rz.position_angle`.
fn map_position<P, Q, E>(
    position: &JointPosition<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<JointPosition<Q>, E> {
    let mut out = BTreeMap::new();
    for (motion, value) in position {
        let suffix = if motion.is_rotation() { "_angle" } else { "" };
        out.insert(
            *motion,
            f(&format!("position.{motion}.position{suffix}"), value)?,
        );
    }
    Ok(out)
}

/// Slot names of limits: `limits.tx.min`; a rotation's end in `angle`
/// (`limits.rz.min_angle`), so they take angles.
fn map_limits<P, Q, E>(
    limits: &Limits<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Limits<Q>, E> {
    let mut out = BTreeMap::new();
    for (motion, limit) in limits {
        let suffix = if motion.is_rotation() { "_angle" } else { "" };
        let mut slot = |name: &str, value: &Option<P>| -> Result<Option<Q>, E> {
            match value {
                Some(v) => Ok(Some(f(&format!("limits.{motion}.{name}{suffix}"), v)?)),
                None => Ok(None),
            }
        };
        out.insert(
            *motion,
            Limit {
                min: slot("min", &limit.min)?,
                max: slot("max", &limit.max)?,
                rest: slot("rest", &limit.rest)?,
                return_on_release: limit.return_on_release,
            },
        );
    }
    Ok(out)
}

/// Limits and positions only for the kind's free motions; a slider's axis
/// only on sliders.
fn check_kind<P>(
    kind: JointKind,
    slide: SlideAxis,
    limits: &Limits<P>,
    position: &JointPosition<P>,
) -> Result<(), String> {
    if kind != JointKind::Slider && !slide.is_z() {
        return Err("slide_axis is for slider joints".to_owned());
    }
    let motions = kind.motions(slide);
    for motion in limits.keys().chain(position.keys()) {
        if !motions.contains(motion) {
            return Err(format!(
                "a {kind} joint has no free motion {motion} (it has {})",
                if motions.is_empty() {
                    "none".to_owned()
                } else {
                    motions
                        .iter()
                        .map(|m| m.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            ));
        }
    }
    Ok(())
}

/// Each motion's limits in order: min ≤ rest ≤ max, and min ≤ position ≤
/// max.
fn check_limits(
    limits: &Limits<ParamId>,
    position: &JointPosition<ParamId>,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
) -> Result<(), String> {
    for (motion, limit) in limits {
        let mut get = |id: &Option<ParamId>| id.map(&mut *value).transpose();
        let (min, max, rest) = (get(&limit.min)?, get(&limit.max)?, get(&limit.rest)?);
        let at = get(&position.get(motion).copied())?;
        if let (Some(min), Some(max)) = (min, max)
            && min > max
        {
            return Err(format!(
                "limits of {motion}: the minimum is greater than the maximum"
            ));
        }
        let outside = |v: f64| min.is_some_and(|m| v < m) || max.is_some_and(|m| v > m);
        if rest.is_some_and(outside) {
            return Err(format!(
                "limits of {motion}: the rest value is outside the limits"
            ));
        }
        if at.is_some_and(outside) {
            return Err(format!("the position of {motion} is outside its limits"));
        }
        // Return on release goes back to a rest value (mitcad#2812).
        if limit.return_on_release && rest.is_none() {
            return Err(format!(
                "limits of {motion}: returning on release needs a rest value"
            ));
        }
    }
    for id in position.values() {
        value(*id)?;
    }
    Ok(())
}

/// Reads a joint's values through the evaluation, so the cache keys on
/// them, and checks the limits.
fn read_values<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    params: &[ParamId],
    limits: &Limits<ParamId>,
    position: &JointPosition<ParamId>,
) -> Result<(), String> {
    for id in params {
        ctx.param(*id)?;
    }
    check_limits(limits, position, &mut |id| ctx.param(id))
}

// joint

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JointDef<P = ParamId> {
    pub kind: JointKind,
    /// A slider's axis in the joint's frame (z unless given).
    #[serde(default, skip_serializing_if = "SlideAxis::is_z")]
    pub slide_axis: SlideAxis,
    pub a: JointOrigin,
    pub b: JointOrigin,
    /// Along the joint's z axis, mm.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    /// About the joint's z axis, radians.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    /// Turns origin `a` over (half a turn about its x axis).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    #[serde(default = "BTreeMap::new", skip_serializing_if = "BTreeMap::is_empty")]
    pub limits: Limits<P>,
    /// Values the free motions are driven to (`drive_joint`).
    #[serde(default = "BTreeMap::new", skip_serializing_if = "BTreeMap::is_empty")]
    pub position: JointPosition<P>,
    /// Where the free motions are when the joint places its moving side
    /// (mm, radians; numbers, mitcad#1745): the Joint command's new joint
    /// at 0, so that its origins meet at the offset and angle; a drag's
    /// values, so that the drag is kept. A free motion without one starts
    /// at the value nearest to where the side is. Unused for a motion
    /// that is driven, for a joint that closes a loop and in a later
    /// joint's solve where the joint holds (mitcad#2199).
    #[serde(default = "BTreeMap::new", skip_serializing_if = "BTreeMap::is_empty")]
    pub start: BTreeMap<Motion, f64>,
}

impl<P> JointDef<P> {
    pub const TYPE: &'static str = "joint";
    pub const BASE_NAME: &'static str = "Joint";

    map_params! {
        JointDef {
            kind: copy,
            slide_axis: copy,
            a: clone,
            b: clone,
            offset: option,
            angle: option,
            flip: copy,
            limits: with(map_limits),
            position: with(map_position),
            start: clone,
        }
    }
}

/// A joint's start values: free motions of its kind, finite numbers.
fn check_start(
    kind: JointKind,
    slide: SlideAxis,
    start: &BTreeMap<Motion, f64>,
) -> Result<(), String> {
    let motions = kind.motions(slide);
    for (motion, value) in start {
        if !motions.contains(motion) {
            return Err(format!("start: a {kind} joint has no free motion {motion}"));
        }
        if !value.is_finite() {
            return Err(format!("start: the value of {motion} must be finite"));
        }
    }
    Ok(())
}

impl FeatureInfo for JointDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.a.add_references(&mut references);
        self.b.add_references(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_kind(self.kind, self.slide_axis, &self.limits, &self.position)?;
        check_start(self.kind, self.slide_axis, &self.start)?;
        self.a.check(ctx).map_err(|e| format!("a: {e}"))?;
        self.b.check(ctx).map_err(|e| format!("b: {e}"))?;
        if self.a.occurrence.is_empty() && self.b.occurrence.is_empty() {
            return Err(
                "a joint connects occurrences: a and b are both the component's own geometry"
                    .to_owned(),
            );
        }
        if self.a.occurrence == self.b.occurrence {
            return Err(format!(
                "a and b are on the same occurrence ({})",
                self.a.occurrence
            ));
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_limits(&self.limits, &self.position, &mut |id| Ok(value(id)))
    }
}

impl<K: Kernel> Evaluate<K> for JointDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let params: Vec<ParamId> = self.offset.iter().chain(&self.angle).copied().collect();
        read_values(ctx, &params, &self.limits, &self.position)?;
        Ok(FeatureOutput::default())
    }
}

// as_built_joint

/// The relative placement as rows (see `occurrence::rows`), optional.
mod relative_rows {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::assembly::{from_rows, matrix_rows};
    use crate::transform::Transform;

    pub fn serialize<S: Serializer>(t: &Option<Transform>, s: S) -> Result<S::Ok, S::Error> {
        t.as_ref().map(matrix_rows).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Transform>, D::Error> {
        Option::<Vec<Vec<f64>>>::deserialize(d)?
            .map(|rows| from_rows(&rows).map_err(serde::de::Error::custom))
            .transpose()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AsBuiltJointDef<P = ParamId> {
    pub kind: JointKind,
    #[serde(default, skip_serializing_if = "SlideAxis::is_z")]
    pub slide_axis: SlideAxis,
    pub a: OccurrencePath,
    pub b: OccurrencePath,
    /// The frame of the free motions; b's coordinates without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<JointOrigin>,
    /// a's placement in b's coordinates when the joint was made (rows of a
    /// rotation and a translation); without it the joint takes them as
    /// they are where it comes in the timeline.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "relative_rows"
    )]
    pub relative: Option<Transform>,
    #[serde(default = "BTreeMap::new", skip_serializing_if = "BTreeMap::is_empty")]
    pub limits: Limits<P>,
    /// Values the free motions are driven to (`drive_joint`).
    #[serde(default = "BTreeMap::new", skip_serializing_if = "BTreeMap::is_empty")]
    pub position: JointPosition<P>,
    /// A slider's line (mitcad#3856, GitHub mitcad/Mitcad#1286): a
    /// straight edge, a sketch line or an axis of an occurrence (a path
    /// from the joint's component, as the origin's), kept as a reference.
    /// The motion frame is turned, about its origin, so that its
    /// `slide_axis` points along it (a straight edge's from its start to
    /// its end), the other way with `slide_reverse`; the slide's limits,
    /// rest and position stay those of that axis. Sliders only; without
    /// it the slider slides along the frame's own axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide_direction: Option<JointOrigin>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub slide_reverse: bool,
}

impl<P> AsBuiltJointDef<P> {
    pub const TYPE: &'static str = "as_built_joint";
    pub const BASE_NAME: &'static str = "AsBuiltJoint";

    map_params! {
        AsBuiltJointDef {
            kind: copy,
            slide_axis: copy,
            a: clone,
            b: clone,
            origin: clone,
            relative: copy,
            limits: with(map_limits),
            position: with(map_position),
            slide_direction: clone,
            slide_reverse: copy,
        }
    }

    /// Its references in occurrences: the motion origin and the slide's
    /// line (mitcad#3856).
    pub fn origins(&self) -> impl Iterator<Item = &JointOrigin> {
        self.origin.iter().chain(self.slide_direction.iter())
    }

    /// [`Self::origins`], to change.
    pub fn origins_mut(&mut self) -> impl Iterator<Item = &mut JointOrigin> {
        self.origin
            .iter_mut()
            .chain(self.slide_direction.iter_mut())
    }

    /// Fails, in words, when the slide's line is gone (mitcad#3856):
    /// Replace Component or a linked design read again found nothing that
    /// matches it and marked it on a face no face is (mitcad#3388).
    pub(crate) fn slide_direction_kept(&self) -> Result<(), String> {
        match &self.slide_direction {
            Some(d) if marked(&d.geometry) => Err(SLIDE_DIRECTION_GONE.to_owned()),
            _ => Ok(()),
        }
    }
}

/// An as-built slider's line that cannot be found (mitcad#3856), in words.
pub(crate) const SLIDE_DIRECTION_GONE: &str = "the line the slider slides along is gone: its \
     component was replaced or changed, and nothing there matches it; pick a new direction in \
     the joint's panel";

/// Checks an as-built joint's slide direction (mitcad#3856): a slider's,
/// on a straight edge, a sketch line or an axis, without a direction or a
/// frame override of its own.
fn check_slide_direction(
    ctx: &CheckContext<'_>,
    kind: JointKind,
    direction: Option<&JointOrigin>,
    reverse: bool,
) -> Result<(), String> {
    let Some(direction) = direction else {
        return if reverse {
            Err("slide_reverse needs a slide_direction".to_owned())
        } else {
            Ok(())
        };
    };
    if kind != JointKind::Slider {
        return Err("slide_direction is for slider joints".to_owned());
    }
    direction
        .check_undirected()
        .map_err(|e| format!("slide_direction: {e}"))?;
    if direction.frame_override.is_some() {
        return Err("slide_direction: a line takes no frame override".to_owned());
    }
    if marked(&direction.geometry) {
        // Gone (Replace Component, a linked design read again): kept so
        // that the joint fails saying so until a new line is picked.
        return Ok(());
    }
    direction
        .geometry
        .check(ctx, Want::Line)
        .map_err(|e| format!("slide_direction: {e}"))
}

impl FeatureInfo for AsBuiltJointDef {
    fn references(&self) -> References {
        let mut references = References::default();
        // The motion origin and the slide's line (mitcad#3856).
        for origin in self.origins() {
            origin.add_references(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_kind(self.kind, self.slide_axis, &self.limits, &self.position)?;
        check_slide_direction(
            ctx,
            self.kind,
            self.slide_direction.as_ref(),
            self.slide_reverse,
        )?;
        if self.a.is_empty() && self.b.is_empty() {
            return Err("an as-built joint connects occurrences: a and b are empty".to_owned());
        }
        if self.a == self.b {
            return Err(format!("a and b are the same occurrence ({})", self.a));
        }
        if let Some(origin) = &self.origin {
            origin.check(ctx).map_err(|e| format!("origin: {e}"))?;
        }
        if let Some(t) = &self.relative
            && !(t.is_finite() && crate::assembly::is_rigid(t))
        {
            return Err("the relative placement must be a rotation and a translation".to_owned());
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_limits(&self.limits, &self.position, &mut |id| Ok(value(id)))
    }
}

impl<K: Kernel> Evaluate<K> for AsBuiltJointDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        read_values(ctx, &[], &self.limits, &self.position)?;
        Ok(FeatureOutput::default())
    }
}

// joint_origin

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JointOriginDef<P = ParamId> {
    pub geometry: GeomRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_override: Option<FrameOverride>,
    /// Along the frame's z axis, mm.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    /// About the frame's z axis, radians.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    /// Turns the frame over (half a turn about its x axis).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    /// The frame is a mount frame of the part (mitcad#525): where it
    /// mounts on another part, or where others mount on it; its pitch and
    /// cells numbers or values of the parameters (mitcad#2691).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub mount: Option<MountSpec<P>>,
}

impl<P> JointOriginDef<P> {
    pub const TYPE: &'static str = "joint_origin";
    pub const BASE_NAME: &'static str = "JointOrigin";

    map_params! {
        JointOriginDef {
            geometry: clone,
            frame_override: copy,
            offset: option,
            angle: option,
            flip: copy,
            mount: with(map_mount),
        }
    }
}

// Mount frames (mitcad#525).

/// The prefix of a mount frame's joint origin named after it, as BUILD's
/// parts name theirs (`mount:slot_x+_1`, mitcad#375).
pub const MOUNT_PREFIX: &str = "mount:";

/// What a mount frame is for (`docs/libraries.md`, *Mount frames*).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MountKind {
    /// The part lies on a planar face: z out of the part, towards the face.
    #[default]
    Face,
    /// The part's hole goes onto a shaft or a pin: on its axis, z along it.
    Hole,
    /// The part (a screw, a pin) goes into a hole: on its axis at the face
    /// that bears on the hole's rim, z along the shank towards its tip.
    Shaft,
    /// Other parts stand on its cells (a baseplate): `pitch` and `cells`,
    /// the cells along +x and +y from the origin, z out of the part.
    Grid,
    /// The part stands on a grid's cells (a bin): `footprint` in cells, the
    /// origin in the middle of the footprint, z out of the part.
    Foot,
}

impl MountKind {
    pub const ALL: [Self; 5] = [Self::Face, Self::Hole, Self::Shaft, Self::Grid, Self::Foot];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Face => "face",
            Self::Hole => "hole",
            Self::Shaft => "shaft",
            Self::Grid => "grid",
            Self::Foot => "foot",
        }
    }

    /// The joint kinds a frame of this kind may ask for: how the part may
    /// move once placed.
    pub fn joints(self) -> &'static [JointKind] {
        match self {
            Self::Face => &[JointKind::Rigid, JointKind::Planar, JointKind::Revolute],
            Self::Hole | Self::Shaft => &[
                JointKind::Rigid,
                JointKind::Revolute,
                JointKind::Cylindrical,
                JointKind::Slider,
            ],
            Self::Grid | Self::Foot => &[JointKind::Rigid],
        }
    }
}

fn rigid() -> JointKind {
    JointKind::Rigid
}

fn is_rigid(kind: &JointKind) -> bool {
    *kind == JointKind::Rigid
}

/// A value of a mount frame (mitcad#2691): a number as written (mm for a
/// pitch), or a value of the design's parameters, read again with them at
/// each recompute: in commands a name or an expression ([`ValueInput`]),
/// in the model a parameter, in files its name. Numbers stay numbers, so a
/// frame written with numbers reads and saves as before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MountValue<P = ValueInput> {
    Number(f64),
    Param(P),
}

impl<P> MountValue<P> {
    /// The number when it is one.
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            Self::Param(_) => None,
        }
    }

    /// Two numbers.
    pub fn pair(values: [f64; 2]) -> [Self; 2] {
        values.map(Self::Number)
    }

    fn map_param<Q, E>(
        &self,
        slot: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<MountValue<Q>, E> {
        Ok(match self {
            Self::Number(n) => MountValue::Number(*n),
            Self::Param(p) => MountValue::Param(f(slot, p)?),
        })
    }
}

/// A pair of values mapped, each with its slot.
fn map_pair<P, Q, E>(
    values: &Option<[MountValue<P>; 2]>,
    slots: [&str; 2],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<[MountValue<Q>; 2]>, E> {
    let Some([x, y]) = values else {
        return Ok(None);
    };
    Ok(Some([x.map_param(slots[0], f)?, y.map_param(slots[1], f)?]))
}

/// A pair of values as numbers, the parameters' read by `value`.
fn evaluate_pair<P>(
    values: &Option<[MountValue<P>; 2]>,
    value: &mut dyn FnMut(&P) -> Result<f64, String>,
) -> Result<Option<[MountValue; 2]>, String> {
    let Some(pair) = values else {
        return Ok(None);
    };
    let mut out: [MountValue; 2] = MountValue::pair([0.0, 0.0]);
    for (slot, v) in out.iter_mut().zip(pair) {
        *slot = MountValue::Number(match v {
            MountValue::Number(n) => *n,
            MountValue::Param(p) => value(p)?,
        });
    }
    Ok(Some(out))
}

/// Two numbers of a pair, when both are numbers.
fn pair_numbers<P>(values: &Option<[MountValue<P>; 2]>) -> Option<[f64; 2]> {
    let [x, y] = values.as_ref()?;
    Some([x.number()?, y.number()?])
}

/// A whole number of 0 or more as a count.
fn whole(value: f64) -> Option<u32> {
    let fits = (0.0..=f64::from(u32::MAX)).contains(&value) && value == value.trunc();
    fits.then_some(value as u32)
}

/// Two counts of a pair, when both are whole numbers of 0 or more.
fn pair_counts<P>(values: &Option<[MountValue<P>; 2]>) -> Option<[u32; 2]> {
    let [x, y] = pair_numbers(values)?;
    Some([whole(x)?, whole(y)?])
}

/// Writes a pair of counts: a whole number as one (`[3, 2]`, as counts
/// were always written), anything else as it is.
fn counts_out<P: Serialize, S: serde::Serializer>(
    values: &Option<[MountValue<P>; 2]>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeTuple;
    let Some(pair) = values else {
        return serializer.serialize_none();
    };
    let mut out = serializer.serialize_tuple(2)?;
    for value in pair {
        match value.number().and_then(whole) {
            Some(count) => out.serialize_element(&count)?,
            None => out.serialize_element(value)?,
        }
    }
    out.end()
}

/// The most cells of a grid or a foot each way.
pub const MAX_MOUNT_CELLS: u32 = 10_000;

/// A count of a grid's cells (`kind` grid) or a foot's footprint along x
/// (`along_x`) or y: a whole number of 1 or more. Each case is a whole
/// message of its own, for the translations.
fn check_count(kind: MountKind, along_x: bool, value: f64) -> Result<(), String> {
    let grid = kind == MountKind::Grid;
    if !value.is_finite() || value != value.trunc() {
        let message = match (grid, along_x) {
            (true, true) => format!("a grid's cells along x must be a whole number, got {value}"),
            (true, false) => format!("a grid's cells along y must be a whole number, got {value}"),
            (false, true) => {
                format!("a foot's footprint along x must be a whole number, got {value}")
            }
            (false, false) => {
                format!("a foot's footprint along y must be a whole number, got {value}")
            }
        };
        return Err(mitcad_model_base::internal::parameters::count_error(
            message, value,
        ));
    }
    if value < 1.0 {
        return Err(if grid {
            "a grid has at least one cell each way".to_owned()
        } else {
            "a foot covers at least one cell each way".to_owned()
        });
    }
    if value > f64::from(MAX_MOUNT_CELLS) {
        return Err(if grid {
            format!("a grid has at most {MAX_MOUNT_CELLS} cells each way, got {value}")
        } else {
            format!("a foot covers at most {MAX_MOUNT_CELLS} cells each way, got {value}")
        });
    }
    Ok(())
}

/// A joint origin's mount frame: its name, its kind, the joint a placement
/// on it makes and, for grids and feet, their cells, each a number or a
/// value of the design's parameters (mitcad#2691). Without a parameter
/// type (`MountSpec`) it is a frame as commands give it, or, read from a
/// design ([`MountSpec::evaluate`]), with its values as numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountSpec<P = ValueInput> {
    /// Letters, digits, `_`, `-`, `+` and `.` (as BUILD's frames).
    pub name: String,
    #[serde(default)]
    pub kind: MountKind,
    /// How the placed part may move: `rigid` (fixed), `planar` (free on the
    /// face), `revolute` (turns), ...
    #[serde(default = "rigid", skip_serializing_if = "is_rigid")]
    pub joint: JointKind,
    /// A grid's (or a foot's) cell size along the frame's x and y, mm.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub pitch: Option<[MountValue<P>; 2]>,
    /// A grid's number of cells along x and y.
    #[serde(
        default = "none",
        skip_serializing_if = "Option::is_none",
        serialize_with = "counts_out"
    )]
    pub cells: Option<[MountValue<P>; 2]>,
    /// A foot's size in cells along its x and y.
    #[serde(
        default = "none",
        skip_serializing_if = "Option::is_none",
        serialize_with = "counts_out"
    )]
    pub footprint: Option<[MountValue<P>; 2]>,
    /// mm along the frame's z, away from what it mounts on (mitcad#2912):
    /// a grid's free height above its cells (a lid, the drawer above), so
    /// that a part reaching higher is refused; a foot's part's height above
    /// it, where its bodies' bounds do not give it. A number or a value of
    /// the design's parameters, as the pitch (mitcad#2949).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub height: Option<MountValue<P>>,
}

/// Whether `name` can name a mount frame: 1 to 64 of letters, digits, `_`,
/// `-`, `+` and `.`.
pub fn valid_mount_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+' | b'.'))
}

impl MountSpec {
    /// A frame of `kind` named `name`, fixed once placed.
    pub fn new(name: &str, kind: MountKind) -> Self {
        Self::named(name, kind)
    }

    /// The frame with its values as numbers in any form: a frame read
    /// from a design ([`MountSpec::evaluate`]) given to a joint origin.
    pub fn numbers<Q>(&self) -> MountSpec<Q> {
        let one = |v: &MountValue| {
            MountValue::Number(match v {
                MountValue::Number(n) | MountValue::Param(ValueInput::Number(n)) => *n,
                MountValue::Param(ValueInput::Name(_)) => f64::NAN,
            })
        };
        let pair = |values: &Option<[MountValue; 2]>| values.as_ref().map(|[x, y]| [x, y].map(one));
        MountSpec {
            name: self.name.clone(),
            kind: self.kind,
            joint: self.joint,
            pitch: pair(&self.pitch),
            cells: pair(&self.cells),
            footprint: pair(&self.footprint),
            height: self.height.as_ref().map(one),
        }
    }
}

impl<P> MountSpec<P> {
    /// A frame of `kind` named `name`, fixed once placed, in any form.
    pub fn named(name: &str, kind: MountKind) -> Self {
        Self {
            name: name.to_owned(),
            kind,
            joint: JointKind::Rigid,
            pitch: None,
            cells: None,
            footprint: None,
            height: None,
        }
    }

    /// The pitch, mm, when it is two numbers (always, once evaluated).
    pub fn pitch_mm(&self) -> Option<[f64; 2]> {
        pair_numbers(&self.pitch)
    }

    /// A grid's cells, when they are two counts (always, once evaluated).
    pub fn cell_counts(&self) -> Option<[u32; 2]> {
        pair_counts(&self.cells)
    }

    /// A foot's footprint in cells, when it is two counts (always, once
    /// evaluated).
    pub fn footprint_counts(&self) -> Option<[u32; 2]> {
        pair_counts(&self.footprint)
    }

    /// A grid's free height or a foot's part's height, mm, when it is a
    /// number (always, once evaluated; mitcad#2949).
    pub fn height_mm(&self) -> Option<f64> {
        self.height.as_ref().and_then(MountValue::number)
    }

    /// Whether a value of it is a parameter's (an expression), not a number.
    pub fn has_params(&self) -> bool {
        [&self.pitch, &self.cells, &self.footprint]
            .into_iter()
            .flatten()
            .flatten()
            .chain(&self.height)
            .any(|v| matches!(v, MountValue::Param(_)))
    }

    /// Converts the values; `f` gets each one's slot (`mount.pitch_x`,
    /// `mount.cells_y`, ...) and value, numbers are kept.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<MountSpec<Q>, E> {
        Ok(MountSpec {
            name: self.name.clone(),
            kind: self.kind,
            joint: self.joint,
            pitch: map_pair(&self.pitch, ["mount.pitch_x", "mount.pitch_y"], f)?,
            cells: map_pair(&self.cells, ["mount.cells_x", "mount.cells_y"], f)?,
            footprint: map_pair(
                &self.footprint,
                ["mount.footprint_x", "mount.footprint_y"],
                f,
            )?,
            height: self
                .height
                .as_ref()
                .map(|h| h.map_param("mount.height", f))
                .transpose()?,
        })
    }

    /// The frame with its values as numbers, the parameters' read by
    /// `value`, not checked.
    pub fn values(
        &self,
        value: &mut dyn FnMut(&P) -> Result<f64, String>,
    ) -> Result<MountSpec, String> {
        Ok(MountSpec {
            name: self.name.clone(),
            kind: self.kind,
            joint: self.joint,
            pitch: evaluate_pair(&self.pitch, value)?,
            cells: evaluate_pair(&self.cells, value)?,
            footprint: evaluate_pair(&self.footprint, value)?,
            height: match &self.height {
                None => None,
                Some(MountValue::Number(n)) => Some(MountValue::Number(*n)),
                Some(MountValue::Param(p)) => Some(MountValue::Number(value(p)?)),
            },
        })
    }

    /// [`MountSpec::values`], checked: an error in words when one is not
    /// what the frame takes (cells of 2.5).
    pub fn evaluate(
        &self,
        value: &mut dyn FnMut(&P) -> Result<f64, String>,
    ) -> Result<MountSpec, String> {
        let spec = self.values(value)?;
        spec.check()?;
        Ok(spec)
    }

    /// What is wrong with it, by itself: its name, its joint, the values
    /// its kind has and those of them that are numbers (a parameter's is
    /// checked when it is evaluated).
    pub fn check(&self) -> Result<(), String> {
        if !valid_mount_name(&self.name) {
            return Err(format!(
                "“{}” is no mount frame name (1 to 64 of letters, digits, _ - + .)",
                self.name
            ));
        }
        let kind = self.kind.as_str();
        if !self.kind.joints().contains(&self.joint) {
            let allowed: Vec<&str> = self.kind.joints().iter().map(|j| j.as_str()).collect();
            return Err(format!(
                "a {kind} frame's joint is {}, not {}",
                allowed.join(", "),
                self.joint
            ));
        }
        if let Some(pitch) = &self.pitch {
            if !matches!(self.kind, MountKind::Grid | MountKind::Foot) {
                return Err(format!(
                    "a {kind} frame has no pitch (a grid's or a foot's)"
                ));
            }
            if !pitch
                .iter()
                .filter_map(MountValue::number)
                .all(|p| p.is_finite() && p > 0.0)
            {
                return Err("the pitch is two lengths above 0".to_owned());
            }
        }
        match (self.kind, &self.cells) {
            (MountKind::Grid, None) => return Err("a grid gives its cells".to_owned()),
            (MountKind::Grid, Some(cells)) => check_counts(self.kind, cells)?,
            (_, None) => {}
            (_, Some(_)) => return Err(format!("a {kind} frame has no cells (a grid's)")),
        }
        if self.kind == MountKind::Grid && self.pitch.is_none() {
            return Err("a grid gives its pitch".to_owned());
        }
        if let Some(height) = &self.height {
            if !matches!(self.kind, MountKind::Grid | MountKind::Foot) {
                return Err(format!(
                    "a {kind} frame has no height (a grid's or a foot's)"
                ));
            }
            if height.number().is_some_and(|h| !(h.is_finite() && h > 0.0)) {
                return Err("the height is a length above 0".to_owned());
            }
        }
        match (self.kind, &self.footprint) {
            (MountKind::Foot, None) => Err("a foot gives its footprint in cells".to_owned()),
            (MountKind::Foot, Some(footprint)) => check_counts(self.kind, footprint),
            (_, None) => Ok(()),
            (_, Some(_)) => Err(format!("a {kind} frame has no footprint (a foot's)")),
        }
    }
}

/// The counts of a pair that are numbers checked.
fn check_counts<P>(kind: MountKind, values: &[MountValue<P>; 2]) -> Result<(), String> {
    for (along_x, value) in [true, false].into_iter().zip(values) {
        if let Some(n) = value.number() {
            check_count(kind, along_x, n)?;
        }
    }
    Ok(())
}

impl MountSpec<ParamId> {
    /// The frame with its values from the document's parameters, checked.
    pub fn evaluated(&self, params: &Parameters) -> Result<MountSpec, String> {
        self.evaluate(&mut |id| param_number(params, *id))
    }
}

/// A parameter's number, for a mount frame's value.
pub fn param_number(params: &Parameters, id: ParamId) -> Result<f64, String> {
    if params.text(id).is_some() {
        return Err(format!(
            "parameter {} is a text, not a number",
            params.name(id)
        ));
    }
    params
        .value(id)
        .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
}

fn map_mount<P, Q, E>(
    mount: &Option<MountSpec<P>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<MountSpec<Q>>, E> {
    mount.as_ref().map(|m| m.map_params(f)).transpose()
}

/// The mount frame a joint origin is: its own `mount`, else, when it is
/// named `mount:<name>` (BUILD's parts), a face frame of that name. Its
/// values as they are written: [`evaluated_mount_of`] reads them.
pub fn mount_of<P: Clone>(feature_name: &str, def: &JointOriginDef<P>) -> Option<MountSpec<P>> {
    if let Some(spec) = &def.mount {
        return Some(spec.clone());
    }
    let name = feature_name.strip_prefix(MOUNT_PREFIX)?;
    valid_mount_name(name).then(|| MountSpec::named(name, MountKind::Face))
}

/// [`mount_of`] with its values from the document's parameters; an error
/// in words when one is not what the frame takes.
pub fn evaluated_mount_of(
    feature_name: &str,
    def: &JointOriginDef,
    params: &Parameters,
) -> Option<Result<MountSpec, String>> {
    mount_of(feature_name, def).map(|spec| spec.evaluated(params))
}

impl FeatureInfo for JointOriginDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.geometry.add_to(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_geometry(ctx, &self.geometry)?;
        if let Some(o) = &self.frame_override {
            o.check()?;
        }
        if let Some(mount) = &self.mount {
            mount.check().map_err(|e| format!("mount: {e}"))?;
        }
        Ok(())
    }

    /// A mount frame's values of the parameters as they are now
    /// (mitcad#2691): cells of 2.5 are refused.
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if let Some(mount) = &self.mount {
            mount
                .evaluate(&mut |id| Ok(value(*id)))
                .map_err(|e| format!("mount: {e}"))?;
        }
        Ok(())
    }
}

impl<K: Kernel> Evaluate<K> for JointOriginDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // A mount frame's values read again with the parameters
        // (mitcad#2691): one that a change makes wrong fails the frame.
        if let Some(mount) = &self.mount {
            mount
                .evaluate(&mut |id| ctx.param(*id))
                .map_err(|e| format!("mount: {e}"))?;
        }
        let mut frame = joints::origin_frame(ctx, &self.geometry)?;
        if let Some(o) = &self.frame_override {
            frame = joints::apply_override(&frame, o)?;
        }
        let angle = match self.angle {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        let offset = match self.offset {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        let frame = frame.after(&joints::alignment(angle, offset, self.flip));
        let [origin, x_axis, y_axis, _] = joints::frame_parts(&frame);
        let datum = Datum::Plane(DatumPlane {
            origin,
            x_axis,
            y_axis,
        });
        Ok(FeatureOutput {
            datum: Some(super::construction::finite(datum)?),
            ..FeatureOutput::default()
        })
    }
}

// rigid_group

/// A list of relative placements as rows (see `occurrence::rows`),
/// optional.
mod relative_list_rows {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::assembly::{from_rows, matrix_rows};
    use crate::transform::Transform;

    pub fn serialize<S: Serializer>(t: &Option<Vec<Transform>>, s: S) -> Result<S::Ok, S::Error> {
        t.as_ref()
            .map(|list| list.iter().map(matrix_rows).collect::<Vec<_>>())
            .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Vec<Transform>>, D::Error> {
        Option::<Vec<Vec<Vec<f64>>>>::deserialize(d)?
            .map(|list| {
                list.iter()
                    .map(|rows| from_rows(rows).map_err(serde::de::Error::custom))
                    .collect()
            })
            .transpose()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RigidGroupDef<P = ParamId> {
    /// Occurrences placed in the feature's component.
    pub occurrences: Vec<OccurrenceUid>,
    /// Where each occurrence after the first was in the first's
    /// coordinates when the group was made (rows of a rotation and a
    /// translation, mitcad#2946): the group holds them there, also when
    /// features before it in the timeline moved them apart. Without it the
    /// group joins them as they are where it comes in the timeline.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "relative_list_rows"
    )]
    pub relative: Option<Vec<Transform>>,
    #[serde(skip)]
    pub marker: PhantomData<P>,
}

impl<P> RigidGroupDef<P> {
    pub const TYPE: &'static str = "rigid_group";
    pub const BASE_NAME: &'static str = "RigidGroup";

    pub fn new(occurrences: Vec<OccurrenceUid>) -> Self {
        Self {
            occurrences,
            relative: None,
            marker: PhantomData,
        }
    }

    /// The group of these of its members, in this order, with their
    /// recorded placements when it has them (mitcad#2946); without them
    /// when a member is not one of its own.
    pub fn of_members(&self, members: Vec<OccurrenceUid>) -> Self {
        let relative = self.relative.as_ref().and_then(|relative| {
            // Each member in the first member's coordinates.
            let at = |o: &OccurrenceUid| -> Option<Transform> {
                match self.occurrences.iter().position(|x| x == o)? {
                    0 => Some(Transform::IDENTITY),
                    i => relative.get(i - 1).copied(),
                }
            };
            let (first, rest) = members.split_first()?;
            let first = crate::assembly::inverse(&at(first)?);
            rest.iter().map(|o| Some(first.after(&at(o)?))).collect()
        });
        Self {
            occurrences: members,
            relative,
            marker: PhantomData,
        }
    }

    map_params! {
        RigidGroupDef {
            occurrences: clone,
            relative: clone,
            marker: phantom,
        }
    }
}

impl FeatureInfo for RigidGroupDef {
    fn references(&self) -> References {
        References::default()
    }

    fn check(&self, _ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.occurrences.len() < 2 {
            return Err("a rigid group has at least two occurrences".to_owned());
        }
        for (i, o) in self.occurrences.iter().enumerate() {
            if self.occurrences[..i].contains(o) {
                return Err(format!("occurrence {o} is listed more than once"));
            }
        }
        if let Some(relative) = &self.relative {
            if relative.len() + 1 != self.occurrences.len() {
                return Err(
                    "the recorded placements do not match the occurrences: one for each \
                     occurrence after the first"
                        .to_owned(),
                );
            }
            if !relative
                .iter()
                .all(|t| t.is_finite() && crate::assembly::is_rigid(t))
            {
                return Err("the recorded placements must be rotations and translations".to_owned());
            }
        }
        Ok(())
    }
}

impl<K: Kernel> Evaluate<K> for RigidGroupDef {
    fn evaluate(&self, _ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        Ok(FeatureOutput::default())
    }
}
