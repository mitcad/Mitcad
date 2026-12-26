// SPDX-License-Identifier: MIT
//! Fillet: rounds edges of one body in edge sets. Each set has its edges
//! (named edges, and every edge of named faces), a size, the continuity
//! and the tangent chain option. A body may have any number
//! of fillets; each names its faces, so later features can refer to the
//! edges a fillet made.
//!
//! The geometry kernel follows tangent chains (not past a vertex where the
//! edges turn, unless the next edge is rounded too). What it cannot build
//! (asymmetric fillets that meet other rounded edges at a corner, for
//! instance) fails with an "unsupported:" message
//! (see [`super::face_refs`]).
//!
//! In files and commands a single plain set is written with the fields
//! `edges` and `radius` next to `body`; the general form lists `sets`.
//!
//! A Full Round set (mitcad#2279) has no values: its edges are the two
//! edges of the face it rounds away, and the geometry kernel works out the
//! radius from that face and the two beside it on every build.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{CornerSetback, FilletSet, FilletSize, Kernel, KernelError};
use crate::parameters::ParamId;
use crate::topo::{EdgeName, FaceName, VertexName};

/// An edge set's continuity.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Continuity {
    /// G1, circular cross-sections (with a tangency weight other than 1 the
    /// conic between the same contact lines, mitcad#4862).
    #[default]
    Tangent,
    /// G2: cross-sections whose curvature continues the faces' (Mitcad's
    /// own shape, `reference/dress-ups.md`), shaped by the set's tangency weight.
    Curvature,
}

/// How a variable radius runs from the start radius through the mid radii
/// to the end radius (mitcad#3687).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VariableLaw {
    /// A smooth law through the radii, level at both ends of the chain
    /// (Mitcad's law before the choice).
    #[default]
    Level,
    /// The natural cubic spline of the radii by arc length along the
    /// chain: C2, with no bend at the ends, straight from the start to the
    /// end radius without mid radii (the law of the variable fillets
    /// stored in `.f3d` designs). Round a closed chain the law is periodic
    /// whichever is chosen.
    Natural,
}

impl VariableLaw {
    fn is_level(&self) -> bool {
        *self == Self::Level
    }
}

/// The cross-section of a curvature continuous (G2) set (mitcad#3878).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurvatureSection {
    /// One quintic (MitCad's own shape, the shape before the choice).
    #[default]
    Quintic,
    /// Two quartic spans, C3 where they meet: the shape of the G2
    /// roundings stored in `.f3d` designs.
    TwoSpan,
}

impl CurvatureSection {
    fn is_quintic(&self) -> bool {
        *self == Self::Quintic
    }
}

/// How two convex roundings of a strip between parallel faces (the rims of
/// a plate) meet where together they reach across it (mitcad#5622): above
/// half the strip's width, where the strip vanishes under them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NarrowFaceRide {
    /// Both on the strip's middle line, symmetric about it and alike in
    /// either order of the edges, the section changing continuously with
    /// the radius (MitCad's section since mitcad#5622).
    #[default]
    MiddleLine,
    /// Between half and the full width of the strip, the later rounding
    /// rolls on the earlier one's contact line on it, lopsided and in the
    /// order of the edges (the bodies stored in `.f3d` designs, which the
    /// import asks for; and fillets saved before mitcad#5622 until they are
    /// edited); from the full width on, the middle line.
    ContactLine,
}

/// A radius along a variable fillet at a relative position (0 to 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MidRadius<P = ParamId> {
    pub position: f64,
    pub radius: P,
}

/// Millimetres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub enum FilletSizeDef<P = ParamId> {
    Constant {
        radius: P,
    },
    /// The width across the rounding (chord length).
    ChordLength {
        length: P,
    },
    /// From `start` at `start_vertex` (an end of the edges' chain; the
    /// kernel's start of the chain when left out) to `end`, through the mid
    /// radii at their positions along the chain (0 at the start, 1 at the
    /// end), smoothly by `law` (level at the ends unless given).
    Variable {
        start: P,
        end: P,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start_vertex: Option<VertexName>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        mid: Vec<MidRadius<P>>,
        #[serde(default, skip_serializing_if = "VariableLaw::is_level")]
        law: VariableLaw,
    },
    /// Two distances from the edge (in .f3d designs since 11/2025):
    /// `distance1` on the set's reference face (or on the first face of
    /// each edge's name), `distance2` on the other; `flip` swaps the faces.
    /// The cross-section is an elliptic arc (a conic) tangent to both faces.
    Asymmetric {
        distance1: P,
        distance2: P,
        #[serde(default, skip_serializing_if = "super::is_false")]
        flip: bool,
    },
    /// The radius a clamped B-spline of the position along the chain
    /// (mitcad#464): 0 at `start_vertex` (the kernel's start of the chain
    /// when left out), 1 at the other end; `radii` its control radii and
    /// `knots` its full knot vector (as many as the radii and the degree
    /// and one more; degree 1 to 3, each end repeated degree + 1 times).
    Spline {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start_vertex: Option<VertexName>,
        knots: Vec<f64>,
        radii: Vec<P>,
    },
    /// A full round (mitcad#2279): no values. The set's edges are the two
    /// edges or tangent chains of one face, the middle face; on every
    /// rebuild the geometry kernel works out the radius of the circle that
    /// touches both side faces and the middle face, rounds both chains
    /// with it and takes the middle face away, so that an edit upstream
    /// (a chamfer's size, a cut's angle) changes the radius with it.
    FullRound,
}

impl<P> FilletSizeDef<P> {
    /// The vertex a variable or spline radius starts at.
    pub fn start_vertex_mut(&mut self) -> Option<&mut VertexName> {
        match self {
            Self::Variable { start_vertex, .. } | Self::Spline { start_vertex, .. } => {
                start_vertex.as_mut()
            }
            _ => None,
        }
    }

    /// The vertex a variable or spline radius starts at.
    pub fn start_vertex(&self) -> Option<&VertexName> {
        match self {
            Self::Variable { start_vertex, .. } | Self::Spline { start_vertex, .. } => {
                start_vertex.as_ref()
            }
            _ => None,
        }
    }
}

