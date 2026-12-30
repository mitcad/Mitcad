// SPDX-License-Identifier: MIT
//! Translation-only patterns driven by persistent point references (mitcad#197).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::marker::PhantomData;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::FeatureEntry;
use super::geom_ref::{GeomRef, Resolver, Want, resolve_axis, resolve_point};
use super::mapping::map_params;
use super::pattern::{Combine, ComputeOption, Element, PatternObjects, check_join, repeat};
use super::renamed::Cause;
use super::{
    ChangedBodies, CheckContext, Datum, EvalContext, Evaluate, FeatureDef, FeatureInfo,
    FeatureOutput, OccurrencePath, PlacementChange, RecomputeRole, References, SketchOutput,
    is_false,
};
use mitcad_vec3::sub;

use crate::assembly::{Assembly, inverse};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::transform::Transform;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PointReference {
    pub point: GeomRef,
    /// Absolute occurrence path of the point's coordinate frame. Omitted:
    /// the feature's component. An explicit empty path is the root frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PointPatternDef<P = ParamId> {
    pub objects: PatternObjects,
    pub targets: Vec<PointReference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<PointReference>,
    /// Absolute path of this feature's component in the displayed assembly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<OccurrencePath>,
    #[serde(default)]
    pub compute: ComputeOption,
    /// Joins each copy of a body to its original where they touch, as a
    /// rectangular pattern's `combine` (mitcad#5483); bodies and patterns
    /// of bodies only.
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine: bool,
    /// With `combine`: a copy joins every body of the pattern it touches,
    /// as a rectangular pattern's `combine_any` (mitcad#5483).
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine_any: bool,
    /// Of components (mitcad#3657): the copies released from it, ordinary
    /// occurrences now, which it no longer makes, by their sources and
    /// targets ([`super::component_pattern::ReleasedCopy`]). An edit that
    /// leaves it out keeps it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub released: Vec<super::component_pattern::ReleasedCopy>,
    #[serde(skip)]
    pub marker: PhantomData<P>,
}

/// A key of a [`PointMap`] with its value.
type PointEntry<'a, V> = (&'a [OccurrenceUid], &'a PointReference, V);

/// Values by a source occurrence path and a target point (mitcad#3760):
/// the copies a Pattern at Points placed, or the targets and copies an
/// edit has seen, found in one step each instead of a search of the
/// whole list per target. A point reference has no hash of its own (it
/// may hold coordinates), so the map hashes [`hash_point`], which equal
/// references share, and tells apart the references of one hash by their
/// equality. The first value of a key is kept, as a search of a list in
/// its order finds.
pub(crate) struct PointMap<'a, V> {
    by_hash: HashMap<u64, Vec<PointEntry<'a, V>>>,
}

impl<V> Default for PointMap<'_, V> {
    fn default() -> Self {
        Self {
            by_hash: HashMap::new(),
        }
    }
}

impl<'a, V> PointMap<'a, V> {
    /// Keeps `value` for `source` and `target` unless the key has one
    /// already; whether it was new.
    pub(crate) fn insert(
        &mut self,
        source: &'a [OccurrenceUid],
        target: &'a PointReference,
        value: V,
    ) -> bool {
        let bucket = self
            .by_hash
            .entry(point_key_hash(source, target))
            .or_default();
        if bucket.iter().any(|(s, t, _)| *s == source && *t == target) {
            return false;
        }
        bucket.push((source, target, value));
        true
    }

    /// The value kept for `source` and `target`, if any.
    pub(crate) fn get(&self, source: &[OccurrenceUid], target: &PointReference) -> Option<&V> {
        self.by_hash
            .get(&point_key_hash(source, target))?
            .iter()
            .find(|(s, t, _)| *s == source && *t == target)
            .map(|(_, _, value)| value)
    }
}

fn point_key_hash(source: &[OccurrenceUid], target: &PointReference) -> u64 {
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    hash_point(target, &mut hasher);
    hasher.finish()
}

