// SPDX-License-Identifier: MIT
//! Composite Curve (mitcad#3866, GitHub mitcad/Mitcad#1327): existing
//! curves of several sources joined end to end into one curve feature that
//! later features take as a path (`{"feature": "F7"}`), a rail, a centre
//! line, and that Project and Intersect take in a sketch.
//!
//! The picks (`curves`, in the order picked) are curves of planar and 3D
//! sketches, named edges and free edges of bodies, and whole curve
//! features (an Intersection, Helix, Blend, Isoparametric, 3D Equation or
//! another Composite Curve: all of its pieces, in its own order). Picks of
//! one sketch, one body or one feature make one source; Chain Selection
//! (`chain`) adds, within each source and on every recompute, what that
//! source's paths add: a sketch's curves joined end to end (a 3D sketch's
//! at its joints), a body's named edges met end to end where only one edge
//! continues the chain, a free edge's whole opening. A curve feature is
//! taken whole and adds nothing. A piece reached twice by Chain Selection
//! within its source is taken once.
//!
//! The pieces are checked before they are joined: a piece picked twice
//! (also through a nested Composite Curve), pieces that overlap, a closed
//! piece among others, ends too close together to tell which join, three
//! or more ends at one point (a branch) and a gap wider than the paths'
//! join tolerance (`curves::join_tolerance`) each refuse the feature in
//! words, the place marked. A crossing of two pieces away from their ends
//! is no join and is left to the features that take the curve, as today.
//! Nothing is bridged, trimmed or smoothed: each piece keeps its geometry
//! and only turns as the chain runs ([`compose`]).
//!
//! The chain starts and runs as every path does (`path::chain_within`):
//! at the free end of the first piece picked when that piece ends the
//! chain, else along that piece's own direction; a closed chain at that
//! piece's start. A chained pick keeps its seed as its first piece, a
//! curve feature its own first piece. `reversed` runs the chain the other
//! way; a closed chain keeps its start.
//!
//! The curve is the feature's [`Extras::curve`], its pieces named
//! `F7:curve1`, `F7:curve2`, ... in order along it, with the 3D Equation
//! Curve each piece comes from (`curve_equations`), so that a Sweep or a
//! Loft along it checks those pieces as it checks the curve itself
//! (`path::equation_sources`).

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::path::{
    CurvePath, EquationSource, SketchCurves, chain_within, curve_sources, dense_line,
    edge_curves_of, equation_sources, projected_equation,
};
use super::sheet_edges::{FreeEdgePieces, OpeningEdgesRef, free_edge_pieces};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureDef, FeatureInfo,
    FeatureOutput, References, is_false,
};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::{Curve3, Kernel};
use crate::notice::{NoticePlace, said, said_at};
use crate::parameters::ParamId;
use crate::sweeps::PathCurve;
use crate::topo::{EdgeName, TopoName};
use mitcad_model_base::curves::{curve_ends, join_tolerance, reversed};
use mitcad_vec3::{distance, dot, sub, unit};

/// One pick of the Curves list.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CompositePick {
    /// A curve of a planar or a 3D sketch: `{"sketch": "F1", "curve":
    /// "c3"}`.
    SketchCurve {
        sketch: FeatureUid,
        #[serde(with = "mitcad_model_base::internal::ids::curve_serde")]
        curve: EntityUid,
    },
    /// A named edge of a body: `{"body": "F2.b0", "edge": "E{…|…}"}`.
    Edge { body: BodyUid, edge: EdgeName },
    /// Free edges of a surface body, which have no names, by their opening
    /// as a path's `openings` entry picks them: `{"body": "F2.b0",
    /// "free_edges": {"opening": {...}, "at": [[x, y, z]]}}`.
    FreeEdges {
        body: BodyUid,
        free_edges: OpeningEdgesRef,
    },
    /// A whole curve feature: `{"feature": "F5"}`.
    Feature { feature: FeatureUid },
}

impl<'de> Deserialize<'de> for CompositePick {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Sketch {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model_base::internal::ids::curve_serde")]
            curve: EntityUid,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Edge {
            body: BodyUid,
            edge: EdgeName,
        }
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
        let value = Value::deserialize(deserializer)?;
        let has = |key: &str| value.get(key).is_some();
        if has("sketch") {
            serde_json::from_value::<Sketch>(value)
                .map(|s| Self::SketchCurve {
                    sketch: s.sketch,
                    curve: s.curve,
                })
                .map_err(D::Error::custom)
        } else if has("edge") {
            serde_json::from_value::<Edge>(value)
                .map(|e| Self::Edge {
                    body: e.body,
                    edge: e.edge,
                })
                .map_err(D::Error::custom)
        } else if has("free_edges") {
            serde_json::from_value::<Free>(value)
                .map(|f| Self::FreeEdges {
                    body: f.body,
                    free_edges: f.free_edges,
                })
                .map_err(D::Error::custom)
        } else if has("feature") {
            serde_json::from_value::<Whole>(value)
                .map(|w| Self::Feature { feature: w.feature })
                .map_err(D::Error::custom)
        } else {
            Err(D::Error::custom(
                "a composite curve's pick is a sketch curve {\"sketch\", \"curve\"}, an edge \
                 {\"body\", \"edge\"}, free edges {\"body\", \"free_edges\"} or a curve feature \
                 {\"feature\"}",
            ))
        }
    }
}

/// The source a pick belongs to: Chain Selection stays within it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    Sketch(FeatureUid),
    Body(BodyUid),
    Feature(FeatureUid),
}

impl CompositePick {
    fn source(&self) -> Source {
        match self {
            Self::SketchCurve { sketch, .. } => Source::Sketch(*sketch),
            Self::Edge { body, .. } | Self::FreeEdges { body, .. } => Source::Body(*body),
            Self::Feature { feature } => Source::Feature(*feature),
        }
    }

