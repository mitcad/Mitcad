// SPDX-License-Identifier: MIT
//! Designs without bodies linked for their sketches and construction
//! geometry (mitcad#3537): "skeleton" designs that drive the designs that
//! link them.
//!
//! Insert Component, Linked › Whole design, of a design whose features
//! make no bodies (only sketches, construction planes, axes and points)
//! makes a read-only linked component as for any linked design, its base
//! feature holding no bodies. Each sketch and construction feature of the
//! design, of its root and of every occurrence of its components, comes in
//! as a feature of the linked component with its geometry fixed where the
//! design places it, in the linked component's coordinates (or those of
//! the design's one component, mitcad#2429): a sketch on the component's
//! XY plane with its own frame, its curves and points where the design
//! solved them, fixed, without constraints or dimensions; a construction
//! plane, axis or point as a fixed one. They keep the design's names and
//! light bulbs, and each sketch keeps the design's curve and point ids.
//!
//! What picks them goes through the existing rules for geometry of other
//! components (a sketch on a linked plane, Project with Projection Link of
//! a linked curve, an intersection, the Design Policy of both owners), so
//! it follows where the linked component is placed.
//!
//! The link records which feature stands for which of the design's
//! ([`LinkReferences`]), by its number there and those of the occurrences
//! it is in, which the design gives to no other once a file has had them,
//! also after an undo (mitcad#6877, `parameter_numbers.rs`) or when an
//! older version is restored (mitcad#6880). Reading the
//! file again (on open, Update Link, Update All Links, the design edited in
//! place) gives each of those features its new geometry and name in place,
//! keeping its uid, so that the picks of it stay. A feature the design
//! gained comes in after the others; one it lost goes, unless a feature of
//! this design uses it: then
//! it keeps its last geometry, marked `gone`, with a line saying what
//! needs repair. A sketch that a feature of this design uses keeps the
//! curves and points the design no longer has in the same way. A file that
//! cannot be read leaves everything as it was, with a line. No body is
//! made for any of it.
//!
//! A design with bodies that shows sketches or construction geometry
//! (mitcad#3800, GitHub #1313: a skeleton of named surfaces and the
//! sketches and planes they are built on) is linked the same way when it
//! comes in flat (its root's own features, or its one component's, with
//! no components placed in it): its bodies come into the base feature
//! with their names there (mitcad#3623), and its sketches and
//! construction features after it as above, so that inserting it and
//! reading a link made before it had bodies give the same linked
//! features. "Shows" is the light bulb: one of them is shown in the
//! design, by its light bulb or by default (a construction feature, a
//! sketch no feature uses). A part whose sketches are all used by its
//! features and hidden, a design with components and chosen parts link
//! their bodies only, as before. Each linked feature keeps the light bulb
//! it has in the design: a sketch the design hides because its features
//! use it comes in hidden.
//!
//! A plain link of such a design, made while it showed none of them
//! (mitcad#3874), takes them when the design is read again and shows one:
//! Update Link, Update All Links, opening the design and Edit in Place read
//! it as a fresh insert reads it, its bodies keeping their numbers, names
//! and what was set on them here, so that it ends up as a fresh insert of
//! the design. A link of one with bodies whose file cannot be read says
//! that its bodies, sketches and construction geometry are kept.
//!
//! So does a plain link made before mitcad#3800 of a design that showed
//! them already (mitcad#3920, GitHub #1313): opening the design, Update
//! Link and Update All Links read its unchanged file for them. Choosing the
//! whole design again instead of chosen parts (`set_link_parts`) links it
//! with them at once, as a fresh insert does.
//!
//! A skeleton's 3D sketches and Curve Through Points curves come in the
//! same way as its sketches (mitcad#5436, cloud report #1981: a 3D skeleton
//! of parametric points joined by 3D lines). A 3D sketch becomes a 3D
//! sketch of the linked component on its XY plane with its own frame where
//! the skeleton solved it, its points and curves there with their ids,
//! without relations, dimensions, reference curves or the records that
//! drive them. A Curve Through Points becomes one through fixed points
//! where the skeleton's points were, in the same order, with the same form
//! and corner radii, its spline ends against fixed planes: the planes
//! touching the skeleton's supports where the ends met them, which give
//! the same end directions. Both count as what makes a design a skeleton
//! ([`is_reference`]); Points from Coordinates come in as construction
//! points, as before, so the linked lines and curves end on the linked
//! points. A 3D sketch that a feature of this design uses keeps the points
//! and curves the skeleton no longer has, as a sketch does.
//!
//! The skeleton's user parameters come with its geometry, read only here
//! (mitcad#6566, `linked_parameters.rs`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use super::mounts::SourceMount;
use super::{DocState, Document, ModelError, invalid};
use crate::assembly::{ExternalLink, LinkReferences, LinkTop, LinkedReference, SourceDimension};
use crate::datum::{Datum, Vec3};
use crate::features::construction::{AxisDefinition, PlaneDefinition, PointDefinition};
use crate::features::geom_ref::{self, GeomRef, Resolver};
use crate::features::{
    BaseBody, ConstructionAxisDef, ConstructionPlaneDef, ConstructionPointDef,
    CurveThroughPointsDef, FeatureDef, FeatureEntry, FrameDef, PointsEnd, SketchDef, SketchOutput,
    SketchPlane, SpatialSketchDef, SpatialSketchOutput, ThroughEnd, ThroughForm, ThroughPoint,
    ValueInput,
};
use crate::ids::{BodyUid, ComponentUid, EntityUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::recompute::{FeatureResult, Recomputed};
use crate::transform::Transform;

/// One sketch or construction feature of a linked design as read
/// (mitcad#3537): where it is in the design, its name, its geometry fixed
/// as a definition of the linked component (its values as numbers: a
/// linked Curve Through Points' corner radii, mitcad#5436), and the light
/// bulb the design gives it when it sets one.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ReadReference {
    pub occurrences: Vec<OccurrenceUid>,
    pub source: FeatureUid,
    pub name: String,
    pub def: FeatureDef<ValueInput>,
    pub visible: Option<bool>,
    /// A sketch's driving dimensions of its circles and arcs, with their
    /// parameters' names (mitcad#5756, `link_parameter_names.rs`).
    pub dimensions: Vec<SourceDimension>,
}

