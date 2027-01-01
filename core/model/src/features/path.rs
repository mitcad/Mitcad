// SPDX-License-Identifier: MIT
//! Paths of the sweep family (F3): what a sweep or a pipe runs along, a
//! sweep's guide rail, a loft's centre line and rails, and the curves of
//! ribs and webs. A path is curves of a sketch (S1's entity ids, the
//! sketch-curves form of [`GeomRef`](super::GeomRef)) or a [`PathRef`]:
//!
//! | JSON | Meaning |
//! |---|---|
//! | `{"sketch": "F1", "curves": ["c1", "c2"]}` | the curves, in any order, joined end to end |
//! | `{"sketch": "F1", "curves": ["c1"], "chain": true}` | also every curve joined to them end to end (chain selection; construction curves only when listed) |
//! | `{"sketch": "F1", "curves": ["c1", "c2"], "reversed": true}` | the same curves, the other way (mitcad#1550) |
//! | `{"sketch": "F1", "curve": "c1"}` | one curve ([`PathRef`]) |
//! | `{"body": "F2.b0", "edges": ["E{…}", …]}` | connected edges of a body ([`PathRef`]) |
//! | `{"start": [x, y, z], "end": [x, y, z]}` | a fixed line ([`PathRef`]) |
//! | `{"feature": "F5"}` | the curve of an Intersection Curve (mitcad#1405, [`PathRef`]) |
//! | `{"spatial_sketch": "F3", "curves": ["c3", "c6"], "reversed": false}` | curves of a 3D sketch (mitcad#1523, [`SpatialPath`]) |
//! | `{"joined": [{"sketch": "F1", "curve": "c8"}, {"feature": "F3"}]}` | connected curves of several sources, a Sweep's path only (mitcad#8169, [`JoinedPath`]) |
//!
//! Evaluation gives the curves in model space in order along the path,
//! each running along it ([`PathCurve`]). The path starts at the free end
//! of the first listed curve when that curve ends the chain; otherwise it
//! runs along the first listed curve's own direction (a closed chain from
//! that curve's start). `reversed` runs it the other way: a 3D sketch
//! turned back into 2D keeps its paths' direction with it where the chain
//! of their curves would run the other way (mitcad#1550). A path may not
//! branch. Ends join within `curves::join_tolerance`, by the pieces' size
//! wherever they lie (mitcad#3563). A 3D sketch's path is ordered by the sketch's joints and runs
//! along its first curve's own direction, or against it
//! (`spatial_path.rs`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use mitcad_vec3::distance;

// The curves' plain geometry, below the model (mitcad#777).
use super::composite_curve::{CompositePick, JoinedPath};
use super::geom_ref::PathRef;
use super::sheet_edges::OpeningEdgesRef;
use super::spatial_path::SpatialPath;
use super::{CheckContext, EvalContext, FeatureDef, References, SketchDef, SketchOutput, is_false};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::{Curve3, Kernel};
use crate::notice::FeatureError;
use crate::profile::SketchFrame;
use crate::sketch::geometry::Curve2;
use crate::sweeps::PathCurve;
use crate::topo::{EdgeName, TopoName};
pub(crate) use mitcad_model_base::curves::{
    bspline_point, conic_point, curve_ends, helix_point, is_closed, reversed, reversed_path,
};
use mitcad_model_base::curves::{end_tangents, join_tolerance, join_tolerance_of};

const TAU: f64 = std::f64::consts::TAU;

/// Curves of a sketch (see the module documentation).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchCurves {
    pub sketch: FeatureUid,
    #[serde(with = "curves_serde")]
    pub curves: Vec<EntityUid>,
    /// Adds the curves joined to them end to end.
    #[serde(default, skip_serializing_if = "is_false")]
    pub chain: bool,
    /// Runs the other way from the chain of the curves (mitcad#1550): a
    /// path only, not the curves as a set.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reversed: bool,
}

/// A path: curves of a sketch, a [`PathRef`] (edges of a body, one
/// sketch curve, a fixed line), or curves of a 3D sketch.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CurvePath {
    Sketch(SketchCurves),
    Path(PathRef),
    /// Curves of a 3D sketch (mitcad#1523).
    Spatial(SpatialPath),
    /// Connected curves of several sources: a Sweep's path only
    /// (mitcad#8169).
    Joined(JoinedPath),
}

impl<'de> Deserialize<'de> for CurvePath {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let value = Value::deserialize(deserializer)?;
        if value.get("spatial_sketch").is_some() {
            serde_json::from_value(value)
                .map(Self::Spatial)
                .map_err(D::Error::custom)
        } else if value.get("joined").is_some() {
            serde_json::from_value(value)
                .map(Self::Joined)
                .map_err(D::Error::custom)
        } else if value.get("curves").is_some() || value.get("chain").is_some() {
            serde_json::from_value(value)
                .map(Self::Sketch)
                .map_err(D::Error::custom)
        } else {
            PathRef::from_value(value)
                .map(Self::Path)
                .map_err(D::Error::custom)
        }
    }
}

/// Curve ids in files and commands: `["c1", "c2"]`.
pub(crate) mod curves_serde {
    use serde::Deserialize;

    use crate::ids::EntityUid;

    pub fn serialize<S: serde::Serializer>(ids: &[EntityUid], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(ids.iter().map(|id| id.curve_name()))
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<EntityUid>, D::Error> {
        Vec::<String>::deserialize(d)?
            .iter()
            .map(|n| EntityUid::parse_curve(n).map_err(serde::de::Error::custom))
            .collect()
    }
}

/// Curves of a 3D sketch named in a planar sketch's form where that form
/// means a path (mitcad#1527, mitcad#1550): a path takes a 3D sketch's
/// curves in the typed form ([`SpatialPath`], `{"spatial_sketch": ...}`).
/// The inputs that grow from curves in their sketch's plane (thin walls,
/// ribs and webs, curves swept or extruded as a surface) take a 3D
/// sketch's curves in this form ([`SketchCurves::check_in_plane`]). Ok for
/// any other feature, which [`CheckContext::sketch`] then tells.
pub(crate) fn not_spatial(ctx: &CheckContext<'_>, sketch: FeatureUid) -> Result<(), String> {
    match ctx.feature(sketch) {
        Ok(entry) if matches!(entry.def, FeatureDef::SpatialSketch(_)) => Err(format!(
            "{} ({sketch}) is a 3D sketch: as a path its curves are \
             {{\"spatial_sketch\": \"{sketch}\", \"curves\": [...]}}",
            entry.name
        )),
        _ => Ok(()),
    }
}

/// The listed curves of the 3D sketch `def` (named `name`) that the
/// planar output of its sketch plane (`solved`, mitcad#1550) does not
/// have: those that do not lie in its sketch plane, refused naming the
/// sketch and the curves.
fn off_the_plane(
    def: &super::spatial_sketch::SpatialSketchDef,
    curves: &[EntityUid],
    solved: &crate::sketch::solve::Solved,
    name: &str,
) -> Result<(), String> {
    let off: Vec<String> = curves
        .iter()
        .filter(|id| def.curve(**id).is_some() && !solved.curves.contains_key(*id))
        .map(|id| id.curve_name())
        .collect();
    // Whole messages for one curve and several (mitcad#1644): in words for
    // a person, the curves' ids for agents.
    match off.as_slice() {
        [] => Ok(()),
        [one] => Err(crate::notice::said(
            format!(
                "a curve of {name} does not lie in its sketch plane: walls and surfaces grow \
                 from a 3D sketch's curves in its sketch plane"
            ),
            format!(
                "{name}'s {one} does not lie in its sketch plane: walls and surfaces grow from \
                 a 3D sketch's curves in its sketch plane"
            ),
        )),
        _ => Err(crate::notice::said(
            format!(
                "{} curves of {name} do not lie in its sketch plane: walls and surfaces grow \
                 from a 3D sketch's curves in its sketch plane",
                off.len()
            ),
            format!(
                "{name}'s curves {} do not lie in its sketch plane: walls and surfaces grow \
                 from a 3D sketch's curves in its sketch plane",
                off.join(", ")
            ),
        )),
    }
}

impl SketchCurves {
    pub fn add_references(&self, references: &mut References) {
        references.feature(self.sketch);
    }

    /// Curves of a sketch before the feature, or of one a replacement does
    /// not have ([`FeatureUid::MISSING`], mitcad#7075), which the evaluation
    /// reports.
    pub fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.curves.is_empty() {
            return Err("no curves selected".to_owned());
        }
        if self.sketch.is_missing() {
            return Ok(());
        }
        not_spatial(ctx, self.sketch)?;
        let (entry, def) = ctx.sketch(self.sketch)?;
        for (i, curve) in self.curves.iter().enumerate() {
            if self.curves[..i].contains(curve) {
                return Err(format!(
                    "curve {} is listed more than once",
                    curve.curve_name()
                ));
            }
            if !def.entity(*curve).is_some_and(|e| !e.is_point()) {
                return Err(format!(
                    "{} has no curve {}",
                    entry.name,
                    curve.curve_name()
                ));
            }
        }
        Ok(())
    }

    /// [`Self::check`] for the inputs that take curves of a 3D sketch in
    /// this form too (mitcad#1550): curves that lie anywhere in space, as a
    /// set rather than a path (a boundary surface's curves, a surface
    /// loft's sections of curves, an Intersection Curve's chains). Chain
    /// selection in a 3D sketch adds the curves joined to them at the
    /// sketch's joints ([`super::spatial_path`]).
    pub fn check_any(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if let Ok(entry) = ctx.feature(self.sketch)
            && let FeatureDef::SpatialSketch(def) = &entry.def
        {
            return super::spatial_path::check_curves(def, &self.curves, &entry.name);
        }
        self.check(ctx)
    }

    /// [`Self::check`] for the inputs that grow from curves in their
    /// sketch's plane (a rib's or a web's curves, thin walls along curves,
    /// the curves a surface extrusion, revolution or sweep sweeps): a
    /// planar sketch's curves, or a 3D sketch's (mitcad#1550), as its
    /// profiles are taken. A 3D sketch's must lie in its sketch plane when
    /// the feature is evaluated ([`Self::curves_on`] refuses the others,
    /// naming the sketch); its reference curves are refused here.
    pub fn check_in_plane(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if let Ok(entry) = ctx.feature(self.sketch)
            && let FeatureDef::SpatialSketch(def) = &entry.def
        {
            return super::spatial_path::check_curves(def, &self.curves, &entry.name);
        }
        // A sketch on a curved face's curves lie on the face (mitcad#1768).
        if let Ok((entry, def)) = ctx.sketch(self.sketch)
            && def.plane.is_developed()
        {
            return Err(format!(
                "{} lies on a curved face: its curves lie in no plane",
                entry.name
            ));
        }
        self.check(ctx)
    }

    /// The sketch's frame and the curves in model space, the listed ones
    /// first in their order, then those `chain` adds. A 3D sketch's
    /// ([`Self::check_any`]): its support frame and its curves where it
    /// has them now.
    pub fn curves<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<(SketchFrame, Vec<PathCurve>), String> {
        if matches!(
            ctx.env.feature(self.sketch).map(|f| &f.def),
            Some(FeatureDef::SpatialSketch(_))
        ) {
            return super::spatial_path::curve_set(ctx, self.sketch, &self.curves, self.chain);
        }
        // A sketch on a curved face's: its curves on the face (mitcad#1768).
        let output = ctx.sketch(self.sketch)?;
        if output.developed.is_some() {
            let frame = output.frame;
            return Ok((frame, self.curves_on(ctx, &frame)?));
        }
        self.in_plane(ctx)
    }

    /// [`Self::curves`] in the feature's coordinates (mitcad#7076): the
    /// frame and the curves moved by the link the feature's `datum_links`
    /// keep for the sketch, as a path along them is
    /// ([`CurvePath::resolve_linked`]); as they are without one.
    pub(crate) fn curves_in_place<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<(SketchFrame, Vec<PathCurve>), String> {
        let (frame, pieces) = self.curves(ctx)?;
        Ok(match ctx.datum_placement(self.sketch)? {
            Some(transform) => (
                transform.apply_frame(&frame),
                placed_pieces(pieces, &transform),
            ),
            None => (frame, pieces),
        })
    }

    /// The sketch's frame and the curves in its plane in model space, the
    /// listed ones first in their order, then those `chain` adds: what
    /// grows from curves in their sketch's plane takes
    /// ([`Self::check_in_plane`]). A 3D sketch's are its curves in its
    /// sketch plane, in the planar form its profiles have (mitcad#1550).
    pub fn in_plane<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<(SketchFrame, Vec<PathCurve>), String> {
        let output = ctx.sketch(self.sketch)?;
        // A sketch on a curved face's curves lie in no plane (mitcad#1768).
        if output.developed.is_some() {
            return Err(format!(
                "{} lies on a curved face: its curves lie in no plane",
                ctx.feature_name(self.sketch)
            ));
        }
        let frame = output.frame;
        Ok((frame, self.curves_on(ctx, &frame)?))
    }

