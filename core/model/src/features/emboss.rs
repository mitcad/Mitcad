// SPDX-License-Identifier: MIT
//! Emboss (mitcad#458): profiles of a sketch, texts too, raised from a face
//! or sunk into it by a depth. On a planar face, or the sketch plane when
//! no face is named, the profiles are extruded from the face's plane out of
//! the material (raise, joined) or into it (sink, cut). On a cylindrical
//! face they are wrapped onto the cylinder: laid out by arc length around
//! it, not projected, and raised or sunk radially, so that a profile keeps
//! its widths on the face and its walls stand at right angles to it.
//!
//! Projection (mitcad#1091): on any face, the profiles are projected onto
//! it along the sketch normal or a `direction` and raised from it or sunk
//! into it along its normals, so the top follows the face (an offset of the
//! projected region). Spheres, tori and free-form faces always take it; a
//! planar, cylindrical or conical face takes it with `projection` or a
//! `direction`.
//!
//! Wrap offsets (mitcad#1259): profiles wrapped onto a cylinder or a cone
//! can be moved from where the sketch places them, `along_axis` (a length
//! along the face's axis), `around_angle` (about the axis) and
//! `rotation_angle` (turned on the face about their middle). Absent, they
//! are 0 and the wrap is the sketch's. A sketch on a general cone or
//! cylinder (mitcad#4312) takes them in the face's development
//! ([`WrapOffsets::developed`]): along its straight lines, about the axis
//! of the cone or cylinder of revolution that fits it best along the
//! sketch origin's line, and turned about their middle; its taper moves
//! the top's loops on the face's development moved by the depth.
//!
//! Taper (mitcad#1547): `taper_angle` tilts the walls from the normals,
//! signed as an extrusion's taper: positive widens the profiles away from
//! the face (the top, or a sink's floor, larger than the foot), negative
//! narrows them. On a plane or the sketch plane it is the extrusion's
//! taper; wrapped, the top's boundary moves within the top surface by
//! `depth tan(taper)`; projected, the region moves so in the sketch plane
//! before it is projected onto the face and grown (the kernel's specs).
//!
//! Several faces (mitcad#4633): `more_faces`, further faces of the face's
//! body, take the profiles projected onto all of them together, so that a
//! profile may cross the edges between them (a revolved free-form body's
//! faces); the raised or sunk shape follows each face's normals and is one
//! solid. A wrap and a planar face keep taking one face. The modes
//! `new_body` and `new_component` make the raised shape a body or a
//! component of its own instead of joining it.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use super::extrude::{
    Operation, ProfileRef, apply_operation, check_participants, check_profiles, participant_bodies,
    profile_references, profile_regions_on_faces, profile_set,
};
use super::face_refs::{add_faces, check_faces};
use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::reference::FaceRef;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
    ToolUse, is_false,
};
use crate::datum::rotate;
use crate::ids::BodyUid;
use crate::kernel::{
    Axis, Bound, EmbossProjectSpec, EmbossWrapSpec, ExtrudeFeatureSpec, ExtrudeSide, ExtrudeStart,
    Kernel, Plane, SideEnd, Target,
};
use crate::parameters::ParamId;
use crate::profile::{ProfileRegion, SketchFrame};
use crate::topo::FaceName;
use mitcad_vec3::{add, dot, scale, sub, unit};

/// Whether the profiles stand up from the face or go down into it, and
/// what becomes of the raised shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbossMode {
    /// Out of the material, joined to the body.
    #[default]
    Raise,
    /// Into the material, cut from the body.
    Sink,
    /// Out of the material as a raise, made a body of its own; the face's
    /// body is left as it is (mitcad#4633).
    NewBody,
    /// Out of the material as a raise, made a body of a new component
    /// (mitcad#4633).
    NewComponent,
}

impl EmbossMode {
    fn is_raise(&self) -> bool {
        *self == Self::Raise
    }

    /// Whether the profiles go out of the material (every mode but Sink).
    pub fn raises(self) -> bool {
        self != Self::Sink
    }

