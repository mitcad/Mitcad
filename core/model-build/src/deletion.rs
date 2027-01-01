// SPDX-License-Identifier: MIT
//! Deleting a set of things of several kinds (mitcad#7845;
//! `reference/build.md`, "Deleting Build operations"): occurrences, bodies,
//! features and Build operations, in one undo step. What goes with what is
//! decided here and nowhere else: the plan ([`DeletionBuild::plan_delete_set`])
//! runs the edit of the command ([`DeletionBuild::delete_set`]) on a copy of
//! the design's state and tells what of the design is gone after it, so that
//! the two never disagree.
//!
//! - An occurrence goes as `delete_occurrence` does it; a Build part as
//!   `build_remove` does (with its caps, screws, nuts and holes, the parts
//!   placed on it staying where they are), a frame along sketch lines' own
//!   component as the whole frame, a mounted component with its mount.
//! - A body goes by a Remove Body feature.
//! - A feature goes with the features that use it. The derived part of a
//!   Build part stands for the part, those of every member of a frame along
//!   sketch lines for the frame.
//! - A Build operation (`operations.rs`) goes with what the tool made; the
//!   parts it worked on stay, as before it.
//!
//! Each is worked out on the design as it is, then they are made one after
//! the other: the operations, the parts, the features, the occurrences, the
//! bodies. A thing that another of the set takes along is not deleted a
//! second time. What this design cannot change stays and is named with why;
//! the command refuses a set that has such a thing in it.

use std::collections::{BTreeMap, BTreeSet};

use crate::conditions::{ConditionsCrateOps, EndWrite, JointWrites};
use crate::connect::{RemovePlan, apply_remove, freed_notice};
use crate::mount_dissolve::{MountRemoval, plan_mount_removal};
use crate::operations::{BuildOperation, JointWay, OperationKind, cope_of};
use crate::panel_joint::{PanelJointRemoval, plan_panel_joint_removal};
use crate::place::{add_feature, edit_part, refuse};
use crate::prelude::*;
use crate::{BuildItem, BuildRole, MountsAsked};
use mitcad_model::features::{FeatureDef, RemoveBodyDef};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::notice::Notice;
use mitcad_model::{DocState, Document, HeldSides, ModelError, Protection};

/// A thing picked to be deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteItem {
    Occurrence(OccurrenceUid),
    Body(BodyUid),
    Feature(FeatureUid),
    /// A Build operation, by its id.
    Operation(String),
}

/// Why a picked thing stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeptWhy {
    /// It, or a feature that would go with it (`by`), is in a component this
    /// design cannot change.
    Protected {
        by: Option<FeatureUid>,
        component: ComponentUid,
        protection: Protection,
    },
    /// The copy of a pattern of components, which makes it.
    Patterned { pattern: FeatureUid },
}

/// A picked thing that stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptItem {
    pub item: DeleteItem,
    pub name: String,
    pub why: KeptWhy,
}

/// A picked thing that goes.
#[derive(Debug, Clone, PartialEq)]
pub struct GoingItem {
    pub item: DeleteItem,
    pub name: String,
    /// `component`, `member` (a Build part), `body`, `feature` or
    /// `operation`.
    pub kind: &'static str,
    pub operation: Option<BuildOperation>,
    /// How many profiles the frame along sketch lines it is has.
    pub profiles: Option<usize>,
    /// The place in the list of the one that takes it along: it is not
    /// deleted a second time.
    pub with: Option<usize>,
}

/// What a thing that was not picked is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Along {
    Component(ComponentUid),
    Feature(FeatureUid),
}

/// A thing not picked that goes along.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlongItem {
    pub what: Along,
    pub name: String,
    /// `fastener`, `cap`, `part`, `hole`, `joint` (a joint on what goes) or
    /// `dependent` (a feature that uses what goes).
    pub why: &'static str,
    /// The first picked thing that takes it, by its place in `going`.
    pub with: usize,
}

/// A part that stays but is not as before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaysItem {
    pub component: ComponentUid,
    pub name: String,
    /// `freed` (no longer placed on `of`, it stays where it is), `length`
    /// (its length no longer follows what goes), `squared` (its end is left
    /// square), `unmounted`, or `hole` (another connection needs the hole).
    pub why: &'static str,
    pub of: Option<String>,
    pub feature: Option<FeatureUid>,
    /// The end left square (end B: true).
    pub end_b: Option<bool>,
}

/// What deleting a set takes.
#[derive(Debug, Clone, Default)]
pub struct DeleteSetPlan {
    pub going: Vec<GoingItem>,
    pub along: Vec<AlongItem>,
    pub stays: Vec<StaysItem>,
    pub keep: Vec<KeptItem>,
    /// Every feature and component gone after it.
    pub features: Vec<FeatureUid>,
    pub components: Vec<ComponentUid>,
    /// The parts that stay where they are and the ends left square, as
    /// information, and joints that could not be left square, in words.
    pub notices: Vec<Notice>,
}

/// The document's deletes of several things at once.
pub trait DeletionBuild<K: Kernel> {
    /// What deleting `items` takes, what of them stays and why. Changes
    /// nothing. Refused when one of them is not in the design.
    fn plan_delete_set(&self, items: &[DeleteItem]) -> Result<DeleteSetPlan, ModelError>;

