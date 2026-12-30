// SPDX-License-Identifier: MIT
//! Features that follow a feature whose operation an edit changes
//! (mitcad#2185). An extrude edited from Join (or Cut, Intersect) to New
//! Body or New Component makes bodies of its own: the later features that
//! work only on the geometry it makes (a fillet on its edges, a fillet on
//! that fillet's faces) go with that geometry. Their body references are
//! rewritten to the body that now carries it, and, for New Component, they
//! move into the component the feature makes, as Move to Component takes
//! dependents along. The reverse edit (New Component or New Body back to
//! Join) takes them back to the body the join now merges into, in the
//! feature's own component, so that the component it made can go. New
//! Body, New Bodies, New Component and New Components edited into each other
//! move them between the components; where the edit parts a body into those
//! of its areas or fuses them (mitcad#7513), to the body that has the faces
//! they name.
//!
//! A later feature follows when it refers to the edited feature or to a
//! feature that already followed, and nothing else once its references to
//! the bodies the feature changed before the edit are set aside: a fillet
//! of the old body on an edge named after the old body's own faces, or a
//! feature that names only the old body (a Scale of it), stays and reports
//! as before. Joints and the other features that place or relate
//! occurrences stay in their component, as Move to Component leaves them.
//! Which body a feature goes to is decided by
//! [`Document::operation_follow`] from a recompute up to the edited
//! feature: the one of the bodies the edited feature now sets on which the
//! feature's names of the edited feature's faces resolve. A name that
//! resolves on none (an edge that existed only by the join) keeps the
//! feature where it was, with its error. A feature that names whole bodies
//! only goes with them when they are in one component after the edit: one
//! that needs the bodies of two of New Components' at once stays, and its
//! error says which component the other body is in. The edit and the moves
//! are one undo step.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use super::{DocState, Document, ModelError, invalid};
use crate::def_json::{self, edit_def, read_references, walk_references};
use crate::features::areas::face_names;
use crate::features::{FeatureDef, FeatureEntry, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::recompute::{ChangeHead, FeatureResult};
use crate::topo::{FaceName, TopoName};

/// What an edit that changes a feature's operation takes along: the bodies
/// the feature changed before the edit (the ones the later features name),
/// and the body each later feature that refers to the feature would go to
/// by its own names.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OperationFollow {
    pub old_bodies: BTreeSet<BodyUid>,
    pub targets: BTreeMap<FeatureUid, BodyUid>,
    /// What each old body the feature made itself is after the edit: the
    /// same body, or the one with most of its faces where it was parted,
    /// fused with others or numbered anew. Empty for the bodies of others.
    pub renumbered: BTreeMap<BodyUid, BodyUid>,
    /// The new bodies that are a part of an old one which another of them
    /// keeps the id of, each with that old one: they look as it did.
    pub parted: BTreeMap<BodyUid, BodyUid>,
}

impl DocState {
    /// Moves the later features that work only on the geometry `edited`
    /// makes from `from` (the components its bodies were in before the
    /// edit) to the component of the body they follow, their references to
    /// the plan's old bodies set to that body (see the module comment).
    /// Returns the features that followed, in timeline order.
    pub fn follow_operation(
        &mut self,
        edited: FeatureUid,
        from: &BTreeSet<ComponentUid>,
        plan: &OperationFollow,
    ) -> Vec<FeatureUid> {
        let Some(position) = self.position(edited) else {
            return Vec::new();
        };
        self.keep_followed_bodies(edited, plan);
        let stand_in = BodyUid::new(edited, 0);
        let mut follows = BTreeSet::from([edited]);
        let mut bodies: BTreeMap<FeatureUid, BodyUid> = BTreeMap::new();
        let mut moved = Vec::new();
        for i in position + 1..self.features.len() {
            let entry = self.features[i].clone();
            // Features that place or relate occurrences stay with them, as
            // Move to Component leaves them.
            let moves = from.contains(&entry.component) && !super::move_features::stays(&entry.def);
            let target = if moves {
                follow_target(&entry, &follows, &bodies, plan, stand_in)
            } else {
                None
            };
            let Some(target) = target else {
                self.follow_whole_bodies(i, edited, moves, &mut follows, plan);
                continue;
            };
            let Ok(def) = retarget_bodies(&entry.def, &plan.old_bodies, target) else {
                continue;
            };
            let component = self.component_made_for(edited, target);
            self.features[i] = Arc::new(FeatureEntry {
                def,
                component,
                ..(*entry).clone()
            });
            follows.insert(entry.uid);
            bodies.insert(entry.uid, target);
            moved.push(entry.uid);
        }
        moved
    }