/// Feeds a point reference to `hasher` so that equal references hash
/// alike (mitcad#3760): every field the equality compares, a coordinate
/// by its bits with -0 as 0 (equal to it).
fn hash_point<H: Hasher>(reference: &PointReference, hasher: &mut H) {
    fn numbers<H: Hasher>(values: &[f64], hasher: &mut H) {
        for v in values {
            (if *v == 0.0 { 0 } else { v.to_bits() }).hash(hasher);
        }
    }
    match &reference.point {
        GeomRef::Origin(origin) => {
            0u8.hash(hasher);
            origin.hash(hasher);
        }
        GeomRef::Datum(uid) => {
            1u8.hash(hasher);
            uid.hash(hasher);
        }
        GeomRef::Face { body, face } => {
            2u8.hash(hasher);
            body.hash(hasher);
            face.hash(hasher);
        }
        GeomRef::Edge { body, edge } => {
            3u8.hash(hasher);
            body.hash(hasher);
            edge.hash(hasher);
        }
        GeomRef::Vertex { body, vertex } => {
            4u8.hash(hasher);
            body.hash(hasher);
            vertex.hash(hasher);
        }
        GeomRef::Body(body) => {
            5u8.hash(hasher);
            body.hash(hasher);
        }
        GeomRef::SketchCurves { sketch, curves } => {
            6u8.hash(hasher);
            sketch.hash(hasher);
            curves.hash(hasher);
        }
        GeomRef::SketchPoint { sketch, point } => {
            7u8.hash(hasher);
            sketch.hash(hasher);
            point.hash(hasher);
        }
        GeomRef::FixedPlane {
            origin,
            normal,
            x_axis,
        } => {
            8u8.hash(hasher);
            numbers(origin, hasher);
            numbers(normal, hasher);
            x_axis.is_some().hash(hasher);
            if let Some(x_axis) = x_axis {
                numbers(x_axis, hasher);
            }
        }
        GeomRef::FixedAxis { origin, direction } => {
            9u8.hash(hasher);
            numbers(origin, hasher);
            numbers(direction, hasher);
        }
        GeomRef::FixedPoint(p) => {
            10u8.hash(hasher);
            numbers(p, hasher);
        }
        GeomRef::Mount { feature, name } => {
            11u8.hash(hasher);
            feature.hash(hasher);
            name.hash(hasher);
        }
        GeomRef::FeatureCurve(feature) => {
            12u8.hash(hasher);
            feature.hash(hasher);
        }
    }
    reference
        .occurrence
        .as_ref()
        .map(|path| path.0.as_slice())
        .hash(hasher);
}

/// Preview metadata. The point is in feature coordinates; world is in
/// the selected context occurrence. Bounds include all selected sources.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatternAnchor {
    pub point: [f64; 3],
    pub world: [f64; 3],
    pub mode: String,
    pub policy: String,
}

/// Definition-state ownership and stable identity of a generated occurrence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternInstance {
    pub feature: FeatureUid,
    pub source: OccurrencePath,
    /// A Pattern at Points' copy: the target point it stands at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<PointReference>,
    /// A Rectangular, Circular or Path Pattern's or a Mirror's copy
    /// (mitcad#3111): its steps along the directions, or along those of
    /// the pattern it follows ([`super::component_pattern::Step`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<super::component_pattern::Step>,
}

impl<P> PointPatternDef<P> {
    pub const TYPE: &'static str = "pattern_at_points";
    pub const BASE_NAME: &'static str = "PatternAtPoints";

    map_params! {
        PointPatternDef {
            objects: clone,
            targets: clone,
            anchor: clone,
            context: clone,
            compute: copy,
            combine: copy,
            combine_any: copy,
            released: clone,
            marker: phantom,
        }
    }

    pub(crate) fn paths(&self) -> Vec<&OccurrencePath> {
        let mut paths: Vec<_> = self
            .targets
            .iter()
            .chain(self.anchor.iter())
            .filter_map(|p| p.occurrence.as_ref())
            .collect();
        paths.extend(self.context.iter());
        if let PatternObjects::Components { occurrences } = &self.objects {
            paths.extend(occurrences);
        }
        paths
    }

