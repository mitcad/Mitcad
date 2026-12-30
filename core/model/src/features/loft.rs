// SPDX-License-Identifier: MIT
//! Loft: a solid through two or more sections (sketch regions, faces of
//! bodies, and points at the ends) in order, smooth or ruled, open or
//! closed, optionally along a centre line or through rails, with end
//! conditions at the first and the last section and the operations of an
//! extrusion. End conditions and rails need an open, smooth loft; with a
//! centre line, end conditions fail as unsupported. A surface loft is the
//! side faces only, a sheet body of its own. Two sketch profiles of one
//! hole each make a hollow loft (mitcad#3207): the opening through it the
//! holes lofted, free ends, no rails or center line. Holes that cannot make
//! one (beside a filled profile, a face or a point, two holes in a profile,
//! a surface loft) are left out with a warning (mitcad#5245): each profile
//! lofts its outer outline.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::curve_loop::{self, ProfileCurves};
use super::effects::names_participants;
use super::extrude::ProfileRef;
use super::extrude::{
    Operation, apply_operation, check_participants, participant_bodies, profile_regions,
};
use super::geom_ref::{GeomRef, Want};
use super::path::{CrossingUse, CurvePath, SketchCurves, refuse_crossing};
// Free edges of surface bodies as a section (mitcad#2395).
use super::sheet_edges::{self, OpeningEdgesRef};
use super::surface_sweeps;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo,
    FeatureOutput, References, ToolUse, UNSUPPORTED, is_false,
};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::profile::ProfileRegion;
use crate::sweeps::{LoftEnd, LoftEndKind, LoftFace, LoftSection, LoftSpec, PathCurve};
use crate::topo::{EdgeName, FaceName, RegionKey};
// The face of a curved face's sketch (mitcad#2345).
use super::sketch::SketchPlane;
// Frames along a centre line (mitcad#543).
use super::sweep::SweepFrame;
use crate::sweeps::PathFrame;
// The parallel orientation along a centre line (mitcad#547).
use crate::sweeps::SweepOrientation;

/// A section of a loft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum LoftSectionDef {
    /// A region of a sketch; its holes make a hollow loft (mitcad#3207):
    /// two such regions, one hole in each; otherwise they are left out with
    /// a warning and the region lofts its outer outline (mitcad#5245).
    Profile {
        sketch: FeatureUid,
        region: RegionKey,
        /// The occurrence the region was picked at, for a sketch of
        /// another component (mitcad#3553), as [`ProfileRef::link`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<OccurrenceLink>,
    },
    /// A face of a body (its outer boundary).
    Face { body: BodyUid, face: FaceName },
    /// A point at the start or the end: the origin, a construction point, a
    /// vertex, a sketch point (`{"sketch": "F3", "point": "p5"}`) or a
    /// fixed point. Beside profiles and faces, or in a surface loft beside
    /// curves and chains of edges (mitcad#4290).
    Point { point: GeomRef },
    /// Curves of a sketch making one chain, open or closed (mitcad#455):
    /// only in a surface loft whose sections are all curves, or points as
    /// its first or last section (mitcad#4290). Rails guide closed chains
    /// (mitcad#3051).
    Curves {
        sketch: FeatureUid,
        #[serde(with = "super::path::curves_serde")]
        curves: Vec<EntityUid>,
        /// Adds the curves joined to them end to end.
        #[serde(default, skip_serializing_if = "is_false")]
        chain: bool,
    },
    /// A loose chain of a body's or surface body's edges (mitcad#2377):
    /// named edges joined end to end, open or closed, that need not be a
    /// whole face's boundary. A curve section, as `Curves`: only in a
    /// surface loft whose sections are all curves or edges, points first
    /// or last (mitcad#4290).
    Edges {
        body: BodyUid,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        edges: Vec<EdgeName>,
        /// Free edges of a surface body (mitcad#2395), which have no
        /// names: picked by their openings as the surface features pick
        /// them, joined with the named edges into the one chain.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        openings: Vec<OpeningEdgesRef>,
    },
    /// The area a closed profile of sketch curves of one sketch or several
    /// bounds (mitcad#3212, `curve_loop.rs`): a section as a `Profile`
    /// is, one profile, its holes as a sketch profile's (mitcad#7383).
    ProfileCurves { entries: Vec<ProfileCurves> },
    /// The curve of a curve feature (mitcad#5021, `{"type":
    /// "feature_curve", "feature": "F7"}`): a curve section as `Curves`
    /// is, one chain of the curve's pieces where the feature has them now,
    /// without a plane of its own (as a chain of edges).
    FeatureCurve { feature: FeatureUid },
}

impl LoftSectionDef {
    fn is_point(&self) -> bool {
        matches!(self, Self::Point { .. })
    }

    /// A section of curves: sketch curves or a chain of a body's edges
    /// (mitcad#2377).
    fn is_curves(&self) -> bool {
        matches!(
            self,
            Self::Curves { .. } | Self::Edges { .. } | Self::FeatureCurve { .. }
        )
    }

    /// Whether Replace Component marked it, or a sketch of its curves
    /// (mitcad#7250): a mark no longer says which sketch, curve feature or
    /// point it was, so two marked sections may be equal and still be two.
    fn is_marked(&self) -> bool {
        match self {
            Self::Profile { sketch, .. } | Self::Curves { sketch, .. } => sketch.is_missing(),
            Self::FeatureCurve { feature } => feature.is_missing(),
            Self::ProfileCurves { entries } => entries.iter().any(|e| e.sketch.is_missing()),
            Self::Point { point } => point.is_marked(),
            // A mark on a face or an edge keeps the old name.
            Self::Face { .. } | Self::Edges { .. } => false,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Profile { .. } | Self::ProfileCurves { .. } => "profile",
            Self::Face { .. } => "face",
            Self::Point { .. } => "point",
            Self::Curves { .. } => "curves",
            Self::Edges { .. } => "edges",
            // A curve feature's curve (mitcad#5021).
            Self::FeatureCurve { .. } => "curve feature",
        }
    }

    /// The curves of a curve section.
    fn sketch_curves(&self) -> Option<SketchCurves> {
        match self {
            Self::Curves {
                sketch,
                curves,
                chain,
            } => Some(SketchCurves {
                sketch: *sketch,
                curves: curves.clone(),
                chain: *chain,
                reversed: false,
            }),
            _ => None,
        }
    }
}

/// How the loft leaves its first or arrives at its last section (the end
/// conditions; see [`crate::LoftEnd`] for the geometry). Weights are
/// unitless, greater than 0 and at most 10; angles lie between -90 and 90
/// degrees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum EndCondition<P = ParamId> {
    Free,
    /// At `angle` to the section's plane.
    Direction {
        angle: P,
        weight: P,
        /// How the takeoff runs round a section that is one whole circle
        /// (mitcad#2794): the field itself (left out), or by quarters.
        #[serde(default, skip_serializing_if = "is_exact")]
        fit: ConditionFit,
    },
    /// Tangent to the faces next to a face section. At a chain of a body's
    /// edges (Surface Loft's Tangent to Face, mitcad#4438): continuing
    /// `face` across the edges, out of it, or without one the face the
    /// edges all bound; a face section takes no `face`.
    Tangent {
        weight: P,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        face: Option<EndFace>,
    },
    /// Curvature continuous with the faces next to a face section.
    Smooth {
        weight: P,
    },
    /// A point section: a cone-like tip.
    PointSharp,
    /// A point section: a rounded tip.
    PointTangent {
        weight: P,
    },
    /// At right angles to a face the section lies on (mitcad#2345): `face`,
    /// or without it the face the section lies on (a face section's own
    /// face, a sketch profile's or a planar sketch's plane, where it is
    /// Direction at angle 0, a curved face's sketch's face).
    Perpendicular {
        weight: P,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        face: Option<EndFace>,
    },
}

/// How a Direction end's takeoff, and with two sections and the other end
/// free the far end's derivative, run round a section that is one whole
/// circle when the far section is one too (mitcad#2794). `Exact` (left
/// out): the fields themselves, so that round sections give a round loft.
/// `Quarters`: each field cubic in the angle between each two of the
/// circle's quarter points from its start, as the `.f3d` files' lofts store
/// them (their lofts of circles are not round between the sections); the
/// importer sets it. Other sections take the fields themselves either way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionFit {
    #[default]
    Exact,
    Quarters,
}

fn is_exact(fit: &ConditionFit) -> bool {
    *fit == ConditionFit::Exact
}

