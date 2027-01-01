// SPDX-License-Identifier: MIT
//! Sweep: profiles of a sketch swept along a path into a tool body that
//! becomes new bodies or joins, cuts or intersects bodies: perpendicular
//! or parallel orientation, twist and taper, a guide rail that turns and
//! scales the profile, guide surfaces whose normal turns it (mitcad#157),
//! partial extents and a fixed binormal (mitcad#397), an end scale and a
//! second guide rail (mitcad#464), rail points where the rails cross the
//! plane square to the path (mitcad#469).

use serde::{Deserialize, Serialize};

use super::base::touches_none;
use super::curve_loop::{self, ProfileCurves};
use super::effects::names_participants;
use super::extrude::{
    Operation, ProfileRef, apply_operation, check_participants, participant_bodies,
    profile_references, profile_regions,
};
use super::mapping::map_params;
use super::path::{self, CurvePath, SketchCurves};
use super::surface_sweeps::{self, SweptInput};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
    ToolUse, is_false,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sweeps::{
    PathCurve, ProfileScaling, RailPoint, SweepGuide, SweepOrientation, SweepSpec,
};
// Sweeps along guide surfaces (mitcad#157).
use super::face_refs::kernel_error;
use super::reference::FaceRef;
use crate::sweeps::GuideSurface;
use crate::topo::FaceName;
// Paths and guide surfaces on other components' bodies (mitcad#161).
use super::geom_ref::PathRef;
use crate::links::OccurrenceLink;
use std::collections::BTreeMap;
// Frenet and auxiliary frames (mitcad#539).
use crate::sweeps::PathFrame;
// Body faces as profiles (mitcad#543).
use crate::profile::SketchFrame;
use crate::sweeps::ProfileFace;
// Surface sweeps of fixed curves (mitcad#548).
use super::geom_ref::FixedCurve;
// Points as profiles (mitcad#4115).
use super::geom_ref::{GeomRef, Want};
// A path that ends along the profile (mitcad#7408).
use super::path_on_profile::{self, ProfileOutline};

/// How much of a path a sweep or a pipe covers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PathExtent<P = ParamId> {
    /// All of it, both ways from the profile (once round a closed path).
    Full,
    /// `fraction` of the path's length from the profile towards its end
    /// and `fraction2` of the length from the profile towards its start
    /// (`distanceOne` and `distanceTwo` in .f3d designs). Left out, `fraction2` is the
    /// whole part before the profile, or none on a closed path.
    Partial {
        fraction: P,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        fraction2: Option<P>,
    },
}

impl<P> PathExtent<P> {
    pub fn full() -> Self {
        Self::Full
    }

    pub fn is_full(&self) -> bool {
        matches!(self, Self::Full)
    }

    // Written by hand: an enum, its slots by kind (`extent.fraction`).
    pub(crate) fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<PathExtent<Q>, E> {
        Ok(match self {
            Self::Full => PathExtent::Full,
            Self::Partial {
                fraction,
                fraction2,
            } => PathExtent::Partial {
                fraction: f("extent.fraction", fraction)?,
                fraction2: fraction2
                    .as_ref()
                    .map(|v| f("extent.fraction2", v))
                    .transpose()?,
            },
        })
    }
}

impl PathExtent {
    /// The fractions of the path on each side of the profile.
    pub(crate) fn fractions<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        closed: bool,
    ) -> Result<(f64, f64), String> {
        let (one, two) = match self {
            Self::Full => (1.0, if closed { 0.0 } else { 1.0 }),
            Self::Partial {
                fraction,
                fraction2,
            } => (
                ctx.param(*fraction)?,
                match fraction2 {
                    Some(id) => ctx.param(*id)?,
                    None if closed => 0.0,
                    None => 1.0,
                },
            ),
        };
        check_fractions(one, two, closed)?;
        Ok((one, two))
    }

    pub(crate) fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if let Self::Partial {
            fraction,
            fraction2,
        } = self
        {
            for id in std::iter::once(fraction).chain(fraction2) {
                check_fraction(value(*id))?;
            }
        }
        Ok(())
    }
}

fn check_fraction(value: f64) -> Result<(), String> {
    if (0.0..=1.0).contains(&value) {
        Ok(())
    } else {
        Err(format!(
            "a fraction of the path must be between 0 and 1, got {value}"
        ))
    }
}

fn check_fractions(one: f64, two: f64, closed: bool) -> Result<(), String> {
    check_fraction(one)?;
    check_fraction(two)?;
    if one + two <= 0.0 {
        return Err("the sweep covers none of the path".to_owned());
    }
    if closed && one + two > 1.0 + 1e-9 {
        return Err(format!(
            "on a closed path the fractions add up to at most 1, got {}",
            one + two
        ));
    }
    Ok(())
}

/// Where a sweep's profile lies on its path (mitcad#795): the preview
/// reports it as `sweep_path`, and the Sweep panel shows Distance 2 (the
/// part before the profile) only for a profile past the start of an open
/// path.
///
/// A pipe's preview reports it too (mitcad#1448), its section at the
/// path's start, with `corners`: how many sharp corners the path has
/// (where its curves meet at an angle), so that the Pipe panel shows its
/// Corners choice only for such a path. A sweep leaves it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SweepPlace {
    pub closed: bool,
    pub profile_at: ProfileAt,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub corners: usize,
    /// (mitcad#4115) A point is a profile at the path's start or its end
    /// (as the path runs): the sweep covers the whole path on that side, so
    /// the Sweep panel hides that side's Distance.
    #[serde(default, skip_serializing_if = "is_false")]
    pub start_tip: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub end_tip: bool,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// The place of the profile along the path as it is swept (after `flip`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileAt {
    Start,
    End,
    /// Between the ends, or anywhere on a closed path.
    Inside,
}

/// Where the profile of plane `frame` whose middle is `center` lies on
/// `path`: at an end of an open path when that end lies in the profile's
/// plane (the end nearer to `center` when both do), otherwise inside. The
/// geometry starts the sweep where the path crosses the profile's plane;
/// this tells the ends from the rest without the kernel.
pub(crate) fn profile_place(
    path: &[PathCurve],
    frame: &SketchFrame,
    center: [f64; 3],
) -> SweepPlace {
    let closed = path::is_closed(path);
    let ends = match (path.first(), path.last()) {
        (Some(first), Some(last)) => path::curve_ends(&first.curve)
            .zip(path::curve_ends(&last.curve))
            .map(|((start, _), (_, end))| (start, end)),
        _ => None,
    };
    let normal = mitcad_vec3::unit(frame.normal());
    let (Some((start, end)), Some(normal), false) = (ends, normal, closed) else {
        return SweepPlace {
            closed,
            profile_at: ProfileAt::Inside,
            corners: 0,
            start_tip: false,
            end_tip: false,
        };
    };
    // By the path's size wherever it lies (mitcad#3563).
    let tolerance = mitcad_model_base::curves::join_tolerance(path);
    let on_plane = |p: [f64; 3]| {
        mitcad_vec3::dot(mitcad_vec3::sub(p, frame.origin), normal).abs() <= tolerance
    };
    let profile_at = match (on_plane(start), on_plane(end)) {
        (true, true)
            if mitcad_vec3::distance(end, center) < mitcad_vec3::distance(start, center) =>
        {
            ProfileAt::End
        }
        (true, _) => ProfileAt::Start,
        (false, true) => ProfileAt::End,
        (false, false) => ProfileAt::Inside,
    };
    SweepPlace {
        closed,
        profile_at,
        corners: 0,
        start_tip: false,
        end_tip: false,
    }
}

