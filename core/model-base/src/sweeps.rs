// SPDX-License-Identifier: MIT
//! Kernel inputs of the sweep family (F3): profiles swept along paths
//! (sweep), lofts, pipes, coils, ribs and webs. Millimetres and
//! radians, model coordinates. The feature definitions are in
//! `features/{sweep,loft,pipe,coil,rib}.rs`; `reference/sweeps-surfaces.md` describes their
//! semantics and face names.

use serde::{Deserialize, Serialize};

use crate::ids::FeatureUid;
use crate::kernel::Curve3;
use crate::profile::{ProfileRegion, SketchFrame};
use crate::topo::FaceName;

/// A curve of a path and its name: a sketch curve (`c3`) or an edge name.
#[derive(Debug, Clone, PartialEq)]
pub struct PathCurve {
    pub name: String,
    pub curve: Curve3,
}

/// How a swept profile turns along its path (the orientation).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SweepOrientation {
    /// The profile keeps its angle to the path's tangent.
    #[default]
    Perpendicular,
    /// The profile keeps its direction; it only moves along the path.
    Parallel,
}

/// How a guide rail sizes a swept profile (profile scaling): by
/// the ratio of the rail's distance from the path to its distance at the
/// profile, in both directions of the section (`scale`), only towards the
/// rail (`stretch`) or not at all (`none`: the rail only turns it).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileScaling {
    #[default]
    Scale,
    Stretch,
    None,
}

/// Where a guide rail's point is for a place along a sweep's path
/// (mitcad#469).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RailPoint {
    /// At the same fraction of the rail's length as the place is of the
    /// path's, taken into the plane square to the path there (designs
    /// saved without the option).
    #[default]
    Fraction,
    /// Where the rail crosses the plane square to the path there.
    Plane,
}

/// A guide rail of a sweep.
#[derive(Debug, Clone, Copy)]
pub struct SweepGuide<'a> {
    pub rail: &'a [PathCurve],
    pub scaling: ProfileScaling,
    /// A second rail (mitcad#464): the profile moves with the first rail,
    /// turns with the line across to the second and is sized by its
    /// length (`scaling`), the rails' points by `point`, in the plane
    /// square to the path.
    pub rail2: Option<&'a [PathCurve]>,
    /// How the rails' points are found (mitcad#469).
    pub point: RailPoint,
}

