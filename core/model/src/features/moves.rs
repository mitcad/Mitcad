// SPDX-License-Identifier: MIT
//! Move/Copy of bodies: a rigid motion given as a matrix (free move),
//! distances along the model axes or an axis, a rotation about an axis, or
//! from a point to a point or a position. A moved body keeps its id and its
//! faces their names. With `copy` the bodies stay and moved copies become
//! new bodies, `<move>.b<j>` with faces `<move>:inst1(<name>)`; a copy that
//! does not move is a copy and paste of bodies.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::construction::datum_kind;
use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::pattern::none;
use super::point_pattern::{axis_in, direction_in, move_point_in, placement, plane_in};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureEntry, FeatureInfo,
    FeatureOutput, OccurrencePath, References, is_false,
};
use mitcad_vec3::{add, cross, dot, scale as scaled, sub, unit};

use crate::assembly::{Assembly, inverse};
use crate::datum::{DatumAxis, DatumKind, DatumPlane, Vec3};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sweeps::PathCurve;
use crate::transform::{Instance, Transform};

/// The motion of a move. Distances in millimetres, angles in radians.
///
/// A point or an axis may be geometry of a component where an occurrence
/// places it (mitcad#699): `from_occurrence`, `to_occurrence`,
/// `point_occurrence` and `axis_occurrence` beside the reference give the
/// occurrence's absolute path from the root (`"O1/O4"`; `""` the root), as
/// Pattern at Points' points do. The reference is then resolved in that
/// occurrence's component and placed where the occurrence puts it at the
/// feature's point of the timeline (an occurrence the feature moves: where
/// it was before this motion), then taken into the coordinates of the
/// feature's component through the occurrence of it that the first such
/// path passes through (mitcad#2305: a part picked through the second
/// occurrence of its parent is taken through that one, so that it lands on
/// the picked target there), else through the occurrence a
/// `move_occurrence` records in `parent_occurrence` (mitcad#2307: both
/// points at the root level) or a `move` or `move_face` in `context`
/// (mitcad#6481), else through its first occurrence. Without
/// one, the reference is in the feature's component's coordinates, as
/// before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[allow(clippy::large_enum_variant)]
pub enum MoveSpec<P = ParamId> {
    /// Rows of a rotation and a translation, `[[r00, r01, r02, tx], …]`
    /// (the `defineAsFreeMove` matrix of .f3d designs, in millimetres).
    Free { matrix: [[f64; 4]; 3] },
    /// A free move by its values, as Move/Copy's and Move Face's Free Move
    /// give it (mitcad#4583): distances `x`, `y`, `z` (mm) and angles
    /// `x_angle`, `y_angle`, `z_angle` (radians), each a value or an
    /// expression, about `pivot` (in the feature's component's
    /// coordinates, the origin when left out):
    /// `p -> A R Aᵀ (p - pivot) + pivot + A (x, y, z)` with
    /// `R = Rz Ry Rx`, the turns right-handed about the axes. `axes` (the
    /// rows of a rotation `A`, the identity when left out) is set only
    /// where the design's coordinates were turned under the feature
    /// (Reorient Design, a move into another component): the values then
    /// keep the motion they gave.
    ///
    /// `pivot_kind` (mitcad#4926, `middle` when left out) is what the
    /// panel's Pivot chose: `middle` and `component_origin` are written
    /// as the numbers of `pivot`; with `point`, `pivot_point` (and its
    /// `pivot_point_occurrence`, as Point to Point's `from`) is the pivot,
    /// resolved where the feature finds it, so that the move follows the
    /// point, and `pivot` is not used.
    FreeValues {
        x: P,
        y: P,
        z: P,
        x_angle: P,
        y_angle: P,
        z_angle: P,
        #[serde(default)]
        pivot: Vec3,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        axes: Option<[[f64; 3]; 3]>,
        #[serde(default, skip_serializing_if = "FreePivot::is_middle")]
        pivot_kind: FreePivot,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pivot_point: Option<GeomRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pivot_point_occurrence: Option<OccurrencePath>,
    },
    /// Along the model axes.
    TranslateXyz { x: P, y: P, z: P },
    /// Along an axis (an edge's own direction).
    TranslateAlong {
        axis: GeomRef,
        distance: P,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        axis_occurrence: Option<OccurrencePath>,
    },
    /// About an axis, right-handed.
    Rotate {
        axis: GeomRef,
        angle: P,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        axis_occurrence: Option<OccurrencePath>,
    },
    /// Takes `from` onto `to`; with `along` an axis, only along that axis
    /// (mitcad#2339). A point may be a planar face, its middle
    /// (mitcad#5474). `origin` (mitcad#5474, `point` when left out): with
    /// `middle` the motion starts from the middle of what moves
    /// ([`MoveOrigin::Middle`]) and `from` is left out.
    PointToPoint {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<GeomRef>,
        to: GeomRef,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_occurrence: Option<OccurrencePath>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_occurrence: Option<OccurrencePath>,
        #[serde(default, skip_serializing_if = "MoveAlong::is_all")]
        along: MoveAlong,
        #[serde(default, skip_serializing_if = "MoveOrigin::is_point")]
        origin: MoveOrigin,
    },
    /// Takes `point` to the position.
    PointToPosition {
        point: GeomRef,
        x: P,
        y: P,
        z: P,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        point_occurrence: Option<OccurrencePath>,
    },
    /// Takes the start frame onto the target frame (mitcad#3223): its
    /// origin onto the target's origin, its X, Y and Z along the target's.
    /// A frame's geometry is the feature's component's, in its
    /// coordinates, or picked in an occurrence (mitcad#3432): see
    /// [`MoveFrame`].
    FrameToFrame {
        from: MoveFrame<P>,
        to: MoveFrame<P>,
    },
}

/// What a free move by values turns about (mitcad#4926), as the panel's
/// Pivot chose it: the middle of what moves, the origin of the moved
/// component (or of the component the moved bodies are in), or a picked
/// point (`pivot_point`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FreePivot {
    #[default]
    Middle,
    ComponentOrigin,
    Point,
}

impl FreePivot {
    /// Whether it is the default, [`FreePivot::Middle`].
    pub fn is_middle(&self) -> bool {
        *self == FreePivot::Middle
    }
}

/// Where Point to Point's motion starts (mitcad#5474), as the panel's
/// Origin chose it: the picked point `from`, or the middle of what moves:
/// the middle of the box around the moved bodies, or around the moved
/// components with what is placed in them and every component a rigid
/// group in effect moves with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveOrigin {
    #[default]
    Point,
    Middle,
}

impl MoveOrigin {
    /// Whether it is the default, [`MoveOrigin::Point`].
    pub fn is_point(&self) -> bool {
        *self == MoveOrigin::Point
    }
}