/// The middle of the profile regions' bounds, in model space.
fn regions_center(frame: &SketchFrame, regions: &[crate::profile::ProfileRegion]) -> [f64; 3] {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for region in regions {
        let (lo, hi) = region.bounds();
        min = [min[0].min(lo[0]), min[1].min(lo[1])];
        max = [max[0].max(hi[0]), max[1].max(hi[1])];
    }
    if !(min[0].is_finite() && max[0].is_finite() && min[1].is_finite() && max[1].is_finite()) {
        return frame.origin;
    }
    frame.point([(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0])
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepDef<P = ParamId> {
    /// Regions of one sketch, a set (see `extrude::selected_regions`); none
    /// for a surface sweep of curves only.
    #[serde(
        default,
        deserialize_with = "super::extrude::profile_set",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub profiles: Vec<ProfileRef>,
    pub path: CurvePath,
    #[serde(default, skip_serializing_if = "is_perpendicular")]
    pub orientation: SweepOrientation,
    /// The profile's turn about the path over the swept length.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub twist_angle: Option<P>,
    /// Widens (positive) or narrows the profile along the path.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub taper_angle: Option<P>,
    /// A curve that turns the profile towards it and sizes it; twist and
    /// taper are then ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide_rail: Option<CurvePath>,
    /// Faces the path lies on (mitcad#157): the profile turns with their
    /// normal; not with a guide rail, twist and taper are ignored.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guide_surfaces: Vec<FaceRef>,
    #[serde(default, skip_serializing_if = "is_scale")]
    pub profile_scaling: ProfileScaling,
    #[serde(
        default = "PathExtent::full",
        skip_serializing_if = "PathExtent::is_full"
    )]
    pub extent: PathExtent<P>,
    /// Runs the path the other way (`isDirectionFlipped` in .f3d designs).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    pub operation: Operation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<BodyUid>,
    /// Bodies of other components that the path's edges and the guide
    /// surfaces are on (mitcad#161), each with where it is seen (as a
    /// combine's `tool_links`): read in its component and moved into the
    /// sweep's coordinates by the placements at its point of the timeline.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub body_links: BTreeMap<BodyUid, OccurrenceLink>,
    /// A fixed binormal direction (mitcad#397): the profile keeps its
    /// angles to it along the path (a level profile along a sloped path
    /// stays level with the binormal up), as do a surface sweep's curves
    /// (mitcad#6994). Perpendicular orientation only, without a guide rail,
    /// guide surfaces, twist or taper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binormal: Option<[f64; 3]>,
    /// The profile's size at the ends of the swept part (mitcad#464): from
    /// 1 at the profile in proportion to the length run, about the path;
    /// unitless, 0.01 to 100. Not with a guide rail or guide surfaces.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub end_scale: Option<P>,
    /// A second guide rail beside `guide_rail` (mitcad#464): the profile
    /// moves with the first rail, turns with the line across to the second
    /// and is sized by its length (`profile_scaling`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide_rail2: Option<CurvePath>,
    /// A surface sweep (mitcad#455, `surface_sweeps.rs`): walls without
    /// caps, a new surface body.
    #[serde(default, skip_serializing_if = "is_false")]
    pub surface: bool,
    /// Sketch curves a surface sweep sweeps beside or instead of the
    /// profiles: open chains or closed loops, with the solid sweep's
    /// options (mitcad#6975) but no `frame`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curves: Option<SweptCurves>,
    /// Where the rails' points are (mitcad#469): `plane`, where a rail
    /// crosses the plane square to the path, or `fraction` (left out: the
    /// designs saved before the option keep it), at the same fraction of
    /// the rail's length. Only with a guide rail.
    #[serde(default, skip_serializing_if = "is_fraction")]
    pub rail_point: RailPoint,
    /// How the profile turns along the path instead of keeping its angle to
    /// it (mitcad#539): the path's Frenet frame, or towards a curve beside
    /// the path. Left out, the default. Perpendicular orientation only,
    /// without twist, taper, end scale, guide rails, guide surfaces, a fixed
    /// binormal or curves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<SweepFrame>,
    /// A planar face of a body as the profile instead of sketch regions
    /// (mitcad#543, as an extrusion's `profile_face`): its bounded area,
    /// holes kept, swept along the path, found by its topological name on
    /// every recompute. Perpendicular or parallel, with a frame or a fixed
    /// binormal; no `profiles`, `curves`, `surface`, twist, taper, end
    /// scale, guide rails or guide surfaces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_face: Option<FaceRef>,
    /// Fixed curves a surface sweep sweeps instead of a sketch's
    /// (mitcad#548): curves in model space that lie in no plane (an
    /// imported object's edges no sketch can hold), as a path's
    /// `fixed_curves`. Only a surface sweep, without profiles, sketch
    /// curves, a body face, twist, taper, guide rails, guide surfaces or a
    /// frame; it starts where the path meets the plane through the curves'
    /// first point square to the path's start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixed_curves: Vec<FixedCurve>,
    /// A profile of sketch curves of one sketch or several instead of
    /// profile regions (mitcad#3212, as an extrusion's `profile_curves`):
    /// a solid sweep takes the areas their closed loops bound, a surface
    /// sweep their loops and open chains (then as its `curves`: no
    /// `frame`). No `profiles`, `curves`,
    /// `profile_face` or `fixed_curves`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile_curves: Vec<ProfileCurves>,
    /// Points as profiles (mitcad#4115): a sketch point, a vertex, a
    /// construction point, the origin or a fixed point on an end of the
    /// open path within 0.01 mm, at most one at each end, beside profiles
    /// that are not points (`profiles`, `profile_curves` or `profile_face`:
    /// one area without holes). The sweep covers the whole path on the
    /// point's side of the profile (that side's fraction of `extent` is
    /// not used) and narrows to a sharp tip at the point, keeping the
    /// orientation, frame and twist. A solid sweep only, without taper, end
    /// scale, guide rails or guide surfaces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile_points: Vec<GeomRef>,
    /// The sketches, 3D sketches and curve features of other components
    /// the path, the guide rails and the auxiliary curve run along
    /// (mitcad#5438), each with the occurrence it was picked at (as a Curve
    /// on Face's `datum_links`): read in its component and moved into the
    /// sweep's coordinates by the placements at its point of the timeline.
    /// A linked sketch's `curves`, `profile_curves` and profiles without a
    /// link of their own lie where the link shows them too (mitcad#7076).
    /// Left out for curves of the sweep's own component.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub datum_links: BTreeMap<FeatureUid, OccurrenceLink>,
    /// Keep Appearances of a join (mitcad#5765, as an extrusion's,
    /// mitcad#5763): where the join merges several existing bodies into
    /// one, the faces of the bodies merged into it keep their looks. Left
    /// out or false: the joined body shows its own look alone; the other
    /// operations bring no other body's faces.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_appearances: bool,
    /// Round a whole closed path that closes at the profile, the sides in
    /// two faces each, cut where the path crosses the profile's plane
    /// again, as MitCad made them before 0.97 where the path's ends lie on
    /// either side of that plane by a rounding (mitcad#6896); the solid is
    /// the same. Set on the sweeps of a design saved then when it is read
    /// (`file/sweep_starts.rs`, mitcad#7741), so that its later features
    /// find the faces and edges they name; kept by an edit that leaves it
    /// out ([`SweepDef::settle_start`]). None or false: one face each, as
    /// for every new sweep. The file has it at its top level, not here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub older_start: Option<bool>,
}

/// The curves a surface sweep sweeps.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum SweptCurves {
    /// Curves of a planar or a 3D sketch.
    Sketch(SketchCurves),
    /// Curves Replace Component marked (mitcad#7068): their sketch had no
    /// counterpart on the replacement, so they are a path along an edge of
    /// its body that no edge is ([`PathRef::is_replaced`]). The sweep stays
    /// and fails until it is given other curves.
    Replaced(PathRef),
}

impl<'de> Deserialize<'de> for SweptCurves {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let value = serde_json::Value::deserialize(deserializer)?;
        if value.get("edges").is_none() {
            return serde_json::from_value(value)
                .map(Self::Sketch)
                .map_err(D::Error::custom);
        }
        let path = PathRef::from_value(value).map_err(D::Error::custom)?;
        if path.is_replaced() {
            Ok(Self::Replaced(path))
        } else {
            Err(D::Error::custom(
                "a surface sweep's curves are a sketch's, not a body's edges",
            ))
        }
    }
}

