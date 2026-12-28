// SPDX-License-Identifier: MIT
//! Intersection Curve (mitcad#1405): the 3D curve whose views along two
//! sketches' normals are curves of those sketches. Each input is a chain
//! of one sketch's curves ([`SketchCurves`], as a sweep's path takes them),
//! of a planar sketch or of a 3D sketch (mitcad#1550: its curves where they
//! lie in space, swept along the normal of its support plane, as its
//! Project takes geometry onto that plane);
//! the geometry kernel sweeps each chain along its own sketch's normal,
//! through the other's extent, and crosses the two surfaces
//! ([`Kernel::intersection_curves`]). The pieces it gives are joined here
//! into a curve that does not branch; a result that branches is refused,
//! saying where. The curve follows both sketches: it is made again whenever
//! either changes.
//!
//! A result in several runs apart (a tube through a tube, a plane along a
//! tube) is kept whole (mitcad#6788): the runs one after another, ordered
//! by how near their nearer end lies to where the curve starts, each
//! running from that end ([`joined_curve`]). [`IntersectionCurveDef::keep`]
//! keeps only the run nearest a point. What needs one continuous curve (a
//! path, a rail, a rib's curves) refuses a curve in several runs in words
//! ([`check_continuous`]), whichever feature made it.
//!
//! The curve is the feature's output ([`Extras::curve`]): later
//! features take it as a path, `{"feature": "F5"}`
//! ([`PathRef::FeatureCurve`](super::PathRef::FeatureCurve)); its pieces
//! are named `F5:curve1`, `F5:curve2`, ... in order along it. It runs from
//! the end nearer to where the first chain starts. [`CurveChain`] measures
//! it along its length for the paths that place things along one (a path
//! pattern, a construction plane or point along a path): along its exact
//! pieces, their speed integrated (mitcad#1417), not along chords. A rib or
//! a web grows from it in the plane it lies in ([`curve_plane`]).
//!
//! Since mitcad#1777 either input may instead be faces, surface bodies or
//! solid bodies ([`CurveSide::Geometry`]): both sides then meet as they are,
//! the kernel's section of the shapes ([`Kernel::shape_section`]), and the
//! curve runs from its end nearer to the component's origin. Since
//! mitcad#3532 an input of faces and bodies may instead be one origin or
//! construction plane (or a fixed plane): the curve is then where the
//! plane cuts the other input's faces and bodies ([`Kernel::section_curves`],
//! as a sketch's Intersect takes the section into a sketch), a standalone
//! section curve that follows the plane and the bodies.
//!
//! Since mitcad#4962 one input may be sketch curves and the other faces or
//! bodies: the Projected Curve. The chain is swept along a direction (its
//! sketch's normal, or the `direction` picked: an axis, a straight edge, a
//! sketch line or a plane's normal), one way (`both_sides` false, against
//! it with `flip`) or both ways, far enough to pass through the faces and
//! bodies ([`face_refs::sweep_length`](super::face_refs)), and the swept
//! surface is sectioned with them ([`Kernel::shape_section`]): the curves'
//! shadow on the faces along the direction, joined into a curve that
//! runs from its end nearer to where the chain starts. Its default name is
//! `ProjectedCurve<n>` ([`IntersectionCurveDef::PROJECTED_BASE_NAME`]).
//!
//! Since mitcad#6977 the curves projected may also be a curve feature's
//! curve ([`CurveSide::Feature`]: a Blend Curve's, a Composite Curve's),
//! which has no sketch normal and so takes a `direction`; and with `normal`
//! nothing is swept: each point of the curves goes to the point of the
//! faces and bodies nearest to it ([`Kernel::nearest_curves`]), one curve
//! in one run.

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::geom_ref::{GeomRef, Resolver, Want};
use super::mapping::map_params;
use super::path::{SketchCurves, chain_within};
use super::sheet_curves::{FeatureCurveRef, first_point, frame_across};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureDef, FeatureInfo,
    FeatureOutput, References, is_false,
};
use crate::datum::{OriginDatum, PathParameter, PathPoint, Vec3};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Curve3, Kernel, SectionPart};
use crate::parameters::ParamId;
use crate::sweeps::PathCurve;
use crate::topo::FaceName;
use mitcad_model_base::curves::{
    bspline_point, conic_point, curve_ends, helix_point, is_closed, join_tolerance, reversed_path,
};
use mitcad_vec3::{add, cross, distance, dot, norm, scale, sub, unit};

/// A body as the kernel's section takes it: its shape and the faces picked
/// on it (none: the whole body).
type PickedBody<K> = (<K as Kernel>::Shape, Vec<FaceName>);

/// Normals whose cross product is shorter than this are parallel.
const PARALLEL: f64 = 1e-9;

/// About how many samples each curve of a [`CurveChain`] keeps its length
/// at (each span's length integrated exactly, mitcad#1417).
const SAMPLES: usize = 2048;

/// Runs whose distances from the curve's start differ by no more than this
/// (mm) are as far from it ([`ranked`], mitcad#6788).
const AS_FAR: f64 = 1e-3;

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntersectionCurveDef<P = ParamId> {
    /// A chain of curves of one sketch, swept along its normal; or faces
    /// and bodies (mitcad#1777).
    pub first: CurveSide,
    /// A chain of curves of another sketch, on a plane at an angle to the
    /// first's, swept along its normal; or faces and bodies.
    pub second: CurveSide,
    /// A Projected Curve's direction (mitcad#4962): an axis, a straight
    /// edge or a sketch line, or a plane or a planar face (its normal);
    /// absent: the sketch's normal (a curve feature's curve has none and
    /// needs a direction). Only with one input curves and the other faces
    /// or bodies, and not with `normal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<GeomRef>,
    /// A Projected Curve's curves swept both ways along the direction
    /// (mitcad#4962); false: only along it (against it with `flip`).
    /// Absent: both ways, as the sketches of an Intersection Curve sweep.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub both_sides: bool,
    /// A Projected Curve's direction reversed (mitcad#4962).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    /// A Projected Curve normal to the faces (mitcad#6977): each point of
    /// the curves goes to the faces' point nearest to it, not along one
    /// direction.
    #[serde(default, skip_serializing_if = "is_false")]
    pub normal: bool,
    /// A point (mm, the component's coordinates) that chooses one run of a
    /// curve that comes in several (mitcad#6788): the one nearest to it;
    /// absent: every run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<Vec3>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// Directions closer than this (the sine of the angle) to the sketch's
/// plane sweep a planar sketch's curves along themselves: refused.
const IN_PLANE: f64 = 1e-6;

/// A curve feature's curve beside anything but faces and bodies
/// (mitcad#6977).
const FEATURE_ONLY_PROJECTED: &str = "a curve feature's curve is only projected onto faces or \
                                      bodies: pick the faces or bodies as the other input";

/// A curve feature's curve projected without a direction (mitcad#6977).
const FEATURE_NEEDS_DIRECTION: &str = "a curve feature's curve has no sketch whose normal it \
                                       could be projected along: pick a direction, or project \
                                       it normal to the faces";

/// One input of an Intersection Curve.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CurveSide {
    /// A chain of one sketch's curves (`{"sketch", "curves", "chain"}`),
    /// swept along the sketch's normal.
    Sketch(SketchCurves),
    /// The whole curve of a curve feature (`{"feature": "F7"}`), only to be
    /// projected onto faces and bodies (mitcad#6977).
    Feature(FeatureCurveRef),
    /// Faces of bodies, surface bodies and solid bodies, as they are
    /// (mitcad#1777): `{"geometry": [{"body": "F2.b0", "face": "F2:side0"},
    /// {"body": "F3.b0"}]}`.
    Geometry { geometry: Vec<GeomRef> },
}

impl<'de> Deserialize<'de> for CurveSide {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let value = Value::deserialize(deserializer)?;
        match value {
            Value::Object(mut map) if map.contains_key("geometry") => {
                let geometry = map.remove("geometry").unwrap_or(Value::Null);
                if let Some(other) = map.keys().next() {
                    return Err(D::Error::custom(format!(
                        "faces and bodies of an intersection curve take only \"geometry\", \
                         not \"{other}\""
                    )));
                }
                let Value::Array(items) = geometry else {
                    return Err(D::Error::custom(
                        "\"geometry\" lists faces and bodies: [{\"body\": …, \"face\": …}, …]",
                    ));
                };
                let geometry = items
                    .into_iter()
                    .map(GeomRef::from_value)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(D::Error::custom)?;
                Ok(Self::Geometry { geometry })
            }
            Value::Object(map) if map.contains_key("feature") => {
                serde_json::from_value(Value::Object(map))
                    .map(Self::Feature)
                    .map_err(D::Error::custom)
            }
            other => serde_json::from_value(other)
                .map(Self::Sketch)
                .map_err(D::Error::custom),
        }
    }
}

impl CurveSide {
    /// The sketch of a chain of sketch curves.
    pub fn sketch(&self) -> Option<FeatureUid> {
        match self {
            Self::Sketch(curves) => Some(curves.sketch),
            Self::Feature(_) | Self::Geometry { .. } => None,
        }
    }

    fn add_references(&self, references: &mut References) {
        match self {
            Self::Sketch(curves) => curves.add_references(references),
            Self::Feature(curve) => {
                references.features.insert(curve.feature);
            }
            Self::Geometry { geometry } => {
                for item in geometry {
                    item.add_to(references);
                }
            }
        }
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        match self {
            // Curves of a planar or a 3D sketch (mitcad#1550).
            Self::Sketch(curves) => curves.check_any(ctx),
            Self::Feature(curve) => curve.check(ctx),
            Self::Geometry { geometry } => {
                if geometry.is_empty() {
                    return Err("no faces or bodies are picked".to_owned());
                }
                // An origin or construction plane, alone (mitcad#3532).
                if let Some(plane) = geometry.iter().find(|item| is_plane(item)) {
                    if geometry.len() > 1 {
                        return Err("a plane cuts the other input alone: pick the plane by \
                                    itself, without faces or bodies beside it"
                            .to_owned());
                    }
                    return plane.check(ctx, Want::Plane);
                }
                for (i, item) in geometry.iter().enumerate() {
                    if geometry[..i].contains(item) {
                        return Err("a face or a body is picked more than once".to_owned());
                    }
                    match item {
                        GeomRef::Face { .. } => item.check(ctx, Want::Face)?,
                        GeomRef::Body(body) => ctx.body(*body)?,
                        _ => {
                            return Err(item.error(|what| {
                                format!("{what} is neither a face, a body nor a plane")
                            }));
                        }
                    }
                }
                Ok(())
            }
        }
    }

    /// The origin or construction plane this input is (mitcad#3532), if
    /// it is one.
    fn plane(&self) -> Option<&GeomRef> {
        match self {
            Self::Geometry { geometry } if geometry.len() == 1 && is_plane(&geometry[0]) => {
                geometry.first()
            }
            _ => None,
        }
    }