/// A linked design without bodies read (mitcad#3537): its sketches and
/// construction geometry, in timeline order, and its mount frames
/// (mitcad#525), in the linked component's coordinates.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct ReferenceRead {
    pub top: bool,
    pub items: Vec<ReadReference>,
    pub mounts: Vec<SourceMount>,
}

/// What reading a linked design without bodies again does to its linked
/// component (mitcad#3537), worked out against the design as it is.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct ReferenceUpdate {
    pub top: bool,
    /// The features kept, in their order, each with its new name,
    /// definition and light bulb (None: it keeps its last geometry).
    pub kept: Vec<(LinkedReference, Option<ReadReference>)>,
    /// Those the design no longer has and nothing uses.
    pub removed: BTreeSet<FeatureUid>,
    /// Those the design gained.
    pub added: Vec<ReadReference>,
}

/// Whether a feature is one a linked design without bodies brings: a
/// sketch, a 3D sketch, a Curve Through Points (mitcad#5436) or a
/// construction plane, axis or point.
fn is_reference(def: &FeatureDef) -> bool {
    matches!(
        def,
        FeatureDef::Sketch(_)
            | FeatureDef::SpatialSketch(_)
            | FeatureDef::CurveThroughPoints(_)
            | FeatureDef::ConstructionPlane(_)
            | FeatureDef::ConstructionAxis(_)
            | FeatureDef::ConstructionPoint(_)
    )
}

/// Whether a design can have no bodies, by its features alone: none
/// before the marker that is on can make one (a linked design without
/// bodies in it neither), and it has a sketch or construction feature.
/// The evaluation says the rest ([`Document::reference_read`]).
fn bodyless(source: &DocState) -> bool {
    let active = &source.features[..source.marker.min(source.features.len())];
    let makes_bodies = active
        .iter()
        .filter(|f| !f.suppressed)
        .any(|f| match &f.def {
            FeatureDef::Base(base) => !base.bodies.is_empty(),
            def => def.info().creates_bodies(),
        });
    !makes_bodies && active.iter().any(|f| !f.suppressed && is_reference(&f.def))
}

/// Whether a design shows a sketch or construction feature (mitcad#3800):
/// one before the marker on, not suppressed, whose light bulb is on or
/// which is shown by default.
fn shows_references(source: &DocState) -> bool {
    let used = source.used_sketches();
    let active = &source.features[..source.marker.min(source.features.len())];
    active
        .iter()
        .filter(|f| !f.suppressed && is_reference(&f.def))
        .any(|f| source.feature_shown(f, &used) == Some(true))
}

/// Whether a design comes in flat (mitcad#3800): no component placed in
/// its root, or, read as its one component `top` (mitcad#2429), none
/// placed in that.
fn flat(source: &DocState, top: Option<&LinkTop>) -> bool {
    match top {
        Some(top) => source.assembly.children(top.component).next().is_none(),
        None => !super::link_tree::has_components(source),
    }
}

/// How the plain link `link` (the whole design's bodies only) of the design
/// `source` is read with its sketches and construction geometry
/// (mitcad#3874): Some(None) with the design's root, Some(its one
/// component) when the link was made as that (mitcad#2429) and the design
/// keeps that shape; None for a link that is not plain (chosen parts, an
/// envelope, a board, linked with its components or options, already with
/// its sketches).
fn plain_link_top(link: &ExternalLink, source: &DocState) -> Option<Option<LinkTop>> {
    if link.references.is_some()
        || link.parts.is_some()
        || link.envelope.is_some()
        || link.board.is_some()
    {
        return None;
    }
    match &link.tree {
        None => Some(None),
        // Its one component linked with nothing placed in it: no
        // component, occurrence or joint of its own.
        Some(tree)
            if tree.top.is_some()
                && tree.options.is_none()
                && tree.components.is_empty()
                && tree.occurrences.is_empty()
                && tree.features.is_empty()
                && tree.envelopes.is_empty() =>
        {
            super::link_tree::top_now(tree, source).map(Some)
        }
        Some(_) => None,
    }
}

/// Whether the plain link `link` of the design `source` takes the design's
/// sketches and construction geometry when it is read
/// ([`Document::plain_link_mixed_read`]), by the design's features alone:
/// it comes in flat and shows one. A file that has not changed since the
/// link was made is read for it too (mitcad#3920: a link made before
/// mitcad#3800 of a design that showed them already).
pub(super) fn plain_link_switches(link: &ExternalLink, source: &DocState) -> bool {
    plain_link_top(link, source)
        .is_some_and(|top| flat(source, top.as_ref()) && shows_references(source))
}

/// The light bulb a feature of the design is linked with: its own when
/// set, off when the design hides it by default (a sketch its features
/// use, mitcad#3800), else none (shown).
fn linked_bulb(source: &DocState, f: &FeatureEntry, used: &BTreeSet<FeatureUid>) -> Option<bool> {
    source
        .feature_visibility
        .get(&f.uid)
        .copied()
        .or_else(|| (!DocState::shown_by_default(f, used)).then_some(false))
}

