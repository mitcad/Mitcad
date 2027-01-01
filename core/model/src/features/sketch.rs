// SPDX-License-Identifier: MIT
//! Sketch: entities, constraints and dimensions on a plane (see
//! [`crate::sketch`] and `docs/architecture.md`). Evaluation finds the
//! plane's frame, follows linked projections, solves from the stored
//! positions with the dimension parameters' values and cuts the profile
//! regions, which extrudes and other profile features use by key.
//!
//! The definition itself is in the sketch crate below the model
//! (`mitcad_sketch::def`, mitcad#780), re-exported here; what needs the
//! document (the references, the checks against the timeline, the
//! evaluation) stays here.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub use mitcad_sketch::def::*;

use super::construction::datum_kind;
use super::cut_walls::CutWalls;
use super::geom_ref::GeomRef;
use super::renamed::{Again, Cause};
use super::{
    ChangedBodies, CheckContext, Evaluate, FeatureInfo, FeatureOutput, RecomputeRole, References,
};
use crate::datum::{DatumKind, DatumPlane};
use crate::ids::{BodyUid, EntityUid, FeatureUid, OccurrenceUid};
use crate::kernel::{Curve3, Kernel, KernelError};
use crate::links::OccurrenceLink;
use crate::parameters::{ParamId, Parameters};
use crate::profile::SketchFrame;
use crate::sketch::driven::DrivenUses;
use crate::sketch::solve::{SolveError, Solved};
use crate::sketch::{
    ConstraintUid, EntityIndex, OffsetPointAliases, Projection, ProjectionSource, Ref,
    SketchEntityRef, project,
};
use crate::topo::{CurveId, FaceName, TopoName};
use crate::transform::Transform;
use mitcad_model_base::developed::Development;