    /// The operation the tool takes part in.
    pub fn operation(self) -> Operation {
        match self {
            Self::Raise => Operation::Join,
            Self::Sink => Operation::Cut,
            Self::NewBody => Operation::NewBody,
            Self::NewComponent => Operation::NewComponent,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct EmbossDef<P = ParamId> {
    /// Regions of one sketch, a set (as an extrusion's): the glyphs of its
    /// texts bound regions too.
    #[serde(deserialize_with = "profile_set")]
    pub profiles: Vec<ProfileRef>,
    /// The face the profiles are raised from or sunk into: a planar face,
    /// a cylindrical or conical face they are wrapped onto, or any other
    /// face they are projected onto. None: the sketch plane, raised along
    /// the sketch normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<FaceRef>,
    pub depth: P,
    #[serde(default, skip_serializing_if = "EmbossMode::is_raise")]
    pub mode: EmbossMode,
    /// The bodies it joins or cuts; empty for the face's body, or all
    /// bodies without a face.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<BodyUid>,
    /// The profiles projected onto the face (mitcad#1091) instead of
    /// wrapped onto a cylinder or cone or extruded from a plane. Faces of
    /// other kinds always take them so.
    #[serde(default, skip_serializing_if = "is_false")]
    pub projection: bool,
    /// The direction the profiles are projected along instead of the sketch
    /// normal: an axis, an edge or a sketch line, or a plane or planar face
    /// (its normal). Implies the projection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<GeomRef>,
    /// A wrap's profiles moved along the face's axis (mitcad#1259), in its
    /// direction; absent: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along_axis: Option<P>,
    /// A wrap's profiles turned about the face's axis, right-handed about
    /// its direction (radians); absent: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub around_angle: Option<P>,
    /// A wrap's profiles turned on the face about the middle of their
    /// bounds, counter-clockwise in the sketch (radians); absent: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_angle: Option<P>,
    /// The walls tilted from the face's normals (mitcad#1547), radians:
    /// positive widens the profiles away from the face, as an extrusion's
    /// taper; absent: 0, the walls along the normals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taper_angle: Option<P>,
    /// Further faces of the face's body (mitcad#4633) the profiles are
    /// projected onto together with `face`: a profile may cross the edges
    /// between them. Implies the projection; empty: `face` alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more_faces: Vec<FaceName>,
    /// Keep Appearances of a raise joined to several bodies (mitcad#5765,
    /// as an extrusion's join, mitcad#5763): where the join merges several
    /// existing bodies into one, the faces of the bodies merged into it
    /// keep their looks. Left out or false: the joined body shows its own
    /// look alone; the other modes bring no other body's faces.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_appearances: bool,
}

impl<P> EmbossDef<P> {
    pub const TYPE: &'static str = "emboss";
    pub const BASE_NAME: &'static str = "Emboss";

    map_params! {
        EmbossDef {
            profiles: clone,
            face: clone,
            depth: param,
            mode: copy,
            participants: clone,
            projection: copy,
            direction: clone,
            along_axis: option,
            around_angle: option,
            rotation_angle: option,
            taper_angle: option,
            more_faces: clone,
            keep_appearances: copy,
        }
    }

    /// Whether the profiles are projected whatever the face (a planar,
    /// cylindrical or conical face otherwise takes them its own way);
    /// several faces always take them so (mitcad#4633).
    fn projects(&self) -> bool {
        self.projection || self.direction.is_some() || !self.more_faces.is_empty()
    }

    /// The bodies it works on when none are listed: the face's; none for a
    /// new body or component.
    fn default_participants(&self) -> Vec<BodyUid> {
        if self.mode.operation().makes_bodies() {
            Vec::new()
        } else if self.participants.is_empty() {
            self.face.iter().map(|f| f.body).collect()
        } else {
            self.participants.clone()
        }
    }
}

impl FeatureInfo for EmbossDef {
    fn references(&self) -> References {
        let mut references = References::default();
        profile_references(&self.profiles, &mut references);
        if let Some(face) = &self.face {
            face.add_references(&mut references);
        }
        add_faces(&mut references, &self.more_faces);
        for body in &self.participants {
            references.body(*body);
        }
        if let Some(direction) = &self.direction {
            direction.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_profiles(ctx, &self.profiles)?;
        if let Some(face) = &self.face {
            face.check(ctx)?;
            if !self.more_faces.is_empty() {
                // Each face of the body once (mitcad#4633).
                let all: Vec<FaceName> = std::iter::once(face.face.clone())
                    .chain(self.more_faces.iter().cloned())
                    .collect();
                check_faces(ctx, &all, "faces to emboss")?;
            }
        } else if self.projects() {
            return Err(
                "a projected emboss needs the face to project the profiles onto".to_owned(),
            );
        }
        if let Some(direction) = &self.direction {
            direction
                .check(ctx, Want::Axis)
                .or_else(|_| direction.check(ctx, Want::Plane))
                .map_err(|e| format!("the projection direction: {e}"))?;
        }
        check_participants(ctx, self.mode.operation(), &self.participants)
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let depth = value(self.depth);
        if !(depth > 0.0 && depth.is_finite()) {
            return Err(format!(
                "the emboss depth must be greater than zero, got {depth}"
            ));
        }
        for (slot, name) in [
            (self.along_axis, "along the axis"),
            (self.around_angle, "around the axis"),
            (self.rotation_angle, "rotation"),
        ] {
            if let Some(id) = slot
                && !value(id).is_finite()
            {
                return Err(format!("the wrap's offset {name} is not a number"));
            }
        }
        if let Some(id) = self.taper_angle {
            check_taper(value(id))?;
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        // A sink can cut a body into pieces.
        true
    }

    fn tool_use(&self) -> Option<ToolUse> {
        Some(ToolUse {
            operation: self.mode.operation(),
            participants: self.default_participants(),
        })
    }

    fn keeps_merged_appearances(&self) -> bool {
        self.keep_appearances && self.mode.operation() == Operation::Join
    }

    fn profiles(&self) -> &[ProfileRef] {
        &self.profiles
    }

    fn new_component(&self) -> bool {
        self.mode == EmbossMode::NewComponent
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::by_operation(self.mode.operation(), &self.default_participants())
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for EmbossDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let depth = ctx.param(self.depth)?;
        let offsets = WrapOffsets {
            along: optional_param(ctx, self.along_axis)?,
            around: optional_param(ctx, self.around_angle)?,
            rotation: optional_param(ctx, self.rotation_angle)?,
        };
        if !(depth > 0.0 && depth.is_finite()) {
            return Err(format!(
                "the emboss depth must be greater than zero, got {depth}"
            ));
        }
        if !offsets.is_finite() {
            return Err("the wrap's offsets must be numbers".to_owned());
        }
        let taper = optional_param(ctx, self.taper_angle)?;
        check_taper(taper)?;
        let (sketch, regions) = profile_regions_on_faces(ctx, &self.profiles)?;
        let operation = self.mode.operation();
        let participants = participant_bodies(ctx, operation, &self.default_participants())?;
        // A sketch on a cylindrical or conical face (mitcad#1768): its
        // profiles raised or sunk on that face, moved by the wrap's offsets.
        if let Some(development) = &sketch.developed {
            if self.face.is_some() || self.projects() {
                return Err(
                    "a sketch on a curved face is embossed on that face: no face, projection or \
                     direction of its own"
                        .to_owned(),
                );
            }
            let raise = self.mode.raises();
            // A general cone or cylinder (mitcad#4290) is mapped by the
            // sketch points themselves: the offsets move the profiles in
            // its development (mitcad#4312).
            if let Some(ruled) = development.surface.ruled() {
                let regions = offsets.developed(development, ruled, &regions)?;
                let tool = super::developed::wrapped_regions(
                    ctx,
                    development,
                    &regions,
                    depth,
                    raise,
                    taper,
                )?;
                return apply_operation(ctx, operation, participants, tool, "emboss");
            }
            let axis = Axis {
                origin: development.origin,
                direction: development.axis,
            };
            let (frame, regions) = offsets.placed(development.frame, &regions, &axis);
            let moved = crate::developed::Development {
                frame,
                ..(**development).clone()
            };
            let tool =
                super::developed::wrapped_regions(ctx, &moved, &regions, depth, raise, taper)?;
            return apply_operation(ctx, operation, participants, tool, "emboss");
        }
        let tool = self.tool(ctx, sketch.frame, &regions, depth, offsets, taper)?;
        apply_operation(ctx, operation, participants, tool, "emboss")
    }
}

/// Sketch normals within this of a plane's normal count as parallel, and
/// within this of right angles to a cylinder's axis as along it.
const PARALLEL: f64 = 1e-9;
const ALONG_AXIS: f64 = 1e-6;

/// A taper angle (mitcad#1547): a number strictly between -90 and 90
/// degrees.
fn check_taper(taper: f64) -> Result<(), String> {
    if taper.is_finite() && taper.abs() < std::f64::consts::FRAC_PI_2 - 1e-9 {
        Ok(())
    } else {
        Err(format!(
            "the emboss's taper angle must lie between -90 and 90 degrees, got {} deg",
            taper.to_degrees()
        ))
    }
}

/// The value of an optional slot, 0 without one.
fn optional_param<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    slot: Option<ParamId>,
) -> Result<f64, String> {
    slot.map_or(Ok(0.0), |id| ctx.param(id))
}

/// The direction Along Axis counts along and Around turns about
/// (mitcad#1259): the face's axis as a unit vector, pointing towards +Z of
/// the component, else (an axis across Z) towards +Y, else +X. The face's
/// own axis may point either way (an extruded rod's cylinder has its axis
/// against the extrusion), so a positive Along Axis moves up a rod however
/// it was made.
pub(crate) fn counted(direction: [f64; 3]) -> [f64; 3] {
    let d = unit(direction).unwrap_or(direction);
    let flip = if d[2].abs() > 1e-9 {
        d[2] < 0.0
    } else if d[1].abs() > 1e-9 {
        d[1] < 0.0
    } else {
        d[0] < 0.0
    };
    if flip { d.map(|v| -v) } else { d }
}

/// Where wrapped profiles go beyond where the sketch places them
/// (mitcad#1259): `along` the face's axis (mm, in the [`counted`]
/// direction), `around` it (radians, right-handed about that direction) and
/// turned by `rotation` on the face about the middle of their bounds
/// (radians, counter-clockwise in the sketch). All 0: the sketch's wrap.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct WrapOffsets {
    pub along: f64,
    pub around: f64,
    pub rotation: f64,
}

impl WrapOffsets {
    fn is_zero(&self) -> bool {
        self.along == 0.0 && self.around == 0.0 && self.rotation == 0.0
    }

    fn is_finite(&self) -> bool {
        self.along.is_finite() && self.around.is_finite() && self.rotation.is_finite()
    }

    /// The sketch frame and regions that wrap where the offsets put them,
    /// about and along `axis`. The rotation turns the regions in the sketch
    /// (on the face's development, so the profiles keep their shape on the
    /// face); Along Axis and Around move the sketch's frame, as moving the
    /// sketch would: along the axis and about it, which on a cylinder moves
    /// the wrapped profiles rigidly and on a cone lays them against it at
    /// the new height (the frame's origin is where the development is laid
    /// against the cone). The inputs are not changed.
    pub(crate) fn placed<'r>(
        &self,
        frame: SketchFrame,
        regions: &'r [ProfileRegion],
        axis: &Axis,
    ) -> (SketchFrame, Cow<'r, [ProfileRegion]>) {
        if self.is_zero() {
            return (frame, Cow::Borrowed(regions));
        }
        let regions = if self.rotation == 0.0 {
            Cow::Borrowed(regions)
        } else {
            let centre = middle(regions);
            Cow::Owned(
                regions
                    .iter()
                    .map(|r| r.rotated(centre, self.rotation))
                    .collect(),
            )
        };
        let direction = counted(axis.direction);
        let turn = |v: [f64; 3]| rotate(v, direction, self.around);
        let from_axis = sub(frame.origin, axis.origin);
        let origin = add(
            add(axis.origin, turn(from_axis)),
            scale(direction, self.along),
        );
        let frame = SketchFrame {
            origin,
            x_axis: turn(frame.x_axis),
            y_axis: turn(frame.y_axis),
        };
        (frame, regions)
    }
}

impl WrapOffsets {
    /// The regions where the offsets put them on a general cone or
    /// cylinder (mitcad#4312), moved in its development (where the sketch
    /// points are the face's): turned by `rotation` about their middle,
    /// moved `along` the sketch's y axis (the face's straight line through
    /// the sketch's origin, away from a cone's apex) and turned `around`
    /// the axis of the cylinder or cone of revolution that fits the face
    /// best along that line (its normal turning as the face's does there):
    /// on a general cylinder they move across its lines by the angle times
    /// that cylinder's radius, on a general cone they turn about its apex
    /// by the angle times the sine of that cone's half angle, as on a
    /// cylinder or a cone of revolution, right-handed about the axis
    /// counted as Along Axis counts ([`counted`]). The inputs are not
    /// changed; a face flat along that line has no axis to turn about.
    pub(crate) fn developed<'r>(
        &self,
        development: &crate::developed::Development,
        ruled: &crate::developed::Ruled,
        regions: &'r [ProfileRegion],
    ) -> Result<Cow<'r, [ProfileRegion]>, String> {
        if self.is_zero() {
            return Ok(Cow::Borrowed(regions));
        }
        let mut moved: Vec<ProfileRegion> = regions.to_vec();
        if self.rotation != 0.0 {
            let centre = middle(regions);
            moved = moved
                .iter()
                .map(|r| r.rotated(centre, self.rotation))
                .collect();
        }
        if self.along != 0.0 {
            moved = moved
                .iter()
                .map(|r| r.translated([0.0, self.along]))
                .collect();
        }
        if self.around != 0.0 {
            let nu = ruled.turn_rate(0.0);
            let flat = match ruled.apex_image() {
                Some(_) => nu.abs() < 1e-9,
                None => nu.abs() * ruled.size < 1e-9,
            };
            if flat {
                return Err(
                    "the face is flat along its straight line through the sketch's origin, so \
                     there is no axis to turn the profiles about: leave Around at 0 and move \
                     them in the sketch"
                        .to_owned(),
                );
            }
            moved = match ruled.apex_image() {
                // The radius 1 / nu: around the axis by the angle.
                None => moved
                    .iter()
                    .map(|r| r.translated([self.around / nu, 0.0]))
                    .collect(),
                Some(apex) => {
                    // The cone of revolution of half angle acot(|nu|)
                    // along the line: its axis from the apex, and its turn
                    // in the development (towards the sketch's +x when
                    // positive, a clockwise turn in the sketch).
                    let (line, normal) = (development.frame.y_axis, development.frame.normal());
                    let root = (1.0 + nu * nu).sqrt();
                    let axis = scale(sub(scale(line, nu), normal), nu.signum() / root);
                    let counted_way = if dot(counted(axis), axis) > 0.0 {
                        1.0
                    } else {
                        -1.0
                    };
                    let turn = self.around * nu.signum() * counted_way / root;
                    moved.iter().map(|r| r.rotated(apex, -turn)).collect()
                }
            };
        }
        Ok(Cow::Owned(moved))
    }
}

