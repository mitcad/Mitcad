// SPDX-License-Identifier: MIT
//! Topological naming (see `docs/architecture.md`): persistent names
//! of the faces, edges and vertices of bodies.
//!
//! Faces are named by how they were made, edges and vertices by the faces
//! that meet there:
//!
//! | Name | Form | Example |
//! |---|---|---|
//! | segment | `c<curve>[<start>,<end>]`, an end being `c<n>`, `c<n>+c<m>…` (several curves meet there, increasing) or `-` (free); `c<curve>` for a closed curve; `#k` for repeats; another sketch's curve in a profile of several sketches' curves `s<sketch>.c<curve>` (mitcad#3212) | `c3[c2,c4]`, `c7[c2+c5,c4]`, `s4.c3[c1,c2]` |
//! | region | `r{<outer boundary segments, sorted>}` | `r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}` |
//! | face | `<feature>:<role>[(<key>)][#k…]` | `F3:side(c1[c4,c2])`, `F3:end(r{c5})#1` |
//! | edge | `E{<face>\|<face>}[#k]`, faces sorted | `E{F3:end(r{c5})\|F3:side(c5)}` |
//! | free curve | `E{<curve>\|<curve>}[#k]`, the pair of the curve's own face-like name (mitcad#3441) | `E{F7:inst1(F7:curve(E{…}))\|F7:inst1(F7:curve(E{…}))}` |
//! | vertex | `V{<face>\|<face>\|…}[#k]`, faces sorted | `V{F3:end(…)\|F3:side(…)\|F3:side(…)}` |
//!
//! - A segment is the piece of a sketch curve in a profile, named by the
//!   curves its two ends meet, in the curve's own direction, so the name
//!   does not depend on segment numbering or loop direction. `#k` numbers
//!   pieces of one curve between the same two curves, along the curve.
//! - Roles: extrusions name faces `side(<segment>)`, `start(<region>)` and
//!   `end(<region>)`; fillets and chamfers `fillet(<edge>)`, `chamfer(<edge>)`
//!   and `corner(<vertex>)`. New features add roles; the grammar takes any
//!   lowercase role with an optional key (a segment, region, edge, vertex,
//!   face or number, or a wing's panel: `upper(p2)`, `upper(p2,m)`,
//!   `tip(m)`, docs/wings.md).
//! - An edge that bounds no face (a Reference Geometry body's copy of an
//!   edge, mitcad#3441) has no faces to be named by: the feature that
//!   makes it gives it a name of its own in a face's form, which
//!   instances wrap as they wrap faces, and its edge name is the pair of
//!   that name, as a seam's is the pair of its face.
//! - A face may carry several names (faces merged by a boolean). When an
//!   operation splits a face, every piece keeps the name with a suffix `#k`
//!   in a deterministic geometric order; a reference without the suffix
//!   means all pieces.
//! - Faces in edge and vertex names are sorted by their canonical text, byte
//!   by byte, which is also how the geometry library sorts them.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use crate::ids::{EntityUid, FeatureUid, parse_number, string_serde};

/// A curve a segment lies on: a sketch curve `c<n>`, or a contour of a
/// text's glyph `t<n>.g<k>.c<j>` (the text, the character's index in it,
/// the contour's index in the glyph), or a supporting face boundary edge
/// `b{E{...}}` or `b{O{...}}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CurveId {
    Curve(EntityUid),
    Glyph {
        text: EntityUid,
        glyph: u32,
        contour: u32,
    },
    /// A supporting face's boundary, by its canonical topological edge
    /// name. It bounds profiles without being a stored sketch entity.
    FaceEdge(Box<FaceBoundaryRef>),
    /// A curve of another sketch in a profile of curves assembled from
    /// several sketches (mitcad#3212), written `s<sketch>.c<curve>`
    /// (`s4.c3`: curve c3 of the sketch F4); the profile's own sketch's
    /// curves are `c<n>`.
    SketchCurve {
        sketch: FeatureUid,
        curve: EntityUid,
    },
}

/// Persistent identity of an implicit supporting-face boundary. Named
/// two-face edges retain their existing identity. An eligible open edge
/// instead names the actual profile face and source sketch segment from
/// which the geometry kernel constructed it, never a geometric index.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FaceBoundaryRef {
    Named(EdgeName),
    Profile {
        face: Box<FaceName>,
        segment: Box<SegmentKey>,
    },
}

impl From<EdgeName> for FaceBoundaryRef {
    fn from(edge: EdgeName) -> Self {
        Self::Named(edge)
    }
}

impl fmt::Display for FaceBoundaryRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Named(edge) => edge.fmt(f),
            Self::Profile { face, segment } => write!(f, "O{{{face}|{segment}}}"),
        }
    }
}

impl CurveId {
    /// The sketch curve, for a curve.
    pub fn entity(&self) -> Option<EntityUid> {
        match self {
            Self::Curve(uid) => Some(*uid),
            Self::Glyph { .. } | Self::FaceEdge(_) | Self::SketchCurve { .. } => None,
        }
    }

    /// The text, for a glyph contour.
    pub fn text(&self) -> Option<EntityUid> {
        match self {
            Self::Glyph { text, .. } => Some(*text),
            Self::Curve(_) | Self::FaceEdge(_) | Self::SketchCurve { .. } => None,
        }
    }

    pub fn is_face_edge(&self) -> bool {
        matches!(self, Self::FaceEdge(_))
    }
}

impl From<EntityUid> for CurveId {
    fn from(uid: EntityUid) -> Self {
        Self::Curve(uid)
    }
}

impl fmt::Display for CurveId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Curve(uid) => write!(f, "c{}", uid.0),
            Self::Glyph {
                text,
                glyph,
                contour,
            } => write!(f, "t{}.g{glyph}.c{contour}", text.0),
            Self::FaceEdge(edge) => write!(f, "b{{{edge}}}"),
            Self::SketchCurve { sketch, curve } => write!(f, "s{}.c{}", sketch.0, curve.0),
        }
    }
}

/// The curves at one end of a segment, sorted: the other curves that meet
/// it there (`c2`, or `c2+c5` when several meet at the point). Empty for a
/// free end (`-`).
pub type SegmentEnd = Vec<CurveId>;

/// A piece of a sketch curve in a profile.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SegmentKey {
    pub curve: CurveId,
    /// The curves at the piece's start and end, in the curve's direction;
    /// None for a closed curve that is a loop by itself. (Boxed, so that
    /// names holding segment keys stay small.)
    pub ends: Option<Box<(SegmentEnd, SegmentEnd)>>,
    /// Numbers pieces of one curve between the same curves.
    pub occurrence: Option<u32>,
}

impl SegmentKey {
    pub fn closed(curve: impl Into<CurveId>) -> Self {
        Self {
            curve: curve.into(),
            ends: None,
            occurrence: None,
        }
    }

    /// The piece between one curve at its start and one at its end.
    pub fn between(
        curve: impl Into<CurveId>,
        start: impl Into<CurveId>,
        end: impl Into<CurveId>,
    ) -> Self {
        Self::with_ends(curve, vec![start.into()], vec![end.into()])
    }