    /// [`PointPatternDef::paths`], to change (mitcad#2466: they follow
    /// parts that go one level down).
    pub(crate) fn paths_mut(&mut self) -> Vec<&mut OccurrencePath> {
        let mut paths: Vec<_> = self
            .targets
            .iter_mut()
            .chain(self.anchor.iter_mut())
            .filter_map(|p| p.occurrence.as_mut())
            .collect();
        paths.extend(self.context.iter_mut());
        if let PatternObjects::Components { occurrences } = &mut self.objects {
            paths.extend(occurrences.iter_mut());
        }
        // The keys of the copies it released follow the sources and targets
        // (mitcad#3657).
        for released in &mut self.released {
            paths.push(&mut released.source);
            paths.extend(
                released
                    .target
                    .iter_mut()
                    .filter_map(|t| t.occurrence.as_mut()),
            );
        }
        paths
    }

    pub(crate) fn context_path(
        &self,
        assembly: &Assembly,
        component: ComponentUid,
    ) -> Result<OccurrencePath, String> {
        let path = match &self.context {
            Some(path) => path.clone(),
            None => OccurrencePath(crate::links::first_path(assembly, component, None)?),
        };
        if crate::joints::path_component(assembly, ComponentUid::ROOT, &path.0)? != component {
            return Err("pattern context must place the feature's component".to_owned());
        }
        Ok(path)
    }

    pub(crate) fn check_components(
        &self,
        assembly: &Assembly,
        features: &[Arc<FeatureEntry>],
        entry: &FeatureEntry,
    ) -> Result<(), String> {
        if let Some(path) = &self.context
            && let Ok(component) =
                crate::joints::path_component(assembly, ComponentUid::ROOT, &path.0)
            && component != entry.component
        {
            return Err("pattern context must place the feature's component".to_owned());
        }
        for path in self.paths() {
            for uid in &path.0 {
                if let Some(instance) = assembly.occurrence(*uid).and_then(|o| o.pattern.as_ref()) {
                    // Generated occurrence dependencies cannot be represented solely by
                    // a body UID. Require their producing feature to precede this one.
                    let before = features
                        .iter()
                        .take_while(|f| f.uid != entry.uid)
                        .any(|f| f.uid == instance.feature);
                    if instance.feature == entry.uid || !before {
                        return Err("a pattern cannot depend on its own or a later copy".to_owned());
                    }
                }
            }
        }
        for point in self.targets.iter().chain(self.anchor.iter()) {
            let component = match &point.occurrence {
                Some(p) => {
                    match crate::joints::path_component(assembly, ComponentUid::ROOT, &p.0) {
                        Ok(component) => component,
                        // Missing paths survive save/reopen and fail during recompute.
                        Err(_) => continue,
                    }
                }
                None => entry.component,
            };
            let mut refs = References::default();
            point.point.add_to(&mut refs);
            for uid in refs.features {
                if let Some(other) = features.iter().find(|f| f.uid == uid)
                    && crate::joints::placed_geometry(&other.def)
                    && other.component != component
                {
                    return Err(format!(
                        "{} is not in the point's occurrence component",
                        other.name
                    ));
                }
            }
        }
        let mut refs = References::default();
        self.objects.add_references(&mut refs);
        for uid in refs.features {
            if let Some(other) = features.iter().find(|f| f.uid == uid)
                && other.component != entry.component
            {
                return Err(format!("{} is not in the pattern's component", other.name));
            }
        }
        if let PatternObjects::Components { occurrences } = &self.objects {
            for path in occurrences {
                let Ok(component) =
                    crate::joints::path_component(assembly, ComponentUid::ROOT, &path.0)
                else {
                    continue;
                };
                // The same refusal and message as the other patterns of
                // components (component_pattern.rs, mitcad#5528).
                if component.is_root() || assembly.contains(component, entry.component) {
                    return Err(
                        "the picked component is the active component or contains it, so \
                         it cannot be copied into itself: choose Activate Component on its \
                         parent component (or the root), then run the command again"
                            .to_owned(),
                    );
                }
            }
        }
        Ok(())
    }
}

