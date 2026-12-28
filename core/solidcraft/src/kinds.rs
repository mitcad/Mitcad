// SPDX-License-Identifier: MIT
//! Typed definitions of the feature kinds the import maps (SolidCraft's
//! `FeatureKind` variants and the types they use, `crates/doc/src/document.rs`,
//! `construct.rs`). Expressions stay text ([`crate::expr`] translates them);
//! a plain number in an expression field is read as its text.

use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::document::Mat;
use crate::sketch::Sketch;

pub type Vec3 = [f64; 3];

/// An expression: a string, or a number written as one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Expr(pub String);

impl<'de> Deserialize<'de> for Expr {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        match Value::deserialize(d)? {
            Value::String(s) => Ok(Expr(s)),
            Value::Number(n) => Ok(Expr(n.to_string())),
            other => Err(D::Error::custom(format!("an expression, not {other}"))),
        }
    }
}

impl Expr {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An explicit plane: origin and axes (normal x × y).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Plane {
    pub origin: Vec3,
    pub x_dir: Vec3,
    pub y_dir: Vec3,
}

/// Where a sketch lies, or any plane a feature uses.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlaneRef {
    /// `XY`, `XZ` or `YZ`.
    Origin {
        name: String,
    },
    Custom {
        plane: Plane,
    },
    /// An explicit plane whose origin is length expressions.
    Placed {
        origin: [Expr; 3],
        x_dir: Vec3,
        y_dir: Vec3,
    },
    Offset {
        base: Box<PlaneRef>,
        distance: Expr,
    },
    /// Another plane moved along its normal through a point (format 36).
    ThroughPoint {
        base: Box<PlaneRef>,
        point: Box<GeoRef>,
    },
    /// Turned about a line (world coordinates) by an angle; with `line`, an
    /// edge or round face of the model found again (format 39), the axis
    /// where it was when picked. The axis's origin may be length
    /// expressions (format 59).
    AtAngle {
        base: Box<PlaneRef>,
        axis_origin: [Expr; 3],
        axis_dir: Vec3,
        angle: Expr,
        #[serde(default)]
        line: Option<Box<GeoRef>>,
        /// Only the axis direction, projected onto the base, turning about
        /// the line through `pivot` or the base's origin (format 51).
        #[serde(default)]
        direction_only: bool,
        #[serde(default)]
        pivot: Option<Box<GeoRef>>,
        /// The base brought onto the axis first (format 74): moved along
        /// its normal and tilted by the least turn that makes it hold the
        /// axis, so the plane goes through the whole axis.
        #[serde(default)]
        through_axis: bool,
        /// No plane was picked (format 93): the base is XY, or XZ while the
        /// axis is square to XY.
        #[serde(default)]
        auto_base: bool,
    },
    /// The plane a sketch lies on, its origin at the middle of the
    /// sketch's curves (format 85).
    Sketch {
        sketch: u64,
    },
    /// An origin datum of a component's placement (format 52): its XY, XZ
    /// or YZ, as the key `o:<occurrence ids>/origin/<item>`.
    Datum {
        datum: String,
    },
    /// A construction plane feature, by id (format 40; older designs' names
    /// are ids after the upgrade). `placement`: where the plane's component
    /// stood relative to the sketch's when it was picked, for a plane of
    /// another component (format 58).
    Construction {
        feature: u64,
        #[serde(default)]
        placement: Option<Mat>,
    },
    /// Seen from its other side: a half turn about its x axis, or its y
    /// axis with `about_y`.
    Flipped {
        base: Box<PlaneRef>,
        #[serde(default)]
        about_y: bool,
    },
    Midplane {
        a: Box<GeoRef>,
        b: Box<GeoRef>,
    },
    TwoEdges {
        a: Box<GeoRef>,
        b: Box<GeoRef>,
    },
    /// Through a line and a point off it (format 47).
    AxisPoint {
        axis: Box<GeoRef>,
        point: Box<GeoRef>,
    },
    ThreePoints {
        a: Box<GeoRef>,
        b: Box<GeoRef>,
        c: Box<GeoRef>,
    },
    /// Tangent to a round face over `at`; with a `reference` (format 48),
    /// where the face turns towards it, turned by `angle`.
    Tangent {
        face: Box<GeoRef>,
        at: Vec3,
        #[serde(default)]
        reference: Option<Box<GeoRef>>,
        #[serde(default)]
        angle: Option<Expr>,
        /// Touching where this point is (format 99), found again on each
        /// evaluation.
        #[serde(default)]
        point: Option<Box<GeoRef>>,
    },
    /// Square to a path `t` of the way along it; with `chain` (format 80)
    /// an edge brings the edges that continue it smoothly, a sketch curve
    /// the curves of its sketch that do; with `lie_along` (format 80) the
    /// plane holds the path's tangent and stands square to the path's own
    /// plane, facing out of its turn.
    AlongPath {
        path: Box<GeoRef>,
        t: Expr,
        #[serde(default)]
        chain: bool,
        #[serde(default)]
        lie_along: bool,
    },
    Perpendicular {
        plane: Box<GeoRef>,
        line: Box<GeoRef>,
    },
    /// Through a point, square to a straight edge, sketch line or axis
    /// (format 64).
    SquareToLine {
        line: Box<GeoRef>,
        point: Box<GeoRef>,
    },
    /// A planar body face picked at `at`; `plane` is the plane it had.
    Face {
        plane: Plane,
        at: Vec3,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        anchor: Option<Value>,
        /// The plane's origin is the middle of the face as it is now
        /// (format 85).
        #[serde(default)]
        centred: bool,
    },
}

/// A construction reference.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GeoRef {
    Point {
        p: Vec3,
    },
    Origin,
    Vertex {
        at: Vec3,
        #[serde(default)]
        edges: Option<Vec<String>>,
    },
    Edge {
        at: Vec3,
        #[serde(default)]
        name: Option<String>,
    },
    Face {
        at: Vec3,
        #[serde(default)]
        name: Option<String>,
        /// The body it was picked on, where several have a face of the
        /// name (format 91).
        #[serde(default)]
        body: Option<String>,
    },
    /// An edge on one placement of its component (format 85); the body and
    /// the point as the body's component has them.
    PlacedEdge {
        body: String,
        path: Vec<u64>,
        #[serde(default)]
        author_path: Vec<u64>,
        at: Vec3,
        name: String,
    },
    Plane {
        plane: PlaneRef,
    },
    World {
        axis: String,
    },
    /// A construction axis or point feature, by its id.
    Axis {
        feature: u64,
    },
    ConstructPoint {
        feature: u64,
    },
    SketchPoint {
        sketch: u64,
        point: String,
    },
    SketchCurve {
        sketch: u64,
        curve: String,
    },
    /// The plane a sketch lies on, by the sketch's feature id (format 78),
    /// found again on each evaluation.
    SketchPlane {
        sketch: u64,
    },
    /// An origin datum of a component's placement (format 52): its point,
    /// an axis or a plane, as the key `o:<occurrence ids>/origin/<item>`.
    Datum {
        datum: String,
    },
    /// A snap point (format 55): the center or middle (`kind`) of the edge,
    /// face or sketch curve `of`, picked at `at`.
    Snap {
        of: Box<GeoRef>,
        kind: String,
        at: Vec3,
        #[serde(default)]
        end: Option<usize>,
    },
}

