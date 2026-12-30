// SPDX-License-Identifier: MIT
//! Frame plate (mitcad#7286; `reference/build.md`, "Frame plates"): the
//! plate of a steel frame's member or joint, named `FramePlate<n>`, the
//! body of a component of its own. Its kinds:
//!
//! - **Base plate** (`base`): across a member's square end, or level (square
//!   to the design's up direction or parallel to a plane) though the member
//!   leans.
//! - **End plate** (`end`): the same in place of the member's last
//!   thickness, bolted to another member (`other`): to its side, or to its
//!   end, where the second plate is `mated`.
//! - **Splice plate** (`splice`): flat on a side of two members in line,
//!   over their joint.
//! - **Gusset** (`gusset`): in the corner of two members.
//!
//! The body lies flat in its component: the outline in x and y, the
//! thickness from z = 0 up. The feature reads the members' derived parts
//! (their bodies at this point of the timeline and their end frames) and
//! where they stand, and gives the frame `seat`, which a rigid joint,
//! flipped, puts on the member's end frame, so that the plate follows its
//! members. Each hole gives the frames of its bolt (`bolt1`, …: on the face
//! under the head, z along the shank) and its nut (`nut1`, …: on the far
//! side of what the bolt clamps, z towards it).
//!
//! What the plate does to the members (a level end, the bolts' holes) is a
//! feature of theirs, [`super::plate_cut`]. The geometry is in [`shape`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub mod shape;

pub use shape::{HoleProblem, PlateHole, PlateShape, PlateValues};

use super::bound_length::InComponent;
use super::end_cap::{CapDirection, CapEnd, SEAT, end_face, member_section, seat_frame};
use super::face_refs::kernel_error;
use super::geom_ref::{GeomRef, resolve_plane};
use super::mapping::map_params;
use super::pattern::none;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureDef,
    FeatureInfo, FeatureOutput, OccurrencePath, RecomputeRole, References,
};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::{ExtrudeFeatureSpec, ExtrudeSide, ExtrudeStart, Kernel, SideEnd};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::transform::Transform;
use mitcad_vec3::{norm, scale, sub, unit};

type V3 = [f64; 3];

/// How far (mm) a hole's axis is looked along before the contact face.
const LEAD: f64 = 0.5;

/// What a frame plate is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlateKind {
    #[default]
    Base,
    End,
    Splice,
    Gusset,
}

impl PlateKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::End => "end",
            Self::Splice => "splice",
            Self::Gusset => "gusset",
        }
    }

    /// Its name in the timeline, the lists and new components' names.
    pub fn title(self) -> &'static str {
        match self {
            Self::Base => "Base Plate",
            Self::End => "End Plate",
            Self::Splice => "Splice Plate",
            Self::Gusset => "Gusset",
        }
    }
}

/// A rectangular plate's corners.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlateCorner {
    #[default]
    Sharp,
    Chamfer,
    Round,
}

impl PlateCorner {
    fn is_sharp(&self) -> bool {
        *self == Self::Sharp
    }
}

/// The way a slot runs, in the plate's coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotDirection {
    #[default]
    X,
    Y,
}

impl SlotDirection {
    fn is_x(&self) -> bool {
        *self == Self::X
    }
}

/// The side of the member a splice plate lies on, in its end frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlateSide {
    #[default]
    #[serde(rename = "x")]
    X,
    #[serde(rename = "-x")]
    MinusX,
    #[serde(rename = "y")]
    Y,
    #[serde(rename = "-y")]
    MinusY,
}

impl PlateSide {
    fn is_x(&self) -> bool {
        *self == Self::X
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::MinusX => "-x",
            Self::Y => "y",
            Self::MinusY => "-y",
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::X => Self::MinusX,
            Self::MinusX => Self::X,
            Self::Y => Self::MinusY,
            Self::MinusY => Self::Y,
        }
    }

    /// The side that looks most along a direction of the end frame.
    pub fn towards(d: V3) -> Self {
        if d[0].abs() >= d[1].abs() {
            if d[0] >= 0.0 { Self::X } else { Self::MinusX }
        } else if d[1] >= 0.0 {
            Self::Y
        } else {
            Self::MinusY
        }
    }
}

/// A gusset's outline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GussetShape {
    #[default]
    Triangle,
    /// Its tips cut off square to the legs.
    Clipped,
}

impl GussetShape {
    fn is_triangle(&self) -> bool {
        *self == Self::Triangle
    }
}

/// Where a gusset stands across its members.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlatePosition {
    #[default]
    Middle,
    Side1,
    Side2,
}

impl PlatePosition {
    fn is_middle(&self) -> bool {
        *self == Self::Middle
    }
}

