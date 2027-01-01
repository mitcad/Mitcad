// SPDX-License-Identifier: MIT
//! Joints between occurrences (mitcad#55, phases 1 and 2): the kinematic
//! vocabulary (joint kinds and their free motions), joint frames on
//! geometry of an occurrence's component, and what recompute does with the
//! joint features of `features/joint.rs`.
//!
//! A joint connects origin `a` to origin `b`. Each origin is geometry of an
//! occurrence's component (an occurrence path relative to the joint's own
//! component; the empty path is that component's own geometry), resolved
//! there to a frame and moved by the occurrences' placements into the
//! joint's component. The joint holds when
//!
//! `frame_a = frame_b · motion(values) · Rz(angle) · T(x_offset, y_offset, offset) · flip`
//!
//! where `motion` is the kind's free motions at some values, along and
//! about frame `b`'s axes (see [`JointKind::motions`],
//! [`motion_transform`]), the offsets are along the axes as the angle
//! turned them (X Offset and Y Offset, mitcad#4298; 0 unless given), and
//! `flip` turns frame `a` over (half a turn about its x axis): without it
//! the frames' z axes point the same way.
//!
//! Each free motion is driven to a value (held there) when the joint has a
//! position for it, else its rest value; without either it is free. Free
//! motions stay within their limits.
//!
//! Recompute solves the joints with the joint solver
//! (`mitcad_solver::RigidSystem`): at a joint's point of the timeline, the
//! joints in effect in its component that share moving occurrences with
//! it (through each other) are solved together from where the occurrences
//! are, moving them as little as possible. A body of the solver is a unit:
//! a top-level occurrence of the component with those its rigid groups
//! join to it; grounded units and the component's own geometry stay. What
//! needs no iteration is placed first: a joint between a fixed side (or
//! one already joined to something fixed) and a free one moves the free
//! side, with what is joined to it so far, onto the other at the driven
//! values (else at the free values nearest to where it is); between two
//! free sides `a`'s side moves. Joints that close loops are iterated.
//! A new joint moves only what it needs to hold (mitcad#2199): the joints
//! before it that hold where the occurrences are start their free motions
//! there (not at their `start` values), and units that hang on the rest
//! by such joints alone (cut off by one joint from everything fixed and
//! from the new joint's sides) are left out of the solve and follow the
//! unit they hang on, so an earlier joint's free motions do not take up
//! the new joint's motion. A unit that rigid joints hold, where they
//! hold, to something fixed stays as a grounded one does
//! (mitcad#3001, `held_units`): the solve does not go on through it. A
//! copy that a pattern of components or Pattern at Points places stays as
//! a grounded one does too (mitcad#3594, [`stays_in_solve`]): its pattern
//! places it, as a pattern of bodies places copies that are the
//! component's own geometry. Constraint rows a later Move or captured
//! position moved off (mitcad#3727) are left out of the solve
//! (mitcad#4006): that feature keeps its effect. Where every joint and
//! row a set's solve takes holds where the occurrences are, new
//! constraint rows that hold there too are not solved at all, and new
//! ones that do not are first solved with only the units on their own
//! sides free, the others held where they are (mitcad#4315,
//! `solve_own_sides`): the solver's iteration on a loop of rows that
//! agree only within the check's tolerance slid occurrences along what
//! the rows leave free. The
//! occurrences that moved get placement changes of the joint feature
//! (`PlacementChange::Set`, applied as other features' are); their own
//! transforms stay the starting placements. Joints that contradict each
//! other, or cannot hold from where the occurrences are, fail the joint
//! feature with a message naming them.
//!
//! A path below a top-level occurrence only locates geometry: a joint
//! moves the top-level occurrence of its path (the whole sub-assembly),
//! never an occurrence inside it; joints inside a sub-assembly are the
//! sub-component's own features. A flexible occurrence (mitcad#1793) is
//! the exception: its component's joints come along into its parent's
//! solve, moving the occurrences placed in it for that occurrence alone
//! ([`Flexed`]), so a path below it moves the inner occurrence (a unit
//! `under` it) when the component's joints move that one. Flexible
//! occurrences nest (mitcad#1805): the joints a flexible occurrence brings
//! into its component are brought on into the parent of each flexible
//! occurrence of that component, `under` the chain of flexible
//! occurrences they come through.
//!
//! Degrees of freedom are the rank of the joint equations where the
//! occurrences are ([`dof_report`]); [`drag`] pulls an occurrence toward a
//! point while the joints hold.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use mitcad_solver::{
    BodyId, ConstraintPart, Freedom, JointId, JointMotion, Pose, RigidJoint, RigidOptions,
    RigidResult, RigidSystem, SolveStatus,
};
use serde::{Deserialize, Serialize};

use crate::assembly::{Assembly, inverse};
use crate::constraints::{
    self, ConstraintSetResult, Geo, RowResult, RowValues, resolve_geo, row_spec,
};
use crate::datum::{Datum, Vec3};
use crate::document::DocState;
use crate::features::constraint_set::row_label;
use crate::features::feature_links::FeatureLink;
use crate::features::geom_ref::{self, GeomRef, Resolver};
use crate::features::joint::{
    FrameOverride, JointOrigin, OccurrencePath, OffsetFrom, RelativeFrame, RigidGroupDef,
};
use crate::features::{FeatureDef, FeatureEntry, PlacementChange, SketchOutput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::parameters::{ParamId, Parameters};
use crate::recompute::{BodyState, Recomputed, Versioned, place};
use crate::sketch::geometry::Curve2;
use crate::thread_seat::{SeatNote, ThreadSeat, ThreadedEnd, seat, threaded_point};
use crate::transform::Transform;
use mitcad_model_base::internal::datum::{canonical_axis, default_x_axis};
use mitcad_vec3::unit;
use mitcad_vec3::{cross, dot};

mod index;
mod kept;

use index::HeldUnits;
pub(crate) use index::JointIndex;
pub(crate) use kept::JointWork;

/// Distances below this hold a joint, mm.
const LINEAR: f64 = 1e-6;
/// Rotation matrix entries within this hold a joint.
const ANGULAR: f64 = 1e-7;

/// How a joint lets its two sides move against each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JointKind {
    /// No motion.
    Rigid,
    /// Turns about z.
    Revolute,
    /// Slides along x, y or z ([`SlideAxis`]).
    Slider,
    /// Turns about z and slides along it.
    Cylindrical,
    /// Turns about z and slides along x.
    PinSlot,
    /// Slides along x and y and turns about z.
    Planar,
    /// Turns about x, y and z.
    Ball,
}

impl JointKind {
    pub const ALL: [Self; 7] = [
        Self::Rigid,
        Self::Revolute,
        Self::Slider,
        Self::Cylindrical,
        Self::PinSlot,
        Self::Planar,
        Self::Ball,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rigid => "rigid",
            Self::Revolute => "revolute",
            Self::Slider => "slider",
            Self::Cylindrical => "cylindrical",
            Self::PinSlot => "pin_slot",
            Self::Planar => "planar",
            Self::Ball => "ball",
        }
    }

    /// The free motions in the order their values compose
    /// ([`motion_transform`]).
    pub fn motions(self, slide: SlideAxis) -> Vec<Motion> {
        use Motion as M;
        match self {
            Self::Rigid => vec![],
            Self::Revolute => vec![M::Rz],
            Self::Slider => vec![slide.motion()],
            Self::Cylindrical => vec![M::Tz, M::Rz],
            Self::PinSlot => vec![M::Tx, M::Rz],
            Self::Planar => vec![M::Tx, M::Ty, M::Rz],
            Self::Ball => vec![M::Rz, M::Ry, M::Rx],
        }
    }

    /// The motions it takes away from the side it connects (6 less its
    /// free motions).
    pub fn constraints(self) -> u32 {
        6 - self.motions(SlideAxis::Z).len() as u32
    }
}

impl fmt::Display for JointKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One free motion of a joint, in the joint's frame: a slide along an axis
/// (mm) or a turn about it (radians, right-handed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    Tx,
    Ty,
    Tz,
    Rx,
    Ry,
    Rz,
}

impl Motion {
    pub const ALL: [Self; 6] = [Self::Tx, Self::Ty, Self::Tz, Self::Rx, Self::Ry, Self::Rz];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tx => "tx",
            Self::Ty => "ty",
            Self::Tz => "tz",
            Self::Rx => "rx",
            Self::Ry => "ry",
            Self::Rz => "rz",
        }
    }

    pub fn is_rotation(self) -> bool {
        matches!(self, Self::Rx | Self::Ry | Self::Rz)
    }

    fn axis(self) -> Vec3 {
        match self {
            Self::Tx | Self::Rx => [1.0, 0.0, 0.0],
            Self::Ty | Self::Ry => [0.0, 1.0, 0.0],
            Self::Tz | Self::Rz => [0.0, 0.0, 1.0],
        }
    }

    /// The transform of this motion alone at `value`.
    fn transform(self, value: f64) -> Transform {
        if self.is_rotation() {
            Transform::rotation([0.0; 3], self.axis(), value).expect("unit axis")
        } else {
            Transform::translation(self.axis().map(|a| a * value))
        }
    }
}

impl fmt::Display for Motion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The axis a slider slides along, in the joint's frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideAxis {
    X,
    Y,
    #[default]
    Z,
}

impl SlideAxis {
    pub fn is_z(&self) -> bool {
        *self == Self::Z
    }

    pub fn motion(self) -> Motion {
        match self {
            Self::X => Motion::Tx,
            Self::Y => Motion::Ty,
            Self::Z => Motion::Tz,
        }
    }
}

// Frames.

/// A frame as the rigid transform from its own coordinates to the
/// coordinates it is given in: x, y = z × x and z as the columns.
#[doc(hidden)]
pub fn frame(origin: Vec3, x_axis: Vec3, z_axis: Vec3) -> Transform {
    let y_axis = cross(z_axis, x_axis);
    Transform {
        linear: std::array::from_fn(|r| [x_axis[r], y_axis[r], z_axis[r]]),
        translation: origin,
    }
}

/// A frame through `origin` with the unit z axis `z` and its default x
/// axis (the model X projected, Y when z is along X).
pub(crate) fn frame_along(origin: Vec3, z: Vec3) -> Transform {
    frame(origin, default_x_axis(z), z)
}

/// The columns of a frame: origin, x, y and z axes.
#[doc(hidden)]
pub fn frame_parts(t: &Transform) -> [Vec3; 4] {
    let column = |c: usize| -> Vec3 { std::array::from_fn(|r| t.linear[r][c]) };
    [t.translation, column(0), column(1), column(2)]
}

/// The transform of the motions at their values, composed in the kind's
/// order (`Tz · Rz` for a cylindrical joint, `Tx · Ty · Rz` for a planar
/// one, `Rz · Ry · Rx` for a ball); missing values are zero.
pub fn motion_transform(
    kind: JointKind,
    slide: SlideAxis,
    values: &BTreeMap<Motion, f64>,
) -> Transform {
    kind.motions(slide)
        .into_iter()
        .fold(Transform::IDENTITY, |t, m| {
            t.after(&m.transform(values.get(&m).copied().unwrap_or(0.0)))
        })
}

/// The fixed part of a joint between its frames: the angle about z, the
/// offset along z and the flip (half a turn about x).
#[doc(hidden)]
pub fn alignment(angle: f64, offset: f64, flip: bool) -> Transform {
    shifted_alignment(angle, [0.0, 0.0, offset], flip)
}

/// [`alignment`] with offsets along all three axes (mitcad#4298): the
/// angle about z, then `shift` [x, y, z] along the joint's axes as the
/// angle turned them, then the flip:
/// `Rz(angle) · T(x_offset, y_offset, offset) · flip`. A joint's X Offset
/// and Y Offset slide its origin across its z axis, Offset along it.
#[doc(hidden)]
pub fn shifted_alignment(angle: f64, shift: [f64; 3], flip: bool) -> Transform {
    let turn = Motion::Rz.transform(angle);
    let lift = Transform::translation(shift);
    let over = if flip {
        Motion::Rx.transform(std::f64::consts::PI)
    } else {
        Transform::IDENTITY
    };
    turn.after(&lift).after(&over)
}

// Offsets measured from faces (mitcad#5789).

/// A reference of a joint's offset as the closed form takes it, in its
/// side's component: a point on it, and a plane's normal or an axis'
/// direction that must be square to the offset's axis (none for a point,
/// a circle's centre or a frame kept for a linked design shown by its
/// envelope).
#[derive(Debug, Clone, Copy, PartialEq)]
#[doc(hidden)]
pub struct OffsetGeo {
    pub point: Vec3,
    pub normal: Option<Vec3>,
    pub axis: Option<Vec3>,
}

impl OffsetGeo {
    /// A frame kept for a linked design shown by its envelope: its origin.
    pub fn kept(frame: &Transform) -> Self {
        Self {
            point: frame.translation,
            normal: None,
            axis: None,
        }
    }

    /// A constraint reference's kind and frame (`resolve_geo`) as an
    /// offset's reference: a planar face or plane its normal, a point, a
    /// sphere or a circle its centre, an axis its direction. A curved face
    /// is refused in words (`on`: where it is, `Plate:1`).
    pub fn of(geometry: &GeomRef, geo: &Geo, on: &str) -> Result<Self, String> {
        use crate::constraints::GeoKind;
        let [point, _, _, z] = frame_parts(&geo.frame);
        if matches!(geometry, GeomRef::Face { .. }) && geo.kind != GeoKind::Plane {
            return Err(format!(
                "the face on {on} is curved: pick a planar face, a point, a circle's edge or an \
                 axis"
            ));
        }
        Ok(match geo.kind {
            GeoKind::Plane => Self {
                point,
                normal: Some(z),
                axis: None,
            },
            GeoKind::Axis | GeoKind::Cylinder => Self {
                point,
                normal: None,
                axis: Some(z),
            },
            GeoKind::Point | GeoKind::Sphere | GeoKind::Circle => Self {
                point,
                normal: None,
                axis: None,
            },
        })
    }
}

/// Which side's reference of an offset is not square to its axis
/// ([`plain_offset`]): 0 for side A, 1 for side B.
#[doc(hidden)]
pub type OffsetMisfit = usize;

/// How far a direction may lean off square, in radians (as the
/// constraints' angular tolerance).
const OFFSET_SQUARE: f64 = 1e-6;

/// The plain offset along the joint's axis `axis` (0 x, 1 y, 2 z, as Angle
/// turns it) that puts reference `a` (in side A's component, whose origin
/// frame there is `local_a`) `value` from reference `b` (in side B's,
/// `local_b`) along that axis, where the joint places its frame: the free
/// motions at 0 (mitcad#5789). With `frame_a = frame_b · Rz(angle) ·
/// T(shift) · flip` the distance is `shift[axis] + (flip · local_a⁻¹ ·
/// p_a)[axis] − (Rz(−angle) · local_b⁻¹ · p_b)[axis]`, so the plain offset
/// is `value − (flip · local_a⁻¹ · p_a)[axis] + (Rz(−angle) · local_b⁻¹ ·
/// p_b)[axis]`: independent of the placements, so 0 mm keeps two faces
/// flush whatever the parts' sizes. Fails with the side whose plane is not
/// square to the axis or whose axis is not across it.
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn plain_offset(
    value: f64,
    axis: usize,
    a: &OffsetGeo,
    local_a: &Transform,
    b: &OffsetGeo,
    local_b: &Transform,
    angle: f64,
    flip: bool,
) -> Result<f64, OffsetMisfit> {
    let over = if flip {
        Motion::Rx.transform(std::f64::consts::PI)
    } else {
        Transform::IDENTITY
    };
    let into_a = over.after(&inverse(local_a));
    let into_b = Motion::Rz.transform(-angle).after(&inverse(local_b));
    for (side, geo, into) in [(0, a, &into_a), (1, b, &into_b)] {
        if let Some(n) = geo.normal.and_then(unit) {
            let along = into.apply_vector(n)[axis].abs();
            if (1.0 - along * along).max(0.0).sqrt() > OFFSET_SQUARE {
                return Err(side);
            }
        }
        if let Some(d) = geo.axis.and_then(unit)
            && into.apply_vector(d)[axis].abs() > OFFSET_SQUARE
        {
            return Err(side);
        }
    }
    Ok(value - into_a.apply_point(a.point)[axis] + into_b.apply_point(b.point)[axis])
}

/// The plain offsets that put a planar face of side A flush with a
/// parallel planar face of side B along the joint's axis `axis`
/// (mitcad#5789: a drag of an offset's arrow snaps to them): for each pair
/// of the faces given (each with its index, a point on it and its outward
/// normal in its side's component), square to the axis, the plain offset
/// at which they lie in one plane, with the free motions at 0. Sorted by
/// the value, each value once (the first pair that gives it).
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn flush_offsets(
    axis: usize,
    faces_a: &[(usize, Vec3, Vec3)],
    local_a: &Transform,
    faces_b: &[(usize, Vec3, Vec3)],
    local_b: &Transform,
    angle: f64,
    flip: bool,
) -> Vec<(f64, usize, usize)> {
    let geo = |point: Vec3, normal: Vec3| OffsetGeo {
        point,
        normal: Some(normal),
        axis: None,
    };
    let mut found: Vec<(f64, usize, usize)> = Vec::new();
    for (ia, pa, na) in faces_a {
        for (ib, pb, nb) in faces_b {
            if let Ok(value) = plain_offset(
                0.0,
                axis,
                &geo(*pa, *na),
                local_a,
                &geo(*pb, *nb),
                local_b,
                angle,
                flip,
            ) {
                found.push((value, *ia, *ib));
            }
        }
    }
    found.sort_by(|x, y| x.0.total_cmp(&y.0));
    found.dedup_by(|later, first| (later.0 - first.0).abs() <= 1e-9);
    found
}

/// The values of the free motions that give `relative` (the motion part
/// of frame `a` in frame `b`: `frame_b⁻¹ · frame_a · alignment⁻¹`), or
/// None when the motions cannot give it: the joint does not hold.
pub fn motion_values(
    kind: JointKind,
    slide: SlideAxis,
    relative: &Transform,
) -> Option<BTreeMap<Motion, f64>> {
    let r = &relative.linear;
    let t = relative.translation;
    let scale = 1.0 + t.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let zero = |v: f64| v.abs() <= LINEAR * scale;
    let no_turn =
        (0..3).all(|i| (0..3).all(|j| (r[i][j] - f64::from(u8::from(i == j))).abs() <= ANGULAR));
    // Turns about z only: z stays z.
    let about_z = r[0][2].abs() <= ANGULAR && r[1][2].abs() <= ANGULAR && r[2][2] > 0.0;
    let rz = || r[1][0].atan2(r[0][0]);
    let values: Vec<(Motion, f64)> = match kind {
        JointKind::Rigid => (no_turn && t.iter().all(|v| zero(*v))).then(Vec::new)?,
        JointKind::Revolute => {
            (about_z && t.iter().all(|v| zero(*v))).then(|| vec![(Motion::Rz, rz())])?
        }
        JointKind::Slider => {
            let along = slide.motion();
            let index = match slide {
                SlideAxis::X => 0,
                SlideAxis::Y => 1,
                SlideAxis::Z => 2,
            };
            let off = (0..3).filter(|i| *i != index).all(|i| zero(t[i]));
            (no_turn && off).then(|| vec![(along, t[index])])?
        }
        JointKind::Cylindrical => (about_z && zero(t[0]) && zero(t[1]))
            .then(|| vec![(Motion::Tz, t[2]), (Motion::Rz, rz())])?,
        JointKind::PinSlot => (about_z && zero(t[1]) && zero(t[2]))
            .then(|| vec![(Motion::Tx, t[0]), (Motion::Rz, rz())])?,
        JointKind::Planar => (about_z && zero(t[2]))
            .then(|| vec![(Motion::Tx, t[0]), (Motion::Ty, t[1]), (Motion::Rz, rz())])?,
        JointKind::Ball => t.iter().all(|v| zero(*v)).then(|| {
            // R = Rz(c) · Ry(b) · Rx(a).
            let ry = (-r[2][0]).clamp(-1.0, 1.0).asin();
            let (rx, rz) = if r[2][0].abs() < 1.0 - 1e-12 {
                (r[2][1].atan2(r[2][2]), r[1][0].atan2(r[0][0]))
            } else {
                // Gimbal lock: the x turn is taken by z.
                (0.0, (-r[0][1]).atan2(r[1][1]))
            };
            vec![(Motion::Rz, rz), (Motion::Ry, ry), (Motion::Rx, rx)]
        })?,
    };
    // Rounding noise of a joint at rest reads as zero.
    Some(
        values
            .into_iter()
            .map(|(m, v)| (m, if v.abs() < 1e-12 { 0.0 } else { v }))
            .collect(),
    )
}

/// A frame's override: given parts replace the resolved ones (in the
/// component's coordinates); the x axis is projected onto the plane across
/// z, or the default when it is along z.
#[doc(hidden)]
pub fn apply_override(frame_in: &Transform, o: &FrameOverride) -> Result<Transform, String> {
    let o = &absolute_override(frame_in, o);
    let [origin, x, _, z] = frame_parts(frame_in);
    let origin = o.origin.unwrap_or(origin);
    let z = match o.z_axis {
        Some(z) => unit(z).ok_or("the frame's z axis is zero")?,
        None => z,
    };
    let hint = o.x_axis.unwrap_or(x);
    let projected = unit(std::array::from_fn(|i| hint[i] - z[i] * dot(z, hint)));
    let x = match (projected, o.x_axis) {
        (Some(x), _) => x,
        (None, Some(_)) => return Err("the frame's x axis must not be along its z axis".to_owned()),
        (None, None) => default_x_axis(z),
    };
    let turned = frame(origin, x, z);
    // The shift along the frame's own axes as they are now.
    Ok(match o.shift {
        Some(shift) => frame(turned.apply_point(shift), x, z),
        None => turned,
    })
}

// Overrides relative to the frame (mitcad#2286).

/// The frame an override's relative parts are measured in
/// ([`RelativeFrame`]): the resolved frame, or with `nearest` the point of
/// its x-y plane nearest to the component's origin with its axes.
fn relative_anchor(frame_in: &Transform, nearest: bool) -> Transform {
    if !nearest {
        return *frame_in;
    }
    let [origin, x, _, z] = frame_parts(frame_in);
    let along = dot(origin, z);
    frame(std::array::from_fn(|i| z[i] * along), x, z)
}

/// An override with its relative parts ([`RelativeFrame`], mitcad#2286)
/// given in the component's coordinates for the resolved frame
/// `frame_in`, as `origin`, `z_axis` and `x_axis` (each relative part
/// taking the place of the absolute one); an override without them as it
/// is.
#[doc(hidden)]
pub fn absolute_override(frame_in: &Transform, o: &FrameOverride) -> FrameOverride {
    let Some(r) = o.relative else {
        return *o;
    };
    let anchor = relative_anchor(frame_in, r.nearest);
    FrameOverride {
        origin: r.origin.map(|p| anchor.apply_point(p)).or(o.origin),
        z_axis: r.z_axis.map(|v| anchor.apply_vector(v)).or(o.z_axis),
        x_axis: r.x_axis.map(|v| anchor.apply_vector(v)).or(o.x_axis),
        shift: o.shift,
        relative: None,
        thread_end: o.thread_end,
    }
}

/// An override with its origin and axes measured in the resolved frame
/// `frame_in` instead (mitcad#2286; with `nearest` from the point of its
/// plane nearest to the component's origin): the same frame while the
/// geometry stays, moving and turning with it when it moves. Its shift is
/// kept; one without an origin or axes stays as it is.
#[doc(hidden)]
pub fn relative_override(frame_in: &Transform, o: &FrameOverride, nearest: bool) -> FrameOverride {
    let a = absolute_override(frame_in, o);
    if a.origin.is_none() && a.z_axis.is_none() && a.x_axis.is_none() {
        return a;
    }
    let back = inverse(&relative_anchor(frame_in, nearest));
    FrameOverride {
        origin: None,
        z_axis: None,
        x_axis: None,
        shift: a.shift,
        relative: Some(RelativeFrame {
            origin: a.origin.map(|p| back.apply_point(p)),
            z_axis: a.z_axis.map(|v| back.apply_vector(v)),
            x_axis: a.x_axis.map(|v| back.apply_vector(v)),
            nearest,
        }),
        thread_end: a.thread_end,
    }
}

/// Whether an override on `geometry` is kept relative to its frame
/// (mitcad#2286), and how: `Some(false)` from the frame of an origin
/// plane, axis or point, construction geometry or a fixed plane;
/// `Some(true)` from the point of a planar face's plane nearest to the
/// component's origin (the face's frame is at its middle, which moves
/// when the face grows); None for other geometry, whose override stays
/// in the component's coordinates.
#[doc(hidden)]
pub fn relative_form(r: &mut impl Resolver, geometry: &GeomRef) -> Option<bool> {
    match geometry {
        GeomRef::Origin(_) | GeomRef::Datum(_) | GeomRef::FixedPlane { .. } => Some(false),
        GeomRef::Face { body, face } => {
            let shape = r.shape(*body).ok()?;
            let face = crate::features::renamed::face_for(r, (*body, &shape), face).ok()?;
            matches!(
                r.kernel().face_geometry(&shape, &face).ok()?,
                crate::datum::SurfaceGeometry::Plane { .. }
            )
            .then_some(true)
        }
        _ => None,
    }
}

/// The frame of a joint origin's geometry in its component's coordinates:
///
/// - a planar face: its middle, z its outward normal;
/// - a cylindrical, conical or toroidal face: its axis (z along the axis's
///   largest component), at the axis point nearest to the face's middle
///   or the torus' centre; a sphere: its centre, the component's axes;
/// - a circular edge: its centre and axis; a straight edge: its middle, z
///   along it;
/// - a vertex, a sketch point and any point: the point, the component's
///   axes; a sketch circle or arc: its centre, z the sketch's normal; a
///   sketch line: its start, z along it;
/// - a plane (origin, construction, joint origin, fixed): its frame; an
///   axis: its origin, z along it.
///
/// Other x axes are the default for z (the model X projected, Y when z is
/// along X).
#[doc(hidden)]
pub fn origin_frame(r: &mut impl Resolver, geometry: &GeomRef) -> Result<Transform, String> {
    let identity_at = Transform::translation;
    let datum_frame = |datum: Datum| match datum {
        Datum::Plane(p) => frame(p.origin, p.x_axis, p.normal()),
        Datum::Axis(a) => frame_along(a.origin, a.direction),
        Datum::Point(p) => identity_at(p.point),
    };
    if let Some(lost) = r.lost_in_link(geometry) {
        return Err(lost);
    }
    match geometry {
        GeomRef::Origin(origin) => Ok(datum_frame(origin.datum())),
        GeomRef::Datum(uid) => Ok(datum_frame(r.datum(*uid)?)),
        GeomRef::Face { body, face } => {
            let shape = r.shape(*body).map_err(|e| {
                crate::notice::about_place(crate::notice::NoticePlace::face(face.to_string()), &e)
            })?;
            let face = &crate::features::renamed::face_for(r, (*body, &shape), face)?;
            let kernel = r.kernel();
            let surface = kernel.face_geometry(&shape, face).map_err(|e| {
                crate::notice::about_place(
                    crate::notice::NoticePlace::face(face.to_string()),
                    &e.to_string(),
                )
            })?;
            use crate::datum::SurfaceGeometry as S;
            match surface {
                S::Plane { origin, normal } => {
                    // The middle of the face, else the plane's origin.
                    let middle = kernel.face_plane(&shape, face).map_or(origin, |p| p.origin);
                    Ok(frame_along(middle, normal))
                }
                S::Cylinder { origin, axis, .. } | S::Cone { origin, axis, .. } => {
                    Ok(frame_along(origin, axis))
                }
                S::Torus { center, axis, .. } => Ok(frame_along(center, axis)),
                S::Sphere { center, .. } => Ok(identity_at(center)),
                S::Other { kind } => Err(format!(
                    "face {face} ({kind}) has no plane, axis or center for a joint"
                )),
            }
        }
        GeomRef::Edge { body, edge } => {
            let shape = r.shape(*body).map_err(|e| {
                crate::notice::about_place(crate::notice::NoticePlace::edge(edge.to_string()), &e)
            })?;
            // A circular edge gives its circle alone: arcs of one circle
            // that a sketch change made equally like the name are one
            // frame (mitcad#4490).
            let edge = &crate::features::renamed::edge_of_circle_for(r, (*body, &shape), edge)?;
            use crate::datum::CurveGeometry as C;
            match r.kernel().edge_geometry(&shape, edge).map_err(|e| {
                crate::notice::about_place(
                    crate::notice::NoticePlace::edge(edge.to_string()),
                    &e.to_string(),
                )
            })? {
                C::Circle { center, normal, .. } => {
                    let axis = canonical_axis(unit(normal).ok_or("the circle has no normal")?);
                    Ok(frame_along(center, axis))
                }
                C::Line { start, end } => {
                    let along =
                        unit(std::array::from_fn(|i| end[i] - start[i])).ok_or_else(|| {
                            crate::notice::placed(
                                "the edge has no length",
                                crate::notice::NoticePlace::edge(edge.to_string()),
                                format!("edge {edge} has no length"),
                            )
                        })?;
                    Ok(frame_along(
                        std::array::from_fn(|i| (start[i] + end[i]) / 2.0),
                        along,
                    ))
                }
                C::Other { kind, .. } => Err(format!(
                    "edge {edge} ({kind}) is neither straight nor circular"
                )),
            }
        }
        GeomRef::SketchCurves { sketch, curves } if curves.len() == 1 => {
            let output = r.sketch(*sketch)?;
            let sketch_frame = output.frame;
            match output.solved.curves.get(&curves[0]) {
                Some(Curve2::Circle { center, .. } | Curve2::Arc { center, .. }) => Ok(frame(
                    sketch_frame.point(*center),
                    sketch_frame.x_axis,
                    sketch_frame.normal(),
                )),
                _ => {
                    let axis = geom_ref::resolve_axis(r, geometry)?;
                    Ok(frame_along(axis.origin, axis.direction))
                }
            }
        }
        GeomRef::FixedPlane { .. } => {
            let p = geom_ref::resolve_plane(r, geometry)?;
            Ok(frame(p.origin, p.x_axis, p.normal()))
        }
        GeomRef::FixedAxis { .. } => {
            let a = geom_ref::resolve_axis(r, geometry)?;
            Ok(frame_along(a.origin, a.direction))
        }
        GeomRef::Vertex { .. } | GeomRef::SketchPoint { .. } | GeomRef::FixedPoint(_) => {
            Ok(identity_at(geom_ref::resolve_point(r, geometry)?))
        }
        GeomRef::Mount { feature, name } => r.mount(*feature, name),
        GeomRef::Body(_) | GeomRef::SketchCurves { .. } | GeomRef::FeatureCurve(_) => Err(format!(
            "{geometry} gives no frame for a joint (a face, an edge, a point, a plane or an axis)"
        )),
    }
}

// Directions of origins on points (mitcad#3185).

/// The frame of a joint origin's direction geometry
/// ([`crate::features::joint::OriginDirection`]) in its component's
/// coordinates: z along its axis (a straight edge's from its start to its
/// end), at the axis' origin; a planar face's outward normal at its
/// middle, a plane's normal at its origin (mitcad#5789).
#[doc(hidden)]
pub fn direction_frame(r: &mut impl Resolver, geometry: &GeomRef) -> Result<Transform, String> {
    if planar(r, geometry)? {
        let plane = origin_frame(r, geometry)?;
        let z = unit(frame_parts(&plane)[3]).ok_or("the plane has no normal")?;
        return Ok(frame_along(plane.translation, z));
    }
    let axis = geom_ref::resolve_axis(r, geometry)?;
    let z = unit(axis.direction).ok_or("the direction has no length")?;
    Ok(frame_along(axis.origin, z))
}