impl SweptCurves {
    fn add_references(&self, references: &mut References) {
        match self {
            Self::Sketch(curves) => curves.add_references(references),
            Self::Replaced(path) => path.add_to(references),
        }
    }
}

/// The error of curves on a sketch a replaced component had and its
/// replacement does not ([`SweptCurves::Replaced`]), in words.
const MISSING_CURVES: &str = "the curves it sweeps are on a sketch of a replaced component that the replacement does not have; give it other curves";

/// A sweep's frame along its path (mitcad#539; [`PathFrame`] in the
/// kernel's terms).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SweepFrame {
    /// The path's Frenet frame: the profile turns with the path's
    /// curvature.
    Frenet,
    /// Towards a curve beside the path (an auxiliary spine): the profile
    /// turns about the path as the direction from the path to the curve
    /// does, the curve's point at the same fraction of its length as the
    /// path's (`curvilinear`) or where it crosses the plane square to the
    /// path. The curve runs the way the path runs (both reversed by
    /// `flip`).
    Auxiliary {
        curve: CurvePath,
        #[serde(default, skip_serializing_if = "is_false")]
        curvilinear: bool,
    },
    /// About a constant binormal (any length but zero): the profile turns
    /// only about this direction, its frame's normal `binormal × tangent`
    /// (the pipe shell's constant binormal; FreeCAD's Binormal mode).
    ConstantBinormal { binormal: [f64; 3] },
}

fn is_fraction(point: &RailPoint) -> bool {
    *point == RailPoint::Fraction
}

fn is_perpendicular(orientation: &SweepOrientation) -> bool {
    *orientation == SweepOrientation::Perpendicular
}

fn is_scale(scaling: &ProfileScaling) -> bool {
    *scaling == ProfileScaling::Scale
}

impl<P> SweepDef<P> {
    pub const TYPE: &'static str = "sweep";
    pub const BASE_NAME: &'static str = "Sweep";

    map_params! {
        SweepDef {
            profiles: clone,
            path: clone,
            orientation: copy,
            twist_angle: option,
            taper_angle: option,
            guide_rail: clone,
            guide_surfaces: clone,
            profile_scaling: copy,
            extent: map,
            flip: copy,
            operation: copy,
            participants: clone,
            body_links: clone,
            binormal: copy,
            end_scale: option,
            guide_rail2: clone,
            surface: copy,
            curves: clone,
            rail_point: copy,
            frame: clone,
            profile_face: clone,
            fixed_curves: clone,
            profile_curves: clone,
            profile_points: clone,
            datum_links: clone,
            keep_appearances: copy,
            older_start: copy,
        }
    }

    /// Gives an edited sweep without `older_start` what the one it replaces
    /// (`before`) had (mitcad#7741): an edit of an older design's sweep
    /// keeps its faces. One added has none, and false is written as none.
    pub(crate) fn settle_start<Q>(&mut self, before: Option<&SweepDef<Q>>) {
        if self.older_start.is_none() {
            self.older_start = before.and_then(|b| b.older_start);
        }
        self.older_start = self.older_start.filter(|older| *older);
    }
}

impl SweepDef {
    /// The paths it runs along that may be another component's curves
    /// (mitcad#5438): the path, the guide rails and the auxiliary curve.
    fn curve_paths(&self) -> impl Iterator<Item = &CurvePath> {
        let auxiliary = match &self.frame {
            Some(SweepFrame::Auxiliary { curve, .. }) => Some(curve),
            _ => None,
        };
        std::iter::once(&self.path)
            .chain(&self.guide_rail)
            .chain(&self.guide_rail2)
            .chain(auxiliary)
    }

    /// The bodies a link may name: the path's and the guide surfaces'.
    fn linkable(&self, body: BodyUid) -> bool {
        matches!(&self.path, CurvePath::Path(PathRef::Edges { body: b, .. }) if *b == body)
            || matches!(&self.path, CurvePath::Joined(joined) if joined.has_body(body))
            || self.guide_surfaces.iter().any(|f| f.body == body)
            // A guide rail Replace Component found no match for, marked on
            // an edge no edge is (mitcad#7062).
            || self.curve_paths().any(|path| {
                matches!(path, CurvePath::Path(path @ PathRef::Edges { body: b, .. })
                    if *b == body && path.is_replaced())
            })
            // So are the curves of a surface sweep (mitcad#7068).
            || matches!(&self.curves, Some(SweptCurves::Replaced(PathRef::Edges { body: b, .. }))
                if *b == body)
    }

    /// A body the path or a guide surface is on: of the sweep's component,
    /// or of another one moved into its coordinates by its link.
    fn input_body<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        uid: BodyUid,
    ) -> Result<K::Shape, String> {
        // A mesh body has no edges or surfaces to sweep along (mitcad#399).
        let Some(link) = self.body_links.get(&uid) else {
            return ctx.surface_body(uid);
        };
        let (component, transform) = ctx.linked(link).map_err(|e| format!("body {uid}: {e}"))?;
        let shape = ctx.body_in(component, uid)?;
        ctx.require_surfaces(uid, &shape)?;
        ctx.kernel
            .transform_shape(&shape, &transform, None)
            .map_err(|e| format!("body {uid}: {e}"))
    }

    /// Points as profiles (mitcad#4115): beside a profile that is not a
    /// point, at most two, each once, of a solid sweep without guide rails
    /// or guide surfaces.
    fn check_profile_points(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.profiles.is_empty() && self.profile_curves.is_empty() && self.profile_face.is_none()
        {
            return Err(
                "a point can only be a profile beside a profile that is not a point".to_owned(),
            );
        }
        if self.surface || self.curves.is_some() || !self.fixed_curves.is_empty() {
            return Err("a surface sweep takes no points as profiles".to_owned());
        }
        if self.profile_points.len() > 2 {
            return Err(
                "a sweep takes at most two points as profiles, one at each end of the path"
                    .to_owned(),
            );
        }
        if self.guide_rail.is_some() || !self.guide_surfaces.is_empty() {
            return Err("a sweep to a point takes no guide rail or guide surfaces".to_owned());
        }
        for (i, point) in self.profile_points.iter().enumerate() {
            // Two points Replace Component marked are the same marker
            // (mitcad#7250).
            if !point.is_marked() && self.profile_points[..i].contains(point) {
                return Err("a point is selected twice as a profile".to_owned());
            }
            point.check(ctx, Want::Point)?;
        }
        Ok(())
    }

    /// The points that are profiles (mitcad#4115) at the start and the end
    /// of `path` as it is swept (after `flip`): each within [`TIP_REACH`] of
    /// an end of the open path, one at each end at most.
    fn point_tips<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        path: &[PathCurve],
    ) -> Result<[Option<[f64; 3]>; 2], String> {
        let mut tips = [None, None];
        if self.profile_points.is_empty() {
            return Ok(tips);
        }
        let ends = match (path.first(), path.last()) {
            (Some(first), Some(last)) if !path::is_closed(path) => path::curve_ends(&first.curve)
                .zip(path::curve_ends(&last.curve))
                .map(|((start, _), (_, end))| [start, end]),
            _ => None,
        };
        for point in &self.profile_points {
            let at = ctx.point(point)?;
            let Some(ends) = ends else {
                return Err(AT_AN_END.to_owned());
            };
            let gaps = ends.map(|end| mitcad_vec3::distance(at, end));
            let k = usize::from(gaps[1] < gaps[0]);
            if gaps[k] > TIP_REACH {
                return Err(AT_AN_END.to_owned());
            }
            if tips[k].is_some() {
                return Err("only one point can be a profile at each end of the path".to_owned());
            }
            tips[k] = Some(at);
        }
        Ok(tips)
    }
}

/// How far a point that is a profile may lie from its end of the path
/// (mitcad#4115), mm.
const TIP_REACH: f64 = 0.01;

/// A point as a profile anywhere but at an end of the path (mitcad#4115).
const AT_AN_END: &str = "a point can only be a profile at an end of the path";