    /// The bodies and faces as the kernel's section takes them: per body
    /// its shape and the faces picked on it (none: the whole body).
    fn parts<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<Vec<PickedBody<K>>, String> {
        let Self::Geometry { geometry } = self else {
            return Ok(Vec::new());
        };
        let mut picked: Vec<(BodyUid, Vec<FaceName>, bool)> = Vec::new();
        for item in geometry {
            let (body, face) = match item {
                GeomRef::Face { body, face } => (*body, Some(face.clone())),
                GeomRef::Body(body) => (*body, None),
                _ => return Err("only faces and bodies meet in an intersection curve".to_owned()),
            };
            let at = match picked.iter().position(|(b, _, _)| *b == body) {
                Some(at) => at,
                None => {
                    picked.push((body, Vec::new(), false));
                    picked.len() - 1
                }
            };
            match face {
                Some(face) => picked[at].1.push(face),
                None => picked[at].2 = true,
            }
        }
        let mut parts = Vec::with_capacity(picked.len());
        for (body, faces, whole) in picked {
            let shape = Resolver::shape(&mut *ctx, body)?;
            // A whole body picked takes all of it, its faces picked too.
            let faces = if whole {
                Vec::new()
            } else {
                ctx.faces_on(body, &shape, &faces)?
            };
            parts.push((shape, faces));
        }
        Ok(parts)
    }
}

/// Whether a reference may be an origin or construction plane, or a fixed
/// plane (mitcad#3532): what an input of faces and bodies may hold alone,
/// cutting the other input. A construction feature that is no plane is
/// refused by its check.
fn is_plane(item: &GeomRef) -> bool {
    matches!(
        item,
        GeomRef::Origin(OriginDatum::Xy | OriginDatum::Xz | OriginDatum::Yz)
            | GeomRef::Datum(_)
            | GeomRef::FixedPlane { .. }
    )
}

impl<P> IntersectionCurveDef<P> {
    pub const TYPE: &'static str = "intersection_curve";
    pub const BASE_NAME: &'static str = "IntersectionCurve";
    /// The base of a Projected Curve's default name (mitcad#4962):
    /// `ProjectedCurve1`.
    pub const PROJECTED_BASE_NAME: &'static str = "ProjectedCurve";

    pub fn new(first: SketchCurves, second: SketchCurves) -> Self {
        Self {
            first: CurveSide::Sketch(first),
            second: CurveSide::Sketch(second),
            direction: None,
            both_sides: true,
            flip: false,
            normal: false,
            keep: None,
            values: PhantomData,
        }
    }

    /// Whether it is a Projected Curve (mitcad#4962): one input sketch
    /// curves or a curve feature's curve (mitcad#6977), the other faces or
    /// bodies.
    pub fn projects(&self) -> bool {
        self.projection().is_some()
    }

    /// A Projected Curve's curves and what they are projected onto.
    fn projection(&self) -> Option<(&CurveSide, &CurveSide)> {
        use CurveSide::{Feature, Geometry, Sketch};
        match (&self.first, &self.second) {
            (curves @ (Sketch(_) | Feature(_)), onto @ Geometry { .. })
            | (onto @ Geometry { .. }, curves @ (Sketch(_) | Feature(_))) => Some((curves, onto)),
            _ => None,
        }
    }

    /// The base of its default name: `ProjectedCurve` for a Projected
    /// Curve (mitcad#4962), else [`Self::BASE_NAME`].
    pub fn name_base(&self) -> &'static str {
        if self.projects() {
            Self::PROJECTED_BASE_NAME
        } else {
            Self::BASE_NAME
        }
    }

    /// The sketches of its inputs that are chains of sketch curves.
    pub fn sketches(&self) -> Vec<FeatureUid> {
        [&self.first, &self.second]
            .into_iter()
            .filter_map(CurveSide::sketch)
            .collect()
    }

    map_params! {
        IntersectionCurveDef {
            first: clone,
            second: clone,
            direction: clone,
            both_sides: clone,
            flip: clone,
            normal: clone,
            keep: copy,
            values: phantom,
        }
    }
}

impl FeatureInfo for IntersectionCurveDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.first.add_references(&mut references);
        self.second.add_references(&mut references);
        if let Some(direction) = &self.direction {
            direction.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.first
            .check(ctx)
            .map_err(|e| format!("the first input: {e}"))?;
        self.second
            .check(ctx)
            .map_err(|e| format!("the second input: {e}"))?;
        if self.keep.iter().flatten().any(|v| !v.is_finite()) {
            return Err("the keep point is not finite".to_owned());
        }
        // A direction, one side and a flip are a Projected Curve's
        // (mitcad#4962).
        if !self.projects() && (self.direction.is_some() || !self.both_sides || self.flip) {
            return Err(
                "a direction, one side only or a flip is taken only when sketch \
                        curves are projected onto faces or bodies"
                    .to_owned(),
            );
        }
        // Normal to the faces (mitcad#6977): of a projection too, and
        // without what a direction takes.
        if self.normal && !self.projects() {
            return Err(
                "normal to the faces is taken only when curves are projected onto \
                        faces or bodies"
                    .to_owned(),
            );
        }
        if self.normal && (self.direction.is_some() || !self.both_sides || self.flip) {
            return Err(
                "curves projected normal to the faces take no direction, one side \
                        only or flip"
                    .to_owned(),
            );
        }
        if let Some(direction) = &self.direction {
            direction
                .check(ctx, Want::Axis)
                .or_else(|_| direction.check(ctx, Want::Plane))
                .map_err(|e| format!("the projection direction: {e}"))?;
        }
        match (&self.first, &self.second) {
            (CurveSide::Sketch(first), CurveSide::Sketch(second))
                if first.sketch == second.sketch =>
            {
                let entry = ctx.feature(first.sketch)?;
                Err(format!(
                    "both chains are curves of {}: take the second from another sketch, \
                     on a plane at an angle to the first",
                    entry.name
                ))
            }
            // A Projected Curve (mitcad#4962): the curves projected onto
            // faces and bodies; a plane has no faces to section.
            (
                curves @ (CurveSide::Sketch(_) | CurveSide::Feature(_)),
                onto @ CurveSide::Geometry { .. },
            )
            | (
                onto @ CurveSide::Geometry { .. },
                curves @ (CurveSide::Sketch(_) | CurveSide::Feature(_)),
            ) => {
                if onto.plane().is_some() {
                    return Err(
                        "sketch curves are projected onto faces or bodies, not onto a \
                                plane: pick the faces or bodies to project onto"
                            .to_owned(),
                    );
                }
                if matches!(curves, CurveSide::Feature(_))
                    && self.direction.is_none()
                    && !self.normal
                {
                    return Err(FEATURE_NEEDS_DIRECTION.to_owned());
                }
                Ok(())
            }
            (CurveSide::Feature(_), _) | (_, CurveSide::Feature(_)) => {
                Err(FEATURE_ONLY_PROJECTED.to_owned())
            }
            // A plane cuts faces and bodies (mitcad#3532); two planes meet
            // in a straight line, which a construction axis gives.
            _ if self.first.plane().is_some() && self.second.plane().is_some() => Err(
                "both inputs are planes, which meet in a straight line: cut faces or bodies \
                 with the plane, or make a construction axis where two planes meet"
                    .to_owned(),
            ),
            _ => Ok(()),
        }
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: its curve is made again.
        false
    }
}

