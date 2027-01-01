// SPDX-License-Identifier: MIT
//! Extrude: profiles of a sketch swept into a tool body that becomes new
//! bodies or joins, cuts or intersects participant bodies, with these
//! options: two sides, symmetric extents, extents up to an object or
//! through all, a start offset or start object, tapers and thin walls.
//!
//! The operations and profile handling here are shared by the other profile
//! features (revolve, hole).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::base::apply_tool;
use super::curve_loop::{self, ProfileCurves};
use super::effects::names_participants;
use super::path::{self, SketchCurves};
use super::reference::{Across, ExtentObject};
use super::sheet_curves::SheetCurves;
// Surface extrusions (mitcad#455).
use super::surface_sweeps;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, SketchOutput, ToolUse, is_false,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{
    BooleanOp, Bound, ExtrudeFeatureSpec, ExtrudeSide, ExtrudeStart, FaceExtrudeSpec, Kernel,
    SheetLean, SideEnd, Target, ThinWall, WallLocation,
};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::profile::{ProfileRegion, SketchFrame};
use crate::topo::{FaceName, RegionKey};
use crate::transform::Transform;
use mitcad_vec3::dot;

// Thin Extrude of a body face or of body edges (mitcad#3535).
mod thin_source;
pub use thin_source::WallEdges;
// Taper Edges: walls of picked profile edges leaned (mitcad#3910).
mod taper_edges;
pub use taper_edges::{TaperEdgeSet, TaperEdges};
// Body edges as the profile of Extrude and Revolve (mitcad#5020).
mod profile_edges;
pub use profile_edges::ProfileEdges;
pub(crate) use profile_edges::{EdgeProfile, REVOLVE_SURFACE_ONLY};
// What an extrusion reads of its sketch: its regions alone (mitcad#6080).
mod profile_read;
pub use profile_read::ProfileRead;
pub(super) use profile_read::narrow as narrow_profiles;
// New Bodies and New Components: the tool of each selected area
// (mitcad#7513).
mod area_tools;
// The tool made once for the several evaluations of a preview (mitcad#6402).
mod previewed_tools;
pub(crate) use previewed_tools::PreviewedTools;

/// A profile region of a sketch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileRef {
    pub sketch: FeatureUid,
    pub region: RegionKey,
    /// The occurrence the region was picked at when the sketch is of
    /// another component than the feature's (mitcad#3553): the sketch is
    /// read in its component and its frame moved into the feature's
    /// coordinates by the placements at the feature's point of the
    /// timeline ([`crate::links`]). None: a sketch of the feature's own
    /// component, as before; a Sweep's or a Loft's region of a sketch its
    /// path is linked to gets the path's link (mitcad#7083).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<OccurrenceLink>,
    /// The number the body and the component an Extrude or a Revolve makes
    /// of this profile are known by (New Bodies and New Components, mitcad#7513),
    /// whatever the profile's place in the list. The document gives it when
    /// the feature is added or edited and keeps it for the profiles an edit
    /// keeps; profiles of one number are one area. None, and not read, for
    /// every other operation and feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<u32>,
}

impl ProfileRef {
    /// A region of a sketch of the feature's own component.
    pub fn new(sketch: FeatureUid, region: RegionKey) -> Self {
        Self {
            sketch,
            region,
            link: None,
            area: None,
        }
    }

    /// Whether both name the same region at the same place, whatever
    /// numbers they have.
    pub fn same_region(&self, other: &Self) -> bool {
        self.sketch == other.sketch && self.region == other.region && self.link == other.link
    }
}

/// Where the extrusion starts (the start extent).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Start<P = ParamId> {
    /// The sketch plane.
    ProfilePlane,
    /// The profile moved `offset` along the sketch normal (not reversed by
    /// `flip`); the extent is measured from there.
    Offset { offset: P },
    /// The profile projected along the sketch normal onto a plane or a
    /// planar face, moved `offset` along its normal; or onto a curved face
    /// (mitcad#1848) moved `offset` along the sketch normal, each side then
    /// running its distance from the projected outline.
    Object {
        object: Box<ExtentObject>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        offset: Option<P>,
    },
}

// Not derived: that would need P: Default.
#[allow(clippy::derivable_impls)]
impl<P> Default for Start<P> {
    fn default() -> Self {
        Self::ProfilePlane
    }
}

impl<P> Start<P> {
    pub fn is_profile_plane(&self) -> bool {
        matches!(self, Self::ProfilePlane)
    }
}

/// How far the extrusion goes, along the sketch normal (reversed by
/// `flip`). Tapers are angles in radians; a positive taper widens the
/// profile away from the start, a negative one narrows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Extent<P = ParamId> {
    /// One side; a negative distance goes the other way.
    Distance {
        distance: P,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        taper: Option<P>,
    },
    /// Up to an object (moved by `offset`; positive is longer), on one side
    /// or, with `both_sides` (mitcad#6958), as far on the other: every line
    /// of the extrusion is as long behind the start as it is from the start
    /// to the object, whichever side the object lies on; the same taper
    /// both ways.
    ToObject {
        object: Box<ExtentObject>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        offset: Option<P>,
        #[serde(default, skip_serializing_if = "is_false")]
        both_sides: bool,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        taper: Option<P>,
    },
    /// Through all participant bodies (all bodies if none are listed), one
    /// way or both.
    ThroughAll {
        #[serde(default, skip_serializing_if = "is_false")]
        both_sides: bool,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        taper: Option<P>,
    },
    /// One side, up to the first face of the participant bodies (all
    /// bodies if none are listed) that the profile meets in the extrusion
    /// direction, without picking it (To Next, GitHub mitcad/Mitcad#674):
    /// each part of the profile ends at the first face ahead of it. Found
    /// again on every recompute, so it follows the bodies' changes. A part
    /// of the profile that meets no face ahead fails the feature.
    ToNext {
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        taper: Option<P>,
    },
    /// Both ways from the start, `distance` to each side, or in total with
    /// `full_length` (`isFullLength` in .f3d designs); the same taper both ways.
    Symmetric {
        distance: P,
        #[serde(default, skip_serializing_if = "is_false")]
        full_length: bool,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        taper: Option<P>,
    },
    /// Side one along the direction, side two against it, each with its own
    /// extent and taper.
    ///
    /// With `signed` (mitcad#765: what the Extrude panel makes) a side's
    /// distance has a sign: side one ends `d1` along the direction and side
    /// two `d2` against it, so a negative distance ends on the other side's
    /// side and the solid lies between the two ends only (50 and -30: from
    /// 30 to 50 along the direction, not touching the start). The ends must
    /// not meet or cross (`d1 + d2 > 0`). The side that holds the solid
    /// keeps its taper, measured from the start as without the other side's
    /// end; the other side's taper has nothing to shape. Without `signed`
    /// (designs saved before, the imports' features) each side goes its own
    /// way by its distance's size, as the stored designs measure it.
    TwoSides {
        side1: Side<P>,
        side2: Side<P>,
        #[serde(default, skip_serializing_if = "is_false")]
        signed: bool,
    },
}

/// The extent of one side of a two-sided extrusion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Side<P = ParamId> {
    Distance {
        distance: P,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        taper: Option<P>,
    },
    ToObject {
        object: Box<ExtentObject>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        offset: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        taper: Option<P>,
    },
    ThroughAll {
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        taper: Option<P>,
    },
    /// Up to the first face of the bodies this side meets (see
    /// [`Extent::ToNext`]).
    ToNext {
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        taper: Option<P>,
    },
}

/// A thin extrusion: walls along the profile curves instead of the regions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thin<P = ParamId> {
    /// Side 1 lies away from the region's material (outside the outer
    /// boundary, into holes), side 2 towards it. Along `curves`, side 1
    /// lies outside a closed chain and to the right of an open one (see
    /// [`path::wall_chains`] for which way it runs), side 2 inside or to
    /// its left.
    pub location: WallLocation,
    /// The thickness (on side 1 for a wall on both sides).
    pub thickness: P,
    /// The thickness on side 2 of a wall on both sides (`both`).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub thickness2: Option<P>,
    /// The wall of side two of a two-sided extent when it differs.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub side2: Option<ThinSide<P>>,
    /// Walls along these sketch curves, open chains or closed loops,
    /// instead of along the profiles' boundaries (mitcad#463); the
    /// extrusion then has no profiles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curves: Option<SketchCurves>,
    /// Walls along these edges of a body lying in one plane, open chains
    /// or closed loops (mitcad#3535, [`WallEdges`]), as along sketch
    /// curves; the extrusion then has no profiles, face or curves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edges: Option<WallEdges>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThinSide<P = ParamId> {
    pub location: WallLocation,
    pub thickness: P,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub thickness2: Option<P>,
}

/// The Operation setting. A new component makes new bodies in a new
/// component placed in the feature's own (F6). The last two are Extrude's
/// and Revolve's alone (mitcad#7513): the definitions of the other features refuse them
/// in words as they are read (`features::refuse_per_area`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    NewBody,
    Join,
    Cut,
    Intersect,
    NewComponent,
    /// A body of its own for each selected area, touching ones too.
    NewBodies,
    /// A component of its own for each selected area, its body in it.
    NewComponents,
}

impl Operation {
    pub fn makes_bodies(self) -> bool {
        matches!(
            self,
            Self::NewBody | Self::NewComponent | Self::NewBodies | Self::NewComponents
        )
    }

    /// Whether each selected area makes a body or a component of its own
    /// (mitcad#7513).
    pub fn per_area(self) -> bool {
        matches!(self, Self::NewBodies | Self::NewComponents)
    }

    /// Whether the bodies go into a component, or components, of their own.
    pub fn makes_components(self) -> bool {
        matches!(self, Self::NewComponent | Self::NewComponents)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtrudeDef<P = ParamId> {
    /// Regions of one sketch, a set (see `selected_regions`); none for
    /// thin walls along curves.
    #[serde(
        default,
        deserialize_with = "profile_set",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub profiles: Vec<ProfileRef>,
    #[serde(
        default = "Default::default",
        skip_serializing_if = "Start::is_profile_plane"
    )]
    pub start: Start<P>,
    pub extent: Extent<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub thin: Option<Thin<P>>,
    /// Reverses the direction (the sketch normal by default).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    pub operation: Operation,
    /// The bodies a Join, Cut or Intersect works on; empty for all bodies.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<BodyUid>,
    /// Cut targets; retained as dormant editor choices for other operations.
    /// None preserves the legacy component-local participant behavior exactly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_scope: Option<super::extrude_scope::CutScope>,
    /// Bodies of other components that the extrusion's objects are or are
    /// faces of (mitcad#104, as a combine's `tool_links`): each is read in
    /// its component and moved into the extrusion's coordinates by the
    /// placements at its point of the timeline.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub object_links: BTreeMap<BodyUid, OccurrenceLink>,
    /// A surface extrusion (mitcad#455, `surface_sweeps.rs`): walls without
    /// caps, a new surface body; not thin.
    #[serde(default, skip_serializing_if = "is_false")]
    pub surface: bool,
    /// Sketch curves a surface extrusion sweeps beside or instead of the
    /// profiles: open chains or closed loops. A 3D sketch's curves out of
    /// its sketch plane only along a `direction` (mitcad#2829): each is
    /// swept straight along it where it lies; so are its listed reference
    /// curves (mitcad#2856), each where its source's curve lies. Or a
    /// curve feature's curve (`{"feature": "F7"}`, mitcad#5021), along a
    /// `direction` only, where the feature has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curves: Option<SheetCurves>,
    /// The profiles wrapped onto this cylindrical or conical face (mitcad#473),
    /// as an emboss wraps them, and grown along its normals by the distance:
    /// out of the material, or into it with `flip` or a negative distance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<super::reference::FaceRef>,
    /// A planar face of a body as the profile instead of sketch regions
    /// (mitcad#535): its bounded area, holes kept, swept along its outward
    /// normal (reversed by `flip` or a negative distance), found by its
    /// topological name on every recompute. The extents of sketch profiles
    /// (mitcad#2033): distances, up to an object (a plane, a face, a body, a
    /// point or a line, of the face's own body or another one) with its
    /// offset, through all, on one side, symmetric or two sides, with their
    /// tapers (up to an object only along the face's normal); along
    /// `direction` when given (mitcad#541; a curved face only along a
    /// direction, without a taper or offset); from the face or an offset
    /// from it; no thin walls, surface, curves, wrap or `cut_scope`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_face: Option<super::reference::FaceRef>,
    /// The direction the profiles are extruded along instead of the sketch
    /// normal (mitcad#539): a fixed vector of any length but zero, not in
    /// the sketch plane, reversed by `flip`. Distances are measured along
    /// it; a taper grows the profile in its plane by `d tan(taper)` at
    /// distance `d`. Not with a start object or wrap; with a face profile
    /// (mitcad#541) not in the face's plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<[f64; 3]>,
    /// The walls a cut leaves in a folded sheet's material (mitcad#3088,
    /// [`SheetWalls`]); only with the operation `cut`. None (designs before
    /// it): walls square to the material in the bends the cut crosses
    /// (mitcad#1628), elsewhere the cutter's own walls, the sheet meaning
    /// lost where they are not square to the material.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet_walls: Option<SheetWalls>,
    /// The sketch profiles offset in their sketch plane before the solid
    /// is built (mitcad#3211, [`super::profile_offset`]): outward, or
    /// inward; the sketch keeps its curves. Only with sketch profiles of a
    /// solid extrusion on a planar sketch, or a planar `profile_face`
    /// (mitcad#3903: the face's area offset in its plane before the sweep,
    /// its holes shrinking outward and growing inward), not with thin
    /// walls, a surface or wrap. None, or a distance of zero: the profiles
    /// as they are.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub profile_offset: Option<super::profile_offset::ProfileOffset<P>>,
    /// A profile of sketch curves of one sketch or several instead of
    /// profile regions (mitcad#3212, `curve_loop.rs`): the curves cut at
    /// the joins that close them and joined end to end. A solid extrusion
    /// takes the areas their closed loops bound in the plane of the first
    /// entry's sketch, as that sketch's profiles; a surface extrusion
    /// sweeps their loops and open chains. No `profiles`, `curves`,
    /// `profile_face`, `wrap` or thin walls along curves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile_curves: Vec<ProfileCurves>,
    /// A surface extrusion's `curves` run the way they were drawn (each
    /// chain as its first listed curve), whichever way they bend, so its
    /// faces face as the curves run (mitcad#3448: the side other programs'
    /// extrusions of the same curves face). Off: each open chain runs so
    /// that it bends to the left about the sketch normal, a closed one
    /// counter-clockwise (as thin walls). Only with `surface` and `curves`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub curves_as_drawn: bool,
    /// Taper Edges (mitcad#3910, [`TaperEdges`]): the walls of picked
    /// profile edges lean, each set by the side's taper or its own angle,
    /// the other walls stay straight. None, or None for a side: all of the
    /// side's walls lean by its taper.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub taper_edges: Option<TaperEdges<P>>,
    /// Edges of one body as the profile instead of profiles, a face,
    /// profile curves or sketch curves (mitcad#5020, [`ProfileEdges`]):
    /// closed loops in one plane bound regions (a loop inside another its
    /// hole) extruded as a sketch's, or swept as a surface with `surface`;
    /// open chains or chains in no one plane only with `surface`, those in
    /// no plane along `direction`. Found by their topological names on
    /// every recompute; no thin walls, wrap, start object, Taper Edges or
    /// `cut_scope`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_edges: Option<ProfileEdges>,
    /// Keep Appearances of a join (mitcad#5763): where the join merges
    /// several existing bodies into one, the faces of the bodies merged
    /// into it keep their looks (as Combine's, mitcad#5759). Left out or
    /// false: the joined body shows its own look alone. A cut, an
    /// intersection or a new body brings no other body's faces.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_appearances: bool,
    /// Whether a one-sided extent up to an object goes toward the object
    /// moved by its offset, as MitCad did before 0.97, not toward the object
    /// where it lies itself (mitcad#6978); a body face's own sweep never
    /// turned round then, and with it does not (mitcad#7495). Set on the
    /// extrusions of a design saved then when it is read
    /// (`file/extrude_directions.rs`, mitcad#7491), so that they end where
    /// they did; kept by an edit that leaves it out
    /// ([`ExtrudeDef::settle_direction`]). None or false: the object itself
    /// decides, as for every new extrusion. The file has it at its top
    /// level, not here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction_by_offset: Option<bool>,
    /// Whether `profile_face`, named by the first of a face's pieces
    /// (`…#0`, `…#0#0`), is the whole face where no such piece is there and a
    /// join made the face of pieces (W-847): an older design named a whole
    /// face so. Set on the extrusions of such a design when it is read
    /// (`file/whole_profile_faces.rs`), kept by an edit that keeps the face
    /// ([`ExtrudeDef::settle_whole_face`]). None or false: a piece that is
    /// gone fails the feature. The file has it at its top level, not here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whole_profile_face: Option<bool>,
    /// New Bodies and New Components of picked curves or body edges
    /// (mitcad#7513): the number of the area each belongs to, in the order
    /// they are listed (`thin.curves`, `thin.edges`, `profile_edges`, or
    /// the curves of `profile_curves` one entry after the other). Given by
    /// the document as [`ProfileRef::area`] is; empty for profiles and
    /// other operations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<u32>,
    /// The number the next new area gets when it is past the largest in
    /// use, so that a new area never takes the bodies and the component of
    /// one that was removed. Zero: one more than the largest in use.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub next_area: u32,
}

