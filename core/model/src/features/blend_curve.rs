// SPDX-License-Identifier: MIT
//! Blend Curve (mitcad#3116, GitHub mitcad/Mitcad#1078): a 3D curve that
//! joins an end of one sketch curve to an end of another, Tangent (G1) or
//! Curvature (G2) continuous at each end, each end with its own choice.
//! The two curves may be in different sketches, planar or 3D, and skew in
//! space. The curve is made again from the sketches on each recompute, so
//! it follows a source curve that moves.
//!
//! The construction is the Sketch tab's Blend Curve's (`sketch::blend`,
//! mitcad#2107) in space: one Bézier span, of degree 3 when both ends are
//! Tangent, else of degree 5, its legs a fraction of the distance between
//! the ends ([`blend_control_space`]). An end of a planar sketch's curve
//! is found as the sketch's blend finds it ([`curve_end`]) and taken into
//! space by the sketch's frame; an end of a 3D sketch's curve from the
//! curve's derivatives at its end ([`space_end`]).
//!
//! The curve is the feature's [`Extras::curve`], one piece
//! `F5:curve1`, as a Helix Curve's is: a path for the features after it
//! (`{"feature": "F5"}`), a loft rail, and taken by Project and Intersect.
//!
//! An end may also be an end of a model edge (mitcad#3118, GitHub
//! mitcad/Mitcad#1087): a straight or curved edge of a solid or a surface
//! body, by its topological name, in a placed component too (`links`, as an
//! Isoparametric Curve's face). Its point, direction and curvature come
//! from the edge's curve at that end ([`space_end`]) each time the body is
//! recomputed, so the blend stays on the edge's end and tangent to it when
//! a dimension of the body changes.
//!
//! An end may also be an end of a free edge of a surface body (mitcad#4096,
//! GitHub mitcad/Mitcad#1389): an edge of one face only, which has no name
//! of its own, picked by its opening and a point on it as a Composite
//! Curve's free edge is (`{"body", "free_edges": {"opening", "at"}}`,
//! [`EndCurve::FreeEdge`]). The edge is found again on each recompute, the
//! one of its opening nearest the point, so the blend follows the surface
//! when it changes.
//!
//! An end may also be an end of a curve feature's curve (mitcad#4332): a
//! Helix Curve, an Intersection Curve, a 3D Equation Curve, a Composite
//! Curve, another Blend Curve or any feature that makes a curve, picked
//! whole as a path picks it (`{"feature": "F5"}`, [`EndCurve::Feature`]).
//! Its start is the free end of its first piece, its end the free end of
//! its last ([`feature_end`]): a Helix Curve with Growth or an Intersection
//! Curve has several pieces. The curve is read again on each recompute, so
//! the blend follows the feature when its values change. Of a curve in
//! several runs apart (mitcad#8128, a plane lengthwise through a tube) an
//! end may be either end of any open run, by the `run` beside its `end`
//! ([`CurveRunRef`]).

use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::curve_runs::{CurveRunRef, RunAt};
use super::geom_ref::{GeomRef, Resolver, Want};
use super::sheet_edges::OpeningEdgesRef;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureDef, FeatureInfo,
    FeatureOutput, References,
};
use crate::datum::Vec3;
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::{Curve3, Kernel};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::sketch::blend::{Continuity, SpaceEnd, blend_control_space, curve_end};
use crate::sweeps::PathCurve;
use crate::topo::{EdgeName, TopoName};
use mitcad_vec3::{add, distance, dot, scale, sub, unit};

/// Which end of a curve a blend starts from, in the curve's own direction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveEnd {
    Start,
    #[default]
    End,
}

/// What an end of the blend is on: a reference (one curve of a sketch, one
/// named edge of a body), one free edge of a surface body (mitcad#4096),
/// or the curve of a curve feature (mitcad#4332).
#[derive(Debug, Clone, PartialEq)]
pub enum EndCurve {
    Ref(GeomRef),
    /// `{"body": "F2.b0", "free_edges": {"opening": {...}, "at": [[x, y,
    /// z]]}}`: the free edge of the opening nearest the point (in the
    /// coordinates of the body's component), as a Composite Curve's
    /// `free_edges` pick.
    FreeEdge {
        body: BodyUid,
        free_edges: OpeningEdgesRef,
    },
    /// `{"feature": "F5"}`: the whole curve of a feature that makes one (a
    /// Helix Curve, an Intersection Curve, ...), as a path names it.
    Feature(FeatureUid),
}

impl From<GeomRef> for EndCurve {
    fn from(reference: GeomRef) -> Self {
        Self::Ref(reference)
    }
}

impl EndCurve {
    fn add_to(&self, references: &mut References) {
        match self {
            Self::Ref(reference) => reference.add_to(references),
            Self::FreeEdge { body, free_edges } => {
                references.body(*body);
                super::sheet_edges::add_references(references, std::slice::from_ref(free_edges));
            }
            // The blend follows the feature as a path's curve does.
            Self::Feature(feature) => {
                references.features.insert(*feature);
            }
        }
    }

