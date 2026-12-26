// SPDX-License-Identifier: MIT
//! Coordinate System (mitcad#1775): a frame of construction geometry with
//! its origin at a point and its axes along edges, axes or faces, named
//! `CoordinateSystem1`. Its datum is a plane with that frame (as a joint
//! origin's): x and y along the frame's X and Y, the normal along its Z,
//! so that sketches, joints and Align take it as a frame, and an export can
//! write the bodies in it (`coordinates: {"frame": ...}`, `exchange.rs`).
//!
//! - `origin`: a vertex, a construction point, the origin point, a circular
//!   edge's center (a straight edge's middle), a sketch point or the center
//!   of a sketch's circle or arc (mitcad#5478);
//! - `z_axis`: an edge, an axis, a plane's or planar face's normal, a
//!   cylinder's, cone's or torus's axis, a sketch circle's or arc's axis, a
//!   curve feature's straight curve, or a point (the direction from the
//!   origin to it, mitcad#5478); the component's Z when left out;
//! - `x_axis`: the same, turned square to Z (projected onto the plane
//!   normal to it); the component's X so turned when left out (its Y when X
//!   is along Z);
//! - `y_axis` (mitcad#5478): the same; with X and without Z, Z follows as X
//!   × Y and Y is turned square to X; with Z (or the component's Z) and
//!   without X, Y is turned square to Z and X follows as Y × Z. Two of the
//!   three axes at most;
//! - a straight edge points away from the origin: from its end nearer the
//!   origin to the other one, so that edges picked at a corner point into
//!   the body; another reference keeps its own direction (an edge's curve
//!   direction for a circle, a face's outward normal, a curve from its
//!   start to its end);
//! - `flip_z`, `flip_x` and `flip_y` turn their axis round and the axis
//!   that follows with it (Y with Z and X, Z with X and Y, X with Z and Y),
//!   so that the frame stays right-handed; the axis that follows takes no
//!   flip of its own. `offset` moves the origin along Z (mm) and `angle`
//!   turns X and Y about Z (radians), after the flips.
//!
//! The references are geometry of the feature's own component, in its
//! coordinates, as a joint origin's.

use serde::{Deserialize, Serialize};

use super::construction::{datum_kind, distinct, finite};
use super::geom_ref::{
    GeomRef, Resolver, Want, resolve_axis, resolve_curve, resolve_plane, resolve_point,
    resolve_surface,
};
use super::mapping::map_params;
use super::pattern::none;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
    is_false,
};
use crate::datum::{CurveGeometry, Datum, DatumKind, DatumPlane, SurfaceGeometry, Vec3};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use mitcad_model_base::internal::datum::LINEAR;
use mitcad_vec3::{add, cross, dot, norm, scale, sub, unit, unit_above};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoordinateSystemDef<P = ParamId> {
    /// The frame's origin: a point (see the module).
    pub origin: GeomRef,
    /// The direction of Z; the component's Z when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_axis: Option<GeomRef>,
    /// The direction of X, turned square to Z; the component's X when left
    /// out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis: Option<GeomRef>,
    /// Turns Z round.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_z: bool,
    /// Turns X round.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_x: bool,
    /// The direction of Y (mitcad#5478), given instead of Z or X: the
    /// other one follows (see the module).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis: Option<GeomRef>,
    /// Turns the Y axis given round.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_y: bool,
    /// Along Z, mm.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    /// About Z, radians.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
}

impl<P> CoordinateSystemDef<P> {
    pub const TYPE: &'static str = "coordinate_system";
    pub const BASE_NAME: &'static str = "CoordinateSystem";

    /// A frame at `origin` with the component's axes.
    pub fn at(origin: GeomRef) -> Self {
        Self {
            origin,
            z_axis: None,
            x_axis: None,
            flip_z: false,
            flip_x: false,
            y_axis: None,
            flip_y: false,
            offset: None,
            angle: None,
        }
    }

    map_params! {
        CoordinateSystemDef {
            origin: clone,
            z_axis: clone,
            x_axis: clone,
            flip_z: copy,
            flip_x: copy,
            y_axis: clone,
            flip_y: copy,
            offset: option,
            angle: option,
        }
    }

    fn axes(&self) -> impl Iterator<Item = &GeomRef> {
        self.z_axis.iter().chain(&self.x_axis).chain(&self.y_axis)
    }