/// What a level plate is square to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlateLevel {
    /// Square to its member's end.
    #[default]
    None,
    /// To the design's up direction.
    Up,
    /// Parallel to `plane`.
    Plane,
}

impl PlateLevel {
    fn is_none(&self) -> bool {
        *self == Self::None
    }
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn no_values<P>() -> Vec<P> {
    Vec::new()
}

/// A plate's overhang values: none, one for every side, or four.
fn map_overhang<P, Q, E>(
    values: &[P],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<Q>, E> {
    values
        .iter()
        .enumerate()
        .map(|(i, v)| f(&format!("overhang.{i}"), v))
        .collect()
}

/// A frame plate (the module's comment). Lengths in millimetres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FramePlateDef<P = ParamId> {
    pub kind: PlateKind,
    /// The member's derived part (in another component) and its end; a
    /// gusset stands away from that end along the member.
    pub member: FeatureUid,
    #[serde(default)]
    pub end: CapEnd,
    /// The other member's derived part, and its end the same way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<FeatureUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_end: Option<CapEnd>,
    /// Where the members are seen, by their bodies (a path from the
    /// design's root to each, and to the plate).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    pub thickness: P,
    /// The size across the member (a splice plate's across both, and its
    /// depth along them); the section and the overhang when left out.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub width: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub depth: Option<P>,
    /// Past the section: one value, or those to −x, +x, −y and +y.
    #[serde(default = "no_values", skip_serializing_if = "Vec::is_empty")]
    pub overhang: Vec<P>,
    #[serde(default, skip_serializing_if = "PlateCorner::is_sharp")]
    pub corner: PlateCorner,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub corner_size: Option<P>,
    /// None, or 2, 4, 6 or 8 holes.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub holes: u32,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub hole_diameter: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub edge_distance: Option<P>,
    /// Slots instead of round holes: their length over all.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub slot_length: Option<P>,
    #[serde(default, skip_serializing_if = "SlotDirection::is_x")]
    pub slot_direction: SlotDirection,
    /// The bolt's size the holes are for (`M12`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bolt: Option<String>,
    #[serde(default, skip_serializing_if = "CapDirection::is_outward")]
    pub direction: CapDirection,
    /// The second of two end plates bolted together: on the far side of
    /// the member's end, on the other member's.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub mated: bool,
    /// A splice with a plate on the opposite side too.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub both_sides: bool,
    /// The bolts go through the whole member, not only its first wall.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub through: bool,
    #[serde(default, skip_serializing_if = "PlateSide::is_x")]
    pub side: PlateSide,
    #[serde(default, skip_serializing_if = "PlateLevel::is_none")]
    pub level: PlateLevel,
    /// The plane a level plate is parallel to, and where it is seen when
    /// it is not one of the design's own origin planes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<GeomRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane_link: Option<OccurrenceLink>,
    /// A gusset's legs along the first and the second member.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub leg1: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub leg2: Option<P>,
    #[serde(default, skip_serializing_if = "GussetShape::is_triangle")]
    pub shape: GussetShape,
    /// The height of a clipped gusset's cut tips; its thickness when left
    /// out.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub nose: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub corner_cut: Option<P>,
    #[serde(default, skip_serializing_if = "PlatePosition::is_middle")]
    pub position: PlatePosition,
    /// Across the members from that position.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
}

impl<P> FramePlateDef<P> {
    pub const TYPE: &'static str = "frame_plate";
    pub const BASE_NAME: &'static str = "FramePlate";

    map_params! {
        FramePlateDef {
            kind: copy,
            member: copy,
            end: copy,
            other: copy,
            other_end: copy,
            links: clone,
            thickness: param,
            width: option,
            depth: option,
            overhang: with(map_overhang),
            corner: copy,
            corner_size: option,
            holes: copy,
            hole_diameter: option,
            edge_distance: option,
            slot_length: option,
            slot_direction: copy,
            bolt: clone,
            direction: copy,
            mated: copy,
            both_sides: copy,
            through: copy,
            side: copy,
            level: copy,
            plane: clone,
            plane_link: clone,
            leg1: option,
            leg2: option,
            shape: copy,
            nose: option,
            corner_cut: option,
            position: copy,
            offset: option,
        }
    }