    /// The body of an edge end (named or free); None for a sketch curve or
    /// a curve feature.
    fn edge_body(&self) -> Option<BodyUid> {
        match self {
            Self::Ref(GeomRef::Edge { body, .. }) | Self::FreeEdge { body, .. } => Some(*body),
            Self::Ref(_) | Self::Feature(_) => None,
        }
    }

    pub fn from_value(value: Value) -> Result<Self, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Free {
            body: BodyUid,
            free_edges: OpeningEdgesRef,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Whole {
            feature: FeatureUid,
        }
        // A curve feature's curve (mitcad#4332), as a path names it.
        if value.get("feature").is_some() {
            let whole: Whole = serde_json::from_value(value).map_err(|e| e.to_string())?;
            return Ok(Self::Feature(whole.feature));
        }
        if value.get("free_edges").is_none() {
            return GeomRef::from_value(value).map(Self::Ref);
        }
        let free: Free = serde_json::from_value(value).map_err(|e| e.to_string())?;
        Ok(Self::FreeEdge {
            body: free.body,
            free_edges: free.free_edges,
        })
    }
}

// A reference as it is written (turned by Reorient Design as every
// reference is); a free edge as `{"body", "free_edges"}`, whose points
// Reorient Design turns with the definition (`reorient.rs`).
impl Serialize for EndCurve {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        match self {
            Self::Ref(reference) => reference.serialize(serializer),
            Self::FreeEdge { body, free_edges } => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("body", body)?;
                map.serialize_entry("free_edges", free_edges)?;
                map.end()
            }
            Self::Feature(feature) => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("feature", feature)?;
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for EndCurve {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        EndCurve::from_value(Value::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for EndCurve {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ref(reference) => fmt::Display::fmt(reference, f),
            Self::FreeEdge { body, .. } => write!(f, "a free edge of {body}"),
            Self::Feature(feature) => write!(f, "the curve of {feature}"),
        }
    }
}

/// One end of the blend: a sketch curve, a model edge or a curve feature,
/// which of its ends, and the continuity there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlendEndRef {
    /// One curve of a sketch or a 3D sketch: `{"sketch": "F1", "curve":
    /// "c3"}`; or one edge of a body (mitcad#3118): `{"body": "F2.b0",
    /// "edge": "E{…|…}"}`; or one free edge of a surface body
    /// (mitcad#4096): `{"body": "F2.b0", "free_edges": {"opening": {...},
    /// "at": [[x, y, z]]}}`; or the curve of a curve feature
    /// (mitcad#4332): `{"feature": "F5"}`.
    pub curve: EndCurve,
    /// Its start or its end (the default).
    #[serde(default)]
    pub end: CurveEnd,
    /// Of a curve feature's curve in several runs apart (mitcad#8128): the
    /// run that `end` is an end of. Without it `start` is the first run's
    /// start and `end` the last run's end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<CurveRunRef>,
    /// Tangent (G1, the default) or Curvature (G2).
    #[serde(default)]
    pub continuity: Continuity,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlendCurveDef<P = ParamId> {
    /// Where the blend starts.
    pub first: BlendEndRef,
    /// Where it ends.
    pub second: BlendEndRef,
    /// The bodies of edge ends that are another component's (mitcad#3118,
    /// as an Isoparametric Curve's `links`): read in their component and
    /// moved into the feature's coordinates by the placements at its point
    /// of the timeline.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> BlendCurveDef<P> {
    pub const TYPE: &'static str = "blend_curve";
    pub const BASE_NAME: &'static str = "BlendCurve";

    // Written by hand: it has no values.
    pub fn map_params<Q, E>(
        &self,
        _f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<BlendCurveDef<Q>, E> {
        Ok(BlendCurveDef {
            first: self.first.clone(),
            second: self.second.clone(),
            links: self.links.clone(),
            values: PhantomData,
        })
    }
}

/// Which of the two ends, for the messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    First,
    Second,
}

impl Which {
    /// One whole message for each end, so that each is translated whole.
    fn said(self, first: &str, second: &str) -> String {
        match self {
            Which::First => first.to_owned(),
            Which::Second => second.to_owned(),
        }
    }
}

/// What an end's reference picks: one curve of a sketch, one edge of a
/// body (mitcad#3118), one free edge of a surface body (mitcad#4096), or
/// the curve of a curve feature (mitcad#4332).
enum Source<'a> {
    Sketch(FeatureUid, EntityUid),
    Edge(BodyUid, &'a EdgeName),
    FreeEdge(BodyUid, &'a OpeningEdgesRef),
    Feature(FeatureUid),
}

/// Another reference than one sketch curve, one edge or a curve feature,
/// refused.
const NOT_AN_END: &str = "a blend curve joins ends of sketch curves, model edges or curve \
                          features: pick one curve of a sketch or a 3D sketch, one edge of a \
                          body or a curve feature";

/// The sketch and the curve, or the body and the edge, of an end's
/// reference.
fn source(curve: &EndCurve) -> Result<Source<'_>, String> {
    let curve = match curve {
        EndCurve::Ref(reference) => reference,
        EndCurve::FreeEdge { body, free_edges } => return Ok(Source::FreeEdge(*body, free_edges)),
        EndCurve::Feature(feature) => return Ok(Source::Feature(*feature)),
    };
    match curve {
        GeomRef::SketchCurves { sketch, curves } if curves.len() == 1 => {
            Ok(Source::Sketch(*sketch, curves[0]))
        }
        GeomRef::Edge { body, edge } => Ok(Source::Edge(*body, edge)),
        other => Err(crate::notice::said(
            NOT_AN_END,
            format!("{other} is not one curve of a sketch or one edge of a body"),
        )),
    }
}

/// The agents' text of a failure that a blend's own message wraps.
fn agents(error: &str) -> String {
    crate::notice::FeatureError::from_text(error)
        .agent_text()
        .to_owned()
}

/// The edge of an end is not on its body (mitcad#3118).
fn edge_gone(which: Which, detail: String) -> String {
    crate::notice::said(
        which.said(
            "the edge of the blend's first end is no longer on its body: pick the end again",
            "the edge of the blend's second end is no longer on its body: pick the end again",
        ),
        detail,
    )
}

/// The curve of an end is not in its sketch.
fn gone(which: Which, detail: String) -> String {
    crate::notice::said(
        which.said(
            "the curve of the blend's first end is no longer in its sketch: pick the end again",
            "the curve of the blend's second end is no longer in its sketch: pick the end again",
        ),
        detail,
    )
}

impl BlendEndRef {
    /// A curve of a sketch or a 3D sketch before the blend. Whether the
    /// sketch still has the curve is left to the evaluation: a curve
    /// deleted from its sketch fails the blend with a message on it
    /// instead of refusing the sketch's edit.
    /// An edge of a body made before the blend (mitcad#3118); whether the
    /// body still has the edge is the evaluation's, as for a sketch curve.
    /// A free edge of a surface body made before the blend (mitcad#4096):
    /// its opening's faces on the body; whether the edge is still there is
    /// the evaluation's.
    /// A curve feature before the blend (mitcad#4332); whether it has a
    /// curve is the evaluation's.
    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if let Some(run) = &self.run {
            if !matches!(self.curve, EndCurve::Feature(_)) {
                return Err(crate::notice::said(
                    NOT_AN_END,
                    format!(
                        "{} has no runs: `run` goes with a curve feature",
                        self.curve
                    ),
                ));
            }
            run.check()?;
        }
        let reference = match &self.curve {
            EndCurve::Ref(reference) => reference,
            EndCurve::FreeEdge { body, free_edges } => {
                ctx.body(*body)?;
                return super::sheet_edges::check(ctx, std::slice::from_ref(free_edges));
            }
            EndCurve::Feature(feature) => {
                let entry = ctx.feature(*feature)?;
                if entry.def.makes_curve() {
                    return Ok(());
                }
                return Err(crate::notice::said(
                    NOT_AN_END,
                    format!("{} ({feature}) makes no curve", entry.name),
                ));
            }
        };
        let sketch = match source(&self.curve)? {
            Source::Sketch(sketch, _) => sketch,
            _ => return reference.check(ctx, Want::EdgeOrFace),
        };
        let entry = ctx.feature(sketch)?;
        match &entry.def {
            FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_) => Ok(()),
            _ => Err(crate::notice::said(
                NOT_AN_END,
                format!("{} ({sketch}) is not a sketch", entry.name),
            )),
        }
    }

    /// The end with the point of a free edge of another component's body
    /// (mitcad#4096) moved into the feature's coordinates, as the body is
    /// (the point is kept in the body's own, as an Isoparametric Curve's
    /// picked point); any other end as it is.
    fn placed<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        links: &BTreeMap<BodyUid, OccurrenceLink>,
    ) -> Result<BlendEndRef, String> {
        let mut end = self.clone();
        if let EndCurve::FreeEdge { body, free_edges } = &mut end.curve
            && let Some(link) = links.get(body)
        {
            let (_, transform) = ctx
                .linked(link)
                .map_err(|e| format!("a linked body: {e}"))?;
            for point in &mut free_edges.at {
                *point = transform.apply_point(*point);
            }
        }
        Ok(end)
    }

    /// The end in the feature's coordinates.
    fn resolve(&self, r: &mut impl Resolver, which: Which) -> Result<SpaceEnd, String> {
        let at_end = self.end == CurveEnd::End;
        let (sketch, curve) = match source(&self.curve)? {
            Source::Sketch(sketch, curve) => (sketch, curve),
            Source::Edge(body, edge) => return edge_end(r, body, edge, at_end, which),
            Source::FreeEdge(body, free_edges) => {
                return free_edge_end(r, body, free_edges, at_end, which);
            }
            Source::Feature(feature) => {
                return feature_end(r, feature, self.run.as_ref(), self.end, which);
            }
        };
        let name = r.name(sketch);
        let named = format!("curve {} of {name} ({sketch})", curve.curve_name());
        // A 3D sketch's curve (mitcad#1550).
        if let Some(found) = r.spatial_entity(sketch, crate::sketch::Ref::Curve(curve)) {
            let geometry = found.map_err(|e| gone(which, e))?;
            return space_end(&geometry, at_end).map_err(|kind| kind.said(&named));
        }
        let output = r.sketch(sketch).map_err(|e| {
            crate::notice::said(
                which.said(
                    "the sketch of the blend's first end has no result: it was suppressed, \
                     removed or failed",
                    "the sketch of the blend's second end has no result: it was suppressed, \
                     removed or failed",
                ),
                e,
            )
        })?;
        let geometry = output.solved.curves.get(&curve).ok_or_else(|| {
            gone(
                which,
                format!("{name} ({sketch}) has no curve {}", curve.curve_name()),
            )
        })?;
        if geometry.ends().is_none() {
            return Err(EndFault::Closed.said(&named));
        }
        let end = curve_end(geometry, at_end).ok_or_else(|| EndFault::NoDirection.said(&named))?;
        let frame = output.frame;
        Ok(SpaceEnd::of_planar(&end, frame.x_axis, frame.y_axis, |p| {
            frame.point(p)
        }))
    }
}