/// The middle of the regions' bounds, in sketch coordinates.
fn middle(regions: &[ProfileRegion]) -> [f64; 2] {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for region in regions {
        let (low, high) = region.bounds();
        for i in 0..2 {
            min[i] = min[i].min(low[i]);
            max[i] = max[i].max(high[i]);
        }
    }
    if min[0] > max[0] || min[1] > max[1] {
        return [0.0, 0.0];
    }
    [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0]
}

/// The tool of profiles wrapped onto a cylindrical face by arc length, or
/// onto a conical one by its development (mitcad#473; from a sketch plane
/// parallel to the cone's axis or tangent to the cone, mitcad#5404),
/// raised out of the material by `depth` or sunk into it; None for a face
/// of another kind.
/// Emboss and Extrude's `wrap` build it alike; Emboss moves the profiles
/// by its `offsets` (mitcad#1259) and tilts the walls by its `taper`
/// (mitcad#1547, radians); Extrude passes neither.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wrapped_tool<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    frame: SketchFrame,
    regions: &[ProfileRegion],
    face: &FaceRef,
    depth: f64,
    raise: bool,
    offsets: WrapOffsets,
    taper: f64,
) -> Result<Option<K::Shape>, String> {
    let normal = frame.normal();
    let shape = ctx.surface_body(face.body)?;
    let found = ctx.face_on(face.body, &shape, &face.face)?;
    if let Ok(cylinder) = ctx.kernel.face_cylinder(&shape, &found) {
        let axis = cylinder.axis;
        if dot(normal, axis.direction).abs() > ALONG_AXIS {
            return Err(format!(
                "to wrap onto face {}, the sketch plane must be parallel to the \
                 cylinder's axis",
                face.face
            ));
        }
        // Out of the material: away from the axis on an outer face,
        // towards it on a bore's wall.
        let outwards = if cylinder.internal { -1.0 } else { 1.0 };
        let along = if raise { outwards } else { -outwards };
        let to_radius = cylinder.radius + along * depth;
        if to_radius <= cylinder.radius * 1e-6 {
            return Err(format!(
                "the depth {depth} mm reaches the axis of face {} (radius {} mm)",
                face.face, cylinder.radius
            ));
        }
        let (frame, regions) = offsets.placed(frame, regions, &axis);
        let spec = EmbossWrapSpec {
            feature: ctx.uid,
            frame,
            regions: &regions,
            axis,
            radius: cylinder.radius,
            to_radius,
            half_angle: 0.0,
            taper,
        };
        return ctx
            .kernel
            .wrapped_emboss(&spec)
            .map(Some)
            .map_err(|e| e.to_string());
    }
    if let Ok(cone) = ctx.kernel.face_cone(&shape, &found) {
        // Parallel to the axis, or tangent to the cone (mitcad#5404): the
        // normal at the half angle from right angles to the axis, as the
        // cone's normals are, so the plane is the cone's development along
        // the generator it touches (the kernel lays the profiles from it).
        let slant = dot(normal, cone.axis).abs();
        let tangent = (slant - cone.half_angle.sin()).abs() <= ALONG_AXIS;
        if slant > ALONG_AXIS && !tangent {
            return Err(format!(
                "to wrap onto face {}, the sketch plane must be parallel to the cone's axis \
                 or tangent to the cone",
                face.face
            ));
        }
        let axis = Axis {
            origin: cone.apex,
            direction: cone.axis,
        };
        let (frame, regions) = offsets.placed(frame, regions, &axis);
        // The cone's radius at the height of the sketch's origin.
        let from: [f64; 3] = std::array::from_fn(|i| frame.origin[i] - cone.apex[i]);
        let height = dot(from, cone.axis);
        let radius = height * cone.half_angle.tan();
        if radius.is_nan() || radius <= 0.0 {
            return Err(format!(
                "to wrap onto face {}, the sketch's origin must lie beside the cone, not \
                 beyond its apex",
                face.face
            ));
        }
        let outwards = if cone.internal { -1.0 } else { 1.0 };
        let offset = if raise { outwards } else { -outwards } * depth;
        if radius + offset * cone.half_angle.cos() <= radius * 1e-6 {
            return Err(format!(
                "the depth {depth} mm reaches the axis of face {}",
                face.face
            ));
        }
        let spec = EmbossWrapSpec {
            feature: ctx.uid,
            frame,
            regions: &regions,
            axis,
            radius,
            to_radius: radius + offset,
            half_angle: cone.half_angle,
            taper,
        };
        return ctx
            .kernel
            .wrapped_emboss(&spec)
            .map(Some)
            .map_err(|e| e.to_string());
    }
    Ok(None)
}