/// The degree of a spline radius of `radii` control radii and these
/// knots, checked (mitcad#464): 1 to 3, 2 to 100 control radii, finite
/// knots rising from 0 to 1, each end repeated degree + 1 times and no
/// inner knot more than the degree times.
pub fn spline_degree(knots: &[f64], radii: usize) -> Result<usize, String> {
    if !(2..=100).contains(&radii) {
        return Err(format!(
            "a spline radius has 2 to 100 control radii, got {radii}"
        ));
    }
    let degree = knots.len().saturating_sub(radii + 1);
    if !(1..=3).contains(&degree) || radii <= degree {
        return Err(format!(
            "a spline radius of {radii} control radii has {} to {} knots (degree 1 to 3), got {}",
            radii + 2,
            radii + 4,
            knots.len()
        ));
    }
    if knots.iter().any(|k| !k.is_finite()) || knots.windows(2).any(|w| w[1] < w[0]) {
        return Err("the knots of a spline radius must rise".to_owned());
    }
    let clamped = knots[..=degree].iter().all(|k| *k == 0.0)
        && knots[knots.len() - degree - 1..].iter().all(|k| *k == 1.0);
    if !clamped {
        return Err(format!(
            "the knots of a spline radius run from 0 to 1, each repeated {} times",
            degree + 1
        ));
    }
    let inner = &knots[degree + 1..knots.len() - degree - 1];
    if inner
        .windows(degree + 1)
        .any(|w| w.iter().all(|k| *k == w[0]))
        || inner.iter().any(|k| *k <= 0.0 || *k >= 1.0)
    {
        return Err(format!(
            "an inner knot of a spline radius lies between 0 and 1 and is repeated at most {degree} times"
        ));
    }
    Ok(degree)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct FilletSetDef<P = ParamId> {
    /// A name without `#k` rounds every edge between its faces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeName>,
    /// Every edge of these faces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceName>,
    /// Every edge of the body as it is when the fillet is computed (the
    /// FreeCAD import's "use all edges", mitcad#793): no edges or faces
    /// listed, the only set of the fillet. Edges an earlier feature adds or
    /// takes away after an edit are rounded or not with it.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub all_edges: bool,
    pub size: FilletSizeDef<P>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub tangent_chain: bool,
    #[serde(default, skip_serializing_if = "is_tangent")]
    pub continuity: Continuity,
    /// G2: how long the cross-section keeps to the faces, 0.1 to 2 (1 when
    /// left out); unitless. On a tangent set of constant radius or chord
    /// length (mitcad#4862) a weight other than 1 makes the cross-section
    /// the conic through the rolling ball's contact points whose middle
    /// weight is the weight times the circular arc's (the weighted
    /// roundings stored in `.f3d` designs); asymmetric sets and full
    /// rounds take none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tangency_weight: Option<P>,
    /// G2: the cross-section's shape (the quintic when left out).
    #[serde(default, skip_serializing_if = "CurvatureSection::is_quintic")]
    pub section: CurvatureSection,
    /// Asymmetric: the face `distance1` is measured on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_face: Option<FaceName>,
    /// Edges rounded with the set only where the body has them
    /// (mitcad#3375), by their exact names: one the body lacks is left out
    /// without a word, on the fillet's own body and on each copy of a
    /// pattern that repeats the fillet (the `.f3d` import's: an edge the
    /// file's rounding names that only the copies have). An edit that
    /// leaves the list out keeps the one the fillet had
    /// ([`FilletDef::settle_optional_edges`]); an empty list takes it away.
    #[serde(default, skip_serializing_if = "none_listed")]
    pub optional_edges: Option<Vec<EdgeName>>,
}

/// Whether a set lists no optional edges (None, or the empty list of an
/// edit that takes them away).
fn none_listed(edges: &Option<Vec<EdgeName>>) -> bool {
    edges.as_ref().is_none_or(Vec::is_empty)
}

impl<P> FilletSetDef<P> {
    /// The edges rounded only where the body has them (mitcad#3375).
    pub fn optional(&self) -> &[EdgeName] {
        self.optional_edges.as_deref().unwrap_or_default()
    }

    /// Adds the optional edges `shape` has to the set's edges, and clears
    /// the list: the set as it rounds `shape`.
    pub(crate) fn take_optional<K: Kernel>(&mut self, kernel: &K, shape: &K::Shape) {
        for edge in self.optional_edges.take().into_iter().flatten() {
            if !self.edges.contains(&edge) && kernel.count_edges(shape, &edge) > 0 {
                self.edges.push(edge);
            }
        }
    }

    /// A set of edges with a size and the defaults: tangent chain, G1.
    pub fn new(edges: Vec<EdgeName>, size: FilletSizeDef<P>) -> Self {
        Self {
            edges,
            faces: Vec::new(),
            all_edges: false,
            size,
            tangent_chain: true,
            continuity: Continuity::Tangent,
            tangency_weight: None,
            section: CurvatureSection::Quintic,
            reference_face: None,
            optional_edges: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FilletDef<P = ParamId> {
    pub body: BodyUid,
    pub sets: Vec<FilletSetDef<P>>,
    /// Rolling ball corners; false asks for setback corners.
    pub rolling_ball_corners: bool,
    /// Setback Corners (mitcad#3952): the setback asked for at listed
    /// vertices of the body, in place of the worked-out one there; for
    /// setback corners and curvature continuous (G2) corners. Empty: every
    /// corner worked out, as before the list.
    pub setbacks: Vec<SetbackDef<P>>,
    /// How two roundings wider than a strip between parallel faces meet
    /// (mitcad#5622; [`NarrowFaceRide`]). A version flag besides, as a
    /// mirror's `compute`: a fillet saved without it (a design written
    /// before) keeps the contact line until it is edited; a fillet added or
    /// edited without it gets the middle line ([`FilletDef::settle_ride`],
    /// `Document::resolve`), and one that had the contact line asked for
    /// (the `.f3d` import's) keeps it through an edit that leaves it out.
    pub narrow_face_ride: Option<NarrowFaceRide>,
}

/// A setback asked for at a corner (mitcad#3952): a vertex of the body
/// where the fillet or chamfer sets a corner back, and how far from it the
/// roundings or bevels stop (millimetres; the slot
/// `setbacks[i].distance`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct SetbackDef<P = ParamId> {
    pub vertex: VertexName,
    pub distance: P,
}

/// The setbacks' slots (`setbacks[i].distance`), mapped as `map_params`
/// maps a feature's.
pub(super) fn map_setbacks<P, Q, E>(
    setbacks: &[SetbackDef<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<SetbackDef<Q>>, E> {
    setbacks
        .iter()
        .enumerate()
        .map(|(i, s)| {
            Ok(SetbackDef {
                vertex: s.vertex.clone(),
                distance: f(&format!("setbacks[{i}].distance"), &s.distance)?,
            })
        })
        .collect()
}

/// The setbacks' vertices listed once each (mitcad#3952).
pub(super) fn check_setback_vertices<P>(setbacks: &[SetbackDef<P>]) -> Result<(), String> {
    for (i, setback) in setbacks.iter().enumerate() {
        if setbacks[..i].iter().any(|s| s.vertex == setback.vertex) {
            return Err(crate::notice::placed(
                "a corner is listed twice in the setbacks",
                crate::notice::NoticePlace::vertex(setback.vertex.to_string()),
                format!("vertex {} is listed twice in the setbacks", setback.vertex),
            ));
        }
    }
    Ok(())
}

/// A setback's distance: finite and above zero (mitcad#3952).
pub(super) fn check_setback_distance(distance: f64) -> Result<(), String> {
    if distance.is_finite() && distance > 0.0 {
        Ok(())
    } else {
        Err(format!(
            "a corner's setback must be greater than zero, got {distance}"
        ))
    }
}

/// The setbacks with their distances (the definition's evaluated values)
/// and their vertices as the body names them now (a vertex a sketch
/// change renamed is found again, as a start vertex is).
pub(super) fn setbacks_on<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    shape: &K::Shape,
    setbacks: &[SetbackDef],
) -> Result<Vec<CornerSetback>, String> {
    let mut found = Vec::with_capacity(setbacks.len());
    for setback in setbacks {
        let distance = ctx.param(setback.distance)?;
        check_setback_distance(distance)
            .map_err(|e| format!("{}: {e}", ctx.param_name(setback.distance)))?;
        // A vertex not found is about that corner, painted there, so that
        // a command listing it is refused (mitcad#4000).
        let vertex = ctx.vertex_on(shape, &setback.vertex).map_err(|e| {
            crate::notice::about_place(
                crate::notice::NoticePlace::vertex(setback.vertex.to_string()),
                &e,
            )
        })?;
        found.push(CornerSetback { vertex, distance });
    }
    Ok(found)
}

/// The vertices of setbacks, for a feature's references (their faces'
/// features).
pub(super) fn add_setback_references(references: &mut References, setbacks: &[SetbackDef]) {
    for setback in setbacks {
        for face in setback.vertex.faces() {
            references.features.extend(face.features());
        }
    }
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_tangent(value: &Continuity) -> bool {
    *value == Continuity::Tangent
}

/// The file and command form: `edges` and `radius` for one plain set, or
/// `sets`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
struct FilletForm<P> {
    body: BodyUid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edges: Option<Vec<EdgeName>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    radius: Option<P>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sets: Option<Vec<FilletSetDef<P>>>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    rolling_ball_corners: bool,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    setbacks: Vec<SetbackDef<P>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    narrow_face_ride: Option<NarrowFaceRide>,
}

/// The form with borrowed fields, for writing.
#[derive(Serialize)]
struct FilletFormRef<'a, P> {
    body: &'a BodyUid,
    #[serde(skip_serializing_if = "Option::is_none")]
    edges: Option<&'a [EdgeName]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    radius: Option<&'a P>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sets: Option<&'a [FilletSetDef<P>]>,
    #[serde(skip_serializing_if = "is_true")]
    rolling_ball_corners: bool,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    setbacks: &'a [SetbackDef<P>],
    #[serde(skip_serializing_if = "Option::is_none")]
    narrow_face_ride: Option<NarrowFaceRide>,
}

impl<P: Serialize> Serialize for FilletDef<P> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let plain = match self.sets.as_slice() {
            [set]
                if set.faces.is_empty()
                    && !set.all_edges
                    && set.tangent_chain
                    && is_tangent(&set.continuity)
                    && set.tangency_weight.is_none()
                    && set.section.is_quintic()
                    && set.reference_face.is_none()
                    && set.optional().is_empty() =>
            {
                match &set.size {
                    FilletSizeDef::Constant { radius } => Some((&set.edges, radius)),
                    _ => None,
                }
            }
            _ => None,
        };
        let form = FilletFormRef {
            body: &self.body,
            edges: plain.map(|(edges, _)| edges.as_slice()),
            radius: plain.map(|(_, radius)| radius),
            sets: plain.is_none().then_some(self.sets.as_slice()),
            rolling_ball_corners: self.rolling_ball_corners,
            setbacks: &self.setbacks,
            narrow_face_ride: self.narrow_face_ride,
        };
        form.serialize(serializer)
    }
}

impl<'de, P: Deserialize<'de>> Deserialize<'de> for FilletDef<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let form = FilletForm::<P>::deserialize(deserializer)?;
        let sets = match (form.edges, form.radius, form.sets) {
            (Some(edges), Some(radius), None) => {
                vec![FilletSetDef::new(edges, FilletSizeDef::Constant { radius })]
            }
            (None, None, Some(sets)) => sets,
            _ => {
                return Err(serde::de::Error::custom(
                    "a fillet has either `edges` and `radius` or `sets`",
                ));
            }
        };
        Ok(Self {
            body: form.body,
            sets,
            rolling_ball_corners: form.rolling_ball_corners,
            setbacks: form.setbacks,
            narrow_face_ride: form.narrow_face_ride,
        })
    }
}

