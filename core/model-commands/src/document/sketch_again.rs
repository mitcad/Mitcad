// SPDX-License-Identifier: MIT
//! Project Sketch Again (mitcad#4678, GitHub mitcad/Mitcad#1615): a whole
//! sketch projected into a later sketch, of the same component or another
//! one (a parent's master sketch in a child's sketch, a sibling's sketch),
//! brought up to date with that sketch in one undo step.
//!
//! A whole sketch projected is one linked projection per curve of it
//! ([`Document::project_sketch_geometry`]). Evaluation already follows a
//! curve that changes; what it cannot know is a curve added to the sketch
//! after it was projected, and a curve taken out of it leaves its last
//! geometry with a warning. Project Sketch Again compares the projections
//! with the sketch's curves as they are now (as evaluated before the sketch
//! that uses them, the only place a source can be):
//!
//! - a curve with a projection that follows it is unchanged;
//! - a curve with a projection that no longer follows it is projected anew
//!   (updated), as Project Again does, its ids and constraints kept where
//!   they map;
//! - a curve without a projection is projected (added), linked, through the
//!   same occurrence link as the others;
//! - a projection whose curve is gone is taken out (missing): its entities
//!   go, those something still needs stay as construction references.
//!
//! Another earlier sketch can take the projected sketch's place
//! (`replacement`): its curves are mapped onto the projections by geometry
//! (the old outline laid over the new one, as Project Again maps curves,
//! [`crate::sketch::whole_again::match_projections`]); a projection that
//! maps for sure takes the replacement's curve as its source and is
//! projected anew from it, one that does not (`unsure`) is taken out as a
//! missing one, and the replacement's curves nothing maps to are added.
//!
//! The link is never chosen for the user: a sketch that projects the same
//! sketch through two occurrences (a component placed twice) names the one
//! to refresh (`occurrence`), and the refresh keeps it. A later sketch, the
//! sketch itself and a sketch that uses it are refused with the reason.

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::BTreeSet;

