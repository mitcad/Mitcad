// SPDX-License-Identifier: MIT
//! The sketch definition, the feature's stored form (moved down from the
//! model's `features/sketch.rs`, mitcad#780; the model re-exports it as
//! `mitcad_model::features::sketch`, where its evaluation stays): the
//! plane, the entities, constraints, dimensions, projections, texts,
//! patterns and offsets, their checks and the solve, and the evaluated
//! output ([`SketchOutput`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use mitcad_vec3::{cross, unit_above, unit_div_above};

use crate::geometry::{Curve2, P2};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::KernelError;
use crate::kernel::{FontGlyphs, FontRequest, Kernel};
use crate::legacy::{LegacyShape, convert};
use crate::offset::{self, SketchOffset, derived_entities};
use crate::parameters::ParamId;
use crate::pattern::{self, Binding, SketchPattern};
use crate::placement::SketchPlacement;
use crate::profile::{ProfileRegion, SketchFrame};
use crate::regions::{Layout, Region, RegionCurve, best_match, regions_and_layout};
use crate::solve::{
    DimensionInput, Extra, Goal, SketchStatus, SolveError, Solved, drag_extra, solve_extra,
};
use crate::steps::SketchSteps;
use crate::text::{self, TextOutline};
use crate::topo::{FaceName, RegionKey};
use crate::{
    ConicRho, Constraint, ConstraintKind, ConstraintUid, Dimension, DimensionKind, Entity,
    EntityIndex, EntityKind, Projection, Ref, SketchText, TangentSide, TextValue, ValueRange,
};
use mitcad_vec3::dot;

use crate::datum::{Datum, DatumPlane, OriginDatum};
use crate::occurrence::OccurrenceLink;

/// The plane a sketch lies on. Origin planes have the frames of the origin
/// datums ([`OriginDatum::datum`]): XY x = +X, y = +Y (normal +Z); XZ
/// x = +X, y = −Z (normal +Y); YZ x = −Z, y = +Y (normal +X, awaiting
/// experiment K1). A construction plane (written as its feature, `"F5"`)
/// gives its datum's frame. A planar face is found by name in the bodies
/// before the sketch; its frame is every planar face's
/// ([`DatumPlane::on_plane`]): the face's outward normal, the origin's
/// projection as origin and the x axis along the projection of +X (of +Y
/// when the face faces ±X), so a face facing +Z gets the XY frame and one
/// facing +Y the XZ frame. A face plane that keeps the frame it had when
/// the sketch was placed (`placed`, mitcad#2409) carries that frame onto
/// the face as it is now instead ([`DatumPlane::carry`]), so that a face an
/// earlier edit tilts takes the sketch with it.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum SketchPlane {
    #[default]
    Xy,
    Xz,
    Yz,
    /// A construction plane feature before the sketch.
    Construction(FeatureUid),
    /// A planar face, written `{"face": "F2:end(r{c1})", "body": "F2.b0"}`;
    /// without `body`, every body is searched.
    Face {
        face: Box<FaceName>,
        body: Option<BodyUid>,
        /// The face's frame when the sketch was placed on it (mitcad#2409),
        /// written `"placed": {"origin": [..], "x_axis": [..], "y_axis":
        /// [..]}` in the sketch's component's coordinates: carried onto the
        /// face as it is now ([`DatumPlane::carry`]), so the sketch keeps
        /// its place and in-plane orientation when an earlier edit tilts
        /// the face. None (designs saved before it) gives every planar
        /// face's default frame.
        placed: Option<Box<SketchFrame>>,
    },
    /// A cylindrical or conical face (mitcad#1768), written
    /// `{"face": "F2:side(c1)", "body": "F2.b0", "developed": {"angle": 0.5}}`:
    /// the sketch lies in the face's developed coordinates (the arc length
    /// around a cylinder at its radius and the distance along its axis; a
    /// cone's development), found again from the face at every evaluation
    /// (`mitcad_model::developed`). `angle` (radians) turns the sketch's
    /// origin about the face's axis from the reference direction across it
    /// (the model X axis across the axis, else the Y axis), right-handed
    /// about the sketch's y axis.
    Developed {
        face: Box<FaceName>,
        body: Option<BodyUid>,
        angle: f64,
    },
}

impl SketchPlane {
    /// The frame of an origin plane.
    pub fn origin_frame(&self) -> Option<SketchFrame> {
        let origin = match self {
            Self::Xy => OriginDatum::Xy,
            Self::Xz => OriginDatum::Xz,
            Self::Yz => OriginDatum::Yz,
            Self::Construction(_) | Self::Face { .. } | Self::Developed { .. } => return None,
        };
        match origin.datum() {
            Datum::Plane(plane) => Some(plane.frame()),
            _ => None,
        }
    }

    /// The side of the design an upright view of this plane is seen from
    /// ([`FrameDef::upright`]'s `facing`, in the design's coordinates): the
    /// XZ origin plane, which has no outside, from the design's -Y, the view
    /// cube's FRONT (mitcad#1060). None for every other plane, seen from its
    /// normal's side (XY from TOP, YZ from RIGHT, a face from outside it).
    pub fn design_side(&self) -> Option<[f64; 3]> {
        matches!(self, Self::Xz).then_some([0.0, -1.0, 0.0])
    }

    /// The face of a sketch on a body's face, planar or developed
    /// (mitcad#1768), with its body when named.
    pub fn face(&self) -> Option<(&FaceName, Option<BodyUid>)> {
        match self {
            Self::Face { face, body, .. } | Self::Developed { face, body, .. } => {
                Some((face, *body))
            }
            _ => None,
        }
    }

    /// A planar face plane without a placed frame: the default frame until
    /// the sketch is placed ([`SketchPlane::Face`]'s `placed`).
    pub fn on_face(face: FaceName, body: Option<BodyUid>) -> Self {
        Self::Face {
            face: Box::new(face),
            body,
            placed: None,
        }
    }

    /// The frame a planar face plane keeps from when the sketch was placed
    /// (mitcad#2409).
    pub fn placed(&self) -> Option<&SketchFrame> {
        match self {
            Self::Face { placed, .. } => placed.as_deref(),
            _ => None,
        }
    }

    /// Whether the planes are the same plane, a planar face's placed frame
    /// aside: what moving a sketch to another plane compares.
    pub fn same_plane(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Face { face, body, .. },
                Self::Face {
                    face: other_face,
                    body: other_body,
                    ..
                },
            ) => face == other_face && body == other_body,
            _ => self == other,
        }
    }

    /// Whether the sketch lies on a cylindrical or conical face in its
    /// developed coordinates (mitcad#1768).
    pub fn is_developed(&self) -> bool {
        matches!(self, Self::Developed { .. })
    }

    /// The frame of a plane through `point` with the outward `normal`, as
    /// for every planar face ([`DatumPlane::on_plane`]).
    pub fn face_frame(point: [f64; 3], normal: [f64; 3]) -> SketchFrame {
        Self::face_frame_placed(point, normal, None)
    }

    /// [`SketchPlane::face_frame`] of a face plane with the frame it had
    /// when the sketch was placed (mitcad#2409): that frame carried onto
    /// the plane ([`DatumPlane::carry`]); the default frame without one.
    pub fn face_frame_placed(
        point: [f64; 3],
        normal: [f64; 3],
        placed: Option<&SketchFrame>,
    ) -> SketchFrame {
        let plane = DatumPlane::on_plane(point, normalize(normal));
        match placed {
            Some(placed) => plane.carry(placed),
            None => plane.frame(),
        }
    }
}

/// `v` divided by its length; `v` itself when it has none.
fn normalize(v: [f64; 3]) -> [f64; 3] {
    unit_div_above(v, 0.0).unwrap_or(v)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FacePlane {
    face: FaceName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body: Option<BodyUid>,
    /// A sketch in a cylindrical or conical face's developed coordinates
    /// (mitcad#1768).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    developed: Option<DevelopedPlane>,
    /// A planar face's frame when the sketch was placed (mitcad#2409).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    placed: Option<Box<SketchFrame>>,
}

/// The developed form of a face plane (mitcad#1768): the angle about the
/// face's axis of the sketch's origin.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DevelopedPlane {
    #[serde(default)]
    angle: f64,
}

impl Serialize for SketchPlane {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Xy => serializer.serialize_str("xy"),
            Self::Xz => serializer.serialize_str("xz"),
            Self::Yz => serializer.serialize_str("yz"),
            Self::Construction(uid) => serializer.collect_str(uid),
            Self::Face { face, body, placed } => FacePlane {
                face: (**face).clone(),
                body: *body,
                developed: None,
                placed: placed.clone(),
            }
            .serialize(serializer),
            Self::Developed { face, body, angle } => FacePlane {
                face: (**face).clone(),
                body: *body,
                developed: Some(DevelopedPlane { angle: *angle }),
                placed: None,
            }
            .serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for SketchPlane {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match serde_json::Value::deserialize(deserializer)? {
            serde_json::Value::String(name) => match name.as_str() {
                "xy" => Ok(Self::Xy),
                "xz" => Ok(Self::Xz),
                "yz" => Ok(Self::Yz),
                other => other.parse().map(Self::Construction).map_err(|_| {
                    D::Error::custom(format!(
                        "unknown plane “{other}”, expected \"xy\", \"xz\", \"yz\", a \
                         construction plane like \"F5\" or {{\"face\": ...}}"
                    ))
                }),
            },
            value @ serde_json::Value::Object(_) => {
                let plane: FacePlane = serde_json::from_value(value).map_err(D::Error::custom)?;
                if let Some(placed) = &plane.placed {
                    if plane.developed.is_some() {
                        return Err(D::Error::custom(
                            "a developed face plane keeps no placed frame (its development sets \
                             it)",
                        ));
                    }
                    let finite = [placed.origin, placed.x_axis, placed.y_axis]
                        .iter()
                        .flatten()
                        .all(|v| v.is_finite());
                    let normal = cross(placed.x_axis, placed.y_axis);
                    if !finite || unit_above(normal, 0.0).is_none() {
                        return Err(D::Error::custom(
                            "a face plane's placed frame needs an origin and two axes that are \
                             not along each other",
                        ));
                    }
                }
                Ok(match plane.developed {
                    None => Self::Face {
                        face: Box::new(plane.face),
                        body: plane.body,
                        placed: plane.placed,
                    },
                    Some(developed) if developed.angle.is_finite() => Self::Developed {
                        face: Box::new(plane.face),
                        body: plane.body,
                        angle: developed.angle,
                    },
                    Some(_) => {
                        return Err(D::Error::custom(
                            "a developed face plane's angle must be a number",
                        ));
                    }
                })
            }
            _ => Err(D::Error::custom(
                "a plane is \"xy\", \"xz\", \"yz\", a construction plane like \"F5\" or \
                 {\"face\": ...}",
            )),
        }
    }
}

/// The sketch's own frame in its plane's frame (imports keep the file's
/// exact sketch frame this way): the origin and unit axes in the plane
/// frame's coordinates (x, y, normal).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameDef {
    pub origin: [f64; 3],
    pub x_axis: [f64; 3],
    pub y_axis: [f64; 3],
}

impl FrameDef {
    /// This frame placed in `plane`.
    pub fn apply(&self, plane: &SketchFrame) -> SketchFrame {
        let n = plane.normal();
        let place = |v: [f64; 3]| -> [f64; 3] {
            std::array::from_fn(|i| v[0] * plane.x_axis[i] + v[1] * plane.y_axis[i] + v[2] * n[i])
        };
        let o = place(self.origin);
        SketchFrame {
            origin: std::array::from_fn(|i| plane.origin[i] + o[i]),
            x_axis: normalize(place(self.x_axis)),
            y_axis: normalize(place(self.y_axis)),
        }
    }

    /// The own frame of a new sketch that shows the design upright
    /// (mitcad#692, Create Sketch's `upright`): its y axis, the screen's up
    /// when the sketch opens, is the design's +Z projected onto the plane,
    /// or the design's +Y when the plane is horizontal (its normal along
    /// ±Z). The normal stays the plane's, the side the sketch is drawn on,
    /// so the sketch is not mirrored, and x = y × normal: the screen's
    /// horizontal stays the sketch's x. `z` and `y` are the design's axes in
    /// the sketch's coordinates (its component's, through the occurrence
    /// the sketch is shown in). None when that is the plane's own frame
    /// (the XY plane, a top face) or no direction is found.
    ///
    /// `facing` is for a plane without an outside of its own, whose normal
    /// says nothing about the side to look from (the XZ origin plane,
    /// mitcad#1060): the side the sketch is seen from, in the same
    /// coordinates. When the plane's normal points away from it, the own
    /// frame's normal is the reversed one, and x = y × that normal, so the
    /// sketch is still not mirrored: on the XZ plane, seen from the
    /// design's -Y (the view cube's FRONT), x = +X, y = +Z, normal -Y.
    pub fn upright(
        plane: &SketchFrame,
        z: [f64; 3],
        y: [f64; 3],
        facing: Option<[f64; 3]>,
    ) -> Option<FrameDef> {
        let n = plane.normal();
        // The part of a direction in the plane; none when it is (within a
        // micro-radian) along the normal.
        let in_plane = |v: [f64; 3]| {
            let along = dot(n, v);
            unit_above(std::array::from_fn(|i| v[i] - along * n[i]), 1e-6)
        };
        let up = in_plane(z).or_else(|| in_plane(y))?;
        let seen_from = match facing {
            Some(side) if dot(n, side) < -1e-9 => n.map(|c| -c),
            _ => n,
        };
        let x = cross(up, seen_from);
        let local = |v: [f64; 3]| [dot(v, plane.x_axis), dot(v, plane.y_axis), 0.0];
        let frame = FrameDef {
            origin: [0.0; 3],
            x_axis: local(x),
            y_axis: local(up),
        };
        let same = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-12);
        (!(same(frame.x_axis, [1.0, 0.0, 0.0]) && same(frame.y_axis, [0.0, 1.0, 0.0])))
            .then_some(frame)
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        let finite = self
            .origin
            .iter()
            .chain(&self.x_axis)
            .chain(&self.y_axis)
            .all(|v| v.is_finite());
        let (x, y) = (self.x_axis, self.y_axis);
        let unit = |v: [f64; 3]| (dot(v, v).sqrt() - 1.0).abs() < 1e-6;
        if finite && unit(x) && unit(y) && dot(x, y).abs() < 1e-6 {
            Ok(())
        } else {
            Err("frame: the axes must be unit vectors at right angles".to_owned())
        }
    }
}

/// How a view that looks straight at a plane shows it upright.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UprightView {
    /// The plane's normal towards the eye.
    pub normal: [f64; 3],
    /// The screen's up, in the plane.
    pub up: [f64; 3],
}