impl<P> FilletDef<P> {
    pub const TYPE: &'static str = "fillet";
    pub const BASE_NAME: &'static str = "Fillet";

    /// One set of edges with a constant radius.
    pub fn constant(body: BodyUid, edges: Vec<EdgeName>, radius: P) -> Self {
        Self {
            body,
            sets: vec![FilletSetDef::new(edges, FilletSizeDef::Constant { radius })],
            rolling_ball_corners: true,
            setbacks: Vec::new(),
            narrow_face_ride: None,
        }
    }

    /// How it rounds two edges wider than a strip between them
    /// (mitcad#5622): the contact line where none is stored (a fillet
    /// saved before the choice).
    pub fn ride(&self) -> NarrowFaceRide {
        self.narrow_face_ride.unwrap_or(NarrowFaceRide::ContactLine)
    }

    /// Gives a fillet added or edited by a command without
    /// `narrow_face_ride` the middle line (mitcad#5622), or the contact
    /// line where the fillet it replaces (`before`, an edit's) had that
    /// asked for (the `.f3d` import's, which the panel does not show).
    /// Design files are read without it, so that their fillets keep the
    /// results they had until they are edited.
    pub(crate) fn settle_ride(&mut self, before: Option<NarrowFaceRide>) {
        if self.narrow_face_ride.is_none() {
            self.narrow_face_ride = Some(match before {
                Some(NarrowFaceRide::ContactLine) => NarrowFaceRide::ContactLine,
                _ => NarrowFaceRide::MiddleLine,
            });
        }
    }

    /// Gives the sets of a fillet edited by a command without
    /// `optional_edges` those of the sets of the fillet it replaces
    /// (`before`) that they share an edge with (mitcad#3375: the panel does
    /// not show them), but for edges a set names itself now; an empty list
    /// takes a set's away.
    pub(crate) fn settle_optional_edges<Q>(&mut self, before: Option<&FilletDef<Q>>) {
        let mut named: Vec<EdgeName> = self
            .sets
            .iter()
            .flat_map(|s| s.edges.iter().chain(s.optional()).cloned())
            .collect();
        for set in &mut self.sets {
            if set.optional_edges.is_some() {
                if set.optional().is_empty() {
                    set.optional_edges = None;
                }
                continue;
            }
            let mut kept: Vec<EdgeName> = Vec::new();
            for old in before.iter().flat_map(|b| &b.sets) {
                if !old.edges.iter().any(|e| set.edges.contains(e)) {
                    continue;
                }
                for edge in old.optional() {
                    if !named.contains(edge) {
                        named.push(edge.clone());
                        kept.push(edge.clone());
                    }
                }
            }
            if !kept.is_empty() {
                set.optional_edges = Some(kept);
            }
        }
    }

    /// Whether it sets corners back (mitcad#3952): setback corners, or a
    /// curvature continuous set (whose corners are G2 patches with either
    /// corner type).
    pub fn sets_corners_back(&self) -> bool {
        !self.rolling_ball_corners
            || self
                .sets
                .iter()
                .any(|s| s.continuity == Continuity::Curvature)
    }

    /// Slots: `radius` (`chord_length`, `start_radius`, `end_radius`,
    /// `mid[k].radius`, `distance1`, `distance2`, `tangency_weight`) for the
    /// first set, `sets[i].radius`, ... for the others, then
    /// `setbacks[i].distance` (mitcad#3952).
    // Written by hand: each set and size kind has slots of its own (above).
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<FilletDef<Q>, E> {
        let mut sets = Vec::with_capacity(self.sets.len());
        for (i, set) in self.sets.iter().enumerate() {
            let prefix = if i == 0 {
                String::new()
            } else {
                format!("sets[{i}].")
            };
            let mut slot = |name: &str, value: &P| f(&format!("{prefix}{name}"), value);
            let size = match &set.size {
                FilletSizeDef::Constant { radius } => FilletSizeDef::Constant {
                    radius: slot("radius", radius)?,
                },
                FilletSizeDef::ChordLength { length } => FilletSizeDef::ChordLength {
                    length: slot("chord_length", length)?,
                },
                FilletSizeDef::Variable {
                    start,
                    end,
                    start_vertex,
                    mid,
                    law,
                } => FilletSizeDef::Variable {
                    start: slot("start_radius", start)?,
                    end: slot("end_radius", end)?,
                    start_vertex: start_vertex.clone(),
                    law: *law,
                    mid: mid
                        .iter()
                        .enumerate()
                        .map(|(k, m)| {
                            Ok(MidRadius {
                                position: m.position,
                                radius: slot(&format!("mid[{k}].radius"), &m.radius)?,
                            })
                        })
                        .collect::<Result<_, E>>()?,
                },
                FilletSizeDef::Asymmetric {
                    distance1,
                    distance2,
                    flip,
                } => FilletSizeDef::Asymmetric {
                    distance1: slot("distance1", distance1)?,
                    distance2: slot("distance2", distance2)?,
                    flip: *flip,
                },
                FilletSizeDef::Spline {
                    start_vertex,
                    knots,
                    radii,
                } => FilletSizeDef::Spline {
                    start_vertex: start_vertex.clone(),
                    knots: knots.clone(),
                    radii: radii
                        .iter()
                        .enumerate()
                        .map(|(k, r)| slot(&format!("radii[{k}]"), r))
                        .collect::<Result<_, E>>()?,
                },
                FilletSizeDef::FullRound => FilletSizeDef::FullRound,
            };
            let tangency_weight = match &set.tangency_weight {
                Some(weight) => Some(slot("tangency_weight", weight)?),
                None => None,
            };
            sets.push(FilletSetDef {
                edges: set.edges.clone(),
                faces: set.faces.clone(),
                all_edges: set.all_edges,
                size,
                tangent_chain: set.tangent_chain,
                continuity: set.continuity,
                tangency_weight,
                section: set.section,
                reference_face: set.reference_face.clone(),
                optional_edges: set.optional_edges.clone(),
            });
        }
        Ok(FilletDef {
            body: self.body,
            sets,
            rolling_ball_corners: self.rolling_ball_corners,
            setbacks: map_setbacks(&self.setbacks, f)?,
            narrow_face_ride: self.narrow_face_ride,
        })
    }
}