    /// Deletes `items` in one undo step, or nothing when one of them cannot
    /// go. Returns what the plan says.
    fn delete_set(&mut self, items: &[DeleteItem]) -> Result<DeleteSetPlan, ModelError>;
}

/// One change of the design's state that takes a picked thing away.
enum Step {
    Mount(MountRemoval),
    /// The fasteners of a connector, which stays.
    Fasteners(ComponentUid, Vec<RemovePlan>),
    /// The holes of a part's own ends.
    EndHoles(ComponentUid, BTreeSet<FeatureUid>),
    /// The cuts of a junction's joinery.
    Joinery(String),
    Panel(PanelJointRemoval),
    /// Ends of parts without a kept joint left square.
    Square(Vec<(FeatureUid, bool)>),
    /// The cope of an end of a part (its derived part) taken off
    /// (mitcad#7286).
    Cope {
        cope: FeatureUid,
        part: FeatureUid,
    },
    Part(Box<RemovePlan>),
    Occurrence(OccurrenceUid),
    Features(BTreeSet<FeatureUid>),
    Body(ComponentUid, BodyUid),
}

impl Step {
    /// The order the steps are made in.
    fn phase(&self) -> u8 {
        match self {
            Self::Mount(_)
            | Self::Fasteners(..)
            | Self::EndHoles(..)
            | Self::Joinery(_)
            | Self::Panel(_)
            | Self::Square(_)
            | Self::Cope { .. } => 0,
            Self::Part(_) => 1,
            Self::Features(_) => 2,
            Self::Occurrence(_) => 3,
            Self::Body(..) => 4,
        }
    }
}

/// A picked thing with what takes it away.
struct Root {
    item: DeleteItem,
    name: String,
    kind: &'static str,
    operation: Option<BuildOperation>,
    /// The profiles of a frame along sketch lines.
    profiles: Option<usize>,
    /// The components and features that are the thing itself.
    components: BTreeSet<ComponentUid>,
    features: BTreeSet<FeatureUid>,
    steps: Vec<Step>,
    /// The joint conditions of ends it writes square.
    ends: Vec<EndWrite>,
    /// A frame's or a casework's own component, which goes when nothing is
    /// left in it.
    container: Option<ComponentUid>,
    /// A casework's parameters, which go when nothing uses them.
    parameters: Vec<String>,
}

impl Root {
    fn new(item: DeleteItem, name: String, kind: &'static str) -> Self {
        Self {
            item,
            name,
            kind,
            operation: None,
            profiles: None,
            components: BTreeSet::new(),
            features: BTreeSet::new(),
            steps: Vec::new(),
            ends: Vec::new(),
            container: None,
            parameters: Vec::new(),
        }
    }
}

/// What the steps did besides removing.
#[derive(Default)]
struct Done {
    freed: Vec<(ComponentUid, String)>,
}

/// What a set of things takes away, worked out on the document as it is.
struct Prepared {
    roots: Vec<Root>,
    /// The root that takes this one along, if any.
    covered: Vec<Option<usize>>,
    joints: Option<JointWrites>,
    squared: Vec<(ComponentUid, bool)>,
    keep: Vec<KeptItem>,
    notices: Vec<Notice>,
    held: HeldSides,
}

/// What is gone of a state.
#[derive(Default)]
struct Gone {
    components: BTreeSet<ComponentUid>,
    features: BTreeSet<FeatureUid>,
}

fn gone(before: &DocState, after: &DocState) -> Gone {
    Gone {
        components: before
            .assembly
            .components
            .iter()
            .map(|c| c.uid)
            .filter(|c| !after.assembly.exists(*c))
            .collect(),
        features: before
            .features
            .iter()
            .map(|f| f.uid)
            .filter(|f| after.position(*f).is_none())
            .collect(),
    }
}

/// Makes a root's steps of a phase in a state. What the joints that go
/// placed is kept in place once, after all of them ([`Prepared::run`]).
fn make(state: &mut DocState, root: &Root, phase: u8, done: &mut Done) -> Result<(), ModelError> {
    for step in root.steps.iter().filter(|s| s.phase() == phase) {
        match step {
            Step::Mount(removal) => {
                removal.apply(state)?;
            }
            Step::Fasteners(connector, plans) => {
                for plan in plans {
                    take_part(state, plan, done)?;
                }
                let gone: Vec<ComponentUid> = plans
                    .iter()
                    .flat_map(|p| p.components.iter().copied())
                    .collect();
                if let Some(record) = state
                    .assembly
                    .component_mut(*connector)
                    .and_then(|c| c.build.as_mut())
                {
                    record.adds.retain(
                        |item| !matches!(item, BuildItem::Component(c) if gone.contains(c)),
                    );
                }
            }
            Step::EndHoles(component, features) => {
                state.delete_features_in(features)?;
                if let Some(record) = state
                    .assembly
                    .component_mut(*component)
                    .and_then(|c| c.build.as_mut())
                {
                    record.adds.retain(
                        |item| !matches!(item, BuildItem::Feature(f) if features.contains(f)),
                    );
                }
            }
            Step::Joinery(junction) => {
                let parts: Vec<FeatureUid> = state
                    .features
                    .iter()
                    .filter(|e| {
                        matches!(&e.def, FeatureDef::DerivedPart(d)
                            if d.cuts.iter().any(|c| c.junction.as_ref() == Some(junction)))
                    })
                    .map(|e| e.uid)
                    .collect();
                for part in parts {
                    edit_part(state, part, |def| {
                        def.cuts.retain(|c| c.junction.as_ref() != Some(junction));
                    })?;
                }
            }
            Step::Panel(removal) => removal.apply(state)?,
            Step::Square(ends) => {
                for (part, end_b) in ends {
                    if state.position(*part).is_none() {
                        continue;
                    }
                    crate::trim::release_end(state, *part, *end_b)?;
                    edit_part(state, *part, |def| {
                        if *end_b {
                            def.ends.b = None;
                        } else {
                            def.ends.a = None;
                        }
                    })?;
                }
            }
            Step::Cope { cope, part } => crate::cope::uncope(state, *cope, *part)?,
            Step::Part(plan) => take_part(state, plan, done)?,
            Step::Features(features) => {
                state.delete_features_in(features)?;
            }
            Step::Occurrence(occurrence) => {
                if state.assembly.occurrence(*occurrence).is_some() {
                    state.delete_occurrence_in(*occurrence, &HeldSides::default())?;
                }
            }
            // One Remove Body with the others of its component
            // (`Prepared::run`).
            Step::Body(..) => {}
        }
    }
    Ok(())
}