    /// The plate's values, read by `value` and checked in words.
    pub fn values(
        &self,
        value: &mut dyn FnMut(&P) -> Result<f64, String>,
    ) -> Result<PlateValues, String> {
        let mut length = |name: &str, given: &Option<P>| -> Result<Option<f64>, String> {
            let Some(given) = given else {
                return Ok(None);
            };
            let v = value(given)?;
            if v.is_nan() || v < 0.0 {
                return Err(format!("the plate's {name} must be zero or more"));
            }
            Ok(Some(v))
        };
        let width = length("width", &self.width)?;
        let depth = length("depth", &self.depth)?;
        let corner_size = length("corner size", &self.corner_size)?;
        let hole_diameter = length("hole diameter", &self.hole_diameter)?;
        let edge_distance = length("edge distance", &self.edge_distance)?;
        let slot_length = length("slot length", &self.slot_length)?;
        let leg1 = length("leg", &self.leg1)?;
        let leg2 = length("leg", &self.leg2)?;
        let nose = length("nose", &self.nose)?;
        let corner_cut = length("inner corner cut", &self.corner_cut)?;
        let offset = match &self.offset {
            Some(given) => Some(value(given)?),
            None => None,
        };
        let thickness = value(&self.thickness)?;
        if thickness.is_nan() || thickness <= 0.0 {
            return Err("the plate's thickness must be greater than zero".to_owned());
        }
        let mut each = Vec::with_capacity(4);
        for v in &self.overhang {
            each.push(value(v)?);
        }
        let overhang = match each.as_slice() {
            [] => [0.0; 4],
            [all] => [*all; 4],
            [a, b, c, d] => [*a, *b, *c, *d],
            _ => return Err("the overhang is one value, or one for each side".to_owned()),
        };
        let diameter = hole_diameter.unwrap_or(0.0);
        Ok(PlateValues {
            kind: self.kind,
            thickness,
            width,
            depth,
            overhang,
            corner: self.corner,
            corner_size: corner_size.unwrap_or(0.0),
            holes: self.holes,
            hole_diameter: diameter,
            edge_distance: edge_distance.unwrap_or(2.0 * diameter),
            slot_length,
            slot_direction: self.slot_direction,
            inward: self.kind == PlateKind::End || self.direction == CapDirection::Inward,
            mated: self.mated,
            side: self.side,
            leg1: leg1.unwrap_or(0.0),
            leg2: leg2.or(leg1).unwrap_or(0.0),
            shape: self.shape,
            nose,
            corner_cut: corner_cut.unwrap_or(0.0),
            position: self.position,
            offset: offset.unwrap_or(0.0),
        })
    }

    /// Refuses fields that do not go together.
    pub fn check_fields(&self) -> Result<(), String> {
        let two = matches!(self.kind, PlateKind::Splice | PlateKind::Gusset);
        if two && (self.other.is_none() || self.other_end.is_none()) {
            return Err(format!(
                "a {} joins two members: pick the second one",
                self.kind.title().to_lowercase()
            ));
        }
        if self.other == Some(self.member) {
            return Err("the plate's two members are one and the same".to_owned());
        }
        if self.level != PlateLevel::None && self.kind != PlateKind::Base {
            return Err("only a base plate can be level".to_owned());
        }
        if (self.level == PlateLevel::Plane) != self.plane.is_some() {
            return Err("a plate level with a plane names the plane".to_owned());
        }
        if self.holes > 0 && self.kind == PlateKind::Gusset {
            return Err("a gusset has no holes".to_owned());
        }
        if self.holes > 0 && self.hole_diameter.is_none() {
            return Err("the holes need a diameter".to_owned());
        }
        if self.mated && (self.kind != PlateKind::End || self.other.is_none()) {
            return Err("only the end plate of a second member is a mated one".to_owned());
        }
        Ok(())
    }
}

impl FeatureInfo for FramePlateDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.features.insert(self.member);
        references.features.extend(self.other);
        if let Some(plane) = &self.plane {
            plane.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        for member in std::iter::once(self.member).chain(self.other) {
            let entry = ctx.feature(member)?;
            if !matches!(entry.def, FeatureDef::DerivedPart(_)) {
                return Err(format!(
                    "{} is no member placed by the Build tab: a frame plate is put on one",
                    entry.name
                ));
            }
        }
        self.check_fields()
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        self.values(&mut |id| Ok(value(*id))).map(|_| ())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: made again with the members it joins.
        false
    }

    fn role(&self) -> RecomputeRole {
        RecomputeRole::Waits
    }
}

/// Reads the members a plate is worked out from: in a recompute, or of the
/// document as it is (a preview, the lists).
pub trait PlateReader {
    type Kernel: Kernel;

    fn plate_kernel(&self) -> &Self::Kernel;

    /// A member's body, in its part's coordinates.
    fn member_body(&mut self, part: FeatureUid) -> Result<<Self::Kernel as Kernel>::Shape, String>;