/// A face of a body or surface body that a Perpendicular end leaves at
/// right angles (mitcad#2345): `{"body": "F2.b0", "face": "F2:side(c1)"}`.
/// The section must lie on it (within 0.01 mm).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndFace {
    pub body: BodyUid,
    pub face: FaceName,
}

impl<P> EndCondition<P> {
    // Written by hand: the condition maps by its kind under its prefix.
    fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<EndCondition<Q>, E> {
        let slot = |field: &str| format!("{prefix}.{field}");
        Ok(match self {
            Self::Free => EndCondition::Free,
            Self::Direction { angle, weight, fit } => EndCondition::Direction {
                angle: f(&slot("angle"), angle)?,
                weight: f(&slot("weight"), weight)?,
                fit: *fit,
            },
            Self::Tangent { weight, face } => EndCondition::Tangent {
                weight: f(&slot("weight"), weight)?,
                face: face.clone(),
            },
            Self::Smooth { weight } => EndCondition::Smooth {
                weight: f(&slot("weight"), weight)?,
            },
            Self::PointSharp => EndCondition::PointSharp,
            Self::PointTangent { weight } => EndCondition::PointTangent {
                weight: f(&slot("weight"), weight)?,
            },
            Self::Perpendicular { weight, face } => EndCondition::Perpendicular {
                weight: f(&slot("weight"), weight)?,
                face: face.clone(),
            },
        })
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Direction { .. } => "direction",
            Self::Tangent { .. } => "tangent",
            Self::Smooth { .. } => "smooth",
            Self::PointSharp => "point_sharp",
            Self::PointTangent { .. } => "point_tangent",
            Self::Perpendicular { .. } => "perpendicular",
        }
    }

    /// A Perpendicular end's face, or a Tangent end's at a chain of edges
    /// (mitcad#4438), when it names one.
    fn face(&self) -> Option<&EndFace> {
        match self {
            Self::Perpendicular { face, .. } | Self::Tangent { face, .. } => face.as_ref(),
            _ => None,
        }
    }

    fn for_points(&self) -> bool {
        matches!(self, Self::PointSharp | Self::PointTangent { .. })
    }

    /// False for the conditions that impose nothing: free, sharp points.
    fn imposes(&self) -> bool {
        !matches!(self, Self::Free | Self::PointSharp)
    }

    /// Whether the condition can be given at the section: a direction at a
    /// sketch profile or curves, tangent and smooth at a face, tangent at a
    /// chain of a body's edges too (mitcad#4438), point conditions at a
    /// point, perpendicular at anything but a point (mitcad#2345); free
    /// anywhere.
    fn fits(&self, section: &LoftSectionDef) -> bool {
        match self {
            Self::Free => true,
            Self::Direction { .. } => matches!(
                section,
                LoftSectionDef::Profile { .. }
                    | LoftSectionDef::Curves { .. }
                    | LoftSectionDef::ProfileCurves { .. }
            ),
            Self::Tangent { .. } => {
                matches!(
                    section,
                    LoftSectionDef::Face { .. } | LoftSectionDef::Edges { .. }
                )
            }
            Self::Smooth { .. } => matches!(section, LoftSectionDef::Face { .. }),
            Self::PointSharp | Self::PointTangent { .. } => section.is_point(),
            Self::Perpendicular { .. } => !section.is_point(),
        }
    }
}

impl EndCondition {
    /// The kernel's end: the values evaluated and checked.
    fn evaluate<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        which: &str,
    ) -> Result<LoftEnd, String> {
        let weight_of = |ctx: &mut EvalContext<'_, K>, id: ParamId| {
            let weight = ctx.positive(id)?;
            if weight > 10.0 {
                return Err(format!(
                    "the {which} condition's weight must be at most 10, got {weight}"
                ));
            }
            Ok(weight)
        };
        let (kind, angle, weight) = match self {
            Self::Free => (LoftEndKind::Free, 0.0, 1.0),
            Self::PointSharp => (LoftEndKind::PointSharp, 0.0, 1.0),
            Self::Direction { angle, weight, .. } => {
                let angle = ctx.param(*angle)?;
                if angle.is_nan() || angle.abs() >= std::f64::consts::FRAC_PI_2 {
                    return Err(format!(
                        "the {which} condition's angle must lie between -90 and 90 degrees"
                    ));
                }
                (LoftEndKind::Direction, angle, weight_of(ctx, *weight)?)
            }
            Self::Tangent { weight, .. } => (LoftEndKind::Tangent, 0.0, weight_of(ctx, *weight)?),
            Self::Smooth { weight } => (LoftEndKind::Smooth, 0.0, weight_of(ctx, *weight)?),
            Self::PointTangent { weight } => {
                (LoftEndKind::PointTangent, 0.0, weight_of(ctx, *weight)?)
            }
            Self::Perpendicular { weight, .. } => {
                (LoftEndKind::Perpendicular, 0.0, weight_of(ctx, *weight)?)
            }
        };
        Ok(LoftEnd {
            kind,
            angle,
            weight,
            quarters: matches!(
                self,
                Self::Direction {
                    fit: ConditionFit::Quarters,
                    ..
                }
            ),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoftDef<P = ParamId> {
    pub sections: Vec<LoftSectionDef>,
    /// At the first section (free, or sharp for a point, when left out).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub start_condition: Option<EndCondition<P>>,
    /// At the last section.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub end_condition: Option<EndCondition<P>>,
    /// Keeps the sections at right angles to it on the way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub centerline: Option<CurvePath>,
    /// Curves the loft's surface passes through, each meeting every section.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rails: Vec<CurvePath>,
    /// Runs from the last section back to the first.
    #[serde(default, skip_serializing_if = "is_false")]
    pub closed: bool,
    /// Straight between neighbouring sections.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ruled: bool,
    /// A surface through the sections instead of a solid: the side faces
    /// only, no caps (`isSolid` false in .f3d designs). A new body or
    /// component, never joined or cut.
    #[serde(default, skip_serializing_if = "is_false")]
    pub surface: bool,
    pub operation: Operation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<BodyUid>,
    /// How the sections turn along the centre line instead of keeping
    /// their angle to it (mitcad#543), as a sweep's `frame`: the Frenet
    /// frame, towards an auxiliary curve, or about a constant binormal.
    /// Only with a centre line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<SweepFrame>,
    /// How the sections turn along the centre line (mitcad#547), as a
    /// sweep's: perpendicular (left out) keeps their angle to it, parallel
    /// keeps their direction, only moving them along it. Parallel only with
    /// a centre line and without a frame.
    #[serde(default, skip_serializing_if = "is_perpendicular")]
    pub orientation: SweepOrientation,
    /// Tangent Edges (mitcad#2162): each section's runs of tangent edges
    /// joined into one smooth edge (`merge`), or kept (`keep`, left out).
    #[serde(default, skip_serializing_if = "is_keep")]
    pub tangent_edges: TangentEdges,
    /// Reverse Edge Pairing (mitcad#4438, GitHub mitcad/Mitcad#1517): a
    /// surface loft of open curve sections without rails meets its first
    /// two sections at their other ends than the matching pairs, every
    /// section after the first turned round. Only with curve sections;
    /// not closed, nor ruled through more than two sections; rails keep
    /// their own matching.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reverse_pairing: bool,
    /// Keep Opening (mitcad#5928): two face sections, planar faces of one
    /// opening each, loft their outer boundaries into the outside and their
    /// openings into a passage through it, as a hollow loft of two rings
    /// does, a Tangent end continuing the outer and the inner walls alike.
    /// Only in a solid loft of exactly two faces, open, without rails or a
    /// center line, with free ends or a Tangent end at one of them. Left out
    /// (false): each face lofts its outer boundary, solid across its
    /// opening, as lofts saved before it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_opening: bool,
    /// The sketches, 3D sketches and curve features of other components
    /// the centre line, the rails and the auxiliary curve run along
    /// (mitcad#5438), each with the occurrence it was picked at (as a
    /// Curve on Face's `datum_links`): read in its component and moved
    /// into the loft's coordinates by the placements at its point of the
    /// timeline. Left out for curves of the loft's own component.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub datum_links: BTreeMap<FeatureUid, OccurrenceLink>,
    /// Keep Appearances of a join (mitcad#5765, as an extrusion's,
    /// mitcad#5763): where the join merges several existing bodies into
    /// one, the faces of the bodies merged into it keep their looks. Left
    /// out or false: the joined body shows its own look alone; the other
    /// operations bring no other body's faces.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_appearances: bool,
    /// Matching points (mitcad#4669): which point of each section meets
    /// which point of the next. Each match names one point on every section
    /// that is not a point, in the sections' order (a sketch point, a
    /// vertex, a construction point or a fixed point, lying on its section
    /// within 0.01 mm); the points of one match meet along one line of the
    /// loft. The sections are matched from the first match's points, the
    /// same way round, between each two neighbouring points by arc length.
    /// On open sections (mitcad#6198) the points say which ends meet: two
    /// matches or more by their order along the sections, one at an end of
    /// them by that end; one match between the ends leaves it to the
    /// automatic pairing and `reverse_pairing`. A hollow loft's match lies
    /// on every outer outline or on every hole. Not with rails (which match
    /// the sections themselves) or a center line (along which the kernel's
    /// sweep matches the sections itself).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub matching: Vec<LoftMatch>,
    /// Tangency at inner sections (mitcad#4669): the indices into
    /// `sections` (from 0) of inner sections, not the first or the last,
    /// where the loft runs through the section at right angles to its
    /// plane, tangent to its normal: at every point of the section the
    /// loft's own derivative across it turned onto the normal, towards the
    /// next section. The section must lie in a plane (a sketch profile, a
    /// planar face, curves of a planar sketch); not ruled, nor along a
    /// center line; along rails (mitcad#6198) where every rail crosses the
    /// section at right angles, which the kernel tells.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inner_tangency: Vec<usize>,
}

/// One match of a loft's matching points (mitcad#4669): a point on each
/// section that is not a point, in the sections' order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoftMatch {
    pub points: Vec<GeomRef>,
}

fn is_perpendicular(orientation: &SweepOrientation) -> bool {
    *orientation == SweepOrientation::Perpendicular
}

/// What a loft does with a section's edges that meet tangentially (Tangent
/// Edges, mitcad#2162). `Merge` joins each run of them into one smooth edge
/// (within 1e-8 mm, by arc length), so that the side is one face between
/// such runs, tangent-continuous across their former joins and named after
/// the run's first edge; `Keep` keeps every edge its own face. Left out it
/// is `Keep`, as designs saved before the choice built; a new loft from the
/// panel or MCP takes `Merge`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TangentEdges {
    Merge,
    #[default]
    Keep,
}