    /// The feature at `position` keeps naming the bodies the edit numbered
    /// anew; with `moves` it goes with them into their component when they
    /// all have one and it needs nothing else.
    fn follow_whole_bodies(
        &mut self,
        position: usize,
        edited: FeatureUid,
        moves: bool,
        follows: &mut BTreeSet<FeatureUid>,
        plan: &OperationFollow,
    ) {
        let entry = self.features[position].clone();
        let named = plan.named_by(&entry.def);
        let now: BTreeSet<BodyUid> = named
            .iter()
            .filter_map(|body| plan.renumbered.get(body))
            .copied()
            .collect();
        // Bodies that are one now, or a part of a body of others, are not
        // what it names: it stays and reports the one that is gone.
        if now.is_empty()
            || now.len() < named.len()
            || now.iter().any(|body| body.feature != edited)
        {
            return;
        }
        let Ok(def) = renumber_bodies(&entry.def, &plan.renumbered) else {
            return;
        };
        let components: BTreeSet<ComponentUid> = now
            .iter()
            .map(|body| self.component_made_for(edited, *body))
            .collect();
        let alone = entry.def.info().references().features.is_subset(follows);
        let component = match components.first() {
            // (Its own names were on no body: it stays, with their error.)
            Some(component)
                if moves
                    && alone
                    && components.len() == 1
                    && own_names(&entry.def, edited).is_empty() =>
            {
                follows.insert(entry.uid);
                *component
            }
            _ => entry.component,
        };
        if def != entry.def || component != entry.component {
            self.features[position] = Arc::new(FeatureEntry {
                def,
                component,
                ..(*entry).clone()
            });
        }
    }
}

impl OperationFollow {
    /// The bodies `def` names of those the edited feature made itself.
    fn named_by(&self, def: &FeatureDef) -> BTreeSet<BodyUid> {
        let mut named = BTreeSet::new();
        if self.renumbered.is_empty() {
            return named;
        }
        if let Ok((value, _)) = def_json::to_json(def) {
            read_references(&value, &mut |text| {
                if let Ok(body) = text.parse::<BodyUid>()
                    && self.renumbered.contains_key(&body)
                {
                    named.insert(body);
                }
            });
        }
        named
    }
}

/// `def` with every body that `renumbered` numbers anew named so.
fn renumber_bodies(
    def: &FeatureDef,
    renumbered: &BTreeMap<BodyUid, BodyUid>,
) -> Result<FeatureDef, ModelError> {
    let edited = edit_def(def, &mut |value| {
        walk_references(value, &mut |text| {
            let new = text
                .parse::<BodyUid>()
                .ok()
                .and_then(|body| renumbered.get(&body).filter(|new| **new != body));
            if let Some(new) = new {
                *text = new.to_string();
            }
            new.is_some()
        })
    })
    .map_err(|e| invalid(format!("retarget: {e}")))?;
    Ok(edited.unwrap_or_else(|| def.clone()))
}

/// The body a later feature goes to, or None when it stays: it must refer
/// to what follows, and to nothing else once its old bodies stand for the
/// edited feature's; a feature that names features that followed goes to
/// their body, another to the plan's.
fn follow_target(
    entry: &FeatureEntry,
    follows: &BTreeSet<FeatureUid>,
    bodies: &BTreeMap<FeatureUid, BodyUid>,
    plan: &OperationFollow,
    stand_in: BodyUid,
) -> Option<BodyUid> {
    let before = entry.def.info().references().features;
    if before.is_disjoint(follows) {
        return None;
    }
    let probe = retarget_bodies(&entry.def, &plan.old_bodies, stand_in).ok()?;
    if !probe.info().references().features.is_subset(follows) {
        return None;
    }
    let named: BTreeSet<BodyUid> = before
        .iter()
        .filter_map(|f| bodies.get(f))
        .copied()
        .collect();
    let mut named = named.into_iter();
    match (named.next(), named.next()) {
        (None, _) => plan.targets.get(&entry.uid).copied(),
        (Some(body), None) => Some(body),
        // Features that followed to different bodies: it stays.
        (Some(_), Some(_)) => None,
    }
}