    /// Whether these are curves of a 3D sketch and one or more of the
    /// listed ones do not lie in its sketch plane (mitcad#2829): what only
    /// a surface extrusion along a direction of its own takes, each curve
    /// where it lies ([`Self::curves`]; `chain` then adds the curves joined
    /// at the sketch's joints in space). A listed reference curve
    /// (mitcad#2856) is taken where its source lies, so it counts as out of
    /// the plane wherever it is.
    pub(crate) fn leaves_plane<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<bool, String> {
        let Some(FeatureDef::SpatialSketch(def)) = ctx.env.feature(self.sketch).map(|f| &f.def)
        else {
            return Ok(false);
        };
        if self
            .curves
            .iter()
            .any(|id| def.curve(*id).is_some_and(|c| c.is_reference()))
        {
            return Ok(true);
        }
        let output = ctx.sketch(self.sketch)?;
        Ok(self
            .curves
            .iter()
            .any(|id| !output.solved.curves.contains_key(id)))
    }

    /// The curves a surface extrusion along a direction of its own
    /// extrudes where they lie (mitcad#2829, [`Self::leaves_plane`]): a 3D
    /// sketch's listed curves in the feature's coordinates, moved by the
    /// link its profiles are seen through (mitcad#7076), its listed
    /// reference curves too (mitcad#2856: each its source's curve), then
    /// with `chain` those joined to them at the sketch's joints.
    pub(crate) fn in_space<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<Vec<PathCurve>, String> {
        let (_, pieces) =
            super::spatial_path::wall_set(ctx, self.sketch, &self.curves, self.chain)?;
        Ok(match ctx.datum_placement(self.sketch)? {
            Some(transform) => placed_pieces(pieces, &transform),
            None => pieces,
        })
    }

    /// [`Self::check_in_plane`] for a surface extrusion along a direction
    /// of its own (mitcad#2856): a 3D sketch's listed reference curves are
    /// taken too, each extruded where its source's curve lies.
    pub fn check_in_space(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if let Ok(entry) = ctx.feature(self.sketch)
            && let FeatureDef::SpatialSketch(def) = &entry.def
        {
            return super::spatial_path::check_wall_curves(def, &self.curves, &entry.name);
        }
        self.check_in_plane(ctx)
    }

    /// [`Self::in_plane`] with the sketch placed by `frame` (its own frame
    /// moved, as a pattern's copy moves it). A 3D sketch's curves out of
    /// its sketch plane are refused, naming the sketch (mitcad#1550).
    pub(crate) fn curves_on<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        frame: &SketchFrame,
    ) -> Result<Vec<PathCurve>, String> {
        let output = ctx.sketch(self.sketch)?;
        let name = ctx.feature_name(self.sketch);
        if let Some(FeatureDef::SpatialSketch(def)) = ctx.env.feature(self.sketch).map(|f| &f.def) {
            off_the_plane(def, &self.curves, &output.solved, &name)?;
        }
        let construction = if self.chain {
            construction_curves(ctx, self.sketch)
        } else {
            BTreeSet::new()
        };
        self.pieces_of(
            &output.solved,
            frame,
            output.developed.as_deref(),
            &construction,
            &name,
        )
    }

    /// The pieces of [`Self::curves_on`] from a solved sketch: the listed
    /// curves first in their order, then those `chain` adds, `construction`
    /// left out; `name` is the sketch's, for messages.
    /// A sketch on a curved face's curves (`developed`) lie on the face
    /// (mitcad#1768).
    fn pieces_of(
        &self,
        solved: &crate::sketch::solve::Solved,
        frame: &SketchFrame,
        developed: Option<&crate::developed::Development>,
        construction: &BTreeSet<EntityUid>,
        name: &str,
    ) -> Result<Vec<PathCurve>, String> {
        for id in &self.curves {
            if !solved.curves.contains_key(id) {
                return Err(format!("{name} has no curve {}", id.curve_name()));
            }
        }
        let mut ids = self.curves.clone();
        if self.chain {
            let candidates: Vec<(EntityUid, &Curve2)> = solved
                .curves
                .iter()
                .filter(|(id, _)| !construction.contains(id) && !ids.contains(id))
                .map(|(id, c)| (*id, c))
                .collect();
            ids.extend(joined(&ids, solved, &candidates));
        }
        // A curve the same as an earlier one (an edge projected twice,
        // mitcad#741) is one piece: two would branch at its ends. The same
        // within the join tolerance, by the curves' size wherever they lie
        // (mitcad#3563: a share of the coordinates, 215 mm 215 km from the
        // origin, made 10 mm lines there one).
        let tolerance = join_tolerance_of(
            ids.iter()
                .filter_map(|id| solved.curves[id].ends())
                .flat_map(|(a, b)| [[a[0], a[1], 0.0], [b[0], b[1], 0.0]]),
        );
        let mut distinct: Vec<EntityUid> = Vec::new();
        for id in ids {
            if !distinct.iter().any(|k| {
                mitcad_sketch::internal::same_curve(
                    &solved.curves[k],
                    &solved.curves[&id],
                    tolerance,
                )
            }) {
                distinct.push(id);
            }
        }
        let ids = distinct;
        let pieces = ids
            .iter()
            .map(|id| PathCurve {
                name: id.curve_name(),
                curve: match developed {
                    Some(development) => super::developed::curve3(development, &solved.curves[id]),
                    None => curve3(frame, &solved.curves[id]),
                },
            })
            .collect();
        Ok(pieces)
    }
}

/// The construction curves of a sketch, which chained selection skips.
pub(crate) fn construction_curves<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    sketch: FeatureUid,
) -> BTreeSet<EntityUid> {
    ctx.env
        .features
        .iter()
        .find(|f| f.uid == sketch)
        .map(|f| match &f.def {
            FeatureDef::Sketch(def) => def
                .entities
                .iter()
                .filter(|e| e.construction)
                .map(|e| e.id)
                .collect(),
            // A 3D sketch's (mitcad#1550).
            FeatureDef::SpatialSketch(def) => def
                .curves
                .iter()
                .filter(|c| c.construction)
                .map(|c| c.id)
                .collect(),
            _ => BTreeSet::new(),
        })
        .unwrap_or_default()
}

/// The candidates joined to the curves end to end, directly or through
/// other candidates, in the order they are reached.
fn joined(
    seeds: &[EntityUid],
    solved: &crate::sketch::solve::Solved,
    candidates: &[(EntityUid, &Curve2)],
) -> Vec<EntityUid> {
    let mut ends: Vec<[f64; 2]> = Vec::new();
    for id in seeds {
        if let Some((a, b)) = solved.curves.get(id).and_then(Curve2::ends) {
            ends.extend([a, b]);
        }
    }
    // By the curves' size wherever the sketch has them (mitcad#3563).
    let tolerance = join_tolerance_of(
        candidates
            .iter()
            .filter_map(|(_, curve)| curve.ends())
            .flat_map(|(a, b)| [[a[0], a[1], 0.0], [b[0], b[1], 0.0]]),
    );
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) <= tolerance;
    let mut added = Vec::new();
    let mut taken = vec![false; candidates.len()];
    loop {
        let mut grew = false;
        for (i, (id, curve)) in candidates.iter().enumerate() {
            let Some((a, b)) = curve.ends() else {
                continue;
            };
            if taken[i] || !ends.iter().any(|e| near(*e, a) || near(*e, b)) {
                continue;
            }
            taken[i] = true;
            grew = true;
            ends.extend([a, b]);
            added.push(*id);
        }
        if !grew {
            return added;
        }
    }
}

/// What the geometry says where a sweep or pipe is not built and its profile
/// reaches the center of a bend of the path (mitcad#6957;
/// `geometry/src/bend_reach.cpp`, `bend_refusal`): the words between the
/// profile's reach and the bend's radius. Taken from the whole message of
/// [`GEOMETRY_REFUSALS`](super::sweep::GEOMETRY_REFUSALS), so that they are
/// no message of their own in the list of the model's messages.
pub(crate) fn bend_of_path() -> &'static str {
    super::sweep::GEOMETRY_REFUSALS[0]
        .split("{}\u{a0}mm")
        .nth(1)
        .expect("the refusal has two lengths")
}

/// Whether a geometry error says that the profile reaches the center of a
/// bend of the path.
pub(crate) fn reaches_a_bend(error: &str) -> bool {
    error.contains(bend_of_path())
}

/// Such an error with the bend's curve named after it
/// ([`CurvePath::curve_in_words`]).
pub(crate) fn bend_named(error: &str, curve: &str) -> String {
    FeatureError::from_text(error)
        .suffixed(&format!(", at {curve}"))
        .into()
}

impl CurvePath {
    /// Warns that the solid `tool` swept along the path passes through itself
    /// where the geometry notes it (mitcad#7054,
    /// [`GEOMETRY_NOTES`](super::sweep::GEOMETRY_NOTES)), a bend named after
    /// its curve as in a refusal ([`bend_named`]).
    pub(crate) fn warn_folds<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>, tool: &K::Shape) {
        let mut places = ctx.kernel.note_places(tool).into_iter();
        for note in ctx.kernel.notes(tool) {
            let mut said = note;
            if reaches_a_bend(&said) {
                said.push_str(", at ");
                said.push_str(&self.curve_in_words(ctx));
            }
            ctx.warn_at(said, places.next().unwrap_or_default());
        }
    }

    /// A curve of the path for a message a person reads (mitcad#1612: no
    /// sketch ids or edge names): a curve of the sketch by the sketch's
    /// name (`a curve of Sketch2`), an edge of the path, or a piece of the
    /// path.
    pub(crate) fn curve_in_words<K: Kernel>(&self, ctx: &EvalContext<'_, K>) -> String {
        match self {
            Self::Sketch(SketchCurves { sketch, .. })
            | Self::Spatial(SpatialPath { sketch, .. })
            | Self::Path(
                PathRef::SketchCurve { sketch, .. } | PathRef::SketchCurves { sketch, .. },
            ) => format!("a curve of {}", ctx.feature_name(*sketch)),
            Self::Path(PathRef::Edges { .. }) => "an edge of the path".to_owned(),
            Self::Path(_) | Self::Joined(_) => "a piece of the path".to_owned(),
        }
    }

    pub fn add_references(&self, references: &mut References) {
        match self {
            Self::Sketch(curves) => curves.add_references(references),
            Self::Path(path) => path.add_to(references),
            Self::Spatial(path) => path.add_references(references),
            Self::Joined(path) => path.add_references(references),
        }
    }

    pub fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        // A planar path's form naming a 3D sketch (mitcad#1523): the typed
        // form is the one that takes its curves.
        if let Self::Sketch(SketchCurves { sketch, .. })
        | Self::Path(
            PathRef::SketchCurve { sketch, .. } | PathRef::SketchCurves { sketch, .. },
        ) = self
            && let Ok(entry) = ctx.feature(*sketch)
            && matches!(entry.def, FeatureDef::SpatialSketch(_))
        {
            return Err(format!(
                "{} ({sketch}) is a 3D sketch: its curves are a path as {{\"spatial_sketch\": \
                 \"{sketch}\", \"curves\": [...]}}",
                entry.name
            ));
        }
        match self {
            Self::Sketch(curves) => curves.check(ctx),
            Self::Path(path) => path.check(ctx),
            Self::Spatial(path) => path.check(ctx),
            // (A Sweep checks its own path of them.)
            Self::Joined(_) => Err(crate::notice::said(
                "curves of several sources are one path for a Sweep's Path only: join them with \
                 Composite Curve, then pick that one curve",
                "{\"joined\": [...]} is taken as a sweep's `path` only",
            )),
        }
    }

    /// The 3D sketch this path runs along (mitcad#1523), if any.
    pub fn spatial(&self) -> Option<&SpatialPath> {
        match self {
            Self::Spatial(path) | Self::Path(PathRef::Spatial(path)) => Some(path),
            _ => None,
        }
    }

    /// The planar or 3D sketch whose curves the path runs along, if any.
    pub fn curve_sketch(&self) -> Option<FeatureUid> {
        match self {
            Self::Sketch(curves) => Some(curves.sketch),
            Self::Path(
                PathRef::SketchCurve { sketch, .. } | PathRef::SketchCurves { sketch, .. },
            ) => Some(*sketch),
            Self::Spatial(path) | Self::Path(PathRef::Spatial(path)) => Some(path.sketch),
            Self::Path(_) | Self::Joined(_) => None,
        }
    }

    /// The feature whose curves the path runs along and which a feature's
    /// `datum_links` may link to another component (mitcad#4183,
    /// mitcad#5438): a planar or 3D sketch, or a curve feature
    /// (`{"feature": "F5"}`); None for edges, fixed lines and curves and a
    /// helix.
    pub fn linkable_feature(&self) -> Option<FeatureUid> {
        match self {
            Self::Path(PathRef::FeatureCurve(feature)) => Some(*feature),
            path => path.curve_sketch(),
        }
    }

    /// Whether `datum_links` may link `feature` for this path:
    /// [`Self::linkable_feature`], or one of the several a path of several
    /// sources takes curves of (mitcad#8169).
    pub fn links_feature(&self, feature: FeatureUid) -> bool {
        match self {
            Self::Joined(path) => path.features().contains(&feature),
            path => path.linkable_feature() == Some(feature),
        }
    }

    /// [`Self::resolve`] in the feature's coordinates when the curves are
    /// another component's (mitcad#4183, mitcad#5438): a sketch's or a 3D
    /// sketch's curves, which `resolve` gives in the sketch's component's
    /// coordinates, moved by the sketch's link in the evaluation's
    /// `datum_links` ([`EvalContext::datum_placement`]); a curve feature's
    /// moved by its link already ([`EvalContext::feature_curve`]). Without a
    /// link, as `resolve`.
    pub fn resolve_linked<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<Vec<PathCurve>, String> {
        let pieces = self.resolve(ctx)?;
        let Some(sketch) = self.curve_sketch() else {
            return Ok(pieces);
        };
        Ok(match ctx.datum_placement(sketch)? {
            Some(transform) => placed_pieces(pieces, &transform),
            None => pieces,
        })
    }

    /// The path's curves in order, each running along it.
    pub fn resolve<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<Vec<PathCurve>, String> {
        // A sketch's path that runs the other way from the chain of its
        // curves (mitcad#1550).
        let backwards = match self {
            Self::Sketch(curves) => curves.reversed,
            Self::Path(
                PathRef::SketchCurve { reversed, .. } | PathRef::SketchCurves { reversed, .. },
            ) => *reversed,
            _ => false,
        };
        let pieces = match self {
            // In order along it already, by the sketch's joints.
            Self::Spatial(path) => return path.resolve(ctx),
            // Joined and moved by their links already.
            Self::Joined(path) => return path.resolve(ctx, &mut |ctx, body| ctx.body(body)),
            Self::Sketch(curves) => curves.curves(ctx)?.1,
            Self::Path(PathRef::Edges {
                body,
                edges,
                openings,
            }) => {
                let shape = ctx.body(*body)?;
                return resolve_edges_on(ctx, *body, &shape, edges, openings);
            }
            Self::Path(PathRef::SketchCurve { sketch, curve, .. }) => {
                let curves = SketchCurves {
                    sketch: *sketch,
                    curves: vec![*curve],
                    chain: false,
                    reversed: false,
                };
                curves.curves(ctx)?.1
            }
            Self::Path(PathRef::SketchCurves { sketch, curves, .. }) => {
                let curves = SketchCurves {
                    sketch: *sketch,
                    curves: curves.clone(),
                    chain: false,
                    reversed: false,
                };
                curves.curves(ctx)?.1
            }
            Self::Path(PathRef::Line { start, end }) => vec![PathCurve {
                name: "line".to_owned(),
                curve: Curve3::Line {
                    start: *start,
                    end: *end,
                },
            }],
            Self::Path(PathRef::Helix(helix)) => vec![PathCurve {
                name: "helix".to_owned(),
                curve: helix.curve()?,
            }],
            // Fixed curves (mitcad#548), named by their place in the list.
            Self::Path(PathRef::Fixed(curves)) => curves
                .iter()
                .enumerate()
                .map(|(i, c)| PathCurve {
                    name: format!("fixed{}", i + 1),
                    curve: c.curve(),
                })
                .collect(),
            // An Intersection Curve's (mitcad#1405): in order along it
            // already; in several runs apart it is no path (mitcad#6788).
            Self::Path(PathRef::FeatureCurve(feature)) => {
                let curve = ctx.feature_curve(*feature)?;
                super::intersection_curve::check_continuous(&curve, &ctx.feature_name(*feature))?;
                return Ok(curve.as_ref().clone());
            }
            Self::Path(PathRef::Spatial(path)) => return path.resolve(ctx),
        };
        let path = chain(pieces)?;
        Ok(if backwards { reversed_path(path) } else { path })
    }
}