impl FeatureInfo for SketchDef {
    fn references(&self) -> References {
        let mut references = References::default();
        match &self.plane {
            SketchPlane::Face { face, body, .. } | SketchPlane::Developed { face, body, .. } => {
                references.features.extend(face.features());
                if let Some(body) = body {
                    references.body(*body);
                }
            }
            SketchPlane::Construction(uid) => {
                references.features.insert(*uid);
            }
            SketchPlane::Xy | SketchPlane::Xz | SketchPlane::Yz => {}
        }
        // The origin chosen on the plane (mitcad#3204).
        if let Some(origin) = &self.origin {
            origin_references(origin, &mut references);
        }
        for projection in &self.projections {
            references
                .features
                .extend(topo_features(&projection.source));
            if let Some(body) = projection.body {
                references.body(body);
            }
            // The earlier feature whose state it reads (mitcad#998).
            references.features.extend(projection.after);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.check_definition()?;
        match &self.plane {
            SketchPlane::Face { face, body, .. } | SketchPlane::Developed { face, body, .. } => {
                for feature in face.features() {
                    ctx.feature(feature)
                        .map_err(|e| format!("plane {face}: {e}"))?;
                }
                if let Some(body) = body {
                    ctx.body(*body)?;
                }
            }
            SketchPlane::Construction(uid) => {
                let entry = ctx.feature(*uid)?;
                if datum_kind(&entry.def) != Some(DatumKind::Plane) {
                    return Err(format!(
                        "{} ({uid}) is not a construction plane",
                        entry.name
                    ));
                }
            }
            SketchPlane::Xy | SketchPlane::Xz | SketchPlane::Yz => {}
        }
        // The origin chosen on the plane (mitcad#3204): made before the
        // sketch, a construction point when it is a construction feature.
        if let Some(origin) = &self.origin {
            check_origin(origin, ctx)?;
        }
        for projection in &self.projections {
            // The source's name is shown as its kind (mitcad#1650).
            for feature in topo_features(&projection.source) {
                ctx.feature(feature)
                    .map_err(|e| format!("projection of {topo}: {e}", topo = projection.source))?;
            }
            // Another sketch's curve or point (mitcad#904): of a sketch
            // before this one, planar or 3D (mitcad#1543).
            if let ProjectionSource::Sketch(entity) = &projection.source {
                let entry = ctx
                    .feature(entity.sketch)
                    .map_err(|e| format!("projection of {}: {e}", projection.source))?;
                if !matches!(
                    entry.def,
                    super::FeatureDef::Sketch(_) | super::FeatureDef::SpatialSketch(_)
                ) {
                    return Err(format!(
                        "projection of {}: {} ({}) is not a sketch",
                        projection.source, entry.name, entry.uid
                    ));
                }
            }
            // An Intersection Curve's curve (mitcad#1405).
            if let ProjectionSource::Curve(feature) = &projection.source {
                let entry = ctx
                    .feature(*feature)
                    .map_err(|e| format!("projection of {}: {e}", projection.source))?;
                if !entry.def.makes_curve() {
                    return Err(format!(
                        "projection of {}: {} makes no curve",
                        projection.source, entry.name
                    ));
                }
            }
            // A construction plane, axis or point (mitcad#3238).
            if let Some(feature) = projection.source.datum().and_then(|d| d.feature()) {
                let entry = ctx
                    .feature(feature)
                    .map_err(|e| format!("projection of {}: {e}", projection.source))?;
                if datum_kind(&entry.def).is_none() {
                    return Err(format!(
                        "projection of {}: {} is not a construction plane, axis or point",
                        projection.source, entry.name
                    ));
                }
            }
            if let Some(body) = projection.body {
                ctx.body(body)?;
            }
            // An open edge of a surface (mitcad#4138): of one body, the
            // faces of its opening made before the sketch.
            if let Some(free) = projection.source.free_edge() {
                crate::document::free_edge_projection::check(ctx, projection, free)?;
            }
            check_whole_body(projection)?;
            if let Some(after) = projection.after {
                ctx.feature(after)
                    .map_err(|e| format!("projection of {topo}: {e}", topo = projection.source))?;
            }
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        SketchDef::check_values(self, value)
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: solved again from its definition.
        false
    }

    fn role(&self) -> RecomputeRole {
        // A driven dimension writes the parameter later features read.
        if self.dimensions.iter().any(|d| d.reference.is_some()) {
            RecomputeRole::Barrier
        } else {
            RecomputeRole::Ahead
        }
    }

    fn names_its_bodies(&self) -> bool {
        self.projections.is_empty()
            && self.origin.is_none()
            && self.plane_link.is_none()
            && matches!(
                self.plane,
                SketchPlane::Xy | SketchPlane::Xz | SketchPlane::Yz | SketchPlane::Construction(_)
            )
    }
}

/// The driving dimensions of `def` whose values use reference parameters of
/// its own driven dimensions (mitcad#1116), directly or through other
/// parameters' expressions, with those driven dimensions; so do its
/// patterns whose spacings or angle use them (mitcad#2057), keyed by the
/// pattern's id.
pub(crate) fn driven_uses(def: &SketchDef, params: &Parameters) -> DrivenUses {
    let own: BTreeMap<ParamId, ConstraintUid> = def
        .dimensions
        .iter()
        .filter_map(|d| Some((d.reference?, d.id)))
        .collect();
    let mut uses = DrivenUses::new();
    if own.is_empty() {
        return uses;
    }
    let table = params.table();
    // The driven dimensions whose references `values` use.
    let used = |values: &[ParamId]| -> BTreeSet<ConstraintUid> {
        let mut found = BTreeSet::new();
        let mut seen: BTreeSet<ParamId> = values.iter().copied().collect();
        let mut todo = values.to_vec();
        while let Some(p) = todo.pop() {
            if let Some(driven) = own.get(&p) {
                found.insert(*driven);
            }
            for dependency in table.get(p).map(|p| p.dependencies()).unwrap_or_default() {
                if seen.insert(*dependency) {
                    todo.push(*dependency);
                }
            }
        }
        found
    };
    for d in &def.dimensions {
        let Some(value) = d.value else {
            continue;
        };
        let found = used(&[value]);
        if !found.is_empty() {
            uses.insert(d.id, found);
        }
    }
    for p in &def.patterns {
        let values: Vec<ParamId> = p.values().into_iter().copied().collect();
        let found = used(&values);
        if !found.is_empty() {
            uses.insert(p.id, found);
        }
    }
    uses
}

/// Solves a sketch whose driving dimensions or patterns use its own driven
/// ones (`uses`, mitcad#1116, mitcad#2057) in stages
/// ([`crate::sketch::driven`]): each stage
/// leaves out the users whose references are not known yet, and evaluates
/// the parameters with the references known so far at their measured
/// values. `stored` is the definition, `followed` the one whose linked
/// projections moved, if any. The reads recorded are those of the last,
/// whole solve: the users' values as the measured references give them,
/// which the recompute then sets into the references, so that the next
/// recompute finds the same values and keeps the result.
fn solve_using_driven<K: Kernel>(
    stored: &SketchDef,
    followed: Option<&SketchDef>,
    uses: &DrivenUses,
    ctx: &mut super::EvalContext<'_, K>,
    name: &dyn Fn(ParamId) -> String,
) -> Result<Solved, String> {
    let params = ctx.env.params;
    let def = followed.unwrap_or(stored);
    let references: BTreeMap<ConstraintUid, ParamId> = def
        .dimensions
        .iter()
        .filter_map(|d| Some((d.id, d.reference?)))
        .collect();
    let mut reads: Vec<(ParamId, Option<u64>)> = Vec::new();
    let solved = crate::sketch::driven::solve_staged(def, uses, name, &mut |held, known| {
        let local;
        let values: &Parameters = if known.is_empty() {
            params
        } else {
            let mut copy = params.clone();
            for (d, value) in known {
                if let Some(id) = references.get(d) {
                    copy.set_measured(*id, *value)
                        .map_err(|e| SolveError::new(e.to_string()))?;
                }
            }
            local = copy;
            &local
        };
        reads.clear();
        let mut value = |id: ParamId| -> Result<f64, String> {
            reads.push((id, values.read_bits(id)));
            // A text parameter (mitcad#664) gives no number.
            if values.text(id).is_some() {
                return Err(format!(
                    "parameter {} is a text, not a number",
                    values.name(id)
                ));
            }
            values
                .value(id)
                .ok_or_else(|| format!("parameter {} does not exist", values.name(id)))
        };
        let held_stored = stored.holding(held);
        match followed {
            None => held_stored.solve_with(&mut value, name),
            Some(followed) => crate::sketch::project::solve_followed(
                &held_stored,
                &followed.holding(held),
                &mut value,
                name,
            ),
        }
    });
    for (id, bits) in reads {
        ctx.reads.push(crate::recompute::Read::Param(id, bits));
    }
    solved.map_err(|e| e.message)
}

/// The solve the edit being applied finished this sketch with, when it is
/// the solve of `def` with the values now (mitcad#6627): the edit stored its
/// solution, so solving once more from there would only find it again.
/// `followed` is `def` where a linked projection or join followed its source;
/// one that moved is solved as following (`solve_followed`). The values are
/// read as the solve would read them.
fn edit_solve<K: Kernel>(
    stored: &SketchDef,
    followed: Option<&SketchDef>,
    def: &SketchDef,
    ctx: &mut super::EvalContext<'_, K>,
) -> Option<Solved> {
    let (sketch, known) = ctx.env.edit_solve?;
    if *sketch != ctx.uid
        || followed.is_some_and(|f| f.entities != stored.entities)
        || !known.is_of(def, ctx.env.params)
    {
        return None;
    }
    for id in known.parameters() {
        ctx.param(id).ok()?;
    }
    Some(known.solved().clone())
}

/// The definition with its offsets made again for this evaluation, and its
/// solution, when an offset's curves that vanish at its distance changed
/// outside the sketch: a parameter set elsewhere, a linked projection that
/// followed its source (mitcad#1234,
/// [`crate::sketch::offset::retrim_for_evaluation`]). What the edit would
/// have said becomes the feature's warnings (a constraint on a curve that
/// vanished) and information (the curves that vanish). `solved` is the
/// evaluation's solve of `def` when it solved; `space` is where the sketch
/// lies. An error where an offset has no right outline at its distance
/// (mitcad#8031).
fn retrim<K: Kernel>(
    def: &SketchDef,
    solved: Option<&Solved>,
    point_aliases: &Arc<OffsetPointAliases>,
    space: (SketchFrame, Option<Arc<Development>>),
    ctx: &mut super::EvalContext<'_, K>,
) -> Result<Option<(SketchDef, Solved)>, String> {
    if def.offsets.is_empty() {
        return Ok(None);
    }
    if let Some(solved) = solved {
        let mut value = |id: ParamId| ctx.param(id).ok();
        if !crate::sketch::offset::stale_in(def, solved, &mut value) {
            return Ok(None);
        }
    }
    let params = ctx.env.params;
    let Some(made) = crate::sketch::offset::retrim_for_evaluation(
        def,
        params,
        ctx.uid,
        solved,
        point_aliases.clone(),
        space,
    )?
    else {
        return Ok(None);
    };
    for warning in made.warnings {
        ctx.warn(warning);
    }
    for note in made.notes {
        ctx.inform(note);
    }
    Ok(Some((made.def, made.solved)))
}

/// The features a projection's source names: those of its topological
/// name, or the sketch whose curve or point it is (mitcad#904).
pub(crate) fn topo_features(source: &ProjectionSource) -> BTreeSet<FeatureUid> {
    match source {
        ProjectionSource::Topo(TopoName::Face(f)) => f.features(),
        ProjectionSource::Topo(TopoName::Edge(e)) => e.features(),
        ProjectionSource::Topo(TopoName::Vertex(v)) => {
            v.faces().iter().flat_map(FaceName::features).collect()
        }
        ProjectionSource::Sketch(entity) => BTreeSet::from([entity.sketch]),
        ProjectionSource::Curve(feature) => BTreeSet::from([*feature]),
        // A construction feature's datum (mitcad#3238); an origin datum
        // names none.
        ProjectionSource::Datum(datum) => datum.feature().into_iter().collect(),
        // An open edge of a surface (mitcad#4138): the features of the
        // faces its opening runs along.
        ProjectionSource::FreeEdge(free) => free
            .opening
            .faces
            .iter()
            .flat_map(FaceName::features)
            .collect(),
        // The body itself is a reference beside this one (mitcad#8213).
        ProjectionSource::Body => BTreeSet::new(),
    }
}

/// A whole body's projection (mitcad#8213) says which body, and has nothing
/// that only a face's or an edge's has; its section is one of each face.
pub(crate) fn check_whole_body(projection: &Projection) -> Result<(), String> {
    if projection.source != ProjectionSource::Body {
        return Ok(());
    }
    if projection.body.is_none() {
        return Err("a whole body's projection names its body".to_owned());
    }
    if projection.section
        || projection.outline
        || !projection.chain.is_empty()
        || projection.part.is_some()
    {
        return Err(
            "a whole body's projection is its outline, no section and no part of a curve"
                .to_owned(),
        );
    }
    Ok(())
}

impl<K: Kernel> Evaluate<K> for SketchDef {
    fn evaluate(
        &self,
        ctx: &mut super::EvalContext<'_, K>,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        if self.equations.is_empty() && self.airfoils.is_empty() {
            return EvaluatePlaced::<K>::evaluate_placed(self, ctx);
        }
        // Equation curves (mitcad#2237): their points where the formulas
        // put them with the parameters now, before everything else; the
        // parameters they name and the tables they look values up in
        // (mitcad#6696) are read, so that a change of one evaluates the
        // sketch again.
        let mut placed = self.clone();
        let warnings =
            crate::sketch::equation::follow_formulas(&mut placed, ctx.env.params.table());
        for name in crate::sketch::equation::used_parameters(self) {
            if let Some(id) = ctx.env.params.find(&name) {
                // A text parameter gives no number; the formula says so.
                let _ = ctx.param(id);
            }
        }
        for name in crate::sketch::equation::used_tables(self) {
            // A table the design lacks: the formula says so.
            let _ = ctx.table(&name);
        }
        for warning in warnings {
            ctx.warn(warning);
        }
        // Airfoils drawn from their values now (mitcad#6184), which the
        // sketch reads; values that give no section fail it in words.
        crate::sketch::sketch_airfoil::follow(&mut placed, &mut |id| ctx.param(id))?;
        let mut output = EvaluatePlaced::<K>::evaluate_placed(&placed, ctx)?;
        if let Some(sketch) = &mut output.sketch {
            let def = match &sketch.retrimmed {
                // Offsets made again at this evaluation stand for the
                // definition as it is stored, not as it was placed here.
                Some(retrimmed) => Some(retrimmed.def.clone()),
                // A parameter set outside the sketch puts an equation curve's
                // points elsewhere (mitcad#6210) and draws an airfoil anew,
                // with other control points and knots than the stored one:
                // what reads the sketch reads it as it is drawn now.
                None if placed.entities != self.entities => Some(as_drawn(placed, sketch)),
                None => None,
            };
            if let Some(def) = def {
                let from = self.clone();
                sketch.retrimmed = Some(Arc::new(RetrimmedDef { from, def }));
            }
        }
        Ok(output)
    }
}

/// The definition `placed` as `output`, its evaluation, left it: linked
/// projections where their sources are, everything where it was solved
/// (mitcad#6184, mitcad#6210).
fn as_drawn(placed: SketchDef, output: &SketchOutput) -> SketchDef {
    let mut def = crate::sketch::project::with_moved(&placed, &output.moved).unwrap_or(placed);
    output.solved.store(&mut def.entities);
    if !output.offset_point_aliases.is_empty() {
        for offset in &mut def.offsets {
            offset.point_aliases = output.offset_point_aliases.clone();
        }
    }
    def
}

/// The sketch's evaluation once its equation curves and airfoils are placed
/// (mitcad#2237, mitcad#6184).
trait EvaluatePlaced<K: Kernel> {
    fn evaluate_placed(
        &self,
        ctx: &mut super::EvalContext<'_, K>,
    ) -> Result<FeatureOutput<K::Shape>, String>;
}

impl<K: Kernel> EvaluatePlaced<K> for SketchDef {
    fn evaluate_placed(
        &self,
        ctx: &mut super::EvalContext<'_, K>,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        // A sketch on a cylindrical or conical face (mitcad#1768): the
        // face's development, found again at every evaluation; its carrier
        // plane is the sketch's plane.
        let development = if self.plane.is_developed() {
            Some(Arc::new(super::developed::development(&self.plane, ctx)?))
        } else {
            None
        };
        let plane = match (&self.plane_link, &self.plane, self.plane.origin_frame()) {
            _ if development.is_some() => development.as_ref().expect("developed").frame,
            (Some(link), _, _) => linked_frame(&self.plane, link, ctx)?,
            (None, _, Some(frame)) => frame,
            (None, SketchPlane::Construction(uid), None) => ctx.datum_plane(*uid)?.frame(),
            (None, _, None) => face_frame(&self.plane, ctx)?,
        };
        // The origin chosen on the plane (mitcad#3204): the plane's frame
        // moved there before the own frame and the placement; `plane`
        // stays the plane's own frame, which a face sketch keeps
        // (mitcad#2409).
        let base = match &self.origin {
            Some(origin) => self.place(&chosen_origin(self, origin, &plane, ctx)?),
            None => self.place(&plane),
        };
        // Its place on the plane (mitcad#787).
        let frame = match &self.placement {
            Some(placement) => placement.resolve(&mut |id| ctx.param(id))?.apply(&base),
            None => base,
        };
        let crate::sketch::project::Followed {
            def: mut followed,
            reports: follow,
        } = crate::sketch::project::follow_links_with(self, &frame, &mut |projection| {
            let mut found = found_source(projection, &frame, ctx)?;
            // On a curved face, the curves' development on the carrier
            // plane, which the planar projection then takes as they are
            // (mitcad#1768).
            if let Some(development) = &development {
                if found.recognised.is_empty() {
                    found.curves = found
                        .curves
                        .iter()
                        .filter_map(|c| development.flattened(c))
                        .collect();
                } else {
                    (found.curves, found.recognised) = found
                        .curves
                        .iter()
                        .zip(&found.recognised)
                        .filter_map(|(stored, read)| {
                            let stored = development.flattened(stored)?;
                            let read = development.flattened(read);
                            Some((stored.clone(), read.unwrap_or(stored)))
                        })
                        .unzip();
                }
                for successor in &mut found.successors {
                    successor.curves = successor
                        .curves
                        .iter()
                        .filter_map(|c| development.flattened(c))
                        .collect();
                }
            }
            Ok(found)
        })?;
        // Linked projections that could not follow say so (mitcad#232);
        // one that followed an edge in its source's place tells it
        // (mitcad#1784).
        for report in &follow {
            let Some(projection) = self.projections.get(report.projection) else {
                continue;
            };
            if let Some(warning) = report.warning(projection) {
                ctx.warn(warning);
            }
            if let Some(info) = report.info(projection) {
                ctx.inform(info);
            }
        }
        let linked_joins = if development.is_none() {
            linked_offset_joins(followed.as_ref().unwrap_or(self), &follow, &frame, ctx)
        } else {
            OffsetPointAliases::new()
        };
        let linked = !linked_joins.is_empty();
        // Curve ends an active Coincident holds while they keep a point
        // each (a drawn line held at a linked projection's end) are one end
        // for Offset too (mitcad#3832).
        let offset_point_aliases = Arc::new(crate::sketch::offset_joins::with_coincident_joins(
            followed.as_ref().unwrap_or(self),
            linked_joins,
        ));
        // A sketch whose joins are all its own solves as it is, with them
        // on its offsets; linked joins go with the followed definition.
        let mut joined_def = None;
        if !offset_point_aliases.is_empty() && !self.offsets.is_empty() {
            if linked && followed.is_none() {
                followed = Some(self.clone());
            }
            let current = match followed.as_mut() {
                Some(current) => current,
                None => joined_def.insert(self.clone()),
            };
            for offset in &mut current.offsets {
                offset.point_aliases = offset_point_aliases.clone();
            }
        }
        let def = followed.as_ref().or(joined_def.as_ref()).unwrap_or(self);
        // Every parameter's own name for the errors (mitcad#1314: a driven
        // dimension's reference and an offset's distance too, not only the
        // driving dimensions' values).
        let params = ctx.env.params;
        let name = |id: ParamId| params.name(id);
        // Driving dimensions and patterns that use the sketch's own driven
        // ones are solved after them (mitcad#1116, mitcad#2057).
        let uses = driven_uses(def, ctx.env.params);
        let known = if uses.is_empty() {
            edit_solve(self, followed.as_ref(), def, ctx)
        } else {
            None
        };
        let solving = if let Some(solved) = known {
            Ok(solved)
        } else if uses.is_empty() {
            match &followed {
                None => def.solve_with(&mut |id| ctx.param(id), &name),
                Some(followed) => crate::sketch::project::solve_followed(
                    self,
                    followed,
                    &mut |id| ctx.param(id),
                    &name,
                ),
            }
            .map_err(|e| e.message)
        } else {
            solve_using_driven(self, followed.as_ref(), &uses, ctx, &name)
        };
        // Offsets whose curves that vanish at their distances changed with
        // a parameter set outside the sketch or a projection that followed
        // its source are made again for this evaluation (mitcad#1234); one
        // that has no right outline there fails the sketch (mitcad#8031).
        let (retrimmed, solved) = match retrim(
            def,
            solving.as_ref().ok(),
            &offset_point_aliases,
            (frame, development.clone()),
            ctx,
        )? {
            Some((retrimmed, solved)) => (Some(retrimmed), solved),
            None => (None, solving?),
        };
        // Rectangular patterns that Fit to Extent (mitcad#3957): their
        // quantities and pitches from the originals where this solve put
        // them, the definition made again for this evaluation when a
        // parameter set elsewhere changed them.
        let uid = ctx.uid;
        let (retrimmed, solved) = match crate::sketch::pattern_fit::refit_for_evaluation(
            retrimmed.as_ref().unwrap_or(def),
            &solved,
            params,
            uid,
            &mut |id| ctx.param(id),
            &name,
        )? {
            Some((refitted, solved)) => (Some(refitted), solved),
            None => (retrimmed, solved),
        };
        // A line or round curve the constraints collapsed leaves no region
        // (mitcad#365).
        if let Some(warning) = solved.status.degenerate_warning() {
            ctx.warn(warning);
        }
        // A line distance between lines that are not parallel holds the
        // middle of one of them only (mitcad#1774).
        if let Some(warning) = solved.status.not_parallel_warning() {
            ctx.warn(warning);
        }
        // Linked Convert to Curve splines that could not be fitted again
        // (mitcad#4153): kept as they were, warned as a stale projection is.
        for (_, warning) in solved.status.out_of_date_warnings() {
            ctx.warn(warning);
        }
        // Symmetries a Mirror wrote before mitcad#3491 that hold some
        // points twice: Auto Fix holds each once.
        if let Some(warning) = crate::sketch::mirror_holds::repeats_warning(def, &solved.status) {
            ctx.warn(warning);
        }
        // A spline the geometry kernel cannot build is named where it is,
        // not left out of the view silently (mitcad#4817).
        warn_unbuilt_splines(&solved, &frame, ctx);
        // Constraints whose geometry an edit of a block removed
        // (mitcad#2110), where that geometry was.
        let lost: Vec<crate::notice::NoticePlace> = self
            .blocks
            .iter()
            .flat_map(|b| &b.lost)
            .map(|l| crate::notice::NoticePlace::Point {
                at: frame.point(l.at),
            })
            .collect();
        match lost.len() {
            0 => {}
            1 => ctx.warn_at(
                "a constraint lost its geometry when its block was edited: the block no longer \
                 has the curve or point it held",
                lost,
            ),
            n => ctx.warn_at(
                format!(
                    "{n} constraints lost their geometry when their block was edited: the block \
                     no longer has the curves or points they held"
                ),
                lost,
            ),
        }
        // Where linked projections and what hangs on them are now (the
        // definition with its offsets made again holds them where they are).
        let moved = match (&followed, &retrimmed) {
            (None, _) | (_, Some(_)) => Vec::new(),
            (Some(followed), None) => {
                let mut solution = followed.clone();
                solved.store(&mut solution.entities);
                crate::sketch::project::moved_entities(self, &solution)
            }
        };
        let def = retrimmed.as_ref().unwrap_or(def);
        // Texts that follow text parameters (mitcad#664) take their values,
        // and numbers of texts that follow parameters theirs (mitcad#4328).
        let valued;
        let def = if def.text_values.is_empty() && def.text_numbers.is_empty() {
            def
        } else {
            let mut d = def.with_parameter_texts(&mut |id| ctx.param_text(id))?;
            d.apply_text_numbers(&mut |id| ctx.param(id))?;
            valued = d;
            &valued
        };
        let texts = def.text_outlines(&solved, ctx.kernel)?;
        // A font this computer lacks is replaced (P9: with a warning).
        for outline in texts.iter().filter(|t| t.fallback) {
            if let Some(text) = def.texts.iter().find(|t| t.id == outline.id) {
                ctx.warn(format!(
                    "text t{}: the font {} is not installed; {} is used",
                    text.id.0, text.font, outline.family
                ));
            }
        }
        // A glyph outline that cannot bound a profile is told, the letter
        // its place (mitcad#1993).
        for dropped in texts.iter().flat_map(|t| &t.dropped) {
            ctx.warn_at(
                format!(
                    "an outline of the letter {} of a text is not closed, so it bounds no profile",
                    dropped.character
                ),
                vec![letter_place(&frame, dropped.low, dropped.high)],
            );
        }
        let curves = def.region_curves_of(&solved, &texts);
        let boundary = face_boundary(self, &plane, &frame, &curves, ctx)?;
        // The face's edges and the outline the sketch got when it was made
        // do not split an area of the user's curves (mitcad#2197).
        let (own_curves, mut automatic) = def.split_automatic(curves.clone());
        automatic.extend(boundary);
        let (region_info, layout, own) = if automatic.is_empty() {
            let (region_info, layout) = crate::sketch::regions::regions_and_layout(&curves);
            (region_info, layout, OwnRegions::default())
        } else {
            let found = crate::sketch::regions::own_area_regions(&own_curves, &automatic);
            // The sketch's own regions too, for references to a region the
            // face's edges cut (mitcad#1182), and the pieces the automatic
            // boundaries cut before (mitcad#2197).
            (
                found.regions,
                found.layout,
                OwnRegions::new(curves).with_earlier(found.earlier),
            )
        };
        // The curves before the texts' overlapping strokes were merged, for
        // references picked while they cut the letters (mitcad#3465).
        let own = match def.unmerged_region_curves(&solved, &texts) {
            Some(unmerged) => own.with_unmerged(unmerged),
            None => own,
        };
        // The definition shown, with the stored one it was made from.
        let retrimmed = retrimmed.map(|def| {
            let from = self.clone();
            Arc::new(RetrimmedDef { from, def })
        });
        Ok(FeatureOutput {
            sketch: Some(SketchOutput {
                frame,
                plane,
                base,
                regions: region_info.iter().map(|r| r.profile.clone()).collect(),
                region_info,
                layout: Arc::new(layout),
                solved: Arc::new(solved),
                texts: Arc::new(texts),
                moved: Arc::new(moved),
                follow: Arc::new(follow),
                offset_point_aliases,
                own: Arc::new(own),
                retrimmed,
                developed: development,
            }),
            ..FeatureOutput::default()
        })
    }
}

/// A join in one source sketch, or one vertex of a source body.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum OffsetJoinSource {
    Sketch(FeatureUid, EntityUid),
    Body(BodyUid, Option<FeatureUid>, usize),
}