/// A component's origin datum by its key (`o:2/3/origin/XY`, SolidCraft's
/// `DatumRef::parse_key`): the occurrence ids of the placement, root first,
/// and the item (`O`, `X`, `Y`, `Z`, `XY`, `XZ` or `YZ`, upper case).
pub fn datum_key(key: &str) -> Option<(Vec<u64>, String)> {
    if key.len() > 2048 {
        return None;
    }
    let (ids, item) = key.strip_prefix("o:")?.rsplit_once("/origin/")?;
    if ids.is_empty() || ids.split('/').count() > 64 {
        return None;
    }
    let path = ids
        .split('/')
        .map(|id| {
            id.parse::<u64>()
                .ok()
                .filter(|n| *n != 0 && n.to_string() == id)
        })
        .collect::<Option<Vec<_>>>()?;
    let item = item.to_ascii_uppercase();
    matches!(item.as_str(), "O" | "X" | "Y" | "Z" | "XY" | "XZ" | "YZ").then_some((path, item))
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AxisDef {
    ThroughFace { face: GeoRef },
    NormalToFace { face: GeoRef, point: GeoRef },
    TwoPlanes { a: GeoRef, b: GeoRef },
    TwoPoints { a: GeoRef, b: GeoRef },
    Edge { edge: GeoRef },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PointDef {
    At {
        point: GeoRef,
    },
    TwoEdges {
        a: GeoRef,
        b: GeoRef,
    },
    ThreePlanes {
        a: GeoRef,
        b: GeoRef,
        c: GeoRef,
    },
    Center {
        of: GeoRef,
    },
    EdgeAndPlane {
        edge: GeoRef,
        plane: GeoRef,
        /// The second of the two points where a round edge crosses the
        /// plane (format 99).
        #[serde(default)]
        other_side: bool,
    },
    /// `t` of the way along a path; with `chain` (format 80), along the
    /// smooth chain it starts, as a plane along a path takes it.
    AlongPath {
        path: GeoRef,
        t: Expr,
        #[serde(default)]
        chain: bool,
    },
    /// The average (centroid) of two or more points (format 67).
    Average {
        points: Vec<GeoRef>,
    },
}

/// Which closed profiles of a sketch a feature uses.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProfileSel {
    #[default]
    All,
    /// By index in SolidCraft's solved profile list.
    Indices {
        indices: Vec<usize>,
    },
    /// Profiles whose outer loop is made of these curves (or their pieces).
    /// `sides` (format 75): for each loop the side of each of its curves
    /// the profile lay on, or empty.
    Curves {
        loops: Vec<Vec<String>>,
        #[serde(default)]
        sides: Vec<Vec<SidedCurve>>,
    },
    /// What a solid feature takes when nothing was picked (formats 96 and
    /// 100): every drawn profile, a loop inside another its hole and a gap
    /// between crossing loops open. `DrawnMaterialFilled` keeps what a loop
    /// crossing itself covers twice.
    DrawnMaterial,
    DrawnMaterialFilled,
    /// Every letter of these sketch texts (their links), counters left open.
    TextRegions {
        links: Vec<String>,
    },
    /// Profiles by the curves of their outer loops and the side of each the
    /// profile lies on.
    SidedCurves {
        loops: Vec<Vec<SidedCurve>>,
    },
    /// Picks of one profile each, every one in its own form.
    Mixed {
        picks: Vec<ProfileSel>,
    },
    OffsetBoundaries {
        associations: Vec<String>,
    },
    /// Outer boundaries and holes made of exactly these curves.
    WholeBoundaries {
        profiles: Vec<WholeBoundary>,
    },
    /// The profile holding each sketch point.
    Points {
        points: Vec<[f64; 2]>,
    },
    /// Every profile inside the faces these links of the sketch project
    /// (format 76, `face-extrude-whole-face`; mitcad#4893): the ids of the
    /// sketch's face projections, found again from the faces' outlines.
    LinkedFaces {
        links: Vec<String>,
    },
}

/// A curve of a profile's outer loop and the side of it the profile lies
/// on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SidedCurve {
    pub curve: String,
    pub side: CurveSide,
}

/// Inside or outside a circle or an arc's circle, left or right of a line
/// along its direction, or both (a line that cuts a ring open).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveSide {
    Inside,
    Outside,
    Left,
    Right,
    Both,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WholeBoundary {
    pub outer: Vec<String>,
    #[serde(default)]
    pub holes: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    #[default]
    NewBody,
    Join,
    Cut,
    Intersect,
}