impl FeatureInfo for SweepDef {
    fn references(&self) -> References {
        let mut references = References::default();
        profile_references(&self.profiles, &mut references);
        if let Some(curves) = &self.curves {
            curves.add_references(&mut references);
        }
        curve_loop::add_references(&self.profile_curves, &mut references);
        self.path.add_references(&mut references);
        if let Some(rail) = &self.guide_rail {
            rail.add_references(&mut references);
        }
        if let Some(rail) = &self.guide_rail2 {
            rail.add_references(&mut references);
        }
        for face in &self.guide_surfaces {
            face.add_references(&mut references);
        }
        if let Some(SweepFrame::Auxiliary { curve, .. }) = &self.frame {
            curve.add_references(&mut references);
        }
        // A body face as the profile (mitcad#543).
        if let Some(face) = &self.profile_face {
            face.add_references(&mut references);
        }
        // Points as profiles (mitcad#4115).
        for point in &self.profile_points {
            point.add_to(&mut references);
        }
        for body in &self.participants {
            references.body(*body);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        // Points as profiles (mitcad#4115), first: only points is no sweep.
        if !self.profile_points.is_empty() {
            self.check_profile_points(ctx)?;
        }
        if !self.fixed_curves.is_empty() {
            // Fixed curves (mitcad#548).
            if !self.surface
                || !self.profiles.is_empty()
                || self.curves.is_some()
                || self.profile_face.is_some()
                || !self.profile_curves.is_empty()
            {
                return Err(
                    "fixed curves are a surface sweep's alone: no profiles, sketch curves or body \
                     face"
                        .to_owned(),
                );
            }
            if !self.operation.makes_bodies() {
                return Err("a surface sweep is a new body or a new component".to_owned());
            }
            if self.guide_rail.is_some()
                || !self.guide_surfaces.is_empty()
                || self.twist_angle.is_some()
                || self.taper_angle.is_some()
                || self.frame.is_some()
            {
                return Err(
                    "a surface sweep of fixed curves takes no twist, taper, guide rail, guide \
                     surfaces or frame"
                        .to_owned(),
                );
            }
            for (i, curve) in self.fixed_curves.iter().enumerate() {
                curve
                    .check()
                    .map_err(|e| format!("fixed curve {}: {e}", i + 1))?;
            }
        } else if let Some(face) = &self.profile_face {
            // A body face as the profile (mitcad#543).
            if !self.profiles.is_empty()
                || self.curves.is_some()
                || self.surface
                || !self.profile_curves.is_empty()
            {
                return Err(
                    "a sweep of a body face takes no sketch profiles, curves or surface".to_owned(),
                );
            }
            if self.guide_rail.is_some()
                || self.guide_rail2.is_some()
                || !self.guide_surfaces.is_empty()
            {
                return Err(
                    "a sweep of a body face is not taken with guide rails or guide surfaces"
                        .to_owned(),
                );
            }
            face.check(ctx)?;
        } else if !self.profile_curves.is_empty() {
            // A profile of curves of one sketch or several (mitcad#3212),
            // alone.
            if !self.profiles.is_empty() || self.curves.is_some() {
                return Err(
                    "a profile of curves goes alone: no profiles or curves beside it".to_owned(),
                );
            }
            if self.surface && !self.operation.makes_bodies() {
                return Err("a surface sweep is a new body or a new component".to_owned());
            }
            curve_loop::check_profile_curves(ctx, &self.profile_curves)?;
        } else {
            let curves = match &self.curves {
                Some(SweptCurves::Sketch(curves)) => Some(SweptInput::Sketch(curves)),
                Some(SweptCurves::Replaced(path)) => Some(SweptInput::Replaced(path)),
                None => None,
            };
            surface_sweeps::check_inputs(
                ctx,
                self.surface,
                self.operation,
                &self.profiles,
                curves,
                "sweep",
                false,
            )?;
        }
        let swept_curves =
            self.curves.is_some() || (self.surface && !self.profile_curves.is_empty());
        check_participants(ctx, self.operation, &self.participants)?;
        match &self.path {
            // Taken by this path alone (mitcad#8169).
            CurvePath::Joined(joined) => joined.check(ctx),
            path => path.check(ctx),
        }
        .map_err(|e| format!("path: {e}"))?;
        if let Some(rail) = &self.guide_rail {
            rail.check(ctx).map_err(|e| format!("guide rail: {e}"))?;
        }
        // A second rail and an end scale (mitcad#464).
        if let Some(rail) = &self.guide_rail2 {
            if self.guide_rail.is_none() {
                return Err("a second guide rail needs a first one".to_owned());
            }
            rail.check(ctx)
                .map_err(|e| format!("second guide rail: {e}"))?;
        }
        // The rail point rule (mitcad#469).
        if self.rail_point != RailPoint::Fraction && self.guide_rail.is_none() {
            return Err("a rail point is only taken with a guide rail".to_owned());
        }
        if self.end_scale.is_some()
            && (self.guide_rail.is_some() || !self.guide_surfaces.is_empty())
        {
            return Err(
                "an end scale is not taken with a guide rail or guide surfaces: they size the profile"
                    .to_owned(),
            );
        }
        if !self.guide_surfaces.is_empty() {
            if self.guide_rail.is_some() {
                return Err("a sweep takes a guide rail or guide surfaces, not both".to_owned());
            }
            if self.orientation == SweepOrientation::Parallel {
                return Err("guide surfaces need the perpendicular orientation".to_owned());
            }
            for (i, face) in self.guide_surfaces.iter().enumerate() {
                if self.guide_surfaces[..i].contains(face) {
                    return Err(crate::notice::placed(
                        "a guide surface is selected twice",
                        crate::notice::NoticePlace::face(face.face.to_string()),
                        format!("guide surface {} is selected twice", face.face),
                    ));
                }
                face.check(ctx).map_err(|e| format!("guide surface: {e}"))?;
            }
        }
        if let Some(binormal) = self.binormal {
            check_binormal(binormal)?;
            if self.orientation == SweepOrientation::Parallel {
                return Err("a fixed binormal needs the perpendicular orientation".to_owned());
            }
            if self.guide_rail.is_some() || !self.guide_surfaces.is_empty() {
                return Err(
                    "a fixed binormal is not taken with a guide rail or guide surfaces".to_owned(),
                );
            }
        }
        // A Frenet or auxiliary frame (mitcad#539).
        if let Some(frame) = &self.frame {
            if self.orientation == SweepOrientation::Parallel {
                return Err("a sweep's frame needs the perpendicular orientation".to_owned());
            }
            if self.guide_rail.is_some()
                || !self.guide_surfaces.is_empty()
                || self.binormal.is_some()
                || swept_curves
            {
                return Err(
                    "a sweep's frame is not taken with a guide rail, guide surfaces, a fixed binormal or curves"
                        .to_owned(),
                );
            }
            if let SweepFrame::Auxiliary { curve, .. } = frame {
                curve
                    .check(ctx)
                    .map_err(|e| format!("auxiliary curve: {e}"))?;
            }
            if let SweepFrame::ConstantBinormal { binormal } = frame {
                check_binormal(*binormal)?;
            }
        }
        if let Some(body) = self.body_links.keys().find(|b| !self.linkable(**b)) {
            return Err(format!(
                "body {body} is linked but neither the path's nor a guide surface's"
            ));
        }
        path::check_path_links(&self.datum_links, self.curve_paths())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        self.extent.check_values(value)?;
        // A sweep to a point (mitcad#4115): the point sizes the profile.
        if !self.profile_points.is_empty()
            && (self.taper_angle.is_some_and(|v| value(v) != 0.0)
                || self.end_scale.is_some_and(|v| value(v) != 1.0))
        {
            return Err(
                "a sweep to a point takes no taper or end scale: the point sizes the profile"
                    .to_owned(),
            );
        }
        // A body face's sweep (mitcad#543) neither twists nor scales.
        if self.profile_face.is_some()
            && (self
                .twist_angle
                .into_iter()
                .chain(self.taper_angle)
                .any(|v| value(v) != 0.0)
                || self.end_scale.is_some_and(|v| value(v) != 1.0))
        {
            return Err(
                "a sweep of a body face is not taken with a twist, a taper or an end scale"
                    .to_owned(),
            );
        }
        if let Some(taper) = self.taper_angle {
            check_taper(value(taper))?;
        }
        if let Some(twist) = self.twist_angle
            && !value(twist).is_finite()
        {
            return Err("the twist angle must be a number".to_owned());
        }
        if self.binormal.is_some()
            && self
                .twist_angle
                .into_iter()
                .chain(self.taper_angle)
                .any(|v| value(v) != 0.0)
        {
            return Err("a fixed binormal is not taken with a twist or a taper".to_owned());
        }
        if let Some(scale) = self.end_scale {
            check_end_scale(value(scale))?;
            if self.binormal.is_some() && value(scale) != 1.0 {
                return Err("a fixed binormal is not taken with an end scale".to_owned());
            }
        }
        // A Frenet or auxiliary frame decides the profile's turn alone
        // (mitcad#539).
        if self.frame.is_some()
            && (self
                .twist_angle
                .into_iter()
                .chain(self.taper_angle)
                .any(|v| value(v) != 0.0)
                || self.end_scale.is_some_and(|v| value(v) != 1.0))
        {
            return Err(
                "a sweep's frame is not taken with a twist, a taper or an end scale".to_owned(),
            );
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn profiles(&self) -> &[ProfileRef] {
        &self.profiles
    }

    fn new_component(&self) -> bool {
        self.operation == Operation::NewComponent
    }

    fn tool_use(&self) -> Option<ToolUse> {
        Some(ToolUse {
            operation: self.operation,
            participants: self.participants.clone(),
        })
    }

    fn keeps_merged_appearances(&self) -> bool {
        self.keep_appearances && self.operation == Operation::Join
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::by_operation(self.operation, &self.participants)
    }

    fn stored(&self) -> bool {
        true
    }

    fn names_its_bodies(&self) -> bool {
        names_participants(self.operation, &self.participants)
    }
}

/// A fixed binormal (mitcad#397): finite, of some length; its unit vector.
pub(crate) fn check_binormal(binormal: [f64; 3]) -> Result<[f64; 3], String> {
    let length = binormal.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !length.is_finite() || length < 1e-12 {
        return Err(format!(
            "the binormal must be a direction of some length, got {binormal:?}"
        ));
    }
    Ok(binormal.map(|v| v / length))
}

/// A sweep's end scale (mitcad#464): 0.01 to 100.
fn check_end_scale(scale: f64) -> Result<(), String> {
    if (0.01..=100.0).contains(&scale) {
        Ok(())
    } else {
        Err(format!(
            "the sweep's end scale must be between 0.01 and 100, got {scale}"
        ))
    }
}

fn check_taper(taper: f64) -> Result<(), String> {
    if taper.is_finite() && taper.abs() < std::f64::consts::FRAC_PI_2 {
        Ok(())
    } else {
        Err(format!(
            "the taper angle must be less than 90 degrees either way, got {taper} rad"
        ))
    }
}

// A sweep along a 3D Equation Curve that comes closer to itself than its
// profile is wide around the path (mitcad#3590).

/// How far `point` (sketch coordinates) lies from the edges of `region`:
/// lines, circles and circular arcs exactly, ellipses along many short
/// chords; None for a region with a spline edge.
pub(super) fn edge_distance(
    region: &crate::profile::ProfileRegion,
    point: [f64; 2],
) -> Option<f64> {
    use crate::profile::SegmentGeometry;
    use std::f64::consts::TAU;
    let distance = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let to_line = |a: [f64; 2], b: [f64; 2]| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let size = d[0] * d[0] + d[1] * d[1];
        if size <= 0.0 {
            return distance(point, a);
        }
        let f = (((point[0] - a[0]) * d[0] + (point[1] - a[1]) * d[1]) / size).clamp(0.0, 1.0);
        distance(point, [a[0] + f * d[0], a[1] + f * d[1]])
    };
    // Counter-clockwise from `start`, as the segments run.
    let sweep = |start: f64, end: f64| {
        if end <= start {
            end + TAU - start
        } else {
            end - start
        }
    };
    let elliptic = |center: [f64; 2], a: f64, b: f64, rotation: f64, start: f64, run: f64| {
        const STEPS: u32 = 1024;
        let at = |t: f64| {
            let (x, y) = (a * t.cos(), b * t.sin());
            [
                center[0] + x * rotation.cos() - y * rotation.sin(),
                center[1] + x * rotation.sin() + y * rotation.cos(),
            ]
        };
        (0..STEPS)
            .map(|i| {
                let t0 = start + run * f64::from(i) / f64::from(STEPS);
                let t1 = start + run * f64::from(i + 1) / f64::from(STEPS);
                to_line(at(t0), at(t1))
            })
            .fold(f64::INFINITY, f64::min)
    };
    let mut least = f64::INFINITY;
    for segment in region.loops.iter().flat_map(|l| &l.segments) {
        let gap = match &segment.geometry {
            SegmentGeometry::Line { start, end } => to_line(*start, *end),
            SegmentGeometry::Circle { center, radius, .. } => {
                (distance(point, *center) - radius.abs()).abs()
            }
            SegmentGeometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                let angle = (point[1] - center[1]).atan2(point[0] - center[0]);
                let into = (angle - start_angle).rem_euclid(TAU);
                if into <= sweep(*start_angle, *end_angle) {
                    (distance(point, *center) - radius.abs()).abs()
                } else {
                    let end = |t: f64| [center[0] + radius * t.cos(), center[1] + radius * t.sin()];
                    distance(point, end(*start_angle)).min(distance(point, end(*end_angle)))
                }
            }
            SegmentGeometry::Ellipse {
                center,
                major_radius,
                minor_radius,
                rotation,
            } => elliptic(*center, *major_radius, *minor_radius, *rotation, 0.0, TAU),
            SegmentGeometry::EllipseArc {
                center,
                major_radius,
                minor_radius,
                rotation,
                start_angle,
                end_angle,
            } => elliptic(
                *center,
                *major_radius,
                *minor_radius,
                *rotation,
                *start_angle,
                sweep(*start_angle, *end_angle),
            ),
            SegmentGeometry::BSpline { .. } => return None,
        };
        least = least.min(gap);
    }
    least.is_finite().then_some(least)
}

/// Crossings of the profile's plane this near the profiles alike are
/// equally near (a micrometre), as the geometry kernel takes them.
const EQUALLY_NEAR: f64 = 1.0e-3;

/// How wide the profile is around the path where the sweep starts
/// (mitcad#3590), with the length along the path there: where the path
/// crosses the profile's plane as the geometry kernel chooses it (nearest
/// to the profiles, the first of crossings equally near), the diameter of
/// the largest circle about that point inside the region it lies in,
/// narrowed by the angle at which the path crosses the plane (the
/// profile's section square to the path is that much narrower). Every
/// copy of the profile along the path holds that circle about the path,
/// square to it, however it is turned about the path. None when the path
/// does not cross the plane inside a profile, or a profile has a spline
/// edge.
fn profile_width(
    path: &[PathCurve],
    frame: &SketchFrame,
    regions: &[crate::profile::ProfileRegion],
) -> Option<(f64, f64)> {
    use mitcad_vec3::{dot, sub, unit};
    let normal = unit(frame.normal())?;
    let crossings = path::plane_crossings(path, frame.origin, normal);
    let local = |p: [f64; 3]| {
        let d = sub(p, frame.origin);
        [dot(d, frame.x_axis), dot(d, frame.y_axis)]
    };
    // Each crossing's distance from the profiles (0 inside one), and how
    // far from its region's edges it lies inside.
    let mut gaps: Vec<(f64, Option<f64>)> = Vec::with_capacity(crossings.len());
    for crossing in &crossings {
        let at = local(crossing.point);
        let mut outside = f64::INFINITY;
        let mut inside = None;
        for region in regions {
            let edge = edge_distance(region, at)?;
            if region.contains(at) {
                inside = Some(inside.map_or(edge, |e: f64| e.max(edge)));
            } else {
                outside = outside.min(edge);
            }
        }
        gaps.push(match inside {
            Some(edge) => (0.0, Some(edge)),
            None => (outside, None),
        });
    }
    let least = gaps.iter().map(|g| g.0).fold(f64::INFINITY, f64::min);
    let k = gaps.iter().position(|g| g.0 <= least + EQUALLY_NEAR)?;
    let inside = gaps[k].1?;
    let width = 2.0 * inside * dot(crossings[k].direction, normal).abs();
    (width > 0.0 && width.is_finite()).then_some((width, crossings[k].at))
}

/// (mitcad#3590) A solid sweep along a 3D Equation Curve (the curve, a
/// Move's moved copy of it or a sketch curve projected from either,
/// `sources` in the order of `path`, [`path::equation_sources`]) that
/// comes closer to itself than its profile is wide around the path
/// ([`profile_width`]), away from where it runs, without crossing:
/// refused in words before the geometry kernel is asked, as the sweep
/// would pass through itself there; the two nearest points are the
/// places, the numbers are sizes. Only where every copy of the profile
/// holds that width: the caller checks a perpendicular sweep without a
/// guide rail, a narrowing taper or an end scale below 1 (twists and
/// guide surfaces turn the profile about the path, which keeps the
/// circle). `extents`: the swept part's fractions, None along the whole
/// path; only that part counts ([`path::swept_part`]). Any other path
/// too (mitcad#5639): its pieces against each other and each against
/// itself ([`super::path_meets::near_pass`], [`refuse_path_near_pass`]);
/// `chained`: Chain Selection added curves to the picked ones
/// ([`path::chain_added`]).
fn refuse_near_pass<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    path: &[PathCurve],
    sources: &[Option<path::EquationSource>],
    frame: &SketchFrame,
    regions: &[crate::profile::ProfileRegion],
    extents: Option<(f64, f64)>,
    chained: bool,
) -> Result<(), String> {
    use super::pipe::mm;
    let Some((width, at)) = profile_width(path, frame, regions) else {
        return Ok(());
    };
    let part = extents.map(|(extent1, extent2)| {
        let length: f64 = path::piece_lengths(path).iter().sum();
        path::swept_part(length, path::is_closed(path), at, extent1, extent2)
    });
    let found = if sources.iter().all(Option::is_none) {
        None
    } else {
        path::near_pass(path, sources, width, part)
    };
    let Some((near, source)) = found else {
        return refuse_path_near_pass(path, sources, width, part, chained);
    };
    let said = format!(
        "the path comes within {} mm of itself, closer than the profile's {} mm width around \
         the path, so the sweep would pass through itself there; keep the parts of the curve \
         further apart or make the profile narrower around the path",
        mm(near.gap),
        mm(width)
    );
    let point = |p: [f64; 3]| format!("({}, {}, {})", mm(p[0]), mm(p[1]), mm(p[2]));
    let detail = format!(
        "{said} ({} ({}) comes that close at {} and {})",
        ctx.feature_name(source.feature),
        source.feature,
        point(near.near[0]),
        point(near.near[1])
    );
    Err(crate::notice::FeatureError::new(said)
        .with_detail(detail)
        .with_places(near.near.map(crate::notice::NoticePlace::point))
        .text())
}