impl IntersectionCurveDef {
    /// Where faces and bodies meet (mitcad#1777): the kernel's section of
    /// the two sides, joined into a curve from its end nearer to the
    /// origin.
    fn of_geometry<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        // A plane's section of the other side (mitcad#3532).
        match (self.first.plane(), self.second.plane()) {
            (Some(plane), None) => return self.section(ctx, plane, &self.second),
            (None, Some(plane)) => return self.section(ctx, plane, &self.first),
            _ => {}
        }
        let first = self.first.parts(ctx)?;
        let second = self.second.parts(ctx)?;
        let first_parts: Vec<SectionPart<'_, K::Shape>> = first
            .iter()
            .map(|(shape, faces)| SectionPart { shape, faces })
            .collect();
        let second_parts: Vec<SectionPart<'_, K::Shape>> = second
            .iter()
            .map(|(shape, faces)| SectionPart { shape, faces })
            .collect();
        let crossing = ctx
            .kernel
            .shape_section(&first_parts, &second_parts)
            .map_err(|e| format!("intersection curve: {e}"))?;
        let pieces: Vec<PathCurve> = crossing
            .into_iter()
            .filter(|curve| !matches!(curve, Curve3::Point(_)))
            .map(|curve| PathCurve {
                name: String::new(),
                curve,
            })
            .collect();
        if pieces.is_empty() {
            return Err("the faces or bodies do not meet: they have no curve in common".to_owned());
        }
        Ok(named_curve(
            ctx.uid,
            joined_curve(pieces, [0.0; 3], self.keep)?,
        ))
    }

    /// Where an origin or construction plane cuts the faces and bodies of
    /// the other input (mitcad#3532): the kernel's section of each body by
    /// the plane ([`Kernel::section_curves`], as a sketch's Intersect takes
    /// it), of the picked faces only where faces are picked, joined into
    /// a curve from its end nearer to the origin. The curve follows the
    /// plane and the bodies.
    fn section<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        plane: &GeomRef,
        cut: &CurveSide,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        let plane = ctx.plane(plane)?;
        let parts = cut.parts(ctx)?;
        let mut pieces: Vec<PathCurve> = Vec::new();
        for (shape, faces) in &parts {
            let sections = if faces.is_empty() {
                ctx.kernel.section_curves(shape, None, &plane)
            } else {
                let mut all = Vec::new();
                for face in faces {
                    match ctx.kernel.section_curves(shape, Some(face), &plane) {
                        Ok(found) => all.extend(found),
                        Err(e) => return Err(format!("intersection curve: {e}")),
                    }
                }
                Ok(all)
            }
            .map_err(|e| format!("intersection curve: {e}"))?;
            pieces.extend(
                sections
                    .into_iter()
                    .filter(|section| !matches!(section.curve, Curve3::Point(_)))
                    .map(|section| PathCurve {
                        name: String::new(),
                        curve: section.curve,
                    }),
            );
        }
        if pieces.is_empty() {
            return Err(
                "the plane does not cut the faces or bodies: they have no curve in common"
                    .to_owned(),
            );
        }
        Ok(named_curve(
            ctx.uid,
            joined_curve(pieces, [0.0; 3], self.keep)?,
        ))
    }

    /// A Projected Curve (mitcad#4962): the chain of `curves` swept along
    /// the direction (one way or both ways) far enough to pass through
    /// the faces and bodies of `onto`, the swept surface sectioned with
    /// them ([`Kernel::shape_section`]), the pieces joined into a curve
    /// from its end nearer to where the chain starts. With `normal`
    /// (mitcad#6977) the chain taken to its nearest points instead
    /// ([`Self::nearest`]).
    fn projected<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        curves: &CurveSide,
        onto: &CurveSide,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        // The sketch's frame, none for a curve feature's curve.
        let (frame, pieces) = match curves {
            CurveSide::Sketch(curves) => {
                let (frame, pieces) = curves.curves(ctx)?;
                (Some(frame), pieces)
            }
            CurveSide::Feature(curve) => {
                let pieces = curve.pieces(ctx)?;
                check_continuous(&pieces, &ctx.feature_name(curve.feature))?;
                (None, pieces)
            }
            CurveSide::Geometry { .. } => return Err(FEATURE_ONLY_PROJECTED.to_owned()),
        };
        let near = join_tolerance(&pieces);
        let chain = chain_within(pieces, near).map_err(|e| format!("the curves: {e}"))?;
        if self.normal {
            return self.nearest(ctx, &chain, onto);
        }
        let normal = match &frame {
            Some(frame) => Some(unit(frame.normal()).ok_or("the sketch has no normal")?),
            None => None,
        };
        let along = match (&self.direction, normal) {
            (Some(reference), _) => projection_direction(ctx, reference)?,
            (None, Some(normal)) => normal,
            (None, None) => return Err(FEATURE_NEEDS_DIRECTION.to_owned()),
        };
        // A planar sketch's curves swept along its own plane make no
        // surface; a 3D sketch's and a curve feature's lie in space and take
        // any direction.
        let spatial = curves.sketch().is_none_or(|sketch| {
            matches!(
                ctx.env.feature(sketch).map(|f| &f.def),
                Some(FeatureDef::SpatialSketch(_))
            )
        });
        if !spatial && normal.is_some_and(|normal| dot(along, normal).abs() <= IN_PLANE) {
            return Err(
                "the projection direction lies in the sketch's plane: the curves would \
                        sweep along themselves; pick a direction across the sketch's plane"
                    .to_owned(),
            );
        }
        let frame = match frame {
            Some(frame) => frame,
            None => frame_across(first_point(&chain), along)?,
        };
        let along = if self.flip { scale(along, -1.0) } else { along };
        let parts = onto.parts(ctx)?;
        let around: Vec<&K::Shape> = parts.iter().map(|(shape, _)| shape).collect();
        let length = super::face_refs::sweep_length(ctx.kernel, &around, &chain, along);
        // Both ways, or only along the direction from where the curves lie.
        let mut spec = super::face_refs::sheet_spec(ctx.uid, &frame, along, length);
        if !self.both_sides {
            spec.side2 = None;
        }
        let start = chain
            .first()
            .and_then(|p| start_of(&p.curve))
            .unwrap_or_default();
        let sheet = ctx
            .kernel
            .extrude_sheet(&spec, std::slice::from_ref(&chain))
            .map_err(|e| format!("projected curve: the curves could not be swept: {e}"))?;
        let tool = [SectionPart {
            shape: &sheet,
            faces: &[],
        }];
        let targets: Vec<SectionPart<'_, K::Shape>> = parts
            .iter()
            .map(|(shape, faces)| SectionPart { shape, faces })
            .collect();
        let crossing = ctx
            .kernel
            .shape_section(&tool, &targets)
            .map_err(|e| format!("projected curve: {e}"))?;
        let pieces: Vec<PathCurve> = crossing
            .into_iter()
            .filter(|curve| !matches!(curve, Curve3::Point(_)))
            .map(|curve| PathCurve {
                name: String::new(),
                curve,
            })
            .collect();
        if pieces.is_empty() {
            return Err(if self.both_sides {
                "projected along the direction, the curves do not meet the faces or bodies: \
                 pick another direction, or faces the curves lie over"
                    .to_owned()
            } else {
                "projected one way along the direction, the curves do not meet the faces or \
                 bodies: project the other way, or both ways"
                    .to_owned()
            });
        }
        let joined = join(pieces, start, self.keep).map_err(|unjoined| match unjoined {
            Unjoined::Forks(_) => "projected onto the faces or bodies, the curves give a curve \
                                   that branches: it must be one curve without forks; pick \
                                   fewer curves or faces"
                .to_owned(),
            other => other.text(),
        })?;
        Ok(named_curve(ctx.uid, joined))
    }

    /// A Projected Curve normal to the faces (mitcad#6977): each point of
    /// `chain` taken to the point of the faces and bodies of `onto` nearest
    /// to it ([`Kernel::nearest_curves`]), one curve that runs as the chain
    /// does.
    fn nearest<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        chain: &[PathCurve],
        onto: &CurveSide,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        let parts = onto.parts(ctx)?;
        let targets: Vec<SectionPart<'_, K::Shape>> = parts
            .iter()
            .map(|(shape, faces)| SectionPart { shape, faces })
            .collect();
        let pieces: Vec<PathCurve> = ctx
            .kernel
            .nearest_curves(chain, &targets)
            .map_err(|e| format!("projected curve: {e}"))?
            .into_iter()
            .map(|curve| PathCurve {
                name: String::new(),
                curve,
            })
            .collect();
        let start = first_point(chain);
        let joined = join(pieces, start, self.keep).map_err(|unjoined| match unjoined {
            Unjoined::Nothing => "normal to the faces, the curves come to no curve: pick curves \
                                  that run along the faces"
                .to_owned(),
            Unjoined::Forks(_) => "normal to the faces, the curves give a curve that branches: \
                                   it must be one curve without forks; pick fewer curves or \
                                   faces"
                .to_owned(),
            Unjoined::Other(text) => text,
        })?;
        Ok(named_curve(ctx.uid, joined))
    }
}

/// The unit direction of a Projected Curve (mitcad#4962) as Emboss takes
/// its projection's: an axis's (an edge, a sketch line, a face of
/// revolution), else a plane's normal (a planar face, an origin or
/// construction plane).
fn projection_direction<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    reference: &GeomRef,
) -> Result<Vec3, String> {
    let along = match ctx.axis(reference) {
        Ok(axis) => axis.direction,
        Err(not_axis) => match ctx.plane(reference) {
            Ok(plane) => plane.normal(),
            Err(_) => return Err(format!("the projection direction: {not_axis}")),
        },
    };
    unit(along).ok_or_else(|| "the projection direction has no length".to_owned())
}

/// The feature's output: the curve's pieces named `F5:curve1`, ... in
/// order along it.
fn named_curve<S>(uid: FeatureUid, curve: Vec<PathCurve>) -> FeatureOutput<S> {
    let curve = curve
        .into_iter()
        .enumerate()
        .map(|(i, piece)| PathCurve {
            name: format!("{uid}:curve{}", i + 1),
            curve: piece.curve,
        })
        .collect();
    FeatureOutput {
        extras: Extras::of_curve(curve),
        ..FeatureOutput::default()
    }
}

impl<K: Kernel> Evaluate<K> for IntersectionCurveDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // A Projected Curve (mitcad#4962).
        if let Some((curves, onto)) = self.projection() {
            return self.projected(ctx, curves, onto);
        }
        let (first_curves, second_curves) = match (&self.first, &self.second) {
            (CurveSide::Sketch(first), CurveSide::Sketch(second)) => (first, second),
            (CurveSide::Feature(_), _) | (_, CurveSide::Feature(_)) => {
                return Err(FEATURE_ONLY_PROJECTED.to_owned());
            }
            _ => return self.of_geometry(ctx),
        };
        let (first_frame, first) = first_curves.curves(ctx)?;
        let (second_frame, second) = second_curves.curves(ctx)?;
        // Joined by the size of the curves, wherever they lie (mitcad#3555),
        // as a path feature's are (mitcad#3563, mitcad#3581).
        let (near_first, near_second) = (join_tolerance(&first), join_tolerance(&second));
        let first =
            chain_within(first, near_first).map_err(|e| format!("the first curves: {e}"))?;
        let second =
            chain_within(second, near_second).map_err(|e| format!("the second curves: {e}"))?;
        let (n1, n2) = (first_frame.normal(), second_frame.normal());
        if norm(cross(n1, n2)) <= PARALLEL {
            return Err(format!(
                "{} and {} lie in parallel planes: curves swept along the same normal \
                 cross in no curve; take sketches on planes at an angle",
                ctx.feature_name(first_curves.sketch),
                ctx.feature_name(second_curves.sketch)
            ));
        }
        let crossing = ctx
            .kernel
            .intersection_curves(&first, n1, &second, n2)
            .map_err(|e| format!("intersection curve: {e}"))?;
        let pieces = crossing
            .into_iter()
            .map(|curve| PathCurve {
                name: String::new(),
                curve,
            })
            .collect();
        let start = first
            .first()
            .and_then(|p| start_of(&p.curve))
            .unwrap_or_default();
        Ok(named_curve(
            ctx.uid,
            joined_curve(pieces, start, self.keep)?,
        ))
    }
}

/// The crossing's pieces as a curve: in order along it, each running along
/// it, from the end nearer to `start` (a closed curve as it comes). Points
/// (where the surfaces only touch) are left out. Pieces in several runs
/// apart (mitcad#6788) come run after run ([`ranked`]), each run from its own
/// end nearer to `start`; with `keep` only the run nearest that point. The
/// error says why they are no curve: there are none, or they branch
/// (where). Ends join within [`join_tolerance`], as a path feature's pieces
/// do (mitcad#3581): by the size of the pieces wherever they lie
/// (mitcad#3555), and within 10 m of the origin never less than 1e-6 of the
/// largest coordinate (the share a path feature keeps for imported edges,
/// mitcad#3563).
pub(crate) fn joined_curve(
    pieces: Vec<PathCurve>,
    start: Vec3,
    keep: Option<Vec3>,
) -> Result<Vec<PathCurve>, String> {
    join(pieces, start, keep).map_err(|unjoined| unjoined.text())
}

/// Why the pieces of a crossing are no curve ([`join`]), so that a
/// Projected Curve (mitcad#4962) can say it in its own words.
enum Unjoined {
    /// There are none.
    Nothing,
    /// They branch at these points.
    Forks(Vec<Vec3>),
    /// Any other reason, in words.
    Other(String),
}

impl Unjoined {
    /// What [`joined_curve`] says.
    fn text(self) -> String {
        match self {
            Self::Nothing => "the curves do not cross: swept along their sketches' normals, \
                              their surfaces have no curve in common"
                .to_owned(),
            Self::Forks(forks) => format!(
                "the curve branches at {}: it must be one curve without forks",
                points_text(&forks)
            ),
            Self::Other(text) => text,
        }
    }
}

/// How pieces are connected through their ends ([`connected`]).
struct Connected {
    /// The pieces' indices, a list for each run (a closed piece is one of
    /// its own), in the order of the runs' first pieces.
    runs: Vec<Vec<usize>>,
    /// The points where more than two ends meet.
    forks: Vec<Vec3>,
}

/// The runs the pieces make, their ends joined within `tolerance`, and
/// where they branch.
fn connected(pieces: &[PathCurve], tolerance: f64) -> Connected {
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    let mut nodes: Vec<Vec3> = Vec::new();
    let mut node_of = |p: Vec3| -> usize {
        if let Some(i) = nodes.iter().position(|q| distance(*q, p) <= tolerance) {
            return i;
        }
        nodes.push(p);
        nodes.len() - 1
    };
    // Each piece's end nodes; None for a closed piece.
    let links: Vec<Option<(usize, usize)>> = pieces
        .iter()
        .map(|p| curve_ends(&p.curve).map(|(a, b)| (node_of(a), node_of(b))))
        .collect();
    let mut degree = vec![0usize; nodes.len()];
    let mut group: Vec<usize> = (0..nodes.len()).collect();
    for (a, b) in links.iter().flatten() {
        degree[*a] += 1;
        degree[*b] += 1;
        let (ra, rb) = (root(&mut group, *a), root(&mut group, *b));
        group[ra] = rb;
    }
    let mut runs: Vec<Vec<usize>> = Vec::new();
    // The run of each node group met so far.
    let mut run_of: Vec<Option<usize>> = vec![None; nodes.len()];
    for (i, link) in links.iter().enumerate() {
        let Some((a, _)) = link else {
            runs.push(vec![i]);
            continue;
        };
        let r = root(&mut group, *a);
        match run_of[r] {
            Some(run) => runs[run].push(i),
            None => {
                run_of[r] = Some(runs.len());
                runs.push(vec![i]);
            }
        }
    }
    let forks = nodes
        .iter()
        .zip(&degree)
        .filter(|(_, d)| **d > 2)
        .map(|(p, _)| *p)
        .collect();
    Connected { runs, forks }
}