    /// A member's end frame, in its part's coordinates.
    fn member_frame(&mut self, part: FeatureUid, name: &str) -> Result<Transform, String>;

    /// Where the occurrence at the end of a path from the root is, in the
    /// design.
    fn path_place(&mut self, path: &OccurrencePath) -> Transform;

    /// The design's up direction.
    fn up(&mut self) -> V3;

    /// A plane's unit normal in the design.
    fn plane_normal(
        &mut self,
        plane: &GeomRef,
        link: Option<&OccurrenceLink>,
    ) -> Result<V3, String>;

    /// Whether an end of a member is cut at an angle.
    fn is_mitred(&mut self, part: FeatureUid, end: CapEnd) -> Result<bool, String>;

    fn member_name(&self, part: FeatureUid) -> String;
}

impl<K: Kernel> EvalContext<'_, K> {
    /// A Build member's component and derived part before this feature.
    pub(crate) fn build_member(
        &self,
        part: FeatureUid,
    ) -> Result<(ComponentUid, super::DerivedPartDef), String> {
        let entry = self
            .env
            .features
            .iter()
            .find(|f| f.uid == part)
            .ok_or_else(|| format!("{} is not in the design", self.feature_name(part)))?;
        match &entry.def {
            FeatureDef::DerivedPart(def) => Ok((entry.component, def.clone())),
            _ => Err(format!("{} is no member of the Build tab", entry.name)),
        }
    }
}

impl<K: Kernel> PlateReader for EvalContext<'_, K> {
    type Kernel = K;

    fn plate_kernel(&self) -> &K {
        self.kernel
    }

    fn member_body(&mut self, part: FeatureUid) -> Result<K::Shape, String> {
        let (component, _) = self.build_member(part)?;
        self.body_in(component, BodyUid::new(part, 0))
    }

    fn member_frame(&mut self, part: FeatureUid, name: &str) -> Result<Transform, String> {
        self.mount(part, name)
    }

    fn path_place(&mut self, path: &OccurrencePath) -> Transform {
        self.path_placed(&path.0)
    }

    fn up(&mut self) -> V3 {
        self.gravity()
            .and_then(unit)
            .map_or([0.0, 0.0, 1.0], |g| scale(g, -1.0))
    }

    fn plane_normal(
        &mut self,
        plane: &GeomRef,
        link: Option<&OccurrenceLink>,
    ) -> Result<V3, String> {
        let (component, place) = match link {
            Some(link) => {
                let place = self.path_place(&link.source);
                (
                    crate::joints::path_component(
                        self.env.assembly,
                        ComponentUid::ROOT,
                        &link.source.0,
                    )?,
                    place,
                )
            }
            None => (ComponentUid::ROOT, Transform::IDENTITY),
        };
        let found = resolve_plane(
            &mut InComponent {
                ctx: self,
                component,
            },
            plane,
        )?;
        unit(place.apply_vector(found.normal())).ok_or_else(|| "the plane has no normal".to_owned())
    }

    fn is_mitred(&mut self, part: FeatureUid, end: CapEnd) -> Result<bool, String> {
        let (_, def) = self.build_member(part)?;
        match def.ends.end(end.is_b()) {
            Some(cut) => Ok(self.param(cut.angle)?.abs() > 1e-12),
            None => Ok(false),
        }
    }

    fn member_name(&self, part: FeatureUid) -> String {
        self.feature_name(part)
    }
}

/// A plate worked out from its members: its shape, its member's end frame,
/// where that end frame is in the design, and how far each hole's bolt
/// reaches through what lies behind the plate (None: nothing there).
#[derive(Debug, Clone, PartialEq)]
pub struct PlateAt {
    pub values: PlateValues,
    pub shape: PlateShape,
    pub end: Transform,
    pub place: Transform,
    pub clamps: Vec<Option<f64>>,
}

impl PlateAt {
    /// The plate's coordinates in the design.
    pub fn world(&self) -> Transform {
        self.place.after(&self.shape.frame)
    }

    /// The frame `seat` in the plate's coordinates.
    pub fn seat(&self) -> Transform {
        crate::build::inverse(&self.shape.frame).after(&seat_frame())
    }

    /// The frames of hole `i`'s bolt and nut in the plate's coordinates.
    pub fn bolt_frames(&self, i: usize) -> (Transform, Transform) {
        let [x, y] = self.shape.holes[i].center;
        let t = self.shape.thickness;
        let clamp = self.clamps.get(i).copied().flatten().unwrap_or(0.0);
        let at = |z: f64, up: bool| {
            crate::joints::frame(
                [x, y, z],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, if up { 1.0 } else { -1.0 }],
            )
        };
        if self.values.kind == PlateKind::Splice {
            (at(t, false), at(-clamp, true))
        } else {
            (at(0.0, true), at(t + clamp, false))
        }
    }

    /// How thick what bolt `i` holds together is, the plate included.
    pub fn grip(&self, i: usize) -> f64 {
        self.shape.thickness + self.clamps.get(i).copied().flatten().unwrap_or(0.0)
    }
}