/// (mitcad#5639) [`refuse_near_pass`] for any path: where the swept
/// `part` of `path` comes closer to itself than the profile's `width`
/// around it, across its pieces or along one of them
/// ([`super::path_meets::near_pass`]; a 3D Equation Curve's piece against
/// itself is the curve's own check, a helix's turns are not checked).
/// Refused in words with the two nearest points as the places; a path
/// whose Chain Selection added curves (`chained`) says so.
fn refuse_path_near_pass(
    path: &[PathCurve],
    sources: &[Option<path::EquationSource>],
    width: f64,
    part: Option<path::SweptPart>,
    chained: bool,
) -> Result<(), String> {
    use super::path_meets::{Checked, near_pass};
    use super::pipe::mm;
    let Some(passing) = near_pass(path, &Checked::new(path, sources), width, part) else {
        return Ok(());
    };
    let near = passing.near;
    let said = if chained {
        format!(
            "the path comes within {} mm of itself, closer than the profile's {} mm width \
             around the path, so the sweep would pass through itself there: Chain Selection \
             also took the curves joined to the picked ones; turn it off to sweep along the \
             picked curves alone",
            mm(near.gap),
            mm(width)
        )
    } else {
        format!(
            "the path comes within {} mm of itself, closer than the profile's {} mm width \
             around the path, so the sweep would pass through itself there; keep the parts of \
             the path further apart or make the profile narrower around the path",
            mm(near.gap),
            mm(width)
        )
    };
    let point = |p: [f64; 3]| format!("({}, {}, {})", mm(p[0]), mm(p[1]), mm(p[2]));
    let detail = format!(
        "{said} ({} come that close at {} and {})",
        path::piece_names(path, passing.pieces),
        point(near.near[0]),
        point(near.near[1])
    );
    Err(crate::notice::FeatureError::new(said)
        .with_detail(detail)
        .with_places(near.near.map(crate::notice::NoticePlace::point))
        .text())
}