/// A planar or 3D sketch as its last evaluation left it, for a path along
/// its curves resolved outside an evaluation (mitcad#5456): Save Component
/// as Design freezes such a path outside the saved component from it.
pub(crate) struct SketchResult<'a> {
    /// The sketch's stored definition.
    pub def: &'a FeatureDef,
    /// Its name, for messages.
    pub name: &'a str,
    /// A planar sketch's output.
    pub(crate) planar: Option<&'a SketchOutput>,
    /// A 3D sketch's output.
    pub(crate) spatial: Option<&'a super::SpatialSketchOutput>,
}

impl CurvePath {
    /// [`Self::resolve`] of a path along a planar or 3D sketch's curves
    /// from that sketch's last evaluation (`sketch`), in its component's
    /// coordinates, the same pieces in the same order and direction
    /// (mitcad#5456); an error for any other path, and for a sketch without
    /// a result or curves that make no chain.
    pub(crate) fn resolve_from(&self, sketch: &SketchResult<'_>) -> Result<Vec<PathCurve>, String> {
        let name = sketch.name;
        let spatial = || match (sketch.def, sketch.spatial) {
            (FeatureDef::SpatialSketch(def), Some(output)) if output.is_solved() => {
                Ok((def, output))
            }
            _ => Err(format!("{name} has no result")),
        };
        let (curves, backwards) = match self {
            // In order along it already, by the sketch's joints.
            Self::Spatial(path) | Self::Path(PathRef::Spatial(path)) => {
                let (def, output) = spatial()?;
                return path.resolve_of(def, output, name);
            }
            Self::Sketch(curves) => (curves.clone(), curves.reversed),
            Self::Path(PathRef::SketchCurve {
                sketch,
                curve,
                reversed,
            }) => (
                SketchCurves {
                    sketch: *sketch,
                    curves: vec![*curve],
                    chain: false,
                    reversed: false,
                },
                *reversed,
            ),
            Self::Path(PathRef::SketchCurves {
                sketch,
                curves,
                reversed,
            }) => (
                SketchCurves {
                    sketch: *sketch,
                    curves: curves.clone(),
                    chain: false,
                    reversed: false,
                },
                *reversed,
            ),
            Self::Path(_) | Self::Joined(_) => {
                return Err("the path runs along no sketch's curves".to_owned());
            }
        };
        // As `SketchCurves::curves` takes them.
        let pieces = match sketch.def {
            FeatureDef::SpatialSketch(_) => {
                let (def, output) = spatial()?;
                super::spatial_path::curve_set_of(def, output, name, &curves.curves, curves.chain)?
                    .1
            }
            FeatureDef::Sketch(def) => {
                let output = sketch
                    .planar
                    .ok_or_else(|| format!("{name} has no result"))?;
                let construction: BTreeSet<EntityUid> = if curves.chain {
                    def.entities
                        .iter()
                        .filter(|e| e.construction)
                        .map(|e| e.id)
                        .collect()
                } else {
                    BTreeSet::new()
                };
                curves.pieces_of(
                    &output.solved,
                    &output.frame,
                    output.developed.as_deref(),
                    &construction,
                    name,
                )?
            }
            _ => return Err(format!("{name} is not a sketch")),
        };
        let path = chain(pieces)?;
        Ok(if backwards { reversed_path(path) } else { path })
    }
}

impl FeatureDef {
    /// The links of the curves of other components a Pipe, a Sweep (and a
    /// Surface Sweep) or a Loft runs along (mitcad#5438): its
    /// `datum_links`, keyed by the sketch, 3D sketch or curve feature;
    /// None for every other feature.
    pub fn path_links(
        &self,
    ) -> Option<&std::collections::BTreeMap<FeatureUid, crate::links::OccurrenceLink>> {
        match self {
            FeatureDef::Pipe(d) => Some(&d.datum_links),
            FeatureDef::Sweep(d) => Some(&d.datum_links),
            FeatureDef::Loft(d) => Some(&d.datum_links),
            _ => None,
        }
    }

