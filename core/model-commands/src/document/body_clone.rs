// SPDX-License-Identifier: MIT
//! Clone Body and a body's own timeline (mitcad#3834, GitHub
//! mitcad/Mitcad#1330; `reference/solid-features.md`, "clone_body").
//!
//! [`Document::clone_body`] is Move/Copy's copy that does not move
//! (`move` with `copy` and the identity, at the timeline marker, in the
//! body's own component) followed by Create Components from Bodies on the
//! copy, in one undo step: the clone reads the source body as the timeline
//! leaves it at that step, so a change before the step changes both, and a
//! feature after it changes the one it works on only. The copy becomes the
//! only body of a new component inside the source's component, placed
//! where it is, with its own occurrence.
//!
//! [`Document::body_timeline`] lists the steps of one body's history for
//! the timeline's filter (Show in Timeline Only on a body): the step that
//! made it and every later step that may change it (by the same
//! classification the final bodies of a recompute use,
//! `recompute/final_bodies.rs`: the bodies a feature names, any body of its
//! component, or any body), the step that moved it into a component of its
//! own, and, step by step backwards, what each of those uses (sketches,
//! construction geometry, the bodies it reads with their own steps up to
//! it), across components. A clone's list so holds the source's steps
//! through the copy; the source's holds the copy step, which names it.

use std::collections::{BTreeSet, HashMap};

use super::{Added, Document, ModelError, invalid};
use crate::features::moves::{MoveDef, MoveSpec};
use crate::features::{ComponentFromBodiesDef, FeatureDef, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::recompute::{Writes, writes};

/// What [`Document::clone_body`] made.
#[derive(Debug, Clone)]
pub struct ClonedBody {
    /// The copy step (a `move` with `copy`).
    pub copy: Added,
    /// The new body.
    pub body: BodyUid,
    /// The Component from Bodies step and the component it made.
    pub component_feature: Added,
    pub component: ComponentUid,
    /// The component's occurrence.
    pub occurrence: Option<OccurrenceUid>,
}

/// What [`Document::body_timeline`] found.
#[derive(Debug, Clone)]
pub struct BodyTimeline {
    /// The steps of the body's history, in timeline order.
    pub features: Vec<FeatureUid>,
    /// The component the body is in after the last of them.
    pub component: ComponentUid,
}

/// Which bodies a walk follows: one body, or every body a feature made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Lineage {
    Body(BodyUid),
    MadeBy(FeatureUid),
}

impl Lineage {
    fn creator(self) -> FeatureUid {
        match self {
            Lineage::Body(body) => body.feature,
            Lineage::MadeBy(feature) => feature,
        }
    }

    fn matches(self, body: BodyUid) -> bool {
        match self {
            Lineage::Body(own) => own == body,
            Lineage::MadeBy(feature) => body.feature == feature,
        }
    }
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait BodyCloneCommands<K: Kernel> {
    /// Clone Body (the module comment): a copy of `body` at the timeline
    /// marker, made into a component of its own inside the body's
    /// component, named as Create Components from Bodies names it (after
    /// the new body). One undo step, `Clone <body>`; when a step is
    /// refused nothing stays.
    fn clone_body(&mut self, body: BodyUid) -> Result<ClonedBody, ModelError>;

    /// The steps of a body's history (the module comment), over the whole
    /// timeline, also after the marker.
    fn body_timeline(&self, body: BodyUid) -> Result<BodyTimeline, ModelError>;
}

impl<K: Kernel> BodyCloneCommands<K> for Document<K> {
    fn clone_body(&mut self, body: BodyUid) -> Result<ClonedBody, ModelError> {
        let owner = self
            .body_component(body)
            .ok_or_else(|| invalid("the body does not exist at the timeline marker"))?;
        self.state.editable(owner)?;
        let source = self.body_name(body);
        let depth = self.undo_depth();
        let copy_def = FeatureDef::<ValueInput>::Move(MoveDef {
            bodies: vec![body],
            transform: MoveSpec::still(),
            copy: true,
            curves: Vec::new(),
            context: None,
        });
        let beside = self.component_parent_beside(owner);
        let label = format!("Clone {source}");
        // The copy must build: a clone that is not there is refused, and
        // nothing of it stays.
        let made_body = std::cell::Cell::new(None);
        let check =
            |_: &super::DocState, result: &crate::recompute::Recomputed<K::Shape>| match made_body
                .get()
            {
                Some(clone) if result.owners.contains_key(&clone) => Ok(()),
                _ => Err(invalid(
                    "the body could not be copied at this step of the timeline",
                )),
            };
        let (copy, clone, component_feature, component) = self.apply_checked(
            |state| {
                let copy = state.add_feature_in(&copy_def, None, owner)?;
                let clone = BodyUid::new(copy.uid, 0);
                made_body.set(Some(clone));
                let from = FeatureDef::<ValueInput>::ComponentFromBodies(
                    ComponentFromBodiesDef::new(vec![clone]),
                );
                let made = state.add_feature_in(&from, None, owner)?;
                state.place_made_beside(made.uid, &[], beside);
                let component = state
                    .assembly
                    .created_by(made.uid)
                    .ok_or_else(|| invalid("the clone's component was not made"))?;
                Ok((label.clone(), (copy, clone, made, component)))
            },
            check,
        )?;
        // The component is named after the new body, as Create Components
        // from Bodies names it: the body's name is known once computed.
        let name = self.body_name(clone);
        if self.state.assembly.name(component) != name {
            let renamed = self.apply_with(|state| {
                let free = state.free_component_name(&name);
                if let Some(c) = state.assembly.component_mut(component) {
                    c.name = free;
                }
                Ok((label.clone(), (), false))
            });
            if renamed.is_ok() {
                self.merge_undo(depth, &label);
            }
        }
        let occurrence = self
            .state
            .assembly
            .occurrences_of(component)
            .next()
            .map(|o| o.uid);
        Ok(ClonedBody {
            copy,
            body: clone,
            component_feature,
            component,
            occurrence,
        })
    }