    fn add_references(&self, references: &mut References) {
        match self {
            Self::SketchCurve { sketch, .. } => {
                references.features.insert(*sketch);
            }
            Self::Edge { body, edge } => {
                references.body(*body);
                references.edges(std::slice::from_ref(edge));
            }
            Self::FreeEdges { body, free_edges } => {
                references.body(*body);
                super::sheet_edges::add_references(references, std::slice::from_ref(free_edges));
            }
            Self::Feature { feature } => {
                references.features.insert(*feature);
            }
        }
    }
}

/// How the bodies of picked edges are read: as they are, or moved into the
/// feature's coordinates by its link.
type ReadBody<'a, K> =
    &'a mut dyn FnMut(&mut EvalContext<'_, K>, BodyUid) -> Result<<K as Kernel>::Shape, String>;

/// Connected curves of several sources as one path (mitcad#8169): a Sweep's
/// path takes what a Composite Curve joins, by the same rules and in the
/// same order ([`compose`]), without one: `{"joined": [{"sketch": "F1",
/// "curve": "c8"}, {"feature": "F3"}], "chain": true}`. The first pick sets
/// the start and the direction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JoinedPath {
    pub joined: Vec<CompositePick>,
    /// Chain Selection: within each pick's source, also what joins it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub chain: bool,
}

/// Where Chain Selection adds curves with which the picked ones, one chain by
/// themselves, are none.
const CHAIN_ADDS_TOO_MUCH: &str = "the curves do not make one chain with those that Chain \
                                   Selection adds to them: turn it off to take the picked \
                                   curves alone";

impl JoinedPath {
    fn composite(&self, chain: bool) -> CompositeCurveDef {
        CompositeCurveDef {
            curves: self.joined.clone(),
            chain,
            reversed: false,
            values: PhantomData,
        }
    }

    pub fn add_references(&self, references: &mut References) {
        for pick in &self.joined {
            pick.add_references(references);
        }
    }

    pub fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.composite(self.chain).check(ctx)
    }

    /// The sketches and curve features it takes curves of, which a feature's
    /// `datum_links` may link to another component.
    pub fn features(&self) -> Vec<FeatureUid> {
        self.joined
            .iter()
            .filter_map(|pick| match pick.source() {
                Source::Sketch(feature) | Source::Feature(feature) => Some(feature),
                Source::Body(_) => None,
            })
            .collect()
    }

    /// Whether it takes an edge of `body`.
    pub fn has_body(&self, body: BodyUid) -> bool {
        self.joined
            .iter()
            .any(|pick| pick.source() == Source::Body(body))
    }

    /// The curves in order along the path, each running along it, in the
    /// feature's coordinates.
    pub(crate) fn resolve<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        bodies: ReadBody<'_, K>,
    ) -> Result<Vec<PathCurve>, String> {
        let pieces = self.composite(self.chain).pieces(ctx, bodies)?;
        let chain = match compose(pieces) {
            Err(error) if self.chain => {
                let picked = self.composite(false).pieces(ctx, bodies)?;
                if compose(picked).is_err() {
                    return Err(error);
                }
                let told = crate::notice::FeatureError::from_text(&error);
                return Err(crate::notice::FeatureError::new(CHAIN_ADDS_TOO_MUCH)
                    .with_detail(told.agent_text().to_owned())
                    .with_places(told.places.clone())
                    .text());
            }
            chain => chain?,
        };
        Ok(chain
            .into_iter()
            .map(|piece| PathCurve {
                name: piece.name,
                curve: piece.curve,
            })
            .collect())
    }

    /// The 3D Equation Curve each of the resolved `pieces` is made from, as
    /// [`equation_sources`] tells them.
    pub(crate) fn equations<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        pieces: &[PathCurve],
    ) -> Vec<Option<EquationSource>> {
        let of = |piece: &PathCurve, pick: &CompositePick| match pick {
            CompositePick::Feature { feature } => {
                let output = ctx.env.result_of(*feature)?.output.as_ref()?;
                let own = output.extras.curve.as_ref()?;
                let k = own.iter().position(|c| c.name == piece.name)?;
                curve_sources(ctx, *feature)?.get(k).copied().flatten()
            }
            CompositePick::SketchCurve { sketch, .. } => {
                let name = piece.name.strip_prefix(&format!("{sketch}:"))?;
                projected_equation(ctx, *sketch, name)
            }
            _ => None,
        };
        pieces
            .iter()
            .map(|piece| self.joined.iter().find_map(|pick| of(piece, pick)))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompositeCurveDef<P = ParamId> {
    /// The picks, in the order picked: the first sets the start and the
    /// direction.
    pub curves: Vec<CompositePick>,
    /// Chain Selection: within each pick's source, also what joins it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub chain: bool,
    /// Runs the chain the other way.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reversed: bool,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> CompositeCurveDef<P> {
    pub const TYPE: &'static str = "composite_curve";
    pub const BASE_NAME: &'static str = "CompositeCurve";

    // Written by hand: it has no values.
    pub fn map_params<Q, E>(
        &self,
        _f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<CompositeCurveDef<Q>, E> {
        Ok(CompositeCurveDef {
            curves: self.curves.clone(),
            chain: self.chain,
            reversed: self.reversed,
            values: PhantomData,
        })
    }
}

/// A pick of another feature than a curve feature.
const NOT_A_CURVE: &str = "a composite curve joins sketch curves, edges and curve features: \
                           pick a curve of a sketch, an edge of a body or a curve feature";

impl FeatureInfo for CompositeCurveDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for pick in &self.curves {
            pick.add_references(&mut references);
        }
        references
    }

    /// The picks' sources come before it and are what they should be.
    /// Whether a sketch still has a curve, or a body an edge, is left to
    /// the evaluation, as for a Blend Curve: a deleted source curve fails
    /// the composite curve in words instead of refusing the sketch's edit.
    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.curves.is_empty() {
            return Err(said(
                "pick the curves to join",
                "a composite curve needs one curve or more",
            ));
        }
        for (i, pick) in self.curves.iter().enumerate() {
            if self.curves[..i].contains(pick) {
                return Err(said(
                    "a curve is picked more than once: remove the repeated pick",
                    format!("pick {} repeats an earlier pick", i + 1),
                ));
            }
            match pick {
                CompositePick::SketchCurve { sketch, .. } => {
                    let entry = ctx.feature(*sketch)?;
                    if !matches!(
                        entry.def,
                        FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_)
                    ) {
                        return Err(said(
                            NOT_A_CURVE,
                            format!("{} ({sketch}) is not a sketch", entry.name),
                        ));
                    }
                }
                CompositePick::Edge { body, edge } => {
                    ctx.body(*body)?;
                    ctx.edges(std::slice::from_ref(edge))?;
                }
                CompositePick::FreeEdges { body, free_edges } => {
                    ctx.body(*body)?;
                    super::sheet_edges::check(ctx, std::slice::from_ref(free_edges))?;
                }
                CompositePick::Feature { feature } => {
                    let entry = ctx.feature(*feature)?;
                    if !entry.def.makes_curve() {
                        return Err(said(
                            NOT_A_CURVE,
                            format!("{} ({feature}) makes no curve", entry.name),
                        ));
                    }
                }
            }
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

/// A piece of the chain before it is joined: its curve, who it is for the
/// agents' detail, what tells a piece picked twice, and the 3D Equation
/// Curve it is made from.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    /// What a path of several sources ([`JoinedPath`]) calls it: `F1:c3` for
    /// a sketch's curve, the edge's or the feature's piece's own name.
    name: String,
    curve: Curve3,
    /// `curve c3 of Sketch1 (F1)`, `edge E{…} of F2.b0`, `piece 2 of
    /// HelixCurve1 (F5)`.
    what: String,
    /// The sketch and its curve, the body and its edge, the feature and
    /// its piece; None for a free edge, which only its geometry tells.
    key: Option<String>,
    equation: Option<EquationSource>,
}