/// The unit normal of a level plate in the member's end frame, out of the
/// end; None for a plate square to it.
fn level_normal<P, R: PlateReader>(
    r: &mut R,
    def: &FramePlateDef<P>,
    place: &Transform,
) -> Result<Option<V3>, String> {
    let normal = match (def.level, &def.plane) {
        (PlateLevel::None, _) => return Ok(None),
        (PlateLevel::Plane, Some(plane)) => r.plane_normal(plane, def.plane_link.as_ref())?,
        (PlateLevel::Plane, None) => {
            return Err("a plate level with a plane names the plane".to_owned());
        }
        (PlateLevel::Up, _) => r.up(),
    };
    let n = unit(crate::build::inverse(place).apply_vector(normal))
        .ok_or("the plate's level has no direction")?;
    Ok(Some(if n[2] < 0.0 { scale(n, -1.0) } else { n }))
}

/// A member's length between its end frames.
fn member_length<R: PlateReader>(r: &mut R, part: FeatureUid) -> Result<f64, String> {
    let a = r.member_frame(part, CapEnd::A.frame())?;
    let b = r.member_frame(part, CapEnd::B.frame())?;
    Ok(norm(sub(a.translation, b.translation)))
}

/// Works a plate out from its values and its members.
pub fn work_out<P, R: PlateReader>(
    r: &mut R,
    def: &FramePlateDef<P>,
    values: PlateValues,
) -> Result<PlateAt, String> {
    def.check_fields()?;
    let end = r.member_frame(def.member, def.end.frame())?;
    let link_place = |r: &mut R, part: FeatureUid| -> Result<Transform, String> {
        let link = def
            .links
            .get(&BodyUid::new(part, 0))
            .ok_or("the plate does not say where its member stands")?;
        Ok(r.path_place(&link.source))
    };
    let place = link_place(r, def.member)?.after(&end);
    let body = r.member_body(def.member)?;
    let section = member_section(
        r.plate_kernel(),
        &body,
        &end,
        &end_face(def.member, def.end),
    )
    .map_err(|e| format!("{}: {e}", r.member_name(def.member)))?;
    // The other member's end frame in this one's.
    let other = match (def.other, def.other_end) {
        (Some(part), Some(other_end)) => {
            let there = r.member_frame(part, other_end.frame())?;
            let seen = crate::build::inverse(&place).after(&link_place(r, part)?.after(&there));
            Some((part, other_end, there, seen))
        }
        _ => None,
    };
    let shape = match def.kind {
        PlateKind::Base | PlateKind::End => {
            let level = level_normal(r, def, &place)?;
            if level.is_none() && r.is_mitred(def.member, def.end)? {
                return Err(format!(
                    "End {} of {} is mitered: a plate goes on a square end, or level",
                    def.end.letter(),
                    r.member_name(def.member)
                ));
            }
            shape::across_end(&values, &section, level.unwrap_or([0.0, 0.0, 1.0]))?
        }
        PlateKind::Splice => {
            let (_, _, _, seen) = other.as_ref().ok_or("a splice plate joins two members")?;
            let out = seen.apply_vector([0.0, 0.0, 1.0]);
            let off = seen.translation;
            if out[2] > -1.0 + 1e-6 || off[0].hypot(off[1]) > shape::MEET {
                return Err(
                    "the members are not in line: a splice plate lies over two that are".to_owned(),
                );
            }
            if off[2].abs() > 2.0 * values.thickness.max(shape::MEET) {
                return Err("the members do not meet: a splice plate lies over their joint".into());
            }
            shape::over_joint(&values, &section)?
        }
        PlateKind::Gusset => {
            let (part, other_end, there, seen) =
                other.as_ref().ok_or("a gusset joins two members")?;
            let body = r.member_body(*part)?;
            let second =
                member_section(r.plate_kernel(), &body, there, &end_face(*part, *other_end))
                    .map_err(|e| format!("{}: {e}", r.member_name(*part)))?;
            let lengths = [member_length(r, def.member)?, member_length(r, *part)?];
            shape::in_corner(&values, &section, seen, &second, lengths)?
        }
    };
    let mut at = PlateAt {
        values,
        shape,
        end,
        place,
        clamps: Vec::new(),
    };
    at.clamps = clamps(r, def, &at, &body)?;
    Ok(at)
}