    /// The piece between the curves at its ends (sorted and deduplicated
    /// here); an empty end is free.
    pub fn with_ends(
        curve: impl Into<CurveId>,
        mut start: SegmentEnd,
        mut end: SegmentEnd,
    ) -> Self {
        for end in [&mut start, &mut end] {
            end.sort_unstable();
            end.dedup();
        }
        Self {
            curve: curve.into(),
            ends: Some(Box::new((start, end))),
            occurrence: None,
        }
    }

    /// The curves this segment names: its own and those at its ends.
    pub fn curves(&self) -> impl Iterator<Item = CurveId> + '_ {
        std::iter::once(self.curve.clone()).chain(
            self.ends
                .iter()
                .flat_map(|ends| ends.0.iter().chain(&ends.1))
                .cloned(),
        )
    }
}

/// A profile region: the segments of its outer boundary. Or, as a profile
/// reference, a whole sketch text (mitcad#4339), written `r{t<n>}`: every
/// region of the text's ink as the text lays out at each evaluation (the
/// sketch finds them, `SketchOutput::found`); it has no segments.
///
/// A whole text's key holds one mark in place of segments
/// ([`RegionKey::whole_text_mark`], a glyph no text lays out), so that the
/// key stays as small as a region's: the names and the feature definitions
/// that hold region keys do not grow (a separate field made several of
/// them large enum variants).
///
/// The segments are shared between copies (mitcad#4885): a key names every
/// segment of its region, and each edge name of an extrusion's cap holds
/// the cap's name, so a profile of 800 segments made 1 600 copies of an
/// 800-segment set at each build. Equal keys that share their segments
/// compare equal without going through them.
///
/// Its text is made once for the copies that share the segments
/// (mitcad#4966): names that hold a long outline's key (an extrusion's cap,
/// each edge and vertex on it) are written out to be ordered, matched and
/// handed to the geometry library, and writing 800 segments each time took
/// far longer than copying the text.
///
/// Its hash is worked out once too, when the key is made (mitcad#5714): a
/// region bounded by a face's edges names each edge by the faces that meet
/// there, and a cap's name holds the cap's own region key, so hashing such a
/// region went through every segment of the cap for each of its own (a
/// dense design's 6 profiles took 0.15 s to hash, and a lookup by the key
/// as long).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RegionKey {
    segments: Arc<Segments>,
}

/// A region key's segments, with its text and hash worked out when the key
/// is made (mitcad#4966, mitcad#5714). Equal, ordered and shown by the
/// segments alone; hashed by the segments' hash (the same for equal
/// segments).
struct Segments {
    set: BTreeSet<SegmentKey>,
    text: String,
    hash: u64,
}

impl Segments {
    fn new(set: BTreeSet<SegmentKey>) -> Self {
        use std::hash::{Hash as _, Hasher as _};
        let text = written(&set);
        // The keys inside (a cap's, in a face edge's name) give their own
        // kept hash: made once per key, not once per segment that names it.
        let mut hasher = std::hash::DefaultHasher::new();
        set.hash(&mut hasher);
        let hash = hasher.finish();
        Self { set, text, hash }
    }
}

/// The text of a region key with these segments: `r{t<n>}` for a whole
/// text's mark, else `r{<segment>,…}`.
fn written(set: &BTreeSet<SegmentKey>) -> String {
    use fmt::Write as _;
    let mut segments = set.iter();
    if let (
        Some(SegmentKey {
            curve:
                CurveId::Glyph {
                    text,
                    glyph: u32::MAX,
                    contour: u32::MAX,
                },
            ends: None,
            occurrence: None,
        }),
        None,
    ) = (segments.next(), segments.next())
    {
        return format!("r{{t{}}}", text.0);
    }
    let mut text = String::from("r{");
    for (i, segment) in set.iter().enumerate() {
        if i > 0 {
            text.push(',');
        }
        // Writing into a String does not fail.
        let _ = write!(text, "{segment}");
    }
    text.push('}');
    text
}

impl std::ops::Deref for Segments {
    type Target = BTreeSet<SegmentKey>;

    fn deref(&self) -> &Self::Target {
        &self.set
    }
}

impl PartialEq for Segments {
    fn eq(&self, other: &Self) -> bool {
        // Different hashes: different segments, without going through them.
        self.hash == other.hash && self.set == other.set
    }
}

impl Eq for Segments {}

impl std::hash::Hash for Segments {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash);
    }
}

impl PartialOrd for Segments {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Segments {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Copies share their segments (mitcad#4885): one is itself.
        if std::ptr::eq(self, other) {
            return std::cmp::Ordering::Equal;
        }
        self.set.cmp(&other.set)
    }
}

impl fmt::Debug for Segments {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.set.fmt(f)
    }
}

impl RegionKey {
    /// Fails for an empty boundary.
    pub fn new(segments: impl IntoIterator<Item = SegmentKey>) -> Option<Self> {
        let segments: BTreeSet<_> = segments.into_iter().collect();
        (!segments.is_empty()).then(|| Self {
            segments: Arc::new(Segments::new(segments)),
        })
    }

    /// The whole text `text` of the sketch (mitcad#4339): `r{t<n>}`.
    pub fn whole_text(text: EntityUid) -> Self {
        Self {
            segments: Arc::new(Segments::new(BTreeSet::from([Self::whole_text_mark(text)]))),
        }
    }

    /// The one segment a whole text's key holds: the text's glyph and
    /// contour `u32::MAX`, which no text lays out (a glyph number is the
    /// glyph's place in the text).
    fn whole_text_mark(text: EntityUid) -> SegmentKey {
        SegmentKey {
            curve: CurveId::Glyph {
                text,
                glyph: u32::MAX,
                contour: u32::MAX,
            },
            ends: None,
            occurrence: None,
        }
    }

    /// The text a whole-text key names; None for a region's own key.
    pub fn text(&self) -> Option<EntityUid> {
        let mut segments = self.segments.iter();
        match (segments.next(), segments.next()) {
            (
                Some(SegmentKey {
                    curve:
                        CurveId::Glyph {
                            text,
                            glyph: u32::MAX,
                            contour: u32::MAX,
                        },
                    ends: None,
                    occurrence: None,
                }),
                None,
            ) => Some(*text),
            _ => None,
        }
    }

    /// The segments of its outer boundary; none for a whole text.
    pub fn segments(&self) -> impl Iterator<Item = &SegmentKey> {
        let whole_text = self.text().is_some();
        self.segments.iter().filter(move |_| !whole_text)
    }
}

/// What a face role refers to: `side(<segment>)`, `end(<region>)`,
/// `fillet(<edge>)`, ...
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RoleKey {
    Segment(SegmentKey),
    Region(RegionKey),
    Edge(Box<EdgeName>),
    Vertex(Box<VertexName>),
    Face(Box<FaceName>),
    Index(u32),
    Panel(PanelKey),
}

/// A panel of a wing and its half (mitcad#7196): `p2` of the first half,
/// `p2,m` of the mirrored one, and `m` for what the mirrored half has once
/// or of its first panel, whose name on the first half has no key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelKey {
    Panel(u32),
    MirroredPanel(u32),
    Mirrored,
}