impl FeatureInfo for PointPatternDef {
    fn references(&self) -> References {
        let mut refs = References::default();
        self.objects.add_references(&mut refs);
        for point in self.targets.iter().chain(self.anchor.iter()) {
            point.point.add_to(&mut refs);
        }
        refs
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        match &self.objects {
            PatternObjects::Components { occurrences } => {
                if occurrences.is_empty() {
                    return Err("no components selected".to_owned());
                }
                for (i, path) in occurrences.iter().enumerate() {
                    if path.is_empty() || occurrences[..i].contains(path) {
                        return Err(
                            "component occurrences must be nonempty and distinct".to_owned()
                        );
                    }
                }
                // Copies of components are not joined (mitcad#5483), as
                // the other patterns' are not.
                super::component_pattern::check_options(
                    false,
                    self.combine || self.combine_any,
                    false,
                )?;
            }
            PatternObjects::Faces { .. } => {
                return Err("select bodies, features or components".to_owned());
            }
            _ => {
                self.objects.check(ctx)?;
                // Join (mitcad#5483), as a rectangular pattern's.
                check_join(ctx, &self.objects, self.combine, self.combine_any)?;
            }
        }
        if self.targets.is_empty() || self.targets.len() > 10_000 {
            return Err("select between 1 and 10000 target points".to_owned());
        }
        for (i, target) in self.targets.iter().enumerate() {
            target.point.check(ctx, Want::Point)?;
            // Two lost points are the same marker (mitcad#7089).
            if !target.point.is_marked() && self.targets[..i].contains(target) {
                return Err(format!("target point {} is listed more than once", i + 1));
            }
        }
        if let Some(anchor) = &self.anchor {
            anchor.point.check(ctx, Want::Point)?;
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        !matches!(self.objects, PatternObjects::Components { .. })
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::repeating(&self.objects, self.combine)
    }

    fn stored(&self) -> bool {
        // Copies of components are placed again: they depend on the assembly.
        self.objects.creates_bodies()
    }

    fn role(&self) -> RecomputeRole {
        RecomputeRole::Barrier
    }
}

/// Where the occurrence path (absolute, from the root) places its component
/// in the design at this point of the timeline. Also used by moves'
/// points and axes picked in occurrences (mitcad#699).
pub(crate) fn placement<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    path: &OccurrencePath,
) -> Result<Transform, String> {
    let mut result = Transform::IDENTITY;
    for uid in &path.0 {
        let placed = ctx.placement(*uid);
        if ctx
            .env
            .assembly
            .occurrence(*uid)
            .is_some_and(|o| o.pattern.is_some())
            && !ctx.env.placements.contains_key(uid)
        {
            return Err(format!(
                "pattern occurrence {uid} is unavailable at this timeline position"
            ));
        }
        result = result.after(&placed);
    }
    crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &path.0)?;
    Ok(result)
}