pub(super) fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// The walls an ordinary cut leaves in a folded sheet's material
/// (mitcad#3088, `crate::sheet::adapt`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetWalls {
    /// Rebuilt through the thickness square to the local sheet faces: the
    /// material the cutter removed on either surface of each flat face and
    /// bend is removed through the whole thickness, so nothing of the
    /// sheet is left inside the cutter and the sheet keeps its Flat
    /// Pattern. A cut that does not go through the material is refused.
    Square,
    /// The cutter's own walls, as the cut makes them: where they are not
    /// square to the material the body is no longer sheet metal, and its
    /// Flat Pattern names that reason.
    Cutter,
}

type Mapper<'a, P, Q, E> = dyn FnMut(&str, &P) -> Result<Q, E> + 'a;

fn map_option<P, Q, E>(
    slot: &str,
    value: &Option<P>,
    f: &mut Mapper<'_, P, Q, E>,
) -> Result<Option<Q>, E> {
    value.as_ref().map(|v| f(slot, v)).transpose()
}

impl<P> Side<P> {
    // Written by hand: the side maps by its kind under its prefix.
    fn map_params<Q, E>(&self, prefix: &str, f: &mut Mapper<'_, P, Q, E>) -> Result<Side<Q>, E> {
        let slot = |field: &str| format!("{prefix}.{field}");
        Ok(match self {
            Self::Distance { distance, taper } => Side::Distance {
                distance: f(&slot("distance"), distance)?,
                taper: map_option(&slot("taper"), taper, f)?,
            },
            Self::ToObject {
                object,
                offset,
                taper,
            } => Side::ToObject {
                object: object.clone(),
                offset: map_option(&slot("offset"), offset, f)?,
                taper: map_option(&slot("taper"), taper, f)?,
            },
            Self::ThroughAll { taper } => Side::ThroughAll {
                taper: map_option(&slot("taper"), taper, f)?,
            },
            Self::ToNext { taper } => Side::ToNext {
                taper: map_option(&slot("taper"), taper, f)?,
            },
        })
    }
}

impl<P> ExtrudeDef<P> {
    pub const TYPE: &'static str = "extrude";
    pub const BASE_NAME: &'static str = "Extrude";

    /// Saved targets have no effect until the operation is Cut again.
    pub(crate) fn active_cut_scope(&self) -> Option<&super::extrude_scope::CutScope> {
        (self.operation == Operation::Cut)
            .then_some(self.cut_scope.as_ref())
            .flatten()
    }

    /// The candidates of the cut's `scope`: a side To Next ends at the
    /// first body of any component it reaches, so it reads every candidate;
    /// otherwise a saved explicit scope reads only what it names
    /// (mitcad#4588, `CutScope::discover`).
    fn scope_discovery<K: crate::kernel::Kernel>(
        &self,
        scope: &super::extrude_scope::CutScope,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<super::extrude_scope::Discovery<K::Shape>, String> {
        if self.to_next() {
            scope.discover_every(ctx)
        } else {
            scope.discover(ctx)
        }
    }

    // Written by hand: start, extent and thin map by their kind (`extent.distance`).
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<ExtrudeDef<Q>, E> {
        let start = match &self.start {
            Start::ProfilePlane => Start::ProfilePlane,
            Start::Offset { offset } => Start::Offset {
                offset: f("start.offset", offset)?,
            },
            Start::Object { object, offset } => Start::Object {
                object: object.clone(),
                offset: map_option("start.offset", offset, f)?,
            },
        };
        let extent = match &self.extent {
            Extent::Distance { distance, taper } => Extent::Distance {
                distance: f("extent.distance", distance)?,
                taper: map_option("extent.taper", taper, f)?,
            },
            Extent::ToObject {
                object,
                offset,
                both_sides,
                taper,
            } => Extent::ToObject {
                object: object.clone(),
                offset: map_option("extent.offset", offset, f)?,
                both_sides: *both_sides,
                taper: map_option("extent.taper", taper, f)?,
            },
            Extent::ThroughAll { both_sides, taper } => Extent::ThroughAll {
                both_sides: *both_sides,
                taper: map_option("extent.taper", taper, f)?,
            },
            Extent::ToNext { taper } => Extent::ToNext {
                taper: map_option("extent.taper", taper, f)?,
            },
            Extent::Symmetric {
                distance,
                full_length,
                taper,
            } => Extent::Symmetric {
                distance: f("extent.distance", distance)?,
                full_length: *full_length,
                taper: map_option("extent.taper", taper, f)?,
            },
            Extent::TwoSides {
                side1,
                side2,
                signed,
            } => Extent::TwoSides {
                side1: side1.map_params("extent.side1", f)?,
                side2: side2.map_params("extent.side2", f)?,
                signed: *signed,
            },
        };
        let thin = match &self.thin {
            None => None,
            Some(thin) => Some(Thin {
                location: thin.location,
                thickness: f("thin.thickness", &thin.thickness)?,
                thickness2: map_option("thin.thickness2", &thin.thickness2, f)?,
                side2: match &thin.side2 {
                    None => None,
                    Some(side) => Some(ThinSide {
                        location: side.location,
                        thickness: f("thin.side2.thickness", &side.thickness)?,
                        thickness2: map_option("thin.side2.thickness2", &side.thickness2, f)?,
                    }),
                },
                curves: thin.curves.clone(),
                edges: thin.edges.clone(),
            }),
        };
        Ok(ExtrudeDef {
            profiles: self.profiles.clone(),
            start,
            extent,
            thin,
            flip: self.flip,
            operation: self.operation,
            participants: self.participants.clone(),
            cut_scope: self.cut_scope.clone(),
            object_links: self.object_links.clone(),
            surface: self.surface,
            curves: self.curves.clone(),
            wrap: self.wrap.clone(),
            profile_face: self.profile_face.clone(),
            direction: self.direction,
            sheet_walls: self.sheet_walls,
            profile_offset: self
                .profile_offset
                .as_ref()
                .map(|offset| offset.map_params(f))
                .transpose()?,
            profile_curves: self.profile_curves.clone(),
            curves_as_drawn: self.curves_as_drawn,
            taper_edges: self
                .taper_edges
                .as_ref()
                .map(|edges| edges.map_params(f))
                .transpose()?,
            profile_edges: self.profile_edges.clone(),
            keep_appearances: self.keep_appearances,
            direction_by_offset: self.direction_by_offset,
            whole_profile_face: self.whole_profile_face,
            areas: self.areas.clone(),
            next_area: self.next_area,
        })
    }

    /// The offset of a one-sided extent up to an object: the extrusions it
    /// could send away from the object before MitCad 0.97
    /// (`direction_by_offset`), a body face's own sweep too (mitcad#7495).
    /// None for every other one.
    pub(crate) fn directing_offset(&self) -> Option<&P> {
        match &self.extent {
            Extent::ToObject {
                offset,
                both_sides: false,
                ..
            } => offset.as_ref(),
            _ => None,
        }
    }

    /// Gives an edited extrusion without `direction_by_offset` what the one
    /// it replaces (`before`) had (mitcad#7491): an edit of an older
    /// design's extrusion keeps the way it goes. One added has none, and
    /// false is written as none.
    pub(crate) fn settle_direction<Q>(&mut self, before: Option<&ExtrudeDef<Q>>) {
        if self.direction_by_offset.is_none() {
            self.direction_by_offset = before.and_then(|b| b.direction_by_offset);
        }
        self.direction_by_offset = self.direction_by_offset.filter(|by_offset| *by_offset);
    }

    /// Whether `profile_face` is named as the first of a face's pieces: with
    /// numbers, all of them zero (W-847).
    pub(crate) fn face_named_by_first_piece(&self) -> bool {
        self.profile_face
            .as_ref()
            .is_some_and(|face| super::renamed::is_first_piece(&face.face))
    }

    /// Gives an edited extrusion without `whole_profile_face` what the one it
    /// replaces (`before`) had, where the face is the same (W-847); false is
    /// written as none.
    pub(crate) fn settle_whole_face<Q>(&mut self, before: Option<&ExtrudeDef<Q>>) {
        if self.whole_profile_face.is_none() {
            self.whole_profile_face = before
                .filter(|b| b.profile_face == self.profile_face)
                .and_then(|b| b.whole_profile_face);
        }
        let named = self.face_named_by_first_piece();
        self.whole_profile_face = self.whole_profile_face.filter(|whole| *whole && named);
    }

    /// The sketch of the profiles (or of the curves thin walls follow or a
    /// surface extrusion sweeps); none for a body face's extrusion.
    pub fn sketch(&self) -> Option<FeatureUid> {
        self.profiles
            .first()
            .map(|p| p.sketch)
            .or_else(|| self.wall_curves().map(|c| c.sketch))
            .or_else(|| self.curves.as_ref().and_then(SheetCurves::sketch))
            .or_else(|| self.profile_curves.first().map(|c| c.sketch))
    }

    /// The curves thin walls follow instead of the profiles' boundaries.
    pub fn wall_curves(&self) -> Option<&SketchCurves> {
        self.thin.as_ref().and_then(|t| t.curves.as_ref())
    }

    /// The distances of a two-sided extent, side one's and side two's: none
    /// for a side up to an object or through all, nor for other extents.
    pub fn two_side_distances(&self) -> [Option<&P>; 2] {
        fn distance<P>(side: &Side<P>) -> Option<&P> {
            match side {
                Side::Distance { distance, .. } => Some(distance),
                _ => None,
            }
        }
        match &self.extent {
            Extent::TwoSides { side1, side2, .. } => [distance(side1), distance(side2)],
            _ => [None, None],
        }
    }

    /// Whether a side runs To Next (GitHub mitcad/Mitcad#674): up to the
    /// first face of the bodies it meets.
    pub fn to_next(&self) -> bool {
        match &self.extent {
            Extent::ToNext { .. } => true,
            Extent::TwoSides { side1, side2, .. } => {
                matches!(side1, Side::ToNext { .. }) || matches!(side2, Side::ToNext { .. })
            }
            _ => false,
        }
    }

    /// Whether the extent is two-sided with signed distances (mitcad#765).
    pub fn signed_two_sides(&self) -> bool {
        matches!(self.extent, Extent::TwoSides { signed: true, .. })
    }

    /// The objects the extrusion starts from or runs to.
    fn objects(&self) -> Vec<&ExtentObject> {
        let mut objects: Vec<&ExtentObject> = Vec::new();
        if let Start::Object { object, .. } = &self.start {
            objects.push(object);
        }
        match &self.extent {
            Extent::ToObject { object, .. } => objects.push(object),
            Extent::TwoSides { side1, side2, .. } => {
                for side in [side1, side2] {
                    if let Side::ToObject { object, .. } = side {
                        objects.push(object);
                    }
                }
            }
            _ => {}
        }
        objects
    }
}

/// The references of profiles: their sketch.
pub(crate) fn profile_references(profiles: &[ProfileRef], references: &mut References) {
    for profile in profiles {
        references.feature(profile.sketch);
    }
}

/// Profile references as the set they stand for (mitcad#199): a reference
/// listed again adds nothing and is dropped, the first one kept in its
/// place.
pub(crate) fn distinct_profiles(profiles: Vec<ProfileRef>) -> Vec<ProfileRef> {
    let mut distinct: Vec<ProfileRef> = Vec::new();
    for profile in profiles {
        if !distinct.iter().any(|p| p.same_region(&profile)) {
            distinct.push(profile);
        }
    }
    distinct
}

/// Reads the `profiles` of a definition as a set ([`distinct_profiles`]):
/// a list with a reference twice, as selection plumbing could give, is the
/// feature it means and not an invalid one.
pub(crate) fn profile_set<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<ProfileRef>, D::Error> {
    Vec::<ProfileRef>::deserialize(deserializer).map(distinct_profiles)
}

/// Checks that the profiles are regions of one sketch before the feature.
/// Region keys depend on the solved geometry, so evaluation finds them (or
/// the best match when the sketch changed, see
/// [`SketchOutput::resolve_region`]). A region referenced more than once is
/// no error: the references are a set (`selected_regions`).
pub(crate) fn check_profiles(
    ctx: &CheckContext<'_>,
    profiles: &[ProfileRef],
) -> Result<(), String> {
    let Some(first) = profiles.first() else {
        return Err("no profiles selected".to_owned());
    };
    ctx.profile_sketch(first.sketch)?;
    if profiles.iter().any(|p| p.sketch != first.sketch) {
        return Err("the profiles must come from one sketch".to_owned());
    }
    one_place_per_sketch(profiles)
}

/// Each sketch of the profiles seen at one place (mitcad#3553): regions of
/// one sketch picked at two occurrences of its component would lie in two
/// different planes.
pub(crate) fn one_place_per_sketch(profiles: &[ProfileRef]) -> Result<(), String> {
    for (i, p) in profiles.iter().enumerate() {
        if profiles[..i]
            .iter()
            .any(|q| q.sketch == p.sketch && q.link != p.link)
        {
            return Err(
                "the profiles of one sketch must be picked at one place of the design".to_owned(),
            );
        }
    }
    Ok(())
}

/// The link of the profiles of `sketch` among `profiles` (mitcad#3553;
/// [`one_place_per_sketch`] keeps it to one), None for a sketch of the
/// feature's own component.
pub(crate) fn sketch_link(profiles: &[ProfileRef], sketch: FeatureUid) -> Option<&OccurrenceLink> {
    profiles
        .iter()
        .find(|p| p.sketch == sketch)
        .and_then(|p| p.link.as_ref())
}

/// The evaluated sketch of a profile reference in the feature's
/// coordinates (mitcad#3553): a sketch of the feature's own component as
/// it is; one of another component, through the reference's link, read in
/// that component with its frame moved by the placements at this point of
/// the timeline (its regions are in its own plane coordinates, so they
/// follow). Fails, without trying another occurrence, when the occurrence
/// the region was picked at is gone or no longer shows the sketch's
/// component. A reference without a link to a sketch of another component
/// is seen through the link the feature's `datum_links` keep for the sketch
/// (a sweep's path along its curves, mitcad#7076).
pub(crate) fn profile_sketch<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    profile: &ProfileRef,
) -> Result<Arc<SketchOutput>, String> {
    let link = match &profile.link {
        Some(link) => Some(link.clone()),
        None => ctx.link_elsewhere(profile.sketch),
    };
    ctx.linked_sketch(profile.sketch, link.as_ref())
}