    fn flips(&self) -> Flips {
        Flips {
            z: self.flip_z,
            x: self.flip_x,
            y: self.flip_y,
        }
    }
}

/// The flips of a frame's three axes (mitcad#5478).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Flips {
    pub z: bool,
    pub x: bool,
    pub y: bool,
}

/// The axis of a frame that follows from the other two (mitcad#5478): Y
/// unless a Y axis is given, then Z when X is given too, else X.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Follows {
    Y,
    Z,
    X,
}

fn follows(x_given: bool, y_given: bool) -> Follows {
    match (y_given, x_given) {
        (false, _) => Follows::Y,
        (true, true) => Follows::Z,
        (true, false) => Follows::X,
    }
}

/// The sine of the smallest angle between a Y axis and the axis it is
/// turned square to (mitcad#5478): unit directions closer to each other
/// than this lie along each other.
const ACROSS: f64 = 1e-9;

/// That all three axes are given (mitcad#5478).
const THREE_AXES: &str = "a frame takes two of its Z, X and Y axes: leave one of them out";

/// Checks the flips against the axis that follows (mitcad#5478): it takes
/// no flip of its own (Y's is refused; the default frame of Z and X has
/// none).
fn check_flips(follows: Follows, flips: Flips) -> Result<(), String> {
    match follows {
        Follows::Y if flips.y => {
            Err("Y follows from the Z and X axes: flip Z or X instead, or give a Y axis".to_owned())
        }
        Follows::Z if flips.z => {
            Err("Z follows from the X and Y axes: flip X or Y instead".to_owned())
        }
        Follows::X if flips.x => {
            Err("X follows from the Z and Y axes: flip Z or Y instead".to_owned())
        }
        _ => Ok(()),
    }
}

impl FeatureInfo for CoordinateSystemDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.origin.add_to(&mut references);
        for axis in self.axes() {
            axis.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.z_axis.is_some() && self.x_axis.is_some() && self.y_axis.is_some() {
            return Err(THREE_AXES.to_owned());
        }
        check_flips(
            follows(self.x_axis.is_some(), self.y_axis.is_some()),
            self.flips(),
        )?;
        check_frame(
            ctx,
            &self.origin,
            self.z_axis.as_ref(),
            self.x_axis.as_ref(),
        )?;
        if let Some(y) = &self.y_axis {
            check_direction(ctx, y)?;
        }
        distinct(&self.axes().collect::<Vec<_>>())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: a datum, made again.
        false
    }
}

/// Checks a frame's point and axes (see the module): also Move/Copy's
/// frames defined from references (mitcad#3223).
pub(crate) fn check_frame(
    ctx: &CheckContext<'_>,
    origin: &GeomRef,
    z_axis: Option<&GeomRef>,
    x_axis: Option<&GeomRef>,
) -> Result<(), String> {
    origin.check(ctx, Want::Point)?;
    let axes: Vec<&GeomRef> = z_axis.into_iter().chain(x_axis).collect();
    for axis in &axes {
        check_direction(ctx, axis)?;
    }
    distinct(&axes)
}

/// Checks that a reference can give an axis's direction: an axis or a line
/// (a straight or circular edge, a sketch line, circle or arc, a face of
/// revolution, a curve feature's straight curve), a plane (an origin or
/// construction plane, a planar face, a fixed plane), or a point (the
/// direction from the frame's origin to it, mitcad#5478: the origin point,
/// a construction point, a vertex, a sketch point, a fixed point).
pub(crate) fn check_direction(ctx: &CheckContext<'_>, reference: &GeomRef) -> Result<(), String> {
    match reference {
        GeomRef::Origin(_) => Ok(()),
        GeomRef::Datum(uid) => {
            let entry = ctx.feature(*uid)?;
            match datum_kind(&entry.def) {
                Some(_) => Ok(()),
                None => Err(format!(
                    "{} ({uid}) is not construction geometry",
                    entry.name
                )),
            }
        }
        // A face may be planar (its normal) or round about an axis; only
        // evaluation can tell.
        GeomRef::FixedPlane { .. } => reference.check(ctx, Want::Plane),
        GeomRef::Vertex { .. } | GeomRef::SketchPoint { .. } | GeomRef::FixedPoint(_) => {
            reference.check(ctx, Want::Point)
        }
        _ => reference.check(ctx, Want::Axis),
    }
}