/// The agents' text of a failure that a composite curve's own message
/// wraps.
fn agents(error: &str) -> String {
    crate::notice::FeatureError::from_text(error)
        .agent_text()
        .to_owned()
}

impl CompositeCurveDef {
    /// The picks grouped by source, in the order each source was first
    /// picked, each source's picks in their order: the first pick is the
    /// first of the first source.
    fn sources(&self) -> Vec<(Source, Vec<&CompositePick>)> {
        let mut sources: Vec<(Source, Vec<&CompositePick>)> = Vec::new();
        for pick in &self.curves {
            let source = pick.source();
            match sources.iter_mut().find(|(s, _)| *s == source) {
                Some((_, picks)) => picks.push(pick),
                None => sources.push((source, vec![pick])),
            }
        }
        sources
    }

    /// Every piece of every source, the first pick's first; a body as
    /// `bodies` reads it.
    fn pieces<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        bodies: ReadBody<'_, K>,
    ) -> Result<Vec<Piece>, String> {
        let mut pieces = Vec::new();
        for (source, picks) in self.sources() {
            match source {
                Source::Sketch(sketch) => {
                    pieces.extend(self.sketch_pieces(ctx, sketch, &picks)?);
                }
                Source::Body(body) => {
                    let shape = bodies(ctx, body).map_err(|e| {
                        said(
                            "the body of a picked edge has no result: it was suppressed, removed \
                             or failed",
                            agents(&e),
                        )
                    })?;
                    pieces.extend(self.body_pieces(ctx, body, &shape, &picks)?);
                }
                Source::Feature(feature) => pieces.extend(feature_pieces(ctx, feature)?),
            }
        }
        Ok(pieces)
    }

    /// The picked curves of a sketch, each read by itself (so that two
    /// picked curves alike stay two, and are refused as repeated), then
    /// with Chain Selection those its paths join to them, each once.
    fn sketch_pieces<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        sketch: FeatureUid,
        picks: &[&CompositePick],
    ) -> Result<Vec<Piece>, String> {
        let name = ctx.feature_name(sketch);
        let ids: Vec<EntityUid> = picks
            .iter()
            .filter_map(|pick| match pick {
                CompositePick::SketchCurve { curve, .. } => Some(*curve),
                _ => None,
            })
            .collect();
        let gone = |e: String| {
            said(
                "a picked sketch curve is gone: it was deleted from its sketch, or the sketch \
                 was suppressed or failed; pick the curves again",
                format!("{name} ({sketch}): {}", agents(&e)),
            )
        };
        let mut found: Vec<PathCurve> = Vec::new();
        for id in &ids {
            let one = SketchCurves {
                sketch,
                curves: vec![*id],
                chain: false,
                reversed: false,
            };
            let (_, curves) = one.curves(ctx).map_err(gone)?;
            found.extend(curves);
        }
        if self.chain {
            let all = SketchCurves {
                sketch,
                curves: ids.clone(),
                chain: true,
                reversed: false,
            };
            let (_, curves) = all.curves(ctx).map_err(gone)?;
            for piece in curves {
                if !found.iter().any(|f| f.name == piece.name) {
                    found.push(piece);
                }
            }
        }
        // A curve projected from a 3D Equation Curve (mitcad#3579).
        let path = CurvePath::Sketch(SketchCurves {
            sketch,
            curves: ids,
            chain: self.chain,
            reversed: false,
        });
        let sources = equation_sources(ctx, &path, &found);
        // Another component's sketch by its link, which a path of several
        // sources may have (mitcad#8169).
        let placement = ctx.datum_placement(sketch)?;
        Ok(found
            .into_iter()
            .zip(sources)
            .map(|(piece, equation)| Piece {
                name: format!("{sketch}:{}", piece.name),
                what: format!("curve {} of {name} ({sketch})", piece.name),
                key: Some(format!("{sketch}/{}", piece.name)),
                curve: match &placement {
                    Some(transform) => {
                        crate::sketch::project::transform_curve(transform, &piece.curve)
                    }
                    None => piece.curve,
                },
                equation,
            })
            .collect())
    }

    /// The picked edges of a body, named and free, then with Chain
    /// Selection the named edges met end to end where only one continues
    /// the chain, and a free edge's whole opening, each once.
    fn body_pieces<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        body: BodyUid,
        shape: &K::Shape,
        picks: &[&CompositePick],
    ) -> Result<Vec<Piece>, String> {
        let mut named: Vec<Piece> = Vec::new();
        let mut free: Vec<Piece> = Vec::new();
        let mut openings: Vec<OpeningEdgesRef> = Vec::new();
        let mut pieces: Vec<Piece> = Vec::new();
        for pick in picks {
            match pick {
                CompositePick::Edge { edge, .. } => {
                    let curves = edge_curves_of(ctx, body, shape, std::slice::from_ref(edge))
                        .map_err(|e| {
                            crate::notice::FeatureError::new(
                                "a picked edge is no longer on its body: pick the edges again",
                            )
                            .with_detail(agents(&e))
                            .at(NoticePlace::edge(edge.to_string()))
                            .text()
                        })?;
                    for piece in curves {
                        let made = Piece {
                            name: edge.to_string(),
                            what: format!("edge {edge} of {body}"),
                            key: Some(format!("{body}/{edge}")),
                            curve: piece.curve,
                            equation: None,
                        };
                        named.push(made.clone());
                        pieces.push(made);
                    }
                }
                CompositePick::FreeEdges { free_edges, .. } => {
                    ctx.require_surfaces(body, shape)?;
                    for piece in free_pieces(ctx, body, shape, free_edges)? {
                        free.push(piece.clone());
                        pieces.push(piece);
                    }
                    openings.push(OpeningEdgesRef {
                        opening: free_edges.opening.clone(),
                        faces: Vec::new(),
                        at: Vec::new(),
                    });
                }
                _ => {}
            }
        }
        if self.chain {
            if !named.is_empty() {
                let taken: Vec<Curve3> = pieces.iter().map(|p| p.curve.clone()).collect();
                for piece in joined_edges(ctx, shape, &taken)? {
                    pieces.push(Piece {
                        what: format!("edge {} of {body}", piece.name),
                        key: Some(format!("{body}/{}", piece.name)),
                        name: piece.name,
                        curve: piece.curve,
                        equation: None,
                    });
                }
            }
            for opening in &openings {
                for piece in free_pieces(ctx, body, shape, opening)? {
                    if !pieces.iter().any(|p| p.curve == piece.curve) {
                        pieces.push(piece);
                    }
                }
            }
        }
        Ok(pieces)
    }
}

