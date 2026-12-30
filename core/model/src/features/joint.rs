// SPDX-License-Identifier: MIT
//! Joint features (mitcad#55): timeline features that connect occurrences
//! and place them (see `crate::joints` for the kinematics and what
//! recompute does with them).
//!
//! - `joint`: origin `a` on geometry of one occurrence joined to origin
//!   `b` on another's, with a kind ([`JointKind`]: its free motions), an
//!   offset along and an angle about the joint's z axis, offsets along its
//!   x and y axes (mitcad#4298), a flip, limits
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
use super::joint_place::{JointPlace, map_place};
use super::mapping::map_params;
use super::mount_port::MountPort;
use super::mount_thread::{MountThread, MountThreadSide};
use super::pattern::none;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, RecomputeRole,
    References, ValueInput, is_false,
};
use crate::datum::{Datum, DatumPlane, Vec3};
use crate::ids::{FeatureUid, OccurrenceUid};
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
    /// The origin is on a hole or a round end of an ordinary body that a
    /// threaded end stands in or on (mitcad#6920, `thread_bore.rs`): the
    /// body's side of the joint then has its thread, its length and its rim
    /// from the body itself. The frame is the same with it and without.
    #[serde(default, skip_serializing_if = "is_false")]
    pub thread_end: bool,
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
    /// default for that z. Applied before `frame_override`. Also for an
    /// origin on an edge, and along a plane's normal (mitcad#5789: a
    /// corner of a face, the face giving z).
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
/// `reverse`. A planar face, an origin or construction plane or a joint
/// origin gives its normal (a face's outward one; mitcad#5789, GitHub
/// mitcad/Mitcad#1154: the face that comes in contact).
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
        if self.geometry.is_marked() {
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
/// construction point) or on an edge (a straight edge's middle, a circular
/// edge's centre, mitcad#5789), and the direction is geometry with an axis
/// or a plane (a planar face, an origin or construction plane, a joint
/// origin: its normal, mitcad#5789).
fn check_direction(
    ctx: &CheckContext<'_>,
    origin: &GeomRef,
    direction: &GeomRef,
) -> Result<(), String> {
    use crate::datum::DatumKind;
    let on_point = match origin {
        GeomRef::Vertex { .. }
        | GeomRef::SketchPoint { .. }
        | GeomRef::FixedPoint(_)
        | GeomRef::Edge { .. } => true,
        GeomRef::Origin(o) => o.kind() == DatumKind::Point,
        GeomRef::Datum(uid) => datum_kind(&ctx.feature(*uid)?.def) == Some(DatumKind::Point),
        // A point Replace Component found no match for, marked on a face
        // no face is (mitcad#3388): the joint keeps its direction and
        // fails on the point until it is given a new one.
        GeomRef::Face { .. } => origin.is_marked(),
        _ => false,
    };
    if !on_point {
        return Err(
            "a direction is only for an origin on a point or on an edge: a face, an axis or a \
             plane gives its own Z axis"
                .to_owned(),
        );
    }
    // A fixed point (a link's, mitcad#3480) takes a plane only where the
    // plane goes along with it when its link comes back whole: a fixed or
    // an origin plane (`deepen_fixed_origins`); another plane would stay
    // behind with the link's component and the direction be lost. A joint
    // origin, which is a line too, it takes as it takes a part's mount
    // frame, in whose place Convert to Features puts one (mitcad#7218); a
    // joint made on one of a linked design is refused where the design's
    // components are known (`DocState::check_fixed_point_frames`).
    let takes_plane = !matches!(origin, GeomRef::FixedPoint(_))
        || matches!(direction, GeomRef::FixedPlane { .. } | GeomRef::Origin(_));
    direction
        .check(ctx, Want::Axis)
        .or_else(|axis| {
            if takes_plane {
                direction.check(ctx, Want::Plane).map_err(|_| axis)
            } else {
                Err(axis)
            }
        })
        .map_err(|e| format!("direction: {e}"))
}

/// The construction features that the fixed points of a joint or an
/// as-built joint are aimed along (mitcad#7218); none for other features.
pub(crate) fn fixed_point_directions(def: &super::FeatureDef) -> Vec<FeatureUid> {
    let origins: Vec<&JointOrigin> = match def {
        super::FeatureDef::Joint(joint) => vec![&joint.a, &joint.b],
        super::FeatureDef::AsBuiltJoint(joint) => joint.origins().collect(),
        _ => Vec::new(),
    };
    origins
        .into_iter()
        .filter(|origin| matches!(origin.geometry, GeomRef::FixedPoint(_)))
        .filter_map(|origin| match origin.direction.as_ref()?.geometry {
            GeomRef::Datum(uid) => Some(uid),
            _ => None,
        })
        .collect()
}

/// The references an offset of a joint is measured between (mitcad#5789):
/// `a` on origin A's occurrence path, `b` on origin B's, each a planar
/// face, an origin or construction plane, a joint origin, a point (a
/// vertex, a sketch point, a construction point), a circle (its centre) or
/// an axis square to the offset's direction. The offset's value is then the
/// distance from `b` to `a` along the joint's axis of that offset, where the
/// joint places its frame (the free motions at 0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffsetReference {
    pub a: JointOrigin,
    pub b: JointOrigin,
}