/// Input of [`crate::Kernel::sweep`]: the regions swept along the path. The
/// sweep runs from where the path meets the profile's plane (the point
/// nearest to the profile when it does not) `extent1` of the path's length
/// beyond it towards the path's end and `extent2` of the length before it
/// towards its start (both fractions of those parts; on a closed path of
/// the whole length, together at most 1). `twist` turns the profile about
/// the path by that angle over the swept length (right hand about the
/// path's direction); `taper` widens it (positive) or narrows it: the
/// profile point farthest from the path moves outward by `s tan(taper)` at
/// distance `s` along the path. Both are ignored with a guide rail. Round a
/// whole closed path the twist must turn the profile onto itself
/// (mitcad#8102), and a taper is refused.
///
/// Faces: `side(<segment>)` from each profile segment (`#k` pieces where
/// the path has several curves), caps `start(<region>)` and
/// `end(<region>)`: with the profile at an end of the swept part `start` is
/// at the profile, otherwise `start` ends side one and `end` side two, as
/// for extrusions. A sweep around a whole closed path has no caps. A
/// parallel sweep whose path turns back through the profile's plane has
/// the copy there as a face `turn(<region>)`.
#[derive(Debug, Clone, Copy)]
pub struct SweepSpec<'a> {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub regions: &'a [ProfileRegion],
    /// Connected curves in order, each running along the path.
    pub path: &'a [PathCurve],
    pub extent1: f64,
    pub extent2: f64,
    pub orientation: SweepOrientation,
    pub twist: f64,
    pub taper: f64,
    pub guide: Option<SweepGuide<'a>>,
    /// A fixed binormal direction (mitcad#397, a unit vector): the profile
    /// keeps its angles to this direction and to the path's tangent (its
    /// frame the tangent, `binormal × tangent` and the binormal made square
    /// to the tangent), so a profile whose x is level at the start stays
    /// level along a sloped path when the binormal is up. Only with the
    /// perpendicular orientation, without twist, taper, a guide rail or
    /// guide surfaces, along a path without corners; `None` keeps the
    /// profile's angle to the path without twisting about it.
    pub binormal: Option<[f64; 3]>,
    /// The profile's size at the ends of the swept part (mitcad#464), from
    /// 1 at the profile in proportion to the length run, about the path; 1
    /// for none, never with a guide rail.
    pub end_scale: f64,
    /// How a plain perpendicular sweep's profile turns along the path
    /// instead of keeping its angle to it (mitcad#539): the path's Frenet
    /// frame, or towards a curve beside the path. `None`: the default.
    pub path_frame: Option<PathFrame<'a>>,
    /// Points as profiles (mitcad#4115): a point at the path's start
    /// (`tips[0]`) or its end (`tips[1]`), as the path runs, within 0.01 mm
    /// of it. The sweep covers the whole path on that side of the profile
    /// and narrows to a sharp tip at the point there, as a loft's point
    /// section along a centre line does: each side of the profile is swept
    /// on its own and the sides are fused. One profile without holes; not
    /// with taper, end scale, guide rails or guide surfaces.
    pub tips: [Option<[f64; 3]>; 2],
    /// Once round a closed path in a plane that closes at the profile: each
    /// side in two faces, `side(<segment>)#0` and `#1`, cut where the path
    /// crosses the profile's plane again, as MitCad before 0.97 made them
    /// where the path's two ends lie on either side of that plane by a
    /// rounding (mitcad#7741). The solid is the same. For designs saved
    /// then, whose later features name those faces.
    pub older_start: bool,
}

/// A sweep's frame along its path (mitcad#539, [`SweepSpec::path_frame`]). Only
/// with the perpendicular orientation, without twist, taper, end scale, a
/// guide rail, guide surfaces or a fixed binormal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathFrame<'a> {
    /// The path's Frenet frame: its tangent, its principal normal (towards
    /// the centre of its curvature) and their binormal. The profile turns
    /// with the path's curvature; along a planar path it is the default
    /// frame (except where the path's bend changes side).
    Frenet,
    /// Towards a curve beside the path (an auxiliary spine): the frame's
    /// normal points from the path's point to the curve's point, at the
    /// same fraction of each one's length (`curvilinear`; the normal is
    /// then the direction to that point, the frame's tangent square to it)
    /// or where the curve crosses the plane square to the path. The
    /// profile turns about the path as that direction does; the curve must
    /// stay apart from the path.
    Auxiliary {
        curve: &'a [PathCurve],
        curvilinear: bool,
    },
    /// About a constant binormal (a unit vector): the frame keeps that
    /// binormal exactly, its normal `binormal × tangent` and its tangent
    /// the path's made square to the binormal, so the profile only turns
    /// about the binormal (OCCT's constant binormal). Unlike the sweep's
    /// fixed `binormal`, whose frame keeps the path's tangent and makes the
    /// binormal square to it, the profile leans with the path where the
    /// path leaves the plane square to the binormal.
    ConstantBinormal([f64; 3]),
}

/// A planar face of a body as a sweep's profile (mitcad#543), for
/// [`crate::Kernel::face_sweep`].
#[derive(Debug, Clone, Copy)]
pub struct ProfileFace<'a, S> {
    pub body: &'a S,
    /// The face's name in the body: the reference as it is found there.
    pub face: &'a FaceName,
    /// The name the caps are keyed by: the reference the feature stores.
    pub key: &'a FaceName,
}

/// A face of a sweep's guide surfaces (mitcad#157), for
/// [`crate::Kernel::surface_sweep`]: a face of a body (every piece of a
/// split face). The path lies on the guide surfaces, each of its curves on
/// one face; the profile keeps its place in the frame of the path's tangent
/// and the surface's normal where the path runs, so it turns with the
/// surface. The orientation must be perpendicular; `twist`, `taper` and a
/// guide rail do not apply.
#[derive(Debug, Clone, Copy)]
pub struct GuideSurface<'a, S> {
    pub body: &'a S,
    pub face: &'a FaceName,
}