type OffsetSourceEnd = (OffsetJoinSource, [f64; 3]);

/// Compare the positions of a proven source point and its projected end.
fn offset_ends_match<const N: usize>(a: [f64; N], b: [f64; N]) -> bool {
    let scale = a.iter().chain(&b).map(|x| x.abs()).fold(0.0, f64::max);
    let tolerance = 1e-6 + 16.0 * f64::EPSILON * scale;
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f64>() <= tolerance.powi(2)
}

fn sketch_offset_source_ends<K: Kernel>(
    sketch: FeatureUid,
    curve: EntityUid,
    ctx: &mut super::EvalContext<'_, K>,
) -> Option<[OffsetSourceEnd; 2]> {
    let entry = ctx.feature_entry(sketch).ok()?;
    let super::FeatureDef::Sketch(stored) = &entry.def else {
        return None;
    };
    let output = ctx.sketch(sketch).ok()?;
    let source = output.retrimmed.as_ref().map_or(stored, |r| &r.def);
    let (start, end) = source.entity(curve)?.kind.ends()?;
    let resolve = |point| {
        let Curve3::Point(position) = sketch_entity_curve(&output, Ref::Point(point))? else {
            return None;
        };
        let point = output
            .offset_point_aliases
            .get(&point)
            .copied()
            .unwrap_or(point);
        Some((OffsetJoinSource::Sketch(sketch, point), position))
    };
    Some([resolve(start)?, resolve(end)?])
}