/// Whether geometry is a plane a direction takes the normal of
/// (mitcad#5789): a planar face, an origin or construction plane (a joint
/// origin's too) or a fixed plane. A face that is not found fails here.
fn planar(r: &mut impl Resolver, geometry: &GeomRef) -> Result<bool, String> {
    Ok(match geometry {
        GeomRef::Face { body, face } => {
            let shape = r.shape(*body)?;
            let face = crate::features::renamed::face_for(r, (*body, &shape), face)?;
            matches!(
                r.kernel().face_geometry(&shape, &face),
                Ok(crate::datum::SurfaceGeometry::Plane { .. })
            )
        }
        GeomRef::Origin(o) => o.kind() == crate::datum::DatumKind::Plane,
        GeomRef::Datum(uid) => matches!(r.datum(*uid)?, Datum::Plane(_)),
        GeomRef::FixedPlane { .. } => true,
        _ => false,
    })
}

/// The frame of an as-built slider's line (mitcad#3856) as
/// [`direction_frame`] gives it, but only for a straight one
/// (mitcad#3914): an edge that is not straight fails with
/// [`SLIDE_DIRECTION_NOT_STRAIGHT`], where [`direction_frame`] would take
/// a circular edge's axis and slide along that. The definition's check
/// refuses the other geometry that is no line (a face, a sketch circle)
/// before evaluation; only evaluation tells whether an edge is straight.
#[doc(hidden)]
pub fn line_frame(r: &mut impl Resolver, geometry: &GeomRef) -> Result<Transform, String> {
    if let GeomRef::Edge { body, edge } = geometry {
        let shape = r.shape(*body)?;
        let edge = &crate::features::renamed::edge_for(r, (*body, &shape), edge)?;
        let curve = r.kernel().edge_geometry(&shape, edge).map_err(|e| {
            crate::notice::about_place(
                crate::notice::NoticePlace::edge(edge.to_string()),
                &e.to_string(),
            )
        })?;
        if !matches!(curve, crate::datum::CurveGeometry::Line { .. }) {
            return Err(SLIDE_DIRECTION_NOT_STRAIGHT.to_owned());
        }
    }
    direction_frame(r, geometry)
}

/// Which frame of a joint's geometry is resolved: an origin's
/// ([`origin_frame`]), a direction's ([`direction_frame`], mitcad#3185) or
/// an as-built slider's straight line ([`line_frame`], mitcad#3914), or a
/// flat face's at its middle ([`middle_frame`], mitcad#6892).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameOf {
    Origin,
    Direction,
    Line,
    Middle,
}

/// [`origin_frame`], [`direction_frame`], [`line_frame`] or
/// [`middle_frame`], as `of` asks.
fn frame_of(r: &mut impl Resolver, geometry: &GeomRef, of: FrameOf) -> Result<Transform, String> {
    match of {
        FrameOf::Origin => origin_frame(r, geometry),
        FrameOf::Direction => direction_frame(r, geometry),
        FrameOf::Line => line_frame(r, geometry),
        FrameOf::Middle => middle_frame(r, geometry),
    }
}

/// A flat face's frame at the middle of its outline (mitcad#6892,
/// `face_outline.rs`), which a hole in the face does not move; where the
/// kernel lists no outline, and for other geometry, [`origin_frame`].
fn middle_frame(r: &mut impl Resolver, geometry: &GeomRef) -> Result<Transform, String> {
    let frame = origin_frame(r, geometry)?;
    Ok(at_middle(
        frame,
        crate::face_outline::face_middle(r, geometry),
    ))
}

/// `frame` moved to a face's middle, when it is known.
fn at_middle(frame: Transform, middle: Option<Vec3>) -> Transform {
    Transform {
        translation: middle.unwrap_or(frame.translation),
        ..frame
    }
}

/// An origin's frame `frame_in` aimed along a direction (mitcad#3185): at
/// its origin, z along the z axis of `along` (a [`direction_frame`]),
/// reversed with `reverse`, and the default x axis for that z, as any
/// frame along an axis has it.
#[doc(hidden)]
pub fn aimed(frame_in: &Transform, along: &Transform, reverse: bool) -> Transform {
    let z = frame_parts(along)[3];
    let z = if reverse { z.map(|v| -v) } else { z };
    frame_along(frame_in.translation, z)
}

/// A slider's motion frame `frame_in` turned about its origin so that its
/// `slide` axis points along the unit vector `along` (an as-built
/// slider's picked line, mitcad#3856): the least turn that does it, half a
/// turn about the frame's next axis when `along` is the other way.
#[doc(hidden)]
pub fn slide_along(frame_in: &Transform, slide: SlideAxis, along: Vec3) -> Transform {
    let [origin, x, y, z] = frame_parts(frame_in);
    let (from, fallback) = match slide {
        SlideAxis::X => (x, y),
        SlideAxis::Y => (y, z),
        SlideAxis::Z => (z, x),
    };
    crate::transform::rotation_between(origin, from, along, fallback).after(frame_in)
}

/// A joint origin's frame in its component's coordinates as joints resolve
/// it: its geometry's ([`origin_frame`]), aimed along its direction
/// ([`aimed`], mitcad#3185) and given its override ([`apply_override`]).
#[doc(hidden)]
pub fn joint_origin_frame(
    r: &mut impl Resolver,
    origin: &JointOrigin,
) -> Result<Transform, String> {
    let mut local = origin_frame(r, &origin.geometry)?;
    if let Some(d) = &origin.direction {
        // Gone, in words (mitcad#3388).
        d.kept()?;
        let along = direction_frame(r, &d.geometry).map_err(|e| format!("direction: {e}"))?;
        local = aimed(&local, &along, d.reverse);
    }
    if let Some(o) = &origin.frame_override {
        local = apply_override(&local, o)?;
    }
    Ok(local)
}

/// The direction of a planar face's longest straight boundary edge
/// (mitcad#2000), on the face's plane, in its component's coordinates:
/// what a part placed on the face lines its sides up with. The face's
/// boundary as [`Kernel::face_boundary`] gives it, else its curves as
/// [`Kernel::curves_of`] does; of edges equally long the first. None for
/// other geometry, a face that is not planar or one without a straight
/// edge.
#[doc(hidden)]
pub fn face_edge_axis(r: &mut impl Resolver, geometry: &GeomRef) -> Option<Vec3> {
    let GeomRef::Face { body, face } = geometry else {
        return None;
    };
    let shape = r.shape(*body).ok()?;
    let face = crate::features::renamed::face_for(r, (*body, &shape), face).ok()?;
    let kernel = r.kernel();
    let crate::datum::SurfaceGeometry::Plane { normal, .. } =
        kernel.face_geometry(&shape, &face).ok()?
    else {
        return None;
    };
    let normal = unit(normal)?;
    let curves: Vec<crate::kernel::Curve3> = match kernel.face_boundary(&shape, &face) {
        Ok(boundary) if !boundary.is_empty() => boundary.into_iter().map(|(_, c)| c).collect(),
        _ => kernel
            .curves_of(&shape, &crate::topo::TopoName::Face(face.clone()))
            .ok()?,
    };
    let mut longest: Option<(f64, Vec3)> = None;
    for curve in &curves {
        let crate::kernel::Curve3::Line { start, end } = curve else {
            continue;
        };
        let run: Vec3 = std::array::from_fn(|i| end[i] - start[i]);
        // On the face's plane: the run less its part along the normal.
        let along = dot(run, normal);
        let flat: Vec3 = std::array::from_fn(|i| run[i] - normal[i] * along);
        let length = dot(flat, flat).sqrt();
        if length > 1e-9 && longest.is_none_or(|(most, _)| length > most + 1e-9) {
            longest = Some((length, flat));
        }
    }
    longest.and_then(|(_, run)| unit(run))
}

// Occurrence paths.

/// The component an occurrence path from `component` ends in: the last
/// occurrence's, or `component` itself for the empty path. Fails for an
/// occurrence that does not exist or is not placed where the path says.
#[doc(hidden)]
pub fn path_component(
    assembly: &Assembly,
    component: ComponentUid,
    path: &[OccurrenceUid],
) -> Result<ComponentUid, String> {
    let mut parent = component;
    for o in path {
        let occurrence = assembly
            .occurrence(*o)
            .ok_or_else(|| format!("occurrence {o} does not exist"))?;
        if occurrence.parent != parent {
            return Err(format!(
                "{} is placed in {}, not in {}",
                assembly.occurrence_name(*o),
                assembly.name(occurrence.parent),
                assembly.name(parent)
            ));
        }
        parent = occurrence.component;
    }
    Ok(parent)
}

/// The component a side of a joint (`second`: side B) or an as-built joint
/// ends in ([`path_component`]). A side whose path leads through an
/// occurrence that does not hold the next occurrence on it says so in
/// words, by the side's name in the joint's panel (mitcad#2705): the names
/// of the two components, a component and its copy that look alike
/// ("Gear (1)" and "Gear (1) (1)"), told the user nothing. An occurrence
/// that does not exist is reported as before.
fn side_component(
    assembly: &Assembly,
    component: ComponentUid,
    path: &[OccurrenceUid],
    as_built: bool,
    second: bool,
) -> Result<ComponentUid, String> {
    path_component(assembly, component, path).map_err(|e| {
        if path.iter().any(|o| assembly.occurrence(*o).is_none()) {
            return format!("{}: {e}", if second { "b" } else { "a" });
        }
        match (as_built, second) {
            (false, false) => {
                "Origin A cannot be found: an occurrence on its path is placed \
                               in another component than the path leads through"
            }
            (false, true) => {
                "Origin B cannot be found: an occurrence on its path is placed \
                              in another component than the path leads through"
            }
            (true, false) => {
                "Component A cannot be found: an occurrence on its path is \
                              placed in another component than the path leads through"
            }
            (true, true) => {
                "Component B cannot be found: an occurrence on its path is \
                             placed in another component than the path leads through"
            }
        }
        .to_owned()
    })
}

/// Finds an occurrence path from `component` by uids (`O1/O4`) or names
/// (`Arm:1/Pin:2`); the empty text is the component itself.
#[doc(hidden)]
pub fn find_path_from(
    assembly: &Assembly,
    component: ComponentUid,
    text: &str,
) -> Option<Vec<OccurrenceUid>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(Vec::new());
    }
    let mut parent = component;
    let mut path = Vec::new();
    for part in text.split('/') {
        let o = assembly.children(parent).find(|o| {
            o.uid.to_string() == part.trim() || assembly.occurrence_name(o.uid) == part.trim()
        })?;
        path.push(o.uid);
        parent = o.component;
    }
    Some(path)
}

// Checks.

/// The joint features' check of components (instead of the general one in
/// `document.rs`, which keeps a feature to its own component's sketches and
/// construction geometry): each origin's sketches and construction
/// geometry must be in the component its occurrence path ends in. Paths
/// that do not lead from the feature's component (occurrences deleted, or
/// a copy whose occurrences are made after its features) are left to
/// recompute, which reports them; None for other features.
pub(crate) fn check_components(
    assembly: &Assembly,
    features: &[Arc<FeatureEntry>],
    entry: &FeatureEntry,
) -> Option<Result<(), String>> {
    let check_origin = |label: &str, origin: &JointOrigin| -> Result<(), String> {
        let Ok(component) = path_component(assembly, entry.component, &origin.occurrence.0) else {
            return Ok(());
        };
        let mut references = crate::features::References::default();
        // With its direction's (mitcad#3185): the same component's.
        origin.add_references(&mut references);
        for uid in references.features {
            let Some(other) = features.iter().find(|f| f.uid == uid) else {
                continue;
            };
            if placed_geometry(&other.def) && other.component != component {
                return Err(format!(
                    "{label}: {} is in {}, not in {}",
                    other.name,
                    assembly.name(other.component),
                    assembly.name(component)
                ));
            }
        }
        Ok(())
    };
    Some(match &entry.def {
        // With its offsets' references (mitcad#5789).
        FeatureDef::Joint(joint) => check_origin("a", &joint.a)
            .and_then(|()| check_origin("b", &joint.b))
            .and_then(|()| {
                joint
                    .offset_from
                    .rows()
                    .into_iter()
                    .filter_map(|(field, _, r)| Some((OffsetFrom::label(field), r?)))
                    .try_for_each(|(label, r)| {
                        check_origin(label, &r.a).and_then(|()| check_origin(label, &r.b))
                    })
            })
            // With what its place on a face names (mitcad#6892).
            .and_then(|()| {
                joint
                    .place
                    .iter()
                    .flat_map(|place| place.rows())
                    .try_for_each(|(field, origin)| check_origin(field, origin))
            }),
        FeatureDef::PocketInsert(pocket) => (|| {
            if pocket.context.component != entry.component {
                return Err("the insertion context must be the feature's assembly".to_owned());
            }
            let (part, target) = pocket.joint_paths()?;
            for (label, path, geometry) in [
                ("part axis", part, &pocket.part_axis),
                ("target axis", target, &pocket.target_axis),
            ] {
                check_origin(
                    label,
                    &JointOrigin {
                        occurrence: crate::features::OccurrencePath(path.to_vec()),
                        geometry: geometry.clone(),
                        direction: None,
                        frame_override: None,
                    },
                )?;
            }
            Ok(())
        })(),
        // With the slide's line (mitcad#3856).
        FeatureDef::AsBuiltJoint(joint) => joint
            .origin
            .iter()
            .map(|o| ("origin", o))
            .chain(joint.slide_direction.iter().map(|o| ("slide_direction", o)))
            .try_for_each(|(label, origin)| check_origin(label, origin)),
        FeatureDef::RigidGroup(_) => Ok(()),
        FeatureDef::BoundLength(b) => {
            let [from, to] = b.origins();
            check_origin("from", &from).and_then(|()| check_origin("to", &to))
        }
        // An edge frame's edge and face, or its sketch line with the lines
        // its ends meet (mitcad#7778): all of the component its one path
        // leads to, a 3D sketch's lines too.
        FeatureDef::EdgeFrame(frame) => {
            let Ok(component) = path_component(assembly, entry.component, &frame.occurrence.0)
            else {
                return Some(Ok(()));
            };
            let away = frame
                .line_references()
                .features
                .into_iter()
                .filter_map(|uid| features.iter().find(|f| f.uid == uid))
                .find(|other| {
                    (placed_geometry(&other.def)
                        || matches!(other.def, FeatureDef::SpatialSketch(_)))
                        && other.component != component
                });
            match away {
                Some(other) => Err(crate::notice::said(
                    crate::features::edge_frame::LINE_ELSEWHERE,
                    format!(
                        "{} is in {}, not in {}",
                        other.name,
                        assembly.name(other.component),
                        assembly.name(component)
                    ),
                )),
                // The faces its ends are cut to, each on its own path
                // (mitcad#8196).
                None => frame
                    .trims()
                    .try_for_each(|(_, trim)| check_origin("trim", &trim.origin())),
            }
        }
        // A Measured Parameter's picks (mitcad#4708).
        FeatureDef::MeasuredParameter(m) => m.all_picks().try_for_each(|p| {
            check_origin(
                "picks",
                &JointOrigin {
                    occurrence: p.occurrence.clone(),
                    geometry: p.geometry.clone(),
                    direction: None,
                    frame_override: None,
                },
            )
        }),
        FeatureDef::ConstraintSet(set) => set.rows.iter().enumerate().try_for_each(|(i, row)| {
            row.origins().try_for_each(|(key, origin)| {
                check_origin(&format!("{}: {key}", row_label(i, row.kind)), origin)
            })
        }),
        // Motion links (mitcad#466): joints of their own component, and
        // origins as joints' are.
        // A joint of a flexible occurrence's component (mitcad#1793): that
        // occurrence's, placed in the link's component.
        FeatureDef::MotionLink(link) => [("a", &link.a), ("b", &link.b)]
            .into_iter()
            .try_for_each(|(key, side)| {
                let (at, holder) = match side.occurrence {
                    None => (entry.component, assembly.name(entry.component)),
                    Some(o) => match assembly.occurrence(o) {
                        Some(o) if o.parent == entry.component => {
                            (o.component, assembly.occurrence_name(o.uid))
                        }
                        Some(o) => {
                            return Err(format!(
                                "{key}: {} is not placed in {}",
                                assembly.occurrence_name(o.uid),
                                assembly.name(entry.component)
                            ));
                        }
                        // Left to recompute, which reports it.
                        None => return Ok(()),
                    },
                };
                match features.iter().find(|f| f.uid == side.joint) {
                    Some(joint) if joint.component != at => Err(format!(
                        "{key}: {} is in {}, not in {holder}",
                        joint.name,
                        assembly.name(joint.component),
                    )),
                    _ => Ok(()),
                }
            })
            .and_then(|()| {
                link.coupling
                    .origins()
                    .into_iter()
                    .try_for_each(|origin| check_origin("coupling", origin))
            }),
        _ => return None,
    })
}

/// Sketches and construction geometry: they are in their component's
/// coordinates.
pub(crate) fn placed_geometry(def: &FeatureDef) -> bool {
    matches!(
        def,
        FeatureDef::Sketch(_)
            | FeatureDef::ConstructionPlane(_)
            | FeatureDef::ConstructionAxis(_)
            | FeatureDef::ConstructionPoint(_)
            | FeatureDef::JointOrigin(_)
            | FeatureDef::CoordinateSystem(_)
    )
}

/// The occurrences a joint feature names (in paths, as members).
pub(crate) fn occurrences_used(def: &FeatureDef) -> Vec<OccurrenceUid> {
    match def {
        FeatureDef::PatternAtPoints(p) => p
            .paths()
            .into_iter()
            .flat_map(|p| p.0.iter().copied())
            .collect(),
        // Patterns and mirrors of components (mitcad#3111).
        FeatureDef::RectangularPattern(_)
        | FeatureDef::CircularPattern(_)
        | FeatureDef::PathPattern(_)
        | FeatureDef::Mirror(_) => crate::features::component_pattern::paths(def)
            .into_iter()
            .flat_map(|p| p.0.iter().copied())
            .collect(),
        // Not the scope's exclusions: they use nothing (mitcad#1236). An
        // Extrude's, a Revolve's or a Hole's (mitcad#2131), a Combine's
        // (mitcad#3176).
        FeatureDef::Extrude(_)
        | FeatureDef::Revolve(_)
        | FeatureDef::Hole(_)
        | FeatureDef::Combine(_) => def.active_cut_scope().map_or_else(Vec::new, |scope| {
            scope
                .reference_paths()
                .into_iter()
                .flat_map(|path| path.0.iter().copied())
                .collect()
        }),
        FeatureDef::Joint(j) => [&j.a.occurrence.0[..], &j.b.occurrence.0[..]].concat(),
        FeatureDef::PocketInsert(pocket) => pocket
            .joint_paths()
            .map_or_else(|_| Vec::new(), |(part, target)| [part, target].concat()),
        FeatureDef::AsBuiltJoint(j) => {
            let mut used = [&j.a.0[..], &j.b.0[..]].concat();
            // The motion origin's and the slide line's (mitcad#3856).
            for origin in j.origins() {
                used.extend(&origin.occurrence.0);
            }
            used
        }
        // Its members' paths (mitcad#4009).
        FeatureDef::RigidGroup(g) => g
            .occurrences
            .iter()
            .flat_map(|p| p.0.iter().copied())
            .collect(),
        FeatureDef::ConstraintSet(set) => set
            .rows
            .iter()
            .flat_map(|row| row.origins().map(|(_, o)| o.occurrence.0.clone()))
            .flatten()
            .collect(),
        // BUILD's bound lengths (mitcad#375).
        FeatureDef::BoundLength(b) => [&b.from.occurrence.0[..], &b.to.occurrence.0[..]].concat(),
        // A Measured Parameter's picks (mitcad#4708).
        FeatureDef::MeasuredParameter(m) => m
            .all_picks()
            .flat_map(|p| p.occurrence.0.iter().copied())
            .collect(),
        // An edge frame's edge and face (mitcad#1814).
        FeatureDef::EdgeFrame(e) => e.occurrence.0.clone(),
        // The placement a Remove Component step ends (mitcad#8216).
        FeatureDef::RemoveComponent(r) => r.occurrence.0.clone(),
        // Motion links' picked geometry (mitcad#466) and the flexible
        // occurrences whose joints they couple (mitcad#1793).
        FeatureDef::MotionLink(link) => link
            .coupling
            .origins()
            .into_iter()
            .flat_map(|o| o.occurrence.0.iter().copied())
            .chain(link.a.occurrence)
            .chain(link.b.occurrence)
            .collect(),
        _ => Vec::new(),
    }
}

/// Explicit occurrence references, including geometry links and timeline moves.
#[doc(hidden)]
pub fn referenced_occurrences(def: &FeatureDef) -> Vec<OccurrenceUid> {
    let mut out = referenced_occurrences_but_links(def);
    // Its links to geometry of other components (mitcad#6459).
    for link in def.links().into_iter().filter(FeatureLink::is_read) {
        out.extend(&link.link.source.0);
        out.extend(&link.link.target.0);
    }
    out
}

/// [`referenced_occurrences`] without the links to geometry of other
/// components, which every operation that moves occurrences carries for
/// every feature alike ([`FeatureDef::links_mut`], mitcad#6459).
pub(crate) fn referenced_occurrences_but_links(def: &FeatureDef) -> Vec<OccurrenceUid> {
    let mut out = occurrences_used(def);
    // A move's points and axes picked in occurrences (mitcad#699).
    if let Some(spec) = def.move_spec() {
        for path in spec.occurrence_paths() {
            out.extend(&path.0);
        }
    }
    match def {
        // What a joint is aimed at: it stays when that goes, so it is not
        // among those the joint uses.
        FeatureDef::Joint(joint) => {
            if let Some(aim) = &joint.aim {
                out.extend(&aim.to.occurrence.0);
            }
        }
        // Likewise the faces an edge frame's ends are cut to (mitcad#8196).
        FeatureDef::EdgeFrame(frames) => {
            for (_, trim) in frames.trims() {
                out.extend(&trim.occurrence.0);
            }
        }
        FeatureDef::PocketInsert(pocket) => {
            for path in pocket.paths() {
                out.extend(&path.0);
            }
        }
        FeatureDef::MoveOccurrence(m) => out.extend(&m.occurrences),
        FeatureDef::CapturePosition(c) => out.extend(c.positions.iter().map(|p| p.occurrence)),
        // An Envelope's source (mitcad#1276), relative to its component.
        FeatureDef::Envelope(e) => out.extend(&e.occurrence.0),
        // A wood joint's or a mortise and tenon's parts placed in other
        // components (mitcad#2825), relative to its component.
        FeatureDef::WoodJoint(w) => {
            out.extend(w.body_occurrence.0.iter().chain(&w.other_occurrence.0));
        }
        FeatureDef::MortiseTenon(m) => {
            out.extend(m.body_occurrence.0.iter().chain(&m.mortise_occurrence.0));
        }
        _ => {}
    }
    out
}

pub(crate) fn check_generated_references(
    assembly: &Assembly,
    ctx: &crate::features::CheckContext<'_>,
    def: &FeatureDef,
) -> Result<(), String> {
    for uid in referenced_occurrences(def) {
        if let Some(instance) = assembly.occurrence(uid).and_then(|o| o.pattern.as_ref()) {
            ctx.feature(instance.feature)?;
        }
    }
    Ok(())
}

/// Renames the occurrences a joint or pattern feature names.
pub(crate) fn remap_occurrences(
    def: &mut FeatureDef,
    map: &dyn Fn(OccurrenceUid) -> OccurrenceUid,
) -> bool {
    let path = |p: &mut Vec<OccurrenceUid>| {
        for o in p.iter_mut() {
            *o = map(*o);
        }
    };
    // Patterns and mirrors of components (mitcad#3111).
    if crate::features::component_pattern::repeats_components(def) {
        for occurrence in crate::features::component_pattern::paths_mut(def) {
            path(&mut occurrence.0);
        }
        // And the occurrences of mirrored assemblies with their sources
        // (mitcad#5590).
        if let FeatureDef::Mirror(mirror) = def {
            for inner in mirror.mirrored.iter_mut().flat_map(|m| m.inner.iter_mut()) {
                inner.source = map(inner.source);
                inner.image = map(inner.image);
            }
        }
        return true;
    }
    match def {
        // Its targets, anchor, context and sources, and the keys of the
        // copies it released (mitcad#3657).
        FeatureDef::PatternAtPoints(p) => {
            for occurrence in p.paths_mut() {
                path(&mut occurrence.0);
            }
        }
        // With its offsets' references (mitcad#5789).
        FeatureDef::Joint(j) => {
            for origin in j.origins_mut() {
                path(&mut origin.occurrence.0);
            }
        }
        FeatureDef::PocketInsert(pocket) => {
            for occurrence in pocket.paths_mut() {
                path(&mut occurrence.0);
            }
        }
        FeatureDef::AsBuiltJoint(j) => {
            path(&mut j.a.0);
            path(&mut j.b.0);
            // With the slide's line (mitcad#3856).
            for origin in j.origins_mut() {
                path(&mut origin.occurrence.0);
            }
        }
        FeatureDef::RigidGroup(g) => {
            for member in &mut g.occurrences {
                path(&mut member.0);
            }
        }
        FeatureDef::BoundLength(b) => {
            path(&mut b.from.occurrence.0);
            path(&mut b.to.occurrence.0);
        }
        // A Measured Parameter's picks (mitcad#4708).
        FeatureDef::MeasuredParameter(m) => {
            for p in m.all_picks_mut() {
                path(&mut p.occurrence.0);
            }
        }
        FeatureDef::EdgeFrame(e) => {
            path(&mut e.occurrence.0);
            for (_, trim) in e.trims_mut() {
                path(&mut trim.occurrence.0);
            }
        }
        FeatureDef::ConstraintSet(set) => {
            for row in &mut set.rows {
                for origin in [&mut row.a, &mut row.b]
                    .into_iter()
                    .chain(row.a2.as_mut())
                    .chain(row.b2.as_mut())
                {
                    path(&mut origin.occurrence.0);
                }
            }
        }
        FeatureDef::MotionLink(link) => {
            for origin in link.coupling.origins_mut() {
                path(&mut origin.occurrence.0);
            }
            for side in [&mut link.a, &mut link.b] {
                if let Some(o) = &mut side.occurrence {
                    *o = map(*o);
                }
            }
        }
        // An Envelope's source (mitcad#1276).
        FeatureDef::Envelope(e) => path(&mut e.occurrence.0),
        // The placement a Remove Component step ends (mitcad#8216).
        FeatureDef::RemoveComponent(r) => path(&mut r.occurrence.0),
        // A wood joint's or a mortise and tenon's parts (mitcad#2825).
        FeatureDef::WoodJoint(w) => {
            for p in w.paths_mut() {
                path(&mut p.0);
            }
        }
        FeatureDef::MortiseTenon(m) => {
            for p in m.paths_mut() {
                path(&mut p.0);
            }
        }
        _ => return false,
    }
    true
}

/// Whether a joint, a pattern or another feature names occurrences of its
/// own beside its geometry ([`remap_occurrences`]).
pub(crate) fn names_occurrences(def: &FeatureDef) -> bool {
    remap_occurrences(&mut def.clone(), &|o| o)
}

/// Occurrences that place a copy of their component from now on (Make
/// Unique, [`crate::Document::make_unique`]: the one made unique, and the
/// copies a pattern or mirror outside made of it or of a part in it),
/// followed by the occurrence paths of a joint or pattern feature outside
/// the copy (mitcad#2705, mitcad#6485): the levels of a path after one of
/// `through` name the copy's occurrences (`occurrences`: each of the
/// original with its copy) and the geometry at the end of such a path the
/// copy's features (`features`, `names`). Paths through the other
/// occurrences of the original component keep its occurrences and
/// geometry. Before, a joint of an outer component that reached into the
/// occurrence kept the original's inner occurrences, so its path went
/// through two components and the joint failed. Returns whether anything
/// changed.
pub(crate) fn follow_copy(
    def: &mut FeatureDef,
    through: &BTreeSet<OccurrenceUid>,
    occurrences: &std::collections::HashMap<OccurrenceUid, OccurrenceUid>,
    features: &std::collections::HashMap<FeatureUid, FeatureUid>,
    names: &crate::document::CopyNames,
) -> bool {
    follow(def, through, occurrences, features, names).0
}

/// Whether an occurrence path of a joint or pattern feature leads through
/// one of the occurrences `through` ([`follow_copy`] changes such a
/// feature).
pub(crate) fn leads_through(def: &FeatureDef, through: &BTreeSet<OccurrenceUid>) -> bool {
    // Only these name occurrence paths (cloned only then: an import calls
    // this for every feature of a large design per copy it makes).
    if !matches!(
        def,
        FeatureDef::PatternAtPoints(_)
            | FeatureDef::Joint(_)
            | FeatureDef::AsBuiltJoint(_)
            | FeatureDef::BoundLength(_)
            | FeatureDef::EdgeFrame(_)
            | FeatureDef::ConstraintSet(_)
            | FeatureDef::MotionLink(_)
            | FeatureDef::Envelope(_)
            | FeatureDef::RigidGroup(_)
            | FeatureDef::MeasuredParameter(_)
            | FeatureDef::WoodJoint(_)
            | FeatureDef::MortiseTenon(_)
            | FeatureDef::PocketInsert(_)
            | FeatureDef::RemoveComponent(_)
    ) && !crate::features::component_pattern::repeats_components(def)
    {
        return false;
    }
    let mut def = def.clone();
    let occurrences = std::collections::HashMap::new();
    let features = std::collections::HashMap::new();
    let names = crate::document::CopyNames::new(&BTreeMap::new());
    follow(&mut def, through, &occurrences, &features, &names).1
}