/// The free edges an opening's entry picks, as a path takes them.
fn free_pieces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    opening: &OpeningEdgesRef,
) -> Result<Vec<Piece>, String> {
    let found =
        free_edge_pieces(ctx, body, shape, std::slice::from_ref(opening)).map_err(|e| match e {
            FreeEdgePieces::NoEdges => said(
                "a picked free edge is no longer on its body: pick the edges again",
                format!("the opening picks no free edges of {body}"),
            ),
            FreeEdgePieces::Unnamed => said(
                "a picked free edge bounds a face without a name",
                format!("a free edge of {body} bounds a face without a name"),
            ),
            FreeEdgePieces::Failed(e) => said(
                "a picked free edge is no longer on its body: pick the edges again",
                agents(&e),
            ),
        })?;
    Ok(found
        .into_iter()
        .map(|piece| Piece {
            what: format!("free edge of {} of {body}", piece.name),
            name: piece.name,
            key: None,
            curve: piece.curve,
            equation: None,
        })
        .collect())
}

/// The named edges of `shape` that continue the chain of `taken` end to
/// end, each where it is the only edge that does (an end where two or
/// more meet stops the chain there), in the order they are reached.
fn joined_edges<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    taken: &[Curve3],
) -> Result<Vec<PathCurve>, String> {
    let listed = ctx.kernel.edges(shape).map_err(|e| {
        said(
            "the edges of a picked edge's body cannot be listed for Chain Selection",
            e.to_string(),
        )
    })?;
    let mut candidates: Vec<(PathCurve, [f64; 3], [f64; 3])> = Vec::new();
    for info in listed {
        let Some(name) = info.name else {
            continue;
        };
        let Ok(TopoName::Edge(edge)) = name.parse::<TopoName>() else {
            continue;
        };
        let Ok(curves) = ctx.kernel.curves_of(shape, &TopoName::Edge(edge.clone())) else {
            continue;
        };
        let [curve] = curves.as_slice() else {
            continue;
        };
        let Some((a, b)) = curve_ends(curve) else {
            continue;
        };
        if taken.contains(curve) || candidates.iter().any(|(c, ..)| c.curve == *curve) {
            continue;
        }
        candidates.push((
            PathCurve {
                name: edge.to_string(),
                curve: curve.clone(),
            },
            a,
            b,
        ));
    }
    let mut chain: Vec<([f64; 3], [f64; 3])> = taken.iter().filter_map(curve_ends).collect();
    let mut all_ends: Vec<[f64; 3]> = chain.iter().flat_map(|(a, b)| [*a, *b]).collect();
    all_ends.extend(candidates.iter().flat_map(|(_, a, b)| [*a, *b]));
    let tolerance = mitcad_model_base::curves::join_tolerance_of(all_ends);
    let mut added = Vec::new();
    let mut used = vec![false; candidates.len()];
    loop {
        let ends: Vec<[f64; 3]> = chain.iter().flat_map(|(a, b)| [*a, *b]).collect();
        // The chain's free ends: met by no other end of the chain.
        let free: Vec<[f64; 3]> = ends
            .iter()
            .filter(|p| {
                ends.iter()
                    .filter(|q| distance(**p, **q) <= tolerance)
                    .count()
                    == 1
            })
            .copied()
            .collect();
        let next = free.iter().find_map(|p| {
            let touching: Vec<usize> = (0..candidates.len())
                .filter(|i| {
                    !used[*i]
                        && (distance(candidates[*i].1, *p) <= tolerance
                            || distance(candidates[*i].2, *p) <= tolerance)
                })
                .collect();
            match touching.as_slice() {
                [only] => Some(*only),
                _ => None,
            }
        });
        let Some(i) = next else {
            return Ok(added);
        };
        used[i] = true;
        chain.push((candidates[i].1, candidates[i].2));
        added.push(candidates[i].0.clone());
    }
}