/// Checks a construction plane's reference direction
/// (`perpendicular_at_point`, mitcad#2111): as [`check_direction`], but
/// without points. A frame's axis runs from the frame's origin to a point
/// (mitcad#5478); the plane's reference has no such origin of its own, so
/// a point there gives no direction.
pub(crate) fn check_reference_direction(
    ctx: &CheckContext<'_>,
    reference: &GeomRef,
) -> Result<(), String> {
    match reference {
        GeomRef::Origin(origin) if origin.kind() == DatumKind::Point => Err(format!(
            "{reference} is a point, which gives no direction for an axis"
        )),
        GeomRef::Datum(uid) => {
            let entry = ctx.feature(*uid)?;
            match datum_kind(&entry.def) {
                Some(DatumKind::Point) => Err(format!(
                    "{} is a construction point, which gives no direction for an axis",
                    entry.name
                )),
                _ => check_direction(ctx, reference),
            }
        }
        GeomRef::Vertex { .. } | GeomRef::SketchPoint { .. } | GeomRef::FixedPoint(_) => {
            reference.check(ctx, Want::Axis)
        }
        _ => check_direction(ctx, reference),
    }
}

/// The frame of a point and the directions of up to two of its three axes
/// (mitcad#5478, see the module; unit, as [`direction`] gives them): its
/// origin, its unit X and its unit Z, after the flips. Without a Y axis
/// as [`frame_of`].
pub(crate) fn frame_of_axes(
    origin: Vec3,
    z: Option<Vec3>,
    x: Option<Vec3>,
    y: Option<Vec3>,
    flips: Flips,
) -> Result<(Vec3, Vec3, Vec3), String> {
    check_flips(follows(x.is_some(), y.is_some()), flips)?;
    let turned = |v: Vec3, flip: bool| if flip { scale(v, -1.0) } else { v };
    let Some(y) = y else {
        return frame_of(origin, z, x, flips.z, flips.x);
    };
    match (z, x) {
        (Some(_), Some(_)) => Err(THREE_AXES.to_owned()),
        // Z follows from X and Y, Y turned square to X.
        (None, Some(x)) => {
            let x = turned(x, flips.x);
            let y = turned(y, flips.y);
            let z = unit_above(cross(x, y), ACROSS)
                .ok_or("the Y axis is along the X axis: pick a Y axis across it")?;
            Ok((origin, x, z))
        }
        // X follows from Z (the component's when left out) and Y, Y turned
        // square to Z.
        (z, None) => {
            let z = turned(z.unwrap_or([0.0, 0.0, 1.0]), flips.z);
            let y = unit_above(sub(y, scale(z, dot(y, z))), ACROSS)
                .ok_or("the Y axis is along the Z axis: pick a Y axis across it")?;
            let y = turned(y, flips.y);
            Ok((origin, cross(y, z), z))
        }
    }
}

/// The frame of a point and the directions its two axes give (unit, as
/// [`direction`] gives them; the component's Z and X when left out): its
/// origin, its unit X and its unit Z, X square to Z, after the flips. Also
/// Move/Copy's frames defined from references (mitcad#3223), whose
/// references may be in other components (mitcad#3432).
pub(crate) fn frame_of(
    origin: Vec3,
    z: Option<Vec3>,
    x: Option<Vec3>,
    flip_z: bool,
    flip_x: bool,
) -> Result<(Vec3, Vec3, Vec3), String> {
    let z = z.unwrap_or([0.0, 0.0, 1.0]);
    let z = if flip_z { scale(z, -1.0) } else { z };
    let x = match x {
        Some(along) => unit(sub(along, scale(z, dot(along, z))))
            .ok_or("the X axis is along the Z axis: pick an X axis across it")?,
        // The component's X turned square to Z (its Y when X is along
        // Z: the default axis of a plane).
        None => DatumPlane::from_normal(origin, z, Some([1.0, 0.0, 0.0])).x_axis,
    };
    let x = if flip_x { scale(x, -1.0) } else { x };
    Ok((origin, x, z))
}

/// A frame's origin moved `offset` (mm) along its unit Z and its unit X
/// turned `angle` (radians) about Z, right-handed (see the module): the
/// new origin and X. Also Move/Copy's frames (mitcad#3432).
pub(crate) fn offset_and_turned(
    origin: Vec3,
    x: Vec3,
    z: Vec3,
    offset: f64,
    angle: f64,
) -> (Vec3, Vec3) {
    let y = cross(z, x);
    let (sin, cos) = angle.sin_cos();
    (
        add(origin, scale(z, offset)),
        add(scale(x, cos), scale(y, sin)),
    )
}