/// [`follow_copy`]: whether anything changed, and whether a path led
/// through one of the occurrences.
fn follow(
    def: &mut FeatureDef,
    through: &BTreeSet<OccurrenceUid>,
    occurrences: &std::collections::HashMap<OccurrenceUid, OccurrenceUid>,
    features: &std::collections::HashMap<FeatureUid, FeatureUid>,
    names: &crate::document::CopyNames,
) -> (bool, bool) {
    use crate::features::component_pattern::FollowPattern;

    struct Follow<'a> {
        through: &'a BTreeSet<OccurrenceUid>,
        occurrences: &'a std::collections::HashMap<OccurrenceUid, OccurrenceUid>,
        features: &'a std::collections::HashMap<FeatureUid, FeatureUid>,
        names: &'a crate::document::CopyNames,
        changed: bool,
        found: bool,
    }
    impl Follow<'_> {
        /// The levels after the occurrence of `through` follow the copy;
        /// whether the path leads through one (its end is in the copy then).
        fn path(&mut self, path: &mut [OccurrenceUid]) -> bool {
            let Some(k) = path.iter().position(|o| self.through.contains(o)) else {
                return false;
            };
            self.found = true;
            for o in &mut path[k + 1..] {
                if let Some(copy) = self.occurrences.get(o) {
                    *o = *copy;
                    self.changed = true;
                }
            }
            true
        }

        /// Geometry with the copied features' uids in its names.
        fn geometry<T>(&mut self, g: &mut T)
        where
            T: PartialEq + serde::Serialize + serde::de::DeserializeOwned,
        {
            // (Without copies, only the paths are looked at.)
            if !self.features.is_empty()
                && let Ok(mapped) = self.names.json(g)
                && mapped != *g
            {
                *g = mapped;
                self.changed = true;
            }
        }

        fn body(&mut self, body: &mut BodyUid) {
            if let Some(copy) = self.features.get(&body.feature) {
                *body = BodyUid::new(*copy, body.index);
                self.changed = true;
            }
        }

        /// A pattern's direction, path or plane with the occurrence it was
        /// picked on.
        fn picked<T>(&mut self, at: &mut Option<OccurrencePath>, g: &mut T)
        where
            T: PartialEq + serde::Serialize + serde::de::DeserializeOwned,
        {
            if let Some(at) = at
                && self.path(&mut at.0)
            {
                self.geometry(g);
            }
        }

        /// The pattern a pattern of components follows.
        fn followed(&mut self, followed: &mut Option<FollowPattern>) {
            if let Some(followed) = followed
                && let Some(at) = &mut followed.occurrence
                && self.path(&mut at.0)
                && let Some(copy) = self.features.get(&followed.feature)
            {
                followed.feature = *copy;
                self.changed = true;
            }
        }

        /// The context of a pattern or mirror of components, what it
        /// repeats and the sources of the copies it released.
        fn repeated(
            &mut self,
            context: &mut Option<OccurrencePath>,
            objects: &mut crate::features::PatternObjects,
            released: &mut [crate::features::component_pattern::ReleasedCopy],
        ) {
            if let Some(context) = context {
                self.path(&mut context.0);
            }
            if let crate::features::PatternObjects::Components { occurrences } = objects {
                for occurrence in occurrences {
                    self.path(&mut occurrence.0);
                }
            }
            for copy in released {
                self.path(&mut copy.source.0);
            }
        }

        fn origin(&mut self, origin: &mut JointOrigin) {
            if self.path(&mut origin.occurrence.0) {
                // With its direction (mitcad#3185).
                for g in origin.geometries_mut() {
                    self.geometry(g);
                }
            }
        }
    }
    let mut f = Follow {
        through,
        occurrences,
        features,
        names,
        changed: false,
        found: false,
    };
    // A Rectangular, Circular or Path Pattern or a Mirror of components
    // (mitcad#6485).
    if crate::features::component_pattern::repeats_components(def) {
        match def {
            FeatureDef::RectangularPattern(d) => {
                // The axes, and the objects a pattern to an object measures
                // between (mitcad#6559).
                for (reference, occurrence) in d.placed_references_mut() {
                    if f.path(&mut occurrence.0) {
                        f.geometry(reference);
                    }
                }
                f.followed(&mut d.follow);
                f.repeated(&mut d.context, &mut d.objects, &mut d.released);
            }
            FeatureDef::CircularPattern(d) => {
                f.picked(&mut d.axis_occurrence, &mut d.axis);
                if let Some(second) = &mut d.axis2 {
                    f.picked(&mut second.occurrence, &mut second.axis);
                }
                f.followed(&mut d.follow);
                f.repeated(&mut d.context, &mut d.objects, &mut d.released);
            }
            FeatureDef::PathPattern(d) => {
                f.picked(&mut d.path_occurrence, &mut d.path);
                f.followed(&mut d.follow);
                f.repeated(&mut d.context, &mut d.objects, &mut d.released);
            }
            FeatureDef::Mirror(d) => {
                f.picked(&mut d.plane_occurrence, &mut d.plane);
                f.repeated(&mut d.context, &mut d.objects, &mut d.released);
                // The mirrored components it made (mitcad#5521), with the
                // occurrences in their sources.
                for mirrored in &mut d.mirrored {
                    if f.path(&mut mirrored.source.0) {
                        for inner in &mut mirrored.inner {
                            if let Some(copy) = f.occurrences.get(&inner.source) {
                                inner.source = *copy;
                                f.changed = true;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        return (f.changed, f.found);
    }
    match def {
        FeatureDef::PatternAtPoints(p) => {
            // With the targets of the copies it released (mitcad#6485).
            let released = p.released.iter_mut().filter_map(|r| r.target.as_mut());
            for point in p
                .targets
                .iter_mut()
                .chain(p.anchor.iter_mut())
                .chain(released)
            {
                f.picked(&mut point.occurrence, &mut point.point);
            }
            f.repeated(&mut p.context, &mut p.objects, &mut p.released);
        }
        // With its offsets' references (mitcad#5789).
        FeatureDef::Joint(j) => {
            for origin in j.origins_mut() {
                f.origin(origin);
            }
        }
        FeatureDef::AsBuiltJoint(j) => {
            f.path(&mut j.a.0);
            f.path(&mut j.b.0);
            // With the slide's line (mitcad#3856).
            for origin in j.origins_mut() {
                f.origin(origin);
            }
        }
        // The placement a Remove Component step ends (mitcad#8216).
        FeatureDef::RemoveComponent(r) => {
            f.path(&mut r.occurrence.0);
        }
        FeatureDef::BoundLength(b) => {
            if f.path(&mut b.from.occurrence.0) {
                f.geometry(&mut b.from.geometry);
            }
            if f.path(&mut b.to.occurrence.0) {
                f.geometry(&mut b.to.geometry);
            }
        }
        FeatureDef::EdgeFrame(e) => {
            if f.path(&mut e.occurrence.0) {
                f.geometry(&mut e.edge);
                if let Some(face) = &mut e.face {
                    f.geometry(face);
                }
                // The lines its ends meet (mitcad#7778).
                for meet in [&mut e.start_meets, &mut e.end_meets].into_iter().flatten() {
                    f.geometry(&mut meet.edge);
                }
            }
            for (_, trim) in e.trims_mut() {
                if f.path(&mut trim.occurrence.0) {
                    f.geometry(&mut trim.geometry);
                }
            }
        }
        FeatureDef::ConstraintSet(set) => {
            for row in &mut set.rows {
                for origin in [&mut row.a, &mut row.b]
                    .into_iter()
                    .chain(row.a2.as_mut())
                    .chain(row.b2.as_mut())
                {
                    f.origin(origin);
                }
            }
        }
        FeatureDef::MotionLink(link) => {
            for origin in link.coupling.origins_mut() {
                f.origin(origin);
            }
        }
        // A Measured Parameter's picks (mitcad#4708).
        FeatureDef::MeasuredParameter(m) => {
            for p in m.all_picks_mut() {
                if f.path(&mut p.occurrence.0) {
                    f.geometry(&mut p.geometry);
                }
            }
        }
        // An Envelope's source (mitcad#1276), with its bodies there.
        FeatureDef::Envelope(e) => {
            if f.path(&mut e.occurrence.0) {
                for body in &mut e.bodies {
                    f.body(body);
                }
                // And its picked geometry (mitcad#7911).
                for picked in &mut e.geometry {
                    f.geometry(picked);
                }
            }
        }
        // A wood joint's or a mortise and tenon's parts, each where it is
        // placed (mitcad#6502).
        FeatureDef::WoodJoint(w) => {
            if f.path(&mut w.body_occurrence.0) {
                f.body(&mut w.body);
                f.geometry(&mut w.face);
            }
            if f.path(&mut w.other_occurrence.0) {
                f.body(&mut w.other);
            }
        }
        FeatureDef::MortiseTenon(m) => {
            if f.path(&mut m.body_occurrence.0) {
                f.body(&mut m.body);
                f.geometry(&mut m.face);
            }
            if f.path(&mut m.mortise_occurrence.0) {
                f.body(&mut m.mortise_body);
            }
        }
        // A Pocket Insert's target and seated part (mitcad#6502). The
        // target's component is the caller's to follow
        // (`document/copy/unique.rs`).
        FeatureDef::PocketInsert(p) => {
            f.path(&mut p.context.occurrence.0);
            if f.path(&mut p.target.occurrence.0) {
                f.body(&mut p.target.body);
                f.geometry(&mut p.target_axis);
                if let Some(face) = &mut p.target_face {
                    f.geometry(face);
                }
                f.geometry(&mut p.exit_face);
            }
            if f.path(&mut p.part_occurrence.0) {
                f.geometry(&mut p.part_face);
                f.geometry(&mut p.part_axis);
            }
        }
        // A rigid group's members through Flexible placements
        // (mitcad#4009): those that reach into the occurrence. A member
        // that is the occurrence itself does not.
        FeatureDef::RigidGroup(g) => {
            for member in &mut g.occurrences {
                let into = member
                    .0
                    .split_last()
                    .is_some_and(|(_, chain)| chain.iter().any(|o| f.through.contains(o)));
                if into {
                    f.path(&mut member.0);
                }
            }
        }
        _ => {}
    }
    (f.changed, f.found)
}

// Recompute.

/// What a joint feature did in the last recompute.
#[derive(Debug, Clone, PartialEq)]
pub enum JointState {
    /// The joint solver moved these occurrences so that the joints hold.
    Placed(Vec<OccurrenceUid>),
    /// The joint held where the occurrences were.
    Satisfied,
}

impl JointState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Placed(_) => "placed",
            Self::Satisfied => "satisfied",
        }
    }
}

/// A joint or as-built joint after recompute.
#[derive(Debug, Clone, PartialEq)]
pub struct JointResult {
    /// The joint feature's component, whose coordinates the frames are in.
    pub component: ComponentUid,
    pub kind: JointKind,
    pub slide: SlideAxis,
    /// The occurrence paths of the two sides.
    pub a: Vec<OccurrenceUid>,
    pub b: Vec<OccurrenceUid>,
    /// The joint's frames at the marker (an as-built joint's motion frame
    /// as it moves with each side).
    pub frame_a: Transform,
    pub frame_b: Transform,
    pub state: JointState,
    /// The free motions' values at the marker, None when the joint does not
    /// hold there (a later feature moved a side).
    pub values: Option<BTreeMap<Motion, f64>>,
    /// The motions with limits whose values are outside them.
    pub beyond_limits: Vec<Motion>,
    /// The placement changes the joint made: where its solve put the
    /// occurrences.
    pub placements: Vec<PlacementChange>,
    /// A Joint's plain offsets along its x, y and z axes (mitcad#5789):
    /// its values, or what the references of its offsets give; None for
    /// an as-built joint.
    pub offsets: Option<[f64; 3]>,
    /// Where its two threaded ends stand (mitcad#6756); None unless one
    /// origin is on an outside thread and the other on an inside one.
    pub seat: Option<ThreadSeat>,
}

/// One free motion of a joint in effect: its limits and the value it is
/// driven to (its position, else its rest value), at the joint's point of
/// the timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
#[doc(hidden)]
pub struct MotionSpec {
    pub motion: Motion,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub target: Option<f64>,
    /// Where the free motion is when the joint places its moving side
    /// (the joint's `start`, mitcad#1745); None: nearest to where it is.
    pub start: Option<f64>,
    /// The rest value the motion goes back to when a drag lets go
    /// (mitcad#2812, the limit's `return_on_release`); None: a drag keeps
    /// it where the drag leaves it.
    pub release: Option<f64>,
}

/// A joint in effect, as the joint solver takes it: each side's frame is
/// `placement(path) · local`, with `local` in the coordinates of the
/// component the path ends in (resolved at the joint's point of the
/// timeline), and the joint holds when
/// `frame_a = frame_b · motion(values) · alignment`.
#[derive(Debug, Clone, PartialEq)]
#[doc(hidden)]
pub struct ActiveJoint {
    pub uid: FeatureUid,
    pub component: ComponentUid,
    pub kind: JointKind,
    pub slide: SlideAxis,
    pub a: Vec<OccurrenceUid>,
    pub b: Vec<OccurrenceUid>,
    pub local_a: Transform,
    pub local_b: Transform,
    pub alignment: Transform,
    pub motions: Vec<MotionSpec>,
    /// A row of a constraint set (mitcad#148): its index and equations
    /// (`motions` is then its value, `kind` and `alignment` unused).
    pub row: Option<usize>,
    pub parts: Option<Vec<ConstraintPart>>,
    /// A joint or row of a flexible occurrence's component brought into
    /// its parent's solve (mitcad#1793): that occurrence, the first of
    /// both paths, which are then from the parent (`component`); brought
    /// on through flexible occurrences nested in each other (mitcad#1805),
    /// the chain of them, outermost first, the start of both paths. Empty
    /// for the component's own joints.
    pub under: Vec<OccurrenceUid>,
    /// A constraint row's directions held along each other (a's, b's, in
    /// the components of `a` and `b`), also when earlier rows hold some of
    /// its turns and its equations no longer say so (mitcad#3530).
    pub parallel: Option<[Vec3; 2]>,
    /// A constraint row's: the largest size (mm) of the converged solves
    /// that placed it, where their rows were before them
    /// ([`JointsState::solved_size`]); 0 when none did. The solver takes
    /// rows that agree within 1e-6 of its size as holding (mitcad#3988), so
    /// the row holds within that too ([`constraints::check_within`],
    /// mitcad#4511: a frame assembly's rows inside a flexible frame copy
    /// that disagree by up to 2.5e-4 mm in the file, solved together with a
    /// relationship sliding a rod inside it, were left 5e-4 to 6e-4 mm off,
    /// as the solve has them, and then read as not holding, so later solves
    /// moved the frame far off to hold them).
    pub agreed: f64,
}

impl ActiveJoint {
    /// The two frames with these placements.
    pub(crate) fn frames(
        &self,
        placements: &BTreeMap<OccurrenceUid, Transform>,
        flexed: &Flexed,
    ) -> (Transform, Transform) {
        (
            path_placement(placements, flexed, &self.a).after(&self.local_a),
            path_placement(placements, flexed, &self.b).after(&self.local_b),
        )
    }

    /// A constraint row's: whether it holds with these placements, and its
    /// value there.
    pub(crate) fn holds(
        &self,
        placements: &BTreeMap<OccurrenceUid, Transform>,
        flexed: &Flexed,
    ) -> (bool, Option<f64>) {
        let (fa, fb) = self.frames(placements, flexed);
        let parts = self.parts.as_deref().unwrap_or_default();
        let (holds, value) =
            constraints::check_within(&fa, &fb, parts, self.motions.first(), self.agreed);
        // The directions too where earlier rows hold some of its turns
        // and its equations no longer hold them along each other.
        let shared = !parts
            .iter()
            .any(|p| matches!(p, ConstraintPart::Parallel(_)));
        let along = !shared
            || self.parallel.is_none_or(|[da, db]| {
                let pa = path_placement(placements, flexed, &self.a);
                let pb = path_placement(placements, flexed, &self.b);
                let across = cross(pa.apply_vector(da), pb.apply_vector(db));
                mitcad_vec3::norm(across) <= constraints::ANGULAR
            });
        (holds && along, value)
    }

    /// The free motions' values with these placements (turns unwrapped
    /// near their targets or limits), None when the joint does not hold.
    pub(crate) fn values(
        &self,
        placements: &BTreeMap<OccurrenceUid, Transform>,
        flexed: &Flexed,
    ) -> Option<BTreeMap<Motion, f64>> {
        let (fa, fb) = self.frames(placements, flexed);
        let relative = inverse(&fb).after(&fa).after(&inverse(&self.alignment));
        let mut values = motion_values(self.kind, self.slide, &relative)?;
        for spec in &self.motions {
            let Some(v) = values.get_mut(&spec.motion) else {
                continue;
            };
            if !spec.motion.is_rotation() {
                continue;
            }
            let reference = match (spec.target, spec.min, spec.max) {
                (Some(t), _, _) => t,
                (None, Some(lo), Some(hi)) => 0.5 * (lo + hi),
                (None, Some(lo), None) => lo,
                (None, None, Some(hi)) => hi,
                (None, None, None) => continue,
            };
            let tau = std::f64::consts::TAU;
            *v += ((reference - *v) / tau).round() * tau;
        }
        Some(values)
    }
}

/// The joints' part of a recompute's results.
#[derive(Debug, Clone, Default, PartialEq)]
#[doc(hidden)]
pub struct JointsState {
    pub joints: BTreeMap<FeatureUid, JointResult>,
    /// Rigid groups in effect, in timeline order: the feature, its
    /// component and the occurrences. A group across levels (mitcad#4012)
    /// has its members placed in the component here, its parts of each
    /// Flexible placement in `flex_groups`, and the rows that hold the
    /// levels to each other in `active`.
    pub groups: Vec<(FeatureUid, ComponentUid, Vec<OccurrenceUid>)>,
    /// Rigid groups in effect whose members are the parts of Flexible
    /// placements (mitcad#4009), in timeline order ([`FlexGroup`]).
    pub flex_groups: Vec<FlexGroup>,
    /// Joints and constraint rows in effect, in timeline order; with the
    /// rigid relations that hold a rigid group's levels to each other
    /// (mitcad#4012, under the group's uid, rigid and without motions).
    pub active: Vec<ActiveJoint>,
    /// Constraint sets (mitcad#148).
    pub constraints: BTreeMap<FeatureUid, ConstraintSetResult>,
    /// Motion links in effect, in timeline order, and what each did
    /// (mitcad#466).
    pub links: Vec<crate::motion_links::ActiveLink>,
    pub link_results: BTreeMap<FeatureUid, crate::motion_links::LinkResult>,
    /// Where the occurrences inside flexible occurrences are, each for
    /// its flexible occurrence alone (mitcad#1793).
    pub flexed: Flexed,
    /// At the marker, per flexible occurrence its component's joints'
    /// values there, where they hold (and those of flexible occurrences
    /// nested in it, mitcad#1805).
    pub flex_values: FlexValues,
    /// Per occurrence the Move features before the marker moved, their
    /// motions one after another (mitcad#2025): a free part of a flexible
    /// occurrence is moved by them from where that occurrence keeps it
    /// (`move_free_parts`), so its kept placement is where it is before
    /// them.
    pub free_moves: BTreeMap<OccurrenceUid, Transform>,
    /// Per constraint row (its set and index) that held where its set is
    /// in the timeline, the first later feature after which it no longer
    /// held, as the walk met them (mitcad#3727,
    /// `recompute/moved_off.rs`); those that hold again at the marker are
    /// left out of the warnings.
    pub moved_off: BTreeMap<(FeatureUid, usize), MovedOff>,
    /// Rigid groups in effect whose members lie at more than one level
    /// (mitcad#4012), in timeline order ([`LevelGroup`]): a Move of one
    /// member carries the members of the other levels along (mitcad#4036,
    /// `with_groups`, `carry_levels`).
    pub level_groups: Vec<LevelGroup>,
    /// The size (mm) of the last converged solve's joints and rows where
    /// they were before it (the diagonal of their frames' box, at least 1),
    /// 0 when the last solve moved nothing (mitcad#4511): the rows it placed
    /// hold within 1e-6 of it ([`ActiveJoint::agreed`]).
    pub solved_size: f64,
    /// `active`, the rigid groups and `links` by what a solve looks them up
    /// with (mitcad#7018); it follows them by itself.
    pub(crate) index: JointIndex,
}

/// A rigid group across levels (mitcad#4012): the feature, its component
/// and its members' whole paths from that component, in the group's
/// order.
pub type LevelGroup = (FeatureUid, ComponentUid, Vec<OccurrencePath>);

/// A rigid group of the parts of Flexible placements (mitcad#4009): the
/// feature, its component, the chain of Flexible placements from that
/// component (outermost first, the first placed in it) and the members,
/// occurrences placed in the component of the chain's last placement. It
/// joins them wherever a solve sees them through that chain
/// ([`group_within`]): for each placement of its component alone, as its
/// joints on such parts move them.
pub type FlexGroup = (
    FeatureUid,
    ComponentUid,
    Vec<OccurrenceUid>,
    Vec<OccurrenceUid>,
);

/// A later feature that moved a side of a constraint row off it
/// (mitcad#3727): the feature and the paths (from the set's component,
/// each up to the occurrence it placed) of the sides it moved.
#[derive(Debug, Clone, PartialEq)]
#[doc(hidden)]
pub struct MovedOff {
    pub by: FeatureUid,
    pub paths: Vec<Vec<OccurrenceUid>>,
}

/// Where an occurrence inside flexible occurrences is placed
/// (mitcad#1793): the chain of flexible occurrences it is seen through,
/// outermost first, each placed in the component of the one before (one
/// for a flexible occurrence of the solve's component; more when they
/// nest, mitcad#1805), and the occurrence, placed in the last one's
/// component.
pub type FlexKey = (Vec<OccurrenceUid>, OccurrenceUid);

/// The placements of occurrences inside flexible occurrences
/// (mitcad#1793): per [`FlexKey`], that occurrence's placement in the
/// innermost flexible occurrence's component's coordinates for that chain
/// alone, instead of its own placement, which the component's other
/// occurrences show.
pub type Flexed = BTreeMap<FlexKey, Transform>;

/// A placement of a part inside a flexible occurrence that a solve moved:
/// its key and where it is now.
pub type FlexedChange = (FlexKey, Transform);

/// Per flexible occurrence, per joint that moves inside it (its
/// component's, and those of flexible occurrences nested in it), its
/// motions' values.
pub type FlexValues = BTreeMap<OccurrenceUid, BTreeMap<FeatureUid, BTreeMap<Motion, f64>>>;

/// Where `flexed` has `o` after `prefix` in a path (mitcad#1793): for the
/// longest end of `prefix` that has a placement of it; None when none
/// does (its own placement then). An end of a path through a rigid
/// occurrence is that occurrence's component's own solve.
pub fn flexed_step(
    flexed: &Flexed,
    prefix: &[OccurrenceUid],
    o: OccurrenceUid,
) -> Option<Transform> {
    if flexed.is_empty() {
        return None;
    }
    (0..prefix.len()).find_map(|i| flexed.get(&(prefix[i..].to_vec(), o)).copied())
}

/// Whether recompute applies the feature with [`apply`].
#[doc(hidden)]
pub fn applies(def: &FeatureDef) -> bool {
    matches!(
        def,
        FeatureDef::Joint(_)
            | FeatureDef::AsBuiltJoint(_)
            | FeatureDef::PocketInsert(_)
            | FeatureDef::RigidGroup(_)
            | FeatureDef::ConstraintSet(_)
            | FeatureDef::MotionLink(_)
    )
}

/// Resolves references in one component at a point of a recompute.
pub(crate) struct StepResolver<'a, K: Kernel> {
    pub kernel: &'a K,
    pub assembly: &'a Assembly,
    pub component: ComponentUid,
    pub bodies: Option<&'a BodyState<K::Shape>>,
    pub datums: &'a BTreeMap<FeatureUid, Versioned<Datum>>,
    pub sketches: &'a BTreeMap<FeatureUid, Versioned<Arc<SketchOutput>>>,
    pub features: &'a [Arc<FeatureEntry>],
    /// The results so far, for derived parts' mount frames (mitcad#375).
    pub history: &'a [crate::recompute::FeatureResult<K::Shape>],
    /// The sheets at this point, for the walls of cuts in them
    /// (mitcad#7447).
    pub sheets: &'a crate::sheet::SheetStates,
    /// Warnings of names found after a sketch change (mitcad#272).
    pub renamed: Vec<String>,
}

impl<K: Kernel> StepResolver<'_, K> {
    /// The base feature `feature` with its component's name when its bodies
    /// are a linked design's.
    fn linked_design(&self, feature: FeatureUid) -> Option<(&crate::features::BaseDef, String)> {
        let entry = self.features.iter().find(|f| f.uid == feature)?;
        let FeatureDef::Base(base) = &entry.def else {
            return None;
        };
        let linked = base.linked_tree
            || self
                .assembly
                .component(entry.component)
                .and_then(|c| c.link.as_ref())
                .is_some_and(|link| link.feature == feature);
        linked.then(|| (base, self.assembly.name(entry.component)))
    }

    /// What a reference to `body` says when it is of a linked design that,
    /// read again, no longer gives it (mitcad#7366): the design may have the
    /// same geometry on another body, so it is not said to be deleted. None
    /// for any other body.
    fn left_linked_design(&self, body: BodyUid) -> Option<String> {
        let (base, component) = self.linked_design(body.feature)?;
        if base.body_numbered(body.index).is_some() {
            return None;
        }
        Some(crate::notice::said(
            format!(
                "the body it uses is no longer in the linked design of {component}: another body \
                 may have its geometry now, so pick the geometry again"
            ),
            format!(
                "body {body} is no longer in the linked design of {component}: another body may \
                 have its geometry now"
            ),
        ))
    }
}

impl<K: Kernel> Resolver for StepResolver<'_, K> {
    type Kernel = K;

    fn kernel(&self) -> &K {
        self.kernel
    }

    fn sheets(&self) -> Option<&crate::sheet::SheetStates> {
        Some(self.sheets)
    }

    fn name(&self, uid: FeatureUid) -> String {
        self.features
            .iter()
            .find(|f| f.uid == uid)
            .map_or_else(|| uid.to_string(), |f| f.name.clone())
    }

    fn datum(&mut self, uid: FeatureUid) -> Result<Datum, String> {
        self.datums
            .get(&uid)
            .map(|d| d.value)
            .ok_or_else(|| format!("{} has no result", self.name(uid)))
    }

    fn joint_origin(&self, uid: FeatureUid) -> bool {
        self.features
            .iter()
            .any(|f| f.uid == uid && matches!(f.def, FeatureDef::JointOrigin(_)))
    }

    /// Said of a marked face, edge or vertex whether it is gone or on
    /// another body now: the marker does not tell, so neither is claimed.
    fn lost_in_link(&self, geometry: &GeomRef) -> Option<String> {
        use crate::notice::NoticePlace;
        let marked = |faces: &[crate::topo::FaceName]| {
            faces.iter().find_map(|face| match &face.key {
                Some(crate::topo::RoleKey::Face(was))
                    if face.role == crate::topo::REPLACED_ROLE && was.feature == face.feature =>
                {
                    Some(face.feature)
                }
                _ => None,
            })
        };
        let (body, feature) = match geometry {
            GeomRef::Face { body, face } => (*body, marked(std::slice::from_ref(face))?),
            GeomRef::Edge { body, edge } => (*body, marked(edge.faces())?),
            GeomRef::Vertex { body, vertex } => (*body, marked(vertex.faces())?),
            _ => return None,
        };
        let (_, component) = self.linked_design(feature)?;
        let (said, place) = match geometry {
            GeomRef::Face { face, .. } => (
                format!(
                    "the face it uses was not found when the linked design of {component} was read \
                     again: pick the face again"
                ),
                NoticePlace::face(face.to_string()),
            ),
            GeomRef::Edge { edge, .. } => (
                format!(
                    "the edge it uses was not found when the linked design of {component} was read \
                     again: pick the edge again"
                ),
                NoticePlace::edge(edge.to_string()),
            ),
            GeomRef::Vertex { vertex, .. } => (
                format!(
                    "the vertex it uses was not found when the linked design of {component} was \
                     read again: pick the vertex again"
                ),
                NoticePlace::vertex(vertex.to_string()),
            ),
            _ => return None,
        };
        // Its body gone too: another one may have it.
        let said = self.left_linked_design(body).unwrap_or(said);
        Some(crate::notice::about_place(place, &said))
    }

    fn shape(&mut self, body: BodyUid) -> Result<K::Shape, String> {
        self.bodies
            .and_then(|b| b.get(&body))
            .map(|b| b.value.clone())
            .ok_or_else(|| {
                if let Some(changed) = self.left_linked_design(body) {
                    return changed;
                }
                format!(
                    "body {body} is not in {} at this point of the timeline",
                    self.assembly.name(self.component)
                )
            })
    }

    fn sketch(&mut self, uid: FeatureUid) -> Result<Arc<SketchOutput>, String> {
        self.sketches
            .get(&uid)
            .map(|s| s.value.clone())
            .ok_or_else(|| format!("{} has no result", self.name(uid)))
    }

    fn renamed(
        &mut self,
        what: &str,
        stored: &str,
        found: &str,
        cause: crate::features::renamed::Cause,
    ) {
        let message =
            crate::features::renamed::warning(self.features, what, &stored, &found, cause);
        if !self.renamed.contains(&message) {
            self.renamed.push(message);
        }
    }

    fn mount(&mut self, feature: FeatureUid, name: &str) -> Result<Transform, String> {
        let label = self.name(feature);
        crate::features::derived_part::mount_frame(self.history, feature, name, &label)
    }

    // A 3D sketch's points and curves (mitcad#1832), from the results so
    // far, as its planar sketches are.
    fn spatial_path(
        &mut self,
        path: &crate::features::SpatialPath,
    ) -> Result<Vec<crate::sweeps::PathCurve>, String> {
        use crate::features::spatial_path::{pieces, route};
        let name = self.name(path.sketch);
        let Some(def) = self.spatial_def(path.sketch) else {
            return Err(format!("{name} is not a 3D sketch"));
        };
        let output = self.spatial_output(path.sketch)?;
        let legs = route(def, path, &name, &|p| output.point(p))?;
        pieces(&output, &legs, &name)
    }

    fn spatial_entity(
        &mut self,
        sketch: FeatureUid,
        entity: crate::sketch::Ref,
    ) -> Option<Result<crate::kernel::Curve3, String>> {
        self.spatial_def(sketch)?;
        let name = self.name(sketch);
        Some(self.spatial_output(sketch).and_then(|output| {
            output
                .entity_curve(entity)
                .ok_or_else(|| format!("{name} has no {entity}"))
        }))
    }
}

impl<K: Kernel> StepResolver<'_, K> {
    /// The definition of a 3D sketch; None for any other feature.
    fn spatial_def(&self, uid: FeatureUid) -> Option<&crate::features::SpatialSketchDef> {
        match &self.features.iter().find(|f| f.uid == uid)?.def {
            FeatureDef::SpatialSketch(def) => Some(def),
            _ => None,
        }
    }

    /// What a 3D sketch gave among the results so far; an error when it
    /// has none or did not solve.
    fn spatial_output(
        &self,
        uid: FeatureUid,
    ) -> Result<Arc<crate::features::SpatialSketchOutput>, String> {
        let name = self.name(uid);
        let output = self
            .history
            .iter()
            .find(|r| r.uid == uid)
            .and_then(|r| r.output.as_ref())
            .and_then(|o| o.extras.spatial.clone());
        match output {
            Some(spatial) if spatial.is_solved() => Ok(spatial),
            Some(_) => Err(format!("{name} did not solve")),
            None => Err(format!("{name} has no result")),
        }
    }
}

// Joints to a linked design shown by its envelope (mitcad#1276).

/// How an origin on a linked design's face, edge or vertex resolves while
/// the design is shown by its envelope: the component that shows it
/// holds the envelope instead of the design's bodies.
pub(crate) enum EnvelopeSide {
    /// The frame it had when the design was last shown in full
    /// (`ExternalLink::frames`).
    Kept(Transform),
    /// In this component instead: another component linking the same
    /// file, whose bodies the origin names, shows the design in full (an
    /// occurrence shown by its envelope on its own is placed by a
    /// component of its own, `document/envelope.rs`).
    Full(ComponentUid),
    /// It cannot be resolved: why.
    Missing(String),
    /// On a part of the linked design no longer chosen (mitcad#2130,
    /// `ExternalLink::unlinked`): the frame it had when the part was last
    /// linked, kept with [`UNLINKED_WARNING`].
    Unlinked(Transform),
}

/// The warning of a joint whose origin is on a part of a linked design no
/// longer chosen (mitcad#2130): in words, the place shown on hover.
pub(crate) const UNLINKED_WARNING: &str = "the geometry it joins to is in a part of the linked \
     design that is no longer linked; it keeps the place it had there";

/// An as-built slider's line (mitcad#3856) that does not resolve: its
/// geometry or its occurrence deleted, or no longer straight.
pub(crate) const SLIDE_DIRECTION_NOT_FOUND: &str = "the line the slider slides along cannot be \
     found or is not straight: pick another direction in the joint's panel";

/// An as-built slider's line (mitcad#3914) on an edge that is not straight
/// (a circle, an arc, a curve): refused in words rather than slid along
/// the circle's axis.
pub(crate) const SLIDE_DIRECTION_NOT_STRAIGHT: &str = "the slider's direction is a curved edge: \
     a slider slides along a straight edge, a sketch line or an axis; pick one of these as Slide \
     Direction in the joint's panel";

/// The body whose face, edge or vertex the geometry is.
fn geometry_body(geometry: &GeomRef) -> Option<BodyUid> {
    match geometry {
        GeomRef::Face { body, .. } | GeomRef::Edge { body, .. } | GeomRef::Vertex { body, .. } => {
            Some(*body)
        }
        _ => None,
    }
}

/// See [`EnvelopeSide`]: None when the geometry resolves in `at` as
/// usual (also an origin picked on the envelope itself, which has no kept
/// frame).
pub(crate) fn envelope_side(
    state: &DocState,
    at: ComponentUid,
    geometry: &GeomRef,
) -> Option<EnvelopeSide> {
    let body = geometry_body(geometry)?;
    let owner = state.entry(body.feature)?.component;
    let assembly = &state.assembly;
    // On a part no longer chosen (mitcad#2130).
    if let Some(kept) = assembly
        .component(owner)
        .and_then(|c| c.link.as_ref())
        .and_then(|l| l.unlinked.iter().find(|f| f.geometry == *geometry))
    {
        return Some(EnvelopeSide::Unlinked(kept.frame));
    }
    let here = assembly.component(at)?.link.as_ref()?;
    let link = assembly.component(owner)?.link.as_ref()?;
    if link.feature != body.feature || here.path != link.path {
        return None;
    }
    if link.envelope.is_none() {
        return (owner != at).then_some(EnvelopeSide::Full(owner));
    }
    match link.frames.iter().find(|f| f.geometry == *geometry) {
        Some(kept) => Some(EnvelopeSide::Kept(kept.frame)),
        None if owner == at => None,
        None => Some(EnvelopeSide::Missing(format!(
            "{geometry} is on {}, which is shown by its envelope: show it in full to join to \
             its faces",
            assembly.name(owner)
        ))),
    }
}