fn is_keep(tangent_edges: &TangentEdges) -> bool {
    *tangent_edges == TangentEdges::Keep
}

/// How the curves of a curve section lie (mitcad#2345): in their sketch's
/// plane, on a curved face (a sketch on a cylindrical or conical face,
/// mitcad#1768) or in space (a 3D sketch's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CurvesLie {
    InPlane,
    OnFace,
    InSpace,
}

fn curves_lie(def: Option<&FeatureDef>) -> CurvesLie {
    match def {
        Some(FeatureDef::SpatialSketch(_)) => CurvesLie::InSpace,
        Some(FeatureDef::Sketch(sketch)) if sketch.plane.is_developed() => CurvesLie::OnFace,
        _ => CurvesLie::InPlane,
    }
}

/// The checks of an end condition that depend on its section (mitcad#2345):
/// a Perpendicular end's face must be there; at curves, a direction needs
/// them in a plane, and a Perpendicular end without a face needs them in a
/// plane or on a curved face's sketch (a 3D sketch's lie on no known face).
fn check_end_section(
    ctx: &CheckContext<'_>,
    condition: &EndCondition,
    section: &LoftSectionDef,
    which: &str,
) -> Result<(), String> {
    // A face section's Tangent continues the faces next to its edges; only
    // at a chain of edges does it take a face (mitcad#4438).
    if matches!(condition, EndCondition::Tangent { face: Some(_), .. })
        && !matches!(section, LoftSectionDef::Edges { .. })
    {
        return Err(format!(
            "the {which} condition tangent takes a face only at a chain of a body's edges"
        ));
    }
    if let Some(face) = condition.face() {
        let at = |e: String| format!("the {which} condition's face: {e}");
        ctx.body(face.body).map_err(at)?;
        for feature in face.face.features() {
            ctx.feature(feature).map_err(|e| {
                at(crate::notice::about_place(
                    crate::notice::NoticePlace::face(face.face.to_string()),
                    &e.to_string(),
                ))
            })?;
        }
        return Ok(());
    }
    // A curve feature's curve (mitcad#5021) lies on no face the loft knows.
    if matches!(section, LoftSectionDef::FeatureCurve { .. })
        && matches!(condition, EndCondition::Perpendicular { .. })
    {
        return Err(format!(
            "the {which} condition perpendicular needs the face that the curve feature's curve \
             lies on: give it as the condition's face"
        ));
    }
    let LoftSectionDef::Curves { sketch, .. } = section else {
        return Ok(());
    };
    let lie = curves_lie(ctx.feature(*sketch).ok().map(|entry| &entry.def));
    match condition {
        EndCondition::Direction { .. } if lie != CurvesLie::InPlane => Err(format!(
            "the {which} condition direction needs curves that lie in a plane; give \
             perpendicular with the face they lie on instead"
        )),
        EndCondition::Perpendicular { .. } if lie == CurvesLie::InSpace => Err(format!(
            "the {which} condition perpendicular needs the face that the 3D sketch's curves \
             lie on: give it as the condition's face"
        )),
        _ => Ok(()),
    }
}

impl<P> LoftDef<P> {
    pub const TYPE: &'static str = "loft";
    pub const BASE_NAME: &'static str = "Loft";

    /// The faces the Perpendicular ends name (mitcad#2345).
    fn end_faces(&self) -> impl Iterator<Item = &EndFace> {
        self.start_condition
            .iter()
            .chain(&self.end_condition)
            .filter_map(EndCondition::<P>::face)
    }

    // Written by hand: the end conditions map with their prefixes.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<LoftDef<Q>, E> {
        Ok(LoftDef {
            sections: self.sections.clone(),
            start_condition: self
                .start_condition
                .as_ref()
                .map(|c| c.map_params("start_condition", f))
                .transpose()?,
            end_condition: self
                .end_condition
                .as_ref()
                .map(|c| c.map_params("end_condition", f))
                .transpose()?,
            centerline: self.centerline.clone(),
            rails: self.rails.clone(),
            closed: self.closed,
            ruled: self.ruled,
            surface: self.surface,
            operation: self.operation,
            participants: self.participants.clone(),
            frame: self.frame.clone(),
            orientation: self.orientation,
            tangent_edges: self.tangent_edges,
            reverse_pairing: self.reverse_pairing,
            keep_opening: self.keep_opening,
            datum_links: self.datum_links.clone(),
            keep_appearances: self.keep_appearances,
            matching: self.matching.clone(),
            inner_tangency: self.inner_tangency.clone(),
        })
    }
}

