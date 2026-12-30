// SPDX-License-Identifier: MIT
//! Keep as Placement (mitcad#6688): a Move of components
//! (`move_occurrence`) taken out of the timeline, the place it gives each
//! occurrence kept as the occurrence's own placement
//! ([`Document::fold_occurrence_move`]). Nothing moves on screen: the
//! features after the Move find the occurrences where it put them.
//!
//! The features before the Move see the occurrences at their own
//! placements, so they would see them moved after the fold. The fold is
//! refused, naming them, when one of them depends on such a placement: a
//! joint, a constraint set or a rigid group of the occurrence, a cut that
//! reaches from one component into another, geometry linked from another
//! component, a pattern of components ([`uses_place`]). A placement that
//! cancels out is no such dependence: what is built inside the moved
//! component from its own geometry goes with it.

use std::collections::BTreeSet;

use super::{DocState, Document, ModelError, invalid};
use crate::assembly::{Assembly, solved_placement};
use crate::features::{FeatureDef, FeatureEntry, PlacementChange, component_pattern};
use crate::ids::{FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::links::{OccurrenceLinkExt, apart};
use crate::recompute::{FeatureStatus, Read};
use crate::transform::Transform;

/// The occurrence paths from the root a feature names besides its links
/// and its cut scope: a pattern's, a mirror's or a Pocket Insert's, and
/// those the points and axes of a move were picked through.
fn root_paths(def: &FeatureDef) -> Vec<&[OccurrenceUid]> {
    let mut paths = component_pattern::paths(def);
    match def {
        FeatureDef::PatternAtPoints(pattern) => paths.extend(pattern.paths()),
        FeatureDef::PocketInsert(pocket) => paths.extend(pocket.paths()),
        _ => {
            if let Some(spec) = def.move_spec() {
                paths.extend(spec.occurrence_paths());
            }
        }
    }
    paths.into_iter().map(|p| p.0.as_slice()).collect()
}

/// Whether what the feature `entry` makes depends on where `uid` is
/// placed. `reads` is what its last evaluation read, None without a
/// result: then what its definition names decides.
fn uses_place(
    assembly: &Assembly,
    entry: &FeatureEntry,
    reads: Option<&[Read]>,
    uid: OccurrenceUid,
) -> bool {
    let def = &entry.def;
    // Geometry of other components, by where the two lie against each
    // other: the part both paths share cancels out (`links.rs`). Seen in a
    // saved Position, it is where that puts it, at the timeline's end.
    let links = crate::policy::feature_links(def);
    for link in links.iter().filter(|l| l.position.is_none()) {
        let target = link
            .target_path(assembly, entry.component)
            .unwrap_or_else(|_| link.target.0.clone());
        if apart(&link.source.0, &target, uid) {
            return true;
        }
    }
    // A cut into other components, by where they lie against it.
    if let Some(scope) = def.active_cut_scope() {
        let bounded = match def {
            FeatureDef::Extrude(extrude) => extrude.to_next(),
            // (A mount's reads only what its scope names, mitcad#6892.)
            FeatureDef::Hole(_) => !scope.follows,
            _ => false,
        };
        return scope.uses_place(assembly, bounded, reads, uid);
    }
    let paths = root_paths(def);
    if !paths.is_empty() {
        let own = assembly.paths_to(entry.component);
        // Inside what moves, only what lies outside it changes against it.
        return if !own.is_empty() && own.iter().all(|p| p.contains(&uid)) {
            paths.iter().any(|p| !p.contains(&uid))
        } else {
            paths.iter().any(|p| p.contains(&uid))
        };
    }
    match reads {
        // Joints, constraints and rigid groups read the placements where
        // they are applied, not in their evaluation.
        Some(reads) if !crate::joints::applies(def) => {
            reads.iter().any(|read| match read {
                Read::Placement(o, _) => *o == uid,
                Read::Flexed((within, part), _) => *part == uid || within.contains(&uid),
                _ => false,
            }) && !links
                .iter()
                .any(|l| l.source.0.contains(&uid) || l.target.0.contains(&uid))
        }
        _ => crate::joints::referenced_occurrences_but_links(def).contains(&uid),
    }
}

impl DocState {
    /// The kept places of free parts of flexible occurrences that a Move
    /// moving `uid` by `by` carries (`crate::joints::move_free_parts`),
    /// moved by it for good: without the Move they are where it put them.
    fn carry_free_parts(&mut self, uid: OccurrenceUid, by: &Transform) {
        let assembly = &self.assembly;
        let free: BTreeSet<OccurrenceUid> = assembly
            .occurrences
            .iter()
            .filter(|o| o.flexible.as_ref().is_some_and(|f| f.free_parts))
            .map(|o| o.uid)
            .collect();
        for occurrence in &mut self.assembly.occurrences {
            let outer = occurrence.uid;
            let Some(flex) = &mut occurrence.flexible else {
                continue;
            };
            for kept in &mut flex.placements {
                let Some((part, through)) = kept.path.split_last() else {
                    continue;
                };
                if *part == uid && free.contains(through.last().unwrap_or(&outer)) {
                    let at = by.after(&kept.transform);
                    kept.transform = solved_placement(&at).unwrap_or(at);
                }
            }
        }
    }
}

impl<K: Kernel> Document<K> {
    /// Keep as Placement (mitcad#6688): deletes the Move of components
    /// `uid` and makes the place it gives each of its occurrences the
    /// occurrence's own placement, all of them in one undo step, `Keep as
    /// Placement: <Move>`. Returns the occurrences. Refused, with nothing
    /// changed:
    ///
    /// - for another feature, and for a Move that is suppressed, after the
    ///   timeline marker or without a result;
    /// - when an occurrence is grounded, is a part of a linked design, is
    ///   posed for the session or is placed by another feature too;
    /// - when a feature before the Move uses where an occurrence is (see
    ///   the module documentation), or one refers to the Move.
    ///
    /// The movement level and a policy's movement do not limit it: no
    /// component moves.
    pub fn fold_occurrence_move(
        &mut self,
        uid: FeatureUid,
    ) -> Result<Vec<OccurrenceUid>, ModelError> {
        let position = self.state.require(uid)?;
        let entry = self.state.features[position].clone();
        let name = entry.name.clone();
        let FeatureDef::MoveOccurrence(def) = &entry.def else {
            return Err(invalid(format!(
                "{name} is not a Move of components; only such a Move is kept as a placement"
            )));
        };
        self.state.editable(entry.component)?;
        if entry.suppressed {
            return Err(invalid(format!(
                "{name} is suppressed, so it places nothing; unsuppress it first"
            )));
        }
        if position >= self.state.marker {
            return Err(invalid(format!(
                "{name} is after the timeline marker; move the marker after it first"
            )));
        }
        let occurrences = def.occurrences.clone();
        let a = &self.state.assembly;
        for o in &occurrences {
            let occurrence = self.state.require_occurrence(*o)?;
            let placed = a.occurrence_name(*o);
            self.state.editable(occurrence.parent)?;
            if occurrence.grounded {
                return Err(invalid(format!("{placed} is grounded")));
            }
            let others = self.state.positioned_by(*o, Some(uid));
            if !others.is_empty() {
                return Err(invalid(format!(
                    "{placed} is placed by {} too; a Move is kept as a placement only while no \
                     other feature places its components",
                    others.join(", ")
                )));
            }
        }
        // What the Move does, from its last evaluation.
        let output = self
            .result
            .result(uid)
            .filter(|r| r.status.is_ok())
            .and_then(|r| r.output.as_ref())
            .ok_or_else(|| {
                invalid(format!(
                    "{name} has no result, so it places nothing; fix it first"
                ))
            })?;
        let motions: Vec<(OccurrenceUid, Transform)> = output
            .placements
            .iter()
            .filter_map(|change| match change {
                PlacementChange::Move(o, by) if occurrences.contains(o) => Some((*o, *by)),
                _ => None,
            })
            .collect();
        // A pose is for the session: no placement of the design comes from
        // one, neither its own nor through a point the Move was picked on.
        let picked = output.reads.iter().filter_map(|read| match read {
            Read::Placement(o, _) => Some(*o).filter(|o| a.poses.start(*o).is_some()),
            _ => None,
        });
        let own = occurrences.iter().copied();
        if let Some(posed) = own
            .filter(|o| a.poses.pose(*o).is_some())
            .chain(picked)
            .next()
        {
            return Err(invalid(format!(
                "{} is posed; reset its pose first",
                a.occurrence_name(posed)
            )));
        }
        // The features before the Move that would see them moved.
        let mut users: Vec<String> = Vec::new();
        let mut used: Vec<String> = Vec::new();
        for before in &self.state.features[..position] {
            if before.suppressed {
                continue;
            }
            let reads = self
                .result
                .result(before.uid)
                .and_then(|r| r.output.as_ref())
                .map(|output| output.reads.as_slice());
            for o in &occurrences {
                if uses_place(a, before, reads, *o) {
                    let placed = a.occurrence_name(*o);
                    if !used.contains(&placed) {
                        used.push(placed);
                    }
                    if !users.contains(&before.name) {
                        users.push(before.name.clone());
                    }
                }
            }
        }
        if !users.is_empty() {
            return Err(invalid(format!(
                "features before {name} use where {} is: {}. They would change without {name}, \
                 so it stays in the timeline",
                used.join(", "),
                users.join(", ")
            )));
        }

        // Where everything is now; the fold moves nothing. (One whose
        // Assembly Pose is off shows where it is built instead.)
        let as_built: BTreeSet<OccurrenceUid> = a.poses.shown_as_built().collect();
        let placements = self.result.placements.clone();
        let flexed = self.result.joints.flexed.clone();
        let worked: BTreeSet<FeatureUid> = self
            .result
            .results
            .iter()
            .filter(|r| r.status.is_ok())
            .map(|r| r.uid)
            .collect();
        let label = format!("Keep as Placement: {name}");
        self.apply_checked(
            |state| {
                let dependents = state.dependents(&BTreeSet::from([uid]));
                if !dependents.is_empty() {
                    return Err(ModelError::Dependents {
                        feature: name.clone(),
                        dependents: state.names_of(&dependents),
                    });
                }
                for (o, by) in &motions {
                    if let Some(occurrence) = state.assembly.occurrence_mut(*o) {
                        occurrence.transform = by.after(&occurrence.transform);
                    }
                    state.carry_free_parts(*o, by);
                }
                state.remove_features(&BTreeSet::from([uid]));
                Ok((label, ()))
            },
            |state, result| {
                for r in &result.results {
                    if let FeatureStatus::Failed(message) = &r.status
                        && worked.contains(&r.uid)
                    {
                        let failed = state
                            .entry(r.uid)
                            .map_or_else(|| r.uid.to_string(), |f| f.name.clone());
                        return Err(invalid(format!("{failed} would fail: {message}")));
                    }
                }
                let differs = |at: &Transform, now: Option<&Transform>| {
                    now.is_none_or(|now| !super::joints::same_placement(at, now))
                };
                let outside = placements
                    .iter()
                    .filter(|&(o, at)| {
                        !as_built.contains(o) && differs(at, result.placements.get(o))
                    })
                    .map(|(o, _)| *o);
                let inside = flexed
                    .iter()
                    .filter(|&(key, at)| differs(at, result.joints.flexed.get(key)))
                    .map(|(key, _)| key.1);
                match outside.chain(inside).next() {
                    None => Ok(()),
                    Some(o) => Err(invalid(format!(
                        "{} would move without {name}, so it stays in the timeline",
                        state.assembly.occurrence_name(o)
                    ))),
                }
            },
        )?;
        Ok(occurrences)
    }
}