/// The middle kept with a face's frame ([`EnvelopeSide::Kept`] and
/// [`EnvelopeSide::Unlinked`]) for a joint placed on it (mitcad#6892).
fn kept_middle(state: &DocState, at: ComponentUid, geometry: &GeomRef) -> Option<Vec3> {
    let owner = state.entry(geometry_body(geometry)?.feature)?.component;
    let link = |c: ComponentUid| state.assembly.component(c)?.link.as_ref();
    let unlinked = link(owner).into_iter().flat_map(|l| &l.unlinked);
    let kept = [owner, at]
        .into_iter()
        .filter_map(link)
        .flat_map(|l| &l.frames);
    unlinked
        .chain(kept)
        .find(|f| f.geometry == *geometry)?
        .middle
}

/// The frames of the joint origins on `component`'s bodies (a linked
/// design about to be shown by its envelope) where the last recompute
/// `result` has them, for [`EnvelopeSide::Kept`]; origins that do not
/// resolve there are left out.
pub(crate) fn envelope_frames<K: Kernel>(
    kernel: &K,
    state: &DocState,
    result: &Recomputed<K::Shape>,
    component: ComponentUid,
) -> Vec<crate::assembly::EnvelopeFrame> {
    let mut frames: Vec<crate::assembly::EnvelopeFrame> = Vec::new();
    let origins: Vec<&JointOrigin> = state
        .features
        .iter()
        .flat_map(|entry| match &entry.def {
            // With its offsets' references (mitcad#5789).
            FeatureDef::Joint(j) => [&j.a, &j.b]
                .into_iter()
                .chain(j.offset_from.origins().flat_map(|(a, b)| [a, b]))
                // What its place on a face names (mitcad#6892).
                .chain(j.place.iter().flat_map(|p| p.rows().map(|(_, o)| o)))
                .chain(j.aim.as_ref().map(|aim| &aim.to))
                .collect(),
            FeatureDef::AsBuiltJoint(j) => j.origin.iter().collect(),
            _ => Vec::new(),
        })
        .collect();
    // As-built sliders' lines (mitcad#3856): directions too, straight
    // ones only (mitcad#3914).
    let slide_lines = state.features.iter().filter_map(|entry| match &entry.def {
        FeatureDef::AsBuiltJoint(j) => j
            .slide_direction
            .as_ref()
            .map(|d| (&d.geometry, FrameOf::Line)),
        _ => None,
    });
    // The origins' geometry first, then their directions' (mitcad#3185),
    // whose frames give only their z axes: an edge that is both keeps its
    // frame as an origin.
    let geometries = origins
        .iter()
        .map(|o| (&o.geometry, FrameOf::Origin))
        .chain(origins.iter().filter_map(|o| {
            o.direction
                .as_ref()
                .map(|d| (&d.geometry, FrameOf::Direction))
        }))
        .chain(slide_lines);
    for (geometry, of) in geometries {
        let Some(body) = geometry_body(geometry) else {
            continue;
        };
        if state.entry(body.feature).map(|f| f.component) != Some(component)
            || frames.iter().any(|f| f.geometry == *geometry)
        {
            continue;
        }
        let mut resolver = StepResolver {
            kernel,
            assembly: &state.assembly,
            component,
            bodies: Some(&*result.bodies),
            datums: &result.datums,
            sketches: &result.sketches,
            features: &state.features,
            history: &result.results,
            sheets: &result.sheets,
            renamed: Vec::new(),
        };
        if let Ok(frame) = frame_of(&mut resolver, geometry, of) {
            let placed_on = |entry: &FeatureEntry| {
                matches!(&entry.def, FeatureDef::Joint(j)
                    if j.place.is_some() && j.b.geometry == *geometry)
            };
            frames.push(crate::assembly::EnvelopeFrame {
                geometry: geometry.clone(),
                frame,
                // A joint placed on the face measures from its middle
                // (mitcad#6892).
                middle: state
                    .features
                    .iter()
                    .any(|entry| placed_on(entry))
                    .then(|| crate::face_outline::face_middle(&mut resolver, geometry))
                    .flatten(),
            });
        }
    }
    frames
}

/// A joint origin of a feature of `component` as the recompute `result`
/// has it: its frame in the coordinates of the component its path ends
/// in, with its override (a design linked with its components,
/// mitcad#2209, whose joints take these frames as fixed planes).
pub(crate) fn resolved_origin_frame<K: Kernel>(
    kernel: &K,
    state: &DocState,
    result: &Recomputed<K::Shape>,
    component: ComponentUid,
    origin: &JointOrigin,
) -> Result<Transform, String> {
    let mut resolver = linked_origin_resolver(kernel, state, result, component, origin)?;
    joint_origin_frame(&mut resolver, origin)
}

/// Origin B of a Rigid joint placed on a face (mitcad#6892) as the recompute
/// `result` has it, where its place puts it ([`resolved_origin_frame`]).
pub(crate) fn resolved_place_frame<K: Kernel>(
    kernel: &K,
    state: &DocState,
    result: &Recomputed<K::Shape>,
    component: ComponentUid,
    joint: &crate::features::JointDef,
) -> Result<Transform, String> {
    let resolved = |o: &JointOrigin| resolved_origin_frame(kernel, state, result, component, o);
    let Some(place) = &joint.place else {
        return resolved(&joint.b);
    };
    let mut resolver = linked_origin_resolver(kernel, state, result, component, &joint.b)?;
    let face = middle_frame(&mut resolver, &joint.b.geometry)?;
    let distances = [
        value_or_zero(&state.parameters, place.distance1.as_ref())?,
        value_or_zero(&state.parameters, place.distance2.as_ref())?,
    ];
    place.frame_on(&face, distances, &resolved)
}

/// An as-built slider's line (mitcad#3856) as the recompute `result` has
/// it: its [`line_frame`] (a straight one only, mitcad#3914) in the
/// coordinates of the component its path ends in (a design linked with its
/// components takes it as a fixed axis).
pub(crate) fn resolved_direction_frame<K: Kernel>(
    kernel: &K,
    state: &DocState,
    result: &Recomputed<K::Shape>,
    component: ComponentUid,
    line: &JointOrigin,
) -> Result<Transform, String> {
    let mut resolver = linked_origin_resolver(kernel, state, result, component, line)?;
    line_frame(&mut resolver, &line.geometry)
}

/// Resolves the geometric kind as well as the frame of a linked constraint.
pub(crate) fn resolved_constraint_geo<K: Kernel>(
    kernel: &K,
    state: &DocState,
    result: &Recomputed<K::Shape>,
    component: ComponentUid,
    origin: &JointOrigin,
) -> Result<crate::constraints::Geo, String> {
    let mut resolver = linked_origin_resolver(kernel, state, result, component, origin)?;
    crate::constraints::resolve_geo(&mut resolver, origin)
}

fn linked_origin_resolver<'a, K: Kernel>(
    kernel: &'a K,
    state: &'a DocState,
    result: &'a Recomputed<K::Shape>,
    component: ComponentUid,
    origin: &JointOrigin,
) -> Result<StepResolver<'a, K>, String> {
    let at = path_component(&state.assembly, component, &origin.occurrence.0)?;
    Ok(StepResolver {
        kernel,
        assembly: &state.assembly,
        component: at,
        bodies: Some(&*result.bodies),
        datums: &result.datums,
        sketches: &result.sketches,
        features: &state.features,
        history: &result.results,
        sheets: &result.sheets,
        renamed: Vec::new(),
    })
}

/// The value of an optional parameter, zero without one.
fn value_or_zero(params: &Parameters, id: Option<&ParamId>) -> Result<f64, String> {
    match id {
        None => Ok(0.0),
        Some(id) => params
            .value(*id)
            .ok_or_else(|| format!("parameter {} does not exist", params.name(*id))),
    }
}

/// The placement of an occurrence path: the product of its occurrences'.
/// An occurrence after flexible ones in the path is placed where `flexed`
/// has it for them (mitcad#1793, [`flexed_step`]).
pub(crate) fn path_placement(
    placements: &BTreeMap<OccurrenceUid, Transform>,
    flexed: &Flexed,
    path: &[OccurrenceUid],
) -> Transform {
    let mut t = Transform::IDENTITY;
    for (k, o) in path.iter().enumerate() {
        t = t.after(&step_placement(placements, flexed, &path[..k], *o));
    }
    t
}

/// An occurrence's placement in its parent component, placed after
/// `prefix` in a path: where `flexed` has it there, else its own.
pub(crate) fn step_placement(
    placements: &BTreeMap<OccurrenceUid, Transform>,
    flexed: &Flexed,
    prefix: &[OccurrenceUid],
    o: OccurrenceUid,
) -> Transform {
    flexed_step(flexed, prefix, o)
        .or_else(|| placements.get(&o).copied())
        .unwrap_or(Transform::IDENTITY)
}

/// A joint's free motions with their limits and driven values: the
/// position, else the rest value.
fn motion_specs(
    params: &Parameters,
    kind: JointKind,
    slide: SlideAxis,
    limits: &crate::features::Limits<ParamId>,
    position: &crate::features::JointPosition<ParamId>,
    start: &BTreeMap<Motion, f64>,
) -> Result<Vec<MotionSpec>, String> {
    let value = |id: Option<&ParamId>| id.map(|id| value_or_zero(params, Some(id))).transpose();
    kind.motions(slide)
        .into_iter()
        .map(|motion| {
            let limit = limits.get(&motion);
            let rest = value(limit.and_then(|l| l.rest.as_ref()))?;
            Ok(MotionSpec {
                motion,
                min: value(limit.and_then(|l| l.min.as_ref()))?,
                max: value(limit.and_then(|l| l.max.as_ref()))?,
                target: value(position.get(&motion))?.or(rest),
                start: start.get(&motion).copied(),
                release: rest.filter(|_| limit.is_some_and(|l| l.return_on_release)),
            })
        })
        .collect()
}

/// The bodies of `at` a joint's geometry is looked for in, with the pieces
/// of the occurrences assembly cuts machined (mitcad#2131): a joint may
/// name a face a cut made on a machined occurrence, on its piece (each
/// piece's id is its own, in its component's coordinates).
fn with_pieces<S: Clone>(
    components: &BTreeMap<ComponentUid, Arc<crate::recompute::BodyState<S>>>,
    at: ComponentUid,
) -> Option<std::borrow::Cow<'_, crate::recompute::BodyState<S>>> {
    let own = components.get(&at).map(|b| &**b);
    match components.get(&crate::assembly_cut::MACHINED_HOLDER) {
        Some(pieces) if !pieces.is_empty() => {
            let mut all = own.cloned().unwrap_or_default();
            all.extend(pieces.iter().map(|(uid, body)| (*uid, body.clone())));
            Some(std::borrow::Cow::Owned(all))
        }
        _ => own.map(std::borrow::Cow::Borrowed),
    }
}

/// Applies a joint, an as-built joint or a rigid group at its point of the
/// recompute (after its evaluation, which checks its values): records the
/// group, or resolves the joint's frames and solves it with the joints in
/// effect before it (see the module documentation). Placements are not
/// cached: they depend on the assembly's flags and the placements before
/// the feature. `params` are the parameters at this point, with what the
/// driven dimensions before the feature measured in this recompute;
/// `state`'s have what the recompute before it measured, and in a saved
/// Position what the design does (mitcad#6732).
pub(crate) fn apply<K: Kernel>(
    kernel: &K,
    state: &DocState,
    params: &Parameters,
    entry: &FeatureEntry,
    components: &BTreeMap<ComponentUid, Arc<BodyState<K::Shape>>>,
    pocket_joint: Option<crate::features::pocket_insert::PocketJointFrames>,
    done: &mut Recomputed<K::Shape>,
) -> Result<Vec<String>, String> {
    let assembly = &state.assembly;
    let component = entry.component;
    for uid in occurrences_used(&entry.def) {
        if assembly
            .occurrence(uid)
            .is_some_and(|o| o.pattern.is_some())
            && !done.placements.contains_key(&uid)
        {
            return Err(format!(
                "{} is unavailable: its Pattern at Points feature has no active result",
                assembly.occurrence_name(uid)
            ));
        }
    }
    if let FeatureDef::MotionLink(link) = &entry.def {
        return crate::motion_links::apply(kernel, state, params, entry, link, components, done);
    }
    if let FeatureDef::RigidGroup(group) = &entry.def {
        for member in &group.occurrences {
            path_component(assembly, component, &member.0)?;
        }
        // Parts of Flexible placements (mitcad#4009): joined where the
        // chain is Flexible; through a rigid placement they move with it
        // as one, and the group joins nothing more. Each level's chain of
        // a group across levels (mitcad#4012).
        let levels = group.levels();
        if let Some(rigid) = levels.iter().flat_map(|(chain, _)| chain.iter()).find(|o| {
            assembly
                .occurrence(**o)
                .is_some_and(|o| o.flexible.is_none())
        }) {
            return Ok(vec![format!(
                "{} is not Flexible, so its parts move only with it as a whole: select \
                 Flexible on its row for the group to join them",
                assembly.occurrence_name(*rigid)
            )]);
        }
        // The carriages after the first follow it (mitcad#2274): those
        // placed in the component, of a group across levels too
        // (mitcad#4036; `follow::pairs`).
        let released = if group.joined_in_component().is_some() {
            release_followers(state, entry.uid, &mut done.joints)
        } else {
            Vec::new()
        };
        // Members the features before it moved apart go back together
        // (mitcad#2946), in the component and in each of its flexible
        // occurrences (mitcad#3272).
        let mut warnings = match &group.relative {
            None => Vec::new(),
            Some(relative) => match hold_group(state, entry, &group.occurrences, relative, done) {
                Ok(warnings) => warnings,
                Err(e) => {
                    for (i, was) in released {
                        done.joints.active[i] = was;
                    }
                    return Err(e);
                }
            },
        };
        // Each level joins its members as one unit there.
        for (chain, members) in &levels {
            let members: Vec<OccurrenceUid> = members
                .iter()
                .filter_map(|i| group.occurrences[*i].0.last().copied())
                .collect();
            if chain.is_empty() {
                done.joints.groups.push((entry.uid, component, members));
            } else {
                done.joints
                    .flex_groups
                    .push((entry.uid, component, chain.to_vec(), members));
            }
        }
        // Across levels (mitcad#4012): the units of the levels held to each
        // other where the group recorded them, by rigid relations kept in
        // effect as a rigid joint's.
        if levels.len() > 1 {
            warnings.extend(hold_levels(state, entry, group, &levels, done));
            // A Move of one member carries the others along (mitcad#4036).
            done.joints
                .level_groups
                .push((entry.uid, component, group.occurrences.clone()));
        }
        return Ok(warnings);
    }
    // What the geometry found under other names after a sketch change
    // (mitcad#272): the feature's warnings.
    let renamed = std::cell::RefCell::new(Vec::<String>::new());
    // The frame of an origin's geometry (of its direction's, mitcad#3185;
    // of an as-built slider's straight line, mitcad#3914: `of`) in the
    // component its path ends in; on a linked design shown by its
    // envelope, as it is in full (mitcad#1276).
    let geometry_frame =
        |origin: &JointOrigin, geometry: &GeomRef, of: FrameOf| -> Result<Transform, String> {
            let mut at = path_component(assembly, component, &origin.occurrence.0)?;
            let mut kept = None;
            match envelope_side(state, at, geometry) {
                None => {}
                Some(EnvelopeSide::Kept(frame)) => kept = Some(frame),
                Some(EnvelopeSide::Unlinked(frame)) => {
                    kept = Some(frame);
                    let mut warnings = renamed.borrow_mut();
                    if !warnings.iter().any(|w| w == UNLINKED_WARNING) {
                        warnings.push(UNLINKED_WARNING.to_owned());
                    }
                }
                Some(EnvelopeSide::Full(owner)) => at = owner,
                Some(EnvelopeSide::Missing(why)) => return Err(why),
            }
            Ok(match kept {
                Some(frame) if of == FrameOf::Middle => {
                    at_middle(frame, kept_middle(state, at, geometry))
                }
                Some(frame) => frame,
                None => {
                    let pieces = with_pieces(components, at);
                    let mut resolver = StepResolver {
                        kernel,
                        assembly,
                        component: at,
                        bodies: pieces.as_deref(),
                        datums: &done.datums,
                        sketches: &done.sketches,
                        features: &state.features,
                        history: &done.results,
                        sheets: &done.sheets,
                        renamed: Vec::new(),
                    };
                    let frame = frame_of(&mut resolver, geometry, of);
                    renamed.borrow_mut().append(&mut resolver.renamed);
                    frame?
                }
            })
        };
    // An origin's frame: its geometry's, aimed along its direction
    // (mitcad#3185), with its override.
    let local = |origin: &JointOrigin| -> Result<Transform, String> {
        let mut local = geometry_frame(origin, &origin.geometry, FrameOf::Origin)?;
        if let Some(d) = &origin.direction {
            // Gone, in words (mitcad#3388).
            d.kept()?;
            let along = geometry_frame(origin, &d.geometry, FrameOf::Direction)
                .map_err(|e| format!("direction: {e}"))?;
            local = aimed(&local, &along, d.reverse);
        }
        if let Some(o) = &origin.frame_override {
            local = apply_override(&local, o)?;
        }
        Ok(local)
    };
    if let FeatureDef::ConstraintSet(set) = &entry.def {
        // Each row's references in the components their paths end in.
        let mut rows = Vec::with_capacity(set.rows.len());
        for (i, row) in set.rows.iter().enumerate() {
            let label = row_label(i, row.kind);
            let geo = |key: &str, origin: &JointOrigin| -> Result<Geo, String> {
                let mut at = path_component(assembly, component, &origin.occurrence.0)
                    .map_err(|e| format!("{label}: {key}: {e}"))?;
                // A linked design's geometry where it is shown in full
                // (mitcad#1276).
                match envelope_side(state, at, &origin.geometry) {
                    Some(EnvelopeSide::Full(owner)) => at = owner,
                    Some(EnvelopeSide::Missing(why)) => {
                        return Err(format!("{label}: {key}: {why}"));
                    }
                    _ => {}
                }
                let pieces = with_pieces(components, at);
                let mut resolver = StepResolver {
                    kernel,
                    assembly,
                    component: at,
                    bodies: pieces.as_deref(),
                    datums: &done.datums,
                    sketches: &done.sketches,
                    features: &state.features,
                    history: &done.results,
                    sheets: &done.sheets,
                    renamed: Vec::new(),
                };
                let resolved = resolve_geo(&mut resolver, origin);
                renamed.borrow_mut().append(&mut resolver.renamed);
                resolved.map_err(|e| format!("{label}: {key}: {e}"))
            };
            let a = geo("a", &row.a)?;
            let a2 = row.a2.as_ref().map(|o| geo("a2", o)).transpose()?;
            let b = geo("b", &row.b)?;
            let b2 = row.b2.as_ref().map(|o| geo("b2", o)).transpose()?;
            let values = RowValues::of(row, params).map_err(|e| format!("{label}: {e}"))?;
            let mut spec = row_spec(row.kind, &a, a2.as_ref(), &b, b2.as_ref(), &values)
                .map_err(|e| format!("{label}: {e}"))?;
            let (pa, pb) = (&row.a.occurrence.0, &row.b.occurrence.0);
            let (a_path, b_path) = if spec.swap { (pb, pa) } else { (pa, pb) };
            let parallel = constraints::parallel_directions(&spec);
            if row.kind == crate::features::ConstraintType::Center && row.parallel {
                // The turns rows before it on the same two sides hold, in
                // this set and the earlier ones, counted once (mitcad#3530).
                let earlier: Vec<[Vec3; 2]> = done
                    .joints
                    .active
                    .iter()
                    .filter(|j| j.component == component)
                    .chain(&rows)
                    .filter_map(|j| {
                        let [da, db] = j.parallel?;
                        if j.a == *a_path && j.b == *b_path {
                            Some([da, db])
                        } else if j.a == *b_path && j.b == *a_path {
                            Some([db, da])
                        } else {
                            None
                        }
                    })
                    .collect();
                constraints::share_turns(&mut spec, &earlier);
            }
            rows.push(ActiveJoint {
                uid: entry.uid,
                component,
                kind: JointKind::Rigid,
                slide: SlideAxis::Z,
                a: a_path.clone(),
                b: b_path.clone(),
                local_a: spec.local_a,
                local_b: spec.local_b,
                alignment: Transform::IDENTITY,
                motions: spec.value.into_iter().collect(),
                row: Some(i),
                parts: Some(spec.parts),
                under: Vec::new(),
                parallel,
                agreed: 0.0,
            });
        }
        let (state_now, changes) = solve_new(state, entry, &rows, &[], done)?;
        // Its rows hold as well as the solve that placed them has them
        // (mitcad#4511).
        for row in &mut rows {
            row.agreed = done.joints.solved_size;
        }
        let results = set
            .rows
            .iter()
            .zip(&rows)
            .map(|(row, active)| {
                let (holds, value) = active.holds(&done.placements, &done.joints.flexed);
                RowResult {
                    kind: row.kind,
                    a: row.a.occurrence.0.clone(),
                    b: row.b.occurrence.0.clone(),
                    holds,
                    value: if active.motions.is_empty() {
                        None
                    } else {
                        value
                    },
                    moved_off_by: None,
                }
            })
            .collect();
        done.joints.active.extend(rows.iter().cloned());
        // In the flexible occurrences of its component (mitcad#1793).
        let flexed = flex_into_parents(state, entry, &rows, done);
        renamed.borrow_mut().extend(flexed);
        done.joints.constraints.insert(
            entry.uid,
            ConstraintSetResult {
                component,
                state: state_now,
                rows: results,
                placements: changes,
            },
        );
        return Ok(renamed.take());
    }

    let no_limits = BTreeMap::new();
    let no_position = BTreeMap::new();
    let no_start = BTreeMap::new();
    let (kind, slide, limits, position, start, a_path, b_path): (_, _, _, _, _, &[_], &[_]) =
        match &entry.def {
            FeatureDef::Joint(j) => (
                j.kind,
                j.slide_axis,
                &j.limits,
                &j.position,
                &j.start,
                &j.a.occurrence.0,
                &j.b.occurrence.0,
            ),
            FeatureDef::AsBuiltJoint(j) => (
                j.kind,
                j.slide_axis,
                &j.limits,
                &j.position,
                &no_start,
                &j.a.0,
                &j.b.0,
            ),
            FeatureDef::PocketInsert(pocket) => {
                let (part, target) = pocket.joint_paths()?;
                (
                    JointKind::Rigid,
                    SlideAxis::Z,
                    &no_limits,
                    &no_position,
                    &no_start,
                    part,
                    target,
                )
            }
            _ => return Ok(renamed.take()),
        };
    let as_built = matches!(entry.def, FeatureDef::AsBuiltJoint(_));
    side_component(assembly, component, a_path, as_built, false)?;
    side_component(assembly, component, b_path, as_built, true)?;
    let motions = motion_specs(params, kind, slide, limits, position, start)?;

    // An offset's reference (mitcad#5789) as the closed form takes it, in
    // the component its path ends in; on a linked design shown by its
    // envelope, the frame kept for it.
    let offset_geo = |origin: &JointOrigin| -> Result<OffsetGeo, String> {
        let on = assembly.path_name(&origin.occurrence.0);
        let mut at = path_component(assembly, component, &origin.occurrence.0)?;
        match envelope_side(state, at, &origin.geometry) {
            None => {}
            Some(EnvelopeSide::Kept(frame) | EnvelopeSide::Unlinked(frame)) => {
                return Ok(OffsetGeo::kept(&frame));
            }
            Some(EnvelopeSide::Full(owner)) => at = owner,
            Some(EnvelopeSide::Missing(why)) => return Err(why),
        }
        let pieces = with_pieces(components, at);
        let mut resolver = StepResolver {
            kernel,
            assembly,
            component: at,
            bodies: pieces.as_deref(),
            datums: &done.datums,
            sketches: &done.sketches,
            features: &state.features,
            history: &done.results,
            sheets: &done.sheets,
            renamed: Vec::new(),
        };
        let resolved = resolve_geo(&mut resolver, origin);
        renamed.borrow_mut().append(&mut resolver.renamed);
        let geo = resolved.map_err(|e| format!("the reference on {on} is not found: {e}"))?;
        OffsetGeo::of(&origin.geometry, &geo, &on)
    };
    // A Joint's plain offsets (x, y, z): its values, or those its
    // references give (mitcad#5789).
    let mut plain_offsets = None;
    // Its threaded ends (mitcad#6756).
    let mut thread_seat = None;
    let (local_a, local_b, alignment) = match &entry.def {
        FeatureDef::Joint(j) => {
            let local_a = local(&j.a).map_err(|e| format!("a: {e}"))?;
            // Placed on its face from the face's edges, a circle or its
            // middle (mitcad#6892).
            let local_b = match &j.place {
                Some(place) => {
                    let distances = [
                        value_or_zero(params, place.distance1.as_ref())?,
                        value_or_zero(params, place.distance2.as_ref())?,
                    ];
                    let face = geometry_frame(&j.b, &j.b.geometry, FrameOf::Middle)
                        .map_err(|e| format!("b: {e}"))?;
                    place.frame_on(&face, distances, &local)?
                }
                None => local(&j.b).map_err(|e| format!("b: {e}"))?,
            };
            let angle = value_or_zero(params, j.angle.as_ref())?;
            // X Offset and Y Offset beside Offset (mitcad#4298).
            let values = [
                value_or_zero(params, j.x_offset.as_ref())?,
                value_or_zero(params, j.y_offset.as_ref())?,
                value_or_zero(params, j.offset.as_ref())?,
            ];
            let mut shift = values;
            // Gone, in words (mitcad#3388).
            j.offset_from.kept()?;
            for (field, axis, reference) in j.offset_from.rows() {
                let Some(reference) = reference else {
                    continue;
                };
                let label = OffsetFrom::label(field);
                let a = offset_geo(&reference.a).map_err(|e| format!("{label}: {e}"))?;
                let b = offset_geo(&reference.b).map_err(|e| format!("{label}: {e}"))?;
                shift[axis] = plain_offset(
                    values[axis],
                    axis,
                    &a,
                    &local_a,
                    &b,
                    &local_b,
                    angle,
                    j.flip,
                )
                .map_err(|side| {
                    let origin = if side == 0 {
                        &reference.a
                    } else {
                        &reference.b
                    };
                    let leaning = if side == 0 { a } else { b };
                    let what = match (&origin.geometry, leaning.normal.is_some()) {
                        (GeomRef::Face { .. }, _) => "face",
                        (GeomRef::Edge { .. }, _) => "edge",
                        (GeomRef::SketchCurves { .. }, _) => "sketch line",
                        (_, true) => "plane",
                        (_, false) => "axis",
                    };
                    let axis_name = ["X", "Y", "Z"][axis];
                    format!(
                        "{label}: the {what} on {} is not square to the joint's {axis_name} axis",
                        assembly.path_name(&origin.occurrence.0)
                    )
                })?;
            }
            plain_offsets = Some(shift);
            // Two threaded ends stand by their shoulder and rim, the Gap
            // apart (mitcad#6756).
            let gap = j.gap.as_ref().map(|id| value_or_zero(params, Some(id)));
            let gap = gap.transpose()?;
            crate::features::joint::check_gap(gap)?;
            if crate::thread_seat::gives_depth(&j.offset_from) {
                let end = |origin: &JointOrigin| -> Option<ThreadedEnd> {
                    let point = threaded_point(&state.features, params, &origin.geometry)?;
                    let at = geometry_frame(origin, &origin.geometry, FrameOf::Origin).ok()?;
                    ThreadedEnd::of(&point, at)
                };
                // An ordinary body opposite a threaded end (mitcad#6920):
                // its hole or its round end, read where the origin is.
                let before = state
                    .features
                    .iter()
                    .position(|f| f.uid == entry.uid)
                    .unwrap_or(state.features.len());
                let on_body = |origin: &JointOrigin, local: &Transform, other: &ThreadedEnd| {
                    if !origin.frame_override.is_some_and(|o| o.thread_end) {
                        return None;
                    }
                    let mut at = path_component(assembly, component, &origin.occurrence.0).ok()?;
                    if let Some(EnvelopeSide::Full(owner)) =
                        envelope_side(state, at, &origin.geometry)
                    {
                        at = owner;
                    }
                    let pieces = with_pieces(components, at);
                    let mut resolver = StepResolver {
                        kernel,
                        assembly,
                        component: at,
                        bodies: pieces.as_deref(),
                        datums: &done.datums,
                        sketches: &done.sketches,
                        features: &state.features,
                        history: &done.results,
                        sheets: &done.sheets,
                        renamed: Vec::new(),
                    };
                    let steps = crate::body_history::BodySteps::of(
                        &state.features[..before],
                        &done.results,
                    );
                    let bodies = crate::body_history::BodyHistory {
                        kernel,
                        features: &state.features[..before],
                        results: &done.results,
                        steps: &steps,
                    };
                    let design = crate::thread_bore::Design {
                        features: &state.features[..before],
                        params,
                        sources: &state.library_sources,
                        history: Some(bodies),
                    };
                    Some(
                        crate::thread_bore::body_end(
                            &mut resolver,
                            &design,
                            origin,
                            local,
                            &other.thread,
                        )
                        .map_or_else(
                            || crate::thread_bore::unknown_end(local, &other.thread),
                            |found| found.end,
                        ),
                    )
                };
                let ends = match (end(&j.a), end(&j.b)) {
                    (Some(a), None) => on_body(&j.b, &local_b, &a).map(|b| (a, b)),
                    (None, Some(b)) => on_body(&j.a, &local_a, &b).map(|a| (a, b)),
                    (a, b) => a.zip(b),
                };
                if let Some((a, b)) = ends {
                    thread_seat = seat((&a, &local_a), (&b, &local_b), j.flip, gap, values[2]);
                }
            }
            if let Some(seat) = &thread_seat {
                shift[2] += seat.shift;
                let mut warnings = renamed.borrow_mut();
                for note in &seat.notes {
                    warnings.push(seat_warning(*note, entry));
                }
            }
            // Turned towards what it is aimed at; square on side b where
            // that is not there.
            let mut local_b = local_b;
            if let Some(aim) = &j.aim
                && let Ok(far) = local(&aim.to)
            {
                let place = |path: &[OccurrenceUid]| {
                    path_placement(&done.placements, &done.joints.flexed, path)
                };
                let own = place(b_path);
                let far = place(&aim.to.occurrence.0).after(&far);
                let way = crate::features::joint::straight_way(&own.after(&local_b), &far);
                if let Some((_, along, angles)) = way {
                    let there = inverse(&own).apply_vector(along);
                    local_b = crate::features::joint::turned_along(&local_b, there);
                    let widest = angles[0].max(angles[1]);
                    if widest > aim.limit + AIM_SLACK {
                        renamed
                            .borrow_mut()
                            .push(aim_warning(widest, aim.limit, entry));
                    }
                }
            }
            (
                local_a,
                local_b,
                self::shifted_alignment(angle, shift, j.flip),
            )
        }
        FeatureDef::PocketInsert(_) => {
            let frames = pocket_joint.ok_or("the pocket's seating frames could not be resolved")?;
            (frames.part, frames.target, frames.alignment)
        }
        FeatureDef::AsBuiltJoint(j) => {
            // The sides' own frames; the relation is the recorded one.
            let pa = path_placement(&done.placements, &done.joints.flexed, a_path);
            let pb = path_placement(&done.placements, &done.joints.flexed, b_path);
            let relative = j.relative.unwrap_or_else(|| inverse(&pb).after(&pa));
            // A frame of an occurrence's geometry in b's coordinates, with
            // a where the recorded relation puts it: an origin that moves
            // with a is taken there.
            let in_b = |path: &[OccurrenceUid], local: &Transform| -> Transform {
                let world =
                    path_placement(&done.placements, &done.joints.flexed, path).after(local);
                let joints = &done.joints;
                let side =
                    |path: &[OccurrenceUid]| path.first().map(|o| group_of(joints, component, *o));
                if side(path) == side(a_path) {
                    relative.after(&inverse(&pa)).after(&world)
                } else {
                    inverse(&pb).after(&world)
                }
            };
            // The motion frame in b's coordinates.
            let mut motion_frame = match &j.origin {
                None => Transform::IDENTITY,
                Some(origin) => in_b(
                    &origin.occurrence.0,
                    &local(origin).map_err(|e| format!("origin: {e}"))?,
                ),
            };
            // A slider along a picked line (mitcad#3856): the frame's slide
            // axis turned along it; gone, not found or not straight
            // (mitcad#3914: a circular edge, not slid along its axis), in
            // words.
            if let Some(line) = &j.slide_direction {
                j.slide_direction_kept()?;
                let along = geometry_frame(line, &line.geometry, FrameOf::Line).map_err(|e| {
                    if e == SLIDE_DIRECTION_NOT_STRAIGHT {
                        e
                    } else {
                        SLIDE_DIRECTION_NOT_FOUND.to_owned()
                    }
                })?;
                let z = frame_parts(&in_b(&line.occurrence.0, &along))[3];
                let z = if j.slide_reverse { z.map(|v| -v) } else { z };
                motion_frame = slide_along(&motion_frame, j.slide_axis, z);
            }
            (
                inverse(&relative).after(&motion_frame),
                motion_frame,
                Transform::IDENTITY,
            )
        }
        _ => unreachable!(),
    };
    let joint = ActiveJoint {
        uid: entry.uid,
        component,
        kind,
        slide,
        a: a_path.to_vec(),
        b: b_path.to_vec(),
        local_a,
        local_b,
        alignment,
        motions,
        row: None,
        parts: None,
        under: Vec::new(),
        parallel: None,
        agreed: 0.0,
    };
    // A Rigid joint between two carriages: side b's carriage follows side
    // a's (mitcad#2274), its slide no longer driven by its own offset; kept
    // driven when the joint does not hold.
    let released = if kind == JointKind::Rigid && matches!(entry.def, FeatureDef::Joint(_)) {
        release_followers(state, entry.uid, &mut done.joints)
    } else {
        Vec::new()
    };
    let (state_now, changes) =
        match solve_new(state, entry, std::slice::from_ref(&joint), &[], done) {
            Ok(solved) => solved,
            Err(e) => {
                for (i, was) in released {
                    done.joints.active[i] = was;
                }
                return Err(e);
            }
        };
    if let JointState::Placed(moved) = &state_now {
        renamed
            .borrow_mut()
            .extend(placed_again(state, entry, moved));
    }
    let (frame_a, frame_b) = joint.frames(&done.placements, &done.joints.flexed);
    let values = joint.values(&done.placements, &done.joints.flexed);
    done.joints.active.push(joint.clone());
    // In the flexible occurrences of its component (mitcad#1793).
    let flexed = flex_into_parents(state, entry, std::slice::from_ref(&joint), done);
    renamed.borrow_mut().extend(flexed);
    done.joints.joints.insert(
        entry.uid,
        JointResult {
            component,
            kind,
            slide,
            a: a_path.to_vec(),
            b: b_path.to_vec(),
            frame_a,
            frame_b,
            state: state_now,
            values,
            beyond_limits: Vec::new(),
            placements: changes,
            offsets: plain_offsets,
            seat: thread_seat,
        },
    );
    Ok(renamed.take())
}