/// [`joined_curve`], saying why the pieces are no curve.
fn join(
    pieces: Vec<PathCurve>,
    start: Vec3,
    keep: Option<Vec3>,
) -> Result<Vec<PathCurve>, Unjoined> {
    let pieces: Vec<PathCurve> = pieces
        .into_iter()
        .filter(|p| !matches!(p.curve, Curve3::Point(_)))
        .collect();
    if pieces.is_empty() {
        return Err(Unjoined::Nothing);
    }
    if pieces.len() == 1 {
        return Ok(oriented(pieces, start));
    }
    let tolerance = join_tolerance(&pieces);
    let Connected { runs, forks } = connected(&pieces, tolerance);
    if !forks.is_empty() {
        return Err(Unjoined::Forks(forks));
    }
    if runs.len() == 1 {
        let chained = chain_within(pieces, tolerance).map_err(Unjoined::Other)?;
        return Ok(oriented(chained, start));
    }
    let mut chained: Vec<Vec<PathCurve>> = Vec::with_capacity(runs.len());
    for run in runs {
        let run: Vec<PathCurve> = run.into_iter().map(|i| pieces[i].clone()).collect();
        let run = if run.len() == 1 {
            run
        } else {
            chain_within(run, tolerance).map_err(Unjoined::Other)?
        };
        // A closed run as it comes.
        chained.push(if is_closed(&run) {
            run
        } else {
            oriented(run, start)
        });
    }
    let ranked = ranked(chained, start);
    Ok(match keep {
        Some(point) => nearest_run(ranked, point),
        None => ranked.into_iter().flatten().collect(),
    })
}

/// The runs of a crossing in order (mitcad#6788): by how far the point each
/// starts at (its end nearer to `start`, or where a closed one starts) lies
/// from `start`; of runs as far from it ([`AS_FAR`]) the one farther along X
/// first, then along Y, then along Z, so that the order does not hang on
/// the last digits (the two loops round a tube through the origin are as
/// far).
fn ranked(runs: Vec<Vec<PathCurve>>, start: Vec3) -> Vec<Vec<PathCurve>> {
    type Keyed = ([f64; 4], Vec<PathCurve>);
    fn sort(runs: &mut [Keyed], key: usize) {
        if key == 4 || runs.len() < 2 {
            return;
        }
        runs.sort_by(|a, b| a.0[key].total_cmp(&b.0[key]));
        let mut from = 0;
        for i in 1..=runs.len() {
            if i == runs.len() || runs[i].0[key] - runs[i - 1].0[key] > AS_FAR {
                sort(&mut runs[from..i], key + 1);
                from = i;
            }
        }
    }
    let mut keyed: Vec<Keyed> = runs
        .into_iter()
        .map(|run| {
            let at = run
                .first()
                .and_then(|p| start_of(&p.curve))
                .unwrap_or_default();
            ([distance(at, start), -at[0], -at[1], -at[2]], run)
        })
        .collect();
    sort(&mut keyed, 0);
    keyed.into_iter().map(|(_, run)| run).collect()
}

/// The run nearest to `point`, the first of several as near.
fn nearest_run(runs: Vec<Vec<PathCurve>>, point: Vec3) -> Vec<PathCurve> {
    let mut best: Option<(f64, Vec<PathCurve>)> = None;
    for run in runs {
        let far = CurveChain::new(&run).map_or(f64::INFINITY, |chain| {
            distance(chain.at(chain.nearest(point)).0, point)
        });
        if best.as_ref().is_none_or(|(least, _)| far < *least) {
            best = Some((far, run));
        }
    }
    best.map(|(_, run)| run).unwrap_or_default()
}

/// How many runs apart a curve feature's curve is in (mitcad#6788): an
/// Intersection or Projected Curve's, an Isoparametric Curve's several
/// curves, a Move's of several curves. A run is the pieces connected through
/// any of their ends within [`join_tolerance`], in whatever order they come.
pub(crate) fn run_count(curve: &[PathCurve]) -> usize {
    connected(curve, join_tolerance(curve)).runs.len()
}

/// Refuses, in words, a curve feature's curve in several runs
/// ([`run_count`]) where one continuous curve is needed: a path, a rail, a
/// loft's section, a rib's curves (mitcad#6788). `name` is the curve
/// feature's, for the agents' text.
pub(crate) fn check_continuous(curve: &[PathCurve], name: &str) -> Result<(), String> {
    let runs = run_count(curve);
    if runs < 2 {
        return Ok(());
    }
    Err(crate::notice::said(
        format!(
            "the curve is in {runs} separate runs, and one continuous curve is needed here: \
             pick a curve in one run, or keep one run of an Intersection Curve or a Projected \
             Curve with its Keep Point"
        ),
        format!(
            "the curve of {name} is in {runs} separate runs, not one continuous curve: a \
             \"keep\" point on an intersection_curve keeps one of its runs"
        ),
    ))
}

/// The pieces of the run that a curve feature's first piece (`last`: its
/// last) is in, in the curve's order: the whole curve when it is in one
/// run. A Blend Curve reads the curve's start and end of them.
pub(crate) fn end_run(curve: &[PathCurve], last: bool) -> Vec<&PathCurve> {
    let at = if last {
        curve.len().saturating_sub(1)
    } else {
        0
    };
    connected(curve, join_tolerance(curve))
        .runs
        .into_iter()
        .find(|run| run.contains(&at))
        .unwrap_or_default()
        .into_iter()
        .map(|i| &curve[i])
        .collect()
}

/// The curve run from its end nearer to `start`.
fn oriented(curve: Vec<PathCurve>, start: Vec3) -> Vec<PathCurve> {
    let first = curve.first().and_then(|p| curve_ends(&p.curve));
    let last = curve.last().and_then(|p| curve_ends(&p.curve));
    match (first, last) {
        (Some((a, _)), Some((_, b))) if distance(b, start) < distance(a, start) - 1e-9 => {
            reversed_path(curve)
        }
        _ => curve,
    }
}

/// `(x, y, z)` to the micrometre.
fn point_text(p: Vec3) -> String {
    format!("({:.3}, {:.3}, {:.3})", p[0] + 0.0, p[1] + 0.0, p[2] + 0.0)
}

fn points_text(points: &[Vec3]) -> String {
    points
        .iter()
        .map(|p| point_text(*p))
        .collect::<Vec<_>>()
        .join(" and ")
}

/// A curve's parameter range; None for a point.
fn range(curve: &Curve3) -> Option<(f64, f64)> {
    match curve {
        Curve3::Point(_) => None,
        Curve3::Line { .. } => Some((0.0, 1.0)),
        Curve3::Conic { start, end, .. } | Curve3::Helix { start, end, .. } => Some((*start, *end)),
        Curve3::BSpline {
            degree,
            poles,
            knots,
            ..
        } => {
            let p = *degree as usize;
            (p > 0 && poles.len() > p && knots.len() == poles.len() + p + 1)
                .then(|| (knots[p], knots[poles.len()]))
        }
    }
}

/// A curve's point at parameter `t` of its [`range`].
fn point(curve: &Curve3, t: f64) -> Vec3 {
    match curve {
        Curve3::Point(p) => *p,
        Curve3::Line { start, end } => add(*start, scale(sub(*end, *start), t)),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            ..
        } => conic_point(*center, *normal, *x_axis, (*major, *minor), t),
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            ..
        } => helix_point(*center, *axis, *x_axis, (*radius, *pitch), t),
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => bspline_point(*degree as usize, poles, weights, knots, t),
    }
}

/// How finely a drawn curve is cut (mitcad#3181), as the view cuts the
/// lines of bodies (app/view/ViewEdges.hpp, mitcad#1633): a step turns at
/// most [`DRAWN_ANGLE`] and its chord is off the curve by at most
/// [`DRAWN_DEVIATION`] mm. Before, every piece other than a line was cut in
/// 64 steps, whatever its shape: a Helix Curve of four turns (one piece)
/// in 16 a turn, visibly a polygon.
const DRAWN_ANGLE: f64 = 4.0 * std::f64::consts::PI / 180.0;
const DRAWN_DEVIATION: f64 = 0.001;
/// At most this many points a curve: a curve that would take more (a
/// helix of many turns, a long curve of metres) is cut with a deviation
/// four times as large, as often as [`DRAWN_COARSER`] allows, then its
/// steps are thinned evenly to the bound, so that the cost of drawing it
/// stays bounded however many turns it has (a helix of 20 turns of radius
/// 10 still keeps its 0.001 mm, one of 90 turns its 4 degrees).
const DRAWN_POINTS: usize = 8192;
const DRAWN_COARSER: usize = 6;
/// Points a B-spline's knot span is first looked at to find how much it
/// turns; four times as many while two of them still turn by more than
/// [`PROBE_ANGLE`] (a span of many turns), up to [`PROBES_MAX`].
const PROBES: usize = 8;
const PROBES_MAX: usize = 2048;
const PROBE_ANGLE: f64 = 0.5;

/// A stretch of a piece's parameter that is cut in even steps for drawing:
/// how far its tangent turns over it (radians), and how much it bends: a
/// chord over 1/n of it is off the curve by about `bend / (8 n²)` (for an
/// arc of length L that turns by θ, L θ; for a stretch Δt of an analytic
/// curve, its largest curvature times speed² times Δt²).
struct Stretch {
    t0: f64,
    t1: f64,
    turn: f64,
    bend: f64,
}

/// The angle between two directions; zero when either has no length.
fn angle_between(a: Vec3, b: Vec3) -> f64 {
    if norm(a) <= 1e-15 || norm(b) <= 1e-15 {
        return 0.0;
    }
    norm(cross(a, b)).atan2(dot(a, b))
}

/// How a piece is cut for drawing, over its parameter range `(t0, t1)`: a
/// line, a conic and a helix as one even stretch (turn and bend from their
/// shape: an ellipse by its sharpest end, a helix by how steeply it
/// rises), a B-spline by its knot spans, each as it is found to turn.
fn stretches(curve: &Curve3, (t0, t1): (f64, f64)) -> Vec<Stretch> {
    let dt = (t1 - t0).abs();
    let even = |turn_rate: f64, sag: f64| {
        vec![Stretch {
            t0,
            t1,
            turn: turn_rate * dt,
            bend: sag * dt * dt,
        }]
    };
    match curve {
        Curve3::Point(_) => Vec::new(),
        Curve3::Line { .. } => even(0.0, 0.0),
        Curve3::Conic { major, minor, .. } => {
            let long = major.abs().max(minor.abs());
            let short = major.abs().min(minor.abs());
            if short > 1e-12 {
                even(long / short, long)
            } else {
                even(1.0, long)
            }
        }
        Curve3::Helix { radius, pitch, .. } => {
            let speed = radius.hypot(pitch / std::f64::consts::TAU);
            let rate = if speed > 1e-12 {
                radius.abs() / speed
            } else {
                0.0
            };
            even(rate, radius.abs())
        }
        Curve3::BSpline { knots, .. } => {
            let margin = 1e-12 * (1.0 + dt);
            let mut cuts = vec![t0];
            for &k in knots {
                if k > t0 + margin && k < t1 - margin && cuts.last().is_some_and(|c| k > *c) {
                    cuts.push(k);
                }
            }
            cuts.push(t1);
            cuts.windows(2).map(|w| probed(curve, w[0], w[1])).collect()
        }
    }
}

