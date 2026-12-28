// SPDX-License-Identifier: MIT
//! Boundary Surface (mitcad#455): one surface through curves, as a new
//! surface body of one face `<feature>:boundary`. Either `boundary`, a
//! closed loop of boundaries (one closed chain, or chains end to end; the
//! chains of sketch curves, of one sketch or several, joined in loop order
//! whatever order they are listed in, mitcad#2198) that the surface fills,
//! meeting the
//! face beside each chain of edges (or the plane of each chain of sketch
//! curves) with its continuity; or a network: curves `u` one way (two or
//! more, the surface lofted through them in order; the first or the last
//! may be a point) and `v` crossing them (none, or two or more: a Coons
//! patch of two each way, a Gordon surface through more). Each curve is a
//! chain of sketch curves, a chain of a body's edges (named, or free edges
//! of openings) or a point; a curve may also be the curve of a feature
//! that makes one (a Blend Curve, an Intersection Curve, ..., one
//! continuous curve each): a network's (mitcad#3909), a loop's boundary
//! curve, met at G0, or a loop's guide (mitcad#4714). The bodies are not
//! changed.
//!
//! A loop of sketch curves only may use portions of its curves
//! (mitcad#3212, `curve_loop.rs`): where an end of a curve lies on another
//! curve, that curve is cut there and the portions beyond the joins that
//! close the loop are left out; where it could close more than one way,
//! each cut curve's `portions` choose the one to keep.
//!
//! A loop may have `guides` (mitcad#2526): sketch curves inside it that
//! the filled face runs through (a bowl's depth inside its rim), or the
//! curves of curve features (mitcad#4714). The loop alone bounds the face;
//! the guides neither bound nor split it, and each of their sketch curves
//! is a guide of its own (they need not join); a curve feature's curve is
//! one continuous guide.
//!
//! The outer curves of a network (the first and the last one way, and of
//! the crossing curves when there are any) may meet a face with G1 or G2
//! (mitcad#4571, GitHub mitcad/Mitcad#1516): a chain of edges the face
//! beside it (its `face` where an edge lies between two faces), sketch
//! curves or a feature's curve the face `to_face` names, a face of a solid
//! or of a surface body that runs along the curve. An inner curve stays
//! G0: the surface runs through it on both sides.
//!
//! An outer curve of a network that is sketch curves or a feature's curve,
//! and a loop's sketch curves, may instead leave a plane they lie in at
//! right angles (`normal_to`, mitcad#6981, GitHub mitcad/Mitcad#1961), so
//! that the half of a symmetric part and its mirror image join smoothly.

use std::marker::PhantomData;

use mitcad_model_base::curves::{join_tolerance, join_tolerance_of};
use serde::{Deserialize, Serialize};

use super::curve_loop::{self, CurvePortion, Piece};
use super::face_refs::{add_faces, check_faces, kernel_error};
use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::path::{self, SketchCurves};
use super::sheet_edges::{self, OpeningEdgesRef, ResolvedChain};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::surface_modelling::{
    BodyEdges, BoundaryCurve, BoundaryCurves, BoundarySpec, CurveFace, NormalPlane, OpeningEdges,
};
use crate::surfaces::PatchContinuity;
use crate::sweeps::PathCurve;
use crate::topo::{EdgeName, FaceName};

/// Has no values (its points are fixed); `P` only matches the other
/// feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundarySurfaceDef<P = ParamId> {
    /// A closed loop of boundaries, in order, that the surface fills.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boundary: Vec<BoundaryCurveRef>,
    /// Or the network's curves one way, lofted through in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub u: Vec<BoundaryCurveRef>,
    /// The network's curves crossing `u`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub v: Vec<BoundaryCurveRef>,
    /// A loop's guide curves inside it (mitcad#2526): sketch curves, or a
    /// curve feature's curve (mitcad#4714), the face runs through, neither
    /// bounding nor splitting it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<BoundaryCurveRef>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

/// One curve of a boundary surface: sketch curves (`sketch`, `curves`,
/// `chain`), a body's edges (`body`, `edges`, `openings`, `face`), the
/// curve of a `feature` (a network's, mitcad#3909; a loop's boundary curve
/// or guide, mitcad#4714) or a `point`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundaryCurveRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<FeatureUid>,
    #[serde(
        default,
        with = "super::path::curves_serde",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub curves: Vec<EntityUid>,
    /// Adds the curves joined to them end to end.
    #[serde(default, skip_serializing_if = "is_false")]
    pub chain: bool,
    /// The portion each of these curves keeps where the loop's curves are
    /// cut at their joins and could close more than one way (mitcad#3212,
    /// `curve_loop.rs`): the one nearest the point.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub portions: Vec<CurvePortion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeName>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<OpeningEdgesRef>,
    /// The face beside the edges where an edge lies between two faces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<FaceName>,
    /// A side collapsed to a point (mm, the component's coordinates).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<[f64; 3]>,
    /// The curve of a feature that makes one (`FeatureDef::makes_curve`:
    /// a Blend Curve, an Intersection Curve, ...; mitcad#3909), as a
    /// path's `{"feature": "F5"}` names it: a curve of a network, or a
    /// boundary curve (at G0) or a guide of a loop (mitcad#4714).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feature: Option<FeatureUid>,
    /// How a boundary loop meets the face beside the edges (or the
    /// sketch's plane along sketch curves); how an outer curve of a
    /// network meets the face beside its edges or its `to_face`
    /// (mitcad#4571).
    #[serde(default, skip_serializing_if = "PatchContinuity::is_g0")]
    pub continuity: PatchContinuity,
    /// The face an outer curve of a network that is sketch curves or a
    /// feature's curve meets with its `continuity` (mitcad#4571): a face of
    /// a solid or of a surface body that runs along the curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_face: Option<CurveFaceRef>,
    /// The plane (an origin plane, a construction plane, a planar face)
    /// that the surface leaves at right angles along the curve, with G1 or
    /// G2 (mitcad#6981): for an outer curve of a network as `to_face`, and
    /// for sketch curves of a loop in place of their sketch's plane. The
    /// curve lies in the plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_to: Option<GeomRef>,
}