    /// The paths of a Pipe, a Sweep or a Loft that may run along curves of
    /// another component (mitcad#5438), to change: a Pipe's path; a
    /// Sweep's path, guide rails and auxiliary curve; a Loft's centre
    /// line, rails and auxiliary curve. Empty for every other feature.
    pub(crate) fn linked_paths_mut(&mut self) -> Vec<&mut CurvePath> {
        use super::sweep::SweepFrame;
        match self {
            FeatureDef::Pipe(d) => vec![&mut d.path],
            FeatureDef::Sweep(d) => {
                let auxiliary = match &mut d.frame {
                    Some(SweepFrame::Auxiliary { curve, .. }) => Some(curve),
                    _ => None,
                };
                std::iter::once(&mut d.path)
                    .chain(d.guide_rail.as_mut())
                    .chain(d.guide_rail2.as_mut())
                    .chain(auxiliary)
                    .collect()
            }
            FeatureDef::Loft(d) => {
                let auxiliary = match &mut d.frame {
                    Some(SweepFrame::Auxiliary { curve, .. }) => Some(curve),
                    _ => None,
                };
                d.centerline
                    .as_mut()
                    .into_iter()
                    .chain(d.rails.iter_mut())
                    .chain(auxiliary)
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// [`FeatureDef::path_links`], to change: what moves occurrences,
    /// features or components rewrites them.
    pub(crate) fn path_links_mut(
        &mut self,
    ) -> Option<&mut std::collections::BTreeMap<FeatureUid, crate::links::OccurrenceLink>> {
        match self {
            FeatureDef::Pipe(d) => Some(&mut d.datum_links),
            FeatureDef::Sweep(d) => Some(&mut d.datum_links),
            FeatureDef::Loft(d) => Some(&mut d.datum_links),
            _ => None,
        }
    }
}

/// The pieces of another component's curves moved by `transform` into the
/// feature's coordinates.
fn placed_pieces(
    pieces: Vec<PathCurve>,
    transform: &crate::transform::Transform,
) -> Vec<PathCurve> {
    pieces
        .into_iter()
        .map(|piece| PathCurve {
            curve: crate::sketch::project::transform_curve(transform, &piece.curve),
            name: piece.name,
        })
        .collect()
}

/// A path user's `datum_links` checked (mitcad#5438): each links the
/// sketch, 3D sketch or curve feature one of its `paths` runs along
/// ([`CurvePath::linkable_feature`]).
pub(crate) fn check_path_links<'a>(
    links: &std::collections::BTreeMap<FeatureUid, crate::links::OccurrenceLink>,
    paths: impl IntoIterator<Item = &'a CurvePath>,
) -> Result<(), String> {
    let paths: Vec<&CurvePath> = paths.into_iter().collect();
    if links
        .keys()
        .any(|feature| !paths.iter().any(|path| path.links_feature(*feature)))
    {
        return Err(
            "the feature links a sketch or curve of another component that none of its paths \
             runs along"
                .to_owned(),
        );
    }
    Ok(())
}

/// A path user's `datum_links` (mitcad#5438) into the evaluation's, beside
/// the sketches its profiles are linked from: [`CurvePath::resolve_linked`]
/// then moves the curves of another component into its coordinates. Taken
/// before the profiles and sections are read: their curves may be of a
/// sketch a path runs along (mitcad#7076).
pub(crate) fn take_path_links<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    links: &std::collections::BTreeMap<FeatureUid, crate::links::OccurrenceLink>,
) {
    for (feature, link) in links {
        ctx.datum_links.insert(*feature, link.clone());
    }
}

/// What turning `sketch` into a 3D sketch in place (mitcad#1544) makes of
/// a path along its curves (mitcad#1523): the typed path of the 3D sketch
/// with the same curve ids and `chain`, running the way the planar path
/// ran through its first listed curve (found from the planar sketch's
/// `def` and last `output`). None when the path does not run along curves
/// of `sketch`; an error when its curves do not make a path. A closed path
/// stays closed (mitcad#1550): a circle or an ellipse runs along its own
/// direction, counter-clockwise about the sketch's normal, as it did.
///
/// A 3D sketch joins curves at shared and coincident points only; a
/// planar chain joined by position alone joins no more once converted.
pub fn spatial_rewrite(
    path: &CurvePath,
    sketch: FeatureUid,
    def: &SketchDef,
    output: &SketchOutput,
) -> Option<Result<SpatialPath, String>> {
    let curves = match path {
        CurvePath::Sketch(curves) if curves.sketch == sketch => curves.clone(),
        CurvePath::Path(PathRef::SketchCurve {
            sketch: s,
            curve,
            reversed,
        }) if *s == sketch => SketchCurves {
            sketch,
            curves: vec![*curve],
            chain: false,
            reversed: *reversed,
        },
        CurvePath::Path(PathRef::SketchCurves {
            sketch: s,
            curves,
            reversed,
        }) if *s == sketch => SketchCurves {
            sketch,
            curves: curves.clone(),
            chain: false,
            reversed: *reversed,
        },
        _ => return None,
    };
    Some(rewritten(&curves, def, output))
}

/// [`spatial_rewrite`] of a planar path along curves of the sketch.
fn rewritten(
    curves: &SketchCurves,
    def: &SketchDef,
    output: &SketchOutput,
) -> Result<SpatialPath, String> {
    let solved = &output.solved;
    let construction: BTreeSet<EntityUid> = def
        .entities
        .iter()
        .filter(|e| e.construction)
        .map(|e| e.id)
        .collect();
    let name = curves.sketch.to_string();
    let pieces = curves.pieces_of(solved, &output.frame, None, &construction, &name)?;
    let path = chain(pieces)?;
    let first = curves.curves[0];
    let along = path
        .iter()
        .find(|p| p.name == first.curve_name())
        .ok_or_else(|| {
            crate::notice::said(
                "the first curve is not on the path",
                format!("{} is not on the path", first.curve_name()),
            )
        })?;
    let own = curve_ends(&curve3(&output.frame, &solved.curves[&first]));
    let run = curve_ends(&along.curve);
    let against = match (own, run) {
        // A closed curve (a circle, an ellipse, a closed spline) runs its
        // own way.
        (None, _) => false,
        (Some((own_start, own_end)), Some((start, _))) => {
            distance(start, own_end) < distance(start, own_start)
        }
        (Some(_), None) => {
            return Err(crate::notice::said(
                "the first curve has no ends",
                format!("{} has no ends", first.curve_name()),
            ));
        }
    };
    // A planar path that runs the other way (mitcad#1550) turns too.
    Ok(SpatialPath {
        sketch: curves.sketch,
        curves: curves.curves.clone(),
        reversed: against != curves.reversed,
        chain: curves.chain,
    })
}

/// A path a feature holds, as [`for_each_path`] hands it over.
pub(crate) enum HeldPath<'a> {
    Curves(&'a mut CurvePath),
    Ref(&'a mut PathRef),
}

/// Every path a feature holds, with the input's name: a Pipe's path; a
/// Sweep's path, guide rails and auxiliary curve; a loft's centre line,
/// rails and auxiliary curve; a path pattern's path; a construction
/// plane's or point's path (mitcad#1550); a wing structure's spars' own
/// paths (mitcad#7196); the guide curves of a wing's tip (mitcad#7785).
pub(crate) fn for_each_path(
    feature: &mut FeatureDef,
    f: &mut dyn FnMut(&str, HeldPath<'_>) -> Result<(), String>,
) -> Result<(), String> {
    use super::construction::{PlaneDefinition, PointDefinition};
    use super::sweep::SweepFrame;
    use super::wing::Wingtip;
    match feature {
        FeatureDef::Pipe(pipe) => f("path", HeldPath::Curves(&mut pipe.path))?,
        FeatureDef::Sweep(sweep) => {
            f("path", HeldPath::Curves(&mut sweep.path))?;
            if let Some(rail) = &mut sweep.guide_rail {
                f("guide rail", HeldPath::Curves(rail))?;
            }
            if let Some(rail) = &mut sweep.guide_rail2 {
                f("second guide rail", HeldPath::Curves(rail))?;
            }
            if let Some(SweepFrame::Auxiliary { curve, .. }) = &mut sweep.frame {
                f("auxiliary curve", HeldPath::Curves(curve))?;
            }
        }
        FeatureDef::Loft(loft) => {
            if let Some(line) = &mut loft.centerline {
                f("center line", HeldPath::Curves(line))?;
            }
            for (i, rail) in loft.rails.iter_mut().enumerate() {
                f(&format!("rail {}", i + 1), HeldPath::Curves(rail))?;
            }
            if let Some(SweepFrame::Auxiliary { curve, .. }) = &mut loft.frame {
                f("auxiliary curve", HeldPath::Curves(curve))?;
            }
        }
        FeatureDef::PathPattern(pattern) => f("path", HeldPath::Ref(&mut pattern.path))?,
        FeatureDef::ConstructionPlane(plane) => match &mut plane.definition {
            PlaneDefinition::AlongPath { path, .. }
            | PlaneDefinition::NormalAtPoint { path, .. }
            | PlaneDefinition::LyingAlongPath { path, .. } => f("path", HeldPath::Ref(path))?,
            _ => {}
        },
        FeatureDef::ConstructionPoint(point) => {
            if let PointDefinition::AlongPath { path, .. } = &mut point.definition {
                f("path", HeldPath::Ref(path))?;
            }
        }
        FeatureDef::WingStructure(structure) => {
            for path in structure.custom_paths_mut() {
                f("spar's path", HeldPath::Curves(path))?;
            }
        }
        FeatureDef::Wing(wing) => {
            let guides = wing.wingtip.as_deref_mut().and_then(Wingtip::guides_mut);
            if let Some([leading, trailing]) = guides {
                f("leading guide curve", HeldPath::Curves(leading))?;
                f("trailing guide curve", HeldPath::Curves(trailing))?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// [`spatial_rewrite`] for the paths of a feature along curves of
/// `sketch` (mitcad#1544, mitcad#1550: every path [`for_each_path`]
/// finds). `Ok(true)` when it changed any; an error, naming the input, for
/// a path that cannot be a 3D sketch's. Other features' uses of the sketch
/// are not looked at: the curves that grow from the sketch's plane (a
/// Sweep's curves to sweep, a rib's, thin walls) keep their planar form,
/// which a 3D sketch's curves in its sketch plane have too (mitcad#1550).
pub fn rewrite_spatial_paths(
    feature: &mut FeatureDef,
    sketch: FeatureUid,
    def: &SketchDef,
    output: &SketchOutput,
) -> Result<bool, String> {
    let mut changed = false;
    for_each_path(feature, &mut |what: &str, held: HeldPath<'_>| {
        let planar = match &held {
            HeldPath::Curves(path) => (**path).clone(),
            HeldPath::Ref(path) => CurvePath::Path((**path).clone()),
        };
        let Some(rewritten) = spatial_rewrite(&planar, sketch, def, output) else {
            return Ok(());
        };
        let rewritten = rewritten.map_err(|e| format!("{what}: {e}"))?;
        match held {
            HeldPath::Curves(path) => *path = CurvePath::Spatial(rewritten),
            HeldPath::Ref(path) => *path = PathRef::Spatial(rewritten),
        }
        changed = true;
        Ok(())
    })?;
    Ok(changed)
}

/// The paths of a feature through fillets of the 3D sketch `sketch`
/// (mitcad#1548): a path of a 3D sketch's curves ([`for_each_path`]) that
/// lists both lines a fillet rounded (`rounded`: the lines and the arc)
/// takes the arc too, so that it still runs through the corner; a chain
/// selection finds it by itself. True when any changed.
pub fn take_fillet_arcs(
    feature: &mut FeatureDef,
    sketch: FeatureUid,
    rounded: &[([EntityUid; 2], EntityUid)],
) -> bool {
    let mut changed = false;
    let _ = for_each_path(feature, &mut |_: &str, held: HeldPath<'_>| {
        let path = match held {
            HeldPath::Curves(CurvePath::Spatial(path))
            | HeldPath::Curves(CurvePath::Path(PathRef::Spatial(path)))
            | HeldPath::Ref(PathRef::Spatial(path)) => path,
            HeldPath::Curves(CurvePath::Joined(path)) if !path.chain => {
                let pick = |curve: &EntityUid| CompositePick::SketchCurve {
                    sketch,
                    curve: *curve,
                };
                for ([a, b], arc) in rounded {
                    if path.joined.contains(&pick(a))
                        && path.joined.contains(&pick(b))
                        && !path.joined.contains(&pick(arc))
                    {
                        path.joined.push(pick(arc));
                        changed = true;
                    }
                }
                return Ok(());
            }
            _ => return Ok(()),
        };
        if path.sketch == sketch && !path.chain {
            for ([a, b], arc) in rounded {
                if path.curves.contains(a) && path.curves.contains(b) && !path.curves.contains(arc)
                {
                    path.curves.push(*arc);
                    changed = true;
                }
            }
        }
        Ok(())
    });
    changed
}

/// A path of edges of `shape`, the shape of `body` as the caller reads it
/// (a body of another component moved into the feature's coordinates,
/// mitcad#161), joined as [`CurvePath::resolve`] joins them: the named
/// edges, then the free edges of the openings (mitcad#2820), named after
/// the faces they bound as a loft's section of edges names them.
pub(crate) fn resolve_edges_on<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    edges: &[EdgeName],
    openings: &[OpeningEdgesRef],
) -> Result<Vec<PathCurve>, String> {
    use super::sheet_edges::FreeEdgePieces;
    let mut pieces = if edges.is_empty() {
        Vec::new()
    } else {
        edge_curves_of(ctx, body, shape, edges)?
    };
    if !openings.is_empty() {
        // Free edges are a surface body's boundary.
        ctx.require_surfaces(body, shape)?;
        let free = super::sheet_edges::free_edge_pieces(ctx, body, shape, openings).map_err(
            |e| match e {
                FreeEdgePieces::NoEdges => {
                    "the path's openings pick no free edges of the body".to_owned()
                }
                FreeEdgePieces::Unnamed => {
                    "a free edge of the path bounds a face without a name".to_owned()
                }
                FreeEdgePieces::Failed(e) => e,
            },
        )?;
        pieces.extend(free);
    }
    chain(pieces)
}

/// The curves of a body's edges in the order listed, on a given shape of
/// the body.
pub(crate) fn edge_curves_of<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    edges: &[EdgeName],
) -> Result<Vec<PathCurve>, String> {
    let mut pieces = Vec::new();
    for edge in edges {
        // An edge a sketch change renamed is found again (mitcad#272); the
        // piece keeps the stored name.
        let found =
            super::renamed::edge_for(ctx, (body, shape), edge).map_err(|e| format!("path: {e}"))?;
        let curves = ctx
            .kernel
            .curves_of(shape, &TopoName::Edge(found))
            .map_err(|e| format!("path: {e}"))?;
        let mut curves = curves.into_iter();
        match (curves.next(), curves.next()) {
            (None, _) => return Err(format!("path: {}", ctx.missing_edge_on(body, shape, edge))),
            (Some(curve), None) => {
                ctx.found_edges.push(edge.clone());
                pieces.push(PathCurve {
                    name: edge.to_string(),
                    curve,
                });
            }
            (Some(_), Some(_)) => {
                return Err(format!(
                    "path: {edge} names several edges; name one with #k"
                ));
            }
        }
    }
    Ok(pieces)
}

/// A sketch curve in model space.
pub(crate) fn curve3(frame: &SketchFrame, curve: &Curve2) -> Curve3 {
    let normal = frame.normal();
    let direction = |angle: f64| -> [f64; 3] {
        std::array::from_fn(|i| angle.cos() * frame.x_axis[i] + angle.sin() * frame.y_axis[i])
    };
    let after = |start: f64, end: f64| if end <= start { end + TAU } else { end };
    let conic = |center, x_axis, major, minor, start, end, closed| Curve3::Conic {
        center: frame.point(center),
        normal,
        x_axis,
        major,
        minor,
        start,
        end,
        closed,
    };
    match curve {
        Curve2::Line { a, b } => Curve3::Line {
            start: frame.point(*a),
            end: frame.point(*b),
        },
        Curve2::Circle {
            center,
            radius,
            start,
        } => conic(
            *center,
            frame.x_axis,
            *radius,
            *radius,
            *start,
            start + TAU,
            true,
        ),
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => conic(
            *center,
            frame.x_axis,
            *radius,
            *radius,
            *start,
            after(*start, *end),
            false,
        ),
        Curve2::Ellipse {
            center,
            major,
            minor,
            rotation,
        } => conic(
            *center,
            direction(*rotation),
            *major,
            *minor,
            0.0,
            TAU,
            true,
        ),
        Curve2::EllipticalArc {
            center,
            major,
            minor,
            rotation,
            start,
            end,
        } => conic(
            *center,
            direction(*rotation),
            *major,
            *minor,
            *start,
            after(*start, *end),
            false,
        ),
        Curve2::Nurbs(n) => Curve3::BSpline {
            degree: n.degree as u32,
            poles: n.control.iter().map(|p| frame.point(*p)).collect(),
            weights: n.weights.clone(),
            knots: n.knots.clone(),
        },
    }
}

/// Orders the curves into one chain along the path (see the module
/// documentation for its direction), its ends joined within
/// [`join_tolerance`] (by the pieces' size wherever they lie, mitcad#3563).
pub(crate) fn chain(pieces: Vec<PathCurve>) -> Result<Vec<PathCurve>, String> {
    let tolerance = join_tolerance(&pieces);
    chain_within(pieces, tolerance)
}

/// [`chain`], its ends joined within `tolerance` (an Intersection Curve's
/// [`mitcad_model_base::curves::size_tolerance`], mitcad#3555).
pub(crate) fn chain_within(
    pieces: Vec<PathCurve>,
    tolerance: f64,
) -> Result<Vec<PathCurve>, String> {
    if pieces.is_empty() {
        return Err("the path has no curves".to_owned());
    }
    let ends: Vec<Option<([f64; 3], [f64; 3])>> =
        pieces.iter().map(|p| curve_ends(&p.curve)).collect();
    if let Some(i) = ends.iter().position(Option::is_none) {
        if pieces.len() == 1 {
            return Ok(pieces);
        }
        return Err(format!(
            "{} is a closed curve; it can only be a path by itself",
            pieces[i].name
        ));
    }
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
        .map(|e| {
            let (a, b) = e.expect("open");
            (node_of(a), node_of(b))
        })
        .collect();
    let mut degree = vec![0usize; nodes.len()];
    for (i, (a, b)) in links.iter().enumerate() {
        if a == b {
            return Err(format!("{} closes on itself", pieces[i].name));
        }
        degree[*a] += 1;
        degree[*b] += 1;
    }
    if let Some(node) = degree.iter().position(|d| *d > 2) {
        let p = nodes[node];
        return Err(format!(
            "the path branches at ({:.6}, {:.6}, {:.6})",
            p[0], p[1], p[2]
        ));
    }
    let free = |node: usize| degree[node] == 1;
    let (a0, b0) = links[0];
    let start = if pieces.len() > 1 && free(a0) {
        a0
    } else if pieces.len() > 1 && free(b0) {
        b0
    } else if degree.contains(&1) {
        // The first curve lies inside the chain: back from its start to the
        // free end.
        let mut used = vec![false; pieces.len()];
        used[0] = true;
        let mut node = a0;
        while let Some(i) =
            (0..links.len()).find(|i| !used[*i] && (links[*i].0 == node || links[*i].1 == node))
        {
            used[i] = true;
            node = if links[i].0 == node {
                links[i].1
            } else {
                links[i].0
            };
        }
        node
    } else {
        a0
    };
    let mut used = vec![false; pieces.len()];
    let mut order: Vec<(usize, bool)> = Vec::new();
    let mut node = start;
    loop {
        let incident = |i: usize| !used[i] && (links[i].0 == node || links[i].1 == node);
        let next = if incident(0) && (links[0].0 == node || order.is_empty()) {
            Some(0)
        } else {
            (0..links.len()).find(|i| incident(*i))
        };
        let Some(i) = next else {
            break;
        };
        used[i] = true;
        let forward = links[i].0 == node;
        node = if forward { links[i].1 } else { links[i].0 };
        order.push((i, forward));
    }
    if let Some(i) = used.iter().position(|u| !u) {
        // In plain words, an edge painted; the curve's id or the edge's
        // name for agents (mitcad#1612).
        let name = &pieces[i].name;
        let mut error = crate::notice::FeatureError::new(
            "the path's curves are not connected: a curve does not join the others",
        )
        .with_detail(format!(
            "the path's curves are not connected: {name} does not join the others"
        ));
        if let Ok(crate::topo::TopoName::Edge(edge)) = name.parse::<crate::topo::TopoName>() {
            error = error.at(crate::notice::NoticePlace::edge(edge.to_string()));
        }
        return Err(error.text());
    }
    let mut pieces: Vec<Option<PathCurve>> = pieces.into_iter().map(Some).collect();
    Ok(order
        .into_iter()
        .map(|(i, forward)| {
            let piece = pieces[i].take().expect("each piece once");
            if forward {
                piece
            } else {
                PathCurve {
                    name: piece.name,
                    curve: reversed(piece.curve),
                }
            }
        })
        .collect())
}

/// The curves of thin walls (mitcad#463) as chains: runs of curves joined
/// end to end through points where exactly two of them meet, each in order
/// and running along it ([`chain`]), in the order of their first listed
/// curves (`pieces` in the order listed). A closed chain runs
/// counter-clockwise about the sketch normal; an open one so that it bends
/// to the left (with its chord it encloses an area counter-clockwise), a
/// straight one the way the first listed of its curves was drawn.
pub(crate) fn wall_chains(
    pieces: Vec<PathCurve>,
    frame: &SketchFrame,
) -> Result<Vec<Vec<PathCurve>>, String> {
    sheet_chains(pieces, frame, false)
}

/// [`wall_chains`], or with `as_drawn` each chain running the way the first
/// listed of its curves was drawn, whichever way it bends (a surface
/// extrusion's `curves_as_drawn`, mitcad#3448: its faces then face as the
/// curves run).
pub(crate) fn sheet_chains(
    pieces: Vec<PathCurve>,
    frame: &SketchFrame,
    as_drawn: bool,
) -> Result<Vec<Vec<PathCurve>>, String> {
    if pieces.is_empty() {
        return Err("no curves selected".to_owned());
    }
    // By the pieces' size wherever they lie (mitcad#3563).
    let tolerance = join_tolerance(&pieces);
    let mut nodes: Vec<[f64; 3]> = Vec::new();
    let mut node_of = |p: [f64; 3]| -> usize {
        if let Some(i) = nodes.iter().position(|q| distance(*q, p) <= tolerance) {
            return i;
        }
        nodes.push(p);
        nodes.len() - 1
    };
    // The end nodes of each open curve; None for a closed one.
    let links: Vec<Option<(usize, usize)>> = pieces
        .iter()
        .map(|p| curve_ends(&p.curve).map(|(a, b)| (node_of(a), node_of(b))))
        .map(|l| l.filter(|(a, b)| a != b))
        .collect();
    let mut degree = vec![0usize; nodes.len()];
    for (a, b) in links.iter().flatten() {
        degree[*a] += 1;
        degree[*b] += 1;
    }
    let mut used: Vec<bool> = links.iter().map(Option::is_none).collect();
    let mut runs: Vec<Vec<usize>> = (0..pieces.len())
        .filter(|i| links[*i].is_none())
        .map(|i| vec![i])
        .collect();
    // From piece `i` away from `node`, on through points where two meet.
    let walk = |mut i: usize, mut node: usize, used: &mut Vec<bool>| -> Vec<usize> {
        let mut run = Vec::new();
        loop {
            used[i] = true;
            run.push(i);
            let (a, b) = links[i].expect("open");
            node = if a == node { b } else { a };
            if degree[node] != 2 {
                return run;
            }
            let next = (0..links.len())
                .find(|j| !used[*j] && links[*j].is_some_and(|(a, b)| a == node || b == node));
            match next {
                Some(j) => i = j,
                None => return run,
            }
        }
    };
    for (node, d) in degree.iter().enumerate() {
        if *d == 2 {
            continue;
        }
        while let Some(i) = (0..links.len())
            .find(|i| !used[*i] && links[*i].is_some_and(|(a, b)| a == node || b == node))
        {
            runs.push(walk(i, node, &mut used));
        }
    }
    // What is left are closed loops of several curves.
    while let Some(i) = used.iter().position(|u| !u) {
        let start = links[i].expect("open").0;
        runs.push(walk(i, start, &mut used));
    }
    for run in &mut runs {
        run.sort_unstable();
    }
    runs.sort_unstable_by_key(|run| run[0]);
    runs.into_iter()
        .map(|run| {
            let first = pieces[run[0]].clone();
            let path = chain(run.iter().map(|i| pieces[*i].clone()).collect())?;
            if as_drawn {
                let length = path_length(&path);
                Ok(if against_drawing(&path, &first, length) {
                    reversed_path(path)
                } else {
                    path
                })
            } else {
                Ok(counter_clockwise(path, &first, frame))
            }
        })
        .collect()
}

/// The length of a chain's sample polyline.
fn path_length(path: &[PathCurve]) -> f64 {
    let mut points: Vec<[f64; 3]> = Vec::new();
    for piece in path {
        points.extend(samples(&piece.curve));
    }
    points.windows(2).map(|w| distance(w[0], w[1])).sum()
}

/// Whether the chain runs `first`, its first listed curve, the other way
/// from how it was drawn.
fn against_drawing(path: &[PathCurve], first: &PathCurve, length: f64) -> bool {
    let drawn = curve_ends(&first.curve);
    let run = path
        .iter()
        .find(|p| p.name == first.name)
        .and_then(|p| curve_ends(&p.curve));
    matches!((drawn, run), (Some((a, _)), Some((b, _))) if distance(a, b) > 1e-9 * length.max(1.0))
}

/// Whether a positive taper leans the walls of a surface extrusion's
/// `chain` to its left as it runs, seen against `view` (mitcad#6980): an
/// open chain's to the left of its first listed curve (the first of `drawn`
/// in it) as that was drawn, whichever way the chain runs; a closed one's
/// outwards, as a profile's.
pub(crate) fn leans_left(chain: &[PathCurve], drawn: &[PathCurve], view: [f64; 3]) -> bool {
    let length = path_length(chain);
    let ends = chain
        .first()
        .zip(chain.last())
        .and_then(|(a, b)| curve_ends(&a.curve).zip(curve_ends(&b.curve)));
    match ends {
        Some(((start, _), (_, end))) if distance(start, end) > 1e-6 * length => {
            // (By name and place: a curve cut at a join is two pieces.)
            let same = |p, q| distance(p, q) <= 1e-6 * length;
            drawn
                .iter()
                .find_map(|first| {
                    let (a, b) = curve_ends(&first.curve)?;
                    chain.iter().filter(|p| p.name == first.name).find_map(|p| {
                        let (s, e) = curve_ends(&p.curve)?;
                        if same(s, a) && same(e, b) {
                            Some(true)
                        } else if same(s, b) && same(e, a) {
                            Some(false)
                        } else {
                            None
                        }
                    })
                })
                .unwrap_or(true)
        }
        // Closed: its left lies inwards where it runs counter-clockwise.
        _ => turned_area(chain, view) < 0.0,
    }
}

/// Twice the area the chain's sample points and the chord back to the first
/// enclose, positive counter-clockwise about `normal`.
fn turned_area(path: &[PathCurve], normal: [f64; 3]) -> f64 {
    let mut points: Vec<[f64; 3]> = Vec::new();
    for piece in path {
        points.extend(samples(&piece.curve));
    }
    let Some(origin) = points.first().copied() else {
        return 0.0;
    };
    // From the first point: far from the origin the products lose the area.
    let from = |p: [f64; 3]| std::array::from_fn::<f64, 3, _>(|k| p[k] - origin[k]);
    points
        .windows(2)
        .map(|w| mitcad_vec3::dot(mitcad_vec3::cross(from(w[0]), from(w[1])), normal))
        .sum()
}

/// The chain run counter-clockwise or bending to the left (see
/// [`wall_chains`]); `first` is its first listed curve as drawn.
fn counter_clockwise(
    path: Vec<PathCurve>,
    first: &PathCurve,
    frame: &SketchFrame,
) -> Vec<PathCurve> {
    let normal = frame.normal();
    let mut points: Vec<[f64; 3]> = Vec::new();
    for piece in &path {
        points.extend(samples(&piece.curve));
    }
    let length: f64 = points.windows(2).map(|w| distance(w[0], w[1])).sum();
    // Twice the area the points and the chord back to the first enclose,
    // positive counter-clockwise about the normal.
    let mut area = 0.0;
    for (k, p) in points.iter().enumerate() {
        let q = points[(k + 1) % points.len()];
        area += mitcad_vec3::dot(mitcad_vec3::cross(*p, q), normal);
    }
    let backwards = if area.abs() > 1e-9 * length * length {
        area < 0.0
    } else {
        // Straight: as the first listed curve was drawn.
        against_drawing(&path, first, length)
    };
    if backwards { reversed_path(path) } else { path }
}

/// Points along the curve from its start to its end.
#[doc(hidden)]
pub fn samples(curve: &Curve3) -> Vec<[f64; 3]> {
    const N: usize = 32;
    let along = |f: &dyn Fn(f64) -> [f64; 3], t0: f64, t1: f64| -> Vec<[f64; 3]> {
        (0..=N)
            .map(|k| f(t0 + (t1 - t0) * k as f64 / N as f64))
            .collect()
    };
    match curve {
        Curve3::Point(p) => vec![*p],
        Curve3::Line { start, end } => vec![*start, *end],
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            ..
        } => along(
            &|t| conic_point(*center, *normal, *x_axis, (*major, *minor), t),
            *start,
            *end,
        ),
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let p = *degree as usize;
            if p == 0 || poles.len() <= p || knots.len() != poles.len() + p + 1 {
                return poles.clone();
            }
            along(
                &|t| bspline_point(p, poles, weights, knots, t),
                knots[p],
                knots[poles.len()],
            )
        }
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => along(
            &|t| helix_point(*center, *axis, *x_axis, (*radius, *pitch), t),
            *start,
            *end,
        ),
    }
}

/// The plane through the first point of `curves` square to the path at
/// its start (mitcad#548: where a surface sweep of fixed curves, which lie
/// in no plane of their own, starts along the path): to its exact tangent
/// there (mitcad#7051), as a plane square to a chord leans on a bent path
/// and meets it past its start.
pub(crate) fn plane_at_start(
    path: &[PathCurve],
    curves: &[PathCurve],
) -> Result<SketchFrame, String> {
    let tangent = path
        .first()
        .and_then(|p| end_tangents(&p.curve))
        .and_then(|(start, _)| mitcad_vec3::unit_div(start))
        .ok_or("the path has no direction at its start")?;
    let origin = curves
        .first()
        .and_then(|c| samples(&c.curve).first().copied())
        .ok_or("no curves to sweep")?;
    // Any direction square to the tangent as the plane's x axis.
    let other = if tangent[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let x = mitcad_vec3::cross(tangent, other);
    let length = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
    let x = [x[0] / length, x[1] / length, x[2] / length];
    Ok(SketchFrame {
        origin,
        x_axis: x,
        y_axis: mitcad_vec3::cross(tangent, x),
    })
}

/// What a path is to the feature that refuses it when it crosses itself
/// ([`refuse_crossing`], mitcad#3513).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CrossingUse {
    /// A Sweep's path.
    SweepPath,
    /// A Pipe's path.
    PipePath,
    /// A Loft's rail.
    LoftRail,
    /// A Loft's center line.
    LoftCenterLine,
}

/// The 3D Equation Curve a piece of a path is made from (mitcad#3513,
/// mitcad#3579): the curve feature and its tolerance, what the piece is
/// checked with ([`refuse_crossing`], a Pipe's near pass).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct EquationSource {
    pub feature: FeatureUid,
    pub tolerance: f64,
}