/// What a motion moves, for Point to Point's Middle (mitcad#5474): the
/// bodies of a Move/Copy, the occurrences of a move of components, or the
/// faces of Move Face, which have no Middle.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Moving<'a> {
    Bodies(&'a [BodyUid]),
    Occurrences(&'a [OccurrenceUid]),
    Faces,
}

/// A frame of Coordinate System to Coordinate System (mitcad#3223): an
/// existing coordinate system (`coordinate_system`: a Coordinate System, a
/// joint origin, a construction or origin plane, whose frames are planes
/// with their X and Y), or one defined here as a Coordinate System is
/// (`origin` with `z_axis` and `x_axis`, either left out for the
/// component's own). `flip_z` and `flip_x` turn an axis round after that,
/// Y following, so that the frame stays right-handed; then `offset` (mm)
/// moves its origin along its Z and `angle` (radians) turns its X and Y
/// about Z, as a Coordinate System's (mitcad#3432).
///
/// Each reference may be picked in an occurrence (mitcad#3432), its path
/// beside it as a Point to Point's points' (`origin_occurrence`, ...,
/// absolute, `""` the root): it is read in the component that path ends
/// in, where the occurrence places it. Without a path it is geometry of
/// the feature's component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveFrame<P = ParamId> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinate_system: Option<GeomRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinate_system_occurrence: Option<OccurrencePath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<GeomRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_occurrence: Option<OccurrencePath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_axis: Option<GeomRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_axis_occurrence: Option<OccurrencePath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis: Option<GeomRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis_occurrence: Option<OccurrencePath>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_z: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_x: bool,
    /// Along Z, mm.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    /// About Z, radians.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
}

impl<P> Default for MoveFrame<P> {
    fn default() -> Self {
        Self {
            coordinate_system: None,
            coordinate_system_occurrence: None,
            origin: None,
            origin_occurrence: None,
            z_axis: None,
            z_axis_occurrence: None,
            x_axis: None,
            x_axis_occurrence: None,
            flip_z: false,
            flip_x: false,
            offset: None,
            angle: None,
        }
    }
}

impl<P> MoveFrame<P> {
    /// Converts the offset and the angle, slots `<prefix>_offset` and
    /// `<prefix>_angle` (`transform.from_offset`, ...: the two frames'
    /// values told apart by their last part).
    fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<MoveFrame<Q>, E> {
        let offset = self
            .offset
            .as_ref()
            .map(|value| f(&format!("{prefix}_offset"), value))
            .transpose()?;
        let angle = self
            .angle
            .as_ref()
            .map(|value| f(&format!("{prefix}_angle"), value))
            .transpose()?;
        Ok(MoveFrame {
            coordinate_system: self.coordinate_system.clone(),
            coordinate_system_occurrence: self.coordinate_system_occurrence.clone(),
            origin: self.origin.clone(),
            origin_occurrence: self.origin_occurrence.clone(),
            z_axis: self.z_axis.clone(),
            z_axis_occurrence: self.z_axis_occurrence.clone(),
            x_axis: self.x_axis.clone(),
            x_axis_occurrence: self.x_axis_occurrence.clone(),
            flip_z: self.flip_z,
            flip_x: self.flip_x,
            offset,
            angle,
        })
    }

    /// The geometry it is made from with the occurrences it was picked in,
    /// in the order of the fields.
    pub(crate) fn placed_references(&self) -> Vec<(&GeomRef, Option<&OccurrencePath>)> {
        [
            (&self.coordinate_system, &self.coordinate_system_occurrence),
            (&self.origin, &self.origin_occurrence),
            (&self.z_axis, &self.z_axis_occurrence),
            (&self.x_axis, &self.x_axis_occurrence),
        ]
        .into_iter()
        .filter_map(|(reference, path)| Some((reference.as_ref()?, path.as_ref())))
        .collect()
    }

    /// [`MoveFrame::placed_references`], to change.
    fn placed_references_mut(&mut self) -> Vec<(&mut GeomRef, &mut Option<OccurrencePath>)> {
        [
            (
                &mut self.coordinate_system,
                &mut self.coordinate_system_occurrence,
            ),
            (&mut self.origin, &mut self.origin_occurrence),
            (&mut self.z_axis, &mut self.z_axis_occurrence),
            (&mut self.x_axis, &mut self.x_axis_occurrence),
        ]
        .into_iter()
        .filter_map(|(reference, path)| Some((reference.as_mut()?, path)))
        .collect()
    }
}

impl MoveFrame {
    /// Checks that it can be built.
    fn check(&self, ctx: &CheckContext<'_>, side: Side) -> Result<(), String> {
        let within = |e: String| side.within(e);
        match (&self.coordinate_system, &self.origin) {
            (Some(_), Some(_)) => Err(side.says(
                "the start frame is either a coordinate system or a point with axes, not both",
                "the target frame is either a coordinate system or a point with axes, not both",
            )),
            (None, None) => Err(side.not_given()),
            (Some(_), None) if self.z_axis.is_some() || self.x_axis.is_some() => Err(side.says(
                "the start frame takes its axes from its coordinate system: leave its own axes out",
                "the target frame takes its axes from its coordinate system: leave its own axes out",
            )),
            (Some(frame), None) => check_coordinate_system(ctx, frame).map_err(within),
            (None, Some(origin)) => super::coordinate_system::check_frame(
                ctx,
                origin,
                self.z_axis.as_ref(),
                self.x_axis.as_ref(),
            )
            .map_err(within),
        }
    }