/// The body of an edge end has no result.
fn body_gone(which: Which, error: &str) -> String {
    crate::notice::said(
        which.said(
            "the body of the blend's first end has no result: it was suppressed, removed or \
             failed",
            "the body of the blend's second end has no result: it was suppressed, removed or \
             failed",
        ),
        agents(error),
    )
}

/// The free edge of an end is not on its body (mitcad#4096).
fn free_edge_gone(which: Which, detail: String) -> String {
    crate::notice::said(
        which.said(
            "the open edge of the blend's first end is no longer on its surface: pick the end \
             again",
            "the open edge of the blend's second end is no longer on its surface: pick the end \
             again",
        ),
        detail,
    )
}

/// An end of a free edge of a surface body (mitcad#4096) in the feature's
/// coordinates: the body as the feature reads it, the edge of its opening
/// nearest its point as the surface features' openings pick it
/// ([`Kernel::opening_curves`]), its end as a named edge's
/// ([`space_end`]). The point is in the feature's coordinates here (a
/// linked body's moved by [`BlendCurveDef::evaluate`]).
fn free_edge_end<R: Resolver>(
    r: &mut R,
    body: BodyUid,
    free_edges: &OpeningEdgesRef,
    at_end: bool,
    which: Which,
) -> Result<SpaceEnd, String> {
    use crate::surface_modelling::OpeningEdges;
    let shape = r.shape(body).map_err(|e| body_gone(which, &e))?;
    let named = format!("the free edge of {body}");
    let maker = r.name(body.feature);
    let kernel = r.kernel();
    let indices = match &free_edges.opening {
        Some(opening) => vec![
            super::patch::opening_index(kernel, body, &maker, &shape, opening)
                .map_err(|e| free_edge_gone(which, format!("{named}: {}", agents(&e))))?,
        ],
        None => {
            let count = kernel
                .open_boundaries(&shape)
                .map_err(|e| free_edge_gone(which, format!("{named}: {e}")))?
                .len();
            (0..count).collect()
        }
    };
    let mut curves = Vec::new();
    for index in indices {
        let opening = OpeningEdges {
            index,
            faces: &free_edges.faces,
            at: &free_edges.at,
        };
        let found = kernel
            .opening_curves(&shape, &opening)
            .map_err(|e| free_edge_gone(which, format!("{named}: {e}")))?;
        curves.extend(found.into_iter().map(|edge| edge.curve));
    }
    let curve = match curves.as_slice() {
        [curve] => curve,
        [] => {
            return Err(free_edge_gone(
                which,
                format!("{body} has no free edge where the end was picked"),
            ));
        }
        _ => {
            return Err(crate::notice::said(
                which.said(
                    "the open edges of the blend's first end are several edges: pick one edge \
                     near the end to join",
                    "the open edges of the blend's second end are several edges: pick one edge \
                     near the end to join",
                ),
                format!("the free edges of {body} picked are {} edges", curves.len()),
            ));
        }
    };
    // A closed free edge (the rim of a surface of revolution) has no end.
    if let Some((start, end)) = mitcad_model_base::curves::curve_ends(curve)
        && distance(start, end) <= MEET
    {
        return Err(EndFault::Closed.said(&named));
    }
    space_end(curve, at_end).map_err(|kind| kind.said(&named))
}