/// The view that shows a plane as a new upright sketch on it opens
/// (mitcad#6565, Look At): [`FrameDef::upright`]'s frame for the plane with
/// the unit normal `normal`, everything in the design's coordinates. `side`
/// is the plane's [`SketchPlane::design_side`].
pub fn upright_view(normal: [f64; 3], side: Option<[f64; 3]>) -> UprightView {
    let plane = DatumPlane::on_plane([0.0; 3], normal).frame();
    let shown = match FrameDef::upright(&plane, [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], side) {
        Some(own) => own.apply(&plane),
        None => plane,
    };
    UprightView {
        normal: shown.normal(),
        up: shown.y_axis,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SketchDef<P = ParamId> {
    pub plane: SketchPlane,
    /// Where the plane is when it is another component's (mitcad#100,
    /// `links.rs`): a face, a construction plane or an origin plane of
    /// that component, moved into the sketch's coordinates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plane_link: Option<OccurrenceLink>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<Box<FrameDef>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<Entity>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Constraint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<Dimension<P>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub projections: Vec<Projection>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<SketchText>,
    /// Circular and rectangular patterns (copy groups, `pattern.rs`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub patterns: Vec<SketchPattern<P>>,
    /// Offsets with their distances (`offset.rs`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub offsets: Vec<SketchOffset<P>>,
    /// Texts whose text is a text parameter's value (mitcad#664).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub text_values: Vec<TextValue<P>>,
    /// Where the sketch lies on its plane (mitcad#787): an offset, a move,
    /// a rotation and a flip after the own frame (`placement.rs`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<Box<SketchPlacement<P>>>,
    /// Which use of a tool made which items (mitcad#1750, `steps.rs`):
    /// sketch mode's list of work steps. Not geometry: definitions that
    /// differ only in it are equal.
    #[serde(skip_serializing_if = "SketchSteps::is_empty")]
    pub steps: SketchSteps,
    /// Instances of the design's sketch blocks (mitcad#2110, `block.rs`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<crate::block::BlockInstance>,
    /// Conics whose Rho is a parameter (mitcad#2236, [`ConicRho`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conic_rhos: Vec<ConicRho<P>>,
    /// The formulas of its equation curves, each beside its fit point
    /// spline (mitcad#2237, `equation.rs`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub equations: Vec<crate::equation::EquationCurve>,
    /// The origin chosen on the plane (mitcad#3204, `origin.rs`): a face's
    /// centre, a vertex, an edge's centre or a construction point, the
    /// plane's frame moved there before the own frame and the placement.
    /// None: the plane's own origin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<Box<crate::origin::SketchOrigin>>,
    /// Projections of the assembly around the design, linked to the
    /// assembly's file (mitcad#3496, `assembly_projection.rs`): their
    /// entities keep their last geometry until an explicit update.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub assembly_projections: Vec<crate::assembly_projection::AssemblyProjection>,
    /// Projections with Projection Link off whose source is remembered
    /// (mitcad#3836, `projection_link.rs`): their entities are fixed
    /// reference geometry that keeps its place, as an unlinked
    /// projection's, and Projection Link on moves the record back to
    /// `projections`, so that they follow the same source again.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unlinked_projections: Vec<Projection>,
    /// Texts' heights, places, angles and spacings that follow parameters
    /// (mitcad#4328, `text_numbers.rs`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub text_numbers: Vec<crate::text_numbers::TextNumber<P>>,
    /// Linked Convert to Curve records (mitcad#4153, `curve_fits.rs`): the
    /// splines fitted again from their original pieces after every solve.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub curve_fits: Vec<crate::curve_fits::SketchCurveFit>,
    /// Mirrored conics that take their Rho from their originals
    /// (mitcad#6468, `conic.rs`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conic_links: Vec<crate::ConicLink>,
    /// Airfoils drawn from their values (mitcad#6184, `sketch_airfoil.rs`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub airfoils: Vec<crate::sketch_airfoil::SketchAirfoil<P>>,
}

impl<P> Default for SketchDef<P> {
    fn default() -> Self {
        Self {
            plane: SketchPlane::Xy,
            plane_link: None,
            frame: None,
            entities: Vec::new(),
            constraints: Vec::new(),
            dimensions: Vec::new(),
            projections: Vec::new(),
            texts: Vec::new(),
            patterns: Vec::new(),
            offsets: Vec::new(),
            text_values: Vec::new(),
            placement: None,
            steps: SketchSteps::default(),
            blocks: Vec::new(),
            conic_rhos: Vec::new(),
            equations: Vec::new(),
            origin: None,
            assembly_projections: Vec::new(),
            unlinked_projections: Vec::new(),
            text_numbers: Vec::new(),
            curve_fits: Vec::new(),
            conic_links: Vec::new(),
            airfoils: Vec::new(),
        }
    }
}

impl<P: Clone> SketchDef<P> {
    /// What the sketch lies on and where, without what it draws
    /// (mitcad#5495): its plane, its link to another component's plane,
    /// its own frame, its origin and its placement, every list empty. The
    /// `feature` query's `brief` answer, which a card or tooltip about the
    /// sketch reads instead of copying and writing out a dense drawing's
    /// tens of thousands of items.
    pub fn brief(&self) -> Self {
        Self {
            plane: self.plane.clone(),
            plane_link: self.plane_link.clone(),
            frame: self.frame.clone(),
            placement: self.placement.clone(),
            origin: self.origin.clone(),
            ..Self::default()
        }
    }
}

/// No placement: the default of files and commands without one.
fn no_placement<P>() -> Option<Box<SketchPlacement<P>>> {
    None
}

/// The file and command form; `shapes` is the transitional form of early
/// version 2 files, converted on reading.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SketchDefIn<P> {
    #[serde(default)]
    plane: SketchPlane,
    #[serde(default)]
    plane_link: Option<OccurrenceLink>,
    #[serde(default)]
    frame: Option<Box<FrameDef>>,
    #[serde(default)]
    entities: Vec<Entity>,
    #[serde(default)]
    constraints: Vec<Constraint>,
    #[serde(default = "Vec::new")]
    dimensions: Vec<Dimension<P>>,
    #[serde(default)]
    projections: Vec<Projection>,
    #[serde(default)]
    texts: Vec<SketchText>,
    #[serde(default = "Vec::new")]
    patterns: Vec<SketchPattern<P>>,
    #[serde(default = "Vec::new")]
    offsets: Vec<SketchOffset<P>>,
    #[serde(default = "Vec::new")]
    text_values: Vec<TextValue<P>>,
    #[serde(default = "no_placement")]
    placement: Option<Box<SketchPlacement<P>>>,
    #[serde(default = "Vec::new")]
    shapes: Vec<LegacyShape<P>>,
    /// None in designs saved before mitcad#1750.
    #[serde(default)]
    steps: SketchSteps,
    #[serde(default)]
    blocks: Vec<crate::block::BlockInstance>,
    #[serde(default = "Vec::new")]
    conic_rhos: Vec<ConicRho<P>>,
    #[serde(default)]
    equations: Vec<crate::equation::EquationCurve>,
    /// None in designs saved before mitcad#3204.
    #[serde(default)]
    origin: Option<Box<crate::origin::SketchOrigin>>,
    /// None in designs saved before mitcad#3496.
    #[serde(default)]
    assembly_projections: Vec<crate::assembly_projection::AssemblyProjection>,
    /// None in designs saved before mitcad#3836.
    #[serde(default)]
    unlinked_projections: Vec<Projection>,
    /// None in designs saved before mitcad#4328: the texts' own numbers.
    #[serde(default = "Vec::new")]
    text_numbers: Vec<crate::text_numbers::TextNumber<P>>,
    /// None in designs saved before mitcad#4153.
    #[serde(default)]
    curve_fits: Vec<crate::curve_fits::SketchCurveFit>,
    /// None in designs saved before mitcad#6468: their mirrored conics keep
    /// a Rho of their own.
    #[serde(default)]
    conic_links: Vec<crate::ConicLink>,
    /// None in designs saved before mitcad#6184.
    #[serde(default = "Vec::new")]
    airfoils: Vec<crate::sketch_airfoil::SketchAirfoil<P>>,
}

impl<'de, P: Deserialize<'de>> Deserialize<'de> for SketchDef<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let def = SketchDefIn::<P>::deserialize(deserializer)?;
        let mut sketch = SketchDef {
            plane: def.plane,
            plane_link: def.plane_link,
            frame: def.frame,
            entities: def.entities,
            constraints: def.constraints,
            dimensions: def.dimensions,
            projections: def.projections,
            texts: def.texts,
            patterns: def.patterns,
            offsets: def.offsets,
            text_values: def.text_values,
            // An empty placement is none (mitcad#787).
            placement: def.placement.filter(|p| !p.is_empty()),
            steps: def.steps,
            blocks: def.blocks,
            conic_rhos: def.conic_rhos,
            equations: def.equations,
            origin: def.origin,
            assembly_projections: def.assembly_projections,
            unlinked_projections: def.unlinked_projections,
            text_numbers: def.text_numbers,
            curve_fits: def.curve_fits,
            conic_links: def.conic_links,
            airfoils: def.airfoils,
        };
        if !def.shapes.is_empty() {
            if !sketch.entities.is_empty() || !sketch.dimensions.is_empty() {
                return Err(D::Error::custom(
                    "a sketch has \"shapes\" (older files) or \"entities\", not both",
                ));
            }
            let converted = convert(def.shapes, &|_| None);
            sketch.entities = converted.entities;
            sketch.constraints = converted.constraints;
            sketch.dimensions = converted.dimensions;
        }
        // The horizontal and vertical distances of a design saved before
        // mitcad#5804 without a stored direction take it once, from the
        // saved positions: the sketch opens as it was saved.
        sketch.settle_directions();
        Ok(sketch)
    }
}

/// The regions a profile reference finds ([`SketchOutput::found`]).
#[derive(Debug, Clone)]
pub struct FoundRegions<'a> {
    /// The main region first, then the other pieces in key order.
    pub regions: Vec<&'a Region>,
    /// Whether the key is the region's own.
    pub exact: bool,
}

impl FoundRegions<'_> {
    /// The regions as features use them for the reference `key`: the main
    /// one carries it, so that the faces made from it keep their names;
    /// the other pieces their own keys. A whole text's regions
    /// (mitcad#4339) each keep their own: they are the letters as the text
    /// lays out now.
    pub fn profiles(&self, key: &RegionKey) -> Vec<ProfileRegion> {
        self.regions
            .iter()
            .enumerate()
            .map(|(i, region)| ProfileRegion {
                key: if i == 0 && key.text().is_none() {
                    key.clone()
                } else {
                    region.profile.key.clone()
                },
                loops: region.profile.loops.clone(),
            })
            .collect()
    }

    /// The current keys, joined as a warning names them (`r{…} + r{…}`).
    pub fn keys(&self) -> String {
        self.regions
            .iter()
            .map(|r| r.profile.key.to_string())
            .collect::<Vec<_>>()
            .join(" + ")
    }

    /// The warning of a feature whose reference `key` to a region of
    /// `sketch` (its name) found these regions under other keys
    /// (mitcad#407); None for the region's own key.
    pub fn warning(&self, key: &RegionKey, sketch: &str) -> Option<String> {
        (!self.exact).then(|| {
            format!(
                "region {key} found as {} after a change in {sketch}",
                self.keys()
            )
        })
    }
}

/// Evaluated sketch: its frame, solved geometry and profile regions.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchOutput {
    pub frame: SketchFrame,
    /// The plane's frame alone, before the sketch's own frame and its
    /// placement: what a face sketch keeps its x direction from when it is
    /// placed (mitcad#2409). A curved face's sketch: its carrier plane.
    pub plane: SketchFrame,
    /// The frame before the placement on the plane (mitcad#787): the
    /// plane's frame with the sketch's own frame; `frame` when the sketch
    /// has no placement. What moves a sketch's own frame (Reorient Design)
    /// works on it.
    pub base: SketchFrame,
    pub regions: Vec<ProfileRegion>,
    /// Areas, centroids and outlines of the regions, in the same order.
    pub region_info: Vec<Region>,
    /// How the regions lie against each other, for references whose
    /// region a change renamed or split (mitcad#407).
    pub layout: Arc<Layout>,
    pub solved: Arc<Solved>,
    /// The texts' glyph outlines.
    pub texts: Arc<Vec<TextOutline>>,
    /// Entities of linked projections where their sources are now, when
    /// that differs from the definition (which keeps them where the last
    /// edit left them); see [`crate::project::with_moved`].
    pub moved: Arc<Vec<crate::Entity>>,
    /// The linked projections that did not follow their sources all the
    /// way at this evaluation (mitcad#232).
    pub follow: Arc<Vec<crate::project::ProjectionFollow>>,
    /// Linked projection ends that share a live source point, for Offset.
    pub offset_point_aliases: Arc<crate::OffsetPointAliases>,
    /// The regions of the sketch's own curves alone, for a sketch whose
    /// supporting face's edges bound its profiles (mitcad#1182).
    pub own: Arc<OwnRegions>,
    /// The definition with its offsets made again (mitcad#1234), its
    /// airfoils drawn anew (mitcad#6184) or its equation curves placed again
    /// (mitcad#6210) at this evaluation, with the stored one it was made
    /// from; None when none was. Queries show it, and edits
    /// and what links, copies or cuts out the sketch start from it, while the
    /// stored definition is the one it was made from.
    pub retrimmed: Option<Arc<RetrimmedDef>>,
    /// The face of a sketch on a cylindrical or conical face (mitcad#1768):
    /// the curves and regions lie on the carrier plane `frame` (its flat
    /// coordinates) and go onto the face by this map. None for a sketch on
    /// a plane.
    pub developed: Option<Arc<mitcad_model_base::developed::Development>>,
}

/// A sketch's definition with its offsets made again at an evaluation
/// (a parameter set outside the sketch, a linked projection that followed
/// its source, so that other curves vanish at their distances), its
/// airfoils drawn anew from their values (other numbers of control points,
/// mitcad#6184) or its equation curves placed again by their formulas
/// (mitcad#6210), and the stored definition it was made from (mitcad#1234).
#[derive(Debug, PartialEq)]
pub struct RetrimmedDef {
    pub from: SketchDef,
    pub def: SketchDef,
}

/// The regions a face sketch's own curves bound without the supporting
/// face's edges, found when a reference first needs them: a reference to
/// such a region that the face's edges cut into pieces (a design saved
/// before the face's edges bounded profiles, or a face that changed under
/// the sketch) still means the whole region, not the piece most like it,
/// whose extra lobe changed the bodies made from it (mitcad#1182). Empty
/// for a sketch that is not on a face.
///
/// It also keeps the pieces that the automatic boundaries (the face's
/// edges, its outline projected when the sketch was made) cut out of an
/// area of the user's curves before mitcad#2197, when they still bounded
/// profiles there ([`crate::regions::OwnAreaRegions::earlier`]): a
/// reference to one means that piece, as the design was saved.
///
/// And it keeps the curves as they were before the overlapping strokes of
/// the texts' glyphs were merged (mitcad#3465, [`TextOutline::unmerged`]):
/// a reference picked while the strokes cut a letter into pieces means the
/// merged region its piece lies in.
#[derive(Debug, Default)]
pub struct OwnRegions {
    curves: Vec<RegionCurve>,
    regions: OnceLock<Vec<Region>>,
    earlier: Vec<Region>,
    unmerged: Vec<RegionCurve>,
    unmerged_regions: OnceLock<Vec<Region>>,
}

impl OwnRegions {
    pub fn new(curves: Vec<RegionCurve>) -> Self {
        Self {
            curves,
            ..Self::default()
        }
    }

    /// With the curves as they were before the texts' overlapping strokes
    /// were merged (mitcad#3465): the sketch's own profile curves with the
    /// texts' contours as the fonts give them.
    pub fn with_unmerged(mut self, curves: Vec<RegionCurve>) -> Self {
        self.unmerged = curves;
        self
    }

    /// The regions before the texts' strokes were merged (computed on the
    /// first call); none when no text's were.
    pub fn unmerged(&self) -> &[Region] {
        self.unmerged_regions.get_or_init(|| {
            if self.unmerged.is_empty() {
                Vec::new()
            } else {
                regions_and_layout(&self.unmerged).0
            }
        })
    }

    /// With the pieces the automatic boundaries cut out of the own areas
    /// (mitcad#2197).
    pub fn with_earlier(mut self, earlier: Vec<Region>) -> Self {
        self.earlier = earlier;
        self
    }