/// The name of a face.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FaceName {
    /// The feature that made the face.
    pub feature: FeatureUid,
    /// Lowercase letters, digits, `_` and `.`, starting with a letter.
    pub role: String,
    pub key: Option<RoleKey>,
    /// Piece numbers after splits, outermost first (`#1#0`).
    pub split: Vec<u32>,
}

impl FaceName {
    pub fn new(feature: FeatureUid, role: &str, key: Option<RoleKey>) -> Self {
        debug_assert!(valid_role(role), "invalid role {role}");
        Self {
            feature,
            role: role.to_owned(),
            key,
            split: Vec::new(),
        }
    }

    /// The side face an extrusion sweeps from a profile segment.
    pub fn side(feature: FeatureUid, segment: SegmentKey) -> Self {
        Self::new(feature, "side", Some(RoleKey::Segment(segment)))
    }

    /// The cap of an extrusion at its start, on the sketch plane for a
    /// one-sided extent.
    pub fn start(feature: FeatureUid, region: RegionKey) -> Self {
        Self::new(feature, "start", Some(RoleKey::Region(region)))
    }

    /// The cap of an extrusion at its far end.
    pub fn end(feature: FeatureUid, region: RegionKey) -> Self {
        Self::new(feature, "end", Some(RoleKey::Region(region)))
    }

    pub fn fillet(feature: FeatureUid, edge: EdgeName) -> Self {
        Self::new(feature, "fillet", Some(RoleKey::Edge(Box::new(edge))))
    }

    pub fn chamfer(feature: FeatureUid, edge: EdgeName) -> Self {
        Self::new(feature, "chamfer", Some(RoleKey::Edge(Box::new(edge))))
    }

    pub fn corner(feature: FeatureUid, vertex: VertexName) -> Self {
        Self::new(feature, "corner", Some(RoleKey::Vertex(Box::new(vertex))))
    }

    /// The piece `k` of this face after a split.
    pub fn piece(mut self, k: u32) -> Self {
        self.split.push(k);
        self
    }

    /// True when a face carrying this name is meant by `reference`: the
    /// same name, or a piece of it.
    pub fn matches(&self, reference: &FaceName) -> bool {
        self.feature == reference.feature
            && self.role == reference.role
            && self.key == reference.key
            && self.split.starts_with(&reference.split)
    }

    /// The features this name refers to, its own and those in its key.
    pub fn features(&self) -> BTreeSet<FeatureUid> {
        let mut features = BTreeSet::new();
        self.collect_features(&mut features);
        features
    }

    fn collect_features(&self, features: &mut BTreeSet<FeatureUid>) {
        features.insert(self.feature);
        match &self.key {
            Some(RoleKey::Edge(edge)) => edge.collect_features(features),
            Some(RoleKey::Vertex(vertex)) => vertex.collect_features(features),
            // A derived part's face is named after a face of its source,
            // in the source's own ids (mitcad#375): no features here.
            Some(RoleKey::Face(_)) if self.role == "part" => {}
            // A face a replaced component had (mitcad#2640): named in the
            // ids it had, which may be gone.
            Some(RoleKey::Face(_)) if self.role == REPLACED_ROLE => {}
            Some(RoleKey::Face(face)) => face.collect_features(features),
            _ => {}
        }
    }

    /// A face of `feature` standing for `old`, a face of a component that
    /// Replace Component replaced which the replacement has no match for
    /// (mitcad#2640): `F9:replaced(F3:import(4))`. No face carries the
    /// name, so what refers to it stays and fails until it is given other
    /// geometry; `old` keeps the ids it had and names no feature of the
    /// design.
    pub fn replaced(feature: FeatureUid, old: FaceName) -> Self {
        Self::new(feature, REPLACED_ROLE, Some(RoleKey::Face(Box::new(old))))
    }
}

/// The role of [`FaceName::replaced`] (mitcad#2640).
pub const REPLACED_ROLE: &str = "replaced";

/// The name of an edge: the two faces that meet there.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EdgeName {
    faces: [FaceName; 2],
    /// Numbers several edges between the same faces.
    pub index: Option<u32>,
}

impl EdgeName {
    /// The faces in either order; the name sorts them. A seam edge lies
    /// between a face and itself.
    pub fn new(a: FaceName, b: FaceName) -> Self {
        let faces = if a.to_string() <= b.to_string() {
            [a, b]
        } else {
            [b, a]
        };
        Self { faces, index: None }
    }

    pub fn with_index(mut self, index: u32) -> Self {
        self.index = Some(index);
        self
    }

    /// Sorted by canonical text.
    pub fn faces(&self) -> &[FaceName; 2] {
        &self.faces
    }

    pub fn features(&self) -> BTreeSet<FeatureUid> {
        let mut features = BTreeSet::new();
        self.collect_features(&mut features);
        features
    }

    fn collect_features(&self, features: &mut BTreeSet<FeatureUid>) {
        for face in &self.faces {
            face.collect_features(features);
        }
    }
}

/// The name of a vertex: the faces that meet there.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VertexName {
    faces: Vec<FaceName>,
    pub index: Option<u32>,
}

impl VertexName {
    /// None without faces. The name sorts the faces and drops repeats.
    pub fn new(faces: impl IntoIterator<Item = FaceName>) -> Option<Self> {
        let mut faces: Vec<(String, FaceName)> =
            faces.into_iter().map(|f| (f.to_string(), f)).collect();
        faces.sort_by(|a, b| a.0.cmp(&b.0));
        faces.dedup_by(|a, b| a.0 == b.0);
        (!faces.is_empty()).then(|| Self {
            faces: faces.into_iter().map(|(_, f)| f).collect(),
            index: None,
        })
    }

    pub fn with_index(mut self, index: u32) -> Self {
        self.index = Some(index);
        self
    }

    pub fn faces(&self) -> &[FaceName] {
        &self.faces
    }

    fn collect_features(&self, features: &mut BTreeSet<FeatureUid>) {
        for face in &self.faces {
            face.collect_features(features);
        }
    }
}

/// Any topological name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TopoName {
    Face(FaceName),
    Edge(EdgeName),
    Vertex(VertexName),
}

// Canonical text forms.

fn write_index(f: &mut fmt::Formatter<'_>, index: Option<u32>) -> fmt::Result {
    match index {
        Some(k) => write!(f, "#{k}"),
        None => Ok(()),
    }
}

fn write_end(f: &mut fmt::Formatter<'_>, end: &[CurveId]) -> fmt::Result {
    if end.is_empty() {
        return f.write_str("-");
    }
    for (i, curve) in end.iter().enumerate() {
        if i > 0 {
            f.write_str("+")?;
        }
        write!(f, "{curve}")?;
    }
    Ok(())
}

impl fmt::Display for SegmentKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.curve)?;
        if let Some(ends) = &self.ends {
            let (start, end) = &**ends;
            f.write_str("[")?;
            write_end(f, start)?;
            f.write_str(",")?;
            write_end(f, end)?;
            f.write_str("]")?;
        }
        write_index(f, self.occurrence)
    }
}