/// A section of a loft.
#[derive(Debug, Clone, Copy)]
pub enum LoftSection<'a, S> {
    /// A sketch region: its outer loop, or with one hole (mitcad#3207) in
    /// each of exactly two regions a hollow loft, the holes lofted into an
    /// opening through it (free ends, no rails, no centre line, open, a
    /// solid). Holes that cannot make one are left out (mitcad#5245): the
    /// model passes such regions with their outer loop only, and the
    /// geometry lofts the outer loops of any it is given.
    Region {
        frame: SketchFrame,
        region: &'a ProfileRegion,
    },
    /// A face of a body (its outer loop, also of a face with holes).
    Face { body: &'a S, face: &'a FaceName },
    /// A point, at the start or the end.
    Point([f64; 3]),
    /// Curves joined end to end, open or closed (mitcad#2345): a surface
    /// loft's section of sketch curves, given to the kernel's loft when it
    /// has end conditions. A loft of chains has only chains, all open or
    /// all closed, and is a surface; its faces are `side(<curve>)` after
    /// the first chain's curves, as [`crate::Kernel::loft_sheet`]'s. A
    /// loose chain of a body's edges (mitcad#2377) comes as their curves,
    /// each named after its edge.
    /// `normal`: the plane the curves lie in (a planar sketch's), if any.
    Chain {
        curves: &'a [PathCurve],
        normal: Option<[f64; 3]>,
    },
}

/// What an end condition of a loft imposes (see [`LoftEnd`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LoftEndKind {
    #[default]
    Free,
    Direction,
    Tangent,
    Smooth,
    PointSharp,
    PointTangent,
    /// At right angles to a face the section lies on (mitcad#2345): the
    /// spec's `start_face` or `end_face`, else the face section's own face
    /// or the region's or chain's plane (there Direction at angle 0).
    /// (`Tangent` at a chain, mitcad#4438: continuing the spec's face
    /// across the edges the chain runs along.)
    Perpendicular,
}

/// How a loft leaves its first section or reaches its last one. The
/// takeoff is the derivative of the surface across the section, from the
/// section into the loft, over the span to the next section `weight` times
/// a length (`reference/sweeps-surfaces.md`, `loft`): `Direction` (a sketch region) at
/// `angle` radians from the region's normal, tilted out of the region for
/// a positive angle, the distance between the sections'
/// centres; `Tangent` and `Smooth` (a face) continuing each face next to
/// the section across its edge, G1 or G2, the distance between the
/// sections' corresponding vertices; `PointTangent` (a point) a rounded
/// tip whose tangent plane is at right angles to the line to the next
/// section's centre, each point's distance from that line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoftEnd {
    pub kind: LoftEndKind,
    pub angle: f64,
    pub weight: f64,
    /// (mitcad#2794) `Direction` at a section that is one whole circle: the
    /// takeoff, and with two sections whose far one is a whole circle and
    /// free the far end's derivative, cubic in the angle between each two
    /// of the circle's quarter points from its start, as the `.f3d` files'
    /// lofts store them (`reference/sweeps-surfaces.md`, `loft`, `fit`). False: the fields
    /// themselves, so that round sections give a round loft.
    pub quarters: bool,
}

impl Default for LoftEnd {
    fn default() -> Self {
        Self {
            kind: LoftEndKind::Free,
            angle: 0.0,
            weight: 1.0,
            quarters: false,
        }
    }
}