    /// The regions (computed on the first call).
    pub fn regions(&self) -> &[Region] {
        self.regions
            .get_or_init(|| regions_and_layout(&self.curves).0)
    }

    /// The pieces the automatic boundaries cut out of the own areas, as
    /// profiles were bounded before mitcad#2197.
    pub fn earlier(&self) -> &[Region] {
        &self.earlier
    }

    /// The curves it is made of, and those before the texts' strokes were
    /// merged.
    pub(crate) fn curves(&self) -> [&[RegionCurve]; 2] {
        [&self.curves, &self.unmerged]
    }
}

/// Equal when the curves and the earlier pieces are: the regions follow
/// from the curves.
impl PartialEq for OwnRegions {
    fn eq(&self, other: &Self) -> bool {
        self.curves == other.curves
            && self.earlier == other.earlier
            && self.unmerged == other.unmerged
    }
}

impl SketchOutput {
    /// `def`, the stored definition of this evaluation, as it evaluated,
    /// when that differs: linked projections where their sources are
    /// ([`crate::project::with_moved`]), offsets made again, airfoils and
    /// equation curves as their values draw them.
    pub fn followed(&self, def: &SketchDef) -> Option<SketchDef> {
        // Its offsets made again for what vanishes at their distances now
        // (mitcad#1234), its airfoils drawn anew (mitcad#6184) or its
        // equation curves placed again (mitcad#6210), when the evaluation
        // was of this definition.
        if let Some(retrimmed) = self.retrimmed.as_ref().filter(|r| r.from == *def) {
            return Some(retrimmed.def.clone());
        }
        let moved = crate::project::with_moved(def, &self.moved);
        if self.offset_point_aliases.is_empty() || def.offsets.is_empty() {
            return moved;
        }
        let mut current = moved.unwrap_or_else(|| def.clone());
        for offset in &mut current.offsets {
            offset.point_aliases = self.offset_point_aliases.clone();
        }
        Some(current)
    }

    /// `def` as this evaluation drew it: [`SketchOutput::followed`], with
    /// every point and size where the solve put it. The stored ones are
    /// the last edit's: a dimension's parameter changed outside the sketch
    /// since then leaves them behind (mitcad#6905).
    pub fn drawn(&self, def: &SketchDef) -> SketchDef {
        let mut drawn = self.followed(def).unwrap_or_else(|| def.clone());
        self.solved.store(&mut drawn.entities);
        drawn
    }

    pub fn region(&self, key: &RegionKey) -> Option<&ProfileRegion> {
        self.regions.iter().find(|r| &r.key == key)
    }

    /// Its outline set (mitcad#2194, [`crate::outlines`]): the regions
    /// (indices into `regions`) at an even nesting depth, or none when two
    /// of its closed curves cross.
    pub fn outline_set(&self) -> crate::outlines::OutlineSet {
        crate::outlines::outline_set(&self.region_info, &self.layout)
    }

    /// The regions a reference means now, the main one first (mitcad#407):
    /// the region with its key; else the regions inside the outline its
    /// key traces on the changed curves (see [`Layout::pieces`]: the region
    /// renamed, or its pieces when the change split it), the one with the
    /// most curves in common first; else, when the key traces no outline,
    /// the region with the most curves in common, with every other region
    /// as like the key ([`Layout::best_matches`], mitcad#1993; the curves the
    /// user drew counting before the face's edges, mitcad#4410). None when no region
    /// shares a curve with it.
    pub fn found(&self, key: &RegionKey) -> Option<FoundRegions<'_>> {
        // A whole text (mitcad#4339): its ink as it lays out now, under the
        // regions' own keys; none when it has no letters (or is gone).
        if let Some(text) = key.text() {
            let regions = self.text_ink(text);
            return (!regions.is_empty()).then_some(FoundRegions {
                regions,
                exact: true,
            });
        }
        // A supporting face's edges that a stored curve on them stands for
        // now (projected, or their projection converted) are that curve
        // (mitcad#2051).
        let aliased = self.layout.aliased(key);
        let key = aliased.as_ref().unwrap_or(key);
        if let Some(region) = self.region_info.iter().find(|r| &r.profile.key == key) {
            return Some(FoundRegions {
                regions: vec![region],
                exact: true,
            });
        }
        // A piece that the face's edges or its automatic outline cut out of
        // an area of the user's curves before they stopped splitting it
        // (mitcad#2197): that piece, so that the design keeps its bodies.
        if let Some(region) = self.own.earlier().iter().find(|r| &r.profile.key == key) {
            return Some(FoundRegions {
                regions: vec![region],
                exact: true,
            });
        }
        // A region of the sketch's own curves alone that the supporting
        // face's edges now cut: the whole region, as its curves bound it
        // (mitcad#1182).
        if !key.segments().any(|s| s.curve.is_face_edge())
            && let Some(region) = self.own.regions().iter().find(|r| &r.profile.key == key)
        {
            return Some(FoundRegions {
                regions: vec![region],
                exact: true,
            });
        }
        // A piece of a letter as its overlapping strokes cut it before they
        // were merged (mitcad#3465): the merged region it lies in, the
        // letter whole, found under its new key.
        if let Some(region) = self.merged_region(key) {
            return Some(FoundRegions {
                regions: vec![region],
                exact: false,
            });
        }
        // A supporting face that is gone must not fall back to an
        // unrelated sketch region sharing just the drawn half of its key.
        // A face edge inside an area of the user's curves bounds no region
        // but is still there (mitcad#4410): the sketch's layout has it.
        let required: Vec<_> = key
            .segments()
            .map(|s| s.curve.clone())
            .filter(|c| c.is_face_edge())
            .collect();
        if !required.is_empty() {
            let available: BTreeSet<_> = self
                .regions
                .iter()
                .flat_map(|r| &r.loops)
                .flat_map(|l| &l.segments)
                .flat_map(|s| s.key.curves())
                .filter(|c| c.is_face_edge())
                .collect();
            if required
                .iter()
                .any(|c| !available.contains(c) && !self.layout.has_curve(c))
            {
                return None;
            }
        }
        let pieces: Vec<&Region> = self
            .layout
            .pieces(key)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|i| self.region_info.get(i))
            .collect();
        // A key that traces no outline finds every region as like it as the
        // best: an old region between curves that now bound regions apart
        // lies in each (mitcad#1993). The curves the user drew count first:
        // a face's edges that a change took off them do not draw the
        // reference to the face's leftover (mitcad#4410).
        let pieces = if pieces.is_empty() {
            self.layout.best_matches(&self.region_info, key)
        } else {
            pieces
        };
        let main = best_match(pieces.iter().copied(), key).or_else(|| pieces.first().copied())?;
        let mut regions = vec![main];
        regions.extend(pieces.into_iter().filter(|r| !std::ptr::eq(*r, main)));
        Some(FoundRegions {
            regions,
            exact: false,
        })
    }

    /// The regions inside the outline that the regions of `keys` made
    /// together when the keys were taken (mitcad#5891,
    /// [`crate::regions::joined_outline`]), traced on the curves as they
    /// are now: the pieces of an area picked in several regions that a
    /// change cut otherwise. None when the keys make no one outline
    /// together or it traces none now.
    pub fn found_together(&self, keys: &[&RegionKey]) -> Option<Vec<&Region>> {
        let outline = crate::regions::joined_outline(keys)?;
        let regions: Vec<&Region> = self
            .layout
            .pieces(&outline)?
            .into_iter()
            .filter_map(|i| self.region_info.get(i))
            .collect();
        (!regions.is_empty()).then_some(regions)
    }

    /// Whether `piece` is a piece the face's edges cut out of an area of the
    /// user's curves ([`OwnRegions::earlier`]) that lies inside `area`, a
    /// region of the sketch now (mitcad#4410): a feature that takes both
    /// (an old key of the piece found exactly, and another found as the
    /// whole area after the face changed) takes the area alone, as the
    /// piece is a part of it.
    pub fn piece_within(&self, piece: &ProfileRegion, area: &ProfileRegion) -> bool {
        use crate::geometry::polygon_contains;
        let Some(piece) = self
            .own
            .earlier()
            .iter()
            .find(|r| r.profile.loops == piece.loops)
        else {
            return false;
        };
        let Some(area) = self
            .region_info
            .iter()
            .find(|r| r.profile.loops == area.loops)
        else {
            return false;
        };
        crate::regions::deep_point(&piece.outline, &piece.holes, piece.centroid).is_some_and(|p| {
            polygon_contains(&area.outline, p) && !area.holes.iter().any(|h| polygon_contains(h, p))
        })
    }

    /// The regions of the ink of text `text` (mitcad#4339), in region
    /// order: those a point deep inside lies within an odd number of the
    /// text's glyph contours, as the text lays out now. The strokes of its
    /// letters, never a counter (the inside of an O); for a QR code its
    /// dark modules. Pieces that other curves of the sketch cut out of a
    /// stroke are ink too. Empty for a text that is not in the sketch or
    /// has no contours (an empty text).
    pub fn text_ink(&self, text: EntityUid) -> Vec<&Region> {
        text_ink_in(&self.texts, &self.region_info, text)
    }

    /// The regions of text `text` as it lays out now (mitcad#7368): its ink
    /// ([`SketchOutput::text_ink`]) and the openings in its letters.
    pub fn text_parts(&self, text: EntityUid) -> TextParts<'_> {
        text_parts_in(&self.texts, &self.region_info, text)
    }

    /// The region that holds the region `key` named before the overlapping
    /// strokes of the texts' glyphs were merged (mitcad#3465): every region
    /// then lies inside one region now, as the merge only takes curves
    /// away, so a point deep inside it tells which: a piece of a letter's
    /// ink finds the letter, a piece of a counter the counter. None when
    /// the key named no region then.
    fn merged_region(&self, key: &RegionKey) -> Option<&Region> {
        use crate::geometry::polygon_contains;
        let before = self.own.unmerged().iter().find(|r| &r.profile.key == key)?;
        let inside = crate::regions::deep_point(&before.outline, &before.holes, before.centroid)?;
        self.region_info.iter().find(|r| {
            polygon_contains(&r.outline, inside)
                && !r.holes.iter().any(|h| polygon_contains(h, inside))
        })
    }

    /// The main region a reference means ([`Self::found`]), carrying the
    /// referenced key so that the faces made from it keep their names.
    /// None when no region shares a curve with it.
    pub fn resolve_region(&self, key: &RegionKey) -> Option<ProfileRegion> {
        self.resolved(key).map(|region| ProfileRegion {
            key: key.clone(),
            loops: region.loops.clone(),
        })
    }

    /// The main region a reference means (as [`Self::found`] finds it)
    /// under its own, current key: what the application compares two
    /// references by (mitcad#199).
    pub fn resolved(&self, key: &RegionKey) -> Option<&ProfileRegion> {
        self.found(key).map(|found| &found.regions[0].profile)
    }

    pub fn status(&self) -> &SketchStatus {
        &self.solved.status
    }
}

impl<P> SketchDef<P> {
    pub const TYPE: &'static str = "sketch";
    pub const BASE_NAME: &'static str = "Sketch";

    pub fn new(plane: SketchPlane) -> Self {
        Self {
            plane,
            ..Self::default()
        }
    }

    /// Gives `f` each value with its slot, in the order of
    /// [`SketchDef::map_params`], without copying the sketch's entities,
    /// constraints and texts (mitcad#6623).
    ///
    /// Every field is named, with no `..`, so that a new one does not
    /// compile until it is said here whether it holds values: a parameter
    /// this does not give counts as unused and is removed.
    pub fn visit_params(&self, f: &mut dyn FnMut(&str, &P)) {
        let SketchDef {
            plane: _,
            plane_link: _,
            frame: _,
            entities: _,
            constraints: _,
            dimensions,
            projections: _,
            texts: _,
            patterns,
            offsets,
            text_values,
            placement,
            steps: _,
            blocks: _,
            conic_rhos,
            equations: _,
            origin: _,
            assembly_projections: _,
            unlinked_projections: _,
            text_numbers,
            curve_fits: _,
            conic_links: _,
            airfoils,
        } = self;
        for d in dimensions {
            d.visit_value(f);
        }
        for p in patterns {
            for (slot, value) in p.slots().iter().zip(p.values()) {
                f(slot, value);
            }
        }
        for o in offsets {
            f(&o.slot(), &o.distance);
        }
        for v in text_values {
            f(&v.slot(), &v.value);
        }
        if let Some(p) = placement {
            p.visit_value(f);
        }
        for r in conic_rhos {
            f(&r.slot(), &r.value);
        }
        for n in text_numbers {
            f(&n.slot(), &n.value);
        }
        for a in airfoils {
            a.visit_value(f);
        }
    }