/// The 3D Equation Curve each piece of `feature`'s curve is made from, in
/// the order of its pieces (mitcad#3579): the curve's own piece; a Move's
/// moved pieces those of the curves it moves, in their order (a Move of a
/// Move too); None for a piece of any other curve. None for the whole
/// when the feature has no curve at this point of the timeline, or its
/// pieces do not add up. A Composite Curve's pieces (mitcad#3866) those
/// its evaluation found for them, in their order along it.
pub(crate) fn curve_sources<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    feature: FeatureUid,
) -> Option<Vec<Option<EquationSource>>> {
    let output = ctx.env.result_of(feature)?.output.as_ref()?;
    let count = output.extras.curve.as_ref()?.len();
    let def = &ctx.env.feature(feature)?.def;
    let found = match def {
        FeatureDef::CompositeCurve(_) => output
            .extras
            .curve_equations
            .clone()
            .unwrap_or_else(|| vec![None; count]),
        FeatureDef::Move(moved) if !moved.curves.is_empty() => {
            let mut found = Vec::with_capacity(count);
            for source in &moved.curves {
                found.extend(curve_sources(ctx, *source)?);
            }
            found
        }
        _ => {
            let source = super::equation_curve::tolerance_of(Some(def))
                .map(|tolerance| EquationSource { feature, tolerance });
            vec![source; count]
        }
    };
    (found.len() == count).then_some(found)
}