/// Checks the participant bodies of an operation.
pub(crate) fn check_participants(
    ctx: &CheckContext<'_>,
    operation: Operation,
    participants: &[BodyUid],
) -> Result<(), String> {
    if operation.makes_bodies() && !participants.is_empty() {
        return Err("a new body has no participant bodies".to_owned());
    }
    for (i, body) in participants.iter().enumerate() {
        if participants[..i].contains(body) {
            return Err(format!("body {body} is listed more than once"));
        }
        ctx.body(*body)?;
    }
    Ok(())
}

/// The area profile references select in an evaluated sketch (mitcad#199),
/// as the regions handed to the kernel; preview and evaluation both use it.
///
/// A selectable area is one profile region: a face of the planar
/// arrangement of the sketch's curves, with its holes, as the view shows
/// and highlights it (a ring between two circles is one region, the disc
/// inside it another). The selected area is the odd/even (XOR) composition
/// of the selected regions: covered by an odd number of them it is
/// extruded. Regions of one sketch never overlap, so that is each selected
/// region once, in the order first listed, whatever the order or
/// repetition of the list; a hole of a region stays a hole unless the
/// region filling it is selected too (then the two fuse, as touching
/// regions do). Toggling is the application's: a click on a selected
/// region takes its reference out instead of listing it again.
///
/// Each reference finds its regions by its key; when the sketch changed,
/// the regions inside the outline its key traces now (the region renamed,
/// or all its pieces when the change split it), else the best match (see
/// [`SketchOutput::found`]; the main region keeps the referenced key, so
/// the faces made from it keep their names). Two references that find the
/// same region, such as a key listed twice or an old key and the current
/// one, use it once. A stored piece of a face sketch's area (its key found
/// exactly among the pieces the face's edges cut, `OwnRegions::earlier`)
/// that lies in a region another reference finds is left out, so that the
/// composition does not take it out of that region (mitcad#4410).
/// Err: the first reference that finds no region.
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn selected_regions<'a>(
    sketch: &SketchOutput,
    profiles: &'a [ProfileRef],
) -> Result<Vec<ProfileRegion>, &'a ProfileRef> {
    found_regions(sketch, profiles, "").map(|(regions, _)| regions)
}

/// The regions of `found_regions` and the warnings of the references found
/// under other keys, each with the reference it is about.
pub(crate) type FoundRegionsOf<'a> = (Vec<ProfileRegion>, Vec<(String, &'a ProfileRef)>);

/// `selected_regions` with the warnings of the references found under
/// other keys (`FoundRegions::warning`, for the sketch named `name`), each
/// with the reference it is about.
pub(crate) fn found_regions<'a>(
    sketch: &SketchOutput,
    profiles: &'a [ProfileRef],
    name: &str,
) -> Result<FoundRegionsOf<'a>, &'a ProfileRef> {
    let mut regions: Vec<ProfileRegion> = Vec::new();
    let mut warnings = Vec::new();
    let mut exact = true;
    for p in profiles {
        let found = sketch.found(&p.region).ok_or(p)?;
        exact &= found.exact;
        warnings.extend(found.warning(&p.region, name).map(|w| (w, p)));
        for region in found.profiles(&p.region) {
            if !regions.iter().any(|r| r.loops == region.loops) {
                regions.push(region);
            }
        }
    }
    if !exact {
        add_found_together(sketch, profiles, &mut regions);
    }
    without_pieces_within(sketch, &mut regions);
    Ok((regions, warnings))
}

/// Adds to `regions` (those `profiles` found one by one, each once) the
/// regions that references picked together find together (mitcad#5891):
/// the references whose regions bordered each other when they were picked
/// (their keys share a segment), traced as the one outline they made
/// ([`SketchOutput::found_together`]). A slot that a crossing curve cut in
/// two, both pieces picked, keeps both when a change takes the curve
/// across the slot the other way: the piece whose own key no longer
/// traces an outline finds the other piece alone, and the slot's end
/// would be lost. A reference picked alone (a part of an area on purpose)
/// finds what it found before.
pub(super) fn add_found_together(
    sketch: &SketchOutput,
    profiles: &[ProfileRef],
    regions: &mut Vec<ProfileRegion>,
) {
    fn root(group: &mut [usize], mut at: usize) -> usize {
        while group[at] != at {
            group[at] = group[group[at]];
            at = group[at];
        }
        at
    }
    let keys: Vec<&RegionKey> = profiles
        .iter()
        .map(|p| &p.region)
        .filter(|k| k.text().is_none())
        .collect();
    // The references that bordered each other, grouped (union-find).
    let mut group: Vec<usize> = (0..keys.len()).collect();
    for (i, first) in keys.iter().enumerate() {
        for (j, second) in keys.iter().enumerate().skip(i + 1) {
            if first.segments().any(|s| second.segments().any(|t| s == t)) {
                let (a, b) = (root(&mut group, i), root(&mut group, j));
                group[a] = b;
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<&RegionKey>> = BTreeMap::new();
    for (i, key) in keys.iter().enumerate() {
        let at = root(&mut group, i);
        groups.entry(at).or_default().push(*key);
    }
    for members in groups.values().filter(|m| m.len() > 1) {
        let Some(together) = sketch.found_together(members) else {
            continue;
        };
        for region in together {
            if !regions.iter().any(|r| r.loops == region.profile.loops) {
                regions.push(region.profile.clone());
            }
        }
    }
}

/// Leaves out of `regions` (the regions a feature's references found in
/// `sketch`, each once) every stored piece of a face sketch's area that lies
/// inside another of them ([`SketchOutput::piece_within`], mitcad#4410):
/// a face's piece of an area that another reference finds whole now (the
/// face changed) is in that area, and the feature takes the area alone.
/// The one rule of every consumer that takes several references of one
/// sketch together: Extrude and the profile features of [`found_regions`],
/// the sheet's Face and Flange, and the folded sheet's cuts and perforation
/// (mitcad#4490).
pub(crate) fn without_pieces_within(sketch: &SketchOutput, regions: &mut Vec<ProfileRegion>) {
    let covered: Vec<bool> = regions
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            regions
                .iter()
                .enumerate()
                .any(|(j, area)| i != j && sketch.piece_within(piece, area))
        })
        .collect();
    let mut covered = covered.into_iter();
    regions.retain(|_| !covered.next().unwrap_or(false));
}

/// The error of a profile reference that finds no region in the sketch
/// named `name`: a whole text (mitcad#4339) whose text has no letters now
/// (an empty text, or the text deleted), else a region the sketch has
/// nothing like.
pub(crate) fn no_profile(name: &str, region: &RegionKey) -> String {
    if region.text().is_some() {
        format!("the text picked in {name} has no letters")
    } else {
        format!("{name} has no profile {region}")
    }
}

/// The evaluated sketch of the profiles and the regions they select
/// (`selected_regions`). A reference found under other keys warns
/// (`region r{…} found as r{…} + r{…} after a change in Sketch1`), as
/// renamed faces do (mitcad#272, mitcad#407); its notice has the regions
/// as places of the sketch (mitcad#1334).
pub(crate) fn profile_regions<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    profiles: &[ProfileRef],
) -> Result<(Arc<SketchOutput>, Vec<ProfileRegion>), String> {
    let found = profile_regions_on_faces(ctx, profiles)?;
    // A sketch on a curved face's profiles lie on the face (mitcad#1768):
    // Extrude and Emboss take them, along the face's normals.
    refuse_curved(ctx, profiles, &found.0)?;
    Ok(found)
}

/// Refuses the profiles of a sketch on a curved face, for a feature that
/// takes those of a plane alone.
pub(super) fn refuse_curved<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    profiles: &[ProfileRef],
    sketch: &SketchOutput,
) -> Result<(), String> {
    if sketch.developed.is_none() {
        return Ok(());
    }
    let name = profiles
        .first()
        .map(|p| ctx.feature_name(p.sketch))
        .unwrap_or_default();
    Err(format!(
        "{name} lies on a curved face: only Extrude and Emboss take its profiles"
    ))
}

/// [`profile_regions`] of a sketch on a plane or on a cylindrical or
/// conical face (mitcad#1768): Extrude and Emboss raise or sink the latter's
/// along the face's normals (`SketchOutput::developed`).
pub(crate) fn profile_regions_on_faces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    profiles: &[ProfileRef],
) -> Result<(Arc<SketchOutput>, Vec<ProfileRegion>), String> {
    let first = profiles.first().ok_or("no profiles selected")?;
    let sketch_uid = first.sketch;
    // Through the link of the occurrence the regions were picked at
    // (mitcad#3553); `check_profiles` keeps them to one.
    let sketch = profile_sketch(ctx, first)?;
    let name = ctx.feature_name(sketch_uid);
    let (regions, warnings) =
        found_regions(&sketch, profiles, &name).map_err(|p| no_profile(&name, &p.region))?;
    for (warning, p) in warnings {
        let place = crate::notice::NoticePlace::region_of(p.sketch, p.region.to_string());
        ctx.warn_at(warning, vec![place]);
    }
    Ok((sketch, regions))
}

/// The bodies an operation works on: none for new bodies, the listed ones,
/// or all. Mesh bodies are left out of all bodies and refused when listed
/// (mitcad#399).
pub(crate) fn participant_bodies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    operation: Operation,
    participants: &[BodyUid],
) -> Result<Vec<(BodyUid, K::Shape)>, String> {
    if operation.makes_bodies() {
        Ok(Vec::new())
    } else if participants.is_empty() {
        Ok(ctx.surface_bodies())
    } else {
        participants
            .iter()
            .map(|uid| ctx.surface_body(*uid).map(|shape| (*uid, shape)))
            .collect()
    }
}

/// Applies the operation with the tool to the participants (see
/// `base::apply_tool`). `what` names the tool in errors
/// ("extrusion").
pub(crate) fn apply_operation<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    operation: Operation,
    participants: Vec<(BodyUid, K::Shape)>,
    tool: K::Shape,
    what: &str,
) -> Result<FeatureOutput<K::Shape>, String> {
    let mut output = FeatureOutput {
        tool: Some(tool.clone()),
        ..FeatureOutput::default()
    };
    let op = match operation {
        // (New Bodies and New Components take each area's tool alone,
        // `areas.rs`: no feature hands them one tool of all.)
        Operation::NewBody
        | Operation::NewComponent
        | Operation::NewBodies
        | Operation::NewComponents => {
            for solid in ctx.kernel.solids(&tool).map_err(|e| e.to_string())? {
                output.changes.push(BodyChange::Set(ctx.new_body(), solid));
            }
            return Ok(output);
        }
        Operation::Join => BooleanOp::Join,
        Operation::Cut => BooleanOp::Cut,
        Operation::Intersect => BooleanOp::Intersect,
    };
    output.changes = apply_tool(ctx, op, &participants, &tool, what)?;
    Ok(output)
}