/// A curve feature's whole curve, its pieces in its own order.
fn feature_pieces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    feature: FeatureUid,
) -> Result<Vec<Piece>, String> {
    let name = ctx.feature_name(feature);
    let curve = ctx.feature_curve(feature).map_err(|e| {
        said(
            "a picked curve feature has no curve: it was suppressed, removed or failed",
            format!("{name} ({feature}): {}", agents(&e)),
        )
    })?;
    let equations = curve_sources(ctx, feature).unwrap_or_else(|| vec![None; curve.len()]);
    Ok(curve
        .iter()
        .zip(equations)
        .enumerate()
        .map(|(i, (piece, equation))| Piece {
            name: piece.name.clone(),
            curve: piece.curve.clone(),
            what: format!("piece {} of {name} ({feature})", i + 1),
            key: Some(format!("{feature}#{}", i + 1)),
            equation,
        })
        .collect())
}

// The chain.

/// A point on a curve to mark it: its middle along its points.
fn middle(curve: &Curve3) -> [f64; 3] {
    let line = dense_line(curve);
    along(&line, 0.5)
}

/// The point at `fraction` of a polyline's length.
fn along(line: &[[f64; 3]], fraction: f64) -> [f64; 3] {
    let Some(first) = line.first() else {
        return [0.0; 3];
    };
    let total: f64 = line.windows(2).map(|w| distance(w[0], w[1])).sum();
    let mut left = total * fraction;
    for w in line.windows(2) {
        let step = distance(w[0], w[1]);
        if step >= left && step > 0.0 {
            let t = left / step;
            return std::array::from_fn(|k| w[0][k] + t * (w[1][k] - w[0][k]));
        }
        left -= step;
    }
    *line.last().unwrap_or(first)
}