impl FeatureInfo for LoftDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for section in &self.sections {
            match section {
                LoftSectionDef::Profile { sketch, .. } => {
                    references.feature(*sketch);
                }
                LoftSectionDef::Face { body, face } => {
                    references.body(*body);
                    references.features.extend(face.features());
                }
                LoftSectionDef::Point { point } => point.add_to(&mut references),
                // A curve feature's curve (mitcad#5021): made again when
                // the curve changes.
                LoftSectionDef::Curves {
                    sketch: feature, ..
                }
                | LoftSectionDef::FeatureCurve { feature } => {
                    references.feature(*feature);
                }
                // A chain of a body's edges (mitcad#2377), free edges too
                // (mitcad#2395).
                LoftSectionDef::Edges {
                    body,
                    edges,
                    openings,
                } => {
                    sheet_edges::add_chain_references(
                        &mut references,
                        *body,
                        edges,
                        openings,
                        &None,
                    );
                }
                // A profile of curves (mitcad#3212).
                LoftSectionDef::ProfileCurves { entries } => {
                    curve_loop::add_references(entries, &mut references);
                }
            }
        }
        for path in self.centerline.iter().chain(&self.rails) {
            path.add_references(&mut references);
        }
        if let Some(SweepFrame::Auxiliary { curve, .. }) = &self.frame {
            curve.add_references(&mut references);
        }
        for body in &self.participants {
            references.body(*body);
        }
        // The faces of Perpendicular ends (mitcad#2345).
        for face in self.end_faces() {
            references.body(face.body);
            references.features.extend(face.face.features());
        }
        // Matching points (mitcad#4669).
        for point in self.matching.iter().flat_map(|m| &m.points) {
            point.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_participants(ctx, self.operation, &self.participants)?;
        let count = self.sections.len();
        if count < 2 {
            return Err("a loft needs two or more sections".to_owned());
        }
        if self.surface && !matches!(self.operation, Operation::NewBody | Operation::NewComponent) {
            return Err("a surface loft is a new body or a new component".to_owned());
        }
        // Sections of curves (mitcad#455).
        if self.sections.iter().any(LoftSectionDef::is_curves) {
            if !self.surface {
                return Err("only a surface loft has sections of curves".to_owned());
            }
            // A point beside them as the first or last section
            // (mitcad#4290): checked with the other points below.
            if !self
                .sections
                .iter()
                .all(|section| section.is_curves() || section.is_point())
            {
                return Err(
                    "a loft of curve sections has only curve sections, and points first or last"
                        .to_owned(),
                );
            }
            // End conditions, since mitcad#2345; rails, since mitcad#3051;
            // a center line not.
            if self.centerline.is_some() {
                return Err("a loft of curve sections has no center line".to_owned());
            }
        }
        // Reverse Edge Pairing (mitcad#4438): open curve sections turned
        // round; whether they are open the kernel tells.
        if self.reverse_pairing {
            if !self.sections.iter().any(LoftSectionDef::is_curves) {
                return Err(
                    "reverse edge pairing turns sections of curves or edges round, and the loft has none"
                        .to_owned(),
                );
            }
            if self.closed {
                return Err("a closed loft has no reverse edge pairing".to_owned());
            }
            if self.ruled && count > 2 {
                return Err(
                    "a ruled loft through more than two sections has no reverse edge pairing"
                        .to_owned(),
                );
            }
        }
        for (i, section) in self.sections.iter().enumerate() {
            let at = |e: String| format!("section {}: {e}", i + 1);
            if section.is_point() && i != 0 && i + 1 != count {
                return Err(at(
                    "a point can only be the first or the last section".to_owned()
                ));
            }
            if section.is_point() && self.closed {
                return Err(at("a closed loft has no point sections".to_owned()));
            }
            if !section.is_marked() && self.sections[..i].contains(section) {
                return Err(at("it is listed more than once".to_owned()));
            }
            match section {
                LoftSectionDef::Profile { sketch, .. } => {
                    ctx.profile_sketch(*sketch).map_err(at)?;
                }
                LoftSectionDef::Face { body, face } => {
                    ctx.body(*body).map_err(at)?;
                    for feature in face.features() {
                        ctx.feature(feature).map_err(|e| {
                            at(crate::notice::about_place(
                                crate::notice::NoticePlace::face(face.to_string()),
                                &e.to_string(),
                            ))
                        })?;
                    }
                }
                LoftSectionDef::Point { point } => point.check(ctx, Want::Point).map_err(at)?,
                // Curves of a planar or a 3D sketch (mitcad#1550).
                LoftSectionDef::Curves { .. } => {
                    if let Some(curves) = section.sketch_curves() {
                        curves.check_any(ctx).map_err(at)?;
                    }
                }
                // A chain of a body's edges (mitcad#2377), free edges too
                // (mitcad#2395).
                LoftSectionDef::Edges {
                    body,
                    edges,
                    openings,
                } => {
                    sheet_edges::check_chain(ctx, *body, edges, openings, &None).map_err(at)?;
                }
                // A profile of curves (mitcad#3212).
                LoftSectionDef::ProfileCurves { entries } => {
                    curve_loop::check_profile_curves(ctx, entries).map_err(at)?;
                }
                // A curve feature's curve (mitcad#5021); whether it has one
                // is the evaluation's.
                LoftSectionDef::FeatureCurve { feature } => {
                    super::sheet_curves::check_feature_curve(ctx, *feature).map_err(at)?;
                }
            }
        }
        if self.sections.iter().all(LoftSectionDef::is_point) {
            return Err("a loft needs a section that is not a point".to_owned());
        }
        let mut imposed = false;
        for (condition, section, which) in [
            (&self.start_condition, &self.sections[0], "start"),
            (&self.end_condition, &self.sections[count - 1], "end"),
        ] {
            if let Some(condition) = condition {
                if !condition.fits(section) {
                    let kind = if !section.is_point() && condition.for_points() {
                        "curve"
                    } else {
                        section.kind()
                    };
                    // A chain of a body's edges (mitcad#2377).
                    if matches!(section, LoftSectionDef::Edges { .. }) && kind != "curve" {
                        return Err(format!(
                            "the {which} condition {} does not fit a chain of a body's edges",
                            condition.name(),
                        ));
                    }
                    return Err(format!(
                        "the {which} condition {} does not fit a {kind} section",
                        condition.name(),
                    ));
                }
                check_end_section(ctx, condition, section, which)?;
                imposed |= condition.imposes();
            }
        }
        if self.centerline.is_some() && !self.rails.is_empty() {
            return Err("a loft has a center line or rails, not both".to_owned());
        }
        if self.closed && (self.centerline.is_some() || !self.rails.is_empty()) {
            return Err("a closed loft has no center line or rails".to_owned());
        }
        if self.closed && imposed {
            return Err("a closed loft has no end conditions".to_owned());
        }
        if self.closed && !self.ruled && count < 3 {
            return Err("a smooth closed loft needs three or more sections".to_owned());
        }
        if self.ruled && (imposed || !self.rails.is_empty()) {
            return Err("a ruled loft has no end conditions or rails".to_owned());
        }
        // Two faces' openings lofted through (mitcad#5928).
        self.check_keep_opening()?;
        // A 3D sketch's curves too, in their typed form (mitcad#1550).
        for path in self.centerline.iter().chain(&self.rails) {
            path.check(ctx)?;
        }
        // A frame along the centre line (mitcad#543).
        if let Some(frame) = &self.frame {
            if self.centerline.is_none() {
                return Err(
                    "a loft's frame turns its sections along a center line: it needs one"
                        .to_owned(),
                );
            }
            match frame {
                SweepFrame::Frenet => {}
                SweepFrame::Auxiliary { curve, .. } => {
                    curve
                        .check(ctx)
                        .map_err(|e| format!("auxiliary curve: {e}"))?;
                }
                SweepFrame::ConstantBinormal { binormal } => {
                    super::sweep::check_binormal(*binormal)?;
                }
            }
        }
        // The parallel orientation along the centre line (mitcad#547).
        if self.orientation == SweepOrientation::Parallel {
            if self.centerline.is_none() {
                return Err(
                    "a parallel loft moves its sections along a center line: it needs one"
                        .to_owned(),
                );
            }
            if self.frame.is_some() {
                return Err("a parallel loft along a center line takes no frame".to_owned());
            }
        }
        // Matching points and tangency at inner sections (mitcad#4669).
        self.check_matching(ctx)?;
        self.check_inner_tangency(ctx)?;
        // Curves of other components (mitcad#5438).
        let auxiliary = match &self.frame {
            Some(SweepFrame::Auxiliary { curve, .. }) => Some(curve),
            _ => None,
        };
        let paths = self.centerline.iter().chain(&self.rails).chain(auxiliary);
        super::path::check_path_links(&self.datum_links, paths)
    }

    fn creates_bodies(&self) -> bool {
        true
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
        // (A section of a sketch's curves may search every body for the
        // curved face the sketch lies on.)
        names_participants(self.operation, &self.participants)
            && self
                .sections
                .iter()
                .all(|s| matches!(s, LoftSectionDef::Profile { .. }))
    }
}

/// Why the sections' holes are left out of a loft (mitcad#5245): the
/// sections cannot make a hollow loft (mitcad#3207), or the loft is a
/// surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HolesLeftOut {
    /// A section is a profile without a hole.
    NoHole,
    /// A section is a face or a point.
    NotProfile,
    /// A profile has more than one hole.
    ManyHoles,
    /// A surface loft, which is its side faces only.
    Surface,
}

impl HolesLeftOut {
    /// The warning at section `n` (from 1) of `holes` holes.
    fn message(self, n: usize, holes: usize) -> String {
        match (self, holes > 1) {
            (Self::NoHole, false) => format!(
                "section {n}: the hole is not lofted: a hollow loft needs a hole in every section"
            ),
            (Self::NoHole, true) => format!(
                "section {n}: the holes are not lofted: a hollow loft needs a hole in every section"
            ),
            (Self::NotProfile, false) => format!(
                "section {n}: the hole is not lofted: a hollow loft needs a sketch profile with a \
                 hole in every section"
            ),
            (Self::NotProfile, true) => format!(
                "section {n}: the holes are not lofted: a hollow loft needs a sketch profile with \
                 a hole in every section"
            ),
            (Self::ManyHoles, false) => format!(
                "section {n}: the hole is not lofted: a hollow loft needs one hole in every section"
            ),
            (Self::ManyHoles, true) => format!(
                "section {n}: the holes are not lofted: a hollow loft needs one hole in every \
                 section"
            ),
            (Self::Surface, false) => format!(
                "section {n}: the hole is not lofted: a surface loft goes through the outer \
                 outlines"
            ),
            (Self::Surface, true) => format!(
                "section {n}: the holes are not lofted: a surface loft goes through the outer \
                 outlines"
            ),
        }
    }
}