/// Takes a Build part away with what it added.
fn take_part(state: &mut DocState, plan: &RemovePlan, done: &mut Done) -> Result<(), ModelError> {
    if !plan.components.iter().any(|c| state.assembly.exists(*c)) {
        return Ok(());
    }
    let removed = apply_remove(state, plan)?;
    done.freed
        .extend(removed.freed.into_iter().map(|c| (c, plan.name.clone())));
    Ok(())
}

/// The own component of a frame or a casework goes when nothing is left in
/// it; a casework's not while it is the active one, which may have been
/// there before it.
fn drop_container(state: &mut DocState, root: &Root) {
    let casework = !root.parameters.is_empty();
    let Some(c) = root.container.filter(|c| state.assembly.exists(*c)) else {
        return;
    };
    if (casework && c == state.assembly.active)
        || state.assembly.children(c).next().is_some()
        || state.features.iter().any(|f| f.component == c)
    {
        return;
    }
    state.delete_components(BTreeSet::from([c]));
}

impl Prepared {
    /// Makes every step in a state.
    fn run(&self, state: &mut DocState) -> Result<Done, ModelError> {
        let mut done = Done::default();
        let roots: Vec<&Root> = self
            .roots
            .iter()
            .zip(&self.covered)
            .filter(|(_, covered)| covered.is_none())
            .map(|(root, _)| root)
            .collect();
        let before: Vec<FeatureUid> = state.features.iter().map(|f| f.uid).collect();
        for phase in 0..4 {
            for root in &roots {
                make(state, root, phase, &mut done)?;
            }
        }
        // What the joints that went placed stays where it is, with what is
        // joined to it (mitcad#7950). A joint picked itself lets its parts
        // go back, as in `delete_feature`.
        let left: BTreeSet<FeatureUid> = state.features.iter().map(|f| f.uid).collect();
        let picked: BTreeSet<FeatureUid> = roots
            .iter()
            .flat_map(|root| &root.steps)
            .filter_map(|step| match step {
                Step::Features(features) => Some(features),
                _ => None,
            })
            .flatten()
            .copied()
            .collect();
        let gone = before.into_iter().filter(|f| !left.contains(f));
        state.hold_sides(gone, &picked, &self.held);
        // One Remove Body in each component, as a Delete of bodies makes.
        let mut bodies: Vec<(ComponentUid, Vec<BodyUid>)> = Vec::new();
        for step in roots.iter().flat_map(|r| &r.steps) {
            let Step::Body(component, body) = step else {
                continue;
            };
            if state.position(body.feature).is_none() || !state.assembly.exists(*component) {
                continue;
            }
            match bodies.iter_mut().find(|(c, _)| c == component) {
                Some((_, list)) => list.push(*body),
                None => bodies.push((*component, vec![*body])),
            }
        }
        for (component, bodies) in bodies {
            add_feature(
                state,
                FeatureDef::RemoveBody(RemoveBodyDef::new(bodies)),
                component,
            )?;
        }
        if let Some(joints) = &self.joints {
            joints.apply(state)?;
        }
        for root in &roots {
            drop_container(state, root);
            if !root.parameters.is_empty() {
                state.delete_unused_parameters(&root.parameters)?;
            }
        }
        // One freed by a part and taken by another did not stay.
        done.freed.retain(|(c, _)| state.assembly.exists(*c));
        Ok(done)
    }
}

/// The document's deletes inside the crate.
struct Planner<'d, K: Kernel> {
    doc: &'d Document<K>,
    operations: Vec<BuildOperation>,
    keep: Vec<KeptItem>,
    roots: Vec<Root>,
}