/// The transform of the design's root into the coordinates its sketches
/// and construction geometry are read in: those of its one component
/// (mitcad#2429) when `top` is given.
fn read_frame(top: Option<&LinkTop>) -> Transform {
    top.map_or(Transform::IDENTITY, |top| {
        crate::assembly::inverse(&top.placement)
    })
}

/// A sketch of the design as a sketch of the linked component: its curves
/// and points where the design solved them, fixed, on the XY plane with
/// its own frame moved by `place`. Its constraints, dimensions,
/// projections, patterns, offsets and other driving records stay behind:
/// the design drives it.
pub(crate) fn linked_sketch<P>(
    def: &SketchDef,
    output: &SketchOutput,
    place: &Transform,
) -> SketchDef<P> {
    // The definition as this evaluation made its offsets (mitcad#1234) and
    // drew its airfoils (mitcad#6184): `store` below moves points, never a
    // spline's control list or knots.
    let from = output.retrimmed.as_ref().map_or(def, |r| &r.def);
    let mut entities = from.entities.clone();
    output.solved.store(&mut entities);
    for entity in &mut entities {
        entity.fixed = true;
    }
    let frame = place.apply_frame(&output.frame);
    SketchDef {
        plane: SketchPlane::Xy,
        frame: Some(Box::new(FrameDef {
            origin: frame.origin,
            x_axis: frame.x_axis,
            y_axis: frame.y_axis,
        })),
        entities,
        texts: from.texts.clone(),
        ..SketchDef::default()
    }
}

/// A construction feature's datum as a fixed one moved by `place`.
fn linked_datum<P>(datum: &Datum, place: &Transform) -> FeatureDef<P> {
    match datum {
        Datum::Plane(p) => {
            FeatureDef::ConstructionPlane(ConstructionPlaneDef::new(PlaneDefinition::Fixed {
                origin: place.apply_point(p.origin),
                x_axis: place.apply_vector(p.x_axis),
                y_axis: place.apply_vector(p.y_axis),
            }))
        }
        Datum::Axis(a) => {
            FeatureDef::ConstructionAxis(ConstructionAxisDef::new(AxisDefinition::Fixed {
                origin: place.apply_point(a.origin),
                direction: place.apply_vector(a.direction),
            }))
        }
        Datum::Point(p) => {
            FeatureDef::ConstructionPoint(ConstructionPointDef::new(PointDefinition::Fixed {
                point: place.apply_point(p.point),
            }))
        }
    }
}

/// A 3D sketch of the design as a 3D sketch of the linked component
/// (mitcad#5436): its points and curves where the design solved them (the
/// arcs' and circles' normals and radii, the splines' end tangents), with
/// their ids, on the XY plane with its own frame moved by `place`. Its
/// relations, dimensions, reference curves, patterns and the records a
/// converted planar sketch keeps stay behind: the design drives it. None
/// when it did not solve.
fn linked_spatial<P>(
    def: &SpatialSketchDef,
    output: &SpatialSketchOutput,
    place: &Transform,
) -> Option<SpatialSketchDef<P>> {
    if output.failure.is_some() {
        return None;
    }
    let (Some(frame), Some(solved)) = (output.frame.as_ref(), output.solved.as_ref()) else {
        return None;
    };
    let mut at = def.clone();
    at.store_solved(solved);
    let frame = place.apply_frame(frame);
    Some(SpatialSketchDef {
        support: SketchPlane::Xy,
        frame: Some(Box::new(FrameDef {
            origin: frame.origin,
            x_axis: frame.x_axis,
            y_axis: frame.y_axis,
        })),
        points: at.points,
        curves: at
            .curves
            .into_iter()
            .filter(|c| !c.is_reference())
            .collect(),
        texts: at.texts,
        ..SpatialSketchDef::default()
    })
}

/// A Curve Through Points of the design as the design made it
/// (mitcad#5436), in its component's coordinates: each point's place with
/// its corner radius, in order, and each spline end's condition with the
/// point of its support it was read against and the support's normal
/// there.
struct CurveRead {
    form: ThroughForm,
    points: Vec<(Vec3, Option<f64>)>,
    ends: [Option<(ThroughEnd, Vec3, Vec3)>; 2],
}

impl CurveRead {
    /// The curve as one of the linked component through fixed points
    /// moved by `place`, its ends against the fixed planes touching its
    /// supports there: the same curve, as the design made it.
    fn linked(&self, place: &Transform) -> CurveThroughPointsDef<ValueInput> {
        let end = |end: &Option<(ThroughEnd, Vec3, Vec3)>| {
            end.map(|(condition, point, normal)| PointsEnd {
                condition,
                support: GeomRef::FixedPlane {
                    origin: place.apply_point(point),
                    normal: place.apply_vector(normal),
                    x_axis: None,
                },
            })
        };
        CurveThroughPointsDef {
            form: self.form,
            points: self
                .points
                .iter()
                .map(|(at, radius)| ThroughPoint {
                    at: GeomRef::FixedPoint(place.apply_point(*at)),
                    radius: radius.map(ValueInput::Number),
                })
                .collect(),
            start: end(&self.ends[0]),
            end: end(&self.ends[1]),
        }
    }
}

/// The result of the design's feature `uid` in its evaluation `result`.
fn result_of<'a, S>(
    source: &DocState,
    result: &'a Recomputed<S>,
    uid: FeatureUid,
) -> Option<&'a FeatureResult<S>> {
    source
        .position(uid)
        .and_then(|i| result.results.get(i))
        .filter(|r| r.uid == uid)
        .or_else(|| result.results.iter().find(|r| r.uid == uid))
}