/// `def` with every reference to a body of `old` set to `body`; the same
/// definition when it names none of them.
pub(crate) fn retarget_bodies(
    def: &FeatureDef,
    old: &BTreeSet<BodyUid>,
    body: BodyUid,
) -> Result<FeatureDef, ModelError> {
    let new = body.to_string();
    let retargeted = edit_def(def, &mut |value| {
        walk_references(value, &mut |text| {
            let names = text.parse::<BodyUid>().is_ok_and(|b| old.contains(&b));
            if names {
                text.clone_from(&new);
            }
            names
        })
    })
    .map_err(|e| invalid(format!("retarget: {e}")))?;
    Ok(retargeted.unwrap_or_else(|| def.clone()))
}

/// The topological names in a definition that name only `feature`'s faces.
fn own_names(def: &FeatureDef, feature: FeatureUid) -> Vec<TopoName> {
    let Ok((value, _)) = def_json::to_json(def) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    read_references(&value, &mut |text| {
        let Ok(name) = text.parse::<TopoName>() else {
            return;
        };
        let features = match &name {
            TopoName::Face(face) => face.features(),
            TopoName::Edge(edge) => edge.features(),
            TopoName::Vertex(vertex) => vertex.faces().iter().flat_map(|f| f.features()).collect(),
        };
        if features.len() == 1 && features.contains(&feature) {
            names.push(name);
        }
    });
    names
}