/// A stretch of a curve from `a` to `b`, its turn and length found from
/// chords between points along it.
fn probed(curve: &Curve3, a: f64, b: f64) -> Stretch {
    let mut count = PROBES;
    loop {
        let points: Vec<Vec3> = (0..=count)
            .map(|j| point(curve, a + (b - a) * j as f64 / count as f64))
            .collect();
        let chords: Vec<Vec3> = points.windows(2).map(|w| sub(w[1], w[0])).collect();
        let angles: Vec<f64> = chords
            .windows(2)
            .map(|w| angle_between(w[0], w[1]))
            .collect();
        if count < PROBES_MAX && angles.iter().any(|t| *t > PROBE_ANGLE) {
            count *= 4;
            continue;
        }
        let length: f64 = chords.iter().map(|c| norm(*c)).sum();
        // The chords miss half a chord's turn at each end.
        let turn = angles.iter().sum::<f64>() * count as f64 / (count - 1) as f64;
        return Stretch {
            t0: a,
            t1: b,
            turn,
            bend: turn * length,
        };
    }
}

/// The steps a stretch is cut in for the deviation given.
fn steps(stretch: &Stretch, deviation: f64) -> usize {
    let by_angle = stretch.turn / DRAWN_ANGLE;
    let by_deviation = (stretch.bend / (8.0 * deviation)).sqrt();
    // NaN (a degenerate piece) takes one step.
    by_angle.max(by_deviation).ceil().clamp(1.0, 1e9) as usize
}

/// The curve as one polyline, for drawing it (the `feature_curves` query
/// and the previews, mitcad#3181): a line's ends, other pieces cut by how
/// they turn and bend ([`DRAWN_ANGLE`], [`DRAWN_DEVIATION`]), at most
/// [`DRAWN_POINTS`] points in all, the point where two pieces meet once.
/// Only what is drawn: the curve itself (a Sweep's or Pipe's path) keeps
/// its exact pieces.
pub fn curve_polyline(curve: &[PathCurve]) -> Vec<Vec3> {
    let pieces: Vec<Vec<Stretch>> = curve
        .iter()
        .map(|piece| {
            range(&piece.curve)
                .map(|r| stretches(&piece.curve, r))
                .unwrap_or_default()
        })
        .collect();
    let counted = |deviation: f64| -> Vec<Vec<usize>> {
        pieces
            .iter()
            .map(|piece| piece.iter().map(|s| steps(s, deviation)).collect())
            .collect()
    };
    let total = |counts: &[Vec<usize>]| -> usize { counts.iter().flatten().sum::<usize>() + 1 };
    let mut deviation = DRAWN_DEVIATION;
    let mut counts = counted(deviation);
    for _ in 0..DRAWN_COARSER {
        if total(&counts) <= DRAWN_POINTS {
            break;
        }
        deviation *= 4.0;
        counts = counted(deviation);
    }
    let all = total(&counts);
    if all > DRAWN_POINTS {
        let share = DRAWN_POINTS as f64 / all as f64;
        for n in counts.iter_mut().flatten() {
            *n = ((*n as f64 * share).floor() as usize).max(1);
        }
    }
    let mut points: Vec<Vec3> = Vec::new();
    for ((piece, stretches), counts) in curve.iter().zip(&pieces).zip(&counts) {
        for (stretch, &count) in stretches.iter().zip(counts) {
            for i in 0..=count {
                let t = stretch.t0 + (stretch.t1 - stretch.t0) * i as f64 / count as f64;
                let p = point(&piece.curve, t);
                if points.last().is_none_or(|q| distance(*q, p) > 1e-9) {
                    points.push(p);
                }
            }
        }
    }
    points
}

/// The curve as polylines, one for each run of pieces that join end to
/// start (within [`join_tolerance`], as the pieces of a crossing join),
/// as [`curve_polyline`] draws each run: the runs of a crossing
/// (mitcad#6788) and the curves of an Isoparametric Curve that are apart
/// (mitcad#2522: several curves, or one cut by a hole of its face) each a
/// polyline of its own.
pub fn curve_polylines(curve: &[PathCurve]) -> Vec<Vec<Vec3>> {
    let tolerance = join_tolerance(curve);
    let mut runs: Vec<Vec<PathCurve>> = Vec::new();
    let mut last_end: Option<Vec3> = None;
    for piece in curve {
        let Some((t0, t1)) = range(&piece.curve) else {
            continue;
        };
        let (start, end) = (point(&piece.curve, t0), point(&piece.curve, t1));
        let joins = last_end.is_some_and(|q| distance(q, start) <= tolerance);
        match runs.last_mut() {
            Some(run) if joins => run.push(piece.clone()),
            _ => runs.push(vec![piece.clone()]),
        }
        last_end = Some(end);
    }
    runs.iter()
        .map(Vec::as_slice)
        .map(curve_polyline)
        .filter(|points| points.len() >= 2)
        .collect()
}

/// Where a curve starts.
fn start_of(curve: &Curve3) -> Option<Vec3> {
    range(curve).map(|(t0, _)| point(curve, t0))
}

/// A curve's derivative at parameter `t` of its [`range`] (mitcad#1417:
/// its speed, to measure it along itself rather than along chords).
fn derivative(curve: &Curve3, t: f64) -> Vec3 {
    match curve {
        Curve3::Point(_) => [0.0; 3],
        Curve3::Line { start, end } => sub(*end, *start),
        Curve3::Conic {
            normal,
            x_axis,
            major,
            minor,
            ..
        } => {
            let y_axis = cross(*normal, *x_axis);
            add(
                scale(*x_axis, -major * t.sin()),
                scale(y_axis, minor * t.cos()),
            )
        }
        Curve3::Helix {
            axis,
            x_axis,
            radius,
            pitch,
            ..
        } => {
            let y_axis = cross(*axis, *x_axis);
            add(
                add(
                    scale(*x_axis, -radius * t.sin()),
                    scale(y_axis, radius * t.cos()),
                ),
                scale(*axis, pitch / std::f64::consts::TAU),
            )
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => bspline_derivative(*degree as usize, poles, weights, knots, t),
    }
}

/// A point of a B-spline in homogeneous coordinates (de Boor), as
/// [`bspline_point`] finds it; `knots` the full knot vector. A Blend
/// Curve's end derivatives use it too (mitcad#3116).
pub(crate) fn de_boor(degree: usize, points: &[[f64; 4]], knots: &[f64], t: f64) -> [f64; 4] {
    let n = points.len();
    let p = degree;
    let mut k = p;
    while k + 1 < n && knots[k + 1] <= t {
        k += 1;
    }
    let mut d: Vec<[f64; 4]> = (0..=p).map(|j| points[k + j - p]).collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = k + j - p;
            let span = knots[i + p + 1 - r] - knots[i];
            let alpha = if span == 0.0 {
                0.0
            } else {
                (t - knots[i]) / span
            };
            d[j] = std::array::from_fn(|c| (1.0 - alpha) * d[j - 1][c] + alpha * d[j][c]);
        }
    }
    d[p]
}

/// The derivative of a (rational) B-spline at `t`: the homogeneous curve's
/// derivative, a B-spline of one degree less on the knots without the
/// first and the last, and the quotient rule.
fn bspline_derivative(
    degree: usize,
    poles: &[[f64; 3]],
    weights: &[f64],
    knots: &[f64],
    t: f64,
) -> Vec3 {
    let n = poles.len();
    let p = degree;
    if p == 0 || n <= p || knots.len() != n + p + 1 {
        return [0.0; 3];
    }
    let homogeneous: Vec<[f64; 4]> = poles
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let w = weights.get(i).copied().unwrap_or(1.0);
            [q[0] * w, q[1] * w, q[2] * w, w]
        })
        .collect();
    let a = de_boor(p, &homogeneous, knots, t);
    let differences: Vec<[f64; 4]> = (0..n - 1)
        .map(|i| {
            let span = knots[i + p + 1] - knots[i + 1];
            let f = if span == 0.0 { 0.0 } else { p as f64 / span };
            std::array::from_fn(|c| f * (homogeneous[i + 1][c] - homogeneous[i][c]))
        })
        .collect();
    let da = de_boor(p - 1, &differences, &knots[1..knots.len() - 1], t);
    let w = a[3];
    if w == 0.0 {
        return [0.0; 3];
    }
    std::array::from_fn(|c| (da[c] * w - a[c] * da[3]) / (w * w))
}

/// The curve's speed (the length of its derivative) at `t`.
fn speed(curve: &Curve3, t: f64) -> f64 {
    norm(derivative(curve, t))
}

/// Gauss-Legendre nodes on [-1, 1] and their weights, 8 points.
#[allow(clippy::excessive_precision)] // the published values, digit for digit
const GAUSS: [(f64, f64); 8] = [
    (-0.960_289_856_497_536_2, 0.101_228_536_290_376_3),
    (-0.796_666_477_413_626_7, 0.222_381_034_453_374_5),
    (-0.525_532_409_916_329_0, 0.313_706_645_877_887_3),
    (-0.183_434_642_495_649_8, 0.362_683_783_378_362_0),
    (0.183_434_642_495_649_8, 0.362_683_783_378_362_0),
    (0.525_532_409_916_329_0, 0.313_706_645_877_887_3),
    (0.796_666_477_413_626_7, 0.222_381_034_453_374_5),
    (0.960_289_856_497_536_2, 0.101_228_536_290_376_3),
];

/// The curve's length from parameter `a` to `b`: its speed integrated
/// (Gauss-Legendre, exact to rounding on the short spans it is used on,
/// which lie within one knot span of a B-spline).
fn length_between(curve: &Curve3, a: f64, b: f64) -> f64 {
    if b == a {
        return 0.0;
    }
    let (middle, half) = ((a + b) / 2.0, (b - a) / 2.0);
    half * GAUSS
        .iter()
        .map(|(x, w)| w * speed(curve, middle + half * x))
        .sum::<f64>()
}

/// Where a curve's parameter range is split before it is measured: its
/// ends, and a B-spline's knots between them (its speed may turn sharply
/// there).
fn breaks(curve: &Curve3, t0: f64, t1: f64) -> Vec<f64> {
    let mut at = vec![t0];
    if let Curve3::BSpline {
        degree,
        poles,
        knots,
        ..
    } = curve
    {
        let p = *degree as usize;
        if p > 0 && poles.len() > p && knots.len() == poles.len() + p + 1 {
            for k in &knots[p + 1..poles.len()] {
                if *k > at[at.len() - 1] && *k < t1 {
                    at.push(*k);
                }
            }
        }
    }
    at.push(t1);
    at
}