/// What the design's 3D sketch `uid` gave in its evaluation `result`.
fn spatial_output<'a, S>(
    source: &DocState,
    result: &'a Recomputed<S>,
    uid: FeatureUid,
) -> Option<&'a SpatialSketchOutput> {
    result_of(source, result, uid)?
        .output
        .as_deref()?
        .extras
        .spatial
        .as_deref()
}

/// Resolves the references of a linked design's features against its own
/// evaluation (mitcad#5436: the points a Curve Through Points ran
/// through), each in its component's coordinates as the feature read it:
/// a Curve Through Points has no links to other components.
struct ReadResolver<'a, K: Kernel> {
    kernel: &'a K,
    source: &'a DocState,
    result: &'a Recomputed<K::Shape>,
}

impl<K: Kernel> Resolver for ReadResolver<'_, K> {
    type Kernel = K;

    fn kernel(&self) -> &K {
        self.kernel
    }

    fn sheets(&self) -> Option<&crate::sheet::SheetStates> {
        Some(&self.result.sheets)
    }

    fn name(&self, uid: FeatureUid) -> String {
        self.source
            .entry(uid)
            .map_or_else(|| uid.to_string(), |f| f.name.clone())
    }

    fn datum(&mut self, uid: FeatureUid) -> Result<Datum, String> {
        self.result
            .datums
            .get(&uid)
            .map(|d| d.value)
            .ok_or_else(|| format!("{} has no result", self.name(uid)))
    }

    fn joint_origin(&self, uid: FeatureUid) -> bool {
        self.source
            .entry(uid)
            .is_some_and(|f| matches!(f.def, FeatureDef::JointOrigin(_)))
    }

    fn shape(&mut self, body: BodyUid) -> Result<K::Shape, String> {
        self.result
            .bodies
            .get(&body)
            .map(|b| b.value.clone())
            .ok_or_else(|| format!("body {body} does not exist at the timeline marker"))
    }

    fn sketch(&mut self, uid: FeatureUid) -> Result<Arc<SketchOutput>, String> {
        self.result
            .sketches
            .get(&uid)
            .map(|s| s.value.clone())
            .ok_or_else(|| format!("{} has no result", self.name(uid)))
    }

    fn mount(&mut self, feature: FeatureUid, name: &str) -> Result<Transform, String> {
        let label = self.name(feature);
        crate::features::derived_part::mount_frame(&self.result.results, feature, name, &label)
    }

    fn feature_curve(
        &mut self,
        feature: FeatureUid,
    ) -> Result<Arc<Vec<crate::sweeps::PathCurve>>, String> {
        result_of(self.source, self.result, feature)
            .filter(|r| r.status.is_ok())
            .and_then(|r| r.output.as_ref()?.extras.curve.clone())
            .ok_or_else(|| format!("{} has no curve", self.name(feature)))
    }

    fn spatial_entity(
        &mut self,
        sketch: FeatureUid,
        entity: crate::sketch::Ref,
    ) -> Option<Result<crate::kernel::Curve3, String>> {
        if !matches!(self.source.entry(sketch)?.def, FeatureDef::SpatialSketch(_)) {
            return None;
        }
        let name = self.name(sketch);
        Some(
            spatial_output(self.source, self.result, sketch)
                .and_then(|output| output.entity_curve(entity))
                .ok_or_else(|| format!("{name} has no {entity}")),
        )
    }
}

/// The design's Curve Through Points `uid` as it made it (mitcad#5436):
/// None when it failed or a point or support cannot be read again.
fn curve_read<K: Kernel>(
    r: &mut ReadResolver<'_, K>,
    def: &CurveThroughPointsDef,
    uid: FeatureUid,
) -> Option<CurveRead> {
    let made = result_of(r.source, r.result, uid).is_some_and(|result| {
        result.status.is_ok()
            && result
                .output
                .as_ref()
                .is_some_and(|o| o.extras.curve.is_some())
    });
    if !made {
        return None;
    }
    let mut points = Vec::with_capacity(def.points.len());
    for point in &def.points {
        let at = geom_ref::resolve_point(r, &point.at).ok()?;
        let radius = match point.radius {
            Some(id) => Some(r.source.parameters.value(id)?),
            None => None,
        };
        points.push((at, radius));
    }
    let mut ends = [None, None];
    for (i, end) in [&def.start, &def.end].into_iter().enumerate() {
        let Some(end) = end else {
            continue;
        };
        let at = if i == 0 {
            points.first()?.0
        } else {
            points.last()?.0
        };
        let support = geom_ref::resolve_face_point(r, &end.support, at).ok()?;
        ends[i] = Some((end.condition, support.point, support.normal));
    }
    Some(CurveRead {
        form: def.form,
        points,
        ends,
    })
}

impl<K: Kernel> Document<K> {
    /// The design `source` (read from `path`) as a design without bodies
    /// to link whole (mitcad#3537), read as its one component `top` when
    /// given: None when it has bodies (or features that make them) or
    /// nothing to link, which the usual readers then say.
    pub(super) fn bodyless_read(
        &self,
        source: &DocState,
        path: &str,
        top: Option<&LinkTop>,
    ) -> Result<Option<ReferenceRead>, ModelError> {
        if !bodyless(source) {
            return Ok(None);
        }
        self.reference_read(source, path, top, true)
    }