impl EmbossDef {
    /// The tool body: the profiles extruded from a plane, wrapped onto a
    /// cylinder and grown radially, or projected onto the face and grown
    /// along its normals; faces named after the feature. The walls tilt by
    /// `taper` (radians, mitcad#1547).
    fn tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        frame: SketchFrame,
        regions: &[ProfileRegion],
        depth: f64,
        offsets: WrapOffsets,
        taper: f64,
    ) -> Result<K::Shape, String> {
        let normal = frame.normal();
        let raise = self.mode.raises();
        // Along Axis, Around and Rotation move wrapped profiles only.
        let unwrapped = || {
            if offsets.is_zero() {
                Ok(())
            } else {
                Err(
                    "Along Axis, Around and Rotation move only profiles wrapped onto a \
                     cylindrical or conical face"
                        .to_owned(),
                )
            }
        };
        let Some(face) = &self.face else {
            unwrapped()?;
            // From the sketch plane, raised along its normal.
            let direction = if raise { normal } else { normal.map(|v| -v) };
            return self.extrude(
                ctx,
                frame,
                regions,
                direction,
                ExtrudeStart::Offset(0.0),
                depth,
                taper,
            );
        };
        if self.projects() {
            unwrapped()?;
            return self.projected(ctx, frame, regions, face, depth, raise, taper);
        }
        if let Some(tool) = wrapped_tool(ctx, frame, regions, face, depth, raise, offsets, taper)? {
            return Ok(tool);
        }
        unwrapped()?;
        let shape = ctx.surface_body(face.body)?;
        let found = ctx.face_on(face.body, &shape, &face.face)?;
        let Ok(plane) = ctx.kernel.face_plane(&shape, &found) else {
            // A sphere, a torus, a free-form face: projected (mitcad#1091).
            return self.projected(ctx, frame, regions, face, depth, raise, taper);
        };
        // Along the sketch normal, out of the material or into it.
        let facing = dot(normal, plane.normal);
        if facing.abs() < ALONG_AXIS {
            return Err(format!(
                "the sketch plane stands at right angles to face {}",
                face.face
            ));
        }
        let out = if facing > 0.0 {
            normal
        } else {
            normal.map(|v| -v)
        };
        let direction = if raise { out } else { out.map(|v| -v) };
        let start = if facing.abs() > 1.0 - PARALLEL {
            let offset: [f64; 3] = std::array::from_fn(|i| plane.origin[i] - frame.origin[i]);
            ExtrudeStart::Offset(dot(offset, normal) + 0.0)
        } else {
            // The profiles projected along the sketch normal onto the
            // face's plane.
            ExtrudeStart::Object(Bound {
                target: Target::Plane(Plane {
                    origin: plane.origin,
                    normal: plane.normal,
                }),
                offset: 0.0,
            })
        };
        self.extrude(ctx, frame, regions, direction, start, depth, taper)
    }

    /// The tool of the profiles projected onto the face along the sketch
    /// normal or the direction and grown along the face's normals
    /// (mitcad#1091), the walls tilted by `taper` (mitcad#1547).
    #[allow(clippy::too_many_arguments)]
    fn projected<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        frame: SketchFrame,
        regions: &[ProfileRegion],
        face: &FaceRef,
        depth: f64,
        raise: bool,
        taper: f64,
    ) -> Result<K::Shape, String> {
        let direction = match &self.direction {
            Some(reference) => direction_of(ctx, reference)?,
            None => frame.normal(),
        };
        if dot(direction, frame.normal()).abs() < ALONG_AXIS {
            return Err(
                "the projection direction lies in the sketch plane: it must cross it".to_owned(),
            );
        }
        let shape = ctx.surface_body(face.body)?;
        let found = ctx.face_on(face.body, &shape, &face.face)?;
        // The further faces of the same body (mitcad#4633), followed as the
        // first one is when the body changes.
        let more = ctx.faces_on(face.body, &shape, &self.more_faces)?;
        let spec = EmbossProjectSpec {
            feature: ctx.uid,
            frame,
            regions,
            body: &shape,
            face: &found,
            more_faces: &more,
            direction,
            depth: if raise { depth } else { -depth },
            taper,
        };
        ctx.kernel.projected_emboss(&spec).map_err(|e| {
            let inner = crate::notice::FeatureError::from_text(&e.to_string());
            let (message, detail) = if self.more_faces.is_empty() {
                (
                    format!("to project onto the face: {}", inner.message),
                    format!("to project onto face {}: {}", face.face, inner.agent_text()),
                )
            } else {
                let names: Vec<String> = std::iter::once(&face.face)
                    .chain(&self.more_faces)
                    .map(ToString::to_string)
                    .collect();
                (
                    format!("to project onto the faces: {}", inner.message),
                    format!(
                        "to project onto faces {}: {}",
                        names.join(", "),
                        inner.agent_text()
                    ),
                )
            };
            crate::notice::FeatureError {
                message,
                detail,
                places: inner.places,
            }
            .with_places(
                std::iter::once(&face.face)
                    .chain(&self.more_faces)
                    .map(|name| crate::notice::NoticePlace::face(name.to_string())),
            )
            .text()
        })
    }

    /// The profiles extruded `depth` along `direction`, tapered by `taper`
    /// (radians, positive widening: the extrusion's taper, mitcad#1547).
    #[allow(clippy::too_many_arguments)]
    fn extrude<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        frame: SketchFrame,
        regions: &[ProfileRegion],
        direction: [f64; 3],
        start: ExtrudeStart<K::Shape>,
        depth: f64,
        taper: f64,
    ) -> Result<K::Shape, String> {
        let spec = ExtrudeFeatureSpec {
            feature: ctx.uid,
            frame,
            regions,
            direction,
            start,
            side1: ExtrudeSide {
                end: SideEnd::Distance(depth),
                taper,
                thin: None,
                walls: None,
            },
            side2: None,
            direction_by_offset: false,
        };
        ctx.kernel.extrude_feature(&spec).map_err(|e| e.to_string())
    }
}