impl FeatureInfo for FilletDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        for set in &self.sets {
            references.edges(&set.edges);
            references.edges(set.optional());
            add_faces(&mut references, &set.faces);
            add_faces(&mut references, &set.reference_face);
            if let Some(vertex) = set.size.start_vertex() {
                for face in vertex.faces() {
                    references.features.extend(face.features());
                }
            }
        }
        add_setback_references(&mut references, &self.setbacks);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        if self.sets.is_empty() {
            return Err("no edges selected".to_owned());
        }
        // Setback Corners (mitcad#3952): of setback or G2 corners only,
        // each vertex once.
        if !self.setbacks.is_empty() && !self.sets_corners_back() {
            return Err(
                "the fillet sets no corner back: listed setbacks need the Setback corner type or a \
                 curvature continuous (G2) set"
                    .to_owned(),
            );
        }
        check_setback_vertices(&self.setbacks)?;
        for (i, set) in self.sets.iter().enumerate() {
            let at = |e: String| {
                if self.sets.len() > 1 {
                    format!("sets[{i}]: {e}")
                } else {
                    e
                }
            };
            // (With those rounded only where the body has them,
            // mitcad#3375.)
            let named: Vec<EdgeName> = set.edges.iter().chain(set.optional()).cloned().collect();
            check_all_edges(set.all_edges, &named, &set.faces, self.sets.len()).map_err(at)?;
            if named.is_empty() && set.faces.is_empty() && !set.all_edges {
                return Err(at("no edges selected".to_owned()));
            }
            if matches!(set.size, FilletSizeDef::FullRound) {
                check_full_round(set).map_err(at)?;
            }
            if !named.is_empty() {
                ctx.edges(&named).map_err(at)?;
            }
            if !set.faces.is_empty() {
                check_faces(ctx, &set.faces, "faces").map_err(at)?;
            }
            for edge in &named {
                if self.sets[..i]
                    .iter()
                    .any(|s| s.edges.contains(edge) || s.optional().contains(edge))
                {
                    return Err(at(crate::notice::placed(
                        "an edge is in two edge sets",
                        crate::notice::NoticePlace::edge(edge.to_string()),
                        format!("edge {edge} is in two edge sets"),
                    )));
                }
            }
            if set.all_edges && set.size.start_vertex().is_some() {
                return Err(at(
                    "a set of every edge has no start vertex (it is no one chain)".to_owned(),
                ));
            }
            if let FilletSizeDef::Variable { mid, .. } = &set.size {
                if let Some(m) = mid.iter().find(|m| !(m.position > 0.0 && m.position < 1.0)) {
                    return Err(at(format!(
                        "a mid radius position must be between 0 and 1, got {}",
                        m.position
                    )));
                }
                if let Some(pair) = mid.windows(2).find(|p| p[1].position <= p[0].position) {
                    return Err(at(format!(
                        "the mid radius positions must increase, got {} after {}",
                        pair[1].position, pair[0].position
                    )));
                }
            }
            if let FilletSizeDef::Spline { knots, radii, .. } = &set.size {
                spline_degree(knots, radii.len()).map_err(at)?;
                if set.continuity == Continuity::Curvature {
                    return Err(at(
                        "a spline radius is not taken with curvature continuity".to_owned()
                    ));
                }
            }
            if !set.section.is_quintic() && set.continuity != Continuity::Curvature {
                return Err(at(
                    "a fillet's cross-section shape is taken only with curvature continuity"
                        .to_owned(),
                ));
            }
            if let Some(face) = &set.reference_face {
                if !matches!(set.size, FilletSizeDef::Asymmetric { .. }) {
                    return Err(at(
                        "a reference face is only for asymmetric fillets".to_owned()
                    ));
                }
                check_faces(ctx, std::slice::from_ref(face), "reference face").map_err(at)?;
            }
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let positive = |id: &ParamId, what: &str| {
            let v = value(*id);
            if v > 0.0 {
                Ok(())
            } else {
                Err(format!("fillet {what} must be greater than zero, got {v}"))
            }
        };
        for set in &self.sets {
            match &set.size {
                FilletSizeDef::Constant { radius } => positive(radius, "radius")?,
                FilletSizeDef::ChordLength { length } => positive(length, "chord length")?,
                FilletSizeDef::Variable {
                    start, end, mid, ..
                } => {
                    for m in mid {
                        positive(&m.radius, "mid radius")?;
                    }
                    check_variable_ends(value(*start), value(*end), mid.is_empty())?;
                }
                FilletSizeDef::Asymmetric {
                    distance1,
                    distance2,
                    ..
                } => {
                    positive(distance1, "distance")?;
                    positive(distance2, "distance")?;
                }
                FilletSizeDef::Spline { radii, .. } => {
                    for r in radii {
                        positive(r, "control radius")?;
                    }
                }
                // (Its radius follows from the faces.)
                FilletSizeDef::FullRound => {}
            }
            if let Some(weight) = set.tangency_weight {
                check_weight(value(weight))?;
            }
        }
        for setback in &self.setbacks {
            check_setback_distance(value(setback.distance))?;
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

/// The start and end radius of a variable set (mitcad#3798): either may be
/// zero, the rounding then narrowing to a point on the edge there, but not
/// negative, and not both zero without a mid radius (which is above zero),
/// as nothing would be rounded.
fn check_variable_ends(start: f64, end: f64, no_mid: bool) -> Result<(), String> {
    for (what, v) in [("start radius", start), ("end radius", end)] {
        if !v.is_finite() || v < 0.0 {
            return Err(format!(
                "a variable fillet's {what} must not be negative, got {v}"
            ));
        }
    }
    if start == 0.0 && end == 0.0 && no_mid {
        return Err(
            "a variable fillet with a start and end radius of zero needs a mid radius above zero"
                .to_owned(),
        );
    }
    Ok(())
}

/// A set of every edge (`all_edges`, mitcad#793) lists no edges or faces
/// and is the feature's only set (fillets and chamfers).
pub(super) fn check_all_edges(
    all_edges: bool,
    edges: &[EdgeName],
    faces: &[FaceName],
    sets: usize,
) -> Result<(), String> {
    if !all_edges {
        return Ok(());
    }
    if !edges.is_empty() || !faces.is_empty() {
        return Err("a set of every edge lists no edges or faces".to_owned());
    }
    if sets > 1 {
        return Err("a set of every edge is the only set".to_owned());
    }
    Ok(())
}

/// Every edge of a body as the kernel names them, for a set of every edge
/// (`all_edges`, mitcad#793): taken when the feature is computed, so that
/// the edges an edit upstream adds are in it.
pub(super) fn every_edge<K: Kernel>(kernel: &K, shape: &K::Shape) -> Result<Vec<EdgeName>, String> {
    let edges: Vec<EdgeName> = kernel
        .edges(shape)
        .map_err(kernel_error)?
        .into_iter()
        .filter_map(|e| e.name?.parse().ok())
        .collect();
    if edges.is_empty() {
        return Err("the body has no named edges".to_owned());
    }
    Ok(edges)
}

/// What a full round set (mitcad#2279) takes: the two edges (or tangent
/// chains) of the face it rounds away, picked as edges, tangent continuous.
/// Whether they are two chains of one face, and the radius, the geometry
/// kernel works out on the body.
fn check_full_round(set: &FilletSetDef) -> Result<(), String> {
    if let Some(face) = set.faces.first() {
        return Err(crate::notice::placed(
            "a full round takes the two edges of the face it rounds away, not the face: \
             pick the face's two edges",
            crate::notice::NoticePlace::face(face.to_string()),
            format!(
                "a full round takes the two edges of the face it rounds away, not face {face}: \
                 pick its two edges"
            ),
        ));
    }
    if set.all_edges {
        return Err(
            "a full round takes the two edges of the face it rounds away, not every edge \
             of the body"
                .to_owned(),
        );
    }
    if let [edge] = set.edges.as_slice() {
        return Err(crate::notice::placed(
            "a full round takes the two edges of the face it rounds away: pick the face's \
             edge on its other side too",
            crate::notice::NoticePlace::edge(edge.to_string()),
            format!(
                "a full round takes the two edges of the face it rounds away, only edge \
                 {edge} is picked: pick the face's edge on its other side too"
            ),
        ));
    }
    if set.continuity == Continuity::Curvature {
        return Err(
            "a full round is tangent continuous (G1): its cross-section is the circle that \
             touches the three faces"
                .to_owned(),
        );
    }
    Ok(())
}

fn check_weight(weight: f64) -> Result<(), String> {
    if (0.1..=2.0).contains(&weight) {
        Ok(())
    } else {
        Err(format!(
            "the fillet's tangency weight must be between 0.1 and 2, got {weight}"
        ))
    }
}

/// The sizes of a set, in millimetres.
enum Size {
    Constant(f64),
    ChordLength(f64),
    /// Start, end and the mid radii (position, radius).
    Variable(f64, f64, Vec<(f64, f64)>),
    Asymmetric(f64, f64),
    /// The control radii of a spline radius.
    Spline(Vec<f64>),
    /// The radius follows from the faces (the geometry kernel's).
    FullRound,
}

impl<K: Kernel> Evaluate<K> for FilletDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let (mut sizes, mut weights) = self.values(ctx)?;
        let shape = ctx.surface_body(self.body)?;
        // The names the kernel gets: a face or edge a sketch change renamed
        // is found again (mitcad#272); the definition keeps its names.
        let mut found = self.clone();
        for set in &mut found.sets {
            if set.all_edges {
                set.edges = every_edge(ctx.kernel, &shape)?;
                continue;
            }
            set.edges = ctx.require_edges(self.body, &shape, &set.edges)?;
            // Pieces of one edge found as that edge (mitcad#5129): once.
            let mut seen = std::collections::HashSet::new();
            set.edges.retain(|edge| seen.insert(edge.clone()));
            set.faces = require_faces(ctx, self.body, &shape, &set.faces)?;
            if let Some(face) = &set.reference_face {
                set.reference_face = Some(ctx.face_on(self.body, &shape, face)?);
            }
            if let Some(vertex) = set.size.start_vertex_mut() {
                *vertex = ctx.vertex_on(&shape, vertex)?;
            }
            // Those it rounds only where the body has them (mitcad#3375).
            set.take_optional(ctx.kernel, &shape);
        }
        // A set of optional edges alone, none of them on the body, rounds
        // nothing (mitcad#3375).
        for i in (0..found.sets.len()).rev() {
            if found.sets[i].edges.is_empty() && found.sets[i].faces.is_empty() {
                found.sets.remove(i);
                sizes.remove(i);
                weights.remove(i);
            }
        }
        if found.sets.is_empty() {
            return Err("no edges selected".to_owned());
        }
        // The setbacks asked for at listed corners (mitcad#3952).
        let setbacks = setbacks_on(ctx, &shape, &self.setbacks)?;
        // The picked edges where they were, for the timeline (mitcad#957).
        let inputs = super::inputs::picked_edges(
            ctx.kernel,
            &shape,
            found
                .sets
                .iter()
                .map(|set| (set.edges.as_slice(), set.faces.as_slice())),
        );
        // Corners of a sheet beside a bend (mitcad#1765) are rounded as
        // Corner Round rounds them, so that the body stays a sheet.
        if setbacks.is_empty()
            && let Some(edges) = found.sheet_corners(&sizes)
            && let Some(mut output) =
                crate::sheet::folded::dressup_corners(ctx, self.body, &shape, &edges)?
        {
            output.inputs = inputs;
            return Ok(output);
        }
        let uid = ctx.uid;
        let rounded = found.apply(ctx, uid, &shape, &sizes, &weights, &setbacks, true)?;
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, rounded)],
            inputs,
            ..FeatureOutput::default()
        })
    }
}