/// The sections 1 to `count` in words: "sections 1 and 2", "sections 1,
/// 2 and 3".
fn sections_listed(count: usize) -> String {
    match count {
        0 => "sections".to_owned(),
        1 => "section 1".to_owned(),
        _ => {
            let first: Vec<String> = (1..count).map(|n| n.to_string()).collect();
            format!("sections {} and {count}", first.join(", "))
        }
    }
}

/// A section's inputs as evaluation finds them.
enum Found<S> {
    Region(crate::profile::SketchFrame, ProfileRegion),
    Face(S, FaceName),
    Point([f64; 3]),
}

impl<K: Kernel> Evaluate<K> for LoftDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // Curves of other components (mitcad#5438), by their links: also the
        // sections of a linked sketch (mitcad#7076).
        super::path::take_path_links(ctx, &self.datum_links);
        if self.sections.iter().any(LoftSectionDef::is_curves) {
            return self.curve_loft(ctx);
        }
        let ends = self.ends(ctx)?;
        let participants = participant_bodies(ctx, self.operation, &self.participants)?;
        let found = self.found_sections(ctx)?;
        let centerline: Option<Vec<PathCurve>> = match &self.centerline {
            Some(path) => {
                let pieces = path
                    .resolve_linked(ctx)
                    .map_err(|e| format!("center line: {e}"))?;
                // A 3D Equation Curve that crosses itself (mitcad#3513).
                refuse_crossing(ctx, path, &pieces, CrossingUse::LoftCenterLine)?;
                Some(pieces)
            }
            None => None,
        };
        let rails = self.resolve_rails(ctx)?;
        // A frame along the centre line (mitcad#543).
        let auxiliary: Option<Vec<PathCurve>> = match &self.frame {
            Some(SweepFrame::Auxiliary { curve, .. }) => Some(
                curve
                    .resolve_linked(ctx)
                    .map_err(|e| format!("auxiliary curve: {e}"))?,
            ),
            _ => None,
        };
        let centerline_frame = match &self.frame {
            None => None,
            Some(SweepFrame::Frenet) => Some(PathFrame::Frenet),
            Some(SweepFrame::Auxiliary { curvilinear, .. }) => Some(PathFrame::Auxiliary {
                curve: auxiliary.as_deref().unwrap_or(&[]),
                curvilinear: *curvilinear,
            }),
            Some(SweepFrame::ConstantBinormal { binormal }) => Some(PathFrame::ConstantBinormal(
                super::sweep::check_binormal(*binormal)?,
            )),
        };
        // The faces of Perpendicular ends (mitcad#2345).
        let faces = self.perpendicular_faces(ctx)?;
        // Matching points (mitcad#4669), a point section's own point there.
        let matches = self.kernel_matches(ctx, &found_tips(&found))?;
        let spec = LoftSpec {
            feature: ctx.uid,
            sections: kernel_sections(&found),
            ruled: self.ruled,
            closed: self.closed,
            solid: !self.surface,
            centerline: centerline.as_deref(),
            rails: rails.iter().map(Vec::as_slice).collect(),
            start: ends[0],
            end: ends[1],
            centerline_frame,
            centerline_parallel: self.orientation == SweepOrientation::Parallel,
            merge_tangent_edges: self.tangent_edges == TangentEdges::Merge,
            start_face: loft_face(&faces[0]),
            end_face: loft_face(&faces[1]),
            // Sections of curves only (mitcad#4438), which this loft has not.
            reverse_pairing: false,
            // Two faces' openings lofted through (mitcad#5928).
            keep_opening: self.keep_opening,
            matches,
            // Tangency at inner sections (mitcad#4669).
            perpendicular_at: self.inner_tangency.clone(),
        };
        let tool = ctx.kernel.loft(&spec).map_err(|e| e.to_string())?;
        // (mitcad#7054, mitcad#7069) Sections wider than a bend of the center
        // line, or that run backwards in one ([`super::sweep::GEOMETRY_NOTES`]).
        ctx.warn_notes(&tool);
        if self.surface {
            // A sheet body: one body of the whole shell.
            let mut output = FeatureOutput {
                tool: Some(tool.clone()),
                ..FeatureOutput::default()
            };
            output.changes.push(BodyChange::Set(ctx.new_body(), tool));
            return Ok(output);
        }
        apply_operation(ctx, self.operation, participants, tool, "loft")
    }

    /// The connection lines of the loft the preview shows (mitcad#4669):
    /// the edges of its tool that run from section to section, which the
    /// loft panel draws while it is open; none where the kernel gives none.
    fn preview_lines(&self, ctx: &mut EvalContext<'_, K>, tool: &K::Shape) -> Vec<Vec<[f64; 3]>> {
        // The sections where the loft has them (mitcad#7079).
        super::path::take_path_links(ctx, &self.datum_links);
        self.connection_lines(ctx, tool).unwrap_or_default()
    }
}

/// The point sections of the found sections by their index (mitcad#4669).
fn found_tips<S>(found: &[Found<S>]) -> Vec<(usize, [f64; 3])> {
    found
        .iter()
        .enumerate()
        .filter_map(|(i, f)| match f {
            Found::Point(p) => Some((i, *p)),
            _ => None,
        })
        .collect()
}

/// The kernel's sections of the found ones.
fn kernel_sections<S>(found: &[Found<S>]) -> Vec<LoftSection<'_, S>> {
    found
        .iter()
        .map(|f| match f {
            Found::Region(frame, region) => LoftSection::Region {
                frame: *frame,
                region,
            },
            Found::Face(body, face) => LoftSection::Face { body, face },
            Found::Point(p) => LoftSection::Point(*p),
        })
        .collect()
}

/// A surface loft's sections of curves as evaluation finds them
/// (mitcad#455): each chain with its plane's normal, and the point
/// sections by their index (mitcad#4290).
struct CurveSections {
    chains: Vec<Vec<PathCurve>>,
    normals: Vec<Option<[f64; 3]>>,
    points: Vec<(usize, [f64; 3])>,
}

impl CurveSections {
    /// The kernel's sections: the chains in order, a point where the
    /// definition has one (mitcad#4290).
    fn kernel_sections<S>(&self, count: usize) -> Vec<LoftSection<'_, S>> {
        let mut chains = self.chains.iter().zip(&self.normals);
        let mut lofted = Vec::with_capacity(count);
        for i in 0..count {
            if let Some((_, point)) = self.points.iter().find(|(at, _)| *at == i) {
                lofted.push(LoftSection::Point(*point));
            } else if let Some((chain, normal)) = chains.next() {
                lofted.push(LoftSection::Chain {
                    curves: chain,
                    normal: *normal,
                });
            }
        }
        lofted
    }
}