/// Input of [`crate::Kernel::loft`]: a surface through the sections in
/// order, made solid. `ruled` joins neighbouring sections with straight
/// lines; `closed` runs from the last section back to the first (no caps).
/// A centre line keeps the sections at right angles to it on the way.
/// Rails are curves the loft's surface passes through: each must meet
/// every section and run through them in order; they split the sections'
/// edges where they meet them. End conditions and rails need an open,
/// smooth loft without a centre line, rails sections that are not points.
///
/// Faces: `side(<key>)` from the edges of the first section that is not a
/// point (`#k` pieces), keyed by segment for a region and by edge name for
/// a face; caps `start(<key>)` and `end(<key>)` at the first and last
/// sections, keyed by the region or the face name (points have none).
#[derive(Debug, Clone)]
pub struct LoftSpec<'a, S> {
    pub feature: FeatureUid,
    pub sections: Vec<LoftSection<'a, S>>,
    pub ruled: bool,
    pub closed: bool,
    /// False: a surface through the sections, the side faces only (a sheet
    /// body, no caps).
    pub solid: bool,
    pub centerline: Option<&'a [PathCurve]>,
    pub rails: Vec<&'a [PathCurve]>,
    pub start: LoftEnd,
    pub end: LoftEnd,
    /// How the sections turn along the centre line (mitcad#543), as a
    /// sweep's [`SweepSpec::path_frame`]; `None`: at right angles to it.
    /// Only with a centre line.
    pub centerline_frame: Option<PathFrame<'a>>,
    /// The sections keep their direction along the centre line, only moving
    /// along it (mitcad#547), as a sweep's parallel orientation. Only with a
    /// centre line and without a frame.
    pub centerline_parallel: bool,
    /// Tangent Edges: Merge (mitcad#2162): each section's runs of edges
    /// meeting tangentially (within 1e-6 rad) joined into one edge by arc
    /// length (within 1e-8 mm), so that the side between them is one face,
    /// tangent-continuous across the former joins; such a face is named
    /// after the first edge of its run (a section smooth all round after
    /// its edge whose name sorts first). False: every edge its own face.
    pub merge_tangent_edges: bool,
    /// The faces Perpendicular ends leave at right angles (mitcad#2345),
    /// a body's face each; `None`: the section's own face or plane. At a
    /// chain a Tangent end's face too (mitcad#4438): the face it continues
    /// across the boundary edges the chain runs along.
    pub start_face: Option<LoftFace<'a, S>>,
    pub end_face: Option<LoftFace<'a, S>>,
    /// Reverse Edge Pairing (mitcad#4438): open chains without rails are
    /// matched as before, then every chain after the first turned round, so
    /// that the first two meet at their other ends. Only for chains, not
    /// with a closed loft or a ruled one through more than two sections;
    /// rails keep their own matching.
    pub reverse_pairing: bool,
    /// Keep Opening (mitcad#5928): two face sections, planar faces of one
    /// hole each, in an open solid loft without rails or a centre line,
    /// free ends or a Tangent end at one of them: the outer boundaries
    /// lofted into the outside, the holes into the opening cut out of it
    /// (a hollow loft's faces), a Tangent end continuing the outer and the
    /// inner walls alike, nothing along an edge the faces share. False: a
    /// face lofts its outer boundary.
    pub keep_opening: bool,
    /// Matching points (mitcad#4669): each match one point per section, in
    /// the sections' order (a point section's own point), that meet along
    /// one line of the loft: the sections are split at them and matched
    /// from the first match's points as rails match them, without bending
    /// towards them. Open sections (mitcad#6198) by the points' order along
    /// them, one match between their ends by the kernel's own pairing of
    /// the ends (`reverse_pairing` turns it round); a hollow loft's matches
    /// each on both outer outlines or on both holes. Not with rails or a
    /// centre line.
    pub matches: Vec<Vec<[f64; 3]>>,
    /// The inner sections (indices, not the first or the last) the loft
    /// crosses at right angles to their planes (mitcad#4669): the
    /// derivative across each, at every point of it, the loft's own turned
    /// onto the plane's normal towards the next section. Sections in a
    /// plane only; not ruled, nor along a centre line; along rails
    /// (mitcad#6198) only where every rail crosses the section so.
    pub perpendicular_at: Vec<usize>,
}