/// The 3D Equation Curve a curve of a sketch is projected from
/// (mitcad#3579): a linked projection of the curve (or of a Move of it)
/// among `projections` that made the curve named `name` (`c3`), its k-th
/// curve from the source's k-th piece; None for any other curve, and for
/// a section's points.
fn projected_source<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    projections: &[crate::sketch::Projection],
    name: &str,
) -> Option<EquationSource> {
    projections.iter().find_map(|projection| {
        let feature = projection.source.curve()?;
        if projection.section {
            return None;
        }
        let curves: Vec<EntityUid> = projection
            .entities
            .iter()
            .filter_map(|entity| match entity {
                crate::sketch::Ref::Curve(id) => Some(*id),
                _ => None,
            })
            .collect();
        let k = curves.iter().position(|id| id.curve_name() == name)?;
        let sources = curve_sources(ctx, feature)?;
        if sources.len() == curves.len() {
            return sources[k];
        }
        // The source's pieces joined into fewer curves: one source for all
        // of them, or none.
        let first = (*sources.first()?)?;
        sources
            .iter()
            .all(|source| *source == Some(first))
            .then_some(first)
    })
}

/// The 3D Equation Curve each of a path's `pieces` (as the feature
/// resolved them) is made from (mitcad#3513, mitcad#3579): the curve
/// itself or a Move's moved copy of it (`{"feature": "F5"}`), or a curve
/// of a planar or 3D sketch projected from either of them (a linked
/// projection, kept by a 3D sketch converted from a planar one); None
/// for every other piece.
pub(crate) fn equation_sources<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    path: &CurvePath,
    pieces: &[PathCurve],
) -> Vec<Option<EquationSource>> {
    let none = || vec![None; pieces.len()];
    match path {
        CurvePath::Path(PathRef::FeatureCurve(feature)) => curve_sources(ctx, *feature)
            .filter(|sources| sources.len() == pieces.len())
            .unwrap_or_else(none),
        CurvePath::Sketch(SketchCurves { sketch, .. })
        | CurvePath::Spatial(SpatialPath { sketch, .. })
        | CurvePath::Path(
            PathRef::SketchCurve { sketch, .. }
            | PathRef::SketchCurves { sketch, .. }
            | PathRef::Spatial(SpatialPath { sketch, .. }),
        ) => pieces
            .iter()
            .map(|piece| projected_equation(ctx, *sketch, &piece.name))
            .collect(),
        CurvePath::Joined(path) => path.equations(ctx, pieces),
        _ => none(),
    }
}

/// The 3D Equation Curve the curve `name` (`c3`) of the planar or 3D sketch
/// `sketch` is projected from ([`projected_source`]).
pub(crate) fn projected_equation<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    sketch: FeatureUid,
    name: &str,
) -> Option<EquationSource> {
    let projections = match ctx.env.feature(sketch).map(|entry| &entry.def)? {
        FeatureDef::Sketch(def) => &def.projections,
        FeatureDef::SpatialSketch(def) => &def.planar.projections,
        _ => return None,
    };
    projected_source(ctx, projections, name)
}

/// A path along a 3D Equation Curve that crosses or touches itself
/// (mitcad#3513): refused in words before the geometry kernel runs, as
/// the solid swept along it, or the loft through it, would cross itself
/// there; the place is painted on hover. `pieces` are the path as the
/// feature resolved it (in its coordinates, moved as it reads the curve).
/// The curve itself, a Move's moved copy of it and a sketch curve
/// projected from either (mitcad#3579, [`equation_sources`]) are checked
/// as the feature reads them, each with the curve's tolerance. Any other
/// path, and a curve that does not cross itself, passes; the curve itself
/// only warns (a construction curve or an Intersection Curve may cross
/// itself).
pub(crate) fn refuse_crossing<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    path: &CurvePath,
    pieces: &[PathCurve],
    what: CrossingUse,
) -> Result<(), String> {
    use super::equation_curve::spline_crossing;
    let sources = equation_sources(ctx, path, pieces);
    let Some((at, source, piece)) = pieces.iter().zip(&sources).find_map(|(piece, source)| {
        let source = (*source)?;
        spline_crossing(&piece.curve, source.tolerance).map(|at| (at, source, piece))
    }) else {
        // Any path, its pieces against each other (mitcad#5639).
        return refuse_meeting(path, pieces, &sources, what);
    };
    let feature = source.feature;
    let message = match what {
        CrossingUse::SweepPath => {
            "the path crosses or touches itself, so the sweep along it would cross itself \
             there; change the curve's formulas or range so that it does not"
        }
        CrossingUse::PipePath => {
            "the path crosses or touches itself, so the pipe along it would cross itself \
             there; change the curve's formulas or range so that it does not"
        }
        CrossingUse::LoftRail => {
            "a rail crosses or touches itself, so the loft through it would cross itself \
             there; change the curve's formulas or range so that it does not"
        }
        CrossingUse::LoftCenterLine => {
            "the center line crosses or touches itself, so the loft along it would cross \
             itself there; change the curve's formulas or range so that it does not"
        }
    };
    let detail = format!(
        "{message} ({} ({feature}), path piece {}, at ({:.4}, {:.4}, {:.4}))",
        ctx.feature_name(feature),
        piece.name,
        at[0],
        at[1],
        at[2]
    );
    Err(crate::notice::said_at(
        message,
        detail,
        [crate::notice::NoticePlace::point(at)],
    ))
}

/// Whether Chain Selection added curves to the picked ones of `path`
/// (mitcad#5639): a chained path of a sketch's or a 3D sketch's curves
/// whose `pieces` are more than the curves listed.
pub(crate) fn chain_added(path: &CurvePath, pieces: &[PathCurve]) -> bool {
    match path {
        CurvePath::Sketch(SketchCurves {
            curves,
            chain: true,
            ..
        })
        | CurvePath::Spatial(SpatialPath {
            curves,
            chain: true,
            ..
        })
        | CurvePath::Path(PathRef::Spatial(SpatialPath {
            curves,
            chain: true,
            ..
        })) => pieces.len() > curves.len(),
        _ => false,
    }
}

/// The names of the pieces `pieces` (indices into `path`) in a detail:
/// "path piece c3" or "path pieces c12 and c3".
pub(crate) fn piece_names(path: &[PathCurve], pieces: [usize; 2]) -> String {
    let name = |k: usize| path.get(k).map_or("?", |p| p.name.as_str());
    if pieces[0] == pieces[1] {
        format!("path piece {}", name(pieces[0]))
    } else {
        format!("path pieces {} and {}", name(pieces[0]), name(pieces[1]))
    }
}

/// [`refuse_crossing`] for any path (mitcad#5639): its pieces checked
/// against each other away from their joints, and each against itself
/// (a 3D Equation Curve's piece by the curve's own check, a helix's turns
/// by the Pipe's), [`super::path_meets::crossing`]. Refused in words with
/// the place painted on hover; a chained path whose Chain Selection added
/// curves to the picked ones says so.
fn refuse_meeting(
    path: &CurvePath,
    pieces: &[PathCurve],
    sources: &[Option<EquationSource>],
    what: CrossingUse,
) -> Result<(), String> {
    use super::path_meets::{Checked, crossing};
    let Some(meeting) = crossing(pieces, &Checked::new(pieces, sources)) else {
        return Ok(());
    };
    let message = match (what, chain_added(path, pieces)) {
        (CrossingUse::SweepPath, false) => {
            "the path crosses or touches itself, so the sweep along it would cross itself \
             there; change the path so that it does not"
        }
        (CrossingUse::SweepPath, true) => {
            "the path crosses or touches itself, so the sweep along it would cross itself \
             there: Chain Selection also took the curves joined to the picked ones; turn it \
             off to sweep along the picked curves alone"
        }
        (CrossingUse::PipePath, false) => {
            "the path crosses or touches itself, so the pipe along it would cross itself \
             there; change the path so that it does not"
        }
        (CrossingUse::PipePath, true) => {
            "the path crosses or touches itself, so the pipe along it would cross itself \
             there: Chain Selection also took the curves joined to the picked ones; turn it \
             off to run the pipe along the picked curves alone"
        }
        (CrossingUse::LoftRail, false) => {
            "a rail crosses or touches itself, so the loft through it would cross itself \
             there; change the rail so that it does not"
        }
        (CrossingUse::LoftRail, true) => {
            "a rail crosses or touches itself, so the loft through it would cross itself \
             there: Chain Selection also took the curves joined to the picked ones; turn it \
             off to follow the picked curves alone"
        }
        (CrossingUse::LoftCenterLine, false) => {
            "the center line crosses or touches itself, so the loft along it would cross \
             itself there; change the center line so that it does not"
        }
        (CrossingUse::LoftCenterLine, true) => {
            "the center line crosses or touches itself, so the loft along it would cross \
             itself there: Chain Selection also took the curves joined to the picked ones; \
             turn it off to follow the picked curves alone"
        }
    };
    let at = meeting.at;
    let detail = format!(
        "{message} ({}, at ({:.4}, {:.4}, {:.4}))",
        piece_names(pieces, meeting.pieces),
        at[0],
        at[1],
        at[2]
    );
    Err(crate::notice::said_at(
        message,
        detail,
        [crate::notice::NoticePlace::point(at)],
    ))
}

// The near pass over the part of a path a sweep or a pipe covers
// (mitcad#3590).

/// Points close along a curve from its start to its end (mitcad#3590):
/// what a part of a path is measured along. A spline's points by its knot
/// spans, as [`super::equation_curve::spline_near_pass_in`] measures it.
pub(crate) fn dense_line(curve: &Curve3) -> Vec<[f64; 3]> {
    const N: usize = 1024;
    let along = |f: &dyn Fn(f64) -> [f64; 3], t0: f64, t1: f64| -> Vec<[f64; 3]> {
        (0..=N)
            .map(|k| f(t0 + (t1 - t0) * k as f64 / N as f64))
            .collect()
    };
    match curve {
        Curve3::Point(p) => vec![*p],
        Curve3::Line { start, end } => vec![*start, *end],
        Curve3::BSpline { .. } => {
            super::equation_curve::spline_line(curve, 32).unwrap_or_else(|| samples(curve))
        }
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            ..
        } => along(
            &|t| conic_point(*center, *normal, *x_axis, (*major, *minor), t),
            *start,
            *end,
        ),
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => along(
            &|t| helix_point(*center, *axis, *x_axis, (*radius, *pitch), t),
            *start,
            *end,
        ),
    }
}

/// Points along a curve from its start to its end, as near together as it
/// takes for the straight lines between them to stay within `tolerance` of
/// it (mitcad#7196): near where it bends, far apart where it does not.
pub(crate) fn line_within(curve: &Curve3, tolerance: f64) -> Vec<[f64; 3]> {
    /// An arc is looked at in pieces of at most this angle.
    const PIECE: f64 = std::f64::consts::FRAC_PI_4;
    let pieces = |start: f64, end: f64| -> Vec<f64> {
        let count = ((end - start).abs() / PIECE).ceil().max(1.0) as usize;
        (0..=count)
            .map(|k| start + (end - start) * k as f64 / count as f64)
            .collect()
    };
    match curve {
        Curve3::Point(_) | Curve3::Line { .. } => samples(curve),
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let Some(at) = super::equation_curve::spline_spans(curve) else {
                return samples(curve);
            };
            let degree = *degree as usize;
            halved_line(
                &|t| bspline_point(degree, poles, weights, knots, t),
                &at,
                tolerance,
            )
        }
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            ..
        } => halved_line(
            &|t| conic_point(*center, *normal, *x_axis, (*major, *minor), t),
            &pieces(*start, *end),
            tolerance,
        ),
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => halved_line(
            &|t| helix_point(*center, *axis, *x_axis, (*radius, *pitch), t),
            &pieces(*start, *end),
            tolerance,
        ),
    }
}