    // Written by hand: dimensions, patterns and offsets map their own values.
    // A value added here is added to `visit_params` too.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SketchDef<Q>, E> {
        Ok(SketchDef {
            plane: self.plane.clone(),
            plane_link: self.plane_link.clone(),
            frame: self.frame.clone(),
            entities: self.entities.clone(),
            constraints: self.constraints.clone(),
            dimensions: self
                .dimensions
                .iter()
                .map(|d| d.map_value(f))
                .collect::<Result<_, _>>()?,
            projections: self.projections.clone(),
            texts: self.texts.clone(),
            patterns: self
                .patterns
                .iter()
                .map(|p| p.map_value(f))
                .collect::<Result<_, _>>()?,
            offsets: self
                .offsets
                .iter()
                .map(|o| o.map_value(f))
                .collect::<Result<_, _>>()?,
            text_values: self
                .text_values
                .iter()
                .map(|v| v.map_value(f))
                .collect::<Result<_, _>>()?,
            placement: match &self.placement {
                Some(p) => Some(Box::new(p.map_value(f)?)),
                None => None,
            },
            steps: self.steps.clone(),
            blocks: self.blocks.clone(),
            conic_rhos: self
                .conic_rhos
                .iter()
                .map(|r| r.map_value(f))
                .collect::<Result<_, _>>()?,
            equations: self.equations.clone(),
            origin: self.origin.clone(),
            assembly_projections: self.assembly_projections.clone(),
            unlinked_projections: self.unlinked_projections.clone(),
            text_numbers: self
                .text_numbers
                .iter()
                .map(|n| n.map_value(f))
                .collect::<Result<_, _>>()?,
            curve_fits: self.curve_fits.clone(),
            conic_links: self.conic_links.clone(),
            airfoils: self
                .airfoils
                .iter()
                .map(|a| a.map_value(f))
                .collect::<Result<_, _>>()?,
        })
    }

    /// The entity `id`. The entities are kept in the order they were made,
    /// which is the order of their ids, so it is looked up by halving
    /// first (mitcad#4966: a drawing inserted from a DXF is tens of
    /// thousands of entities, and a lookup per entity, as the `sketch`
    /// query's regions made, went through all of them each time); an
    /// entity elsewhere (entities in another order) is found by going
    /// through them. Ids are unique, so what the halving finds is it.
    pub fn entity(&self, id: EntityUid) -> Option<&Entity> {
        self.entity_index(id).map(|i| &self.entities[i])
    }

    pub fn entity_mut(&mut self, id: EntityUid) -> Option<&mut Entity> {
        self.entity_index(id).map(|i| &mut self.entities[i])
    }

    /// Where the entity `id` is in `entities` ([`Self::entity`]).
    fn entity_index(&self, id: EntityUid) -> Option<usize> {
        self.entities
            .binary_search_by_key(&id, |e| e.id)
            .ok()
            .or_else(|| self.entities.iter().position(|e| e.id == id))
    }

    /// The first entity id not used yet (points, curves and texts share
    /// the numbers). While a block is open in place, none from before it
    /// opened, also when the newest entity of then is deleted
    /// (mitcad#6922): the number tells what the edit of the block made
    /// ([`crate::block::OpenEdit::since`]).
    pub fn next_entity(&self) -> EntityUid {
        let used = self
            .entities
            .iter()
            .map(|e| e.id.0)
            .chain(self.texts.iter().map(|t| t.id.0));
        let since = self
            .blocks
            .iter()
            .filter_map(|b| b.open.as_ref())
            .map(|o| o.since);
        let free = used.max().map_or(1, |n| n + 1);
        EntityUid(since.fold(free, u32::max))
    }

    /// The first constraint id not used yet (constraints, dimensions,
    /// patterns and offsets share the numbers). While a block is open in
    /// place, none from before it opened, also when the newest of then is
    /// deleted: the number tells what the edit made
    /// ([`crate::block::OpenEdit::constraints_since`]).
    pub fn next_constraint(&self) -> ConstraintUid {
        let used = self
            .constraints
            .iter()
            .map(|c| c.id.0)
            .chain(self.dimensions.iter().map(|d| d.id.0))
            .chain(self.patterns.iter().map(|p| p.id.0))
            .chain(self.offsets.iter().map(|o| o.id.0))
            .chain(self.blocks.iter().map(|b| b.id.0))
            .chain(self.curve_fits.iter().map(|f| f.id.0))
            .chain(self.airfoils.iter().map(|a| a.id.0));
        let since = self
            .blocks
            .iter()
            .filter_map(|b| b.open.as_ref()?.constraints_since);
        let free = used.max().map_or(1, |n| n + 1);
        ConstraintUid(since.fold(free, u32::max))
    }

    /// `curves` (the sketch's profile curves, [`SketchDef::region_curves_of`])
    /// as the user's own curves and those of the face's outline that the
    /// sketch got when it was made ([`Projection::automatic`], mitcad#2197),
    /// which bound profiles only outside the areas of the own curves
    /// ([`crate::regions::own_area_regions`]). The outline's curves the
    /// user chose to bound profiles ([`Projection::boundaries`],
    /// mitcad#2551) are own curves.
    pub fn split_automatic(
        &self,
        curves: Vec<RegionCurve>,
    ) -> (Vec<RegionCurve>, Vec<RegionCurve>) {
        let automatic: BTreeSet<EntityUid> = self
            .projections
            .iter()
            .filter(|p| p.automatic)
            .flat_map(|p| {
                p.entities
                    .iter()
                    .filter(|r| !r.is_point())
                    .map(|r| r.uid())
                    .filter(|id| !p.boundaries.contains(id))
            })
            .collect();
        if automatic.is_empty() {
            return (curves, Vec::new());
        }
        curves.into_iter().partition(
            |c| !matches!(&c.uid, crate::topo::CurveId::Curve(id) if automatic.contains(id)),
        )
    }

    /// The curves that bound profiles: not construction.
    pub fn profile_curves(&self) -> impl Iterator<Item = &Entity> {
        self.entities
            .iter()
            .filter(|e| !e.is_point() && !e.construction)
    }

    /// The frame from the plane's frame and the stored override: the base
    /// frame, which the placement on the plane (mitcad#787, its values
    /// parameters) moves further at evaluation ([`SketchOutput::base`]).
    pub fn place(&self, plane: &SketchFrame) -> SketchFrame {
        match &self.frame {
            Some(frame) => frame.apply(plane),
            None => *plane,
        }
    }
}

impl SketchDef {
    /// A copy whose texts that follow text parameters (`text_values`,
    /// mitcad#664) have the parameters' texts, given by `text_of`.
    pub fn with_parameter_texts(
        &self,
        text_of: &mut dyn FnMut(ParamId) -> Result<String, String>,
    ) -> Result<SketchDef, String> {
        let mut def = self.clone();
        for v in &self.text_values {
            let text = text_of(v.value).map_err(|e| format!("text t{}: {e}", v.text.0))?;
            if let Some(t) = def.texts.iter_mut().find(|t| t.id == v.text) {
                t.text = text;
            }
        }
        Ok(def)
    }

    /// The parameter a conic's Rho follows (mitcad#2236), if it has one.
    pub fn conic_rho(&self, curve: EntityUid) -> Option<ParamId> {
        self.conic_rhos
            .iter()
            .find(|r| r.curve == curve)
            .map(|r| r.value)
    }

    /// `entities` with the Rho of each conic that follows a parameter
    /// (mitcad#2236) set from it, checked to lie between 0 and 1.
    pub fn with_conic_rhos(
        &self,
        entities: &mut [Entity],
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
        name: &dyn Fn(ParamId) -> String,
    ) -> Result<(), String> {
        for r in &self.conic_rhos {
            let v = value(r.value)?;
            crate::conic::check_rho(v).map_err(|e| format!("{}: {e}", name(r.value)))?;
            if let Some(EntityKind::Conic { rho, .. }) = entities
                .iter_mut()
                .find(|e| e.id == r.curve)
                .map(|e| &mut e.kind)
            {
                *rho = v;
            }
        }
        Ok(())
    }

    /// The parameter a text follows (mitcad#664), if it follows one.
    pub fn text_value(&self, text: EntityUid) -> Option<ParamId> {
        self.text_values
            .iter()
            .find(|v| v.text == text)
            .map(|v| v.value)
    }

    /// The solver inputs for driving dimensions with `value`'s values
    /// (checked against their ranges), driven ones without. Inactive ones
    /// (mitcad#721) are left out.
    pub fn dimension_inputs(
        &self,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
        name: &dyn Fn(ParamId) -> String,
    ) -> Result<Vec<DimensionInput<'_>>, String> {
        self.dimension_inputs_where(true, value, name)
    }

    /// The solver inputs of the dimensions the solve applies (`applied`)
    /// or of those it leaves out ([`SketchDef::dimension_applied`]); only the
    /// applied ones' values are checked against their ranges.
    fn dimension_inputs_where(
        &self,
        applied: bool,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
        name: &dyn Fn(ParamId) -> String,
    ) -> Result<Vec<DimensionInput<'_>>, String> {
        self.dimensions
            .iter()
            .filter(|d| self.dimension_applied(d) == applied)
            .map(|d| {
                let v = match d.value {
                    Some(id) => {
                        // An angle modulo a whole turn (mitcad#5804).
                        let v = crate::directions::applied_value(d.kind.range(), value(id)?);
                        if applied {
                            check_range(d.kind.range(), v)
                                .map_err(|e| format!("{} {e}", name(id)))?;
                        }
                        Some(v)
                    }
                    None => None,
                };
                Ok(DimensionInput {
                    id: d.id,
                    kind: &d.kind,
                    value: v,
                })
            })
            .collect()
    }

    /// The solver bindings of the patterns' copies with `value`'s values
    /// (checked against their ranges).
    pub fn pattern_bindings(
        &self,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
        name: &dyn Fn(ParamId) -> String,
    ) -> Result<Vec<Binding>, String> {
        let index = EntityIndex::new(&self.entities);
        let mut out = Vec::new();
        for pattern in &self.patterns {
            let mut values = Vec::new();
            for (slot, id) in pattern.slots().iter().zip(pattern.values()) {
                let v = value(*id)?;
                pattern::check_value(slot, v).map_err(|e| format!("{} {e}", name(*id)))?;
                values.push(v);
            }
            // A size increment leaves every copy a size (mitcad#3525).
            if let (Some(k), Some(step)) = (pattern.size_dimension(), values.get(2))
                && let Some(base) = self
                    .dimensions
                    .iter()
                    .find(|d| d.id == k)
                    .and_then(|d| d.value)
            {
                pattern.check_increment(value(base)?, *step)?;
            }
            out.extend(pattern.bindings(&values, &index, &self.dimensions));
        }
        // Block instances keep their block's shape (mitcad#2110).
        out.extend(self.block_bindings());
        Ok(out)
    }

    /// Solves with the given dimension, pattern and offset values (mm,
    /// rad): the solver moves everything but the curves of derived offsets,
    /// which are then computed from the solution.
    pub fn solve_with(
        &self,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
        name: &dyn Fn(ParamId) -> String,
    ) -> Result<Solved, SolveError> {
        self.solve_goals(value, name, &[])
    }

    /// The degrees of freedom each of `items` (redundant constraints or
    /// dimensions of this definition) still takes away from `solved`, its
    /// solution (mitcad#1992): the degrees of freedom of the sketch without
    /// it, solved from `solved`'s positions, less those of `solved`. Only
    /// those that take some away, in the order of `items`. A constraint the
    /// others imply in part (a Symmetry of an arc's ends about an axis
    /// through its centre: the ends equally far from the centre and mirrored
    /// across the axis are also level, so one of its two equations follows
    /// from the arc's own, while the other still holds them) is redundant to
    /// the solver, which reports the newest of a dependent set, although it
    /// changed the sketch; one the others imply in full takes nothing away
    /// and is not listed. An item that is not in the definition, or without
    /// which the sketch does not solve, is left out.
    pub fn freedom_taken(
        &self,
        solved: &Solved,
        items: &[ConstraintUid],
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
        name: &dyn Fn(ParamId) -> String,
    ) -> Vec<(ConstraintUid, usize)> {
        let mut at = self.clone();
        solved.store(&mut at.entities);
        let mut out = Vec::new();
        for k in items {
            let mut without = at.clone();
            let count = without.constraints.len() + without.dimensions.len();
            without.constraints.retain(|c| c.id != *k);
            without.dimensions.retain(|d| d.id != *k);
            if without.constraints.len() + without.dimensions.len() == count {
                continue;
            }
            let Ok(free) = without.solve_with(value, name) else {
                continue;
            };
            let taken = free.status.dof.saturating_sub(solved.status.dof);
            if taken > 0 {
                out.push((*k, taken));
            }
        }
        out
    }

    /// [`SketchDef::solve_with`], then pulls the goals as far as the
    /// constraints allow (a drag) when there are any.
    pub fn solve_goals(
        &self,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
        name: &dyn Fn(ParamId) -> String,
        goals: &[Goal],
    ) -> Result<Solved, SolveError> {
        self.solve_from(value, name, goals, None)
    }

    /// [`SketchDef::solve_with`] from this definition's positions, with
    /// every orientation choice of the solve taken where `oriented` has the
    /// geometry: the side of each point-line, line-line and tangent
    /// distance (an offset's distances among them), of each tangency, an
    /// angle's quadrant. `oriented` is the definition as stored when its
    /// linked projections moved to their sources' new places before the
    /// solve (mitcad#1047): a point dimensioned 0.5 mm from a projected
    /// line that moved 0.5 mm toward it lay on the moved line, and its side
    /// came out by chance; geometry tied to a projection keeps the side it
    /// has in the stored sketch, whatever the size of the move. Its entities
    /// are matched by id; one this definition lacks is not used.
    pub fn solve_oriented(
        &self,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
        name: &dyn Fn(ParamId) -> String,
        oriented: &[Entity],
    ) -> Result<Solved, SolveError> {
        self.solve_from(value, name, &[], Some(oriented))
    }

    fn solve_from(
        &self,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
        name: &dyn Fn(ParamId) -> String,
        goals: &[Goal],
        oriented: Option<&[Entity]>,
    ) -> Result<Solved, SolveError> {
        let inputs = self
            .dimension_inputs(value, name)
            .map_err(SolveError::new)?;
        let mut bindings = self
            .pattern_bindings(value, name)
            .map_err(SolveError::new)?;
        let patterns = bindings.len();
        // Offsets' tangent corners where their results touch (mitcad#890).
        bindings.extend(offset::tangent_corners(
            &self.offsets,
            &self.entities,
            &self.constraints,
        ));
        // With them, the offsets' helpers held in place and their own
        // constraints that the corners imply left out (mitcad#1171).
        let (anchors, left_out) = offset::independent(
            &self.offsets,
            &self.entities,
            &self.constraints,
            &self.dimensions,
            &bindings[patterns..],
        );
        bindings.extend(anchors);
        let mut restating: BTreeSet<ConstraintUid> = self
            .offsets
            .iter()
            .filter(|o| !o.derived)
            .map(|o| o.id)
            .collect();
        // An offset with round corners (mitcad#1774): a closed chain rounded
        // at every corner closes a loop of tangencies on its first result's
        // own dimensions (a line's parallel and distance, an arc's helper,
        // mitcad#1786); that is the offset's own as well.
        for o in self
            .offsets
            .iter()
            .filter(|o| !o.derived && !o.corners.is_empty())
        {
            restating.extend(offset::constraints_of(
                o,
                &self.entities,
                &self.constraints,
                &self.dimensions,
            ));
        }
        let index = EntityIndex::new(&self.entities);
        let mut skip = derived_entities(&self.offsets, &index);
        self.check_derived(&skip).map_err(SolveError::new)?;
        // The splines of linked Convert to Curve records and their inner
        // control points are computed after the solve (mitcad#4153); nothing
        // may hold them.
        let fitted = crate::curve_fits::fitted_entities(&self.curve_fits, &index);
        crate::curve_fits::check_fitted(&self.constraints, &self.dimensions, &fitted)
            .map_err(SolveError::new)?;
        skip.extend(fitted);
        // Offsets made by constraints start where their sources' offsets
        // are now (mitcad#641: a source moved farther than the distance
        // before the solve flipped them); in the geometry the orientation
        // comes from too, as they are there.
        // A result's free end goes by the shift a drag stored for it
        // (mitcad#2277); one a constraint or dimension names is theirs and
        // starts where it is stored (mitcad#4497).
        let seeds = self.offsets.iter().any(|o| !o.derived);
        let held = if seeds {
            offset::held_points(&self.constraints, &self.dimensions)
        } else {
            BTreeSet::new()
        };
        let seeded = seeds.then(|| {
            let mut entities = self.entities.clone();
            offset::seed(&self.offsets, &mut entities, &held, value);
            entities
        });
        let entities = seeded.as_deref().unwrap_or(&self.entities);
        // Conics take their Rho from their parameters (mitcad#2236), and a
        // pattern's and a mirror's copies from their originals
        // (mitcad#6468): a changed parameter runs no edit of the sketch.
        let copied = self.conic_sources();
        let rhoed = if self.conic_rhos.is_empty() && copied.is_empty() {
            None
        } else {
            let mut list = entities.to_vec();
            self.with_conic_rhos(&mut list, value, name)
                .map_err(SolveError::new)?;
            crate::conic::follow_originals(&copied, &mut list);
            Some(list)
        };
        let entities = rhoed.as_deref().unwrap_or(entities);
        let seeded_oriented = oriented.filter(|_| seeds).map(|o| {
            let mut entities = o.to_vec();
            offset::seed(&self.offsets, &mut entities, &held, value);
            entities
        });
        let oriented = seeded_oriented.as_deref().or(oriented);
        // The derived offsets at their distances, for the points held on
        // them (mitcad#2278); the distance is a known value of the solve.
        let mut derived = Vec::new();
        for o in self.offsets.iter().filter(|o| o.derived) {
            derived.push(crate::offset_hold::DerivedOffset {
                offset: o,
                distance: value(o.distance).map_err(SolveError::new)?,
            });
        }
        let extra = Extra {
            bindings: &bindings,
            skip: &skip,
            oriented,
            left_out: &left_out,
            restating: &restating,
            offsets: &derived,
        };
        let run = |entities: &[Entity], extra: &Extra<'_>| {
            if goals.is_empty() {
                solve_extra(entities, &self.constraints, &inputs, extra)
            } else {
                drag_extra(entities, &self.constraints, &inputs, extra, goals)
            }
        };
        let mut solved = match run(entities, &extra) {
            Ok(solved) => solved,
            // A sketch that fails says why as it did without the corners
            // held (mitcad#890): their tangencies restate what the offsets'
            // own constraints imply where the sources touch, and the
            // explanation at the failed solve's least-squares point counted
            // them, so that every constraint was named as contradicting.
            // Should the sketch solve without them, the failure is theirs
            // and its own explanation stands. (Without them, with every
            // constraint of the offsets, mitcad#1171.)
            Err(error) if bindings.len() > patterns => {
                let plain = Extra {
                    bindings: &bindings[..patterns],
                    skip: &skip,
                    oriented,
                    offsets: &derived,
                    ..Extra::default()
                };
                return Err(run(entities, &plain).err().unwrap_or(error));
            }
            Err(error) => return Err(error),
        };
        // A free end of an offset's result follows its source's end in this
        // very solve (mitcad#2277): the seed placed it by the source as
        // stored, and a source the solve moved (a parameter changed its
        // span) left it behind, as nothing ties a free end to its source.
        // Placed again from the solved source, by its shift, and solved
        // once more from there when one lagged. Not in a drag, whose goals
        // may be those ends: the next solve places them.
        let followed = (seeds && goals.is_empty())
            .then(|| {
                let mut again = entities.to_vec();
                solved.store(&mut again);
                offset::place_free_ends(&self.offsets, &mut again, &held, value).then_some(again)
            })
            .flatten();
        if let Some(again) = &followed
            && let Ok(second) = run(again, &extra)
        {
            solved = second;
        }
        let entities = followed.as_deref().unwrap_or(entities);
        // What of the inactive constraints and dimensions the solution does
        // not meet (mitcad#721).
        if self.has_inactive() {
            let mut at = entities.to_vec();
            solved.store(&mut at);
            let left_out = self
                .dimension_inputs_where(false, value, name)
                .unwrap_or_default();
            let inactive: BTreeSet<ConstraintUid> = self
                .constraints
                .iter()
                .filter(|c| !c.active)
                .map(|c| c.id)
                .chain(left_out.iter().map(|d| d.id))
                .collect();
            let plain = Extra {
                skip: &skip,
                offsets: &derived,
                ..Extra::default()
            };
            solved.status.unmet_inactive =
                crate::solve::unmet(&at, &self.constraints, &left_out, &plain)
                    .into_iter()
                    .filter(|k| inactive.contains(k))
                    .collect();
            // An inactive driven dimension constrains nothing either way:
            // it measures as an active one does, so that its reference
            // parameter never keeps a stale value (mitcad#723).
            for d in left_out.iter().filter(|d| d.value.is_none()) {
                if let Some(v) = crate::solve::measure_in(d.kind, &solved, &self.constraints) {
                    solved.status.driven.insert(d.id, v);
                }
            }
        }
        for o in &self.offsets {
            let v = value(o.distance).map_err(SolveError::new)?;
            if !(v.is_finite() && v > 0.0) {
                return Err(SolveError::new(format!(
                    "{} must be greater than zero, got {v}",
                    name(o.distance)
                )));
            }
        }
        offset::regenerate(&self.offsets, &self.entities, &mut solved, value)
            .map_err(SolveError::new)?;
        // Linked Convert to Curve splines fitted again from their solved
        // pieces (mitcad#4153).
        crate::curve_fits::regenerate(&self.curve_fits, &self.entities, &mut solved);
        // Derived curves are as determined as their sources.
        for o in self.offsets.iter().filter(|o| o.derived) {
            if o.curves
                .iter()
                .all(|c| solved.status.fully_constrained.contains(c))
            {
                let made = derived_entities(std::slice::from_ref(o), &index);
                solved.status.fully_constrained.extend(made);
            }
        }
        Ok(solved)
    }

    /// The profile regions of solved geometry and laid out texts.
    pub fn regions_of(&self, solved: &Solved, texts: &[TextOutline]) -> Vec<Region> {
        self.regions_and_layout_of(solved, texts).0
    }

    /// [`Self::regions_of`] with how the regions lie against each other.
    pub fn regions_and_layout_of(
        &self,
        solved: &Solved,
        texts: &[TextOutline],
    ) -> (Vec<Region>, Layout) {
        regions_and_layout(&self.region_curves_of(solved, texts))
    }

    /// Transient profile geometry, without adding entities to the sketch.
    /// Supporting-face boundaries can be combined with these curves by
    /// the model before finding the regions.
    pub fn region_curves_of(&self, solved: &Solved, texts: &[TextOutline]) -> Vec<RegionCurve> {
        let mut curves: Vec<RegionCurve> = self
            .profile_curves()
            .filter_map(|e| Some(RegionCurve::new(e.id, solved.curves.get(&e.id)?.clone())))
            .collect();
        for t in texts {
            curves.extend(t.region_curves());
        }
        curves
    }

    /// The sketch's own profile curves as they were before the overlapping
    /// strokes of the texts' glyphs were merged (mitcad#3465,
    /// [`OwnRegions::with_unmerged`]): the texts' contours as the fonts
    /// give them, without the automatic boundaries of a face sketch. None
    /// when no text's strokes were merged.
    pub fn unmerged_region_curves(
        &self,
        solved: &Solved,
        texts: &[TextOutline],
    ) -> Option<Vec<RegionCurve>> {
        if texts.iter().all(|t| t.unmerged.is_none()) {
            return None;
        }
        let before: Vec<TextOutline> = texts
            .iter()
            .map(|t| t.before_merge().unwrap_or_else(|| t.clone()))
            .collect();
        Some(
            self.split_automatic(self.region_curves_of(solved, &before))
                .0,
        )
    }

    /// The texts laid out with the kernel's fonts, or with the outlines
    /// stored with a text whose font is not installed, or with the design's
    /// own outlines ([`crate::StoredGlyphs::own`], mitcad#3875). Without
    /// font support (a test kernel) the texts have no outlines.
    pub fn text_outlines<K: Kernel + ?Sized>(
        &self,
        solved: &Solved,
        kernel: &K,
    ) -> Result<Vec<TextOutline>, String> {
        let mut out = Vec::new();
        for t in &self.texts {
            // A QR code's modules (mitcad#473).
            if let Some(code) = &t.code {
                out.push(crate::code::outline(t, code)?);
                continue;
            }
            // A font file's outlines, stored with the text (mitcad#473).
            if let Some(found) = text::font_file_glyphs(t) {
                let (glyphs, stored) = found?;
                let mut outline = text::layout(t, &glyphs, &solved.points, &solved.curves)?;
                outline.stored = stored;
                out.push(outline);
                continue;
            }
            // Right-to-left and joined scripts in an installed font: shaped
            // from the font's file (mitcad#473); not where the design's own
            // outlines stand in (mitcad#3875).
            let own = t.glyphs.as_ref().is_some_and(|g| g.own && g.fit(t));
            if !own
                && crate::fonts::needs_shaping(&t.text)
                && let Ok(source) = kernel.font_source(&text::request(t))
                && let Ok(font) =
                    crate::fonts::FontData::read(std::path::Path::new(&source.path), source.index)
            {
                let mut glyphs = font.shape(&t.text, source.synthetic_italic).glyphs;
                glyphs.family = source.family;
                out.push(text::layout(t, &glyphs, &solved.points, &solved.curves)?);
                continue;
            }
            let Some(glyphs) = installed_glyphs(t, kernel)? else {
                return Ok(Vec::new());
            };
            // The outlines the file stored with the text while its font is
            // missing (mitcad#416).
            let stored = text::stored_glyphs(t, &glyphs);
            let mut outline = text::layout(
                t,
                stored.as_ref().unwrap_or(&glyphs),
                &solved.points,
                &solved.curves,
            )?;
            outline.stored = stored.is_some();
            // One curve per edge of the file's own outlines (mitcad#3875).
            if outline.stored
                && let Some(g) = &t.glyphs
            {
                text::join_runs(&mut outline, g);
            }
            // Its pieces as the file's edges (mitcad#2930); after the runs
            // above, whose joined contours no longer add up to the edges.
            if let (Some(_), Some(g)) = (&stored, &t.glyphs) {
                outline.take_edges(g);
            }
            out.push(outline);
        }
        Ok(out)
    }
}