/// A face of a body that a loft's Perpendicular end leaves at right angles
/// (mitcad#2345); the section lies on it.
#[derive(Debug, Clone, Copy)]
pub struct LoftFace<'a, S> {
    pub body: &'a S,
    pub face: &'a FaceName,
}

/// The section of a pipe: a circle of diameter `size`, or a square or an
/// equilateral triangle inside a circle of that diameter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipeSection {
    #[default]
    Circular,
    Square,
    Triangular,
}

/// How a pipe turns at the sharp corners of its path (mitcad#1448):
/// `Mitered` runs the sides on until they meet in the corner's bisecting
/// plane; `Rounded` turns the section about the corner, the outside of the
/// corner swept round by it (OCCT's round corner).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipeCorners {
    #[default]
    Mitered,
    Rounded,
}

/// Input of [`crate::Kernel::pipe`]: the section at right angles to the
/// path at its start, swept `extent1` of the path's length along it (and on
/// a closed path `extent2` of it backwards from the start). A square's sides
/// and a triangle's first corner follow the path's plane: a corner of the
/// triangle points along the normal of the path in its plane. A `thickness`
/// makes it hollow, the wall inside the section. `corners` gives the joints
/// at the path's sharp corners; where they cannot be built that way, the
/// other kind is tried, then the section turned through the corner.
///
/// Faces: `side<i>` for the section's edges (`side0` for a circle, the
/// square's and the triangle's sides counter-clockwise about the path),
/// `inner<i>` for a hollow pipe's inside, `start` and `end` caps as for a
/// sweep.
#[derive(Debug, Clone, Copy)]
pub struct PipeSpec<'a> {
    pub feature: FeatureUid,
    pub path: &'a [PathCurve],
    pub extent1: f64,
    pub extent2: f64,
    pub section: PipeSection,
    pub size: f64,
    pub thickness: Option<f64>,
    pub corners: PipeCorners,
}

/// The section of a coil: a circle of diameter `size`, or a square or an
/// equilateral triangle inside a circle of that diameter, a corner pointing
/// out of the coil (`triangular_external`) or into it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoilSection {
    #[default]
    Circular,
    Square,
    TriangularExternal,
    TriangularInternal,
}

/// Where a coil's section lies relative to its diameter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoilPosition {
    /// Inside the diameter, touching it.
    Inside,
    /// Its centre on the diameter.
    #[default]
    OnCenter,
    /// Outside the diameter, touching it.
    Outside,
}

/// Input of [`crate::Kernel::coil`]: a helix about the frame's normal
/// through its origin, starting on its x axis and turning counter-clockwise
/// about the normal (right hand) unless `clockwise`, `revolutions` turns
/// rising `pitch` per turn; a positive `angle` widens it as it rises (a
/// cone). A `spiral` lies in the frame's plane and grows `pitch` in radius
/// per turn. The section is at right angles to the helix.
///
/// `ends` (radians, all zero for none; mitcad#3361): the start's flat part
/// and transition, the end's transition and flat part, as a helix's
/// [`HelixSpec::ends`]: the section turns without rising over a flat part
/// (the start's on the frame's plane), the pitch changes linearly over a
/// transition, both in addition to `revolutions`; a cone's growth follows
/// the rise. Not for a spiral.
///
/// `setbacks` (radians, zero for none; mitcad#8169): how far a coil with
/// `ends` is cut back from each of its original ends; a coil without ends is
/// given as the shorter one it then is.
///
/// Faces: `side<i>` for the section's edges, caps `start` and `end`.
#[derive(Debug, Clone, Copy)]
pub struct CoilSpec {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub diameter: f64,
    pub revolutions: f64,
    pub pitch: f64,
    pub angle: f64,
    pub spiral: bool,
    pub clockwise: bool,
    pub section: CoilSection,
    pub position: CoilPosition,
    pub size: f64,
    pub ends: [f64; 4],
    pub setbacks: [f64; 2],
    /// Each side face also named as it was before the coil was built in
    /// pieces of a third of a turn (`side0_whole`, mitcad#7056): for a coil
    /// saved without the choice, whose references may mean the whole faces.
    pub whole_names: bool,
}