    /// The design `source` (read from `path`, the images of its
    /// appearances through `origin`) with bodies that shows sketches or
    /// construction geometry, to link whole with them (mitcad#3800), read
    /// as its one component `top` when given: its sketches and
    /// construction geometry, its bodies and what the design gives them.
    /// None when it does not come in flat, shows none or has none to link:
    /// its bodies are linked as before.
    pub(super) fn mixed_read(
        &self,
        source: &DocState,
        path: &str,
        top: Option<&LinkTop>,
        origin: &super::copy::CopySource<'_>,
    ) -> Result<Option<MixedRead>, ModelError> {
        if !flat(source, top) || !shows_references(source) {
            return Ok(None);
        }
        let read = self
            .reference_read(source, path, top, false)?
            .unwrap_or_default();
        if read.items.is_empty() {
            return Ok(None);
        }
        let (bodies, looks) = self.reference_bodies(source, path, top, origin)?;
        Ok(Some(MixedRead {
            read,
            bodies,
            looks,
        }))
    }

    /// The plain link `link` (the whole design's bodies only) of a design
    /// that now, read again as `source` (its appearances' images through
    /// `origin`), shows sketches or construction geometry and comes in
    /// flat (mitcad#3874): read whole with them as [`Self::mixed_read`]
    /// reads a fresh insert, as its one component when the link was made
    /// as that (mitcad#2429) and the design keeps that shape. None for a
    /// link that is not plain (chosen parts, an envelope, a board, linked
    /// with its components or options, already with its sketches) and for
    /// a design that still shows none: it is read as before.
    pub(super) fn plain_link_mixed_read(
        &self,
        link: &ExternalLink,
        source: &DocState,
        origin: &super::copy::CopySource<'_>,
    ) -> Result<Option<MixedRead>, ModelError> {
        let Some(top) = plain_link_top(link, source) else {
            return Ok(None);
        };
        // A design that lost all its bodies comes with its sketches and
        // construction geometry alone, as a fresh insert links it
        // (mitcad#3537).
        self.mixed_read(source, &link.path, top.as_ref(), origin)
    }

    /// The sketches and construction geometry of a design file linked
    /// with options (a derived part, mitcad#4271), read in its options
    /// `configured` (the design in its row and values), the file at
    /// `path`. A link that brings none yet (`have` None) takes them when
    /// the design comes in flat and shows one, as linked whole
    /// (mitcad#3800); one that brings some (`have`) reads all of them
    /// again. None: the link brings none.
    pub(super) fn options_reference_read(
        &self,
        configured: &DocState,
        path: &str,
        have: Option<&LinkReferences>,
    ) -> Result<Option<ReferenceRead>, ModelError> {
        if have.is_none() && (!flat(configured, None) || !shows_references(configured)) {
            return Ok(None);
        }
        let mut read = self
            .reference_read(configured, path, None, false)?
            .unwrap_or_default();
        // The derived part gives the component its mount frames.
        read.mounts.clear();
        if have.is_none() && read.items.is_empty() {
            return Ok(None);
        }
        Ok(Some(read))
    }

    /// [`Self::options_reference_read`] planned against the linked
    /// component `component` of `state` (mitcad#4271): what reading the
    /// sketches and construction geometry of its design again in its
    /// options `configured` does to it, with a line for each of them a
    /// feature of this design uses that the design no longer has. None
    /// when the link brings none.
    pub(super) fn options_reference_update(
        &self,
        state: &DocState,
        component: ComponentUid,
        configured: &DocState,
    ) -> Result<Option<(ReferenceUpdate, Vec<String>)>, ModelError> {
        let Some(link) = state
            .assembly
            .component(component)
            .and_then(|c| c.link.as_ref())
        else {
            return Ok(None);
        };
        let have = link.references.as_ref();
        let Some(read) = self.options_reference_read(configured, &link.path, have)? else {
            return Ok(None);
        };
        let have = have.cloned().unwrap_or_default();
        Ok(Some(
            state.plan_reference_update(component, &have, read, &link.path),
        ))
    }

    /// The shown bodies of a design linked with its sketches and
    /// construction geometry, in the coordinates they are read in (its one
    /// component's when `top` is given), each recording where it comes
    /// from (mitcad#3643), with what the design gives each. What of that
    /// lies in the body's coordinates, its threads, the direction it is
    /// printed in and its grain direction (mitcad#7659), is moved with it
    /// (mitcad#7255).
    fn reference_bodies(
        &self,
        source: &DocState,
        path: &str,
        top: Option<&LinkTop>,
        origin: &super::copy::CopySource<'_>,
    ) -> Result<(Vec<BaseBody>, Vec<super::linked_looks::SourceLook>), ModelError> {
        let shapes = self.design_shapes_chosen(source, path, Some(origin), None)?;
        let mut bodies = shapes.bodies;
        let mut sources = shapes.sources;
        let mut looks = shapes.looks;
        // In the one component's coordinates, as the rest.
        if let Some(top) = top {
            let inverse = read_frame(Some(top));
            for source in sources.iter_mut().flatten() {
                if let Some(threads) = source.threads.as_mut() {
                    threads.place(&inverse);
                }
                if let Some(made_at) = source.made_at.as_mut() {
                    *made_at = inverse.after(made_at);
                }
            }
            for look in &mut looks {
                look.turn(&inverse);
            }
            for body in &mut bodies {
                body.shape = self
                    .kernel
                    .transform_shape(&body.shape, &inverse, None)
                    .map_err(|e| invalid(format!("{path}: {e}")))?;
            }
        }
        let mut bodies = self.base_bodies(&bodies)?;
        super::linked_faces::give_sources(&mut bodies, sources);
        super::wing_structures::mark_wings(&mut bodies, shapes.wings);
        Ok((bodies, looks))
    }