/// The distance from `p` to a polyline.
fn to_line(p: [f64; 3], line: &[[f64; 3]]) -> f64 {
    if line.len() == 1 {
        return distance(p, line[0]);
    }
    line.windows(2)
        .map(|w| {
            let d = sub(w[1], w[0]);
            let length = dot(d, d);
            let t = if length > 0.0 {
                (dot(sub(p, w[0]), d) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            distance(p, std::array::from_fn(|k| w[0][k] + t * d[k]))
        })
        .fold(f64::INFINITY, f64::min)
}

/// How far a polyline of points on a curve may lie off the curve between
/// its points: a quarter of the most any point lies off the chord of its
/// neighbours (the sagitta of a segment is a quarter of that of two).
fn sagitta(line: &[[f64; 3]]) -> f64 {
    line.windows(3)
        .map(|w| to_line(w[1], &[w[0], w[2]]) / 4.0)
        .fold(0.0, f64::max)
}

/// Points along a curve's interior, evenly by length: what an overlap is
/// looked for at.
const INTERIOR_SAMPLES: usize = 32;

/// Where two pieces overlap: two or more points inside one of them lie on
/// the other. One such point is a crossing or a touch, which is no join
/// and is left to the features that take the curve.
fn overlap(a: &Curve3, b: &Curve3, tolerance: f64) -> Option<[f64; 3]> {
    let la = dense_line(a);
    let lb = dense_line(b);
    let slack = tolerance + sagitta(&la) + sagitta(&lb);
    let lo = |line: &[[f64; 3]], k: usize| line.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
    let hi =
        |line: &[[f64; 3]], k: usize| line.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max);
    if (0..3).any(|k| lo(&la, k) > hi(&lb, k) + slack || lo(&lb, k) > hi(&la, k) + slack) {
        return None;
    }
    let on = |from: &[[f64; 3]], to: &[[f64; 3]]| -> Vec<[f64; 3]> {
        (1..INTERIOR_SAMPLES)
            .map(|k| along(from, k as f64 / INTERIOR_SAMPLES as f64))
            .filter(|p| to_line(*p, to) <= slack)
            .collect()
    };
    for (from, to) in [(&la, &lb), (&lb, &la)] {
        let hits = on(from, to);
        if hits.len() >= 2 {
            return Some(hits[0]);
        }
    }
    None
}

/// The pieces joined into one chain (see the module documentation), in
/// order along it, each running along it; Err in words with the place
/// marked when they do not make one.
fn compose(pieces: Vec<Piece>) -> Result<Vec<Piece>, String> {
    if pieces.is_empty() {
        return Err(said(
            "pick the curves to join",
            "the composite curve has no pieces",
        ));
    }
    // A piece taken twice by what it is: picked twice, or picked and also
    // a piece of a picked curve feature or a chained pick.
    for (j, later) in pieces.iter().enumerate() {
        if let Some(earlier) = pieces[..j]
            .iter()
            .find(|p| p.key.is_some() && p.key == later.key)
        {
            return Err(said_at(
                "the same curve is taken more than once: remove the repeated pick",
                format!("{} is taken twice ({})", later.what, earlier.what),
                [NoticePlace::point(middle(&later.curve))],
            ));
        }
    }
    let paths: Vec<PathCurve> = pieces
        .iter()
        .enumerate()
        .map(|(i, p)| PathCurve {
            name: i.to_string(),
            curve: p.curve.clone(),
        })
        .collect();
    let tolerance = join_tolerance(&paths);
    let ends: Vec<Option<([f64; 3], [f64; 3])>> = pieces
        .iter()
        .map(|p| curve_ends(&p.curve).filter(|(a, b)| distance(*a, *b) > tolerance))
        .collect();
    if pieces.len() == 1 {
        return Ok(pieces);
    }
    if let Some(i) = ends.iter().position(Option::is_none) {
        return Err(said_at(
            "a closed curve can only be a composite curve by itself: remove it or the other \
             curves",
            format!("{} is closed", pieces[i].what),
            [NoticePlace::point(middle(&pieces[i].curve))],
        ));
    }
    let ends: Vec<([f64; 3], [f64; 3])> = ends.into_iter().flatten().collect();
    for (j, b) in pieces.iter().enumerate() {
        for a in &pieces[..j] {
            let Some(at) = overlap(&a.curve, &b.curve, tolerance) else {
                continue;
            };
            let same = |p: &Piece, q: &Piece| {
                let (Some((p0, p1)), Some((q0, q1))) = (curve_ends(&p.curve), curve_ends(&q.curve))
                else {
                    return false;
                };
                let near = |x, y| distance(x, y) <= tolerance;
                (near(p0, q0) && near(p1, q1)) || (near(p0, q1) && near(p1, q0))
            };
            let both = overlap(&b.curve, &a.curve, tolerance).is_some();
            let message = if same(a, b) && both {
                "the same curve is taken more than once: remove the repeated pick"
            } else {
                "two of the curves overlap at the marked place: a composite curve's curves may \
                 meet only at their ends"
            };
            return Err(said_at(
                message,
                format!(
                    "{} and {} overlap at ({:.6}, {:.6}, {:.6})",
                    a.what, b.what, at[0], at[1], at[2]
                ),
                [NoticePlace::point(at)],
            ));
        }
    }
    // The points where ends meet, as `chain_within` finds them.
    let mut nodes: Vec<[f64; 3]> = Vec::new();
    let mut node_of = |p: [f64; 3]| -> usize {
        if let Some(i) = nodes.iter().position(|q| distance(*q, p) <= tolerance) {
            return i;
        }
        nodes.push(p);
        nodes.len() - 1
    };
    let links: Vec<(usize, usize)> = ends
        .iter()
        .map(|(a, b)| (node_of(*a), node_of(*b)))
        .collect();
    for (i, (a, b)) in ends.iter().enumerate() {
        for p in [a, b] {
            let near = nodes
                .iter()
                .filter(|q| distance(**q, *p) <= tolerance)
                .count();
            if near > 1 {
                return Err(said_at(
                    "ends of the curves lie too close together at the marked point to tell which \
                     of them join",
                    format!(
                        "an end of {} at ({:.6}, {:.6}, {:.6}) is within the join tolerance \
                         ({tolerance:e} mm) of ends that are apart",
                        pieces[i].what, p[0], p[1], p[2]
                    ),
                    [NoticePlace::point(*p)],
                ));
            }
        }
    }
    let mut degree = vec![0usize; nodes.len()];
    for (a, b) in &links {
        degree[*a] += 1;
        degree[*b] += 1;
    }
    if let Some(node) = degree.iter().position(|d| *d > 2) {
        let p = nodes[node];
        let meeting: Vec<&str> = links
            .iter()
            .zip(&pieces)
            .filter(|((a, b), _)| *a == node || *b == node)
            .map(|(_, piece)| piece.what.as_str())
            .collect();
        return Err(said_at(
            "the curves do not make one chain: three or more of them meet at the marked point",
            format!(
                "the chain branches at ({:.6}, {:.6}, {:.6}): {}",
                p[0],
                p[1],
                p[2],
                meeting.join(", ")
            ),
            [NoticePlace::point(p)],
        ));
    }
    // The pieces connected through the points where they meet.
    let mut group: Vec<usize> = (0..pieces.len()).collect();
    for (i, (a, b)) in links.iter().enumerate() {
        for (j, (c, d)) in links[..i].iter().enumerate() {
            if a == c || a == d || b == c || b == d {
                let (ri, rj) = (root(&mut group, i), root(&mut group, j));
                group[ri] = rj;
            }
        }
    }
    let first = root(&mut group, 0);
    if let Some(apart) = (0..pieces.len()).find(|i| root(&mut group, *i) != first) {
        // The nearest free ends of the first piece's run and of the others.
        let mut free: Vec<(usize, [f64; 3])> = Vec::new();
        for (i, ((a, b), (p, q))) in links.iter().zip(&ends).enumerate() {
            let r = root(&mut group, i);
            for (node, at) in [(*a, *p), (*b, *q)] {
                if degree[node] == 1 {
                    free.push((r, at));
                }
            }
        }
        let nearest = free
            .iter()
            .filter(|(r, _)| *r == first)
            .flat_map(|(_, p)| {
                free.iter()
                    .filter(|(r, _)| *r != first)
                    .map(move |(_, q)| (distance(*p, *q), *p, *q))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0));
        return Err(match nearest {
            Some((gap, p, q)) => said_at(
                "the curves do not make one chain: there is a gap between them at the marked \
                 ends",
                format!(
                    "the ends at ({:.6}, {:.6}, {:.6}) and ({:.6}, {:.6}, {:.6}) are {gap:e} mm \
                     apart, more than the join tolerance ({tolerance:e} mm)",
                    p[0], p[1], p[2], q[0], q[1], q[2]
                ),
                [NoticePlace::point(p), NoticePlace::point(q)],
            ),
            None => said_at(
                "the curves do not make one chain: they make separate loops",
                format!(
                    "{} does not join the loop of {}",
                    pieces[apart].what, pieces[0].what
                ),
                [NoticePlace::point(middle(&pieces[apart].curve))],
            ),
        });
    }
    let ordered = chain_within(paths, tolerance)?;
    let mut pieces: Vec<Option<Piece>> = pieces.into_iter().map(Some).collect();
    ordered
        .into_iter()
        .map(|path| {
            let i: usize = path
                .name
                .parse()
                .map_err(|_| format!("a piece of the chain is unknown: {}", path.name))?;
            let mut piece = pieces
                .get_mut(i)
                .and_then(Option::take)
                .ok_or_else(|| format!("a piece of the chain is taken twice: {i}"))?;
            piece.curve = path.curve;
            Ok(piece)
        })
        .collect()
}

/// The first piece of the group of pieces `i` is in (a union-find's
/// root), its path halved on the way.
fn root(group: &mut [usize], mut i: usize) -> usize {
    while group[i] != i {
        group[i] = group[group[i]];
        i = group[i];
    }
    i
}

/// The chain the other way: its last piece first, each piece turned. A
/// closed chain starts where it did.
fn backwards(pieces: Vec<Piece>) -> Vec<Piece> {
    pieces
        .into_iter()
        .rev()
        .map(|mut piece| {
            piece.curve = reversed(piece.curve);
            piece
        })
        .collect()
}

impl<K: Kernel> Evaluate<K> for CompositeCurveDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let pieces = self.pieces(ctx, &mut |ctx, body| ctx.body(body))?;
        let mut chain = compose(pieces)?;
        if self.reversed {
            chain = backwards(chain);
        }
        let uid = ctx.uid;
        let equations: Vec<Option<EquationSource>> = chain.iter().map(|p| p.equation).collect();
        let curve = chain
            .into_iter()
            .enumerate()
            .map(|(i, piece)| PathCurve {
                name: format!("{uid}:curve{}", i + 1),
                curve: piece.curve,
            })
            .collect();
        Ok(FeatureOutput {
            extras: Extras {
                curve_equations: equations.iter().any(Option::is_some).then_some(equations),
                ..Extras::of_curve(curve)
            },
            ..FeatureOutput::default()
        })
    }
}