/// An end of a model edge (mitcad#3118) in the feature's coordinates: the
/// body as the feature reads it (another component's moved by its link),
/// the edge found by its topological name (a renamed one followed, as
/// other edge references are), its point, direction outward and curvature
/// vector from the edge's curve at that end ([`space_end`]).
fn edge_end<R: Resolver>(
    r: &mut R,
    body: BodyUid,
    edge: &EdgeName,
    at_end: bool,
    which: Which,
) -> Result<SpaceEnd, String> {
    let shape = r.shape(body).map_err(|e| body_gone(which, &e))?;
    let named = format!("{edge} of {body}");
    let found = super::renamed::edge_for(r, (body, &shape), edge)
        .map_err(|e| edge_gone(which, format!("{named}: {}", agents(&e))))?;
    match r.kernel().count_edges(&shape, &found) {
        0 => return Err(edge_gone(which, format!("{edge} is not on {body}"))),
        1 => {}
        _ => {
            return Err(crate::notice::said(
                which.said(
                    "the edge of the blend's first end is now several edges: pick the end again",
                    "the edge of the blend's second end is now several edges: pick the end again",
                ),
                format!("{edge} names several edges on {body}"),
            ));
        }
    }
    let curves = r
        .kernel()
        .curves_of(&shape, &TopoName::Edge(found))
        .map_err(|e| edge_gone(which, format!("{named}: {e}")))?;
    let [curve] = curves.as_slice() else {
        return Err(edge_gone(
            which,
            format!("{named} gives {} curves", curves.len()),
        ));
    };
    // A closed edge (a whole circle, a closed spline) has no end.
    if let Some((start, end)) = mitcad_model_base::curves::curve_ends(curve)
        && distance(start, end) <= MEET
    {
        return Err(EndFault::Closed.said(&named));
    }
    space_end(curve, at_end).map_err(|kind| kind.said(&named))
}