/// How far past its allowed angle an aimed joint may stand unsaid, radians:
/// what the numbers of a saved design lose.
const AIM_SLACK: f64 = 1e-6;

/// An aimed joint past its allowed angle, as a warning of the joint `entry`.
fn aim_warning(angle: f64, limit: f64, entry: &FeatureEntry) -> String {
    let degrees = |angle: f64| (angle.to_degrees() * 100.0).round() / 100.0;
    let text = format!(
        "The pipe stands at {}° in its joints, and {}° is allowed. Move one of its ends, or give \
         a larger Allowed Angle.",
        degrees(angle),
        degrees(limit)
    );
    crate::notice::said_at(
        &text,
        format!("{} ({}): {text}", entry.name, entry.uid),
        [crate::notice::NoticePlace::joint(entry.uid)],
    )
}

/// A note about a joint's threaded ends (mitcad#6756) as a warning of the
/// joint `entry`: in words, with the joint as its place, whose two sides
/// and frames are shown.
fn seat_warning(note: SeatNote, entry: &FeatureEntry) -> String {
    crate::notice::said_at(
        note.text(),
        format!("{} ({}): {}", entry.name, entry.uid, note.text()),
        [crate::notice::NoticePlace::joint(entry.uid)],
    )
}

/// The carriages the Rigid joint or Rigid Group `by` makes follow another
/// (mitcad#2274, `build/follow.rs`): their slides' driven motions in effect
/// are released (free within their limits) from its point of the timeline
/// on. Returns each released joint's index in `joints.active` and what it
/// was.
fn release_followers(
    state: &DocState,
    by: FeatureUid,
    joints: &mut JointsState,
) -> Vec<(usize, ActiveJoint)> {
    let mut released = Vec::new();
    for f in crate::build::follow::follows_by(state, by) {
        let Some(i) = joints.active.iter().position(|j| {
            j.uid == f.joint && j.row.is_none() && j.under.is_empty() && j.component == f.component
        }) else {
            continue;
        };
        if joints.active[i].motions.iter().all(|s| s.target.is_none()) {
            continue;
        }
        released.push((i, joints.active[i].clone()));
        for s in &mut joints.active[i].motions {
            s.target = None;
        }
    }
    released
}

/// A rigid group's members held where the group records them
/// (mitcad#2946): each member after the first to the first, as a rigid
/// as-built joint holds its sides. When one is not there (a joint before
/// the group moved a member, or a member's own placement changed), they
/// are solved as such joints with the joints in effect before the group,
/// which move what they need to as a new joint does; else nothing moves.
/// Then the same in each flexible occurrence of the component
/// ([`hold_group_flexed`], mitcad#3272), whose warnings it returns.
fn hold_group<S>(
    state: &DocState,
    entry: &FeatureEntry,
    members: &[OccurrencePath],
    relative: &[Transform],
    done: &mut Recomputed<S>,
) -> Result<Vec<String>, String> {
    let Some((first, rest)) = members.split_first() else {
        return Ok(Vec::new());
    };
    let rows: Vec<ActiveJoint> = rest
        .iter()
        .zip(relative)
        .map(|(member, relative)| ActiveJoint {
            uid: entry.uid,
            component: entry.component,
            kind: JointKind::Rigid,
            slide: SlideAxis::Z,
            a: member.0.clone(),
            b: first.0.clone(),
            local_a: inverse(relative),
            local_b: Transform::IDENTITY,
            alignment: Transform::IDENTITY,
            motions: Vec::new(),
            row: None,
            parts: None,
            under: Vec::new(),
            parallel: None,
            agreed: 0.0,
        })
        .collect();
    let apart = rows
        .iter()
        .any(|row| row.values(&done.placements, &done.joints.flexed).is_none());
    if apart {
        solve_new(state, entry, &rows, &[], done)?;
    }
    Ok(hold_group_flexed(state, entry, &rows, done))
}

/// A rigid group's hold (`rows`, its members after the first held to the
/// first, [`hold_group`]) in each flexible occurrence of its component
/// (mitcad#3272), where that occurrence's own values of the component's
/// joints (mitcad#1793) moved the members apart: the rows brought into
/// the parent's solve as the component's joints are
/// ([`flex_into_parents`]), with the occurrence held where it is, so that
/// the members go back together inside it alone; on through the flexible
/// occurrences of that parent (mitcad#1805). Where they are together,
/// nothing moves. While they are held, the members are moved by the
/// component's joints there as the members the group joins will be after
/// it ([`flex_unit`]): the rows count as the component's joints on them.
/// The rows are not kept in effect: the group joins its members from here
/// on. Where the members cannot be put back, a warning names the
/// occurrence, as a joint's does there.
fn hold_group_flexed<S>(
    state: &DocState,
    entry: &FeatureEntry,
    rows: &[ActiveJoint],
    done: &mut Recomputed<S>,
) -> Vec<String> {
    let assembly = &state.assembly;
    let mut warnings = Vec::new();
    let in_effect = done.joints.active.len();
    done.joints.active.extend(rows.iter().cloned());
    let mut todo: Vec<(ComponentUid, Vec<ActiveJoint>)> = vec![(entry.component, rows.to_vec())];
    while let Some((component, held)) = todo.pop() {
        let flexible: Vec<(OccurrenceUid, ComponentUid, crate::assembly::Flex)> = assembly
            .occurrences_of(component)
            .filter(|o| o.pattern.is_none() || done.placements.contains_key(&o.uid))
            .filter_map(|o| Some((o.uid, o.parent, o.flexible.clone()?)))
            .collect();
        for (o, parent, flex) in flexible {
            let brought: Vec<ActiveJoint> = held
                .iter()
                .map(|j| flexed_joint(j, o, parent, &flex))
                .collect();
            let Some(hold) = brought.first().map(|j| j.under.clone()) else {
                continue;
            };
            if hold.len() > 64 {
                continue;
            }
            let apart = brought
                .iter()
                .any(|row| row.values(&done.placements, &done.joints.flexed).is_none());
            if apart && let Err(e) = solve_in(state, entry, parent, &brought, &[], &hold, done) {
                let name = assembly.occurrence_name(o);
                warnings.push(
                    crate::notice::FeatureError::from_text(&e)
                        .prefixed(&format!(
                            "In {name}, which is flexible, this does not hold: "
                        ))
                        .with_places(occurrence_place(assembly, parent, &[o]))
                        .text(),
                );
                continue;
            }
            todo.push((parent, brought));
        }
    }
    index::truncate(&mut done.joints, in_effect);
    warnings
}

/// A rigid group across levels (mitcad#4012): the first member of each
/// level after the first ([`RigidGroupDef::levels`]) held to the group's
/// first member where the group recorded it (`relative`, mitcad#2946;
/// without it, where it is at the group's point of the timeline), as a
/// rigid as-built joint holds its sides. [`hold_group`] has put the
/// members there already; each level's members are one unit of their
/// own. The rows stay in effect under the group's uid, as a rigid joint's
/// relation: the joints of the component then move the levels together,
/// DOF counts the rows and a drag takes the levels along. They are
/// brought into the solves of the parents of the component's flexible
/// placements as a joint is ([`flex_into_parents`]), whose warnings it
/// returns.
fn hold_levels<S>(
    state: &DocState,
    entry: &FeatureEntry,
    group: &RigidGroupDef,
    levels: &[(&[OccurrenceUid], Vec<usize>)],
    done: &mut Recomputed<S>,
) -> Vec<String> {
    let members = &group.occurrences;
    let Some(first) = members.first() else {
        return Vec::new();
    };
    let at = |p: &OccurrencePath| path_placement(&done.placements, &done.joints.flexed, &p.0);
    let rows: Vec<ActiveJoint> = levels
        .iter()
        .skip(1)
        .filter_map(|(_, indices)| {
            let i = *indices.first()?;
            let relative = group
                .relative
                .as_ref()
                .and_then(|r| r.get(i.checked_sub(1)?).copied())
                .unwrap_or_else(|| inverse(&at(first)).after(&at(&members[i])));
            Some(ActiveJoint {
                uid: entry.uid,
                component: entry.component,
                kind: JointKind::Rigid,
                slide: SlideAxis::Z,
                a: members[i].0.clone(),
                b: first.0.clone(),
                local_a: inverse(&relative),
                local_b: Transform::IDENTITY,
                alignment: Transform::IDENTITY,
                motions: Vec::new(),
                row: None,
                parts: None,
                under: Vec::new(),
                parallel: None,
                agreed: 0.0,
            })
        })
        .collect();
    done.joints.active.extend(rows.iter().cloned());
    flex_into_parents(state, entry, &rows, done)
}

/// After recompute: each joint's frames and values where the occurrences
/// are at the marker, and the values of the joints brought into flexible
/// occurrences (mitcad#1793) per occurrence: the outermost one of the
/// chain a joint is brought in through (mitcad#1805).
pub(crate) fn finish(joints: &mut JointsState, placements: &BTreeMap<OccurrenceUid, Transform>) {
    // What is asked at the marker looks the joints up too.
    index::sync(joints);
    let flexed = &joints.flexed;
    joints.flex_values.clear();
    for joint in &joints.active {
        if let Some(under) = joint.under.first().copied() {
            if joint.row.is_none()
                && let Some(values) = joint.values(placements, flexed)
            {
                joints
                    .flex_values
                    .entry(under)
                    .or_default()
                    .insert(joint.uid, values);
            }
            continue;
        }
        if let Some(i) = joint.row {
            // A constraint row: whether it holds there, and its value.
            if let Some(row) = joints
                .constraints
                .get_mut(&joint.uid)
                .and_then(|set| set.rows.get_mut(i))
            {
                let (holds, value) = joint.holds(placements, flexed);
                row.holds = holds;
                if !joint.motions.is_empty() {
                    row.value = value;
                }
            }
            continue;
        }
        let Some(result) = joints.joints.get_mut(&joint.uid) else {
            continue;
        };
        (result.frame_a, result.frame_b) = joint.frames(placements, flexed);
        result.values = joint.values(placements, flexed);
        result.beyond_limits = match &result.values {
            None => Vec::new(),
            Some(values) => joint
                .motions
                .iter()
                .filter(|s| {
                    let v = values.get(&s.motion).copied().unwrap_or(0.0);
                    s.min.is_some_and(|min| v < min - 1e-9)
                        || s.max.is_some_and(|max| v > max + 1e-9)
                })
                .map(|s| s.motion)
                .collect(),
        };
    }
    crate::motion_links::finish(joints);
}

/// The name of a joint, or of a constraint set's row
/// (`Constraint1 row 2 (insert)`), in messages.
pub(crate) fn relation_name(state: &DocState, uid: FeatureUid, row: Option<usize>) -> String {
    let Some(entry) = state.features.iter().find(|f| f.uid == uid) else {
        return uid.to_string();
    };
    match (row, &entry.def) {
        (Some(i), FeatureDef::ConstraintSet(set)) => match set.rows.get(i) {
            Some(r) => format!("{} {}", entry.name, row_label(i, r.kind)),
            None => entry.name.clone(),
        },
        _ => entry.name.clone(),
    }
}

/// Solves new joints or constraint rows (a feature's) with the joints and
/// constraints in effect that share moving occurrences with them (through
/// each other) and places the occurrences that move, as placement changes
/// of the feature applied like other features' (`recompute::place`).
/// New motion links (mitcad#466) bring the joints they couple, and links
/// bring the joints they couple to those taken.
pub(crate) fn solve_new<S>(
    state: &DocState,
    entry: &FeatureEntry,
    new: &[ActiveJoint],
    new_links: &[crate::motion_links::ActiveLink],
    done: &mut Recomputed<S>,
) -> Result<(JointState, Vec<PlacementChange>), String> {
    solve_in(state, entry, entry.component, new, new_links, &[], done)
}

/// [`solve_new`] in `component` (the parent of a flexible occurrence for
/// the joints of its component brought into its solve, mitcad#1793), with
/// `hold`, a chain of flexible occurrences from `component` (each placed
/// in the one before's component; empty: none), held where they are as if
/// grounded: the flexible occurrences whose own joints move what is inside
/// them (mitcad#1805: those nested in each other too). The occurrences
/// inside flexible ones that move are kept in the joints' `flexed`
/// placements.
pub(crate) fn solve_in<S>(
    state: &DocState,
    entry: &FeatureEntry,
    component: ComponentUid,
    new: &[ActiveJoint],
    new_links: &[crate::motion_links::ActiveLink],
    hold: &[OccurrenceUid],
    done: &mut Recomputed<S>,
) -> Result<(JointState, Vec<PlacementChange>), String> {
    done.joints.solved_size = 0.0;
    let assembly = &state.assembly;
    // Units that rigid joints hold to something fixed stay as if grounded
    // (mitcad#3001).
    let held = index::held_units(
        assembly,
        &mut done.joints,
        component,
        (hold, new_links),
        &done.placements,
    );
    let joints = &done.joints;
    let unit = |path: &[OccurrenceUid]| unit_of(assembly, joints, component, path);
    let fixed = |u: &Option<Unit>| {
        u.as_ref()
            .is_none_or(|u| unit_fixed(assembly, u, hold) || held.contains(u))
    };
    // The units on the new ones' own sides (mitcad#4315).
    let mut own: Vec<Unit> = Vec::new();
    let mut solving: Vec<index::WithUnits<'_>> = Vec::new();
    for joint in new {
        let sides = [unit(&joint.a), unit(&joint.b)];
        // Nothing the solver can move: it holds or fails, saying in words
        // what holds each side, with its places (mitcad#1745).
        let still = match &sides {
            [Some(x), Some(y)] if x == y => Some(one_unit(
                assembly,
                joints,
                component,
                (&joint.a, &joint.b),
                &x.members,
            )),
            _ => held_sides(state, joints, component, joint).map(
                |[(why_a, mut places), (why_b, more)]| {
                    places.extend(more);
                    (
                        format!("neither side can move ({why_a}, and {why_b})"),
                        places,
                    )
                },
            ),
        };
        if let Some((why, places)) = still {
            check_still(state, joint, &why, &done.placements, &joints.flexed).map_err(|e| {
                crate::notice::FeatureError::from_text(&e)
                    .with_places(places)
                    .text()
            })?;
            continue;
        }
        for side in &sides {
            if !fixed(side)
                && let Some(u) = side
                && !own.contains(u)
            {
                own.push(u.clone());
            }
        }
        solving.push((joint, sides));
    }
    if solving.is_empty() && new_links.is_empty() {
        return Ok((JointState::Satisfied, Vec::new()));
    }

    // The joints and constraints in effect that share moving units with
    // these, through each other and through motion links.
    let index::Cluster {
        taken,
        new: taken_new,
        links,
        linked,
    } = index::cluster(
        joints,
        component,
        &unit,
        &fixed,
        &own,
        (&solving, new_links),
    );
    let new_rows = solving.iter().all(|(j, _)| j.row.is_some());
    // Those taken, the new ones after the ones in effect.
    let first_new = taken.len();
    let taken_joints: Vec<&ActiveJoint> = taken
        .iter()
        .map(|&i| &joints.active[i])
        .chain(taken_new.iter().map(|&k| solving[k].0))
        .collect();
    let cluster_links: Vec<&crate::motion_links::ActiveLink> = links
        .iter()
        .map(|&k| &joints.links[k])
        .chain(new_links)
        .collect();
    // New constraint rows that hold where the occurrences are, with every
    // joint and row they share moving occurrences with holding there too
    // and no motion link among them, need nothing moved: nothing is solved
    // (mitcad#4315). Rows that hold only within the tolerance of a check
    // and disagree with each other by that much never meet the solver's
    // much finer one; in a loop of them with nothing grounded, its
    // iteration slid occurrences along what the rows leave free (a set
    // whose one row already held on a part inside a flexible copy moved
    // a frame's profiles 19 µm off where a captured position had put
    // them). A row holds with its value within the check's tolerance of
    // its target too; a joint must rest at its driven values.
    let holds_now = |j: &ActiveJoint| match j.row {
        Some(_) => j.holds(&done.placements, &joints.flexed).0,
        None => rests_where_it_is(j, &done.placements, &joints.flexed),
    };
    if cluster_links.is_empty() && new_rows && taken_joints.iter().all(|j| holds_now(j)) {
        return Ok((JointState::Satisfied, Vec::new()));
    }
    // Where every joint and row before them holds, new constraint rows
    // first move only the units on their own sides (mitcad#4315, as
    // mitcad#2199 has it: a new joint moves only what it needs to hold).
    let own_first = cluster_links.is_empty()
        && new_rows
        && taken_joints[..first_new].iter().all(|j| holds_now(j));
    // The solve's size where its rows are before it, and the earlier rows
    // it takes (mitcad#4511, [`ActiveJoint::agreed`]).
    let size = solve_size(&taken_joints, &done.placements, &joints.flexed);
    // Asked the same before, the solver would answer the same
    // (mitcad#7018).
    let key = kept::Asked {
        assembly,
        joints,
        placements: &done.placements,
        component,
        feature_in: entry.component,
        cluster: &taken_joints,
        first_new,
        links: &cluster_links,
        new_links: new_links.len(),
        own_first,
        own: &own,
        hold,
        held: &|unit| held.contains(unit),
    }
    .key();
    let known = joints.index.work.known(key);
    let (changes, flexed) = if let Some(answer) = known {
        (*answer).clone()
    } else {
        // The joints before these that hold where the occurrences are
        // start their free motions there, not at their `start` values
        // (mitcad#2199).
        let started: Vec<Option<ActiveJoint>> = taken_joints
            .iter()
            .enumerate()
            .map(|(k, j)| {
                (k < first_new)
                    .then(|| started_where_it_is(j, &done.placements, &joints.flexed))
                    .flatten()
            })
            .collect();
        let cluster: Vec<&ActiveJoint> = taken_joints
            .iter()
            .zip(&started)
            .map(|(j, s)| s.as_ref().unwrap_or(j))
            .collect();
        let own_solved = own_first
            .then(|| {
                solve_own_sides(
                    state,
                    entry,
                    (component, joints, &done.placements),
                    (&cluster, &own),
                    (hold, &held),
                    &taken_joints,
                )
            })
            .flatten();
        let answer = match own_solved {
            Some(solved) => solved,
            None => solve_cluster(
                state,
                (component, joints, &done.placements),
                (&cluster, first_new),
                (&cluster_links, &linked, new_links),
                (hold, &held),
            )?,
        };
        joints.index.work.keep(key, answer.clone());
        answer
    };
    let mut moved: Vec<OccurrenceUid> = changes
        .iter()
        .map(|c| match c {
            PlacementChange::Move(o, _) | PlacementChange::Set(o, _) => *o,
        })
        .collect();
    // The occurrences inside flexible ones that moved (mitcad#1793).
    for ((_, inner), _) in &flexed {
        if !moved.contains(inner) {
            moved.push(*inner);
        }
    }
    if let Err(message) = place(state, entry, &changes, &mut done.placements) {
        done.joints.index.forget_held();
        return Err(message);
    }
    // The units held as if grounded, with where the solve left the others.
    if !moved.is_empty() {
        let more = !flexed.is_empty() || !hold.is_empty() || !new_links.is_empty();
        done.joints.flexed.extend(flexed);
        index::solved(
            assembly,
            &mut done.joints,
            component,
            &changes,
            more,
            &done.placements,
        );
    }
    // Its rows hold as well as the solve has them (mitcad#4511).
    for &i in &taken {
        let j = &mut done.joints.active[i];
        if j.row.is_some() {
            j.agreed = j.agreed.max(size);
        }
    }
    done.joints.solved_size = size;
    let joint_state = if moved.is_empty() {
        JointState::Satisfied
    } else {
        JointState::Placed(moved)
    };
    Ok((joint_state, changes))
}

/// The size (mm) of a solve's joints and rows where they are, as the
/// solver measures its own (the diagonal of the box of their frames'
/// origins, at least 1; mitcad#4511).
fn solve_size(
    joints: &[&ActiveJoint],
    placements: &BTreeMap<OccurrenceUid, Transform>,
    flexed: &Flexed,
) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for j in joints {
        let (fa, fb) = j.frames(placements, flexed);
        for p in [fa.translation, fb.translation] {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
    }
    if lo
        .iter()
        .zip(&hi)
        .any(|(l, h)| !(l.is_finite() && h.is_finite()))
    {
        return 1.0;
    }
    let d: f64 = (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>().sqrt();
    d.max(1.0)
}

/// The solve of new constraint rows where every joint and row they share
/// moving units with holds (mitcad#4315): only the units on the new rows'
/// own sides (`own`) move, with the rows of `cluster` that have a side on
/// them; the units on their other sides are held where they are. The
/// placement changes, when the solve converges and every one of `taken`
/// (the joints and rows of the solve) holds where it leaves the
/// occurrences; None otherwise (the whole cluster is then solved). Rows
/// that hold only within a check's tolerance disagree with each other by
/// that much: solved all together in a loop with nothing grounded, the
/// solver's iteration slid occurrences along what the rows leave free,
/// though only a part on a new row's side needed to move.
fn solve_own_sides(
    state: &DocState,
    entry: &FeatureEntry,
    (component, joints, placements): (
        ComponentUid,
        &JointsState,
        &BTreeMap<OccurrenceUid, Transform>,
    ),
    (cluster, own): (&[&ActiveJoint], &[Unit]),
    (hold, held): (&[OccurrenceUid], &HeldUnits),
    taken: &[&ActiveJoint],
) -> Option<(Vec<PlacementChange>, Vec<FlexedChange>)> {
    let assembly = &state.assembly;
    let unit = |path: &[OccurrenceUid]| unit_of(assembly, joints, component, path);
    let mut near: Vec<&ActiveJoint> = Vec::new();
    let mut kept: BTreeSet<Unit> = BTreeSet::new();
    for j in cluster {
        let sides = [unit(&j.a), unit(&j.b)];
        if sides.iter().flatten().any(|u| own.contains(u)) {
            near.push(j);
            kept.extend(sides.into_iter().flatten().filter(|u| !own.contains(u)));
        }
    }
    let mut mechanism = Mechanism::holding(
        assembly,
        joints,
        component,
        &near,
        &[],
        placements,
        &joints.flexed,
        (hold, held, kept),
    )
    .ok()?;
    joints.index.work.solved();
    if !mechanism.system.solve(&RigidOptions::default()).is_ok() {
        return None;
    }
    let (changes, flexed) = mechanism.changes(placements, &joints.flexed);
    let mut after = placements.clone();
    place(state, entry, &changes, &mut after).ok()?;
    let mut flexed_after = joints.flexed.clone();
    flexed_after.extend(flexed.iter().cloned());
    taken
        .iter()
        .all(|j| match j.row {
            Some(_) => j.holds(&after, &flexed_after).0,
            None => rests_where_it_is(j, &after, &flexed_after),
        })
        .then_some((changes, flexed))
}

/// The solve of new joints or rows with every joint and row they share
/// moving units with (`cluster`, [`solve_in`]), units that hang on the
/// rest by joints that hold following it (mitcad#2199): the placement
/// changes, or the error in words.
#[allow(clippy::type_complexity)]
fn solve_cluster(
    state: &DocState,
    (component, joints, placements): (
        ComponentUid,
        &JointsState,
        &BTreeMap<OccurrenceUid, Transform>,
    ),
    (cluster, first_new): (&[&ActiveJoint], usize),
    (links, linked, new_links): (
        &[&crate::motion_links::ActiveLink],
        &BTreeSet<(FeatureUid, Vec<OccurrenceUid>)>,
        &[crate::motion_links::ActiveLink],
    ),
    (hold, held): (&[OccurrenceUid], &HeldUnits),
) -> Result<(Vec<PlacementChange>, Vec<FlexedChange>), String> {
    let assembly = &state.assembly;
    // The new joints and those the taken links couple move in the solve;
    // units that hang on the rest by joints that hold only follow it
    // (mitcad#2199).
    let anchored: Vec<bool> = cluster
        .iter()
        .enumerate()
        .map(|(k, j)| {
            k >= first_new || (j.row.is_none() && linked.contains(&(j.uid, j.under.clone())))
        })
        .collect();
    let hanging = hanging_units(
        assembly,
        joints,
        component,
        (hold, held),
        cluster,
        &anchored,
        placements,
    );
    let followers: BTreeSet<usize> = hanging
        .iter()
        .flat_map(|h| h.joints.iter().copied())
        .collect();
    let cluster: Vec<&ActiveJoint> = cluster
        .iter()
        .enumerate()
        .filter(|(k, _)| !followers.contains(k))
        .map(|(_, j)| *j)
        .collect();
    let mut mechanism = Mechanism::holding(
        assembly,
        joints,
        component,
        &cluster,
        links,
        placements,
        &joints.flexed,
        (hold, held, BTreeSet::new()),
    )?;
    // A new link's joints must both move in the solve.
    for l in new_links {
        for (uid, by) in [(l.a.0, &l.a_in), (l.b.0, &l.b_in)] {
            if mechanism.joint_of(uid, by).is_none() {
                return Err(format!(
                    "{} cannot move: both its sides move together",
                    relation_name(state, uid, None)
                ));
            }
        }
    }
    joints.index.work.solved();
    let result = mechanism.system.solve(&RigidOptions::default());
    if !result.is_ok() {
        return Err(solve_error(state, &mechanism, &result, component, joints));
    }
    let (mut changes, flexed) = mechanism.changes(placements, &joints.flexed);
    for h in &hanging {
        changes.extend(mechanism.carried(h.on.as_ref(), &h.riders, placements));
    }
    Ok((changes, flexed))
}

/// A body of the joint solver: occurrences that move as one (an
/// occurrence with those its rigid groups join to it). `under` is the
/// chain of flexible occurrences the members are placed in (mitcad#1793;
/// outermost first, each placed in the one before's component when they
/// nest, mitcad#1805), whose innermost one's component's joints move them
/// in the parent's solve; empty for occurrences of the solve's own
/// component.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Unit {
    pub under: Vec<OccurrenceUid>,
    pub members: BTreeSet<OccurrenceUid>,
}

/// Whether a unit stays where it is in a solve: a top-level one with a
/// member that stays ([`stays_in_solve`]: grounded, or a pattern's copy),
/// or one that holds an occurrence of `hold` (a chain of flexible
/// occurrences from the solve's component, [`solve_in`]).
pub(crate) fn unit_fixed(assembly: &Assembly, unit: &Unit, hold: &[OccurrenceUid]) -> bool {
    let held = hold
        .iter()
        .enumerate()
        .any(|(k, o)| unit.under.as_slice() == &hold[..k] && unit.members.contains(o));
    held || (unit.under.is_empty()
        && unit
            .members
            .iter()
            .any(|o| assembly.occurrence(*o).is_some_and(stays_in_solve)))
}

/// Whether an occurrence stays where it is in the joint solves of the
/// component it is placed in, as the component's own geometry does: it is
/// grounded, or it is a copy that a pattern of components or Pattern at
/// Points places (mitcad#3594). The pattern sets a copy's placement at its
/// point of the timeline; a later joint that moved one copy would take it
/// out of line with the others, which a pattern of bodies never does (its
/// copies are the component's own geometry). A joint on a copy so moves
/// its other side, and the occurrences a rigid group joins to a copy stay
/// with it. The pattern's source is an occurrence like any other.
pub(crate) fn stays_in_solve(occurrence: &crate::assembly::Occurrence) -> bool {
    occurrence.grounded || occurrence.pattern.is_some()
}

/// Whether a joint or constraint row holds where the occurrences are as
/// a solve would leave it (mitcad#2199): driven motions at their values,
/// free ones within their limits.
fn rests_where_it_is(
    joint: &ActiveJoint,
    placements: &BTreeMap<OccurrenceUid, Transform>,
    flexed: &Flexed,
) -> bool {
    let near = |v: f64, x: f64| (v - x).abs() <= 1e-9 * (1.0 + x.abs());
    let within = |spec: &MotionSpec, v: f64| match spec.target {
        Some(t) => near(v, t),
        None => {
            spec.min.is_none_or(|lo| v >= lo || near(v, lo))
                && spec.max.is_none_or(|hi| v <= hi || near(v, hi))
        }
    };
    if joint.row.is_some() {
        let (holds, value) = joint.holds(placements, flexed);
        return holds
            && match (joint.motions.first(), value) {
                (Some(spec), Some(v)) => within(spec, v),
                _ => true,
            };
    }
    let Some(values) = joint.values(placements, flexed) else {
        return false;
    };
    joint
        .motions
        .iter()
        .all(|spec| values.get(&spec.motion).is_none_or(|v| within(spec, *v)))
}