    fn body_timeline(&self, body: BodyUid) -> Result<BodyTimeline, ModelError> {
        let state = &self.state;
        if state.position(body.feature).is_none() {
            return Err(invalid(format!("body {body} does not exist")));
        }
        // What each feature may change, as the recompute classifies it.
        let mut changes: HashMap<FeatureUid, Writes> = HashMap::new();
        for entry in &state.features {
            let classified = writes(entry, &changes);
            changes.insert(entry.uid, classified);
        }
        let total = state.features.len();
        // The steps of one lineage before `until`, and the component its
        // bodies are in after them.
        let steps = |lineage: Lineage, until: usize| -> (Vec<usize>, ComponentUid) {
            let creator = lineage.creator();
            let Some(start) = state.position(creator) else {
                return (Vec::new(), ComponentUid::ROOT);
            };
            let made = match lineage {
                // (Of New Components' the one of its area, mitcad#7513.)
                Lineage::Body(own) => state.assembly.created_for_body(creator, own),
                Lineage::MadeBy(_) => state.assembly.created_by(creator),
            };
            let mut component = made.unwrap_or(state.features[start].component);
            let mut found = vec![start];
            for position in start + 1..until.min(total) {
                let entry = &state.features[position];
                let hit = match changes.get(&entry.uid) {
                    Some(Writes::Bodies(bodies)) => bodies.iter().any(|b| lineage.matches(*b)),
                    Some(Writes::Component) => entry.component == component,
                    Some(Writes::All) => true,
                    Some(Writes::Nothing) | None => false,
                };
                if !hit {
                    continue;
                }
                // Component from Bodies takes it into the component it
                // makes: the later steps of that one change it.
                if let FeatureDef::ComponentFromBodies(from) = &entry.def
                    && from.bodies.iter().any(|b| lineage.matches(*b))
                    && let Some(made) = state.assembly.created_by(entry.uid)
                {
                    component = made;
                }
                found.push(position);
            }
            (found, component)
        };
        enum Task {
            Feature(usize),
            Lineage(Lineage, usize),
        }
        let (first, component) = steps(Lineage::Body(body), total);
        let mut shown: BTreeSet<usize> = BTreeSet::new();
        let mut walked: BTreeSet<(Lineage, usize)> = BTreeSet::new();
        let mut tasks: Vec<Task> = first.into_iter().map(Task::Feature).collect();
        while let Some(task) = tasks.pop() {
            match task {
                Task::Lineage(lineage, until) => {
                    if walked.insert((lineage, until)) {
                        tasks.extend(steps(lineage, until).0.into_iter().map(Task::Feature));
                    }
                }
                Task::Feature(position) => {
                    if !shown.insert(position) {
                        continue;
                    }
                    // What it uses, as it was at this step: a feature that
                    // makes bodies with the steps of its bodies before it.
                    let entry = &state.features[position];
                    for used in entry.def.info().references().features {
                        let Some(at) = state.position(used) else {
                            continue;
                        };
                        if at >= position {
                            continue;
                        }
                        if state.features[at].def.info().creates_bodies() {
                            tasks.push(Task::Lineage(Lineage::MadeBy(used), position));
                        } else {
                            tasks.push(Task::Feature(at));
                        }
                    }
                }
            }
        }
        Ok(BodyTimeline {
            features: shown.into_iter().map(|p| state.features[p].uid).collect(),
            component,
        })
    }
}