/// The curve feature of an end has no curve (mitcad#4332).
fn feature_gone(which: Which, error: &str) -> String {
    crate::notice::said(
        which.said(
            "the curve feature of the blend's first end has no curve: it was suppressed, removed \
             or failed",
            "the curve feature of the blend's second end has no curve: it was suppressed, \
             removed or failed",
        ),
        agents(error),
    )
}

/// The run of an end is not on its curve any more, or cannot be told
/// (mitcad#8128). Agents read the same sentence after the curve's name and
/// id (`named`), as they are to do what a person does: pick the end again.
fn run_gone(which: Which, named: &str) -> String {
    let message = which.said(
        "the part of the curve that the blend's first end is on can no longer be found: \
         pick the end again",
        "the part of the curve that the blend's second end is on can no longer be found: \
         pick the end again",
    );
    let detail = format!("{named}: {message}");
    crate::notice::said(message, detail)
}

/// Which end of `piece`, the first or the last piece of a curve, is the
/// curve's own: the one away from its neighbour piece (true: the piece's
/// end). `own` without a neighbour, or when its ends cannot be told apart.
fn free_end_of(piece: &Curve3, neighbour: Option<&Curve3>, own: bool) -> bool {
    use mitcad_model_base::curves::curve_ends;
    let (Some((start, end)), Some((a, b))) = (curve_ends(piece), neighbour.and_then(curve_ends))
    else {
        return own;
    };
    let gap = |p: Vec3| distance(p, a).min(distance(p, b));
    let (from_start, from_end) = (gap(start), gap(end));
    if (from_start - from_end).abs() <= MEET {
        return own;
    }
    from_end > from_start
}

/// An end of a curve feature's curve (mitcad#4332) in the feature's
/// coordinates: the curve as the feature reads it (its pieces in order
/// along it, as a path takes them), its start at the free end of the first
/// piece, its end at the free end of the last ([`free_end_of`]: a piece
/// may run either way), the point, direction outward and curvature vector
/// from that piece's curve ([`space_end`]). A closed curve (one closed
/// piece, or pieces whose start and end meet) has no end. With `run`
/// (mitcad#8128) the end of that run of a curve in several
/// ([`CurveRunRef::end_on`]).
fn feature_end<R: Resolver>(
    r: &mut R,
    feature: FeatureUid,
    run: Option<&CurveRunRef>,
    end: CurveEnd,
    which: Which,
) -> Result<SpaceEnd, String> {
    let at_end = end == CurveEnd::End;
    let name = r.name(feature);
    let named = format!("the curve of {name} ({feature})");
    let curve = r
        .feature_curve(feature)
        .map_err(|e| feature_gone(which, &e))?;
    if let Some(run) = run {
        let (piece, piece_end) = run
            .end_on(end, &curve)
            .ok_or_else(|| run_gone(which, &named))?;
        return space_end(piece, piece_end).map_err(|kind| kind.said(&named));
    }
    // Of a curve in several runs apart (mitcad#6788) the start is the first
    // run's, the end the last run's.
    let curve = super::intersection_curve::end_run(&curve, at_end);
    let (Some(first), Some(last)) = (curve.first(), curve.last()) else {
        return Err(feature_gone(
            which,
            &format!("the curve of {name} has no pieces"),
        ));
    };
    let second = (curve.len() > 1).then(|| &curve[1].curve);
    let before_last = (curve.len() > 1).then(|| &curve[curve.len() - 2].curve);
    let start_at = free_end_of(&first.curve, second, false);
    let end_at = free_end_of(&last.curve, before_last, true);
    let point = |piece: &Curve3, at: bool| {
        mitcad_model_base::curves::curve_ends(piece).map(|(s, e)| if at { e } else { s })
    };
    if let (Some(start), Some(end)) = (point(&first.curve, start_at), point(&last.curve, end_at))
        && distance(start, end) <= MEET
    {
        return Err(EndFault::Closed.said(&named));
    }
    let (piece, piece_end) = if at_end {
        (&last.curve, end_at)
    } else {
        (&first.curve, start_at)
    };
    space_end(piece, piece_end).map_err(|kind| kind.said(&named))
}