    /// Its origin and its unit X, Y and Z, in the feature's component's
    /// coordinates: references picked in occurrences where those place
    /// them, taken through the feature's component's occurrence on the
    /// move's picked paths (`picked`, [`from_world`]), as Point to Point's
    /// points are (mitcad#3432).
    fn resolve<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        side: Side,
        picked: &[&OccurrencePath],
    ) -> Result<(Vec3, [Vec3; 3]), String> {
        let within = |e: String| side.within(e);
        let (origin, x, z) = match (&self.coordinate_system, &self.origin) {
            (Some(frame), _) => {
                let plane = placed_plane(
                    ctx,
                    frame,
                    self.coordinate_system_occurrence.as_ref(),
                    picked,
                )
                .map_err(within)?;
                let z = plane.normal();
                let z = if self.flip_z { scaled(z, -1.0) } else { z };
                let x = if self.flip_x {
                    scaled(plane.x_axis, -1.0)
                } else {
                    plane.x_axis
                };
                (plane.origin, x, z)
            }
            (None, Some(origin)) => {
                let origin = placed_point(ctx, origin, self.origin_occurrence.as_ref(), picked)
                    .map_err(within)?;
                let z = match &self.z_axis {
                    Some(axis) => Some(
                        placed_direction(
                            ctx,
                            axis,
                            self.z_axis_occurrence.as_ref(),
                            picked,
                            origin,
                        )
                        .map_err(within)?,
                    ),
                    None => None,
                };
                let x = match &self.x_axis {
                    Some(axis) => Some(
                        placed_direction(
                            ctx,
                            axis,
                            self.x_axis_occurrence.as_ref(),
                            picked,
                            origin,
                        )
                        .map_err(within)?,
                    ),
                    None => None,
                };
                super::coordinate_system::frame_of(origin, z, x, self.flip_z, self.flip_x)
                    .map_err(within)?
            }
            (None, None) => return Err(side.not_given()),
        };
        // Moved along Z and turned about it (mitcad#3432), as a
        // Coordinate System's.
        let offset = match self.offset {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        let angle = match self.angle {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        let (origin, x) = super::coordinate_system::offset_and_turned(origin, x, z, offset, angle);
        // Square and of unit length, whatever the frame's own rounding.
        let unit_z = unit(z).ok_or_else(|| {
            side.says(
                "the start frame has no Z axis",
                "the target frame has no Z axis",
            )
        })?;
        let unit_x = unit(sub(x, scaled(unit_z, dot(x, unit_z)))).ok_or_else(|| {
            side.says(
                "the start frame's X axis is along its Z axis",
                "the target frame's X axis is along its Z axis",
            )
        })?;
        Ok((origin, [unit_x, cross(unit_z, unit_x), unit_z]))
    }
}

/// Which frame of Coordinate System to Coordinate System, for its
/// messages: each message is written out for both, so that it translates
/// as a whole.
#[derive(Debug, Clone, Copy)]
enum Side {
    Start,
    Target,
}

impl Side {
    /// `start` for the start frame, `target` for the target frame.
    fn says(self, start: &str, target: &str) -> String {
        match self {
            Side::Start => start.to_owned(),
            Side::Target => target.to_owned(),
        }
    }

    /// Another check's or reference's message, said of this frame.
    fn within(self, e: String) -> String {
        match self {
            Side::Start => format!("the start frame: {e}"),
            Side::Target => format!("the target frame: {e}"),
        }
    }

    fn not_given(self) -> String {
        self.says(
            "the start frame is not given: pick a coordinate system or a point for it",
            "the target frame is not given: pick a coordinate system or a point for it",
        )
    }
}

/// Checks a frame picked as a whole: a coordinate system, a joint origin,
/// a construction plane or an origin plane (a frame a derived part
/// mounts at too).
fn check_coordinate_system(ctx: &CheckContext<'_>, frame: &GeomRef) -> Result<(), String> {
    const NOT_A_FRAME: &str = "it has no axes of its own: pick a coordinate system, a joint \
                               origin or a construction plane";
    match frame {
        GeomRef::Origin(origin) if origin.kind() == DatumKind::Plane => Ok(()),
        GeomRef::Datum(uid) => match datum_kind(&ctx.feature(*uid)?.def) {
            Some(DatumKind::Plane) => Ok(()),
            _ => Err(NOT_A_FRAME.to_owned()),
        },
        GeomRef::Mount { .. } => frame.check(ctx, Want::Plane),
        // A frame fixed where it was found, with its X (a frame picked in
        // another component, kept by Save as Component, mitcad#3432).
        GeomRef::FixedPlane {
            x_axis: Some(_), ..
        } => frame.check(ctx, Want::Plane),
        // A frame Replace Component found no match for, marked on a face no
        // face is (mitcad#7062, mitcad#7089): the move stays and fails on it
        // until it is given a new one.
        GeomRef::Face { .. } if frame.is_marked() => frame.check(ctx, Want::Plane),
        _ => Err(NOT_A_FRAME.to_owned()),
    }
}

/// The rigid motion that takes the start frame onto the target frame: a
/// point at (x, y, z) in the start frame goes to (x, y, z) in the target.
pub(crate) fn frame_to_frame(from: (Vec3, [Vec3; 3]), to: (Vec3, [Vec3; 3])) -> Transform {
    let (from_origin, a) = from;
    let (to_origin, b) = to;
    let linear: [[f64; 3]; 3] =
        std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| b[k][r] * a[k][c]).sum()));
    let turned = Transform {
        linear,
        translation: [0.0; 3],
    }
    .apply_point(from_origin);
    Transform {
        linear,
        translation: sub(to_origin, turned),
    }
}

/// What Point to Point keeps of the motion from its origin to its target
/// (mitcad#2339): all of it, or only its distance along one axis of the
/// feature's component (the component that holds what moves), so that a
/// body is brought level with a face, an edge or a point along that axis
/// without moving sideways.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveAlong {
    /// The whole motion, as before `along` existed.
    #[default]
    All,
    X,
    Y,
    Z,
}

impl MoveAlong {
    /// Whether the whole motion is kept (left out of the definition).
    pub fn is_all(&self) -> bool {
        *self == Self::All
    }

    /// The part of `motion` that is kept: the one component along the
    /// axis (exactly, the others exactly 0), or all of it.
    pub fn keep(self, motion: Vec3) -> Vec3 {
        let axis = match self {
            Self::All => return motion,
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        };
        std::array::from_fn(|i| if i == axis { motion[i] } else { 0.0 })
    }
}

