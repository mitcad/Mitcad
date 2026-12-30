// SPDX-License-Identifier: MIT
//! The design policy in the document (mitcad#220, `crate::policy`): the new
//! design's arrangement, policy changes as undo steps, reports of what
//! breaks a policy, and the check that keeps commands from adding to it.

use std::collections::BTreeMap;

use super::{DocState, Document, ModelError, invalid};
use crate::expr::LengthUnit;
use crate::features::FeatureDef;
use crate::ids::{ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::policy::{self, DesignPreset, Policy, PolicyObject, Setting, Violation};
use crate::project_policy::StartPreset;
use crate::transform::Transform;

/// The component a new design starts with, active: named as any other new
/// component is (`Assembly::unused_name("Component")`), so the first one
/// is Component1 (mitcad#711; designs saved earlier keep their Part1).
pub const NEW_DESIGN_COMPONENT: &str = "Component1";

/// An object that breaks one setting of an owner: a sketch, a feature or
/// an occurrence placed in it; for attachments and references the
/// consumer, with the owners on the other side of its links.
#[derive(Debug, Clone, PartialEq)]
pub struct PolicyItem {
    /// `sketch`, `feature` or `occurrence`.
    pub kind: &'static str,
    /// `F3` or `O2`.
    pub uid: String,
    pub name: String,
    /// The component the object is in.
    pub component: ComponentUid,
    /// The other owners of its links (attachments and references).
    pub others: Vec<ComponentUid>,
}

/// An owner's policy and the objects that break each setting.
#[derive(Debug, Clone, PartialEq)]
pub struct PolicyReport {
    pub component: ComponentUid,
    pub policy: Policy,
    /// Each setting in [`Setting::ALL`] order with its offending objects.
    pub settings: Vec<(Setting, Vec<PolicyItem>)>,
    /// The Moves of components and Captured Positions that move a
    /// component placed in it while its `movement` is not free
    /// (mitcad#5279): listed and counted as violations, never removed.
    pub movement: Vec<PolicyItem>,
}

impl DocState {
    /// The state of a new, empty design: the root and an empty component
    /// Component1, active, so that the first sketch or feature goes into
    /// Component1. Both have the general defaults (the Hybrid preset,
    /// everything allowed, mitcad#421): Component1 takes components too.
    pub(crate) fn new_design() -> Self {
        Self::new_design_with_preset(DesignPreset::Hybrid)
    }

    /// A new design's state for `preset`: Hybrid as [`DocState::new_design`];
    /// Assembly the root alone, active, with the Assembly policy; Component
    /// the root alone, active, with the Component policy (mitcad#3547: the
    /// first sketches, features and bodies are the root's own, and the
    /// root takes no components); Drawing Only the root alone, active,
    /// with the Drawing Only policy (mitcad#5815: drawings, 2D drafting
    /// and purchased items, no model geometry).
    fn new_design_with_preset(preset: DesignPreset) -> Self {
        let mut state = Self::default();
        match preset {
            DesignPreset::Assembly => {
                state.assembly.root_policy = Policy::ASSEMBLY;
                return state;
            }
            DesignPreset::Component => {
                state.assembly.root_policy = Policy::PART;
                return state;
            }
            DesignPreset::DrawingOnly => {
                state.assembly.root_policy = Policy::DRAWING_ONLY;
                return state;
            }
            DesignPreset::Hybrid => {}
        }
        let component = state.assembly.create(Some(NEW_DESIGN_COMPONENT), None);
        state
            .assembly
            .place(component, ComponentUid::ROOT, Transform::IDENTITY);
        state.assembly.active = component;
        state
    }

    /// A new, empty design ([`DocState::new_design`]) in the length unit
    /// `length` (mitcad#1036: the application's default units for new
    /// designs): bare numbers in its expressions are read in it, as after
    /// `set_units`, but as its initial state, not a change.
    pub(crate) fn new_design_in(length: LengthUnit) -> Self {
        Self::new_design_from_preset(length, DesignPreset::Hybrid)
    }

    /// A new design's state for a built-in preset or an own preset's
    /// settings (mitcad#4973): an own preset starts with the root alone,
    /// active, with its settings, as Assembly and Component do.
    /// `display`, when given, is its sketch display (mitcad#3618).
    pub(crate) fn new_design_for(
        length: LengthUnit,
        start: StartPreset,
        display: Option<&crate::SketchDisplay>,
    ) -> Self {
        let preset = match start {
            StartPreset::BuiltIn(preset) => preset,
            StartPreset::Own(_) => DesignPreset::Component,
        };
        let mut state = match display {
            Some(display) => Self::new_design_with(length, preset, display),
            None => Self::new_design_from_preset(length, preset),
        };
        if let StartPreset::Own(policy) = start {
            state.assembly.root_policy = policy;
        }
        state
    }

    /// [`DocState::new_design_for`] with its first component grounded when
    /// `ground_first` (mitcad#6033, Preferences › Design › Ground first
    /// component): a Hybrid design's Component1:1; the other presets start
    /// with the root alone and have nothing to ground.
    pub(crate) fn new_design_start(
        length: LengthUnit,
        start: StartPreset,
        display: Option<&crate::SketchDisplay>,
        ground_first: bool,
    ) -> Self {
        let mut state = Self::new_design_for(length, start, display);
        if ground_first
            && let Some(first) = state
                .assembly
                .occurrences
                .iter_mut()
                .find(|o| o.parent == ComponentUid::ROOT)
        {
            first.grounded = true;
        }
        state
    }

    /// Grounds the first occurrence an edit placed in the root when the
    /// root held no occurrence `before` it (mitcad#6033): New Component,
    /// a feature's New Component operation, Insert Component and Insert
    /// from Library into an empty root. An occurrence the edit only moved
    /// into the root, and every later one, stays as it is.
    pub(crate) fn ground_first_placed(&mut self, before: &DocState) {
        let in_root = |o: &crate::assembly::Occurrence| o.parent == ComponentUid::ROOT;
        if before.assembly.occurrences.iter().any(in_root) {
            return;
        }
        if let Some(first) = self
            .assembly
            .occurrences
            .iter_mut()
            .filter(|o| in_root(o) && before.assembly.occurrence(o.uid).is_none())
            .min_by_key(|o| o.uid)
        {
            first.grounded = true;
        }
    }

    pub(crate) fn new_design_from_preset(length: LengthUnit, preset: DesignPreset) -> Self {
        let mut state = Self::new_design_with_preset(preset);
        let mut context = state.parameters.context();
        context.default_length_unit = length;
        state
            .parameters
            .set_context(context)
            .expect("a new design has no parameters to read again");
        state
    }

    /// Places the components `feature` made, those that `before` does not
    /// have, in `beside` instead of the feature's own component
    /// ([`Document::component_parent_beside`], mitcad#292).
    #[doc(hidden)]
    pub fn place_made_beside(
        &mut self,
        feature: FeatureUid,
        before: &[ComponentUid],
        beside: Option<(ComponentUid, Transform)>,
    ) {
        let Some((parent, transform)) = beside else {
            return;
        };
        let made: Vec<ComponentUid> = self
            .assembly
            .all_created_by(feature)
            .filter(|m| !before.contains(m))
            .collect();
        for made in made {
            let occurrence = self.assembly.occurrences_of(made).next().map(|o| o.uid);
            if let Some(o) = occurrence.and_then(|uid| self.assembly.occurrence_mut(uid)) {
                o.parent = parent;
                o.transform = transform;
            }
        }
    }

    fn object_name(&self, object: PolicyObject) -> String {
        match object {
            PolicyObject::Feature(uid) => self
                .entry(uid)
                .map_or_else(|| uid.to_string(), |f| f.name.clone()),
            PolicyObject::Occurrence(uid) => self.assembly.occurrence_name(uid),
        }
    }

    /// Why a new violation is refused, in words.
    #[doc(hidden)]
    pub fn refusal(&self, v: &Violation) -> String {
        let a = &self.assembly;
        let owner = a.name(v.owner);
        let object = self.object_name(v.object);
        let other = v.other.map(|o| a.name(o)).unwrap_or_default();
        let is_sketch = matches!(v.object, PolicyObject::Feature(f)
            if self.entry(f).is_some_and(|e| matches!(e.def, FeatureDef::Sketch(_))));
        let unlinked = if is_sketch {
            " A projection without Projection Link copies the geometry without a reference."
        } else {
            ""
        };
        match v.setting {
            Setting::Sketches | Setting::Features | Setting::Components => format!(
                "{object}: {}",
                creation_refusal(&owner, v.setting, a.policy(v.owner).drawing_only)
            ),
            Setting::AttachToOthers | Setting::FirstSketchAttaches => format!(
                "{object} in {owner} cannot be attached to a face or plane of {other}: {}",
                attachment_reason(&owner, v.setting)
            ),
            Setting::AttachmentsFromOthers | Setting::FirstSketchAttachmentsFromOthers => format!(
                "{object} in {other} cannot be attached to a face or plane of {owner}: {}",
                attachment_reason(&owner, v.setting)
            ),
            Setting::ReferenceOthers => format!(
                "{object} in {owner} cannot reference geometry of {other}: {owner}'s policy \
                 does not allow references to other components.{unlinked}"
            ),
            Setting::ReferencesFromOthers => format!(
                "{object} in {other} cannot reference geometry of {owner}: {owner}'s policy \
                 does not allow references from other components.{unlinked}"
            ),
        }
    }
}

/// Why `owner`'s policy refuses one side of a sketch attachment: its own
/// sketches attaching to other components (`AttachToOthers`, or for a
/// first sketch `FirstSketchAttaches`), or other components' sketches
/// attaching to it (mitcad#293).
fn attachment_reason(owner: &str, setting: Setting) -> String {
    match setting {
        Setting::AttachToOthers => {
            format!("{owner}'s policy does not allow its sketches to attach to other components")
        }
        Setting::FirstSketchAttaches => format!(
            "{owner}'s policy does not allow its first sketch to attach to other components"
        ),
        Setting::FirstSketchAttachmentsFromOthers => format!(
            "{owner}'s policy does not allow first sketches of other components to attach to it"
        ),
        _ => {
            format!("{owner}'s policy does not allow sketches of other components to attach to it")
        }
    }
}

/// Why `owner` refuses what a containment setting governs; a Drawing Only
/// owner (`drawing_only`, mitcad#5815) holds no model geometry at all.
fn creation_refusal(owner: &str, setting: Setting, drawing_only: bool) -> String {
    if drawing_only {
        return format!(
            "{owner} holds drawings only (its policy): it takes no sketches, features, \
             construction geometry or components. Add model geometry in the design the drawings \
             are for, or change {owner}'s policy."
        );
    }
    let what = match setting {
        Setting::Sketches => "sketches",
        Setting::Features => "modeling features",
        _ => "components in it",
    };
    format!(
        "{owner} does not allow {what} (its policy). Activate a component that allows them, \
         or change {owner}'s policy."
    )
}

impl<K: Kernel> Document<K> {
    /// A new, empty design ([`DocState::new_design`]); it is not modified.
    pub fn new_design(kernel: K) -> Self {
        let mut document = Self::from_state(kernel, DocState::new_design());
        document.mark_saved();
        document
    }

    /// A new, empty design in the length unit `length` (mitcad#1036,
    /// [`DocState::new_design_in`]): no undo step, and it is not modified,
    /// as [`Document::new_design`].
    pub fn new_design_in(kernel: K, length: LengthUnit) -> Self {
        let mut document = Self::from_state(kernel, DocState::new_design_in(length));
        document.mark_saved();
        document
    }

    /// A new design with the layout and policies of the chosen preset.
    pub fn new_design_from_preset(kernel: K, length: LengthUnit, preset: DesignPreset) -> Self {
        let mut document =
            Self::from_state(kernel, DocState::new_design_from_preset(length, preset));
        document.mark_saved();
        document
    }

    /// A new design that starts with a built-in preset or an own preset's
    /// settings (mitcad#4973, [`DocState::new_design_for`]) and `display`
    /// as its sketch display; it is not modified.
    pub fn new_design_for(
        kernel: K,
        length: LengthUnit,
        start: StartPreset,
        display: &crate::SketchDisplay,
    ) -> Self {
        let state = DocState::new_design_for(length, start, Some(display));
        let mut document = Self::from_state(kernel, state);
        document.mark_saved();
        document
    }

    /// [`Document::new_design_for`] with the new design's first component
    /// grounded when `ground_first` (mitcad#6033, Preferences › Design ›
    /// Ground first component, [`DocState::new_design_start`]): its
    /// initial state, no undo step, and it is not modified.
    pub fn new_design_start(
        kernel: K,
        length: LengthUnit,
        start: StartPreset,
        display: &crate::SketchDisplay,
        ground_first: bool,
    ) -> Self {
        let state = DocState::new_design_start(length, start, Some(display), ground_first);
        let mut document = Self::from_state(kernel, state);
        document.mark_saved();
        document
    }

    /// Whether a component placed in the root while the root holds no
    /// other occurrence starts grounded (mitcad#6033,
    /// [`Document::set_ground_first_component`]).
    pub fn ground_first_component(&self) -> bool {
        self.ground_first_component
    }

    /// Preferences › Design › Ground first component (mitcad#6033): when
    /// on, the first occurrence a command places in the root while the
    /// root holds no other one is grounded in that command's undo step
    /// (New Component, a feature's New Component operation, Insert
    /// Component, Insert from Library), but not by the Build tab's
    /// commands ([`Document::with_own_grounding`]). It changes what
    /// commands do from then on only: nothing in the design changes now,
    /// and it is neither saved nor undone. A design opened or imported is
    /// not changed by it.
    pub fn set_ground_first_component(&mut self, on: bool) {
        self.ground_first_component = on;
    }

    /// Runs `command`, which grounds what it places by a rule of its own
    /// (the Build tab's commands, mitcad#6108): what it places first in an
    /// empty root is not grounded for being the first, so that a part held
    /// by its joint still follows what it is joined to. The preference
    /// ([`Document::set_ground_first_component`]) is as before afterwards,
    /// also when the command is refused.
    pub fn with_own_grounding<T>(&mut self, command: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.ground_first_component, false);
        let result = command(self);
        self.ground_first_component = before;
        result
    }

    /// Whether the assembly is still a new design's
    /// ([`DocState::new_design`]): its one component Component1, placed
    /// once in the root at the identity, and nothing else; with no feature,
    /// the design is as empty as a new one (an import into it asks nothing,
    /// mitcad#1629).
    pub(crate) fn is_new_design_assembly(&self) -> bool {
        let assembly = self.assembly();
        match (
            assembly.components.as_slice(),
            assembly.occurrences.as_slice(),
        ) {
            ([component], [occurrence]) => {
                component.name == NEW_DESIGN_COMPONENT
                    && component.created_by.is_none()
                    && component.link.is_none()
                    && component.library.is_none()
                    && occurrence.component == component.uid
                    && occurrence.parent == ComponentUid::ROOT
                    && occurrence.transform.is_identity()
            }
            _ => false,
        }
    }

    /// Runs `f` with changes checked against the design policy (what the
    /// JSON commands and previews do), unless checks are suspended.
    pub fn with_policy_checks<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.policy_checks;
        self.policy_checks = !self.policy_suspended;
        let out = f(self);
        self.policy_checks = before;
        out
    }

    /// Runs `f` without policy checks, even in the commands it runs: an
    /// importer replays a file's design as it is.
    pub fn without_policy_checks<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let before = (self.policy_checks, self.policy_suspended);
        self.policy_checks = false;
        self.policy_suspended = true;
        let out = f(self);
        (self.policy_checks, self.policy_suspended) = before;
        out
    }

    /// The preset the design is by its root's policy and structure
    /// ([`DesignPreset::of_design`], mitcad#3547), or None for a custom
    /// layout.
    pub fn design_preset(&self) -> Option<DesignPreset> {
        DesignPreset::of_design(
            &self.state.assembly,
            self.state.features.iter().map(|f| &**f),
        )
    }

    /// A component's policy.
    pub fn policy(&self, component: ComponentUid) -> Policy {
        self.state.assembly.policy(component)
    }

    /// Sets a component's policy: one undo step that recomputes nothing
    /// and changes no content (what breaks the new policy is reported as
    /// violations, [`Document::policy_report`]).
    pub fn set_policy(
        &mut self,
        component: ComponentUid,
        policy: Policy,
    ) -> Result<(), ModelError> {
        if !self.state.assembly.exists(component) {
            return Err(invalid(format!("component {component} does not exist")));
        }
        if self.state.assembly.policy(component) == policy {
            return Ok(());
        }
        self.apply_with(|state| {
            state.assembly.set_policy(component, policy);
            let label = format!("Policy of {}", state.assembly.name(component));
            Ok((label, (), false))
        })
    }

    /// What breaks each setting of a component's policy, or of `policy` in
    /// its place (what a change would show). Objects are listed once per
    /// setting: for containment the objects directly in the component, for
    /// attachments and references the consumers.
    pub fn policy_report(
        &self,
        component: ComponentUid,
        policy: Option<Policy>,
    ) -> Result<PolicyReport, ModelError> {
        let a = &self.state.assembly;
        if !a.exists(component) {
            return Err(invalid(format!("component {component} does not exist")));
        }
        let policy = policy.unwrap_or_else(|| a.policy(component));
        let policy_of = |c: ComponentUid| {
            if c == component { policy } else { a.policy(c) }
        };
        let all = policy::violations(a, &self.state.features, &policy_of);
        let mut found: BTreeMap<(Setting, PolicyObject), Vec<ComponentUid>> = BTreeMap::new();
        for v in all.iter().filter(|v| v.owner == component) {
            let others = found.entry((v.setting, v.object)).or_default();
            if let Some(other) = v.other
                && !others.contains(&other)
            {
                others.push(other);
            }
        }
        let settings = Setting::ALL
            .into_iter()
            .map(|setting| {
                let items = found
                    .iter()
                    .filter(|((s, _), _)| *s == setting)
                    .map(|((_, object), others)| self.policy_item(*object, others.clone()))
                    .collect();
                (setting, items)
            })
            .collect();
        let movement =
            policy::movement_violations(a, &self.state.features, component, policy.movement)
                .into_iter()
                .map(|uid| self.policy_item(PolicyObject::Feature(uid), Vec::new()))
                .collect();
        Ok(PolicyReport {
            component,
            policy,
            settings,
            movement,
        })
    }

    fn policy_item(&self, object: PolicyObject, others: Vec<ComponentUid>) -> PolicyItem {
        let name = self.state.object_name(object);
        match object {
            PolicyObject::Feature(uid) => {
                let entry = self.state.entry(uid);
                let sketch = entry.is_some_and(|e| matches!(e.def, FeatureDef::Sketch(_)));
                PolicyItem {
                    kind: if sketch { "sketch" } else { "feature" },
                    uid: uid.to_string(),
                    name,
                    component: entry.map_or(ComponentUid::ROOT, |e| e.component),
                    others,
                }
            }
            PolicyObject::Occurrence(uid) => PolicyItem {
                kind: "occurrence",
                uid: uid.to_string(),
                name,
                component: self
                    .state
                    .assembly
                    .occurrence(uid)
                    .map_or(ComponentUid::ROOT, |o| o.component),
                others,
            },
        }
    }

    /// Why `component` refuses new objects of a containment setting
    /// (sketches, features, components), or None when it allows them.
    pub fn creation_refusal(&self, component: ComponentUid, setting: Setting) -> Option<String> {
        let policy = self.policy(component);
        (!policy.allows(setting)).then(|| {
            creation_refusal(
                &self.state.assembly.name(component),
                setting,
                policy.drawing_only,
            )
        })
    }

    /// The owners whose faces and planes the next sketch of `component`
    /// (made at the marker) cannot be attached to, each with the reason
    /// (sketch-support picking leaves their geometry out). While no sketch
    /// or modelling feature of the component precedes the marker, that
    /// sketch is its first and the first-sketch settings apply too
    /// (mitcad#293).
    pub fn attachment_denials(&self, component: ComponentUid) -> Vec<(ComponentUid, String)> {
        let a = &self.state.assembly;
        let own = a.policy(component);
        let name = a.name(component);
        let first = !self.state.features[..self.state.marker]
            .iter()
            .any(|f| f.component == component && policy::starts_owner(&f.def));
        std::iter::once(ComponentUid::ROOT)
            .chain(a.components.iter().map(|c| c.uid))
            .filter(|c| *c != component)
            .filter_map(|other| {
                let reason = if let Some(setting) =
                    policy::refused(&own, Setting::AttachToOthers, first)
                {
                    attachment_reason(&name, setting)
                } else {
                    let setting =
                        policy::refused(&a.policy(other), Setting::AttachmentsFromOthers, first)?;
                    attachment_reason(&a.name(other), setting)
                };
                Some((other, reason))
            })
            .collect()
    }

    /// Where a new component that would be placed under `owner` goes
    /// instead (mitcad#292): while checks are on and `owner`'s policy
    /// refuses components, the nearest owner above it (along its first
    /// path from the root) that takes them, with the placement of `owner`
    /// in it, so that nothing moves. None when `owner` takes components,
    /// and when no owner above it does (the command is then refused).
    #[doc(hidden)]
    pub fn component_parent_beside(
        &self,
        owner: ComponentUid,
    ) -> Option<(ComponentUid, Transform)> {
        let a = &self.state.assembly;
        if !self.policy_checks || a.policy(owner).allows(Setting::Components) {
            return None;
        }
        let path = crate::links::first_path(a, owner, None).ok()?;
        (0..path.len()).rev().find_map(|i| {
            let parent = a.occurrence(path[i])?.parent;
            let takes =
                a.policy(parent).allows(Setting::Components) && self.state.editable(parent).is_ok();
            takes.then(|| {
                let placement = path[i..].iter().fold(Transform::IDENTITY, |t, o| {
                    t.after(&self.placement(*o).unwrap_or(Transform::IDENTITY))
                });
                (parent, placement)
            })
        })
    }

    /// For an edit of `feature`: the components it made before, and where
    /// one the edit makes goes instead of its own component
    /// ([`Document::component_parent_beside`]).
    #[doc(hidden)]
    pub fn made_and_beside(
        &self,
        feature: FeatureUid,
    ) -> (Vec<ComponentUid>, Option<(ComponentUid, Transform)>) {
        let made = self.state.assembly.all_created_by(feature).collect();
        let beside = self
            .state
            .entry(feature)
            .and_then(|e| self.component_parent_beside(e.component));
        (made, beside)
    }

    /// Refuses a next state that adds a violation of the design policy
    /// (counted per owner, setting, object and other owner: a consumer that
    /// already broke a setting may not add another link that breaks it).
    /// Violations the state already had, and fewer of them, pass, so
    /// existing objects stay editable; a policy change itself adds none, as
    /// both states are measured with the next state's policies. Only while
    /// checks are on ([`Document::with_policy_checks`]). Every change goes
    /// through here before it is computed or committed (`apply_with`,
    /// `apply_move`, previews), so a move or reparenting is refused before
    /// anything changes. The project's enforced design policy
    /// ([`Document::project_refusal`], mitcad#4973) is checked on every
    /// route, also while the design policy's own checks are off (a paste),
    /// except for an importer replaying a file; so is a Drawing Only
    /// owner's (mitcad#5815, [`Document::drawing_only_refusal`]): it gains
    /// no model geometry on any route.
    pub(crate) fn check_policy(&self, next: &DocState) -> Result<(), ModelError> {
        if !self.policy_suspended
            && let Some(message) = self.project_refusal(next)
        {
            return Err(invalid(message));
        }
        if !self.policy_suspended
            && !self.policy_checks
            && let Some(message) = self.drawing_only_refusal(next)
        {
            return Err(invalid(message));
        }
        // A Move of components or a Captured Position beyond the window's
        // movement level or the holder's policy (mitcad#5279).
        self.check_movement_of(next)?;
        if !self.policy_checks {
            return Ok(());
        }
        match self.policy_refusal(next) {
            None => Ok(()),
            Some(message) => Err(invalid(message)),
        }
    }

    /// Sets the design policy of the project the design is in, or None
    /// outside a project (mitcad#4973). Runtime context: not saved, not an
    /// undo step, and nothing in the design changes; a design whose root
    /// does not match an enforced policy stays as it is.
    ///
    /// The root's policy now is what undo and redo may take the design back
    /// to (mitcad#5176, [`Document::project_history_refusal`]); the same
    /// policy given again (the application follows its project) keeps the
    /// one it had.
    pub fn set_project_policy(&mut self, policy: Option<crate::project_policy::ProjectPolicy>) {
        if policy.is_none() {
            self.project_origin = None;
        } else if policy != self.project_policy || self.project_origin.is_none() {
            self.project_origin = Some(self.state.assembly.root_policy);
        }
        self.project_policy = policy;
    }

    /// Why the project's enforced design policy refuses an undo (`back`) or
    /// redo step that brings back `next` (mitcad#5176): a step that would
    /// loosen the root beyond every allowed preset, or take a design that
    /// does not match yet further from them, unless it takes the root back
    /// to how it was when the design came under the policy. None for a step
    /// that does not change the root's policy, without a policy, when it is
    /// soft, and for an importer replaying a file.
    pub(crate) fn project_history_refusal(&self, next: &DocState, back: bool) -> Option<String> {
        if self.policy_suspended {
            return None;
        }
        self.project_policy.as_ref()?.history_refusal(
            &self.state.assembly.root_policy,
            &next.assembly.root_policy,
            self.project_origin.as_ref(),
            back,
        )
    }

    /// The design policy of the project the design is in, if it has one.
    pub fn project_policy(&self) -> Option<&crate::project_policy::ProjectPolicy> {
        self.project_policy.as_ref()
    }

    /// Whether the root keeps to the project's design policy: true without
    /// one and when it is soft ([`crate::project_policy::ProjectPolicy::fits`]).
    pub fn fits_project_policy(&self) -> bool {
        self.project_policy
            .as_ref()
            .is_none_or(|p| p.fits(&self.state.assembly.root_policy))
    }

    /// Why the project's enforced design policy refuses `next`'s root
    /// policy (mitcad#4973): a change that loosens the root beyond every
    /// allowed preset, or that takes a design that does not match yet
    /// further from them. None when the root does not change, without a
    /// policy and when it is soft.
    pub fn project_refusal(&self, next: &DocState) -> Option<String> {
        let rule = self.project_policy.as_ref()?;
        rule.refusal(&self.state.assembly.root_policy, &next.assembly.root_policy)
    }

    /// [`Document::project_refusal`] of setting the root's policy to
    /// `policy`: what the Design Policy dialog shows before OK.
    pub fn project_refusal_of_root(&self, policy: &Policy) -> Option<String> {
        self.project_policy
            .as_ref()?
            .refusal(&self.state.assembly.root_policy, policy)
    }

    /// Why the design policy refuses `next` (see [`Document::check_policy`]),
    /// whether checks are on or not: what a plan shows before its command
    /// runs (a reparenting, mitcad#219). None when it adds no violation.
    pub(crate) fn policy_refusal(&self, next: &DocState) -> Option<String> {
        let policy_of = |c: ComponentUid| {
            if next.assembly.exists(c) {
                next.assembly.policy(c)
            } else {
                self.state.assembly.policy(c)
            }
        };
        let before = policy::violations(&self.state.assembly, &self.state.features, &policy_of);
        let after = policy::violations(&next.assembly, &next.features, &policy_of);
        let mut added = policy::new_violations(&before, &after);
        // The assembly around a design edited in place (mitcad#2321): what
        // refers to it is frozen at once, so it attaches nothing.
        let around = |c: Option<ComponentUid>| {
            c.and_then(|c| next.assembly.component(c))
                .is_some_and(|c| c.in_place)
        };
        added.retain(|v| !around(Some(v.owner)) && !around(v.other));
        added.first().map(|v| {
            let mut message = next.refusal(v);
            if added.len() > 1 {
                message.push_str(&format!(
                    " ({} more {} refused)",
                    added.len() - 1,
                    if added.len() == 2 {
                        "item is"
                    } else {
                        "items are"
                    }
                ));
            }
            message
        })
    }
}