    /// The sketches and construction geometry of the design `source`, one
    /// evaluation (a cancel stops it). With `only_bodyless`, None when the
    /// evaluation leaves a body shown.
    pub(super) fn reference_read(
        &self,
        source: &DocState,
        path: &str,
        top: Option<&LinkTop>,
        only_bodyless: bool,
    ) -> Result<Option<ReferenceRead>, ModelError> {
        let kernel = &self.kernel;
        let result = self.recompute_linked(source, path)?;
        let shown = |body: &BodyUid| source.body_attributes.get(body).is_none_or(|b| b.visible);
        if only_bodyless && result.owners.keys().any(shown) {
            return Ok(None);
        }
        let frame = read_frame(top);
        let a = &source.assembly;
        let placement = |o: OccurrenceUid| {
            result
                .placements
                .get(&o)
                .copied()
                .or_else(|| a.occurrence(o).map(|o| o.transform))
                .unwrap_or(Transform::IDENTITY)
        };
        // Each component's shown places: the occurrences from the root and
        // the transform into the root's coordinates.
        let mut places: HashMap<ComponentUid, Vec<(Vec<OccurrenceUid>, Transform)>> =
            HashMap::new();
        let mut items = Vec::new();
        let used = source.used_sketches();
        let active = &source.features[..source.marker.min(source.features.len())];
        let mut resolver = ReadResolver {
            kernel,
            source,
            result: &result,
        };
        for f in active
            .iter()
            .filter(|f| !f.suppressed && is_reference(&f.def))
        {
            // A Curve Through Points read once, placed at each occurrence.
            let curve = match &f.def {
                FeatureDef::CurveThroughPoints(def) => {
                    match curve_read(&mut resolver, def, f.uid) {
                        Some(read) => Some(read),
                        None => continue,
                    }
                }
                _ => None,
            };
            let at = places.entry(f.component).or_insert_with(|| {
                a.paths_to(f.component)
                    .into_iter()
                    .filter(|path| {
                        path.iter()
                            .all(|o| a.occurrence(*o).is_some_and(|o| o.visible))
                    })
                    .map(|path| {
                        let mut t = Transform::IDENTITY;
                        for o in &path {
                            t = t.after(&placement(*o));
                        }
                        (path, t)
                    })
                    .collect()
            });
            for (path, t) in at.iter() {
                let place = frame.after(t);
                // Read as the one component: its own path is the empty one.
                let occurrences = match top {
                    Some(top) if path.first() == Some(&top.occurrence) => path[1..].to_vec(),
                    _ => path.clone(),
                };
                let def = match &f.def {
                    FeatureDef::Sketch(sketch) => match result.sketches.get(&f.uid) {
                        Some(output) => {
                            FeatureDef::Sketch(linked_sketch(sketch, &output.value, &place))
                        }
                        None => continue,
                    },
                    FeatureDef::SpatialSketch(sketch) => {
                        match spatial_output(source, &result, f.uid)
                            .and_then(|output| linked_spatial(sketch, output, &place))
                        {
                            Some(def) => FeatureDef::SpatialSketch(def),
                            None => continue,
                        }
                    }
                    FeatureDef::CurveThroughPoints(_) => match &curve {
                        Some(read) => FeatureDef::CurveThroughPoints(read.linked(&place)),
                        None => continue,
                    },
                    _ => match result.datums.get(&f.uid) {
                        Some(datum) => linked_datum(&datum.value, &place),
                        None => continue,
                    },
                };
                let dimensions = match &f.def {
                    FeatureDef::Sketch(sketch) => {
                        super::link_parameter_names::source_dimensions(source, sketch)
                    }
                    _ => Vec::new(),
                };
                items.push(ReadReference {
                    occurrences,
                    source: f.uid,
                    name: f.name.clone(),
                    def,
                    visible: linked_bulb(source, f, &used),
                    dimensions,
                });
            }
        }
        if items.is_empty() && only_bodyless {
            return Err(invalid(format!(
                "{path} has no bodies, sketches or construction geometry to link"
            )));
        }
        let mut mounts = super::mounts::evaluated_mounts(source, &result);
        super::mounts::measure_feet(kernel, source, &result, &mut mounts);
        if let Some(top) = top {
            mounts = super::link_tree::mounts_in_top(top, mounts);
        }
        Ok(Some(ReferenceRead {
            top: top.is_some(),
            items,
            mounts,
        }))
    }

    /// A linked design without bodies read again (part of
    /// `read_linked_design`): its bodies if it has gained some, its mount
    /// frames, its sketches and construction geometry, and its purchased
    /// items.
    pub(super) fn reference_reread(
        &self,
        source: &DocState,
        link: &ExternalLink,
        references: &LinkReferences,
        origin: &super::copy::CopySource<'_>,
    ) -> Result<RereadLink, ModelError> {
        // Read as its one component again while the design keeps that
        // shape (mitcad#2429).
        let top = if references.top {
            super::link_tree::single_component(source)
        } else {
            None
        };
        let read = self
            .reference_read(source, &link.path, top.as_ref(), false)?
            .unwrap_or_default();
        let (bodies, looks) = self.reference_bodies(source, &link.path, top.as_ref(), origin)?;
        Ok(RereadLink {
            bodies,
            looks,
            read,
            given: source.whole_facts(),
        })
    }
}

/// [`Document::mixed_read`]'s answer.
pub(super) struct MixedRead {
    pub read: ReferenceRead,
    pub bodies: Vec<BaseBody>,
    pub looks: Vec<super::linked_looks::SourceLook>,
}

/// [`Document::reference_reread`]'s answer.
pub(super) struct RereadLink {
    pub bodies: Vec<crate::features::BaseBody>,
    pub looks: Vec<super::linked_looks::SourceLook>,
    pub read: ReferenceRead,
    pub given: super::given_facts::GivenFacts,
}