/// Resolves geometry of a component through an evaluation, in that
/// component's coordinates (also a box Envelope's picks, mitcad#7911).
pub(super) struct PointResolver<'a, 'b, K: Kernel> {
    pub(super) ctx: &'a mut EvalContext<'b, K>,
    pub(super) component: ComponentUid,
}
impl<K: Kernel> Resolver for PointResolver<'_, '_, K> {
    type Kernel = K;
    fn kernel(&self) -> &K {
        self.ctx.kernel
    }
    fn name(&self, uid: FeatureUid) -> String {
        self.ctx.feature_name(uid)
    }
    fn datum(&mut self, uid: FeatureUid) -> Result<Datum, String> {
        self.ctx.datum(uid)
    }
    fn joint_origin(&self, uid: FeatureUid) -> bool {
        self.ctx.is_joint_origin(uid)
    }
    fn shape(&mut self, body: BodyUid) -> Result<K::Shape, String> {
        self.ctx.body_in(self.component, body)
    }
    fn sketch(&mut self, uid: FeatureUid) -> Result<Arc<SketchOutput>, String> {
        self.ctx.sketch(uid)
    }
    fn renamed(&mut self, what: &str, stored: &str, found: &str, cause: Cause) {
        self.ctx.found_renamed(what, &stored, &found, cause);
    }
    fn sheets(&self) -> Option<&crate::sheet::SheetStates> {
        Some(self.ctx.env.sheets)
    }
    // A derived part's mount frame in the component (a Move/Copy frame
    // picked on it, mitcad#3432), in that component's coordinates.
    fn mount(&mut self, feature: FeatureUid, name: &str) -> Result<Transform, String> {
        self.ctx.mount(feature, name)
    }
    // A curve feature's curve as a frame's axis (mitcad#5478), in its
    // component's coordinates.
    fn feature_curve(
        &mut self,
        feature: FeatureUid,
    ) -> Result<Arc<Vec<crate::sweeps::PathCurve>>, String> {
        self.ctx.feature_curve_in(feature, self.component)
    }
    // A 3D sketch's points and curves (mitcad#1832), in its component's
    // coordinates as its planar sketches are.
    fn spatial_path(
        &mut self,
        path: &super::spatial_path::SpatialPath,
    ) -> Result<Vec<crate::sweeps::PathCurve>, String> {
        path.resolve(self.ctx)
    }
    fn spatial_entity(
        &mut self,
        sketch: FeatureUid,
        entity: crate::sketch::Ref,
    ) -> Option<Result<crate::kernel::Curve3, String>> {
        super::geom_ref::spatial_entity_in(self.ctx, sketch, entity)
    }
}

fn point<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    reference: &PointReference,
    from_world: &Transform,
) -> Result<[f64; 3], String> {
    let Some(path) = &reference.occurrence else {
        return resolve_point(ctx, &reference.point);
    };
    point_in(ctx, &reference.point, path, from_world)
}

/// A point of the component the occurrence path (absolute) ends in, where
/// that occurrence places it, moved by `from_world` (out of the design's
/// coordinates).
pub(crate) fn point_in<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    point: &GeomRef,
    path: &OccurrencePath,
    from_world: &Transform,
) -> Result<[f64; 3], String> {
    let component = crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &path.0)?;
    let transform = from_world.after(&placement(ctx, path)?);
    let p = resolve_point(&mut PointResolver { ctx, component }, point)?;
    Ok(transform.apply_point(p))
}

/// A move's point of the component the occurrence path (absolute) ends in
/// (mitcad#5474: a planar face its middle,
/// [`super::geom_ref::resolve_move_point`]), placed as [`point_in`] places
/// a point.
pub(crate) fn move_point_in<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    point: &GeomRef,
    path: &OccurrencePath,
    from_world: &Transform,
) -> Result<[f64; 3], String> {
    let component = crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &path.0)?;
    let transform = from_world.after(&placement(ctx, path)?);
    let p = super::geom_ref::resolve_move_point(&mut PointResolver { ctx, component }, point)?;
    Ok(transform.apply_point(p))
}

/// An axis of the component the occurrence path (absolute) ends in, as
/// [`point_in`] places a point.
pub(crate) fn axis_in<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    axis: &GeomRef,
    path: &OccurrencePath,
    from_world: &Transform,
) -> Result<crate::datum::DatumAxis, String> {
    let component = crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &path.0)?;
    let transform = from_world.after(&placement(ctx, path)?);
    let a = resolve_axis(&mut PointResolver { ctx, component }, axis)?;
    Ok(crate::datum::DatumAxis {
        origin: transform.apply_point(a.origin),
        direction: transform.apply_vector(a.direction),
    })
}