/// Why a curve gives no end to blend from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EndFault {
    Closed,
    NoDirection,
}

impl EndFault {
    fn said(self, named: &str) -> String {
        match self {
            // The Sketch tab's Blend Curve's words (mitcad#2107).
            EndFault::Closed => crate::notice::said(
                "a closed curve has no end to blend from: pick an open curve",
                format!("{named} is closed and has no end"),
            ),
            EndFault::NoDirection => crate::notice::said(
                "the curve has no direction at its end to blend from",
                format!("{named} has no direction at its end"),
            ),
        }
    }
}

/// The ends of a 3D curve's parameter range; None for a closed curve or a
/// point.
fn domain(curve: &Curve3) -> Option<(f64, f64)> {
    mitcad_model_base::curves::curve_ends(curve)?;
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
            (p > 0 && knots.len() == poles.len() + p + 1).then(|| (knots[p], knots[poles.len()]))
        }
    }
}

/// The derivative points of a B-spline in homogeneous coordinates: a
/// B-spline of one degree less on the knots without the first and the
/// last.
fn derived(degree: usize, points: &[[f64; 4]], knots: &[f64]) -> Vec<[f64; 4]> {
    (0..points.len().saturating_sub(1))
        .map(|i| {
            let span = knots[i + degree + 1] - knots[i + 1];
            let f = if span == 0.0 {
                0.0
            } else {
                degree as f64 / span
            };
            std::array::from_fn(|c| f * (points[i + 1][c] - points[i][c]))
        })
        .collect()
}

/// A (rational) B-spline's point and first two derivatives at `t`: the
/// homogeneous curve's derivatives and the quotient rule.
fn bspline_derivatives(
    degree: usize,
    poles: &[Vec3],
    weights: &[f64],
    knots: &[f64],
    t: f64,
) -> Option<[Vec3; 3]> {
    use super::intersection_curve::de_boor;
    let n = poles.len();
    let p = degree;
    if p == 0 || n <= p || knots.len() != n + p + 1 {
        return None;
    }
    let h0: Vec<[f64; 4]> = poles
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let w = weights.get(i).copied().unwrap_or(1.0);
            [q[0] * w, q[1] * w, q[2] * w, w]
        })
        .collect();
    let k1 = &knots[1..knots.len() - 1];
    let h1 = derived(p, &h0, knots);
    let a0 = de_boor(p, &h0, knots, t);
    let a1 = de_boor(p - 1, &h1, k1, t);
    let a2 = if p >= 2 {
        let h2 = derived(p - 1, &h1, k1);
        de_boor(p - 2, &h2, &k1[1..k1.len() - 1], t)
    } else {
        [0.0; 4]
    };
    let w = a0[3];
    if w == 0.0 || !w.is_finite() {
        return None;
    }
    let xyz = |a: [f64; 4]| [a[0], a[1], a[2]];
    let c0 = scale(xyz(a0), 1.0 / w);
    let c1 = scale(sub(xyz(a1), scale(c0, a1[3])), 1.0 / w);
    let c2 = scale(
        sub(sub(xyz(a2), scale(c1, 2.0 * a1[3])), scale(c0, a2[3])),
        1.0 / w,
    );
    Some([c0, c1, c2])
}

/// A 3D curve's point and first two derivatives at parameter `t`.
fn derivatives(curve: &Curve3, t: f64) -> Option<[Vec3; 3]> {
    match curve {
        Curve3::Point(_) => None,
        Curve3::Line { start, end } => {
            let d = sub(*end, *start);
            Some([add(*start, scale(d, t)), d, [0.0; 3]])
        }
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            ..
        } => {
            let y_axis = mitcad_vec3::cross(*normal, *x_axis);
            let (sin, cos) = t.sin_cos();
            let at = |a: f64, b: f64| add(scale(*x_axis, a), scale(y_axis, b));
            Some([
                add(*center, at(major * cos, minor * sin)),
                at(-major * sin, minor * cos),
                at(-major * cos, -minor * sin),
            ])
        }
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            ..
        } => {
            let y_axis = mitcad_vec3::cross(*axis, *x_axis);
            let (sin, cos) = t.sin_cos();
            let rise = pitch / std::f64::consts::TAU;
            let round = |a: f64, b: f64| add(scale(*x_axis, a), scale(y_axis, b));
            Some([
                add(
                    add(*center, round(radius * cos, radius * sin)),
                    scale(*axis, rise * t),
                ),
                add(round(-radius * sin, radius * cos), scale(*axis, rise)),
                round(-radius * cos, -radius * sin),
            ])
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => bspline_derivatives(*degree as usize, poles, weights, knots, t),
    }
}