/// Keep the actual vertices of the edge, keyed by their identities
/// within the source body even when separate vertices coincide.
fn body_offset_source_ends<K: Kernel>(
    projection: &Projection,
    edge: &crate::topo::EdgeName,
    component: crate::ids::ComponentUid,
    ctx: &mut super::EvalContext<'_, K>,
) -> Option<[OffsetSourceEnd; 2]> {
    if !projection.chain.is_empty() {
        return None;
    }
    let after = projection.after;
    let (body, shape) = match (projection.body, after) {
        (Some(body), Some(after)) => (body, ctx.body_after(after, body)?),
        (Some(body), None) => (body, ctx.body_in(component, body).ok()?),
        (None, _) => {
            let mut matches = ctx
                .bodies_in(component)
                .into_iter()
                .filter(|(_, shape)| ctx.kernel.count_edges(shape, edge) != 0);
            let found = matches.next()?;
            if matches.next().is_some() {
                return None;
            }
            found
        }
    };
    let vertices = ctx.kernel.edge_vertices(&shape, edge).ok()?;
    Some(vertices.map(|(index, at)| (OffsetJoinSource::Body(body, after, index), at)))
}

/// Match projection ends to the actual endpoints of their source curves.
fn linked_offset_joins<K: Kernel>(
    def: &SketchDef,
    reports: &[project::ProjectionFollow],
    frame: &SketchFrame,
    ctx: &mut super::EvalContext<'_, K>,
) -> OffsetPointAliases {
    // The point and the link it is seen through: where, and in which saved
    // Position (mitcad#7094).
    type SourcePoint = (
        OffsetJoinSource,
        Vec<OccurrenceUid>,
        Vec<OccurrenceUid>,
        Option<u32>,
    );
    let mut groups: BTreeMap<SourcePoint, BTreeSet<EntityUid>> = BTreeMap::new();
    let index = EntityIndex::new(&def.entities);
    let incomplete: BTreeSet<_> = reports.iter().map(|r| r.projection).collect();
    for (i, projection) in def.projections.iter().enumerate() {
        if projection.section || incomplete.contains(&i) {
            continue;
        }
        let mut curves = projection.entities.iter().filter_map(|r| match *r {
            Ref::Curve(id) => Some(id),
            _ => None,
        });
        let Some(curve) = curves.next() else { continue };
        if curves.next().is_some() {
            continue;
        }
        let Some((a, b)) = index.get(curve).and_then(|e| e.kind.ends()) else {
            continue;
        };
        let Some((pa, pb)) = index.point(a).zip(index.point(b)) else {
            continue;
        };
        let (component, transform) = match projection.link.as_ref() {
            Some(link) => match ctx.linked(link) {
                Ok(found) => found,
                Err(_) => continue,
            },
            None => (ctx.component(), Transform::IDENTITY),
        };
        let source_ends = match &projection.source {
            ProjectionSource::Sketch(SketchEntityRef {
                sketch,
                entity: Ref::Curve(curve),
            }) => sketch_offset_source_ends(*sketch, *curve, ctx),
            ProjectionSource::Topo(TopoName::Edge(edge)) => {
                body_offset_source_ends(projection, edge, component, ctx)
            }
            _ => None,
        };
        let Some([(s, ps), (t, pt)]) = source_ends else {
            continue;
        };
        if s == t {
            continue;
        }
        let project = |p| {
            let delta = mitcad_vec3::sub(transform.apply_point(p), frame.origin);
            [
                mitcad_vec3::dot(delta, frame.x_axis),
                mitcad_vec3::dot(delta, frame.y_axis),
            ]
        };
        let (ps, pt) = (project(ps), project(pt));
        // A projection can reverse its direction with respect to its
        // source. A collapsed or ambiguous pair gives no proven join.
        let ends = match (
            offset_ends_match(pa, ps) && offset_ends_match(pb, pt),
            offset_ends_match(pa, pt) && offset_ends_match(pb, ps),
        ) {
            (true, false) => [(a, s), (b, t)],
            (false, true) => [(a, t), (b, s)],
            _ => continue,
        };
        let OccurrenceLink {
            source,
            target,
            position,
        } = projection.link.clone().unwrap_or_default();
        for (point, original) in ends {
            groups
                .entry((original, source.0.clone(), target.0.clone(), position))
                .or_default()
                .insert(point);
        }
    }
    // Older projections may already share a point between curves from
    // different sources. Do not extend those ambiguous joins by alias.
    let mut occurrences = BTreeMap::new();
    for points in groups.values() {
        for point in points {
            *occurrences.entry(*point).or_insert(0) += 1;
        }
    }
    let mut aliases = OffsetPointAliases::new();
    for points in groups.values() {
        let mut unambiguous = points.iter().filter(|p| occurrences[*p] == 1);
        if let Some(first) = unambiguous.next() {
            aliases.extend(unambiguous.map(|p| (*p, *first)));
        }
    }
    aliases
}

/// The place of a letter's outline in the sketch (`low` and `high` its
/// corners in the sketch's coordinates): a box about it in the component's
/// coordinates, a little larger than the outline so that it has a size
/// across the sketch plane too.
/// The sketch's splines (by control points, through fit points, conics:
/// every curve the view gets as a spline) that the geometry kernel cannot
/// build, each named in the sketch's warnings with why, in words, at the
/// box of its control points (mitcad#4817): the view leaves out a curve it
/// cannot build and no profile can use it, and before, nothing said so. A
/// kernel that cannot tell says nothing.
fn warn_unbuilt_splines<K: Kernel>(
    solved: &Solved,
    frame: &SketchFrame,
    ctx: &mut super::EvalContext<'_, K>,
) {
    for curve in solved.curves.values() {
        let crate::sketch::geometry::Curve2::Nurbs(nurbs) = curve else {
            continue;
        };
        let spline = kernel_spline(nurbs, frame);
        let Ok(Some(refusal)) = ctx.kernel.curve_refusal(&spline) else {
            continue;
        };
        // The knots' fault in the sketch's own words, else the kernel's.
        let reason = crate::sketch::kernel_splines::kernel_form_problem(
            nurbs.degree,
            nurbs.control.len(),
            &nurbs.knots,
        )
        .map_or(refusal, str::to_owned);
        let Curve3::BSpline { poles, .. } = &spline else {
            continue;
        };
        let min = std::array::from_fn(|i| poles.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min));
        let max =
            std::array::from_fn(|i| poles.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max));
        ctx.warn_at(
            format!(
                "a spline of the sketch cannot be built by the geometry kernel, so it is not \
                 shown and bounds no profile: {reason}"
            ),
            vec![crate::notice::NoticePlace::Box { min, max }],
        );
    }
}

/// A sketch's spline as the view builds it (`ModelShapes.cpp`), placed by
/// `frame`: knots within 1e-9 of the first of their run one, a knot vector
/// of the wrong length the clamped uniform one, weights only when there is
/// one per control point.
fn kernel_spline(nurbs: &crate::sketch::geometry::Nurbs, frame: &SketchFrame) -> Curve3 {
    let (p, n) = (nurbs.degree, nurbs.control.len());
    let knots = if nurbs.knots.len() == n + p + 1 {
        let mut knots = nurbs.knots.clone();
        let mut first = f64::NAN;
        for k in &mut knots {
            if (*k - first).abs() < 1e-9 {
                *k = first;
            } else {
                first = *k;
            }
        }
        knots
    } else {
        let inner = n.saturating_sub(p + 1);
        let mut knots = vec![0.0; p + 1];
        knots.extend((1..=inner).map(|i| i as f64 / (inner + 1) as f64));
        knots.extend(std::iter::repeat_n(1.0, p + 1));
        knots
    };
    Curve3::BSpline {
        degree: p as u32,
        poles: nurbs.control.iter().map(|c| frame.point(*c)).collect(),
        weights: if nurbs.weights.len() == n {
            nurbs.weights.clone()
        } else {
            Vec::new()
        },
        knots,
    }
}

fn letter_place(frame: &SketchFrame, low: [f64; 2], high: [f64; 2]) -> crate::notice::NoticePlace {
    let corners = [
        frame.point(low),
        frame.point([high[0], low[1]]),
        frame.point(high),
        frame.point([low[0], high[1]]),
    ];
    let margin = 0.05 * (high[0] - low[0]).max(high[1] - low[1]).max(0.2);
    let min = std::array::from_fn(|i| {
        corners.iter().map(|c| c[i]).fold(f64::INFINITY, f64::min) - margin
    });
    let max = std::array::from_fn(|i| {
        corners
            .iter()
            .map(|c| c[i])
            .fold(f64::NEG_INFINITY, f64::max)
            + margin
    });
    crate::notice::NoticePlace::Box { min, max }
}

/// How far apart (mm) a curve of a sketch and an edge of its face, read as
/// the circle or line it runs on, may be and still be one curve.
const SAME_AS_EDGE: f64 = 1e-6;