/// What a move's motion was worked out from (mitcad#838): a Rotate's axis
/// and the points of Point to Point and Point to Position as the move
/// resolved them, in the feature's component's coordinates (mm, a unit
/// direction). A preview reports it (`motion`), so that a drag of the
/// angle or the position moves the shown bodies about the same axis and
/// from the same point as the exact result, without asking the model.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum MotionBasis {
    /// Turns right-handed about the axis through `origin` along
    /// `direction` by the angle.
    Rotate { origin: Vec3, direction: Vec3 },
    /// Moves by `to - from`.
    PointToPoint { from: Vec3, to: Vec3 },
    /// Moves by the position minus `point`.
    PointToPosition { point: Vec3 },
    /// A free move by values' picked pivot point as resolved
    /// (mitcad#4926): the panel draws the handles there.
    FreePivot { pivot: Vec3 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveDef<P = ParamId> {
    /// May be empty when `curves` has curves.
    #[serde(default)]
    pub bodies: Vec<BodyUid>,
    pub transform: MoveSpec<P>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub copy: bool,
    /// Features whose 3D curves it moves (mitcad#3223): Helix Curves,
    /// Intersection Curves and the other features that make one
    /// ([`super::FeatureDef::makes_curve`]), of the feature's component.
    /// The moved curves are this feature's own curve, as a curve
    /// feature's ([`super::Extras::curve`], `{"feature": "<move>"}`);
    /// without `copy` a curve it moved is no longer drawn where it was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curves: Vec<FeatureUid>,
    /// The occurrence of the feature's component the move is seen at, its
    /// absolute path from the root (`"O3"`), when that is not the
    /// component's first one (mitcad#6481: the first one hidden): a point
    /// or axis picked in another component is taken into the feature's
    /// component through it when none of the motion's picked paths passes
    /// through an occurrence of that component ([`MoveSpec::resolve`]), as
    /// through a `move_occurrence`'s `parent_occurrence`. A path that does
    /// not end in an occurrence of the feature's component (deleted or
    /// made unique since) is not used: the first one is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<OccurrencePath>,
}

impl<P> MoveDef<P> {
    pub const TYPE: &'static str = "move";
    pub const BASE_NAME: &'static str = "Move";

    map_params! {
        MoveDef {
            bodies: clone,
            transform: map,
            copy: copy,
            curves: clone,
            context: clone,
        }
    }
}

/// The rows of the identity matrix.
const IDENTITY_ROWS: [[f64; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

impl<P> MoveSpec<P> {
    /// No motion: a free move by the identity matrix (the motion a Move
    /// Face up to an object leaves out, mitcad#2548).
    pub fn still() -> Self {
        MoveSpec::Free {
            matrix: IDENTITY_ROWS,
        }
    }

    /// Whether this is [`MoveSpec::still`].
    pub fn is_still(&self) -> bool {
        matches!(self, MoveSpec::Free { matrix } if *matrix == IDENTITY_ROWS)
    }

    /// Converts the value fields (slots `transform.x`, ...).
    // Written by hand: an enum, its slots by kind.
    pub(crate) fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<MoveSpec<Q>, E> {
        Ok(match self {
            MoveSpec::Free { matrix } => MoveSpec::Free { matrix: *matrix },
            // A free move's values (mitcad#4583); the angles' slots have
            // `angle` in their names, so they are angles.
            MoveSpec::FreeValues {
                x,
                y,
                z,
                x_angle,
                y_angle,
                z_angle,
                pivot,
                axes,
                pivot_kind,
                pivot_point,
                pivot_point_occurrence,
            } => MoveSpec::FreeValues {
                x: f("transform.x", x)?,
                y: f("transform.y", y)?,
                z: f("transform.z", z)?,
                x_angle: f("transform.x_angle", x_angle)?,
                y_angle: f("transform.y_angle", y_angle)?,
                z_angle: f("transform.z_angle", z_angle)?,
                pivot: *pivot,
                axes: *axes,
                pivot_kind: *pivot_kind,
                pivot_point: pivot_point.clone(),
                pivot_point_occurrence: pivot_point_occurrence.clone(),
            },
            MoveSpec::TranslateXyz { x, y, z } => MoveSpec::TranslateXyz {
                x: f("transform.x", x)?,
                y: f("transform.y", y)?,
                z: f("transform.z", z)?,
            },
            MoveSpec::TranslateAlong {
                axis,
                distance,
                axis_occurrence,
            } => MoveSpec::TranslateAlong {
                axis: axis.clone(),
                distance: f("transform.distance", distance)?,
                axis_occurrence: axis_occurrence.clone(),
            },
            MoveSpec::Rotate {
                axis,
                angle,
                axis_occurrence,
            } => MoveSpec::Rotate {
                axis: axis.clone(),
                angle: f("transform.angle", angle)?,
                axis_occurrence: axis_occurrence.clone(),
            },
            MoveSpec::PointToPoint {
                from,
                to,
                from_occurrence,
                to_occurrence,
                along,
                origin,
            } => MoveSpec::PointToPoint {
                from: from.clone(),
                to: to.clone(),
                from_occurrence: from_occurrence.clone(),
                to_occurrence: to_occurrence.clone(),
                along: *along,
                origin: *origin,
            },
            MoveSpec::PointToPosition {
                point,
                x,
                y,
                z,
                point_occurrence,
            } => MoveSpec::PointToPosition {
                point: point.clone(),
                x: f("transform.x", x)?,
                y: f("transform.y", y)?,
                z: f("transform.z", z)?,
                point_occurrence: point_occurrence.clone(),
            },
            // The frames' offsets and angles (mitcad#3432).
            MoveSpec::FrameToFrame { from, to } => MoveSpec::FrameToFrame {
                from: from.map_params("transform.from", f)?,
                to: to.map_params("transform.to", f)?,
            },
        })
    }

    /// The references to geometry with the occurrences they were picked
    /// in (mitcad#699), in the order of the fields.
    pub(crate) fn placed_references(&self) -> Vec<(&GeomRef, Option<&OccurrencePath>)> {
        match self {
            MoveSpec::TranslateAlong {
                axis,
                axis_occurrence,
                ..
            }
            | MoveSpec::Rotate {
                axis,
                axis_occurrence,
                ..
            } => vec![(axis, axis_occurrence.as_ref())],
            // Without `from` with Origin Middle (mitcad#5474).
            MoveSpec::PointToPoint {
                from,
                to,
                from_occurrence,
                to_occurrence,
                ..
            } => from
                .iter()
                .map(|from| (from, from_occurrence.as_ref()))
                .chain([(to, to_occurrence.as_ref())])
                .collect(),
            MoveSpec::PointToPosition {
                point,
                point_occurrence,
                ..
            } => vec![(point, point_occurrence.as_ref())],
            // Each frame's references, the start frame's first
            // (mitcad#3223), each with its own path (mitcad#3432).
            MoveSpec::FrameToFrame { from, to } => {
                let mut references = from.placed_references();
                references.extend(to.placed_references());
                references
            }
            // A free move's picked pivot point (mitcad#4926).
            MoveSpec::FreeValues {
                pivot_point: Some(point),
                pivot_point_occurrence,
                ..
            } => vec![(point, pivot_point_occurrence.as_ref())],
            MoveSpec::Free { .. } | MoveSpec::FreeValues { .. } | MoveSpec::TranslateXyz { .. } => {
                Vec::new()
            }
        }
    }

    /// [`MoveSpec::placed_references`], to change.
    pub(crate) fn placed_references_mut(
        &mut self,
    ) -> Vec<(&mut GeomRef, &mut Option<OccurrencePath>)> {
        match self {
            MoveSpec::TranslateAlong {
                axis,
                axis_occurrence,
                ..
            }
            | MoveSpec::Rotate {
                axis,
                axis_occurrence,
                ..
            } => vec![(axis, axis_occurrence)],
            MoveSpec::PointToPoint {
                from,
                to,
                from_occurrence,
                to_occurrence,
                ..
            } => match from {
                Some(from) => vec![(from, from_occurrence), (to, to_occurrence)],
                None => vec![(to, to_occurrence)],
            },
            MoveSpec::PointToPosition {
                point,
                point_occurrence,
                ..
            } => vec![(point, point_occurrence)],
            MoveSpec::FrameToFrame { from, to } => {
                let mut references = from.placed_references_mut();
                references.extend(to.placed_references_mut());
                references
            }
            MoveSpec::FreeValues {
                pivot_point: Some(point),
                pivot_point_occurrence,
                ..
            } => vec![(point, pivot_point_occurrence)],
            MoveSpec::Free { .. } | MoveSpec::FreeValues { .. } | MoveSpec::TranslateXyz { .. } => {
                Vec::new()
            }
        }
    }

    /// The path from the root at which the move sees its feature's
    /// component: through the occurrence of it on a picked path, else the
    /// first one ([`from_world`]).
    pub(crate) fn seen_at(
        &self,
        assembly: &Assembly,
        component: ComponentUid,
    ) -> Result<Vec<OccurrenceUid>, String> {
        let through = self
            .occurrence_paths()
            .into_iter()
            .find_map(|path| frame_path(assembly, component, &path.0));
        crate::links::first_path(assembly, component, through)
    }

    /// The occurrence paths the points and axes were picked in.
    pub(crate) fn occurrence_paths(&self) -> Vec<&OccurrencePath> {
        self.placed_references()
            .into_iter()
            .filter_map(|(_, path)| path)
            .collect()
    }
}

impl MoveSpec {
    pub(crate) fn add_references(&self, references: &mut References) {
        for (reference, _) in self.placed_references() {
            reference.add_to(references);
        }
    }

    pub(crate) fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        match self {
            Self::Free { matrix } => free_transform(matrix).map(|_| ()),
            Self::FreeValues {
                pivot,
                axes,
                pivot_kind,
                pivot_point,
                ..
            } => {
                check_free_values(*pivot, axes.as_ref())?;
                // A picked pivot point with Pivot Point only (mitcad#4926).
                match (pivot_kind, pivot_point) {
                    (FreePivot::Point, Some(point)) => check_move_point(ctx, point),
                    (FreePivot::Point, None) => {
                        Err("a free move about a point needs its pivot point".to_owned())
                    }
                    (_, Some(_)) => Err(
                        "a free move has a pivot point only when it turns about a point".to_owned(),
                    ),
                    (_, None) => Ok(()),
                }
            }
            Self::TranslateXyz { .. } => Ok(()),
            Self::TranslateAlong { axis, .. } | Self::Rotate { axis, .. } => {
                axis.check(ctx, Want::Axis)
            }
            // The origin point with Origin Point alone (mitcad#5474).
            Self::PointToPoint {
                from, to, origin, ..
            } => {
                match (origin, from) {
                    (MoveOrigin::Point, Some(from)) => check_move_point(ctx, from)?,
                    (MoveOrigin::Point, None) => {
                        return Err("a move from point to point needs its origin point".to_owned());
                    }
                    (MoveOrigin::Middle, Some(_)) => {
                        return Err(
                            "a move from the middle of what moves has no origin point".to_owned()
                        );
                    }
                    (MoveOrigin::Middle, None) => {}
                }
                check_move_point(ctx, to)
            }
            Self::PointToPosition { point, .. } => check_move_point(ctx, point),
            Self::FrameToFrame { from, to } => {
                from.check(ctx, Side::Start)?;
                to.check(ctx, Side::Target)
            }
        }
    }

    /// The check of components (instead of the general one in
    /// `document.rs`): sketches and construction geometry a point or an
    /// axis names must be in the component its occurrence path ends in, or
    /// without a path in the feature's. A path that leads nowhere now is
    /// left to recompute, which reports it.
    pub(crate) fn check_components(
        &self,
        assembly: &Assembly,
        features: &[Arc<FeatureEntry>],
        entry: &FeatureEntry,
    ) -> Result<(), String> {
        for (reference, path) in self.placed_references() {
            let component = match path {
                Some(path) => {
                    match crate::joints::path_component(assembly, ComponentUid::ROOT, &path.0) {
                        Ok(component) => component,
                        Err(_) => continue,
                    }
                }
                None => entry.component,
            };
            let mut references = References::default();
            reference.add_to(&mut references);
            for uid in references.features {
                if let Some(other) = features.iter().find(|f| f.uid == uid)
                    && crate::joints::placed_geometry(&other.def)
                    && other.component != component
                {
                    return Err(format!(
                        "{} is in {}, not in {}",
                        other.name,
                        assembly.name(other.component),
                        assembly.name(component)
                    ));
                }
            }
        }
        Ok(())
    }

    /// The motion in the feature's component's coordinates. `parent`: the
    /// occurrence of the feature's component what moves was picked
    /// through (a `move_occurrence`'s `parent_occurrence`, mitcad#2307) or
    /// is seen at (a `move`'s or `move_face`'s `context`, mitcad#6481),
    /// the frame when no picked path passes through one. `moving`: what
    /// the motion moves, whose middle Point to Point's Origin Middle starts
    /// from (mitcad#5474).
    pub(crate) fn resolve<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        parent: Option<&OccurrencePath>,
        moving: Moving<'_>,
    ) -> Result<Transform, String> {
        // The paths the points and axes were picked in, from, to, point or
        // axis first: the first that passes through an occurrence of the
        // feature's component gives the frame (mitcad#2305); else the
        // occurrence what moves was picked through (mitcad#2307).
        let mut picked = self.occurrence_paths();
        picked.extend(parent);
        let transform = match self {
            Self::Free { matrix } => free_transform(matrix)?,
            Self::FreeValues {
                x,
                y,
                z,
                x_angle,
                y_angle,
                z_angle,
                pivot,
                axes,
                pivot_point,
                pivot_point_occurrence,
                ..
            } => {
                // A picked pivot point where the feature finds it
                // (mitcad#4926), reported for the panel's handles.
                let pivot = match pivot_point {
                    Some(point) => {
                        let at = placed_point(ctx, point, pivot_point_occurrence.as_ref(), &picked)
                            .map_err(|e| format!("pivot point: {e}"))?;
                        ctx.move_basis = Some(MotionBasis::FreePivot { pivot: at });
                        at
                    }
                    None => *pivot,
                };
                free_values_transform(
                    [ctx.param(*x)?, ctx.param(*y)?, ctx.param(*z)?],
                    [
                        ctx.param(*x_angle)?,
                        ctx.param(*y_angle)?,
                        ctx.param(*z_angle)?,
                    ],
                    pivot,
                    axes.as_ref(),
                )?
            }
            Self::TranslateXyz { x, y, z } => {
                Transform::translation([ctx.param(*x)?, ctx.param(*y)?, ctx.param(*z)?])
            }
            Self::TranslateAlong {
                axis,
                distance,
                axis_occurrence,
            } => {
                let axis = placed_axis(ctx, axis, axis_occurrence.as_ref(), &picked)?;
                Transform::translation(scaled(axis.direction, ctx.param(*distance)?))
            }
            Self::Rotate {
                axis,
                angle,
                axis_occurrence,
            } => {
                let axis = placed_axis(ctx, axis, axis_occurrence.as_ref(), &picked)?;
                // The axis the motion turns about, for a drag (mitcad#838).
                ctx.move_basis = Some(MotionBasis::Rotate {
                    origin: axis.origin,
                    direction: axis.direction,
                });
                Transform::rotation(axis.origin, axis.direction, ctx.param(*angle)?)
                    .expect("a unit axis direction")
            }
            Self::PointToPoint {
                from,
                to,
                from_occurrence,
                to_occurrence,
                along,
                origin,
            } => {
                // The picked point, or the middle of what moves
                // (mitcad#5474).
                let from = match (origin, from) {
                    (MoveOrigin::Middle, _) => middle_of(ctx, moving)?,
                    (MoveOrigin::Point, Some(from)) => {
                        placed_point(ctx, from, from_occurrence.as_ref(), &picked)?
                    }
                    (MoveOrigin::Point, None) => {
                        return Err("the move has no origin point".to_owned());
                    }
                };
                let to = placed_point(ctx, to, to_occurrence.as_ref(), &picked)?;
                // The points as resolved; the app keeps Along's part of the
                // motion itself during a drag (mitcad#2339).
                ctx.move_basis = Some(MotionBasis::PointToPoint { from, to });
                // Along an axis of the feature's component, only that
                // distance (mitcad#2339).
                Transform::translation(along.keep(sub(to, from)))
            }
            Self::PointToPosition {
                point,
                x,
                y,
                z,
                point_occurrence,
            } => {
                let point = placed_point(ctx, point, point_occurrence.as_ref(), &picked)?;
                ctx.move_basis = Some(MotionBasis::PointToPosition { point });
                let position = [ctx.param(*x)?, ctx.param(*y)?, ctx.param(*z)?];
                Transform::translation(sub(position, point))
            }
            Self::FrameToFrame { from, to } => {
                let from = from.resolve(ctx, Side::Start, &picked)?;
                let to = to.resolve(ctx, Side::Target, &picked)?;
                frame_to_frame(from, to)
            }
        };
        if transform.is_finite() {
            Ok(transform)
        } else {
            Err("the move is not finite".to_owned())
        }
    }
}

/// From the design's coordinates into the feature's component's: the
/// inverse of where its occurrence on the move's picked paths places it
/// ([`frame_path`], mitcad#2305), else its first occurrence (identity in
/// the root).
fn from_world<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    picked: &[&OccurrencePath],
) -> Result<Transform, String> {
    let component = ctx.component();
    let through = picked
        .iter()
        .find_map(|path| frame_path(ctx.env.assembly, component, &path.0));
    let path = crate::links::first_path(ctx.env.assembly, component, through)?;
    Ok(inverse(&placement(ctx, &OccurrencePath(path))?))
}