/// The end of a 3D curve as [`space_end`] gives it, none for a closed
/// curve or one without a direction at that end (mitcad#4145: the end a
/// Curve on Face is held at).
pub(crate) fn curve_space_end(curve: &Curve3, at_end: bool) -> Option<SpaceEnd> {
    space_end(curve, at_end).ok()
}

/// The end of a 3D curve at its start (`at_end` false) or end, as
/// [`curve_end`] gives a sketch curve's: its point, the direction outward
/// and the curvature vector (the part of the second derivative across the
/// first, over the speed squared).
fn space_end(curve: &Curve3, at_end: bool) -> Result<SpaceEnd, EndFault> {
    let (lo, hi) = domain(curve).ok_or(EndFault::Closed)?;
    let [at, d1, d2] =
        derivatives(curve, if at_end { hi } else { lo }).ok_or(EndFault::NoDirection)?;
    let dir = unit(d1).ok_or(EndFault::NoDirection)?;
    let across = sub(d2, scale(dir, dot(d2, dir)));
    Ok(SpaceEnd {
        at,
        dir: if at_end { dir } else { scale(dir, -1.0) },
        curvature: scale(across, 1.0 / dot(d1, d1)),
    })
}

/// How close two ends may be and still be apart, in millimetres.
const MEET: f64 = 1e-6;

/// The blend from `a` to `b` as a B-spline (one Bézier span); refused in
/// words when the ends meet.
fn blend(
    a: &SpaceEnd,
    a_continuity: Continuity,
    b: &SpaceEnd,
    b_continuity: Continuity,
) -> Result<Curve3, String> {
    let gap = distance(a.at, b.at);
    if gap.is_nan() || gap <= MEET {
        return Err(crate::notice::said(
            "the ends already meet: Blend Curve joins ends with a gap between them",
            format!("the ends are {gap} mm apart"),
        ));
    }
    let poles = blend_control_space(a, a_continuity, b, b_continuity);
    let degree = poles.len() - 1;
    let knots = (0..2 * poles.len())
        .map(|i| if i < poles.len() { 0.0 } else { 1.0 })
        .collect();
    Ok(Curve3::BSpline {
        degree: degree as u32,
        poles,
        weights: Vec::new(),
        knots,
    })
}

impl FeatureInfo for BlendCurveDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.first.curve.add_to(&mut references);
        self.second.curve.add_to(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.first.check(ctx)?;
        self.second.check(ctx)?;
        if self.first.curve == self.second.curve
            && self.first.end == self.second.end
            && self.first.run == self.second.run
        {
            return Err(crate::notice::said(
                "both picks are at the same end of the curve: pick near the two ends to join",
                format!("{} is picked twice at the same end", self.first.curve),
            ));
        }
        // Only the bodies of edge ends are linked (mitcad#3118), free edges'
        // too (mitcad#4096).
        if let Some(body) = self.links.keys().find(|body| {
            self.first.curve.edge_body() != Some(**body)
                && self.second.curve.edge_body() != Some(**body)
        }) {
            return Err(format!(
                "the blend curve links {body}, which is not the body of one of its edges"
            ));
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: its curve is made again.
        false
    }
}

impl<K: Kernel> Evaluate<K> for BlendCurveDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // An edge of another component's body (mitcad#3118): read there and
        // moved into the feature's coordinates.
        ctx.geom_links.clone_from(&self.links);
        let first = self.first.placed(ctx, &self.links)?;
        let second = self.second.placed(ctx, &self.links)?;
        let a = first.resolve(&mut *ctx, Which::First)?;
        let b = second.resolve(&mut *ctx, Which::Second)?;
        let curve = blend(&a, self.first.continuity, &b, self.second.continuity)?;
        Ok(FeatureOutput {
            extras: Extras::of_curve(vec![PathCurve {
                name: format!("{}:curve1", ctx.uid),
                curve,
            }]),
            ..FeatureOutput::default()
        })
    }
}

impl<K: Kernel> crate::Document<K> {
    /// The start and the end of a sketch curve (`{"sketch", "curve"}`, a
    /// planar or a 3D sketch's) or of a model edge (`{"body", "edge"}`,
    /// mitcad#3118) or of a free edge of a surface body (`{"body",
    /// "free_edges"}`, mitcad#4096) or of a curve feature's curve
    /// (`{"feature"}`, mitcad#4332) at the timeline marker, in its
    /// component's coordinates, as a Blend Curve takes them (mitcad#3116:
    /// the `sketch_curve_ends` query, which tells the panel the end nearest
    /// a click).
    pub fn sketch_curve_ends(&self, curve: &EndCurve) -> Result<[Vec3; 2], String> {
        let mut resolver = self.resolver();
        let at = |end| BlendEndRef {
            curve: curve.clone(),
            end,
            run: None,
            continuity: Continuity::Tangent,
        };
        let start = at(CurveEnd::Start).resolve(&mut resolver, Which::First)?;
        let end = at(CurveEnd::End).resolve(&mut resolver, Which::First)?;
        Ok([start.at, end.at])
    }