impl<K: Kernel> Planner<'_, K> {
    /// Keeps `item` when a component it changes cannot be changed here.
    fn protected(
        &mut self,
        item: &DeleteItem,
        name: &str,
        components: impl IntoIterator<Item = ComponentUid>,
    ) -> bool {
        let state = self.doc.state();
        let found = components
            .into_iter()
            .find_map(|c| Some((c, state.protection(c)?)));
        let Some((component, protection)) = found else {
            return false;
        };
        self.keep.push(KeptItem {
            item: item.clone(),
            name: name.to_owned(),
            why: KeptWhy::Protected {
                by: None,
                component,
                protection,
            },
        });
        true
    }

    /// A Build part: it and what it added.
    fn part(&self, root: &mut Root, component: ComponentUid) -> Result<(), ModelError> {
        root.components.insert(component);
        root.steps
            .push(Step::Part(Box::new(self.doc.plan_remove(component)?)));
        Ok(())
    }

    /// What `build_remove` with `set` takes of the set a lead has: its
    /// fasteners, then its members.
    fn set_targets(&self, lead: ComponentUid) -> Vec<ComponentUid> {
        let mut targets = self.doc.set_fasteners(lead);
        targets.extend(self.doc.set_members(lead));
        targets
    }

    /// `spacing:<lead>` of a set that is no operation of its own: the copies
    /// of a mount by Count, a pattern or a mirror name their first mount as
    /// their set (`mount_sets.rs`), and Delete Spacing Set takes them as
    /// `build_remove` with `set` does. The mounts are the operation there.
    fn copies(&mut self, id: &str) -> Result<(), ModelError> {
        let gone = || refuse("the Build operation is no longer in the design");
        let lead: ComponentUid = id
            .strip_prefix("spacing:")
            .and_then(|c| c.parse().ok())
            .ok_or_else(gone)?;
        let targets = self.set_targets(lead);
        if !targets.iter().any(|c| *c != lead) {
            return Err(gone());
        }
        let item = DeleteItem::Operation(id.to_owned());
        let name = self.doc.assembly().name(lead);
        let holders: Vec<ComponentUid> = targets
            .iter()
            .flat_map(|c| self.doc.assembly().occurrences_of(*c).map(|o| o.parent))
            .collect();
        if self.protected(&item, &name, holders) {
            return Ok(());
        }
        let mut root = Root::new(item, name, "operation");
        for target in targets {
            self.part(&mut root, target)?;
        }
        self.roots.push(root);
        Ok(())
    }

    /// A set or a frame: each member and fastener, as `build_remove` with
    /// `set` takes them.
    fn whole(&self, root: &mut Root, op: &BuildOperation) -> Result<(), ModelError> {
        let lead = op.leads[0];
        let targets: Vec<ComponentUid> = if op.kind == OperationKind::SpacingSet {
            self.set_targets(lead)
        } else {
            let mut targets = self.doc.frame_fasteners(lead);
            targets.extend(self.doc.frame_members(lead));
            targets
        };
        for target in targets {
            self.part(root, target)?;
        }
        if op.kind == OperationKind::LineFrame {
            root.profiles = Some(self.doc.frame_members(lead).len());
        }
        root.components.extend(op.parts.iter().copied());
        root.components.extend(op.container);
        root.container = op.container;
        Ok(())
    }

    fn occurrence(&mut self, uid: OccurrenceUid) -> Result<(), ModelError> {
        let a = self.doc.assembly();
        let occurrence = self.doc.state().require_occurrence(uid)?;
        let item = DeleteItem::Occurrence(uid);
        let name = a.occurrence_name(uid);
        if self.protected(&item, &name, [occurrence.parent]) {
            return Ok(());
        }
        let component = occurrence.component;
        // A frame along sketch lines' own component is the frame.
        let frame = self
            .operations
            .iter()
            .find(|op| op.kind == OperationKind::LineFrame && op.container == Some(component))
            .cloned();
        if let Some(frame) = frame {
            let mut root = Root::new(item, name, "component");
            self.whole(&mut root, &frame)?;
            self.roots.push(root);
            return Ok(());
        }
        if self.doc.part_info(component).is_some() {
            let mut root = Root::new(item, name, "member");
            self.part(&mut root, component)?;
            self.roots.push(root);
            return Ok(());
        }
        if let Some(pattern) = self.doc.state().pattern_of(uid) {
            self.keep.push(KeptItem {
                item,
                name,
                why: KeptWhy::Patterned { pattern },
            });
            return Ok(());
        }
        let mut root = Root::new(item, name, "component");
        root.components.insert(component);
        root.steps.push(Step::Occurrence(uid));
        self.roots.push(root);
        Ok(())
    }

    fn body(&mut self, body: BodyUid) -> Result<(), ModelError> {
        let component = self
            .doc
            .body_component(body)
            .ok_or_else(|| refuse("the body is no longer in the design"))?;
        let item = DeleteItem::Body(body);
        let name = self.doc.body_name(body);
        if self.protected(&item, &name, [component]) {
            return Ok(());
        }
        let mut root = Root::new(item, name, "body");
        root.steps.push(Step::Body(component, body));
        self.roots.push(root);
        Ok(())
    }

    /// The features picked: those that stand for Build parts and frames
    /// along sketch lines as them, the others with those that use them.
    fn features(&mut self, features: &[FeatureUid]) -> Result<(), ModelError> {
        let state = self.doc.state();
        let mut picked: BTreeSet<FeatureUid> = BTreeSet::new();
        for uid in features {
            let entry = state.entry(*uid).ok_or(ModelError::NoSuchFeature(*uid))?;
            let (component, name) = (entry.component, entry.name.clone());
            if let Some(protection) = state.protection(component) {
                self.keep.push(KeptItem {
                    item: DeleteItem::Feature(*uid),
                    name,
                    why: KeptWhy::Protected {
                        by: Some(*uid),
                        component,
                        protection,
                    },
                });
            } else {
                picked.insert(*uid);
            }
        }
        // A frame every member of which is picked.
        let frames: Vec<BuildOperation> = self
            .operations
            .iter()
            .filter(|op| op.kind == OperationKind::LineFrame)
            .filter(|op| {
                let members = self.doc.frame_members(op.leads[0]);
                !members.is_empty()
                    && members.iter().all(|c| {
                        self.doc
                            .part_info(*c)
                            .and_then(|i| i.part)
                            .is_some_and(|part| picked.contains(&part))
                    })
            })
            .cloned()
            .collect();
        for frame in frames {
            // Its features and those of its timeline group go with it.
            let mut own: BTreeSet<FeatureUid> = frame.features.iter().copied().collect();
            for group in &state.groups {
                if group.features.iter().any(|f| {
                    own.contains(f)
                        && matches!(
                            state.entry(*f).map(|e| &e.def),
                            Some(FeatureDef::DerivedPart(_))
                        )
                }) {
                    own.extend(&group.features);
                }
            }
            let lead = self
                .doc
                .part_info(frame.leads[0])
                .and_then(|i| i.part)
                .ok_or_else(|| refuse("the frame has no members"))?;
            let mut root = Root::new(DeleteItem::Feature(lead), frame.name.clone(), "member");
            self.whole(&mut root, &frame)?;
            root.features.extend(&own);
            picked.retain(|f| !own.contains(f));
            self.roots.push(root);
        }
        // A Build part by its derived part.
        let parts: BTreeMap<FeatureUid, ComponentUid> = self
            .doc
            .assembly()
            .components
            .iter()
            .filter_map(|c| Some((c.build.as_ref()?.part?, c.uid)))
            .collect();
        for uid in features.iter().filter(|f| picked.contains(f)) {
            let Some(component) = parts.get(uid) else {
                continue;
            };
            let name = self.doc.assembly().name(*component);
            let mut root = Root::new(DeleteItem::Feature(*uid), name, "member");
            self.part(&mut root, *component)?;
            self.roots.push(root);
        }
        picked.retain(|f| !parts.contains_key(f));
        // The others, less those that a feature this design cannot change
        // uses (mitcad#7409).
        let plain: Vec<FeatureUid> = picked.into_iter().collect();
        let plan = self.doc.delete_plan(&plain)?;
        for kept in plan.keep {
            self.keep.push(KeptItem {
                item: DeleteItem::Feature(kept.feature),
                name: self.feature_name(kept.feature),
                why: KeptWhy::Protected {
                    by: Some(kept.blocked_by),
                    component: kept.component,
                    protection: kept.protection,
                },
            });
        }
        for uid in plan.delete {
            let name = self.feature_name(uid);
            let mut root = Root::new(DeleteItem::Feature(uid), name, "feature");
            root.features.insert(uid);
            root.steps.push(Step::Features(BTreeSet::from([uid])));
            self.roots.push(root);
        }
        Ok(())
    }

    fn feature_name(&self, uid: FeatureUid) -> String {
        self.doc
            .feature(uid)
            .map_or_else(|| uid.to_string(), |e| e.name.clone())
    }

    fn operation(&mut self, id: &str) -> Result<(), ModelError> {
        let Some(op) = self.operations.iter().find(|op| op.id == id).cloned() else {
            return self.copies(id);
        };
        let item = DeleteItem::Operation(op.id.clone());
        let a = self.doc.assembly();
        // Where what it made is, and the parts that an end's treatment or a
        // joint is cut into.
        let mut changed: Vec<ComponentUid> = op
            .features
            .iter()
            .filter_map(|f| self.doc.feature(*f).map(|e| e.component))
            .collect();
        if op.occurrences.is_empty() {
            for part in &op.parts {
                changed.extend(a.occurrences_of(*part).map(|o| o.parent));
            }
        } else {
            changed = op
                .occurrences
                .iter()
                .filter_map(|o| a.occurrence(*o).map(|o| o.parent))
                .collect();
        }
        if matches!(op.kind, OperationKind::Ends | OperationKind::WoodJoint) {
            changed.extend(&op.on);
        }
        if self.protected(&item, &op.name, changed) {
            return Ok(());
        }
        let mut root = Root::new(item, op.name.clone(), "operation");
        root.operation = Some(op.clone());
        match op.kind {
            OperationKind::Connection | OperationKind::EndCap | OperationKind::FramePlate => {
                for lead in &op.leads {
                    self.part(&mut root, *lead)?;
                }
            }
            OperationKind::Fasteners => {
                let plans = op
                    .parts
                    .iter()
                    .map(|c| self.doc.plan_remove(*c))
                    .collect::<Result<Vec<_>, _>>()?;
                root.components.extend(op.parts.iter().copied());
                root.steps.push(Step::Fasteners(op.on[0], plans));
            }
            OperationKind::Mount => {
                let asked = if op.leads.len() > 1 {
                    MountsAsked::Operation
                } else {
                    MountsAsked::One
                };
                let removal = plan_mount_removal(self.doc, op.leads[0], asked)?;
                root.features.extend(
                    op.leads
                        .iter()
                        .filter_map(|c| a.component(*c)?.build.as_ref()?.joint),
                );
                root.steps.push(Step::Mount(removal));
            }
            OperationKind::Weld => self.own_features(&mut root, &op),
            OperationKind::WoodJoint => match &op.way {
                Some(JointWay::Joinery(junction)) => {
                    root.steps.push(Step::Joinery(junction.clone()));
                }
                Some(JointWay::Panel { panel, into }) => {
                    root.steps.push(Step::Panel(plan_panel_joint_removal(
                        self.doc, *panel, *into,
                    )?));
                }
                _ => self.own_features(&mut root, &op),
            },
            OperationKind::Ends => {
                let mut square = Vec::new();
                for (component, end_b) in &op.ends {
                    if let Some(cope) = cope_of(self.doc, *component, *end_b) {
                        root.features.insert(cope.feature);
                        root.steps.push(Step::Cope {
                            cope: cope.feature,
                            part: cope.def.member,
                        });
                    }
                    if crate::conditions::keeps_joint(self.doc, *component, *end_b) {
                        root.ends.push(EndWrite {
                            component: *component,
                            end_b: *end_b,
                            to: None,
                            cut: None,
                        });
                    } else if let Some(part) = self.doc.part_info(*component).and_then(|i| i.part) {
                        square.push((part, *end_b));
                    }
                }
                if !square.is_empty() {
                    root.steps.push(Step::Square(square));
                }
            }
            OperationKind::EndHoles => {
                root.features.extend(op.features.iter().copied());
                root.steps.push(Step::EndHoles(
                    op.on[0],
                    op.features.iter().copied().collect(),
                ));
            }
            OperationKind::SpacingSet | OperationKind::LineFrame | OperationKind::TimberFrame => {
                self.whole(&mut root, &op)?;
            }
            OperationKind::PipingLine | OperationKind::GearDrive => {
                root.components.extend(op.parts.iter().copied());
                root.features.extend(op.features.iter().copied());
                for occurrence in &op.occurrences {
                    root.steps.push(Step::Occurrence(*occurrence));
                }
            }
            OperationKind::Casework => {
                root.components.extend(op.parts.iter().copied());
                self.own_features(&mut root, &op);
                for occurrence in &op.occurrences {
                    root.steps.push(Step::Occurrence(*occurrence));
                }
                root.container = op.container;
                if let Some(base) = &op.base {
                    root.parameters = self
                        .doc
                        .parameters()
                        .iter()
                        .map(|p| p.name().to_owned())
                        .filter(|name| name.starts_with(base))
                        .collect();
                }
            }
        }
        self.roots.push(root);
        Ok(())
    }

    fn own_features(&self, root: &mut Root, op: &BuildOperation) {
        root.features.extend(op.features.iter().copied());
        root.steps
            .push(Step::Features(op.features.iter().copied().collect()));
    }
}