/// The glyphs of a request: the bundled single-line font's as the model
/// reads them, any other font's as the kernel does.
fn font_glyphs<K: Kernel + ?Sized>(
    request: &FontRequest<'_>,
    kernel: &K,
) -> Result<FontGlyphs, KernelError> {
    match crate::fonts::bundled(request.family) {
        Some(font) => Ok(font.shape(request.text, request.italic).glyphs),
        None => kernel.font_glyphs(request),
    }
}

/// The glyphs of a text in its installed font as the kernel gives them
/// (or the substitute font's, `fallback`, when it is not installed), with
/// the capitals' height a `cap_height` text needs and each character's own
/// advance for a text without kerning: what [`SketchDef::text_outlines`]
/// lays a text out with when no stored outlines stand in. None without
/// font support (a test kernel). The `.f3d` import compares a file's own
/// letters with these (mitcad#3875).
pub fn installed_glyphs<K: Kernel + ?Sized>(
    t: &SketchText,
    kernel: &K,
) -> Result<Option<FontGlyphs>, String> {
    let mut glyphs = match font_glyphs(&text::request(t), kernel) {
        Ok(glyphs) => glyphs,
        Err(KernelError::Unsupported(_)) => return Ok(None),
        Err(e) => return Err(format!("text t{}: {e}", t.id.0)),
    };
    if t.cap_height && glyphs.cap_height <= 0.0 {
        // The font's capital height: the top of an A (the glyph the file's own scale
        // follows: its apex is flat in a sans-serif face, but reaches the
        // serif overshoot of a roman one, 1387 against 1356 units for an H).
        let request = FontRequest {
            text: "A",
            ..text::request(t)
        };
        glyphs.cap_height = font_glyphs(&request, kernel)
            .map_err(|e| format!("text t{}: {e}", t.id.0))?
            .glyphs
            .first()
            .into_iter()
            .flat_map(|g| g.contours.iter().flatten().flatten())
            .map(|p| p[1])
            .fold(0.0, f64::max);
    }
    // Without kerning (mitcad#1177): each character's advance is
    // its own, as the font gives it for the character alone.
    if t.no_kerning {
        let mut own: BTreeMap<char, f64> = BTreeMap::new();
        for (c, g) in t.text.chars().zip(glyphs.glyphs.iter_mut()) {
            if c == '\n' {
                continue;
            }
            let advance = match own.get(&c) {
                Some(a) => *a,
                None => {
                    let one = c.to_string();
                    let request = FontRequest {
                        text: &one,
                        ..text::request(t)
                    };
                    let a = font_glyphs(&request, kernel)
                        .map_err(|e| format!("text t{}: {e}", t.id.0))?
                        .glyphs
                        .first()
                        .map_or(g.advance, |alone| alone.advance);
                    own.insert(c, a);
                    a
                }
            };
            g.advance = advance;
        }
    }
    Ok(Some(glyphs))
}

fn check_range(range: ValueRange, v: f64) -> Result<(), String> {
    let ok = match range {
        ValueRange::Positive => v.is_finite() && v > 0.0,
        ValueRange::NotNegative => v.is_finite() && v >= 0.0,
        ValueRange::Angle => (0.0..=std::f64::consts::PI).contains(&v),
        ValueRange::Signed => v.is_finite(),
        ValueRange::Sweep => v > 0.0 && v < std::f64::consts::TAU,
    };
    if ok {
        Ok(())
    } else {
        Err(match range {
            ValueRange::Positive => format!("must be greater than zero, got {v}"),
            ValueRange::NotNegative => format!("must not be negative, got {v}"),
            ValueRange::Signed => format!("must be a finite number, got {v}"),
            ValueRange::Angle => {
                format!("must be between 0 and 180 degrees, got {}°", v.to_degrees())
            }
            ValueRange::Sweep => format!(
                "must be more than 0 and less than 360 degrees, got {}°",
                v.to_degrees()
            ),
        })
    }
}

/// What kinds of entities a constraint or dimension accepts.
fn check_kinds(index: &EntityIndex<'_>, what: &str, refs: &[(Ref, Takes)]) -> Result<(), String> {
    for (r, takes) in refs {
        let entity = index
            .get(r.uid())
            .ok_or_else(|| format!("{what}: {r} does not exist"))?;
        // The midpoint of a line or an arc (mitcad#3356), where a point
        // goes: its curve's kind.
        if r.is_mid() {
            check_kinds(index, what, &[(Ref::Curve(r.uid()), MIDPOINT_OF)])?;
            continue;
        }
        if entity.is_point() != r.is_point() {
            return Err(point_or_curve(what, &r.to_string(), entity.is_point()));
        }
        if let Some(refusal) = takes.refusal(what, *r, &entity.kind) {
            return Err(refusal);
        }
    }
    Ok(())
}

/// The refusal of a point where a curve goes (`is_point`) or a curve
/// where a point goes, `what` naming the constraint or dimension and `r`
/// the entity: one whole message each, without the entity's kind as an
/// English word in it (mitcad#4798).
pub(crate) fn point_or_curve(what: &str, r: &str, is_point: bool) -> String {
    if is_point {
        format!("{what}: {r} is a point, not a curve")
    } else {
        format!("{what}: {r} is a curve, not a point")
    }
}

/// The curves a constraint or dimension takes in a place. Each refuses
/// another curve in a whole message of its own (mitcad#4798), not with
/// the kinds' names put into one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Takes {
    /// Any entity of the right sort, a point or a curve.
    Any,
    Line,
    /// The curves that have a midpoint to constrain (mitcad#3356).
    LineOrArc,
    CircleOrArc,
    /// The curves with a centre, for Concentric.
    Centred,
    Arc,
    /// An ellipse or an elliptical arc, for its radii.
    Elliptical,
}

impl Takes {
    /// The refusal of `kind` in this place, `what` naming the constraint
    /// or dimension and `r` the curve; none where it is taken.
    fn refusal(self, what: &str, r: Ref, kind: &EntityKind) -> Option<String> {
        use EntityKind as E;
        match self {
            Self::Any => None,
            Self::Line => {
                (!matches!(kind, E::Line { .. })).then(|| format!("{what}: {r} is not a line"))
            }
            Self::LineOrArc => (!matches!(kind, E::Line { .. } | E::Arc { .. }))
                .then(|| format!("{what}: {r} is not a line or an arc")),
            Self::CircleOrArc => (!matches!(kind, E::Circle { .. } | E::Arc { .. }))
                .then(|| format!("{what}: {r} is not a circle or an arc")),
            Self::Centred => (!matches!(
                kind,
                E::Circle { .. } | E::Arc { .. } | E::Ellipse { .. } | E::EllipticalArc { .. }
            ))
            .then(|| {
                format!("{what}: {r} is not a circle, an arc, an ellipse or an elliptical arc")
            }),
            Self::Arc => {
                (!matches!(kind, E::Arc { .. })).then(|| format!("{what}: {r} is not an arc"))
            }
            Self::Elliptical => (!matches!(kind, E::Ellipse { .. } | E::EllipticalArc { .. }))
                .then(|| format!("{what}: {r} is not an ellipse or an elliptical arc")),
        }
    }
}

/// Whether `refs` name a curve's midpoint with the curve itself, or with
/// its midpoint again (mitcad#3356).
fn mid_with_own_curve(refs: &[Ref]) -> bool {
    refs.iter().enumerate().any(|(i, m)| {
        m.is_mid()
            && refs
                .iter()
                .enumerate()
                .any(|(j, r)| i != j && r.uid() == m.uid())
    })
}