    /// What a click at `at` on a curve feature's curve takes (mitcad#8128):
    /// of a curve in several runs apart the run nearest the point.
    pub fn curve_run_at(&self, feature: FeatureUid, at: Vec3) -> Result<RunAt, String> {
        let curve = self
            .resolver()
            .feature_curve(feature)
            .map_err(|e| feature_gone(Which::First, &e))?;
        Ok(super::curve_runs::run_at(&curve, at))
    }

    /// Where the start and the end of a run kept for an end are now
    /// (mitcad#8128); none for one that cannot be told any more.
    pub fn curve_run_ends(
        &self,
        feature: FeatureUid,
        run: &CurveRunRef,
    ) -> Result<[Option<Vec3>; 2], String> {
        run.check()?;
        let mut resolver = self.resolver();
        // A feature without a curve is told, a run not found is not.
        resolver
            .feature_curve(feature)
            .map_err(|e| feature_gone(Which::First, &e))?;
        Ok([CurveEnd::Start, CurveEnd::End].map(|end| {
            feature_end(&mut resolver, feature, Some(run), end, Which::First)
                .ok()
                .map(|end| end.at)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        distance(a, b) < 1e-9
    }

    #[test]
    fn an_arcs_curvature_points_to_its_centre_from_either_end() {
        // A quarter of a circle of radius 5 about (1, 2, 3) in a plane
        // normal to X, from its x axis (along Y) a quarter turn round.
        let arc = Curve3::Conic {
            center: [1.0, 2.0, 3.0],
            normal: [1.0, 0.0, 0.0],
            x_axis: [0.0, 1.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: std::f64::consts::FRAC_PI_2,
            closed: false,
        };
        let start = space_end(&arc, false).unwrap();
        assert!(close(start.at, [1.0, 7.0, 3.0]), "{start:?}");
        assert!(close(start.dir, [0.0, 0.0, -1.0]), "{start:?}");
        assert!(close(start.curvature, [0.0, -0.2, 0.0]), "{start:?}");
        let end = space_end(&arc, true).unwrap();
        assert!(close(end.at, [1.0, 2.0, 8.0]), "{end:?}");
        assert!(close(end.dir, [0.0, -1.0, 0.0]), "{end:?}");
        assert!(close(end.curvature, [0.0, 0.0, -0.2]), "{end:?}");
    }

    #[test]
    fn a_bspline_arc_has_the_circles_curvature() {
        // A rational quadratic quarter circle of radius 2 in XY.
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let arc = Curve3::BSpline {
            degree: 2,
            poles: vec![[2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [0.0, 2.0, 0.0]],
            weights: vec![1.0, h, 1.0],
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        };
        let end = space_end(&arc, true).unwrap();
        assert!(close(end.at, [0.0, 2.0, 0.0]), "{end:?}");
        assert!(close(end.dir, [-1.0, 0.0, 0.0]), "{end:?}");
        assert!(close(end.curvature, [0.0, -0.5, 0.0]), "{end:?}");
        let start = space_end(&arc, false).unwrap();
        assert!(close(start.curvature, [-0.5, 0.0, 0.0]), "{start:?}");
    }

    #[test]
    fn a_curve_features_ends_are_its_first_and_last_pieces_free_ends() {
        let line = |start: Vec3, end: Vec3| Curve3::Line { start, end };
        let first = line([0.0; 3], [1.0, 0.0, 0.0]);
        let second = line([1.0, 0.0, 0.0], [1.0, 1.0, 0.0]);
        // Pieces running along the curve: the first's start, the last's end.
        assert!(!free_end_of(&first, Some(&second), false));
        assert!(free_end_of(&second, Some(&first), true));
        // A piece running against it (mitcad#4332): its other end.
        let back = line([1.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
        assert!(!free_end_of(&back, Some(&first), true));
        let reversed_first = line([1.0, 0.0, 0.0], [0.0; 3]);
        assert!(free_end_of(&reversed_first, Some(&second), false));
        // One piece: its own ends.
        assert!(!free_end_of(&first, None, false));
        assert!(free_end_of(&first, None, true));
        let at = space_end(&back, free_end_of(&back, Some(&first), true)).unwrap();
        assert!(close(at.at, [1.0, 1.0, 0.0]));
        // Outward: on along the curve, away from the piece before it.
        assert!(close(at.dir, [0.0, 1.0, 0.0]));
    }

    #[test]
    fn closed_curves_and_meeting_ends_are_refused() {
        let circle = Curve3::Conic {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        };
        assert_eq!(space_end(&circle, true), Err(EndFault::Closed));
        let end = SpaceEnd {
            at: [1.0, 2.0, 3.0],
            dir: [1.0, 0.0, 0.0],
            curvature: [0.0; 3],
        };
        let refused = blend(&end, Continuity::Tangent, &end, Continuity::Curvature).unwrap_err();
        let said = crate::notice::FeatureError::from_text(&refused).message;
        assert_eq!(
            said,
            "the ends already meet: Blend Curve joins ends with a gap between them"
        );
    }
}