/// Whether what `other` takes away has `root` in it already: `mine` is what
/// it takes itself. Of two that take the same, the earlier has the later.
fn takes_along<K: Kernel>(
    doc: &Document<K>,
    root: &Root,
    (mine, i): (&Gone, usize),
    (other, j): (&Gone, usize),
    nothing: bool,
) -> bool {
    for step in &root.steps {
        if let Step::Body(component, body) = step {
            return other.features.contains(&body.feature) || other.components.contains(component);
        }
    }
    // An occurrence inside a component that goes, of one that may stay.
    if let DeleteItem::Occurrence(uid) = &root.item
        && let Some(o) = doc.assembly().occurrence(*uid)
        && other.components.contains(&o.parent)
    {
        return true;
    }
    if !nothing {
        let inside = mine.components.is_subset(&other.components)
            && mine.features.is_subset(&other.features);
        let same = mine.components == other.components && mine.features == other.features;
        return inside && (!same || j < i);
    }
    // One that only changes parts that stay: nothing is left to change when
    // they go.
    let Some(op) = &root.operation else {
        return false;
    };
    match (&op.way, op.kind) {
        (Some(JointWay::Joinery(_)), _) => op.on.iter().any(|c| other.components.contains(c)),
        (Some(JointWay::Panel { panel, .. }), _) => other.components.contains(panel),
        (_, OperationKind::Ends) => op.ends.iter().all(|(c, _)| other.components.contains(c)),
        _ => false,
    }
}