use super::{Document, EditReport, ModelError, PushGroup, invalid, push_group};
use crate::features::FeatureDef;
use crate::ids::{FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::sketch::again::ProjectedAgain;
use crate::sketch::project::{Projected, SourceCurves};
use crate::sketch::{ProjectionSource, Ref, SketchEntityRef};

/// What Project Sketch Again did ([`Document::project_sketch_again`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SketchAgain {
    /// The sketch the projections follow now: the replacement, or the
    /// sketch projected before.
    pub source: Option<FeatureUid>,
    /// The source's curves that had no projection, each with the entities
    /// it became.
    pub added: Vec<(Ref, Vec<Ref>)>,
    /// The projections projected anew, each by its source's curve: those
    /// that no longer followed it, or that a replacement's curve took the
    /// place of.
    pub updated: Vec<(Ref, ProjectedAgain)>,
    /// The source's curves whose projections followed them and stay as
    /// they are.
    pub unchanged: Vec<Ref>,
    /// The projections taken out, each by the curve it was of: its curve is
    /// gone, or no curve of the replacement maps to it for sure.
    pub missing: Vec<(Ref, ProjectedAgain)>,
    /// Of `missing`: the curves of the projected sketch that no curve of
    /// the replacement could be mapped to for sure.
    pub unsure: Vec<Ref>,
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait SketchAgainCommands<K: Kernel> {
    /// Project Sketch Again (mitcad#4678): the linked projections of the
    /// whole sketch `source` in `sketch`, those through the occurrence
    /// path `occurrence` when given (needed when the sketch projects
    /// `source` through more than one), brought up to date with `source`,
    /// or with `replacement` in its place, as the module documentation
    /// says; one undo step. Refused when the sketch has no such linked
    /// projection, and for a replacement that comes after the sketch, is
    /// the sketch, uses it, does not evaluate, or is in another component
    /// than the projected sketch.
    fn project_sketch_again(
        &mut self,
        sketch: FeatureUid,
        source: FeatureUid,
        replacement: Option<FeatureUid>,
        occurrence: Option<&[OccurrenceUid]>,
    ) -> Result<(SketchAgain, EditReport), ModelError>;
}

impl<K: Kernel> SketchAgainCommands<K> for Document<K> {
    fn project_sketch_again(
        &mut self,
        sketch: FeatureUid,
        source: FeatureUid,
        replacement: Option<FeatureUid>,
        occurrence: Option<&[OccurrenceUid]>,
    ) -> Result<(SketchAgain, EditReport), ModelError> {
        let fail = |plain: &str, detail: String| invalid(crate::notice::said(plain, detail));
        let position = self.state.require(sketch)?;
        let FeatureDef::Sketch(def) = &self.state.features[position].def else {
            return Err(fail(
                "only a sketch's projections can be projected again",
                format!("{sketch} is not a sketch"),
            ));
        };
        // Its linked projections of the sketch's curves (a whole sketch
        // projected gives its curves; a point projected on its own stays as
        // it is), through the occurrence asked.
        let of_source = |p: &crate::sketch::Projection| {
            p.source
                .sketch()
                .is_some_and(|e| e.sketch == source && matches!(e.entity, Ref::Curve(_)))
        };
        let through = |p: &crate::sketch::Projection| match occurrence {
            Some(path) => p
                .link
                .as_ref()
                .map_or(path.is_empty(), |l| l.source.0.as_slice() == path),
            None => true,
        };
        let records: Vec<usize> = def
            .projections
            .iter()
            .enumerate()
            .filter(|(_, p)| of_source(p) && through(p))
            .map(|(k, _)| k)
            .collect();
        if records.is_empty() {
            if def.unlinked_projections.iter().any(of_source) {
                return Err(fail(
                    "Projection Link is off for the projected sketch: turn it on to project the \
                     sketch again",
                    format!("the projections of {source} in {sketch} are not linked"),
                ));
            }
            return Err(fail(
                "the sketch has no linked projection of that sketch",
                format!("{sketch} has no linked projection of {source}"),
            ));
        }
        let links: Vec<&Option<crate::links::OccurrenceLink>> =
            records.iter().map(|k| &def.projections[*k].link).collect();
        if links.iter().any(|l| *l != links[0]) {
            return Err(fail(
                "the sketch projects that sketch through more than one occurrence: pick the \
                 projected geometry of the one to project again",
                format!("{sketch} projects {source} through more than one occurrence link"),
            ));
        }
        let link = links[0].clone();
        // The projections' entity names before, and which curve of the
        // projected sketch each is of.
        let recorded: Vec<(usize, Ref)> = records
            .iter()
            .filter_map(|k| def.projections[*k].source.sketch().map(|e| (*k, e.entity)))
            .collect();
        // All their curves construction geometry (Project with Construction
        // on, mitcad#2786): the added ones come so too.
        let mut curves = recorded
            .iter()
            .flat_map(|(k, _)| def.projections[*k].entities.iter())
            .filter_map(|r| def.entity(r.uid()))
            .filter(|e| !e.is_point())
            .peekable();
        let construction = curves.peek().is_some() && curves.all(|e| e.construction);
        // The sketch the projections are to follow, where it may be.
        let now = replacement.unwrap_or(source);
        self.check_sketch_source(sketch, source, now)?;
        let target = self.projection_target_through(sketch, link.clone(), &|e| {
            fail("the projected sketch cannot be reached from this sketch", e)
        })?;
        if self.state.features[self.state.require(now)?].component != target.from {
            return Err(fail(
                "the replacement is a sketch of another component than the projected sketch: \
                 pick a sketch of that component, or project the replacement as a new projection",
                format!("{now} is not in the component of {source}"),
            ));
        }
        let picked = self.sketch_curves_to_project(now, None).ok_or_else(|| {
            fail(
                "the sketch to follow does not evaluate; its curves cannot be projected",
                format!("{now} does not evaluate"),
            )
        })?;
        let groups: Vec<SourceCurves> = picked
            .into_iter()
            .filter_map(|(entity, curve)| {
                Some(SourceCurves {
                    source: Some(ProjectionSource::Sketch(SketchEntityRef {
                        sketch: now,
                        entity,
                    })),
                    chain: Vec::new(),
                    curves: vec![curve?],
                    outline: false,
                })
            })
            .collect();
        let entity_of = |g: &SourceCurves| -> Option<Ref> {
            g.source.as_ref().and_then(|s| s.sketch()).map(|e| e.entity)
        };
        let projected: Vec<Vec<Projected>> =
            self.projected_groups(sketch, &target.frame, &groups, target.to_sketch.as_ref());
        // Which of the curves each projection is of now.
        let def = match &self.state.features[position].def {
            FeatureDef::Sketch(def) => def,
            _ => unreachable!("checked above"),
        };
        let same = now == source;
        let matched: Vec<Option<usize>> = if same {
            recorded
                .iter()
                .map(|(_, entity)| {
                    groups
                        .iter()
                        .position(|g| entity_of(g) == Some(*entity))
                        .filter(|i| !projected[*i].is_empty())
                })
                .collect()
        } else {
            let olds: Vec<usize> = recorded.iter().map(|(k, _)| *k).collect();
            crate::sketch::whole_again::match_projections(def, &olds, &projected)
                .into_iter()
                .map(|i| i.filter(|i| !projected[*i].is_empty()))
                .collect()
        };
        // Those that do not follow their curves now (the last evaluation's
        // reports), which a refresh of the same sketch projects anew.
        let stale: BTreeSet<usize> = self
            .sketch_output(sketch)
            .map(|o| {
                o.follow
                    .iter()
                    .filter(|r| r.kept || r.lost || !r.unfollowed.is_empty() || !r.stale.is_empty())
                    .map(|r| r.projection)
                    .collect()
            })
            .unwrap_or_default();
        let taken: BTreeSet<usize> = matched.iter().flatten().copied().collect();
        let added: Vec<usize> = (0..groups.len())
            .filter(|i| !taken.contains(i) && !projected[*i].is_empty())
            .collect();
        let how = PushGroup {
            body: None,
            link: &link,
            linked: true,
            keep_source: false,
            section: false,
            automatic: false,
            construction,
            source_sketch: Some(now),
        };
        let (done, report) =
            self.edit_sketch(sketch, "Project Sketch Again in {sketch}", |edit| {
                let mut done = SketchAgain {
                    source: Some(now),
                    ..SketchAgain::default()
                };
                let mut missing: Vec<(usize, Ref)> = Vec::new();
                for ((k, entity), to) in recorded.iter().zip(&matched) {
                    let Some(i) = to else {
                        if !same {
                            done.unsure.push(*entity);
                        }
                        missing.push((*k, *entity));
                        continue;
                    };
                    let new_entity = entity_of(&groups[*i]).unwrap_or(*entity);
                    if same && !stale.contains(k) {
                        done.unchanged.push(new_entity);
                        continue;
                    }
                    let source = ProjectionSource::Sketch(SketchEntityRef {
                        sketch: now,
                        entity: new_entity,
                    });
                    let again = edit.project_onto(*k, source, projected[*i].clone())?;
                    done.updated.push((new_entity, again));
                }
                for i in &added {
                    let entity = entity_of(&groups[*i]);
                    let refs = push_group(edit, groups[*i].clone(), &projected[*i], &how);
                    if let Some(entity) = entity {
                        done.added.push((entity, refs));
                    }
                }
                let ks: Vec<usize> = missing.iter().map(|(k, _)| *k).collect();
                let dropped = edit.drop_projections(&ks)?;
                done.missing = missing
                    .into_iter()
                    .map(|(_, entity)| entity)
                    .zip(dropped)
                    .collect();
                Ok(done)
            })?;
        Ok((done, report))
    }
}

/// This crate's own part of the methods above.
pub(crate) trait SketchAgainOps<K: Kernel> {
    /// Whether `now` may be the sketch a projection in `sketch` follows in
    /// place of `source` (Project Sketch Again, mitcad#4678): a planar or
    /// 3D sketch other than `sketch`, before it in the timeline, that does
    /// not use it (no projection of its geometry, directly or through
    /// other sketches); the refusal in words, with what the user can do.
    fn check_sketch_source(
        &self,
        sketch: FeatureUid,
        source: FeatureUid,
        now: FeatureUid,
    ) -> Result<(), ModelError>;

    /// Whether the sketch `from` uses the geometry of `sketch`: a
    /// projection of it, or of a sketch that uses it.
    fn sketch_uses(&self, from: FeatureUid, sketch: FeatureUid) -> bool;
}

impl<K: Kernel> SketchAgainOps<K> for Document<K> {
    fn check_sketch_source(
        &self,
        sketch: FeatureUid,
        source: FeatureUid,
        now: FeatureUid,
    ) -> Result<(), ModelError> {
        let fail = |plain: &str, detail: String| invalid(crate::notice::said(plain, detail));
        if now == sketch {
            return Err(fail(
                "a sketch does not follow its own geometry: pick an earlier sketch",
                format!("{now} is the sketch itself"),
            ));
        }
        let at = self.state.require(now)?;
        let entry = &self.state.features[at];
        if !matches!(
            entry.def,
            FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_)
        ) {
            return Err(fail(
                "only a sketch can be followed: pick an earlier sketch",
                format!("{now} is not a sketch"),
            ));
        }
        if self.sketch_uses(now, sketch) {
            return Err(fail(
                "the sketch to follow uses this sketch's geometry, which would make a loop: pick a \
                 sketch that does not use it",
                format!("{now} uses the geometry of {sketch}"),
            ));
        }
        if at > self.state.require(sketch)? {
            let plain = if now == source {
                "the projected sketch now comes after this sketch in the timeline: move it back \
                 before this sketch, or move this sketch after it, where what they use allows it"
            } else {
                "a sketch later in the timeline cannot be followed: edit the earlier sketch, or \
                 move one of the two in the timeline where what they use allows it"
            };
            return Err(fail(plain, format!("{now} comes after {sketch}")));
        }
        Ok(())
    }

    fn sketch_uses(&self, from: FeatureUid, sketch: FeatureUid) -> bool {
        let mut seen: BTreeSet<FeatureUid> = BTreeSet::new();
        let mut todo = vec![from];
        while let Some(at) = todo.pop() {
            if !seen.insert(at) {
                continue;
            }
            let Ok(position) = self.state.require(at) else {
                continue;
            };
            let FeatureDef::Sketch(def) = &self.state.features[position].def else {
                continue;
            };
            for p in def.projections.iter().chain(&def.unlinked_projections) {
                if let Some(e) = p.source.sketch() {
                    if e.sketch == sketch {
                        return true;
                    }
                    todo.push(e.sketch);
                }
            }
        }
        false
    }
}