/// A face of a body (mitcad#4571): the face a curve of a network meets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveFaceRef {
    pub body: BodyUid,
    pub face: FaceName,
}

impl<P> BoundarySurfaceDef<P> {
    pub const TYPE: &'static str = "boundary_surface";
    pub const BASE_NAME: &'static str = "BoundarySurface";

    map_params! {
        BoundarySurfaceDef {
            boundary: clone,
            u: clone,
            v: clone,
            guides: clone,
            values: phantom,
        }
    }

    fn all(&self) -> impl Iterator<Item = &BoundaryCurveRef> {
        self.boundary
            .iter()
            .chain(&self.u)
            .chain(&self.v)
            .chain(&self.guides)
    }
}

/// What a curve is to the surface, for the words that refuse a feature's
/// curve in it (mitcad#4714: a person reads which input it is).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// A curve of a network, one way or crossing.
    Network,
    /// A boundary curve of a loop.
    Boundary,
    /// A guide curve inside a loop.
    Guide,
}

impl Role {
    /// The role as a person reads it in a refusal's detail.
    fn words(self) -> &'static str {
        match self {
            Role::Network => "a curve of a network",
            Role::Boundary => "a boundary curve of a loop",
            Role::Guide => "a guide curve of a loop",
        }
    }

    fn makes_no_curve(self) -> &'static str {
        match self {
            Role::Network => "a curve of the network is a feature that makes no curve",
            Role::Boundary => "a boundary curve of the loop is a feature that makes no curve",
            Role::Guide => "a guide curve of the loop is a feature that makes no curve",
        }
    }

    fn has_no_curve(self) -> &'static str {
        match self {
            Role::Network => "a curve of the network has no curve",
            Role::Boundary => "a boundary curve of the loop has no curve",
            Role::Guide => "a guide curve of the loop has no curve",
        }
    }

    fn not_continuous(self) -> &'static str {
        match self {
            Role::Network => {
                "a curve of the network is not one continuous curve: its pieces do not join end \
                 to end"
            }
            Role::Boundary => {
                "a boundary curve of the loop is not one continuous curve: its pieces do not join \
                 end to end"
            }
            Role::Guide => {
                "a guide curve of the loop is not one continuous curve: its pieces do not join \
                 end to end"
            }
        }
    }
}

impl BoundaryCurveRef {
    fn sketch_curves(&self) -> Option<SketchCurves> {
        self.sketch.map(|sketch| SketchCurves {
            sketch,
            curves: self.curves.clone(),
            chain: self.chain,
            reversed: false,
        })
    }

    fn check(&self, ctx: &CheckContext<'_>, role: Role) -> Result<(), String> {
        let kinds = usize::from(self.sketch.is_some())
            + usize::from(self.body.is_some())
            + usize::from(self.point.is_some())
            + usize::from(self.feature.is_some());
        if kinds != 1 {
            return Err(
                "a boundary curve is sketch curves, a body's edges, a feature's curve or a point, \
                 one of them"
                    .to_owned(),
            );
        }
        // A Blend Curve's, an Intersection Curve's, ... (mitcad#3909; in a
        // loop too, mitcad#4714).
        if let Some(feature) = self.feature {
            let entry = ctx.feature(feature)?;
            if !entry.def.makes_curve() {
                return Err(crate::notice::said(
                    role.makes_no_curve(),
                    format!(
                        "{} ({feature}) makes no curve: {} names a feature that makes one, such \
                         as a blend curve or an intersection curve",
                        entry.name,
                        role.words()
                    ),
                ));
            }
        }
        // Curves of a planar or a 3D sketch (mitcad#1550).
        if let Some(curves) = self.sketch_curves() {
            curves.check_any(ctx)?;
            curve_loop::check_portions(&self.portions, &self.curves, self.chain)?;
        } else if !self.curves.is_empty() || self.chain || !self.portions.is_empty() {
            return Err("sketch curves of a boundary need their sketch".to_owned());
        }
        match self.body {
            Some(body) => {
                sheet_edges::check_chain(ctx, body, &self.edges, &self.openings, &self.face)?
            }
            None if !self.edges.is_empty() || !self.openings.is_empty() || self.face.is_some() => {
                return Err("edges of a boundary need their body".to_owned());
            }
            None => {}
        }
        if let Some(point) = self.point {
            if !point.iter().all(|v| v.is_finite()) {
                return Err(format!("a boundary point is not finite: {point:?}"));
            }
            if !self.continuity.is_g0() {
                return Err("a boundary point has no continuity".to_owned());
            }
        }
        // The face a network's sketch curve or feature's curve meets
        // (mitcad#4571); edges meet the face beside them.
        if let Some(to_face) = &self.to_face {
            if self.sketch.is_none() && self.feature.is_none() {
                return Err(
                    "a face to meet is picked for sketch curves or a feature's curve; edges meet \
                     the face beside them"
                        .to_owned(),
                );
            }
            ctx.body(to_face.body)?;
            check_faces(ctx, std::slice::from_ref(&to_face.face), "face")?;
        }
        // The plane the surface leaves at right angles (mitcad#6981).
        if let Some(plane) = &self.normal_to {
            if self.to_face.is_some() {
                return Err(
                    "a curve of a boundary surface meets a face along it or a plane at right \
                     angles, not both"
                        .to_owned(),
                );
            }
            if self.sketch.is_none() && self.feature.is_none() {
                return Err(
                    "a plane to leave at right angles is picked for sketch curves or a feature's \
                     curve; edges meet the face beside them"
                        .to_owned(),
                );
            }
            if self.continuity.is_g0() {
                return Err(
                    "a plane to leave at right angles goes with G1 or G2: with G0 the surface \
                     runs through the curve only"
                        .to_owned(),
                );
            }
            plane.check(ctx, Want::Plane)?;
        }
        Ok(())
    }
}