/// Works the set out on the document as it is.
fn prepare<K: Kernel>(
    doc: &Document<K>,
    items: &[DeleteItem],
) -> Result<(Prepared, Vec<Gone>), ModelError> {
    let mut planner = Planner {
        doc,
        operations: doc.build_operations(),
        keep: Vec::new(),
        roots: Vec::new(),
    };
    let mut seen: Vec<&DeleteItem> = Vec::new();
    let mut features = Vec::new();
    for item in items {
        if seen.contains(&item) {
            continue;
        }
        seen.push(item);
        match item {
            DeleteItem::Occurrence(uid) => planner.occurrence(*uid)?,
            DeleteItem::Body(body) => planner.body(*body)?,
            DeleteItem::Operation(id) => planner.operation(id)?,
            DeleteItem::Feature(uid) => features.push(*uid),
        }
    }
    planner.features(&features)?;
    let Planner { keep, roots, .. } = planner;
    let held = doc.held_sides();
    // What each takes away alone.
    let before = doc.state();
    let mut takes = Vec::with_capacity(roots.len());
    for root in &roots {
        let mut state = before.clone();
        let mut done = Done::default();
        for phase in 0..4 {
            make(&mut state, root, phase, &mut done)?;
        }
        drop_container(&mut state, root);
        takes.push(gone(before, &state));
    }
    // One that another takes along: the earlier of two that take the same.
    let mut covered: Vec<Option<usize>> = Vec::with_capacity(roots.len());
    for (i, root) in roots.iter().enumerate() {
        let mine = &takes[i];
        let nothing = mine.components.is_empty() && mine.features.is_empty();
        let by = takes.iter().enumerate().position(|(j, other)| {
            let gone_itself = covered.get(j).is_some_and(|c: &Option<usize>| c.is_some());
            i != j && !gone_itself && takes_along(doc, root, (mine, i), (other, j), nothing)
        });
        covered.push(by);
    }
    // The ends left square: of the operations picked, and of the members
    // whose joints met a line that no member goes along any more.
    let leaving: BTreeSet<ComponentUid> = takes
        .iter()
        .flat_map(|t| t.components.iter().copied())
        .collect();
    let mut picked: Vec<EndWrite> = Vec::new();
    for write in roots.iter().flat_map(|r| &r.ends) {
        let known = picked
            .iter()
            .any(|w| w.component == write.component && w.end_b == write.end_b);
        if !known && !leaving.contains(&write.component) {
            picked.push(write.clone());
        }
    }
    let going: Vec<ComponentUid> = leaving.iter().copied().collect();
    let mut orphaned: Vec<EndWrite> = Vec::new();
    let mut said: Vec<Notice> = Vec::new();
    for (write, words) in doc.orphaned_joints(&going) {
        let known = picked
            .iter()
            .chain(&orphaned)
            .any(|w| w.component == write.component && w.end_b == write.end_b);
        if !known {
            orphaned.push(write);
            said.push(Notice::info(words));
        }
    }
    let mut notices = Vec::new();
    let mut squared: Vec<(ComponentUid, bool)> =
        orphaned.iter().map(|w| (w.component, w.end_b)).collect();
    let all: Vec<EndWrite> = picked.iter().chain(&orphaned).cloned().collect();
    let joints = if all.is_empty() {
        None
    } else {
        match doc.plan_joints(&all) {
            Ok(writes) => {
                notices.extend(said);
                Some(writes)
            }
            Err(e) if !orphaned.is_empty() => {
                // The members go either way: joints that cannot be left
                // square are said, not a failure of the delete.
                notices.push(Notice::warning(format!(
                    "The joints that met the removed members are kept: {e}"
                )));
                squared.clear();
                if picked.is_empty() {
                    None
                } else {
                    Some(doc.plan_joints(&picked)?)
                }
            }
            Err(e) => return Err(e),
        }
    };
    Ok((
        Prepared {
            roots,
            covered,
            joints,
            squared,
            keep,
            notices,
            held,
        },
        takes,
    ))
}