impl fmt::Display for RegionKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Written when the key was made, for the copies that share its
        // segments (mitcad#4966).
        f.write_str(&self.segments.text)
    }
}

impl fmt::Display for RoleKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Segment(segment) => segment.fmt(f),
            Self::Region(region) => region.fmt(f),
            Self::Edge(edge) => edge.fmt(f),
            Self::Vertex(vertex) => vertex.fmt(f),
            Self::Face(face) => face.fmt(f),
            Self::Index(i) => write!(f, "{i}"),
            Self::Panel(panel) => panel.fmt(f),
        }
    }
}

impl fmt::Display for PanelKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Panel(number) => write!(f, "p{number}"),
            Self::MirroredPanel(number) => write!(f, "p{number},m"),
            Self::Mirrored => f.write_str("m"),
        }
    }
}

impl fmt::Display for FaceName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.feature, self.role)?;
        if let Some(key) = &self.key {
            write!(f, "({key})")?;
        }
        for k in &self.split {
            write!(f, "#{k}")?;
        }
        Ok(())
    }
}

impl fmt::Display for EdgeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "E{{{}|{}}}", self.faces[0], self.faces[1])?;
        write_index(f, self.index)
    }
}

impl fmt::Display for VertexName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("V{")?;
        for (i, face) in self.faces.iter().enumerate() {
            if i > 0 {
                f.write_str("|")?;
            }
            face.fmt(f)?;
        }
        f.write_str("}")?;
        write_index(f, self.index)
    }
}

impl fmt::Display for TopoName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Face(face) => face.fmt(f),
            Self::Edge(edge) => edge.fmt(f),
            Self::Vertex(vertex) => vertex.fmt(f),
        }
    }
}

// Names compare by canonical text, the order the geometry library uses.
macro_rules! text_order {
    ($type:ty) => {
        impl PartialOrd for $type {
            fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(other))
            }
        }

        impl Ord for $type {
            fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                self.to_string().cmp(&other.to_string())
            }
        }
    };
}

text_order!(FaceName);
text_order!(EdgeName);
text_order!(VertexName);
text_order!(TopoName);

// Parsing.

/// A malformed name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopoError {
    text: String,
    position: usize,
    expected: &'static str,
}

impl fmt::Display for TopoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid name {}: expected {} at position {}",
            self.text, self.expected, self.position
        )
    }
}

impl std::error::Error for TopoError {}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

/// Region keys at least this long (characters) are kept as read, so that
/// the same text read again shares them (mitcad#4966, `Parser::region`).
const READ_REGIONS_FROM: usize = 512;
/// How many such keys a thread keeps; all are let go when there are more.
const READ_REGIONS_KEPT: usize = 64;