impl FeatureInfo for BoundarySurfaceDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for curve in self.all() {
            if let Some(sketch) = curve.sketch {
                references.features.insert(sketch);
            }
            // A feature's curve (mitcad#3909): the surface follows it.
            if let Some(feature) = curve.feature {
                references.features.insert(feature);
            }
            if let Some(body) = curve.body {
                sheet_edges::add_chain_references(
                    &mut references,
                    body,
                    &curve.edges,
                    &curve.openings,
                    &curve.face,
                );
            }
            // The face a network's curve meets (mitcad#4571).
            if let Some(to_face) = &curve.to_face {
                references.body(to_face.body);
                add_faces(&mut references, std::slice::from_ref(&to_face.face));
            }
            // The plane it leaves at right angles (mitcad#6981).
            if let Some(plane) = &curve.normal_to {
                plane.add_to(&mut references);
            }
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if !self.guides.is_empty() && self.boundary.is_empty() {
            return Err(
                "guide curves are for a boundary loop; a network runs through its curves"
                    .to_owned(),
            );
        }
        for (i, guide) in self.guides.iter().enumerate() {
            // Sketch curves, or a curve feature's curve (mitcad#4714).
            if guide.body.is_some() || guide.point.is_some() {
                return Err(
                    "a guide curve of a boundary loop is sketch curves or a curve feature's curve"
                        .to_owned(),
                );
            }
            if guide.sketch.is_some() && guide.curves.is_empty() {
                return Err("a guide curve of a boundary loop needs its curves".to_owned());
            }
            if !guide.continuity.is_g0() || guide.to_face.is_some() || guide.normal_to.is_some() {
                return Err(
                    "a guide curve has no continuity: the surface runs through it".to_owned(),
                );
            }
            if !guide.portions.is_empty() {
                return Err("a guide curve is taken whole: it keeps no portions".to_owned());
            }
            if let Some(feature) = guide.feature {
                let name = ctx.feature(feature)?.name.clone();
                if self.boundary.iter().any(|b| b.feature == Some(feature)) {
                    return Err(crate::notice::said(
                        "a curve feature is both a boundary curve and a guide curve of the loop",
                        format!(
                            "{name} ({feature}) is both a boundary curve and a guide curve of \
                             the loop"
                        ),
                    ));
                }
                if self.guides[..i].iter().any(|g| g.feature == Some(feature)) {
                    return Err(crate::notice::said(
                        "a curve feature is a guide curve of the loop more than once",
                        format!("{name} ({feature}) is a guide curve of the loop more than once"),
                    ));
                }
            }
            for curve in &guide.curves {
                if self
                    .boundary
                    .iter()
                    .any(|b| b.sketch == guide.sketch && b.curves.contains(curve))
                {
                    return Err(format!(
                        "{} is both a boundary curve and a guide curve of the loop",
                        curve.curve_name()
                    ));
                }
            }
        }
        if !self.boundary.is_empty() {
            if !self.u.is_empty() || !self.v.is_empty() {
                return Err(
                    "a boundary surface fills a loop or runs through a network, not both"
                        .to_owned(),
                );
            }
            if self.boundary.iter().any(|c| c.point.is_some()) {
                return Err("a boundary loop is made of curves, not points".to_owned());
            }
            // A curve feature's curve bounds the loop as a whole curve the
            // surface runs through (mitcad#4714): it has no face beside it
            // and no plane, so no continuity, and it is listed once.
            for (i, curve) in self.boundary.iter().enumerate() {
                let Some(feature) = curve.feature else {
                    continue;
                };
                let name = &ctx.feature(feature)?.name;
                if !curve.continuity.is_g0() {
                    return Err(crate::notice::said(
                        "a curve feature's curve in a boundary loop has no continuity: the \
                         surface runs through it",
                        format!(
                            "the curve of {name} ({feature}) in the loop has no continuity: the \
                             surface runs through it"
                        ),
                    ));
                }
                if self.boundary[..i]
                    .iter()
                    .any(|c| c.feature == Some(feature))
                {
                    return Err(crate::notice::said(
                        "a curve feature is a boundary curve of the loop more than once",
                        format!(
                            "{name} ({feature}) is a boundary curve of the loop more than once"
                        ),
                    ));
                }
            }
            // A loop meets the faces beside its edges or its sketches'
            // planes (mitcad#4571).
            if self.all().any(|c| c.to_face.is_some()) {
                return Err(
                    "a face to meet is for an outer curve of a network; a boundary loop meets the \
                     faces beside its edges or its sketches' planes"
                        .to_owned(),
                );
            }
        } else {
            if self.u.len() < 2 {
                return Err(
                    "a boundary surface needs a loop of curves, or two curves or more one way"
                        .to_owned(),
                );
            }
            if self.v.len() == 1 {
                return Err("the crossing curves must be two or more".to_owned());
            }
            // The outer curves may meet a face (mitcad#4571).
            check_network_continuity(&self.u)?;
            check_network_continuity(&self.v)?;
            if self.all().any(|c| !c.portions.is_empty()) {
                return Err(
                    "portions to keep are for the curves of a boundary loop; a network runs through \
                     whole curves"
                        .to_owned(),
                );
            }
            let last = self.u.len() - 1;
            for (i, curve) in self.u.iter().enumerate() {
                if curve.point.is_some() && ((i != 0 && i != last) || !self.v.is_empty()) {
                    return Err(
                        "a point can only be the first or the last of the curves one way, without crossing curves"
                            .to_owned(),
                    );
                }
            }
            if self.v.iter().any(|c| c.point.is_some()) {
                return Err("the crossing curves cannot be points".to_owned());
            }
        }
        for curve in self.u.iter().chain(&self.v) {
            curve.check(ctx, Role::Network)?;
        }
        for curve in &self.boundary {
            curve.check(ctx, Role::Boundary)?;
        }
        for curve in &self.guides {
            curve.check(ctx, Role::Guide)?;
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        true
    }
}