/// A curve measured along its length (mitcad#1417: along the curve itself,
/// its exact piece, not along chords): its parameters at about [`SAMPLES`]
/// points (a B-spline's knots among them) and the arc length from the
/// chain's start to each, each span's length its speed integrated
/// ([`length_between`]). Between the samples a parameter is found by
/// Newton's method on the same integral, so a point at a length lies on the
/// curve and at that length to rounding.
struct Measured {
    curve: Curve3,
    params: Vec<f64>,
    lengths: Vec<f64>,
}

impl Measured {
    fn new(curve: Curve3, before: f64) -> Option<Self> {
        let (t0, t1) = range(&curve)?;
        if t1 <= t0 {
            return None;
        }
        let at = breaks(&curve, t0, t1);
        let mut params = vec![t0];
        for pair in at.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let count = ((SAMPLES as f64) * (b - a) / (t1 - t0)).ceil().max(1.0) as usize;
            for i in 1..=count {
                params.push(if i == count {
                    b
                } else {
                    a + (b - a) * i as f64 / count as f64
                });
            }
        }
        let mut lengths = Vec::with_capacity(params.len());
        let mut s = before;
        lengths.push(s);
        for pair in params.windows(2) {
            s += length_between(&curve, pair[0], pair[1]);
            lengths.push(s);
        }
        Some(Self {
            curve,
            params,
            lengths,
        })
    }

    fn last(&self) -> usize {
        self.params.len() - 1
    }

    /// The parameter where the curve starts.
    fn first_param(&self) -> f64 {
        self.params[0]
    }

    /// The parameter where the curve ends.
    fn last_param(&self) -> f64 {
        self.params[self.last()]
    }

    fn end(&self) -> f64 {
        self.lengths[self.last()]
    }

    /// The parameter at arc length `s` (within the curve).
    fn param(&self, s: f64) -> f64 {
        let i = self
            .lengths
            .partition_point(|l| *l < s)
            .clamp(1, self.last());
        let (a, b) = (self.params[i - 1], self.params[i]);
        let (l0, l1) = (self.lengths[i - 1], self.lengths[i]);
        let wanted = s - l0;
        // From where an even speed would put it, Newton's steps on the
        // length from the sample.
        let mut t = if l1 > l0 {
            a + (b - a) * (wanted / (l1 - l0)).clamp(0.0, 1.0)
        } else {
            a
        };
        for _ in 0..12 {
            let v = speed(&self.curve, t);
            if v <= 0.0 || !v.is_finite() {
                break;
            }
            let step = (length_between(&self.curve, a, t) - wanted) / v;
            let next = (t - step).clamp(a, b);
            let moved = (next - t).abs();
            t = next;
            if moved <= 1e-15 * (b - a).abs() {
                break;
            }
        }
        t
    }

    /// The arc length at parameter `t` (within the curve).
    fn length_at(&self, t: f64) -> f64 {
        let i = self
            .params
            .partition_point(|p| *p <= t)
            .clamp(1, self.last());
        let (a, b) = (self.params[i - 1], self.params[i]);
        self.lengths[i - 1] + length_between(&self.curve, a, t.clamp(a, b))
    }

    /// The unit tangent at parameter `t`, along the curve's direction.
    fn tangent(&self, t: f64) -> Vec3 {
        if let Some(along) = unit(derivative(&self.curve, t)) {
            return along;
        }
        // A point where the derivative vanishes: the chord through it.
        let (t0, t1) = (self.first_param(), self.last_param());
        let h = (t1 - t0) * 1e-6;
        let (a, b) = ((t - h).max(t0), (t + h).min(t1));
        let d = sub(point(&self.curve, b), point(&self.curve, a));
        unit(d).unwrap_or([1.0, 0.0, 0.0])
    }

    /// The parameter of the curve's point nearest to `p`.
    fn nearest(&self, p: Vec3) -> f64 {
        let at = |t: f64| distance(point(&self.curve, t), p);
        let last = self.last();
        let i = (0..=last)
            .min_by(|a, b| at(self.params[*a]).total_cmp(&at(self.params[*b])))
            .unwrap_or(0);
        // Golden section between the samples beside the nearest.
        let (mut a, mut b) = (
            self.params[i.saturating_sub(1)],
            self.params[(i + 1).min(last)],
        );
        let ratio = (5.0_f64.sqrt() - 1.0) / 2.0;
        for _ in 0..80 {
            let c = b - ratio * (b - a);
            let d = a + ratio * (b - a);
            if at(c) < at(d) {
                b = d;
            } else {
                a = c;
            }
        }
        (a + b) / 2.0
    }
}

/// A chain of curves in order, each running along it (an Intersection
/// Curve's), measured along its length: what a path pattern and a
/// construction plane or point along a path read of it.
pub(crate) struct CurveChain {
    pieces: Vec<Measured>,
    closed: bool,
}

impl CurveChain {
    pub(crate) fn new(curve: &[PathCurve]) -> Result<Self, String> {
        let mut pieces = Vec::new();
        let mut before = 0.0;
        for piece in curve {
            if let Some(measured) = Measured::new(piece.curve.clone(), before) {
                before = measured.end();
                pieces.push(measured);
            }
        }
        if pieces.is_empty() {
            return Err("the path has no curves".to_owned());
        }
        let closed = match (curve.first(), curve.last()) {
            (Some(first), _) if curve_ends(&first.curve).is_none() => true,
            (Some(first), Some(last)) => {
                match (curve_ends(&first.curve), curve_ends(&last.curve)) {
                    (Some((a, _)), Some((_, b))) => distance(a, b) <= join_tolerance(curve),
                    _ => false,
                }
            }
            _ => false,
        };
        Ok(Self { pieces, closed })
    }

    pub(crate) fn length(&self) -> f64 {
        self.pieces.last().map_or(0.0, Measured::end)
    }

    /// Whether the chain ends where it starts ([`Self::at`] goes round it
    /// again).
    pub(crate) fn closed(&self) -> bool {
        self.closed
    }

    /// The point and the unit tangent at arc length `s`; before the start
    /// and past the end the chain goes on straight along its tangent there.
    /// Along a closed chain `s` goes round it again.
    pub(crate) fn at(&self, s: f64) -> (Vec3, Vec3) {
        let length = self.length();
        let s = if self.closed && length > 0.0 {
            s.rem_euclid(length)
        } else {
            s
        };
        let first = &self.pieces[0];
        let last = &self.pieces[self.pieces.len() - 1];
        if s < 0.0 {
            let t = first.first_param();
            let tangent = first.tangent(t);
            return (add(point(&first.curve, t), scale(tangent, s)), tangent);
        }
        if s > length {
            let t = last.last_param();
            let tangent = last.tangent(t);
            return (
                add(point(&last.curve, t), scale(tangent, s - length)),
                tangent,
            );
        }
        let piece = self.pieces.iter().find(|p| s <= p.end()).unwrap_or(last);
        let t = piece.param(s);
        (point(&piece.curve, t), piece.tangent(t))
    }

    /// The arc length of the chain's point nearest to `p`.
    pub(crate) fn nearest(&self, p: Vec3) -> f64 {
        let mut best = (f64::INFINITY, 0.0);
        for piece in &self.pieces {
            let t = piece.nearest(p);
            let d = distance(point(&piece.curve, t), p);
            if d < best.0 - 1e-12 {
                best = (d, piece.length_at(t));
            }
        }
        best.1
    }

    /// A point of the chain as [`PathParameter`] gives it.
    pub(crate) fn path_point(&self, at: PathParameter) -> PathPoint {
        let s = match at {
            PathParameter::Fraction(f) => f * self.length(),
            PathParameter::Length(l) => l,
            PathParameter::Near(p) => self.nearest(p),
        };
        let (point, tangent) = self.at(s);
        PathPoint { point, tangent }
    }
}

/// The plane an Intersection Curve lies in, for a rib or a web grown from
/// it (mitcad#1417), as a frame through its start, its x axis towards the
/// curve's point farthest from there. Its normal points the way of the
/// one of `normals` (the curve's sketches') it is most nearly parallel to,
/// so that a curve in a plane parallel to a sketch's grows as a rib drawn
/// in that sketch would. An error when the curve is straight, or a point
/// of it is farther off the plane than the joining tolerance.
pub(crate) fn curve_plane(
    curve: &[PathCurve],
    normals: &[Vec3],
) -> Result<crate::profile::SketchFrame, String> {
    let points = curve_polyline(curve);
    let Some(&start) = points.first() else {
        return Err("the curve has no points".to_owned());
    };
    let tolerance = join_tolerance(curve);
    let farthest = |from: &dyn Fn(Vec3) -> f64| {
        points
            .iter()
            .copied()
            .max_by(|a, b| from(*a).total_cmp(&from(*b)))
            .unwrap_or(start)
    };
    let far = farthest(&|q| distance(q, start));
    let Some(along) = unit(sub(far, start)) else {
        return Err("the curve has no length".to_owned());
    };
    let off = |q: Vec3| norm(cross(along, sub(q, start)));
    let aside = farthest(&off);
    if off(aside) <= tolerance {
        return Err(
            "the curve is straight: it lies in no one plane for a rib or a web to grow in"
                .to_owned(),
        );
    }
    let Some(mut normal) = unit(cross(along, sub(aside, start))) else {
        return Err("the curve is straight".to_owned());
    };
    if let Some(worst) = points
        .iter()
        .copied()
        .max_by(|a, b| {
            mitcad_vec3::dot(sub(*a, start), normal)
                .abs()
                .total_cmp(&mitcad_vec3::dot(sub(*b, start), normal).abs())
        })
        .filter(|q| mitcad_vec3::dot(sub(*q, start), normal).abs() > tolerance)
    {
        return Err(format!(
            "the curve does not lie in one plane ({} is {:.6} mm off the plane through {} \
             and {}): a rib or a web grows in its curve's plane",
            point_text(worst),
            mitcad_vec3::dot(sub(worst, start), normal).abs(),
            point_text(start),
            point_text(far)
        ));
    }
    if let Some(sketch) = normals.iter().copied().max_by(|a, b| {
        mitcad_vec3::dot(*a, normal)
            .abs()
            .total_cmp(&mitcad_vec3::dot(*b, normal).abs())
    }) && mitcad_vec3::dot(sketch, normal) < 0.0
    {
        normal = scale(normal, -1.0);
    }
    Ok(crate::profile::SketchFrame {
        origin: start,
        x_axis: along,
        y_axis: cross(normal, along),
    })
}