impl<K: Kernel> Evaluate<K> for CoordinateSystemDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let origin = ctx.point(&self.origin)?;
        let mut along = |axis: &Option<GeomRef>| {
            axis.as_ref()
                .map(|reference| direction(ctx, reference, origin))
                .transpose()
        };
        let z = along(&self.z_axis)?;
        let x = along(&self.x_axis)?;
        let y = along(&self.y_axis)?;
        let (origin, x, z) = frame_of_axes(origin, z, x, y, self.flips())?;
        let angle = match self.angle {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        let offset = match self.offset {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        let (origin, x_axis) = offset_and_turned(origin, x, z, offset, angle);
        let datum = Datum::Plane(DatumPlane {
            origin,
            x_axis,
            y_axis: cross(z, x_axis),
        });
        Ok(FeatureOutput {
            datum: Some(finite(datum)?),
            ..FeatureOutput::default()
        })
    }
}

/// The unit direction a reference gives an axis of the frame (see the
/// module): a straight edge away from `origin`, a plane's normal, an axis's
/// direction. Also a construction plane's reference direction
/// (`perpendicular_at_point`, mitcad#2111). `origin` and what it gives
/// are in the coordinates the resolver reads in: Move/Copy's frames read
/// another component's geometry in that component (mitcad#3432).
pub(crate) fn direction(
    r: &mut impl Resolver,
    reference: &GeomRef,
    origin: Vec3,
) -> Result<Vec3, String> {
    let along = match reference {
        GeomRef::Face { .. } => {
            match resolve_surface(r, reference)? {
                SurfaceGeometry::Plane { normal, .. } => normal,
                SurfaceGeometry::Cylinder { axis, .. }
                | SurfaceGeometry::Cone { axis, .. }
                | SurfaceGeometry::Torus { axis, .. } => axis,
                _ => {
                    return Err(reference.error(|what| {
                    format!("{what} is neither planar nor round about an axis: it gives no direction")
                }));
                }
            }
        }
        GeomRef::Edge { .. } => match resolve_curve(r, reference)? {
            // From the end nearer the origin to the other one.
            CurveGeometry::Line { start, end } => {
                if norm(sub(end, origin)) < norm(sub(start, origin)) {
                    sub(start, end)
                } else {
                    sub(end, start)
                }
            }
            CurveGeometry::Circle { .. } => resolve_axis(r, reference)?.direction,
            CurveGeometry::Other { .. } => {
                return Err(reference.error(|what| {
                    format!("{what} is neither straight nor circular: it gives no direction")
                }));
            }
        },
        GeomRef::Origin(datum) if datum.kind() == DatumKind::Plane => {
            resolve_plane(r, reference)?.normal()
        }
        GeomRef::Origin(datum) if datum.kind() == DatumKind::Point => toward(r, reference, origin)?,
        GeomRef::FixedPlane { .. } => resolve_plane(r, reference)?.normal(),
        GeomRef::Datum(uid) => match r.datum(*uid)? {
            Datum::Plane(_) => resolve_plane(r, reference)?.normal(),
            Datum::Point(_) => toward(r, reference, origin)?,
            Datum::Axis(_) => resolve_axis(r, reference)?.direction,
        },
        GeomRef::Vertex { .. } | GeomRef::SketchPoint { .. } | GeomRef::FixedPoint(_) => {
            toward(r, reference, origin)?
        }
        _ => resolve_axis(r, reference)?.direction,
    };
    unit(along).ok_or_else(|| reference.error(|what| format!("{what} gives no direction")))
}

/// The direction from a frame's `origin` to a point (mitcad#5478): a point
/// as an axis's direction. A point at the origin gives none.
fn toward(r: &mut impl Resolver, reference: &GeomRef, origin: Vec3) -> Result<Vec3, String> {
    let along = sub(resolve_point(r, reference)?, origin);
    if norm(along) > LINEAR {
        Ok(along)
    } else {
        Err(reference.error(|what| {
            format!(
                "{what} is at the frame's origin: it gives no direction, pick a point away from it"
            )
        }))
    }
}