/// The part of an occurrence path (absolute, from the root) that places
/// `component`, when the path passes through an occurrence of it (a point
/// of a part picked through the second occurrence of its parent, the
/// feature's component: that occurrence); none for the root and for a
/// path outside the component (mitcad#2305).
fn frame_path<'a>(
    assembly: &Assembly,
    component: ComponentUid,
    path: &'a [OccurrenceUid],
) -> Option<&'a [OccurrenceUid]> {
    if component == ComponentUid::ROOT {
        return None;
    }
    (1..=path.len()).map(|n| &path[..n]).find(|prefix| {
        crate::joints::path_component(assembly, ComponentUid::ROOT, prefix) == Ok(component)
    })
}

/// A move's point in the feature's coordinates: picked in an occurrence,
/// where the occurrence places it now (mitcad#699), taken through the
/// feature's component's occurrence on the move's picked paths (`picked`,
/// [`from_world`]); else as the feature's component has it.
fn placed_point<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    point: &GeomRef,
    occurrence: Option<&OccurrencePath>,
    picked: &[&OccurrencePath],
) -> Result<Vec3, String> {
    // A planar face its middle (mitcad#5474).
    match occurrence {
        None => super::geom_ref::resolve_move_point(ctx, point),
        Some(path) => {
            let from_world = from_world(ctx, picked)?;
            move_point_in(ctx, point, path, &from_world)
        }
    }
}