/// The points of `on` at the parameters `at` and, between each two, halfway
/// again and again until the line between two is within `tolerance` of the
/// curve.
fn halved_line(on: &dyn Fn(f64) -> [f64; 3], at: &[f64], tolerance: f64) -> Vec<[f64; 3]> {
    /// A piece is halved so often at most: 65 536 parts.
    const DEEPEST: u32 = 16;
    let mut line: Vec<[f64; 3]> = at.first().map(|t| on(*t)).into_iter().collect();
    for w in at.windows(2) {
        // The pieces still to do, the next one last.
        let mut left = vec![(w[0], w[1], 0)];
        while let Some((from, to, depth)) = left.pop() {
            let (a, b) = (on(from), on(to));
            let far = |share: f64| off_segment(on(from + (to - from) * share), a, b) > tolerance;
            if depth < DEEPEST && [0.5, 0.25, 0.75].into_iter().any(far) {
                let middle = 0.5 * (from + to);
                left.push((middle, to, depth + 1));
                left.push((from, middle, depth + 1));
            } else {
                line.push(b);
            }
        }
    }
    line
}

/// How far a point is from the line between two others.
fn off_segment(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let chord = mitcad_vec3::sub(b, a);
    let length = mitcad_vec3::dot(chord, chord);
    let share = if length > 0.0 {
        (mitcad_vec3::dot(mitcad_vec3::sub(p, a), chord) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    distance(p, mitcad_vec3::add_scaled(a, chord, share))
}

/// The length of each piece of a path along its [`dense_line`]
/// (mitcad#3590).
pub(crate) fn piece_lengths(path: &[PathCurve]) -> Vec<f64> {
    path.iter()
        .map(|piece| {
            dense_line(&piece.curve)
                .windows(2)
                .map(|w| distance(w[0], w[1]))
                .sum()
        })
        .collect()
}

/// The part of a path a sweep or a pipe covers (mitcad#3590), as the
/// geometry kernel takes it: lengths along the path from its start; on a
/// closed path `from` below zero runs on across its start. `around`: once
/// round the whole closed path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SweptPart {
    pub from: f64,
    pub to: f64,
    pub around: bool,
}

/// The part of a path of `length` swept from `at` (a length along it)
/// `extent1` of the rest of it on and `extent2` back (on a closed path
/// fractions of the whole length), as the geometry kernel's sweeps and
/// pipes take them (mitcad#3590). A pipe's section is at the path's
/// start (`at` zero).
pub(crate) fn swept_part(
    length: f64,
    closed: bool,
    at: f64,
    extent1: f64,
    extent2: f64,
) -> SweptPart {
    if !(length > 0.0 && length.is_finite()) {
        return SweptPart {
            from: 0.0,
            to: 0.0,
            around: true,
        };
    }
    if !closed {
        return SweptPart {
            from: at - extent2 * at,
            to: at + extent1 * (length - at),
            around: false,
        };
    }
    let tolerance = 1e-9 * length.max(1.0);
    let mut part = SweptPart {
        from: at - extent2 * length,
        to: at + extent1 * length,
        around: extent1 + extent2 >= 1.0 - 1e-9,
    };
    if part.around && (at <= tolerance || at >= length - tolerance) {
        part.from = 0.0;
        part.to = length;
    }
    while part.to > length + tolerance {
        part.from -= length;
        part.to -= length;
    }
    part
}

/// Where a path crosses a plane (mitcad#3590, [`plane_crossings`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlaneCrossing {
    /// The length along the path from its start.
    pub at: f64,
    pub point: [f64; 3],
    /// The path's direction there (a unit vector).
    pub direction: [f64; 3],
}

/// Where `path` crosses the plane through `origin` square to the unit
/// `normal` (mitcad#3590), in order along the path, measured along its
/// pieces' [`dense_line`]s: where it passes from one side to the other,
/// and where it touches the plane.
pub(crate) fn plane_crossings(
    path: &[PathCurve],
    origin: [f64; 3],
    normal: [f64; 3],
) -> Vec<PlaneCrossing> {
    let mut line: Vec<[f64; 3]> = Vec::new();
    for piece in path {
        let points = dense_line(&piece.curve);
        let skip = usize::from(!line.is_empty());
        line.extend(points.into_iter().skip(skip));
    }
    let mut along = Vec::with_capacity(line.len());
    let mut total = 0.0;
    along.push(0.0);
    for w in line.windows(2) {
        total += distance(w[0], w[1]);
        along.push(total);
    }
    let tolerance = 1e-9 * f64::max(1.0, total);
    let side = |p: [f64; 3]| mitcad_vec3::dot(mitcad_vec3::sub(p, origin), normal);
    let sides: Vec<f64> = line
        .iter()
        .map(|p| {
            let d = side(*p);
            if d.abs() <= tolerance { 0.0 } else { d }
        })
        .collect();
    let mut found: Vec<PlaneCrossing> = Vec::new();
    for k in 0..line.len().saturating_sub(1) {
        let (a, b) = (line[k], line[k + 1]);
        let piece = mitcad_vec3::sub(b, a);
        let size = mitcad_vec3::norm(piece);
        if size <= 0.0 {
            continue;
        }
        let direction = mitcad_vec3::scale(piece, 1.0 / size);
        let (da, db) = (sides[k], sides[k + 1]);
        // A point on the plane counts once, from the first piece through
        // it (the next one finds it again where it already is).
        let f = if da == 0.0 {
            0.0
        } else if db == 0.0 {
            1.0
        } else if (da < 0.0) != (db < 0.0) {
            da / (da - db)
        } else {
            continue;
        };
        let at = along[k] + f * (along[k + 1] - along[k]);
        if found.last().is_some_and(|c| at - c.at <= tolerance) {
            continue;
        }
        found.push(PlaneCrossing {
            at,
            point: mitcad_vec3::add(a, mitcad_vec3::scale(piece, f)),
            direction,
        });
    }
    found
}