impl<K: Kernel> Evaluate<K> for SweepDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let curves = match &self.curves {
            Some(SweptCurves::Replaced(_)) => return Err(MISSING_CURVES.to_owned()),
            Some(SweptCurves::Sketch(curves)) => Some(curves),
            None => None,
        };
        // A body face as the profile (mitcad#543): found on its body now;
        // the kernel takes the face's plane for the profile's.
        let face_profile: Option<(K::Shape, FaceName)> = match &self.profile_face {
            Some(face) => {
                let body = ctx.surface_body(face.body)?;
                let found = ctx.face_on(face.body, &body, &face.face)?;
                Some((body, found))
            }
            None => None,
        };
        let fixed = !self.fixed_curves.is_empty();
        // Curves of other components (mitcad#5438), by their links: the
        // swept ones too (mitcad#7076).
        path::take_path_links(ctx, &self.datum_links);
        // A surface sweep of a profile of curves (mitcad#3212): its loops
        // and open chains, where they lie.
        let mut curve_chains = None;
        let (mut frame, regions) = if face_profile.is_some() || fixed {
            (SketchFrame::XY, Vec::new())
        } else {
            let (sketch, regions) = match (curves, self.profiles.is_empty()) {
                _ if !self.profile_curves.is_empty() && self.surface => {
                    let assembled = curve_loop::assemble(ctx, &self.profile_curves)?;
                    curve_chains = Some(assembled.chains()?);
                    (assembled.output.clone(), Vec::new())
                }
                _ if !self.profile_curves.is_empty() => {
                    curve_loop::profile_regions(ctx, &self.profile_curves)?
                }
                (Some(curves), true) => (ctx.sketch_in_place(curves.sketch)?, Vec::new()),
                _ => profile_regions(ctx, &self.profiles)?,
            };
            (sketch.frame, regions)
        };
        // A surface sweep's curves (mitcad#455).
        let mut chains = match (curves, self.surface) {
            (Some(curves), true) => Some(surface_sweeps::chains(ctx, curves, &frame)?),
            _ => None,
        };
        if let Some(pieces) = curve_chains {
            chains = Some(path::wall_chains(pieces.concat(), &frame)?);
        }
        let participants = participant_bodies(ctx, self.operation, &self.participants)?;
        let mut path = match &self.path {
            CurvePath::Path(PathRef::Edges {
                body,
                edges,
                openings,
            }) if self.body_links.contains_key(body) => {
                let shape = self.input_body(ctx, *body)?;
                path::resolve_edges_on(ctx, *body, &shape, edges, openings)
            }
            // Connected curves of several sources (mitcad#8169).
            CurvePath::Joined(joined) => {
                joined.resolve(ctx, &mut |ctx, body| self.input_body(ctx, body))
            }
            path => path.resolve_linked(ctx),
        }
        .map_err(|e| format!("path: {e}"))?;
        // (mitcad#7408) Curves Chain Selection added that end the path
        // along the profile, in its plane, are no part of it.
        if path::chain_added(&self.path, &path)
            && let Some(outline) = ProfileOutline::of(
                ctx.kernel,
                &frame,
                &regions,
                chains.as_deref(),
                face_profile.as_ref(),
            )
        {
            path = path_on_profile::without_curves_on_profile(ctx, &self.path, path, &outline)
                .map_err(|e| format!("path: {e}"))?;
        }
        // A 3D Equation Curve that crosses itself (mitcad#3513).
        path::refuse_crossing(ctx, &self.path, &path, path::CrossingUse::SweepPath)?;
        // The 3D Equation Curves of its pieces (mitcad#3590), run the way
        // the sweep runs.
        let mut sources = path::equation_sources(ctx, &self.path, &path);
        if self.flip {
            path = path::reversed_path(path);
            sources.reverse();
        }
        // Points as profiles at the path's ends as it runs (mitcad#4115).
        let tips = self.point_tips(ctx, &path)?;
        // Where the profile lies on the path, for the panel (mitcad#795).
        if face_profile.is_none() && !fixed && !regions.is_empty() {
            let center = regions_center(&frame, &regions);
            let mut place = profile_place(&path, &frame, center);
            place.start_tip = tips[0].is_some();
            place.end_tip = tips[1].is_some();
            ctx.sweep_place = Some(place);
            // (mitcad#4115) The point at the end where the profile is
            // would leave nothing to narrow to it.
            if (place.profile_at == ProfileAt::Start && place.start_tip)
                || (place.profile_at == ProfileAt::End && place.end_tip)
            {
                return Err(
                    "a point can only be a profile at the end of the path away from the profile"
                        .to_owned(),
                );
            }
        }
        if tips.iter().any(Option::is_some) && regions.iter().any(|region| region.loops.len() > 1) {
            return Err("a sweep to a point takes a profile without holes".to_owned());
        }
        // Fixed curves (mitcad#548): their chains, from the plane square to
        // the path at its start through their first point.
        if fixed {
            let pieces: Vec<PathCurve> = self
                .fixed_curves
                .iter()
                .enumerate()
                .map(|(i, c)| PathCurve {
                    name: format!("fixed{}", i + 1),
                    curve: c.curve(),
                })
                .collect();
            frame = path::plane_at_start(&path, &pieces)?;
            chains = Some(path::wall_chains(pieces, &frame)?);
        }
        let (mut extent1, mut extent2) = self.extent.fractions(ctx, path::is_closed(&path))?;
        // A point's side of the profile is swept whole (mitcad#4115).
        if tips[0].is_some() {
            extent2 = 1.0;
        }
        if tips[1].is_some() {
            extent1 = 1.0;
        }
        let rail: Option<Vec<PathCurve>> = match &self.guide_rail {
            Some(rail) => Some(
                rail.resolve_linked(ctx)
                    .map_err(|e| format!("guide rail: {e}"))?,
            ),
            None => None,
        };
        let rail2: Option<Vec<PathCurve>> = match &self.guide_rail2 {
            Some(rail) => Some(
                rail.resolve_linked(ctx)
                    .map_err(|e| format!("second guide rail: {e}"))?,
            ),
            None => None,
        };
        // An auxiliary curve (mitcad#539), run the way the path runs.
        let auxiliary: Option<Vec<PathCurve>> = match &self.frame {
            Some(SweepFrame::Auxiliary { curve, .. }) => {
                let curve = curve
                    .resolve_linked(ctx)
                    .map_err(|e| format!("auxiliary curve: {e}"))?;
                Some(if self.flip {
                    path::reversed_path(curve)
                } else {
                    curve
                })
            }
            _ => None,
        };
        // The guide surfaces' bodies, each face checked.
        let mut surfaces: Vec<(K::Shape, FaceName)> = Vec::new();
        for face in &self.guide_surfaces {
            let shape = self.input_body(ctx, face.body)?;
            let found = ctx.face_on(face.body, &shape, &face.face)?;
            surfaces.push((shape, found));
        }
        // A guide rail or guide surfaces override twist and taper.
        let (mut twist, mut taper, mut end_scale) = (0.0, 0.0, 1.0);
        if rail.is_none() && surfaces.is_empty() {
            if let Some(id) = self.twist_angle {
                twist = ctx.param(id)?;
            }
            if let Some(id) = self.taper_angle {
                taper = ctx.param(id)?;
                check_taper(taper)?;
            }
            if let Some(id) = self.end_scale {
                end_scale = ctx.param(id)?;
                check_end_scale(end_scale)?;
            }
        }
        // (mitcad#3590) A path that comes closer to itself than the profile
        // is wide around it: where every copy of the profile holds that
        // width about the path (a solid sweep of sketch regions,
        // perpendicular, no guide rail, nothing that narrows it).
        if !self.surface
            && face_profile.is_none()
            && !fixed
            && chains.is_none()
            && !regions.is_empty()
            && self.orientation == SweepOrientation::Perpendicular
            && rail.is_none()
            && taper >= 0.0
            && end_scale >= 1.0
            && tips.iter().all(Option::is_none)
        {
            let extents = (!self.extent.is_full()).then_some((extent1, extent2));
            let chained = path::chain_added(&self.path, &path);
            refuse_near_pass(ctx, &path, &sources, &frame, &regions, extents, chained)?;
        }
        let spec = SweepSpec {
            feature: ctx.uid,
            frame,
            regions: &regions,
            path: &path,
            extent1,
            extent2,
            orientation: self.orientation,
            twist,
            taper,
            guide: rail.as_deref().map(|rail| SweepGuide {
                rail,
                scaling: self.profile_scaling,
                rail2: rail2.as_deref(),
                point: self.rail_point,
            }),
            binormal: self.binormal.map(check_binormal).transpose()?,
            end_scale,
            path_frame: match &self.frame {
                None => None,
                Some(SweepFrame::Frenet) => Some(PathFrame::Frenet),
                Some(SweepFrame::Auxiliary { curvilinear, .. }) => Some(PathFrame::Auxiliary {
                    curve: auxiliary.as_deref().unwrap_or(&[]),
                    curvilinear: *curvilinear,
                }),
                Some(SweepFrame::ConstantBinormal { binormal }) => {
                    Some(PathFrame::ConstantBinormal(check_binormal(*binormal)?))
                }
            },
            tips,
            older_start: self.older_start == Some(true),
        };
        let kernel_sweep = |ctx: &mut EvalContext<'_, K>, spec: &SweepSpec<'_>| {
            if let (Some((body, face)), Some(stored)) = (&face_profile, &self.profile_face) {
                let profile = ProfileFace {
                    body,
                    face,
                    key: &stored.face,
                };
                ctx.kernel.face_sweep(spec, &profile).map_err(kernel_error)
            } else if surfaces.is_empty() {
                ctx.kernel.sweep(spec).map_err(|e| e.to_string())
            } else {
                let guide: Vec<GuideSurface<'_, K::Shape>> = surfaces
                    .iter()
                    .map(|(body, face)| GuideSurface { body, face })
                    .collect();
                ctx.kernel.surface_sweep(spec, &guide).map_err(kernel_error)
            }
        };
        // (mitcad#6957) A refusal that the profile reaches the center of a
        // bend of the path names the path's curve.
        // (mitcad#7054) One kept although it passes through itself warns.
        let bend_told = |ctx: &EvalContext<'_, K>, error: String| {
            if path::reaches_a_bend(&error) {
                path::bend_named(&error, &self.path.curve_in_words(ctx))
            } else {
                error
            }
        };
        let solid =
            |ctx: &mut EvalContext<'_, K>, spec: &SweepSpec<'_>| -> Result<K::Shape, String> {
                let tool = kernel_sweep(ctx, spec).map_err(|error| bend_told(ctx, error))?;
                // (mitcad#1697) A profile that passes through itself along
                // the path is built in pieces fused into one solid: a note.
                if ctx
                    .kernel
                    .infos(&tool)
                    .iter()
                    .any(|info| info == crate::sweeps::FOLDS_RESOLVED)
                {
                    ctx.inform(crate::sweeps::FOLDS_RESOLVED);
                }
                self.path.warn_folds(ctx, &tool);
                Ok(tool)
            };
        if self.surface {
            // The profiles' walls (the solid sweep without its caps), then
            // the curves' (mitcad#455).
            let mut sheets = Vec::new();
            if !regions.is_empty() {
                let tool = solid(ctx, &spec)?;
                sheets.push(surface_sweeps::walls(ctx, &tool)?);
            }
            if let Some(chains) = &chains {
                // With the sweep's rails, guide surfaces, twist and taper
                // too (mitcad#6975).
                let spec = SweepSpec {
                    regions: &[],
                    ..spec
                };
                let guide: Vec<GuideSurface<'_, K::Shape>> = surfaces
                    .iter()
                    .map(|(body, face)| GuideSurface { body, face })
                    .collect();
                let sheet = ctx
                    .kernel
                    .sweep_sheet(&spec, chains, &guide)
                    .map_err(|e| bend_told(ctx, e.to_string()))?;
                // (mitcad#7065) Closed curves sweep the walls of a solid.
                self.path.warn_folds(ctx, &sheet);
                sheets.push(sheet);
            }
            return surface_sweeps::output(ctx, sheets);
        }
        if self.operation != Operation::Join {
            let tool = solid(ctx, &spec)?;
            return apply_operation(ctx, self.operation, participants, tool, "sweep");
        }
        // (mitcad#7408) A Join that is not built or touches no body says why
        // where the path or the nearest body tells it.
        let kernel = ctx.kernel;
        let outline = || ProfileOutline::of(kernel, &frame, &regions, None, face_profile.as_ref());
        let tool = solid(ctx, &spec).map_err(|error| {
            path_on_profile::not_built(error, &self.path, &path, outline().as_ref())
        })?;
        let bodies = participants.clone();
        apply_operation(ctx, self.operation, participants, tool.clone(), "sweep").map_err(|error| {
            if error != touches_none("sweep") {
                return error;
            }
            let outline = outline();
            path_on_profile::untouched(
                kernel,
                error,
                &self.path,
                &path,
                outline.as_ref(),
                &tool,
                &bodies,
            )
        })
    }
}