impl DocState {
    /// Puts the sketches and construction geometry of a linked design
    /// without bodies into its new linked component `component`, after its
    /// base feature (part of Insert Component, mitcad#3537).
    pub(super) fn add_link_references(
        &mut self,
        component: ComponentUid,
        read: ReferenceRead,
    ) -> Result<LinkReferences, ModelError> {
        let mut items = Vec::with_capacity(read.items.len());
        for (at, item) in (self.marker..).zip(read.items) {
            items.push(self.insert_reference(component, at, item)?);
        }
        Ok(LinkReferences {
            top: read.top,
            items,
            parameters: false,
        })
    }

    /// One feature of a linked design without bodies placed at `at`.
    fn insert_reference(
        &mut self,
        component: ComponentUid,
        at: usize,
        item: ReadReference,
    ) -> Result<LinkedReference, ModelError> {
        let uid = self.new_uid();
        // Its values (a curve's corner radii) become its own parameters.
        let (def, _, _) = self.resolve(&item.def, uid, &item.name, None)?;
        let entry = FeatureEntry {
            uid,
            name: item.name,
            suppressed: false,
            component,
            def,
        };
        let at = at.min(self.features.len());
        self.check_feature(at, &entry)
            .map_err(ModelError::Invalid)?;
        self.features.insert(at, Arc::new(entry));
        if at <= self.marker {
            self.marker += 1;
        }
        match item.visible {
            Some(shown) => self.feature_visibility.insert(uid, shown),
            None => self.feature_visibility.remove(&uid),
        };
        Ok(LinkedReference {
            occurrences: item.occurrences,
            source: item.source,
            feature: uid,
            gone: false,
            dimensions: item.dimensions,
        })
    }

    /// Whether the base feature of the linked design `link` holds bodies
    /// (mitcad#3874: one linked with its sketches and construction geometry
    /// that has bodies too, whose lines name them).
    pub(super) fn link_holds_bodies(&self, link: &ExternalLink) -> bool {
        matches!(
            self.entry(link.feature).map(|e| &e.def),
            Some(FeatureDef::Base(base)) if !base.bodies.is_empty()
        )
    }

    /// The features of this design outside `component` refer to.
    fn used_from_outside(&self, component: ComponentUid) -> BTreeSet<FeatureUid> {
        self.features
            .iter()
            .filter(|f| f.component != component)
            .flat_map(|f| f.def.info().references().features)
            .collect()
    }

    /// What reading the linked design without bodies of `component` again
    /// does (mitcad#3537), with a line for each feature of it that keeps
    /// geometry the design no longer has because a feature of this design
    /// uses it. `name` is the component's, `path` the link's.
    pub(super) fn plan_reference_update(
        &self,
        component: ComponentUid,
        references: &LinkReferences,
        read: ReferenceRead,
        path: &str,
    ) -> (ReferenceUpdate, Vec<String>) {
        let name = self.assembly.name(component);
        let used = self.used_from_outside(component);
        let mut fresh: Vec<Option<ReadReference>> = read.items.into_iter().map(Some).collect();
        let index: BTreeMap<(Vec<OccurrenceUid>, FeatureUid), usize> = fresh
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                let item = item.as_ref()?;
                Some(((item.occurrences.clone(), item.source), i))
            })
            .collect();
        let mut update = ReferenceUpdate {
            top: read.top,
            ..ReferenceUpdate::default()
        };
        let mut lines = Vec::new();
        for reference in &references.items {
            // A feature this design no longer has comes in again as new.
            let Some(entry) = self.entry(reference.feature) else {
                continue;
            };
            let key = (reference.occurrences.clone(), reference.source);
            let found = index.get(&key).and_then(|i| fresh[*i].take());
            let uses = used.contains(&reference.feature);
            match found {
                Some(mut item) => {
                    // A sketch or a 3D sketch (mitcad#5436) keeps the
                    // curves and points it lost while a feature of this
                    // design uses it.
                    let lost = match (&mut item.def, &entry.def) {
                        (FeatureDef::Sketch(new), FeatureDef::Sketch(old)) if uses => {
                            keep_lost_entities(old, new)
                        }
                        (FeatureDef::SpatialSketch(new), FeatureDef::SpatialSketch(old))
                            if uses =>
                        {
                            keep_lost_spatial(old, new)
                        }
                        _ => false,
                    };
                    if lost {
                        lines.push(gone_line(&name, &item.name, path));
                    }
                    // Its dimensions' names as the design has them now,
                    // also after a rename alone (mitcad#5756).
                    update.kept.push((
                        LinkedReference {
                            gone: lost,
                            dimensions: item.dimensions.clone(),
                            ..reference.clone()
                        },
                        Some(item),
                    ));
                }
                None if uses => {
                    lines.push(gone_line(&name, &entry.name, path));
                    // Gone from the design: no dimension of it names a
                    // parameter any more (mitcad#5756).
                    update.kept.push((
                        LinkedReference {
                            gone: true,
                            dimensions: Vec::new(),
                            ..reference.clone()
                        },
                        None,
                    ));
                }
                None => {
                    update.removed.insert(reference.feature);
                }
            }
        }
        update.added = fresh.into_iter().flatten().collect();
        (update, lines)
    }

    /// Puts a planned update into the linked component `component`
    /// (part of `apply_link_updates`).
    pub(super) fn apply_reference_update(
        &mut self,
        component: ComponentUid,
        update: ReferenceUpdate,
    ) -> Result<(), ModelError> {
        let mut items = Vec::with_capacity(update.kept.len() + update.added.len());
        for (reference, item) in update.kept {
            if let Some(item) = item {
                let position = self.require(reference.feature)?;
                let mut entry = (*self.features[position]).clone();
                // Its values set in the parameters it owns (a curve's
                // corner radii, mitcad#5436); those it no longer has go.
                let owned = owns_values(&entry.def);
                let (def, _, _) =
                    self.resolve(&item.def, reference.feature, &item.name, Some(&entry.def))?;
                entry.name = item.name;
                entry.def = def;
                self.features[position] = Arc::new(entry);
                if owned {
                    self.release_params(reference.feature);
                }
                match item.visible {
                    Some(shown) => self.feature_visibility.insert(reference.feature, shown),
                    None => self.feature_visibility.remove(&reference.feature),
                };
            }
            items.push(reference);
        }
        if !update.removed.is_empty() {
            self.remove_features(&update.removed);
        }
        // After the component's last feature, before what came after it.
        let first = self
            .features
            .iter()
            .rposition(|f| f.component == component)
            .map_or(self.marker, |p| p + 1);
        for (at, item) in (first..).zip(update.added) {
            items.push(self.insert_reference(component, at, item)?);
        }
        if let Some(link) = self
            .assembly
            .component_mut(component)
            .and_then(|c| c.link.as_mut())
        {
            let parameters = link.references.as_ref().is_some_and(|r| r.parameters);
            link.references = Some(LinkReferences {
                top: update.top,
                items,
                parameters,
            });
        }
        Ok(())
    }

    /// The lines for the features of the linked design without bodies of
    /// `component` that keep geometry the design no longer has (an
    /// unchanged file read when the design opens or links are updated).
    pub(super) fn gone_reference_lines(
        &self,
        component: ComponentUid,
        link: &ExternalLink,
    ) -> Vec<String> {
        let Some(references) = &link.references else {
            return Vec::new();
        };
        let name = self.assembly.name(component);
        references
            .items
            .iter()
            .filter(|r| r.gone)
            .filter_map(|r| self.entry(r.feature))
            .map(|entry| gone_line(&name, &entry.name, &link.path))
            .collect()
    }
}