impl FeatureInfo for ExtrudeDef {
    fn references(&self) -> References {
        let mut references = References::default();
        profile_references(&self.profiles, &mut references);
        if let Some(curves) = self.wall_curves() {
            curves.add_references(&mut references);
        }
        // Body edges the walls follow (mitcad#3535).
        if let Some(edges) = self.wall_edges() {
            edges.add_references(&mut references);
        }
        if let Some(curves) = &self.curves {
            curves.add_references(&mut references);
        }
        curve_loop::add_references(&self.profile_curves, &mut references);
        for body in &self.participants {
            references.body(*body);
        }
        for object in self.objects() {
            object.add_references(&mut references);
        }
        // A cut scope's excluded bodies are no references (mitcad#1236):
        // they name what the cut leaves alone.
        if let Some(face) = &self.wrap {
            face.add_references(&mut references);
        }
        // A body face as the profile (mitcad#535): its body and the
        // features its name refers to.
        if let Some(face) = &self.profile_face {
            face.add_references(&mut references);
        }
        // Taper Edges' body edges (mitcad#3910), of the face's body or of
        // the body whose edges thin walls follow (mitcad#4001).
        if let Some(edges) = &self.taper_edges {
            let body = self
                .profile_face
                .as_ref()
                .map(|f| f.body)
                .or_else(|| self.wall_edges().map(|e| e.body));
            edges.add_references(body, &mut references);
        }
        // A profile of body edges (mitcad#5020): their body and edges.
        if let Some(edges) = &self.profile_edges {
            edges.add_references(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.operation.per_area() {
            super::areas::check(self.surface, self.profile_face.is_some())?;
        }
        if self.sheet_walls.is_some() && self.operation != Operation::Cut {
            return Err("only a cut chooses the walls it leaves in sheet metal".to_owned());
        }
        if let Some(face) = &self.profile_face {
            check_face_profile(self, ctx, face)?;
        }
        // Thin walls along a body's edges (mitcad#3535).
        if let Some(edges) = self.wall_edges() {
            thin_source::check_wall_edges(self, ctx, edges)?;
        }
        // A profile of body edges (mitcad#5020), alone.
        if let Some(edges) = &self.profile_edges {
            profile_edges::check(self, ctx, edges)?;
        }
        // Taper Edges (mitcad#3910).
        if let Some(edges) = &self.taper_edges {
            taper_edges::check(self, ctx, edges)?;
        }
        // A profile offset (mitcad#3211): sketch profiles of a solid, or
        // its planar body face (mitcad#3903).
        if self.profile_offset.is_some()
            && (self.thin.is_some()
                || self.surface
                || self.wrap.is_some()
                || (self.profiles.is_empty() && self.profile_face.is_none()))
        {
            return Err(super::profile_offset::SOLID_PROFILES_ONLY.to_owned());
        }
        if self.surface {
            if self.thin.is_some() {
                return Err("a surface extrusion has no thin walls".to_owned());
            }
            if self.cut_scope.is_some() {
                return Err("a surface extrusion cuts nothing".to_owned());
            }
        } else if self.curves.is_some() && self.wall_curves().is_some() {
            return Err("only a surface extrusion sweeps sketch curves".to_owned());
        }
        if self.curves_as_drawn && !(self.surface && self.curves.is_some()) {
            return Err(
                "only a surface extrusion of sketch curves runs them as they were drawn".to_owned(),
            );
        }
        if let Some(face) = &self.wrap {
            // Wrapped (mitcad#473): profiles by a distance, nothing else.
            if self.wall_curves().is_some() || self.thin.is_some() || self.surface {
                return Err(
                    "a wrapped extrusion takes profiles, not thin walls or surfaces".to_owned(),
                );
            }
            if !matches!(self.extent, Extent::Distance { taper: None, .. }) {
                return Err("a wrapped extrusion goes a distance, without a taper".to_owned());
            }
            if !matches!(self.start, Start::ProfilePlane) || self.cut_scope.is_some() {
                return Err(
                    "a wrapped extrusion starts on the face it wraps onto, in its own component"
                        .to_owned(),
                );
            }
            face.check(ctx)?;
        }
        // A profile of curves of one sketch or several (mitcad#3212), alone.
        if !self.profile_curves.is_empty() {
            if !self.profiles.is_empty()
                || self.curves.is_some()
                || self.profile_face.is_some()
                || self.wrap.is_some()
                || self.wall_curves().is_some()
            {
                return Err(
                    "a profile of curves goes alone: no profiles, face, wrap or curves beside it"
                        .to_owned(),
                );
            }
            if self.surface && !self.operation.makes_bodies() {
                return Err("a surface extrusion is a new body or a new component".to_owned());
            }
            curve_loop::check_profile_curves(ctx, &self.profile_curves)?;
        }
        match self.wall_curves() {
            // The face is the profile (checked above).
            _ if self.profile_face.is_some() => {}
            // Body edges instead of profiles (checked above).
            None if self.wall_edges().is_some() => {}
            // A profile of body edges (checked above, mitcad#5020).
            None if self.profile_edges.is_some() => {}
            // A profile of curves (checked above).
            None if !self.profile_curves.is_empty() => {}
            Some(_) if !self.profiles.is_empty() => {
                return Err("thin walls along curves take no profiles".to_owned());
            }
            // A 3D sketch's in its sketch plane too (mitcad#1550).
            Some(curves) => curves.check_in_plane(ctx)?,
            // Along a direction of its own a surface extrusion takes a 3D
            // sketch's reference curves too (mitcad#2856).
            // A curve feature's curve too, along a direction (mitcad#5021).
            None => surface_sweeps::check_sheet_inputs(
                ctx,
                self.surface,
                self.operation,
                &self.profiles,
                self.curves.as_ref(),
                "extrusion",
                self.direction.is_some(),
            )?,
        }
        if let Some(scope) = self.active_cut_scope() {
            if !self.participants.is_empty() {
                return Err("cut_scope requires no legacy participant list".to_owned());
            }
            scope.check()?;
        }
        check_participants(ctx, self.operation, &self.participants)?;
        if let Start::Object { object, .. } = &self.start
            && !object.is_planar()
        {
            return Err("an extrusion starts from a plane or a face, not a body".to_owned());
        }
        // To Next (GitHub mitcad/Mitcad#674) finds the bodies ahead of the
        // profile's plane, which a start object moves the profile off.
        if self.to_next() && matches!(self.start, Start::Object { .. }) {
            return Err(
                "an extrusion To Next starts at the profile plane or an offset from it, not at an \
                 object"
                    .to_owned(),
            );
        }
        if let Some(thin) = &self.thin
            && thin.side2.is_some()
            && !matches!(
                self.extent,
                Extent::TwoSides { .. } | Extent::Symmetric { .. }
            )
        {
            return Err("only an extrusion to two sides has a second wall".to_owned());
        }
        if let Some(thin) = &self.thin {
            let walls = [
                Some((thin.location, thin.thickness2.is_some())),
                thin.side2
                    .as_ref()
                    .map(|s| (s.location, s.thickness2.is_some())),
            ];
            for (location, second) in walls.into_iter().flatten() {
                match (location == WallLocation::Both, second) {
                    (true, false) => {
                        return Err("a wall on both sides needs thickness2".to_owned());
                    }
                    (false, true) => {
                        return Err("only a wall on both sides has thickness2".to_owned());
                    }
                    _ => {}
                }
            }
        }
        // A direction of its own (mitcad#539).
        if let Some(direction) = self.direction {
            unit_direction(direction)?;
            // A body face goes along it too (mitcad#541).
            if self.wrap.is_some() {
                return Err(
                    "a wrapped extrusion goes along the face's normals, not a direction".to_owned(),
                );
            }
            if matches!(self.start, Start::Object { .. }) {
                return Err(
                    "an extrusion along a direction starts at the sketch plane or offset from it"
                        .to_owned(),
                );
            }
        }
        for object in self.objects() {
            object.check(ctx)?;
        }
        if let Some(body) = self
            .object_links
            .keys()
            .find(|b| !self.objects().iter().any(|o| o.body() == Some(**b)))
        {
            return Err(format!("body {body} is linked but not an object's"));
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        match &self.extent {
            Extent::Distance { distance, .. } if value(*distance) == 0.0 => {
                return Err("extrude distance must not be zero".to_owned());
            }
            // A symmetric distance goes both ways by its size: a negative
            // one (an imported design's, mitcad#4090) is the same extrusion
            // turned round, which is the same solid.
            Extent::Symmetric { distance, .. } if !is_positive(value(*distance).abs()) => {
                return Err("extrude distance must not be zero".to_owned());
            }
            Extent::TwoSides {
                side1,
                side2,
                signed,
            } => {
                // Signed distances (mitcad#765) must leave a length between
                // the two ends; without `signed` the sign of a side's distance
                // does not matter (see `tool`; commands refuse a negative
                // one there, mitcad#693).
                if let (Side::Distance { distance: d1, .. }, Side::Distance { distance: d2, .. }) =
                    (side1, side2)
                {
                    let (d1, d2) = (value(*d1), value(*d2));
                    if *signed {
                        if !is_positive(d1 + d2) {
                            return Err(sides_overlap(d1, d2));
                        }
                    } else if !is_positive(d1.abs() + d2.abs()) {
                        return Err(
                            "the two extrude distances must add up to more than zero".to_owned()
                        );
                    }
                }
            }
            _ => {}
        }
        if let Some(thin) = &self.thin {
            let walls = [
                Some(thin.thickness),
                thin.thickness2,
                thin.side2.as_ref().map(|s| s.thickness),
                thin.side2.as_ref().and_then(|s| s.thickness2),
            ];
            for thickness in walls.into_iter().flatten() {
                if !is_positive(value(thickness)) {
                    return Err(format!(
                        "the wall thickness must be greater than zero, got {}",
                        value(thickness)
                    ));
                }
            }
        }
        if let Some(offset) = &self.profile_offset {
            offset.check_value(value)?;
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        // New bodies, tool pieces that join nothing, and pieces of split bodies.
        true
    }

    fn tool_use(&self) -> Option<ToolUse> {
        // A pattern must not silently replay an assembly cut only locally.
        if self.active_cut_scope().is_some() {
            return None;
        }
        Some(ToolUse {
            operation: self.operation,
            participants: self.participants.clone(),
        })
    }

    fn profiles(&self) -> &[ProfileRef] {
        &self.profiles
    }

    fn new_component(&self) -> bool {
        self.operation.makes_components()
    }

    fn component_areas(&self) -> Option<Vec<u32>> {
        super::areas::component_areas(self)
    }

    fn changed_bodies(&self) -> ChangedBodies {
        if self.active_cut_scope().is_some() {
            ChangedBodies::by_scope()
        } else {
            ChangedBodies::by_operation(self.operation, &self.participants)
        }
    }

    fn stored(&self) -> bool {
        true
    }

    fn names_its_bodies(&self) -> bool {
        names_participants(self.operation, &self.participants) && !self.reads_unnamed_bodies()
    }
}

/// One side as evaluation sees it, and its taper.
type SideOf<'a> = (SideView<'a>, Option<ParamId>);

/// One side as evaluation sees it.
enum SideView<'a> {
    Distance(ParamId),
    ToObject(&'a ExtentObject, Option<ParamId>),
    /// Side two as far as side one (mitcad#6958).
    Mirrored,
    ThroughAll,
    ToNext,
}

impl<'a> SideView<'a> {
    fn of(side: &'a Side) -> (Self, Option<ParamId>) {
        match side {
            Side::Distance { distance, taper } => (Self::Distance(*distance), *taper),
            Side::ToObject {
                object,
                offset,
                taper,
            } => (Self::ToObject(object, *offset), *taper),
            Side::ThroughAll { taper } => (Self::ThroughAll, *taper),
            Side::ToNext { taper } => (Self::ToNext, *taper),
        }
    }
}

impl ExtrudeDef {
    /// The extrusion's bodies, before Keep Appearances (mitcad#5763).
    fn evaluate_bodies<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        if self.surface {
            return self.surface_output(ctx);
        }
        // Each area by itself (mitcad#7513).
        if self.operation.per_area() {
            return self.areas_output(ctx);
        }
        if let Some(face) = &self.profile_face {
            // A body face as the profile (mitcad#535), through all of the
            // participants (mitcad#2033).
            let participants = participant_bodies(ctx, self.operation, &self.participants)?;
            let uid = ctx.uid;
            // Thin walls around its boundary loops (mitcad#3535).
            let tool = if self.thin.is_some() {
                self.face_wall_tool(ctx, face, &participants, uid, None)?
            } else {
                self.face_tool(ctx, face, &participants, uid, None)?
            };
            return apply_operation(ctx, self.operation, participants, tool, "extrusion");
        }
        if let Some(edges) = self.wall_edges() {
            // Thin walls along a body's edges (mitcad#3535).
            let participants = participant_bodies(ctx, self.operation, &self.participants)?;
            let uid = ctx.uid;
            let tool = self.edge_wall_tool(ctx, edges, &participants, uid, None)?;
            return apply_operation(ctx, self.operation, participants, tool, "extrusion");
        }
        if let Some(edges) = &self.profile_edges {
            // The areas a body's edges bound (mitcad#5020).
            let participants = participant_bodies(ctx, self.operation, &self.participants)?;
            let uid = ctx.uid;
            let tool = self.edge_profile_tool(ctx, edges, &participants, uid, None)?;
            return apply_operation(ctx, self.operation, participants, tool, "extrusion");
        }
        let (sketch, regions) = self.sketch_regions(ctx)?;
        // A sketch on a cylindrical or conical face (mitcad#1768): its
        // profiles raised or sunk along the face's normals.
        if sketch.developed.is_some() {
            return self.developed_output(ctx, &sketch, &regions);
        }
        if let (Some(face), Extent::Distance { distance, .. }) = (&self.wrap, &self.extent) {
            // Wrapped onto a cylinder or a cone (mitcad#473), as an emboss.
            let participants = participant_bodies(ctx, self.operation, &self.participants)?;
            let tool = self.wrap_tool(ctx, &sketch, &regions, face, *distance)?;
            return apply_operation(ctx, self.operation, participants, tool, "extrusion");
        }
        let discovery = self
            .active_cut_scope()
            .map(|scope| self.scope_discovery(scope, ctx))
            .transpose()?;
        let through_all = matches!(
            &self.extent,
            Extent::ThroughAll { .. }
                | Extent::TwoSides {
                    side1: Side::ThroughAll { .. },
                    ..
                }
                | Extent::TwoSides {
                    side2: Side::ThroughAll { .. },
                    ..
                }
        );
        // A side To Next (GitHub mitcad/Mitcad#674) ends at the bodies the
        // cut may reach, as a side through all goes past them.
        let scope_bodies = through_all || self.to_next();
        let participants = match &discovery {
            Some(discovery) if scope_bodies => discovery.in_source_frame(ctx)?,
            Some(_) => Vec::new(),
            None => participant_bodies(ctx, self.operation, &self.participants)?,
        };
        let uid = ctx.uid;
        let tool = self.tool(
            ctx,
            &sketch,
            &regions,
            &participants,
            &Transform::IDENTITY,
            uid,
        )?;
        match (self.active_cut_scope(), discovery) {
            (Some(scope), Some(discovery)) => match scope.apply(ctx, discovery, tool) {
                // A cut that misses suggests Flip when the other direction
                // would cut (mitcad#1676).
                Err(message)
                    if message == super::extrude_scope::NO_INTERSECTION
                        && self.flipped_cut_hits(
                            ctx,
                            scope,
                            &sketch,
                            &regions,
                            scope_bodies,
                        )? =>
                {
                    if let Some(report) = &mut ctx.cut_targets {
                        report.flip_would_cut = true;
                    }
                    Err(super::extrude_scope::NO_INTERSECTION_TRY_FLIP.to_owned())
                }
                result => result,
            },
            _ => apply_operation(ctx, self.operation, participants, tool, "extrusion"),
        }
    }
}

impl<K: Kernel> Evaluate<K> for ExtrudeDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let mut output = self.evaluate_bodies(ctx)?;
        // A New Body that was New Bodies keeps its bodies' ids (mitcad#7513).
        if !self.surface {
            output = super::areas::own_ids(ctx, self, output);
        }
        // A join that merges several bodies into one keeps the looks of
        // the faces of those merged into it (mitcad#5763).
        if self.keep_appearances && self.operation == Operation::Join {
            output.kept_faces = super::kept_faces::kept_merged(ctx, &output.changes);
        }
        Ok(output)
    }