/// Where the part of a path a sweep or a pipe covers comes closer to
/// itself than `width` (mitcad#3579, mitcad#3590): each piece made from a
/// 3D Equation Curve (`sources`, [`equation_sources`], in the order of
/// `path`) checked over what of it `part` covers (the whole path when
/// None or once round it) with the curve's tolerance; the first such pass
/// with its curve. A piece's two parts apart in the covered part (a
/// closed path covered across its start, the piece cut by the start) are
/// each checked by itself.
pub(crate) fn near_pass(
    path: &[PathCurve],
    sources: &[Option<EquationSource>],
    width: f64,
    part: Option<SweptPart>,
) -> Option<(super::equation_curve::NearPass, EquationSource)> {
    use super::equation_curve::{spline_near_pass, spline_near_pass_in};
    let Some(part) = part.filter(|part| !part.around) else {
        return path.iter().zip(sources).find_map(|(piece, source)| {
            let source = (*source)?;
            spline_near_pass(&piece.curve, width, source.tolerance).map(|near| (near, source))
        });
    };
    let lengths = piece_lengths(path);
    let total: f64 = lengths.iter().sum();
    if !(total > 0.0 && total.is_finite()) {
        return None;
    }
    let closed = is_closed(path);
    // One closed piece: its part may run on across its start.
    let single = closed && path.len() == 1;
    let shifts: &[f64] = if closed { &[-1.0, 0.0, 1.0] } else { &[0.0] };
    let mut start = 0.0;
    for ((piece, source), length) in path.iter().zip(sources).zip(&lengths) {
        let first = start;
        start += length;
        let Some(source) = *source else {
            continue;
        };
        if !(*length > 0.0 && length.is_finite()) {
            continue;
        }
        let found = if single {
            spline_near_pass_in(
                &piece.curve,
                width,
                source.tolerance,
                part.from / total,
                part.to / total,
            )
        } else {
            shifts.iter().find_map(|shift| {
                let a = (part.from + shift * total).max(first);
                let b = (part.to + shift * total).min(first + length);
                if b <= a {
                    return None;
                }
                spline_near_pass_in(
                    &piece.curve,
                    width,
                    source.tolerance,
                    (a - first) / length,
                    (b - first) / length,
                )
            })
        };
        if let Some(near) = found {
            return Some((near, source));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(name: &str, a: [f64; 3], b: [f64; 3]) -> PathCurve {
        PathCurve {
            name: name.to_owned(),
            curve: Curve3::Line { start: a, end: b },
        }
    }

    fn names(path: &[PathCurve]) -> Vec<String> {
        path.iter()
            .map(|p| {
                let Some((a, b)) = curve_ends(&p.curve) else {
                    return p.name.clone();
                };
                format!("{}:{:?}->{:?}", p.name, a, b)
            })
            .collect()
    }

    #[test]
    fn chains_start_at_the_free_end_of_the_first_curve() {
        let c1 = line("c1", [0.0; 3], [40.0, 0.0, 0.0]);
        let c2 = line("c2", [60.0, 20.0, 0.0], [40.0, 0.0, 0.0]);
        let c3 = line("c3", [60.0, 20.0, 0.0], [60.0, 60.0, 0.0]);
        let path = chain(vec![c1.clone(), c3.clone(), c2.clone()]).unwrap();
        assert_eq!(
            names(&path),
            [
                "c1:[0.0, 0.0, 0.0]->[40.0, 0.0, 0.0]",
                "c2:[40.0, 0.0, 0.0]->[60.0, 20.0, 0.0]",
                "c3:[60.0, 20.0, 0.0]->[60.0, 60.0, 0.0]"
            ]
        );
        // The last curve first: from its free end backwards.
        let path = chain(vec![c3.clone(), c1.clone(), c2.clone()]).unwrap();
        assert_eq!(path[0].name, "c3");
        assert_eq!(curve_ends(&path[0].curve).unwrap().0, [60.0, 60.0, 0.0]);
        // A curve inside the chain: along its own direction (c2 runs from
        // (60, 20) to (40, 0), so the path starts at c3's free end).
        let path = chain(vec![c2, c1, c3]).unwrap();
        assert_eq!(
            path.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["c3", "c2", "c1"]
        );
        assert_eq!(curve_ends(&path[2].curve).unwrap().1, [0.0; 3]);
    }

    #[test]
    fn branches_gaps_and_closed_curves_are_errors() {
        let a = line("c1", [0.0; 3], [10.0, 0.0, 0.0]);
        let b = line("c2", [10.0, 0.0, 0.0], [20.0, 0.0, 0.0]);
        let c = line("c3", [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]);
        let far = line("c4", [50.0, 0.0, 0.0], [60.0, 0.0, 0.0]);
        let error = chain(vec![a.clone(), b.clone(), c]).unwrap_err();
        assert!(error.contains("branches at (10.000000"), "{error}");
        let error = chain(vec![a.clone(), far]).unwrap_err();
        assert!(error.contains("c4 does not join the others"), "{error}");
        let circle = PathCurve {
            name: "c5".to_owned(),
            curve: Curve3::Conic {
                center: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                major: 5.0,
                minor: 5.0,
                start: 0.0,
                end: TAU,
                closed: true,
            },
        };
        assert!(is_closed(&chain(vec![circle.clone()]).unwrap()));
        let error = chain(vec![a, circle]).unwrap_err();
        assert!(error.contains("c5 is a closed curve"), "{error}");
    }

    /// A U of three 10 mm lines from (x0, 0, 0), listed out of order, and
    /// the square it closes into (mitcad#3563).
    fn u_lines(x0: f64) -> Vec<PathCurve> {
        vec![
            line("c6", [x0 + 10.0, 0.0, 0.0], [x0 + 10.0, 10.0, 0.0]),
            line("c5", [x0, 0.0, 0.0], [x0 + 10.0, 0.0, 0.0]),
            line("c7", [x0 + 10.0, 10.0, 0.0], [x0, 10.0, 0.0]),
        ]
    }

    #[test]
    fn pieces_far_from_the_origin_chain_by_their_size() {
        // (mitcad#3563) At the origin and 215 km from it: one open chain
        // from the free end, closed with the fourth line, a wall of one
        // chain. A share of the largest coordinate (215 mm there) made the
        // ends of each 10 mm line one point: "closes on itself".
        for x0 in [0.0, -215_000_000.0] {
            let path = chain(u_lines(x0)).unwrap();
            let order: Vec<&str> = path.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(order, ["c5", "c6", "c7"], "at {x0}");
            assert_eq!(curve_ends(&path[0].curve).unwrap().0, [x0, 0.0, 0.0]);
            assert!(!is_closed(&path), "at {x0}");
            let mut square = u_lines(x0);
            square.push(line("c8", [x0, 10.0, 0.0], [x0, 0.0, 0.0]));
            assert!(is_closed(&chain(square.clone()).unwrap()), "at {x0}");
            let walls = wall_chains(square, &SketchFrame::XY).unwrap();
            assert_eq!(walls.len(), 1, "at {x0}");
            assert_eq!(walls[0].len(), 4, "at {x0}");
            assert_eq!(wall_chains(u_lines(x0), &SketchFrame::XY).unwrap().len(), 1);
        }
    }

    #[test]
    fn a_closed_chain_runs_along_its_first_curve() {
        let square = [
            line("c1", [0.0; 3], [10.0, 0.0, 0.0]),
            line("c2", [10.0, 10.0, 0.0], [10.0, 0.0, 0.0]),
            line("c3", [10.0, 10.0, 0.0], [0.0, 10.0, 0.0]),
            line("c4", [0.0, 10.0, 0.0], [0.0; 3]),
        ];
        let path = chain(square.to_vec()).unwrap();
        assert!(is_closed(&path));
        assert_eq!(
            path.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["c1", "c2", "c3", "c4"]
        );
        assert_eq!(curve_ends(&path[1].curve).unwrap().1, [10.0, 10.0, 0.0]);
    }

    #[test]
    fn reversed_curves_run_between_the_same_points() {
        let arc = Curve3::Conic {
            center: [1.0, 2.0, 3.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 4.0,
            minor: 2.0,
            start: 0.3,
            end: 2.0,
            closed: false,
        };
        let spline = Curve3::BSpline {
            degree: 2,
            poles: vec![[0.0; 3], [1.0, 2.0, 0.0], [3.0, 2.0, 1.0], [4.0, 0.0, 0.0]],
            weights: vec![1.0, 2.0, 1.0, 1.0],
            knots: vec![0.0, 0.0, 0.0, 0.4, 1.0, 1.0, 1.0],
        };
        let helix = Curve3::Helix {
            center: [1.0, 2.0, 3.0],
            axis: [0.0, 0.0, 1.0],
            x_axis: [0.0, 1.0, 0.0],
            radius: 4.0,
            pitch: -3.0,
            start: -1.0,
            end: 9.0,
        };
        for curve in [arc, spline, helix] {
            let (a, b) = curve_ends(&curve).unwrap();
            let (c, d) = curve_ends(&reversed(curve.clone())).unwrap();
            assert!(
                distance(a, d) < 1e-12 && distance(b, c) < 1e-12,
                "{curve:?}"
            );
        }
        let ends = curve_ends(&Curve3::BSpline {
            degree: 1,
            poles: vec![[0.0; 3], [2.0, 0.0, 0.0], [4.0, 0.0, 0.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.5, 1.0, 1.0],
        })
        .unwrap();
        assert_eq!(ends, ([0.0; 3], [4.0, 0.0, 0.0]));
    }

    #[test]
    fn a_helix_path_runs_from_its_start_angle_to_its_end_angle() {
        use super::super::geom_ref::HelixPath;
        // A quarter turn more than one, rising 8 a turn about z through
        // (1, 2, 3), from the x axis (made square to the axis).
        let mut helix = HelixPath {
            center: [1.0, 2.0, 3.0],
            axis: [0.0, 0.0, 2.0],
            x_axis: [1.0, 0.0, 0.5],
            radius: 5.0,
            pitch: 8.0,
            start_angle: 0.0,
            end_angle: 1.25 * TAU,
        };
        let close = |a: [f64; 3], b: [f64; 3]| distance(a, b) < 1e-9;
        let (a, b) = curve_ends(&helix.curve().unwrap()).unwrap();
        assert!(close(a, [6.0, 2.0, 3.0]), "{a:?}");
        assert!(close(b, [1.0, 7.0, 13.0]), "{b:?}");
        // The other way round: the same helix, from its end angle back.
        std::mem::swap(&mut helix.start_angle, &mut helix.end_angle);
        let curve = helix.curve().unwrap();
        let Curve3::Helix { start, end, .. } = curve else {
            panic!("{curve:?}")
        };
        assert!(start < end);
        let (c, d) = curve_ends(&curve).unwrap();
        assert!(close(c, b) && close(d, a), "{c:?} {d:?}");
        // Left-handed: the same turn, below its axis' origin at 2.5π.
        helix.pitch = -8.0;
        let (_, d) = curve_ends(&helix.curve().unwrap()).unwrap();
        assert!(close(d, [6.0, 2.0, 3.0]), "{d:?}");
        let (c, _) = curve_ends(&helix.curve().unwrap()).unwrap();
        assert!(close(c, [1.0, 7.0, -7.0]), "{c:?}");
        // No pitch, no radius, an x axis along the axis: errors.
        for (pitch, radius, x) in [
            (0.0, 5.0, [1.0, 0.0, 0.0]),
            (8.0, 0.0, [1.0, 0.0, 0.0]),
            (8.0, 5.0, [0.0, 0.0, 1.0]),
        ] {
            let bad = HelixPath {
                pitch,
                radius,
                x_axis: x,
                ..helix.clone()
            };
            assert!(bad.check().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_plane_at_a_paths_start_is_square_to_its_tangent() {
        // mitcad#7051: taken from the path's first chord it leaned on a
        // bent path (1.4 degrees on the quarter arc below) and met the
        // path past its start.
        use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2};
        let conic = |start: f64, end: f64, closed: bool| Curve3::Conic {
            center: [1.0, 2.0, 3.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 50.0,
            minor: 50.0,
            start,
            end,
            closed,
        };
        let spline =
            |degree: u32, poles: &[[f64; 3]], weights: &[f64], knots: &[f64]| Curve3::BSpline {
                degree,
                poles: poles.to_vec(),
                weights: weights.to_vec(),
                knots: knots.to_vec(),
            };
        let bent = [
            [0.0; 3],
            [0.0, 3.0, 4.0],
            [10.0, 9.0, 4.0],
            [20.0, 9.0, -5.0],
            [30.0, 0.0, 0.0],
        ];
        let clamped = [0.0, 0.0, 0.0, 0.0, 0.4, 1.0, 1.0, 1.0, 1.0];
        let uniform = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
        let mut resting = bent;
        resting[1] = resting[0];
        let helix = Curve3::Helix {
            center: [1.0, 2.0, 3.0],
            axis: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            radius: 4.0,
            pitch: 3.0 * TAU,
            start: 0.0,
            end: 9.0,
        };
        let cases = [
            ("arc", conic(0.0, FRAC_PI_2, false), [0.0, 1.0, 0.0]),
            (
                "arc from 45 degrees",
                conic(TAU / 8.0, 2.0, false),
                [-FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0],
            ),
            (
                "arc run the other way",
                reversed(conic(0.0, FRAC_PI_2, false)),
                [1.0, 0.0, 0.0],
            ),
            ("circle", conic(0.0, TAU, true), [0.0, 1.0, 0.0]),
            (
                "circle run the other way",
                reversed(conic(0.0, TAU, true)),
                [0.0, -1.0, 0.0],
            ),
            // Towards its second pole.
            ("spline", spline(3, &bent, &[], &clamped), [0.0, 0.6, 0.8]),
            (
                "rational spline",
                spline(3, &bent, &[1.0, 5.0, 0.5, 2.0, 1.0], &clamped),
                [0.0, 0.6, 0.8],
            ),
            // A uniform cubic runs from its first pole's side to its
            // third's there.
            (
                "spline with single end knots",
                spline(3, &bent, &[], &uniform),
                mitcad_vec3::unit([10.0, 9.0, 4.0]).unwrap(),
            ),
            // No derivative at its start: towards the next pole.
            (
                "spline with its first pole twice",
                spline(3, &resting, &[], &clamped),
                mitcad_vec3::unit([10.0, 9.0, 4.0]).unwrap(),
            ),
            (
                "spline run the other way",
                reversed(spline(3, &bent, &[], &clamped)),
                mitcad_vec3::unit([-10.0, 9.0, -5.0]).unwrap(),
            ),
            ("helix", helix, [0.0, 0.8, 0.6]),
        ];
        let from = [41.0, 2.0, 3.0];
        let curves = [line("fixed1", from, [61.0, 2.0, 3.0])];
        for (what, curve, tangent) in cases {
            let path = [PathCurve {
                name: "c1".to_owned(),
                curve,
            }];
            let frame = plane_at_start(&path, &curves).unwrap();
            assert_eq!(frame.origin, from, "{what}");
            let normal = frame.normal();
            assert!(
                distance(normal, tangent) < 1e-12,
                "{what}: {normal:?}, not {tangent:?}"
            );
        }
        // No direction: a point.
        let point = [PathCurve {
            name: "c1".to_owned(),
            curve: Curve3::Point([0.0; 3]),
        }];
        assert!(plane_at_start(&point, &curves).is_err());
    }

    #[test]
    fn sheet_chains_run_as_drawn_when_asked() {
        // mitcad#3448: a chain bending to the right, drawn from (0, 0).
        // Thin walls (and a surface extrusion by default) run it so that it
        // bends to the left; as drawn it keeps its direction.
        let c1 = line("c1", [0.0; 3], [10.0, 0.0, 0.0]);
        let c2 = line("c2", [10.0, 0.0, 0.0], [10.0, -10.0, 0.0]);
        let left = wall_chains(vec![c1.clone(), c2.clone()], &SketchFrame::XY).unwrap();
        assert_eq!(
            names(&left[0]),
            [
                "c2:[10.0, -10.0, 0.0]->[10.0, 0.0, 0.0]",
                "c1:[10.0, 0.0, 0.0]->[0.0, 0.0, 0.0]"
            ]
        );
        let drawn = sheet_chains(vec![c1, c2], &SketchFrame::XY, true).unwrap();
        assert_eq!(
            names(&drawn[0]),
            [
                "c1:[0.0, 0.0, 0.0]->[10.0, 0.0, 0.0]",
                "c2:[10.0, 0.0, 0.0]->[10.0, -10.0, 0.0]"
            ]
        );
    }

    #[test]
    fn a_taper_leans_to_the_left_of_the_first_curve_as_drawn() {
        // mitcad#6980: whichever way the chain runs.
        let up = [0.0, 0.0, 1.0];
        let down = [0.0, 0.0, -1.0];
        let c1 = line("c1", [0.0; 3], [10.0, 0.0, 0.0]);
        let c2 = line("c2", [10.0, 0.0, 0.0], [10.0, -10.0, 0.0]);
        let drawn = vec![c1.clone(), c2.clone()];
        // It bends to the right, so it runs from c2 back along c1: the left
        // of c1 as drawn is the chain's right.
        let chains = wall_chains(drawn.clone(), &SketchFrame::XY).unwrap();
        assert!(!leans_left(&chains[0], &drawn, up));
        let chains = sheet_chains(drawn.clone(), &SketchFrame::XY, true).unwrap();
        assert!(leans_left(&chains[0], &drawn, up));
        // One line as drawn.
        let alone = wall_chains(vec![c1.clone()], &SketchFrame::XY).unwrap();
        assert!(leans_left(&alone[0], &drawn, up));
        // A closed chain outwards: to its right where it runs
        // counter-clockwise seen against the view, far from the origin too.
        for at in [0.0, 2.0e5] {
            let p = [at, at, 0.0];
            let q = [at + 10.0, at, 0.0];
            let r = [at, at + 10.0, 0.0];
            let loop_of = vec![line("c1", p, q), line("c2", q, r), line("c3", r, p)];
            let chains = wall_chains(loop_of.clone(), &SketchFrame::XY).unwrap();
            assert!(!leans_left(&chains[0], &loop_of, up));
            assert!(leans_left(&chains[0], &loop_of, down));
        }
    }

    #[test]
    fn the_swept_part_and_the_plane_crossings_are_the_kernels() {
        // mitcad#3590: as the geometry kernel's sweeps and pipes take them.
        let part = |closed, at, one, two| swept_part(100.0, closed, at, one, two);
        // Open: fractions of the parts on either side of the profile.
        let open = part(false, 40.0, 0.5, 0.25);
        assert_eq!((open.from, open.to, open.around), (30.0, 70.0, false));
        // Closed: of the whole length, back across the start.
        let closed = part(true, 10.0, 0.5, 0.3);
        assert!((closed.from + 20.0).abs() < 1e-9 && (closed.to - 60.0).abs() < 1e-9);
        assert!(!closed.around);
        // On past the end: moved back by the length.
        let past = part(true, 80.0, 0.4, 0.0);
        assert!((past.from + 20.0).abs() < 1e-9 && (past.to - 20.0).abs() < 1e-9);
        assert!(part(true, 30.0, 0.7, 0.3).around);
        // A path of two lines crosses the plane x = 15 once, 15 along it
        // and square to it; the plane x = 20, which it meets at the joint
        // and then runs in, once at the joint.
        let path = [
            line("c1", [0.0; 3], [20.0, 0.0, 0.0]),
            line("c2", [20.0, 0.0, 0.0], [20.0, 10.0, 0.0]),
        ];
        let found = plane_crossings(&path, [15.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((found[0].at - 15.0).abs() < 1e-9, "{found:?}");
        assert_eq!(found[0].direction, [1.0, 0.0, 0.0]);
        let at_joint = plane_crossings(&path, [20.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert_eq!(at_joint.len(), 1, "{at_joint:?}");
        assert!((at_joint[0].at - 20.0).abs() < 1e-9, "{at_joint:?}");
        assert_eq!(piece_lengths(&path), [20.0, 10.0]);
    }
}