thread_local! {
    /// The long region keys read on this thread, by their text as read.
    static READ_REGIONS: std::cell::RefCell<std::collections::HashMap<String, RegionKey>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Where the region key at `start` (`r{…}`) ends: after the `}` that
/// closes its `{`, braces within it in pairs (`E{…}`, `V{…}` of curves on
/// a face's edges); none when it does not start there or is not closed.
fn region_end(text: &[u8], start: usize) -> Option<usize> {
    if !text.get(start..)?.starts_with(b"r{") {
        return None;
    }
    let mut depth = 0usize;
    for (i, b) in text.iter().enumerate().skip(start + 1) {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, pos: 0 }
    }

    fn error<T>(&self, expected: &'static str) -> Result<T, TopoError> {
        Err(TopoError {
            text: self.text.to_owned(),
            position: self.pos,
            expected,
        })
    }

    fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn eat(&mut self, token: &str) -> bool {
        if self.rest().starts_with(token) {
            self.pos += token.len();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, token: &str, expected: &'static str) -> Result<(), TopoError> {
        if self.eat(token) {
            Ok(())
        } else {
            self.error(expected)
        }
    }

    fn end(&self) -> Result<(), TopoError> {
        if self.pos == self.text.len() {
            Ok(())
        } else {
            self.error("the end of the name")
        }
    }

    /// A number in canonical form after `prefix`.
    fn number<T: TryFrom<u128>>(
        &mut self,
        prefix: &str,
        expected: &'static str,
    ) -> Result<T, TopoError> {
        // The prefix is matched as text first: a byte offset past it could
        // fall inside a character of an untrusted name ("\u{feff}c4").
        let rest = self.rest();
        let Some(after) = rest.strip_prefix(prefix) else {
            return self.error(expected);
        };
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        let token = &rest[..prefix.len() + digits];
        match parse_number(token, prefix) {
            Some(value) => {
                self.pos += token.len();
                Ok(value)
            }
            None => self.error(expected),
        }
    }

    fn index(&mut self) -> Result<Option<u32>, TopoError> {
        if self.peek() == Some(b'#') {
            self.number("#", "a piece number after '#'").map(Some)
        } else {
            Ok(None)
        }
    }

    /// A sketch curve, glyph contour or implicit face boundary.
    fn curve(&mut self) -> Result<CurveId, TopoError> {
        if self.eat("b{") {
            let edge = self.face_boundary()?;
            self.expect("}", "'}' after a face boundary edge")?;
            return Ok(CurveId::FaceEdge(Box::new(edge)));
        }
        if self.peek() == Some(b't') {
            let text = EntityUid(self.number("t", "a text 't<number>'")?);
            let glyph = self.number(".g", "'.g<number>' after the text")?;
            let contour = self.number(".c", "'.c<number>' after the glyph")?;
            return Ok(CurveId::Glyph {
                text,
                glyph,
                contour,
            });
        }
        // Another sketch's curve (mitcad#3212).
        if self.peek() == Some(b's') {
            let sketch = FeatureUid(self.number("s", "a sketch 's<number>'")?);
            let curve = EntityUid(self.number(".c", "'.c<number>' after the sketch")?);
            return Ok(CurveId::SketchCurve { sketch, curve });
        }
        self.number(
            "c",
            "a curve 'c<number>' or 't<number>.g<number>.c<number>'",
        )
        .map(|n| CurveId::Curve(EntityUid(n)))
    }

    /// `-`, or curves joined by `+` in increasing order.
    fn segment_end(&mut self) -> Result<SegmentEnd, TopoError> {
        if self.eat("-") {
            return Ok(Vec::new());
        }
        let mut curves = vec![self.curve()?];
        while self.eat("+") {
            let curve = self.curve()?;
            if curves.last().is_some_and(|last| *last >= curve) {
                return self.error("curves in increasing order");
            }
            curves.push(curve);
        }
        Ok(curves)
    }

    fn segment(&mut self) -> Result<SegmentKey, TopoError> {
        let curve = self.curve()?;
        let ends = if self.eat("[") {
            let start = self.segment_end()?;
            self.expect(",", "','")?;
            let end = self.segment_end()?;
            self.expect("]", "']'")?;
            Some(Box::new((start, end)))
        } else {
            None
        };
        Ok(SegmentKey {
            curve,
            ends,
            occurrence: self.index()?,
        })
    }

    fn region(&mut self) -> Result<RegionKey, TopoError> {
        // A long key read before on this thread, the same text (mitcad#4966):
        // the names of a long outline's cap, its edges and vertices each
        // hold the cap's key, and reading 800 segments for each edge built
        // as many sets of them.
        let start = self.pos;
        let end = region_end(self.text.as_bytes(), start);
        if let Some(end) = end.filter(|end| end - start >= READ_REGIONS_FROM) {
            let found =
                READ_REGIONS.with(|read| read.borrow().get(&self.text[start..end]).cloned());
            if let Some(region) = found {
                self.pos = end;
                return Ok(region);
            }
        }
        let region = self.region_read()?;
        if let Some(end) = end.filter(|end| *end == self.pos && end - start >= READ_REGIONS_FROM) {
            READ_REGIONS.with(|read| {
                let mut read = read.borrow_mut();
                if read.len() >= READ_REGIONS_KEPT {
                    read.clear();
                }
                read.insert(self.text[start..end].to_owned(), region.clone());
            });
        }
        Ok(region)
    }

    fn region_read(&mut self) -> Result<RegionKey, TopoError> {
        self.expect("r{", "'r{'")?;
        // A whole text (mitcad#4339): `r{t<n>}`, a text and no contour.
        if self.peek() == Some(b't') {
            let start = self.pos;
            let text = EntityUid(self.number("t", "a text 't<number>'")?);
            if self.eat("}") {
                return Ok(RegionKey::whole_text(text));
            }
            self.pos = start;
        }
        let mut segments = vec![self.segment()?];
        while self.eat(",") {
            segments.push(self.segment()?);
        }
        self.expect("}", "',' or '}'")?;
        let region = RegionKey::new(segments).expect("at least one segment");
        // A whole text's mark written out is no glyph of a text.
        if region.text().is_some() {
            return self.error("a glyph a text lays out");
        }
        Ok(region)
    }

    fn face(&mut self) -> Result<FaceName, TopoError> {
        let feature = FeatureUid(self.number("F", "a feature 'F<number>'")?);
        self.expect(":", "':' after the feature")?;
        let start = self.pos;
        let length = self
            .rest()
            .bytes()
            .take_while(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'.'
            })
            .count();
        let role = &self.text[start..start + length];
        if !valid_role(role) {
            return self.error("a role such as 'side'");
        }
        self.pos += length;
        let key = if self.eat("(") {
            let key = self.role_key()?;
            self.expect(")", "')'")?;
            Some(key)
        } else {
            None
        };
        let mut split = Vec::new();
        while let Some(k) = self.index()? {
            split.push(k);
        }
        Ok(FaceName {
            feature,
            role: role.to_owned(),
            key,
            split,
        })
    }

    fn role_key(&mut self) -> Result<RoleKey, TopoError> {
        let rest = self.rest();
        let second_is_digit = rest.as_bytes().get(1).is_some_and(u8::is_ascii_digit);
        if rest.starts_with("E{") {
            Ok(RoleKey::Edge(Box::new(self.edge()?)))
        } else if rest.starts_with("V{") {
            Ok(RoleKey::Vertex(Box::new(self.vertex()?)))
        } else if rest.starts_with("r{") {
            Ok(RoleKey::Region(self.region()?))
        } else if rest.starts_with("b{")
            || ((rest.starts_with('c') || rest.starts_with('t') || rest.starts_with('s'))
                && second_is_digit)
        {
            Ok(RoleKey::Segment(self.segment()?))
        } else if rest.starts_with('F') && second_is_digit {
            Ok(RoleKey::Face(Box::new(self.face()?)))
        } else if rest.starts_with(|c: char| c.is_ascii_digit()) {
            Ok(RoleKey::Index(self.number("", "a number")?))
        } else if rest.starts_with('p') && second_is_digit {
            let number = self.number("p", "a wing's panel 'p<number>'")?;
            Ok(RoleKey::Panel(if self.eat(",m") {
                PanelKey::MirroredPanel(number)
            } else {
                PanelKey::Panel(number)
            }))
        } else if self.eat("m") {
            Ok(RoleKey::Panel(PanelKey::Mirrored))
        } else {
            self.error("a segment, region, edge, vertex, face or number")
        }
    }

    fn edge(&mut self) -> Result<EdgeName, TopoError> {
        self.expect("E{", "'E{'")?;
        let a = self.face()?;
        self.expect("|", "'|'")?;
        let b = self.face()?;
        self.expect("}", "'}'")?;
        let mut edge = EdgeName::new(a, b);
        edge.index = self.index()?;
        Ok(edge)
    }

    fn face_boundary(&mut self) -> Result<FaceBoundaryRef, TopoError> {
        if self.rest().starts_with("E{") {
            return self.edge().map(FaceBoundaryRef::Named);
        }
        self.expect("O{", "an edge 'E{...}' or profile boundary 'O{...}'")?;
        let face = self.face()?;
        self.expect("|", "'|' after a profile boundary's source face")?;
        let segment = self.segment()?;
        self.expect("}", "'}' after a profile boundary's source segment")?;
        Ok(FaceBoundaryRef::Profile {
            face: Box::new(face),
            segment: Box::new(segment),
        })
    }

    fn vertex(&mut self) -> Result<VertexName, TopoError> {
        self.expect("V{", "'V{'")?;
        let mut faces = vec![self.face()?];
        while self.eat("|") {
            faces.push(self.face()?);
        }
        self.expect("}", "'|' or '}'")?;
        let mut vertex = VertexName::new(faces).expect("at least one face");
        vertex.index = self.index()?;
        Ok(vertex)
    }
}

fn valid_role(role: &str) -> bool {
    role.starts_with(|c: char| c.is_ascii_lowercase())
        && role
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
}

macro_rules! parse_with {
    ($type:ty, $method:ident) => {
        impl FromStr for $type {
            type Err = TopoError;

            fn from_str(text: &str) -> Result<Self, TopoError> {
                let mut parser = Parser::new(text);
                let value = parser.$method()?;
                parser.end()?;
                Ok(value)
            }
        }
    };
}

parse_with!(SegmentKey, segment);
parse_with!(RegionKey, region);
parse_with!(FaceName, face);
parse_with!(EdgeName, edge);
parse_with!(FaceBoundaryRef, face_boundary);
parse_with!(VertexName, vertex);

impl FromStr for TopoName {
    type Err = TopoError;

    fn from_str(text: &str) -> Result<Self, TopoError> {
        if text.starts_with("E{") {
            text.parse().map(Self::Edge)
        } else if text.starts_with("V{") {
            text.parse().map(Self::Vertex)
        } else {
            text.parse().map(Self::Face)
        }
    }
}

string_serde!(SegmentKey, "a segment key like \"c3[c2,c4]\"");
string_serde!(RegionKey, "a region key like \"r{c5}\"");
string_serde!(FaceName, "a face name like \"F3:side(c1[c4,c2])\"");
string_serde!(
    FaceBoundaryRef,
    "a named edge or source-profile face boundary"
);
string_serde!(
    EdgeName,
    "an edge name like \"E{F3:end(r{c5})|F3:side(c5)}\""
);
string_serde!(VertexName, "a vertex name like \"V{F2:a|F2:b|F2:c}\"");
string_serde!(
    TopoName,
    "a face, edge or vertex name like \"E{F3:end(r{c5})|F3:side(c5)}\""
);