/// The continuity of a network's curves of one way (mitcad#4571): only the
/// first and the last may meet a face with G1 or G2, as the surface runs
/// through an inner curve on both sides; sketch curves and a feature's
/// curve with G1 or G2 name the face they meet or the plane they leave at
/// right angles (mitcad#6981), and a face goes with G1 or G2. Refused in
/// words (the curve by number for agents).
fn check_network_continuity(curves: &[BoundaryCurveRef]) -> Result<(), String> {
    let last = curves.len().saturating_sub(1);
    for (i, curve) in curves.iter().enumerate() {
        let outer = i == 0 || i == last;
        let met = !curve.continuity.is_g0() || curve.to_face.is_some() || curve.normal_to.is_some();
        if met && !outer {
            return Err(crate::notice::said(
                "an inner curve of a network has no continuity: the surface runs through it on \
                 both sides; only the first and the last curve of each way meet a face",
                format!(
                    "curve {} of {} of a way of the network is an inner curve: it has no \
                     continuity and no face to meet",
                    i + 1,
                    curves.len()
                ),
            ));
        }
        let picked = curve.sketch.is_some() || curve.feature.is_some();
        let meets = curve.to_face.is_some() || curve.normal_to.is_some();
        if picked && !curve.continuity.is_g0() && !meets {
            return Err(
                "a sketch curve or a feature's curve of a network meets a face with its \
                 continuity: pick the face it meets"
                    .to_owned(),
            );
        }
        if curve.to_face.is_some() && curve.continuity.is_g0() {
            return Err(
                "a face to meet goes with G1 or G2: a curve of a network with G0 runs through \
                 the curve only"
                    .to_owned(),
            );
        }
    }
    Ok(())
}

/// A boundary curve with its inputs read.
enum Read<S> {
    Curves {
        chain: Vec<PathCurve>,
        origin: [f64; 3],
        normal: [f64; 3],
        continuity: PatchContinuity,
        /// The face a network's curve meets (mitcad#4571): its body's
        /// shape and the face's name on it.
        face: Option<(S, FaceName)>,
        /// The plane the surface leaves at right angles (mitcad#6981).
        normal_to: Option<NormalPlane>,
    },
    Edges(ResolvedChain<S>, PatchContinuity),
    Point([f64; 3]),
}

/// The face a network's curve meets (mitcad#4571), resolved against its
/// body (a solid or a surface body).
fn read_face<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    to_face: &Option<CurveFaceRef>,
) -> Result<Option<(K::Shape, FaceName)>, String> {
    let Some(to_face) = to_face else {
        return Ok(None);
    };
    let shape = ctx.surface_body(to_face.body)?;
    let face = ctx.face_on(to_face.body, &shape, &to_face.face)?;
    Ok(Some((shape, face)))
}

/// The plane the surface leaves at right angles along a curve
/// (mitcad#6981), resolved.
fn read_normal_to<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    plane: &Option<GeomRef>,
) -> Result<Option<NormalPlane>, String> {
    let Some(plane) = plane else {
        return Ok(None);
    };
    let frame = ctx.plane(plane)?;
    Ok(Some(NormalPlane {
        origin: frame.origin,
        normal: frame.normal(),
    }))
}

