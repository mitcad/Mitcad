// SPDX-License-Identifier: MIT
//! The saved assembly Positions a recompute's features see geometry in
//! (mitcad#3395, `crate::assembly_positions`): before the timeline is gone
//! through, each Position a feature before the marker uses is evaluated as
//! the design's own definition with the Position's values
//! (`document::position_definition`), with the same cache, so that what
//! the Position does not change comes from the cache. The features read
//! the occurrences' placements and the components' bodies at the end of
//! that evaluation through their links ([`crate::features::EvalContext::linked`]),
//! recorded as reads in the Position ([`super::Read::InPosition`]).
//!
//! A Position that cannot be evaluated (a joint or a parameter it sets is
//! gone, a joint it sets does not hold at its value) is kept with the
//! problem in words; the features that use it keep their last geometry and
//! say so.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{BodyState, Cache, FeatureStatus, Recomputed, recompute_after};
use crate::assembly_positions::positions_used;
use crate::document::DocState;
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::monitor::{Cancelled, RecomputeMonitor};
use crate::notice::FeatureError;
use crate::parameters::ParamId;
use crate::transform::Transform;

/// What a Position gives the features that see geometry in it: where it
/// places every occurrence and the bodies of every component, at the end
/// of the timeline.
#[doc(hidden)]
pub struct PositionState<S> {
    pub placements: BTreeMap<OccurrenceUid, Transform>,
    pub flexed: crate::joints::Flexed,
    pub components: BTreeMap<ComponentUid, Arc<BodyState<S>>>,
}

/// The Positions the features use, by id: their states, or why they
/// cannot be evaluated (a text with the message a person reads and the
/// detail, [`FeatureError::text`]). A Position the design does not have is
/// not listed.
#[doc(hidden)]
pub type PositionStates<S> = BTreeMap<u32, Result<Arc<PositionState<S>>, String>>;

/// What the features of each evaluated Position read, by its id
/// (mitcad#5094): a parameter edit whose parameters no evaluation reads,
/// also none in a Position, keeps the results without going through the
/// timeline, and one that changes what a Position's evaluation read does
/// not, also where the design's own values stay (mitcad#6732,
/// `document/history_reuse.rs`). A Position whose definition cannot be made
/// is not listed.
pub(crate) type PositionReads = BTreeMap<u32, PositionRead>;

/// What a Position's evaluation read of the state, and measured.
pub(crate) struct PositionRead {
    /// The reads of its features.
    pub reads: Vec<super::Read>,
    /// What its driven dimensions and bound lengths measured. The features
    /// after them read these values, while the Position's definition has
    /// the ones the design measures.
    pub measured: Vec<(ParamId, f64)>,
}

/// The message of a Position whose joints cannot hold at its values.
const JOINT_FAILS: &str = "a joint cannot hold at the value the saved position gives it: capture \
                           the position again where the joints hold";