#[cfg(test)]
mod tests {
    use super::*;

    fn c(n: u32) -> EntityUid {
        EntityUid(n)
    }

    /// Line i of a rectangle with lines c1..c4.
    fn line(i: u32) -> SegmentKey {
        let k = |j: u32| c(1 + (j + 4) % 4);
        SegmentKey::between(k(i), k(i + 3), k(i + 1))
    }

    fn rectangle() -> RegionKey {
        RegionKey::new((0..4).map(line)).unwrap()
    }

    fn round_trip<T>(text: &str)
    where
        T: FromStr<Err = TopoError> + fmt::Display + fmt::Debug + PartialEq,
    {
        let value: T = text.parse().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(value.to_string(), text);
        assert_eq!(value.to_string().parse::<T>().unwrap(), value);
    }

    #[test]
    fn segments_and_regions() {
        assert_eq!(line(0).to_string(), "c1[c4,c2]");
        assert_eq!(SegmentKey::closed(c(5)).to_string(), "c5");
        assert_eq!(
            rectangle().to_string(),
            "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
        );
        round_trip::<SegmentKey>("c2[c1,c1]#1");
        round_trip::<SegmentKey>("c7[c2+c5,-]#0");
        let several =
            SegmentKey::with_ends(c(7), vec![c(5).into(), c(2).into(), c(5).into()], vec![]);
        assert_eq!(several.to_string(), "c7[c2+c5,-]");
        assert_eq!(
            several.curves().collect::<Vec<_>>(),
            [c(7).into(), c(2).into(), c(5).into()]
        );
        assert!("c7[c5+c2,c1]".parse::<SegmentKey>().is_err());
        assert!("c7[c5+,c1]".parse::<SegmentKey>().is_err());
        // Regions sort their segments by curve number, not by text.
        let region: RegionKey = "r{c10,c9[c1,c2]}".parse().unwrap();
        assert_eq!(region.to_string(), "r{c9[c1,c2],c10}");
        assert!(RegionKey::new([]).is_none());
        // Text glyph contours, after the curves.
        round_trip::<SegmentKey>("t7.g0.c1");
        round_trip::<SegmentKey>("t7.g12.c0[c3,t7.g11.c0+t7.g12.c1]#2");
        let glyphs: RegionKey = "r{t7.g2.c0,c3[c1,c2],t7.g10.c0}".parse().unwrap();
        assert_eq!(glyphs.to_string(), "r{c3[c1,c2],t7.g2.c0,t7.g10.c0}");
        assert!("t7.c0".parse::<SegmentKey>().is_err());
        assert!("t7.g01.c0".parse::<SegmentKey>().is_err());
        // A whole text (mitcad#4339): no segments, the text alone.
        let whole: RegionKey = "r{t7}".parse().unwrap();
        assert_eq!(whole, RegionKey::whole_text(EntityUid(7)));
        assert_eq!(whole.text(), Some(EntityUid(7)));
        assert_eq!(whole.segments().count(), 0);
        assert_eq!(whole.to_string(), "r{t7}");
        assert_eq!(glyphs.text(), None);
        assert_ne!(whole, "r{t7.g0.c0}".parse::<RegionKey>().unwrap());
        for bad in [
            "r{t7,c1}",
            "r{t07}",
            "r{t}",
            "r{t7",
            "r{t7.g4294967295.c4294967295}",
        ] {
            assert!(bad.parse::<RegionKey>().is_err(), "accepted {bad:?}");
        }
        // No larger than a region's segments: the definitions holding keys
        // keep their size (shared segments, mitcad#4885, make it a pointer).
        assert!(std::mem::size_of::<RegionKey>() <= std::mem::size_of::<BTreeSet<SegmentKey>>());
        // A copy shares the segments and is equal to the original.
        let shared = rectangle();
        let copy = shared.clone();
        assert!(Arc::ptr_eq(&shared.segments, &copy.segments));
        assert_eq!(copy, shared);
        assert_eq!(copy.to_string(), shared.to_string());
        let face: FaceName = "F4:side(t7.g2.c0)#1".parse().unwrap();
        assert_eq!(face.to_string(), "F4:side(t7.g2.c0)#1");
        // Another sketch's curves in a profile of several sketches'
        // (mitcad#3212), after the glyphs.
        round_trip::<SegmentKey>("s4.c3[c1,s4.c2]");
        let mixed: RegionKey = "r{s4.c3[c1,c1],c1[s4.c3,s4.c3]}".parse().unwrap();
        assert_eq!(mixed.to_string(), "r{c1[s4.c3,s4.c3],s4.c3[c1,c1]}");
        let side: FaceName = "F6:side(s4.c3[c1,c1])".parse().unwrap();
        assert_eq!(side.to_string(), "F6:side(s4.c3[c1,c1])");
        assert!("s4.c03".parse::<SegmentKey>().is_err());
        assert!("s4".parse::<SegmentKey>().is_err());
    }