/// The references of a joint's X Offset, Y Offset and Z Offset
/// (`offset`), each optional (mitcad#5789): without one the offset is the
/// plain value along the joint's axis, as before.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffsetFrom {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_offset: Option<Box<OffsetReference>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_offset: Option<Box<OffsetReference>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<Box<OffsetReference>>,
}

impl OffsetFrom {
    pub fn is_empty(&self) -> bool {
        self.x_offset.is_none() && self.y_offset.is_none() && self.offset.is_none()
    }

    /// Each offset's reference with its field's name and the index of the
    /// joint's axis it runs along (0 x, 1 y, 2 z).
    pub fn rows(&self) -> [(&'static str, usize, Option<&OffsetReference>); 3] {
        [
            ("x_offset", 0, self.x_offset.as_deref()),
            ("y_offset", 1, self.y_offset.as_deref()),
            ("offset", 2, self.offset.as_deref()),
        ]
    }

    /// The references' origins on side A and on side B.
    pub fn origins(&self) -> impl Iterator<Item = (&JointOrigin, &JointOrigin)> {
        [&self.x_offset, &self.y_offset, &self.offset]
            .into_iter()
            .flatten()
            .map(|r| (&r.a, &r.b))
    }

    /// Every reference's origin, to change (Replace Component, Update
    /// Link, a reparent and the other sites that change a joint's origins).
    pub fn origins_mut(&mut self) -> impl Iterator<Item = &mut JointOrigin> {
        [&mut self.x_offset, &mut self.y_offset, &mut self.offset]
            .into_iter()
            .flatten()
            .flat_map(|r| [&mut r.a, &mut r.b])
    }

    /// The field's words in a message a person reads (X Offset).
    pub fn label(field: &str) -> &'static str {
        match field {
            "x_offset" => "X Offset",
            "y_offset" => "Y Offset",
            _ => "Z Offset",
        }
    }

    fn add_references(&self, references: &mut References) {
        for (a, b) in self.origins() {
            a.add_references(references);
            b.add_references(references);
        }
    }

    /// Each reference on its side's occurrence path, geometry that can
    /// give a point or a plane, without a direction or a frame override.
    fn check(
        &self,
        ctx: &CheckContext<'_>,
        a: &JointOrigin,
        b: &JointOrigin,
    ) -> Result<(), String> {
        for (field, _, reference) in self.rows() {
            let Some(reference) = reference else {
                continue;
            };
            let label = Self::label(field);
            for (side, origin, of) in [("A", &reference.a, a), ("B", &reference.b, b)] {
                if origin.occurrence != of.occurrence {
                    return Err(format!(
                        "{label}: the reference on side {side} is on another component than \
                         origin {side}: pick it on origin {side}'s component"
                    ));
                }
                if origin.direction.is_some() || origin.frame_override.is_some() {
                    return Err(format!(
                        "{label}: the reference on side {side} takes no direction and no frame \
                         override"
                    ));
                }
                if matches!(
                    origin.geometry,
                    GeomRef::Body(_) | GeomRef::FeatureCurve(_) | GeomRef::Mount { .. }
                ) {
                    return Err(format!(
                        "{label}: the reference on side {side} is no face, plane, point, circle \
                         or axis"
                    ));
                }
                check_geometry(ctx, &origin.geometry)
                    .map_err(|e| format!("{label}: side {side}: {e}"))?;
            }
        }
        Ok(())
    }

    /// Fails, in words, when a reference is gone (Replace Component or a
    /// linked design read again found nothing that matches it).
    pub(crate) fn kept(&self) -> Result<(), String> {
        for (field, _, reference) in self.rows() {
            if let Some(r) = reference
                && (r.a.geometry.is_marked() || r.b.geometry.is_marked())
            {
                return Err(format!(
                    "{}: the geometry the offset is measured from is gone: its component was \
                     replaced or its file changed, and nothing there matches it; pick it again \
                     in Edit Joint",
                    Self::label(field)
                ));
            }
        }
        Ok(())
    }
}