/// Implicit profile boundaries of the supporting face. They follow the
/// body at every evaluation and never enter the stored sketch or solve.
/// `own` are the sketch's own curves.
pub(crate) fn face_boundary<K: Kernel>(
    def: &SketchDef,
    plane: &SketchFrame,
    frame: &SketchFrame,
    own: &[crate::sketch::regions::RegionCurve],
    ctx: &mut super::EvalContext<'_, K>,
) -> Result<Vec<crate::sketch::regions::RegionCurve>, String> {
    let SketchPlane::Face { face, body, .. } = &def.plane else {
        return Ok(Vec::new());
    };
    let normal = plane.normal();
    let displacement = mitcad_vec3::sub(frame.origin, plane.origin);
    if mitcad_vec3::dot(displacement, normal).abs() > 1e-6
        || mitcad_vec3::norm(mitcad_vec3::cross(frame.normal(), normal)) > 1e-9
    {
        return Ok(Vec::new());
    }
    let (component, transform) = match &def.plane_link {
        Some(link) => {
            let (component, transform) = ctx.linked(link)?;
            (component, Some(transform))
        }
        None => (ctx.component(), None),
    };
    let shapes = match body {
        Some(body) => vec![(*body, ctx.body_in(component, *body)?)],
        None => ctx.bodies_in(component),
    };
    // The face the sketch's plane found (its frame told what it took).
    let SketchFace {
        shape,
        found: renamed,
        ..
    } = sketch_face(ctx.kernel, ctx.cut_walls(), face, shapes)?;
    let boundary = match ctx
        .kernel
        .face_boundary(&shape, renamed.as_ref().unwrap_or(face))
    {
        Ok(boundary) => boundary,
        // Test kernels and older kernel implementations can still solve
        // face sketches even when they do not provide boundary geometry.
        Err(KernelError::Unsupported(_)) => return Ok(Vec::new()),
        Err(error)
            if {
                let message = error.to_string();
                message.contains("unnamed edge") || message.contains("ambiguous profile boundary")
            } =>
        {
            ctx.warn(format!("face-bounded profiles unavailable: {error}"));
            return Ok(Vec::new());
        }
        Err(error) => return Err(format!("the sketch face boundary: {error}")),
    };
    // An edge stored as a spline that a curve of the sketch lies on as the
    // circle or line it runs on (its projection, mitcad#7442) is that curve
    // here too, so that the two are one boundary.
    let stored: Vec<Curve3> = boundary.iter().map(|(_, curve)| curve.clone()).collect();
    let read = recognised(ctx.kernel, &stored);
    let placed = |curve: &Curve3| match &transform {
        Some(transform) => project::transform_curve(transform, curve),
        None => curve.clone(),
    };
    let drawn = |curve: &Curve3| {
        project::project(std::slice::from_ref(curve), frame)
            .iter()
            .any(|p| match p {
                project::Projected::Curve(c) => own
                    .iter()
                    .any(|o| project::same_curve(&o.curve, c, SAME_AS_EDGE)),
                project::Projected::Point(_) => false,
            })
    };
    let mut curves = Vec::new();
    for (i, (edge, curve)) in boundary.into_iter().enumerate() {
        let read = read
            .get(i)
            .filter(|read| **read != curve)
            .map(placed)
            .filter(drawn);
        let curve = read.unwrap_or_else(|| placed(&curve));
        for projected in project::project(&[curve], frame) {
            if let project::Projected::Curve(curve) = projected {
                curves.push(crate::sketch::regions::RegionCurve::new(
                    CurveId::FaceEdge(Box::new(edge.clone())),
                    curve,
                ));
            }
        }
    }
    Ok(curves)
}