/// A move's point (mitcad#5474): what `Want::Point` takes, or a face,
/// whose middle on its plane it is (planar is known when it resolves).
fn check_move_point(ctx: &CheckContext<'_>, point: &GeomRef) -> Result<(), String> {
    match point {
        GeomRef::Face { .. } => point.check(ctx, Want::Face),
        _ => point.check(ctx, Want::Point),
    }
}

/// The box around what a motion moves, in the feature's component's
/// coordinates (mitcad#5474).
struct Extent {
    low: Vec3,
    high: Vec3,
}

impl Extent {
    fn new() -> Self {
        Self {
            low: [f64::INFINITY; 3],
            high: [f64::NEG_INFINITY; 3],
        }
    }

    /// Takes in a box placed by `placement`: its corners where it puts
    /// them (a rigid motion keeps the middle of a box its middle).
    fn add(&mut self, bounds: &crate::kernel::BoundingBox, placement: &Transform) {
        for corner in bounds.corners() {
            let p = placement.apply_point(corner);
            for (k, value) in p.into_iter().enumerate() {
                self.low[k] = self.low[k].min(value);
                self.high[k] = self.high[k].max(value);
            }
        }
    }

    fn middle(&self) -> Option<Vec3> {
        (0..3)
            .all(|k| self.low[k] <= self.high[k])
            .then(|| std::array::from_fn(|k| (self.low[k] + self.high[k]) * 0.5))
    }
}

/// The middle of what moves (Point to Point's Origin Middle, mitcad#5474),
/// in the feature's component's coordinates: the middle of the box around
/// the moved bodies, or around the bodies of the moved occurrences, of
/// what is placed in them and of every occurrence a rigid group in effect
/// moves with them ([`moved_together`]), where they are before the motion.
fn middle_of<K: Kernel>(ctx: &mut EvalContext<'_, K>, moving: Moving<'_>) -> Result<Vec3, String> {
    let mut extent = Extent::new();
    match moving {
        Moving::Bodies(bodies) => {
            for body in bodies {
                let shape = ctx.body(*body)?;
                if let Some(bounds) = ctx.kernel.bounding_box(&shape).map_err(|e| e.to_string())? {
                    extent.add(&bounds, &Transform::IDENTITY);
                }
            }
        }
        Moving::Occurrences(occurrences) => {
            for occurrence in moved_together(ctx, occurrences) {
                let placement = ctx.placement(occurrence);
                add_placed(ctx, occurrence, &placement, &mut extent, 0)?;
            }
        }
        Moving::Faces => {
            return Err(
                "faces move from a point, not from the middle of what moves: pick an origin point"
                    .to_owned(),
            );
        }
    }
    extent.middle().ok_or_else(|| {
        "what moves has no extent, so it has no middle: pick an origin point".to_owned()
    })
}

/// Takes the bodies of the occurrence's component into `extent`, placed by
/// `placement`, and those of the occurrences placed in it, each by its own
/// placement after that (a component nested too deep is left out).
fn add_placed<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    occurrence: OccurrenceUid,
    placement: &Transform,
    extent: &mut Extent,
    depth: usize,
) -> Result<(), String> {
    const DEEPEST: usize = 64;
    let Some(component) = ctx.env.assembly.occurrence(occurrence).map(|o| o.component) else {
        return Ok(());
    };
    for (_, shape) in ctx.bodies_in(component) {
        if let Some(bounds) = ctx.kernel.bounding_box(&shape).map_err(|e| e.to_string())? {
            extent.add(&bounds, placement);
        }
    }
    if depth >= DEEPEST {
        return Ok(());
    }
    let children: Vec<OccurrenceUid> = ctx
        .env
        .assembly
        .children(component)
        .map(|o| o.uid)
        .collect();
    for child in children {
        let inner = placement.after(&ctx.placement(child));
        add_placed(ctx, child, &inner, extent, depth + 1)?;
    }
    Ok(())
}

/// The occurrences a move of `occurrences` moves (mitcad#5474): those, and
/// every occurrence of the feature's component that a rigid group in
/// effect before the feature joins to one of them, as recompute carries
/// them along (`joints::with_groups`). Each rigid group of the component
/// before the feature is read (its result), so that a change of its
/// members evaluates the move again. A group inserted before the move is
/// told by the key of the component's rigid groups (`Read::RigidGroups`),
/// so that the move evaluates again although its earlier result read no
/// such group (mitcad#5642).
fn moved_together<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    occurrences: &[OccurrenceUid],
) -> Vec<OccurrenceUid> {
    let component = ctx.component();
    let env = ctx.env;
    // Where the occurrences lead depends on the assembly's structure, which
    // the placements and bodies read do not show.
    ctx.reads.push(crate::recompute::Read::Structure(
        crate::features::extrude_scope::structure_key(&env),
    ));
    ctx.reads.push(crate::recompute::Read::RigidGroups(
        component,
        crate::recompute::rigid_groups_key(&env, component),
    ));
    let mut groups: Vec<Vec<OccurrenceUid>> = Vec::new();
    for result in env.history {
        let Some(entry) = env.feature(result.uid) else {
            continue;
        };
        let super::FeatureDef::RigidGroup(group) = &entry.def else {
            continue;
        };
        if entry.component != component {
            continue;
        }
        ctx.reads.push(crate::recompute::Read::Output(
            result.uid,
            result.output.as_ref().map(|o| o.version),
        ));
        if !result.status.is_ok() {
            continue;
        }
        // The members placed in the component (a rigid group's members
        // across levels move with it there too, `with_groups`).
        groups.push(
            group
                .occurrences
                .iter()
                .filter_map(|path| match path.0.as_slice() {
                    [o] => Some(*o),
                    _ => None,
                })
                .collect(),
        );
    }
    let mut members: Vec<OccurrenceUid> = Vec::new();
    for o in occurrences {
        if !members.contains(o) {
            members.push(*o);
        }
    }
    loop {
        let before = members.len();
        for group in &groups {
            if group.iter().any(|o| members.contains(o)) {
                for o in group {
                    if !members.contains(o) {
                        members.push(*o);
                    }
                }
            }
        }
        if members.len() == before {
            return members;
        }
    }
}

/// A move's axis in the feature's coordinates, as [`placed_point`].
fn placed_axis<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    axis: &GeomRef,
    occurrence: Option<&OccurrencePath>,
    picked: &[&OccurrencePath],
) -> Result<DatumAxis, String> {
    match occurrence {
        None => ctx.axis(axis),
        Some(path) => {
            let from_world = from_world(ctx, picked)?;
            axis_in(ctx, axis, path, &from_world)
        }
    }
}