/// Checks that a joint origin's geometry can give a frame (only
/// evaluation can tell whether a face is planar or an edge circular).
pub(super) fn check_geometry(ctx: &CheckContext<'_>, geometry: &GeomRef) -> Result<(), String> {
    match geometry {
        GeomRef::Body(_) | GeomRef::FeatureCurve(_) => Err(format!(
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
    /// Along the joint's x axis as `angle` turned it, mm (X Offset,
    /// mitcad#4298); 0 without it, as in designs saved before it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub x_offset: Option<P>,
    /// Along the joint's y axis as `angle` turned it, mm (Y Offset,
    /// mitcad#4298); 0 without it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub y_offset: Option<P>,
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
    /// What X Offset, Y Offset and Z Offset are measured from
    /// (mitcad#5789): per offset a pair of references, one on each side;
    /// each offset without one is the plain value along the joint's axis.
    #[serde(default, skip_serializing_if = "OffsetFrom::is_empty")]
    pub offset_from: OffsetFrom,
    /// Gap (mitcad#6756): how far the shoulder of the outside thread stays
    /// off the rim of the inside one, mm, 0 or more, where both origins are
    /// threaded ends; the ends' default without it. Unused elsewhere.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub gap: Option<P>,
    /// Where origin B lies on its flat face, measured from the face's
    /// edges, a circle or its middle (mitcad#6892); a Rigid joint's only.
    /// Without it origin B is where its geometry puts it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub place: Option<Box<JointPlace<P>>>,
    /// What the joint's z axis is turned towards from side b's origin: a
    /// pipe laid straight between two ends that do not quite face each
    /// other. Without it the joint stands square on side b.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aim: Option<JointAim>,
}

/// Where a joint's z axis is aimed ([`JointDef::aim`]): the origin it points
/// at and the angle allowed at each of the two ends, radians. Past it the
/// joint still holds, with a warning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JointAim {
    pub to: JointOrigin,
    pub limit: f64,
}

/// A straight way from the origin of the frame `from` to that of `to`: how
/// long it is, its direction, and the angles it makes with the z axis `from`
/// sends out and the one `to` does, both 0 where the two face each other on
/// one axis. None where the two origins are one.
#[doc(hidden)]
pub fn straight_way(from: &Transform, to: &Transform) -> Option<(f64, [f64; 3], [f64; 2])> {
    let [start, _, _, out] = crate::joints::frame_parts(from);
    let [end, _, _, back] = crate::joints::frame_parts(to);
    let way = mitcad_vec3::sub(end, start);
    let along = mitcad_vec3::unit(way)?;
    let angle = |a: [f64; 3], b: [f64; 3]| {
        let across = mitcad_vec3::cross(a, b);
        mitcad_vec3::dot(across, across)
            .sqrt()
            .atan2(mitcad_vec3::dot(a, b))
    };
    let length = mitcad_vec3::dot(way, along);
    Some((
        length,
        along,
        [angle(out, along), angle(back.map(|v| -v), along)],
    ))
}

/// The frame `at` turned about its origin, the least there is, so that its z
/// axis runs along the unit vector `along`.
#[doc(hidden)]
pub fn turned_along(at: &Transform, along: [f64; 3]) -> Transform {
    crate::joints::slide_along(at, SlideAxis::Z, along)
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
            x_offset: option,
            y_offset: option,
            offset: option,
            angle: option,
            flip: copy,
            limits: with(map_limits),
            position: with(map_position),
            start: clone,
            offset_from: clone,
            gap: option,
            place: with(map_place),
            aim: clone,
        }
    }

    /// Its origins, its offsets' references (mitcad#5789), what its place
    /// on a face is measured from (mitcad#6892) and what it is aimed at:
    /// what follows the components' geometry when it is replaced, copied or
    /// moved.
    pub fn origins_mut(&mut self) -> impl Iterator<Item = &mut JointOrigin> {
        [&mut self.a, &mut self.b]
            .into_iter()
            .chain(self.offset_from.origins_mut())
            .chain(self.place.iter_mut().flat_map(|p| p.origins_mut()))
            .chain(self.aim.as_mut().map(|aim| &mut aim.to))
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
        self.offset_from.add_references(&mut references);
        if let Some(place) = &self.place {
            place.add_references(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_kind(self.kind, self.slide_axis, &self.limits, &self.position)?;
        check_start(self.kind, self.slide_axis, &self.start)?;
        self.a.check(ctx).map_err(|e| format!("a: {e}"))?;
        self.b.check(ctx).map_err(|e| format!("b: {e}"))?;
        self.offset_from.check(ctx, &self.a, &self.b)?;
        if let Some(place) = &self.place {
            if self.kind != JointKind::Rigid {
                return Err("place is for rigid joints".to_owned());
            }
            place.check(ctx, &self.b)?;
        }
        if let Some(aim) = &self.aim {
            // (What it points at may be gone: it then stands square again.)
            if !(aim.limit.is_finite() && aim.limit >= 0.0) {
                return Err("The allowed angle is zero or more.".to_owned());
            }
            if aim.to.occurrence == self.a.occurrence {
                return Err("aim: it points at the component the joint places".to_owned());
            }
        }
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
        check_gap(self.gap.map(value))?;
        check_limits(&self.limits, &self.position, &mut |id| Ok(value(id)))
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: applied to the whole assembly.
        false
    }
}

/// A joint's Gap is no less than the shoulder against the rim.
pub(crate) fn check_gap(gap: Option<f64>) -> Result<(), String> {
    match gap {
        Some(gap) if !(gap.is_finite() && gap >= 0.0) => {
            Err("Gap must be 0 or more: at 0 the shoulder stands against the rim.".to_owned())
        }
        _ => Ok(()),
    }
}

impl<K: Kernel> Evaluate<K> for JointDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let params: Vec<ParamId> = self
            .x_offset
            .iter()
            .chain(&self.y_offset)
            .chain(&self.offset)
            .chain(&self.angle)
            .chain(&self.gap)
            .chain(
                self.place
                    .iter()
                    .flat_map(|p| p.distance1.iter().chain(&p.distance2)),
            )
            .copied()
            .collect();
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
            Some(d) if d.geometry.is_marked() => Err(SLIDE_DIRECTION_GONE.to_owned()),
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
    if direction.geometry.is_marked() {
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

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: applied to the whole assembly.
        false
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

    pub(super) fn map_param<Q, E>(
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

/// A text of a mount frame (mitcad#3997): a grid's system or one of the
/// systems a foot fits. A name as written (`"openGrid Lite"`,
/// `"Gridfinity"`), compared without case, or a text of the design's
/// parameters (`{"param": "System"}`: a text parameter or a text
/// expression of them, read again with them at each recompute; in
/// commands a plain string that is such an expression is taken as one
/// too, `Document::resolve`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MountText<P = ValueInput> {
    Param { param: P },
    Name(String),
}

/// The most characters of a system's name.
pub const MAX_SYSTEM_NAME: usize = 64;

impl<P> MountText<P> {
    /// The name when it is one (always, once evaluated).
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Name(name) => Some(name),
            Self::Param { .. } => None,
        }
    }

    pub(super) fn map_param<Q, E>(
        &self,
        slot: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<MountText<Q>, E> {
        Ok(match self {
            Self::Name(name) => MountText::Name(name.clone()),
            Self::Param { param } => MountText::Param {
                param: f(slot, param)?,
            },
        })
    }

    /// The text as a name, a parameter's read by `text`.
    pub(super) fn value(
        &self,
        text: &mut dyn FnMut(&P) -> Result<String, String>,
    ) -> Result<MountText, String> {
        Ok(MountText::Name(match self {
            Self::Name(name) => name.clone(),
            Self::Param { param } => text(param)?,
        }))
    }
}

/// Whether two system names are the same system: compared without case
/// and the spaces around them (mitcad#3997).
pub fn same_system(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// What is wrong with a system's name, when it is one: 1 to
/// [`MAX_SYSTEM_NAME`] characters, not only spaces.
fn check_system<P>(text: &MountText<P>) -> Result<(), String> {
    let Some(name) = text.name() else {
        return Ok(());
    };
    if name.trim().is_empty() {
        return Err("a system's name is empty".to_owned());
    }
    if name.chars().count() > MAX_SYSTEM_NAME {
        return Err(format!(
            "a system's name has at most {MAX_SYSTEM_NAME} characters"
        ));
    }
    Ok(())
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
    /// it, where its bodies' bounds do not give it; a shaft's length from
    /// the frame to its tip (a screw of one size, mitcad#4533). A
    /// number or a value of the design's parameters, as the pitch
    /// (mitcad#2949).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub height: Option<MountValue<P>>,
    /// A grid's system (mitcad#3997): the name of what its cells are made
    /// for (`openGrid Lite`), so that a foot of another system is refused;
    /// a name or a text of the design's parameters ([`MountText`]).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub system: Option<MountText<P>>,
    /// The systems a foot fits (mitcad#3997): a foot without them fits any
    /// grid of its pitch, as before.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub systems: Option<Vec<MountText<P>>>,
    // Mount holes on any component (mitcad#4345).
    /// A hole's (or a shaft's) diameter, mm: Build's Mount Component sizes
    /// the holes it cuts into a profile and the screws it puts in them by
    /// it. A number or a value of the design's parameters, as the pitch.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub diameter: Option<MountValue<P>>,
    // Threaded ends (mitcad#6756).
    /// The frame is on a thread: which one, its usable length, its
    /// shoulder or rim and the gap a joint leaves there.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub thread: Option<MountThread<P>>,
    /// The shaft groove the part goes into (mitcad#6397): Place Component
    /// puts the frame at the groove's own and binds the part's options to
    /// the groove's size and length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groove: Option<MountGroove>,
    // Pipe ends (mitcad#7161).
    /// The frame is at an end of a piping component: how it is joined, its
    /// size, its diameter and what the joint needs.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub port: Option<MountPort<P>>,
}

/// What a frame of a retaining ring or a key says of its groove
/// (mitcad#6397): `{"standard": "din_471", "size": "Size", "length":
/// "Length"}`; `size` and `length` name the part's options (user
/// parameters) that take the groove's size and the keyway's length.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountGroove {
    pub standard: crate::features::shaft_groove::GrooveStandard,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<String>,
}

impl MountGroove {
    /// The options it names.
    pub fn options(&self) -> impl Iterator<Item = &str> {
        self.size.iter().chain(&self.length).map(String::as_str)
    }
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
        // A read frame's texts are names (mitcad#3997).
        let text = |t: &MountText| t.name().map(|n| MountText::Name(n.to_owned()));
        MountSpec {
            name: self.name.clone(),
            kind: self.kind,
            joint: self.joint,
            pitch: pair(&self.pitch),
            cells: pair(&self.cells),
            footprint: pair(&self.footprint),
            height: self.height.as_ref().map(one),
            system: self.system.as_ref().and_then(text),
            systems: self
                .systems
                .as_ref()
                .map(|list| list.iter().filter_map(text).collect()),
            diameter: self.diameter.as_ref().map(one),
            thread: self.thread.as_ref().map(MountThread::numbers),
            groove: self.groove.clone(),
            port: self.port.as_ref().map(MountPort::numbers),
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
            system: None,
            systems: None,
            diameter: None,
            thread: None,
            groove: None,
            port: None,
        }
    }

    /// A hole's or a shaft's diameter, mm, when it is a number (always,
    /// once evaluated; mitcad#4345).
    pub fn diameter_mm(&self) -> Option<f64> {
        self.diameter.as_ref().and_then(MountValue::number)
    }

    /// A grid's system's name, when it gives one as a name (always, once
    /// evaluated; mitcad#3997).
    pub fn system_name(&self) -> Option<&str> {
        self.system.as_ref().and_then(MountText::name)
    }

    /// The names of the systems a foot fits (mitcad#3997); empty: any.
    pub fn system_names(&self) -> Vec<&str> {
        self.systems
            .iter()
            .flatten()
            .filter_map(MountText::name)
            .collect()
    }

    /// Whether this foot fits a grid's system (mitcad#3997): unless both
    /// name systems and the foot's do not include the grid's.
    pub fn fits_system_of<Q>(&self, grid: &MountSpec<Q>) -> bool {
        let own = self.system_names();
        match grid.system_name() {
            Some(system) if !own.is_empty() => own.iter().any(|s| same_system(s, system)),
            _ => true,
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
            .chain(&self.diameter)
            .any(|v| matches!(v, MountValue::Param(_)))
            || self.thread.as_ref().is_some_and(MountThread::has_params)
            || self.port.as_ref().is_some_and(MountPort::has_params)
            || self
                .system
                .iter()
                .chain(self.systems.iter().flatten())
                .any(|t| matches!(t, MountText::Param { .. }))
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
            // Texts (mitcad#3997): `mount.system`, `mount.systems[0]`, ...
            system: self
                .system
                .as_ref()
                .map(|t| t.map_param("mount.system", f))
                .transpose()?,
            systems: match &self.systems {
                None => None,
                Some(list) => {
                    let mut out = Vec::with_capacity(list.len());
                    for (i, t) in list.iter().enumerate() {
                        out.push(t.map_param(&format!("mount.systems[{i}]"), f)?);
                    }
                    Some(out)
                }
            },
            // A hole's diameter (mitcad#4345).
            diameter: self
                .diameter
                .as_ref()
                .map(|d| d.map_param("mount.diameter", f))
                .transpose()?,
            // A threaded end's values (mitcad#6756).
            thread: self.thread.as_ref().map(|t| t.map_params(f)).transpose()?,
            groove: self.groove.clone(),
            // A pipe end's values (mitcad#7161).
            port: self.port.as_ref().map(|p| p.map_params(f)).transpose()?,
        })
    }

    /// The frame with its values as numbers and its texts as names, the
    /// parameters' read by `value` and `text`, not checked.
    pub fn values(
        &self,
        value: &mut dyn FnMut(&P) -> Result<f64, String>,
        text: &mut dyn FnMut(&P) -> Result<String, String>,
    ) -> Result<MountSpec, String> {
        let system = match &self.system {
            None => None,
            Some(t) => Some(t.value(text)?),
        };
        let systems = match &self.systems {
            None => None,
            Some(list) => {
                let mut out = Vec::with_capacity(list.len());
                for t in list {
                    out.push(t.value(text)?);
                }
                Some(out)
            }
        };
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
            system,
            systems,
            diameter: match &self.diameter {
                None => None,
                Some(MountValue::Number(n)) => Some(MountValue::Number(*n)),
                Some(MountValue::Param(p)) => Some(MountValue::Number(value(p)?)),
            },
            thread: match &self.thread {
                None => None,
                Some(thread) => Some(thread.values(value, text)?),
            },
            groove: self.groove.clone(),
            port: match &self.port {
                None => None,
                Some(port) => Some(port.values(value, text)?),
            },
        })
    }

    /// [`MountSpec::values`], checked: an error in words when one is not
    /// what the frame takes (cells of 2.5).
    pub fn evaluate(
        &self,
        value: &mut dyn FnMut(&P) -> Result<f64, String>,
        text: &mut dyn FnMut(&P) -> Result<String, String>,
    ) -> Result<MountSpec, String> {
        let spec = self.values(value, text)?;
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
        // A shaft's height: a screw's length under its head (mitcad#4533).
        if let Some(height) = &self.height {
            if !matches!(
                self.kind,
                MountKind::Grid | MountKind::Foot | MountKind::Shaft
            ) {
                return Err(format!(
                    "a {kind} frame has no height (a grid's, a foot's or a shaft's)"
                ));
            }
            if height.number().is_some_and(|h| !(h.is_finite() && h > 0.0)) {
                return Err("the height is a length above 0".to_owned());
            }
        }
        // A grid's system and a foot's systems (mitcad#3997).
        if let Some(system) = &self.system {
            if self.kind != MountKind::Grid {
                return Err(format!("a {kind} frame has no system (a grid's)"));
            }
            check_system(system)?;
        }
        if let Some(systems) = &self.systems {
            if self.kind != MountKind::Foot {
                return Err(format!("a {kind} frame has no systems (a foot's)"));
            }
            for system in systems {
                check_system(system)?;
            }
        }
        // A hole's or a shaft's diameter (mitcad#4345).
        if let Some(diameter) = &self.diameter {
            if !matches!(self.kind, MountKind::Hole | MountKind::Shaft) {
                return Err(format!(
                    "a {kind} frame has no diameter (a hole's or a shaft's)"
                ));
            }
            if diameter
                .number()
                .is_some_and(|d| !(d.is_finite() && d > 0.0))
            {
                return Err("the diameter is a length above 0".to_owned());
            }
        }
        // A threaded end (mitcad#6756): a shaft's is outside, a hole's
        // inside; a face's either.
        if let Some(thread) = &self.thread {
            let fits = match self.kind {
                MountKind::Face => true,
                MountKind::Shaft => thread.side == MountThreadSide::Outside,
                MountKind::Hole => thread.side == MountThreadSide::Inside,
                MountKind::Grid | MountKind::Foot => false,
            };
            if !fits {
                return Err(format!(
                    "a {kind} frame has no {} thread (a shaft's is outside, a hole's inside)",
                    thread.side.as_str()
                ));
            }
            thread.check()?;
        }
        // A ring's or a key's groove (mitcad#6397).
        if let Some(groove) = &self.groove {
            if matches!(self.kind, MountKind::Grid | MountKind::Foot) {
                return Err(format!(
                    "a {kind} frame has no groove (a face's, a hole's or a shaft's)"
                ));
            }
            if groove.length.is_some() && groove.standard.is_ring() {
                return Err("a retaining ring's groove has no length (a key's)".to_owned());
            }
            if groove.options().any(|name| name.trim().is_empty()) {
                return Err("the groove's options are names of the part's parameters".to_owned());
            }
        }
        // A pipe end (mitcad#7161), its thread the frame's.
        if let Some(port) = &self.port {
            port.check(self.kind, self.thread.as_ref().map(|t| t.side))?;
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
        self.evaluate(&mut |id| param_number(params, *id), &mut |id| {
            param_text(params, *id)
        })
    }
}