/// A plane with its frame (a coordinate system, a joint origin, a
/// construction or origin plane) of the component the occurrence path
/// (absolute) ends in, as [`point_in`] places a point (a Move/Copy frame,
/// mitcad#3432; a mirror of components' plane, mitcad#3111).
pub(crate) fn plane_in<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    plane: &GeomRef,
    path: &OccurrencePath,
    from_world: &Transform,
) -> Result<crate::datum::DatumPlane, String> {
    let component = crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &path.0)?;
    let transform = from_world.after(&placement(ctx, path)?);
    let p = super::geom_ref::resolve_plane(&mut PointResolver { ctx, component }, plane)?;
    Ok(crate::datum::DatumPlane {
        origin: transform.apply_point(p.origin),
        x_axis: transform.apply_vector(p.x_axis),
        y_axis: transform.apply_vector(p.y_axis),
    })
}

/// The direction a reference of the component the occurrence path
/// (absolute) ends in gives a frame's axis (a Move/Copy frame,
/// mitcad#3432; [`super::coordinate_system::direction`]): `origin`, the
/// frame's origin, and the direction in the coordinates `from_world` takes
/// the design into, as [`point_in`] places a point.
pub(crate) fn direction_in<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    reference: &GeomRef,
    path: &OccurrencePath,
    from_world: &Transform,
    origin: [f64; 3],
) -> Result<[f64; 3], String> {
    let component = crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &path.0)?;
    let transform = from_world.after(&placement(ctx, path)?);
    // The origin where the component has it: a straight edge points away
    // from it.
    let near = inverse(&transform).apply_point(origin);
    let d = super::coordinate_system::direction(
        &mut PointResolver { ctx, component },
        reference,
        near,
    )?;
    Ok(transform.apply_vector(d))
}

fn centre(points: &[[f64; 3]]) -> Result<[f64; 3], String> {
    let Some(first) = points.first() else {
        return Err("the sources have no usable anchor geometry".to_owned());
    };
    let mut min = *first;
    let mut max = *first;
    for p in points {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    Ok(std::array::from_fn(|k| (min[k] + max[k]) * 0.5))
}

impl PointPatternDef {
    fn automatic<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        from_world: &Transform,
    ) -> Result<([f64; 3], &'static str), String> {
        let mut points = Vec::new();
        if let PatternObjects::Components { occurrences } = &self.objects {
            for path in occurrences {
                points.push(
                    from_world
                        .after(&placement(ctx, path)?)
                        .apply_point([0.0; 3]),
                );
            }
            return Ok((centre(&points)?, "component_origins"));
        }
        if let PatternObjects::Features { features } = &self.objects {
            for uid in features {
                if let FeatureDef::Hole(hole) = &ctx.feature_entry(*uid)?.def {
                    points.extend(hole.positions(ctx)?.iter().map(|axis| axis.origin));
                }
            }
            if !points.is_empty() {
                return Ok((centre(&points)?, "hole_placements"));
            }
        }
        let mut shapes = Vec::new();
        match &self.objects {
            PatternObjects::Bodies { bodies } => {
                for body in bodies {
                    shapes.push(ctx.body(*body)?);
                }
            }
            PatternObjects::Features { features } => {
                for uid in features {
                    let entry = ctx.feature_entry(*uid)?;
                    let def = &entry.def;
                    if super::pattern::makes_surfaces(def) {
                        // A Patch's or Boundary Surface's bodies as it made
                        // them: it leaves no tool (mitcad#4557).
                        let made = super::pattern::made_surfaces(ctx, *uid)?;
                        shapes.extend(made.into_iter().map(|(_, shape)| shape));
                    } else if !super::dressup_copies::is_dressup(def) {
                        shapes.push(ctx.feature_tool(*uid)?);
                    }
                }
                // Threads alone (mitcad#733): the middles of the faces they
                // thread, on the bodies before them.
                let mut threads_alone = true;
                for uid in features {
                    threads_alone &= matches!(ctx.feature_entry(*uid)?.def, FeatureDef::Thread(_));
                }
                if threads_alone {
                    for uid in features {
                        let FeatureDef::Thread(thread) = &ctx.feature_entry(*uid)?.def else {
                            continue;
                        };
                        for face in &thread.faces {
                            let Some(shape) =
                                super::dressup_copies::input_shape(ctx, *uid, face.body)
                            else {
                                continue;
                            };
                            if let Ok(c) = ctx.kernel.face_cylinder(&shape, &face.face) {
                                points.push(std::array::from_fn(|i| {
                                    c.axis.origin[i] + c.length / 2.0 * c.axis.direction[i]
                                }));
                            }
                        }
                    }
                    if !points.is_empty() {
                        return Ok((centre(&points)?, "thread_faces"));
                    }
                }
                if shapes.is_empty() {
                    for uid in features {
                        for body in ctx.feature_changed_bodies(*uid)? {
                            shapes.push(ctx.body(body)?);
                        }
                    }
                }
            }
            _ => unreachable!("checked objects"),
        }
        for shape in shapes {
            if let Some(bounds) = ctx.kernel.bounding_box(&shape).map_err(|e| e.to_string())? {
                points.extend([bounds.min, bounds.max]);
            }
        }
        Ok((centre(&points)?, "source_bounds"))
    }
}