/// Why a curve of `kind` takes no Perpendicular (mitcad#2114), a whole
/// message for each kind (mitcad#1626); None for a line, a circle, an arc
/// or a spline (a spline only with a line, mitcad#3902).
fn not_perpendicular(kind: &EntityKind) -> Option<&'static str> {
    Some(match kind {
        EntityKind::Line { .. }
        | EntityKind::Circle { .. }
        | EntityKind::Arc { .. }
        | EntityKind::Spline { .. }
        | EntityKind::FittedSpline { .. } => {
            return None;
        }
        EntityKind::Point { .. } => {
            "Perpendicular takes lines, circles, arcs and splines, not a point"
        }
        EntityKind::Ellipse { .. } => {
            "Perpendicular takes lines, circles, arcs and splines, not an ellipse"
        }
        EntityKind::EllipticalArc { .. } => {
            "Perpendicular takes lines, circles, arcs and splines, not an elliptical arc"
        }
        EntityKind::Conic { .. } => {
            "Perpendicular takes lines, circles, arcs and splines, not a conic"
        }
    })
}

/// A Perpendicular of `a` and `b` refused in words when either is a curve
/// it does not take (mitcad#2114), or a spline goes with anything but a
/// line (mitcad#3902), the ids in the detail.
fn perpendicular_kinds(
    index: &EntityIndex<'_>,
    what: &str,
    a: EntityUid,
    b: EntityUid,
) -> Result<(), String> {
    for r in [a, b] {
        if let Some(e) = index.get(r)
            && let Some(why) = not_perpendicular(&e.kind)
        {
            return Err(crate::said(
                why,
                format!(
                    "{what}: {} is not a line, a circle, an arc or a spline",
                    Ref::Curve(r)
                ),
            ));
        }
    }
    let spline = |r: EntityUid| {
        index.get(r).is_some_and(|e| {
            matches!(
                e.kind,
                EntityKind::Spline { .. } | EntityKind::FittedSpline { .. }
            )
        })
    };
    // A sketch axis is a line; a reference the index does not have is
    // left to the solve.
    let not_line = |r: EntityUid| {
        index
            .get(r)
            .is_some_and(|e| !matches!(e.kind, EntityKind::Line { .. }))
    };
    for (s, other) in [(a, b), (b, a)] {
        if spline(s) && not_line(other) {
            return Err(crate::said(
                "Perpendicular takes a spline only with a line",
                format!(
                    "{what}: {} is a spline and {} no line",
                    Ref::Curve(s),
                    Ref::Curve(other)
                ),
            ));
        }
    }
    Ok(())
}

const LINE: Takes = Takes::Line;
/// The curves that have a midpoint to constrain (mitcad#3356).
const MIDPOINT_OF: Takes = Takes::LineOrArc;
const ROUND: Takes = Takes::CircleOrArc;
const ANY: Takes = Takes::Any;

impl<P> SketchDef<P> {
    /// Whether the solve applies a dimension (mitcad#721): an active one,
    /// unless it is the spacing of an inactive equal spacing.
    pub fn dimension_applied(&self, d: &Dimension<P>) -> bool {
        d.active
            && match d.kind {
                DimensionKind::Spacing { constraint } => self
                    .constraints
                    .iter()
                    .find(|c| c.id == constraint)
                    .is_none_or(|c| c.active),
                _ => true,
            }
    }

    /// Whether any constraint or dimension is inactive (mitcad#721).
    pub fn has_inactive(&self) -> bool {
        self.constraints.iter().any(|c| !c.active) || self.dimensions.iter().any(|d| !d.active)
    }

    /// Derived offset curves are computed, not solved: nothing may pattern
    /// them, and of the constraints and dimensions only a Coincident of a
    /// point of the sketch with one of their curves or points names them,
    /// which holds the point on the exact offset of the source
    /// (mitcad#2278, [`crate::offset_hold`]; that refuses a trimmed inner
    /// corner), a Tangent of a circle or an arc of the sketch with one
    /// of their curves, which holds the circle tangent to that exact offset
    /// (mitcad#3847), and a Perpendicular of a line of the sketch with one
    /// of their curves (mitcad#3902; that refuses a round corner and a
    /// curve other than a line).
    fn check_derived(&self, derived: &BTreeSet<EntityUid>) -> Result<(), String> {
        if derived.is_empty() {
            return Ok(());
        }
        let is = |u: EntityUid| derived.contains(&u);
        for c in &self.constraints {
            let refs = c.kind.refs();
            let Some(r) = refs.iter().find(|r| is(r.uid())) else {
                continue;
            };
            let held = match c.kind {
                // A point of the sketch on a computed curve or at a
                // computed point, either way round; not a computed point
                // on a curve of the sketch.
                ConstraintKind::Coincident {
                    point: Ref::Point(point),
                    entity,
                } => match entity {
                    Ref::Curve(e) => is(e) && !is(point),
                    Ref::Point(q) => is(q) != is(point),
                    // Not the midpoint of a computed curve (mitcad#3356),
                    // nor a handle's tip (mitcad#6707).
                    Ref::Mid(_) | Ref::Tip(_) => false,
                },
                // A circle or an arc of the sketch tangent to a computed
                // curve, not to a round corner (mitcad#3847); refused in
                // words otherwise.
                ConstraintKind::Tangent { .. } => {
                    let index = EntityIndex::new(&self.entities);
                    let is_result = |u: EntityUid| {
                        self.offsets
                            .iter()
                            .any(|o| o.derived && o.results.contains(&u))
                    };
                    match crate::offset_hold::tangent_pair(
                        &c.id, &c.kind, derived, &index, &is_result,
                    ) {
                        Some(Ok(_)) => true,
                        Some(Err(why)) => return Err(why),
                        None => false,
                    }
                }
                // A line of the sketch at right angles to a computed curve
                // (mitcad#3902; the solve refuses other curves in words).
                ConstraintKind::Perpendicular { a, b, .. } => is(a) != is(b),
                _ => false,
            };
            if !held {
                return Err(crate::offset_hold::refusal(&c.id, *r));
            }
        }
        for d in &self.dimensions {
            if let Some(r) = d.kind.refs().iter().find(|r| is(r.uid())) {
                return Err(crate::offset_hold::refusal(&d.id, *r));
            }
        }
        for p in &self.patterns {
            if let Some(r) = p.entities.iter().find(|r| derived.contains(&r.uid())) {
                return Err(format!(
                    "{}: {r} follows an offset and cannot be patterned",
                    p.id
                ));
            }
        }
        Ok(())
    }

    /// A new constraint's curves of a kind it does not take, refused in
    /// words before the sketch is solved with it (mitcad#2114): the
    /// solver's own refusal names its internal entity numbers.
    /// [`SketchDef::check_definition`] checks the rest when the edit ends.
    pub fn check_new_constraint(&self, id: ConstraintUid) -> Result<(), String> {
        let Some(c) = self.constraints.iter().find(|c| c.id == id) else {
            return Ok(());
        };
        let index = EntityIndex::new(&self.entities);
        // Not on a spline that follows its original pieces (mitcad#4153).
        crate::curve_fits::check_fitted::<ParamId>(
            std::slice::from_ref(c),
            &[],
            &crate::curve_fits::fitted_entities(&self.curve_fits, &index),
        )?;
        // Nor on an airfoil's inner control points (mitcad#6184).
        crate::sketch_airfoil::check_named::<ParamId>(
            std::slice::from_ref(c),
            &[],
            &crate::sketch_airfoil::inner_control_points(&self.airfoils, &index),
        )?;
        // A midpoint only of a line or an arc, and not with its own curve
        // (mitcad#3356), before the solve, which has no point for another
        // one's and would find the other always met.
        let refs = c.kind.refs();
        for r in refs.iter().filter(|r| r.is_mid()) {
            check_kinds(&index, &id.to_string(), &[(*r, ANY)])?;
        }
        if mid_with_own_curve(&refs) {
            return Err(format!("{id}: an entity is constrained to itself"));
        }
        match &c.kind {
            ConstraintKind::Perpendicular { a, b, .. } => {
                perpendicular_kinds(&index, &id.to_string(), *a, *b)
            }
            // A line to mirror about or a centre point apart from the two
            // (mitcad#3394).
            ConstraintKind::Symmetric { a, b, axis, .. } => {
                if axis == a || axis == b {
                    return Err(format!("{id}: an entity is constrained to itself"));
                }
                // The handles whose tips it takes (mitcad#6707).
                crate::spline_handles::check_constraint(
                    &index,
                    &self.equations,
                    &id.to_string(),
                    &c.kind,
                )?;
                let about = if axis.is_position() { ANY } else { LINE };
                check_kinds(&index, &id.to_string(), &[(*axis, about)])
            }
            // A handle the spline does not have, or the other side of the
            // same fit point (mitcad#3619): the solver would only call it
            // an invalid value.
            // A control polygon segment the spline does not have
            // (mitcad#4706).
            kind => {
                crate::spline_handles::check_constraint(
                    &index,
                    &self.equations,
                    &id.to_string(),
                    kind,
                )?;
                crate::polygon_segments::check_constraint(&index, &id.to_string(), kind)
            }
        }
    }

    /// A new dimension's tangent handles (mitcad#3619), refused in words
    /// before the sketch is solved with it, as
    /// [`SketchDef::check_new_constraint`] refuses a constraint's.
    pub fn check_new_dimension(
        &self,
        id: ConstraintUid,
        kind: &DimensionKind,
    ) -> Result<(), String> {
        let index = EntityIndex::new(&self.entities);
        // A midpoint only of a line or an arc (mitcad#4587), before the
        // solve, which has no point for another one's.
        for r in kind.refs().iter().filter(|r| r.is_mid()) {
            check_kinds(&index, &id.to_string(), &[(*r, ANY)])?;
        }
        // Not on a spline that follows its original pieces (mitcad#4153).
        let fitted = crate::curve_fits::fitted_entities(&self.curve_fits, &index);
        if let Some(r) = kind.refs().into_iter().find(|r| fitted.contains(&r.uid())) {
            return Err(crate::said(
                crate::curve_fits::FOLLOWS,
                format!("{id} names {r}, which a linked Convert to Curve computes"),
            ));
        }
        // Nor on an airfoil's inner control points (mitcad#6184).
        crate::sketch_airfoil::check_named::<ParamId>(
            &[],
            &[Dimension::new(id, kind.clone(), None)],
            &crate::sketch_airfoil::inner_control_points(&self.airfoils, &index),
        )?;
        crate::spline_handles::check_dimension(&index, &self.equations, &id.to_string(), kind)?;
        // A control polygon segment the spline does not have (mitcad#4706).
        crate::polygon_segments::check_dimension(&index, &id.to_string(), kind)
    }

    /// Whether the plane takes the origin chosen on it (mitcad#3204,
    /// `origin.rs`): a face's centre needs a planar face, a curved face's
    /// development sets the origin itself, and the points are found in the
    /// sketch's own component.
    fn check_origin(&self, origin: &crate::origin::SketchOrigin) -> Result<(), String> {
        use crate::origin::SketchOrigin;
        if self.plane.is_developed() {
            return Err(
                "a sketch on a curved face takes no origin of its own: the face sets it".to_owned(),
            );
        }
        match origin {
            SketchOrigin::FaceCenter if !matches!(self.plane, SketchPlane::Face { .. }) => Err(
                "only a planar face has a center for the sketch's origin; pick a vertex, an edge \
                 or a construction point instead"
                    .to_owned(),
            ),
            SketchOrigin::FaceCenter => Ok(()),
            _ if self.plane_link.is_some() => Err(
                "on another component's face the sketch's origin can be the face's center, not \
                 a point of its own"
                    .to_owned(),
            ),
            _ => Ok(()),
        }
    }