/// The geometry's refusals of a sweep and a pipe that are not built, and of a
/// loft along a center line that is not built where a section reaches the
/// center of a bend of it (mitcad#6957; `bend_reach.cpp`'s `bend_refusal`,
/// the curve named by [`path::bend_named`], and OCCT's failure that says no
/// reason,
/// `spine.hpp`'s `kNotSwept`), of a helix too long for its profile
/// (mitcad#7887) and of a path with too many turns for it (mitcad#7890),
/// listed here as whole messages with the lengths
/// and the curve as their values, so that each is a template of the model's
/// messages, as Revolve's [`super::revolve::GEOMETRY_REFUSALS`]. A test
/// checks that the geometry still says them.
pub const GEOMETRY_REFUSALS: [&str; 9] = [
    "the sweep could not be built: the profile reaches {}\u{a0}mm towards the center of a bend of the path with radius {}\u{a0}mm, at {}",
    "the pipe could not be built: its section reaches {}\u{a0}mm towards the center of a bend of the path with radius {}\u{a0}mm, at {}",
    "the profile could not be swept along the path",
    "the profile could not be swept to the point along the path",
    "the sweep passes through itself along its path and could not be built in pieces there",
    "the loft could not be built: a section reaches {}\u{a0}mm towards the center of a bend of the path with radius {}\u{a0}mm",
    "the loft passes through itself along its center line",
    "the helix is too long for this profile: use fewer revolutions",
    "the path has too many turns for this profile: shorten the path or give it fewer turns",
];