impl FilletDef {
    /// Rounds the sets' edges of `shape`, the new faces named after
    /// `feature` (the fillet's copies on a pattern's copies, mitcad#105,
    /// are named after the pattern).
    pub(crate) fn round<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        shape: &K::Shape,
    ) -> Result<K::Shape, String> {
        let (sizes, weights) = self.values(ctx)?;
        let setbacks = setbacks_on(ctx, shape, &self.setbacks)?;
        self.apply(ctx, feature, shape, &sizes, &weights, &setbacks, false)
    }

    /// The edges of a fillet of constant radii, each with its radius, as
    /// sheet corners take them (mitcad#1765); None for other fillets.
    fn sheet_corners(
        &self,
        sizes: &[Size],
    ) -> Option<Vec<(EdgeName, crate::sheet::folded::CornerSize)>> {
        let mut edges = Vec::new();
        for (set, size) in self.sets.iter().zip(sizes) {
            let Size::Constant(radius) = size else {
                return None;
            };
            if !set.faces.is_empty() || set.all_edges {
                return None;
            }
            edges.extend(
                set.edges
                    .iter()
                    .map(|e| (e.clone(), crate::sheet::folded::CornerSize::Round(*radius))),
            );
        }
        Some(edges)
    }

    /// The sets' sizes and tangency weights.
    fn values<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<(Vec<Size>, Vec<f64>), String> {
        let mut sizes = Vec::with_capacity(self.sets.len());
        let mut weights = Vec::with_capacity(self.sets.len());
        for set in &self.sets {
            sizes.push(match &set.size {
                FilletSizeDef::Constant { radius } => Size::Constant(ctx.positive(*radius)?),
                FilletSizeDef::ChordLength { length } => Size::ChordLength(ctx.positive(*length)?),
                FilletSizeDef::Variable {
                    start, end, mid, ..
                } => {
                    let mut radii = Vec::with_capacity(mid.len());
                    for m in mid {
                        radii.push((m.position, ctx.positive(m.radius)?));
                    }
                    // A zero end narrows the rounding to a point there
                    // (mitcad#3798).
                    let (start, end) = (ctx.param(*start)?, ctx.param(*end)?);
                    check_variable_ends(start, end, radii.is_empty())?;
                    Size::Variable(start, end, radii)
                }
                FilletSizeDef::Asymmetric {
                    distance1,
                    distance2,
                    ..
                } => Size::Asymmetric(ctx.positive(*distance1)?, ctx.positive(*distance2)?),
                FilletSizeDef::Spline { radii, .. } => Size::Spline(
                    radii
                        .iter()
                        .map(|r| ctx.positive(*r))
                        .collect::<Result<_, _>>()?,
                ),
                FilletSizeDef::FullRound => Size::FullRound,
            });
            weights.push(match set.tangency_weight {
                Some(id) => {
                    let weight = ctx.param(id)?;
                    check_weight(weight).map_err(|e| format!("{}: {e}", ctx.param_name(id)))?;
                    weight
                }
                None => 1.0,
            });
        }
        Ok((sizes, weights))
    }

    /// `setbacks`: those asked for at listed corners (mitcad#3952);
    /// `listing`: the corners it sets back are kept for the panel
    /// (`EvalContext::setback_corners`), also when the fillet then fails.
    #[allow(clippy::too_many_arguments)]
    fn apply<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        shape: &K::Shape,
        sizes: &[Size],
        weights: &[f64],
        setbacks: &[CornerSetback],
        listing: bool,
    ) -> Result<K::Shape, String> {
        let sets: Vec<FilletSet<'_>> = self
            .sets
            .iter()
            .zip(sizes.iter().zip(weights))
            .map(|(set, (size, weight))| FilletSet {
                edges: &set.edges,
                faces: &set.faces,
                size: match (size, &set.size) {
                    (Size::Constant(radius), _) => FilletSize::Constant { radius: *radius },
                    (Size::ChordLength(length), _) => FilletSize::ChordLength { length: *length },
                    (Size::Variable(start, end, mid), def) => FilletSize::Variable {
                        start: *start,
                        end: *end,
                        start_vertex: match def {
                            FilletSizeDef::Variable { start_vertex, .. } => start_vertex.as_ref(),
                            _ => None,
                        },
                        mid,
                        natural: matches!(
                            def,
                            FilletSizeDef::Variable {
                                law: VariableLaw::Natural,
                                ..
                            }
                        ),
                    },
                    (Size::Asymmetric(distance1, distance2), def) => FilletSize::Asymmetric {
                        distance1: *distance1,
                        distance2: *distance2,
                        reference: set.reference_face.as_ref(),
                        flip: matches!(def, FilletSizeDef::Asymmetric { flip: true, .. }),
                    },
                    (Size::Spline(radii), def) => FilletSize::Spline {
                        start_vertex: def.start_vertex(),
                        knots: match def {
                            FilletSizeDef::Spline { knots, .. } => knots,
                            _ => &[],
                        },
                        radii,
                    },
                    (Size::FullRound, _) => FilletSize::FullRound,
                },
                tangent_chain: set.tangent_chain,
                curvature: set.continuity == Continuity::Curvature,
                weight: *weight,
                two_span: set.continuity == Continuity::Curvature
                    && set.section == CurvatureSection::TwoSpan,
            })
            .collect();
        // The corners it sets back with their worked-out setbacks, which
        // the panel starts a listed corner's distance at (mitcad#3952);
        // none where the kernel cannot list them.
        if listing && self.sets_corners_back() {
            ctx.setback_corners = ctx
                .kernel
                .fillet_setback_corners(shape, &sets, self.rolling_ball_corners)
                .ok();
        }
        // (Two roundings wider than a strip: the contact line where it is
        // asked for or the fillet was saved before the choice, mitcad#5622.
        // In an importer's document, its join tolerance set, such a fillet
        // keeps a result whose edges end off their vertices, as the file's
        // bodies have them, and says so in its infos, mitcad#5974; a kernel
        // without it refuses them.)
        let imported = match self.ride() {
            NarrowFaceRide::ContactLine if ctx.join_tolerance().is_some() => {
                match ctx.kernel.fillet_as_imported(
                    feature,
                    shape,
                    &sets,
                    self.rolling_ball_corners,
                    setbacks,
                ) {
                    Err(KernelError::Unsupported(_)) => None,
                    result => Some(result),
                }
            }
            _ => None,
        };
        let rounded = if let Some(result) = imported {
            result
        } else if self.ride() == NarrowFaceRide::ContactLine {
            ctx.kernel.fillet_on_contact_lines(
                feature,
                shape,
                &sets,
                self.rolling_ball_corners,
                setbacks,
            )
        } else if setbacks.is_empty() {
            ctx.kernel
                .fillet(feature, shape, &sets, self.rolling_ball_corners)
        } else {
            ctx.kernel.fillet_with_setbacks(
                feature,
                shape,
                &sets,
                self.rolling_ball_corners,
                setbacks,
            )
        }
        .map_err(kernel_error)?;
        ctx.warn_notes(&rounded);
        Ok(rounded)
    }
}

/// The geometry's refusal of a fillet wider than the face beside its edge
/// (`cutouts.cpp`'s narrow reach, with the `fillet failed; ` that
/// `dressup.cpp` puts before it), listed here as whole messages so that each
/// is a template of the model's messages, as Offset Face's
/// [`super::offset_face::GEOMETRY_REFUSALS`] (mitcad#5729). The geometry is
/// C++, whose texts the template list is not made from; without these a
/// person reading another language saw this refusal in English
/// (mitcad#5921: a rounding along an edge whose face beside it narrows to a
/// point against an earlier rounding). A test checks that the geometry
/// still says them.
pub const GEOMETRY_REFUSALS: [&str; 4] = [
    "fillet failed; the fillet is wider than the face beside its edge and would take that face away, but cannot meet the face beyond it",
    "fillet failed; the fillet is wider than the face beside its edge and would take that face away, but cannot meet the faces beyond it",
    "the fillet is wider than the face beside its edge and would take that face away, but cannot meet the face beyond it",
    "the fillet is wider than the face beside its edge and would take that face away, but cannot meet the faces beyond it",
];