/// A curve of a network read (a loop's are read by [`read_loop`]).
fn read<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    curve: &BoundaryCurveRef,
    role: Role,
) -> Result<Read<K::Shape>, String> {
    if let Some(point) = curve.point {
        return Ok(Read::Point(point));
    }
    if let Some(body) = curve.body {
        let chain =
            sheet_edges::resolve_chain(ctx, body, &curve.edges, &curve.openings, &curve.face)?;
        return Ok(Read::Edges(chain, curve.continuity));
    }
    if let Some(feature) = curve.feature {
        // A network's curve (mitcad#3909) or a loop's (mitcad#4714, always
        // G0 there): no plane goes with it (the kernel takes one); a
        // network's outer one with G1 or G2 meets its face (mitcad#4571).
        let chain = one_feature_curve(ctx, feature, role)?;
        return Ok(Read::Curves {
            chain,
            origin: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            continuity: curve.continuity,
            face: read_face(ctx, &curve.to_face)?,
            normal_to: read_normal_to(ctx, &curve.normal_to)?,
        });
    }
    let curves = curve
        .sketch_curves()
        .ok_or("a boundary curve has no curves")?;
    let (frame, pieces) = curves.curves(ctx)?;
    Ok(Read::Curves {
        chain: path::chain(pieces)?,
        origin: frame.origin,
        normal: frame.normal(),
        continuity: curve.continuity,
        face: read_face(ctx, &curve.to_face)?,
        normal_to: read_normal_to(ctx, &curve.normal_to)?,
    })
}

/// The curve of `feature` (a Blend Curve, an Intersection Curve, ...;
/// mitcad#3909) as one curve of a network, or as one boundary curve or
/// guide of a loop (`role`, mitcad#4714): its pieces in order along it,
/// as a path takes them, each joined end to end to the next; refused in
/// words where they break (a person reads which input is not one curve,
/// agents which feature's pieces).
fn one_feature_curve<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    feature: FeatureUid,
    role: Role,
) -> Result<Vec<PathCurve>, String> {
    let pieces = ctx.feature_curve(feature)?.as_ref().clone();
    let name = ctx.feature_name(feature);
    if pieces.is_empty() {
        return Err(crate::notice::said(
            role.has_no_curve(),
            format!("the curve of {name} has no pieces"),
        ));
    }
    // By the pieces' size wherever they lie (mitcad#3563).
    let tolerance = join_tolerance(&pieces);
    for pair in pieces.windows(2) {
        let joined = match (
            path::curve_ends(&pair[0].curve),
            path::curve_ends(&pair[1].curve),
        ) {
            (Some((_, end)), Some((start, _))) => distance(end, start) <= tolerance,
            _ => false,
        };
        if !joined {
            return Err(crate::notice::said(
                role.not_continuous(),
                format!(
                    "the curve of {name} is not one continuous curve: {} and {} do not join \
                     end to end (separate runs: {})",
                    pair[0].name,
                    pair[1].name,
                    super::intersection_curve::run_count(&pieces)
                ),
            ));
        }
    }
    Ok(pieces)
}

/// A curve of a boundary loop read: sketch curves as the runs they make
/// (mitcad#2198: the loop may pass a sketch more than once, its curves
/// there in one entry), each a chain of its own; anything else as
/// [`read`] reads it.
fn read_loop<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    curve: &BoundaryCurveRef,
) -> Result<Vec<Read<K::Shape>>, String> {
    let Some(curves) = curve.sketch_curves() else {
        return Ok(vec![read(ctx, curve, Role::Boundary)?]);
    };
    let (frame, pieces) = curves.curves(ctx)?;
    if pieces.is_empty() {
        // Refused as a single chain is ("the path has no curves").
        path::chain(pieces)?;
        return Ok(Vec::new());
    }
    let normal_to = read_normal_to(ctx, &curve.normal_to)?;
    read_runs(&frame, pieces, curve.continuity, normal_to)
}

/// An entry's sketch curves (on the sketch placed by `frame`) as the runs
/// they make, each a chain of its own, all leaving `normal_to` at right
/// angles when given.
fn read_runs<S>(
    frame: &crate::profile::SketchFrame,
    pieces: Vec<PathCurve>,
    continuity: PatchContinuity,
    normal_to: Option<NormalPlane>,
) -> Result<Vec<Read<S>>, String> {
    runs(pieces)
        .into_iter()
        .map(|run| {
            Ok(Read::Curves {
                chain: path::chain(run)?,
                origin: frame.origin,
                normal: frame.normal(),
                continuity,
                face: None,
                normal_to,
            })
        })
        .collect()
}

/// An entry's sketch curves read as runs, with its sketch's name.
type SketchRuns<S> = (String, Vec<Read<S>>);