    /// A wing's faces (mitcad#7196): the key is a panel, a panel of the
    /// mirrored half, or the mirrored half.
    #[test]
    fn a_wings_panels_are_keys() {
        for (text, key) in [
            ("F3:upper(p2)", PanelKey::Panel(2)),
            ("F3:upper(p2,m)", PanelKey::MirroredPanel(2)),
            ("F3:tip(m)", PanelKey::Mirrored),
        ] {
            let face = FaceName::new(
                FeatureUid(3),
                &text[3..text.find('(').unwrap()],
                Some(RoleKey::Panel(key)),
            );
            assert_eq!(face.to_string(), text);
            round_trip::<FaceName>(text);
        }
        round_trip::<FaceName>("F3:upper(p2,m)#1");
        round_trip::<EdgeName>("E{F3:upper(p2)|F3:upper(p3)}");
        for bad in [
            "F3:upper(p)",
            "F3:upper(p02)",
            "F3:upper(p2,)",
            "F3:upper(p2,n)",
            "F3:upper(mm)",
            "F3:upper(m,p2)",
        ] {
            assert!(bad.parse::<FaceName>().is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn faces_edges_and_vertices_round_trip() {
        let f3 = FeatureUid(3);
        let side = FaceName::side(f3, line(1));
        assert_eq!(side.to_string(), "F3:side(c2[c1,c3])");
        let top = FaceName::end(f3, rectangle());
        let edge = EdgeName::new(side.clone(), top.clone());
        assert_eq!(
            edge.to_string(),
            "E{F3:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})|F3:side(c2[c1,c3])}"
        );
        assert_eq!(edge, EdgeName::new(top.clone(), side.clone()));
        let fillet = FaceName::fillet(FeatureUid(5), edge.clone().with_index(1));
        round_trip::<FaceName>(&fillet.to_string());
        round_trip::<FaceName>("F12:hole2.wall");
        round_trip::<FaceName>("F12:inst3(F2:side(c5))");
        round_trip::<FaceName>("F12:import(7)#0#2");
        round_trip::<EdgeName>("E{F2:side(c5)|F2:side(c5)}");
        round_trip::<VertexName>("V{F2:a|F2:b|F3:c}#4");
        let corner = VertexName::new([top.clone(), side.clone(), top.clone()]).unwrap();
        assert_eq!(corner.faces().len(), 2);
        round_trip::<FaceName>(&FaceName::corner(FeatureUid(9), corner).to_string());

        let parsed: TopoName = edge.to_string().parse().unwrap();
        assert_eq!(parsed, TopoName::Edge(edge.clone()));
        assert!(matches!("F3:top".parse(), Ok(TopoName::Face(_))));
        assert!(matches!("V{F3:top}".parse(), Ok(TopoName::Vertex(_))));
    }

    #[test]
    fn source_profile_boundaries_round_trip_without_changing_named_edges() {
        let face: FaceName = "F2:patch(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})"
            .parse()
            .unwrap();
        let source: SegmentKey = "c1[c4,c2]".parse().unwrap();
        let open = FaceBoundaryRef::Profile {
            face: Box::new(face.clone()),
            segment: Box::new(source),
        };
        let text = format!("O{{{face}|c1[c4,c2]}}");
        assert_eq!(open.to_string(), text);
        round_trip::<FaceBoundaryRef>(&text);
        let stored = serde_json::to_string(&open).unwrap();
        assert_eq!(
            serde_json::from_str::<FaceBoundaryRef>(&stored).unwrap(),
            open
        );
        let mut other_owner = open.clone();
        if let FaceBoundaryRef::Profile { face, .. } = &mut other_owner {
            face.feature = FeatureUid(3);
        }
        assert_ne!(open, other_owner);
        let curve = CurveId::FaceEdge(Box::new(open.clone()));
        assert!(curve.entity().is_none());
        assert!(curve.text().is_none());
        assert!(curve.is_face_edge());
        let key = SegmentKey::with_ends(curve, vec![c(9).into()], Vec::new());
        round_trip::<SegmentKey>(&key.to_string());
        let region = RegionKey::new([key.clone()]).unwrap();
        round_trip::<RegionKey>(&region.to_string());
        round_trip::<FaceName>(&FaceName::side(FeatureUid(7), key).to_string());
        // A source face may itself contain a profile boundary or a named
        // edge with nested pipes; parsing must not split those payloads.
        let nested = FaceBoundaryRef::Profile {
            face: Box::new(FaceName::end(FeatureUid(8), region)),
            segment: Box::new(SegmentKey::closed(c(3))),
        };
        round_trip::<FaceBoundaryRef>(&nested.to_string());
        let named = "E{F2:end(r{c2})|F2:side(c2)}";
        round_trip::<FaceBoundaryRef>(named);
        round_trip::<RegionKey>(&format!("r{{b{{{named}}}}}"));
        let mixed = FaceBoundaryRef::Profile {
            face: Box::new(FaceName::end(
                FeatureUid(9),
                RegionKey::new([SegmentKey::closed(CurveId::FaceEdge(Box::new(
                    nested.clone(),
                )))])
                .unwrap(),
            )),
            segment: Box::new(format!("b{{{named}}}[c1,c3]").parse().unwrap()),
        };
        round_trip::<FaceBoundaryRef>(&mixed.to_string());
        assert!(text.parse::<EdgeName>().is_err());
        assert!(text.parse::<TopoName>().is_err());
        assert_ne!(open, nested);
    }

    #[test]
    fn source_profile_boundaries_reject_unknown_or_incomplete_references() {
        for text in [
            "O{}",
            "O{F2:patch(r{c1})}",
            "O{F2:patch(r{c1})|}",
            "O{F2:patch(r{c1})|r{c1}}",
            "O{F2:patch(r{c1})|q1}",
            "O{F2:patch(r{c1})|c1}#0",
            "Q{F2:patch(r{c1})|c1}",
            "O{F2:patch(r{c1})|c1[c2]}",
        ] {
            assert!(text.parse::<FaceBoundaryRef>().is_err(), "accepted {text}");
            assert!(
                format!("b{{{text}}}").parse::<SegmentKey>().is_err(),
                "accepted {text}"
            );
        }
    }

    #[test]
    fn edge_faces_sort_by_text_like_the_geometry_library() {
        let a = FaceName::new(FeatureUid(10), "end", None);
        let b = FaceName::new(FeatureUid(3), "side", None);
        // "F10:end" < "F3:side" byte by byte.
        assert_eq!(
            EdgeName::new(b.clone(), a.clone()).to_string(),
            "E{F10:end|F3:side}"
        );
        assert!(a < b);
        let unsorted: EdgeName = "E{F3:side|F10:end}".parse().unwrap();
        assert_eq!(unsorted.to_string(), "E{F10:end|F3:side}");
    }

    #[test]
    fn references_match_split_pieces() {
        let top = FaceName::end(FeatureUid(2), rectangle());
        let piece = top.clone().piece(1);
        assert_eq!(piece.to_string(), format!("{top}#1"));
        assert!(piece.matches(&top));
        assert!(piece.clone().piece(0).matches(&piece));
        assert!(!top.matches(&piece));
        assert!(!piece.matches(&top.clone().piece(0)));
        assert!(!FaceName::start(FeatureUid(2), rectangle()).matches(&top));
    }

    #[test]
    fn names_list_their_features() {
        let edge: EdgeName = "E{F2:end(r{c5})|F7:fillet(E{F2:side(c5)|F4:side(c9)})}"
            .parse()
            .unwrap();
        let features: Vec<_> = edge.features().into_iter().collect();
        assert_eq!(features, vec![FeatureUid(2), FeatureUid(4), FeatureUid(7)]);
    }

    #[test]
    fn invalid_names_are_rejected_with_a_position() {
        for text in [
            "",
            "F3",
            "F3:",
            "F3:Side",
            "F3:side(",
            "F3:side()",
            "F3:side(c)",
            "F3:side(c1[c2])",
            "F3:side(c1[c2,c3)",
            "F3:end(r{})",
            "F3:end(r{c1,})",
            "F3:side(c01)",
            "F3:side(c1)#",
            "F3:side(c1) ",
            "F3:side(x)",
            "E{F3:a}",
            "E{F3:a|F3:b",
            "E{F3:a|F3:b|F3:c}",
            "V{}",
            "F3:side(c1)#99999999999",
        ] {
            assert!(text.parse::<TopoName>().is_err(), "accepted {text:?}");
        }
        assert_eq!(
            "F3:side(c1[c2])"
                .parse::<FaceName>()
                .unwrap_err()
                .to_string(),
            "invalid name F3:side(c1[c2]): expected ',' at position 13"
        );
        let error = serde_json::from_str::<EdgeName>("\"E{F3:a}\"").unwrap_err();
        assert!(error.to_string().contains("expected '|'"), "{error}");
    }

    /// A character of several bytes where a number's prefix ("c", "F",
    /// "#") is expected is refused, not sliced inside (a fuzzed design
    /// file's region with a byte order mark before a curve).
    #[test]
    fn names_with_a_wide_character_before_a_number_are_refused() {
        for text in [
            "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],\u{feff}c4[c3,c1]}",
            "r{\u{e9}1}",
            "c\u{e9}",
            "\u{feff}",
        ] {
            assert!(text.parse::<RegionKey>().is_err(), "accepted {text:?}");
        }
        for text in [
            "\u{feff}F3:side(c1)",
            "F3:side(\u{feff}c1)",
            "F3:side(c1[\u{e9}2,c3])",
            "F3:side(c1)#\u{e9}",
            "E{F3:a|\u{e9}F3:b}",
        ] {
            assert!(text.parse::<TopoName>().is_err(), "accepted {text:?}");
        }
    }

    /// A face a replaced component had (mitcad#2640) reads back and names
    /// only the replacement's feature: the old ids may be gone.
    #[test]
    fn a_replaced_face_names_only_its_new_feature() {
        let old: FaceName = "F3:import(4)".parse().unwrap();
        let face = FaceName::replaced(FeatureUid(9), old);
        assert_eq!(face.to_string(), "F9:replaced(F3:import(4))");
        round_trip::<FaceName>("F9:replaced(F3:import(4))");
        assert_eq!(face.features(), BTreeSet::from([FeatureUid(9)]));
        let edge = EdgeName::new(
            FaceName::replaced(FeatureUid(9), "F3:import(1)".parse().unwrap()),
            FaceName::replaced(FeatureUid(9), "F3:import(2)".parse().unwrap()),
        );
        assert_eq!(edge.features(), BTreeSet::from([FeatureUid(9)]));
    }

    /// Line i of a closed outline of `n` lines c1..cn.
    fn outline_line(n: u32, i: u32) -> SegmentKey {
        let k = |j: u32| c(1 + (j + n) % n);
        SegmentKey::between(k(i), k(i + n - 1), k(i + 1))
    }

    /// A long outline's key (mitcad#4966, GitHub mitcad/Mitcad#1285): its
    /// text is written once for the copies that share it and stays what
    /// the segments write; the cap's edge names read back share one key, as
    /// equal as before, and a key whose curves are a face's edges (braces
    /// within it) reads back the same.
    #[test]
    fn a_long_outline_key_is_written_once_and_read_back_shared() {
        let n = 800;
        let key = RegionKey::new((0..n).map(|i| outline_line(n, i))).unwrap();
        let written: Vec<String> = key.segments().map(|s| s.to_string()).collect();
        let text = format!("r{{{}}}", written.join(","));
        assert!(text.len() > READ_REGIONS_FROM);
        assert_eq!(key.to_string(), text);
        assert_eq!(key.clone().to_string(), text);
        assert_eq!(text.parse::<RegionKey>().unwrap(), key);

        let f2 = FeatureUid(2);
        let cap = FaceName::start(f2, key.clone());
        let edges: Vec<EdgeName> = (0..n)
            .map(|i| EdgeName::new(cap.clone(), FaceName::side(f2, outline_line(n, i))))
            .collect();
        let read: Vec<EdgeName> = edges
            .iter()
            .map(|e| e.to_string().parse().unwrap())
            .collect();
        assert_eq!(read, edges);
        let keys: Vec<&RegionKey> = read
            .iter()
            .flat_map(|e| e.faces.iter())
            .filter_map(|f| match &f.key {
                Some(RoleKey::Region(region)) => Some(region),
                _ => None,
            })
            .collect();
        assert_eq!(keys.len(), n as usize);
        assert!(
            keys.iter()
                .all(|k| Arc::ptr_eq(&k.segments, &keys[0].segments))
        );
        // Ordered as their texts, as before.
        let mut sorted = edges.clone();
        sorted.sort();
        let mut texts: Vec<String> = edges.iter().map(|e| e.to_string()).collect();
        texts.sort();
        assert_eq!(
            sorted.iter().map(|e| e.to_string()).collect::<Vec<_>>(),
            texts
        );

        // Curves on a face's edges: braces within the key.
        let on_edges = RegionKey::new((0..40).map(|i| SegmentKey {
            curve: CurveId::FaceEdge(Box::new(FaceBoundaryRef::Named(EdgeName::new(
                FaceName::side(f2, outline_line(n, i)),
                cap.clone(),
            )))),
            ends: None,
            occurrence: None,
        }))
        .unwrap();
        let text = on_edges.to_string();
        let first: RegionKey = text.parse().unwrap();
        let again: RegionKey = text.parse().unwrap();
        assert_eq!(first, on_edges);
        assert!(Arc::ptr_eq(&first.segments, &again.segments));
        let face: FaceName = format!("F5:start({text})#1").parse().unwrap();
        assert_eq!(face.to_string(), format!("F5:start({text})#1"));
        // Not closed: refused as before, also after the key was read.
        assert!(text[..text.len() - 1].parse::<RegionKey>().is_err());
    }

    /// A region key's hash is worked out once, when it is made
    /// (mitcad#5714): equal keys made apart hash the same, also a region on
    /// a cap's edges, whose segments name the cap by its own long key; keys
    /// that differ only deep inside, in the cap's key, are told apart.
    #[test]
    fn region_keys_hash_by_their_segments_made_once() {
        use std::collections::HashSet;
        use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
        let hash = |key: &RegionKey| BuildHasherDefault::<DefaultHasher>::default().hash_one(key);
        let n = 300;
        let f2 = FeatureUid(2);
        let on_cap = |outline: u32| {
            let cap = FaceName::start(
                f2,
                RegionKey::new((0..outline).map(|i| outline_line(outline, i))).unwrap(),
            );
            RegionKey::new((0..outline).map(|i| SegmentKey {
                curve: CurveId::FaceEdge(Box::new(FaceBoundaryRef::Named(EdgeName::new(
                    FaceName::side(f2, outline_line(outline, i)),
                    cap.clone(),
                )))),
                ends: None,
                occurrence: None,
            }))
            .unwrap()
        };
        let first = on_cap(n);
        let again = on_cap(n);
        assert!(!Arc::ptr_eq(&first.segments, &again.segments));
        assert_eq!(first, again);
        assert_eq!(hash(&first), hash(&again));
        assert_eq!(hash(&first.clone()), hash(&first));
        // Read back from its text: equal, hashed the same.
        let read: RegionKey = first.to_string().parse().unwrap();
        assert_eq!(read, first);
        assert_eq!(hash(&read), hash(&first));
        // Another cap: another key, another hash.
        let other = on_cap(n + 1);
        assert_ne!(other, first);
        assert_ne!(hash(&other), hash(&first));
        let set: HashSet<RegionKey> = [first.clone(), again, read, other].into_iter().collect();
        assert_eq!(set.len(), 2);
        // Small keys as before: equal by their segments.
        assert_eq!(rectangle(), rectangle());
        assert_eq!(hash(&rectangle()), hash(&rectangle()));
        assert_ne!(
            "r{c1}".parse::<RegionKey>().unwrap(),
            "r{c2}".parse::<RegionKey>().unwrap()
        );
    }
}