/// What the geometry notes about a fillet it built, as whole messages, so
/// that each is a template of the model's messages as
/// [`super::shell::GEOMETRY_NOTES`] are (mitcad#6141): `dressup.cpp`'s own
/// notes, then what `dressup_check.cpp` finds wrong with the result, each
/// finding without its full stop ([`DRESSUP_FINDINGS`] puts them together).
/// The chamfer's are [`super::chamfer::GEOMETRY_NOTES`]. A test checks that
/// the geometry still says each of them.
pub const GEOMETRY_NOTES: [&str; 16] = [
    "the fillet is built 0.1 % smaller than asked and leaves a sliver of a face it should take away: at its exact size the geometry kernel cannot build it",
    "the fillet leaves a small piece of a face it takes away, which could not be removed: check the result",
    "the fillet leaves {plural_count} small pieces of a face it takes away, which could not be removed: check the result",
    "The fillet reaches {reach} mm out of the body, where a fillet of convex edges only takes material away: it folds back on itself or ends in a spike there",
    "A face of the fillet reaches {reach} mm out of the body, where a fillet of convex edges only takes material away: it folds back on itself or ends in a spike there",
    "The corner of the fillet reaches {reach} mm out of the body, where a fillet of convex edges only takes material away: it folds back on itself or ends in a spike there",
    "The fillet reaches {reach} mm into the body, where a fillet of concave edges only adds material: it folds back on itself or ends in a spike there",
    "A face of the fillet reaches {reach} mm into the body, where a fillet of concave edges only adds material: it folds back on itself or ends in a spike there",
    "The corner of the fillet reaches {reach} mm into the body, where a fillet of concave edges only adds material: it folds back on itself or ends in a spike there",
    "The fillet hangs {reach} mm past the edge of the face beside it, where a fillet of concave edges only fills the corner between its faces",
    "A face of the fillet hangs {reach} mm past the edge of the face beside it, where a fillet of concave edges only fills the corner between its faces",
    "The corner of the fillet hangs {reach} mm past the edge of the face beside it, where a fillet of concave edges only fills the corner between its faces",
    "A face beside the fillet is turned over on its surface (it faces into the body), where the fillet hangs out past it",
    "The fillet runs onto a face beside it and leaves an edge there, {angle} degrees between the faces",
    "The fillet cuts a face it runs over down to a sliver: it leaves a notch there",
    "The fillet cuts a face it runs over down to a sliver: it leaves a notch there (and {more} more)",
];

/// What the geometry tells of a fillet it built that is no warning, as whole
/// messages as [`GEOMETRY_NOTES`] are (mitcad#6153): the information of its
/// details (`Shape::add_info`) and what its panel points out while it is
/// open (`Shape::add_remark`), of `dressup.cpp`, `g2_corner.cpp` and
/// `face_join.cpp`. The last is any operation's that joins the faces of one
/// surface, the chamfer's too; it is shown without the names, a form the
/// template list has beside it. The chamfer's own are
/// [`super::chamfer::GEOMETRY_INFOS`]. A test checks that the geometry still
/// says each of them.
pub const GEOMETRY_INFOS: [&str; 7] = [
    "the fillet is built 0.1 % smaller than asked: at its exact size it takes a face away, which the geometry kernel cannot build",
    "The fillet's tangent chain stops where other sharp edges meet: an edge that continues it is left sharp.",
    "The fillet's tangent chain stops where other sharp edges meet: {plural_count} edges that continue it are left sharp.",
    "where a tangent continuous rounding meets a curvature continuous corner, the corner is tangent continuous (G1) to it, curvature continuous (G2) elsewhere",
    "the rounding is kept as the bodies stored in the imported file have it, although its edges end up to {reach} mm away from where they meet",
    "the rounding is kept as the bodies stored in the imported file have it, although it does not close cleanly",
    "the faces {names} lie on one surface but stay apart: joined, the body would not be valid",
];

/// How `dressup_check.cpp` puts what it found wrong with a fillet or a
/// chamfer into one note (mitcad#6141): a finding with how many more places
/// have it, then one to three findings and the advice. Each value is a
/// message of its own ([`GEOMETRY_NOTES`],
/// [`super::chamfer::GEOMETRY_NOTES`]), translated in turn.
pub const DRESSUP_FINDINGS: [&str; 9] = [
    "{finding} (and on 1 more face)",
    "{finding} (and on {plural_count} more faces)",
    "{finding} (and 1 more face)",
    "{finding} (and {plural_count} more faces)",
    "{finding} (and 1 more edge)",
    "{finding} (and {plural_count} more edges)",
    "{finding}. Check the result.",
    "{first}. {second}. Check the result.",
    "{first}. {second}. {third}. Check the result.",
];

#[cfg(test)]
mod tests {
    use crate::features::{FeatureDef, ValueInput};

    /// Each refusal listed is still the geometry's (mitcad#5921): the
    /// `fillet failed; ` of `dressup.cpp`, and the narrow reach's words of
    /// `cutouts.cpp` (its role and its "face" or "faces" put in between).
    #[test]
    fn the_listed_refusals_are_the_geometrys() {
        let dressup = include_str!("../../../../geometry/src/dressup.cpp");
        let cutouts = include_str!("../../../../geometry/src/cutouts.cpp");
        let wider = " is wider than the face beside its edge and would take that face away, but cannot meet the ";
        assert!(
            dressup.contains("\"fillet failed; \""),
            "dressup.cpp no longer says \"fillet failed; \""
        );
        assert!(
            cutouts.contains(&format!("\"{wider}\"")),
            "cutouts.cpp no longer says \"{wider}\""
        );
        assert!(
            cutouts.contains("\" beyond it\""),
            "cutouts.cpp no longer says \" beyond it\""
        );
        for refusal in super::GEOMETRY_REFUSALS {
            let words = refusal.strip_prefix("fillet failed; ").unwrap_or(refusal);
            let rest = words
                .strip_prefix("the fillet")
                .and_then(|w| w.strip_prefix(wider));
            assert!(
                matches!(rest, Some("face beyond it" | "faces beyond it")),
                "\"{refusal}\" is not the geometry's narrow reach"
            );
        }
    }

    /// Each note listed is still the geometry's (mitcad#6141).
    #[test]
    fn the_listed_notes_are_the_geometrys() {
        crate::test_support::assert_geometry_words(
            &[
                include_str!("../../../../geometry/src/dressup.cpp"),
                include_str!("../../../../geometry/src/dressup_check.cpp"),
            ]
            .concat(),
            &super::GEOMETRY_NOTES,
            &[
                &[
                    "the ",
                    "fillet",
                    " is built 0.1 % smaller than asked and leaves a sliver of a face it should take away: at its exact size the geometry kernel cannot build it",
                ],
                &[
                    "the ",
                    "fillet",
                    " leaves ",
                    "a small piece",
                    " of a face it takes away, which could not be removed: check the result",
                ],
                &[
                    "the ",
                    "fillet",
                    " leaves ",
                    "{plural_count}",
                    " small pieces",
                    " of a face it takes away, which could not be removed: check the result",
                ],
                &[
                    "The ",
                    "fillet",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "out of the body, where a ",
                    "fillet",
                    " of convex edges only takes material away",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "A face of the ",
                    "fillet",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "out of the body, where a ",
                    "fillet",
                    " of convex edges only takes material away",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "The corner of the ",
                    "fillet",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "out of the body, where a ",
                    "fillet",
                    " of convex edges only takes material away",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "The ",
                    "fillet",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "into the body, where a ",
                    "fillet",
                    " of concave edges only adds material",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "A face of the ",
                    "fillet",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "into the body, where a ",
                    "fillet",
                    " of concave edges only adds material",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "The corner of the ",
                    "fillet",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "into the body, where a ",
                    "fillet",
                    " of concave edges only adds material",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "The ",
                    "fillet",
                    " hangs ",
                    "{reach}",
                    " mm past the edge of the face beside it, where a ",
                    "fillet",
                    " of concave edges only fills the corner between its faces",
                ],
                &[
                    "A face of the ",
                    "fillet",
                    " hangs ",
                    "{reach}",
                    " mm past the edge of the face beside it, where a ",
                    "fillet",
                    " of concave edges only fills the corner between its faces",
                ],
                &[
                    "The corner of the ",
                    "fillet",
                    " hangs ",
                    "{reach}",
                    " mm past the edge of the face beside it, where a ",
                    "fillet",
                    " of concave edges only fills the corner between its faces",
                ],
                &[
                    "A face beside the ",
                    "fillet",
                    " is turned over on its surface (it faces into the body), where the ",
                    "fillet",
                    " hangs out past it",
                ],
                &[
                    "The ",
                    "fillet",
                    " runs onto a face beside it and leaves an edge there, ",
                    "{angle}",
                    " degrees between the faces",
                ],
                &[
                    "The ",
                    "fillet",
                    " cuts a face it runs over down to a sliver: it leaves a notch there",
                ],
                &[
                    "The ",
                    "fillet",
                    " cuts a face it runs over down to a sliver: it leaves a notch there",
                    " (and ",
                    "{more}",
                    " more)",
                ],
            ],
            &["{plural_count}", "fillet", "{reach}", "{angle}", "{more}"],
        );
    }