/// The kernel's spec of a loft's sections alone, as
/// [`Kernel::loft_connections`] reads it (mitcad#4669): everything else as
/// a plain loft has it.
fn sections_only<S>(feature: FeatureUid, sections: Vec<LoftSection<'_, S>>) -> LoftSpec<'_, S> {
    LoftSpec {
        feature,
        sections,
        ruled: false,
        closed: false,
        solid: true,
        centerline: None,
        rails: Vec::new(),
        start: LoftEnd::default(),
        end: LoftEnd::default(),
        centerline_frame: None,
        centerline_parallel: false,
        merge_tangent_edges: false,
        start_face: None,
        end_face: None,
        reverse_pairing: false,
        keep_opening: false,
        matches: Vec::new(),
        perpendicular_at: Vec::new(),
    }
}

impl LoftDef {
    /// The connection lines of `tool`, this loft as built (mitcad#4669).
    fn connection_lines<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        tool: &K::Shape,
    ) -> Result<Vec<Vec<[f64; 3]>>, String> {
        if self.sections.iter().any(LoftSectionDef::is_curves) {
            let found = self.curve_sections(ctx)?;
            let spec = sections_only(ctx.uid, found.kernel_sections(self.sections.len()));
            return ctx
                .kernel
                .loft_connections(tool, &spec)
                .map_err(|e| e.to_string());
        }
        let found = self.found_sections(ctx)?;
        let spec = sections_only(ctx.uid, kernel_sections(&found));
        ctx.kernel
            .loft_connections(tool, &spec)
            .map_err(|e| e.to_string())
    }

    /// The sections of a loft of profiles, faces and points as evaluation
    /// finds them: a region with holes keeps them where they make a hollow
    /// loft (mitcad#3207), else lofts its outer outline with a warning
    /// (mitcad#5245).
    fn found_sections<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<Vec<Found<K::Shape>>, String> {
        let mut found: Vec<Found<K::Shape>> = Vec::new();
        for (i, section) in self.sections.iter().enumerate() {
            let at = |e: String| format!("section {}: {e}", i + 1);
            found.push(match section {
                LoftSectionDef::Profile {
                    sketch,
                    region,
                    link,
                } => {
                    // A section of another component's sketch through the
                    // occurrence it was picked at (mitcad#3553); one saved
                    // without a link by the path's (mitcad#7083,
                    // `link_saved_profiles`).
                    let home = ctx.component();
                    let as_path = || {
                        ctx.env
                            .feature(*sketch)
                            .filter(|f| f.component != home)
                            .and_then(|_| self.datum_links.get(sketch).cloned())
                    };
                    let profile = ProfileRef {
                        sketch: *sketch,
                        region: region.clone(),
                        link: link.clone().or_else(as_path),
                        area: None,
                    };
                    let (output, mut regions) =
                        profile_regions(ctx, std::slice::from_ref(&profile)).map_err(at)?;
                    // A section a sketch change split (mitcad#407) lofts its
                    // main piece, the one listed first in the warning.
                    if regions.len() > 1 {
                        let place = crate::notice::NoticePlace::region_of(
                            profile.sketch,
                            profile.region.to_string(),
                        );
                        ctx.warn_at(
                            at(format!(
                                "a loft section is one region; of the pieces of {region} the \
                                 first is used",
                                region = profile.region
                            )),
                            vec![place],
                        );
                    }
                    // A region with holes makes a hollow loft (mitcad#3207)
                    // or lofts its outer outline (mitcad#5245), decided
                    // below once every section is found.
                    Found::Region(output.frame, regions.remove(0))
                }
                LoftSectionDef::Face { body, face } => {
                    let shape = ctx.surface_body(*body).map_err(at)?;
                    let face = ctx
                        .face_or((*body, &shape), face, || {
                            crate::notice::placed(
                                "the body has no such face",
                                crate::notice::NoticePlace::face(face.to_string())
                                    .in_body(&body.to_string()),
                                format!("body {body} has no face {face}"),
                            )
                        })
                        .map_err(at)?;
                    Found::Face(shape, face)
                }
                LoftSectionDef::Point { point } => Found::Point(ctx.point(point).map_err(at)?),
                // The area a profile of curves bounds (mitcad#3212); its
                // holes loft as a sketch profile's do (mitcad#7383).
                LoftSectionDef::ProfileCurves { entries } => {
                    let (output, mut regions) =
                        curve_loop::profile_regions(ctx, entries).map_err(at)?;
                    if regions.len() != 1 {
                        return Err(at(
                            "a loft section of curves is one closed profile of them".to_owned()
                        ));
                    }
                    Found::Region(output.frame, regions.remove(0))
                }
                LoftSectionDef::Curves { .. }
                | LoftSectionDef::Edges { .. }
                | LoftSectionDef::FeatureCurve { .. } => {
                    return Err(at("a curve section in a loft of other sections".to_owned()));
                }
            });
        }
        // Holes that cannot make a hollow loft are left out (mitcad#5245):
        // each such profile lofts its outer outline, solid across its holes
        // as a face with holes does (mitcad#1183), with a warning at it.
        if let Some(why) = self.check_hollow(&found)? {
            for (i, section) in found.iter_mut().enumerate() {
                let Found::Region(_, region) = section else {
                    continue;
                };
                let holes = region.loops.len().saturating_sub(1);
                if holes == 0 {
                    continue;
                }
                region.loops.truncate(1);
                let places = match &self.sections[i] {
                    LoftSectionDef::Profile { sketch, region, .. } => {
                        vec![crate::notice::NoticePlace::region_of(
                            *sketch,
                            region.to_string(),
                        )]
                    }
                    _ => Vec::new(),
                };
                ctx.warn_at(why.message(i + 1, holes), places);
            }
        }
        Ok(found)
    }
}

/// A Perpendicular end's face as evaluation finds it (mitcad#2345): its
/// body's shape and its name now.
type FoundFace<S> = Option<(S, FaceName)>;

/// The kernel's form of a Perpendicular end's face (mitcad#2345).
fn loft_face<S>(found: &FoundFace<S>) -> Option<LoftFace<'_, S>> {
    found.as_ref().map(|(body, face)| LoftFace { body, face })
}

/// The face a chain of a body's edges bounds (mitcad#2377), which a
/// Perpendicular end at the chain leaves at right angles when it names no
/// face: the one face that every edge lies on, by the edges' names as the
/// body has them now, and the face each free edge bounds (mitcad#2395).
/// Refused in words where they share no face, or two (a single edge between
/// two faces, a chain along the line where two faces meet). So the face a
/// Tangent end there continues (`tangent`, mitcad#4438).
fn bounded_face<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    (body, shape): (BodyUid, &K::Shape),
    edges: &[EdgeName],
    free: &[PathCurve],
    which: &str,
    tangent: bool,
) -> Result<FaceName, String> {
    let mut common: Option<Vec<FaceName>> = None;
    let mut keep = |faces: Vec<FaceName>| {
        common = Some(match common.take() {
            None => faces,
            Some(before) => before.into_iter().filter(|f| faces.contains(f)).collect(),
        });
    };
    for edge in edges {
        let found = super::renamed::edge_for(ctx, (body, shape), edge)?;
        // A seam lies between a face and itself.
        let mut faces = found.faces().to_vec();
        faces.dedup();
        keep(faces);
    }
    // A free edge's piece is named after the one face it bounds.
    for piece in free {
        keep(piece.name.parse::<FaceName>().into_iter().collect());
    }
    match common.unwrap_or_default().as_slice() {
        [face] => Ok(face.clone()),
        [] if tangent => Err(format!(
            "the {which} section's edges bound no one face: give the face to continue \
             tangentially as the {which} condition's face"
        )),
        [_, ..] if tangent => Err(format!(
            "the {which} section's edges lie between the same two faces: give the one to \
             continue tangentially as the {which} condition's face"
        )),
        [] => Err(format!(
            "the {which} section's edges bound no one face: give the face to leave at right \
             angles as the {which} condition's face"
        )),
        _ => Err(format!(
            "the {which} section's edges lie between the same two faces: give the one to leave \
             at right angles as the {which} condition's face"
        )),
    }
}

/// The free edges of a section's openings (mitcad#2395) as path pieces
/// ([`sheet_edges::free_edge_pieces`]).
fn free_edge_pieces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    openings: &[OpeningEdgesRef],
) -> Result<Vec<PathCurve>, String> {
    use sheet_edges::FreeEdgePieces;
    sheet_edges::free_edge_pieces(ctx, body, shape, openings).map_err(|e| match e {
        FreeEdgePieces::NoEdges => {
            format!("the section's openings pick no free edges of body {body}")
        }
        FreeEdgePieces::Unnamed => {
            "a free edge of the section bounds a face without a name".to_owned()
        }
        FreeEdgePieces::Failed(e) => e,
    })
}

impl LoftDef {
    /// The checks of the matching points (mitcad#4669): a point on every
    /// section that is not a point in each match, each point there; not
    /// with rails or a center line. Whether the points lie on their
    /// sections, and in one order on each, the kernel tells.
    fn check_matching(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.matching.is_empty() {
            return Ok(());
        }
        if !self.rails.is_empty() {
            return Err(
                "a loft matches its sections by its rails or by matching points, not both"
                    .to_owned(),
            );
        }
        if self.centerline.is_some() {
            return Err(format!(
                "{UNSUPPORTED}matching points of a loft along a center line"
            ));
        }
        let wanted = self.sections.iter().filter(|s| !s.is_point()).count();
        for (m, matched) in self.matching.iter().enumerate() {
            let at = |e: String| format!("matching point {}: {e}", m + 1);
            if matched.points.len() != wanted {
                return Err(at(match wanted {
                    1 => "it needs a point on the one section that is not a point".to_owned(),
                    _ => format!(
                        "it needs a point on each of the {wanted} sections that are not points, \
                         in their order"
                    ),
                }));
            }
            for point in &matched.points {
                point.check(ctx, Want::Point).map_err(at)?;
            }
        }
        Ok(())
    }