/// How far each bolt reaches past the plate's contact face: through the
/// second plate of a pair, the other member's first wall or the whole of
/// it, and a splice's plate on the far side.
fn clamps<P, R: PlateReader>(
    r: &mut R,
    def: &FramePlateDef<P>,
    at: &PlateAt,
    member_body: &<R::Kernel as Kernel>::Shape,
) -> Result<Vec<Option<f64>>, String> {
    let t = at.shape.thickness;
    let holes = at.shape.holes.clone();
    if holes.is_empty() || def.mated {
        return Ok(vec![None; holes.len()]);
    }
    let Some(part) = def.other else {
        return Ok(vec![None; holes.len()]);
    };
    // Against another member's end: its plate, as thick as this one.
    if def.kind == PlateKind::End && def.other_end.is_some() {
        return Ok(vec![Some(t); holes.len()]);
    }
    let link = def
        .links
        .get(&BodyUid::new(part, 0))
        .ok_or("the plate does not say where its other member stands")?;
    let there = r.path_place(&link.source);
    let other_body = r.member_body(part)?;
    // From the plate's coordinates into each member's.
    let into_other = crate::build::inverse(&there).after(&at.world());
    let into_member = at.end.after(&at.shape.frame);
    let splice = def.kind == PlateKind::Splice;
    let mut out = Vec::with_capacity(holes.len());
    for hole in &holes {
        let [x, y] = hole.center;
        // Past the joint a splice plate lies on the second member.
        let (into, body) = if splice && y < 0.0 {
            (&into_member, member_body)
        } else {
            (&into_other, &other_body)
        };
        let (from, way) = if splice { (0.0, -1.0) } else { (t, 1.0) };
        // On the hole's axis; beside the hole where the member has it
        // already (the design as it is, not this point of the timeline).
        let beside = 0.6 * hole.diameter;
        let found = [
            [0.0, 0.0],
            [beside, 0.0],
            [-beside, 0.0],
            [0.0, beside],
            [0.0, -beside],
        ]
        .into_iter()
        .find_map(|[dx, dy]| {
            material(
                r.plate_kernel(),
                body,
                into,
                [x + dx, y + dy, from],
                way,
                def.through,
            )
        });
        out.push(found.map(|d| if def.both_sides { d + t } else { d }));
    }
    Ok(out)
}

/// How far the material behind a point goes, along ±z of the plate's
/// coordinates: its first wall, or all of it (`through`). None when nothing
/// begins at the point.
fn material<K: Kernel>(
    kernel: &K,
    body: &K::Shape,
    into: &Transform,
    at: V3,
    way: f64,
    through: bool,
) -> Option<f64> {
    let bounds = kernel.bounding_box(body).ok()??;
    let start = into.apply_point(at);
    let reach = bounds
        .corners()
        .map(|c| norm(sub(c, start)))
        .fold(0.0, f64::max)
        + 1.0;
    let from = into.apply_point([at[0], at[1], at[2] - way * LEAD]);
    let to = into.apply_point([at[0], at[1], at[2] + way * reach]);
    let span = reach + LEAD;
    // Distances from the contact face.
    let hits: Vec<(f64, bool)> = kernel
        .segment_crossings(body, from, to)
        .ok()?
        .into_iter()
        .map(|(f, enters)| (f * span - LEAD, enters))
        .collect();
    let (first, enters) = *hits.first()?;
    if !enters || first > LEAD {
        return None;
    }
    let mut leaves = hits.iter().filter(|(_, enters)| !enters).map(|(d, _)| *d);
    if through {
        leaves.next_back()
    } else {
        leaves.next()
    }
}

/// The plate's solid, flat in its own coordinates.
fn solid<K: Kernel>(ctx: &EvalContext<'_, K>, shape: &PlateShape) -> Result<K::Shape, String> {
    let region = shape.region();
    ctx.kernel
        .extrude_feature(&ExtrudeFeatureSpec {
            feature: ctx.uid,
            frame: SketchFrame {
                origin: [0.0; 3],
                x_axis: [1.0, 0.0, 0.0],
                y_axis: [0.0, 1.0, 0.0],
            },
            regions: std::slice::from_ref(&region),
            direction: [0.0, 0.0, 1.0],
            start: ExtrudeStart::Offset(0.0),
            side1: ExtrudeSide {
                end: SideEnd::Distance(shape.thickness),
                taper: 0.0,
                thin: None,
                walls: None,
            },
            side2: None,
            direction_by_offset: false,
        })
        .map_err(kernel_error)
}