    /// The consistency of entities, constraints and dimensions.
    pub fn check_definition(&self) -> Result<(), String> {
        // A sketch on a curved face lies in its developed coordinates: no
        // frame of its own, no placement on the plane, no other
        // component's face (mitcad#1768).
        if self.plane.is_developed() {
            if self.frame.is_some() || self.placement.is_some() {
                return Err(
                    "a sketch on a curved face has no frame or placement of its own".to_owned(),
                );
            }
            if self.plane_link.is_some() {
                return Err(
                    "a sketch on a curved face lies on a face of its own component".to_owned(),
                );
            }
        }
        // The origin chosen on the plane (mitcad#3204).
        if let Some(origin) = &self.origin {
            self.check_origin(origin)?;
        }
        // Points, curves and texts share one id numbering (mitcad#1485):
        // the first one keeps its number and a later one is named with it.
        let mut ids: BTreeMap<EntityUid, String> = BTreeMap::new();
        let mut number = |what: &str, id: EntityUid, name: String| -> Result<(), String> {
            if id.0 == 0 {
                return Err(format!("{what} {name}: id 0 is not allowed"));
            }
            match ids.get(&id) {
                Some(first) if *first == name => {
                    Err(format!("{what} {name} is used more than once"))
                }
                Some(first) => Err(format!(
                    "{what} {name} has the id number of {first}: curves, points and texts \
                     share one numbering"
                )),
                None => {
                    ids.insert(id, name);
                    Ok(())
                }
            }
        };
        for e in &self.entities {
            number("entity", e.id, e.as_ref().to_string())?;
        }
        for t in &self.texts {
            number("text", t.id, format!("t{}", t.id.0))?;
        }
        let index = EntityIndex::new(&self.entities);
        for t in &self.texts {
            text::check(t, &index)?;
        }
        // Texts from text parameters (mitcad#664): one value per text.
        let mut valued = BTreeSet::new();
        for v in &self.text_values {
            if !self.texts.iter().any(|t| t.id == v.text) {
                return Err(format!("text_values: text t{} does not exist", v.text.0));
            }
            if !valued.insert(v.text) {
                return Err(format!("text_values: text t{} has two values", v.text.0));
            }
        }
        // Conics' Rho parameters (mitcad#2236): one per conic.
        let mut rhoed = BTreeSet::new();
        for r in &self.conic_rhos {
            match index.get(r.curve) {
                Some(e) if matches!(e.kind, EntityKind::Conic { .. }) => {}
                Some(_) => {
                    return Err(format!("conic_rhos: c{} is not a conic", r.curve.0));
                }
                None => {
                    return Err(format!("conic_rhos: curve c{} does not exist", r.curve.0));
                }
            }
            if !rhoed.insert(r.curve) {
                return Err(format!("conic_rhos: c{} has two values", r.curve.0));
            }
        }
        // Texts' numbers from parameters (mitcad#4328): one per number.
        crate::text_numbers::check(&self.text_numbers, &self.texts)?;
        let point = |what: &str, id: EntityUid| -> Result<(), String> {
            match index.get(id) {
                Some(e) if e.is_point() => Ok(()),
                Some(_) => Err(format!("{what}: p{} is a curve, not a point", id.0)),
                None => Err(format!("{what}: point p{} does not exist", id.0)),
            }
        };
        for e in &self.entities {
            let what = e.as_ref().to_string();
            for p in e.kind.points() {
                point(&what, p)?;
            }
            let finite = |v: f64| v.is_finite();
            match &e.kind {
                EntityKind::Point { at } => {
                    if !at.iter().all(|v| v.is_finite()) {
                        return Err(format!("{what} must be a finite point, got {at:?}"));
                    }
                }
                EntityKind::Line { start, end, .. } if start == end => {
                    return Err(format!("{what}: a line needs two points"));
                }
                EntityKind::Circle { radius, .. } if !(finite(*radius) && *radius > 0.0) => {
                    return Err(format!("{what}: the radius must be positive"));
                }
                EntityKind::Arc { center, start, end }
                    if center == start || center == end || start == end =>
                {
                    return Err(format!("{what}: an arc needs three points"));
                }
                EntityKind::Ellipse { minor_radius, .. }
                | EntityKind::EllipticalArc { minor_radius, .. }
                    if !(finite(*minor_radius) && *minor_radius > 0.0) =>
                {
                    return Err(format!("{what}: the minor radius must be positive"));
                }
                EntityKind::Spline {
                    degree,
                    control,
                    weights,
                    knots,
                } => {
                    let (p, n) = (*degree as usize, control.len());
                    if p == 0 || n < p + 1 {
                        return Err(format!(
                            "{what}: a spline of degree {p} needs at least {} control points",
                            p + 1
                        ));
                    }
                    if !weights.is_empty()
                        && (weights.len() != n
                            || weights.iter().any(|w| !(w.is_finite() && *w > 0.0)))
                    {
                        return Err(format!("{what}: one positive weight per control point"));
                    }
                    if !knots.is_empty()
                        && (knots.len() != n + p + 1 || knots.windows(2).any(|w| w[1] < w[0]))
                    {
                        return Err(format!("{what}: {} non-decreasing knots", n + p + 1));
                    }
                }
                EntityKind::FittedSpline { points, .. } if points.len() < 2 => {
                    return Err(format!("{what}: a spline needs two fit points"));
                }
                EntityKind::Conic {
                    start,
                    end,
                    apex,
                    rho,
                } => {
                    crate::conic::check_rho(*rho).map_err(|e| format!("{what}: {e}"))?;
                    if start == end || start == apex || end == apex {
                        return Err(format!("{what}: a conic needs three points"));
                    }
                }
                EntityKind::FittedSpline {
                    points,
                    closed: true,
                    ..
                } if points.len() < 3 => {
                    return Err(format!("{what}: a closed spline needs three fit points"));
                }
                // The fit points' own tangents (mitcad#2627).
                EntityKind::FittedSpline {
                    points, tangents, ..
                } if !tangents.is_empty() => {
                    crate::spline_tangents::check(points, tangents)
                        .map_err(|e| format!("{what}: {e}"))?;
                }
                _ => {}
            }
            if let EntityKind::Line {
                centerline: true, ..
            } = e.kind
                && e.construction
            {
                return Err(format!(
                    "{what}: a center line is not construction geometry"
                ));
            }
        }
        let mut constraint_ids = BTreeSet::new();
        for c in &self.constraints {
            if c.id.0 == 0 || !constraint_ids.insert(c.id) {
                return Err(format!(
                    "constraint {} is used more than once or is k0",
                    c.id
                ));
            }
            let what = c.id.to_string();
            use ConstraintKind as K;
            let p = Ref::Point;
            let cv = Ref::Curve;
            match &c.kind {
                K::Coincident { point, entity } => {
                    check_kinds(&index, &what, &[(*point, ANY), (*entity, ANY)])?;
                    if entity == point {
                        return Err(format!("{what}: a point is coincident with itself"));
                    }
                }
                K::Horizontal { line } | K::Vertical { line } => {
                    check_kinds(&index, &what, &[(cv(*line), LINE)])?;
                }
                K::HorizontalPoints { a, b } | K::VerticalPoints { a, b } => {
                    check_kinds(&index, &what, &[(*a, ANY), (*b, ANY)])?;
                }
                K::Parallel { a, b } | K::Collinear { a, b } => {
                    check_kinds(&index, &what, &[(cv(*a), LINE), (cv(*b), ANY)])?;
                }
                // Two lines, a line and a circle or arc, or two circles or
                // arcs (mitcad#2114); another kind is refused in words.
                K::Perpendicular { a, b, .. } => {
                    perpendicular_kinds(&index, &what, *a, *b)?;
                    check_kinds(&index, &what, &[(cv(*a), ANY), (cv(*b), ANY)])?;
                }
                K::Equal { a, b } => {
                    check_kinds(&index, &what, &[(cv(*a), ANY), (cv(*b), ANY)])?;
                }
                K::Tangent { a, b, at } | K::Smooth { a, b, at } => {
                    check_kinds(&index, &what, &[(cv(*a), ANY), (cv(*b), ANY)])?;
                    if let Some(q) = at {
                        check_kinds(&index, &what, &[(p(*q), ANY)])?;
                    }
                    // A spline smooth where it closes (mitcad#783).
                    let ends = index.get(*a).and_then(|e| e.kind.ends());
                    if a == b && (at.is_none() || ends != at.map(|q| (q, q))) {
                        return Err(format!(
                            "{what}: a curve is tangent to itself only at the point where both \
                             ends of a spline are"
                        ));
                    }
                }
                K::Concentric { a, b } => {
                    let round = Takes::Centred;
                    check_kinds(&index, &what, &[(cv(*a), round), (cv(*b), round)])?;
                }
                K::Midpoint { point, curve } => {
                    check_kinds(
                        &index,
                        &what,
                        &[(p(*point), ANY), (cv(*curve), MIDPOINT_OF)],
                    )?;
                }
                K::Symmetric { a, b, axis, .. } => {
                    // A line to mirror about, or a centre point (mitcad#3394).
                    let about = if axis.is_position() { ANY } else { LINE };
                    check_kinds(&index, &what, &[(*a, ANY), (*b, ANY), (*axis, about)])?;
                    if a.is_position() != b.is_position() {
                        return Err(format!("{what}: two points or two curves"));
                    }
                    if axis == a || axis == b {
                        return Err(format!("{what}: an entity is constrained to itself"));
                    }
                }
                K::EqualSpacing {
                    anchors,
                    mode,
                    direction,
                } => {
                    crate::spacing::check(&index, &what, anchors, *mode, *direction)?;
                }
                // Tangent handles of fit point splines (mitcad#3619).
                // Checked below, with the tips other kinds take as points
                // (mitcad#6707).
                K::HandleHorizontal { .. }
                | K::HandleVertical { .. }
                | K::HandleParallel { .. }
                | K::HandlePerpendicular { .. }
                | K::HandleEqual { .. }
                | K::HandleCollinear { .. }
                | K::HandleTangent { .. } => {}
                // Control polygon segments (mitcad#4706).
                K::SegmentHorizontal { .. }
                | K::SegmentVertical { .. }
                | K::SegmentParallel { .. }
                | K::SegmentPerpendicular { .. }
                | K::SegmentEqual { .. }
                | K::SegmentCollinear { .. } => {
                    crate::polygon_segments::check_constraint(&index, &what, &c.kind)?;
                }
                // A point on a segment or at its middle (mitcad#6573).
                K::SegmentCoincident { point, .. } => {
                    check_kinds(&index, &what, &[(*point, ANY)])?;
                    crate::polygon_segments::check_constraint(&index, &what, &c.kind)?;
                }
                K::SegmentMidpoint { point, .. } => {
                    check_kinds(&index, &what, &[(p(*point), ANY)])?;
                    crate::polygon_segments::check_constraint(&index, &what, &c.kind)?;
                }
            }
            crate::spline_handles::check_constraint(&index, &self.equations, &what, &c.kind)?;
            // A handle's tip as itself (mitcad#6707): it may be level or
            // plumb with its own fit point.
            let refs = c.kind.operands();
            if refs.windows(2).any(|w| w[0] == w[1]) || mid_with_own_curve(&refs) {
                return Err(format!("{what}: an entity is constrained to itself"));
            }
        }
        let mut spaced_once = BTreeSet::new();
        for d in &self.dimensions {
            if d.id.0 == 0 || !constraint_ids.insert(d.id) {
                return Err(format!(
                    "dimension {} is used more than once or is k0",
                    d.id
                ));
            }
            let what = d.id.to_string();
            use DimensionKind as D;
            let p = Ref::Point;
            let cv = Ref::Curve;
            let refs: Vec<(Ref, Takes)> = match &d.kind {
                D::Distance { a, b }
                | D::HorizontalDistance { a, b, .. }
                | D::VerticalDistance { a, b, .. } => {
                    if a == b {
                        return Err(format!("{what}: two different points"));
                    }
                    vec![(*a, ANY), (*b, ANY)]
                }
                // A curve's midpoint from its own line measures nothing
                // (mitcad#4587).
                D::PointLineDistance { point, line } => {
                    if *point == Ref::Mid(*line) {
                        return Err(format!(
                            "{what}: a line's midpoint has no distance from the line"
                        ));
                    }
                    vec![(*point, ANY), (cv(*line), LINE)]
                }
                D::LineDistance { a, b } | D::Angle { a, b, .. } => {
                    if a == b {
                        return Err(format!("{what}: two different lines"));
                    }
                    vec![(cv(*a), LINE), (cv(*b), LINE)]
                }
                D::TangentDistance {
                    circle, line, side, ..
                } => {
                    // Near or far (mitcad#2451); inside, the near side of a
                    // circle the line cuts (mitcad#3901).
                    if *side == TangentSide::NearFar {
                        return Err(format!(
                            "{what}: a tangent distance to a line takes side outside, inside or far"
                        ));
                    }
                    vec![(cv(*circle), ROUND), (cv(*line), LINE)]
                }
                D::ConcentricDistance { a, b } => {
                    if a == b {
                        return Err(format!("{what}: two different circles or arcs"));
                    }
                    vec![(cv(*a), ROUND), (cv(*b), ROUND)]
                }
                D::Length { line } => vec![(cv(*line), LINE)],
                D::Radius { curve } | D::Diameter { curve } => vec![(cv(*curve), ROUND)],
                D::ArcLength { arc } | D::ArcAngle { arc } => vec![(cv(*arc), Takes::Arc)],
                D::MajorRadius { ellipse } | D::MinorRadius { ellipse } => {
                    vec![(cv(*ellipse), Takes::Elliptical)]
                }
                D::LinearDiameter { axis, entity } => {
                    let other = if entity.is_point() { ANY } else { LINE };
                    vec![(cv(*axis), LINE), (*entity, other)]
                }
                // The common spacing of an equal spacing, one per constraint.
                D::Spacing { constraint } => {
                    let spaced = self.constraints.iter().any(|c| {
                        c.id == *constraint && matches!(c.kind, ConstraintKind::EqualSpacing { .. })
                    });
                    if !spaced {
                        return Err(format!("{what}: {constraint} is not an equal spacing"));
                    }
                    if !spaced_once.insert(*constraint) {
                        return Err(format!(
                            "{what}: {constraint} has another spacing dimension already"
                        ));
                    }
                    Vec::new()
                }
                D::TangentCircleDistance { a, b, .. } => {
                    if a == b {
                        return Err(format!("{what}: two different circles or arcs"));
                    }
                    vec![(cv(*a), ROUND), (cv(*b), ROUND)]
                }
                D::TangentPointDistance {
                    circle,
                    point,
                    side,
                } => {
                    // A circle and a point have one side each (mitcad#2451).
                    if *side == TangentSide::NearFar {
                        return Err(format!(
                            "{what}: a tangent distance to a point takes side outside, inside or far"
                        ));
                    }
                    vec![(cv(*circle), ROUND), (p(*point), ANY)]
                }
                // Tangent handles of fit point splines (mitcad#3619).
                // Checked below, with the tips other kinds measure from
                // (mitcad#6707).
                D::HandleLength { .. } | D::HandleAngle { .. } => Vec::new(),
                // Control polygon segments (mitcad#4706).
                D::SegmentLength { .. } | D::SegmentAngle { .. } => {
                    crate::polygon_segments::check_dimension(&index, &what, &d.kind)?;
                    Vec::new()
                }
            };
            check_kinds(&index, &what, &refs)?;
            crate::spline_handles::check_dimension(&index, &self.equations, &what, &d.kind)?;
            if let Some(text) = d.text
                && !text.iter().all(|v| v.is_finite())
            {
                return Err(format!("{what}: the text position must be finite"));
            }
        }
        for (i, projection) in self.projections.iter().enumerate() {
            if projection.entities.is_empty() {
                return Err(format!("projections[{i}]: no entities"));
            }
            for r in &projection.entities {
                check_kinds(&index, &format!("projections[{i}]"), &[(*r, ANY)])?;
            }
        }
        // Assembly projections (mitcad#3496) list entities of the sketch.
        for (i, projection) in self.assembly_projections.iter().enumerate() {
            if projection.entities.is_empty() {
                return Err(format!("assembly_projections[{i}]: no entities"));
            }
            for r in &projection.entities {
                check_kinds(&index, &format!("assembly_projections[{i}]"), &[(*r, ANY)])?;
            }
        }
        // Projections with Projection Link off (mitcad#3836) likewise.
        for (i, projection) in self.unlinked_projections.iter().enumerate() {
            if projection.entities.is_empty() {
                return Err(format!("unlinked_projections[{i}]: no entities"));
            }
            for r in &projection.entities {
                check_kinds(&index, &format!("unlinked_projections[{i}]"), &[(*r, ANY)])?;
            }
        }
        for p in &self.patterns {
            if p.id.0 == 0 || !constraint_ids.insert(p.id) {
                return Err(format!("pattern {} is used more than once or is k0", p.id));
            }
            p.check(&index)?;
            // A size increment's dimension sizes an original circle
            // (mitcad#3525).
            if let Some(k) = p.size_dimension()
                && p.sized_circle(&self.dimensions, &index).is_none()
            {
                return Err(format!(
                    "pattern {}: the size increment's {k} is no diameter or radius of a patterned circle",
                    p.id
                ));
            }
        }
        for o in &self.offsets {
            if o.id.0 == 0 || !constraint_ids.insert(o.id) {
                return Err(format!("offset {} is used more than once or is k0", o.id));
            }
            o.check(&index)?;
        }
        for b in &self.blocks {
            if b.id.0 == 0 || !constraint_ids.insert(b.id) {
                return Err(format!(
                    "block instance {} is used more than once or is k0",
                    b.id
                ));
            }
        }
        // Linked Convert to Curve records (mitcad#4153).
        for f in &self.curve_fits {
            if f.id.0 == 0 || !constraint_ids.insert(f.id) {
                return Err(format!(
                    "curve fit {} is used more than once or is k0",
                    f.id
                ));
            }
            f.check(&index)?;
        }
        crate::curve_fits::check_fitted(
            &self.constraints,
            &self.dimensions,
            &crate::curve_fits::fitted_entities(&self.curve_fits, &index),
        )?;
        // Airfoils (mitcad#6184), each with the geometry it draws.
        for a in &self.airfoils {
            if a.id.0 == 0 || !constraint_ids.insert(a.id) {
                return Err(format!("airfoil {} is used more than once or is k0", a.id));
            }
            a.parts(&index)?;
        }
        crate::sketch_airfoil::check_named(
            &self.constraints,
            &self.dimensions,
            &crate::sketch_airfoil::inner_control_points(&self.airfoils, &index),
        )?;
        self.check_instances()?;
        self.check_derived(&derived_entities(&self.offsets, &index))?;
        if let Some(frame) = &self.frame {
            frame.check()?;
        }
        // Equation curves (mitcad#2237): each a fit point spline, once.
        let mut equation_curves = BTreeSet::new();
        // The words "equation curve" in each whole message, not in a value
        // (mitcad#4798).
        for q in &self.equations {
            let c = q.curve.0;
            match self.entity(q.curve).map(|e| &e.kind) {
                Some(EntityKind::FittedSpline { .. }) => {}
                Some(_) => return Err(format!("equation curve c{c}: not a fit point spline")),
                None => return Err(format!("equation curve c{c}: the curve does not exist")),
            }
            if !equation_curves.insert(q.curve) {
                return Err(format!(
                    "equation curve c{c}: its formulas are there more than once"
                ));
            }
            q.check_fields()
                .map_err(|e| format!("equation curve c{c}: {e}"))?;
        }
        Ok(())
    }
}