/// The unit vector of a projection's direction: an axis's (an edge, a
/// sketch line, a face of revolution), else a plane's normal (a planar
/// face, an origin or construction plane).
fn direction_of<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    reference: &GeomRef,
) -> Result<[f64; 3], String> {
    let along = match ctx.axis(reference) {
        Ok(axis) => axis.direction,
        Err(not_axis) => match ctx.plane(reference) {
            Ok(plane) => plane.normal(),
            Err(_) => return Err(format!("the projection direction: {not_axis}")),
        },
    };
    unit(along).ok_or_else(|| "the projection direction has no length".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{ProfileLoop, ProfileSegment, SegmentGeometry};

    /// A rectangle from `min` to `max` in sketch coordinates.
    fn rectangle(min: [f64; 2], max: [f64; 2]) -> ProfileRegion {
        let corners = [min, [max[0], min[1]], max, [min[0], max[1]]];
        let keys = ["c1[c4,c2]", "c2[c1,c3]", "c3[c2,c4]", "c4[c3,c1]"];
        ProfileRegion {
            key: "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
                .parse()
                .unwrap(),
            loops: vec![ProfileLoop {
                segments: (0..4)
                    .map(|i| ProfileSegment {
                        key: keys[i].parse().unwrap(),
                        geometry: SegmentGeometry::Line {
                            start: corners[i],
                            end: corners[(i + 1) % 4],
                        },
                    })
                    .collect(),
            }],
        }
    }

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    /// The XZ plane (sketch y along -Z, normal +Y) through the Z axis, as a
    /// sketch beside a rod along Z.
    const XZ: SketchFrame = SketchFrame {
        origin: [0.0, 0.0, 0.0],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 0.0, -1.0],
    };
    const Z: Axis = Axis {
        origin: [0.0, 0.0, 0.0],
        direction: [0.0, 0.0, 1.0],
    };

    /// mitcad#1259: no offsets leave the sketch's frame and regions as
    /// they are (borrowed, not copied).
    #[test]
    fn zero_offsets_are_the_sketchs_wrap() {
        let regions = [rectangle([-2.0, -10.0], [2.0, -2.0])];
        let (frame, placed) = WrapOffsets::default().placed(XZ, &regions, &Z);
        assert_eq!(frame, XZ);
        assert!(matches!(placed, Cow::Borrowed(_)));
        assert_eq!(&*placed, &regions[..]);
    }

    /// A 4 x 8 rectangle from z = 2 to 10 on the +Y side of the Z axis,
    /// moved 10 along the axis, a quarter turn around it and a quarter turn
    /// on the face: 8 across and 4 along about its middle, which is at z =
    /// 16 on the -X side (the sketch normal there), where it wraps.
    #[test]
    fn offsets_move_the_frame_and_turn_the_regions() {
        let quarter = std::f64::consts::FRAC_PI_2;
        let regions = [rectangle([-2.0, -10.0], [2.0, -2.0])];
        let offsets = WrapOffsets {
            along: 10.0,
            around: quarter,
            rotation: quarter,
        };
        let (frame, placed) = offsets.placed(XZ, &regions, &Z);
        assert!(near(frame.origin, [0.0, 0.0, 10.0]), "{frame:?}");
        assert!(near(frame.x_axis, [0.0, 1.0, 0.0]), "{frame:?}");
        assert!(near(frame.y_axis, [0.0, 0.0, -1.0]), "{frame:?}");
        assert!(near(frame.normal(), [-1.0, 0.0, 0.0]), "{frame:?}");
        let (min, max) = placed[0].bounds();
        assert!(
            near([min[0], min[1], 0.0], [-4.0, -8.0, 0.0])
                && near([max[0], max[1], 0.0], [4.0, -4.0, 0.0]),
            "{min:?} {max:?}"
        );
        assert_eq!(placed[0].key, regions[0].key);
        // The middle on the axis at z = 16, the sketch turned to face -X.
        assert!(near(frame.point([0.0, -6.0]), [0.0, 0.0, 16.0]));
        // The input regions are not changed.
        assert_eq!(regions[0], rectangle([-2.0, -10.0], [2.0, -2.0]));
    }

    /// A sketch plane beside the axis (y = 5) turned half a turn about it
    /// lies at y = -5, facing the other way. Along Axis counts towards +Z
    /// whichever way the face's axis points (an extruded rod's points down):
    /// the frame moves up along a reversed axis too, and Around turns
    /// right-handed about +Z.
    #[test]
    fn around_turns_a_plane_beside_the_axis_and_along_counts_up() {
        let beside = SketchFrame {
            origin: [3.0, 5.0, 1.0],
            ..XZ
        };
        let regions = [rectangle([0.0, 0.0], [1.0, 1.0])];
        let half = WrapOffsets {
            around: std::f64::consts::PI,
            ..WrapOffsets::default()
        };
        let (frame, _) = half.placed(beside, &regions, &Z);
        assert!(near(frame.origin, [-3.0, -5.0, 1.0]), "{frame:?}");
        assert!(near(frame.normal(), [0.0, -1.0, 0.0]), "{frame:?}");
        let down = Axis {
            origin: [0.0, 0.0, 7.0],
            direction: [0.0, 0.0, -2.0],
        };
        let along = WrapOffsets {
            along: 4.0,
            ..WrapOffsets::default()
        };
        let (frame, placed) = along.placed(beside, &regions, &down);
        assert!(near(frame.origin, [3.0, 5.0, 5.0]), "{frame:?}");
        assert!(matches!(placed, Cow::Borrowed(_)));
        let quarter = WrapOffsets {
            around: std::f64::consts::FRAC_PI_2,
            ..WrapOffsets::default()
        };
        let (frame, _) = quarter.placed(beside, &regions, &down);
        assert!(near(frame.origin, [-5.0, 3.0, 1.0]), "{frame:?}");
        // An axis across Z counts towards +Y, else +X.
        assert!(near(counted([0.0, -3.0, 0.0]), [0.0, 1.0, 0.0]));
        assert!(near(counted([-1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]));
        assert!(near(counted([0.0, 0.0, -1.0]), [0.0, 0.0, 1.0]));
    }
}