/// A joint before a solve's new ones that holds where the occurrences are,
/// its free motions starting there instead of at its `start` values
/// (mitcad#2199): placed again in a later joint's solve, it keeps its side
/// where it is. None for a constraint row and for a joint that does not
/// hold there.
fn started_where_it_is(
    joint: &ActiveJoint,
    placements: &BTreeMap<OccurrenceUid, Transform>,
    flexed: &Flexed,
) -> Option<ActiveJoint> {
    if joint.row.is_some() {
        return None;
    }
    let values = joint.values(placements, flexed)?;
    let mut joint = joint.clone();
    for spec in &mut joint.motions {
        if spec.target.is_none()
            && let Some(v) = values.get(&spec.motion)
        {
            spec.start = Some(*v);
        }
    }
    Some(joint)
}

/// Units of a solve that hang on the rest by one joint and only follow it
/// (mitcad#2199): `joints` (indices into the solve's joints) join them to
/// each other and, by one of them, to `on` (a unit's chain of flexible
/// occurrences and a member; None: something fixed); `riders` are their
/// occurrences.
struct Hanging {
    joints: Vec<usize>,
    riders: Vec<OccurrenceUid>,
    on: Option<(Vec<OccurrenceUid>, OccurrenceUid)>,
}

/// The units of a solve's joints (`cluster`) that hang on the rest: cut
/// off from every unit that must move in the solve (the sides of the
/// `anchored` joints: the new ones and those motion links couple) and
/// from everything fixed by one joint, with every joint among them
/// holding where the occurrences are ([`rests_where_it_is`]). Moving
/// them as the unit they hang on moves keeps those joints holding as
/// they are, so the solve leaves them out: a new joint does not turn or
/// slide what an earlier joint holds on a unit it moves (iterating, the
/// solver would move each unit as little as it can, letting the earlier
/// joint's free motions take the difference). Only top-level units that
/// are not flexible occurrences hang, on joints of the solve's own
/// component; the largest groups are taken. The `held` units
/// ([`index::held_units`]) are fixed with the grounded ones.
fn hanging_units(
    assembly: &Assembly,
    joints: &JointsState,
    component: ComponentUid,
    (hold, held): (&[OccurrenceUid], &HeldUnits),
    cluster: &[&ActiveJoint],
    anchored: &[bool],
    placements: &BTreeMap<OccurrenceUid, Transform>,
) -> Vec<Hanging> {
    // Node 0 is everything fixed; node k + 1 is units[k].
    let mut units: Vec<Unit> = Vec::new();
    let mut nodes: BTreeMap<Unit, usize> = BTreeMap::new();
    let mut node = |path: &[OccurrenceUid]| -> usize {
        match unit_of(assembly, joints, component, path) {
            Some(u) if !unit_fixed(assembly, &u, hold) && !held.contains(&u) => {
                if let Some(&k) = nodes.get(&u) {
                    return k;
                }
                units.push(u.clone());
                nodes.insert(u, units.len());
                units.len()
            }
            _ => 0,
        }
    };
    let edges: Vec<(usize, usize)> = cluster.iter().map(|j| (node(&j.a), node(&j.b))).collect();
    let n = units.len() + 1;
    let mut anchor = vec![false; n];
    anchor[0] = true;
    for (&(a, b), _) in edges.iter().zip(anchored).filter(|(_, x)| **x) {
        anchor[a] = true;
        anchor[b] = true;
    }
    let can_hang: Vec<bool> = (0..n)
        .map(|v| {
            v > 0
                && units[v - 1].under.is_empty()
                && units[v - 1]
                    .members
                    .iter()
                    .all(|o| assembly.occurrence(*o).is_none_or(|o| o.flexible.is_none()))
        })
        .collect();
    let at_rest: Vec<bool> = cluster
        .iter()
        .zip(anchored)
        .map(|(j, anchored)| {
            !anchored && j.under.is_empty() && rests_where_it_is(j, placements, &joints.flexed)
        })
        .collect();
    joints.index.work.visited(cluster.len());
    index::cuts(n, &edges, &anchor, &can_hang, &at_rest)
        .into_iter()
        .map(|cut| Hanging {
            joints: cut.joints,
            riders: cut
                .off
                .iter()
                .flat_map(|v| units[v - 1].members.iter().copied())
                .collect(),
            on: (cut.on > 0).then(|| {
                let unit = &units[cut.on - 1];
                let member = *unit.members.first().expect("a unit has a member");
                (unit.under.clone(), member)
            }),
        })
        .collect()
}

/// The unit a path from `component` moves with: the top-level
/// occurrence's, or, below flexible occurrences, the unit of the deepest
/// occurrence their components' joints move ([`flex_unit`]; nested ones
/// too, mitcad#1805); None for the component's own geometry.
pub(crate) fn unit_of(
    assembly: &Assembly,
    joints: &JointsState,
    component: ComponentUid,
    path: &[OccurrenceUid],
) -> Option<Unit> {
    joints.index.work.looked_up();
    let first = *path.first()?;
    for k in (1..path.len()).rev() {
        if let Some(unit) = flex_unit(assembly, joints, &path[..k], path[k]) {
            return Some(unit);
        }
    }
    Some(Unit {
        under: Vec::new(),
        members: group_of(joints, component, first),
    })
}

/// The unit of `inner`, placed in the component of the last of `within`,
/// a chain of flexible occurrences each placed in the one before's
/// component (mitcad#1793, nested mitcad#1805), when that component's
/// joints move it: with those the component's rigid groups join to it,
/// and the rigid groups of components above on parts of the chain
/// (mitcad#4009, [`group_within`]). None when an occurrence of the chain is not flexible, when the unit is
/// grounded in the component or holds a copy a pattern of the component
/// places (it stays with the flexible occurrence, [`stays_in_solve`]) and
/// when no joint of the component in effect has a side on it, unless the
/// last flexible occurrence has free parts (mitcad#2016): then a unit no
/// joint of the component is on is free in the parent too, which the
/// parent's joints place alone.
pub(crate) fn flex_unit(
    assembly: &Assembly,
    joints: &JointsState,
    within: &[OccurrenceUid],
    inner: OccurrenceUid,
) -> Option<Unit> {
    if within.len() > 64
        || !within.iter().all(|f| {
            assembly
                .occurrence(*f)
                .is_some_and(|f| f.flexible.is_some())
        })
    {
        return None;
    }
    let o = assembly.occurrence(*within.last()?)?;
    // With the rigid groups of components above on parts of the chain
    // (mitcad#4009).
    let members = group_within(joints, within, o.component, inner);
    // A grounded unit, or one with a pattern's copy (mitcad#3594).
    if members
        .iter()
        .any(|m| assembly.occurrence(*m).is_some_and(stays_in_solve))
    {
        return None;
    }
    let free_parts = o.flexible.as_ref().is_some_and(|f| f.free_parts);
    (free_parts || joined_in(joints, o.component, &members)).then(|| Unit {
        under: within.to_vec(),
        members,
    })
}

/// Whether a joint of `component` in effect (its own, not one brought in
/// through a flexible occurrence) has a side on one of `members`, a unit
/// of occurrences placed in it.
pub(crate) fn joined_in(
    joints: &JointsState,
    component: ComponentUid,
    members: &BTreeSet<OccurrenceUid>,
) -> bool {
    index::joined(joints, component, members)
}

/// Where the free parts of flexible occurrences are before the timeline's
/// joints solve (mitcad#2016): the placements drags kept
/// ([`crate::assembly::Flex::placements`]) that still apply, as
/// [`Flexed`] entries, so that a joint's solve starts from them as it
/// starts from an occurrence's own placement.
pub(crate) fn kept_flexed(assembly: &Assembly) -> Flexed {
    let mut flexed = Flexed::new();
    for o in &assembly.occurrences {
        let Some(flex) = &o.flexible else {
            continue;
        };
        for kept in &flex.placements {
            if !assembly.flex_path_holds(o.uid, &kept.path) {
                continue;
            }
            let Some((part, through)) = kept.path.split_last() else {
                continue;
            };
            let mut chain = vec![o.uid];
            chain.extend_from_slice(through);
            flexed.insert((chain, *part), kept.transform);
        }
    }
    flexed
}

/// A Move feature's motions of occurrences (`changes`, with its rigid
/// groups) carried to the free parts of flexible occurrences (mitcad#2025):
/// where a flexible occurrence has a moved occurrence as a free part of its
/// own (kept by a drag or by the joints that placed it going, or placed by
/// a joint of the parent before the Move), the Move moves it from there,
/// as it moves the occurrence's own placement, which the component's
/// other occurrences show. So a free part kept somewhere follows the Move
/// as it is edited, and goes back where it is kept when the Move is
/// suppressed or deleted. Each moved occurrence's motions are kept in
/// [`JointsState::free_moves`].
pub(crate) fn move_free_parts(
    assembly: &Assembly,
    joints: &mut JointsState,
    changes: &[PlacementChange],
) {
    for change in changes {
        let PlacementChange::Move(o, by) = change else {
            continue;
        };
        let before = joints
            .free_moves
            .get(o)
            .copied()
            .unwrap_or(Transform::IDENTITY);
        joints.free_moves.insert(*o, by.after(&before));
        let free: Vec<FlexKey> = joints
            .flexed
            .keys()
            .filter(|(chain, part)| part == o && free_part(assembly, joints, chain, *part))
            .cloned()
            .collect();
        for key in free {
            if let Some(at) = joints.flexed.get_mut(&key) {
                *at = by.after(at);
            }
        }
    }
}

/// Whether `part` is a free part of the last flexible occurrence of
/// `chain` (mitcad#2016): it has free parts, and no joint of its component
/// is on the part or on what a rigid group of the component ties to it.
pub(crate) fn free_part(
    assembly: &Assembly,
    joints: &JointsState,
    chain: &[OccurrenceUid],
    part: OccurrenceUid,
) -> bool {
    let Some(last) = chain.last().and_then(|o| assembly.occurrence(*o)) else {
        return false;
    };
    last.flexible.as_ref().is_some_and(|f| f.free_parts)
        && flex_unit(assembly, joints, chain, part)
            .is_some_and(|unit| !joined_in(joints, last.component, &unit.members))
}

/// The units under the flexible occurrences placed in `component` that
/// their components' joints move (mitcad#1793), and under the flexible
/// occurrences nested in those (mitcad#1805).
fn flex_units(assembly: &Assembly, joints: &JointsState, component: ComponentUid) -> Vec<Unit> {
    let mut units: Vec<Unit> = Vec::new();
    let mut seen: BTreeSet<Unit> = BTreeSet::new();
    // Every component's occurrences at once: a drag asks at every mouse
    // move, and a search of the whole list for each flexible occurrence
    // grew with the square of them (mitcad#6623).
    let children = assembly.children_by_parent();
    let mut todo: Vec<Vec<OccurrenceUid>> = children
        .get(&component)
        .into_iter()
        .flatten()
        .filter(|o| o.flexible.is_some())
        .map(|o| vec![o.uid])
        .collect();
    while let Some(within) = todo.pop() {
        let Some(last) = within.last().and_then(|o| assembly.occurrence(*o)) else {
            continue;
        };
        for inner in children.get(&last.component).into_iter().flatten() {
            if let Some(unit) = flex_unit(assembly, joints, &within, inner.uid)
                && seen.insert(unit.clone())
            {
                units.push(unit);
            }
            if inner.flexible.is_some() && within.len() < 64 {
                let mut deeper = within.clone();
                deeper.push(inner.uid);
                todo.push(deeper);
            }
        }
    }
    units
}

/// Brings the joints or constraint rows a feature of a component just put
/// into effect into the solve of each flexible occurrence of the
/// component (mitcad#1793): their paths from that occurrence's parent
/// through it, the occurrence's own values in place of the component's,
/// solved with the occurrence held where it is, so that what is inside it
/// moves. Those brought in are brought on in turn into the parents of the
/// flexible occurrences of that parent (mitcad#1805), held through the
/// whole chain. One that does not hold there warns, naming the
/// occurrence, and stays out of that parent's solve (and those above it).
pub(crate) fn flex_into_parents<S>(
    state: &DocState,
    entry: &FeatureEntry,
    added: &[ActiveJoint],
    done: &mut Recomputed<S>,
) -> Vec<String> {
    let assembly = &state.assembly;
    let mut warnings = Vec::new();
    let mut todo: Vec<(ComponentUid, Vec<ActiveJoint>)> = vec![(entry.component, added.to_vec())];
    while let Some((component, joints)) = todo.pop() {
        let flexible: Vec<(OccurrenceUid, ComponentUid, crate::assembly::Flex)> = assembly
            .occurrences_of(component)
            .filter(|o| o.pattern.is_none() || done.placements.contains_key(&o.uid))
            .filter_map(|o| Some((o.uid, o.parent, o.flexible.clone()?)))
            .collect();
        for (o, parent, flex) in flexible {
            let brought: Vec<ActiveJoint> = joints
                .iter()
                .map(|j| flexed_joint(j, o, parent, &flex))
                .collect();
            let Some(hold) = brought.first().map(|j| j.under.clone()) else {
                continue;
            };
            if hold.len() > 64 {
                continue;
            }
            match solve_in(state, entry, parent, &brought, &[], &hold, done) {
                Ok(_) => {
                    let mut brought = brought;
                    for j in brought.iter_mut().filter(|j| j.row.is_some()) {
                        j.agreed = j.agreed.max(done.joints.solved_size);
                    }
                    done.joints.active.extend(brought.iter().cloned());
                    todo.push((parent, brought));
                }
                Err(e) => {
                    let name = assembly.occurrence_name(o);
                    warnings.push(
                        crate::notice::FeatureError::from_text(&e)
                            .prefixed(&format!(
                                "In {name}, which is flexible, this does not hold: "
                            ))
                            .with_places(occurrence_place(assembly, parent, &[o]))
                            .text(),
                    );
                }
            }
        }
    }
    warnings
}

/// A joint or constraint row of a flexible occurrence's component as its
/// parent's solve takes it (mitcad#1793): paths from `parent` through the
/// occurrence, its motions driven and started where the occurrence's own
/// values say (held within their limits), else as the component's. One
/// brought in already through flexible occurrences nested in it
/// (mitcad#1805) has their values, unless the occurrence has its own of
/// the joint.
pub(crate) fn flexed_joint(
    joint: &ActiveJoint,
    flexible: OccurrenceUid,
    parent: ComponentUid,
    flex: &crate::assembly::Flex,
) -> ActiveJoint {
    let mut out = joint.clone();
    out.component = parent;
    out.under.insert(0, flexible);
    out.a.insert(0, flexible);
    out.b.insert(0, flexible);
    if out.row.is_none() {
        let clamp = |s: &MotionSpec, v: f64| {
            let v = s.min.map_or(v, |min| v.max(min));
            s.max.map_or(v, |max| v.min(max))
        };
        for s in &mut out.motions {
            if let Some(v) = flex.position.get(&joint.uid).and_then(|m| m.get(&s.motion)) {
                s.target = Some(clamp(s, *v));
            }
            if let Some(v) = flex.start.get(&joint.uid).and_then(|m| m.get(&s.motion)) {
                s.start = Some(clamp(s, *v));
            }
        }
    }
    out
}

/// A joint or constraint row whose sides cannot move: it holds (a joint
/// at its driven values) or fails with `why`.
fn check_still(
    state: &DocState,
    joint: &ActiveJoint,
    why: &str,
    placements: &BTreeMap<OccurrenceUid, Transform>,
    flexed: &Flexed,
) -> Result<(), String> {
    if let Some(i) = joint.row {
        if joint.holds(placements, flexed).0 {
            return Ok(());
        }
        let label = state
            .features
            .iter()
            .find(|f| f.uid == joint.uid)
            .and_then(|f| match &f.def {
                FeatureDef::ConstraintSet(set) => set.rows.get(i).map(|r| row_label(i, r.kind)),
                _ => None,
            })
            .unwrap_or_else(|| format!("row {}", i + 1));
        return Err(format!("{label}: {why} and the constraint does not hold"));
    }
    let Some(values) = joint.values(placements, flexed) else {
        // A rigid group's members held where it was made (mitcad#2946).
        let group = state
            .features
            .iter()
            .any(|f| f.uid == joint.uid && matches!(f.def, FeatureDef::RigidGroup(_)));
        if group {
            return Err(format!(
                "{why} and the rigid group cannot hold them where it was made"
            ));
        }
        return Err(format!("{why} and the joint does not hold"));
    };
    for spec in &joint.motions {
        if let (Some(target), Some(v)) = (spec.target, values.get(&spec.motion))
            && (target - v).abs() > 1e-9 * (1.0 + target.abs())
        {
            return Err(format!(
                "{why} and the joint is not at its position ({} {v} instead of {target})",
                spec.motion
            ));
        }
    }
    Ok(())
}

/// The names of these joints and constraint rows of the solve, each once
/// in their order, as the timeline shows them, and their features as
/// places (mitcad#1753).
fn fighting(
    state: &DocState,
    mechanism: &Mechanism,
    ids: impl IntoIterator<Item = JointId>,
) -> (Vec<String>, Vec<crate::notice::NoticePlace>) {
    let mut names: Vec<String> = Vec::new();
    let mut places: Vec<crate::notice::NoticePlace> = Vec::new();
    for j in ids {
        let (uid, row) = mechanism.relation(j);
        let text = relation_name(state, uid, row);
        if !names.contains(&text) {
            names.push(text);
        }
        let place = crate::notice::NoticePlace::joint(uid);
        if !places.contains(&place) {
            places.push(place);
        }
    }
    (names, places)
}

/// Why a solve failed (mitcad#1753): in words, which joints and constraint
/// rows work against each other, by the names the timeline shows, and what
/// to do (free a motion, remove one of them, drive only one of them), the
/// joints painted as its places; the detail for agents names the driven
/// motions the contradiction holds. A rigid group of `component`, or of a
/// flexible occurrence's component, that ties together what the joints
/// that work against each other move is named among them, its parts
/// painted (mitcad#2016: a joint of the parent against an inner rigid
/// group). When their sides lie on different parts of one rigid placement
/// that Flexible would free ([`rigid_placement_between`], mitcad#4701), the
/// words name those parts and the placement and point to Flexible on its
/// row, the placement painted too.
fn solve_error(
    state: &DocState,
    mechanism: &Mechanism,
    result: &RigidResult,
    component: ComponentUid,
    in_effect: &JointsState,
) -> String {
    let name = |j: JointId| {
        let (uid, row) = mechanism.relation(j);
        relation_name(state, uid, row)
    };
    let list = |names: &[String]| match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    if result.status == SolveStatus::Conflicting {
        let mut joints: BTreeSet<JointId> = BTreeSet::new();
        let mut targets: BTreeSet<(JointId, Freedom)> = BTreeSet::new();
        for c in &result.conflicts {
            joints.extend(&c.involved);
            targets.extend(&c.targets);
        }
        let mut involved: Vec<String> = joints
            .iter()
            .map(|j| {
                let text = name(*j);
                let driven: Vec<Freedom> = targets
                    .iter()
                    .filter(|(t, _)| t == j)
                    .map(|(_, f)| *f)
                    .collect();
                match (driven.as_slice(), mechanism.relation(*j).1) {
                    ([], _) => text,
                    // A constraint's value held at its rest value.
                    ([f, ..], Some(_)) => format!(
                        "{text} (at its {})",
                        if f.is_rotation() { "angle" } else { "offset" }
                    ),
                    (_, None) => {
                        let motions: Vec<&str> =
                            driven.iter().map(|f| motion_of(*f).as_str()).collect();
                        format!("{text} (at its {} position)", motions.join(", "))
                    }
                }
            })
            .collect();
        let (mut names, mut places) = fighting(state, mechanism, joints.iter().copied());
        for (name, more) in tying_groups(state, mechanism, component, in_effect, &joints) {
            if !names.contains(&name) {
                involved.push(name.clone());
                names.push(name);
            }
            for place in more {
                if !places.contains(&place) {
                    places.push(place);
                }
            }
        }
        let detail = format!("over-constrained: {} cannot all hold", list(&involved));
        // A joint held at a driven value among them: driving only one of
        // them may let the others hold.
        let driven = targets
            .iter()
            .any(|(j, _)| mechanism.relation(*j).1.is_none());
        // Their sides on parts of one rigid placement that Flexible would
        // free (mitcad#4701): that is why they work against each other.
        let rigid = rigid_placement_between(state, mechanism, component, in_effect, &joints);
        if let Some((_, _, Some(place))) = &rigid
            && !places.contains(place)
        {
            places.push(place.clone());
        }
        let message = match (names.as_slice(), driven, &rigid) {
            ([one], _, _) => format!("{one} cannot hold: free one of its motions, or remove it"),
            (_, _, Some((at, parts, _))) if parts.len() == 2 => format!(
                "{} work against each other: {} both move with {at}, which is rigid; select \
                 Flexible on its row in the Browser so that its parts move apart",
                list(&names),
                list(parts)
            ),
            (_, _, Some((at, parts, _))) => format!(
                "{} work against each other: {} all move with {at}, which is rigid; select \
                 Flexible on its row in the Browser so that its parts move apart",
                list(&names),
                list(parts)
            ),
            (_, false, None) => format!(
                "{} work against each other and cannot all hold: free a motion of one of \
                 them, or remove one of them",
                list(&names)
            ),
            (_, true, None) => format!(
                "{} cannot all hold at their positions: free a motion of one of them, remove \
                 one of them, or drive only one of them",
                list(&names)
            ),
        };
        crate::notice::said_at(message, detail, places)
    } else {
        let all: BTreeSet<JointId> = mechanism.joints.iter().map(|(_, _, _, id)| *id).collect();
        let (mut names, mut places) = fighting(state, mechanism, all.iter().copied());
        for (name, more) in tying_groups(state, mechanism, component, in_effect, &all) {
            if !names.contains(&name) {
                names.push(name);
            }
            for place in more {
                if !places.contains(&place) {
                    places.push(place);
                }
            }
        }
        let what = if mechanism.joints.iter().any(|(_, row, _, _)| row.is_some()) {
            "the joints and constraints"
        } else {
            "the joints"
        };
        let detail = format!(
            "{what} cannot all hold ({}) from where the occurrences are: their limits or \
             sizes keep them apart",
            list(&names)
        );
        let message = match names.as_slice() {
            [one] => format!(
                "{one} cannot hold from where the occurrences are, as limits or sizes keep it \
                 apart: change a limit or a size, free one of its motions, or remove it"
            ),
            _ => format!(
                "{} cannot all hold from where the occurrences are, as limits or sizes keep \
                 them apart: change a limit or a size, free a motion of one of them, or \
                 remove one of them",
                list(&names)
            ),
        };
        crate::notice::said_at(message, detail, places)
    }
}

/// The rigid groups that tie together the occurrences of a body the
/// solver's `joints` join (mitcad#2016): each group's name and its parts
/// as places, from `component` (through the flexible occurrences the body
/// is under).
fn tying_groups(
    state: &DocState,
    mechanism: &Mechanism,
    component: ComponentUid,
    in_effect: &JointsState,
    joints: &BTreeSet<JointId>,
) -> Vec<(String, Vec<crate::notice::NoticePlace>)> {
    let assembly = &state.assembly;
    let bodies: BTreeSet<BodyId> = mechanism
        .sides
        .iter()
        .filter(|(j, _, _)| joints.contains(j))
        .flat_map(|(_, a, b)| [*a, *b])
        .flatten()
        .collect();
    let mut out: Vec<(String, Vec<crate::notice::NoticePlace>)> = Vec::new();
    for body in bodies {
        let Some((unit, _)) = mechanism.units.get(body.0 as usize) else {
            continue;
        };
        if unit.members.len() < 2 {
            continue;
        }
        let holder = match unit.under.last() {
            None => component,
            Some(o) => match assembly.occurrence(*o) {
                Some(o) => o.component,
                None => continue,
            },
        };
        // The holder's own groups, and those of components above on parts
        // of the unit's chain (mitcad#4009).
        let groups = in_effect
            .groups
            .iter()
            .filter(|(_, c, _)| *c == holder)
            .map(|(uid, _, members)| (uid, members))
            .chain(
                in_effect
                    .flex_groups
                    .iter()
                    .filter(|(_, _, chain, _)| !chain.is_empty() && unit.under.ends_with(chain))
                    .map(|(uid, _, _, members)| (uid, members)),
            );
        for (uid, members) in groups {
            if !members.iter().any(|m| unit.members.contains(m)) {
                continue;
            }
            let Some(entry) = state.features.iter().find(|f| f.uid == *uid) else {
                continue;
            };
            let places = members
                .iter()
                .filter_map(|m| {
                    let mut path = unit.under.clone();
                    path.push(*m);
                    occurrence_place(assembly, component, &path)
                })
                .collect();
            if !out.iter().any(|(name, _)| *name == entry.name) {
                out.push((entry.name.clone(), places));
            }
        }
    }
    out
}

/// The rigid placement of `component` that makes the solver's `joints`
/// work against each other (mitcad#4701): their sides lie on different
/// parts of one occurrence placed in `component` that Flexible would let
/// move apart ([`flexible_would_free`], taken across the joints' sides as
/// it is for one joint's two), so that the joints act on its one body.
/// Its name, the names of those parts (in the order the joints have them)
/// and its place; None when no such placement ties the joints' sides.
///
/// A Rigid Group's own solve ([`hold_group`]) never gives it: a member
/// picked inside a rigid placement joins nothing ([`rigid_group_members`],
/// mitcad#4012), so its rows' sides are never parts of one.
fn rigid_placement_between(
    state: &DocState,
    mechanism: &Mechanism,
    component: ComponentUid,
    in_effect: &JointsState,
    joints: &BTreeSet<JointId>,
) -> Option<(String, Vec<String>, Option<crate::notice::NoticePlace>)> {
    let assembly = &state.assembly;
    let sides: Vec<&[OccurrenceUid]> = mechanism
        .paths
        .iter()
        .filter(|(j, _, _)| joints.contains(j))
        .flat_map(|(_, a, b)| [a.as_slice(), b.as_slice()])
        .filter(|path| path.len() > 1)
        .collect();
    let freed = |side: &[OccurrenceUid]| {
        sides
            .iter()
            .any(|other| flexible_would_free(assembly, in_effect, component, side, other))
    };
    let placed = sides.iter().find(|side| freed(side))?[0];
    let mut parts: Vec<OccurrenceUid> = Vec::new();
    for side in sides.iter().filter(|side| side[0] == placed && freed(side)) {
        if !parts.contains(&side[1]) {
            parts.push(side[1]);
        }
    }
    Some((
        assembly.occurrence_name(placed),
        parts
            .iter()
            .map(|part| assembly.occurrence_name(*part))
            .collect(),
        occurrence_place(assembly, component, &[placed]),
    ))
}

fn freedom(m: Motion) -> Freedom {
    match m {
        Motion::Tx => Freedom::Tx,
        Motion::Ty => Freedom::Ty,
        Motion::Tz => Freedom::Tz,
        Motion::Rx => Freedom::Rx,
        Motion::Ry => Freedom::Ry,
        Motion::Rz => Freedom::Rz,
    }
}

fn motion_of(f: Freedom) -> Motion {
    match f {
        Freedom::Tx => Motion::Tx,
        Freedom::Ty => Motion::Ty,
        Freedom::Tz => Motion::Tz,
        Freedom::Rx => Motion::Rx,
        Freedom::Ry => Motion::Ry,
        Freedom::Rz => Motion::Rz,
    }
}

fn pose(t: &Transform) -> Pose {
    Pose {
        rotation: t.linear,
        translation: t.translation,
    }
}

fn transform(p: &Pose) -> Transform {
    Transform {
        linear: p.rotation,
        translation: p.translation,
    }
}

/// A placement a solve moved, a rotation and translation again to
/// rounding (mitcad#1664, mitcad#1666), so that rounding does not pile up
/// solve after solve; one far off is left to the command that would keep
/// it, which refuses.
fn straightened(t: Transform) -> Transform {
    crate::assembly::solved_placement(&t).unwrap_or(t)
}

/// Joints of a component as the joint solver takes them: a body per unit
/// (an occurrence with those its rigid groups join to it), fixed when a
/// member is grounded; a side that is the component's own geometry is the
/// fixed world. Joints within one unit are left out. Units under flexible
/// occurrences (mitcad#1793) are bodies too, fixed only when they hold an
/// occurrence a solve holds.
pub(crate) struct Mechanism {
    pub system: RigidSystem,
    /// Each body's occurrences and whether it is fixed.
    pub units: Vec<(Unit, bool)>,
    /// The solver's joints and constraint rows: their features, rows and
    /// the flexible occurrences they are brought in through.
    pub joints: Vec<MechanismJoint>,
    /// The bodies each solver's joint or constraint row joins.
    pub sides: Vec<(JointId, Option<BodyId>, Option<BodyId>)>,
    /// Units fixed as if grounded besides the grounded ones: a joint
    /// solve's held ones ([`index::held_units`], mitcad#3001) and those a
    /// solve of the new rows' own sides keeps ([`solve_own_sides`]).
    held: HeldUnits,
    kept: BTreeSet<Unit>,
    /// Each unit's place in `units`, the units of each occurrence and the
    /// joints of each feature, ascending (mitcad#7018).
    unit_at: BTreeMap<Unit, usize>,
    units_of: BTreeMap<OccurrenceUid, Vec<usize>>,
    joints_of: BTreeMap<FeatureUid, Vec<usize>>,
    /// The paths from the component of the sides of each solver's joint
    /// or constraint row in `sides` (mitcad#4701: which parts of a rigid
    /// placement they are on, [`rigid_placement_between`]).
    paths: Vec<(JointId, Vec<OccurrenceUid>, Vec<OccurrenceUid>)>,
}

/// A joint or constraint row of a [`Mechanism`]: its feature, its row, the
/// chain of flexible occurrences it is brought in through (empty: the
/// component's own) and the solver's joint.
pub(crate) type MechanismJoint = (FeatureUid, Option<usize>, Vec<OccurrenceUid>, JointId);