/// The line for a feature `feature` of the linked component `name` that
/// keeps geometry the design at `path` no longer has.
fn gone_line(name: &str, feature: &str, path: &str) -> String {
    format!(
        "{name}: {feature} is not in {path} as this design uses it; it keeps its last geometry \
         until the features that use it are given other geometry"
    )
}

/// Whether a linked feature's definition holds parameters of its own (a
/// linked Curve Through Points' corner radii, mitcad#5436).
fn owns_values(def: &FeatureDef) -> bool {
    matches!(def, FeatureDef::CurveThroughPoints(curve)
        if curve.points.iter().any(|p| p.radius.is_some()))
}

/// Adds to the 3D sketch `new` the points and curves of `old` that it no
/// longer has, each curve only with the points it runs through
/// (mitcad#5436); true when any was lost.
fn keep_lost_spatial<P, Q>(old: &SpatialSketchDef<P>, new: &mut SpatialSketchDef<Q>) -> bool {
    let points: BTreeSet<EntityUid> = new.points.iter().map(|p| p.id).collect();
    let curves: BTreeSet<EntityUid> = new.curves.iter().map(|c| c.id).collect();
    let lost_points: Vec<_> = old
        .points
        .iter()
        .filter(|p| !points.contains(&p.id))
        .cloned()
        .collect();
    let lost_curves: Vec<_> = old
        .curves
        .iter()
        .filter(|c| !curves.contains(&c.id))
        .cloned()
        .collect();
    if lost_points.is_empty() && lost_curves.is_empty() {
        return false;
    }
    new.points.extend(lost_points);
    let have: BTreeSet<EntityUid> = new.points.iter().map(|p| p.id).collect();
    for curve in lost_curves {
        if curve.points().iter().all(|p| have.contains(p)) {
            new.curves.push(curve);
        }
    }
    true
}

/// Adds to the sketch `new` the curves and points of `old` that it no
/// longer has, each curve only with the points it is on; true when any
/// was lost.
fn keep_lost_entities<P, Q>(old: &SketchDef<P>, new: &mut SketchDef<Q>) -> bool {
    let ids: BTreeSet<EntityUid> = new.entities.iter().map(|e| e.id).collect();
    let lost: Vec<_> = old
        .entities
        .iter()
        .filter(|e| !ids.contains(&e.id))
        .cloned()
        .collect();
    if lost.is_empty() {
        return false;
    }
    let point = |id: EntityUid, entities: &[crate::sketch::Entity]| {
        entities
            .iter()
            .any(|e| e.id == id && matches!(e.kind, crate::sketch::EntityKind::Point { .. }))
    };
    let (points, curves): (Vec<_>, Vec<_>) = lost
        .into_iter()
        .partition(|e| matches!(e.kind, crate::sketch::EntityKind::Point { .. }));
    new.entities.extend(points);
    for curve in curves {
        if curve.kind.points().iter().all(|p| point(*p, &new.entities)) {
            new.entities.push(curve);
        }
    }
    true
}

/// The record of a linked design without bodies in a copy of its design
/// (Save as a design file, `save_component.rs`): its features as copied.
pub(super) fn copied(
    references: &LinkReferences,
    features: &HashMap<FeatureUid, FeatureUid>,
) -> LinkReferences {
    LinkReferences {
        top: references.top,
        items: references
            .items
            .iter()
            .map(|r| LinkedReference {
                feature: features.get(&r.feature).copied().unwrap_or(r.feature),
                ..r.clone()
            })
            .collect(),
        parameters: references.parameters,
    }
}