    /// Each information and remark listed is still the geometry's
    /// (mitcad#6153).
    #[test]
    fn the_listed_infos_are_the_geometrys() {
        crate::test_support::assert_geometry_words(
            &[
                include_str!("../../../../geometry/src/dressup.cpp"),
                include_str!("../../../../geometry/src/g2_corner.cpp"),
                include_str!("../../../../geometry/src/face_join.cpp"),
            ]
            .concat(),
            &super::GEOMETRY_INFOS,
            &[
                &[
                    "the ",
                    "fillet",
                    " is built 0.1 % smaller than asked: at its exact size it takes a face away, which the geometry kernel cannot build",
                ],
                &[
                    "The ",
                    "fillet",
                    "'s tangent chain stops where other sharp edges meet: ",
                    "an edge that continues it is",
                    " left sharp.",
                ],
                &[
                    "The ",
                    "fillet",
                    "'s tangent chain stops where other sharp edges meet: ",
                    "{plural_count}",
                    " edges that continue it are",
                    " left sharp.",
                ],
                &[
                    "where a tangent continuous rounding meets a curvature continuous corner, the corner is tangent continuous (G1) to it, curvature continuous (G2) elsewhere",
                ],
                &[
                    "the rounding is kept as the bodies stored in the imported file have it, although its edges end up to ",
                    "{reach}",
                    " mm away from where they meet",
                ],
                &[
                    "the rounding is kept as the bodies stored in the imported file have it, although it does not close cleanly",
                ],
                &[
                    "the faces ",
                    "{names}",
                    " lie on one surface but stay apart: joined, the body would not be valid",
                ],
            ],
            &["{plural_count}", "fillet", "{reach}", "{names}"],
        );
    }

    /// The findings' counts and their joining are still the geometry's
    /// (mitcad#6141).
    #[test]
    fn the_findings_are_put_together_as_the_geometry_does() {
        crate::test_support::assert_geometry_words(
            include_str!("../../../../geometry/src/dressup_check.cpp"),
            &super::DRESSUP_FINDINGS,
            &[
                &["{finding}", " (and on ", "1", " more ", "face", ")"],
                &[
                    "{finding}",
                    " (and on ",
                    "{plural_count}",
                    " more ",
                    "faces",
                    ")",
                ],
                &["{finding}", " (and ", "1", " more ", "face", ")"],
                &[
                    "{finding}",
                    " (and ",
                    "{plural_count}",
                    " more ",
                    "faces",
                    ")",
                ],
                &["{finding}", " (and ", "1", " more ", "edge", ")"],
                &[
                    "{finding}",
                    " (and ",
                    "{plural_count}",
                    " more ",
                    "edges",
                    ")",
                ],
                &["{finding}", ".", " Check the result."],
                &["{first}", ".", " ", "{second}", ".", " Check the result."],
                &[
                    "{first}",
                    ".",
                    " ",
                    "{second}",
                    ".",
                    " ",
                    "{third}",
                    ".",
                    " Check the result.",
                ],
            ],
            &[
                "{finding}",
                "{first}",
                "{second}",
                "{third}",
                "{plural_count}",
                "1",
            ],
        );
    }

    fn parse(json: &str) -> Result<FeatureDef<ValueInput>, String> {
        serde_json::from_str(json).map_err(|e| e.to_string())
    }