/// A loop of sketch curves only (mitcad#3212), each entry's curves read
/// and then cut at the joins that close the loop ([`curve_loop`]): an end
/// of a curve lying on another curve cuts it there, and the portions
/// beyond the joins are left out; where no curve's free end lies on
/// another curve, the curves as they are, as [`read_loop`] reads them.
/// Each entry's runs with its sketch's name. None when an entry has edges
/// or a point (the loop is read by [`read_loop`]).
fn read_cut_loop<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    boundary: &[BoundaryCurveRef],
) -> Result<Option<Vec<SketchRuns<K::Shape>>>, String> {
    if boundary.is_empty() || boundary.iter().any(|c| c.sketch.is_none()) {
        return Ok(None);
    }
    let mut frames = Vec::new();
    let mut pieces = Vec::new();
    let mut names = Vec::new();
    for (i, curve) in boundary.iter().enumerate() {
        let curves = curve
            .sketch_curves()
            .ok_or("a boundary curve has no curves")?;
        let (frame, read) = curves.curves(ctx)?;
        frames.push(frame);
        names.push(ctx.feature_name(curves.sketch));
        pieces.extend(read.into_iter().map(|curve| Piece { entry: i, curve }));
    }
    let portions: Vec<Vec<CurvePortion>> = boundary.iter().map(|c| c.portions.clone()).collect();
    // Nothing to cut: the curves as they are.
    let cut = curve_loop::cut_at_joins(pieces.clone(), &portions, &names)?.unwrap_or(pieces);
    let mut entries = Vec::new();
    for (i, (curve, frame)) in boundary.iter().zip(&frames).enumerate() {
        let own: Vec<PathCurve> = cut
            .iter()
            .filter(|p| p.entry == i)
            .map(|p| p.curve.clone())
            .collect();
        // An entry whose curves all led beyond the loop adds nothing.
        if own.is_empty() {
            continue;
        }
        let normal_to = read_normal_to(ctx, &curve.normal_to)?;
        entries.push((
            names[i].clone(),
            read_runs(frame, own, curve.continuity, normal_to)?,
        ));
    }
    Ok(Some(entries))
}

/// A loop's guide curves read (mitcad#2526): each entry's sketch curves
/// as they are listed, not joined (each curve is a guide of its own), on
/// its sketch's plane; a curve feature's curve as one continuous curve
/// (mitcad#4714), refused in words where its pieces break; a guide has no
/// continuity.
fn read_guide<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    guide: &BoundaryCurveRef,
) -> Result<Read<K::Shape>, String> {
    if guide.feature.is_some() {
        return read(ctx, guide, Role::Guide);
    }
    let curves = guide
        .sketch_curves()
        .ok_or("a guide curve of a boundary loop is sketch curves or a curve feature's curve")?;
    let (frame, pieces) = curves.curves(ctx)?;
    if pieces.is_empty() {
        return Err("a guide curve of a boundary loop needs its curves".to_owned());
    }
    Ok(Read::Curves {
        chain: pieces,
        origin: frame.origin,
        normal: frame.normal(),
        continuity: PatchContinuity::G0,
        face: None,
        normal_to: None,
    })
}

/// The curves grouped into the runs they make, joined at their ends, in
/// the order of each run's first listed curve; a closed curve is a run by
/// itself.
fn runs(pieces: Vec<PathCurve>) -> Vec<Vec<PathCurve>> {
    // By the pieces' size wherever they lie (mitcad#3563).
    let tolerance = join_tolerance(&pieces);
    let ends: Vec<Option<([f64; 3], [f64; 3])>> =
        pieces.iter().map(|p| path::curve_ends(&p.curve)).collect();
    let near = |p: [f64; 3], q: [f64; 3]| distance(p, q) <= tolerance;
    let touch = |i: usize, j: usize| match (ends[i], ends[j]) {
        (Some((a, b)), Some((c, d))) => near(a, c) || near(a, d) || near(b, c) || near(b, d),
        _ => false,
    };
    let mut run_of: Vec<Option<usize>> = vec![None; pieces.len()];
    let mut count = 0;
    for first in 0..pieces.len() {
        if run_of[first].is_some() {
            continue;
        }
        run_of[first] = Some(count);
        let mut stack = vec![first];
        while let Some(i) = stack.pop() {
            for (j, run) in run_of.iter_mut().enumerate() {
                if run.is_none() && touch(i, j) {
                    *run = Some(count);
                    stack.push(j);
                }
            }
        }
        count += 1;
    }
    let mut runs: Vec<Vec<PathCurve>> = vec![Vec::new(); count];
    for (piece, run) in pieces.into_iter().zip(run_of) {
        runs[run.expect("each curve in a run")].push(piece);
    }
    runs
}