/// The rotation about `pivot` that turns the unit tangent `from` onto `to`
/// (a path pattern's copies turned along an Intersection Curve).
pub(crate) fn turned(pivot: Vec3, from: Vec3, to: Vec3) -> crate::transform::Transform {
    let fallback = mitcad_model_base::internal::transform::perpendicular(from);
    mitcad_model_base::internal::transform::rotation_between(pivot, from, to, fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: Vec3, b: Vec3) -> PathCurve {
        PathCurve {
            name: String::new(),
            curve: Curve3::Line { start: a, end: b },
        }
    }

    #[test]
    fn pieces_in_any_order_join_into_one_curve_from_the_start() {
        let pieces = vec![
            line([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
            line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            line([10.0, 10.0, 5.0], [10.0, 10.0, 0.0]),
        ];
        let curve = joined_curve(pieces, [10.0, 10.0, 6.0], None).unwrap();
        assert_eq!(curve.len(), 3);
        assert_eq!(
            curve_ends(&curve[0].curve).unwrap().0,
            [10.0, 10.0, 5.0],
            "starts at the end nearer to the start given"
        );
        assert_eq!(curve_ends(&curve[2].curve).unwrap().1, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn pieces_far_from_the_origin_join_by_their_size() {
        // Three 10 mm pieces at the origin and 215 km from it (mitcad#3555):
        // one curve of three, its ends 10 mm apart, so not closed. A share
        // of the distance from the origin (215 mm there) joined all four
        // ends into one and called it a branch.
        for x0 in [0.0, -215_000_000.0] {
            let pieces = vec![
                line([x0 + 10.0, 5.0, 0.0], [x0 + 10.0, -5.0, 0.0]),
                line([x0, -5.0, 0.0], [x0, 5.0, 0.0]),
                line([x0, 5.0, 0.0], [x0 + 10.0, 5.0, 0.0]),
            ];
            let curve = joined_curve(pieces, [x0, -6.0, 0.0], None).unwrap();
            assert_eq!(curve.len(), 3, "at {x0}");
            assert_eq!(
                curve_ends(&curve[0].curve).unwrap().0,
                [x0, -5.0, 0.0],
                "at {x0}"
            );
            assert_eq!(
                curve_ends(&curve[2].curve).unwrap().1,
                [x0 + 10.0, -5.0, 0.0],
                "at {x0}"
            );
            assert!(!CurveChain::new(&curve).unwrap().closed, "at {x0}");
        }
    }

    #[test]
    fn pieces_join_as_a_path_features_do() {
        // mitcad#3581: `curves::join_tolerance`, as Sweep, Pipe and the other
        // path features join (mitcad#3563). 200 km from the origin a square
        // of four 10 mm pieces is one closed curve, and pieces 0.05 mm apart
        // stay apart there (0.01 mm at most joins).
        let x0 = -200_000_000.0;
        let corners = [
            [x0, 0.0, 0.0],
            [x0 + 10.0, 0.0, 0.0],
            [x0 + 10.0, 10.0, 0.0],
            [x0, 10.0, 0.0],
        ];
        let mut square: Vec<PathCurve> = (0..4)
            .map(|i| line(corners[i], corners[(i + 1) % 4]))
            .collect();
        square.swap(0, 2);
        let curve = joined_curve(square, [x0, 0.0, 0.0], None).unwrap();
        assert_eq!(curve.len(), 4);
        assert!(CurveChain::new(&curve).unwrap().closed);
        let apart = vec![
            line([x0, 0.0, 0.0], [x0 + 10.0, 0.0, 0.0]),
            line([x0 + 10.05, 0.0, 0.0], [x0 + 20.0, 0.0, 0.0]),
        ];
        // Two runs (mitcad#6788), the one from the start first.
        let curve = joined_curve(apart, [x0, 0.0, 0.0], None).unwrap();
        assert_eq!(run_count(&curve), 2);
        assert_eq!(curve_ends(&curve[0].curve).unwrap().0, [x0, 0.0, 0.0]);
        // 5 m from the origin, 1 mm pieces whose ends miss by 2 µm (as
        // imported edges may) still make one curve, and a square of them
        // that misses its start by 2 µm is closed: within 10 m of the
        // origin ends join within 1e-6 of the largest coordinate, as a path
        // feature's do. By their size alone (about 1.5 nm) they came in
        // three stretches.
        let x0 = 5000.0;
        let gap = 0.002;
        let pieces = vec![
            line([x0 + 1.0, gap, 0.0], [x0 + 1.0, 1.0, 0.0]),
            line([x0, 0.0, 0.0], [x0 + 1.0, 0.0, 0.0]),
            line([x0 + 1.0, 1.0 + gap, 0.0], [x0, 1.0 + gap, 0.0]),
        ];
        let curve = joined_curve(pieces, [x0, -1.0, 0.0], None).unwrap();
        assert_eq!(curve.len(), 3);
        assert_eq!(curve_ends(&curve[0].curve).unwrap().0, [x0, 0.0, 0.0]);
        assert!(!CurveChain::new(&curve).unwrap().closed);
        let ring = vec![
            line([x0, 0.0, 0.0], [x0 + 1.0, 0.0, 0.0]),
            line([x0 + 1.0, 0.0, 0.0], [x0 + 1.0, 1.0, 0.0]),
            line([x0 + 1.0, 1.0, 0.0], [x0, 1.0, 0.0]),
            line([x0, 1.0, 0.0], [x0, gap, 0.0]),
        ];
        let curve = joined_curve(ring, [x0, 0.0, 0.0], None).unwrap();
        assert_eq!(curve.len(), 4);
        assert!(CurveChain::new(&curve).unwrap().closed);
    }

    #[test]
    fn a_branching_result_says_where() {
        let pieces = vec![
            line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            line([10.0, 0.0, 0.0], [20.0, 0.0, 0.0]),
            line([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
        ];
        let error = joined_curve(pieces, [0.0; 3], None).unwrap_err();
        assert!(
            error.contains("branches at (10.000, 0.000, 0.000)"),
            "{error}"
        );
    }

    fn circle(center: Vec3, radius: f64) -> PathCurve {
        PathCurve {
            name: String::new(),
            curve: Curve3::Conic {
                center,
                normal: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                major: radius,
                minor: radius,
                start: 0.0,
                end: std::f64::consts::TAU,
                closed: true,
            },
        }
    }

    /// The first and the last point of each run, as they are drawn.
    fn run_ends(curve: &[PathCurve]) -> Vec<(Vec3, Vec3)> {
        curve_polylines(curve)
            .iter()
            .map(|run| (run[0], run[run.len() - 1]))
            .collect()
    }

    /// mitcad#6788: pieces in several runs are kept, the run whose nearer
    /// end is nearest the start first, each run from that end, the pieces
    /// of a run in order along it.
    #[test]
    fn runs_apart_are_kept_in_order_from_the_start() {
        let pieces = vec![
            // Far, its nearer end the second one.
            line([30.0, 20.0, 0.0], [5.0, 20.0, 0.0]),
            // Near, two pieces listed from the far end.
            line([20.0, 5.0, 0.0], [10.0, 5.0, 0.0]),
            line([10.0, 5.0, 0.0], [1.0, 5.0, 0.0]),
        ];
        let curve = joined_curve(pieces, [0.0; 3], None).unwrap();
        assert_eq!(curve.len(), 3);
        assert_eq!(
            run_ends(&curve),
            vec![
                ([1.0, 5.0, 0.0], [20.0, 5.0, 0.0]),
                ([5.0, 20.0, 0.0], [30.0, 20.0, 0.0]),
            ]
        );
        assert_eq!(run_count(&curve), 2);
        let error = check_continuous(&curve, "IntersectionCurve1").unwrap_err();
        assert!(error.contains("in 2 separate runs"), "{error}");
        assert!(check_continuous(&curve[..2], "IntersectionCurve1").is_ok());
        // Read from its ends: the first run's start, the last run's end.
        assert_eq!(end_run(&curve, false).len(), 2);
        assert_eq!(end_run(&curve, true).len(), 1);
    }

    /// Two closed loops as far from the start: the one farther along X
    /// first, whichever the kernel gives first and however the last digits
    /// fall; each as it comes. The keep point chooses either.
    #[test]
    fn loops_as_far_from_the_start_keep_their_order_and_a_point_keeps_one() {
        let (left, right) = (
            circle([-20.0, 0.0, 0.0], 8.0),
            circle([4.0 - 1e-9, 0.0, 0.0], 8.0),
        );
        // They start at x -12 and 12.
        for pieces in [
            vec![left.clone(), right.clone()],
            vec![right.clone(), left.clone()],
        ] {
            let curve = joined_curve(pieces.clone(), [0.0; 3], None).unwrap();
            assert_eq!(curve, vec![right.clone(), left.clone()]);
            let kept = |p: Vec3| joined_curve(pieces.clone(), [0.0; 3], Some(p)).unwrap();
            assert_eq!(kept([11.0, 1.0, 0.0]), vec![right.clone()]);
            // Nearest to the loop itself, not to where it starts.
            assert_eq!(kept([-27.0, 0.0, 3.0]), vec![left.clone()]);
        }
        // A curve in one run is kept whole wherever the point is.
        let one = vec![line([0.0; 3], [10.0, 0.0, 0.0])];
        assert_eq!(
            joined_curve(one.clone(), [0.0; 3], Some([500.0, 0.0, 0.0])).unwrap(),
            one
        );
    }

    /// A fork in one of several runs is refused as before, with a keep
    /// point too.
    #[test]
    fn a_fork_beside_another_run_is_still_refused() {
        let pieces = vec![
            line([0.0, 50.0, 0.0], [10.0, 50.0, 0.0]),
            line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            line([10.0, 0.0, 0.0], [20.0, 0.0, 0.0]),
            line([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
        ];
        for keep in [None, Some([5.0, 50.0, 0.0])] {
            let error = joined_curve(pieces.clone(), [0.0; 3], keep).unwrap_err();
            assert!(
                error.contains("branches at (10.000, 0.000, 0.000)"),
                "{error}"
            );
        }
    }

    #[test]
    fn no_pieces_is_no_crossing() {
        let error = joined_curve(Vec::new(), [0.0; 3], None).unwrap_err();
        assert!(error.contains("do not cross"), "{error}");
    }

    #[test]
    fn a_chain_is_measured_along_its_length() {
        // A quarter circle of radius 10 about the origin in XY, then a line.
        let arc = PathCurve {
            name: String::new(),
            curve: Curve3::Conic {
                center: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                major: 10.0,
                minor: 10.0,
                start: 0.0,
                end: std::f64::consts::FRAC_PI_2,
                closed: false,
            },
        };
        let chain = CurveChain::new(&[arc, line([0.0, 10.0, 0.0], [-5.0, 10.0, 0.0])]).unwrap();
        let quarter = 5.0 * std::f64::consts::PI;
        assert!((chain.length() - quarter - 5.0).abs() < 1e-4);
        let (p, t) = chain.at(quarter / 2.0);
        let r = 10.0 / 2.0_f64.sqrt();
        assert!(distance(p, [r, r, 0.0]) < 1e-4, "{p:?}");
        assert!(
            distance(t, [-0.5_f64.sqrt(), 0.5_f64.sqrt(), 0.0]) < 1e-4,
            "{t:?}"
        );
        let (p, _) = chain.at(quarter + 2.0);
        assert!(distance(p, [-2.0, 10.0, 0.0]) < 1e-4, "{p:?}");
        assert!((chain.nearest([20.0, 0.1, 0.0]) - 0.05).abs() < 1e-3);
        let end = chain.path_point(PathParameter::Fraction(1.0));
        assert!(distance(end.point, [-5.0, 10.0, 0.0]) < 1e-6);
    }

    /// A line 300 long up Z from (20, 0, 0), then a quarter circle of
    /// length 700 turning from +Z to +X: 1 m (mitcad#1417).
    fn metre() -> (Vec<PathCurve>, f64) {
        let r = 1400.0 / std::f64::consts::PI;
        let arc = PathCurve {
            name: String::new(),
            curve: Curve3::Conic {
                center: [20.0 + r, 0.0, 300.0],
                normal: [0.0, 1.0, 0.0],
                x_axis: [-1.0, 0.0, 0.0],
                major: r,
                minor: r,
                start: 0.0,
                end: std::f64::consts::FRAC_PI_2,
                closed: false,
            },
        };
        (vec![line([20.0, 0.0, 0.0], [20.0, 0.0, 300.0]), arc], r)
    }

    /// The point of [`metre`] at length `s`, and its tangent.
    fn metre_at(s: f64, r: f64) -> (Vec3, Vec3) {
        if s <= 300.0 {
            return ([20.0, 0.0, s], [0.0, 0.0, 1.0]);
        }
        let angle = (s - 300.0) / r;
        (
            [20.0 + r - r * angle.cos(), 0.0, 300.0 + r * angle.sin()],
            [angle.sin(), 0.0, angle.cos()],
        )
    }

    #[test]
    fn a_metre_long_chain_is_measured_along_itself_within_a_nanometre() {
        let (curve, r) = metre();
        let chain = CurveChain::new(&curve).unwrap();
        assert!((chain.length() - 1000.0).abs() < 1e-9, "{}", chain.length());
        // Chords of 2048 samples would put the arc's points about 2e-8 of
        // the length short: 17 nm at 700 mm.
        for s in [0.0, 150.0, 300.0, 300.5, 450.0, 650.0, 777.7, 999.0, 1000.0] {
            let (want, tangent) = metre_at(s, r);
            let got = chain.path_point(PathParameter::Length(s));
            assert!(
                distance(got.point, want) < 1e-6,
                "at {s}: {:?}, not {want:?}",
                got.point
            );
            assert!(distance(got.tangent, tangent) < 1e-9, "at {s}");
            let fraction = chain.path_point(PathParameter::Fraction(s / 1000.0));
            assert!(distance(fraction.point, want) < 1e-6, "at {s} / 1000");
            // And back: the point's length along the chain.
            assert!((chain.nearest(want) - s).abs() < 1e-6, "nearest at {s}");
        }
    }

    #[test]
    fn a_rational_spline_is_measured_along_itself() {
        // A quarter circle of radius 500 as a rational quadratic B-spline,
        // its speed uneven along its parameter.
        let r = 500.0;
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let spline = PathCurve {
            name: String::new(),
            curve: Curve3::BSpline {
                degree: 2,
                poles: vec![[r, 0.0, 0.0], [r, r, 0.0], [0.0, r, 0.0]],
                weights: vec![1.0, w, 1.0],
                knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            },
        };
        let chain = CurveChain::new(&[spline]).unwrap();
        let quarter = r * std::f64::consts::FRAC_PI_2;
        assert!(
            (chain.length() - quarter).abs() < 1e-9,
            "{}",
            chain.length()
        );
        for f in [0.1, 0.25, 0.5, 0.8] {
            let angle = f * std::f64::consts::FRAC_PI_2;
            let want = [r * angle.cos(), r * angle.sin(), 0.0];
            let got = chain.path_point(PathParameter::Fraction(f)).point;
            assert!(distance(got, want) < 1e-6, "at {f}: {got:?}, not {want:?}");
        }
    }

    #[test]
    fn the_plane_of_a_curve_faces_its_sketch() {
        let (curve, _) = metre();
        // In XZ; the sketch normals -Y and +Z: the normal is -Y.
        let frame = curve_plane(&curve, &[[0.0, -1.0, 0.0], [0.0, 0.0, 1.0]]).unwrap();
        assert!(distance(frame.normal(), [0.0, -1.0, 0.0]) < 1e-12);
        assert!(distance(frame.origin, [20.0, 0.0, 0.0]) < 1e-12);
        let frame = curve_plane(&curve, &[[0.0, 1.0, 0.0]]).unwrap();
        assert!(distance(frame.normal(), [0.0, 1.0, 0.0]) < 1e-12);
        // Straight: no plane.
        let error = curve_plane(&[line([0.0; 3], [10.0, 0.0, 0.0])], &[]).unwrap_err();
        assert!(error.contains("straight"), "{error}");
        // Off its plane: refused, saying where.
        let bent = vec![
            line([0.0; 3], [10.0, 0.0, 0.0]),
            line([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
            line([10.0, 10.0, 0.0], [10.0, 10.0, 5.0]),
        ];
        let error = curve_plane(&bent, &[]).unwrap_err();
        assert!(error.contains("does not lie in one plane"), "{error}");
    }

    /// A right-handed helix about Z through (radius, 0, 0) of `turns` turns.
    fn helix(radius: f64, pitch: f64, turns: f64) -> PathCurve {
        PathCurve {
            name: String::new(),
            curve: Curve3::Helix {
                center: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                radius,
                pitch,
                start: 0.0,
                end: std::f64::consts::TAU * turns,
            },
        }
    }

    /// The largest turn between two neighbouring steps of a polyline.
    fn largest_turn(points: &[Vec3]) -> f64 {
        points
            .windows(3)
            .map(|w| angle_between(sub(w[1], w[0]), sub(w[2], w[1])))
            .fold(0.0, f64::max)
    }

    /// How far a step's middle is inside a circle of `radius` about Z at
    /// most: the polyline's deviation from a curve on that cylinder.
    fn largest_sag(points: &[Vec3], radius: f64) -> f64 {
        points
            .windows(2)
            .map(|w| {
                let mid = scale(add(w[0], w[1]), 0.5);
                radius - mid[0].hypot(mid[1])
            })
            .fold(0.0, f64::max)
    }

    /// mitcad#3181: the reported Helix Curve, radius 10, pitch 5, four
    /// turns, drawn as the view draws the lines of bodies: no step turns by
    /// more than 4 degrees or leaves the curve by more than 0.001 mm (it
    /// was 64 points, 16 a turn, each step turning 22.5 degrees). Its ends
    /// are the curve's.
    #[test]
    fn a_helix_of_four_turns_is_drawn_smoothly() {
        let curve = [helix(10.0, 5.0, 4.0)];
        let points = curve_polyline(&curve);
        assert!(points.len() >= 4 * 90, "{} points", points.len());
        assert!(points.len() <= DRAWN_POINTS, "{} points", points.len());
        assert!(largest_turn(&points) <= DRAWN_ANGLE + 1e-9);
        assert!(largest_sag(&points, 10.0) <= DRAWN_DEVIATION + 1e-9);
        assert!(distance(points[0], [10.0, 0.0, 0.0]) < 1e-9);
        assert!(distance(*points.last().unwrap(), [10.0, 0.0, 20.0]) < 1e-9);
    }

    /// A longer helix keeps the detail a turn: 20 turns the 0.001 mm, 90
    /// turns the 4 degrees; one of 100 000 turns stays within the bound
    /// of points, still from end to end.
    #[test]
    fn a_long_helix_keeps_its_detail_and_a_huge_one_its_bound() {
        let points = curve_polyline(&[helix(10.0, 5.0, 20.0)]);
        assert!(points.len() <= DRAWN_POINTS, "{} points", points.len());
        assert!(largest_sag(&points, 10.0) <= DRAWN_DEVIATION + 1e-9);
        let points = curve_polyline(&[helix(10.0, 5.0, 90.0)]);
        assert!(points.len() <= DRAWN_POINTS, "{} points", points.len());
        assert!(largest_turn(&points) <= DRAWN_ANGLE + 1e-9);
        let points = curve_polyline(&[helix(10.0, 0.5, 100_000.0)]);
        assert!(points.len() <= DRAWN_POINTS, "{} points", points.len());
        assert!(points.len() >= DRAWN_POINTS / 2, "{} points", points.len());
        assert!(distance(points[0], [10.0, 0.0, 0.0]) < 1e-9);
        let top = [10.0, 0.0, 50_000.0];
        assert!(distance(*points.last().unwrap(), top) < 1e-6);
    }

    /// A line stays its two ends; a short arc a few steps, not 64.
    #[test]
    fn a_line_is_its_ends_and_a_short_arc_a_few_steps() {
        let points = curve_polyline(&[line([0.0; 3], [100.0, 0.0, 0.0])]);
        assert_eq!(points, vec![[0.0; 3], [100.0, 0.0, 0.0]]);
        let arc = PathCurve {
            name: String::new(),
            curve: Curve3::Conic {
                center: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                major: 1.0,
                minor: 1.0,
                start: 0.0,
                end: 0.2,
                closed: false,
            },
        };
        let points = curve_polyline(&[arc]);
        assert!((3..=8).contains(&points.len()), "{} points", points.len());
        assert!(largest_turn(&points) <= DRAWN_ANGLE + 1e-9);
    }

    /// A tapered helix as the kernel gives it, a B-spline of many knot
    /// spans (here a cubic one whose poles run ten turns out from radius 10
    /// to 30), and a whole circle as a rational B-spline of four spans: cut
    /// by how each span turns, smoothly, within the bound.
    #[test]
    fn b_splines_are_drawn_by_how_their_spans_turn() {
        let per_turn = 20;
        let turns = 10;
        let count = per_turn * turns + 1;
        let poles: Vec<Vec3> = (0..count)
            .map(|i| {
                let f = i as f64 / per_turn as f64;
                let a = std::f64::consts::TAU * f;
                let r = 10.0 + 2.0 * f;
                [r * a.cos(), r * a.sin(), 5.0 * f]
            })
            .collect();
        let degree = 3;
        let inner = count - degree - 1;
        let mut knots = vec![0.0; degree + 1];
        knots.extend((1..=inner).map(|k| k as f64));
        knots.extend(std::iter::repeat_n((inner + 1) as f64, degree + 1));
        let spline = PathCurve {
            name: String::new(),
            curve: Curve3::BSpline {
                degree: degree as u32,
                poles: poles.clone(),
                weights: Vec::new(),
                knots,
            },
        };
        let points = curve_polyline(&[spline]);
        assert!(points.len() >= turns * 90, "{} points", points.len());
        assert!(points.len() <= DRAWN_POINTS, "{} points", points.len());
        assert!(
            largest_turn(&points) <= 1.5 * DRAWN_ANGLE,
            "{}",
            largest_turn(&points)
        );
        assert!(distance(points[0], poles[0]) < 1e-9);
        assert!(distance(*points.last().unwrap(), poles[count - 1]) < 1e-9);

        let r = 50.0;
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let circle = PathCurve {
            name: String::new(),
            curve: Curve3::BSpline {
                degree: 2,
                poles: vec![
                    [r, 0.0, 0.0],
                    [r, r, 0.0],
                    [0.0, r, 0.0],
                    [-r, r, 0.0],
                    [-r, 0.0, 0.0],
                    [-r, -r, 0.0],
                    [0.0, -r, 0.0],
                    [r, -r, 0.0],
                    [r, 0.0, 0.0],
                ],
                weights: vec![1.0, w, 1.0, w, 1.0, w, 1.0, w, 1.0],
                knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0],
            },
        };
        let points = curve_polyline(&[circle]);
        assert!(points.len() >= 90, "{} points", points.len());
        assert!(
            largest_turn(&points) <= 1.5 * DRAWN_ANGLE,
            "{}",
            largest_turn(&points)
        );
        assert!(
            largest_sag(&points, r) <= 5.0 * DRAWN_DEVIATION,
            "{}",
            largest_sag(&points, r)
        );
    }
}