/// What the geometry notes about a sweep, and about a loft along a center
/// line, kept as a valid solid of positive volume although its profile reaches
/// past the center of a bend (mitcad#7054; `bend_reach.cpp`'s `keep_folded`,
/// the sweep's curve named by `CurvePath::warn_folds`), in the words of
/// [`GEOMETRY_REFUSALS`], as whole messages for the same reason. Where a sweep
/// passes through itself without such a bend, its note is the refusal's own
/// sentence.
pub const GEOMETRY_NOTES: [&str; 2] = [
    "the sweep passes through itself: the profile reaches {}\u{a0}mm towards the center of a bend of the path with radius {}\u{a0}mm, at {}",
    "the loft passes through itself: a section reaches {}\u{a0}mm towards the center of a bend of the path with radius {}\u{a0}mm",
];

#[cfg(test)]
mod tests {
    use super::GEOMETRY_REFUSALS;
    use super::path::bend_of_path;

    /// The notes listed are the geometry's words (mitcad#7054).
    #[test]
    fn the_listed_notes_are_the_geometrys() {
        let length = "{}\u{a0}mm";
        crate::test_support::assert_geometry_words(
            include_str!("../../../../geometry/src/bend_reach.cpp"),
            &super::GEOMETRY_NOTES,
            &[
                &[
                    "the sweep",
                    " passes through itself: ",
                    "the profile",
                    " reaches ",
                    length,
                    bend_of_path(),
                    length,
                    ", at {}",
                ],
                &[
                    "the loft",
                    " passes through itself: ",
                    "a section",
                    " reaches ",
                    length,
                    bend_of_path(),
                    length,
                ],
            ],
            &[
                "the sweep",
                "the profile",
                "the loft",
                "a section",
                length,
                ", at {}",
            ],
        );
    }

    /// The refusals listed are the geometry's words (mitcad#6957).
    #[test]
    fn the_listed_refusals_are_the_geometrys() {
        let bends = include_str!("../../../../geometry/src/bend_reach.cpp");
        let folds = include_str!("../../../../geometry/src/pipe_folds.hpp");
        let sweeps = include_str!("../../../../geometry/src/path_sweep.cpp");
        let spine = include_str!("../../../../geometry/src/spine.hpp");
        let lofts = include_str!("../../../../geometry/src/loft.cpp");
        let of_path = bend_of_path();
        for words in [" could not be built: ", " reaches ", of_path] {
            assert!(
                bends.contains(&format!("\"{words}\"")),
                "bend_reach.cpp no longer says \"{words}\""
            );
        }
        for (source, words) in [
            (folds, "the sweep"),
            (folds, "the profile"),
            (sweeps, "the pipe"),
            (sweeps, "its section"),
            (spine, GEOMETRY_REFUSALS[2]),
            (sweeps, GEOMETRY_REFUSALS[3]),
            (spine, GEOMETRY_REFUSALS[7]),
            (spine, GEOMETRY_REFUSALS[8]),
            (lofts, "the loft"),
            (lofts, "a section"),
            (
                bends,
                " passes through itself along its path and could not be built in pieces there",
            ),
            (bends, GEOMETRY_REFUSALS[6]),
        ] {
            assert!(
                source.contains(&format!("\"{words}\"")),
                "the geometry no longer says \"{words}\""
            );
        }
        assert!(GEOMETRY_REFUSALS[4].starts_with("the sweep passes through itself along its path"));
        assert_eq!(
            GEOMETRY_REFUSALS[5],
            format!(
                "the loft could not be built: a section reaches {{}}\u{a0}mm{of_path}{{}}\u{a0}mm"
            )
        );
        for (refusal, what, profile) in [
            (GEOMETRY_REFUSALS[0], "the sweep", "the profile"),
            (GEOMETRY_REFUSALS[1], "the pipe", "its section"),
        ] {
            assert_eq!(
                refusal,
                format!(
                    "{what} could not be built: {profile} reaches {{}}\u{a0}mm{of_path}{{}}\u{a0}mm, at {{}}"
                )
            );
        }
    }
}