impl<K: Kernel> Evaluate<K> for FramePlateDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let values = self.values(&mut |id| ctx.param(*id))?;
        let at = work_out(ctx, self, values)?;
        for problem in at.shape.problems(self.head()) {
            ctx.warn(problem.said);
        }
        let body = solid(ctx, &at.shape)?;
        let mut mounts = BTreeMap::new();
        mounts.insert(SEAT.to_owned(), at.seat());
        for i in 0..at.shape.holes.len() {
            let (bolt, nut) = at.bolt_frames(i);
            mounts.insert(format!("bolt{}", i + 1), bolt);
            mounts.insert(format!("nut{}", i + 1), nut);
        }
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(BodyUid::new(ctx.uid, 0), body)],
            extras: Extras::of_mounts(mounts),
            ..FeatureOutput::default()
        })
    }
}

impl<P> FramePlateDef<P> {
    /// The width across the corners of the bolt's head (its nut's, as wide),
    /// for the room round a hole; None without a bolt chosen.
    pub fn head(&self) -> Option<f64> {
        let size = super::hole_sizes::lookup(self.bolt.as_deref()?).ok()?;
        Some(size.nut.0 * 2.0 / 3.0_f64.sqrt())
    }
}

/// Whether a name is one of a plate's frames.
pub(crate) fn is_frame(name: &str) -> bool {
    name == SEAT
        || ["bolt", "nut"].iter().any(|kind| {
            name.strip_prefix(kind)
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
}

/// Reads the document as it is.
pub(crate) struct InDocument<'d, K: Kernel>(&'d crate::document::Document<K>);

/// The members of the document as it is.
pub(crate) fn in_document<K: Kernel>(document: &crate::document::Document<K>) -> InDocument<'_, K> {
    InDocument(document)
}

impl<K: Kernel> PlateReader for InDocument<'_, K> {
    type Kernel = K;

    fn plate_kernel(&self) -> &K {
        self.0.kernel()
    }

    fn member_body(&mut self, part: FeatureUid) -> Result<K::Shape, String> {
        self.0
            .body_shape(BodyUid::new(part, 0))
            .cloned()
            .ok_or_else(|| format!("{} has no body", self.member_name(part)))
    }

    fn member_frame(&mut self, part: FeatureUid, name: &str) -> Result<Transform, String> {
        self.0
            .last_result()
            .result(part)
            .filter(|r| r.status.is_ok())
            .and_then(|r| r.output.as_ref())
            .and_then(|o| o.extras.mounts.as_ref())
            .and_then(|m| m.get(name).copied())
            .ok_or_else(|| format!("{} has no frame {name}", self.member_name(part)))
    }

    fn path_place(&mut self, path: &OccurrencePath) -> Transform {
        self.0.path_transform(&path.0)
    }

    fn up(&mut self) -> V3 {
        self.0
            .gravity()
            .and_then(|g| unit(g.direction))
            .map_or([0.0, 0.0, 1.0], |g| scale(g, -1.0))
    }

    fn plane_normal(
        &mut self,
        plane: &GeomRef,
        link: Option<&OccurrenceLink>,
    ) -> Result<V3, String> {
        let place = link.map_or(Transform::IDENTITY, |l| self.0.path_transform(&l.source.0));
        let found = resolve_plane(&mut self.0.resolver(), plane)?;
        unit(place.apply_vector(found.normal())).ok_or_else(|| "the plane has no normal".to_owned())
    }

    fn is_mitred(&mut self, part: FeatureUid, end: CapEnd) -> Result<bool, String> {
        let Some(FeatureDef::DerivedPart(def)) = self.0.feature(part).map(|e| &e.def) else {
            return Err(format!("{} is no member", self.member_name(part)));
        };
        Ok(def
            .ends
            .end(end.is_b())
            .and_then(|cut| self.0.parameters().value(cut.angle))
            .is_some_and(|a| a.abs() > 1e-12))
    }

    fn member_name(&self, part: FeatureUid) -> String {
        self.0
            .feature(part)
            .map_or_else(|| part.to_string(), |e| self.0.assembly().name(e.component))
    }
}

/// A plate as the lists give it.
#[derive(Debug, Clone, PartialEq)]
pub struct FramePlateNow {
    pub component: ComponentUid,
    pub feature: FeatureUid,
    pub def: FramePlateDef,
    /// The members' components.
    pub member: ComponentUid,
    pub other: Option<ComponentUid>,
}

impl<K: Kernel> crate::document::Document<K> {
    /// The design's frame plates, in the timeline's order.
    pub fn frame_plates(&self) -> Vec<FramePlateNow> {
        self.features()
            .filter_map(|entry| {
                let FeatureDef::FramePlate(def) = &entry.def else {
                    return None;
                };
                Some(FramePlateNow {
                    component: entry.component,
                    feature: entry.uid,
                    def: def.clone(),
                    member: self.feature(def.member)?.component,
                    other: match def.other {
                        Some(part) => Some(self.feature(part)?.component),
                        None => None,
                    },
                })
            })
            .collect()
    }