    /// The tool of an extrusion whose end depends on bodies (up to an
    /// object, through all bodies) rebuilt with the profile moved by
    /// `placement`: the copies of a pattern then end on the object as the
    /// original does, where the moved tool would end where the object lies
    /// moved too. An extrusion by distances only has the moved tool, except
    /// for a table pattern's row, whose values may change it (mitcad#2691).
    fn placed_tool(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        placement: &Transform,
    ) -> Option<Result<K::Shape, String>> {
        if self.surface || !(self.depends_on_bodies() || ctx.rebuild_tools) {
            return None;
        }
        // A body face's extrusion (mitcad#2033) has no sketch: its face is
        // moved with the copy; so are thin walls' edges (mitcad#3535).
        let sketch = if self.profile_face.is_some()
            || self.wall_edges().is_some()
            || self.profile_edges.is_some()
        {
            None
        } else {
            match self.sketch_regions(ctx) {
                Ok(p) => Some(p),
                Err(e) => return Some(Err(e)),
            }
        };
        let participants = if let Some(scope) = self.active_cut_scope() {
            // Preserve Through All's bounds as the cut has them (an
            // automatic scope's every candidate, an explicit one's checked
            // ones, To Next's every one), while replay applies the tool only
            // to the checked local bodies. The pattern has already checked
            // that boundary.
            match self
                .scope_discovery(scope, ctx)
                .and_then(|discovery| discovery.in_source_frame(ctx))
            {
                Ok(bodies) => bodies,
                Err(e) => return Some(Err(e)),
            }
        } else if self.operation.makes_bodies() || self.participants.is_empty() {
            match participant_bodies(ctx, self.operation, &self.participants) {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            }
        } else {
            // A participant the original merged into another is not there
            // at the pattern; the body it went into, another participant,
            // stands for it (mitcad#406; the pattern has checked them).
            let mut present = Vec::with_capacity(self.participants.len());
            let mut missing = None;
            for uid in &self.participants {
                match ctx.body(*uid) {
                    Ok(shape) => present.push((*uid, shape)),
                    Err(e) => {
                        missing.get_or_insert(e);
                    }
                }
            }
            match missing {
                Some(e) if present.is_empty() => return Some(Err(e)),
                _ => present,
            }
        };
        // Objects the original took away are found as it found them.
        let outer = ctx.objects_before.replace(feature);
        let tool = match (&self.profile_face, self.wall_edges(), &sketch) {
            // Each area by itself, as the original's (mitcad#7513).
            _ if self.operation.per_area() => self.placed_areas(ctx, feature, placement),
            (Some(face), _, _) if self.thin.is_some() => {
                self.face_wall_tool(ctx, face, &participants, feature, Some(placement))
            }
            (Some(face), _, _) => {
                self.face_tool(ctx, face, &participants, feature, Some(placement))
            }
            (None, Some(edges), _) => {
                self.edge_wall_tool(ctx, edges, &participants, feature, Some(placement))
            }
            (None, None, Some((sketch, regions))) => {
                self.tool(ctx, sketch, regions, &participants, placement, feature)
            }
            // A profile of body edges (mitcad#5020), found as the original
            // found them and moved with their plane.
            (None, None, None) => match &self.profile_edges {
                Some(edges) => {
                    self.edge_profile_tool(ctx, edges, &participants, feature, Some(placement))
                }
                None => Err("no profiles selected".to_owned()),
            },
        };
        ctx.objects_before = outer;
        Some(tool)
    }

    /// A sketch profile's extrusion meets its start plane (the sketch plane,
    /// or that moved by the start's offset) at the tool's centre of mass
    /// put on that plane (mitcad#5626): a Size per Step's smaller copy of a
    /// cut started there still opens the face, a boss still stands on it.
    /// Extrusions of faces or body edges, from an object, of a surface or
    /// on a curved face scale about the centre of mass.
    fn scale_anchor(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
    ) -> Option<Result<[f64; 3], String>> {
        if self.surface
            || self.profile_face.is_some()
            || self.wall_edges().is_some()
            || self.profile_edges.is_some()
        {
            return None;
        }
        let offset = match &self.start {
            Start::ProfilePlane => 0.0,
            Start::Offset { offset } => match ctx.param(*offset) {
                Ok(offset) => offset,
                Err(e) => return Some(Err(e)),
            },
            Start::Object { .. } => return None,
        };
        let sketch = match self.sketch_regions(ctx) {
            Ok((sketch, _)) => sketch,
            Err(e) => return Some(Err(e)),
        };
        if sketch.developed.is_some() {
            return None;
        }
        let normal = sketch.frame.normal();
        let length = mitcad_vec3::norm(normal);
        if length <= f64::EPSILON {
            return None;
        }
        let normal = mitcad_vec3::scale(normal, 1.0 / length);
        let start = mitcad_vec3::add(sketch.frame.origin, mitcad_vec3::scale(normal, offset));
        let center = match ctx
            .feature_tool(feature)
            .and_then(|tool| ctx.kernel.mass_properties(&tool).map_err(|e| e.to_string()))
        {
            Ok(mass) => mass.center,
            Err(e) => return Some(Err(e)),
        };
        let height = dot(mitcad_vec3::sub(center, start), normal);
        Some(Ok(mitcad_vec3::sub(
            center,
            mitcad_vec3::scale(normal, height),
        )))
    }
}