impl<K: Kernel> Evaluate<K> for PointPatternDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // Record even missing paths, so undo/restoration invalidates a cached
        // failure. A missing occurrence must never resolve to the origin.
        for path in self.paths() {
            for uid in &path.0 {
                ctx.placement(*uid);
            }
        }
        let context = self.context_path(ctx.env.assembly, ctx.component())?;
        let world = placement(ctx, &context)?;
        let local = inverse(&world);
        let (anchor, policy) = match &self.anchor {
            Some(reference) => (point(ctx, reference, &local)?, "selected_point"),
            None => self.automatic(ctx, &local)?,
        };
        let mut positions = vec![anchor];
        let mut elements = vec![Element {
            index: 0,
            transform: Transform::IDENTITY,
            cell: None,
        }];
        for (i, reference) in self.targets.iter().enumerate() {
            let p = point(ctx, reference, &local)?;
            if !p.iter().all(|x| x.is_finite()) {
                return Err("a target point is not finite".to_owned());
            }
            if positions
                .iter()
                .any(|q| sub(p, *q).iter().map(|x| x * x).sum::<f64>() < 1e-14)
            {
                return Err(format!(
                    "target {} coincides with the source anchor or another target",
                    i + 1
                ));
            }
            positions.push(p);
            elements.push(Element {
                index: (i + 1) as u32,
                transform: Transform::translation(sub(p, anchor)),
                cell: None,
            });
        }
        ctx.elements = elements.iter().map(|e| e.transform).collect();
        ctx.pattern_anchor = Some(PatternAnchor {
            point: anchor,
            world: world.apply_point(anchor),
            mode: if self.anchor.is_some() {
                "selected"
            } else {
                "automatic"
            }
            .to_owned(),
            policy: policy.to_owned(),
        });
        if let PatternObjects::Components { occurrences } = &self.objects {
            // The copies by their sources and targets: a search of every
            // occurrence per copy grew with the square of the copies
            // (mitcad#3760).
            let assembly = ctx.env.assembly;
            let copies = assembly.point_copies(ctx.uid);
            let mut placements = Vec::new();
            for source in occurrences {
                let original = local.after(&placement(ctx, source)?);
                for (target, element) in self.targets.iter().zip(&elements[1..]) {
                    // A copy released from it is an ordinary occurrence
                    // (mitcad#3657).
                    let key = PatternInstance {
                        feature: ctx.uid,
                        source: source.clone(),
                        target: Some(target.clone()),
                        step: None,
                    };
                    if super::component_pattern::is_released(&self.released, &key) {
                        continue;
                    }
                    let instance = copies
                        .get(&source.0, target)
                        .copied()
                        .ok_or_else(|| "pattern occurrence definition is missing".to_owned())?;
                    placements.push(PlacementChange::Set(
                        instance,
                        element.transform.after(&original),
                    ));
                }
            }
            return Ok(FeatureOutput {
                placements,
                ..FeatureOutput::default()
            });
        }
        repeat(
            ctx,
            &self.objects,
            self.compute,
            false,
            &elements[1..],
            Combine::of(self.combine, self.combine_any),
            None,
            &[],
        )
    }
}