    /// A plate worked out in the document as it is, its values read by
    /// `value`: a preview's.
    pub fn plate_at<P>(
        &self,
        def: &FramePlateDef<P>,
        value: &mut dyn FnMut(&P) -> Result<f64, String>,
    ) -> Result<PlateAt, String> {
        let values = def.values(value)?;
        work_out(&mut InDocument(self), def, values)
    }

    /// A plate of the design worked out; None where its feature fails.
    pub fn frame_plate_at(&self, plate: &FramePlateNow) -> Option<PlateAt> {
        let params = self.parameters();
        self.plate_at(&plate.def, &mut |id| {
            params
                .value(*id)
                .ok_or_else(|| "a value is missing".to_owned())
        })
        .ok()
    }

    /// A frame plate's designation in the lists: `Plate 150 x 150 x 10`.
    pub fn frame_plate_designation(&self, component: ComponentUid) -> Option<String> {
        let plate = self
            .frame_plates()
            .into_iter()
            .find(|p| p.component == component)?;
        Some(self.frame_plate_at(&plate)?.shape.designation())
    }
}

impl PlateShape {
    /// `Plate 150 x 150 x 10`.
    pub fn designation(&self) -> String {
        let mm = crate::build::round;
        format!(
            "Plate {} x {} x {}",
            mm(self.size[0]),
            mm(self.size[1]),
            mm(self.thickness)
        )
    }

    /// What tells plates of one designation apart (the lists' rows).
    pub fn shape_key(&self) -> String {
        let holes: Vec<String> = self
            .holes
            .iter()
            .map(|h| {
                format!(
                    "{:.4},{:.4},{:.4},{:?}",
                    h.center[0], h.center[1], h.diameter, h.slot
                )
            })
            .collect();
        format!(
            "a{:.4} n{} {}",
            self.area,
            self.outline.len(),
            holes.join(";")
        )
    }

    /// The holes in words, `4 x 14 mm`; none for a plate without.
    pub fn holes_text(&self) -> Option<String> {
        let hole = self.holes.first()?;
        let mm = crate::build::round;
        Some(match hole.slot {
            None => format!("{} x {} mm", self.holes.len(), mm(hole.diameter)),
            Some((length, _)) => format!(
                "{} x {} x {} mm",
                self.holes.len(),
                mm(hole.diameter),
                mm(length)
            ),
        })
    }

    /// The outline and the holes in the design's coordinates by `world`
    /// (the plate's frame there), and the vector across its thickness.
    pub fn drawn(&self, world: &Transform) -> (Vec<V3>, Vec<Vec<V3>>, V3) {
        let at = |p: &[f64; 2]| world.apply_point([p[0], p[1], 0.0]);
        (
            self.outline_points(8).iter().map(at).collect(),
            self.hole_points(6)
                .iter()
                .map(|h| h.iter().map(at).collect())
                .collect(),
            world.apply_vector([0.0, 0.0, self.thickness]),
        )
    }
}

/// Points of the plate's inside in its own coordinates, for finding what it
/// runs into.
pub fn samples(shape: &PlateShape) -> Vec<V3> {
    shape
        .inside_points()
        .into_iter()
        .flat_map(|[x, y]| [0.05, 0.5, 0.95].map(|z| [x, y, z * shape.thickness]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plate_s_frames_are_named() {
        for name in ["seat", "bolt1", "nut12"] {
            assert!(is_frame(name), "{name}");
        }
        for name in ["bolt", "nutx", "end_a", ""] {
            assert!(!is_frame(name), "{name}");
        }
    }

    #[test]
    fn the_seat_puts_the_plate_on_the_end_it_was_worked_out_on() {
        let shape = PlateShape {
            frame: crate::build::frame([3.0, 4.0, -10.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            outline: Vec::new(),
            holes: Vec::new(),
            thickness: 10.0,
            size: [0.0; 2],
            area: 0.0,
            section: Vec::new(),
        };
        // seat = frame⁻¹ ∘ the end cap's seat, so frame ∘ seat is that.
        let back = shape
            .frame
            .after(&crate::build::inverse(&shape.frame).after(&seat_frame()));
        let p = back.apply_point([1.0, 2.0, 3.0]);
        let want = seat_frame().apply_point([1.0, 2.0, 3.0]);
        assert!(norm(sub(p, want)) < 1e-9);
    }
}