impl ExtrudeDef {
    /// The profiles `regions` wrapped onto a cylindrical or conical face
    /// (mitcad#473) and grown along its normals by the distance.
    fn wrap_tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        sketch: &SketchOutput,
        regions: &[ProfileRegion],
        face: &super::reference::FaceRef,
        distance: ParamId,
    ) -> Result<K::Shape, String> {
        let d = ctx.param(distance)?;
        let raise = (d > 0.0) != self.flip;
        super::emboss::wrapped_tool(
            ctx,
            sketch.frame,
            regions,
            face,
            d.abs(),
            raise,
            super::emboss::WrapOffsets::default(),
            0.0,
        )?
        .ok_or_else(|| {
            format!(
                "to wrap the profiles onto face {}, it must be cylindrical or conical",
                face.face
            )
        })
    }

    /// Whether this scoped cut, which reached no body, would cut one with
    /// its direction flipped (mitcad#1676). Only a kernel's out of memory
    /// or cancellation is an error; a flipped tool that cannot be built
    /// says no. The cut's report, warnings and notes stay as the cut left
    /// them.
    fn flipped_cut_hits<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        scope: &super::extrude_scope::CutScope,
        sketch: &SketchOutput,
        regions: &[ProfileRegion],
        scope_bodies: bool,
    ) -> Result<bool, String> {
        // Flip changes nothing of an extrusion even to both sides.
        if matches!(
            self.extent,
            Extent::Symmetric { .. }
                | Extent::ThroughAll {
                    both_sides: true,
                    ..
                }
        ) {
            return Ok(false);
        }
        let flipped = ExtrudeDef {
            flip: !self.flip,
            ..self.clone()
        };
        let report = ctx.cut_targets.take();
        let notes = (
            ctx.warnings.len(),
            ctx.infos.len(),
            ctx.warning_places.len(),
            ctx.remarks.len(),
        );
        let hits = flipped.cut_hits(ctx, scope, sketch, regions, scope_bodies);
        ctx.cut_targets = report;
        ctx.warnings.truncate(notes.0);
        ctx.infos.truncate(notes.1);
        ctx.warning_places.truncate(notes.2);
        ctx.remarks.truncate(notes.3);
        match hits {
            Err(detail)
                if crate::kernel::KernelError::is_out_of_memory(&detail)
                    || detail.contains("canceled")
                    || detail.contains("canceled") =>
            {
                Err(detail)
            }
            Err(_) => Ok(false),
            Ok(hits) => Ok(hits),
        }
    }

    /// Whether this cut's tool would cut a body its scope may take. With
    /// `scope_bodies` (a side through all or To Next) the tool is built
    /// with the bodies the scope finds.
    fn cut_hits<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        scope: &super::extrude_scope::CutScope,
        sketch: &SketchOutput,
        regions: &[ProfileRegion],
        scope_bodies: bool,
    ) -> Result<bool, String> {
        let discovery = self.scope_discovery(scope, ctx)?;
        let participants = if scope_bodies {
            discovery.in_source_frame(ctx)?
        } else {
            Vec::new()
        };
        let tool = match &sketch.developed {
            // A sketch on a curved face's profiles wrapped onto it (mitcad#1908).
            Some(development) => self.developed_tool(ctx, development, regions)?,
            None => {
                let uid = ctx.uid;
                self.tool(
                    ctx,
                    sketch,
                    regions,
                    &participants,
                    &Transform::IDENTITY,
                    uid,
                )?
            }
        };
        scope.would_cut(ctx, &discovery, &tool)
    }

    /// The profiles of a sketch on a cylindrical or conical face
    /// (mitcad#1768) raised out of the material by the distance along the
    /// face's normals, or sunk into it with `flip` or a negative distance,
    /// as a wrap: a distance without a taper, from the face, along its
    /// normals; no thin walls, wrap, direction or other start. Join and Cut
    /// work on their bodies as a planar sketch's do (mitcad#1908): a Cut's
    /// `cut_scope` decides the bodies it cuts, a Join's or Cut's
    /// participants the bodies of its own component.
    fn developed_output<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        sketch: &SketchOutput,
        regions: &[ProfileRegion],
    ) -> Result<FeatureOutput<K::Shape>, String> {
        let development = sketch
            .developed
            .as_ref()
            .ok_or("the sketch is not on a curved face")?;
        self.check_developed()?;
        // A Join's dormant cut targets do nothing, as on a plane.
        let discovery = self
            .active_cut_scope()
            .map(|scope| scope.discover(ctx))
            .transpose()?;
        let participants = match &discovery {
            Some(_) => Vec::new(),
            None => participant_bodies(ctx, self.operation, &self.participants)?,
        };
        let tool = self.developed_tool(ctx, development, regions)?;
        match (self.active_cut_scope(), discovery) {
            (Some(scope), Some(discovery)) => match scope.apply(ctx, discovery, tool) {
                // A cut that misses suggests Flip when the other direction
                // would cut (mitcad#1676).
                Err(message)
                    if message == super::extrude_scope::NO_INTERSECTION
                        && self.flipped_cut_hits(ctx, scope, sketch, regions, false)? =>
                {
                    if let Some(report) = &mut ctx.cut_targets {
                        report.flip_would_cut = true;
                    }
                    Err(super::extrude_scope::NO_INTERSECTION_TRY_FLIP.to_owned())
                }
                result => result,
            },
            _ => apply_operation(ctx, self.operation, participants, tool, "extrusion"),
        }
    }

    /// Refuses what an extrusion of a sketch on a curved face does not
    /// take.
    fn check_developed(&self) -> Result<(), String> {
        if self.thin.is_some() {
            return Err("an extrusion of a sketch on a curved face has no thin walls".to_owned());
        }
        if self.wrap.is_some() {
            return Err(
                "an extrusion of a sketch on a curved face lies on that face already: it wraps \
                 onto no other face"
                    .to_owned(),
            );
        }
        if self.direction.is_some() {
            return Err(
                "an extrusion of a sketch on a curved face goes along the face's normals, not \
                 along a direction"
                    .to_owned(),
            );
        }
        if !matches!(self.start, Start::ProfilePlane) {
            return Err(
                "an extrusion of a sketch on a curved face starts on the face, not at an offset \
                 or an object"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// The tool of a developed sketch's profiles (mitcad#1768): raised out
    /// of the material by the distance along the face's normals, or sunk
    /// into it with `flip` or a negative distance; the walls tilted from
    /// the normals by the taper (mitcad#4312), as an emboss's.
    fn developed_tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        development: &crate::developed::Development,
        regions: &[ProfileRegion],
    ) -> Result<K::Shape, String> {
        let Extent::Distance { distance, taper } = &self.extent else {
            return Err(
                "an extrusion of a sketch on a curved face goes a distance along the face's \
                 normals"
                    .to_owned(),
            );
        };
        let d = ctx.param(*distance)?;
        let taper = match taper {
            Some(id) => ctx.param(*id)?,
            None => 0.0,
        };
        if !(taper.is_finite() && taper.abs() < std::f64::consts::FRAC_PI_2 - 1e-9) {
            return Err(format!(
                "the taper angle must lie between -90 and 90 degrees, got {} deg",
                taper.to_degrees()
            ));
        }
        let raise = (d > 0.0) != self.flip;
        super::developed::wrapped_regions(ctx, development, regions, d.abs(), raise, taper)
    }

    /// The evaluated sketch and the regions the profiles select (none for
    /// walls along curves).
    fn sketch_regions<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<(Arc<SketchOutput>, Vec<ProfileRegion>), String> {
        match self.wall_curves() {
            Some(curves) => Ok((ctx.sketch(curves.sketch)?, Vec::new())),
            // The areas a profile of curves bounds (mitcad#3212), in its
            // first sketch's frame.
            None if !self.profile_curves.is_empty() => {
                curve_loop::profile_regions(ctx, &self.profile_curves)
            }
            // A sketch on a curved face's too (mitcad#1768).
            None => {
                let (reads, warnings) = (ctx.reads.len(), ctx.warnings.len());
                let (sketch, regions) = profile_regions_on_faces(ctx, &self.profiles)?;
                if ctx.warnings.len() == warnings {
                    profile_read::narrow(ctx, reads, &self.profiles, &sketch, &regions);
                }
                // The profiles offset in their sketch plane (mitcad#3211);
                // the sketch's own regions stay as they are.
                if self.profile_offset.is_none() {
                    return Ok((sketch, regions));
                }
                if sketch.developed.is_some() {
                    return Err(OFFSET_ON_CURVED_FACE.to_owned());
                }
                let frame = sketch.frame;
                let regions = super::profile_offset::offset_profiles(
                    ctx,
                    &frame,
                    regions,
                    self.profile_offset.as_ref(),
                )?;
                Ok((sketch, regions))
            }
        }
    }

    /// Whether the extrusion works on all bodies (no participants named):
    /// its side through all reaches past every body.
    fn reaches_all_bodies(&self) -> bool {
        self.participants.is_empty()
    }

    /// Whether the extrusion's start or an end is found from bodies.
    fn depends_on_bodies(&self) -> bool {
        let to_object = |side: &Side| !matches!(side, Side::Distance { .. });
        !self.objects().is_empty()
            || match &self.extent {
                Extent::ThroughAll { .. } | Extent::ToNext { .. } => true,
                Extent::TwoSides { side1, side2, .. } => to_object(side1) || to_object(side2),
                _ => false,
            }
    }

    /// Whether evaluating it may read bodies its definition does not name:
    /// a start or an end found from the bodies, without participants.
    pub(crate) fn reads_unnamed_bodies(&self) -> bool {
        self.reaches_all_bodies() && self.depends_on_bodies()
    }

    /// The extrusion's tool body for the sketch's frame moved by
    /// `placement`, its faces named after `feature`.
    fn tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        sketch: &SketchOutput,
        regions: &[ProfileRegion],
        participants: &[(BodyUid, K::Shape)],
        placement: &Transform,
        feature: FeatureUid,
    ) -> Result<K::Shape, String> {
        self.tool_with(
            ctx,
            &sketch.frame,
            regions,
            participants,
            placement,
            feature,
            None,
            None,
            None,
        )
    }

    /// [`Self::tool`] for the profile frame `sketch_frame` (a sketch's, or
    /// a body face's or body edges' plane, mitcad#3535), or with `sheet` the
    /// surface the curves sweep ([`Kernel::extrude_sheet`], with a taper
    /// [`Kernel::extrude_leaning_sheet`], mitcad#6980); with
    /// `edge_pieces` thin walls along those body edges' curves (mitcad#3535,
    /// model space where the original found them, moved by `placement`
    /// with the frame) instead of the sketch curves `thin.curves` names.
    /// `taper_picks`: Taper Edges' picks of body edges as the walls' curves
    /// name them (mitcad#4001, [`taper_edges::body_picks`]) in place of the
    /// feature's own.
    #[allow(clippy::too_many_arguments)]
    fn tool_with<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        sketch_frame: &SketchFrame,
        regions: &[ProfileRegion],
        participants: &[(BodyUid, K::Shape)],
        placement: &Transform,
        feature: FeatureUid,
        sheet: Option<Sheet<'_>>,
        edge_pieces: Option<&[crate::sweeps::PathCurve]>,
        taper_picks: Option<&taper_edges::TaperPicks>,
    ) -> Result<K::Shape, String> {
        let frame = placement.apply_frame(sketch_frame);
        // The sketch normal moved with the profile. A mirror's reflection
        // (mitcad#2430) gives a frame whose own normal (x × y) is the
        // reverse of the reflected sketch normal: the profile, in the
        // reflected axes, is the image of the original, and the extrusion
        // runs along the reflected normal, against the frame's.
        let normal = if placement.is_rigid() {
            frame.normal()
        } else {
            unit_direction(placement.apply_vector(sketch_frame.normal()))?
        };
        let reflected = dot(normal, frame.normal()) < 0.0;
        // A 3D sketch's curves out of its sketch plane (mitcad#2829): along
        // a direction of the extrusion's own, each where it lies; the
        // sketch plane plays no part, so the direction may lie in it.
        let spatial_sheet = match sheet {
            Some(Sheet::Curves(curves)) if self.direction.is_some() => curves.leaves_plane(ctx)?,
            // A curve feature's curve (mitcad#5021) lies in no sketch plane.
            Some(Sheet::Feature(_)) => true,
            _ => false,
        };
        // A point or a line object stands for the plane through it parallel
        // to the profile's (mitcad#1329).
        let across = Across {
            normal,
            lies: "in a plane parallel to the profile's plane",
        };
        // The sketch normal, or a direction of its own (mitcad#539) moved
        // with the profile.
        let along = match self.direction {
            Some(d) => {
                let d = unit_direction(placement.apply_vector(d))?;
                if !spatial_sheet && dot(d, normal).abs() < 1e-6 {
                    return Err("the extrusion direction lies in the sketch plane".to_owned());
                }
                d
            }
            None => normal,
        };
        let mut direction = if self.flip { along.map(|v| -v) } else { along };

        let (start, start_offset) = match &self.start {
            Start::ProfilePlane => (ExtrudeStart::Offset(0.0), 0.0),
            Start::Offset { offset } => {
                let offset = ctx.param(*offset)?;
                // The kernel moves the profile along the frame's normal.
                let along_frame = if reflected { -offset } else { offset };
                (ExtrudeStart::Offset(along_frame), offset)
            }
            Start::Object { object, offset } => {
                let offset = offset.map(|id| ctx.param(id)).transpose()?.unwrap_or(0.0);
                let target = object.resolve_across(ctx, &self.object_links, Some(across))?;
                (ExtrudeStart::Object(Bound { target, offset }), 0.0)
            }
        };

        // The sides: (extent, taper) of side one and maybe side two.
        let (one, two): (SideOf<'_>, Option<SideOf<'_>>) = match &self.extent {
            Extent::Distance { distance, taper } => ((SideView::Distance(*distance), *taper), None),
            Extent::ToObject {
                object,
                offset,
                both_sides,
                taper,
            } => (
                (SideView::ToObject(object, *offset), *taper),
                both_sides.then_some((SideView::Mirrored, *taper)),
            ),
            Extent::ThroughAll { both_sides, taper } => (
                (SideView::ThroughAll, *taper),
                both_sides.then_some((SideView::ThroughAll, *taper)),
            ),
            Extent::ToNext { taper } => ((SideView::ToNext, *taper), None),
            Extent::Symmetric {
                distance, taper, ..
            } => (
                (SideView::Distance(*distance), *taper),
                Some((SideView::Distance(*distance), *taper)),
            ),
            Extent::TwoSides { side1, side2, .. } => {
                (SideView::of(side1), Some(SideView::of(side2)))
            }
        };
        let two_sides = matches!(self.extent, Extent::TwoSides { .. });
        // Signed side distances (mitcad#765): one side may end on the
        // other's side.
        let signed = self.signed_two_sides();
        // A one-sided distance may be negative: it reverses the direction.
        if let (SideView::Distance(distance), None) = (&one.0, &two)
            && ctx.param(*distance)? < 0.0
        {
            direction = direction.map(|v| -v);
        }
        let walls = match &self.thin {
            None => (None, None),
            Some(thin) => {
                let first = ThinWall {
                    location: thin.location,
                    thickness: ctx.positive(thin.thickness)?,
                    thickness2: thin
                        .thickness2
                        .map(|t| ctx.positive(t))
                        .transpose()?
                        .unwrap_or(0.0),
                };
                let second = match &thin.side2 {
                    None => first,
                    Some(side) => ThinWall {
                        location: side.location,
                        thickness: ctx.positive(side.thickness)?,
                        thickness2: side
                            .thickness2
                            .map(|t| ctx.positive(t))
                            .transpose()?
                            .unwrap_or(0.0),
                    },
                };
                (Some(first), Some(second))
            }
        };

        // Body edges' curves (mitcad#3535) where the original found them,
        // moved with the frame as a sketch's curves are (a pattern's copy,
        // a mirror's reflection), then chained in the moved frame. (Before
        // the sides: Taper Edges leans walls of their pieces, mitcad#4001.)
        let chains = match (edge_pieces, self.wall_curves()) {
            (Some(pieces), _) => {
                let moved = pieces
                    .iter()
                    .map(|p| crate::sweeps::PathCurve {
                        name: p.name.clone(),
                        curve: super::rib::moved_curve(placement, &p.curve),
                    })
                    .collect();
                Some(path::wall_chains(moved, &frame)?)
            }
            (None, Some(curves)) => {
                Some(path::wall_chains(curves.curves_on(ctx, &frame)?, &frame)?)
            }
            (None, None) => None,
        };

        let origin: [f64; 3] = std::array::from_fn(|i| frame.origin[i] + start_offset * normal[i]);
        let mut sides = Vec::new();
        // The sides' distances as given (not through all's lengths).
        let mut distances: [Option<f64>; 2] = [None, None];
        for (k, (view, taper)) in [Some(one), two].into_iter().flatten().enumerate() {
            let along = if k == 0 {
                direction
            } else {
                direction.map(|v| -v)
            };
            let end = match view {
                SideView::Distance(id) => {
                    let d = match &self.extent {
                        Extent::Symmetric { full_length, .. } => {
                            let d = symmetric_size(ctx, id)?;
                            if *full_length { d / 2.0 } else { d }
                        }
                        // Each side goes its own way by the distance's size:
                        // the sign of a two-sided distance does not turn it
                        // (a cut through all one way with a negative second
                        // distance cuts that far the other way in the API
                        // reference dumps). Commands refuse a negative one
                        // there (mitcad#693, `model-api/src/two_sides.rs`); imports add
                        // theirs through the document's own API.
                        _ if !signed => ctx.param(id)?.abs(),
                        // Signed (mitcad#765): a negative side ends on the
                        // other side's side, which the kernel then starts
                        // there.
                        _ => ctx.param(id)?,
                    };
                    if d == 0.0 && !two_sides {
                        return Err(format!("{} must not be zero", ctx.param_name(id)));
                    }
                    distances[k] = Some(d);
                    SideEnd::Distance(d)
                }
                SideView::ToObject(object, offset) => {
                    let offset = offset.map(|id| ctx.param(id)).transpose()?.unwrap_or(0.0);
                    SideEnd::Target(Bound {
                        target: object.resolve_across(ctx, &self.object_links, Some(across))?,
                        offset,
                    })
                }
                SideView::Mirrored => SideEnd::Mirrored,
                SideView::ThroughAll => {
                    // A saved explicit scope that names nothing reads no
                    // body (mitcad#4588): its own failure, not the length's.
                    if participants.is_empty()
                        && let Some(failure) =
                            self.active_cut_scope().and_then(|s| s.selects_nothing())
                    {
                        return Err(failure.to_owned());
                    }
                    let all = self.active_cut_scope().is_none()
                        && (participants.is_empty() || self.reaches_all_bodies());
                    let bodies = if participants.is_empty() && self.active_cut_scope().is_none() {
                        ctx.bodies()
                    } else {
                        participants.to_vec()
                    };
                    let bodies = through_bodies(ctx, bodies, all);
                    // Both ways through all: the same length each way.
                    let both = matches!(
                        self.extent,
                        Extent::ThroughAll {
                            both_sides: true,
                            ..
                        }
                    );
                    SideEnd::Distance(through_all_side(
                        ctx.kernel,
                        &[origin],
                        along,
                        &bodies,
                        both,
                        self.both_sides_through_all(),
                    )?)
                }
                // Up to the first face ahead (GitHub mitcad/Mitcad#674): the
                // bodies a side through all would go past, those ahead of
                // the start as one body the kernel ends each part of the
                // profile at the first face of.
                SideView::ToNext => {
                    let all = self.active_cut_scope().is_none()
                        && (participants.is_empty() || self.reaches_all_bodies());
                    let bodies = if participants.is_empty() && self.active_cut_scope().is_none() {
                        ctx.surface_bodies()
                    } else {
                        participants.to_vec()
                    };
                    let bodies = through_bodies(ctx, bodies, all);
                    SideEnd::Target(Bound {
                        target: next_target(ctx.kernel, bodies, &[origin], normal, along)?,
                        offset: 0.0,
                    })
                }
            };
            let taper = taper.map(|id| ctx.param(id)).transpose()?.unwrap_or(0.0);
            // Taper Edges (mitcad#3910): only the picked curves' walls; a
            // thin extrusion of body geometry's picks as its walls' curves
            // (mitcad#4001).
            let sets = match taper_picks {
                Some(picks) => picks[k].as_deref(),
                None => self.taper_sets(k),
            };
            let leaned = match sets {
                Some(sets) => Some(taper_edges::sketch_walls(
                    ctx,
                    sets,
                    regions,
                    chains.as_deref().unwrap_or_default(),
                    feature,
                    taper,
                )?),
                None => None,
            };
            sides.push(ExtrudeSide {
                end,
                taper,
                thin: if k == 0 { walls.0 } else { walls.1 },
                walls: leaned,
            });
        }
        // Signed ends that meet or cross leave nothing between them; a
        // negative side beside one up to an object or through all is the
        // kernel's to check (mitcad#765).
        if signed
            && let [Some(d1), Some(d2)] = distances
            && !is_positive(d1 + d2)
        {
            return Err(sides_overlap(d1, d2));
        }
        // A side of length zero leaves a one-sided extrusion.
        let zero =
            |side: &ExtrudeSide<K::Shape>| matches!(side.end, SideEnd::Distance(d) if d == 0.0);
        let mut sides = sides.into_iter();
        let mut side1 = sides.next().expect("side one");
        let mut side2 = sides.next();
        if side2.as_ref().is_some_and(zero) {
            side2 = None;
        } else if side2.is_some() && zero(&side1) {
            side1 = side2.take().expect("side two");
            direction = direction.map(|v| -v);
        }
        if zero(&side1) {
            return Err("the two extrude distances must add up to more than zero".to_owned());
        }

        // The curves as drawn, and the chains they are swept in.
        let sheet = match sheet {
            Some(Sheet::Curves(curves)) => {
                let drawn = if spatial_sheet {
                    // Where they lie (the surface output's placement is none).
                    curves.in_space(ctx)?
                } else {
                    curves.curves_on(ctx, &frame)?
                };
                // As drawn (mitcad#3448): its faces face as its curves run.
                let chains = path::sheet_chains(drawn.clone(), &frame, self.curves_as_drawn)?;
                Some((drawn, chains))
            }
            // A curve feature's curve (mitcad#5021), where the feature has
            // it now.
            Some(Sheet::Feature(pieces)) => Some((
                pieces.to_vec(),
                path::sheet_chains(pieces.to_vec(), &frame, self.curves_as_drawn)?,
            )),
            // A profile of curves' chains (mitcad#3212), where they lie.
            Some(Sheet::Chains { chains, drawn }) => {
                Some((drawn.to_vec(), path::wall_chains(chains.concat(), &frame)?))
            }
            None => None,
        };
        let spec = ExtrudeFeatureSpec {
            feature,
            frame,
            regions,
            direction,
            start,
            side1,
            side2,
            direction_by_offset: self.direction_by_offset == Some(true),
        };
        match (&sheet, &chains) {
            // Leaning walls (mitcad#6980): the side of each chain a taper
            // leans to, seen against the sketch normal, or against the
            // direction for curves out of a sketch's plane. Flip turns
            // neither.
            (Some((drawn, chains)), _)
                if spec.side1.leans() || spec.side2.as_ref().is_some_and(ExtrudeSide::leans) =>
            {
                let view = if spatial_sheet { along } else { normal };
                let lean = SheetLean {
                    view,
                    left: chains
                        .iter()
                        .map(|chain| path::leans_left(chain, drawn, view))
                        .collect(),
                };
                ctx.kernel.extrude_leaning_sheet(&spec, chains, &lean)
            }
            (Some((_, chains)), _) => ctx.kernel.extrude_sheet(&spec, chains),
            (None, Some(chains)) => ctx.kernel.extrude_curves(&spec, chains),
            (None, None) => previewed_tools::extrude(ctx, &spec),
        }
        .map_err(|e| self.to_next_error(e.to_string()))
    }

    /// A kernel error of an extrusion To Next (GitHub mitcad/Mitcad#674)
    /// in its terms: a part of the profile that meets no face ahead has no
    /// end. Other errors, and those of an extrusion with a side up to an
    /// object (which may be that side's), stay as they are.
    fn to_next_error(&self, error: String) -> String {
        let to_object = match &self.extent {
            Extent::ToObject { .. } => true,
            Extent::TwoSides { side1, side2, .. } => {
                matches!(side1, Side::ToObject { .. }) || matches!(side2, Side::ToObject { .. })
            }
            _ => false,
        };
        if self.to_next() && !to_object && error.contains(NOT_ACROSS) {
            TO_NEXT_UNREACHED.to_owned()
        } else {
            error
        }
    }

    /// A surface extrusion's bodies (mitcad#455): the profiles' walls (the
    /// solid tool without its caps), then the curves'.
    fn surface_output<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        let uid = ctx.uid;
        let mut sheets = Vec::new();
        if !self.profiles.is_empty() {
            let (sketch, regions) = profile_regions(ctx, &self.profiles)?;
            let tool = self.tool(ctx, &sketch, &regions, &[], &Transform::IDENTITY, uid)?;
            sheets.push(surface_sweeps::walls(ctx, &tool)?);
        }
        match &self.curves {
            Some(SheetCurves::Sketch(curves)) => {
                // Of the profiles' sketch, seen through their link
                // (mitcad#7076).
                let sketch = ctx.sketch_in_place(curves.sketch)?;
                sheets.push(self.tool_with(
                    ctx,
                    &sketch.frame,
                    &[],
                    &[],
                    &Transform::IDENTITY,
                    uid,
                    Some(Sheet::Curves(curves)),
                    None,
                    None,
                )?);
            }
            // A curve feature's curve (mitcad#5021), along the direction
            // (checked): in a frame across it at the curve's start.
            Some(SheetCurves::Feature(feature)) => {
                let pieces = feature.pieces(ctx)?;
                let direction = self.direction.ok_or_else(|| {
                    "a curve feature's curve is extruded along a direction of its own".to_owned()
                })?;
                let frame = super::sheet_curves::frame_across(
                    super::sheet_curves::first_point(&pieces),
                    direction,
                )?;
                sheets.push(self.tool_with(
                    ctx,
                    &frame,
                    &[],
                    &[],
                    &Transform::IDENTITY,
                    uid,
                    Some(Sheet::Feature(&pieces)),
                    None,
                    None,
                )?);
            }
            None => {}
        }
        // A profile of curves of one sketch or several (mitcad#3212): its
        // loops and open chains swept.
        if !self.profile_curves.is_empty() {
            let assembled = curve_loop::assemble(ctx, &self.profile_curves)?;
            let chains = assembled.chains()?;
            sheets.push(self.tool_with(
                ctx,
                &assembled.output.frame,
                &[],
                &[],
                &Transform::IDENTITY,
                uid,
                Some(Sheet::Chains {
                    chains: &chains,
                    drawn: &assembled.drawn()?,
                }),
                None,
                None,
            )?);
        }
        // A profile of body edges (mitcad#5020): their loops and open
        // chains swept where they lie.
        if let Some(edges) = &self.profile_edges {
            sheets.push(self.edge_profile_sheet(ctx, edges)?);
        }
        surface_sweeps::output(ctx, sheets)
    }
}