/// How a curve runs (mitcad#3866: the Composite Curve panel's readout and
/// its start marker): its length along its pieces, whether it closes,
/// where it starts and ends and its direction at the start.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CurveRun {
    pub length: f64,
    pub closed: bool,
    pub start: [f64; 3],
    /// The unit tangent at the start, along the curve.
    pub direction: [f64; 3],
    pub end: [f64; 3],
    pub pieces: usize,
}

/// [`CurveRun`] of a feature's curve, its pieces in order along it; None
/// for no pieces.
pub fn curve_run(curve: &[PathCurve]) -> Option<CurveRun> {
    let first = dense_line(&curve.first()?.curve);
    let last = dense_line(&curve.last()?.curve);
    let start = *first.first()?;
    let end = *last.last()?;
    let ahead = first.iter().find(|p| distance(**p, start) > 0.0).copied()?;
    Some(CurveRun {
        length: super::path::piece_lengths(curve).iter().sum(),
        closed: mitcad_model_base::curves::is_closed(curve),
        start,
        direction: unit(sub(ahead, start))?,
        end,
        pieces: curve.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: [f64; 3], b: [f64; 3], what: &str) -> Piece {
        Piece {
            name: what.to_owned(),
            curve: Curve3::Line { start: a, end: b },
            what: what.to_owned(),
            key: Some(what.to_owned()),
            equation: None,
        }
    }

    fn ends(chain: &[Piece]) -> Vec<([f64; 3], [f64; 3])> {
        chain
            .iter()
            .map(|p| curve_ends(&p.curve).expect("open"))
            .collect()
    }

    fn message(error: &str) -> String {
        crate::notice::FeatureError::from_text(error)
            .message
            .clone()
    }

    /// Three lines of an L with a leg: a, b, c from (0,0,0) to (10,0,0) to
    /// (10,10,0) to (10,10,10).
    fn leg() -> Vec<Piece> {
        vec![
            line([0.0; 3], [10.0, 0.0, 0.0], "a"),
            line([10.0, 0.0, 0.0], [10.0, 10.0, 0.0], "b"),
            line([10.0, 10.0, 0.0], [10.0, 10.0, 10.0], "c"),
        ]
    }

    #[test]
    fn the_first_piece_sets_the_start_and_the_direction() {
        // The first piece ends the chain: from its free end.
        let chain = compose(leg()).unwrap();
        assert_eq!(chain[0].what, "a");
        assert_eq!(ends(&chain)[0].0, [0.0; 3]);
        // The last piece first: from its free end, so the chain runs back.
        let mut picks = leg();
        picks.rotate_left(2);
        let chain = compose(picks).unwrap();
        assert_eq!(
            chain.iter().map(|p| p.what.as_str()).collect::<Vec<_>>(),
            ["c", "b", "a"]
        );
        assert_eq!(ends(&chain)[0].0, [10.0, 10.0, 10.0]);
        // An interior piece first: along its own direction.
        let mut picks = leg();
        picks.swap(0, 1);
        let chain = compose(picks).unwrap();
        assert_eq!(ends(&chain)[0].0, [0.0; 3]);
        let mut picks = leg();
        picks.swap(0, 1);
        picks[0].curve = reversed(picks[0].curve.clone());
        let chain = compose(picks).unwrap();
        assert_eq!(ends(&chain)[0].0, [10.0, 10.0, 10.0]);
    }

    #[test]
    fn the_same_geometry_whatever_the_order() {
        let reference = compose(leg()).unwrap();
        let mut picks = leg();
        picks.reverse();
        let chain = backwards(compose(picks).unwrap());
        assert_eq!(ends(&chain), ends(&reference));
    }

    #[test]
    fn a_closed_chain_reversed_keeps_its_start() {
        let mut square = leg();
        square[2] = line([10.0, 10.0, 0.0], [0.0, 10.0, 0.0], "c");
        // Its last end 1e-7 off the first start: within the tolerance.
        square.push(line([0.0, 10.0, 0.0], [0.0, 1e-7, 0.0], "d"));
        let chain = compose(square).unwrap();
        let path: Vec<PathCurve> = chain
            .iter()
            .map(|p| PathCurve {
                name: p.what.clone(),
                curve: p.curve.clone(),
            })
            .collect();
        let run = curve_run(&path).unwrap();
        assert!(run.closed);
        assert_eq!(run.start, [0.0; 3]);
        assert!((run.length - 40.0).abs() < 1e-6);
        let back = backwards(chain);
        let start = ends(&back)[0].0;
        assert!(distance(start, [0.0; 3]) < 1e-6, "{start:?}");
        assert_eq!(back[0].what, "d");
    }

    #[test]
    fn gaps_branches_overlaps_and_repeats_are_refused() {
        // A gap of 0.1 mm.
        let mut gap = leg();
        gap[1] = line([10.0, 0.1, 0.0], [10.0, 10.0, 0.0], "b");
        let error = compose(gap).unwrap_err();
        assert!(message(&error).contains("gap"), "{error}");
        // Within the join tolerance: joined, the pieces as they are.
        let mut near = leg();
        near[1] = line([10.0, 1e-7, 0.0], [10.0, 10.0, 0.0], "b");
        let chain = compose(near).unwrap();
        assert_eq!(ends(&chain)[1].0, [10.0, 1e-7, 0.0]);
        // A branch.
        let mut branch = leg();
        branch.push(line([10.0, 0.0, 0.0], [20.0, 0.0, 0.0], "d"));
        let error = compose(branch).unwrap_err();
        assert!(message(&error).contains("three or more"), "{error}");
        // An overlap: a line along part of another.
        let mut over = leg();
        over.push(line([2.0, 0.0, 0.0], [5.0, 0.0, 0.0], "d"));
        let error = compose(over).unwrap_err();
        assert!(message(&error).contains("overlap"), "{error}");
        // The same line twice under two names.
        let mut twice = leg();
        twice.push(line([10.0, 10.0, 0.0], [10.0, 0.0, 0.0], "e"));
        let error = compose(twice).unwrap_err();
        assert!(message(&error).contains("more than once"), "{error}");
        // The same pick twice.
        let mut repeated = leg();
        repeated.push(line([0.0; 3], [10.0, 0.0, 0.0], "a"));
        let error = compose(repeated).unwrap_err();
        assert!(message(&error).contains("more than once"), "{error}");
        // A crossing inside two pieces is no join and no overlap: the X
        // makes two chains.
        let cross = vec![
            line([0.0; 3], [10.0, 10.0, 0.0], "a"),
            line([0.0, 10.0, 0.0], [10.0, 0.0, 0.0], "b"),
        ];
        let error = compose(cross).unwrap_err();
        assert!(message(&error).contains("gap"), "{error}");
        // A crossing inside a chain is left to the features that take it.
        let mut crossing = leg();
        crossing[2] = line([10.0, 10.0, 0.0], [5.0, -5.0, 0.0], "c");
        assert!(compose(crossing).is_ok());
    }

    #[test]
    fn picks_read_and_write_in_their_forms() {
        let def: CompositeCurveDef = serde_json::from_value(serde_json::json!({
            "curves": [
                {"sketch": "F1", "curve": "c3"},
                {"feature": "F4"},
                {"body": "F2.b0", "edge": "E{F2:top|F2:side0}"},
                {"sketch": "F1", "curve": "c5"},
            ],
            "chain": true
        }))
        .unwrap();
        assert_eq!(def.curves.len(), 4);
        // The sketch's two picks are one source, first picked first.
        let sources = def.sources();
        assert_eq!(sources.len(), 3);
        assert_eq!(sources[0].0, Source::Sketch("F1".parse().unwrap()));
        assert_eq!(sources[0].1.len(), 2);
        let written = serde_json::to_value(&def).unwrap();
        assert_eq!(written["curves"][0]["curve"], "c3");
        assert_eq!(written["curves"][1]["feature"], "F4");
        assert!(written.get("reversed").is_none());
        let back: CompositeCurveDef = serde_json::from_value(written).unwrap();
        assert_eq!(back, def);
        let wrong = serde_json::from_value::<CompositeCurveDef>(
            serde_json::json!({"curves": [{"plane": "xy"}]}),
        );
        assert!(
            wrong
                .unwrap_err()
                .to_string()
                .contains("composite curve's pick")
        );
    }
}