/// Where the thickness of a rib or a web lies: both ways from its curves,
/// on side 1 or on side 2. For a rib side 1 is along the sketch normal; for
/// a web it is to the left of each curve looking along it (the sketch
/// normal up).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThicknessLocation {
    #[default]
    Symmetric,
    Side1,
    Side2,
}

/// Input of [`crate::Kernel::rib`]. A rib grows from one open chain of
/// sketch curves in the sketch plane, at right angles to the chain's chord
/// (to its left, the sketch normal up, or to its right with `flip`); its
/// thickness is across the sketch plane. A web grows from each chain (lines
/// and arcs) along the sketch normal (against it with `flip`); its
/// thickness is in the sketch plane. Either runs `depth`, or without one
/// up to the faces of `bodies` it reaches first; it must then be closed off
/// by them.
///
/// Faces of a rib: `side(<curve>)` along the curves, `wall1` and `wall2`
/// (its sides along and against the sketch normal), `tip0` and `tip1` at
/// the chain's start and end, `end` at the depth. Of a web, per curve:
/// `wall1(<curve>)` and `wall2(<curve>)` (left and right), `tip0(<curve>)`
/// and `tip1(<curve>)`, `start(<curve>)` in the sketch plane and
/// `end(<curve>)` at the depth.
///
/// A web's walls are joined where their curves' ends meet (mitcad#1968):
/// mitred where two meet, by the hull of their ends where three or more do.
///
/// With `extend_ends` (a rib's, mitcad#1746; a web's free ends, those
/// touching no other curve, mitcad#1968) each open end of the
/// chain is continued straight along its end tangent until the rib, across
/// its whole thickness and depth, meets the faces of `bodies`: the
/// continuation fills up to a curved or slanted face with no gap, and
/// `end_offset` moves the faces it stops at along that tangent (positive:
/// further into them). Faces of a continuation: `extend0` or `extend1`
/// along it, its tip `tip0` or `tip1`. An end whose continuation meets no
/// face of the bodies within their bounds stays as drawn, and the shape
/// carries a note saying so ([`crate::Kernel::notes`]). An end past a wall
/// the curves cross is cut back to that wall instead.
///
/// With `direction` (a rib's, a unit vector in the sketch plane) the rib
/// grows along it instead of at right angles to the chord (mitcad#1746);
/// `flip` turns it as it turns the chord's.
///
/// With `draft_angle` (radians, 0 for none; mitcad#2102) both sides lean
/// by that angle so that the wall is thicker where it meets the bodies:
/// `thickness` is measured at the curves, and at a distance `u` from them
/// the wall is `thickness + 2 u tan(draft_angle)` thick, each side moved
/// `u tan(draft_angle)` out of where `location` puts it. A rib widens from
/// its curves the way it grows. A web whose curves lie on a face of
/// `bodies` (the material just behind the sketch plane) narrows the way
/// it grows from the sketch plane; any other web widens. A negative angle
/// does the opposite. The draft is built into the tool, so To Next and
/// `extend_ends` are solved for the drafted wall; an angle that makes the
/// sides meet before the wall's far end fails. Face names are as without.
///
/// With `far` (a rib's, by a depth; mitcad#2398, Normal to Curves) the rib
/// grows from each point of its curves at right angles to them: its band in
/// the sketch plane lies between the chain and `far`, the chain's offset by
/// the depth in the plane (the model computes it as the sketch's Offset
/// does, [`RibFarCurve`]), from the far point across from the chain's start
/// to the one across from its end. `direction` is then none. Faces: the
/// far side `end(<curve>)` after the chain's curve each piece is the offset
/// of, a round corner's `corner(<curve>)` after the curve before it; the
/// others as without. A continued end's band runs from the chain's end to
/// the far side's. With a draft, the sides lean with the distance from the
/// curves: each side of a piece of `far` is the ruled face between its
/// chain curve and it (planes between lines, cones between arcs), a round
/// corner's the cone about the chain's corner.
#[derive(Debug, Clone)]
pub struct RibSpec<'a, S> {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub web: bool,
    pub chains: &'a [Vec<PathCurve>],
    pub thickness: f64,
    pub location: ThicknessLocation,
    pub depth: Option<f64>,
    pub flip: bool,
    pub bodies: Vec<S>,
    pub extend_ends: bool,
    pub end_offset: f64,
    pub direction: Option<[f64; 3]>,
    pub draft_angle: f64,
    /// Normal to Curves (mitcad#2398): the far side; empty for any other
    /// direction.
    pub far: &'a [RibFarCurve],
}