impl Mechanism {
    /// With `all_units`, every top-level occurrence of the component is a
    /// body, also those without joints, and every unit under its flexible
    /// occurrences. The units that hold an occurrence of `hold` (a chain
    /// of flexible occurrences from the component, [`solve_in`]) are fixed
    /// as if grounded.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        assembly: &Assembly,
        state: &JointsState,
        component: ComponentUid,
        joints: &[&ActiveJoint],
        links: &[&crate::motion_links::ActiveLink],
        placements: &BTreeMap<OccurrenceUid, Transform>,
        flexed: &Flexed,
        all_units: bool,
        hold: &[OccurrenceUid],
    ) -> Result<Self, String> {
        Self::build(
            assembly,
            state,
            component,
            (joints, links),
            placements,
            flexed,
            all_units,
            (hold, HeldUnits::default(), BTreeSet::new()),
        )
    }

    /// A joint solve's mechanism ([`solve_in`]): `new` without all units,
    /// the `held` units ([`index::held_units`]) and the `kept` ones fixed as
    /// if grounded too.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn holding(
        assembly: &Assembly,
        state: &JointsState,
        component: ComponentUid,
        joints: &[&ActiveJoint],
        links: &[&crate::motion_links::ActiveLink],
        placements: &BTreeMap<OccurrenceUid, Transform>,
        flexed: &Flexed,
        (hold, held, kept): (&[OccurrenceUid], &HeldUnits, BTreeSet<Unit>),
    ) -> Result<Self, String> {
        Self::build(
            assembly,
            state,
            component,
            (joints, links),
            placements,
            flexed,
            false,
            (hold, Arc::clone(held), kept),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        assembly: &Assembly,
        state: &JointsState,
        component: ComponentUid,
        (joints, links): (&[&ActiveJoint], &[&crate::motion_links::ActiveLink]),
        placements: &BTreeMap<OccurrenceUid, Transform>,
        flexed: &Flexed,
        all_units: bool,
        (hold, held, kept): (&[OccurrenceUid], HeldUnits, BTreeSet<Unit>),
    ) -> Result<Self, String> {
        state.index.work.visited(joints.len());
        let mut mechanism = Mechanism {
            system: RigidSystem::new(),
            units: Vec::new(),
            joints: Vec::new(),
            sides: Vec::new(),
            held,
            kept,
            unit_at: BTreeMap::new(),
            units_of: BTreeMap::new(),
            joints_of: BTreeMap::new(),
            paths: Vec::new(),
        };
        if all_units {
            for o in assembly.children(component) {
                if o.pattern.is_some() && !placements.contains_key(&o.uid) {
                    continue;
                }
                let unit = Unit {
                    under: Vec::new(),
                    members: group_of(state, component, o.uid),
                };
                mechanism.body(assembly, unit, hold);
            }
            for unit in flex_units(assembly, state, component) {
                mechanism.body(assembly, unit, hold);
            }
        }
        for joint in joints {
            let side = |m: &mut Mechanism, path: &[OccurrenceUid]| {
                unit_of(assembly, state, component, path).map(|u| m.body(assembly, u, hold))
            };
            let (a, b) = (
                side(&mut mechanism, &joint.a),
                side(&mut mechanism, &joint.b),
            );
            if a == b {
                continue;
            }
            let (fa, fb) = joint.frames(placements, flexed);
            if let Some(parts) = &joint.parts {
                let mut c = constraints::rigid_constraint(&fa, &fb, parts, joint.motions.first());
                (c.a, c.b) = (a, b);
                let id = mechanism
                    .system
                    .add_constraint(c)
                    .map_err(|e| e.to_string())?;
                mechanism.add_joint((joint.uid, joint.row, joint.under.clone(), id));
                mechanism.sides.push((id, a, b));
                mechanism.paths.push((id, joint.a.clone(), joint.b.clone()));
                continue;
            }
            let id = mechanism
                .system
                .add_joint(RigidJoint {
                    a,
                    frame_a: pose(&fa),
                    b,
                    frame_b: pose(&fb),
                    motions: joint
                        .motions
                        .iter()
                        .map(|s| JointMotion {
                            freedom: freedom(s.motion),
                            min: s.min,
                            max: s.max,
                            target: s.target,
                        })
                        .collect(),
                    alignment: pose(&joint.alignment),
                })
                .map_err(|e| e.to_string())?;
            // Where a new or dragged joint's free motions are (mitcad#1745).
            for s in &joint.motions {
                if let Some(v) = s.start {
                    mechanism
                        .system
                        .set_start(id, freedom(s.motion), v)
                        .map_err(|e| e.to_string())?;
                }
            }
            mechanism.add_joint((joint.uid, None, joint.under.clone(), id));
            mechanism.sides.push((id, a, b));
            mechanism.paths.push((id, joint.a.clone(), joint.b.clone()));
        }
        // Motion links (mitcad#466) between joints of the mechanism; a link
        // whose joint is left out (its sides move together) couples
        // nothing here.
        for link in links {
            let (Some(a), Some(b)) = (
                mechanism.joint_of(link.a.0, &link.a_in),
                mechanism.joint_of(link.b.0, &link.b_in),
            ) else {
                continue;
            };
            let id = mechanism
                .system
                .add_coupling(mitcad_solver::RigidCoupling {
                    driver: (a, freedom(link.a.1)),
                    follower: (b, freedom(link.b.1)),
                    relation: link.relation.clone(),
                })
                .map_err(|e| e.to_string())?;
            mechanism.add_joint((link.uid, None, link.under.clone(), id));
        }
        Ok(mechanism)
    }

    /// The solver's joint of a joint feature (brought in through the
    /// flexible occurrences `under`), when it is in the mechanism.
    pub(crate) fn joint_of(&self, joint: FeatureUid, under: &[OccurrenceUid]) -> Option<JointId> {
        self.joints_of
            .get(&joint)?
            .iter()
            .map(|&k| &self.joints[k])
            .find(|(_, row, by, _)| row.is_none() && by.as_slice() == under)
            .map(|(_, _, _, id)| *id)
    }

    fn add_joint(&mut self, joint: MechanismJoint) {
        let at = self.joints.len();
        self.joints_of.entry(joint.0).or_default().push(at);
        self.joints.push(joint);
    }

    /// The body of a unit, added when new.
    fn body(&mut self, assembly: &Assembly, unit: Unit, hold: &[OccurrenceUid]) -> BodyId {
        if let Some(&i) = self.unit_at.get(&unit) {
            return BodyId(i as u32);
        }
        let fixed = unit_fixed(assembly, &unit, hold)
            || self.held.contains(&unit)
            || self.kept.contains(&unit);
        let i = self.units.len();
        for member in &unit.members {
            self.units_of.entry(*member).or_default().push(i);
        }
        self.unit_at.insert(unit.clone(), i);
        self.units.push((unit, fixed));
        self.system.add_body(fixed)
    }

    /// The body of a top-level occurrence's unit (`under` empty), or,
    /// `under` a chain of flexible occurrences, of the unit of an
    /// occurrence placed in the last one.
    pub(crate) fn body_of(
        &self,
        under: &[OccurrenceUid],
        occurrence: OccurrenceUid,
    ) -> Option<BodyId> {
        self.units_of
            .get(&occurrence)?
            .iter()
            .find(|&&i| self.units[i].0.under.as_slice() == under)
            .map(|&i| BodyId(i as u32))
    }

    pub(crate) fn feature(&self, joint: JointId) -> FeatureUid {
        self.relation(joint).0
    }

    /// The feature of a solver's joint, and its row for a constraint row.
    pub(crate) fn relation(&self, joint: JointId) -> (FeatureUid, Option<usize>) {
        self.joints
            .iter()
            .find(|(_, _, _, j)| *j == joint)
            .map(|(uid, row, _, _)| (*uid, *row))
            .expect("a joint of the mechanism")
    }

    /// The placements of the occurrences the solve moved, and of those
    /// inside flexible occurrences that moved (mitcad#1793; nested ones,
    /// mitcad#1805), each in its innermost flexible occurrence's component,
    /// where that occurrence is after the solve.
    pub(crate) fn changes(
        &self,
        placements: &BTreeMap<OccurrenceUid, Transform>,
        flexed: &Flexed,
    ) -> (Vec<PlacementChange>, Vec<FlexedChange>) {
        let motion_of = |b: usize| self.body_motion(b);
        let straight = straightened;
        let mut changes = Vec::new();
        for (b, (unit, _)) in self.units.iter().enumerate() {
            if !unit.under.is_empty() {
                continue;
            }
            let Some(motion) = motion_of(b) else {
                continue;
            };
            for o in &unit.members {
                let current = placements.get(o).copied().unwrap_or(Transform::IDENTITY);
                changes.push(PlacementChange::Set(*o, straight(motion.after(&current))));
            }
        }
        // Where a path from the component is after the solve, when it
        // moved: with the deepest unit along it that is a body (what is
        // below it rides on it); None when that one stayed, or none is.
        let moved_world = |path: &[OccurrenceUid]| -> Option<Transform> {
            for n in (1..=path.len()).rev() {
                if let Some(body) = self.body_of(&path[..n - 1], path[n - 1]) {
                    let motion = motion_of(body.0 as usize)?;
                    return Some(motion.after(&path_placement(placements, flexed, path)));
                }
            }
            None
        };
        // An occurrence inside flexible ones: where its unit's motion puts
        // it, seen from where the flexible occurrences it is in are now.
        let mut inner = Vec::new();
        for (b, (unit, _)) in self.units.iter().enumerate() {
            if unit.under.is_empty() {
                continue;
            }
            let outer_now = moved_world(&unit.under);
            let motion = motion_of(b);
            if motion.is_none() && outer_now.is_none() {
                continue;
            }
            let outer = path_placement(placements, flexed, &unit.under);
            let back = inverse(&outer_now.unwrap_or(outer));
            for o in &unit.members {
                let current = step_placement(placements, flexed, &unit.under, *o);
                let world = outer.after(&current);
                let world = motion.map_or(world, |m| m.after(&world));
                inner.push(((unit.under.clone(), *o), straight(back.after(&world))));
            }
        }
        (changes, inner)
    }

    /// How a body moved in the solve or drag, None when it stayed.
    fn body_motion(&self, b: usize) -> Option<Transform> {
        let motion = self.system.body_pose(BodyId(b as u32));
        let (distance, turn) = motion.distance(&Pose::IDENTITY);
        (distance > 1e-12 || turn > 1e-12).then(|| transform(&motion))
    }

    /// The placements of top-level occurrences left out of the solve that
    /// follow the unit `on` (its chain of flexible occurrences and a
    /// member; None: something fixed) as its body moved (mitcad#2199):
    /// none when it stayed.
    pub(crate) fn carried(
        &self,
        on: Option<&(Vec<OccurrenceUid>, OccurrenceUid)>,
        riders: &[OccurrenceUid],
        placements: &BTreeMap<OccurrenceUid, Transform>,
    ) -> Vec<PlacementChange> {
        let Some(motion) = on
            .and_then(|(under, o)| self.body_of(under, *o))
            .and_then(|b| self.body_motion(b.0 as usize))
        else {
            return Vec::new();
        };
        riders
            .iter()
            .map(|o| {
                let current = placements.get(o).copied().unwrap_or(Transform::IDENTITY);
                PlacementChange::Set(*o, straightened(motion.after(&current)))
            })
            .collect()
    }

    /// Each joint's values after a solve or drag (constraint rows have
    /// none to drive), the component's own joints'.
    pub(crate) fn values(
        &self,
        active: &[&ActiveJoint],
    ) -> BTreeMap<FeatureUid, BTreeMap<Motion, f64>> {
        let mut own: BTreeMap<FeatureUid, &ActiveJoint> = BTreeMap::new();
        for joint in active.iter().filter(|j| j.under.is_empty()) {
            own.entry(joint.uid).or_insert(joint);
        }
        self.joints
            .iter()
            .filter(|(_, row, under, _)| row.is_none() && under.is_empty())
            .filter_map(|(uid, _, _, id)| Some((*uid, self.joint_values(own.get(uid)?, *id))))
            .collect()
    }

    /// The values of the joints brought into flexible occurrences
    /// (mitcad#1793) after a solve or drag: per occurrence (the outermost
    /// of the chain they are brought in through, mitcad#1805), per joint.
    pub(crate) fn flex_values(&self, active: &[&ActiveJoint]) -> FlexValues {
        let mut out = FlexValues::new();
        let mut inner: BTreeMap<(FeatureUid, &[OccurrenceUid]), &ActiveJoint> = BTreeMap::new();
        for joint in active.iter().filter(|j| j.row.is_none()) {
            inner
                .entry((joint.uid, joint.under.as_slice()))
                .or_insert(joint);
        }
        for (uid, row, under, id) in &self.joints {
            let (None, Some(outer)) = (row, under.first()) else {
                continue;
            };
            let Some(joint) = inner.get(&(*uid, under.as_slice())) else {
                continue;
            };
            out.entry(*outer)
                .or_default()
                .insert(*uid, self.joint_values(joint, *id));
        }
        out
    }

    fn joint_values(&self, joint: &ActiveJoint, id: JointId) -> BTreeMap<Motion, f64> {
        joint
            .motions
            .iter()
            .zip(self.system.joint_values(id))
            .map(|(s, v)| (s.motion, *v))
            .collect()
    }
}

/// The motion links in effect in a component (mitcad#466).
pub(crate) fn links_of(
    joints: &JointsState,
    component: ComponentUid,
) -> Vec<&crate::motion_links::ActiveLink> {
    joints
        .links
        .iter()
        .filter(|l| l.component == component)
        .collect()
}

/// The occurrence and those rigid groups of `component` in effect join it
/// to.
pub(crate) fn group_of(
    joints: &JointsState,
    component: ComponentUid,
    occurrence: OccurrenceUid,
) -> BTreeSet<OccurrenceUid> {
    index::grouped(joints, &[], component, occurrence)
}

/// The occurrence and those the rigid groups of `component` among `groups`
/// join it to.
fn group_among(
    groups: &[(FeatureUid, ComponentUid, Vec<OccurrenceUid>)],
    component: ComponentUid,
    occurrence: OccurrenceUid,
) -> BTreeSet<OccurrenceUid> {
    let mut members = BTreeSet::from([occurrence]);
    loop {
        let before = members.len();
        for (_, c, group) in groups {
            if *c == component && group.iter().any(|o| members.contains(o)) {
                members.extend(group.iter().copied());
            }
        }
        if members.len() == before {
            return members;
        }
    }
}

/// The occurrence placed in `component`, seen through `within` (a chain of
/// flexible occurrences from a solve's component, the last of them
/// placing `component`), with those rigid groups join it to there:
/// `component`'s own ([`group_of`]) and the groups of components above
/// whose members are parts of the end of that chain (mitcad#4009,
/// [`FlexGroup`]: its chain is the end of `within`), each for that chain
/// alone.
pub(crate) fn group_within(
    joints: &JointsState,
    within: &[OccurrenceUid],
    component: ComponentUid,
    occurrence: OccurrenceUid,
) -> BTreeSet<OccurrenceUid> {
    index::grouped(joints, within, component, occurrence)
}

/// A rigid group's members from picked occurrence paths (from its
/// component, none empty), as Rigid Group makes them (mitcad#4009): each
/// pick goes down through the Flexible placements it lies in, and its
/// member is the occurrence it reaches in the component the last of them
/// places (the occurrence placed in the group's component when it lies in
/// none; a rigid sub-assembly moves whole). Each pick keeps its own path
/// (mitcad#4012): picks that lie apart (one placed in the component, one
/// in a Flexible placement, or in two of them) give members at different
/// levels, which the group holds together. Two picks in one occurrence
/// give one member.
pub fn rigid_group_members(
    assembly: &Assembly,
    picks: &[Vec<OccurrenceUid>],
) -> Vec<OccurrencePath> {
    // How far a pick goes through Flexible placements: the length of its
    // chain (each one Flexible, the pick going on below it).
    let depth = |pick: &[OccurrenceUid]| {
        pick.iter()
            .take(pick.len().saturating_sub(1))
            .take_while(|o| {
                assembly
                    .occurrence(**o)
                    .is_some_and(|o| o.flexible.is_some())
            })
            .count()
    };
    let mut members: Vec<OccurrencePath> = Vec::new();
    for pick in picks {
        let Some(member) = pick.get(..=depth(pick)) else {
            continue;
        };
        let member = OccurrencePath(member.to_vec());
        if !members.contains(&member) {
            members.push(member);
        }
    }
    members
}

/// A feature's placement changes with its rigid groups: a move of an
/// occurrence moves the occurrences its groups join to it by the same
/// motion (once each). A group across levels of the component
/// (`levels`, mitcad#4012) one of whose members' paths starts at a moved
/// occurrence moves its members placed in the component the same way
/// (mitcad#4036); its members inside Flexible placements follow by
/// [`carry_levels`].
pub(crate) fn with_groups(
    groups: &[(FeatureUid, ComponentUid, Vec<OccurrenceUid>)],
    levels: &[LevelGroup],
    component: ComponentUid,
    changes: &[PlacementChange],
) -> Vec<PlacementChange> {
    let mut seen: BTreeSet<OccurrenceUid> = changes
        .iter()
        .map(|c| match c {
            PlacementChange::Move(o, _) | PlacementChange::Set(o, _) => *o,
        })
        .collect();
    let mut out = changes.to_vec();
    // The moves added reach further groups across levels.
    let mut i = 0;
    while i < out.len() {
        if let PlacementChange::Move(o, by) = &out[i] {
            let (o, by) = (*o, *by);
            let mut reached = group_among(groups, component, o);
            for (_, c, members) in levels {
                if *c != component || !members.iter().any(|p| p.0.first() == Some(&o)) {
                    continue;
                }
                for member in members {
                    if let [m] = member.0.as_slice() {
                        reached.extend(group_among(groups, component, *m));
                    }
                }
            }
            for member in reached {
                if seen.insert(member) {
                    out.push(PlacementChange::Move(member, by));
                }
            }
        }
        i += 1;
    }
    out
}

/// Where each member of the groups across levels in effect
/// ([`JointsState::level_groups`]) is, in its group's component's
/// coordinates: before a Move, for [`carry_levels`].
pub(crate) fn level_members_at(
    joints: &JointsState,
    placements: &BTreeMap<OccurrenceUid, Transform>,
) -> Vec<Vec<Transform>> {
    joints
        .level_groups
        .iter()
        .map(|(_, _, members)| {
            members
                .iter()
                .map(|p| path_placement(placements, &joints.flexed, &p.0))
                .collect()
        })
        .collect()
}

/// Whether two placements are the same to rounding.
fn same_at(a: &Transform, b: &Transform) -> bool {
    let scale = a
        .translation
        .iter()
        .chain(&b.translation)
        .fold(1.0_f64, |m, v| m.max(v.abs()));
    (0..3).all(|r| (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() <= 1e-9))
        && (0..3).all(|i| (a.translation[i] - b.translation[i]).abs() <= 1e-9 * scale)
}

/// A Move feature's motions carried across the levels of the rigid groups
/// in effect (mitcad#4036, [`JointsState::level_groups`]): where a Move
/// moved some members of such a group (`before`, [`level_members_at`],
/// against where they are now) and left others, those others move by the
/// same motion in the group's component. A member placed in the component
/// moves its own placement there (a grounded one refuses, as a rigid
/// group's member does); a part of a Flexible placement moves for that
/// placement alone (its placement in [`JointsState::flexed`]), its motion
/// kept in [`JointsState::free_moves`] as a Move of it is (mitcad#2025),
/// so that a drag keeps it where it is before the Move. So a Move of the
/// bracket of the root moves the part of Switch:1 the group holds it to,
/// and a Move of the Switch's own that moves that part (or a Move of the
/// root that moves Switch:1) moves the bracket. Members carried in one
/// group carry those of the others they are in. Nothing changes when the
/// Move refuses.
pub(crate) fn carry_levels(
    assembly: &Assembly,
    joints: &mut JointsState,
    placements: &mut BTreeMap<OccurrenceUid, Transform>,
    before: &[Vec<Transform>],
) -> Result<(), String> {
    if joints.level_groups.is_empty() {
        return Ok(());
    }
    let groups = joints.level_groups.clone();
    let mut at = placements.clone();
    let mut flexed = joints.flexed.clone();
    let mut free_moves = joints.free_moves.clone();
    let mut carried_any = false;
    // Each round may reach one more group through the members it carries.
    for _ in 0..=groups.len() {
        let mut carried = false;
        for ((_, _, members), was) in groups.iter().zip(before) {
            if members.len() != was.len() {
                continue;
            }
            let now: Vec<Transform> = members
                .iter()
                .map(|p| path_placement(&at, &flexed, &p.0))
                .collect();
            let moved: Vec<bool> = now.iter().zip(was).map(|(n, w)| !same_at(n, w)).collect();
            let Some(first) = moved.iter().position(|m| *m) else {
                continue;
            };
            if moved.iter().all(|m| *m) {
                continue;
            }
            // The motion of the first member moved, in the component.
            let by = now[first].after(&inverse(&was[first]));
            for (member, moved) in members.iter().zip(&moved) {
                if *moved {
                    continue;
                }
                match member.0.split_last() {
                    None => {}
                    Some((o, [])) => {
                        let Some(placed) = assembly.occurrence(*o) else {
                            continue;
                        };
                        if placed.grounded {
                            return Err(format!("{} is grounded", assembly.occurrence_name(*o)));
                        }
                        let current = at.get(o).copied().unwrap_or(placed.transform);
                        at.insert(*o, by.after(&current));
                    }
                    Some((part, chain)) => {
                        let Some(placed) = assembly.occurrence(*part) else {
                            continue;
                        };
                        if placed.grounded {
                            return Err(format!("{} is grounded", assembly.occurrence_name(*part)));
                        }
                        // The motion in the coordinates of the component the
                        // chain's last placement places.
                        let chain_at = path_placement(&at, &flexed, chain);
                        let inside = inverse(&chain_at).after(&by).after(&chain_at);
                        let current = step_placement(&at, &flexed, chain, *part);
                        flexed.insert((chain.to_vec(), *part), inside.after(&current));
                        let moves = free_moves.get(part).copied().unwrap_or(Transform::IDENTITY);
                        free_moves.insert(*part, inside.after(&moves));
                    }
                }
                carried = true;
            }
        }
        if !carried {
            break;
        }
        carried_any = true;
    }
    if carried_any {
        *placements = at;
        joints.flexed = flexed;
        joints.free_moves = free_moves;
    }
    Ok(())
}

/// Where an occurrence of `component` (a path in it) is in the design, as
/// a notice's place: its path of uids from the root, through the
/// component's first placement.
pub(crate) fn occurrence_place(
    assembly: &Assembly,
    component: ComponentUid,
    path: &[OccurrenceUid],
) -> Option<crate::notice::NoticePlace> {
    let mut full = assembly.paths_to(component).into_iter().next()?;
    full.extend_from_slice(path);
    (!full.is_empty()).then(|| {
        crate::notice::NoticePlace::occurrence(
            full.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("/"),
        )
    })
}

/// Warnings of a joint that placed `moved` (mitcad#1745): an occurrence a
/// move or a captured position later in the timeline places again does
/// not stay where the joint puts it. In words with component names (the
/// feature's name for agents), the occurrence painted.
fn placed_again(state: &DocState, entry: &FeatureEntry, moved: &[OccurrenceUid]) -> Vec<String> {
    let assembly = &state.assembly;
    let Some(at) = state.features.iter().position(|f| f.uid == entry.uid) else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    for o in moved {
        let later = state.features[at + 1..]
            .iter()
            .filter(|f| !f.suppressed)
            .find_map(|f| match &f.def {
                FeatureDef::MoveOccurrence(m) if m.occurrences.contains(o) => Some((f, true)),
                FeatureDef::CapturePosition(c)
                    if c.positions.iter().any(|p| p.occurrence == *o) =>
                {
                    Some((f, false))
                }
                _ => None,
            });
        let Some((feature, by_move)) = later else {
            continue;
        };
        let name = assembly.occurrence_name(*o);
        let message = if by_move {
            format!(
                "{name} is placed again by a move later in the timeline, so it does not stay \
                 where this joint puts it"
            )
        } else {
            format!(
                "{name} is placed again by a captured position later in the timeline, so it \
                 does not stay where this joint puts it"
            )
        };
        warnings.push(crate::notice::said_at(
            message,
            format!(
                "{name} is placed again by {} later in the timeline, so it does not stay \
                 where this joint puts it",
                feature.name
            ),
            occurrence_place(assembly, entry.component, &[*o]),
        ));
    }
    warnings
}

/// Names in a sentence: `A`, `A and B`, `A, B and C`.
pub(crate) fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Why both sides of a joint move as one unit (mitcad#1745), in words, and
/// the places of the unit's occurrences: a rigid group joins them, or both
/// are in one occurrence. When that occurrence is a rigid placement that
/// Flexible would free the sides in ([`flexible_would_free`]), it says so
/// (mitcad#4005).
fn one_unit(
    assembly: &Assembly,
    joints: &JointsState,
    component: ComponentUid,
    (path, other): (&[OccurrenceUid], &[OccurrenceUid]),
    unit: &BTreeSet<OccurrenceUid>,
) -> (String, Vec<crate::notice::NoticePlace>) {
    let places = unit
        .iter()
        .filter_map(|o| occurrence_place(assembly, component, &[*o]))
        .collect();
    if unit.len() == 1 && flexible_would_free(assembly, joints, component, path, other) {
        let at = path
            .first()
            .map(|o| assembly.occurrence_name(*o))
            .unwrap_or_default();
        return (
            format!(
                "both sides move as one (both are in {at}, which is rigid; select Flexible on \
                 its row in the Browser so that its parts move apart)"
            ),
            places,
        );
    }
    let why = if unit.len() > 1 {
        let members: Vec<String> = unit.iter().map(|o| assembly.occurrence_name(*o)).collect();
        format!(
            "both sides move as one (a rigid group joins {})",
            listed(&members)
        )
    } else {
        let at = path
            .first()
            .map(|o| assembly.occurrence_name(*o))
            .unwrap_or_default();
        format!("both sides move as one (both are in {at})")
    };
    (why, places)
}

/// Whether the two sides `a` and `b` of a joint of `component` (paths from
/// it) lie on different parts of one rigid occurrence placed in it, which
/// this design can make Flexible, and Flexible would let them move apart
/// (mitcad#4005): the parts are in no one rigid group of its component and
/// not both grounded there.
fn flexible_would_free(
    assembly: &Assembly,
    joints: &JointsState,
    component: ComponentUid,
    a: &[OccurrenceUid],
    b: &[OccurrenceUid],
) -> bool {
    let (Some(&o), Some(&x), Some(&y)) = (a.first(), a.get(1), b.get(1)) else {
        return false;
    };
    if b.first() != Some(&o) || x == y {
        return false;
    }
    let Some(placed) = assembly.occurrence(o) else {
        return false;
    };
    // A component this design changes: not a linked design, nor a part of
    // one, nor the assembly around a design edited in place.
    let changeable = component == ComponentUid::ROOT
        || (assembly
            .component(component)
            .is_some_and(|c| c.link.is_none() && !c.in_place)
            && assembly.linked_in(component).is_none());
    if placed.flexible.is_some() || placed.parent != component || !changeable {
        return false;
    }
    let inside = placed.component;
    let ux = group_of(joints, inside, x);
    if ux.contains(&y) {
        return false;
    }
    let uy = group_of(joints, inside, y);
    let fixed = |u: &BTreeSet<OccurrenceUid>| {
        u.iter()
            .any(|m| assembly.occurrence(*m).is_some_and(stays_in_solve))
    };
    !(fixed(&ux) && fixed(&uy))
}

/// Why neither side of `joint` can move ([`held_side`]), side a's reason
/// first; None when one can. The side with fewer joints on it is asked
/// first: a new occurrence's has none, and what holds the other, maybe at
/// the end of a long chain of joints, is then not looked for.
fn held_sides(
    state: &DocState,
    joints: &JointsState,
    component: ComponentUid,
    joint: &ActiveJoint,
) -> Option<[(String, Vec<crate::notice::NoticePlace>); 2]> {
    let count = |path: &[OccurrenceUid]| joints.index.count_on(component, path);
    let held = |path: &[OccurrenceUid]| held_side(state, joints, component, path, joint.uid);
    if count(&joint.b) < count(&joint.a) {
        let b = held(&joint.b)?;
        Some([held(&joint.a)?, b])
    } else {
        Some([held(&joint.a)?, held(&joint.b)?])
    }
}

/// Why a side of joint `joint` cannot move (mitcad#1745), in words with
/// component names only, and the places of what holds it; None when it can
/// move. A side is held when it is the component's own geometry, when its
/// unit has a grounded member or a pattern's copy (mitcad#3594; itself, or
/// one a rigid group joins to it),
/// or when the joints before it that let nothing move (rigid ones, or all
/// of whose motions are driven) join it to such a unit.
fn held_side(
    state: &DocState,
    joints: &JointsState,
    component: ComponentUid,
    path: &[OccurrenceUid],
    joint: FeatureUid,
) -> Option<(String, Vec<crate::notice::NoticePlace>)> {
    let assembly = &state.assembly;
    let place = |o: OccurrenceUid| occurrence_place(assembly, component, &[o]);
    let Some(first) = path.first().copied() else {
        return Some((
            format!(
                "an origin on {}'s own geometry does not move",
                assembly.name(component)
            ),
            Vec::new(),
        ));
    };
    // Inside a flexible occurrence whose joints move it (mitcad#1793;
    // nested ones, mitcad#1805).
    if (1..path.len()).any(|k| flex_unit(assembly, joints, &path[..k], path[k]).is_some()) {
        return None;
    }
    let name = assembly.occurrence_name(first);
    let grounded = |o: &OccurrenceUid| assembly.occurrence(*o).is_some_and(|o| o.grounded);
    // A pattern's copy stays as its pattern places it (mitcad#3594).
    let copy = |o: &OccurrenceUid| assembly.occurrence(*o).is_some_and(|o| o.pattern.is_some());
    // A unit's reason, when one of its members is grounded or a copy.
    let unit_held = |o: OccurrenceUid| -> Option<(String, Vec<crate::notice::NoticePlace>)> {
        let unit = group_of(joints, component, o);
        let mut held: Vec<OccurrenceUid> = unit.iter().copied().filter(grounded).collect();
        let by_pattern = held.is_empty();
        if by_pattern {
            held = unit.iter().copied().filter(copy).collect();
        }
        if held.is_empty() {
            return None;
        }
        let who = assembly.occurrence_name(o);
        if held.contains(&o) {
            let why = if by_pattern {
                format!("{who} is a copy that its pattern places")
            } else {
                format!("{who} is grounded")
            };
            return Some((why, place(o).into_iter().collect()));
        }
        let names: Vec<String> = held.iter().map(|h| assembly.occurrence_name(*h)).collect();
        let places = std::iter::once(o)
            .chain(held.iter().copied())
            .filter_map(place)
            .collect();
        let why = match (by_pattern, held.len() == 1) {
            (false, true) => format!(
                "{who} is in a rigid group with {}, which is grounded",
                listed(&names)
            ),
            (false, false) => format!(
                "{who} is in a rigid group with {}, which are grounded",
                listed(&names)
            ),
            (true, true) => format!(
                "{who} is in a rigid group with {}, a copy that its pattern places",
                listed(&names)
            ),
            (true, false) => format!(
                "{who} is in a rigid group with {}, copies that their patterns place",
                listed(&names)
            ),
        };
        Some((why, places))
    };
    if let Some(found) = unit_held(first) {
        return Some(found);
    }
    // Joined to a held unit by joints before this one that let nothing
    // move: a search outward from this side's unit, over the joints on each
    // unit reached.
    let still = |j: &ActiveJoint| {
        j.uid != joint
            && j.row.is_none()
            && j.motions.iter().all(|m| m.target.is_some())
            // A motion link may let a driven motion go.
            && !index::is_coupled(joints, j.uid)
    };
    // Each occurrence reached, by which joint and from which of them.
    let mut reached: Vec<(OccurrenceUid, Option<(usize, &ActiveJoint)>)> = vec![(first, None)];
    let mut seen: BTreeSet<OccurrenceUid> = BTreeSet::from([first]);
    let mut queue: Vec<usize> = vec![0];
    // The joints on the way from this side to `k` and on by `last`.
    let way = |reached: &[(OccurrenceUid, Option<(usize, &ActiveJoint)>)],
               k: usize,
               last: &ActiveJoint| {
        let mut joints = vec![last];
        let mut at = reached[k].1;
        while let Some((from, j)) = at {
            joints.push(j);
            at = reached[from].1;
        }
        joints.reverse();
        driven_by(state, &joints)
    };
    while let Some(k) = queue.pop() {
        let unit = Unit {
            under: Vec::new(),
            members: group_of(joints, component, reached[k].0),
        };
        for i in joints.index.joints_on(component, &unit) {
            let j = &joints.active[i];
            joints.index.work.visited(1);
            if !still(j) {
                continue;
            }
            let (a, b) = (j.a.first().copied(), j.b.first().copied());
            let other = match (a, b) {
                (Some(x), y) if unit.members.contains(&x) => y,
                (x, Some(y)) if unit.members.contains(&y) => x,
                _ => continue,
            };
            let Some(other) = other else {
                // Joined to the component's own geometry.
                let host = assembly.name(component);
                let why = match way(&reached, k, j) {
                    None => format!("{name} is joined rigidly to {host}'s own geometry"),
                    Some(by) => format!(
                        "{name} is held at its driven position by {by} on {host}'s own geometry"
                    ),
                };
                return Some((why, place(first).into_iter().collect()));
            };
            if seen.contains(&other) {
                continue;
            }
            if let Some((_, places)) = unit_held(other) {
                let to = assembly.occurrence_name(other);
                let mut all: Vec<_> = place(first).into_iter().collect();
                all.extend(places);
                let why = match way(&reached, k, j) {
                    None => format!("{name} is joined rigidly to {to}, which cannot move"),
                    Some(by) => format!(
                        "{name} is held at its driven position by {by} on {to}, which cannot move"
                    ),
                };
                return Some((why, all));
            }
            seen.insert(other);
            queue.push(reached.len());
            reached.push((other, Some((k, j))));
        }
    }
    None
}

/// The joints of `path` (that let nothing move, from a side outward) whose
/// motions are driven, by name (`Joint1`, `Joint1 and Joint2`;
/// mitcad#2274): a slider at its position holds its side, but is not
/// rigid. None when all of them are rigid.
fn driven_by(state: &DocState, path: &[&ActiveJoint]) -> Option<String> {
    let mut driven: Vec<String> = Vec::new();
    for j in path.iter().filter(|j| !j.motions.is_empty()) {
        let name = relation_name(state, j.uid, None);
        if !driven.contains(&name) {
            driven.push(name);
        }
    }
    (!driven.is_empty()).then(|| listed(&driven))
}

fn names(assembly: &Assembly, occurrences: &BTreeSet<OccurrenceUid>) -> String {
    occurrences
        .iter()
        .map(|o| assembly.occurrence_name(*o))
        .collect::<Vec<_>>()
        .join(", ")
}

// Dragging.

/// Where a drag puts the occurrences and the joints' values.
#[derive(Debug, Clone, PartialEq)]
pub struct Dragged {
    /// The occurrences that moved and their placements.
    pub placements: Vec<(OccurrenceUid, Transform)>,
    pub values: BTreeMap<FeatureUid, BTreeMap<Motion, f64>>,
    /// The contact of a contact set that stopped the drag short of the
    /// target (mitcad#454).
    pub contact: Option<crate::contact::ContactHit>,
    /// The occurrences inside flexible occurrences that moved
    /// (mitcad#1793): per [`FlexKey`], the placement in the innermost
    /// flexible occurrence's component, for that chain alone.
    pub flexed: Vec<FlexedChange>,
    /// The values of the flexible occurrences' joints: per occurrence, per
    /// joint of its component (and of flexible occurrences nested in it).
    pub flex_values: FlexValues,
    /// Where a drag checked against the contact sets pulled the grabbed
    /// point to (mitcad#3048): the target, or the point short of it where
    /// a contact stopped the drag; the next preview of the same drag, and
    /// its release, sweep on from there. None where nothing was dragged.
    pub reached: Option<Vec3>,
}

/// Pulls `grab` (a point in the parent component's coordinates, moving
/// with the occurrence `path` ends in) toward `target` while the joints of
/// the parent component hold, moving the other occurrences as little as
/// possible. Driven motions follow like free ones, but those of the joints
/// in `held` (mitcad#2088: the joints BUILD placed its parts with), which
/// stay at their values as if their limits were there. An occurrence inside a
/// flexible one (mitcad#1793) that the flexible one's joints move is
/// dragged in the flexible occurrence's parent instead, the points still
/// in its own parent's coordinates; inside flexible occurrences nested in
/// each other (mitcad#1805), in the parent of the outermost one.
///
/// Toward a ray ([`DragTarget::Ray`], mitcad#4053), `grab` goes where the
/// joints let it lie nearest the ray. The answer's `reached` is where
/// `grab` went (in its parent's coordinates).
pub(crate) fn drag(
    assembly: &Assembly,
    joints: &JointsState,
    placements: &BTreeMap<OccurrenceUid, Transform>,
    path: &[OccurrenceUid],
    grab: Vec3,
    target: DragTarget,
    held: &BTreeSet<FeatureUid>,
) -> Result<Dragged, String> {
    let occurrence = *path.last().ok_or("no occurrence to drag")?;
    let (component, within) = drag_component(assembly, joints, path)?;
    let outer = within.map(|within| path_placement(placements, &joints.flexed, within));
    let (under, grab, target) = match (within, &outer) {
        (Some(within), Some(outer)) => (
            within.to_vec(),
            outer.apply_point(grab),
            target.transformed(outer),
        ),
        _ => (Vec::new(), grab, target),
    };
    // A held joint's driven motions keep their values: their limits are
    // pinned there for the drag.
    let pinned: Vec<ActiveJoint> = joints
        .active
        .iter()
        .filter(|j| j.component == component && j.row.is_none() && held.contains(&j.uid))
        .map(|j| {
            let mut j = j.clone();
            for s in &mut j.motions {
                if let Some(value) = s.target {
                    (s.min, s.max) = (Some(value), Some(value));
                }
            }
            j
        })
        .collect();
    let active: Vec<&ActiveJoint> = joints
        .active
        .iter()
        .filter(|j| j.component == component)
        .map(|j| {
            pinned
                .iter()
                .find(|p| p.uid == j.uid && p.row == j.row && p.under == j.under)
                .unwrap_or(j)
        })
        .collect();
    let mut mechanism = Mechanism::new(
        assembly,
        joints,
        component,
        &active,
        &links_of(joints, component),
        placements,
        &joints.flexed,
        true,
        &[],
    )?;
    let body = mechanism
        .body_of(&under, occurrence)
        .ok_or_else(|| format!("{} does not move", assembly.occurrence_name(occurrence)))?;
    if mechanism.units[body.0 as usize].1 {
        let members = &mechanism.units[body.0 as usize].0.members;
        // A pattern's copy, not grounded, stays as its pattern places it
        // (mitcad#3594).
        let by_pattern = !members
            .iter()
            .any(|o| assembly.occurrence(*o).is_some_and(|o| o.grounded))
            && members
                .iter()
                .any(|o| assembly.occurrence(*o).is_some_and(|o| o.pattern.is_some()));
        if by_pattern {
            return Err(format!(
                "{} is placed by its pattern; edit the pattern to move it",
                names(assembly, members)
            ));
        }
        return Err(format!("{} is grounded", names(assembly, members)));
    }
    let before = mechanism.system.body_pose(body);
    let options = RigidOptions::default();
    let result = match target {
        DragTarget::Point(target) => mechanism.system.drag(body, grab, target, &options),
        DragTarget::Ray { origin, direction } => mechanism
            .system
            .drag_to_line(body, grab, origin, direction, &options),
    };
    if !result.is_ok() {
        return Err("the joints do not hold where the occurrences are".to_owned());
    }
    // Where the grabbed point went, in the coordinates it was given in.
    let moved = mechanism.system.body_pose(body).after(&before.inverse());
    let reached = moved.apply_point(grab);
    let reached = match &outer {
        Some(outer) => inverse(outer).apply_point(reached),
        None => reached,
    };
    let (changes, flexed) = mechanism.changes(placements, &joints.flexed);
    let placements = changes
        .into_iter()
        .map(|c| match c {
            PlacementChange::Move(o, t) | PlacementChange::Set(o, t) => (o, t),
        })
        .collect();
    Ok(Dragged {
        placements,
        values: mechanism.values(&active),
        contact: None,
        flexed,
        flex_values: mechanism.flex_values(&active),
        reached: Some(reached),
    })
}

/// Where a drag pulls the grabbed point (mitcad#4053), in the coordinates
/// of the dragged occurrence's parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DragTarget {
    /// Toward a point: as near to it as the joints let it go.
    Point(Vec3),
    /// Toward the pointer's ray (a point of it and a vector along it): to
    /// where the joints let it lie nearest the ray, so that it stays under
    /// the pointer where they let it.
    Ray { origin: Vec3, direction: Vec3 },
}