    /// The checks of tangency at inner sections (mitcad#4669): each an
    /// inner section, listed once, that lies in a plane; not ruled, nor
    /// along a center line. Whether a face is planar, and whether rails
    /// cross the section at right angles (mitcad#6198), the kernel tells.
    fn check_inner_tangency(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.inner_tangency.is_empty() {
            return Ok(());
        }
        if self.ruled {
            return Err(
                "a ruled loft runs straight between its sections: it has no tangency at inner \
                 sections"
                    .to_owned(),
            );
        }
        if self.centerline.is_some() {
            return Err(format!(
                "{UNSUPPORTED}tangency at inner sections of a loft along a center line"
            ));
        }
        let count = self.sections.len();
        for (k, &index) in self.inner_tangency.iter().enumerate() {
            if index == 0 || index + 1 >= count {
                return Err(format!(
                    "tangency at inner sections: section {} is not an inner section; the first and \
                     the last take end conditions",
                    index + 1
                ));
            }
            if self.inner_tangency[..k].contains(&index) {
                return Err(format!(
                    "tangency at inner sections: section {} is listed more than once",
                    index + 1
                ));
            }
            let in_plane = match &self.sections[index] {
                LoftSectionDef::Edges { .. } | LoftSectionDef::FeatureCurve { .. } => false,
                LoftSectionDef::Curves { sketch, .. } => {
                    curves_lie(ctx.feature(*sketch).ok().map(|entry| &entry.def))
                        == CurvesLie::InPlane
                }
                _ => true,
            };
            if !in_plane {
                return Err(format!(
                    "section {}: tangency at an inner section needs a section that lies in a plane",
                    index + 1
                ));
            }
        }
        Ok(())
    }