/// The refusal of a profile offset of a sketch on a curved face.
const OFFSET_ON_CURVED_FACE: &str =
    "a profile offset needs a sketch on a plane; this sketch lies on a curved face";

/// What a surface extrusion sweeps beside its profiles' walls.
#[derive(Clone, Copy)]
enum Sheet<'a> {
    /// Curves of its sketch, each where its sketch places it.
    Curves(&'a SketchCurves),
    /// A curve feature's pieces (mitcad#5021), where the feature has them.
    Feature(&'a [crate::sweeps::PathCurve]),
    /// The loops and open chains of a profile of curves (mitcad#3212),
    /// where they lie, and its curves as they were drawn (whichever way
    /// the chains run them).
    Chains {
        chains: &'a [Vec<crate::sweeps::PathCurve>],
        drawn: &'a [crate::sweeps::PathCurve],
    },
}

// A planar body face as the profile (mitcad#535).

/// Checks an extrusion whose profile is a body face: nothing a sketch
/// profile has besides it, a start at the face or offset from it, the
/// face's body and features before the feature. Its extents are a sketch
/// profile's (mitcad#2033): distances, up to an object and through all, on
/// one side, both sides alike or two sides.
fn check_face_profile(
    def: &ExtrudeDef,
    ctx: &CheckContext<'_>,
    face: &super::reference::FaceRef,
) -> Result<(), String> {
    if !def.profiles.is_empty() {
        return Err("an extrusion of a body face takes no sketch profiles".to_owned());
    }
    if def.surface || def.curves.is_some() || def.wrap.is_some() {
        return Err("an extrusion of a body face has no surface, curves or wrap".to_owned());
    }
    // Thin walls go around the face's boundary loops (mitcad#3535), not
    // along curves or edges beside it.
    if def
        .thin
        .as_ref()
        .is_some_and(|t| t.curves.is_some() || t.edges.is_some())
    {
        return Err(
            "a thin extrusion of a body face follows the face's boundary: no curves or edges \
             beside it"
                .to_owned(),
        );
    }
    if def.cut_scope.is_some() {
        return Err(
            "an extrusion of a body face works on the bodies of its own component, without \
             cut_scope"
                .to_owned(),
        );
    }
    if matches!(def.start, Start::Object { .. }) {
        return Err("an extrusion of a body face starts at the face or offset from it".to_owned());
    }
    face.check(ctx)
}

/// One side of a body face's extrusion as evaluation sees it
/// (mitcad#2033): a distance (> 0, or any but zero with two sides), up to
/// an object moved by an offset, as far as the other side (mitcad#6958),
/// through all (both ways alike with `both`) or To Next (GitHub
/// mitcad/Mitcad#674).
enum FaceSide<'a> {
    Distance(f64),
    ToObject(&'a ExtentObject, f64),
    Mirrored,
    ThroughAll { both: bool },
    ToNext,
}

impl ExtrudeDef {
    /// One side of a body face's extrusion: its distance (by its size
    /// unless `signed`), its object and offset, or through all.
    fn face_side<'a, K: Kernel>(
        ctx: &mut EvalContext<'_, K>,
        side: &'a Side,
        signed: bool,
    ) -> Result<(FaceSide<'a>, Option<ParamId>), String> {
        Ok(match side {
            Side::Distance { distance, taper } => {
                let d = ctx.param(*distance)?;
                (FaceSide::Distance(if signed { d } else { d.abs() }), *taper)
            }
            Side::ToObject {
                object,
                offset,
                taper,
            } => {
                let offset = offset.map(|id| ctx.param(id)).transpose()?.unwrap_or(0.0);
                (FaceSide::ToObject(object, offset), *taper)
            }
            Side::ThroughAll { taper } => (FaceSide::ThroughAll { both: false }, *taper),
            Side::ToNext { taper } => (FaceSide::ToNext, *taper),
        })
    }

    /// The tool of an extrusion whose profile is a body face: the face as
    /// found on its body now (a face a sketch change renamed is found
    /// again, with a warning), swept by the kernel along its outward
    /// normal, its faces named after `feature`. A side runs its distance,
    /// up to an object (a plane, a face or a body, of the face's own body
    /// or another one) or through `participants` (all bodies when none), as
    /// a sketch profile's does (mitcad#2033). A face that is gone, not
    /// planar or of a mesh body fails the feature; no other profile is
    /// taken instead. With `placement`, a pattern's copy of feature
    /// `feature` (Adjust): the face as the original found it, on its body
    /// before it, moved by the placement with its direction, its ends found
    /// again at the copy.
    fn face_tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        face: &super::reference::FaceRef,
        participants: &[(BodyUid, K::Shape)],
        feature: FeatureUid,
        placement: Option<&Transform>,
    ) -> Result<K::Shape, String> {
        let mut body = match placement.and_then(|_| ctx.body_before(feature, face.body)) {
            Some(before) => before,
            None => ctx.surface_body(face.body)?,
        };
        let found = self.found_profile_face(ctx, &body, face)?;
        if let Some(placement) = placement {
            body = ctx
                .kernel
                .transform_shape(&body, placement, None)
                .map_err(|e| e.to_string())?;
        }
        let start = match &self.start {
            Start::ProfilePlane => 0.0,
            Start::Offset { offset } => ctx.param(*offset)?,
            Start::Object { .. } => {
                return Err(
                    "an extrusion of a body face starts at the face or offset from it".to_owned(),
                );
            }
        };
        let mut reversed = self.flip;
        // The sides as given, each with its taper (mitcad#541), none when
        // not given.
        let (mut one, mut two, mut taper1, mut taper2) = match &self.extent {
            Extent::Distance { distance, taper } => {
                let d = ctx.param(*distance)?;
                if d == 0.0 {
                    return Err(format!("{} must not be zero", ctx.param_name(*distance)));
                }
                // A negative distance goes into the material.
                if d < 0.0 {
                    reversed = !reversed;
                }
                (FaceSide::Distance(d.abs()), None, *taper, None)
            }
            Extent::ToObject {
                object,
                offset,
                both_sides,
                taper,
            } => {
                let offset = offset.map(|id| ctx.param(id)).transpose()?.unwrap_or(0.0);
                (
                    FaceSide::ToObject(object, offset),
                    both_sides.then_some(FaceSide::Mirrored),
                    *taper,
                    both_sides.then_some(*taper).flatten(),
                )
            }
            // Both ways through all: the same length each way.
            Extent::ThroughAll { both_sides, taper } => (
                FaceSide::ThroughAll { both: *both_sides },
                both_sides.then_some(FaceSide::ThroughAll { both: true }),
                *taper,
                both_sides.then_some(*taper).flatten(),
            ),
            Extent::ToNext { taper } => (FaceSide::ToNext, None, *taper, None),
            Extent::Symmetric {
                distance,
                full_length,
                taper,
            } => {
                let d = symmetric_size(ctx, *distance)?;
                let d = if *full_length { d / 2.0 } else { d };
                (
                    FaceSide::Distance(d),
                    Some(FaceSide::Distance(d)),
                    *taper,
                    *taper,
                )
            }
            Extent::TwoSides {
                side1,
                side2,
                signed,
            } => {
                // Each side goes its own way by its distance's size, as a
                // sketch profile's, or with `signed` (mitcad#765) by its
                // signed distance: a negative side ends on the other side's
                // side.
                let (a, t1) = Self::face_side(ctx, side1, *signed)?;
                let (b, t2) = Self::face_side(ctx, side2, *signed)?;
                if *signed
                    && let (FaceSide::Distance(d1), FaceSide::Distance(d2)) = (&a, &b)
                    && !is_positive(d1 + d2)
                {
                    return Err(sides_overlap(*d1, *d2));
                }
                (a, Some(b), t1, t2)
            }
        };
        // Each side's Taper Edges (mitcad#3910), which go with it.
        let mut sets1 = self.taper_sets(0);
        let mut sets2 = if two.is_some() {
            self.taper_sets(1)
        } else {
            None
        };
        // A side of length zero leaves the other side alone.
        let zero = |side: &FaceSide<'_>| matches!(side, FaceSide::Distance(d) if *d == 0.0);
        if two.as_ref().is_some_and(zero) {
            two = None;
            taper2 = None;
            sets2 = None;
        } else if zero(&one)
            && let Some(other) = two.take()
        {
            reversed = !reversed;
            one = other;
            taper1 = taper2.take();
            sets1 = sets2.take();
        }
        if zero(&one) {
            return Err("the two extrude distances must add up to more than zero".to_owned());
        }
        let (taper1, taper2) = (
            taper1.map(|id| ctx.param(id)).transpose()?.unwrap_or(0.0),
            taper2.map(|id| ctx.param(id)).transpose()?.unwrap_or(0.0),
        );
        // Only the walls of the picked edges (mitcad#3910).
        let mut leaned = [None, None];
        for (k, (sets, taper)) in [(sets1, taper1), (sets2, taper2)].into_iter().enumerate() {
            if let Some(sets) = sets {
                leaned[k] = Some(taper_edges::face_walls(
                    ctx, sets, face.body, &body, &found, feature, taper,
                )?);
            }
        }
        let [walls1, walls2] = leaned;
        // A direction of its own (mitcad#541), as a unit vector, moved with
        // a pattern's copy.
        let direction = self
            .direction
            .map(|d| unit_direction(placement.map_or(d, |p| p.apply_vector(d))))
            .transpose()?;
        // Up to an object or through all: the way the face goes and where it
        // lies (mitcad#2033), found for the first side that needs it.
        let mut way: Option<FaceWay> = None;
        let mut ends = Vec::with_capacity(2);
        for (k, side) in [Some(one), two].into_iter().flatten().enumerate() {
            if !matches!(side, FaceSide::Distance(_) | FaceSide::Mirrored) && way.is_none() {
                way = Some(self.face_way(ctx, &body, &found, direction, reversed, start)?);
            }
            let end = match side {
                FaceSide::Distance(d) => SideEnd::Distance(d),
                FaceSide::ToObject(object, offset) => {
                    let way = way.as_ref().expect("the way of a side up to an object");
                    // A point or a line object stands for the plane through
                    // it parallel to the face (mitcad#1329).
                    let across = Across {
                        normal: way.normal,
                        lies: "in a plane parallel to the profile's plane",
                    };
                    SideEnd::Target(Bound {
                        target: object.resolve_across(ctx, &self.object_links, Some(across))?,
                        offset,
                    })
                }
                FaceSide::Mirrored => SideEnd::Mirrored,
                FaceSide::ThroughAll { both } => {
                    let way = way.as_ref().expect("the way of a side through all");
                    let along = if k == 0 {
                        way.along
                    } else {
                        way.along.map(|v| -v)
                    };
                    let all = participants.is_empty()
                        || (self.active_cut_scope().is_none() && self.reaches_all_bodies());
                    let bodies = if participants.is_empty() {
                        ctx.bodies()
                    } else {
                        participants.to_vec()
                    };
                    let bodies = through_bodies(ctx, bodies, all);
                    SideEnd::Distance(through_all_side(
                        ctx.kernel,
                        &way.from,
                        along,
                        &bodies,
                        both,
                        self.both_sides_through_all(),
                    )?)
                }
                // Up to the first face ahead (GitHub mitcad/Mitcad#674), of
                // the bodies a side through all goes past.
                FaceSide::ToNext => {
                    let way = way.as_ref().expect("the way of a side To Next");
                    let along = if k == 0 {
                        way.along
                    } else {
                        way.along.map(|v| -v)
                    };
                    let all = participants.is_empty()
                        || (self.active_cut_scope().is_none() && self.reaches_all_bodies());
                    let bodies = if participants.is_empty() {
                        ctx.surface_bodies()
                    } else {
                        participants.to_vec()
                    };
                    let bodies = through_bodies(ctx, bodies, all);
                    SideEnd::Target(Bound {
                        target: next_target(ctx.kernel, bodies, &way.level, way.normal, along)?,
                        offset: 0.0,
                    })
                }
            };
            ends.push(end);
        }
        let mut ends = ends.into_iter();
        let side1 = ends.next().expect("side one");
        let side2 = ends.next();
        // The face grown or shrunk in its plane first (mitcad#3903); the
        // kernel trims the offset face at a target or To Next's bodies.
        let profile_offset =
            super::profile_offset::signed_distance(ctx, self.profile_offset.as_ref())?;
        let spec = FaceExtrudeSpec {
            feature,
            body: &body,
            face: &found,
            key: &face.face,
            reversed,
            start,
            side1,
            side2,
            direction,
            taper1,
            taper2,
            walls1,
            walls2,
            profile_offset,
            direction_by_offset: self.direction_by_offset == Some(true),
        };
        ctx.kernel
            .extrude_face(&spec)
            .map_err(super::face_refs::kernel_error)
            .map_err(|e| self.to_next_error(e))
    }

    /// The name of the profile's face `face` on `body` now.
    fn found_profile_face<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        body: &K::Shape,
        face: &super::reference::FaceRef,
    ) -> Result<FaceName, String> {
        if self.whole_profile_face == Some(true) {
            ctx.whole_face_on(face.body, body, &face.face)
        } else {
            ctx.face_on(face.body, body, &face.face)
        }
    }

    /// Whether the extent has two sides that both go through all.
    fn both_sides_through_all(&self) -> bool {
        matches!(
            self.extent,
            Extent::TwoSides {
                side1: Side::ThroughAll { .. },
                side2: Side::ThroughAll { .. },
                ..
            }
        )
    }

    /// The way a body face's extrusion goes (mitcad#2033): side one along
    /// `along` (the direction, else the face's outward normal; reversed
    /// with `reversed`), the plane objects stand for across `normal` (the
    /// face's normal, a curved face's direction), and the points the face
    /// may start from, `from`, for through all: the middle of a planar face
    /// moved by the start offset, else the corners of its body's box (a face
    /// along a direction off its normal starts at points further apart). To
    /// Next asks only which bodies reach past the start across `normal`: from
    /// `level`, a planar face's plane whatever the direction, so that a body
    /// behind the face is no target (the kernel would turn round to it,
    /// mitcad#6987).
    fn face_way<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        body: &K::Shape,
        face: &crate::FaceName,
        direction: Option<[f64; 3]>,
        reversed: bool,
        start: f64,
    ) -> Result<FaceWay, String> {
        // A curved face has no plane: it goes along its direction.
        let (plane, normal) = match (ctx.kernel.face_plane(body, face), direction) {
            (Ok(plane), _) => (Some(plane), plane.normal),
            (Err(_), Some(d)) => (None, d),
            (Err(e), None) => return Err(super::face_refs::kernel_error(e)),
        };
        let sweep = direction.unwrap_or(normal);
        let along = if reversed { sweep.map(|v| -v) } else { sweep };
        let shift = |p: [f64; 3]| -> [f64; 3] { std::array::from_fn(|i| p[i] + start * normal[i]) };
        let from = match (plane, direction) {
            (Some(plane), None) => vec![shift(plane.origin)],
            _ => match ctx.kernel.bounding_box(body).map_err(|e| e.to_string())? {
                Some(bounds) => bounds.corners().map(shift).collect(),
                None => return Err("there are no bodies to extrude through".to_owned()),
            },
        };
        let level = plane.map_or_else(|| from.clone(), |plane| vec![shift(plane.origin)]);
        Ok(FaceWay {
            along,
            normal,
            from,
            level,
        })
    }
}