/// The bodies a feature's result sets, in its order; none without a
/// result that succeeded.
pub(super) fn set_bodies<S>(result: Option<&FeatureResult<S>>) -> Vec<BodyUid> {
    result
        .filter(|r| r.status.is_ok())
        .and_then(|r| r.output.as_ref())
        .map(|output| {
            output
                .changes
                .heads()
                .iter()
                .filter_map(|head| match head {
                    ChangeHead::Set(body, _) => Some(*body),
                    ChangeHead::Remove(_) => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a name resolves on a shape: an edge or a face found there (a
/// kernel that cannot look faces up, and vertices, are taken as found).
fn resolves<K: Kernel>(kernel: &K, shape: &K::Shape, name: &TopoName) -> bool {
    match name {
        TopoName::Edge(edge) => kernel.count_edges(shape, edge) > 0,
        TopoName::Face(face) => !matches!(kernel.count_faces(shape, face), Ok(0)),
        TopoName::Vertex(_) => true,
    }
}

impl<K: Kernel> Document<K> {
    /// What an edit of `uid` to `def` takes along (see the module
    /// comment): None when the edit keeps the feature's operation kind (it
    /// joins, cuts or intersects before and after, or makes bodies the same
    /// way), when no later feature refers to it, or when the
    /// feature does not build with the new definition. Evaluates the
    /// edited feature with the features before it (the cache keeps them),
    /// not the features after it.
    #[doc(hidden)]
    pub fn operation_follow(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
    ) -> Option<OperationFollow> {
        let position = self.state.position(uid)?;
        let old = self.state.features[position].clone();
        let before = old.def.info().tool_use()?;
        let mut trial = self.state.clone();
        let (resolved, _, _) = trial.resolve(def, uid, &old.name, Some(&old.def)).ok()?;
        let after = resolved.info().tool_use()?;
        let makes_before = before.operation.makes_bodies();
        if before.operation == after.operation || !makes_before && !after.operation.makes_bodies() {
            return None;
        }
        let later: Vec<Arc<FeatureEntry>> = self.state.features[position + 1..]
            .iter()
            .filter(|f| f.def.info().references().features.contains(&uid))
            .cloned()
            .collect();
        // (The bodies' looks and names follow without later features too.)
        let parts = makes_before
            && after.operation.makes_bodies()
            && (before.operation.per_area() || after.operation.per_area());
        if later.is_empty() && !parts {
            return None;
        }
        // The bodies the later features name: those the feature set in the
        // last recompute, else what its definition tells.
        let mut old_bodies: BTreeSet<BodyUid> =
            set_bodies(self.feature_result(uid)).into_iter().collect();
        if old_bodies.is_empty() {
            old_bodies = if makes_before {
                BTreeSet::from([BodyUid::new(uid, 0)])
            } else {
                before.participants.iter().copied().collect()
            };
        }
        if old_bodies.is_empty() {
            return None;
        }
        trial.features[position] = Arc::new(FeatureEntry {
            def: resolved,
            ..(*old).clone()
        });
        trial.marker = position + 1;
        let result = self.compute_after(&trial).ok()?;
        let made = set_bodies(result.results.get(position).filter(|r| r.uid == uid));
        let candidates: Vec<(BodyUid, &K::Shape)> = made
            .iter()
            .filter_map(|body| result.bodies.get(body).map(|shape| (*body, &shape.value)))
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let (renumbered, parted) = if makes_before {
            self.renumbered(uid, &old_bodies, &candidates)
        } else {
            Default::default()
        };
        let mut plan = OperationFollow {
            old_bodies,
            targets: BTreeMap::new(),
            renumbered,
            parted,
        };
        for entry in later {
            let names = own_names(&entry.def, uid);
            // One that names the feature's own bodies and none of their
            // faces goes with those bodies.
            let named = plan.named_by(&entry.def);
            if names.is_empty() && !named.is_empty() {
                let to: BTreeSet<BodyUid> = named
                    .iter()
                    .filter_map(|body| plan.renumbered.get(body))
                    .copied()
                    .collect();
                if let (Some(body), 1) = (to.first(), to.len()) {
                    plan.targets.insert(entry.uid, *body);
                }
                continue;
            }
            let found = candidates.iter().find(|(_, shape)| {
                candidates.len() == 1 || names.iter().all(|n| resolves(&self.kernel, shape, n))
            });
            if let Some((body, _)) = found {
                plan.targets.insert(entry.uid, *body);
            }
        }
        Some(plan)
    }

    /// What each of the bodies `old` that `uid` made is among those it makes
    /// now, `made`: the one that shares most of its faces' names, of equal
    /// ones the one with its id, then the first. One that shares none is
    /// left out. And which old body each other one of `made` is a part of,
    /// told the same way.
    fn renumbered(
        &self,
        uid: FeatureUid,
        old: &BTreeSet<BodyUid>,
        made: &[(BodyUid, &K::Shape)],
    ) -> (BTreeMap<BodyUid, BodyUid>, BTreeMap<BodyUid, BodyUid>) {
        type Faces = (BodyUid, HashSet<FaceName>);
        /// Of `others` the one most like `one`.
        fn likest(one: &Faces, others: &[Faces]) -> Option<BodyUid> {
            others
                .iter()
                .map(|(body, faces)| (*body, one.1.intersection(faces).count()))
                .filter(|(_, shared)| *shared > 0)
                .min_by_key(|(body, shared)| (std::cmp::Reverse(*shared), *body != one.0, *body))
                .map(|(body, _)| body)
        }
        let faces = |shape: &K::Shape| -> HashSet<FaceName> {
            face_names(&self.kernel, shape).into_iter().collect()
        };
        let made: Vec<Faces> = made
            .iter()
            .map(|(body, shape)| (*body, faces(shape)))
            .collect();
        let old: Vec<Faces> = old
            .iter()
            .filter_map(|body| Some((*body, faces(self.body_after(uid, *body)?))))
            .collect();
        let renumbered: BTreeMap<BodyUid, BodyUid> = old
            .iter()
            .filter_map(|one| Some((one.0, likest(one, &made)?)))
            .collect();
        let kept: BTreeSet<BodyUid> = renumbered.values().copied().collect();
        let parted = made
            .iter()
            .filter(|one| !kept.contains(&one.0))
            .filter_map(|one| Some((one.0, likest(one, &old)?)))
            .collect();
        (renumbered, parted)
    }
}