fn distance(p: [f64; 3], q: [f64; 3]) -> f64 {
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

/// The two ends of a chain of curves in order (each running along it,
/// [`path::chain`]); none for a closed chain.
fn chain_ends(chain: &[PathCurve]) -> Option<([f64; 3], [f64; 3])> {
    let (start, _) = path::curve_ends(&chain.first()?.curve)?;
    let (_, end) = path::curve_ends(&chain.last()?.curve)?;
    Some((start, end))
}

/// Takes the items in `order` (each index once).
fn reorder<T>(items: Vec<T>, order: &[usize]) -> Vec<T> {
    let mut slots: Vec<Option<T>> = items.into_iter().map(Some).collect();
    order
        .iter()
        .map(|&i| slots[i].take().expect("each item once"))
        .collect()
}

/// A boundary loop in the order its chains join (mitcad#2198): the chains
/// of sketch curves, which may be of several sketches (planar and 3D) and
/// listed in any order, joined end to end. Without chains of edges they
/// must close into one loop (refused in words otherwise, naming the sketch
/// whose curves end with nothing going on); with one chain of edges, chains
/// of curves that run as one open path from end to end are put in its
/// order before the edges, which close the loop. Anything else (a closed
/// chain, several chains of edges, chains that join no other way) is kept
/// as listed, for the kernel to join. `sketches` names each entry's sketch
/// (empty for edges).
fn loop_order<S>(read: Vec<Read<S>>, sketches: &[String]) -> Result<Vec<Read<S>>, String> {
    let mut chains: Vec<usize> = Vec::new();
    let mut ends: Vec<([f64; 3], [f64; 3])> = Vec::new();
    let mut edges: Vec<usize> = Vec::new();
    for (i, r) in read.iter().enumerate() {
        match r {
            Read::Curves { chain, .. } => match chain_ends(chain) {
                Some(e) => {
                    chains.push(i);
                    ends.push(e);
                }
                None => return Ok(read),
            },
            Read::Edges(..) => edges.push(i),
            Read::Point(_) => return Ok(read),
        }
    }
    if chains.is_empty() || edges.len() > 1 {
        return Ok(read);
    }
    // By the chains' size wherever they lie (mitcad#3563).
    let tolerance = join_tolerance_of(ends.iter().flat_map(|(a, b)| [*a, *b]));
    let near = |p: [f64; 3], q: [f64; 3]| distance(p, q) <= tolerance;
    let mut nodes: Vec<[f64; 3]> = Vec::new();
    let mut node_of = |p: [f64; 3]| -> usize {
        if let Some(n) = nodes.iter().position(|q| near(*q, p)) {
            return n;
        }
        nodes.push(p);
        nodes.len() - 1
    };
    let links: Vec<(usize, usize)> = ends
        .iter()
        .map(|(a, b)| (node_of(*a), node_of(*b)))
        .collect();
    let mut degree = vec![0usize; nodes.len()];
    for (a, b) in &links {
        degree[*a] += 1;
        degree[*b] += 1;
    }
    let point = |n: usize| {
        let p = nodes[n];
        format!("({:.6}, {:.6}, {:.6})", p[0], p[1], p[2])
    };
    let free: Vec<usize> = (0..nodes.len()).filter(|n| degree[*n] == 1).collect();
    if edges.is_empty() {
        if let Some(&n) = free.first() {
            let chain = links
                .iter()
                .position(|(a, b)| *a == n || *b == n)
                .expect("a free end is a chain's");
            // In words for a person, the sketch and the point for agents.
            return Err(crate::notice::said(
                "the boundary curves do not close into a loop: a curve ends with no curve going on",
                format!(
                    "the boundary curves do not close into a loop: the curves of {} end at {} with no curve going on",
                    sketches[chains[chain]],
                    point(n)
                ),
            ));
        }
        if let Some(n) = (0..nodes.len()).find(|n| degree[*n] > 2) {
            return Err(crate::notice::said(
                "the boundary curves do not make one loop: more than two of them meet at one point",
                format!(
                    "the boundary curves do not make one loop: more than two of them meet at {}",
                    point(n)
                ),
            ));
        }
    } else if free.len() != 2 || degree.iter().any(|d| *d > 2) {
        return Ok(read);
    }
    // Along the chains from the first one's start (a closed loop) or from
    // a free end (an open path the edges close).
    let mut node = free.first().copied().unwrap_or(links[0].0);
    let mut used = vec![false; links.len()];
    let mut order: Vec<usize> = Vec::new();
    while let Some(c) =
        (0..links.len()).find(|c| !used[*c] && (links[*c].0 == node || links[*c].1 == node))
    {
        used[c] = true;
        node = if links[c].0 == node {
            links[c].1
        } else {
            links[c].0
        };
        order.push(chains[c]);
    }
    if order.len() != chains.len() {
        if edges.is_empty() {
            return Err(
                "the boundary curves do not make one loop: they close into several".to_owned(),
            );
        }
        return Ok(read);
    }
    order.extend(edges);
    Ok(reorder(read, &order))
}

/// The openings of each read curve, as the kernel takes them.
fn openings_of<S>(read: &[Read<S>]) -> Vec<Vec<OpeningEdges<'_>>> {
    read.iter()
        .map(|r| match r {
            Read::Edges(chain, _) => chain.opening_edges(),
            _ => Vec::new(),
        })
        .collect()
}

fn curves_of<'a, S>(
    read: &'a [Read<S>],
    openings: &'a [Vec<OpeningEdges<'a>>],
) -> Vec<BoundaryCurve<'a, S>> {
    read.iter()
        .zip(openings)
        .map(|(r, openings)| match r {
            Read::Curves {
                chain,
                origin,
                normal,
                continuity,
                face,
                normal_to,
            } => BoundaryCurve::Curves {
                chain,
                origin: *origin,
                normal: *normal,
                continuity: *continuity,
                face: face.as_ref().map(|(body, face)| CurveFace { body, face }),
                normal_to: *normal_to,
            },
            Read::Edges(chain, continuity) => BoundaryCurve::Edges {
                edges: BodyEdges {
                    body: &chain.shape,
                    edges: &chain.edges,
                    openings,
                    face: chain.face.as_ref(),
                },
                continuity: *continuity,
            },
            Read::Point(point) => BoundaryCurve::Point(*point),
        })
        .collect()
}