/// What a prepared set takes, with what `after` no longer has.
fn plan_of<K: Kernel>(
    doc: &Document<K>,
    prepared: &Prepared,
    takes: &[Gone],
    after: &DocState,
    done: &Done,
) -> DeleteSetPlan {
    let before = doc.state();
    let a = &before.assembly;
    let gone = gone(before, after);
    let mut plan = DeleteSetPlan {
        going: prepared
            .roots
            .iter()
            .zip(&prepared.covered)
            .map(|(root, with)| GoingItem {
                item: root.item.clone(),
                name: root.name.clone(),
                kind: root.kind,
                operation: root.operation.clone(),
                profiles: root.profiles,
                with: *with,
            })
            .collect(),
        keep: prepared.keep.clone(),
        notices: prepared.notices.clone(),
        components: gone.components.iter().copied().collect(),
        features: before
            .features
            .iter()
            .map(|f| f.uid)
            .filter(|f| gone.features.contains(f))
            .collect(),
        ..DeleteSetPlan::default()
    };
    let own_components: BTreeSet<ComponentUid> = prepared
        .roots
        .iter()
        .flat_map(|r| r.components.iter().copied())
        .collect();
    let own_features: BTreeSet<FeatureUid> = prepared
        .roots
        .iter()
        .flat_map(|r| r.features.iter().copied())
        .collect();
    // What the parts that go, and the mounts, added and are held by.
    let mut placing: BTreeSet<FeatureUid> = BTreeSet::new();
    let mut added: BTreeSet<FeatureUid> = BTreeSet::new();
    let mounts = prepared.roots.iter().flat_map(|r| {
        r.operation
            .iter()
            .filter(|op| op.kind == OperationKind::Mount)
            .flat_map(|op| op.on.iter().copied())
    });
    for c in gone.components.iter().copied().chain(mounts) {
        let Some(record) = a.component(c).and_then(|c| c.build.as_ref()) else {
            continue;
        };
        placing.extend(record.joint);
        placing.extend(&record.bound);
        placing.extend(crate::edge::along_of(doc, c).map(|along| along.frames));
        added.extend(record.adds.iter().filter_map(|item| match item {
            BuildItem::Feature(f) => Some(*f),
            BuildItem::Component(_) => None,
        }));
    }
    let first_with = |inside: &dyn Fn(&Gone) -> bool| {
        takes
            .iter()
            .zip(&prepared.covered)
            .position(|(t, covered)| covered.is_none() && inside(t))
            .unwrap_or(0)
    };
    for c in gone
        .components
        .iter()
        .copied()
        .filter(|c| !own_components.contains(c))
    {
        let record = a.component(c).and_then(|c| c.build.as_ref());
        let why = match record.map(|r| r.role) {
            Some(BuildRole::Fastener) => "fastener",
            Some(BuildRole::Cap | BuildRole::EndCap) => "cap",
            _ => "part",
        };
        // What is inside a component that goes is its content.
        let content = record.is_none_or(|r| r.added_by.is_none())
            && a.occurrences_of(c)
                .all(|o| gone.components.contains(&o.parent));
        if content {
            continue;
        }
        plan.along.push(AlongItem {
            what: Along::Component(c),
            name: a.name(c),
            why,
            with: first_with(&|t| t.components.contains(&c)),
        });
    }
    for entry in &before.features {
        let f = entry.uid;
        if !gone.features.contains(&f)
            || own_features.contains(&f)
            || gone.components.contains(&entry.component)
            || placing.contains(&f)
        {
            continue;
        }
        let why = match &entry.def {
            // (Or a thread that needed no drill, mitcad#8176.)
            FeatureDef::Hole(_) | FeatureDef::Thread(_) if added.contains(&f) => "hole",
            // The points and planes its holes stand on.
            _ if added.contains(&f) => continue,
            FeatureDef::Joint(_)
            | FeatureDef::AsBuiltJoint(_)
            | FeatureDef::RigidGroup(_)
            | FeatureDef::MotionLink(_) => "joint",
            _ => "dependent",
        };
        plan.along.push(AlongItem {
            what: Along::Feature(f),
            name: entry.name.clone(),
            why,
            with: first_with(&|t| t.features.contains(&f)),
        });
    }
    let mut words = Vec::new();
    let mut stays = |component: ComponentUid, why, of, feature, end_b| {
        let item = StaysItem {
            component,
            name: a.name(component),
            why,
            of,
            feature,
            end_b,
        };
        if after.assembly.exists(component) && !plan.stays.contains(&item) {
            plan.stays.push(item);
        }
    };
    let mut freed: Vec<ComponentUid> = Vec::new();
    for (c, from) in &done.freed {
        stays(*c, "freed", Some(from.clone()), None, None);
        // Said once of each, as `build_remove` says it.
        if after.assembly.exists(*c) && !freed.contains(c) {
            freed.push(*c);
            words.push(freed_notice(after, *c, from));
        }
    }
    for (root, covered) in prepared.roots.iter().zip(&prepared.covered) {
        if covered.is_some() {
            continue;
        }
        for step in &root.steps {
            match step {
                Step::Part(part) => {
                    for (other, bound, _) in &part.others {
                        stays(
                            *other,
                            "length",
                            Some(part.name.clone()),
                            Some(*bound),
                            None,
                        );
                    }
                    let holes = part
                        .components
                        .iter()
                        .filter_map(|c| a.component(*c)?.build.as_ref()?.connection.as_ref())
                        .flat_map(|c| &c.holes)
                        .filter(|h| after.position(h.hole).is_some());
                    for hole in holes {
                        if let Some(entry) = before.entry(hole.hole) {
                            stays(entry.component, "hole", None, Some(hole.hole), None);
                        }
                    }
                }
                Step::Mount(removal) => {
                    for c in &removal.components {
                        stays(*c, "unmounted", None, None, None);
                    }
                }
                _ => {}
            }
        }
    }
    for (c, end_b) in &prepared.squared {
        stays(*c, "squared", None, None, Some(*end_b));
    }
    words.append(&mut plan.notices);
    plan.notices = words;
    plan
}