/// The curves Project takes of a body element seen along `direction` (the
/// sketch's normal in the shape's coordinates), with whether they are a
/// face's outline: a face's outline (mitcad#1265, [`Kernel::face_outline`]:
/// its boundary edges without the seams off the outline, and its
/// silhouettes); an edge's or a vertex's curves, and a face's boundary
/// edges from a kernel without outlines, as [`Kernel::curves_of`] lists
/// them.
#[doc(hidden)]
pub fn projected_curves<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    name: &TopoName,
    direction: [f64; 3],
) -> Result<(Vec<Curve3>, bool), KernelError> {
    if let TopoName::Face(face) = name {
        match kernel.face_outline(shape, face, direction) {
            Ok(curves) => return Ok((curves, true)),
            Err(KernelError::Unsupported(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok((kernel.curves_of(shape, name)?, false))
}

/// The model curves of a projection's source, in the sketch's component's
/// coordinates (moved there from another component's by its link,
/// mitcad#100): its curves (a face's outline seen along the sketch's
/// normal for a projection with [`Projection::outline`], mitcad#1265; the
/// outline of a whole body, mitcad#8213), or
/// for section curves where the sketch's plane (`frame`) cuts it
/// (mitcad#389).
pub(crate) fn source_curves<K: Kernel>(
    projection: &Projection,
    frame: &SketchFrame,
    ctx: &mut super::EvalContext<'_, K>,
) -> Result<Vec<Curve3>, String> {
    // None: the whole body (mitcad#8213).
    let topo = match &projection.source {
        ProjectionSource::Topo(name) => Some(name),
        ProjectionSource::Body => None,
        ProjectionSource::Sketch(entity) => {
            let curves = sketch_entity_curves(entity, projection.link.as_ref(), ctx)?;
            if !projection.section {
                return Ok(curves);
            }
            // Where the sketch's plane crosses the curve (mitcad#998).
            let normal = frame.normal();
            return Ok(curves
                .iter()
                .flat_map(|c| project::plane_crossings(c, frame.origin, normal))
                .map(Curve3::Point)
                .collect());
        }
        // An Intersection Curve's curve (mitcad#1405), or where the
        // sketch's plane crosses it; another component's through the
        // projection's link (mitcad#1417).
        ProjectionSource::Curve(feature) => {
            let curve = ctx
                .linked_feature_curve(*feature, projection.link.as_ref())
                .map_err(|e| format!("projection of {}: {e}", projection.source))?;
            let curves = curve.iter().map(|p| p.curve.clone());
            if !projection.section {
                return Ok(curves.collect());
            }
            let normal = frame.normal();
            return Ok(curves
                .flat_map(|c| project::plane_crossings(&c, frame.origin, normal))
                .map(Curve3::Point)
                .collect());
        }
        // A construction plane, axis or point (mitcad#3238): its guide line
        // or point made again from the datum as it is now, so that it
        // follows edits to the construction feature; another component's
        // through the projection's link. A datum that no longer gives one
        // (a plane turned parallel to the sketch's) gives none: the
        // projection keeps its last geometry and says it could not follow.
        ProjectionSource::Datum(datum) => {
            let value = linked_datum(*datum, projection.link.as_ref(), ctx)
                .map_err(|e| format!("projection of {}: {e}", projection.source))?;
            return Ok(crate::sketch::datum_project::datum_curves(
                &value,
                frame,
                projection.section,
            )
            .unwrap_or_default());
        }
        // An open edge of a surface (mitcad#4138): the free edge of its
        // opening nearest its point, found again on the body as it is now.
        ProjectionSource::FreeEdge(free) => {
            return crate::document::free_edge_projection::source_curves(
                projection, free, frame, ctx,
            );
        }
    };
    let source = &projection.source;
    let what = if projection.section {
        "section of"
    } else {
        "projection of"
    };
    // In a saved assembly Position (mitcad#3395), a Position that cannot be
    // used, an occurrence or a body that is gone: the projection keeps its
    // last geometry and says why, as one whose source is gone.
    let in_position = projection
        .link
        .as_ref()
        .is_some_and(|l| l.position.is_some());
    let (component, moved) = match &projection.link {
        Some(link) => match ctx.linked(link) {
            Ok((component, t)) => (component, Some(t)),
            Err(e) if in_position => {
                ctx.warn(format!("{what} {source}: {e}"));
                return Ok(Vec::new());
            }
            Err(e) => return Err(format!("{what} {source}: {e}")),
        },
        None => (ctx.component(), None),
    };
    // The sketch's plane where the source is.
    let plane = projection.section.then(|| {
        let plane = DatumPlane {
            origin: frame.origin,
            x_axis: frame.x_axis,
            y_axis: frame.y_axis,
        };
        match &moved {
            Some(t) => project::section_plane(&crate::assembly::inverse(t), &plane),
            None => plane,
        }
    });
    // The sketch's normal where the source is: a face's outline as it is
    // seen along it (mitcad#1265).
    let direction = match &moved {
        Some(t) => crate::assembly::inverse(t).apply_vector(frame.normal()),
        None => frame.normal(),
    };
    let outline = projection.outline;
    let shapes = match (projection.body, projection.after) {
        // As an earlier feature left the body (mitcad#998).
        // A body no feature up to it set: a lost source.
        (Some(body), Some(after)) => match ctx.body_after(after, body) {
            Some(shape) => vec![(body, shape)],
            None => return Ok(Vec::new()),
        },
        (Some(body), None) => match ctx.body_in(component, body) {
            Ok(shape) => vec![(body, shape)],
            Err(e) if in_position => {
                ctx.warn(format!("{what} {source}: {e}"));
                return Ok(Vec::new());
            }
            Err(e) => return Err(e),
        },
        (None, _) => ctx.bodies_in(component),
    };
    let curves_of = |kernel: &K, shape: &K::Shape, name: &TopoName| match &plane {
        Some(plane) => match name {
            TopoName::Face(face) => kernel
                .section_curves(shape, Some(face), plane)
                .map(|found| found.into_iter().map(|c| c.curve).collect())
                .map_err(|e| format!("{what} {source}: {e}")),
            // Where the plane crosses an edge: points (mitcad#736).
            TopoName::Edge(edge) => kernel
                .section_points(shape, edge, plane)
                .map(|found| found.into_iter().map(Curve3::Point).collect())
                .map_err(|e| format!("{what} {source}: {e}")),
            TopoName::Vertex(_) => Err(format!(
                "{what} {source}: a section's source is a face or an edge"
            )),
        },
        None if outline => projected_curves(kernel, shape, name, direction)
            .map(|(curves, _)| curves)
            .map_err(|e| format!("{what} {source}: {e}")),
        None => kernel
            .curves_of(shape, name)
            .map_err(|e| format!("{what} {source}: {e}")),
    };
    for (uid, shape) in shapes {
        // The whole body as it is seen along the sketch's normal.
        let mut curves = match topo {
            Some(name) => curves_of(ctx.kernel, &shape, name)?,
            None => ctx
                .kernel
                .body_outline(&shape, direction)
                .map_err(|e| format!("{what} {source}: {e}"))?,
        };
        // A source a sketch change renamed is found again (mitcad#272; a
        // section of a face the plane misses is empty too, and the face is
        // then found as it is named).
        if curves.is_empty()
            && let Some(name) = topo
            && let Ok(Some((found, what))) =
                super::renamed::find_name(ctx.kernel, &shape, ctx.cut_walls_on(uid), name)
        {
            curves = curves_of(ctx.kernel, &shape, &found.name)?;
            if !curves.is_empty() {
                super::renamed::taken(ctx, what, name, found);
            }
        }
        // The edges it continues into, joined with it into one curve; a
        // piece gone or no longer joining loses the whole curve.
        if !curves.is_empty() && !projection.chain.is_empty() {
            let mut pieces = std::mem::take(&mut curves);
            for name in &projection.chain {
                pieces.extend(curves_of(ctx.kernel, &shape, name)?);
            }
            if pieces.len() == projection.chain.len() + 1
                && let Some(joined) = project::join_curves(&pieces)
            {
                curves = vec![joined];
            }
        }
        // The part of its one curve the projection takes (mitcad#2921); a
        // source of several curves, or one the part does not fit, gives
        // none (the projection is lost and keeps its last geometry).
        if let Some(part) = projection.part
            && !curves.is_empty()
        {
            curves = match curves.as_slice() {
                [curve] => project::curve_part(curve, part).into_iter().collect(),
                _ => Vec::new(),
            };
            if curves.is_empty() {
                return Ok(curves);
            }
        }
        if !curves.is_empty() {
            return Ok(match moved {
                Some(t) => curves
                    .iter()
                    .map(|c| project::transform_curve(&t, c))
                    .collect(),
                None => curves,
            });
        }
    }
    Ok(Vec::new())
}

/// `curves` (edges as their body stores them) each as the line or circle it
/// runs on ([`Kernel::recognised_curves`], mitcad#7442); empty when all are
/// as they are stored, and from a kernel that does not read them so.
pub(crate) fn recognised<K: Kernel>(kernel: &K, curves: &[Curve3]) -> Vec<Curve3> {
    match kernel.recognised_curves(curves) {
        Ok(read) if read.len() == curves.len() && read != curves => read,
        _ => Vec::new(),
    }
}

/// The curves a new projection takes of an edge, a face or an open edge
/// (`curves`, as the body stores them, in its component's coordinates;
/// `to_sketch` moves them into the sketch's): one that would come in as a
/// spline as the line or circle it runs on (mitcad#7442), as the projection
/// follows it afterwards ([`project::read_curves`]).
pub(crate) fn curves_to_project<K: Kernel>(
    kernel: &K,
    curves: Vec<Curve3>,
    to_sketch: Option<&Transform>,
    frame: &SketchFrame,
) -> Vec<Curve3> {
    let read = recognised(kernel, &curves);
    if read.is_empty() {
        return curves;
    }
    // The frame where the curves are: the choice is the same there.
    let frame = match to_sketch {
        Some(t) => {
            let back = crate::assembly::inverse(t);
            SketchFrame {
                origin: back.apply_point(frame.origin),
                x_axis: back.apply_vector(frame.x_axis),
                y_axis: back.apply_vector(frame.y_axis),
            }
        }
        None => *frame,
    };
    project::read_curves(&curves, &read, &frame, &[], &|_| None)
}

/// What a linked projection's source gives at an evaluation: its curves
/// ([`source_curves`]), those of an edge also as the lines and circles they
/// run on (mitcad#7442), and for a source edge that is gone the edges that
/// may have taken its place (mitcad#1784, [`successor_curves`]). A section,
/// a chain (one curve joined of several) and a part (its fractions are of
/// the curve as it is stored) come as they are.
pub(crate) fn found_source<K: Kernel>(
    projection: &Projection,
    frame: &SketchFrame,
    ctx: &mut super::EvalContext<'_, K>,
) -> Result<project::Found, String> {
    let curves = source_curves(projection, frame, ctx)?;
    let of_edges = matches!(
        projection.source,
        ProjectionSource::Topo(_) | ProjectionSource::FreeEdge(_)
    ) && !projection.section
        && projection.chain.is_empty()
        && projection.part.is_none();
    let recognised = if of_edges {
        recognised(ctx.kernel, &curves)
    } else {
        Vec::new()
    };
    let successors = if curves.is_empty() {
        successor_curves(projection, ctx)
    } else {
        Vec::new()
    };
    Ok(project::Found {
        curves,
        recognised,
        successors,
    })
}

/// The datum a projection of a construction plane, axis or point follows
/// (mitcad#3238), in the sketch's component's coordinates: an origin datum
/// as it is, a construction feature's as it evaluated before the sketch
/// (read for the recompute cache); with a link, the datum of the
/// component the link leads to, moved from there as linked sketches and
/// datums are.
pub(crate) fn linked_datum<K: Kernel>(
    source: crate::sketch::datum_project::DatumSource,
    link: Option<&OccurrenceLink>,
    ctx: &mut super::EvalContext<'_, K>,
) -> Result<crate::datum::Datum, String> {
    use crate::sketch::datum_project::{DatumSource, placed};
    let datum = match source {
        DatumSource::Origin(origin) => origin.datum(),
        DatumSource::Feature(uid) => super::EvalContext::datum(ctx, uid)?,
    };
    let Some(link) = link else {
        return Ok(datum);
    };
    let (component, transform) = ctx.linked(link)?;
    if let Some(uid) = source.feature()
        && let Some(entry) = ctx.env.feature(uid)
        && entry.component != component
    {
        return Err(format!(
            "{} is not in the component where the link {} leads",
            ctx.feature_name(uid),
            link.source
        ));
    }
    Ok(placed(datum, &transform))
}

/// The edges that may have taken the place of a linked projection's
/// source edge that is gone (mitcad#1784): those between the faces it lay
/// between, as their names are now ([`super::projection_successors`]), each
/// with its curves in the sketch's component's coordinates. None for
/// another source, a section, a chain, an outline or a part of an edge
/// (mitcad#2921), and where the body or
/// its link is not there (the source's own lookup says why).
pub(crate) fn successor_curves<K: Kernel>(
    projection: &Projection,
    ctx: &mut super::EvalContext<'_, K>,
) -> Vec<crate::sketch::successor::Successor> {
    let ProjectionSource::Topo(TopoName::Edge(edge)) = &projection.source else {
        return Vec::new();
    };
    if projection.section
        || projection.outline
        || !projection.chain.is_empty()
        || projection.part.is_some()
    {
        return Vec::new();
    }
    let (component, moved) = match &projection.link {
        Some(link) => match ctx.linked(link) {
            Ok((component, t)) => (component, Some(t)),
            Err(_) => return Vec::new(),
        },
        None => (ctx.component(), None),
    };
    let shapes = match (projection.body, projection.after) {
        (Some(body), Some(after)) => match ctx.body_after(after, body) {
            Some(shape) => vec![(body, shape)],
            None => return Vec::new(),
        },
        (Some(body), None) => match ctx.body_in(component, body) {
            Ok(shape) => vec![(body, shape)],
            Err(_) => return Vec::new(),
        },
        (None, _) => ctx.bodies_in(component),
    };
    let mut out = Vec::new();
    for (_, shape) in shapes {
        for name in super::projection_successors::successor_edges(ctx.kernel, &shape, edge) {
            let curves = match ctx.kernel.curves_of(&shape, &TopoName::Edge(name.clone())) {
                Ok(curves) if !curves.is_empty() => curves,
                _ => continue,
            };
            // As the lines and circles they run on: only those take the
            // place of a line, a circle or an arc (mitcad#7442).
            let read = recognised(ctx.kernel, &curves);
            let curves = if read.is_empty() { curves } else { read };
            let curves = match &moved {
                Some(t) => curves
                    .iter()
                    .map(|c| project::transform_curve(t, c))
                    .collect(),
                None => curves,
            };
            out.push(crate::sketch::successor::Successor {
                name: name.to_string(),
                curves,
            });
        }
    }
    out
}

/// The model curve of another sketch's curve or point (mitcad#904; a 3D
/// sketch's too, mitcad#1543), where that sketch has it now, in this
/// sketch's component's coordinates (moved there from another component's
/// by `link`); none when the sketch no longer has the entity: the
/// projection is lost and keeps its last geometry, as one of a body edge
/// that is gone.
fn sketch_entity_curves<K: Kernel>(
    entity: &SketchEntityRef,
    link: Option<&OccurrenceLink>,
    ctx: &mut super::EvalContext<'_, K>,
) -> Result<Vec<Curve3>, String> {
    let curve = super::spatial_sketch::sketch_entity_geometry(ctx, *entity)
        .map_err(|e| format!("projection of {entity}: {e}"))?;
    let Some(curve) = curve else {
        return Ok(Vec::new());
    };
    Ok(match link {
        Some(link) => {
            let (_, t) = ctx
                .linked(link)
                .map_err(|e| format!("projection of {entity}: {e}"))?;
            vec![project::transform_curve(&t, &curve)]
        }
        None => vec![curve],
    })
}

/// A sketch's curve or point in its component's coordinates, where its
/// evaluation solved it; None when the sketch has no such entity.
pub(crate) fn sketch_entity_curve(
    output: &SketchOutput,
    entity: crate::sketch::Ref,
) -> Option<Curve3> {
    // A sketch on a curved face's: on the face (mitcad#1768).
    if let Some(development) = &output.developed {
        return match entity {
            crate::sketch::Ref::Point(id) => output
                .solved
                .points
                .get(&id)
                .map(|p| Curve3::Point(development.point(*p))),
            crate::sketch::Ref::Curve(id) => output
                .solved
                .curves
                .get(&id)
                .map(|c| super::developed::curve3(development, c)),
            // A line's or an arc's midpoint (mitcad#3356).
            crate::sketch::Ref::Mid(id) => output
                .solved
                .curves
                .get(&id)
                .and_then(|c| c.middle())
                .map(|p| Curve3::Point(development.point(p))),
            // A handle's tip (mitcad#6707).
            crate::sketch::Ref::Tip(h) => {
                crate::sketch::spline_handles::handle_tip(&output.solved.fit_handles, h)
                    .map(|p| Curve3::Point(development.point(p)))
            }
        };
    }
    match entity {
        crate::sketch::Ref::Point(id) => output
            .solved
            .points
            .get(&id)
            .map(|p| Curve3::Point(output.frame.point(*p))),
        crate::sketch::Ref::Curve(id) => output
            .solved
            .curves
            .get(&id)
            .map(|c| super::path::curve3(&output.frame, c)),
        crate::sketch::Ref::Mid(id) => output
            .solved
            .curves
            .get(&id)
            .and_then(|c| c.middle())
            .map(|p| Curve3::Point(output.frame.point(p))),
        crate::sketch::Ref::Tip(h) => {
            crate::sketch::spline_handles::handle_tip(&output.solved.fit_handles, h)
                .map(|p| Curve3::Point(output.frame.point(p)))
        }
    }
}

/// The frame of a face plane from the bodies before the sketch.
pub(crate) fn face_frame<K: Kernel>(
    plane: &SketchPlane,
    ctx: &mut super::EvalContext<'_, K>,
) -> Result<SketchFrame, String> {
    let SketchPlane::Face { face, body, placed } = plane else {
        // A curved face's sketch has its development (mitcad#1768), a 3D
        // sketch's support is a plane.
        return Err("the sketch plane must be a plane or a planar face".to_owned());
    };
    let shapes = match body {
        Some(body) => vec![(*body, ctx.body(*body)?)],
        None => ctx.bodies(),
    };
    let SketchFace {
        body,
        found,
        renamed,
        moved,
        ..
    } = sketch_face(ctx.kernel, ctx.cut_walls(), face, shapes)?;
    match (&moved, &found, renamed) {
        (Some(moved), ..) => ctx.warn(moved.clone()),
        (None, Some(found), Some(cause)) => ctx.found_renamed("face", face, found, cause),
        (None, ..) => {}
    }
    let face = GeomRef::Face {
        body,
        face: found.unwrap_or_else(|| (**face).clone()),
    };
    let plane = ctx
        .plane(&face)
        .map_err(|e| format!("the sketch plane: {e}"))?;
    // The frame it had when the sketch was placed, carried onto the face as
    // it is now (mitcad#2409).
    Ok(match placed {
        Some(placed) => plane.carry(placed),
        None => plane.frame(),
    })
}

/// The features and the body an origin chosen on a sketch's plane is found
/// from (mitcad#3204), added to `references`.
pub(crate) fn origin_references(
    origin: &crate::sketch::origin::SketchOrigin,
    references: &mut References,
) {
    references.features.extend(origin.features());
    if let Some(body) = origin.body() {
        references.body(body);
    }
}

/// Checks an origin chosen on a sketch's plane against the timeline
/// (mitcad#3204): made before the sketch, a construction point when it is a
/// construction feature.
pub(crate) fn check_origin(
    origin: &crate::sketch::origin::SketchOrigin,
    ctx: &CheckContext<'_>,
) -> Result<(), String> {
    for feature in origin.features() {
        ctx.feature(feature)
            .map_err(|e| format!("the sketch's origin: {e}"))?;
    }
    if let Some(body) = origin.body() {
        ctx.body(body)
            .map_err(|e| format!("the sketch's origin: {e}"))?;
    }
    if let crate::sketch::origin::SketchOrigin::Point(uid) = origin {
        let entry = ctx.feature(*uid)?;
        if datum_kind(&entry.def) != Some(DatumKind::Point) {
            return Err(format!(
                "the sketch's origin: {} ({uid}) is not a construction point",
                entry.name
            ));
        }
    }
    Ok(())
}

/// The plane's frame `plane` moved to the origin chosen on it (mitcad#3204,
/// `mitcad_sketch::origin`): the point found where it is now, projected
/// onto the plane. A point that is not found any more fails the sketch
/// with the reason, in words.
pub(crate) fn chosen_origin<K: Kernel>(
    def: &SketchDef,
    origin: &crate::sketch::origin::SketchOrigin,
    plane: &SketchFrame,
    ctx: &mut super::EvalContext<'_, K>,
) -> Result<SketchFrame, String> {
    use crate::sketch::origin::SketchOrigin;
    let point = match origin {
        SketchOrigin::FaceCenter => face_center(def, plane, ctx),
        SketchOrigin::Vertex { vertex, body } => ctx.point(&GeomRef::Vertex {
            body: *body,
            vertex: vertex.clone(),
        }),
        SketchOrigin::Edge { edge, body } => ctx.point(&GeomRef::Edge {
            body: *body,
            edge: edge.clone(),
        }),
        SketchOrigin::Point(uid) => ctx.point(&GeomRef::Datum(*uid)),
    };
    match point {
        Ok(point) => Ok(crate::sketch::origin::moved_to(plane, point)),
        Err(error) => {
            let inner = crate::notice::FeatureError::from_text(&error);
            let said = &inner.message;
            let message = match origin {
                SketchOrigin::FaceCenter => {
                    format!("the face's center chosen as the sketch's origin is not found: {said}")
                }
                SketchOrigin::Vertex { .. } => {
                    format!("the vertex chosen as the sketch's origin is not found: {said}")
                }
                SketchOrigin::Edge { .. } => {
                    format!("the edge chosen as the sketch's origin is not found: {said}")
                }
                SketchOrigin::Point(_) => format!(
                    "the construction point chosen as the sketch's origin is not found: {said}"
                ),
            };
            Err(crate::notice::FeatureError::new(message)
                .with_places(inner.places.clone())
                .with_detail(format!("the sketch's origin: {}", inner.agent_text()))
                .text())
        }
    }
}

/// The centre of the planar face a sketch lies on (mitcad#3204): the
/// middle of the face's outline along the plane's axes, in the sketch's
/// coordinates (another component's face moved into them, mitcad#100).
fn face_center<K: Kernel>(
    def: &SketchDef,
    plane: &SketchFrame,
    ctx: &mut super::EvalContext<'_, K>,
) -> Result<[f64; 3], String> {
    let SketchPlane::Face { face, body, .. } = &def.plane else {
        return Err("only a planar face has a center".to_owned());
    };
    let (shapes, to_sketch) = match &def.plane_link {
        Some(link) => {
            let (component, to_sketch) = ctx.linked(link)?;
            let shapes = match body {
                Some(body) => vec![(*body, ctx.body_in(component, *body)?)],
                None => ctx.bodies_in(component),
            };
            (shapes, to_sketch)
        }
        None => {
            let shapes = match body {
                Some(body) => vec![(*body, ctx.body(*body)?)],
                None => ctx.bodies(),
            };
            (shapes, Transform::IDENTITY)
        }
    };
    // Found as the plane found it (its frame told what it took).
    let SketchFace { shape, found, .. } = sketch_face(ctx.kernel, ctx.cut_walls(), face, shapes)?;
    let name = found.unwrap_or_else(|| (**face).clone());
    let curves: Vec<Curve3> = ctx
        .kernel
        .face_boundary(&shape, &name)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(_, curve)| curve)
        .collect();
    let points: Vec<[f64; 3]> = super::mortise_tenon::outline_points(&curves)
        .into_iter()
        .map(|p| to_sketch.apply_point(p))
        .collect();
    crate::sketch::origin::extent_middle(plane, &points)
        .ok_or_else(|| "the face has no edges to find its center from".to_owned())
}

/// The body among `shapes` that has the face: exactly one must. A face a
/// sketch change renamed is found again (`renamed.rs`, mitcad#272): then
/// also the name it has now, with what a warning says of it
/// (`Again::cause`).
#[allow(clippy::type_complexity)]
pub(crate) fn face_body<K: Kernel>(
    kernel: &K,
    walls: CutWalls<'_>,
    face: &FaceName,
    shapes: Vec<(BodyUid, K::Shape)>,
) -> Result<(BodyUid, K::Shape, Option<Again<FaceName>>), String> {
    let several = || format!("plane {face}: the face is on several bodies; name the body");
    let mut found = None;
    let mut missing = Vec::new();
    for (uid, shape) in shapes {
        let count = kernel
            .count_faces(&shape, face)
            .map_err(|e| format!("plane {face}: {e}"))?;
        if count > 0 {
            if found.is_some() {
                return Err(several());
            }
            found = Some((uid, shape, None));
        } else {
            missing.push((uid, shape));
        }
    }
    if let Some(found) = found {
        return Ok(found);
    }
    let mut ambiguous = None;
    for (uid, shape) in missing {
        match super::renamed::face_again(kernel, &shape, walls.on(uid), face) {
            Ok(Some(renamed)) => {
                if found.is_some() {
                    return Err(several());
                }
                found = Some((uid, shape, Some(renamed)));
            }
            // A part of a larger face since a join: a plane reads the face's
            // plane alone (W-768).
            Err(super::renamed::Lost::Part(part)) => {
                if found.is_some() {
                    return Err(several());
                }
                if let TopoName::Face(name) = part.whole {
                    let cause = Some(Cause::Joined);
                    found = Some((uid, shape, Some(Again { name, cause })));
                }
            }
            Err(super::renamed::Lost::Ambiguous(message)) => ambiguous = Some(message),
            _ => {}
        }
    }
    match (found, ambiguous) {
        (Some(found), _) => Ok(found),
        (None, Some(message)) => Err(format!("plane {message}")),
        (None, None) => Err(format!(
            "plane {face}: the face does not exist at this point of the timeline"
        )),
    }
}

/// The face a sketch on a planar face lies on, as [`sketch_face`] finds it.
pub(crate) struct SketchFace<S> {
    pub body: BodyUid,
    pub shape: S,
    /// The face's name now, when it is not the stored one.
    pub found: Option<FaceName>,
    /// Why the stored name finds nothing, which `found_renamed` tells
    /// (mitcad#272); None where MitCad's own naming changed
    /// (`Again::cause`, mitcad#7258) or `moved` says why.
    pub renamed: Option<Cause>,
    /// In words, why the sketch lies on another face than the stored name
    /// names (a piece of it, or the whole face of a piece); else None.
    pub moved: Option<String>,
}

/// The face of a sketch on a planar face ([`face_body`]), followed where a
/// change of an earlier feature split it or joined it again (mitcad#2351):
/// a face now split into pieces that do not lie in one plane (a symmetric
/// draft whose fixed plane now crosses it) gives its largest planar piece,
/// the piece most of the face is on; a piece (`…#k`) of a face that is no
/// longer split gives the whole face. Either way `moved` says so. Pieces
/// that lie in one plane stay as they are: the plane is theirs.
pub(crate) fn sketch_face<K: Kernel>(
    kernel: &K,
    walls: CutWalls<'_>,
    face: &FaceName,
    shapes: Vec<(BodyUid, K::Shape)>,
) -> Result<SketchFace<K::Shape>, String> {
    // A modelled thread's flat end that is part of the body's end face now,
    // its name gone or a curved piece's (mitcad#7056).
    let thread_end = |body: BodyUid, shape: &K::Shape| {
        super::thread_ends::flat_end(kernel, shape, face).map(|end| SketchFace {
            body,
            shape: shape.clone(),
            found: Some(end),
            renamed: Some(Cause::Renamed(face.feature)),
            moved: None,
        })
    };
    let (body, shape, found) = match face_body(kernel, walls, face, shapes.clone()) {
        Ok(found) => found,
        Err(error) => {
            let mut ends = shapes.iter().filter_map(|(uid, s)| thread_end(*uid, s));
            if let (Some(end), None) = (ends.next(), ends.next()) {
                return Ok(end);
            }
            return whole_face(kernel, walls, face, shapes).ok_or(error);
        }
    };
    let (found, renamed) = match found {
        Some(Again { name, cause }) => (Some(name), cause),
        None => (None, None),
    };
    let name = found.clone().unwrap_or_else(|| face.clone());
    if super::renamed::thread_piece(face)
        && !matches!(
            kernel.face_geometry(&shape, &name),
            Ok(crate::datum::SurfaceGeometry::Plane { .. }) | Err(KernelError::Unsupported(_))
        )
        && let Some(end) = thread_end(body, &shape)
    {
        return Ok(end);
    }
    let pieces = kernel.count_faces(&shape, &name).unwrap_or(1);
    // Pieces on one surface share its geometry; pieces on several do not.
    let apart = pieces > 1
        && matches!(
            kernel.face_geometry(&shape, &name),
            Err(error) if !matches!(error, KernelError::Unsupported(_))
        );
    let piece = if apart {
        kernel
            .faces(&shape)
            .ok()
            .and_then(|faces| largest_piece(&faces, &name))
    } else {
        None
    };
    Ok(match piece {
        Some((piece, count)) => SketchFace {
            body,
            shape,
            moved: Some(format!(
                "face {name} is split into {count} pieces that do not lie in one plane; the \
                 sketch lies on the largest, {piece} (Redefine Sketch Plane puts it on another)"
            )),
            found: Some(piece),
            renamed: None,
        },
        // One face, pieces in one plane, or no planar piece (the plane's
        // own error then says why).
        None => SketchFace {
            body,
            shape,
            found,
            renamed,
            moved: None,
        },
    })
}

/// The whole face of a piece name (`…#k`) whose face is no longer split:
/// the name without its piece numbers, where it finds exactly one face.
fn whole_face<K: Kernel>(
    kernel: &K,
    walls: CutWalls<'_>,
    face: &FaceName,
    shapes: Vec<(BodyUid, K::Shape)>,
) -> Option<SketchFace<K::Shape>> {
    let mut whole = face.clone();
    while whole.split.pop().is_some() {
        let Ok((body, shape, found)) = face_body(kernel, walls, &whole, shapes.clone()) else {
            continue;
        };
        let name = found.map_or_else(|| whole.clone(), |found| found.name);
        if kernel.count_faces(&shape, &name).ok() == Some(1) {
            return Some(SketchFace {
                body,
                shape,
                moved: Some(format!(
                    "face {face} is no longer split; the sketch lies on the whole face {name}"
                )),
                found: Some(name),
                renamed: None,
            });
        }
    }
    None
}

/// The largest planar face of `faces` that is a piece of `name` (named
/// `name#k`, or deeper), with the number of faces its pieces are; of pieces
/// of the same area the first by piece number. None without a planar piece.
fn largest_piece(faces: &[crate::kernel::FaceInfo], name: &FaceName) -> Option<(FaceName, usize)> {
    let mut count = 0;
    let mut best: Option<(f64, FaceName)> = None;
    for info in faces {
        let Some(piece) = info
            .names
            .iter()
            .filter_map(|n| n.parse::<FaceName>().ok())
            .find(|n| n.matches(name) && n.split.len() > name.split.len())
        else {
            continue;
        };
        count += 1;
        if info.surface != "plane" {
            continue;
        }
        let larger = best.as_ref().is_none_or(|(area, held)| {
            let margin = 1e-9 * area.abs().max(1.0);
            info.area > area + margin
                || ((info.area - area).abs() <= margin && piece.split < held.split)
        });
        if larger {
            best = Some((info.area, piece));
        }
    }
    best.map(|(_, piece)| (piece, count))
}

/// The frame of a plane of another component (mitcad#100): found there and
/// moved into the sketch's coordinates. An origin or construction plane
/// keeps its own axes; a face gets the frame every planar face gets
/// ([`SketchPlane::face_frame`]), in the sketch's coordinates; the frame it
/// had when the sketch was placed (mitcad#2409) is in them too.
pub(crate) fn linked_frame<K: Kernel>(
    plane: &SketchPlane,
    link: &OccurrenceLink,
    ctx: &mut super::EvalContext<'_, K>,
) -> Result<SketchFrame, String> {
    let (component, to_sketch): (_, Transform) = ctx
        .linked(link)
        .map_err(|e| format!("the sketch plane: {e}"))?;
    if let Some(frame) = plane.origin_frame() {
        return Ok(to_sketch.apply_frame(&frame));
    }
    match plane {
        SketchPlane::Construction(uid) => {
            Ok(to_sketch.apply_frame(&ctx.datum_plane(*uid)?.frame()))
        }
        SketchPlane::Face { face, body, placed } => {
            let shapes = match body {
                Some(body) => vec![(*body, ctx.body_in(component, *body)?)],
                None => ctx.bodies_in(component),
            };
            let SketchFace {
                shape,
                found,
                renamed,
                moved,
                ..
            } = sketch_face(ctx.kernel, ctx.cut_walls(), face, shapes)?;
            match (&moved, &found, renamed) {
                (Some(moved), ..) => ctx.warn(moved.clone()),
                (None, Some(found), Some(cause)) => ctx.found_renamed("face", face, found, cause),
                (None, ..) => {}
            }
            match ctx
                .kernel
                .face_geometry(&shape, found.as_ref().unwrap_or(&**face))
                .map_err(|e| {
                    format!(
                        "the sketch plane: {}",
                        crate::notice::about_place(
                            crate::notice::NoticePlace::face(face.to_string()),
                            &e.to_string(),
                        )
                    )
                })? {
                crate::datum::SurfaceGeometry::Plane { origin, normal } => {
                    Ok(SketchPlane::face_frame_placed(
                        to_sketch.apply_point(origin),
                        to_sketch.apply_vector(normal),
                        placed.as_deref(),
                    ))
                }
                other => Err(format!(
                    "the sketch plane: face {face} is not planar ({})",
                    other.kind()
                )),
            }
        }
        SketchPlane::Developed { .. } => {
            Err("a sketch on a curved face lies on a face of its own component".to_owned())
        }
        SketchPlane::Xy | SketchPlane::Xz | SketchPlane::Yz => {
            unreachable!("origin planes have a frame")
        }
    }
}

#[cfg(test)]
mod piece_tests {
    use super::largest_piece;
    use crate::kernel::FaceInfo;
    use crate::topo::FaceName;

    fn info(names: &[&str], surface: &str, area: f64) -> FaceInfo {
        FaceInfo {
            names: names.iter().map(|n| (*n).to_owned()).collect(),
            surface: surface.to_owned(),
            area,
        }
    }

    fn name(text: &str) -> FaceName {
        text.parse().expect("a face name")
    }

    #[test]
    fn the_largest_planar_piece_of_a_split_face_is_taken() {
        let side = "F2:side(c2[c1,c3])";
        let faces = [
            info(&["F2:end(r{c1})"], "plane", 900.0),
            info(&[&format!("{side}#0")], "plane", 120.0),
            info(&[&format!("{side}#1")], "plane", 380.0),
        ];
        assert_eq!(
            largest_piece(&faces, &name(side)),
            Some((name(&format!("{side}#1")), 2))
        );
        // Pieces of the same area: the first by number.
        let even = [
            info(&[&format!("{side}#1")], "plane", 250.0),
            info(&[&format!("{side}#0")], "plane", 250.0),
        ];
        assert_eq!(
            largest_piece(&even, &name(side)),
            Some((name(&format!("{side}#0")), 2))
        );
        // A curved piece is counted but not taken; no planar piece, none.
        let curved = [
            info(&[&format!("{side}#0")], "cone", 900.0),
            info(&[&format!("{side}#1")], "plane", 100.0),
        ];
        assert_eq!(
            largest_piece(&curved, &name(side)),
            Some((name(&format!("{side}#1")), 2))
        );
        assert_eq!(largest_piece(&curved[..1], &name(side)), None);
        // Another face is no piece of it.
        assert_eq!(largest_piece(&faces[..1], &name(side)), None);
    }
}