impl SketchDef {
    /// Checks the dimension, pattern and offset values against their
    /// ranges (the feature's `FeatureInfo::check_values`).
    pub fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        // An inactive dimension's value is checked when it is activated
        // (mitcad#721).
        for d in self.dimensions.iter().filter(|d| self.dimension_applied(d)) {
            // In plain words for a person, the id for agents; the kind is
            // no value (mitcad#5071).
            if let Some(id) = d.value {
                let range = d.kind.range();
                check_range(range, crate::directions::applied_value(range, value(id))).map_err(
                    |e| {
                        crate::said(
                            format!("a dimension's value {e}"),
                            format!("{}: the value {e}", d.id),
                        )
                    },
                )?;
            }
        }
        for p in &self.patterns {
            for (slot, id) in p.slots().iter().zip(p.values()) {
                pattern::check_value(slot, value(*id)).map_err(|e| {
                    crate::said(
                        format!("a pattern's value {e}"),
                        format!("{slot}: the value {e}"),
                    )
                })?;
            }
        }
        for o in &self.offsets {
            check_range(ValueRange::Positive, value(o.distance))
                .map_err(|e| format!("offset distance {e}"))?;
        }
        // The placement on the plane (mitcad#787): any finite values.
        if let Some(placement) = &self.placement {
            placement.resolve(&mut |id| Ok::<f64, String>(value(id)))?;
        }
        Ok(())
    }
}

/// The curves of solved geometry by id, for callers outside the module.
pub fn curve_of(solved: &Solved, id: EntityUid) -> Option<&Curve2> {
    solved.curves.get(&id)
}

/// The regions of `regions` that are the ink of text `text` of `texts`
/// ([`SketchOutput::text_ink`]), in region order: also for a text laid out
/// outside a sketch, a V-Carve's typed text (mitcad#5836).
pub fn text_ink_in<'a>(
    texts: &[TextOutline],
    regions: &'a [Region],
    text: EntityUid,
) -> Vec<&'a Region> {
    text_parts_in(texts, regions, text).ink
}

/// The regions of a sketch that make up one of its texts
/// ([`SketchOutput::text_parts`]), each list in region order.
#[derive(Debug, Clone, Default)]
pub struct TextParts<'a> {
    /// The letters' strokes ([`SketchOutput::text_ink`]).
    pub ink: Vec<&'a Region>,
    /// The openings in the letters (the inside of an O, the two of a B):
    /// inside the text's contours, but not ink, and bounded outside by a
    /// curve of the text. A shape drawn inside an opening is a region of
    /// its own curves and none of them.
    pub openings: Vec<&'a Region>,
}

/// [`SketchOutput::text_parts`] of the text `text` of `texts` in `regions`.
fn text_parts_in<'a>(
    texts: &[TextOutline],
    regions: &'a [Region],
    text: EntityUid,
) -> TextParts<'a> {
    let contours = text_contours(texts, text);
    let mut parts = TextParts::default();
    if contours.is_empty() {
        return parts;
    }
    for region in regions {
        let Some(p) = crate::regions::deep_point(&region.outline, &region.holes, region.centroid)
        else {
            continue;
        };
        let around = contours
            .iter()
            .filter(|(points, b)| {
                p[0] >= b[0]
                    && p[1] >= b[1]
                    && p[0] <= b[2]
                    && p[1] <= b[3]
                    && crate::geometry::polygon_contains(points, p)
            })
            .count();
        if around % 2 == 1 {
            parts.ink.push(region);
        } else if around > 0
            && region
                .profile
                .key
                .segments()
                .any(|s| s.curve.text() == Some(text))
        {
            parts.openings.push(region);
        }
    }
    parts
}

/// Each glyph contour of the text `text` that bounds an area, as a closed
/// polygon of its pieces' samples, with its bounds.
fn text_contours(texts: &[TextOutline], text: EntityUid) -> Vec<(Vec<P2>, [f64; 4])> {
    texts
        .iter()
        .filter(|t| t.id == text)
        .flat_map(|t| &t.contours)
        .filter(|c| !c.stroke)
        .filter_map(|c| {
            let points: Vec<P2> = c
                .parts
                .iter()
                .flat_map(|part| {
                    let (lo, hi) = part.domain();
                    part.sample(lo, hi)
                })
                .collect();
            (points.len() >= 3).then(|| {
                let bounds = points.iter().fold(
                    [
                        f64::INFINITY,
                        f64::INFINITY,
                        f64::NEG_INFINITY,
                        f64::NEG_INFINITY,
                    ],
                    |b, p| {
                        [
                            b[0].min(p[0]),
                            b[1].min(p[1]),
                            b[2].max(p[0]),
                            b[3].max(p[1]),
                        ]
                    },
                );
                (points, bounds)
            })
        })
        .collect()
}

/// The glyph number of the text `text` a region's outlines are made of
/// (the lowest when several letters' strokes meet in it, mitcad#5836):
/// where a V-Carve's letter lies in its text. None for a region of no
/// glyph of that text.
pub fn region_glyph(region: &ProfileRegion, text: EntityUid) -> Option<u32> {
    region
        .loops
        .iter()
        .flat_map(|l| &l.segments)
        .filter_map(|s| match s.key.curve {
            crate::topo::CurveId::Glyph { text: t, glyph, .. } if t == text => Some(glyph),
            _ => None,
        })
        .min()
}

#[cfg(test)]
mod upright_tests {
    use super::{FrameDef, SketchFrame, SketchPlane, upright_view};
    use crate::datum::DatumPlane;

    const X: [f64; 3] = [1.0, 0.0, 0.0];
    const Y: [f64; 3] = [0.0, 1.0, 0.0];
    const Z: [f64; 3] = [0.0, 0.0, 1.0];

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-12)
    }

    /// The upright frame of a plane in the design (its axes, x and y), and
    /// whether it is stored (differs from the plane's own).
    fn upright(plane: &SketchFrame) -> ([f64; 3], [f64; 3], bool) {
        match FrameDef::upright(plane, Z, Y, None) {
            Some(own) => {
                own.check().unwrap();
                let placed = own.apply(plane);
                assert!(near(placed.origin, plane.origin), "the origin stays");
                assert!(near(placed.normal(), plane.normal()), "the normal stays");
                (placed.x_axis, placed.y_axis, true)
            }
            None => (plane.x_axis, plane.y_axis, false),
        }
    }

    /// A plane, its upright x and y in the design, and whether the own
    /// frame is stored.
    type Case<'a> = (&'a str, SketchFrame, [f64; 3], [f64; 3], bool);

    /// mitcad#692: the design's +Z up on every plane that is not
    /// horizontal, +Y on a horizontal one; the normal kept, x = up ×
    /// normal.
    #[test]
    fn upright_frames_put_the_design_z_up() {
        let face = |normal: [f64; 3]| DatumPlane::on_plane([5.0, 7.0, 3.0], normal).frame();
        let s = 0.6;
        let c = 0.8;
        let cases: [Case<'_>; 7] = [
            ("+Z face", face(Z), X, Y, false),
            ("-Z face", face([0.0, 0.0, -1.0]), [-1.0, 0.0, 0.0], Y, true),
            ("+X face", face(X), Y, Z, false),
            ("-X face", face([-1.0, 0.0, 0.0]), [0.0, -1.0, 0.0], Z, true),
            ("+Y face", face(Y), [-1.0, 0.0, 0.0], Z, true),
            ("-Y face", face([0.0, -1.0, 0.0]), X, Z, false),
            // Slanted, facing +Y and up: its own y points down the slope.
            (
                "slanted face",
                face([0.0, s, c]),
                [-1.0, 0.0, 0.0],
                [0.0, -c, s],
                true,
            ),
        ];
        for (name, plane, x, y, stored) in cases {
            let (got_x, got_y, got_stored) = upright(&plane);
            assert!(near(got_x, x), "{name}: x {got_x:?}, expected {x:?}");
            assert!(near(got_y, y), "{name}: y {got_y:?}, expected {y:?}");
            assert_eq!(got_stored, stored, "{name}: stored");
        }
        // The design's axes in other coordinates (a sketch of a component
        // shown through a turned occurrence): there they are the given ones.
        let plane = face(Z);
        let own = FrameDef::upright(&plane, [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], None).unwrap();
        let placed = own.apply(&plane);
        assert!(near(placed.y_axis, [0.0, -1.0, 0.0]), "{:?}", placed.y_axis);
        assert!(near(placed.x_axis, [-1.0, 0.0, 0.0]), "{:?}", placed.x_axis);
    }

    /// mitcad#6565: Look At shows a plane as a new sketch on it opens: +Z
    /// up, +Y up on a horizontal plane, from the normal's side; the XZ
    /// origin plane from FRONT, also one a component's placement tilts.
    #[test]
    fn an_upright_view_is_a_new_sketchs() {
        let (s, c) = (0.6, 0.8);
        let xz = SketchPlane::Xz.design_side();
        let cases = [
            ("top", Z, None, Z, Y),
            ("bottom", [0.0, 0.0, -1.0], None, [0.0, 0.0, -1.0], Y),
            ("front", [0.0, -1.0, 0.0], None, [0.0, -1.0, 0.0], Z),
            ("back", Y, None, Y, Z),
            ("right", X, None, X, Z),
            ("left", [-1.0, 0.0, 0.0], None, [-1.0, 0.0, 0.0], Z),
            ("slanted", [s, 0.0, c], None, [s, 0.0, c], [-c, 0.0, s]),
            ("XZ", Y, xz, [0.0, -1.0, 0.0], Z),
            ("placed XZ", [0.0, c, s], xz, [0.0, -c, -s], [0.0, -s, c]),
            ("XY", Z, SketchPlane::Xy.design_side(), Z, Y),
            ("YZ", X, SketchPlane::Yz.design_side(), X, Z),
        ];
        for (name, normal, side, seen, up) in cases {
            let view = upright_view(normal, side);
            assert!(near(view.normal, seen), "{name}: normal {:?}", view.normal);
            assert!(near(view.up, up), "{name}: up {:?}", view.up);
        }
    }

    /// mitcad#1060: a plane seen from a given side. The XZ origin plane
    /// (normal +Y) seen from -Y: x = +X, y = +Z, the normal reversed to -Y,
    /// the frame right-handed (not mirrored). A plane whose normal already
    /// points to that side, or lies across it, keeps its normal.
    #[test]
    fn a_plane_seen_from_a_side_turns_its_normal_there() {
        let minus_y = [0.0, -1.0, 0.0];
        let xz = crate::datum::OriginDatum::Xz.datum();
        let crate::datum::Datum::Plane(xz) = xz else {
            panic!("XZ is a plane")
        };
        let plane = xz.frame();
        let own = FrameDef::upright(&plane, Z, Y, Some(minus_y)).unwrap();
        own.check().unwrap();
        let placed = own.apply(&plane);
        assert!(near(placed.origin, [0.0; 3]), "{:?}", placed.origin);
        assert!(near(placed.x_axis, X), "x {:?}", placed.x_axis);
        assert!(near(placed.y_axis, Z), "y {:?}", placed.y_axis);
        assert!(
            near(placed.normal(), minus_y),
            "normal {:?}",
            placed.normal()
        );
        // Without a side: the plane's normal as before (x = -X).
        let kept = FrameDef::upright(&plane, Z, Y, None).unwrap().apply(&plane);
        assert!(near(kept.x_axis, [-1.0, 0.0, 0.0]), "x {:?}", kept.x_axis);
        assert!(near(kept.normal(), Y), "normal {:?}", kept.normal());
        // A face already facing -Y, and one facing +X, are not turned.
        let face = |normal: [f64; 3]| DatumPlane::on_plane([5.0, 7.0, 3.0], normal).frame();
        for normal in [minus_y, X] {
            let plane = face(normal);
            let placed = match FrameDef::upright(&plane, Z, Y, Some(minus_y)) {
                Some(own) => own.apply(&plane),
                None => plane,
            };
            assert!(
                near(placed.normal(), normal),
                "{normal:?}: {:?}",
                placed.normal()
            );
        }
    }
}

#[cfg(test)]
mod placed_frame_tests {
    use super::{SketchFrame, SketchPlane};
    use mitcad_vec3::{dot, norm, sub};
    use serde_json::json;

    /// mitcad#2409: a face plane keeps the frame it had when the sketch was
    /// placed as `placed`; one written without it (a design saved before)
    /// reads and writes as it was.
    #[test]
    fn a_face_plane_keeps_its_placed_frame_in_the_file() {
        let old = json!({"face": "F2:side(c2[c1,c3])", "body": "F2.b0"});
        let plane: SketchPlane = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(plane.placed(), None);
        assert_eq!(serde_json::to_value(&plane).unwrap(), old);

        let frame = json!({"origin": [60.0, 0.0, 0.0], "x_axis": [0.0, -1.0, 0.0], "y_axis": [0.0, 0.0, -1.0]});
        let kept = json!({"face": "F2:side(c2[c1,c3])", "body": "F2.b0", "placed": frame});
        let with_frame: SketchPlane = serde_json::from_value(kept.clone()).unwrap();
        assert_eq!(
            with_frame.placed(),
            Some(&SketchFrame {
                origin: [60.0, 0.0, 0.0],
                x_axis: [0.0, -1.0, 0.0],
                y_axis: [0.0, 0.0, -1.0],
            })
        );
        assert_eq!(serde_json::to_value(&with_frame).unwrap(), kept);
        // The same face, its placed frame aside.
        assert!(with_frame.same_plane(&plane));
        assert_ne!(with_frame, plane);
        let top = SketchPlane::on_face("F2:end(r{c1})".parse().unwrap(), None);
        assert!(!with_frame.same_plane(&top));
        assert!(SketchPlane::Xy.same_plane(&SketchPlane::Xy));
        assert!(!SketchPlane::Xy.same_plane(&SketchPlane::Xz));

        // Axes along each other, or a developed plane's frame: refused.
        let along = json!({"face": "F2:top", "placed": {"origin": [0.0, 0.0, 0.0], "x_axis": [1.0, 0.0, 0.0], "y_axis": [2.0, 0.0, 0.0]}});
        assert!(serde_json::from_value::<SketchPlane>(along).is_err());
        let developed =
            json!({"face": "F2:side(c1)", "developed": {"angle": 0.5}, "placed": frame});
        assert!(serde_json::from_value::<SketchPlane>(developed).is_err());
    }

    /// The frame of a face tilted the other way about its hinge: carried
    /// with the face from the placed frame, where the default rule turns
    /// half a turn and moves the origin along the face.
    #[test]
    fn a_placed_frame_survives_a_tilt_of_the_other_sign() {
        let angle = 8f64.to_radians();
        let normal = |sign: f64| [angle.cos(), sign * angle.sin(), 0.0];
        let hinge = [60.0, 0.0, 0.0];
        let placed = SketchPlane::face_frame(hinge, normal(1.0));
        let flipped = SketchPlane::face_frame(hinge, normal(-1.0));
        assert!(dot(placed.x_axis, flipped.x_axis) < -0.9);
        let carried = SketchPlane::face_frame_placed(hinge, normal(-1.0), Some(&placed));
        assert!(dot(placed.x_axis, carried.x_axis) > 0.9);
        assert!((dot(carried.normal(), normal(-1.0)) - 1.0).abs() < 1e-12);
        // The origin keeps its distance from the hinge line (along z).
        let from_hinge = |p: [f64; 3]| norm(sub([p[0], p[1], 0.0], hinge));
        assert!((from_hinge(carried.origin) - from_hinge(placed.origin)).abs() < 1e-9);
        // Without a placed frame, the default.
        assert_eq!(
            SketchPlane::face_frame_placed(hinge, normal(1.0), None),
            placed
        );
    }
}