/// A frame picked whole (a coordinate system, a joint origin, a plane) in
/// the feature's coordinates, as [`placed_point`] (mitcad#3432).
fn placed_plane<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    plane: &GeomRef,
    occurrence: Option<&OccurrencePath>,
    picked: &[&OccurrencePath],
) -> Result<DatumPlane, String> {
    match occurrence {
        None => ctx.plane(plane),
        Some(path) => {
            let from_world = from_world(ctx, picked)?;
            plane_in(ctx, plane, path, &from_world)
        }
    }
}

/// The unit direction a frame's axis takes from a reference (as a
/// Coordinate System's, `coordinate_system::direction`: a straight edge
/// away from the frame's `origin`) in the feature's coordinates, as
/// [`placed_point`] (mitcad#3432).
fn placed_direction<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    reference: &GeomRef,
    occurrence: Option<&OccurrencePath>,
    picked: &[&OccurrencePath],
    origin: Vec3,
) -> Result<Vec3, String> {
    match occurrence {
        None => super::coordinate_system::direction(ctx, reference, origin),
        Some(path) => {
            let from_world = from_world(ctx, picked)?;
            direction_in(ctx, reference, path, &from_world, origin)
        }
    }
}

/// A free move's matrix as a transform; it must be a rotation and a
/// translation.
fn free_transform(matrix: &[[f64; 4]; 3]) -> Result<Transform, String> {
    let transform = Transform {
        linear: std::array::from_fn(|r| std::array::from_fn(|c| matrix[r][c])),
        translation: std::array::from_fn(|r| matrix[r][3]),
    };
    if transform.is_finite() && transform.is_rigid() {
        Ok(transform)
    } else {
        Err("a free move must be a rotation and a translation".to_owned())
    }
}

/// Checks a free move by values' fixed parts (mitcad#4583): a pivot of
/// numbers, and axes that are a rotation.
fn check_free_values(pivot: Vec3, axes: Option<&[[f64; 3]; 3]>) -> Result<(), String> {
    if !pivot.iter().all(|v| v.is_finite()) {
        return Err("a free move's pivot must be a point".to_owned());
    }
    if let Some(axes) = axes {
        let turn = Transform {
            linear: *axes,
            translation: [0.0; 3],
        };
        if !(turn.is_finite() && turn.is_rigid()) {
            return Err("a free move's axes must be a rotation".to_owned());
        }
    }
    Ok(())
}

/// A free move by values as a transform (mitcad#4583): turned about the
/// pivot by `angles` (about X, then Y, then Z, right-handed; the panel's
/// order) and moved by `moved`, both along `axes` (the rows of a
/// rotation, the identity when none):
/// `p -> A R Aᵀ (p - pivot) + pivot + A moved`.
pub(crate) fn free_values_transform(
    moved: Vec3,
    angles: Vec3,
    pivot: Vec3,
    axes: Option<&[[f64; 3]; 3]>,
) -> Result<Transform, String> {
    check_free_values(pivot, axes)?;
    if !moved.iter().chain(angles.iter()).all(|v| v.is_finite()) {
        return Err("a free move's distances and angles must be numbers".to_owned());
    }
    let about = |axis: Vec3, angle: f64| {
        Transform::rotation([0.0; 3], axis, angle).expect("a unit axis direction")
    };
    let mut turn = about([0.0, 0.0, 1.0], angles[2])
        .after(&about([0.0, 1.0, 0.0], angles[1]))
        .after(&about([1.0, 0.0, 0.0], angles[0]));
    let mut moved = moved;
    if let Some(axes) = axes {
        let axes = Transform {
            linear: *axes,
            translation: [0.0; 3],
        };
        turn = axes.after(&turn).after(&inverse(&axes));
        moved = axes.apply_vector(moved);
    }
    Ok(Transform::translation(add(pivot, moved))
        .after(&turn)
        .after(&Transform::translation(scaled(pivot, -1.0))))
}

/// A free move by values with its pivot and axes taken by a rigid change
/// of the coordinates they are in (`by`: from the old coordinates into the
/// new ones; Reorient Design, a move into another component), so that its
/// values give the same motion there (mitcad#4583): the pivot is placed by
/// `by`, and the axes turned by it (left out again when they come back to
/// the identity).
pub(crate) fn free_values_carried(
    pivot: &mut Vec3,
    axes: &mut Option<[[f64; 3]; 3]>,
    by: &Transform,
) {
    *pivot = by.apply_point(*pivot);
    let old = Transform {
        linear: axes.unwrap_or(Transform::IDENTITY.linear),
        translation: [0.0; 3],
    };
    let turned = Transform {
        linear: by.linear,
        translation: [0.0; 3],
    }
    .after(&old);
    *axes = (turned.linear != Transform::IDENTITY.linear).then_some(turned.linear);
}

/// Checks a list of bodies to move, scale or align.
pub(crate) fn check_bodies(ctx: &CheckContext<'_>, bodies: &[BodyUid]) -> Result<(), String> {
    if bodies.is_empty() {
        return Err("no bodies selected".to_owned());
    }
    for (i, body) in bodies.iter().enumerate() {
        if bodies[..i].contains(body) {
            return Err(format!("body {body} is listed more than once"));
        }
        ctx.body(*body)?;
    }
    Ok(())
}

/// What a copying Move names its copies' faces by.
pub(crate) fn copy_instance(uid: FeatureUid) -> Instance {
    Instance::new(uid, 1)
}

/// Moves the bodies, or copies them with `copy`: the output shared by
/// moves, alignments and scales.
pub(crate) fn place_bodies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    bodies: &[BodyUid],
    transform: &Transform,
    copy: bool,
) -> Result<FeatureOutput<K::Shape>, String> {
    let mut changes = Vec::new();
    let mut sheets = std::collections::BTreeMap::new();
    // Each copy's body (mitcad#3103): its material and appearance.
    let mut made_from = std::collections::BTreeMap::new();
    for (j, body) in bodies.iter().enumerate() {
        let shape = ctx.body(*body)?;
        let instance = copy.then_some(copy_instance(ctx.uid));
        // A rigid motion moves the body as a location on its own shape, its
        // faces keeping their display meshes (mitcad#838); a scale copies.
        let moved = if transform.is_rigid() {
            ctx.kernel.move_shape(&shape, transform, instance)
        } else {
            ctx.kernel.transform_shape(&shape, transform, instance)
        }
        .map_err(|e| e.to_string())?;
        let uid = if copy {
            made_from.insert(BodyUid::new(ctx.uid, j as u32), *body);
            BodyUid::new(ctx.uid, j as u32)
        } else {
            *body
        };
        changes.push(BodyChange::Set(uid, moved));
        if !copy && transform.is_rigid() {
            sheets.insert(uid, crate::sheet::SheetChange::Transform(*transform));
        }
    }
    Ok(FeatureOutput {
        sheets,
        changes,
        made_from,
        moved: Some(*transform),
        ..FeatureOutput::default()
    })
}

impl FeatureInfo for MoveDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for body in &self.bodies {
            references.body(*body);
        }
        references.features.extend(self.curves.iter().copied());
        self.transform.add_references(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        // Curves alone are enough (mitcad#3223).
        if !self.bodies.is_empty() || self.curves.is_empty() {
            check_bodies(ctx, &self.bodies)?;
        }
        check_curves(ctx, &self.curves)?;
        self.transform.check(ctx)
    }

    fn creates_bodies(&self) -> bool {
        self.copy
    }

    fn changed_bodies(&self) -> ChangedBodies {
        let bodies = self.bodies.iter().copied();
        if self.copy {
            ChangedBodies::copies(bodies)
        } else {
            ChangedBodies::these(bodies)
        }
    }

    fn stored(&self) -> bool {
        // The curves it moves are not stored: moved again.
        self.curves.is_empty()
    }
}