/// The Positions the features before `state`'s marker use, evaluated (see
/// the module comment), with what their features read. Without such
/// features, none and no work. Stops when the monitor cancels.
pub(crate) fn evaluate<K: Kernel>(
    kernel: &K,
    state: &DocState,
    cache: &mut Cache<K::Shape>,
    monitor: Option<&Arc<RecomputeMonitor>>,
) -> Result<(PositionStates<K::Shape>, PositionReads), Cancelled> {
    let total = state.marker.min(state.features.len());
    let used: BTreeSet<u32> = state.features[..total]
        .iter()
        .filter(|f| !f.suppressed)
        .flat_map(|f| positions_used(&f.def))
        .collect();
    let mut out = PositionStates::new();
    let mut reads = PositionReads::new();
    cache.position_stops.retain(|id, _| used.contains(id));
    if used.is_empty() {
        return Ok((out, reads));
    }
    // The feed of final bodies and the preview belong to the recompute
    // that asked: the Positions' evaluations neither take nor make them.
    let feed = cache.final_bodies.take();
    let preview = cache.preview.take();
    let symmetry = Arc::clone(&cache.symmetry);
    symmetry.hold_round(true);
    let joint_work = Arc::clone(&cache.joint_work);
    joint_work.hold_round(true);
    let evaluated = || -> Result<(), Cancelled> {
        for id in used {
            let Some(position) = state.assembly_positions.iter().find(|p| p.id == id) else {
                continue;
            };
            let entry = match crate::document::position_definition(state, position) {
                Err(problem) => Err(problem),
                Ok(mut definition) => {
                    // From where nothing changed since the Position's last
                    // evaluation (mitcad#7018).
                    let before = Recomputed {
                        stops: cache.position_stops.get(&id).cloned(),
                        ..Recomputed::default()
                    };
                    if let Some(stops) = &before.stops {
                        stops.share_entries(&mut definition);
                    }
                    let result =
                        recompute_after(kernel, &definition, cache, monitor, Some(&before))?;
                    match &result.stops {
                        Some(stops) => cache.position_stops.insert(id, Arc::clone(stops)),
                        None => cache.position_stops.remove(&id),
                    };
                    reads.insert(
                        id,
                        PositionRead {
                            reads: result
                                .results
                                .iter()
                                .filter_map(|r| r.output.as_ref())
                                .flat_map(|output| output.reads.iter().cloned())
                                .collect(),
                            measured: measured(&definition.features, &result),
                        },
                    );
                    checked(state, position, result)
                }
            };
            out.insert(id, entry);
        }
        Ok(())
    };
    let done = evaluated();
    symmetry.hold_round(false);
    joint_work.hold_round(false);
    cache.final_bodies = feed;
    cache.preview = preview;
    done?;
    Ok((out, reads))
}

/// The parameters that the driven dimensions and bound lengths of
/// `features`, the timeline of `result`, measure, with the values they
/// measured there. (`Recomputed::measured` has only those that differ from
/// the definition's.)
fn measured<S>(features: &[Arc<FeatureEntry>], result: &Recomputed<S>) -> Vec<(ParamId, f64)> {
    let mut out = Vec::new();
    for (entry, evaluated) in features.iter().zip(&result.results) {
        let Some(output) = &evaluated.output else {
            continue;
        };
        if let Some(sketch) = &output.sketch {
            out.extend(super::driven_values(entry, &sketch.value));
        }
        if evaluated.status.is_ok() {
            out.extend(output.extras.measured.iter().copied());
        }
    }
    out
}

/// The state of a Position's evaluation, or why it cannot be used: a joint
/// it sets that fails there.
pub(crate) fn checked<S: Clone>(
    state: &DocState,
    position: &crate::assembly_positions::AssemblyPosition,
    result: Recomputed<S>,
) -> Result<Arc<PositionState<S>>, String> {
    for joint in &position.joints {
        let failed = result
            .results
            .iter()
            .find(|r| r.uid == joint.joint)
            .is_some_and(|r| matches!(r.status, FeatureStatus::Failed(_)));
        if failed {
            let name = state
                .entry(joint.joint)
                .map_or_else(|| joint.joint.to_string(), |e| e.name.clone());
            return Err(FeatureError::new(JOINT_FAILS)
                .with_detail(format!(
                    "position {} (id {}): {name} fails at its {} value {}",
                    position.name, position.id, joint.motion, joint.value
                ))
                .text());
        }
    }
    let mut components: BTreeMap<ComponentUid, BodyState<S>> = BTreeMap::new();
    for (uid, body) in result.bodies.iter() {
        let owner = result
            .owners
            .get(uid)
            .copied()
            .unwrap_or(ComponentUid::ROOT);
        components
            .entry(owner)
            .or_default()
            .insert(*uid, body.clone());
    }
    Ok(Arc::new(PositionState {
        placements: result.placements,
        flexed: result.joints.flexed,
        components: components
            .into_iter()
            .map(|(c, bodies)| (c, Arc::new(bodies)))
            .collect(),
    }))
}

/// Whether a feature's definition sees geometry in a Position: such
/// features are left out of a Position's own evaluation.
pub(crate) fn uses_positions(def: &FeatureDef) -> bool {
    !positions_used(def).is_empty()
}