    #[test]
    fn one_plain_set_keeps_the_short_form() {
        let short = r#"{"type":"fillet","body":"F2.b0","edges":["E{F2:a|F2:b}"],"radius":2.0}"#;
        let def = parse(short).unwrap();
        assert_eq!(serde_json::to_string(&def).unwrap(), short);
        let FeatureDef::Fillet(fillet) = &def else {
            panic!("a fillet");
        };
        assert_eq!(fillet.sets.len(), 1);
        assert!(fillet.sets[0].tangent_chain && fillet.rolling_ball_corners);

        // The same set written out in full reads the same.
        let full = parse(
            r#"{"type":"fillet","body":"F2.b0","sets":[{"edges":["E{F2:a|F2:b}"],
                "size":{"type":"constant","radius":2.0}}]}"#,
        )
        .unwrap();
        assert_eq!(full, def);
    }

    #[test]
    fn sets_with_options_round_trip_and_name_their_slots() {
        let json = r#"{"type":"fillet","body":"F2.b0","sets":[
            {"edges":["E{F2:a|F2:b}"],"size":{"type":"constant","radius":5.0},"tangent_chain":false},
            {"faces":["F2:c"],"size":{"type":"chord_length","length":"d7"}},
            {"edges":["E{F2:a|F2:d}"],"size":{"type":"variable","start":2.0,"end":4.0,
             "start_vertex":"V{F2:a|F2:b|F2:d}","mid":[{"position":0.25,"radius":3.0},
             {"position":0.5,"radius":"d8"}]},"continuity":"curvature","tangency_weight":1.5},
            {"edges":["E{F2:b|F2:d}"],"size":{"type":"asymmetric","distance1":2.0,"distance2":3.0,
             "flip":true},"reference_face":"F2:b"}],
            "rolling_ball_corners":false}"#;
        let def = parse(json).unwrap();
        let again = parse(&serde_json::to_string(&def).unwrap()).unwrap();
        assert_eq!(again, def);
        let mut slots = Vec::new();
        def.map_params(&mut |slot, _| {
            slots.push(slot.to_owned());
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(
            slots,
            [
                "radius",
                "sets[1].chord_length",
                "sets[2].start_radius",
                "sets[2].end_radius",
                "sets[2].mid[0].radius",
                "sets[2].mid[1].radius",
                "sets[2].tangency_weight",
                "sets[3].distance1",
                "sets[3].distance2"
            ]
        );
        // The weight is unitless, the mid radii lengths.
        use crate::parameters::slot_unit;
        assert!(slot_unit("sets[2].tangency_weight").is_unitless());
        assert!(!slot_unit("sets[2].mid[0].radius").is_unitless());
        // A plain set with a weight or a reference face keeps the general form.
        let weighted = parse(
            r#"{"type":"fillet","body":"F2.b0","sets":[{"edges":["E{F2:a|F2:b}"],
                "size":{"type":"constant","radius":2.0},"tangency_weight":1.0}]}"#,
        )
        .unwrap();
        assert!(
            serde_json::to_string(&weighted)
                .unwrap()
                .contains("\"sets\"")
        );
    }

    #[test]
    fn a_variable_law_round_trips_and_is_left_out_when_level() {
        // mitcad#3687: the natural law is written; the level one, the
        // default, is not, so designs saved before the choice read alike.
        let natural = r#"{"type":"fillet","body":"F2.b0","sets":[{"edges":["E{F2:a|F2:b}"],"size":{"type":"variable","start":5.0,"end":10.0,"mid":[{"position":0.25,"radius":6.0}],"law":"natural"}}]}"#;
        let def = parse(natural).unwrap();
        let FeatureDef::Fillet(fillet) = &def else {
            panic!("a fillet");
        };
        assert!(matches!(
            fillet.sets[0].size,
            super::FilletSizeDef::Variable {
                law: super::VariableLaw::Natural,
                ..
            }
        ));
        assert_eq!(serde_json::to_string(&def).unwrap(), natural);
        let level = natural.replace(r#","law":"natural""#, "");
        let def = parse(&level).unwrap();
        assert_eq!(serde_json::to_string(&def).unwrap(), level);
        let given = parse(&natural.replace("natural", "level")).unwrap();
        assert_eq!(given, def);
        assert!(parse(&natural.replace("natural", "straight")).is_err());
    }

    #[test]
    fn a_curvature_section_round_trips_and_is_left_out_when_quintic() {
        // mitcad#3878: two quartic spans are written; the quintic, the
        // default, is not, so designs saved before the choice read alike.
        let two_span = r#"{"type":"fillet","body":"F2.b0","sets":[{"edges":["E{F2:a|F2:b}"],"size":{"type":"constant","radius":3.0},"continuity":"curvature","tangency_weight":1.0,"section":"two_span"}]}"#;
        let def = parse(two_span).unwrap();
        let FeatureDef::Fillet(fillet) = &def else {
            panic!("a fillet");
        };
        assert_eq!(fillet.sets[0].section, super::CurvatureSection::TwoSpan);
        assert_eq!(serde_json::to_string(&def).unwrap(), two_span);
        let quintic = two_span.replace(r#","section":"two_span""#, "");
        let def = parse(&quintic).unwrap();
        assert_eq!(serde_json::to_string(&def).unwrap(), quintic);
        let given = parse(&two_span.replace("two_span", "quintic")).unwrap();
        assert_eq!(given, def);
        assert!(parse(&two_span.replace("two_span", "cubic")).is_err());
    }

    #[test]
    fn spline_radii_round_trip_name_their_slots_and_check_their_knots() {
        let json = r#"{"type":"fillet","body":"F2.b0","sets":[
            {"edges":["E{F2:a|F2:b}"],"size":{"type":"spline","start_vertex":"V{F2:a|F2:b|F2:d}",
             "knots":[0.0,0.0,0.0,0.5,1.0,1.0,1.0],"radii":[2.0,4.0,"d7",3.0]},"tangent_chain":false}]}"#;
        let def = parse(json).unwrap();
        let again = parse(&serde_json::to_string(&def).unwrap()).unwrap();
        assert_eq!(again, def);
        let mut slots = Vec::new();
        def.map_params(&mut |slot, _| {
            slots.push(slot.to_owned());
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(slots, ["radii[0]", "radii[1]", "radii[2]", "radii[3]"]);
        assert!(!crate::parameters::slot_unit("sets[1].radii[0]").is_unitless());
        let FeatureDef::Fillet(fillet) = &def else {
            panic!("a fillet");
        };
        assert_eq!(
            fillet.sets[0].size.start_vertex().map(ToString::to_string),
            Some("V{F2:a|F2:b|F2:d}".to_owned())
        );

        use super::spline_degree;
        assert_eq!(
            spline_degree(&[0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0], 4),
            Ok(2)
        );
        assert_eq!(spline_degree(&[0.0, 0.0, 1.0, 1.0], 2), Ok(1));
        assert_eq!(
            spline_degree(&[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0], 4),
            Ok(3)
        );
        for (knots, radii, expected) in [
            (&[0.0, 0.0, 1.0][..], 2, "degree 1 to 3"),
            (
                &[0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0][..],
                5,
                "degree 1 to 3",
            ),
            (&[0.0, 0.0, 1.0, 1.0][..], 1, "2 to 100 control radii"),
            (&[0.0, 0.0, 0.6, 0.5, 1.0, 1.0][..], 4, "must rise"),
            (&[0.0, 0.1, 0.5, 1.0, 1.0][..], 3, "from 0 to 1"),
            (
                &[0.0, 0.0, 0.5, 0.5, 1.0, 1.0][..],
                4,
                "repeated at most 1 times",
            ),
        ] {
            let error = spline_degree(knots, radii).unwrap_err();
            assert!(error.contains(expected), "{knots:?}: {error}");
        }
    }

    #[test]
    fn setbacks_round_trip_name_their_slots_and_are_checked() {
        // mitcad#3952: rows of a vertex and a distance; the distance a slot
        // of its own (a length), the list left out when empty.
        let json = r#"{"type":"fillet","body":"F2.b0","sets":[{"faces":["F2:a"],"size":{"type":"constant","radius":3.0}}],"rolling_ball_corners":false,"setbacks":[{"vertex":"V{F2:a|F2:b|F2:d}","distance":8.0},{"vertex":"V{F2:a|F2:c|F2:d}","distance":"sb + 1 mm"}]}"#;
        let def = parse(json).unwrap();
        let written = serde_json::to_string(&def).unwrap();
        assert_eq!(parse(&written).unwrap(), def);
        assert!(
            written.contains(
                r#""setbacks":[{"vertex":"V{F2:a|F2:b|F2:d}","distance":8.0},{"vertex":"V{F2:a|F2:c|F2:d}","distance":"sb + 1 mm"}]"#
            ),
            "{written}"
        );
        let mut slots = Vec::new();
        def.map_params(&mut |slot, _| {
            slots.push(slot.to_owned());
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(
            slots,
            ["radius", "setbacks[0].distance", "setbacks[1].distance"]
        );
        assert!(!crate::parameters::slot_unit("setbacks[0].distance").is_unitless());
        let plain = r#"{"type":"fillet","body":"F2.b0","edges":["E{F2:a|F2:b}"],"radius":2.0}"#;
        assert!(
            !serde_json::to_string(&parse(plain).unwrap())
                .unwrap()
                .contains("setbacks")
        );
        // Exactly the two fields.
        for extra in [
            r#"{"vertex":"V{F2:a|F2:b|F2:d}","distance":8.0,"edge":"E{F2:a|F2:b}"}"#,
            r#"{"vertex":"V{F2:a|F2:b|F2:d}"}"#,
            r#"{"distance":8.0}"#,
            r#"{"vertex":"E{F2:a|F2:b}","distance":8.0}"#,
        ] {
            let bad = json.replace(r#"{"vertex":"V{F2:a|F2:b|F2:d}","distance":8.0}"#, extra);
            assert!(parse(&bad).is_err(), "{extra}");
        }

        // A corner listed twice, a distance that is no length above zero:
        // refused in words; setback corners or a G2 set set corners back.
        let FeatureDef::Fillet(fillet) = parse(json).unwrap() else {
            panic!("a fillet");
        };
        assert!(super::check_setback_vertices(&fillet.setbacks).is_ok());
        let mut twice = fillet.clone();
        twice.setbacks[1].vertex = twice.setbacks[0].vertex.clone();
        let error = super::check_setback_vertices(&twice.setbacks).unwrap_err();
        assert!(error.contains("listed twice"), "{error}");
        assert!(fillet.sets_corners_back());
        let mut rolling = fillet.clone();
        rolling.rolling_ball_corners = true;
        assert!(!rolling.sets_corners_back());
        rolling.sets[0].continuity = super::Continuity::Curvature;
        assert!(rolling.sets_corners_back());
        assert!(super::check_setback_distance(4.5).is_ok());
        for distance in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let error = super::check_setback_distance(distance).unwrap_err();
            assert!(error.contains("greater than zero"), "{distance}: {error}");
        }
    }

    #[test]
    fn malformed_fillets_are_rejected() {
        for (json, expected) in [
            (
                r#"{"type":"fillet","body":"F2.b0","edges":["E{F2:a|F2:b}"]}"#,
                "either `edges` and `radius` or `sets`",
            ),
            (
                r#"{"type":"fillet","body":"F2.b0","edges":[],"radius":1,"sets":[]}"#,
                "either `edges` and `radius` or `sets`",
            ),
            (
                r#"{"type":"fillet","body":"F2.b0","sets":[{"edges":[],"size":{"type":"round"}}]}"#,
                "unknown variant `round`",
            ),
        ] {
            let error = parse(json).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn the_narrow_face_ride_round_trips_and_settles() {
        // mitcad#5622: a fillet saved without the field keeps the contact
        // line and writes nothing; one with it writes it, in either form.
        use super::NarrowFaceRide;
        let saved = r#"{"type":"fillet","body":"F2.b0","edges":["E{F2:a|F2:b}"],"radius":2.0}"#;
        let def = parse(saved).unwrap();
        let FeatureDef::Fillet(fillet) = &def else {
            panic!("a fillet");
        };
        assert_eq!(fillet.narrow_face_ride, None);
        assert_eq!(fillet.ride(), NarrowFaceRide::ContactLine);
        assert_eq!(serde_json::to_string(&def).unwrap(), saved);
        for (json, ride) in [
            (
                r#"{"type":"fillet","body":"F2.b0","edges":["E{F2:a|F2:b}"],"radius":2.0,"narrow_face_ride":"middle_line"}"#,
                NarrowFaceRide::MiddleLine,
            ),
            (
                r#"{"type":"fillet","body":"F2.b0","sets":[{"edges":["E{F2:a|F2:b}"],"size":{"type":"constant","radius":2.0},"tangent_chain":false}],"narrow_face_ride":"contact_line"}"#,
                NarrowFaceRide::ContactLine,
            ),
        ] {
            let def = parse(json).unwrap();
            let FeatureDef::Fillet(fillet) = &def else {
                panic!("a fillet");
            };
            assert_eq!(fillet.narrow_face_ride, Some(ride));
            assert_eq!(fillet.ride(), ride);
            assert_eq!(serde_json::to_string(&def).unwrap(), json);
        }
        assert!(
            parse(r#"{"type":"fillet","body":"F2.b0","edges":[],"radius":1,"narrow_face_ride":"lopsided"}"#)
                .unwrap_err()
                .contains("unknown variant")
        );
        // Added or edited without it: the middle line, or the contact line
        // the edited fillet asked for; a ride given stays.
        let FeatureDef::Fillet(mut fillet) = parse(saved).unwrap() else {
            panic!("a fillet");
        };
        let unsettled = fillet.clone();
        fillet.settle_ride(None);
        assert_eq!(fillet.narrow_face_ride, Some(NarrowFaceRide::MiddleLine));
        let mut edited = unsettled.clone();
        edited.settle_ride(Some(NarrowFaceRide::ContactLine));
        assert_eq!(edited.narrow_face_ride, Some(NarrowFaceRide::ContactLine));
        let mut edited = unsettled.clone();
        edited.settle_ride(Some(NarrowFaceRide::MiddleLine));
        assert_eq!(edited.narrow_face_ride, Some(NarrowFaceRide::MiddleLine));
        let mut given = unsettled;
        given.narrow_face_ride = Some(NarrowFaceRide::MiddleLine);
        given.settle_ride(Some(NarrowFaceRide::ContactLine));
        assert_eq!(given.narrow_face_ride, Some(NarrowFaceRide::MiddleLine));
    }
}