/// A piece of the far side of a rib grown Normal to Curves (mitcad#2398,
/// [`RibSpec::far`]), in order from the far point across from the chain's
/// start, each running the way the chain runs: the offset of the chain's
/// curve `near` (its index in the chain), or with `corner` the round arc
/// about that curve's end that joins its offset to the next one's. `curve`
/// is named after the chain's curve.
#[derive(Debug, Clone, PartialEq)]
pub struct RibFarCurve {
    pub curve: PathCurve,
    pub near: usize,
    pub corner: bool,
}

/// Input of [`crate::Kernel::helix`] (additive and subtractive helices,
/// mitcad#4): the regions turned about the axis through `origin`
/// along `direction` (a unit vector) while they move along it, a screw
/// motion of `revolutions` turns rising `pitch` each, right-handed about
/// the direction unless `left_handed`. Every section of the result in a
/// plane through the axis is the profile turned there.
///
/// Faces: `side(<segment>)` from each profile segment, caps
/// `start(<region>)` at the profile and `end(<region>)` at the far end.
#[derive(Debug, Clone, Copy)]
pub struct HelixSpec<'a, S> {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub regions: &'a [ProfileRegion],
    pub origin: [f64; 3],
    pub direction: [f64; 3],
    pub pitch: f64,
    pub revolutions: f64,
    pub left_handed: bool,
    /// Outwards per turn (0: a screw motion; mitcad#59).
    pub growth: f64,
    /// `direction` is against the helix's axis (the construction with
    /// `freecad` depends on it).
    pub flip: bool,
    /// A growth is built as the files that the FreeCAD import reads have it
    /// (mitcad#83), not by Mitcad's own construction: the profiles follow
    /// the Frenet frame of a spiral of the same pitch and growth a hundred
    /// times as far from the axis (see `geometry::HelixSweepSpec`).
    pub freecad: bool,
    /// With `freecad`: as files of FreeCAD 0.21 have it (mitcad#2818), not
    /// as those of 1.0 and 1.1: along that far spiral in one edge per turn,
    /// the profiles' frame turned towards the same spiral lowered along the
    /// axis (an auxiliary spine) instead of the Frenet frame.
    pub freecad_0_21: bool,
    /// The bodies the result is cut from, joined to or intersected with:
    /// where a profile side lies on one of their cylinders about the axis,
    /// the result is built so that booleans with them work (mitcad#60; see
    /// `geometry::HelixSweepSpec`).
    pub bodies: &'a [S],
    /// The ends' angles (radians, 0 for none; mitcad#235): the start's
    /// flat and transition, the end's transition and flat (see
    /// the model's `features::helix::HelixEnd`).
    pub ends: [f64; 4],
    /// The pieces' seams shifted by this many turns (0 for none, less
    /// than a third; mitcad#235): the same shape, built so that a boolean
    /// that failed where the pieces' seams meet seams of the bodies'
    /// faces about the axis can be retried (see `geometry::HelixSweepSpec`).
    pub piece_shift: f64,
}

// Sweeps and pipes that pass through themselves (mitcad#1697).

/// The information ([`crate::Kernel::infos`]) a sweep's or a pipe's solid
/// carries when its profile passes through itself along the path (a bend
/// tighter than the profile reaches, a straight piece too short for its
/// miters, a path that comes back near itself) and the geometry built it
/// in pieces fused into one solid; the geometry's `kFoldsResolved`.
pub const FOLDS_RESOLVED: &str = "the swept profile passes through itself along the path; it was built in pieces joined into one solid";