/// A text parameter's text, for a mount frame's system (mitcad#3997).
pub fn param_text(params: &Parameters, id: ParamId) -> Result<String, String> {
    match (params.get(id), params.text(id)) {
        (_, Some(text)) => Ok(text.to_owned()),
        (Some(_), None) => Err(format!(
            "parameter {} is a number, not a text",
            params.name(id)
        )),
        (None, None) => Err(format!("parameter {} does not exist", params.name(id))),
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

/// Whether a system name a command gives is a text of the design's
/// parameters (mitcad#3997): an expression that refers to them and gives
/// a text (`System`, `System & ' Heavy'`). A name that is no expression
/// (`openGrid Lite`), names no parameter (`Gridfinity` in a design without
/// one of that name) or gives no text is a name.
fn is_text_expression(text: &str, params: &Parameters) -> bool {
    let Ok(expr) = crate::expr::Expr::parse(text) else {
        return false;
    };
    let refers = expr
        .references()
        .iter()
        .any(|name| params.find(name).is_some());
    refers && params.table().evaluate_text(text).is_ok()
}

/// A joint origin of a command whose mount names a system by a text of
/// the design's parameters as a plain string (`"system": "System"`) with
/// that string as the parameters' text (`{"param": "System"}`), so that
/// the system follows them (mitcad#3997); None when it has none.
pub fn settle_mount_texts(
    def: &super::FeatureDef<ValueInput>,
    params: &Parameters,
) -> Option<super::FeatureDef<ValueInput>> {
    let super::FeatureDef::JointOrigin(origin) = def else {
        return None;
    };
    let mount = origin.mount.as_ref()?;
    let settle = |t: &MountText| match t {
        MountText::Name(name) if is_text_expression(name, params) => Some(MountText::Param {
            param: ValueInput::Name(name.clone()),
        }),
        _ => None,
    };
    let system = mount.system.as_ref().and_then(settle);
    let systems: Vec<Option<MountText>> = mount.systems.iter().flatten().map(settle).collect();
    // A threaded end's designation from a table's column (mitcad#6756).
    let designation = mount
        .thread
        .as_ref()
        .and_then(|t| t.designation.as_ref())
        .and_then(settle);
    // A pipe end's size, class, standard and bolts (mitcad#7161).
    let mut port = mount.port.clone();
    let mut port_follows = false;
    for text in port.iter_mut().flat_map(MountPort::texts_mut) {
        if let Some(settled) = settle(text) {
            *text = settled;
            port_follows = true;
        }
    }
    if system.is_none()
        && designation.is_none()
        && !port_follows
        && systems.iter().all(Option::is_none)
    {
        return None;
    }
    let mut settled = origin.clone();
    let spec = settled.mount.as_mut().expect("has a mount");
    if let Some(system) = system {
        spec.system = Some(system);
    }
    if let (Some(thread), Some(designation)) = (spec.thread.as_mut(), designation) {
        thread.designation = Some(designation);
    }
    spec.port = port;
    if let Some(list) = spec.systems.as_mut() {
        for (slot, new) in list.iter_mut().zip(systems) {
            if let Some(new) = new {
                *slot = new;
            }
        }
    }
    Some(super::FeatureDef::JointOrigin(settled))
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

/// [`mount_of`] with its values from the document's parameters and a
/// threaded end's size from its features (mitcad#6756); an error in words
/// when one is not what the frame takes.
pub fn evaluated_mount_of(
    feature_name: &str,
    def: &JointOriginDef,
    params: &Parameters,
    features: &[std::sync::Arc<super::FeatureEntry>],
) -> Option<Result<MountSpec, String>> {
    let spec = mount_of(feature_name, def)?;
    Some(spec.evaluated(params).map(|mut spec| {
        if let Some(thread) = &mut spec.thread {
            thread.read(features, params);
        }
        spec
    }))
}

impl FeatureInfo for JointOriginDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.geometry.add_to(&mut references);
        // The threads a threaded end takes its size from (mitcad#6756).
        if let Some(thread) = self.mount.as_ref().and_then(|m| m.thread.as_ref()) {
            references.features.extend(thread.features.iter().copied());
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_geometry(ctx, &self.geometry)?;
        if let Some(o) = &self.frame_override {
            o.check()?;
        }
        if let Some(mount) = &self.mount {
            mount.check().map_err(|e| format!("mount: {e}"))?;
            if let Some(thread) = &mount.thread {
                thread
                    .check_features(ctx)
                    .map_err(|e| format!("mount: {e}"))?;
            }
        }
        Ok(())
    }

    /// A mount frame's values of the parameters as they are now
    /// (mitcad#2691): cells of 2.5 are refused.
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if let Some(mount) = &self.mount {
            // A text (a system, mitcad#3997) is not checked here: any
            // text is a name. A parameter's thread size (mitcad#6756) is
            // looked up when the frame is evaluated, by the text itself.
            let mut spec = mount
                .values(&mut |id| Ok(value(*id)), &mut |_| Ok("text".to_owned()))
                .map_err(|e| format!("mount: {e}"))?;
            let given = mount.thread.as_ref().and_then(|t| t.designation.as_ref());
            if let Some(thread) = &mut spec.thread
                && matches!(given, Some(MountText::Param { .. }))
            {
                thread.designation = None;
            }
            spec.check().map_err(|e| format!("mount: {e}"))?;
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: a datum, made again.
        false
    }

    fn role(&self) -> RecomputeRole {
        RecomputeRole::Barrier
    }
}

impl<K: Kernel> Evaluate<K> for JointOriginDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // A mount frame's values read again with the parameters
        // (mitcad#2691): one that a change makes wrong fails the frame.
        // Its system's text too (mitcad#3997), read through the one context.
        if let Some(mount) = &self.mount {
            let reader = std::cell::RefCell::new(&mut *ctx);
            mount
                .evaluate(&mut |id| reader.borrow_mut().param(*id), &mut |id| {
                    reader.borrow_mut().param_text(*id)
                })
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
    /// Its members: occurrence paths from the feature's component. A
    /// member of one level is an occurrence placed in the component (saved
    /// as its uid, `"O3"`, as before mitcad#4009). Longer ones reach the
    /// parts of Flexible placements (mitcad#4009, `"O1/O4"`): members
    /// through the same chain of Flexible placements (all but their last
    /// level) are joined for that chain alone ([`RigidGroupDef::within`]).
    /// Members at different levels (mitcad#4012: placed in the component
    /// and parts of Flexible placements in it, or parts of different
    /// ones) are joined per level, and the levels held to each other where
    /// the group recorded them ([`RigidGroupDef::levels`]).
    pub occurrences: Vec<OccurrencePath>,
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

    pub fn new(occurrences: Vec<OccurrencePath>) -> Self {
        Self {
            occurrences,
            relative: None,
            marker: PhantomData,
        }
    }

    /// A group of occurrences placed in its component (each a path of
    /// one level).
    pub fn of_occurrences(occurrences: Vec<OccurrenceUid>) -> Self {
        Self::new(
            occurrences
                .into_iter()
                .map(|o| OccurrencePath(vec![o]))
                .collect(),
        )
    }

    /// The chain of Flexible placements its members lie in (mitcad#4009):
    /// all but the last level of a member path, outermost first; empty
    /// for a group of occurrences placed in its own component. For a group
    /// across levels (mitcad#4012) the first member's chain.
    pub fn within(&self) -> &[OccurrenceUid] {
        match self.occurrences.first().and_then(|p| p.0.split_last()) {
            Some((_, chain)) => chain,
            None => &[],
        }
    }

    /// The members' occurrences, each placed in the component its chain
    /// ([`RigidGroupDef::within`] for a group of one level, mitcad#4012)
    /// ends in (the group's own component when the chain is empty).
    pub fn placed(&self) -> Vec<OccurrenceUid> {
        self.occurrences
            .iter()
            .filter_map(|p| p.0.last().copied())
            .collect()
    }

    /// The occurrences of a group of its own component's occurrences
    /// (every member one level); None for a group of the parts of
    /// Flexible placements (mitcad#4009).
    pub fn own(&self) -> Option<Vec<OccurrenceUid>> {
        self.occurrences
            .iter()
            .map(|p| match p.0.as_slice() {
                [o] => Some(*o),
                _ => None,
            })
            .collect()
    }

    /// Its members by level (mitcad#4012): per chain of Flexible
    /// placements they lie in (all but the last of a member path; empty
    /// for the occurrences placed in its component), in the order the
    /// members first name the chains, the indices of its members there.
    /// One level for a group of its component's occurrences and for one of
    /// the parts of one Flexible placement.
    pub fn levels(&self) -> Vec<(&[OccurrenceUid], Vec<usize>)> {
        let mut levels: Vec<(&[OccurrenceUid], Vec<usize>)> = Vec::new();
        for (i, member) in self.occurrences.iter().enumerate() {
            let chain = member.0.split_last().map_or(&[][..], |(_, chain)| chain);
            match levels.iter_mut().find(|(c, _)| *c == chain) {
                Some((_, members)) => members.push(i),
                None => levels.push((chain, vec![i])),
            }
        }
        levels
    }

    /// Whether its members lie at more than one level (mitcad#4012,
    /// [`RigidGroupDef::levels`]).
    pub fn across_levels(&self) -> bool {
        self.levels().len() > 1
    }

    /// The members placed in its component that it joins to each other
    /// there: those of one level (mitcad#4012: of a group across levels
    /// too); None when fewer than two are (a group of the parts of a
    /// Flexible placement, mitcad#4009).
    pub fn joined_in_component(&self) -> Option<Vec<OccurrenceUid>> {
        let members: Vec<OccurrenceUid> = self
            .occurrences
            .iter()
            .filter_map(|p| match p.0.as_slice() {
                [o] => Some(*o),
                _ => None,
            })
            .collect();
        (members.len() > 1).then_some(members)
    }

    /// The group of these of its members, in this order, with their
    /// recorded placements when it has them (mitcad#2946); without them
    /// when a member is not one of its own.
    pub fn of_members(&self, members: Vec<OccurrencePath>) -> Self {
        let relative = self.relative.as_ref().and_then(|relative| {
            // Each member in the first member's coordinates.
            let at = |o: &OccurrencePath| -> Option<Transform> {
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
        // Members at different levels are joined per level and the levels
        // held to each other (mitcad#4012).
        for (i, o) in self.occurrences.iter().enumerate() {
            if o.is_empty() {
                return Err("a rigid group's member is a component placed in it".to_owned());
            }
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

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: applied to the whole assembly.
        false
    }
}

impl<K: Kernel> Evaluate<K> for RigidGroupDef {
    fn evaluate(&self, _ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        Ok(FeatureOutput::default())
    }
}