/// See [`ExtrudeDef::face_way`].
struct FaceWay {
    along: [f64; 3],
    normal: [f64; 3],
    from: Vec<[f64; 3]>,
    level: Vec<[f64; 3]>,
}

/// The bodies a side through all reaches past: `bodies` (all bodies when
/// `all`), or at a pattern's copy of the extrusion (Adjust, mitcad#2380)
/// those bodies as the pattern has made them so far, and with `all` the
/// bodies the pattern made too. A copy of a hole through all of a flange
/// the pattern copied before it then reaches through that copy of the
/// flange, as the original reaches through the flange; before, it measured
/// the bodies before the pattern, which end short of the copy, and failed
/// with "there are no bodies in the extrude direction".
fn through_bodies<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    bodies: Vec<(BodyUid, K::Shape)>,
    all: bool,
) -> Vec<(BodyUid, K::Shape)> {
    let Some(now) = &ctx.pattern_bodies else {
        return bodies;
    };
    let mut reached: Vec<(BodyUid, K::Shape)> = bodies
        .into_iter()
        .map(|(uid, shape)| match now.iter().find(|(u, _)| *u == uid) {
            Some((_, copied)) => (uid, copied.clone()),
            None => (uid, shape),
        })
        .collect();
    if all {
        for (uid, shape) in now {
            if !reached.iter().any(|(u, _)| u == uid) {
                reached.push((*uid, shape.clone()));
            }
        }
    }
    reached
}

/// A length along `direction` that reaches past every body from each of
/// the points `from` (both ways with `both`).
pub(crate) fn through_all_length<K: Kernel>(
    kernel: &K,
    from: &[[f64; 3]],
    direction: [f64; 3],
    bodies: &[(BodyUid, K::Shape)],
    both: bool,
) -> Result<f64, String> {
    let mut reach = f64::NEG_INFINITY;
    for (_, shape) in bodies {
        let Some(bounds) = kernel.bounding_box(shape).map_err(|e| e.to_string())? else {
            continue;
        };
        for corner in bounds.corners() {
            for origin in from {
                let offset = dot(std::array::from_fn(|i| corner[i] - origin[i]), direction);
                reach = reach.max(if both { offset.abs() } else { offset });
            }
        }
    }
    if reach == f64::NEG_INFINITY {
        return Err("there are no bodies to extrude through".to_owned());
    }
    if reach <= 0.0 {
        return Err(NOTHING_AHEAD.to_owned());
    }
    // Past the far side, so the cap is outside every body.
    Ok(reach * 1.25 + 1.0)
}

/// The error of a side through all with no body ahead of it.
const NOTHING_AHEAD: &str = "there are no bodies in the extrude direction";

/// The length of one side through all ([`through_all_length`]). With
/// `other_too` the other side goes through all as well (mitcad#6526): the
/// extrusion goes through all both ways, and where no body lies one way (a
/// sketch on the foot of the one body it cuts) that side is as long as the
/// other, as [`Extent::ThroughAll`] with `both_sides` makes it, instead of
/// failing the extrusion. With no body either way it fails as before.
fn through_all_side<K: Kernel>(
    kernel: &K,
    from: &[[f64; 3]],
    along: [f64; 3],
    bodies: &[(BodyUid, K::Shape)],
    both: bool,
    other_too: bool,
) -> Result<f64, String> {
    match through_all_length(kernel, from, along, bodies, both) {
        Err(error) if other_too && error == NOTHING_AHEAD => {
            through_all_length(kernel, from, along, bodies, true)
        }
        length => length,
    }
}

// To Next (GitHub mitcad/Mitcad#674).

/// What the kernel says when the target leaves a part of the profile
/// without an end (`geometry/src/sweep.cpp`, `trimmed`).
const NOT_ACROSS: &str = "the target does not cut across the whole profile";

/// The error of a side To Next that leaves a part of the profile without
/// an end.
pub(crate) const TO_NEXT_UNREACHED: &str = "To Next finds no face ahead of a part of the profile: \
     each part of the profile must meet a face of the bodies in the extrusion direction; flip the \
     direction, leave that part out of the profiles or choose another extent";

/// The error of a side To Next with no bodies to end at.
pub(crate) const TO_NEXT_NO_BODIES: &str = "To Next needs a body to end at: there are no bodies";

/// The error of a side To Next whose bodies all lie behind the start.
pub(crate) const TO_NEXT_NONE_AHEAD: &str = "To Next finds no body ahead of the profile in the \
     extrusion direction; flip the direction or choose another extent";

/// How far a body must reach past the start to be ahead of it (mm): a body
/// the profile lies on, behind the start, reaches it only by its box's
/// tolerance.
const NEXT_AHEAD: f64 = 1e-5;

/// The target of a side To Next (GitHub mitcad/Mitcad#674): of `bodies`,
/// those that reach ahead of the start along `along` (the start: the
/// plane across `normal` through the farthest back of the points `from`),
/// as one body, up to whose first face the kernel ends each part of the
/// profile ([`Target::Body`]). A body behind the start, such as the one
/// whose face the sketch lies on when the extrusion goes out of it, is no
/// target: the side never turns round to reach one.
fn next_target<K: Kernel>(
    kernel: &K,
    bodies: Vec<(BodyUid, K::Shape)>,
    from: &[[f64; 3]],
    normal: [f64; 3],
    along: [f64; 3],
) -> Result<Target<K::Shape>, String> {
    if bodies.is_empty() {
        return Err(TO_NEXT_NO_BODIES.to_owned());
    }
    let facing = if dot(normal, along) < 0.0 {
        normal.map(|v| -v)
    } else {
        normal
    };
    let start = from
        .iter()
        .map(|p| dot(*p, facing))
        .fold(f64::INFINITY, f64::min);
    let mut ahead = Vec::new();
    for (_, shape) in bodies {
        let Some(bounds) = kernel.bounding_box(&shape).map_err(|e| e.to_string())? else {
            continue;
        };
        let reach = bounds
            .corners()
            .map(|c| dot(c, facing))
            .fold(f64::NEG_INFINITY, f64::max);
        if reach > start + NEXT_AHEAD {
            ahead.push(shape);
        }
    }
    let body = match ahead.len() {
        0 => return Err(TO_NEXT_NONE_AHEAD.to_owned()),
        1 => ahead.pop().expect("one body ahead"),
        _ => kernel.compound(&ahead).map_err(|e| e.to_string())?,
    };
    Ok(Target::Body {
        body,
        through: false,
    })
}

/// The error of signed two-sided distances (mitcad#765) whose ends meet or
/// cross: side one ends `d1` along the direction, side two `-d2`.
fn sides_overlap(d1: f64, d2: f64) -> String {
    format!(
        "the two sides overlap: side 1 ends at {d1} and side 2 at {} along the extrusion \
         direction, so nothing lies between them; the two distances must add up to more \
         than zero",
        -d2 + 0.0
    )
}

/// False for zero, negative and NaN values.
pub(crate) fn is_positive(value: f64) -> bool {
    value > 0.0
}

/// A symmetric extent's distance by its size (mitcad#4090): a negative one
/// turns the extrusion round, which leaves the same solid, as the `.f3d`
/// designs that give one (`-CoverThickness / 2`) build it. Zero (and NaN)
/// is refused.
fn symmetric_size<K: Kernel>(ctx: &mut EvalContext<'_, K>, id: ParamId) -> Result<f64, String> {
    let d = ctx.param(id)?.abs();
    if is_positive(d) {
        Ok(d)
    } else {
        Err(format!("{} must not be zero", ctx.param_name(id)))
    }
}

/// An extrusion's own direction (mitcad#539) as a unit vector: finite and
/// of some length.
fn unit_direction(direction: [f64; 3]) -> Result<[f64; 3], String> {
    let length = dot(direction, direction).sqrt();
    if !length.is_finite() || length < 1e-12 {
        return Err(format!(
            "the extrusion direction must be a vector of some length, got {direction:?}"
        ));
    }
    Ok(direction.map(|v| v / length))
}