/// A curve of a network as agents read it: `Sketch2 c4`, `Sketch2 c4 c5
/// and its chain`, `edges E{…} of F2.b0`, `the point (5, 5, 10)`, `the
/// curve of BlendCurve1` (mitcad#3909).
fn network_curve<K: Kernel>(ctx: &EvalContext<'_, K>, curve: &BoundaryCurveRef) -> String {
    if let Some([x, y, z]) = curve.point {
        return format!("the point ({x}, {y}, {z})");
    }
    if let Some(feature) = curve.feature {
        return format!("the curve of {}", ctx.feature_name(feature));
    }
    if let Some(body) = curve.body {
        if curve.edges.is_empty() {
            return format!("free edges of {body}");
        }
        let edges: Vec<String> = curve.edges.iter().map(ToString::to_string).collect();
        return format!("edges {} of {body}", edges.join(", "));
    }
    let sketch = curve
        .sketch
        .map(|s| ctx.feature_name(s))
        .unwrap_or_default();
    let curves: Vec<String> = curve.curves.iter().map(|c| c.curve_name()).collect();
    let chain = if curve.chain { " and its chain" } else { "" };
    format!("{sketch} {}{chain}", curves.join(" "))
}

/// The network's curves by number as the kernel's messages count them
/// (`curve one way 2`, `crossing curve 1`, from 1), with their sketches
/// and curves (mitcad#2333): `curves one way: 1 Sketch1 c1, 2 Sketch1 c2;
/// crossing curves: 1 Sketch2 c1, 2 Sketch3 c1`.
fn network_legend<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    u: &[BoundaryCurveRef],
    v: &[BoundaryCurveRef],
) -> String {
    let side = |curves: &[BoundaryCurveRef]| {
        curves
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{} {}", i + 1, network_curve(ctx, c)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!("curves one way: {}; crossing curves: {}", side(u), side(v))
}

/// Whether the kernel's failure has a detail for agents (the geometry
/// kernel's failures in words: a pair of the network's curves that does
/// not meet or curves no surface runs through, named by number).
fn names_network_curves(text: &str) -> bool {
    text.contains(crate::notice::PLACED_TAIL)
}

/// The kernel's failure `text` with the network's legend after its detail
/// (agents read which sketch's curve `curve one way 2` is); the message
/// and the places as they were.
fn with_legend(text: &str, legend: &str) -> String {
    let error = crate::notice::FeatureError::from_text(text);
    let detail = format!("{} ({legend})", error.agent_text());
    error.with_detail(detail).text()
}

impl<K: Kernel> Evaluate<K> for BoundarySurfaceDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // A network's failure names its curves by number (mitcad#2333).
        let legend = (!self.v.is_empty()).then(|| network_legend(ctx, &self.u, &self.v));
        let read_all = |ctx: &mut EvalContext<'_, K>, curves: &[BoundaryCurveRef]| {
            curves
                .iter()
                .map(|c| read(ctx, c, Role::Network))
                .collect::<Result<Vec<_>, _>>()
        };
        // The loop's chains, each with its sketch's name (for messages).
        let mut boundary = Vec::new();
        let mut sketches: Vec<String> = Vec::new();
        // Sketch curves cut at the joins that close them (mitcad#3212).
        if let Some(entries) = read_cut_loop(ctx, &self.boundary)? {
            for (name, read) in entries {
                for r in read {
                    boundary.push(r);
                    sketches.push(name.clone());
                }
            }
        } else {
            for curve in &self.boundary {
                // The sketch's name, or the curve feature's (mitcad#4714),
                // for the words that name where the loop does not close.
                let name = curve
                    .sketch
                    .or(curve.feature)
                    .map(|s| ctx.feature_name(s))
                    .unwrap_or_default();
                for r in read_loop(ctx, curve)? {
                    boundary.push(r);
                    sketches.push(name.clone());
                }
            }
        }
        let boundary = loop_order(boundary, &sketches)?;
        let u = read_all(ctx, &self.u)?;
        let v = read_all(ctx, &self.v)?;
        let guides = self
            .guides
            .iter()
            .map(|g| read_guide(ctx, g))
            .collect::<Result<Vec<_>, _>>()?;
        let (boundary_openings, u_openings, v_openings, guide_openings) = (
            openings_of(&boundary),
            openings_of(&u),
            openings_of(&v),
            openings_of(&guides),
        );
        let boundary = curves_of(&boundary, &boundary_openings);
        let u = curves_of(&u, &u_openings);
        let v = curves_of(&v, &v_openings);
        let guides = curves_of(&guides, &guide_openings);
        let spec = BoundarySpec {
            feature: ctx.uid,
            curves: if boundary.is_empty() {
                BoundaryCurves::Network { u: &u, v: &v }
            } else {
                BoundaryCurves::Loop {
                    boundary: &boundary,
                    guides: &guides,
                }
            },
        };
        let surface = ctx
            .kernel
            .boundary_surface(&spec)
            .map_err(kernel_error)
            .map_err(|text| match &legend {
                Some(legend) if names_network_curves(&text) => with_legend(&text, legend),
                _ => text,
            })?;
        let mut output = FeatureOutput {
            tool: Some(surface.clone()),
            ..FeatureOutput::default()
        };
        output
            .changes
            .push(BodyChange::Set(ctx.new_body(), surface));
        Ok(output)
    }
}