impl DragTarget {
    /// Whether its numbers are finite, and a ray's direction not zero.
    pub fn is_valid(&self) -> bool {
        match self {
            DragTarget::Point(p) => p.iter().all(|v| v.is_finite()),
            DragTarget::Ray { origin, direction } => {
                origin.iter().chain(direction).all(|v| v.is_finite())
                    && direction.iter().any(|v| *v != 0.0)
            }
        }
    }

    /// The same target in other coordinates.
    pub fn transformed(&self, t: &Transform) -> DragTarget {
        match self {
            DragTarget::Point(p) => DragTarget::Point(t.apply_point(*p)),
            DragTarget::Ray { origin, direction } => DragTarget::Ray {
                origin: t.apply_point(*origin),
                direction: t.apply_vector(*direction),
            },
        }
    }
}

/// The component a drag of the occurrence `path` ends in is solved in
/// ([`drag`]): its parent, or inside flexible occurrences whose joints
/// move it (mitcad#1793), the parent of the outermost one, with the chain
/// of them it is in.
fn drag_component<'p>(
    assembly: &Assembly,
    joints: &JointsState,
    path: &'p [OccurrenceUid],
) -> Result<(ComponentUid, Option<&'p [OccurrenceUid]>), String> {
    let occurrence = *path.last().ok_or("no occurrence to drag")?;
    let o = assembly
        .occurrence(occurrence)
        .ok_or_else(|| format!("occurrence {occurrence} does not exist"))?;
    let inner = path.len() - 1;
    let within = (0..inner)
        .map(|j| &path[j..inner])
        .find(|within| flex_unit(assembly, joints, within, occurrence).is_some());
    let component = match within {
        Some(within) => assembly
            .occurrence(within[0])
            .map_or(ComponentUid::ROOT, |f| f.parent),
        None => o.parent,
    };
    Ok((component, within))
}

/// How far a drag's start or its release may set an occurrence apart from
/// where it is shown before it counts as a jump (mitcad#3345): 0.01 mm,
/// the geometric tolerance of the model's imports, and 1e-5 in the
/// entries of the rotation (0.01 mm at a metre).
const POSE_LINEAR: f64 = 0.01;
const POSE_ANGULAR: f64 = 1e-5;

/// Whether two placements of an occurrence are the same pose to a drag
/// (mitcad#3345): within [`POSE_LINEAR`] and [`POSE_ANGULAR`].
pub(crate) fn same_pose(a: &Transform, b: &Transform) -> bool {
    let rotation =
        (0..3).all(|r| (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() <= POSE_ANGULAR));
    let translation = (0..3).all(|i| (a.translation[i] - b.translation[i]).abs() <= POSE_LINEAR);
    rotation && translation
}

/// Whether a joint or constraint row in effect holds with these
/// placements: a joint has values there, a row holds.
#[doc(hidden)]
pub fn relation_holds(
    joint: &ActiveJoint,
    placements: &BTreeMap<OccurrenceUid, Transform>,
    flexed: &Flexed,
) -> bool {
    match joint.row {
        Some(_) => joint.holds(placements, flexed).0,
        None => joint.values(placements, flexed).is_some(),
    }
}

/// The joints and constraint rows that keep a drag of `path` from starting
/// where the occurrences are shown (mitcad#3345): those a drag holds (of
/// the component it is solved in, [`drag`]) that do not hold with
/// `placements` (the marker's), when a drag that does not pull at all
/// (`grab` to itself) would move occurrences to make them hold. The shown
/// pose is then no pose of the joints, and the first move of a drag would
/// jump to another one (a later constraint that moved a side of an earlier
/// joint off it, two that contradict each other). Empty when every one
/// holds, or when the drag that does not pull moves nothing by more than
/// [`same_pose`] tolerates.
pub(crate) fn drag_start_conflict(
    assembly: &Assembly,
    joints: &JointsState,
    placements: &BTreeMap<OccurrenceUid, Transform>,
    path: &[OccurrenceUid],
    grab: Vec3,
    held: &BTreeSet<FeatureUid>,
) -> Result<Vec<(FeatureUid, Option<usize>)>, String> {
    let (component, _) = drag_component(assembly, joints, path)?;
    let mut loose: Vec<(FeatureUid, Option<usize>)> = Vec::new();
    for joint in joints.active.iter().filter(|j| j.component == component) {
        let relation = (joint.uid, joint.row);
        if !loose.contains(&relation) && !relation_holds(joint, placements, &joints.flexed) {
            loose.push(relation);
        }
    }
    if loose.is_empty() {
        return Ok(loose);
    }
    let still = drag(
        assembly,
        joints,
        placements,
        path,
        grab,
        DragTarget::Point(grab),
        held,
    )?;
    let moved = still.placements.iter().any(|(o, t)| {
        !same_pose(
            &placements.get(o).copied().unwrap_or(Transform::IDENTITY),
            t,
        )
    }) || still.flexed.iter().any(|((chain, o), t)| {
        !same_pose(&step_placement(placements, &joints.flexed, chain, *o), t)
    });
    Ok(if moved { loose } else { Vec::new() })
}

/// Where a joint's motion driven to each of `values` in turn puts the
/// occurrences of the joint's component (Animate Joint's frames,
/// mitcad#1701): the joints of the component solved as a drag solves them,
/// with the motion driven there (held within its limits) and the motions
/// motion links couple to it following, each frame from the one before.
/// Per frame the placements of every occurrence of `placements` (those
/// that moved changed) and the joints' values. Nothing is recomputed: as a
/// drag, the joints of other components and the shapes stay as they are.
/// With `within`, a chain of flexible occurrences (mitcad#1805), the joint
/// as they bring it into the parent of the first (an inner joint of a
/// flexible occurrence, driven for it alone), solved there with them held.
pub(crate) fn poses(
    assembly: &Assembly,
    joints: &JointsState,
    placements: &BTreeMap<OccurrenceUid, Transform>,
    joint: FeatureUid,
    within: &[OccurrenceUid],
    motion: Motion,
    values: &[f64],
) -> Result<Vec<Dragged>, String> {
    let driven = joints
        .active
        .iter()
        .find(|j| j.uid == joint && j.row.is_none() && j.under.as_slice() == within)
        .ok_or_else(|| "the joint is not in effect at the marker".to_owned())?;
    let spec = driven
        .motions
        .iter()
        .find(|s| s.motion == motion)
        .copied()
        .ok_or_else(|| format!("the joint has no free motion {motion}"))?;
    let component = driven.component;
    let links = links_of(joints, component);
    // The motions the links couple to the driven one follow it (as
    // `drive_joint` releases them), each of a joint as the flexible
    // occurrences it is brought in through have it.
    let start: Freed = (joint, within.to_vec(), motion);
    let mut released: BTreeSet<Freed> = BTreeSet::from([start.clone()]);
    let mut queue = vec![start];
    while let Some(at) = queue.pop() {
        for link in &links {
            let a: Freed = (link.a.0, link.a_in.clone(), link.a.1);
            let b: Freed = (link.b.0, link.b_in.clone(), link.b.1);
            let other = if a == at {
                b
            } else if b == at {
                a
            } else {
                continue;
            };
            if released.insert(other.clone()) {
                queue.push(other);
            }
        }
    }
    let mut active: Vec<ActiveJoint> = joints
        .active
        .iter()
        .filter(|j| j.component == component)
        .cloned()
        .collect();
    for j in active.iter_mut().filter(|j| j.row.is_none()) {
        for s in &mut j.motions {
            if released.contains(&(j.uid, j.under.clone(), s.motion)) {
                s.target = None;
            }
        }
    }
    let mut current = placements.clone();
    let mut flexed = joints.flexed.clone();
    let mut out = Vec::with_capacity(values.len());
    for &value in values {
        if !value.is_finite() {
            return Err("the values must be finite".to_owned());
        }
        let mut v = value;
        if let Some(min) = spec.min {
            v = v.max(min);
        }
        if let Some(max) = spec.max {
            v = v.min(max);
        }
        for j in active
            .iter_mut()
            .filter(|j| j.uid == joint && j.row.is_none() && j.under.as_slice() == within)
        {
            for s in j.motions.iter_mut().filter(|s| s.motion == motion) {
                s.target = Some(v);
            }
        }
        let refs: Vec<&ActiveJoint> = active.iter().collect();
        let mut mechanism = Mechanism::new(
            assembly, joints, component, &refs, &links, &current, &flexed, false, within,
        )?;
        let result = mechanism.system.solve(&RigidOptions::default());
        if !result.is_ok() {
            return Err(format!(
                "the joints do not hold with {motion} at {}",
                if motion.is_rotation() {
                    format!("{:.3} deg", v.to_degrees())
                } else {
                    format!("{v:.3} mm")
                }
            ));
        }
        let (changes, inner) = mechanism.changes(&current, &flexed);
        let moved: Vec<(OccurrenceUid, Transform)> = changes
            .into_iter()
            .map(|c| match c {
                PlacementChange::Move(o, t) | PlacementChange::Set(o, t) => (o, t),
            })
            .collect();
        let frame_values = mechanism.values(&refs);
        let frame_flex_values = mechanism.flex_values(&refs);
        current.extend(moved.iter().copied());
        flexed.extend(inner);
        out.push(Dragged {
            placements: current.iter().map(|(o, t)| (*o, *t)).collect(),
            values: frame_values,
            contact: None,
            flexed: flexed.iter().map(|(k, t)| (k.clone(), *t)).collect(),
            flex_values: frame_flex_values,
            reached: None,
        });
    }
    Ok(out)
}

/// A joint's motion as the flexible occurrences it is brought in through
/// have it (mitcad#1805): the joint, the chain (empty: its component's
/// own) and the motion.
type Freed = (FeatureUid, Vec<OccurrenceUid>, Motion);

/// Where `joint`'s `motion` at `value` puts the carriages that move with
/// it (mitcad#2274, `build/follow.rs`): the joints of its component solved
/// from where the occurrences are, that motion driven to the value and the
/// motions of the joints `freed` free, without limits (the caller checks
/// them). The component's own joints' values; None when the joints do not
/// hold so.
pub(crate) fn coupled_values(
    assembly: &Assembly,
    joints: &JointsState,
    placements: &BTreeMap<OccurrenceUid, Transform>,
    joint: FeatureUid,
    motion: Motion,
    value: f64,
    freed: &BTreeSet<FeatureUid>,
) -> Option<BTreeMap<FeatureUid, BTreeMap<Motion, f64>>> {
    let own = |j: &ActiveJoint| j.row.is_none() && j.under.is_empty();
    let component = joints
        .active
        .iter()
        .find(|j| j.uid == joint && own(j))?
        .component;
    let mut active: Vec<ActiveJoint> = joints
        .active
        .iter()
        .filter(|j| j.component == component)
        .cloned()
        .collect();
    for j in active.iter_mut().filter(|j| own(j)) {
        if j.uid == joint {
            for s in j.motions.iter_mut().filter(|s| s.motion == motion) {
                s.target = Some(value);
            }
        } else if freed.contains(&j.uid) {
            for s in &mut j.motions {
                (s.target, s.min, s.max) = (None, None, None);
            }
        }
    }
    let refs: Vec<&ActiveJoint> = active.iter().collect();
    let links = links_of(joints, component);
    let mut mechanism = Mechanism::new(
        assembly,
        joints,
        component,
        &refs,
        &links,
        placements,
        &joints.flexed,
        false,
        &[],
    )
    .ok()?;
    let result = mechanism.system.solve(&RigidOptions::default());
    result.is_ok().then(|| mechanism.values(&refs))
}

// Degrees of freedom.

/// A set of top-level occurrences of a component that move as one (an
/// occurrence alone or a rigid group) and its remaining degrees of
/// freedom.
#[derive(Debug, Clone, PartialEq)]
pub struct DofUnit {
    pub occurrences: Vec<OccurrenceUid>,
    /// The flexible occurrence the occurrences are placed in
    /// (mitcad#1793), after those it is nested in (mitcad#1805), outermost
    /// first; empty for the component's own.
    pub under: Vec<OccurrenceUid>,
    pub grounded: bool,
    /// The motions it can make with the other units held where they are
    /// (the rank of the joint equations); 0 when grounded.
    pub dof: u32,
    /// Whether it moves when the other units may move too (a link of a
    /// four-bar linkage: `dof` 0, but it moves); false when grounded or
    /// when the joints hold it fixed.
    pub mobile: bool,
    /// The joints between it and other units or the component.
    pub joints: Vec<FeatureUid>,
}

/// The degrees of freedom of a component's top-level occurrences.
#[derive(Debug, Clone, PartialEq)]
pub struct DofReport {
    pub component: ComponentUid,
    pub units: Vec<DofUnit>,
    /// The motions all units can make together: six per unit that is not
    /// grounded less the rank of the joint equations (driven values left
    /// out: they say where a motion is, not whether it can move).
    pub total: u32,
    /// Some joints take away motions that others already took
    /// (`redundant`) or contradict them where the occurrences are.
    pub overconstrained: bool,
    /// Joints whose equations repeat earlier joints' (they hold).
    pub redundant: Vec<FeatureUid>,
    /// Joints that contradict earlier ones where the occurrences are.
    pub conflicting: Vec<FeatureUid>,
}

/// The degrees of freedom of `component`'s top-level occurrences from the
/// joints in effect at the marker (those that recomputed; suppressed,
/// failed and rolled back ones do not count), grounding and rigid groups,
/// where the occurrences are. `Document::joint_dof` keeps it with what it
/// reads here (`document/dof_reports.rs`, mitcad#6427): a new input goes
/// there too.
pub(crate) fn dof_report(
    assembly: &Assembly,
    joints: &JointsState,
    placements: &BTreeMap<OccurrenceUid, Transform>,
    component: ComponentUid,
) -> DofReport {
    let active: Vec<&ActiveJoint> = joints
        .active
        .iter()
        .filter(|j| j.component == component)
        .collect();
    let mechanism = match Mechanism::new(
        assembly,
        joints,
        component,
        &active,
        &links_of(joints, component),
        placements,
        &joints.flexed,
        true,
        &[],
    ) {
        Ok(m) => m,
        Err(_) => {
            return DofReport {
                component,
                units: Vec::new(),
                total: 0,
                overconstrained: false,
                redundant: Vec::new(),
                conflicting: Vec::new(),
            };
        }
    };
    let analysis = mechanism.system.analyze();
    // The units each joint's sides are on, found once for all the units
    // (mitcad#6088).
    let sides: Vec<[Option<Unit>; 2]> = active
        .iter()
        .map(|j| [&j.a, &j.b].map(|path| unit_of(assembly, joints, component, path)))
        .collect();
    // The joints with one side on each unit (mitcad#7018: not every joint
    // looked at for each unit).
    let mut on: BTreeMap<&Unit, Vec<usize>> = BTreeMap::new();
    for (i, [a, b]) in sides.iter().enumerate().filter(|(_, [a, b])| a != b) {
        for unit in [a, b].into_iter().flatten() {
            on.entry(unit).or_default().push(i);
        }
    }
    let units = mechanism
        .units
        .iter()
        .enumerate()
        .map(|(b, (unit, grounded))| {
            // A flexible occurrence's own joints move what is inside it,
            // not it (mitcad#1793): those brought in through an occurrence
            // of this unit (nested ones too, mitcad#1805).
            let depth = unit.under.len();
            let own = |j: &ActiveJoint| {
                j.under.len() > depth
                    && j.under[..depth] == unit.under[..]
                    && unit.members.contains(&j.under[depth])
            };
            let mut unit_joints: Vec<FeatureUid> = on
                .get(unit)
                .into_iter()
                .flatten()
                .map(|&i| active[i])
                .filter(|j| !own(j))
                .map(|j| j.uid)
                .collect();
            // A constraint set's rows once.
            unit_joints.dedup();
            DofUnit {
                occurrences: unit.members.iter().copied().collect(),
                under: unit.under.clone(),
                grounded: *grounded,
                dof: analysis.body_dof[b] as u32,
                mobile: analysis.body_mobile[b],
                joints: unit_joints,
            }
        })
        .collect();
    let features = |deps: &[mitcad_solver::RigidDependency]| -> Vec<FeatureUid> {
        let mut uids: Vec<FeatureUid> = deps.iter().map(|d| mechanism.feature(d.joint)).collect();
        uids.dedup();
        uids
    };
    let redundant = features(&analysis.redundant);
    let conflicting = features(&analysis.conflicts);
    DofReport {
        component,
        units,
        total: analysis.dof as u32,
        overconstrained: !redundant.is_empty() || !conflicting.is_empty(),
        redundant,
        conflicting,
    }
}

/// The joint features whose occurrences no longer all exist.
pub(crate) fn orphaned(state: &DocState) -> BTreeSet<FeatureUid> {
    state
        .features
        .iter()
        .filter(|f| {
            // As patterns and mirrors of components (mitcad#3111): a
            // missing source or reference is a failure that says so.
            if matches!(f.def, FeatureDef::PatternAtPoints(_))
                || crate::features::component_pattern::repeats_components(&f.def)
            {
                return false;
            }
            // Missing occurrence paths stay repairable failures. Deleting a
            // component definition still uses normal dependent-feature removal.
            if f.def.active_cut_scope().is_some() {
                return false;
            }
            occurrences_used(&f.def)
                .iter()
                .any(|o| state.assembly.occurrence(*o).is_none())
        })
        .map(|f| f.uid)
        .collect()
}

/// Every free motion's limits as values: min, max and rest.
#[doc(hidden)]
pub fn limit_values(
    params: &Parameters,
    limits: &BTreeMap<Motion, crate::features::joint::Limit<ParamId>>,
) -> BTreeMap<Motion, [Option<f64>; 3]> {
    limits
        .iter()
        .map(|(m, l)| {
            let v = |id: &Option<ParamId>| id.and_then(|id| params.value(id));
            (*m, [v(&l.min), v(&l.max), v(&l.rest)])
        })
        .collect()
}

// The frame of a joint origin before the joint exists (mitcad#778).

/// The frame a joint origin gives at the marker
/// ([`Document::joint_frame`](crate::document::Document::joint_frame); the
/// api's `joint_frame` query and the import's joints ask for it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OriginFrame {
    /// The component the occurrence path ends in, whose geometry the
    /// origin is.
    pub component: ComponentUid,
    /// The frame in the coordinates of the component the path starts in.
    pub frame: Transform,
    /// The frame in the coordinates of its own component.
    pub local: Transform,
}

// The component a joint belongs in (mitcad#1856).

/// Where a component (the active one) stands to the component that holds
/// a joint's picks ([`joint_holder`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HolderRelation {
    /// It is the holder: a joint made there joins the picks as they are.
    Same,
    /// It is placed inside the holder, under one of the picks' top-level
    /// occurrences there ([`JointHolder::whole`]): a joint made in it can
    /// move only its own parts, one made in the holder moves that
    /// occurrence as a whole.
    Inside,
    /// It holds the holder further up: every pick lies inside one of its
    /// top-level occurrences, which a joint made in it moves only whole.
    Above,
    /// Neither: the picks lie outside it.
    Apart,
}

impl HolderRelation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Inside => "inside",
            Self::Above => "above",
            Self::Apart => "apart",
        }
    }
}

/// The lowest component that holds every pick of a joint, an as-built
/// joint, a rigid group or an assembly constraint (mitcad#1856), and where
/// a component (the active one) stands to it.
#[derive(Debug, Clone, PartialEq)]
pub struct JointHolder {
    pub component: ComponentUid,
    /// The occurrence path from the root that places it; empty for the
    /// root.
    pub path: Vec<OccurrenceUid>,
    /// Each pick's occurrence path from the holder, in the order given;
    /// empty for the holder's own geometry.
    pub picks: Vec<Vec<OccurrenceUid>>,
    pub relation: HolderRelation,
    /// With [`HolderRelation::Inside`]: the holder's top-level occurrence
    /// the other component is placed under, which a joint made in the
    /// holder moves as a whole.
    pub whole: Option<OccurrenceUid>,
    /// Why no joint can join the picks even there, in words: every pick
    /// is on one occurrence.
    pub error: Option<String>,
}

/// The lowest component that holds the picks `paths` (occurrence paths
/// from the root; an empty path is the root's own geometry), compared
/// with `active`. Two or more picks; a path that does not lead from the
/// root is refused.
pub fn joint_holder(
    assembly: &Assembly,
    paths: &[Vec<OccurrenceUid>],
    active: ComponentUid,
) -> Result<JointHolder, String> {
    if paths.len() < 2 {
        return Err("a joint's component is found from two or more picks".to_owned());
    }
    let (first, rest) = (&paths[0], &paths[1..]);
    for path in paths {
        path_component(assembly, ComponentUid::ROOT, path)?;
    }
    // The longest path all picks start with.
    let common = rest.iter().fold(first.len(), |common, path| {
        common.min(path.iter().zip(first).take_while(|(x, y)| x == y).count())
    });
    let path = first[..common].to_vec();
    let component = path_component(assembly, ComponentUid::ROOT, &path)?;
    let picks: Vec<Vec<OccurrenceUid>> = paths.iter().map(|p| p[common..].to_vec()).collect();
    let component_of = |o: &OccurrenceUid| assembly.occurrence(*o).map(|o| o.component);
    let mut whole = None;
    let relation = if component == active {
        HolderRelation::Same
    } else if let Some(top) = picks
        .iter()
        .find(|pick| pick.iter().any(|o| component_of(o) == Some(active)))
        .and_then(|pick| pick.first().copied())
    {
        whole = Some(top);
        HolderRelation::Inside
    } else if active == ComponentUid::ROOT || path.iter().any(|o| component_of(o) == Some(active)) {
        HolderRelation::Above
    } else {
        HolderRelation::Apart
    };
    let error = picks.iter().all(Vec::is_empty).then(|| {
        let on = match path.last() {
            Some(o) => assembly.occurrence_name(*o),
            None => assembly.name(ComponentUid::ROOT),
        };
        if paths.len() == 2 {
            format!("both picks are on {on}: a joint joins two different components")
        } else {
            format!("all the picks are on {on}: pick two or more different components")
        }
    });
    Ok(JointHolder {
        component,
        path,
        picks,
        relation,
        whole,
        error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_its_free_motions() {
        use Motion as M;
        let z = SlideAxis::Z;
        assert_eq!(JointKind::Rigid.motions(z), vec![]);
        assert_eq!(JointKind::Revolute.motions(z), vec![M::Rz]);
        assert_eq!(JointKind::Slider.motions(SlideAxis::X), vec![M::Tx]);
        assert_eq!(JointKind::Slider.motions(SlideAxis::Y), vec![M::Ty]);
        assert_eq!(JointKind::Slider.motions(z), vec![M::Tz]);
        assert_eq!(JointKind::Cylindrical.motions(z), vec![M::Tz, M::Rz]);
        assert_eq!(JointKind::PinSlot.motions(z), vec![M::Tx, M::Rz]);
        assert_eq!(JointKind::Planar.motions(z), vec![M::Tx, M::Ty, M::Rz]);
        assert_eq!(JointKind::Ball.motions(z), vec![M::Rz, M::Ry, M::Rx]);
        let constraints: Vec<u32> = JointKind::ALL.iter().map(|k| k.constraints()).collect();
        assert_eq!(constraints, [6, 5, 5, 4, 4, 3, 3]);

        // Each kind's motions at some values read back as those values, and
        // a motion the kind does not have is no position of it.
        let sample = BTreeMap::from([
            (M::Tx, 3.0),
            (M::Ty, -2.0),
            (M::Tz, 7.5),
            (M::Rx, 0.3),
            (M::Ry, -0.4),
            (M::Rz, 1.1),
        ]);
        for kind in JointKind::ALL {
            for slide in [SlideAxis::X, SlideAxis::Y, SlideAxis::Z] {
                if kind != JointKind::Slider && slide != z {
                    continue;
                }
                let motions = kind.motions(slide);
                let values: BTreeMap<Motion, f64> =
                    motions.iter().map(|m| (*m, sample[m])).collect();
                let t = motion_transform(kind, slide, &values);
                let read = motion_values(kind, slide, &t)
                    .unwrap_or_else(|| panic!("{kind} {slide:?}: {t:?}"));
                for m in &motions {
                    assert!((read[m] - values[m]).abs() < 1e-9, "{kind} {m}: {read:?}");
                }
                for other in M::ALL.into_iter().filter(|m| !motions.contains(m)) {
                    // The other motion alone, as a kind that has it gives it.
                    let has_it = match other {
                        M::Rx | M::Ry | M::Rz => JointKind::Ball,
                        M::Tx | M::Ty => JointKind::Planar,
                        M::Tz => JointKind::Cylindrical,
                    };
                    let alone = motion_transform(has_it, z, &BTreeMap::from([(other, 0.5)]));
                    let moved = alone.after(&t);
                    assert!(
                        motion_values(kind, slide, &moved).is_none(),
                        "{kind} {slide:?} allows {other}"
                    );
                }
            }
        }
    }
}