/// The refusal of a set with something in it that stays: the first one's
/// reason, in words.
fn kept_error<K: Kernel>(doc: &Document<K>, kept: &KeptItem) -> ModelError {
    match &kept.why {
        KeptWhy::Protected { component, .. } => match doc.state().editable(*component) {
            Err(e) => e,
            Ok(()) => refuse(format!("{} cannot be deleted here", kept.name)),
        },
        KeptWhy::Patterned { .. } => refuse(format!(
            "{} is a copy that a pattern makes: edit or delete the pattern",
            kept.name
        )),
    }
}

impl<K: Kernel> DeletionBuild<K> for Document<K> {
    fn plan_delete_set(&self, items: &[DeleteItem]) -> Result<DeleteSetPlan, ModelError> {
        let (prepared, takes) = prepare(self, items)?;
        let mut after = self.state().clone();
        let done = prepared.run(&mut after)?;
        Ok(plan_of(self, &prepared, &takes, &after, &done))
    }

    fn delete_set(&mut self, items: &[DeleteItem]) -> Result<DeleteSetPlan, ModelError> {
        let (prepared, takes) = prepare(self, items)?;
        if let Some(kept) = prepared.keep.first() {
            return Err(kept_error(self, kept));
        }
        if prepared.roots.is_empty() {
            return Err(refuse("there is nothing to delete"));
        }
        let mut after = self.state().clone();
        let done = prepared.run(&mut after)?;
        let plan = plan_of(self, &prepared, &takes, &after, &done);
        let label = match prepared.roots.as_slice() {
            [one] => format!("Delete {}", one.name),
            several => format!("Delete {} items", several.len()),
        };
        self.apply_deletion(|state| {
            prepared.run(state)?;
            Ok((label, ()))
        })?;
        Ok(plan)
    }
}