    /// The kernel's matching points (mitcad#4669): per match a point per
    /// section, a point section's own (`tips`, by section index), the
    /// match's points in order on the others.
    fn kernel_matches<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        tips: &[(usize, [f64; 3])],
    ) -> Result<Vec<Vec<[f64; 3]>>, String> {
        let mut matches = Vec::with_capacity(self.matching.len());
        for (m, matched) in self.matching.iter().enumerate() {
            let at = |e: String| format!("matching point {}: {e}", m + 1);
            let mut given = matched.points.iter();
            let mut points = Vec::with_capacity(self.sections.len());
            for i in 0..self.sections.len() {
                if let Some((_, tip)) = tips.iter().find(|(at, _)| *at == i) {
                    points.push(*tip);
                } else if let Some(point) = given.next() {
                    points.push(ctx.point(point).map_err(at)?);
                }
            }
            matches.push(points);
        }
        Ok(matches)
    }

    /// A hollow loft (mitcad#3207): sketch profiles with holes are lofted
    /// two at a time, one hole in each, as a solid with free ends, no rails,
    /// no center line and open; the kernel lofts the outer loops and the
    /// holes and cuts the opening out. Where the sections cannot make one
    /// (a section without a hole, a face or a point, a profile of more than
    /// one hole) or the loft is a surface, the holes are left out
    /// (mitcad#5245): `Some` with the reason, and each profile lofts its
    /// outer outline. The hollow loft's own limits (three or more sections,
    /// closed, a center line or rails, end conditions) are refused in words,
    /// as unsupported, naming the sections with the holes (an import keeps
    /// the file's body).
    fn check_hollow<S>(&self, found: &[Found<S>]) -> Result<Option<HolesLeftOut>, String> {
        let holes = |section: &Found<S>| match section {
            Found::Region(_, region) => Some(region.loops.len().saturating_sub(1)),
            Found::Face(..) | Found::Point(_) => None,
        };
        if !found.iter().any(|section| holes(section).unwrap_or(0) > 0) {
            return Ok(None);
        }
        let counts: Vec<Option<usize>> = found.iter().map(holes).collect();
        if counts.iter().any(Option::is_none) {
            return Ok(Some(HolesLeftOut::NotProfile));
        }
        if counts.contains(&Some(0)) {
            return Ok(Some(HolesLeftOut::NoHole));
        }
        if counts.iter().any(|count| count.unwrap_or(0) > 1) {
            return Ok(Some(HolesLeftOut::ManyHoles));
        }
        if self.surface {
            return Ok(Some(HolesLeftOut::Surface));
        }
        // Every section is a profile of one hole: the hollow loft's own
        // limits, about all of them.
        let sections = sections_listed(found.len());
        if found.len() != 2 {
            return Err(format!(
                "{sections}: {UNSUPPORTED}a hollow loft through more than two sections"
            ));
        }
        if self.closed || self.centerline.is_some() || !self.rails.is_empty() {
            return Err(format!(
                "{sections}: {UNSUPPORTED}a hollow loft that is closed, along a center line or \
                 through rails"
            ));
        }
        if [&self.start_condition, &self.end_condition]
            .into_iter()
            .flatten()
            .any(EndCondition::imposes)
        {
            return Err(format!(
                "{sections}: {UNSUPPORTED}end conditions of a hollow loft"
            ));
        }
        Ok(None)
    }

    /// Keep Opening's limits (mitcad#5928), in words before the kernel is
    /// asked: a solid loft of exactly two face sections, open, without rails
    /// or a center line, with free ends or a Tangent end (to the faces next
    /// to the section, no face of its own) at one of them. Whether each face
    /// is planar with one opening the kernel tells, naming the section.
    fn check_keep_opening(&self) -> Result<(), String> {
        if !self.keep_opening {
            return Ok(());
        }
        if self.surface {
            return Err("a surface loft has no opening to keep".to_owned());
        }
        let count = self.sections.len();
        if count != 2 {
            return Err(format!(
                "{}: keeping the opening needs exactly two sections",
                sections_listed(count)
            ));
        }
        if let Some(i) = self
            .sections
            .iter()
            .position(|section| !matches!(section, LoftSectionDef::Face { .. }))
        {
            return Err(format!(
                "section {}: keeping the opening needs a face of a body",
                i + 1
            ));
        }
        if self.closed || self.centerline.is_some() || !self.rails.is_empty() {
            return Err(
                "keeping the opening needs an open loft without rails or a center line".to_owned(),
            );
        }
        let tangent = |condition: &Option<EndCondition>| {
            matches!(condition, Some(EndCondition::Tangent { face: None, .. }))
        };
        let free =
            |condition: &Option<EndCondition>| matches!(condition, None | Some(EndCondition::Free));
        let (start, end) = (&self.start_condition, &self.end_condition);
        let fits = (free(start) || tangent(start)) && (free(end) || tangent(end));
        if !fits || (tangent(start) && tangent(end)) {
            return Err(
                "keeping the opening takes free ends or a tangent end at one of them".to_owned(),
            );
        }
        Ok(())
    }

    /// The kernel's ends: the conditions evaluated and checked, free (or
    /// sharp at a point) where none is given.
    fn ends<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<[LoftEnd; 2], String> {
        let mut ends = [LoftEnd::default(); 2];
        for (end, (condition, which)) in ends.iter_mut().zip([
            (&self.start_condition, "start"),
            (&self.end_condition, "end"),
        ]) {
            if let Some(condition) = condition {
                *end = condition.evaluate(ctx, which)?;
            }
        }
        Ok(ends)
    }

    /// The rails' curves (mitcad#3051), each in order along it; a rail
    /// along a 3D Equation Curve that crosses itself is refused
    /// (mitcad#3513).
    fn resolve_rails<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<Vec<Vec<PathCurve>>, String> {
        let mut rails: Vec<Vec<PathCurve>> = Vec::with_capacity(self.rails.len());
        for (i, path) in self.rails.iter().enumerate() {
            let pieces = path
                .resolve_linked(ctx)
                .map_err(|e| format!("rail {}: {e}", i + 1))?;
            refuse_crossing(ctx, path, &pieces, CrossingUse::LoftRail)?;
            rails.push(pieces);
        }
        Ok(rails)
    }

    /// The faces the Perpendicular ends leave at right angles (mitcad#2345),
    /// each with its body's shape and its name now: the condition's face,
    /// or at curves of a sketch on a curved face that face. `None` where
    /// the kernel takes the section's own face or plane. So the faces the
    /// Tangent ends at chains of edges continue (mitcad#4438).
    fn perpendicular_faces<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<[FoundFace<K::Shape>; 2], String> {
        let count = self.sections.len();
        let mut found: [FoundFace<K::Shape>; 2] = [None, None];
        for (slot, (condition, section, which)) in found.iter_mut().zip([
            (&self.start_condition, &self.sections[0], "start"),
            (&self.end_condition, &self.sections[count - 1], "end"),
        ]) {
            let tangent = matches!(condition, Some(EndCondition::Tangent { .. }));
            let Some(condition) = condition.as_ref().filter(|condition| match condition {
                EndCondition::Perpendicular { .. } => true,
                // Tangent to Face at a chain of edges (mitcad#4438).
                EndCondition::Tangent { .. } => matches!(section, LoftSectionDef::Edges { .. }),
                _ => false,
            }) else {
                continue;
            };
            let at = |e: String| format!("the {which} condition's face: {e}");
            if let Some(face) = condition.face() {
                let shape = ctx.surface_body(face.body).map_err(at)?;
                let name = ctx
                    .face_or((face.body, &shape), &face.face, || {
                        crate::notice::placed(
                            "the body has no such face",
                            crate::notice::NoticePlace::face(face.face.to_string())
                                .in_body(&face.body.to_string()),
                            format!("body {} has no face {}", face.body, face.face),
                        )
                    })
                    .map_err(at)?;
                *slot = Some((shape, name));
            } else if let LoftSectionDef::Curves { sketch, .. } = section {
                // A sketch on a curved face (mitcad#1768): its curves lie
                // on that face.
                let developed = match ctx.env.feature(*sketch).map(|f| &f.def) {
                    Some(FeatureDef::Sketch(def)) => match &def.plane {
                        SketchPlane::Developed { face, body, .. } => {
                            Some(((**face).clone(), *body))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                if let Some((face, body)) = developed {
                    // A linked sketch's face is on a body of its component
                    // (mitcad#7079), moved as the curves are.
                    let home = ctx.env.feature(*sketch).map(|f| f.component);
                    let linked = ctx.datum_placement(*sketch).map_err(at)?.zip(home);
                    let shapes = match (linked, body) {
                        (Some((_, home)), Some(body)) => {
                            let shape = ctx.body_in(home, body).map_err(at)?;
                            ctx.require_surfaces(body, &shape).map_err(at)?;
                            vec![(body, shape)]
                        }
                        (Some((_, home)), None) => {
                            let mut shapes = ctx.bodies_in(home);
                            shapes.retain(|(uid, shape)| ctx.require_surfaces(*uid, shape).is_ok());
                            shapes
                        }
                        (None, Some(body)) => vec![(body, ctx.surface_body(body).map_err(at)?)],
                        (None, None) => ctx.surface_bodies(),
                    };
                    let (_, mut shape, renamed) =
                        super::sketch::face_body(ctx.kernel, ctx.cut_walls(), &face, shapes)
                            .map_err(at)?;
                    if let Some((transform, _)) = linked {
                        shape = ctx
                            .kernel
                            .transform_shape(&shape, &transform, None)
                            .map_err(|e| at(e.to_string()))?;
                    }
                    *slot = Some((shape, renamed.map_or(face, |found| found.name)));
                }
            } else if let LoftSectionDef::Edges {
                body,
                edges,
                openings,
            } = section
            {
                // A chain of a body's edges (mitcad#2377): the face they all
                // bound, free edges too (mitcad#2395).
                let shape = ctx.surface_body(*body).map_err(at)?;
                let free = free_edge_pieces(ctx, *body, &shape, openings).map_err(at)?;
                // A Tangent end's refusals name its own purpose (mitcad#4438).
                let face = bounded_face(ctx, (*body, &shape), edges, &free, which, tangent)?;
                *slot = Some((shape, face));
            }
        }
        Ok(found)
    }

    /// A surface loft through sections of curves (mitcad#455): each
    /// section's curves one chain, lofted by the kernel's `loft_sheet`;
    /// with end conditions (mitcad#2345) or rails (mitcad#3051) by its
    /// `loft`, the chains as sections, a planar sketch's with its plane. A
    /// point as the first or last section (mitcad#4290) goes to the kernel's
    /// `loft` too, as a point section: the sheet ends in it; so do matching
    /// points and tangency at inner sections (mitcad#4669).
    fn curve_loft<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        let found = self.curve_sections(ctx)?;
        let conditioned = [&self.start_condition, &self.end_condition]
            .into_iter()
            .flatten()
            .any(|condition| condition.imposes());
        // Rails (mitcad#3051): the kernel's loft, which splits the chains
        // where the rails meet them and bends the surface through them.
        let rails = self.resolve_rails(ctx)?;
        // Reverse Edge Pairing (mitcad#4438) goes to the kernel's loft too,
        // which turns the matched chains round.
        if !conditioned
            && rails.is_empty()
            && found.points.is_empty()
            && !self.reverse_pairing
            && self.matching.is_empty()
            && self.inner_tangency.is_empty()
        {
            let sheet = ctx
                .kernel
                .loft_sheet(
                    ctx.uid,
                    &found.chains,
                    self.ruled,
                    self.closed,
                    self.tangent_edges == TangentEdges::Merge,
                )
                .map_err(|e| e.to_string())?;
            return surface_sweeps::output(ctx, vec![sheet]);
        }
        let ends = self.ends(ctx)?;
        let faces = self.perpendicular_faces(ctx)?;
        // Matching points (mitcad#4669), a point section's own point there.
        let matches = self.kernel_matches(ctx, &found.points)?;
        let spec = LoftSpec {
            feature: ctx.uid,
            sections: found.kernel_sections(self.sections.len()),
            ruled: self.ruled,
            closed: self.closed,
            solid: false,
            centerline: None,
            rails: rails.iter().map(Vec::as_slice).collect(),
            start: ends[0],
            end: ends[1],
            centerline_frame: None,
            centerline_parallel: false,
            merge_tangent_edges: self.tangent_edges == TangentEdges::Merge,
            start_face: loft_face(&faces[0]),
            end_face: loft_face(&faces[1]),
            // Reverse Edge Pairing (mitcad#4438).
            reverse_pairing: self.reverse_pairing,
            // A solid loft's of face sections only (mitcad#5928).
            keep_opening: false,
            matches,
            // Tangency at inner sections (mitcad#4669).
            perpendicular_at: self.inner_tangency.clone(),
        };
        let sheet = ctx.kernel.loft(&spec).map_err(|e| e.to_string())?;
        surface_sweeps::output(ctx, vec![sheet])
    }

    /// The sections of a loft of curves as evaluation finds them
    /// (mitcad#455): each section's curves one chain, a planar sketch's
    /// with its plane; points first or last (mitcad#4290).
    fn curve_sections<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<CurveSections, String> {
        let mut sections = Vec::new();
        let mut normals = Vec::new();
        // The point sections by their index (mitcad#4290).
        let mut points: Vec<(usize, [f64; 3])> = Vec::new();
        for (i, section) in self.sections.iter().enumerate() {
            let at = |e: String| format!("section {}: {e}", i + 1);
            if let LoftSectionDef::Point { point } = section {
                points.push((i, ctx.point(point).map_err(at)?));
                continue;
            }
            // A chain of a body's edges (mitcad#2377): its curves joined in
            // order as a path's, named after the edges, free edges after
            // the faces they bound (mitcad#2395); no plane of its own.
            if let LoftSectionDef::Edges {
                body,
                edges,
                openings,
            } = section
            {
                let shape = ctx.surface_body(*body).map_err(at)?;
                let mut pieces = if edges.is_empty() {
                    Vec::new()
                } else {
                    super::path::edge_curves_of(ctx, *body, &shape, edges).map_err(at)?
                };
                pieces.extend(free_edge_pieces(ctx, *body, &shape, openings).map_err(at)?);
                sections.push(super::path::chain(pieces).map_err(at)?);
                normals.push(None);
                continue;
            }
            // A curve feature's curve (mitcad#5021): its pieces in order
            // where the feature has them now, one chain; no plane of its own.
            if let LoftSectionDef::FeatureCurve { feature } = section {
                let pieces =
                    super::sheet_curves::feature_curve_pieces(ctx, *feature).map_err(at)?;
                // In several runs apart it is not one section (mitcad#6788).
                super::intersection_curve::check_continuous(&pieces, &ctx.feature_name(*feature))
                    .map_err(at)?;
                sections.push(super::path::chain(pieces).map_err(at)?);
                normals.push(None);
                continue;
            }
            let Some(curves) = section.sketch_curves() else {
                return Err(at(
                    "a loft of curve sections has only curve sections".to_owned()
                ));
            };
            // A 3D sketch's curves where it has them (mitcad#1550), a linked
            // sketch's where its link shows them (mitcad#7076).
            let (frame, pieces) = curves.curves_in_place(ctx).map_err(at)?;
            let mut chains = super::path::wall_chains(pieces, &frame).map_err(at)?;
            if chains.len() != 1 {
                return Err(at(format!(
                    "the curves make {} chains; a section is one chain",
                    chains.len()
                )));
            }
            sections.push(chains.remove(0));
            let lie = curves_lie(ctx.env.feature(curves.sketch).map(|f| &f.def));
            normals.push((lie == CurvesLie::InPlane).then(|| frame.normal()));
        }
        Ok(CurveSections {
            chains: sections,
            normals,
            points,
        })
    }
}