impl Operation {
    pub fn as_str(self) -> &'static str {
        match self {
            Operation::NewBody => "new_body",
            Operation::Join => "join",
            Operation::Cut => "cut",
            Operation::Intersect => "intersect",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Positive,
    Negative,
    Symmetric,
}

/// How a symmetric distance is read: per side (older designs) or in
/// total.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtrudeConvention {
    #[default]
    LegacyPerSide,
    TotalDistance,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Extent {
    pub distance: Expr,
    #[serde(default)]
    pub convention: ExtrudeConvention,
    #[serde(default)]
    pub direction: Direction,
    #[serde(default)]
    pub distance2: Option<Expr>,
    #[serde(default)]
    pub start_offset: Option<Expr>,
    #[serde(default)]
    pub through_all: bool,
    #[serde(default)]
    pub taper: Option<Expr>,
    /// To Object: the face (or point) picked here.
    #[serde(default)]
    pub to: Option<Vec3>,
    #[serde(default)]
    pub to_offset: Option<Expr>,
    /// From Object.
    #[serde(default)]
    pub from: Option<Vec3>,
    /// How a taper closes sharp corners (format 49): `preserve_curvature`,
    /// `tangent` or `round`; none: the kernel's choice per profile.
    #[serde(default)]
    pub corner: Option<String>,
    /// A Join To Object leaves the body it runs to apart (format 49).
    #[serde(default)]
    pub to_body_apart: bool,
    /// Two sides of entered distances read as designs before format 51
    /// read them: the second side goes to the other side of the first,
    /// wherever a negative first distance sent it. Without it (format 51)
    /// Direction fixes the sides and a sign turns only its own side over.
    #[serde(default)]
    pub second_follows_first: bool,
    /// Where the other components stood, relative to the extrude's own,
    /// when its object was picked (format 57): `[{component, placement}]`.
    #[serde(default)]
    pub picked_placements: Vec<Value>,
    /// From Object on a slanted flat face starts on a plane parallel to
    /// the sketch, at the level where the face meets the middle of the
    /// profiles, as designs before format 58 read it; without it the start
    /// lies on the face.
    #[serde(default)]
    pub from_level: bool,
    /// A symmetric extrude that was one-sided: the way it went then
    /// (format 59), which cap answers to `start`.
    #[serde(default)]
    pub one_sided_direction: Option<Direction>,
    /// Through All as designs before format 52 read it: the reach goes to
    /// the side Direction names, whatever the sign of the saved distance.
    /// Without it a negative saved distance turns Through All over, as it
    /// turns an entered distance. Designs of format 51 and older get it on
    /// every Through All extrude as they are read
    /// ([`crate::SolidcraftFile::from_value`], as SolidCraft's format 76
    /// marks them; mitcad#4458).
    #[serde(default)]
    pub through_all_by_direction: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ThinWall {
    pub curves: Vec<String>,
    pub thickness: Expr,
    #[serde(default)]
    pub side: ThinSide,
    #[serde(default)]
    pub thickness2: Option<Expr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThinSide {
    #[default]
    Center,
    Inside,
    Outside,
    TwoSides,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SketchFeature {
    pub plane: PlaneRef,
    pub sketch: Sketch,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Extrude {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: ProfileSel,
    pub extent: Extent,
    #[serde(default)]
    pub operation: Operation,
    #[serde(default)]
    pub targets: Vec<String>,
    #[serde(default)]
    pub thin: Option<ThinWall>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AxisRef {
    /// A line of the profile's sketch, or of the sketch `sketch` (format
    /// 52).
    SketchLine {
        curve: String,
        #[serde(default)]
        sketch: Option<u64>,
    },
    /// `x` or `y` of the sketch.
    SketchAxis { axis: String },
    /// World `X`, `Y` or `Z`.
    World { axis: String },
    /// A fixed line; its origin numbers, or length expressions (format 51).
    Line { origin: [Expr; 3], dir: Vec3 },
    /// An edge or round face of the model, found again (format 39).
    Model { geo: GeoRef },
    /// A construction axis feature, by its id (format 31).
    Construction { feature: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevolveConvention {
    #[default]
    LegacyAxisStart,
    SketchNormal,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Revolve {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: ProfileSel,
    pub axis: AxisRef,
    pub angle: Expr,
    #[serde(default)]
    pub operation: Operation,
    #[serde(default)]
    pub targets: Vec<String>,
    #[serde(default)]
    pub angle2: Option<Expr>,
    #[serde(default)]
    pub symmetric: bool,
    #[serde(default)]
    pub convention: RevolveConvention,
    #[serde(default)]
    pub to: Option<Vec3>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FilletStyle {
    #[default]
    Constant,
    Chord,
    Curvature,
    Variable {
        radius2: Expr,
        start: Vec3,
        #[serde(default)]
        mid: Vec<(f64, Expr)>,
        #[serde(default)]
        smooth: bool,
    },
    Spline {
        start: Vec3,
        knots: Vec<f64>,
        radii: Vec<Expr>,
    },
    /// A side, the end to round and the opposite side, in the fillet's
    /// `faces` (format 100); its radius is not used.
    FullRound,
    /// The fillet's radius along one face and `distance2` along the other
    /// (format 78).
    TwoDistance {
        distance2: Expr,
        #[serde(default)]
        flip: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Fillet {
    pub edges: Vec<Vec3>,
    pub radius: Expr,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub style: FilletStyle,
    /// `exact`, `reduce` or `taper`.
    #[serde(default)]
    pub fit: Option<String>,
    /// `rolling` or `g2`.
    #[serde(default)]
    pub corner: Option<String>,
    /// Corners set back by a distance along their edges.
    #[serde(default)]
    pub setbacks: Vec<CornerSetback>,
    /// How two rounds turn where they meet at a sharp side edge (format
    /// 51): `mitre` (none) or `swept` round the edge.
    #[serde(default)]
    pub turn: Option<String>,
    /// Each picked edge's tangent chain rounded with it (format 49: false
    /// rounds only the picked edges).
    #[serde(default = "yes")]
    pub tangent_chain: bool,
    /// Each picked edge's own radius, in the order of `edges` (format 60);
    /// empty: every edge takes `radius`.
    #[serde(default)]
    pub edge_radii: Vec<Expr>,
}

/// A fillet corner at `vertex` set back `distance` along its edges.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CornerSetback {
    pub vertex: Vec3,
    pub distance: Expr,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Chamfer {
    pub edges: Vec<Vec3>,
    pub distance: Expr,
    #[serde(default)]
    pub distance2: Option<Expr>,
    #[serde(default)]
    pub angle: Option<Expr>,
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub body: Option<String>,
    /// As a fillet's (format 49).
    #[serde(default = "yes")]
    pub tangent_chain: bool,
}

fn z_axis() -> [Expr; 3] {
    ["0", "0", "1"].map(|e| Expr(e.to_owned()))
}

fn z_dir() -> Vec3 {
    [0.0, 0.0, 1.0]
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BoxPrimitive {
    pub corner: [Expr; 3],
    pub length: Expr,
    pub width: Expr,
    pub height: Expr,
    #[serde(default)]
    pub operation: Operation,
    /// Placed by its center (format 54): `corner` is the center.
    #[serde(default)]
    pub centred: bool,
    /// The box turned about its `corner` point by this rotation (format
    /// 77), without a translation; none: square to the component's axes.
    #[serde(default)]
    pub turn: Option<crate::document::Mat>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Cylinder {
    pub base: [Expr; 3],
    /// From the bottom to the top: unitless expressions (format 66), plain
    /// numbers for a fixed direction.
    #[serde(default = "z_axis")]
    pub axis: [Expr; 3],
    pub radius: Expr,
    pub height: Expr,
    #[serde(default)]
    pub operation: Operation,
    /// Placed by distances from up to two straight edges of the face it
    /// stands on (format 41); `base` is where it was placed.
    #[serde(default)]
    pub references: Vec<EdgeDistance>,
}

/// A cone or truncated cone (format 40): its base circle's centre and
/// radius, the radius `height` along `axis` (0: an apex).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Cone {
    pub base: [Expr; 3],
    /// As a cylinder's.
    #[serde(default = "z_axis")]
    pub axis: [Expr; 3],
    pub radius: Expr,
    pub top_radius: Expr,
    pub height: Expr,
    #[serde(default)]
    pub operation: Operation,
    /// As a cylinder's (format 78).
    #[serde(default)]
    pub references: Vec<EdgeDistance>,
}

/// A distance from a straight edge of a face, by a point on the edge: a
/// hole's, a cylinder's or a cone's reference.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct EdgeDistance {
    pub edge: Vec3,
    pub distance: Expr,
    /// The edge is a circle or an arc (format 77): the centre goes on its
    /// centre, moved by this, and `distance` is not used.
    #[serde(default)]
    pub circle: Option<CircleOffset>,
}

/// How far a centre sits from its reference circle's, in the circle's
/// frame.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct CircleOffset {
    pub x: Expr,
    pub y: Expr,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Sphere {
    pub center: [Expr; 3],
    pub radius: Expr,
    #[serde(default)]
    pub operation: Operation,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Torus {
    pub center: [Expr; 3],
    pub major: Expr,
    pub minor: Expr,
    #[serde(default)]
    pub operation: Operation,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Combine {
    pub target: String,
    pub tools: Vec<String>,
    pub operation: Operation,
    #[serde(default)]
    pub keep_tools: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PatternKind {
    Rectangular {
        dir1: Vec3,
        count1: Expr,
        spacing1: Expr,
        #[serde(default)]
        dir2: Option<Vec3>,
        #[serde(default)]
        count2: Option<Expr>,
        #[serde(default)]
        spacing2: Option<Expr>,
        /// `right` (the default), `left` or `center`.
        #[serde(default)]
        alignment: Option<String>,
        #[serde(default)]
        alignment2: Option<String>,
        #[serde(default)]
        reversed: bool,
        #[serde(default)]
        reversed2: bool,
    },
    Circular {
        /// A point on the axis: numbers, or length expressions (format 48).
        origin: [Expr; 3],
        axis: Vec3,
        count: Expr,
        angle: Expr,
        #[serde(default)]
        alignment: Option<String>,
        #[serde(default)]
        reversed: bool,
        /// An edge or round face the copies turn about (format 39).
        #[serde(default)]
        axis_ref: Option<GeoRef>,
        /// A construction axis the copies turn about (format 31), by its
        /// feature's id (format 91; older designs' names are ids after the
        /// upgrade).
        #[serde(default)]
        axis_feature: Option<u64>,
    },
    Path {
        path_sketch: u64,
        path: Vec<String>,
        count: Expr,
        spacing: Expr,
        #[serde(default)]
        extent: bool,
        #[serde(default)]
        flip: bool,
        #[serde(default)]
        orient: bool,
    },
}

/// The copied features are feature ids (format 40; older designs' names
/// are ids after the upgrade, 0 for a name that found none).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Pattern {
    pub features: Vec<u64>,
    pub pattern: PatternKind,
    #[serde(default)]
    pub bodies: Vec<String>,
    /// The occurrence path each of `bodies` was picked at (format 58);
    /// empty: the bodies as their own components hold them.
    #[serde(default)]
    pub placements: Vec<Vec<u64>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Mirror {
    pub features: Vec<u64>,
    pub plane: PlaneRef,
    #[serde(default)]
    pub bodies: Vec<String>,
    #[serde(default)]
    pub combine: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HoleKind {
    #[default]
    Simple,
    Drilled {
        tip_angle: Expr,
    },
    /// With a drill point below the bore when `tip_angle` is set (format
    /// 36), else flat.
    Counterbore {
        cb_diameter: Expr,
        cb_depth: Expr,
        #[serde(default)]
        tip_angle: Option<Expr>,
        /// Two printing layers this thick below the counterbore's floor, a
        /// slot as wide as the hole and then a square (format 51).
        #[serde(default)]
        bridge: Option<Expr>,
    },
    Countersink {
        cs_diameter: Expr,
        cs_angle: Expr,
        #[serde(default)]
        tip_angle: Option<Expr>,
    },
}

/// A thread's runout at one end (format 49): `standard` (2.5 pitches),
/// `short` (1.25) or a length.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadRunout {
    Standard,
    Short,
    Length { length: Expr },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SketchPoints {
    pub sketch: u64,
    pub ids: Vec<String>,
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub single: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Hole {
    pub position: Vec3,
    #[serde(default)]
    pub at: Option<[Expr; 3]>,
    /// Into the material: unitless expressions, plain numbers for a fixed
    /// direction.
    #[serde(default = "z_axis")]
    pub direction: [Expr; 3],
    pub diameter: Expr,
    #[serde(default)]
    pub depth: Option<Expr>,
    #[serde(default)]
    pub hole: HoleKind,
    #[serde(default)]
    pub points: Option<SketchPoints>,
    #[serde(default)]
    pub thread: Option<String>,
    /// The tapped thread's depth from the wall's entry (format 36); none:
    /// the wall's useful length.
    #[serde(default)]
    pub thread_depth: Option<Expr>,
    /// `right` (none) or `left` (format 49).
    #[serde(default)]
    pub hand: Option<String>,
    /// The tapped thread cut into the wall (format 49).
    #[serde(default)]
    pub modeled: bool,
    /// Its depths are measured from `position` (`position`, format 77), not
    /// from the face it enters (none).
    #[serde(default)]
    pub measure_from: Option<String>,
    /// It starts at `position` itself, in the air (format 78), not on the
    /// face ahead of it.
    #[serde(default)]
    pub from_position: bool,
    /// A direction that leaves the face the hole starts on is mirrored into
    /// it (designs before format 78); later ones drill the way they say.
    #[serde(default)]
    pub mirror_outward: bool,
    /// A modelled tapped thread's runout towards the bottom (format 49).
    #[serde(default)]
    pub ease_out: Option<ThreadRunout>,
    #[serde(default)]
    pub to: Option<Vec3>,
    /// Placed by distances from up to two straight edges of its face
    /// (format 35); `position` is where it was placed.
    #[serde(default)]
    pub references: Vec<EdgeDistance>,
    /// The tapped thread's tolerance class (`6H`, `2B`; format 57): a
    /// drawing's callout, which changes neither the drill nor the thread.
    #[serde(default)]
    pub thread_class: Option<String>,
    /// Holes at sketch points of a design before format 53: a point inside
    /// a body moves back to the body's surface.
    #[serde(default)]
    pub old_surface_start: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Thread {
    pub face: Vec3,
    #[serde(default)]
    pub designation: Option<String>,
    #[serde(default)]
    pub length: Option<Expr>,
    #[serde(default)]
    pub modeled: bool,
    /// A point near the end it starts at (format 49).
    #[serde(default)]
    pub from: Option<Vec3>,
    /// Where it runs up to instead of a length: `{"face": …}` or
    /// `{"plane": …}`.
    #[serde(default)]
    pub up_to: Option<Value>,
    /// The thread's series (format 77, an older design's form read into
    /// it): `iso_metric_coarse` (none), `iso_metric_fine`, `unc`, `unf`,
    /// `unef`, `un_constant_pitch`, `uns`, `trapezoidal`, `acme`,
    /// `buttress_metric`, `buttress_inch`, `square`, `bspp_g`, `bspt_r`,
    /// `npt` or `custom`, and others.
    #[serde(default)]
    pub series: Option<String>,
    /// How far from the end it starts at the thread starts (format 75).
    #[serde(default)]
    pub offset: Option<Expr>,
    /// A modelled thread's radial clearance (format 89).
    #[serde(default)]
    pub clearance: Option<Expr>,
    /// `right` (none), `left` or `both`.
    #[serde(default)]
    pub hand: Option<String>,
    #[serde(default = "one_start")]
    pub starts: u32,
    /// The runout at the end away from where it starts.
    #[serde(default)]
    pub ease_out: Option<ThreadRunout>,
    /// The chamfered free ends: `none` (none), `start`, `both`, or `end`,
    /// the one away from where it starts (format 99).
    #[serde(default)]
    pub tip: Option<String>,
    #[serde(default)]
    pub chamfer_angle: Option<Expr>,
    #[serde(default)]
    pub chamfer_depth: Option<Expr>,
    /// A thread without a designation sized by the tap drill its hole
    /// matches (designs before format 50), not by its diameter.
    #[serde(default)]
    pub old_auto_size: bool,
    /// Continuous flank faces (format 52): how the thread's faces are
    /// laid out and named, not its shape.
    #[serde(default)]
    pub continuous_flanks: bool,
    /// Other cylindrical faces threaded with the same options, in
    /// selection order (format 57).
    #[serde(default)]
    pub additional_faces: Vec<Vec3>,
    /// The body of each selected face, the first face's first (format 57).
    #[serde(default)]
    pub target_bodies: Vec<String>,
    /// The dialog replaces the single face (format 57): no shape of its own.
    #[serde(default)]
    pub single_face_selection: bool,
}

fn one_start() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LoftSection {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: ProfileSel,
    #[serde(default)]
    pub point: Option<String>,
    /// How the loft closes at `point` (format 77): `pointed` (none) or
    /// `tangent`, in a dome.
    #[serde(default)]
    pub tip: Option<String>,
    /// The curves of a flat loop of a 3D sketch in place of a profile
    /// (format 101).
    #[serde(default)]
    pub loop_3d: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Loft {
    pub sections: Vec<LoftSection>,
    #[serde(default)]
    pub operation: Operation,
    #[serde(default)]
    pub targets: Vec<String>,
    /// Guide rails (format 28).
    #[serde(default)]
    pub rails: Vec<SweepRail>,
    #[serde(default)]
    pub rail_fit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SweepRail {
    pub sketch: u64,
    /// Curves of `sketch`, or of other sketches (format 77).
    pub curves: Vec<PathEntry>,
}

/// One curve of a sweep's path: a curve of the feature's `path_sketch`, by
/// its id alone, or a curve of another sketch, saved with that sketch
/// (format 63).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum PathEntry {
    OfPathSketch(String),
    OfSketch { sketch: u64, curve: String },
}

impl PathEntry {
    /// The sketch the curve is in (`path_sketch` where the entry names
    /// none) and the curve's id.
    pub fn split(&self, path_sketch: u64) -> (u64, &str) {
        match self {
            PathEntry::OfPathSketch(id) => (path_sketch, id),
            PathEntry::OfSketch { sketch, curve } => (*sketch, curve),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Sweep {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: ProfileSel,
    pub path_sketch: u64,
    pub path: Vec<PathEntry>,
    /// The path on a body's edges instead of sketch curves (format 53):
    /// the body and a point on each edge of the chain.
    #[serde(default)]
    pub path_body: Option<String>,
    #[serde(default)]
    pub path_edges: Vec<Vec3>,
    /// `perpendicular` (absent), `parallel` or `{"direction": [x, y, z]}`.
    #[serde(default)]
    pub orientation: Option<Value>,
    #[serde(default)]
    pub twist: Option<Expr>,
    #[serde(default)]
    pub scale: Option<Expr>,
    #[serde(default)]
    pub rails: Vec<SweepRail>,
    #[serde(default)]
    pub rail_fit: Option<String>,
    #[serde(default)]
    pub operation: Operation,
    #[serde(default)]
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Shell {
    pub faces: Vec<Vec3>,
    pub thickness: Expr,
    #[serde(default)]
    pub body: Option<String>,
    /// `inside` (empty), `outside` or `both`.
    #[serde(default)]
    pub direction: String,
    #[serde(default)]
    pub tangent_chain: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Draft {
    pub faces: Vec<Vec3>,
    pub angle: Expr,
    pub neutral: PlaneRef,
    pub pull: Vec3,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ConstructionPlane {
    pub plane: PlaneRef,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FaceAt {
    pub body: String,
    pub point: Vec3,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Split {
    pub body: String,
    pub plane: PlaneRef,
    #[serde(default)]
    pub tool: Option<FaceAt>,
    /// Only the tool face's infinite plane (format 58).
    #[serde(default)]
    pub tool_plane: bool,
    #[serde(default)]
    pub sketch: Option<u64>,
    #[serde(default)]
    pub line: Option<String>,
    /// More curves of `sketch`, joined with `line` into one chain (format
    /// 65).
    #[serde(default)]
    pub curves: Vec<String>,
    /// With sketch curves: an open chain's ends run on past the body
    /// (format 65; else the curves cut as drawn).
    #[serde(default = "yes")]
    pub extend: bool,
    /// What of the tool body cuts (format 65): `extended` (none), `faces`
    /// or `body`.
    #[serde(default)]
    pub tool_sheet: Option<String>,
    /// More whole bodies that cut.
    #[serde(default)]
    pub tool_bodies: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ConstructionAxis {
    pub def: AxisDef,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ConstructionPoint {
    pub def: PointDef,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SplitFace {
    pub faces: Vec<Vec3>,
    #[serde(default)]
    pub body: Option<String>,
    pub plane: PlaneRef,
    #[serde(default)]
    pub tool: Option<FaceAt>,
    #[serde(default)]
    pub sketch: Option<u64>,
    /// The sketch's curves joined end to end first, so a closed loop cuts
    /// along itself only (format 55); else each curve on its own, an open
    /// one extended past its ends.
    #[serde(default)]
    pub loops: bool,
    /// One body per face pick (format 70).
    #[serde(default)]
    pub face_bodies: Vec<String>,
    /// The sketch's 3D curves that split, each on its own.
    #[serde(default)]
    pub wires: Vec<String>,
    /// The direction the sketch's curves are swept along.
    #[serde(default)]
    pub direction: Option<Vec3>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Scale {
    pub bodies: Vec<String>,
    #[serde(default)]
    pub origin: Vec3,
    pub factor: Expr,
    #[serde(default)]
    pub factors: Option<[Expr; 3]>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OffsetFace {
    pub faces: Vec<Vec3>,
    pub distance: Expr,
    #[serde(default)]
    pub body: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DeleteFace {
    pub faces: Vec<Vec3>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default = "yes")]
    pub heal: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ReplaceFace {
    pub faces: Vec<Vec3>,
    pub target: PlaneRef,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Pipe {
    pub path_sketch: u64,
    pub path: Vec<String>,
    /// The path on a body's edges (format 70), as a sweep's.
    #[serde(default)]
    pub path_body: Option<String>,
    #[serde(default)]
    pub path_edges: Vec<Vec3>,
    pub diameter: Expr,
    #[serde(default)]
    pub wall: Option<Expr>,
    #[serde(default)]
    pub operation: Operation,
    #[serde(default)]
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Coil {
    pub base: [Expr; 3],
    /// As a cylinder's.
    #[serde(default = "z_axis")]
    pub axis: [Expr; 3],
    /// The sketch whose profile the coil sweeps (format 36), without
    /// `diameter` and `section_size`.
    #[serde(default)]
    pub sketch: Option<u64>,
    #[serde(default)]
    pub profiles: ProfileSel,
    #[serde(default)]
    pub diameter: Option<Expr>,
    pub pitch: Expr,
    pub turns: Expr,
    #[serde(default)]
    pub section_size: Option<Expr>,
    /// `circular` (default), `square` or `triangle` (format 75: an
    /// equilateral one, `section_size` its side, its point toward the axis).
    #[serde(default)]
    pub section: Option<String>,
    #[serde(default)]
    pub position: i8,
    #[serde(default)]
    pub start_angle: Option<Expr>,
    #[serde(default)]
    pub clockwise: bool,
    #[serde(default)]
    pub operation: Operation,
    #[serde(default)]
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Rib {
    pub sketch: u64,
    pub curves: Vec<String>,
    pub thickness: Expr,
    #[serde(default)]
    pub depth: Option<Expr>,
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub web: bool,
    #[serde(default)]
    pub normal: bool,
    /// The curves' open ends run on until they meet the body (format 58).
    #[serde(default)]
    pub extend: bool,
    /// The wall grows to both sides of its curves (format 69).
    #[serde(default)]
    pub symmetric: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Move {
    pub bodies: Vec<String>,
    pub translate: [Expr; 3],
    #[serde(default)]
    pub rotate_axis: Option<Vec3>,
    /// The model edge or round face the turn was picked on, found again on
    /// each rebuild (format 58); `rotate_axis` and `origin` are where it
    /// was when picked.
    #[serde(default)]
    pub rotate_about: Option<GeoRef>,
    /// The point the turn is about, length expressions (format 55); none:
    /// the origin.
    #[serde(default)]
    pub origin: Option<[Expr; 3]>,
    #[serde(default)]
    pub angle: Option<Expr>,
    #[serde(default)]
    pub copy: bool,
    /// Each copy's source frame in the copy's component, applied after the
    /// move (format 57).
    #[serde(default)]
    pub copy_frames: Vec<Mat>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Remove {
    pub bodies: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Import {
    pub file: String,
    #[serde(default)]
    pub step: String,
    #[serde(default)]
    pub skip: Vec<u64>,
    /// The bodies kept as B-rep records instead of STEP text (formats 60
    /// to 63: `records`, in a container the part `records_blob`); `step`
    /// is then empty.
    #[serde(default)]
    pub records: Option<Value>,
    #[serde(default)]
    pub records_blob: Option<Value>,
}

impl Import {
    /// Whether the bodies are kept as B-rep records (format 60).
    pub fn has_records(&self) -> bool {
        self.records.as_ref().is_some_and(|r| !r.is_null())
            || self.records_blob.as_ref().is_some_and(|r| !r.is_null())
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MeshData {
    pub name: String,
    pub positions: Vec<f64>,
    pub triangles: Vec<u32>,
    #[serde(default)]
    pub color: Option<[f32; 3]>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MeshImport {
    pub file: String,
    pub meshes: Vec<MeshData>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BodyTransfer {
    pub bodies: Vec<String>,
    pub from: u64,
    pub to: u64,
    pub transform: Mat,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetBase {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: ProfileSel,
    #[serde(default)]
    pub rule: Option<String>,
    #[serde(default)]
    pub flip: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetContour {
    pub sketch: u64,
    pub curves: Vec<String>,
    pub distance: Expr,
    #[serde(default)]
    pub rule: Option<String>,
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub reverse: bool,
    /// Its bends' inside radius, in place of the rule's.
    #[serde(default)]
    pub radius: Option<Expr>,
    /// Where the profile lies across the sheet's thickness: `side1` (none),
    /// `center` or `side2`.
    #[serde(default)]
    pub orientation: Option<String>,
    /// The distance goes to both sides of the sketch plane.
    #[serde(default)]
    pub symmetric: bool,
}

/// An edge flange's edge: a point, or a point with its own angle and
/// height.
#[derive(Debug, Clone, PartialEq)]
pub struct FlangeEdge {
    pub point: Vec3,
    pub angle: Option<Expr>,
    pub height: Option<Expr>,
    /// Stretches of the edge, each with a bend of its own (format 52:
    /// `{from, to, angle?, height?, flip?}`); none: the whole edge.
    pub segments: Vec<Value>,
}

impl<'de> Deserialize<'de> for FlangeEdge {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Form {
            Point(Vec3),
            Own {
                point: Vec3,
                #[serde(default)]
                angle: Option<Expr>,
                #[serde(default)]
                height: Option<Expr>,
                #[serde(default)]
                segments: Vec<Value>,
            },
        }
        Ok(match Form::deserialize(d)? {
            Form::Point(point) => FlangeEdge {
                point,
                angle: None,
                height: None,
                segments: Vec::new(),
            },
            Form::Own {
                point,
                angle,
                height,
                segments,
            } => FlangeEdge {
                point,
                angle,
                height,
                segments,
            },
        })
    }
}

fn inside() -> String {
    "inside".to_owned()
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetFlange {
    pub edges: Vec<FlangeEdge>,
    pub height: Expr,
    pub angle: Expr,
    #[serde(default)]
    pub radius: Option<Expr>,
    /// `inside`, `outside` or `middle`; `material_outside` or `tangent`
    /// (format 37).
    #[serde(default = "inside")]
    pub position: String,
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub corner_relief_shape: Option<String>,
    #[serde(default)]
    pub corner_relief: Option<Expr>,
    /// Where the heights are measured from (format 37): `inner` or
    /// `tangent`; none: the outer virtual sharp.
    #[serde(default)]
    pub height_from: Option<String>,
    /// How far the flanges stop short of their edges' starts and ends.
    #[serde(default)]
    pub start_setback: Option<Expr>,
    #[serde(default)]
    pub end_setback: Option<Expr>,
    /// The flanges' own unfolding, in place of the rule's.
    #[serde(default)]
    pub k_factor: Option<Expr>,
    #[serde(default)]
    pub bend_allowance: Option<Expr>,
    /// The bend relief's shape, in place of the rule's.
    #[serde(default)]
    pub bend_relief_shape: Option<String>,
    /// The sketch whose one closed profile is the flange's outline
    /// (format 83).
    #[serde(default)]
    pub profile: Option<u64>,
    /// The corners of its bends that meet their own way (format 72).
    #[serde(default)]
    pub corners: Vec<CornerJoin>,
}

/// How the walls of two bends meet at a corner (format 72): the bends by
/// the names of the edges they were made on.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CornerJoin {
    /// The bend whose wall covers the other's.
    pub covering: String,
    pub covered: String,
    /// `butt` (none), `partial_overlap` or `full_overlap`.
    #[serde(default)]
    pub kind: Option<String>,
    /// How much of the covered wall's thickness a partial overlap covers.
    #[serde(default)]
    pub overlap: Option<Expr>,
    /// The gap between the walls; none: the rule's.
    #[serde(default)]
    pub gap: Option<Expr>,
}

/// A path flange (format 36): edge flanges on the sheet edge at `edge`
/// along an open chain of sketch lines drawn across it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetPath {
    pub edge: Vec3,
    pub sketch: u64,
    pub curves: Vec<String>,
    #[serde(default)]
    pub radius: Option<Expr>,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetHem {
    pub edges: Vec<Vec3>,
    pub length: Expr,
    #[serde(default)]
    pub gap: Option<Expr>,
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetFold {
    #[serde(default)]
    pub sketch: Option<u64>,
    #[serde(default)]
    pub curve: Option<String>,
    pub a: Vec3,
    pub b: Vec3,
    pub angle: Expr,
    #[serde(default)]
    pub radius: Option<Expr>,
    pub position: String,
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub fixed: Option<Vec3>,
    /// The side of the line that stays put, `left` or `right` of the line as
    /// drawn, seen from the sheet's surface.
    #[serde(default)]
    pub stays: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetUnfold {
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub refold: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetConvert {
    pub body: String,
    pub face: Vec3,
    #[serde(default)]
    pub rule: Option<String>,
    #[serde(default)]
    pub bends: Vec<Vec3>,
    /// The faces picked after the first (format 62).
    #[serde(default)]
    pub faces: Vec<Vec3>,
    /// Faces of recesses kept as engravings of the panels round them
    /// (format 62).
    #[serde(default)]
    pub engrave: Vec<Vec3>,
    /// `inside` (empty, the default) or `outside`: the side of the faces
    /// the material lies on (format 62).
    #[serde(default)]
    pub direction: String,
}

/// Recognize Sheet Metal (format 62): a body that is sheet metal already
/// becomes the rule's sheet, its surface the side of the face at `face`
/// (none: the body's largest face), less the faces at `skip`, the sharp
/// edges cut open but those at `bends`. An older design's conversion of a
/// plate is one, from the face it picked.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetRecognize {
    pub body: String,
    #[serde(default)]
    pub face: Option<Vec3>,
    #[serde(default)]
    pub skip: Vec<Vec3>,
    #[serde(default)]
    pub bends: Vec<Vec3>,
    #[serde(default)]
    pub rule: Option<String>,
}

/// A sheet metal rule (SolidCraft's `sheet.rs`, `SheetRule`): its values
/// as expressions, `None` where the file leaves them to their defaults.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct SheetRule {
    pub name: String,
    pub thickness: Option<Expr>,
    pub k_factor: Option<Expr>,
    pub bend_radius: Option<Expr>,
    pub relief_width: Option<Expr>,
    pub relief_depth: Option<Expr>,
    pub corner_relief: Option<Expr>,
    pub corner_relief_shape: Option<String>,
    /// `rectangular` (none), `obround` or `tear`.
    pub bend_relief_shape: Option<String>,
    /// The space between a hem's leg and the face it folds over (its
    /// bend's inner radius is half of it; format 62).
    pub hem_gap: Option<Expr>,
    /// The gap between the walls that meet at a corner.
    pub gap: Option<Expr>,
    /// The material the rule is for, a label (format 63).
    pub material: Option<String>,
    /// Where its bends get their K-factor (format 74): `k_factor` (none),
    /// `deduction` or `allowance`, from `unfold_value`, measured on a 90
    /// degree bend.
    pub unfold_method: Option<String>,
    pub unfold_value: Option<Expr>,
    /// The unit its numbers without one are in beside a parameter or
    /// `Thickness` (format 92): the design's when it was typed; empty for
    /// millimetres.
    pub units: String,
}

impl SheetRule {
    /// SolidCraft's default `hem_gap` (`sheet.rs`, `rule_hem_gap`).
    pub const DEFAULT_HEM_GAP: &'static str = "0.01 mm";
    /// SolidCraft's default `gap` (`sheet.rs`, `rule_gap`).
    pub const DEFAULT_GAP: &'static str = "Thickness";
}

/// A plastic boss (mitcad#459).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Boss {
    pub position: Vec3,
    #[serde(default = "z_dir")]
    pub direction: Vec3,
    pub diameter: Expr,
    pub height: Expr,
    #[serde(default)]
    pub hole_diameter: Option<Expr>,
    #[serde(default)]
    pub hole_depth: Option<Expr>,
    #[serde(default)]
    pub draft: Option<Expr>,
    #[serde(default)]
    pub fillet: Option<Expr>,
    #[serde(default)]
    pub ribs: Option<Expr>,
    #[serde(default)]
    pub rib_thickness: Option<Expr>,
    #[serde(default)]
    pub rib_length: Option<Expr>,
    #[serde(default)]
    pub rib_offset: Option<Expr>,
    #[serde(default)]
    pub body: Option<String>,
}

/// A plastic lip, or a groove (mitcad#459).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Lip {
    pub face: Vec3,
    pub width: Expr,
    pub height: Expr,
    #[serde(default)]
    pub groove: bool,
    #[serde(default)]
    pub gap: Option<Expr>,
    #[serde(default)]
    pub outside: bool,
    #[serde(default)]
    pub body: Option<String>,
}

/// A plastic snap fit (mitcad#459).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SnapFit {
    pub position: Vec3,
    #[serde(default = "z_dir")]
    pub direction: Vec3,
    pub hook: Vec3,
    pub length: Expr,
    pub thickness: Expr,
    pub width: Expr,
    pub catch_depth: Expr,
    pub catch_length: Expr,
    /// The base reaching this far below the face; none: the arm starts at
    /// the face.
    #[serde(default)]
    pub base_height: Option<Expr>,
    /// A body of its own instead of joined to the target.
    #[serde(default)]
    pub new_body: bool,
    #[serde(default)]
    pub body: Option<String>,
}

/// A plastic rest (mitcad#459).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Rest {
    pub position: Vec3,
    #[serde(default = "z_dir")]
    pub direction: Vec3,
    #[serde(default)]
    pub along: Option<Vec3>,
    pub width: Expr,
    #[serde(default)]
    pub length: Option<Expr>,
    pub height: Expr,
    #[serde(default)]
    pub draft: Option<Expr>,
    #[serde(default)]
    pub thickness: Option<Expr>,
    #[serde(default)]
    pub body: Option<String>,
}

/// A perforation field (mitcad#461).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetPerforate {
    pub diameter: Expr,
    pub pitch: Expr,
    #[serde(default)]
    pub margin: Option<Expr>,
    #[serde(default)]
    pub pattern: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    /// The field's outline (format 48): profiles of a sketch on a face of
    /// the sheet; none: the whole sheet.
    #[serde(default)]
    pub sketch: Option<u64>,
    #[serde(default)]
    pub profiles: Option<ProfileSel>,
}

/// Profiles raised (or sunk with `deboss`) by `depth` on a planar face,
/// or wrapped onto the cylindrical wall `face` picks (mitcad#458).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Emboss {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: ProfileSel,
    pub depth: Expr,
    #[serde(default)]
    pub deboss: bool,
    #[serde(default)]
    pub face: Option<EmbossFace>,
    #[serde(default)]
    pub targets: Vec<String>,
}

/// The cylindrical wall an emboss wraps onto: a point on it, in the
/// feature's component, and the occurrence paths that place the body and
/// the feature's component (empty: the component itself).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct EmbossFace {
    pub body: String,
    pub at: Vec3,
    #[serde(default)]
    pub path: Vec<u64>,
    #[serde(default)]
    pub author_path: Vec<u64>,
}

/// A box around bodies grown by a margin, as a new body (mitcad#460); no
/// bodies: every body.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BoundingSolid {
    #[serde(default)]
    pub bodies: Vec<String>,
    /// "0" when the file has none.
    #[serde(default)]
    pub margin: Option<Expr>,
    /// A margin for each side instead of `margin` (format 58): -X, +X,
    /// -Y, +Y, -Z, +Z.
    #[serde(default)]
    pub margins: Option<[Expr; 6]>,
    /// The box of every body placed inside the feature's own component,
    /// its subcomponents' too, instead of `bodies` (format 63).
    #[serde(default)]
    pub contents: bool,
}

/// Boundary Fill (mitcad#457): the cells the tools enclose, each picked by
/// a point inside it, new bodies or joined, cut or intersected with the
/// feature's participants; `remove_tools` removes the tools first.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BoundaryFill {
    pub tools: Vec<String>,
    pub cells: Vec<Vec3>,
    #[serde(default)]
    pub operation: Operation,
    #[serde(default)]
    pub remove_tools: bool,
    /// Planes that bound the cells too (format 75).
    #[serde(default)]
    pub planes: Vec<PlaneRef>,
}

/// A mesh body rebuilt as planes and cylinders within a tolerance
/// (mitcad#462).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MeshConvert {
    pub body: String,
    pub tolerance: Expr,
}

// Patch, Stitch and Thicken (mitcad#456).

/// How a patch meets the faces beside its loop: the whole loop's
/// continuity and single edges' (`g0` to `g3`), by points on them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PatchContinuity {
    #[serde(default = "g0")]
    pub all: String,
    #[serde(default)]
    pub edges: Vec<EdgeContinuity>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct EdgeContinuity {
    pub edge: Vec3,
    pub g: String,
}

fn g0() -> String {
    "g0".to_owned()
}

impl Default for PatchContinuity {
    fn default() -> Self {
        Self {
            all: g0(),
            edges: Vec::new(),
        }
    }
}

/// A planar loop of a sketch's 3D curves by the curves of its boundary,
/// saved for the loop `index` of `sketch`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Loop3d {
    pub sketch: u64,
    pub index: usize,
    pub curves: Vec<String>,
}

/// A patch: regions of a sketch, a closed loop of a body's edges picked
/// by points on them, or both.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Patch {
    #[serde(default)]
    pub sketch: Option<u64>,
    #[serde(default)]
    pub profiles: ProfileSel,
    /// Planar loops of the sketch's 3D curves, by index (format 52).
    #[serde(default)]
    pub profiles_3d: Vec<usize>,
    /// What each of `profiles_3d` is bounded by, in the same order (format
    /// 102).
    #[serde(default)]
    pub loops_3d: Vec<Loop3d>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub edges: Vec<Vec3>,
    /// How full a fitted patch's middle is (-0.9 to 3).
    #[serde(default)]
    pub crown: f64,
    #[serde(default)]
    pub continuity: PatchContinuity,
    /// Points a patch on edges passes through.
    #[serde(default)]
    pub points: Vec<Vec3>,
}

/// Bodies sewn into the first, edges within `tolerance` (0: SolidCraft's
/// own, from the bodies' size).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Stitch {
    pub bodies: Vec<String>,
    #[serde(default)]
    pub tolerance: Option<Expr>,
}

/// Surface bodies made solid by a thickness along their normals, half to
/// each side when symmetric.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Thicken {
    pub bodies: Vec<String>,
    pub thickness: Expr,
    #[serde(default)]
    pub symmetric: bool,
    #[serde(default)]
    pub operation: Operation,
    #[serde(default)]
    pub targets: Vec<String>,
}

// Surface modelling: surface bodies and their features (mitcad#455).

/// A surface extrude, revolve or sweep: the walls the boundaries of
/// `profiles` (none: only `curves`) and the chains of `curves` sweep.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceExtrude {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: Option<ProfileSel>,
    #[serde(default)]
    pub curves: Vec<String>,
    pub extent: Extent,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceRevolve {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: Option<ProfileSel>,
    #[serde(default)]
    pub curves: Vec<String>,
    pub axis: AxisRef,
    pub angle: Expr,
    #[serde(default)]
    pub angle2: Option<Expr>,
    #[serde(default)]
    pub symmetric: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceSweep {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: Option<ProfileSel>,
    #[serde(default)]
    pub curves: Vec<String>,
    pub path_sketch: u64,
    pub path: Vec<String>,
    /// The path on a body's edges (format 53), as a sweep's.
    #[serde(default)]
    pub path_body: Option<String>,
    #[serde(default)]
    pub path_edges: Vec<Vec3>,
    #[serde(default)]
    pub orientation: Option<Value>,
    #[serde(default)]
    pub twist: Option<Expr>,
    #[serde(default)]
    pub scale: Option<Expr>,
    #[serde(default)]
    pub rails: Vec<SweepRail>,
    #[serde(default)]
    pub rail_fit: Option<String>,
    /// A 3D sketch spline in the path is followed as the lines between its
    /// samples, as designs before format 58 swept it.
    #[serde(default)]
    pub spline_as_samples: bool,
}

/// A section of a surface loft: one chain of a sketch (a profile's
/// boundary or curves end to end), or an edge chain of a body.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetSection {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: Option<ProfileSel>,
    #[serde(default)]
    pub curves: Vec<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub edges: Vec<Vec3>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceLoft {
    pub sections: Vec<SheetSection>,
    /// At the first and the last section (`g0` to `g2`).
    #[serde(default)]
    pub continuity: Option<[String; 2]>,
    #[serde(default)]
    pub crown: Option<[f64; 2]>,
    /// Guide rails (format 28).
    #[serde(default)]
    pub rails: Vec<SweepRail>,
    #[serde(default)]
    pub rail_fit: Option<String>,
}

/// Faces picked by points copied out along their normals.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceOffset {
    #[serde(default)]
    pub faces: Vec<Vec3>,
    #[serde(default)]
    pub body: Option<String>,
    pub distance: Expr,
    #[serde(default)]
    pub chain: bool,
    #[serde(default)]
    pub tolerance: Option<Expr>,
}

/// A ruled strip off a chain of edges picked by points.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceRuled {
    pub body: String,
    pub edges: Vec<Vec3>,
    pub distance: Expr,
    /// `normal`, `tangent`, `angle` or `direction`.
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub angle: Option<Expr>,
    #[serde(default)]
    pub direction: Option<Vec3>,
    #[serde(default)]
    pub flip: bool,
    /// `mitre` or `round`.
    #[serde(default)]
    pub corners: Option<String>,
    #[serde(default)]
    pub face: Option<Vec3>,
}

/// A surface body extended past edges picked by points.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceExtend {
    pub body: String,
    pub edges: Vec<Vec3>,
    pub distance: Expr,
    /// `natural`, `tangent` or `curvature`.
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub up_to: Option<Value>,
    #[serde(default = "yes")]
    pub neighbours: bool,
}

/// Sketch curves swept onto a surface to trim it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TrimCurves {
    pub sketch: u64,
    #[serde(default)]
    pub curves: Vec<String>,
    #[serde(default)]
    pub direction: Option<Vec3>,
}

/// A surface body trimmed by a plane, a face or sketch curves.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceTrim {
    pub body: String,
    pub plane: PlaneRef,
    #[serde(default)]
    pub tool: Option<FaceAt>,
    /// The whole cutting sheet or solid (format 69).
    #[serde(default)]
    pub tool_body: Option<String>,
    pub keep: Vec3,
    #[serde(default)]
    pub keep_more: Vec<Vec3>,
    #[serde(default)]
    pub curves: Option<TrimCurves>,
    /// A second surface: the two trim each other.
    #[serde(default)]
    pub with: Option<String>,
    /// The pieces of `with` to keep.
    #[serde(default)]
    pub keep_with: Vec<Vec3>,
    /// The kept pieces are sewn into the first.
    #[serde(default)]
    pub stitch: bool,
}

/// A face restored towards its surface.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceUntrim {
    pub face: FaceAt,
    #[serde(default)]
    pub holes: Option<Vec<Vec3>>,
    #[serde(default)]
    pub outer: bool,
    #[serde(default)]
    pub in_place: bool,
}

/// Faces of a body picked by points (every face when none): an unstitch's
/// or a reverse normal's.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BodyFaces {
    pub body: String,
    #[serde(default)]
    pub faces: Vec<Vec3>,
}

/// One end of a blend: a body and points on the edges of its chain.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BlendSide {
    pub body: String,
    #[serde(default)]
    pub edges: Vec<Vec3>,
}

fn g1_pair() -> [String; 2] {
    ["g1".to_owned(), "g1".to_owned()]
}

/// A blend surface bridging two chains of edges (`g0` to `g3` per end).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceBlend {
    pub from: BlendSide,
    pub to: BlendSide,
    #[serde(default = "g1_pair")]
    pub continuity: [String; 2],
    #[serde(default)]
    pub bulge: [f64; 2],
    #[serde(default)]
    pub align: Option<[Vec3; 2]>,
    /// Where each chain's stations start (format 28): a point on each.
    #[serde(default)]
    pub seam: Option<[Vec3; 2]>,
    #[serde(default)]
    pub stitch: bool,
}

/// A boundary patch through two to four curves of a sketch in loop order.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceBoundary {
    pub sketch: u64,
    pub curves: Vec<String>,
    #[serde(default)]
    pub orders: Vec<String>,
    #[serde(default)]
    pub crown: f64,
}

/// A curve of a network: sketch curves, a body's edges at points, or a
/// point; `continuity` with the face beside a chain of open edges.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NetworkCurve {
    #[serde(default)]
    pub sketch: Option<u64>,
    #[serde(default)]
    pub curves: Vec<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub edges: Vec<Vec3>,
    #[serde(default)]
    pub point: Option<Vec3>,
    #[serde(default = "g0")]
    pub continuity: String,
}

/// A surface through a network of curves.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceNetwork {
    pub u: Vec<NetworkCurve>,
    #[serde(default)]
    pub v: Vec<NetworkCurve>,
    #[serde(default)]
    pub operation: Operation,
}

fn g2() -> String {
    "g2".to_owned()
}

/// A face of a surface body rebuilt against a chain of another body's
/// edges.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceMatch {
    pub body: String,
    #[serde(default)]
    pub faces: Vec<Vec3>,
    pub target: String,
    pub edges: Vec<Vec3>,
    #[serde(default = "g2")]
    pub order: String,
}

fn one() -> f64 {
    1.0
}

fn one_step() -> u32 {
    1
}

/// B-spline faces of a body faired.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SurfaceFair {
    pub body: String,
    #[serde(default)]
    pub faces: Vec<Vec3>,
    #[serde(default = "one")]
    pub strength: f64,
    #[serde(default = "one_step")]
    pub iterations: u32,
    #[serde(default = "yes")]
    pub keep_edges: bool,
    pub tolerance: Expr,
}

/// A frame member (format 35, mitcad#2157): one body per straight line of
/// a sketch, a profile laid square to the line at its start and run the
/// line's length (SolidCraft's `eval_frame.rs`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FrameMember {
    pub path_sketch: u64,
    /// The lines by curve or 3D curve id; none: every straight line drawn
    /// in the sketch.
    #[serde(default)]
    pub lines: Vec<String>,
    pub profile: MemberProfile,
    /// The profile point on the line: `origin` (none), `center`,
    /// `centroid`, `top_left`, `top`, `top_right`, `left`, `right`,
    /// `bottom_left`, `bottom` or `bottom_right`.
    #[serde(default)]
    pub anchor: Option<String>,
    /// The profile point on the line, from the profile's own origin
    /// (format 56); before `anchor`.
    #[serde(default)]
    pub locate: Option<[f64; 2]>,
    /// How far the profile is moved from its anchor, along its own axes
    /// (used without `locate`).
    #[serde(default)]
    pub offset: Option<[f64; 2]>,
    /// The component axis the profile's y points along as far as a line
    /// allows (format 69): `X`, `-X`, `Y`, `-Y`, `Z` (none) or `-Z`.
    #[serde(default)]
    pub up: Option<String>,
    /// The profile's turn about the line.
    #[serde(default)]
    pub angle: Option<Expr>,
    /// Mirrored across its y axis before it turns.
    #[serde(default)]
    pub mirror: bool,
    /// What members without a name of their own are named after.
    #[serde(default)]
    pub body_name: Option<String>,
    /// Each member's body name by its line's id.
    #[serde(default)]
    pub names: std::collections::BTreeMap<String, String>,
}

/// Where a frame member's section comes from.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum MemberProfile {
    /// A built-in profile: `kind` and its dimensions as expressions (a
    /// standard `size` saved with its dimensions, format 56).
    Library { profile: Value },
    /// The profiles of a sketch, in its own x and y.
    Sketch {
        sketch: u64,
        #[serde(default)]
        profiles: ProfileSel,
    },
}

/// A living hinge (format 93; mitcad#7214): rows of staggered slots cut
/// through a flat plate inside the profiles of a sketch.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LivingHinge {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: ProfileSel,
    pub slot_length: Expr,
    /// The material between two slots of a row.
    pub bridge: Expr,
    pub row_spacing: Expr,
    /// 0.2 mm when left out.
    #[serde(default)]
    pub slot_width: Option<Expr>,
    /// The slots' direction from the sketch's x axis; 0 when left out.
    #[serde(default)]
    pub angle: Option<Expr>,
    /// A point of the component a slot's middle sits on.
    #[serde(default)]
    pub anchor: Option<[Expr; 3]>,
    /// `run_out` (default), `shorten` or `whole`.
    #[serde(default)]
    pub clip: Option<String>,
    #[serde(default)]
    pub margin: Option<Expr>,
    #[serde(default)]
    pub targets: Vec<String>,
    /// Features whose bodies are cut too (format 97).
    #[serde(default)]
    pub target_features: Vec<Value>,
}

/// A cell grid (formats 56 and 57; mitcad#2238): the profiles of a sketch
/// filled with cells of one shape, cut from the targets.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CellGrid {
    pub sketch: u64,
    #[serde(default)]
    pub profiles: ProfileSel,
    /// `cut`, the only mode.
    #[serde(default)]
    pub mode: Option<String>,
    /// `hexagon` (default), `square`, `triangle`, `circle` or `polygon`.
    #[serde(default)]
    pub shape: Option<String>,
    #[serde(default)]
    pub sides: Option<Expr>,
    /// `hexagonal` (default) or `square`.
    #[serde(default)]
    pub dot_grid: Option<String>,
    pub size: Expr,
    pub web: Expr,
    #[serde(default)]
    pub angle: Option<Expr>,
    /// A point of the component a cell's centre sits on.
    #[serde(default)]
    pub anchor: Option<[Expr; 3]>,
    /// `whole`, `snap` (default) or `free`.
    #[serde(default)]
    pub clip: Option<String>,
    #[serde(default)]
    pub keepout_clip: Option<String>,
    #[serde(default)]
    pub snap_inset: Option<Expr>,
    #[serde(default)]
    pub margin: Option<Expr>,
    #[serde(default)]
    pub depth: Option<Expr>,
    #[serde(default)]
    pub through_all: bool,
    /// A symmetric depth is the total, half to each side.
    #[serde(default)]
    pub direction: Direction,
    #[serde(default)]
    pub targets: Vec<String>,
}