/// Checks the curve features a move takes (mitcad#3223): earlier features
/// that make a curve, each once.
fn check_curves(ctx: &CheckContext<'_>, curves: &[FeatureUid]) -> Result<(), String> {
    for (i, uid) in curves.iter().enumerate() {
        if curves[..i].contains(uid) {
            return Err("a curve is listed more than once".to_owned());
        }
        if !ctx.feature(*uid)?.def.makes_curve() {
            return Err(
                "one of the curves to move is a feature that makes no curve: pick a helix \
                 curve, an intersection curve or another feature's 3D curve"
                    .to_owned(),
            );
        }
    }
    Ok(())
}

/// The curves of `curves` moved by the transform, in their order, as one
/// curve of the move `uid` (mitcad#3223): its pieces named `<move>:curve1`,
/// ... in order, as a Helix Curve names its own.
fn moved_curves<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    curves: &[FeatureUid],
    transform: &Transform,
) -> Result<Vec<PathCurve>, String> {
    let mut moved = Vec::new();
    for uid in curves {
        let curve = ctx.feature_curve(*uid)?;
        moved.extend(
            curve
                .iter()
                .map(|piece| crate::sketch::project::transform_curve(transform, &piece.curve)),
        );
    }
    let uid = ctx.uid;
    Ok(moved
        .into_iter()
        .enumerate()
        .map(|(i, curve)| PathCurve {
            name: format!("{uid}:curve{}", i + 1),
            curve,
        })
        .collect())
}

impl<K: Kernel> Evaluate<K> for MoveDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let transform =
            self.transform
                .resolve(ctx, self.context.as_ref(), Moving::Bodies(&self.bodies))?;
        let mut output = place_bodies(ctx, &self.bodies, &transform, self.copy)?;
        if !self.curves.is_empty() {
            output.extras.curve = Some(Arc::new(moved_curves(ctx, &self.curves, &transform)?));
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::store::ResultStore;
    use crate::test_support::{block, def};
    use crate::testing::MockKernel;
    use crate::{Document, FeatureStatus};

    fn near(a: Vec3, b: Vec3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-12)
    }

    /// From the model's frame onto a frame at (1, 2, 3) whose X is the
    /// model's Y and whose Z is the model's X (so its Y is the model's Z):
    /// each axis's unit point goes to the target's, and back again.
    #[test]
    fn frame_to_frame_takes_each_axis_onto_the_targets() {
        let model = (
            [0.0; 3],
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        );
        let turned = (
            [1.0, 2.0, 3.0],
            [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        );
        let there = frame_to_frame(model, turned);
        assert!(there.is_rigid());
        assert!(near(there.apply_point([0.0; 3]), [1.0, 2.0, 3.0]));
        assert!(near(there.apply_point([1.0, 0.0, 0.0]), [1.0, 3.0, 3.0]));
        assert!(near(there.apply_point([0.0, 1.0, 0.0]), [1.0, 2.0, 4.0]));
        assert!(near(there.apply_point([0.0, 0.0, 1.0]), [2.0, 2.0, 3.0]));
        let back = frame_to_frame(turned, model);
        for p in [[1.0, 3.0, 3.0], [2.0, 2.0, 3.0], [-4.0, 0.5, 7.0]] {
            assert!(near(back.apply_point(there.apply_point(p)), p));
        }
    }

    /// Point to Point as saved before its Origin (mitcad#5474) reads with
    /// Origin Point and writes back as it was; Origin Middle is written
    /// without `from`.
    #[test]
    fn point_to_point_reads_older_designs_with_origin_point() {
        let older = serde_json::json!({"type": "point_to_point",
            "from": {"body": "F1.b0", "vertex": "V{F1:side0|F1:side1|F1:top}"},
            "to": {"body": "F2.b0", "face": "F2:top"}});
        let spec: MoveSpec<String> = serde_json::from_value(older).unwrap();
        let MoveSpec::PointToPoint { from, origin, .. } = &spec else {
            panic!("{spec:?}");
        };
        assert!(from.is_some());
        assert_eq!(*origin, MoveOrigin::Point);
        let written = serde_json::to_value(&spec).unwrap();
        assert!(written.get("origin").is_none(), "{written}");
        assert!(written.get("from").is_some(), "{written}");
        let middle = serde_json::json!({"type": "point_to_point", "origin": "middle",
            "to": {"body": "F2.b0", "face": "F2:top"}});
        let spec: MoveSpec<String> = serde_json::from_value(middle).unwrap();
        let written = serde_json::to_value(&spec).unwrap();
        assert_eq!(written["origin"], "middle", "{written}");
        assert!(written.get("from").is_none(), "{written}");
    }

    /// What the feature's result says it moved its bodies by.
    fn moved(doc: &Document<MockKernel>, uid: FeatureUid) -> Option<Transform> {
        let result = doc.feature_result(uid).expect("a result");
        result.output.as_ref().expect("an output").moved
    }

    /// Move/Copy and Align keep the rigid motion they made, a copy too, and
    /// a Scale its scale, also in a result read back from the store.
    #[test]
    fn a_move_keeps_its_transform() {
        let folder = std::env::temp_dir().join(format!("mitcad-moved-{}", std::process::id()));
        let store = || ResultStore::new(&folder, "test build");
        let mut b = block();
        let mut add = |value: serde_json::Value| {
            let uid = b.doc.add_feature(&def(value), None).unwrap().uid;
            assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
            uid
        };
        let shift = serde_json::json!({"type": "translate_xyz", "x": 10, "y": 5, "z": 0});
        let shifted = add(serde_json::json!({"type": "move", "bodies": ["F2.b0"],
                                             "transform": shift}));
        let copied = add(
            serde_json::json!({"type": "move", "bodies": ["F2.b0"], "copy": true,
                                            "transform": shift}),
        );
        let aligned = add(serde_json::json!({"type": "align", "bodies": ["F2.b0"],
            "from": {"type": "point", "point": {"type": "fixed", "point": [1, 2, 3]}},
            "to": {"type": "point", "point": {"type": "origin"}}}));
        let scaled = add(serde_json::json!({"type": "scale", "bodies": ["F2.b0"],
            "point": {"type": "origin"}, "scale": {"type": "uniform", "factor": 2}}));
        let expected = [
            (shifted, Some(Transform::translation([10.0, 5.0, 0.0]))),
            (copied, Some(Transform::translation([10.0, 5.0, 0.0]))),
            (aligned, Some(Transform::translation([-1.0, -2.0, -3.0]))),
            (scaled, Some(Transform::scale([0.0; 3], [2.0; 3]))),
        ];
        for (uid, motion) in expected {
            assert_eq!(moved(&b.doc, uid), motion, "{uid}");
        }

        b.doc.set_result_store(Some(store()));
        b.doc.persist_results(Duration::ZERO);
        let mut opened = Document::from_json(&b.doc.to_json(), MockKernel::default()).unwrap();
        opened.set_result_store(Some(store()));
        opened.recompute();
        for (uid, motion) in expected {
            assert!(opened.stats().restored.contains(&uid), "{uid}");
            assert_eq!(moved(&opened, uid), motion, "{uid}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
